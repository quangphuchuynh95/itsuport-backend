//! From the first admin to a signed-in employee, over HTTP.

use axum::body::Body;
use axum::http::{Method, Request, header};
use serde_json::json;
use tower::ServiceExt;

use crate::common::{ORIGIN, TestApp, User};

#[tokio::test]
async fn the_first_admin_can_invite_and_disabling_ends_access() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let link = app
        .state
        .identity
        .bootstrap()
        .run("admin@example.com")
        .await?
        .unwrap_or_default();
    let token = link.rsplit('/').next().unwrap_or_default();
    let password = "correct horse battery";
    let accept = json!({ "token": token, "password": password });
    let path = "/api/v1/auth/invite/accept";
    assert!(app.call(Method::POST, path, None, accept.clone()).await?.0 < 300);
    assert_eq!(
        app.call(Method::POST, path, None, accept).await?.0,
        400,
        "a link works once"
    );

    let login = json!({ "email": "admin@example.com", "password": password });
    let request = Request::post("/api/v1/auth/local/login")
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(login.to_string()))?;
    let response = app.router.clone().oneshot(request).await?;
    let cookie = response.headers()[header::SET_COOKIE].to_str()?;
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite"));
    let admin = User {
        id: String::new(),
        cookie: cookie.split(';').next().unwrap_or_default().to_owned(),
    };
    let (status, me) = app.get("/api/v1/me", Some(&admin)).await?;
    assert_eq!(status, 200);
    let permissions = me["permissions"].as_array().map(Vec::len);
    assert_eq!(permissions, Some(itsuport_backend::modules::permissions().len()));

    let employee = app.user(&["report.view_own"]).await?;
    assert_eq!(app.get("/api/v1/me", Some(&employee)).await?.0, 200);
    let path = format!("/api/v1/admin/users/{}", employee.id);
    let (status, body) = app
        .call(Method::PATCH, &path, Some(&admin), json!({ "state": "disabled" }))
        .await?;
    assert_eq!(status, 200, "{body}");
    assert_eq!(app.get("/api/v1/me", Some(&employee)).await?.0, 401);
    Ok(())
}
