//! The `anthropic` driver: Claude through the official SDK. SDK types do not leave this file.

use anthropic::error::{ApiErrorKind, CallError, StreamError};
use anthropic::types::beta::messages::{
    BetaBase64ImageSourceMediaType, BetaCacheControl, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam,
    BetaImageBlockParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTextBlockParam,
    MessageCreateParams,
};
use anthropic::{Client, ClientBuilder};
use async_trait::async_trait;
use futures_util::StreamExt;
use itsuport_core::config::{AiConfig, AiEffort};
use secrecy::ExposeSecret;
use serde_json::Value;

use super::{AiError, AiProvider, Part, Prompt, Role, TextStream};

/// Lets the API answer with another model when its safety filter declines (a beta).
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
const MAX_RETRIES: u32 = 2;

#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    client: Client,
    model: String,
    max_output_tokens: u32,
    effort: AiEffort,
    refusal_fallback: bool,
}

impl AnthropicProvider {
    /// # Errors
    /// The key is missing or the settings are invalid.
    pub fn new(config: &AiConfig) -> Result<Self, AiError> {
        let key = config
            .api_key
            .as_ref()
            .ok_or_else(|| AiError::Refused("ai.api_key is missing".to_owned()))?;
        // `Client::builder` ignores the ANTHROPIC_* variables: only our config counts.
        let mut builder: ClientBuilder = Client::builder()
            .api_key(key.expose_secret())
            .timeout(config.timeout())
            .max_retries(MAX_RETRIES);
        if let Some(base_url) = &config.base_url {
            builder = builder.base_url(base_url);
        }
        let client = builder
            .build()
            .map_err(|_| AiError::Refused("invalid [ai] settings".to_owned()))?;
        Ok(Self::with_client(client, config))
    }

    pub(super) fn with_client(client: Client, config: &AiConfig) -> Self {
        Self {
            client,
            model: config.model.clone(),
            max_output_tokens: config.max_output_tokens,
            effort: config.effort,
            refusal_fallback: config.refusal_fallback,
        }
    }

    fn params(&self, prompt: &Prompt, schema: Option<&Value>) -> MessageCreateParams {
        let effort = match self.effort {
            AiEffort::Low => BetaEffortLevel::Low,
            AiEffort::Medium => BetaEffortLevel::Medium,
            AiEffort::High => BetaEffortLevel::High,
        };
        let mut output = BetaOutputConfig::new().effort(effort);
        if let Some(schema) = schema {
            output = output.format(BetaJsonOutputFormat::new(schema.clone()));
        }
        // The system prompt is the same for every report, so it is worth caching.
        let system = BetaTextBlockParam::new(&prompt.system).cache_control(BetaCacheControl::ephemeral());
        let messages: Vec<BetaMessageParam> = prompt.turns.iter().map(message).collect();
        let params = MessageCreateParams::new(self.model.as_str(), messages, i64::from(self.max_output_tokens))
            .system(vec![system])
            .output_config(output);
        if self.refusal_fallback {
            params.add_beta(FALLBACK_BETA).fallbacks(BetaFallbacksParam::Default)
        } else {
            params
        }
    }
}

fn message(turn: &super::Turn) -> BetaMessageParam {
    let blocks: Vec<BetaContentBlockParam> = turn
        .parts
        .iter()
        .map(|part| match part {
            Part::Text(text) => BetaTextBlockParam::new(text).into(),
            Part::Image { content_type, content } => {
                BetaImageBlockParam::from_bytes(content, BetaBase64ImageSourceMediaType::from_raw(content_type)).into()
            }
        })
        .collect();
    match turn.role {
        Role::User => BetaMessageParam::user(blocks),
        Role::Assistant => BetaMessageParam::assistant(blocks),
    }
}

/// What the stop reason says about the answer.
fn check_stop(reason: Option<&BetaStopReason>, needs_whole_answer: bool) -> Result<(), AiError> {
    match reason {
        Some(BetaStopReason::Refusal) => Err(AiError::Declined),
        Some(BetaStopReason::SchemaEnforcementFailed) => Err(AiError::BadAnswer("schema not followed".to_owned())),
        Some(BetaStopReason::MaxTokens | BetaStopReason::ModelContextWindowExceeded) if needs_whole_answer => {
            Err(AiError::BadAnswer("cut off".to_owned()))
        }
        _ => Ok(()),
    }
}

/// The provider's own words. They can quote the request, so they stay at level debug (rules/A02 §3).
fn log_reason(kind: ApiErrorKind, reason: Option<&str>, request_id: Option<&str>) {
    tracing::debug!(
        ?kind,
        reason = reason.unwrap_or("none"),
        request_id,
        "the AI provider returned an error"
    );
}

/// Provider messages can quote the request, so only the kind is kept.
fn from_kind(kind: ApiErrorKind, is_retryable: bool) -> AiError {
    match kind {
        ApiErrorKind::RateLimit => AiError::RateLimited,
        kind if is_retryable => AiError::Unavailable(format!("{kind:?}")),
        // Among them 401, 402 and the 400 of an empty credit balance.
        kind => AiError::Refused(format!("{kind:?}")),
    }
}

fn from_call(error: &CallError) -> AiError {
    match error {
        CallError::Api(error) => {
            log_reason(error.kind(), error.message(), error.request_id());
            from_kind(error.kind(), error.is_retryable())
        }
        CallError::Timeout(_) => AiError::Unavailable("timed out".to_owned()),
        CallError::Connection(_) => AiError::Unavailable("the connection failed".to_owned()),
        CallError::Decode(_) => AiError::BadAnswer("unreadable response".to_owned()),
        _ => AiError::Refused("the request was not sent".to_owned()),
    }
}

fn from_stream(error: &StreamError) -> AiError {
    match error {
        StreamError::Event(error) => {
            log_reason(error.kind(), error.message(), error.request_id());
            from_kind(error.kind(), error.is_retryable())
        }
        StreamError::Timeout(_) => AiError::Unavailable("timed out".to_owned()),
        StreamError::Decode(_) => AiError::BadAnswer("unreadable response".to_owned()),
        _ => AiError::Unavailable("the connection was lost".to_owned()),
    }
}

#[async_trait]
impl AiProvider for AnthropicProvider {
    async fn extract(&self, prompt: &Prompt, schema: &Value) -> Result<Value, AiError> {
        let params = self.params(prompt, Some(schema));
        let stream = self.client.beta().messages().create_stream(params).accumulate();
        let stream = stream.await.map_err(|error| from_call(&error))?;
        let message = stream.final_message().await.map_err(|error| from_stream(&error))?;
        check_stop(message.stop_reason.as_ref(), true)?;
        serde_json::from_str(&message.text()).map_err(|_| AiError::BadAnswer("not JSON".to_owned()))
    }

    async fn stream_text(&self, prompt: &Prompt) -> Result<TextStream, AiError> {
        let params = self.params(prompt, None);
        let stream = self.client.beta().messages().create_stream(params).accumulate();
        let mut stream = stream.await.map_err(|error| from_call(&error))?;
        let text = async_stream::try_stream! {
            while let Some(event) = stream.try_next().await.map_err(|error| from_stream(&error))? {
                if let Some(text) = event.text_delta() {
                    yield text.to_owned();
                }
            }
            let message = stream.final_message().await.map_err(|error| from_stream(&error))?;
            check_stop(message.stop_reason.as_ref(), false)?;
        };
        Ok(text.boxed())
    }
}

#[cfg(test)]
mod tests;
