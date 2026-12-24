//! The `smtp` driver, through `lettre`.

use std::fmt;

use async_trait::async_trait;
use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use secrecy::ExposeSecret;

use super::{Mail, MailError, Mailer};
use crate::config::{SmtpConfig, SmtpEncryption};

pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    host: String,
}

/// Never shows the credentials.
impl fmt::Debug for SmtpMailer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SmtpMailer")
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

impl SmtpMailer {
    /// Connects only when sending.
    ///
    /// # Errors
    /// The sender address or the host is invalid.
    pub fn new(from: &str, config: &SmtpConfig) -> Result<Self, MailError> {
        type Transport = AsyncSmtpTransport<Tokio1Executor>;
        let invalid_host = |_| MailError::Refused("invalid mail.smtp.host".to_owned());
        let builder = match config.encryption {
            SmtpEncryption::Tls => Transport::relay(&config.host).map_err(invalid_host)?,
            SmtpEncryption::StartTls => Transport::starttls_relay(&config.host).map_err(invalid_host)?,
            SmtpEncryption::None => Transport::builder_dangerous(&config.host),
        };
        let mut builder = builder.port(config.port).timeout(Some(config.timeout()));
        if let (Some(username), Some(password)) = (&config.username, &config.password) {
            builder = builder.credentials(Credentials::new(username.clone(), password.expose_secret().to_owned()));
        }
        Ok(Self {
            transport: builder.build(),
            from: from
                .parse()
                .map_err(|_| MailError::Refused("invalid mail.from".to_owned()))?,
            host: config.host.clone(),
        })
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, mail: Mail) -> Result<(), MailError> {
        let to: Mailbox = mail
            .to
            .parse()
            .map_err(|_| MailError::Refused("invalid recipient address".to_owned()))?;
        let message = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(mail.subject)
            .header(ContentType::TEXT_PLAIN)
            .body(mail.text)
            .map_err(|_| MailError::Refused("cannot build the message".to_owned()))?;
        self.transport
            .send(message)
            .await
            .map(|_| ())
            .map_err(|error| failure(&error))
    }

    async fn check(&self) -> Result<(), MailError> {
        match self.transport.test_connection().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(MailError::Unavailable("the server did not answer NOOP".to_owned())),
            Err(error) => Err(failure(&error)),
        }
    }
}

/// A short reason without the server's reply, which can quote the recipient.
fn failure(error: &lettre::transport::smtp::Error) -> MailError {
    if error.is_permanent() {
        let code = error.status().map_or_else(String::new, |code| code.to_string());
        return MailError::Refused(format!("the server answered {code}"));
    }
    let reason = if error.is_timeout() {
        "timed out"
    } else if error.is_transient() {
        "the server asked to try again later"
    } else if error.is_tls() {
        "TLS failed"
    } else {
        "the connection failed"
    };
    MailError::Unavailable(reason.to_owned())
}
