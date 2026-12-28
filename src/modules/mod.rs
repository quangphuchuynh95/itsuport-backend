//! The registries: what each module crate adds to the app (rules/A00 §7).

use itsuport_core::auth::{GuardedRouter, Permission};
use itsuport_core::error::ErrorBody;
use itsuport_core::jobs::JobRegistry;
use itsuport_core::typescript::TsExport;

use crate::state::AppState;

/// The REST routes of every module, mounted under `/api/v1`.
#[must_use]
pub fn routes(state: &AppState) -> GuardedRouter<()> {
    itsuport_identity::routes(state.identity.clone())
        .merge(itsuport_projects::routes(state.projects.clone()))
        .merge(itsuport_taxonomy::routes(state.taxonomy.clone()))
        .merge(itsuport_attachments::routes(state.attachments.clone()))
        .merge(itsuport_tickets::routes(state.tickets.clone()))
        .merge(itsuport_chat::routes(state.chat.clone()))
}

/// The WebSocket routes, mounted under `/ws/v1`.
#[must_use]
pub fn ws_routes(state: &AppState) -> GuardedRouter<()> {
    itsuport_chat::ws_routes(state.chat.clone())
}

/// The permission catalog (rules/B02 §4).
#[must_use]
pub fn permissions() -> Vec<Permission> {
    [
        itsuport_chat::PERMISSIONS,
        itsuport_tickets::PERMISSIONS,
        itsuport_identity::PERMISSIONS,
        itsuport_projects::PERMISSIONS,
        itsuport_taxonomy::PERMISSIONS,
    ]
    .concat()
}

#[must_use]
pub fn jobs(state: &AppState) -> JobRegistry {
    let mut registry = JobRegistry::default();
    itsuport_identity::register_jobs(&mut registry, &state.identity);
    itsuport_attachments::register_jobs(&mut registry, &state.attachments);
    itsuport_chat::register_jobs(&mut registry, &state.chat);
    registry
}

/// The wire types of every module.
pub fn ts_types(export: &mut TsExport) {
    export.add::<ErrorBody>();
    itsuport_identity::ts_types(export);
    itsuport_projects::ts_types(export);
    itsuport_taxonomy::ts_types(export);
    itsuport_attachments::ts_types(export);
    itsuport_tickets::ts_types(export);
    itsuport_chat::ts_types(export);
}
