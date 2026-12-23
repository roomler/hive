//! The ledger where an event comes again in place of one whose facts it took: it takes the group of
//! the event again, and is then the ledger that a rebuild from the start gives, however often and in
//! whatever order the texts of one event came, whether the group stood or was folded, and at the
//! cost of the group and never of the log.

use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::SimulatedClock;
use hive_core::event::placement::Level;
use hive_core::id::{AgentId, ProjectId, ReportedName, RunId, SessionId};
use hive_core::name::RunName;
use hive_core::placement::Tier;
use hive_core::spine::AgentRole;
use hive_core::time::Duration;
use hive_store::contract::{
    Counts, Difference, Earlier, Entry, MemoryStore, Page, Position, Projection, ReadError, Reader,
    Reads, Scope, Store as _, StoreError, StoreId, Stored, Writer as _, rebuild,
};
use hive_store::log::fold::{Before, Folding, Group, Key, Mark, MemoryFolds, Parted};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;
use proptest::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{KINDS, Ledger};
use crate::shadow::world::{
    agent_id, agent_started, decided, event_id, ledger_of, run_ended, run_id, run_started,
    session_id, session_started, store, store_of, time, worker_decided, worker_of, worker_started,
};

/// Where an event that comes again is taken.
const AGAIN: &str = "Ledger::step_back in crates/hive-router/src/shadow/ledger.rs";

/// What the envelope of an event names.
type Named = (Option<RunId>, Option<AgentId>, Option<SessionId>);

/// A projection that names the groups by the envelopes of the events alone and takes every event
/// that comes again in place, as the tree is to. It keeps a record of a run that a session folded
/// from as a part.
#[derive(Clone, Default, PartialEq, Debug)]
struct Links {
    events: BTreeMap<Uuid, Named>,
    left: BTreeSet<RunId>,
}

impl Projection for Links {
    fn name(&self) -> &'static str {
        "links"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let of = &event.stated;
        (self.events).insert(event.event.id(), (of.run, of.agent, of.session));
    }

    fn replace(&mut self, event: &Stored) -> bool {
        self.apply(event);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Links {
    fn forget(&mut self, group: &Group) {
        let left = &mut self.left;
        self.events.retain(|_, (run, _, session)| {
            let of_session = session.is_some_and(|session| group.sessions.contains(&session));
            let of_run = run.is_some_and(|run| group.runs.contains(&run));
            if of_session && !of_run {
                left.extend(*run);
            }
            !of_session && !of_run
        });
        self.left.retain(|run| !group.runs.contains(run));
    }

    fn holds(&self, key: &Key) -> bool {
        (self.events.values()).any(|(run, _, session)| match key {
            Key::Run(key) => *run == Some(*key),
            Key::Session(key) => *session == Some(*key),
            _ => false,
        })
    }

    fn record(&self, group: &Group) -> Option<String> {
        (!self.left.is_disjoint(&group.runs)).then(|| "a session of it folded".to_owned())
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        let mut group = Group::of(run_id(1));
        group.runs.clear();
        match key {
            Key::Run(run) => group.runs.insert(*run),
            Key::Session(session) => group.sessions.insert(*session),
            _ => return None,
        };
        loop {
            let before = group.clone();
            for (run, agent, session) in self.events.values() {
                if run.is_some_and(|run| group.runs.contains(&run))
                    || agent.is_some_and(|agent| group.agents.contains(&agent))
                    || session.is_some_and(|session| group.sessions.contains(&session))
                {
                    group.runs.extend(*run);
                    group.agents.extend(*agent);
                    group.sessions.extend(*session);
                }
            }
            if group == before {
                break;
            }
        }
        group.run = *group.runs.first()?;
        Some(group)
    }
}

/// A reader that gives the page of a catch-up and the events of some runs and sessions, and refuses
/// every other read: one from the start of the log, and one of another group. So what a catch-up
/// over it costs is bounded by those groups, however long the log. It keeps no count, since no
/// source file of the router keeps state between two calls (`tests/pure.rs`).
struct Bounded<'a, R> {
    reader: &'a R,
    groups: &'a [Group],
}

