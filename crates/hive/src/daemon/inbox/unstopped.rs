//! A stop that the daemon recorded and could not carry out: what the log and the inbox then say of its session.
//!
//! A stop of the person is recorded as the end `stopped` of the session before anything is done, as the contract of
//! `sessions.stop` says. So is the end `rotated` of a session whose agent goes on in the next one, by the word of the
//! person or by a rule: to end the session before is a stop as well. Where the keeper of the session does not answer, or
//! cannot end the harness, the session goes on while every surface shows it as ended. So the part that holds it
//! (`launched/part.rs`) looks at the process of the harness itself after each try that failed, and says what it found
//! through [`Write::not_stopped`](crate::daemon::served::Write::not_stopped):
//!
//! | What the part found | What is written |
//! |---|---|
//! | The harness runs: the process of its id, of its time of creation and of this boot | `session.resumed`, where an end stands, and an item that says so |
//! | The system does not say whether it runs | no `session.resumed`: an item that says that Hive does not know |
//! | It ended, though Hive had given the rotation up | an item that says so, and the end that stands stays |
//!
//! **Nothing is written of what the log does not hold**: a session that Hive did not launch, or a stop that is not
//! recorded. A process that can be no harness, as the first one of the system or the daemon itself, is taken for one that
//! nobody knows, and the words then name no command, since that one would end more than the session.
//!
//! **The resume takes the end back** for all that reads the log, as a session that had ended and goes on under the same
//! id. Hive writes it of its own, so it names no actor: nobody asked for it. It is written only where the end stands,
//! or where the inbox takes the session for one that ended, and what the part found is asked for once more in the job
//! that writes it. A process that ends right after is found by the next look of the part, which writes the end again.
//!
//! **The item** is a question that recommends nothing, so no standing rule takes it. It stands at the run and names the
//! session in its words: at the session it would have it wait for the person, and go on as they answer, while nobody in
//! it asked and nothing goes in. A session has one at a time. A later stop, and another thing that the part found, take it
//! away and raise another one. What was told last of a stop is not told again, however often the daemon starts, and not
//! after the person has seen it either. It says who asked for the end, and of a rotation that no new session begins: the
//! part gives the rotation up as it finds that the session before may run on, and asks for the end of that one no more. So
//! the item of one that runs names no command that ends it. What was asked before that may still be carried out: the item that says so takes
//! the place of the first one. Of a rotation nothing is written once a later stop is recorded, which is told in its place.
//! Nothing in the inbox takes such an item away. The
//! part does it ([`Write::stop_over`](crate::daemon::served::Write::stop_over)) at each end of the session that it makes
//! stand, and where the person prompts the session after the stop.
//!
//! With the setting steer off no item is raised, as no other is. The end is taken back all the same, since a session
//! that runs has not ended.

use std::num::NonZeroUsize;

use hive_core::actor::Actor;
use hive_core::event::needs::Withdrawn;
use hive_core::event::session::Resumed;
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::spine::EndCause;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::item::State;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::{Blobs, Entry, Projection as _, ReadError, Reader, Scope};
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::last::Mark;

use super::{Around, Unwritten, Words, event, uninterrupted};

/// What the part that holds the sessions found of a harness that a stop did not end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Harness {
    /// It runs, as the process of this id.
    Runs(u32),
    /// The system does not say whether it runs. It was the process of this id, where the part knows one.
    Unknown(Option<u32>),
    /// It ended, after the rotation that had asked for that was given up.
    EndedLate,
}

impl Harness {
    /// The same, but where its process can be no harness: then nobody knows of one. The ids 0 and 1 are the system's.
    /// `kill` takes `-1` for every process of the person, and may read an id past those of the system as that. The daemon
    /// is no harness.
    fn checked(self) -> Self {
        let can_be = |id: u32| id > 1 && i32::try_from(id).is_ok() && id != std::process::id();
        match self {
            Self::Runs(process) if can_be(process) => self,
            Self::Unknown(process) => Self::Unknown(process.filter(|process| can_be(*process))),
            Self::Runs(_) => Self::Unknown(None),
            Self::EndedLate => self,
        }
    }

