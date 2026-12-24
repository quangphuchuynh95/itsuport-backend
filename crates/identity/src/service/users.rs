//! User administration.

use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::CurrentUser;
use itsuport_core::db::{is_unique_violation, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::jobs::EnqueueOptions;
use itsuport_core::page::{self, Cursor, Page};
use serde_json::json;
use sqlx::SqliteConnection;

use super::IdentityContext;
use crate::dto::{InviteRequest, User, UserQuery, UserState, UserUpdate};
use crate::events::AccessChanged;
use crate::jobs::{EmailPayload, EmailSend};
use crate::repository::tokens::TokenKind;
use crate::repository::users::{Filter, UserRow};
use crate::repository::{roles, sessions, users};

#[derive(Debug, Clone)]
pub struct UserService {
    context: Arc<IdentityContext>,
}

impl UserService {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }

    pub async fn list(&self, query: UserQuery) -> Result<Page<User>, AppError> {
        let limit = page::limit(query.limit)?;
        let filter = Filter {
            text: query.q.as_deref().map(str::trim).filter(|text| !text.is_empty()),
            state: query.state,
            role_id: query.role_id.as_deref(),
            after: query.cursor.as_deref().map(Cursor::decode).transpose()?,
        };
        let rows = users::list(self.context.db.reader(), filter, limit).await?;
        let page = Page::from_rows(rows, limit, |row| Cursor {
            key: row.email.clone(),
            id: row.id.clone(),
        });
        Ok(page.map(User::from))
    }

    async fn queue_mail(&self, tx: &mut SqliteConnection, user_id: &str, kind: TokenKind) -> Result<(), AppError> {
        let payload = EmailPayload {
            user_id: user_id.to_owned(),
            kind,
        };
        let options = EnqueueOptions::unique(payload.unique_key());
        self.context.jobs.enqueue::<EmailSend>(tx, &payload, options).await?;
        Ok(())
    }

    pub async fn invite(&self, caller: &CurrentUser, request: InviteRequest) -> Result<User, AppError> {
        request.check()?;
        let now = self.context.clock.now();
        let mut tx = self.context.db.begin_write().await?;
        let role = roles::find(&mut tx, &request.role_id)
            .await?
            .ok_or_else(|| AppError::field("role_id"))?;
        self.may_grant(caller, role.is_protected)?;
        let id = new_id();
        let email = request.email.trim().to_lowercase();
        users::insert(&mut tx, &id, &email, request.display_name.trim(), &role.id, now)
            .await
            .map_err(|error| {
                if is_unique_violation(&error) {
                    ErrorCode::Conflict.into()
                } else {
                    AppError::from(error)
                }
            })?;
        self.queue_mail(&mut tx, &id, TokenKind::Invite).await?;
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "user.invited",
            subject_id: &id,
            details: json!({ "role_id": role.id }),
        };
        audit::record(&mut tx, now, entry).await?;
        let user = users::find(&mut *tx, &id).await?.ok_or(ErrorCode::NotFound)?;
        tx.commit().await?;
        Ok(user.into())
    }

    /// Only an admin, who has every permission, may hand out or take away the Admin role. Otherwise
    /// `user.manage` or `user.invite` alone would be enough to become one.
    fn may_grant(&self, caller: &CurrentUser, role_is_protected: bool) -> Result<(), AppError> {
        let is_admin = self.context.catalog.iter().all(|permission| caller.can(permission));
        if role_is_protected && !is_admin {
            return Err(ErrorCode::Forbidden.into());
        }
        Ok(())
    }

    /// Mails a new link: an invite while the user has no password, a reset otherwise.
    pub async fn send_link(&self, caller: &CurrentUser, id: &str, kind: TokenKind) -> Result<(), AppError> {
        let mut tx = self.context.db.begin_write().await?;
        let user = users::find(&mut *tx, id).await?.ok_or(ErrorCode::NotFound)?;
        self.may_grant(caller, user.is_protected)?;
        let fits = user.has_password == (kind == TokenKind::Reset);
        if user.state != UserState::Active || !fits {
            return Err(ErrorCode::Conflict.into());
        }
        self.queue_mail(&mut tx, id, kind).await?;
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "user.link_sent",
            subject_id: id,
            details: json!({ "kind": kind }),
        };
        audit::record(&mut tx, self.context.clock.now(), entry).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn update(&self, caller: &CurrentUser, id: &str, change: UserUpdate) -> Result<User, AppError> {
        change.check()?;
        let now = self.context.clock.now();
        let mut tx = self.context.db.begin_write().await?;
        let before = users::find(&mut *tx, id).await?.ok_or(ErrorCode::NotFound)?;
        self.may_grant(caller, before.is_protected)?;
        let mut after = before.clone();
        if let Some(role_id) = &change.role_id {
            let role = roles::find(&mut tx, role_id)
                .await?
                .ok_or_else(|| AppError::field("role_id"))?;
            self.may_grant(caller, role.is_protected)?;
            after.role_id = role.id;
            after.role_name = role.name;
            after.is_protected = role.is_protected;
        }
        after.state = change.state.unwrap_or(after.state);
        if let Some(name) = change.display_name {
            name.trim().clone_into(&mut after.display_name);
        }
        let is_admin = |user: &UserRow| user.is_protected && user.state == UserState::Active;
        if is_admin(&before) && !is_admin(&after) && !users::another_admin_exists(&mut tx, id).await? {
            return Err(ErrorCode::Conflict.into());
        }
        users::update(&mut tx, &after, now).await?;
        if after.state == UserState::Disabled {
            sessions::delete_of_user(&mut tx, id).await?;
        }
        let entry = AuditEntry {
            actor_id: Some(&caller.id),
            action: "user.updated",
            subject_id: id,
            details: json!({
                "role_id": { "from": before.role_id, "to": after.role_id },
                "state": { "from": before.state, "to": after.state },
            }),
        };
        audit::record(&mut tx, now, entry).await?;
        let event = AccessChanged {
            user_ids: vec![id.to_owned()],
        };
        self.context.access_changed.publish(&mut tx, &event).await?;
        tx.commit().await?;
        self.context.access_changed.committed(&event);
        Ok(after.into())
    }
}
