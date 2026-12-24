//! The `log` driver: sends nothing. The mail is logged at `debug`, links included, so it is for development only.

use async_trait::async_trait;

use super::{Mail, MailError, Mailer};

#[derive(Debug, Clone, Copy, Default)]
pub struct LogMailer;

#[async_trait]
impl Mailer for LogMailer {
    async fn send(&self, mail: Mail) -> Result<(), MailError> {
        tracing::info!(subject = %mail.subject, "mail not sent: mail.driver is `log`");
        tracing::debug!(to = %mail.to, text = %mail.text, "mail");
        Ok(())
    }

    async fn check(&self) -> Result<(), MailError> {
        Ok(())
    }

    fn delivers(&self) -> bool {
        false
    }
}
