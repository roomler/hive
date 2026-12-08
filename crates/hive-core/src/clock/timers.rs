//! Timers: deadlines by key, and which of them are due at a time.

use std::collections::{BTreeMap, BTreeSet};

use crate::time::{Duration, Timestamp};

/// A set of timers, each a key with the time it is due: a queue without a thread and without a
/// wait. It reads no clock and waits for nothing. The caller asks it which deadline comes next,
/// waits for that time in its own way, and then takes what is due at the time its clock gives.
///
/// Each key has at most one deadline: setting a key again moves it. A timer is due when its time
/// is not later than the time it is asked about. Taking what is due removes it, so a timer fires
/// once. What is due comes in the order of its time, and timers of one time in the order of their
/// keys, so the order never depends on the order in which they were set.
///
/// A clock that is set back makes nothing due twice and loses nothing: a timer taken stays taken,
/// and one not yet due waits for its time. Durable timers, which outlive a restart, are events on
/// the log, and this set is what a projection of them holds.
#[derive(Clone, Debug)]
pub struct Timers<K: Ord + Clone> {
    /// The deadline of each key.
    by_key: BTreeMap<K, Timestamp>,
    /// The same deadlines, in the order in which they come due.
    by_time: BTreeSet<(Timestamp, K)>,
}

/// A timer that is due: its key, its time, and how late it is taken.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Due<K> {
    /// The key of the timer.
    pub key: K,
    /// The time it was due.
    pub at: Timestamp,
    /// How long after that time it was taken, zero where it was taken at its time.
    pub late: Duration,
}

impl<K: Ord + Clone> Default for Timers<K> {
    fn default() -> Self {
        Self {
            by_key: BTreeMap::new(),
            by_time: BTreeSet::new(),
        }
    }
}

impl<K: Ord + Clone> Timers<K> {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the timer of `key` to `at`, in place of the time it was set to before, and gives that
    /// time where it was set. A time that has passed is due at the next take.
    pub fn set(&mut self, key: K, at: Timestamp) -> Option<Timestamp> {
        let before = self.by_key.insert(key.clone(), at);
        if let Some(old) = before {
            self.by_time.remove(&(old, key.clone()));
        }
        self.by_time.insert((at, key));
        before
    }

    /// Cancels the timer of `key`, and says whether it was set.
    pub fn cancel(&mut self, key: &K) -> bool {
        match self.by_key.remove(key) {
            Some(at) => {
                self.by_time.remove(&(at, key.clone()));
                true
            }
            None => false,
        }
    }

    /// The timer that comes next: the earliest time, and of that time the first key.
    pub fn next(&self) -> Option<(Timestamp, &K)> {
        self.by_time.first().map(|(at, key)| (*at, key))
    }

    /// Takes every timer that is due at `now`, in the order of its time and then of its key, and
    /// removes them, so that none of them is taken again.
    pub fn take_due(&mut self, now: Timestamp) -> Vec<Due<K>> {
        let mut due = Vec::new();
        while self.by_time.first().is_some_and(|(at, _)| *at <= now) {
            let Some((at, key)) = self.by_time.pop_first() else {
                break;
            };
            self.by_key.remove(&key);
            due.push(Due {
                late: now.since(at).unwrap_or(Duration::ZERO),
                key,
                at,
            });
        }
        due
    }

    /// How many timers are set.
    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// Whether no timer is set.
    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{Clock, SimulatedClock};
    use crate::strategy::config;
    use proptest::prelude::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn millis(n: u64) -> Duration {
        Duration::from_millis(n).unwrap()
    }

    /// One step of the property: a timer set or cancelled, the clock moved, or what is due taken.
    #[derive(Clone, Debug)]
    enum Step {
        /// The timer of a key set to some milliseconds after the start.
        Set(u8, u64),
        /// The timer of a key cancelled.
        Cancel(u8),
        /// The clock moved forward.
        Forward(u64),
        /// The clock set back.
        Back(u64),
        /// What is due at the time of the clock taken.
        Take,
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![
            4 => (0..8_u8, 0..64_u64).prop_map(|(key, after)| Step::Set(key, after)),
            1 => (0..8_u8).prop_map(Step::Cancel),
            2 => (0..24_u64).prop_map(Step::Forward),
            1 => (0..32_u64).prop_map(Step::Back),
            3 => Just(Step::Take),
        ]
    }

