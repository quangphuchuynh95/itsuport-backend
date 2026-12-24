use itsuport_core::clock::Timestamp;
use itsuport_core::db::new_id;
use sqlx::types::Json;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::dto::{ActorKind, FieldChange};

#[derive(Debug, FromRow)]
pub struct ActivityRow {
    pub id: String,
    pub actor_kind: ActorKind,
    pub actor_id: Option<String>,
    pub action: String,
    #[sqlx(json)]
    pub changes: Vec<FieldChange>,
    pub created_at: Timestamp,
}

pub async fn insert(
    tx: &mut SqliteConnection,
    ticket_id: &str,
    actor: (ActorKind, Option<&str>),
    action: &str,
    changes: &[FieldChange],
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ticket_activity (id, ticket_id, actor_kind, actor_id, action, changes, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(ticket_id)
    .bind(actor.0)
    .bind(actor.1)
    .bind(action)
    .bind(Json(changes))
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Newest first, up to `limit + 1`.
pub async fn list(
    pool: &SqlitePool,
    ticket_id: &str,
    before_id: Option<&str>,
    limit: u32,
) -> Result<Vec<ActivityRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, actor_kind, actor_id, action, changes, created_at FROM ticket_activity
         WHERE ticket_id = ?1 AND (?2 IS NULL OR id < ?2) ORDER BY id DESC LIMIT ?3",
    )
    .bind(ticket_id)
    .bind(before_id)
    .bind(limit + 1)
    .fetch_all(pool)
    .await
}
