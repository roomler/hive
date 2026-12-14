//! The cache clock and the context against the golden logs and the simulated clock.

use std::path::Path;

use hive_api::contract::views::{CacheView, ContextView, CostSum};
use hive_core::clock::{Clock, Draw, SimulatedClock};
use hive_core::cost::{
    Billing, CacheLifetime, CacheWrite, CostError, Count, Money, PriceTable, PriceTableFields,
    TokenClass, TokenCountFields, TokenCounts, TokenRow,
};
use hive_core::event::{Event, EventFields, EventId, Source, model_request};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Position, Store, StoreId, Writer, catch_up};
use hive_store::projections::cache::context::ContextState;
use hive_store::projections::cache::view::CacheState;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::GoldenLog;

use super::world::{self, World};

/// The name of the folder of a golden log.
fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A count of a golden log, which lies within the bounds of the API.
fn count(number: u64) -> Count {
    Count::new(number).expect("the counts of a golden log lie within the bounds of the API")
}

/// An amount as the API writes it: its money, or one request of unknown cost.
fn cost_sum(cost: &Result<Money, CostError>) -> CostSum {
    match cost {
        Ok(money) => CostSum {
            money: *money,
            unpriced: Count::ZERO,
        },
        Err(_) => CostSum {
            money: Money::ZERO,
            unpriced: count(1),
        },
    }
}

/// The cache of a session as the API writes it.
fn cache_view(cache: &CacheState) -> CacheView {
    CacheView {
        warm: cache.warm,
        lifetime: cache.lifetime.duration(),
        cold_at: cache.cold_at,
        cold_start: cost_sum(&cache.cold_start),
    }
}

/// The context of a session as the API writes it.
fn context_view(context: ContextState) -> ContextView {
    ContextView {
        tokens: context.tokens,
        window: context.window,
        share: context.share,
    }
}

/// The tree and the cost of the first `after` events of a log, in its world.
fn tree_and_cost(log: &GoldenLog, after: u32, world: &World) -> (Tree, Cost) {
    let store = world::store(log, after);
    (
        world::rebuilt(Tree::default(), &store),
        world::rebuilt(Cost::new(world.prices.clone(), world.zone.clone()), &store),
    )
}

/// The rows of a test that writes requests: a run, an agent and a session, and a model with both
/// lifetimes of a write to the cache.
struct Requests {
    node: NodeId,
    run: RunId,
    agent: AgentId,
    session: SessionId,
    made: u16,
}

impl Requests {
    fn new(at: Timestamp) -> Self {
        let random = |of: u8| {
            let mut random = [0; RANDOM_BYTES];
            random[0] = of;
            random
        };
        Self {
            node: NodeId::new(at, random(1)),
            run: RunId::new(at, random(2)),
            agent: AgentId::new(at, random(3)),
            session: SessionId::new(at, random(4)),
            made: 0,
        }
    }

    /// A request at a time that writes a thousand tokens to the cache with a lifetime, or that
    /// reads them where no lifetime is given.
    fn request(&mut self, at: Timestamp, lifetime: Option<CacheLifetime>) -> String {
        self.made += 1;
        let mut random = [9; RANDOM_BYTES];
        random[1..3].copy_from_slice(&self.made.to_be_bytes());
        let thousand = Count::new(1_000).expect("a count");
        let tokens = TokenCounts::new(TokenCountFields {
            input: Count::new(10).expect("a count"),
            output: Count::new(10).expect("a count"),
            cache_read: if lifetime.is_none() {
                thousand
            } else {
                Count::ZERO
            },
            cache_write: lifetime
                .map(|lifetime| CacheWrite {
                    lifetime,
                    tokens: Count::new(1_000).expect("a count"),
                })
                .into_iter()
                .collect(),
        })
        .expect("a count of tokens");
        let data = model_request::Completed {
            harness_id: None,
            model: model(),
            tokens,
            billing: Billing::NONE,
        };
        let event = Event::new(EventFields {
            id: EventId::new(at, random),
            at,
            node: self.node,
            source: Source::Telemetry,
            run: Some(self.run),
            agent: Some(self.agent),
            session: Some(self.session),
            turn: None,
            actor: None,
            data: data.into(),
        })
        .expect("a request keeps the rules of its kind");
        serde_json::to_string(&event).expect("an event is written as JSON")
    }
}

/// The model of the test of the clock.
fn model() -> DialSetting {
    DialSetting::from_reported("model-a").expect("a model")
}

