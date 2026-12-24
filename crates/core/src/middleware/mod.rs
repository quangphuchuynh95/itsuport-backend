//! Global middleware stack: request id, tracing, panics, JSON errors, timeout and body limit.

mod error_body;
mod request_id;

use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{Request, Response, StatusCode};
use tower::ServiceBuilder;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::request_id::{PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use crate::config::HttpConfig;

pub use request_id::{MakeRequestUuidV7, REQUEST_ID_HEADER};

/// Wraps `router` with the global middleware, outermost first:
/// request id → trace → propagate request id → catch panic → JSON error body → timeout,
/// plus the default body limit for extractors.
pub fn apply(router: Router, config: &HttpConfig) -> Router {
    let middleware = ServiceBuilder::new()
        .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuidV7))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(make_span)
                .on_response(on_response)
                // 5xx are logged once, where they happen (AppError, panic handler).
                .on_failure(()),
        )
        .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
        .layer(CatchPanicLayer::custom(error_body::panic_response))
        .layer(axum::middleware::map_response(error_body::json_error_body))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            config.request_timeout(),
        ));
    router
        .layer(DefaultBodyLimit::max(config.body_limit_bytes))
        .layer(middleware)
}

fn make_span<B>(request: &Request<B>) -> Span {
    tracing::info_span!(
        "request",
        request_id = request_id::request_id_of(request),
        method = %request.method(),
        path = request.uri().path(),
        status = tracing::field::Empty,
        latency_ms = tracing::field::Empty,
    )
}

fn on_response<B>(response: &Response<B>, latency: Duration, span: &Span) {
    span.record("status", response.status().as_u16());
    span.record("latency_ms", u64::try_from(latency.as_millis()).unwrap_or(u64::MAX));
    tracing::info!("request finished");
}

#[cfg(test)]
mod tests;
