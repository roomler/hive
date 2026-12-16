//! The projection of limits: each account's windows, the used share, the burn rate and the reset
//! time (`docs/concepts/account.md`).
//!
//! A limit is observed, never computed. A reading is an `account.limit_observed`, a sample of one
//! source, whether a hook or the telemetry read it, and two sources that read one window give two
//! samples. The projection keeps every reading, by the account as the event names it, the window,
//! and the point of the reading, so that it depends on the set of readings and not on the order in
//! which they came.
//!
//! A reading of the status of a session (`session.status_read`) is a reading of each window that
//! it names, at its point and of its source, of the account of its session, which it does not name
//! itself. That account is, in this order:
//!
//! 1. the account of the first report on the start of the session that states one
//!    (`session.reported`), by the order of sources of the store, then by time, then by id, as the
//!    tree takes it;
//! 2. else the account of the session's placement: the last placement that Hive decided for the
//!    session at the level `enforce` and that names an account (`placement.decided`), by time and
//!    then by id, as for a session that Hive launched, whose reports name no account;
//! 3. else the account of the profile whose key the reading names (`StatusRead::profile`), by the
//!    map from the key of a profile to its account that the reader gives ([`Known`]): the daemon
//!    derives it from the person's accounts file (B11, B14). The map is applied when the projection
//!    is read, as the list of accounts is, so a reading taken before the file named its profile
//!    reads as that account's once the file does.
//!
//! The readings of a session that has none of the three wait, and a report or a placement that
//! comes later moves them to the account it gives. A session waits for nothing else: a reading
//! after its end reads the account as well as one before it. A harness learns the
//! limits from the answers that its session got, so a session that waits may report an old share
//! at a new time; until its window resets a share only grows, so of the readings of statuses of
//! one window of an account with one reset time, each is read with the largest share of those at
//! or before its point (`Limits::grown`).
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

use hive_core::account::{Account, Limit, LimitReading, LimitWindow, Share};
use hive_core::event::placement::Level;
use hive_core::event::session::ReportOn;
use hive_core::event::{Data, ReadEvent};
use hive_core::id::{ProfileKey, SessionId};
use hive_core::placement::AccountRef;
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use self::burn::Sample;
use crate::contract::{Projection, Reads, Stored};
use crate::projections::cost::Point;
use crate::projections::cost::lines::listed;
use crate::projections::cost::report::{Precedence, precedence, rank};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "account.limit_observed",
    "session.status_read",
    "session.reported",
    "placement.decided",
];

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

/// What the person's files say of the accounts, which a reading of the projection names its accounts
/// by: the list of accounts, by which a fingerprint that a listed account carries is that account,
/// and the account of each profile by its key, by which the reading of a status of a session that
/// neither a report nor a placement gives an account is that profile's account (the module doc).
#[derive(Clone, Copy, Debug, Default)]
pub struct Known<'a> {
    /// The accounts of the person's list, in the person's order.
    pub accounts: &'a [Account],
    /// The account of each profile, by its key: the first of a key stands.
    pub profiles: &'a [(ProfileKey, AccountRef)],
}

impl<'a> Known<'a> {
    /// The list of accounts alone, with no profile known.
    pub fn listed(accounts: &'a [Account]) -> Self {
        Self {
            accounts,
            profiles: &[],
        }
    }

    /// The account of a profile, by its key.
    fn profile(&self, key: &ProfileKey) -> Option<&'a AccountRef> {
        self.profiles
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, account)| account)
    }
}

/// The readings of the limits of one reading of a status, as the projection keeps them until it
/// knows the account of their session.
#[derive(Clone, PartialEq, Eq, Debug)]
struct StatusLimits {
    /// The readings, each window once.
    limits: Vec<LimitReading>,
    /// The source of the reading of the status, by its place in the order of sources and its
    /// name.
    source: (u8, String),
    /// The profile that the reading names, by its key.
    profile: Option<ProfileKey>,
}