    /// What an item says of it.
    const fn found(self) -> Found {
        match self {
            Self::Runs(_) => Found::Runs,
            Self::Unknown(_) => Found::Unknown,
            Self::EndedLate => Found::EndedLate,
        }
    }
}

/// What an item about a stop says of the harness. A stop has one item at a time, and another one for each of these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Found {
    Runs,
    Unknown,
    EndedLate,
}

impl Found {
    const ALL: [Self; 3] = [Self::Runs, Self::Unknown, Self::EndedLate];

    /// Its word in the id of the item.
    const fn word(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Unknown => "unknown",
            Self::EndedLate => "ended-late",
        }
    }
}

/// Who asked for an end of a session that Hive carries out, and for what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    /// The person stopped the session.
    Stop,
    /// The person had its agent go on in the next session.
    Rotation,
    /// A rule or a schedule had.
    RotationByRule,
}

impl Asked {
    /// That of the end `end` which `actor` asked for, and `None` of an end that is none of a command of Hive.
    fn of(end: EndCause, actor: Option<&Actor>) -> Option<Self> {
        match (end, actor) {
            (EndCause::Stopped {}, _) => Some(Self::Stop),
            (EndCause::Rotated {}, Some(Actor::Person { .. })) => Some(Self::Rotation),
            (EndCause::Rotated {}, _) => Some(Self::RotationByRule),
            _ => None,
        }
    }

    /// What was asked of `session` and not done, in words that a colon or a full stop follows.
    fn words(self, session: SessionId) -> String {
        let who = match self {
            Self::Stop => {
                return format!(
                    "You stopped the session {session}, and Hive could not carry that out"
                );
            }
            Self::Rotation => "You",
            Self::RotationByRule => "A rule",
        };
        format!(
            "{who} had the session {session} end for its agent to go on in a new one, and Hive could not carry that out"
        )
    }

    /// What becomes of the next session, before the next sentence.
    const fn next(self) -> &'static str {
        match self {
            Self::Stop => "",
            Self::Rotation | Self::RotationByRule => "No new session begins. ",
        }
    }

    /// Whether it is given up where it cannot be carried out.
    const fn is_given_up(self) -> bool {
        matches!(self, Self::Rotation | Self::RotationByRule)
    }

    /// What follows the one option of an item that says `found`.
    const fn seen(self, found: Found) -> &'static str {
        match (self, found) {
            (Self::Stop, _) => {
                "The point leaves the inbox. Hive goes on trying to stop the session."
            }
            (_, Found::Unknown) => {
                "The point leaves the inbox. Hive goes on looking whether the session runs."
            }
            (_, Found::Runs) => "The point leaves the inbox. The session goes on.",
            (_, Found::EndedLate) => "The point leaves the inbox.",
        }
    }
}

/// A stop that was not carried out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotStopped {
    /// The session.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The event that records the stop, the last one where there are several.
    pub stop: EventId,
    /// What was found of its harness.
    pub harness: Harness,
}

/// Asks once more whether what the part found holds, in the job that writes it. It runs on the thread of the writer.
pub type Still = Box<dyn FnOnce() -> bool + Send>;

/// The one option of the items.
const SEEN: &str = "I have seen it";

/// How many events of a session one read of the log takes.
const PAGE: NonZeroUsize = NonZeroUsize::new(1_000).expect("not zero");

/// The id of the item number `number`, from 0, about the stop that `stop` records, which says `found` of the session.
fn item_of(session: SessionId, stop: EventId, found: Found, number: u32) -> Option<NeedsYouId> {
    let what = found.word();
    let named = ExternalId::from_reported(&format!("hive:stop:{stop}:{what}:{number}")).ok()?;
    Some(NeedsYouId::derived(session, &named))
}

/// The command by which the person ends the harness `process`, on Windows and elsewhere, with what it started as far as
/// that reaches: a process that made a session or a group of its own is not in the group, and `taskkill` finds none
/// whose parent ended. It is written so that each shell takes it: Git Bash makes a path of a word that begins with a
/// slash, and `dash` takes no `--` behind `-KILL`.
fn by_hand(process: u32, on_windows: bool) -> String {
    if on_windows {
        format!("taskkill -F -T -PID {process}")
    } else {
        // The harness leads a process group of its own.
        format!("kill -s KILL -- -{process}")
    }
}

