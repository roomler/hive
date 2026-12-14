//! The projection of limits: each account's windows, the used share, the burn rate and the reset
//! time (`docs/concepts/account.md`).
//!
//! A limit is observed, never computed. Every reading is an `account.limit_observed`, a sample of
//! one source, whether the status line, a hook or the telemetry read it, and two sources that read
//! one window give two samples. The projection keeps every reading, by the account as the event
//! names it, the window, and the point of the reading, so that it depends on the set of readings
//! and not on the order in which they came.
//!
//! A reading of the projection names an account as the list of accounts names it: a fingerprint
//! that a listed account carries is that account. Of the readings of one window of an account,
//! the latest stands, by its time and then its id. Once the reset in force at it has passed, the
//! reset that it names or, where it names none, the one carried to it from the readings of its
//! source before it (the decision D23), the window counts as fresh, with nothing used, until the
//! next reading. The burn rate and the time at which
//! the window would be used up are estimates from the readings of the source of the latest
//! reading ([`burn`]); the share of a window that each request used is read on demand ([`share`]).

pub mod burn;
pub mod share;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::account::{Account, Limit, LimitWindow, Share};
use hive_core::event::{Data, ReadEvent};
use hive_core::placement::AccountRef;
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use self::burn::Sample;
use crate::contract::{Projection, Reads, Stored};
use crate::projections::cost::Point;
use crate::projections::cost::lines::listed;
use crate::projections::cost::report::rank;

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &["account.limit_observed"];

/// The milliseconds of the five-hour window.
const FIVE_HOURS_MS: u64 = 18_000_000;

/// The milliseconds of the weekly window.
const WEEK_MS: u64 = 604_800_000;

/// One reading of a limit, as the projection keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reading {
    /// The limit as it was read.
    pub limit: Limit,
    /// The source that read it, by its place in the order of sources and its name.
    pub source: (u8, String),
}

/// The account of a reading as its event names it, as its stored text, and the window.
pub type WindowKey = (String, LimitWindow);

/// A window of an account at the time of a reading of the projection (`LimitView` of the API).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LimitState {
    /// The latest reading of the window, as its event names the account.
    pub limit: Limit,
    /// The time of that reading.
    pub read_at: Timestamp,
    /// The share used at the time of the reading of the projection: nothing once the window has
    /// reset.
    pub used_now: Share,
    /// The share used per hour at the current rate, where the readings give a rate.
    pub burn_per_hour: Option<Share>,
    /// When the window would be used up at that rate, where that is before its reset.
    pub used_up_at: Option<Timestamp>,
}

/// The projection of limits.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Limits {
    /// Every reading, by its window and its point.
    readings: BTreeMap<WindowKey, BTreeMap<Point, Reading>>,
    /// The window and the point of each reading, by its id, to find it when it comes again.
    homes: BTreeMap<Uuid, (WindowKey, Point)>,
}

impl Limits {
    /// The windows of an account at `at`, by window, the account as listed.
    pub fn of(&self, account: &AccountRef, accounts: &[Account], at: Timestamp) -> Vec<LimitState> {
        let windows: BTreeSet<&LimitWindow> = self
            .of_account(account, accounts)
            .into_iter()
            .map(|((_, window), _)| window)
            .collect();
        windows
            .into_iter()
            .filter_map(|window| self.state(account, accounts, window, at))
            .collect()
    }

    /// The readings of one window of an account as listed, by their point.
    pub fn readings(
        &self,
        account: &AccountRef,
        accounts: &[Account],
        window: &LimitWindow,
    ) -> Vec<(Point, &Reading)> {
        let mut readings: Vec<(Point, &Reading)> = self
            .of_account(account, accounts)
            .into_iter()
            .filter(|((_, of), _)| of == window)
            .flat_map(|(_, readings)| readings.iter().map(|(point, reading)| (*point, reading)))
            .collect();
        readings.sort_by_key(|(point, _)| *point);
        readings
    }

    /// The accounts that a reading names, as listed: those of the list in its order, then the
    /// others by their text.
    pub fn accounts(&self, accounts: &[Account]) -> Vec<AccountRef> {
        let mut found: Vec<AccountRef> = Vec::new();
        for reading in self
            .readings
            .values()
            .filter_map(|readings| readings.values().next())
        {
            let reference = listed(accounts, &reading.limit.account);
            if !found.contains(&reference) {
                found.push(reference);
            }
        }
        found.sort_by_cached_key(|reference| (place(accounts, reference), text(reference)));
        found
    }