/// The projection of limits.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Limits {
    /// Every reading of a window of an account, by its window and its point.
    readings: BTreeMap<WindowKey, BTreeMap<Point, Reading>>,
    /// The windows and the point of each event that gave readings, by its id, to find them when it
    /// comes again or its account moves.
    homes: BTreeMap<Uuid, Vec<(WindowKey, Point)>>,
    /// The limits of each reading of a status, by its session and its point.
    statuses: BTreeMap<SessionId, BTreeMap<Point, StatusLimits>>,
    /// The session and the point of each reading of a status, by its id.
    status_homes: BTreeMap<Uuid, (SessionId, Point)>,
    /// The account that each report on the start of a session states, by the session and where
    /// the report stands among the reports of the session.
    reports: BTreeMap<SessionId, BTreeMap<Precedence, AccountRef>>,
    /// The session and the place of each report that states an account, by its id.
    report_homes: BTreeMap<Uuid, (SessionId, Precedence)>,
    /// The account that each placement decided at the level `enforce` names, by the session and
    /// the point of the decision.
    placements: BTreeMap<SessionId, BTreeMap<Point, AccountRef>>,
    /// The session and the point of each such placement, by its id.
    placement_homes: BTreeMap<Uuid, (SessionId, Point)>,
}

impl Limits {
    /// The windows of an account at `at`, by window, the account as listed, with no profile
    /// known: [`Limits::of_known`] with the list alone.
    pub fn of(&self, account: &AccountRef, accounts: &[Account], at: Timestamp) -> Vec<LimitState> {
        self.of_known(account, Known::listed(accounts), at)
    }

    /// The windows of an account at `at`, by window, the account as `known` names it.
    pub fn of_known(
        &self,
        account: &AccountRef,
        known: Known<'_>,
        at: Timestamp,
    ) -> Vec<LimitState> {
        let mapped = self.mapped(known);
        let windows: BTreeSet<&LimitWindow> = Self::of_account_in(&mapped, account, known.accounts)
            .into_iter()
            .map(|((_, window), _)| window)
            .collect();
        windows
            .into_iter()
            .filter_map(|window| self.state(&mapped, account, known.accounts, window, at))
            .collect()
    }

    /// The readings of one window of an account as listed, by their point, with no profile known.
    pub fn readings(
        &self,
        account: &AccountRef,
        accounts: &[Account],
        window: &LimitWindow,
    ) -> Vec<(Point, Reading)> {
        self.readings_known(account, Known::listed(accounts), window)
    }

    /// The readings of one window of an account as `known` names it, by their point.
    pub fn readings_known(
        &self,
        account: &AccountRef,
        known: Known<'_>,
        window: &LimitWindow,
    ) -> Vec<(Point, Reading)> {
        let mapped = self.mapped(known);
        Self::readings_in(&mapped, account, known.accounts, window)
            .into_iter()
            .map(|(point, reading)| (point, reading.clone()))
            .collect()
    }

    /// The accounts that a reading names, as listed, with no profile known: those of the list in
    /// its order, then the others by their text.
    pub fn accounts(&self, accounts: &[Account]) -> Vec<AccountRef> {
        self.accounts_known(Known::listed(accounts))
    }

    /// The accounts that a reading names, as `known` names them: those of the list in its order,
    /// then the others by their text.
    pub fn accounts_known(&self, known: Known<'_>) -> Vec<AccountRef> {
        let accounts = known.accounts;
        let mut found: Vec<AccountRef> = Vec::new();
        for reading in self
            .mapped(known)
            .all()
            .filter_map(|(_, readings)| readings.values().next())
        {
            let reference = listed(accounts, &reading.limit.account);
            if !found.contains(&reference) {
                found.push(reference);
            }
        }
        found.sort_by_cached_key(|reference| (place(accounts, reference), text(reference)));
        found
    }

