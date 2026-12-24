//! `app config check`: the config was loaded; checks what it points to.

use std::io::Write;

use anyhow::{Context, ensure};
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;

use crate::state::Adapters;

/// Prints one line per check and never a config value. The AI is not called: a call costs money.
///
/// # Errors
/// A check fails.
pub async fn check_config(config: &AppConfig, db: &Db, out: &mut impl Write) -> anyhow::Result<()> {
    let adapters = Adapters::from_config(config)?;
    writeln!(out, "config: ok")?;
    ensure!(
        itsuport_migration::is_current(db.reader()).await?,
        "database: migrations are pending; run `app migrate`"
    );
    writeln!(out, "database: ok")?;
    adapters.storage.check().await.context("storage")?;
    writeln!(out, "storage: ok")?;
    adapters.mailer.check().await.context("mail")?;
    if adapters.mailer.delivers() {
        writeln!(out, "mail: ok")?;
    } else {
        writeln!(out, "mail: messages are only logged")?;
    }
    writeln!(out, "ai: {:?} (not called)", config.ai.driver)?;
    Ok(())
}
