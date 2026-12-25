//! How a pack is shown: its labels, its quotations and its lists, and what each of them may come to.
//!
//! A text that somebody else than Hive wrote stands in one of two forms: as a quotation, each line of it
//! behind `| `, or as one line of a list. Every other line is a label of Hive's. So the next pack reads the
//! parts of this one again by its labels alone ([`before`](super::before)).

use std::cell::RefCell;

use hive_adapter::Raw;
use hive_core::event::tool::ToolOutcome;
use hive_core::task::TaskStatus;
use hive_rules::sanitizer::Finder;

use super::prompts::{Asked, Giver, Givers, State, label};
use super::{Gather, Pack};
use crate::handoff::carried::clean;
use crate::handoff::format::{MARK, Section, Sections, beginning, cut};
use crate::pack::tools::Does;

/// The most bytes that a pack comes to.
pub const MOST: usize = 76_000;

/// The most bytes of the goal, the last word of the person and what the agent has not finished with, together.
/// Where they are longer, each of them has the same room and what a short one leaves goes to the long ones.
pub(super) const PROMPTED: usize = 12_000;
/// The most bytes of the summary of a compaction.
const SUMMARY: usize = 4_000;
/// The most bytes of the last words of the agent.
const WORDS: usize = 3_000;
/// The most bytes of any other prompt that is quoted.
const FINISHED: usize = 1_500;
/// The most bytes of the question that nobody answered, and of what came back for one.
const QUESTION: usize = 1_000;
const ANSWER: usize = 600;
/// The most bytes of what the harness says of a call that was refused.
const REFUSAL: usize = 600;
/// The most bytes of each section that an agent wrote in its handoff.
const SECTION: usize = 1_800;
/// The most bytes of one line: a path, a command, the title of a task or a prompt in the list.
const LINE: usize = 200;
/// How many prompts after the first are quoted, how many of those that are not finished are quoted at the
/// most, and how many stand as one line each.
const PROMPTS: usize = 3;
const OPEN_PROMPTS: usize = 12;
const PROMPT_LINES: usize = 12;
/// How many of the last commands stand.
pub(super) const COMMANDS: usize = 8;
/// How many open tasks stand, and how many that are done.
const TASKS: usize = 30;
const TASKS_BEHIND: usize = 8;
/// How many files that were changed stand, and how many that were read.
const CHANGES: usize = 20;
const READS: usize = 10;
/// How many calls that nothing answered stand, and how many that began something in the background.
pub(super) const CALLS: usize = 5;
/// How many answers and how many refusals stand.
pub(super) const ANSWERS: usize = 6;
pub(super) const REFUSALS: usize = 5;

/// What stands in the place of a text that the sanitizer held back.
pub(super) const HELD: &str = "[held back: this text could not be checked for secrets]";

/// The labels, but for those of a prompt ([`label`]). One with nothing below it is left out.
pub(super) const LABELS: [&str; 15] = [
    TASKS_DONE,
    TASKS_OPEN,
    UNANSWERED,
    UNREAD,
    BACKGROUND,
    CHANGED,
    READ,
    RAN,
    REFUSED,
    EARLIER_PROMPTS,
    COMPACTED,
    LAST_WORDS,
    ANSWERED,
    ASKED,
    HANDED,
];
pub(super) const TASKS_DONE: &str = "Tasks that are done:";
pub(super) const TASKS_OPEN: &str = "Open tasks:";
pub(super) const UNANSWERED: &str = "Calls that had no result when the session stopped:";
pub(super) const UNREAD: &str =
    "What stands in the transcript and could not be read, a word of the person perhaps:";
pub(super) const BACKGROUND: &str = "What the agent began in the background, the latest first. It ended with the session at the latest:";
pub(super) const CHANGED: &str = "Changed:";
pub(super) const READ: &str = "Read:";
pub(super) const RAN: &str = "The last commands, the latest first, and how the call of each ended:";
pub(super) const REFUSED: &str =
    "Calls that were refused, the latest first, each with what the harness said of it:";