/// The question of the item about a stop of `session` that was `asked` for, of a daemon that runs on Windows or not. The
/// command stands on the last line alone, so that no surface breaks it between two rows.
fn question(session: SessionId, asked: Asked, harness: Harness, on_windows: bool) -> String {
    let is_given_up = asked.is_given_up();
    let (asked, next) = (asked.words(session), asked.next());
    match harness {
        Harness::Runs(process) if is_given_up => format!(
            "{asked}: its harness still runs, as the process {process} of this node. \
             Hive gave that up, so the session goes on. {next}\
             What Hive had asked for may still end it in the next minutes, and then another point says so."
        ),
        Harness::EndedLate => format!(
            "{asked}. Hive gave that up, and the session ended after that all the same. \
             No new session began, so nobody goes on with its work. Continue the session to have that done."
        ),
        Harness::Runs(process) => format!(
            "{asked}: its harness still runs, as the process {process} of this node. \
             Hive tries it again every minute, and this point goes by itself once the process has ended. \
             To end it by hand, run on this node:\n{}",
            by_hand(process, on_windows)
        ),
        Harness::Unknown(Some(process)) => format!(
            "{asked}. Hive does not know whether it still runs: \
             the system does not say whether the process {process} of this node is its harness. {next}Look at that process first. \
             Where it is the harness, end it by hand on this node:\n{}",
            by_hand(process, on_windows)
        ),
        Harness::Unknown(None) => format!(
            "{asked}. Hive does not know whether it still runs, \
             and has no process to name. {next}Look on this node for a harness that runs in the folder of that session, and end it by hand."
        ),
    }
}

/// What the log says of a session that was stopped or interrupted.
#[derive(Default)]
pub struct Ends {
    /// Whether Hive launched it, or went on with it at somebody's word.
    launched: bool,
    /// The events of its stops, each with who asked for it.
    stops: Vec<(EventId, Asked)>,
    /// The events of its interrupts, each with the first end of a turn of its agent or of the session after it.
    interrupts: Vec<(EventId, Option<EventId>)>,
    /// Whether an end of it stands.
    stands: bool,
    /// The time of its latest end, whether it stands or not.
    last: Option<Timestamp>,
    /// The end that the log took last, whether it stands or not.
    end: Option<EventId>,
}

/// An item about a stop, as the inbox holds it.
struct Point {
    item: NeedsYouId,
    number: u32,
    found: Found,
    state: State,
}

impl Ends {
    /// Those of `session`, whose agent is `agent`, by the whole of its events: the views of the hub may have folded a
    /// session that was stopped long ago.
    ///
    /// # Errors
    ///
    /// Where the log does not read.
    pub fn of(reader: &dyn Reader, session: SessionId, agent: AgentId) -> Result<Self, ReadError> {
        let (mut ends, mut tree) = (Self::default(), Tree::default());
        let scope = Scope::Session(session);
        let mut after = None;
        loop {
            let page = reader.read(&scope, after.as_ref(), PAGE)?;
            for stored in page.entries.iter().filter_map(Entry::event) {
                tree.apply(stored);
                let ReadEvent::Read(event) = &stored.event else {
                    continue;
                };
                let ends_a_turn = match event.data {
                    Data::TurnEnded(_) => event.agent == Some(agent),
                    Data::SessionEnded(_) => true,
                    _ => false,
                };
                if ends_a_turn {
                    (ends.interrupts.iter_mut()).for_each(|(_, over)| {
                        over.get_or_insert(event.id);
                    });
                }
                if Mark::of(event) == Some(Mark::Hive) {
                    ends.launched = true;
                }
                match &event.data {
                    Data::SessionInterrupted(_) => ends.interrupts.push((event.id, None)),
                    Data::SessionLaunched(_) => ends.launched = true,
                    Data::SessionEnded(end) => {
                        ends.last = ends.last.max(Some(event.at));
                        (ends.stands, ends.end) = (true, Some(event.id));
                        let asked = Asked::of(end.cause, event.actor.as_ref());
                        ends.stops.extend(asked.map(|asked| (event.id, asked)));
                    }
                    Data::SessionResumed(_) => ends.stands = false,
                    _ => {}
                }
            }
            if !page.more || page.until.is_none() || page.until == after {
                break;
            }
            after = page.until;
        }
        // The tree holds no session that the log holds no start of. Nothing but a resume went on in such a one.
        let sessions = tree.sessions(agent);
        if let Some(record) = sessions.iter().find(|record| record.id == session) {
            ends.stands = record.end.is_some();
        }
        Ok(ends)
    }

