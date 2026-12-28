use std::collections::BTreeSet;
use std::sync::Mutex;

use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::SystemClock;
use itsuport_core::config::{AppInfoConfig, AuthConfig, DatabaseConfig, RateLimitConfig};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::events::Subscriber;
use itsuport_core::jobs::JobQueue;
use itsuport_core::mail::LogMailer;
use itsuport_core::rate_limit::RateLimiter;
use itsuport_identity::IdentityContext;
use itsuport_projects::ProjectServices;
use rstest::rstest;
use sqlx::SqliteConnection;

use super::merge::merge;
use super::transition::transition;
use super::*;
use crate::dto::{
    ActorKind, BoardQuery, ResolutionOutcome, SortOrder, StatusChange, TicketContent, TicketQuery, TicketSort,
    TicketStatus, TicketUpdate,
};

mod archive;

#[rstest]
#[case(TicketStatus::Collecting, TicketStatus::Open, &[ActorKind::Reporter, ActorKind::Ai, ActorKind::System])]
#[case(TicketStatus::Collecting, TicketStatus::Resolved, &[ActorKind::Reporter])]
#[case(TicketStatus::Collecting, TicketStatus::InProgress, &[])]
#[case(TicketStatus::Open, TicketStatus::InProgress, &[ActorKind::Handler])]
#[case(TicketStatus::Open, TicketStatus::Resolved, &[ActorKind::Handler, ActorKind::Reporter])]
#[case(TicketStatus::Open, TicketStatus::Closed, &[])]
#[case(TicketStatus::InProgress, TicketStatus::Resolved, &[ActorKind::Handler, ActorKind::Reporter])]
#[case(TicketStatus::InProgress, TicketStatus::Open, &[ActorKind::Handler])]
#[case(TicketStatus::Resolved, TicketStatus::Open, &[ActorKind::Handler, ActorKind::Reporter])]
#[case(TicketStatus::Resolved, TicketStatus::Closed, &[ActorKind::Handler])]
#[case(TicketStatus::Closed, TicketStatus::Open, &[ActorKind::Handler])]
#[case(TicketStatus::Open, TicketStatus::Open, &[])]
#[case(TicketStatus::Open, TicketStatus::Collecting, &[])]
fn only_the_listed_actors_may_move(
    #[case] from: TicketStatus,
    #[case] to: TicketStatus,
    #[case] allowed: &[ActorKind],
) {
    for actor in [
        ActorKind::Handler,
        ActorKind::Reporter,
        ActorKind::Ai,
        ActorKind::System,
    ] {
        let moved = transition(from, to, actor, ResolutionOutcome::Unknown).is_some();
        assert_eq!(moved, allowed.contains(&actor), "{from:?} -> {to:?} by {actor:?}");
    }
}

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

#[test]
fn the_ai_leaves_locked_fields_alone_but_may_append() {
    let mut content = TicketContent {
        title: "Handler title".to_owned(),
        description: "Handler text".to_owned(),
        impact: "old".to_owned(),
        attempted_solutions: list(&["restart"]),
        missing_information: list(&["version"]),
        ..TicketContent::default()
    };
    let proposal = TicketProposal {
        content: TicketContent {
            title: "AI title".to_owned(),
            description: "AI text".to_owned(),
            impact: "new".to_owned(),
            area_id: Some("a".to_owned()),
            attempted_solutions: list(&["restart", "reinstall"]),
            ..TicketContent::default()
        },
        new_facts: Some("It also fails on Monday.".to_owned()),
    };
    let locked = list(&["title", "description", "attempted_solutions"]);
    merge(&mut content, proposal.clone(), &locked, false);
    let once = content.clone();
    merge(&mut content, proposal, &locked, false);
    assert_eq!(content, once, "facts are not added twice");
    assert_eq!(content.title, "Handler title");
    assert!(
        content
            .description
            .starts_with("Handler text\n\n[Added from the chat]\nIt also fails")
    );
    assert_eq!(content.impact, "new");
    assert_eq!(content.area_id, None, "no classification after submission");
    assert_eq!(content.attempted_solutions, list(&["restart", "reinstall"]));
    assert_eq!(content.missing_information, list(&[]));
}

#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<TicketChanged>>);

#[async_trait::async_trait]
impl Subscriber<TicketChanged> for Recorder {
    async fn on_event(&self, _tx: &mut SqliteConnection, event: &TicketChanged) -> Result<(), AppError> {
        self.0.lock().map_err(|_| ErrorCode::InternalError)?.push(event.clone());
        Ok(())
    }
}

