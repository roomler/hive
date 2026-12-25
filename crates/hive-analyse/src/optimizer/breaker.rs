//! What may change by itself in an early layer: a date, a counter or an id.
//!
//! A prompt cache matches from the first byte of a request on, so one changed line of an instruction
//! file has everything behind it written again (`docs/concepts/prompt.md`). A date in a sentence
//! changes nothing: "since 2030-01-07 the export runs at night" says the same tomorrow. So a line is
//! found only where its words say that the value moves: a label that stands for the state of now,
//! such as `Last updated`, with a value of the sort behind it and nothing else.
//!
//! A number behind a label is most often a setting, as in `Number of workers: 4`. So the labels of a
//! counter are a short list, and what is found is told and never proposed for deletion: whether the
//! line changes, whoever keeps the file knows.

use super::{Evidence, Fault, Kind, Opening, Place};
use crate::optimizer::text::Sort;

/// The sort of a value that changes by itself.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Varies {
    /// A date.
    Date,
    /// A number that something counts.
    Counter,
    /// The id of a session, a run or a commit.
    Id,
}

/// A value that changes by itself.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Varying {
    /// Its sort.
    pub sort: Varies,
    /// The words that say so, in lower case.
    pub label: String,
    /// The value.
    pub value: String,
}

/// Labels of a date of now.
const DATES: &[&str] = &[
    "current date",
    "date",
    "generated",
    "generated at",
    "generated on",
    "last change",
    "last changed",
    "last edited",
    "last modified",
    "last update",
    "last updated",
    "modified",
    "now",
    "today",
    "today is",
    "today's date",
    "updated",
    "updated on",
];

/// Labels of a number that something counts.
const COUNTERS: &[&str] = &[
    "build number",
    "counter",
    "iteration",
    "open issues",
    "open pull requests",
    "open tickets",
    "run number",
    "tests passing",
];

/// Labels of an id.
const IDS: &[&str] = &[
    "current commit",
    "last commit",
    "run id",
    "session id",
    "trace id",
];

/// Labels that need no colon behind them.
const BARE: &[&str] = &["last updated", "today is", "updated on"];

/// The months, by their first three letters.
const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The lines of the layers that hold such a value.
pub(super) fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let mut found = Vec::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        for (line, is) in layer.text.lines().iter().enumerate() {
            if matches!(is.sort, Sort::Code | Sort::Comment | Sort::Blank) {
                continue;
            }
            if let Some(varying) = varying(layer.text.line(line)) {
                found.push(Fault {
                    kind: Kind::Breaker,
                    owner: layer.owner,
                    place: Some(Place::new(at, line..line + 1)),
                    evidence: Evidence::Varies(varying),
                });
            }
        }
    }
    found
}

/// The value that changes by itself in a line.
fn varying(line: &str) -> Option<Varying> {
    let plain: String = line
        .chars()
        .filter(|sign| !matches!(sign, '*' | '`' | '|'))
        .collect();
    let plain = plain.trim_matches([' ', '\t', '#', '-', '+', '_', '>', '(', ')', '\u{feff}']);
    let (label, value) = match plain.split_once(':') {
        Some((label, value)) => (label.trim().to_lowercase(), value),
        None => {
            let lower = plain.to_ascii_lowercase();
            let label = BARE.iter().find(|label| {
                let behind = lower.strip_prefix(**label);
                behind.is_some_and(|behind| behind.starts_with(' '))
            })?;
            ((*label).to_owned(), &plain[label.len()..])
        }
    };
    let words: Vec<&str> = value
        .split_whitespace()
        .map(|word| word.trim_matches([',', '.', ';', '(', ')', '_']))
        .collect();
    let known = |labels: &[&str]| labels.contains(&label.as_str());
    let (sort, value) = if known(DATES) {
        (Varies::Date, date(&words)?)
    } else if known(COUNTERS) || known(IDS) {
        // Alone behind its label: "Build number: 4 digits at least" is a rule.
        let [value] = words[..] else {
            return None;
        };
        let is_number = !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
        let (sort, is_one) = if known(IDS) {
            (Varies::Id, is_id(value))
        } else {
            (Varies::Counter, is_number)
        };
        (sort, is_one.then(|| value.to_owned())?)
    } else {
        return None;
    };
    Some(Varying { sort, label, value })
}

