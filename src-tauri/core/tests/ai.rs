//! Drives every adapter against a local server that replays provider responses.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use leadflow_core::{
    Actor, CancellationToken, Error, SqlitePool,
    ai::{
        AiError, ChatEvent, ChatRequest, Message, ProviderKind, StopReason, ToolResult, ToolSpec,
        client::{self, Reply},
        providers::{self, ModelInput, ProviderInput, Secrets},
        secrets::{Secret, SecretStore},
    },
    db,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const USER: Actor = Actor::User;
const KEY: &str = "sk-very-secret-key";

#[derive(Default)]
struct MemoryStore(Mutex<HashMap<String, Secret>>);

impl SecretStore for MemoryStore {
    fn get(&self, id: &str) -> Result<Option<Secret>, AiError> {
        Ok(self.0.lock().unwrap().get(id).cloned())
    }
    fn set(&self, id: &str, secret: &Secret) -> Result<(), AiError> {
        self.0.lock().unwrap().insert(id.into(), secret.clone());
        Ok(())
    }
    fn delete(&self, id: &str) -> Result<(), AiError> {
        self.0.lock().unwrap().remove(id);
        Ok(())
    }
}

struct Request {
    head: String,
    body: Value,
}

enum Play {
    Sse(String),
    Json(u16, Value),
    /// Extra response header, for retry-after.
    Header(u16, &'static str),
    /// Sends this, then keeps the connection open and silent.
    Hang(String),
}

struct Server {
    url: String,
    seen: Arc<Mutex<Vec<Request>>>,
}

fn sse(events: &[Value]) -> Play {
    Play::Sse(events.iter().map(|e| format!("data: {e}\n\n")).collect())
}

async fn serve(plays: Vec<Play>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let mut plays = VecDeque::from(plays);
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Some(play) = plays.pop_front() {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            let (head, body) = loop {
                let mut chunk = [0; 4096];
                let read = socket.read(&mut chunk).await.unwrap();
                assert!(read > 0, "the request ended early");
                data.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&data);
                let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                let head = head.to_lowercase();
                let length =
                    head.lines().find_map(|l| l.strip_prefix("content-length: ")).map_or(0, |l| l.parse().unwrap());
                if body.len() >= length {
                    break (head, serde_json::from_str(body).unwrap_or_default());
                }
            };
            log.lock().unwrap().push(Request { head, body });
            let start = |status: u16, kind: &str, extra: &str| {
                format!("HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\nconnection: close\r\n{extra}\r\n")
            };
            let reply = match &play {
                Play::Sse(body) => start(200, "text/event-stream", "") + body,
                Play::Json(status, body) => start(*status, "application/json", "") + &body.to_string(),
                Play::Header(status, header) => start(*status, "application/json", &format!("{header}\r\n")) + "{}",
                Play::Hang(body) => start(200, "text/event-stream", "") + body,
            };
            socket.write_all(reply.as_bytes()).await.unwrap();
            if matches!(play, Play::Hang(_)) {
                open.push(socket);
            } else {
                socket.shutdown().await.unwrap();
            }
        }
        std::future::pending::<()>().await;
    });
    Server { url, seen }
}

struct Setup {
    dir: TempDir,
    pool: SqlitePool,
    secrets: Secrets,
}

async fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::open(&dir.path().join("test.db")).await.unwrap();
    Setup { dir, pool, secrets: Arc::new(MemoryStore::default()) }
}

fn provider(kind: ProviderKind, url: &str, key: Option<&str>) -> ProviderInput {
    ProviderInput {
        name: format!("{kind:?} {url}"),
        kind,
        base_url: Some(url.into()),
        api_key: key.map(Into::into),
        timeout_secs: 5,
        enabled: true,
    }
}

fn model_input(provider_id: &str, model: &str) -> ModelInput {
    ModelInput {
        provider_id: provider_id.into(),
        model: model.into(),
        name: model.into(),
        supports_tools: true,
        supports_structured: true,
        supports_streaming: true,
        supports_temperature: true,
        context_window: None,
        max_output_tokens: None,
        input_price: Some(4_000_000),
        cached_input_price: Some(200_000),
        output_price: Some(20_000_000),
        fallback_model_id: None,
    }
}

impl Setup {
    async fn model(&self, kind: ProviderKind, server: &Server, model: &str) -> String {
        let id = providers::save(&self.pool, &self.secrets, &USER, None, provider(kind, &server.url, Some(KEY)))
            .await
            .unwrap();
        providers::save_model(&self.pool, &USER, None, &model_input(&id, model)).await.unwrap()
    }

