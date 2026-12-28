//! SQL of tickets, their locks and the counter.

pub mod activity;
pub mod list;

use itsuport_core::clock::Timestamp;
use sqlx::types::Json;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection, SqliteExecutor, SqlitePool};

use crate::dto::{ResolutionOutcome, TicketContent, TicketStatus};

#[derive(Debug, Clone, FromRow)]
pub struct TicketRow {
    pub id: String,
    pub reference: String,
    pub conversation_id: String,
    pub project_id: String,
    pub reporter_id: String,
    #[sqlx(flatten)]
    pub content: TicketContent,
    pub status: TicketStatus,
    pub resolution_outcome: ResolutionOutcome,
    pub revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub closed_at: Option<Timestamp>,
}

pub(super) const COLUMNS: &str = "id, reference, conversation_id, project_id, reporter_id, title, description, area_id,
    category_id, priority_id, impact, environment, reproduction_steps, expected_behavior, actual_behavior,
    error_details, attempted_solutions, missing_information, status, resolution_outcome, revision, created_at,
    updated_at, closed_at";

async fn one(
    executor: impl SqliteExecutor<'_>,
    column: &'static str,
    value: &str,
) -> Result<Option<TicketRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT ");
    query.push(COLUMNS).push(" FROM tickets WHERE ").push(column);
    query.push(" = ").push_bind(value.to_owned());
    query.build_query_as().fetch_optional(executor).await
}

pub async fn find(executor: impl SqliteExecutor<'_>, id: &str) -> Result<Option<TicketRow>, sqlx::Error> {
    one(executor, "id", id).await
}

pub async fn find_by_conversation(
    executor: impl SqliteExecutor<'_>,
    conversation_id: &str,
) -> Result<Option<TicketRow>, sqlx::Error> {
    one(executor, "conversation_id", conversation_id).await
}

/// The next number of the counter. Numbers are never reused.
pub async fn next_number(tx: &mut SqliteConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("UPDATE ticket_counter SET last_number = last_number + 1 RETURNING last_number")
        .fetch_one(tx)
        .await
}

pub async fn insert(tx: &mut SqliteConnection, row: &TicketRow, number: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO tickets (id, number, reference, conversation_id, project_id, reporter_id, title, description,
                              area_id, status, resolution_outcome, revision, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.id)
    .bind(number)
    .bind(&row.reference)
    .bind(&row.conversation_id)
    .bind(&row.project_id)
    .bind(&row.reporter_id)
    .bind(&row.content.title)
    .bind(&row.content.description)
    .bind(&row.content.area_id)
    .bind(row.status)
    .bind(row.resolution_outcome)
    .bind(row.revision)
    .bind(row.created_at)
    .bind(row.updated_at)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn update(tx: &mut SqliteConnection, row: &TicketRow) -> Result<(), sqlx::Error> {
    let content = &row.content;
    sqlx::query(
        "UPDATE tickets SET title = ?, description = ?, area_id = ?, category_id = ?, priority_id = ?, impact = ?,
                environment = ?, reproduction_steps = ?, expected_behavior = ?, actual_behavior = ?,
                error_details = ?, attempted_solutions = ?, missing_information = ?, status = ?,
                resolution_outcome = ?, revision = ?, updated_at = ?, closed_at = ?
         WHERE id = ?",
    )
    .bind(&content.title)
    .bind(&content.description)
    .bind(&content.area_id)
    .bind(&content.category_id)
    .bind(&content.priority_id)
    .bind(&content.impact)
    .bind(&content.environment)
    .bind(Json(&content.reproduction_steps))
    .bind(&content.expected_behavior)
    .bind(&content.actual_behavior)
    .bind(&content.error_details)
    .bind(Json(&content.attempted_solutions))
    .bind(Json(&content.missing_information))
    .bind(row.status)
    .bind(row.resolution_outcome)
    .bind(row.revision)
    .bind(row.updated_at)
    .bind(row.closed_at)
    .bind(&row.id)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn locked_fields(executor: impl SqliteExecutor<'_>, ticket_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT field FROM ticket_field_locks WHERE ticket_id = ? ORDER BY field")
        .bind(ticket_id)
        .fetch_all(executor)
        .await
}

pub async fn lock_field(
    tx: &mut SqliteConnection,
    ticket_id: &str,
    field: &str,
    user_id: &str,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ticket_field_locks (ticket_id, field, locked_by, created_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (ticket_id, field) DO UPDATE SET locked_by = excluded.locked_by",
    )
    .bind(ticket_id)
    .bind(field)
    .bind(user_id)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Conversations whose ticket has been closed since before `before`.
pub async fn closed_before(pool: &SqlitePool, before: Timestamp, limit: u32) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT conversation_id FROM tickets WHERE status = 'closed' AND closed_at < ? ORDER BY closed_at LIMIT ?",
    )
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}
