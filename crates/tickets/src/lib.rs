//! Tickets: lifecycle, field locks, activity, list and board (rules/B06).

mod dto;
mod events;
mod handlers;
mod permissions;
mod repository;
mod routes;
mod service;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::typescript::TsExport;

pub use dto::{
    ActorKind, ResolutionOutcome, Ticket, TicketContent, TicketHeader, TicketStatus, TicketSummary, fit_text, limits,
};
pub use events::TicketChanged;
pub use permissions::PERMISSIONS;
pub use service::{NewTicket, ReporterAction, TicketProposal, TicketServices};

#[must_use]
pub fn routes(services: TicketServices) -> GuardedRouter<()> {
    routes::routes().with_state(services)
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<Ticket>();
    export.add::<TicketSummary>();
    export.add::<dto::TicketBoard>();
    export.add::<dto::TicketActivity>();
    export.add::<dto::TicketUpdate>();
    export.add::<dto::StatusChange>();
    export.add::<dto::ArchiveChange>();
    export.add::<dto::ArchivedCount>();
    export.add::<dto::TicketSort>();
    export.add::<dto::SortOrder>();
    export.add::<itsuport_identity::UserName>();
}
