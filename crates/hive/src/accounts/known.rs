//! What the daemon knows of the person's accounts at one time, as the order of `hive-router` asks
//! for it ([`Known`]): the accounts file, the limits as they were read, the person's skips, and the
//! questions that were put to the person.
//!
//! It is read from memory under the lock of the hub and reads no file, no clock and no login. An
//! account is known by its place in the person's file alone, and its limits by what a harness said of
//! it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::rc::Rc;

use hive_api::contract::views::AccountState;
use hive_api::server::read::Ordered;
use hive_core::account::{Account, AccountKind, LimitReading, LimitWindow, Share};
use hive_core::event::EventId;
use hive_core::id::AccountId;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::placement::AccountRef;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::item::{Entry, Given, State};
use hive_orch::inbox::record::Inbox;
use hive_registry::kinds::accounts::{BetweenSubscriptions, Using, WhenAllUsed};
use hive_router::accounts::{
    self, Answer, Asked, Candidate, Order, Question, Skip, Spent, Use, uses,
};
use hive_store::projections::cost::Point;
use hive_store::projections::limits::burn::{self, Sample};
use hive_store::projections::limits::{self, Limits, Reading};

use super::last::Lasts;
use super::skips::Skips;

/// The milliseconds by which a harness may move the reset of a window within one period, five minutes. A
/// period that outlasts by no more than that the reset that an item named is the one the item asked about.
const MOMENT_MS: u64 = 300_000;

/// [`MOMENT_MS`] as a length of time.
fn moment() -> Duration {
    Duration::from_millis(MOMENT_MS).unwrap_or(Duration::ZERO)
}

/// The milliseconds for which an answer holds at most where nothing says when the period of its window ends, a
/// week. That is a window that the harness named, whose length Hive does not know and whose reset no reading names.
const LONGEST_MS: u64 = 604_800_000;

/// Whether `time` is within a moment of the reset that an item named, on either side: a clock that was set back by a
/// little says a time before it, which is of the same period. One that was set back further, as where it had been
/// ahead, says a time at which that period still runs, and the person is asked again.
fn within(named: Timestamp, time: Timestamp) -> bool {
    let no_later = |one: Timestamp, than: Timestamp| {
        (than.checked_add(moment())).is_none_or(|last| one <= last)
    };
    no_later(time, named) && no_later(named, time)
}

/// The readings of a window of an account, in the order of their points.
type Readings = Rc<[(Point, Reading)]>;

/// One look at the readings of the limits at a time, by the person's rules and the accounts of their list.
///
/// The projection walks the statuses of all sessions to name their accounts, and a look may be taken under the
/// lock of the hub. So a look has it walk them once at most ([`limits::Seen`]), and asks that once for the
/// windows of an account and once for the readings of a window, however many items the inbox holds
/// ([`Look::reads`]).
#[derive(Debug)]
pub struct Look<'a> {
    now: Timestamp,
    using: &'a Using,
    listed: limits::Known<'a>,
    read: &'a Limits,
    skips: &'a Skips,
    seen: OnceCell<limits::Seen<'a>>,
    windows: RefCell<BTreeMap<AccountId, Rc<[LimitReading]>>>,
    readings: RefCell<BTreeMap<(AccountId, LimitWindow), Readings>>,
    reads: Cell<ReadsOfLook>,
}

/// What a look asked of the projection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReadsOfLook {
    /// How many times it had the statuses of all sessions walked.
    pub walks: usize,
    /// How many times it asked for the windows of an account, or for the readings of one of them.
    pub asks: usize,
}

impl<'a> Look<'a> {
    /// A look at `now` at what `read` holds of the accounts that `listed` names, in the person's order, with
    /// the person's skips.
    pub fn new(
        now: Timestamp,
        using: &'a Using,
        listed: limits::Known<'a>,
        read: &'a Limits,
        skips: &'a Skips,
    ) -> Self {
        Self {
            now,
            using,
            listed,
            read,
            skips,
            seen: OnceCell::new(),
            windows: RefCell::default(),
            readings: RefCell::default(),
            reads: Cell::default(),
        }
    }

    /// What it asked of the projection.
    pub fn reads(&self) -> ReadsOfLook {
        self.reads.get()
    }

