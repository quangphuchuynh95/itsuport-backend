//! Typed application config, loaded from a TOML file and env overrides (rules/A02 §1).

mod ai;
mod chat;
mod sections;
mod services;

use std::path::{Path, PathBuf};

use figment::Figment;
use figment::providers::{Env, Format, Toml};
use serde::Deserialize;

pub use ai::{AiConfig, AiDriver, AiEffort};
pub use chat::{AttachmentsConfig, ChatConfig, KnowledgeConfig, RetentionConfig, TicketsConfig};
pub use sections::{
    AppInfoConfig, AuthConfig, DatabaseConfig, HttpConfig, JobsConfig, Limit, LogConfig, LogFormat, RateLimitConfig,
    ServerConfig,
};
pub use services::{MailConfig, MailDriver, S3Config, SmtpConfig, SmtpEncryption, StorageConfig, StorageDriver};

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
    #[error("invalid config: {0}")]
    Inconsistent(String),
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
    pub app: AppInfoConfig,
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub http: HttpConfig,
    pub database: DatabaseConfig,
    #[serde(default)]
    pub log: LogConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub rate_limit: RateLimitConfig,
    #[serde(default)]
    pub jobs: JobsConfig,
    #[serde(default)]
    pub mail: MailConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub attachments: AttachmentsConfig,
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default)]
    pub knowledge: KnowledgeConfig,
    #[serde(default)]
    pub tickets: TicketsConfig,
    #[serde(default)]
    pub chat: ChatConfig,
    #[serde(default)]
    pub retention: RetentionConfig,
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
        let config = Figment::new()
            .merge(Toml::file_exact(file))
            .merge(Env::prefixed(ENV_PREFIX).split("__"))
            .extract::<Self>()
            .map_err(|source| ConfigError::Invalid {
                file: file.to_owned(),
                source: Box::new(source),
            })?;
        config.validate()?;
        Ok(config)
    }

    /// The defaults with the database at `path`.
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self {
            app: AppInfoConfig::default(),
            server: ServerConfig::default(),
            http: HttpConfig::default(),
            database: DatabaseConfig::at(path),
            log: LogConfig::default(),
            auth: AuthConfig::default(),
            rate_limit: RateLimitConfig::default(),
            jobs: JobsConfig::default(),
            mail: MailConfig::default(),
            storage: StorageConfig::default(),
            attachments: AttachmentsConfig::default(),
            ai: AiConfig::default(),
            knowledge: KnowledgeConfig::default(),
            tickets: TicketsConfig::default(),
            chat: ChatConfig::default(),
            retention: RetentionConfig::default(),
        }
    }

    /// The rules that span several keys.
    fn validate(&self) -> Result<(), ConfigError> {
        [
            self.app.check(),
            self.mail.check(),
            self.storage.check(),
            self.ai.check(),
            self.chat.check(),
        ]
        .into_iter()
        .collect::<Result<(), String>>()
        .map_err(ConfigError::Inconsistent)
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
