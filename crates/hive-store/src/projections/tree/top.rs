//! The first of a set of values, each said by an event, from which an event can be taken back.
//!
//! The tree and the activity keep the latest or the earliest of what many events say: when a
//! session last went on, when a node last reported, where a session first started. The value alone
//! says no more which event gave it, nor what came after it, so an event that comes again with
//! another text could not take its earlier one away. [`Top`] keeps the first few values with the
//! ids of their events, and the first of those that it let go of. So what it holds is exactly the
//! head of the whole set, whatever was taken in or back, and it says where it no longer knows the
//! first ([`Top::known`]): then the events are read again.

use uuid::Uuid;

/// The greatest few of the values that events said, each with the id of its event. A set of which
/// the least is read is one of values that are ordered the other way (`core::cmp::Reverse`).
///
/// It keeps the greatest `MOST`. An event that comes again takes one of them away and most often
/// gives another in its place, so a few are enough to know the first for as long as a session
/// lasts, where the events of its group are read again otherwise.
///
/// Two are equal where their first value is: those after it are how the first is found, and not
/// what it is.
#[derive(Clone, Debug)]
pub(super) struct Top<V, const MOST: usize = 4> {
    /// The greatest values, the greatest first. Every value of the set that is not here is `below`
    /// or less.
    held: Vec<(V, Uuid)>,
    /// The greatest value that it let go of, if it let go of any.
    below: Option<(V, Uuid)>,
}

impl<V, const MOST: usize> Default for Top<V, MOST> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            below: None,
        }
    }
}

impl<V: Ord, const MOST: usize> PartialEq for Top<V, MOST> {
    fn eq(&self, other: &Self) -> bool {
        self.held.first().map(|(value, _)| value) == other.held.first().map(|(value, _)| value)
    }
}

impl<V: Ord, const MOST: usize> Eq for Top<V, MOST> {}

impl<V: Ord + Copy, const MOST: usize> Top<V, MOST> {
    /// Takes the value of an event, in place of the earlier one of its id where it is held.
    pub(super) fn take(&mut self, value: V, id: Uuid) {
        self.take_back(id);
        let point = (value, id);
        if self.below.is_some_and(|below| point < below) {
            return;
        }
        let at = self.held.partition_point(|held| *held > point);
        self.held.insert(at, point);
        if self.held.len() > MOST {
            self.below = self.held.pop();
        }
    }

    /// Takes back the value of an event, where it is held. One that it let go of is still counted
    /// among those that are `below` or less, which stays right without it.
    pub(super) fn take_back(&mut self, id: Uuid) {
        self.held.retain(|(_, held)| *held != id);
    }

    /// The greatest value, or `None` where the set is empty or its greatest is not known.
    pub(super) fn first(&self) -> Option<V> {
        self.held.first().map(|(value, _)| *value)
    }

    /// Whether it holds the value of an event. It may have let go of it.
    pub(super) fn holds(&self, id: Uuid) -> bool {
        self.held.iter().any(|(_, held)| *held == id)
    }

    /// The values held with the ids of their events, the greatest first.
    pub(super) fn held(&self) -> impl Iterator<Item = (V, Uuid)> {
        self.held.iter().copied()
    }

    /// Whether the greatest value is known: it is not where every value held was taken back, and
    /// others were let go of before.
    pub(super) fn known(&self) -> bool {
        !self.held.is_empty() || self.below.is_none()
    }

    /// Whether the set is empty, for sure.
    pub(super) fn is_empty(&self) -> bool {
        self.held.is_empty() && self.below.is_none()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use super::*;

    /// How many values the sets of the tests keep.
    const MOST: usize = 4;

    proptest! {
        /// Over drawn takings in and back, of a few ids so that most come again, the first is that
        /// of the whole set wherever it is known, it is known for as long as no more than those
        /// held were taken back, and an empty set is empty.
        #[test]
        fn the_first_is_that_of_the_whole_set(
            steps in proptest::collection::vec((0..12_u8, proptest::option::weighted(0.7, 0..30_u8)), 0..60),
        ) {
            let (mut top, mut whole) = (Top::<u8, MOST>::default(), BTreeMap::new());
            for (id, value) in steps {
                let id = Uuid::from_bytes([id; 16]);
                if let Some(value) = value {
                    top.take(value, id);
                    whole.insert(id, value);
                } else {
                    top.take_back(id);
                    whole.remove(&id);
                }
                let first = whole.iter().map(|(id, value)| (*value, *id)).max();
                if top.known() {
                    prop_assert_eq!(top.first(), first.map(|(value, _)| value));
                }
                if whole.len() <= MOST && top.below.is_none() {
                    prop_assert!(top.known());
                }
                prop_assert!(!top.is_empty() || whole.is_empty());
            }
        }
    }

    /// The first is known while one of the values held is left, and no longer once each was taken
    /// back after others were let go of. A value that is greater than all of those makes it known
    /// again, and a lesser one does not.
    #[test]
    fn the_first_is_not_known_once_the_values_held_are_gone() {
        let id = |n: usize| Uuid::from_u128(n as u128);
        let mut top = Top::<usize, MOST>::default();
        for n in 1..=MOST + 1 {
            top.take(n, id(n));
        }
        for n in 2..=MOST + 1 {
            assert_known(&top, true);
            top.take_back(id(n));
        }
        assert_known(&top, false);
        assert_eq!(top.first(), None);
        top.take(0, id(90));
        assert_known(&top, false);
        top.take(9, id(91));
        assert_known(&top, true);
        assert_eq!(top.first(), Some(9));
    }

    /// Whether the first is known, as a message says it.
    fn assert_known(top: &Top<usize, MOST>, known: bool) {
        assert_eq!(top.known(), known, "{top:?}");
    }
}
