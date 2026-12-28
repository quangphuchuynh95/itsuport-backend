//! What clients read.

use itsuport_core::clock::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::{ActorKind, ResolutionOutcome, TicketContent, TicketStatus};

/// What the list and the detail share. Names stand next to the ids of [`TicketContent`].
#[derive(Debug, Clone, Serialize, TS)]
pub struct TicketHeader {
    pub id: String,
    pub reference: String,
    pub conversation_id: String,
    pub status: TicketStatus,
    pub resolution_outcome: ResolutionOutcome,
    pub project_id: String,
    pub project_name: String,
    pub reporter_id: String,
    pub reporter_name: String,
    pub area_name: Option<String>,
    pub category_name: Option<String>,
    pub priority_name: Option<String>,
    pub is_urgent: bool,
    /// Taken off the board and the list. Only for `closed`.
    pub archived: bool,
    #[ts(type = "number")]
    pub revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A row of the list, a card of the board and an entry of the reporter's own list.
#[derive(Debug, Clone, Serialize, TS)]
pub struct TicketSummary {
    #[serde(flatten)]
    pub header: TicketHeader,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Ticket {
    #[serde(flatten)]
    pub header: TicketHeader,
    #[serde(flatten)]
    pub content: TicketContent,
    pub reporter_email: String,
    /// Fields that a person set and the AI leaves alone.
    pub locked_fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct BoardColumn {
    pub status: TicketStatus,
    pub items: Vec<TicketSummary>,
    /// More cards: `GET /tickets?status=<status>&sort=updated_at&order=desc&cursor=<this>` and the same filters.
    pub next_cursor: Option<String>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct TicketBoard {
    pub columns: Vec<BoardColumn>,
}

/// How many tickets were archived.
#[derive(Debug, Clone, Serialize, TS)]
pub struct ArchivedCount {
    pub archived: u32,
}

/// The old and the new value of a field: a string, a list of strings or null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FieldChange {
    pub field: String,
    #[ts(type = "string | string[] | null")]
    pub from: Value,
    #[ts(type = "string | string[] | null")]
    pub to: Value,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct ActivityActor {
    pub kind: ActorKind,
    /// The name of a handler or reporter.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct TicketActivity {
    pub id: String,
    pub actor: ActivityActor,
    /// `created`, `submitted`, `status_changed`, `fields_edited`, `details_updated`, `attachments_added`,
    /// `archived` or `restored`.
    pub action: String,
    /// References to taxonomy entries are shown by name.
    pub changes: Vec<FieldChange>,
    pub created_at: Timestamp,
}
