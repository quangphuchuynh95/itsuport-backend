//! What the AI does in a turn: it proposes ticket fields, then writes the reply.

use std::time::Instant;

use axum::body::Bytes;
use futures_util::TryStreamExt;
use itsuport_attachments::Attachment;
use itsuport_core::error::AppError;
use itsuport_integrations::ai::{AiError, Part, Prompt};
use itsuport_taxonomy::TaxonomyKind;
use itsuport_tickets::{Ticket, TicketProposal};
use serde_json::Value;

use super::extraction::{Choices, Extraction, NextStep, Scope, schema};
use super::plan::Plan;
use super::prompt::{HistoryMessage, extraction_prompt, refusal, reply_prompt};
use super::questions::as_text;
use crate::dto::{FailureCode, GenerationRef, MessageDelta, MessageRole, Question};
use crate::repository::messages;
use crate::service::ChatServices;

/// Larger images are named but not sent; providers refuse them.
const MAX_IMAGE_BYTES: i64 = 3_500_000;
/// Longest stored reply.
const MAX_REPLY_CHARS: usize = 20_000;

/// Why a turn has no reply.
#[derive(Debug, thiserror::Error)]
pub enum TurnError {
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error(transparent)]
    App(#[from] AppError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl TurnError {
    /// What the employee is told.
    pub fn code(&self) -> FailureCode {
        match self {
            Self::Ai(AiError::Unavailable(_) | AiError::RateLimited) => FailureCode::AiUnavailable,
            Self::Ai(AiError::Declined) => FailureCode::AiDeclined,
            _ => FailureCode::AiFailed,
        }
    }
}

/// What a turn gives to commit.
#[derive(Debug, Default)]
pub(super) struct Answer {
    pub text: String,
    pub questions: Vec<Question>,
    /// The report has what the team needs.
    pub submit: bool,
}

/// The messages for the AI, and the texts of all questions in them.
type History = (Vec<HistoryMessage>, Vec<String>);

impl ChatServices {
    /// Both calls to the AI. The proposal is stored at once, so it survives a failed reply. What is off topic gets a
    /// fixed text instead of the second call (rules/B07 §6).
    pub(super) async fn answer(&self, conversation_id: &str, generation: &GenerationRef) -> Result<Answer, TurnError> {
        let context = &self.context;
        let app = &context.config.app;
        let ticket = self.ticket(conversation_id).await?;
        let project = context.projects.get(&ticket.header.project_id).await?;
        let project_id = Some(project.summary.id.as_str());
        let taxonomy = &context.taxonomy;
        let choices = Choices {
            areas: taxonomy.list(TaxonomyKind::Areas, project_id, true).await?,
            categories: taxonomy.list(TaxonomyKind::Categories, None, true).await?,
            priorities: taxonomy.list(TaxonomyKind::Priorities, None, true).await?,
        };
        let (history, asked) = self.history(conversation_id).await?;

        let prompt = extraction_prompt(app, &project, &choices, history.clone(), &ticket);
        let extraction = self.extract(&prompt, &schema(&choices)).await?;
        if let Some(extraction) = &extraction {
            self.propose(conversation_id, extraction.proposal(&ticket.content))
                .await?;
            if extraction.scope == Scope::OffTopic {
                metrics::counter!("ai_off_topic_total").increment(1);
                return Ok(Answer {
                    text: refusal(extraction.reply_language).to_owned(),
                    ..Answer::default()
                });
            }
        } else {
            tracing::warn!(generation_id = %generation.generation_id, "the AI gave no usable ticket fields");
        }

        let ticket = self.ticket(conversation_id).await?;
        let question = format!("{} {}", ticket.content.title, ticket.content.description);
        let passages = context
            .knowledge
            .search(&project.summary.key, &question, context.config.knowledge.max_passages)
            .await?;
        let plan = extraction.map(|extraction| Plan::new(&extraction, asked.iter().map(String::as_str)));
        let prompt = reply_prompt(app, &project, &choices, history, &ticket, plan.as_ref(), &passages);
        let started = Instant::now();
        let text = self.stream_reply(conversation_id, generation, &prompt).await?;
        metrics::histogram!("ai_call_seconds", "call" => "reply").record(started.elapsed());
        Ok(Answer {
            text,
            submit: plan.as_ref().is_some_and(|plan| plan.next_step == NextStep::Submit),
            questions: plan.map(|plan| plan.questions).unwrap_or_default(),
        })
    }

