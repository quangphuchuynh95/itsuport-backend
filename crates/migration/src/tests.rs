use sqlx::sqlite::SqliteConnectOptions;

use super::*;

/// The migration that introduced projects.
const PROJECTS: i64 = 20_261_228_103_000;

async fn open(folder: &tempfile::TempDir) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(folder.path().join("app.db"))
        .create_if_missing(true);
    SqlitePool::connect_with(options).await
}

#[tokio::test]
async fn a_database_is_current_only_after_up() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let pool = open(&folder).await?;
    assert!(!is_current(&pool).await?);
    up(&pool).await?;
    assert!(is_current(&pool).await?);
    up(&pool).await?;
    Ok(())
}

/// A database from before projects, with `data` in it.
async fn before_projects(folder: &tempfile::TempDir, data: &'static str) -> anyhow::Result<SqlitePool> {
    let pool = open(folder).await?;
    let old = MIGRATOR.iter().filter(|migration| migration.version < PROJECTS);
    Migrator::with_migrations(old.cloned().collect()).run(&pool).await?;
    sqlx::raw_sql(data).execute(&pool).await?;
    Ok(pool)
}

#[tokio::test]
async fn projects_refuse_a_database_with_reports_or_areas_and_leave_it_alone() -> anyhow::Result<()> {
    const AREA: &str = "INSERT INTO areas VALUES ('a', 'Web', '', 0, 1, '', '');";
    const REPORT: &str = "INSERT INTO users SELECT 'ann', 'ann', 'ann', id, 'active', '', '' FROM roles LIMIT 1;
        INSERT INTO conversations (id, owner_id, idempotency_key, created_at, last_message_at)
        VALUES ('c', 'ann', 'k', '', '');";
    for (table, data) in [("areas", AREA), ("conversations", REPORT)] {
        let folder = tempfile::tempdir()?;
        let pool = before_projects(&folder, data).await?;
        assert!(up(&pool).await.is_err(), "{table}");
        assert!(!is_current(&pool).await?);
        let query = sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}"));
        let rows: i64 = sqlx::query_scalar(query).fetch_one(&pool).await?;
        assert_eq!(rows, 1, "{table} is as it was");
    }
    Ok(())
}

#[tokio::test]
async fn projects_keep_categories_and_documents() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let data = "INSERT INTO categories VALUES ('mine', 'idea', 'My text', 9, 1, 0, '', '');
        INSERT INTO knowledge_documents (id, source, title, text, version, updated_at)
        VALUES ('1', 'all.md', '', '', '', ''), ('2', 'web/deep/a.md', '', '', '', '');";
    let pool = before_projects(&folder, data).await?;
    up(&pool).await?;
    let idea: Vec<String> = sqlx::query_scalar("SELECT description FROM categories WHERE name = 'Idea'")
        .fetch_all(&pool)
        .await?;
    assert_eq!(idea, ["My text"]);
    let folders: Vec<Option<String>> = sqlx::query_scalar("SELECT folder FROM knowledge_documents ORDER BY id")
        .fetch_all(&pool)
        .await?;
    assert_eq!(folders, [None, Some("web".to_owned())]);
    let broken = sqlx::query("PRAGMA foreign_key_check").fetch_all(&pool).await?;
    assert!(broken.is_empty());
    Ok(())
}

#[tokio::test]
async fn removed_fields_leave_the_rest_of_a_ticket() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let pool = open(&folder).await?;
    let old = MIGRATOR
        .iter()
        .filter(|migration| migration.version < 20_261_228_125_500);
    Migrator::with_migrations(old.cloned().collect()).run(&pool).await?;
    sqlx::raw_sql(
        "INSERT INTO users SELECT 'ann', 'ann', 'ann', id, 'active', '', '' FROM roles LIMIT 1;
         INSERT INTO projects VALUES ('p', 'web', 'Web', '', '', 0, 1, '', '');
         INSERT INTO conversations (id, owner_id, project_id, idempotency_key, created_at, last_message_at)
         VALUES ('c', 'ann', 'p', 'k', '', '');
         INSERT INTO tickets (id, number, reference, conversation_id, project_id, reporter_id, title, description,
                              reproduction_steps, expected_behavior, status, resolution_outcome, created_at, updated_at)
         VALUES ('t', 1, 'IT-1', 'c', 'p', 'ann', 'VPN drops', 'Every hour', '[\"Connect\"]', 'It stays', 'closed',
                 'unknown', '', '');
         INSERT INTO ticket_field_locks (ticket_id, field, locked_by, created_at)
         VALUES ('t', 'title', 'ann', ''), ('t', 'expected_behavior', 'ann', '');",
    )
    .execute(&pool)
    .await?;
    up(&pool).await?;
    let found: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT description, archived_at FROM tickets
         WHERE number IN (SELECT rowid FROM tickets_fts WHERE tickets_fts MATCH 'vpn')",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(found, [("Every hour".to_owned(), None)]);
    let locks: Vec<String> = sqlx::query_scalar("SELECT field FROM ticket_field_locks")
        .fetch_all(&pool)
        .await?;
    assert_eq!(locks, ["title"]);
    Ok(())
}
