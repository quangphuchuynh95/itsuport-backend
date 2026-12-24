//! SQL of the `jobs` table.

use serde_json::Value;
use sqlx::{FromRow, SqliteConnection, SqlitePool};

use crate::clock::Timestamp;
use crate::db::Db;

/// A job as the CLI lists it.
#[derive(Debug, Clone, FromRow)]
pub struct JobRow {
    pub id: String,
    pub kind: String,
    pub state: String,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub created_at: Timestamp,
}

/// A job claimed by this worker, with `attempts` already counting this run.
#[derive(Debug, Clone)]
pub(super) struct Claimed {
    pub id: String,
    pub kind: String,
    pub payload: Value,
    pub attempts: u32,
    pub max_attempts: u32,
    pub lease_owner: String,
}

#[derive(Debug, Clone)]
pub struct JobStore {
    db: Db,
}

const CLAIM: &str = "
    UPDATE jobs SET state = 'running', attempts = attempts + 1, lease_owner = ?1, lease_expires_at = ?2
    WHERE id = (
        SELECT id FROM (
            SELECT id, available_at AS due FROM jobs WHERE state = 'queued' AND available_at <= ?3
            UNION ALL
            SELECT id, lease_expires_at AS due FROM jobs WHERE state = 'running' AND lease_expires_at <= ?3
        ) ORDER BY due, id LIMIT 1
    )
    RETURNING id, kind, payload, attempts, max_attempts";

impl JobStore {
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    fn writer(&self) -> &SqlitePool {
        self.db.writer()
    }

    /// Claims the oldest job that is due or whose lease has expired. A single statement, so it needs no
    /// explicit transaction.
    pub(super) async fn claim(
        &self,
        lease_owner: String,
        now: Timestamp,
        lease_until: Timestamp,
    ) -> Result<Option<Claimed>, sqlx::Error> {
        let row: Option<(String, String, String, u32, u32)> = sqlx::query_as(CLAIM)
            .bind(&lease_owner)
            .bind(lease_until)
            .bind(now)
            .fetch_optional(self.writer())
            .await?;
        Ok(row.map(|(id, kind, payload, attempts, max_attempts)| Claimed {
            id,
            kind,
            // The column has a json_valid check.
            payload: serde_json::from_str(&payload).unwrap_or(Value::Null),
            attempts,
            max_attempts,
            lease_owner,
        }))
    }

    /// Extends the lease. `false` when it is no longer ours.
    pub(super) async fn renew(&self, job: &Claimed, until: Timestamp) -> Result<bool, sqlx::Error> {
        let result =
            sqlx::query("UPDATE jobs SET lease_expires_at = ? WHERE id = ? AND lease_owner = ? AND state = 'running'")
                .bind(until)
                .bind(&job.id)
                .bind(&job.lease_owner)
                .execute(self.writer())
                .await?;
        Ok(result.rows_affected() == 1)
    }

    pub(super) async fn complete(&self, job: &Claimed, now: Timestamp) -> Result<bool, sqlx::Error> {
        complete(&mut *self.writer().acquire().await?, &job.id, &job.lease_owner, now).await
    }

    pub(super) async fn retry(&self, job: &Claimed, at: Timestamp, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE jobs SET state = 'queued', available_at = ?, last_error = ?, lease_owner = NULL,
                    lease_expires_at = NULL
             WHERE id = ? AND lease_owner = ? AND state = 'running'",
        )
        .bind(at)
        .bind(error)
        .bind(&job.id)
        .bind(&job.lease_owner)
        .execute(self.writer())
        .await?;
        Ok(())
    }

    pub(super) async fn fail(&self, job: &Claimed, now: Timestamp, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE jobs SET state = 'failed', finished_at = ?, last_error = ?, lease_owner = NULL,
                    lease_expires_at = NULL
             WHERE id = ? AND lease_owner = ? AND state = 'running'",
        )
        .bind(now)
        .bind(error)
        .bind(&job.id)
        .bind(&job.lease_owner)
        .execute(self.writer())
        .await?;
        Ok(())
    }

    /// Gives back the jobs that a stopping worker did not finish, without counting the attempt.
    pub(super) async fn release(&self, worker: &str, now: Timestamp) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            "UPDATE jobs SET state = 'queued', attempts = attempts - 1, available_at = ?, lease_owner = NULL,
                    lease_expires_at = NULL
             WHERE state = 'running' AND lease_owner LIKE ? || ':%'",
        )
        .bind(now)
        .bind(worker)
        .execute(self.writer())
        .await?;
        Ok(result.rows_affected())
    }

    pub(super) async fn delete_done_before(&self, before: Timestamp) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("DELETE FROM jobs WHERE state = 'done' AND finished_at < ?")
            .bind(before)
            .execute(self.writer())
            .await?;
        Ok(result.rows_affected())
    }

    /// The newest jobs, optionally of one state.
    ///
    /// # Errors
    /// The query fails.
    pub async fn list(&self, state: Option<&str>, limit: u32) -> Result<Vec<JobRow>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, kind, state, attempts, last_error, created_at FROM jobs
             WHERE ?1 IS NULL OR state = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2",
        )
        .bind(state)
        .bind(limit)
        .fetch_all(self.db.reader())
        .await
    }

    /// Queues a failed job again with fresh attempts. `false` when there is no such failed job.
    ///
    /// # Errors
    /// The update fails, e.g. because a newer job holds its unique key.
    pub async fn requeue(&self, id: &str, now: Timestamp) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            "UPDATE jobs SET state = 'queued', attempts = 0, available_at = ?, finished_at = NULL
             WHERE id = ? AND state = 'failed'",
        )
        .bind(now)
        .bind(id)
        .execute(self.writer())
        .await?;
        Ok(result.rows_affected() == 1)
    }

    /// The number of jobs per state, for the metrics.
    ///
    /// # Errors
    /// The query fails.
    pub async fn counts(&self) -> Result<Vec<(String, i64)>, sqlx::Error> {
        sqlx::query_as("SELECT state, count(*) FROM jobs GROUP BY state")
            .fetch_all(self.db.reader())
            .await
    }
}

pub(super) async fn complete(
    tx: &mut SqliteConnection,
    id: &str,
    lease_owner: &str,
    now: Timestamp,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE jobs SET state = 'done', finished_at = ?, lease_expires_at = NULL
         WHERE id = ? AND lease_owner = ? AND state = 'running'",
    )
    .bind(now)
    .bind(id)
    .bind(lease_owner)
    .execute(tx)
    .await?;
    Ok(result.rows_affected() == 1)
}
