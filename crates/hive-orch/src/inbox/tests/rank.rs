//! The order of the inbox and the line of an item: each factor of the order alone, the order as a
//! function of the items that wait and the time, and the example line of the needs-you page from
//! a log that the bench of the test kit plays.

use std::collections::BTreeMap;

use hive_core::cost::Money;
use hive_core::id::{AgentId, RunId};
use hive_core::time::{Duration, Timestamp};
use proptest::prelude::*;

use super::super::item::Entry;
use super::super::note::{Line, line};
use super::super::rank::{
    AGENT_MINUTE, Cache, Facts, HORIZON_MILLIS, Ranked, Standing, Tier, blocked, pressure, rank,
    rank_with, waits_on,
};
use super::give::asked;
use super::streamed::with;
use super::*;

/// The agent of the session `n` of the tests.
fn agent(n: u8) -> AgentId {
    AgentId::new(at(0), random(7, n))
}

/// The run of the session `n` of the tests.
fn run(n: u8) -> RunId {
    RunId::new(at(0), random(2, n))
}

/// A raise of the item `n` in the run of session `s` that names no agent, as Hive raises one.
fn raised_in_run(minute: i64, n: u8, s: u8) -> String {
    let mut event: Value =
        serde_json::from_str(&raised(minute, n, At::Session(s), question(), None)).unwrap();
    event["agent"] = Value::Null;
    event["session"] = Value::Null;
    event.to_string()
}

/// A raise of a limit of the account `a` and its five-hour window.
fn limit_raised(minute: i64, n: u8) -> String {
    let kind = json!({"kind": "limit", "used_up": {"kind": "listed", "account": "019af463-8f9b-7006-8203-0a0b0c0d0e0f"},
        "move_to": null, "window": {"kind": "five_hour"}});
    raised(minute, n, At::Installation, kind, None)
}

/// Facts from a table.
#[derive(Default)]
struct Table {
    parents: BTreeMap<AgentId, AgentId>,
    standing: BTreeMap<AgentId, Standing>,
    caches: BTreeMap<AgentId, Cache>,
    runs: BTreeMap<RunId, Vec<AgentId>>,
    /// The reset of the window of a limit item.
    resets: Option<Timestamp>,
    /// The reset of a window with room on the account of an agent's session.
    room: BTreeMap<AgentId, Timestamp>,
}

impl Table {
    fn stands(mut self, agent: AgentId, standing: Standing) -> Self {
        self.standing.insert(agent, standing);
        self
    }

    fn under(mut self, child: AgentId, parent: AgentId) -> Self {
        self.parents.insert(child, parent);
        self
    }

    fn cache(mut self, agent: AgentId, cold_at: i64, dollars: Option<u64>) -> Self {
        let cold_start = dollars.map(|dollars| Money::from_micros(dollars * 1_000_000).unwrap());
        self.caches.insert(
            agent,
            Cache {
                cold_at: at(cold_at),
                cold_start,
            },
        );
        self
    }
}

impl Facts for Table {
    fn parent(&self, agent: AgentId) -> Option<AgentId> {
        self.parents.get(&agent).copied()
    }

    fn children(&self, agent: AgentId) -> Vec<AgentId> {
        self.parents
            .iter()
            .filter(|(_, parent)| **parent == agent)
            .map(|(child, _)| *child)
            .collect()
    }

    fn agents(&self, run: RunId) -> Vec<AgentId> {
        self.runs.get(&run).cloned().unwrap_or_default()
    }

    fn standing(&self, agent: AgentId, _: Timestamp) -> Standing {
        self.standing
            .get(&agent)
            .copied()
            .unwrap_or(Standing::Stands)
    }

    fn cache(&self, agent: AgentId, _: Timestamp) -> Option<Cache> {
        self.caches.get(&agent).copied()
    }

    fn resets_at(&self, entry: &Entry, blocked: &[AgentId], _: Timestamp) -> Option<Timestamp> {
        if matches!(
            entry.raised.kind,
            hive_core::needs::NeedsYouKind::Limit { .. }
        ) {
            return self.resets;
        }
        blocked
            .iter()
            .filter_map(|agent| self.room.get(agent).copied())
            .min()
    }
}