pub(super) const EARLIER_PROMPTS: &str = "Further prompts, the latest first:";
pub(super) const COMPACTED: &str = "What the harness kept when it last compacted the session:";
pub(super) const LAST_WORDS: &str = "The last words of the agent:";
pub(super) const ANSWERED: &str = "What came back when the agent asked the person, the latest first. The questions are the agent's words. An answer is the person's, unless the text says that none came:";
pub(super) const ASKED: &str = "The agent asked the person this and had no answer:";
pub(super) const HANDED: &str =
    "The agent of an earlier session wrote this, which may be done or overtaken since:";

/// What stands behind the title of a task that is begun.
const BEGUN: &str = " (begun)";

/// What stands before each line of a quotation.
const QUOTE: &str = "| ";

/// A text that is quoted.
#[derive(Clone)]
pub(super) enum Words {
    /// As the transcript holds it.
    Raw(Raw),
    /// As it stood in the pack before: a quotation, each line behind its sign.
    Quote(String),
    /// As it stood in the pack before: one line of a list.
    Line(String),
}

/// What the sections are made with.
pub(super) struct With<'a> {
    /// A text that passed the sanitizer.
    checked: &'a dyn Fn(&str) -> String,
    /// Who gave the prompts, as the log says it.
    givers: &'a Givers<'a>,
}

impl With<'_> {
    /// An entry of a list, without its sign.
    fn entry(&self, raw: &str) -> String {
        one_line(&(self.checked)(raw), LINE)
    }

    /// A quotation of `most` bytes at the most.
    fn quote(&self, words: &Words, most: usize) -> String {
        match words {
            Words::Raw(raw) => quoted(&(self.checked)(raw.as_str()), most),
            // A value of several lines is in one piece only where no sign stands before each line.
            Words::Quote(quote) => {
                let (lines, before) = went_before(quote);
                let text = unquoted(lines);
                let checked = (self.checked)(&text);
                if quote.len() <= most && checked == text {
                    quote.clone()
                } else {
                    shortened(&checked, most, before)
                }
            }
            Words::Line(line) => quoted(&(self.checked)(line), most),
        }
    }

    /// A quotation under its label.
    fn under(&self, label: &str, words: &Words, most: usize) -> String {
        format!("{label}\n\n{}", self.quote(words, most))
    }

    /// The first of these texts under a label, where there is one.
    fn latest(
        &self,
        label: &str,
        own: Option<&Raw>,
        before: &[Words],
        most: usize,
    ) -> Option<String> {
        let own = own.map(|raw| Words::Raw(raw.clone()));
        let words = own.as_ref().or(before.first())?;
        Some(self.under(label, words, most))
    }

    /// A prompt as a quotation, under who gave it and how far the agent is with it.
    fn prompt(&self, asked: &Asked, most: usize) -> String {
        let label = label(asked.giver(self.givers), asked.state);
        self.under(&label, &asked.words, most)
    }

    /// A prompt as one line.
    fn prompt_line(&self, asked: &Asked) -> String {
        let label = label(asked.giver(self.givers), asked.state);
        let words = match &asked.words {
            Words::Raw(raw) => (self.checked)(raw.as_str()),
            Words::Quote(quote) => (self.checked)(&unquoted(quote)),
            Words::Line(line) => (self.checked)(line),
        };
        format!("{label} {}", one_line(&words, LINE))
    }
}

impl Gather {
    /// The pack, as the transcript stands. Each text passes `finder` before it is cut, and `givers` say who
    /// gave the prompts that Hive sent.
    pub fn pack(&self, finder: &dyn Finder, givers: &Givers<'_>) -> Pack {
        let found = RefCell::new(Vec::new());
        let checked = |raw: &str| {
            clean(raw, finder, &mut found.borrow_mut()).unwrap_or_else(|_| HELD.to_owned())
        };
        let with = With {
            checked: &checked,
            givers,
        };
        let mut sections = Sections::default();
        for section in Section::ALL {
            let mut parts = self.own(section, &with);
            let handed = self.before.handed(section);
            parts.extend(handed.map(|words| with.under(HANDED, words, SECTION)));
            let others = self.before.others(section);
            let others = others.iter().map(|words| match words {
                Words::Line(line) => checked(line),
                words => with.quote(words, SECTION / 4),
            });
            let others: Vec<String> = others.collect();
            if !others.is_empty() {
                parts.push(cut(&others.join("\n"), SECTION / 4));
            }
            sections.set(section, &parts.join("\n\n"));
        }
        Pack {
            sections,
            masked: found.into_inner(),
        }
    }

