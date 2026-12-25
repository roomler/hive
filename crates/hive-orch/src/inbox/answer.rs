//! The checks of a command of the person on an item, before the daemon writes it: an answer
//! (`inbox.answer`) and a deferral (`inbox.defer`) of the API (`hive_api::contract::inbox`).
//!
//! The daemon checks a command against the writer's own copy of the inbox, in the job that writes
//! it, so that two commands on one item are judged in the order in which they were written. What
//! the checks here do not judge is the daemon's: the actor, which is the person of the credential,
//! and which a session's processes never are; and the words of an answer, which go to the store
//! only through the sanitizer.
//!
//! In the order in which they are judged:
//!
//! 1. An item that the inbox does not hold is not found.
//! 2. An item that no longer waits is refused: it was answered, it expired or it was withdrawn.
//!    So is one that falls due by now ([`super::due::due`]) and whose expiry or withdrawal the
//!    daemon has not written yet, such as a permission that the harness decided already: an answer
//!    to it would reach nobody, and would be recorded as the person's. An item that a standing
//!    rule took still waits, and the person's answer overturns or closes it. An answered permission
//!    is not refused while its request waits and its session may not have the answer in force
//!    ([`waits_on`]), which the daemon says: the list gives it, so the person may change that answer
//!    ([`change`]) and put the item aside ([`defer_with`]).
//! 3. An answer to a permission of a session that Hive did not launch is refused
//!    ([`super::way::Way::Attach`]): the call waits in the terminal of that session, and nothing
//!    carries an answer there. One that was recorded would close the item while the call waits on, and
//!    the log would hold a yes of the person that let nothing run. A deferral of it is taken. An item
//!    of another kind is not refused for this: what asked it may be a tool of Hive's own, which waits
//!    for the answer in any session. An answer to a permission of a launched session whose request names no
//!    call is refused as well ([`super::way::carries`]): it goes to a call by its id, so this one would reach
//!    nobody, and the item would go from the list while the session waits.
//! 4. An answer whose `seen` is not the event of the answer in force conflicts: someone answered
//!    since the client read the item, a rule among them. So does one to an answered permission that the
//!    person may change, where it names an answer of before or none. A deferral names nothing that it saw.
//! 5. An answer that names no option and no words, or an option that the item does not offer, is
//!    refused. So is a permission answered in words, alone or beside an option: the harness takes a
//!    yes or a no, so words alone grant nothing, and those beside an option would reach nobody. A question
//!    of a session, which its harness raises as a permission ([`is_question`]), is answered with its first
//!    option and words beside it: that option without words answers nothing, and words anywhere else would
//!    reach nobody.
//! 6. A deferral to a time that is not later than now is refused.

use hive_core::event::EventId;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;

use super::due::{Due, falls};
use super::item::{Entry, State};
use super::rank::waits_on;
use super::record::Inbox;
use super::source::is_question;
use super::way::{Way, carries, way};

/// What an answer of the person asks, as the body of `inbox.answer` gives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asked {
    /// The option chosen, by its place from 0, or `None`.
    pub choice: Option<u32>,
    /// Whether it gives words of the person. An empty text, or one of whitespace alone, gives none.
    pub words: bool,
    /// The event of the answer in force that the client read, or `None` where it read none.
    pub seen: Option<EventId>,
}

/// Why a command on an item is not written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The inbox holds no item of this id: `404 not_found`.
    Unknown,
    /// The item no longer waits, and this is where it stands: `422 command_refused`.
    Closed(State),
    /// The item falls due by now, and the daemon has not written it yet:
    /// `422 command_refused`.
    Falls(Due),
    /// Nothing carries an answer to a permission into the session that asked it, which Hive did not
    /// launch: `422 command_refused`.
    NoWay,
    /// The request of a permission names no call, so nothing carries an answer to the one that waits:
    /// `422 command_refused`.
    NoCall,
    /// The answer in force is not the one that the client read, and this is the one in force, or
    /// `None` where there is none: `409 command_conflict`.
    Conflict(Option<EventId>),
    /// The answer names no option and no words: `422 command_refused`.
    Empty,
    /// The option is not one that the item offers: `422 command_refused`.
    NoSuchOption,
    /// A permission is answered in words alone: `422 command_refused`.
    NoChoice,
    /// A permission is answered with words beside the option: `422 command_refused`.
    NoWords,
    /// A question of a session is answered with no words: `422 command_refused`.
    InWords,
    /// Words to a question of a session stand beside another option than the one that answers it, or
    /// beside none: `422 command_refused`.
    WordsElsewhere,
    /// The time to put the item aside until is not later than now: `422 command_refused`.
    Passed,
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unknown => f.write_str("The inbox holds no item of this id."),
            Self::Closed(state) => write!(f, "The item no longer waits: it {}.", closed(state)),
            Self::Falls(Due::Expire { .. }) => {
                f.write_str("The item no longer waits: its deadline passed.")
            }
            Self::Falls(Due::Withdraw { .. }) => {
                f.write_str("The item no longer waits: what it asked about went away.")
            }
            Self::NoWay => f.write_str(
                "Hive did not launch the session that asked, so its own terminal alone takes the answer. Answer it there: the item then goes by itself.",
            ),
            Self::NoCall => f.write_str(
                "The session that asked did not name the call that waits, so no answer can be given to it. Interrupt the session: its request ends then, and the item goes by itself.",
            ),
            Self::Conflict(None) => f.write_str(
                "The answer names one that was read, and none is in force: read the item again.",
            ),
            Self::Conflict(Some(event)) => write!(
                f,
                "The answer in force, {event}, is not the one that was read: read the item again."
            ),
            Self::Empty => f.write_str("An answer chooses an option, gives words, or both."),
            Self::NoSuchOption => f.write_str("The item offers no option at that place."),
            Self::NoChoice => {
                f.write_str("A permission is answered with an option: words alone grant nothing.")
            }
            Self::NoWords => f.write_str(
                "A permission is answered with an option alone: words beside it reach no session.",
            ),
            Self::InWords => f.write_str(
                "A question of a session is answered in words: write them beside the option that answers it.",
            ),
            Self::WordsElsewhere => f.write_str(
                "A question of a session takes words beside the option that answers it alone: without it they reach no session.",
            ),
            Self::Passed => f.write_str("The time to put the item aside until has passed."),
        }
    }
}

