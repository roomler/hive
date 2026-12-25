//! What a bring-back reads before the lock of the projections, and what may come between that read
//! and the lock (`fold/before.rs`).

use core::num::NonZeroUsize;
use core::time::Duration;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, TryLockError, mpsc};

use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, Earlier, Entry, Page, Position, ReadError, Reader, Scope, StoreError,
    StoreId, Stored,
};
use hive_store::log::fold::{Key, Parted as _};
use hive_store::log::follow::Followers;
use hive_store::log::writer::Log;
use hive_store::sqlite::SqliteStore;
use hive_testkit::nightly::week::Week;
use serde_json::Value;
use uuid::Uuid;

use super::super::super::{Hub, Request, Served, Writes, lock, read_own, tree_of};
use super::super::before::Before;
use super::super::line::THREAD;
use super::{
    Asked, Bench, DAY_MS, PORT, Stamp, after, answered, asked, ends_of, folded, latest, logs, post,
    same, session_of_the_week, sessions_of, targets, texts, tick, unended_of,
};
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::stamp::STAMP;
use hive_api::contract::door::Token;
use hive_core::clock::Clock as _;
use hive_core::time::Timestamp;

/// What a test puts between the first read of a bring-back and the lock of the projections.
type Between = Box<dyn FnOnce() + Send>;

/// The log as the jobs of a hub read it for a bring-back, which counts the events that it gave.
struct Watched {
    log: Arc<dyn Reader + Send + Sync>,
    projections: Arc<Mutex<Followers>>,
    noted: Arc<Noted>,
}

/// What a [`Watched`] noted.
#[derive(Default)]
pub(super) struct Noted {
    /// The events that a job of the writer read, and no thread of a line (`fold/line.rs`).
    pub(super) by_jobs: AtomicUsize,
    /// The events that it gave while nobody held the projections.
    free: AtomicUsize,
    /// Those that it gave under the lock of the projections.
    under: AtomicUsize,
    /// Whether every read of events fails.
    pub(super) fails: AtomicBool,
    /// Whether the next read of events by a job of the writer fails.
    pub(super) fails_a_job: AtomicBool,
    /// What runs once, after the first read that nobody held the projections in.
    between: Mutex<Option<Between>>,
}

impl Noted {
    /// Has the jobs of `hub` read the log for a bring-back through a [`Watched`] from now on.
    pub(super) fn of(hub: &mut Hub<SqliteStore>) -> Arc<Self> {
        let noted = Arc::<Self>::default();
        let projections = Arc::clone(&hub.followers);
        let fold = hub.fold.as_mut().expect("the hub folds");
        fold.log = Arc::new(Watched {
            log: Arc::clone(&fold.log),
            projections,
            noted: Arc::clone(&noted),
        });
        noted
    }

    /// The events read with no lock, and those read under the lock of the projections.
    pub(super) fn read(&self) -> (usize, usize) {
        (
            self.free.load(Ordering::SeqCst),
            self.under.load(Ordering::SeqCst),
        )
    }
}

/// Whether what another thread holds is let go, within the most that a test waits for one.
fn ends(is_held: impl Fn() -> bool) -> bool {
    let (_never, pause) = mpsc::channel::<()>();
    (0..30_000).any(|_| {
        let _ = pause.recv_timeout(Duration::from_millis(1));
        !is_held()
    })
}

impl Reader for Watched {
    fn store(&self) -> StoreId {
        self.log.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let is_a_job = std::thread::current().name() != Some(THREAD);
        if self.noted.fails.load(Ordering::SeqCst)
            || is_a_job && self.noted.fails_a_job.swap(false, Ordering::SeqCst)
        {
            return Err(ReadError::Store(StoreError::new("the disk failed")));
        }
        let page = self.log.read(scope, after, limit)?;
        if is_a_job {
            (self.noted.by_jobs).fetch_add(page.entries.len(), Ordering::SeqCst);
        }
        // Whoever holds the lock here is this job: nothing else runs beside it in these tests. A thread of a line
        // reads beside the thread of the test, which has the lock for moments, and its own hold would not end here.
        let is_held = || matches!(self.projections.try_lock(), Err(TryLockError::WouldBlock));
        let held = is_held() && (is_a_job || !ends(is_held));
        if held {
            (self.noted.under).fetch_add(page.entries.len(), Ordering::SeqCst);
        } else {
            (self.noted.free).fetch_add(page.entries.len(), Ordering::SeqCst);
            let between = lock(&self.noted.between).take();
            if let Some(between) = between {
                between();
            }
        }
        Ok(page)
    }

    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        self.log.ids_of(scope, until, page)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.log.earlier(id, before)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.log.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.log.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.log.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.log.run_named(project, name)
    }
}