    /// The items about the stop `stop` that `inbox` holds, the last one last.
    fn told_of(inbox: &Inbox, session: SessionId, stop: EventId) -> Vec<Point> {
        let of = |number| {
            Found::ALL.into_iter().find_map(|found| {
                let item = item_of(session, stop, found, number)?;
                let state = inbox.entry(item)?.state();
                Some(Point {
                    item,
                    number,
                    found,
                    state,
                })
            })
        };
        (0..).map_while(of).collect()
    }

    /// The items about its stops and its interrupts that wait in `inbox`.
    fn waiting(&self, inbox: &Inbox, session: SessionId) -> Vec<NeedsYouId> {
        let told = |(stop, _): &(EventId, Asked)| Self::told_of(inbox, session, *stop);
        let waits = |last: Point| last.state.waits().then_some(last.item);
        (self.stops.iter().flat_map(told))
            .filter_map(waits)
            .chain(self.waits_of_interrupts(inbox, session))
            .collect()
    }

    /// The items about its interrupts that wait in `inbox`.
    pub(super) fn waits_of_interrupts(&self, inbox: &Inbox, session: SessionId) -> Vec<NeedsYouId> {
        let items = self.interrupts.iter();
        let items = items.filter_map(|(of, _)| uninterrupted::item_of(session, *of));
        let waits = |item: &NeedsYouId| inbox.entry(*item).is_some_and(|of| of.state().waits());
        items.filter(waits).collect()
    }

    /// The items about its interrupts that wait in `inbox` though a turn or the session ended after the interrupt, each
    /// with the event of that end.
    pub(super) fn waits_after_an_end(
        &self,
        inbox: &Inbox,
        session: SessionId,
    ) -> Vec<(NeedsYouId, EventId)> {
        let over = (self.interrupts.iter()).filter_map(|(of, over)| Some((of, (*over)?)));
        over.filter_map(|(of, over)| Some((uninterrupted::item_of(session, *of)?, over)))
            .filter(|(item, _)| inbox.entry(*item).is_some_and(|of| of.state().waits()))
            .collect()
    }

    /// Whether Hive launched the session and an end of it stands.
    pub(super) fn is_over(&self) -> bool {
        self.launched && self.stands
    }

    /// Whether Hive launched the session, the log holds its interrupt `interrupt`, and no turn of it and no end came
    /// after that.
    pub(super) fn may_go_on(&self, interrupt: EventId) -> bool {
        self.launched && self.interrupts.contains(&(interrupt, None))
    }
}

/// Whether an item waits in `inbox` that can be one about a stop or an interrupt: a question at a run, at `run` where that
/// is given, and at no session. The log is read only then.
pub fn may_wait(inbox: &Inbox, run: Option<RunId>) -> bool {
    (inbox.waiting().iter()).any(|entry| {
        let asks = matches!(entry.raised.kind, NeedsYouKind::Question {});
        let there = entry.run.is_some_and(|of| run.is_none_or(|run| run == of));
        asks && there && entry.session.is_none()
    })
}

/// The time right after `at`.
fn after(at: Timestamp) -> Option<Timestamp> {
    at.checked_add(Duration::from_millis(1).ok()?)
}

