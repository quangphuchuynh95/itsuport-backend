//! Changes to tickets.

use itsuport_core::db::new_id;
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_taxonomy::TaxonomyKind;
use serde_json::Value;
use sqlx::SqliteConnection;

use super::TicketServices;
use super::merge::{TicketProposal, merge};
use super::transition::transition;
use crate::dto::{ActorKind, FieldChange, ResolutionOutcome, TicketContent, TicketStatus};
use crate::events::TicketChanged;
use crate::repository::{self, TicketRow, activity};

#[derive(Debug, Clone)]
pub struct NewTicket<'a> {
    pub conversation_id: &'a str,
    pub project_id: &'a str,
    pub reporter_id: &'a str,
    /// The area the reporter picked. The AI keeps it.
    pub area_id: Option<String>,
    pub title: String,
    pub description: String,
}

/// What reporters may do to the status of their own ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReporterAction {
    /// Submits a report that is still collecting.
    Confirm,
    Resolve,
    Reopen,
}

pub(super) type Actor<'a> = (ActorKind, Option<&'a str>);

pub(super) fn check_revision(row: &TicketRow, revision: i64) -> Result<(), AppError> {
    if row.revision == revision {
        Ok(())
    } else {
        Err(ErrorCode::Conflict.into())
    }
}

/// The fields that differ, by name.
fn differences(before: &TicketRow, after: &TicketRow) -> Result<Vec<FieldChange>, AppError> {
    let fields = |row: &TicketRow| -> Result<Vec<(String, Value)>, serde_json::Error> {
        let mut fields = vec![
            ("status".to_owned(), serde_json::to_value(row.status)?),
            (
                "resolution_outcome".to_owned(),
                serde_json::to_value(row.resolution_outcome)?,
            ),
            ("archived_at".to_owned(), serde_json::to_value(row.archived_at)?),
        ];
        if let Value::Object(content) = serde_json::to_value(&row.content)? {
            fields.extend(content);
        }
        Ok(fields)
    };
    let (before, after) = (
        fields(before).map_err(AppError::internal)?,
        fields(after).map_err(AppError::internal)?,
    );
    Ok(before
        .into_iter()
        .zip(after)
        .filter(|((_, from), (_, to))| from != to)
        .map(|((field, from), (_, to))| FieldChange { field, from, to })
        .collect())
}

impl TicketServices {
    /// Creates a `collecting` ticket.
    ///
    /// # Errors
    /// The conversation already has one, or the database fails.
    pub async fn create(&self, tx: &mut SqliteConnection, new: NewTicket<'_>) -> Result<TicketChanged, AppError> {
        let now = self.clock.now();
        let number = repository::next_number(&mut *tx).await?;
        let row = TicketRow {
            id: new_id(),
            reference: format!("{}-{number}", self.reference_prefix),
            conversation_id: new.conversation_id.to_owned(),
            project_id: new.project_id.to_owned(),
            reporter_id: new.reporter_id.to_owned(),
            content: TicketContent {
                title: new.title,
                description: new.description,
                area_id: new.area_id,
                ..TicketContent::default()
            },
            status: TicketStatus::Collecting,
            resolution_outcome: ResolutionOutcome::Unknown,
            revision: 1,
            created_at: now,
            updated_at: now,
            closed_at: None,
            archived_at: None,
        };
        repository::insert(&mut *tx, &row, number).await?;
        if row.content.area_id.is_some() {
            repository::lock_field(&mut *tx, &row.id, "area_id", new.reporter_id, now).await?;
        }
        let actor = (ActorKind::Reporter, Some(new.reporter_id));
        activity::insert(&mut *tx, &row.id, actor, "created", &[], now).await?;
        let event = Self::event(&row, true, Vec::new());
        self.changed.publish(tx, &event).await?;
        Ok(event)
    }

    fn event(row: &TicketRow, created: bool, changed_fields: Vec<String>) -> TicketChanged {
        TicketChanged {
            ticket_id: row.id.clone(),
            reference: row.reference.clone(),
            conversation_id: row.conversation_id.clone(),
            revision: row.revision,
            status: row.status,
            created,
            changed_fields,
        }
    }

    /// Stores `after` with its revision, activity and event. `None` when nothing differs from `before`.
    pub(super) async fn store(
        &self,
        tx: &mut SqliteConnection,
        before: &TicketRow,
        mut after: TicketRow,
        actor: Actor<'_>,
        action: &str,
    ) -> Result<Option<TicketChanged>, AppError> {
        let changes = differences(before, &after)?;
        if changes.is_empty() {
            return Ok(None);
        }
        let now = self.clock.now();
        after.revision = before.revision + 1;
        after.updated_at = now;
        after.closed_at = match after.status {
            TicketStatus::Closed => before.closed_at.or(Some(now)),
            _ => None,
        };
        repository::update(&mut *tx, &after).await?;
        activity::insert(&mut *tx, &after.id, actor, action, &changes, now).await?;
        let fields = changes.into_iter().map(|change| change.field).collect();
        let event = Self::event(&after, false, fields);
        self.changed.publish(tx, &event).await?;
        Ok(Some(event))
    }

