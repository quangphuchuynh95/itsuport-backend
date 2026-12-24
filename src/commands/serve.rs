//! `app serve`: the HTTP server.

use std::future::Future;
use std::sync::Arc;

use anyhow::{Context, ensure};
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;

use crate::state::AppState;

/// Builds the app and serves it until `shutdown` completes.
///
/// # Errors
/// Migrations are pending, or the address cannot be bound.
pub async fn serve(
    config: AppConfig,
    db: Db,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    ensure!(
        itsuport_migration::is_current(db.reader()).await?,
        "migrations are pending; run `app migrate`"
    );
    let state = AppState {
        config: Arc::new(config),
        db,
    };
    let server = &state.config.server;
    let listener = crate::server::bind(server)
        .await
        .with_context(|| format!("cannot bind {}:{}", server.host, server.port))?;
    tracing::info!(address = %listener.local_addr()?, "server started");
    crate::server::serve(listener, crate::app::router(&state), shutdown, server.shutdown_grace()).await?;
    tracing::info!("server stopped");
    Ok(())
}