/// `count` events of the session of `text`, an event of the log, of a kind that this build does not
/// know, with ids of their own.
pub(super) fn more_of(text: &str, count: usize) -> Vec<String> {
    let mut event: Value = serde_json::from_str(text).expect("an event");
    event["kind"] = Value::String("later.thing".to_owned());
    (0..count)
        .map(|n| {
            event["id"] = Value::String(format!("01b90000-0000-7000-8ffd-{n:012}"));
            event.to_string()
        })
        .collect()
}

/// The hooks of a step of the week at scale 1, as a shim posts them, each with its stamp.
pub(super) fn of_the_step(step: u32) -> Vec<(Stamp, String)> {
    (Week::at(1).step(step).into_iter())
        .map(|hook| {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            (stamp, hook.input)
        })
        .collect()
}

/// The first text of the log of `hub` of the kind `kind`.
pub(super) fn first_of(hub: &Hub<SqliteStore>, kind: &str) -> String {
    let kind = format!("\"kind\":\"{kind}\"");
    (texts(hub).into_iter())
        .find(|text| text.contains(&kind))
        .expect("the log holds an event of the kind")
}

/// A late hook of a folded session reads the events of its group before the job takes the lock of
/// the projections, and under the lock no event, however long the session, and of the rows as many
/// reads as for a short one: every request that needs the projections waits for that lock.
#[test]
fn what_a_bring_back_reads_under_the_lock_does_not_grow_with_the_session() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let more = 2_000;
    let mut read = Vec::new();
    for count in [0, more] {
        let mut bench = Bench::new("fold-before", first.at);
        let rows = Asked::default();
        let reading = bench.counting(&rows);
        let mut hub = bench.hub_reading(reading);
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let turn = first_of(&hub, "turn.started");
        hub.grow(more_of(&turn, count))
            .expect("the log takes more events of the session");
        bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
        tick(&mut hub);
        assert!(folded(&hub) > 0, "the session folded");
        let noted = Noted::of(&mut hub);
        let _ = (rows.keys(), rows.marks());
        let late = Stamp {
            at: bench.clock.now(),
            seed: [5; 16],
        };
        let (_, input) = (hooks.iter())
            .find(|(_, input)| input.contains("UserPromptSubmit"))
            .unwrap_or(&hooks[1]);
        post(&bench, &mut hub, &late, input);
        assert!(
            !sessions_of(tree_of(&hub.projections())).is_empty(),
            "the group stands in memory again"
        );
        let (free, under) = noted.read();
        read.push((free, under, rows.keys().len(), rows.marks().len()));
    }
    let (short, long) = (read[0], read[1]);
    assert!(
        short.0 > 0 && long.0 >= short.0 + more,
        "the events are read before the lock: {read:?}"
    );
    assert_eq!(
        (short.1, long.1),
        (0, 0),
        "no event is read under the lock of the projections: {read:?} (Before::read_for in crates/hive/src/daemon/hub/fold/before.rs)"
    );
    assert_eq!(
        (short.2, short.3),
        (long.2, long.3),
        "the reads of the rows do not grow with the session: {read:?}"
    );
}

