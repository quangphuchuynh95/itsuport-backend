//! Wire shapes of the three lists. They share one shape; what a list does not have is refused as input.

use itsuport_core::error::AppError;
use itsuport_core::http::{Problems, is_text};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;

const MAX_NAME: usize = 100;
const MAX_DESCRIPTION: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TaxonomyKind {
    Areas,
    Categories,
    Priorities,
}

impl TaxonomyKind {
    pub const ALL: [Self; 3] = [Self::Areas, Self::Categories, Self::Priorities];

    /// Whether each project has its own entries.
    #[must_use]
    pub fn is_per_project(self) -> bool {
        self == Self::Areas
    }

    /// Whether one entry is the fallback on submission.
    #[must_use]
    pub fn has_default(self) -> bool {
        self != Self::Areas
    }

    #[must_use]
    pub fn has_severity(self) -> bool {
        self == Self::Priorities
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, FromRow)]
pub struct TaxonomyEntry {
    pub id: String,
    /// The project of an area. Null for the shared lists.
    pub project_id: Option<String>,
    pub name: String,
    /// Also given to the AI as a hint.
    pub description: String,
    pub sort_order: i32,
    pub active: bool,
    /// The fallback on submission. Always false for areas.
    pub is_default: bool,
    /// Higher is more severe. Always 0 except for priorities.
    pub rank: i32,
    /// Skips troubleshooting. Always false except for priorities.
    pub is_urgent: bool,
}

/// A new entry. It is active; `is_default` moves the default to it.
#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct TaxonomyInput {
    /// Required for areas, refused for the shared lists.
    pub project_id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub sort_order: Option<i32>,
    pub is_default: Option<bool>,
    pub rank: Option<i32>,
    pub is_urgent: Option<bool>,
}

/// Absent keys keep their value.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(optional_fields)]
pub struct TaxonomyUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
    pub is_default: Option<bool>,
    pub rank: Option<i32>,
    pub is_urgent: Option<bool>,
}

/// Which entries a list request asks for.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaxonomyQuery {
    /// Required for areas, refused for the shared lists.
    pub project_id: Option<String>,
}

impl From<TaxonomyInput> for TaxonomyUpdate {
    fn from(input: TaxonomyInput) -> Self {
        Self {
            name: Some(input.name),
            description: Some(input.description),
            sort_order: input.sort_order,
            active: None,
            is_default: input.is_default,
            rank: input.rank,
            is_urgent: input.is_urgent,
        }
    }
}

impl TaxonomyUpdate {
    pub fn check(&self, kind: TaxonomyKind) -> Result<(), AppError> {
        let name_ok = self.name.as_ref().is_none_or(|name| is_text(name, MAX_NAME));
        let description = self.description.as_ref();
        Problems::new()
            .require(name_ok, "name")
            .require(
                description.is_none_or(|text| text.chars().count() <= MAX_DESCRIPTION),
                "description",
            )
            // The default moves by choosing another entry; it cannot be given up.
            .require(
                self.is_default.is_none_or(|value| value && kind.has_default()),
                "is_default",
            )
            .require(self.rank.is_none() || kind.has_severity(), "rank")
            .require(self.is_urgent.is_none() || kind.has_severity(), "is_urgent")
            .finish()
    }

    pub fn apply(self, entry: &mut TaxonomyEntry) {
        if let Some(name) = self.name {
            name.trim().clone_into(&mut entry.name);
        }
        if let Some(description) = self.description {
            description.trim().clone_into(&mut entry.description);
        }
        entry.sort_order = self.sort_order.unwrap_or(entry.sort_order);
        entry.active = self.active.unwrap_or(entry.active);
        entry.is_default = self.is_default.unwrap_or(entry.is_default);
        entry.rank = self.rank.unwrap_or(entry.rank);
        entry.is_urgent = self.is_urgent.unwrap_or(entry.is_urgent);
    }
}
