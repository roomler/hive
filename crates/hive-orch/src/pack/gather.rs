//! Gathering a pack: the lines of a transcript, one after another, into the nine sections of a
//! handoff.
//!
//! [`Gather::line`] takes each line of the transcript in its order, and [`Gather::pack`] gives the
//! pack at any time. Nothing is asked of a model, and nothing is guessed: each thing that a
//! pack says stands in the transcript.
//!
//! | Section | What stands there |
//! |---|---|
//! | Goal | the first prompt |
//! | Done | the tasks that are done, and the summary that the harness made at its last compaction |
//! | In flight | the open tasks, the calls that nothing answered, and the last words of the agent |
//! | Files | the files that the session changed, and those that it read |
//! | Verification | the last commands, each with how it ended |
//! | Next | the last prompts |
//!
//! What was decided, what did not work and what is open no transcript says in a form that code can
//! read. A session that began with a handoff or a pack has them from there: the goal, the
//! decisions, the dead ends and the open questions of that document go on into the next, and so do
//! its files and what it calls done. So the goal of an agent is the same after any number of packs,
//! and no document stands within another.
//!
//! **A pack has a bound.** Each part is cut at a length of its own, so the next generation starts
//! small whatever the session was: the parts come to less than [`MOST`] bytes together. Where
//! something was cut or left out, the pack says so.
//!
//! **Each text passes the sanitizer whole, before it is cut.** A value cut in two is found by
//! nobody. The document that comes of the sections passes it again
//! ([`Carried`](crate::handoff::carried::Carried)). A text that the sanitizer holds back does not
//! stand in the pack, and the pack says that something was held back.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use hive_adapter::{By, Line, Raw, Said, What};
use hive_core::event::tool::ToolOutcome;
use hive_core::handle::SecretRef;
use hive_core::task::TaskStatus;
use hive_rules::sanitizer::Finder;

use super::tools::{Does, Tools};
use crate::handoff::carried::clean;
use crate::handoff::format::{Section, Sections, is_document};

/// The most bytes that the sections of a pack come to.
pub const MOST: usize = 56_000;

/// The most bytes of the goal.
const GOAL: usize = 4_000;
/// The most bytes of the summary of a compaction.
const SUMMARY: usize = 6_000;
/// The most bytes of the last words of the agent.
const WORDS: usize = 4_000;
/// The most bytes of one of the last prompts.
const PROMPT: usize = 1_500;
/// The most bytes of each section that goes on from the document before.
const BEFORE: usize = 2_500;
/// The most bytes of one line: a path, a command or the title of a task.
const LINE: usize = 240;
/// How many of the last prompts stand.
const PROMPTS: usize = 3;
/// How many of the last commands stand.
const COMMANDS: usize = 8;
/// How many files stand in each of the two lists, and how many tasks.
const ENTRIES: usize = 20;
/// How many calls that nothing answered stand.
const CALLS: usize = 5;

/// The most bytes that the words take which say how much was cut.
const MARK: usize = 34;

/// What stands in the place of a text that the sanitizer held back.
const HELD: &str = "[held back: this text could not be checked for secrets]";

/// The label of the files that the document before named and this session did not touch.
const EARLIER: &str = "Named by the generation before:";

/// A pack: its sections, and the secrets whose values were masked in them, each once, for whoever
/// records what was caught.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pack {
    /// The sections.
    pub sections: Sections,
    /// The secrets.
    pub masked: Vec<SecretRef>,
}

/// What a transcript has said so far.
#[derive(Clone, Default)]
pub struct Gather {
    tools: Option<&'static Tools>,
    /// The document that the session began with, where it began with one.
    before: Sections,
    goal: Option<Raw>,
    prompts: VecDeque<Raw>,
    words: Option<Raw>,
    summary: Option<Raw>,
    /// The files, each with whether the session changed it and the place of its last call.
    files: BTreeMap<String, (bool, u64)>,
    commands: VecDeque<(String, ToolOutcome)>,
    tasks: Vec<Task>,
    /// The calls that no result answered yet, in their order.
    waiting: Vec<Waiting>,
    /// The ids of the calls taken: a transcript can hold one call twice.
    taken: BTreeSet<String>,
    /// How many calls ended, which places each file.
    ended: u64,
}

