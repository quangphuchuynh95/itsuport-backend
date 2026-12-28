//! WebSocket commands. Each one runs in a single write transaction with its receipt (rules/B05 §4).

use std::collections::BTreeSet;
use std::fmt::Write;

use itsuport_attachments::Attachment;
use itsuport_core::auth::CurrentUser;
use itsuport_core::db::new_id;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::Problems;
use itsuport_core::jobs::EnqueueOptions;
use itsuport_core::rate_limit::Bucket;
use itsuport_tickets::{NewTicket, ReporterAction, TicketChanged, fit_text, limits};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

use super::ChatServices;
use crate::dto::{ClientCommand, Message, MessageRole, MessageSend, ServerEvent, TicketAction};
use crate::jobs::{AiGeneration, GenerationPayload};
use crate::repository::conversations::{self, ConversationRow};
use crate::repository::{events, generations, messages};

const MAX_ATTACHMENTS: usize = 10;

/// Command ids are UUIDs, so that nobody can store long texts as ids.
fn check_id(id: Option<&str>) -> Result<&str, AppError> {
    id.filter(|id| uuid::Uuid::try_parse(id).is_ok())
        .ok_or_else(|| AppError::field("id"))
}

fn payload_hash(command: &ClientCommand) -> Result<String, AppError> {
    let json = serde_json::to_vec(command).map_err(AppError::internal)?;
    Ok(Sha256::digest(&json).iter().fold(String::new(), |mut hex, byte| {
        // Writing to a string cannot fail.
        let _ = write!(hex, "{byte:02x}");
        hex
    }))
}

/// The first line of the first message, until the AI finds a better title.
fn first_title(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    fit_text(line, limits::TITLE.min(120))
}

impl ChatServices {
    /// Runs a command of the owner and answers the committed sequence. A repeated one changes nothing.
    ///
    /// # Errors
    /// See each command. Nothing is stored then.
    pub(crate) async fn execute(
        &self,
        caller: &CurrentUser,
        conversation_id: &str,
        command_id: Option<&str>,
        command: ClientCommand,
    ) -> Result<i64, AppError> {
        let context = &self.context;
        if !caller.can(command.permission()) {
            return Err(ErrorCode::Forbidden.into());
        }
        let command_id = check_id(command_id)?;
        context.limiter.check(Bucket::Message, &caller.id)?;
        let hash = payload_hash(&command)?;
        let mut tx = context.db.begin_write().await?;
        let conversation = context.gate.owned(&mut *tx, conversation_id, caller).await?;
        if let Some((known, seq)) = events::receipt(&mut tx, conversation_id, command_id).await? {
            return if known == hash {
                Ok(seq)
            } else {
                Err(ErrorCode::IdempotencyConflict.into())
            };
        }
        let mut cancelled = None;
        let ticket_event = match command {
            // Handled by the socket, before any other command.
            ClientCommand::SessionResume(_) => return Err(ErrorCode::InvalidPayload.into()),
            ClientCommand::MessageSend(message) => self.send_message(&mut tx, &conversation, message).await?,
            ClientCommand::GenerationCancel(target) => {
                if !generations::request_cancel(&mut tx, conversation_id, &target.generation_id).await? {
                    return Err(ErrorCode::Conflict.into());
                }
                cancelled = Some(target.generation_id);
                None
            }
            ClientCommand::GenerationRetry(_) => {
                self.retry(&mut tx, &conversation).await?;
                None
            }
            ClientCommand::TicketConfirm(action) => {
                self.act(&mut tx, &conversation, action, ReporterAction::Confirm)
                    .await?
            }
            ClientCommand::TicketResolve(action) => {
                self.act(&mut tx, &conversation, action, ReporterAction::Resolve)
                    .await?
            }
            ClientCommand::TicketReopen(action) => {
                self.act(&mut tx, &conversation, action, ReporterAction::Reopen).await?
            }
        };
        let now = context.clock.now();
        let seq = events::insert_receipt(&mut tx, conversation_id, command_id, &hash, now).await?;
        tx.commit().await?;
        if let Some(event) = &ticket_event {
            context.tickets.committed(event);
        }
        context.hub.committed(conversation_id);
        if let Some(id) = cancelled {
            context.hub.cancel_generation(&id);
        }
        Ok(seq)
    }

