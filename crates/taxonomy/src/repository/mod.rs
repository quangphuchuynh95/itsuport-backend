//! SQL of `areas`, `categories` and `priorities`. Names come from [`TaxonomyKind`], never from input.

use itsuport_core::clock::Timestamp;
use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqliteExecutor};

use crate::dto::{TaxonomyEntry, TaxonomyKind};

fn table(kind: TaxonomyKind) -> &'static str {
    match kind {
        TaxonomyKind::Areas => "areas",
        TaxonomyKind::Categories => "categories",
        TaxonomyKind::Priorities => "priorities",
    }
}

/// `SELECT` with the columns that `kind` lacks filled in.
fn select(kind: TaxonomyKind) -> QueryBuilder<Sqlite> {
    let mut query = QueryBuilder::new("SELECT id, name, description, sort_order, active, ");
    query.push(match kind {
        TaxonomyKind::Areas => "project_id, 0 AS is_default, 0 AS rank, 0 AS is_urgent",
        TaxonomyKind::Categories => "NULL AS project_id, is_default, 0 AS rank, 0 AS is_urgent",
        TaxonomyKind::Priorities => "NULL AS project_id, is_default, rank, is_urgent",
    });
    query.push(" FROM ").push(table(kind));
    query
}

fn push_project(query: &mut QueryBuilder<Sqlite>, project_id: Option<&str>) {
    if let Some(project_id) = project_id {
        query.push(" AND project_id = ").push_bind(project_id.to_owned());
    }
}

/// The entries of one project, or all of them without `project_id`.
pub async fn list(
    executor: impl SqliteExecutor<'_>,
    kind: TaxonomyKind,
    project_id: Option<&str>,
    only_active: bool,
) -> Result<Vec<TaxonomyEntry>, sqlx::Error> {
    let mut query = select(kind);
    query.push(" WHERE active >= ").push_bind(only_active);
    push_project(&mut query, project_id);
    query.push(" ORDER BY sort_order, name");
    query.build_query_as().fetch_all(executor).await
}

pub async fn find(
    executor: impl SqliteExecutor<'_>,
    kind: TaxonomyKind,
    id: &str,
) -> Result<Option<TaxonomyEntry>, sqlx::Error> {
    let mut query = select(kind);
    query.push(" WHERE id = ").push_bind(id.to_owned());
    query.build_query_as().fetch_optional(executor).await
}

pub async fn find_default(
    executor: impl SqliteExecutor<'_>,
    kind: TaxonomyKind,
) -> Result<Option<TaxonomyEntry>, sqlx::Error> {
    let mut query = select(kind);
    query.push(" WHERE is_default = 1");
    query.build_query_as().fetch_optional(executor).await
}

/// Takes the default away, so another entry can get it in the same transaction.
pub async fn clear_default(tx: &mut SqliteConnection, kind: TaxonomyKind) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("UPDATE ");
    query.push(table(kind)).push(" SET is_default = 0 WHERE is_default = 1");
    query.build().execute(tx).await?;
    Ok(())
}

pub async fn next_sort_order(
    tx: &mut SqliteConnection,
    kind: TaxonomyKind,
    project_id: Option<&str>,
) -> Result<i32, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT coalesce(max(sort_order) + 1, 0) FROM ");
    query.push(table(kind)).push(" WHERE true");
    push_project(&mut query, project_id);
    query.build_query_scalar().fetch_one(tx).await
}

/// Creates the entry, or replaces the one with its id.
pub async fn save(
    tx: &mut SqliteConnection,
    kind: TaxonomyKind,
    entry: &TaxonomyEntry,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("INSERT INTO ");
    query.push(table(kind));
    query.push(" (id, name, description, sort_order, active, created_at, updated_at");
    if kind.is_per_project() {
        query.push(", project_id");
    }
    if kind.has_default() {
        query.push(", is_default");
    }
    if kind.has_severity() {
        query.push(", rank, is_urgent");
    }
    query.push(") VALUES (");
    let mut values = query.separated(", ");
    values.push_bind(entry.id.clone());
    values.push_bind(entry.name.clone());
    values.push_bind(entry.description.clone());
    values.push_bind(entry.sort_order);
    values.push_bind(entry.active);
    values.push_bind(now);
    values.push_bind(now);
    if kind.is_per_project() {
        values.push_bind(entry.project_id.clone());
    }
    if kind.has_default() {
        values.push_bind(entry.is_default);
    }
    if kind.has_severity() {
        values.push_bind(entry.rank);
        values.push_bind(entry.is_urgent);
    }
    query.push(
        ") ON CONFLICT (id) DO UPDATE SET name = excluded.name, description = excluded.description,
           sort_order = excluded.sort_order, active = excluded.active, updated_at = excluded.updated_at",
    );
    if kind.has_default() {
        query.push(", is_default = excluded.is_default");
    }
    if kind.has_severity() {
        query.push(", rank = excluded.rank, is_urgent = excluded.is_urgent");
    }
    query.build().execute(tx).await?;
    Ok(())
}

/// Fails with a foreign key violation while tickets use the entry.
pub async fn delete(tx: &mut SqliteConnection, kind: TaxonomyKind, id: &str) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("DELETE FROM ");
    query.push(table(kind)).push(" WHERE id = ").push_bind(id.to_owned());
    query.build().execute(tx).await?;
    Ok(())
}
