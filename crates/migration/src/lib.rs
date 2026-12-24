//! The SQL migrations, embedded in the binary (rules/B09 §3).

use std::collections::BTreeSet;

use sqlx::SqlitePool;
use sqlx::migrate::{MigrateError, Migrator};

/// Every file of `crates/migration/migrations/`.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Applies all pending migrations.
///
/// # Errors
/// A migration fails, or an applied one was changed or removed.
pub async fn up(writer: &SqlitePool) -> Result<(), MigrateError> {
    MIGRATOR.run(writer).await
}

/// Whether `up` has run and every known migration is applied.
///
/// # Errors
/// The database cannot be read.
pub async fn is_current(reader: &SqlitePool) -> Result<bool, sqlx::Error> {
    let tables: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'")
            .fetch_one(reader)
            .await?;
    if tables == 0 {
        return Ok(false);
    }
    let applied: BTreeSet<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
        .fetch_all(reader)
        .await?
        .into_iter()
        .collect();
    Ok(MIGRATOR.iter().all(|migration| applied.contains(&migration.version)))
}

#[cfg(test)]
mod tests;
