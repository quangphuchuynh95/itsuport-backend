//! Intake conversations, the WebSocket protocol and AI generations (rules/B05, rules/B07).

mod dto;
mod handlers;
mod jobs;
mod permissions;
mod repository;
mod routes;
mod service;
mod ws;

use std::time::Duration;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::jobs::JobRegistry;
use itsuport_core::typescript::TsExport;

pub use dto::command_permissions;
pub use permissions::PERMISSIONS;
pub use service::{ChatContext, ChatHub, ChatServices, ConversationGate, TicketEvents};

/// The REST routes, for `/api/v1`.
#[must_use]
pub fn routes(services: ChatServices) -> GuardedRouter<()> {
    routes::routes().with_state(services)
}

/// The WebSocket route, for `/ws/v1`.
#[must_use]
pub fn ws_routes(services: ChatServices) -> GuardedRouter<()> {
    routes::ws_routes().with_state(services)
}

pub fn register_jobs(registry: &mut JobRegistry, services: &ChatServices) {
    registry.register(jobs::AiGeneration::new(services.clone()));
    registry.register_periodic(jobs::TicketIdleFinalize::new(services.clone()), Duration::from_mins(1));
    registry.register_periodic(jobs::ReportRetention::new(services.clone()), Duration::from_hours(1));
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<dto::ClientFrame>();
    export.add::<dto::ServerFrame>();
    export.add::<dto::Conversation>();
    export.add::<dto::NewConversation>();
    export.add::<dto::ConversationCreated>();
}
