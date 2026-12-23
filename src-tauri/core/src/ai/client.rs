//! The single entry point for talking to a model.

use std::time::{Duration, Instant};

use sqlx::SqlitePool;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use super::{
    AiError, ChatEvent, ChatRequest, ChatResponse,
    providers::{self, Model, Secrets, UsageRow},
    transport,
};
use crate::{Error, Result};

const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];
/// Longer waits are reported to the user instead of silently holding the request.
const MAX_WAIT: Duration = Duration::from_secs(60);

pub struct Reply {
    pub response: ChatResponse,
    /// The model that answered, which differs from the requested one after a fallback.
    pub model: Model,
}

/// Sends a request, retrying temporary failures and then moving to the model's
/// fallback if the user configured one. Both are announced through `on_event`.
/// Once any text has been shown, a failure is final: retrying would repeat it.
pub async fn chat(
    pool: &SqlitePool,
    secrets: &Secrets,
    model_id: &str,
    purpose: &str,
    request: &ChatRequest,
    cancel: &CancellationToken,
    on_event: &mut (dyn FnMut(ChatEvent) + Send),
) -> Result<Reply> {
    let mut model = providers::model(pool, model_id).await?;
    // One fallback, not a chain, so two models cannot hand a request back and forth.
    let mut fallback = model.fallback_model_id.clone();
    loop {
        let error = match attempt(pool, secrets, &model, purpose, request, cancel, on_event).await {
            Ok(response) => return Ok(Reply { response, model }),
            Err((error, false)) if error_is_transient(&error) => error,
            Err((error, _)) => return Err(error),
        };
        let Some(next) = fallback.take() else { return Err(error) };
        let next = providers::model(pool, &next).await?;
        on_event(ChatEvent::Switched { from: model.name, to: next.name.clone(), reason: error.to_string() });
        model = next;
    }
}

fn error_is_transient(error: &Error) -> bool {
    matches!(error, Error::Ai(e) if e.is_transient())
}

/// Tries one model. The flag in the error says whether text was already shown.
async fn attempt(
    pool: &SqlitePool,
    secrets: &Secrets,
    model: &Model,
    purpose: &str,
    request: &ChatRequest,
    cancel: &CancellationToken,
    on_event: &mut (dyn FnMut(ChatEvent) + Send),
) -> std::result::Result<ChatResponse, (Error, bool)> {
    let early = |e: Error| (e, false);
    if !request.tools.is_empty() && !model.supports_tools {
        let message = format!("{} cannot use tools. Choose another model for this agent.", model.name);
        return Err(early(AiError::NotConfigured(message).into()));
    }
    let target = providers::model_target(pool, secrets, model).await.map_err(early)?;
    let mut retries = RETRY_DELAYS.iter();
    loop {
        let started = Instant::now();
        let mut shown = false;
        let mut on_text = |text| {
            shown = true;
            on_event(ChatEvent::Text { text });
        };
        let result = tokio::select! {
            biased;
            () = cancel.cancelled() => Err(AiError::Cancelled),
            result = transport::chat(&target, request, &mut on_text) => result,
        };
        let status = result.as_ref().map_or_else(AiError::code, |_| "ok");
        let usage = result.as_ref().map(|r| r.usage).unwrap_or_default();
        let row = UsageRow { model, purpose, status, usage, duration: started.elapsed() };
        // The answer has been paid for, so a bookkeeping failure must not discard it.
        if let Err(error) = save_outcome(pool, row, result.as_ref().err()).await {
            tracing::error!(?error, "could not record AI usage");
        }
        let error = match result {
            Ok(response) => return Ok(response),
            Err(error) => error,
        };
        tracing::warn!(provider = %model.provider_name, model = %model.model, code = error.code(), "AI request failed");
        if shown || !error.is_transient() {
            return Err((error.into(), shown));
        }
        let Some(delay) = retries.next() else { return Err(early(error.into())) };
        let delay = match &error {
            AiError::RateLimited(Some(wait)) => *wait.max(delay),
            _ => *delay,
        };
        if delay > MAX_WAIT {
            return Err(early(error.into()));
        }
        on_event(ChatEvent::Retrying { reason: error.to_string(), delay_secs: delay.as_secs().max(1) });
        tokio::select! {
            () = cancel.cancelled() => return Err(early(AiError::Cancelled.into())),
            () = sleep(delay) => {}
        }
    }
}

async fn save_outcome(pool: &SqlitePool, row: UsageRow<'_>, error: Option<&AiError>) -> Result<()> {
    let provider = row.model.provider_id.clone();
    providers::record_usage(&mut *pool.acquire().await?, row).await?;
    // Only failures that say something about the provider affect its health.
    match error {
        None => providers::record_health(pool, &provider, None).await,
        Some(e) if e.is_transient() || matches!(e, AiError::Auth | AiError::Denied(_)) => {
            providers::record_health(pool, &provider, Some(&Error::Ai(e.clone()))).await
        }
        Some(_) => Ok(()),
    }
}
