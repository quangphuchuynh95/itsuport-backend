//! Parse the input, call the service, map the output. The route fixes the list.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::AppError;
use itsuport_core::http::Json;

use crate::dto::{TaxonomyEntry, TaxonomyInput, TaxonomyKind, TaxonomyUpdate};
use crate::service::TaxonomyServices;

type Services = State<TaxonomyServices>;

pub async fn list(
    State(services): Services,
    kind: TaxonomyKind,
    only_active: bool,
) -> Result<axum::Json<Vec<TaxonomyEntry>>, AppError> {
    services.list(kind, only_active).await.map(axum::Json)
}

pub async fn create(
    State(services): Services,
    kind: TaxonomyKind,
    caller: CurrentUser,
    Json(input): Json<TaxonomyInput>,
) -> Result<(StatusCode, axum::Json<TaxonomyEntry>), AppError> {
    let entry = services.create(&caller, kind, input).await?;
    Ok((StatusCode::CREATED, axum::Json(entry)))
}

pub async fn update(
    State(services): Services,
    kind: TaxonomyKind,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<TaxonomyUpdate>,
) -> Result<axum::Json<TaxonomyEntry>, AppError> {
    services.update(&caller, kind, &id, change).await.map(axum::Json)
}

pub async fn delete(
    State(services): Services,
    kind: TaxonomyKind,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.delete(&caller, kind, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
