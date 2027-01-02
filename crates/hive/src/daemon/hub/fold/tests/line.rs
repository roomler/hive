//! The line of the hooks whose session comes back (`fold/line.rs`): the writer is free while the events of
//! the session are read, the order of the hooks of a run stays, and the line goes however a read ends.

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive_adapter::observe::Observed;
use hive_core::clock::Clock as _;
use hive_core::event::{EventId, KindName, ReadEvent, ReportKey, Source};
use hive_core::id::{ExternalId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;
use hive_rules::contract::{Point, Unreachable};
use hive_rules::list::defined::Act;
use hive_store::log::fold::{FoldedRead as _, Key};
use hive_store::log::writer::{Log, Running};
use hive_store::sqlite::{Durability, SqliteStore};
use hive_testkit::runner::home::Home as TestHome;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::super::super::asked::{Does, Launched, WHY, WITHIN, first_and, one_rule};
use super::super::super::{Hub, Waiting, lock, tree_of, with_the_log_followed};
use super::super::before::Before;
use super::super::line::{Line, Of};
use super::super::{Place, step_apart};
use super::apart::{
    PROMPTED, at_the_door, busy, comes, late, order_of, searched, stands, waits_for,
};
use super::before::{Noted, first_of, more_of, of_the_step};
use super::{
    Bench, DAY_MS, Stamp, after, answered, ends_of, fold_all, folded, kept_by_a_queue_of_one,
    latest, logs, post, same, sessions_of, starts_of, targets, texts, tick,
};
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::keep::testing::Holding;
use crate::daemon::served::{Through, Write as _};

mod drawn;

/// The most that a test waits for another thread, which only a hook that is never answered reaches.
const WAIT: Duration = Duration::from_secs(30);

/// The hooks of a session, each with its stamp.
type Hooks = Vec<(Stamp, String)>;

/// Holds the lines of a hub once their events are read, until it opens.
#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    opens: Condvar,
}

impl Gate {
    fn wait(&self) {
        let is_open = self.is_open.lock().unwrap_or_else(PoisonError::into_inner);
        let opens = self.opens.wait_while(is_open, |is_open| !*is_open);
        drop(opens.unwrap_or_else(PoisonError::into_inner));
    }

    fn open(&self) {
        *lock(&self.is_open) = true;
        self.opens.notify_all();
    }

    /// Holds the lines of `hub`: the gate, and the channel that says of each that its events are read.
    fn before_the_lines(hub: &Arc<Mutex<Hub<SqliteStore>>>) -> (Arc<Self>, mpsc::Receiver<()>) {
        let (gate, (tells, read)) = (Arc::<Self>::default(), mpsc::channel());
        let held = Arc::clone(&gate);
        comes(hub, move |place| {
            if place == Place::Read {
                let _ = tells.send(());
                held.wait();
            }
        });
        (gate, read)
    }

    /// Holds the first `N` lines of `hub` once their events are read, each at a gate of its own in the order
    /// in which they are read.
    fn before_the_first<const N: usize>(
        hub: &Arc<Mutex<Hub<SqliteStore>>>,
    ) -> ([Arc<Self>; N], mpsc::Receiver<()>) {
        let gates: [Arc<Self>; N] = core::array::from_fn(|_| Arc::default());
        let (tells, read) = mpsc::channel();
        let (held, reads) = (gates.clone(), AtomicUsize::new(0));
        comes(hub, move |place| {
            if place == Place::Read {
                let gate = held.get(reads.fetch_add(1, Ordering::SeqCst));
                let _ = tells.send(());
                if let Some(gate) = gate {
                    gate.wait();
                }
            }
        });
        (gates, read)
    }
}

/// A hub whose writer runs apart, with `count` sessions that folded, two days after them, each of a run
/// of its own, and with the session `another` of another run, which stands.
struct Returning {
    /// It goes before the home of the test, which Windows does not remove while a file of it is open.
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    bench: Bench,
    sessions: Vec<Hooks>,
    noted: Arc<Noted>,
}

impl Returning {
    /// With what `writer` hands the store of the hub to, and what `grows` adds before the sessions fold.
    fn of<R>(
        word: &str,
        count: usize,
        writer: impl FnOnce(&mut Hub<SqliteStore>) -> R,
        grows: impl FnOnce(&mut Hub<SqliteStore>),
    ) -> (Self, R) {
        let steps = PROMPTED[..count].iter();
        let sessions = steps.map(|step| of_the_step(*step)).collect();
        Self::with(word, sessions, writer, grows)
    }

    /// With the hooks of `sessions`.
    fn with<R>(
        word: &str,
        sessions: Vec<Hooks>,
        writer: impl FnOnce(&mut Hub<SqliteStore>) -> R,
        grows: impl FnOnce(&mut Hub<SqliteStore>),
    ) -> (Self, R) {
        Self::beside(word, (sessions, true), writer, grows)
    }

    /// With the hooks of the sessions, of a hub that folds them or never folds.
    fn beside<R>(
        word: &str,
        (sessions, folds): (Vec<Hooks>, bool),
        writer: impl FnOnce(&mut Hub<SqliteStore>) -> R,
        grows: impl FnOnce(&mut Hub<SqliteStore>),
    ) -> (Self, R) {
        let mut bench = Bench::new(word, sessions[0][0].0.at);
        let mut hub = bench.hub(folds);
        let writer = writer(&mut hub);
        for (stamp, input) in sessions.iter().flatten() {
            post(&bench, &mut hub, stamp, input);
        }
        grows(&mut hub);
        bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
        tick(&mut hub);
        assert_eq!(
            sessions_of(tree_of(&hub.projections())).is_empty(),
            folds,
            "every session folded, or none"
        );
        let stamp = Stamp {
            at: after(bench.clock.now(), 1),
            seed: [6; 16],
        };
        post(&bench, &mut hub, &stamp, &start_of("another"));
        let noted = if folds {
            Noted::of(&mut hub)
        } else {
            Arc::default()
        };
        let returning = Self {
            hub: Arc::new(Mutex::new(hub)),
            bench,
            sessions,
            noted,
        };
        (returning, writer)
    }

    /// With the queue of the daemon.
    fn with_its_queue(word: &str, count: usize) -> (Self, Running) {
        Self::of(word, count, its_queue, |_| {})
    }

    /// Hands the late hook `n` of a session, a prompt, and gives the wait for its job.
    fn hands(&self, session: usize, n: usize) -> Waiting {
        let (stamp, input) = late(&self.bench, &self.sessions[session], n);
        waits_for(&self.hub, &stamp, &input)
    }

    /// Hands the late hook `n` of a session by its id of the harness, a prompt.
    fn hands_of(&self, session: &str, n: usize) -> Waiting {
        let (stamp, input) = late(&self.bench, &self.sessions[0], n);
        let mut input: Value = serde_json::from_str(&input).expect("the input of a hook");
        input["session_id"] = session.into();
        waits_for(&self.hub, &stamp, &input.to_string())
    }

    /// Hands the start of a session that nobody knows, with a stamp of its own.
    fn starts(&self, session: &str, seed: u8) -> mpsc::Receiver<u16> {
        let stamp = Stamp {
            at: after(self.bench.clock.now(), 1),
            seed: [seed; 16],
        };
        let waiting = waits_for(&self.hub, &stamp, &start_of(session));
        answer(&self.hub, waiting)
    }

