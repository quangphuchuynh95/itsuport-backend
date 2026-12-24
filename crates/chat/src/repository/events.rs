//! Durable events and command receipts.

use itsuport_core::clock::Timestamp;
use itsuport_core::error::AppError;
use sqlx::{SqliteConnection, SqlitePool};

use crate::dto::ServerEvent;

/// The next sequence number of the conversation.
pub async fn next_seq(tx: &mut SqliteConnection, conversation_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("UPDATE conversations SET latest_seq = latest_seq + 1 WHERE id = ? RETURNING latest_seq")
        .bind(conversation_id)
        .fetch_one(tx)
        .await
}

pub async fn insert(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    seq: i64,
    event: &ServerEvent,
    now: Timestamp,
) -> Result<(), AppError> {
    let json = serde_json::to_string(event).map_err(AppError::internal)?;
    sqlx::query("INSERT INTO conversation_events (conversation_id, seq, event, created_at) VALUES (?, ?, ?, ?)")
        .bind(conversation_id)
        .bind(seq)
        .bind(json)
        .bind(now)
        .execute(tx)
        .await?;
    Ok(())
}

/// Allocates the next number and stores the event under it.
pub async fn append(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    event: &ServerEvent,
    now: Timestamp,
) -> Result<i64, AppError> {
    let seq = next_seq(&mut *tx, conversation_id).await?;
    insert(tx, conversation_id, seq, event, now).await?;
    Ok(seq)
}

/// Committed events after `seq`, in order.
pub async fn after(
    pool: &SqlitePool,
    conversation_id: &str,
    seq: i64,
    limit: u32,
) -> Result<Vec<(i64, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT seq, event FROM conversation_events WHERE conversation_id = ? AND seq > ? ORDER BY seq LIMIT ?",
    )
    .bind(conversation_id)
    .bind(seq)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// The payload hash and the result of a command that was already run.
pub async fn receipt(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    command_id: &str,
) -> Result<Option<(String, i64)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT payload_hash, committed_seq FROM command_receipts WHERE conversation_id = ? AND command_id = ?",
    )
    .bind(conversation_id)
    .bind(command_id)
    .fetch_optional(tx)
    .await
}

/// Records the command with the current sequence, which it answers.
pub async fn insert_receipt(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    command_id: &str,
    payload_hash: &str,
    now: Timestamp,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO command_receipts (conversation_id, command_id, payload_hash, committed_seq, created_at)
         SELECT id, ?, ?, latest_seq, ? FROM conversations WHERE id = ? RETURNING committed_seq",
    )
    .bind(command_id)
    .bind(payload_hash)
    .bind(now)
    .bind(conversation_id)
    .fetch_one(tx)
    .await
}
