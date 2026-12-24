//! Builds the HTTP app: module routes under `/api/v1`, health, the JSON 404 and the global middleware.

mod health;

use axum::Router;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::middleware;

use crate::modules;
use crate::state::AppState;

/// The full router, ready to serve.
pub fn router(state: &AppState) -> Router {
    let app = Router::new()
        .merge(health::routes(state.db.clone()))
        .nest("/api/v1", modules::routes(state))
        .fallback(not_found);
    middleware::apply(app, &state.config.http)
}

async fn not_found() -> AppError {
    ErrorCode::NotFound.into()
}
