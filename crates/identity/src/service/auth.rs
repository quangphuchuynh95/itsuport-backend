//! Sign-in, sign-out and passwords.

use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::{CurrentUser, password, secret_token};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::ClientIp;
use itsuport_core::jobs::EnqueueOptions;
use itsuport_core::rate_limit::Bucket;
use serde_json::json;
use time::Duration;

use super::IdentityContext;
use crate::dto::{ForgotPasswordRequest, LoginRequest, Me, SetPasswordRequest, UserState};
use crate::events::AccessChanged;
use crate::jobs::{EmailPayload, EmailSend};
use crate::repository::tokens::{self, TokenKind};
use crate::repository::{sessions, users};

#[derive(Debug, Clone)]
pub struct AuthService {
    context: Arc<IdentityContext>,
}

impl AuthService {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }

    pub async fn me(&self, caller: &CurrentUser) -> Result<Me, AppError> {
        let user = users::find(self.context.db.reader(), &caller.id)
            .await?
            .ok_or(ErrorCode::Unauthorized)?;
        Ok(Me {
            id: user.id,
            email: user.email,
            display_name: user.display_name,
            role_name: user.role_name,
            permissions: caller.permissions.iter().cloned().collect(),
            is_admin: caller.is_admin,
            organization_name: self.context.app.organization_name.clone(),
        })
    }

    /// Checks the password and answers a new session token. Every failure looks the same.
    pub async fn login(&self, request: LoginRequest, ip: ClientIp) -> Result<String, AppError> {
        let context = &self.context;
        let email = request.email.trim().to_lowercase();
        context.limiter.check_both(Bucket::Login, &email, ip)?;
        let user = users::find_by_email(context.db.reader(), &email).await?;
        let stored = match &user {
            Some(user) => users::password_hash(context.db.reader(), &user.id).await?,
            None => None,
        };
        let matches = password::verify(request.password, stored).await?;
        let Some(user) = user.filter(|user| matches && user.state == UserState::Active) else {
            tracing::info!("sign-in refused");
            return Err(ErrorCode::Unauthorized.into());
        };
        let token = secret_token::generate();
        let now = context.clock.now();
        let end = now.plus(Duration::hours(context.config.session_absolute_hours));
        let mut tx = context.db.begin_write().await?;
        // The user may have been disabled while the password was checked.
        let current = users::find(&mut *tx, &user.id).await?;
        if current.is_none_or(|current| current.state != UserState::Active) {
            return Err(ErrorCode::Unauthorized.into());
        }
        sessions::insert(&mut tx, &user.id, &secret_token::sha256_hex(&token), now, end).await?;
        tx.commit().await?;
        Ok(token)
    }

    pub async fn logout(&self, caller: &CurrentUser) -> Result<(), AppError> {
        let mut tx = self.context.db.begin_write().await?;
        sessions::delete(&mut tx, &caller.session_id).await?;
        tx.commit().await?;
        self.context.access_changed.committed(&AccessChanged {
            user_ids: vec![caller.id.clone()],
        });
        Ok(())
    }

    /// Mails a reset link when the account exists. The caller cannot tell.
    pub async fn forgot_password(&self, request: ForgotPasswordRequest, ip: ClientIp) -> Result<(), AppError> {
        let context = &self.context;
        let email = request.email.trim().to_lowercase();
        context.limiter.check_both(Bucket::ForgotPassword, &email, ip)?;
        let user = users::find_by_email(context.db.reader(), &email).await?;
        let Some(user) = user.filter(|user| user.state == UserState::Active && user.has_password) else {
            return Ok(());
        };
        let mut tx = context.db.begin_write().await?;
        let payload = EmailPayload {
            user_id: user.id,
            kind: TokenKind::Reset,
        };
        let options = EnqueueOptions::unique(payload.unique_key());
        context.jobs.enqueue::<EmailSend>(&mut tx, &payload, options).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Sets the password with a mailed token and ends every session of the user.
    pub async fn set_password(
        &self,
        kind: TokenKind,
        request: SetPasswordRequest,
        ip: ClientIp,
    ) -> Result<(), AppError> {
        let context = &self.context;
        request.check()?;
        let token_hash = secret_token::sha256_hex(&request.token);
        context.limiter.check_both(Bucket::Token, &token_hash, ip)?;
        let password_hash = password::hash(request.password).await?;
        let now = context.clock.now();
        let mut tx = context.db.begin_write().await?;
        let user_id = tokens::consume(&mut tx, kind, &token_hash, now)
            .await?
            .ok_or_else(|| AppError::field("token"))?;
        users::set_password(&mut tx, &user_id, &password_hash, now).await?;
        sessions::delete_of_user(&mut tx, &user_id).await?;
        // A leftover link of the other kind must not work after this.
        for other in [TokenKind::Invite, TokenKind::Reset] {
            tokens::delete_of_user(&mut tx, &user_id, other).await?;
        }
        let entry = AuditEntry {
            actor_id: Some(&user_id),
            action: "user.password_set",
            subject_id: &user_id,
            details: json!({ "with": kind }),
        };
        audit::record(&mut tx, now, entry).await?;
        let event = AccessChanged {
            user_ids: vec![user_id.clone()],
        };
        context.access_changed.publish(&mut tx, &event).await?;
        tx.commit().await?;
        context.access_changed.committed(&event);
        Ok(())
    }
}
