//! What happens when the AI, the server or the session fails (rules/B07 §3).

use axum::http::Method;
use itsuport_integrations::ai::AiError;
use serde_json::json;
use time::Duration;

use crate::common::{ChatClient, EMPLOYEE, ORIGIN, TestApp};

#[tokio::test]
async fn an_ai_outage_does_not_stop_a_report() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    app.ai.push_extraction(Err(AiError::Unavailable("down".to_owned())));
    chat.say("VPN").await?;
    app.work().await?;
    let frames = chat.until("generation.failed").await?;
    assert_eq!(frames[frames.len() - 1]["data"]["code"], "ai_unavailable");
    let path = format!("/api/v1/conversations/{id}");
    let (_, state) = app.get(&path, Some(&ann)).await?;
    assert_eq!(state["last_failure"], "ai_unavailable");

    assert_eq!(chat.command("generation.retry", json!({})).await?["type"], "ack");
    app.work().await?;
    let frames = chat.until("message.created").await?;
    assert_eq!(frames[frames.len() - 1]["data"]["role"], "assistant");
    assert_eq!(
        chat.command("generation.retry", json!({})).await?["data"]["code"],
        "conflict"
    );

    app.ai.push_extraction(Err(AiError::Declined));
    chat.say("More").await?;
    app.work().await?;
    let (_, state) = app.get(&path, Some(&ann)).await?;
    let ticket = &state["ticket"];
    let confirm = json!({ "ticket_id": ticket["id"], "revision": ticket["revision"] });
    assert_eq!(chat.command("ticket.confirm", confirm).await?["type"], "ack");
    Ok(())
}

#[tokio::test]
async fn unusable_fields_still_get_a_reply() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    app.ai.push_extraction(Ok(json!({ "title": 5 })));
    chat.say("VPN").await?;
    app.work().await?;
    let kinds = app.events(&id).await?;
    assert_eq!(
        kinds,
        [
            "message.created",
            "ticket.created",
            "generation.started",
            "message.created"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn the_employee_can_stop_the_ai() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    chat.say("[fake:slow] VPN").await?;
    let worker = app.worker.clone();
    let running = tokio::spawn(async move { worker.run_once().await });
    let frames = chat.until("generation.started").await?;
    let generation = &frames[frames.len() - 1]["data"]["generation_id"];
    let stop = json!({ "generation_id": generation });
    assert_eq!(chat.command("generation.cancel", stop.clone()).await?["type"], "ack");
    chat.until("generation.cancelled").await?;
    running.await??;
    assert_eq!(
        chat.command("generation.cancel", stop).await?["data"]["code"],
        "conflict"
    );
    Ok(())
}

#[tokio::test]
async fn a_message_sent_while_the_ai_writes_gets_an_answer_too() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    chat.say("[fake:slow] VPN").await?;
    let worker = app.worker.clone();
    let running = tokio::spawn(async move { worker.run_once().await });
    chat.until("generation.started").await?;
    chat.say("On Linux").await?;
    running.await??;
    app.work().await?;
    let prompts = app.ai.prompts();
    assert_eq!(prompts.len(), 4);
    assert!(format!("{:?}", prompts[3]).contains("On Linux"));
    Ok(())
}

#[tokio::test]
async fn a_generation_of_a_crashed_server_is_started_again() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    chat.say("[fake:slow] VPN").await?;
    let worker = app.worker.clone();
    let running = tokio::spawn(async move { worker.run_once().await });
    chat.until("generation.started").await?;
    running.abort();
    assert!(running.await.is_err());
    assert!(!app.worker.run_once().await?, "the lease still holds");
    app.clock.advance(Duration::minutes(5));
    app.work().await?;
    let events: Vec<String> = app.events(&id).await?.into_iter().skip(2).collect();
    let expected = [
        "generation.started",
        "generation.failed",
        "generation.started",
        "message.created",
    ];
    let without_ticket: Vec<&String> = events.iter().filter(|kind| *kind != "ticket.updated").collect();
    assert_eq!(without_ticket, expected);
    Ok(())
}

#[tokio::test]
async fn malformed_commands_are_refused() -> anyhow::Result<()> {
    let app = TestApp::with(|config| config.chat.max_frame_bytes = 1000).await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    let id_ = itsuport_core::db::new_id();
    for bad in [
        json!({ "v": 2, "type": "generation.retry", "id": id_, "data": {} }),
        json!({ "v": 1, "type": "generation.retry", "id": id_, "data": { "extra": 1 } }),
        json!({ "v": 1, "type": "generation.retry", "id": id_, "data": {}, "extra": 1 }),
        json!({ "v": 1, "type": "ticket.close", "id": id_, "data": {} }),
        json!({ "v": 1, "type": "generation.retry", "id": "not-a-uuid", "data": {} }),
        json!({ "v": 1, "type": "generation.retry", "data": {} }),
        json!({ "v": 1, "type": "message.send", "id": id_, "data": { "text": " ", "attachment_ids": [] } }),
        json!({ "v": 1, "type": "message.send", "id": id_, "data": { "text": "x", "attachment_ids": ["forged"] } }),
    ] {
        chat.send_text(bad.to_string()).await?;
        let reply = chat.next().await?;
        assert_eq!(reply["type"], "error", "{bad}");
    }
    assert!(app.events(&id).await?.is_empty());
    assert!(
        chat.say(&"x".repeat(2000)).await.is_err(),
        "a large frame ends the connection"
    );
    Ok(())
}

#[tokio::test]
async fn sockets_end_with_the_access_of_their_user() -> anyhow::Result<()> {
    let app = TestApp::with(|config| config.chat.max_sockets_per_user = 1).await?;
    let (ann, admin) = (app.user(EMPLOYEE).await?, app.user(&["user.manage"]).await?);
    let id = app.conversation(&ann).await?;
    let address = app.serve().await?;
    let mut chat = ChatClient::connect(&address, &ann, &id, ORIGIN).await?;
    chat.resume(0).await?;
    assert!(
        ChatClient::connect(&address, &ann, &id, ORIGIN).await.is_err(),
        "too many sockets"
    );
    let path = format!("/api/v1/admin/users/{}", ann.id);
    let (status, body) = app
        .call(Method::PATCH, &path, Some(&admin), json!({ "state": "disabled" }))
        .await?;
    assert_eq!(status, 200, "{body}");
    let end = chat.next().await.err().map(|error| error.to_string());
    assert_eq!(end.as_deref(), Some("closed Some(1008)"));
    assert!(ChatClient::connect(&address, &ann, &id, ORIGIN).await.is_err());
    Ok(())
}
