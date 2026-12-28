//! The questions the AI proposes, before the employee sees them.

use std::collections::HashSet;

use crate::dto::Question;

/// Questions of one message.
const MAX_QUESTIONS: usize = 3;
/// Answers to choose from. Free text is always possible.
const MAX_OPTIONS: usize = 6;
const MAX_QUESTION_CHARS: usize = 300;
const MAX_OPTION_CHARS: usize = 80;

/// What makes two texts the same question or option.
fn key(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}

/// The trimmed text when it is usable and new. Remembers it.
fn fresh(text: &str, max_chars: usize, seen: &mut HashSet<String>) -> Option<String> {
    let text = text.trim();
    let is_usable = text.chars().count() <= max_chars && text.chars().any(char::is_alphanumeric);
    (is_usable && seen.insert(key(text))).then(|| text.to_owned())
}

/// Drops what is blank, too long, repeated or in `asked`, the texts of earlier questions. A single option is no choice,
/// so such a question takes only free text.
pub fn clean<'a>(proposed: &[Question], asked: impl Iterator<Item = &'a str>) -> Vec<Question> {
    let mut seen: HashSet<String> = asked.map(key).collect();
    let mut questions = Vec::new();
    for question in proposed {
        let Some(text) = fresh(&question.text, MAX_QUESTION_CHARS, &mut seen) else {
            continue;
        };
        let mut known = HashSet::new();
        let mut options: Vec<String> = question
            .options
            .iter()
            .filter_map(|option| fresh(option, MAX_OPTION_CHARS, &mut known))
            .take(MAX_OPTIONS)
            .collect();
        if options.len() < 2 {
            options.clear();
        }
        questions.push(Question {
            text,
            multiple: question.multiple && !options.is_empty(),
            options,
        });
        if questions.len() == MAX_QUESTIONS {
            break;
        }
    }
    questions
}

/// Questions as the AI reads them in the history.
pub fn as_text(questions: &[Question]) -> String {
    let lines = questions.iter().map(|question| {
        if question.options.is_empty() {
            format!("- {}", question.text)
        } else {
            format!("- {} ({})", question.text, question.options.join(" / "))
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}
