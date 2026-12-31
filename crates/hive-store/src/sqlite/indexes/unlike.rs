//! An index that does not agree with the log, as the person is shown it and as their word names it.
//!
//! No start makes such an index anew by itself, since an event may be missing that nothing else names ([`Disagrees`]). The
//! person looks at it as at a lost row, and `log.loss_accepted` names it by a mark.
//!
//! **The mark** ([`mark`]) says which index of which store it is and how it differs from the log. It is the same after every
//! start and with every event that comes, and another one once the index differs in another way. The log keeps it for ever, so
//! the way in which it is made stays as it is. It is the SHA-256 of these bytes, one after the other:
//!
//! 1. [`MADE`], and the 16 bytes of the id of the store;
//! 2. the name of the index, as the log says it, and a 0;
//! 3. one byte for how it differs: 1 where it holds what the log does not, 2 where it was found after a stop that was not
//!    clean, and 3 where SQLite refuses a page of it;
//! 4. for the first two, how many entries it has more than the log and by which sum these differ, each in 8 bytes, the
//!    greatest first. Of the third nothing counts them, since how many entries stand before that page changes with each append.

use hive_core::event::log::{LogIndex, LossMark, UnlikeIndex};

use super::{Disagrees, Index};
use crate::contract::StoreId;
use crate::sqlite::damaged::DamagedRows;

/// The first bytes of what the mark of an index is made of. They change with the way in which it is made.
const MADE: &[u8] = b"hive-lost-index/\x01";

impl Index {
    /// The name by which the log and the API say it.
    pub fn named(self) -> LogIndex {
        match self {
            Self::Kinds => LogIndex::Kinds,
            Self::Ids => LogIndex::Ids,
            Self::Runs => LogIndex::Runs,
            Self::Sessions => LogIndex::Sessions,
        }
    }
}

/// The mark of an index of `store` that differs so from the log.
fn mark(store: StoreId, differs: Disagrees) -> LossMark {
    let mut bytes = MADE.to_vec();
    bytes.extend_from_slice(store.as_uuid().as_bytes());
    bytes.extend_from_slice(differs.index().named().as_str().as_bytes());
    bytes.push(0);
    let (how, numbers) = match differs {
        Disagrees::More { entries, sum, .. } => (1, Some((entries, sum))),
        Disagrees::Stopped { entries, sum, .. } => (2, Some((entries, sum))),
        Disagrees::Unread { .. } => (3, None),
    };
    bytes.push(how);
    if let Some((entries, sum)) = numbers {
        bytes.extend_from_slice(&entries.to_be_bytes());
        bytes.extend_from_slice(&sum.to_be_bytes());
    }
    LossMark::of(&bytes)
}

impl DamagedRows {
    /// The indexes that no start makes anew by itself, each as the word of the person names it, in the order in which such a
    /// word names them.
    pub fn unlike(&self) -> Vec<(Disagrees, UnlikeIndex)> {
        let Some(store) = self.store() else {
            return Vec::new();
        };
        let named = |differs: Disagrees| {
            let named = UnlikeIndex {
                index: differs.index().named(),
                shown: mark(store, differs),
            };
            (differs, named)
        };
        let mut unlike: Vec<_> = self.disagree().into_iter().map(named).collect();
        unlike.sort_by_key(|(_, named)| named.index);
        unlike
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use uuid::Uuid;

    use super::*;

    /// Each thing that a mark says makes another one: the store, the index, how it differs and by how much.
    #[test]
    fn an_index_that_differs_in_another_way_has_another_mark() {
        let store = |number: u128| StoreId::from_uuid(Uuid::from_u128(number));
        let more = |index, entries, sum| Disagrees::More {
            index,
            entries,
            sum,
        };
        let index = Index::Kinds;
        let all = [
            (1, more(index, 1, 7)),
            (2, more(index, 1, 7)),
            (1, more(Index::Runs, 1, 7)),
            (1, more(index, 2, 7)),
            (1, more(index, 1, 8)),
            (1, more(index, -1, 7)),
            (
                1,
                Disagrees::Stopped {
                    index,
                    entries: 1,
                    sum: 7,
                },
            ),
            (1, Disagrees::Unread { index }),
            (1, Disagrees::Unread { index: Index::Ids }),
        ];
        let marks: BTreeSet<_> = (all.iter())
            .map(|(number, differs)| mark(store(*number), *differs))
            .collect();
        assert_eq!(marks.len(), all.len());
        // The log keeps it, so no later build may make another one of the same.
        assert_eq!(
            mark(store(1), more(index, 1, 7)).as_str(),
            "sha256:a4a054177aff9746beb7f4570905c619e62ca3c1739ac8be832a2536fc51fbb8"
        );
    }
}
