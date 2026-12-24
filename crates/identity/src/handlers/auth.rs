use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse};
use itsuport_core::auth::{CurrentUser, SESSION_COOKIE};
use itsuport_core::error::AppError;
use itsuport_core::http::{ClientIp, Json};

use crate::dto::{ForgotPasswordRequest, LoginRequest, Me, SetPasswordRequest};
use crate::repository::tokens::TokenKind;
use crate::service::IdentityServices;

type Services = State<IdentityServices>;

/// The `Set-Cookie` of a session; an empty token removes it.
fn cookie(services: &IdentityServices, token: &str) -> Result<HeaderValue, AppError> {
    let max_age = if token.is_empty() {
        0
    } else {
        services.context.config.session_absolute_hours * 3600
    };
    let secure = if services.context.app.is_https() {
        "; Secure"
    } else {
        ""
    };
    let text = format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&text).map_err(AppError::internal)
}

pub async fn me(State(services): Services, caller: CurrentUser) -> Result<axum::Json<Me>, AppError> {
    services.auth.me(&caller).await.map(axum::Json)
}

pub async fn login(
    State(services): Services,
    ip: ClientIp,
    Json(request): Json<LoginRequest>,
) -> Result<impl IntoResponse, AppError> {
    let token = services.auth.login(request, ip).await?;
    let cookie = cookie(&services, &token)?;
    Ok((StatusCode::NO_CONTENT, AppendHeaders([(header::SET_COOKIE, cookie)])))
}

pub async fn logout(State(services): Services, caller: CurrentUser) -> Result<impl IntoResponse, AppError> {
    services.auth.logout(&caller).await?;
    let cookie = cookie(&services, "")?;
    Ok((StatusCode::NO_CONTENT, AppendHeaders([(header::SET_COOKIE, cookie)])))
}

pub async fn accept_invite(
    State(services): Services,
    ip: ClientIp,
    Json(request): Json<SetPasswordRequest>,
) -> Result<StatusCode, AppError> {
    services.auth.set_password(TokenKind::Invite, request, ip).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn forgot_password(
    State(services): Services,
    ip: ClientIp,
    Json(request): Json<ForgotPasswordRequest>,
) -> Result<StatusCode, AppError> {
    services.auth.forgot_password(request, ip).await?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn reset_password(
    State(services): Services,
    ip: ClientIp,
    Json(request): Json<SetPasswordRequest>,
) -> Result<StatusCode, AppError> {
    services.auth.set_password(TokenKind::Reset, request, ip).await?;
    Ok(StatusCode::NO_CONTENT)
}
