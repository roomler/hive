//! The tests of the record of the hooks taken: every input of every case of the fake harness
//! taken again, in both orders of its arrival, a take cut before its commit, the position of a take
//! that changed nothing, and the record across a restart, as it forgets, under a clock that steps
//! either way, in full files, with a file that a rewrite left, and against a store put back from a
//! copy.

use std::collections::BTreeSet;
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::time::Duration;
use hive_store::contract::{
    Counts, MemoryStore, Position, Reader, Scope, Store as _, StoreError, StoreId,
};
use hive_testkit::fake::claude::case::{Beat, Case, Fired, Order, Run, Start};
use hive_testkit::runner::home::Home;
use uuid::Uuid;

use super::*;
use crate::daemon::hub::testing::{Hubbed, hub_with};
use crate::daemon::hub::{Given, Hub};
use crate::daemon::keep::{Busy, Keeper};
use crate::daemon::spool::{self, BOUND};
use crate::daemon::stamp::{SEED_BYTES, STAMP};

/// The time of the first point of a case, in milliseconds since the epoch.
const T0: i64 = 1_893_484_800_000;

/// The milliseconds between the stamps of two points of a case.
const STEP: i64 = 10;

/// The stamp of the `n`-th point that the harness fired in a case: its time, and a seed that no
/// other point of the case bears.
fn stamp(n: u16) -> Stamp {
    let [high, low] = n.to_be_bytes();
    let mut seed = [low; SEED_BYTES];
    seed[0] = high;
    seed[1] = 0xa5;
    Stamp {
        at: Timestamp::from_unix_millis(T0 + i64::from(n) * STEP).expect("a time"),
        seed,
    }
}

/// The points of `case` in the order in which they arrive in `order`, each with the stamp that its
/// shim drew. The shims of points that the harness fires side by side start in the order in which
/// it fired them, so their stamps keep that order whatever the order of arrival.
fn stamped(case: Case, order: Order) -> Vec<(Stamp, Fired)> {
    played("s-taken", case, order, 0)
}

/// The run of the fake harness in the session `session` whose points arrive in `order`.
fn run_of(session: &str, order: Order) -> Run {
    let mut run = Run::at(session, Start::New, false, "/work/shop", "/config");
    run.order = order;
    run
}

/// The points of `case` in the session `session`, as [`stamped`] gives them, with the stamps after
/// the first `before`. Each beat of the kit is named, so that one that a later kit adds is not
/// passed over before these tests say what it fires.
fn played(session: &str, case: Case, order: Order, before: u16) -> Vec<(Stamp, Fired)> {
    let mut fired_so_far = before;
    let mut points = Vec::new();
    for beat in case.beats(&run_of(session, order)) {
        let (fired, arrival) = match beat {
            Beat::Fire(fired) => (vec![fired], vec![0]),
            Beat::Together { fired, arrival } => (fired, arrival),
            Beat::Status { .. } | Beat::Trust | Beat::Gone | Beat::Teardown => continue,
        };
        let beat: Vec<(Stamp, Fired)> = fired
            .into_iter()
            .map(|fired| {
                fired_so_far += 1;
                (stamp(fired_so_far), fired)
            })
            .collect();
        points.extend(
            arrival
                .iter()
                .map(|at| beat.get(*at).cloned().expect("a point of the beat")),
        );
    }
    points
}

/// The plays of these tests pass over no point of the fake harness: in every case and in both
/// orders, they give every point that the kit says arrives, in the order of its arrival, and the
/// stamps of a beat stand in the order in which the harness fired its points.
#[test]
fn the_plays_of_these_tests_give_every_point_of_every_case_as_it_arrives() {
    for case in Case::all() {
        for order in [Order::Harness, Order::Reversed] {
            let beats = case.beats(&run_of("s-taken", order));
            let arriving: Vec<&Fired> = beats.iter().flat_map(Beat::arriving).collect();
            let points = stamped(case, order);
            let played: Vec<&Fired> = points.iter().map(|(_, fired)| fired).collect();
            assert_eq!(played, arriving, "{} in the order {order:?}", case.name());
            let mut seen = 0_u16;
            for beat in &beats {
                let fired = beat.fired();
                let first = seen + 1;
                seen += u16::try_from(fired.len()).expect("a beat of few points");
                for (n, point) in (first..=seen).zip(fired) {
                    assert!(
                        points.contains(&(stamp(n), point.clone())),
                        "{} in the order {order:?}: the point {n} that the harness fired, {}, bears its stamp",
                        case.name(),
                        point.point
                    );
                }
            }
            assert_eq!(usize::from(seen), points.len(), "{}", case.name());
        }
    }
}

fn hubbed() -> Hubbed {
    hub_with(7, |parts, token| {
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    })
}

/// An answer of the hub: its status and its body.
type Answered = (u16, Vec<u8>);

/// The answer of the hub to the input of a hook with its stamp.
fn post(hubbed: &mut Hubbed, stamp: &Stamp, input: &str) -> Answered {
    let token = hubbed.token.clone();
    let text = stamp.text();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &[(STAMP, text.as_str())],
        input.as_bytes(),
    );
    (answer.status, answer.body)
}

/// What a log holds and what its store counted of the texts that came to it.
#[derive(PartialEq, Eq, Debug)]
struct Logged {
    texts: BTreeSet<String>,
    counts: Counts,
}