#[derive(Clone)]
struct Task {
    id: String,
    title: String,
    status: TaskStatus,
}

#[derive(Clone)]
struct Waiting {
    call: Option<String>,
    tool: Raw,
    does: Option<Does>,
}

/// How much was gathered, and nothing of what it says.
impl core::fmt::Debug for Gather {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Gather")
            .field("files", &self.files.len())
            .field("tasks", &self.tasks.len())
            .field("waiting", &self.waiting.len())
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

impl Gather {
    /// A pack of a transcript of a harness with these tools.
    pub fn new(tools: Option<&'static Tools>) -> Self {
        Self {
            tools,
            ..Self::default()
        }
    }

    /// Takes the next line of the transcript.
    pub fn line(&mut self, line: Line) {
        if let Line::Items(items) = line {
            for said in items {
                self.said(said);
            }
        }
    }

    fn said(&mut self, said: Said) {
        match said.what {
            What::Words(words) => match said.by {
                By::Agent => self.words = Some(words),
                By::Person | By::Caller | By::Unstated => self.prompt(words),
                By::Tool | By::Harness => {}
            },
            What::Call { call, tool, input } => {
                if let Some(call) = &call
                    && !self.taken.insert(call.clone())
                {
                    return;
                }
                let does = self
                    .tools
                    .and_then(|tools| tools.does(tool.as_str(), input.json()));
                self.waiting.push(Waiting { call, tool, does });
            }
            What::Result {
                call: Some(call),
                outcome,
                text,
            } => {
                let waits = |waiting: &Waiting| waiting.call.as_ref() == Some(&call);
                if let Some(at) = self.waiting.iter().position(waits) {
                    let waiting = self.waiting.remove(at);
                    self.ended(waiting.does, outcome, &text);
                }
            }
            What::Compaction {
                text: Some(text), ..
            } => self.summary = Some(text),
            _ => {}
        }
    }

    /// A prompt. The first one is the goal, and one that is a handoff or a pack is the document that
    /// the session goes on from.
    fn prompt(&mut self, words: Raw) {
        let text = words.as_str();
        if text.trim().is_empty() || self.tools.is_some_and(|tools| tools.nobody_asked(text)) {
            return;
        }
        if self.goal.is_none() && self.prompts.is_empty() && is_document(text) {
            self.before = Sections::read(text);
            return;
        }
        if self.goal.is_none() && self.before.get(Section::Goal).is_none() {
            self.goal = Some(words);
            return;
        }
        if self.prompts.len() == PROMPTS {
            self.prompts.pop_front();
        }
        self.prompts.push_back(words);
    }

    /// What a call did, once its result came. A command counts however it ended, and everything else
    /// only where it went well.
    fn ended(&mut self, does: Option<Does>, outcome: ToolOutcome, result: &Raw) {
        self.ended += 1;
        let well = outcome == ToolOutcome::Ok;
        match does {
            Some(Does::Ran(command)) => {
                if self.commands.len() == COMMANDS {
                    self.commands.pop_front();
                }
                self.commands.push_back((command, outcome));
            }
            Some(Does::Read(path)) if well => {
                self.files.entry(path).or_insert((false, 0)).1 = self.ended;
            }
            Some(Does::Changed(path)) if well => {
                self.files.insert(path, (true, self.ended));
            }
            Some(Does::Made(title)) if well => {
                let id = named_id(result.as_str()).unwrap_or_else(|| {
                    // The list numbers its tasks from 1 in the order in which they are made.
                    (self.tasks.len() + 1).to_string()
                });
                self.tasks.push(Task {
                    id,
                    title,
                    status: TaskStatus::Todo,
                });
            }
            Some(Does::Moved { id, status, title }) if well => {
                if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
                    task.status = status.unwrap_or(task.status);
                    if let Some(title) = title {
                        task.title = title;
                    }
                }
            }
            Some(Does::Listed(tasks)) if well => {
                self.tasks = tasks
                    .into_iter()
                    .enumerate()
                    .map(|(at, (title, status))| Task {
                        id: (at + 1).to_string(),
                        title,
                        status,
                    })
                    .collect();
            }
            _ => {}
        }
    }

