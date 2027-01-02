//! The projection of tasks: each task of a run with its status and its owner, the counts that a
//! card shows, and the list of the API (`docs/concepts/task-and-checklist.md`).
//!
//! It reads the events that make, move and name a task, `task.created` of each version,
//! `task.updated` and `task.retitled`, and those that tick a line of its checklist, take a tick back
//! or say that the script of a line failed, `task.item_checked`, `task.item_unchecked` and
//! `task.check_failed`, whoever wrote them: a task that Hive keeps,
//! and a task mirrored from a harness's own list, which names the harness's id of it (`harness_id`)
//! and sits in the session whose list holds it. Of each task it keeps these events, and from them
//! its run, its session, its owner, its status, its checklist with the check of each line, and the
//! times of its creation and of its latest change. A tick is no change of the task: it moves
//! neither its status nor that time.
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
//! An event that comes again with another text, as a change that a transcript and then a hook give,
//! takes the place of the earlier one of its id, whatever that one said: the projection knows the
//! task that each event is of, and what stands without it is what the events that are left say. So
//! no such event asks for a rebuild. What it holds grows with the changes of the tasks, of which a
//! task has a few.
//!
//! The counts of a card are those of the test kit (`golden/standing.rs` of `hive-testkit`): of the
//! tasks of a run, or of the tasks that an agent owns, every task but the dropped ones, and done of
//! them those that are done, and nothing where there is none ([`Tasks::progress`],
//! [`Tasks::progress_of`]). The projection keeps the tasks of each run and the tasks of each owner
//! beside its facts, made again from the facts of a task each time they change, so that the counts
//! of one card read the tasks of that card and no other.
//!
//! A line of a checklist holds its earliest tick of the kind that the line names, or, where it has
//! none, its earliest tick of another kind, which the record lists as a contradiction
//! ([`Task::contradictions`]). A tick stands by the id of its line, so it stands whatever changes
//! move the line. A task that is taken back from `done` begins anew: a tick from before that change
//! judged the work as it stood then, so the line is open until it is ticked again, and the earlier
//! tick stays to be read beside the record ([`Kept::earlier`]). It is no part of the projection whether a tick or a change was allowed: that is
//! decided before the event is written (`hive_orch::tasks`). For that decision a task
//! is given with every agent that ever owned it, every line that it ever had with the actor who
//! wrote it, and how often the script of a line failed.
//!
//! A tick that was taken back never counts, and neither does it stay to be read: the event that takes
//! it back names it by its id, so a later tick of the line stands, whatever the order in which the
//! two came. The title of a task is that of its latest `task.retitled`, or of its creation. Every event
//! of a task is held by its id, so that a command can name the one that its sender read last
//! ([`Kept::last`]) and a tick the one that it judged ([`Tasks::written`]).
//!
//! An event of these kinds that this build cannot read, such as one of a version that a later build
//! writes, names no task that this build can read, and is left out.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::{Data, EventId, ReadEvent, task};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::task::{
    Check, Checker, ChecklistItem, ChecklistItemId, ChecklistItemSpec, Evidence, Task, TaskFields,
    TaskId, TaskStatus,
};
use hive_core::time::Timestamp;
use uuid::Uuid;

use crate::contract::{Projection, Reads, Stored};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "task.created",
    "task.updated",
    "task.item_checked",
    "task.check_failed",
    "task.retitled",
    "task.item_unchecked",
];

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
    /// The record of the task, where the projection holds its creation and its run, with the check
    /// of each line of its checklist. A task known by its changes alone has none, and nor has a
    /// task whose fields the record of the core refuses ([`Task::new`]), such as a checklist that
    /// names an item twice: either still counts, and the route of the tasks does not list it.
    pub record: Option<Task>,
}

