//! The setting steer of the installation: where it stands, how the daemon reads it at its start, and
//! how the person turns it.
//!
//! With steer on, an answer that the person gives through Hive goes into a session that Hive
//! launched (`inbox/send.rs`), and the commands of a session are served. It is off until the person
//! turns it on, and no update and no file of the home does.
//!
//! # Where it stands
//!
//! In the log, as `steer.switched`, whose actor is the person and whose writer is this module alone.
//! It stands in no file: a session runs as the person's user, and could write one unseen. The event
//! names the node and, by a digest, the home and the machine for which it holds ([`Here::mark`]). A
//! home that was copied or moved takes its log and the id of its node with it, and reads as off
//! ([`Why::Elsewhere`]). A machine that was copied whole, as a virtual one, is not told from its
//! copy.
//!
//! What the system says of the machine is the `MachineGuid` of Windows, `/etc/machine-id` of Linux
//! and the host's UUID of macOS. It stays in the memory of the daemon. Where the system says none,
//! steer cannot be turned on, and one that was on reads as off.
//!
//! # When the daemon reads it
//!
//! Once, at its start, before its door opens ([`stands`]), and it holds what it read to its end
//! ([`Door::steer`](hive_api::contract::door::Door::steer)), but for a turn off, which holds from the
//! request on: a right that the person takes away is not used once more, by a standing rule or by an
//! answer whose job waits for the writer. That holds also where the writer takes no job or the log does not
//! take the turn, and the answer then says that the next start is on again. So nothing that is written while
//! it runs gives a right in it. The command that turns steer on starts the daemon again (`cli/steer`). A
//! log that does not read leaves steer off.
//!
//! # What a turn off waits for
//!
//! For no work. It is said in a moment ([`Withdrawn`]), under the lock of the hub alone, and no lock is held for it
//! over any work. Each job of the writer by steer looks at it as it begins, and a last time right where it acts
//! ([`LastLook`]). So a job that runs as the person turns steer off is one of two:
//!
//! - **It has not acted yet**: it looks the disk over, asks the router for a place, or waits for either. It is not let
//!   to the log, whatever it has done so far. A command, as a launch, a prompt, a stop or an answer of the person, is
//!   answered `422 command_refused` with the word that steer was turned off, and what was held for a launch is given
//!   back. A standing rule answers nothing, and an answer that was to be handed to its session stays with those that
//!   did not arrive.
//! - **It acted**: its events are at the log, where they stand before the turn off, as one thread writes both. It goes
//!   on to its end and is answered as ever.
//!
//! What is recorded is not done yet. The part that launches the sessions asks once more right before it starts one,
//! hands it a prompt or an answer (`launched/part.rs`). So the person finds a launch that was under way in one of
//! three places: it was refused, with nothing of it in the log; it stands in the log with what became of it, that
//! the daemon let no launch begin any more; or its session runs, and the answer to the turn off names it among those
//! that run on (How it is turned).
//!
//! The start of a process, and the write of a line to one, is an act of a moment outside the log. Each is done under
//! a guard of its own ([`Withdrawn::acts`], `launched/acts.rs`). From the turn off on none is given any more, and its
//! answer waits for those that are out. So once the person reads that steer is off, the daemon starts no session and gives
//! none anything, also where a launch, a prompt or an answer waited for seconds or for a minute between the last look of
//! the part and its act. Where an act hangs, the answer waits no longer than for anything else, and says which session
//! something may still reach ([`still_out`]), beside all that it says else. Steer is off all the same.
//!
//! These still come after the answer:
//!
//! - **A stop and an interrupt that the log has before the turn.** They only take away, so they ask for no guard: a stop
//!   is tried until the session has ended, an interrupt once.
//! - **The harness of a start that was handed over.** Its keeper starts it by itself (`launched/keeper.rs`), and the daemon
//!   ends a keeper that does not say within a minute where it is reached (`ANSWER_WAIT` of `launched/spawn.rs`). So the
//!   harness comes up within about that time or not at all. It is given no brief, and is ended with its keeper. The
//!   answer names its session among those that run on.
//! - **A line that the keeper has.** It writes one at a time. The one that is under way is in the input of the harness, and
//!   is read once the harness reads, however long that takes: that has no bound. One that waits behind it is given up
//!   after half a minute (`SEND_WAIT` of `launched/keeper.rs`).
//!
//! The turn itself is a job of the writer, which comes after the one that runs. So its request waits for that, and for
//! the projections to take it, no longer than the serving says (`listen.rs`, `Bounds::steer`): a job that hangs holds
//! up the log and not the person, who reads then that steer is off in this daemon and that the log does not hold it
//! yet ([`OFF_NOT_WRITTEN`]). The job stays in its line and writes the turn once it comes to it. Where the turn is
//! written and the projections are late alone, the answer says so much, and that it did not come to the launched sessions
//! in time (`launched_late`). To ask how steer stands waits as long and no longer.
//!
//! This is a guard and no wall. The log is a file of the home as well, and a process of the person's user
//! that writes a store of SQLite can put a turn into it, which the next start reads.
//!
//! # How it is turned
//!
//! `POST /daemon/steer/on` and `POST /daemon/steer/off` take the token of `api.json` alone
//! (`paths.rs`), no query and no body, and only from the person: the socket asks the system whose
//! the connection is, as it does for an answer (`inbox/sender.rs`). That holds while steer is off
//! as well. A process of a session is refused both, and so is a sender that the system does not
//! name. To turn steer on is refused as well while the process of any live session is not known,
//! since that session may be the one that asks. To turn it off is not: it takes a right away, and a
//! person who cannot turn it off is the worse case.
//!
//! `GET /daemon/steer/on` turns nothing and is judged as the turn on is. So the command knows what is in the way of
//! it before it asks the person for a yes, in the words with which the turn itself would be refused.
//!
//! `GET /daemon/steer` says how it stands, to whoever holds the token.
//!
//! All of them answer `200` with [`said`]: what this daemon holds, `holds`, and what its next start
//! will hold, `next`, with `why` where that is off, `at`, the time of the last event, `by`, the person of
//! it, `start_ms`, how long the start of this daemon took, and `launched`, the sessions that Hive launched and that may run
//! ([`ByTheLog::launched`]): with steer off nothing that is said through Hive reaches them. `launched_known` is false
//! where the daemon does not know what it holds, as while the part that launches does not run, or where the folder
//! of the sessions is away though the log holds one that Hive launched and that started ([`launched_one`]). A session whose
//! stop is recorded and was not carried out may run then and is not among them. It is false as well where the daemon did
//! not come to them in time, whatever it knows, and `launched_late` tells the two apart. `still_out` says what may still
//! arrive in a session after a turn off, and is `null` where nothing may.
//!
//! # The time of a turn
//!
//! The last event is the one with the latest time, and of two at one time the one that says off. So
//! the writer gives a turn a time after that of the last one that it finds, also where the clock was
//! set back ([`turn`]), and also where the last one says no time.
//!
//! # A turn that does not read
//!
//! It may say either, so steer is off where it is the last one. So it is of a later build, and of a row of the
//! log that is damaged (`super::placing::lost`). Of one that says no time its place in the log decides: it is the last
//! one until the log takes another turn after it. A damaged row of which nothing says the kind is known only once
//! the whole log was read. So a start that found steer on reads the setting once more then, and can only turn it
//! off by that.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::io;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::steer::{HomeMark, Switched};
use hive_core::event::{Data, Event, EventFields, EventId, KindName, ReadEvent, Source};
use hive_core::id::{NodeId, PersonId, SessionId};
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::record::Inbox;
use hive_store::contract::{ReadError, Reader, StoreError, Stored};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, State};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::hub::one_of;
use super::hub::order::{Mark, Rank, comes_to};
use super::unseen::Unended;

