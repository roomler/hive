//! The one format of what one generation gives the next: front matter that Hive writes, a title and
//! nine sections (`docs/concepts/rotation.md`, one handoff format). A handoff and a pack have the
//! same sections, so the next generation reads both alike.
//!
//! The events stand, and the front matter is a copy written from them ([`Front`]). Nothing here
//! reads it: [`Sections::read`] passes over what stands before the first section, so a front matter
//! that somebody changed changes nothing.
//!
//! A section is read as an agent writes it: at any level of heading, with a number or a colon at its
//! name, and in capitals or not. A line inside a fence of code is no heading. A heading that is none
//! of the nine stays as text in the section that it stands in, so nothing that the agent wrote is
//! dropped.

use core::fmt::{self, Write as _};
use std::collections::BTreeMap;

use hive_core::name::HarnessName;
use hive_core::placement::Tier;
use hive_core::spine::{Generation, RotationCause};

/// A section, in the order in which the sections stand.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Section {
    /// What the work is for, and when it is done.
    Goal,
    /// What is finished.
    Done,
    /// What is begun and not finished.
    InFlight,
    /// What was decided, and why.
    Decisions,
    /// What was tried and does not work.
    DeadEnds,
    /// The files that matter.
    Files,
    /// How the work is checked, and what the last check said.
    Verification,
    /// What comes next.
    Next,
    /// What nobody has answered yet.
    OpenQuestions,
}

impl Section {
    /// Every section, in its order.
    pub const ALL: [Self; 9] = [
        Self::Goal,
        Self::Done,
        Self::InFlight,
        Self::Decisions,
        Self::DeadEnds,
        Self::Files,
        Self::Verification,
        Self::Next,
        Self::OpenQuestions,
    ];

    /// Its heading.
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Goal => "Goal",
            Self::Done => "Done",
            Self::InFlight => "In flight",
            Self::Decisions => "Decisions",
            Self::DeadEnds => "Dead ends",
            Self::Files => "Files",
            Self::Verification => "Verification",
            Self::Next => "Next",
            Self::OpenQuestions => "Open questions",
        }
    }

    /// The section that a line begins, where the line is a heading of one. A line that is set in by
    /// four spaces is code, as Markdown reads it.
    fn of_line(line: &str) -> Option<Self> {
        let title = line
            .trim_start_matches(' ')
            .strip_prefix('#')
            .filter(|_| !line.starts_with("    "))?
            .trim_start_matches('#');
        if !title.starts_with([' ', '\t']) {
            return None;
        }
        let title = title
            .trim_start_matches(|c: char| c.is_whitespace() || c.is_ascii_digit() || c == '.')
            .trim_end_matches(|c: char| c.is_whitespace() || c == ':' || c == '#');
        Self::ALL
            .into_iter()
            .find(|section| title.eq_ignore_ascii_case(section.heading()))
            .or_else(|| {
                title
                    .eq_ignore_ascii_case("Next steps")
                    .then_some(Self::Next)
            })
    }
}

/// The sections of a handoff or a pack, each with its text. A section without a text is not there.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Sections(BTreeMap<Section, String>);

impl Sections {
    /// Reads the sections of a text. What stands before the first of them is passed over, and two
    /// texts under one heading are one section, the second after the first. A text that stands in
    /// one fence of code as a whole, as a model may answer, is read inside it.
    pub fn read(text: &str) -> Self {
        let lines: Vec<&str> = text.lines().collect();
        let read = Self::read_lines(&lines);
        if !read.0.is_empty() {
            return read;
        }
        let Some((at, open)) = lines
            .iter()
            .enumerate()
            .find_map(|(at, line)| Some((at, Fence::of(line)?)))
        else {
            return read;
        };
        let inside = &lines[at + 1..];
        let end = inside
            .iter()
            .rposition(|line| open.closed_by(line))
            .unwrap_or(inside.len());
        Self::read_lines(&inside[..end])
    }

