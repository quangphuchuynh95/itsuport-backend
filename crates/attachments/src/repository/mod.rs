//! SQL of the `attachments` table.

use itsuport_core::clock::Timestamp;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

use crate::dto::Attachment;

#[derive(Debug, Clone, FromRow)]
pub struct AttachmentRow {
    #[sqlx(flatten)]
    pub file: Attachment,
    pub conversation_id: String,
    pub owner_id: String,
    pub message_id: Option<String>,
    pub object_key: String,
}

const SELECT: &str = "SELECT id, file_name, content_type, size_bytes, conversation_id, owner_id, message_id,
                             object_key
                      FROM attachments WHERE state = 'stored' AND ";

#[derive(Debug)]
pub struct NewAttachment<'a> {
    pub file: &'a Attachment,
    pub conversation_id: &'a str,
    pub owner_id: &'a str,
    pub object_key: &'a str,
    pub sha256: &'a str,
    pub now: Timestamp,
}

pub async fn insert_pending(tx: &mut SqliteConnection, new: NewAttachment<'_>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO attachments (id, conversation_id, owner_id, object_key, file_name, content_type, size_bytes,
                                  sha256, state, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?)",
    )
    .bind(&new.file.id)
    .bind(new.conversation_id)
    .bind(new.owner_id)
    .bind(new.object_key)
    .bind(&new.file.file_name)
    .bind(&new.file.content_type)
    .bind(new.file.size_bytes)
    .bind(new.sha256)
    .bind(new.now)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn mark_stored(tx: &mut SqliteConnection, id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("UPDATE attachments SET state = 'stored' WHERE id = ? AND state = 'pending'")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Bytes that the files of a conversation take.
pub async fn total_size(tx: &mut SqliteConnection, conversation_id: &str) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT coalesce(sum(size_bytes), 0) FROM attachments WHERE conversation_id = ? AND state <> 'deleted'",
    )
    .bind(conversation_id)
    .fetch_one(tx)
    .await
}

pub async fn find(pool: &SqlitePool, id: &str) -> Result<Option<AttachmentRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(SELECT);
    query.push("id = ").push_bind(id.to_owned());
    query.build_query_as().fetch_optional(pool).await
}

/// The files that messages of the conversation use, oldest first.
pub async fn used_in(pool: &SqlitePool, conversation_id: &str) -> Result<Vec<AttachmentRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(SELECT);
    query.push("message_id IS NOT NULL AND conversation_id = ");
    query.push_bind(conversation_id.to_owned()).push(" ORDER BY id");
    query.build_query_as().fetch_all(pool).await
}

/// Links an unused file to a message. `None` when it is not there, not the owner's or already used.
pub async fn attach(
    tx: &mut SqliteConnection,
    id: &str,
    conversation_id: &str,
    owner_id: &str,
    message_id: &str,
) -> Result<Option<Attachment>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE attachments SET message_id = ?
         WHERE id = ? AND conversation_id = ? AND owner_id = ? AND message_id IS NULL AND state = 'stored'
         RETURNING id, file_name, content_type, size_bytes",
    )
    .bind(message_id)
    .bind(id)
    .bind(conversation_id)
    .bind(owner_id)
    .fetch_optional(tx)
    .await
}

/// Marks files that no message uses for deletion.
pub async fn mark_unused(tx: &mut SqliteConnection, before: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE attachments SET state = 'deleting' WHERE message_id IS NULL AND created_at < ?")
        .bind(before)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn mark_conversation(tx: &mut SqliteConnection, conversation_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE attachments SET state = 'deleting' WHERE conversation_id = ? AND state <> 'deleted'")
        .bind(conversation_id)
        .execute(tx)
        .await?;
    Ok(())
}

/// Ids and object keys of the files to delete.
pub async fn deleting(pool: &SqlitePool, limit: u32) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT id, object_key FROM attachments WHERE state = 'deleting' ORDER BY id LIMIT ?")
        .bind(limit)
        .fetch_all(pool)
        .await
}

/// After the object is gone: a used file stays listed in its message, an unused one disappears.
pub async fn finish_delete(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM attachments WHERE id = ? AND message_id IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE attachments SET state = 'deleted' WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}