    /// The readings of the windows as `known` gives them: those filed under an account, and the
    /// readings of the statuses that wait for an account, each under the account of the profile
    /// that it names where `known` maps that profile.
    fn mapped(&self, known: Known<'_>) -> Mapped<'_> {
        let mut waiting: BTreeMap<WindowKey, BTreeMap<Point, Reading>> = BTreeMap::new();
        if !known.profiles.is_empty() {
            for (session, statuses) in &self.statuses {
                if self.account_of(*session).is_some() {
                    continue;
                }
                for (point, status) in statuses {
                    let Some(account) = status.profile.as_ref().and_then(|key| known.profile(key))
                    else {
                        continue;
                    };
                    for (key, reading) in status.filed(account) {
                        waiting.entry(key).or_default().insert(*point, reading);
                    }
                }
            }
        }
        Mapped {
            filed: &self.readings,
            waiting,
        }
    }

    /// The readings of one window of an account as listed, by their point.
    fn readings_in<'m>(
        mapped: &'m Mapped<'_>,
        account: &AccountRef,
        accounts: &[Account],
        window: &LimitWindow,
    ) -> Vec<(Point, &'m Reading)> {
        let mut readings: Vec<(Point, &Reading)> = Self::of_account_in(mapped, account, accounts)
            .into_iter()
            .filter(|((_, of), _)| of == window)
            .flat_map(|(_, readings)| readings.iter().map(|(point, reading)| (*point, reading)))
            .collect();
        readings.sort_by_key(|(point, _)| *point);
        readings
    }

    /// The readings of each window whose account lists as the account.
    fn of_account_in<'m>(
        mapped: &'m Mapped<'_>,
        account: &AccountRef,
        accounts: &[Account],
    ) -> Vec<(&'m WindowKey, &'m BTreeMap<Point, Reading>)> {
        let account = listed(accounts, account);
        mapped
            .all()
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
        mapped: &Mapped<'_>,
        account: &AccountRef,
        accounts: &[Account],
        window: &LimitWindow,
        at: Timestamp,
    ) -> Option<LimitState> {
        let readings = self.grown(Self::readings_in(mapped, account, accounts, window));
        let (point, latest) = readings.last()?;
        let (point, latest) = (*point, latest);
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

impl Limits {
    /// The readings of one window of an account in the order of their points, each reading of a
    /// status with the largest share of the readings of statuses of its reset time at or before its
    /// point: until its window resets a share only grows, and a session that waits may report an
    /// old share at a new time.
    fn grown(&self, readings: Vec<(Point, &Reading)>) -> Vec<(Point, Reading)> {
        let mut largest: BTreeMap<Option<hive_core::time::Timestamp>, Share> = BTreeMap::new();
        readings
            .into_iter()
            .map(|(point, reading)| {
                let mut reading = reading.clone();
                if self.status_homes.contains_key(&point.1) {
                    let most = largest
                        .entry(reading.limit.resets_at)
                        .or_insert(reading.limit.used);
                    *most = (*most).max(reading.limit.used);
                    reading.limit.used = *most;
                }
                (point, reading)
            })
            .collect()
    }

    /// The account of a session as the events give it: that of the first report on its start that
    /// states one, else that of the last placement decided for it at the level `enforce` that
    /// names one (the module doc). The profile is the reader's, and is not looked at here.
    fn account_of(&self, session: SessionId) -> Option<&AccountRef> {
        self.reports
            .get(&session)
            .and_then(|reports| reports.values().next())
            .or_else(|| {
                self.placements
                    .get(&session)
                    .and_then(|placements| placements.values().next_back())
            })
    }

    /// Files the readings of the limits of a reading of a status under the account of its
    /// session, where the projection knows that account.
    fn file_status(&mut self, session: SessionId, point: Point) {
        let Some(account) = self.account_of(session).cloned() else {
            return;
        };
        let Some(status) = self
            .statuses
            .get(&session)
            .and_then(|statuses| statuses.get(&point))
        else {
            return;
        };
        for (key, reading) in status.filed(&account) {
            self.file(point, key, reading);
        }
    }

    /// Files one reading of a window at a point.
    fn file(&mut self, point: Point, key: WindowKey, reading: Reading) {
        self.readings
            .entry(key.clone())
            .or_default()
            .insert(point, reading);
        self.homes.entry(point.1).or_default().push((key, point));
    }

    /// Takes the readings that the event of an id gave out of the readings of the windows.
    fn unfile(&mut self, id: Uuid) {
        for (key, point) in self.homes.remove(&id).unwrap_or_default() {
            if let Some(readings) = self.readings.get_mut(&key) {
                readings.remove(&point);
                if readings.is_empty() {
                    self.readings.remove(&key);
                }
            }
        }
    }

    /// Files the readings of the statuses of a session again, under the account that it has now.
    fn refile(&mut self, session: SessionId) {
        let points: Vec<Point> = self
            .statuses
            .get(&session)
            .map(|statuses| statuses.keys().copied().collect())
            .unwrap_or_default();
        for point in points {
            self.unfile(point.1);
            self.file_status(session, point);
        }
    }

    /// Takes back what the event of an id gave, where the projection holds it.
    fn take_back(&mut self, id: Uuid) {
        self.unfile(id);
        if let Some((session, point)) = self.status_homes.remove(&id)
            && let Some(statuses) = self.statuses.get_mut(&session)
        {
            statuses.remove(&point);
            if statuses.is_empty() {
                self.statuses.remove(&session);
            }
        }
        if let Some((session, point)) = self.placement_homes.remove(&id) {
            let before = self.account_of(session).cloned();
            if let Some(placements) = self.placements.get_mut(&session) {
                placements.remove(&point);
                if placements.is_empty() {
                    self.placements.remove(&session);
                }
            }
            if self.account_of(session) != before.as_ref() {
                self.refile(session);
            }
        }
        if let Some((session, place)) = self.report_homes.remove(&id) {
            let before = self.account_of(session).cloned();
            if let Some(reports) = self.reports.get_mut(&session) {
                reports.remove(&place);
                if reports.is_empty() {
                    self.reports.remove(&session);
                }
            }
            if self.account_of(session) != before.as_ref() {
                self.refile(session);
            }
        }
    }
}

impl StatusLimits {
    /// The readings of the windows of the status, as readings of the account `account`, each by
    /// the key of its window.
    fn filed(&self, account: &AccountRef) -> Vec<(WindowKey, Reading)> {
        self.limits
            .iter()
            .map(|read| {
                (
                    (text(account), read.window.clone()),
                    Reading {
                        limit: read.of(account.clone()),
                        source: self.source.clone(),
                    },
                )
            })
            .collect()
    }
}

/// The readings of the windows as a reader with its [`Known`] sees them: the readings filed under
/// an account, and the readings of statuses that wait for one and that the map of profiles names.
/// A reading of a status is in one of the two: a session that waits has none filed.
struct Mapped<'a> {
    /// The readings filed under an account, by window.
    filed: &'a BTreeMap<WindowKey, BTreeMap<Point, Reading>>,
    /// The readings of statuses that the map of profiles names, by window.
    waiting: BTreeMap<WindowKey, BTreeMap<Point, Reading>>,
}

