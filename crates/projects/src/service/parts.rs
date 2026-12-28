//! Repositories and members of a project.

use itsuport_core::auth::CurrentUser;
use itsuport_core::db::new_id;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_identity::{AccessChanged, UserName};
use serde_json::json;

use super::ProjectServices;
use super::manage::conflict;
use crate::dto::{Repository, RepositoryInput, RepositoryUpdate};
use crate::repository;

/// People offered by the search for new members.
const MAX_FOUND: u32 = 20;

impl ProjectServices {
    pub(crate) async fn add_repository(
        &self,
        caller: &CurrentUser,
        project_id: &str,
        input: RepositoryInput,
    ) -> Result<Repository, AppError> {
        self.managed(caller, project_id).await?;
        let empty = Repository {
            id: new_id(),
            name: String::new(),
            url: String::new(),
            description: String::new(),
        };
        self.save_repository(caller, project_id, empty, input.into()).await
    }

    pub(crate) async fn update_repository(
        &self,
        caller: &CurrentUser,
        id: &str,
        change: RepositoryUpdate,
    ) -> Result<Repository, AppError> {
        let project_id = self.managed_by_repository(caller, id).await?;
        let mut tx = self.db.begin_write().await?;
        let repository = repository::find_repository(&mut tx, id).await?;
        tx.rollback().await?;
        self.save_repository(caller, &project_id, repository.ok_or(ErrorCode::NotFound)?, change)
            .await
    }

    async fn save_repository(
        &self,
        caller: &CurrentUser,
        project_id: &str,
        mut repository: Repository,
        change: RepositoryUpdate,
    ) -> Result<Repository, AppError> {
        change.check()?;
        change.apply(&mut repository);
        let mut tx = self.db.begin_write().await?;
        repository::save_repository(&mut tx, project_id, &repository, self.clock.now())
            .await
            .map_err(conflict)?;
        let details = json!({ "repository_id": repository.id });
        self.audit(&mut tx, caller, "project.repository_saved", project_id, details)
            .await?;
        tx.commit().await?;
        Ok(repository)
    }

    pub(crate) async fn delete_repository(&self, caller: &CurrentUser, id: &str) -> Result<(), AppError> {
        let project_id = self.managed_by_repository(caller, id).await?;
        let mut tx = self.db.begin_write().await?;
        repository::delete_repository(&mut tx, id).await?;
        let details = json!({ "repository_id": id });
        self.audit(&mut tx, caller, "project.repository_deleted", &project_id, details)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn managed_by_repository(&self, caller: &CurrentUser, id: &str) -> Result<String, AppError> {
        let project_id = repository::project_of_repository(self.db.reader(), id).await?;
        let project_id = project_id.ok_or(ErrorCode::NotFound)?;
        self.managed(caller, &project_id).await?;
        Ok(project_id)
    }

    /// The members by name. Admins see every project without being one.
    pub(crate) async fn members(&self, caller: &CurrentUser, project_id: &str) -> Result<Vec<UserName>, AppError> {
        self.managed(caller, project_id).await?;
        let ids = repository::member_ids(self.db.reader(), project_id).await?;
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut users = self.identity.user_names(&ids).await?;
        users.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        Ok(users)
    }

    /// Active users whose name or address contains `text`.
    pub(crate) async fn find_users(&self, text: Option<&str>) -> Result<Vec<UserName>, AppError> {
        Ok(self.identity.find_users(text, MAX_FOUND).await?)
    }

    /// Adding a member again changes nothing.
    pub(crate) async fn add_member(
        &self,
        caller: &CurrentUser,
        project_id: &str,
        user_id: &str,
    ) -> Result<(), AppError> {
        self.managed(caller, project_id).await?;
        if self.identity.user_names(&[user_id]).await?.is_empty() {
            return Err(AppError::field("user_id"));
        }
        self.change_member(caller, project_id, user_id, true).await?;
        Ok(())
    }

    pub(crate) async fn remove_member(
        &self,
        caller: &CurrentUser,
        project_id: &str,
        user_id: &str,
    ) -> Result<(), AppError> {
        self.managed(caller, project_id).await?;
        if !self.change_member(caller, project_id, user_id, false).await? {
            return Err(ErrorCode::NotFound.into());
        }
        Ok(())
    }

    /// Answers whether something changed. Open chats of the user check their access again.
    async fn change_member(
        &self,
        caller: &CurrentUser,
        project_id: &str,
        user_id: &str,
        add: bool,
    ) -> Result<bool, AppError> {
        let mut tx = self.db.begin_write().await?;
        let (changed, action) = if add {
            let added = repository::add_member(&mut tx, project_id, user_id, self.clock.now()).await?;
            (added, "project.member_added")
        } else {
            let removed = repository::remove_member(&mut tx, project_id, user_id).await?;
            (removed, "project.member_removed")
        };
        if !changed {
            return Ok(false);
        }
        self.audit(&mut tx, caller, action, project_id, json!({ "user_id": user_id }))
            .await?;
        let event = AccessChanged {
            user_ids: vec![user_id.to_owned()],
        };
        self.access_changed.publish(&mut tx, &event).await?;
        tx.commit().await?;
        self.access_changed.committed(&event);
        Ok(true)
    }
}