impl<R: Reader + Sync> Reader for Bounded<'_, R> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let bounded = match scope {
            Scope::All => after.is_some(),
            Scope::Run(run) => self.groups.iter().any(|group| group.runs.contains(run)),
            Scope::Session(session) => {
                (self.groups.iter()).any(|group| group.sessions.contains(session))
            }
        };
        if !bounded {
            let error = format!("a read of {scope:?} after {after:?} is of no group of the event");
            return Err(ReadError::Store(StoreError::new(error)));
        }
        self.reader.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.reader.earlier(id, before)
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

/// The ledger, from which a writer takes, beside the tree or beside the stand-in that names whole
/// groups.
fn followers(named: bool) -> Followers {
    let mut followers = Followers::new();
    if named {
        followers.add_parted(Links::default()).expect("one name");
    } else {
        followers.add_parted(Tree::default()).expect("one tree");
    }
    let mut ledger = Ledger::new();
    ledger.take_fresh();
    followers.add_parted(ledger).expect("one ledger");
    followers
}

/// Holds the ledger that is kept up equal to one that a rebuild from the start gives, once that one
/// forgot the groups that are folded.
fn as_rebuilt(kept: &Followers, away: &[&Group], reader: &dyn Reader, when: &str) {
    let mut rebuilt = followers(true);
    rebuilt.rebuild(reader).expect("the store in memory reads");
    for group in away {
        rebuilt.forget_group(group);
    }
    assert_eq!(
        kept.get::<Ledger>(),
        rebuilt.get::<Ledger>(),
        "{when}: the ledger is not that of a rebuild: look at {AGAIN}"
    );
}

/// The events of the run 1, whose session is decided twice and hosts a worker that is decided, and
/// those of the run 2, which started twice, as did its agent and its session, the last of which
/// waits as its worker does. One event of each is of a kind that the ledger does not read.
fn events() -> Vec<Value> {
    let (one, two) = ((1, 1, 1), (2, 2, 2));
    let texts = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        session_started(3, 2, one, "cli", 1),
        decided(4, 3, one, Level::Shadow, Tier::Fast),
        decided(5, 4, one, Level::Shadow, Tier::Deep),
        worker_started(5, one, "worker-1", "Explore"),
        worker_decided(6, 6, (1, 1), "worker-1", Tier::Fast),
        run_ended(7, 9, 1),
        run_started(11, 0, 2, 1),
        run_started(12, 3, 2, 2),
        agent_started(13, 1, 2, 2, None),
        agent_started(14, 4, 2, 2, None),
        session_started(15, 2, two, "cli", 1),
        session_started(16, 5, two, "other", 2),
        worker_started(6, two, "worker-2", "Plan"),
        run_ended(17, 9, 2),
    ];
    (texts.iter())
        .map(|text| serde_json::from_str(text).expect("a text of the log is JSON"))
        .collect()
}

/// The parts of a text that say what it says, and those that say where.
const SAYS: [&str; 3] = ["kind", "version", "data"];
const PLACE: [&str; 3] = ["run", "agent", "session"];

/// The other texts of an event of the log: earlier alone, with what another event of its kind says,
/// at the place of another, at the place of an event of another run whatever its kind, as an event
/// of another kind there and here, and with data that no build reads.
fn forms(events: &[Value], of: usize) -> Vec<Value> {
    let event = &events[of];
    let with = |other: Option<&Value>, parts: &[&str]| {
        let mut text = event.clone();
        for part in parts {
            if let Some(other) = other {
                text[*part] = other[*part].clone();
            }
        }
        text
    };
    let like = |same: &dyn Fn(&Value) -> bool| {
        (events.iter().skip(of + 1).chain(&events[..of])).find(|other| same(other))
    };
    let kin = like(&|other| other["kind"] == event["kind"]);
    let moved = like(&|other| other["kind"] == event["kind"] && other["run"] != event["run"]);
    let far = like(&|other| other["run"] != event["run"] && !other["session"].is_null());
    let turned = like(&|other| other["kind"] != event["kind"] && other["run"] == event["run"]);
    let mut unread = event.clone();
    unread["data"]["later"] = json!(1);
    vec![
        event.clone(),
        with(kin, &["data"]),
        with(moved, &PLACE),
        with(far, &PLACE),
        with(far, &[&SAYS[..], &PLACE[..]].concat()),
        with(turned, &[&SAYS[..], &PLACE[..]].concat()),
        unread,
    ]
}

