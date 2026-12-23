use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, types::Json};

use super::{Entity, Extras, ListQuery, Record, and_eq, finish_save, lookups};
use crate::{Actor, Error, Result, db, validate};

pub const STATUSES: &[&str] = &["active", "inactive", "do_not_contact"];

#[derive(Debug, Serialize, FromRow)]
pub struct Contact {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub job_title: Option<String>,
    pub company_id: Option<String>,
    pub company_name: Option<String>,
    pub linkedin_url: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub source: Option<String>,
    pub status: String,
    pub tags: Json<Vec<String>>,
    pub created_at: String,
    pub updated_at: String,
}

impl Record for Contact {
    const ENTITY: Entity = Entity::Contact;
    const COLUMNS: &'static str = "t.*, c.name AS company_name, s.name AS source";
    const JOINS: &'static str =
        "LEFT JOIN companies c ON c.id = t.company_id LEFT JOIN lead_sources s ON s.id = t.source_id";
    const SEARCH: &'static [&'static str] = &["t.name", "t.email", "t.phone", "t.job_title", "t.location", "c.name"];
    const DUPLICATE: &'static str = "EXISTS (SELECT 1 FROM contacts d WHERE d.id <> t.id AND d.email = t.email
        UNION ALL SELECT 1 FROM contacts d WHERE d.id <> t.id AND d.name = t.name COLLATE NOCASE
          AND d.company_id IS t.company_id)";

    fn sort(key: &str) -> Option<&'static str> {
        Some(match key {
            "name" => "t.name COLLATE NOCASE",
            "email" => "t.email",
            "job_title" => "t.job_title COLLATE NOCASE",
            "company_name" => "c.name COLLATE NOCASE",
            "location" => "t.location COLLATE NOCASE",
            "status" => "t.status",
            "source" => "s.name",
            "created_at" => "t.created_at",
            "updated_at" => "t.updated_at",
            _ => return None,
        })
    }

    fn filter(qb: &mut QueryBuilder<Sqlite>, q: &ListQuery) {
        and_eq(qb, "t.status", &q.status);
        and_eq(qb, "t.company_id", &q.company_id);
        and_eq(qb, "t.source_id", &q.source_id);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ContactInput {
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub job_title: Option<String>,
    pub company_id: Option<String>,
    pub linkedin_url: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Creates a contact, or replaces the one with the given id.
pub async fn save(
    conn: &mut SqliteConnection,
    actor: &Actor,
    id: Option<&str>,
    input: &ContactInput,
) -> Result<String> {
    let name = validate::required("Name", &input.name)?;
    let status = input.status.as_deref().unwrap_or("active");
    validate::one_of("Status", status, STATUSES)?;
    let source = lookups::source_id(conn, input.source.as_deref()).await?;
    let created = id.is_none();
    let id = id.map_or_else(db::new_id, str::to_owned);
    if created {
        sqlx::query("INSERT INTO contacts (id, name) VALUES (?, ?)").bind(&id).bind(&name).execute(&mut *conn).await?;
    }
    let updated = sqlx::query(
        "UPDATE contacts SET name = ?, email = ?, phone = ?, job_title = ?, company_id = ?, linkedin_url = ?, website = ?,
           location = ?, source_id = ?, status = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
         WHERE id = ?",
    )
    .bind(name)
    .bind(validate::email(input.email.as_deref())?)
    .bind(validate::text("Phone", input.phone.as_deref())?)
    .bind(validate::text("Job title", input.job_title.as_deref())?)
    .bind(validate::text("Company", input.company_id.as_deref())?)
    .bind(validate::web_url("LinkedIn", input.linkedin_url.as_deref())?)
    .bind(validate::web_url("Website", input.website.as_deref())?)
    .bind(validate::text("Location", input.location.as_deref())?)
    .bind(source)
    .bind(status)
    .bind(&id)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(Error::NotFound("Contact"));
    }
    finish_save(conn, actor, Entity::Contact, &id, created, &input.extras).await?;
    Ok(id)
}

/// The existing contact with the same email or, failing that, the same name at the same company.
pub async fn find_duplicate(
    conn: &mut SqliteConnection,
    name: &str,
    email: Option<&str>,
    company_id: Option<&str>,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM (SELECT id, 0 AS rank FROM contacts WHERE email = ?1
           UNION ALL SELECT id, 1 FROM contacts WHERE name = ?2 COLLATE NOCASE AND company_id IS ?3)
         ORDER BY rank LIMIT 1",
    )
    .bind(validate::email(email)?)
    .bind(name.trim())
    .bind(company_id)
    .fetch_optional(conn)
    .await?)
}