impl Logged {
    fn of(hubbed: &Hubbed) -> Self {
        Self {
            texts: hubbed.texts().into_iter().collect(),
            counts: hubbed.counts(),
        }
    }

    /// What only this log holds and what only `other` holds, each event short, and the counts of
    /// both, for a failure.
    fn against(&self, other: &Self) -> String {
        let only = |one: &Self, two: &Self| -> Vec<String> {
            one.texts
                .difference(&two.texts)
                .map(|text| short(text))
                .collect()
        };
        format!(
            "only the first holds {:#?}, and only the second {:#?}; the counts of the store went from {:?} to {:?}",
            only(self, other),
            only(other, self),
            self.counts,
            other.counts
        )
    }
}

/// An event of a log as a failure says it: its kind, its time and its data.
fn short(text: &str) -> String {
    let event: serde_json::Value = serde_json::from_str(text).expect("an event of the log reads");
    format!(
        "{} at {} {}",
        event["kind"].as_str().unwrap_or_default(),
        event["at"].as_str().unwrap_or_default(),
        event["data"]
    )
}

/// Plays `points` into a hub of their own, and after the point `cut` takes every input up to it
/// again, in the order of its arrival: the answers of the first takes, those of the second, and
/// the log at the end.
fn play(points: &[(Stamp, Fired)], cut: Option<usize>) -> (Vec<Answered>, Vec<Answered>, Logged) {
    let mut hubbed = hubbed();
    let (mut first, mut again) = (Vec::new(), Vec::new());
    for (n, (stamp, fired)) in points.iter().enumerate() {
        first.push(post(&mut hubbed, stamp, &fired.input));
        if cut == Some(n) {
            for (stamp, fired) in &points[..=n] {
                again.push(post(&mut hubbed, stamp, &fired.input));
            }
        }
    }
    (first, again, Logged::of(&hubbed))
}

/// What a second take of the inputs of one case did at each point of the case, where it did
/// anything: whether it changed the log, and how.
fn taken_again(case: Case, order: Order) -> Vec<(bool, String)> {
    let points = stamped(case, order);
    let (answers, _, once) = play(&points, None);
    let mut found = Vec::new();
    for cut in 0..points.len() {
        let (first, again, twice) = play(&points, Some(cut));
        if twice == once && first == answers && again[..] == answers[..=cut] {
            continue;
        }
        found.push((
            twice.texts != once.texts,
            format!(
                "{} in the order {order:?}, its inputs up to its point {} ({}) taken again after \
                 it, answers as its first takes did: {}; of one take and of two, {}",
                case.name(),
                cut + 1,
                points[cut].1.point,
                first == answers && again[..] == answers[..=cut],
                once.against(&twice)
            ),
        ));
    }
    found
}

/// Every input of every case of the fake harness, in both orders of the arrival of the points that
/// the harness fires side by side, taken again with its stamp after each point of its case from its
/// own on, as the drain takes an input that the daemon took and its shim spooled, gives the answer
/// of its first take and writes nothing: no event comes to the store a second time, and the log
/// holds what one take of each input wrote. Without the record of the takes, each input that the
/// adapter reads gives the store its events again, which it keeps out; and where what an adapter
/// makes of an input leans on what Hive took before it, as the closings of the adapter of block
/// B12 do, a second take after a later input can change the log.
#[test]
fn every_input_of_every_case_taken_again_at_any_point_after_it_writes_nothing() {
    let (mut changed, mut offered) = (Vec::new(), Vec::new());
    for case in Case::all() {
        for order in [Order::Harness, Order::Reversed] {
            for (log, why) in taken_again(case, order) {
                if log {
                    changed.push(why);
                } else {
                    offered.push(why);
                }
            }
        }
    }
    assert!(
        changed.is_empty(),
        "{} plays of a case hold another log once their inputs are taken again: {changed:#?}",
        changed.len()
    );
    assert!(
        offered.is_empty(),
        "{} plays of a case give the store events again, or answer otherwise, once their inputs are taken again; the first three: {:#?}",
        offered.len(),
        offered.iter().take(3).collect::<Vec<_>>()
    );
}

/// A keeper of a test over the store in memory that runs each job at once, and, where it is told
/// to, cuts the job before its commit: it runs it on a copy of the store, which it drops, and
/// answers that the group did not commit, or drops the answer without a call, as a keeper drops
/// that of a job that panicked.
#[derive(Clone)]
struct Cutting {
    store: Arc<Mutex<MemoryStore>>,
    cut: Arc<AtomicU8>,
}

/// The jobs commit.
const COMMITS: u8 = 0;
/// The group of the next job does not commit.
const NOT_COMMITTED: u8 = 1;
/// The answer of the next job is dropped without a call.
const DROPPED: u8 = 2;

impl Keeper for Cutting {
    type Writer = MemoryStore;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        match self.cut.swap(COMMITS, Ordering::SeqCst) {
            COMMITS => done(job(&mut store)),
            NOT_COMMITTED => {
                let mut copy = store.copy();
                let gave = job(&mut copy).map(|_| ());
                drop(copy);
                done(Err(gave.err().unwrap_or_else(|| {
                    StoreError::new("the group of the job did not commit")
                })));
            }
            _ => {
                let mut copy = store.copy();
                let _ = job(&mut copy);
                drop((copy, done));
            }
        }
        Ok(())
    }

    fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
        read(&writer.reader());
    }
}

