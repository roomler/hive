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
//!    then by id, as for a session that Hive launched, whose reports name no account. A decision is
//!    for the session where its agent is the one that the start of the session names, as the tree
//!    takes it; one for another agent, such as a worker that the session hosts, or in a session
//!    whose start has not come, gives the session no account;
//! 3. else the account of the profile whose key the reading names (`StatusRead::profile`), by the
//!    map from the key of a profile to its account that the reader gives ([`Known`]): the daemon
//!    derives it from the person's accounts file (B11, B14). The map is applied when the projection
//!    is read, as the list of accounts is, so a reading taken before the file named its profile
//!    reads as that account's once the file does.
//!
//! The readings of a session that has none of the three wait, and a report, a placement or a start
//! that comes later moves them to the account it gives. A session waits for nothing else: a reading
//! after its end reads the account as well as one before it. A harness learns the
//! limits from the answers that its session got, so a session that waits may report an old share
//! at a new time; until its window resets a share only grows, so of the readings of statuses of
//! one window of an account with one reset time, each is read with the largest share of those at
//! or before its point (`Limits::grown`).
//!
//! A group of runs that folds takes the starts, the reports, the placements and the readings of the
//! statuses of its sessions ([`Parted`]), and the windows of the accounts stay, as the world does
//! (`docs/concepts/storage.md`, retention): a reading of a status stays filed under the account of
//! its session, and one of a session that waits for an account waits with the world, under the
//! profile that it names. One that names no profile is read by no map, and leaves with its
//! session: the log brings it back with the session.
//!
//! A window keeps only the readings that its answers read, so that it grows with time and not with
//! the log: those within its span ([`span`]), two of its lengths, behind the newest reading of the
//! window, of any account. That holds the latest period of its reset, the period before it, from
//! which the first reading of the latest takes the reset in force before it, and the hour of
//! samples behind the newest that the burn rate reads. A reading past the span leaves the window,
//! and its home with it. The span is measured from the point of the newest reading and never from
//! a clock, and from the newest of the window whatever account it reads, so that a reading that
//! moves to another account with its session neither moves the span nor brings back a reading that
//! the span let go: what a window keeps depends only on the set of events, and a reading that
//! comes past the span is not kept. So the window of an account whose readings all lie past the
//! span leaves too: its reset has come, and its next reading starts it again. An event that
//! comes again in place of the one that gave the newest reading of a window, and gives none as
//! new, would move the span back over readings that it let go, so the projection is then rebuilt.
//! The readings that wait with the world keep the span, and so do the readings of a status of a
//! session that stands as a map of profiles reads them.
//!
//! The span may let go of the one reading that said when an account's window resets, where the
//! later readings of its source name no reset (the decision T107). A window of a known length then
//! counts as reset once the answer is more than one length after the latest reading of the
//! account ([`burn::used_now`]), as a period lasts at most one length. A window whose length Hive
//! does not know keeps past its span, of each account and source, the newest reading that gives a
//! reset time ([`pins`]): at most one for each account, window and source that this build names,
//! and one for each account and window that every source it has no name for shares (the decision
//! T118), so that what it keeps does not grow with the names of sources that the log carries. It
//! keeps it only where the account of the reading no longer moves, so of a session that stands it
//! is read from the session's readings of statuses ([`Limits::mapped`]), and the session's own is
//! kept once it folds. An event that comes again in place of one that gave such a reading, and gives it no
//! more, would leave the window without the one that it kept before, so the projection is then
//! rebuilt.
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
use hive_core::id::{AgentId, ProfileKey, SessionId};
use hive_core::placement::AccountRef;
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use self::burn::Sample;
use crate::contract::{Projection, Reads, Stored};
use crate::log::fold::{Group, Key, Parted};
use crate::projections::cost::lines::listed;
use crate::projections::cost::report::{Precedence, precedence, rank};
use crate::projections::cost::{Kept, Point};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "account.limit_observed",
    "session.status_read",
    "session.started",
    "session.met",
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
    /// Whether it is a reading of a status, which is read with the largest share before it
    /// (`Limits::grown`).
    pub of_status: bool,
}

/// What a window holds of the world: how many readings, and the times of the earliest and the
/// newest of them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Held {
    /// The window.
    pub window: LimitWindow,
    /// How many readings it holds.
    pub readings: usize,
    /// The time of the earliest of them.
    pub earliest: Timestamp,
    /// The time of the newest of them.
    pub newest: Timestamp,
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

/// The projection as one [`Known`] names its accounts ([`Limits::seen`]).
///
/// To name them it walks the readings of the statuses of every session once, when it is made. What it is
/// asked after that walks none of them again, however many accounts and windows it is asked about. So a
/// reader that holds others up, as one under a lock does, makes one and asks it everything.
#[derive(Debug)]
pub struct Seen<'a> {
    limits: &'a Limits,
    mapped: Mapped<'a>,
    accounts: &'a [Account],
}

impl Seen<'_> {
    /// The windows of an account at `at`, by window.
    pub fn of(&self, account: &AccountRef, at: Timestamp) -> Vec<LimitState> {
        let filed = Limits::of_account_in(&self.mapped, account, self.accounts);
        let windows: BTreeSet<&LimitWindow> =
            filed.into_iter().map(|((_, window), _)| window).collect();
        let state = |window| (self.limits).state(&self.mapped, account, self.accounts, window, at);
        windows.into_iter().filter_map(state).collect()
    }

    /// The readings of one window of an account, by their point.
    pub fn readings(&self, account: &AccountRef, window: &LimitWindow) -> Vec<(Point, Reading)> {
        Limits::readings_in(&self.mapped, account, self.accounts, window)
            .into_iter()
            .map(|(point, reading)| (point, reading.clone()))
            .collect()
    }
}

/// A reading of a window by the status of a session that folded while it waited for an account,
/// as it waits with the world for the map of profiles to name its account.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Waits {
    /// The reading of the window.
    read: LimitReading,
    /// The source of the reading of the status, by its place in the order of sources and its
    /// name.
    source: (u8, String),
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

/// Where a start of a session stands among its starts, the first of which stands: a start before a
/// meeting (`session.met`), whatever their times, and of two of one sort the earlier, as the tree
/// takes them.
type Start = (bool, Point);