fn entry(inbox: &Inbox, n: u8) -> Entry {
    inbox.entry(item(n)).expect("the item is raised")
}

fn order(ranked: &[Ranked]) -> Vec<u8> {
    ranked
        .iter()
        .map(|ranked| {
            (1..=u8::MAX)
                .find(|n| item(*n) == ranked.item)
                .expect("an item of the tests")
        })
        .collect()
}

/// The asker and each ancestor that stands with no child at work are blocked; the walk stops at
/// an ancestor that works or has a child at work, and an asker that ended blocks nobody.
#[test]
fn an_item_blocks_its_asker_and_the_ancestors_that_wait_for_it() {
    let inbox = inbox_of(&[raised(0, 1, At::Session(1), question(), None)]);
    let item = entry(&inbox, 1);
    let (asker, lead, top, root) = (agent(1), agent(2), agent(3), agent(4));
    let tree = || {
        Table::default()
            .under(asker, lead)
            .under(lead, top)
            .under(top, root)
    };
    assert_eq!(blocked(&item, &tree(), at(1)), {
        let mut all = vec![asker, lead, top, root];
        all.sort();
        all
    });
    let sibling_works = tree()
        .under(agent(5), top)
        .stands(agent(5), Standing::Works);
    let mut two = vec![asker, lead];
    two.sort();
    assert_eq!(blocked(&item, &sibling_works, at(1)), two);
    let top_works = tree().stands(top, Standing::Works);
    assert_eq!(blocked(&item, &top_works, at(1)), two);
    let ended = tree().stands(asker, Standing::Ended);
    assert!(blocked(&item, &ended, at(1)).is_empty());
    let ring = Table::default().under(asker, lead).under(lead, asker);
    assert_eq!(
        blocked(&item, &ring, at(1)).len(),
        2,
        "a ring ends the walk"
    );
}

/// An item with no agent blocks the agents of its run that stand, and one at the installation
/// blocks none.
#[test]
fn an_item_without_an_agent_blocks_the_agents_of_its_run_that_stand() {
    let inbox = inbox_of(&[raised_in_run(0, 1, 1), limit_raised(0, 2)]);
    let mut table = Table::default()
        .stands(agent(2), Standing::Works)
        .stands(agent(3), Standing::Ended);
    table
        .runs
        .insert(run(1), vec![agent(1), agent(2), agent(3), agent(4)]);
    let mut stands = vec![agent(1), agent(4)];
    stands.sort();
    assert_eq!(blocked(&entry(&inbox, 1), &table, at(1)), stands);
    assert!(blocked(&entry(&inbox, 2), &table, at(1)).is_empty());
}

/// A blocked cache at risk is one that goes cold after now and within the horizon: its cost of
/// a cold start is what a late answer costs, its time the first cold, and one with no price makes
/// the cost an underestimate.
#[test]
fn the_caches_that_go_cold_within_the_horizon_are_what_a_late_answer_costs() {
    let inbox = inbox_of(&[raised(0, 1, At::Session(1), question(), None)]);
    let item = entry(&inbox, 1);
    let horizon_minutes = i64::try_from(HORIZON_MILLIS / 60_000).unwrap();
    let table = Table::default()
        .under(agent(1), agent(2))
        .under(agent(2), agent(3))
        .under(agent(3), agent(4))
        .cache(agent(1), 19, Some(3))
        .cache(agent(2), 10 + horizon_minutes, Some(2))
        .cache(agent(3), 10, Some(50))
        .cache(agent(4), 11 + horizon_minutes, Some(70));
    let wait = pressure(&item, &table, at(10));
    assert_eq!(wait.blocked.len(), 4);
    assert_eq!(wait.cold_first, Some(at(19)));
    assert_eq!(wait.late_costs, Money::from_micros(5_000_000).unwrap());
    assert!(!wait.unpriced);
    let unpriced = Table::default().cache(agent(1), 12, None);
    let wait = pressure(&item, &unpriced, at(10));
    assert_eq!(
        (wait.cold_first, wait.late_costs, wait.unpriced),
        (Some(at(12)), Money::default(), true)
    );
}

