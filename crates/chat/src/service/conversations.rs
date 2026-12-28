//! Starting and reading conversations.

use std::collections::HashMap;

use itsuport_attachments::Attachment;
use itsuport_core::auth::CurrentUser;
use itsuport_core::db::new_id;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::ClientIp;
use itsuport_core::page::{self, Cursor, Page};
use itsuport_core::rate_limit::Bucket;
use itsuport_taxonomy::TaxonomyKind;
use itsuport_tickets::TicketSummary;

use super::ChatServices;
use crate::dto::{Conversation, Message, NewConversation};
use crate::repository::messages::{self, MessageRow};
use crate::repository::{conversations, events, generations};

const MAX_KEY: usize = 100;
/// Messages in a snapshot; older ones are loaded page by page.
const SNAPSHOT_MESSAGES: u32 = 50;

impl ChatServices {
    /// Starts a report, or answers the one that `key` already started.
    pub(crate) async fn create(
        &self,
        caller: &CurrentUser,
        ip: ClientIp,
        key: &str,
        request: NewConversation,
    ) -> Result<String, AppError> {
        let context = &self.context;
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(AppError::field("Idempotency-Key"));
        }
        context.limiter.check_both(Bucket::Report, &caller.id, ip)?;
        let mut tx = context.db.begin_write().await?;
        if let Some(existing) = conversations::find_by_key(&mut tx, &caller.id, key).await? {
            return if existing.project_id == request.project_id && existing.area_id == request.area_id {
                Ok(existing.id)
            } else {
                Err(ErrorCode::IdempotencyConflict.into())
            };
        }
        self.check_project(caller, &request.project_id).await?;
        if let Some(area_id) = &request.area_id {
            let (kind, project_id) = (TaxonomyKind::Areas, &request.project_id);
            let area = context.taxonomy.find_active(&mut tx, kind, project_id, area_id);
            area.await?.ok_or_else(|| AppError::field("area_id"))?;
        }
        let id = new_id();
        let now = context.clock.now();
        conversations::insert(&mut tx, &id, &caller.id, &request, key, now).await?;
        tx.commit().await?;
        Ok(id)
    }

    /// New reports need a project that the caller sees and that is active.
    async fn check_project(&self, caller: &CurrentUser, project_id: &str) -> Result<(), AppError> {
        let own = self.context.projects.list(caller).await?;
        if own.iter().any(|project| project.id == project_id && project.active) {
            Ok(())
        } else {
            Err(AppError::field("project_id"))
        }
    }

    pub(crate) async fn list_own(
        &self,
        caller: &CurrentUser,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<TicketSummary>, AppError> {
        self.context.tickets.list_own(caller, cursor, limit).await
    }

    pub(crate) async fn snapshot(&self, caller: &CurrentUser, id: &str) -> Result<Conversation, AppError> {
        let context = &self.context;
        // Read first: whatever is newer below is replayed after it, and clients apply it twice without harm.
        let row = context.gate.owned(context.db.reader(), id, caller).await?;
        let generation = generations::latest(context.db.reader(), id).await?;
        let last_failure = generation.as_ref().and_then(|generation| generation.failure_code);
        Ok(Conversation {
            latest_seq: row.latest_seq,
            closes_at: context.gate.closes_at(&row),
            is_closed: context.gate.is_closed(&row),
            ticket: context.tickets.of_conversation(id).await?,
            messages: self.messages(id, None, SNAPSHOT_MESSAGES).await?,
            active_generation: generation
                .filter(generations::GenerationRow::is_active)
                .map(|generation| generation.reference()),
            last_failure,
            id: row.id,
        })
    }

    /// Older messages of an own conversation, newest first.
    pub(crate) async fn own_messages(
        &self,
        caller: &CurrentUser,
        id: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<Message>, AppError> {
        self.context.gate.owned(self.context.db.reader(), id, caller).await?;
        self.messages(id, cursor, page::limit(limit)?).await
    }

    /// The conversation of a ticket, for handlers, newest first.
    pub(crate) async fn ticket_messages(
        &self,
        caller: &CurrentUser,
        ticket_id: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<Message>, AppError> {
        let ticket = self.context.tickets.get(caller, ticket_id).await?;
        self.messages(&ticket.header.conversation_id, cursor, page::limit(limit)?)
            .await
    }

    async fn messages(&self, id: &str, cursor: Option<&str>, limit: u32) -> Result<Page<Message>, AppError> {
        let before = cursor
            .map(|cursor| {
                let seq = Cursor::decode(cursor)?.key.parse();
                seq.map_err(|_| AppError::field("cursor"))
            })
            .transpose()?;
        let rows = messages::newest(self.context.db.reader(), id, before, limit + 1).await?;
        let page = Page::from_rows(rows, limit, |row| Cursor {
            key: row.seq.to_string(),
            id: String::new(),
        });
        let mut files = self.files(id).await?;
        Ok(page.map(|row| to_message(row, &mut files)))
    }

    /// The files of a conversation by message.
    pub(super) async fn files(&self, id: &str) -> Result<HashMap<String, Vec<Attachment>>, AppError> {
        let mut files: HashMap<String, Vec<Attachment>> = HashMap::new();
        for (message_id, file) in self.context.attachments.in_conversation(id).await? {
            files.entry(message_id).or_default().push(file);
        }
        Ok(files)
    }

    /// Frames of the durable events after `seq`, at most one batch.
    pub(crate) async fn events_after(&self, id: &str, seq: i64) -> Result<Vec<(i64, String)>, AppError> {
        const BATCH: u32 = 200;
        Ok(events::after(self.context.db.reader(), id, seq, BATCH).await?)
    }
}

fn to_message(row: MessageRow, files: &mut HashMap<String, Vec<Attachment>>) -> Message {
    Message {
        attachments: files.remove(&row.id).unwrap_or_default(),
        message_id: row.id,
        generation_id: row.generation_id,
        role: row.role,
        text: row.text,
        questions: row.questions.map(|questions| questions.0),
        created_at: row.created_at,
    }
}