/// A text of an event so many seconds before the log, written by Hive, so that it takes the place
/// of every later text of its id.
fn before_all(text: &Value, seconds: i64) -> String {
    let mut text = text.clone();
    let at = time(0).unix_millis() - seconds * 1_000;
    let at = hive_core::time::Timestamp::from_unix_millis(at).expect("a time");
    text["at"] = json!(at);
    text["source"] = json!("hive");
    text.to_string()
}

fn append(store: &mut MemoryStore, texts: Vec<String>) {
    store.append(texts).expect("the store in memory appends");
}

/// Every event of the log comes again in every form, one after the other, with the groups named
/// whole and with nobody who names them, and leaves the ledger of a rebuild each time.
#[test]
fn every_form_of_a_second_text_leaves_what_a_rebuild_gives() {
    let events = events();
    for kind in KINDS {
        let held = events.iter().any(|event| event["kind"] == *kind);
        assert!(held, "no event of the log of these tests is a {kind}");
    }
    for named in [true, false] {
        let mut store = store_of(&events.iter().map(Value::to_string).collect::<Vec<_>>());
        let reader = store.reader();
        let mut kept = followers(named);
        kept.catch_up(&reader).expect("the store in memory reads");
        let mut seconds = 0;
        for of in 0..events.len() {
            for (form, text) in forms(&events, of).iter().chain([&events[of]]).enumerate() {
                seconds += 1;
                append(&mut store, vec![before_all(text, seconds)]);
                kept.catch_up(&reader).expect("the store in memory reads");
                let when = format!("the form {form} of the event {of}, groups named: {named}");
                as_rebuilt(&kept, &[], &reader, &when);
            }
        }
    }
}

/// The run `n` with its agent, its worker and its session.
fn group(n: u8) -> Group {
    let mut group = Group::of(run_id(n));
    let worker = worker_of(n, &format!("worker-{n}"));
    group.agents.extend([agent_id(n), worker]);
    group.sessions.insert(session_id(n));
    group
}

/// Folds a group that the test names, with the rows of its keys.
fn fold(kept: &mut Followers, reader: &dyn Reader, group: &Group) -> MemoryFolds {
    let (mut rows, hour) = (MemoryFolds::default(), Duration::from_millis(3_600_000));
    let mut folding = Folding::new(hour.expect("an hour"), hour.expect("an hour"));
    let mark = Mark::of("build-1", "prices", "utc", &[], &[0; 32]);
    let folds = kept
        .fold_given(
            &SimulatedClock::new(time(10_000)),
            &mut folding,
            (&mark, reader),
            &mut rows,
            vec![group.clone()],
            |_, _| Ok(Vec::new()),
        )
        .expect("the fold writes");
    assert_eq!(folds.folded, [group.run]);
    rows
}

/// Every event of the log comes again in every form over a ledger of which the run 1 is folded: one
/// that names that run or its session in any of its texts brings it back, any other leaves it
/// folded, and the ledger is that of a rebuild that folded the same.
#[test]
fn an_event_that_comes_again_beside_a_folded_group_leaves_what_a_rebuild_gives() {
    let events = events();
    let log: Vec<String> = events.iter().map(Value::to_string).collect();
    let (mut came_back, mut stayed) = (0, 0);
    for named in [true, false] {
        for of in 0..events.len() {
            for (form, text) in forms(&events, of).iter().enumerate() {
                let mut store = store_of(&log);
                let reader = store.reader();
                let mut kept = followers(named);
                kept.catch_up(&reader).expect("the store in memory reads");
                let one = group(1);
                let rows = fold(&mut kept, &reader, &one);
                append(&mut store, vec![before_all(text, 1)]);
                let caught = kept
                    .catch_up_folded(&reader, &rows)
                    .expect("the store in memory reads");
                let back = caught.back.contains(&run_id(1));
                let when = format!("the form {form} of the event {of}, back: {back}");
                let of_one = [&events[of], text]
                    .iter()
                    .any(|text| text["run"] == json!(run_id(1)));
                assert_eq!(back, of_one, "{when}");
                let away: &[&Group] = if back { &[] } else { &[&one] };
                as_rebuilt(&kept, away, &reader, &when);
                came_back += usize::from(back);
                stayed += usize::from(!back);
            }
        }
    }
    assert!(came_back > 0 && stayed > 0, "both ways are walked");
}

