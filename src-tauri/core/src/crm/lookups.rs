//! Small shared lists: lead sources, tags, custom fields and saved segments.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use super::Entity;
use crate::{Actor, Error, Result, audit, db, validate};

#[derive(Debug, Serialize, FromRow)]
pub struct Named {
    pub id: String,
    pub name: String,
}

pub async fn sources(pool: &SqlitePool) -> Result<Vec<Named>> {
    Ok(sqlx::query_as("SELECT id, name FROM lead_sources ORDER BY name").fetch_all(pool).await?)
}

pub async fn tags(pool: &SqlitePool) -> Result<Vec<Named>> {
    Ok(sqlx::query_as("SELECT id, name FROM tags ORDER BY name").fetch_all(pool).await?)
}

/// Finds a lead source by name, creating it on first use.
pub(crate) async fn source_id(conn: &mut SqliteConnection, name: Option<&str>) -> Result<Option<String>> {
    let Some(name) = validate::text("Lead source", name)? else { return Ok(None) };
    sqlx::query("INSERT INTO lead_sources (id, name) VALUES (?, ?) ON CONFLICT DO NOTHING")
        .bind(db::new_id())
        .bind(&name)
        .execute(&mut *conn)
        .await?;
    Ok(sqlx::query_scalar("SELECT id FROM lead_sources WHERE name = ?").bind(name).fetch_optional(conn).await?)
}

#[derive(Debug, Serialize, FromRow)]
pub struct CustomField {
    pub id: String,
    pub entity: String,
    pub name: String,
    pub kind: String,
}

pub async fn custom_fields(pool: &SqlitePool) -> Result<Vec<CustomField>> {
    Ok(sqlx::query_as("SELECT id, entity, name, kind FROM custom_fields ORDER BY entity, name").fetch_all(pool).await?)
}

pub async fn create_custom_field(
    pool: &SqlitePool,
    actor: &Actor,
    entity: Entity,
    name: &str,
    kind: &str,
) -> Result<()> {
    let name = validate::required("Field name", name)?;
    validate::one_of("Field type", kind, &["text", "number", "date", "url"])?;
    let id = db::new_id();
    let mut tx = db::write_tx(pool).await?;
    sqlx::query("INSERT INTO custom_fields (id, entity, name, kind) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(entity.name())
        .bind(&name)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, actor, "custom_field.created", Some(("custom_field", &id)), Some(&name)).await?;
    Ok(tx.commit().await?)
}

/// Also deletes every value stored in the field.
pub async fn delete_custom_field(pool: &SqlitePool, actor: &Actor, id: &str) -> Result<()> {
    let mut tx = db::write_tx(pool).await?;
    let name: Option<String> = sqlx::query_scalar("DELETE FROM custom_fields WHERE id = ? RETURNING name")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let name = name.ok_or(Error::NotFound("Custom field"))?;
    audit::record(&mut tx, actor, "custom_field.deleted", Some(("custom_field", id)), Some(&name)).await?;
    Ok(tx.commit().await?)
}

pub async fn custom_values(pool: &SqlitePool, record_id: &str) -> Result<HashMap<String, String>> {
    Ok(sqlx::query_as::<_, (String, String)>("SELECT field_id, value FROM custom_field_values WHERE record_id = ?")
        .bind(record_id)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect())
}

pub(crate) async fn set_custom_values(
    conn: &mut SqliteConnection,
    entity: Entity,
    record_id: &str,
    values: &HashMap<String, String>,
) -> Result<()> {
    for (field_id, value) in values {
        let (name, kind): (String, String) =
            sqlx::query_as("SELECT name, kind FROM custom_fields WHERE id = ? AND entity = ?")
                .bind(field_id)
                .bind(entity.name())
                .fetch_optional(&mut *conn)
                .await?
                .ok_or(Error::NotFound("Custom field"))?;
        let value = match kind.as_str() {
            "date" => validate::date(&name, Some(value))?,
            "url" => validate::web_url(&name, Some(value))?,
            _ => validate::text(&name, Some(value))?,
        };
        let Some(value) = value else {
            sqlx::query("DELETE FROM custom_field_values WHERE record_id = ? AND field_id = ?")
                .bind(record_id)
                .bind(field_id)
                .execute(&mut *conn)
                .await?;
            continue;
        };
        if kind == "number" && !value.parse::<f64>().is_ok_and(f64::is_finite) {
            return Err(Error::invalid(format!("{name} must be a number.")));
        }
        sqlx::query(
            "INSERT INTO custom_field_values (field_id, record_id, value) VALUES (?, ?, ?)
             ON CONFLICT DO UPDATE SET value = excluded.value",
        )
        .bind(field_id)
        .bind(record_id)
        .bind(value)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, FromRow)]
pub struct Segment {
    pub id: String,
    pub name: String,
    pub filter: String,
}

pub async fn segments(pool: &SqlitePool, entity: Entity) -> Result<Vec<Segment>> {
    Ok(sqlx::query_as("SELECT id, name, filter FROM segments WHERE entity = ? ORDER BY name")
        .bind(entity.name())
        .fetch_all(pool)
        .await?)
}

/// Saving under an existing name replaces that segment.
pub async fn save_segment(pool: &SqlitePool, entity: Entity, name: &str, filter: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO segments (id, entity, name, filter) VALUES (?, ?, ?, ?)
         ON CONFLICT (entity, name) DO UPDATE SET filter = excluded.filter",
    )
    .bind(db::new_id())
    .bind(entity.name())
    .bind(validate::required("Segment name", name)?)
    .bind(filter)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_segment(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM segments WHERE id = ?").bind(id).execute(pool).await?;
    Ok(())
}
