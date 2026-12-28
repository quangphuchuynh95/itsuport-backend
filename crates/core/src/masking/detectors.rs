//! Finds sensitive values: the detectors of `leakguard`, and our own for what it lacks or gets wrong.

use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::LazyLock;

use leakguard::Detector;
use leakguard::detectors as known;
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Secret,
    Email,
    Phone,
    Card,
    Iban,
    Id,
    Ip,
    Mac,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Secret => "SECRET",
            Self::Email => "EMAIL",
            Self::Phone => "PHONE",
            Self::Card => "CARD",
            Self::Iban => "IBAN",
            Self::Id => "ID",
            Self::Ip => "IP",
            Self::Mac => "MAC",
        }
    }
}

/// Bytes of the text that are one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub category: Category,
}

type Detectors = Vec<Box<dyn Detector>>;
/// Whether a labelled value counts as a secret.
type Accepts = fn(&str) -> bool;

static SECRETS: LazyLock<Detectors> = LazyLock::new(|| {
    vec![
        Box::new(known::AzureConnectionString),
        Box::new(known::TelegramToken),
        Box::new(known::DiscordToken),
        Box::new(known::Jwt),
        Box::new(known::GitHubToken),
        Box::new(known::SlackToken),
        Box::new(known::StripeKey),
        Box::new(known::OpenAiKey),
        Box::new(known::GoogleApiKey),
        Box::new(known::AwsAccessKey),
        Box::new(known::UrlCredentials),
    ]
});

static PERSONAL: LazyLock<Vec<(Category, Box<dyn Detector>)>> = LazyLock::new(|| {
    vec![
        (Category::Email, Box::new(known::Email)),
        (Category::Iban, Box::new(known::Iban)),
        (Category::Card, Box::new(known::CreditCard)),
        (Category::Mac, Box::new(known::MacAddress)),
    ]
});

/// Compiles one of our own patterns.
#[expect(clippy::expect_used, reason = "the patterns are constants and the tests use each")]
pub fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a valid pattern")
}

/// A value up to the next space, or a quoted one. A quote before JSON punctuation ends it too.
const VALUE: &str = r#"(?:[`*]{1,2}[ \t]+)?(?:"([^"\n]+)"|'([^'\n]+)'|([^\s"]+(?:"[^\s",:}\]][^\s"]*)*))"#;
const PASSWORD: &str = r"(?i)(?:password|passwd|passphrase|passcode|pwd|secret|\bpass|\bmk|m[ậa]t\s?kh[ẩa]u)";

