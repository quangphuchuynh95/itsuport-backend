//! Builds the HTTP app: module routes under `/api/v1`, sockets under `/ws/v1`, health, the JSON 404 and the
//! global middleware.

mod health;

use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::middleware::from_fn_with_state;
use itsuport_core::auth::{attach_user, check_origin};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::http::attach_client_ip;
use itsuport_core::middleware;

use crate::modules;
use crate::state::AppState;

/// The full router, ready to serve.
pub fn router(state: &AppState) -> Router {
    let (api, _) = modules::routes(state).into_parts();
    let (sockets, _) = modules::ws_routes(state).into_parts();
    let trusted: Arc<[IpAddr]> = state.config.server.trusted_proxies.clone().into();
    let modules = Router::new()
        .nest("/api/v1", api)
        .nest("/ws/v1", sockets)
        .layer(from_fn_with_state(state.identity.authenticator(), attach_user))
        .layer(from_fn_with_state(Arc::new(state.config.app.clone()), check_origin))
        .layer(from_fn_with_state(trusted, attach_client_ip));
    let app = Router::new()
        .merge(health::routes(state.db.clone(), state.adapters.storage.clone()))
        .merge(modules)
        .fallback(not_found);
    middleware::apply(app, &state.config.http)
}

async fn not_found() -> AppError {
    ErrorCode::NotFound.into()
}
