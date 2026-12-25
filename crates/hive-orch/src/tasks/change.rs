//! A task made, and a task changed: its status, its owner and its checklist.

use std::collections::BTreeSet;

use hive_core::body::BodyRef;
use hive_core::event::task::{Created, Updated};
use hive_core::id::{AgentId, ExternalId, RunId};
use hive_core::spine::Agent;
use hive_core::task::{
    ChecklistItem, ChecklistItemId, ChecklistItemSpec, Task, TaskError, TaskFields, TaskId,
    TaskStatus,
};
use hive_core::time::Timestamp;

use super::{Asker, Held, Refusal};

/// The most lines of a checklist. Each line of the person is an item of the inbox in the end.
pub const LINES_MOST: usize = 50;

/// A task to make.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct New<'a> {
    /// What to do, in a few words, as a body.
    pub title: BodyRef,
    /// What to do, at length, as a body, or `None`.
    pub description: Option<BodyRef>,
    /// The agent that works on it, or `None` while nobody does.
    pub owner: Option<&'a Agent>,
    /// The definition of done, line by line, in order.
    pub checklist: Vec<ChecklistItemSpec>,
    /// The ticket that the task mirrors, or `None`.
    pub ticket: Option<ExternalId>,
}

/// A change of a task: what it leaves out stays as it is.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Change<'a> {
    /// Where the task stands from now on, or `None` where that stays.
    pub status: Option<TaskStatus>,
    /// Who owns it from now on.
    pub owner: Give<'a>,
    /// The whole checklist from now on, in its order, or `None` where it stays.
    pub checklist: Option<Vec<Line>>,
}

/// Who owns a task after a change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Give<'a> {
    /// The one who owns it now, or nobody where nobody does.
    #[default]
    Stays,
    /// Nobody.
    Nobody,
    /// This agent.
    To(&'a Agent),
}

/// A line of a changed checklist: one that the checklist has, by its id, or a new one. A line that
/// the change does not name is taken out. There is no way to say other words, or another checker,
/// for a line that stays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    /// A line that stays, with its tick where it has one.
    Stays(ChecklistItemId),
    /// A new line, under an id that no line of the task had.
    New(ChecklistItemSpec),
}

/// The event of a task made in `run` under a new id.
///
/// # Errors
///
/// A worker makes tasks for itself alone. The owner works on the run and has not ended.
pub fn create(asker: &Asker<'_>, run: RunId, id: TaskId, new: New<'_>) -> Result<Created, Refusal> {
    asker.within(run)?;
    let owner = new.owner.map(|agent| fit(agent, run)).transpose()?;
    if !asker.leads() && !asker.is(owner) {
        return Err(Refusal::ForOthers);
    }
    if new.checklist.len() > LINES_MOST {
        return Err(Refusal::TooManyLines);
    }
    let mut ids = BTreeSet::new();
    if !new.checklist.iter().all(|line| ids.insert(line.id)) {
        return Err(Refusal::Rule(TaskError::DuplicateItem));
    }
    Ok(Created {
        id,
        title: Some(new.title),
        description: new.description,
        owner,
        checklist: new.checklist,
        ticket: new.ticket,
        harness_id: None,
    })
}