    /// `None` when the answer does not fit the schema.
    async fn extract(&self, prompt: &Prompt, schema: &Value) -> Result<Option<Extraction>, TurnError> {
        let started = Instant::now();
        let extracted = self.context.ai.extract(prompt, schema).await;
        metrics::histogram!("ai_call_seconds", "call" => "extract").record(started.elapsed());
        match extracted {
            Ok(value) => Ok(serde_json::from_value(value).ok()),
            // The reply can still help, and the next turn extracts again.
            Err(AiError::BadAnswer(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    async fn propose(&self, conversation_id: &str, proposal: TicketProposal) -> Result<(), AppError> {
        let context = &self.context;
        let mut tx = context.db.begin_write().await?;
        let event = context
            .tickets
            .apply_proposal(&mut tx, conversation_id, proposal)
            .await?;
        tx.commit().await?;
        if let Some(event) = &event {
            context.tickets.committed(event);
        }
        Ok(())
    }

    async fn stream_reply(
        &self,
        conversation_id: &str,
        generation: &GenerationRef,
        prompt: &Prompt,
    ) -> Result<String, TurnError> {
        let mut stream = self.context.ai.stream_text(prompt).await?;
        let mut text = String::new();
        let mut index = 0;
        while let Some(piece) = stream.try_next().await? {
            text.push_str(&piece);
            let delta = MessageDelta {
                generation_id: generation.generation_id.clone(),
                message_id: generation.message_id.clone(),
                index,
                text: piece,
            };
            self.context.hub.delta(conversation_id, delta);
            index += 1;
        }
        let text: String = text.trim().chars().take(MAX_REPLY_CHARS).collect();
        if text.is_empty() {
            return Err(AiError::BadAnswer("empty reply".to_owned()).into());
        }
        Ok(text)
    }

    async fn ticket(&self, conversation_id: &str) -> Result<Ticket, AppError> {
        let ticket = self.context.tickets.of_conversation(conversation_id).await?;
        ticket.ok_or_else(|| AppError::internal("the conversation has no ticket"))
    }

    /// The newest messages in order, with the files the AI may read.
    async fn history(&self, conversation_id: &str) -> Result<History, AppError> {
        let config = &self.context.config.ai;
        let rows = messages::newest(
            self.context.db.reader(),
            conversation_id,
            None,
            config.max_history_messages,
        );
        let rows = rows.await?;
        let mut files = self.files(conversation_id).await?;
        let mut images = 0;
        let mut history = Vec::with_capacity(rows.len());
        let mut asked = Vec::new();
        // Newest first, so that the newest images get the places.
        for row in rows {
            let mut text = row.text;
            if let Some(questions) = row.questions.filter(|_| row.role == MessageRole::Assistant) {
                text = format!("{text}\n\n{}", as_text(&questions));
                asked.extend(questions.0.into_iter().map(|question| question.text));
            }
            let mut parts = Vec::new();
            for file in files.remove(&row.id).unwrap_or_default() {
                parts.push(self.file_part(&file, &mut images).await?);
            }
            history.push(HistoryMessage {
                role: row.role,
                text,
                files: parts,
            });
        }
        history.reverse();
        Ok((history, asked))
    }

    /// A file as the AI sees it: the image, the beginning of a log, or only its name.
    async fn file_part(&self, file: &Attachment, images: &mut usize) -> Result<Part, AppError> {
        let config = &self.context.config.ai;
        let too_many = file.is_image() && (*images >= config.max_images || file.size_bytes > MAX_IMAGE_BYTES);
        if !config.send_attachments || too_many {
            return Ok(Part::Text(format!("[Attached file, not shown: {}]", file.file_name)));
        }
        let limit = if file.is_image() {
            usize::MAX
        } else {
            config.max_attachment_text_bytes
        };
        let content = self.read_file(&file.id, limit).await?;
        if file.is_image() {
            *images += 1;
            return Ok(Part::Image {
                content_type: file.content_type.clone(),
                content: Bytes::from(content),
            });
        }
        let text = String::from_utf8_lossy(&content);
        Ok(Part::Text(format!("[Attached file: {}]\n{text}", file.file_name)))
    }

    async fn read_file(&self, id: &str, limit: usize) -> Result<Vec<u8>, AppError> {
        let mut stream = self.context.attachments.content(id).await?;
        let mut content = Vec::new();
        while let Some(chunk) = stream.try_next().await.map_err(AppError::internal)? {
            content.extend_from_slice(&chunk);
            if content.len() >= limit {
                content.truncate(limit);
                break;
            }
        }
        Ok(content)
    }
}
