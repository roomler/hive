//! The conductor: the one order of a plan, kept across processes.
//!
//! A fake session that runs as a process asks the conductor before each step, and tells it when
//! the step is done, the answer of every hook included. The conductor grants one place at a time,
//! in the order of the plan, and sets the clock of the play to the time of the place before it
//! grants it. So a live play has the order of the bench.
//!
//! The conductor listens on a port of the loopback that the system hands out. A session finds it
//! by the variable `HIVE_FAKE_CONDUCTOR`, and speaks lines of JSON to it ([`Ask`], [`Grant`]). A
//! session whose connection to the conductor ends, ends: so no fake session outlives its runner,
//! whoever started it.
//!
//! Each wait of the conductor is one timeout, and reads no clock. It waits on a condition for what
//! the sessions say, as the mock server does, and writes a grant within the timeout of its socket,
//! each within its caller's wait. The end of the play writes the end to each session, wakes the
//! listener and waits for its close, within [`END_WAIT`] in all: each of those steps has its share
//! of it, as a timeout of its own.
//!
//! # What a place sends
//!
//! The plan pairs each wait with what it takes, and each stop that no wait takes with the script
//! that it ends ([`Plan::steers`]): the conductor pairs nothing of its own. Before the play it
//! plays the plan once on engines that say nothing, place by place as the bench plays it, each
//! wait given what the plan pairs with it, and so knows what each place sends. Every step that it
//! grants is done when its session says so. A stop that no wait takes ends its session, and the
//! later steps of that session and every later generation of it are granted to no one.
//!
//! What a place sends to a session is the caller's to send, on the standard input of the session,
//! once [`Conductor::play_to`] passed that place: what a wait takes, the steer of its drive or the
//! end of the workers, after the place before the wait, and a stop that no wait takes after the
//! place of its drive. So a session is sent what its wait takes as it comes to the wait, a
//! generation that starts after the drive among them, and the wait is then a step as any other.
//! Before the next place the conductor waits for the end of a session that a stop ended. So
//! `play_to` stops after a place that sends something, and its caller sends it before it calls
//! again.
//!
//! # No handle of a connection in another process
//!
//! The conductor reads and writes each connection through one socket, and clones none. On Windows
//! the socket that `accept` gives is not inherited by a child process, and the clone that
//! `try_clone` gives is, as measured. A session started after such a clone would hold the
//! connection of another session open after the conductor let it go, and that session would not
//! end with its conductor.
//!
//! The listener's own handle is not always its last one. On Linux a child process that another
//! thread starts holds a copy of every handle of this process from its fork to its exec, which
//! closes them, and a socket ends with its last handle: a listener closed then still takes a
//! connection, and resets it only as the child lets the copy go. So the thread of accept shuts its
//! listener down before it drops it, and Linux ends the listening at the shutdown, whatever handles
//! are left.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use hive_core::clock::SimulatedClock;
use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::process;
use crate::fake::engine::{Came, Engine, Next, Surfaces};
use crate::fake::native::Native;
use crate::fake::script::{Awaited, Step};
use crate::scenario::expand::{Plan, Steered};

/// What a session says to the conductor.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    /// The session is there and waits for its next place.
    Ready { session: String, turn_of: u64 },
    /// The session did the place.
    Done { session: String, turn_of: u64 },
}

/// What the conductor says to a session.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Grant {
    /// Do this place now.
    Go { turn_of: u64 },
    /// The play is over: end.
    End,
}

/// The most bytes of one line that the conductor reads from a session: an ask is a few dozen.
const LINE_MOST: u64 = 64 * 1024;

/// The most that the end of the play takes ([`Conductor::end`]): its writes of the end to each
/// session, the wake of its own listener and the wait for that listener to close, each within an
/// equal share of it. They are a few bytes and a close on the loopback, so the share is far past
/// what each takes, and the end of a play with any number of sessions has the one bound that a
/// caller counts. The thread that reads a session that asks after the end writes the end to it
/// within this bound as well, on its own.
pub const END_WAIT: Duration = Duration::from_secs(10);

/// The least share of [`END_WAIT`] that a step of the end has: a timeout of a socket is more than
/// nothing. Only a play of more than ten thousand sessions comes to it, and its end takes a
/// millisecond for each step.
const END_SHARE_LEAST: Duration = Duration::from_millis(1);

/// What a place of a plan is to the conductor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Turn {
    /// A step of the script at this index of the plan, and what the conductor does at it.
    Step { script: usize, then: Then },
    /// A drive or an event of Hive: the caller's, once the conductor passed the place.
    Other,
}

/// What the conductor does at a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Then {
    /// It grants the step and waits until the session says that the step is done.
    Done,
    /// It grants nothing: a stop ended the session before.
    Skip,
}

/// One thing that a place sends to a session, on its standard input.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Sent {
    /// The place after which it is sent.
    pub(crate) place: u64,
    /// The script, by its index in the plan, whose session it is sent to.
    pub(crate) script: usize,
    /// What it sends.
    pub(crate) came: Came,
    /// What the session does with it.
    pub(crate) took: Took,
}

/// What a session does with what a place sent it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Took {
    /// The wait of its next step takes it, at the next place: what that wait says, it says then.
    Kept,
    /// It ends the session at once: a stop that no wait takes.
    Stopped,
}

/// What a plan holds for the conductor and its caller before the play: what each place is, what
/// each place sends, and where each script starts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Schedule {
    /// Each place, from the place 1 on.
    pub(crate) turns: Vec<Turn>,
    /// The time of each place, from the place 1 on.
    pub(crate) times: Vec<Timestamp>,
    /// What the places send, in the order of the places.
    pub(crate) sent: Vec<Sent>,
    /// The place of the first step of each script, by its index in the plan, or none where a stop
    /// ended its session before that place.
    pub(crate) starts: Vec<Option<u64>>,
}

