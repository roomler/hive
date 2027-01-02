//! The order of the locks of the hub, of its projections and of the jobs of the writer.
//!
//! The hub reads and moves its projections under its one lock. A job of the writer holds no lock of
//! the hub, and some of them read the projections or bring a folded group back into them. A call
//! that held the hub and waited for a job to let the projections go kept every other call waiting
//! with it, the hooks that need no projections among them. So whoever wants the projections takes the
//! turn at them first ([`Turn`]), and nobody waits for the turn while it holds the hub.
//!
//! The locks are taken in this order, and each may be left out:
//!
//! 1. the writer's view, and then the record of the inputs of the ends of turns. A job of the writer
//!    holds them across its work, and no call on the hub waits for them. Whoever waits for the answer
//!    of a job holds neither the turn nor the hub: the job may want the turn, and who has that the hub.
//! 2. the turn at the projections.
//! 3. the hub.
//! 4. the projections.
//! 5. the rows that wait for the writer and the screen of the keys (`fold.rs`), the hooks that wait for a
//!    session that comes back (`fold/line.rs`), the sessions that wait for their folder with what is known
//!    of the disk (`waiting.rs`), and the records of the
//!    takes, the twins and the answers and the watch of the harnesses, each of which a job takes for
//!    a moment and waits for nothing under it. The scheduler too, which only who has the turn takes.
//!
//! Whoever waits for one of them has none that comes after it, and a job of the writer holds nothing but the first
//! across its work. A debug build holds both where a lock is taken (`order.rs`), so a test that comes by a place
//! that breaks the order is red for it. A thread that acts toward a session by steer, which a turn off waits for, has
//! none of them over its act and waits for none. Whether the person turned steer off is no lock at all (`steered.rs`,
//! What a turn off waits for). It was one of the small ones, and a job by steer held it across its work: the job waited for
//! the turn, and a turn off that had the turn and the hub waited for the job, so the daemon stood still for good. So
//! it did where a part asked for it under the hub while a catch up that had the turn came for the hub.
//!
//! - **A job of the writer** takes the turn and then the projections, and never the hub ([`Apart`]).
//! - **A call on the hub** that needs the projections looks, under the lock of the hub, whether the
//!   turn is free. Where a job has it, the call lets the hub go, waits for the turn, and takes the hub
//!   again with the turn in its hand ([`with_the_turn`]). It keeps the turn until it ends, so no job
//!   takes the projections under it.
//! - **A call that needs no projections**, such as one that hands a hook to the writer, takes the hub
//!   alone and passes the calls that wait. That it asks for no projections is held in the debug
//!   build (`Hub::projections`).
//! - **A step of the fold** has the turn from its begin to its end, and the hub for its first and its
//!   last part alone ([`with_the_turn_kept`]). The rows of a group and what it frees grow with the
//!   longest session of the group, so the part between makes and frees them with the hub free: a
//!   session of 80,256 events held the hub for 0.3 s, and every hook with it. Nobody who needs the
//!   projections comes between the parts, as the turn is not theirs, so what does come, a hook handed
//!   to the writer among it, is as though it had come before the step.
//! - **A catch up after a kept job** has three parts as well (`follow.rs`): it may read far more of the
//!   log than the job wrote, and the hub is free meanwhile.
//! - **The turn goes in the order in which it was asked for.** Calls that follow one another without
//!   a pause would otherwise take it again and again before a job that waits for it, and with the job
//!   waits every hook behind it. Whoever lets it go wakes the next in the line alone: were all
//!   woken, a hundred that wait would come for the lock of the line at each turn, and all but one in
//!   vain.
//! - **While the hub writes its store itself**, as at the start of the daemon, a job runs inside the
//!   call that handed it, which has the turn already, so it takes none.

use core::ops::{ControlFlow, Deref, DerefMut};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::{self, Thread};

use hive_store::contract::Store;
use hive_store::log::follow::Followers;

use super::order::{Locked, Mark, Rank, comes_to};
use super::{Hub, lock};