    /// What the session says in a section, together with what goes on from the pack before it. What is newer
    /// stands first, so that a cut takes what is oldest.
    fn own(&self, section: Section, with: &With<'_>) -> Vec<String> {
        let before = &self.before;
        let parts = match section {
            Section::Goal => {
                vec![self.prompts(with).goal]
            }
            Section::Done => vec![
                self.tasks(TASKS_DONE, &[TaskStatus::Done], TASKS_BEHIND, with),
                with.latest(
                    COMPACTED,
                    self.summary.as_ref(),
                    before.quotes(COMPACTED),
                    SUMMARY,
                ),
            ],
            Section::InFlight => {
                let open = [
                    TaskStatus::Todo,
                    TaskStatus::Doing,
                    TaskStatus::Blocked,
                    TaskStatus::InReview,
                ];
                vec![
                    self.tasks(TASKS_OPEN, &open, TASKS, with),
                    self.broken_off(UNANSWERED, self.unanswered(with)),
                    self.broken_off(UNREAD, self.not_read()),
                    self.broken_off(BACKGROUND, self.in_the_background(with)),
                    with.latest(
                        LAST_WORDS,
                        self.words.as_ref(),
                        before.quotes(LAST_WORDS),
                        WORDS,
                    ),
                ]
            }
            Section::Decisions => vec![self.answered(with), self.refused(with)],
            Section::DeadEnds => Vec::new(),
            Section::Files => self.touched(with),
            Section::Verification => {
                let own = self.commands.iter().rev().map(|(command, outcome)| {
                    format!("{}: {}", with.entry(command), ended_as(*outcome))
                });
                let commands = own.chain(before.list(RAN).iter().cloned());
                vec![list(RAN, commands.collect(), COMMANDS)]
            }
            Section::Next => self.prompted(with),
            Section::OpenQuestions => {
                let asking = self.asking.as_ref();
                vec![asking.map(|asking| with.under(ASKED, asking, QUESTION))]
            }
        };
        parts.into_iter().flatten().collect()
    }

    /// The tasks of these statuses. What this session says of a task takes the place of what the pack before
    /// it said.
    fn tasks(
        &self,
        label: &str,
        of: &[TaskStatus],
        most: usize,
        with: &With<'_>,
    ) -> Option<String> {
        let titles: Vec<String> = self
            .tasks
            .iter()
            .map(|task| with.entry(&task.title))
            .collect();
        let mut entries: Vec<String> = self
            .tasks
            .iter()
            .zip(&titles)
            .filter(|(task, _)| of.contains(&task.status))
            .map(|(task, title)| match task.status {
                TaskStatus::Doing => format!("{title}{BEGUN}"),
                _ => title.clone(),
            })
            .collect();
        // They stand in the order of the list, whose oldest go first.
        let gone = entries.len().saturating_sub(most);
        let oldest: Vec<String> = entries.drain(..gone).collect();
        let earlier = self.before.list(label).iter().filter(|entry| {
            let title = entry.strip_suffix(BEGUN).unwrap_or(entry);
            !titles.iter().any(|own| own == title)
        });
        list(
            label,
            entries
                .into_iter()
                .chain(oldest)
                .chain(earlier.cloned())
                .collect(),
            most,
        )
    }

    /// A list of what was broken off. What was broken off before this session stands until its agent finished
    /// a turn, since it was told of it.
    fn broken_off(&self, label: &str, mut entries: Vec<String>) -> Option<String> {
        if !self.spoke {
            entries.extend(self.before.list(label).iter().cloned());
        }
        list(label, entries, CALLS)
    }

    /// The calls that no result answered, the last first: what ran when the session ended. A question to the
    /// person stands among the open questions.
    fn unanswered(&self, with: &With<'_>) -> Vec<String> {
        let calls = self.waiting.values().rev();
        calls
            .filter(|waiting| !matches!(waiting.does, Some(Does::Asks(_))))
            .map(|waiting| with.entry(&waiting.what()))
            .collect()
    }

    /// How many lines did not read, where one did not.
    fn not_read(&self) -> Vec<String> {
        let lines = match self.unread {
            0 => return Vec::new(),
            1 => "1 line".to_owned(),
            lines => format!("{lines} lines"),
        };
        vec![lines]
    }