impl Schedule {
    /// Plays the plan once on engines that say nothing, one place at a time as the bench plays
    /// it, each wait given what the plan pairs with it, and notes what each place sends. A plan
    /// that cannot be played so is refused with why: a place that holds nothing or two things, a
    /// step that is not the step of its session at its place, a wait that the plan pairs with
    /// nothing.
    pub(crate) fn of(plan: &Plan) -> Result<Self, String> {
        if plan.sessions.len() != plan.scripts.len() || plan.steers.len() != plan.drives.len() {
            return Err(format!(
                "the plan knows {} sessions of its {} scripts, and pairs {} drives of its {}",
                plan.sessions.len(),
                plan.scripts.len(),
                plan.steers.len(),
                plan.drives.len()
            ));
        }
        let places = places_of(plan)?;
        let mut times = Vec::with_capacity(places.len());
        let mut turns = Vec::with_capacity(places.len());
        let mut sent = Vec::new();
        let mut engines: Vec<Engine> = plan
            .scripts
            .iter()
            .map(|script| Engine::new(script.clone(), Box::new(Native), Surfaces(Vec::new())))
            .collect();
        let mut starts: Vec<Option<u64>> = vec![None; plan.scripts.len()];
        // Whether a stop that no wait takes ended each script.
        let mut stopped = vec![false; plan.scripts.len()];
        // The drive that each wait takes, by its script and its step, and the drive at each place.
        let mut taken: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut drives: BTreeMap<u64, usize> = BTreeMap::new();
        for (at, ((place, _), steered)) in plan.drives.iter().zip(&plan.steers).enumerate() {
            drives.insert(place.turn_of, at);
            if let Some(Steered::Wait { script, step }) = steered {
                taken.insert((*script, *step), at);
            }
        }
        for (place, (at_ms, step_of)) in (1..).zip(places) {
            let time = i64::try_from(at_ms)
                .ok()
                .and_then(|at_ms| plan.start_ms.checked_add(at_ms))
                .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
                .ok_or_else(|| format!("the place {place} is at a time that no timestamp holds"))?;
            times.push(time);
            turns.push(match step_of {
                None => Turn::Other,
                Some((script, _)) if stopped[script] => Turn::Step {
                    script,
                    then: Then::Skip,
                },
                Some((script, step)) => {
                    let session = &plan.scripts[script].session;
                    let engine = &mut engines[script];
                    if engine.turn_of() != Some(place) {
                        return Err(format!(
                            "the place {place} is a step of the session {session}, which is at its place {:?} there",
                            engine.turn_of()
                        ));
                    }
                    starts[script].get_or_insert(place);
                    if let Step::Await(awaited) = plan.scripts[script].steps[step].step {
                        let came = came_of(plan, &taken, script, step, awaited)?;
                        engine.came(came.clone());
                        sent.push(Sent {
                            place: place - 1,
                            script,
                            came,
                            took: Took::Kept,
                        });
                    }
                    if !passes(engine, place) {
                        return Err(format!(
                            "the step of the session {session} at the place {place} waits for what the plan does not send it"
                        ));
                    }
                    Turn::Step {
                        script,
                        then: Then::Done,
                    }
                }
            });
            let ends = drives.get(&place).and_then(|at| plan.steers[*at]);
            if let Some(Steered::Ends { script }) = ends {
                if starts[script].is_some() && !stopped[script] {
                    engines[script].came(Came::Stop);
                    if engines[script].turn_of().is_some() {
                        return Err(format!(
                            "the stop at the place {place} does not end the session {}, whose next step waits for a stop",
                            plan.scripts[script].session
                        ));
                    }
                    sent.push(Sent {
                        place,
                        script,
                        came: Came::Stop,
                        took: Took::Stopped,
                    });
                }
                for ended in plan.ended_with(script) {
                    stopped[ended] = true;
                }
            }
        }
        Ok(Self {
            turns,
            times,
            sent,
            starts,
        })
    }

    /// The scripts that a failure at a place is about: the script of the step there, and each
    /// script that the place sends something to.
    pub(crate) fn about(&self, place: u64) -> Vec<usize> {
        let mut scripts: Vec<usize> = self
            .sent
            .iter()
            .filter(|sent| sent.place == place)
            .map(|sent| sent.script)
            .collect();
        if let Some(Turn::Step { script, .. }) = index_of(place).and_then(|at| self.turns.get(at)) {
            scripts.insert(0, *script);
        }
        scripts.dedup();
        scripts
    }
}

/// The index of a place in the lists of a schedule.
fn index_of(place: u64) -> Option<usize> {
    usize::try_from(place).ok()?.checked_sub(1)
}

/// The time of a place, with the script and the index of the step there where it is a step.
type PlaceOf = (u64, Option<(usize, usize)>);

/// The time of each place of a plan, from the place 1 on, with the script and the index of the
/// step there where it is a step.
fn places_of(plan: &Plan) -> Result<Vec<PlaceOf>, String> {
    let count = usize::try_from(plan.last)
        .map_err(|_| format!("the plan has {} places, more than a list holds", plan.last))?;
    let mut places: Vec<Option<PlaceOf>> = vec![None; count];
    let mut put = |place: u64, at_ms: u64, script: Option<(usize, usize)>, what: String| {
        let slot = index_of(place)
            .and_then(|at| places.get_mut(at))
            .ok_or_else(|| {
                format!(
                    "{what} has the place {place}, and the places of the plan are 1 to {}",
                    plan.last
                )
            })?;
        if slot.is_some() {
            return Err(format!(
                "{what} has the place {place}, which another thing of the plan has"
            ));
        }
        *slot = Some((at_ms, script));
        Ok(())
    };
    for (index, script) in plan.scripts.iter().enumerate() {
        for (step, timed) in script.steps.iter().enumerate() {
            put(
                timed.turn_of,
                timed.at_ms,
                Some((index, step)),
                format!("a step of the session {}", script.session),
            )?;
        }
    }
    for (place, _) in &plan.drives {
        put(place.turn_of, place.at_ms, None, "a drive".to_owned())?;
    }
    for (place, _) in &plan.hive {
        put(
            place.turn_of,
            place.at_ms,
            None,
            "an event of Hive".to_owned(),
        )?;
    }
    places
        .into_iter()
        .zip(1u64..)
        .map(|(place, at)| place.ok_or_else(|| format!("the plan has nothing at its place {at}")))
        .collect()
}

