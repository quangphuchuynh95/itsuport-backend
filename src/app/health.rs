//! `GET /healthz` (liveness) and `GET /readyz` (the database is migrated and the file storage answers).
//! Mail and the AI are left out: reports are taken without them.

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use itsuport_core::db::Db;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::storage::ObjectStorage;
use serde::Serialize;

#[derive(Debug, Serialize)]
struct HealthStatus {
    status: &'static str,
}

const OK: Json<HealthStatus> = Json(HealthStatus { status: "ok" });

#[derive(Debug, Clone)]
struct Dependencies {
    db: Db,
    storage: Arc<dyn ObjectStorage>,
}

pub fn routes(db: Db, storage: Arc<dyn ObjectStorage>) -> Router {
    Router::new()
        .route("/healthz", get(|| async { OK }))
        .route("/readyz", get(readiness))
        .with_state(Dependencies { db, storage })
}

async fn readiness(State(dependencies): State<Dependencies>) -> Result<Json<HealthStatus>, AppError> {
    let unavailable = || AppError::from(ErrorCode::TemporarilyUnavailable);
    match itsuport_migration::is_current(dependencies.db.reader()).await {
        Ok(true) => {}
        Ok(false) => {
            tracing::warn!("not ready: migrations are pending");
            return Err(unavailable());
        }
        Err(error) => {
            tracing::warn!(%error, "not ready: the database cannot be read");
            return Err(unavailable());
        }
    }
    dependencies.storage.check().await.map_err(|error| {
        tracing::warn!(%error, "not ready: the file storage does not answer");
        unavailable()
    })?;
    Ok(OK)
}
