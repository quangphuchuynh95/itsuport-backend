//! The embedded worker: claims jobs, runs them and records the outcome (rules/B03 §3).

use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use time::Duration as Span;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tracing::Instrument;

use super::registry::Runner;
use super::store::Claimed;
use super::{EnqueueOptions, JobContext, JobError, JobQueue, JobRegistry, JobStore, backoff};
use crate::clock::{Clock, Timestamp};
use crate::config::JobsConfig;
use crate::db::{Db, new_id};
use crate::error::AppError;

/// How long finished jobs stay visible.
const KEEP_DONE: Span = Span::days(7);
const HOUSEKEEPING: Duration = Duration::from_hours(1);

#[derive(Debug)]
pub struct Worker {
    id: String,
    db: Db,
    store: JobStore,
    queue: JobQueue,
    registry: JobRegistry,
    clock: Arc<dyn Clock>,
    config: JobsConfig,
}

impl Worker {
    #[must_use]
    pub fn new(db: Db, queue: JobQueue, registry: JobRegistry, clock: Arc<dyn Clock>, config: JobsConfig) -> Self {
        Self {
            id: new_id(),
            store: JobStore::new(db.clone()),
            db,
            queue,
            registry,
            clock,
            config,
        }
    }

    /// Runs until `shutdown` completes, then gives running jobs `grace` to finish. What is still running then
    /// goes back to the queue.
    pub async fn run(self: Arc<Self>, shutdown: impl Future<Output = ()>, grace: Duration) {
        let (stop, stopped) = watch::channel(false);
        let mut claimers = JoinSet::new();
        for _ in 0..self.config.concurrency.max(1) {
            claimers.spawn(Arc::clone(&self).claim_loop(stopped.clone()));
        }
        let mut timers = JoinSet::new();
        for &(kind, interval) in &self.registry.schedule {
            timers.spawn(Arc::clone(&self).schedule_loop(kind, interval));
        }
        timers.spawn(Arc::clone(&self).housekeeping_loop());
        tracing::info!(concurrency = self.config.concurrency, "worker started");
        shutdown.await;
        timers.abort_all();
        // The loops hold receivers until they return.
        let _ = stop.send(true);
        let all_done = async { while claimers.join_next().await.is_some() {} };
        if tokio::time::timeout(grace, all_done).await.is_err() {
            claimers.shutdown().await;
            match self.store.release(&self.id, self.clock.now()).await {
                Ok(released) => tracing::warn!(released, "jobs still running at exit went back to the queue"),
                Err(error) => tracing::error!(%error, "cannot release jobs; their leases will expire"),
            }
        }
        tracing::info!("worker stopped");
    }

    async fn claim_loop(self: Arc<Self>, mut stopped: watch::Receiver<bool>) {
        while !*stopped.borrow() {
            let ran = self.run_once().await.unwrap_or_else(|error| {
                tracing::error!(%error, "cannot claim or record a job");
                false
            });
            if !ran {
                tokio::select! {
                    () = tokio::time::sleep(self.config.poll_interval()) => {}
                    () = self.queue.wake.notified() => {}
                    _ = stopped.changed() => {}
                }
            }
        }
    }

    async fn schedule_loop(self: Arc<Self>, kind: &'static str, interval: Duration) {
        let mut ticks = tokio::time::interval(interval);
        loop {
            ticks.tick().await;
            if let Err(error) = self.enqueue_periodic(kind).await {
                tracing::error!(%error, kind, "cannot enqueue a periodic job");
            }
        }
    }