/// What a wait takes, as the plan pairs it: the steer of its drive, or the end of the workers,
/// which the plan puts before the wait.
fn came_of(
    plan: &Plan,
    taken: &BTreeMap<(usize, usize), usize>,
    script: usize,
    step: usize,
    awaited: Awaited,
) -> Result<Came, String> {
    if awaited == Awaited::Workers {
        return Ok(Came::WorkersEnded);
    }
    if awaited == Awaited::Answer {
        return Err(format!(
            "the session {} waits for the answer to a permission, and a scenario gives none",
            plan.scripts[script].session
        ));
    }
    let (_, drive) = taken
        .get(&(script, step))
        .and_then(|at| plan.drives.get(*at))
        .ok_or_else(|| {
            format!(
                "the plan pairs no drive with the wait for {awaited:?} of the session {}",
                plan.scripts[script].session
            )
        })?;
    Ok(match awaited {
        Awaited::FollowUp => Came::FollowUp(drive.text.clone().unwrap_or_default()),
        Awaited::Interrupt => Came::Interrupt,
        Awaited::Stop | Awaited::Workers | Awaited::Answer => Came::Stop,
    })
}

/// Plays the step of an engine at a place to its end, and gives whether it ended: a step that
/// waits for what has not come stays at its place.
fn passes(engine: &mut Engine, place: u64) -> bool {
    while engine.turn_of() == Some(place) {
        if let Next::Wait(_) = engine.step() {
            return false;
        }
    }
    true
}

/// What a place sends, as a failure names it.
pub(crate) fn named(came: &Came) -> &'static str {
    match came {
        Came::FollowUp(_) => "a follow-up",
        Came::Interrupt => "an interrupt",
        Came::Stop => "a stop",
        Came::WorkersEnded => "the end of its workers",
        Came::Answered { .. } => "the answer to a permission",
    }
}

/// The conductor of one live play.
pub struct Conductor {
    address: SocketAddr,
    clock: Arc<SimulatedClock>,
    schedule: Schedule,
    /// The harness's own id of the session of each script, by its index in the plan.
    sessions: Vec<String>,
    shared: Arc<Shared>,
}

/// What the threads of a conductor share.
#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// Signalled at each change of the state.
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The state of a play, as the conductor knows it.
#[derive(Default)]
struct State {
    /// Each session that said something, by its id.
    led: BTreeMap<String, Led>,
    /// Every connection that the conductor took, to end at its end.
    connections: Vec<Arc<TcpStream>>,
    /// How many connections the conductor took, which numbers them.
    taken: u64,
    /// The last place that the play passed.
    passed: u64,
    /// How many of the things that the places send the conductor saw done.
    settled: usize,
    /// Whether the play is over: a session that comes now is told so.
    over: bool,
}

/// One session, as its connection tells the conductor.
struct Led {
    stream: Arc<TcpStream>,
    /// The number of its connection.
    connection: u64,
    /// The place that it asked for and was not granted yet.
    ready: Option<u64>,
    /// The places that it said are done.
    done: BTreeSet<u64>,
    /// Whether its connection ended.
    gone: bool,
}

