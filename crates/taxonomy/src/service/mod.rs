//! Taxonomy rules: names are unique, defaults move, entries in use stay, areas belong to a project.

use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::Clock;
use itsuport_core::db::{Db, is_foreign_key_violation, is_unique_violation, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_projects::ProjectServices;
use serde_json::json;
use sqlx::SqliteConnection;

use crate::dto::{TaxonomyEntry, TaxonomyInput, TaxonomyKind, TaxonomyUpdate};
use crate::repository;

/// The state of the taxonomy routes and the public API of the module.
#[derive(Debug, Clone)]
pub struct TaxonomyServices {
    db: Db,
    clock: Arc<dyn Clock>,
    projects: ProjectServices,
}

fn conflict_if(is_conflict: bool, error: sqlx::Error) -> AppError {
    if is_conflict {
        ErrorCode::Conflict.into()
    } else {
        error.into()
    }
}

/// The project that a request for `kind` must name, and must not name for a shared list.
fn required_project(kind: TaxonomyKind, project_id: Option<&str>) -> Result<Option<&str>, AppError> {
    if kind.is_per_project() == project_id.is_some() {
        Ok(project_id)
    } else {
        Err(AppError::field("project_id"))
    }
}

impl TaxonomyServices {
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>, projects: ProjectServices) -> Self {
        Self { db, clock, projects }
    }

    /// The entries in their order; `only_active` leaves out what cannot be chosen any more. Without `project_id`
    /// the areas of every project, for names.
    ///
    /// # Errors
    /// The query fails.
    pub async fn list(
        &self,
        kind: TaxonomyKind,
        project_id: Option<&str>,
        only_active: bool,
    ) -> Result<Vec<TaxonomyEntry>, AppError> {
        let project_id = project_id.filter(|_| kind.is_per_project());
        Ok(repository::list(self.db.reader(), kind, project_id, only_active).await?)
    }

    /// The active entries, if the caller may see the project of the list.
    pub(crate) async fn choices(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        project_id: Option<&str>,
    ) -> Result<Vec<TaxonomyEntry>, AppError> {
        if let Some(project_id) = required_project(kind, project_id)? {
            self.projects.visible(caller, project_id).await?;
        }
        self.list(kind, project_id, true).await
    }

    /// Every entry, if the caller may manage the list.
    pub(crate) async fn managed_list(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        project_id: Option<&str>,
    ) -> Result<Vec<TaxonomyEntry>, AppError> {
        self.check_managed(caller, required_project(kind, project_id)?).await?;
        self.list(kind, project_id, false).await
    }

    /// Areas are managed with their project; the guard covers the shared lists.
    async fn check_managed(&self, caller: &CurrentUser, project_id: Option<&str>) -> Result<(), AppError> {
        if let Some(project_id) = project_id {
            self.projects.managed(caller, project_id).await?;
        }
        Ok(())
    }

    /// The entry, if it exists and may be chosen for a ticket of the project.
    ///
    /// # Errors
    /// The query fails.
    pub async fn find_active(
        &self,
        tx: &mut SqliteConnection,
        kind: TaxonomyKind,
        project_id: &str,
        id: &str,
    ) -> Result<Option<TaxonomyEntry>, AppError> {
        let entry = repository::find(tx, kind, id).await?;
        let fits = |entry: &TaxonomyEntry| entry.project_id.as_deref().is_none_or(|own| own == project_id);
        Ok(entry.filter(|entry| entry.active && fits(entry)))
    }

    /// The fallback of categories or priorities.
    ///
    /// # Errors
    /// There is none, which the migration and the rules below rule out.
    pub async fn default_entry(
        &self,
        tx: &mut SqliteConnection,
        kind: TaxonomyKind,
    ) -> Result<TaxonomyEntry, AppError> {
        repository::find_default(tx, kind)
            .await?
            .ok_or_else(|| AppError::internal(format!("no default in {kind:?}")))
    }

    pub(crate) async fn create(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        input: TaxonomyInput,
    ) -> Result<TaxonomyEntry, AppError> {
        let project_id = required_project(kind, input.project_id.as_deref())?.map(str::to_owned);
        let change = TaxonomyUpdate::from(input);
        change.check(kind)?;
        self.check_managed(caller, project_id.as_deref()).await?;
        let mut tx = self.db.begin_write().await?;
        let entry = TaxonomyEntry {
            id: new_id(),
            name: String::new(),
            description: String::new(),
            sort_order: repository::next_sort_order(&mut tx, kind, project_id.as_deref()).await?,
            project_id,
            active: true,
            is_default: false,
            rank: 0,
            is_urgent: false,
        };
        let entry = self.save(&mut tx, caller, kind, entry, change, "created").await?;
        tx.commit().await?;
        Ok(entry)
    }

    pub(crate) async fn update(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        id: &str,
        change: TaxonomyUpdate,
    ) -> Result<TaxonomyEntry, AppError> {
        change.check(kind)?;
        let mut tx = self.db.begin_write().await?;
        let entry = repository::find(&mut *tx, kind, id).await?.ok_or(ErrorCode::NotFound)?;
        self.check_managed(caller, entry.project_id.as_deref()).await?;
        let entry = self.save(&mut tx, caller, kind, entry, change, "updated").await?;
        tx.commit().await?;
        Ok(entry)
    }

    async fn save(
        &self,
        tx: &mut SqliteConnection,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        mut entry: TaxonomyEntry,
        change: TaxonomyUpdate,
        verb: &str,
    ) -> Result<TaxonomyEntry, AppError> {
        let was_default = entry.is_default;
        change.apply(&mut entry);
        if entry.is_default && !entry.active {
            return Err(ErrorCode::Conflict.into());
        }
        if entry.is_default && !was_default {
            repository::clear_default(&mut *tx, kind).await?;
        }
        let now = self.clock.now();
        repository::save(&mut *tx, kind, &entry, now)
            .await
            .map_err(|error| conflict_if(is_unique_violation(&error), error))?;
        let audited = AuditEntry {
            actor_id: Some(&caller.id),
            action: "taxonomy.saved",
            subject_id: &entry.id,
            details: json!({ "kind": kind, "change": verb, "active": entry.active, "is_default": entry.is_default }),
        };
        audit::record(tx, now, audited).await?;
        Ok(entry)
    }

    pub(crate) async fn delete(&self, caller: &CurrentUser, kind: TaxonomyKind, id: &str) -> Result<(), AppError> {
        let mut tx = self.db.begin_write().await?;
        let entry = repository::find(&mut *tx, kind, id).await?.ok_or(ErrorCode::NotFound)?;
        self.check_managed(caller, entry.project_id.as_deref()).await?;
        if entry.is_default {
            return Err(ErrorCode::Conflict.into());
        }
        repository::delete(&mut tx, kind, id)
            .await
            .map_err(|error| conflict_if(is_foreign_key_violation(&error), error))?;
        let audited = AuditEntry {
            actor_id: Some(&caller.id),
            action: "taxonomy.deleted",
            subject_id: id,
            details: json!({ "kind": kind }),
        };
        audit::record(&mut tx, self.clock.now(), audited).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
