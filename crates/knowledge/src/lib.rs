//! Approved documents for the AI: import, listing and search (rules/B07 §4).

mod repository;
mod service;

pub use repository::{DocumentRow, Passage};
pub use service::{ImportReport, KnowledgeError, KnowledgeServices};
