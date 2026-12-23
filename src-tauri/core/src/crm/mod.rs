//! CRM records. The four record types share listing, tagging, custom fields and
//! bulk changes; each type's own module holds only what is specific to it.

pub mod activities;
pub mod companies;
pub mod contacts;
pub mod csv_io;
pub mod deals;
pub mod leads;
pub mod lookups;
pub mod overview;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, FromRow, QueryBuilder, Sqlite, SqliteConnection, SqlitePool, sqlite::SqliteRow};

use crate::{Actor, Error, Result, audit, db, validate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Entity {
    Company,
    Contact,
    Lead,
    Deal,
}

impl Entity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Company => "company",
            Self::Contact => "contact",
            Self::Lead => "lead",
            Self::Deal => "deal",
        }
    }

    pub fn table(self) -> &'static str {
        match self {
            Self::Company => "companies",
            Self::Contact => "contacts",
            Self::Lead => "leads",
            Self::Deal => "deals",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Company => "Company",
            Self::Contact => "Contact",
            Self::Lead => "Lead",
            Self::Deal => "Deal",
        }
    }
}

/// List filters. Ones that do not apply to a record type are ignored by it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ListQuery {
    pub search: String,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub stage_id: Option<String>,
    pub company_id: Option<String>,
    pub source_id: Option<String>,
    pub tag_id: Option<String>,
    /// Only records that share an email address, website or name with another.
    pub duplicates: bool,
    pub ids: Vec<String>,
    pub sort: Option<String>,
    pub desc: bool,
    pub limit: Option<i64>,
    pub offset: i64,
}

#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}

/// A record type that can be listed. The constants are SQL fragments written in
/// this crate; user input only ever reaches SQL as bound parameters.
pub trait Record: for<'r> FromRow<'r, SqliteRow> + Serialize + Send + Unpin {
    const ENTITY: Entity;
    /// Columns, with the record's own table aliased as `t`.
    const COLUMNS: &'static str;
    const JOINS: &'static str;
    const SEARCH: &'static [&'static str];
    /// True for a row that has a duplicate.
    const DUPLICATE: &'static str;

    /// Maps a requested sort key to a SQL expression.
    fn sort(key: &str) -> Option<&'static str>;
    fn filter(qb: &mut QueryBuilder<Sqlite>, query: &ListQuery);
}

const MAX_PAGE: i64 = 500;

pub(crate) fn and_eq(qb: &mut QueryBuilder<Sqlite>, column: &'static str, value: &Option<String>) {
    if let Some(value) = value {
        qb.push(" AND ").push(column).push(" = ").push_bind(value.clone());
    }
}

/// Matches `term` anywhere in the value, treating `%` and `_` literally.
pub(crate) fn like_pattern(term: &str) -> String {
    format!("%{}%", term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

fn push_where<T: Record>(qb: &mut QueryBuilder<Sqlite>, query: &ListQuery) {
    qb.push(" WHERE 1 = 1");
    // shortcut: LIKE scans the table, move to FTS5 if lists pass roughly 100k rows.
    for term in query.search.split_whitespace().take(8) {
        let pattern = like_pattern(term);
        qb.push(" AND (");
        for (i, column) in T::SEARCH.iter().enumerate() {
            if i > 0 {
                qb.push(" OR ");
            }
            qb.push(*column).push(" LIKE ").push_bind(pattern.clone()).push(" ESCAPE '\\'");
        }
        qb.push(")");
    }
    if let Some(tag) = &query.tag_id {
        let e = T::ENTITY.name();
        qb.push(format!(" AND EXISTS (SELECT 1 FROM {e}_tags x WHERE x.{e}_id = t.id AND x.tag_id = "))
            .push_bind(tag.clone())
            .push(")");
    }
    if !query.ids.is_empty() {
        qb.push(" AND t.id IN (SELECT value FROM json_each(")
            .push_bind(serde_json::json!(query.ids).to_string())
            .push("))");
    }
    if query.duplicates {
        qb.push(" AND ").push(T::DUPLICATE);
    }
    T::filter(qb, query);
}

fn select<T: Record>() -> String {
    let (e, table) = (T::ENTITY.name(), T::ENTITY.table());
    format!(
        "SELECT {}, (SELECT coalesce(json_group_array(g.name), '[]') FROM {e}_tags x
           JOIN tags g ON g.id = x.tag_id WHERE x.{e}_id = t.id) AS tags
         FROM {table} t {}",
        T::COLUMNS,
        T::JOINS
    )
}

pub async fn list<T: Record>(pool: &SqlitePool, query: &ListQuery) -> Result<Page<T>> {
    let mut count = QueryBuilder::<Sqlite>::new(format!("SELECT count(*) FROM {} t {}", T::ENTITY.table(), T::JOINS));
    push_where::<T>(&mut count, query);
    let total = count.build_query_scalar().fetch_one(pool).await?;

    let sort = match &query.sort {
        Some(key) => T::sort(key).ok_or_else(|| Error::invalid(format!("Cannot sort by \"{key}\".")))?,
        None => "t.created_at",
    };
    let desc = if query.desc || query.sort.is_none() { "DESC" } else { "ASC" };
    let mut qb = QueryBuilder::<Sqlite>::new(select::<T>());
    push_where::<T>(&mut qb, query);
    // Empty values always go last, and the id keeps paging stable between equal values.
    qb.push(format!(" ORDER BY {sort} IS NULL, {sort} {desc}, t.id {desc} LIMIT "))
        .push_bind(query.limit.unwrap_or(50).clamp(1, MAX_PAGE))
        .push(" OFFSET ")
        .push_bind(query.offset.max(0));
    Ok(Page { items: qb.build_query_as().fetch_all(pool).await?, total })
}

pub async fn get<T: Record>(pool: &SqlitePool, id: &str) -> Result<T> {
    sqlx::query_as(AssertSqlSafe(format!("{} WHERE t.id = ?", select::<T>())))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(Error::NotFound(T::ENTITY.label()))
}

/// Tags and custom values, which every record type accepts when saved.
/// A field left out of the input is left unchanged.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Extras {
    pub tags: Option<Vec<String>>,
    pub custom: Option<HashMap<String, String>>,
}

