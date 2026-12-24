//! Resolves the session cookie to the caller.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::CurrentUser;
use crate::error::{AppError, ErrorCode};

pub const SESSION_COOKIE: &str = "itsuport_session";

/// Turns a session token into the active user it belongs to.
#[async_trait]
pub trait Authenticator: Send + Sync + Debug {
    /// `None` for an unknown, expired or revoked session and for a disabled user.
    async fn authenticate(&self, token: &str) -> Result<Option<CurrentUser>, AppError>;
}

/// The session token of the request's cookies.
#[must_use]
pub fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == SESSION_COOKIE && !value.is_empty())
        .map(|(_, value)| value)
}

/// Middleware: puts the [`CurrentUser`] into the request extensions when the session is valid.
pub async fn attach_user(
    State(authenticator): State<Arc<dyn Authenticator>>,
    mut request: Request,
    next: Next,
) -> Response {
    if let Some(token) = session_token(request.headers()).map(str::to_owned) {
        match authenticator.authenticate(&token).await {
            Ok(Some(user)) => {
                request.extensions_mut().insert(user);
            }
            Ok(None) => {}
            Err(error) => return error.into_response(),
        }
    }
    next.run(request).await
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| ErrorCode::Unauthorized.into())
    }
}