/// An input whose take was cut before its commit, as a group that is rolled back or a job that
/// panicked, is taken whole by its next take: the log then holds what one take of it writes, as
/// in a hub that took it once, and a take after that writes nothing. The input is the start of a
/// worker, which writes the start of an agent.
#[test]
fn a_take_cut_before_its_commit_leaves_the_input_to_the_next_take() {
    let points = stamped(Case::WorkerWaited, Order::Harness);
    let cut_at = points
        .iter()
        .position(|(_, fired)| fired.point == "SubagentStart")
        .expect("the case starts a worker");
    let mut once = hubbed();
    for (stamp, fired) in &points {
        post(&mut once, stamp, &fired.input);
    }
    let once = Logged::of(&once);
    assert!(
        once.texts
            .iter()
            .any(|text| text.contains("\"kind\":\"agent.started\"")),
        "the start of the worker writes the start of an agent: {:#?}",
        once.texts
    );
    for (cut, how) in [(NOT_COMMITTED, "not committed"), (DROPPED, "dropped")] {
        let mut hubbed = hubbed();
        let cutting = Arc::new(AtomicU8::new(COMMITS));
        let keeper_cut = Arc::clone(&cutting);
        hubbed
            .hub
            .hand_over(move |store| {
                let keeper = Cutting {
                    store: Arc::new(Mutex::new(store)),
                    cut: keeper_cut,
                };
                Ok((keeper, ()))
            })
            .expect("the keeper of the test takes the store");
        for (n, (stamp, fired)) in points.iter().enumerate() {
            if n == cut_at {
                cutting.store(cut, Ordering::SeqCst);
                let (status, _) = post(&mut hubbed, stamp, &fired.input);
                assert_ne!(
                    status, 200,
                    "{how}: a take cut before its commit is not taken"
                );
            }
            assert_eq!(post(&mut hubbed, stamp, &fired.input).0, 200, "{fired:?}");
        }
        let before = Logged::of(&hubbed);
        assert!(
            before.texts == once.texts,
            "{how}: the input whose first take was cut is taken whole by the next: of a hub that took it once and of this one, {}",
            once.against(&before)
        );
        for (stamp, fired) in &points {
            post(&mut hubbed, stamp, &fired.input);
        }
        let after = Logged::of(&hubbed);
        assert!(
            after == before,
            "{how}: a take after the one that was kept writes nothing: {}",
            before.against(&after)
        );
    }
}

/// The time `ms` milliseconds after [`T0`].
fn at(ms: i64) -> Timestamp {
    Timestamp::from_unix_millis(T0 + ms).expect("a time")
}

/// No line said.
const NOTHING: Vec<String> = Vec::new();

/// Records the take of the `n`-th stamp at no position, kept at `now`.
fn keep(taken: &mut Taken, n: u16, now: Timestamp) {
    taken.take(stamp(n), None);
    taken.kept(&stamp(n), now);
}

/// The names of the generations of a record, oldest first.
fn names(taken: &Taken) -> Vec<i64> {
    taken
        .generations
        .iter()
        .map(|generation| generation.name)
        .collect()
}

/// Which of the first `most` stamps a record holds.
fn held(taken: &Taken, most: u16) -> Vec<u16> {
    (1..=most).filter(|n| taken.holds(&stamp(*n))).collect()
}

/// The judge of a store for a start whose record names no position, which it is never asked.
fn unasked(at: &Position) -> bool {
    panic!("a start whose record names no position asks the store of {at}")
}

/// Counts the ticks of the daemon on `taken` up to its tick `until`, each at its time by a clock
/// that keeps time from [`T0`], and gives the lines that they said.
fn ticked(taken: &mut Taken, until: i64) -> Vec<String> {
    let mut said = Vec::new();
    while taken.ticks < until {
        let now = at((taken.ticks + 1) * TICK_MS);
        said.extend(taken.forget(now));
    }
    said
}

/// The newest change of a store, read to the end on `reader`.
fn newest_of(reader: &dyn Reader) -> Option<Position> {
    let mut at = None;
    loop {
        let page = reader
            .read(
                &Scope::All,
                at.as_ref(),
                NonZeroUsize::new(1024).expect("a page"),
            )
            .expect("the log reads");
        at = page.until.or(at);
        if !page.more {
            return at;
        }
    }
}

/// The newest change of the store of a hub, read on its reader apart.
fn newest(hubbed: &Hubbed) -> Option<Position> {
    newest_of(&*hubbed.hub.reader_apart())
}

/// The take of `stamp` that the record of a hub holds, by the position of its take: `None` where
/// it holds none.
fn held_at(hubbed: &Hubbed, stamp: &Stamp) -> Option<Option<Position>> {
    lock(&hubbed.hub.takes())
        .held
        .get(stamp)
        .map(|held| held.at)
}

