//! Provider and model configuration.

use std::{sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection, SqlitePool};
use url::{Host, Url};

use super::{
    AiError, ProviderKind, RemoteModel,
    secrets::{Secret, SecretStore},
    transport::{self, Target},
};
use crate::{Actor, Error, Result, audit, db, validate};

pub type Secrets = Arc<dyn SecretStore>;

/// Credential stores can block on a prompt, so they stay off the async threads.
async fn with_secrets<T: Send + 'static>(
    secrets: &Secrets,
    run: impl FnOnce(&dyn SecretStore) -> std::result::Result<T, AiError> + Send + 'static,
) -> Result<T> {
    let secrets = secrets.clone();
    let result = tokio::task::spawn_blocking(move || run(secrets.as_ref())).await;
    Ok(result.map_err(|_| AiError::KeyStorage("the operation failed".into()))??)
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub has_key: bool,
    pub timeout_secs: i64,
    pub enabled: bool,
    pub last_checked_at: Option<String>,
    pub last_error: Option<String>,
}

const PROVIDER: &str = "SELECT id, name, kind, base_url, has_key, timeout_secs, enabled, last_checked_at, last_error
    FROM providers";

pub async fn list(pool: &SqlitePool) -> Result<Vec<Provider>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{PROVIDER} ORDER BY name"))).fetch_all(pool).await?)
}

pub async fn get(pool: &SqlitePool, id: &str) -> Result<Provider> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{PROVIDER} WHERE id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("Provider"))
}

#[derive(Deserialize)]
pub struct ProviderInput {
    pub name: String,
    pub kind: ProviderKind,
    /// Defaults to the provider's public address.
    pub base_url: Option<String>,
    /// Absent keeps the stored key; empty removes it.
    pub api_key: Option<String>,
    pub timeout_secs: i64,
    pub enabled: bool,
}

/// Creates a provider, or updates the one with the given id.
pub async fn save(
    pool: &SqlitePool,
    secrets: &Secrets,
    actor: &Actor,
    id: Option<&str>,
    input: ProviderInput,
) -> Result<String> {
    let name = validate::required("Name", &input.name)?;
    if !(5..=900).contains(&input.timeout_secs) {
        return Err(Error::invalid("The timeout must be between 5 and 900 seconds."));
    }
    let typed = input.base_url.as_deref().map(str::trim).filter(|u| !u.is_empty());
    let url = typed.or(input.kind.default_url()).ok_or_else(|| Error::invalid("Enter the server's address."))?;
    let current = match id {
        Some(id) => Some(get(pool, id).await?),
        None => None,
    };
    let new_key = input.api_key.as_deref().map(str::trim);
    if new_key.is_some_and(|k| k.len() > 2000 || k.chars().any(|c| !c.is_ascii_graphic())) {
        return Err(Error::invalid("The API key contains characters that are not allowed. Copy it again."));
    }
    let base_url = check_url(url)?;
    // A key is only ever sent to the server it was entered for.
    let same_server = current.as_ref().is_some_and(|c| {
        c.kind == input.kind.name() && Url::parse(&c.base_url).map(|u| u.origin()).ok() == Some(base_url.origin())
    });
    let keep_key = new_key.is_none() && same_server && current.as_ref().is_some_and(|c| c.has_key);
    let has_key = keep_key || new_key.is_some_and(|k| !k.is_empty());
    if has_key && base_url.scheme() == "http" && !is_loopback(&base_url) {
        return Err(Error::invalid("An API key can only be sent over https. Use an https address or remove the key."));
    }

    let is_new = current.is_none();
    let id = current.map_or_else(db::new_id, |c| c.id);
    let mut tx = db::write_tx(pool).await?;
    sqlx::query(
        "INSERT INTO providers (id, name, kind, base_url, has_key, timeout_secs, enabled) VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, kind = excluded.kind, base_url = excluded.base_url,
           has_key = excluded.has_key, timeout_secs = excluded.timeout_secs, enabled = excluded.enabled,
           last_checked_at = NULL, last_error = NULL",
    )
    .bind(&id)
    .bind(&name)
    .bind(input.kind.name())
    .bind(base_url.as_str().trim_end_matches('/'))
    .bind(has_key)
    .bind(input.timeout_secs)
    .bind(input.enabled)
    .execute(&mut *tx)
    .await?;
    let action = if is_new { "provider.created" } else { "provider.updated" };
    audit::record(&mut tx, actor, action, Some(("provider", &id)), Some(&name)).await?;
    // Last before the commit, so a failure in the credential store undoes the change.
    if !keep_key {
        let (key_id, key) = (id.clone(), new_key.filter(|k| !k.is_empty()).map(Secret::new));
        with_secrets(secrets, move |s| match key {
            Some(key) => s.set(&key_id, &key),
            None => s.delete(&key_id),
        })
        .await?;
    }
    tx.commit().await?;
    Ok(id)
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => d == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Plain http is allowed only for this computer and private networks.
fn check_url(value: &str) -> Result<Url> {
    let invalid = || Error::invalid(format!("\"{value}\" is not a valid server address."));
    let url = Url::parse(value).map_err(|_| invalid())?;
    if url.query().is_some() || url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err(Error::invalid("The address must not contain a user name, password or parameters."));
    }
    let private = matches!(url.host(), Some(Host::Ipv4(ip)) if ip.is_private());
    match url.scheme() {
        "https" if url.has_host() => Ok(url),
        "http" if is_loopback(&url) || private => Ok(url),
        "http" => Err(Error::invalid("Use https. Plain http is only allowed on this computer or a private network.")),
        _ => Err(invalid()),
    }
}

