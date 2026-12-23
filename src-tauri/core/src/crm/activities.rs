//! Timeline entries, tasks and file attachments.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow, SqlitePool};

use super::Entity;
use crate::{Actor, Error, Result, audit, db, validate};

#[derive(Debug, Serialize, FromRow)]
pub struct Activity {
    pub id: String,
    pub kind: String,
    pub body: String,
    pub entity: String,
    pub record_id: String,
    pub record_name: String,
    pub due_at: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: String,
}

const SELECT: &str = "SELECT a.id, a.kind, a.body, a.due_at, a.completed_at, a.created_at,
    CASE WHEN a.company_id IS NOT NULL THEN 'company' WHEN a.contact_id IS NOT NULL THEN 'contact'
         WHEN a.lead_id IS NOT NULL THEN 'lead' ELSE 'deal' END AS entity,
    coalesce(a.company_id, a.contact_id, a.lead_id, a.deal_id) AS record_id,
    coalesce(c.name, p.name, l.name, d.name) AS record_name
    FROM activities a LEFT JOIN companies c ON c.id = a.company_id LEFT JOIN contacts p ON p.id = a.contact_id
    LEFT JOIN leads l ON l.id = a.lead_id LEFT JOIN deals d ON d.id = a.deal_id";

pub async fn timeline(pool: &SqlitePool, entity: Entity, record_id: &str, limit: i64) -> Result<Vec<Activity>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT} WHERE a.{}_id = ? ORDER BY a.created_at DESC, a.id DESC LIMIT ?",
        entity.name()
    )))
    .bind(record_id)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?)
}

pub async fn recent(pool: &SqlitePool, limit: i64) -> Result<Vec<Activity>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!("{SELECT} ORDER BY a.created_at DESC, a.id DESC LIMIT ?")))
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await?)
}

/// Open tasks, soonest first; tasks without a due date come last.
pub async fn open_tasks(pool: &SqlitePool, limit: i64) -> Result<Vec<Activity>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT} WHERE a.kind = 'task' AND a.completed_at IS NULL ORDER BY a.due_at IS NULL, a.due_at, a.id LIMIT ?"
    )))
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Deserialize)]
pub struct ActivityInput {
    pub entity: Entity,
    pub record_id: String,
    pub kind: String,
    pub body: String,
    pub due_at: Option<String>,
}

