//! The facts that the log may state more than once, of which one stands.
//!
//! The log may hold two events of one fact under two ids, such as two starts of one session, and
//! one of them stands (the module doc of the tree, "The order of arrival"). A text of one of those
//! events may come again and state another time or say something else, and then the fact that
//! stands may be another one. So the tree keeps, beside the fact that stands, the few that come
//! next: with them it takes such an event again without a read of the log. Most facts are stated
//! once, and those cost nothing more.

use core::cmp::Reverse;
use std::collections::BTreeMap;

use hive_core::spine::{AgentEnd, AgentFields, SessionEnd};
use uuid::Uuid;

use super::{Map, Said, SessionStart};

/// A fact of which one stands among those that the log states of one thing.
pub(super) trait Fact {
    /// Its place among them. The least stands.
    type Rank: Ord + Copy + core::fmt::Debug;

    /// The place of the fact, by the event that states it.
    fn rank(&self, said: Said) -> Self::Rank;
}

/// The earlier start of an agent stands.
impl Fact for AgentFields {
    type Rank = Said;

    fn rank(&self, said: Said) -> Said {
        said
    }
}

/// A start of a session stands over a meeting of it, and then the earlier of two.
impl Fact for SessionStart {
    type Rank = (bool, Said);

    fn rank(&self, said: Said) -> (bool, Said) {
        (self.met, said)
    }
}

/// The later end of an agent stands.
impl Fact for AgentEnd {
    type Rank = Reverse<Said>;

    fn rank(&self, said: Said) -> Reverse<Said> {
        Reverse(said)
    }
}

/// The later end of a session stands.
impl Fact for SessionEnd {
    type Rank = Reverse<Said>;

    fn rank(&self, said: Said) -> Reverse<Said> {
        Reverse(said)
    }
}

/// How many facts are kept of one thing beside the one that stands.
const MOST: usize = 3;

/// The facts beside the one that stands.
#[derive(Clone, Debug)]
struct Beside<T: Fact> {
    /// The next ones, in their order.
    held: Vec<(Said, T)>,
    /// The place of the first of those that it let go of, if it let go of any. Every fact that is
    /// not held has this place or a later one.
    gone: Option<T::Rank>,
}

/// The facts of one sort, by the thing that each is of: the one that stands, which it reads as a
/// map does, and a few of the others.
///
/// Two are equal where the same facts stand: which others are held hangs on the order in which
/// they came, and no answer reads them.
#[derive(Clone, Debug)]
pub(super) struct Facts<K, T: Fact> {
    stands: Map<K, (Said, T)>,
    beside: BTreeMap<K, Beside<T>>,
}

impl<K, T: Fact> Default for Facts<K, T> {
    fn default() -> Self {
        Self {
            stands: Map::default(),
            beside: BTreeMap::new(),
        }
    }
}

impl<K: PartialEq, T: Fact + PartialEq> PartialEq for Facts<K, T> {
    fn eq(&self, other: &Self) -> bool {
        self.stands == other.stands
    }
}

impl<K: Eq, T: Fact + Eq> Eq for Facts<K, T> {}

impl<K, T: Fact> core::ops::Deref for Facts<K, T> {
    type Target = Map<K, (Said, T)>;

    fn deref(&self) -> &Self::Target {
        &self.stands
    }
}

impl<K: Ord + Copy, T: Fact> Facts<K, T> {
    /// Takes a fact of an event that is new to it, and says whether it stands now.
    pub(super) fn take(&mut self, key: K, said: Said, fact: T) -> bool {
        let rank = fact.rank(said);
        let Some(stands) = self.stands.get_mut(&key) else {
            self.stands.insert(key, (said, fact));
            return true;
        };
        let first = rank < stands.1.rank(stands.0);
        let other = if first {
            core::mem::replace(stands, (said, fact))
        } else {
            (said, fact)
        };
        self.keep(key, other);
        first
    }

