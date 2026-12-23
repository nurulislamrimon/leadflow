use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};

use crate::{Actor, Error, Result, audit, db, validate};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq)]
pub struct Settings {
    pub theme: String,
    pub workspace_name: String,
    pub owner_name: String,
    pub default_currency: String,
}

pub async fn get(pool: &SqlitePool) -> Result<Settings> {
    Ok(sqlx::query_as("SELECT theme, workspace_name, owner_name, default_currency FROM settings")
        .fetch_one(pool)
        .await?)
}

pub async fn update(pool: &SqlitePool, actor: &Actor, input: Settings) -> Result<Settings> {
    if !["light", "dark", "system"].contains(&input.theme.as_str()) {
        return Err(Error::invalid("Theme must be light, dark or system."));
    }
    let workspace_name = validate::required("Workspace name", &input.workspace_name)?;
    let owner_name = validate::text("Your name", Some(&input.owner_name))?.unwrap_or_default();
    let currency = validate::currency(&input.default_currency)?;

    let mut tx = db::write_tx(pool).await?;
    sqlx::query(
        "UPDATE settings SET theme = ?, workspace_name = ?, owner_name = ?, default_currency = ?,
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(&input.theme)
    .bind(workspace_name)
    .bind(owner_name)
    .bind(currency)
    .execute(&mut *tx)
    .await?;
    audit::record(&mut tx, actor, "settings.updated", None, None).await?;
    tx.commit().await?;
    get(pool).await
}
