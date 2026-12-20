//! The readings of the status of a session (`session.status_read`), as the projection of cost
//! keeps them, and what the views of a session read of them.
//!
//! A reading is what the harness showed of a session at one moment, as on its status line, and
//! every fact of it is optional and stands by itself. So the latest reading that states a fact
//! gives it, by the point of the reading, its time and then its id, and a reading that states
//! nothing of a fact leaves it to the one before. The choice depends on the set of readings and
//! never on the order in which they came. A reading after the end of its session is a reading like
//! any other: it says how the session stood, which a harness may draw a moment after the end.
//!
//! The readings stand in for the requests of a session, and never beside them. A session that has
//! requests of its own, read by this build or not, takes its cost, its cache and its context from
//! them alone ([`super::lines`], [`crate::projections::cache`]). A session that has none, as one
//! started by hand that no source reports a request of, takes them from its readings:
//!
//! - **its cost** is the harness's own figure of the latest reading that states one: a running
//!   total of the session, its whole cost by the harness's prices, which is no sum of requests and
//!   counts none. It is an estimate, labelled API-equivalent as every cost is
//!   (`docs/concepts/cost.md`), and it makes one line of the session ([`Cost::status_cost`]);
//! - **its model** is that of the latest reading that states one, the model of that line;
//! - **its cache and its context**: [`Cost::cache`] and [`Cost::context`].

use std::collections::{BTreeMap, BTreeSet};

use hive_core::cost::Money;
use hive_core::event::session::StatusRead;
use hive_core::id::{AgentId, SessionId};
use hive_core::placement::DialSetting;

use super::{Cost, Point};

/// One reading of the status of a session, as the projection keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The reading.
    pub read: StatusRead,
}

/// The harness's figure of the cost of a session with no requests of its own, from the latest
/// reading that states one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatusCost<'c> {
    /// The point of that reading.
    pub point: Point,
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The figure.
    pub money: Money,
    /// The model of the latest reading of the session that states one.
    pub model: Option<&'c DialSetting>,
}

impl Cost {
    /// Whether a session has requests of its own: any request, whether or not this build reads
    /// it.
    pub fn has_requests(&self, session: SessionId) -> bool {
        self.chain(session)
            .is_some_and(|chain| !chain.requests.is_empty())
    }

    /// The readings of the status of a session, by their point, where the session has no requests
    /// of its own: `None` where it has, or where it has no reading.
    pub fn status_readings(&self, session: SessionId) -> Option<&BTreeMap<Point, Status>> {
        if self.has_requests(session) {
            return None;
        }
        self.readings.get(&session)
    }

