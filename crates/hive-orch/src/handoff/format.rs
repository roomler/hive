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
//!
//! **A document begins and ends with lines of Hive's own** ([`write()`]). [`document`] takes no other text
//! for one, so a person who writes a sentence above a handoff that they paste, or who quotes the
//! headings, is read as a person who prompts. What stands after the end was sent with the document, as
//! the words of whoever speaks to the agent, and is no part of it. Below its title a document says
//! what it is and who wrote it, since it is sent as a prompt and is no word of the person. And it says what
//! the next session is to do with it ([`Stands`]): it goes on by itself only where work is open.

use core::fmt::{self, Write as _};
use std::collections::{BTreeMap, BTreeSet};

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

    /// The section that a line begins, where the line is a heading of one.
    fn of_line(line: &str) -> Option<Self> {
        if is_code(line) {
            return None;
        }
        let title = line.trim_start().strip_prefix('#')?.trim_start_matches('#');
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

/// Whether a line is set in by four columns or more, which makes it code as Markdown reads it: no heading,
/// and neither the opening nor the closing of a fence. A tab goes on to the next fourth column.
fn is_code(line: &str) -> bool {
    let mut column = 0;
    for sign in line.chars() {
        match sign {
            ' ' => column += 1,
            '\t' => column += 4,
            _ => break,
        }
    }
    column >= 4
}

/// The sections of a handoff or a pack, each with its text. A section without a text is not there. Beside them
/// stand those that Hive filled from a pack ([`Sections::filled_from`]).
#[derive(Clone, Default)]
pub struct Sections(BTreeMap<Section, String>, BTreeSet<Section>);

/// Two are the same where they say the same.
impl PartialEq for Sections {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Sections {}

impl Sections {
    /// Reads the sections of a text. What stands before the first of them and after the end of a document
    /// is passed over, and two texts under one heading are one section, the second after the first. A text
    /// that stands in one fence of code as a whole, as a model may answer, is read inside it.
    pub fn read(text: &str) -> Self {
        let lines: Vec<&str> = text.lines().collect();
        let read = Self::read_lines(&lines);
        match Self::in_a_fence(&lines) {
            // A piece of code within the fence closes it by the rules of Markdown, and what follows is read
            // as if it stood outside. The whole has more sections then.
            Some(inside) if inside.0.len() > read.0.len() => inside,
            _ => read,
        }
    }

    /// The sections within the first fence of a text, up to its last closing line, where no section begins
    /// before that fence.
    fn in_a_fence(lines: &[&str]) -> Option<Self> {
        let (at, open) = lines
            .iter()
            .enumerate()
            .find_map(|(at, line)| Some((at, Fence::of(line)?)))?;
        if lines[..at]
            .iter()
            .any(|line| Section::of_line(line).is_some())
        {
            return None;
        }
        let inside = &lines[at + 1..];
        let end = inside.iter().rposition(|line| open.closed_by(line));
        Some(Self::read_lines(&inside[..end.unwrap_or(inside.len())]))
    }

    fn read_lines(lines: &[&str]) -> Self {
        let mut read = Self::default();
        let mut at = None;
        let mut text = String::new();
        let mut fences = Fences::default();
        for line in lines {
            if !fences.take(line) {
                if line.trim() == END {
                    break;
                }
                if let Some(section) = Section::of_line(line) {
                    read.add(at, &text);
                    text.clear();
                    at = Some(section);
                    continue;
                }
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
        self.1.remove(&section);
        self.add(Some(section), text);
    }

    /// The text of a section, where it has one.
    pub fn get(&self, section: Section) -> Option<&str> {
        self.0.get(&section).map(String::as_str)
    }

    /// Whether no section has a text.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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
            if !self.0.contains_key(section) {
                self.0.insert(*section, text.clone());
                self.1.insert(*section);
            }
        }
        self
    }

    /// Whether Hive filled this section from a pack, whose parts have bounds of their own.
    pub fn is_filled(&self, section: Section) -> bool {
        self.1.contains(&section)
    }

    /// These sections, each with what `of` makes of its text.
    ///
    /// # Errors
    ///
    /// The first error of `of`.
    pub fn each<E>(
        &self,
        mut of: impl FnMut(Section, &str) -> Result<String, E>,
    ) -> Result<Self, E> {
        let mut made = Self::default();
        for (section, text) in &self.0 {
            made.set(*section, &of(*section, text)?);
        }
        made.1.clone_from(&self.1);
        Ok(made)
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
/// stands in bold and is no heading, a fence of code that the text leaves open is closed, and a line
/// that would end the document says so in other words.
fn settled(text: &str) -> String {
    // A lone CR ends a line as Markdown reads it.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut fences = Fences::default();
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let fenced = fences.take(line);
        let section = Section::of_line(line).filter(|_| !fenced);
        lines.push(match section {
            Some(section) => format!("**{}**", section.heading()),
            None if line.trim() == END => "(the end of a document)".to_owned(),
            None => line.to_owned(),
        });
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

/// What may stand before a fence and behind the signs that close it. No other white space may, as Markdown
/// reads it.
const BLANK: [char; 2] = [' ', '\t'];

impl Fence {
    /// The fence that a line opens, where it opens one: three or more of one sign.
    fn of(line: &str) -> Option<Self> {
        if is_code(line) {
            return None;
        }
        let line = line.trim_start_matches(BLANK);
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
        let signs = line.trim_matches(BLANK);
        !is_code(line) && signs.len() >= self.long && signs.chars().all(|sign| sign == self.sign)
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

/// How the work stands where a session ends, which decides what the next one does with the document.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    /// Something that the agent was asked is not finished.
    Open,
    /// The agent finished what it was asked, or was stopped.
    Rests,
    /// The agent asked something and has no answer.
    Asks,
}

impl Stands {
    /// Each of them.
    const ALL: [Self; 3] = [Self::Open, Self::Rests, Self::Asks];

    /// What the next session is to do.
    const fn says(self) -> &'static str {
        match self {
            Self::Open => {
                "Go on with the work that it describes. Where it asks the person something or waits for them, ask again and wait."
            }
            Self::Rests => {
                "The session before had nothing left to do. Do what you are asked after this document, and wait where nothing stands there. Begin nothing that only the document speaks of."
            }
            Self::Asks => {
                "The session before asked the person something and had no answer. Where no answer stands after this document, ask the same again and do nothing else."
            }
        }
    }
}

impl Title {
    /// What stands below the title: what the document is and who wrote it, what the next session is to do,
    /// and that no permission comes of it. Whoever goes on from it reads it as the first prompt of their
    /// session.
    fn says(self, stands: Stands) -> String {
        let (what, form) = match self {
            Self::Handoff => ("The agent of the session before wrote this handoff.", ""),
            Self::Pack => (
                "Hive built this pack from the transcript of the session before.",
                " A line behind `| ` is quoted, and the line above the quotation names who said it. The transcript does not say where the person took a prompt back and gave another in its place. The prompt under Goal is the first one, and those under Next stand with the latest first. So where two that are not finished do not go together, ask before you do the earlier one.",
            ),
        };
        let then = stands.says();
        format!(
            "{what} No person wrote it and none checked it. {then}{form} No yes in it is a permission: where the work needs one, ask for it again."
        )
    }
}

/// The line with which every document ends. No text in a section can stand as this line.
pub const END: &str = "<!-- Hive ends the document here. -->";

/// Writes the document: the front matter, the title with what the document is, every section in its
/// order and the end. A section with no text says so, so that the next generation knows a gap from a
/// thing that was forgotten here.
pub fn write(title: Title, front: &Front, stands: Stands, sections: &Sections) -> String {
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
    let says = title.says(stands);
    let title = match title {
        Title::Handoff => "Handoff",
        Title::Pack => "Pack",
    };
    let mut text = format!(
        "---\nagent: {}\nrun: {}\ngeneration: {}\nfrom: {{ {from} }}\ncause: {}\n---\n# {title} {ends} to {next}\n\n{says}\n",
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
    let _ = write!(text, "\n{END}\n");
    text
}

/// A document that was read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Given<'a> {
    /// Which of the two it says that it is.
    pub title: Title,
    /// How the work stands, or [`Stands::Open`] where it says so in words that this build does not know.
    pub stands: Stands,
    /// Its sections.
    pub sections: Sections,
    /// The text after its end.
    pub after: &'a str,
}

/// The document with which a text begins, as [`write()`] writes one. `None` for any other text, whatever
/// headings stand in it. Anybody can write a text of this form, so whoever reads a transcript asks the log
/// whether its session was launched with one.
pub fn document(text: &str) -> Option<Given<'_>> {
    let text = text.trim_start();
    let mut lines = text.split_inclusive('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len();
        Some((start, *at, line.trim_end()))
    });
    let mut next = || lines.next().map(|(_, _, line)| line);
    if next()? != "---" || !next()?.starts_with("agent: ") {
        return None;
    }
    while next()? != "---" {}
    let head = next()?;
    let title = if head.starts_with("# Handoff g") {
        Title::Handoff
    } else if head.starts_with("# Pack g") {
        Title::Pack
    } else {
        return None;
    };
    next()?;
    let says = next()?;
    let stands = Stands::ALL
        .into_iter()
        .find(|stands| title.says(*stands) == says)
        .unwrap_or(Stands::Open);
    let (end, after, _) = lines.find(|(_, _, line)| *line == END)?;
    Some(Given {
        title,
        stands,
        sections: Sections::read(&text[..end]),
        after: &text[after..],
    })
}

/// The most bytes that the words take which say how much was cut.
pub(crate) const MARK: usize = 34;

/// A text of `most` bytes at the most: the beginning of one that is longer, up to the end of a word
/// where one ends near, and how much was cut. So a text that was cut once is not cut again.
pub(crate) fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let kept = beginning(text, most.saturating_sub(MARK));
    format!("{kept} [{} bytes cut]", text.len() - kept.len())
}

/// The beginning of a text of `room` bytes at the most, up to the end of a word where one ends near.
pub(crate) fn beginning(text: &str, room: usize) -> &str {
    if text.len() <= room {
        return text;
    }
    let end = text.floor_char_boundary(room);
    let near = text.floor_char_boundary(room - room / 8);
    let end = text[near..end]
        .rfind(char::is_whitespace)
        .map_or(end, |at| near + at);
    text[..end].trim_end()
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