/// The guard of a lock of a test, as of one that was let go where a panic poisoned it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A take whose batch changed nothing, as a second take of an input that adds nothing to what the
/// store holds, stands at the newest change of the log, which the view of the writer gives
/// (`hub.rs`), so that a start after a store was put back judges it as it judges a take that
/// changed the log. The hub here lost the record of the first take, as a daemon that ended between
/// the commit and the record does, and the hooks after it moved the log on.
#[test]
fn a_take_that_changed_nothing_stands_at_the_newest_change_of_the_log() {
    let mut hubbed = hubbed();
    let points = stamped(Case::WorkerWaited, Order::Harness);
    let (stamp, fired) = &points[0];
    assert_eq!(post(&mut hubbed, stamp, &fired.input).0, 200, "{fired:?}");
    let first = held_at(&hubbed, stamp)
        .flatten()
        .expect("the first take changed the log");
    for (later, after) in &points[1..] {
        assert_eq!(post(&mut hubbed, later, &after.input).0, 200, "{after:?}");
    }
    let head = newest(&hubbed).expect("the log holds changes");
    assert_eq!(
        head.after(&first),
        Some(true),
        "the hooks after it moved the log on, from {first} to {head}"
    );
    hubbed.hub.record_takes(Taken::in_memory(at(0)));
    let before = hubbed.counts();
    assert_eq!(post(&mut hubbed, stamp, &fired.input).0, 200, "{fired:?}");
    let again = hubbed.counts();
    assert_eq!(
        (again.held, again.replaced),
        (before.held, before.replaced),
        "the second take changed nothing: the counts went from {before:?} to {again:?}"
    );
    assert_eq!(newest(&hubbed), Some(head), "the log stands where it stood");
    assert_eq!(
        held_at(&hubbed, stamp),
        Some(Some(head)),
        "the take that changed nothing stands at the newest change of the log"
    );
}

/// A record of a home keeps the stamps of the takes that were kept across a restart, and not one
/// that was let go, and passes over a line that does not read; each start begins a generation of
/// its own after the last one, whatever its clock says.
#[test]
fn the_record_of_a_home_keeps_the_kept_takes_across_a_restart() {
    let home = Home::new("taken-restart").expect("a home of the test");
    let (mut taken, said) = Taken::open(home.folder(), at(0), unasked);
    assert!(said.is_empty(), "{said:?}");
    keep(&mut taken, 1, at(0));
    taken.take(stamp(2), None);
    taken.not_kept(&stamp(2));
    keep(&mut taken, 3, at(0));
    drop(taken);
    let folder = home.folder().join(TAKEN);
    let names: Vec<String> = fs::read_dir(&folder)
        .expect("the record is a folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, vec![at(0).unix_millis().to_string()]);
    let file = folder.join(&names[0]);
    let mut lines = fs::read_to_string(&file).expect("the record reads");
    lines.insert_str(0, "not a stamp\n");
    fs::write(&file, lines).expect("a line that does not read");
    // A clock that went back names the generation after the last one, and the start begins both
    // at its first tick.
    let (taken, said) = Taken::open(home.folder(), at(-5_000), unasked);
    assert!(said.is_empty(), "{said:?}");
    assert!(taken.holds(&stamp(1)) && taken.holds(&stamp(3)));
    assert!(!taken.holds(&stamp(2)), "a take that was let go");
    assert_eq!(
        taken.generations,
        vec![
            Generation {
                name: at(0).unix_millis(),
                began: 0
            },
            Generation {
                name: at(1).unix_millis(),
                began: 0
            }
        ]
    );
    drop(taken);
    // A start a hold and a half after the first finds each generation begun as many whole ticks
    // before it as its name is before the time of the start.
    let (taken, said) = Taken::open(home.folder(), at(HOLD_MS + HOLD_MS / 2), unasked);
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        taken
            .generations
            .iter()
            .map(|generation| generation.began)
            .collect::<Vec<_>>(),
        vec![
            -(HOLD_TICKS + HOLD_TICKS / 2),
            -(HOLD_TICKS + HOLD_TICKS / 2) + 1,
            0
        ]
    );
}

/// The record forgets a generation once its end is [`HOLD_TICKS`] ticks ago, with its file, but
/// keeps the stamp of an input whose file the spool still holds; a new generation begins once the
/// one that stands is [`HOLD_TICKS`] ticks old; and the record in memory forgets alike.
#[test]
fn the_record_forgets_a_generation_a_hold_after_its_end_but_what_the_spool_holds() {
    let home = Home::new("taken-forget").expect("a home of the test");
    let (mut taken, _) = Taken::open(home.folder(), at(0), unasked);
    for n in [1, 2] {
        keep(&mut taken, n, at(0));
    }
    spool::keep(home.folder(), "claude-code", &stamp(2), b"{}", &BOUND)
        .expect("the input is spooled");
    assert_eq!(ticked(&mut taken, HOLD_TICKS - 1), NOTHING);
    assert_eq!(names(&taken), vec![at(0).unix_millis()]);
    assert_eq!(ticked(&mut taken, HOLD_TICKS), NOTHING);
    assert_eq!(
        names(&taken),
        vec![at(0).unix_millis(), at(HOLD_MS).unix_millis()],
        "a new generation begins once the one that stands is a hold old"
    );
    assert!(taken.holds(&stamp(1)) && taken.holds(&stamp(2)));
    assert_eq!(ticked(&mut taken, 2 * HOLD_TICKS - 1), NOTHING);
    assert!(
        taken.holds(&stamp(1)),
        "a hold after the end of its generation"
    );
    assert_eq!(ticked(&mut taken, 2 * HOLD_TICKS), NOTHING);
    assert!(
        !taken.holds(&stamp(1)),
        "forgotten a hold after the end of its generation"
    );
    assert!(taken.holds(&stamp(2)), "the spool holds its file");
    assert!(
        !home
            .folder()
            .join(TAKEN)
            .join(at(0).unix_millis().to_string())
            .exists(),
        "the file of the generation goes with it"
    );
    drop(taken);
    let (taken, _) = Taken::open(home.folder(), at(2 * HOLD_MS + 1), unasked);
    assert!(!taken.holds(&stamp(1)) && taken.holds(&stamp(2)));
    let mut memory = Taken::in_memory(at(0));
    keep(&mut memory, 1, at(0));
    assert_eq!(ticked(&mut memory, 2 * HOLD_TICKS - 1), NOTHING);
    assert!(memory.holds(&stamp(1)));
    assert_eq!(ticked(&mut memory, 2 * HOLD_TICKS), NOTHING);
    assert!(!memory.holds(&stamp(1)));
}