    async fn chat(&self, model: &str, request: &ChatRequest) -> (Result<Reply, Error>, Vec<ChatEvent>) {
        let mut events = Vec::new();
        let cancel = CancellationToken::new();
        let reply =
            client::chat(&self.pool, &self.secrets, model, "test", request, &cancel, &mut |e| events.push(e)).await;
        (reply, events)
    }
}

fn tools_request() -> ChatRequest {
    ChatRequest {
        system: "Be brief.".into(),
        messages: vec![Message::user("Weather?")],
        tools: vec![ToolSpec {
            name: "weather".into(),
            description: "Gets the weather".into(),
            parameters: json!({"type": "object", "properties": {"city": {"type": "string"}}}),
        }],
        temperature: Some(0.5),
        ..Default::default()
    }
}

fn text(events: &[ChatEvent]) -> String {
    events.iter().filter_map(|e| if let ChatEvent::Text { text } = e { Some(text.as_str()) } else { None }).collect()
}

fn ai_error(result: Result<Reply, Error>) -> AiError {
    match result {
        Err(Error::Ai(error)) => error,
        Err(other) => panic!("unexpected error {other:?}"),
        Ok(_) => panic!("the request succeeded"),
    }
}

/// Runs a tool turn and a follow-up, and returns the two requests the server saw.
async fn tool_round_trip(kind: ProviderKind, first: Play, second: Play) -> (Vec<Request>, Reply) {
    let server = serve(vec![first, second]).await;
    let s = setup().await;
    let model = s.model(kind, &server, "m-1").await;
    let mut request = tools_request();
    let (reply, events) = s.chat(&model, &request).await;
    let response = reply.unwrap().response;
    assert_eq!(text(&events), "Checking");
    assert_eq!(response.stop, StopReason::ToolUse);
    assert_eq!(response.tool_calls.len(), 1);
    assert_eq!(response.tool_calls[0].name, "weather");
    assert_eq!(response.tool_calls[0].arguments, json!({"city": "Oslo"}));
    let result = ToolResult {
        call_id: response.tool_calls[0].id.clone(),
        name: "weather".into(),
        content: "Sunny".into(),
        is_error: false,
    };
    request.messages.push(response.into_message());
    request.messages.push(Message::ToolResults { results: vec![result] });
    let (reply, events) = s.chat(&model, &request).await;
    let reply = reply.unwrap();
    assert_eq!(text(&events), "It is sunny.");
    assert_eq!(reply.response.text, "It is sunny.");
    assert_eq!(reply.response.stop, StopReason::Finished);
    let seen = std::mem::take(&mut *server.seen.lock().unwrap());
    (seen, reply)
}

#[tokio::test]
async fn anthropic_tools_and_reasoning_round_trip() {
    let first = sse(&[
        json!({"type": "message_start", "message": {"usage":
            {"input_tokens": 10, "cache_read_input_tokens": 90, "cache_creation_input_tokens": 5, "output_tokens": 1}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig=="}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "Check"}}),
        json!({"type": "ping"}),
        json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "ing"}}),
        json!({"type": "content_block_stop", "index": 1}),
        json!({"type": "content_block_start", "index": 2, "content_block": {"type": "tool_use", "id": "tu_1", "name": "weather", "input": {}}}),
        json!({"type": "content_block_delta", "index": 2, "delta": {"type": "input_json_delta", "partial_json": "{\"city\":"}}),
        json!({"type": "content_block_delta", "index": 2, "delta": {"type": "input_json_delta", "partial_json": "\"Oslo\"}"}}),
        json!({"type": "content_block_stop", "index": 2}),
        json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}, "usage": {"output_tokens": 30}}),
        json!({"type": "message_stop"}),
    ]);
    let second = sse(&[
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 100, "output_tokens": 1}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "It is sunny."}}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 5}}),
        json!({"type": "message_stop"}),
    ]);
    let (seen, reply) = tool_round_trip(ProviderKind::Anthropic, first, second).await;
    assert!(seen[0].head.starts_with("post /messages "));
    assert!(seen[0].head.contains(&format!("x-api-key: {KEY}")));
    assert!(seen[0].head.contains("anthropic-version: 2026-10-21"));
    assert_eq!(seen[0].body["system"], "Be brief.");
    assert_eq!(seen[0].body["tools"][0]["input_schema"]["type"], "object");
    assert!(seen[0].body.get("temperature").is_none(), "this API rejects temperature");
    let turn = &seen[1].body["messages"][1];
    assert_eq!(turn["content"][0], json!({"type": "thinking", "thinking": "", "signature": "sig=="}));
    assert_eq!(turn["content"][2]["input"], json!({"city": "Oslo"}));
    let result = &seen[1].body["messages"][2];
    assert_eq!(result["role"], "user");
    assert_eq!(result["content"][0]["tool_use_id"], "tu_1");
    assert_eq!(reply.response.usage.output_tokens, 5);
}

