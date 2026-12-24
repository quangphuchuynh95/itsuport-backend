//! The application error, its word codes and the JSON error body (rules/A02 §2).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use ts_rs::TS;

/// Stable error codes, shared by REST and the WebSocket protocol. Clients translate them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidPayload,
    Unauthorized,
    Forbidden,
    NotFound,
    MethodNotAllowed,
    RequestTimeout,
    Conflict,
    IdempotencyConflict,
    ChatClosed,
    PayloadTooLarge,
    RateLimited,
    TemporarilyUnavailable,
    InternalError,
}

impl ErrorCode {
    #[must_use]
    pub fn status(self) -> StatusCode {
        match self {
            Self::InvalidPayload => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::RequestTimeout => StatusCode::REQUEST_TIMEOUT,
            Self::Conflict | Self::IdempotencyConflict | Self::ChatClosed => StatusCode::CONFLICT,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::TemporarilyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// English diagnostics. Clients show their own text for the code.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidPayload => "The request is not valid",
            Self::Unauthorized => "Sign-in is required",
            Self::Forbidden => "The caller may not do this",
            Self::NotFound => "Not found",
            Self::MethodNotAllowed => "The method is not allowed here",
            Self::RequestTimeout => "The request took too long",
            Self::Conflict => "The record has changed",
            Self::IdempotencyConflict => "The id was already used with another payload",
            Self::ChatClosed => "The conversation no longer accepts messages",
            Self::PayloadTooLarge => "The request body is too large",
            Self::RateLimited => "Too many requests",
            Self::TemporarilyUnavailable => "Temporarily unavailable",
            Self::InternalError => "Internal error",
        }
    }

    /// The code for a status that did not come from an [`AppError`].
    #[must_use]
    pub fn from_status(status: StatusCode) -> Self {
        match status {
            StatusCode::UNAUTHORIZED => Self::Unauthorized,
            StatusCode::FORBIDDEN => Self::Forbidden,
            StatusCode::NOT_FOUND => Self::NotFound,
            StatusCode::METHOD_NOT_ALLOWED => Self::MethodNotAllowed,
            StatusCode::REQUEST_TIMEOUT => Self::RequestTimeout,
            StatusCode::CONFLICT => Self::Conflict,
            StatusCode::PAYLOAD_TOO_LARGE => Self::PayloadTooLarge,
            StatusCode::TOO_MANY_REQUESTS => Self::RateLimited,
            StatusCode::SERVICE_UNAVAILABLE => Self::TemporarilyUnavailable,
            status if status.is_server_error() => Self::InternalError,
            _ => Self::InvalidPayload,
        }
    }
}

/// One problem of a failed request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ErrorEntry {
    pub code: ErrorCode,
    /// Path of the invalid field, e.g. `items.0.name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub field: Option<String>,
    pub message: String,
}

/// The body of every failed REST request. `errors` has at least one entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct ErrorBody {
    pub errors: Vec<ErrorEntry>,
}

/// What handlers and services return on failure.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{}", .0.message())]
    Code(ErrorCode),
    /// `invalid_payload`, naming every invalid field.
    #[error("invalid fields: {}", .0.join(", "))]
    InvalidFields(Vec<String>),
    /// A bug or an unexpected failure. The source is logged, never sent.
    #[error("internal error: {0}")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl AppError {
    pub fn internal(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Internal(source.into())
    }

    /// `invalid_payload` for one field.
    pub fn field(name: impl Into<String>) -> Self {
        Self::InvalidFields(vec![name.into()])
    }

    #[must_use]
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Code(code) => *code,
            Self::InvalidFields(_) => ErrorCode::InvalidPayload,
            Self::Internal(_) => ErrorCode::InternalError,
        }
    }

    #[must_use]
    pub fn body(&self) -> ErrorBody {
        let code = self.code();
        let entry = |field: Option<String>| ErrorEntry {
            code,
            field,
            message: code.message().to_owned(),
        };
        let errors = match self {
            Self::InvalidFields(fields) => fields.iter().cloned().map(Some).map(entry).collect(),
            _ => vec![entry(None)],
        };
        ErrorBody { errors }
    }
}

impl From<ErrorCode> for AppError {
    fn from(code: ErrorCode) -> Self {
        Self::Code(code)
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let Self::Internal(source) = &self {
            tracing::error!(error = %source, "request failed");
        }
        (self.code().status(), axum::Json(self.body())).into_response()
    }
}

#[cfg(test)]
mod tests;
