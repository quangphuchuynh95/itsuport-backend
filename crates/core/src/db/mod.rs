//! The SQLite database: one write connection and a separate read pool (rules/B09).

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::config::DatabaseConfig;

/// A new row id: UUID v7 text, so ids sort by creation (rules/B09 §4).
#[must_use]
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Whether the error is a violated `UNIQUE` constraint.
#[must_use]
pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_unique_violation)
}

/// Whether the error is a violated foreign key: the row is still referenced, or refers to a missing one.
#[must_use]
pub fn is_foreign_key_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_foreign_key_violation)
}

/// Why the database could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("cannot create the database folder: {0}")]
    Folder(#[from] std::io::Error),
    #[error("cannot open the database: {0}")]
    Database(#[from] sqlx::Error),
}

/// Both pools of the application database. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Db {
    writer: SqlitePool,
    reader: SqlitePool,
}

impl Db {
    /// Opens the database file, creating it and its folder when missing.
    ///
    /// # Errors
    /// The folder or the file cannot be created or opened.
    pub async fn open(config: &DatabaseConfig) -> Result<Self, OpenError> {
        if let Some(folder) = config.path.parent().filter(|path| !path.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(folder).await?;
        }
        let options = SqliteConnectOptions::new()
            .filename(&config.path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(config.busy_timeout());
        // The writer goes first: it creates the file and switches it to WAL.
        let writer = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options.clone())
            .await?;
        let reader = SqlitePoolOptions::new()
            .max_connections(config.max_read_connections)
            .connect_with(options.pragma("query_only", "ON"))
            .await?;
        Ok(Self { writer, reader })
    }

    /// The pool for queries that do not write. Writing through it fails.
    #[must_use]
    pub fn reader(&self) -> &SqlitePool {
        &self.reader
    }

    /// The single write connection, for migrations. Everything else uses [`Db::begin_write`].
    #[must_use]
    pub fn writer(&self) -> &SqlitePool {
        &self.writer
    }

    /// Starts a write transaction with `BEGIN IMMEDIATE`. Keep it short and never await the network in it.
    ///
    /// # Errors
    /// The write connection is not available.
    pub async fn begin_write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        let started = std::time::Instant::now();
        let transaction = self.writer.begin_with("BEGIN IMMEDIATE").await;
        metrics::histogram!("database_write_wait_seconds").record(started.elapsed());
        transaction
    }

    /// Closes both pools; the last connection checkpoints the WAL.
    pub async fn close(&self) {
        self.reader.close().await;
        self.writer.close().await;
    }
}

#[cfg(test)]
mod tests;