    /// The late hook `n` of a session as one that the spool kept since the session ran, a prompt right after its
    /// first: the session folds again at the next step.
    fn old(&self, session: usize, n: usize) -> (Stamp, String) {
        let hooks = &self.sessions[session];
        let (mut stamp, input) = late(&self.bench, hooks, n);
        let first = hooks
            .iter()
            .find(|(_, input)| input.contains("UserPromptSubmit"));
        let millis = i64::try_from(n).expect("a few hooks") + 1;
        stamp.at = after(first.expect("the session has a prompt").0.at, millis);
        (stamp, input)
    }

    /// Hands the hook `n` of the session of another run, and waits until it is taken: the writer has run
    /// every job before it by then.
    fn takes_another(&self, n: usize) {
        assert_eq!(
            answer(&self.hub, self.hands_of("another", n)).recv_timeout(WAIT),
            Ok(200),
            "the hook of another run is taken while the events of a session are read"
        );
    }

    /// Waits until the writer ran every job that was handed so far, the looks of the hooks among them.
    fn looked(&self) {
        let (go, looked) = stands(&self.hub);
        looked.recv_timeout(WAIT).expect("the writer looked");
        drop(go);
    }

    /// How many hooks wait in the line.
    fn waiting(&self) -> usize {
        self.line().waiting()
    }

    /// The line of the hub.
    fn line(&self) -> Arc<Line<SqliteStore>> {
        let hub = lock(&self.hub);
        Arc::clone(&hub.fold.as_ref().expect("the hub folds").line)
    }

    /// The late hooks in the order in which the log took them.
    fn order(&self) -> Vec<usize> {
        order_of(&texts(&lock(&self.hub)))
    }
}

/// Hands the store of a hub to a writer with the queue of the daemon.
fn its_queue(hub: &mut Hub<SqliteStore>) -> Running {
    hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts")
}

/// Hands the store of a hub to a writer with a queue of `queue` jobs, whose keeper notes each that it is
/// handed.
fn noting(queue: NonZeroUsize) -> impl FnOnce(&mut Hub<SqliteStore>) -> (Holding<Log>, Running) {
    move |hub| {
        hub.hand_over(|store| {
            let (log, running) = Log::start(store, queue)?;
            let keeper = Holding::over(log);
            Ok((keeper.clone(), (keeper, running)))
        })
        .expect("the writer of the store starts")
    }
}

/// Waits until `holds`, which another thread brings about, for as long as a test waits for one at the most.
fn until(what: &str, mut holds: impl FnMut() -> bool) {
    let (_never, pause) = mpsc::channel::<()>();
    for _ in 0..WAIT.as_millis() {
        if holds() {
            return;
        }
        let _ = pause.recv_timeout(Duration::from_millis(1));
    }
    panic!("{what}: crates/hive/src/daemon/hub/fold/line.rs");
}

/// Has the line of the hub go as the daemon stops, on a thread of its own: what says that the stop goes on.
fn stop_of(returning: &Returning) -> mpsc::Receiver<()> {
    let goes = lock(&returning.hub).lets_its_line_go();
    let (tells, told) = mpsc::channel();
    let _ = thread::spawn(move || {
        goes();
        let _ = tells.send(());
    });
    told
}

/// The hook that starts a session by its id of the harness.
fn start_of(session: &str) -> String {
    format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
    )
}

/// The answer to a hook, taken on a thread of its own as the socket takes it: its status.
fn answer(hub: &Arc<Mutex<Hub<SqliteStore>>>, waiting: Waiting) -> mpsc::Receiver<u16> {
    let ((tells, told), hub) = (mpsc::channel(), Arc::clone(hub));
    thread::spawn(move || {
        let answer = with_the_log_followed(&hub, waiting.kept_now(), Hub::answer_kept);
        let _ = tells.send(answer.status);
    });
    told
}

/// While the events of a session that comes back are read, the writer takes the hooks of others, and
/// no job reads an event of it. The hooks of the session are taken after the read, in the order in
/// which they came, and start no second session.
#[test]
fn the_writer_is_free_while_a_session_comes_back() {
    let (returning, running) = Returning::with_its_queue("fold-line", 1);
    let starts = starts_of(&texts(&lock(&returning.hub)));
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let answers: Vec<_> = (0..3)
        .map(|n| answer(&returning.hub, returning.hands(0, n)))
        .collect();
    read.recv_timeout(WAIT).expect("the events are read");
    returning.takes_another(10);
    assert_eq!(
        returning.waiting(),
        3,
        "its hooks wait, and its events are read once"
    );
    let flight = lock(&returning.hub).flight().watch();
    until("each that waits is a job in flight", || {
        flight.borrow().jobs == 3
    });
    assert_eq!(returning.order(), [10], "none of them is taken");
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    until("none is in flight any more", || flight.borrow().jobs == 0);
    assert_eq!(
        returning.order(),
        [10, 0, 1, 2],
        "in the order in which they came"
    );
    assert_eq!(returning.waiting(), 0, "no line stands");
    assert_eq!(
        returning.noted.by_jobs.load(Ordering::SeqCst),
        0,
        "no job of the writer read an event: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(
        starts_of(&texts(&lock(&returning.hub))),
        starts,
        "no session starts again"
    );
    let _ = running.stop().expect("the writer stops");
}