    /// What a set of timers has to give: the timers set and not yet cancelled or taken, kept apart
    /// from [`Timers`], and what is due of them at a time, in the order of the time and the key.
    fn due_of(set: &mut BTreeMap<u8, Timestamp>, now: Timestamp) -> Vec<Due<u8>> {
        let mut due: Vec<Due<u8>> = set
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(key, at)| Due {
                key: *key,
                at: *at,
                late: now.since(*at).unwrap(),
            })
            .collect();
        due.sort_by_key(|due| (due.at, due.key));
        for taken in &due {
            set.remove(&taken.key);
        }
        due
    }

    const HELD: &str = "a timer is taken once, when its time is not later than the clock, in the order of its time and then of its key, never in the order it was set, and with how late it is. The left side is what Timers gave and the right side what it had to give: look at Timers::take_due and Timers::set in crates/hive-core/src/clock/timers.rs";

    proptest! {
        #![proptest_config(config())]

        /// For any sequence of sets, cancels, and moves of a simulated clock forward and back,
        /// every timer that is set and not cancelled is taken exactly once, not before its time,
        /// in the order of its time and its key, and with how late it is.
        #[test]
        fn every_timer_fires_once_and_in_order(steps in proptest::collection::vec(step(), 0..64)) {
            let start = at("2026-12-07T00:00:00.000Z");
            let clock = SimulatedClock::new(start);
            let mut timers = Timers::new();
            let mut waiting = BTreeMap::new();
            for step in &steps {
                match *step {
                    Step::Set(key, after) => {
                        let due = start.checked_add(millis(after)).unwrap();
                        prop_assert_eq!(timers.set(key, due), waiting.insert(key, due), "{}", HELD);
                    }
                    Step::Cancel(key) => {
                        prop_assert_eq!(timers.cancel(&key), waiting.remove(&key).is_some(), "{}", HELD);
                    }
                    Step::Forward(by) => {
                        clock.advance(millis(by));
                    }
                    Step::Back(by) => {
                        let back = clock.now().unix_millis().saturating_sub(i64::try_from(by).unwrap());
                        clock.set(Timestamp::from_unix_millis(back).unwrap());
                    }
                    Step::Take => {
                        let now = clock.now();
                        let taken = timers.take_due(now);
                        prop_assert_eq!(taken, due_of(&mut waiting, now), "at {}: {}", now, HELD);
                    }
                }
                prop_assert_eq!(timers.len(), waiting.len(), "{}", HELD);
                let next = waiting.iter().map(|(key, at)| (*at, *key)).min();
                prop_assert_eq!(timers.next().map(|(at, key)| (at, *key)), next, "{}", HELD);
            }
            let taken = timers.take_due(Timestamp::MAX);
            prop_assert_eq!(taken, due_of(&mut waiting, Timestamp::MAX), "at the end: {}", HELD);
            prop_assert!(timers.is_empty(), "a timer was waiting after every timer was due: {}", HELD);
            prop_assert!(timers.take_due(Timestamp::MAX).is_empty(), "a timer was taken twice: {}", HELD);
        }
    }

    /// A clock moved past many deadlines at once, as after a night of sleep, takes them all in
    /// order, each with how late it is, and leaves what is not yet due.
    #[test]
    fn a_night_of_sleep_takes_what_was_due_in_order_and_late() {
        let clock = SimulatedClock::new(at("2026-12-07T22:00:00.000Z"));
        let mut timers = Timers::new();
        timers.set("standup", at("2026-12-08T09:00:00.000Z"));
        timers.set("cache", at("2026-12-07T23:00:00.000Z"));
        timers.set("limit", at("2026-12-08T03:00:00.000Z"));
        timers.set("backup", at("2026-12-08T03:00:00.000Z"));
        assert!(
            timers.take_due(clock.now()).is_empty(),
            "nothing is due yet: {HELD}"
        );
        clock.advance(millis(8 * 3_600_000));
        let due = timers.take_due(clock.now());
        let hours = |n: u64| millis(n * 3_600_000);
        assert_eq!(
            due,
            vec![
                Due {
                    key: "cache",
                    at: at("2026-12-07T23:00:00.000Z"),
                    late: hours(7)
                },
                Due {
                    key: "backup",
                    at: at("2026-12-08T03:00:00.000Z"),
                    late: hours(3)
                },
                Due {
                    key: "limit",
                    at: at("2026-12-08T03:00:00.000Z"),
                    late: hours(3)
                },
            ],
            "{HELD}"
        );
        assert_eq!(
            timers.next(),
            Some((at("2026-12-08T09:00:00.000Z"), &"standup")),
            "what is not yet due waits: {HELD}"
        );
        clock.set(at("2026-12-07T22:00:00.000Z"));
        assert!(
            timers.take_due(clock.now()).is_empty(),
            "a clock set back makes nothing due again: {HELD}"
        );
        assert_eq!(timers.len(), 1, "a clock set back loses nothing: {HELD}");
    }

    /// Setting a key again moves its timer, and a cancelled timer is never taken.
    #[test]
    fn a_key_has_one_deadline() {
        let mut timers = Timers::new();
        let (early, late) = (
            at("2026-12-07T10:00:00.000Z"),
            at("2026-12-07T11:00:00.000Z"),
        );
        assert_eq!(
            timers.set(1, early),
            None,
            "a new key stood nowhere: {HELD}"
        );
        assert_eq!(
            timers.set(1, late),
            Some(early),
            "a key set again says where it stood: {HELD}"
        );
        assert_eq!(timers.len(), 1, "a key has one deadline: {HELD}");
        assert!(
            timers.take_due(early).is_empty(),
            "a moved timer is not due at its old time: {HELD}"
        );
        assert_eq!(
            timers.take_due(late),
            vec![Due {
                key: 1,
                at: late,
                late: Duration::ZERO
            }],
            "a moved timer is due at its new time: {HELD}"
        );
        timers.set(2, early);
        assert!(timers.cancel(&2), "a set timer is cancelled: {HELD}");
        assert!(!timers.cancel(&2), "a timer is cancelled once: {HELD}");
        assert!(
            timers.take_due(Timestamp::MAX).is_empty(),
            "a cancelled timer is never taken: {HELD}"
        );
        assert!(timers.is_empty(), "nothing is left: {HELD}");
        assert_eq!(timers.next(), None, "nothing comes next: {HELD}");
    }
}