/// The session 1, decided twice, folded with its run, and stays counted. As one of its decisions
/// comes again in the session 2 the run comes back and the count is none; as both do, where nothing
/// else of the session is held, it is none too; an event of another run leaves the count.
#[test]
fn a_subject_that_is_decided_twice_no_more_leaves_the_count() {
    let (one, two) = ((1, 1, 1), (2, 2, 2));
    let twice = |of, seconds: [u64; 2]| {
        [
            decided(4, seconds[0], of, Level::Shadow, Tier::Fast),
            decided(5, seconds[1], of, Level::Enforce, Tier::Deep),
        ]
    };
    let log = [
        run_started(1, 10, 1, 1),
        run_started(2, 10, 2, 1),
        decided(4, 13, one, Level::Shadow, Tier::Fast),
        decided(5, 14, one, Level::Shadow, Tier::Deep),
    ];
    let start = run_started(2, 1, 2, 2);
    let first = twice(two, [3, 4]);
    for (texts, count) in [(&first[..1], 0), (&first[..], 0), (&[start][..], 1)] {
        let mut store = store_of(&log);
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        let mut away = Group::of(run_id(1));
        away.sessions.insert(session_id(1));
        let rows = fold(&mut kept, &reader, &away);
        append(&mut store, texts.to_vec());
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        let ledger = kept.get::<Ledger>().expect("the ledger is followed");
        assert_eq!(ledger.twice(), count, "{AGAIN}");
        let away: &[&Group] = if count == 0 { &[] } else { &[&away] };
        as_rebuilt(&kept, away, &reader, "a decision of a folded session");
    }
}

/// The run 5 of a durable agent, whose session 5 folded as a part and whose session 6 stands with
/// a worker: each event of what stands comes again in every form and leaves the ledger of a rebuild
/// that folded the part too, so nothing of the part comes back beside its rows and nothing is lost.
#[test]
fn an_event_of_a_durable_agent_that_comes_again_leaves_its_folded_part() {
    let texts = [
        run_started(30, 0, 5, 1),
        agent_started(31, 1, 5, 5, None),
        session_started(32, 2, (5, 5, 5), "cli", 1),
        decided(33, 3, (5, 5, 5), Level::Shadow, Tier::Fast),
        decided(34, 4, (5, 5, 5), Level::Shadow, Tier::Deep),
        session_started(35, 5, (5, 5, 6), "cli", 1),
        decided(36, 6, (5, 5, 6), Level::Shadow, Tier::Fast),
        worker_started(7, (5, 5, 6), "worker-6", "Explore"),
    ];
    let events: Vec<Value> = (texts.iter())
        .map(|text| serde_json::from_str(text).expect("a text of the log is JSON"))
        .collect();
    let mut part = Group::of(RunId::derived(session_id(5)));
    part.runs.clear();
    part.sessions.insert(session_id(5));
    for of in [0, 1, 5, 6, 7] {
        let mut unread = events[of].clone();
        unread["data"]["later"] = json!(1);
        for (form, text) in [&events[of], &unread].into_iter().enumerate() {
            let mut store = store_of(&texts);
            let reader = store.reader();
            let mut kept = followers(true);
            kept.catch_up(&reader).expect("the store in memory reads");
            let rows = fold(&mut kept, &reader, &part);
            append(&mut store, vec![before_all(text, 1)]);
            let when = format!("the form {form} of the event {of} of a durable agent");
            let mut rest = Group::of(run_id(5));
            rest.sessions.insert(session_id(6));
            let bounded = Bounded {
                reader: &reader,
                groups: &[rest],
            };
            let caught = kept
                .catch_up_folded(&bounded, &rows)
                .unwrap_or_else(|error| panic!("{when}: {error}: look at {AGAIN}"));
            assert_eq!(caught.back, [], "{when}: the part stays folded");
            as_rebuilt(&kept, &[&part], &reader, &when);
        }
    }
}