    /// The projection as the person's files name its accounts, for one question more.
    fn asks(&self) -> &limits::Seen<'a> {
        let mut reads = self.reads.get();
        reads.asks += 1;
        let seen = self.seen.get_or_init(|| {
            reads.walks += 1;
            self.read.seen(self.listed)
        });
        self.reads.set(reads);
        seen
    }

    /// The share from which on an account takes no new session.
    fn below(&self) -> Share {
        self.using.new_sessions_until.min(self.using.rotate_at)
    }

    /// Whether an account is used up, by what was read of it.
    fn used_up(&self, account: AccountId) -> bool {
        let below = self.below();
        (self.windows(account).iter()).any(|window| window.used >= below)
    }

    /// An account of the person's list.
    fn account(&self, account: AccountId) -> Option<&'a Account> {
        let mut all = self.listed.accounts.iter();
        all.find(|listed| listed.id == account)
    }

    /// Whether the person's list holds an account.
    fn lists(&self, account: AccountId) -> bool {
        self.account(account).is_some()
    }

    /// Whether the person's file, as it stands now, answers an item that nobody answered, so that the order would
    /// not put it:
    ///
    /// - the step that it names is none between two subscriptions of one provider any more, or the rule between
    ///   them is not to ask;
    /// - it is about the whole order, and the rule for that is to wait;
    /// - the account was not used up by the share that holds now, as each source had read it, and no reading since
    ///   found it so. One source alone would not do: a reading of before the item that reaches the log after it
    ///   would end the item at once.
    ///
    /// Everything else that may change leaves the item, since work may be left that needs the answer. An agent
    /// that runs on the account leaves it by this step wherever the two stand in the order. Whether a project or a
    /// node may use an account differs from work to work, so an item about the whole order stays where the file
    /// gives back an account other than the one that it names: closed for one project it would be raised again for
    /// the next. Such an item holds no work that has an account.
    fn settles(&self, entry: &Entry, about: &About<'_>) -> bool {
        let Some(used_up) = self.account(about.used_up) else {
            return true;
        };
        let asks = match about.move_to {
            Some(to) => self.account(to).is_some_and(|to| {
                [used_up, to].map(|one| one.kind) == [AccountKind::Subscription; 2]
                    && used_up.provider == to.provider
                    && self.using.between(&to.provider) == BetweenSubscriptions::Ask
            }),
            None => self.using.when_all_used == WhenAllUsed::Ask,
        };
        if !asks {
            return true;
        }
        let Some(window) = about.window else {
            return false;
        };
        let (at, below) = (entry.raised_at, self.below());
        let readings = self.readings(about.used_up, window);
        let (before, later) =
            readings.split_at(readings.partition_point(|((read, _), _)| *read <= at));
        let sources: BTreeSet<_> = before.iter().map(|(_, reading)| &reading.source).collect();
        let had_room = |source: &&Source| {
            let samples = samples_of(before, source);
            let used = burn::used_now(&samples, limits::length(window), at);
            used.is_some_and(|used| used < below)
        };
        !before.is_empty()
            && sources.iter().all(had_room)
            && later.iter().all(|(_, reading)| reading.limit.used < below)
    }

    /// The windows of an account, each with the reset in force at its latest reading: the one that it names,
    /// or the one that an earlier reading of its period named.
    fn windows(&self, account: AccountId) -> Rc<[LimitReading]> {
        if let Some(known) = self.windows.borrow().get(&account) {
            return Rc::clone(known);
        }
        let states = self.asks().of(&AccountRef::Listed { account }, self.now);
        let windows: Rc<[LimitReading]> = states
            .into_iter()
            .map(|state| {
                let window = state.limit.window.clone();
                let samples = of_the_latest_source(&self.readings(account, &window));
                let (_, resets_at) = burn::latest_period(&samples);
                LimitReading {
                    window,
                    used: state.used_now,
                    // A reset that has come is over, and the share says so already.
                    resets_at: resets_at.filter(|reset| *reset > self.now),
                }
            })
            .collect();
        (self.windows.borrow_mut()).insert(account, Rc::clone(&windows));
        windows
    }

    /// The readings of a window of an account in the order of their points, each reading of a status with the
    /// largest share of those of its reset time before it, as the projection reads them for its own answers
    /// (`hive_store::projections::limits`): a session that waits may say an old share at a new time.
    fn readings(&self, account: AccountId, window: &LimitWindow) -> Readings {
        let key = (account, window.clone());
        if let Some(known) = self.readings.borrow().get(&key) {
            return Rc::clone(known);
        }
        let of = AccountRef::Listed { account };
        let mut readings = self.asks().readings(&of, window);
        let mut largest: BTreeMap<Option<Timestamp>, Share> = BTreeMap::new();
        for (_, reading) in readings.iter_mut().filter(|(_, reading)| reading.of_status) {
            let limit = &mut reading.limit;
            let most = largest.entry(limit.resets_at).or_insert(limit.used);
            *most = (*most).max(limit.used);
            limit.used = *most;
        }
        let readings: Readings = readings.into();
        (self.readings.borrow_mut()).insert(key, Rc::clone(&readings));
        readings
    }

    /// Whether a reading may end an item that was raised at `at`: it came more than a moment after that, and not at
    /// a time that is yet to come, as one of before the clock was set back does. So two sources that say different
    /// shares in turn, or a window whose reset slides on, have the person asked once in five minutes at most.
    fn follows(&self, reading: &(Point, Reading), at: Timestamp) -> bool {
        let read = reading.0.0;
        read <= self.now && (at.checked_add(moment())).is_some_and(|from| from < read)
    }

    /// What gave a subscription of the list back after `at`, where one that no new session could use at that
    /// time has room in each of its windows now and is not skipped: the first reading that found it with
    /// headroom again, or the end of its skip, and of two the later. An account that could be used all the
    /// time was none that the work could use, so its readings say nothing about an item.
    fn returned(&self, at: Timestamp) -> Option<Ended> {
        let mut subscriptions = (self.listed.accounts.iter())
            .filter(|account| account.kind == AccountKind::Subscription)
            .map(|account| account.id);
        subscriptions.find_map(|account| {
            let windows = self.windows(account);
            let has_room = windows.iter().all(|window| window.used < self.below());
            if !has_room || self.skipped(account).is_some() {
                return None;
            }
            let read = self.read_again(account, &windows, at);
            let ends = [read, self.taken_back(account, at)].into_iter().flatten();
            ends.max_by_key(|(since, _)| *since).map(|(_, by)| by)
        })
    }

    /// The first reading after `at` that found an account with headroom again, and its time, where one of its
    /// windows had none at that time.
    fn read_again(
        &self,
        account: AccountId,
        windows: &[LimitReading],
        at: Timestamp,
    ) -> Option<(Timestamp, Ended)> {
        let below = self.below();
        let over_then = |one: &LimitReading| {
            let readings = self.readings(account, &one.window);
            let before = readings.partition_point(|((read, _), _)| *read <= at);
            let samples = of_the_latest_source(&readings[..before]);
            burn::used_now(&samples, limits::length(&one.window), at)
                .is_some_and(|used| used >= below)
        };
        if !windows.iter().any(over_then) {
            return None;
        }
        windows.iter().find_map(|one| {
            let readings = self.readings(account, &one.window);
            let mut later = (readings.iter()).filter(|reading| self.follows(reading, at));
            let (point, _) = later.find(|(_, reading)| reading.limit.used < below)?;
            Some((point.0, Ended::Cause(event_of(point)?)))
        })
    }

    /// The end of the skip of an account that was skipped at `at` and is no longer, and its time: the word of
    /// the person that took it back, or the end that they gave it.
    fn taken_back(&self, account: AccountId, at: Timestamp) -> Option<(Timestamp, Ended)> {
        let then = self.skips.when(account, at, self.now);
        then.filter(|word| word.skips(at))?;
        let last = self.skips.last(account)?;
        match last.skip {
            None => Some((last.at, Ended::Cause(last.event))),
            Some(skip) => skip.until.map(|until| (until, Ended::Time)),
        }
    }

    /// The person's word that leaves an account out now.
    fn skipped(&self, account: AccountId) -> Option<EventId> {
        let last = self.skips.last(account)?;
        last.skips(self.now).then_some(last.event)
    }
}