/// A task with what a decision about it needs beside its state, read from all its events. It is made
/// for one task when it is asked for ([`Tasks::kept`]), and a list of tasks makes none of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kept {
    /// The task as it stands.
    pub state: TaskState,
    /// The time of its latest event of any kind, a tick and a failure among them. What is written
    /// at a later time stands after everything that the task has.
    pub written_at: Timestamp,
    /// Its latest event of any kind, which a client names to say what it read.
    pub last: EventId,
    /// Every agent that owned the task at any time, the one of now among them.
    pub owners: BTreeSet<AgentId>,
    /// Every line that its checklist held at any time, those of now among them, each with the actor
    /// who wrote it, or `None` where Hive did. Where two events give one id other words, which no
    /// change that Hive admits does, the one who wrote the later words.
    pub lines: BTreeMap<ChecklistItemId, Option<Actor>>,
    /// When it was last taken back from `done`, or `None` where it never was. What was judged
    /// before says nothing of the work since.
    pub reopened_at: Option<Timestamp>,
    /// Who gave the title that stands, or `None` where Hive did or no creation is held.
    pub titled_by: Option<Actor>,
    /// The event that ticked each line that holds a check.
    pub ticks: BTreeMap<ChecklistItemId, EventId>,
    /// When a tick of each line was last taken back.
    pub taken: BTreeMap<ChecklistItemId, Timestamp>,
    /// For a task that was taken back from `done`: the lines that were ticked before, each with the
    /// tick that it had then. None of them counts any more.
    pub earlier: BTreeMap<ChecklistItemId, Check>,
    /// The lines whose script failed, each with how often it did and its latest failure.
    pub failed: BTreeMap<ChecklistItemId, Failed>,
}

/// The failures of the script of a line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Failed {
    /// How often it failed.
    pub times: u32,
    /// When it failed last.
    pub at: Timestamp,
    /// The latest failure: how the script ended, how long it took and what it printed.
    pub last: task::CheckFailed,
}

/// An event of a task, by its time and its id, which order the events of a task.
type At = (Timestamp, Uuid);

/// A creation of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Made {
    run: Option<RunId>,
    session: Option<SessionId>,
    actor: Option<Actor>,
    data: task::Created,
}

/// A change of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Moved {
    run: Option<RunId>,
    status: TaskStatus,
    owner: Option<AgentId>,
    actor: Option<Actor>,
    /// The checklist that it names, where it names one.
    checklist: Option<Vec<ChecklistItemSpec>>,
}

/// What the projection holds of one task: each of its events, by its time and its id.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Facts {
    creations: BTreeMap<At, Made>,
    changes: BTreeMap<At, Moved>,
    /// The titles that it was given after its creation, each with who gave it.
    titles: BTreeMap<At, (BodyRef, Option<Actor>)>,
    /// The ticks, each with its line, its event and the check that it fills in.
    ticks: BTreeMap<At, (ChecklistItemId, EventId, Check)>,
    /// The ticks that were taken back, each with its line and its event.
    taken: BTreeMap<At, (ChecklistItemId, EventId)>,
    failures: BTreeMap<At, task::CheckFailed>,
    /// Every event of the task.
    events: BTreeMap<At, EventId>,
}

impl Facts {
    /// The creation that stands: the earliest, with its time.
    fn made(&self) -> Option<(Timestamp, &Made)> {
        let ((at, _), made) = self.creations.first_key_value()?;
        Some((*at, made))
    }

    /// The earliest change, with its time.
    fn first_change(&self) -> Option<(Timestamp, &Moved)> {
        let ((at, _), change) = self.changes.first_key_value()?;
        Some((*at, change))
    }

    /// The latest change, with its time.
    fn last_change(&self) -> Option<(Timestamp, &Moved)> {
        let ((at, _), change) = self.changes.last_key_value()?;
        Some((*at, change))
    }

    /// The checklist of the latest change that names one.
    fn checklist(&self) -> Option<&Vec<ChecklistItemSpec>> {
        (self.changes.values().rev()).find_map(|change| change.checklist.as_ref())
    }

    /// The latest change that took the task back from `done`, by its time and its id.
    fn reopened(&self) -> Option<At> {
        let was_done = std::iter::once(false)
            .chain((self.changes.values()).map(|change| change.status == TaskStatus::Done));
        (self.changes.iter().zip(was_done))
            .filter(|((_, change), was_done)| *was_done && change.status != TaskStatus::Done)
            .last()
            .map(|((at, _), _)| *at)
    }

