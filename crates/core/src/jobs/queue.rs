//! Enqueueing jobs inside the caller's transaction (rules/B03 §2).

use std::sync::Arc;

use serde_json::Value;
use sqlx::SqliteConnection;
use time::Duration;
use tokio::sync::Notify;

use super::Job;
use crate::clock::Clock;
use crate::db::new_id;
use crate::error::AppError;

/// How to enqueue one job. Every field falls back to a default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnqueueOptions {
    /// Not run before this much time has passed.
    pub delay: Duration,
    /// Default: `jobs.max_attempts`.
    pub max_attempts: Option<u32>,
    /// While a job with this key is queued or running, another one is not added.
    pub unique_key: Option<String>,
}

impl EnqueueOptions {
    #[must_use]
    pub fn unique(key: impl Into<String>) -> Self {
        Self {
            unique_key: Some(key.into()),
            ..Self::default()
        }
    }
}

/// Writes to the `jobs` table and wakes the worker.
#[derive(Debug, Clone)]
pub struct JobQueue {
    clock: Arc<dyn Clock>,
    max_attempts: u32,
    pub(super) wake: Arc<Notify>,
}

impl JobQueue {
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, max_attempts: u32) -> Self {
        Self {
            clock,
            max_attempts: max_attempts.max(1),
            wake: Arc::new(Notify::new()),
        }
    }

    /// Enqueues `J` in the caller's transaction. Answers `false` when its unique key is already queued.
    ///
    /// # Errors
    /// The payload does not serialize, or the insert fails.
    pub async fn enqueue<J: Job>(
        &self,
        tx: &mut SqliteConnection,
        payload: &J::Payload,
        options: EnqueueOptions,
    ) -> Result<bool, AppError> {
        let payload = serde_json::to_value(payload).map_err(AppError::internal)?;
        self.enqueue_kind(tx, J::KIND, &payload, options).await
    }

    pub(super) async fn enqueue_kind(
        &self,
        tx: &mut SqliteConnection,
        kind: &str,
        payload: &Value,
        options: EnqueueOptions,
    ) -> Result<bool, AppError> {
        let now = self.clock.now();
        let result = sqlx::query(
            "INSERT INTO jobs (id, kind, payload, unique_key, max_attempts, available_at, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (unique_key) WHERE state IN ('queued', 'running') DO NOTHING",
        )
        .bind(new_id())
        .bind(kind)
        .bind(payload.to_string())
        .bind(options.unique_key)
        .bind(options.max_attempts.unwrap_or(self.max_attempts))
        .bind(now.plus(options.delay))
        .bind(now)
        .execute(tx)
        .await?;
        // The caller has not committed yet, but a claim waits for the write connection the caller holds.
        self.wake.notify_one();
        Ok(result.rows_affected() == 1)
    }
}
