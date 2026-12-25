//! What a call of a tool did, read from its name and its input: the file that it read or changed,
//! the command that it ran, the worker that it started, and the task of the harness's own list that it
//! made or moved. And what a text is that stands as a prompt ([`Prompt`]): not each was asked by
//! somebody.
//!
//! The names and the keys are the harness's, so each harness has a table of its own ([`of`]). A
//! harness without one still has a pack: of its transcript stands what was said, and no files, no
//! commands and no tasks.
//!
//! The table says what a pack tells of a call and nothing more. Whether anything of it goes on after the
//! turn the harness says itself at the end of the turn, and no name of a tool stands for that.

use hive_core::name::HarnessName;
use hive_core::task::TaskStatus;
use serde_json::Value;

/// What a call did, once it went well.
#[derive(Clone, PartialEq, Eq)]
pub enum Does {
    /// It read a file.
    Read(String),
    /// It made or changed a file.
    Changed(String),
    /// It ran a command.
    Ran {
        /// The command.
        command: String,
        /// Whether the call says that it only begins it, in the background of the session.
        background: bool,
    },
    /// It started a worker.
    Started {
        /// What it is to do, in a few words.
        title: String,
        /// Whether the call says that it only begins it, in the background of the session.
        background: bool,
    },
    /// It asked the person this.
    Asks(String),
    /// It made a task of this title.
    Made(String),
    /// It moved the task of this id of the harness, or gave it another title.
    Moved {
        /// The id.
        id: String,
        /// The status that the task has now, where the call says one.
        status: Option<TaskStatus>,
        /// The title that the task has now, where the call says one.
        title: Option<String>,
    },
    /// It wrote the whole list of tasks again, each by its title and its status.
    Listed(Vec<(String, TaskStatus)>),
}

/// What a text is that stands as a prompt.
#[derive(Clone, PartialEq, Eq)]
pub enum Prompt {
    /// Somebody asked this.
    Asked(String),
    /// Somebody gave this command. Where its output follows, the harness carried it out by itself and it asked
    /// the agent nothing ([`Prompt::Printed`]).
    Command(String),
    /// The harness wrote down what a command of its own printed.
    Printed,
    /// The turn was stopped before it was over.
    Stopped,
    /// The harness tells the agent of work in the background, and nobody asked anything.
    Notice,
    /// The harness wrote it, or the person ran something in the shell beside the conversation. Nobody asked
    /// anything.
    Nobody,
}

/// The tools of one harness.
#[derive(Clone, Copy, Debug)]
pub struct Tools {
    /// The tools that read a file, each with the key of its input that names it.
    reads: &'static [(&'static str, &'static str)],
    /// The tools that make or change a file, each with the key of its input that names it.
    changes: &'static [(&'static str, &'static str)],
    /// The tools that run a command, each with the key of its input that holds it.
    runs: &'static [(&'static str, &'static str)],
    /// The tools that start a worker, each with the key of its input that says what for.
    starts: &'static [(&'static str, &'static str)],
    /// The tools that ask the person, each with the key of its input that holds the questions and the key
    /// of the words of each.
    asks: &'static [(&'static str, &'static str, &'static str)],
    /// The tools that ask the person whether a plan may be carried out, each with the key of its input that
    /// holds the plan.
    plans: &'static [(&'static str, &'static str)],
    /// The key of an input that says whether the work runs in the background.
    background: &'static str,
    /// The tool that makes a task.
    makes: &'static str,
    /// The tool that moves a task.
    moves: &'static str,
    /// The tool that writes the whole list of tasks.
    lists: &'static str,
    /// How the tags begin in which stands what a command of the harness's own printed.
    printed: &'static [&'static str],
    /// How the tags begin that stand as a prompt and that nobody asked, as what the person ran in the shell
    /// beside the conversation.
    marks: &'static [&'static str],
    /// The tag of a notice of work in the background, and how the line in brackets begins that stands above one
    /// that came while a turn ran.
    notice: &'static str,
    notice_in_a_turn: &'static str,
    /// How the line begins that says that the turn was stopped. It is one line in brackets.
    stopped: &'static str,
    /// The tags in which the harness lays something beside the words of a prompt.
    beside: &'static [&'static str],
    /// The types of the lines on which a prompt or an answer stands. On an attachment stands what was given
    /// beside the words, and a prompt that came while a turn ran.
    spoken: &'static [&'static str],
}

/// The tags in which the harness writes down a command, the one of its name and that of its words.
const COMMAND: &[&str] = &["command-message", NAME, ARGS, "skill-format"];
const NAME: &str = "command-name";
const ARGS: &str = "command-args";

