//! The `fake` driver: predictable answers without a network, for development and tests.
//!
//! A message can hold a directive: `[fake:fail]`, `[fake:decline]` or `[fake:slow]`, which writes slowly
//! enough to cancel.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Map, Value, json};

use super::{AiError, AiProvider, Part, Prompt, Role, TextStream};

const SLOW: Duration = Duration::from_millis(400);

/// One prepared result for each kind of call.
type Script<T> = Mutex<VecDeque<Result<T, AiError>>>;

#[derive(Debug, Default)]
pub struct FakeAi {
    extractions: Script<Value>,
    texts: Script<String>,
    prompts: Mutex<Vec<Prompt>>,
}

fn next<T>(script: &Script<T>) -> Option<Result<T, AiError>> {
    script.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
}

impl FakeAi {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Prepares the result of the next extraction that has none yet.
    pub fn push_extraction(&self, result: Result<Value, AiError>) {
        let mut script = self.extractions.lock().unwrap_or_else(PoisonError::into_inner);
        script.push_back(result);
    }

    /// Prepares the next text.
    pub fn push_text(&self, result: Result<&str, AiError>) {
        let mut script = self.texts.lock().unwrap_or_else(PoisonError::into_inner);
        script.push_back(result.map(str::to_owned));
    }

    /// Every prompt so far.
    #[must_use]
    pub fn prompts(&self) -> Vec<Prompt> {
        self.prompts.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn record(&self, prompt: &Prompt) {
        let mut prompts = self.prompts.lock().unwrap_or_else(PoisonError::into_inner);
        prompts.push(prompt.clone());
    }
}

/// What the user wrote. The app marks files and its own context.
fn user_texts(prompt: &Prompt) -> Vec<&str> {
    prompt
        .turns
        .iter()
        .filter(|turn| turn.role == Role::User)
        .flat_map(|turn| &turn.parts)
        .filter_map(|part| match part {
            Part::Text(text) if !text.starts_with('<') && !text.starts_with("[Attached file") => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Fails as the newest message asks.
fn obey(texts: &[&str]) -> Result<(), AiError> {
    let newest = texts.last().copied().unwrap_or_default();
    if newest.contains("[fake:fail]") {
        return Err(AiError::Unavailable("asked to fail".to_owned()));
    }
    if newest.contains("[fake:decline]") {
        return Err(AiError::Declined);
    }
    Ok(())
}

/// A value for `schema`: the user's words for strings, nothing for what may be empty, and `true` once the user
/// has answered a question.
fn value_for(schema: &Value, texts: &[&str]) -> Value {
    let types: Vec<&str> = match &schema["type"] {
        Value::Array(types) => types.iter().filter_map(Value::as_str).collect(),
        Value::String(name) => vec![name],
        _ => Vec::new(),
    };
    if types.contains(&"null") || schema.get("anyOf").is_some() {
        return Value::Null;
    }
    match types.first().copied() {
        Some("object") => {
            let properties = schema["properties"].as_object().cloned().unwrap_or_default();
            let fields: Map<String, Value> = properties
                .into_iter()
                .map(|(name, schema)| (name, value_for(&schema, texts)))
                .collect();
            Value::Object(fields)
        }
        Some("array") => json!([]),
        Some("boolean") => json!(texts.len() > 1),
        Some("integer" | "number") => json!(0),
        _ => match schema["enum"].get(0) {
            Some(first) => first.clone(),
            None => json!(texts.join("\n")),
        },
    }
}

/// The intake asks one question first. Later turns have none, so the report counts as complete.
fn add_question(answer: &mut Value, texts: &[&str]) {
    if texts.len() == 1 && answer.get("questions").is_some() {
        answer["questions"] = json!([{
            "text": "When did it start?",
            "options": ["Today", "This week", "Earlier"],
            "multiple": false,
        }]);
    }
}

fn reply(texts: &[&str]) -> String {
    let newest = texts.last().copied().unwrap_or_default();
    let quote: String = newest.chars().take(80).collect();
    if texts.len() > 1 {
        format!("Thank you, I added “{quote}” to the report.")
    } else {
        format!("I noted “{quote}”. Please answer **below**.")
    }
}

#[async_trait]
impl AiProvider for FakeAi {
    async fn extract(&self, prompt: &Prompt, schema: &Value) -> Result<Value, AiError> {
        self.record(prompt);
        if let Some(prepared) = next(&self.extractions) {
            return prepared;
        }
        let texts = user_texts(prompt);
        obey(&texts)?;
        let mut answer = value_for(schema, &texts);
        add_question(&mut answer, &texts);
        Ok(answer)
    }

    async fn stream_text(&self, prompt: &Prompt) -> Result<TextStream, AiError> {
        self.record(prompt);
        let texts = user_texts(prompt);
        let slow = texts.last().is_some_and(|text| text.contains("[fake:slow]"));
        let answer = if let Some(prepared) = next(&self.texts) {
            prepared?
        } else {
            obey(&texts)?;
            reply(&texts)
        };
        let words: Vec<String> = answer.split_inclusive(' ').map(str::to_owned).collect();
        let stream = async_stream::stream! {
            for word in words {
                if slow {
                    tokio::time::sleep(SLOW).await;
                }
                yield Ok(word);
            }
        };
        Ok(stream.boxed())
    }
}
