//! Anthropic Messages API.

use reqwest::RequestBuilder;
use serde_json::{Value, json};

use super::{
    AiError, ChatRequest, ChatResponse, Message, Native, RemoteModel, StopReason, ToolCall, Usage,
    secrets::Secret,
    transport::{Adapter, Parser, Target, arguments, list, response, stream_error, system_prompt, tokens},
};

const FORMAT: &str = "anthropic";

pub struct Messages;

impl Adapter for Messages {
    fn path(&self, _: &Target) -> String {
        "/messages".into()
    }

    fn authorize(&self, request: RequestBuilder, key: &str) -> RequestBuilder {
        request.header("x-api-key", key)
    }

    fn prepare(&self, request: RequestBuilder) -> RequestBuilder {
        request.header("anthropic-version", "2026-10-21")
    }

    /// Temperature is never sent: this API version rejects it for every model.
    fn body(&self, target: &Target, request: &ChatRequest) -> Value {
        let mut body = json!({
            "model": target.model,
            "max_tokens": request.max_tokens.or(target.max_output_tokens).unwrap_or(16_000),
            "stream": target.streaming,
            "messages": request.messages.iter().map(|m| message(target, m)).collect::<Vec<_>>(),
        });
        let system = system_prompt(target, request);
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.parameters}))
                .collect();
        }
        if let Some(schema) = request.output_schema.as_ref().filter(|_| target.structured) {
            body["output_config"] = json!({"format": {"type": "json_schema", "schema": schema}});
        }
        body
    }

    fn parser(&self, target: &Target) -> Box<dyn Parser> {
        Box::new(MessageParser { model: target.model.clone(), key: target.key.clone(), ..Default::default() })
    }

    fn models_path(&self) -> &'static str {
        "/models?limit=1000"
    }

    fn models(&self, body: &Value) -> Vec<RemoteModel> {
        list(body, "data")
            .filter_map(|m| {
                let id = m.get("id")?.as_str()?;
                Some(RemoteModel {
                    model: id.into(),
                    name: m.get("display_name").and_then(Value::as_str).unwrap_or(id).into(),
                    supports_tools: Some(true),
                    supports_structured: m
                        .pointer("/capabilities/structured_outputs/supported")
                        .and_then(Value::as_bool),
                    supports_temperature: Some(false),
                    context_window: m.get("max_input_tokens").and_then(Value::as_i64),
                    max_output_tokens: m.get("max_tokens").and_then(Value::as_i64),
                    ..Default::default()
                })
            })
            .collect()
    }
}

fn message(target: &Target, message: &Message) -> Value {
    match message {
        Message::User { text } => json!({"role": "user", "content": text}),
        Message::Assistant { native: Some(n), .. } if n.format == FORMAT && n.model == target.model => {
            json!({"role": "assistant", "content": n.value})
        }
        Message::Assistant { text, tool_calls, .. } => {
            let text = (!text.is_empty()).then(|| json!({"type": "text", "text": text}));
            let calls = tool_calls
                .iter()
                .map(|c| json!({"type": "tool_use", "id": c.id, "name": c.name, "input": input(&c.arguments)}));
            json!({"role": "assistant", "content": text.into_iter().chain(calls).collect::<Vec<_>>()})
        }
        Message::ToolResults { results } => json!({"role": "user", "content": results.iter().map(|r| json!({
            "type": "tool_result", "tool_use_id": r.call_id, "content": r.content, "is_error": r.is_error,
        })).collect::<Vec<_>>()}),
    }
}

/// The API only accepts an object here, so malformed input is wrapped in one.
fn input(arguments: &Value) -> Value {
    if arguments.is_object() { arguments.clone() } else { json!({"INVALID_JSON": arguments}) }
}

#[derive(Default)]
struct MessageParser {
    model: String,
    /// Only used to keep the key out of error messages.
    key: Option<Secret>,
    /// Content blocks, rebuilt so the turn can be sent back unchanged.
    blocks: Vec<Value>,
    partial_input: String,
    stop: Option<String>,
    usage: Usage,
    done: bool,
}

impl MessageParser {
    fn read_usage(&mut self, usage: &Value) {
        if usage.get("input_tokens").is_some_and(Value::is_number) {
            self.usage.cached_input_tokens = tokens(usage, "/cache_read_input_tokens");
            self.usage.input_tokens = tokens(usage, "/input_tokens")
                + self.usage.cached_input_tokens
                + tokens(usage, "/cache_creation_input_tokens");
        }
        self.usage.output_tokens = self.usage.output_tokens.max(tokens(usage, "/output_tokens"));
    }

    fn append(&mut self, field: &str, delta: &Value) {
        if let (Some(block), Some(text)) = (self.blocks.last_mut(), delta.get(field).and_then(Value::as_str)) {
            let current = block.get(field).and_then(Value::as_str).unwrap_or_default();
            block[field] = json!(format!("{current}{text}"));
        }
    }
}

impl Parser for MessageParser {
    fn event(&mut self, event: &Value) -> Result<Option<String>, AiError> {
        match event.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message_start" => self.read_usage(&event["message"]["usage"]),
            "content_block_start" => {
                self.blocks.push(event["content_block"].clone());
                self.partial_input.clear();
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        self.append("text", delta);
                        return Ok(delta["text"].as_str().map(str::to_owned));
                    }
                    "thinking_delta" => self.append("thinking", delta),
                    "signature_delta" => self.append("signature", delta),
                    "input_json_delta" => self.partial_input += delta["partial_json"].as_str().unwrap_or_default(),
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(block) = self.blocks.last_mut().filter(|b| b["type"] == "tool_use") {
                    block["input"] = input(&arguments(&self.partial_input));
                }
            }
            "message_delta" => {
                self.stop = event["delta"]["stop_reason"].as_str().map(str::to_owned);
                self.read_usage(&event["usage"]);
            }
            "message_stop" => self.done = true,
            // The whole answer at once, when streaming is off.
            "message" => {
                self.blocks = list(event, "content").cloned().collect();
                self.stop = event["stop_reason"].as_str().map(str::to_owned);
                self.read_usage(&event["usage"]);
                self.done = true;
                let text: String = self.blocks.iter().filter_map(|b| b.get("text")?.as_str()).collect();
                return Ok(Some(text));
            }
            "error" => return Err(stream_error(&event["error"], self.key.as_ref())),
            _ => {}
        }
        Ok(None)
    }

    fn finish(self: Box<Self>) -> Result<ChatResponse, AiError> {
        let this = *self;
        if !this.done {
            return Err(AiError::Network);
        }
        let stop = match this.stop.as_deref() {
            Some("end_turn" | "stop_sequence") => StopReason::Finished,
            Some("tool_use") => StopReason::ToolUse,
            Some("max_tokens" | "model_context_window_exceeded") => StopReason::MaxTokens,
            Some("refusal") => StopReason::Refused,
            // Includes schema_enforcement_failed, whose content must not be used.
            _ => StopReason::Other,
        };
        let text = this.blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
        let calls = this
            .blocks
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| ToolCall {
                id: b["id"].as_str().unwrap_or_default().into(),
                name: b["name"].as_str().unwrap_or_default().into(),
                arguments: b["input"].clone(),
            })
            .collect();
        let native = matches!(stop, StopReason::Finished | StopReason::ToolUse).then(|| Native {
            format: FORMAT.into(),
            model: this.model,
            value: Value::Array(this.blocks),
        });
        Ok(ChatResponse { usage: this.usage, native, ..response(text, calls, stop) })
    }
}
