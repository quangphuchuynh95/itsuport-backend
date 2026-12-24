//! The config tables of the third-party services in this crate: mail and object storage (rules/A00 §2.1).

use std::path::PathBuf;
use std::time::Duration;

use secrecy::SecretString;
use serde::Deserialize;

/// `[mail]`: invites and password resets.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MailConfig {
    pub driver: MailDriver,
    /// `Name <address>`.
    pub from: String,
    /// Required with `driver = "smtp"`.
    pub smtp: Option<SmtpConfig>,
}

impl Default for MailConfig {
    fn default() -> Self {
        Self {
            driver: MailDriver::Log,
            from: "IT Support <it-support@localhost>".to_owned(),
            smtp: None,
        }
    }
}

impl MailConfig {
    pub(super) fn check(&self) -> Result<(), String> {
        if self.driver == MailDriver::Smtp && self.smtp.is_none() {
            return Err("[mail.smtp] is required with mail.driver = \"smtp\"".to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MailDriver {
    /// Sends nothing; the mail is written to the log at `debug`.
    Log,
    Smtp,
}

/// `[mail.smtp]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub encryption: SmtpEncryption,
    pub username: Option<String>,
    pub password: Option<SecretString>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

impl SmtpConfig {
    #[must_use]
    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs)
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SmtpEncryption {
    /// Plain text, for a local relay only.
    None,
    #[default]
    StartTls,
    Tls,
}

/// `[storage]`: where attachments are kept (rules/B04).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub driver: StorageDriver,
    /// The folder of the `local` driver.
    pub local_dir: PathBuf,
    /// Required with `driver = "s3"`.
    pub s3: Option<S3Config>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            driver: StorageDriver::Local,
            local_dir: PathBuf::from("data/objects"),
            s3: None,
        }
    }
}

impl StorageConfig {
    pub(super) fn check(&self) -> Result<(), String> {
        if self.driver == StorageDriver::S3 && self.s3.is_none() {
            return Err("[storage.s3] is required with storage.driver = \"s3\"".to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum StorageDriver {
    Local,
    S3,
}

/// `[storage.s3]`: any S3-compatible service.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    #[serde(default)]
    pub path_style: bool,
    pub access_key: String,
    pub secret_key: SecretString,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

impl S3Config {
    #[must_use]
    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs)
    }
}

fn default_timeout_secs() -> u64 {
    30
}
