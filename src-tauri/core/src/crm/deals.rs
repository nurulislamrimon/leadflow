use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, SqlitePool, types::Json};

use super::{Entity, Extras, ListQuery, Record, and_eq, finish_save};
use crate::{Actor, Error, Result, audit, db, validate};

#[derive(Debug, Serialize, FromRow)]
pub struct Deal {
    pub id: String,
    pub name: String,
    pub company_id: Option<String>,
    pub company_name: Option<String>,
    pub lead_id: Option<String>,
    pub stage_id: String,
    pub stage_name: String,
    pub stage_kind: String,
    /// In the currency's smallest unit, e.g. cents. Never a float.
    pub value_minor: i64,
    pub currency: String,
    pub probability: i64,
    pub expected_close_date: Option<String>,
    pub owner: Option<String>,
    pub closed_at: Option<String>,
    pub contacts: Json<Vec<Link>>,
    pub tags: Json<Vec<String>>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub name: String,
}

impl Record for Deal {
    const ENTITY: Entity = Entity::Deal;
    const COLUMNS: &'static str = "t.*, c.name AS company_name, s.name AS stage_name, s.kind AS stage_kind,
        (SELECT json_group_array(json_object('id', p.id, 'name', p.name)) FROM deal_contacts dc
           JOIN contacts p ON p.id = dc.contact_id WHERE dc.deal_id = t.id) AS contacts";
    const JOINS: &'static str =
        "JOIN pipeline_stages s ON s.id = t.stage_id LEFT JOIN companies c ON c.id = t.company_id";
    const SEARCH: &'static [&'static str] = &["t.name", "c.name", "t.owner"];
    const DUPLICATE: &'static str =
        "EXISTS (SELECT 1 FROM deals d WHERE d.id <> t.id AND d.name = t.name COLLATE NOCASE
        AND d.company_id IS t.company_id)";

    fn sort(key: &str) -> Option<&'static str> {
        Some(match key {
            "name" => "t.name COLLATE NOCASE",
            "company_name" => "c.name COLLATE NOCASE",
            "stage_name" => "s.position",
            "value_minor" => "t.value_minor",
            "probability" => "t.probability",
            "expected_close_date" => "t.expected_close_date",
            "owner" => "t.owner COLLATE NOCASE",
            "created_at" => "t.created_at",
            "updated_at" => "t.updated_at",
            _ => return None,
        })
    }

    fn filter(qb: &mut QueryBuilder<Sqlite>, q: &ListQuery) {
        and_eq(qb, "t.stage_id", &q.stage_id);
        and_eq(qb, "t.company_id", &q.company_id);
        and_eq(qb, "s.kind", &q.status);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DealInput {
    pub name: String,
    pub company_id: Option<String>,
    pub lead_id: Option<String>,
    /// Defaults to the first stage of the default pipeline.
    pub stage_id: Option<String>,
    pub value_minor: i64,
    pub currency: String,
    /// Defaults to the stage's probability.
    pub probability: Option<i64>,
    pub expected_close_date: Option<String>,
    pub owner: Option<String>,
    pub contact_ids: Vec<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Creates a deal, or replaces the one with the given id. A deal created from a
/// lead marks that lead as converted.
pub async fn save(conn: &mut SqliteConnection, actor: &Actor, id: Option<&str>, input: &DealInput) -> Result<String> {
    let name = validate::required("Deal name", &input.name)?;
    let currency = validate::currency(&input.currency)?;
    if !(0..=9_000_000_000_000_000).contains(&input.value_minor) {
        return Err(Error::invalid("Deal value must be zero or more."));
    }
    let created = id.is_none();
    let id = id.map_or_else(db::new_id, str::to_owned);
    let lead_id = validate::text("Lead", input.lead_id.as_deref())?;
    let stage = match input.stage_id.as_deref().filter(|s| !s.is_empty()) {
        Some(stage) => stage.to_owned(),
        None => {
            sqlx::query_scalar(
                "SELECT s.id FROM pipeline_stages s JOIN pipelines p ON p.id = s.pipeline_id
             WHERE p.is_default = 1 ORDER BY s.position LIMIT 1",
            )
            .fetch_one(&mut *conn)
            .await?
        }
    };
    if created {
        sqlx::query("INSERT INTO deals (id, name, stage_id, currency) VALUES (?, ?, ?, ?)")
            .bind(&id)
            .bind(&name)
            .bind(&stage)
            .bind(&currency)
            .execute(&mut *conn)
            .await?;
        log_stage(conn, &id, None, &stage).await?;
        if let Some(lead) = &lead_id {
            sqlx::query(
                "UPDATE leads SET status = 'converted', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
            )
            .bind(lead)
            .execute(&mut *conn)
            .await?;
            audit::record(conn, actor, "lead.converted", Some(("lead", lead)), Some(&id)).await?;
        }
    } else {
        set_stage(conn, &id, &stage).await?;
    }
    let updated = sqlx::query(
        "UPDATE deals SET name = ?1, company_id = ?2, lead_id = ?3, value_minor = ?4, currency = ?5,
           probability = coalesce(?6, (SELECT probability FROM pipeline_stages WHERE id = ?7)),
           expected_close_date = ?8, owner = ?9,
           closed_at = CASE WHEN (SELECT kind FROM pipeline_stages WHERE id = ?7) = 'open' THEN NULL
                            ELSE coalesce(closed_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) END,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?10",
    )
    .bind(name)
    .bind(validate::text("Company", input.company_id.as_deref())?)
    .bind(lead_id)
    .bind(input.value_minor)
    .bind(currency)
    .bind(input.probability.map(|p| validate::percent("Probability", p)).transpose()?)
    .bind(&stage)
    .bind(validate::date("Expected close date", input.expected_close_date.as_deref())?)
    .bind(validate::text("Owner", input.owner.as_deref())?)
    .bind(&id)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Deal"));
    }
    sqlx::query("DELETE FROM deal_contacts WHERE deal_id = ?").bind(&id).execute(&mut *conn).await?;
    for contact in &input.contact_ids {
        sqlx::query("INSERT INTO deal_contacts (deal_id, contact_id) VALUES (?, ?) ON CONFLICT DO NOTHING")
            .bind(&id)
            .bind(contact)
            .execute(&mut *conn)
            .await?;
    }
    finish_save(conn, actor, Entity::Deal, &id, created, &input.extras).await?;
    Ok(id)
}

async fn log_stage(conn: &mut SqliteConnection, deal: &str, from: Option<&str>, to: &str) -> Result<()> {
    sqlx::query("INSERT INTO deal_stage_changes (deal_id, from_stage_id, to_stage_id) VALUES (?, ?, ?)")
        .bind(deal)
        .bind(from)
        .bind(to)
        .execute(conn)
        .await?;
    Ok(())
}

/// Moves a deal and records the move. Returns false when it is already there.
pub(crate) async fn set_stage(conn: &mut SqliteConnection, deal: &str, stage: &str) -> Result<bool> {
    let from: String = sqlx::query_scalar("SELECT stage_id FROM deals WHERE id = ?")
        .bind(deal)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(Error::NotFound("Deal"))?;
    if from == stage {
        return Ok(false);
    }
    let (name, kind, probability): (String, String, i64) =
        sqlx::query_as("SELECT name, kind, probability FROM pipeline_stages WHERE id = ?")
            .bind(stage)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or(Error::NotFound("Pipeline stage"))?;
    sqlx::query(
        "UPDATE deals SET stage_id = ?1, probability = ?2,
           closed_at = CASE WHEN ?3 = 'open' THEN NULL ELSE strftime('%Y-%m-%dT%H:%M:%fZ', 'now') END,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?4",
    )
    .bind(stage)
    .bind(probability)
    .bind(kind)
    .bind(deal)
    .execute(&mut *conn)
    .await?;
    log_stage(conn, deal, Some(&from), stage).await?;
    sqlx::query("INSERT INTO activities (id, kind, body, deal_id) VALUES (?, 'system', ?, ?)")
        .bind(db::new_id())
        .bind(format!("Moved to {name}"))
        .bind(deal)
        .execute(conn)
        .await?;
    Ok(true)
}

#[derive(Debug, Serialize, FromRow)]
pub struct Stage {
    pub id: String,
    pub pipeline_id: String,
    pub name: String,
    pub kind: String,
    pub probability: i64,
}

pub async fn stages(pool: &SqlitePool) -> Result<Vec<Stage>> {
    Ok(sqlx::query_as(
        "SELECT s.id, s.pipeline_id, s.name, s.kind, s.probability FROM pipeline_stages s
         JOIN pipelines p ON p.id = s.pipeline_id WHERE p.is_default = 1 ORDER BY s.position",
    )
    .fetch_all(pool)
    .await?)
}

#[derive(Debug, Deserialize)]
pub struct StageInput {
    /// Absent for a new stage.
    pub id: Option<String>,
    pub name: String,
    pub kind: String,
    pub probability: i64,
}

/// Replaces the default pipeline's stages with the given ordered list. A stage
/// that still holds deals cannot be removed.
pub async fn save_stages(pool: &SqlitePool, actor: &Actor, input: &[StageInput]) -> Result<Vec<Stage>> {
    for kind in ["open", "won", "lost"] {
        if !input.iter().any(|s| s.kind == kind) {
            return Err(Error::invalid(format!("The pipeline needs at least one {kind} stage.")));
        }
    }
    let mut tx = db::write_tx(pool).await?;
    let pipeline: String =
        sqlx::query_scalar("SELECT id FROM pipelines WHERE is_default = 1").fetch_one(&mut *tx).await?;
    let mut keep = Vec::new();
    for (position, stage) in input.iter().enumerate() {
        validate::one_of("Stage type", &stage.kind, &["open", "won", "lost"])?;
        let name = validate::required("Stage name", &stage.name)?;
        let probability = validate::percent("Probability", stage.probability)?;
        let id = stage.id.clone().unwrap_or_else(db::new_id);
        let saved = sqlx::query(
            "INSERT INTO pipeline_stages (id, pipeline_id, name, position, kind, probability) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, position = excluded.position, kind = excluded.kind,
               probability = excluded.probability WHERE pipeline_id = excluded.pipeline_id",
        )
        .bind(&id)
        .bind(&pipeline)
        .bind(name)
        .bind(position as i64)
        .bind(&stage.kind)
        .bind(probability)
        .execute(&mut *tx)
        .await?;
        if saved.rows_affected() == 0 {
            return Err(Error::NotFound("Pipeline stage"));
        }
        keep.push(id);
    }
    let keep = serde_json::json!(keep).to_string();
    let in_use: Option<String> = sqlx::query_scalar(
        "SELECT name FROM pipeline_stages s WHERE pipeline_id = ? AND id NOT IN (SELECT value FROM json_each(?))
         AND EXISTS (SELECT 1 FROM deals WHERE stage_id = s.id) LIMIT 1",
    )
    .bind(&pipeline)
    .bind(&keep)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(name) = in_use {
        return Err(Error::Conflict(format!("\"{name}\" still has deals. Move them to another stage first.")));
    }
    sqlx::query("DELETE FROM pipeline_stages WHERE pipeline_id = ? AND id NOT IN (SELECT value FROM json_each(?))")
        .bind(&pipeline)
        .bind(&keep)
        .execute(&mut *tx)
        .await?;
    // A stage may have changed between open and closed.
    sqlx::query(
        "UPDATE deals SET closed_at = CASE WHEN s.kind = 'open' THEN NULL
           ELSE coalesce(closed_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) END
         FROM pipeline_stages s WHERE s.id = deals.stage_id AND (s.kind = 'open') <> (closed_at IS NULL)",
    )
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, actor, "pipeline.updated", Some(("pipeline", &pipeline)), None).await?;
    tx.commit().await?;
    stages(pool).await
}

#[derive(Debug, Serialize, FromRow)]
pub struct StageTotal {
    pub stage_id: String,
    pub currency: String,
    pub count: i64,
    pub value_minor: i64,
}

/// Totals per stage and currency. Amounts in different currencies are never added together.
pub async fn stage_totals(pool: &SqlitePool) -> Result<Vec<StageTotal>> {
    Ok(sqlx::query_as(
        "SELECT stage_id, currency, count(*) AS count, sum(value_minor) AS value_minor FROM deals
         GROUP BY stage_id, currency ORDER BY currency",
    )
    .fetch_all(pool)
    .await?)
}
