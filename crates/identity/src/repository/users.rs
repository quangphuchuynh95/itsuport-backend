use itsuport_core::clock::Timestamp;
use itsuport_core::page::Cursor;
use serde::Serialize;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, SqliteExecutor, SqlitePool};
use ts_rs::TS;

use crate::dto::{User, UserState};

/// How other modules show a user.
#[derive(Debug, Clone, Serialize, TS, FromRow)]
pub struct UserName {
    pub id: String,
    pub display_name: String,
    pub email: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserRow {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub role_id: String,
    pub role_name: String,
    pub is_protected: bool,
    pub state: UserState,
    pub has_password: bool,
    pub created_at: Timestamp,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            display_name: row.display_name,
            role_id: row.role_id,
            role_name: row.role_name,
            state: row.state,
            invite_pending: !row.has_password,
            created_at: row.created_at,
        }
    }
}

const SELECT: &str = "
    SELECT u.id, u.email, u.display_name, u.role_id, r.name AS role_name, r.is_protected, u.state, u.created_at,
           EXISTS (SELECT 1 FROM password_credentials c WHERE c.user_id = u.id) AS has_password
    FROM users u JOIN roles r ON r.id = u.role_id WHERE ";

#[derive(Debug, Default)]
pub struct Filter<'a> {
    pub text: Option<&'a str>,
    pub state: Option<UserState>,
    pub role_id: Option<&'a str>,
    pub after: Option<Cursor>,
}

/// Users by email, up to `limit + 1` of them.
pub async fn list(pool: &SqlitePool, filter: Filter<'_>, limit: u32) -> Result<Vec<UserRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(SELECT);
    query.push("1 = 1");
    if let Some(text) = filter.text {
        // `instr` needs no escaping, unlike LIKE.
        query
            .push(" AND (instr(lower(u.email), ")
            .push_bind(text.to_lowercase());
        query
            .push(") OR instr(lower(u.display_name), ")
            .push_bind(text.to_lowercase())
            .push("))");
    }
    if let Some(state) = filter.state {
        query.push(" AND u.state = ").push_bind(state);
    }
    if let Some(role_id) = filter.role_id {
        query.push(" AND u.role_id = ").push_bind(role_id.to_owned());
    }
    if let Some(after) = filter.after {
        query.push(" AND u.email > ").push_bind(after.key);
    }
    query.push(" ORDER BY u.email LIMIT ").push_bind(limit + 1);
    query.build_query_as().fetch_all(pool).await
}

async fn one(
    executor: impl SqliteExecutor<'_>,
    condition: &'static str,
    value: &str,
) -> Result<Option<UserRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(SELECT);
    query.push(condition).push_bind(value.to_owned());
    query.build_query_as().fetch_optional(executor).await
}

pub async fn find(executor: impl SqliteExecutor<'_>, id: &str) -> Result<Option<UserRow>, sqlx::Error> {
    one(executor, "u.id = ", id).await
}

pub async fn find_by_email(executor: impl SqliteExecutor<'_>, email: &str) -> Result<Option<UserRow>, sqlx::Error> {
    one(executor, "u.email = ", email).await
}

pub async fn names(pool: &SqlitePool, ids: &[&str]) -> Result<Vec<UserName>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT id, display_name, email FROM users WHERE id IN (");
    let mut list = query.separated(", ");
    for &id in ids {
        list.push_bind(id.to_owned());
    }
    query.push(")");
    query.build_query_as().fetch_all(pool).await
}

pub async fn password_hash(pool: &SqlitePool, user_id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT password_hash FROM password_credentials WHERE user_id = ?")
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn insert(
    tx: &mut SqliteConnection,
    id: &str,
    email: &str,
    display_name: &str,
    role_id: &str,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO users (id, email, display_name, role_id, state, created_at, updated_at)
         VALUES (?, ?, ?, ?, 'active', ?, ?)",
    )
    .bind(id)
    .bind(email)
    .bind(display_name)
    .bind(role_id)
    .bind(now)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn update(tx: &mut SqliteConnection, user: &UserRow, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET display_name = ?, role_id = ?, state = ?, updated_at = ? WHERE id = ?")
        .bind(&user.display_name)
        .bind(&user.role_id)
        .bind(user.state)
        .bind(now)
        .bind(&user.id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn set_password(
    tx: &mut SqliteConnection,
    user_id: &str,
    hash: &str,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO password_credentials (user_id, password_hash, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET password_hash = excluded.password_hash, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(hash)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Whether someone besides `user_id` can sign in as an admin.
pub async fn another_admin_exists(tx: &mut SqliteConnection, user_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM users u JOIN roles r ON r.id = u.role_id
             JOIN password_credentials c ON c.user_id = u.id
             WHERE r.is_protected = 1 AND u.state = 'active' AND u.id <> ?
         )",
    )
    .bind(user_id)
    .fetch_one(tx)
    .await
}

pub async fn ids_with_role(tx: &mut SqliteConnection, role_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM users WHERE role_id = ?")
        .bind(role_id)
        .fetch_all(tx)
        .await
}
