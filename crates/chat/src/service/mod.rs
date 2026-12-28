//! Conversation rules: messages, commands, closing and the AI's turn.

mod commands;
mod conversations;
mod gate;
pub mod hub;
mod intake;
mod maintenance;
mod ticket_events;

use std::sync::Arc;

use itsuport_attachments::AttachmentServices;
use itsuport_core::auth::Authenticator;
use itsuport_core::clock::Clock;
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;
use itsuport_core::jobs::JobQueue;
use itsuport_core::rate_limit::RateLimiter;
use itsuport_integrations::ai::AiProvider;
use itsuport_knowledge::KnowledgeServices;
use itsuport_projects::ProjectServices;
use itsuport_taxonomy::TaxonomyServices;
use itsuport_tickets::TicketServices;

pub use gate::ConversationGate;
pub use hub::ChatHub;
pub use ticket_events::TicketEvents;

/// What the services share.
#[derive(Debug)]
pub struct ChatContext {
    pub db: Db,
    pub clock: Arc<dyn Clock>,
    pub jobs: JobQueue,
    pub limiter: Arc<RateLimiter>,
    pub config: Arc<AppConfig>,
    pub authenticator: Arc<dyn Authenticator>,
    pub hub: ChatHub,
    pub gate: ConversationGate,
    pub ai: Arc<dyn AiProvider>,
    pub projects: ProjectServices,
    pub taxonomy: TaxonomyServices,
    pub attachments: AttachmentServices,
    pub tickets: TicketServices,
    pub knowledge: KnowledgeServices,
}

/// The state of the chat routes.
#[derive(Debug, Clone)]
pub struct ChatServices {
    pub(crate) context: Arc<ChatContext>,
}

impl ChatServices {
    #[must_use]
    pub fn new(context: ChatContext) -> Self {
        Self {
            context: Arc::new(context),
        }
    }

    /// Closes every socket, so that a shutdown does not wait for them.
    pub fn close_sockets(&self) {
        self.context.hub.close_all();
    }
}