pub async fn delete(pool: &SqlitePool, secrets: &Secrets, actor: &Actor, id: &str) -> Result<()> {
    let provider = get(pool, id).await?;
    let mut tx = db::write_tx(pool).await?;
    sqlx::query("DELETE FROM providers WHERE id = ?").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, actor, "provider.deleted", Some(("provider", id)), Some(&provider.name)).await?;
    let key_id = provider.id.clone();
    with_secrets(secrets, move |s| s.delete(&key_id)).await?;
    Ok(tx.commit().await?)
}

async fn target(secrets: &Secrets, provider: &Provider) -> Result<Target> {
    let kind = ProviderKind::parse(&provider.kind).ok_or(Error::NotFound("Provider"))?;
    let key = if provider.has_key {
        let id = provider.id.clone();
        with_secrets(secrets, move |s| s.get(&id)).await?
    } else {
        None
    };
    if key.is_none() && (provider.has_key || kind.requires_key()) {
        let message = format!("{} has no API key. Add one in AI Providers.", provider.name);
        return Err(AiError::NotConfigured(message).into());
    }
    Ok(Target {
        kind,
        base_url: provider.base_url.clone(),
        key,
        timeout: Duration::from_secs(provider.timeout_secs as u64),
        model: String::new(),
        streaming: true,
        structured: true,
        temperature: true,
        max_output_tokens: None,
    })
}

/// Models the provider currently offers. Also serves as the free connection test.
async fn fetch_models(target: &Target) -> std::result::Result<Vec<RemoteModel>, AiError> {
    if target.kind == ProviderKind::OpenRouter {
        // OpenRouter's model list is public, so it would accept a wrong key.
        transport::get_json(target, "/key").await?;
    }
    let adapter = transport::adapter(target.kind);
    let mut models = adapter.models(&transport::get_json(target, adapter.models_path()).await?);
    models.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(models)
}

/// Checks the connection and records the result. Sends no prompt, so it is free.
pub async fn test(pool: &SqlitePool, secrets: &Secrets, id: &str) -> Result<Vec<RemoteModel>> {
    let provider = get(pool, id).await?;
    let result = match target(secrets, &provider).await {
        Ok(target) => fetch_models(&target).await.map_err(Error::from),
        Err(error) => Err(error),
    };
    record_health(pool, id, result.as_ref().err()).await?;
    result
}

