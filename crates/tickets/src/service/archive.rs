//! Taking closed tickets off the board and the list. It is no status: nothing else about them changes.

use itsuport_core::auth::CurrentUser;
use itsuport_core::error::{AppError, ErrorCode};
use sqlx::SqliteConnection;

use super::TicketServices;
use super::write::Actor;
use crate::dto::{ActorKind, ArchiveChange, ArchivedCount, BoardQuery, SortOrder, Ticket, TicketSort, TicketStatus};
use crate::events::TicketChanged;
use crate::repository::list::{self, Ordering};
use crate::repository::{self, TicketRow};

/// Tickets per transaction, so that other writes get their turn.
const BATCH: u32 = 100;

impl TicketServices {
    /// `None` when the ticket already is as wanted.
    async fn set_archived(
        &self,
        tx: &mut SqliteConnection,
        before: &TicketRow,
        archived: bool,
        actor: Actor<'_>,
    ) -> Result<Option<TicketChanged>, AppError> {
        if before.status != TicketStatus::Closed {
            return Err(ErrorCode::Conflict.into());
        }
        if before.archived_at.is_some() == archived {
            return Ok(None);
        }
        let mut after = before.clone();
        after.archived_at = archived.then(|| self.clock.now());
        let action = if archived { "archived" } else { "restored" };
        self.store(tx, before, after, actor, action).await
    }

    pub(crate) async fn archive(
        &self,
        caller: &CurrentUser,
        id: &str,
        change: ArchiveChange,
    ) -> Result<Ticket, AppError> {
        let mut tx = self.db.begin_write().await?;
        let before = self.for_handler(&mut tx, caller, id, change.revision).await?;
        let actor = (ActorKind::Handler, Some(caller.id.as_str()));
        let event = self.set_archived(&mut tx, &before, change.archived, actor).await?;
        tx.commit().await?;
        if let Some(event) = &event {
            self.committed(event);
        }
        self.get(caller, id).await
    }

    /// Archives every closed ticket that the board with these filters has, also those on later pages.
    pub(crate) async fn archive_closed(
        &self,
        caller: &CurrentUser,
        query: &BoardQuery,
    ) -> Result<ArchivedCount, AppError> {
        let filter = query.filter(self.projects.scope(caller).await?, TicketStatus::Closed);
        let ordering = Ordering {
            sort: TicketSort::UpdatedAt,
            order: SortOrder::Asc,
            ranks: &[],
        };
        let actor = (ActorKind::Handler, Some(caller.id.as_str()));
        let mut count = 0;
        loop {
            // An archived ticket no longer matches, so this always reads the first page.
            let rows = list::list(self.db.reader(), &filter, ordering, None, BATCH).await?;
            if rows.is_empty() {
                return Ok(ArchivedCount { archived: count });
            }
            let mut events = Vec::with_capacity(rows.len());
            let mut tx = self.db.begin_write().await?;
            for row in rows {
                // Someone may have reopened it in the meantime.
                let row = repository::find(&mut *tx, &row.id).await?;
                if let Some(row) = row.filter(|row| row.status == TicketStatus::Closed) {
                    events.extend(self.set_archived(&mut tx, &row, true, actor).await?);
                }
            }
            tx.commit().await?;
            for event in &events {
                self.committed(event);
                count += 1;
            }
        }
    }
}
