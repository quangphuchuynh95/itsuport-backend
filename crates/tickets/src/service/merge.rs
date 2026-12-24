//! What of an AI proposal may enter a ticket (rules/B06 §3).

use crate::dto::{TicketContent, fit_list, fit_text, limits};

/// Fields the AI suggests. Ids are already known to be active; empty means it does not know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketProposal {
    pub content: TicketContent,
    /// Only what the newest messages added, for descriptions that a handler has taken over.
    pub new_facts: Option<String>,
}

const ADDENDUM: &str = "[Added from the chat]";

fn append(list: &mut Vec<String>, more: Vec<String>) {
    for item in more {
        if !list.contains(&item) && list.len() < limits::LIST {
            list.push(item);
        }
    }
}

/// Merges `proposal` into `content`. Classification changes only while `collecting`.
pub fn merge(content: &mut TicketContent, proposal: TicketProposal, locked: &[String], collecting: bool) {
    let is_locked = |field: &str| locked.iter().any(|name| name == field);
    let TicketProposal {
        content: new,
        new_facts,
    } = proposal;
    for (field, max, target, value) in [
        ("title", limits::TITLE, &mut content.title, &new.title),
        ("description", limits::TEXT, &mut content.description, &new.description),
        ("impact", limits::TEXT, &mut content.impact, &new.impact),
    ] {
        let value = fit_text(value, max);
        if !is_locked(field) && !value.is_empty() {
            *target = value;
        }
    }
    for (field, target, value) in [
        ("environment", &mut content.environment, new.environment),
        (
            "expected_behavior",
            &mut content.expected_behavior,
            new.expected_behavior,
        ),
        ("actual_behavior", &mut content.actual_behavior, new.actual_behavior),
        ("error_details", &mut content.error_details, new.error_details),
    ] {
        let value = value.map(|value| fit_text(&value, limits::TEXT));
        if let Some(value) = value.filter(|value| !value.is_empty() && !is_locked(field)) {
            *target = Some(value);
        }
    }
    for (field, target, value) in [
        ("area_id", &mut content.area_id, new.area_id),
        ("category_id", &mut content.category_id, new.category_id),
        ("priority_id", &mut content.priority_id, new.priority_id),
    ] {
        if collecting && !is_locked(field) && value.is_some() {
            *target = value;
        }
    }
    merge_lists(
        content,
        [new.reproduction_steps, new.attempted_solutions, new.missing_information],
        is_locked,
    );
    if let Some(facts) = new_facts.filter(|_| is_locked("description")) {
        let facts = fit_text(&facts, limits::TEXT);
        let addendum = format!("{}\n\n{ADDENDUM}\n{facts}", content.description);
        if !facts.is_empty() && !content.description.contains(&facts) && addendum.chars().count() <= limits::TEXT {
            content.description = addendum;
        }
    }
}

/// Reproduction steps, attempted solutions and missing information, in this order. Locked lists only grow.
fn merge_lists(content: &mut TicketContent, new: [Vec<String>; 3], is_locked: impl Fn(&str) -> bool) {
    let [steps, solutions, missing] = new.map(fit_list);
    for (field, target, items) in [
        ("reproduction_steps", &mut content.reproduction_steps, steps),
        ("attempted_solutions", &mut content.attempted_solutions, solutions),
    ] {
        if is_locked(field) {
            append(target, items);
        } else if !items.is_empty() {
            *target = items;
        }
    }
    if is_locked("missing_information") {
        append(&mut content.missing_information, missing);
    } else {
        // Also when empty: the answers have arrived.
        content.missing_information = missing;
    }
}
