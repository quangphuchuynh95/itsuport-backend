//! Tracing subscriber setup: JSON or pretty output, levels from `log.level` (rules/A02 §3).

use tracing::Subscriber;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;

use crate::config::{LogConfig, LogFormat};

#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    #[error("invalid log.level `{level}`: {source}")]
    InvalidLevel {
        level: String,
        #[source]
        source: tracing_subscriber::filter::ParseError,
    },
    #[error("a global tracing subscriber is already installed")]
    AlreadyInstalled(#[from] tracing::subscriber::SetGlobalDefaultError),
}

/// Builds the subscriber described by `config` without installing it.
///
/// # Errors
/// `log.level` is not valid `EnvFilter` syntax.
pub fn subscriber(config: &LogConfig) -> Result<Box<dyn Subscriber + Send + Sync>, TelemetryError> {
    let filter = EnvFilter::try_new(&config.level).map_err(|source| TelemetryError::InvalidLevel {
        level: config.level.clone(),
        source,
    })?;
    let registry = tracing_subscriber::registry().with(filter);
    Ok(match config.format {
        LogFormat::Json => Box::new(
            registry.with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_current_span(true)
                    .with_span_list(false),
            ),
        ),
        LogFormat::Pretty => Box::new(registry.with(tracing_subscriber::fmt::layer())),
    })
}

/// Installs the subscriber described by `config` as the global default. Call once per process.
///
/// # Errors
/// `log.level` is invalid, or a global subscriber is already installed.
pub fn init(config: &LogConfig) -> Result<(), TelemetryError> {
    tracing::subscriber::set_global_default(subscriber(config)?)?;
    Ok(())
}

#[cfg(test)]
mod tests;
