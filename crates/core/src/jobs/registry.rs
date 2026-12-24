//! The job registry: kind → runner, and the periodic jobs.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;

use super::{Job, JobContext, JobError, NoPayload};
use crate::error::AppError;

/// A job with its payload type erased, so the worker can run it from the stored JSON.
#[async_trait]
pub(super) trait Runner: Send + Sync + Debug {
    async fn run(&self, context: &JobContext, payload: Value) -> Result<(), JobError>;
    async fn on_failed(&self, payload: Value) -> Result<(), AppError>;
}

#[derive(Debug)]
struct Typed<J>(J);

#[async_trait]
impl<J: Job> Runner for Typed<J> {
    async fn run(&self, context: &JobContext, payload: Value) -> Result<(), JobError> {
        let payload = serde_json::from_value::<J::Payload>(payload)
            .map_err(|error| JobError::fail(format!("invalid payload: {error}")))?;
        self.0.run(context, payload).await
    }

    async fn on_failed(&self, payload: Value) -> Result<(), AppError> {
        match serde_json::from_value::<J::Payload>(payload) {
            Ok(payload) => self.0.on_failed(payload).await,
            // An unreadable payload names no subject to clean up.
            Err(_) => Ok(()),
        }
    }
}

/// Every job the worker can run, filled at startup by each module's `register_jobs`.
#[derive(Debug, Default)]
pub struct JobRegistry {
    runners: BTreeMap<&'static str, Arc<dyn Runner>>,
    pub(super) schedule: Vec<(&'static str, Duration)>,
}

impl JobRegistry {
    pub fn register<J: Job>(&mut self, job: J) {
        self.runners.insert(J::KIND, Arc::new(Typed(job)));
    }

    /// Registers a job that also runs at startup and then every `interval`.
    pub fn register_periodic<J: Job<Payload = NoPayload>>(&mut self, job: J, interval: Duration) {
        self.register(job);
        self.schedule.push((J::KIND, interval));
    }

    pub(super) fn runner(&self, kind: &str) -> Option<Arc<dyn Runner>> {
        self.runners.get(kind).cloned()
    }
}
