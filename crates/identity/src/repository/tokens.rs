use itsuport_core::clock::Timestamp;
use itsuport_core::db::new_id;
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, Type};

/// What a mailed link does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum TokenKind {
    Invite,
    Reset,
}

/// Stores a new token and ends the older ones of the same kind, so only the newest link works.
pub async fn replace(
    tx: &mut SqliteConnection,
    user_id: &str,
    kind: TokenKind,
    token_hash: &str,
    now: Timestamp,
    expires_at: Timestamp,
) -> Result<(), sqlx::Error> {
    delete_of_user(&mut *tx, user_id, kind).await?;
    sqlx::query(
        "INSERT INTO auth_tokens (id, user_id, kind, token_hash, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(user_id)
    .bind(kind)
    .bind(token_hash)
    .bind(expires_at)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn delete_of_user(tx: &mut SqliteConnection, user_id: &str, kind: TokenKind) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM auth_tokens WHERE user_id = ? AND kind = ? AND used_at IS NULL")
        .bind(user_id)
        .bind(kind)
        .execute(tx)
        .await?;
    Ok(())
}

/// Uses up a valid token of an active user and answers whose it was.
pub async fn consume(
    tx: &mut SqliteConnection,
    kind: TokenKind,
    token_hash: &str,
    now: Timestamp,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "UPDATE auth_tokens SET used_at = ?1
         WHERE token_hash = ?2 AND kind = ?3 AND used_at IS NULL AND expires_at > ?1
           AND user_id IN (SELECT id FROM users WHERE state = 'active')
         RETURNING user_id",
    )
    .bind(now)
    .bind(token_hash)
    .bind(kind)
    .fetch_optional(tx)
    .await
}

pub async fn delete_expired(tx: &mut SqliteConnection, now: Timestamp) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM auth_tokens WHERE expires_at <= ?")
        .bind(now)
        .execute(tx)
        .await?;
    Ok(result.rows_affected())
}
