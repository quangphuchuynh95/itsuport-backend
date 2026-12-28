use itsuport_core::clock::Timestamp;
use sqlx::{FromRow, SqliteConnection, SqliteExecutor, SqlitePool};

use crate::dto::NewConversation;

#[derive(Debug, Clone, FromRow)]
pub struct ConversationRow {
    pub id: String,
    pub owner_id: String,
    pub project_id: String,
    pub area_id: Option<String>,
    pub latest_seq: i64,
    pub last_message_at: Timestamp,
}

pub async fn find(executor: impl SqliteExecutor<'_>, id: &str) -> Result<Option<ConversationRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, owner_id, project_id, area_id, latest_seq, last_message_at FROM conversations WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn find_by_key(
    tx: &mut SqliteConnection,
    owner_id: &str,
    key: &str,
) -> Result<Option<ConversationRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, owner_id, project_id, area_id, latest_seq, last_message_at FROM conversations
         WHERE owner_id = ? AND idempotency_key = ?",
    )
    .bind(owner_id)
    .bind(key)
    .fetch_optional(tx)
    .await
}

pub async fn insert(
    tx: &mut SqliteConnection,
    id: &str,
    owner_id: &str,
    request: &NewConversation,
    key: &str,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO conversations (id, owner_id, project_id, area_id, idempotency_key, created_at, last_message_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(owner_id)
    .bind(&request.project_id)
    .bind(&request.area_id)
    .bind(key)
    .bind(now)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn touch(tx: &mut SqliteConnection, id: &str, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE conversations SET last_message_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn set_collecting(tx: &mut SqliteConnection, id: &str, collecting: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE conversations SET is_collecting = ? WHERE id = ?")
        .bind(collecting)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

/// Unsubmitted reports without a message since `before`, unless the AI is working on them.
pub async fn idle(pool: &SqlitePool, before: Timestamp, limit: u32) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM conversations c WHERE is_collecting = 1 AND last_message_at <= ?
           AND NOT EXISTS (SELECT 1 FROM generations g WHERE g.conversation_id = c.id AND g.state = 'active')
         ORDER BY last_message_at LIMIT ?",
    )
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Deletes the report with everything that belongs to it.
pub async fn delete(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM conversations WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}