/// `password: x`. Any value counts.
static PASSWORDS: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"{PASSWORD}["'`*]{{0,2}}[ \t]*[:=：>]{{1,2}}[ \t]*{VALUE}"#)));
/// `token: x`. Logs also say `token: expired`, so the value must look like one.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    let label = r"(?i)(?:token|credentials?|(?:api|access|secret|private|account)[ _-]?key(?:[ _-]?id)?)";
    pattern(&format!(r#"{label}["'`*]{{0,2}}[ \t]*[:=：>]{{1,2}}[ \t]*{VALUE}"#))
});
/// `the password for the VPN is x`, `mật khẩu wifi: x`. The value must look like one.
static SENTENCES: LazyLock<Regex> = LazyLock::new(|| {
    let words = r"(?:[ \t]+[\p{L}\d()_-]+){0,4}?";
    pattern(&format!(
        r"{PASSWORD}{words}(?:[ \t]*[:=：]|[ \t]+(?:is|là|la)[ \t]*:?)[ \t]*{VALUE}"
    ))
});
static HEADERS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?i)(?:authorization["']?[ \t]*[:=][ \t]*["']?((?:[a-z]+[ \t]+)?[^\s"']+)|\bbearer[ \t]+([\w.~+/=-]{16,}))"#,
    )
});
static GITLAB: LazyLock<Regex> = LazyLock::new(|| pattern(r"(glpat-[\w.-]{16,})"));
static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY"));
static KEY_END: LazyLock<Regex> = LazyLock::new(|| pattern(r#"-----END [A-Z0-9 ]*-----|""#));

static PHONE: LazyLock<Regex> = LazyLock::new(|| {
    let gap = r"[ .()-]{0,2}";
    pattern(&format!(
        r"\+[1-9](?:{gap}[0-9]){{7,14}}|(?:84{gap}|0)(?:[35789](?:{gap}[0-9]){{8}}|2(?:{gap}[0-9]){{9}})"
    ))
});
static CITIZEN_ID: LazyLock<Regex> = LazyLock::new(|| {
    let label = r"(?:cccd|cmnd|cmtnd|c[ăa]n c[ưu][ớo]c|ch[ứu]ng minh|citizen id|national id)";
    pattern(&format!(
        r"(?i){label}[^0-9\n]{{0,30}}([0-9]{{3}}(?:[ .-]?[0-9]{{3}}){{2,3}})"
    ))
});
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[0-9A-Fa-f:.]{3,}"));
static UUID: LazyLock<Regex> = LazyLock::new(|| pattern(r"[0-9A-Fa-f]{8}-(?:[0-9A-Fa-f]{4}-){3}[0-9A-Fa-f]{12}"));
/// In JSON, `\nann@example.com` holds the address of Ann, not of Nann.
static JSON_ESCAPE: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\\(?:u[0-9A-Fa-f]{4}|[nrtbf"\\/])"#));

/// The sensitive values in order, without overlaps.
pub fn find(text: &str) -> Vec<Span> {
    // Line breaks of the same length keep every position.
    let plain = JSON_ESCAPE.replace_all(text, |found: &regex::Captures<'_>| "\n".repeat(found[0].len()));
    let mut spans = Vec::new();
    // A real backslash can be part of a secret, so the text as it is counts too.
    for text in [text, &*plain] {
        secrets(text, &mut spans);
    }
    let secrets = spans.clone();
    let uuids: Vec<_> = UUID.find_iter(&plain).map(|found| found.range()).collect();
    let mut found = Vec::new();
    personal(&plain, &mut found);
    found.retain(|span| {
        // In `https://ann:pw@example.com` the host is no part of an address.
        let is_host = span.category == Category::Email
            && secrets
                .iter()
                .any(|secret| (secret.start..secret.end).contains(&span.start) && text[secret.end..].starts_with('@'));
        !is_host && !uuids.iter().any(|uuid| span.start < uuid.end && uuid.start < span.end)
    });
    spans.extend(found);
    merge(spans)
}

/// Joins overlapping spans, so that no part of a value stays. A secret wins over personal data.
fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| (span.start, std::cmp::Reverse(span.end)));
    let mut merged: Vec<Span> = Vec::new();
    for span in spans {
        match merged.last_mut().filter(|last| span.start < last.end) {
            Some(last) => {
                last.end = last.end.max(span.end);
                if span.category == Category::Secret {
                    last.category = Category::Secret;
                }
            }
            None => merged.push(span),
        }
    }
    merged
}

fn secrets(text: &str, spans: &mut Vec<Span>) {
    let mut add = |start, end| {
        spans.push(Span {
            start,
            end,
            category: Category::Secret,
        });
    };
    let mut matches = Vec::new();
    for detector in &*SECRETS {
        detector.detect(text, &mut matches);
    }
    for found in matches {
        add(found.start, found.end);
    }
    let labelled: [(&Regex, Accepts); 5] = [
        (&PASSWORDS, |_| true),
        (&TOKENS, |value| value.len() >= 16 || looks_random(value)),
        (&SENTENCES, looks_random),
        (&HEADERS, |_| true),
        (&GITLAB, |_| true),
    ];
    for (regex, accepts) in labelled {
        for found in regex.captures_iter(text) {
            // Exactly one of the groups holds the value.
            if let Some(value) = found.iter().skip(1).flatten().next()
                && accepts(value.as_str())
            {
                add(value.start(), value.end());
            }
        }
    }
    for found in PRIVATE_KEY.find_iter(text) {
        // A log that was cut off has no end line. A quote ends the JSON string around the key.
        let end = KEY_END.find_at(text, found.end()).map_or(text.len(), |end| {
            if end.as_str() == "\"" { end.start() } else { end.end() }
        });
        add(found.start(), end);
    }
}

/// Whether a word is more likely a secret than a part of the sentence.
fn looks_random(value: &str) -> bool {
    let value = value.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
    value.chars().count() >= 4
        && value
            .chars()
            .any(|char| char.is_ascii_digit() || "@#$%^&*_+=|~!?\\{}[]<>".contains(char))
}

fn personal(text: &str, spans: &mut Vec<Span>) {
    let mut add = |start, end, category| spans.push(Span { start, end, category });
    let mut matches = Vec::new();
    for (category, detector) in &*PERSONAL {
        detector.detect(text, &mut matches);
        for found in matches.drain(..) {
            add(found.start, found.end, *category);
        }
    }
    for found in PHONE.find_iter(text) {
        if is_phone(&text[..found.start()], &text[found.end()..]) {
            add(found.start(), found.end(), Category::Phone);
        }
    }
    for id in CITIZEN_ID.captures_iter(text).filter_map(|found| found.get(1)) {
        if !text[id.end()..].starts_with(|next: char| next.is_ascii_digit()) {
            add(id.start(), id.end(), Category::Id);
        }
    }
    for found in ADDRESS.find_iter(text) {
        let mut value = found.as_str().trim_end_matches('.');
        if value.ends_with(':') && !value.ends_with("::") {
            value = &value[..value.len() - 1];
        }
        let end = found.start() + value.len();
        // `10.0.0.5:8080` holds an address and a port.
        let host = value.split(':').next().unwrap_or_default();
        if host.parse::<Ipv4Addr>().is_ok() {
            add(found.start(), found.start() + host.len(), Category::Ip);
        } else if value.parse::<Ipv6Addr>().is_ok()
            // `std::fmt` holds `d::f`.
            && value.contains(|char: char| char.is_ascii_digit())
            && !text[..found.start()].ends_with(is_word)
            && !text[end..].starts_with(is_word)
        {
            add(found.start(), end, Category::Ip);
        }
    }
}

fn is_word(char: char) -> bool {
    char.is_alphanumeric() || char == '_'
}

/// Whether digits between these texts are a number of their own, not a part of a date, a clock or a hash.
fn is_phone(before: &str, after: &str) -> bool {
    let mut previous = before.chars().rev();
    let starts = match previous.next() {
        Some('.' | '-') => !previous.next().is_some_and(|char| char.is_ascii_digit()),
        Some(char) => !char.is_ascii_hexdigit() && char != '_',
        None => true,
    };
    let mut next = after.chars();
    let ends = match next.next() {
        Some(':') => !next.next().is_some_and(|char| char.is_ascii_digit()),
        Some(char) => !is_word(char),
        None => true,
    };
    starts && ends
}