    /// Keeps a fact that does not stand, where it is among the first few.
    fn keep(&mut self, key: K, (said, fact): (Said, T)) {
        let rank = fact.rank(said);
        let beside = self.beside.entry(key).or_insert(Beside {
            held: Vec::new(),
            gone: None,
        });
        if beside.gone.is_some_and(|gone| gone < rank) {
            return;
        }
        let at = (beside.held).partition_point(|(said, fact)| fact.rank(*said) < rank);
        beside.held.insert(at, (said, fact));
        if beside.held.len() > MOST {
            beside.gone = (beside.held.pop()).map(|(said, fact)| fact.rank(said));
        }
    }

    /// Takes back the fact that the event of an id stated of a thing, before `next` is taken in its
    /// place, and says whether the fact that stands after both is known. It is not where the one
    /// taken back stood, no other is held, and some were let go of that may come before `next`:
    /// then nothing is taken back.
    pub(super) fn take_back(&mut self, key: K, id: Uuid, next: Option<(Said, &T)>) -> bool {
        let stood = (self.stands.get(&key)).is_some_and(|((_, held), _)| *held == id);
        let Some(beside) = self.beside.get_mut(&key) else {
            if stood {
                self.stands.remove(&key);
            }
            return true;
        };
        let before_next = |gone| next.is_none_or(|(said, next)| gone < next.rank(said));
        if stood && beside.held.is_empty() && beside.gone.is_some_and(before_next) {
            return false;
        }
        beside.held.retain(|((_, held), _)| *held != id);
        if stood {
            self.stands.remove(&key);
            if !beside.held.is_empty() {
                self.stands.insert(key, beside.held.remove(0));
            }
        }
        if beside.held.is_empty() && beside.gone.is_none() {
            self.beside.remove(&key);
        }
        true
    }

    /// Forgets every fact of a thing, and gives the one that stood.
    pub(super) fn remove(&mut self, key: &K) -> Option<(Said, T)> {
        self.beside.remove(key);
        self.stands.remove(key)
    }

    /// How many facts it holds.
    pub(super) fn held(&self) -> usize {
        let beside: usize = self.beside.values().map(|beside| beside.held.len()).sum();
        self.stands.len() + beside
    }
}

#[cfg(test)]
mod tests {
    use hive_core::time::Timestamp;
    use proptest::prelude::*;

    use super::*;

    /// A fact of the tests: the least number stands.
    impl Fact for u8 {
        type Rank = (u8, Said);

        fn rank(&self, said: Said) -> (u8, Said) {
            (*self, said)
        }
    }

    proptest! {
        /// Over drawn events of one thing, of a few ids so that most come again, the fact that
        /// stands is the first of all that the log states, whatever came in place of what, for as
        /// long as it is known. It is known for as long as no more than those kept were taken back,
        /// and where it is not, nothing was taken back.
        #[test]
        fn the_fact_that_stands_is_the_first_of_all(
            steps in proptest::collection::vec((0..10_u8, proptest::option::weighted(0.9, 0..30_u8)), 0..60),
        ) {
            let said = |id: u8| (Timestamp::MIN, Uuid::from_bytes([id; 16]));
            let (mut facts, mut whole) = (Facts::<(), u8>::default(), BTreeMap::new());
            let mut back = 0;
            for (id, next) in steps {
                let before = facts.get(&()).copied();
                let came_again = whole.remove(&id).is_some();
                back += usize::from(came_again);
                let known = facts.take_back((), said(id).1, next.as_ref().map(|next| (said(id), next)));
                if !known {
                    prop_assert!(back > MOST, "{back} were taken back");
                    prop_assert_eq!(facts.get(&()).copied(), before);
                    facts.remove(&());
                    for (id, fact) in &whole {
                        facts.take((), said(*id), *fact);
                    }
                    back = 0;
                }
                if let Some(next) = next {
                    let stands = facts.take((), said(id), next);
                    whole.insert(id, next);
                    prop_assert_eq!(stands, facts.get(&()).is_some_and(|(held, _)| *held == said(id)));
                }
                let first = whole.iter().map(|(id, fact)| fact.rank(said(*id))).min();
                prop_assert_eq!(facts.get(&()).map(|(said, fact)| fact.rank(*said)), first);
                prop_assert!(facts.held() <= MOST + 1);
            }
        }
    }
}
