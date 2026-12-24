//! The rules of a task that Hive keeps: who may make it, change it and tick a line of its
//! checklist, and what it waits for (`docs/concepts/task-and-checklist.md`).
//!
//! This module decides and the daemon acts. It reads a task as the log leaves it ([`Held`]) and who
//! asks ([`Asker`]), and gives the data of the event to write or the reason why none is written
//! ([`Refusal`]). It reads no clock, does no input or output and calls no model. The daemon judges
//! a command against the writer's own copy of the task, in the job that writes it, so that two
//! commands on one task are judged in the order in which they were written. The projection
//! orders the events of a task by their time, so each decision gives the time at which its event is
//! written, which is later than that of every event that the task has, whatever the clock says: the
//! order of the task is the order in which the commands were taken. It makes the asker from the credential of the request and from the process that sent it,
//! never from what the request says of itself: an agent runs as the person's user and can read the
//! person's token, so a command that a process of a session sent is never the person's. It passes
//! every text through the sanitizer before the store keeps it.
//!
//! What holds after any row of commands, whoever sent them:
//!
//! - A task is done only when every line of its checklist is checked, each by the one that the line
//!   names ([`Task::admits_status`]).
//! - A line of the person is ticked by a person alone. While it is open, no agent closes the task,
//!   as done or as dropped, and no agent takes the line out of the checklist, open or ticked. A line
//!   that a person wrote for somebody else to tick is kept from the agents in the same way.
//! - A line is never rewritten under its id. A changed line is a new line with an id of its own
//!   ([`Line`]), so that no tick stands for words that nobody checked.
//! - A line of a verifier is ticked by an agent whose role Hive gave it, and never by one that
//!   owned the task at any time. That the owner started the verifier does not matter here.
//! - A tick stands while the task is worked on for the first time, also where it goes from review
//!   back to work. Once a task that was done is taken up again, each of its lines is open and is
//!   ticked anew, whoever ticked it before ([`Kept::earlier`]). Each tick names what it judged, so
//!   a review or a script that began before that way back ticks nothing after it.
//!
//! A task mirrored from a harness's own list is the harness's: Hive shows it and changes nothing of
//! it, so every command on it is refused.
//!
//! Who may do what:
//!
//! | | the person | the head of the run | the owner | another agent |
//! |---|---|---|---|---|
//! | make a task | yes | yes | for itself alone | for itself alone |
//! | give it to an agent, or to nobody | yes | yes | no | no |
//! | move it, while it is not closed | yes | yes | yes | no |
//! | take it up again once it is done | yes | yes | no | no |
//! | drop it, or take up a dropped one | yes | yes, while no line of the person is open | no | no |
//! | add a line | yes | yes | yes | no |
//! | take a line out | yes | yes, but one of the person | no | no |
//! | give it another title | yes | yes, but over one of the person | no | no |
//! | take a tick back | yes, while the task is not closed | no | no | no |
//! | tick a line | its own | as any agent | the lines of the owner | as a verifier |
//!
//! The head of a run is an agent that no other agent started and no template did: its coordinator,
//! or the agent of a step of its workflow.

mod change;
mod correct;
mod refusal;
mod tick;
mod waits;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::event::EventId;
use hive_core::id::{AgentId, PersonId, RunId};
use hive_core::spine::Agent;
use hive_core::task::{Checker, ChecklistItem, ChecklistItemId, Evidence, Task};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::tasks::Kept;

pub use change::{Change, Give, LINES_MOST, Line, New, change, create};
pub use correct::{retitle, untick};
pub use refusal::Refusal;
pub use tick::{Ran, ScriptEnd, Tick, script_ended, tick};
pub use waits::{Waits, waits};

/// A task as the log leaves it, with what the record alone does not say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Held {
    /// The task, with the check of each line that was ticked.
    pub task: Task,
    /// Every agent that owned the task at any time, the one of now among them.
    pub owners: BTreeSet<AgentId>,
    /// Every line that the checklist held at any time, those of now among them, each with who wrote
    /// it, or `None` where Hive did. The command of a line is judged as a call of the agent that
    /// wrote it, before a node runs it.
    pub lines: BTreeMap<ChecklistItemId, Option<Actor>>,
    /// Who gave the title that stands, or `None` where Hive did.
    pub titled_by: Option<Actor>,
    /// The event that ticked each line that holds a check.
    pub ticks: BTreeMap<ChecklistItemId, EventId>,
    /// When a tick of each line was last taken back, of the lines that are gone as well.
    pub taken: BTreeMap<ChecklistItemId, Timestamp>,
    /// The time of its latest event of any kind.
    pub written_at: Timestamp,
    /// When it was last taken back from `done`, or `None` where it never was.
    pub reopened_at: Option<Timestamp>,
}