/// The tools of Claude Code. The tools that keep its list changed with its releases: earlier ones
/// write the whole list with each call, and later ones make and move one task with each.
const CLAUDE_CODE: Tools = Tools {
    reads: &[("Read", "file_path")],
    changes: &[
        ("Edit", "file_path"),
        ("Write", "file_path"),
        ("NotebookEdit", "notebook_path"),
    ],
    runs: &[("Bash", "command"), ("PowerShell", "command")],
    starts: &[("Agent", "description"), ("Task", "description")],
    asks: &[("AskUserQuestion", "questions", "question")],
    plans: &[("ExitPlanMode", "plan")],
    background: "run_in_background",
    makes: "TaskCreate",
    moves: "TaskUpdate",
    lists: "TodoWrite",
    printed: &["local-command-std"],
    marks: &["local-command-", "bash-"],
    notice: "task-notification",
    notice_in_a_turn: "[SYSTEM NOTIFICATION",
    stopped: "[Request interrupted",
    beside: &["system-reminder", "ide_selection", "ide_opened_file"],
    spoken: &["assistant", "attachment", "user"],
};

/// The tools of a harness, where Hive knows them.
pub fn of(harness: &HarnessName) -> Option<&'static Tools> {
    (harness.as_str() == "claude-code").then_some(&CLAUDE_CODE)
}

impl Tools {
    /// What a call of a tool with this input does, or `None` where a pack tells nothing of it.
    pub fn does(&self, tool: &str, input: &str) -> Option<Does> {
        let table = |table: &[(&str, &'static str)]| {
            table
                .iter()
                .find(|(name, _)| *name == tool)
                .map(|(_, key)| *key)
        };
        let read = || serde_json::from_str::<Value>(input).ok();
        let text = |input: &Value, key: &str| {
            let text = input.get(key)?.as_str()?.trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        // The harness was recorded to give the word as a text as well.
        let background = |input: &Value| match input.get(self.background) {
            Some(Value::Bool(yes)) => *yes,
            Some(Value::String(word)) => word == "true",
            _ => false,
        };
        if let Some(key) = table(self.reads) {
            return text(&read()?, key).map(Does::Read);
        }
        if let Some(key) = table(self.changes) {
            return text(&read()?, key).map(Does::Changed);
        }
        if let Some(key) = table(self.runs) {
            let input = read()?;
            return Some(Does::Ran {
                command: text(&input, key)?,
                background: background(&input),
            });
        }
        if let Some(key) = table(self.starts) {
            let input = read()?;
            return Some(Does::Started {
                title: text(&input, key)?,
                background: background(&input),
            });
        }
        if let Some((_, list, key)) = self.asks.iter().find(|(name, ..)| *name == tool) {
            let input = read().unwrap_or_default();
            let asked = input.get(list).and_then(Value::as_array);
            let asked: Vec<String> = asked
                .into_iter()
                .flatten()
                .filter_map(|question| text(question, key))
                .collect();
            return Some(Does::Asks(asked.join("\n")));
        }
        if let Some(key) = table(self.plans) {
            let plan = read().and_then(|input| text(&input, key));
            return Some(Does::Asks(plan.unwrap_or_default()));
        }
        if tool == self.makes {
            return text(&read()?, "subject").map(Does::Made);
        }
        if tool == self.moves {
            let input = read()?;
            return Some(Does::Moved {
                id: text(&input, "taskId")?,
                status: text(&input, "status").and_then(|word| status(&word)),
                title: text(&input, "subject"),
            });
        }
        if tool == self.lists {
            let input = read()?;
            let tasks = input.get("todos")?.as_array()?.iter();
            return Some(Does::Listed(
                tasks
                    .filter_map(|task| {
                        Some((text(task, "content")?, status(&text(task, "status")?)?))
                    })
                    .collect(),
            ));
        }
        None
    }

    /// What a text is that stands as a prompt. It is the harness's own only where the whole of it has the form
    /// in which the harness writes such a line: closed tags and nothing beside them, or one line in brackets.
    /// Any other text that begins like one is what somebody typed about it.
    pub fn prompt(&self, text: &str) -> Prompt {
        let line = text.trim();
        if line.is_empty() {
            return Prompt::Nobody;
        }
        if let Some(tags) = tags(line) {
            let all = |begins: &[&str]| {
                (tags.iter()).all(|(tag, _)| begins.iter().any(|begin| tag.starts_with(begin)))
            };
            if all(self.printed) {
                return Prompt::Printed;
            }
            if all(self.marks) {
                return Prompt::Nobody;
            }
            if let Some(command) = Command::of(&tags) {
                return Prompt::Command(command.stands(line));
            }
        }
        if self.is_notice(line) {
            return Prompt::Notice;
        }
        if line.starts_with(self.stopped) && is_bracket(line) {
            return Prompt::Stopped;
        }
        Prompt::Asked(text.to_owned())
    }

    /// Whether a text is a notice of work in the background and nothing else. One that came while a turn ran
    /// stands below words of the harness, the first line of which is in brackets.
    fn is_notice(&self, text: &str) -> bool {
        let notice = if text.starts_with(self.notice_in_a_turn) {
            let head = text.lines().next().unwrap_or_default().trim_end();
            let at = text.find(&format!("\n<{}>", self.notice));
            at.filter(|_| is_bracket(head))
                .and_then(|at| text.get(at..))
        } else {
            Some(text)
        };
        notice
            .and_then(tags)
            .is_some_and(|tags| tags.iter().all(|(tag, _)| *tag == self.notice))
    }

    /// A command as somebody types it, with each blank among its words, from a text that is one as the harness
    /// writes it down.
    pub fn typed(&self, text: &str) -> Option<String> {
        let tags = tags(text)?;
        let command = Command::of(&tags)?;
        Some(match command.words {
            Some(words) => format!("{} {words}", command.name),
            None => command.name.to_owned(),
        })
    }

    /// Whether a prompt or an answer may stand on a line of this shape: its type, and behind it what it is of
    /// that type.
    pub fn is_spoken(&self, shape: &str) -> bool {
        let of = shape.split_once(':').map_or(shape, |(of, _)| of);
        self.spoken.contains(&of)
    }

    /// The words of a part of a prompt, without what the harness laid before them in tags of its own. It
    /// closes each of them, so one that nothing closes is somebody's.
    pub fn words<'a>(&self, part: &'a str) -> &'a str {
        let mut words = part;
        loop {
            let begins = words.trim_start();
            let tag = self.beside.iter().find(|tag| {
                let rest = begins.strip_prefix('<');
                let rest = rest.and_then(|rest| rest.strip_prefix(**tag));
                rest.is_some_and(|rest| rest.starts_with('>'))
            });
            let Some(tag) = tag else {
                return words;
            };
            let Some((_, rest)) = begins.split_once(&format!("</{tag}>")) else {
                return words;
            };
            words = rest;
        }
    }
}

