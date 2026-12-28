use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

use anthropic::transport::mock::MockHttpClient;
use anthropic::types::beta::messages::BetaMessage;
use anthropic::types::shared::ErrorType;
use axum::body::Bytes;
use futures_util::TryStreamExt;
use rstest::rstest;
use serde_json::json;
use tracing_subscriber::filter::LevelFilter;

use super::*;
use crate::ai::Turn;

fn provider(api: &MockHttpClient, config: &AiConfig) -> AnthropicProvider {
    AnthropicProvider::with_client(api.client(), config)
}

fn prompt() -> Prompt {
    Prompt {
        system: "Be brief".to_owned(),
        turns: vec![Turn {
            role: Role::User,
            parts: vec![
                Part::Text("The VPN drops".to_owned()),
                Part::Image {
                    content_type: "image/png".to_owned(),
                    content: Bytes::from_static(b"png"),
                },
            ],
        }],
    }
}

#[tokio::test]
async fn extraction_sends_the_schema_and_reads_json() -> anyhow::Result<()> {
    let api = MockHttpClient::new();
    api.push_message_stream(BetaMessage::mock(r#"{"title":"VPN"}"#));
    let schema = json!({ "type": "object", "properties": { "title": { "type": "string" } } });
    let answer = provider(&api, &AiConfig::default()).extract(&prompt(), &schema).await?;
    assert_eq!(answer, json!({ "title": "VPN" }));

    let request = api.last_request();
    let body = request.json();
    assert_eq!(body["model"], "claude-sonnet-5-6");
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["output_config"]["format"]["schema"], schema);
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"][1]["source"]["media_type"], "image/png");
    assert_eq!(body["fallbacks"], "default");
    assert_eq!(request.header("anthropic-beta"), Some(FALLBACK_BETA));
    assert!(body.get("thinking").is_none() && body.get("temperature").is_none());
    Ok(())
}

#[tokio::test]
async fn text_arrives_in_pieces_and_the_fallback_can_be_off() -> anyhow::Result<()> {
    let api = MockHttpClient::new();
    api.push_message_stream(BetaMessage::mock("Which system do you use?"));
    let config = AiConfig {
        refusal_fallback: false,
        ..AiConfig::default()
    };
    let pieces: Vec<String> = provider(&api, &config)
        .stream_text(&prompt())
        .await?
        .try_collect()
        .await?;
    assert!(pieces.len() > 1);
    assert_eq!(pieces.concat(), "Which system do you use?");
    assert!(api.last_request().json().get("fallbacks").is_none());
    assert_eq!(api.last_request().header("anthropic-beta"), None);
    Ok(())
}

#[rstest]
#[case::refusal(BetaStopReason::Refusal, AiError::Declined)]
#[case::schema(BetaStopReason::SchemaEnforcementFailed, AiError::BadAnswer("schema not followed".to_owned()))]
#[case::cut_off(BetaStopReason::MaxTokens, AiError::BadAnswer("cut off".to_owned()))]
#[tokio::test]
async fn incomplete_extractions_are_discarded(#[case] reason: BetaStopReason, #[case] expected: AiError) {
    let api = MockHttpClient::new();
    let mut message = BetaMessage::mock("{}");
    message.stop_reason = Some(reason);
    api.push_message_stream(message);
    let answer = provider(&api, &AiConfig::default())
        .extract(&prompt(), &json!({}))
        .await;
    assert_eq!(answer, Err(expected));
}

#[rstest]
#[case::no_credit(400, ErrorType::InvalidRequest, false)]
#[case::wrong_key(401, ErrorType::Authentication, false)]
#[case::rate_limit(429, ErrorType::RateLimit, true)]
#[case::overloaded(529, ErrorType::Overloaded, true)]
#[tokio::test]
async fn errors_say_whether_a_retry_helps(#[case] status: u16, #[case] kind: ErrorType, #[case] retryable: bool) {
    let api = MockHttpClient::new();
    for _ in 0..=MAX_RETRIES {
        api.push_api_error(status, kind.clone(), "secret detail");
    }
    let answer = provider(&api, &AiConfig::default())
        .extract(&prompt(), &json!({}))
        .await;
    let error = answer.err();
    assert_eq!(error.as_ref().map(AiError::is_retryable), Some(retryable));
    assert!(!format!("{error:?}").contains("secret detail"));
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[rstest]
#[case::debug(LevelFilter::DEBUG, true)]
#[case::info(LevelFilter::INFO, false)]
#[tokio::test]
async fn the_reason_is_logged_only_at_debug(#[case] level: LevelFilter, #[case] logged: bool) {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let api = MockHttpClient::new();
    api.push_api_error(400, ErrorType::InvalidRequest, "credit balance is too low");
    let answer = provider(&api, &AiConfig::default())
        .extract(&prompt(), &json!({}))
        .await;
    assert!(matches!(answer, Err(AiError::Refused(_))));
    assert_eq!(log.text().contains("credit balance is too low"), logged);
}