pub(super) async fn record_health(pool: &SqlitePool, id: &str, error: Option<&Error>) -> Result<()> {
    sqlx::query(
        "UPDATE providers SET last_checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), last_error = ? WHERE id = ?",
    )
    .bind(error.map(ToString::to_string))
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Model {
    pub id: String,
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub name: String,
    pub supports_tools: bool,
    pub supports_structured: bool,
    pub supports_streaming: bool,
    pub supports_temperature: bool,
    pub context_window: Option<i64>,
    pub max_output_tokens: Option<i64>,
    pub input_price: Option<i64>,
    pub cached_input_price: Option<i64>,
    pub output_price: Option<i64>,
    pub fallback_model_id: Option<String>,
    pub is_default: bool,
}

const MODEL: &str = "SELECT m.*, p.name AS provider_name FROM models m JOIN providers p ON p.id = m.provider_id";

pub async fn models(pool: &SqlitePool) -> Result<Vec<Model>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{MODEL} ORDER BY p.name, m.name"))).fetch_all(pool).await?)
}

pub async fn model(pool: &SqlitePool, id: &str) -> Result<Model> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{MODEL} WHERE m.id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("Model"))
}

pub async fn default_model(pool: &SqlitePool) -> Result<Option<Model>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!("{MODEL} WHERE m.is_default = 1"))).fetch_optional(pool).await?)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelInput {
    pub provider_id: String,
    pub model: String,
    pub name: String,
    pub supports_tools: bool,
    pub supports_structured: bool,
    pub supports_streaming: bool,
    pub supports_temperature: bool,
    pub context_window: Option<i64>,
    pub max_output_tokens: Option<i64>,
    pub input_price: Option<i64>,
    pub cached_input_price: Option<i64>,
    pub output_price: Option<i64>,
    pub fallback_model_id: Option<String>,
}

/// Adds or updates a model. The first model added becomes the default.
pub async fn save_model(pool: &SqlitePool, actor: &Actor, id: Option<&str>, input: &ModelInput) -> Result<String> {
    let model = validate::required("Model ID", &input.model)?;
    if model.contains(|c: char| c.is_whitespace() || c.is_control() || "?#\\".contains(c)) || model.contains("..") {
        return Err(Error::invalid("The model ID contains characters that are not allowed."));
    }
    let name = validate::text("Name", Some(&input.name))?.unwrap_or_else(|| model.clone());
    let numbers = [input.context_window, input.max_output_tokens];
    if numbers.iter().flatten().any(|n| !(1..=i64::from(u32::MAX)).contains(n)) {
        return Err(Error::invalid("Token limits must be positive whole numbers."));
    }
    let prices = [input.input_price, input.cached_input_price, input.output_price];
    if prices.iter().flatten().any(|p| !(0..=1_000_000_000_000).contains(p)) {
        return Err(Error::invalid("Prices must be zero or more."));
    }
    let is_new = id.is_none();
    let id = id.map_or_else(db::new_id, str::to_owned);
    let mut tx = db::write_tx(pool).await?;
    if is_new {
        sqlx::query(
            "INSERT INTO models (id, provider_id, model, name, is_default)
             VALUES (?, ?, ?, ?, NOT EXISTS (SELECT 1 FROM models WHERE is_default = 1))",
        )
        .bind(&id)
        .bind(&input.provider_id)
        .bind(&model)
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    }
    let updated = sqlx::query(
        "UPDATE models SET model = ?, name = ?, supports_tools = ?, supports_structured = ?, supports_streaming = ?,
           supports_temperature = ?, context_window = ?, max_output_tokens = ?, input_price = ?, cached_input_price = ?,
           output_price = ?, fallback_model_id = ? WHERE id = ?",
    )
    .bind(model)
    .bind(&name)
    .bind(input.supports_tools)
    .bind(input.supports_structured)
    .bind(input.supports_streaming)
    .bind(input.supports_temperature)
    .bind(input.context_window)
    .bind(input.max_output_tokens)
    .bind(input.input_price)
    .bind(input.cached_input_price)
    .bind(input.output_price)
    .bind(input.fallback_model_id.as_deref().filter(|f| !f.is_empty()))
    .bind(&id)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Model"));
    }
    let action = if is_new { "model.created" } else { "model.updated" };
    audit::record(&mut tx, actor, action, Some(("model", &id)), Some(&name)).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn set_default_model(pool: &SqlitePool, actor: &Actor, id: &str) -> Result<()> {
    let mut tx = db::write_tx(pool).await?;
    sqlx::query("UPDATE models SET is_default = 0 WHERE is_default = 1").execute(&mut *tx).await?;
    let updated = sqlx::query("UPDATE models SET is_default = 1 WHERE id = ?").bind(id).execute(&mut *tx).await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Model"));
    }
    audit::record(&mut tx, actor, "model.default_changed", Some(("model", id)), None).await?;
    Ok(tx.commit().await?)
}

