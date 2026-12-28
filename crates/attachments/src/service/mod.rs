//! Upload, download and deletion rules (rules/B04).

mod content;

use std::fmt::{Debug, Write};
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Bytes;
use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::Clock;
use itsuport_core::config::AttachmentsConfig;
use itsuport_core::db::{Db, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::ClientIp;
use itsuport_core::rate_limit::{Bucket, RateLimiter};
use itsuport_core::storage::{self, ObjectStorage, ObjectStream};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;
use time::Duration;

use crate::dto::Attachment;
use crate::permissions::{REPORT_VIEW_OWN, TICKET_VIEW_ALL};
use crate::repository::{self, NewAttachment};

/// Objects deleted per run of the clean-up job.
const DELETE_BATCH: u32 = 500;

/// What this module needs to know about conversations, which live above it.
#[async_trait]
pub trait ConversationAccess: Send + Sync + Debug {
    /// # Errors
    /// `not_found` unless the caller owns the conversation, `chat_closed` when it takes no more files.
    async fn check_upload(&self, conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError>;

    /// # Errors
    /// `not_found` unless the caller may see the project of the conversation.
    async fn check_project(&self, conversation_id: &str, caller: &CurrentUser) -> Result<(), AppError>;
}

/// The state of the attachment routes and the public API of the module.
#[derive(Debug, Clone)]
pub struct AttachmentServices {
    db: Db,
    clock: Arc<dyn Clock>,
    storage: Arc<dyn ObjectStorage>,
    limiter: Arc<RateLimiter>,
    access: Arc<dyn ConversationAccess>,
    pub(crate) config: AttachmentsConfig,
}

impl AttachmentServices {
    #[must_use]
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        storage: Arc<dyn ObjectStorage>,
        limiter: Arc<RateLimiter>,
        access: Arc<dyn ConversationAccess>,
        config: AttachmentsConfig,
    ) -> Self {
        Self {
            db,
            clock,
            storage,
            limiter,
            access,
            config,
        }
    }

    pub(crate) async fn upload(
        &self,
        caller: &CurrentUser,
        ip: ClientIp,
        conversation_id: &str,
        file_name: &str,
        content: Bytes,
    ) -> Result<Attachment, AppError> {
        self.limiter.check_both(Bucket::Upload, &caller.id, ip)?;
        self.access.check_upload(conversation_id, caller).await?;
        if content.len() > self.config.max_upload_bytes {
            return Err(ErrorCode::PayloadTooLarge.into());
        }
        let content_type = content::detect(&content).ok_or_else(|| AppError::field("file"))?;
        let file = Attachment {
            id: new_id(),
            file_name: content::clean_name(file_name),
            content_type: content_type.to_owned(),
            size_bytes: i64::try_from(content.len()).map_err(AppError::internal)?,
        };
        let object_key = storage::new_key("attachments");
        let sha256 = Sha256::digest(&content).iter().fold(String::new(), |mut hex, byte| {
            // Writing to a string cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        // Recorded first, so that a crash cannot leave an object nobody knows about.
        let mut tx = self.db.begin_write().await?;
        let total = repository::total_size(&mut tx, conversation_id).await?;
        if total + file.size_bytes > self.config.max_conversation_bytes {
            return Err(ErrorCode::PayloadTooLarge.into());
        }
        let new = NewAttachment {
            file: &file,
            conversation_id,
            owner_id: &caller.id,
            object_key: &object_key,
            sha256: &sha256,
            now: self.clock.now(),
        };
        repository::insert_pending(&mut tx, new).await?;
        tx.commit().await?;

        let stored = self.storage.put(&object_key, content, content_type).await;
        let mut tx = self.db.begin_write().await?;
        if let Err(error) = stored {
            repository::finish_delete(&mut tx, &file.id).await?;
            tx.commit().await?;
            return Err(error.into());
        }
        if !repository::mark_stored(&mut tx, &file.id).await? {
            return Err(ErrorCode::TemporarilyUnavailable.into());
        }
        tx.commit().await?;
        Ok(file)
    }

    /// The file for its owner or for handlers, if the project is theirs. Anyone else learns nothing about it.
    pub(crate) async fn download(
        &self,
        caller: &CurrentUser,
        id: &str,
    ) -> Result<(Attachment, ObjectStream), AppError> {
        let row = repository::find(self.db.reader(), id)
            .await?
            .ok_or(ErrorCode::NotFound)?;
        let is_owner = row.owner_id == caller.id && caller.can(REPORT_VIEW_OWN);
        if !is_owner && !caller.can(TICKET_VIEW_ALL) {
            return Err(ErrorCode::NotFound.into());
        }
        self.access.check_project(&row.conversation_id, caller).await?;
        let stream = self.storage.get(&row.object_key).await?;
        Ok((row.file, stream))
    }

    /// Links uploads to the message that sends them, in its transaction.
    ///
    /// # Errors
    /// `invalid_payload` when one is unknown, someone else's or already used.
    pub async fn attach(
        &self,
        tx: &mut SqliteConnection,
        ids: &[String],
        conversation_id: &str,
        owner_id: &str,
        message_id: &str,
    ) -> Result<Vec<Attachment>, AppError> {
        let mut files = Vec::with_capacity(ids.len());
        for id in ids {
            let file = repository::attach(&mut *tx, id, conversation_id, owner_id, message_id).await?;
            files.push(file.ok_or_else(|| AppError::field("attachment_ids"))?);
        }
        Ok(files)
    }

    /// The files in a conversation, each with the id of its message.
    ///
    /// # Errors
    /// The query fails.
    pub async fn in_conversation(&self, conversation_id: &str) -> Result<Vec<(String, Attachment)>, AppError> {
        let rows = repository::used_in(self.db.reader(), conversation_id).await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| Some((row.message_id?, row.file)))
            .collect())
    }

    /// The content of a file, for server-side use. The caller has checked access.
    ///
    /// # Errors
    /// The file is gone or the storage fails.
    pub async fn content(&self, id: &str) -> Result<ObjectStream, AppError> {
        let row = repository::find(self.db.reader(), id)
            .await?
            .ok_or(ErrorCode::NotFound)?;
        Ok(self.storage.get(&row.object_key).await?)
    }

    /// Deletes every file of a conversation. The messages keep listing them.
    ///
    /// # Errors
    /// The storage fails. The clean-up job tries again.
    pub async fn delete_conversation_files(&self, conversation_id: &str) -> Result<(), AppError> {
        let mut tx = self.db.begin_write().await?;
        repository::mark_conversation(&mut tx, conversation_id).await?;
        tx.commit().await?;
        self.delete_marked().await
    }

    pub(crate) async fn clean_up(&self) -> Result<(), AppError> {
        let before = self
            .clock
            .now()
            .minus(Duration::hours(self.config.orphan_retention_hours));
        let mut tx = self.db.begin_write().await?;
        repository::mark_unused(&mut tx, before).await?;
        tx.commit().await?;
        self.delete_marked().await
    }

    async fn delete_marked(&self) -> Result<(), AppError> {
        for (id, object_key) in repository::deleting(self.db.reader(), DELETE_BATCH).await? {
            self.storage.delete(&object_key).await?;
            let mut tx = self.db.begin_write().await?;
            repository::finish_delete(&mut tx, &id).await?;
            tx.commit().await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
