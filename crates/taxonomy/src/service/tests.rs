use itsuport_core::clock::SystemClock;
use itsuport_core::config::{AppInfoConfig, AuthConfig, DatabaseConfig, RateLimitConfig};
use itsuport_core::events::Publisher;
use itsuport_core::jobs::JobQueue;
use itsuport_core::mail::LogMailer;
use itsuport_core::rate_limit::RateLimiter;
use itsuport_identity::{IdentityContext, IdentityServices};
use itsuport_projects::PROJECT_MANAGE;

use super::*;

async fn setup() -> anyhow::Result<(TaxonomyServices, CurrentUser, tempfile::TempDir)> {
    let folder = tempfile::tempdir()?;
    let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
    itsuport_migration::up(db.writer()).await?;
    sqlx::raw_sql(
        "INSERT INTO projects VALUES ('p1', 'web', 'Web', '', '', 0, 1, '', ''),
                                     ('p2', 'app', 'App', '', '', 1, 1, '', '');",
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
    let projects = ProjectServices::new(db.clone(), clock.clone(), identity, Publisher::default());
    let caller = CurrentUser {
        id: "admin".to_owned(),
        session_id: String::new(),
        permissions: [PROJECT_MANAGE.to_owned()].into(),
        is_admin: true,
    };
    Ok((TaxonomyServices::new(db, clock, projects), caller, folder))
}

fn named(name: &str) -> TaxonomyInput {
    TaxonomyInput {
        project_id: None,
        name: name.to_owned(),
        description: String::new(),
        sort_order: None,
        is_default: None,
        rank: None,
        is_urgent: None,
    }
}

fn code<T>(result: Result<T, AppError>) -> Option<ErrorCode> {
    result.err().map(|error| error.code())
}

#[tokio::test]
async fn the_default_moves_but_cannot_be_given_up() -> anyhow::Result<()> {
    let (taxonomy, caller, _folder) = setup().await?;
    let kind = TaxonomyKind::Priorities;
    let seeded = taxonomy.list(kind, None, true).await?.remove(0);
    let off = || TaxonomyUpdate {
        active: Some(false),
        ..TaxonomyUpdate::default()
    };
    assert_eq!(
        code(taxonomy.update(&caller, kind, &seeded.id, off()).await),
        Some(ErrorCode::Conflict)
    );
    assert_eq!(
        code(taxonomy.delete(&caller, kind, &seeded.id).await),
        Some(ErrorCode::Conflict)
    );

    let input = TaxonomyInput {
        is_default: Some(true),
        rank: Some(5),
        ..named("High")
    };
    let high = taxonomy.create(&caller, kind, input).await?;
    let mut tx = taxonomy.db.begin_write().await?;
    assert_eq!(taxonomy.default_entry(&mut tx, kind).await?, high);
    tx.rollback().await?;
    taxonomy.update(&caller, kind, &seeded.id, off()).await?;
    assert_eq!(taxonomy.list(kind, None, true).await?, [high]);
    assert_eq!(taxonomy.list(kind, None, false).await?.len(), 2);
    taxonomy.delete(&caller, kind, &seeded.id).await?;
    Ok(())
}

fn area(project_id: &str, name: &str) -> TaxonomyInput {
    TaxonomyInput {
        project_id: Some(project_id.to_owned()),
        ..named(name)
    }
}

#[tokio::test]
async fn areas_belong_to_a_project_and_have_no_default() -> anyhow::Result<()> {
    let (taxonomy, caller, _folder) = setup().await?;
    let kind = TaxonomyKind::Areas;
    let web = taxonomy.create(&caller, kind, area("p1", " Web ")).await?;
    assert_eq!((web.name.as_str(), web.sort_order), ("Web", 0));
    let admin = taxonomy.create(&caller, kind, area("p1", "Admin")).await?;
    assert_eq!(admin.sort_order, 1);
    let taken = taxonomy.create(&caller, kind, area("p1", "web")).await;
    assert_eq!(code(taken), Some(ErrorCode::Conflict));
    let other = taxonomy.create(&caller, kind, area("p2", "web")).await?;
    assert_eq!(other.sort_order, 0, "names and order are per project");
    assert_eq!(taxonomy.list(kind, Some("p1"), true).await?.len(), 2);

    let default_area = TaxonomyInput {
        is_default: Some(true),
        ..area("p1", "App")
    };
    for (kind, bad) in [
        (kind, default_area),
        (kind, named("No project")),
        (TaxonomyKind::Categories, area("p1", "Shared")),
    ] {
        let refused = taxonomy.create(&caller, kind, bad).await;
        assert_eq!(code(refused), Some(ErrorCode::InvalidPayload));
    }
    let mut tx = taxonomy.db.begin_write().await?;
    assert!(taxonomy.find_active(&mut tx, kind, "p1", &web.id).await?.is_some());
    assert!(taxonomy.find_active(&mut tx, kind, "p2", &web.id).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn only_managers_of_the_project_touch_its_areas() -> anyhow::Result<()> {
    let (taxonomy, admin, _folder) = setup().await?;
    let kind = TaxonomyKind::Areas;
    let web = taxonomy.create(&admin, kind, area("p1", "Web")).await?;
    let stranger = CurrentUser {
        id: "stranger".to_owned(),
        is_admin: false,
        permissions: ["project.manage".to_owned()].into(),
        ..admin
    };
    let results = [
        code(taxonomy.create(&stranger, kind, area("p1", "New")).await),
        code(
            taxonomy
                .update(&stranger, kind, &web.id, TaxonomyUpdate::default())
                .await,
        ),
        code(taxonomy.delete(&stranger, kind, &web.id).await),
        code(taxonomy.choices(&stranger, kind, Some("p1")).await),
        code(taxonomy.managed_list(&stranger, kind, Some("p1")).await),
    ];
    assert_eq!(results, [Some(ErrorCode::NotFound); 5]);
    Ok(())
}
