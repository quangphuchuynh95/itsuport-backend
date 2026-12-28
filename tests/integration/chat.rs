//! Reporting a problem over the WebSocket (rules/B05, product plan §3).

use axum::http::Method;
use itsuport_core::db::new_id;
use serde_json::{Value, json};
use time::Duration;

use crate::common::{EMPLOYEE, HANDLER, TestApp, User};

async fn snapshot(app: &TestApp, user: &User, id: &str) -> anyhow::Result<Value> {
    Ok(app.get(&format!("/api/v1/conversations/{id}"), Some(user)).await?.1)
}

fn action(ticket: &Value) -> Value {
    json!({ "ticket_id": ticket["id"], "revision": ticket["revision"] })
}

#[tokio::test]
async fn a_report_goes_from_the_first_message_to_reopening() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (ann, handler) = (app.user(EMPLOYEE).await?, app.user(HANDLER).await?);
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    assert_eq!(chat.say("The VPN drops\nevery hour").await?["type"], "ack");
    let ticket = snapshot(&app, &ann, &id).await?["ticket"].clone();
    assert_eq!(
        (&ticket["title"], &ticket["status"]),
        (&json!("The VPN drops"), &json!("collecting"))
    );

    app.work().await?;
    let frames = chat.until("generation.started").await?;
    let started = &frames[frames.len() - 1]["data"];
    let frames = chat.until("message.created").await?;
    let (reply, before) = frames.split_last().ok_or_else(|| anyhow::anyhow!("no frames"))?;
    let streamed: String = before
        .iter()
        .filter(|frame| frame["type"] == "message.delta")
        .filter_map(|frame| frame["data"]["text"].as_str())
        .collect();
    assert_eq!(reply["data"]["text"], streamed);
    assert_eq!(reply["data"]["role"], "assistant");
    assert_eq!(reply["data"]["message_id"], started["message_id"]);

    let ticket = snapshot(&app, &ann, &id).await?["ticket"].clone();
    let stale = json!({ "ticket_id": ticket["id"], "revision": 0 });
    assert_eq!(chat.command("ticket.confirm", stale).await?["data"]["code"], "conflict");
    assert_eq!(chat.command("ticket.confirm", action(&ticket)).await?["type"], "ack");

    let ticket = snapshot(&app, &ann, &id).await?["ticket"].clone();
    assert_eq!(ticket["status"], "open");
    let path = format!("/api/v1/tickets/{}/status", ticket["id"].as_str().unwrap_or_default());
    let change = json!({ "to": "in_progress", "revision": ticket["revision"] });
    let (status, body) = app.call(Method::POST, &path, Some(&handler), change).await?;
    assert_eq!(status, 200, "{body}");
    // The first one is the submission.
    chat.until("ticket.updated").await?;
    let frames = chat.until("ticket.updated").await?;
    assert_eq!(frames[frames.len() - 1]["data"]["status"], "in_progress", "{frames:?}");

    for (command, status) in [("ticket.resolve", "resolved"), ("ticket.reopen", "open")] {
        let ticket = snapshot(&app, &ann, &id).await?["ticket"].clone();
        assert_eq!(chat.command(command, action(&ticket)).await?["type"], "ack");
        assert_eq!(snapshot(&app, &ann, &id).await?["ticket"]["status"], status);
    }
    Ok(())
}

#[tokio::test]
async fn a_repeated_command_changes_nothing() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    let (command, data) = (new_id(), json!({ "text": "VPN", "attachment_ids": [] }));
    let first = chat.command_as(&command, "message.send", data.clone()).await?;
    let again = chat.command_as(&command, "message.send", data).await?;
    assert_eq!(first["data"], again["data"]);
    let other = json!({ "text": "Mail", "attachment_ids": [] });
    let conflict = chat.command_as(&command, "message.send", other).await?;
    assert_eq!(conflict["data"]["code"], "idempotency_conflict");
    assert_eq!(app.events(&id).await?, ["message.created", "ticket.created"]);
    Ok(())
}

