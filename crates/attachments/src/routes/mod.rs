use axum::extract::DefaultBodyLimit;
use axum::http::Method;
use axum::routing::{get, post};
use itsuport_core::auth::{Guard, GuardedRouter};

use crate::handlers;
use crate::permissions::{REPORT_CREATE, REPORT_VIEW_OWN, TICKET_VIEW_ALL};
use crate::service::AttachmentServices;

/// Room for the multipart framing around the file.
const FRAMING_BYTES: usize = 64 * 1024;

pub fn routes(services: &AttachmentServices) -> GuardedRouter<AttachmentServices> {
    let limit = DefaultBodyLimit::max(services.config.max_upload_bytes + FRAMING_BYTES);
    let read = Guard::AnyOf(&[REPORT_VIEW_OWN, TICKET_VIEW_ALL]);
    GuardedRouter::new()
        .route(
            Method::POST,
            "/attachments",
            Guard::AnyOf(&[REPORT_CREATE]),
            post(handlers::upload).layer(limit),
        )
        .route(Method::GET, "/attachments/{id}", read, get(handlers::download))
}
