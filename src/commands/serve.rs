//! `app serve`: the HTTP server, the sockets and the embedded worker.

use std::future::Future;

use anyhow::{Context, ensure};
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;
use tokio_util::sync::CancellationToken;

use super::metrics;
use crate::state::{Adapters, AppState};

/// Builds the app and serves it until `shutdown` completes.
///
/// # Errors
/// Migrations are pending, an adapter is misconfigured, or an address cannot be bound.
pub async fn serve(
    config: AppConfig,
    db: Db,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    ensure!(
        itsuport_migration::is_current(db.reader()).await?,
        "migrations are pending; run `app migrate`"
    );
    let adapters = Adapters::from_config(&config)?;
    let state = AppState::new(config, db, adapters);
    let server = &state.config.server;
    let stopping = CancellationToken::new();
    // Bound before anything runs, so a port in use stops the start.
    let listener = crate::server::bind(server)
        .await
        .with_context(|| format!("cannot bind {}:{}", server.host, server.port))?;
    if let Some(port) = server.metrics_port {
        metrics::serve(port, stopping.clone().cancelled_owned()).await?;
    }
    tracing::info!(address = %listener.local_addr()?, "server started");
    let grace = server.shutdown_grace();
    let worker = tokio::spawn(state.worker().run(stopping.clone().cancelled_owned(), grace));
    let chat = state.chat.clone();
    let signal = {
        let stopping = stopping.clone();
        async move {
            shutdown.await;
            // Clients of a closed socket connect again and resume.
            chat.close_sockets();
            stopping.cancel();
        }
    };
    let outcome = crate::server::serve(listener, crate::app::router(&state), signal, grace).await;
    // Also after a failed listener.
    stopping.cancel();
    worker.await.context("the worker stopped unexpectedly")?;
    outcome?;
    tracing::info!("server stopped");
    Ok(())
}
