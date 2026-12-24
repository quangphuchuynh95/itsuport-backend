//! Areas, categories and priorities that admins manage (rules/B06 §6).

mod dto;
mod handlers;
mod permissions;
mod repository;
mod routes;
mod service;

use itsuport_core::auth::GuardedRouter;
use itsuport_core::typescript::TsExport;

pub use dto::{TaxonomyEntry, TaxonomyKind};
pub use permissions::PERMISSIONS;
pub use service::TaxonomyServices;

#[must_use]
pub fn routes(services: TaxonomyServices) -> GuardedRouter<()> {
    routes::routes().with_state(services)
}

pub fn ts_types(export: &mut TsExport) {
    export.add::<TaxonomyKind>();
    export.add::<TaxonomyEntry>();
    export.add::<dto::TaxonomyInput>();
    export.add::<dto::TaxonomyUpdate>();
}