#[tokio::test]
async fn openai_responses_round_trip() {
    let reasoning = json!({"type": "reasoning", "id": "rs_1", "encrypted_content": "blob", "summary": []});
    let message = |text: &str| json!({"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}]});
    let first = sse(&[
        json!({"type": "response.created", "response": {}}),
        json!({"type": "response.output_item.done", "item": reasoning}),
        json!({"type": "response.output_text.delta", "delta": "Checking"}),
        json!({"type": "response.output_item.done", "item": message("Checking")}),
        json!({"type": "response.function_call_arguments.delta", "delta": "{\"ci"}),
        json!({"type": "response.output_item.done", "item":
            {"type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "weather", "arguments": "{\"city\":\"Oslo\"}"}}),
        json!({"type": "response.completed", "response": {"status": "completed", "usage":
            {"input_tokens": 50, "input_tokens_details": {"cached_tokens": 20}, "output_tokens": 9}}}),
    ]);
    let second = sse(&[
        json!({"type": "response.output_text.delta", "delta": "It is sunny."}),
        json!({"type": "response.output_item.done", "item": message("It is sunny.")}),
        json!({"type": "response.completed", "response": {"usage": {"input_tokens": 60, "output_tokens": 4}}}),
    ]);
    let (seen, _) = tool_round_trip(ProviderKind::OpenAi, first, second).await;
    assert!(seen[0].head.starts_with("post /responses "));
    assert!(seen[0].head.contains(&format!("authorization: bearer {KEY}")));
    assert_eq!(seen[0].body["store"], false);
    assert_eq!(seen[0].body["instructions"], "Be brief.");
    assert_eq!(seen[0].body["temperature"], 0.5);
    assert_eq!(seen[0].body["tools"][0]["name"], "weather");
    let input = seen[1].body["input"].as_array().unwrap();
    assert_eq!(input[1], reasoning);
    assert_eq!(input[3]["call_id"], "call_1");
    assert_eq!(input[4], json!({"type": "function_call_output", "call_id": "call_1", "output": "Sunny"}));
}

#[tokio::test]
async fn gemini_round_trip_keeps_the_signature() {
    let call = json!({"functionCall": {"name": "weather", "args": {"city": "Oslo"}}, "thoughtSignature": "sig"});
    let first = sse(&[
        json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "hidden", "thought": true}]}}]}),
        json!({"candidates": [{"content": {"parts": [{"text": "Checking"}]}}]}),
        json!({"candidates": [{"content": {"parts": [call]}, "finishReason": "STOP"}],
               "usageMetadata": {"promptTokenCount": 12, "candidatesTokenCount": 3, "thoughtsTokenCount": 7}}),
    ]);
    let second =
        sse(&[json!({"candidates": [{"content": {"parts": [{"text": "It is sunny."}]}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 20, "candidatesTokenCount": 4, "thoughtsTokenCount": 6}})]);
    let (seen, reply) = tool_round_trip(ProviderKind::Gemini, first, second).await;
    assert!(seen[0].head.starts_with("post /models/m-1:streamgeneratecontent?alt=sse "));
    assert!(seen[0].head.contains(&format!("x-goog-api-key: {KEY}")));
    assert_eq!(seen[0].body["systemInstruction"]["parts"][0]["text"], "Be brief.");
    let contents = &seen[1].body["contents"];
    assert_eq!(contents[1]["parts"][2], call);
    assert_eq!(
        contents[2]["parts"][0],
        json!({"functionResponse": {"name": "weather", "response": {"result": "Sunny"}}})
    );
    assert_eq!(reply.response.usage.output_tokens, 10, "thinking is billed as output");
}

