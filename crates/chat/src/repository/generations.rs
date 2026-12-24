use itsuport_core::clock::Timestamp;
use sqlx::{FromRow, SqliteConnection, SqliteExecutor};

use crate::dto::{FailureCode, GenerationRef};

#[derive(Debug, Clone, FromRow)]
pub struct GenerationRow {
    pub id: String,
    pub message_id: String,
    pub state: String,
    pub cancel_requested: bool,
    pub up_to_seq: i64,
    pub failure_code: Option<FailureCode>,
}

impl GenerationRow {
    pub fn is_active(&self) -> bool {
        self.state == "active"
    }

    pub fn reference(&self) -> GenerationRef {
        GenerationRef {
            generation_id: self.id.clone(),
            message_id: self.message_id.clone(),
        }
    }
}

pub async fn latest(
    executor: impl SqliteExecutor<'_>,
    conversation_id: &str,
) -> Result<Option<GenerationRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, message_id, state, cancel_requested, up_to_seq, failure_code FROM generations
         WHERE conversation_id = ? ORDER BY id DESC LIMIT 1",
    )
    .bind(conversation_id)
    .fetch_optional(executor)
    .await
}

pub async fn insert(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    generation: &GenerationRef,
    up_to_seq: i64,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO generations (id, conversation_id, message_id, state, up_to_seq, started_at)
         VALUES (?, ?, ?, 'active', ?, ?)",
    )
    .bind(&generation.generation_id)
    .bind(conversation_id)
    .bind(&generation.message_id)
    .bind(up_to_seq)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Asks the active generation to stop. `false` when it is not active any more.
pub async fn request_cancel(tx: &mut SqliteConnection, conversation_id: &str, id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE generations SET cancel_requested = 1 WHERE id = ? AND conversation_id = ? AND state = 'active'",
    )
    .bind(id)
    .bind(conversation_id)
    .execute(tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Ends an active generation. Without a code it is done.
pub async fn finish(
    tx: &mut SqliteConnection,
    id: &str,
    failure: Option<FailureCode>,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    let state = match failure {
        None => "done",
        Some(FailureCode::Cancelled) => "cancelled",
        Some(_) => "failed",
    };
    sqlx::query("UPDATE generations SET state = ?, failure_code = ?, finished_at = ? WHERE id = ?")
        .bind(state)
        .bind(failure)
        .bind(now)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}
