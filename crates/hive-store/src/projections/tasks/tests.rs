//! The tests of the projection of tasks.

use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::{Data, Event, EventFields, EventId, Source, task};
use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, RANDOM_BYTES, RunId, SessionId};
use hive_core::task::{
    Checker, ChecklistItemId, ChecklistItemSpec, Evidence, ExitStatus, TaskContradiction, TaskId,
    TaskStatus,
};
use hive_core::time::{Duration, Timestamp};

use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::contract::suite::check_order_of_arrival;
use crate::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use crate::log::follow::Followers;
use crate::log::follow::counted::Counted;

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
        self.write_by(second, place, None, data)
    }

    fn write_by(&mut self, second: u64, place: In, actor: Option<Actor>, data: Data) -> EventId {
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
            actor,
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

    /// A line of a task ticked, by an actor or by the end of a script.
    fn ticked(
        &mut self,
        second: u64,
        (task, line): (TaskId, u8),
        actor: Option<Actor>,
        evidence: Evidence,
    ) -> EventId {
        let checked = task::ItemChecked {
            task,
            item: item(line).id,
            evidence,
        };
        self.write_by(second, of_run(1), actor, checked.into())
    }

    /// The script of a line of a task failed with this exit code.
    fn failed(&mut self, second: u64, (task, line): (TaskId, u8), code: u32) -> EventId {
        let failed = task::CheckFailed {
            task,
            item: item(line).id,
            exit: ExitStatus::Code { code },
            took: Duration::from_millis(900).expect("a duration"),
            output: Some(title('e')),
        };
        self.write(second, of_run(1), failed.into())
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

fn by_agent(number: u8) -> Option<Actor> {
    Some(Actor::Agent {
        agent: agent(number),
    })
}

fn by_person() -> Option<Actor> {
    Some(Actor::Person {
        person: PersonId::new(time(0), random(8, 1)),
    })
}

fn passed() -> Evidence {
    Evidence::Script {
        exit: ExitStatus::Code { code: 0 },
        took: Duration::from_millis(1_200).expect("a duration"),
        output: Some(title('d')),
    }
}

fn reviewed() -> Evidence {
    Evidence::Verifier { review: title('f') }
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

/// The sketch of the page of a task, from its events: one line ticked by a script with how it
/// ended, how long it took and what it printed, one by a verifier, one open for the person, and the
/// task in review. The person's tick then fills the last one.
#[test]
fn the_sketch_of_the_page_stands_in_the_record() {
    let line = |number, by| ChecklistItemSpec { by, ..item(number) };
    let checklist = vec![
        line(
            1,
            Checker::Script {
                command: title('b'),
            },
        ),
        line(
            2,
            Checker::Verifier {
                role: "reviewer".parse().expect("a role"),
            },
        ),
        line(3, Checker::Person {}),
    ];
    let mut log = Log::default();
    let task = hive_task(1);
    let made = task::Created {
        id: task,
        title: Some(title('a')),
        description: None,
        owner: Some(agent(2)),
        checklist: checklist.clone(),
        ticket: None,
        harness_id: None,
    };
    log.write_by(1, of_run(1), by_agent(1), made.into());
    log.failed(2, (task, 1), 101);
    log.failed(3, (task, 1), 1);
    log.ticked(4, (task, 1), None, passed());
    log.ticked(5, (task, 2), by_agent(3), reviewed());
    log.moved(6, in_session(1, 2, 1), task, TaskStatus::InReview);
    let tasks = log.tasks();
    let state = tasks.task(task).expect("the task");
    let record = state.record.expect("its record");
    assert_eq!(
        (record.status, record.progress()),
        (TaskStatus::InReview, (2, 3))
    );
    assert_eq!(record.contradictions(), []);
    let checks: Vec<_> = (record.checklist.iter())
        .map(|line| line.check.clone().map(|check| check.into_fields()))
        .map(|check| check.map(|check| (check.at, check.by, check.evidence)))
        .collect();
    assert_eq!(
        checks,
        [
            Some((time(4), None, passed())),
            Some((time(5), by_agent(3), reviewed())),
            None
        ]
    );
    let kept = tasks.kept(task).expect("the task");
    let failed = &kept.failed[&item(1).id];
    assert_eq!(
        (kept.failed.len(), failed.times, failed.at, failed.last.exit),
        (1, 2, time(3), ExitStatus::Code { code: 1 }),
        "the script failed twice, and the latest failure stands"
    );
    assert_eq!(state.changed_at, time(6), "a tick is no change of the task");

    log.ticked(7, (task, 3), by_person(), Evidence::Person {});
    let state = log.tasks().task(task).expect("the task");
    assert_eq!(state.record.expect("its record").progress(), (3, 3));
    assert_eq!(state.changed_at, time(6));
}

/// The first tick of the kind that a line names stands, before one of another kind that came
/// earlier and one of its own kind that came later. A tick of another kind alone is held, so that
/// the record lists it, and counts for nothing.
#[test]
fn the_first_tick_that_fits_its_line_stands() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(1, of_run(1), task, None);
    log.ticked(2, (task, 1), None, passed());
    let record = |log: &Log| {
        let state = log.tasks().task(task).expect("the task");
        state.record.expect("its record")
    };
    let wrong = record(&log);
    assert_eq!(wrong.progress(), (0, 1));
    assert_eq!(
        wrong.contradictions(),
        [TaskContradiction::WrongEvidence { item: item(1).id }]
    );
    log.ticked(9, (task, 1), by_person(), Evidence::Person {});
    log.ticked(5, (task, 1), by_person(), Evidence::Person {});
    let right = record(&log);
    assert_eq!((right.progress(), right.contradictions()), ((1, 1), vec![]));
    let check = right.checklist[0].check.clone().expect("a check");
    assert_eq!((check.at, check.by.clone()), (time(5), by_person()));
}

/// A task that is taken back from `done` begins anew: the ticks from before count no more and stay
/// to be read, whatever the order in which the events came. A way back from review keeps them.
#[test]
fn a_task_taken_back_from_done_is_ticked_anew() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(1, of_run(1), task, Some(agent(1)));
    let to = |status| task::Updated {
        task,
        status,
        owner: Some(agent(1)),
        checklist: None,
    };
    let state = |log: &Log| log.tasks().kept(task).expect("the task");
    // The second tick of the person is written first.
    log.ticked(8, (task, 1), by_person(), Evidence::Person {});
    log.write(5, of_run(1), to(TaskStatus::Done).into());
    log.ticked(2, (task, 1), by_person(), Evidence::Person {});
    log.write(3, of_run(1), to(TaskStatus::InReview).into());
    log.write(4, of_run(1), to(TaskStatus::Doing).into());
    let done = state(&log);
    let check = |kept: &Kept| {
        let line = &kept.state.record.as_ref().expect("its record").checklist[0];
        line.check.as_ref().map(|check| check.at)
    };
    assert_eq!(check(&done), Some(time(2)));
    assert_eq!((done.earlier.len(), done.written_at), (0, time(8)));
    assert_eq!(done.reopened_at, None);

    log.write(6, of_run(1), to(TaskStatus::Dropped).into());
    log.write(7, of_run(1), to(TaskStatus::Doing).into());
    let again = state(&log);
    assert_eq!(check(&again), Some(time(8)), "the tick after the way back");
    assert_eq!(again.earlier[&item(1).id].at, time(2));
    assert_eq!(again.reopened_at, Some(time(6)));

    log.write(9, of_run(1), to(TaskStatus::Done).into());
    assert_eq!(check(&state(&log)), Some(time(8)));
    log.write(10, of_run(1), to(TaskStatus::Doing).into());
    let third = state(&log);
    assert_eq!(check(&third), None);
    assert_eq!(third.earlier[&item(1).id].at, time(8));
    assert_eq!(third.state.changed_at, time(10));
    assert_eq!(third.reopened_at, Some(time(10)));
}

/// A tree in which no agent started another.
fn nobodys(_: AgentId) -> Lead {
    Lead::Nobody
}

/// The latest tick on a task that frees two agents: of the person, or the first of a line that no owner
/// wrote, of a verifier that is none of the two or of a script. It counts for the one who owned the task
/// when it came, also once the task went to another or the line is gone.
#[test]
fn a_tick_from_outside_of_a_pair_is_known_by_its_owner_of_then() {
    let task = hive_task(1);
    let line = |number, by| ChecklistItemSpec { by, ..item(number) };
    let command = title('b');
    let script = |number| {
        let command = command.clone();
        line(number, Checker::Script { command })
    };
    let role = "reviewer".parse().expect("a role");
    let of = |number: u8| {
        Some(Actor::Agent {
            agent: agent(number),
        })
    };
    let checklist = vec![item(1), script(2), line(3, Checker::Verifier { role })];
    let changed = |owner: u8, checklist| task::Updated {
        task,
        status: TaskStatus::Doing,
        owner: Some(agent(owner)),
        checklist,
    };
    let created = task::Created {
        id: task,
        title: Some(title('a')),
        description: None,
        owner: Some(agent(2)),
        checklist: checklist.clone(),
        ticket: None,
        harness_id: None,
    };
    let mut log = Log::default();
    log.write_by(1, of_run(1), of(1), created.into());
    let proved = |log: &Log, pair: [u8; 2]| {
        let tick = log.tasks().proved(run(1), pair.map(agent), nobodys);
        tick.map(|(at, _)| at)
    };
    assert_eq!(proved(&log, [1, 2]), None, "nothing is ticked");

    let mut longer = checklist.clone();
    longer.push(script(4));
    log.write_by(2, of_run(1), of(2), changed(2, Some(longer)).into());
    log.ticked(3, (task, 4), None, passed());
    assert_eq!(proved(&log, [1, 2]), None, "the owner wrote that script");
    log.ticked(4, (task, 3), of(1), reviewed());
    assert_eq!(proved(&log, [1, 2]), None, "the verifier is one of the two");
    assert_eq!(proved(&log, [2, 3]), Some(time(4)), "and none of these");
    log.ticked(5, (task, 1), None, passed());
    assert_eq!(
        proved(&log, [1, 2]),
        None,
        "a script ticks no line of the person"
    );
    log.ticked(6, (task, 2), None, passed());
    assert_eq!(proved(&log, [1, 2]), Some(time(6)));

    // The rules let no owner write another command under the id of a line, and a log that says one did
    // makes the line the owner's.
    let mut other = Log {
        texts: log.texts.clone(),
        ..log
    };
    let mut rewritten = checklist;
    let command = title('e');
    rewritten[1].by = Checker::Script { command };
    other.write_by(7, of_run(1), of(2), changed(2, Some(rewritten)).into());
    other.ticked(8, (task, 2), None, passed());
    assert_eq!(proved(&other, [1, 2]), None);

    log.write_by(7, of_run(1), of(1), changed(3, Some(vec![item(1)])).into());
    assert_eq!(proved(&log, [1, 2]), Some(time(6)), "it was the task of 2");
    assert_eq!(proved(&log, [1, 3]), None, "and not yet that of 3");
    log.ticked(8, (task, 1), by_person(), Evidence::Person {});
    assert_eq!(proved(&log, [1, 3]), Some(time(8)));
    assert_eq!(proved(&log, [1, 2]), Some(time(6)));
    assert_eq!(proved(&log, [4, 5]), None);
    assert_eq!(
        log.tasks().proved(run(2), [agent(1), agent(3)], nobodys),
        None
    );
}

/// A line frees a pair once, however often it ticks, be it by a script or by a verifier, and never where
/// one wrote it who owned the task by then. The person frees each time.
#[test]
fn a_line_frees_a_pair_once_and_never_one_of_an_owner() {
    let task = hive_task(1);
    let of = |number: u8| {
        Some(Actor::Agent {
            agent: agent(number),
        })
    };
    let line = |number, by| ChecklistItemSpec { by, ..item(number) };
    let command = title('b');
    let role = "reviewer".parse().expect("a role");
    let checklist = vec![
        item(1),
        line(2, Checker::Script { command }),
        line(3, Checker::Verifier { role }),
    ];
    let log = |author: u8| {
        let created = task::Created {
            id: task,
            title: Some(title('a')),
            description: None,
            owner: Some(agent(2)),
            checklist: checklist.clone(),
            ticket: None,
            harness_id: None,
        };
        let mut log = Log::default();
        log.write_by(1, of_run(1), of(author), created.into());
        log
    };
    let moved = |log: &mut Log, second, status, owner: u8| {
        let updated = task::Updated {
            task,
            status,
            owner: Some(agent(owner)),
            checklist: None,
        };
        log.write_by(second, of_run(1), of(1), updated.into());
    };
    let proved = |log: &Log| {
        let tick = log.tasks().proved(run(1), [agent(1), agent(2)], nobodys);
        tick.map(|(at, _)| at)
    };

    let mut lead = log(1);
    lead.ticked(2, (task, 2), None, passed());
    lead.ticked(3, (task, 3), of(3), reviewed());
    assert_eq!(proved(&lead), Some(time(3)), "the latest of the two lines");
    moved(&mut lead, 4, TaskStatus::Done, 2);
    moved(&mut lead, 5, TaskStatus::Doing, 2);
    lead.ticked(6, (task, 2), None, passed());
    lead.ticked(7, (task, 3), of(3), reviewed());
    lead.ticked(8, (task, 3), of(4), reviewed());
    assert_eq!(proved(&lead), Some(time(3)), "ticked before, by whomever");
    for second in [9, 10] {
        lead.ticked(second, (task, 1), by_person(), Evidence::Person {});
        assert_eq!(proved(&lead), Some(time(second)));
    }

    // A tick that the person took back frees nobody, and the next one is the first of its line.
    let mut back = log(1);
    let of_the_script = back.ticked(2, (task, 2), None, passed());
    assert_eq!(proved(&back), Some(time(2)));
    let unchecked = task::ItemUnchecked {
        task,
        item: item(2).id,
        tick: of_the_script,
    };
    back.write_by(3, of_run(1), by_person(), unchecked.into());
    assert_eq!(proved(&back), None);
    for second in [4, 5] {
        back.ticked(second, (task, 2), None, passed());
        assert_eq!(proved(&back), Some(time(4)));
    }

    // The worker wrote the lines of its own task, and the lead takes the task to itself before they tick.
    let mut own = log(2);
    own.ticked(2, (task, 3), of(3), reviewed());
    moved(&mut own, 3, TaskStatus::Doing, 1);
    own.ticked(4, (task, 2), None, passed());
    assert_eq!(proved(&own), None);

    // One who wrote the lines and owns the task after they ticked changes nothing: a pair that was freed
    // would be closed again, and nobody be told. A line that ticks from then on is one of an owner.
    let mut later = log(1);
    later.ticked(2, (task, 2), None, passed());
    assert_eq!(proved(&later), Some(time(2)));
    moved(&mut later, 3, TaskStatus::Doing, 1);
    assert_eq!(proved(&later), Some(time(2)));
    later.ticked(4, (task, 3), of(3), reviewed());
    assert_eq!(proved(&later), Some(time(2)));

    // The first tick of a line uses it up, also where it frees nobody: one under an owner that is none of
    // the two, and one of a verifier that is.
    let mut used = log(1);
    moved(&mut used, 2, TaskStatus::Doing, 4);
    used.ticked(3, (task, 2), None, passed());
    moved(&mut used, 4, TaskStatus::Doing, 2);
    used.ticked(5, (task, 2), None, passed());
    used.ticked(6, (task, 3), of(1), reviewed());
    used.ticked(7, (task, 3), of(3), reviewed());
    assert_eq!(proved(&used), None);
}

/// A verifier that stands below the owner of the task frees nobody, however far below, and nor does one
/// where the log does not say who started it or one above it. One that the lead of the owner started
/// does.
#[test]
fn a_verifier_below_the_owner_of_the_task_frees_nobody() {
    let task = hive_task(1);
    let role = "reviewer".parse().expect("a role");
    let line = ChecklistItemSpec {
        by: Checker::Verifier { role },
        ..item(1)
    };
    let created = task::Created {
        id: task,
        title: Some(title('a')),
        description: None,
        owner: Some(agent(2)),
        checklist: vec![line],
        ticket: None,
        harness_id: None,
    };
    let lead_of = |number: AgentId| {
        let leads = [(2, 1), (3, 1), (4, 2), (5, 4), (6, 7), (8, 9), (9, 8)];
        let known = leads.iter().find(|(of, _)| agent(*of) == number);
        match known {
            Some((_, lead)) => Lead::Agent(agent(*lead)),
            None if number == agent(1) => Lead::Nobody,
            None => Lead::Unknown,
        }
    };
    for (verifier, frees) in [
        (3, true),
        (4, false),
        (5, false),
        (6, false),
        (7, false),
        (8, false),
    ] {
        let mut log = Log::default();
        let of = |number| {
            Some(Actor::Agent {
                agent: agent(number),
            })
        };
        log.write_by(1, of_run(1), of(1), created.clone().into());
        log.ticked(2, (task, 1), of(verifier), reviewed());
        let proved = log.tasks().proved(run(1), [agent(1), agent(2)], lead_of);
        assert_eq!(proved.is_some(), frees, "agent {verifier}");
    }
}

/// A tick that the person took back counts no more and is not read as an earlier one, whatever the
/// order in which the events came, and one given after it stands. An event that names the tick with
/// another line takes nothing back. The latest title stands, with who gave it.
#[test]
fn a_tick_is_taken_back_by_its_id_and_the_latest_title_stands() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(1, of_run(1), task, Some(agent(1)));
    let kept = |log: &Log| log.tasks().kept(task).expect("the task");
    let first = log.ticked(2, (task, 1), by_person(), Evidence::Person {});
    let second = log.ticked(6, (task, 1), by_person(), Evidence::Person {});
    assert_eq!(kept(&log).ticks, [(item(1).id, first)].into());
    let take_back = |log: &mut Log, line, tick| {
        let unchecked = task::ItemUnchecked {
            task,
            item: item(line).id,
            tick,
        };
        log.write_by(5, of_run(1), by_person(), unchecked.into());
    };
    take_back(&mut log, 2, first);
    assert_eq!(kept(&log).ticks, [(item(1).id, first)].into());
    take_back(&mut log, 1, first);
    let again = kept(&log);
    assert_eq!(again.ticks, [(item(1).id, second)].into());
    let record = again.state.record.expect("its record");
    assert_eq!(
        record.checklist[0].check.as_ref().map(|c| c.at),
        Some(time(6))
    );
    take_back(&mut log, 1, second);
    let open = kept(&log);
    assert_eq!((open.ticks.len(), open.earlier.len()), (0, 0));
    assert_eq!(open.taken.get(&item(1).id), Some(&time(5)));
    assert_eq!(open.state.record.expect("its record").progress(), (0, 1));

    let made = kept(&log);
    assert_eq!(made.titled_by, None);
    for (second, digit) in [(9, 'e'), (8, 'd')] {
        let title = title(digit);
        let retitled = task::Retitled { task, title };
        log.write_by(second, of_run(1), by_person(), retitled.into());
    }
    let named = kept(&log);
    assert_eq!(named.titled_by, by_person());
    assert_eq!(named.written_at, time(9));
    assert_eq!(
        named.state.changed_at,
        time(1),
        "a title is no change of its work"
    );
    let record = named.state.record.expect("its record");
    assert_eq!(record.title, Some(title('e')));
}

