//! What the AI is asked to extract, and its conversion into a ticket proposal.

use itsuport_taxonomy::TaxonomyEntry;
use itsuport_tickets::{TicketContent, TicketProposal};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::dto::Question;

/// The active entries the AI may choose from.
#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub areas: Vec<TaxonomyEntry>,
    pub categories: Vec<TaxonomyEntry>,
    pub priorities: Vec<TaxonomyEntry>,
}

/// Whether the newest messages belong to a report at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    OnTopic,
    OffTopic,
}

/// The language of the fixed texts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyLanguage {
    #[default]
    En,
    Vi,
}

/// What the report needs after this turn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextStep {
    /// Answers of the employee.
    #[default]
    Ask,
    /// Nothing: the team can start.
    Submit,
    /// Nothing: the employee says that the problem is gone.
    Solved,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extraction {
    pub scope: Scope,
    pub reply_language: ReplyLanguage,
    pub title: String,
    pub description: String,
    pub area_id: Option<String>,
    pub category_id: Option<String>,
    pub priority_id: Option<String>,
    pub impact: String,
    pub environment: Option<String>,
    pub reproduction_steps: Vec<String>,
    pub expected_behavior: Option<String>,
    pub actual_behavior: Option<String>,
    pub error_details: Option<String>,
    pub attempted_solutions: Vec<String>,
    pub missing_information: Vec<String>,
    /// Facts of the newest message that the current description lacks.
    pub new_facts: Option<String>,
    pub wants_human: bool,
    pub next_step: NextStep,
    pub questions: Vec<Question>,
}

fn one_of(entries: &[TaxonomyEntry]) -> Value {
    if entries.is_empty() {
        return json!({ "type": "null" });
    }
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
    // The Claude API refuses an `enum` beside a list of types.
    json!({ "anyOf": [{ "type": "string", "enum": ids }, { "type": "null" }] })
}

/// The JSON schema of [`Extraction`]. Every key is required; what is unknown is null or empty.
pub fn schema(choices: &Choices) -> Value {
    let text = json!({ "type": "string" });
    let optional = json!({ "type": ["string", "null"] });
    let list = json!({ "type": "array", "items": { "type": "string" } });
    let flag = json!({ "type": "boolean" });
    let question = json!({
        "type": "object",
        "required": ["text", "options", "multiple"],
        "additionalProperties": false,
        "properties": { "text": text, "options": list, "multiple": flag },
    });
    let properties = json!({
        "scope": { "type": "string", "enum": ["on_topic", "off_topic"] },
        "reply_language": { "type": "string", "enum": ["en", "vi"] },
        "title": text,
        "description": text,
        "area_id": one_of(&choices.areas),
        "category_id": one_of(&choices.categories),
        "priority_id": one_of(&choices.priorities),
        "impact": text,
        "environment": optional,
        "reproduction_steps": list,
        "expected_behavior": optional,
        "actual_behavior": optional,
        "error_details": optional,
        "attempted_solutions": list,
        "missing_information": list,
        "new_facts": optional,
        "wants_human": flag,
        "next_step": { "type": "string", "enum": ["ask", "submit", "solved"] },
        "questions": { "type": "array", "items": question },
    });
    let required: Vec<&String> = properties.as_object().into_iter().flat_map(|map| map.keys()).collect();
    json!({
        "type": "object",
        "required": required,
        "additionalProperties": false,
        "properties": properties,
    })
}

impl Extraction {
    /// What of it the ticket gets. An off-topic turn changes only the category and leaves `current` as it is.
    pub fn proposal(&self, current: &TicketContent) -> TicketProposal {
        match self.scope {
            Scope::OnTopic => self.clone().into(),
            Scope::OffTopic => TicketProposal {
                content: TicketContent {
                    category_id: self.category_id.clone(),
                    ..current.clone()
                },
                new_facts: None,
            },
        }
    }
}

impl From<Extraction> for TicketProposal {
    fn from(extraction: Extraction) -> Self {
        Self {
            content: TicketContent {
                title: extraction.title,
                description: extraction.description,
                area_id: extraction.area_id,
                category_id: extraction.category_id,
                priority_id: extraction.priority_id,
                impact: extraction.impact,
                environment: extraction.environment,
                reproduction_steps: extraction.reproduction_steps,
                expected_behavior: extraction.expected_behavior,
                actual_behavior: extraction.actual_behavior,
                error_details: extraction.error_details,
                attempted_solutions: extraction.attempted_solutions,
                missing_information: extraction.missing_information,
            },
            new_facts: extraction.new_facts,
        }
    }
}
