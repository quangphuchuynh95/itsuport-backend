//! `app migrate`: applies the schema migrations.

use anyhow::Context;
use itsuport_core::db::Db;

/// # Errors
/// A migration fails.
pub async fn migrate(db: &Db) -> anyhow::Result<()> {
    itsuport_migration::up(db.writer())
        .await
        .context("cannot apply the migrations")?;
    tracing::info!("migrations applied");
    Ok(())
}
