use itsuport_core::clock::Timestamp;
use itsuport_core::db::new_id;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

/// A session joined with its active user.
#[derive(Debug, FromRow)]
pub struct SessionRow {
    pub id: String,
    pub user_id: String,
    pub role_id: String,
    pub is_protected: bool,
    pub last_seen_at: Timestamp,
}

/// The live session of a token. `idle_since` is the oldest accepted activity.
pub async fn find_live(
    pool: &SqlitePool,
    token_hash: &str,
    now: Timestamp,
    idle_since: Timestamp,
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT s.id, s.user_id, u.role_id, r.is_protected, s.last_seen_at
         FROM sessions s JOIN users u ON u.id = s.user_id JOIN roles r ON r.id = u.role_id
         WHERE s.token_hash = ? AND s.expires_at > ? AND s.last_seen_at > ? AND u.state = 'active'",
    )
    .bind(token_hash)
    .bind(now)
    .bind(idle_since)
    .fetch_optional(pool)
    .await
}

pub async fn permissions(pool: &SqlitePool, role_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT permission FROM role_permissions WHERE role_id = ?")
        .bind(role_id)
        .fetch_all(pool)
        .await
}

pub async fn insert(
    tx: &mut SqliteConnection,
    user_id: &str,
    token_hash: &str,
    now: Timestamp,
    expires_at: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(user_id)
    .bind(token_hash)
    .bind(now)
    .bind(now)
    .bind(expires_at)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn touch(tx: &mut SqliteConnection, id: &str, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE sessions SET last_seen_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn delete(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn delete_of_user(tx: &mut SqliteConnection, user_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(user_id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn delete_ended(
    tx: &mut SqliteConnection,
    now: Timestamp,
    idle_since: Timestamp,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM sessions WHERE expires_at <= ? OR last_seen_at <= ?")
        .bind(now)
        .bind(idle_since)
        .execute(tx)
        .await?;
    Ok(result.rows_affected())
}
