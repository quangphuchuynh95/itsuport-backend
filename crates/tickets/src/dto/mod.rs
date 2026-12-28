//! Wire shapes of tickets.

mod content;
mod query;
mod views;

use serde::{Deserialize, Serialize};
use sqlx::Type;
use ts_rs::TS;

pub use content::{TicketContent, TicketUpdate, fit_list, fit_text, limits};
pub use query::{BoardQuery, ReporterQuery, SortOrder, TicketFilter, TicketQuery, TicketSort};
pub use views::{
    ActivityActor, ArchivedCount, BoardColumn, FieldChange, Ticket, TicketActivity, TicketBoard, TicketHeader,
    TicketSummary,
};

/// The lifecycle of a ticket (product plan §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum TicketStatus {
    Collecting,
    Open,
    InProgress,
    Resolved,
    Closed,
}

impl TicketStatus {
    /// The columns of the board, in order.
    pub const BOARD: [Self; 4] = [Self::Open, Self::InProgress, Self::Resolved, Self::Closed];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum ResolutionOutcome {
    Unknown,
    WorkaroundConfirmed,
    RequiresTeam,
    ResolvedByReporter,
    ResolvedByTeam,
}

/// Who changed a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum ActorKind {
    Handler,
    Reporter,
    Ai,
    System,
}

/// Moves a ticket to another status.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct StatusChange {
    pub to: TicketStatus,
    /// The revision the client saw.
    #[ts(type = "number")]
    pub revision: i64,
}

/// Archives a closed ticket or restores it.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ArchiveChange {
    pub archived: bool,
    /// The revision the client saw.
    #[ts(type = "number")]
    pub revision: i64,
}