/// The turn at the projections of a hub (the module doc).
#[derive(Default)]
pub(super) struct Turn {
    line: Mutex<Line>,
    /// Whether the jobs of the writer run on a thread of their own.
    apart: AtomicBool,
    /// How many times a thread that waited woke.
    #[cfg(test)]
    woken: core::sync::atomic::AtomicUsize,
    /// How many kept jobs had the projections catch up under the lock of the hub while the jobs ran
    /// on a thread of their own, which no caller has once the daemon serves (`follow.rs`).
    #[cfg(test)]
    pub(super) under_the_lock: core::sync::atomic::AtomicUsize,
}

/// Those who have the turn and who wait for it, by the numbers that they drew.
#[derive(Default)]
struct Line {
    /// The number that the next who asks draws.
    next: u64,
    /// The number whose turn it is. It is `next` where the turn is free.
    now: u64,
    /// The threads that wait, one for each number between the two, in their order. None leaves
    /// before its turn.
    waits: VecDeque<Thread>,
}

/// The turn at the projections, which goes to the next in the line with this.
pub(super) struct Has<'a> {
    turn: &'a Turn,
    _mark: Option<Mark>,
}

impl<'a> Has<'a> {
    fn of(turn: &'a Turn) -> Self {
        // A hub that writes its store itself has nobody beside it who waits for the turn.
        let _mark = turn.has_jobs_apart().then(|| Mark::at(Rank::Turn));
        Self { turn, _mark }
    }
}

impl Drop for Has<'_> {
    fn drop(&mut self) {
        let next = {
            let mut line = lock(&self.turn.line);
            line.now += 1;
            line.waits.pop_front()
        };
        if let Some(next) = next {
            next.unpark();
        }
    }
}

impl Turn {
    /// The jobs of the writer run on a thread of their own from now on.
    pub(super) fn jobs_run_apart(&self) {
        self.apart.store(true, Ordering::SeqCst);
    }

    /// Whether the jobs of the writer run on a thread of their own.
    pub(super) fn has_jobs_apart(&self) -> bool {
        self.apart.load(Ordering::SeqCst)
    }

    /// The turn of a job, once it is free, or none where the job runs inside a call on the hub.
    pub(super) fn of_a_job(&self) -> Option<Has<'_>> {
        self.has_jobs_apart().then(|| self.wait())
    }

    /// The turn, where it is free and nobody waits for it.
    fn free(&self) -> Option<Has<'_>> {
        let mut line = lock(&self.line);
        if line.next != line.now {
            return None;
        }
        line.next += 1;
        Some(Has::of(self))
    }

    /// The turn, once everyone who asked before has had it.
    fn wait(&self) -> Has<'_> {
        comes_to(Rank::Turn);
        let mut line = lock(&self.line);
        let drawn = line.next;
        line.next += 1;
        if line.now != drawn {
            line.waits.push_back(thread::current());
        }
        // A thread may wake before its turn, by a call to wake it that was meant for another wait.
        while line.now != drawn {
            drop(line);
            thread::park();
            #[cfg(test)]
            let _ = self.woken.fetch_add(1, Ordering::SeqCst);
            line = lock(&self.line);
        }
        Has::of(self)
    }
}

/// The projections of a hub for whoever holds no lock of it.
#[derive(Clone)]
pub(super) struct Apart {
    projections: Arc<Mutex<Followers>>,
    turn: Arc<Turn>,
}

impl Apart {
    /// The projections `projections`, with the turn at them.
    pub(super) fn of(projections: &Arc<Mutex<Followers>>, turn: &Arc<Turn>) -> Self {
        Self {
            projections: Arc::clone(projections),
            turn: Arc::clone(turn),
        }
    }

    /// The projections under their lock, where the turn at them and their lock are free.
    pub(super) fn try_lock(&self) -> Option<Held<'_>> {
        let apart = self.turn.has_jobs_apart();
        let turn = if apart { Some(self.turn.free()?) } else { None };
        let projections = match self.projections.try_lock() {
            Ok(projections) => projections,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let projections = Locked::by(|| projections);
        Some(Held {
            projections,
            _turn: turn,
        })
    }

