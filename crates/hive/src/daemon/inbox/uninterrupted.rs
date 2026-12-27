//! An interrupt of the person that the daemon recorded and that did not reach its session, or of which nobody knows
//! whether it did: what the inbox then says of it.
//!
//! An interrupt, the pause of a session, is recorded as `session.interrupted` before anything is done, and it is sent
//! once: a late one would cut a later turn (`launched/part.rs`). Where the keeper of the session does not answer, or the
//! daemon ends first, the turn goes on while the person takes it for cut. So the part that holds the session says it
//! through [`Write::not_interrupted`](crate::daemon::served::Write::not_interrupted), and the person has an item.
//!
//! Nothing is taken back, unlike after a stop that was not carried out (`unstopped.rs`): the event says that an interrupt
//! was asked for, and changes nothing that a surface shows of the session.
//!
//! **The item** is a question that recommends nothing, so no standing rule takes it, and it stands at the run, both as
//! that of a stop and for its reasons. There is one of each interrupt at the most, however often the part says it, and
//! one of a session at a time: a later interrupt or a stop that fails takes its place.
//!
//! **Nothing is written of what the log does not hold**, or of what is over: a session that Hive did not launch, an
//! interrupt that is not recorded, and one after which a turn of the session or the session itself ended.
//!
//! **It goes** once a turn of the session's own agent or the session ends after the interrupt, as a hook tells it or as
//! the watch of the processes finds the harness gone ([`turned`]), once a later interrupt reached the session, once the
//! session ended or the person prompted it after a stop
//! ([`Write::stop_over`](crate::daemon::served::Write::stop_over)), as the person answers it, and by itself after
//! [`STANDS`]: by then the turn is over, or the person sees that it runs. A hook may tell the end of a turn late, as one
//! that waited in the spool while no daemon ran.
//!
//! With the setting steer off the hub asks for nothing here, so no item is raised, as no other is.

use hive_core::event::{Data, Event, EventId};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::time::Duration;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::Blobs;

use super::unstopped::{Ends, withdrawn};
use super::{Around, Unwritten, Words, event};

/// How long an item stands, in milliseconds: an hour.
pub const STANDS: u64 = 3_600_000;

/// What became of an interrupt that was not carried out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Became {
    /// It did not reach the session.
    NotSent,
    /// It went to the keeper of the session, which did not say that it is written, so it may still arrive.
    MayArrive,
    /// The daemon ended before it said what became of it.
    Cut,
}

/// An interrupt that was not carried out, or of which nobody knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotInterrupted {
    /// The session.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The event that records the interrupt.
    pub interrupt: EventId,
    /// What became of it.
    pub became: Became,
}

/// The one option of the items, with what follows it.
const SEEN: (&str, &str) = (
    "I have seen it",
    "The point leaves the inbox. Hive does nothing more about this pause.",
);

/// The id of the item about the interrupt that `interrupt` records.
pub(super) fn item_of(session: SessionId, interrupt: EventId) -> Option<NeedsYouId> {
    let named = ExternalId::from_reported(&format!("hive:interrupt:{interrupt}")).ok()?;
    Some(NeedsYouId::derived(session, &named))
}

/// The question of the item about an interrupt of `session`. The command stands on the last line alone, so that no
/// surface breaks it between two rows.
fn question(session: SessionId, became: Became) -> String {
    let what = match became {
        Became::NotSent => {
            "and Hive could not carry that out: the interrupt did not reach the session. A turn that ran then goes on."
        }
        Became::MayArrive => {
            "and Hive does not know whether that was carried out: the interrupt went out, and nothing says that it arrived. A turn that ran then may go on."
        }
        Became::Cut => {
            "and Hive does not know whether that was carried out: the daemon ended first. A turn that ran then may go on."
        }
    };
    format!(
        "You paused the session {session}, {what} \
         Hive does not send it again by itself, since a late one would cut a later turn. \
         Look at the session. Where the turn still runs, pause it again:\nhive steer pause {session}"
    )
}

/// The events of an interrupt that was not carried out, as `told` says it (the module doc), by what the log says of its
/// session (`ends`) and the `inbox` as the writer sees them.
///
/// # Errors
///
/// Where the store takes no body, or an event cannot be made.
pub fn told(
    told: NotInterrupted,
    (ends, inbox): (&Ends, &Inbox),
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let NotInterrupted {
        session,
        run,
        agent: _,
        interrupt,
        became,
    } = told;
    let item = item_of(session, interrupt).filter(|item| inbox.entry(*item).is_none());
    let Some(item) = item.filter(|_| ends.may_go_on(interrupt)) else {
        return Ok(Vec::new());
    };
    let at = around.clock.now();
    let others = ends.waits_of_interrupts(inbox, session);
    let mut events = withdrawn(others, inbox, (at, interrupt), around)?;
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(blobs, around.entropy);
    let raised = RaisedItem::new(RaisedItemFields {
        id: item,
        kind: NeedsYouKind::Question {},
        question: body(&question(session, became))?,
        options: vec![NeedsYouOption {
            text: body(SEEN.0)?,
            then: body(SEEN.1)?,
        }],
        recommended: None,
        deadline: Duration::from_millis(STANDS)
            .ok()
            .and_then(|stands| at.checked_add(stands)),
    })
    .map_err(Unwritten::Item)?;
    let place = (Some(run), None, None, None);
    let raised = Data::NeedsYouRaised(raised);
    events.push(event(around, at, place, None, raised)?);
    Ok(events)
}

/// The events that take away each item about an interrupt of `session` that waits, once `cause` records a later one that
/// reached it.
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
    let items = ends.waits_of_interrupts(inbox, session);
    withdrawn(items, inbox, (around.clock.now(), cause), around)
}

/// The events that take away each item about an interrupt of `session` that waits though a turn of its agent, or the
/// session, ended after that interrupt.
///
/// # Errors
///
/// Where an event cannot be made.
pub fn turned(
    session: SessionId,
    (ends, inbox): (&Ends, &Inbox),
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let at = around.clock.now();
    let over = ends.waits_after_an_end(inbox, session).into_iter();
    let events = over.map(|(item, end)| withdrawn(vec![item], inbox, (at, end), around));
    Ok(events.collect::<Result<Vec<_>, _>>()?.concat())
}