pub async fn add(pool: &SqlitePool, actor: &Actor, input: &ActivityInput) -> Result<()> {
    validate::one_of("Activity type", &input.kind, &["note", "call", "email", "meeting", "task"])?;
    let body =
        validate::long_text("Details", Some(&input.body))?.ok_or_else(|| Error::invalid("Details are required."))?;
    let due_at = validate::date("Due date", input.due_at.as_deref())?;
    let id = db::new_id();
    let mut tx = db::write_tx(pool).await?;
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO activities (id, kind, body, due_at, {}_id) VALUES (?, ?, ?, ?, ?)",
        input.entity.name()
    )))
    .bind(&id)
    .bind(&input.kind)
    .bind(body)
    .bind(due_at.filter(|_| input.kind == "task"))
    .bind(&input.record_id)
    .execute(&mut *tx)
    .await?;
    if input.entity == Entity::Lead && ["call", "email", "meeting"].contains(&input.kind.as_str()) {
        sqlx::query("UPDATE leads SET last_interaction_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(&input.record_id)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(&mut tx, actor, "activity.created", Some(("activity", &id)), Some(&input.kind)).await?;
    Ok(tx.commit().await?)
}

pub async fn set_task_done(pool: &SqlitePool, id: &str, done: bool) -> Result<()> {
    let updated = sqlx::query(
        "UPDATE activities SET completed_at = CASE WHEN ? THEN strftime('%Y-%m-%dT%H:%M:%fZ', 'now') END
         WHERE id = ? AND kind = 'task'",
    )
    .bind(done)
    .bind(id)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 { Err(Error::NotFound("Task")) } else { Ok(()) }
}

pub async fn delete(pool: &SqlitePool, actor: &Actor, id: &str) -> Result<()> {
    let mut tx = db::write_tx(pool).await?;
    let deleted =
        sqlx::query("DELETE FROM activities WHERE id = ? AND kind <> 'system'").bind(id).execute(&mut *tx).await?;
    if deleted.rows_affected() == 0 {
        return Err(Error::NotFound("Activity"));
    }
    audit::record(&mut tx, actor, "activity.deleted", Some(("activity", id)), None).await?;
    Ok(tx.commit().await?)
}

#[derive(Debug, Serialize, FromRow)]
pub struct Attachment {
    pub id: String,
    pub file_name: String,
    pub size_bytes: i64,
    pub created_at: String,
}

const MAX_ATTACHMENT: u64 = 100 * 1024 * 1024;

pub async fn attachments(pool: &SqlitePool, entity: Entity, record_id: &str) -> Result<Vec<Attachment>> {
    Ok(sqlx::query_as(AssertSqlSafe(format!(
        "SELECT id, file_name, size_bytes, created_at FROM attachments WHERE {}_id = ? ORDER BY created_at DESC",
        entity.name()
    )))
    .bind(record_id)
    .fetch_all(pool)
    .await?)
}

/// Copies the file into `dir` under a generated name, so a user's file name
/// never becomes part of a path the application writes to.
pub async fn attach(
    pool: &SqlitePool,
    actor: &Actor,
    dir: &Path,
    entity: Entity,
    record_id: &str,
    source: &Path,
) -> Result<()> {
    let meta = tokio::fs::metadata(source).await?;
    if !meta.is_file() {
        return Err(Error::invalid("Only files can be attached."));
    }
    if meta.len() > MAX_ATTACHMENT {
        return Err(Error::invalid("Attachments are limited to 100 MB."));
    }
    let file_name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let id = db::new_id();
    tokio::fs::create_dir_all(dir).await?;
    let target = dir.join(&id);
    tokio::fs::copy(source, &target).await?;

    let saved = async {
        let mut tx = db::write_tx(pool).await?;
        sqlx::query(AssertSqlSafe(format!(
            "INSERT INTO attachments (id, file_name, size_bytes, {}_id) VALUES (?, ?, ?, ?)",
            entity.name()
        )))
        .bind(&id)
        .bind(&file_name)
        .bind(meta.len() as i64)
        .bind(record_id)
        .execute(&mut *tx)
        .await?;
        audit::record(&mut tx, actor, "attachment.added", Some((entity.name(), record_id)), Some(&file_name)).await?;
        Ok(tx.commit().await?)
    }
    .await;
    if saved.is_err() {
        remove_files(dir, &[id]).await;
    }
    saved
}

pub async fn attachment_name(pool: &SqlitePool, id: &str) -> Result<String> {
    sqlx::query_scalar("SELECT file_name FROM attachments WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound("Attachment"))
}

pub async fn delete_attachment(pool: &SqlitePool, actor: &Actor, dir: &Path, id: &str) -> Result<()> {
    let mut tx = db::write_tx(pool).await?;
    let name: Option<String> = sqlx::query_scalar("DELETE FROM attachments WHERE id = ? RETURNING file_name")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let name = name.ok_or(Error::NotFound("Attachment"))?;
    audit::record(&mut tx, actor, "attachment.deleted", Some(("attachment", id)), Some(&name)).await?;
    tx.commit().await?;
    remove_files(dir, &[id.to_owned()]).await;
    Ok(())
}

/// Removes stored files whose rows are already gone. A failure only leaves an
/// unreferenced file behind, so it is logged instead of failing the operation.
pub async fn remove_files(dir: &Path, ids: &[String]) {
    for id in ids {
        if let Err(error) = tokio::fs::remove_file(dir.join(id)).await {
            tracing::warn!(%id, %error, "could not remove attachment file");
        }
    }
}
