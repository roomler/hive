//! The accounts that the person skips, as the log holds their word ([`Skips`], a projection of
//! `account.skip_set`).
//!
//! The last word about an account holds, by the time of its event and then by its id, as in every projection:
//! what it says depends on the events and not on the order in which they came. A command writes each word later
//! than the one before it on the same account, whatever the clock says (`super::command`), so the last one that
//! the person gave is the last one here.
//!
//! Whether a skip has ended is asked of the clock where the order is asked (`hive_router::accounts`), so an
//! ended one stays here and holds nothing.

use std::collections::BTreeMap;

use hive_core::event::account::SkipSet;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::AccountId;
use hive_core::time::Timestamp;
use hive_router::accounts::Skip;
use hive_store::contract::{Projection, Reads, Stored};

/// The kinds that [`Skips`] reads.
pub const KINDS: &[&str] = &["account.skip_set"];

/// Each word of the person about a skip, by its event, with its time.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Skips(BTreeMap<EventId, (Timestamp, SkipSet)>);

/// A word of the person about a skip of one account.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Word {
    /// When they gave it.
    pub at: Timestamp,
    /// When its event was made by the clock. A word that is given after a clock was set back has a later time than
    /// that, since each word is later than the one before it.
    pub made: Timestamp,
    /// The event that holds it.
    pub event: EventId,
    /// The skip, or `None` where the word took one back.
    pub skip: Option<Skip>,
}

impl Word {
    /// Whether it leaves the account out at a time.
    pub fn skips(&self, at: Timestamp) -> bool {
        (self.skip).is_some_and(|skip| skip.until.is_none_or(|until| until > at))
    }
}

impl Skips {
    /// The skip of an account, where the last word about it is one.
    pub fn of(&self, account: AccountId) -> Option<Skip> {
        self.last(account)?.skip
    }

    /// The last word about an account.
    pub fn last(&self, account: AccountId) -> Option<Word> {
        self.words(account).max_by_key(|word| (word.at, word.event))
    }

    /// The word about an account that held when something was written at `at` by the clock, which says `now`.
    ///
    /// That is the last one that was made by then. After a clock that was set back a word may be made later by the
    /// clock than what was written after it. So a word counts as well where the clock said an earlier time once
    /// it was made, as a word after it or `now` shows, and `at` is no later than that.
    pub fn when(&self, account: AccountId, at: Timestamp, now: Timestamp) -> Option<Word> {
        let mut words: Vec<Word> = self.words(account).collect();
        words.sort_unstable_by_key(|word| (word.at, word.event));
        let mut since = now;
        for word in words.into_iter().rev() {
            if word.made <= at || (at <= since && since < word.made) {
                return Some(word);
            }
            since = since.min(word.made);
        }
        None
    }

    fn words(&self, account: AccountId) -> impl Iterator<Item = Word> + '_ {
        let of_it = (self.0.iter()).filter(move |(_, (_, set))| set.account == account);
        of_it.map(|(event, (at, set))| Word {
            at: *at,
            made: event.made_at().unwrap_or(*at),
            event: *event,
            skip: set.skipped.then_some(Skip { until: set.until }),
        })
    }
}

impl Projection for Skips {
    fn name(&self) -> &'static str {
        "skips"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        if let ReadEvent::Read(event) = &stored.event
            && let Data::AccountSkipSet(set) = &event.data
        {
            self.0.insert(event.id, (event.at, *set));
        }
    }

    /// The text that comes again stands for its id, whatever its kind.
    fn replace(&mut self, stored: &Stored) -> bool {
        let again = stored.event.id();
        self.0.retain(|id, _| id.as_bytes() != again.as_bytes());
        self.apply(stored);
        true
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}
