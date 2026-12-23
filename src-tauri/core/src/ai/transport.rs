//! HTTP shared by every adapter: authentication, timeouts, server-sent events
//! and turning failures into `AiError`.

use std::{sync::LazyLock, time::Duration};

use futures_util::{Stream, StreamExt};
use reqwest::{Client, RequestBuilder, Response, StatusCode, header, redirect};
use serde_json::Value;
use tokio::time::timeout;

use super::{
    AiError, ChatRequest, ChatResponse, ProviderKind, RemoteModel, StopReason, ToolCall, anthropic, chat_completions,
    gemini, openai, secrets::Secret,
};

/// Everything needed to send a request to one model.
#[derive(Debug, Clone)]
pub struct Target {
    pub kind: ProviderKind,
    pub base_url: String,
    pub key: Option<Secret>,
    /// Longest silence allowed, before the first byte and between chunks.
    pub timeout: Duration,
    pub model: String,
    pub streaming: bool,
    pub structured: bool,
    pub temperature: bool,
    pub max_output_tokens: Option<u32>,
}

/// Translates between our types and one wire format. Adapters do no I/O.
pub(super) trait Adapter: Sync {
    fn path(&self, target: &Target) -> String;
    fn authorize(&self, request: RequestBuilder, key: &str) -> RequestBuilder {
        request.bearer_auth(key)
    }
    /// Headers needed even without a key.
    fn prepare(&self, request: RequestBuilder) -> RequestBuilder {
        request
    }
    fn body(&self, target: &Target, request: &ChatRequest) -> Value;
    fn parser(&self, target: &Target) -> Box<dyn Parser>;
    fn models_path(&self) -> &'static str {
        "/models"
    }
    fn models(&self, body: &Value) -> Vec<RemoteModel>;
}

pub(super) trait Parser: Send {
    /// Handles one event and returns any new visible text.
    fn event(&mut self, event: &Value) -> Result<Option<String>, AiError>;
    fn finish(self: Box<Self>) -> Result<ChatResponse, AiError>;
}

pub(super) fn adapter(kind: ProviderKind) -> &'static dyn Adapter {
    match kind {
        ProviderKind::OpenAi => &openai::Responses,
        ProviderKind::Anthropic => &anthropic::Messages,
        ProviderKind::Gemini => &gemini::GenerateContent,
        _ => &chat_completions::ChatCompletions,
    }
}

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .user_agent(concat!("LeadFlowAI/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        // A redirect could carry the key to another host.
        .redirect(redirect::Policy::none())
        .build()
        .expect("the TLS library could not be initialised")
});

fn authorized(target: &Target, request: RequestBuilder) -> RequestBuilder {
    let adapter = adapter(target.kind);
    let request = adapter.prepare(request);
    match &target.key {
        Some(key) => adapter.authorize(request, key.expose()),
        None => request,
    }
}

fn network(error: reqwest::Error) -> AiError {
    if error.is_timeout() { AiError::Timeout } else { AiError::Network }
}

async fn send(target: &Target, request: RequestBuilder) -> Result<Response, AiError> {
    let response = timeout(target.timeout, authorized(target, request).send())
        .await
        .map_err(|_| AiError::Timeout)?
        .map_err(network)?;
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok()?.trim().parse::<f64>().ok())
        .filter(|s| (0.0..86_400.0).contains(s))
        .map(Duration::from_secs_f64);
    let body = timeout(Duration::from_secs(10), read_limited(response, 64 * 1024)).await.unwrap_or(Ok(Vec::new()))?;
    Err(status_error(status, retry_after, &body, target.key.as_ref()))
}

async fn read_limited(response: Response, limit: usize) -> Result<Vec<u8>, AiError> {
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk.map_err(network)?);
        if body.len() > limit {
            return Err(AiError::BadResponse("it was too large".into()));
        }
    }
    Ok(body)
}

pub(super) async fn get_json(target: &Target, path: &str) -> Result<Value, AiError> {
    let response = send(target, CLIENT.get(format!("{}{path}", target.base_url))).await?;
    let body =
        timeout(target.timeout, read_limited(response, 20 * 1024 * 1024)).await.map_err(|_| AiError::Timeout)??;
    serde_json::from_slice(&body).map_err(|_| AiError::BadResponse("it was not JSON. Check the address".into()))
}

