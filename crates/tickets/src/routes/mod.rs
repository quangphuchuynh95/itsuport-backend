//! Paths, methods and guards.

use axum::http::Method;
use axum::routing::{get, patch, post};
use itsuport_core::auth::{Guard, GuardedRouter};

use crate::handlers;
use crate::permissions::{
    REPORT_VIEW_OWN, TICKET_CHANGE_STATUS, TICKET_EDIT_FIELDS, TICKET_VIEW_ACTIVITY, TICKET_VIEW_ALL,
};
use crate::service::TicketServices;

pub fn routes() -> GuardedRouter<TicketServices> {
    let view = Guard::AnyOf(&[TICKET_VIEW_ALL]);
    let read_one = Guard::AnyOf(&[TICKET_VIEW_ALL, REPORT_VIEW_OWN]);
    let edit = Guard::AnyOf(&[TICKET_EDIT_FIELDS]);
    let change_status = Guard::AnyOf(&[TICKET_CHANGE_STATUS]);
    let activity = Guard::AnyOf(&[TICKET_VIEW_ACTIVITY]);
    GuardedRouter::new()
        .route(Method::GET, "/tickets", view, get(handlers::list))
        .route(Method::GET, "/tickets/board", view, get(handlers::board))
        .route(Method::GET, "/tickets/reporters", view, get(handlers::reporters))
        .route(Method::GET, "/tickets/{id}", read_one, get(handlers::detail))
        .route(Method::PATCH, "/tickets/{id}", edit, patch(handlers::edit))
        .route(
            Method::POST,
            "/tickets/{id}/status",
            change_status,
            post(handlers::change_status),
        )
        .route(
            Method::POST,
            "/tickets/{id}/archive",
            change_status,
            post(handlers::archive),
        )
        .route(
            Method::POST,
            "/tickets/board/archive",
            change_status,
            post(handlers::archive_closed),
        )
        .route(Method::GET, "/tickets/{id}/activity", activity, get(handlers::activity))
}
