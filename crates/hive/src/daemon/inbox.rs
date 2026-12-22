//! The inbox in the daemon: what the jobs of the writer write for the needs-you items of phase 2
//! (`docs/concepts/needs-you.md`). The inbox of `hive-orch` decides (`hive_orch::inbox`) and the
//! daemon acts: after the events of a job, the job asks the writer's own copy of the inbox what to
//! raise and what falls due, and writes it in the same job (`hub.rs`, the function `inboxed`).
//!
//! It is off until phase 2: the installation's setting steer, which the door holds
//! ([`Door::steer`]) and which no daemon of this build turns on. While it is off, nothing is raised
//! and nothing falls due. The projection follows the log all the same, as it decides nothing.
//!
//! A request for a permission that a rule refused raises nothing: the harness has its answer
//! ([`refused`]).
//!
//! # Words
//!
//! The question of an item and its options are words, which a record never carries: each is a
//! body, which only a sanitizer's pass lets into the store ([`Passed`]). The hub holds the
//! sanitizer that it was given ([`Given::sanitizer`]), and the sanitizer of phase 1 where it was
//! given none, which passes nothing. Words go to the store only as [`Words`], which holds them only
//! where the sanitizer passed them. Words that it did not pass stay out of the store, and the item
//! keeps its facts and a reference that names no content: the scheme [`WITHHELD`] and a digest
//! drawn from the entropy of the job, so that no reference can be matched against the words.
//!
//! The doc of [`BodyRef`] says that only the store makes a reference. The store has no way yet to
//! make one that names no content: its one way, [`Blobs::put`], takes words that passed. So the
//! daemon makes the withheld reference here, until the store gives that way in a later change. A
//! reader resolves it to [`BlobError::Unknown`], as any reference that the store does not hold, so
//! no read of an item breaks.
//!
//! [`Door::steer`]: hive_api::contract::door::Door::steer
//! [`Given::sanitizer`]: super::hub::Given::sanitizer

use std::fmt::Write as _;

use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::needs::{Expired, Withdrawn};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::id::NodeId;
use hive_core::needs::{
    NeedsError, NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields,
};
use hive_core::time::Timestamp;
use hive_orch::inbox::due::{Due, cause, due};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::source::{Id, Question, Raise, permissions};
use hive_store::contract::{BlobError, Blobs, Passed, Sanitizer};

pub mod refused;

/// The scheme of a reference to words that the sanitizer did not pass, which the store never
/// held: it names no content.
pub const WITHHELD: &str = "withheld";

/// The random bytes of the digest of a withheld reference: 40 hexadecimal digits.
const WITHHELD_BYTES: usize = 20;

/// Why the inbox wrote nothing in a job. The job fails, and what it wrote is dropped.
#[derive(Debug)]
pub enum Unwritten {
    /// The system gave no randomness for a made id or a withheld reference.
    NoEntropy(NoEntropy),
    /// The store did not take a body.
    Body(BlobError),
    /// An item that the inbox composed breaks a rule of an item.
    Item(NeedsError),
    /// An event that the inbox composed breaks a rule of its kind.
    Event(EventError),
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEntropy(_) => f.write_str("the system gave no randomness for the inbox"),
            Self::Body(error) => write!(f, "the store did not take a body of the inbox: {error}"),
            Self::Item(error) => write!(f, "an item of the inbox breaks its rules: {error:?}"),
            Self::Event(error) => write!(f, "an event of the inbox breaks its kind: {error:?}"),
        }
    }
}

impl std::error::Error for Unwritten {}

/// Words on their way to the store: held only where a sanitizer passed them.
///
/// The one way to make it is [`Words::of`], which asks the sanitizer: words that it did not pass
/// are dropped there, so no value of this type carries words that no sanitizer passed.
pub enum Words {
    /// Words that the sanitizer passed.
    Passed(Passed),
    /// Words that it did not pass, which this value no longer holds.
    Withheld,
}

impl Words {
    /// The words, as the sanitizer judged them: held where it passed them, dropped where not.
    pub fn of(sanitizer: &dyn Sanitizer, words: &str) -> Self {
        Passed::through(sanitizer, words.as_bytes().to_vec()).map_or(Self::Withheld, Self::Passed)
    }

    /// The reference of the words: the store's, once it holds the words that passed, or a
    /// withheld reference drawn from `entropy`, with nothing stored.
    pub fn body(self, blobs: &mut dyn Blobs, entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
        match self {
            Self::Passed(passed) => blobs.put(passed).map_err(Unwritten::Body),
            Self::Withheld => withheld(entropy),
        }
    }
}

