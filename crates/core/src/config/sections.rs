//! The config tables of the app itself: server, database, sign-in, limits and jobs.

use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

/// `[app]`: what the installation is called and where users reach it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AppInfoConfig {
    /// The origin of the web app, without a trailing slash. Used in mails and as the allowed `Origin`.
    pub public_url: String,
    /// More origins that may send state-changing requests and open sockets.
    pub allowed_origins: Vec<String>,
    pub organization_name: String,
    /// The language the AI writes tickets in, as a language tag.
    pub ticket_language: String,
    pub ticket_reference_prefix: String,
}

impl Default for AppInfoConfig {
    fn default() -> Self {
        Self {
            public_url: "http://localhost:5173".to_owned(),
            allowed_origins: Vec::new(),
            organization_name: "IT".to_owned(),
            ticket_language: "en".to_owned(),
            ticket_reference_prefix: "IT".to_owned(),
        }
    }
}

impl AppInfoConfig {
    /// Whether browsers reach the app over HTTPS, so cookies can be `Secure`.
    #[must_use]
    pub fn is_https(&self) -> bool {
        self.public_url.starts_with("https://")
    }

    /// Whether a browser page at `origin` may change state.
    #[must_use]
    pub fn allows_origin(&self, origin: &str) -> bool {
        origin == self.public_url || self.allowed_origins.iter().any(|allowed| allowed == origin)
    }

    pub(super) fn check(&self) -> Result<(), String> {
        let is_origin = |url: &String| {
            url.strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .is_some_and(|host| !host.is_empty() && !host.contains('/'))
        };
        if std::iter::once(&self.public_url)
            .chain(&self.allowed_origins)
            .all(is_origin)
        {
            Ok(())
        } else {
            Err("app.public_url and app.allowed_origins must look like https://host[:port]".to_owned())
        }
    }
}

/// `[server]`: where `serve` listens and how it stops.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub shutdown_grace_secs: u64,
    /// Peers whose `X-Forwarded-For` is believed (rules/B01 §6).
    pub trusted_proxies: Vec<IpAddr>,
    /// Port of `/metrics`, always on 127.0.0.1. Absent: no metrics.
    pub metrics_port: Option<u16>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            port: 3520,
            shutdown_grace_secs: 30,
            trusted_proxies: Vec::new(),
            metrics_port: None,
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

/// `[auth]`: how long sessions and links live.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    pub invite_ttl_hours: i64,
    pub reset_ttl_minutes: i64,
    pub session_idle_hours: i64,
    pub session_absolute_hours: i64,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            invite_ttl_hours: 72,
            reset_ttl_minutes: 60,
            session_idle_hours: 24 * 7,
            session_absolute_hours: 24 * 30,
        }
    }
}

/// At most `max` requests per `window_secs`.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub max: u32,
    pub window_secs: u32,
}

/// `[rate_limit]`: throttles, each counted per account and per client address.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct RateLimitConfig {
    pub enabled: bool,
    pub login: Limit,
    pub forgot_password: Limit,
    /// Accepting an invite and resetting a password with a token.
    pub token: Limit,
    /// New reports of one user.
    pub report: Limit,
    /// Uploads of one user.
    pub upload: Limit,
    /// Chat messages of one user.
    pub message: Limit,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        let limit = |max, window_secs| Limit { max, window_secs };
        Self {
            enabled: true,
            login: limit(10, 300),
            forgot_password: limit(5, 900),
            token: limit(20, 300),
            report: limit(20, 3600),
            upload: limit(60, 600),
            message: limit(20, 60),
        }
    }
}

/// `[jobs]`: the embedded worker (rules/B03).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct JobsConfig {
    pub concurrency: usize,
    pub poll_interval_ms: u64,
    pub lease_secs: u32,
    pub max_attempts: u32,
    pub backoff_base_secs: u32,
    pub backoff_max_secs: u32,
}

impl Default for JobsConfig {
    fn default() -> Self {
        Self {
            concurrency: 4,
            poll_interval_ms: 1000,
            lease_secs: 60,
            max_attempts: 5,
            backoff_base_secs: 3,
            backoff_max_secs: 900,
        }
    }
}

impl JobsConfig {
    #[must_use]
    pub fn poll_interval(&self) -> Duration {
        Duration::from_millis(self.poll_interval_ms.max(10))
    }
}