/// The parts of a group, which come back with it, and the group with a record that the events of a
/// part name, which comes back before the part, are read before the lock as well, whichever of its
/// runs and sessions brings the group back: ep-7, whose run has parts, folds whole.
#[test]
fn the_parts_of_a_group_and_the_group_of_a_part_are_read_before_the_lock() {
    let (name, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("ep-7"))
        .expect("the log ep-7");
    let (ends, more) = ends_of(&log.texts, 0);
    log.texts.extend(more);
    let at = after(ends, 2 * DAY_MS);
    let mut bench = Bench::new("fold-before-parts", at);
    bench.append(&log.texts);
    let hub = bench.hub(false);
    let (run, sessions) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let run = (tree.runs().into_iter())
            .max_by_key(|run| tree.agents(run.id).len())
            .expect("a run");
        (run.id, sessions_of(tree))
    };
    bench.back(hub);
    assert!(sessions.len() > 1, "{name}: the run has parts");
    let (first, last) = (sessions[0], sessions[sessions.len() - 1]);
    for key in [Key::Run(run), Key::Session(first), Key::Session(last)] {
        let mut bench = Bench::new("fold-before-part", at);
        bench.append(&log.texts);
        let mut hub = bench.hub(true);
        tick(&mut hub);
        let left = sessions_of(tree_of(&hub.projections()));
        assert!(
            sessions.iter().all(|session| !left.contains(session)),
            "{name}: the run folded"
        );
        let noted = Noted::of(&mut hub);
        let back = hub.back().expect("the hub folds");
        let viewed = Arc::clone(&hub.viewed);
        let Writes::Own(store) = &mut hub.writes else {
            panic!("the hub writes its store");
        };
        back.bring(
            &mut lock(&viewed),
            store,
            read_own,
            core::slice::from_ref(&key),
        )
        .expect("the group comes back");
        let back = sessions_of(tree_of(&hub.projections()));
        assert!(
            sessions.iter().all(|session| back.contains(session)),
            "{name}: {key:?} brings every part back"
        );
        let (free, under) = noted.read();
        assert!(free > 0, "{name}: {key:?}: the events are read");
        assert_eq!(
            under, 0,
            "{name}: {key:?}: no event is read under the lock (Before::missing in crates/hive/src/daemon/hub/fold/before.rs)"
        );
    }
}

/// A group that an event of the group names is read before the lock as well, since it may come back
/// with that group. Here a part wrote an event of the first session that names the run and the agent
/// of the second, after both folded, and the hub has not taken it yet.
#[test]
fn a_group_that_an_event_names_is_read_before_the_lock() {
    let (hooks, others) = (of_the_step(0), of_the_step(1));
    let mut bench = Bench::new("fold-before-named", hooks[0].0.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in hooks.iter().chain(&others) {
        post(&bench, &mut hub, stamp, input);
    }
    let all = sessions_of(tree_of(&hub.projections()));
    let starts: Vec<Value> = (texts(&hub).into_iter())
        .map(|text| serde_json::from_str(&text).expect("an event"))
        .filter(|event: &Value| event["kind"] == "session.started")
        .collect();
    let (first, other) = (&starts[0], starts.last().expect("a start"));
    assert_ne!(first["session"], other["session"], "two sessions");
    // The first tick closes the runs, and the second is past the hold.
    for days in [1, 2] {
        bench.clock.set(after(bench.clock.now(), days * DAY_MS));
        tick(&mut hub);
    }
    assert_eq!(folded(&hub), 2, "each session folded in a group of its own");
    let mut names: Value =
        serde_json::from_str(&more_of(&first.to_string(), 1).remove(0)).expect("an event");
    names["run"] = other["run"].clone();
    names["agent"] = other["agent"].clone();
    let kept = hub
        .write(Box::new(move |writing| {
            writing.writer().append(vec![names.to_string()]).map(drop)
        }))
        .expect("the job of the part is taken")
        .kept_now();
    let of_both: usize = [first, other]
        .into_iter()
        .flat_map(|event| {
            let run = serde_json::from_value(event["run"].clone()).expect("a run");
            let session = serde_json::from_value(event["session"].clone()).expect("a session");
            [Scope::Run(run), Scope::Session(session)]
        })
        .map(|scope| events_in(&hub.reader, scope).len())
        .sum();
    let noted = Noted::of(&mut hub);
    let late = Stamp {
        at: bench.clock.now(),
        seed: [5; 16],
    };
    let (_, input) = (hooks.iter())
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .unwrap_or(&hooks[1]);
    post(&bench, &mut hub, &late, input);
    let (free, under) = noted.read();
    assert!(
        free >= of_both,
        "the events of both groups are read before the lock: {free} of {of_both}"
    );
    assert_eq!(under, 0, "no event is read under the lock");
    hub.written(kept).expect("the hub takes the event");
    assert_eq!(
        sessions_of(tree_of(&hub.projections())),
        all,
        "both groups stand in memory again"
    );
}

/// What comes between the first read of a bring-back and the lock of the projections.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Comes {
    /// The hub takes an event of the session that an earlier job wrote, whose net brings the group
    /// back.
    AnEvent,
    /// The hub takes the start of a second session of the run of the group, which an earlier job
    /// wrote, whose net brings the group back.
    ASecondSession,
    /// Nothing: the event that an earlier job wrote stands in the log, past where the projections
    /// stand, and the hub takes it once the hook is answered.
    NothingYet,
    /// The hub folds another group out of the projections, and so nothing brings the group back
    /// but the job.
    AFold,
}

