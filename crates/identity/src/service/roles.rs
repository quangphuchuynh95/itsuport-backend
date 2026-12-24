//! Roles and their permissions.

use std::collections::BTreeSet;
use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::{CurrentUser, Permission};
use itsuport_core::db::{is_foreign_key_violation, is_unique_violation, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::is_text;
use serde_json::json;

use super::IdentityContext;
use crate::dto::{MAX_NAME, Role, RoleInput, RoleUpdate};
use crate::events::AccessChanged;
use crate::repository::roles::RoleRow;
use crate::repository::{roles, users};

#[derive(Debug, Clone)]
pub struct RoleService {
    context: Arc<IdentityContext>,
}

/// A name that another role has is a conflict, and so is deleting a role that users have.
fn conflict(error: sqlx::Error) -> AppError {
    if is_unique_violation(&error) || is_foreign_key_violation(&error) {
        ErrorCode::Conflict.into()
    } else {
        error.into()
    }
}

impl RoleService {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }

    pub fn permissions(&self) -> &[Permission] {
        &self.context.catalog
    }

    pub async fn list(&self) -> Result<Vec<Role>, AppError> {
        Ok(roles::list(self.context.db.reader(), &self.context.catalog).await?)
    }

    async fn get(&self, id: &str) -> Result<Role, AppError> {
        let role = self.list().await?.into_iter().find(|role| role.id == id);
        role.ok_or_else(|| ErrorCode::NotFound.into())
    }

    /// Permissions must exist, and callers cannot grant what they do not have themselves.
    fn check(&self, caller: &CurrentUser, name: Option<&str>, granted: &[String]) -> Result<(), AppError> {
        if name.is_some_and(|name| !is_text(name, MAX_NAME)) {
            return Err(AppError::field("name"));
        }
        if !granted.iter().all(|key| self.context.catalog.contains(&key.as_str())) {
            return Err(AppError::field("permissions"));
        }
        if !granted.iter().all(|key| caller.can(key)) {
            return Err(ErrorCode::Forbidden.into());
        }
        Ok(())
    }

    pub async fn create(&self, caller: &CurrentUser, input: RoleInput) -> Result<Role, AppError> {
        self.check(caller, Some(&input.name), &input.permissions)?;
        let (id, now) = (new_id(), self.context.clock.now());
        let mut tx = self.context.db.begin_write().await?;
        roles::insert(&mut tx, &id, input.name.trim(), now)
            .await
            .map_err(conflict)?;
        roles::set_permissions(&mut tx, &id, &input.permissions).await?;
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "role.created",
            subject_id: &id,
            details: json!({ "permissions": input.permissions }),
        };
        audit::record(&mut tx, now, entry).await?;
        tx.commit().await?;
        self.get(&id).await
    }

    /// The role, unless it is missing or protected.
    async fn editable(tx: &mut sqlx::SqliteConnection, id: &str) -> Result<RoleRow, AppError> {
        let role = roles::find(tx, id).await?.ok_or(ErrorCode::NotFound)?;
        if role.is_protected {
            return Err(ErrorCode::Conflict.into());
        }
        Ok(role)
    }

    pub async fn update(&self, caller: &CurrentUser, id: &str, change: RoleUpdate) -> Result<Role, AppError> {
        // Permissions the role already has may stay, even when the caller lacks them.
        let current: BTreeSet<String> = self.get(id).await?.permissions.into_iter().collect();
        let added: Vec<String> = change
            .permissions
            .iter()
            .flatten()
            .filter(|key| !current.contains(*key))
            .cloned()
            .collect();
        self.check(caller, change.name.as_deref(), &added)?;
        let now = self.context.clock.now();
        let mut tx = self.context.db.begin_write().await?;
        let role = Self::editable(&mut tx, id).await?;
        let name = change.name.as_deref().map_or(role.name.as_str(), str::trim);
        roles::rename(&mut tx, id, name, now).await.map_err(conflict)?;
        if let Some(permissions) = &change.permissions {
            roles::set_permissions(&mut tx, id, permissions).await?;
        }
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "role.updated",
            subject_id: id,
            details: json!({ "permissions": change.permissions }),
        };
        audit::record(&mut tx, now, entry).await?;
        let event = AccessChanged {
            user_ids: users::ids_with_role(&mut tx, id).await?,
        };
        self.context.access_changed.publish(&mut tx, &event).await?;
        tx.commit().await?;
        self.context.access_changed.committed(&event);
        self.get(id).await
    }

    pub async fn delete(&self, caller: &CurrentUser, id: &str) -> Result<(), AppError> {
        let mut tx = self.context.db.begin_write().await?;
        Self::editable(&mut tx, id).await?;
        roles::delete(&mut tx, id).await.map_err(conflict)?;
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "role.deleted",
            subject_id: id,
            details: json!({}),
        };
        audit::record(&mut tx, self.context.clock.now(), entry).await?;
        tx.commit().await?;
        Ok(())
    }
}
