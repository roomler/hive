//! Why a command on a task is not written, each in a sentence that an agent can act on.

use core::fmt;

use hive_core::name::RoleName;
use hive_core::task::{ChecklistItemId, TaskError};

use super::LINES_MOST;

/// Why a command on a task is not written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The task is one of a harness's own list.
    Mirror,
    /// The agent works on another run than the task.
    OtherRun,
    /// The agent has ended.
    Ended,
    /// The new owner works on another run than the task.
    OwnerOfOtherRun,
    /// The new owner has ended.
    OwnerEnded,
    /// A worker makes a task for another than itself, or gives one away.
    ForOthers,
    /// An agent that neither owns the task nor heads the run changes it.
    NotYours,
    /// A worker drops a task, or takes up one that is done or dropped.
    Closes,
    /// A worker takes a line out of the checklist.
    TakesOut(ChecklistItemId),
    /// An agent takes out a line that only the person may tick, or that a person wrote.
    TakesOutOfPerson(ChecklistItemId),
    /// The checklist has no line of this id.
    NoLine(ChecklistItemId),
    /// A new line has the id of a line that the task has or had.
    UsedLine(ChecklistItemId),
    /// An agent drops a task, or takes up a dropped one, while these lines of the person are open.
    DropsOverPerson(Vec<ChecklistItemId>),
    /// A checklist has more lines than Hive takes.
    TooManyLines,
    /// The task would be done while these lines wait for the person.
    WaitsForPerson(Vec<ChecklistItemId>),
    /// The task would be done with these lines open, none of them the person's.
    Open(Vec<ChecklistItemId>),
    /// A task in work has an owner.
    NoOwner,
    /// The line is checked already.
    Checked,
    /// The task was dropped, so nothing of it is ticked.
    Dropped,
    /// Only the person ticks this line.
    OfPerson,
    /// The run of its script ticks this line, and nobody else.
    OfScript,
    /// Only an agent of this role ticks this line.
    OfRole(RoleName),
    /// The agent owned the task, so it verifies none of its lines.
    DidTheWork,
    /// What was judged is the task as it stood before it was last taken back from `done`, or before a tick of
    /// the line was taken back.
    JudgedBefore,
    /// The script that ran is not the one that the line names.
    OtherScript,
    /// Only the head of the run and the person give a task another title.
    TitleOfLead,
    /// The person gave the title.
    TitleOfPerson,
    /// Only the person takes a tick back.
    UntickOfPerson,
    /// The task is done or dropped.
    Closed,
    /// The line holds no tick to take back.
    NotChecked,
    /// A rule of the task or of the check, as the core names it.
    Rule(TaskError),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mirror => f.write_str(
                "This task is on the harness's own list, which the harness keeps: change it there.",
            ),
            Self::OtherRun => f.write_str("The task belongs to another run than yours."),
            Self::Ended => f.write_str("You have ended, so you change no task."),
            Self::OwnerOfOtherRun => f.write_str("The new owner works on another run."),
            Self::OwnerEnded => f.write_str("The new owner has ended: name an agent that goes on."),
            Self::ForOthers => f.write_str(
                "A worker makes tasks for itself alone: ask your coordinator to give one to another agent.",
            ),
            Self::NotYours => f.write_str(
                "The task is not yours: its owner, the coordinator or the person changes it.",
            ),
            Self::Closes => f.write_str(
                "A worker does not drop a task or take up a closed one: ask your coordinator.",
            ),
            Self::TakesOut(line) => write!(
                f,
                "A worker takes no line out of a checklist, and {line} is gone: ask your coordinator.",
            ),
            Self::TakesOutOfPerson(line) => {
                write!(f, "Only the person takes out the line {line}, which is theirs.")
            }
            Self::NoLine(line) => write!(f, "The checklist has no line {line}."),
            Self::UsedLine(line) => write!(
                f,
                "The task has or had a line {line}: a changed line is a new one, with a new id."
            ),
            Self::DropsOverPerson(lines) => write!(
                f,
                "Only the person drops the task or takes it up again while these lines of theirs are open: {}.",
                named(lines)
            ),
            Self::TooManyLines => write!(f, "A checklist has {LINES_MOST} lines at the most."),
            Self::WaitsForPerson(lines) => write!(
                f,
                "Only the person can tick {}: until then the task stays in review.",
                named(lines)
            ),
            Self::Open(lines) => write!(
                f,
                "The task is done when every line is checked, and {} open.",
                match lines.as_slice() {
                    [line] => format!("{line} is"),
                    _ => format!("{} are", named(lines)),
                }
            ),
            Self::NoOwner => f.write_str("A task that is doing has an owner: name one."),
            Self::Checked => f.write_str("The line is checked already."),
            Self::Dropped => f.write_str("The task was dropped, so no line of it is ticked."),
            Self::OfPerson => f.write_str("Only the person ticks this line."),
            Self::OfScript => {
                f.write_str("The run of its script ticks this line, and nobody ticks it by hand.")
            }
            Self::OfRole(role) => write!(
                f,
                "Only an agent of the role {} ticks this line.",
                role.as_str()
            ),
            Self::DidTheWork => {
                f.write_str("An agent that owned the task verifies none of its lines.")
            }
            Self::JudgedBefore => f.write_str(
                "The task was done and is worked on again since you read it, or the person took a tick of this line back: read it anew and judge the work as it stands now.",
            ),
            Self::OtherScript => f.write_str("The line names another script than the one that ran."),
            Self::TitleOfLead => {
                f.write_str("A worker gives a task no other title: ask your coordinator.")
            }
            Self::TitleOfPerson => {
                f.write_str("The person gave the task its title, so only they change it.")
            }
            Self::UntickOfPerson => f.write_str("Only the person takes a tick back."),
            Self::Closed => f.write_str("The task is closed: take it up again first."),
            Self::NotChecked => f.write_str("The line is not checked."),
            Self::Rule(rule) => write!(f, "Not written: {rule}."),
        }
    }
}

impl std::error::Error for Refusal {}

/// The ids of some lines, as a sentence names them.
fn named(lines: &[ChecklistItemId]) -> String {
    let lines: Vec<String> = lines.iter().map(ToString::to_string).collect();
    lines.join(", ")
}