/// What the daemon answers to a turn off that holds in it and that its log does not hold: its next start reads
/// the turn before. The command knows a daemon that says it (`cli/steer/switch.rs`).
pub const OFF_NOT_WRITTEN: &str = "Steer is off in this daemon, and the log does not hold the turn: after a restart of the daemon steer is on again, where it was on. Turn it off once more to have it written.";

/// Whether the person turned steer off since the daemon started. It is said once and never taken back, and it is no
/// lock: whoever asks has the answer at once, and nobody waits for who asked (the module doc, What a turn off waits
/// for).
#[derive(Clone, Default, Debug)]
pub struct Withdrawn(Arc<Acts>);

/// What [`Withdrawn`] shares.
#[derive(Default, Debug)]
struct Acts {
    is_off: AtomicBool,
    /// The session of each act that is under way.
    under_way: Mutex<Vec<SessionId>>,
    /// Told as one is over.
    over: Notify,
}

impl Withdrawn {
    /// The person turned it off. No act begins after it.
    pub fn says(&self) {
        let _none_begins = self.under_way();
        self.0.is_off.store(true, Ordering::SeqCst);
    }

    /// Whether they did.
    pub fn holds(&self) -> bool {
        self.0.is_off.load(Ordering::SeqCst)
    }

    /// The guard of one act toward the session `session`, and `None` once steer is off. It is taken right before the
    /// act, by a thread that has no lock, which waits for none until it lets the guard go.
    pub fn acts(&self, session: SessionId) -> Option<UnderWay> {
        comes_to(Rank::Act);
        let mut under_way = self.under_way();
        if self.holds() {
            return None;
        }
        under_way.push(session);
        drop(under_way);
        Some(UnderWay {
            of: self.clone(),
            session,
            _mark: Mark::at(Rank::Act),
        })
    }

