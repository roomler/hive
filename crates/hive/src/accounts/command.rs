//! The two commands of the person on the order of their accounts: a skip as a job on the writer of the store
//! ([`skip`]), and a new order as work that writes the accounts file and then gives its job ([`set`]). `hive_api::contract::account_order` says what each takes and refuses.
//!
//! Whose a request is, the person's or that of a process of a session, is asked where the socket takes it
//! (`crate::daemon::inbox::sender`), and not here: here the actor of the credential is held to be a person,
//! which the token that every process of the person can read says as well. So a route gives a request to
//! them only where that question stands before it.
//!
//! No job of the writer asks the disk, so a new order is written into the accounts file before the job
//! (`crate::daemon::served`, Work before a command). Such work runs one piece at a time, so of two commands the
//! second reads what the first wrote.
//!
//! The daemon judges such a command once more, since its process may count as one of a session by then. The work
//! asks for that as the last thing before the new order is in the file, and writes nothing where it refuses.
//! From there on the command is refused no more, and its job records the order. Two cases leave the new order with
//! no event of it: a daemon that ends between the file and the event, and a store that does not take or keep the
//! event, also where its queue is full, and the person is told then that the command failed. The file is what
//! holds in both, and it has the order that they asked for.
//!
//! The last word on a skip holds, by its time (`super::skips`). So a word is written later than the one before
//! it on the same account, also where the clock stands still or was set back, as a change of a task is: the
//! person was told that it is done. The job reads the word before it as the writer sees the log, and reads the
//! events of that one kind alone.

use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use hive_api::contract::account_order::{OrderBody, SkipBody};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::server::{Answer, problem};
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::account::{Reordered, SkipSet};
use hive_core::event::{Data, Event, EventFields, EventId, KindName, Source};
use hive_core::id::{AccountId, NodeId};
use hive_core::time::{Duration, Timestamp};
use hive_registry::kinds::accounts::NotReordered;
use hive_store::contract::{Appended, Entry, Projection as _, Reader, StoreError};

use super::file::{self, Unwritten};
use super::skips::Skips;
use crate::daemon::served::{Decided, Judges, Writing};
use crate::setup::claude::files::Files;

/// What the answer of [`conflict`] says.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// Why a command wrote nothing where its event could not be made.
const NOT_MADE: &str = "The event of the command was not made.";

/// How many events a page of the words on a skip holds.
const PAGE: NonZeroUsize = NonZeroUsize::new(256).expect("256 is not 0");

/// The job of a command, on the writer of the store.
pub type Job = Box<dyn FnOnce(&mut dyn Writing) -> Result<Decided, StoreError> + Send>;

/// The work of a new order, beside the lock of the hub and apart from the writer: it writes the accounts file,
/// where what it is given passes the command still, and gives the job that records it, or the answer that
/// refuses the command.
pub type Work = Box<dyn FnOnce(Judges<'_>) -> Result<Job, Answer> + Send>;

/// The answer to a command whose id came before with another path or body.
pub fn conflict() -> Answer {
    problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[])
}

/// Who asks for a command, and what its event is made of.
#[derive(Clone, Copy)]
pub struct Asks<'a> {
    /// The actor of the credential.
    pub actor: Option<&'a Actor>,
    /// The node of the daemon.
    pub node: NodeId,
    /// The clock.
    pub clock: &'a dyn Clock,
    /// The entropy, for the made ids.
    pub entropy: &'a dyn Entropy,
}

/// The command that leaves an account of the person's list, whose ids are `listed`, out of the order, or takes that back.
pub fn skip(body: SkipBody, listed: &[AccountId], asks: Asks<'_>) -> Result<Job, Problem> {
    let person = person(asks.actor)?;
    let SkipBody {
        account,
        skipped,
        until,
    } = body;
    if !listed.contains(&account) {
        return Err(Problem::new(
            ErrorCode::NotFound,
            "No account of the list has this id.",
        ));
    }
    if !skipped && until.is_some() {
        return Err(refused(
            "A skip that is taken back has no end: send until as null.",
        ));
    }
    if until.is_some_and(|until| until <= asks.clock.now()) {
        return Err(refused(
            "The end of the skip has passed: name a later one, or null to skip the account until you take it back.",
        ));
    }
    let set = SkipSet {
        account,
        skipped,
        until,
    };
    let mut fields = fields(Data::AccountSkipSet(set), person, asks)?;
    Ok(Box::new(move |writing| {
        if let Some(last) = last_word(account, writing)? {
            fields.at = later(fields.at, last);
        }
        let event = text(fields).ok_or_else(|| StoreError::new(NOT_MADE))?;
        recorded(&event, writing)
    }))
}

/// The time of the last word on the skip of an account, as the writer sees the log.
fn last_word(account: AccountId, writing: &dyn Writing) -> Result<Option<Timestamp>, StoreError> {
    let mut words = Ok(Skips::default());
    writing.view(&mut |reader| words = words_of(reader));
    Ok(words?.last(account).map(|word| word.at))
}

/// Every word on a skip that the log holds.
fn words_of(reader: &dyn Reader) -> Result<Skips, StoreError> {
    let kind = KindName::of::<SkipSet>();
    let (mut words, mut after) = (Skips::default(), None);
    loop {
        let page = reader
            .of_kind(&kind, after.as_ref(), PAGE)
            .map_err(StoreError::new)?;
        for stored in page.entries.iter().filter_map(Entry::event) {
            words.apply(stored);
        }
        if !page.more {
            return Ok(words);
        }
        after = page.until;
    }
}