    /// The paths of the files that the session changed and read, the last touched first. They come
    /// as the harness wrote them, and pass no sanitizer here.
    fn touched(&self, changed: bool) -> Vec<&str> {
        let mut files: Vec<(u64, &str)> = self
            .files
            .iter()
            .filter(|(_, (did, _))| *did == changed)
            .map(|(path, (_, at))| (*at, path.as_str()))
            .collect();
        files.sort_unstable_by(|one, other| other.cmp(one));
        files.into_iter().map(|(_, path)| path).collect()
    }

    /// The pack, as the transcript stands. Each text passes `finder` before it is cut.
    pub fn pack(&self, finder: &dyn Finder) -> Pack {
        let found = RefCell::new(Vec::new());
        let checked = |raw: &str| {
            clean(raw, finder, &mut found.borrow_mut()).unwrap_or_else(|_| HELD.to_owned())
        };
        let sections = self.sections(&checked);
        Pack {
            sections,
            masked: found.into_inner(),
        }
    }

    fn sections(&self, checked: &dyn Fn(&str) -> String) -> Sections {
        let text = |raw: &str, most: usize| cut(&checked(raw), most);
        let entry = |raw: &str| format!("- {}", one_line(&checked(raw)));
        let before = |section: Section| {
            self.before
                .get(section)
                .map(|held| text(held, BEFORE))
                .into_iter()
        };
        let tasks = |of: &[TaskStatus]| {
            let found: Vec<String> = self
                .tasks
                .iter()
                .filter(|task| of.contains(&task.status))
                .map(|task| match task.status {
                    TaskStatus::Doing => format!("{} (begun)", entry(&task.title)),
                    _ => entry(&task.title),
                })
                .collect();
            found
        };

        let mut sections = Sections::default();
        let mut set = |section, parts: Vec<String>| sections.set(section, &parts.join("\n\n"));

        let goal = self.before.get(Section::Goal);
        let goal = goal.or(self.goal.as_ref().map(Raw::as_str));
        set(
            Section::Goal,
            goal.map(|goal| text(goal, GOAL)).into_iter().collect(),
        );

        // What is newer stands first, so that a cut takes what is oldest.
        let mut done: Vec<String> = list("Tasks that are done:", tasks(&[TaskStatus::Done]))
            .into_iter()
            .collect();
        done.extend(self.summary.as_ref().map(|summary| {
            format!(
                "What the harness kept when it last compacted the session:\n\n{}",
                text(summary.as_str(), SUMMARY)
            )
        }));
        done.extend(before(Section::Done));
        set(Section::Done, done);

        let open = [
            TaskStatus::Todo,
            TaskStatus::Doing,
            TaskStatus::Blocked,
            TaskStatus::InReview,
        ];
        let mut flight: Vec<String> = list("Open tasks:", tasks(&open)).into_iter().collect();
        flight.extend(self.unanswered(&entry));
        flight.extend(self.words.as_ref().map(|words| {
            format!(
                "The last words of the agent:\n\n{}",
                text(words.as_str(), WORDS)
            )
        }));
        set(Section::InFlight, flight);

        for section in [
            Section::Decisions,
            Section::DeadEnds,
            Section::OpenQuestions,
        ] {
            set(section, before(section).collect());
        }

        set(Section::Files, self.files(checked, &entry));

        let commands = self
            .commands
            .iter()
            .map(|(command, outcome)| format!("{}: {}", entry(command), ended_as(*outcome)));
        set(
            Section::Verification,
            list("The last commands, and how each ended:", commands.collect())
                .into_iter()
                .collect(),
        );

        let mut next: Vec<String> = self
            .prompts
            .iter()
            .map(|prompt| text(prompt.as_str(), PROMPT))
            .collect();
        if next.is_empty() {
            // Nobody asked for anything since the document before.
            next.extend(before(Section::Next));
        } else {
            next.insert(0, "What was asked last, the latest at the end:".to_owned());
        }
        set(Section::Next, next);
        sections
    }