pub async fn delete_model(pool: &SqlitePool, actor: &Actor, id: &str) -> Result<()> {
    let mut tx = db::write_tx(pool).await?;
    let deleted = sqlx::query("DELETE FROM models WHERE id = ?").bind(id).execute(&mut *tx).await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::NotFound("Model"));
    }
    audit::record(&mut tx, actor, "model.deleted", Some(("model", id)), None).await?;
    Ok(tx.commit().await?)
}

pub(super) async fn model_target(pool: &SqlitePool, secrets: &Secrets, model: &Model) -> Result<Target> {
    let provider = get(pool, &model.provider_id).await?;
    if !provider.enabled {
        return Err(AiError::NotConfigured(format!("{} is turned off in AI Providers.", provider.name)).into());
    }
    Ok(Target {
        model: model.model.clone(),
        streaming: model.supports_streaming,
        structured: model.supports_structured,
        temperature: model.supports_temperature,
        max_output_tokens: model.max_output_tokens.and_then(|m| u32::try_from(m).ok()),
        ..target(secrets, &provider).await?
    })
}

#[derive(Debug, Serialize, FromRow)]
pub struct UsageSummary {
    pub provider_name: String,
    pub model: String,
    pub requests: i64,
    pub failed: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_micros: i64,
    /// Successful requests whose cost is unknown and so missing from the total.
    pub unpriced: i64,
}

pub async fn usage(pool: &SqlitePool, days: i64) -> Result<Vec<UsageSummary>> {
    Ok(sqlx::query_as(
        "SELECT provider_name, model, count(*) AS requests, sum(status <> 'ok') AS failed,
           sum(input_tokens) AS input_tokens, sum(output_tokens) AS output_tokens,
           coalesce(sum(cost_micros), 0) AS cost_micros, sum(status = 'ok' AND cost_micros IS NULL) AS unpriced
         FROM ai_usage WHERE occurred_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-' || ? || ' days')
         GROUP BY provider_name, model ORDER BY cost_micros DESC, requests DESC",
    )
    .bind(days.clamp(1, 3650))
    .fetch_all(pool)
    .await?)
}

pub(super) struct UsageRow<'a> {
    pub model: &'a Model,
    pub purpose: &'a str,
    pub status: &'a str,
    pub usage: super::Usage,
    pub duration: Duration,
}

pub(super) async fn record_usage(conn: &mut SqliteConnection, row: UsageRow<'_>) -> Result<()> {
    let u = row.usage;
    sqlx::query(
        "INSERT INTO ai_usage (provider_id, provider_name, model, purpose, status, input_tokens, cached_input_tokens,
           output_tokens, cost_micros, duration_ms)
         VALUES ((SELECT id FROM providers WHERE id = ?), ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.model.provider_id)
    .bind(&row.model.provider_name)
    .bind(&row.model.model)
    .bind(row.purpose)
    .bind(row.status)
    .bind(u.input_tokens)
    .bind(u.cached_input_tokens)
    .bind(u.output_tokens)
    .bind(if row.status == "ok" { cost_micros(row.model, &u) } else { None })
    .bind(i64::try_from(row.duration.as_millis()).unwrap_or(i64::MAX))
    .execute(conn)
    .await?;
    Ok(())
}

/// Estimated cost in millionths of a dollar, or `None` if a needed price is missing.
fn cost_micros(model: &Model, usage: &super::Usage) -> Option<i64> {
    if usage.reported_cost_micros.is_some() {
        return usage.reported_cost_micros;
    }
    let input = i128::from(model.input_price?);
    let cached_price = model.cached_input_price.map_or(input, i128::from);
    let cached = i128::from(usage.cached_input_tokens.min(usage.input_tokens));
    let total = (i128::from(usage.input_tokens) - cached) * input
        + cached * cached_price
        + i128::from(usage.output_tokens) * i128::from(model.output_price?);
    i64::try_from((total + 500_000) / 1_000_000).ok()
}