/// The time of the clock, or the next one after `last` where the clock is not later.
fn later(clock: Timestamp, last: Timestamp) -> Timestamp {
    let next = Duration::from_millis(1).ok();
    // No time is later than the last that a timestamp holds.
    let next = next.and_then(|one| last.checked_add(one)).unwrap_or(last);
    clock.max(next)
}

/// The command that puts the accounts of the file in the home `home` in another order.
pub fn set(
    body: OrderBody,
    home: PathBuf,
    files: impl Files + Send + 'static,
    asks: Asks<'_>,
) -> Result<Work, Problem> {
    let person = person(asks.actor)?;
    let OrderBody { order, seen } = body;
    // An order that is none of the accounts that were seen is never written, and no event holds it. The
    // file says why all the same, since `seen` is judged first: where the list has another order by now,
    // it is a conflict whatever the new order holds.
    if let Err(unfit) = fits(&order, &seen) {
        return Ok(Box::new(move |_| {
            let why = file::write(&files, &home, &order, &seen, &|| false);
            let why = unwritten(why.err().unwrap_or(Unwritten::Order(unfit)));
            Err(problem(&why, &[]))
        }));
    }
    let data = Data::AccountReordered(Reordered {
        order: order.clone(),
        before: seen.clone(),
    });
    let event = text(fields(data, person, asks)?)
        .ok_or_else(|| Problem::new(ErrorCode::Internal, NOT_MADE))?;
    Ok(Box::new(move |still| {
        let refusal = RefCell::new(None);
        let passes = || match still() {
            Ok(()) => true,
            Err(answer) => {
                refusal.replace(Some(answer));
                false
            }
        };
        let written = file::write(&files, &home, &order, &seen, &passes);
        if let Some(refused) = refusal.take() {
            return Err(refused);
        }
        written.map_err(|why| problem(&unwritten(why), &[]))?;
        let job: Job = Box::new(move |writing| recorded(&event, writing));
        Ok(job)
    }))
}

/// Whether an order can be a new one of the accounts that were seen.
fn fits(order: &[AccountId], seen: &[AccountId]) -> Result<(), NotReordered> {
    let sorted = |list: &[AccountId]| {
        let mut list = list.to_vec();
        list.sort_unstable();
        list
    };
    if order == seen {
        return Err(NotReordered::Same);
    }
    let accounts = sorted(order);
    if accounts != sorted(seen) || accounts.windows(2).any(|two| two[0] == two[1]) {
        return Err(NotReordered::NotEach);
    }
    Ok(())
}

/// The refusal of a new order that was not written.
fn unwritten(why: Unwritten) -> Problem {
    match why {
        Unwritten::Order(NotReordered::Changed) => Problem::new(
            ErrorCode::CommandConflict,
            "The accounts have another order than the one that you saw: read them again.",
        ),
        Unwritten::Order(NotReordered::NotEach) => {
            refused("A new order names each account of the list once, and no other.")
        }
        Unwritten::Order(NotReordered::Same) => {
            refused("The accounts stand in this order already.")
        }
        Unwritten::Order(NotReordered::Unread) => refused(
            "The accounts file does not read, so nothing was written into it: hive check says why.",
        ),
        Unwritten::None => {
            refused("The home holds no accounts file, so there is no order to change.")
        }
        Unwritten::Link => refused(
            "The accounts file is a link, and Hive writes into no file outside its home: change the line order in the file that it names.",
        ),
        Unwritten::Changed => refused(
            "Somebody changed the accounts file at the same moment, so nothing was written into it: read the accounts again.",
        ),
        Unwritten::System => refused("The system refused to read or to write the accounts file."),
        Unwritten::Refused => {
            refused("The command was not taken any more, so nothing was written.")
        }
    }
}

fn refused(message: &str) -> Problem {
    Problem::new(ErrorCode::CommandRefused, message)
}

/// The person who asks, or the refusal of any other actor.
fn person(actor: Option<&Actor>) -> Result<Actor, Problem> {
    match actor {
        Some(actor @ Actor::Person { .. }) => Ok(actor.clone()),
        _ => Err(refused(
            "The order of the accounts is the person's: the processes of a session change none of it.",
        )),
    }
}

/// What the event of a command holds, at the time of the clock.
fn fields(data: Data, person: Actor, asks: Asks<'_>) -> Result<EventFields, Problem> {
    let drawn = draw(asks.clock, asks.entropy)
        .map_err(|_| Problem::new(ErrorCode::Internal, "The system gave no random bytes."))?;
    Ok(EventFields {
        id: drawn.id(EventId::new),
        at: asks.clock.now(),
        node: asks.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(person),
        data,
    })
}

/// The event of a command, as the text that the store takes, with its id.
fn text(fields: EventFields) -> Option<(EventId, String)> {
    let event = Event::new(fields).ok()?;
    let text = serde_json::to_string(&event).ok()?;
    Some((event.id, text))
}

/// Writes the event of a command.
fn recorded(
    (id, text): &(EventId, String),
    writing: &mut dyn Writing,
) -> Result<Decided, StoreError> {
    let appended = writing.writer().append(vec![text.clone()])?;
    match appended.first() {
        Some(Appended::New(at)) => Ok(Decided::Recorded {
            event: *id,
            at: *at,
        }),
        other => Err(StoreError::new(format!(
            "the event of a command on the accounts was not new: {other:?}"
        ))),
    }
}