/// An item due within the horizon, by its deadline or by the reset of its window, comes first,
/// the nearest first; one due later is ordered by its pressure.
#[test]
fn an_item_due_within_the_horizon_comes_first_the_nearest_first() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), None),
        raised(1, 2, At::Session(2), question(), Some(24)),
        raised(2, 3, At::Session(3), question(), Some(22)),
        raised(3, 4, At::Session(4), question(), Some(40)),
        limit_raised(4, 5),
    ]);
    let mut table = Table::default().under(agent(1), agent(9));
    table.resets = Some(at(23));
    let ranked = rank(&inbox, &table, at(10));
    assert_eq!(order(&ranked), [3, 5, 2, 1, 4]);
    assert_eq!(ranked[0].tier, Tier::Due { at: at(22) });
    let mut later = Table::default().under(agent(1), agent(9));
    later.resets = Some(at(26));
    assert_eq!(order(&rank(&inbox, &later, at(10))), [3, 2, 1, 4, 5]);
}

/// The reset of a window with room on the account of a blocked session, within the horizon,
/// brings an ordinary item forward as a deadline does, before any pressure: the work that it
/// holds up would use the old window. One that resets after the horizon does not.
#[test]
fn a_window_that_resets_within_the_horizon_comes_first() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), None),
        raised(1, 2, At::Session(2), question(), None),
        raised(2, 3, At::Session(3), question(), None),
    ]);
    let mut table = Table::default().cache(agent(1), 12, Some(5));
    table.room.insert(agent(2), at(20));
    table.room.insert(agent(3), at(30));
    let ranked = rank(&inbox, &table, at(10));
    assert_eq!(order(&ranked), [2, 1, 3]);
    assert_eq!(ranked[0].tier, Tier::Due { at: at(20) });
    assert!(matches!(ranked[2].tier, Tier::Costly { .. }));
}

/// A deadline at the very end of the horizon is within it; one a minute later is not.
#[test]
fn a_deadline_at_the_end_of_the_horizon_is_within_it() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), Some(26)),
        raised(1, 2, At::Session(2), question(), Some(25)),
    ]);
    let ranked = rank(&inbox, &Table::default(), at(10));
    assert_eq!(order(&ranked), [2, 1]);
    assert_eq!(ranked[0].tier, Tier::Due { at: at(25) });
    assert!(matches!(ranked[1].tier, Tier::Costly { .. }));
}

/// Two items raised at one time with equal pressure go by their ids.
#[test]
fn a_tie_in_time_and_pressure_goes_by_id() {
    let inbox = inbox_of(&[
        raised(3, 6, At::Session(6), question(), None),
        raised(3, 5, At::Session(5), question(), None),
    ]);
    let ranked = rank(&inbox, &Table::default(), at(10));
    assert_eq!(ranked[0].tier, ranked[1].tier, "equal pressure");
    let mut ids = [item(5), item(6)];
    ids.sort();
    assert_eq!([ranked[0].item, ranked[1].item], ids);
}

/// Among the items that are not due, the larger pressure comes first: money at risk and blocked
/// agents, each agent at a cent a minute over the horizon; equal pressure goes by the time raised
/// and then by id.
#[test]
fn the_larger_pressure_comes_first_and_a_tie_goes_by_the_time_raised() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), None),
        raised(1, 2, At::Session(2), question(), None),
        raised(2, 3, At::Session(3), question(), None),
        raised(2, 4, At::Session(4), question(), None),
    ]);
    let table = Table::default()
        .under(agent(2), agent(9))
        .cache(agent(3), 12, Some(1));
    let ranked = rank(&inbox, &table, at(10));
    assert_eq!(order(&ranked), [3, 2, 1, 4]);
    let agent_weight = AGENT_MINUTE * (HORIZON_MILLIS / 60_000);
    assert_eq!(
        ranked[1].tier,
        Tier::Costly {
            weight: core::cmp::Reverse(2 * agent_weight)
        }
    );
    assert_eq!(
        ranked[0].tier,
        Tier::Costly {
            weight: core::cmp::Reverse(agent_weight + 1_000_000)
        }
    );
}