/// How a state that no longer waits reads in a refusal. An answered item names the event of the
/// answer in force, so that a client whose answer was lost, and that sends it again, can tell from
/// it that its answer stands.
fn closed(state: &State) -> String {
    match state {
        State::Answered(given) => {
            format!("was answered, and the answer in force is {}", given.event)
        }
        State::Expired { .. } => "expired".to_owned(),
        State::Withdrawn { .. } => "was withdrawn, as what it asked about went away".to_owned(),
        State::Open | State::Taken(_) => "waits".to_owned(),
    }
}

/// The item, where it still waits at `now`.
fn waiting(inbox: &Inbox, item: NeedsYouId, now: Timestamp) -> Result<Entry, Refusal> {
    let entry = inbox.entry(item).ok_or(Refusal::Unknown)?;
    let state = entry.state();
    if !state.waits() {
        return Err(Refusal::Closed(state));
    }
    match falls(inbox, &entry, now) {
        Some(due) => Err(Refusal::Falls(due)),
        None => Ok(entry),
    }
}

/// The item, where the list gives it at `now`: it waits, or its answer is under way still ([`waits_on`]).
fn listed(
    inbox: &Inbox,
    item: NeedsYouId,
    under_way: &dyn Fn(&Entry) -> bool,
    now: Timestamp,
) -> Result<Entry, Refusal> {
    match (inbox.entry(item)).filter(|entry| waits_on(inbox, entry, under_way)) {
        Some(entry) => Ok(entry),
        None => waiting(inbox, item, now),
    }
}

/// Whether the person's answer `asked` to `item` is written at `now`, as the module says.
///
/// # Errors
///
/// The first [`Refusal`] in the order of the module.
pub fn answer(
    inbox: &Inbox,
    item: NeedsYouId,
    asked: &Asked,
    now: Timestamp,
) -> Result<Entry, Refusal> {
    change(inbox, item, asked, &|_| false, now)
}

/// [`answer`], where the person may change an answer that its session may not have: `under_way` says it of
/// an item, as for the list ([`waits_on`]).
///
/// # Errors
///
/// As [`answer`].
pub fn change(
    inbox: &Inbox,
    item: NeedsYouId,
    asked: &Asked,
    under_way: &dyn Fn(&Entry) -> bool,
    now: Timestamp,
) -> Result<Entry, Refusal> {
    let entry = listed(inbox, item, under_way, now)?;
    let permission = matches!(entry.raised.kind, NeedsYouKind::Permission { .. });
    if permission && way(inbox, &entry) == Way::Attach {
        return Err(Refusal::NoWay);
    }
    if permission && !carries(inbox, &entry) {
        return Err(Refusal::NoCall);
    }
    let in_force = entry.answer().map(|given| given.event);
    if asked.seen != in_force {
        return Err(Refusal::Conflict(in_force));
    }
    let question = permission && is_question(&entry.raised.options);
    match asked.choice {
        None if !asked.words => return Err(Refusal::Empty),
        None if question => return Err(Refusal::WordsElsewhere),
        None if permission => return Err(Refusal::NoChoice),
        Some(at) if usize::try_from(at).map_or(true, |at| at >= entry.raised.options.len()) => {
            return Err(Refusal::NoSuchOption);
        }
        Some(0) if question => {
            if !asked.words {
                return Err(Refusal::InWords);
            }
        }
        Some(_) if asked.words && question => return Err(Refusal::WordsElsewhere),
        Some(_) if asked.words && permission => return Err(Refusal::NoWords),
        _ => {}
    }
    Ok(entry)
}

/// Whether the person's deferral of `item` until `until` is written at `now`, as the module says.
///
/// # Errors
///
/// The first [`Refusal`] in the order of the module.
pub fn defer(
    inbox: &Inbox,
    item: NeedsYouId,
    until: Timestamp,
    now: Timestamp,
) -> Result<Entry, Refusal> {
    defer_with(inbox, item, until, &|_| false, now)
}

/// [`defer`], where the person may put aside an answered item too whose answer is under way still, as
/// `under_way` says ([`waits_on`]). The log may never end its request, and nothing else takes it away then.
///
/// # Errors
///
/// As [`defer`].
pub fn defer_with(
    inbox: &Inbox,
    item: NeedsYouId,
    until: Timestamp,
    under_way: &dyn Fn(&Entry) -> bool,
    now: Timestamp,
) -> Result<Entry, Refusal> {
    let entry = listed(inbox, item, under_way, now)?;
    if until <= now {
        return Err(Refusal::Passed);
    }
    Ok(entry)
}