    /// The sessions toward which an act is under way, each once.
    pub fn sessions(&self) -> BTreeSet<SessionId> {
        self.under_way().iter().copied().collect()
    }

    /// Waits until no act is under way. Whoever waits has no lock, since an act may take as long as it likes.
    pub async fn acted(&self) {
        loop {
            comes_to(Rank::Act);
            // Before the look, so that an act that ends right after it is heard.
            let over = self.0.over.notified();
            if self.under_way().is_empty() {
                return;
            }
            over.await;
        }
    }

    /// Puts what may still arrive in a session though the person turned steer off ([`still_out`]) into `body`, the answer
    /// about the setting: beside how it stands, or behind the message of the problem that the log does not hold the turn.
    /// The rest of the answer stays as it is.
    pub fn still_out_beside(&self, body: &mut Vec<u8>) {
        let Some(out) = self.holds().then(|| still_out(&self.sessions())).flatten() else {
            return;
        };
        let Ok(mut said) = serde_json::from_slice::<serde_json::Map<String, Value>>(body) else {
            return;
        };
        if let Some(Value::String(message)) = said.get_mut("message") {
            *message = format!("{message} {out}");
        } else {
            said.insert("still_out".to_owned(), out.into());
        }
        *body = Value::Object(said).to_string().into_bytes();
    }

    fn under_way(&self) -> MutexGuard<'_, Vec<SessionId>> {
        (self.0.under_way.lock()).unwrap_or_else(PoisonError::into_inner)
    }
}

/// That an act is under way, until this goes, also where its thread panics ([`Withdrawn::acts`]).
pub struct UnderWay {
    of: Withdrawn,
    session: SessionId,
    _mark: Mark,
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        let mut under_way = self.of.under_way();
        let at = under_way.iter().position(|one| *one == self.session);
        at.map(|at| under_way.swap_remove(at));
        drop(under_way);
        self.of.0.over.notify_waiters();
    }
}

/// What the person reads where the acts toward `sessions` were still under way as the turn off was answered, and `None`
/// where none was.
pub fn still_out(sessions: &BTreeSet<SessionId>) -> Option<String> {
    let named = sessions.iter().map(ToString::to_string).collect::<Vec<_>>();
    let were = match named.len() {
        0 => return None,
        1 => "One act was already on its way",
        _ => "Some acts were already on their way",
    };
    Some(format!(
        "{were} and may still arrive: {}.",
        named.join(", ")
    ))
}

