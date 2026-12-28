//! Hides sensitive values in text before it goes to an external service (rules/B07 §3).
//!
//! Personal data becomes a numbered placeholder that [`Masking::restore`] turns back. A secret becomes [`SECRET`] and
//! its value is not kept.

mod detectors;

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Debug};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use detectors::{Category, pattern};

/// Stands for every secret.
pub const SECRET: &str = "[SECRET]";
/// Longer than any placeholder.
const MAX_PLACEHOLDER_BYTES: usize = 24;

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[[A-Z]+_[0-9]+\]"));

/// The hidden values of one request. It lives as long as the request and is never stored.
#[derive(Default)]
pub struct Masking {
    /// Placeholders that somebody typed. They stand for nothing.
    literals: HashSet<String>,
    placeholders: HashMap<(Category, String), String>,
    values: HashMap<String, String>,
    last_numbers: HashMap<Category, usize>,
}

/// Shows how much is hidden, never what.
impl Debug for Masking {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Masking")
            .field("values", &self.values.len())
            .finish_non_exhaustive()
    }
}

impl Masking {
    /// `texts` is everything the request will mask, so that no placeholder is used that already stands in it.
    pub fn new<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        let literals = texts
            .into_iter()
            .flat_map(|text| PLACEHOLDER.find_iter(text))
            .map(|found| found.as_str().to_owned())
            .collect();
        Self {
            literals,
            ..Self::default()
        }
    }

    /// Replaces every sensitive value. The same value always gets the same placeholder.
    pub fn mask(&mut self, text: &str) -> String {
        let mut masked = String::with_capacity(text.len());
        let mut end = 0;
        for span in detectors::find(text) {
            masked.push_str(&text[end..span.start]);
            match span.category {
                Category::Secret => masked.push_str(SECRET),
                category => masked.push_str(&self.placeholder(category, &text[span.start..span.end])),
            }
            end = span.end;
        }
        masked.push_str(&text[end..]);
        masked
    }

    fn placeholder(&mut self, category: Category, value: &str) -> String {
        let key = (category, value.to_owned());
        if let Some(known) = self.placeholders.get(&key) {
            return known.clone();
        }
        let number = self.last_numbers.entry(category).or_default();
        let placeholder = loop {
            *number += 1;
            let candidate = format!("[{}_{number}]", category.label());
            if !self.literals.contains(&candidate) {
                break candidate;
            }
        };
        self.placeholders.insert(key, placeholder.clone());
        self.values.insert(placeholder.clone(), value.to_owned());
        placeholder
    }

    /// Puts the personal data back. Secrets and unknown placeholders stay as they are.
    #[must_use]
    pub fn restore(&self, text: &str) -> String {
        let value = |found: &Captures<'_>| self.values.get(&found[0]).map_or(&found[0], String::as_str).to_owned();
        PLACEHOLDER.replace_all(text, value).into_owned()
    }
}

/// How many bytes of a text that is still being written can be restored now. The rest may be the start of a
/// placeholder.
#[must_use]
pub fn complete_len(text: &str) -> usize {
    let Some(start) = text.rfind('[') else {
        return text.len();
    };
    let tail = &text[start + 1..];
    let may_go_on = tail.len() < MAX_PLACEHOLDER_BYTES
        && tail
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    if may_go_on { start } else { text.len() }
}

#[cfg(test)]
mod tests;