#[tokio::test]
async fn chat_completions_round_trip_returns_reasoning() {
    let delta = |delta: Value| json!({"choices": [{"index": 0, "delta": delta, "finish_reason": null}]});
    let call = |call: Value| delta(json!({"tool_calls": [call]}));
    let first = sse(&[
        delta(json!({"role": "assistant", "content": null, "reasoning_content": "Think"})),
        delta(json!({"content": "Checking"})),
        call(json!({"index": 0, "id": "c1", "type": "function", "function": {"name": "weather", "arguments": ""}})),
        call(json!({"index": 0, "function": {"arguments": "{\"city\":"}})),
        call(json!({"index": 0, "function": {"arguments": "\"Oslo\"}"}})),
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]}),
        json!({"choices": [], "usage": {"prompt_tokens": 40, "completion_tokens": 8, "cost": 0.0123}}),
    ]);
    let Play::Sse(body) = first else { unreachable!() };
    let first = Play::Sse(format!(": OPENROUTER PROCESSING\n\n{body}data: [DONE]\n\n"));
    let second = sse(&[
        delta(json!({"content": "It is sunny."})),
        json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 1, "completion_tokens": 1}}),
    ]);
    let (seen, _) = tool_round_trip(ProviderKind::DeepSeek, first, second).await;
    assert!(seen[0].head.starts_with("post /chat/completions "));
    assert_eq!(seen[0].body["messages"][0], json!({"role": "system", "content": "Be brief."}));
    assert_eq!(seen[0].body["stream_options"]["include_usage"], true);
    let turn = &seen[1].body["messages"][2];
    assert_eq!(turn["reasoning_content"], "Think");
    assert_eq!(turn["tool_calls"][0]["function"]["arguments"], "{\"city\":\"Oslo\"}");
    assert_eq!(seen[1].body["messages"][3], json!({"role": "tool", "tool_call_id": "c1", "content": "Sunny"}));
}

fn completion(text: &str) -> Play {
    sse(&[json!({"choices": [{"delta": {"content": text}, "finish_reason": "stop"}],
                 "usage": {"prompt_tokens": 1_000_000, "prompt_tokens_details": {"cached_tokens": 500_000}, "completion_tokens": 100_000}})])
}

#[tokio::test]
async fn missing_capabilities_fall_back_and_bad_output_is_rejected() {
    let whole = |text: &str, reason: &str| {
        Play::Json(200, json!({"choices": [{"message": {"content": text}, "finish_reason": reason}]}))
    };
    let server =
        serve(vec![whole("```json\n{\"a\": 1}\n```", "stop"), whole("nope", "stop"), whole("{\"a\": 1}", "length")])
            .await;
    let s = setup().await;
    let id = s.model(ProviderKind::Compatible, &server, "small").await;
    let input = ModelInput {
        supports_tools: false,
        supports_structured: false,
        supports_streaming: false,
        supports_temperature: false,
        ..model_input(&providers::model(&s.pool, &id).await.unwrap().provider_id, "small")
    };
    providers::save_model(&s.pool, &USER, Some(&id), &input).await.unwrap();

    assert!(matches!(ai_error(s.chat(&id, &tools_request()).await.0), AiError::NotConfigured(_)));
    let request = ChatRequest {
        messages: vec![Message::user("Hi")],
        output_schema: Some(json!({"type": "object"})),
        temperature: Some(1.0),
        ..Default::default()
    };
    let (reply, events) = s.chat(&id, &request).await;
    assert_eq!(reply.unwrap().response.json::<Value>().unwrap(), json!({"a": 1}));
    assert!(text(&events).contains("\"a\""));
    for _ in 0..2 {
        assert!(s.chat(&id, &request).await.0.unwrap().response.json::<Value>().is_err());
    }
    let seen = server.seen.lock().unwrap();
    assert_eq!(seen[0].body["stream"], false);
    assert!(seen[0].body.get("temperature").is_none() && seen[0].body.get("response_format").is_none());
    assert!(seen[0].body["messages"][0]["content"].as_str().unwrap().contains("JSON Schema"));
}

#[tokio::test]
async fn cut_off_tool_calls_are_never_returned() {
    let server = serve(vec![sse(&[json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "c", "function":
        {"name": "weather", "arguments": "{\"city\": \"Os"}}]}, "finish_reason": "length"}]})])])
    .await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let response = s.chat(&model, &tools_request()).await.0.unwrap().response;
    assert_eq!(response.stop, StopReason::MaxTokens);
    assert!(response.tool_calls.is_empty());
}