/// That a job by steer was not let to the log, since the person turned steer off before it acted.
#[derive(Debug)]
pub struct WentOff;

impl WentOff {
    /// Whether that is the `error` of a job.
    pub fn is(error: &StoreError) -> bool {
        use std::error::Error as _;
        error.source().is_some_and(|why| why.is::<Self>())
    }
}

impl std::fmt::Display for WentOff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("steer was turned off before the job acted")
    }
}

impl std::error::Error for WentOff {}

/// The looks of one job of the writer at the setting, where it is one by steer. What acted goes on to its end, so the
/// first write that it is let to is the last that asks.
#[derive(Debug)]
pub struct LastLook {
    withdrawn: Option<Withdrawn>,
    acted: Cell<bool>,
    refused: Cell<bool>,
}

impl LastLook {
    /// That of a job by steer, which ends with `withdrawn`, or of any other job, which goes on whatever the person
    /// turned.
    pub fn of(withdrawn: Option<Withdrawn>) -> Self {
        Self {
            withdrawn,
            acted: Cell::new(false),
            refused: Cell::new(false),
        }
    }

    /// Whether the job finds steer turned off, before it acted.
    pub fn finds_it_off(&self) -> bool {
        !self.acted.get() && self.withdrawn.as_ref().is_some_and(Withdrawn::holds)
    }

    /// Lets the job act.
    ///
    /// # Errors
    ///
    /// Where the person turned steer off before it acted.
    pub fn acts(&self) -> Result<(), StoreError> {
        if self.finds_it_off() {
            self.refused.set(true);
            return Err(StoreError::new(WentOff));
        }
        self.acted.set(true);
        Ok(())
    }

    /// Whether it was not let to act, whatever the job made of that.
    pub fn refused(&self) -> bool {
        self.refused.get()
    }
}

/// The events that one look at the log takes at once.
const PAGE: NonZeroUsize = NonZeroUsize::new(64).expect("a page holds an event");

/// The home of a daemon and the machine that it runs on, as the system says them.
#[derive(Clone, PartialEq, Eq)]
pub struct Here {
    machine: Option<Vec<u8>>,
    home: Option<Vec<u8>>,
}

impl std::fmt::Debug for Here {
    /// Neither value: both would tell of the person's machine in a log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Here")
            .field("machine", &self.machine.is_some())
            .field("home", &self.home.is_some())
            .finish()
    }
}

impl Here {
    /// The home `home` on this machine.
    pub fn of(home: &Path) -> Self {
        Self::on(machine().ok().filter(|said| !said.is_empty()), home)
    }

    /// The home `home` on the machine that the system names `machine`.
    fn on(machine: Option<Vec<u8>>, home: &Path) -> Self {
        // The place itself, whatever link or letter case named it.
        let home = std::fs::canonicalize(home).ok();
        Self {
            machine,
            home: home.map(|home| home.as_os_str().as_encoded_bytes().to_vec()),
        }
    }

    /// The mark of this home in the event `event`, or `None` where the system does not say which
    /// machine this is or where the home lies.
    pub fn mark(&self, event: EventId) -> Option<HomeMark> {
        Some(HomeMark::of(
            event,
            self.machine.as_deref()?,
            self.home.as_deref()?,
        ))
    }
}

/// Why steer is off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Nobody turned it on.
    Never,
    /// The person turned it off.
    Off,
    /// It was turned on for another home or on another machine, or the system does not say which
    /// machine this is.
    Elsewhere,
    /// The log holds a turn that this build does not read and that no later one follows.
    Unread,
}

impl Why {
    /// The word of the answer.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Off => "off",
            Self::Elsewhere => "elsewhere",
            Self::Unread => "unread",
        }
    }
}

/// How steer stands by the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stands {
    /// Why it is off, or `None` where it is on.
    pub off: Option<Why>,
    /// The time of the last turn, where the log holds one that says it.
    pub at: Option<Timestamp>,
    /// Who made that turn, where this build reads it.
    pub by: Option<PersonId>,
    /// The latest time that any turn of the log says, after which the next one comes ([`turn`]).
    pub latest: Option<Timestamp>,
}