/// The event that gave a reading, by its point.
fn event_of(point: &Point) -> Option<EventId> {
    point.1.to_string().parse().ok()
}

/// The person's accounts at one time.
#[derive(Clone, Debug)]
pub struct Known {
    using: Using,
    accounts: Vec<One>,
    asked: Vec<Asked>,
    /// The item of each question of `asked`, in the same order.
    items: Vec<NeedsYouId>,
}

/// An account of the person's list, with what is known of it.
#[derive(Clone, Debug)]
struct One {
    account: Account,
    windows: Vec<LimitReading>,
    skip: Option<Skip>,
}

impl Known {
    /// The accounts of the list, in the person's order, with their limits, their skips and the questions
    /// about them, as `look` finds them.
    pub fn at(look: &Look<'_>, inbox: &Inbox) -> Self {
        let accounts = (look.listed.accounts.iter())
            .map(|account| One {
                account: account.clone(),
                windows: look.windows(account.id).to_vec(),
                skip: look.skips.of(account.id),
            })
            .collect();
        let (items, asked) = (inbox.limits())
            .iter()
            .filter_map(|entry| Some((entry.raised.id, question(entry, look)?)))
            .unzip();
        Self {
            using: look.using.clone(),
            accounts,
            asked,
            items,
        }
    }