impl Mapped<'_> {
    /// Every window with its readings, the readings of one window together, those of the two
    /// parts in the order of their points.
    fn all(&self) -> impl Iterator<Item = (&WindowKey, &BTreeMap<Point, Reading>)> {
        self.filed.iter().chain(self.waiting.iter())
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
        3
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let id = stored.event.id();
        let point = (event.at, id);
        match &event.data {
            Data::AccountLimitObserved(limit) => {
                let key = (text(&limit.account), limit.window.clone());
                let reading = Reading {
                    limit: limit.clone(),
                    source: rank(&event.source),
                };
                self.file(point, key, reading);
            }
            Data::SessionStatusRead(status) => {
                let Some(session) = event.session else {
                    return;
                };
                if status.limits.is_empty() {
                    return;
                }
                self.statuses.entry(session).or_default().insert(
                    point,
                    StatusLimits {
                        limits: status.limits.clone(),
                        source: rank(&event.source),
                        profile: status.profile.clone(),
                    },
                );
                self.status_homes.insert(id, (session, point));
                self.file_status(session, point);
            }
            Data::SessionReported(report) => {
                let (
                    Some(session),
                    ReportOn::Started {
                        account: Some(account),
                        ..
                    },
                ) = (event.session, &report.on)
                else {
                    return;
                };
                let before = self.account_of(session).cloned();
                let place = precedence(&event.source, event.at, id);
                self.reports
                    .entry(session)
                    .or_default()
                    .insert(place.clone(), account.clone());
                self.report_homes.insert(id, (session, place));
                if self.account_of(session) != before.as_ref() {
                    self.refile(session);
                }
            }
            Data::PlacementDecided(decided) => {
                let (Some(session), Level::Enforce, Some(account)) =
                    (event.session, decided.level, &decided.placement.account)
                else {
                    return;
                };
                let before = self.account_of(session).cloned();
                self.placements
                    .entry(session)
                    .or_default()
                    .insert(point, account.clone());
                self.placement_homes.insert(id, (session, point));
                if self.account_of(session) != before.as_ref() {
                    self.refile(session);
                }
            }
            _ => {}
        }
    }

    fn replace(&mut self, stored: &Stored) -> bool {
        self.take_back(stored.event.id());
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        self.readings.clear();
        self.homes.clear();
        self.statuses.clear();
        self.status_homes.clear();
        self.reports.clear();
        self.report_homes.clear();
        self.placements.clear();
        self.placement_homes.clear();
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

    /// The id of the start of a session of the tests of statuses, by the number of the session.
    fn start_of(number: u8) -> EventId {
        EventId::new(at(0), random(6, number))
    }

    /// A session of the tests of statuses, by its number.
    fn session(number: u8) -> SessionId {
        SessionId::new(at(0), random(5, number))
    }

    impl Log {
        /// An event of a session at a time, from a source, with a made id or the id given.
        fn of_session(
            &mut self,
            millis: u64,
            number: u8,
            source: Source,
            id: Option<EventId>,
            data: Data,
        ) -> Uuid {
            self.made += 1;
            let when = at(millis);
            let event = Event::new(EventFields {
                id: id.unwrap_or_else(|| EventId::new(when, random(7, self.made))),
                at: when,
                node: NodeId::new(when, random(4, 1)),
                source,
                run: Some(hive_core::id::RunId::new(at(0), random(2, 1))),
                agent: Some(hive_core::id::AgentId::new(at(0), random(3, 1))),
                session: Some(session(number)),
                turn: None,
                actor: None,
                data,
            })
            .expect("an event of a session keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            Uuid::from_bytes(*event.id.as_bytes())
        }

        /// A reading of the status of a session from its status line, of some windows, in the
        /// shape that the adapter of the status line writes, with invented values.
        fn status(
            &mut self,
            millis: u64,
            number: u8,
            windows: &[(&LimitWindow, u32, Option<u64>)],
        ) -> Uuid {
            self.status_of(millis, number, windows, None)
        }

        /// A reading of the status of a session, as [`Log::status`], that names the profile
        /// `profile`.
        fn status_of(
            &mut self,
            millis: u64,
            number: u8,
            windows: &[(&LimitWindow, u32, Option<u64>)],
            profile: Option<ProfileKey>,
        ) -> Uuid {
            let read = hive_core::event::session::StatusRead {
                harness_version: None,
                model: None,
                effort: None,
                harness_cost: None,
                context: None,
                context_window: None,
                limits: windows
                    .iter()
                    .map(|(window, used, reset)| LimitReading {
                        window: (*window).clone(),
                        used: share(*used),
                        resets_at: reset.map(at),
                    })
                    .collect(),
                cache: None,
                profile,
            };
            self.of_session(
                millis,
                number,
                Source::StatusLine,
                None,
                Data::SessionStatusRead(read),
            )
        }

        /// A report by a source on the start of a session that states an account, or none.
        fn report(
            &mut self,
            millis: u64,
            number: u8,
            source: Source,
            account: Option<AccountRef>,
        ) -> Uuid {
            let about = start_of(number);
            let id = EventId::reported(&hive_core::event::ReportKey {
                about,
                kind: hive_core::event::KindName::of::<hive_core::event::session::Reported>(),
                source: source.clone(),
            });
            let data = hive_core::event::session::Reported {
                about,
                on: ReportOn::Started {
                    model: None,
                    effort: None,
                    account,
                    derived_from: None,
                },
            };
            self.of_session(millis, number, source, Some(id), data.into())
        }
    }

    impl Log {
        /// A placement that Hive decided for a session at the level `level`, naming the account
        /// `account` or none, with invented values for the rest of the choice.
        fn placed(
            &mut self,
            millis: u64,
            number: u8,
            level: Level,
            account: Option<AccountRef>,
        ) -> Uuid {
            self.placed_as(None, millis, number, level, account)
        }

        /// A placement, as [`Log::placed`], under the id `id` where it is given.
        fn placed_as(
            &mut self,
            id: Option<EventId>,
            millis: u64,
            number: u8,
            level: Level,
            account: Option<AccountRef>,
        ) -> Uuid {
            use hive_core::event::placement::{Chosen, Decided};
            use hive_core::placement::{AccountSource, DialSetting, Reason, Tier, TierSource};
            let source = account.as_ref().map(|_| AccountSource::Kept {});
            let placement = Chosen {
                harness: "claude-code".parse().expect("a name"),
                node: NodeId::new(at(0), random(4, 1)),
                workspace: hive_core::id::WorkspaceId::new(at(0), random(8, 1)),
                tier: Tier::Deep,
                model: DialSetting::from_reported("model-of-the-tests").expect("a model"),
                effort: None,
                account,
                reason: Reason {
                    harness: None,
                    tier: TierSource::Rule {
                        rule: "reviewers".parse().expect("a name"),
                        project: None,
                    },
                    downgraded_from: None,
                    account: source,
                    node: None,
                    workspace: None,
                },
            };
            self.of_session(
                millis,
                number,
                Source::Hive,
                id,
                Data::PlacementDecided(Decided { placement, level }),
            )
        }
    }

    /// The key of a profile of the tests, by its number.
    fn profile(number: u8) -> ProfileKey {
        ProfileKey::try_from(format!("{number:02x}").repeat(8)).expect("a key")
    }

    /// The account of a reading of a status, in its order: the first report on the start of the
    /// session that states one; else the last placement decided at the level `enforce` that names
    /// one; else the profile that the reading names, by the map that the reader gives.
    #[test]
    fn the_account_of_a_status_is_the_report_s_else_the_placement_s_else_the_profile_s() {
        let five = LimitWindow::FiveHour {};
        let (a, b, c, d) = (by_print('a'), by_print('b'), by_print('c'), by_print('d'));
        let map = [(profile(1), c.clone()), (profile(2), d.clone())];
        let known = Known {
            accounts: &[],
            profiles: &map,
        };
        let mut log = Log::default();
        // Session 1 names profile 1 alone; session 2 has a placement and names profile 2; session
        // 3 has a report, a placement and profile 2; session 4 names a profile that the map does
        // not hold.
        log.status_of(0, 1, &[(&five, 100_000, Some(5 * HOUR))], Some(profile(1)));
        log.status_of(
            MINUTE,
            2,
            &[(&five, 200_000, Some(5 * HOUR))],
            Some(profile(2)),
        );
        log.placed(0, 2, Level::Enforce, Some(b.clone()));
        log.status_of(
            2 * MINUTE,
            3,
            &[(&five, 300_000, Some(5 * HOUR))],
            Some(profile(2)),
        );
        log.placed(0, 3, Level::Enforce, Some(b.clone()));
        log.report(0, 3, Source::Hook, Some(a.clone()));
        log.status_of(
            3 * MINUTE,
            4,
            &[(&five, 400_000, Some(5 * HOUR))],
            Some(profile(9)),
        );
        let limits = log.limits();
        assert_eq!(
            limits.accounts_known(known),
            [a.clone(), b.clone(), c.clone()],
            "the report's, the placement's and the profile's: Limits::account_of and Limits::mapped in crates/hive-store/src/projections/limits/mod.rs"
        );
        let used = |account: &AccountRef| -> Vec<Share> {
            limits
                .of_known(account, known, at(10 * MINUTE))
                .iter()
                .map(|state| state.limit.used)
                .collect()
        };
        assert_eq!(
            used(&a),
            [share(300_000)],
            "the report stands over the placement and the profile"
        );
        assert_eq!(
            used(&b),
            [share(200_000)],
            "the placement stands over the profile"
        );
        assert_eq!(
            used(&c),
            [share(100_000)],
            "the profile, where nothing else names the account"
        );
        assert!(
            used(&d).is_empty(),
            "the profile of a session with an account counts nothing"
        );
        assert_eq!(
            limits.accounts(&[]),
            [a.clone(), b.clone()],
            "without the map the reading of a profile waits"
        );
        let readings = limits.readings_known(&c, known, &five);
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].1.limit.account, c);
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// A placement at another level than `enforce`, or one that names no account, gives the
    /// session no account; of two placements at `enforce` the later stands.
    #[test]
    fn only_a_placement_that_hive_enforced_and_that_names_an_account_gives_one() {
        let five = LimitWindow::FiveHour {};
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.status(0, 1, &[(&five, 100_000, Some(5 * HOUR))]);
        log.placed(0, 1, Level::Shadow, Some(a.clone()));
        log.placed(0, 1, Level::Advise, Some(a.clone()));
        log.placed(MINUTE, 1, Level::Enforce, None);
        assert!(log.limits().accounts(&[]).is_empty(), "the reading waits");
        log.placed(2 * MINUTE, 1, Level::Enforce, Some(a.clone()));
        log.placed(3 * MINUTE, 1, Level::Enforce, Some(b.clone()));
        assert_eq!(
            log.limits().accounts(&[]),
            [b],
            "the last placement at enforce that names an account"
        );
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// A reading of a session that nothing gives an account waits; it reads as the account of its
    /// profile once the map names the profile, and it moves to the account of a placement or a
    /// report that comes later, and back where that event is taken back.
    #[test]
    fn a_reading_that_waits_moves_when_the_map_or_an_event_names_its_account() {
        let five = LimitWindow::FiveHour {};
        let (a, b, c) = (by_print('a'), by_print('b'), by_print('c'));
        let mut log = Log::default();
        log.status_of(0, 1, &[(&five, 100_000, Some(5 * HOUR))], Some(profile(1)));
        let limits = log.limits();
        assert!(
            limits.accounts_known(Known::default()).is_empty(),
            "no map: it waits"
        );
        let map = [(profile(1), c.clone())];
        let known = Known {
            accounts: &[],
            profiles: &map,
        };
        assert_eq!(
            limits.accounts_known(known),
            core::slice::from_ref(&c),
            "the map names the profile: the same projection reads it as that account"
        );
        let placed = log.placed(MINUTE, 1, Level::Enforce, Some(b.clone()));
        let mut limits = log.limits();
        assert_eq!(limits.accounts_known(known), core::slice::from_ref(&b));
        assert!(limits.of_known(&c, known, at(MINUTE)).is_empty());
        // The placement again, at another level: the reading reads as the profile's again.
        let mut again = Log::default();
        let id = EventId::try_from(placed.to_string()).expect("the id of an event");
        again.placed_as(Some(id), MINUTE, 1, Level::Shadow, Some(b.clone()));
        let mut store = store();
        store
            .append(again.texts.clone())
            .expect("the store in memory appends");
        let stored = store
            .reader()
            .get(placed)
            .expect("the store in memory reads")
            .expect("the placement");
        assert!(limits.replace(&stored));
        assert_eq!(limits.accounts_known(known), core::slice::from_ref(&c));
        log.report(2 * MINUTE, 1, Source::Hook, Some(a.clone()));
        assert_eq!(log.limits().accounts_known(known), [a]);
        check_order_of_arrival(
            store_of_the_tests,
            Limits::default,
            Limits::clone,
            &log.texts,
        );
    }

    /// The store of the tests, as the suite of the order of arrival takes it.
    fn store_of_the_tests() -> MemoryStore {
        store()
    }

    #[test]
    fn a_reading_of_a_status_is_a_reading_of_the_account_of_its_session() {
        let (five, week) = (LimitWindow::FiveHour {}, LimitWindow::Weekly {});
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.status(
            0,
            1,
            &[(&five, 100_000, Some(5 * HOUR)), (&week, 300_000, None)],
        );
        assert!(
            log.limits().accounts(&[]).is_empty(),
            "a reading of a session whose account no report states waits"
        );
        // A report of the launch stream that states no account, then one of the telemetry and one
        // of a hook, which stands before it by the order of sources whatever their times. A source
        // reports once on one start.
        log.report(MINUTE, 1, Source::LaunchStream, None);
        log.report(2 * MINUTE, 1, Source::Telemetry, Some(b.clone()));
        log.report(3 * MINUTE, 1, Source::Hook, Some(a.clone()));
        let limits = log.limits();
        assert_eq!(
            limits.accounts(&[]),
            core::slice::from_ref(&a),
            "the account of the first report on the start that states one: Limits::account_of in crates/hive-store/src/projections/limits/mod.rs"
        );
        let mut status_line = limit(&a, &five, 100_000, Some(5 * HOUR));
        assert_eq!(
            limits.of(&a, &[], at(10 * MINUTE)),
            [
                standing(status_line.clone(), 0, 100_000),
                standing(limit(&a, &week, 300_000, None), 0, 300_000),
            ],
            "each window that the status names, as read at its time"
        );
        // A reading of a second session of the account: the readings of the two, of one source,
        // give a rate, 50,000 parts in twenty minutes.
        log.report(0, 2, Source::Hook, Some(a.clone()));
        log.status(20 * MINUTE, 2, &[(&five, 150_000, Some(5 * HOUR))]);
        status_line.used = share(150_000);
        assert_eq!(
            log.limits().of(&a, &[], at(20 * MINUTE))[0],
            LimitState {
                burn_per_hour: Some(share(150_000)),
                ..standing(status_line, 20 * MINUTE, 150_000)
            }
        );
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    #[test]
    fn a_share_of_a_status_only_grows_until_its_reset() {
        let five = LimitWindow::FiveHour {};
        let a = by_print('a');
        let mut log = Log::default();
        log.report(0, 1, Source::Hook, Some(a.clone()));
        log.report(0, 2, Source::Hook, Some(a.clone()));
        log.status(10 * MINUTE, 1, &[(&five, 300_000, Some(5 * HOUR))]);
        // The second session waited, and reports the share of its last answer at a later time.
        log.status(20 * MINUTE, 2, &[(&five, 200_000, Some(5 * HOUR))]);
        let state = log.limits().of(&a, &[], at(20 * MINUTE))[0].clone();
        assert_eq!(
            (state.read_at, state.used_now, state.limit.used),
            (at(20 * MINUTE), share(300_000), share(300_000)),
            "of two readings of one reset time the larger share is the later state: Limits::grown in crates/hive-store/src/projections/limits/mod.rs"
        );
        // After the reset the window starts again from what is read.
        log.status(5 * HOUR + MINUTE, 2, &[(&five, 20_000, Some(10 * HOUR))]);
        let state = log.limits().of(&a, &[], at(5 * HOUR + MINUTE))[0].clone();
        assert_eq!(state.used_now, share(20_000));
        // An observed limit of the account is no reading of a status, and keeps its share.
        log.reading(
            5 * HOUR + 2 * MINUTE,
            "telemetry",
            limit(&a, &five, 10_000, Some(10 * HOUR)),
        );
        let state = log.limits().of(&a, &[], at(5 * HOUR + 2 * MINUTE))[0].clone();
        assert_eq!(state.used_now, share(10_000));
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    #[test]
    fn a_report_that_comes_again_moves_the_readings_of_its_session() {
        let five = LimitWindow::FiveHour {};
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.status(0, 1, &[(&five, 100_000, Some(5 * HOUR))]);
        let id = log.report(MINUTE, 1, Source::Hook, Some(a.clone()));
        let mut limits = log.limits();
        assert_eq!(limits.accounts(&[]), core::slice::from_ref(&a));
        // The same report again, of another account.
        let mut again = Log::default();
        again.report(MINUTE, 1, Source::Hook, Some(b.clone()));
        let mut store = store();
        store
            .append(again.texts.clone())
            .expect("the store in memory appends");
        let stored = store
            .reader()
            .get(id)
            .expect("the store in memory reads")
            .expect("the report");
        assert!(limits.replace(&stored));
        assert_eq!(
            limits.accounts(&[]),
            [b],
            "the readings of the session move to the account that the report states now"
        );
        assert!(limits.of(&a, &[], at(MINUTE)).is_empty());
    }
}