/// Has `hub` take the hook `input` with the stamp `stamp`, with the lock of the hub free while the
/// writer runs its job.
pub(super) fn post_beside(hub: &Mutex<Hub<SqliteStore>>, stamp: &Stamp, input: &str) {
    let host = format!("127.0.0.1:{PORT}");
    let bearer = format!("Bearer {}", Token::from_bytes([7; 32]).as_str());
    let text = stamp.text();
    let served = lock(hub).serve(&Request {
        method: "POST",
        path: "/hooks/claude-code",
        query: "",
        headers: &[
            ("Host", host.as_str()),
            ("Authorization", bearer.as_str()),
            (STAMP, text.as_str()),
        ],
        body: input.as_bytes(),
    });
    let Served::Waits(waiting) = served else {
        panic!("the hook waits for its job");
    };
    let kept = waiting.kept_now();
    let answer = lock(hub).answer_kept(kept);
    assert_eq!(answer.status, 200, "the hook is taken");
}

/// Whatever comes between the read of a bring-back and the lock of the projections, the log takes
/// what a hub that never folded takes of the same inputs, every answer is the same, no event is
/// read under the lock, and no group stands both in memory and in the rows.
fn a_bring_back_raced_by(comes: Comes) {
    let (hooks, others) = (of_the_step(0), of_the_step(1));
    let first = hooks[0].0.at;
    let hours = |hours: i64| after(first, hours * 3_600_000);
    let (mut logs, mut answers) = (Vec::new(), Vec::new());
    let mut targets = Vec::new();
    for folds in [false, true] {
        let mut bench = Bench::new("fold-raced", first);
        let mut hub = bench.hub(folds);
        let running = hub
            .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
            .expect("the writer of the store starts");
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let of_the_group = sessions_of(tree_of(&hub.projections()));
        // Another session, twelve hours later, which stands as the first folds.
        for (stamp, input) in &others {
            let later = Stamp {
                at: after(stamp.at, 12 * 3_600_000),
                ..*stamp
            };
            post(&bench, &mut hub, &later, input);
        }
        let all = sessions_of(tree_of(&hub.projections()));
        assert!(all.len() > of_the_group.len(), "two sessions stand");
        bench.clock.set(hours(2));
        tick(&mut hub);
        bench.clock.set(hours(15));
        tick(&mut hub);
        bench.clock.set(hours(28));
        tick(&mut hub);
        if folds {
            let stands = sessions_of(tree_of(&hub.projections()));
            assert_eq!(
                stands.len(),
                all.len() - of_the_group.len(),
                "{comes:?}: the first session folded, and the second stands"
            );
        }
        // Past the hold of the second session too, which no tick folds yet, where a fold comes. The
        // others come before the hub folds on its own again: the late hook repeats a prompt of a
        // session that ended, so a fold takes the group that came back at once.
        bench.clock.set(match comes {
            Comes::AFold => hours(60),
            Comes::AnEvent | Comes::ASecondSession | Comes::NothingYet => after(hours(28), 60_000),
        });
        let run = {
            let started: Value =
                serde_json::from_str(&first_of(&hub, "run.started")).expect("an event");
            serde_json::from_value::<RunId>(started["run"].clone()).expect("the run of the group")
        };
        let written = match comes {
            Comes::AFold => None,
            Comes::AnEvent | Comes::NothingYet => {
                Some(more_of(&first_of(&hub, "turn.started"), 1).remove(0))
            }
            Comes::ASecondSession => {
                let mut start: Value =
                    serde_json::from_str(&first_of(&hub, "session.started")).expect("an event");
                start["id"] = Value::String("01b90000-0000-7000-8ffc-000000000001".to_owned());
                start["session"] = Value::String("01b90000-0000-7000-8ffb-000000000001".to_owned());
                start["at"] = serde_json::to_value(bench.clock.now()).expect("a time");
                Some(start.to_string())
            }
        };
        let mut kept = written.map(|text| {
            hub.write(Box::new(move |writing| {
                writing.writer().append(vec![text]).map(drop)
            }))
            .expect("the job of the part is taken")
            .kept_now()
        });
        // The search of the round is made, and the next step of the fold takes the second session.
        let search = (folds && comes == Comes::AFold)
            .then(|| hub.fold_ended().expect("the fold searches").kept_now());
        assert!(search.is_none_or(|kept| kept.0.is_ok()), "the search ends");
        let noted = folds.then(|| Noted::of(&mut hub));
        let hub = Arc::new(Mutex::new(hub));
        let late = Stamp {
            at: bench.clock.now(),
            seed: [5; 16],
        };
        let (_, input) = (hooks.iter())
            .find(|(_, input)| input.contains("UserPromptSubmit"))
            .unwrap_or(&hooks[1]);
        let mut now: Option<Between> = match comes {
            Comes::NothingYet => None,
            Comes::AnEvent | Comes::ASecondSession => {
                let (hub, kept) = (Arc::clone(&hub), kept.take().expect("the part wrote"));
                Some(Box::new(move || {
                    lock(&hub).written(kept).expect("the hub takes the event");
                }))
            }
            Comes::AFold => {
                let hub = Arc::clone(&hub);
                Some(Box::new(move || {
                    let mut hub = lock(&hub);
                    let _ = hub.fold_ended();
                    if folds {
                        assert!(
                            sessions_of(tree_of(&hub.projections())).is_empty(),
                            "the second session folds between the read and the lock"
                        );
                    }
                }))
            }
        };
        match &noted {
            Some(noted) => *lock(&noted.between) = now.take(),
            None => {
                if let Some(now) = now.take() {
                    now();
                }
            }
        }
        post_beside(&hub, &late, input);
        if let Some(noted) = &noted {
            assert!(
                lock(&noted.between).is_none(),
                "{comes:?}: it came after the first read"
            );
            let (free, under) = noted.read();
            assert!(free > 0, "{comes:?}: the events are read before the lock");
            assert_eq!(under, 0, "{comes:?}: no event is read under the lock");
        }
        let mut hub = Arc::into_inner(hub)
            .expect("the test holds the hub alone")
            .into_inner()
            .expect("the hub");
        if let Some(kept) = kept.take() {
            hub.written(kept).expect("the hub takes the event");
        }
        let stands = sessions_of(tree_of(&hub.projections()));
        assert!(
            of_the_group.iter().all(|session| stands.contains(session)),
            "{comes:?}: the group stands"
        );
        let (kept, rebuilt) = unended_of(&hub);
        assert_eq!(kept, rebuilt, "{comes:?}: the sessions with no end");
        if targets.is_empty() {
            targets = self::targets(&mut hub);
        }
        answers.push(answered(&mut hub, &targets));
        logs.push(texts(&hub));
        let store = running.stop().expect("the writer stops");
        if folds {
            use hive_store::contract::Store as _;
            use hive_store::log::fold::FoldedRead as _;
            let rows = store.reader();
            assert!(
                rows.found(&Key::Run(run))
                    .expect("the rows read")
                    .is_empty(),
                "{comes:?}: the rows of the group that came back are gone"
            );
            let writer = hub.viewed.lock().expect("the writer's tree");
            assert!(
                (of_the_group.iter()).all(|session| writer.tree.holds(&Key::Session(*session))),
                "{comes:?}: the writer's tree holds the group"
            );
        }
        bench.store = Some(store);
    }
    assert_eq!(
        logs[0], logs[1],
        "{comes:?}: the log is the same, folded or not"
    );
    same(
        &answers[1],
        &answers[0],
        &format!("{comes:?}: every answer"),
    );
}

