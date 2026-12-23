use sqlx::SqliteConnection;

use crate::Result;

/// Who performed an operation. Every write takes one, so agent and workflow
/// changes are always distinguishable from the user's own.
#[derive(Debug, Clone)]
pub enum Actor {
    User,
    System,
    Agent(String),
    Workflow(String),
}

impl Actor {
    fn parts(&self) -> (&'static str, Option<&str>) {
        match self {
            Self::User => ("user", None),
            Self::System => ("system", None),
            Self::Agent(id) => ("agent", Some(id)),
            Self::Workflow(id) => ("workflow", Some(id)),
        }
    }
}

/// Runs on the caller's transaction, so the change and its record commit together.
pub async fn record(
    conn: &mut SqliteConnection,
    actor: &Actor,
    action: &str,
    entity: Option<(&str, &str)>,
    detail: Option<&str>,
) -> Result<()> {
    let (actor_type, actor_id) = actor.parts();
    sqlx::query(
        "INSERT INTO audit_logs (actor_type, actor_id, action, entity_type, entity_id, detail)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(actor_type)
    .bind(actor_id)
    .bind(action)
    .bind(entity.map(|e| e.0))
    .bind(entity.map(|e| e.1))
    .bind(detail)
    .execute(conn)
    .await?;
    Ok(())
}
