//! Paths, methods and guards.

use axum::http::Method;
use axum::routing::{get, post};
use itsuport_core::auth::{Guard, GuardedRouter};

use crate::permissions::{REPORT_CREATE, REPORT_VIEW_OWN, TICKET_VIEW_ALL};
use crate::service::ChatServices;
use crate::{handlers, ws};

pub fn routes() -> GuardedRouter<ChatServices> {
    let create = Guard::AnyOf(&[REPORT_CREATE]);
    let own = Guard::AnyOf(&[REPORT_VIEW_OWN]);
    let handle = Guard::AnyOf(&[TICKET_VIEW_ALL]);
    GuardedRouter::new()
        .route(Method::POST, "/conversations", create, post(handlers::create))
        .route(Method::GET, "/conversations", own, get(handlers::list))
        .route(Method::GET, "/conversations/{id}", own, get(handlers::snapshot))
        .route(
            Method::GET,
            "/conversations/{id}/messages",
            own,
            get(handlers::messages),
        )
        .route(
            Method::GET,
            "/tickets/{id}/conversation",
            handle,
            get(handlers::ticket_conversation),
        )
}

pub fn ws_routes() -> GuardedRouter<ChatServices> {
    let own = Guard::AnyOf(&[REPORT_VIEW_OWN]);
    GuardedRouter::new().route(Method::GET, "/conversations/{id}", own, get(ws::upgrade))
}
