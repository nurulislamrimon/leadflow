use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, types::Json};

use super::{Entity, Extras, ListQuery, Record, finish_save};
use crate::{Actor, Error, Result, db, validate};

#[derive(Debug, Serialize, FromRow)]
pub struct Company {
    pub id: String,
    pub name: String,
    pub website: Option<String>,
    pub industry: Option<String>,
    pub size: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    pub opportunities: Option<String>,
    pub linkedin_url: Option<String>,
    pub x_url: Option<String>,
    pub facebook_url: Option<String>,
    pub contact_count: i64,
    pub tags: Json<Vec<String>>,
    pub created_at: String,
    pub updated_at: String,
}

impl Record for Company {
    const ENTITY: Entity = Entity::Company;
    const COLUMNS: &'static str = "t.*, (SELECT count(*) FROM contacts c WHERE c.company_id = t.id) AS contact_count";
    const JOINS: &'static str = "";
    const SEARCH: &'static [&'static str] = &["t.name", "t.website", "t.industry", "t.location"];
    const DUPLICATE: &'static str = "EXISTS (SELECT 1 FROM companies d WHERE d.id <> t.id AND d.domain = t.domain
        UNION ALL SELECT 1 FROM companies d WHERE d.id <> t.id AND d.name = t.name COLLATE NOCASE)";

    fn sort(key: &str) -> Option<&'static str> {
        Some(match key {
            "name" => "t.name COLLATE NOCASE",
            "industry" => "t.industry COLLATE NOCASE",
            "size" => "t.size",
            "location" => "t.location COLLATE NOCASE",
            "contact_count" => "contact_count",
            "created_at" => "t.created_at",
            "updated_at" => "t.updated_at",
            _ => return None,
        })
    }

    fn filter(_: &mut QueryBuilder<Sqlite>, _: &ListQuery) {}
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CompanyInput {
    pub name: String,
    pub website: Option<String>,
    pub industry: Option<String>,
    pub size: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    pub opportunities: Option<String>,
    pub linkedin_url: Option<String>,
    pub x_url: Option<String>,
    pub facebook_url: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Creates a company, or replaces the one with the given id.
pub async fn save(
    conn: &mut SqliteConnection,
    actor: &Actor,
    id: Option<&str>,
    input: &CompanyInput,
) -> Result<String> {
    let name = validate::required("Company name", &input.name)?;
    let website = validate::web_url("Website", input.website.as_deref())?;
    let created = id.is_none();
    let id = id.map_or_else(db::new_id, str::to_owned);
    if created {
        sqlx::query("INSERT INTO companies (id, name) VALUES (?, ?)").bind(&id).bind(&name).execute(&mut *conn).await?;
    }
    let updated = sqlx::query(
        "UPDATE companies SET name = ?, website = ?, domain = ?, industry = ?, size = ?, location = ?, description = ?,
           opportunities = ?, linkedin_url = ?, x_url = ?, facebook_url = ?,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(name)
    .bind(&website)
    .bind(validate::domain(website.as_deref()))
    .bind(validate::text("Industry", input.industry.as_deref())?)
    .bind(validate::text("Company size", input.size.as_deref())?)
    .bind(validate::text("Location", input.location.as_deref())?)
    .bind(validate::long_text("Description", input.description.as_deref())?)
    .bind(validate::long_text("Opportunities", input.opportunities.as_deref())?)
    .bind(validate::web_url("LinkedIn", input.linkedin_url.as_deref())?)
    .bind(validate::web_url("X", input.x_url.as_deref())?)
    .bind(validate::web_url("Facebook", input.facebook_url.as_deref())?)
    .bind(&id)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Company"));
    }
    finish_save(conn, actor, Entity::Company, &id, created, &input.extras).await?;
    Ok(id)
}

/// The existing company with the same website or, failing that, the same name.
pub async fn find_duplicate(conn: &mut SqliteConnection, name: &str, website: Option<&str>) -> Result<Option<String>> {
    let domain = validate::domain(validate::web_url("Website", website)?.as_deref());
    Ok(sqlx::query_scalar(
        "SELECT id FROM (SELECT id, 0 AS rank FROM companies WHERE domain = ?1
           UNION ALL SELECT id, 1 FROM companies WHERE name = ?2 COLLATE NOCASE) ORDER BY rank LIMIT 1",
    )
    .bind(domain)
    .bind(name.trim())
    .fetch_optional(conn)
    .await?)
}

/// Used by CSV import, where a company arrives as a bare name.
pub async fn find_or_create(conn: &mut SqliteConnection, actor: &Actor, name: &str) -> Result<String> {
    if let Some(id) = find_duplicate(conn, name, None).await? {
        return Ok(id);
    }
    save(conn, actor, None, &CompanyInput { name: name.into(), ..Default::default() }).await
}
