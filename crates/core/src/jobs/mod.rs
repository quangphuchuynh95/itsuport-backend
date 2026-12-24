//! Background jobs on SQLite: the queue, the registry and the embedded worker (rules/B03).

mod backoff;
mod queue;
mod registry;
mod store;
mod worker;

use std::fmt::{Debug, Display};

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::clock::Timestamp;
use crate::error::AppError;

pub use queue::{EnqueueOptions, JobQueue};
pub use registry::JobRegistry;
pub use store::{JobRow, JobStore};
pub use worker::Worker;

/// Why a run did not succeed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JobError {
    /// A temporary failure; the job runs again later.
    #[error("{0}")]
    Retry(String),
    /// Running again cannot help.
    #[error("{0}")]
    Fail(String),
    /// Another worker took the job over; this run must not change anything.
    #[error("the lease was lost")]
    LeaseLost,
}

impl JobError {
    pub fn retry(reason: impl Display) -> Self {
        Self::Retry(reason.to_string())
    }

    pub fn fail(reason: impl Display) -> Self {
        Self::Fail(reason.to_string())
    }
}

/// An app error inside a job counts as temporary. A job that knows better maps it to `Fail`.
impl From<AppError> for JobError {
    fn from(error: AppError) -> Self {
        Self::retry(error)
    }
}

impl From<sqlx::Error> for JobError {
    fn from(error: sqlx::Error) -> Self {
        Self::retry(error)
    }
}

/// The run of one claimed job.
#[derive(Debug, Clone)]
pub struct JobContext {
    pub id: String,
    lease_owner: String,
}

impl JobContext {
    /// Marks the job done in the transaction that stores its result, so both happen or neither does.
    ///
    /// # Errors
    /// `LeaseLost` when another run owns the job now; roll the transaction back.
    pub async fn finish(&self, tx: &mut SqliteConnection, now: Timestamp) -> Result<(), JobError> {
        if store::complete(tx, &self.id, &self.lease_owner, now).await? {
            Ok(())
        } else {
            Err(JobError::LeaseLost)
        }
    }
}

/// A unit of background work. It can run twice, so it must be idempotent.
#[async_trait]
pub trait Job: Send + Sync + Debug + 'static {
    /// Snake case, as in the product plan; stored in `jobs.kind`.
    const KIND: &'static str;
    /// Stored as JSON. It carries ids, not content or secrets.
    type Payload: Serialize + DeserializeOwned + Send + Sync + 'static;

    async fn run(&self, context: &JobContext, payload: Self::Payload) -> Result<(), JobError>;

    /// Called before the job is marked `failed` for good, to put its subject into a final state.
    async fn on_failed(&self, _payload: Self::Payload) -> Result<(), AppError> {
        Ok(())
    }
}

/// The payload of a job that needs none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoPayload {}
