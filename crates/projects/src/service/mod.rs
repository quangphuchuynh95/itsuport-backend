//! Project rules, and the one place that decides who may see which project.

mod manage;
mod parts;

use std::sync::Arc;

use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::Clock;
use itsuport_core::db::Db;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::events::Publisher;
use itsuport_identity::{AccessChanged, IdentityServices};

use crate::dto::{Project, ProjectSummary};
use crate::permissions::PROJECT_MANAGE;
use crate::repository;

/// The projects that a user may see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectScope {
    /// For admins.
    All,
    Only(Vec<String>),
}

impl Default for ProjectScope {
    /// Nothing, so that a forgotten scope shows too little instead of too much.
    fn default() -> Self {
        Self::Only(Vec::new())
    }
}

impl ProjectScope {
    #[must_use]
    pub fn contains(&self, project_id: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(ids) => ids.iter().any(|id| id == project_id),
        }
    }
}

/// The state of the project routes and the public API of the module.
#[derive(Debug, Clone)]
pub struct ProjectServices {
    db: Db,
    clock: Arc<dyn Clock>,
    identity: IdentityServices,
    access_changed: Publisher<AccessChanged>,
}

impl ProjectServices {
    #[must_use]
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        identity: IdentityServices,
        access_changed: Publisher<AccessChanged>,
    ) -> Self {
        Self {
            db,
            clock,
            identity,
            access_changed,
        }
    }

    /// Read from the database every time, so that a change of the members applies at once.
    ///
    /// # Errors
    /// The query fails.
    pub async fn scope(&self, caller: &CurrentUser) -> Result<ProjectScope, AppError> {
        if caller.is_admin {
            return Ok(ProjectScope::All);
        }
        let ids = repository::ids_of_member(self.db.reader(), &caller.id).await?;
        Ok(ProjectScope::Only(ids))
    }

    /// The projects of the caller in their order, inactive ones included.
    ///
    /// # Errors
    /// The query fails.
    pub async fn list(&self, caller: &CurrentUser) -> Result<Vec<ProjectSummary>, AppError> {
        Ok(repository::list(self.db.reader(), &self.scope(caller).await?).await?)
    }

    /// Every project, for names. The caller has checked access.
    ///
    /// # Errors
    /// The query fails.
    pub async fn all(&self) -> Result<Vec<ProjectSummary>, AppError> {
        Ok(repository::list(self.db.reader(), &ProjectScope::All).await?)
    }

    /// The project with its context and repositories, for server-side use.
    ///
    /// # Errors
    /// `not_found` when it does not exist.
    pub async fn get(&self, id: &str) -> Result<Project, AppError> {
        let project = repository::find(self.db.reader(), id).await?;
        let mut project = project.ok_or(ErrorCode::NotFound)?;
        project.repositories = repository::repositories(self.db.reader(), id).await?;
        Ok(project)
    }

    /// The project, if the caller may see it.
    ///
    /// # Errors
    /// `not_found` when it does not exist or is not theirs.
    pub async fn visible(&self, caller: &CurrentUser, id: &str) -> Result<Project, AppError> {
        let project = self.get(id).await?;
        if !self.scope(caller).await?.contains(id) {
            return Err(ErrorCode::NotFound.into());
        }
        Ok(project)
    }

    /// The project, if the caller may change it.
    ///
    /// # Errors
    /// `not_found` when it does not exist or is not theirs, `forbidden` without the permission.
    pub async fn managed(&self, caller: &CurrentUser, id: &str) -> Result<Project, AppError> {
        let project = self.visible(caller, id).await?;
        if !caller.can(PROJECT_MANAGE) {
            return Err(ErrorCode::Forbidden.into());
        }
        Ok(project)
    }
}

#[cfg(test)]
mod tests;
