//! What a rebuild that folds as it goes looks at after a page: the groups that may have ended
//! before its hold, and no other.
//!
//! A group ends by an event that ends a run or a session, and it folds once the hold has passed
//! its latest event. So the pass keeps each session and each run of which it read an end, with the
//! latest time that an event of it stated since, and looks after a page at those whose time the
//! hold has passed. Each is looked at once for that time, and again only where a later event moved
//! it. A group that no such session or run leads to, as one that an event without an end joined to
//! an ended one, is found by the last page, which looks at every group: it stands in memory until
//! then, and folds as it would have.
//!
//! No time is kept past the last one that the pass may fold by, the hold before the hub's clock at
//! the call. An event dated ahead of that clock would else hold back what it touches to the last
//! page, and with it every group that comes back once the pass has read it.
//!
//! The times are those of the events since the end. An end that states a time before an event of its
//! session that the pass read earlier is looked at too early, and its group stands to the next event
//! of it or to the last page. The projections do not say the latest time of a session, and the tree
//! holds no such end: a session that went on after the time of its end has not ended there.
//!
//! The time is kept for a session apart from its run, since a session folds as a part while other
//! sessions of its run go on.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::time::Timestamp;

use crate::contract::Stored;
use crate::log::fold::{Group, Key};

/// The sessions and the runs of which the pass read an end and whose group did not fold since. It
/// grows with what stands, as the projections do.
#[derive(Debug)]
pub(super) struct Due {
    /// The latest time that is kept, the last before the one before which the last page folds.
    most: Timestamp,
    /// The latest time of each.
    ended: BTreeMap<Key, Timestamp>,
    /// Those that the pass has not looked at since that time, the earliest first.
    waits: BTreeSet<(Timestamp, Key)>,
}

impl Due {
    /// Nothing is due yet, in a pass whose last page folds what ended before `before`.
    pub(super) fn until(before: Timestamp) -> Self {
        let most = Timestamp::from_unix_millis(before.unix_millis().saturating_sub(1));
        Self {
            most: most.unwrap_or(Timestamp::MIN),
            ended: BTreeMap::new(),
            waits: BTreeSet::new(),
        }
    }

    /// How many sessions and runs it holds.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.ended.len().max(self.waits.len())
    }

    /// Takes an event that the pass gave to the projections: it is of its session where it names
    /// one, and else of its run.
    pub(super) fn takes(&mut self, event: &Stored) {
        let stated = &event.stated;
        let of = (stated.session.map(Key::Session)).or(stated.run.map(Key::Run));
        let (Some(of), Some(at)) = (of, stated.at) else {
            return;
        };
        if self.ended.contains_key(&of) || ends(event) {
            self.moves(of, at);
        }
    }

    /// Takes a group that came back, whose events the pass gave before: it is looked at once the
    /// hold has passed `at`, the latest time that the pass has read.
    pub(super) fn back(&mut self, group: &Group, at: Timestamp) {
        for of in all(group) {
            self.moves(of, at);
        }
    }

    fn moves(&mut self, of: Key, at: Timestamp) {
        let before = self.ended.get(&of).copied();
        let at = before.map_or(at, |before| before.max(at)).min(self.most);
        if let Some(before) = before {
            self.waits.remove(&(before, of.clone()));
        }
        self.waits.insert((at, of.clone()));
        self.ended.insert(of, at);
    }

    /// What to look at now: each session and run whose latest event came before `before` and that
    /// was not looked at since.
    pub(super) fn before(&mut self, before: Timestamp) -> BTreeSet<Key> {
        let mut looks = BTreeSet::new();
        while self.waits.first().is_some_and(|(at, _)| *at < before) {
            looks.extend(self.waits.pop_first().map(|(_, of)| of));
        }
        looks
    }

    /// Forgets a group that folded.
    pub(super) fn folded(&mut self, group: &Group) {
        for of in all(group) {
            if let Some(at) = self.ended.remove(&of) {
                self.waits.remove(&(at, of));
            }
        }
    }
}

/// The sessions and the runs of a group.
pub(super) fn all(group: &Group) -> impl Iterator<Item = Key> + '_ {
    let sessions = group.sessions.iter().map(|session| Key::Session(*session));
    sessions.chain(group.runs.iter().map(|run| Key::Run(*run)))
}

/// Whether an event ends a run or a session, by the name of its kind. The end of a turn ends
/// neither.
fn ends(event: &Stored) -> bool {
    let kind = event.stated.kind.as_ref().map(|kind| kind.as_str());
    kind.is_some_and(|kind| kind.ends_with(".ended") && kind != "turn.ended")
}
