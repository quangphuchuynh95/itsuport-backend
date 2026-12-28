use itsuport_core::clock::Timestamp;
use sqlx::types::Json;
use sqlx::{FromRow, SqliteConnection, SqliteExecutor, SqlitePool};

use crate::dto::{Message, MessageRole, Question};

#[derive(Debug, Clone, FromRow)]
pub struct MessageRow {
    pub id: String,
    pub seq: i64,
    pub role: MessageRole,
    pub text: String,
    pub questions: Option<Json<Vec<Question>>>,
    pub generation_id: Option<String>,
    pub created_at: Timestamp,
}

pub async fn insert(
    tx: &mut SqliteConnection,
    conversation_id: &str,
    seq: i64,
    message: &Message,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO messages (id, conversation_id, seq, role, text, questions, generation_id, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&message.message_id)
    .bind(conversation_id)
    .bind(seq)
    .bind(message.role)
    .bind(&message.text)
    .bind(message.questions.as_ref().map(Json))
    .bind(&message.generation_id)
    .bind(message.created_at)
    .execute(tx)
    .await?;
    Ok(())
}

/// Up to `limit` messages before `before_seq`, newest first.
pub async fn newest(
    pool: &SqlitePool,
    conversation_id: &str,
    before_seq: Option<i64>,
    limit: u32,
) -> Result<Vec<MessageRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, seq, role, text, questions, generation_id, created_at FROM messages
         WHERE conversation_id = ?1 AND (?2 IS NULL OR seq < ?2) ORDER BY seq DESC LIMIT ?3",
    )
    .bind(conversation_id)
    .bind(before_seq)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// The sequence of the employee's newest message, 0 without one.
pub async fn latest_employee_seq(executor: impl SqliteExecutor<'_>, conversation_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT coalesce(max(seq), 0) FROM messages WHERE conversation_id = ? AND role = 'employee'")
        .bind(conversation_id)
        .fetch_one(executor)
        .await
}
