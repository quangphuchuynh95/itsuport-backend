//! Projects decide who sees what, and the AI stays with the report (rules/B10, B07 §6).

use axum::http::Method;
use itsuport_backend::cli::KnowledgeAction;
use itsuport_backend::commands;
use serde_json::{Value, json};

use crate::common::{ChatClient, EMPLOYEE, HANDLER, ORIGIN, PROJECT, TestApp, User, extraction};

const MANAGER: &[&str] = &["project.manage"];

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

async fn remove(app: &TestApp, manager: &User, user: &User) -> anyhow::Result<()> {
    let path = format!("/api/v1/admin/projects/{PROJECT}/members/{}", user.id);
    let (status, body) = app.call(Method::DELETE, &path, Some(manager), json!({})).await?;
    anyhow::ensure!(status == 204, "{status} {body}");
    Ok(())
}

#[tokio::test]
async fn a_removed_member_loses_everything_at_once() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let (handler, manager) = (app.user(HANDLER).await?, app.user(MANAGER).await?);
    let id = app.conversation(&ann).await?;
    let (_, file) = app.upload(&ann, &id, "log").await?;
    let address = app.serve().await?;
    let mut chat = ChatClient::connect(&address, &ann, &id, ORIGIN).await?;
    chat.resume(0).await?;
    let data = json!({ "text": "VPN", "attachment_ids": [file["id"]] });
    assert_eq!(chat.command("message.send", data).await?["type"], "ack");
    let snapshot = format!("/api/v1/conversations/{id}");
    let ticket = app.get(&snapshot, Some(&ann)).await?.1["ticket"].clone();
    let ticket_path = format!("/api/v1/tickets/{}", text(&ticket["id"]));
    let file_path = format!("/api/v1/attachments/{}", text(&file["id"]));
    assert_eq!(ticket["project_name"], "main");

    remove(&app, &manager, &ann).await?;
    remove(&app, &manager, &handler).await?;
    // Frames that were on their way come first.
    let end = loop {
        if let Err(error) = chat.next().await {
            break error.to_string();
        }
    };
    assert_eq!(end, "closed Some(1008)");
    assert!(ChatClient::connect(&address, &ann, &id, ORIGIN).await.is_err());
    for path in [&snapshot, &format!("{snapshot}/messages"), &ticket_path, &file_path] {
        assert_eq!(app.get(path, Some(&ann)).await?.0, 404, "{path}");
    }
    assert_eq!(app.upload(&ann, &id, "log").await?.0, 404);
    let own = app.get("/api/v1/conversations", Some(&ann)).await?.1;
    assert_eq!(own["items"], json!([]));
    let handler_paths = [
        ticket_path.clone(),
        format!("{ticket_path}/activity"),
        format!("{ticket_path}/conversation"),
        file_path,
    ];
    for path in &handler_paths {
        assert_eq!(app.get(path, Some(&handler)).await?.0, 404, "{path}");
    }
    let list = app.get("/api/v1/tickets?status=collecting", Some(&handler)).await?.1;
    assert_eq!(list["items"], json!([]));
    Ok(())
}

#[tokio::test]
async fn reports_need_an_active_project_of_the_caller() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    app.project("project-other", "other").await?;
    let ann = app.user(EMPLOYEE).await?;
    let start = async |body: Value| app.call(Method::POST, "/api/v1/conversations", Some(&ann), body).await;
    assert_eq!(start(json!({})).await?.0, 400);
    assert_eq!(start(json!({ "project_id": "project-other" })).await?.0, 400);
    sqlx::query("UPDATE projects SET active = 0 WHERE id = ?")
        .bind(PROJECT)
        .execute(app.state.db.writer())
        .await?;
    assert_eq!(start(json!({ "project_id": PROJECT })).await?.0, 400);
    let (_, own) = app.get("/api/v1/projects", Some(&ann)).await?;
    let own = own.as_array().cloned().unwrap_or_default();
    assert_eq!((own.len(), &own[0]["active"]), (1, &json!(false)));
    assert!(own[0].get("context").is_none(), "only managers read the context");
    let areas = "/api/v1/areas?project_id=project-other";
    assert_eq!(app.get(areas, Some(&ann)).await?.0, 404);
    Ok(())
}

#[tokio::test]
async fn off_topic_messages_get_only_the_fixed_text() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    let mut chat = app.chat(&ann, &id, 0).await?;
    let off_topic = "00000000-0000-7000-8000-000000000105";
    let fields = json!({
        "scope": "off_topic", "reply_language": "vi", "title": "A poem", "description": "Roses are red",
        "category_id": off_topic,
    });
    app.ai.push_extraction(Ok(extraction(fields)));
    chat.say("Viết cho tôi một bài thơ").await?;
    app.work().await?;
    assert_eq!(app.ai.prompts().len(), 1, "no second call");
    let state = app.get(&format!("/api/v1/conversations/{id}"), Some(&ann)).await?.1;
    let ticket = &state["ticket"];
    assert_eq!(ticket["title"], "Viết cho tôi một bài thơ", "the text stays");
    assert_eq!(ticket["category_name"], "Off-topic");
    let reply = state["messages"]["items"]
        .as_array()
        .and_then(|items| items.iter().find(|message| message["role"] == "assistant"))
        .cloned()
        .unwrap_or_default();
    assert!(text(&reply["text"]).starts_with("Tôi chỉ có thể"), "{state}");
    Ok(())
}

