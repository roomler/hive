//! The job `cache`, the watch of the caches (`docs/concepts/cache.md`): for each session whose cache
//! is warm, a timer shortly before it goes cold. When it fires, the job weighs a request that keeps
//! the cache warm by [`super::keepalive`] and asks the daemon to make it where the settings allow it
//! and it is worth it; otherwise the cache goes cold and the firing is idle. The request is B32's,
//! which the daemon asks; until its seam joins, the daemon answers that it is not built.
//!
//! Where the settings do not allow it to keep a cache warm (`keep_warm`), the job wants no timer,
//! since no firing of it could do anything. Otherwise it wants one timer for each session that has
//! not ended and whose cache is warm at the look, standing at the session, of no key, and due
//! [`BEFORE_COLD_MS`] before the cache goes cold. A cache whose time to go cold moves has its timer
//! replaced, and one that went cold has its live timer cancelled as unwanted. A timer that fired at
//! its due time is not set again, so a cache that was not kept warm gets no second timer before it
//! goes cold.
//!
//! At a firing the job keeps the cache warm only where all of these hold:
//!
//! - the settings allow it (`keep_warm`);
//! - the session waits on the person: its state, as the tree has it, is `waiting`, for a
//!   permission or the answer to a question, which are the needs-you items of a session;
//! - the cache is still warm, and the projection of the cost prices both a read of the context from
//!   the cache and the cold start (`CacheState::cold_start`);
//! - [`super::keepalive::worth_another`] agrees, given the requests made for the same wait: the
//!   firings of the job at the session, since it began to wait, that ran.
//!
//! It reads the tree and the activity of the sessions and the projection of the cost
//! (`hive_store`), and, at a firing, the book of the timers, which the daemon follows among its
//! projections. Where the daemon follows one of them not, the job wants no timer, or keeps no cache
//! warm: it never makes a request whose count it cannot see.

use hive_core::cost::{Billing, BillingFields, Money, TokenCountFields, TokenCounts};
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, State};

use super::handoff::sessions;
use super::keepalive::worth_another;
use super::settings::Settings;
use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Done, Run};
use crate::timers::plan::{Firing, Want, Wish};
use crate::timers::record::{JobName, TimerOutcome};

/// The name of the job.
pub const NAME: &str = "cache";

/// How long before a cache goes cold its timer is due: room for one request to reach the
/// provider.
pub const BEFORE_COLD_MS: u64 = 30_000;

/// The job `cache`.
#[derive(Clone, Copy, Debug)]
pub struct Cache {
    keep_warm: bool,
}

impl Cache {
    /// The job, which keeps a cache warm only where the settings allow it.
    pub fn of(settings: &Settings) -> Self {
        Self {
            keep_warm: settings.cache.keep_warm,
        }
    }

    /// When the timer of a cache that goes cold at `cold_at` is due.
    pub fn due(cold_at: Timestamp) -> Timestamp {
        let before = i64::try_from(BEFORE_COLD_MS).unwrap_or(i64::MAX);
        Timestamp::from_unix_millis(cold_at.unix_millis().saturating_sub(before)).unwrap_or(cold_at)
    }

    /// A timer for each session that has not ended and whose cache is warm at `now`, in the order
    /// of the ids of the sessions.
    pub fn wishes(seen: &Followers, now: Timestamp) -> Vec<Wish> {
        let (Some(tree), Some(activity), Some(cost)) = (
            seen.get::<Tree>(),
            seen.get::<Activity>(),
            seen.get::<Cost>(),
        ) else {
            return Vec::new();
        };
        sessions(tree, activity)
            .into_iter()
            .filter_map(|(place, _)| {
                let cache = cost.cache(place.session?, now)?;
                cache.warm.then(|| Wish {
                    place,
                    key: None,
                    due: Self::due(cache.cold_at),
                })
            })
            .collect()
    }

    /// Whether a firing of the job at a session at `now` keeps its cache warm, by the rules of
    /// the module.
    pub fn keeps_warm(&self, session: SessionId, seen: &Followers, now: Timestamp) -> bool {
        if !self.keep_warm {
            return false;
        }
        let (Some(tree), Some(activity), Some(cost), Some(book)) = (
            seen.get::<Tree>(),
            seen.get::<Activity>(),
            seen.get::<Cost>(),
            seen.get::<Book>(),
        ) else {
            return false;
        };
        let Some(waits) = tree
            .states(session, activity)
            .last()
            .filter(|last| last.state == State::Waiting)
            .map(|last| last.since)
        else {
            return false;
        };
        let Some((read, cold)) = prices(cost, session, now) else {
            return false;
        };
        let name = self.name();
        let made = book
            .fired(&name)
            .into_iter()
            .filter(|(_, fired)| fired.began >= waits && fired.outcome == TimerOutcome::Ran)
            .filter(|(_, fired)| {
                book.entry(fired.timer)
                    .is_some_and(|entry| entry.place.session == Some(session))
            })
            .count();
        let made = u32::try_from(made).unwrap_or(u32::MAX);
        worth_another(true, made, read, cold)
    }
}

/// The price at `now` of one read of the context of a session from its cache and of the cold
/// start, where the cache is warm and the projection of the cost prices both. The read is priced
/// as the cold start is: by the model of the request that moved the clock last and the last
/// request of that model, under its conditions, for the context of the session.
fn prices(cost: &Cost, session: SessionId, now: Timestamp) -> Option<(Money, Money)> {
    let cache = cost.cache(session, now).filter(|cache| cache.warm)?;
    let cold = cache.cold_start.ok()?;
    let (_, moved) = cost
        .chain(session)?
        .requests
        .iter()
        .rev()
        .find(|(_, request)| {
            request.clock.is_some()
                && (!request.tokens.cache_write.is_empty() || request.tokens.cache_read.get() > 0)
        })?;
    let model = moved.model.as_ref()?;
    let (_, request) = cost
        .chain(session)?
        .requests
        .iter()
        .rev()
        .find(|(_, request)| request.model.as_ref() == Some(model))?;
    let context = cost.context(session, &|_| None)?.tokens;
    let tokens = TokenCounts::new(TokenCountFields {
        cache_read: context,
        ..TokenCountFields::default()
    })
    .ok()?;
    let billing = Billing::new(BillingFields {
        conditions: request.billing.conditions.clone(),
        uses: Vec::new(),
    })
    .ok()?;
    let read = cost.prices().cost(model, now, &tokens, &billing).ok()?;
    Some((read, cold))
}

impl Job for Cache {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = book;
        if !self.keep_warm {
            return Want::These(Vec::new());
        }
        Want::These(Self::wishes(seen, now))
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        match firing.place.session {
            Some(session) if self.keeps_warm(session, seen, now) => ask(Ask::KeepWarm(session)),
            _ => Run::Done(Done::idle()),
        }
    }
}
