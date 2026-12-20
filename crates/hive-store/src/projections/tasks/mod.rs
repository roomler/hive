//! The projection of tasks: each task of a run with its status and its owner, the counts that a
//! card shows, and the list of the API (`docs/concepts/task-and-checklist.md`).
//!
//! It reads the events that make and move a task, `task.created` of each version and
//! `task.updated`, whoever wrote them: a task that Hive keeps, and a task mirrored from a harness's
//! own list, which names the harness's id of it (`harness_id`) and sits in the session whose list
//! holds it. Of each task it keeps its creation and its latest change, and from them its run, its
//! session, its owner, its status and the times of its creation and of its latest change.
//!
//! Its state depends on the set of events and not on the order in which they came, so it takes
//! each event as the earliest or the latest of its task, by its time and then its id. The creation
//! of a task is its earliest `task.created`. Its status and its owner are those of its latest
//! `task.updated`, or, where none came, `todo` and the owner of the creation; its checklist is that
//! of its latest change that names one, or else that of the creation. A change counts whatever its
//! time against the creation, as the test kit reads a log, so a task whose change came before its
//! creation stands in the status of the change. The run of a task is the run of its creation, even
//! where a change in another run came before it, or of its earliest change where the projection
//! holds no creation, as the test kit and the route of the tasks read it, and a task with no run
//! counts for no run.
//!
//! The counts of a card are those of the test kit (`golden/standing.rs` of `hive-testkit`): of the
//! tasks of a run, or of the tasks that an agent owns, every task but the dropped ones, and done of
//! them those that are done, and nothing where there is none ([`Tasks::progress`],
//! [`Tasks::progress_of`]). The projection keeps the tasks of each run and the tasks of each owner
//! beside its facts, made again from the facts of a task each time they change, so that the counts
//! of one card read the tasks of that card and no other.
//!
//! The ticks of the items of a checklist are not read: they are of the tasks that Hive keeps, which
//! a later block adds, so the checklist of a record holds each item with no check. An event of
//! these kinds that this build cannot read, such as one of a version that a later build writes,
//! names no task that this build can read, and is left out.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{Data, ReadEvent, task};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::task::{ChecklistItem, ChecklistItemSpec, Task, TaskFields, TaskId, TaskStatus};
use hive_core::time::Timestamp;
use uuid::Uuid;

use crate::contract::{Projection, Reads, Stored};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &["task.created", "task.updated"];

/// The counts of the tasks of a run or of an agent, as a card shows them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Progress {
    /// The tasks that are done.
    pub done: u32,
    /// Every task but the dropped ones.
    pub of: u32,
}

/// What narrows the list of tasks: each that is set, and all of them together.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Narrowed {
    /// The tasks of this run.
    pub run: Option<RunId>,
    /// The tasks that this agent owns.
    pub agent: Option<AgentId>,
    /// The tasks of the list of this session.
    pub session: Option<SessionId>,
}

/// A task as the projection holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaskState {
    /// The task.
    pub id: TaskId,
    /// The run that it belongs to, where the projection knows it.
    pub run: Option<RunId>,
    /// The session whose list holds it, for a task mirrored from a harness's own list, and `None`
    /// for a task that Hive keeps.
    pub session: Option<SessionId>,
    /// The agent that owns it now, or `None`.
    pub owner: Option<AgentId>,
    /// Where it stands now.
    pub status: TaskStatus,
    /// The harness's id of it in its own list, for a mirrored task.
    pub harness_id: Option<ExternalId>,
    /// The time of its creation, or of its earliest change where none came.
    pub created_at: Timestamp,
    /// The time of its latest change, or of its creation where none came after it.
    pub changed_at: Timestamp,
    /// The record of the task, where the projection holds its creation and its run: its checklist
    /// holds each item with no check. A task known by its changes alone has none, and nor has a
    /// task whose fields the record of the core refuses ([`Task::new`]), such as a checklist that
    /// names an item twice: either still counts, and the route of the tasks does not list it.
    pub record: Option<Task>,
}

/// An event of a task, by its time and its id, which order the events of a task.
type At = (Timestamp, Uuid);

/// The earliest creation of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Made {
    at: At,
    run: Option<RunId>,
    session: Option<SessionId>,
    data: task::Created,
}

/// A change of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Moved {
    at: At,
    run: Option<RunId>,
    status: TaskStatus,
    owner: Option<AgentId>,
}

