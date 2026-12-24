//! Typed application config, loaded from a TOML file and env overrides (rules/A02 §1).

use std::path::{Path, PathBuf};
use std::time::Duration;

use figment::Figment;
use figment::providers::{Env, Format, Toml};
use serde::Deserialize;

/// System-wide config file location.
pub const SYSTEM_CONFIG_PATH: &str = "/etc/itsuport/config.toml";
/// Config file looked up in the working directory.
pub const LOCAL_CONFIG_PATH: &str = "config.toml";
/// Prefix of env variables that override config keys: `ITSUPORT_<SECTION>__<KEY>`.
pub const ENV_PREFIX: &str = "ITSUPORT_";

/// Why the config could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config file {0} given with --config does not exist")]
    ExplicitFileMissing(PathBuf),
    #[error("no config file found; looked for {}", display_paths(.0))]
    NoFileFound(Vec<PathBuf>),
    #[error("invalid config in {file}: {source}")]
    Invalid {
        file: PathBuf,
        #[source]
        source: Box<figment::Error>,
    },
}

fn display_paths(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The whole application config. One field per TOML table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppConfig {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub http: HttpConfig,
    pub database: DatabaseConfig,
    #[serde(default)]
    pub log: LogConfig,
}

/// `[server]`: where `serve` listens and how it stops.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub shutdown_grace_secs: u64,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 3520,
            shutdown_grace_secs: 30,
        }
    }
}

impl ServerConfig {
    #[must_use]
    pub fn shutdown_grace(&self) -> Duration {
        Duration::from_secs(self.shutdown_grace_secs)
    }
}

/// `[http]`: request limits.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct HttpConfig {
    pub request_timeout_secs: u64,
    pub body_limit_bytes: usize,
}

impl Default for HttpConfig {
    fn default() -> Self {
        Self {
            request_timeout_secs: 30,
            body_limit_bytes: 2 * 1024 * 1024,
        }
    }
}

impl HttpConfig {
    #[must_use]
    pub fn request_timeout(&self) -> Duration {
        Duration::from_secs(self.request_timeout_secs)
    }
}

/// `[database]`: the SQLite file and its pools (rules/B09).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DatabaseConfig {
    pub path: PathBuf,
    #[serde(default = "default_busy_timeout_ms")]
    pub busy_timeout_ms: u64,
    #[serde(default = "default_max_read_connections")]
    pub max_read_connections: u32,
}

fn default_busy_timeout_ms() -> u64 {
    5000
}

fn default_max_read_connections() -> u32 {
    8
}

impl DatabaseConfig {
    /// The defaults for `path`.
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self {
            path,
            busy_timeout_ms: default_busy_timeout_ms(),
            max_read_connections: default_max_read_connections(),
        }
    }

    #[must_use]
    pub fn busy_timeout(&self) -> Duration {
        Duration::from_millis(self.busy_timeout_ms)
    }
}

/// `[log]`: output format and levels.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    pub format: LogFormat,
    /// `tracing_subscriber::EnvFilter` directives.
    pub level: String,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            format: LogFormat::Json,
            level: "info".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Json,
    Pretty,
}

impl AppConfig {
    /// Finds the config file (`--config`, then the default locations) and loads it,
    /// with `ITSUPORT_*` env variables on top.
    ///
    /// # Errors
    /// No file found, the `--config` file is missing, or the merged config is invalid.
    pub fn load(explicit: Option<&Path>) -> Result<Self, ConfigError> {
        let defaults = [PathBuf::from(SYSTEM_CONFIG_PATH), PathBuf::from(LOCAL_CONFIG_PATH)];
        let file = find_config_file(explicit, &defaults)?;
        Self::from_file(&file)
    }

    /// Loads `file` with `ITSUPORT_*` env variables on top.
    ///
    /// # Errors
    /// The file is not valid TOML, has unknown keys, or a required value is missing or invalid.
    pub fn from_file(file: &Path) -> Result<Self, ConfigError> {
        Figment::new()
            .merge(Toml::file_exact(file))
            .merge(Env::prefixed(ENV_PREFIX).split("__"))
            .extract::<Self>()
            .map_err(|source| ConfigError::Invalid {
                file: file.to_owned(),
                source: Box::new(source),
            })
    }
}

/// Picks the config file: the explicit path when given (it must exist),
/// otherwise the first of `defaults` that exists.
///
/// # Errors
/// The explicit file is missing, or none of `defaults` exists.
pub fn find_config_file(explicit: Option<&Path>, defaults: &[PathBuf]) -> Result<PathBuf, ConfigError> {
    if let Some(path) = explicit {
        return if path.is_file() {
            Ok(path.to_owned())
        } else {
            Err(ConfigError::ExplicitFileMissing(path.to_owned()))
        };
    }
    defaults
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| ConfigError::NoFileFound(defaults.to_vec()))
}

#[cfg(test)]
mod samples_tests;
#[cfg(test)]
mod tests;
