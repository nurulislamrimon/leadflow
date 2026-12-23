//! LeadFlow domain logic and persistence. This crate knows nothing about Tauri,
//! so it can be tested without a window and reused by agents and workflows.

pub mod ai;
pub mod audit;
pub mod crm;
pub mod db;
mod error;
pub mod settings;
mod validate;

pub use audit::Actor;
pub use error::{Error, Result};
pub use sqlx::SqlitePool;
pub use tokio_util::sync::CancellationToken;
