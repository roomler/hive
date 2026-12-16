//! The cache of a session as its card shows it: warm or cold, the time left, the lifetime the
//! harness wrote with, and what the next message costs on a cold cache (`CacheView` of the API).
//!
//! The card shows the clock that a request of the session moved last, whichever its model: the
//! clock of the model of the last request that wrote to its cache, or that read from it and so
//! renewed its clock (the decision D19 of the block). A request that touches no cache, such as a call of another
//! model that the harness makes between turns for a title, moves no clock and leaves the card as
//! it was; so does a request that this build does not read. Where the session keeps to one model,
//! as every sample does, that is the clock of the session. The card is `None` only where no
//! request of the session wrote to a cache. The lifetime is that clock's.
//!
//! The next message on a cold cache writes the context of the session again
//! ([`super::context`]) to the cache of that clock's model: the reading prices that write by that
//! model, the context after the last request of that model, or what a later compaction states it
//! left, with the clock's lifetime, under that request's conditions and without its uses, such as
//! a web search, which were its own; and at the time of the reading, since that is when the next
//! message would come. A context of no tokens writes nothing and costs nothing.
//!
//! A session that has no requests of its own shows the cache as the latest reading of its status
//! that states one says it ([`crate::projections::cost::status`]): a warm cache that names when it
//! goes cold and its lifetime counts down to that time, and a cold one shows cold, with the
//! lifetime of the latest warm reading before it, gone cold at the earlier of that reading's
//! expiry and the time of the cold reading. A reading without what the card needs, a warm one
//! that does not name its expiry or its lifetime, or a cold one with no such warm reading before
//! it, gives no card. The next message on a cold cache writes the context of the latest reading
//! that states one, by the model of the latest reading that states one, under no condition; where
//! either is unknown, so is its cost.

use hive_core::cost::{
    Billing, BillingFields, CacheLifetime, CacheWrite, Condition, CostError, Count, Money,
    TokenClass, TokenCountFields, TokenCounts,
};
use hive_core::event::session::CacheReading;
use hive_core::id::SessionId;
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};

use super::clock::Clock;
use super::context::{context_after, read_requests};
use crate::projections::cost::{Cost, Request};

/// The cache of a session at the time of a reading.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CacheState {
    /// Whether the cache is warm at the time of the reading.
    pub warm: bool,
    /// The lifetime of the write that set the clock.
    pub lifetime: CacheLifetime,
    /// The time it goes cold, or went cold.
    pub cold_at: Timestamp,
    /// The time left, nothing once cold.
    pub left: Duration,
    /// What the next message costs on a cold cache: writing the context of the session to the
    /// cache of the clock's model again with the clock's lifetime, under the conditions of the
    /// last request of that model, without its uses, priced at the time of the reading. Its error where the
    /// table prices no such write.
    pub cold_start: Result<Money, CostError>,
}

impl Cost {
    /// The cache of a session at `at`: the clock that a request of the session moved last, as the
    /// last request of its model left it, or `None` where no request of the session wrote to a
    /// cache.
    ///
    /// A session with no requests of its own shows the cache of its readings, as the module says.
    pub fn cache(&self, session: SessionId, at: Timestamp) -> Option<CacheState> {
        if !self.has_requests(session) {
            return self.status_cache(session, at);
        }
        let chain = self.chain(session)?;
        let (_, moved) = read_requests(chain)
            .rev()
            .find(|(_, request)| moved(request))?;
        let model = moved.model.as_ref()?;
        let (point, request) = read_requests(chain)
            .rev()
            .find(|(_, request)| request.model.as_ref() == Some(model))?;
        let clock = request.clock?;
        let context = context_after(chain, *point, request);
        Some(CacheState {
            warm: clock.warm_at(at),
            lifetime: clock.lifetime,
            cold_at: clock.cold_at,
            left: clock.left_at(at),
            cold_start: self.written_again(
                &request.billing.conditions,
                model,
                context,
                clock.lifetime,
                at,
            ),
        })
    }

