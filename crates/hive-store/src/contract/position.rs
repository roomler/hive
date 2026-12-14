//! Where an event stands in one store.

use core::fmt;
use core::num::NonZeroU64;
use core::str::FromStr;

use hive_core::clock::Draw;
use uuid::Uuid;

/// The id of one store, made when the store is made and never changed.
///
/// A made id like the ids of the core, a UUID of version 7, made from a draw of the clock and the
/// source of randomness through `hive-core` ([`Draw::uuid`]), the one way to make an id. A store
/// that is copied keeps its id; a store that is made again from its events, or exchanged for
/// another kind of store, gets a new one, so that a position of the old store is not taken for one
/// of the new. The id stands in no event and in no record: it is the store's own.
///
/// A copy keeps its id, and that is safe because a position names a history and not only a
/// store: its check ([`Position::check`]) is made from every change up to it. A store restored
/// from an older copy, or a copy that went its own way beside the store it was copied from, holds
/// other changes after the copy, so it refuses a position that another copy gave after that point
/// ([`Stale::Diverged`]) and the reader starts again, where it would otherwise read on and miss
/// events with no word. Up to the copy, the two take each other's positions, since they hold the
/// same changes there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StoreId(Uuid);

impl StoreId {
    /// Makes the id of a new store from one draw of the clock and the source of randomness.
    pub fn new(draw: Draw) -> Self {
        Self(draw.uuid())
    }

    /// The id as its UUID, for a store that writes it down.
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// The id of a store that wrote it down, read back.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
}

impl fmt::Display for StoreId {
    /// The id as 32 lowercase hexadecimal digits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.simple())
    }
}

/// Where an event stands in one store: a point in the sequence of the changes that store made.
///
/// Every change takes the next position: an event appended with an id the store did not hold, and
/// the replacement of the event an id holds by one that [`held_first`](super::held_first) puts
/// first. A replaced event leaves its old position, so a read after a position gives every id at
/// most once, at the position of its last change, in the order of positions.
///
/// A position is local to one store and is no part of an event. It is not a count of events, since
/// a replacement takes a position and leaves a gap; not a time; and not comparable with a position
/// of another store. Two positions of one store are ordered as the changes were made.
///
/// A position also carries the check of its change ([`Position::check`]), so that it names one
/// history of the store: a copy of the store that holds another change there refuses it.
///
/// Its text is the cursor of the API: `<store>.<change>.<check>`, the id of the store as 32
/// lowercase hexadecimal digits, a dot, the number of the change in decimal without a leading
/// zero, a dot, and the check as 8 lowercase hexadecimal digits. So it is at most 62 characters,
/// each of `[A-Za-z0-9._-]`, and one position has one text in every build: the API may promise at
/// most 64 such characters and hold to it. A reader keeps the text, gives it back, and reads
/// nothing in it. A position that the store no longer knows is [`Stale`], and a client of the API
/// is then told to start over.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Position {
    store: StoreId,
    change: NonZeroU64,
    check: u32,
}

impl Position {
    /// The longest text of a position that any build gives, in characters.
    pub const MAX_TEXT: usize = 64;

    /// The position of a change of a store, with the check that the store made for that change.
    ///
    /// A store makes one, for the changes that it gives out. Anyone else makes a position only from
    /// the text that a store gave ([`FromStr`]), as a cursor that comes back, and gives it back to
    /// that store. A position that no store gave, made here or from a text of its own, is refused
    /// by the store that it names ([`Stale`]): its change is later than any of the store's, or its
    /// check is not the one that the store holds for that change, but for the chance of about one
    /// in 2^32 that a check made up is the store's. The suite makes such positions to see them
    /// refused.
    pub fn new(store: StoreId, change: NonZeroU64, check: u32) -> Self {
        Self {
            store,
            change,
            check,
        }
    }

    /// The check of the change: 32 bits that the store made for it from the check of the change
    /// before it and the text of the event of this change, the check of the first change from the
    /// id of the store.
    ///
    /// How a store makes the check is its own. What it must tell apart: where two stores of one id
    /// took different texts at one change, the checks of that change and of every change after it
    /// differ, but for a chance of about one in 2^32 at each. Two stores of one id that took the
    /// same texts in the same order give the same checks, so a copy takes the positions of the
    /// changes it shares with its original. A store keeps the check of every change that it has
    /// not compacted, also of a change whose event was replaced since, and refuses a position whose
    /// check is not the one that it gives for that change ([`Stale::Diverged`]).
    ///
    /// Inside the span of a compaction, a store may give for a change a check made from that
    /// compaction in place of the check of the change. How it makes it is its own: the store on
    /// SQLite, for one, makes it from the check of the change and the check of the summary of the
    /// latest compaction whose span holds the change. A position given before that compaction then
    /// carries another check than one given after it: the store refuses the first
    /// ([`Stale::Pruned`]), reads on after the second, and refuses a check that it gave for neither
    /// ([`Stale::Diverged`]).
    pub fn check(&self) -> u32 {
        self.check
    }

    /// The store the position belongs to.
    pub fn store(&self) -> StoreId {
        self.store
    }

    /// The number of the change, for the store that made it.
    pub fn change(&self) -> NonZeroU64 {
        self.change
    }

    /// Whether this position comes after `other` in one store, or `None` where the two belong to
    /// two stores and have no order.
    pub fn after(&self, other: &Position) -> Option<bool> {
        (self.store == other.store).then_some(self.change > other.change)
    }
}

impl fmt::Display for Position {
    /// `<store>.<change>.<check>`, as the doc of [`Position`] says.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{:08x}", self.store, self.change, self.check)
    }
}

