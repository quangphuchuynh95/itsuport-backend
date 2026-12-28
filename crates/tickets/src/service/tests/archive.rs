use super::*;
use crate::dto::ArchiveChange;

#[tokio::test]
async fn archived_tickets_leave_the_board_and_the_list() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    let id = setup.create("c1", "VPN", None).await?;
    setup.submit("c1").await?;
    let set = async |archived: bool, revision: i64| {
        let change = ArchiveChange { archived, revision };
        let ticket = setup.tickets.archive(&handler(), &id, change).await;
        ticket
            .map(|ticket| (ticket.header.archived, ticket.header.revision))
            .map_err(|error| error.code())
    };
    let shown = async |archived: bool| -> anyhow::Result<usize> {
        let query = TicketQuery {
            archived,
            ..TicketQuery::default()
        };
        Ok(setup.tickets.list(&handler(), query).await?.items.len())
    };
    let on_board = async || -> anyhow::Result<u32> {
        let board = setup.tickets.board(&handler(), BoardQuery::default()).await?;
        Ok(board.columns.iter().map(|column| column.total).sum())
    };
    assert_eq!(set(true, 2).await, Err(ErrorCode::Conflict), "still open");
    assert_eq!(setup.move_to(&id, TicketStatus::Resolved, 2).await, Ok(3));
    assert_eq!(setup.move_to(&id, TicketStatus::Closed, 3).await, Ok(4));
    assert_eq!(set(true, 3).await, Err(ErrorCode::Conflict), "stale");
    assert_eq!(set(true, 4).await, Ok((true, 5)));
    assert_eq!(set(true, 5).await, Ok((true, 5)), "nothing to do");
    assert_eq!((shown(false).await?, shown(true).await?, on_board().await?), (0, 1, 0));
    let own = setup.tickets.list_own(&user("ann", &[]), None, None).await?;
    assert_eq!(own.items.len(), 1, "the reporter still sees it");

    assert_eq!(set(false, 5).await, Ok((false, 6)));
    assert_eq!((shown(false).await?, shown(true).await?, on_board().await?), (1, 0, 1));
    assert_eq!(set(true, 6).await, Ok((true, 7)));
    assert_eq!(setup.move_to(&id, TicketStatus::Open, 7).await, Ok(8));
    assert_eq!(
        (shown(false).await?, shown(true).await?),
        (1, 0),
        "reopening restores it"
    );
    let activity = setup.tickets.activity(&handler(), &id, None, None).await?;
    let actions: Vec<&str> = activity.items.iter().map(|entry| entry.action.as_str()).collect();
    assert_eq!(actions[..4], ["status_changed", "archived", "restored", "archived"]);
    Ok(())
}

#[tokio::test]
async fn archiving_the_column_follows_its_filters_and_all_pages() -> anyhow::Result<()> {
    let setup = Setup::new().await?;
    setup.create("c1", "Web", Some("web")).await?;
    setup.create("c2", "Still open", None).await?;
    // More than one batch, and one ticket of a project that bob is not in.
    sqlx::raw_sql(
        "UPDATE tickets SET status = CASE title WHEN 'Web' THEN 'closed' ELSE 'open' END;
         INSERT INTO conversations (id, owner_id, project_id, idempotency_key, created_at, last_message_at)
         SELECT 'x' || value, 'ann', iif(value = 0, 'p2', 'p1'), 'x' || value, '', '' FROM (
             WITH RECURSIVE numbers (value) AS (SELECT 0 UNION ALL SELECT value + 1 FROM numbers WHERE value < 230)
             SELECT value FROM numbers);",
    )
    .execute(setup.tickets.db.writer())
    .await?;
    sqlx::raw_sql(
        "INSERT INTO tickets (id, number, reference, conversation_id, project_id, reporter_id, title, description,
                              status, resolution_outcome, created_at, updated_at)
         SELECT id, 5000 + rowid, id, id, project_id, 'ann', id, id, 'closed', 'requires_team',
                '2026-12-24T00:00:00.000Z', '2026-12-24T00:00:00.000Z'
         FROM conversations WHERE id LIKE 'x%';",
    )
    .execute(setup.tickets.db.writer())
    .await?;
    let web = BoardQuery {
        area_id: Some("web".to_owned()),
        ..BoardQuery::default()
    };
    let archive = async |query: BoardQuery| setup.tickets.archive_closed(&handler(), &query).await;
    assert_eq!(archive(web).await?.archived, 1);
    assert_eq!(archive(BoardQuery::default()).await?.archived, 230);
    assert_eq!(archive(BoardQuery::default()).await?.archived, 0);
    let left: Vec<String> =
        sqlx::query_scalar("SELECT id FROM tickets WHERE archived_at IS NULL AND status = 'closed'")
            .fetch_all(setup.tickets.db.reader())
            .await?;
    assert_eq!(left, ["x0"], "of another project");
    Ok(())
}
