//! Filters of the list and the board.

use itsuport_core::clock::Timestamp;
use itsuport_core::error::AppError;
use itsuport_projects::ProjectScope;
use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::Error;
use ts_rs::TS;

use super::TicketStatus;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum TicketSort {
    #[default]
    CreatedAt,
    UpdatedAt,
    Title,
    Priority,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Asc,
    #[default]
    Desc,
}

/// `serde(flatten)` cannot refuse unknown keys, so the shared filters are repeated in both queries.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketQuery {
    /// Comma-separated. Default: everything except `collecting`.
    pub status: Option<String>,
    pub project_id: Option<String>,
    pub area_id: Option<String>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    pub reporter_id: Option<String>,
    pub created_from: Option<Timestamp>,
    pub created_to: Option<Timestamp>,
    pub q: Option<String>,
    /// Only archived tickets. Default: only the others.
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub sort: TicketSort,
    #[serde(default)]
    pub order: SortOrder,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoardQuery {
    pub project_id: Option<String>,
    pub area_id: Option<String>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    /// Cards per column.
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReporterQuery {
    pub q: Option<String>,
}

/// The conditions of one list query.
#[derive(Debug, Clone, Default)]
pub struct TicketFilter {
    pub statuses: Vec<TicketStatus>,
    /// What the caller may see. The default is nothing.
    pub scope: ProjectScope,
    pub project_id: Option<String>,
    pub area_id: Option<String>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    pub reporter_id: Option<String>,
    pub created_from: Option<Timestamp>,
    /// Exclusive.
    pub created_to: Option<Timestamp>,
    pub text: Option<String>,
    /// `None`: archived or not.
    pub archived: Option<bool>,
}

impl BoardQuery {
    /// The cards of one column.
    pub fn filter(&self, scope: ProjectScope, status: TicketStatus) -> TicketFilter {
        TicketFilter {
            statuses: vec![status],
            scope,
            project_id: self.project_id.clone(),
            area_id: self.area_id.clone(),
            category_id: self.category_id.clone(),
            priority_id: self.priority_id.clone(),
            archived: Some(false),
            ..TicketFilter::default()
        }
    }
}

impl TicketQuery {
    pub fn filter(&self, scope: ProjectScope) -> Result<TicketFilter, AppError> {
        let statuses = match self.status.as_deref().filter(|text| !text.is_empty()) {
            None => TicketStatus::BOARD.to_vec(),
            Some(text) => text
                .split(',')
                .map(|name| TicketStatus::deserialize(name.into_deserializer()))
                .collect::<Result<_, Error>>()
                .map_err(|_| AppError::field("status"))?,
        };
        Ok(TicketFilter {
            statuses,
            scope,
            project_id: self.project_id.clone(),
            area_id: self.area_id.clone(),
            category_id: self.category_id.clone(),
            priority_id: self.priority_id.clone(),
            reporter_id: self.reporter_id.clone(),
            created_from: self.created_from,
            created_to: self.created_to,
            text: self.q.clone(),
            archived: Some(self.archived),
        })
    }
}
