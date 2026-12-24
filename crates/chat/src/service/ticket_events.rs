//! Puts every ticket change into its conversation (rules/B06 §2).

use std::sync::Arc;

use async_trait::async_trait;
use itsuport_core::clock::Clock;
use itsuport_core::error::AppError;
use itsuport_core::events::Subscriber;
use itsuport_tickets::{TicketChanged, TicketStatus};
use sqlx::SqliteConnection;

use super::ChatHub;
use crate::dto::{ServerEvent, TicketEvent};
use crate::repository::{conversations, events};

#[derive(Debug)]
pub struct TicketEvents {
    clock: Arc<dyn Clock>,
    hub: ChatHub,
}

impl TicketEvents {
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, hub: ChatHub) -> Self {
        Self { clock, hub }
    }
}

#[async_trait]
impl Subscriber<TicketChanged> for TicketEvents {
    async fn on_event(&self, tx: &mut SqliteConnection, event: &TicketChanged) -> Result<(), AppError> {
        let data = TicketEvent {
            ticket_id: event.ticket_id.clone(),
            reference: event.reference.clone(),
            revision: event.revision,
            status: event.status,
            changed_fields: event.changed_fields.clone(),
        };
        let durable = if event.created {
            ServerEvent::TicketCreated(data)
        } else {
            ServerEvent::TicketUpdated(data)
        };
        events::append(&mut *tx, &event.conversation_id, &durable, self.clock.now()).await?;
        let collecting = event.status == TicketStatus::Collecting;
        conversations::set_collecting(tx, &event.conversation_id, collecting).await?;
        Ok(())
    }

    fn on_committed(&self, event: &TicketChanged) {
        self.hub.committed(&event.conversation_id);
    }
}
