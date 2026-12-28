//! Parse the input, call the service, map the output.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::AppError;
use itsuport_core::http::{Json, Params};
use itsuport_identity::UserName;

use crate::dto::{
    MemberInput, Project, ProjectInput, ProjectOverview, ProjectSummary, ProjectUpdate, Repository, RepositoryInput,
    RepositoryUpdate, UserSearch,
};
use crate::service::ProjectServices;

type Services = State<ProjectServices>;

pub async fn list(State(services): Services, caller: CurrentUser) -> Result<axum::Json<Vec<ProjectSummary>>, AppError> {
    services.list(&caller).await.map(axum::Json)
}

pub async fn overview(
    State(services): Services,
    caller: CurrentUser,
) -> Result<axum::Json<Vec<ProjectOverview>>, AppError> {
    services.overview(&caller).await.map(axum::Json)
}

pub async fn create(
    State(services): Services,
    caller: CurrentUser,
    Json(input): Json<ProjectInput>,
) -> Result<(StatusCode, axum::Json<Project>), AppError> {
    let project = services.create(&caller, input).await?;
    Ok((StatusCode::CREATED, axum::Json(project)))
}

pub async fn detail(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<axum::Json<Project>, AppError> {
    services.managed(&caller, &id).await.map(axum::Json)
}

pub async fn update(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<ProjectUpdate>,
) -> Result<axum::Json<Project>, AppError> {
    services.update(&caller, &id, change).await.map(axum::Json)
}

pub async fn delete(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.delete(&caller, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn add_repository(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(input): Json<RepositoryInput>,
) -> Result<(StatusCode, axum::Json<Repository>), AppError> {
    let repository = services.add_repository(&caller, &id, input).await?;
    Ok((StatusCode::CREATED, axum::Json(repository)))
}

pub async fn update_repository(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<RepositoryUpdate>,
) -> Result<axum::Json<Repository>, AppError> {
    services.update_repository(&caller, &id, change).await.map(axum::Json)
}

pub async fn delete_repository(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.delete_repository(&caller, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn members(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<axum::Json<Vec<UserName>>, AppError> {
    services.members(&caller, &id).await.map(axum::Json)
}

pub async fn find_users(
    State(services): Services,
    Params(query): Params<UserSearch>,
) -> Result<axum::Json<Vec<UserName>>, AppError> {
    services.find_users(query.q.as_deref()).await.map(axum::Json)
}

pub async fn add_member(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(input): Json<MemberInput>,
) -> Result<StatusCode, AppError> {
    services.add_member(&caller, &id, &input.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_member(
    State(services): Services,
    caller: CurrentUser,
    Path((id, user_id)): Path<(String, String)>,
) -> Result<StatusCode, AppError> {
    services.remove_member(&caller, &id, &user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
