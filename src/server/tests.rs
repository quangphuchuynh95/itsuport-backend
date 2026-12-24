use std::future::pending;

use axum::routing::get;

use super::*;

async fn local_listener() -> io::Result<(TcpListener, String)> {
    let listener = bind(&ServerConfig {
        host: "127.0.0.1".to_owned(),
        port: 0,
        shutdown_grace_secs: 1,
        ..ServerConfig::default()
    })
    .await?;
    let address = format!("http://{}", listener.local_addr()?);
    Ok((listener, address))
}

/// Minimal HTTP/1.1 GET over a raw socket; returns the status line.
async fn status_line(address: &str, path: &str) -> anyhow::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let host = address.trim_start_matches("http://");
    let mut stream = tokio::net::TcpStream::connect(host).await?;
    stream
        .write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes())
        .await?;
    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    Ok(response.lines().next().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn serves_until_shutdown_then_returns() -> anyhow::Result<()> {
    let (listener, address) = local_listener().await?;
    let (stop, stopped) = oneshot::channel::<()>();
    let router = Router::new().route("/ok", get(|| async { "ok" }));
    let server = tokio::spawn(serve(
        listener,
        router,
        async {
            let _ = stopped.await;
        },
        Duration::from_secs(30),
    ));

    assert_eq!(status_line(&address, "/ok").await?, "HTTP/1.1 200 OK");
    let _ = stop.send(());
    server.await??;
    Ok(())
}

#[tokio::test]
async fn drops_requests_still_running_after_the_grace_period() -> anyhow::Result<()> {
    let (listener, address) = local_listener().await?;
    let (stop, stopped) = oneshot::channel::<()>();
    let (entered, handler_entered) = oneshot::channel::<()>();
    let entered = std::sync::Arc::new(std::sync::Mutex::new(Some(entered)));
    let router = Router::new().route(
        "/hang",
        get(move || {
            if let Some(entered) = entered.lock().ok().and_then(|mut e| e.take()) {
                let _ = entered.send(());
            }
            pending::<&'static str>()
        }),
    );
    let server = tokio::spawn(serve(
        listener,
        router,
        async {
            let _ = stopped.await;
        },
        Duration::ZERO,
    ));

    let client = tokio::spawn(async move { status_line(&address, "/hang").await });
    handler_entered.await?;
    let _ = stop.send(());
    // Returns although the handler never finishes.
    server.await??;
    client.abort();
    Ok(())
}
