use itsuport_core::clock::Timestamp;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::dto::Role;

#[derive(Debug, FromRow)]
pub struct RoleRow {
    pub id: String,
    pub name: String,
    pub is_protected: bool,
}

pub async fn find(tx: &mut SqliteConnection, id: &str) -> Result<Option<RoleRow>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, is_protected FROM roles WHERE id = ?")
        .bind(id)
        .fetch_optional(tx)
        .await
}

pub async fn protected_id(tx: &mut SqliteConnection) -> Result<String, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM roles WHERE is_protected = 1")
        .fetch_one(tx)
        .await
}

/// Every role by name, the protected one first. It gets `catalog`, because it always has every permission.
pub async fn list(pool: &SqlitePool, catalog: &[&str]) -> Result<Vec<Role>, sqlx::Error> {
    let rows: Vec<(String, String, bool, u32)> = sqlx::query_as(
        "SELECT id, name, is_protected, (SELECT count(*) FROM users WHERE role_id = roles.id)
         FROM roles ORDER BY is_protected DESC, name",
    )
    .fetch_all(pool)
    .await?;
    let granted: Vec<(String, String)> =
        sqlx::query_as("SELECT role_id, permission FROM role_permissions ORDER BY permission")
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, is_protected, user_count)| Role {
            permissions: if is_protected {
                catalog.iter().map(|&key| key.to_owned()).collect()
            } else {
                // A key that no longer exists in the code grants nothing and is not shown.
                granted
                    .iter()
                    .filter(|(role_id, key)| *role_id == id && catalog.contains(&key.as_str()))
                    .map(|(_, key)| key.clone())
                    .collect()
            },
            id,
            name,
            is_protected,
            user_count,
        })
        .collect())
}

pub async fn insert(tx: &mut SqliteConnection, id: &str, name: &str, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO roles (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)")
        .bind(id)
        .bind(name)
        .bind(now)
        .bind(now)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn rename(tx: &mut SqliteConnection, id: &str, name: &str, now: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE roles SET name = ?, updated_at = ? WHERE id = ?")
        .bind(name)
        .bind(now)
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn set_permissions(tx: &mut SqliteConnection, id: &str, permissions: &[String]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM role_permissions WHERE role_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for permission in permissions {
        sqlx::query("INSERT OR IGNORE INTO role_permissions (role_id, permission) VALUES (?, ?)")
            .bind(id)
            .bind(permission)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// Fails with a foreign key violation while users have the role.
pub async fn delete(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM roles WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}