    /// The readings of each window whose account lists as the account.
    fn of_account(
        &self,
        account: &AccountRef,
        accounts: &[Account],
    ) -> Vec<(&WindowKey, &BTreeMap<Point, Reading>)> {
        let account = listed(accounts, account);
        self.readings
            .iter()
            .filter(|(_, readings)| {
                readings
                    .values()
                    .next()
                    .is_some_and(|reading| listed(accounts, &reading.limit.account) == account)
            })
            .collect()
    }

    /// One window of an account at `at`: its latest reading, and the rate of the readings of that
    /// reading's source.
    fn state(
        &self,
        account: &AccountRef,
        accounts: &[Account],
        window: &LimitWindow,
        at: Timestamp,
    ) -> Option<LimitState> {
        let readings = self.readings(account, accounts, window);
        let &(point, latest) = readings.last()?;
        let samples: Vec<Sample> = readings
            .iter()
            .filter(|(_, reading)| reading.source == latest.source)
            .map(|(point, reading)| sample(*point, reading))
            .collect();
        let burn_per_hour = burn::per_hour(&samples, at);
        Some(LimitState {
            limit: latest.limit.clone(),
            read_at: point.0,
            used_now: burn::used_now(&samples, at)?,
            burn_per_hour,
            used_up_at: burn::used_up_at(&samples, burn_per_hour, at),
        })
    }
}

/// A reading as a sample of its window.
pub(crate) fn sample(point: Point, reading: &Reading) -> Sample {
    Sample {
        at: point.0,
        used: reading.limit.used,
        resets_at: reading.limit.resets_at,
    }
}

/// The text of an account as an event names it: the key of its readings.
fn text(reference: &AccountRef) -> String {
    serde_json::to_string(reference).expect("an account is written as JSON")
}

/// The place of an account in the list, and past every place for an account that is not in it.
fn place(accounts: &[Account], reference: &AccountRef) -> usize {
    match reference {
        AccountRef::Listed { account } => accounts
            .iter()
            .position(|known| known.id == *account)
            .unwrap_or(usize::MAX),
        AccountRef::Fingerprint { .. } => usize::MAX,
    }
}

/// How long a window lasts, where its kind says: five hours, or a week. A window that a harness
/// named has no length that Hive knows.
pub fn length(window: &LimitWindow) -> Option<Duration> {
    let millis = match window {
        LimitWindow::FiveHour {} => FIVE_HOURS_MS,
        LimitWindow::Weekly {} => WEEK_MS,
        LimitWindow::Reported { .. } => return None,
    };
    Duration::from_millis(millis).ok()
}