    /// The latest event of any kind, with its time.
    fn last(&self) -> Option<(Timestamp, EventId)> {
        let ((at, _), event) = self.events.last_key_value()?;
        Some((*at, *event))
    }

    /// The ticks that were not taken back, each with its line, in their order.
    fn standing_ticks(&self) -> impl Iterator<Item = (At, ChecklistItemId, (EventId, &Check))> {
        let ticks = self.ticks.iter();
        ticks
            .filter(|(_, (line, tick, _))| !self.taken.values().any(|of| *of == (*line, *tick)))
            .map(|(at, (line, tick, check))| (*at, *line, (*tick, check)))
    }

    /// The tick of a line: its earliest one of the kind that the line names, or its earliest, of
    /// those that came after the task was last taken back from `done`.
    fn tick(&self, line: &ChecklistItemSpec, reopened: Option<At>) -> Option<(EventId, &Check)> {
        let ticks = || {
            self.standing_ticks()
                .filter(|(at, id, _)| *id == line.id && Some(*at) > reopened)
                .map(|(_, _, tick)| tick)
        };
        ticks()
            .find(|(_, check)| gives(&line.by, &check.evidence))
            .or_else(|| ticks().next())
    }

    /// The event that ticked each line that holds a check.
    fn ticks(&self, reopened: Option<At>) -> BTreeMap<ChecklistItemId, EventId> {
        let made = self.made().map(|(_, made)| &made.data.checklist);
        let lines = self.checklist().or(made).into_iter().flatten();
        lines
            .filter_map(|line| Some((line.id, self.tick(line, reopened)?.0)))
            .collect()
    }

    /// The tick that each line had when the task was last done, where it was taken back since: the
    /// latest one that came before.
    fn earlier(&self, reopened: Option<At>) -> BTreeMap<ChecklistItemId, Check> {
        self.standing_ticks()
            .take_while(|(at, ..)| Some(*at) <= reopened)
            .map(|(_, line, (_, check))| (line, check.clone()))
            .collect()
    }

    /// Whether an agent owned the task by a time.
    fn is_owner_by(&self, agent: AgentId, at: &At) -> bool {
        let mut made = self.creations.range(..=*at);
        let mut given = self.changes.range(..=*at);
        made.any(|(_, made)| made.data.owner == Some(agent))
            || given.any(|(_, change)| change.owner == Some(agent))
    }

    /// The title that stands, with who gave it: the latest, or that of the creation.
    fn title(&self) -> Option<(Option<&BodyRef>, &Option<Actor>)> {
        let given = self.titles.values().next_back();
        let given = given.map(|(title, actor)| (Some(title), actor));
        given.or_else(|| {
            let (_, made) = self.made()?;
            Some((made.data.title.as_ref(), &made.actor))
        })
    }

    /// Every agent that owned the task at any time.
    fn owners(&self) -> BTreeSet<AgentId> {
        let made = self.creations.values().filter_map(|made| made.data.owner);
        let given = self.changes.values().filter_map(|change| change.owner);
        made.chain(given).collect()
    }

    /// Every line that the task had at any time, with who wrote it: the actor of the first event
    /// that gave the line the words that it has.
    fn lines(&self) -> BTreeMap<ChecklistItemId, Option<Actor>> {
        let made = (self.creations.iter())
            .map(|(at, made)| (at, made.data.checklist.as_slice(), &made.actor));
        let changed = self.changes.iter().filter_map(|(at, change)| {
            let checklist = change.checklist.as_deref()?;
            Some((at, checklist, &change.actor))
        });
        let mut named: Vec<_> = made.chain(changed).collect();
        named.sort_by_key(|(at, ..)| *at);
        let mut lines: BTreeMap<ChecklistItemId, (&ChecklistItemSpec, &Option<Actor>)> =
            BTreeMap::new();
        for (_, checklist, actor) in named {
            for line in checklist {
                let wrote = lines.entry(line.id).or_insert((line, actor));
                if wrote.0 != line {
                    *wrote = (line, actor);
                }
            }
        }
        let lines = lines.into_iter();
        lines.map(|(id, (_, actor))| (id, actor.clone())).collect()
    }

