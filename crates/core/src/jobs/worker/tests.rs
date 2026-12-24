use std::sync::Mutex;

use async_trait::async_trait;
use rstest::rstest;
use time::macros::datetime;

use super::*;
use crate::clock::FakeClock;
use crate::config::DatabaseConfig;
use crate::jobs::{Job, NoPayload};

/// What the job under test does in each run.
#[derive(Debug, Clone, Copy)]
enum Act {
    Succeed,
    FinishItself,
    Retry,
    Fail,
    Panic,
}

#[derive(Debug, Clone, Default)]
struct Log(Arc<Mutex<Vec<&'static str>>>);

impl Log {
    fn add(&self, entry: &'static str) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(entry);
    }

    fn entries(&self) -> Vec<&'static str> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }
}

#[derive(Debug)]
struct Probe {
    act: Act,
    log: Log,
    db: Db,
    clock: Arc<FakeClock>,
}

#[async_trait]
impl Job for Probe {
    const KIND: &'static str = "probe";
    type Payload = NoPayload;

    async fn run(&self, context: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        self.log.add("run");
        match self.act {
            Act::Succeed => Ok(()),
            Act::FinishItself => {
                let mut tx = self.db.begin_write().await?;
                context.finish(&mut tx, self.clock.now()).await?;
                Ok(tx.commit().await?)
            }
            Act::Retry => Err(JobError::retry("later")),
            Act::Fail => Err(JobError::fail("never")),
            Act::Panic => panic!("on purpose"),
        }
    }

    async fn on_failed(&self, _payload: NoPayload) -> Result<(), AppError> {
        self.log.add("failed");
        Ok(())
    }
}

struct Setup {
    worker: Worker,
    clock: Arc<FakeClock>,
    log: Log,
    db: Db,
    _folder: tempfile::TempDir,
}

impl Setup {
    /// One queued job with two attempts.
    async fn new(act: Act) -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
        itsuport_migration::up(db.writer()).await?;
        let clock = Arc::new(FakeClock::new(Timestamp::new(datetime!(2026-12-24 04:00 UTC))));
        let queue = JobQueue::new(clock.clone(), 2);
        let log = Log::default();
        let mut registry = JobRegistry::default();
        registry.register(Probe {
            act,
            log: log.clone(),
            db: db.clone(),
            clock: clock.clone(),
        });
        let mut tx = db.begin_write().await?;
        assert!(
            queue
                .enqueue::<Probe>(&mut tx, &NoPayload {}, EnqueueOptions::unique("one"))
                .await?
        );
        assert!(
            !queue
                .enqueue::<Probe>(&mut tx, &NoPayload {}, EnqueueOptions::unique("one"))
                .await?
        );
        tx.commit().await?;
        let worker = Worker::new(db.clone(), queue, registry, clock.clone(), JobsConfig::default());
        Ok(Self {
            worker,
            clock,
            log,
            db,
            _folder: folder,
        })
    }

    async fn state(&self) -> anyhow::Result<String> {
        Ok(sqlx::query_scalar("SELECT state FROM jobs")
            .fetch_one(self.db.reader())
            .await?)
    }
}

#[rstest]
#[case::success(Act::Succeed, "done", &["run"])]
#[case::finished_with_its_result(Act::FinishItself, "done", &["run"])]
#[case::retry(Act::Retry, "queued", &["run"])]
#[case::permanent(Act::Fail, "failed", &["run", "failed"])]
#[case::panic(Act::Panic, "queued", &["run"])]
#[tokio::test]
async fn one_run_records_its_outcome(
    #[case] act: Act,
    #[case] state: &str,
    #[case] log: &[&str],
) -> anyhow::Result<()> {
    let setup = Setup::new(act).await?;
    assert!(setup.worker.run_once().await?);
    assert_eq!(setup.state().await?, state);
    assert_eq!(setup.log.entries(), log);
    assert!(!setup.worker.run_once().await?, "nothing is due right away");
    Ok(())
}

#[tokio::test]
async fn attempts_run_out_and_the_cli_can_queue_again() -> anyhow::Result<()> {
    let setup = Setup::new(Act::Retry).await?;
    setup.worker.run_once().await?;
    setup.clock.advance(Span::minutes(1));
    setup.worker.run_once().await?;
    assert_eq!(setup.state().await?, "failed");
    assert_eq!(setup.log.entries(), ["run", "run", "failed"]);
    let failed = setup.worker.store.list(Some("failed"), 10).await?;
    assert_eq!(failed[0].last_error.as_deref(), Some("later"));
    assert!(setup.worker.store.requeue(&failed[0].id, setup.clock.now()).await?);
    assert!(setup.worker.run_once().await?);
    Ok(())
}

#[tokio::test]
async fn an_expired_lease_is_claimed_again_and_the_old_run_cannot_finish() -> anyhow::Result<()> {
    let setup = Setup::new(Act::Succeed).await?;
    let (now, end) = (setup.clock.now(), setup.worker.lease_end());
    let store = &setup.worker.store;
    let crashed = store.claim("a:1".to_owned(), now, end).await?;
    let crashed = crashed.ok_or_else(|| anyhow::anyhow!("nothing claimed"))?;
    assert!(
        store.claim("b:1".to_owned(), now, end).await?.is_none(),
        "the lease holds"
    );
    setup.clock.advance(Span::minutes(2));
    assert!(setup.worker.run_once().await?);
    assert_eq!(setup.state().await?, "done");
    assert!(!store.renew(&crashed, end).await?);
    assert!(!store.complete(&crashed, now).await?);
    Ok(())
}

#[tokio::test]
async fn a_crash_on_the_last_attempt_fails_the_job_without_running_it() -> anyhow::Result<()> {
    let setup = Setup::new(Act::Succeed).await?;
    for _ in 0..2 {
        let (now, end) = (setup.clock.now(), setup.worker.lease_end());
        assert!(setup.worker.store.claim("a:1".to_owned(), now, end).await?.is_some());
        setup.clock.advance(Span::minutes(2));
    }
    assert!(setup.worker.run_once().await?);
    assert_eq!(setup.state().await?, "failed");
    assert_eq!(setup.log.entries(), ["failed"]);
    Ok(())
}

#[tokio::test]
async fn a_stopping_worker_gives_its_jobs_back() -> anyhow::Result<()> {
    let setup = Setup::new(Act::Succeed).await?;
    let owner = format!("{}:x", setup.worker.id);
    setup
        .worker
        .store
        .claim(owner, setup.clock.now(), setup.worker.lease_end())
        .await?;
    assert_eq!(
        setup.worker.store.release(&setup.worker.id, setup.clock.now()).await?,
        1
    );
    assert_eq!(setup.state().await?, "queued");
    assert!(setup.worker.run_once().await?);
    Ok(())
}