/// The projection of limits.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Limits {
    /// The readings of a window of an account within its span, by its window and its point.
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
    /// The agent that each start of a session names, by which a decision is the session's own.
    starts: BTreeMap<SessionId, BTreeMap<Start, AgentId>>,
    /// The session and the place of each start, by its id.
    start_homes: BTreeMap<Uuid, (SessionId, Start)>,
    /// The account that each placement decided at the level `enforce` names, with the agent that it
    /// is for, by the session and the point of the decision.
    placements: BTreeMap<SessionId, BTreeMap<Point, (AgentId, AccountRef)>>,
    /// The session and the point of each such placement, by its id.
    placement_homes: BTreeMap<Uuid, (SessionId, Point)>,
    /// The readings of the statuses of sessions that folded while they waited for an account, by
    /// the profile that they name, their window and their point, each window within its span:
    /// readings of the windows of the world, which the map of profiles may name. A reading of a
    /// session that comes back leaves it.
    waiting: BTreeMap<ProfileKey, BTreeMap<LimitWindow, BTreeMap<Point, Waits>>>,
    /// The time of the newest reading of each window, of any account and of a session with no
    /// account as well, from which the span of the window is measured.
    newest: BTreeMap<LimitWindow, Timestamp>,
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
        self.seen(known).of(account, at)
    }

    /// The projection as `known` names its accounts, for a reader that asks about several accounts or
    /// windows at once ([`Seen`]).
    pub fn seen<'a>(&'a self, known: Known<'a>) -> Seen<'a> {
        Seen {
            limits: self,
            mapped: self.mapped(known),
            accounts: known.accounts,
        }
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
        self.seen(known).readings(account, window)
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
    /// that it names where `known` maps that profile. Of the readings that wait with the world, it
    /// reads those of the profiles that `known` maps, and no other.
    fn mapped(&self, known: Known<'_>) -> Mapped<'_> {
        let mut waiting: BTreeMap<WindowKey, BTreeMap<Point, Reading>> = BTreeMap::new();
        // Of the readings of statuses of sessions that stand, past the span, those that the
        // window would keep once its session folds ([`pins`]): of each window of an account
        // whose length is not known and each pin ([`pin_of`]), the newest that gives a reset
        // time, by the greatest point.
        let mut pinned: BTreeMap<(WindowKey, u8), (Point, Reading)> = BTreeMap::new();
        for (session, statuses) in &self.statuses {
            let filed = self.account_of(*session);
            if filed.is_none() && known.profiles.is_empty() {
                continue;
            }
            for (point, status) in statuses {
                let Some(account) =
                    filed.or_else(|| status.profile.as_ref().and_then(|key| known.profile(key)))
                else {
                    continue;
                };
                for read in &status.limits {
                    if self.keeps(&read.window, point.0) {
                        if filed.is_none() {
                            let (key, reading) = status.reading(account, read);
                            waiting.entry(key).or_default().insert(*point, reading);
                        }
                    } else if length(&read.window).is_none() && read.resets_at.is_some() {
                        let (key, reading) = status.reading(account, read);
                        let newest = pinned
                            .entry((key, pin_of(&reading.source)))
                            .or_insert((*point, reading.clone()));
                        if newest.0 < *point {
                            *newest = (*point, reading);
                        }
                    }
                }
            }
        }
        for ((key, _), (point, reading)) in pinned {
            waiting.entry(key).or_default().insert(point, reading);
        }
        if !known.profiles.is_empty() {
            let mut named: BTreeSet<&ProfileKey> = BTreeSet::new();
            for (profile, account) in known.profiles {
                if !named.insert(profile) {
                    continue;
                }
                for (window, readings) in self.waiting.get(profile).into_iter().flatten() {
                    let filed = waiting.entry((text(account), window.clone())).or_default();
                    for (point, waits) in readings {
                        filed.insert(*point, waits.filed(account));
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
        let length = length(window);
        Some(LimitState {
            limit: latest.limit.clone(),
            read_at: point.0,
            used_now: burn::used_now(&samples, length, at)?,
            burn_per_hour,
            used_up_at: burn::used_up_at(&samples, burn_per_hour, length, at),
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
                if reading.of_status {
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
    /// states one, else that of the last placement decided for its own agent at the level `enforce`
    /// that names one (the module doc). The profile is the reader's, and is not looked at here.
    fn account_of(&self, session: SessionId) -> Option<&AccountRef> {
        self.reports
            .get(&session)
            .and_then(|reports| reports.values().next())
            .or_else(|| {
                let own = self.starts.get(&session)?.values().next()?;
                self.placements
                    .get(&session)?
                    .values()
                    .rev()
                    .find(|(agent, _)| agent == own)
                    .map(|(_, account)| account)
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
            self.file(point, key, reading, false);
        }
    }

    /// Files one reading of a window at a point, once, where it lies within the span of the window
    /// or the window keeps it past the span ([`pins`]). A reading is `fixed` where its account no
    /// longer moves: every reading but one of a status of a session that stands.
    fn file(&mut self, point: Point, key: WindowKey, reading: Reading, fixed: bool) {
        let pin = fixed && length(&key.1).is_none() && reading.limit.resets_at.is_some();
        if !pin && !self.keeps(&key.1, point.0) {
            return;
        }
        self.readings
            .entry(key.clone())
            .or_default()
            .insert(point, reading);
        let homes = self.homes.entry(point.1).or_default();
        if !homes.contains(&(key.clone(), point)) {
            homes.push((key.clone(), point));
        }
        if pin {
            self.prune(&key);
        }
    }

    /// Lets the readings of the window of an account go that lie past its span and that it does
    /// not keep past it ([`pins`]), each with its home.
    fn prune(&mut self, key: &WindowKey) {
        let Some(newest) = self.newest.get(&key.1).copied() else {
            return;
        };
        let status_homes = &self.status_homes;
        let Some(readings) = self.readings.get_mut(key) else {
            return;
        };
        let gone = past(&key.1, newest, readings, |point| {
            !status_homes.contains_key(&point.1)
        });
        if readings.is_empty() {
            self.readings.remove(key);
        }
        for point in gone {
            self.unhome(key, point);
        }
    }

    /// The readings that the event of an id gave and that a window keeps past its span, or would
    /// once the span passes them ([`pins`]), by the key of the window.
    fn pinned(&self, id: Uuid) -> BTreeSet<(WindowKey, Point)> {
        self.homes
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|(key, point)| {
                self.readings.get(key).is_some_and(|readings| {
                    pins(&key.1, readings, |at| {
                        !self.status_homes.contains_key(&at.1)
                    })
                    .contains(point)
                })
            })
            .cloned()
            .collect()
    }

    /// Whether a reading of a window at a time lies within the span of the window behind its
    /// newest reading.
    fn keeps(&self, window: &LimitWindow, at: Timestamp) -> bool {
        self.newest
            .get(window)
            .is_none_or(|newest| within(window, *newest, at))
    }

    /// Takes a reading of a window at a time into the newest of the window, and where it is the
    /// newest, lets the readings go that then lie past the span, of every account and of those
    /// that wait, each with its home.
    fn reach(&mut self, window: &LimitWindow, at: Timestamp) {
        let newest = self.newest.entry(window.clone()).or_insert(at);
        if *newest > at {
            return;
        }
        *newest = at;
        let mut let_go = Vec::new();
        let status_homes = &self.status_homes;
        self.readings.retain(|key, readings| {
            if key.1 == *window {
                let_go.extend(
                    past(window, at, readings, |point| {
                        !status_homes.contains_key(&point.1)
                    })
                    .into_iter()
                    .map(|p| (key.clone(), p)),
                );
            }
            !readings.is_empty()
        });
        for (key, point) in let_go {
            self.unhome(&key, point);
        }
        self.waiting.retain(|_, windows| {
            if let Some(readings) = windows.get_mut(window) {
                past(window, at, readings, |_| true);
                if readings.is_empty() {
                    windows.remove(window);
                }
            }
            !windows.is_empty()
        });
    }

    /// The windows whose newest reading the event of an id gave.
    fn anchors(&self, id: Uuid) -> BTreeSet<LimitWindow> {
        let filed = self
            .homes
            .get(&id)
            .into_iter()
            .flatten()
            .map(|((_, window), point)| (window.clone(), point.0));
        let status = self.status_homes.get(&id).and_then(|(session, point)| {
            let status = self.statuses.get(session)?.get(point)?;
            Some(
                status
                    .limits
                    .iter()
                    .map(|read| (read.window.clone(), point.0)),
            )
        });
        filed
            .chain(status.into_iter().flatten())
            .filter(|(window, at)| self.newest.get(window) == Some(at))
            .map(|(window, _)| window)
            .collect()
    }

    /// Takes the home of a reading of a window at a point, which left the window.
    fn unhome(&mut self, key: &WindowKey, point: Point) {
        if let Some(homes) = self.homes.get_mut(&point.1) {
            homes.retain(|(of, at)| !(of == key && *at == point));
            if homes.is_empty() {
                self.homes.remove(&point.1);
            }
        }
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
        if let Some((session, start)) = self.start_homes.remove(&id) {
            let before = self.account_of(session).cloned();
            if let Some(starts) = self.starts.get_mut(&session) {
                starts.remove(&start);
                if starts.is_empty() {
                    self.starts.remove(&session);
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

impl Limits {
    /// Takes a reading of a status of a session that comes back, which names a profile, out of the
    /// readings that wait with the world.
    fn unwait(&mut self, profile: &ProfileKey, point: Point) {
        if let Some(windows) = self.waiting.get_mut(profile) {
            windows.retain(|_, readings| {
                readings.remove(&point);
                !readings.is_empty()
            });
            if windows.is_empty() {
                self.waiting.remove(profile);
            }
        }
    }

    /// Lets the readings of the statuses of a session that folded while it waited for an account
    /// wait with the world, under the profile that each names, each window within its span. A
    /// reading that names no profile is read by no map, and does not wait.
    fn wait(&mut self, statuses: BTreeMap<Point, StatusLimits>) {
        for (point, status) in statuses {
            let Some(profile) = status.profile else {
                continue;
            };
            let windows = self.waiting.entry(profile.clone()).or_default();
            for read in status.limits {
                let window = read.window.clone();
                let Some(newest) = self.newest.get(&window).copied() else {
                    continue;
                };
                let pin = length(&window).is_none() && read.resets_at.is_some();
                if !pin && !within(&window, newest, point.0) {
                    continue;
                }
                let readings = windows.entry(window.clone()).or_default();
                readings.insert(
                    point,
                    Waits {
                        read,
                        source: status.source.clone(),
                    },
                );
                if pin {
                    // The newest of its pin that gives a reset time stays, so the window is never
                    // left empty.
                    past(&window, newest, readings, |_| true);
                }
            }
            if windows.is_empty() {
                self.waiting.remove(&profile);
            }
        }
    }

    /// Forgets the sessions of a group that folded: the starts, the reports and the placements that
    /// give their account, and their readings of a status, with where each one is. The windows of the
    /// accounts are the world and stay: a reading of a session with an account stays filed under
    /// it, and the readings of a session that waits for an account wait with the world, for the
    /// map of profiles to name them.
    fn forget_sessions(&mut self, sessions: &BTreeSet<SessionId>) {
        for session in sessions {
            let account = self.account_of(*session).cloned();
            for place in self.reports.remove(session).unwrap_or_default().into_keys() {
                self.report_homes.remove(&place.3);
            }
            for start in self.starts.remove(session).unwrap_or_default().into_keys() {
                self.start_homes.remove(&start.1.1);
            }
            for point in self
                .placements
                .remove(session)
                .unwrap_or_default()
                .into_keys()
            {
                self.placement_homes.remove(&point.1);
            }
            let statuses = self.statuses.remove(session).unwrap_or_default();
            for point in statuses.keys() {
                self.status_homes.remove(&point.1);
            }
            let Some(account) = account else {
                self.wait(statuses);
                continue;
            };
            // Its readings no longer move, so a window keeps them past the span as it keeps
            // those of an observed limit ([`pins`]).
            for (point, status) in statuses {
                for (key, reading) in status.filed(&account) {
                    self.file(point, key, reading, true);
                }
            }
        }
    }

    /// How much the projection holds of the sessions that stand: the sessions, and their readings
    /// of a status, starts, reports and placements by their id. The windows are the world, and are not
    /// counted here.
    pub fn kept(&self) -> Kept {
        let sessions: BTreeSet<&SessionId> = self
            .statuses
            .keys()
            .chain(self.reports.keys())
            .chain(self.placements.keys())
            .chain(self.starts.keys())
            .collect();
        Kept {
            sessions: sessions.len(),
            events: self.status_homes.len()
                + self.start_homes.len()
                + self.report_homes.len()
                + self.placement_homes.len(),
            reports: 0,
        }
    }

    /// What the windows hold of the world, those filed under an account and those that wait under
    /// a profile, each window once, in the order of their keys: none holds more than its span.
    pub fn held(&self) -> Vec<Held> {
        let filed = self
            .readings
            .iter()
            .map(|((_, window), readings)| (window, readings.keys().map(|point| point.0)));
        let waiting = self
            .waiting
            .values()
            .flatten()
            .map(|(window, readings)| (window, readings.keys().map(|point| point.0)));
        filed
            .map(|(window, mut times)| held(window, &mut times))
            .chain(waiting.map(|(window, mut times)| held(window, &mut times)))
            .flatten()
            .collect()
    }

    /// Whether a session stands in the projection.
    fn holds_session(&self, session: SessionId) -> bool {
        self.statuses.contains_key(&session)
            || self.reports.contains_key(&session)
            || self.placements.contains_key(&session)
            || self.starts.contains_key(&session)
    }
}

impl StatusLimits {
    /// The readings of the windows of the status, as readings of the account `account`, each by
    /// the key of its window.
    fn filed(&self, account: &AccountRef) -> Vec<(WindowKey, Reading)> {
        self.limits
            .iter()
            .map(|read| self.reading(account, read))
            .collect()
    }

    /// One reading of a window of the status, as a reading of the account `account`, by the key of
    /// its window.
    fn reading(&self, account: &AccountRef, read: &LimitReading) -> (WindowKey, Reading) {
        (
            (text(account), read.window.clone()),
            Reading {
                limit: read.of(account.clone()),
                source: self.source.clone(),
                of_status: true,
            },
        )
    }
}

/// What the pins of a window ([`pins`]) read of a reading that it keeps: its source, and whether it
/// gives a reset time.
trait Pinned {
    /// The source that read it, by its place in the order of sources and its name.
    fn source(&self) -> &(u8, String);
    /// Whether it says when its window resets.
    fn resets(&self) -> bool;
}

impl Pinned for Reading {
    fn source(&self) -> &(u8, String) {
        &self.source
    }

    fn resets(&self) -> bool {
        self.limit.resets_at.is_some()
    }
}

impl Pinned for Waits {
    fn source(&self) -> &(u8, String) {
        &self.source
    }

    fn resets(&self) -> bool {
        self.read.resets_at.is_some()
    }
}

impl Waits {
    /// The reading as a reading of the account `account`.
    fn filed(&self, account: &AccountRef) -> Reading {
        Reading {
            limit: self.read.of(account.clone()),
            source: self.source.clone(),
            of_status: true,
        }
    }
}

/// How far behind its newest reading a window keeps its readings: two of its lengths, ten hours or
/// two weeks, and two weeks for a window that a harness named, whose length Hive does not know.
/// A period of a window ends at its reset, a length after it started, so a reading of the latest
/// period, of the one before it, or of the hour behind the newest is never further behind it.
pub fn span(window: &LimitWindow) -> Duration {
    Duration::from_millis(span_ms(window)).unwrap_or(Duration::ZERO)
}

/// The span of a window in milliseconds.
fn span_ms(window: &LimitWindow) -> u64 {
    2 * match window {
        LimitWindow::FiveHour {} => FIVE_HOURS_MS,
        LimitWindow::Weekly {} | LimitWindow::Reported { .. } => WEEK_MS,
    }
}

/// Whether a reading of a window at `at` lies within its span behind the newest reading at
/// `newest`.
fn within(window: &LimitWindow, newest: Timestamp, at: Timestamp) -> bool {
    newest
        .since(at)
        .is_none_or(|behind| behind.as_millis() <= span_ms(window))
}

/// Takes the readings of a window past its span behind the newest reading at `newest` out of its
/// readings, by point, but those that it keeps past the span ([`pins`]) of the readings that
/// `fixed` takes, and gives their points.
fn past<T: Pinned>(
    window: &LimitWindow,
    newest: Timestamp,
    readings: &mut BTreeMap<Point, T>,
    fixed: impl Fn(&Point) -> bool,
) -> Vec<Point> {
    if readings
        .first_key_value()
        .is_none_or(|(earliest, _)| within(window, newest, earliest.0))
    {
        return Vec::new();
    }
    let kept = pins(window, readings, fixed);
    let past: Vec<Point> = readings
        .keys()
        .take_while(|point| !within(window, newest, point.0))
        .filter(|point| !kept.contains(point))
        .copied()
        .collect();
    for point in &past {
        readings.remove(point);
    }
    past
}

/// The readings that a window of an account keeps past its span, by point: where Hive does not
/// know the length of the window, of each pin ([`pin_of`]) the newest reading that gives a reset
/// time, of those that `fixed` takes, filed by the greatest point so that the order of arrival
/// does not change it. Its reset is the one in force at each later reading of its source that
/// names none, so a window that let it go would read those as used after the reset. A window of a known length
/// keeps none past its span: it counts as reset one length after its latest reading
/// ([`burn::used_now`]). A reading of a status of a session that stands is not `fixed`, as its
/// account may still move, and [`Limits::mapped`] reads its newest instead.
fn pins<T: Pinned>(
    window: &LimitWindow,
    readings: &BTreeMap<Point, T>,
    fixed: impl Fn(&Point) -> bool,
) -> BTreeSet<Point> {
    let mut newest: BTreeMap<u8, Point> = BTreeMap::new();
    if length(window).is_none() {
        for (point, reading) in readings {
            if reading.resets() && fixed(point) {
                newest.insert(pin_of(reading.source()), *point);
            }
        }
    }
    newest.into_values().collect()
}

/// The pin of a window that the readings of a source share ([`pins`]): the place of the source in
/// the order of sources. Each source that this build names has a place of its own, and every source
/// that it has no name for (`Source::Other`) has the one last place, so that their readings share
/// one pin whatever their names, and the pins of a window of an account are at most the places,
/// however many names the log carries (the decision T118). The walk of the burn still reads the
/// samples of the one source of the latest reading by its name, so where the newest reading of
/// such a source that gives a reset time is of another name, a later reading that names none does
/// not take that reset.
fn pin_of(source: &(u8, String)) -> u8 {
    source.0
}

/// What a window holds, from the times of its readings in their order.
fn held(window: &LimitWindow, times: &mut dyn Iterator<Item = Timestamp>) -> Option<Held> {
    let earliest = times.next()?;
    let (readings, newest) = times.fold((1, earliest), |(count, _), at| (count + 1, at));
    Some(Held {
        window: window.clone(),
        readings,
        earliest,
        newest,
    })
}

/// The readings of the windows as a reader with its [`Known`] sees them: the readings filed under
/// an account, and the readings of statuses that wait for one and that the map of profiles names.
/// A reading of a status is in one of the two: a session that waits has none filed.
#[derive(Debug)]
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

impl Parted for Limits {
    /// Forgets the sessions of the group and keeps the windows of the world.
    fn forget(&mut self, group: &Group) {
        self.forget_sessions(&group.sessions);
    }

    /// Whether it holds a session that stands. It keeps nothing by a run, an agent or a harness id
    /// of its own.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Session(session) => self.holds_session(*session),
            _ => false,
        }
    }
}

impl Projection for Limits {
    fn name(&self) -> &'static str {
        "limits"
    }

    fn version(&self) -> u32 {
        5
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
                    of_status: false,
                };
                self.reach(&limit.window, event.at);
                self.file(point, key, reading, true);
            }
            Data::SessionStatusRead(status) => {
                let Some(session) = event.session else {
                    return;
                };
                if status.limits.is_empty() {
                    return;
                }
                for read in &status.limits {
                    self.reach(&read.window, event.at);
                }
                if let Some(profile) = &status.profile {
                    self.unwait(profile, point);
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
            Data::SessionStarted(_) | Data::SessionMet(_) => {
                let (Some(agent), Some(session)) = (event.agent, event.session) else {
                    return;
                };
                let before = self.account_of(session).cloned();
                let start = (matches!(event.data, Data::SessionMet(_)), point);
                self.starts.entry(session).or_default().insert(start, agent);
                self.start_homes.insert(id, (session, start));
                if self.account_of(session) != before.as_ref() {
                    self.refile(session);
                }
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
                let (Some(agent), Some(session), Level::Enforce, Some(account)) = (
                    event.agent,
                    event.session,
                    decided.level,
                    &decided.placement.account,
                ) else {
                    return;
                };
                let before = self.account_of(session).cloned();
                self.placements
                    .entry(session)
                    .or_default()
                    .insert(point, (agent, account.clone()));
                self.placement_homes.insert(id, (session, point));
                if self.account_of(session) != before.as_ref() {
                    self.refile(session);
                }
            }
            _ => {}
        }
    }

    /// Takes the event in place of the earlier one of its id, but where the earlier gave the
    /// newest reading of a window and the event does not: the newest would move back and its span
    /// with it, over readings that the window let go, so the projection is rebuilt. So it is where
    /// the earlier gave a reading that a window keeps past its span and the event does not
    /// ([`pins`]): the one that the window kept before it is gone.
    fn replace(&mut self, stored: &Stored) -> bool {
        let id = stored.event.id();
        let anchors = self.anchors(id);
        let pinned = self.pinned(id);
        self.take_back(id);
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        anchors.is_subset(&self.anchors(id)) && pinned.is_subset(&self.pinned(id))
    }

    fn reset(&mut self) {
        self.readings.clear();
        self.homes.clear();
        self.statuses.clear();
        self.status_homes.clear();
        self.reports.clear();
        self.report_homes.clear();
        self.starts.clear();
        self.start_homes.clear();
        self.placements.clear();
        self.placement_homes.clear();
        self.waiting.clear();
        self.newest.clear();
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
        // A reading that names no reset, with no reset in force from a reading before it, counts
        // as fresh only once the answer is more than one length after it (T107), and never where
        // the length of its window is not known.
        let open = limit(&one, &LimitWindow::Weekly {}, 40_000, None);
        log.reading(3 * HOUR, "status_line", open);
        let named = limit(&one, &reported("seven_day_opus"), 50_000, None);
        log.reading(3 * HOUR, "status_line", named);
        let limits = log.limits();
        let used_now = |at: Timestamp| -> Vec<Share> {
            limits
                .of(&one, &[], at)
                .iter()
                .skip(1)
                .map(|state| state.used_now)
                .collect()
        };
        let week = 3 * HOUR + WEEK_MS;
        assert_eq!(used_now(at(week)), [share(40_000), share(50_000)]);
        assert_eq!(used_now(at(week + 1)), [Share::ZERO, share(50_000)]);
        assert_eq!(used_now(Timestamp::MAX), [Share::ZERO, share(50_000)]);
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

    /// The id that the harness gives a session of the tests, by the number of the session: from
    /// the number 100 on, and none below it, where Hive named the session.
    fn harness_id(number: u8) -> Option<ExternalId> {
        (number >= 100)
            .then(|| ExternalId::from_reported(&format!("session-{number}")).expect("an id"))
    }

    /// A session of the tests of statuses, by its number: the one derived from the id that its
    /// harness gives it, or a made one ([`harness_id`]).
    fn session(number: u8) -> SessionId {
        let harness = "claude-code".parse().expect("a name");
        harness_id(number).map_or_else(
            || SessionId::new(at(0), random(5, number)),
            |id| SessionId::derived(&harness, None, &id),
        )
    }

    /// The agent of each session of the tests, for the number 1, or another agent.
    fn agent(number: u8) -> AgentId {
        AgentId::new(at(0), random(3, number))
    }

    impl Log {
        /// An event of a session and of its own agent, as [`Log::of_agent`].
        fn of_session(
            &mut self,
            millis: u64,
            number: u8,
            source: Source,
            id: Option<EventId>,
            data: Data,
        ) -> Uuid {
            self.of_agent(agent(1), millis, number, source, id, data)
        }

        /// The start of a session by its agent, or by the agent given.
        fn started(&mut self, millis: u64, number: u8, agent: AgentId) -> Uuid {
            let data = hive_core::event::session::Started {
                harness: "claude-code".parse().expect("a name"),
                workspace: hive_core::id::WorkspaceId::new(at(0), random(8, 1)),
                harness_id: harness_id(number),
            };
            let id = harness_id(number).map(|harness_id| {
                EventId::derived(&hive_core::event::EventKey {
                    session: session(number),
                    kind: hive_core::event::KindName::of::<hive_core::event::session::Started>(),
                    harness_id,
                })
            });
            self.of_agent(agent, millis, number, Source::Hive, id, data.into())
        }

        /// A meeting of a session that its harness named, which says no start.
        fn met(&mut self, millis: u64, number: u8, agent: AgentId) -> Uuid {
            let data = hive_core::event::session::Met {
                harness: "claude-code".parse().expect("a name"),
                harness_id: harness_id(number).expect("a session that its harness named"),
            };
            self.of_agent(agent, millis, number, Source::Hive, None, data.into())
        }

        /// An event of a session and an agent at a time, from a source, with a made id or the id
        /// given.
        fn of_agent(
            &mut self,
            agent: AgentId,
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
                agent: Some(agent),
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
            self.status_from(millis, number, Source::StatusLine, windows, profile)
        }

        /// A reading of the status of a session, as [`Log::status_of`], from the source `source`.
        fn status_from(
            &mut self,
            millis: u64,
            number: u8,
            source: Source,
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
            self.of_session(millis, number, source, None, Data::SessionStatusRead(read))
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
            self.placed_as(None, agent(1), millis, number, level, account)
        }

        /// A placement, as [`Log::placed`], for the agent `agent` and under the id `id` where it is
        /// given.
        fn placed_as(
            &mut self,
            id: Option<EventId>,
            agent: AgentId,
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
            self.of_agent(
                agent,
                millis,
                number,
                Source::Hive,
                id,
                Data::PlacementDecided(Decided::by_the_router(placement, level)),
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
        log.started(0, 2, agent(1));
        log.placed(0, 2, Level::Enforce, Some(b.clone()));
        log.status_of(
            2 * MINUTE,
            3,
            &[(&five, 300_000, Some(5 * HOUR))],
            Some(profile(2)),
        );
        log.started(0, 3, agent(1));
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
        // One reader that asks about every account gets the same of each.
        let seen = limits.seen(known);
        let each = [&a, &b, &c, &d].map(|account| {
            let states = seen.of(account, at(10 * MINUTE));
            let read = seen.readings(account, &five).len();
            (states.iter().map(|state| state.limit.used).collect(), read)
        });
        let one = |used: u32| (vec![share(used)], 1);
        assert_eq!(
            each,
            [one(300_000), one(200_000), one(100_000), (vec![], 0)]
        );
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
        log.started(0, 1, agent(1));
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

    /// A decision for another agent than the one that the start of the session names, as for a
    /// worker that the session hosts, gives the session no account, whenever it comes: alone, after
    /// the session's own, and in a session with no start. The start that stands says the agent: a
    /// start before a meeting, and of two starts the earlier; and where an event takes the start
    /// back, the readings move again.
    #[test]
    fn a_decision_for_a_hosted_worker_gives_its_host_no_account() {
        let five = LimitWindow::FiveHour {};
        let (own, of_worker) = (by_print('a'), by_print('b'));
        let worker = agent(2);
        let mut log = Log::default();
        let read = [(&five, 100_000, Some(5 * HOUR))];
        // Session 1 has a decision for its worker alone, and session 2 one of its own before it.
        for number in [1, 2] {
            log.started(0, number, agent(1));
            log.status(MINUTE, number, &read);
        }
        log.placed(0, 2, Level::Enforce, Some(own.clone()));
        // Session 3 has no start. Session 104 was met under the agent 2 before its start came.
        log.status(MINUTE, 3, &read);
        log.placed(0, 3, Level::Enforce, Some(own.clone()));
        log.met(0, 104, worker);
        log.started(HOUR, 104, agent(1));
        log.status(MINUTE, 104, &read);
        // Of the two starts of session 5 the earlier names the agent 1.
        log.started(MINUTE, 5, worker);
        log.started(0, 5, agent(1));
        log.status(MINUTE, 5, &read);
        let sessions = [1, 2, 3, 104, 5];
        for number in sessions {
            let of_worker = Some(of_worker.clone());
            log.placed_as(None, worker, 2 * MINUTE, number, Level::Enforce, of_worker);
        }
        let limits = log.limits();
        assert_eq!(
            limits.accounts(&[]),
            core::slice::from_ref(&own),
            "no reading is of the account of a worker: Limits::account_of in crates/hive-store/src/projections/limits/mod.rs"
        );
        for number in sessions {
            let account = (number == 2).then_some(&own);
            assert_eq!(
                limits.account_of(session(number)),
                account,
                "session {number}"
            );
        }
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);

        // The start of a session is taken back, and its readings wait again.
        let mut log = Log::default();
        let start = log.started(0, 1, agent(1));
        log.placed(0, 1, Level::Enforce, Some(own.clone()));
        log.status(MINUTE, 1, &read);
        let mut limits = log.limits();
        assert_eq!(limits.accounts(&[]), [own]);
        limits.take_back(start);
        assert!(limits.accounts(&[]).is_empty(), "the reading waits");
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
        log.started(0, 1, agent(1));
        let placed = log.placed(MINUTE, 1, Level::Enforce, Some(b.clone()));
        let mut limits = log.limits();
        assert_eq!(limits.accounts_known(known), core::slice::from_ref(&b));
        assert!(limits.of_known(&c, known, at(MINUTE)).is_empty());
        // The placement again, at another level: the reading reads as the profile's again.
        let mut again = Log::default();
        let id = EventId::try_from(placed.to_string()).expect("the id of an event");
        again.placed_as(
            Some(id),
            agent(1),
            MINUTE,
            1,
            Level::Shadow,
            Some(b.clone()),
        );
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

    /// A fold forgets the sessions of its group, with their reports, placements and readings of a
    /// status, and keeps the windows of the world: every reading of a window answers as before,
    /// those of a session that waits for an account included, and a session that comes back makes
    /// the projection what it would be had it never folded.
    #[test]
    fn a_fold_forgets_the_sessions_and_keeps_the_windows_of_the_world() {
        let five = LimitWindow::FiveHour {};
        let (a, b, c) = (by_print('a'), by_print('b'), by_print('c'));
        let map = [(profile(1), c.clone())];
        let known = Known {
            accounts: &[],
            profiles: &map,
        };
        let mut log = Log::default();
        log.reading(0, "telemetry", limit(&a, &five, 100_000, Some(5 * HOUR)));
        let observed = log.texts.len();
        // Session 1 reports account a, and its second reading names an older, smaller share;
        // session 2 is placed on b; session 3 waits for an account, under profile 1.
        log.report(0, 1, Source::Hook, Some(a.clone()));
        log.status(MINUTE, 1, &[(&five, 300_000, Some(5 * HOUR))]);
        log.status(20 * MINUTE, 1, &[(&five, 200_000, Some(5 * HOUR))]);
        log.started(0, 2, agent(1));
        log.placed(0, 2, Level::Enforce, Some(b.clone()));
        log.status(3 * MINUTE, 2, &[(&five, 400_000, Some(5 * HOUR))]);
        log.status_of(4 * MINUTE, 3, &[(&five, 500_000, None)], Some(profile(1)));
        let never = log.limits();
        let mut folded = never.clone();
        let mut group = Group::of(hive_core::id::RunId::new(at(0), random(2, 1)));
        group.sessions = (1..=3).map(session).collect();
        assert!(folded.holds(&Key::Session(session(3))));
        folded.forget(&group);
        assert_eq!(
            folded.kept(),
            Kept::default(),
            "the sessions leave memory: Limits::forget_sessions in crates/hive-store/src/projections/limits/mod.rs"
        );
        assert!(!folded.holds(&Key::Session(session(1))));
        for known in [known, Known::listed(&[])] {
            assert_eq!(folded.accounts_known(known), never.accounts_known(known));
            for (number, account) in [&a, &b, &c].into_iter().enumerate() {
                assert_eq!(
                    folded.readings_known(account, known, &five),
                    never.readings_known(account, known, &five),
                    "the readings of the window of account {number} of a, b and c are kept"
                );
                for minute in [5, 30, 400] {
                    assert_eq!(
                        folded.of_known(account, known, at(minute * MINUTE)),
                        never.of_known(account, known, at(minute * MINUTE)),
                        "the window of account {number} of a, b and c at minute {minute} answers as before: Limits::grown and Limits::mapped"
                    );
                }
            }
        }
        let mut sessions = store();
        sessions
            .append(log.texts[observed..].to_vec())
            .expect("the store in memory appends");
        let page = sessions
            .reader()
            .read(
                &crate::contract::Scope::All,
                None,
                core::num::NonZeroUsize::MIN.saturating_add(99),
            )
            .expect("the store in memory reads");
        for event in page
            .entries
            .iter()
            .filter_map(crate::contract::Entry::event)
        {
            folded.apply(event);
        }
        assert_eq!(
            folded, never,
            "the group comes back as it was: Limits::unwait"
        );
    }

    /// The readings that a window holds, as many as lie within its span behind its newest.
    fn within_span(window: &LimitWindow, times: &[u64]) -> usize {
        let newest = times.iter().max().copied().unwrap_or(0);
        let span = span(window).as_millis();
        times.iter().filter(|at| newest - **at <= span).count()
    }

    /// A window keeps only the readings that its answers read, those within its span behind its
    /// newest reading, whatever the order in which they came, and each reading that leaves it takes
    /// its home with it; the readings that wait with the world under a profile keep the span of
    /// their window, and a reading of a session that waits and names no profile does not wait.
    #[test]
    fn no_window_keeps_a_reading_past_its_span() {
        let (five, week, named) = (
            LimitWindow::FiveHour {},
            LimitWindow::Weekly {},
            reported("seven_day_opus"),
        );
        let a = by_print('a');
        let mut log = Log::default();
        let mut times: BTreeMap<LimitWindow, Vec<u64>> = BTreeMap::new();
        // The five-hour window every hour for a day, the weekly and the named window every twelve
        // hours for three weeks.
        for hour in 0..24 {
            let reset = (hour / 5 + 1) * 5 * HOUR;
            log.reading(
                hour * HOUR,
                "telemetry",
                limit(&a, &five, 1_000, Some(reset)),
            );
            times.entry(five.clone()).or_default().push(hour * HOUR);
        }
        for half in 0..43 {
            let millis = half * 12 * HOUR;
            let reset = (millis / WEEK_MS + 1) * WEEK_MS;
            for window in [&week, &named] {
                log.reading(millis, "telemetry", limit(&a, window, 1_000, Some(reset)));
                times.entry(window.clone()).or_default().push(millis);
            }
        }
        let limits = log.limits();
        let held = limits.held();
        assert_eq!(held.len(), 3, "{held:?}");
        for window in &held {
            let behind = window.newest.since(window.earliest).expect("in order");
            assert!(
                behind.as_millis() <= span(&window.window).as_millis(),
                "no reading past the span: Limits::file in crates/hive-store/src/projections/limits/mod.rs"
            );
            assert_eq!(
                window.readings,
                within_span(&window.window, &times[&window.window]),
                "every reading within the span stays"
            );
        }
        assert_eq!(
            limits.homes.len(),
            held.iter().map(|window| window.readings).sum::<usize>(),
            "a reading that leaves takes its home: Limits::unhome"
        );
        let states = limits.of(&a, &[], at(42 * 12 * HOUR));
        let state = states.iter().find(|state| state.limit.window == week);
        assert_eq!(
            state.map(|state| state.read_at),
            Some(at(42 * 12 * HOUR)),
            "the newest still answers"
        );
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
        // Session 1 waits under profile 1 and reads the five-hour window every hour for a day;
        // session 2 waits and names no profile. Both fold.
        let mut log = Log::default();
        let mut hours = Vec::new();
        for hour in 0..24 {
            let reset = Some((hour / 5 + 1) * 5 * HOUR);
            log.status_of(hour * HOUR, 1, &[(&five, 1_000, reset)], Some(profile(1)));
            log.status(hour * HOUR, 2, &[(&five, 1_000, reset)]);
            hours.push(hour * HOUR);
        }
        let map = [(profile(1), by_print('c'))];
        let known = Known {
            accounts: &[],
            profiles: &map,
        };
        let mut folded = log.limits();
        assert_eq!(
            folded.readings_known(&by_print('c'), known, &five).len(),
            within_span(&five, &hours),
            "a map reads the readings of a session that stands within the span: Limits::mapped"
        );
        let mut group = Group::of(hive_core::id::RunId::new(at(0), random(2, 1)));
        group.sessions = (1..=2).map(session).collect();
        folded.forget(&group);
        let held = folded.held();
        assert_eq!(
            held.iter()
                .map(|window| window.readings)
                .collect::<Vec<_>>(),
            [within_span(&five, &hours)],
            "the readings that wait keep the span of their window: Limits::wait"
        );
        assert_eq!(
            folded.waiting.keys().collect::<Vec<_>>(),
            [&profile(1)],
            "a reading that names no profile does not wait: Limits::wait"
        );
        assert_eq!(
            folded.readings_known(&by_print('c'), known, &five).len(),
            within_span(&five, &hours),
            "and so does the map of the readings that wait"
        );
    }

    /// The orders of three readings.
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    /// The time of a reading of another account that puts the first reading of a window past its
    /// span and leaves the second within it: twelve hours for the five-hour window, two weeks and
    /// an hour for a window whose length is not known.
    fn late(window: &LimitWindow) -> u64 {
        if length(window).is_some() {
            12 * HOUR
        } else {
            2 * WEEK_MS + HOUR
        }
    }

    /// The span measured across accounts may let go of the one reading that said when an account's
    /// window resets (T107): account a reads at 0h half used with a reset at 3h, then at 2h more
    /// used with no reset, and account b reads at `late`. In every order of arrival, a answers
    /// nothing used at b's time, as a alone does: the five-hour window because the answer is more
    /// than one length after a's latest reading, the named window because it keeps a's newest
    /// reading that gives a reset time past its span.
    #[test]
    fn the_span_never_leaves_a_window_used_after_its_reset() {
        let (a, b) = (by_print('a'), by_print('b'));
        for window in [LimitWindow::FiveHour {}, reported("seven_day_opus")] {
            let late = late(&window);
            let mut log = Log::default();
            let first = log.reading(
                0,
                "status_line",
                limit(&a, &window, 500_000, Some(3 * HOUR)),
            );
            log.reading(2 * HOUR, "status_line", limit(&a, &window, 600_000, None));
            log.reading(
                late,
                "status_line",
                limit(&b, &window, 100_000, Some(late + HOUR)),
            );
            let used = |limits: &Limits| -> Vec<(Share, Option<Timestamp>)> {
                limits
                    .of(&a, &[], at(late))
                    .iter()
                    .map(|state| (state.used_now, state.used_up_at))
                    .collect()
            };
            let alone = Log {
                made: 0,
                texts: log.texts[..2].to_vec(),
            };
            assert_eq!(used(&alone.limits()), [(Share::ZERO, None)], "{window:?}");
            for order in ORDERS {
                let texts = order.iter().map(|at| log.texts[*at].clone()).collect();
                let limits = Log { made: 0, texts }.limits();
                assert_eq!(
                    used(&limits),
                    [(Share::ZERO, None)],
                    "{window:?} in the order {order:?}: burn::used_now and pins in crates/hive-store/src/projections/limits"
                );
                let kept: Vec<usize> = limits.held().iter().map(|window| window.readings).collect();
                let keeps = if length(&window).is_some() { 1 } else { 2 };
                assert_eq!(kept, [keeps, 1], "{window:?} in the order {order:?}");
            }
            check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
            // The reading that a window keeps past its span comes again with no reset time: the
            // one that it kept before is gone, so the projection is rebuilt.
            let mut limits = log.limits();
            let mut again = Log::default();
            let id = again.reading(0, "status_line", limit(&a, &window, 500_000, None));
            assert_eq!(id, first);
            let mut store = store();
            store
                .append(again.texts.clone())
                .expect("the store in memory appends");
            let stored = store
                .reader()
                .get(id)
                .expect("the store in memory reads")
                .expect("the reading");
            assert_eq!(
                limits.replace(&stored),
                length(&window).is_some(),
                "{window:?}: Limits::replace and Limits::pinned"
            );
        }
    }

    /// A window whose length is not known keeps the reset of a session's readings past its span:
    /// of a session that stands it reads the session's newest reading that gives a reset time, and
    /// once the session folds it keeps that reading, under its account or, for a session that waits
    /// for one, under its profile.
    #[test]
    fn a_window_of_unknown_length_keeps_a_session_s_reset_past_its_span() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b, c) = (by_print('a'), by_print('b'), by_print('c'));
        let map = [(profile(1), c.clone())];
        let known = Known {
            accounts: &[],
            profiles: &map,
        };
        let mut log = Log::default();
        log.report(0, 1, Source::Hook, Some(a.clone()));
        log.status(0, 1, &[(&named, 500_000, Some(3 * HOUR))]);
        log.status(2 * HOUR, 1, &[(&named, 600_000, None)]);
        log.status_of(0, 2, &[(&named, 500_000, Some(3 * HOUR))], Some(profile(1)));
        log.status_of(2 * HOUR, 2, &[(&named, 600_000, None)], Some(profile(1)));
        log.reading(
            late,
            "telemetry",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        let used = |limits: &Limits, account: &AccountRef| -> Vec<Share> {
            limits
                .of_known(account, known, at(late))
                .iter()
                .map(|state| state.used_now)
                .collect()
        };
        let standing = log.limits();
        assert_eq!(
            [used(&standing, &a), used(&standing, &c)],
            [[Share::ZERO], [Share::ZERO]],
            "a session that stands: Limits::mapped"
        );
        let mut folded = standing.clone();
        let mut group = Group::of(hive_core::id::RunId::new(at(0), random(2, 1)));
        group.sessions = (1..=2).map(session).collect();
        folded.forget(&group);
        assert_eq!(
            used(&folded, &a),
            [Share::ZERO],
            "a session with an account that folded: Limits::forget_sessions"
        );
        assert_eq!(
            used(&folded, &c),
            [Share::ZERO],
            "a session that waits and folded: Limits::wait"
        );
        let kept: Vec<usize> = folded.held().iter().map(|window| window.readings).collect();
        assert_eq!(kept, [2, 1, 2], "a, b, and the profile that waits");
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// A window keeps past its span only readings whose account no longer moves: a session that
    /// stands on account a, whose readings then move to account c with a report that states c,
    /// leaves a's own observed reading that gives a reset time in place, in every order of arrival.
    #[test]
    fn a_window_keeps_past_its_span_only_readings_whose_account_stays() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b, c) = (by_print('a'), by_print('b'), by_print('c'));
        let mut log = Log::default();
        log.reading(0, "status_line", limit(&a, &named, 500_000, Some(3 * HOUR)));
        log.started(0, 1, agent(1));
        log.placed(0, 1, Level::Enforce, Some(a.clone()));
        log.status(HOUR, 1, &[(&named, 550_000, Some(4 * HOUR))]);
        log.reading(2 * HOUR, "status_line", limit(&a, &named, 600_000, None));
        log.reading(
            late,
            "telemetry",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        log.report(late, 1, Source::Hook, Some(c.clone()));
        let limits = log.limits();
        for account in [&a, &c] {
            assert_eq!(
                limits
                    .of(account, &[], at(late))
                    .iter()
                    .map(|state| state.used_now)
                    .collect::<Vec<_>>(),
                [Share::ZERO]
            );
        }
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// Of the readings of an account's window of unknown length past its span, the newest of its
    /// source that gives a reset time is the one kept, whatever the order of arrival: here it names
    /// a reset that has not come at the time of the answer, so the share still stands. Both lie past
    /// the span.
    #[test]
    fn a_window_keeps_the_newest_reading_that_gives_a_reset_time() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.reading(0, "status_line", limit(&a, &named, 500_000, Some(3 * HOUR)));
        log.reading(
            30 * MINUTE,
            "status_line",
            limit(&a, &named, 550_000, Some(late + 10 * HOUR)),
        );
        log.reading(2 * HOUR, "status_line", limit(&a, &named, 600_000, None));
        log.reading(
            late,
            "status_line",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 3, 0, 2], [3, 0, 2, 1]] {
            let texts = order.iter().map(|at| log.texts[*at].clone()).collect();
            let limits = Log { made: 0, texts }.limits();
            let state = limits.of(&a, &[], at(late));
            assert_eq!(
                state.iter().map(|state| state.used_now).collect::<Vec<_>>(),
                [share(600_000)],
                "in the order {order:?}: pins in crates/hive-store/src/projections/limits/mod.rs"
            );
            assert_eq!(
                limits
                    .readings(&a, &[], &named)
                    .iter()
                    .map(|(point, _)| point.0)
                    .collect::<Vec<_>>(),
                [at(30 * MINUTE), at(2 * HOUR)],
                "the newest of its source that gives a reset time stays past the span: pins"
            );
        }
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// Of a session that stands, the reading that a window of unknown length keeps past its span is
    /// the session's newest that gives a reset time, by the greatest point, as it is once the
    /// session folds: a session on account a reads at 0h with a reset at 3h, at 30m with a reset
    /// after the answer, and at 2h with none, and account b reads at `late`. While the session
    /// stands and after it folds, a's share still stands, in every order of arrival.
    #[test]
    fn a_session_that_stands_reads_its_newest_reading_that_gives_a_reset_time() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.report(0, 1, Source::Hook, Some(a.clone()));
        log.status(0, 1, &[(&named, 500_000, Some(3 * HOUR))]);
        log.status(30 * MINUTE, 1, &[(&named, 550_000, Some(late + 10 * HOUR))]);
        log.status(2 * HOUR, 1, &[(&named, 600_000, None)]);
        log.reading(
            late,
            "telemetry",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        let used = |limits: &Limits| -> Vec<Share> {
            limits
                .of(&a, &[], at(late))
                .iter()
                .map(|state| state.used_now)
                .collect()
        };
        for order in [
            [0, 1, 2, 3, 4],
            [4, 3, 2, 1, 0],
            [4, 0, 2, 1, 3],
            [1, 3, 2, 4, 0],
        ] {
            let texts = order.iter().map(|at| log.texts[*at].clone()).collect();
            let standing = Log { made: 0, texts }.limits();
            assert_eq!(
                used(&standing),
                [share(600_000)],
                "a session that stands, in the order {order:?}: Limits::mapped"
            );
            let mut folded = standing.clone();
            let mut group = Group::of(hive_core::id::RunId::new(at(0), random(2, 1)));
            group.sessions = BTreeSet::from([session(1)]);
            folded.forget(&group);
            assert_eq!(
                used(&folded),
                [share(600_000)],
                "the session folded, in the order {order:?}: pins"
            );
        }
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// Of the sessions that stand, `Limits::mapped` reads past the span what the window keeps once
    /// they fold (`pins`): of each account and source the newest reading that gives a reset time,
    /// by the greatest point. Account b reads at `late`, and in each case a answers the same while
    /// its sessions stand and after they fold, in the order of the log and its reverse:
    ///
    /// - two sessions of a: session 1 reads at 30m with a reset after the answer and at 2h with
    ///   none, and session 2 reads at 1m with a reset at 3h; the newest by point is session 1's,
    ///   though session 2 is walked after it, so a's share stands;
    /// - one session of a reads at 0h with a reset at 3h, and at 30m and 2h with none; a reading
    ///   that gives no reset time is never the one kept, so a answers nothing used;
    /// - one session of a reads by its telemetry at 0h with a reset at 3h, by its status line at
    ///   30m with a reset after the answer, and by its telemetry at 2h with none; each source keeps
    ///   its own, so a answers nothing used.
    #[test]
    fn the_sessions_that_stand_read_what_the_window_keeps_once_they_fold() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b) = (by_print('a'), by_print('b'));
        let two_sessions = {
            let mut log = Log::default();
            log.report(0, 1, Source::Hook, Some(a.clone()));
            log.report(0, 2, Source::Hook, Some(a.clone()));
            log.status(30 * MINUTE, 1, &[(&named, 550_000, Some(late + 10 * HOUR))]);
            log.status(2 * HOUR, 1, &[(&named, 600_000, None)]);
            log.status(MINUTE, 2, &[(&named, 500_000, Some(3 * HOUR))]);
            (
                log,
                "two sessions: the greatest point in Limits::mapped",
                share(600_000),
            )
        };
        let no_reset = {
            let mut log = Log::default();
            log.report(0, 1, Source::Hook, Some(a.clone()));
            log.status(0, 1, &[(&named, 500_000, Some(3 * HOUR))]);
            log.status(30 * MINUTE, 1, &[(&named, 550_000, None)]);
            log.status(2 * HOUR, 1, &[(&named, 600_000, None)]);
            (log, "no reset time: a reset in Limits::mapped", Share::ZERO)
        };
        let two_sources = {
            let mut log = Log::default();
            log.report(0, 1, Source::Hook, Some(a.clone()));
            let reset = [(&named, 500_000, Some(3 * HOUR))];
            log.status_from(0, 1, Source::Telemetry, &reset, None);
            log.status(30 * MINUTE, 1, &[(&named, 550_000, Some(late + 10 * HOUR))]);
            let none = [(&named, 600_000, None)];
            log.status_from(2 * HOUR, 1, Source::Telemetry, &none, None);
            (
                log,
                "two sources: the source in Limits::mapped",
                Share::ZERO,
            )
        };
        for (mut log, case, answer) in [two_sessions, no_reset, two_sources] {
            log.reading(
                late,
                "telemetry",
                limit(&b, &named, 100_000, Some(late + HOUR)),
            );
            let used = |limits: &Limits| -> Vec<Share> {
                limits
                    .of(&a, &[], at(late))
                    .iter()
                    .map(|state| state.used_now)
                    .collect()
            };
            let reversed = log.texts.iter().rev().cloned().collect();
            for (order, texts) in [("the log", log.texts.clone()), ("reversed", reversed)] {
                let standing = Log { made: 0, texts }.limits();
                let mut folded = standing.clone();
                let mut group = Group::of(hive_core::id::RunId::new(at(0), random(2, 1)));
                group.sessions = BTreeSet::from([session(1), session(2)]);
                folded.forget(&group);
                assert_eq!(
                    [used(&standing), used(&folded)],
                    [[answer], [answer]],
                    "{case}, in the order of {order}: standing, then folded"
                );
            }
            check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
        }
    }

    /// A window of unknown length keeps past its span one reading for each account and source
    /// (T112), as the walk of the burn reads the samples of the source of the latest reading alone:
    /// account a reads by its telemetry at 0h with a reset at 3h, by its status line at 1h with a
    /// reset after the answer, and by its telemetry at 2h with none, and account b reads at `late`.
    /// The telemetry's reset is kept beside the status line's, so a answers nothing used.
    #[test]
    fn a_window_keeps_past_its_span_a_reading_of_each_source() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        log.reading(0, "telemetry", limit(&a, &named, 500_000, Some(3 * HOUR)));
        log.reading(
            HOUR,
            "status_line",
            limit(&a, &named, 550_000, Some(late + 10 * HOUR)),
        );
        log.reading(2 * HOUR, "telemetry", limit(&a, &named, 600_000, None));
        log.reading(
            late,
            "status_line",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 3, 0, 2], [3, 0, 2, 1]] {
            let texts = order.iter().map(|at| log.texts[*at].clone()).collect();
            let limits = Log { made: 0, texts }.limits();
            assert_eq!(
                limits
                    .of(&a, &[], at(late))
                    .iter()
                    .map(|state| state.used_now)
                    .collect::<Vec<_>>(),
                [Share::ZERO],
                "in the order {order:?}: pins in crates/hive-store/src/projections/limits/mod.rs"
            );
        }
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }

    /// The readings of sources that this build has no name for share one pin for each account and
    /// window (T118), so that what a window keeps past its span does not grow with the names in the
    /// log: account a reads by forty such sources, each of its own name, all past the span once
    /// account b reads at `late`, and a's window keeps the newest of them alone.
    #[test]
    fn the_sources_with_no_name_of_this_build_share_one_pin() {
        let named = reported("seven_day_opus");
        let late = late(&named);
        let (a, b) = (by_print('a'), by_print('b'));
        let mut log = Log::default();
        for number in 0..40_u32 {
            log.reading(
                u64::from(number) * MINUTE,
                &format!("unnamed_{number}"),
                limit(&a, &named, 500_000 + number * 1_000, Some(late + 10 * HOUR)),
            );
        }
        log.reading(
            late,
            "status_line",
            limit(&b, &named, 100_000, Some(late + HOUR)),
        );
        let limits = log.limits();
        assert_eq!(
            limits
                .readings(&a, &[], &named)
                .iter()
                .map(|(point, reading)| (point.0, reading.source.1.clone()))
                .collect::<Vec<_>>(),
            [(at(39 * MINUTE), "unnamed_39".to_owned())],
            "one pin for the sources with no name: pin_of in crates/hive-store/src/projections/limits/mod.rs"
        );
        assert_eq!(
            limits
                .of(&a, &[], at(late))
                .iter()
                .map(|state| state.used_now)
                .collect::<Vec<_>>(),
            [share(539_000)]
        );
        let kept: Vec<usize> = limits.held().iter().map(|window| window.readings).collect();
        assert_eq!(kept, [1, 1], "a and b");
        check_order_of_arrival(store, Limits::default, Limits::clone, &log.texts);
    }
}
