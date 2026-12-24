//! `GET /healthz` (liveness) and `GET /readyz` (the database is reachable and migrated).

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use itsuport_core::db::Db;
use itsuport_core::error::{AppError, ErrorCode};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct HealthStatus {
    status: &'static str,
}

const OK: Json<HealthStatus> = Json(HealthStatus { status: "ok" });

pub fn routes(db: Db) -> Router {
    Router::new()
        .route("/healthz", get(|| async { OK }))
        .route("/readyz", get(readiness))
        .with_state(db)
}

async fn readiness(State(db): State<Db>) -> Result<Json<HealthStatus>, AppError> {
    match itsuport_migration::is_current(db.reader()).await {
        Ok(true) => Ok(OK),
        Ok(false) => {
            tracing::warn!("not ready: migrations are pending");
            Err(ErrorCode::TemporarilyUnavailable.into())
        }
        Err(error) => {
            tracing::warn!(%error, "not ready: the database cannot be read");
            Err(ErrorCode::TemporarilyUnavailable.into())
        }
    }
}