#[tokio::test]
async fn the_ai_knows_only_its_own_project() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    app.project("project-other", "other").await?;
    sqlx::raw_sql(
        "UPDATE projects SET context = 'Main uses Postgres.' WHERE key = 'main';
         UPDATE projects SET context = 'Other is secret.' WHERE key = 'other';
         INSERT INTO areas VALUES ('a1', 'project-main', 'Checkout', '', 0, 1, '', ''),
                                  ('a2', 'project-other', 'Payroll', '', 0, 1, '', '');",
    )
    .execute(app.state.db.writer())
    .await?;
    let docs = app.folder.path().join("docs");
    for (path, content) in [
        ("all.md", "# VPN\n\nShared VPN words."),
        ("main/a.md", "# VPN\n\nMain VPN words."),
        ("other/b.md", "# VPN\n\nHidden VPN words."),
        ("typo/c.md", "# VPN\n\nLost VPN words."),
    ] {
        let path = docs.join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(&docs))?;
        std::fs::write(path, content)?;
    }
    let mut out = Vec::new();
    let import = KnowledgeAction::Import { directory: Some(docs) };
    commands::knowledge(&app.state, import, &mut out).await?;
    let out = String::from_utf8(out)?;
    assert_eq!(out.matches("warning: no project has the key").count(), 1, "{out}");
    assert!(out.contains("typo"), "{out}");

    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    app.chat(&ann, &id, 0).await?.say("The VPN drops").await?;
    app.work().await?;
    let prompts = format!("{:?}", app.ai.prompts());
    for known in ["Main uses Postgres", "Checkout", "Shared VPN words", "Main VPN words"] {
        assert!(prompts.contains(known), "{known}");
    }
    for hidden in ["Other is secret", "Payroll", "Hidden VPN words", "Lost VPN words"] {
        assert!(!prompts.contains(hidden), "{hidden}");
    }
    Ok(())
}

#[tokio::test]
async fn a_project_with_reports_cannot_be_deleted() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    app.conversation(&ann).await?;
    let admin = app.user(&[]).await?;
    // The protected role of the migration has every permission.
    sqlx::query("UPDATE users SET role_id = (SELECT id FROM roles WHERE is_protected = 1) WHERE id = ?")
        .bind(&admin.id)
        .execute(app.state.db.writer())
        .await?;
    let create = json!({ "key": "new", "name": "New", "context": "Text" });
    let (status, new) = app
        .call(Method::POST, "/api/v1/admin/projects", Some(&admin), create)
        .await?;
    assert_eq!(status, 201, "{new}");
    let path = |id: &str| format!("/api/v1/admin/projects/{id}");
    let delete = async |id: &str| app.call(Method::DELETE, &path(id), Some(&admin), json!({})).await;
    assert_eq!(delete(text(&new["id"])).await?.0, 204);
    assert_eq!(delete(PROJECT).await?.0, 409);
    Ok(())
}

#[tokio::test]
async fn archiving_needs_its_permission_and_the_project() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (ann, handler) = (app.user(EMPLOYEE).await?, app.user(HANDLER).await?);
    let id = app.conversation(&ann).await?;
    app.chat(&ann, &id, 0).await?.say("VPN").await?;
    sqlx::query("UPDATE tickets SET status = 'closed'")
        .execute(app.state.db.writer())
        .await?;
    let snapshot = format!("/api/v1/conversations/{id}");
    let ticket = app.get(&snapshot, Some(&ann)).await?.1["ticket"].clone();
    let one = format!("/api/v1/tickets/{}/archive", text(&ticket["id"]));
    let all = "/api/v1/tickets/board/archive";
    let change = json!({ "archived": true, "revision": ticket["revision"] });
    let post =
        async |path: &str, user: &User, body: &Value| app.call(Method::POST, path, Some(user), body.clone()).await;
    assert_eq!(post(&one, &ann, &change).await?.0, 403);
    assert_eq!(post(all, &ann, &json!({})).await?.0, 403);

    let stranger = app.user(HANDLER).await?;
    remove(&app, &app.user(MANAGER).await?, &stranger).await?;
    assert_eq!(post(&one, &stranger, &change).await?.0, 404);
    assert_eq!(post(all, &stranger, &json!({})).await?.1, json!({ "archived": 0 }));
    assert_eq!(post(all, &handler, &json!({})).await?.1, json!({ "archived": 1 }));
    let list = app.get("/api/v1/tickets?archived=true", Some(&handler)).await?.1;
    assert_eq!(list["items"][0]["archived"], true, "{list}");
    Ok(())
}
