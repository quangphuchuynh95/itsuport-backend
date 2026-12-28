//! Who may write into a conversation, and until when (rules/B05 §7).

use std::sync::Arc;

use async_trait::async_trait;
use itsuport_attachments::ConversationAccess;
use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::{Clock, Timestamp};
use itsuport_core::config::ChatConfig;
use itsuport_core::db::Db;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_projects::ProjectServices;
use sqlx::SqliteExecutor;
use time::Duration;

use crate::repository::conversations::{self, ConversationRow};

#[derive(Debug, Clone)]
pub struct ConversationGate {
    db: Db,
    clock: Arc<dyn Clock>,
    projects: ProjectServices,
    close_after: Duration,
}

impl ConversationGate {
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>, projects: ProjectServices, config: &ChatConfig) -> Self {
        Self {
            db,
            clock,
            projects,
            close_after: Duration::days(config.close_after_days),
        }
    }

    pub(crate) fn closes_at(&self, conversation: &ConversationRow) -> Timestamp {
        conversation.last_message_at.plus(self.close_after)
    }

    pub(crate) fn is_closed(&self, conversation: &ConversationRow) -> bool {
        self.closes_at(conversation) <= self.clock.now()
    }

    pub(crate) fn check_open(&self, conversation: &ConversationRow) -> Result<(), AppError> {
        if self.is_closed(conversation) {
            return Err(ErrorCode::ChatClosed.into());
        }
        Ok(())
    }

    /// The conversation, if the caller owns it and still sees its project. Otherwise it does not exist for them.
    pub(crate) async fn owned(
        &self,
        executor: impl SqliteExecutor<'_>,
        id: &str,
        caller: &CurrentUser,
    ) -> Result<ConversationRow, AppError> {
        let row = conversations::find(executor, id).await?;
        let row = row.filter(|row| row.owner_id == caller.id).ok_or(ErrorCode::NotFound)?;
        self.check_scope(&row, caller).await?;
        Ok(row)
    }

    async fn check_scope(&self, row: &ConversationRow, caller: &CurrentUser) -> Result<(), AppError> {
        if self.projects.scope(caller).await?.contains(&row.project_id) {
            Ok(())
        } else {
            Err(ErrorCode::NotFound.into())
        }
    }
}

#[async_trait]
impl ConversationAccess for ConversationGate {
    async fn check_upload(&self, conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError> {
        let conversation = self.owned(self.db.reader(), conversation_id, caller).await?;
        self.check_open(&conversation)
    }

    async fn check_project(&self, conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError> {
        let row = conversations::find(self.db.reader(), conversation_id).await?;
        self.check_scope(&row.ok_or(ErrorCode::NotFound)?, caller).await
    }
}