/// An event that comes again reads the page of the catch-up, the events of the group that it is of
/// and those of the group that its second text is of, and nothing else of the log: neither the log
/// from its start nor a group that no text of it names.
#[test]
fn an_event_that_comes_again_reads_its_own_groups_alone() {
    let events = events();
    let mut log: Vec<String> = events.iter().map(Value::to_string).collect();
    log.extend([
        run_started(21, 0, 9, 1),
        session_started(22, 2, (9, 9, 9), "cli", 1),
    ]);
    for of in 0..events.len() {
        for (form, text) in forms(&events, of).iter().enumerate() {
            let mut store = store_of(&log);
            let reader = store.reader();
            let mut kept = followers(true);
            kept.catch_up(&reader).expect("the store in memory reads");
            append(&mut store, vec![before_all(text, 1)]);
            let named = |n: &u8| {
                let run = json!(run_id(*n));
                [&events[of], text].iter().any(|text| text["run"] == run)
            };
            let groups: Vec<Group> = [1, 2]
                .iter()
                .filter(|n| named(n))
                .map(|n| group(*n))
                .collect();
            let bounded = Bounded {
                reader: &reader,
                groups: &groups,
            };
            let when = format!("the form {form} of the event {of}");
            kept.catch_up(&bounded)
                .unwrap_or_else(|error| panic!("{when}: {error}: look at {AGAIN}"));
            as_rebuilt(&kept, &[], &reader, &when);
        }
    }
}

/// The start of the session 1 comes again a second earlier, in another workspace, after its session
/// was decided twice: the ledger steps back from the group, takes its events again and is the
/// ledger of a rebuild, the other group is not touched, and a writer is given again what waits of
/// the group and nothing of the other. It is so whether or not the group names its agents.
#[test]
fn a_group_is_taken_again_and_no_other_is_touched() {
    let start = |second, workspace| session_started(3, second, (1, 1, 1), "cli", workspace);
    let group_1 = |start: String| {
        vec![
            run_started(1, 0, 1, 1),
            agent_started(2, 1, 1, 1, None),
            start,
            decided(4, 3, (1, 1, 1), Level::Shadow, Tier::Fast),
            decided(5, 4, (1, 1, 1), Level::Shadow, Tier::Deep),
            worker_started(5, (1, 1, 1), "worker-1", "Explore"),
        ]
    };
    let group_2 = [
        run_started(11, 0, 2, 1),
        agent_started(12, 1, 2, 2, None),
        session_started(13, 2, (2, 2, 2), "cli", 1),
    ];
    let texts: Vec<String> = [group_1(start(2, 1)), group_2.to_vec()].concat();
    let again: BTreeSet<Uuid> = [Uuid::from_bytes(*event_id(3).as_bytes())].into();
    let after = group_1(start(1, 2));
    let whole: Vec<String> = [after.clone(), group_2.to_vec()].concat();
    let mut bare = group(1);
    bare.agents.clear();
    for group in [group(1), bare] {
        let mut ledger = Ledger::new();
        rebuild(&mut ledger, &store_of(&texts).reader()).expect("the store in memory reads");
        let given = ledger.take_fresh().pending.len();
        assert_eq!(given, 2, "the worker and the session 2 wait");
        assert!(ledger.step_back(&group, &again), "{AGAIN}");
        assert_eq!(ledger.twice(), 0, "its decisions come again: {AGAIN}");
        take(&mut ledger, &after);
        assert_eq!(ledger, ledger_of(&whole), "{AGAIN}");
        let given: Vec<_> = (ledger.take_fresh().pending.iter())
            .map(|facts| facts.agent)
            .collect();
        assert_eq!(
            given,
            [worker_of(1, "worker-1")],
            "what waits of the group alone: {AGAIN}"
        );
    }
}

/// Gives a ledger the events of some texts.
fn take(ledger: &mut Ledger, texts: &[String]) {
    let read = (store_of(texts).reader())
        .read(&Scope::All, None, NonZeroUsize::MAX)
        .expect("the store in memory reads");
    for event in read.entries.iter().filter_map(Entry::event) {
        ledger.apply(event);
    }
}

/// The ledger leaves to the whole log a group whose events do not give again all that it would
/// forget: where an agent of the group also started in a run outside it, and where a worker of it is
/// hosted in a session outside it that the ledger holds, but not where that session is folded.
#[test]
fn a_group_that_does_not_give_all_again_is_left_to_the_whole_log() {
    let none = BTreeSet::new();
    let two_runs = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        agent_started(3, 2, 2, 1, None),
    ];
    for run in [1, 2] {
        assert!(
            !ledger_of(&two_runs).step_back(&group(run), &none),
            "the agent 1 started in two runs: {AGAIN}"
        );
    }
    let hosted = [
        run_started(1, 0, 1, 1),
        worker_started(1, (1, 2, 2), "worker-1", "Explore"),
        session_started(3, 2, (2, 2, 2), "cli", 1),
    ];
    let mut ledger = ledger_of(&hosted);
    assert!(
        !ledger.clone().step_back(&group(1), &none),
        "the session 2 stands: {AGAIN}"
    );
    let mut part = Group::of(run_id(2));
    part.runs.clear();
    part.sessions.insert(session_id(2));
    ledger.forget(&part);
    let folded = ledger.clone();
    assert!(ledger.step_back(&group(1), &none), "{AGAIN}");
    take(&mut ledger, &hosted[..2]);
    assert_eq!(ledger, folded, "{AGAIN}");
}