    /// What the agent began in the background, the last first.
    fn in_the_background(&self, with: &With<'_>) -> Vec<String> {
        self.begun
            .iter()
            .rev()
            .map(|call| with.entry(call))
            .collect()
    }

    /// What the person answered.
    fn answered(&self, with: &With<'_>) -> Option<String> {
        let own = self.answers.iter().rev();
        let own = own.map(|raw| Words::Raw(raw.clone()));
        let before = self.before.quotes(ANSWERED).iter().cloned();
        let answers: Vec<String> = own
            .chain(before)
            .take(ANSWERS)
            .map(|answer| with.quote(&answer, ANSWER))
            .collect();
        (!answers.is_empty()).then(|| format!("{ANSWERED}\n\n{}", answers.join("\n\n")))
    }

    /// The calls that were refused.
    fn refused(&self, with: &With<'_>) -> Option<String> {
        let own = self.refusals.iter().rev().map(|(call, said)| {
            let said = one_line(&(with.checked)(said.as_str()), REFUSAL);
            format!("{}: {said}", with.entry(call))
        });
        let entries = own.chain(self.before.list(REFUSED).iter().cloned());
        list(REFUSED, entries.collect(), REFUSALS)
    }

    /// The files that were changed and those that were only read, the last touched first.
    fn touched(&self, with: &With<'_>) -> Vec<Option<String>> {
        let mut files: Vec<(u64, bool, &str)> = self
            .files
            .iter()
            .map(|(path, (changed, at))| (*at, *changed, path.as_str()))
            .collect();
        files.sort_unstable_by(|one, other| other.cmp(one));
        let own = |of: bool| {
            let files = files.iter().filter(move |(_, changed, _)| *changed == of);
            files.map(|(.., path)| with.entry(path))
        };
        // A file that was changed before and only read since stays one that was changed.
        let mut changed: Vec<String> = own(true).collect();
        for entry in self.before.list(CHANGED) {
            if !changed.contains(entry) {
                changed.push(entry.clone());
            }
        }
        let mut read: Vec<String> = Vec::new();
        for entry in own(false).chain(self.before.list(READ).iter().cloned()) {
            if !changed.contains(&entry) && !read.contains(&entry) {
                read.push(entry);
            }
        }
        vec![list(CHANGED, changed, CHANGES), list(READ, read, READS)]
    }

    /// The prompts. What the agent has not finished with and the last word of the person are quoted before any
    /// other, and what is not quoted stands as one line, the latest first, as far as there is room.
    fn prompts(&self, with: &With<'_>) -> Shown {
        let (goal, later) = (self.prompts.goal.as_ref(), &self.prompts.later);
        let theirs = |asked: &Asked| asked.giver(with.givers) == Giver::Person;
        let theirs = later.iter().rposition(theirs);
        let stays = |at: usize| Some(at) == theirs || later[at].state == State::Open;
        let mut quoted: Vec<usize> = (0..later.len()).rev().collect();
        quoted.sort_by_key(|at| (Some(*at) != theirs, !stays(*at)));
        let staying = quoted.iter().filter(|at| stays(**at)).count();
        let mut lines = quoted.split_off(later.len().min(staying.clamp(PROMPTS, OPEN_PROMPTS)));
        lines.truncate(PROMPT_LINES);
        for order in [&mut quoted, &mut lines] {
            order.sort_unstable_by(|one, other| other.cmp(one));
        }

        let staying = quoted.iter().filter(|at| stays(**at)).map(|at| &later[*at]);
        let together = goal.into_iter().chain(staying);
        let together = together.map(|asked| with.quote(&asked.words, PROMPTED).len());
        let room = fair(together.collect(), PROMPTED);
        let most = |at: usize| if stays(at) { room } else { FINISHED };
        let gone = later.len() - quoted.len() - lines.len();
        Shown {
            goal: goal.map(|goal| with.prompt(goal, room)),
            quoted: (quoted.into_iter())
                .map(|at| with.prompt(&later[at], most(at)))
                .collect(),
            lines: (lines.into_iter())
                .map(|at| with.prompt_line(&later[at]))
                .collect(),
            more: (self.prompts.more).saturating_add(u64::try_from(gone).unwrap_or(u64::MAX)),
        }
    }

