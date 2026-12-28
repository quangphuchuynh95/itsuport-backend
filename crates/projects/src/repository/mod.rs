//! SQL of projects, repositories and members.

use itsuport_core::clock::Timestamp;
use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqliteExecutor, SqlitePool};

use crate::dto::{Project, ProjectOverview, ProjectSummary, Repository};
use crate::service::ProjectScope;

fn push_scope(query: &mut QueryBuilder<Sqlite>, scope: &ProjectScope) {
    if let ProjectScope::Only(ids) = scope {
        query.push(" WHERE id IN (");
        let mut list = query.separated(", ");
        for id in ids {
            list.push_bind(id.clone());
        }
        query.push(")");
    }
    query.push(" ORDER BY sort_order, name");
}

pub async fn list(pool: &SqlitePool, scope: &ProjectScope) -> Result<Vec<ProjectSummary>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT id, key, name, description, active FROM projects");
    push_scope(&mut query, scope);
    query.build_query_as().fetch_all(pool).await
}

pub async fn overview(pool: &SqlitePool, scope: &ProjectScope) -> Result<Vec<ProjectOverview>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "SELECT id, key, name, description, active, sort_order,
                (SELECT count(*) FROM project_repositories r WHERE r.project_id = projects.id) AS repository_count,
                (SELECT count(*) FROM project_members m WHERE m.project_id = projects.id) AS member_count
         FROM projects",
    );
    push_scope(&mut query, scope);
    query.build_query_as().fetch_all(pool).await
}

pub async fn ids_of_member(pool: &SqlitePool, user_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT project_id FROM project_members WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(pool)
        .await
}

/// The project without its repositories.
pub async fn find(executor: impl SqliteExecutor<'_>, id: &str) -> Result<Option<Project>, sqlx::Error> {
    sqlx::query_as("SELECT id, key, name, description, context, sort_order, active FROM projects WHERE id = ?")
        .bind(id)
        .fetch_optional(executor)
        .await
}

pub async fn next_sort_order(tx: &mut SqliteConnection) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar("SELECT coalesce(max(sort_order) + 1, 0) FROM projects")
        .fetch_one(tx)
        .await
}

/// Creates the project, or replaces the one with its id. The key stays.
pub async fn save(tx: &mut SqliteConnection, project: &Project, now: Timestamp) -> Result<(), sqlx::Error> {
    let summary = &project.summary;
    sqlx::query(
        "INSERT INTO projects (id, key, name, description, context, sort_order, active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, description = excluded.description,
             context = excluded.context, sort_order = excluded.sort_order, active = excluded.active,
             updated_at = excluded.updated_at",
    )
    .bind(&summary.id)
    .bind(&summary.key)
    .bind(&summary.name)
    .bind(&summary.description)
    .bind(&project.context)
    .bind(project.sort_order)
    .bind(summary.active)
    .bind(now)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

/// Fails with a foreign key violation while reports belong to it.
pub async fn delete(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM projects WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn repositories(executor: impl SqliteExecutor<'_>, project_id: &str) -> Result<Vec<Repository>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, url, description FROM project_repositories WHERE project_id = ? ORDER BY name")
        .bind(project_id)
        .fetch_all(executor)
        .await
}

pub async fn project_of_repository(pool: &SqlitePool, id: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT project_id FROM project_repositories WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn find_repository(tx: &mut SqliteConnection, id: &str) -> Result<Option<Repository>, sqlx::Error> {
    sqlx::query_as("SELECT id, name, url, description FROM project_repositories WHERE id = ?")
        .bind(id)
        .fetch_optional(tx)
        .await
}

pub async fn save_repository(
    tx: &mut SqliteConnection,
    project_id: &str,
    repository: &Repository,
    now: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO project_repositories (id, project_id, name, url, description, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, url = excluded.url,
             description = excluded.description, updated_at = excluded.updated_at",
    )
    .bind(&repository.id)
    .bind(project_id)
    .bind(&repository.name)
    .bind(&repository.url)
    .bind(&repository.description)
    .bind(now)
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

pub async fn delete_repository(tx: &mut SqliteConnection, id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM project_repositories WHERE id = ?")
        .bind(id)
        .execute(tx)
        .await?;
    Ok(())
}

pub async fn member_ids(pool: &SqlitePool, project_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT user_id FROM project_members WHERE project_id = ?")
        .bind(project_id)
        .fetch_all(pool)
        .await
}

/// Whether the user was not a member before.
pub async fn add_member(
    tx: &mut SqliteConnection,
    project_id: &str,
    user_id: &str,
    now: Timestamp,
) -> Result<bool, sqlx::Error> {
    let result =
        sqlx::query("INSERT OR IGNORE INTO project_members (project_id, user_id, created_at) VALUES (?, ?, ?)")
            .bind(project_id)
            .bind(user_id)
            .bind(now)
            .execute(tx)
            .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn remove_member(tx: &mut SqliteConnection, project_id: &str, user_id: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM project_members WHERE project_id = ? AND user_id = ?")
        .bind(project_id)
        .bind(user_id)
        .execute(tx)
        .await?;
    Ok(result.rows_affected() == 1)
}
