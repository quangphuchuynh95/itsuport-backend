//! Makes every error response JSON, also those not produced by a handler (rules/A02 §2.2):
//! the router fallback, the timeout, extractor rejections and panics.

use std::any::Any;

use axum::http::header;
use axum::response::{IntoResponse, Response};

use crate::error::{AppError, ErrorCode};

/// Replaces the body of a non-JSON 4xx/5xx response with the standard error body and keeps its status.
pub async fn json_error_body(response: Response) -> Response {
    let status = response.status();
    if !(status.is_client_error() || status.is_server_error()) || is_json(&response) {
        return response;
    }
    let (mut parts, _body) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::CONTENT_TYPE);
    let body = AppError::from(ErrorCode::from_status(status)).body();
    (parts, axum::Json(body)).into_response()
}

fn is_json(response: &Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"))
}

/// `CatchPanicLayer` handler: a panic becomes a JSON 500, and the panic message is logged.
#[allow(clippy::needless_pass_by_value)] // the signature `CatchPanicLayer::custom` expects
pub fn panic_response(panic: Box<dyn Any + Send + 'static>) -> Response {
    let message = panic
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned());
    AppError::internal(format!("handler panicked: {message}")).into_response()
}
