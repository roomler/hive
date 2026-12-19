//! The tests of the projection of tasks.

use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::{Data, Event, EventFields, EventId, Source, task};
use hive_core::id::{AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::task::{Checker, ChecklistItemId, ChecklistItemSpec, TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};

use super::*;
use crate::contract::suite::check_order_of_arrival;
use crate::contract::{MemoryStore, Store, StoreId, Writer, rebuild};

/// A time of a test: a number of seconds after its start.
fn time(second: u64) -> Timestamp {
    let start: Timestamp = "2026-12-07T10:00:00.000Z".parse().expect("a time");
    start
        .checked_add(Duration::from_millis(second * 1_000).expect("a duration"))
        .expect("a time")
}

fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

fn run(number: u8) -> RunId {
    RunId::new(time(0), random(1, number))
}

fn agent(number: u8) -> AgentId {
    AgentId::new(time(0), random(2, number))
}

fn session(number: u8) -> SessionId {
    SessionId::new(time(0), random(3, number))
}

fn hive_task(number: u8) -> TaskId {
    TaskId::new(time(0), random(4, number))
}

fn harness_id(text: &str) -> ExternalId {
    ExternalId::from_reported(text).expect("an external id")
}

/// The task of a harness's list of a session, by the harness's id of it.
fn mirrored(of: SessionId, id: &str) -> TaskId {
    TaskId::derived(of, &harness_id(id))
}

fn title(digit: char) -> BodyRef {
    BodyRef::try_from(format!("sha256:{}", digit.to_string().repeat(64))).expect("a body")
}

fn item(number: u8) -> ChecklistItemSpec {
    ChecklistItemSpec {
        id: ChecklistItemId::new(time(0), random(5, number)),
        text: title('c'),
        by: Checker::Person {},
    }
}

/// A new store in memory with an id of its own.
fn store() -> MemoryStore {
    static SEED: AtomicU64 = AtomicU64::new(0);
    let clock = SimulatedClock::new(Timestamp::MIN);
    let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
    MemoryStore::new(StoreId::new(
        draw(&clock, &entropy).expect("a seeded source never fails"),
    ))
}

/// Where an event of a task stands: its run, and the agent and the session of a mirror.
#[derive(Clone, Copy)]
struct In {
    run: RunId,
    agent: Option<AgentId>,
    session: Option<SessionId>,
}

fn of_run(number: u8) -> In {
    In {
        run: run(number),
        agent: None,
        session: None,
    }
}

fn in_session(run_number: u8, agent_number: u8, session_number: u8) -> In {
    In {
        run: run(run_number),
        agent: Some(agent(agent_number)),
        session: Some(session(session_number)),
    }
}

/// The texts of events of tasks, as `hive-core` writes them.
#[derive(Default)]
struct Log {
    made: u8,
    texts: Vec<String>,
}

impl Log {
    fn write(&mut self, second: u64, place: In, data: Data) -> EventId {
        self.made += 1;
        let at = time(second);
        let event = Event::new(EventFields {
            id: EventId::new(at, random(7, self.made)),
            at,
            node: NodeId::new(at, random(6, 1)),
            source: Source::Hook,
            run: Some(place.run),
            agent: place.agent,
            session: place.session,
            turn: None,
            actor: None,
            data,
        })
        .expect("an event of a task keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        event.id
    }

    /// A task that Hive keeps, with a title, owned by an agent or by nobody.
    fn hive_task(&mut self, second: u64, place: In, id: TaskId, owner: Option<AgentId>) {
        let created = task::Created {
            id,
            title: Some(title('a')),
            description: None,
            owner,
            checklist: vec![item(1)],
            ticket: None,
            harness_id: None,
        };
        self.write(second, place, created.into());
    }

    /// A task of the harness's list of the session of the place, made by its agent.
    fn mirror(&mut self, second: u64, place: In, id: &str) -> TaskId {
        let of = place.session.expect("a mirror sits in a session");
        let created = task::Created {
            id: mirrored(of, id),
            title: None,
            description: None,
            owner: place.agent,
            checklist: Vec::new(),
            ticket: None,
            harness_id: Some(harness_id(id)),
        };
        self.write(second, place, created.into());
        mirrored(of, id)
    }

    fn moved(&mut self, second: u64, place: In, task: TaskId, status: TaskStatus) {
        let updated = task::Updated {
            task,
            status,
            owner: place.agent,
            checklist: None,
        };
        self.write(second, place, updated.into());
    }

    /// The projection of the texts, appended to a store in one batch in their order.
    fn tasks(&self) -> Tasks {
        let mut store = store();
        store
            .append(self.texts.clone())
            .expect("the store in memory appends");
        let mut tasks = Tasks::default();
        rebuild(&mut tasks, &store.reader()).expect("the store in memory reads");
        tasks
    }
}

fn progress(done: u32, of: u32) -> Option<Progress> {
    Some(Progress { done, of })
}

#[test]
fn a_run_and_an_agent_count_done_of_all_but_the_dropped_tasks() {
    let mut log = Log::default();
    let coordinator = in_session(1, 1, 1);
    let worker = in_session(1, 2, 1);
    let one = log.mirror(1, coordinator, "1");
    let two = log.mirror(2, coordinator, "2");
    let three = log.mirror(3, coordinator, "3");
    let four = log.mirror(4, worker, "4");
    log.moved(5, coordinator, one, TaskStatus::Done);
    log.moved(6, coordinator, two, TaskStatus::Doing);
    log.moved(7, coordinator, three, TaskStatus::Dropped);
    log.moved(8, worker, four, TaskStatus::Done);
    log.hive_task(9, of_run(2), hive_task(1), None);
    let tasks = log.tasks();
    assert_eq!(tasks.progress(run(1)), progress(2, 3));
    assert_eq!(tasks.progress_of(agent(1)), progress(1, 2));
    assert_eq!(tasks.progress_of(agent(2)), progress(1, 1));
    assert_eq!(tasks.progress(run(2)), progress(0, 1));
    assert_eq!(tasks.progress(run(3)), None, "a run with no task");
    assert_eq!(tasks.progress_of(agent(3)), None, "an agent that owns none");
    log.moved(10, coordinator, two, TaskStatus::Dropped);
    let tasks = log.tasks();
    assert_eq!(tasks.progress_of(agent(1)), progress(1, 1));
    assert_eq!(tasks.progress(run(1)), progress(2, 2));
    // An agent and a run whose every task was dropped have tasks, none of which counts.
    log.moved(11, worker, four, TaskStatus::Dropped);
    log.moved(12, of_run(2), hive_task(1), TaskStatus::Dropped);
    let tasks = log.tasks();
    assert_eq!(tasks.progress_of(agent(2)), progress(0, 0));
    assert_eq!(tasks.progress(run(2)), progress(0, 0));
    assert_eq!(tasks.progress(run(1)), progress(1, 1));
}

#[test]
fn a_task_stands_as_its_latest_change_left_it_whatever_the_order() {
    let mut log = Log::default();
    let place = in_session(1, 1, 1);
    let other = in_session(1, 2, 1);
    // The change of a later time stands over the one that came after it.
    let one = log.mirror(1, place, "1");
    log.moved(9, other, one, TaskStatus::Done);
    log.moved(5, place, one, TaskStatus::Doing);
    // A change that came before its creation counts.
    log.moved(2, place, mirrored(session(1), "2"), TaskStatus::Doing);
    let two = log.mirror(3, place, "2");
    // A task known by its change alone counts for the run of the change, and has no record.
    let three = mirrored(session(1), "3");
    log.moved(4, place, three, TaskStatus::Done);
    let tasks = log.tasks();
    let one = tasks.task(one).expect("the task");
    assert_eq!(
        (one.status, one.owner, one.created_at, one.changed_at),
        (TaskStatus::Done, Some(agent(2)), time(1), time(9)),
        "the latest change, and the agent that made it"
    );
    let two = tasks.task(two).expect("the task");
    assert_eq!(
        (two.status, two.created_at, two.changed_at),
        (TaskStatus::Doing, time(3), time(3))
    );
    let three = tasks.task(three).expect("the task");
    assert_eq!(
        (
            three.run,
            three.status,
            three.session,
            three.record.is_none()
        ),
        (Some(run(1)), TaskStatus::Done, None, true)
    );
    assert_eq!(tasks.progress(run(1)), progress(2, 3));
}

/// A change of a task in one run that comes before its creation in another, by its time and in the
/// order of the log: the task counts in the run of its creation and not in the run of the change,
/// as the test kit and the route of the tasks read it, and stands in the status of the change.
#[test]
fn a_task_counts_in_the_run_of_its_creation_where_a_change_in_another_run_came_first() {
    let earlier = in_session(1, 1, 1);
    let made = in_session(2, 2, 2);
    let task = mirrored(session(2), "1");
    let mut change_first = Log::default();
    change_first.moved(1, earlier, task, TaskStatus::Doing);
    change_first.mirror(2, made, "1");
    let mut creation_first = Log::default();
    creation_first.mirror(2, made, "1");
    creation_first.moved(1, earlier, task, TaskStatus::Doing);
    for log in [change_first, creation_first] {
        let tasks = log.tasks();
        let state = tasks.task(task).expect("the task");
        assert_eq!(
            (
                state.run,
                state.session,
                state.status,
                state.owner,
                state.created_at,
                state.changed_at,
                state.record.is_some()
            ),
            (
                Some(run(2)),
                Some(session(2)),
                TaskStatus::Doing,
                Some(agent(1)),
                time(2),
                time(2),
                true
            )
        );
        assert_eq!(tasks.progress(run(2)), progress(0, 1));
        assert_eq!(
            tasks.progress(run(1)),
            None,
            "the run of the change does not count it"
        );
        assert_eq!(tasks.progress_of(agent(1)), progress(0, 1));
        assert_eq!(
            tasks
                .tasks(&Narrowed {
                    run: Some(run(1)),
                    ..Narrowed::default()
                })
                .len(),
            0
        );
    }
}

#[test]
fn the_earliest_creation_of_a_task_stands() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(5, of_run(1), task, Some(agent(1)));
    log.hive_task(2, of_run(2), task, Some(agent(2)));
    log.hive_task(7, of_run(3), task, Some(agent(3)));
    let state = log.tasks().task(task).expect("the task");
    assert_eq!(
        (state.run, state.owner, state.created_at, state.changed_at),
        (Some(run(2)), Some(agent(2)), time(2), time(2))
    );
}

#[test]
fn a_record_holds_what_its_events_say() {
    let mut log = Log::default();
    let place = in_session(1, 1, 1);
    let mirror = log.mirror(1, place, "7");
    log.moved(2, place, mirror, TaskStatus::Doing);
    log.hive_task(3, in_session(1, 3, 2), hive_task(1), None);
    let changed = task::Updated {
        task: hive_task(1),
        status: TaskStatus::InReview,
        owner: Some(agent(3)),
        checklist: Some(vec![item(1), item(2)]),
    };
    log.write(4, of_run(1), changed.into());
    let tasks = log.tasks();
    let state = tasks.task(mirror).expect("the mirror");
    assert_eq!(
        (state.session, state.harness_id.clone()),
        (Some(session(1)), Some(harness_id("7")))
    );
    let record = state.record.expect("the record of a mirror");
    assert_eq!(
        (
            record.title.clone(),
            record.harness_id.clone(),
            record.status,
            record.owner
        ),
        (
            None,
            Some(harness_id("7")),
            TaskStatus::Doing,
            Some(agent(1))
        )
    );
    assert!(record.checklist.is_empty());
    let state = tasks.task(hive_task(1)).expect("the task of Hive");
    assert_eq!(state.session, None, "a task that Hive keeps is of no list");
    let record = state.record.expect("the record of a task of Hive");
    assert_eq!(
        (record.title.clone(), record.status, record.owner),
        (Some(title('a')), TaskStatus::InReview, Some(agent(3)))
    );
    assert_eq!(
        record
            .checklist
            .iter()
            .map(|item| (item.id, item.check.is_none()))
            .collect::<Vec<_>>(),
        [(item(1).id, true), (item(2).id, true)],
        "the checklist of the latest change that names one, with no check"
    );
}

#[test]
fn the_list_is_narrowed_and_in_the_order_of_creation() {
    let mut log = Log::default();
    let first = in_session(1, 1, 1);
    let second = in_session(2, 2, 2);
    let two = log.mirror(2, first, "2");
    let one = log.mirror(1, first, "1");
    let three = log.mirror(3, second, "1");
    log.hive_task(4, of_run(1), hive_task(1), Some(agent(2)));
    let tasks = log.tasks();
    let ids = |narrowed: Narrowed| -> Vec<TaskId> {
        tasks
            .tasks(&narrowed)
            .into_iter()
            .map(|task| task.id)
            .collect()
    };
    assert_eq!(ids(Narrowed::default()), [one, two, three, hive_task(1)]);
    assert_ne!(
        one, three,
        "two lists that both hold a task 1 hold two tasks"
    );
    assert_eq!(
        ids(Narrowed {
            run: Some(run(1)),
            ..Narrowed::default()
        }),
        [one, two, hive_task(1)]
    );
    assert_eq!(
        ids(Narrowed {
            agent: Some(agent(2)),
            ..Narrowed::default()
        }),
        [three, hive_task(1)]
    );
    assert_eq!(
        ids(Narrowed {
            session: Some(session(1)),
            ..Narrowed::default()
        }),
        [one, two]
    );
    assert_eq!(
        ids(Narrowed {
            run: Some(run(1)),
            agent: Some(agent(2)),
            session: Some(session(1)),
        }),
        Vec::<TaskId>::new()
    );
}

#[test]
fn the_tasks_are_the_same_whatever_the_order_of_arrival() {
    let mut log = Log::default();
    let place = in_session(1, 1, 1);
    let worker = in_session(1, 2, 1);
    let one = log.mirror(1, place, "1");
    let two = log.mirror(2, place, "2");
    log.moved(3, place, one, TaskStatus::Doing);
    log.moved(4, worker, one, TaskStatus::Done);
    log.moved(4, place, two, TaskStatus::Dropped);
    log.moved(1, place, mirrored(session(1), "3"), TaskStatus::Doing);
    log.hive_task(5, of_run(2), hive_task(1), None);
    log.hive_task(6, of_run(2), hive_task(1), Some(agent(3)));
    // A creation in a version that this build does not read, which the projection leaves.
    log.mirror(7, place, "4");
    let later = log.texts.pop().expect("a text");
    log.texts
        .push(later.replacen("\"version\":2", "\"version\":9", 1));
    let whole = log.tasks();
    assert_eq!(whole.progress(run(1)), progress(1, 2));
    assert_eq!(whole.task(mirrored(session(1), "4")), None);
    check_order_of_arrival(store, Tasks::default, Tasks::clone, &log.texts);
}

/// The cards of a list: the counts of each run and of each agent read the tasks of that card and
/// no other, so the counts of a list of runs or of agents read each task once. The facts read are
/// counted, so the bound holds on every machine: counts that read every task for each card, as
/// they once did, read the square of the tasks.
#[test]
fn the_counts_of_a_card_read_the_tasks_of_that_card_alone() {
    const CARDS: u8 = 120;
    let mut log = Log::default();
    for number in 1..=CARDS {
        log.hive_task(
            u64::from(number),
            of_run(number),
            hive_task(number),
            Some(agent(number)),
        );
    }
    // A task that another agent takes and finishes counts under that agent alone.
    log.moved(200, in_session(1, 2, 1), hive_task(1), TaskStatus::Done);
    let tasks = log.tasks();
    tasks_read();
    for number in 1..=CARDS {
        let (of_run, of_agent) = match number {
            1 => (progress(1, 1), None),
            2 => (progress(0, 1), progress(1, 2)),
            _ => (progress(0, 1), progress(0, 1)),
        };
        assert_eq!(tasks.progress(run(number)), of_run, "the run {number}");
        assert_eq!(
            tasks.progress_of(agent(number)),
            of_agent,
            "the agent {number}"
        );
    }
    assert_eq!(
        tasks_read(),
        2 * u64::from(CARDS),
        "each card reads its own tasks: Tasks::progress and Tasks::progress_of in crates/hive-store/src/projections/tasks/mod.rs"
    );
}