/// The first hooks of a session that nobody knows, such as one that the session which comes back began,
/// wait behind it, and no hook passes them, also not one of another run, which passed the first.
#[test]
fn a_session_that_nobody_knows_passes_none_and_none_passes_it() {
    let (returning, running) = Returning::with_its_queue("fold-line-child", 1);
    let third = returning.starts("third", 8).recv_timeout(WAIT);
    assert_eq!(third, Ok(200), "a third run starts");
    let starts = starts_of(&texts(&lock(&returning.hub)));
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = vec![answer(&returning.hub, returning.hands(0, 0))];
    read.recv_timeout(WAIT).expect("the events are read");
    returning.takes_another(10);
    answers.push(returning.starts("child", 7));
    // The last may pass the one before it, of the third run, and no other.
    for (session, n) in [("child", 2), ("another", 3), ("third", 4), ("another", 5)] {
        answers.push(answer(&returning.hub, returning.hands_of(session, n)));
    }
    returning.looked();
    assert_eq!(
        returning.waiting(),
        6,
        "each waits for the first: Line::passes in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.order(), [10], "none of them is taken");
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(
        returning.order(),
        [10, 0, 2, 3, 4, 5],
        "in the order in which they came: Of::may_pass in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(
        starts_of(&texts(&lock(&returning.hub))),
        starts + 1,
        "the child alone starts"
    );
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// Two sessions of one run folded together. A hook of the second waits behind one of the first, whose
/// events bring both back, and a hook of another run passes the two.
#[test]
fn a_hook_waits_behind_one_of_another_session_of_its_run() {
    let (returning, running) = Returning::of("fold-line-run", 1, its_queue, |hub| {
        let more = [("session.started", 1), ("session.ended", 2)]
            .map(|(kind, n)| sibling_of(&first_of(hub, kind), n));
        hub.grow(more.to_vec()).expect("the log takes the session");
    });
    let runs = {
        let hub = lock(&returning.hub);
        let fold = hub.fold.as_ref().expect("the hub folds");
        let run = |session: &str| {
            let id = ExternalId::from_reported(session).expect("an id of the harness");
            let found = fold.joined.found(&Key::Harness(claude(), id));
            (found.expect("the rows read").iter())
                .map(|at| at.group)
                .collect::<Vec<_>>()
        };
        let first: Value = serde_json::from_str(&returning.sessions[0][0].1).expect("a hook");
        [
            run(first["session_id"].as_str().expect("a session")),
            run(SIBLING),
        ]
    };
    assert_eq!(runs[0].len(), 1, "the session folded");
    assert_eq!(runs[0], runs[1], "with the other one of its run");
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = vec![answer(&returning.hub, returning.hands(0, 0))];
    read.recv_timeout(WAIT).expect("the events are read");
    answers.push(answer(&returning.hub, returning.hands_of(SIBLING, 1)));
    returning.takes_another(10);
    assert_eq!(
        returning.waiting(),
        2,
        "both wait, and the events are read once"
    );
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(
        returning.order(),
        [10, 0, 1],
        "in the order in which they came: Of::may_pass in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.noted.by_jobs.load(Ordering::SeqCst), 0);
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// The id of the harness of the session that [`sibling_of`] makes.
const SIBLING: &str = "sibling";

/// The start or the end `text` of a session as that of another session of its agent, a second later.
fn sibling_of(text: &str, n: usize) -> String {
    let id = ExternalId::from_reported(SIBLING).expect("an id of the harness");
    let mut event: Value = serde_json::from_str(text).expect("an event");
    let at: Timestamp = serde_json::from_value(event["at"].clone()).expect("a time");
    event["at"] = serde_json::to_value(after(at, 1_000)).expect("a time");
    event["id"] = format!("01b90000-0000-7000-8ff9-{n:012}").into();
    event["session"] = SessionId::derived(&claude(), None, &id).to_string().into();
    if event["kind"] == "session.started" {
        event["data"]["harness_id"] = SIBLING.into();
    }
    event.to_string()
}

/// The harness of the hooks.
fn claude() -> HarnessName {
    "claude-code".parse().expect("the name of a harness")
}

/// A hook that comes once its session came back, while an earlier one of it is still to be taken, joins
/// the line behind it.
#[test]
fn a_hook_joins_a_line_that_goes_already() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-joins", 1, noting(QUEUE_OF_JOBS), |_| {});
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut waits: Vec<Waiting> = (0..2).map(|n| returning.hands(0, n)).collect();
    read.recv_timeout(WAIT).expect("the events are read");
    let before = keeper.asked().len();
    returning.takes_another(10);
    assert_eq!(
        keeper.asked().len(),
        before + 1,
        "a hook that passes is taken by the job that looked: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
    );
    // The writer is held, with the look of the third hook behind it, then the turn of the first, and then the
    // look of the fourth, which finds the session back and two hooks that wait.
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    waits.push(returning.hands(0, 2));
    let handed = keeper.asked().len();
    gate.open();
    until("the turn of the first is handed", || {
        keeper.asked().len() > handed
    });
    waits.push(returning.hands(0, 3));
    drop(go);
    let answers: Vec<_> = (waits.into_iter())
        .map(|waiting| answer(&returning.hub, waiting))
        .collect();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(
        returning.order(),
        [10, 0, 1, 2, 3],
        "each behind those that came before it: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.waiting(), 0, "no line stands");
    let _ = running.stop().expect("the writer stops");
}

/// The shim of a hook gave up while it waits, so the hook comes again of the spool under its stamp, and once more
/// after it was taken. The log holds it once, and each has its answer.
#[test]
fn a_hook_that_comes_again_while_it_waits_is_taken_once() {
    let (returning, running) = Returning::with_its_queue("fold-line-again", 1);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    drop(returning.hands(0, 0));
    read.recv_timeout(WAIT).expect("the events are read");
    let again = || answer(&returning.hub, returning.hands(0, 0));
    let mut answers = vec![answer(&returning.hub, returning.hands(0, 1)), again()];
    returning.looked();
    assert_eq!(returning.waiting(), 3, "each waits");
    gate.open();
    answers.push(again());
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is answered");
    }
    assert_eq!(returning.order(), [0, 1], "each once, in their order");
    let _ = running.stop().expect("the writer stops");
}

/// The events of one session at a time are in memory. The others that come back wait for it, and the hooks of a
/// session that stands do not wait with them.
#[test]
fn the_sessions_that_come_back_at_one_time_are_read_in_turn() {
    let (returning, running) = Returning::with_its_queue("fold-line-bound", 3);
    let (gates, read) = Gate::before_the_first::<3>(&returning.hub);
    let answers: Vec<_> = (0..3)
        .map(|n| answer(&returning.hub, returning.hands(n, n)))
        .collect();
    for (n, gate) in gates.iter().enumerate() {
        read.recv_timeout(WAIT).expect("the events of one are read");
        returning.takes_another(10 + n);
        assert_eq!(returning.waiting(), 3 - n, "the others wait for it");
        assert!(read.try_recv().is_err(), "nobody reads those of the next");
        gate.open();
        assert_eq!(answers[n].recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(returning.order(), [10, 0, 11, 1, 12, 2]);
    assert_eq!(returning.waiting(), 0, "none waits");
    assert_eq!(returning.noted.by_jobs.load(Ordering::SeqCst), 0);
    let _ = running.stop().expect("the writer stops");
}

/// Where the read fails, and where it panics, the first hook goes to the writer all the same, whose job reads the
/// events itself, and every hook behind it goes on: that of its session, the first of another session that comes
/// back, and the start of one that nobody knows. So does a line that begins later.
#[test]
fn the_line_goes_on_where_a_read_fails_or_panics() {
    for panics in [false, true] {
        let (returning, running) = Returning::with_its_queue("fold-line-fails", 2);
        let noted = Arc::clone(&returning.noted);
        let gate = Arc::<Gate>::default();
        let held = Arc::clone(&gate);
        comes(&returning.hub, move |place| {
            if place == Place::Read {
                noted.fails.store(false, Ordering::SeqCst);
                held.wait();
                assert!(!panics, "the read of the line panics, as the test asks");
            }
        });
        returning.noted.fails.store(!panics, Ordering::SeqCst);
        let hands = |session: usize, n: usize| answer(&returning.hub, returning.hands(session, n));
        let mut answers = vec![hands(0, 0), hands(0, 1), hands(1, 2)];
        answers.push(returning.starts("child", 7));
        returning.looked();
        assert_eq!(returning.waiting(), 4, "panics {panics}");
        gate.open();
        for answer in &answers {
            assert_eq!(
                answer.recv_timeout(WAIT),
                Ok(200),
                "panics {panics}: the hook is taken: Reads::read in crates/hive/src/daemon/hub/fold/line.rs"
            );
        }
        assert_eq!(returning.order(), [0, 1, 2], "panics {panics}");
        assert_eq!(returning.waiting(), 0, "panics {panics}");
        let _ = running.stop().expect("the writer stops");
    }
}

/// The system starts no thread, and the queue of the writer is full. The first hook of a session that folded goes
/// on in the job of its look, and passes nobody: the next of its session, which is queued, stands behind it.
#[test]
fn a_hook_goes_on_where_the_system_starts_no_thread() {
    let (returning, (_, running)) =
        Returning::of("fold-line-no-thread", 1, kept_by_a_queue_of_one, |_| {});
    // The writer is in the look of the first: it gathers no job, so the queue holds what is handed now.
    let (gate, (tells, asked)) = (Arc::<Gate>::default(), mpsc::channel());
    let held = Arc::clone(&gate);
    returning.line().starts_no_thread_after(move || {
        let _ = tells.send(());
        held.wait();
    });
    let first = answer(&returning.hub, returning.hands(0, 0));
    asked
        .recv_timeout(WAIT)
        .expect("the look asks for a thread");
    let [second, third] = [1, 2].map(|n| {
        let (stamp, input) = late(&returning.bench, &returning.sessions[0], n);
        at_the_door(&returning.hub, &stamp, &input)
    });
    gate.open();
    let second = answer(&returning.hub, second.expect("the queue has room for one"));
    let third = third.map(|_| ());
    assert_eq!(third.expect_err("the queue is full").status, 503);
    for answer in [first, second] {
        assert_eq!(
            answer.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Line::wait in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [0, 1], "in their order");
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// The queue of the writer, which holds one job, is full as a read ends: the line waits for room, and each hook
/// is taken in its order once there is.
#[test]
fn a_line_waits_for_room_in_the_queue_of_the_writer() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-full", 1, noting(NonZeroUsize::MIN), |_| {});
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = Vec::new();
    for n in 0..3 {
        answers.push(answer(&returning.hub, returning.hands(0, n)));
        // The queue holds one job, so the next is handed once the writer took this one.
        until("the hook waits in the line", || returning.waiting() > n);
    }
    read.recv_timeout(WAIT).expect("the events are read");
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    answers.push(answer(&returning.hub, returning.hands(0, 3)));
    let handed = keeper.asked().len();
    gate.open();
    until("the line waits for room", || keeper.asked().len() > handed);
    drop(go);
    for answer in &answers {
        assert_eq!(
            answer.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Line::serve in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert!(
        (keeper.asked()[handed..].iter()).all(|asked| *asked == Durability::Written),
        "no job of the line waits for a sync: Line::serve in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.order(), [0, 1, 2, 3], "in their order");
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// While as many hooks wait as the queue of the writer holds, the door refuses a hook as where that queue is
/// full, whichever run it is of, and nothing of it is kept. Once they go it is taken.
#[test]
fn the_hooks_that_wait_are_bounded_at_the_door() {
    let (returning, running) = Returning::with_its_queue("fold-line-door", 1);
    (lock(&returning.hub).fold.as_ref().expect("the hub folds"))
        .line
        .bounded(2);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let answers: Vec<_> = (0..2)
        .map(|n| answer(&returning.hub, returning.hands(0, n)))
        .collect();
    read.recv_timeout(WAIT).expect("the events are read");
    returning.looked();
    assert_eq!(returning.waiting(), 2, "two wait");
    let (stamp, input) = late(&returning.bench, &returning.sessions[0], 2);
    let mut other: Value = serde_json::from_str(&input).expect("the input of a hook");
    other["session_id"] = "another".into();
    for input in [&input, &other.to_string()] {
        let refused = at_the_door(&returning.hub, &stamp, input).map(|_| ());
        let status = refused.expect_err("the door refuses the hook").status;
        assert_eq!(
            status, 503,
            "hand in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    let again = answer(&returning.hub, returning.hands(0, 2)).recv_timeout(WAIT);
    assert_eq!(again, Ok(200), "it comes again");
    assert_eq!(returning.order(), [0, 1, 2], "each once");
    let _ = running.stop().expect("the writer stops");
}

/// The hooks of a session whose start names no lineage, as that of a resume.
fn resumed(mut hooks: Hooks) -> Hooks {
    for (_, input) in &mut hooks {
        let mut said: Value = serde_json::from_str(input).expect("the input of a hook");
        if said["hook_event_name"] == "SessionStart" {
            said["source"] = "resume".into();
            *input = said.to_string();
        }
    }
    hooks
}

/// The id of the harness of the session of `hooks`.
fn id_of(hooks: &Hooks) -> String {
    let input: Value = serde_json::from_str(&hooks[0].1).expect("the input of a hook");
    input["session_id"].as_str().expect("a session").to_owned()
}

/// What an import says of the session of `hooks`, which [`resumed`] started: that it goes on from that of
/// `from`, which started before it, so that one run holds both.
fn goes_on_from(hub: &Hub<SqliteStore>, hooks: &Hooks, from: &Hooks) -> Observed {
    let (id, from) = (id_of(hooks), id_of(from));
    let log: Vec<Value> = (texts(hub).iter())
        .map(|text| serde_json::from_str(text).expect("an event"))
        .collect();
    let start = (log.iter())
        .find(|event| event["kind"] == "session.started" && event.to_string().contains(&id))
        .expect("the start of the session");
    let mut report = (log.iter())
        .find(|event| event["kind"] == "session.reported" && event["session"] == start["session"])
        .expect("a report of the start")
        .clone();
    let id = EventId::reported(&ReportKey {
        about: serde_json::from_value(start["id"].clone()).expect("an id"),
        kind: KindName::try_from("session.reported".to_owned()).expect("a kind"),
        source: Source::TranscriptImport,
    });
    report["id"] = serde_json::to_value(id).expect("an id");
    report["source"] = "transcript_import".into();
    report["data"]["on"]["derived_from"] = json!([{ "how": "resumed", "session": from }]);
    let raw = RawValue::from_string(report.to_string()).expect("JSON");
    let ReadEvent::Read(event) = ReadEvent::from_text(raw).expect("an event") else {
        panic!("this build reads a report of a session");
    };
    let mut observed = Observed::default();
    observed.events.push(*event);
    observed
}

/// While a hook of a session that folded waits, an import says that the session goes on from an earlier one,
/// which stands. A hook of that one that comes then is of the run of the hook that waits, and waits behind it.
#[test]
fn a_hook_waits_behind_one_whose_run_became_its_own() {
    let sessions = vec![of_the_step(PROMPTED[0]), resumed(of_the_step(PROMPTED[1]))];
    let (returning, running) = Returning::with("fold-line-one-run", sessions, its_queue, |_| {});
    // The earlier one comes back and stands.
    let back = answer(&returning.hub, returning.hands(0, 10));
    assert_eq!(back.recv_timeout(WAIT), Ok(200), "the hook is taken");
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = vec![answer(&returning.hub, returning.hands(1, 0))];
    read.recv_timeout(WAIT).expect("the events are read");
    let [earlier, hooks] = &returning.sessions[..] else {
        panic!("two sessions");
    };
    let says = goes_on_from(&lock(&returning.hub), hooks, earlier);
    let import = Through(Arc::clone(&returning.hub));
    assert!(import.take(&claude(), says, None).is_ok(), "it is kept");
    answers.push(answer(&returning.hub, returning.hands(0, 1)));
    returning.looked();
    assert_eq!(
        returning.waiting(),
        2,
        "both wait: Line::renew in crates/hive/src/daemon/hub/fold/line.rs"
    );
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(
        returning.order(),
        [10, 0, 1],
        "in the order in which they came"
    );
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// A hook that gives the log nothing, here one of a point that the adapter does not read, brings no session
/// back, so nobody reads the events of its session. It passes the hooks of other runs that wait, and waits
/// behind one of its own, which may change what it gives.
#[test]
fn a_hook_that_gives_the_log_nothing_brings_no_session_back() {
    let (returning, running) = Returning::with_its_queue("fold-line-nothing", 2);
    let says_nothing = |n: usize, session: usize| {
        let (stamp, input) = late(&returning.bench, &returning.sessions[session], n);
        let input = with(&input, "hook_event_name", "Notification");
        answer(&returning.hub, waits_for(&returning.hub, &stamp, &input))
    };
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    for (n, holds) in [(20, false), (21, true)] {
        let first = holds.then(|| answer(&returning.hub, returning.hands(0, 0)));
        if first.is_some() {
            read.recv_timeout(WAIT).expect("the events are read");
        }
        let events = returning.noted.read();
        assert_eq!(
            says_nothing(n, 1).recv_timeout(WAIT),
            Ok(200),
            "it waits for none of another run: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
        );
        assert_eq!(
            returning.noted.read(),
            events,
            "nobody read an event: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
        );
        let Some(first) = first else { continue };
        let behind = says_nothing(22, 0);
        returning.looked();
        assert_eq!(returning.waiting(), 2, "it waits behind one of its run");
        gate.open();
        for answer in [first, behind] {
            assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
        }
    }
    assert_eq!(returning.order(), [0]);
    let _ = running.stop().expect("the writer stops");
}

/// `input` with `value` as its field `name`.
fn with(input: &str, name: &str, value: &str) -> String {
    let mut input: Value = serde_json::from_str(input).expect("the input of a hook");
    input[name] = value.into();
    input.to_string()
}

/// What a hook gives is asked once the earlier ones of its run are taken. The end of a session waits, and the
/// start that takes the session up again comes behind it: over the tree of that moment it gives nothing, as the
/// session stands. It waits, and the log holds the resume.
#[test]
fn what_a_hook_gives_is_asked_once_the_earlier_ones_are_taken() {
    let (returning, running) = Returning::with_its_queue("fold-line-gives", 1);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = vec![answer(&returning.hub, returning.hands(0, 0))];
    read.recv_timeout(WAIT).expect("the events are read");
    let end = (returning.sessions[0].iter())
        .find(|(_, input)| input.contains("SessionEnd"))
        .expect("the session has an end");
    let end = with(&end.1, "session_id", "another");
    // The end waits behind the start of a session that nobody knows.
    for (n, input) in [start_of("child"), end, start_of("another")]
        .iter()
        .enumerate()
    {
        let n = u8::try_from(n + 1).expect("a few hooks");
        let stamp = Stamp {
            at: after(returning.bench.clock.now(), i64::from(n) + 1),
            seed: [6 + n; 16],
        };
        answers.push(answer(
            &returning.hub,
            waits_for(&returning.hub, &stamp, input),
        ));
    }
    returning.looked();
    assert_eq!(
        returning.waiting(),
        4,
        "each waits, the last behind the end: Look::waits in crates/hive/src/daemon/hub/fold/line.rs"
    );
    gate.open();
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    let log = texts(&lock(&returning.hub));
    let came = ["session.ended", "session.resumed"].map(|kind| {
        log.iter()
            .rposition(|text| text.contains(&format!(r#""kind":"{kind}""#)))
    });
    assert!(
        came[0].is_some() && came[0] < came[1],
        "the session ends and goes on: {came:?}"
    );
    let _ = running.stop().expect("the writer stops");
}

/// The job of the first hook of a session fails, and every later one goes on: the next of its session after a read
/// of its own, as the session is folded still, then the start of a session that nobody knows, and the hooks of two
/// other sessions that come back.
#[test]
fn a_hook_that_fails_lets_every_later_one_go_on() {
    let (returning, running) = Returning::with_its_queue("fold-line-still", 3);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let hands = |session: usize, n: usize| answer(&returning.hub, returning.hands(session, n));
    let mut answers = vec![hands(0, 0), hands(0, 1)];
    read.recv_timeout(WAIT).expect("the events are read");
    answers.push(returning.starts("child", 7));
    answers.extend([hands(1, 2), hands(2, 3)]);
    returning.looked();
    assert_eq!(returning.waiting(), 5, "each waits");
    returning.noted.fails_a_job.store(true, Ordering::SeqCst);
    gate.open();
    let failed = answers[0].recv_timeout(WAIT).expect("it is answered");
    assert!(failed >= 500, "the job of the first fails: {failed}");
    for answer in &answers[1..] {
        assert_eq!(
            answer.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Turn::takes in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [1, 2, 3], "in their order");
    assert_eq!(
        returning.noted.by_jobs.load(Ordering::SeqCst),
        0,
        "no job of the writer read an event: Turn::takes in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// A hook of the spool brings its session back, whose end is two days old, so a step folds it again at once, while
/// the events of another session are read. A second hook of the first, which waits behind both, finds it folded and
/// waits for a read of its own.
#[test]
fn a_session_that_folds_again_while_a_hook_of_it_waits_is_read_again() {
    let (returning, running) = Returning::with_its_queue("fold-line-twice", 2);
    let (gates, read) = Gate::before_the_first::<2>(&returning.hub);
    let old = |n: usize| {
        let (stamp, input) = returning.old(0, n);
        answer(&returning.hub, waits_for(&returning.hub, &stamp, &input))
    };
    let answers = [
        old(0),
        answer(&returning.hub, returning.hands(1, 1)),
        returning.starts("child", 7),
        old(2),
    ];
    read.recv_timeout(WAIT).expect("the events are read");
    returning.looked();
    assert_eq!(returning.waiting(), 4, "each waits");
    gates[0].open();
    read.recv_timeout(WAIT)
        .expect("those of the other are read");
    assert_eq!(answers[0].recv_timeout(WAIT), Ok(200), "the hook is taken");
    let stood = folded(&lock(&returning.hub));
    searched(&mut lock(&returning.hub));
    let rows = step_apart(&returning.hub).expect("the step folds the session again");
    assert!(rows.kept_now().0.is_ok(), "the job of the rows ends");
    assert!(folded(&lock(&returning.hub)) > stood, "it folded again");
    gates[1].open();
    for answer in &answers[1..] {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(returning.order(), [0, 1, 2], "in their order");
    assert_eq!(
        returning.noted.by_jobs.load(Ordering::SeqCst),
        0,
        "no job of the writer read an event: Turn::takes in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// The kinds of a hook that asks: a call at whose point every rule fails open, one whose point a rule closes, and a
/// permission that a rule holds for the person.
#[derive(Clone, Copy, Debug)]
enum Asking {
    Open,
    Closed,
    Permission,
}

/// What becomes of a hook that asks in a session that Hive launched, which waits until its events are read where the
/// session folded, and else behind a job of the writer. Its handler gave up meanwhile where it `is_late`. It gives
/// the status of the answer, and what the log took.
fn asks(asking: Asking, folds: bool, is_late: bool) -> (u16, Vec<String>) {
    let sessions = vec![of_the_step(PROMPTED[0])];
    let (returning, running) =
        Returning::beside("fold-line-asks", (sessions, folds), its_queue, |_| {});
    let hooks = &returning.sessions[0];
    let home = TestHome::new("fold-line-rules").expect("a home of the test");
    let (rules, point) = match asking {
        Asking::Open => (
            first_and(&home, Unreachable::Open, Does::Refuses),
            "PreToolUse",
        ),
        Asking::Closed => (
            first_and(&home, Unreachable::Closed, Does::Refuses),
            "PreToolUse",
        ),
        Asking::Permission => {
            let reason = WHY.to_owned();
            let at = Point::PermissionRequested;
            let rules = one_rule(&home, "holds", at, Some("Bash"), Act::Hold { reason });
            (rules, "PermissionRequest")
        }
    };
    let stood = {
        let mut hub = lock(&returning.hub);
        let (tested, _) = hive_claude::versions::TESTED[0];
        hub.launched_by(Launched::with(&id_of(hooks), tested));
        hub.ruled_by(rules, WITHIN);
        texts(&hub).len()
    };
    let (stamp, prompt) = late(&returning.bench, hooks, 0);
    let mut input: Value = serde_json::from_str(&prompt).expect("the input of a hook");
    input["hook_event_name"] = point.into();
    input["tool_name"] = "Bash".into();
    input["tool_use_id"] = "toolu_asks".into();
    input["tool_input"] = json!({ "command": "just test" });
    let hands = || {
        let waiting = waits_for(&returning.hub, &stamp, &input.to_string());
        answer(&returning.hub, waiting)
    };
    let passes = || {
        if is_late {
            let clock = &returning.bench.clock;
            clock.set(after(clock.now(), 2_000));
        }
    };
    let answer = if folds {
        let (gate, read) = Gate::before_the_lines(&returning.hub);
        let answer = hands();
        read.recv_timeout(WAIT).expect("the events are read");
        passes();
        gate.open();
        answer
    } else {
        let (go, held) = stands(&returning.hub);
        held.recv_timeout(WAIT).expect("the writer is held");
        let answer = hands();
        passes();
        drop(go);
        answer
    };
    let status = answer.recv_timeout(WAIT).expect("the hook is answered");
    let _ = running.stop().expect("the writer stops");
    let log = texts(&lock(&returning.hub)).split_off(stood);
    (status, log)
}

/// A hook that asks and has to wait for the read of its session has the answer of the rules where the read ends in
/// time, and the log holds the decision. Where its handler gave up meanwhile, no rule is asked and nothing is
/// answered, and the log holds the hook and no decision: the harness went on, or the handler refused in the name of
/// the rule that closes the point (`cli/hook`). Both are what comes of it behind any busy writer.
#[test]
fn a_hook_that_asks_has_its_answer_in_time_or_none_as_behind_any_busy_writer() {
    for asking in [Asking::Open, Asking::Closed, Asking::Permission] {
        for is_late in [false, true] {
            let case = format!("{asking:?}, late {is_late}");
            let (status, log) = asks(asking, true, is_late);
            let of = |kind: &str| {
                let kind = format!(r#""kind":"{kind}""#);
                log.iter().filter(|text| text.contains(&kind)).count()
            };
            let hook = match asking {
                Asking::Permission => of("permission.requested"),
                _ => of("tool.called"),
            };
            assert_eq!(hook, 1, "{case}: the log holds the hook: {log:?}");
            let decided = (status, of("rule.decided"));
            let expected = if is_late { (503, 0) } else { (200, 1) };
            assert_eq!(decided, expected, "{case}: {log:?}");
            assert_eq!(
                (status, log),
                asks(asking, false, is_late),
                "{case}: as in a hub that never folds"
            );
        }
    }
}

/// The stop has the hooks that wait go to the writer in their order, though the events of a session are read
/// still and nobody reads those of two others, and one whose look is queued behind them. It ends once the writer
/// took each.
#[test]
fn the_stop_has_the_writer_take_every_hook_that_waits() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-let-go", 3, noting(QUEUE_OF_JOBS), |_| {});
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let hands = |session: usize, n: usize| answer(&returning.hub, returning.hands(session, n));
    let mut answers: Vec<_> = [(0, 0), (0, 1), (1, 2), (2, 3)]
        .map(|(session, n)| hands(session, n))
        .into();
    read.recv_timeout(WAIT).expect("the events of one are read");
    returning.looked();
    assert_eq!(returning.waiting(), 4, "four wait");
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    answers.push(hands(0, 4));
    let handed = keeper.asked().len();
    let stop = stop_of(&returning);
    until("the stop waits for the writer", || {
        keeper.asked().len() > handed
    });
    drop(go);
    assert_eq!(
        stop.recv_timeout(WAIT),
        Ok(()),
        "the stop goes on, and waits for no read: Line::let_go in crates/hive/src/daemon/hub/fold/line.rs"
    );
    assert_eq!(returning.waiting(), 0, "none waits as it goes on");
    let _ = running.stop().expect("the writer stops");
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(returning.order(), [0, 1, 2, 3, 4], "in their order");
    gate.open();
    assert!(
        read.try_recv().is_err(),
        "nobody reads once the daemon stops: Line::serve in crates/hive/src/daemon/hub/fold/line.rs"
    );
}

/// The stop begins while the turn of the last hook has it out of the line and asks whether it brings its session
/// back. The stop finds nobody waiting and goes on, and the writer ends next. The hook is taken in the job of that
/// turn, since a job behind a read would find no writer any more.
#[test]
fn a_hook_whose_turn_asks_as_the_daemon_stops_is_taken() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-stop-asks", 2, noting(QUEUE_OF_JOBS), |_| {});
    let (gates, read) = Gate::before_the_first::<2>(&returning.hub);
    let answers =
        [(0, 0), (1, 1)].map(|(session, n)| answer(&returning.hub, returning.hands(session, n)));
    read.recv_timeout(WAIT).expect("the events are read");
    // The writer stands before the turn of the first hook, and then between it and that of the last.
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    let handed = keeper.asked().len();
    gates[0].open();
    until("the turn of the first is handed", || {
        keeper.asked().len() > handed
    });
    let (goes, stood) = stands(&returning.hub);
    drop(go);
    stood.recv_timeout(WAIT).expect("the writer is held again");
    assert_eq!(returning.waiting(), 1, "the last alone waits");
    let viewed = Arc::clone(&lock(&returning.hub).viewed);
    let view = lock(&viewed);
    drop(goes);
    until("the turn has the last", || returning.waiting() == 0);
    assert_eq!(
        stop_of(&returning).recv_timeout(WAIT),
        Ok(()),
        "the stop goes on"
    );
    let ends = thread::spawn(move || running.stop());
    drop(view);
    let store = ends.join().expect("the stop of the writer ends");
    let _ = store.expect("the writer stops");
    gates[1].open();
    for answer in &answers {
        assert_eq!(
            answer.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Turn::takes in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [0, 1], "in their order");
    assert_eq!(returning.waiting(), 0, "none waits");
}

/// The stop begins while the queue of the writer, which holds one job, is full, and the events of a session are
/// read. It waits for room, has the writer take each hook that waits and the one whose look fills the queue, and
/// goes on.
#[test]
fn the_stop_goes_on_where_the_queue_is_full() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-stop-full", 2, noting(NonZeroUsize::MIN), |_| {});
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut answers = Vec::new();
    for (n, session) in [0, 0, 1].into_iter().enumerate() {
        answers.push(answer(&returning.hub, returning.hands(session, n)));
        until("the hook waits in the line", || returning.waiting() > n);
    }
    read.recv_timeout(WAIT).expect("the events are read");
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    answers.push(answer(&returning.hub, returning.hands(1, 3)));
    let (stamp, input) = late(&returning.bench, &returning.sessions[0], 4);
    let refused = at_the_door(&returning.hub, &stamp, &input).map(|_| ());
    assert_eq!(refused.expect_err("the queue is full").status, 503);
    let handed = keeper.asked().len();
    let stop = stop_of(&returning);
    until("the stop waits for room", || keeper.asked().len() > handed);
    drop(go);
    assert_eq!(
        stop.recv_timeout(WAIT),
        Ok(()),
        "the stop goes on: Line::let_go in crates/hive/src/daemon/hub/fold/line.rs"
    );
    let _ = running.stop().expect("the writer stops");
    for answer in &answers {
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
    }
    assert_eq!(returning.order(), [0, 1, 2, 3], "in their order");
    gate.open();
}

/// The look of a hook is queued as the stop begins, and its session is folded. The stop finds nobody waiting and goes
/// on, and the hook goes in the job of its look, as does one of another folded session that comes later.
#[test]
fn a_hook_that_looks_after_the_stop_began_is_taken() {
    let (returning, running) = Returning::with_its_queue("fold-line-joins-late", 2);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let (go, held) = stands(&returning.hub);
    held.recv_timeout(WAIT).expect("the writer is held");
    let hook = answer(&returning.hub, returning.hands(0, 0));
    assert_eq!(
        stop_of(&returning).recv_timeout(WAIT),
        Ok(()),
        "the stop goes on: Line::let_go in crates/hive/src/daemon/hub/fold/line.rs"
    );
    let later = answer(&returning.hub, returning.hands(1, 1));
    drop(go);
    let _ = running.stop().expect("the writer stops");
    for hook in [hook, later] {
        assert_eq!(
            hook.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Line::wait in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [0, 1]);
    assert_eq!(returning.waiting(), 0, "none waits");
    assert!(read.try_recv().is_err(), "nobody reads for them");
    gate.open();
}

/// The job of the first hook of a session fails once the stop began, and the second waited for it. Nobody reads for
/// the second any more, so its job reads the events itself, and the stop goes on.
#[test]
fn a_hook_behind_one_that_fails_as_the_daemon_stops_is_taken() {
    let (returning, running) = Returning::with_its_queue("fold-line-stop-fails", 1);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let answers: Vec<_> = (0..2)
        .map(|n| answer(&returning.hub, returning.hands(0, n)))
        .collect();
    read.recv_timeout(WAIT).expect("the events are read");
    returning.looked();
    returning.noted.fails_a_job.store(true, Ordering::SeqCst);
    assert_eq!(
        stop_of(&returning).recv_timeout(WAIT),
        Ok(()),
        "the stop goes on: Turn::takes in crates/hive/src/daemon/hub/fold/line.rs"
    );
    let failed = answers[0].recv_timeout(WAIT).expect("it is answered");
    assert!(failed >= 500, "the job of the first fails: {failed}");
    assert_eq!(
        answers[1].recv_timeout(WAIT),
        Ok(200),
        "the second is taken"
    );
    assert_eq!(returning.order(), [1]);
    gate.open();
    let _ = running.stop().expect("the writer stops");
}

/// An event of the run of `text` that names none of its sessions and agents, with an id of its own.
fn of_its_run(text: &str, n: usize) -> String {
    let mut event: Value = serde_json::from_str(text).expect("an event");
    let fields = event.as_object_mut().expect("the fields of an event");
    for name in ["session", "agent", "turn"] {
        let _ = fields.remove(name);
    }
    event["kind"] = "later.thing".into();
    event["id"] = format!("01b90000-0000-7000-8ffc-{n:012}").into();
    event.to_string()
}

/// The rows name the run of every session that folded, by which its hooks wait: of every golden log, each
/// with its sessions and runs ended, the run under which a hub that never folds shows the session. So none
/// passes one of another session of its run, also where the run absorbed another one or the session folded
/// as a part of its agent, and those of two groups pass each other.
#[test]
fn the_rows_name_the_run_of_every_session_that_folded() {
    let (mut parts, mut together, mut apart) = (0, 0, 0);
    for (name, mut log) in logs() {
        log.texts.extend(ends_of(&log.texts, 0).1);
        let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
        let mut bench = Bench::new("fold-line-runs", at);
        bench.append(&log.texts);
        let whole = bench.hub(false);
        let shown: Vec<_> = {
            let followers = whole.projections();
            let tree = tree_of(&followers);
            (sessions_of(tree).into_iter())
                .filter_map(|session| Some((session, tree.run_and_agent(session)?.0)))
                .collect()
        };
        bench.back(whole);
        let mut hub = bench.hub(true);
        fold_all(&mut hub);
        let rows = &hub.fold.as_ref().expect("the hub folds").joined;
        let of: Vec<_> = (shown.iter())
            .filter_map(|(session, run)| {
                let key = Key::Session(*session);
                let folded = rows.found(&key).expect("the rows read");
                let group = folded.first()?.group;
                let of = Of::folded(key, &folded, rows.as_ref()).expect("the rows read");
                let runs = of.runs.as_ref().expect("the runs of the session");
                assert!(
                    runs.contains(run),
                    "{name}: {session} stands in {run}: {of:?}: Of::folded in \
                     crates/hive/src/daemon/hub/fold/line.rs"
                );
                parts += usize::from(runs.contains(&group) && group != *run);
                Some((of, group, *run))
            })
            .collect();
        for (at, (later, its_group, run)) in of.iter().enumerate() {
            for (earlier, group, before) in &of[..at] {
                if run == before {
                    together += 1;
                    assert!(!later.may_pass(earlier), "{name}: both are of {run}");
                } else if its_group != group {
                    apart += 1;
                    assert!(later.may_pass(earlier), "{name}: {later:?}, {earlier:?}");
                }
            }
        }
    }
    assert!(
        parts > 0 && together > 0 && apart > 0,
        "the logs hold each: {parts} of a group that another run names, {together} pairs of one run, \
         {apart} of two"
    );
}

/// Where the writer stops while the events of a session are read, it does not wait for them, and every hook that
/// waits ends as one that it never took: another of the session, the start of a session that nobody knows and the
/// hook of a third that comes back. Were the first to end alone, the later ones would stand before it once it
/// comes again of the spool.
#[test]
fn the_writer_stops_while_a_session_comes_back() {
    let (returning, running) = Returning::with_its_queue("fold-line-stops", 2);
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let hands = |session: usize, n: usize| answer(&returning.hub, returning.hands(session, n));
    let mut answers = vec![hands(0, 0), hands(0, 1)];
    read.recv_timeout(WAIT).expect("the events are read");
    returning.takes_another(10);
    answers.push(returning.starts("child", 7));
    answers.push(hands(1, 2));
    returning.looked();
    let store = running.stop().expect("the writer stops");
    assert_eq!(returning.waiting(), 4, "the line stands still");
    gate.open();
    for answer in &answers {
        let status = answer.recv_timeout(WAIT).expect("the hook is answered");
        assert!(
            status >= 500,
            "the hook is not taken: {status}: Line::serve in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [10], "nothing more is kept");
    assert_eq!(returning.waiting(), 0, "no line stands");
    drop(store);
}

/// The writer does not run the job of a hook of the line, as where the store opens no transaction: every hook that
/// waits ends as not kept. They come again of the spool, with the start of a session that nobody knows behind them:
/// a line stands anew, and each is taken, in order.
#[test]
fn the_line_goes_on_after_a_job_that_the_writer_did_not_run() {
    let (returning, (keeper, running)) =
        Returning::of("fold-line-not-run", 2, noting(QUEUE_OF_JOBS), |_| {});
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let all = || {
        [(0, 0), (1, 1), (0, 2)]
            .map(|(session, n)| answer(&returning.hub, returning.hands(session, n)))
    };
    let answers = all();
    read.recv_timeout(WAIT).expect("the events are read");
    returning.looked();
    assert_eq!(returning.waiting(), 3, "each waits");
    keeper.loses_the_next();
    gate.open();
    for answer in &answers {
        let status = answer.recv_timeout(WAIT).expect("the hook is answered");
        assert!(status >= 500, "the hook is not kept: {status}");
    }
    assert_eq!(returning.waiting(), 0, "none waits");
    assert_eq!(returning.order(), [0; 0], "nothing is kept");
    // Each waits before the first is read, or the last could pass the hook of the other run.
    let (gate, read) = Gate::before_the_lines(&returning.hub);
    let mut again = Vec::from(all());
    read.recv_timeout(WAIT).expect("the events are read");
    again.push(returning.starts("child", 7));
    returning.looked();
    assert_eq!(returning.waiting(), 4, "each waits again");
    gate.open();
    for answer in &again {
        assert_eq!(
            answer.recv_timeout(WAIT),
            Ok(200),
            "the hook is taken: Line::serve in crates/hive/src/daemon/hub/fold/line.rs"
        );
    }
    assert_eq!(returning.order(), [0, 1, 2], "in their order");
    assert_eq!(returning.waiting(), 0, "none waits");
    let _ = running.stop().expect("the writer stops");
}

/// What a line read before the log took more of its session and a step folded it again is read anew:
/// the answers are those of a hub that never folded.
#[test]
fn what_was_read_before_a_second_fold_is_read_again() {
    let hooks = of_the_step(PROMPTED[0]);
    let (mut answers, mut asks) = (Vec::new(), Vec::new());
    for folds in [false, true] {
        let mut bench = Bench::new("fold-line-stale", hooks[0].0.at);
        let mut hub = bench.hub(folds);
        let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
            .expect("the writer of the store starts");
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let more = busy(&first_of(&hub, "turn.started"), 3);
        bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
        tick(&mut hub);
        let hub = Arc::new(Mutex::new(hub));
        let (stamp, input) = late(&bench, &hooks, 0);
        let writes = {
            let hub = Arc::downgrade(&hub);
            move || {
                let hub = hub.upgrade().expect("the hub stands");
                let written = lock(&hub).write(Box::new(move |writing| {
                    writing.writer().append(more).map(drop)
                }));
                let kept = written.expect("the writer takes the events").kept_now();
                with_the_log_followed(&hub, kept, Hub::written).expect("the events are kept");
                hub
            }
        };
        if folds {
            let writes = Mutex::new(Some(writes));
            comes(&hub, move |place| {
                if place != Place::Read {
                    return;
                }
                let Some(writes) = lock(&writes).take() else {
                    return;
                };
                let hub = writes();
                assert!(
                    !sessions_of(tree_of(&lock(&hub).projections())).is_empty(),
                    "the events bring the group back"
                );
                searched(&mut lock(&hub));
                let rows = step_apart(&hub).expect("the step folds the session again");
                assert!(rows.kept_now().0.is_ok(), "the job of the rows ends");
                assert!(folded(&lock(&hub)) > 0, "the session folded again");
            });
        } else {
            let _ = writes();
        }
        let answer = answer(&hub, waits_for(&hub, &stamp, &input));
        assert_eq!(answer.recv_timeout(WAIT), Ok(200), "the hook is taken");
        let mut hub = lock(&hub);
        if asks.is_empty() {
            asks = targets(&mut hub);
        }
        answers.push(answered(&mut hub, &asks));
        drop(hub);
        let _ = running.stop().expect("the writer stops");
    }
    same(
        &answers[1],
        &answers[0],
        "every answer: Before::still in crates/hive/src/daemon/hub/fold/before.rs",
    );
}

/// Of what was read, a run or a session stays that the log still gives so. One of which more came is let
/// go, and so is one whose read the most bytes stopped.
#[test]
fn what_was_read_stands_while_the_log_took_no_more_of_it() {
    let hooks = of_the_step(PROMPTED[0]);
    let mut bench = Bench::new("fold-line-still", hooks[0].0.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let (session, run) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let session = sessions_of(tree)[0];
        let (run, _) = tree.run_and_agent(session).expect("the run of the session");
        (session, run)
    };
    let turn = first_of(&hub, "turn.started");
    let read = |hub: &Hub<SqliteStore>, most: usize| {
        let mut before = Before::at_most(most);
        for key in [Key::Session(session), Key::Run(run)] {
            before.read(&hub.reader, key).expect("the log reads");
        }
        before
    };
    // Whether the session stays, and whether the run does.
    let stays = |hub: &Hub<SqliteStore>, before: Before| {
        let still = (before.still(&hub.reader)).expect("the log reads");
        [Key::Session(session), Key::Run(run)].map(|key| still.has(&key))
    };
    let (whole, cut) = (read(&hub, usize::MAX), read(&hub, 0));
    let later: Timestamp = after(bench.clock.now(), 1_000);
    let another = r#"{"hook_event_name":"SessionStart","session_id":"another","cwd":"/work/shop","source":"startup"}"#;
    let stamp = Stamp {
        at: later,
        seed: [6; 16],
    };
    post(&bench, &mut hub, &stamp, another);
    assert_eq!(
        stays(&hub, whole),
        [true; 2],
        "more came of another session alone"
    );
    assert_eq!(
        stays(&hub, cut),
        [false; 2],
        "a read that the most bytes stopped"
    );
    let whole = read(&hub, usize::MAX);
    hub.grow(more_of(&turn, 1)).expect("the log takes an event");
    assert_eq!(stays(&hub, whole), [false; 2], "more came of the session");
    let whole = read(&hub, usize::MAX);
    hub.grow(vec![of_its_run(&turn, 1)])
        .expect("the log takes an event of the run");
    assert_eq!(
        stays(&hub, whole),
        [true, false],
        "more came of the run alone: Before::still in crates/hive/src/daemon/hub/fold/before.rs"
    );
}