    /// The projections under their lock, once the turn at them is free.
    pub(super) fn lock(&self) -> Held<'_> {
        let turn = self.turn.of_a_job();
        Held {
            projections: lock(&self.projections),
            _turn: turn,
        }
    }
}

/// The projections under their lock, with the turn at them, which goes after them.
pub(super) struct Held<'a> {
    projections: Locked<'a, Followers>,
    _turn: Option<Has<'a>>,
}

impl Deref for Held<'_> {
    type Target = Followers;

    fn deref(&self) -> &Followers {
        &self.projections
    }
}

impl DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut Followers {
        &mut self.projections
    }
}

/// Runs `call` on the hub under its lock, with the turn at its projections where `needs` says that
/// the call needs them. It waits for the turn with no lock of the hub held (the module doc).
pub fn with_the_turn<S: Store, T>(
    hub: &Mutex<Hub<S>>,
    needs: impl FnOnce(&Hub<S>) -> bool,
    call: impl FnOnce(&mut Hub<S>) -> T,
) -> T {
    let mut held = lock(hub);
    if !needs(&held) && held.turn.has_jobs_apart() {
        held.alone = true;
        let gave = call(&mut held);
        held.alone = false;
        return gave;
    }
    let turn = Arc::clone(&held.turn);
    let (mut held, taken) = with_its_turn(hub, held, &turn);
    let gave = call(&mut held);
    // The turn goes before the hub, so that the next call on the hub finds it free.
    drop(taken);
    gave
}

/// The hub under its lock, `held`, with `turn`, the turn at its projections: where somebody has the
/// turn, it lets the hub go, waits for the turn, and takes the hub again.
fn with_its_turn<'h, 't, S: Store>(
    hub: &'h Mutex<Hub<S>>,
    held: Locked<'h, Hub<S>>,
    turn: &'t Turn,
) -> (Locked<'h, Hub<S>>, Has<'t>) {
    let (mut held, taken) = match turn.free() {
        Some(taken) => (held, taken),
        None => {
            drop(held);
            let taken = turn.wait();
            (lock(hub), taken)
        }
    };
    held.alone = false;
    (held, taken)
}

/// Runs a call that needs the projections in three parts, with the turn at them from the first to
/// the last: `begin` on the hub under its lock, `apart` with what it gave and no lock of the hub, and
/// `end` on the hub again. Where `begin` breaks, the call ends with what it gave. Until the end no
/// other call and no job of the writer takes the projections, so `end` finds them as `apart` left
/// them, and what `begin` took of the hub for them still holds. The calls that need none take the
/// hub between the parts (the module doc).
pub(super) fn with_the_turn_kept<S: Store, A, B, T>(
    hub: &Mutex<Hub<S>>,
    begin: impl FnOnce(&mut Hub<S>) -> ControlFlow<T, A>,
    apart: impl FnOnce(A) -> B,
    end: impl FnOnce(&mut Hub<S>, B) -> T,
) -> T {
    let held = lock(hub);
    let turn = Arc::clone(&held.turn);
    let (mut held, taken) = with_its_turn(hub, held, &turn);
    let gave = match begin(&mut held) {
        ControlFlow::Break(gave) => gave,
        ControlFlow::Continue(begun) => {
            drop(held);
            let made = apart(begun);
            held = lock(hub);
            held.alone = false;
            end(&mut held, made)
        }
    };
    // The turn goes before the hub, as in [`with_the_turn`].
    drop(taken);
    gave
}

/// Has the turn at the projections of `hub` while `call` runs, with the hub free, as the work between the
/// two parts of [`with_the_turn_kept`] has it.
#[cfg(test)]
pub(crate) fn has_the_turn<S: Store, T>(hub: &Mutex<Hub<S>>, call: impl FnOnce() -> T) -> T {
    let turn = Arc::clone(&lock(hub).turn);
    let _has = turn.wait();
    call()
}

/// Who waits for the turn at the projections, for a test of the calls ([`while_a_job_has_them`]).
#[cfg(test)]
pub struct Waiting(Arc<Turn>);

