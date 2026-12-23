use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, types::Json};

use super::{Entity, Extras, ListQuery, Record, and_eq, finish_save, lookups};
use crate::{Actor, Error, Result, db, validate};

pub const STATUSES: &[&str] = &["new", "researching", "qualified", "unqualified", "converted"];
pub const PRIORITIES: &[&str] = &["low", "medium", "high"];

#[derive(Debug, Serialize, FromRow)]
pub struct Lead {
    pub id: String,
    pub name: String,
    pub contact_id: Option<String>,
    pub contact_name: Option<String>,
    pub company_id: Option<String>,
    pub company_name: Option<String>,
    pub source: Option<String>,
    pub pipeline_id: Option<String>,
    pub status: String,
    pub score: Option<i64>,
    pub priority: String,
    pub research: Option<String>,
    pub last_interaction_at: Option<String>,
    pub next_follow_up_at: Option<String>,
    pub tags: Json<Vec<String>>,
    pub created_at: String,
    pub updated_at: String,
}

impl Record for Lead {
    const ENTITY: Entity = Entity::Lead;
    const COLUMNS: &'static str = "t.*, p.name AS contact_name, c.name AS company_name, s.name AS source";
    const JOINS: &'static str =
        "LEFT JOIN contacts p ON p.id = t.contact_id LEFT JOIN companies c ON c.id = t.company_id
        LEFT JOIN lead_sources s ON s.id = t.source_id";
    const SEARCH: &'static [&'static str] = &["t.name", "p.name", "p.email", "c.name"];
    const DUPLICATE: &'static str = "EXISTS (SELECT 1 FROM leads d WHERE d.id <> t.id AND d.contact_id = t.contact_id
        UNION ALL SELECT 1 FROM leads d WHERE d.id <> t.id AND d.name = t.name COLLATE NOCASE
          AND d.company_id IS t.company_id)";

    fn sort(key: &str) -> Option<&'static str> {
        Some(match key {
            "name" => "t.name COLLATE NOCASE",
            "contact_name" => "p.name COLLATE NOCASE",
            "company_name" => "c.name COLLATE NOCASE",
            "source" => "s.name",
            "status" => "t.status",
            "score" => "t.score",
            "priority" => "CASE t.priority WHEN 'low' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END",
            "last_interaction_at" => "t.last_interaction_at",
            "next_follow_up_at" => "t.next_follow_up_at",
            "created_at" => "t.created_at",
            "updated_at" => "t.updated_at",
            _ => return None,
        })
    }

    fn filter(qb: &mut QueryBuilder<Sqlite>, q: &ListQuery) {
        and_eq(qb, "t.status", &q.status);
        and_eq(qb, "t.priority", &q.priority);
        and_eq(qb, "t.company_id", &q.company_id);
        and_eq(qb, "t.source_id", &q.source_id);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LeadInput {
    pub name: String,
    pub contact_id: Option<String>,
    pub company_id: Option<String>,
    pub source: Option<String>,
    pub pipeline_id: Option<String>,
    pub status: Option<String>,
    pub score: Option<i64>,
    pub priority: Option<String>,
    pub research: Option<String>,
    pub next_follow_up_at: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Creates a lead, or replaces the one with the given id.
pub async fn save(conn: &mut SqliteConnection, actor: &Actor, id: Option<&str>, input: &LeadInput) -> Result<String> {
    let name = validate::required("Lead name", &input.name)?;
    let status = input.status.as_deref().unwrap_or("new");
    validate::one_of("Status", status, STATUSES)?;
    let priority = input.priority.as_deref().unwrap_or("medium");
    validate::one_of("Priority", priority, PRIORITIES)?;
    let source = lookups::source_id(conn, input.source.as_deref()).await?;
    let created = id.is_none();
    let id = id.map_or_else(db::new_id, str::to_owned);
    if created {
        sqlx::query("INSERT INTO leads (id, name) VALUES (?, ?)").bind(&id).bind(&name).execute(&mut *conn).await?;
    }
    let updated = sqlx::query(
        "UPDATE leads SET name = ?, contact_id = ?, company_id = ?, source_id = ?, pipeline_id = ?, status = ?, score = ?,
           priority = ?, research = ?, next_follow_up_at = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(name)
    .bind(validate::text("Contact", input.contact_id.as_deref())?)
    .bind(validate::text("Company", input.company_id.as_deref())?)
    .bind(source)
    .bind(validate::text("Pipeline", input.pipeline_id.as_deref())?)
    .bind(status)
    .bind(input.score.map(|s| validate::percent("Score", s)).transpose()?)
    .bind(priority)
    .bind(validate::long_text("Research", input.research.as_deref())?)
    .bind(validate::date("Next follow-up", input.next_follow_up_at.as_deref())?)
    .bind(&id)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Lead"));
    }
    finish_save(conn, actor, Entity::Lead, &id, created, &input.extras).await?;
    Ok(id)
}
