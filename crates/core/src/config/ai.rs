//! `[ai]`: the AI provider and its budgets (rules/B07 §1).

use std::time::Duration;

use secrecy::SecretString;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AiConfig {
    pub driver: AiDriver,
    pub model: String,
    /// Only from the environment: `ITSUPORT_AI__API_KEY`.
    pub api_key: Option<SecretString>,
    /// Another address of the same API, e.g. a gateway.
    pub base_url: Option<String>,
    pub timeout_secs: u64,
    pub max_output_tokens: u32,
    pub effort: AiEffort,
    /// Lets the provider answer with another model when its safety filter declines.
    pub refusal_fallback: bool,
    /// Whether screenshots and text logs are sent to the provider.
    pub send_attachments: bool,
    /// Newest messages of the conversation that are sent.
    pub max_history_messages: u32,
    pub max_images: usize,
    /// Longest part of one text log that is sent.
    pub max_attachment_text_bytes: usize,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            driver: AiDriver::Fake,
            model: "claude-sonnet-5-6".to_owned(),
            api_key: None,
            base_url: None,
            timeout_secs: 120,
            max_output_tokens: 8000,
            effort: AiEffort::Medium,
            refusal_fallback: true,
            send_attachments: true,
            max_history_messages: 40,
            max_images: 4,
            max_attachment_text_bytes: 20_000,
        }
    }
}

impl AiConfig {
    #[must_use]
    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs)
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.driver == AiDriver::Anthropic && self.api_key.is_none() {
            return Err("ITSUPORT_AI__API_KEY is required with ai.driver = \"anthropic\"".to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AiDriver {
    /// Canned answers without any network call, for development and tests.
    Fake,
    Anthropic,
}

/// How much the model thinks before it answers.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AiEffort {
    Low,
    Medium,
    High,
}
