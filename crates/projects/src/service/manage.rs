//! Creating, changing and deleting projects.

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::CurrentUser;
use itsuport_core::db::{is_foreign_key_violation, is_unique_violation, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use super::ProjectServices;
use crate::dto::{Project, ProjectInput, ProjectOverview, ProjectSummary, ProjectUpdate};
use crate::repository;

/// A name or key in use is a conflict, and so is deleting a project with reports.
pub(super) fn conflict(error: sqlx::Error) -> AppError {
    if is_unique_violation(&error) || is_foreign_key_violation(&error) {
        ErrorCode::Conflict.into()
    } else {
        error.into()
    }
}

fn only_admins(caller: &CurrentUser) -> Result<(), AppError> {
    if caller.is_admin {
        Ok(())
    } else {
        Err(ErrorCode::Forbidden.into())
    }
}

impl ProjectServices {
    pub(super) async fn audit(
        &self,
        tx: &mut SqliteConnection,
        caller: &CurrentUser,
        action: &'static str,
        project_id: &str,
        details: Value,
    ) -> Result<(), AppError> {
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action,
            subject_id: project_id,
            details,
        };
        audit::record(tx, self.clock.now(), entry).await?;
        Ok(())
    }

    pub(crate) async fn overview(&self, caller: &CurrentUser) -> Result<Vec<ProjectOverview>, AppError> {
        Ok(repository::overview(self.db.reader(), &self.scope(caller).await?).await?)
    }

    pub(crate) async fn create(&self, caller: &CurrentUser, input: ProjectInput) -> Result<Project, AppError> {
        only_admins(caller)?;
        input.check()?;
        let mut tx = self.db.begin_write().await?;
        let project = Project {
            summary: ProjectSummary {
                id: new_id(),
                key: input.key,
                name: input.name.trim().to_owned(),
                description: input.description.unwrap_or_default().trim().to_owned(),
                active: true,
            },
            context: input.context.unwrap_or_default().trim().to_owned(),
            sort_order: repository::next_sort_order(&mut tx).await?,
            repositories: Vec::new(),
        };
        repository::save(&mut tx, &project, self.clock.now())
            .await
            .map_err(conflict)?;
        let id = &project.summary.id;
        self.audit(
            &mut tx,
            caller,
            "project.created",
            id,
            json!({ "key": project.summary.key }),
        )
        .await?;
        tx.commit().await?;
        Ok(project)
    }

    pub(crate) async fn update(
        &self,
        caller: &CurrentUser,
        id: &str,
        change: ProjectUpdate,
    ) -> Result<Project, AppError> {
        self.managed(caller, id).await?;
        if change.is_for_admins() {
            only_admins(caller)?;
        }
        change.check()?;
        let mut tx = self.db.begin_write().await?;
        let mut project = repository::find(&mut *tx, id).await?.ok_or(ErrorCode::NotFound)?;
        // What it says stays out of the log.
        let details = json!({
            "context_changed": change.context.is_some(),
            "active": change.active,
        });
        change.apply(&mut project);
        repository::save(&mut tx, &project, self.clock.now())
            .await
            .map_err(conflict)?;
        self.audit(&mut tx, caller, "project.updated", id, details).await?;
        tx.commit().await?;
        self.get(id).await
    }

    pub(crate) async fn delete(&self, caller: &CurrentUser, id: &str) -> Result<(), AppError> {
        self.managed(caller, id).await?;
        only_admins(caller)?;
        let mut tx = self.db.begin_write().await?;
        repository::delete(&mut tx, id).await.map_err(conflict)?;
        self.audit(&mut tx, caller, "project.deleted", id, json!({})).await?;
        tx.commit().await?;
        Ok(())
    }
}