/// What a writer has not taken yet of an agent of the group in a session outside it stays: nothing
/// gives it again.
#[test]
fn a_writer_loses_nothing_of_a_session_outside_the_group() {
    let texts = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        session_started(3, 2, (1, 1, 1), "cli", 1),
        session_started(4, 2, (1, 1, 2), "cli", 1),
        decided(5, 3, (1, 1, 2), Level::Shadow, Tier::Fast),
    ];
    let mut ledger = Ledger::new();
    ledger.take_fresh();
    take(&mut ledger, &texts);
    let mut run = Group::of(run_id(1));
    run.agents.insert(agent_id(1));
    let mut expected = ledger.clone();
    assert!(ledger.step_back(&run, &BTreeSet::new()), "{AGAIN}");
    take(&mut ledger, &texts[..2]);
    assert_eq!(ledger, expected, "{AGAIN}");
    assert_eq!(ledger.take_fresh(), expected.take_fresh(), "{AGAIN}");
}

/// A writer is given a worker that waits in a session of the group and started outside it, in another
/// run or in the run of a session that is taken alone, though its start does not come again: where
/// the writer had not taken it yet, and where its decision, which the writer took, is gone.
#[test]
fn a_writer_is_given_a_worker_of_the_group_that_started_outside_it() {
    let texts = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        session_started(3, 2, (1, 1, 1), "cli", 1),
        run_started(4, 0, 2, 1),
        worker_started(5, (2, 1, 1), "worker-1", "Explore"),
    ];
    let decision = [worker_decided(6, 6, (1, 1), "worker-1", Tier::Fast)];
    let mut session = Group::of(run_id(1));
    session.sessions.insert(session_id(1));
    let mut run = session.clone();
    run.agents.insert(agent_id(1));
    session.runs.clear();
    let every = ledger_of(&texts).take_fresh().pending;
    assert_eq!(every.len(), 2, "the session and its worker wait");
    for (group, again) in [(run, &texts[..3]), (session, &texts[2..3])] {
        for decided in [false, true] {
            let mut ledger = Ledger::new();
            ledger.take_fresh();
            take(&mut ledger, &texts);
            let expected = ledger.clone();
            if decided {
                take(&mut ledger, &decision);
                ledger.take_fresh();
            }
            assert!(ledger.step_back(&group, &BTreeSet::new()), "{AGAIN}");
            take(&mut ledger, again);
            assert_eq!(ledger, expected, "{AGAIN}");
            assert_eq!(ledger.take_fresh().pending, every, "{AGAIN}");
        }
    }
}

/// A worker that one of its starts places in the session that hosts it, and an earlier one, which
/// stands, in none, waits in that session by the start that does not stand. It does so after a fold
/// of the session as a part, and it goes with its own group.
#[test]
fn a_worker_waits_by_each_of_its_starts() {
    let hosted = worker_started(5, (1, 1, 1), "worker-1", "Explore");
    let bare = agent_started(2, 1, 1, 1, None).replace(
        &agent_id(1).to_string(),
        &worker_of(1, "worker-1").to_string(),
    );
    let ledger = ledger_of(&[bare.clone(), hosted.clone()]);
    assert_eq!(
        ledger.agent(worker_of(1, "worker-1")).map(|of| of.host),
        Some(None),
        "the start that names no session stands"
    );
    let mut session = Group::of(run_id(1));
    session.runs.clear();
    session.sessions.insert(session_id(1));
    let mut folded = ledger.clone();
    folded.forget(&session);
    assert_eq!(folded, ledger, "{AGAIN}");
    let mut rest = group(1);
    rest.sessions.clear();
    folded.forget(&rest);
    assert_eq!(folded, Ledger::new(), "{AGAIN}");
}

/// A drawn text: its event, what it says, its second, the run, the agent and the session it names,
/// and what else it says.
type Drawn = (u8, u8, u64, (u8, u8, u8), u8);