/// Every provider wraps errors as `{"error": {"message", "type" | "status", "code"}}`,
/// though some send a bare string, and Gemini may send an array around it.
fn status_error(status: StatusCode, retry_after: Option<Duration>, body: &[u8], key: Option<&Secret>) -> AiError {
    let body: Value = serde_json::from_slice(body).unwrap_or_default();
    let error = body.get("error").or_else(|| body.pointer("/0/error")).unwrap_or(&Value::Null);
    let codes = error_codes(error);
    let has = |code: &str| codes.iter().any(|c| c == code);
    let message = safe_message(error, key);
    match status.as_u16() {
        // Gemini answers 400, not 401, for a bad key.
        401 => AiError::Auth,
        _ if has("API_KEY_INVALID") || has("invalid_api_key") => AiError::Auth,
        402 | 403 => AiError::Denied(message),
        404 => AiError::NotFound(message),
        // An exhausted OpenAI balance is a 429 that waiting does not fix.
        429 if has("insufficient_quota") || has("billing_hard_limit_reached") => AiError::Denied(message),
        429 => AiError::RateLimited(retry_after),
        408 | 504 => AiError::Timeout,
        500.. => AiError::Unavailable,
        300..=399 => AiError::NotFound("The server redirected the request, which is not followed.".into()),
        _ => AiError::InvalidRequest(message),
    }
}

fn error_codes(error: &Value) -> Vec<String> {
    let direct = ["code", "type", "status"].iter().filter_map(|k| error.get(*k)?.as_str());
    let details = error.get("details").and_then(Value::as_array).into_iter().flatten();
    direct.chain(details.filter_map(|d| d.get("reason")?.as_str())).map(str::to_owned).collect()
}

fn safe_message(error: &Value, key: Option<&Secret>) -> String {
    let text = error.as_str().or_else(|| error.get("message")?.as_str()).unwrap_or_default();
    // Before shortening, which could otherwise leave part of a key behind.
    let text = key.map_or_else(|| text.to_owned(), |k| text.replace(k.expose(), "[key]"));
    text.chars().filter(|c| !c.is_control()).take(300).collect()
}

/// An error reported inside a stream that started successfully.
pub(super) fn stream_error(error: &Value, key: Option<&Secret>) -> AiError {
    let codes = error_codes(error);
    let numeric = error.get("code").and_then(Value::as_u64);
    for code in &codes {
        match code.as_str() {
            "rate_limit_error" | "rate_limit_exceeded" | "RESOURCE_EXHAUSTED" => return AiError::RateLimited(None),
            "overloaded_error" | "api_error" | "server_error" | "UNAVAILABLE" | "INTERNAL" => {
                return AiError::Unavailable;
            }
            "timeout_error" => return AiError::Timeout,
            "authentication_error" => return AiError::Auth,
            _ => {}
        }
    }
    match numeric {
        Some(429) => AiError::RateLimited(None),
        Some(500..) => AiError::Unavailable,
        _ => AiError::InvalidRequest(safe_message(error, key)),
    }
}

/// Sends one request and reads the whole answer, passing text on as it arrives.
/// Dropping the future closes the connection, which is how cancelling works.
pub(super) async fn chat(
    target: &Target,
    request: &ChatRequest,
    on_text: &mut (dyn FnMut(String) + Send),
) -> Result<ChatResponse, AiError> {
    let adapter = adapter(target.kind);
    let url = format!("{}{}", target.base_url, adapter.path(target));
    let response = send(target, CLIENT.post(url).json(&adapter.body(target, request))).await?;
    let is_stream = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/event-stream"));
    let mut parser = adapter.parser(target);

    if !is_stream {
        // The model does not stream, or the server ignored the request to.
        let body =
            timeout(target.timeout, read_limited(response, 20 * 1024 * 1024)).await.map_err(|_| AiError::Timeout)??;
        let body = serde_json::from_slice(&body)
            .map_err(|_| AiError::BadResponse("it was not JSON. Check the address".into()))?;
        if let Some(text) = parser.event(&body)? {
            on_text(text);
        }
        return parser.finish();
    }

    let mut events = std::pin::pin!(sse(response.bytes_stream()));
    while let Some(event) = timeout(target.timeout, events.next()).await.map_err(|_| AiError::Timeout)? {
        if let Some(text) = parser.event(&event?)?.filter(|t| !t.is_empty()) {
            on_text(text);
        }
    }
    parser.finish()
}