/// An item put aside comes after every other until the end of its deferral, and takes its place
/// again from then.
#[test]
fn an_item_put_aside_comes_last_until_its_time() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), Some(12)),
        raised(1, 2, At::Session(2), question(), None),
        deferred(2, 1, 30, 40),
    ]);
    let table = Table::default();
    let ranked = rank(&inbox, &table, at(10));
    assert_eq!(order(&ranked), [2, 1]);
    assert_eq!(ranked[1].tier, Tier::Aside { until: at(30) });
    assert_eq!(order(&rank(&inbox, &table, at(30))), [1, 2]);
}

/// Only the items that wait are ranked, each with its number.
#[test]
fn only_the_items_that_wait_are_ranked() {
    let inbox = inbox_of(&[
        raised(0, 1, At::Session(1), question(), None),
        raised(1, 2, At::Session(2), question(), None),
        answered(2, 1, person(), 0),
    ]);
    let ranked = rank(&inbox, &Table::default(), at(10));
    assert_eq!(order(&ranked), [2]);
    assert_eq!(ranked[0].number, Number(2));
}

proptest! {
    /// The order depends only on the items that wait and the time: the same events in any order
    /// give the same order, and every item that waits has one place in it.
    #[test]
    fn the_order_depends_only_on_the_items_and_the_time(
        items in proptest::collection::vec(
            (0..30_i64, proptest::option::of(0..60_i64), 0..4_u8, proptest::option::of(0..60_i64)),
            1..8,
        ),
        caches in proptest::collection::vec((0..40_i64, proptest::option::of(0..9_u64)), 8),
        now in 0..60_i64,
        seed in any::<u64>(),
    ) {
        let mut texts = Vec::new();
        for (n, (minute, deadline, _, aside)) in (1_u8..).zip(&items) {
            texts.push(raised(*minute, n, At::Session(n), question(), *deadline));
            if let Some(until) = aside {
                texts.push(deferred(*minute, n, *until, 100 + n));
            }
        }
        let mut table = Table::default();
        for (n, (_, _, parent, _)) in (1_u8..).zip(&items) {
            if *parent > 0 {
                table = table.under(agent(n), agent(20 + parent));
            }
        }
        for (n, (cold, dollars)) in (1_u8..).zip(&caches) {
            table = table.cache(agent(n), *cold, *dollars);
        }
        let ranked = rank(&inbox_of(&texts), &table, at(now));
        let mut shuffled = texts.clone();
        let mut state = seed;
        for i in (1..shuffled.len()).rev() {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let j = usize::try_from(state >> 33).unwrap() % (i + 1);
            shuffled.swap(i, j);
        }
        prop_assert_eq!(&rank(&inbox_of(&shuffled), &table, at(now)), &ranked);
        prop_assert_eq!(ranked.len(), items.len());
        let mut places = ranked.iter().map(|ranked| ranked.tier).collect::<Vec<_>>();
        let tiers = places.clone();
        places.sort();
        prop_assert_eq!(places, tiers, "the tiers come in their order");
    }
}