    /// The agent that owned the task when an event of it was written.
    fn owner_at(&self, at: &At) -> Option<AgentId> {
        let change = self.changes.range(..=*at).next_back();
        change.map_or_else(
            || self.made().and_then(|(_, made)| made.data.owner),
            |(_, change)| change.owner,
        )
    }

    /// Who ticks a line, as the first event that names the line says it.
    fn checker(&self, line: ChecklistItemId) -> Option<&Checker> {
        let made = self.creations.values().map(|made| &made.data.checklist);
        let changed = self.changes.values();
        let mut lists = made.chain(changed.filter_map(|change| change.checklist.as_ref()));
        let spec = lists.find_map(|list| list.iter().find(|spec| spec.id == line))?;
        Some(&spec.by)
    }

    /// The latest tick on the task that frees two agents ([`Tasks::proved`]).
    fn proved(&self, pair: [AgentId; 2], lead: &impl Fn(AgentId) -> Lead) -> Option<At> {
        if self.ticks.is_empty() {
            return None;
        }
        let lines = self.lines();
        let of_an_owner = |line: &ChecklistItemId, at: &At| match lines.get(line) {
            Some(Some(Actor::Agent { agent })) => self.is_owner_by(*agent, at),
            _ => false,
        };
        let mut ticked = BTreeSet::new();
        let ticks = self.standing_ticks().filter(|(at, line, (_, check))| {
            let fits = self.checker(*line);
            if !fits.is_some_and(|by| gives(by, &check.evidence)) {
                return false;
            }
            let first = ticked.insert(*line);
            let Some(owner) = self.owner_at(at).filter(|owner| pair.contains(owner)) else {
                return false;
            };
            let outside = match (&check.evidence, &check.by) {
                (Evidence::Person {}, _) => return true,
                (Evidence::Verifier { .. }, Some(Actor::Agent { agent })) => {
                    !pair.contains(agent) && !may_stand_below(*agent, owner, lead)
                }
                (Evidence::Script { .. }, _) => true,
                _ => false,
            };
            outside && first && !of_an_owner(line, at)
        });
        // In the order of the ticks, or the first of a line would not be known.
        ticks.map(|(at, ..)| at).max()
    }

    /// The failures of the scripts, by their lines.
    fn failed(&self) -> BTreeMap<ChecklistItemId, Failed> {
        let mut failed: BTreeMap<ChecklistItemId, Failed> = BTreeMap::new();
        for ((at, _), failure) in &self.failures {
            let times = failed.get(&failure.item).map_or(0, |failed| failed.times);
            let latest = Failed {
                times: times.saturating_add(1),
                at: *at,
                last: failure.clone(),
            };
            failed.insert(failure.item, latest);
        }
        failed
    }

    /// Takes back an event of the task.
    fn take_back(&mut self, id: Uuid) {
        self.creations.retain(|(_, held), _| *held != id);
        self.changes.retain(|(_, held), _| *held != id);
        self.titles.retain(|(_, held), _| *held != id);
        self.ticks.retain(|(_, held), _| *held != id);
        self.taken.retain(|(_, held), _| *held != id);
        self.failures.retain(|(_, held), _| *held != id);
        self.events.retain(|(_, held), _| *held != id);
    }

    /// The run of the task: of its creation, or of its earliest change where none came.
    fn run(&self) -> Option<RunId> {
        self.made().map_or_else(
            || self.first_change().and_then(|(_, change)| change.run),
            |(_, made)| made.run,
        )
    }

    /// The status of the task and the agent that owns it: of its latest change, or `todo` and the
    /// owner of its creation where none came.
    fn standing(&self) -> (TaskStatus, Option<AgentId>) {
        match (self.last_change(), self.made()) {
            (Some((_, change)), _) => (change.status, change.owner),
            (None, Some((_, made))) => (TaskStatus::Todo, made.data.owner),
            (None, None) => (TaskStatus::Todo, None),
        }
    }