/// A reference that names no content: the scheme [`WITHHELD`] and a digest drawn from `entropy`.
pub fn withheld(entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
    let mut bytes = Vec::with_capacity(WITHHELD_BYTES);
    while bytes.len() < WITHHELD_BYTES {
        bytes.extend_from_slice(&entropy.draw().map_err(Unwritten::NoEntropy)?);
    }
    bytes.truncate(WITHHELD_BYTES);
    let mut text = format!("{WITHHELD}:");
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(BodyRef::try_from(text)
        .unwrap_or_else(|_| unreachable!("a withheld reference is a reference")))
}

/// What a job of the writer is given to write for the inbox: the node of the home, the clock and
/// the entropy of the job, and the sanitizer of the hub.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    /// The node of the home.
    pub node: NodeId,
    /// The clock: the time of a raise, and of the made ids.
    pub clock: &'a dyn Clock,
    /// The entropy of the made ids and of the withheld references.
    pub entropy: &'a dyn Entropy,
    /// The sanitizer, which passes the words of an item, or nothing.
    pub sanitizer: &'a dyn Sanitizer,
}

/// The words of a question.
pub fn asked(question: &Question) -> String {
    match question {
        Question::Permission { tool, .. } => {
            format!("A session asks for the permission to use the tool {tool}.")
        }
        Question::Done => "A session is done and waits for you.".to_owned(),
    }
}

/// The events `needs_you.raised` of what the inbox raises now: an item for each request for a
/// permission that waits and has none, in the order of the requests, but for one that a rule
/// refused by `settled`. Each body is put in `blobs` where the sanitizer passed it.
pub fn raises(
    inbox: &Inbox,
    settled: &refused::Settled,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    permissions(inbox)
        .into_iter()
        .filter(|raise| match raise.kind {
            NeedsYouKind::Permission { request } => !settled.is_refused(request),
            _ => true,
        })
        .map(|raise| raised(raise, blobs, around))
        .collect()
}

/// The event that raises one item, at the time of the clock.
fn raised(raise: Raise, blobs: &mut dyn Blobs, around: &Around<'_>) -> Result<Event, Unwritten> {
    let entropy = around.entropy;
    let id = match raise.id {
        Id::Derived(id) => id,
        Id::Made => made(around)?.id(NeedsYouId::new),
    };
    let question = Words::of(around.sanitizer, &asked(&raise.question)).body(blobs, entropy)?;
    let mut options = Vec::with_capacity(raise.options.len());
    for (text, then) in &raise.options {
        options.push(NeedsYouOption {
            text: Words::of(around.sanitizer, text).body(blobs, entropy)?,
            then: Words::of(around.sanitizer, then).body(blobs, entropy)?,
        });
    }
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: raise.kind,
        question,
        options,
        recommended: raise.recommended,
        deadline: raise.deadline,
    })
    .map_err(Unwritten::Item)?;
    event(
        around,
        around.clock.now(),
        (raise.run, raise.agent, raise.session, raise.turn),
        Data::NeedsYouRaised(item),
    )
}

/// The events of what falls due at `now`: the expiry of an item at its deadline, and the
/// withdrawal of an item at the time of the event that took its cause away, in the order of the
/// numbers of the items.
pub fn falls_due(
    inbox: &Inbox,
    now: Timestamp,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events = Vec::new();
    for thing in due(inbox, now) {
        let item = match thing {
            Due::Expire { item } | Due::Withdraw { item, .. } => item,
        };
        let Some(entry) = inbox.entry(item) else {
            continue;
        };
        let place = (entry.run, entry.agent, entry.session, entry.turn);
        let (at, data) = match thing {
            Due::Expire { item } => (
                entry.raised.deadline.unwrap_or(now),
                Data::NeedsYouExpired(Expired { item }),
            ),
            Due::Withdraw { item, cause: by } => (
                cause(inbox, &entry).map_or(now, |(at, _)| at),
                Data::NeedsYouWithdrawn(Withdrawn { item, cause: by }),
            ),
        };
        events.push(event(around, at, place, data)?);
    }
    Ok(events)
}

/// One draw of the clock and the entropy of the job.
fn made(around: &Around<'_>) -> Result<hive_core::clock::Draw, Unwritten> {
    draw(around.clock, around.entropy).map_err(Unwritten::NoEntropy)
}

/// An event of Hive at a time and a place of the tree, with a made id and no actor.
fn event(
    around: &Around<'_>,
    at: Timestamp,
    (run, agent, session, turn): (
        Option<hive_core::id::RunId>,
        Option<hive_core::id::AgentId>,
        Option<hive_core::id::SessionId>,
        Option<hive_core::id::TurnId>,
    ),
    data: Data,
) -> Result<Event, Unwritten> {
    Event::new(EventFields {
        id: made(around)?.id(EventId::new),
        at,
        node: around.node,
        source: Source::Hive,
        run,
        agent,
        session,
        turn,
        actor: None,
        data,
    })
    .map_err(Unwritten::Event)
}

pub mod sender;

#[cfg(test)]
pub(crate) mod tests;