/// A record whose home is no folder that can be made is kept in memory, and the start says so.
#[test]
fn a_record_that_does_not_open_is_kept_in_memory_and_said() {
    let home = Home::new("taken-file").expect("a home of the test");
    fs::write(
        home.folder().join(TAKEN),
        b"a file in the place of the folder",
    )
    .expect("a file of the name");
    let (mut taken, said) = Taken::open(home.folder(), at(0), unasked);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("in memory alone"), "{said:?}");
    keep(&mut taken, 1, at(0));
    assert!(taken.holds(&stamp(1)));
}

/// A clock that went back across a restart delays the forgetting by one hold at most. A daemon that
/// once ran with its clock a year ahead names its generations after that time; a start at the right
/// time begins each generation that it finds at its first tick, so the take of the run ahead is
/// forgotten a hold after the start, and the takes of the start, which live a hold at least, two
/// holds after it.
#[test]
fn a_clock_that_went_back_across_a_restart_forgets_within_two_holds() {
    const YEAR: i64 = 365 * HOLD_MS;
    let home = Home::new("taken-back").expect("a home of the test");
    let (mut taken, said) = Taken::open(home.folder(), at(YEAR), unasked);
    assert!(said.is_empty(), "{said:?}");
    keep(&mut taken, 1, at(YEAR));
    drop(taken);
    let (mut taken, said) = Taken::open(home.folder(), at(0), unasked);
    assert!(said.is_empty(), "{said:?}");
    for n in 2..=40 {
        keep(&mut taken, n, at(0));
    }
    assert_eq!(ticked(&mut taken, HOLD_TICKS - 1), NOTHING);
    assert_eq!(held(&taken, 40), (1..=40).collect::<Vec<u16>>());
    assert_eq!(ticked(&mut taken, HOLD_TICKS), NOTHING);
    assert_eq!(
        held(&taken, 40),
        (2..=40).collect::<Vec<u16>>(),
        "a hold after the start, the take of the run ahead is forgotten and those of the start are held: {:?}",
        taken.generations
    );
    assert_eq!(ticked(&mut taken, 2 * HOLD_TICKS), NOTHING);
    assert_eq!(
        held(&taken, 40),
        Vec::<u16>::new(),
        "two holds after the start, every take is forgotten: {:?}",
        taken.generations
    );
}

/// The record forgets on the ticks of the daemon, which a step of its clock does not move. A take
/// kept a tick before its generation ends, with the clock of `hive-core` stepped back ten days and
/// forward again just after that end, is held for a hold of ticks after it, and forgotten at the
/// tick that ends that hold, a day after the take and not seconds after it. The steps name no
/// generation before the next one.
#[test]
fn a_step_of_the_clock_back_and_forward_moves_no_forgetting() {
    let clock = SimulatedClock::new(at(0));
    let tick = Duration::from_millis(TICK_MS.unsigned_abs()).expect("a tick");
    let mut taken = Taken::in_memory(clock.now());
    let ticks = |taken: &mut Taken, until: i64| {
        while taken.ticks < until {
            clock.advance(tick);
            assert_eq!(taken.forget(clock.now()), NOTHING);
        }
    };
    ticks(&mut taken, HOLD_TICKS - 1);
    keep(&mut taken, 1, clock.now());
    ticks(&mut taken, HOLD_TICKS);
    assert_eq!(
        names(&taken),
        vec![at(0).unix_millis(), at(HOLD_MS).unix_millis()],
        "the tick ends the generation of the take"
    );
    clock.set(at(HOLD_MS - 10 * HOLD_MS));
    assert_eq!(taken.forget(clock.now()), NOTHING);
    clock.set(at(HOLD_MS + 2_000));
    assert_eq!(taken.forget(clock.now()), NOTHING);
    assert!(
        taken.holds(&stamp(1)),
        "a step of the clock back and forward forgets no take: {:?}",
        taken.generations
    );
    ticks(&mut taken, 2 * HOLD_TICKS - 1);
    assert!(
        taken.holds(&stamp(1)),
        "a take is held a hold of ticks after the end of its generation: {:?}",
        taken.generations
    );
    ticks(&mut taken, 2 * HOLD_TICKS);
    assert!(
        !taken.holds(&stamp(1)),
        "and forgotten at the tick that ends the hold: {:?}",
        taken.generations
    );
}

