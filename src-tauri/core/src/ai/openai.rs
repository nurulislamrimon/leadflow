//! OpenAI Responses API. Newer OpenAI models only support tools here, not
//! through Chat Completions. Nothing is stored on OpenAI's side.

use serde_json::{Value, json};

use super::{
    AiError, ChatRequest, ChatResponse, Message, Native, RemoteModel, StopReason, ToolCall, Usage,
    secrets::Secret,
    transport::{Adapter, Parser, Target, arguments, list, response, stream_error, system_prompt, tokens},
};

const FORMAT: &str = "openai";

pub struct Responses;

impl Adapter for Responses {
    fn path(&self, _: &Target) -> String {
        "/responses".into()
    }

    fn body(&self, target: &Target, request: &ChatRequest) -> Value {
        let mut body = json!({
            "model": target.model,
            "stream": target.streaming,
            "store": false,
            "input": request.messages.iter().flat_map(|m| items(target, m)).collect::<Vec<_>>(),
        });
        let system = system_prompt(target, request);
        if !system.is_empty() {
            body["instructions"] = json!(system);
        }
        if let Some(max) = request.max_tokens.or(target.max_output_tokens) {
            body["max_output_tokens"] = json!(max);
        }
        if let Some(temperature) = request.temperature.filter(|_| target.temperature) {
            body["temperature"] = json!(temperature);
        }
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    json!({"type": "function", "name": t.name, "description": t.description,
                           "parameters": t.parameters, "strict": false})
                })
                .collect();
        }
        if let Some(schema) = request.output_schema.as_ref().filter(|_| target.structured) {
            body["text"] =
                json!({"format": {"type": "json_schema", "name": "answer", "schema": schema, "strict": true}});
        }
        body
    }

    fn parser(&self, target: &Target) -> Box<dyn Parser> {
        Box::new(ResponseParser { model: target.model.clone(), key: target.key.clone(), ..Default::default() })
    }

    fn models(&self, body: &Value) -> Vec<RemoteModel> {
        // The list has ids only and includes audio, image and embedding models.
        const OTHER: &[&str] = &[
            "embedding",
            "whisper",
            "tts",
            "dall-e",
            "image",
            "audio",
            "realtime",
            "moderation",
            "transcribe",
            "sora",
        ];
        list(body, "data")
            .filter_map(|m| m.get("id")?.as_str())
            .filter(|id| !OTHER.iter().any(|o| id.contains(o)))
            .map(|id| RemoteModel {
                model: id.into(),
                name: id.into(),
                supports_tools: Some(true),
                supports_structured: Some(true),
                // Reasoning models reject it, and the list does not say which those are.
                supports_temperature: Some(false),
                ..Default::default()
            })
            .collect()
    }
}

fn items(target: &Target, message: &Message) -> Vec<Value> {
    match message {
        Message::User { text } => vec![json!({"role": "user", "content": text})],
        Message::Assistant { native: Some(n), .. } if n.format == FORMAT && n.model == target.model => {
            n.value.as_array().cloned().unwrap_or_default()
        }
        Message::Assistant { text, tool_calls, .. } => {
            let text = (!text.is_empty()).then(|| json!({"role": "assistant", "content": text}));
            let calls = tool_calls.iter().map(|c| {
                json!({"type": "function_call", "call_id": c.id, "name": c.name, "arguments": c.arguments.to_string()})
            });
            text.into_iter().chain(calls).collect()
        }
        Message::ToolResults { results } => results
            .iter()
            .map(|r| {
                let output = if r.is_error { format!("Error: {}", r.content) } else { r.content.clone() };
                json!({"type": "function_call_output", "call_id": r.call_id, "output": output})
            })
            .collect(),
    }
}

#[derive(Default)]
struct ResponseParser {
    model: String,
    /// Only used to keep the key out of error messages.
    key: Option<Secret>,
    items: Vec<Value>,
    refused: bool,
    /// The final response object.
    last: Option<Value>,
}

impl Parser for ResponseParser {
    fn event(&mut self, event: &Value) -> Result<Option<String>, AiError> {
        match event.get("type").and_then(Value::as_str).unwrap_or_default() {
            "response.output_text.delta" => return Ok(event["delta"].as_str().map(str::to_owned)),
            "response.refusal.delta" | "response.refusal.done" => self.refused = true,
            "response.output_item.done" => self.items.push(event["item"].clone()),
            "response.completed" | "response.incomplete" => self.last = Some(event["response"].clone()),
            "response.failed" => return Err(stream_error(&event["response"]["error"], self.key.as_ref())),
            "error" => return Err(stream_error(event.get("error").unwrap_or(event), self.key.as_ref())),
            // The whole answer at once, when streaming is off.
            _ if event["object"] == "response" => {
                if event["status"] == "failed" {
                    return Err(stream_error(&event["error"], self.key.as_ref()));
                }
                self.items = list(event, "output").cloned().collect();
                self.last = Some(event.clone());
                return Ok(Some(output_text(&self.items)));
            }
            _ => {}
        }
        Ok(None)
    }

    fn finish(self: Box<Self>) -> Result<ChatResponse, AiError> {
        let this = *self;
        let last = this.last.ok_or(AiError::Network)?;
        let calls: Vec<ToolCall> = this
            .items
            .iter()
            .filter(|i| i["type"] == "function_call")
            .map(|i| ToolCall {
                id: i["call_id"].as_str().unwrap_or_default().into(),
                name: i["name"].as_str().unwrap_or_default().into(),
                arguments: arguments(i["arguments"].as_str().unwrap_or_default()),
            })
            .collect();
        let refused =
            this.refused || this.items.iter().flat_map(|i| list(i, "content")).any(|c| c["type"] == "refusal");
        let stop = match last.pointer("/incomplete_details/reason").and_then(Value::as_str) {
            Some("max_output_tokens") => StopReason::MaxTokens,
            Some("content_filter") => StopReason::Refused,
            Some(_) => StopReason::Other,
            None if refused => StopReason::Refused,
            None if !calls.is_empty() => StopReason::ToolUse,
            None => StopReason::Finished,
        };
        let usage = Usage {
            input_tokens: tokens(&last, "/usage/input_tokens"),
            cached_input_tokens: tokens(&last, "/usage/input_tokens_details/cached_tokens"),
            output_tokens: tokens(&last, "/usage/output_tokens"),
            reported_cost_micros: None,
        };
        let text = output_text(&this.items);
        let native = matches!(stop, StopReason::Finished | StopReason::ToolUse).then(|| Native {
            format: FORMAT.into(),
            model: this.model,
            value: Value::Array(this.items),
        });
        Ok(ChatResponse { usage, native, ..response(text, calls, stop) })
    }
}

fn output_text(items: &[Value]) -> String {
    items
        .iter()
        .filter(|i| i["type"] == "message")
        .flat_map(|i| list(i, "content"))
        .filter(|c| c["type"] == "output_text")
        .filter_map(|c| c["text"].as_str())
        .collect()
}