/// A duration of a number of milliseconds.
fn millis(count: u64) -> Duration {
    Duration::from_millis(count).expect("a duration")
}

/// Prices of the model with both lifetimes of a write: $1.25 a million for five minutes and $2
/// for an hour.
fn prices(five: CacheLifetime, hour: CacheLifetime) -> PriceTable {
    let row = |class: TokenClass, micros: u64| TokenRow {
        model: model(),
        class,
        conditions: Vec::new(),
        prompt_above: None,
        from: Timestamp::MIN,
        per_million: Money::from_micros(micros).expect("an amount"),
    };
    PriceTable::new(PriceTableFields {
        as_of: Timestamp::MIN,
        neutral: Vec::new(),
        tokens: vec![
            row(TokenClass::Input {}, 1_000_000),
            row(TokenClass::Output {}, 5_000_000),
            row(TokenClass::CacheRead {}, 100_000),
            row(TokenClass::CacheWrite { lifetime: five }, 1_250_000),
            row(TokenClass::CacheWrite { lifetime: hour }, 2_000_000),
        ],
        uses: Vec::new(),
    })
    .expect("a table")
}

/// The third line of the checklist: a cache clock driven by the simulated clock of `hive-core`
/// goes cold at the second its lifetime ends, for five minutes and for an hour. A request writes
/// at the clock's time; read a millisecond before the end, the cache is warm with a millisecond
/// left; read at the end, it is cold, and the next request that writes is a cold start.
#[test]
fn a_cache_clock_goes_cold_at_the_second_its_lifetime_ends() {
    let five = CacheLifetime::new(millis(300_000)).expect("a lifetime");
    let hour = CacheLifetime::new(millis(3_600_000)).expect("a lifetime");
    for lifetime in [five, hour] {
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock = SimulatedClock::new(start);
        let mut requests = Requests::new(start);
        let session = requests.session;
        let mut store = MemoryStore::new(StoreId::new(Draw::given(start, [5; RANDOM_BYTES])));
        // A follower takes each request as the store holds it, as the daemon's follower does.
        let mut cost = Cost::new(prices(five, hour), Zone::utc());
        let mut reached: Option<Position> = None;
        let mut write = |at: Timestamp, lifetime: Option<CacheLifetime>| {
            store
                .append(vec![requests.request(at, lifetime)])
                .expect("the store in memory appends");
            reached = catch_up(&mut cost, &store.reader(), reached.as_ref())
                .expect("the store in memory reads");
            cost.clone()
        };
        let written = write(clock.now(), Some(lifetime));
        let cold_at = start.checked_add(lifetime.duration()).expect("a time");
        clock.advance(millis(lifetime.duration().as_millis() - 1));
        let warm = written
            .cache(session, clock.now())
            .expect("the request wrote to the cache");
        assert_eq!(
            (warm.warm, warm.left, warm.cold_at, warm.lifetime),
            (true, millis(1), cold_at, lifetime),
            "a millisecond before its lifetime of {lifetime:?} ends the cache is warm with a millisecond left"
        );
        clock.advance(millis(1));
        let cold = written
            .cache(session, clock.now())
            .expect("the request wrote to the cache");
        assert_eq!(
            (cold.warm, cold.left, clock.now()),
            (false, Duration::ZERO, cold_at),
            "at the second its lifetime of {lifetime:?} ends the cache is cold: Clock::warm_at in crates/hive-store/src/projections/cache/clock.rs"
        );
        let again = write(clock.now(), Some(lifetime));
        assert_eq!(
            again.session_amounts(session).cold_starts,
            2,
            "the request that writes at the end of the lifetime of {lifetime:?} is a cold start, as the first was"
        );
        // A read a millisecond before the end renews the clock, and the write after it at the
        // old end finds the cache warm.
        clock.advance(millis(lifetime.duration().as_millis() - 1));
        let read = write(clock.now(), None);
        clock.advance(millis(1));
        assert!(
            read.cache(session, clock.now())
                .is_some_and(|cache| cache.warm),
            "a read renews the clock of {lifetime:?}"
        );
        let renewed = write(clock.now(), Some(lifetime));
        assert_eq!(
            renewed.session_amounts(session).cold_starts,
            2,
            "a write to a cache that a read renewed is no cold start"
        );
    }
}