    fn read_lines(lines: &[&str]) -> Self {
        let mut read = Self::default();
        let mut at = None;
        let mut text = String::new();
        let mut fences = Fences::default();
        for line in lines {
            if !fences.take(line)
                && let Some(section) = Section::of_line(line)
            {
                read.add(at, &text);
                text.clear();
                at = Some(section);
                continue;
            }
            text.push_str(line);
            text.push('\n');
        }
        read.add(at, &text);
        read
    }

    /// Adds a text to a section, after what stands there. A text of white space alone is none, and
    /// so are the words that stand in a section without one.
    fn add(&mut self, section: Option<Section>, text: &str) {
        let (Some(section), text) = (section, trimmed(text)) else {
            return;
        };
        if text.is_empty() || text == NOTHING {
            return;
        }
        let held = self.0.entry(section).or_default();
        if !held.is_empty() {
            held.push_str("\n\n");
        }
        held.push_str(&settled(text));
    }

    /// Sets the text of a section. A text that is none, as [`Sections::read`] takes it, takes the
    /// section away.
    pub fn set(&mut self, section: Section, text: &str) {
        self.0.remove(&section);
        self.add(Some(section), text);
    }

    /// The text of a section, where it has one.
    pub fn get(&self, section: Section) -> Option<&str> {
        self.0.get(&section).map(String::as_str)
    }

    /// The sections that have no text, in their order. A handoff is complete where there is none.
    pub fn missing(&self) -> Vec<Section> {
        Section::ALL
            .into_iter()
            .filter(|section| !self.0.contains_key(section))
            .collect()
    }

    /// These sections, with each that has no text taken from `other`.
    pub fn filled_from(mut self, other: &Self) -> Self {
        for (section, text) in &other.0 {
            self.0.entry(*section).or_insert_with(|| text.clone());
        }
        self
    }
}

/// How many sections there are and how long, and nothing of what they say: the text may hold a
/// secret until the sanitizer read it.
impl fmt::Debug for Sections {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.0.iter().map(|(section, text)| (section, text.len())))
            .finish()
    }
}

/// A text that stands in a section without reaching out of it: a line that would begin a section
/// stands in bold and is no heading, and a fence of code that the text leaves open is closed.
fn settled(text: &str) -> String {
    let mut fences = Fences::default();
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let fenced = fences.take(line);
        let section = Section::of_line(line).filter(|_| !fenced);
        lines.push(section.map_or_else(
            || line.to_owned(),
            |section| format!("**{}**", section.heading()),
        ));
    }
    if let Some(open) = fences.0 {
        lines.push(open.mark());
    }
    lines.join("\n")
}

/// The opening of a fence of code: its sign, and how often it stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Fence {
    sign: char,
    long: usize,
}

impl Fence {
    /// The fence that a line opens, where it opens one: three or more of one sign.
    fn of(line: &str) -> Option<Self> {
        let line = line.trim_start();
        let sign = line
            .chars()
            .next()
            .filter(|sign| ['`', '~'].contains(sign))?;
        let rest = line.trim_start_matches(sign);
        let long = line.len() - rest.len();
        // Three signs with a further one in the line are code within the line and no fence.
        (long >= 3 && !(sign == '`' && rest.contains(sign))).then_some(Self { sign, long })
    }

    /// Whether a line closes the fence: as many of its sign or more, and nothing after them.
    fn closed_by(self, line: &str) -> bool {
        let line = line.trim();
        line.len() >= self.long && line.chars().all(|sign| sign == self.sign)
    }

    /// The line that closes it.
    fn mark(self) -> String {
        core::iter::repeat_n(self.sign, self.long).collect()
    }
}

/// The fence that is open while the lines of a text are read, one after another.
#[derive(Clone, Copy, Debug, Default)]
struct Fences(Option<Fence>);

impl Fences {
    /// Takes the next line, and says whether it is of a fence: its opening, its closing or a line
    /// between the two.
    fn take(&mut self, line: &str) -> bool {
        match self.0 {
            Some(open) => {
                if open.closed_by(line) {
                    self.0 = None;
                }
                true
            }
            None => {
                self.0 = Fence::of(line);
                self.0.is_some()
            }
        }
    }
}

