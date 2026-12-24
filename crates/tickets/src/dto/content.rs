//! The fields that describe the problem, and the handler's edit of them.

use itsuport_core::error::AppError;
use itsuport_core::http::Problems;
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::FromRow;
use ts_rs::TS;

pub mod limits {
    pub const TITLE: usize = 200;
    pub const TEXT: usize = 10_000;
    pub const LIST: usize = 50;
    pub const LIST_ITEM: usize = 1000;
}

/// What a ticket says. Field names double as the names in activity, events and field locks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS, FromRow)]
pub struct TicketContent {
    pub title: String,
    pub description: String,
    pub area_id: Option<String>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    pub impact: String,
    pub environment: Option<String>,
    #[sqlx(json)]
    pub reproduction_steps: Vec<String>,
    pub expected_behavior: Option<String>,
    pub actual_behavior: Option<String>,
    pub error_details: Option<String>,
    #[sqlx(json)]
    pub attempted_solutions: Vec<String>,
    #[sqlx(json)]
    pub missing_information: Vec<String>,
}

/// Tells `null` (`Some(None)`) from an absent key (`None`).
fn nullable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

/// A handler's edit. Absent keys keep their value; `null` clears.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct TicketUpdate {
    /// The revision the client saw.
    #[ts(type = "number")]
    pub revision: i64,
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub area_id: Option<Option<String>>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    pub impact: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    pub environment: Option<Option<String>>,
    pub reproduction_steps: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub expected_behavior: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub actual_behavior: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub error_details: Option<Option<String>>,
    pub attempted_solutions: Option<Vec<String>>,
    pub missing_information: Option<Vec<String>>,
}

fn fits(text: &str, max: usize) -> bool {
    text.chars().count() <= max
}

impl TicketUpdate {
    pub fn check(&self) -> Result<(), AppError> {
        let mut problems = Problems::new();
        let title = self.title.as_deref();
        problems.require(
            title.is_none_or(|text| !text.trim().is_empty() && fits(text, limits::TITLE)),
            "title",
        );
        let description = self.description.as_deref();
        problems.require(description.is_none_or(|text| !text.trim().is_empty()), "description");
        let texts = [
            ("description", description),
            ("impact", self.impact.as_deref()),
            ("environment", self.environment.as_ref().and_then(Option::as_deref)),
            (
                "expected_behavior",
                self.expected_behavior.as_ref().and_then(Option::as_deref),
            ),
            (
                "actual_behavior",
                self.actual_behavior.as_ref().and_then(Option::as_deref),
            ),
            ("error_details", self.error_details.as_ref().and_then(Option::as_deref)),
        ];
        for (field, text) in texts {
            problems.require(text.is_none_or(|text| fits(text, limits::TEXT)), field);
        }
        let lists = [
            ("reproduction_steps", &self.reproduction_steps),
            ("attempted_solutions", &self.attempted_solutions),
            ("missing_information", &self.missing_information),
        ];
        for (field, list) in lists {
            let ok = list.as_ref().is_none_or(|items| {
                items.len() <= limits::LIST && items.iter().all(|item| fits(item, limits::LIST_ITEM))
            });
            problems.require(ok, field);
        }
        problems.finish()
    }

    pub fn apply(self, content: &mut TicketContent) {
        let text = |value: String| value.trim().to_owned();
        let optional = |value: Option<String>| value.map(text).filter(|value| !value.is_empty());
        if let Some(value) = self.title {
            content.title = text(value);
        }
        if let Some(value) = self.description {
            content.description = text(value);
        }
        if let Some(value) = self.impact {
            content.impact = text(value);
        }
        content.category_id = self.category_id.or(content.category_id.take());
        content.priority_id = self.priority_id.or(content.priority_id.take());
        let nullable = [
            (self.area_id, &mut content.area_id),
            (self.environment, &mut content.environment),
            (self.expected_behavior, &mut content.expected_behavior),
            (self.actual_behavior, &mut content.actual_behavior),
            (self.error_details, &mut content.error_details),
        ];
        for (new, field) in nullable {
            if let Some(value) = new {
                *field = optional(value);
            }
        }
        let lists = [
            (self.reproduction_steps, &mut content.reproduction_steps),
            (self.attempted_solutions, &mut content.attempted_solutions),
            (self.missing_information, &mut content.missing_information),
        ];
        for (new, field) in lists {
            if let Some(items) = new {
                *field = fit_list(items);
            }
        }
    }
}

/// Trimmed and cut to `max` characters.
#[must_use]
pub fn fit_text(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect::<String>().trim_end().to_owned()
}

/// Without blank items, within the limits.
#[must_use]
pub fn fit_list(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|item| fit_text(&item, limits::LIST_ITEM))
        .filter(|item| !item.is_empty())
        .take(limits::LIST)
        .collect()
}