    /// How the order uses each account of the list, for the list of the accounts: `live` says on which of
    /// them a session runs that has not ended. It is what holds wherever work runs, so each account counts
    /// as signed in and as one that every project may use.
    ///
    /// An account whose question is not raised yet is asked about with no item until that is there.
    pub fn states(
        &self,
        live: &dyn Fn(AccountId) -> bool,
        now: Timestamp,
    ) -> Vec<(AccountId, AccountState)> {
        let state = |(account, of): (AccountId, Use)| {
            let state = match of {
                Use::Takes => AccountState::InUse {},
                Use::Behind => AccountState::Fallback {},
                Use::Held => AccountState::Held {},
                Use::Skipped { until } => AccountState::Skipped { until },
                Use::UsedUp(past) => {
                    let (Some(window), resets_at) = (past.window, past.resets) else {
                        return (account, AccountState::Held {});
                    };
                    if live(account) {
                        AccountState::Draining { window, resets_at }
                    } else {
                        AccountState::UsedUp { window, resets_at }
                    }
                }
                Use::Asked(question) => AccountState::Asking {
                    item: self.item(&question),
                },
            };
            (account, state)
        };
        let all = self.order(&|_| true, &|_| true, |order| uses(order, now));
        all.into_iter().map(state).collect()
    }

    /// What the list of the accounts says of each account beside its limits: how the order uses it
    /// ([`Known::states`]), and the newest decision that chose it.
    pub fn ordered(
        &self,
        lasts: &Lasts,
        live: &dyn Fn(AccountId) -> bool,
        now: Timestamp,
    ) -> Vec<Ordered> {
        let states = self.states(live, now);
        let ordered = states.into_iter().map(|(account, state)| Ordered {
            account,
            state: Some(state),
            last: lasts.of(account).cloned(),
        });
        ordered.collect()
    }

    /// The item that waits and asks about this step.
    fn item(&self, question: &Question) -> Option<NeedsYouId> {
        let same = |asked: &Asked| {
            asked.answer.is_none()
                && asked.question.used_up == question.used_up
                && asked.question.move_to == question.move_to
        };
        let mut all = self.asked.iter().zip(&self.items);
        all.find(|(asked, _)| same(asked)).map(|(_, item)| *item)
    }

