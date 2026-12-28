//! Projects with their context, repositories and members, and who may see them (rules/B10).

mod dto;
mod handlers;
mod permissions;
mod repository;
mod routes;
mod service;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::typescript::TsExport;

pub use dto::{Project, ProjectSummary, Repository};
pub use permissions::{PERMISSIONS, PROJECT_MANAGE};
pub use service::{ProjectScope, ProjectServices};

#[must_use]
pub fn routes(services: ProjectServices) -> GuardedRouter<()> {
    routes::routes().with_state(services)
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<ProjectSummary>();
    export.add::<dto::ProjectOverview>();
    export.add::<Project>();
    export.add::<dto::ProjectInput>();
    export.add::<dto::ProjectUpdate>();
    export.add::<Repository>();
    export.add::<dto::RepositoryInput>();
    export.add::<dto::RepositoryUpdate>();
    export.add::<dto::MemberInput>();
}