impl Stands {
    /// Whether it is on.
    pub fn on(&self) -> bool {
        self.off.is_none()
    }
}

/// The last turn that a look at the log found.
#[derive(Default)]
struct Last {
    /// How steer stands by it: off, or on with whether it is on here.
    read: Option<(Timestamp, Stands)>,
    /// The time of the last one that this build does not read and that says its time.
    unread: Option<Timestamp>,
    /// The last place in the log of a turn that this build reads.
    reads_to: Option<NonZeroU64>,
    /// The last place in the log of one that this build does not read and that says no time.
    timeless: Option<NonZeroU64>,
}

impl Last {
    /// Takes a turn in.
    fn take(&mut self, turn: &Stored, node: NodeId, here: &Here) {
        let place = Some(turn.position.change());
        match &turn.event {
            ReadEvent::Read(event) => {
                let Data::SteerSwitched(turned) = &event.data else {
                    return;
                };
                if event.node != node {
                    return;
                }
                self.reads_to = self.reads_to.max(place);
                let off = if !turned.on {
                    Some(Why::Off)
                } else if turned.place.is_some() && turned.place == here.mark(event.id) {
                    None
                } else {
                    Some(Why::Elsewhere)
                };
                // Of two at one time the one that is off stands.
                let later = self.read.is_none_or(|(at, held)| {
                    event.at > at || (event.at == at && held.on() && off.is_some())
                });
                if later {
                    let by = match event.actor {
                        Some(Actor::Person { person }) => Some(person),
                        _ => None,
                    };
                    let at = Some(event.at);
                    let stands = Stands {
                        off,
                        at,
                        by,
                        latest: at,
                    };
                    self.read = Some((event.at, stands));
                }
            }
            ReadEvent::Unread(unread) => {
                // One that names no node may be of this one.
                if unread.node().is_some_and(|named| named != node) {
                    return;
                }
                match unread.at() {
                    Some(at) => self.unread = self.unread.max(Some(at)),
                    None => self.timeless = self.timeless.max(place),
                }
            }
        }
    }

    /// How steer stands by what it took.
    fn stands(&self) -> Stands {
        let read = self.read;
        let latest = self.unread.max(read.map(|(at, _)| at));
        match self.unread {
            // One without a time may be later than every other that the log held before it. The person made each
            // that the log took after it with that one in view.
            _ if self.timeless > self.reads_to => Stands {
                off: Some(Why::Unread),
                at: None,
                by: None,
                latest,
            },
            Some(unread) if read.is_none_or(|(at, _)| at <= unread) => Stands {
                off: Some(Why::Unread),
                at: Some(unread),
                by: None,
                latest: Some(unread),
            },
            _ => read.map_or(
                Stands {
                    off: Some(Why::Never),
                    at: None,
                    by: None,
                    latest: None,
                },
                |(_, stands)| stands,
            ),
        }
    }
}

/// How steer stands for the node `node` in the home of `here`, by the log that `reader` reads.
///
/// # Errors
///
/// Why the log did not read. Steer is off then.
pub fn stands(reader: &dyn Reader, node: NodeId, here: &Here) -> Result<Stands, ReadError> {
    let kind = KindName::of::<Switched>();
    let mut last = Last::default();
    let mut after = None;
    loop {
        let page = reader.of_kind(&kind, after.as_ref(), PAGE)?;
        for stored in page.entries.iter().filter_map(|entry| entry.event()) {
            last.take(stored, node, here);
        }
        if !page.more {
            return Ok(last.stands());
        }
        after = page.until;
    }
}

/// Whose turn it is, and with what the event of it is made.
pub struct Turning<'a> {
    /// The node of the daemon.
    pub node: NodeId,
    /// The person of the installation.
    pub person: PersonId,
    /// The home and the machine.
    pub here: &'a Here,
    /// The clock of the daemon.
    pub clock: &'a dyn Clock,
    /// Its randomness.
    pub entropy: &'a dyn Entropy,
}