    /// Asks the order for the work of a project on a node: `profiled` says which accounts have a
    /// profile there for its harness, and `allowed` which of them the project may use.
    pub fn order<T>(
        &self,
        profiled: &dyn Fn(AccountId) -> bool,
        allowed: &dyn Fn(&Account) -> bool,
        ask: impl FnOnce(&Order<'_>) -> T,
    ) -> T {
        self.order_beside(&|_| None, profiled, allowed, ask)
    }

    /// The same, where `spent` gives the budget of an account that leaves it out.
    pub fn order_beside<T>(
        &self,
        spent: &dyn Fn(AccountId) -> Option<Spent>,
        profiled: &dyn Fn(AccountId) -> bool,
        allowed: &dyn Fn(&Account) -> bool,
        ask: impl FnOnce(&Order<'_>) -> T,
    ) -> T {
        let accounts: Vec<Candidate<'_>> = self
            .accounts
            .iter()
            .map(|one| Candidate {
                account: &one.account,
                windows: &one.windows,
                profiled: profiled(one.account.id),
                skip: one.skip,
                spent: spent(one.account.id),
            })
            .collect();
        ask(&Order {
            using: &self.using,
            accounts: &accounts,
            allowed,
            asked: &self.asked,
        })
    }
}

/// An item that asks nothing any more, and what ended it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Over {
    /// The item.
    pub item: NeedsYouId,
    /// What ended it.
    pub by: Ended,
}

/// What ended an item of the order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The time: the period of its window is over, or a skip that the person gave an end, and the person closed
    /// nothing.
    Time,
    /// An event took its cause away. Where the person's file did, as by an account that left their list or by
    /// another rule, no event says so, and this is the event that raised the item.
    Cause(EventId),
}

/// The items of the order that still wait and that ask nothing any more ([`ended`]). One that nobody answered
/// goes with its deadline, which the inbox sees to. The others stay for the rest of their window, so that no
/// window is asked about twice.
///
/// The inbox keeps an item that a standing rule answered past its deadline, since the person may overturn what
/// the rule decided. An item of the order is about one period of a window, and no answer to it does anything
/// once that is over. So it goes then, a moment after its deadline, or with the later reset until which its
/// answer holds.
pub fn over(look: &Look<'_>, inbox: &Inbox) -> Vec<Over> {
    let ends = |entry: &Entry| {
        let about = About::of(&entry.raised.kind)?;
        let deadline = (entry.raised.deadline).filter(|deadline| *deadline <= look.now);
        let Some(named) = deadline else {
            return ended(entry, &about, look);
        };
        if entry.state() == State::Open {
            return None;
        }
        let passed = (named.checked_add(moment())).is_some_and(|last| last <= look.now);
        let holds = || until(entry, &about, look).is_some_and(|until| until > look.now);
        if passed && !holds() {
            return Some(Ended::Time);
        }
        ended(entry, &about, look)
    };
    (inbox.limits().iter())
        .filter(|entry| entry.state().waits())
        .filter_map(|entry| {
            Some(Over {
                item: entry.raised.id,
                by: ends(entry)?,
            })
        })
        .collect()
}

/// What an item of the order is about.
struct About<'a> {
    /// The account that is used up.
    used_up: AccountId,
    /// The window of it, or `None` for an item about its budget.
    window: Option<&'a LimitWindow>,
    /// The account that the work would move to, or `None` for an item about the whole order.
    move_to: Option<AccountId>,
}

impl<'a> About<'a> {
    /// What the item of a kind is about, or `None` where it is none of the order.
    fn of(kind: &'a NeedsYouKind) -> Option<Self> {
        let NeedsYouKind::Limit {
            used_up: Some(AccountRef::Listed { account: used_up }),
            move_to,
            window,
        } = kind
        else {
            return None;
        };
        if window.is_none() && move_to.is_none() {
            return None;
        }
        let move_to = match move_to {
            None => None,
            Some(AccountRef::Listed { account }) => Some(*account),
            Some(AccountRef::Fingerprint { .. }) => return None,
        };
        Some(Self {
            used_up: *used_up,
            window: window.as_ref(),
            move_to,
        })
    }
}

/// When the period that an item asked about ends, as the readings after the item may move the reset that it
/// named, or `None` where nothing names one.
///
/// The projection keeps no reading that is older than the span of its window, so the readings alone would take
/// the reset of the next period for this one. A reset that they move by no more than a moment is that of the same
/// period, also where the reading came after the one that was named.
fn until(entry: &Entry, about: &About<'_>, look: &Look<'_>) -> Option<Timestamp> {
    let (at, named) = (entry.raised_at, entry.raised.deadline);
    let Some(window) = about.window else {
        return named;
    };
    let readings = look.readings(about.used_up, window);
    let later = || {
        (readings.iter())
            .filter(|((read, _), _)| *read > at)
            .map(|((read, _), reading)| (*read, reading.limit.resets_at))
    };
    let moved = named.and_then(|named| {
        let resets = later().filter_map(|(_, resets)| resets);
        resets.filter(|reset| within(named, *reset)).max()
    });
    accounts::resets(at, iter::once((at, named)).chain(later())).max(moved)
}

