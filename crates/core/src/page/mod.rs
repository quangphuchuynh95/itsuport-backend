//! Keyset pagination (rules/B01 §3).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::AppError;

pub const DEFAULT_LIMIT: u32 = 25;
pub const MAX_LIMIT: u32 = 100;

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Pass it as `cursor` for the next page. Absent on the last one.
    pub next_cursor: Option<String>,
}

/// The position after a row: the value of the sort key and the id that breaks ties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub key: String,
    pub id: String,
}

impl Cursor {
    #[must_use]
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::json!([self.key, self.id]).to_string())
    }

    /// # Errors
    /// `invalid_payload` for text that [`Cursor::encode`] did not make.
    pub fn decode(text: &str) -> Result<Self, AppError> {
        URL_SAFE_NO_PAD
            .decode(text)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<(String, String)>(&bytes).ok())
            .map(|(key, id)| Self { key, id })
            .ok_or_else(|| AppError::field("cursor"))
    }
}

/// The page size a client asked for.
///
/// # Errors
/// `invalid_payload` outside 1 to [`MAX_LIMIT`].
pub fn limit(requested: Option<u32>) -> Result<u32, AppError> {
    match requested.unwrap_or(DEFAULT_LIMIT) {
        limit @ 1..=MAX_LIMIT => Ok(limit),
        _ => Err(AppError::field("limit")),
    }
}

impl<T> Page<T> {
    /// Builds a page from up to `limit + 1` rows; the extra one only shows that there is more.
    #[must_use]
    pub fn from_rows(mut rows: Vec<T>, limit: u32, cursor: impl Fn(&T) -> Cursor) -> Self {
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let has_more = rows.len() > limit;
        rows.truncate(limit);
        let next_cursor = rows.last().filter(|_| has_more).map(|row| cursor(row).encode());
        Self {
            items: rows,
            next_cursor,
        }
    }

    #[must_use]
    pub fn map<U>(self, convert: impl FnMut(T) -> U) -> Page<U> {
        Page {
            items: self.items.into_iter().map(convert).collect(),
            next_cursor: self.next_cursor,
        }
    }
}

#[cfg(test)]
mod tests;
