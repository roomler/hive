//! The question to the person about each text and each file that `sanitizer.toml` allows, and what the daemon does with
//! the answer (`crate::sanitizer::consent`).
//!
//! An entry that waits for the yes of the person has one item, of the kind `question`, at the installation: no session
//! asks it. Its id is made of the entry, so whatever writes the item again, it is one. It recommends nothing, so no
//! standing rule takes it, and an answer that a rule gave all the same is none ([`consent::is_yes`]).
//!
//! At most [`ASKED_MOST`] such questions wait at a time, those about entries that the file has no more among them. So
//! whoever fills the file, and fills it again, does not bury what else waits for the person. The next entry is asked
//! about once one of them is answered. Nor are more than [`ASKED_A_DAY`] raised within 24 hours, since each answer makes
//! room for the next one and whoever writes the file could ask without end. An entry whose question the sanitizer
//! would mask takes no place, since nobody is asked about it ([`is_shown`]).
//!
//! A yes to an item that asked in other words, as one of another version of Hive, opens nothing. So the entry is asked
//! about again, by the next one of its items ([`Asking::found`]), which counts among both numbers, and tells the person
//! where they said yes to the same entry before ([`told`]). A no stands.
//!
//! The log is what holds. Whoever looks reads the answer out of the inbox: once an answer is kept, at each tick and
//! after each start of the daemon ([`given`]). So a yes counts as soon as the log holds it. The event
//! `secret.allowed` records it at the next tick, or `secret.file_allowed` that to a file, once, under an id that is made
//! of the entry too. That event alone opens nothing: a yes is held against the words that the person read, and not against
//! the id alone. An event without an item, and one whose item asked in other words, has the person asked.
//!
//! The items need the setting steer, as every item does. While it is off nobody is asked, and an entry that nobody said
//! yes to waits. A yes of before counts on.

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;

use hive_core::event::{Data, Event, ReadEvent};
use hive_core::needs::{NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::time::Timestamp;
use hive_orch::inbox::item::{Entry, Given};
use hive_orch::inbox::record::Inbox;
use hive_store::contract::{Blobs, Projection, Reads, Stored};

use super::{Around, Unwritten, Words, event};
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::consent::{self, Asking, End, Found, Yes};

/// The most questions about entries that wait for the person at a time.
pub const ASKED_MOST: usize = 4;

/// The most questions about entries that are raised within [`DAY`].
pub const ASKED_A_DAY: usize = 12;

/// The time over which they are counted, in milliseconds: 24 hours.
const DAY: i64 = 24 * 60 * 60 * 1_000;

/// An entry to which the person said yes, with their answer.
pub type Allowance = (Asking, Given);

/// The kinds that [`Allowances`] reads.
const KINDS: &[&str] = &[
    "secret.allowed",
    "secret.file_allowed",
    "secret.allowance_ended",
];

/// The yeses that the log holds, each by the bytes of the id of its event: those that the person gave, and the ends of
/// those that are spent, also where this build cannot read all of an end ([`consent::end_of`]). The daemon gives them to
/// the sanitizer at its start.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Allowances {
    given: BTreeMap<[u8; 16], Yes>,
    ended: BTreeMap<[u8; 16], End>,
}

impl Allowances {
    /// Those that the person gave.
    pub fn given(&self) -> impl Iterator<Item = Yes> {
        self.given.values().copied()
    }

    /// Whether `yes` is among them.
    pub fn has(&self, yes: Yes) -> bool {
        self.given.contains_key(yes.0.as_bytes())
    }

    /// The ends of those that are spent.
    pub fn spent(&self) -> impl Iterator<Item = End> {
        self.ended.values().copied()
    }

    fn take(&mut self, stored: &Stored) {
        let id = *stored.event.id().as_bytes();
        if let Some(end) = consent::end_of(&stored.event) {
            self.ended.insert(id, end);
        }
        if let ReadEvent::Read(event) = &stored.event
            && let Data::SecretAllowed(_) | Data::SecretFileAllowed(_) = &event.data
        {
            self.given.insert(id, Yes(event.id));
        }
    }
}

impl Projection for Allowances {
    fn name(&self) -> &'static str {
        "allowances"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        self.take(event);
    }

    /// The text that comes again stands for its id, whatever its kind.
    fn replace(&mut self, event: &Stored) -> bool {
        let id = event.event.id();
        self.given.remove(id.as_bytes());
        self.ended.remove(id.as_bytes());
        self.take(event);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// What `inbox` says of the entries of `waits`: those that no item asks about yet, each with the item that is to, and
/// those to which the person said yes. An entry that stands twice in the file is one.
fn sorted(waits: Vec<Asking>, inbox: &Inbox) -> (Vec<Asking>, Vec<Allowance>) {
    let (mut unasked, mut given) = (Vec::new(), Vec::new());
    let mut seen = BTreeSet::new();
    for mut asking in waits {
        if !seen.insert(asking.to()) {
            continue;
        }
        let Ok(found) = asking.found(|asking, item| {
            Ok::<_, Infallible>(inbox.entry(item).map(|asked| {
                let answer = asked.answer().cloned();
                let of = (answer.as_ref()).map(|given| (&given.answer.by, given.answer.choice));
                (asking.says(&asked.raised.question, of), answer)
            }))
        });
        match found {
            Found::Nothing => unasked.push(asking),
            Found::Yes(Some(answer)) => given.push((asking, answer)),
            Found::Yes(None) | Found::NoYes => {}
        }
    }
    (unasked, given)
}

/// `asking`, which its item is to ask, where the person is told whether they said yes to the same entry before. So they did
/// where an item before that one opened with the code of the entry, by `inbox` and the words in `blobs`, and has a yes of
/// theirs. Where the words cannot be read any more, they are asked as about any other entry.
pub fn told(asking: Asking, inbox: &Inbox, blobs: &dyn Blobs) -> Asking {
    let before = asking.yes.items().take_while(|item| *item != asking.item);
    let is_known = before.filter_map(|item| inbox.entry(item)).any(|asked| {
        let is_yes = (asked.answer())
            .is_some_and(|given| consent::is_yes(&given.answer.by, given.answer.choice));
        is_yes
            && blobs
                .get(&asked.raised.question)
                .is_ok_and(|words| asking.opens(&words))
    });
    Asking { is_known, ..asking }
}

/// Those of `waits` to which the person said yes, by `inbox`.
pub fn given(waits: Vec<Asking>, inbox: &Inbox) -> Vec<Allowance> {
    sorted(waits, inbox).1
}

/// Why an entry waits before anybody is asked about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Full {
    /// [`ASKED_MOST`] questions wait for an answer.
    Most,
    /// The person was asked about [`ASKED_A_DAY`] within a day.
    Day,
}

