use axum::body::Body;
use axum::routing::{get, post};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use super::*;

async fn panics() -> &'static str {
    panic!("boom")
}

async fn hangs() {
    std::future::pending::<()>().await;
}

fn app() -> Router {
    let router = Router::new()
        .route("/ok", get(|| async { "ok" }))
        .route("/panic", get(panics))
        .route("/hang", get(hangs))
        .route("/echo", post(|body: String| async { body }));
    let config = HttpConfig {
        request_timeout_secs: 1,
        body_limit_bytes: 4,
    };
    apply(router, &config)
}

/// Status and error code of a failed request.
async fn failure(request: Request<Body>) -> anyhow::Result<(u16, String)> {
    let response = app().oneshot(request).await?;
    let status = response.status().as_u16();
    let body: Value = serde_json::from_slice(&response.into_body().collect().await?.to_bytes())?;
    Ok((
        status,
        body["errors"][0]["code"].as_str().unwrap_or_default().to_owned(),
    ))
}

fn get_request(path: &str) -> anyhow::Result<Request<Body>> {
    Ok(Request::get(path).body(Body::empty())?)
}

#[tokio::test]
async fn failures_outside_handlers_have_the_json_body() -> anyhow::Result<()> {
    assert_eq!(failure(get_request("/none")?).await?, (404, "not_found".to_owned()));
    assert_eq!(
        failure(get_request("/echo")?).await?,
        (405, "method_not_allowed".to_owned())
    );
    assert_eq!(
        failure(get_request("/panic")?).await?,
        (500, "internal_error".to_owned())
    );
    let large = Request::post("/echo").body(Body::from("12345"))?;
    assert_eq!(failure(large).await?, (413, "payload_too_large".to_owned()));
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn slow_requests_time_out() -> anyhow::Result<()> {
    assert_eq!(
        failure(get_request("/hang")?).await?,
        (408, "request_timeout".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn request_id_is_kept_or_created() -> anyhow::Result<()> {
    let sent = Request::get("/ok")
        .header(REQUEST_ID_HEADER, "abc")
        .body(Body::empty())?;
    let response = app().oneshot(sent).await?;
    assert_eq!(response.headers()[REQUEST_ID_HEADER], "abc");
    let response = app().oneshot(get_request("/ok")?).await?;
    assert_eq!(response.headers()[REQUEST_ID_HEADER].len(), 36);
    Ok(())
}