/// Decodes server-sent events that carry JSON. Works on bytes, because a
/// network chunk can end in the middle of a line or of a character.
fn sse(bytes: impl Stream<Item = reqwest::Result<impl AsRef<[u8]>>>) -> impl Stream<Item = Result<Value, AiError>> {
    const MAX_EVENT: usize = 16 * 1024 * 1024;
    futures_util::stream::try_unfold(
        (Box::pin(bytes), Vec::<u8>::new(), Vec::<u8>::new(), false),
        |(mut bytes, mut buffer, mut data, mut ended)| async move {
            loop {
                while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=end).collect();
                    let line = line.trim_ascii_end();
                    if let Some(value) = line.strip_prefix(b"data:") {
                        data.extend_from_slice(value.trim_ascii_start());
                        data.push(b'\n');
                    } else if line.is_empty() && !data.is_empty() {
                        let event = std::mem::take(&mut data);
                        if event.trim_ascii() == b"[DONE]" {
                            return Ok(None);
                        }
                        let event = serde_json::from_slice(&event)
                            .map_err(|_| AiError::BadResponse("the stream was damaged".into()))?;
                        return Ok(Some((event, (bytes, buffer, data, ended))));
                    }
                }
                if ended {
                    return Ok(None);
                }
                match bytes.next().await {
                    Some(chunk) => buffer.extend_from_slice(chunk.map_err(network)?.as_ref()),
                    None => {
                        // Some servers omit the final blank line.
                        buffer.extend_from_slice(b"\n\n");
                        ended = true;
                    }
                }
                if buffer.len() + data.len() > MAX_EVENT {
                    return Err(AiError::BadResponse("it was too large".into()));
                }
            }
        },
    )
}

/// Shared rules for the end of a turn.
pub(super) fn response(text: String, tool_calls: Vec<ToolCall>, stop: StopReason) -> ChatResponse {
    let tool_calls = if stop == StopReason::ToolUse { tool_calls } else { Vec::new() };
    ChatResponse { text, tool_calls, stop, usage: Default::default(), native: None }
}

/// Text that is not valid JSON is kept as a string, so the tool's own argument
/// check rejects it and the model can be told what it sent.
pub(super) fn arguments(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return Value::Object(Default::default());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.into()))
}

pub(super) fn tokens(value: &Value, pointer: &str) -> i64 {
    value.pointer(pointer).and_then(Value::as_i64).unwrap_or(0).max(0)
}

/// The system prompt, plus the schema for models that cannot enforce one.
pub(super) fn system_prompt(target: &Target, request: &ChatRequest) -> String {
    match &request.output_schema {
        Some(schema) if !target.structured => format!(
            "{}\n\nAnswer with a single JSON value that matches this JSON Schema, and nothing else:\n{schema}",
            request.system
        )
        .trim_start()
        .to_owned(),
        _ => request.system.clone(),
    }
}

pub(super) fn list<'a>(body: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    body.get(key).and_then(Value::as_array).into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn decode(chunks: &[&[u8]]) -> Vec<Result<Value, AiError>> {
        let chunks: Vec<reqwest::Result<Vec<u8>>> = chunks.iter().map(|c| Ok(c.to_vec())).collect();
        sse(futures_util::stream::iter(chunks)).collect().await
    }

    #[tokio::test]
    async fn events_survive_any_chunking() {
        let text = ": comment\r\nevent: x\r\ndata: {\"a\":\"é\"}\r\n\r\ndata: {\"b\":\ndata: 2}\n\ndata: {\"c\":3}";
        let expected = [serde_json::json!({"a": "é"}), serde_json::json!({"b": 2}), serde_json::json!({"c": 3})];
        for size in 1..text.len() {
            let chunks: Vec<&[u8]> = text.as_bytes().chunks(size).collect();
            let events: Vec<_> = decode(&chunks).await.into_iter().map(Result::unwrap).collect();
            assert_eq!(events, expected, "chunk size {size}");
        }
    }

    #[tokio::test]
    async fn done_ends_the_stream_and_bad_json_is_an_error() {
        assert_eq!(decode(&[b"data: [DONE]\n\ndata: {}\n\n"]).await.len(), 0);
        assert!(decode(&[b"data: {oops\n\n"]).await[0].is_err());
    }

    #[test]
    fn errors_are_classified_and_never_contain_the_key() {
        let key = Secret::new("sk-secret");
        let case = |status: u16, body: &str| {
            status_error(StatusCode::from_u16(status).unwrap(), None, body.as_bytes(), Some(&key))
        };
        assert_eq!(case(401, r#"{"error":{"message":"Your api key: ****cret is invalid"}}"#), AiError::Auth);
        let gemini = r#"{"error":{"code":400,"status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#;
        assert_eq!(case(400, gemini), AiError::Auth);
        assert!(matches!(case(429, r#"{"error":{"code":"insufficient_quota"}}"#), AiError::Denied(_)));
        assert_eq!(case(429, "{}"), AiError::RateLimited(None));
        assert_eq!(case(529, "<html>"), AiError::Unavailable);
        assert!(matches!(case(302, ""), AiError::NotFound(_)));
        let echoed = case(400, r#"{"error":{"message":"bad header sk-secret"}}"#).to_string();
        assert!(echoed.contains("[key]") && !echoed.contains("sk-secret"));
    }
}
