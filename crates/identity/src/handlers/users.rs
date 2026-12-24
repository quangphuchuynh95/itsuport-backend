use axum::extract::{Path, State};
use axum::http::StatusCode;
use itsuport_core::auth::CurrentUser;
use itsuport_core::error::AppError;
use itsuport_core::http::{Json, Params};
use itsuport_core::page::Page;

use crate::dto::{InviteRequest, User, UserQuery, UserUpdate};
use crate::repository::tokens::TokenKind;
use crate::service::IdentityServices;

type Services = State<IdentityServices>;

pub async fn list(
    State(services): Services,
    Params(query): Params<UserQuery>,
) -> Result<axum::Json<Page<User>>, AppError> {
    services.users.list(query).await.map(axum::Json)
}

pub async fn invite(
    State(services): Services,
    caller: CurrentUser,
    Json(request): Json<InviteRequest>,
) -> Result<(StatusCode, axum::Json<User>), AppError> {
    let user = services.users.invite(&caller, request).await?;
    Ok((StatusCode::CREATED, axum::Json(user)))
}

pub async fn resend_invite(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.users.send_link(&caller, &id, TokenKind::Invite).await?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn reset_password(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    services.users.send_link(&caller, &id, TokenKind::Reset).await?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn update(
    State(services): Services,
    caller: CurrentUser,
    Path(id): Path<String>,
    Json(change): Json<UserUpdate>,
) -> Result<axum::Json<User>, AppError> {
    services.users.update(&caller, &id, change).await.map(axum::Json)
}