/// A new generation begins once the file of the one that stands holds the bytes of a full file, so
/// that no file of the record outgrows what its own read takes: forty takes in files made full at
/// 200 bytes give eight generations, each file within those bytes and a line, and every take is
/// held, before a restart and after it.
#[test]
fn a_full_file_begins_a_new_generation_and_every_take_is_held() {
    let home = Home::new("taken-full").expect("a home of the test");
    let (mut taken, said) = Taken::open(home.folder(), at(0), unasked);
    assert!(said.is_empty(), "{said:?}");
    taken.full = 200;
    for n in 1..=40 {
        keep(&mut taken, n, at(i64::from(n)));
    }
    assert_eq!(taken.generations.len(), 8, "{:?}", taken.generations);
    assert_eq!(held(&taken, 40), (1..=40).collect::<Vec<u16>>());
    let line = stamp(1).text().len() + 1;
    for entry in fs::read_dir(home.folder().join(TAKEN)).expect("the record is a folder") {
        let entry = entry.expect("an entry");
        let bytes = entry.metadata().expect("a file of the record").len();
        assert!(
            usize::try_from(bytes).expect("a small file") < 200 + line,
            "{:?} holds {bytes} bytes",
            entry.file_name()
        );
    }
    drop(taken);
    let (taken, said) = Taken::open(home.folder(), at(41), unasked);
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(held(&taken, 40), (1..=40).collect::<Vec<u16>>());
}

/// The file of a generation that is not removed, as one that a scanner holds open on Windows, is
/// said in its own words: it stays, and its takes are kept longer, until a later tick removes it.
#[test]
fn a_file_that_is_not_removed_is_said_so_and_kept_until_a_later_tick() {
    let home = Home::new("taken-unremoved").expect("a home of the test");
    let (mut taken, _) = Taken::open(home.folder(), at(0), unasked);
    keep(&mut taken, 1, at(0));
    taken.files.remove = |_: &Path| Err(io::Error::other("a scanner of the test holds it"));
    let said = ticked(&mut taken, 2 * HOLD_TICKS);
    let first = home
        .folder()
        .join(TAKEN)
        .join(at(0).unix_millis().to_string());
    assert_eq!(
        said,
        vec![format!(
            "hive daemon: the file {} of the record of the hooks taken was not removed, so it stays and the takes that it names are kept longer, until a later tick removes it: a scanner of the test holds it",
            first.display()
        )]
    );
    assert!(first.exists() && taken.holds(&stamp(1)));
    taken.files.remove = removed;
    assert_eq!(ticked(&mut taken, 2 * HOLD_TICKS + 1), NOTHING);
    assert!(
        !first.exists() && !taken.holds(&stamp(1)),
        "a later tick removes the file, and forgets its takes"
    );
}

/// The hub forgets on the tick of the daemon (`Hub::forget_takes`): with its clock moved on a tick
/// at a time for two holds of ticks, and its takes forgotten on each, it no longer holds the stamps
/// of the hooks that it took, and the file of its first generation is gone, so the hooks posted
/// again give the store their events again, which it keeps out.
#[test]
fn the_hub_forgets_the_takes_of_its_hooks_two_holds_after_them() {
    let home = Home::new("taken-hub").expect("a home of the test");
    let clock = Arc::new(SimulatedClock::new(at(0)));
    let given = Arc::clone(&clock);
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.clock = given;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    let (taken, said) = Taken::open(home.folder(), clock.now(), |at| hubbed.hub.knows(at));
    assert!(said.is_empty(), "{said:?}");
    hubbed.hub.record_takes(taken);
    let points = stamped(Case::WorkerWaited, Order::Harness);
    for (stamp, fired) in &points {
        assert_eq!(post(&mut hubbed, stamp, &fired.input).0, 200, "{fired:?}");
    }
    let once = hubbed.counts();
    for (stamp, fired) in &points {
        post(&mut hubbed, stamp, &fired.input);
    }
    assert_eq!(
        hubbed.counts(),
        once,
        "the hub holds the takes of its hooks"
    );
    let tick = Duration::from_millis(TICK_MS.unsigned_abs()).expect("a tick");
    for _ in 0..2 * HOLD_TICKS {
        clock.advance(tick);
        hubbed.hub.forget_takes();
    }
    assert!(
        !home
            .folder()
            .join(TAKEN)
            .join(at(0).unix_millis().to_string())
            .exists(),
        "the file of the first generation is gone"
    );
    for (stamp, fired) in &points {
        post(&mut hubbed, stamp, &fired.input);
    }
    let again = hubbed.counts();
    assert!(
        again.kept_out > once.kept_out,
        "the hooks taken two holds ago are taken again, and the store keeps their events out: the counts went from {once:?} to {again:?}"
    );
}

/// A position of the store of these tests at its change `change`.
fn position(change: u64) -> Position {
    Position::new(
        StoreId::from_uuid(Uuid::from_u128(0x5eed)),
        NonZeroU64::new(change).expect("a change"),
        0x00c0_ffee,
    )
}

/// The judge of the store of these tests that knows the positions of [`position`] up to its change
/// `head`: as a store put back from a copy at that change before it took a change of its own.
fn up_to(head: u64) -> impl FnMut(&Position) -> bool {
    let ours = position(1);
    move |at| at.store() == ours.store() && at.check() == ours.check() && at.change().get() <= head
}

