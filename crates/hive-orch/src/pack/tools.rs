//! What a call of a tool did, read from its name and its input: the file that it read or changed,
//! the command that it ran, and the task of the harness's own list that it made or moved.
//!
//! The names and the keys are the harness's, so each harness has a table of its own ([`of`]). A
//! harness without one still has a pack: of its transcript stands what was said, and no files, no
//! commands and no tasks. A tool that the table does not name did nothing that a pack tells of, and
//! nothing is guessed.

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
    Ran(String),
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

/// The tools of one harness.
#[derive(Clone, Copy, Debug)]
pub struct Tools {
    /// The tools that read a file, each with the key of its input that names it.
    reads: &'static [(&'static str, &'static str)],
    /// The tools that make or change a file, each with the key of its input that names it.
    changes: &'static [(&'static str, &'static str)],
    /// The tools that run a command, each with the key of its input that holds it.
    runs: &'static [(&'static str, &'static str)],
    /// The tool that makes a task.
    makes: &'static str,
    /// The tool that moves a task.
    moves: &'static str,
    /// The tool that writes the whole list of tasks.
    lists: &'static str,
    /// How a text begins that stands as a prompt and that nobody asked, such as a command of the
    /// harness's own that a person typed.
    marks: &'static [&'static str],
}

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
    makes: "TaskCreate",
    moves: "TaskUpdate",
    lists: "TodoWrite",
    marks: &["<command-", "<local-command-", "[Request interrupted"],
};

/// The tools of a harness, where Hive knows them.
pub fn of(harness: &HarnessName) -> Option<&'static Tools> {
    (harness.as_str() == "claude-code").then_some(&CLAUDE_CODE)
}

impl Tools {
    /// What a call of a tool with this input does, where a pack tells of it.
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
        if let Some(key) = table(self.reads) {
            return text(&read()?, key).map(Does::Read);
        }
        if let Some(key) = table(self.changes) {
            return text(&read()?, key).map(Does::Changed);
        }
        if let Some(key) = table(self.runs) {
            return text(&read()?, key).map(Does::Ran);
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

    /// Whether a text that stands as a prompt is one of the harness's own, which nobody asked.
    pub fn nobody_asked(&self, text: &str) -> bool {
        let text = text.trim_start();
        self.marks.iter().any(|mark| text.starts_with(mark))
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