#[test]
fn an_event_of_the_session_that_comes_between_the_read_and_the_lock_is_taken_once() {
    a_bring_back_raced_by(Comes::AnEvent);
    a_bring_back_raced_by(Comes::NothingYet);
}

#[test]
fn a_second_session_of_the_group_that_comes_between_the_read_and_the_lock_is_taken_once() {
    a_bring_back_raced_by(Comes::ASecondSession);
}

#[test]
fn a_fold_that_runs_between_the_read_and_the_lock_changes_no_answer() {
    a_bring_back_raced_by(Comes::AFold);
}

/// What was read before the lock is given as the log gives it, page by page, whatever the most
/// bytes that wait: the events that came again and the ids that left a session among them. What was
/// not read is asked of the log.
#[test]
fn what_was_read_before_the_lock_is_what_the_log_gives() {
    let hooks = session_of_the_week();
    let mut bench = Bench::new("fold-pages", hooks[0].0.at);
    let mut hub = bench.hub(false);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let turn = first_of(&hub, "turn.started");
    bench.back(hub);
    let more = more_of(&turn, 1_200);
    bench.append(&more);
    // An event of the first page comes again in the session, and another leaves it for a second.
    let other = Uuid::from_u128(0x01b9_0000_0000_7000_8ffb_0000_0000_0001);
    let earlier = |text: &String, session: Option<Uuid>| {
        let mut event: Value = serde_json::from_str(text).expect("an event");
        let at = after(latest(core::slice::from_ref(text)), -1_000);
        event["at"] = serde_json::to_value(at).expect("a time");
        if let Some(session) = session {
            event["session"] = Value::String(session.to_string());
        }
        event.to_string()
    };
    bench.append(&[earlier(&more[3], None), earlier(&more[4], Some(other))]);
    let reader = {
        use hive_store::contract::Store as _;
        bench.store.as_ref().expect("the store").reader()
    };
    let named: BTreeSet<Key> = {
        let mut named = BTreeSet::new();
        let page = NonZeroUsize::new(4_000).expect("a page");
        let page = reader.read(&Scope::All, None, page).expect("the log reads");
        for event in page.entries.iter().filter_map(Entry::event) {
            named.extend(event.stated.run.map(Key::Run));
            named.extend(event.stated.session.map(Key::Session));
        }
        named
    };
    assert!(named.len() >= 3, "a run and two sessions: {named:?}");
    let pages = |reader: &dyn Reader, key: &Key, limit: usize| -> Vec<String> {
        let scope = match key {
            Key::Run(run) => Scope::Run(*run),
            Key::Session(session) => Scope::Session(*session),
            other => panic!("{other:?} is no scope"),
        };
        let limit = NonZeroUsize::new(limit).expect("a page holds an event");
        let (mut pages, mut at) = (Vec::new(), None);
        loop {
            let page = (reader.read(&scope, at.as_ref(), limit)).expect("the log reads");
            pages.push(format!("{page:?}"));
            at = page.until.or(at);
            if !page.more {
                return pages;
            }
        }
    };
    let whole: Vec<Vec<String>> = (named.iter()).map(|key| pages(&reader, key, 512)).collect();
    let all = whole.concat().concat();
    assert!(all.contains("again: true"), "an event came again");
    assert!(all.contains("Left {"), "an id left a session");
    let small: Vec<Vec<String>> = (named.iter()).map(|key| pages(&reader, key, 100)).collect();
    for most in [0, 1, 200_000, usize::MAX] {
        let mut before = Before::at_most(most);
        for key in &named {
            before
                .read(&reader, key.clone())
                .expect("the log reads before the lock");
        }
        let over = before.over(&reader);
        for (n, key) in named.iter().enumerate() {
            assert_eq!(pages(&over, key, 512), whole[n], "{key:?}, {most} bytes");
            assert_eq!(
                pages(&over, key, 100),
                small[n],
                "{key:?} in smaller pages, {most} bytes"
            );
        }
    }
}