    async fn enqueue_periodic(&self, kind: &'static str) -> Result<(), AppError> {
        let mut tx = self.db.begin_write().await?;
        self.queue
            .enqueue_kind(&mut tx, kind, &serde_json::json!({}), EnqueueOptions::unique(kind))
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Enqueues every periodic job now.
    ///
    /// # Errors
    /// The database fails.
    pub async fn enqueue_schedule(&self) -> Result<(), AppError> {
        for &(kind, _) in &self.registry.schedule {
            self.enqueue_periodic(kind).await?;
        }
        Ok(())
    }

    async fn housekeeping_loop(self: Arc<Self>) {
        let mut ticks = tokio::time::interval(HOUSEKEEPING);
        loop {
            ticks.tick().await;
            if let Err(error) = self.store.delete_done_before(self.clock.now().minus(KEEP_DONE)).await {
                tracing::error!(%error, "cannot delete finished jobs");
            }
        }
    }

    fn lease_end(&self) -> Timestamp {
        self.clock.now().plus(Span::seconds(self.config.lease_secs.into()))
    }

    /// Claims and runs one job. Answers whether there was one.
    ///
    /// # Errors
    /// The database fails.
    pub async fn run_once(&self) -> Result<bool, AppError> {
        let owner = format!("{}:{}", self.id, new_id());
        let Some(job) = self.store.claim(owner, self.clock.now(), self.lease_end()).await? else {
            return Ok(false);
        };
        let span = tracing::info_span!("job", job_id = %job.id, kind = %job.kind, attempt = job.attempts);
        self.execute(job).instrument(span).await?;
        Ok(true)
    }

    async fn execute(&self, job: Claimed) -> Result<(), AppError> {
        let Some(runner) = self.registry.runner(&job.kind) else {
            tracing::error!("unknown job kind");
            return Ok(self.store.fail(&job, self.clock.now(), "unknown job kind").await?);
        };
        let started = Instant::now();
        let outcome = if job.attempts > job.max_attempts {
            // The last allowed run crashed and its lease expired.
            Err(JobError::fail("the worker stopped during the last attempt"))
        } else {
            self.run_leased(&runner, &job).await
        };
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let result = match outcome {
            Ok(()) => {
                // `false` means the job already finished itself together with its result.
                self.store.complete(&job, self.clock.now()).await?;
                tracing::info!(duration_ms, "job done");
                "done"
            }
            Err(JobError::LeaseLost) => {
                tracing::warn!(duration_ms, "another worker took the job over");
                "lease_lost"
            }
            Err(JobError::Retry(reason)) if job.attempts < job.max_attempts => {
                let percent = backoff::MAX_JITTER_PERCENT;
                let delay = backoff::delay(
                    self.config.backoff_base_secs,
                    self.config.backoff_max_secs,
                    job.attempts,
                    rand::random_range(-percent..=percent),
                );
                tracing::warn!(duration_ms, error = %reason, retry_ms = delay.whole_milliseconds(), "job will retry");
                self.store.retry(&job, self.clock.now().plus(delay), &reason).await?;
                "retry"
            }
            Err(JobError::Retry(reason) | JobError::Fail(reason)) => {
                tracing::error!(duration_ms, error = %reason, "job failed");
                runner.on_failed(job.payload.clone()).await?;
                self.store.fail(&job, self.clock.now(), &reason).await?;
                "failed"
            }
        };
        metrics::counter!("jobs_total", "kind" => job.kind, "result" => result).increment(1);
        Ok(())
    }

    /// Runs the job on its own task while renewing its lease. A panic becomes a retry; a lost lease or a
    /// dropped worker cancels the run.
    async fn run_leased(&self, runner: &Arc<dyn Runner>, job: &Claimed) -> Result<(), JobError> {
        let context = JobContext {
            id: job.id.clone(),
            lease_owner: job.lease_owner.clone(),
        };
        let (runner, payload) = (Arc::clone(runner), job.payload.clone());
        let mut run = JoinSet::new();
        run.spawn(async move { runner.run(&context, payload).await }.in_current_span());
        let third = Duration::from_secs(self.config.lease_secs.into()) / 3;
        loop {
            tokio::select! {
                finished = run.join_next() => return match finished {
                    Some(Ok(outcome)) => outcome,
                    Some(Err(error)) if error.is_panic() => Err(JobError::retry("the job panicked")),
                    _ => Err(JobError::retry("the job was cancelled")),
                },
                () = tokio::time::sleep(third) => {
                    // Leaving the loop drops `run`, which aborts the task. It may also have just finished.
                    if !self.store.renew(job, self.lease_end()).await? && run.try_join_next().is_none() {
                        return Err(JobError::LeaseLost);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