    async fn act(
        &self,
        tx: &mut SqliteConnection,
        conversation: &ConversationRow,
        action: TicketAction,
        kind: ReporterAction,
    ) -> Result<Option<TicketChanged>, AppError> {
        let tickets = &self.context.tickets;
        let owner = &conversation.owner_id;
        let event = tickets
            .act_as_reporter(tx, owner, &action.ticket_id, action.revision, kind)
            .await?;
        // The caller may own several conversations; the command belongs to this one.
        if event
            .as_ref()
            .is_some_and(|event| event.conversation_id != conversation.id)
        {
            return Err(ErrorCode::NotFound.into());
        }
        Ok(event)
    }

    /// Lets the AI try again when the newest message has no answer.
    async fn retry(&self, tx: &mut SqliteConnection, conversation: &ConversationRow) -> Result<(), AppError> {
        self.context.gate.check_open(conversation)?;
        let latest = generations::latest(&mut *tx, &conversation.id).await?;
        if latest.is_none_or(|latest| latest.is_active() || latest.failure_code.is_none()) {
            return Err(ErrorCode::Conflict.into());
        }
        self.queue_generation(tx, &conversation.id).await
    }

    /// Queues the AI's turn. One waiting turn answers every message that is there when it starts.
    pub(super) async fn queue_generation(
        &self,
        tx: &mut SqliteConnection,
        conversation_id: &str,
    ) -> Result<(), AppError> {
        let payload = GenerationPayload {
            conversation_id: conversation_id.to_owned(),
        };
        let options = EnqueueOptions::unique(format!("ai:{conversation_id}"));
        self.context.jobs.enqueue::<AiGeneration>(tx, &payload, options).await?;
        Ok(())
    }

    async fn send_message(
        &self,
        tx: &mut SqliteConnection,
        conversation: &ConversationRow,
        request: MessageSend,
    ) -> Result<Option<TicketChanged>, AppError> {
        let context = &self.context;
        context.gate.check_open(conversation)?;
        let text = request.text.trim().to_owned();
        let ids = request.attachment_ids;
        let is_empty = text.is_empty() && ids.is_empty();
        let unique = ids.iter().collect::<BTreeSet<_>>().len() == ids.len();
        Problems::new()
            .require(
                !is_empty && text.chars().count() <= context.config.chat.max_message_chars,
                "text",
            )
            .require(unique && ids.len() <= MAX_ATTACHMENTS, "attachment_ids")
            .finish()?;
        let now = context.clock.now();
        let seq = events::next_seq(&mut *tx, &conversation.id).await?;
        let mut message = Message {
            message_id: new_id(),
            generation_id: None,
            role: MessageRole::Employee,
            text,
            questions: None,
            attachments: Vec::new(),
            created_at: now,
        };
        messages::insert(&mut *tx, &conversation.id, seq, &message).await?;
        let owner = &conversation.owner_id;
        let files = context
            .attachments
            .attach(&mut *tx, &ids, &conversation.id, owner, &message.message_id)
            .await?;
        message.attachments.clone_from(&files);
        let event = ServerEvent::MessageCreated(message.clone());
        events::insert(&mut *tx, &conversation.id, seq, &event, now).await?;
        conversations::touch(&mut *tx, &conversation.id, now).await?;
        let created = self.create_ticket(&mut *tx, conversation, &message).await?;
        if !files.is_empty() {
            let names = files.into_iter().map(|file| file.file_name).collect();
            context
                .tickets
                .note_attachments(&mut *tx, &conversation.id, owner, names)
                .await?;
        }
        self.queue_generation(tx, &conversation.id).await?;
        Ok(created)
    }

    /// Creates the ticket with the first message, so that a report exists even when the AI does not answer.
    async fn create_ticket(
        &self,
        tx: &mut SqliteConnection,
        conversation: &ConversationRow,
        message: &Message,
    ) -> Result<Option<TicketChanged>, AppError> {
        // The message of this command already has the next number.
        if conversation.latest_seq > 0 {
            return Ok(None);
        }
        let description = if message.text.is_empty() {
            let names: Vec<&str> = message
                .attachments
                .iter()
                .map(|file: &Attachment| file.file_name.as_str())
                .collect();
            names.join(", ")
        } else {
            message.text.clone()
        };
        let new = NewTicket {
            conversation_id: &conversation.id,
            project_id: &conversation.project_id,
            reporter_id: &conversation.owner_id,
            area_id: conversation.area_id.clone(),
            title: first_title(&description),
            description: fit_text(&description, limits::TEXT),
        };
        self.context.tickets.create(tx, new).await.map(Some)
    }
}