/// The events of `scope` as `reader` gives them, page by page.
fn events_in(reader: &dyn Reader, scope: Scope) -> Vec<Stored> {
    let page = NonZeroUsize::new(512).expect("a page holds an event");
    let (mut events, mut at) = (Vec::new(), None);
    loop {
        let page = (reader.read(&scope, at.as_ref(), page)).expect("the log reads");
        events.extend(page.entries.iter().filter_map(Entry::event).cloned());
        at = page.until.or(at);
        if !page.more {
            return events;
        }
    }
}

/// The bound on the texts that wait stops a read that would keep more of them, and no read of
/// events that wait already: where the events of a run reach the bound, those of its session are
/// read before the lock as well.
#[test]
fn the_bound_stops_no_read_of_events_that_wait_already() {
    let hooks = session_of_the_week();
    let mut bench = Bench::new("fold-bound", hooks[0].0.at);
    let mut hub = bench.hub(false);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let turn = first_of(&hub, "turn.started");
    let projections = Arc::clone(&hub.followers);
    bench.back(hub);
    bench.append(&more_of(&turn, 1_200));
    let log = {
        use hive_store::contract::Store as _;
        bench.store.as_ref().expect("the store").reader()
    };
    let noted = Arc::<Noted>::default();
    let log = Watched {
        log: Arc::new(log),
        projections,
        noted: Arc::clone(&noted),
    };
    let (run, session) = (events_in(&log, Scope::All).iter())
        .find_map(|event| event.stated.run.zip(event.stated.session))
        .expect("an event of a run and a session");
    let of_the_run = events_in(&log, Scope::Run(run));
    let of_the_session = events_in(&log, Scope::Session(session));
    assert!(of_the_session.len() > 1_200, "{}", of_the_session.len());
    let bytes = (of_the_run.iter())
        .map(|event| event.text.get().len())
        .sum();
    let asked = |most: usize| {
        let mut before = Before::at_most(most);
        for scope in [Key::Run(run), Key::Session(session)] {
            (before.read(&log, scope)).expect("the log reads before the lock");
        }
        let read = noted.read().0;
        let given = events_in(&before.over(&log), Scope::Session(session));
        assert_eq!(given.len(), of_the_session.len(), "{most} bytes");
        noted.read().0 - read
    };
    assert_eq!(asked(bytes), 0, "every event waits already");
    assert_eq!(asked(0), of_the_session.len(), "no event may wait");
}