    /// The cache of a session with no requests of its own at `at`, as the latest reading of its
    /// status that states one says it, or `None` where that reading gives no card.
    fn status_cache(&self, session: SessionId, at: Timestamp) -> Option<CacheState> {
        let readings = self.status_readings(session)?;
        let (point, cache) = self.latest_stated(session, |read| read.cache.as_ref())?;
        let warm_clock = |cache: &CacheReading| match cache {
            CacheReading::Warm {
                expires_at: Some(cold_at),
                lifetime: Some(lifetime),
            } => Some(Clock {
                lifetime: *lifetime,
                cold_at: *cold_at,
            }),
            _ => None,
        };
        let clock = match cache {
            CacheReading::Warm { .. } => warm_clock(cache)?,
            CacheReading::Cold {} => {
                let before = readings
                    .range(..point)
                    .rev()
                    .find_map(|(_, status)| status.read.cache.as_ref().and_then(warm_clock))?;
                Clock {
                    lifetime: before.lifetime,
                    cold_at: before.cold_at.min(point.0),
                }
            }
        };
        let context = self.latest_stated(session, |read| read.context);
        let model = self.latest_stated(session, |read| read.model.as_ref());
        let cold_start = match (model, context) {
            (Some((_, model)), Some((_, context))) => {
                self.written_again(&[], model, u128::from(context.get()), clock.lifetime, at)
            }
            _ => Err(CostError::NoPrice(TokenClass::CacheWrite {
                lifetime: clock.lifetime,
            })),
        };
        Some(CacheState {
            warm: clock.warm_at(at),
            lifetime: clock.lifetime,
            cold_at: clock.cold_at,
            left: clock.left_at(at),
            cold_start,
        })
    }

    /// The price at `at` of writing a context of some tokens to the cache with a lifetime, under
    /// the conditions of the last request, without its uses.
    fn written_again(
        &self,
        conditions: &[Condition],
        model: &DialSetting,
        context: u128,
        lifetime: CacheLifetime,
        at: Timestamp,
    ) -> Result<Money, CostError> {
        if context == 0 {
            return Ok(Money::ZERO);
        }
        let tokens = Count::<1>::new(u64::try_from(context).map_err(|_| CostError::TooLarge)?)?;
        let written = TokenCounts::new(TokenCountFields {
            cache_write: vec![CacheWrite { lifetime, tokens }],
            ..TokenCountFields::default()
        })?;
        let billing = Billing::new(BillingFields {
            conditions: conditions.to_vec(),
            uses: Vec::new(),
        })?;
        self.prices().cost(model, at, &written, &billing)
    }
}