#[cfg(test)]
impl Waiting {
    /// How many wait for the turn behind the one that has it.
    pub fn count(&self) -> u64 {
        let line = lock(&self.0.line);
        (line.next - line.now).saturating_sub(1)
    }
}

/// Runs `meanwhile` while this thread has the projections of `hub` as a job of the writer has them,
/// for a test of the calls that come meanwhile.
#[cfg(test)]
pub fn while_a_job_has_them<S: Store, T>(
    hub: &Mutex<Hub<S>>,
    meanwhile: impl FnOnce(&Waiting) -> T,
) -> T
where
    S::Reader: Send + Sync,
{
    let (apart, turn) = {
        let hub = lock(hub);
        (hub.projections_apart(), Arc::clone(&hub.turn))
    };
    let _projections = apart.lock();
    meanwhile(&Waiting(turn))
}

#[cfg(test)]
mod tests {
    use core::ops::ControlFlow;
    use core::time::Duration;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;

    use hive_api::contract::door::Asked;
    use hive_core::time::Timestamp;
    use hive_store::contract::MemoryStore;

    use super::super::testing::{PORT, hub_with};
    use super::super::{Given, Hub, Request, Served, lock};
    use super::{Turn, with_the_turn, with_the_turn_kept};
    use crate::daemon::hook_key::{Ask, Keys};
    use crate::daemon::keep::testing::Holding;

    /// The most that a test waits for another thread, which only a call that never ends reaches.
    const WAIT: Duration = Duration::from_secs(30);

    /// The input of a hook that starts a session.
    const STARTS: &str = r#"{"hook_event_name":"SessionStart","session_id":"first","cwd":"/work/shop","source":"startup"}"#;

    /// A hub whose jobs run apart, and the bearer of its token.
    fn served() -> (Arc<Mutex<Hub<MemoryStore>>>, String) {
        served_with(Given::default())
    }

    /// [`served`], with what `given` gives the hub beside its token.
    fn served_with(given: Given) -> (Arc<Mutex<Hub<MemoryStore>>>, String) {
        let mut hubbed = hub_with(7, |parts, token| {
            let given = Given {
                token: Some(token),
                ..given
            };
            Hub::with(parts, given)
        });
        let _ = hubbed
            .hub
            .hand_over(Holding::start)
            .expect("the keeper starts");
        (Arc::new(Mutex::new(hubbed.hub)), hubbed.token)
    }

    /// Holds the projections of `hub` as a job of the writer does until the sender given goes, on a
    /// thread of its own: the sender, and whether the thread let them go.
    fn held_by_a_job(
        hub: &Mutex<Hub<MemoryStore>>,
    ) -> (mpsc::Sender<()>, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let apart = lock(hub).projections_apart();
        let let_go = Arc::new(AtomicBool::new(false));
        let (held, holding) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        let job = {
            let let_go = Arc::clone(&let_go);
            thread::spawn(move || {
                let projections = apart.lock();
                let _ = held.send(());
                let _ = released.recv_timeout(WAIT);
                let_go.store(true, Ordering::SeqCst);
                drop(projections);
            })
        };
        holding
            .recv_timeout(WAIT)
            .expect("the job has the projections");
        (release, let_go, job)
    }

