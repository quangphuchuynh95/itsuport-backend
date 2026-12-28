use std::sync::Mutex;

use itsuport_core::clock::SystemClock;
use itsuport_core::config::{AppInfoConfig, AuthConfig, DatabaseConfig, RateLimitConfig};
use itsuport_core::events::Subscriber;
use itsuport_core::jobs::JobQueue;
use itsuport_core::mail::LogMailer;
use itsuport_core::rate_limit::RateLimiter;
use itsuport_identity::IdentityContext;
use sqlx::SqliteConnection;

use super::*;
use crate::dto::{ProjectInput, ProjectUpdate, RepositoryInput, RepositoryUpdate};

#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<String>>);

#[async_trait::async_trait]
impl Subscriber<AccessChanged> for Recorder {
    async fn on_event(&self, _tx: &mut SqliteConnection, event: &AccessChanged) -> Result<(), AppError> {
        let mut seen = self.0.lock().map_err(|_| ErrorCode::InternalError)?;
        seen.extend(event.user_ids.iter().cloned());
        Ok(())
    }
}

struct Setup {
    projects: ProjectServices,
    changed: Arc<Recorder>,
    _folder: tempfile::TempDir,
}

fn user(id: &str, permissions: &[&str]) -> CurrentUser {
    CurrentUser {
        id: id.to_owned(),
        session_id: String::new(),
        permissions: permissions.iter().map(|&key| key.to_owned()).collect(),
        is_admin: false,
    }
}

fn admin() -> CurrentUser {
    CurrentUser {
        is_admin: true,
        ..user("root", &[PROJECT_MANAGE])
    }
}

fn code<T>(result: Result<T, AppError>) -> Option<ErrorCode> {
    result.err().map(|error| error.code())
}

fn input(key: &str) -> ProjectInput {
    ProjectInput {
        key: key.to_owned(),
        name: format!("Project {key}"),
        description: None,
        context: Some("Orders come from the shop.".to_owned()),
    }
}

impl Setup {
    /// Users root, ann and bob.
    async fn new() -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
        itsuport_migration::up(db.writer()).await?;
        sqlx::raw_sql(
            "INSERT INTO users SELECT value, value || '@example.com', value, '00000000-0000-7000-8000-000000000002',
                    'active', '', '' FROM json_each('[\"root\", \"ann\", \"bob\"]');",
        )
        .execute(db.writer())
        .await?;
        let clock = Arc::new(SystemClock);
        let identity = IdentityServices::new(IdentityContext {
            db: db.clone(),
            clock: clock.clone(),
            jobs: JobQueue::new(clock.clone(), 1),
            mailer: Arc::new(LogMailer),
            limiter: Arc::new(RateLimiter::new(RateLimitConfig::default(), clock.clone())),
            app: Arc::new(AppInfoConfig::default()),
            config: AuthConfig::default(),
            catalog: Vec::new(),
            access_changed: Publisher::default(),
        });
        let changed = Arc::new(Recorder::default());
        let publisher = Publisher::new(vec![changed.clone() as Arc<dyn Subscriber<AccessChanged>>]);
        Ok(Self {
            projects: ProjectServices::new(db, clock, identity, publisher),
            changed,
            _folder: folder,
        })
    }

    async fn project(&self, key: &str) -> Result<String, AppError> {
        Ok(self.projects.create(&admin(), input(key)).await?.summary.id)
    }
}