    /// The task as these facts give it, where they hold an event of it.
    fn state(&self, id: TaskId) -> Option<TaskState> {
        let first = match (self.made(), self.first_change()) {
            (Some((at, _)), _) | (None, Some((at, _))) => at,
            (None, None) => return None,
        };
        let last = self.last_change().map_or(first, |(at, _)| at.max(first));
        let made = self.made().map(|(_, made)| made);
        let reopened = self.reopened();
        let run = self.run();
        let (status, owner) = self.standing();
        let harness_id = made.and_then(|made| made.data.harness_id.clone());
        let session = made
            .filter(|made| made.data.harness_id.is_some())
            .and_then(|made| made.session);
        let record = made.zip(run).and_then(|(made, run)| {
            let checklist = self.checklist().unwrap_or(&made.data.checklist);
            Task::new(TaskFields {
                id,
                run,
                title: self.title().and_then(|(title, _)| title.cloned()),
                description: made.data.description.clone(),
                owner,
                status,
                checklist: checklist
                    .iter()
                    .map(|spec| {
                        let check = self.tick(spec, reopened).map(|(_, check)| check.clone());
                        ChecklistItem::new(spec.clone(), check)
                    })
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

    /// The task as these facts give it with what a decision needs, where they hold an event of it.
    fn kept(&self, id: TaskId) -> Option<Kept> {
        let state = self.state(id)?;
        let reopened = self.reopened();
        let (written_at, last) = self.last()?;
        Some(Kept {
            written_at,
            last,
            owners: self.owners(),
            lines: self.lines(),
            reopened_at: reopened.map(|(at, _)| at),
            titled_by: self.title().and_then(|(_, actor)| actor.clone()),
            ticks: self.ticks(reopened),
            taken: (self.taken.iter())
                .map(|((at, _), (line, _))| (*line, *at))
                .collect(),
            earlier: self.earlier(reopened),
            failed: self.failed(),
            state,
        })
    }
}

/// Who started an agent, as the tree of its run says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lead {
    /// This agent did.
    Agent(AgentId),
    /// No agent did: it is the first of its run, or a step or a template started it.
    Nobody,
    /// The log does not say it.
    Unknown,
}

/// Whether an agent stands below another one in the tree, or may, where the tree does not say who
/// started one on the way up.
fn may_stand_below(agent: AgentId, above: AgentId, lead: &impl Fn(AgentId) -> Lead) -> bool {
    let (mut at, mut seen) = (agent, BTreeSet::new());
    // A tree that goes round in a circle says nothing.
    while seen.insert(at) {
        match lead(at) {
            Lead::Agent(next) if next != above => at = next,
            Lead::Agent(_) | Lead::Unknown => return true,
            Lead::Nobody => return false,
        }
    }
    true
}

/// The projection of tasks, as the module says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tasks {
    tasks: BTreeMap<TaskId, Facts>,
    /// The tasks of each run, by the run that their facts give them ([`Facts::run`]).
    of_run: BTreeMap<RunId, BTreeSet<TaskId>>,
    /// The tasks that each agent owns, by their facts ([`Facts::standing`]).
    of_owner: BTreeMap<AgentId, BTreeSet<TaskId>>,
    /// The task that each event is of.
    of_event: BTreeMap<Uuid, TaskId>,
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

    /// The run and the owner under which a task is filed, as its facts give them.
    fn filed(&self, id: TaskId) -> (Option<RunId>, Option<AgentId>) {
        self.tasks
            .get(&id)
            .map_or((None, None), |facts| (facts.run(), facts.standing().1))
    }

    /// Files a task again under its run and its owner, from where its facts filed it before they
    /// changed.
    fn file(&mut self, id: TaskId, before: (Option<RunId>, Option<AgentId>)) {
        let after = self.filed(id);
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

    /// The latest tick on a task of a run that was, when it was ticked, a task of one of two agents,
    /// and that frees the two to talk on: one of the person, or the first tick of a line that fits it, by
    /// a script or by a verifier, where nobody wrote the line who owned the task by then. The verifier is
    /// none of the two, and it does not stand below the owner of the task, who could have it say what it
    /// likes; where `lead` does not say who started an agent on the way up, it frees nobody. A line
    /// that ticks again after its task was taken back from `done` is no first one, and a tick
    /// that the person took back is none at all. The tick is given by the time and the id of its event. A
    /// tick of before the task was taken back from `done` is one as well, as it was given then, and so is
    /// one of before the task went to somebody else.
    pub fn proved(
        &self,
        run: RunId,
        pair: [AgentId; 2],
        lead: impl Fn(AgentId) -> Lead,
    ) -> Option<(Timestamp, Uuid)> {
        let tasks = self.of_run.get(&run)?.iter();
        tasks
            .filter_map(|id| self.tasks.get(id)?.proved(pair, &lead))
            .max()
    }

    /// The time of an event of a task, by the id of the event, or `None` where the projection holds
    /// none of this id for the task.
    pub fn written(&self, task: TaskId, event: EventId) -> Option<Timestamp> {
        let mut events = self.tasks.get(&task)?.events.iter();
        events.find(|(_, id)| **id == event).map(|((at, _), _)| *at)
    }

    /// One task with what a decision about it needs, where the projection holds an event of it.
    pub fn kept(&self, id: TaskId) -> Option<Kept> {
        self.tasks.get(&id).and_then(|facts| facts.kept(id))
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
        4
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
            Data::TaskItemChecked(checked) => checked.task,
            Data::TaskCheckFailed(failed) => failed.task,
            Data::TaskRetitled(retitled) => retitled.task,
            Data::TaskItemUnchecked(unchecked) => unchecked.task,
            _ => return,
        };
        let before = self.filed(id);
        let facts = self.tasks.entry(id).or_default();
        match &event.data {
            Data::TaskCreated(created) => {
                let made = Made {
                    run: event.run,
                    session: event.session,
                    actor: event.actor.clone(),
                    data: created.clone(),
                };
                facts.creations.insert(at, made);
            }
            Data::TaskUpdated(updated) => {
                let moved = Moved {
                    run: event.run,
                    status: updated.status,
                    owner: updated.owner,
                    actor: event.actor.clone(),
                    checklist: updated.checklist.clone(),
                };
                facts.changes.insert(at, moved);
            }
            // An event that was read holds the rules of its check, so the check is made.
            Data::TaskItemChecked(checked) => {
                if let Ok(check) = checked.check_of(event) {
                    facts.ticks.insert(at, (checked.item, event.id, check));
                }
            }
            Data::TaskRetitled(retitled) => {
                let title = (retitled.title.clone(), event.actor.clone());
                facts.titles.insert(at, title);
            }
            Data::TaskItemUnchecked(unchecked) => {
                let taken = (unchecked.item, unchecked.tick);
                facts.taken.insert(at, taken);
            }
            Data::TaskCheckFailed(failed) => {
                facts.failures.insert(at, failed.clone());
            }
            _ => {}
        }
        facts.events.insert(at, event.id);
        self.of_event.insert(at.1, id);
        self.file(id, before);
    }

    /// Takes the event in place of the earlier one of its id, always (the module doc).
    fn replace(&mut self, stored: &Stored) -> bool {
        let event = stored.event.id();
        if let Some(id) = self.of_event.remove(&event) {
            let before = self.filed(id);
            if let Some(facts) = self.tasks.get_mut(&id) {
                facts.take_back(event);
                if *facts == Facts::default() {
                    self.tasks.remove(&id);
                }
            }
            self.file(id, before);
        }
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        self.tasks.clear();
        self.of_run.clear();
        self.of_owner.clear();
        self.of_event.clear();
    }
}

/// Whether evidence is of the kind that a checker gives, as the record of the core counts a line.
fn gives(by: &Checker, evidence: &Evidence) -> bool {
    matches!(
        (by, evidence),
        (Checker::Agent {}, Evidence::Agent { .. })
            | (Checker::Script { .. }, Evidence::Script { .. })
            | (Checker::Verifier { .. }, Evidence::Verifier { .. })
            | (Checker::Person {}, Evidence::Person {})
    )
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