    pub(super) async fn move_to(
        &self,
        tx: &mut SqliteConnection,
        before: TicketRow,
        to: TicketStatus,
        actor: Actor<'_>,
    ) -> Result<Option<TicketChanged>, AppError> {
        let outcome = transition(before.status, to, actor.0, before.resolution_outcome).ok_or(ErrorCode::Conflict)?;
        let mut after = before.clone();
        after.status = to;
        after.archived_at = None;
        after.resolution_outcome = outcome;
        let submitted = before.status == TicketStatus::Collecting;
        if submitted {
            for (kind, field) in [
                (TaxonomyKind::Categories, &mut after.content.category_id),
                (TaxonomyKind::Priorities, &mut after.content.priority_id),
            ] {
                if field.is_none() {
                    *field = Some(self.taxonomy.default_entry(&mut *tx, kind).await?.id);
                }
            }
        }
        let action = if submitted { "submitted" } else { "status_changed" };
        self.store(tx, &before, after, actor, action).await
    }

    /// A status change by the reporter.
    ///
    /// # Errors
    /// `not_found` for someone else's ticket, `conflict` for a stale revision or a status it does not fit.
    pub async fn act_as_reporter(
        &self,
        tx: &mut SqliteConnection,
        reporter_id: &str,
        ticket_id: &str,
        revision: i64,
        action: ReporterAction,
    ) -> Result<Option<TicketChanged>, AppError> {
        let row = repository::find(&mut *tx, ticket_id).await?;
        let row = row
            .filter(|row| row.reporter_id == reporter_id)
            .ok_or(ErrorCode::NotFound)?;
        check_revision(&row, revision)?;
        let to = match (action, row.status) {
            (ReporterAction::Confirm, TicketStatus::Collecting) | (ReporterAction::Reopen, TicketStatus::Resolved) => {
                TicketStatus::Open
            }
            (ReporterAction::Resolve, _) => TicketStatus::Resolved,
            _ => return Err(ErrorCode::Conflict.into()),
        };
        self.move_to(tx, row, to, (ActorKind::Reporter, Some(reporter_id)))
            .await
    }

    /// Submits a report without its reporter: the AI has what the team needs, or the conversation was abandoned.
    /// `None` when it is no longer collecting.
    ///
    /// # Errors
    /// The database fails.
    pub async fn submit_collecting(
        &self,
        tx: &mut SqliteConnection,
        conversation_id: &str,
        actor: ActorKind,
    ) -> Result<Option<TicketChanged>, AppError> {
        let row = repository::find_by_conversation(&mut *tx, conversation_id).await?;
        match row.filter(|row| row.status == TicketStatus::Collecting) {
            Some(row) => self.move_to(tx, row, TicketStatus::Open, (actor, None)).await,
            None => Ok(None),
        }
    }

    /// Applies what the AI may change. Taxonomy ids that are unknown, inactive or of another
    /// project are dropped.
    ///
    /// # Errors
    /// The database fails.
    pub async fn apply_proposal(
        &self,
        tx: &mut SqliteConnection,
        conversation_id: &str,
        mut proposal: TicketProposal,
    ) -> Result<Option<TicketChanged>, AppError> {
        let Some(before) = repository::find_by_conversation(&mut *tx, conversation_id).await? else {
            return Ok(None);
        };
        for (kind, field) in [
            (TaxonomyKind::Areas, &mut proposal.content.area_id),
            (TaxonomyKind::Categories, &mut proposal.content.category_id),
            (TaxonomyKind::Priorities, &mut proposal.content.priority_id),
        ] {
            if let Some(id) = field.take() {
                *field = self
                    .taxonomy
                    .find_active(&mut *tx, kind, &before.project_id, &id)
                    .await?
                    .map(|entry| entry.id);
            }
        }
        let locked = repository::locked_fields(&mut *tx, &before.id).await?;
        let mut after = before.clone();
        let collecting = before.status == TicketStatus::Collecting;
        merge(&mut after.content, proposal, &locked, collecting);
        self.store(tx, &before, after, (ActorKind::Ai, None), "details_updated")
            .await
    }

    /// Notes in the activity that the reporter sent files.
    ///
    /// # Errors
    /// The database fails.
    pub async fn note_attachments(
        &self,
        tx: &mut SqliteConnection,
        conversation_id: &str,
        reporter_id: &str,
        file_names: Vec<String>,
    ) -> Result<(), AppError> {
        let Some(row) = repository::find_by_conversation(&mut *tx, conversation_id).await? else {
            return Ok(());
        };
        let change = FieldChange {
            field: "attachments".to_owned(),
            from: Value::Null,
            to: Value::from(file_names),
        };
        let actor = (ActorKind::Reporter, Some(reporter_id));
        activity::insert(tx, &row.id, actor, "attachments_added", &[change], self.clock.now()).await?;
        Ok(())
    }
}
