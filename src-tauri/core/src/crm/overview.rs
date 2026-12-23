//! Cross-record reads: the overview page and global search.

use serde::Serialize;
use sqlx::{FromRow, SqlitePool};

use super::{activities, like_pattern};
use crate::Result;

#[derive(Debug, Serialize, FromRow)]
pub struct Counts {
    pub leads: i64,
    pub qualified_leads: i64,
    pub companies: i64,
    pub contacts: i64,
    pub open_deals: i64,
    pub won_deals: i64,
    pub lost_deals: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Money {
    pub currency: String,
    pub value_minor: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct FollowUp {
    pub id: String,
    pub name: String,
    pub next_follow_up_at: String,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub counts: Counts,
    /// Open pipeline value, one entry per currency.
    pub pipeline: Vec<Money>,
    pub follow_ups: Vec<FollowUp>,
    pub tasks: Vec<activities::Activity>,
    pub recent: Vec<activities::Activity>,
}

pub async fn overview(pool: &SqlitePool) -> Result<Overview> {
    let counts = sqlx::query_as(
        "SELECT (SELECT count(*) FROM leads) AS leads,
                (SELECT count(*) FROM leads WHERE status = 'qualified') AS qualified_leads,
                (SELECT count(*) FROM companies) AS companies,
                (SELECT count(*) FROM contacts) AS contacts,
                coalesce(sum(s.kind = 'open'), 0) AS open_deals,
                coalesce(sum(s.kind = 'won'), 0) AS won_deals,
                coalesce(sum(s.kind = 'lost'), 0) AS lost_deals
         FROM deals d JOIN pipeline_stages s ON s.id = d.stage_id",
    )
    .fetch_one(pool)
    .await?;
    let pipeline = sqlx::query_as(
        "SELECT d.currency, sum(d.value_minor) AS value_minor FROM deals d
         JOIN pipeline_stages s ON s.id = d.stage_id WHERE s.kind = 'open' GROUP BY d.currency ORDER BY 2 DESC",
    )
    .fetch_all(pool)
    .await?;
    let follow_ups = sqlx::query_as(
        "SELECT id, name, next_follow_up_at FROM leads
         WHERE next_follow_up_at IS NOT NULL AND status NOT IN ('converted', 'unqualified')
         ORDER BY next_follow_up_at LIMIT 8",
    )
    .fetch_all(pool)
    .await?;
    Ok(Overview {
        counts,
        pipeline,
        follow_ups,
        tasks: activities::open_tasks(pool, 8).await?,
        recent: activities::recent(pool, 12).await?,
    })
}

#[derive(Debug, Serialize, FromRow)]
pub struct Hit {
    pub entity: String,
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
}

pub async fn search(pool: &SqlitePool, term: &str) -> Result<Vec<Hit>> {
    let term = term.trim();
    if term.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(
        "SELECT * FROM (SELECT 'company' AS entity, id, name, website AS detail FROM companies
           WHERE name LIKE ?1 ESCAPE '\\' OR website LIKE ?1 ESCAPE '\\' LIMIT 6)
         UNION ALL SELECT * FROM (SELECT 'contact', id, name, email FROM contacts
           WHERE name LIKE ?1 ESCAPE '\\' OR email LIKE ?1 ESCAPE '\\' LIMIT 6)
         UNION ALL SELECT * FROM (SELECT 'lead', id, name, status FROM leads WHERE name LIKE ?1 ESCAPE '\\' LIMIT 6)
         UNION ALL SELECT * FROM (SELECT 'deal', d.id, d.name, s.name FROM deals d
           JOIN pipeline_stages s ON s.id = d.stage_id WHERE d.name LIKE ?1 ESCAPE '\\' LIMIT 6)",
    )
    .bind(like_pattern(term))
    .fetch_all(pool)
    .await?)
}
