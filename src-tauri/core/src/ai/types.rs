use std::time::Duration;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
    DeepSeek,
    OpenRouter,
    Ollama,
    /// Any other server that speaks the Chat Completions format.
    Compatible,
}

impl ProviderKind {
    pub fn parse(value: &str) -> Option<Self> {
        serde_json::from_value(Value::String(value.into())).ok()
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::DeepSeek => "deepseek",
            Self::OpenRouter => "openrouter",
            Self::Ollama => "ollama",
            Self::Compatible => "compatible",
        }
    }

    pub fn default_url(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com/v1"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/v1beta"),
            Self::DeepSeek => Some("https://api.deepseek.com"),
            Self::OpenRouter => Some("https://openrouter.ai/api/v1"),
            Self::Ollama => Some("http://localhost:11434/v1"),
            Self::Compatible => None,
        }
    }

    pub fn requires_key(self) -> bool {
        !matches!(self, Self::Ollama | Self::Compatible)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub system: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    /// Ask for JSON matching this schema. Read it with `ChatResponse::json`.
    pub output_schema: Option<Value>,
    pub max_tokens: Option<u32>,
    /// Ignored, with no error, by models that do not accept it.
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Message {
    User {
        text: String,
    },
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
        native: Option<Native>,
    },
    /// Results for every call in the preceding assistant message, in the same order.
    ToolResults {
        results: Vec<ToolResult>,
    },
}

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Self::User { text: text.into() }
    }
}

/// The assistant turn exactly as the provider produced it. Reasoning models
/// reject a tool conversation whose hidden reasoning was dropped, so the turn is
/// sent back unchanged to the same model and rebuilt from plain fields for others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Native {
    pub format: String,
    pub model: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

/// A tool call the model asked for. The arguments are untrusted: they may not
/// even be an object, and must be parsed and authorised before anything runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub name: String,
    pub content: String,
    pub is_error: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    Finished,
    ToolUse,
    /// The answer was cut off by the token limit.
    MaxTokens,
    Refused,
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Usage {
    /// Includes `cached_input_tokens`.
    pub input_tokens: i64,
    pub cached_input_tokens: i64,
    pub output_tokens: i64,
    /// What the provider says it charged, when it says so.
    pub reported_cost_micros: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatResponse {
    pub text: String,
    /// Empty unless `stop` is `ToolUse`: calls from a cut-off or refused turn must not run.
    pub tool_calls: Vec<ToolCall>,
    pub stop: StopReason,
    pub usage: Usage,
    pub native: Option<Native>,
}

impl ChatResponse {
    /// Parses structured output. The caller's type is the validation.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, AiError> {
        if self.stop != StopReason::Finished {
            return Err(AiError::BadResponse("the answer was incomplete".into()));
        }
        let text = self.text.trim();
        let text = text
            .strip_prefix("```json")
            .or_else(|| text.strip_prefix("```"))
            .and_then(|t| t.strip_suffix("```"))
            .unwrap_or(text);
        serde_json::from_str(text)
            .map_err(|e| AiError::BadResponse(format!("the answer was not the expected JSON ({e})")))
    }

    pub fn into_message(self) -> Message {
        Message::Assistant { text: self.text, tool_calls: self.tool_calls, native: self.native }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Text {
        text: String,
    },
    /// A request failed and is about to be sent again.
    Retrying {
        reason: String,
        delay_secs: u64,
    },
    /// The configured fallback model takes over from here.
    Switched {
        from: String,
        to: String,
        reason: String,
    },
}

/// Failures in terms the user can act on. Provider text is included only where
/// it cannot contain credentials.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AiError {
    #[error("The API key was rejected. Check it in AI Providers.")]
    Auth,
    #[error("The provider refused access. Check your plan, billing and model permissions. {0}")]
    Denied(String),
    #[error("The provider's rate limit was reached. Try again {}.", wait(.0))]
    RateLimited(Option<Duration>),
    #[error("The provider did not respond in time.")]
    Timeout,
    #[error("The provider is temporarily unavailable.")]
    Unavailable,
    #[error("Could not reach the provider. Check your connection and the address.")]
    Network,
    #[error("The model or address was not found. {0}")]
    NotFound(String),
    #[error("The provider rejected the request. {0}")]
    InvalidRequest(String),
    #[error("The provider sent an unusable answer: {0}.")]
    BadResponse(String),
    #[error("Stopped.")]
    Cancelled,
    #[error("{0}")]
    NotConfigured(String),
    #[error("The system's secure key storage is not available: {0}")]
    KeyStorage(String),
}

fn wait(delay: &Option<Duration>) -> String {
    delay.map_or_else(|| "later".into(), |d| format!("in {} seconds", d.as_secs().max(1)))
}

impl AiError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Auth => "ai_auth",
            Self::Denied(_) => "ai_denied",
            Self::RateLimited(_) => "ai_rate_limited",
            Self::Timeout => "ai_timeout",
            Self::Unavailable => "ai_unavailable",
            Self::Network => "ai_network",
            Self::NotFound(_) => "ai_not_found",
            Self::InvalidRequest(_) => "ai_invalid_request",
            Self::BadResponse(_) => "ai_bad_response",
            Self::Cancelled => "ai_cancelled",
            Self::NotConfigured(_) => "ai_not_configured",
            Self::KeyStorage(_) => "ai_key_storage",
        }
    }

    /// Whether the same request could succeed later without any change.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::RateLimited(_) | Self::Timeout | Self::Unavailable | Self::Network)
    }
}

/// What a provider says about one of its models. Unknown facts are `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RemoteModel {
    pub model: String,
    pub name: String,
    pub supports_tools: Option<bool>,
    pub supports_structured: Option<bool>,
    pub supports_temperature: Option<bool>,
    pub context_window: Option<i64>,
    pub max_output_tokens: Option<i64>,
    pub input_price: Option<i64>,
    pub cached_input_price: Option<i64>,
    pub output_price: Option<i64>,
}