/// Why steer was not turned.
#[derive(Debug)]
pub enum NotTurned {
    /// The system does not say which machine this is, or where the home lies.
    NoPlace,
    /// The store, or an event that could not be made.
    Store(StoreError),
}

/// The event that turns steer `on` or off after `stands`, the last turn of the log, or `None` where
/// steer stands so already: on by the last turn, or off by one or since nobody ever turned it.
///
/// Off is written wherever the last turn does not say it itself, also where steer reads as off for
/// another reason: the home may go back to where it was on, and a later build may read what this one
/// does not.
///
/// # Errors
///
/// Why there is no event ([`NotTurned`]).
pub fn turn(on: bool, stands: &Stands, turning: &Turning<'_>) -> Result<Option<Event>, NotTurned> {
    let stands_so = match stands.off {
        None => on,
        Some(Why::Off | Why::Never) => !on,
        Some(Why::Elsewhere | Why::Unread) => false,
    };
    if stands_so {
        return Ok(None);
    }
    let drawn = draw(turning.clock, turning.entropy)
        .map_err(|error| NotTurned::Store(StoreError::new(error)))?;
    let id = drawn.id(EventId::new);
    let place = turning.here.mark(id);
    if on && place.is_none() {
        return Err(NotTurned::NoPlace);
    }
    let now = turning.clock.now();
    let after = stands.latest.map(|last| {
        let next = Duration::from_millis(1).ok();
        next.and_then(|next| last.checked_add(next)).unwrap_or(last)
    });
    Event::new(EventFields {
        id,
        at: after.map_or(now, |after| after.max(now)),
        node: turning.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person {
            person: turning.person,
        }),
        data: Data::SteerSwitched(Switched { on, place }),
    })
    .map(Some)
    .map_err(|error| NotTurned::Store(StoreError::new(error)))
}

/// Whether an answer about the setting names every launched session that may run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Knows {
    /// It does.
    All,
    /// The daemon does not know what it holds.
    NotAll,
    /// The daemon did not come to it in time, whatever it knows.
    Late,
}

/// The body of an answer: `holds`, what the daemon holds, and `next`, what its next start reads, with
/// `why`, `at` and `by`, `start_ms`, how long the start of the daemon took, `launched`,
/// `launched_known`, whether the daemon says what it holds, and `launched_late`, whether it does not since it did not
/// come to it in time. `still_out` says what may still arrive in a session after a turn off
/// ([`Withdrawn::still_out_beside`]), and nothing here.
pub fn said(
    holds: bool,
    stands: &Stands,
    took: Option<Duration>,
    (launched, knows): (&[SessionId], Knows),
) -> Value {
    json!({
        "holds": holds,
        "next": stands.on(),
        "why": stands.off.map(Why::as_str),
        "at": stands.at.map(|at| at.to_string()),
        "by": stands.by.map(|by| by.to_string()),
        "start_ms": took.map(Duration::as_millis),
        "launched": launched.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "launched_known": knows == Knows::All,
        "launched_late": knows == Knows::Late,
        "still_out": null,
    })
}

/// Whether the log holds a session that Hive launched and that started, by `followers`. The folder of the sessions is
/// there since then. A launch that did not start says nothing of it: the folder is made after its record. The tree
/// holds no session before its start.
pub fn launched_one(followers: &Followers) -> bool {
    let tree = one_of::<Tree>(followers);
    let runs = tree.runs().into_iter();
    let agents = runs.flat_map(|run| tree.agents(run.id));
    let mut sessions = agents.flat_map(|agent| tree.sessions(agent.agent.id));
    sessions.any(|session| tree.launched(session.id))
}

/// The sessions that Hive launched and that the log gives no end that stands.
pub struct ByTheLog {
    /// Those that never ended: whose harness did not say yet that it started, or that started and go on since.
    never_ended: Vec<SessionId>,
    /// Those that ended and go on again.
    went_on: Vec<SessionId>,
}