/// What the projection holds of one task.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Facts {
    made: Option<Made>,
    first_change: Option<Moved>,
    last_change: Option<Moved>,
    checklist: Option<(At, Vec<ChecklistItemSpec>)>,
}

impl Facts {
    /// The run of the task: of its creation, or of its earliest change where none came.
    fn run(&self) -> Option<RunId> {
        self.made.as_ref().map_or_else(
            || self.first_change.as_ref().and_then(|change| change.run),
            |made| made.run,
        )
    }

    /// The status of the task and the agent that owns it: of its latest change, or `todo` and the
    /// owner of its creation where none came.
    fn standing(&self) -> (TaskStatus, Option<AgentId>) {
        match (&self.last_change, &self.made) {
            (Some(change), _) => (change.status, change.owner),
            (None, Some(made)) => (TaskStatus::Todo, made.data.owner),
            (None, None) => (TaskStatus::Todo, None),
        }
    }

    /// The task as these facts give it, where they hold an event of it.
    fn state(&self, id: TaskId) -> Option<TaskState> {
        let first = match (&self.made, &self.first_change) {
            (Some(made), _) => made.at.0,
            (None, Some(change)) => change.at.0,
            (None, None) => return None,
        };
        let last = [
            self.made.as_ref().map(|made| made.at.0),
            self.last_change.as_ref().map(|change| change.at.0),
        ]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(first);
        let run = self.run();
        let (status, owner) = self.standing();
        let harness_id = self
            .made
            .as_ref()
            .and_then(|made| made.data.harness_id.clone());
        let session = self
            .made
            .as_ref()
            .filter(|made| made.data.harness_id.is_some())
            .and_then(|made| made.session);
        let record = self.made.as_ref().zip(run).and_then(|(made, run)| {
            let checklist = self
                .checklist
                .as_ref()
                .map_or(&made.data.checklist, |(_, checklist)| checklist);
            Task::new(TaskFields {
                id,
                run,
                title: made.data.title.clone(),
                description: made.data.description.clone(),
                owner,
                status,
                checklist: checklist
                    .iter()
                    .map(|spec| ChecklistItem::new(spec.clone(), None))
                    .collect(),
                ticket: made.data.ticket.clone(),
                harness_id: harness_id.clone(),
            })
            .ok()
        });
        Some(TaskState {
            id,
            run,
            session,
            owner,
            status,
            harness_id,
            created_at: first,
            changed_at: last,
            record,
        })
    }
}

/// The projection of tasks, as the module says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tasks {
    tasks: BTreeMap<TaskId, Facts>,
    /// The tasks of each run, by the run that their facts give them ([`Facts::run`]).
    of_run: BTreeMap<RunId, BTreeSet<TaskId>>,
    /// The tasks that each agent owns, by their facts ([`Facts::standing`]).
    of_owner: BTreeMap<AgentId, BTreeSet<TaskId>>,
}

impl Tasks {
    /// Every task that the projection holds, each with its state.
    fn states(&self) -> impl Iterator<Item = TaskState> + '_ {
        self.tasks
            .iter()
            .inspect(|_| read())
            .filter_map(|(id, facts)| facts.state(*id))
    }

    /// The statuses of some tasks that the projection holds, by their ids.
    fn statuses<'a>(
        &'a self,
        ids: Option<&'a BTreeSet<TaskId>>,
    ) -> impl Iterator<Item = TaskStatus> + 'a {
        ids.into_iter()
            .flatten()
            .filter_map(|id| self.tasks.get(id))
            .inspect(|_| read())
            .map(|facts| facts.standing().0)
    }

    /// The counts of the tasks of a run, or `None` where it has none.
    pub fn progress(&self, run: RunId) -> Option<Progress> {
        counted(self.statuses(self.of_run.get(&run)))
    }

    /// The counts of the tasks that an agent owns, or `None` where it owns none.
    pub fn progress_of(&self, agent: AgentId) -> Option<Progress> {
        counted(self.statuses(self.of_owner.get(&agent)))
    }

    /// Files a task again under its run and its owner, from where its facts filed it before they
    /// changed.
    fn file(&mut self, id: TaskId, before: (Option<RunId>, Option<AgentId>)) {
        let after = self
            .tasks
            .get(&id)
            .map_or((None, None), |facts| (facts.run(), facts.standing().1));
        if after.0 != before.0 {
            unfile(&mut self.of_run, before.0, id);
            refile(&mut self.of_run, after.0, id);
        }
        if after.1 != before.1 {
            unfile(&mut self.of_owner, before.1, id);
            refile(&mut self.of_owner, after.1, id);
        }
    }

    /// The tasks that the narrowing holds, in the order of the time of their creation, or of their
    /// earliest change where none came, and then of their ids: the order in which a harness
    /// numbered them.
    pub fn tasks(&self, narrowed: &Narrowed) -> Vec<TaskState> {
        let mut tasks: Vec<TaskState> = self
            .states()
            .filter(|task| narrowed.run.is_none_or(|run| task.run == Some(run)))
            .filter(|task| narrowed.agent.is_none_or(|agent| task.owner == Some(agent)))
            .filter(|task| {
                narrowed
                    .session
                    .is_none_or(|session| task.session == Some(session))
            })
            .collect();
        tasks.sort_by_key(|task| (task.created_at, task.id));
        tasks
    }

    /// One task, where the projection holds an event of it.
    pub fn task(&self, id: TaskId) -> Option<TaskState> {
        self.tasks.get(&id).and_then(|facts| facts.state(id))
    }
}