proptest! {
    /// Drawn texts of a few events, each of which comes again and again as a start, a decision or a
    /// kind that the ledger does not read, in drawn batches, with a fold of a run between two of
    /// them: after each batch the ledger is that of a rebuild.
    #[test]
    fn drawn_texts_leave_what_a_rebuild_gives(
        drawn in proptest::collection::vec(
            (1..9_u8, 0..8_u8, 0..40_u64, (1..4_u8, 1..4_u8, 1..5_u8), 1..4_u8),
            1..50,
        ),
        size in 1..5_usize,
        named in any::<bool>(),
        one_run in proptest::bool::weighted(0.7),
    ) {
        let text = |(step, (id, says, second, of, other)): (usize, &Drawn)| {
            let second = 200 + second - 2 * u64::try_from(step).expect("few texts");
            let (run, agent, session) = *of;
            // An agent is made for one run, but for a harness that breaks that.
            let run = if one_run { agent } else { run };
            let of = (run, agent, session);
            let tier = if *other == 1 { Tier::Fast } else { Tier::Deep };
            let name = format!("worker-{other}");
            match says {
                0 => run_started(*id, second, run, *other),
                1 => agent_started(*id, second, run, agent, None),
                2 | 3 => session_started(*id, second, of, "cli", *other),
                4 => decided(*id, second, of, Level::Shadow, tier),
                5 => worker_started(second, of, &name, "Explore"),
                6 => worker_decided(*id, second, (run, session), &name, tier),
                _ => run_ended(*id, second, run),
            }
        };
        let texts: Vec<String> = drawn.iter().enumerate().map(text).collect();
        let (mut store, mut kept) = (store(), followers(named));
        for (batch, texts) in texts.chunks(size).enumerate() {
            append(&mut store, texts.to_vec());
            kept.catch_up(&store.reader()).expect("the store in memory reads");
            as_rebuilt(&kept, &[], &store.reader(), &format!("after the batch {batch}"));
        }
    }
}

/// The role that a harness reports of an agent.
fn reported(name: &str) -> AgentRole {
    AgentRole::Reported {
        name: ReportedName::from_reported(name).expect("a reported name of the tests"),
    }
}

/// The hook and the transcript of a session both give its start and that of its worker. The second
/// text of either reads nothing but the page of the catch-up, in a session that is decided as in one
/// that waits, whatever it says of the role, the harness and the workspace, and leaves the ledger
/// of a rebuild.
#[test]
fn a_start_that_a_second_source_gives_reads_no_group() {
    let one = (1, 1, 1);
    let starts = |role: &str, harness: &str, workspace| {
        [
            agent_started(2, 1, 1, 1, Some(reported(role))),
            session_started(3, 2, one, harness, workspace),
            worker_started(5, one, "worker-1", role),
        ]
    };
    let decision = [
        decided(4, 3, one, Level::Shadow, Tier::Fast),
        worker_decided(6, 6, (1, 1), "worker-1", Tier::Fast),
    ];
    for decisions in [&decision[..], &decision[..1], &[]] {
        let mut log = vec![run_started(1, 0, 1, 1)];
        log.extend(starts("Explore", "cli", 1));
        log.extend_from_slice(decisions);
        let mut store = store_of(&log);
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        let forms = [starts("Explore", "cli", 1), starts("Plan", "other", 2)];
        for (step, text) in (1..).zip(forms.iter().flatten()) {
            let text = serde_json::from_str(text).expect("a text of the log is JSON");
            append(&mut store, vec![before_all(&text, step)]);
            let bounded = Bounded {
                reader: &reader,
                groups: &[],
            };
            kept.catch_up(&bounded)
                .unwrap_or_else(|error| panic!("{text}: {error}: look at {AGAIN}"));
            as_rebuilt(&kept, &[], &reader, &text.to_string());
        }
    }
}

/// A decision of a session comes again as a start of that session, and the start as a decision: each
/// is then one more or one less of what the ledger holds of the session, and no second text of the
/// start, though the ids that it holds of the session are as many as before.
#[test]
fn a_decision_that_comes_again_as_a_start_is_no_second_text_of_the_start() {
    let one = (1, 1, 1);
    let log = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        session_started(3, 5, one, "cli", 1),
        decided(4, 6, one, Level::Shadow, Tier::Fast),
    ];
    let turned = [
        session_started(4, 6, one, "other", 2),
        decided(3, 5, one, Level::Shadow, Tier::Deep),
    ];
    for turned in turned {
        let mut store = store_of(&log);
        let reader = store.reader();
        let mut kept = followers(true);
        kept.catch_up(&reader).expect("the store in memory reads");
        let text = serde_json::from_str(&turned).expect("a text of the log is JSON");
        append(&mut store, vec![before_all(&text, 1)]);
        kept.catch_up(&reader).expect("the store in memory reads");
        as_rebuilt(&kept, &[], &reader, &turned);
    }
}