#[tokio::test]
async fn starting_a_report_twice_with_one_key_gives_one_report() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let start = async |body: Value| {
        let request = axum::http::Request::post("/api/v1/conversations")
            .header("origin", crate::common::ORIGIN)
            .header("cookie", &ann.cookie)
            .header("content-type", "application/json")
            .header("idempotency-key", "one")
            .body(axum::body::Body::from(body.to_string()))?;
        app.send(request).await
    };
    let request = || json!({ "project_id": crate::common::PROJECT });
    let first = start(request()).await?;
    assert_eq!(first.0, 201);
    assert_eq!(first, start(request()).await?);
    assert_eq!(
        start(json!({ "project_id": "other" })).await?.1["errors"][0]["code"],
        "idempotency_conflict"
    );
    Ok(())
}

#[tokio::test]
async fn a_new_connection_gets_exactly_what_it_missed() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    chat.say("VPN").await?;
    let seen = chat.last_seq;
    drop(chat);
    app.work().await?;

    let address = app.serve().await?;
    let mut chat = crate::common::ChatClient::connect(&address, &ann, &id, crate::common::ORIGIN).await?;
    // The client checks that nothing is missing or repeated.
    let missed = chat.resume(seen).await?;
    assert!(
        missed.iter().any(|frame| frame["data"]["role"] == "assistant"),
        "{missed:?}"
    );
    let latest = snapshot(&app, &ann, &id).await?["latest_seq"].as_i64();
    assert_eq!(latest, Some(chat.last_seq));

    let mut chat = crate::common::ChatClient::connect(&address, &ann, &id, crate::common::ORIGIN).await?;
    let resume = json!({ "v": 1, "type": "session.resume", "data": { "last_seq": 9999 } });
    chat.send_text(resume.to_string()).await?;
    assert_eq!(chat.next().await?["type"], "session.reset_required");
    Ok(())
}

#[tokio::test]
async fn a_chat_closes_but_its_ticket_does_not() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    chat.say("VPN").await?;
    app.work().await?;
    app.clock.advance(Duration::days(29));
    chat.say("Still").await?;
    app.work().await?;
    app.clock.advance(Duration::days(30));
    // The session of the test lives longer than the chat, unlike its idle time.
    let ann = app.sign_in(&ann.id).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    assert_eq!(chat.say("More").await?["data"]["code"], "chat_closed");
    assert_eq!(
        app.upload(&ann, &id, "log").await?.1["errors"][0]["code"],
        "chat_closed"
    );
    let state = snapshot(&app, &ann, &id).await?;
    assert_eq!(state["is_closed"], true);
    assert_eq!(
        chat.command("ticket.resolve", action(&state["ticket"])).await?["type"],
        "ack"
    );
    let state = snapshot(&app, &ann, &id).await?;
    assert_eq!(
        chat.command("ticket.reopen", action(&state["ticket"])).await?["type"],
        "ack"
    );
    assert_eq!(chat.say("More").await?["data"]["code"], "chat_closed");
    Ok(())
}

#[tokio::test]
async fn files_reach_the_ai_unless_switched_off() -> anyhow::Result<()> {
    for send in [true, false] {
        let app = TestApp::with(|config| config.ai.send_attachments = send).await?;
        let ann = app.user(EMPLOYEE).await?;
        let id = app.conversation(&ann).await?;
        let (_, file) = app.upload(&ann, &id, "ERROR 42").await?;
        let mut chat = app.chat(&ann, &id, 0).await?;
        let data = json!({ "text": "See the log", "attachment_ids": [file["id"]] });
        let sent = chat.command("message.send", data).await?;
        assert_eq!(sent["type"], "ack", "{sent}");
        app.work().await?;
        let prompts = format!("{:?}", app.ai.prompts());
        assert!(prompts.contains("app.log"));
        assert_eq!(prompts.contains("ERROR 42"), send);
    }
    Ok(())
}