    /// The prompts after the first.
    fn prompted(&self, with: &With<'_>) -> Vec<Option<String>> {
        let shown = self.prompts(with);
        let quoted = shown.quoted.into_iter().map(Some);
        quoted
            .chain([listed(EARLIER_PROMPTS, shown.lines, shown.more)])
            .collect()
    }
}

/// The prompts as a pack shows them, each under who gave it and how far the agent is with it.
struct Shown {
    /// The first one, as a quotation.
    goal: Option<String>,
    /// Those after it that are quoted, the latest first.
    quoted: Vec<String>,
    /// Those that stand as one line each, the latest first.
    lines: Vec<String>,
    /// How many more there were.
    more: u64,
}

/// The most that each of these lengths may be, so that they come to `room` together at the most: one that is
/// shorter stays as it is.
fn fair(mut lengths: Vec<usize>, room: usize) -> usize {
    lengths.sort_unstable();
    let (mut left, mut of) = (room, lengths.len());
    for length in lengths {
        let each = left / of;
        if length > each {
            return each;
        }
        left -= length;
        of -= 1;
    }
    room
}

/// A list under its label, up to `most` of it and how many more there are, or nothing where it
/// is empty.
fn list(label: &str, mut entries: Vec<String>, most: usize) -> Option<String> {
    let more = entries.len().saturating_sub(most);
    entries.truncate(most);
    listed(label, entries, u64::try_from(more).unwrap_or(u64::MAX))
}

/// A list under its label, and how many more there are.
fn listed(label: &str, entries: Vec<String>, more: u64) -> Option<String> {
    let mut lines = vec![label.to_owned()];
    lines.extend(entries.into_iter().map(|entry| format!("- {entry}")));
    if more > 0 {
        lines.push(format!("- and {more} more"));
    }
    (lines.len() > 1).then(|| lines.join("\n"))
}

/// A text on one line, cut at `most` bytes.
fn one_line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    cut(&words.join(" "), most)
}

/// A text as a quotation of `most` bytes at the most, and how much of it was cut. Each of its lines
/// stands behind [`QUOTE`], whatever ends a line where it is shown.
pub(super) fn quoted(text: &str, most: usize) -> String {
    shortened(text, most, 0)
}

/// The same of a text of which `before` bytes went already, as the quotation that it is from says.
fn shortened(text: &str, most: usize, before: usize) -> String {
    let ends = [
        '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ];
    let text = text.replace("\r\n", "\n");
    let text = text.trim();
    let room = most.saturating_sub(MARK);
    let mut quotation = String::new();
    let mut taken = 0;
    for line in text.split_inclusive(ends) {
        if taken > 0 {
            quotation.push('\n');
        }
        let words = line.trim_end_matches(ends).trim_end();
        let left = room.saturating_sub(quotation.len() + QUOTE.len());
        let part = beginning(words, left);
        quotation.push_str(if part.is_empty() { "|" } else { QUOTE });
        quotation.push_str(part);
        if part.len() < words.len() || quotation.len() >= room {
            taken += part.len();
            break;
        }
        taken += line.len();
    }
    let cut = before + text.len() - taken;
    if cut > 0 {
        quotation.push_str(&format!("\n[{cut} bytes cut]"));
    }
    quotation
}

/// A quotation without the mark of a cut, and how many bytes that says went. The mark is the one line of a
/// quotation without a sign before it.
fn went_before(quote: &str) -> (&str, usize) {
    let mark = |line: &str| {
        let bytes = line.strip_prefix('[')?.strip_suffix(" bytes cut]")?;
        bytes.parse().ok()
    };
    (quote.rsplit_once('\n'))
        .and_then(|(quote, last)| Some((quote, mark(last)?)))
        .unwrap_or((quote, 0))
}

/// The text of a quotation, without the sign before each line.
fn unquoted(quote: &str) -> String {
    let lines = quote.lines().map(|line| {
        line.strip_prefix(QUOTE)
            .or(line.strip_prefix('|'))
            .unwrap_or(line)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The words for how a command ended.
const fn ended_as(outcome: ToolOutcome) -> &'static str {
    match outcome {
        ToolOutcome::Ok => "it went well",
        ToolOutcome::Failed => "it failed",
        ToolOutcome::Refused => "it was refused and never ran",
        ToolOutcome::Interrupted => "it was cut off",
    }
}
