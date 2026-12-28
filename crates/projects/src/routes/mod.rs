//! Paths, methods and guards.

use axum::http::Method;
use axum::routing::{delete, get, patch, post};
use itsuport_core::auth::{Guard, GuardedRouter};

use crate::handlers;
use crate::permissions::PROJECT_MANAGE;
use crate::service::ProjectServices;

pub fn routes() -> GuardedRouter<ProjectServices> {
    let manage = Guard::AnyOf(&[PROJECT_MANAGE]);
    let repository = "/admin/repositories/{id}";
    GuardedRouter::new()
        .route(Method::GET, "/projects", Guard::SignedIn, get(handlers::list))
        .route(Method::GET, "/admin/projects", manage, get(handlers::overview))
        .route(Method::POST, "/admin/projects", manage, post(handlers::create))
        .route(Method::GET, "/admin/projects/users", manage, get(handlers::find_users))
        .route(Method::GET, "/admin/projects/{id}", manage, get(handlers::detail))
        .route(Method::PATCH, "/admin/projects/{id}", manage, patch(handlers::update))
        .route(Method::DELETE, "/admin/projects/{id}", manage, delete(handlers::delete))
        .route(
            Method::POST,
            "/admin/projects/{id}/repositories",
            manage,
            post(handlers::add_repository),
        )
        .route(Method::PATCH, repository, manage, patch(handlers::update_repository))
        .route(Method::DELETE, repository, manage, delete(handlers::delete_repository))
        .route(
            Method::GET,
            "/admin/projects/{id}/members",
            manage,
            get(handlers::members),
        )
        .route(
            Method::POST,
            "/admin/projects/{id}/members",
            manage,
            post(handlers::add_member),
        )
        .route(
            Method::DELETE,
            "/admin/projects/{id}/members/{user_id}",
            manage,
            delete(handlers::remove_member),
        )
}
