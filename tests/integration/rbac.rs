//! The RBAC matrix (rules/B02 §5): every route and command against every permission, and foreign ownership.

use axum::body::Body;
use axum::http::{Method, Request, header};
use itsuport_backend::modules;
use itsuport_chat::command_permissions;
use itsuport_core::auth::Guard;
use serde_json::json;

use crate::common::{ChatClient, EMPLOYEE, HANDLER, TestApp};

#[tokio::test]
async fn every_route_asks_for_its_permission() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (_, api) = modules::routes(&app.state).into_parts();
    let (_, sockets) = modules::ws_routes(&app.state).into_parts();
    let routes = api.iter().map(|route| ("/api/v1", route));
    let mut checked = 0;
    for (prefix, route) in routes.chain(sockets.iter().map(|route| ("/ws/v1", route))) {
        let path = format!(
            "{prefix}{}",
            route.path.replace("{id}", "unknown").replace("{user_id}", "unknown")
        );
        let label = format!("{} {path}", route.method);
        let call = async |permissions: Option<&[&str]>| -> anyhow::Result<u16> {
            let user = match permissions {
                Some(permissions) => Some(app.user(permissions).await?),
                None => None,
            };
            Ok(app.call(route.method.clone(), &path, user.as_ref(), json!({})).await?.0)
        };
        if route.guard == Guard::Public {
            assert!(![401, 403].contains(&call(None).await?), "{label} is public");
            continue;
        }
        assert_eq!(call(None).await?, 401, "{label} without a session");
        let without = route.guard != Guard::SignedIn;
        assert_eq!(call(Some(&[])).await? == 403, without, "{label} without permissions");
        for permission in modules::permissions() {
            let allowed = match route.guard {
                Guard::AnyOf(permissions) => permissions.contains(&permission),
                _ => true,
            };
            let status = call(Some(&[permission])).await?;
            assert_eq!(status != 403, allowed, "{label} with {permission}: {status}");
            assert!(status < 500 && status != 401, "{label} with {permission}: {status}");
            checked += 1;
        }
    }
    assert!(checked > 300, "the matrix is complete: {checked}");
    Ok(())
}

#[tokio::test]
async fn every_command_asks_for_its_permission() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let address = app.serve().await?;
    let starter = app.user(EMPLOYEE).await?;
    for extra in modules::permissions() {
        let permissions: std::collections::BTreeSet<&str> = ["report.view_own", extra].into();
        let user = app.user(&permissions.into_iter().collect::<Vec<_>>()).await?;
        let conversation = app.conversation(&starter).await?;
        sqlx::query("UPDATE conversations SET owner_id = ? WHERE id = ?")
            .bind(&user.id)
            .bind(&conversation)
            .execute(app.state.db.writer())
            .await?;
        let mut chat = ChatClient::connect(&address, &user, &conversation, crate::common::ORIGIN).await?;
        chat.resume(0).await?;
        for (command, permission) in command_permissions() {
            let kind = command["type"].as_str().unwrap_or_default();
            let reply = chat.command(kind, command["data"].clone()).await?;
            let allowed = permission == "report.view_own" || permission == extra;
            assert_eq!(
                reply["data"]["code"] != "forbidden",
                allowed,
                "{kind} with {extra}: {reply}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn reports_of_others_do_not_exist() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let (ann, bob, handler) = (
        app.user(EMPLOYEE).await?,
        app.user(EMPLOYEE).await?,
        app.user(HANDLER).await?,
    );
    let conversation = app.conversation(&ann).await?;
    let (_, file) = app.upload(&ann, &conversation, "log").await?;
    let mut chat = app.chat(&ann, &conversation, 0).await?;
    let data = json!({ "text": "VPN", "attachment_ids": [file["id"]] });
    assert_eq!(chat.command("message.send", data).await?["type"], "ack");
    let (_, snapshot) = app
        .get(&format!("/api/v1/conversations/{conversation}"), Some(&ann))
        .await?;
    let ticket = snapshot["ticket"]["id"].as_str().unwrap_or_default();
    let file = file["id"].as_str().unwrap_or_default();

    let own = [
        format!("/api/v1/conversations/{conversation}"),
        format!("/api/v1/conversations/{conversation}/messages"),
        format!("/api/v1/tickets/{ticket}"),
        format!("/api/v1/attachments/{file}"),
    ];
    for path in &own {
        assert_eq!(app.get(path, Some(&ann)).await?.0, 200, "{path}");
        assert_eq!(app.get(path, Some(&bob)).await?.0, 404, "{path}");
    }
    assert_eq!(app.upload(&bob, &conversation, "log").await?.0, 404);
    assert_eq!(app.get(&own[2], Some(&handler)).await?.0, 200);
    assert_eq!(app.get(&own[3], Some(&handler)).await?.0, 200);
    let path = format!("/api/v1/tickets/{ticket}/conversation");
    assert_eq!(app.get(&path, Some(&handler)).await?.1["items"][0]["text"], "VPN");
    let (_, list) = app.get("/api/v1/conversations", Some(&bob)).await?;
    assert_eq!(list["items"], json!([]));

    let address = app.serve().await?;
    let foreign = ChatClient::connect(&address, &bob, &conversation, crate::common::ORIGIN).await;
    assert!(foreign.is_err());
    let theirs = app.conversation(&bob).await?;
    let mut chat = app.chat(&bob, &theirs, 0).await?;
    let action = json!({ "ticket_id": ticket, "revision": 1 });
    assert_eq!(
        chat.command("ticket.resolve", action).await?["data"]["code"],
        "not_found"
    );
    let data = json!({ "text": "x", "attachment_ids": [file] });
    assert_eq!(chat.command("message.send", data).await?["type"], "error");
    Ok(())
}

#[tokio::test]
async fn pages_of_other_origins_cannot_act() -> anyhow::Result<()> {
    let app = TestApp::new().await?;
    let ann = app.user(EMPLOYEE).await?;
    let conversation = app.conversation(&ann).await?;
    let post = |origin: Option<&str>| {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/auth/logout")
            .header(header::COOKIE, &ann.cookie);
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        request.body(Body::empty())
    };
    assert_eq!(app.send(post(Some("https://evil.example"))?).await?.0, 403);
    assert_eq!(app.send(post(None)?).await?.0, 403);
    let address = app.serve().await?;
    let socket = ChatClient::connect(&address, &ann, &conversation, "https://evil.example").await;
    assert!(socket.is_err());
    Ok(())
}
