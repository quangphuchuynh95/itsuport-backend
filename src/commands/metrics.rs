//! `/metrics` in the Prometheus format, on its own port of 127.0.0.1.

use std::future::Future;
use std::net::Ipv4Addr;

use anyhow::Context;
use axum::Router;
use axum::routing::get;
use metrics_exporter_prometheus::PrometheusBuilder;
use tokio::net::TcpListener;

/// Starts recording and serves until `shutdown` completes.
///
/// # Errors
/// The port is in use.
pub async fn serve(port: u16, shutdown: impl Future<Output = ()> + Send + 'static) -> anyhow::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .with_context(|| format!("cannot bind the metrics port {port}"))?;
    let recorder = PrometheusBuilder::new()
        .install_recorder()
        .context("cannot record metrics")?;
    let router = Router::new().route(
        "/metrics",
        get(move || async move {
            recorder.run_upkeep();
            recorder.render()
        }),
    );
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, router).with_graceful_shutdown(shutdown).await {
            tracing::error!(%error, "metrics stopped");
        }
    });
    Ok(())
}
