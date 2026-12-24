//! Commands of `helpdesk.v1`, from the client (rules/B05, product plan §7).

use itsuport_core::auth::Permission;
use itsuport_core::error::{AppError, ErrorCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::permissions::{REPORT_CREATE, REPORT_VIEW_OWN};

pub(super) const VERSION: u8 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct MessageSend {
    pub text: String,
    pub attachment_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct TicketAction {
    pub ticket_id: String,
    /// The revision the client saw.
    #[ts(type = "number")]
    pub revision: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", content = "data")]
pub enum ClientCommand {
    /// The first command of each connection. 0 replays everything.
    #[serde(rename = "session.resume")]
    #[ts(type = "{ last_seq: number }")]
    SessionResume(SessionResume),
    #[serde(rename = "message.send")]
    MessageSend(MessageSend),
    #[serde(rename = "generation.cancel")]
    GenerationCancel(GenerationCancel),
    /// Tries again after a failed or cancelled generation.
    #[serde(rename = "generation.retry")]
    GenerationRetry(GenerationRetry),
    #[serde(rename = "ticket.confirm")]
    TicketConfirm(TicketAction),
    #[serde(rename = "ticket.resolve")]
    TicketResolve(TicketAction),
    #[serde(rename = "ticket.reopen")]
    TicketReopen(TicketAction),
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct SessionResume {
    #[ts(type = "number")]
    pub last_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct GenerationCancel {
    pub generation_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct GenerationRetry {}

impl ClientCommand {
    /// The permission of a command, besides owning the conversation.
    pub fn permission(&self) -> Permission {
        match self {
            Self::TicketConfirm(_) => REPORT_CREATE,
            // Adding information to an own report needs no more than seeing it (product plan §5).
            Self::SessionResume(_)
            | Self::MessageSend(_)
            | Self::GenerationCancel(_)
            | Self::GenerationRetry(_)
            | Self::TicketResolve(_)
            | Self::TicketReopen(_) => REPORT_VIEW_OWN,
        }
    }
}

/// Every command with an example payload and its permission, for the RBAC matrix test.
#[must_use]
pub fn command_permissions() -> Vec<(Value, Permission)> {
    let action = || TicketAction {
        ticket_id: "unknown".to_owned(),
        revision: 1,
    };
    [
        ClientCommand::MessageSend(MessageSend {
            text: "Hello".to_owned(),
            attachment_ids: Vec::new(),
        }),
        ClientCommand::GenerationCancel(GenerationCancel {
            generation_id: "unknown".to_owned(),
        }),
        ClientCommand::GenerationRetry(GenerationRetry {}),
        ClientCommand::TicketConfirm(action()),
        ClientCommand::TicketResolve(action()),
        ClientCommand::TicketReopen(action()),
    ]
    .into_iter()
    .map(|command| (json!(command), command.permission()))
    .collect()
}

/// A frame from the client. Every command except `session.resume` needs a new UUID as `id`; a retry repeats it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(optional_fields)]
pub struct ClientFrame {
    #[ts(type = "1")]
    pub v: u8,
    pub id: Option<String>,
    #[serde(flatten)]
    pub command: ClientCommand,
}

/// The envelope as it arrives. `serde(flatten)` could not refuse unknown keys.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFrame {
    v: u8,
    r#type: String,
    id: Option<String>,
    data: Value,
}

impl ClientFrame {
    /// Reads a frame. The error carries the id when it could be read.
    pub fn parse(text: &str) -> Result<Self, (Option<String>, AppError)> {
        let invalid = || AppError::from(ErrorCode::InvalidPayload);
        let raw: RawFrame = serde_json::from_str(text).map_err(|_| (None, invalid()))?;
        if raw.v != VERSION {
            return Err((raw.id, AppError::field("v")));
        }
        match serde_json::from_value(json!({ "type": raw.r#type, "data": raw.data })) {
            Ok(command) => Ok(Self {
                v: raw.v,
                id: raw.id,
                command,
            }),
            Err(_) => Err((raw.id, invalid())),
        }
    }
}