pub(crate) async fn finish_save(
    conn: &mut SqliteConnection,
    actor: &Actor,
    entity: Entity,
    id: &str,
    created: bool,
    extras: &Extras,
) -> Result<()> {
    if let Some(tags) = &extras.tags {
        let e = entity.name();
        sqlx::query(AssertSqlSafe(format!("DELETE FROM {e}_tags WHERE {e}_id = ?")))
            .bind(id)
            .execute(&mut *conn)
            .await?;
        for tag in tags {
            add_tag(conn, entity, id, tag).await?;
        }
    }
    if let Some(custom) = &extras.custom {
        lookups::set_custom_values(conn, entity, id, custom).await?;
    }
    let action = format!("{}.{}", entity.name(), if created { "created" } else { "updated" });
    audit::record(conn, actor, &action, Some((entity.name(), id)), None).await
}

async fn add_tag(conn: &mut SqliteConnection, entity: Entity, id: &str, name: &str) -> Result<()> {
    let name = validate::required("Tag", name)?;
    sqlx::query("INSERT INTO tags (id, name) VALUES (?, ?) ON CONFLICT DO NOTHING")
        .bind(db::new_id())
        .bind(&name)
        .execute(&mut *conn)
        .await?;
    let e = entity.name();
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO {e}_tags ({e}_id, tag_id) SELECT ?, id FROM tags WHERE name = ? ON CONFLICT DO NOTHING"
    )))
    .bind(id)
    .bind(&name)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum BulkChange {
    Status(String),
    Priority(String),
    Stage(String),
    AddTag(String),
    Delete,
}

/// Applies one change to many records, all or nothing. Returns how many changed
/// and the stored attachments that the caller must now remove from disk.
pub async fn bulk(
    pool: &SqlitePool,
    actor: &Actor,
    entity: Entity,
    ids: &[String],
    change: &BulkChange,
) -> Result<(u64, Vec<String>)> {
    let not_supported = || Err(Error::invalid(format!("{} records do not support this change.", entity.label())));
    let mut files = Vec::new();
    let mut changed = 0;
    let mut tx = db::write_tx(pool).await?;
    let (e, table) = (entity.name(), entity.table());
    for id in ids {
        let affected = match change {
            BulkChange::Delete => {
                files.extend(
                    sqlx::query_scalar::<_, String>(AssertSqlSafe(format!(
                        "SELECT id FROM attachments WHERE {e}_id = ?"
                    )))
                    .bind(id)
                    .fetch_all(&mut *tx)
                    .await?,
                );
                sqlx::query(AssertSqlSafe(format!("DELETE FROM {table} WHERE id = ?")))
                    .bind(id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected()
            }
            BulkChange::Status(status) => {
                let allowed = match entity {
                    Entity::Contact => contacts::STATUSES,
                    Entity::Lead => leads::STATUSES,
                    _ => return not_supported(),
                };
                validate::one_of("Status", status, allowed)?;
                set_column(&mut tx, table, "status", status, id).await?
            }
            BulkChange::Priority(priority) => {
                if entity != Entity::Lead {
                    return not_supported();
                }
                validate::one_of("Priority", priority, leads::PRIORITIES)?;
                set_column(&mut tx, table, "priority", priority, id).await?
            }
            BulkChange::Stage(stage) => {
                if entity != Entity::Deal {
                    return not_supported();
                }
                u64::from(deals::set_stage(&mut tx, id, stage).await?)
            }
            BulkChange::AddTag(tag) => {
                add_tag(&mut tx, entity, id, tag).await?;
                1
            }
        };
        if affected > 0 {
            changed += affected;
            let (action, detail) = match change {
                BulkChange::Delete => ("deleted", None),
                BulkChange::Status(v) => ("status_changed", Some(v)),
                BulkChange::Priority(v) => ("priority_changed", Some(v)),
                BulkChange::Stage(v) => ("stage_changed", Some(v)),
                BulkChange::AddTag(v) => ("tagged", Some(v)),
            };
            audit::record(&mut tx, actor, &format!("{e}.{action}"), Some((e, id)), detail.map(String::as_str)).await?;
        }
    }
    tx.commit().await?;
    Ok((changed, files))
}

async fn set_column(conn: &mut SqliteConnection, table: &str, column: &str, value: &str, id: &str) -> Result<u64> {
    Ok(sqlx::query(AssertSqlSafe(format!(
        "UPDATE {table} SET {column} = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?"
    )))
    .bind(value)
    .bind(id)
    .execute(conn)
    .await?
    .rows_affected())
}
