//! What happens to reports without anyone doing it.

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::error::AppError;
use itsuport_tickets::ActorKind;
use serde_json::json;
use time::Duration;

use super::ChatServices;
use crate::repository::conversations;

/// Reports submitted per run; the next run goes on.
const BATCH: u32 = 200;

impl ChatServices {
    /// Submits reports that their author left while collecting (product plan §3).
    pub(crate) async fn submit_idle(&self) -> Result<(), AppError> {
        let context = &self.context;
        let idle = Duration::minutes(context.config.tickets.intake_idle_timeout_minutes);
        let before = context.clock.now().minus(idle);
        for id in conversations::idle(context.db.reader(), before, BATCH).await? {
            let mut tx = context.db.begin_write().await?;
            // The employee may have written in the meantime.
            let conversation = conversations::find(&mut *tx, &id).await?;
            if conversation.is_none_or(|conversation| conversation.last_message_at > before) {
                continue;
            }
            let event = context
                .tickets
                .submit_collecting(&mut tx, &id, ActorKind::System)
                .await?;
            tx.commit().await?;
            if let Some(event) = &event {
                context.tickets.committed(event);
            }
        }
        Ok(())
    }

    /// Deletes what the configured retention no longer allows. Without configuration nothing is deleted.
    pub(crate) async fn apply_retention(&self) -> Result<(), AppError> {
        let context = &self.context;
        let retention = &context.config.retention;
        let before = |days: i64| context.clock.now().minus(Duration::days(days));
        if let Some(days) = retention.closed_reports_days {
            for id in context.tickets.closed_before(before(days), u32::MAX).await? {
                context.attachments.delete_conversation_files(&id).await?;
                let mut tx = context.db.begin_write().await?;
                conversations::delete(&mut tx, &id).await?;
                let entry = AuditEntry {
                    actor_id: None,
                    action: "report.deleted",
                    subject_id: &id,
                    details: json!({ "reason": "retention" }),
                };
                audit::record(&mut tx, context.clock.now(), entry).await?;
                tx.commit().await?;
            }
        }
        if let Some(days) = retention.attachments_days {
            for id in context.tickets.closed_before(before(days), u32::MAX).await? {
                context.attachments.delete_conversation_files(&id).await?;
            }
        }
        Ok(())
    }
}
