//! The status table of the product plan §4, in one place.

use crate::dto::{ActorKind, ResolutionOutcome, TicketStatus};

/// The outcome after `actor` moves a ticket, or `None` when they may not.
pub fn transition(
    from: TicketStatus,
    to: TicketStatus,
    actor: ActorKind,
    current: ResolutionOutcome,
) -> Option<ResolutionOutcome> {
    use ActorKind::{Ai, Handler, Reporter, System};
    use ResolutionOutcome::{RequiresTeam, ResolvedByReporter, ResolvedByTeam, WorkaroundConfirmed};
    use TicketStatus::{Closed, Collecting, InProgress, Open, Resolved};
    match (from, to, actor) {
        (Collecting, Open, Reporter | Ai | System) | (Resolved, Open, Reporter | Handler) | (Closed, Open, Handler) => {
            Some(RequiresTeam)
        }
        (Collecting, Resolved, Reporter) => Some(WorkaroundConfirmed),
        (Open | InProgress, Resolved, Handler) => Some(ResolvedByTeam),
        (Open | InProgress, Resolved, Reporter) => Some(ResolvedByReporter),
        (Open, InProgress, Handler) | (InProgress, Open, Handler) | (Resolved, Closed, Handler) => Some(current),
        _ => None,
    }
}