/// Which entries the person is asked about now.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Look {
    /// Those that no item asks about yet, as many as may be asked about now.
    pub unasked: Vec<Asking>,
    /// The lines of those about which nobody can be asked, since the person would not read every word. They take no place
    /// of another one.
    pub hidden: Vec<u32>,
    /// Why another one waits longer, where one does.
    pub full: Option<Full>,
}

impl Look {
    /// Which of `waits` the person is asked about at `now`, by `inbox`, where `shows` says whether they would read every
    /// word ([`is_shown`]).
    pub fn of(
        waits: Vec<Asking>,
        inbox: &Inbox,
        now: Timestamp,
        shows: impl Fn(&Asking) -> bool,
    ) -> Self {
        let (mut unasked, _) = sorted(waits, inbox);
        let hidden = (unasked.extract_if(.., |one| !shows(one)))
            .map(|one| one.line())
            .collect();
        if unasked.is_empty() {
            return Self {
                hidden,
                ..Self::default()
            };
        }
        let waiting = inbox.waiting();
        let waiting = waiting.iter().filter(|entry| is_about_one(entry)).count();
        // One that bears a later time, as after a clock that was set back, counts too.
        let since = now.unix_millis().saturating_sub(DAY);
        let of_the_day = (inbox.entries().iter())
            .filter(|entry| is_about_one(entry) && entry.raised_at.unix_millis() > since)
            .count();
        let most = ASKED_MOST.saturating_sub(waiting);
        let day = ASKED_A_DAY.saturating_sub(of_the_day);
        let room = most.min(day);
        let why = if day <= most { Full::Day } else { Full::Most };
        let full = (unasked.len() > room).then_some(why);
        unasked.truncate(room);
        Self {
            unasked,
            hidden,
            full,
        }
    }
}

/// Whether `item` asks about an entry: a question at the installation, which no session asked. One of another part would
/// be taken for one too, which only has the entries wait and more sessions asked whose its answer is.
pub fn is_about_one(item: &Entry) -> bool {
    item.run.is_none()
        && item.session.is_none()
        && matches!(item.raised.kind, NeedsYouKind::Question {})
}

/// Whether the person would read every word of the item that `asking` makes as it is: what whoever wrote the entry wrote of
/// it passes `guard` whole, and the words of Hive pass it without what the file adds (`OwnWords`). Nobody is asked by words of
/// which a part is masked, so nobody is while the sanitizer is closed.
pub fn is_shown(asking: &Asking, guard: &HomeSanitizer) -> bool {
    let own = guard.own_words();
    // With each sentence that Hive can put into it ([`told`]).
    let question = consent::question(&Asking {
        is_known: true,
        ..asking.clone()
    });
    let options = asking.options();
    let words = options.iter().flat_map(|(text, then)| [*text, *then]);
    (asking.from_the_file().iter()).all(|words| Words::of(guard, words).shows(words))
        && (words.chain([question.as_str()])).all(|words| Words::of(&own, words).shows(words))
}

/// The event that raises the item that `asking` makes, for one that [`Look`] gave.
///
/// # Errors
///
/// Where the store takes no body, or the event cannot be made.
pub fn asks(
    asking: &Asking,
    guard: &HomeSanitizer,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Event, Unwritten> {
    let own = guard.own_words();
    let question = Words::of(&own, &consent::question(asking));
    let question = question.body(blobs, around.entropy)?;
    let mut options = Vec::new();
    for (text, then) in asking.options() {
        let mut body = |text| Words::of(&own, text).body(blobs, around.entropy);
        options.push(NeedsYouOption {
            text: body(text)?,
            then: body(then)?,
        });
    }
    let item = RaisedItem::new(RaisedItemFields {
        id: asking.item,
        kind: NeedsYouKind::Question {},
        question,
        options,
        recommended: None,
        deadline: None,
    })
    .map_err(Unwritten::Item)?;
    let nowhere = (None, None, None, None);
    let raised = Data::NeedsYouRaised(item);
    event(around, around.clock.now(), nowhere, None, raised)
}

/// The event that records the yes `given` to the entry of `asking`.
///
/// # Errors
///
/// Where the event cannot be made.
pub fn records(asking: &Asking, given: &Given, around: &Around<'_>) -> Result<Event, Unwritten> {
    let by = (given.answer.by.clone().into(), given.answer.at);
    asking.given(by, around.node).map_err(Unwritten::Event)
}

/// The event that says that `yes` is spent.
///
/// # Errors
///
/// Where the event cannot be made.
pub fn ends(yes: Yes, around: &Around<'_>) -> Result<Event, Unwritten> {
    consent::ended(yes, around.clock.now(), around.node).map_err(Unwritten::Event)
}