/// The replay layer: at every checkpoint, the cache and the context of each session, its
/// compactions and its cold starts, are those of the views.
#[test]
fn every_golden_log_gives_its_caches_and_contexts_at_every_checkpoint() {
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        for checkpoint in &log.views.checkpoints {
            let at = format!("{} after {}", name_of(&folder), checkpoint.after);
            let world = World::of(&log, checkpoint);
            let (tree, cost) = tree_and_cost(&log, checkpoint.after, &world);
            let spine = Spine::of(&tree);
            let views = &checkpoint.views;
            for view in &views.sessions {
                let id = view.session.id;
                assert!(
                    spine.session(id).is_some(),
                    "the session {id} of {at} counts"
                );
                assert_eq!(
                    cost.cache(id, checkpoint.at).as_ref().map(cache_view),
                    view.cache,
                    "the cache of the session {id} of {at}"
                );
                assert_eq!(
                    cost.context(id, &World::window).map(context_view),
                    view.context,
                    "the context of the session {id} of {at}"
                );
                assert_eq!(
                    cost.compactions(id),
                    view.compactions.get(),
                    "the compactions of the session {id} of {at}"
                );
                let (starts, money) = views
                    .cost_lines
                    .iter()
                    .filter(|line| line.session == id)
                    .fold((0, 0), |(starts, money), line| {
                        (
                            starts + line.amounts.cold_starts.get(),
                            money + u128::from(line.amounts.cold_start_cost.money.micros()),
                        )
                    });
                let amounts = cost.session_amounts(id);
                assert_eq!(
                    (amounts.cold_starts, amounts.cold_money),
                    (starts, money),
                    "the cold starts of the session {id} of {at}"
                );
            }
        }
    }
}

/// A duration in whole minutes as `5m`, else in milliseconds.
fn span(duration: Duration) -> String {
    let millis = duration.as_millis();
    if millis.is_multiple_of(60_000) {
        format!("{}m", millis / 60_000)
    } else {
        format!("{millis}ms")
    }
}

/// The `cache` sample: its checkpoints, warm, cold, renewed by a read, and the cost of the next
/// message on a cold cache.
#[test]
fn the_cache_sample_goes_warm_and_cold_as_its_page_says() {
    let folder = world::folders()
        .into_iter()
        .find(|folder| name_of(folder) == "cache")
        .expect("the kit holds the golden log cache");
    let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
    let mut rows = Vec::new();
    for checkpoint in &log.views.checkpoints {
        let world = World::of(&log, checkpoint);
        let (tree, cost) = tree_and_cost(&log, checkpoint.after, &world);
        let spine = Spine::of(&tree);
        let Some((session, _)) = spine.counted().next() else {
            continue;
        };
        let session = *session;
        let chain = cost.chain(session).expect("the session made a request");
        let last = chain
            .requests
            .keys()
            .next_back()
            .expect("the session made a request");
        let amounts = cost.session_amounts(session);
        let cache = cost
            .cache(session, checkpoint.at)
            .expect("the session wrote to the cache");
        let context = cost
            .context(session, &World::window)
            .expect("the session made a request");
        rows.push(format!(
            "{} requests of {}, the cache {}, cold {} after request {}, a cold start of {} for {} tokens; {} cold starts of {}; {} compactions",
            amounts.requests,
            amounts.money,
            if cache.warm { "warm" } else { "cold" },
            span(cache.cold_at.since(last.0).expect("the clock runs after the request")),
            chain.requests.len(),
            cache.cold_start.map_or_else(|why| format!("{why:?}"), |money| money.micros().to_string()),
            context.tokens.get(),
            amounts.cold_starts,
            amounts.cold_money,
            cost.compactions(session)
        ));
    }
    // The rows of the kit's own test of the sample, which the scenario `cache.yaml` explains:
    // after the first write, after the read, while the person is away, after the second write,
    // after the compaction, and at the end. At the kit's prices a write costs 1.25 micro-dollars a
    // token.
    assert_eq!(
        rows,
        [
            "1 requests of 56000, the cache warm, cold 5m after request 1, a cold start of 52500 for 42000 tokens; 1 cold starts of 56000; 0 compactions",
            "2 requests of 64000, the cache warm, cold 5m after request 2, a cold start of 51250 for 41000 tokens; 1 cold starts of 56000; 0 compactions",
            "2 requests of 64000, the cache cold, cold 5m after request 2, a cold start of 51250 for 41000 tokens; 1 cold starts of 56000; 0 compactions",
            "3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 0 compactions",
            "3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 1 compactions",
            "3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 1 compactions",
        ],
        "the cache sample at each checkpoint, from the projection of cost"
    );
}