struct Setup {
    tickets: TicketServices,
    events: Arc<Recorder>,
    _folder: tempfile::TempDir,
}

const GENERAL: &str = "00000000-0000-7000-8000-000000000101";

impl Setup {
    /// Users ann and bob, and conversations c1 to c5 of ann.
    async fn new() -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let db = Db::open(&DatabaseConfig::at(folder.path().join("app.db"))).await?;
        itsuport_migration::up(db.writer()).await?;
        sqlx::raw_sql(
            "INSERT INTO users SELECT value, value || '@example.com', value, '00000000-0000-7000-8000-000000000002',
                    'active', '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z'
                     FROM json_each('[\"ann\", \"bob\"]');
             INSERT INTO projects VALUES ('p1', 'web', 'Web', '', '', 0, 1, '', ''),
                 ('p2', 'app', 'App', '', '', 1, 1, '', '');
             INSERT INTO project_members SELECT 'p1', id, '' FROM users;
             INSERT INTO conversations (id, owner_id, project_id, idempotency_key, created_at, last_message_at)
             SELECT value, 'ann', 'p1', value, '', '' FROM json_each('[\"c1\", \"c2\", \"c3\", \"c4\", \"c5\"]');
             INSERT INTO priorities VALUES
                 ('high', 'High', '', 1, 1, 0, 9, 1, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z');
             INSERT INTO areas VALUES
                 ('web', 'p1', 'Web', '', 0, 1, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z'),
                 ('old', 'p1', 'Old', '', 1, 0, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z'),
                 ('other', 'p2', 'Other', '', 0, 1, '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z');",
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
        let events = Arc::new(Recorder::default());
        let projects = ProjectServices::new(db.clone(), clock.clone(), identity.clone(), Publisher::default());
        let taxonomy = TaxonomyServices::new(db.clone(), clock.clone(), projects.clone());
        let publisher = Publisher::new(vec![events.clone() as Arc<dyn Subscriber<TicketChanged>>]);
        Ok(Self {
            tickets: TicketServices::new(db, clock, identity, projects, taxonomy, publisher, "IT".to_owned()),
            events,
            _folder: folder,
        })
    }

    async fn create(&self, conversation_id: &str, title: &str, area: Option<&str>) -> anyhow::Result<String> {
        let mut tx = self.tickets.db.begin_write().await?;
        let new = NewTicket {
            conversation_id,
            project_id: "p1",
            reporter_id: "ann",
            area_id: area.map(str::to_owned),
            title: title.to_owned(),
            description: format!("{title} described"),
        };
        let event = self.tickets.create(&mut tx, new).await?;
        tx.commit().await?;
        Ok(event.ticket_id)
    }

    async fn submit(&self, conversation_id: &str) -> anyhow::Result<()> {
        let mut tx = self.tickets.db.begin_write().await?;
        self.tickets
            .submit_collecting(&mut tx, conversation_id, ActorKind::System)
            .await?;
        Ok(tx.commit().await?)
    }

    async fn move_to(&self, id: &str, to: TicketStatus, revision: i64) -> Result<i64, ErrorCode> {
        let change = StatusChange { to, revision };
        let ticket = self.tickets.change_status(&handler(), id, change).await;
        ticket
            .map(|ticket| ticket.header.revision)
            .map_err(|error| error.code())
    }
}

fn user(id: &str, permissions: &[&str]) -> CurrentUser {
    CurrentUser {
        id: id.to_owned(),
        session_id: String::new(),
        permissions: permissions.iter().map(|&key| key.to_owned()).collect::<BTreeSet<_>>(),
        is_admin: false,
    }
}

fn handler() -> CurrentUser {
    user("bob", &["ticket.view_all"])
}

#[tokio::test]
async fn submitting_fills_the_defaults_and_numbers_go_up() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let first = setup.create("c1", "VPN", Some("web")).await?;
    setup.create("c2", "Mail", None).await?;
    setup.submit("c1").await?;
    setup.submit("c1").await?;
    let ticket = setup.tickets.get(&handler(), &first).await?;
    assert_eq!(ticket.header.reference, "IT-1001");
    assert_eq!((ticket.header.status, ticket.header.revision), (TicketStatus::Open, 2));
    assert_eq!(ticket.header.resolution_outcome, ResolutionOutcome::RequiresTeam);
    assert_eq!(ticket.content.category_id.as_deref(), Some(GENERAL));
    assert_eq!(ticket.header.priority_name.as_deref(), Some("Normal"));
    assert_eq!(ticket.locked_fields, ["area_id"]);
    let references: Vec<_> = setup
        .events
        .0
        .lock()
        .map_err(|_| anyhow::anyhow!("lock"))?
        .iter()
        .map(|event| (event.reference.clone(), event.created))
        .collect();
    assert_eq!(references.len(), 3);
    assert_eq!(references[1], ("IT-1002".to_owned(), true));
    Ok(())
}

#[tokio::test]
async fn handler_edits_lock_fields_and_stale_revisions_change_nothing() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let id = setup.create("c1", "VPN", None).await?;
    let edit = |json: serde_json::Value| serde_json::from_value::<TicketUpdate>(json);
    let change = edit(serde_json::json!({ "revision": 1, "title": "VPN drops", "area_id": "web", "impact": "" }))?;
    let ticket = setup.tickets.edit(&handler(), &id, change).await?;
    assert_eq!(
        ticket.locked_fields,
        ["area_id", "title"],
        "unchanged fields are not locked"
    );
    for (json, code) in [
        (
            serde_json::json!({ "revision": 1, "title": "Late" }),
            ErrorCode::Conflict,
        ),
        (
            serde_json::json!({ "revision": 2, "area_id": "old" }),
            ErrorCode::InvalidPayload,
        ),
        (
            serde_json::json!({ "revision": 2, "area_id": "other" }),
            ErrorCode::InvalidPayload,
        ),
        (
            serde_json::json!({ "revision": 2, "title": " " }),
            ErrorCode::InvalidPayload,
        ),
    ] {
        let refused = setup.tickets.edit(&handler(), &id, edit(json)?).await.map(|_| ());
        assert_eq!(refused.map_err(|error| error.code()), Err(code));
    }
    let cleared = edit(serde_json::json!({ "revision": 2, "area_id": null }))?;
    let ticket = setup.tickets.edit(&handler(), &id, cleared).await?;
    assert_eq!(
        (ticket.content.area_id, ticket.content.title.as_str()),
        (None, "VPN drops")
    );
    let activity = setup.tickets.activity(&handler(), &id, None, None).await?;
    assert_eq!(activity.items.len(), 3);
    assert_eq!(activity.items[0].changes[0].from, "Web", "shown by name");
    assert_eq!(activity.items[0].actor.name.as_deref(), Some("bob"));
    Ok(())
}

#[tokio::test]
async fn others_do_not_see_a_ticket() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let id = setup.create("c1", "VPN", None).await?;
    assert!(setup.tickets.get(&user("ann", &["report.view_own"]), &id).await.is_ok());
    for stranger in [user("bob", &["report.view_own"]), user("ann", &[])] {
        let refused = setup.tickets.get(&stranger, &id).await.map(|_| ());
        assert_eq!(refused.map_err(|error| error.code()), Err(ErrorCode::NotFound));
    }
    Ok(())
}