/// A session starts with the worker that it hosts as its own agent, which no adapter gives, and the
/// start of that agent comes again as one with sessions of its own: the session waits on by its own
/// start.
#[test]
fn a_session_that_hosts_its_own_agent_waits_on_as_the_agent_is_hosted_no_more() {
    let one = (1, 1, 1);
    let worker = worker_of(1, "worker-1").to_string();
    let hosted = worker_started(5, one, "worker-1", "Explore");
    let log = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, None),
        session_started(3, 2, one, "cli", 1).replace(&agent_id(1).to_string(), &worker),
        hosted.clone(),
    ];
    let mut store = store_of(&log);
    let reader = store.reader();
    let mut kept = followers(true);
    kept.catch_up(&reader).expect("the store in memory reads");
    let apart = hosted.replace("\"in_session\"", "\"own_session\"");
    assert_ne!(apart, hosted, "the worker is hosted in its session");
    let text = serde_json::from_str(&apart).expect("a text of the log is JSON");
    append(&mut store, vec![before_all(&text, 1)]);
    kept.catch_up(&reader).expect("the store in memory reads");
    as_rebuilt(&kept, &[], &reader, "the agent has sessions of its own");
    let ledger = kept.get::<Ledger>().expect("the ledger is followed");
    assert_eq!(ledger.pending().len(), 1, "the session waits: {AGAIN}");
}

/// A writer that took what waits is given again what waits by a start that comes again, with what
/// the new text says: the agent's own session and the worker by the start of the session, each of
/// the two by its own start, and nothing of another session.
#[test]
fn a_writer_is_given_again_what_waits_by_a_start_that_comes_again() {
    let one = (1, 1, 1);
    let log = [
        run_started(1, 0, 1, 1),
        agent_started(2, 1, 1, 1, Some(reported("Explore"))),
        session_started(3, 2, one, "cli", 1),
        worker_started(5, one, "worker-1", "Explore"),
        run_started(11, 0, 2, 1),
        agent_started(12, 1, 2, 2, None),
        session_started(13, 2, (2, 2, 2), "cli", 1),
    ];
    let worker = worker_of(1, "worker-1");
    let again = [
        (
            agent_started(2, 1, 1, 1, Some(reported("Plan"))),
            vec![agent_id(1)],
        ),
        (worker_started(5, one, "worker-1", "Plan"), vec![worker]),
        (
            session_started(3, 2, one, "other", 2),
            vec![agent_id(1), worker],
        ),
    ];
    for (text, mut waits) in again {
        let mut ledger = ledger_of(&log);
        assert_eq!(ledger.take_fresh().pending.len(), 3);
        assert_eq!(ledger.take_fresh().pending, []);
        let store = store_of(core::slice::from_ref(&text));
        let id = serde_json::from_str::<Value>(&text).expect("JSON")["id"].clone();
        let id = id.as_str().and_then(|id| id.parse().ok()).expect("an id");
        let event = (store.reader().get(id)).expect("the store in memory reads");
        let same = Before::new(BTreeSet::new(), None);
        assert!(
            ledger.takes_again(&event.expect("the event is held"), &same),
            "{AGAIN}"
        );
        let after: Vec<String> = (log.iter())
            .map(|other| {
                let of: Value = serde_json::from_str(other).expect("JSON");
                if of["id"] == json!(id) {
                    text.clone()
                } else {
                    other.clone()
                }
            })
            .collect();
        assert_eq!(ledger, ledger_of(&after), "{AGAIN}");
        waits.sort_unstable();
        let mut given = ledger.take_fresh().pending;
        let every = ledger_of(&after).take_fresh().pending;
        assert!(given.iter().all(|facts| every.contains(facts)), "{AGAIN}");
        given.sort_unstable_by_key(|facts| facts.agent);
        let given: Vec<_> = given.iter().map(|facts| facts.agent).collect();
        assert_eq!(given, waits, "{text}: look at {AGAIN}");
    }
}
