//! AI inference behind our own trait (rules/B07 §1). `ai.driver` picks the adapter.

mod anthropic;
mod fake;
mod masked;

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Bytes;
use futures_util::stream::BoxStream;
use itsuport_core::config::{AiConfig, AiDriver};
use serde_json::Value;

pub use anthropic::AnthropicProvider;
pub use fake::FakeAi;
pub use masked::MaskedAi;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Image { content_type: String, content: Bytes },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub role: Role,
    pub parts: Vec<Part>,
}

/// One request. Instructions stand only in `system`; the turns hold untrusted text (rules/B07 §2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    /// Starts with the user, and the roles alternate.
    pub turns: Vec<Turn>,
}

/// Why a call failed. The text is for our logs and holds no prompt content or credentials.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    /// Unreachable, overloaded or too slow.
    #[error("the provider is unavailable: {0}")]
    Unavailable(String),
    #[error("the provider limits our requests")]
    RateLimited,
    /// The safety filter declined.
    #[error("the provider declined to answer")]
    Declined,
    /// The answer was cut off or does not match the schema.
    #[error("the provider gave an unusable answer: {0}")]
    BadAnswer(String),
    /// Wrong key, no credit, unknown model or a request the provider refuses. Someone must fix it.
    #[error("the provider refused the request: {0}")]
    Refused(String),
}

impl AiError {
    /// Whether the same request can succeed later.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::Unavailable(_) | Self::RateLimited | Self::BadAnswer(_))
    }
}

/// Pieces of a text answer, in order. Dropping it cancels the call.
pub type TextStream = BoxStream<'static, Result<String, AiError>>;

#[async_trait]
pub trait AiProvider: Send + Sync + Debug {
    /// Answers with JSON that follows `schema`. Callers still validate it.
    ///
    /// In the schema every object lists all its keys as `required` and sets `additionalProperties` to false.
    /// An `enum` that may be null is an `anyOf` of the enum and `{"type": "null"}`.
    async fn extract(&self, prompt: &Prompt, schema: &Value) -> Result<Value, AiError>;

    /// Answers with text while it is written.
    async fn stream_text(&self, prompt: &Prompt) -> Result<TextStream, AiError>;
}

/// The adapter that `ai.driver` names.
///
/// # Errors
/// The settings are missing or invalid.
pub fn build(config: &AiConfig) -> Result<Arc<dyn AiProvider>, AiError> {
    Ok(match config.driver {
        AiDriver::Fake => Arc::new(FakeAi::new()),
        AiDriver::Anthropic => Arc::new(AnthropicProvider::new(config)?),
    })
}

#[cfg(test)]
mod tests;