#[tokio::test]
async fn a_project_hides_its_tickets_from_everyone_outside() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let id = setup.create("c1", "VPN", None).await?;
    setup.submit("c1").await?;
    sqlx::query("DELETE FROM project_members WHERE project_id = 'p1'")
        .execute(setup.tickets.db.writer())
        .await?;
    let ann = user("ann", &["report.view_own"]);
    let admin = CurrentUser {
        is_admin: true,
        ..handler()
    };
    for (caller, seen) in [(&handler(), 0), (&ann, 0), (&admin, 1)] {
        assert_eq!(
            setup.tickets.get(caller, &id).await.is_ok(),
            seen == 1,
            "{}",
            caller.is_admin
        );
        assert_eq!(setup.tickets.activity(caller, &id, None, None).await.is_ok(), seen == 1);
        assert_eq!(
            setup.tickets.list(caller, TicketQuery::default()).await?.items.len(),
            seen
        );
        let board = setup.tickets.board(caller, BoardQuery::default()).await?;
        assert_eq!(board.columns[0].total as usize, seen);
        assert_eq!(setup.tickets.reporters(caller, None).await?.len(), seen);
    }
    assert_eq!(setup.tickets.list_own(&ann, None, None).await?.items.len(), 0);
    assert_eq!(
        setup.move_to(&id, TicketStatus::InProgress, 2).await,
        Err(ErrorCode::NotFound)
    );
    let other = TicketQuery {
        project_id: Some("p2".to_owned()),
        ..TicketQuery::default()
    };
    assert_eq!(setup.tickets.list(&admin, other).await?.items.len(), 0);
    Ok(())
}

