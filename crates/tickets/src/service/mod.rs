//! Ticket rules. Every write goes through [`TicketServices::store`] (rules/B06 §2).

mod archive;
mod handle;
mod merge;
mod read;
mod transition;
mod write;

use std::sync::Arc;

use itsuport_core::clock::Clock;
use itsuport_core::db::Db;
use itsuport_core::events::Publisher;
use itsuport_identity::IdentityServices;
use itsuport_projects::ProjectServices;
use itsuport_taxonomy::TaxonomyServices;

use crate::events::TicketChanged;

pub use merge::TicketProposal;
pub use write::{NewTicket, ReporterAction};

/// The state of the ticket routes and the public API of the module.
///
/// Methods that take a transaction are for `chat`, which commits them together with the conversation and then
/// calls [`TicketServices::committed`].
#[derive(Debug, Clone)]
pub struct TicketServices {
    db: Db,
    clock: Arc<dyn Clock>,
    identity: IdentityServices,
    projects: ProjectServices,
    taxonomy: TaxonomyServices,
    changed: Publisher<TicketChanged>,
    /// `IT` in `IT-1042`.
    reference_prefix: String,
}

impl TicketServices {
    #[must_use]
    pub fn new(
        db: Db,
        clock: Arc<dyn Clock>,
        identity: IdentityServices,
        projects: ProjectServices,
        taxonomy: TaxonomyServices,
        changed: Publisher<TicketChanged>,
        reference_prefix: String,
    ) -> Self {
        Self {
            db,
            clock,
            identity,
            projects,
            taxonomy,
            changed,
            reference_prefix,
        }
    }

    /// Tells the subscribers that the transaction of a change has committed.
    pub fn committed(&self, event: &TicketChanged) {
        self.changed.committed(event);
    }
}

#[cfg(test)]
mod tests;
