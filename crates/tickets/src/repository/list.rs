//! The filtered, sorted and paged list.

use itsuport_core::page::Cursor;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use super::{COLUMNS, TicketRow};
use crate::dto::{SortOrder, TicketFilter, TicketSort, TicketStatus};

/// How a list is ordered. `ranks` maps priorities to their severity; those entries belong to `taxonomy`.
#[derive(Debug, Clone, Copy)]
pub struct Ordering<'a> {
    pub sort: TicketSort,
    pub order: SortOrder,
    pub ranks: &'a [(String, i32)],
}

/// Tickets without a priority sort below every other one.
const NO_RANK: i32 = i32::MIN;

impl Ordering<'_> {
    /// The value a row is sorted by, as the cursor holds it.
    pub fn key(self, row: &TicketRow) -> String {
        match self.sort {
            TicketSort::CreatedAt => row.created_at.to_string(),
            TicketSort::UpdatedAt => row.updated_at.to_string(),
            TicketSort::Title => row.content.title.clone(),
            TicketSort::Priority => self.rank_of(row.content.priority_id.as_deref()).to_string(),
        }
    }

    fn rank_of(self, priority_id: Option<&str>) -> i32 {
        let rank = self.ranks.iter().find(|(id, _)| Some(id.as_str()) == priority_id);
        rank.map_or(NO_RANK, |(_, rank)| *rank)
    }

    fn push_key(self, query: &mut QueryBuilder<Sqlite>) {
        match self.sort {
            TicketSort::CreatedAt => query.push("created_at"),
            TicketSort::UpdatedAt => query.push("updated_at"),
            TicketSort::Title => query.push("title COLLATE NOCASE"),
            TicketSort::Priority if self.ranks.is_empty() => query.push(NO_RANK),
            TicketSort::Priority => {
                query.push("CASE priority_id");
                for (id, rank) in self.ranks {
                    query.push(" WHEN ").push_bind(id.clone()).push(" THEN ").push(*rank);
                }
                query.push(" ELSE ").push(NO_RANK).push(" END")
            }
        };
    }
}

/// Every word of `text` must start a word of the ticket. `None` when it has no words.
fn match_expression(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn push_filter(query: &mut QueryBuilder<Sqlite>, filter: &TicketFilter) {
    query.push(" WHERE status IN (");
    let mut statuses = query.separated(", ");
    for &status in &filter.statuses {
        statuses.push_bind(status);
    }
    query.push(")");
    let ids = [
        (" AND area_id = ", &filter.area_id),
        (" AND category_id = ", &filter.category_id),
        (" AND priority_id = ", &filter.priority_id),
        (" AND reporter_id = ", &filter.reporter_id),
    ];
    for (condition, id) in ids {
        if let Some(id) = id {
            query.push(condition).push_bind(id.clone());
        }
    }
    if let Some(from) = filter.created_from {
        query.push(" AND created_at >= ").push_bind(from);
    }
    if let Some(to) = filter.created_to {
        query.push(" AND created_at < ").push_bind(to);
    }
    if let Some(words) = filter.text.as_deref().and_then(match_expression) {
        query.push(" AND number IN (SELECT rowid FROM tickets_fts WHERE tickets_fts MATCH ");
        query.push_bind(words).push(")");
    }
}

/// Up to `limit + 1` tickets after the cursor.
pub async fn list(
    pool: &SqlitePool,
    filter: &TicketFilter,
    ordering: Ordering<'_>,
    after: Option<Cursor>,
    limit: u32,
) -> Result<Vec<TicketRow>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT ");
    query.push(COLUMNS).push(" FROM tickets");
    push_filter(&mut query, filter);
    let (comparison, direction) = match ordering.order {
        SortOrder::Asc => (" > ", " ASC"),
        SortOrder::Desc => (" < ", " DESC"),
    };
    if let Some(after) = after {
        query.push(" AND (");
        ordering.push_key(&mut query);
        query.push(", id)").push(comparison).push("(");
        if ordering.sort == TicketSort::Priority {
            query.push_bind(after.key.parse::<i32>().unwrap_or(NO_RANK));
        } else {
            query.push_bind(after.key);
        }
        query.push(", ").push_bind(after.id).push(")");
    }
    query.push(" ORDER BY ");
    ordering.push_key(&mut query);
    query.push(direction).push(", id").push(direction);
    query.push(" LIMIT ").push_bind(limit + 1);
    query.build_query_as().fetch_all(pool).await
}

pub async fn count(pool: &SqlitePool, filter: &TicketFilter) -> Result<u32, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT count(*) FROM tickets");
    push_filter(&mut query, filter);
    query.build_query_scalar().fetch_one(pool).await
}

/// Everyone who has reported something that is past collecting.
pub async fn reporter_ids(pool: &SqlitePool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT DISTINCT reporter_id FROM tickets WHERE status <> ?")
        .bind(TicketStatus::Collecting)
        .fetch_all(pool)
        .await
}
