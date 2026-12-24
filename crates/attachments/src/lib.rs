//! Files of a report: uploads, downloads and clean-up (rules/B04).

mod dto;
mod handlers;
mod jobs;
mod permissions;
mod repository;
mod routes;
mod service;

use std::time::Duration;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::jobs::JobRegistry;
use itsuport_core::typescript::TsExport;

pub use dto::Attachment;
pub use service::{AttachmentServices, ConversationAccess};

#[must_use]
pub fn routes(services: AttachmentServices) -> GuardedRouter<()> {
    routes::routes(&services).with_state(services)
}

pub fn register_jobs(registry: &mut JobRegistry, services: &AttachmentServices) {
    let hourly = Duration::from_hours(1);
    registry.register_periodic(jobs::AttachmentCleanup::new(services.clone()), hourly);
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<Attachment>();
}