/// The tags of a text, each with what stands in it.
type Tags<'a> = Vec<(&'a str, &'a str)>;

/// The tags that a text consists of, or `None` where one is not closed or anything stands beside them. A tag
/// ends where it is closed first. What the harness lays in one may hold the same tag, opened and closed, so
/// where that leaves words beside the tags, each that is opened in one is closed before it.
fn tags(text: &str) -> Option<Tags<'_>> {
    tags_by(text, false).or_else(|| tags_by(text, true))
}

fn tags_by(text: &str, nested: bool) -> Option<Tags<'_>> {
    let mut held = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let (tag, after) = rest.strip_prefix('<')?.split_once('>')?;
        if tag.is_empty()
            || !tag
                .bytes()
                .all(|of| of.is_ascii_alphanumeric() || of == b'-')
        {
            return None;
        }
        let (opens, closes) = (format!("<{tag}>"), format!("</{tag}>"));
        let (mut from, mut open) = (0, 0_usize);
        let end = loop {
            let end = from + after.get(from..)?.find(&closes)?;
            if nested {
                open += after.get(from..end)?.matches(&opens).count();
            }
            if open == 0 {
                break end;
            }
            open -= 1;
            from = end + closes.len();
        };
        held.push((tag, after.get(..end)?));
        rest = after.get(end + closes.len()..)?.trim_start();
    }
    (!held.is_empty()).then_some(held)
}

/// Whether a text is one line in one pair of brackets, of which it is the end.
fn is_bracket(text: &str) -> bool {
    text.starts_with('[') && !text.contains('\n') && text.find(']') == Some(text.len() - 1)
}

/// A command as the harness writes one down.
struct Command<'a> {
    name: &'a str,
    /// Its words, as they stand in their tag, where it has any.
    words: Option<&'a str>,
    /// Whether the text holds a tag that is not known, so that something else may stand in it.
    more: bool,
}

impl<'a> Command<'a> {
    /// The command that these tags are: one name among them, and no known tag twice.
    fn of(tags: &[(&'a str, &'a str)]) -> Option<Self> {
        let twice = |tag: &&str| tags.iter().filter(|(other, _)| other == tag).count() > 1;
        if COMMAND.iter().any(twice) {
            return None;
        }
        let within = |tag: &str| {
            let (_, within) = tags.iter().find(|(other, _)| *other == tag)?;
            (!within.trim().is_empty()).then_some(*within)
        };
        Some(Self {
            name: within(NAME)?.trim(),
            words: within(ARGS),
            more: tags.iter().any(|(tag, _)| !COMMAND.contains(tag)),
        })
    }

    /// How it stands in a pack: its name and its words, or the whole text where a tag of it is not known.
    fn stands(&self, text: &str) -> String {
        match self.words {
            _ if self.more => text.to_owned(),
            Some(words) => format!("{} {}", self.name, words.trim()),
            None => self.name.to_owned(),
        }
    }
}

/// The status of a task from the word of the harness, where it is one that Hive knows.
fn status(word: &str) -> Option<TaskStatus> {
    match word {
        "pending" => Some(TaskStatus::Todo),
        "in_progress" => Some(TaskStatus::Doing),
        "completed" => Some(TaskStatus::Done),
        "deleted" => Some(TaskStatus::Dropped),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
