//! What handlers do to a ticket.

use itsuport_core::auth::CurrentUser;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_taxonomy::TaxonomyKind;
use sqlx::SqliteConnection;

use super::TicketServices;
use super::write::check_revision;
use crate::dto::{ActorKind, StatusChange, Ticket, TicketUpdate};
use crate::repository::{self, TicketRow};

impl TicketServices {
    /// A ticket that the caller may work on as a handler.
    pub(super) async fn for_handler(
        &self,
        tx: &mut SqliteConnection,
        caller: &CurrentUser,
        id: &str,
        revision: i64,
    ) -> Result<TicketRow, AppError> {
        let row = repository::find(tx, id).await?.ok_or(ErrorCode::NotFound)?;
        self.check_visible(caller, &row).await?;
        check_revision(&row, revision)?;
        Ok(row)
    }

    /// A handler's edit. The edited fields are theirs from now on.
    pub(crate) async fn edit(&self, caller: &CurrentUser, id: &str, change: TicketUpdate) -> Result<Ticket, AppError> {
        change.check()?;
        let mut tx = self.db.begin_write().await?;
        let before = self.for_handler(&mut tx, caller, id, change.revision).await?;
        let mut after = before.clone();
        change.apply(&mut after.content);
        for (kind, field, old, new) in [
            (
                TaxonomyKind::Areas,
                "area_id",
                &before.content.area_id,
                &after.content.area_id,
            ),
            (
                TaxonomyKind::Categories,
                "category_id",
                &before.content.category_id,
                &after.content.category_id,
            ),
            (
                TaxonomyKind::Priorities,
                "priority_id",
                &before.content.priority_id,
                &after.content.priority_id,
            ),
        ] {
            let Some(new) = new.as_deref().filter(|&new| Some(new) != old.as_deref()) else {
                continue;
            };
            let entry = self
                .taxonomy
                .find_active(&mut tx, kind, &before.project_id, new)
                .await?;
            if entry.is_none() {
                return Err(AppError::field(field));
            }
        }
        let actor = (ActorKind::Handler, Some(caller.id.as_str()));
        let event = self.store(&mut tx, &before, after, actor, "fields_edited").await?;
        for field in event.iter().flat_map(|event| &event.changed_fields) {
            repository::lock_field(&mut tx, id, field, &caller.id, self.clock.now()).await?;
        }
        tx.commit().await?;
        if let Some(event) = &event {
            self.committed(event);
        }
        self.get(caller, id).await
    }

    pub(crate) async fn change_status(
        &self,
        caller: &CurrentUser,
        id: &str,
        change: StatusChange,
    ) -> Result<Ticket, AppError> {
        let mut tx = self.db.begin_write().await?;
        let before = self.for_handler(&mut tx, caller, id, change.revision).await?;
        let actor = (ActorKind::Handler, Some(caller.id.as_str()));
        let event = self.move_to(&mut tx, before, change.to, actor).await?;
        tx.commit().await?;
        if let Some(event) = &event {
            self.committed(event);
        }
        self.get(caller, id).await
    }
}
