use itsuport_attachments::Attachment;
use itsuport_core::clock::Timestamp;
use itsuport_core::page::Page;
use itsuport_tickets::Ticket;
use serde::{Deserialize, Serialize};
use sqlx::Type;
use ts_rs::TS;

use super::{FailureCode, GenerationRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum MessageRole {
    Employee,
    Assistant,
}

/// A question of the assistant that the employee can answer by choosing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub text: String,
    /// Likely answers. Free text is always possible; without options it is the only way.
    pub options: Vec<String>,
    /// More than one option can be true.
    pub multiple: bool,
}

/// A committed message.
#[expect(clippy::struct_field_names, reason = "the protocol names its ids in full")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Message {
    pub message_id: String,
    /// The generation that wrote an assistant message.
    pub generation_id: Option<String>,
    pub role: MessageRole,
    /// Markdown from the assistant, plain text from the employee.
    pub text: String,
    /// What the assistant asks with it. The text does not repeat them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub questions: Option<Vec<Question>>,
    pub attachments: Vec<Attachment>,
    pub created_at: Timestamp,
}

/// Starts a report.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct NewConversation {
    /// An active project of the caller.
    pub project_id: String,
    pub area_id: Option<String>,
}

#[derive(Debug, Serialize, TS)]
pub struct ConversationCreated {
    pub id: String,
}

/// The state of a conversation at `latest_seq` or a little later.
#[derive(Debug, Serialize, TS)]
pub struct Conversation {
    pub id: String,
    /// Pass it to `session.resume`.
    #[ts(type = "number")]
    pub latest_seq: i64,
    /// When the chat stops taking messages. For display; the backend decides.
    pub closes_at: Timestamp,
    pub is_closed: bool,
    /// Absent before the first message.
    pub ticket: Option<Ticket>,
    /// Newest first.
    pub messages: Page<Message>,
    /// The AI is working on this.
    pub active_generation: Option<GenerationRef>,
    /// The newest message has no answer, because of this.
    pub last_failure: Option<FailureCode>,
}