impl FromStr for Position {
    type Err = NotPosition;

    /// Reads the text of a position, and only the one text that a position is written as: no
    /// capital digit, no leading zero in the change, no sign and no white space.
    fn from_str(text: &str) -> Result<Self, NotPosition> {
        let mut parts = text.split('.');
        let (Some(store), Some(change), Some(check), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(NotPosition);
        };
        let hex = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
        if store.len() != 32 || !store.bytes().all(hex) {
            return Err(NotPosition);
        }
        if change.is_empty()
            || change.starts_with('0')
            || !change.bytes().all(|c| c.is_ascii_digit())
        {
            return Err(NotPosition);
        }
        if check.len() != 8 || !check.bytes().all(hex) {
            return Err(NotPosition);
        }
        let store = Uuid::try_parse(store).map_err(|_| NotPosition)?;
        let change = change.parse::<NonZeroU64>().map_err(|_| NotPosition)?;
        let check = u32::from_str_radix(check, 16).map_err(|_| NotPosition)?;
        Ok(Self::new(StoreId(store), change, check))
    }
}

/// A text that is not the text of a position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotPosition;

impl fmt::Display for NotPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a position is the id of a store in 32 lowercase hexadecimal digits, a dot, the number of a change without a leading zero, a dot, and a check in 8 lowercase hexadecimal digits",
        )
    }
}

impl std::error::Error for NotPosition {}

/// Why a store does not know a position it was given. The reader starts again from the
/// beginning, with no position, a projection that kept the position is rebuilt, and a client of
/// the API is told to start over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stale {
    /// The position is one of another store: a store made again, exchanged, or another node's.
    OtherStore,
    /// The position is later than any change of this store: the store was restored from a copy
    /// older than the reader, and has taken fewer changes since than the reader read.
    Ahead,
    /// The store holds another change at the position: the check of the position is not the one
    /// that the store gives for that change ([`Position::check`]). The store was restored from a
    /// copy older than the reader and took other changes since, or it is a copy that went its own
    /// way beside the store it was copied from.
    Diverged,
    /// The store gave the position before a compaction whose span holds its change, so a read from
    /// it would miss what the compaction changed.
    ///
    /// A store refuses with `Stale::Pruned` only a position at a change inside a compacted span
    /// that it gave before the latest compaction whose span holds that change; a position that it
    /// gave after that compaction, and one at a change outside every compacted span, reads on.
    ///
    /// The store in memory never compacts, so the suite cannot show this: a store that first
    /// compacts holds it with tests of its own.
    Pruned,
}

impl fmt::Display for Stale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OtherStore => "the position belongs to another store",
            Self::Ahead => "the position is later than any change of the store",
            Self::Diverged => {
                "the store holds another change at the position, so it is a copy of the store that the position came from that went its own way"
            }
            Self::Pruned => "the changes after the position were compacted",
        })
    }
}

impl std::error::Error for Stale {}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::time::Timestamp;

    /// The text of a position is the same in every build: this one is written down, and a change
    /// to it breaks every cursor that a client of the API holds.
    #[test]
    fn the_text_of_a_position_is_the_same_in_every_build() {
        let at: Timestamp = "2026-12-07T10:00:00.000Z".parse().unwrap();
        let store = StoreId::new(Draw::given(at, [7; 10]));
        let position = Position::new(store, NonZeroU64::new(1234).unwrap(), 0x00c0_ffee);
        assert_eq!(
            position.to_string(),
            "01a24ff2290077078707070707070707.1234.00c0ffee",
            "the text of a position changed, and with it every cursor of the API: look at Display for Position and StoreId in crates/hive-store/src/contract/position.rs, and keep the text as it was"
        );
        assert_eq!(
            position.to_string().parse::<Position>(),
            Ok(position),
            "a position reads back from its text"
        );
        let last = Position::new(store, NonZeroU64::MAX, u32::MAX);
        assert_eq!(last.to_string().len(), 62);
        assert!(last.to_string().len() <= Position::MAX_TEXT);
    }

    /// A text that is not the one text of a position is refused.
    #[test]
    fn a_text_of_another_form_is_no_position() {
        let good = "019af81b6c0077078707070707070707.1234.0000a0ff";
        assert!(good.parse::<Position>().is_ok(), "{good}");
        for text in [
            "",
            ".",
            "..",
            "019af81b6c0077078707070707070707",
            "019af81b6c0077078707070707070707.1234",
            "019af81b6c0077078707070707070707..0000a0ff",
            "019af81b6c0077078707070707070707.0.0000a0ff",
            "019af81b6c0077078707070707070707.01.0000a0ff",
            "019af81b6c0077078707070707070707.+1.0000a0ff",
            "019af81b6c0077078707070707070707.1 .0000a0ff",
            "019AF81B6C0077078707070707070707.1.0000a0ff",
            "019af81b-6c00-7707-8707-070707070707.1.0000a0ff",
            "019af81b6c007707870707070707070.1.0000a0ff",
            "019af81b6c0077078707070707070707.18446744073709551616.0000a0ff",
            "019af81b6c0077078707070707070707.1.a0ff",
            "019af81b6c0077078707070707070707.1.0000A0FF",
            "019af81b6c0077078707070707070707.1.00000a0ff",
            "019af81b6c0077078707070707070707.1.+000a0ff",
            "019af81b6c0077078707070707070707.1.0000a0ff.2",
        ] {
            assert_eq!(text.parse::<Position>(), Err(NotPosition), "{text:?}");
        }
    }
}