impl Conductor {
    /// Starts a conductor of this plan on a port that the system hands out. A plan that cannot be
    /// played one place at a time is refused, with why ([`io::ErrorKind::InvalidInput`]).
    pub fn start(plan: &Plan, clock: Arc<SimulatedClock>) -> io::Result<Self> {
        let schedule =
            Schedule::of(plan).map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why))?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared::default());
        {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("conductor".into())
                .spawn(move || accept(listener, &shared))?;
        }
        Ok(Self {
            address,
            clock,
            schedule,
            sessions: plan
                .scripts
                .iter()
                .map(|script| script.session.clone())
                .collect(),
            shared,
        })
    }

    /// The address that a session finds it at.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The clock of the play.
    pub fn clock(&self) -> &Arc<SimulatedClock> {
        &self.clock
    }

    /// What the conductor knows of its plan.
    pub(crate) fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    /// Lets the play go on up to and with this place, and waits until it is done or the wait of
    /// the caller ran out. It gives the last place that was done.
    ///
    /// First it waits for the end of each session that a stop which the play passed ended, which
    /// the caller sent after the call that passed it. Then, place by place, it sets the clock to
    /// the time of the place. At a step it waits for the session to ask for its place, grants it,
    /// and waits until the session says it is done. A drive and an event of Hive are the caller's,
    /// after the call. It stops after a place that sends something to a session, which the caller
    /// sends before its next call, so it may give a place before `turn_of`. A call for a place that
    /// the play passed passes nothing, and waits only for the end of the sessions that a stop
    /// ended. Each thing that it waits for, it waits for no longer than `wait`, and a failure names
    /// what did not come.
    pub fn play_to(&self, turn_of: u64, wait: Duration) -> io::Result<u64> {
        let mut state = self.settle(self.shared.state(), wait)?;
        while state.passed < turn_of.min(self.last()) {
            let place = state.passed + 1;
            let at = index_of(place).unwrap_or(usize::MAX);
            self.clock.set(self.schedule.times[at]);
            if let Turn::Step {
                script,
                then: Then::Done,
            } = self.schedule.turns[at]
            {
                state = self.grant(state, script, place, wait)?;
                state = self.done(state, script, place, wait)?;
            }
            state.passed = place;
            if self.schedule.sent.iter().any(|sent| sent.place == place) {
                break;
            }
        }
        Ok(state.passed)
    }

    /// Ends the play: tells each session that is connected that the play is over, and takes no
    /// connection after. A session that comes later finds no conductor and ends. It waits for the
    /// writes and for the close of its listener within [`END_WAIT`] in all, each within its share.
    pub fn end(&self) {
        let streams: Vec<Arc<TcpStream>> = {
            let mut state = self.shared.state();
            if state.over {
                return;
            }
            state.over = true;
            state
                .led
                .values()
                .filter(|led| !led.gone)
                .map(|led| Arc::clone(&led.stream))
                .collect()
        };
        // A share for each write, one for the wake and one for the close: the end reads no clock.
        let steps = u32::try_from(streams.len().saturating_add(2)).unwrap_or(u32::MAX);
        let share = (END_WAIT / steps).max(END_SHARE_LEAST);
        for stream in streams {
            let _ = say(&stream, &Grant::End, share);
            let _ = stream.shutdown(Shutdown::Write);
        }
        // The listener sees that the play is over at the next connection, this one. It shuts
        // itself down and closes, and then closes this connection, which waits for that close, so
        // that the end returns with the listener closed. The connection is not reset: a connection
        // reset before the listener took it is an error of `accept` on macOS, and is lost on Linux
        // where the reset comes before the last acknowledgement of its handshake (`catch::wake`).
        // Windows hands it out.
        if let Ok(wake) = TcpStream::connect_timeout(&self.address, share) {
            let _ = wake.set_read_timeout(Some(share));
            let _ = (&wake).read(&mut [0; 1]);
        }
    }

    /// Whether the connection of every session that the conductor led ended: a session's
    /// connection ends with its process, which writes nothing after it.
    pub(crate) fn all_gone(&self) -> bool {
        self.shared.state().led.values().all(|led| led.gone)
    }

    /// The last place of the plan.
    fn last(&self) -> u64 {
        self.schedule.turns.len() as u64
    }

    /// Waits for the session of a script to ask for its place, and grants it.
    fn grant<'a>(
        &'a self,
        state: MutexGuard<'a, State>,
        script: usize,
        place: u64,
        wait: Duration,
    ) -> io::Result<MutexGuard<'a, State>> {
        let session = &self.sessions[script];
        let (mut state, seen) = self.waited(state, wait, |state| {
            state
                .led
                .get(session)
                .filter(|led| led.ready.is_some() || led.gone)
                .map(|led| led.ready)
        });
        match seen {
            Some(Some(asked)) if asked == place => {}
            Some(Some(asked)) => {
                return Err(io::Error::other(format!(
                    "the session {session} asked for its place {asked} where its place {place} comes next"
                )));
            }
            Some(None) => {
                return Err(io::Error::other(format!(
                    "the session {session} ended before its place {place}"
                )));
            }
            None => {
                let why = if state.led.contains_key(session) {
                    "it is connected to the conductor and asked for nothing"
                } else {
                    "it never said anything to the conductor"
                };
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the session {session} did not ask for its place {place} within {wait:?}: {why}"
                    ),
                ));
            }
        }
        let stream = match state.led.get_mut(session) {
            Some(led) => {
                led.ready = None;
                Arc::clone(&led.stream)
            }
            None => unreachable!("a session that asked is led"),
        };
        drop(state);
        say(&stream, &Grant::Go { turn_of: place }, wait).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("the session {session} was not granted its place {place}: {error}"),
            )
        })?;
        Ok(self.shared.state())
    }

    /// Waits for the session of a script to say that its place is done.
    fn done<'a>(
        &'a self,
        state: MutexGuard<'a, State>,
        script: usize,
        place: u64,
        wait: Duration,
    ) -> io::Result<MutexGuard<'a, State>> {
        let session = &self.sessions[script];
        let (state, seen) = self.waited(state, wait, |state| said_done(state, session, place));
        match seen {
            Some(true) => Ok(state),
            Some(false) => Err(io::Error::other(format!(
                "the session {session} ended in its place {place} and did not say that it is done"
            ))),
            None => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the session {session} did not say within {wait:?} that its place {place} is done"
                ),
            )),
        }
    }

    /// Waits for the end of each session that a stop, which the places passed so far sent, ended.
    /// What a wait takes needs nothing more: the wait is granted at the next place, and its session
    /// says that it is done once it took it.
    fn settle<'a>(
        &'a self,
        mut state: MutexGuard<'a, State>,
        wait: Duration,
    ) -> io::Result<MutexGuard<'a, State>> {
        while let Some(sent) = self
            .schedule
            .sent
            .get(state.settled)
            .filter(|sent| sent.place <= state.passed)
        {
            if sent.took == Took::Stopped {
                let session = &self.sessions[sent.script];
                let seen;
                (state, seen) = self.waited(state, wait, |state| {
                    state.led.get(session).filter(|led| led.gone).map(|_| ())
                });
                if seen.is_none() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!(
                            "the session {session} did not end within {wait:?} after it was sent {} at the place {}",
                            named(&sent.came),
                            sent.place
                        ),
                    ));
                }
            }
            state.settled += 1;
        }
        Ok(state)
    }

    /// Waits within `wait` until `look` sees what it looks for in the state, and gives what it
    /// saw, or none where the wait ran out.
    fn waited<'a, T>(
        &'a self,
        state: MutexGuard<'a, State>,
        wait: Duration,
        look: impl Fn(&State) -> Option<T>,
    ) -> (MutexGuard<'a, State>, Option<T>) {
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, wait, |state| look(state).is_none())
            .unwrap_or_else(PoisonError::into_inner);
        let seen = look(&state);
        (state, seen)
    }
}

