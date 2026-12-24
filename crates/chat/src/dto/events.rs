//! Events of `helpdesk.v1`, from the server (rules/B05, product plan §7).

use itsuport_core::error::{AppError, ErrorCode};
use itsuport_tickets::TicketStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Type;
use ts_rs::TS;

use super::Message;
use super::commands::VERSION;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SessionReady {
    pub conversation_id: String,
    #[ts(type = "number")]
    pub latest_seq: i64,
}

/// The command is committed. It does not mean that the AI has answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Ack {
    pub accepted: bool,
    #[ts(type = "number")]
    pub committed_seq: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GenerationRef {
    pub generation_id: String,
    /// The message it will create.
    pub message_id: String,
}

/// A piece of text while it is written. Ignore it once the message is committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct MessageDelta {
    pub generation_id: String,
    pub message_id: String,
    pub index: u32,
    pub text: String,
}

/// Why the AI did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum FailureCode {
    /// Unreachable or overloaded. Trying again can help.
    AiUnavailable,
    /// The provider declined to answer this conversation.
    AiDeclined,
    /// Any other failure of the AI.
    AiFailed,
    /// The server stopped while the AI was writing.
    Interrupted,
    /// The employee stopped it.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct GenerationFailed {
    pub generation_id: String,
    pub code: FailureCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TicketEvent {
    pub ticket_id: String,
    pub reference: String,
    #[ts(type = "number")]
    pub revision: i64,
    pub status: TicketStatus,
    /// Empty in `ticket.created`.
    pub changed_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ProtocolError {
    pub code: ErrorCode,
    pub message: String,
    pub retryable: bool,
}

/// Events with a `seq` in their frame are durable and replayed; the others are not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "type", content = "data")]
pub enum ServerEvent {
    #[serde(rename = "session.ready")]
    SessionReady(SessionReady),
    /// The cursor is unknown here: load the snapshot and connect again.
    #[serde(rename = "session.reset_required")]
    SessionResetRequired(SessionReady),
    #[serde(rename = "ack")]
    Ack(Ack),
    #[serde(rename = "error")]
    Error(ProtocolError),
    #[serde(rename = "message.delta")]
    MessageDelta(MessageDelta),
    #[serde(rename = "message.created")]
    MessageCreated(Message),
    #[serde(rename = "generation.started")]
    GenerationStarted(GenerationRef),
    #[serde(rename = "generation.failed")]
    GenerationFailed(GenerationFailed),
    #[serde(rename = "generation.cancelled")]
    GenerationCancelled(GenerationRef),
    #[serde(rename = "ticket.created")]
    TicketCreated(TicketEvent),
    #[serde(rename = "ticket.updated")]
    TicketUpdated(TicketEvent),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(optional_fields)]
pub struct ServerFrame {
    #[ts(type = "1")]
    pub v: u8,
    /// Position of a durable event in the conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub seq: Option<i64>,
    /// The `id` of the command this answers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(flatten)]
    pub event: ServerEvent,
}

impl ServerFrame {
    pub fn transient(event: ServerEvent) -> Self {
        Self::reply(None, event)
    }

    pub fn reply(reply_to: Option<String>, event: ServerEvent) -> Self {
        Self {
            v: VERSION,
            seq: None,
            reply_to,
            event,
        }
    }

    pub fn error(reply_to: Option<String>, error: &AppError) -> Self {
        let code = error.code();
        let retryable = matches!(
            code,
            ErrorCode::RateLimited | ErrorCode::TemporarilyUnavailable | ErrorCode::InternalError
        );
        let error = ProtocolError {
            code,
            message: code.message().to_owned(),
            retryable,
        };
        Self::reply(reply_to, ServerEvent::Error(error))
    }

    /// A stored event as text. `event` is the JSON of a [`ServerEvent`].
    pub fn stored(seq: i64, event: &str) -> Result<String, serde_json::Error> {
        let mut frame: Value = serde_json::from_str(event)?;
        frame["v"] = json!(VERSION);
        frame["seq"] = json!(seq);
        Ok(frame.to_string())
    }
}
