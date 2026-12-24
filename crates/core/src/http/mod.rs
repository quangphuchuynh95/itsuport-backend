//! Request parsing that every module shares: JSON and query input with field errors, and the client address.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{ConnectInfo, FromRequest, FromRequestParts, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;

use crate::error::{AppError, ErrorCode};

/// Collects every invalid field of a request (rules/B01 §2).
#[derive(Debug, Default)]
pub struct Problems(Vec<String>);

impl Problems {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reports `field` unless `valid`.
    pub fn require(&mut self, valid: bool, field: &str) -> &mut Self {
        if !valid {
            self.0.push(field.to_owned());
        }
        self
    }

    /// # Errors
    /// `invalid_payload` with one entry per reported field.
    pub fn finish(&mut self) -> Result<(), AppError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(AppError::InvalidFields(std::mem::take(&mut self.0)))
        }
    }
}

/// Whether `text` has 1 to `max` characters and is not blank.
#[must_use]
pub fn is_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max
}

/// A JSON body. Malformed input answers with our error body.
#[derive(Debug)]
pub struct Json<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(request, state).await {
            Ok(axum::Json(value)) => Ok(Self(value)),
            // Kept as is: it may be 413, which the error-body middleware translates.
            Err(rejection @ JsonRejection::BytesRejection(_)) => Err(rejection.into_response()),
            Err(_) => Err(AppError::from(ErrorCode::InvalidPayload).into_response()),
        }
    }
}

/// Query parameters. Unknown or malformed ones are `invalid_payload`.
#[derive(Debug)]
pub struct Params<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for Params<T> {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_: QueryRejection| ErrorCode::InvalidPayload.into())
    }
}

/// The client address that [`attach_client_ip`] found, for throttling. `None` without a TCP peer, as in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

/// Middleware: stores the [`ClientIp`] of the request.
pub async fn attach_client_ip(State(trusted): State<Arc<[IpAddr]>>, mut request: Request, next: Next) -> Response {
    let ip = client_ip(request.headers(), request.extensions(), &trusted);
    request.extensions_mut().insert(ClientIp(ip));
    next.run(request).await
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(parts.extensions.get::<Self>().copied().unwrap_or(Self(None)))
    }
}

/// The address of the client. `X-Forwarded-For` counts only when the peer is a trusted proxy; then its last
/// entry is the one that proxy added.
#[must_use]
pub fn client_ip(headers: &HeaderMap, extensions: &Extensions, trusted_proxies: &[IpAddr]) -> Option<IpAddr> {
    let peer = extensions.get::<ConnectInfo<SocketAddr>>()?.0.ip().to_canonical();
    if !trusted_proxies.contains(&peer) {
        return Some(peer);
    }
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|entry| entry.trim().parse::<IpAddr>().ok());
    Some(forwarded.unwrap_or(peer))
}

#[cfg(test)]
mod tests;
