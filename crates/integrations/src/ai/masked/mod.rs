//! Hides sensitive values from any provider and puts them back into its answers (rules/B07 §3).

use std::sync::Arc;

use async_trait::async_trait;
use futures_util::{StreamExt, TryStreamExt};
use itsuport_core::masking::{Masking, complete_len};
use serde_json::Value;

use super::{AiError, AiProvider, Part, Prompt, TextStream, Turn};

const NOTE: &str = "\n\nSome values are hidden. A placeholder in square brackets with a kind and a number, such as an \
EMAIL, PHONE or IP, stands for one real value, and the same placeholder is always the same value. When you mention it, \
copy it exactly with its brackets. [SECRET] stands for a hidden password or key. Never guess what is hidden, never ask \
for it and never invent a placeholder.";

/// Wraps the provider of the config. Images pass as they are.
#[derive(Debug, Clone)]
pub struct MaskedAi {
    provider: Arc<dyn AiProvider>,
}

impl MaskedAi {
    #[must_use]
    pub fn new(provider: Arc<dyn AiProvider>) -> Self {
        Self { provider }
    }
}

fn text(part: &Part) -> Option<&str> {
    match part {
        Part::Text(text) => Some(text),
        Part::Image { .. } => None,
    }
}

fn mask(prompt: &Prompt) -> (Prompt, Masking) {
    let parts = prompt.turns.iter().flat_map(|turn| &turn.parts);
    let mut masking = Masking::new(parts.filter_map(text).chain([prompt.system.as_str()]));
    // First, so that its placeholders are the same in every request and it can be cached.
    let system = masking.mask(&prompt.system) + NOTE;
    let mut turns = Vec::with_capacity(prompt.turns.len());
    for turn in &prompt.turns {
        let parts = turn.parts.iter().map(|part| match part {
            Part::Text(text) => Part::Text(masking.mask(text)),
            image @ Part::Image { .. } => image.clone(),
        });
        turns.push(Turn {
            role: turn.role,
            parts: parts.collect(),
        });
    }
    (Prompt { system, turns }, masking)
}

fn restore(value: &mut Value, masking: &Masking) {
    match value {
        Value::String(text) => *text = masking.restore(text),
        Value::Array(items) => items.iter_mut().for_each(|item| restore(item, masking)),
        Value::Object(fields) => fields.values_mut().for_each(|field| restore(field, masking)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[async_trait]
impl AiProvider for MaskedAi {
    async fn extract(&self, prompt: &Prompt, schema: &Value) -> Result<Value, AiError> {
        let (prompt, masking) = mask(prompt);
        let mut answer = self.provider.extract(&prompt, schema).await?;
        restore(&mut answer, &masking);
        Ok(answer)
    }

    async fn stream_text(&self, prompt: &Prompt) -> Result<TextStream, AiError> {
        let (prompt, masking) = mask(prompt);
        let mut stream = self.provider.stream_text(&prompt).await?;
        let text = async_stream::try_stream! {
            // A placeholder can arrive in pieces, so its beginning waits for the rest.
            let mut waiting = String::new();
            while let Some(piece) = stream.try_next().await? {
                waiting.push_str(&piece);
                let rest = waiting.split_off(complete_len(&waiting));
                let complete = std::mem::replace(&mut waiting, rest);
                if !complete.is_empty() {
                    yield masking.restore(&complete);
                }
            }
            if !waiting.is_empty() {
                yield waiting;
            }
        };
        Ok(text.boxed())
    }
}

#[cfg(test)]
mod tests;
