//! The Chat Completions format, as spoken by DeepSeek, OpenRouter, Ollama and
//! most self-hosted servers.

use serde_json::{Value, json};

use super::{
    AiError, ChatRequest, ChatResponse, Message, Native, ProviderKind, RemoteModel, StopReason, ToolCall, Usage,
    secrets::Secret,
    transport::{Adapter, Parser, Target, arguments, list, response, stream_error, system_prompt, tokens},
};

const FORMAT: &str = "chat_completions";
/// Hidden reasoning that these servers expect back with the turn it belongs to.
const REASONING: [&str; 2] = ["reasoning_content", "reasoning_details"];

pub struct ChatCompletions;

impl Adapter for ChatCompletions {
    fn path(&self, _: &Target) -> String {
        "/chat/completions".into()
    }

    fn body(&self, target: &Target, request: &ChatRequest) -> Value {
        let system = system_prompt(target, request);
        let system = (!system.is_empty()).then(|| json!({"role": "system", "content": system}));
        let messages: Vec<_> =
            system.into_iter().chain(request.messages.iter().flat_map(|m| messages(target, m))).collect();
        let mut body = json!({"model": target.model, "messages": messages, "stream": target.streaming});
        if target.streaming {
            body["stream_options"] = json!({"include_usage": true});
        }
        if let Some(max) = request.max_tokens.or(target.max_output_tokens) {
            body["max_tokens"] = json!(max);
        }
        if let Some(temperature) = request.temperature.filter(|_| target.temperature) {
            body["temperature"] = json!(temperature);
        }
        if !request.tools.is_empty() {
            body["tools"] = request
                .tools
                .iter()
                .map(|t| {
                    json!({"type": "function", "function":
                        {"name": t.name, "description": t.description, "parameters": t.parameters}})
                })
                .collect();
        }
        if let Some(schema) = &request.output_schema {
            if target.structured {
                body["response_format"] = json!({"type": "json_schema",
                    "json_schema": {"name": "answer", "schema": schema, "strict": true}});
            } else if target.kind == ProviderKind::DeepSeek {
                body["response_format"] = json!({"type": "json_object"});
            }
        }
        body
    }

    fn parser(&self, target: &Target) -> Box<dyn Parser> {
        Box::new(CompletionParser { model: target.model.clone(), key: target.key.clone(), ..Default::default() })
    }

    fn models(&self, body: &Value) -> Vec<RemoteModel> {
        list(body, "data")
            .filter_map(|m| {
                let id = m.get("id")?.as_str()?;
                // The fields below the name are OpenRouter's.
                let parameters = m.get("supported_parameters").and_then(Value::as_array);
                let supports = |name: &str| parameters.map(|p| p.iter().any(|v| v == name));
                Some(RemoteModel {
                    model: id.into(),
                    name: m.get("name").and_then(Value::as_str).unwrap_or(id).into(),
                    supports_tools: supports("tools"),
                    supports_structured: supports("structured_outputs"),
                    supports_temperature: supports("temperature"),
                    context_window: m.get("context_length").and_then(Value::as_i64),
                    max_output_tokens: m.pointer("/top_provider/max_completion_tokens").and_then(Value::as_i64),
                    input_price: price(m, "/pricing/prompt"),
                    cached_input_price: price(m, "/pricing/input_cache_read"),
                    output_price: price(m, "/pricing/completion"),
                })
            })
            .collect()
    }
}

/// OpenRouter lists dollars per token as text. A negative price means "varies".
fn price(model: &Value, pointer: &str) -> Option<i64> {
    let dollars: f64 = model.pointer(pointer)?.as_str()?.parse().ok()?;
    (0.0..1.0).contains(&dollars).then(|| (dollars * 1e12).round() as i64)
}

fn messages(target: &Target, message: &Message) -> Vec<Value> {
    match message {
        Message::User { text } => vec![json!({"role": "user", "content": text})],
        Message::Assistant { text, tool_calls, native } => {
            let mut turn = json!({"role": "assistant", "content": text});
            if !tool_calls.is_empty() {
                turn["tool_calls"] = tool_calls
                    .iter()
                    .map(|c| {
                        json!({"id": c.id, "type": "function",
                               "function": {"name": c.name, "arguments": c.arguments.to_string()}})
                    })
                    .collect();
            }
            if let Some(native) = native.as_ref().filter(|n| n.format == FORMAT && n.model == target.model) {
                for field in REASONING {
                    if let Some(value) = native.value.get(field) {
                        turn[field] = value.clone();
                    }
                }
            }
            vec![turn]
        }
        Message::ToolResults { results } => results
            .iter()
            .map(|r| {
                let content = if r.is_error { format!("Error: {}", r.content) } else { r.content.clone() };
                json!({"role": "tool", "tool_call_id": r.call_id, "content": content})
            })
            .collect(),
    }
}