/// Whether what an item asked about is over before the reset that it named, and what ended it ([`Ended`]). The
/// order asks this of an item and of its answer, and the daemon closes an item by it, so that no second item
/// stands beside one that asks nothing.
///
/// The period of its window is over:
///
/// - once the length of the window has passed since the item was raised, since a period lasts no longer. A
///   window that the harness named has no length that Hive knows, and its period ends with the reset that the
///   item named, or a moment later;
/// - where the item named no reset, a moment after the one that a later reading names. Where none does and the
///   length is not known either, a week after the item ([`LONGEST_MS`]). One that was raised while the clock was
///   ahead is over once the clock is set right, since no reading would be later. It stays where the answer was to
///   wait, and where nobody answered while the next account is used up as well: no work is paid for because a clock
///   changed;
/// - with a later reading that names a reset further away than that: the provider began the window anew before
///   the reset that it had named;
/// - where the item names no reset, with a later reading below the share from which on an account takes no
///   new session. Where it names one, the item and its answer hold until then, so that a share that falls
///   within one period is not asked about twice.
///
/// An item that waits is over as well once the account that is used up left the person's list: nothing is left to
/// ask. One that nobody answered is over once the account that the work would move to left it, or once they skip
/// that one: a yes could not do what it says any more. Where a rule answered, the item stays as it does where the
/// person did, since its answer to wait holds each step away from the account that is used up. One about the whole
/// order is over once a subscription can be used again ([`Look::returned`]).
///
/// An item about the budget of an account is over with the day of that budget, with the accounts that it names, and
/// where the file answers it. That the person changed the budget is not seen here: the item stays until the day ends
/// then, and an answer to it holds while a window of the account is used up.
///
/// One that nobody answered is over once the person's file answers it ([`Look::settles`]). An answer that was
/// given, by the person or by a rule of theirs whose item still waits, holds for the rest of the window, and the
/// order says what it does under the setting of now: `auto` takes the step after the answer to wait, and `never` ends a yes. Who said to wait
/// pays for no work elsewhere by changing a rule.
fn ended(entry: &Entry, about: &About<'_>, look: &Look<'_>) -> Option<Ended> {
    let (at, named) = (entry.raised_at, entry.raised.deadline);
    // The day of a budget ends when the item says, and no reading moves that.
    if about.window.is_none() && named.is_none_or(|end| end <= look.now) {
        return Some(Ended::Time);
    }
    let waits = entry.state().waits();
    // The clock of a provider may stand a little ahead, so the reset that the item named is of its period.
    let by_reset = named.and_then(|named| named.checked_add(moment()));
    let by_length =
        (about.window.and_then(limits::length)).and_then(|length| at.checked_add(length));
    let end = by_length.max(by_reset);
    let given = said(entry);
    let unanswered = given.is_none();
    let waits_on = given.is_some_and(|given| {
        let asked = accounts::asked(&entry.raised.kind, given.answer.choice, None);
        asked.is_some_and(|asked| asked.answer != Some(Answer::Continue))
    });
    let none_to_ask_about = || unanswered && about.move_to.is_some_and(|to| look.used_up(to));
    let ahead = named.is_none()
        && !waits_on
        && (look.now.checked_add(moment())).is_some_and(|latest| latest < at)
        && !none_to_ask_about();
    // An old item goes here, before any reading is asked for.
    if ahead || end.is_some_and(|end| end <= look.now) {
        return Some(Ended::Time);
    }
    if (waits && !look.lists(about.used_up)) || (unanswered && look.settles(entry, about)) {
        return Some(Ended::Cause(entry.raised_by));
    }
    if unanswered && let Some(skipped) = about.move_to.and_then(|to| look.skipped(to)) {
        return Some(Ended::Cause(skipped));
    }
    let anew = |(_, reading): &&(Point, Reading)| {
        let limit = &reading.limit;
        let further = end
            .zip(limit.resets_at)
            .is_some_and(|(end, reset)| reset > end);
        further || (named.is_none() && limit.used < look.below())
    };
    let readings = about
        .window
        .map(|window| look.readings(about.used_up, window));
    let readings = readings.as_deref().unwrap_or_default();
    let mut later = (readings.iter()).filter(|reading| look.follows(reading, at));
    if let Some((point, _)) = later.find(anew) {
        return Some(Ended::Cause(event_of(point).unwrap_or(entry.raised_by)));
    }
    if named.is_none() {
        let longest = Duration::from_millis(LONGEST_MS).ok();
        let end = match until(entry, about, look) {
            Some(reset) => reset.checked_add(moment()),
            None => end.or_else(|| longest.and_then(|longest| at.checked_add(longest))),
        };
        if end.is_some_and(|end| end <= look.now) {
            return Some(Ended::Time);
        }
    }
    if waits && about.move_to.is_none() {
        return look.returned(at);
    }
    None
}