impl ByTheLog {
    /// Those that `followers` hold.
    pub fn of(followers: &Followers) -> Self {
        let (inbox, activity) = (one_of::<Inbox>(followers), one_of::<Activity>(followers));
        let tree = one_of::<Tree>(followers);
        // The tree holds no session before its start, so its end, where the launch did not begin, is no end of
        // the tree.
        let is_over =
            |session| (activity.moved(session)).is_some_and(|moved| moved.state == State::Ended);
        let starting = (activity.unstarted().into_iter())
            .filter(|session| inbox.launched(*session) && !is_over(*session));
        let live = one_of::<Unended>(followers).between(None, NonZeroU64::MAX);
        let (went_on, goes_on): (Vec<_>, Vec<_>) = (live.into_iter())
            .filter(|session| inbox.launched(*session))
            .partition(|session| {
                let states = tree.states(*session, activity);
                states.iter().any(|at| at.state == State::Ended)
            });
        Self {
            never_ended: starting.chain(goes_on).collect(),
            went_on,
        }
    }

    /// The sessions that Hive launched and that may run, in the order of their ids, where the daemon holds `held`
    /// ([`Launches::held`]):
    ///
    /// - each that it holds, whatever the log says: the record of a stop is the end of a session in the log, and
    ///   what runs of it is ended after that;
    /// - each that never ended by the log. The daemon holds a launch only once it looked at the program and the
    ///   profile, and it lets go of a session that has no end in two cases alone: where somebody took it up by hand while
    ///   it held it still, and the log holds its resume then, and where the launch was cut before the keeper of the
    ///   session started, so that no harness of it ever ran. So where it holds one of these no more, one of the two was so, or
    ///   the log lost its end, or its folder was taken away, and it may run all the same;
    /// - each that ended and goes on again, where the daemon does not say what it holds. Where it does, and does
    ///   not hold this one, somebody took it up by hand, and nothing that is said through Hive reaches it, with
    ///   steer on either.
    ///
    /// [`Launches::held`]: super::ruled::Launches::held
    pub fn launched(self, held: Option<BTreeSet<SessionId>>) -> Vec<SessionId> {
        let went_on = held.is_none().then_some(self.went_on);
        let all: BTreeSet<SessionId> = (held.into_iter().flatten())
            .chain(self.never_ended)
            .chain(went_on.into_iter().flatten())
            .collect();
        all.into_iter().collect()
    }
}

/// How a person reads the setting in a line of a command, from the body that [`said`] made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Told {
    /// How steer stands.
    pub says: String,
    /// What the person does where it does not stand as they turned it.
    pub advice: Option<&'static str>,
}

/// Who turned steer on, and when, as far as it is known.
fn by_whom(by: Option<&str>, at: Option<&str>) -> String {
    let by = by.map_or_else(String::new, |by| format!(" by the person {by}"));
    let at = at.map_or_else(String::new, |at| format!(" at {at}"));
    if by.is_empty() && at.is_empty() {
        return String::new();
    }
    format!(", turned on{by}{at}")
}

/// What `body` tells of the setting, or `None` where nobody ever turned it and it is off, or where the
/// body does not say.
pub fn told(body: &[u8]) -> Option<Told> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let holds = body.get("holds")?.as_bool()?;
    let next = body.get("next")?.as_bool()?;
    let why = body.get("why").and_then(Value::as_str);
    let told = |says: &str, advice| {
        Some(Told {
            says: says.to_owned(),
            advice,
        })
    };
    let turned = |name| body.get(name).and_then(Value::as_str);
    match (holds, next) {
        (true, true) => told(
            &format!("steer is on{}", by_whom(turned("by"), turned("at"))),
            None,
        ),
        (true, false) => told(
            "steer is on in the daemon that runs, and off from its next start",
            Some("hive daemon restart turns it off now"),
        ),
        (false, true) => told(
            "steer is off in the daemon that runs, and on from its next start",
            Some("hive daemon restart turns it on now, and hive steer off turns it off"),
        ),
        (false, false) if why == Some(Why::Never.as_str()) => None,
        (false, false) if why == Some(Why::Elsewhere.as_str()) => told(
            "steer is off, since it was turned on for another place or another machine",
            Some("hive steer on turns it on here"),
        ),
        (false, false) if why == Some(Why::Unread.as_str()) => told(
            "steer is off, since this build of Hive does not read how it was turned last",
            Some("update Hive, or turn it on again with hive steer on"),
        ),
        (false, false) => told("steer is off", None),
    }
}

