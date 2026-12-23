use std::{path::Path, time::Duration};

use sqlx::{
    Sqlite, SqlitePool, Transaction,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};

use crate::{Error, Result};

static MIGRATOR: Migrator = sqlx::migrate!();

/// Opens the database and applies pending migrations. An existing database is
/// copied to `backups/` first, so a failed upgrade never costs user data.
pub async fn open(path: &Path) -> Result<SqlitePool> {
    let existed = path.exists();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new().max_connections(4).connect_with(options).await?;

    let current = schema_version(&pool).await?;
    let latest = MIGRATOR.iter().map(|m| m.version).max().unwrap_or(0);
    if current > latest {
        return Err(Error::invalid(
            "This database was created by a newer version of LeadFlow AI. Install the latest version to open it.",
        ));
    }
    if existed && current > 0 && current < latest {
        let dir = path.with_file_name("backups");
        std::fs::create_dir_all(&dir)?;
        let target = dir.join(format!("before-upgrade-from-v{current}.db"));
        if !target.exists() {
            backup(&pool, &target).await?;
        }
    }
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Writes a consistent copy of the live database. Fails if `target` exists.
pub async fn backup(pool: &SqlitePool, target: &Path) -> Result<()> {
    let target = target.to_str().ok_or_else(|| Error::invalid("The backup path is not valid Unicode."))?;
    sqlx::query("VACUUM INTO ?").bind(target).execute(pool).await?;
    Ok(())
}

pub async fn schema_version(pool: &SqlitePool) -> Result<i64> {
    let has_table: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = '_sqlx_migrations')")
            .fetch_one(pool)
            .await?;
    if !has_table {
        return Ok(0);
    }
    Ok(sqlx::query_scalar("SELECT coalesce(max(version), 0) FROM _sqlx_migrations WHERE success")
        .fetch_one(pool)
        .await?)
}

/// Takes the write lock up front. A deferred transaction that reads and then
/// writes can fail with SQLITE_BUSY regardless of the busy timeout.
pub async fn write_tx(pool: &SqlitePool) -> Result<Transaction<'static, Sqlite>> {
    Ok(pool.begin_with("BEGIN IMMEDIATE").await?)
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