/// The counts of some tasks, or `None` where there are none.
fn counted(statuses: impl Iterator<Item = TaskStatus>) -> Option<Progress> {
    let mut progress: Option<Progress> = None;
    for status in statuses {
        let entry = progress.get_or_insert(Progress { done: 0, of: 0 });
        if status != TaskStatus::Dropped {
            entry.of = entry.of.saturating_add(1);
        }
        if status == TaskStatus::Done {
            entry.done = entry.done.saturating_add(1);
        }
    }
    progress
}

impl Projection for Tasks {
    fn name(&self) -> &'static str {
        "tasks"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let at = (event.at, stored.event.id());
        let id = match &event.data {
            Data::TaskCreated(created) => created.id,
            Data::TaskUpdated(updated) => updated.task,
            _ => return,
        };
        let before = self
            .tasks
            .get(&id)
            .map_or((None, None), |facts| (facts.run(), facts.standing().1));
        match &event.data {
            Data::TaskCreated(created) => {
                let facts = self.tasks.entry(created.id).or_default();
                if facts.made.as_ref().is_none_or(|made| at < made.at) {
                    facts.made = Some(Made {
                        at,
                        run: event.run,
                        session: event.session,
                        data: created.clone(),
                    });
                }
            }
            Data::TaskUpdated(updated) => {
                let facts = self.tasks.entry(updated.task).or_default();
                let moved = Moved {
                    at,
                    run: event.run,
                    status: updated.status,
                    owner: updated.owner,
                };
                if facts
                    .first_change
                    .as_ref()
                    .is_none_or(|first| at < first.at)
                {
                    facts.first_change = Some(moved.clone());
                }
                if facts.last_change.as_ref().is_none_or(|last| at > last.at) {
                    facts.last_change = Some(moved);
                }
                if let Some(checklist) = &updated.checklist
                    && facts.checklist.as_ref().is_none_or(|(last, _)| at > *last)
                {
                    facts.checklist = Some((at, checklist.clone()));
                }
            }
            _ => {}
        }
        self.file(id, before);
    }

    fn reset(&mut self) {
        self.tasks.clear();
        self.of_run.clear();
        self.of_owner.clear();
    }
}

/// Takes a task out of the tasks filed under a key.
fn unfile<K: Ord>(filed: &mut BTreeMap<K, BTreeSet<TaskId>>, key: Option<K>, id: TaskId) {
    let Some(key) = key else {
        return;
    };
    if let Some(ids) = filed.get_mut(&key) {
        ids.remove(&id);
        if ids.is_empty() {
            filed.remove(&key);
        }
    }
}

/// Files a task under a key.
fn refile<K: Ord>(filed: &mut BTreeMap<K, BTreeSet<TaskId>>, key: Option<K>, id: TaskId) {
    if let Some(key) = key {
        filed.entry(key).or_default().insert(id);
    }
}

// The facts of tasks that the counts of a card read, counted for the tests alone, which hold that
// the counts of one run or one agent read the tasks of that card and no other.
#[cfg(test)]
thread_local! {
    static READ: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts the facts of a task read, for the tests.
#[cfg(test)]
fn read() {
    READ.with(|read| read.set(read.get() + 1));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn read() {}

/// The facts of tasks that the counts of this thread read since the last call, for the tests.
#[cfg(test)]
fn tasks_read() -> u64 {
    READ.with(|read| read.replace(0))
}