/// Charlie is urgent.
async fn four_open_one_collecting() -> anyhow::Result<Setup> {
    let setup = Setup::new().await?;
    let mut ids = Vec::new();
    for (conversation, title) in [
        ("c1", "Delta máy in"),
        ("c2", "alpha"),
        ("c3", "Charlie"),
        ("c4", "bravo"),
    ] {
        ids.push(setup.create(conversation, title, None).await?);
        setup.submit(conversation).await?;
    }
    setup.create("c5", "Hidden", None).await?;
    let urgent = serde_json::from_value(serde_json::json!({ "revision": 2, "priority_id": "high" }))?;
    setup.tickets.edit(&handler(), &ids[2], urgent).await?;
    Ok(setup)
}

#[tokio::test]
async fn lists_sort_and_page() -> anyhow::Result<()> {
    let setup = four_open_one_collecting().await?;
    for (sort, order, expected) in [
        (
            TicketSort::Title,
            SortOrder::Asc,
            ["alpha", "bravo", "Charlie", "Delta máy in"],
        ),
        (
            TicketSort::CreatedAt,
            SortOrder::Asc,
            ["Delta máy in", "alpha", "Charlie", "bravo"],
        ),
        (
            TicketSort::Priority,
            SortOrder::Desc,
            ["Charlie", "bravo", "alpha", "Delta máy in"],
        ),
    ] {
        let mut titles = Vec::new();
        let mut cursor = None;
        loop {
            let query = TicketQuery {
                sort,
                order,
                cursor,
                limit: Some(1),
                ..TicketQuery::default()
            };
            let page = setup.tickets.list(&handler(), query).await?;
            titles.extend(page.items.into_iter().map(|ticket| ticket.title));
            cursor = page.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(titles, expected, "{sort:?}");
    }
    Ok(())
}

#[tokio::test]
async fn lists_filter_and_search() -> anyhow::Result<()> {
    let setup = four_open_one_collecting().await?;
    for (text, expected) in [
        ("may", 1),
        ("IT-1002", 1),
        ("described", 4),
        ("nothing", 0),
        ("\" OR *", 0),
        ("-", 4),
    ] {
        let query = TicketQuery {
            q: Some(text.to_owned()),
            ..TicketQuery::default()
        };
        assert_eq!(
            setup.tickets.list(&handler(), query).await?.items.len(),
            expected,
            "{text}"
        );
    }
    let collecting = TicketQuery {
        status: Some("collecting".to_owned()),
        ..TicketQuery::default()
    };
    assert_eq!(setup.tickets.list(&handler(), collecting).await?.items.len(), 1);
    let unknown = TicketQuery {
        status: Some("nope".to_owned()),
        ..TicketQuery::default()
    };
    assert!(setup.tickets.list(&handler(), unknown).await.is_err());
    assert_eq!(setup.tickets.reporters(&handler(), Some("AN")).await?.len(), 1);
    assert_eq!(
        setup.tickets.list_own(&user("ann", &[]), None, None).await?.items.len(),
        5
    );
    Ok(())
}

#[tokio::test]
async fn the_board_has_four_columns_and_moves_follow_the_table() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let id = setup.create("c1", "VPN", None).await?;
    setup.submit("c1").await?;
    assert_eq!(
        setup.move_to(&id, TicketStatus::Closed, 2).await,
        Err(ErrorCode::Conflict)
    );
    assert_eq!(setup.move_to(&id, TicketStatus::InProgress, 2).await, Ok(3));
    assert_eq!(
        setup.move_to(&id, TicketStatus::Resolved, 2).await,
        Err(ErrorCode::Conflict),
        "stale"
    );
    assert_eq!(setup.move_to(&id, TicketStatus::Resolved, 3).await, Ok(4));
    assert_eq!(setup.move_to(&id, TicketStatus::Closed, 4).await, Ok(5));
    let board = setup.tickets.board(&handler(), BoardQuery::default()).await?;
    let totals: Vec<_> = board
        .columns
        .iter()
        .map(|column| (column.status, column.total))
        .collect();
    assert_eq!(totals.iter().map(|(_, total)| *total).collect::<Vec<_>>(), [0, 0, 0, 1]);
    let later = setup.tickets.clock.now().plus(time::Duration::hours(1));
    assert_eq!(setup.tickets.closed_before(later, 10).await?, ["c1"]);
    Ok(())
}