/// The line leaves out each part that is none, and says a cost that has no price.
#[test]
fn the_line_leaves_out_what_is_none() {
    let bare = Line {
        who: Some("reviewer".to_owned()),
        asks: "Whether to keep the retry?".to_owned(),
        blocked: 0,
        cold_in: None,
        late_costs: None,
        unpriced: false,
    };
    assert_eq!(line(&bare), "Reviewer asks whether to keep the retry.");
    let one = Line {
        blocked: 1,
        cold_in: Some(Duration::from_millis(59_999).unwrap()),
        late_costs: Some(Money::from_micros(123_456).unwrap()),
        unpriced: true,
        ..bare.clone()
    };
    assert_eq!(
        line(&one),
        "Reviewer asks whether to keep the retry. 1 agent blocked. Cache cold in 1 min. Late \
         answer costs at least about $0.12."
    );
    // Minutes round up: a cache that goes cold in 8 min 1 s goes cold in the ninth minute.
    let nine = Line {
        cold_in: Some(Duration::from_millis(481_000).unwrap()),
        ..one.clone()
    };
    assert!(
        line(&nine).contains(" Cache cold in 9 min. "),
        "{}",
        line(&nine)
    );
    let eight = Line {
        cold_in: Some(Duration::from_millis(480_000).unwrap()),
        ..one.clone()
    };
    assert!(
        line(&eight).contains(" Cache cold in 8 min. "),
        "{}",
        line(&eight)
    );
    // A cost under half a cent is said plainly, never as $0.00.
    let crumbs = Line {
        late_costs: Some(Money::from_micros(4_999).unwrap()),
        unpriced: false,
        ..one.clone()
    };
    assert!(
        line(&crumbs).ends_with(" Late answer costs under a cent."),
        "{}",
        line(&crumbs)
    );
    let cent = Line {
        late_costs: Some(Money::from_micros(5_000).unwrap()),
        ..crumbs
    };
    assert!(
        line(&cent).ends_with(" Late answer costs about $0.01."),
        "{}",
        line(&cent)
    );
    let hive = Line {
        who: None,
        asks: "budget of the run reached".to_owned(),
        unpriced: true,
        ..bare.clone()
    };
    assert_eq!(
        line(&hive),
        "Budget of the run reached. Late answer costs what Hive cannot price."
    );
    let shouted = Line {
        asks: "CI failed twice: retry?".to_owned(),
        late_costs: Some(Money::from_micros(999_000).unwrap()),
        ..bare
    };
    assert_eq!(
        line(&shouted),
        "Reviewer asks CI failed twice: retry. Late answer costs about $1."
    );
    let dollars = Line {
        late_costs: Some(Money::from_micros(4_500_000).unwrap()),
        ..shouted
    };
    assert!(line(&dollars).ends_with("Late answer costs about $5."));
}

/// The scenario of the example line: a coordinator, a lead under it and a reviewer under the
/// lead, which asks the person. The coordinator and the lead finished their turns and wait for
/// their children. Their sessions make no request, so each cache is as the reading of its status
/// line says, with a lifetime of an hour: the line is read five minutes in, when the reviewer's
/// cache goes cold in nine minutes and the lead's in twelve, both within the horizon, and the
/// coordinator's in forty, after it.
const EXAMPLE: &str = r#"scenario: 1
name: a reviewer two levels down asks the person, and the agents above it wait
clock: simulated
seed: 33
start: 2030-01-04T10:00:00Z
world:
  node: laptop
  person: dev
  zone: UTC
  projects:
    - name: shop-backend
  accounts: [a]
runs:
  - id: export
    project: shop-backend
    goal: Add an export of the orders as CSV.
    trigger: prompt
sessions:
  - id: coordinator
    model: opus-5.5
    plays:
      - prompt: "Add an export of the orders as CSV."
      - stop
  - id: lead
    parent: coordinator
    model: opus-5.5
    starts: 1m
    plays:
      - prompt: "Lead the export."
      - stop
  - id: reviewer
    parent: lead
    model: opus-5.5
    starts: 2m
    plays:
      - prompt: "Review the export against the ticket."
      - question: "Whether to keep the retry?"
