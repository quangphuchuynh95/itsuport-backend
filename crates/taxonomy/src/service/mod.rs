//! Taxonomy rules: names are unique, defaults move, entries in use stay.

use std::sync::Arc;

use itsuport_core::audit::{self, AuditEntry};
use itsuport_core::auth::CurrentUser;
use itsuport_core::clock::Clock;
use itsuport_core::db::{Db, is_foreign_key_violation, is_unique_violation, new_id};
use itsuport_core::error::{AppError, ErrorCode};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::dto::{TaxonomyEntry, TaxonomyInput, TaxonomyKind, TaxonomyUpdate};
use crate::repository;

/// The state of the taxonomy routes and the public API of the module.
#[derive(Debug, Clone)]
pub struct TaxonomyServices {
    db: Db,
    clock: Arc<dyn Clock>,
}

impl TaxonomyServices {
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    /// The entries in their order; `only_active` leaves out what cannot be chosen any more.
    ///
    /// # Errors
    /// The query fails.
    pub async fn list(&self, kind: TaxonomyKind, only_active: bool) -> Result<Vec<TaxonomyEntry>, AppError> {
        Ok(repository::list(self.db.reader(), kind, only_active).await?)
    }

    /// The entry, if it exists and may be chosen.
    ///
    /// # Errors
    /// The query fails.
    pub async fn find_active(
        &self,
        tx: &mut SqliteConnection,
        kind: TaxonomyKind,
        id: &str,
    ) -> Result<Option<TaxonomyEntry>, AppError> {
        let entry = repository::find(tx, kind, id).await?;
        Ok(entry.filter(|entry| entry.active))
    }

    /// The fallback of categories or priorities.
    ///
    /// # Errors
    /// There is none, which the migration and the rules below rule out.
    pub async fn default_entry(
        &self,
        tx: &mut SqliteConnection,
        kind: TaxonomyKind,
    ) -> Result<TaxonomyEntry, AppError> {
        repository::find_default(tx, kind)
            .await?
            .ok_or_else(|| AppError::internal(format!("no default in {kind:?}")))
    }

    pub(crate) async fn create(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        input: TaxonomyInput,
    ) -> Result<TaxonomyEntry, AppError> {
        let change = TaxonomyUpdate::from(input);
        change.check(kind)?;
        let mut tx = self.db.begin_write().await?;
        let entry = TaxonomyEntry {
            id: new_id(),
            name: String::new(),
            description: String::new(),
            sort_order: repository::next_sort_order(&mut tx, kind).await?,
            active: true,
            is_default: false,
            rank: 0,
            is_urgent: false,
        };
        let entry = self.save(&mut tx, caller, kind, entry, change, "created").await?;
        tx.commit().await?;
        Ok(entry)
    }

    pub(crate) async fn update(
        &self,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        id: &str,
        change: TaxonomyUpdate,
    ) -> Result<TaxonomyEntry, AppError> {
        change.check(kind)?;
        let mut tx = self.db.begin_write().await?;
        let entry = repository::find(&mut *tx, kind, id).await?.ok_or(ErrorCode::NotFound)?;
        let entry = self.save(&mut tx, caller, kind, entry, change, "updated").await?;
        tx.commit().await?;
        Ok(entry)
    }

    async fn save(
        &self,
        tx: &mut SqliteConnection,
        caller: &CurrentUser,
        kind: TaxonomyKind,
        mut entry: TaxonomyEntry,
        change: TaxonomyUpdate,
        verb: &str,
    ) -> Result<TaxonomyEntry, AppError> {
        let was_default = entry.is_default;
        change.apply(&mut entry);
        if entry.is_default && !entry.active {
            return Err(ErrorCode::Conflict.into());
        }
        if entry.is_default && !was_default {
            repository::clear_default(&mut *tx, kind).await?;
        }
        let now = self.clock.now();
        repository::save(&mut *tx, kind, &entry, now)
            .await
            .map_err(|error| match is_unique_violation(&error) {
                true => ErrorCode::Conflict.into(),
                false => AppError::from(error),
            })?;
        let audited = AuditEntry {
            actor_id: Some(&caller.id),
            action: "taxonomy.saved",
            subject_id: &entry.id,
            details: json!({ "kind": kind, "change": verb, "active": entry.active, "is_default": entry.is_default }),
        };
        audit::record(tx, now, audited).await?;
        Ok(entry)
    }

    pub(crate) async fn delete(&self, caller: &CurrentUser, kind: TaxonomyKind, id: &str) -> Result<(), AppError> {
        let mut tx = self.db.begin_write().await?;
        let entry = repository::find(&mut *tx, kind, id).await?.ok_or(ErrorCode::NotFound)?;
        if entry.is_default {
            return Err(ErrorCode::Conflict.into());
        }
        repository::delete(&mut tx, kind, id)
            .await
            .map_err(|error| match is_foreign_key_violation(&error) {
                true => ErrorCode::Conflict.into(),
                false => AppError::from(error),
            })?;
        let audited = AuditEntry {
            actor_id: Some(&caller.id),
            action: "taxonomy.deleted",
            subject_id: id,
            details: json!({ "kind": kind }),
        };
        audit::record(&mut tx, self.clock.now(), audited).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