/// A store put back from a copy no longer holds the takes after the copy. A start passes over each
/// stamp whose position the store does not know, as one after its newest change or one of another
/// store, says how many it passed over, and writes the file again without them, so that a later
/// start whose store knows the positions at their changes does not hold them either. A take at a
/// position that the store knows is held, and so is one with no position, which changed no log; a
/// store whose reads fail knows no position.
#[test]
fn a_start_passes_over_the_takes_whose_positions_the_store_does_not_know() {
    let home = Home::new("taken-restore").expect("a home of the test");
    let (mut taken, _) = Taken::open(home.folder(), at(0), unasked);
    let other = Position::new(
        StoreId::from_uuid(Uuid::from_u128(0xd1ff)),
        NonZeroU64::MIN,
        0,
    );
    let takes = [
        (1, Some(position(3))),
        (2, Some(position(5))),
        (3, Some(position(9))),
        (4, None),
        (5, Some(other)),
    ];
    for (n, at_change) in takes {
        taken.take(stamp(n), at_change);
        taken.kept(&stamp(n), at(0));
    }
    drop(taken);
    let (taken, said) = Taken::open(home.folder(), at(1), up_to(5));
    assert_eq!(held(&taken, 5), vec![1, 2, 4]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("hive daemon: 2 takes that the record of the hooks taken in"),
        "{said:?}"
    );
    drop(taken);
    let (taken, said) = Taken::open(home.folder(), at(2), up_to(20));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        held(&taken, 5),
        vec![1, 2, 4],
        "a take passed over stays passed over"
    );
    drop(taken);
    let (taken, _) = Taken::open(home.folder(), at(3), |_| false);
    assert_eq!(held(&taken, 5), vec![4]);
}

/// A line that a loss of power cut is the last of its file, and ends in no newline. A start passes
/// it over, also where it was cut right after its stamp, which would read as a take with no
/// position, held whatever the store knows; and a start that writes the file again without the
/// takes that the store does not know leaves it out.
#[test]
fn a_start_passes_over_the_last_line_of_a_file_that_a_loss_of_power_cut() {
    let home = Home::new("taken-cut").expect("a home of the test");
    let (mut taken, _) = Taken::open(home.folder(), at(0), unasked);
    keep(&mut taken, 7, at(0));
    drop(taken);
    let file = home
        .folder()
        .join(TAKEN)
        .join(at(0).unix_millis().to_string());
    let cut = |at_change: u64| {
        format!(
            "{} {}\n{}",
            stamp(1).text(),
            position(at_change),
            stamp(2).text()
        )
    };
    fs::write(&file, cut(9)).expect("a file cut by a loss of power");
    let (taken, said) = Taken::open(home.folder(), at(1), up_to(5));
    assert_eq!(
        held(&taken, 7),
        Vec::<u16>::new(),
        "a start holds neither the take after the copy nor the line cut after its stamp"
    );
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("hive daemon: 1 takes that the record of the hooks taken in"),
        "{said:?}"
    );
    drop(taken);
    assert_eq!(
        fs::read(&file).expect("the file written again"),
        b"",
        "the start writes the file again without the line that the loss of power cut"
    );
    fs::write(&file, cut(3)).expect("a file cut by a loss of power");
    let (taken, said) = Taken::open(home.folder(), at(2), up_to(5));
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(held(&taken, 7), vec![1]);
}