hive:
  - when: "+0s"
    kind: run.started
    run: export
  - when: "+4m"
    kind: session.status_read
    session: coordinator
    data: { harness_version: null, model: opus-5.5, effort: null, harness_cost: null, context: 100000, context_window: null, limits: [], cache: { kind: warm, expires_at: "2030-01-04T10:45:00.000Z", lifetime: 3600000 }, profile: null }
  - when: "+4m"
    kind: session.status_read
    session: lead
    data: { harness_version: null, model: opus-5.5, effort: null, harness_cost: null, context: 150000, context_window: null, limits: [], cache: { kind: warm, expires_at: "2030-01-04T10:17:00.000Z", lifetime: 3600000 }, profile: null }
  - when: "+4m"
    kind: session.status_read
    session: reviewer
    data: { harness_version: null, model: opus-5.5, effort: null, harness_cost: null, context: 250000, context_window: null, limits: [], cache: { kind: warm, expires_at: "2030-01-04T10:14:00.000Z", lifetime: 3600000 }, profile: null }
  - when: reviewer.question
    kind: needs_you.raised
    session: reviewer
checkpoints:
  - "+5m"
"#;

/// An answered permission stands where it stood while the session may not have the answer and its request
/// waits still, since the session waits on. [`waits_on`] says the same of its entry.
#[test]
fn an_answer_under_way_keeps_its_item_in_the_list() {
    // The second item blocks nobody, so it costs less than the first, and the third costs more.
    let others = [
        raised(2, 2, At::Session(2), question(), None),
        raised(2, 3, At::Session(3), question(), None),
    ];
    let table = Table::default()
        .stands(agent(1), Standing::Stands)
        .stands(agent(2), Standing::Ended)
        .stands(agent(3), Standing::Stands)
        .cache(agent(3), 12, Some(40));
    let open = with(&asked(2), &others);
    let log = with(&open, &[answered(3, 1, person(), 0)]);
    let under_way = |entry: &Entry| {
        entry
            .answers
            .iter()
            .any(|given| given.event == event_id(3, 101))
    };
    let listed = |log: &[String], under_way: &dyn Fn(&Entry) -> bool| {
        let inbox = inbox_of(log);
        let listed = order(&rank_with(&inbox, &table, under_way, at(10)));
        let entry = inbox.entry(item(1)).expect("the item");
        assert_eq!(waits_on(&inbox, &entry, under_way), listed.contains(&1));
        listed
    };
    assert_eq!(order(&rank(&inbox_of(&open), &table, at(10))), [3, 1, 2]);
    assert_eq!(listed(&log, &|_| false), [3, 2], "it arrived");
    assert_eq!(
        listed(&log, &under_way),
        [3, 1, 2],
        "it stands where it stood"
    );
    let ended = with(&log, &[turn_ended(5, (1, 1))]);
    assert_eq!(listed(&ended, &under_way), [3, 2], "it ended");
}

use hive_core::cost::{CacheLifetime, PriceTable, TokenClass, TokenRow};
use hive_core::placement::DialSetting;
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Online};
use hive_testkit::runner::bench;
use hive_testkit::scenario::expand::expand;
use hive_testkit::scenario::read::read;

use super::super::facts::StoreFacts;

/// The projections of the log of [`EXAMPLE`] as the bench plays it, with the texts that `more`
/// makes from that log after it.
fn played(more: &dyn Fn(&[String]) -> Vec<String>) -> Followers {
    let scenario =
        read(std::path::Path::new("example.yaml"), EXAMPLE).unwrap_or_else(|why| panic!("{why}"));
    let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
    let log = bench::play(&plan).unwrap_or_else(|why| panic!("{why}"));
    let mut store = store();
    let more = more(&log.texts);
    store.append(log.texts).expect("the store takes the log");
    if !more.is_empty() {
        store
            .append(more)
            .expect("the store takes the texts after the log");
    }
    let mut seen = Followers::new();
    seen.add(Tree::default()).unwrap();
    seen.add(Activity::default()).unwrap();
    // The kit's price list prices a write that lives five minutes. The caches here live an hour,
    // and a write of an hour costs twice the input of its model: $10 a million for `opus-5.5`.
    // The reviewer's 250,000 tokens and the lead's 150,000 then cost $4 to write again.
    let mut prices = bench::prices(Timestamp::MIN).into_fields();
    prices.tokens.push(TokenRow {
        model: DialSetting::from_reported("opus-5.5").unwrap(),
        class: TokenClass::CacheWrite {
            lifetime: CacheLifetime::new(Duration::from_millis(3_600_000).unwrap()).unwrap(),
        },
        conditions: Vec::new(),
        prompt_above: None,
        from: Timestamp::MIN,
        per_million: Money::from_micros(10_000_000).unwrap(),
    });
    let prices = PriceTable::new(prices).unwrap();
    seen.add(Cost::new(prices, Zone::utc())).unwrap();
    seen.add(Limits::default()).unwrap();
    seen.add(Inbox::new()).unwrap();
    seen.rebuild(&store.reader()).unwrap();
    seen
}