/// A tick that was taken back is none that the line had when its task was done. Of the times at which ticks of
/// a line were taken back the last counts, whatever the order in which they came.
#[test]
fn a_tick_that_was_taken_back_is_no_earlier_one_and_the_last_time_stands() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(1, of_run(1), task, Some(agent(1)));
    let one = log.ticked(2, (task, 1), by_person(), Evidence::Person {});
    let two = log.ticked(4, (task, 1), by_person(), Evidence::Person {});
    for (second, tick) in [(5, two), (3, one)] {
        let item = item(1).id;
        let unchecked = task::ItemUnchecked { task, item, tick };
        log.write_by(second, of_run(1), by_person(), unchecked.into());
    }
    log.moved(6, in_session(1, 1, 1), task, TaskStatus::Done);
    log.moved(7, in_session(1, 1, 1), task, TaskStatus::Doing);
    let kept = log.tasks().kept(task).expect("the task");
    assert_eq!(kept.reopened_at, Some(time(7)));
    assert!(kept.earlier.is_empty());
    assert_eq!(kept.taken, [(item(1).id, time(5))].into());
}

/// What a decision needs beside the record: every agent that owned the task, also one that gave it
/// away, and every line that it had with the one who wrote it, also a line that is gone. A change
/// that names a line again does not make its sender the one who wrote it. One that gives it other
/// words does.
#[test]
fn a_task_keeps_its_owners_and_who_wrote_each_line() {
    let mut log = Log::default();
    let task = hive_task(1);
    log.hive_task(1, of_run(1), task, Some(agent(1)));
    let changed = |lines: Vec<ChecklistItemSpec>, owner| task::Updated {
        task,
        status: TaskStatus::Todo,
        owner,
        checklist: Some(lines),
    };
    let two = vec![item(1), item(2)];
    log.write_by(
        2,
        of_run(1),
        by_agent(2),
        changed(two, Some(agent(2))).into(),
    );
    let three = vec![item(2), item(3)];
    log.write_by(3, of_run(1), by_agent(3), changed(three, None).into());
    let state = log.tasks().kept(task).expect("the task");
    assert_eq!(state.state.owner, None);
    assert_eq!(state.owners, [agent(1), agent(2)].into());
    assert_eq!(
        state.lines,
        [
            (item(1).id, None),
            (item(2).id, by_agent(2)),
            (item(3).id, by_agent(3))
        ]
        .into()
    );
    let mut other = item(2);
    other.by = Checker::Script {
        command: title('b'),
    };
    log.write_by(4, of_run(1), by_agent(4), changed(vec![other], None).into());
    let state = log.tasks().kept(task).expect("the task");
    assert_eq!(
        state.lines[&item(2).id],
        by_agent(4),
        "who wrote the words that stand"
    );

    // The latest words stand also where they are those of a creation that came after a change.
    let mut log = Log::default();
    let mut other = item(1);
    other.text = title('b');
    log.write_by(1, of_run(1), by_agent(2), changed(vec![other], None).into());
    log.hive_task(2, of_run(1), task, None);
    let kept = log.tasks().kept(task).expect("the task");
    assert_eq!(kept.lines, [(item(1).id, None)].into());
}

