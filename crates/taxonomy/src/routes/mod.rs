//! Paths, methods and guards. Each list has the same routes.

use axum::http::Method;
use axum::routing::{delete, get, patch, post};
use itsuport_core::auth::{Guard, GuardedRouter};
use itsuport_projects::PROJECT_MANAGE;

use crate::dto::TaxonomyKind;
use crate::handlers;
use crate::permissions::TAXONOMY_MANAGE;
use crate::service::TaxonomyServices;

/// The public, admin and single-entry paths of a list.
fn paths(kind: TaxonomyKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        TaxonomyKind::Areas => ("/areas", "/admin/areas", "/admin/areas/{id}"),
        TaxonomyKind::Categories => ("/categories", "/admin/categories", "/admin/categories/{id}"),
        TaxonomyKind::Priorities => ("/priorities", "/admin/priorities", "/admin/priorities/{id}"),
    }
}

pub fn routes() -> GuardedRouter<TaxonomyServices> {
    TaxonomyKind::ALL
        .into_iter()
        .fold(GuardedRouter::new(), |router, kind| {
            let (public, admin, entry) = paths(kind);
            let manage = if kind.is_per_project() {
                Guard::AnyOf(&[PROJECT_MANAGE])
            } else {
                Guard::AnyOf(&[TAXONOMY_MANAGE])
            };
            router
                .route(
                    Method::GET,
                    public,
                    Guard::SignedIn,
                    get(move |state, caller, query| handlers::choices(state, kind, caller, query)),
                )
                .route(
                    Method::GET,
                    admin,
                    manage,
                    get(move |state, caller, query| handlers::list(state, kind, caller, query)),
                )
                .route(
                    Method::POST,
                    admin,
                    manage,
                    post(move |state, caller, input| handlers::create(state, kind, caller, input)),
                )
                .route(
                    Method::PATCH,
                    entry,
                    manage,
                    patch(move |state, caller, id, change| handlers::update(state, kind, caller, id, change)),
                )
                .route(
                    Method::DELETE,
                    entry,
                    manage,
                    delete(move |state, caller, id| handlers::delete(state, kind, caller, id)),
                )
        })
}