/// The facts of the order from the projections, with no account listed.
fn store_facts(seen: &Followers) -> StoreFacts<'_> {
    StoreFacts {
        tree: seen.get::<Tree>().unwrap(),
        activity: seen.get::<Activity>().unwrap(),
        cost: seen.get::<Cost>().unwrap(),
        limits: seen.get::<Limits>().unwrap(),
        accounts: &[],
        online: Online {
            after_report: Duration::from_millis(3_600_000).unwrap(),
            here: None,
        },
    }
}

/// A time of the example, five minutes in, as `minute` minutes after ten.
fn ten(minute: u32) -> Timestamp {
    Timestamp::from_unix_millis(
        format!("2030-01-04T10:{minute:02}:00Z")
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_millisecond(),
    )
    .unwrap()
}

/// The example line of the needs-you page comes from a log that the bench plays: three agents
/// blocked, the cache cold in nine minutes, and what a late answer costs.
#[test]
fn the_example_line_of_the_page_comes_from_a_played_log() {
    let seen = played(&|_| Vec::new());
    let tree = seen.get::<Tree>().unwrap();
    let inbox = seen.get::<Inbox>().unwrap();
    let facts = store_facts(&seen);
    let now = ten(5);
    let ranked = rank(inbox, &facts, now);
    assert_eq!(ranked.len(), 1, "one item waits");
    let item = inbox.entry(ranked[0].item).unwrap();
    let words = "Whether to keep the retry?";
    // The log names the question by its body, whose words the store of bodies keeps and the bench
    // does not write: the words are those of the scenario.
    assert!(matches!(
        item.raised.kind,
        hive_core::needs::NeedsYouKind::Question {}
    ));
    let who = tree
        .agent(item.agent.expect("an agent asked"))
        .map(|node| node.agent.name.to_string());
    let line = line(&Line::of(who, words.to_owned(), &ranked[0].pressure, now));
    assert_eq!(
        line,
        "Reviewer asks whether to keep the retry. 3 agents blocked. Cache cold in 9 min. Late \
         answer costs about $4."
    );
}

/// The account that a report on the start of a session names, in the test of [`StoreFacts`].
const ACCOUNT: &str = "019af463-8f9b-7006-8203-0a0b0c0d0e0f";

