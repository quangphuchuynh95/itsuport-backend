//! The audit log of admin and security events (rules/B02 §6).

use serde_json::Value;
use sqlx::SqliteConnection;

use crate::clock::Timestamp;
use crate::db::new_id;
use crate::error::AppError;

/// One audited action. `details` holds ids and settings, never message text, addresses or secrets.
#[derive(Debug, Clone)]
pub struct AuditEntry<'a> {
    /// The acting user; `None` for the CLI and the system.
    pub actor_id: Option<&'a str>,
    /// `<subject>.<past verb>`, e.g. `user.invited`.
    pub action: &'static str,
    pub subject_id: &'a str,
    pub details: Value,
}

/// Writes the entry in the transaction of the action.
///
/// # Errors
/// The insert fails.
pub async fn record(tx: &mut SqliteConnection, now: Timestamp, entry: AuditEntry<'_>) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO audit_log (id, actor_id, action, subject_id, details, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(new_id())
    .bind(entry.actor_id)
    .bind(entry.action)
    .bind(entry.subject_id)
    .bind(entry.details.to_string())
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}
