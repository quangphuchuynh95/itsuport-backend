use futures_util::TryStreamExt;
use serde_json::json;

use super::*;

fn prompt(messages: &[&str]) -> Prompt {
    let mut turns = Vec::new();
    for &text in messages {
        for (role, text) in [(Role::User, text), (Role::Assistant, "ok")] {
            turns.push(Turn {
                role,
                parts: vec![Part::Text(text.to_owned())],
            });
        }
    }
    turns.pop();
    Prompt {
        system: String::new(),
        turns,
    }
}

#[tokio::test]
async fn the_fake_follows_any_schema() -> anyhow::Result<()> {
    let schema = json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "area_id": { "anyOf": [{ "type": "string", "enum": ["a"] }, { "type": "null" }] },
            "steps": { "type": "array", "items": { "type": "string" } },
            "ready": { "type": "boolean" },
        },
    });
    let ai = FakeAi::new();
    let first = ai.extract(&prompt(&["VPN"]), &schema).await?;
    assert_eq!(
        first,
        json!({ "title": "VPN", "area_id": null, "steps": [], "ready": false })
    );
    assert_eq!(ai.extract(&prompt(&["VPN", "Linux"]), &schema).await?["ready"], true);
    Ok(())
}

#[tokio::test]
async fn the_fake_fails_on_request_and_follows_its_script() -> anyhow::Result<()> {
    let ai = FakeAi::new();
    assert_eq!(
        ai.extract(&prompt(&["[fake:decline] x"]), &json!({})).await,
        Err(AiError::Declined)
    );
    assert!(ai.stream_text(&prompt(&["[fake:fail]"])).await.is_err());
    ai.push_text(Ok("one two"));
    let pieces: Vec<String> = ai.stream_text(&prompt(&["hi"])).await?.try_collect().await?;
    assert_eq!(pieces, ["one ", "two"]);
    assert_eq!(ai.prompts().len(), 3);
    Ok(())
}

#[test]
fn the_real_provider_needs_a_key() {
    let config = AiConfig {
        driver: AiDriver::Anthropic,
        ..AiConfig::default()
    };
    assert!(matches!(build(&config), Err(AiError::Refused(_))));
}