/// A hub of these tests over `store`, or over a store of its own where none is given, with the
/// record of the hooks taken in `home` opened over it at `now` through `files`, as a start of the
/// daemon opens it, and its store handed to a keeper that keeps it where the test copies it, as
/// `hive db` copies the store of a stopped daemon. It gives the lines that the start said, and how
/// many positions the start asked the store of.
fn started(
    home: &Home,
    store: Option<MemoryStore>,
    now: Timestamp,
    files: Files,
) -> (Hubbed, Arc<Mutex<MemoryStore>>, Vec<String>, usize) {
    let mut hubbed = hub_with(7, move |mut parts, token| {
        if let Some(store) = store {
            parts.store = store;
        }
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    let mut asked = 0_usize;
    let (taken, said) = Taken::opened(
        home.folder(),
        now,
        |at| {
            asked += 1;
            hubbed.hub.knows(at)
        },
        files,
    );
    hubbed.hub.record_takes(taken);
    let kept = hubbed
        .hub
        .hand_over(|store| {
            let kept = Arc::new(Mutex::new(store));
            let keeper = Cutting {
                store: Arc::clone(&kept),
                cut: Arc::new(AtomicU8::new(COMMITS)),
            };
            Ok((keeper, kept))
        })
        .expect("the keeper of the test takes the store");
    (hubbed, kept, said, asked)
}

/// Posts the inputs of `points` to a hub, each with its stamp, and each is answered.
fn posted(hubbed: &mut Hubbed, points: &[(Stamp, Fired)]) {
    for (stamp, fired) in points {
        assert_eq!(post(hubbed, stamp, &fired.input).0, 200, "{fired:?}");
    }
}

/// A take after the copy from which a store was put back is not held, whatever a file of the
/// record that a start could not write again keeps. The start after the copy passes over the
/// takes after it, which stand after the newest change of the store, and says that their file
/// keeps them. A later start, whose store took changes of its own past theirs, passes them over
/// again, since the store holds other changes there, and holds the takes before the copy and those
/// of the run after it. Each start asks the store of a few positions of each file.
#[test]
fn a_take_after_a_copy_is_not_held_whatever_a_file_that_was_not_written_again_keeps() {
    let home = Home::new("taken-copy").expect("a home of the test");
    let folder = home.folder().join(TAKEN);
    let points = stamped(Case::WorkerWaited, Order::Harness);
    let half = points.len() / 2;
    let (mut hubbed, store, said, _) = started(&home, None, at(0), Files::OWN);
    assert!(said.is_empty(), "{said:?}");
    posted(&mut hubbed, &points[..half]);
    let copy = lock(&store).copy();
    posted(&mut hubbed, &points[half..]);
    let taken: Vec<(Stamp, Position)> = points
        .iter()
        .map(|(stamp, _)| {
            let at = held_at(&hubbed, stamp).flatten();
            (*stamp, at.expect("each take stands at a position"))
        })
        .collect();
    drop(hubbed);
    let copied = newest_of(&copy.reader()).expect("the copy holds changes");
    let (before, after): (Vec<_>, Vec<_>) = taken
        .iter()
        .partition(|(_, at)| at.after(&copied) == Some(false));
    let last = after
        .iter()
        .map(|(_, at)| at.change().get())
        .max()
        .expect("takes after the copy stand after it");
    let holds = |hubbed: &Hubbed, takes: &[(Stamp, Position)]| -> Vec<bool> {
        takes
            .iter()
            .map(|(stamp, _)| held_at(hubbed, stamp).is_some())
            .collect()
    };
    // The start over the copy put back, whose rewrite of the file of the first run fails.
    let refused = Files {
        rewrite: |_: &Path, _: &[u8]| Err(io::Error::other("the disk of the test is full")),
        ..Files::OWN
    };
    let (mut hubbed, store, said, _) = started(&home, Some(copy), at(1), refused);
    let passed_over = format!(
        "hive daemon: {} takes that the record of the hooks taken in {} names stand at changes that the store does not hold, as they do once a store is put back from a copy, so the daemon takes their hooks again where they come again",
        after.len(),
        folder.display()
    );
    assert_eq!(
        said,
        vec![
            format!(
                "hive daemon: the file {} of the record of the hooks taken was not written again without the takes that the store does not hold, so it keeps them, and each start passes them over for as long as its store does not hold them: the disk of the test is full",
                folder.join(at(0).unix_millis().to_string()).display()
            ),
            passed_over.clone(),
        ]
    );
    assert!(holds(&hubbed, &before).iter().all(|held| *held));
    assert!(holds(&hubbed, &after).iter().all(|held| !held));
    // The run after the copy takes the hooks of another session, past the changes of the takes
    // after the copy.
    let other = played("s-other", Case::WorkerWaited, Order::Harness, 100);
    posted(&mut hubbed, &other);
    let head = newest(&hubbed).expect("the log holds changes");
    assert!(
        head.change().get() > last,
        "the run after the copy takes changes past {last}, the last of the takes after the copy, to {head}"
    );
    let copy = lock(&store).copy();
    drop(hubbed);
    // A later start over the store of that run, which the file of the first run names as it did.
    let (hubbed, _, said, asked) = started(&home, Some(copy), at(2), Files::OWN);
    assert_eq!(said, vec![passed_over]);
    assert!(
        holds(&hubbed, &before).iter().all(|held| *held),
        "the takes before the copy are held"
    );
    assert_eq!(
        holds(&hubbed, &after),
        vec![false; after.len()],
        "the takes after the copy are not held, though the store passed their changes"
    );
    assert!(
        other
            .iter()
            .all(|(stamp, _)| held_at(&hubbed, stamp).is_some()),
        "the takes of the run after the copy are held"
    );
    let bits = |positions: usize| usize::try_from(usize::BITS - positions.leading_zeros());
    let few = bits(points.len()).expect("a few") + bits(other.len()).expect("a few") + 2;
    assert!(
        asked <= few,
        "the start asks the store of {asked} positions of the {} that its two files name, where a bisection asks {few} at most",
        points.len() + other.len()
    );
}

/// A file that a rewrite of a start cut by a crash left beside its place, `<name>.new`, is removed
/// by the next start, which reads the file of its generation as it stood. One whose removal fails
/// is said, and stays until a later start removes it.
#[test]
fn a_start_removes_the_file_that_a_rewrite_cut_by_a_crash_left() {
    let home = Home::new("taken-left").expect("a home of the test");
    let (mut taken, _) = Taken::open(home.folder(), at(0), unasked);
    keep(&mut taken, 1, at(0));
    drop(taken);
    let name = at(0).unix_millis().to_string();
    let file = home.folder().join(TAKEN).join(&name);
    let left = file.with_file_name(format!("{name}.new"));
    fs::write(&left, b"a rewrite cut by a crash").expect("the file that the rewrite left");
    let held_open = Files {
        remove: |_: &Path| Err(io::Error::other("a scanner of the test holds it")),
        ..Files::OWN
    };
    let (taken, said) = Taken::opened(home.folder(), at(1), unasked, held_open);
    assert_eq!(
        said,
        vec![format!(
            "hive daemon: the file {} that a rewrite of the record of the hooks taken left was not removed, so it stays until a later start removes it: a scanner of the test holds it",
            left.display()
        )]
    );
    assert!(left.exists() && taken.holds(&stamp(1)));
    drop(taken);
    let (taken, said) = Taken::open(home.folder(), at(2), unasked);
    assert!(said.is_empty(), "{said:?}");
    assert!(
        !left.exists(),
        "the start removes the file that the rewrite left"
    );
    assert!(
        file.exists() && taken.holds(&stamp(1)),
        "and reads the file of its generation as it stood"
    );
}
