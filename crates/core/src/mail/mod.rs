//! Outgoing mail behind our own trait (rules/A00 §2.1). `mail.driver` picks the adapter.

mod log;
mod smtp;

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;

use crate::config::{MailConfig, MailDriver};

pub use log::LogMailer;
pub use smtp::SmtpMailer;

/// One plain-text mail.
#[derive(Clone, PartialEq, Eq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// Shows only the subject: the body holds a link that works as a password.
impl Debug for Mail {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Mail")
            .field("subject", &self.subject)
            .finish_non_exhaustive()
    }
}

/// Whether `text` is a plain mail address, without a display name.
#[must_use]
pub fn is_address(text: &str) -> bool {
    text.len() <= 254 && text.parse::<lettre::Address>().is_ok()
}

/// Why a mail was not sent. The text never holds the recipient, the body or credentials.
#[derive(Debug, thiserror::Error)]
pub enum MailError {
    /// Trying again may help.
    #[error("mail is unavailable: {0}")]
    Unavailable(String),
    /// Trying again cannot help.
    #[error("mail was refused: {0}")]
    Refused(String),
}

#[async_trait]
pub trait Mailer: Send + Sync + Debug {
    async fn send(&self, mail: Mail) -> Result<(), MailError>;
    /// Whether the service answers and accepts the settings.
    async fn check(&self) -> Result<(), MailError>;
    /// Whether mails reach their recipients. `false` for drivers that only pretend.
    fn delivers(&self) -> bool {
        true
    }
}

/// The adapter that `mail.driver` names.
///
/// # Errors
/// The settings are missing or invalid.
pub fn build(config: &MailConfig) -> Result<Arc<dyn Mailer>, MailError> {
    match (config.driver, &config.smtp) {
        (MailDriver::Log, _) => Ok(Arc::new(LogMailer)),
        (MailDriver::Smtp, Some(smtp)) => Ok(Arc::new(SmtpMailer::new(&config.from, smtp)?)),
        (MailDriver::Smtp, None) => Err(MailError::Refused("[mail.smtp] is missing".to_owned())),
    }
}

#[cfg(test)]
mod tests;
