use axum::body::Bytes;
use futures_util::stream;
use serde_json::json;

use super::*;
use crate::ai::{FakeAi, Role};

/// Streams prepared pieces.
#[derive(Debug)]
struct Pieces(Vec<Result<String, AiError>>);

#[async_trait]
impl AiProvider for Pieces {
    async fn extract(&self, _: &Prompt, _: &Value) -> Result<Value, AiError> {
        Err(AiError::Declined)
    }

    async fn stream_text(&self, _: &Prompt) -> Result<TextStream, AiError> {
        Ok(stream::iter(self.0.clone()).boxed())
    }
}

fn prompt(text: &str) -> Prompt {
    Prompt {
        system: "Help. Contact: it@example.com".to_owned(),
        turns: vec![Turn {
            role: Role::User,
            parts: vec![
                Part::Text(text.to_owned()),
                Part::Image {
                    content_type: "image/png".to_owned(),
                    content: Bytes::from_static(b"ann@example.com"),
                },
            ],
        }],
    }
}

async fn stream(pieces: Vec<Result<String, AiError>>) -> anyhow::Result<Vec<Result<String, AiError>>> {
    let ai = MaskedAi::new(Arc::new(Pieces(pieces)));
    Ok(ai.stream_text(&prompt("ann@example.com")).await?.collect().await)
}

#[tokio::test]
async fn the_provider_sees_placeholders_and_the_answer_holds_the_values() -> anyhow::Result<()> {
    let fake = Arc::new(FakeAi::new());
    fake.push_extraction(Ok(json!({
        "title": "[EMAIL_2] is locked out", "steps": ["Ping [IP_1]", "Use [SECRET]"], "area": null, "ready": true,
    })));
    let ai = MaskedAi::new(fake.clone());
    let original = prompt("ann@example.com at 10.0.0.5, password: hunter2");
    let answer = ai.extract(&original, &json!({})).await?;
    let expected = json!({
        "title": "ann@example.com is locked out", "steps": ["Ping 10.0.0.5", "Use [SECRET]"], "area": null,
        "ready": true,
    });
    assert_eq!(answer, expected);
    let seen = &fake.prompts()[0];
    assert!(seen.system.starts_with("Help. Contact: [EMAIL_1]\n"));
    let parts = &seen.turns[0].parts;
    assert_eq!(
        parts[0],
        Part::Text("[EMAIL_2] at [IP_1], password: [SECRET]".to_owned())
    );
    assert_eq!(parts[1], original.turns[0].parts[1], "images pass as they are");
    Ok(())
}

#[tokio::test]
async fn a_placeholder_can_arrive_in_pieces() -> anyhow::Result<()> {
    let answer = "Hi [EMAIL_2], see [docs]";
    for at in 0..=answer.len() {
        let (start, end) = answer.split_at(at);
        let pieces = stream(vec![Ok(start.to_owned()), Ok(end.to_owned())]).await?;
        let text: String = pieces.into_iter().collect::<Result<_, _>>()?;
        assert_eq!(text, "Hi ann@example.com, see [docs]", "split at {at}");
    }
    Ok(())
}

#[tokio::test]
async fn an_open_bracket_at_the_end_is_not_lost() -> anyhow::Result<()> {
    assert_eq!(
        stream(vec![Ok("a [EMAIL".to_owned())]).await?,
        [Ok("a ".to_owned()), Ok("[EMAIL".to_owned())]
    );
    Ok(())
}

#[tokio::test]
async fn an_error_ends_the_stream() -> anyhow::Result<()> {
    let pieces = stream(vec![Ok("a".to_owned()), Err(AiError::Declined)]).await?;
    assert_eq!(pieces, [Ok("a".to_owned()), Err(AiError::Declined)]);
    Ok(())
}
