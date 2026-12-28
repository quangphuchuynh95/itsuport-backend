//! What follows from the AI's proposal. The backend decides it, not the model (rules/B07 §6).

use super::extraction::{Extraction, NextStep};
use super::questions::clean;
use crate::dto::Question;

/// How a turn ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub next_step: NextStep,
    /// Never empty for `ask`, else empty.
    pub questions: Vec<Question>,
    pub wants_human: bool,
}

impl Plan {
    /// `asked` are the texts of earlier questions. Without a new question there is nothing to wait for, so the report
    /// goes to the team.
    pub fn new<'a>(extraction: &Extraction, asked: impl Iterator<Item = &'a str>) -> Self {
        let mut next_step = extraction.next_step;
        let mut questions = Vec::new();
        if next_step == NextStep::Ask {
            if !extraction.wants_human {
                questions = clean(&extraction.questions, asked);
            }
            if questions.is_empty() {
                next_step = NextStep::Submit;
            }
        }
        Self {
            next_step,
            questions,
            wants_human: extraction.wants_human,
        }
    }
}
