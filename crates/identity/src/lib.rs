//! Users, sign-in, sessions and roles (rules/B02).

mod dto;
mod events;
mod handlers;
mod jobs;
mod permissions;
mod repository;
mod routes;
mod service;

use std::sync::Arc;
use std::time::Duration;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::jobs::JobRegistry;
use itsuport_core::typescript::TsExport;

pub use events::AccessChanged;
pub use permissions::PERMISSIONS;
pub use repository::users::UserName;
pub use service::{Bootstrap, IdentityContext, IdentityServices};

#[must_use]
pub fn routes(services: IdentityServices) -> GuardedRouter<()> {
    routes::routes().with_state(services)
}

pub fn register_jobs(registry: &mut JobRegistry, services: &IdentityServices) {
    registry.register(jobs::EmailSend::new(services.context.clone()));
    let hourly = Duration::from_hours(1);
    let context: &Arc<IdentityContext> = &services.context;
    registry.register_periodic(jobs::SessionCleanup::new(context.clone()), hourly);
    registry.register_periodic(jobs::TokenCleanup::new(context.clone()), hourly);
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<dto::Me>();
    export.add::<dto::LoginRequest>();
    export.add::<dto::ForgotPasswordRequest>();
    export.add::<dto::SetPasswordRequest>();
    export.add::<dto::User>();
    export.add::<dto::InviteRequest>();
    export.add::<dto::UserUpdate>();
    export.add::<dto::Role>();
    export.add::<dto::RoleInput>();
    export.add::<dto::RoleUpdate>();
}