/// The texts after the log of [`EXAMPLE`] that the test of [`StoreFacts`] adds: a report on the
/// start of the session that asked, naming its account; a status of it with a full weekly window
/// and a five-hour window with room that resets at 10:12; and a status of the lead, whose account
/// nothing names, with a window that resets at 10:07. Where `ends`, the session that asked ends.
fn after_the_log(texts: &[String], ends: bool) -> Vec<String> {
    let events: Vec<Value> = texts
        .iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect();
    let asked = events
        .iter()
        .find(|event| event["kind"] == "needs_you.raised")
        .unwrap();
    let of = |kind: &str, session: &Value| {
        events
            .iter()
            .find(|event| event["kind"] == kind && event["session"] == *session)
            .unwrap()
            .clone()
    };
    let start = of("session.started", &asked["session"]);
    let mut report = start.clone();
    report["id"] = json!("019af463-8f9b-7006-8203-0a0b0c0d0e01");
    report["kind"] = json!("session.reported");
    report["version"] = json!(1);
    report["data"] = json!({"about": start["id"], "on": {"kind": "started", "model": null,
        "effort": null, "account": {"kind": "listed", "account": ACCOUNT}, "derived_from": []}});
    let mut status = of("session.status_read", &asked["session"]);
    status["id"] = json!("019af463-8f9b-7006-8203-0a0b0c0d0e02");
    status["at"] = json!("2030-01-04T10:04:30.000Z");
    status["data"]["limits"] = json!([
        {"window": {"kind": "weekly"}, "used": 1_000_000, "resets_at": "2030-01-04T10:08:00.000Z"},
        {"window": {"kind": "five_hour"}, "used": 400_000, "resets_at": "2030-01-04T10:12:00.000Z"},
    ]);
    let lead = events
        .iter()
        .find(|event| {
            event["kind"] == "session.status_read" && event["session"] != asked["session"]
        })
        .unwrap();
    let mut other = lead.clone();
    other["id"] = json!("019af463-8f9b-7006-8203-0a0b0c0d0e03");
    other["at"] = json!("2030-01-04T10:04:30.000Z");
    other["data"]["limits"] = json!([
        {"window": {"kind": "five_hour"}, "used": 0, "resets_at": "2030-01-04T10:07:00.000Z"},
    ]);
    let mut more = vec![report, status, other];
    if ends {
        let mut end = start.clone();
        end["id"] = json!("019af463-8f9b-7006-8203-0a0b0c0d0e04");
        end["at"] = json!("2030-01-04T10:04:40.000Z");
        end["kind"] = json!("session.ended");
        end["data"] = json!({"cause": {"kind": "closed"}, "harness_id": null});
        more.push(end);
    }
    more.iter().map(Value::to_string).collect()
}

/// The facts from the projections. An agent that finished its turn and waits, and one whose
/// question waits, stand, and one whose session ended has ended. An ordinary item comes forward
/// with the earliest reset, within the horizon and after the time asked, of a window with room
/// on the account that a report names for the session of a blocked agent: not a full window, and
/// not the window of a session whose account nothing names.
#[test]
fn store_facts_give_where_an_agent_stands_and_the_windows_of_its_account() {
    use hive_core::needs::NeedsYouKind;

    let seen = played(&|texts| after_the_log(texts, false));
    let facts = store_facts(&seen);
    let inbox = seen.get::<Inbox>().unwrap();
    let ranked = rank(inbox, &facts, ten(5));
    assert_eq!(ranked.len(), 1);
    assert_eq!(ranked[0].tier, Tier::Due { at: ten(12) });
    let entry = inbox.entry(ranked[0].item).unwrap();
    assert!(matches!(entry.raised.kind, NeedsYouKind::Question {}));
    let reviewer = entry.agent.unwrap();
    let lead = facts.parent(reviewer).unwrap();
    let coordinator = facts.parent(lead).unwrap();
    for agent in [reviewer, lead, coordinator] {
        assert_eq!(facts.standing(agent, ten(5)), Standing::Stands);
    }
    let blocked = &ranked[0].pressure.blocked;
    assert_eq!(blocked.len(), 3);
    assert_eq!(facts.resets_at(&entry, blocked, ten(5)), Some(ten(12)));
    assert_eq!(
        facts.resets_at(&entry, &[lead, coordinator], ten(5)),
        None,
        "nothing names the account of the lead's session"
    );
    assert_eq!(
        facts.resets_at(&entry, blocked, ten(12)),
        None,
        "a reset at the time asked has come"
    );
    // Sixteen minutes before the reset, the reset is past the end of the horizon.
    let early = Timestamp::from_unix_millis(ten(12).unix_millis() - 16 * 60_000).unwrap();
    assert_eq!(facts.resets_at(&entry, blocked, early), None);
    let late = Timestamp::from_unix_millis(ten(12).unix_millis() - 15 * 60_000).unwrap();
    assert_eq!(facts.resets_at(&entry, blocked, late), Some(ten(12)));

    let ended = played(&|texts| after_the_log(texts, true));
    let facts = store_facts(&ended);
    assert_eq!(facts.standing(reviewer, ten(5)), Standing::Ended);
    assert_eq!(facts.standing(lead, ten(5)), Standing::Stands);
}
