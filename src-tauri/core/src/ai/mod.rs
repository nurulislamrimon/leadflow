//! Provider-independent access to language models. The rest of the application
//! uses `client::chat` and the types here; only the adapters know wire formats.

mod anthropic;
mod chat_completions;
pub mod client;
mod gemini;
mod openai;
pub mod providers;
pub mod secrets;
mod transport;
mod types;

pub use types::*;
