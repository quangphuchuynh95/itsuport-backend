//! Periodic jobs and the operations CLI.

use itsuport_backend::cli::{JobsAction, KnowledgeAction};
use itsuport_backend::commands;
use serde_json::{Value, json};
use time::Duration;

use crate::common::{EMPLOYEE, HANDLER, TestApp};

#[tokio::test]
async fn an_abandoned_report_is_submitted() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    app.chat(&ann, &id, 0).await?.say("VPN").await?;
    app.work().await?;
    app.clock.advance(Duration::minutes(29));
    app.work_schedule().await?;
    let path = format!("/api/v1/conversations/{id}");
    assert_eq!(app.get(&path, Some(&ann)).await?.1["ticket"]["status"], "collecting");
    app.clock.advance(Duration::minutes(2));
    app.work_schedule().await?;
    let (_, state) = app.get(&path, Some(&ann)).await?;
    assert_eq!(state["ticket"]["status"], "open");
    assert_eq!(state["ticket"]["category_name"], "General");
    Ok(())
}

#[tokio::test]
async fn retention_deletes_only_what_is_configured() -> anyhow::Result<()> {
    for (days, kept) in [(None, true), (Some(10), false)] {
        let app = TestApp::with(|config| config.retention.closed_reports_days = days).await?;
        let (ann, handler) = (app.user(EMPLOYEE).await?, app.user(HANDLER).await?);
        let id = app.conversation(&ann).await?;
        let (_, file) = app.upload(&ann, &id, "log").await?;
        let mut chat = app.chat(&ann, &id, 0).await?;
        let data = json!({ "text": "VPN", "attachment_ids": [file["id"]] });
        chat.command("message.send", data).await?;
        app.work().await?;
        let path = format!("/api/v1/conversations/{id}");
        let ticket: Value = app.get(&path, Some(&ann)).await?.1["ticket"].clone();
        let act = json!({ "ticket_id": ticket["id"], "revision": ticket["revision"] });
        chat.command("ticket.resolve", act).await?;
        let (_, state) = app.get(&path, Some(&ann)).await?;
        let transition = format!("/api/v1/tickets/{}/status", ticket["id"].as_str().unwrap_or_default());
        let close = json!({ "to": "closed", "revision": state["ticket"]["revision"] });
        let closed = app
            .call(axum::http::Method::POST, &transition, Some(&handler), close)
            .await?;
        assert_eq!(closed.0, 200, "{}", closed.1);
        app.clock.advance(Duration::days(11));
        app.work_schedule().await?;
        for table in ["conversations", "tickets", "messages", "attachments"] {
            let query = sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}"));
            let count: i64 = sqlx::query_scalar(query).fetch_one(app.state.db.reader()).await?;
            assert_eq!(count > 0, kept, "{table} with {days:?}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn failed_jobs_are_listed_and_retried() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    sqlx::query(
        "INSERT INTO jobs (id, kind, payload, state, attempts, max_attempts, available_at, last_error, created_at)
         VALUES ('j1', 'session_cleanup', '{}', 'failed', 5, 5, ?1, 'disk full', ?1)",
    )
    .bind(itsuport_core::clock::Clock::now(&*app.clock))
    .execute(app.state.db.writer())
    .await?;
    let list = JobsAction::List {
        state: "failed".to_owned(),
    };
    let mut out = Vec::new();
    commands::jobs(&app.state, list, &mut out).await?;
    let text = String::from_utf8(out)?;
    assert!(text.contains("j1") && text.contains("disk full"), "{text}");
    let retry = || JobsAction::Retry { id: "j1".to_owned() };
    commands::jobs(&app.state, retry(), &mut Vec::new()).await?;
    assert!(commands::jobs(&app.state, retry(), &mut Vec::new()).await.is_err());
    assert!(app.worker.run_once().await?);
    Ok(())
}

#[tokio::test]
async fn documents_reach_the_ai() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let docs = app.folder.path().join("docs");
    std::fs::create_dir(&docs)?;
    std::fs::write(docs.join("vpn.md"), "# VPN guide\n\nRestart the tunnel service.")?;
    let import = KnowledgeAction::Import { directory: Some(docs) };
    commands::knowledge(&app.state, import, &mut Vec::new()).await?;
    let ann = app.user(EMPLOYEE).await?;
    let id = app.conversation(&ann).await?;
    app.chat(&ann, &id, 0).await?.say("My VPN is broken").await?;
    app.work().await?;
    assert!(format!("{:?}", app.ai.prompts()).contains("Restart the tunnel service"));
    Ok(())
}