impl Projection for Limits {
    fn name(&self) -> &'static str {
        "limits"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let Data::AccountLimitObserved(limit) = &event.data else {
            return;
        };
        let point = (event.at, stored.event.id());
        let key = (text(&limit.account), limit.window.clone());
        let reading = Reading {
            limit: limit.clone(),
            source: rank(&event.source),
        };
        self.readings
            .entry(key.clone())
            .or_default()
            .insert(point, reading);
        self.homes.insert(point.1, (key, point));
    }

    fn replace(&mut self, stored: &Stored) -> bool {
        if let Some((key, point)) = self.homes.remove(&stored.event.id())
            && let Some(readings) = self.readings.get_mut(&key)
        {
            readings.remove(&point);
            if readings.is_empty() {
                self.readings.remove(&key);
            }
        }
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        self.readings.clear();
        self.homes.clear();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};

    use hive_core::account::{AccountFields, AccountKind};
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::{Event, EventFields, EventId, Source};
    use hive_core::id::{AccountFingerprint, AccountId, ExternalId, NodeId, RANDOM_BYTES};

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{MemoryStore, Reader, Store, StoreId, Writer, rebuild};

    pub(crate) const MINUTE: u64 = 60_000;
    pub(crate) const HOUR: u64 = 3_600_000;

    /// A time a number of milliseconds after a fixed start.
    pub(crate) fn at(millis: u64) -> Timestamp {
        let start: Timestamp = "2026-12-07T10:00:00.000Z".parse().expect("a time");
        start
            .checked_add(Duration::from_millis(millis).expect("a duration"))
            .expect("a time")
    }

    pub(crate) fn share(parts: u32) -> Share {
        Share::per_million(parts).expect("a share")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    /// A fingerprint of sixteen digits, of one digit over and over.
    pub(crate) fn print(digit: char) -> AccountFingerprint {
        AccountFingerprint::try_from(digit.to_string().repeat(16)).expect("a fingerprint")
    }

    /// An account of the list, by its number, with the fingerprint that the list holds for it.
    pub(crate) fn account(number: u8, fingerprint: Option<AccountFingerprint>) -> Account {
        Account::new(AccountFields {
            id: AccountId::new(at(0), random(1, number)),
            name: format!("account-{number}").parse().expect("a name"),
            provider: "provider".parse().expect("a name"),
            kind: AccountKind::Subscription,
            fingerprint,
            tags: Vec::new(),
        })
        .expect("an account")
    }

    pub(crate) fn listed_as(account: &Account) -> AccountRef {
        AccountRef::Listed {
            account: account.id,
        }
    }

    pub(crate) fn by_print(digit: char) -> AccountRef {
        AccountRef::Fingerprint {
            fingerprint: print(digit),
        }
    }

    pub(crate) fn reported(name: &str) -> LimitWindow {
        LimitWindow::Reported {
            name: ExternalId::from_reported(name).expect("a name of a window"),
        }
    }

    pub(crate) fn limit(
        account: &AccountRef,
        window: &LimitWindow,
        used: u32,
        reset: Option<u64>,
    ) -> Limit {
        Limit {
            account: account.clone(),
            window: window.clone(),
            used: share(used),
            resets_at: reset.map(at),
        }
    }

    /// A new store in memory with an id of its own.
    pub(crate) fn store() -> MemoryStore {
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    /// The texts of readings of limits, as `hive-core` writes them.
    #[derive(Default)]
    pub(crate) struct Log {
        made: u8,
        pub(crate) texts: Vec<String>,
    }

    impl Log {
        /// A reading from a source at a number of milliseconds after the start, with a made id.
        pub(crate) fn reading(&mut self, millis: u64, source: &str, limit: Limit) -> Uuid {
            self.reading_at(at(millis), source, limit)
        }

        /// A reading from a source at a time, with a made id.
        pub(crate) fn reading_at(&mut self, at: Timestamp, source: &str, limit: Limit) -> Uuid {
            self.made += 1;
            let id = EventId::new(at, random(7, self.made));
            self.reading_as(id, at, source, limit)
        }

        /// A reading under a given id.
        fn reading_as(&mut self, id: EventId, at: Timestamp, source: &str, limit: Limit) -> Uuid {
            let event = Event::new(EventFields {
                id,
                at,
                node: NodeId::new(at, random(4, 1)),
                source: Source::try_from(source.to_owned()).expect("a source"),
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: Data::AccountLimitObserved(limit),
            })
            .expect("a reading keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            Uuid::from_bytes(*event.id.as_bytes())
        }

        /// The projection of the readings, appended to a store in one batch in their order.
        pub(crate) fn limits(&self) -> Limits {
            let mut store = store();
            store
                .append(self.texts.clone())
                .expect("the store in memory appends");
            let mut limits = Limits::default();
            rebuild(&mut limits, &store.reader()).expect("the store in memory reads");
            limits
        }
    }

    /// A state of a window, with no rate.
    fn standing(limit: Limit, read_at: u64, used_now: u32) -> LimitState {
        LimitState {
            limit,
            read_at: at(read_at),
            used_now: share(used_now),
            burn_per_hour: None,
            used_up_at: None,
        }
    }

    #[test]
    fn the_limits_projection_is_the_same_whatever_the_order_of_arrival() {
        let listed = account(1, Some(print('a')));
        let accounts = [listed.clone()];
        let (one, other) = (listed_as(&listed), by_print('b'));
        let (five, week) = (LimitWindow::FiveHour {}, LimitWindow::Weekly {});
        let mut log = Log::default();
        // Two windows of two accounts from two sources, two readings at one time among them, a
        // reading by the fingerprint of the listed account, and a window that a harness named.
        log.reading(
            0,
            "status_line",
            limit(&one, &five, 100_000, Some(5 * HOUR)),
        );
        log.reading(0, "telemetry", limit(&one, &five, 110_000, Some(5 * HOUR)));
        log.reading(
            12 * MINUTE,
            "status_line",
            limit(&by_print('a'), &five, 150_000, Some(5 * HOUR)),
        );
        log.reading(MINUTE, "status_line", limit(&one, &week, 400_000, None));
        log.reading(
            2 * MINUTE,
            "hook",
            limit(&other, &reported("seven_day_opus"), 20_000, Some(HOUR)),
        );
        log.reading(3 * MINUTE, "a_feed", limit(&other, &week, 0, Some(HOUR)));
        // A reading in a version that this build does not read, which the projection leaves.
        log.reading(4 * MINUTE, "status_line", limit(&one, &five, 1, None));
        let later = log.texts.pop().expect("a text");
        log.texts
            .push(later.replacen("\"version\":1", "\"version\":9", 1));
        let whole = log.limits();
        assert_eq!(whole.accounts(&accounts), [one.clone(), other.clone()]);
        assert_eq!(whole.of(&one, &accounts, at(15 * MINUTE)).len(), 2);
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    #[test]
    fn each_window_keeps_its_latest_reading() {
        let listed = account(1, None);
        let accounts = [listed.clone()];
        let one = listed_as(&listed);
        let (five, week, opus) = (
            LimitWindow::FiveHour {},
            LimitWindow::Weekly {},
            reported("seven_day_opus"),
        );
        // The readings of each window lie less than ten minutes apart, so that none has a rate.
        let mut log = Log::default();
        let named = limit(&one, &opus, 300_000, Some(100 * HOUR));
        log.reading(2 * HOUR, "status_line", named.clone());
        log.reading(
            2 * HOUR - 5 * MINUTE,
            "status_line",
            limit(&one, &opus, 200_000, Some(100 * HOUR)),
        );
        let weekly = limit(&one, &week, 610_000, Some(150 * HOUR));
        log.reading(3 * HOUR, "status_line", weekly.clone());
        log.reading(
            3 * HOUR - 5 * MINUTE,
            "status_line",
            limit(&one, &week, 600_000, Some(150 * HOUR)),
        );
        // Of two readings at one time, the one of the greater id stands: the later made here.
        log.reading(
            4 * HOUR,
            "status_line",
            limit(&one, &five, 450_000, Some(5 * HOUR)),
        );
        let five_hours = limit(&one, &five, 460_000, Some(5 * HOUR));
        log.reading(4 * HOUR, "telemetry", five_hours.clone());
        let limits = log.limits();
        // The windows in the order of their kinds, each with its latest reading.
        assert_eq!(
            limits.of(&one, &accounts, at(4 * HOUR)),
            [
                standing(five_hours, 4 * HOUR, 460_000),
                standing(weekly, 3 * HOUR, 610_000),
                standing(named, 2 * HOUR, 300_000),
            ]
        );
        // Every reading of a window is kept, by its point.
        let read: Vec<(Timestamp, u32)> = limits
            .readings(&one, &accounts, &week)
            .iter()
            .map(|(point, reading)| (point.0, reading.limit.used.parts()))
            .collect();
        assert_eq!(
            read,
            [
                (at(3 * HOUR - 5 * MINUTE), 600_000),
                (at(3 * HOUR), 610_000)
            ]
        );
        // An account that no reading names has no window.
        assert!(limits.of(&by_print('c'), &accounts, at(0)).is_empty());
        assert!(limits.readings(&by_print('c'), &accounts, &week).is_empty());
        assert_eq!(length(&five), Duration::from_millis(5 * HOUR).ok());
        assert_eq!(length(&week), Duration::from_millis(168 * HOUR).ok());
        assert_eq!(length(&opus), None);
    }

    #[test]
    fn a_window_whose_reset_has_passed_counts_as_fresh_until_the_next_reading() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        let full = limit(&one, &five, 960_000, Some(2 * HOUR));
        log.reading(HOUR, "status_line", full.clone());
        let limits = log.limits();
        let used_now = |at_millis| limits.of(&one, &[], at(at_millis))[0].used_now;
        assert_eq!(used_now(2 * HOUR - 1), share(960_000));
        assert_eq!(used_now(2 * HOUR), Share::ZERO);
        assert_eq!(used_now(9 * HOUR), Share::ZERO);
        // The reading itself is kept as it was read.
        assert_eq!(
            limits.of(&one, &[], at(9 * HOUR)),
            [standing(full, HOUR, 0)]
        );
        // The next reading names the next reset, and stands.
        let next = limit(&one, &five, 30_000, Some(7 * HOUR));
        log.reading(3 * HOUR, "status_line", next.clone());
        assert_eq!(
            log.limits().of(&one, &[], at(3 * HOUR)),
            [standing(next, 3 * HOUR, 30_000)]
        );
        // A reading that names no reset, with no reset in force from a reading before it, never
        // counts as fresh.
        let open = limit(&one, &LimitWindow::Weekly {}, 40_000, None);
        log.reading(3 * HOUR, "status_line", open);
        let state = &log.limits().of(&one, &[], Timestamp::MAX)[1];
        assert_eq!(state.used_now, share(40_000));
    }

    #[test]
    fn a_fingerprint_of_a_listed_account_reads_as_that_account() {
        let listed = account(1, Some(print('a')));
        let accounts = [account(2, None), listed.clone()];
        let one = listed_as(&listed);
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        // Two readings of one window: one by the fingerprint, one by the listed account.
        log.reading(
            0,
            "status_line",
            limit(&by_print('a'), &five, 100_000, Some(5 * HOUR)),
        );
        let latest = limit(&one, &five, 300_000, Some(5 * HOUR));
        log.reading(20 * MINUTE, "status_line", latest.clone());
        // An account that the list does not hold, by its fingerprint.
        let unlisted = limit(&by_print('b'), &five, 50_000, Some(5 * HOUR));
        log.reading(30 * MINUTE, "status_line", unlisted.clone());
        let limits = log.limits();
        assert_eq!(limits.accounts(&accounts), [one.clone(), by_print('b')]);
        // Two tenths in twenty minutes are six tenths an hour, and seven tenths left at that rate
        // are seventy minutes away.
        let state = LimitState {
            burn_per_hour: Some(share(600_000)),
            used_up_at: Some(at(90 * MINUTE)),
            ..standing(latest, 20 * MINUTE, 300_000)
        };
        // Both readings are of the listed account, whichever reference the reading names.
        assert_eq!(
            limits.of(&one, &accounts, at(30 * MINUTE)),
            core::slice::from_ref(&state)
        );
        assert_eq!(
            limits.of(&by_print('a'), &accounts, at(30 * MINUTE)),
            [state]
        );
        assert_eq!(limits.readings(&one, &accounts, &five).len(), 2);
        // Without the list, the fingerprint is an account of its own.
        assert_eq!(limits.accounts(&[]).len(), 3);
        assert_eq!(limits.readings(&one, &[], &five).len(), 1);
        assert_eq!(
            limits.of(&by_print('b'), &accounts, at(30 * MINUTE)),
            [standing(unlisted, 30 * MINUTE, 50_000)]
        );
    }

    #[test]
    fn the_burn_rate_reads_the_source_of_the_latest_reading() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        // The telemetry reads a tenth twenty minutes before the latest, and the status line reads
        // the latest alone: two sources that round apart make no rate.
        log.reading(0, "telemetry", limit(&one, &five, 100_000, Some(5 * HOUR)));
        log.reading(
            20 * MINUTE,
            "status_line",
            limit(&one, &five, 200_000, Some(5 * HOUR)),
        );
        let state = |log: &Log| log.limits().of(&one, &[], at(20 * MINUTE))[0].clone();
        assert_eq!(state(&log).burn_per_hour, None);
        // A reading of the status line twelve minutes before the latest gives its rate.
        log.reading(
            8 * MINUTE,
            "status_line",
            limit(&one, &five, 160_000, Some(5 * HOUR)),
        );
        let read = state(&log);
        assert_eq!(read.burn_per_hour, Some(share(200_000)));
        // Eight tenths left at two tenths an hour are four hours away, before the reset.
        assert_eq!(read.used_up_at, Some(at(4 * HOUR + 20 * MINUTE)));
        // A later reading of the telemetry stands, and its source has no rate.
        log.reading(
            21 * MINUTE,
            "telemetry",
            limit(&one, &five, 205_000, Some(5 * HOUR)),
        );
        let telemetry = log.limits().of(&one, &[], at(21 * MINUTE))[0].clone();
        assert_eq!(telemetry.limit.used, share(205_000));
        // From a tenth to 0.205 in 21 minutes: three tenths an hour.
        assert_eq!(telemetry.burn_per_hour, Some(share(300_000)));
    }

    /// The state of the five-hour window of one account at a minute after 10:00, from readings of
    /// the status line: each at a minute, with a share and a reset at a minute, or none.
    fn state_of(readings: &[(u64, u32, Option<u64>)], minute: u64) -> LimitState {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        for &(read, used, reset) in readings {
            log.reading(
                read * MINUTE,
                "status_line",
                limit(&one, &five, used, reset.map(|reset| reset * MINUTE)),
            );
        }
        log.limits().of(&one, &[], at(minute * MINUTE))[0].clone()
    }

    /// 14:30 at 80 % with a reset at 15:00, then 14:55 at 92 % naming none. Asked at 15:10, the
    /// reset in force at the latest has come: no rate, though the latest names no reset.
    #[test]
    fn a_rate_ends_at_the_reset_in_force_where_the_latest_names_none() {
        let readings = [(270, 800_000, Some(300)), (295, 920_000, None)];
        assert_eq!(
            state_of(&readings, 296).burn_per_hour,
            Some(share(288_000)),
            "before the reset, the rate of the two"
        );
        let late = state_of(&readings, 310);
        assert_eq!(
            (late.burn_per_hour, late.used_up_at),
            (None, None),
            "the gate of the rate reads the reset in force: per_hour in crates/hive-store/src/projections/limits/burn.rs"
        );
    }

    /// 11:00 at 50 % with a reset at 12:00, then 11:20 at 60 % naming none: thirty hundredths an
    /// hour, so the window would be used up at 12:40, after the reset in force. No time ahead.
    #[test]
    fn a_time_ahead_comes_before_the_reset_in_force() {
        let state = state_of(&[(60, 500_000, Some(120)), (80, 600_000, None)], 80);
        assert_eq!(
            (state.burn_per_hour, state.used_up_at),
            (Some(share(300_000)), None),
            "a time ahead comes before the reset in force: used_up_at in crates/hive-store/src/projections/limits/burn.rs"
        );
        // A window read whole at 11:00 and at 11:10, naming none, was used up at 11:00.
        let whole = state_of(&[(60, 1_000_000, Some(300)), (70, 1_000_000, None)], 80);
        assert_eq!(whole.used_up_at, Some(at(60 * MINUTE)));
    }

    /// 14:50 at 100 % with a reset at 15:00, then 14:55 at 100 % naming none. Before 15:00 the
    /// window was used up at 14:50; asked at 15:10, past the reset in force, it was not.
    #[test]
    fn a_window_read_whole_is_used_up_only_until_the_reset_in_force() {
        let readings = [(290, 1_000_000, Some(300)), (295, 1_000_000, None)];
        assert_eq!(state_of(&readings, 299).used_up_at, Some(at(290 * MINUTE)));
        assert_eq!(
            state_of(&readings, 310).used_up_at,
            None,
            "the gate of the time of a window read whole reads the reset in force: used_up_at in crates/hive-store/src/projections/limits/burn.rs"
        );
    }

    /// 14:30 at 80 % with a reset at 15:00, then 14:55 at 92 % naming none. Asked at 15:10 the
    /// reset in force has come, and the window shows nothing used (the decision D23), as the rate
    /// and the times say.
    #[test]
    fn the_share_used_now_is_nothing_once_the_reset_in_force_has_come() {
        let state = state_of(&[(270, 800_000, Some(300)), (295, 920_000, None)], 310);
        assert_eq!(
            (state.limit.used, state.used_now),
            (share(920_000), Share::ZERO),
            "the share used now reads the reset in force: used_now in crates/hive-store/src/projections/limits/burn.rs"
        );
    }

    /// The same with a window read whole: past the reset in force it is fresh.
    #[test]
    fn a_window_read_whole_is_fresh_once_the_reset_in_force_has_come() {
        let state = state_of(&[(270, 1_000_000, Some(300)), (295, 1_000_000, None)], 310);
        assert_eq!((state.used_now, state.used_up_at), (Share::ZERO, None));
    }

    /// Before the reset in force has come, the share used now is that of the latest reading.
    #[test]
    fn the_share_used_now_stays_while_the_reset_in_force_has_not_come() {
        let readings = [(270, 800_000, Some(300)), (295, 920_000, None)];
        assert_eq!(state_of(&readings, 299).used_now, share(920_000));
        assert_eq!(
            state_of(&readings, 300).used_now,
            Share::ZERO,
            "at the reset it has come"
        );
    }

    /// A reset that moves within a period: the share used now reads the reset in force at the
    /// latest reading, which the reading that names a reset last sets, and not the reset of the
    /// first reading of the period. 11:00 at 50 % names a reset at 15:00, 11:20 at 55 % moves it to
    /// 15:05 and 11:30 at 56 % names none: asked at 15:02, the reset in force has not come. Where
    /// 11:20 moves it to 14:55 instead, asked at 14:56 it has come.
    #[test]
    fn the_share_used_now_reads_a_reset_moved_within_its_period() {
        let later = state_of(
            &[
                (60, 500_000, Some(300)),
                (80, 550_000, Some(305)),
                (90, 560_000, None),
            ],
            302,
        );
        let earlier = state_of(
            &[
                (60, 500_000, Some(300)),
                (80, 550_000, Some(295)),
                (90, 560_000, None),
            ],
            296,
        );
        assert_eq!(
            (later.used_now, earlier.used_now),
            (share(560_000), Share::ZERO),
            "the share used now reads the reset in force at the latest, where a reset moves within a period: used_now in crates/hive-store/src/projections/limits/burn.rs"
        );
    }

    /// Readings at 10:00 and 10:30, and none after: the source writes a reading only on a change.
    /// Read at 10:40 the window has a rate and a time ahead; read at 13:00 it has neither, and the
    /// share that it shows is the latest.
    #[test]
    fn a_window_read_hours_ago_has_no_current_rate() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        log.reading(
            0,
            "status_line",
            limit(&one, &five, 500_000, Some(5 * HOUR)),
        );
        log.reading(
            30 * MINUTE,
            "status_line",
            limit(&one, &five, 800_000, Some(5 * HOUR)),
        );
        let limits = log.limits();
        let state = |millis| limits.of(&one, &[], at(millis))[0].clone();
        let soon = state(40 * MINUTE);
        assert_eq!(
            (soon.used_now, soon.burn_per_hour, soon.used_up_at),
            (share(800_000), Some(share(600_000)), Some(at(50 * MINUTE)))
        );
        let late = state(3 * HOUR);
        assert_eq!(
            (late.used_now, late.burn_per_hour, late.used_up_at),
            (share(800_000), None, None),
            "a rate of readings hours old, and a time that has passed, are not shown"
        );
    }

    #[test]
    fn a_reading_that_comes_again_is_taken_in_place() {
        let (one, other) = (by_print('a'), by_print('b'));
        let five = LimitWindow::FiveHour {};
        let id = EventId::new(at(0), random(7, 1));
        let mut log = Log::default();
        log.reading_as(
            id,
            at(0),
            "status_line",
            limit(&one, &five, 100_000, Some(5 * HOUR)),
        );
        // The same id, at another time, of another account and from another source.
        let mut again = Log::default();
        again.reading_as(
            id,
            at(HOUR),
            "telemetry",
            limit(&other, &five, 400_000, Some(5 * HOUR)),
        );
        let mut limits = log.limits();
        let mut store = store();
        store
            .append(again.texts.clone())
            .expect("the store in memory appends");
        let stored = store
            .reader()
            .get(Uuid::from_bytes(*id.as_bytes()))
            .expect("the store in memory reads")
            .expect("the reading");
        assert!(limits.replace(&stored));
        assert_eq!(limits, again.limits());
        assert!(limits.replace(&stored));
        assert_eq!(limits, again.limits());
        // An id that the projection never took is taken as it would apply it.
        let mut fresh = Limits::default();
        assert!(fresh.replace(&stored));
        assert_eq!(fresh, again.limits());
    }
}