/// The event of a change of a task and the time at which it is written, or `None` where the change
/// leaves the task as it is. The time is that of the clock, or the next one after the latest change
/// where the clock is not later: the latest change of the log is the one that was judged last.
///
/// The change is judged as a whole, by what the task is after it: a head that adds a line to a task
/// that is done moves it out of `done` in the same change.
///
/// # Errors
///
/// The first [`Refusal`] of these, in this order: what the asker may not do at all, a checklist
/// that is none of the task's, and a status that the task cannot have with its owner and its lines.
pub fn change(
    held: &Held,
    asker: &Asker<'_>,
    change: &Change<'_>,
    clock: Timestamp,
) -> Result<Option<(Timestamp, Updated)>, Refusal> {
    held.within(asker)?;
    let task = &held.task;
    if !asker.leads() && !asker.is(task.owner) {
        return Err(Refusal::NotYours);
    }
    let owner = match change.owner {
        Give::Stays => task.owner,
        Give::Nobody => None,
        Give::To(agent) => Some(fit(agent, task.run)?),
    };
    if !asker.leads() && owner != task.owner {
        return Err(Refusal::ForOthers);
    }
    let status = change.status.unwrap_or(task.status);
    let moves = status != task.status;
    let drops = moves && [status, task.status].contains(&TaskStatus::Dropped);
    if !asker.leads() && (drops || (moves && task.status == TaskStatus::Done)) {
        return Err(Refusal::Closes);
    }
    let checklist = match &change.checklist {
        Some(lines) => relined(held, asker, lines)?,
        None => task.checklist.clone(),
    };
    let after = Held {
        task: Task::new(TaskFields {
            owner,
            status,
            checklist,
            ..task.clone().into_fields()
        })
        .map_err(Refusal::Rule)?,
        ..held.clone()
    };
    stands(&after, asker, drops)?;
    if after.task == *task {
        return Ok(None);
    }
    let checklist = (after.task.checklist != task.checklist).then(|| {
        after
            .task
            .checklist
            .iter()
            .map(ChecklistItem::spec)
            .collect()
    });
    let updated = Updated {
        task: task.id,
        status,
        owner,
        checklist,
    };
    Ok(Some((held.next(clock), updated)))
}

/// Whether the task may stand as the change leaves it, which drops it or takes up a dropped one
/// where `drops` says so.
fn stands(after: &Held, asker: &Asker<'_>, drops: bool) -> Result<(), Refusal> {
    let task = &after.task;
    let of_person = after.open_of_person();
    if drops && !asker.is_person() {
        let open = after.open().filter(|line| after.is_the_persons(line));
        let open: Vec<_> = open.map(|line| line.id).collect();
        if !open.is_empty() {
            return Err(Refusal::DropsOverPerson(open));
        }
    }
    match task.admits_status(task.status, task.owner) {
        Ok(()) => Ok(()),
        Err(TaskError::OpenItems) if !of_person.is_empty() => {
            Err(Refusal::WaitsForPerson(of_person))
        }
        Err(TaskError::OpenItems) => Err(Refusal::Open(after.open().map(|line| line.id).collect())),
        Err(TaskError::NoOwner) => Err(Refusal::NoOwner),
        Err(rule) => Err(Refusal::Rule(rule)),
    }
}

/// The checklist that a change names, each line that stays with its tick.
fn relined(held: &Held, asker: &Asker<'_>, lines: &[Line]) -> Result<Vec<ChecklistItem>, Refusal> {
    if lines.len() > LINES_MOST {
        return Err(Refusal::TooManyLines);
    }
    let before = &held.task.checklist;
    let mut after = Vec::with_capacity(lines.len());
    let mut stay = BTreeSet::new();
    for line in lines {
        after.push(match line {
            Line::Stays(id) => {
                stay.insert(*id);
                let line = before.iter().find(|line| line.id == *id);
                line.cloned().ok_or(Refusal::NoLine(*id))?
            }
            Line::New(spec) if held.lines.contains_key(&spec.id) => {
                return Err(Refusal::UsedLine(spec.id));
            }
            Line::New(spec) => ChecklistItem::new(spec.clone(), None),
        });
    }
    for gone in before.iter().filter(|line| !stay.contains(&line.id)) {
        if held.is_the_persons(gone) && !asker.is_person() {
            return Err(Refusal::TakesOutOfPerson(gone.id));
        }
        if !asker.leads() {
            return Err(Refusal::TakesOut(gone.id));
        }
    }
    Ok(after)
}

/// The agent as the owner of a task of `run`: it works on that run and goes on.
fn fit(agent: &Agent, run: RunId) -> Result<AgentId, Refusal> {
    if agent.run != run {
        return Err(Refusal::OwnerOfOtherRun);
    }
    if agent.end.is_some() {
        return Err(Refusal::OwnerEnded);
    }
    Ok(agent.id)
}