/// A read before the lock that fails keeps the hook out alone: the projections stand as they stood,
/// where a read that failed under the lock left them to a rebuild from the whole log, and the hook
/// is taken once the store reads again.
#[test]
fn a_read_before_the_lock_that_fails_leaves_the_projections_as_they_stand() {
    let hooks = session_of_the_week();
    let mut bench = Bench::new("fold-unread", hooks[0].0.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    assert!(folded(&hub) > 0, "the session folded");
    let noted = Noted::of(&mut hub);
    noted.fails.store(true, Ordering::SeqCst);
    let (_, input) = (hooks.iter())
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .unwrap_or(&hooks[1]);
    let late = Stamp {
        at: bench.clock.now(),
        seed: [5; 16],
    };
    let stood = hub.projections().at().copied();
    assert!(stood.is_some(), "the projections stand");
    let text = late.text();
    let (status, body) = asked(
        &mut hub,
        "POST",
        "/hooks/claude-code",
        &[(STAMP, text.as_str())],
        input.as_bytes(),
    );
    assert_eq!(status, 500, "the hook is kept out: {body}");
    assert_eq!(
        hub.projections().at().copied(),
        stood,
        "the projections stand as they stood"
    );
    noted.fails.store(false, Ordering::SeqCst);
    post(&bench, &mut hub, &late, input);
    assert!(
        !sessions_of(tree_of(&hub.projections())).is_empty(),
        "the group stands in memory again"
    );
}
