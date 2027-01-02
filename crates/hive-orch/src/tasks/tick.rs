//! A line of a checklist ticked: by the owner, by a verifier, by the person, or by the end of its
//! script.

use hive_core::body::BodyRef;
use hive_core::event::task::{CheckFailed, ItemChecked};
use hive_core::spine::AgentRole;
use hive_core::task::{
    Check, CheckFields, Checker, ChecklistItem, ChecklistItemId, Evidence, ExitStatus, TaskStatus,
};
use hive_core::time::{Duration, Timestamp};

use super::{Asker, Held, Refusal, is_checked};

/// A tick that an agent or the person asks for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tick {
    /// The line.
    pub line: ChecklistItemId,
    /// What stands behind it.
    pub evidence: Evidence,
    /// What was judged: the time of the latest event of the task that the one who ticks had read
    /// ([`Held::written_at`] as it was then), and not that of the tick.
    pub judged: Timestamp,
}

/// How the script of a line ran on its node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    /// What was judged: [`Held::written_at`] as it was when the script started.
    pub judged: Timestamp,
    /// The command that ran, as the line named it when it started.
    pub command: BodyRef,
    /// How it ended.
    pub exit: ExitStatus,
    /// How long it took.
    pub took: Duration,
    /// What it printed, as a body, or `None` where nothing was kept.
    pub output: Option<BodyRef>,
}

/// What the end of a script writes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ScriptEnd {
    /// It passed, and the line is ticked.
    Checked(ItemChecked),
    /// It did not pass, and nothing is ticked.
    Failed(CheckFailed),
}

/// The event of a line that an agent or the person ticks, with the time at which it is written, by
/// the clock.
///
/// # Errors
///
/// A line is ticked by the one that it names and by nobody else, once, and for the work as it stands
/// since the task was last taken back from `done` and since a tick of the line was last taken back.
pub fn tick(
    held: &Held,
    asker: &Asker<'_>,
    asked: Tick,
    clock: Timestamp,
) -> Result<(Timestamp, ItemChecked), Refusal> {
    let Tick {
        line,
        evidence,
        judged,
    } = asked;
    held.within(asker)?;
    let item = tickable(held, line)?;
    match (&item.by, asker) {
        (Checker::Person {}, Asker::Agent(_)) => return Err(Refusal::OfPerson),
        (Checker::Script { .. }, _) => return Err(Refusal::OfScript),
        (Checker::Agent {}, _) if !asker.is(held.task.owner) => return Err(Refusal::NotYours),
        (Checker::Verifier { role }, Asker::Person(_)) => {
            return Err(Refusal::OfRole(role.clone()));
        }
        // The name that a harness gave a worker of its own is no role of Hive, so an owner cannot
        // make itself a verifier by starting a worker under the name of one.
        (Checker::Verifier { role }, Asker::Agent(agent)) => {
            if agent.role != Some(AgentRole::Role { role: role.clone() }) {
                return Err(Refusal::OfRole(role.clone()));
            }
            if held.owners.contains(&agent.id) {
                return Err(Refusal::DidTheWork);
            }
        }
        (Checker::Person {}, Asker::Person(_)) | (Checker::Agent {}, _) => {}
    }
    held.judges_this_round(line, judged)?;
    let at = held.next(clock);
    let check = Check::new(CheckFields {
        at,
        by: Some(asker.actor()),
        evidence: evidence.clone(),
    })
    .map_err(Refusal::Rule)?;
    item.by
        .admits(held.task.owner, &check)
        .map_err(Refusal::Rule)?;
    let checked = ItemChecked {
        task: held.task.id,
        item: line,
        evidence,
    };
    Ok((at, checked))
}

/// The event of the end of a line's script, with the time at which it is written, by the clock: a
/// tick where it passed, a failed check where it did not. The node that ran the script observed it,
/// so the event names no actor.
///
/// # Errors
///
/// The task was dropped, the line went or was ticked while the script ran, the line names another
/// script, or the task was taken back from `done` or a tick of the line was taken back since the script
/// started. Then nothing is written.
pub fn script_ended(
    held: &Held,
    line: ChecklistItemId,
    ran: Ran,
    clock: Timestamp,
) -> Result<(Timestamp, ScriptEnd), Refusal> {
    if held.task.harness_id.is_some() {
        return Err(Refusal::Mirror);
    }
    let item = tickable(held, line)?;
    let of_line = Checker::Script {
        command: ran.command,
    };
    if item.by != of_line {
        return Err(Refusal::OtherScript);
    }
    held.judges_this_round(line, ran.judged)?;
    let (task, item) = (held.task.id, line);
    let Ran {
        exit, took, output, ..
    } = ran;
    let end = if exit.passed() {
        ScriptEnd::Checked(ItemChecked {
            task,
            item,
            evidence: Evidence::Script { exit, took, output },
        })
    } else {
        ScriptEnd::Failed(CheckFailed {
            task,
            item,
            exit,
            took,
            output,
        })
    };
    Ok((held.next(clock), end))
}

/// A line that can still be ticked: the task has it, it is open, and the task was not dropped.
fn tickable(held: &Held, line: ChecklistItemId) -> Result<&ChecklistItem, Refusal> {
    let mut lines = held.task.checklist.iter();
    let item = (lines.find(|item| item.id == line)).ok_or(Refusal::NoLine(line))?;
    if held.task.status == TaskStatus::Dropped {
        return Err(Refusal::Dropped);
    }
    if is_checked(item) {
        return Err(Refusal::Checked);
    }
    Ok(item)
}