    /// The calls that no result answered: what ran when the session ended.
    fn unanswered(&self, entry: &dyn Fn(&str) -> String) -> Option<String> {
        let calls = self
            .waiting
            .iter()
            .rev()
            .take(CALLS)
            .map(|waiting| {
                let what = match &waiting.does {
                    Some(Does::Read(what) | Does::Changed(what) | Does::Ran(what)) => {
                        format!(" {what}")
                    }
                    _ => String::new(),
                };
                entry(&format!("{}{what}", waiting.tool.as_str()))
            })
            .collect();
        list("Calls that had no result when the session stopped:", calls)
    }

    /// The files, those of this session and those that only the document before names.
    fn files(
        &self,
        checked: &dyn Fn(&str) -> String,
        entry: &dyn Fn(&str) -> String,
    ) -> Vec<String> {
        let lists = [("Changed:", true), ("Read:", false)];
        let mut parts: Vec<String> = lists
            .into_iter()
            .filter_map(|(label, changed)| {
                list(
                    label,
                    self.touched(changed).into_iter().map(entry).collect(),
                )
            })
            .collect();
        if let Some(earlier) = self.before.get(Section::Files) {
            let earlier: Vec<&str> = earlier
                .lines()
                .filter(|line| {
                    let line = line.trim();
                    let ours = [EARLIER, "Changed:", "Read:"].contains(&line)
                        || line.starts_with("- and ")
                        || self.files.keys().any(|path| line.contains(path.as_str()));
                    !line.is_empty() && !ours
                })
                .collect();
            if !earlier.is_empty() {
                let earlier = cut(&checked(&earlier.join("\n")), BEFORE);
                parts.push(format!("{EARLIER}\n{earlier}"));
            }
        }
        parts
    }
}

/// A list under its label, up to [`ENTRIES`] of it and how many more there are, or nothing where it
/// is empty.
fn list(label: &str, entries: Vec<String>) -> Option<String> {
    let more = entries.len().saturating_sub(ENTRIES);
    let mut lines = vec![label.to_owned()];
    lines.extend(entries.into_iter().take(ENTRIES));
    if more > 0 {
        lines.push(format!("- and {more} more"));
    }
    (lines.len() > 1).then(|| lines.join("\n"))
}

/// A text on one line, cut at [`LINE`] bytes.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    cut(&words.join(" "), LINE)
}

/// A text of `most` bytes at the most: the beginning of one that is longer, up to the end of a word
/// where one ends near, and how much was cut. So a text that was cut once is not cut again.
fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let room = most.saturating_sub(MARK);
    let end = text.floor_char_boundary(room);
    let near = text.floor_char_boundary(room - room / 8);
    let end = text[near..end]
        .rfind(char::is_whitespace)
        .map_or(end, |at| near + at);
    format!(
        "{} [{} bytes cut]",
        text[..end].trim_end(),
        text.len() - end
    )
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

/// The id of a task in the answer of the tool that made it, such as `Task #3 created`.
fn named_id(answer: &str) -> Option<String> {
    let (_, rest) = answer.split_once('#')?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

#[cfg(test)]
mod tests;
