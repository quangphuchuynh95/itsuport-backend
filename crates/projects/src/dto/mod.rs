//! Wire shapes of projects, repositories and members.

use itsuport_core::error::AppError;
use itsuport_core::http::{Problems, is_text};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use ts_rs::TS;

const MAX_KEY: usize = 40;
const MAX_NAME: usize = 100;
const MAX_DESCRIPTION: usize = 1000;
const MAX_URL: usize = 500;
/// Every turn of the AI reads the whole context.
const MAX_CONTEXT: usize = 20_000;

/// What members see of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, FromRow)]
pub struct ProjectSummary {
    pub id: String,
    pub key: String,
    pub name: String,
    pub description: String,
    /// New reports are possible.
    pub active: bool,
}

/// A row of the admin list.
#[derive(Debug, Clone, Serialize, TS, FromRow)]
pub struct ProjectOverview {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub project: ProjectSummary,
    pub sort_order: i32,
    pub repository_count: u32,
    pub member_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, FromRow)]
pub struct Repository {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Also given to the AI, unlike the URL.
    pub description: String,
}

/// Everything that its managers see.
#[derive(Debug, Clone, Serialize, TS, FromRow)]
pub struct Project {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub summary: ProjectSummary,
    /// Markdown that the AI reads in every turn.
    pub context: String,
    pub sort_order: i32,
    #[sqlx(skip)]
    pub repositories: Vec<Repository>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct ProjectInput {
    /// `a-z`, `0-9` and `-`. It names the folder of the project's documents and never changes.
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub context: Option<String>,
}

/// Absent keys keep their value. Only admins change `sort_order` and `active`.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(optional_fields)]
pub struct ProjectUpdate {
    pub name: Option<String>,
    pub description: Option<String>,
    pub context: Option<String>,
    pub sort_order: Option<i32>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(optional_fields)]
pub struct RepositoryInput {
    pub name: String,
    pub url: String,
    pub description: Option<String>,
}

/// Absent keys keep their value.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(optional_fields)]
pub struct RepositoryUpdate {
    pub name: Option<String>,
    pub url: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct MemberInput {
    pub user_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserSearch {
    pub q: Option<String>,
}

fn is_key(key: &str) -> bool {
    let chars_ok = key
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    chars_ok && !key.is_empty() && key.len() <= MAX_KEY && !key.starts_with('-') && !key.ends_with('-')
}

/// An address of a repository without a password or token in it.
fn is_repository_url(url: &str) -> bool {
    let url = url.trim();
    let plain = url.len() <= MAX_URL && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    let host_ok = if let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) {
        let host = rest.split('/').next().unwrap_or_default();
        !host.is_empty() && !host.contains('@')
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        let host = rest.split('/').next().unwrap_or_default();
        let user = host.split_once('@').map_or("", |(user, _)| user);
        !host.is_empty() && !user.contains(':')
    } else {
        url.strip_prefix("git@").is_some_and(|rest| rest.contains(':'))
    };
    plain && host_ok
}

fn fits(text: Option<&String>, max: usize) -> bool {
    text.is_none_or(|text| text.chars().count() <= max)
}

impl ProjectInput {
    pub fn check(&self) -> Result<(), AppError> {
        Problems::new()
            .require(is_key(&self.key), "key")
            .require(is_text(&self.name, MAX_NAME), "name")
            .require(fits(self.description.as_ref(), MAX_DESCRIPTION), "description")
            .require(fits(self.context.as_ref(), MAX_CONTEXT), "context")
            .finish()
    }
}

impl ProjectUpdate {
    pub fn check(&self) -> Result<(), AppError> {
        Problems::new()
            .require(self.name.as_ref().is_none_or(|name| is_text(name, MAX_NAME)), "name")
            .require(fits(self.description.as_ref(), MAX_DESCRIPTION), "description")
            .require(fits(self.context.as_ref(), MAX_CONTEXT), "context")
            .finish()
    }

    pub fn is_for_admins(&self) -> bool {
        self.sort_order.is_some() || self.active.is_some()
    }

    pub fn apply(self, project: &mut Project) {
        let summary = &mut project.summary;
        if let Some(name) = self.name {
            name.trim().clone_into(&mut summary.name);
        }
        if let Some(description) = self.description {
            description.trim().clone_into(&mut summary.description);
        }
        if let Some(context) = self.context {
            context.trim().clone_into(&mut project.context);
        }
        summary.active = self.active.unwrap_or(summary.active);
        project.sort_order = self.sort_order.unwrap_or(project.sort_order);
    }
}

impl From<RepositoryInput> for RepositoryUpdate {
    fn from(input: RepositoryInput) -> Self {
        Self {
            name: Some(input.name),
            url: Some(input.url),
            description: input.description,
        }
    }
}

impl RepositoryUpdate {
    pub fn check(&self) -> Result<(), AppError> {
        Problems::new()
            .require(self.name.as_ref().is_none_or(|name| is_text(name, MAX_NAME)), "name")
            .require(self.url.as_ref().is_none_or(|url| is_repository_url(url)), "url")
            .require(fits(self.description.as_ref(), MAX_DESCRIPTION), "description")
            .finish()
    }

    pub fn apply(self, repository: &mut Repository) {
        if let Some(name) = self.name {
            name.trim().clone_into(&mut repository.name);
        }
        if let Some(url) = self.url {
            url.trim().clone_into(&mut repository.url);
        }
        if let Some(description) = self.description {
            description.trim().clone_into(&mut repository.description);
        }
    }
}

#[cfg(test)]
mod tests;