#[derive(Default)]
struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

#[derive(Default)]
struct CompletionParser {
    model: String,
    /// Only used to keep the key out of error messages.
    key: Option<Secret>,
    text: String,
    calls: Vec<PartialCall>,
    refused: bool,
    reasoning_content: String,
    reasoning_details: Vec<Value>,
    finish: Option<String>,
    usage: Usage,
}

impl Parser for CompletionParser {
    fn event(&mut self, event: &Value) -> Result<Option<String>, AiError> {
        if let Some(error) = event.get("error").or_else(|| event.pointer("/choices/0/error")).filter(|e| !e.is_null()) {
            return Err(stream_error(error, self.key.as_ref()));
        }
        if let Some(usage) = event.get("usage").filter(|u| u.is_object()) {
            self.usage = Usage {
                input_tokens: tokens(usage, "/prompt_tokens"),
                cached_input_tokens: tokens(usage, "/prompt_tokens_details/cached_tokens")
                    .max(tokens(usage, "/prompt_cache_hit_tokens")),
                output_tokens: tokens(usage, "/completion_tokens"),
                reported_cost_micros: usage
                    .get("cost")
                    .and_then(Value::as_f64)
                    .filter(|c| (0.0..1e6).contains(c))
                    .map(|c| (c * 1e6).round() as i64),
            };
        }
        let choice = &event["choices"][0];
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish = Some(reason.into());
        }
        // `message` is the whole answer at once, when streaming is off.
        let delta = choice.get("delta").or_else(|| choice.get("message")).unwrap_or(&Value::Null);
        self.reasoning_content += delta["reasoning_content"].as_str().unwrap_or_default();
        self.reasoning_details.extend(list(delta, "reasoning_details").cloned());
        self.refused |= delta["refusal"].as_str().is_some_and(|r| !r.is_empty());
        for (position, call) in list(delta, "tool_calls").enumerate() {
            let index = call["index"].as_u64().map_or(position, |i| i as usize);
            if index > 127 {
                return Err(AiError::BadResponse("it had too many tool calls".into()));
            }
            while self.calls.len() <= index {
                self.calls.push(PartialCall::default());
            }
            let partial = &mut self.calls[index];
            if let Some(id) = call["id"].as_str().filter(|_| partial.id.is_empty()) {
                partial.id = id.into();
            }
            if let Some(name) = call["function"]["name"].as_str().filter(|_| partial.name.is_empty()) {
                partial.name = name.into();
            }
            match &call["function"]["arguments"] {
                Value::String(text) => partial.arguments += text,
                Value::Object(whole) => partial.arguments = Value::Object(whole.clone()).to_string(),
                _ => {}
            }
        }
        let text = delta["content"].as_str().unwrap_or_default();
        self.text += text;
        Ok(Some(text.into()))
    }

    fn finish(self: Box<Self>) -> Result<ChatResponse, AiError> {
        let this = *self;
        let calls: Vec<ToolCall> = this
            .calls
            .into_iter()
            .enumerate()
            .filter(|(_, c)| !c.name.is_empty())
            .map(|(i, c)| ToolCall {
                id: if c.id.is_empty() { format!("call_{i}") } else { c.id },
                name: c.name,
                arguments: arguments(&c.arguments),
            })
            .collect();
        let stop = match this.finish.as_deref() {
            None => return Err(AiError::Network),
            Some("length") => StopReason::MaxTokens,
            Some("content_filter") => StopReason::Refused,
            _ if this.refused => StopReason::Refused,
            // Some servers report "stop" even when they ask for a tool.
            Some("tool_calls" | "stop") if !calls.is_empty() => StopReason::ToolUse,
            Some("stop") => StopReason::Finished,
            Some(_) => StopReason::Other,
        };
        let mut reasoning = json!({});
        if !this.reasoning_content.is_empty() {
            reasoning["reasoning_content"] = json!(this.reasoning_content);
        }
        if !this.reasoning_details.is_empty() {
            reasoning["reasoning_details"] = json!(this.reasoning_details);
        }
        let native =
            (reasoning != json!({})).then(|| Native { format: FORMAT.into(), model: this.model, value: reasoning });
        Ok(ChatResponse { usage: this.usage, native, ..response(this.text, calls, stop) })
    }
}