/// A change in what the projection computes raises its version, so that a state kept under another
/// one is made again. The fourth reads the titles that a task was given and the ticks that were taken back,
/// and holds every event of a task by its id.
#[test]
fn the_projection_of_tasks_has_its_fourth_version() {
    assert_eq!(Tasks::default().version(), 4);
}

/// The latest event of a task is named, of whatever kind it is, and the time of each of its events is
/// known by the id. An event of another task is none of it.
#[test]
fn a_task_names_its_latest_event_and_tells_the_time_of_each() {
    let mut log = Log::default();
    let (task, other) = (hive_task(1), hive_task(2));
    log.hive_task(1, of_run(1), task, Some(agent(1)));
    log.hive_task(6, of_run(1), other, None);
    let tick = log.ticked(5, (task, 1), by_person(), Evidence::Person {});
    let earlier = log.failed(4, (task, 1), 2);
    let tasks = log.tasks();
    let kept = tasks.kept(task).expect("the task");
    assert_eq!((kept.last, kept.written_at), (tick, time(5)));
    assert_eq!(tasks.written(task, tick), Some(time(5)));
    assert_eq!(tasks.written(task, earlier), Some(time(4)));
    assert_eq!(tasks.written(other, tick), None);
    let last = tasks.kept(other).expect("the other task").last;
    assert_eq!(tasks.written(other, last), Some(time(6)));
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
    log.ticked(9, (hive_task(1), 1), by_person(), Evidence::Person {});
    log.ticked(8, (hive_task(1), 1), None, passed());
    log.ticked(7, (hive_task(1), 1), by_person(), Evidence::Person {});
    log.failed(6, (hive_task(1), 2), 1);
    log.failed(5, (hive_task(1), 2), 2);
    // A tick of a task that the log holds nothing else of.
    log.ticked(3, (hive_task(9), 1), None, passed());
    // A creation in a version that this build does not read, which the projection leaves.
    log.mirror(7, place, "4");
    let later = log.texts.pop().expect("a text");
    log.texts
        .push(later.replacen("\"version\":2", "\"version\":9", 1));
    let whole = log.tasks();
    assert_eq!(whole.progress(run(1)), progress(1, 2));
    assert_eq!(whole.task(mirrored(session(1), "4")), None);
    assert_eq!(whole.task(hive_task(9)), None, "a tick alone makes no task");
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

/// The log of the tests of an event that comes again: two tasks of Hive in two runs, one of which
/// changes in both, and one mirrored from the list of a harness, each made and changed more than
/// once, with a checklist and with owners, and with ticks and failures of their lines. Two ticks were
/// taken back, and the two tasks of Hive were given another title.
fn many() -> Vec<Value> {
    let mut log = Log::default();
    log.hive_task(10, of_run(1), hive_task(1), Some(agent(1)));
    log.hive_task(12, of_run(2), hive_task(1), Some(agent(2)));
    log.hive_task(11, of_run(2), hive_task(2), None);
    let mirror = log.mirror(13, in_session(1, 1, 1), "1");
    for (second, of, status) in [
        (20, 1, TaskStatus::Doing),
        (22, 2, TaskStatus::Done),
        (24, 1, TaskStatus::Dropped),
    ] {
        log.moved(second, of_run(of), hive_task(1), status);
        log.moved(second + 1, of_run(of), hive_task(2), status);
        log.moved(second, in_session(1, 1, 1), mirror, status);
    }
    for (second, number) in [(21, 1), (26, 2)] {
        let data = task::Updated {
            task: hive_task(1),
            status: TaskStatus::Doing,
            owner: Some(agent(number)),
            checklist: Some(vec![item(number)]),
        };
        log.write(second, of_run(1), data.into());
    }
    for (second, task, line) in [(27, 1, 1), (28, 1, 2), (29, 2, 1)] {
        let tick = log.ticked(second, (hive_task(task), line), None, passed());
        log.failed(second - 4, (hive_task(task), line), 1);
        if (task, line) != (1, 1) {
            let unchecked = task::ItemUnchecked {
                task: hive_task(task),
                item: item(line).id,
                tick,
            };
            log.write_by(second + 3, of_run(1), by_person(), unchecked.into());
            let retitled = task::Retitled {
                task: hive_task(task),
                title: title('b'),
            };
            log.write_by(second + 5, of_run(1), by_person(), retitled.into());
        }
    }
    let read = |text: &String| serde_json::from_str(text).expect("a text of the log is JSON");
    log.texts.iter().map(read).collect()
}

/// A text of an event with the kind and the data of one event and at the place of another, so many
/// milliseconds after the eighth second of the tests.
fn text_of(event: &Value, says: &Value, place: &Value, millis: i64) -> Value {
    let mut text = event.clone();
    for part in ["kind", "version", "data"] {
        text[part] = says[part].clone();
    }
    for part in ["run", "agent", "session"] {
        text[part] = place[part].clone();
    }
    let at = Timestamp::from_unix_millis(time(8).unix_millis() + millis).expect("a time");
    text["at"] = json!(at.to_string());
    text["source"] = json!("hive");
    text
}

/// Each event of the log comes again with what each other event says, at the place of each other
/// one, of a kind that is not read and with data that this build does not read: each time the tasks
/// are those of a rebuild, and what is read is the page of the catch-up alone, however long the
/// log. The log holds a text of an earlier version for none, so such a text comes to no reader.
#[test]
fn each_event_that_comes_again_is_taken_at_the_cost_of_its_page() {
    let events = many();
    for event in &events {
        let mut other = event.clone();
        other["kind"] = json!("toy.other");
        let mut later = event.clone();
        later["data"]["later"] = json!(1);
        let says = events.iter().map(|says| (says, event));
        let placed = events.iter().map(|place| (event, place));
        let rest = [(&other, event), (&later, event), (event, event)];
        for (says, place) in says.chain(placed).chain(rest) {
            let mut store = store();
            store
                .append(events.iter().map(Value::to_string).collect())
                .expect("the store in memory appends");
            let reader = store.reader();
            let mut tasks = Followers::new();
            tasks.add(Tasks::default()).expect("one projection");
            tasks.catch_up(&reader).expect("the store in memory reads");
            let text = text_of(event, says, place, -1);
            let held = text["version"].as_u64() >= event["version"].as_u64();
            store
                .append(vec![text.to_string()])
                .expect("the store in memory appends");
            let counted = Counted::new(&reader);
            tasks.catch_up(&counted).expect("the store in memory reads");
            let took = counted.took();
            assert_eq!(
                (took.passes, took.pages, took.events),
                (0, 1, usize::from(held)),
                "{text}: more than its page is read: look at Tasks::replace in crates/hive-store/src/projections/tasks/mod.rs"
            );
            let mut rebuilt = Tasks::default();
            rebuild(&mut rebuilt, &reader).expect("the store in memory reads");
            assert_eq!(
                tasks.get::<Tasks>(),
                Some(&rebuilt),
                "{text}: the tasks are not those of a rebuild: look at Tasks::replace in crates/hive-store/src/projections/tasks/mod.rs"
            );
        }
    }
}

/// The checklist of a task is that of its latest change that names one, and as that change comes
/// again with none, that of the change before it, and then that of the creation.
#[test]
fn a_checklist_that_is_taken_back_leaves_the_one_before_it() {
    let mut log = Log::default();
    log.hive_task(1, of_run(1), hive_task(1), None);
    for number in [2, 3] {
        let changed = task::Updated {
            task: hive_task(1),
            status: TaskStatus::Doing,
            owner: None,
            checklist: Some(vec![item(number)]),
        };
        log.write(u64::from(number), of_run(1), changed.into());
    }
    let mut store = store();
    store
        .append(log.texts.clone())
        .expect("the store in memory appends");
    let reader = store.reader();
    let mut tasks = Followers::new();
    tasks.add(Tasks::default()).expect("one projection");
    for (number, taken_back) in [(3, Some(2)), (2, Some(1)), (1, None)] {
        tasks.catch_up(&reader).expect("the store in memory reads");
        let held = tasks.get::<Tasks>().expect("the tasks are followed");
        let record = (held.task(hive_task(1)).expect("the task").record).expect("its record");
        let ids: Vec<_> = record.checklist.iter().map(|item| item.id).collect();
        assert_eq!(ids, [item(number).id], "look at Facts::checklist");
        let Some(taken_back) = taken_back else {
            continue;
        };
        let mut text: Value = serde_json::from_str(&log.texts[taken_back]).expect("JSON");
        text["data"]["checklist"] = json!(null);
        text["source"] = json!("hive");
        store
            .append(vec![text.to_string()])
            .expect("the store in memory appends");
    }
}

/// A drawn text of an event of [`many`]: the event whose id it has, the one that says what it says,
/// the one at whose place it is, its second, whether Hive wrote it, and whether it is of another
/// kind.
type Drawn = (usize, usize, usize, i64, bool, bool);

proptest! {
    /// Drawn texts of the events of tasks come again and again, in drawn batches, as a change or a
    /// creation of any of the tasks or as an event of another kind, and leave the tasks that a
    /// rebuild from the start gives, without a second read of the log.
    #[test]
    fn a_task_whose_events_come_again_stands_as_a_rebuild_gives_it(
        drawn in proptest::collection::vec(
            (
                0..25_usize,
                0..25_usize,
                0..25_usize,
                0..60_i64,
                any::<bool>(),
                proptest::bool::weighted(0.1),
            ),
            1..60,
        ),
        size in 1..6_usize,
    ) {
        let events = many();
        let mut store = store();
        let mut tasks = Followers::new();
        tasks.add(Tasks::default()).expect("one projection");
        store
            .append(events.iter().map(Value::to_string).collect())
            .expect("the store in memory appends");
        tasks.catch_up(&store.reader()).expect("the store in memory reads");
        let text = |(step, (of, says, place, second, hive, other)): (usize, &Drawn)| {
            let get = |at: &usize| &events[at % events.len()];
            let millis = (second - 2 * i64::try_from(step).expect("few texts")) * 1_000;
            let mut text = text_of(get(of), get(says), get(place), millis);
            if *other {
                text["kind"] = json!("toy.other");
            }
            text["source"] = json!(if *hive { "hive" } else { "hook" });
            text.to_string()
        };
        let texts: Vec<String> = drawn.iter().enumerate().map(text).collect();
        for batch in texts.chunks(size) {
            store.append(batch.to_vec()).expect("the store in memory appends");
            let reader = store.reader();
            let counted = Counted::new(&reader);
            tasks.catch_up(&counted).expect("the store in memory reads");
            prop_assert_eq!(counted.took().passes, 0, "the log is read again: look at Tasks::replace");
            let mut rebuilt = Tasks::default();
            rebuild(&mut rebuilt, &reader).expect("the store in memory reads");
            prop_assert_eq!(tasks.get::<Tasks>(), Some(&rebuilt));
        }
    }
}
