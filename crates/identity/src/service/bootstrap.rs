//! `app users bootstrap-admin`: the first admin.

use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::db::new_id;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::mail::is_address;
use serde_json::json;

use super::IdentityContext;
use crate::jobs::compose;
use crate::repository::tokens::TokenKind;
use crate::repository::{roles, users};

#[derive(Debug)]
pub struct Bootstrap {
    context: Arc<IdentityContext>,
}

impl Bootstrap {
    pub(crate) fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }

    /// Creates an admin and mails the invite. Answers the link instead when mail is not delivered.
    /// Running it again for an admin who has no password yet makes a new link.
    ///
    /// # Errors
    /// The address is invalid or belongs to someone who already has access, or the mail cannot be sent.
    pub async fn run(&self, email: &str) -> Result<Option<String>, AppError> {
        let context = &self.context;
        let email = email.trim().to_lowercase();
        if !is_address(&email) {
            return Err(AppError::field("email"));
        }
        let now = context.clock.now();
        let mut tx = context.db.begin_write().await?;
        let id = match users::find_by_email(&mut *tx, &email).await? {
            Some(user) if user.is_protected && !user.has_password => user.id,
            Some(_) => return Err(ErrorCode::Conflict.into()),
            None => {
                let id = new_id();
                let role_id = roles::protected_id(&mut tx).await?;
                users::insert(&mut tx, &id, &email, "Admin", &role_id, now).await?;
                id
            }
        };
        let link = context.create_link(&mut tx, &id, TokenKind::Invite).await?;
        let entry = AuditEntry {
            actor_id: None,
            action: "user.bootstrapped",
            subject_id: &id,
            details: json!({}),
        };
        audit::record(&mut tx, now, entry).await?;
        tx.commit().await?;
        if !context.mailer.delivers() {
            return Ok(Some(link));
        }
        let mail = compose(&context.app, TokenKind::Invite, &email, &link, &context.config);
        context.mailer.send(mail).await.map_err(AppError::internal)?;
        Ok(None)
    }
}