/// The samples of the source of the latest reading, in the order of their time.
fn of_the_latest_source<Id>(readings: &[((Timestamp, Id), Reading)]) -> Vec<Sample> {
    readings
        .last()
        .map_or_else(Vec::new, |(_, latest)| samples_of(readings, &latest.source))
}

/// The source of a reading, by its place in the order of sources and its name.
type Source = (u8, String);

/// The samples of one source, in the order of their time.
fn samples_of<Id>(readings: &[((Timestamp, Id), Reading)], source: &Source) -> Vec<Sample> {
    readings
        .iter()
        .filter(|(_, reading)| reading.source == *source)
        .map(|((at, _), reading)| Sample {
            at: *at,
            used: reading.limit.used,
            resets_at: reading.limit.resets_at,
        })
        .collect()
}

/// An item of the inbox as the question that it put, where it is one of the order and still holds.
///
/// One that is over holds nothing ([`ended`]): no old answer holds in the next period of the window. One that the
/// person closed in their own words, with none of its options, moves no work: it is an answer to wait.
///
/// An item that closed with no answer in force ([`said`]) holds back one thing, the work that would be paid for
/// ([`Answer::Expired`]). It is no answer to wait: what needs no word of the person goes on as if there were no item,
/// and what needs one is asked about anew. The account that is paid for stays shut until somebody answers, or until
/// the reset comes that holds now ([`until`]). So it is also where the clock was set back after the item expired, and
/// where an account left the file and came back.
fn question(entry: &Entry, look: &Look<'_>) -> Option<Asked> {
    let about = About::of(&entry.raised.kind)?;
    if ended(entry, &about, look).is_some() {
        return None;
    }
    let given = said(entry);
    let unnamed = if given.is_some() {
        Some(Answer::Wait)
    } else {
        closed(entry).then_some(Answer::Expired)
    };
    let option = given.and_then(|given| given.answer.choice);
    let mut asked = accounts::asked(&entry.raised.kind, option, until(entry, &about, look))?;
    asked.answer = asked.answer.or(unnamed);
    Some(asked)
}

/// Whether an item was closed by the time, or with its cause. The person's own answer closes an item as answered.
fn closed(entry: &Entry) -> bool {
    matches!(
        entry.state(),
        State::Expired { .. } | State::Withdrawn { .. }
    )
}

/// The answer to an item that is in force. The one of a standing rule ends with its item: the person could not
/// overturn it any more, and nothing holds their work that they cannot see.
fn said(entry: &Entry) -> Option<&Given> {
    entry.answer().filter(|_| !closed(entry))
}

/// What the daemon keeps by which the list of the accounts says how the order uses each of them.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    /// The person's rules.
    pub using: &'a Using,
    /// The readings of the limits.
    pub limits: &'a Limits,
    /// The person's skips.
    pub skips: &'a Skips,
    /// The newest decision on each account.
    pub lasts: &'a Lasts,
    /// The items of the inbox.
    pub inbox: &'a Inbox,
}

impl Shown<'_> {
    /// What the list says of each account of `listed` at `at` ([`Known::ordered`]).
    pub fn ordered(
        &self,
        listed: limits::Known<'_>,
        live: &dyn Fn(AccountId) -> bool,
        at: Timestamp,
    ) -> Vec<Ordered> {
        let look = Look::new(at, self.using, listed, self.limits, self.skips);
        let known = Known::at(&look, self.inbox);
        known.ordered(self.lasts, live, at)
    }
}
