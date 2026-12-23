//! Google Gemini generateContent API.

use reqwest::RequestBuilder;
use serde_json::{Value, json};

use super::{
    AiError, ChatRequest, ChatResponse, Message, Native, RemoteModel, StopReason, ToolCall, Usage,
    secrets::Secret,
    transport::{Adapter, Parser, Target, list, response, stream_error, system_prompt, tokens},
};

const FORMAT: &str = "gemini";

pub struct GenerateContent;

impl Adapter for GenerateContent {
    fn path(&self, target: &Target) -> String {
        let model = target.model.trim_start_matches("models/");
        if target.streaming {
            format!("/models/{model}:streamGenerateContent?alt=sse")
        } else {
            format!("/models/{model}:generateContent")
        }
    }

    fn authorize(&self, request: RequestBuilder, key: &str) -> RequestBuilder {
        // A header rather than the ?key= parameter, which would end up in logs.
        request.header("x-goog-api-key", key)
    }

    fn body(&self, target: &Target, request: &ChatRequest) -> Value {
        let mut config = json!({});
        if let Some(max) = request.max_tokens.or(target.max_output_tokens) {
            config["maxOutputTokens"] = json!(max);
        }
        if let Some(temperature) = request.temperature.filter(|_| target.temperature) {
            config["temperature"] = json!(temperature);
        }
        if let Some(schema) = request.output_schema.as_ref().filter(|_| target.structured) {
            config["responseMimeType"] = json!("application/json");
            config["responseJsonSchema"] = schema.clone();
        }
        let mut body = json!({
            "contents": request.messages.iter().map(|m| content(target, m)).collect::<Vec<_>>(),
            "generationConfig": config,
        });
        let system = system_prompt(target, request);
        if !system.is_empty() {
            body["systemInstruction"] = json!({"parts": [{"text": system}]});
        }
        if !request.tools.is_empty() {
            let declarations: Vec<_> = request
                .tools
                .iter()
                .map(|t| json!({"name": t.name, "description": t.description, "parametersJsonSchema": t.parameters}))
                .collect();
            body["tools"] = json!([{"functionDeclarations": declarations}]);
        }
        body
    }

    fn parser(&self, target: &Target) -> Box<dyn Parser> {
        Box::new(ContentParser { model: target.model.clone(), key: target.key.clone(), ..Default::default() })
    }

    fn models_path(&self) -> &'static str {
        "/models?pageSize=1000"
    }

    fn models(&self, body: &Value) -> Vec<RemoteModel> {
        list(body, "models")
            .filter(|m| list(m, "supportedGenerationMethods").any(|v| v == "generateContent"))
            .filter_map(|m| {
                let id = m.get("name")?.as_str()?.trim_start_matches("models/");
                Some(RemoteModel {
                    model: id.into(),
                    name: m.get("displayName").and_then(Value::as_str).unwrap_or(id).into(),
                    supports_tools: Some(true),
                    supports_structured: Some(true),
                    supports_temperature: Some(true),
                    context_window: m.get("inputTokenLimit").and_then(Value::as_i64),
                    max_output_tokens: m.get("outputTokenLimit").and_then(Value::as_i64),
                    ..Default::default()
                })
            })
            .collect()
    }
}

fn content(target: &Target, message: &Message) -> Value {
    match message {
        Message::User { text } => json!({"role": "user", "parts": [{"text": text}]}),
        Message::Assistant { native: Some(n), .. } if n.format == FORMAT && n.model == target.model => {
            json!({"role": "model", "parts": n.value})
        }
        Message::Assistant { text, tool_calls, .. } => {
            let text = (!text.is_empty()).then(|| json!({"text": text}));
            // These calls came from another model, so no real signature exists.
            // This is the value Google documents for that case.
            let calls = tool_calls.iter().map(|c| {
                json!({"functionCall": {"name": c.name, "args": c.arguments},
                       "thoughtSignature": "skip_thought_signature_validator"})
            });
            json!({"role": "model", "parts": text.into_iter().chain(calls).collect::<Vec<_>>()})
        }
        Message::ToolResults { results } => json!({"role": "user", "parts": results.iter().map(|r| {
            let key = if r.is_error { "error" } else { "result" };
            let mut part = json!({"functionResponse": {"name": r.name, "response": {(key): r.content}}});
            if !r.call_id.starts_with(LOCAL_ID) {
                part["functionResponse"]["id"] = json!(r.call_id);
            }
            part
        }).collect::<Vec<_>>()}),
    }
}

/// Marks ids made here for calls that arrived without one. Gemini then matches
/// results by name and order, and would not recognise ours.
const LOCAL_ID: &str = "local-";

#[derive(Default)]
struct ContentParser {
    model: String,
    /// Only used to keep the key out of error messages.
    key: Option<Secret>,
    parts: Vec<Value>,
    finish: Option<String>,
    blocked: bool,
    usage: Usage,
}

impl Parser for ContentParser {
    fn event(&mut self, event: &Value) -> Result<Option<String>, AiError> {
        if let Some(error) = event.get("error") {
            return Err(stream_error(error, self.key.as_ref()));
        }
        self.blocked |= event.pointer("/promptFeedback/blockReason").is_some();
        if let Some(usage) = event.get("usageMetadata") {
            self.usage = Usage {
                input_tokens: tokens(usage, "/promptTokenCount") + tokens(usage, "/toolUsePromptTokenCount"),
                cached_input_tokens: tokens(usage, "/cachedContentTokenCount"),
                output_tokens: tokens(usage, "/candidatesTokenCount") + tokens(usage, "/thoughtsTokenCount"),
                reported_cost_micros: None,
            };
        }
        let candidate = &event["candidates"][0];
        if let Some(reason) = candidate["finishReason"].as_str() {
            self.finish = Some(reason.into());
        }
        let mut text = String::new();
        for part in list(&candidate["content"], "parts") {
            if part["thought"] != true {
                text += part["text"].as_str().unwrap_or_default();
            }
            // Parts are kept separate: a signed part must not be merged with others.
            self.parts.push(part.clone());
        }
        Ok(Some(text))
    }

    fn finish(self: Box<Self>) -> Result<ChatResponse, AiError> {
        let this = *self;
        let calls: Vec<ToolCall> = this
            .parts
            .iter()
            .filter_map(|p| p.get("functionCall"))
            .enumerate()
            .map(|(i, call)| ToolCall {
                id: call["id"].as_str().map_or_else(|| format!("{LOCAL_ID}{i}"), str::to_owned),
                name: call["name"].as_str().unwrap_or_default().into(),
                arguments: call.get("args").cloned().unwrap_or_else(|| json!({})),
            })
            .collect();
        let stop = match this.finish.as_deref() {
            _ if this.blocked => StopReason::Refused,
            // Gemini reports STOP for tool calls too.
            Some("STOP") if !calls.is_empty() => StopReason::ToolUse,
            Some("STOP") => StopReason::Finished,
            Some("MAX_TOKENS") => StopReason::MaxTokens,
            Some("SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII") => StopReason::Refused,
            Some(_) => StopReason::Other,
            None => return Err(AiError::Network),
        };
        let text = this.parts.iter().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect();
        let native = matches!(stop, StopReason::Finished | StopReason::ToolUse).then(|| Native {
            format: FORMAT.into(),
            model: this.model,
            value: Value::Array(this.parts),
        });
        Ok(ChatResponse { usage: this.usage, native, ..response(text, calls, stop) })
    }
}
