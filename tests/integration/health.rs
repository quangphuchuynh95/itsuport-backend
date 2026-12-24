use serde_json::json;

use crate::common::TestApp;

#[tokio::test]
async fn a_migrated_app_is_live_and_ready() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    assert_eq!(app.get("/healthz").await?, (200, json!({ "status": "ok" })));
    assert_eq!(app.get("/readyz").await?, (200, json!({ "status": "ok" })));
    Ok(())
}

#[tokio::test]
async fn an_unmigrated_or_closed_database_is_not_ready() -> anyhow::Result<()> {
    let app = TestApp::unmigrated().await?;
    let (status, body) = app.get("/readyz").await?;
    assert_eq!(status, 503);
    assert_eq!(body["errors"][0]["code"], "temporarily_unavailable");
    assert_eq!(app.get("/healthz").await?.0, 200);

    let app = TestApp::new().await?;
    app.db.close().await;
    assert_eq!(app.get("/readyz").await?.0, 503);
    Ok(())
}

#[tokio::test]
async fn unknown_paths_get_the_json_error_body() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (status, body) = app.get("/api/v1/nothing").await?;
    assert_eq!(status, 404);
    assert_eq!(body["errors"][0]["code"], "not_found");
    Ok(())
}