impl Drop for Conductor {
    /// Ends the play, and every connection with it: a session that did not take the end of the
    /// play finds its connection ended, and ends.
    fn drop(&mut self) {
        self.end();
        let connections = std::mem::take(&mut self.shared.state().connections);
        for connection in connections {
            let _ = connection.shutdown(Shutdown::Both);
        }
    }
}

/// Whether a session said that a place is done: yes, no where its connection ended without it,
/// or none while it may still say it.
fn said_done(state: &State, session: &str, place: u64) -> Option<bool> {
    let led = state.led.get(session)?;
    if led.done.contains(&place) {
        Some(true)
    } else if led.gone {
        Some(false)
    } else {
        None
    }
}

/// Says one grant to a session, its write waiting at most `wait`.
fn say(stream: &TcpStream, grant: &Grant, wait: Duration) -> io::Result<()> {
    let text = serde_json::to_string(grant).map_err(io::Error::other)?;
    stream.set_write_timeout(Some(wait.max(Duration::from_millis(1))))?;
    let mut out = stream;
    out.write_all(format!("{text}\n").as_bytes())?;
    out.flush()
}

/// Takes each connection, and reads it on a thread of its own, until the play is over. It looks
/// whether the play is over at each return of `accept`, an error among them, and then shuts the
/// listener down and closes it before the connection that woke it, which the end of the play waits
/// for (the module doc, No handle of a connection in another process). An error of
/// `accept` that does not pass, as where no handle is left, can come again at once: the loop
/// pauses the kit's tick after it before it looks again, so that it does not spin on it
/// ([`process::accept_error_passes`] says which errors pass).
fn accept(listener: TcpListener, shared: &Arc<Shared>) {
    loop {
        let accepted = listener.accept();
        let mut state = shared.state();
        if state.over {
            drop(state);
            let _ = socket2::SockRef::from(&listener).shutdown(Shutdown::Read);
            drop(listener);
            drop(accepted);
            return;
        }
        let (stream, _) = match accepted {
            Ok(accepted) => accepted,
            Err(error) => {
                drop(state);
                if !process::accept_error_passes(&error) {
                    process::pause(process::TICK);
                }
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        state.taken += 1;
        let connection = state.taken;
        let stream = Arc::new(stream);
        state.connections.push(Arc::clone(&stream));
        drop(state);
        let shared = Arc::clone(shared);
        let _ = thread::Builder::new()
            .name(format!("conductor {connection}"))
            .spawn(move || read(&shared, &stream, connection));
    }
}

/// Reads what one connection says, line by line, up to its end. Its first line names its session,
/// for which it speaks alone, and a later connection of the same session takes its place. A line
/// that does not read is skipped, as a session skips one of the conductor's.
fn read(shared: &Shared, stream: &Arc<TcpStream>, connection: u64) {
    let mut lines = BufReader::new(&**stream);
    let mut session: Option<String> = None;
    loop {
        let mut line = Vec::new();
        match Read::take(&mut lines, LINE_MOST).read_until(b'\n', &mut line) {
            Ok(_) if line.ends_with(b"\n") => {}
            // The end of the connection, a read that failed, or a line past its bound.
            Ok(_) | Err(_) => break,
        }
        let Ok(ask) = serde_json::from_slice::<Ask>(&line) else {
            continue;
        };
        let (name, place, done) = match ask {
            Ask::Ready { session, turn_of } => (session, turn_of, false),
            Ask::Done { session, turn_of } => (session, turn_of, true),
        };
        if *session.get_or_insert_with(|| name.clone()) != name {
            continue;
        }
        let mut state = shared.state();
        let over = state.over;
        let led = state.led.entry(name).or_insert_with(|| Led {
            stream: Arc::clone(stream),
            connection,
            ready: None,
            done: BTreeSet::new(),
            gone: false,
        });
        let came = led.connection != connection;
        if came {
            led.stream = Arc::clone(stream);
            led.connection = connection;
            led.ready = None;
            led.gone = false;
        }
        if done {
            led.done.insert(place);
        } else {
            led.ready = Some(place);
        }
        shared.changed.notify_all();
        drop(state);
        if over && (came || !done) {
            let _ = say(stream, &Grant::End, END_WAIT);
            let _ = stream.shutdown(Shutdown::Write);
        }
    }
    if let Some(name) = session {
        let mut state = shared.state();
        if let Some(led) = state.led.get_mut(&name)
            && led.connection == connection
        {
            led.gone = true;
        }
        shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc;

    use hive_core::clock::Clock;

    use super::*;
    use crate::fake::args::live::WAIT;
    use crate::scenario::expand::expand;
    use crate::scenario::read::read;

    /// The head of each scenario of these tests.
    const HEAD: &str = "scenario: 1\nname: a test\nclock: simulated\nstart: 2030-01-07T08:00:00Z\n";

    /// The plan of a scenario, and its schedule.
    fn scheduled(text: &str) -> (Plan, Schedule) {
        let scenario = read(Path::new("test.yaml"), &format!("{HEAD}{text}"))
            .unwrap_or_else(|why| panic!("the scenario of the test does not read: {why}"));
        let plan = expand(&scenario)
            .unwrap_or_else(|why| panic!("the scenario of the test does not expand: {why}"));
        let schedule = Schedule::of(&plan)
            .unwrap_or_else(|why| panic!("the plan of the test has no schedule: {why}"));
        (plan, schedule)
    }

    /// The index of the script of a session in a plan.
    fn script_of(plan: &Plan, session: &str) -> usize {
        plan.sessions
            .iter()
            .position(|planned| planned.entry == session)
            .unwrap_or_else(|| panic!("the plan has no session {session}"))
    }

    /// The places of the steps of a session, in their order.
    fn places_of(plan: &Plan, session: &str) -> Vec<u64> {
        plan.scripts[script_of(plan, session)]
            .steps
            .iter()
            .map(|timed| timed.turn_of)
            .collect()
    }

    /// What the conductor does at a place, where it is a step.
    fn then_at(schedule: &Schedule, place: u64) -> Then {
        match index_of(place).and_then(|at| schedule.turns.get(at)) {
            Some(Turn::Step { then, .. }) => *then,
            other => panic!("the place {place} is no step: {other:?}"),
        }
    }

    /// How long the test of the end waits for a connection to a conductor that ended: far past
    /// what a connection to a listener of the loopback takes, and short, since the test waits it
    /// out on Windows, which tries a refused connection of the loopback again for a while.
    const REFUSED_WITHIN: Duration = Duration::from_millis(20);

    /// A scenario gives no answer to a permission, so a wait for one takes nothing and is refused
    /// with the reason.
    #[test]
    fn a_wait_for_an_answer_takes_nothing_and_says_why() {
        let (plan, _) = scheduled(
            "sessions:\n  - id: one\n    plays:\n      - prompt: \"Go.\"\n      - stop\nhive:\n  - when: \"+0s\"\n    kind: run.started\n",
        );
        let why = came_of(&plan, &BTreeMap::new(), 0, 1, Awaited::Answer)
            .err()
            .unwrap_or_else(|| panic!("a wait for an answer took something"));
        assert!(
            why.contains("waits for the answer to a permission"),
            "the refusal does not say why: {why}. Look at came_of"
        );
    }

    /// Once `end` returned, the conductor takes no connection: its listener is closed, so a
    /// session that comes later finds no conductor. A hundred conductors in a row: an end that
    /// reset its own connection and returned, and left the listener to close after it, let a
    /// connection in within a hundred rounds in each of five runs on Windows, as measured.
    #[test]
    fn a_conductor_takes_no_connection_after_its_end() {
        let (plan, _) =
            scheduled("sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\n");
        let zero =
            Timestamp::from_unix_millis(0).unwrap_or_else(|error| panic!("0 is a time: {error:?}"));
        for round in 1..=100 {
            let conductor = Conductor::start(&plan, Arc::new(SimulatedClock::new(zero)))
                .unwrap_or_else(|error| panic!("the conductor starts: {error}"));
            conductor.end();
            let late = TcpStream::connect_timeout(&conductor.address(), REFUSED_WITHIN);
            assert!(
                late.is_err(),
                "a connection to the conductor came in the round {round} after its end returned: Conductor::end in runner/conductor.rs returns once its listener is closed, which the thread of accept shuts down and closes as it sees that the play is over"
            );
        }
    }

    /// A child process that holds a handle of the conductor's listener, as a child that another
    /// thread starts does from its fork to its exec, keeps no listening after the end: the thread
    /// of accept shuts the listener down before it drops it. Without the shutdown, the test of the
    /// end above failed in 9 of 11 whole runs of the kit under WSL, by a connection that came in
    /// and was reset as the child let its copy go, and passed in 30 of 30 runs on its own.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_listener_that_a_child_holds_takes_no_connection_after_the_end() {
        use std::os::fd::AsFd;
        use std::process::{Child, Command, Stdio};

        /// The child, killed and waited for as it is dropped.
        struct Holding(Child);
        impl Drop for Holding {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|error| panic!("a listener of the loopback: {error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("the address of the listener: {error}"));
        // The child holds a copy of the listener as its standard input. The copy of the test goes
        // with the command, once the child has started.
        let copy = listener
            .as_fd()
            .try_clone_to_owned()
            .unwrap_or_else(|error| panic!("a copy of the listener for the child: {error}"));
        let _holding = Holding(
            Command::new("sleep")
                .arg("60")
                .stdin(Stdio::from(copy))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap_or_else(|error| panic!("a child that holds the listener: {error}")),
        );
        let shared = Arc::new(Shared::default());
        shared.state().over = true;
        let accepting = {
            let shared = Arc::clone(&shared);
            thread::spawn(move || accept(listener, &shared))
        };
        // The wake of `Conductor::end`: the thread of accept takes it, sees that the play is over,
        // and ends its listener and then this connection.
        let wake = TcpStream::connect_timeout(&address, END_WAIT)
            .unwrap_or_else(|error| panic!("the wake connects: {error}"));
        let _ = wake.set_read_timeout(Some(END_WAIT));
        let _ = (&wake).read(&mut [0; 1]);
        let _ = accepting.join();
        let late = TcpStream::connect_timeout(&address, REFUSED_WITHIN);
        assert!(
            late.is_err(),
            "a connection came in after the end, where a child holds a handle of the listener: accept in runner/conductor.rs shuts its listener down before it drops it"
        );
    }

    /// In this play the wait of one has its place right after the drive that it takes, and is a
    /// step as any other: what it takes is sent after the place before it. A stop that no wait
    /// takes stops its session at the place of its drive, and its later steps are granted to no
    /// one.
    #[test]
    fn a_schedule_knows_what_each_place_waits_for() {
        let (plan, schedule) = scheduled(
            "sessions:\n  - id: one\n    plays:\n      - wait: follow_up\n      - stop\n  - id: two\n    starts: 10s\n    plays:\n      - prompt: Begin.\n      - pause: 5m\n      - stop\ndrive:\n  - when: \"+1m\"\n    steer: follow_up\n    session: one\n    text: Again.\n  - when: \"+2m\"\n    steer: stop\n    session: two\n",
        );
        let (one, two) = (script_of(&plan, "one"), script_of(&plan, "two"));
        let (of_one, of_two) = (places_of(&plan, "one"), places_of(&plan, "two"));
        let drives: Vec<u64> = plan.drives.iter().map(|(at, _)| at.turn_of).collect();
        assert_eq!(
            of_one[1],
            drives[0] + 1,
            "the wait of one comes right after the drive that it takes"
        );
        assert_eq!(
            of_one
                .iter()
                .map(|place| then_at(&schedule, *place))
                .collect::<Vec<_>>(),
            [Then::Done, Then::Done, Then::Done],
            "every step of one is granted and done, its wait among them"
        );
        assert_eq!(
            of_two
                .iter()
                .map(|place| then_at(&schedule, *place))
                .collect::<Vec<_>>(),
            [Then::Done, Then::Done, Then::Skip],
            "two is stopped before its last step, which no one plays"
        );
        assert_eq!(
            schedule.sent,
            [
                Sent {
                    place: of_one[1] - 1,
                    script: one,
                    came: Came::FollowUp("Again.".into()),
                    took: Took::Kept,
                },
                Sent {
                    place: drives[1],
                    script: two,
                    came: Came::Stop,
                    took: Took::Stopped,
                },
            ]
        );
        assert_eq!(schedule.starts, [Some(of_one[0]), Some(of_two[0])]);
        assert_eq!(
            schedule.about(drives[0]),
            [one],
            "a failure at the follow-up is about one"
        );
        assert_eq!(
            schedule.turns.len() as u64,
            plan.last,
            "the schedule has every place of the plan"
        );
    }

    /// The wait for the workers comes right after the last step of the last worker, and takes
    /// their end; a steer that comes before its wait is sent as the session comes to the wait; and
    /// a stop of a session that has not started ends it before its start, so that nothing is sent
    /// and the session never starts.
    #[test]
    fn a_schedule_knows_what_each_place_sends() {
        let (plan, schedule) = scheduled(
            "sessions:\n  - id: coordinator\n    plays:\n      - spawn: worker\n      - wait: workers\n      - stop\n  - id: worker\n    parent: coordinator\n    starts: 5s\n    plays:\n      - tool: { name: Bash, input: ls, takes: 40s }\n      - stop\n  - id: early\n    plays:\n      - prompt: Begin.\n      - pause: 2m\n      - wait: follow_up\n      - stop\n  - id: late\n    starts: 10m\n    plays:\n      - stop\ndrive:\n  - when: \"+1m\"\n    steer: follow_up\n    session: early\n    text: Before.\n  - when: \"+1m30s\"\n    steer: stop\n    session: late\n",
        );
        let coordinator = script_of(&plan, "coordinator");
        let (early, late) = (script_of(&plan, "early"), script_of(&plan, "late"));
        let of_coordinator = places_of(&plan, "coordinator");
        let of_worker = places_of(&plan, "worker");
        let of_early = places_of(&plan, "early");
        let drives: Vec<u64> = plan.drives.iter().map(|(at, _)| at.turn_of).collect();
        let wait = of_coordinator[2];
        assert_eq!(
            wait - 1,
            of_worker[of_worker.len() - 1],
            "the wait for the workers comes right after the last step of the worker"
        );
        assert_eq!(
            then_at(&schedule, wait),
            Then::Done,
            "the wait for the workers is granted and done"
        );
        assert!(
            drives[0] < of_early[2] - 1 && plan.scripts[early].steps[2].at_ms == 120_000,
            "the follow-up comes at the place {} and the wait at {}, at its own time: the follow-up is to come well before the wait",
            drives[0],
            of_early[2]
        );
        assert_eq!(
            then_at(&schedule, of_early[2]),
            Then::Done,
            "the wait for a follow-up that came before it is granted and done"
        );
        assert!(
            places_of(&plan, "late")
                .iter()
                .all(|place| then_at(&schedule, *place) == Then::Skip),
            "no step of a session that a stop ended before its start is granted"
        );
        assert_eq!(
            plan.steers[1],
            Some(Steered::Ends { script: late }),
            "the stop ends late before its start"
        );
        assert_eq!(
            schedule.sent,
            [
                Sent {
                    place: wait - 1,
                    script: coordinator,
                    came: Came::WorkersEnded,
                    took: Took::Kept,
                },
                Sent {
                    place: of_early[2] - 1,
                    script: early,
                    came: Came::FollowUp("Before.".into()),
                    took: Took::Kept,
                },
            ],
            "the end of the workers and the follow-up are each sent after the place before the wait that takes it, and the stop of a session that never started is sent to no one"
        );
        assert_eq!(
            schedule.starts[late], None,
            "the session that a stop ended never starts"
        );
    }

    /// What one session of a test is told on its standard input.
    enum Told {
        /// What a place sends it.
        Came(Came),
        /// The end of its process: the test lets its connection go.
        Ends,
    }

    /// One session of a test against a conductor, on a thread of its own, as the program of the
    /// fake harness speaks: it asks for each of its places in turn and says each done once it
    /// played it. At a place in `waits` it plays the wait with what the test sent it, and where
    /// nothing came before the grant, it says nothing and ends, as a session whose wait never
    /// ends would fail its place. After its places it holds its connection until the test ends
    /// it. It gives the places that it was granted, or what went wrong.
    fn speaker(
        address: SocketAddr,
        session: &'static str,
        places: Vec<u64>,
        waits: Vec<u64>,
        told: mpsc::Receiver<Told>,
    ) -> thread::JoinHandle<Result<Vec<u64>, String>> {
        thread::spawn(move || {
            let stream = TcpStream::connect_timeout(&address, WAIT)
                .map_err(|error| format!("{session} did not reach the conductor: {error}"))?;
            stream
                .set_read_timeout(Some(WAIT))
                .map_err(|error| format!("{session} set no wait on its connection: {error}"))?;
            let ask = |said: Ask| {
                let text = serde_json::to_string(&said).map_err(|error| error.to_string())?;
                let mut out = &stream;
                out.write_all(format!("{text}\n").as_bytes())
                    .map_err(|error| format!("{session} could not say {said:?}: {error}"))
            };
            let mut lines = BufReader::new(&stream);
            let mut granted = Vec::new();
            for place in places {
                ask(Ask::Ready {
                    session: session.to_owned(),
                    turn_of: place,
                })?;
                let mut line = String::new();
                lines.read_line(&mut line).map_err(|error| {
                    format!("{session} was not granted its place {place}: {error}")
                })?;
                match serde_json::from_str::<Grant>(&line) {
                    Ok(Grant::Go { turn_of }) if turn_of == place => granted.push(place),
                    other => {
                        return Err(format!(
                            "{session} asked for its place {place} and was told {other:?}"
                        ));
                    }
                }
                if waits.contains(&place) && !matches!(told.try_recv(), Ok(Told::Came(_))) {
                    return Err(format!(
                        "{session} was granted its wait at the place {place} before it was sent what the wait takes"
                    ));
                }
                ask(Ask::Done {
                    session: session.to_owned(),
                    turn_of: place,
                })?;
            }
            match told.recv_timeout(WAIT) {
                Ok(Told::Ends) => Ok(granted),
                Ok(Told::Came(came)) => Err(format!(
                    "{session} was sent {} after its last place",
                    named(&came)
                )),
                Err(error) => Err(format!("{session} was not ended: {error}")),
            }
        })
    }

    /// What a session of a test gave once it ended.
    fn ended(session: thread::JoinHandle<Result<Vec<u64>, String>>) -> Vec<u64> {
        session
            .join()
            .unwrap_or_else(|_| panic!("a session of the test panicked"))
            .unwrap_or_else(|why| panic!("{why}"))
    }

    /// The conductor's takings, played with sessions on threads: after a stop that no wait takes,
    /// the next step of another session is granted only once the stopped session ended, and a
    /// steer that comes before its wait leaves the play before the wait, so that its caller sends
    /// it before the wait is granted. A conductor that does not wait for the end of a stopped
    /// session, and one that grants a wait before its caller sent what the wait takes, each fail.
    #[test]
    fn a_conductor_waits_for_what_a_place_sends_before_the_next_place() {
        let (plan, _) = scheduled(
            "sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 5m\n      - stop\n  - id: two\n    starts: 2m\n    plays:\n      - prompt: Later.\n      - wait: follow_up\n      - stop\ndrive:\n  - when: \"+1m\"\n    steer: stop\n    session: one\n  - when: \"+1m30s\"\n    steer: follow_up\n    session: two\n    text: Early.\n",
        );
        let (of_one, of_two) = (places_of(&plan, "one"), places_of(&plan, "two"));
        let stop = plan.drives[0].0.turn_of;
        let wait = of_two[2];
        assert!(
            of_one[1] < stop && stop < of_two[0] && plan.drives[1].0.turn_of < of_two[0],
            "the stop comes at the place {stop}, after the second step of one at {} and before two starts at {}, and the follow-up comes before two starts",
            of_one[1],
            of_two[0]
        );
        let start = Timestamp::from_unix_millis(plan.start_ms)
            .unwrap_or_else(|error| panic!("the start of the plan is no time: {error:?}"));
        let clock = Arc::new(SimulatedClock::new(start));
        let conductor = Conductor::start(&plan, Arc::clone(&clock))
            .unwrap_or_else(|error| panic!("the conductor of the test did not start: {error}"));
        let (to_one, told_one) = mpsc::channel();
        let (to_two, told_two) = mpsc::channel();
        let one = speaker(
            conductor.address(),
            "one",
            of_one[..2].to_vec(),
            Vec::new(),
            told_one,
        );
        let two = speaker(
            conductor.address(),
            "two",
            of_two.clone(),
            vec![wait],
            told_two,
        );
        let last = plan.last;

        let passed = conductor
            .play_to(last, WAIT)
            .unwrap_or_else(|error| panic!("the play did not pass the stop: {error}"));
        assert_eq!(
            passed, stop,
            "the play stops after the place that sends the stop"
        );
        let at_stop = clock.now();
        // The stop is sent, and one has not ended yet.
        let failed = conductor.play_to(last, Duration::from_millis(500));
        match failed {
            Err(error) if error.kind() == io::ErrorKind::TimedOut => assert!(
                error.to_string().contains("the session one did not end")
                    && error
                        .to_string()
                        .contains(&format!("a stop at the place {stop}")),
                "the failure names the session that did not end and the stop: {error}"
            ),
            other => panic!(
                "the play went on while the session that a stop ended had not ended: {other:?}"
            ),
        }
        assert_eq!(
            clock.now(),
            at_stop,
            "no place after the stop was played before one ended"
        );

        let _ = to_one.send(Told::Ends);
        assert_eq!(
            ended(one),
            of_one[..2],
            "one was granted its first two places"
        );
        let passed = conductor
            .play_to(last, WAIT)
            .unwrap_or_else(|error| panic!("the play did not go on after one ended: {error}"));
        assert_eq!(
            passed,
            wait - 1,
            "the play stops after the place before the wait of two, which sends the follow-up"
        );
        let _ = to_two.send(Told::Came(Came::FollowUp("Early.".into())));
        let passed = conductor
            .play_to(last, WAIT)
            .unwrap_or_else(|error| panic!("the play did not reach its end: {error}"));
        assert_eq!(
            passed, last,
            "the play passed every place, the last stop of one too"
        );
        let _ = to_two.send(Told::Ends);
        assert_eq!(ended(two), of_two, "two was granted each of its places");
    }
}