/// The events that withdraw `items`, whose cause the event `cause` took away.
pub(super) fn withdrawn(
    items: Vec<NeedsYouId>,
    inbox: &Inbox,
    (at, cause): (Timestamp, EventId),
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    (items.into_iter())
        .filter_map(|item| inbox.entry(item))
        .map(|entry| {
            let item = entry.raised.id;
            let place = (entry.run, entry.agent, entry.session, entry.turn);
            let withdrawn = Data::NeedsYouWithdrawn(Withdrawn { item, cause });
            event(around, at, place, None, withdrawn)
        })
        .collect()
}

/// The events of a stop that was not carried out, as `told` says it (the module doc), by the `ends` of its session and
/// the `inbox` as the writer sees them. With no `raises` no item is raised.
///
/// # Errors
///
/// Where the store takes no body, or an event cannot be made.
pub fn told(
    told: NotStopped,
    (ends, inbox): (&Ends, &Inbox),
    (raises, blobs): (bool, &mut dyn Blobs),
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let NotStopped {
        session,
        run,
        agent,
        stop,
        harness,
    } = told;
    let mut events = Vec::new();
    let asked = ends.stops.iter().find(|(of, _)| *of == stop);
    let Some((_, asked)) = asked.filter(|_| ends.launched) else {
        return Ok(events);
    };
    let harness = harness.checked();
    let found = harness.found();
    // Who stopped the session after a rotation wants it ended, whatever became of that.
    let last = ends.stops.last();
    let holds = match found {
        Found::EndedLate => ends.stands && last.is_some_and(|(_, asked)| asked.is_given_up()),
        _ => !asked.is_given_up() || last.is_some_and(|(of, _)| *of == stop),
    };
    if !holds {
        return Ok(events);
    }
    let runs = found == Found::Runs;
    let mut at = around.clock.now();
    if runs {
        // An end that a clock set back since left ahead of the time is taken back too, and once.
        let last = ends.last.and_then(after);
        let taken_back = last.map_or(at, |last| last.max(at));
        if ends.stands || inbox.session_ended(session, taken_back).is_some() {
            at = taken_back;
            let resumed = Data::SessionResumed(Resumed {
                rotation: None,
                placement: None,
            });
            let place = (Some(run), Some(agent), Some(session), None);
            events.push(event(around, at, place, None, resumed)?);
        }
    }
    let last = Ends::told_of(inbox, session, stop).pop();
    // What the person was told of this stop, where the part found the same as then.
    let same = last.as_ref().filter(|last| last.found == found);
    let mut others = ends.waiting(inbox, session);
    others.retain(|item| same.is_none_or(|same| same.item != *item));
    let settled = if found == Found::EndedLate {
        ends.end
    } else {
        events.first().map(|resumed| resumed.id)
    };
    let cause = (at, settled.unwrap_or(stop));
    events.extend(withdrawn(others, inbox, cause, around)?);
    let is_told =
        same.is_some_and(|same| same.state.waits() || matches!(same.state, State::Answered(_)));
    let number = last.as_ref().map_or(0, |last| last.number + 1);
    let item = item_of(session, stop, found, number);
    let Some(item) = item.filter(|_| raises && !is_told) else {
        return Ok(events);
    };
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(blobs, around.entropy);
    let raised = RaisedItem::new(RaisedItemFields {
        id: item,
        kind: NeedsYouKind::Question {},
        question: body(&question(session, *asked, harness, cfg!(windows)))?,
        options: vec![NeedsYouOption {
            text: body(SEEN)?,
            then: body(asked.seen(found))?,
        }],
        recommended: None,
        deadline: None,
    })
    .map_err(Unwritten::Item)?;
    let place = (Some(run), None, None, None);
    let raised = Data::NeedsYouRaised(raised);
    events.push(event(around, at, place, None, raised)?);
    Ok(events)
}

/// The events that take away each item about a stop or an interrupt of `session` that waits, once `cause` settled what
/// became of the session: its end, or a prompt of the person after the stop.
///
/// # Errors
///
/// Where an event cannot be made.
pub fn over(
    session: SessionId,
    cause: EventId,
    (ends, inbox): (&Ends, &Inbox),
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let items = ends.waiting(inbox, session);
    withdrawn(items, inbox, (around.clock.now(), cause), around)
}

#[cfg(test)]
mod tests;