/// A text without the empty lines before it and the white space after it. The white space at the
/// start of its first line stays, since it may be the indent of a list or of code.
fn trimmed(text: &str) -> &str {
    let text = text.trim_end();
    let start = text.find(|c: char| !c.is_whitespace()).unwrap_or(0);
    let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
    &text[line..]
}

/// What the front matter says: a copy of what the events say of the generation that ends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Front {
    /// The address of the agent, its run and its name, such as `media-ep26/finish-1`.
    pub agent: String,
    /// The name of its run.
    pub run: String,
    /// The generation that ends.
    pub generation: Generation,
    /// Where that generation ran.
    pub from: From,
    /// Why the agent rotates.
    pub cause: RotationCause,
}

/// Where a generation ran, by the names that the person knows. What no event says is left out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct From {
    /// The harness.
    pub harness: HarnessName,
    /// The tier, where the router chose one.
    pub tier: Option<Tier>,
    /// The name of the account, where it is known.
    pub account: Option<String>,
    /// The name of the node, where it is known.
    pub node: Option<String>,
}

/// Which of the two a document is, by the word of its title.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Title {
    /// The agent wrote it.
    Handoff,
    /// Hive built it from the transcript.
    Pack,
}

/// Writes the document: the front matter, the title and every section in its order. A section with
/// no text says so, so that the next generation knows a gap from a thing that was forgotten here.
pub fn write(title: Title, front: &Front, sections: &Sections) -> String {
    let From {
        harness,
        tier,
        account,
        node,
    } = &front.from;
    let mut from = format!("harness: {}", value(harness.as_str()));
    for (key, given) in [
        ("tier", tier.map(tier_name)),
        ("account", account.as_deref()),
        ("node", node.as_deref()),
    ] {
        if let Some(given) = given {
            let _ = write!(from, ", {key}: {}", value(given));
        }
    }
    let ends = front.generation;
    let next = ends
        .next()
        .map_or_else(|| "the next".to_owned(), |next| next.to_string());
    let title = match title {
        Title::Handoff => "Handoff",
        Title::Pack => "Pack",
    };
    let mut text = format!(
        "---\nagent: {}\nrun: {}\ngeneration: {}\nfrom: {{ {from} }}\ncause: {}\n---\n# {title} {ends} to {next}\n",
        value(&front.agent),
        value(&front.run),
        ends.get(),
        cause_name(front.cause),
    );
    for section in Section::ALL {
        let _ = write!(
            text,
            "\n## {}\n\n{}\n",
            section.heading(),
            sections.get(section).unwrap_or(NOTHING)
        );
    }
    text
}

/// Whether a text is a document that [`write()`] wrote: it has its title, and every heading.
pub fn is_document(text: &str) -> bool {
    let title = |line: &str| line.starts_with("# Handoff g") || line.starts_with("# Pack g");
    let mut headings = text.lines().filter_map(Section::of_line);
    text.lines().any(title)
        && Section::ALL
            .into_iter()
            .all(|section| headings.any(|heading| heading == section))
}

/// What stands in a section that has no text.
pub const NOTHING: &str = "Nothing was recorded.";

/// A value of the front matter: as it is where it is a plain word, and otherwise in quotes, whose
/// escapes are those of JSON, which YAML reads alike.
fn value(text: &str) -> String {
    let plain = text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
        && !["null", "true", "false", "yes", "no", "on", "off", "y", "n"]
            .iter()
            .any(|word| text.eq_ignore_ascii_case(word));
    if plain {
        return text.to_owned();
    }
    serde_json::Value::from(text).to_string()
}

/// The word of a tier, as every file spells it.
const fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// The word of a cause, as the events spell it.
const fn cause_name(cause: RotationCause) -> &'static str {
    match cause {
        RotationCause::Context => "context",
        RotationCause::Cache => "cache",
        RotationCause::Account => "account",
        RotationCause::Tier => "tier",
        RotationCause::Place => "place",
        RotationCause::Loss => "loss",
    }
}

#[cfg(test)]
mod tests;