#[tokio::test]
async fn people_see_their_own_projects_and_admins_all() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let projects = &setup.projects;
    let (web, shop) = (setup.project("web").await?, setup.project("shop").await?);
    projects.add_member(&admin(), &web, "ann").await?;
    projects.add_member(&admin(), &web, "ann").await?;
    let ann = user("ann", &[]);
    let names: Vec<String> = projects
        .list(&ann)
        .await?
        .into_iter()
        .map(|project| project.key)
        .collect();
    assert_eq!(names, ["web"]);
    assert_eq!(projects.list(&admin()).await?.len(), 2);
    assert_eq!(code(projects.visible(&ann, &shop).await), Some(ErrorCode::NotFound));
    projects.remove_member(&admin(), &web, "ann").await?;
    assert!(projects.list(&ann).await?.is_empty());
    let again = projects.remove_member(&admin(), &web, "ann").await;
    assert_eq!(code(again), Some(ErrorCode::NotFound));
    let seen = setup.changed.0.lock().map_err(|_| anyhow::anyhow!("lock"))?.clone();
    assert_eq!(seen, ["ann", "ann"], "one event for each real change");
    let unknown = projects.add_member(&admin(), &web, "nobody").await;
    assert_eq!(code(unknown), Some(ErrorCode::InvalidPayload));
    Ok(())
}

#[tokio::test]
async fn managers_change_their_projects_but_not_what_is_for_admins() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let projects = &setup.projects;
    let (web, shop) = (setup.project("web").await?, setup.project("shop").await?);
    projects.add_member(&admin(), &web, "bob").await?;
    let bob = user("bob", &[PROJECT_MANAGE]);
    let context = |text: &str| ProjectUpdate {
        context: Some(text.to_owned()),
        ..ProjectUpdate::default()
    };
    assert_eq!(projects.update(&bob, &web, context(" New ")).await?.context, "New");
    let hide = ProjectUpdate {
        active: Some(false),
        ..ProjectUpdate::default()
    };
    assert_eq!(
        code(projects.update(&bob, &web, hide).await),
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(code(projects.delete(&bob, &web).await), Some(ErrorCode::Forbidden));
    assert_eq!(
        code(projects.create(&bob, input("x")).await),
        Some(ErrorCode::Forbidden)
    );
    let long = context(&"x".repeat(20_001));
    assert_eq!(
        code(projects.update(&bob, &web, long).await),
        Some(ErrorCode::InvalidPayload)
    );
    assert_eq!(
        code(projects.update(&bob, &shop, context("x")).await),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(code(projects.members(&bob, &shop).await), Some(ErrorCode::NotFound));
    let member = user("bob", &[]);
    assert_eq!(code(projects.managed(&member, &web).await), Some(ErrorCode::Forbidden));
    assert_eq!(
        code(projects.create(&admin(), input("web")).await),
        Some(ErrorCode::Conflict)
    );
    projects.delete(&admin(), &shop).await?;
    assert_eq!(projects.overview(&admin()).await?[0].member_count, 1);
    Ok(())
}

#[tokio::test]
async fn repositories_belong_to_one_project() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let projects = &setup.projects;
    let (web, shop) = (setup.project("web").await?, setup.project("shop").await?);
    projects.add_member(&admin(), &shop, "bob").await?;
    let new = |name: &str, url: &str| RepositoryInput {
        name: name.to_owned(),
        url: url.to_owned(),
        description: None,
    };
    let url = "https://example.com/api";
    let api = projects.add_repository(&admin(), &web, new("API", url)).await?;
    let taken = projects.add_repository(&admin(), &web, new("api", url)).await;
    assert_eq!(code(taken), Some(ErrorCode::Conflict));
    let secret = projects
        .add_repository(&admin(), &web, new("B", "https://me:pw@example.com/b"))
        .await;
    assert_eq!(code(secret), Some(ErrorCode::InvalidPayload));
    let bob = user("bob", &[PROJECT_MANAGE]);
    let refused = projects
        .update_repository(&bob, &api.id, RepositoryUpdate::default())
        .await;
    assert_eq!(code(refused), Some(ErrorCode::NotFound));
    assert_eq!(
        code(projects.delete_repository(&bob, &api.id).await),
        Some(ErrorCode::NotFound)
    );
    assert_eq!(projects.get(&web).await?.repositories, std::slice::from_ref(&api));
    projects.delete_repository(&admin(), &api.id).await?;
    assert!(projects.get(&web).await?.repositories.is_empty());
    Ok(())
}