/// What a start holds by what it read: whether steer is on, and what it says of it in the log of the
/// daemon. A log that did not read leaves it off.
pub fn at_start(read: &Result<Stands, ReadError>) -> (bool, Option<String>) {
    match read {
        Ok(stands) => (stands.on(), line(stands)),
        Err(error) => (
            false,
            Some(format!(
                "hive daemon: steer is off, as the log does not say whether the person turned it on: {error}"
            )),
        ),
    }
}

/// What a start says of the setting in the log of the daemon, or `None` where nobody ever turned it.
fn line(stands: &Stands) -> Option<String> {
    let at = stands
        .at
        .map_or_else(String::new, |at| format!(", by the turn of {at}"));
    let Some(why) = stands.off else {
        let (by, at) = (
            stands.by.map(|by| by.to_string()),
            stands.at.map(|at| at.to_string()),
        );
        let turned = by_whom(by.as_deref(), at.as_deref());
        return Some(format!(
            "hive daemon: steer is on{turned}: an answer that is given through Hive goes into the session that asked, where Hive launched it"
        ));
    };
    Some(match why {
        Why::Never => return None,
        Why::Off => format!("hive daemon: steer is off{at}"),
        Why::Elsewhere => format!(
            "hive daemon: steer is off{at}: it was turned on for another place or another machine, as this home was copied or moved, or the system does not say which machine this is. hive steer on turns it on here"
        ),
        Why::Unread => format!(
            "hive daemon: steer is off{at}: this build of Hive does not read that turn, as a later build wrote it or its row in the log is damaged (hive db check says which rows are). Update Hive, or turn it on with this build"
        ),
    })
}

/// What Windows says of the machine: the `MachineGuid` that its setup drew.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that reads a value of the registry, which the standard library does not give"
)]
fn machine() -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
    };

    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (key, value) = (
        wide(r"SOFTWARE\Microsoft\Cryptography"),
        wide("MachineGuid"),
    );
    // A UUID of 36 characters and its closing zero, with room.
    let mut text = [0u16; 128];
    let mut bytes = u32::try_from(size_of_val(&text)).map_err(io::Error::other)?;
    // SAFETY: both names end in a zero, `bytes` holds the length of `text` in bytes, and the type of
    // the value is not asked for.
    let answered = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &raw mut bytes,
        )
    };
    if answered != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(
            i32::try_from(answered).unwrap_or(i32::MAX),
        ));
    }
    let told = text.iter().take_while(|unit| **unit != 0).copied();
    Ok(String::from_utf16_lossy(&told.collect::<Vec<_>>()).into_bytes())
}

/// What Linux says of the machine: the id that its first start drew.
#[cfg(all(unix, not(target_os = "macos")))]
fn machine() -> io::Result<Vec<u8>> {
    let said = std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))?;
    let said = said.trim();
    // `uninitialized` stands there before the first start is over.
    let drawn = said.len() == 32 && said.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !drawn {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(said.as_bytes().to_vec())
}

/// What macOS says of the machine: the UUID of the host.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "the call of macOS that gives the UUID of the host, which the standard library does not give"
)]
fn machine() -> io::Result<Vec<u8>> {
    let mut id = [0u8; 16];
    let wait = libc::timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    // SAFETY: `id` has the 16 bytes of a UUID, and `wait` outlives the call.
    let answered = unsafe { libc::gethostuuid(id.as_mut_ptr(), &raw const wait) };
    if answered != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(id.to_vec())
}

#[cfg(test)]
mod tests;
