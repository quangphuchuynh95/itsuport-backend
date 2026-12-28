//! What leaves for the AI, and what comes back (rules/B07 §3).

use serde_json::json;

use crate::common::{EMPLOYEE, TestApp};

const EMAIL: &str = "bob@example.com";
const PHONE: &str = "0912345678";
const ADDRESS: &str = "10.20.30.40";
const PASSWORD: &str = "Tr0ub4dor";

#[tokio::test]
async fn the_ai_never_sees_sensitive_values() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let log = format!("connect {ADDRESS}\nuser={EMAIL}\npassword={PASSWORD}");
    let (_, file) = app.upload(&ann, &id, &log).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    let text = format!("{EMAIL} ({PHONE}) cannot sign in, password: {PASSWORD}");
    let data = json!({ "text": text, "attachment_ids": [file["id"]] });
    let sent = chat.command("message.send", data).await?;
    assert_eq!(sent["type"], "ack", "{sent}");
    app.work().await?;

    let prompts = app.ai.prompts();
    assert_eq!(prompts.len(), 2);
    let prompts = format!("{prompts:?}");
    for value in [EMAIL, PHONE, ADDRESS, PASSWORD] {
        assert!(!prompts.contains(value), "{value} was sent");
    }
    assert!(prompts.contains("connect [IP_"), "the log is still sent");

    let state = app.get(&format!("/api/v1/conversations/{id}"), Some(&ann)).await?.1;
    let masked = format!("{EMAIL} ({PHONE}) cannot sign in, password: [SECRET]");
    assert_eq!(state["ticket"]["title"], masked);
    let messages = state["messages"]["items"].as_array().cloned().unwrap_or_default();
    let of = |role: &str| messages.iter().find(|message| message["role"] == role).cloned();
    assert_eq!(
        of("employee").unwrap_or_default()["text"],
        text,
        "the chat keeps the original"
    );
    let reply = of("assistant").unwrap_or_default()["text"].to_string();
    assert!(reply.contains(EMAIL), "{reply}");
    assert!(!reply.contains(PASSWORD), "{reply}");
    Ok(())
}
