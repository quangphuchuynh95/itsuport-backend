use super::*;
use crate::config::{SmtpConfig, SmtpEncryption};

fn mail() -> Mail {
    Mail {
        to: "employee@example.com".to_owned(),
        subject: "Contract test".to_owned(),
        text: "https://example.com/secret".to_owned(),
    }
}

/// What every adapter must do (rules/A00 §2.1).
async fn contract(mailer: &dyn Mailer) -> anyhow::Result<()> {
    mailer.check().await?;
    mailer.send(mail()).await?;
    Ok(())
}

fn smtp(port: u16) -> SmtpConfig {
    SmtpConfig {
        host: "127.0.0.1".to_owned(),
        port,
        encryption: SmtpEncryption::None,
        username: None,
        password: None,
        timeout_secs: 5,
    }
}

#[tokio::test]
async fn log_follows_the_contract() -> anyhow::Result<()> {
    contract(&LogMailer).await
}

#[tokio::test]
#[ignore = "needs the dev services (rules/A01 §3)"]
async fn smtp_follows_the_contract() -> anyhow::Result<()> {
    let mailer = SmtpMailer::new("IT <it@example.com>", &smtp(55445))?;
    contract(&mailer).await?;
    let mut wrong = mail();
    wrong.to = "not an address".to_owned();
    assert!(matches!(mailer.send(wrong).await, Err(MailError::Refused(_))));
    Ok(())
}

#[tokio::test]
async fn an_unreachable_server_can_be_retried() -> anyhow::Result<()> {
    let mailer = SmtpMailer::new("IT <it@example.com>", &smtp(9))?;
    assert!(matches!(mailer.send(mail()).await, Err(MailError::Unavailable(_))));
    Ok(())
}

#[test]
fn debug_hides_the_recipient_and_the_link() {
    let shown = format!("{:?}", mail());
    assert!(shown.contains("Contract test") && !shown.contains("example.com"));
}