/// The date that words are: `2030-01-07`, with a time behind a `T` or without one, `7 January 2030`
/// or `January 7, 2030`. A sentence behind it may be a rule, so nothing else stands there.
fn date(words: &[&str]) -> Option<String> {
    let number = |text: &str, long: std::ops::RangeInclusive<usize>| {
        long.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    let month = |text: &str| {
        let start = text.get(..3).map(str::to_ascii_lowercase);
        let letters = text.bytes().all(|byte| byte.is_ascii_alphabetic());
        letters && start.is_some_and(|start| MONTHS.contains(&start.as_str()))
    };
    let first = *words.first()?;
    let day = first.split(['T', 't']).next().unwrap_or(first);
    if words.len() == 1
        && let [year, month, day] = day.split('-').collect::<Vec<_>>()[..]
        && number(year, 4..=4)
        && number(month, 1..=2)
        && number(day, 1..=2)
    {
        return Some(first.to_owned());
    }
    let [one, two, year] = *words else {
        return None;
    };
    let written = (number(one, 1..=2) && month(two)) || (month(one) && number(two, 1..=2));
    (written && number(year, 4..=4)).then(|| format!("{one} {two} {year}"))
}

/// Whether a word is the id of something: a UUID, or the hash of a commit.
fn is_id(word: &str) -> bool {
    let hex = word.bytes().filter(u8::is_ascii_hexdigit).count();
    let dashes = word.bytes().filter(|byte| *byte == b'-').count();
    let a_uuid = word.len() == 36 && hex == 32 && dashes == 4;
    let a_hash = (7..=64).contains(&word.len())
        && hex == word.len()
        && word.bytes().any(|byte| byte.is_ascii_digit());
    a_uuid || a_hash
}

#[cfg(test)]
mod tests {
    use super::super::Owner;
    use super::super::tests::layer;
    use super::*;

    #[test]
    fn a_line_whose_words_say_that_its_value_moves_is_found() {
        for (line, sort, label, value) in [
            (
                "Last updated: 2030-01-07",
                Varies::Date,
                "last updated",
                "2030-01-07",
            ),
            (
                "_Last updated 2030-01-07._",
                Varies::Date,
                "last updated",
                "2030-01-07",
            ),
            (
                "Now: 2030-01-07T08:00:00Z",
                Varies::Date,
                "now",
                "2030-01-07T08:00:00Z",
            ),
            (
                "Today is 7 January 2030.",
                Varies::Date,
                "today is",
                "7 January 2030",
            ),
            (
                "- **Date**: January 7, 2030",
                Varies::Date,
                "date",
                "January 7 2030",
            ),
            ("| Updated: 2030-1-7 |", Varies::Date, "updated", "2030-1-7"),
            ("Open tickets: 214", Varies::Counter, "open tickets", "214"),
            (
                "> Build number: 4711.",
                Varies::Counter,
                "build number",
                "4711",
            ),
            (
                "Session id: 019af463-8f9b-7001-8203-040506070809",
                Varies::Id,
                "session id",
                "019af463-8f9b-7001-8203-040506070809",
            ),
            (
                "Last commit: `3f9a0c1`",
                Varies::Id,
                "last commit",
                "3f9a0c1",
            ),
        ] {
            let expected = Varying {
                sort,
                label: label.to_owned(),
                value: value.to_owned(),
            };
            assert_eq!(varying(line), Some(expected), "{line}");
        }
    }

    #[test]
    fn a_line_that_says_the_same_tomorrow_is_not() {
        for line in [
            "Since 2030-01-07 the export runs at night.",
            "The export runs at night (decided on 2030-01-07).",
            "Decided: 2030-01-07",
            "Port: 8080",
            "Build: run `just build` first",
            "Build: 4 jobs at once are too many",
            "Updated: whenever a test changes",
            "Commit: one for each change",
            "Commit: defaced",
            "Session: one per ticket",
            "Today is a good day.",
            "Date: 2030",
            "Updated: 2030-01-07 the queue moved, never use the old one.",
            "Updated: 7 January 2030 never use the old queue.",
            "As of 2030-01-07 every request needs a key.",
            "as of 2030-01-07 and never by day.",
            "Number of workers: 4",
            "Number of reviewers: 2",
            "Total retries: 3",
            "Current limit: 5",
            "Open files: 1024",
            "Commit: 3f9a0c1d",
            "Last commit: 3f9a0c1 or later",
            "Date: 1.2.3-4-5",
            "",
            ":",
        ] {
            assert_eq!(varying(line), None, "{line}");
        }
    }

    #[test]
    fn a_block_of_code_shows_such_a_line_and_has_none() {
        let text = "---\nupdated: 2030-01-07\n---\n```\nDate: 2030-01-07\n```\nBuild number: 12\n";
        let layers = [layer(Owner::Person, text)];
        let found = find(&Opening {
            layers: &layers,
            ..Opening::default()
        });
        let places: Vec<_> = found.iter().map(|fault| fault.place.clone()).collect();
        assert_eq!(
            places,
            [Some(Place::new(0, 1..2)), Some(Place::new(0, 6..7))]
        );
    }
}
