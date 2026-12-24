//! Paths, methods and guards.

use axum::http::Method;
use axum::routing::{delete, get, patch, post};
use itsuport_core::auth::{Guard, GuardedRouter};

use crate::handlers::{auth, roles, users};
use crate::permissions::{ROLE_MANAGE, USER_INVITE, USER_MANAGE, USER_VIEW};
use crate::service::IdentityServices;

pub fn routes() -> GuardedRouter<IdentityServices> {
    let view = Guard::AnyOf(&[USER_VIEW]);
    let invite = Guard::AnyOf(&[USER_INVITE]);
    let manage = Guard::AnyOf(&[USER_MANAGE]);
    let role = Guard::AnyOf(&[ROLE_MANAGE]);
    // Whoever picks a role for a user or edits roles needs the list.
    let read_roles = Guard::AnyOf(&[ROLE_MANAGE, USER_VIEW, USER_INVITE, USER_MANAGE]);
    GuardedRouter::new()
        .route(Method::GET, "/me", Guard::SignedIn, get(auth::me))
        .route(Method::POST, "/auth/local/login", Guard::Public, post(auth::login))
        .route(Method::POST, "/auth/logout", Guard::SignedIn, post(auth::logout))
        .route(
            Method::POST,
            "/auth/invite/accept",
            Guard::Public,
            post(auth::accept_invite),
        )
        .route(
            Method::POST,
            "/auth/password/forgot",
            Guard::Public,
            post(auth::forgot_password),
        )
        .route(
            Method::POST,
            "/auth/password/reset",
            Guard::Public,
            post(auth::reset_password),
        )
        .route(Method::GET, "/admin/users", view, get(users::list))
        .route(Method::POST, "/admin/users/invite", invite, post(users::invite))
        .route(
            Method::POST,
            "/admin/users/{id}/invite/resend",
            invite,
            post(users::resend_invite),
        )
        .route(Method::PATCH, "/admin/users/{id}", manage, patch(users::update))
        .route(
            Method::POST,
            "/admin/users/{id}/password-reset",
            manage,
            post(users::reset_password),
        )
        .route(Method::GET, "/admin/permissions", role, get(roles::permissions))
        .route(Method::GET, "/admin/roles", read_roles, get(roles::list))
        .route(Method::POST, "/admin/roles", role, post(roles::create))
        .route(Method::PATCH, "/admin/roles/{id}", role, patch(roles::update))
        .route(Method::DELETE, "/admin/roles/{id}", role, delete(roles::delete))
}