impl Held {
    /// The task as the projection of tasks holds it, or `None` where it holds no record of it: no
    /// creation, no run, or fields that the core refuses. No command changes such a task.
    pub fn of(kept: &Kept) -> Option<Self> {
        Some(Self {
            task: kept.state.record.clone()?,
            owners: kept.owners.clone(),
            lines: kept.lines.clone(),
            titled_by: kept.titled_by.clone(),
            ticks: kept.ticks.clone(),
            taken: kept.taken.clone(),
            written_at: kept.written_at,
            reopened_at: kept.reopened_at,
        })
    }

    /// The lines that are open: with no tick, or with a tick of another kind than the line names.
    pub fn open(&self) -> impl Iterator<Item = &ChecklistItem> {
        self.task.checklist.iter().filter(|line| !is_checked(line))
    }

    /// The open lines that only the person may tick.
    fn open_of_person(&self) -> Vec<ChecklistItemId> {
        self.open()
            .filter(|line| of_person(line))
            .map(|line| line.id)
            .collect()
    }

    /// Whether a line is the person's own: theirs to tick, or written by a person for somebody else
    /// to tick.
    fn is_the_persons(&self, line: &ChecklistItem) -> bool {
        let author = self.lines.get(&line.id);
        of_person(line) || matches!(author, Some(Some(Actor::Person { .. })))
    }

    /// The time at which the next event of the task is written: that of the clock, or the next one
    /// after the latest event of the task where the clock is not later.
    fn next(&self, clock: Timestamp) -> Timestamp {
        later(clock, self.written_at)
    }

    /// What was judged of a line is the work as it stands since the task was last taken back from `done`, and
    /// since a tick of the line was last taken back: the person who took it back did not accept the work of
    /// before, whoever judged it.
    fn judges_this_round(&self, line: ChecklistItemId, judged: Timestamp) -> Result<(), Refusal> {
        let since = self.reopened_at.max(self.taken.get(&line).copied());
        if since.is_some_and(|since| judged < since) {
            return Err(Refusal::JudgedBefore);
        }
        Ok(())
    }

    /// The task is one that Hive keeps, in the run of the one who asks.
    fn within(&self, asker: &Asker<'_>) -> Result<(), Refusal> {
        if self.task.harness_id.is_some() {
            return Err(Refusal::Mirror);
        }
        asker.within(self.task.run)
    }
}

/// Who asks for a change, as the daemon knows them by their credential.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asker<'a> {
    /// The person.
    Person(PersonId),
    /// An agent, as the tree of its run holds it.
    Agent(&'a Agent),
}

impl Asker<'_> {
    /// The actor of the event that is written for them.
    pub fn actor(&self) -> Actor {
        match self {
            Self::Person(person) => Actor::Person { person: *person },
            Self::Agent(agent) => Actor::Agent { agent: agent.id },
        }
    }

    /// An agent acts in its own run alone, and until it ends. The person acts in every run.
    fn within(&self, run: RunId) -> Result<(), Refusal> {
        match self {
            Self::Agent(agent) if agent.run != run => Err(Refusal::OtherRun),
            Self::Agent(agent) if agent.end.is_some() => Err(Refusal::Ended),
            _ => Ok(()),
        }
    }

    /// Whether they give tasks to others: the person, and the head of a run.
    fn leads(&self) -> bool {
        match self {
            Self::Person(_) => true,
            Self::Agent(agent) => agent.parent.is_none() && agent.template.is_none(),
        }
    }

    /// Whether they are the agent that owns a task.
    fn is(&self, owner: Option<AgentId>) -> bool {
        matches!(self, Self::Agent(agent) if owner == Some(agent.id))
    }

    /// Whether they are the person.
    fn is_person(&self) -> bool {
        matches!(self, Self::Person(_))
    }
}

/// The time of the clock, or the next one after `latest` where the clock is not later.
pub(crate) fn later(clock: Timestamp, latest: Timestamp) -> Timestamp {
    if clock > latest {
        return clock;
    }
    let one = Duration::from_millis(1).ok();
    // No time is later than the last that a timestamp holds.
    one.and_then(|one| latest.checked_add(one))
        .unwrap_or(latest)
}

/// Whether only the person may tick a line.
fn of_person(line: &ChecklistItem) -> bool {
    line.by == Checker::Person {}
}

/// Whether a line is checked: it holds a tick of the kind that it names, as [`Task::progress`]
/// counts it.
fn is_checked(line: &ChecklistItem) -> bool {
    line.check.as_ref().is_some_and(|check| {
        matches!(
            (&line.by, &check.evidence),
            (Checker::Agent {}, Evidence::Agent { .. })
                | (Checker::Script { .. }, Evidence::Script { .. })
                | (Checker::Verifier { .. }, Evidence::Verifier { .. })
                | (Checker::Person {}, Evidence::Person {})
        )
    })
}
