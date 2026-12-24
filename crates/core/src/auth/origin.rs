//! CSRF protection: a state-changing request must come from a page of an allowed origin (rules/B02 §3).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::config::AppInfoConfig;
use crate::error::{AppError, ErrorCode};

/// Whether the `Origin` header names an allowed page. A missing header is refused.
#[must_use]
pub fn origin_allowed(headers: &HeaderMap, app: &AppInfoConfig) -> bool {
    headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|origin| app.allows_origin(origin))
}

/// Middleware: refuses unsafe methods from other origins. Browsers send `Origin` with each of them.
pub async fn check_origin(State(app): State<Arc<AppInfoConfig>>, request: Request, next: Next) -> Response {
    if request.method().is_safe() || origin_allowed(request.headers(), &app) {
        return next.run(request).await;
    }
    AppError::from(ErrorCode::Forbidden).into_response()
}
