use serde_json::json;

use crate::common::TestApp;

#[tokio::test]
async fn a_migrated_app_is_live_and_ready() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    assert_eq!(app.get("/healthz", None).await?, (200, json!({ "status": "ok" })));
    assert_eq!(app.get("/readyz", None).await?, (200, json!({ "status": "ok" })));
    Ok(())
}

#[tokio::test]
async fn an_app_without_its_database_or_storage_is_not_ready() -> anyhow::Result<()> {
    let app = TestApp::unmigrated(|_| ()).await?;
    let (status, body) = app.get("/readyz", None).await?;
    assert_eq!(status, 503);
    assert_eq!(body["errors"][0]["code"], "temporarily_unavailable");
    assert_eq!(app.get("/healthz", None).await?.0, 200);

    let app = TestApp::new().await?;
    // A file where the folder should be.
    let files = app.folder.path().join("files");
    std::fs::remove_dir_all(&files).ok();
    std::fs::write(&files, "")?;
    assert_eq!(app.get("/readyz", None).await?.0, 503);

    let app = TestApp::new().await?;
    app.state.db.close().await;
    assert_eq!(app.get("/readyz", None).await?.0, 503);
    Ok(())
}

#[tokio::test]
async fn unknown_paths_get_the_json_error_body() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (status, body) = app.get("/api/v1/nothing", None).await?;
    assert_eq!(status, 404);
    assert_eq!(body["errors"][0]["code"], "not_found");
    Ok(())
}
