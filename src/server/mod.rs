//! Serves a router on a TCP listener with graceful shutdown (rules/A00 §6).

use std::future::{Future, pending};
use std::io;
use std::net::SocketAddr;
use std::time::Duration;

use axum::Router;
use itsuport_core::config::ServerConfig;
use tokio::net::TcpListener;
use tokio::sync::oneshot;

/// Binds `server.host:server.port`.
///
/// # Errors
/// The address is invalid or already in use.
pub async fn bind(config: &ServerConfig) -> io::Result<TcpListener> {
    TcpListener::bind((config.host.as_str(), config.port)).await
}

/// Serves `router` until `shutdown` completes. Then it stops accepting connections and lets
/// in-flight requests finish for at most `grace`; requests still running after that are dropped.
///
/// # Errors
/// The listener fails.
pub async fn serve(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = ()> + Send + 'static,
    grace: Duration,
) -> io::Result<()> {
    let (shutting_down, shutdown_started) = oneshot::channel::<()>();
    // The peer address is stored with new sessions (rules/B02).
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    let graceful = axum::serve(listener, service).with_graceful_shutdown(async move {
        shutdown.await;
        tracing::info!(
            grace_secs = grace.as_secs(),
            "shutting down; finishing in-flight requests"
        );
        // The receiver lives until `serve` returns.
        let _ = shutting_down.send(());
    });
    let grace_over = async {
        if shutdown_started.await.is_ok() {
            tokio::time::sleep(grace).await;
        } else {
            pending::<()>().await;
        }
    };
    tokio::select! {
        result = async { graceful.await } => result,
        () = grace_over => {
            tracing::warn!("grace period over; dropping in-flight requests");
            Ok(())
        }
    }
}

/// Completes on `SIGTERM` or Ctrl-C.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "cannot listen for Ctrl-C");
            pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "cannot listen for SIGTERM");
                pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

#[cfg(test)]
mod tests;