#[tokio::test]
async fn an_invalid_key_is_reported_once_and_marks_the_provider() {
    let server = serve(vec![Play::Json(401, json!({"error": {"message": format!("bad key {KEY}")}}))]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let (reply, events) = s.chat(&model, &tools_request()).await;
    assert_eq!(ai_error(reply), AiError::Auth);
    assert!(events.is_empty(), "a rejected key is not retried");
    let provider = &providers::list(&s.pool).await.unwrap()[0];
    assert_eq!(provider.last_error.as_deref(), Some(AiError::Auth.to_string().as_str()));
}

#[tokio::test]
async fn rate_limits_are_retried_and_usage_is_priced() {
    let server = serve(vec![Play::Header(429, "retry-after: 1"), completion("Hello")]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let (reply, events) = s.chat(&model, &tools_request()).await;
    assert_eq!(reply.unwrap().response.text, "Hello");
    assert!(matches!(&events[0], ChatEvent::Retrying { delay_secs: 1, .. }));
    let usage = &providers::usage(&s.pool, 30).await.unwrap()[0];
    assert_eq!((usage.requests, usage.failed, usage.unpriced), (2, 1, 0));
    // Half a million tokens at $4, half a million cached at $0.20, 100k out at $20.
    assert_eq!(usage.cost_micros, 2_000_000 + 100_000 + 2_000_000);
    assert!(providers::list(&s.pool).await.unwrap()[0].last_error.is_none(), "healthy again");
}

#[tokio::test]
async fn a_long_rate_limit_is_reported_instead_of_waited_for() {
    let server = serve(vec![Play::Header(429, "retry-after: 3600")]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let (reply, events) = s.chat(&model, &tools_request()).await;
    assert!(ai_error(reply).to_string().contains("3600 seconds"));
    assert!(events.is_empty());
}

#[tokio::test]
async fn failover_is_announced_and_only_used_when_configured() {
    let down = || Play::Json(503, json!({}));
    let first = serve(vec![down(), down(), down()]).await;
    let second = serve(vec![completion("From backup")]).await;
    let s = setup().await;
    let main = s.model(ProviderKind::Compatible, &first, "main").await;
    let backup = s.model(ProviderKind::Compatible, &second, "backup").await;
    let provider_id = providers::model(&s.pool, &main).await.unwrap().provider_id;
    let input = ModelInput { fallback_model_id: Some(backup), ..model_input(&provider_id, "main") };
    providers::save_model(&s.pool, &USER, Some(&main), &input).await.unwrap();
    let (reply, events) = s.chat(&main, &tools_request()).await;
    assert_eq!(reply.unwrap().model.name, "backup");
    assert!(
        events.iter().any(|e| matches!(e, ChatEvent::Switched { from, to, .. } if from == "main" && to == "backup"))
    );
}

#[tokio::test]
async fn a_silent_server_times_out_and_waiting_can_be_cancelled() {
    let server = serve(vec![Play::Hang(String::new())]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let cancel = CancellationToken::new();
    let mut reason = String::new();
    let reply = client::chat(&s.pool, &s.secrets, &model, "test", &tools_request(), &cancel, &mut |event| {
        if let ChatEvent::Retrying { reason: r, .. } = event {
            reason = r;
            cancel.cancel();
        }
    })
    .await;
    assert_eq!(reason, AiError::Timeout.to_string());
    assert_eq!(ai_error(reply), AiError::Cancelled);
}

#[tokio::test]
async fn a_stream_can_be_cancelled_and_a_broken_one_is_not_repeated() {
    let part = format!("data: {}\n\n", json!({"choices": [{"delta": {"content": "Hal"}}]}));
    let server = serve(vec![Play::Hang(part.clone()), Play::Sse(part)]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    let cancel = CancellationToken::new();
    let reply =
        client::chat(&s.pool, &s.secrets, &model, "test", &tools_request(), &cancel, &mut |_| cancel.cancel()).await;
    assert_eq!(ai_error(reply), AiError::Cancelled);

    let (reply, events) = s.chat(&model, &tools_request()).await;
    assert_eq!(ai_error(reply), AiError::Network);
    assert_eq!(events.len(), 1, "text already shown is not requested again");
}

#[tokio::test]
async fn connection_test_lists_models_and_checks_the_key_first() {
    let models = json!({"data": [{"id": "a/b", "name": "B", "supported_parameters": ["tools"], "context_length": 1000,
        "pricing": {"prompt": "0.000004", "completion": "0.00002"}}]});
    let server = serve(vec![Play::Json(401, json!({})), Play::Json(200, json!({})), Play::Json(200, models)]).await;
    let s = setup().await;
    let input = provider(ProviderKind::OpenRouter, &server.url, Some(KEY));
    let id = providers::save(&s.pool, &s.secrets, &USER, None, input).await.unwrap();
    assert!(matches!(providers::test(&s.pool, &s.secrets, &id).await, Err(Error::Ai(AiError::Auth))));
    assert!(providers::get(&s.pool, &id).await.unwrap().last_error.is_some());
    let found = providers::test(&s.pool, &s.secrets, &id).await.unwrap();
    assert_eq!((found[0].input_price, found[0].output_price), (Some(4_000_000), Some(20_000_000)));
    assert_eq!((found[0].supports_tools, found[0].supports_structured), (Some(true), Some(false)));
    assert!(providers::get(&s.pool, &id).await.unwrap().last_error.is_none());
    assert!(server.seen.lock().unwrap()[0].head.starts_with("get /key "));
}

#[tokio::test]
async fn keys_stay_out_of_the_database_and_with_their_server() {
    let s = setup().await;
    let stored = |id: &str| s.secrets.get(id).unwrap().map(|k| k.expose().to_owned());
    let save =
        async |id: Option<&str>, input: ProviderInput| providers::save(&s.pool, &s.secrets, &USER, id, input).await;
    let id = save(None, provider(ProviderKind::Compatible, "https://one.example/v1", Some(KEY))).await.unwrap();
    assert_eq!(stored(&id).as_deref(), Some(KEY));
    save(Some(&id), provider(ProviderKind::Compatible, "https://one.example/v2", None)).await.unwrap();
    assert_eq!(stored(&id).as_deref(), Some(KEY), "an edit keeps the key");
    save(Some(&id), provider(ProviderKind::Compatible, "https://two.example/v1", None)).await.unwrap();
    assert_eq!(stored(&id), None, "a new server must not receive the old key");
    assert!(!providers::get(&s.pool, &id).await.unwrap().has_key);
    save(Some(&id), provider(ProviderKind::Compatible, "https://two.example/v1", Some(KEY))).await.unwrap();

    s.pool.close().await;
    for file in std::fs::read_dir(s.dir.path()).unwrap() {
        let path: PathBuf = file.unwrap().path();
        if path.is_file() {
            let bytes = std::fs::read(&path).unwrap();
            assert!(!bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()), "found the key in {path:?}");
        }
    }
}

#[tokio::test]
async fn unsafe_provider_settings_are_rejected() {
    let s = setup().await;
    let save = async |url: &str, key: Option<&str>| {
        providers::save(&s.pool, &s.secrets, &USER, None, provider(ProviderKind::Compatible, url, key)).await
    };
    for url in
        ["http://example.com", "ftp://example.com", "https://user:pw@example.com", "https://example.com?key=1", "x"]
    {
        assert!(matches!(save(url, None).await, Err(Error::Validation(_))), "{url} was accepted");
    }
    assert!(save("http://192.168.1.5:8000/v1", Some(KEY)).await.is_err(), "keys need https");
    assert!(save("https://example.com", Some("sk bad\nkey")).await.is_err());
    save("http://192.168.1.5:8000/v1", None).await.unwrap();
    assert!(matches!(save("http://192.168.1.5:8000/v1", None).await, Err(Error::Conflict(_))), "duplicate name");
}

#[tokio::test]
async fn deleting_a_provider_removes_its_key_but_keeps_usage() {
    let server = serve(vec![completion("Hi")]).await;
    let s = setup().await;
    let model = s.model(ProviderKind::Compatible, &server, "m").await;
    assert_eq!(providers::default_model(&s.pool).await.unwrap().unwrap().id, model, "the first model is the default");
    s.chat(&model, &tools_request()).await.0.unwrap();
    let id = providers::list(&s.pool).await.unwrap()[0].id.clone();
    providers::delete(&s.pool, &s.secrets, &USER, &id).await.unwrap();
    assert!(s.secrets.get(&id).unwrap().is_none());
    assert!(providers::models(&s.pool).await.unwrap().is_empty());
    assert_eq!(providers::usage(&s.pool, 30).await.unwrap()[0].requests, 1);
}
