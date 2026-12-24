use axum::extract::{Path, State};
use axum::http::StatusCode;
use itsuport_core::auth::{CurrentUser, Permission};
use itsuport_core::error::AppError;
use itsuport_core::http::Json;

use crate::dto::{Role, RoleInput, RoleUpdate};
use crate::service::IdentityServices;

type Services = State<IdentityServices>;

pub async fn permissions(State(services): Services) -> axum::Json<Vec<Permission>> {
    axum::Json(services.roles.permissions().to_vec())
}

pub async fn list(State(services): Services) -> Result<axum::Json<Vec<Role>>, AppError> {
    services.roles.list().await.map(axum::Json)
}

pub async fn create(
    State(services): Services,
    caller: CurrentUser,
    Json(input): Json<RoleInput>,
) -> Result<(StatusCode, axum::Json<Role>), AppError> {
    let role = services.roles.create(&caller, input).await?;
    Ok((StatusCode::CREATED, axum::Json(role)))
}

pub async fn update(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<RoleUpdate>,
) -> Result<axum::Json<Role>, AppError> {
    services.roles.update(&caller, &id, change).await.map(axum::Json)
}

pub async fn delete(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.roles.delete(&caller, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
