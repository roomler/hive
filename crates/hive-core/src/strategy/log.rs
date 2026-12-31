//! Generators of the log family: the mark of a damaged row or index and the yes to lost events.

use proptest::option::of;
use proptest::prelude::*;
use proptest::sample::subsequence;

use super::cost::count;
use super::event::{Generator, kind};
use super::id;
use crate::cost::MAX_EXACT;
use crate::event::EventId;
use crate::event::log::{LogIndex, LossAccepted, LossMark, LostRow, UnlikeIndex};

/// Any mark of a damaged row or index.
pub fn loss_mark() -> impl Strategy<Value = LossMark> {
    proptest::collection::vec(any::<u8>(), 0..32).prop_map(|bytes| LossMark::of(&bytes))
}

/// The generator of the data of the log family: some rows in the order of the log, some indexes in theirs, and one of
/// the two at least.
pub(super) fn log_kinds() -> Vec<Generator> {
    let left = || (of(id(EventId::new)), loss_mark());
    let rows = |least| proptest::collection::btree_map(1..=MAX_EXACT, left(), least..4);
    let indexes = |least| {
        let marks = proptest::array::uniform4(loss_mark());
        (subsequence(LogIndex::ALL.to_vec(), least..=4), marks)
    };
    let both = prop_oneof![(rows(1), indexes(0)), (rows(0), indexes(1))];
    let accepted = both.prop_map(|(rows, (indexes, marks))| {
        let indexes: Vec<_> = (indexes.into_iter().zip(marks))
            .map(|(index, shown)| UnlikeIndex { index, shown })
            .collect();
        LossAccepted {
            rows: (rows.into_iter())
                .map(|(change, (id, shown))| LostRow {
                    change: count(change),
                    id,
                    shown,
                })
                .collect(),
            indexes: (!indexes.is_empty()).then_some(indexes),
        }
    });
    vec![kind(accepted)]
}
