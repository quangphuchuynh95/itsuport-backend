//! Questions to choose from, and reports that open by themselves (rules/B07 §6).

use serde_json::{Value, json};

use crate::common::{EMPLOYEE, HANDLER, TestApp, User, extraction};

async fn snapshot(app: &TestApp, user: &User, id: &str) -> anyhow::Result<Value> {
    Ok(app.get(&format!("/api/v1/conversations/{id}"), Some(user)).await?.1)
}

fn question(text: &str) -> Value {
    json!({ "text": text, "options": ["Today", "Earlier"], "multiple": false })
}

/// The status after one message that the AI judges with `fields`.
async fn status_after(fields: Value) -> anyhow::Result<Value> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    app.ai.push_extraction(Ok(extraction(fields)));
    app.chat(&ann, &id, 0).await?.say("VPN").await?;
    app.work().await?;
    Ok(snapshot(&app, &ann, &id).await?["ticket"]["status"].clone())
}

#[tokio::test]
async fn questions_arrive_with_the_reply_and_the_answer_opens_the_report() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (ann, handler) = (app.user(EMPLOYEE).await?, app.user(HANDLER).await?);
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    let asked = question("Since when?");
    let fields = json!({ "questions": [asked] });
    app.ai.push_extraction(Ok(extraction(fields.clone())));
    chat.say("VPN").await?;
    app.work().await?;
    chat.until("generation.started").await?;
    let frames = chat.until("message.created").await?;
    assert_eq!(frames[frames.len() - 1]["data"]["questions"], json!([asked]));
    let state = snapshot(&app, &ann, &id).await?;
    assert_eq!(state["ticket"]["status"], "collecting");
    assert_eq!(state["messages"]["items"][0]["questions"], json!([asked]));
    assert!(state["messages"]["items"][1].get("questions").is_none());

    // The AI asks the same again, so nothing is left to wait for.
    app.ai.push_extraction(Ok(extraction(fields)));
    chat.say("Since when? Today").await?;
    app.work().await?;
    assert!(format!("{:?}", app.ai.prompts()[2]).contains("- Since when? (Today / Earlier)"));
    let state = snapshot(&app, &ann, &id).await?;
    assert_eq!(state["ticket"]["status"], "open");
    assert!(state["messages"]["items"][0].get("questions").is_none());
    let ticket = state["ticket"]["id"].as_str().unwrap_or_default();
    let path = format!("/api/v1/tickets/{ticket}/activity");
    let activity = app.get(&path, Some(&handler)).await?.1;
    let submitted = activity["items"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["action"] == "submitted"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(submitted["actor"]["kind"], "ai", "{activity}");
    Ok(())
}

#[tokio::test]
async fn only_a_complete_report_opens() -> anyhow::Result<()> {
    let questions = json!([question("Since when?")]);
    for (fields, status) in [
        (json!({ "next_step": "submit" }), "open"),
        (json!({ "next_step": "ask" }), "open"),
        (json!({ "wants_human": true, "questions": questions }), "open"),
        (json!({ "questions": questions }), "collecting"),
        (json!({ "next_step": "solved" }), "collecting"),
        (json!({ "next_step": "submit", "scope": "off_topic" }), "collecting"),
        (json!({ "next_step": "unknown" }), "collecting"),
    ] {
        assert_eq!(status_after(fields.clone()).await?, status, "{fields}");
    }
    Ok(())
}

#[tokio::test]
async fn a_newer_message_or_a_stopped_reply_keeps_the_report_collecting() -> anyhow::Result<()> {
    for stop in [true, false] {
        let app = TestApp::new().await?;
        let ann = app.user(EMPLOYEE).await?;
        let id = app.conversation(&ann).await?;
        let mut chat = app.chat(&ann, &id, 0).await?;
        app.ai.push_extraction(Ok(extraction(json!({ "next_step": "submit" }))));
        chat.say("[fake:slow] VPN").await?;
        let worker = app.worker.clone();
        let running = tokio::spawn(async move { worker.run_once().await });
        let frames = chat.until("generation.started").await?;
        if stop {
            let generation = &frames[frames.len() - 1]["data"]["generation_id"];
            chat.command("generation.cancel", json!({ "generation_id": generation }))
                .await?;
        } else {
            chat.say("On Linux").await?;
        }
        running.await??;
        assert_eq!(snapshot(&app, &ann, &id).await?["ticket"]["status"], "collecting");
    }
    Ok(())
}