    /// The sessions that have readings of their status and no requests of their own, by id.
    pub(crate) fn sessions_by_status(&self) -> impl Iterator<Item = SessionId> + '_ {
        self.readings
            .keys()
            .copied()
            .filter(|session| !self.has_requests(*session))
    }

    /// Of `sessions`, those that [`Cost::sessions_by_status`] gives, in its order.
    pub(crate) fn sessions_by_status_of<'s>(
        &'s self,
        sessions: &'s BTreeSet<SessionId>,
    ) -> impl Iterator<Item = SessionId> + 's {
        (sessions.iter().copied())
            .filter(|session| self.readings.contains_key(session) && !self.has_requests(*session))
    }

    /// The latest fact of a kind that the readings of a session with no requests of its own
    /// state, with the point of the reading that states it.
    pub(crate) fn latest_stated<'c, T>(
        &'c self,
        session: SessionId,
        fact: impl Fn(&'c StatusRead) -> Option<T>,
    ) -> Option<(Point, T)> {
        self.status_readings(session)?
            .iter()
            .rev()
            .find_map(|(point, status)| fact(&status.read).map(|fact| (*point, fact)))
    }

    /// The harness's figure of the cost of a session with no requests of its own, from the latest
    /// reading that states one, with the model of the latest reading that states one: `None` where
    /// the session has requests of its own or no reading states a figure.
    pub fn status_cost(&self, session: SessionId) -> Option<StatusCost<'_>> {
        let (point, money) = self.latest_stated(session, |read| read.harness_cost)?;
        let agent = self
            .readings
            .get(&session)
            .and_then(|readings| readings.get(&point))
            .and_then(|status| status.agent);
        let model = self
            .latest_stated(session, |read| read.model.as_ref())
            .map(|(_, model)| model);
        Some(StatusCost {
            point,
            agent,
            money,
            model,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use hive_core::cost::{CostError, Count, TokenClass};
    use hive_core::event::session::{CacheReading, Ended};
    use hive_core::event::{Data, Source};
    use hive_core::spine::{EndCause, Hosting};
    use hive_core::time::{Duration, Timestamp};

    use uuid::Uuid;

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::projections::cache::context::ContextState;
    use crate::projections::cache::view::CacheState;
    use crate::projections::cost::amounts::Amounts;
    use crate::projections::cost::day::Zone;
    use crate::projections::cost::sample::{
        AN_HOUR, FIVE_MINUTES, Log, Place, cost, dial, lifetime, money, prices, projected, store,
        time, tokens,
    };
    use crate::projections::cost::spine::Spine;
    use crate::projections::tree::Tree;

    /// A reading that states nothing, which a test fills, in the shape that the adapter of the
    /// status line writes (`crates/hive-claude/src/statusline/mod.rs`, with invented values).
    pub(crate) fn nothing() -> StatusRead {
        StatusRead {
            harness_version: None,
            model: None,
            effort: None,
            harness_cost: None,
            context: None,
            context_window: None,
            limits: Vec::new(),
            cache: None,
            profile: None,
        }
    }

    /// A reading of the status of the session of a place at a second, from the status line.
    pub(crate) fn status(log: &mut Log, second: u64, place: Place, read: StatusRead) -> Uuid {
        let tree = (place.run, Some(place.agent), Some(place.session), None);
        log.event(
            second,
            Source::StatusLine,
            tree,
            None,
            Data::SessionStatusRead(read),
        )
    }

    /// One run with one agent in one session of its own, started by hand: no source reports a
    /// request of it.
    fn by_hand(log: &mut Log, place: Place) {
        log.run(0, 1);
        log.agent(0, (1, 1), None, None, Hosting::OwnSession);
        log.session(1, place);
    }

    /// A reading that states the harness's figure and the model.
    fn figure(micros: u64, model: Option<&str>) -> StatusRead {
        StatusRead {
            harness_cost: Some(money(micros)),
            model: model.map(dial),
            ..nothing()
        }
    }

    /// The tree and the cost of a log.
    fn both(texts: &[String]) -> (Tree, Cost) {
        (projected(Tree::default(), texts), cost(texts))
    }

    /// A time some milliseconds after a second of the tests.
    fn after(second: u64, millis: u64) -> Timestamp {
        time(second)
            .checked_add(Duration::from_millis(millis).expect("a duration"))
            .expect("a time")
    }

    #[test]
    fn a_session_without_requests_costs_the_figure_of_its_latest_reading() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        by_hand(&mut log, place);
        status(&mut log, 10, place, figure(31_000, Some("model-a")));
        status(&mut log, 20, place, figure(42_000, None));
        // A later reading that states a model and no figure.
        status(
            &mut log,
            30,
            place,
            StatusRead {
                model: Some(dial("model-b")),
                ..nothing()
            },
        );
        let (tree, cost) = both(&log.texts);
        assert_eq!(
            cost.session_amounts(place.session),
            Amounts {
                money: 42_000,
                ..Amounts::default()
            },
            "the figure of the latest reading that states one, the harness's running total, never a sum of readings and no request: Cost::status_cost in crates/hive-store/src/projections/cost/status.rs"
        );
        let lines = cost.lines(&Spine::of(&tree), &[]);
        assert_eq!(lines.waiting, Amounts::default());
        assert_eq!(lines.lines.len(), 1, "one line of the figure");
        let line = &lines.lines[0];
        assert_eq!(
            (
                line.agent,
                line.session,
                line.amounts.money,
                line.amounts.requests
            ),
            (place.agent, place.session, 42_000, 0),
            "the line holds the figure under the agent of the session: Cost::lines in crates/hive-store/src/projections/cost/lines.rs"
        );
        assert_eq!(
            (line.model.clone(), line.day, line.last_at),
            (Some(dial("model-b")), Zone::utc().day(time(20)), time(20)),
            "the model of the latest reading that states one, on the day and at the time of the reading of the figure"
        );
        check_order_of_arrival(
            store,
            || Cost::new(prices(), Zone::utc()),
            Cost::clone,
            &log.texts,
        );
    }

    #[test]
    fn a_reading_never_adds_to_the_requests_of_its_session() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        by_hand(&mut log, place);
        status(&mut log, 10, place, figure(90_000, Some("model-a")));
        let (tree, alone) = both(&log.texts);
        assert_eq!(alone.session_amounts(place.session).money, 90_000);
        assert_eq!(alone.lines(&Spine::of(&tree), &[]).lines.len(), 1);
        // A request of the session comes, as from a transcript that is imported later: 10 tokens
        // of input at 3 micro-dollars and 10 of output at 15.
        log.request(5, place, "model-a", tokens(10, 10, 0, &[]), None);
        let (tree, cost) = both(&log.texts);
        let amounts = cost.session_amounts(place.session);
        assert_eq!(
            (amounts.money, amounts.requests),
            (180, 1),
            "the session's requests make its cost, and the figure of its reading adds nothing to them: Cost::session_amounts in crates/hive-store/src/projections/cost/lines.rs"
        );
        let lines = cost.lines(&Spine::of(&tree), &[]);
        assert_eq!(lines.lines.len(), 1, "the line of the request alone");
        assert_eq!(
            (
                lines.lines[0].amounts.money,
                lines.lines[0].amounts.requests
            ),
            (180, 1)
        );
        assert!(cost.status_readings(place.session).is_none());
        check_order_of_arrival(
            store,
            || Cost::new(prices(), Zone::utc()),
            Cost::clone,
            &log.texts,
        );
    }

    #[test]
    fn a_figure_waits_while_its_session_does_not_count_and_counts_after_its_end() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.agent(0, (1, 1), None, None, Hosting::OwnSession);
        log.session(1, place);
        status(&mut log, 10, place, figure(5_000, None));
        let (tree, cost) = both(&log.texts);
        let waiting = cost.lines(&Spine::of(&tree), &[]);
        assert!(
            waiting.lines.is_empty(),
            "no line while the run has not started"
        );
        assert_eq!(
            waiting.waiting.money, 5_000,
            "the figure waits as a request does"
        );
        log.run(0, 1);
        let tree = (place.run, Some(place.agent), Some(place.session), None);
        let end = Ended {
            cause: EndCause::Closed {},
            harness_id: None,
        };
        log.event(20, Source::Hook, tree, None, end.into());
        // A reading a moment after the end, as a harness may draw one.
        status(&mut log, 21, place, figure(6_000, None));
        let (tree, cost) = both(&log.texts);
        let lines = cost.lines(&Spine::of(&tree), &[]);
        assert_eq!(lines.waiting, Amounts::default());
        assert_eq!(
            (lines.lines.len(), lines.lines[0].amounts.money),
            (1, 6_000),
            "a reading after the end of its session is a reading like any other"
        );
    }

    #[test]
    fn a_session_without_requests_shows_the_cache_of_its_latest_reading() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        by_hand(&mut log, place);
        let five = lifetime(FIVE_MINUTES);
        let warm = |expires: u64| CacheReading::Warm {
            expires_at: Some(time(expires)),
            lifetime: Some(five),
        };
        status(
            &mut log,
            10,
            place,
            StatusRead {
                model: Some(dial("model-a")),
                context: Some(Count::new(40_000).expect("a count")),
                cache: Some(warm(310)),
                ..nothing()
            },
        );
        let projection = cost(&log.texts);
        // 40,000 tokens written for five minutes at $3.75 a million: $0.15.
        let warm_card = CacheState {
            warm: true,
            lifetime: five,
            cold_at: time(310),
            left: Duration::from_millis(1).expect("a duration"),
            cold_start: Ok(money(150_000)),
        };
        assert_eq!(
            projection.cache(place.session, after(309, 999)),
            Some(warm_card.clone()),
            "a warm reading counts down to its expiry: Cost::status_cache in crates/hive-store/src/projections/cache/view.rs"
        );
        assert_eq!(
            projection
                .cache(place.session, time(310))
                .map(|card| card.warm),
            Some(false),
            "and is cold at it"
        );
        // A cold reading before the expiry: the cache went cold early, as on a change of model.
        status(
            &mut log,
            100,
            place,
            StatusRead {
                cache: Some(CacheReading::Cold {}),
                ..nothing()
            },
        );
        assert_eq!(
            cost(&log.texts).cache(place.session, time(120)),
            Some(CacheState {
                warm: false,
                cold_at: time(100),
                left: Duration::ZERO,
                ..warm_card
            }),
            "a cold reading is cold from the earlier of its time and the expiry of the warm one before it"
        );
        // A warm reading that does not say when it goes cold gives no card.
        status(
            &mut log,
            200,
            place,
            StatusRead {
                cache: Some(CacheReading::Warm {
                    expires_at: None,
                    lifetime: Some(five),
                }),
                ..nothing()
            },
        );
        assert_eq!(cost(&log.texts).cache(place.session, time(201)), None);
    }

    #[test]
    fn the_next_message_after_a_reading_of_a_model_without_a_price_has_an_unknown_cost() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        by_hand(&mut log, place);
        let hour = lifetime(AN_HOUR);
        status(
            &mut log,
            10,
            place,
            StatusRead {
                model: Some(dial("model-z")),
                context: Some(Count::new(40_000).expect("a count")),
                cache: Some(CacheReading::Warm {
                    expires_at: Some(time(3_610)),
                    lifetime: Some(hour),
                }),
                ..nothing()
            },
        );
        let card = cost(&log.texts)
            .cache(place.session, time(20))
            .expect("a card");
        assert!(card.warm);
        assert!(card.cold_start.is_err(), "the table prices no model-z");
        // A reading that states no model leaves the cost of the next message unknown.
        let mut log = Log::new();
        by_hand(&mut log, place);
        status(
            &mut log,
            10,
            place,
            StatusRead {
                context: Some(Count::new(40_000).expect("a count")),
                cache: Some(CacheReading::Warm {
                    expires_at: Some(time(3_610)),
                    lifetime: Some(hour),
                }),
                ..nothing()
            },
        );
        assert_eq!(
            cost(&log.texts)
                .cache(place.session, time(20))
                .map(|card| card.cold_start),
            Some(Err(CostError::NoPrice(TokenClass::CacheWrite {
                lifetime: hour
            })))
        );
    }

    #[test]
    fn a_session_without_requests_shows_the_context_of_its_latest_reading() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        by_hand(&mut log, place);
        status(
            &mut log,
            10,
            place,
            StatusRead {
                model: Some(dial("model-a")),
                context: Some(Count::new(50_000).expect("a count")),
                ..nothing()
            },
        );
        let window = |model: &DialSetting| {
            (*model == dial("model-a")).then(|| Count::new(200_000).expect("a count"))
        };
        assert_eq!(
            cost(&log.texts).context(place.session, &window),
            Some(ContextState {
                tokens: Count::new(50_000).expect("a count"),
                window: Some(Count::new(200_000).expect("a count")),
                share: Some(hive_core::account::Share::per_million(250_000).expect("a share")),
            }),
            "the window that the reading knows of the reading's model: Cost::context in crates/hive-store/src/projections/cache/context.rs"
        );
        // A later reading that reports the window of the session, and no context.
        status(
            &mut log,
            20,
            place,
            StatusRead {
                context_window: Some(Count::new(1_000_000).expect("a count")),
                ..nothing()
            },
        );
        assert_eq!(
            cost(&log.texts).context(place.session, &window),
            Some(ContextState {
                tokens: Count::new(50_000).expect("a count"),
                window: Some(Count::new(1_000_000).expect("a count")),
                share: Some(hive_core::account::Share::per_million(50_000).expect("a share")),
            }),
            "the window that the harness reports stands before the one the reading knows"
        );
        // A request of the session: its context is that of its requests alone.
        log.request(30, place, "model-a", tokens(700, 10, 0, &[]), None);
        assert_eq!(
            cost(&log.texts)
                .context(place.session, &window)
                .map(|context| context.tokens),
            Some(Count::new(700).expect("a count"))
        );
    }
}