/// Whether a request moved the clock of its model: it wrote to the cache, or it read from it and
/// renewed a clock that was there. A request that this build does not read has no clock.
fn moved(request: &Request) -> bool {
    request.clock.is_some()
        && (!request.tokens.cache_write.is_empty() || request.tokens.cache_read.get() > 0)
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{Condition, UseCount};

    use crate::projections::cost::Unpriced;

    use super::*;
    use crate::projections::cost::sample::{
        AN_HOUR, FIVE_MINUTES, Log, Place, cost, external, later_version, lifetime, money,
        session_id, time, tokens,
    };

    /// A millisecond before a time of the tests.
    fn just_before(second: u64) -> Timestamp {
        time(second - 1)
            .checked_add(Duration::from_millis(999).expect("a duration"))
            .expect("a time")
    }

    /// A billing under conditions and with uses, each by its name.
    fn billing(conditions: &[(&str, &str)], uses: &[&str]) -> Billing {
        Billing::new(BillingFields {
            conditions: conditions
                .iter()
                .map(|(name, setting)| Condition {
                    name: external(name),
                    setting: external(setting),
                })
                .collect(),
            uses: uses
                .iter()
                .map(|unit| UseCount {
                    unit: external(unit),
                    count: Count::new(1).expect("a count"),
                })
                .collect(),
        })
        .expect("a billing")
    }

    #[test]
    fn the_next_message_on_a_cold_cache_writes_the_context_again() {
        let mut log = Log::new();
        let (five, hour, used, fast) = (
            Place::of(1, 1, 1),
            Place::of(1, 1, 2),
            Place::of(1, 1, 3),
            Place::of(1, 1, 4),
        );
        // A context of 42,000 tokens, written for five minutes: $3.75 a million at the prices of
        // the tests, so $0.1575 to write it again.
        let written = tokens(2_000, 800, 0, &[(FIVE_MINUTES, 40_000)]);
        log.request(0, five, "model-a", written.clone(), None);
        // The same context written for an hour: $6 a million.
        log.request(
            0,
            hour,
            "model-a",
            tokens(1_000, 0, 0, &[(AN_HOUR, 41_000)]),
            None,
        );
        // A request with a use that the prices do not know, and one under a condition that they
        // do not know.
        let search = billing(&[], &["web_search_requests"]);
        let speed = billing(&[("speed", "fast")], &[]);
        log.billed(0, used, "model-a", written.clone(), search, None);
        log.billed(0, fast, "model-a", written, speed, None);
        let projection = cost(&log.texts);
        let read = |session: SessionId, at: Timestamp| {
            projection
                .cache(session, at)
                .expect("the session wrote to the cache")
        };
        assert_eq!(
            read(five.session, just_before(300)),
            CacheState {
                warm: true,
                lifetime: lifetime(FIVE_MINUTES),
                cold_at: time(300),
                left: Duration::from_millis(1).expect("a duration"),
                cold_start: Ok(money(157_500)),
            },
            "a millisecond before the lifetime ends the cache is warm with a millisecond left"
        );
        assert_eq!(
            read(five.session, time(300)),
            CacheState {
                warm: false,
                lifetime: lifetime(FIVE_MINUTES),
                cold_at: time(300),
                left: Duration::ZERO,
                cold_start: Ok(money(157_500)),
            },
            "at the end of its lifetime the cache is cold, and the next message writes the 42,000 tokens of the context again: Cost::cache in crates/hive-store/src/projections/cache/view.rs"
        );
        assert_eq!(
            read(hour.session, time(4000)).cold_start,
            Ok(money(252_000)),
            "the context is written again with the lifetime of the clock, an hour"
        );
        assert_eq!(
            (
                projection
                    .chain(used.session)
                    .and_then(|chain| chain.requests.values().next())
                    .map(|request| request.cost.clone()),
                read(used.session, time(400)).cold_start
            ),
            (
                Some(Err(Unpriced::Price(CostError::NoUsePrice(external(
                    "web_search_requests"
                ))))),
                Ok(money(157_500))
            ),
            "the use of the last request was its own, and writing the context again leaves it out"
        );
        assert!(
            matches!(
                read(fast.session, time(400)).cold_start,
                Err(CostError::UnknownCondition(_))
            ),
            "the next message runs under the conditions of the last request, which the prices of the tests do not know"
        );
        // A compaction that states what it left: the next message writes that context.
        log.compacted(10, five, Some(2_500));
        assert_eq!(
            cost(&log.texts)
                .cache(five.session, time(400))
                .map(|cache| cache.cold_start),
            Some(Ok(money(9_375))),
            "after a compaction the next message writes the 2,500 tokens it left"
        );
    }

    #[test]
    fn a_session_that_wrote_nothing_has_no_cache() {
        let mut log = Log::new();
        let (plain, mixed) = (Place::of(1, 1, 1), Place::of(1, 1, 2));
        // A request that this build does not read, alone in its session.
        let unread = Place::of(1, 1, 3);
        log.request(
            1,
            unread,
            "model-a",
            tokens(0, 10, 0, &[(FIVE_MINUTES, 1_000)]),
            None,
        );
        let last = log.texts.len() - 1;
        log.texts[last] = later_version(&log.texts[last]);
        log.request(1, plain, "model-a", tokens(1_000, 10, 0, &[]), None);
        // A read with no clock before it renews nothing.
        log.request(2, plain, "model-a", tokens(1_000, 10, 500, &[]), None);
        log.request(
            1,
            mixed,
            "model-a",
            tokens(0, 10, 0, &[(FIVE_MINUTES, 1_000)]),
            None,
        );
        log.request(2, mixed, "model-b", tokens(1_000, 10, 0, &[]), None);
        let projection = cost(&log.texts);
        assert_eq!(
            [plain.session, unread.session, session_id(9)]
                .map(|session| projection.cache(session, time(3))),
            [None, None, None],
            "a session whose requests wrote nothing has no cache, nor one whose only write this build does not read, nor one that the projection does not know: Cost::cache in crates/hive-store/src/projections/cache/view.rs"
        );
        // The last request of the mixed session is of a model that wrote nothing in it, and
        // touched no cache: the card shows the clock of the first model.
        assert_eq!(
            projection
                .cache(mixed.session, time(3))
                .map(|cache| (cache.warm, cache.cold_at)),
            Some((true, time(301)))
        );
        // A request of the first model again: its clock, renewed by the read.
        log.request(3, mixed, "model-a", tokens(10, 10, 1_000, &[]), None);
        assert_eq!(
            cost(&log.texts)
                .cache(mixed.session, time(4))
                .map(|cache| (cache.warm, cache.cold_at)),
            Some((true, time(303))),
            "the card shows the clock that its read renewed"
        );
    }
    /// The main model writes the context at second 0, and at second 10 the harness makes its own
    /// call of another model between turns, which touches no cache. The card shows the clock of
    /// the main model, and the next message on a cold cache writes the context of the main model
    /// again, at its prices.
    #[test]
    fn a_request_that_touches_no_cache_leaves_the_card() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.request(
            0,
            place,
            "model-a",
            tokens(2_000, 800, 0, &[(FIVE_MINUTES, 40_000)]),
            None,
        );
        log.request(10, place, "model-b", tokens(300, 20, 0, &[]), None);
        let projection = cost(&log.texts);
        let warm = projection.cache(place.session, time(20));
        assert_eq!(
            warm,
            Some(CacheState {
                warm: true,
                lifetime: lifetime(FIVE_MINUTES),
                cold_at: time(300),
                left: Duration::from_millis(280_000).expect("a duration"),
                cold_start: Ok(money(157_500)),
            }),
            "the card shows the clock that a request moved last, whichever its model: Cost::cache in crates/hive-store/src/projections/cache/view.rs"
        );
        assert_eq!(
            projection
                .cache(place.session, time(300))
                .map(|cache| (cache.warm, cache.cold_start)),
            Some((false, Ok(money(157_500)))),
            "cold at 300 seconds, and the cold start writes the 42,000 tokens of the main model at its prices"
        );
        // A request that this build does not read leaves the card too.
        log.request(
            15,
            place,
            "model-b",
            tokens(0, 10, 0, &[(AN_HOUR, 9_000)]),
            None,
        );
        let last = log.texts.len() - 1;
        log.texts[last] = later_version(&log.texts[last]);
        assert_eq!(cost(&log.texts).cache(place.session, time(20)), warm);
    }

    /// Two models of one session write to their caches: the card follows the clock that a request
    /// moved last, and goes back.
    #[test]
    fn the_card_follows_the_clock_that_moved_last() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.request(
            0,
            place,
            "model-a",
            tokens(2_000, 800, 0, &[(FIVE_MINUTES, 40_000)]),
            None,
        );
        log.request(
            10,
            place,
            "model-b",
            tokens(1_000, 10, 0, &[(AN_HOUR, 9_000)]),
            None,
        );
        let card = |log: &Log, second: u64| {
            cost(&log.texts)
                .cache(place.session, time(second))
                .map(|cache| (cache.lifetime, cache.cold_at, cache.cold_start))
        };
        // The second model wrote last: its clock of an hour, and its context of 10,000 tokens
        // written again for an hour at $2 a million.
        assert_eq!(
            card(&log, 20),
            Some((lifetime(AN_HOUR), time(3_610), Ok(money(20_000))))
        );
        // The first model reads its cache, which renews its clock: the card goes back to it.
        log.request(30, place, "model-a", tokens(100, 10, 42_000, &[]), None);
        assert_eq!(
            card(&log, 40),
            Some((lifetime(FIVE_MINUTES), time(330), Ok(money(157_875)))),
            "the card goes back to the clock that a read renewed last"
        );
        // A request of the second model that touches no cache leaves it there.
        log.request(50, place, "model-b", tokens(500, 10, 0, &[]), None);
        assert_eq!(
            card(&log, 60),
            Some((lifetime(FIVE_MINUTES), time(330), Ok(money(157_875))))
        );
        // A compaction after the last request of the first model states what it left: the next
        // message on a cold cache writes that context.
        log.compacted(55, place, Some(4_000));
        assert_eq!(
            card(&log, 60),
            Some((lifetime(FIVE_MINUTES), time(330), Ok(money(15_000))))
        );
    }
}
