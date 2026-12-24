//! Mails and clean-up.

use std::sync::Arc;

use async_trait::async_trait;
use itsuport_core::config::{AppInfoConfig, AuthConfig};
use itsuport_core::jobs::{Job, JobContext, JobError, NoPayload};
use itsuport_core::mail::{Mail, MailError};
use serde::{Deserialize, Serialize};

use crate::dto::UserState;
use crate::repository::tokens::{self, TokenKind};
use crate::repository::{sessions, users};
use crate::service::IdentityContext;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailPayload {
    pub user_id: String,
    pub kind: TokenKind,
}

impl EmailPayload {
    /// One waiting mail of each kind per user is enough.
    pub fn unique_key(&self) -> String {
        format!("email:{:?}:{}", self.kind, self.user_id)
    }
}

/// Sends an invite or reset mail. Each run makes a new link, because only the hash of the old one is stored.
#[derive(Debug)]
pub struct EmailSend {
    context: Arc<IdentityContext>,
}

impl EmailSend {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }
}

#[async_trait]
impl Job for EmailSend {
    const KIND: &'static str = "email_send";
    type Payload = EmailPayload;

    async fn run(&self, _job: &JobContext, payload: EmailPayload) -> Result<(), JobError> {
        let context = &self.context;
        let user = users::find(context.db.reader(), &payload.user_id).await?;
        let Some(user) = user.filter(|user| user.state == UserState::Active) else {
            return Ok(());
        };
        if payload.kind == TokenKind::Invite && user.has_password {
            return Ok(());
        }
        let mut tx = context.db.begin_write().await?;
        let link = context.create_link(&mut tx, &user.id, payload.kind).await?;
        tx.commit().await?;
        let mail = compose(&context.app, payload.kind, &user.email, &link, &context.config);
        context.mailer.send(mail).await.map_err(|error| match error {
            MailError::Unavailable(_) => JobError::retry(error),
            MailError::Refused(_) => JobError::fail(error),
        })
    }
}

/// The mail for a link. Mails are in English.
pub fn compose(app: &AppInfoConfig, kind: TokenKind, to: &str, link: &str, config: &AuthConfig) -> Mail {
    let name = &app.organization_name;
    let (subject, text) = match kind {
        TokenKind::Invite => (
            format!("Your invitation to {name} support"),
            format!(
                "Hello,\n\nYou have been invited to {name} support, where you can report technical problems.\n\n\
                 Choose your password here:\n{link}\n\nThe link works once and expires in {} hours.\n",
                config.invite_ttl_hours
            ),
        ),
        TokenKind::Reset => (
            format!("Reset your {name} support password"),
            format!(
                "Hello,\n\nChoose a new password here:\n{link}\n\nThe link works once and expires in {} minutes. \
                 If you did not ask for it, ignore this mail.\n",
                config.reset_ttl_minutes
            ),
        ),
    };
    Mail {
        to: to.to_owned(),
        subject,
        text,
    }
}

#[derive(Debug)]
pub struct SessionCleanup {
    context: Arc<IdentityContext>,
}

impl SessionCleanup {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }
}

#[async_trait]
impl Job for SessionCleanup {
    const KIND: &'static str = "session_cleanup";
    type Payload = NoPayload;

    async fn run(&self, _job: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        let now = self.context.clock.now();
        let mut tx = self.context.db.begin_write().await?;
        sessions::delete_ended(&mut tx, now, self.context.idle_since(now)).await?;
        Ok(tx.commit().await?)
    }
}

#[derive(Debug)]
pub struct TokenCleanup {
    context: Arc<IdentityContext>,
}

impl TokenCleanup {
    pub fn new(context: Arc<IdentityContext>) -> Self {
        Self { context }
    }
}

#[async_trait]
impl Job for TokenCleanup {
    const KIND: &'static str = "token_cleanup";
    type Payload = NoPayload;

    async fn run(&self, _job: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        let mut tx = self.context.db.begin_write().await?;
        tokens::delete_expired(&mut tx, self.context.clock.now()).await?;
        Ok(tx.commit().await?)
    }
}
