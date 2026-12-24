//! `app config check`: the config was loaded; checks what it points to.

use std::io::Write;

use anyhow::ensure;
use itsuport_core::db::Db;

/// Prints one line per check and never a config value.
///
/// # Errors
/// A check fails.
pub async fn check_config(db: &Db, out: &mut impl Write) -> anyhow::Result<()> {
    writeln!(out, "config: ok")?;
    ensure!(
        itsuport_migration::is_current(db.reader()).await?,
        "database: migrations are pending; run `app migrate`"
    );
    writeln!(out, "database: ok")?;
    Ok(())
}