    /// While a job of the writer has the projections, a call on the hub that needs them waits with
    /// the hub free: a hook that the door admits is handed to the writer meanwhile. The call runs
    /// once the job let the projections go. A call that waited for the projections under the lock of
    /// the hub held every hook for as long as the job read a long session, 6.3 s on one machine.
    #[test]
    fn a_hook_is_handed_while_a_call_waits_for_the_projections_that_a_job_has() {
        let (hub, token) = served();
        let (release, let_go, job) = held_by_a_job(&hub);
        let (asks, asked) = mpsc::channel::<()>();
        let reads = {
            let (hub, let_go) = (Arc::clone(&hub), Arc::clone(&let_go));
            thread::spawn(move || {
                let needs = |_: &Hub<MemoryStore>| {
                    let _ = asks.send(());
                    true
                };
                with_the_turn(&hub, needs, |hub| {
                    let _ = hub.projections().at();
                    let_go.load(Ordering::SeqCst)
                })
            })
        };
        asked.recv_timeout(WAIT).expect("the call has the hub");
        let (answer, answers) = mpsc::channel();
        let hooks = {
            let hub = Arc::clone(&hub);
            thread::spawn(move || {
                let host = format!("127.0.0.1:{PORT}");
                let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
                let request = Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &headers,
                    body: STARTS.as_bytes(),
                };
                let needs = |hub: &Hub<MemoryStore>| {
                    hub.needs_projections(&Asked {
                        method: request.method,
                        path: request.path,
                        headers: &headers,
                    })
                };
                let served = with_the_turn(&hub, needs, |hub| hub.serve(&request));
                let _ = answer.send(matches!(served, Served::Waits(_)));
            })
        };
        let handed = answers.recv_timeout(WAIT).expect("the hook is served");
        assert!(handed, "the hook waits for its job alone");
        assert!(
            !let_go.load(Ordering::SeqCst),
            "the hook is handed while the job still has the projections"
        );
        drop(release);
        assert!(
            reads.join().expect("the call ends"),
            "the call runs once the job let the projections go"
        );
        job.join().expect("the job ends");
        hooks.join().expect("the hook ends");
    }

    /// What a harness posts needs no projections, but a hook with the previous key of the hooks
    /// within its grace, which asks for the sessions that stand. Every route of the API needs them.
    #[test]
    fn what_a_harness_posts_needs_no_projections_but_a_hook_with_the_previous_key() {
        let keys = Keys::none();
        let key = |ask, seed: u8| {
            let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
            let key = (keys.give(ask, at, PORT, || Some([seed; 32]))).expect("the key is given");
            format!("Bearer {}", key.expect("a key").as_str())
        };
        let previous = key(Ask::Give, 3);
        let standing = key(Ask::Turn, 4);
        let (hub, token) = served_with(Given {
            hook_keys: Some(Arc::new(keys)),
            ..Given::default()
        });
        let host = format!("127.0.0.1:{PORT}");
        for (method, path, bearer, needs) in [
            ("POST", "/hooks/claude-code", token.as_str(), false),
            ("POST", "/statusline/claude-code", token.as_str(), false),
            (
                "POST",
                "/telemetry/claude-code/v1/logs",
                token.as_str(),
                false,
            ),
            ("POST", "/hooks/claude-code", "Bearer another", false),
            ("POST", "/hooks/claude-code", standing.as_str(), false),
            ("POST", "/hooks/claude-code", previous.as_str(), true),
            ("GET", "/v1/runs", token.as_str(), true),
        ] {
            let headers = [("Host", host.as_str()), ("Authorization", bearer)];
            let asked = Asked {
                method,
                path,
                headers: &headers,
            };
            assert_eq!(
                lock(&hub).needs_projections(&asked),
                needs,
                "{method} {path}, {bearer}"
            );
        }
    }

    /// A call that needs the projections keeps the turn at them until it ends, so that no job takes
    /// them under it, and lets it go then.
    #[test]
    fn a_call_has_the_turn_until_it_ends() {
        let (hub, _) = served();
        let free = |hub: &Hub<MemoryStore>| hub.turn.free().is_some();
        assert!(!with_the_turn(&hub, |_| true, |hub| free(hub)));
        assert!(with_the_turn(&hub, |_| false, |hub| free(hub)));
        assert!(free(&lock(&hub)), "the turn is free after the call");
    }

    /// A call in three parts, as a step of the fold is one, has the turn in each of them, also while it
    /// holds no lock of the hub and in the last, where it hands over what it did, and lets it go then.
    #[test]
    fn a_call_in_three_parts_has_the_turn_in_each_of_them() {
        let (hub, _) = served();
        let turn = Arc::clone(&lock(&hub).turn);
        let taken = || turn.free().is_none();
        let had = with_the_turn_kept(
            &hub,
            |_| ControlFlow::<[bool; 3], _>::Continue(taken()),
            |begun| (begun, taken()),
            |_, (begun, apart)| [begun, apart, taken()],
        );
        assert_eq!(had, [true; 3], "the first part, the one between, the last");
        assert!(!taken(), "the turn is free after the call");
        let broke = with_the_turn_kept(
            &hub,
            |_| ControlFlow::<_, ()>::Break(taken()),
            |()| (),
            |_, ()| false,
        );
        assert!(
            broke,
            "a call that ends with its first part has the turn in it"
        );
        assert!(!taken(), "the turn is free after a call that ended so");
    }

    /// The turn goes to the job that waits for it, and not to a call that comes after the job: calls
    /// that follow one another without a pause kept a job waiting for up to 15.6 s.
    #[test]
    fn a_job_that_waits_has_the_turn_before_a_call_that_comes_after_it() {
        let (hub, _) = served();
        let (turn, apart) = {
            let hub = lock(&hub);
            (Arc::clone(&hub.turn), hub.projections_apart())
        };
        let of_a_call = turn.free().expect("nobody has the turn");
        let (release, released) = mpsc::channel::<()>();
        let job = thread::spawn(move || {
            let _projections = apart.lock();
            let _ = released.recv_timeout(WAIT);
        });
        while lock(&turn.line).next < 2 {
            thread::yield_now();
        }
        assert!(turn.free().is_none(), "a call has the turn");
        drop(of_a_call);
        assert!(turn.free().is_none(), "the job has it, or is the next");
        drop(release);
        job.join().expect("the job ends");
        assert!(turn.free().is_some(), "the turn is free after the job");
    }

    /// Lets the other threads run for a while, in which one that woke before its turn would show.
    fn others_run() {
        for _ in 0..1_000 {
            thread::yield_now();
        }
    }

    /// Has `count` threads wait for `turn`, which the caller has as the first that drew a number, in
    /// the order of their own, from 1 on. Each tells its number once it has the turn, and those that
    /// `panics` names panic with it.
    fn in_line(
        turn: &Arc<Turn>,
        count: u64,
        panics: fn(u64) -> bool,
    ) -> (mpsc::Receiver<u64>, Vec<thread::JoinHandle<()>>) {
        let (tells, told) = mpsc::channel();
        let threads = (1..=count).map(|n| {
            let (of_all, tells) = (Arc::clone(turn), tells.clone());
            let waits = thread::spawn(move || {
                let _has = of_all.wait();
                let _ = tells.send(n);
                others_run();
                assert!(!panics(n), "the test ends thread {n} with the turn");
            });
            while lock(&turn.line).next <= n {
                thread::yield_now();
            }
            waits
        });
        let threads = threads.collect();
        (told, threads)
    }

    /// Whoever lets the turn go wakes the next in the line and nobody else, and the line keeps its
    /// order to its end, also where one that has the turn panics.
    #[test]
    fn a_turn_that_goes_wakes_the_next_in_the_line_alone() {
        let ways: [fn(u64) -> bool; 2] = [|_| false, |n| n == 1 || n == 4];
        for panics in ways {
            let turn = Arc::new(Turn::default());
            let has = turn.free().expect("nobody has the turn");
            let (told, threads) = in_line(&turn, 8, panics);
            drop(has);
            for n in 1..=8 {
                assert_eq!(told.recv_timeout(WAIT), Ok(n), "who has the turn");
            }
            for (n, thread) in (1..).zip(threads) {
                assert_eq!(thread.join().is_err(), panics(n), "thread {n}");
            }
            let woken = turn.woken.load(Ordering::SeqCst);
            assert!(woken <= 8, "the eight that waited woke {woken} times");
            assert!(turn.free().is_some(), "the turn is free after them all");
        }
    }

    /// A thread that wakes before its turn waits on, and has the turn once it comes.
    #[test]
    fn a_thread_that_wakes_before_its_turn_waits_on() {
        let turn = Arc::new(Turn::default());
        let has = turn.free().expect("nobody has the turn");
        let (told, threads) = in_line(&turn, 2, |_| false);
        threads[1].thread().unpark();
        while turn.woken.load(Ordering::SeqCst) == 0 {
            thread::yield_now();
        }
        others_run();
        assert_eq!(told.try_recv(), Err(mpsc::TryRecvError::Empty));
        drop(has);
        for n in 1..=2 {
            assert_eq!(told.recv_timeout(WAIT), Ok(n), "who has the turn");
        }
        for thread in threads {
            thread.join().expect("the thread ends");
        }
    }

    /// A call that panics, in what it does or in whether it needs the projections, and a job that
    /// panics let the turn go, and the next call and the next job have it. A turn that stayed with
    /// one that panicked would keep every later call and every job waiting for ever.
    #[test]
    fn whoever_panics_lets_the_turn_go() {
        let (hub, _) = served();
        let apart = lock(&hub).projections_apart();
        let panics: [(&str, &dyn Fn()); 4] = [
            ("a call with the turn", &|| {
                with_the_turn::<_, ()>(&hub, |_| true, |_| panic!("the call"));
            }),
            ("a call without it", &|| {
                with_the_turn::<_, ()>(&hub, |_| false, |_| panic!("the call"));
            }),
            ("the question of a call", &|| {
                with_the_turn::<_, ()>(&hub, |_| panic!("the question"), |_| ());
            }),
            ("a job", &|| {
                let _projections = apart.lock();
                panic!("the job");
            }),
        ];
        for (who, panics) in panics {
            assert!(catch_unwind(AssertUnwindSafe(panics)).is_err(), "{who}");
            assert!(lock(&hub).turn.free().is_some(), "{who} let the turn go");
            with_the_turn(
                &hub,
                |_| true,
                |hub| {
                    let _ = hub.projections().at();
                },
            );
            let _ = apart.lock().at();
        }
    }

    /// Whoever has the turn finds the projections free: a job lets them go before the turn. The other
    /// way round a call that took the turn waited for them with the hub in its hand.
    #[test]
    fn a_job_lets_the_projections_go_before_the_turn() {
        /// How often a job comes and goes: far more than it takes to meet one between the two.
        const JOBS: usize = 20_000;
        let (hub, _) = served();
        let (turn, projections, apart) = {
            let hub = lock(&hub);
            (
                Arc::clone(&hub.turn),
                Arc::clone(&hub.followers),
                hub.projections_apart(),
            )
        };
        let ended = Arc::new(AtomicBool::new(false));
        let jobs = {
            let ended = Arc::clone(&ended);
            thread::spawn(move || {
                for _ in 0..JOBS {
                    drop(apart.lock());
                }
                ended.store(true, Ordering::SeqCst);
            })
        };
        let (mut had, mut held) = (0_u32, 0_u32);
        while !ended.load(Ordering::SeqCst) {
            if let Some(_has) = turn.free() {
                had += 1;
                held += u32::from(projections.try_lock().is_err());
            }
        }
        jobs.join().expect("the jobs end");
        assert_eq!(held, 0, "of {had} turns, those with the projections held");
    }

    /// Where the hub writes its store itself, a job runs inside the call that handed it, which has
    /// the turn, so the job takes the projections without it.
    #[test]
    fn a_job_inside_a_call_waits_for_no_turn() {
        let hubbed = hub_with(7, |parts, _| Hub::with(parts, Given::default()));
        let hub = Arc::new(Mutex::new(hubbed.hub));
        let (ran, runs) = mpsc::channel();
        let call = thread::spawn(move || {
            for needs in [false, true] {
                with_the_turn(
                    &hub,
                    |_| needs,
                    |hub| {
                        let _ = hub.projections_apart().lock().at();
                    },
                );
                let _ = ran.send(needs);
            }
        });
        for needs in [false, true] {
            assert_eq!(runs.recv_timeout(WAIT), Ok(needs), "the call ends");
        }
        call.join().expect("the calls end");
    }

    /// A call that says that it needs no projections and takes them all the same would wait for a
    /// job under the lock of the hub: the debug build says so.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "said that it needs no projections")]
    fn a_call_that_takes_the_projections_without_the_turn_is_told() {
        let (hub, _) = served();
        with_the_turn(
            &hub,
            |_| false,
            |hub| {
                let _ = hub.projections().at();
            },
        );
    }
}
