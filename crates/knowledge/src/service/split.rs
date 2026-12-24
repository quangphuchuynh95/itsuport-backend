//! Cuts a document into passages, one per heading, long ones at paragraphs.

const MAX_PASSAGE_CHARS: usize = 1500;

fn heading(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('#');
    let level = line.len() - text.len();
    ((1..=6).contains(&level) && text.starts_with(' ')).then(|| text.trim())
}

/// The first heading, or `None`.
pub fn title(text: &str) -> Option<&str> {
    text.lines().find_map(heading)
}

/// `(heading, text)` pairs in document order. Lines in code fences are never headings.
pub fn passages(title: &str, text: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let (mut current, mut body, mut fenced) = (title.to_owned(), String::new(), false);
    for line in text.lines() {
        fenced ^= line.trim_start().starts_with("```");
        if let Some(next) = heading(line).filter(|_| !fenced) {
            push(&mut result, &current, &body);
            next.clone_into(&mut current);
            body.clear();
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    push(&mut result, &current, &body);
    result
}

fn push(result: &mut Vec<(String, String)>, heading: &str, body: &str) {
    let mut part = String::new();
    for paragraph in body.split("\n\n").map(str::trim).filter(|text| !text.is_empty()) {
        if !part.is_empty() && part.chars().count() + paragraph.chars().count() > MAX_PASSAGE_CHARS {
            result.push((heading.to_owned(), std::mem::take(&mut part)));
        }
        if !part.is_empty() {
            part.push_str("\n\n");
        }
        part.push_str(paragraph);
    }
    if !part.is_empty() {
        result.push((heading.to_owned(), part));
    }
}
