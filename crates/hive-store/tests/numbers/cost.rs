//! Cost against the golden logs and the page of `ep-7`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_api::contract::cost::{CostAmounts, CostBy, CostKey, CostLine, table};
use hive_api::contract::query::CostQuery;
use hive_api::contract::views::CostSum;
use hive_core::cost::CostError;
use hive_core::id::{AgentId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Position, Projection, Store, Writer, catch_up};
use hive_store::projections::cost::amounts::Amounts;
use hive_store::projections::cost::lines::{Line, Lines};
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::cost::{Cost, KINDS};
use hive_store::projections::limits::Limits;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::{Checkpoint, GoldenLog};
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::world::{self, Projected, World};

/// What a group of requests consumed, as the API writes it, or [`CostError::TooLarge`] past what a
/// JSON reader holds.
pub fn amounts(amounts: &Amounts) -> Result<CostAmounts, CostError> {
    Ok(CostAmounts {
        cost: CostSum {
            money: amounts.money()?,
            unpriced: Amounts::count(amounts.unpriced)?,
        },
        requests: Amounts::count(amounts.requests)?,
        tokens: amounts.tokens.counts()?,
        cold_starts: Amounts::count(amounts.cold_starts)?,
        cold_start_cost: CostSum {
            money: amounts.cold_money()?,
            unpriced: Amounts::count(amounts.cold_unpriced)?,
        },
    })
}

/// A line of the projection as the API's `CostLine`, as the server (B14) maps it: the model as the
/// harness reported it, and the day as its text.
pub fn cost_line(line: &Line) -> CostLine {
    CostLine {
        project: line.project,
        run: line.run,
        agent: line.agent,
        session: line.session,
        tier: line.tier,
        role: line.role.clone(),
        account: line.account.clone(),
        node: line.node,
        harness: line.harness.clone(),
        model: line.model.clone(),
        day: line
            .day
            .to_string()
            .parse()
            .expect("a day of cost is a day of the API"),
        last_at: line.last_at,
        amounts: within(amounts(&line.amounts)),
    }
}

/// A sum of a golden log, which lies within the bounds of the API.
fn within<T>(sum: Result<T, CostError>) -> T {
    sum.expect("the sums of a golden log lie within the bounds of the API")
}

/// The name of the folder of a golden log.
fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The golden log of the folder of that name.
fn named(name: &str) -> GoldenLog {
    let folder = world::folders()
        .into_iter()
        .find(|folder| name_of(folder) == name)
        .unwrap_or_else(|| panic!("the kit holds the golden log {name}"));
    GoldenLog::read(&folder).expect("a golden log of the kit reads")
}

/// The kind and the id of the event of a stored text.
fn kind_and_id(text: &str) -> (String, String) {
    let value: serde_json::Value =
        serde_json::from_str(text).expect("a text of a golden log is JSON");
    let field = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    (field("kind"), field("id"))
}

/// The tree and the cost of the events of a store, in a world.
fn tree_and_cost(store: &MemoryStore, world: &World) -> (Tree, Cost) {
    (
        world::rebuilt(Tree::default(), store),
        world::rebuilt(Cost::new(world.prices.clone(), world.zone.clone()), store),
    )
}

/// The lines of cost at a checkpoint of a log, as the API writes them, with what waits.
fn lines_at(log: &GoldenLog, checkpoint: &Checkpoint) -> (Vec<CostLine>, Lines) {
    let world = World::of(log, checkpoint);
    let (tree, cost) = tree_and_cost(&world::store(log, checkpoint.after), &world);
    let lines = cost.lines(&Spine::of(&tree), &world.accounts);
    (lines.lines.iter().map(cost_line).collect(), lines)
}

/// What every request that the projection keeps consumed, whether or not its session counts.
fn kept(cost: &Cost) -> Amounts {
    let mut kept = Amounts::default();
    for (session, _) in cost.chains() {
        kept.add(&cost.session_amounts(*session));
    }
    kept
}

/// Lines as a set: each as its text, in order. Before the join with B09 the tree of B07 knows the
/// placement of a session as its start observed it, with no tier and no account, so the lines of
/// a log that places sessions by a decision are compared without the two (part 6 of the design).
fn as_set(lines: &[CostLine], observed: bool) -> Vec<String> {
    let mut texts: Vec<String> = lines
        .iter()
        .map(|line| {
            let mut line = line.clone();
            if !observed {
                line.tier = None;
                line.account = None;
            }
            serde_json::to_string(&line).expect("a line is written as JSON")
        })
        .collect();
    texts.sort();
    texts
}

/// Whether every placement of a log is one that the tree of B07 knows: no line of its views has a
/// tier or an account. Of the logs of the bench, only `export-214` places sessions by a decision.
fn observed_only(log: &GoldenLog) -> bool {
    log.views.checkpoints.iter().all(|checkpoint| {
        checkpoint
            .views
            .cost_lines
            .iter()
            .all(|line| line.tier.is_none() && line.account.is_none())
    })
}

/// The text of the values of a key of a row.
fn key_text(key: &[CostKey]) -> String {
    serde_json::to_string(key).expect("a key is written as JSON")
}

/// The rows of `cost::table` by one key, by the text of its value, of the lines of one day or of
/// every day.
fn rows(lines: &[CostLine], by: CostBy, day: Option<&str>) -> BTreeMap<String, CostAmounts> {
    let day = day.map(|day| day.parse().expect("a day of the views is a day"));
    let query = CostQuery {
        project: None,
        run: None,
        by: vec![by],
        from: day.clone(),
        to: day,
    };
    let (rows, _) = within(table(lines, &query, None));
    rows.into_iter()
        .map(|row| (key_text(&row.key), row.amounts))
        .collect()
}

/// The replay layer: at every checkpoint of every golden log of the bench, the lines of the cost
/// projection, mapped to `CostLine`, are the views' `cost_lines` as a set, and `cost::table` of
/// them gives the cost of every run, agent, session and account of the views.
#[test]
fn every_golden_log_gives_its_cost_lines_at_every_checkpoint() {
    // The helpers that the replay tests of time, cache and limits read. Each test of this file
    // rebuilds only the projections that it reads.
    let _ = (world::projected, World::window, |projected: Projected| {
        (
            projected.tree,
            projected.cost,
            projected.time,
            projected.limits,
        )
    });
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        let observed = observed_only(&log);
        for checkpoint in &log.views.checkpoints {
            let at = format!("{} after {}", name_of(&folder), checkpoint.after);
            let (mapped, lines) = lines_at(&log, checkpoint);
            let views = &checkpoint.views;
            assert_eq!(
                as_set(&mapped, observed),
                as_set(&views.cost_lines, observed),
                "the cost lines of {at}"
            );
            assert_eq!(lines.waiting, Amounts::default(), "nothing waits in {at}");
            let none = CostAmounts::default();
            let by_run = rows(&mapped, CostBy::Run, None);
            for view in &views.runs {
                let key = key_text(&[CostKey::Run { run: view.run.id }]);
                let row = by_run.get(&key).unwrap_or(&none);
                assert_eq!(
                    (&row.cost, row.requests),
                    (&view.cost, view.requests),
                    "the run {} of {at}",
                    view.run.id
                );
            }
            let by_agent = rows(&mapped, CostBy::Agent, None);
            for view in &views.agents {
                let key = key_text(&[CostKey::Agent {
                    agent: view.agent.id,
                }]);
                let row = by_agent.get(&key).unwrap_or(&none);
                assert_eq!(
                    (&row.cost, row.requests, &row.tokens),
                    (&view.cost, view.requests, &view.tokens),
                    "the agent {} of {at}",
                    view.agent.id
                );
            }
            let by_session = rows(&mapped, CostBy::Session, None);
            for view in &views.sessions {
                let key = key_text(&[CostKey::Session {
                    session: view.session.id,
                }]);
                let row = by_session.get(&key).unwrap_or(&none);
                assert_eq!(
                    (&row.cost, row.requests, &row.tokens),
                    (&view.cost, view.requests, &view.tokens),
                    "the session {} of {at}",
                    view.session.id
                );
            }
            // The account of a line is that of its placement, which the tree of B07 does not know
            // where a decision placed the session: the join with B09 brings it.
            if observed {
                let today = rows(&mapped, CostBy::Account, Some(checkpoint.today.as_str()));
                for view in &views.accounts {
                    let key = key_text(&[CostKey::Account {
                        account: Some(view.reference.clone()),
                    }]);
                    let spent = today.get(&key).map_or(&none.cost, |row| &row.cost);
                    assert_eq!(
                        spent, &view.today,
                        "the account {:?} of {at}",
                        view.reference
                    );
                }
            }
        }
    }
}

/// A row of the table of the content production page: the sessions, requests, tool calls,
/// agent-minutes and money of a group of agents, from the tree, the lines of cost and the
/// projection of time at the time of the reading.
struct Page<'a> {
    spine: &'a Spine<'a>,
    lines: &'a [Line],
    time: &'a Time,
    at: Timestamp,
    agents: BTreeMap<String, AgentId>,
}

impl Page<'_> {
    /// The agent of a name.
    fn agent(&self, name: &str) -> AgentId {
        *self
            .agents
            .get(name)
            .unwrap_or_else(|| panic!("ep-7 has an agent named {name}"))
    }

    /// The money of a group of agents, in micro-dollars.
    fn money(&self, ids: &BTreeSet<AgentId>) -> u128 {
        self.lines
            .iter()
            .filter(|line| ids.contains(&line.agent))
            .map(|line| line.amounts.money)
            .sum()
    }

    /// The row of a group of agents, by their names, as the page writes it.
    fn row(&self, title: &str, names: &[&str]) -> String {
        let ids: BTreeSet<AgentId> = names.iter().map(|name| self.agent(name)).collect();
        let sessions: usize = ids
            .iter()
            .map(|agent| self.spine.sessions_of(*agent).len())
            .sum();
        let requests: u64 = self
            .lines
            .iter()
            .filter(|line| ids.contains(&line.agent))
            .map(|line| line.amounts.requests)
            .sum();
        let tools: u64 = ids
            .iter()
            .map(|agent| self.time.calls(self.spine, *agent))
            .sum();
        let millis: u64 = ids
            .iter()
            .map(|agent| {
                self.time
                    .agent(self.spine, *agent, self.at)
                    .expect("the run of an agent of ep-7 started")
                    .total
                    .as_millis()
            })
            .sum();
        format!(
            "{title}: {sessions} sessions, {requests} requests, {tools} tool calls, {} \
             agent-minutes, {}",
            minutes(millis),
            dollars(self.money(&ids))
        )
    }
}

/// A span of agent time as the kit's test of the sample writes it: whole minutes, else its
/// milliseconds.
fn minutes(millis: u64) -> String {
    if millis.is_multiple_of(60_000) {
        (millis / 60_000).to_string()
    } else {
        format!("{millis}ms")
    }
}

/// An amount in micro-dollars as the pages write it: rounded half up to the cent, once.
fn dollars(micros: u128) -> String {
    let cents = (micros + 5_000) / 10_000;
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// The workers of `ep-7` by the stages of the page, in its order.
const STAGES: [(&str, &[&str]); 9] = [
    (
        "render on rented GPUs",
        &["render-1", "render-2", "render-3", "render-4"],
    ),
    ("review pilot clips", &["pilot-review"]),
    (
        "review rendered clips",
        &["reader-1", "reader-2", "reader-3", "reader-4"],
    ),
    ("finish the film", &["finish"]),
    ("texts for the video page", &["texts"]),
    ("thumbnail and dry run", &["thumbnail"]),
    ("second finishing pass", &["second-pass"]),
    ("voice fixes", &["voice"]),
    ("one shot redone", &["reshoot"]),
];

/// The first line of the checklist: the `ep-7` sample gives the totals of its docs page to the
/// cent, stage by stage, all workers, the coordinator and the run, and the coordinator's share of
/// the run's cost, 31 % in whole percent.
#[test]
fn ep_7_gives_the_totals_of_its_page_to_the_cent() {
    let log = named("ep-7");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = World::of(&log, end);
    let store = world::store(&log, end.after);
    let (tree, cost) = tree_and_cost(&store, &world);
    let time = world::rebuilt(Time::default(), &store);
    let spine = Spine::of(&tree);
    let lines = cost.lines(&spine, &world.accounts);
    assert_eq!(lines.waiting, Amounts::default(), "nothing of ep-7 waits");
    let runs = spine.runs();
    let [run] = runs.as_slice() else {
        panic!("ep-7 is one run");
    };
    let agents = spine.agents_of(run.id);
    let page = Page {
        spine: &spine,
        lines: &lines.lines,
        time: &time,
        at: end.at,
        agents: agents
            .iter()
            .map(|agent| (agent.name.as_str().to_owned(), agent.id))
            .collect(),
    };
    let mut rows: Vec<String> = STAGES
        .iter()
        .map(|(title, names)| page.row(title, names))
        .collect();
    let workers: Vec<&str> = STAGES
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    rows.push(page.row("all workers", &workers));
    rows.push(page.row("coordinator", &["coordinator"]));
    let everyone: Vec<&str> = agents.iter().map(|agent| agent.name.as_str()).collect();
    rows.push(page.row("the run", &everyone));
    // The table of docs/examples/content-production.md, row by row, as the kit's own test of the
    // sample states it. The coordinator's agent-minutes are its 745 minutes of wall clock, and the
    // run's are the sum of its agents' totals, which the page leaves out: 1449 minutes.
    assert_eq!(
        rows,
        [
            "render on rented GPUs: 4 sessions, 473 requests, 688 tool calls, 164 agent-minutes, $39.47",
            "review pilot clips: 1 sessions, 119 requests, 130 tool calls, 16 agent-minutes, $8.42",
            "review rendered clips: 4 sessions, 215 requests, 390 tool calls, 85 agent-minutes, $19.59",
            "finish the film: 10 sessions, 626 requests, 734 tool calls, 161 agent-minutes, $28.14",
            "texts for the video page: 1 sessions, 47 requests, 72 tool calls, 14 agent-minutes, $2.99",
            "thumbnail and dry run: 2 sessions, 122 requests, 152 tool calls, 26 agent-minutes, $4.79",
            "second finishing pass: 3 sessions, 170 requests, 212 tool calls, 44 agent-minutes, $7.90",
            "voice fixes: 6 sessions, 393 requests, 454 tool calls, 142 agent-minutes, $32.54",
            "one shot redone: 3 sessions, 220 requests, 246 tool calls, 52 agent-minutes, $14.75",
            "all workers: 34 sessions, 2385 requests, 3078 tool calls, 704 agent-minutes, $158.57",
            "coordinator: 1 sessions, 664 requests, 664 tool calls, 745 agent-minutes, $70.42",
            "the run: 35 sessions, 3049 requests, 3742 tool calls, 1449 agent-minutes, $228.99",
        ],
        "the numbers of the content production page"
    );
    // The coordinator's share of the run's cost, in whole percent rounded half up.
    let part = page.money(&BTreeSet::from([page.agent("coordinator")]));
    let whole: u128 = lines
        .lines
        .iter()
        .filter(|line| line.run == run.id)
        .map(|line| line.amounts.money)
        .sum();
    assert_eq!(
        (dollars(part), dollars(whole)),
        ("$70.42".to_owned(), "$228.99".to_owned())
    );
    assert_eq!(
        (part * 200 + whole) / (whole * 2),
        31,
        "the coordinator's share"
    );
}

/// Adds the amounts of one request to the sum of a key.
fn add_to<K: Ord>(sums: &mut BTreeMap<K, Amounts>, key: K, one: &Amounts) {
    sums.entry(key).or_default().add(one);
}

/// Adds the row of a child to the row of its parent, by the text of the parent's key.
fn sum_into(sums: &mut BTreeMap<String, CostAmounts>, parent: &CostKey, child: &CostAmounts) {
    let sum = sums
        .entry(key_text(core::slice::from_ref(parent)))
        .or_default();
    *sum = within(sum.checked_add(child));
}

/// Rows of the API from sums of the projection, by the text of their keys.
fn as_rows(sums: Vec<(CostKey, Amounts)>) -> BTreeMap<String, CostAmounts> {
    sums.into_iter()
        .map(|(key, sum)| (key_text(&[key]), within(amounts(&sum))))
        .collect()
}

/// The property layer: the cost of each project equals the sum of its runs', of each run the sum
/// of its agents', of each agent the sum of what counts under it in each session, and of each
/// session the sum of its requests', at every checkpoint of every golden log. The children are
/// the tree's: the runs of a project and the agents of a run as the tree holds them, and each
/// request that the projection keeps, under the agent that the tree counts it under. The lines and
/// what waits are every request, each once.
#[test]
fn the_sum_of_the_children_equals_the_parent() {
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        for checkpoint in &log.views.checkpoints {
            let at = format!("{} after {}", name_of(&folder), checkpoint.after);
            let world = World::of(&log, checkpoint);
            let (tree, cost) = tree_and_cost(&world::store(&log, checkpoint.after), &world);
            let spine = Spine::of(&tree);
            let lines = cost.lines(&spine, &world.accounts);
            let mapped: Vec<CostLine> = lines.lines.iter().map(cost_line).collect();
            // The leaves: each request, one by one.
            let mut every = Amounts::default();
            let mut sessions: BTreeMap<SessionId, Amounts> = BTreeMap::new();
            let mut agents: BTreeMap<AgentId, Amounts> = BTreeMap::new();
            for (session, chain) in cost.chains() {
                for request in chain.requests.values() {
                    let one = Amounts::of(&request.cost, &request.tokens, request.cold);
                    every.add(&one);
                    if let Some(agent) = spine.counts_under(request.agent, *session) {
                        add_to(&mut sessions, *session, &one);
                        add_to(&mut agents, agent, &one);
                    }
                }
            }
            let mut counted = lines.waiting.clone();
            for line in &lines.lines {
                counted.add(&line.amounts);
            }
            assert_eq!(
                counted, every,
                "the lines and what waits are every request of {at}"
            );
            let of_requests = as_rows(
                sessions
                    .into_iter()
                    .map(|(session, sum)| (CostKey::Session { session }, sum))
                    .collect(),
            );
            assert_eq!(
                rows(&mapped, CostBy::Session, None),
                of_requests,
                "each session of {at}"
            );
            let by_agent = rows(&mapped, CostBy::Agent, None);
            let of_sessions = as_rows(
                agents
                    .into_iter()
                    .map(|(agent, sum)| (CostKey::Agent { agent }, sum))
                    .collect(),
            );
            assert_eq!(by_agent, of_sessions, "each agent of {at}");
            let mut of_agents = BTreeMap::new();
            for run in spine.runs() {
                for agent in spine.agents_of(run.id) {
                    let key = key_text(&[CostKey::Agent { agent: agent.id }]);
                    if let Some(row) = by_agent.get(&key) {
                        sum_into(&mut of_agents, &CostKey::Run { run: run.id }, row);
                    }
                }
            }
            let by_run = rows(&mapped, CostBy::Run, None);
            assert_eq!(by_run, of_agents, "each run of {at}");
            let mut of_runs = BTreeMap::new();
            for run in spine.runs() {
                if let Some(row) = by_run.get(&key_text(&[CostKey::Run { run: run.id }])) {
                    let project = CostKey::Project {
                        project: run.project,
                    };
                    sum_into(&mut of_runs, &project, row);
                }
            }
            assert_eq!(
                rows(&mapped, CostBy::Project, None),
                of_runs,
                "each project of {at}"
            );
        }
    }
}

/// The request list of each golden log: the texts of the events that the cost projection reads,
/// each id once, in the order of its first text. A log split as it stands would put the two texts
/// of an event that comes again into the two stores, and count it twice.
fn request_lists() -> Vec<(String, World, Vec<String>)> {
    world::folders()
        .into_iter()
        .map(|folder| {
            let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
            let end = log.views.checkpoints.last().expect("a last checkpoint");
            let world = World::of(&log, end);
            let mut ids = BTreeSet::new();
            let texts = log
                .texts
                .iter()
                .filter(|text| {
                    let (kind, id) = kind_and_id(text);
                    KINDS.contains(&kind.as_str()) && ids.insert(id)
                })
                .cloned()
                .collect();
            (name_of(&folder), world, texts)
        })
        .collect()
}

/// The property layer: the request list of a log split at any point into two stores, each
/// projected on its own, gives the money, the tokens and the requests of the whole. The cold
/// starts are left out: a cache that the first part warmed is cold where the second starts.
#[test]
fn a_request_list_split_anywhere_sums_to_the_whole() {
    let lists = request_lists();
    let kept_of = |which: usize, texts: &[String]| {
        let (_, world, _) = &lists[which];
        let projection = Cost::new(world.prices.clone(), world.zone.clone());
        let kept = kept(&world::rebuilt(projection, &world::stored(texts)));
        (kept.money, kept.unpriced, kept.requests, kept.tokens)
    };
    let wholes: Vec<_> = lists
        .iter()
        .enumerate()
        .map(|(which, (_, _, texts))| kept_of(which, texts))
        .collect();
    let mut runner = TestRunner::new(hive_core::strategy::config());
    runner
        .run(
            &(0..lists.len(), any::<prop::sample::Index>()),
            |(which, cut)| {
                let (name, _, texts) = &lists[which];
                let cut = cut.index(texts.len() + 1);
                let first = kept_of(which, &texts[..cut]);
                let second = kept_of(which, &texts[cut..]);
                let mut tokens = first.3;
                tokens.add(&second.3);
                let parts = (
                    first.0 + second.0,
                    first.1 + second.1,
                    first.2 + second.2,
                    tokens,
                );
                prop_assert_eq!(&parts, &wholes[which], "{} cut after {}", name, cut);
                Ok(())
            },
        )
        .expect("the parts of every request list sum to the whole");
}

/// A request whose run starts later waits, and is counted from the checkpoint after the start,
/// with the same money (the decision of the person of 2026-12-08). Every golden log, with the
/// starts of its runs taken last: before they come, every request waits and no line is made; once
/// they come, nothing waits, the lines are those of the views, and they carry what waited.
#[test]
fn a_request_before_the_start_of_its_run_waits_and_then_counts() {
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        let name = name_of(&folder);
        let end = log.views.checkpoints.last().expect("a last checkpoint");
        assert_eq!(
            end.after as usize,
            log.texts.len(),
            "the last checkpoint of {name} is the whole log"
        );
        let world = World::of(&log, end);
        let (starts, rest): (Vec<String>, Vec<String>) = log
            .texts
            .iter()
            .cloned()
            .partition(|text| kind_and_id(text).0 == "run.started");
        let (tree, cost) = tree_and_cost(&world::stored(&rest), &world);
        let before = cost.lines(&Spine::of(&tree), &world.accounts);
        assert!(
            before.lines.is_empty(),
            "no line of {name} before its runs start"
        );
        assert_eq!(before.waiting, kept(&cost), "every request of {name} waits");
        let mut all = rest;
        all.extend(starts);
        let (tree, cost) = tree_and_cost(&world::stored(&all), &world);
        let after = cost.lines(&Spine::of(&tree), &world.accounts);
        assert_eq!(
            after.waiting,
            Amounts::default(),
            "nothing of {name} waits once its runs start"
        );
        let mut counted = Amounts::default();
        for line in &after.lines {
            counted.add(&line.amounts);
        }
        assert_eq!(
            counted, before.waiting,
            "the lines of {name} carry what waited"
        );
        let observed = observed_only(&log);
        let mapped: Vec<CostLine> = after.lines.iter().map(cost_line).collect();
        assert_eq!(
            as_set(&mapped, observed),
            as_set(&end.views.cost_lines, observed),
            "the cost lines of {name} once its runs started"
        );
    }
}

/// The projections of this block, followed through a store that takes the twelve hours of `ep-7`
/// in batches, equal the projections rebuilt from the whole log. Each catches up after each batch
/// through the contract's `catch_up`, as the followers of B08 do for each projection they hold. The
/// join with B08 runs the same check through `Followers` and its `rebuilt_as_followed`, in place
/// of the loop of this test.
#[test]
fn the_projections_followed_equal_the_projections_rebuilt() {
    let log = named("ep-7");
    let end = log.views.checkpoints.last().expect("a last checkpoint");
    let world = World::of(&log, end);
    let make = || {
        (
            Cost::new(world.prices.clone(), world.zone.clone()),
            Time::default(),
            Limits::default(),
        )
    };
    let whole = world::stored(&log.texts);
    let (cost, time, limits) = make();
    let rebuilt = (
        world::rebuilt(cost, &whole),
        world::rebuilt(time, &whole),
        world::rebuilt(limits, &whole),
    );
    for batch in [1, 3, 64] {
        let mut store = world::stored(&[]);
        let reader = store.reader();
        let (mut cost, mut time, mut limits) = make();
        let mut at: [Option<Position>; 3] = [None; 3];
        for texts in log.texts.chunks(batch) {
            store
                .append(texts.to_vec())
                .expect("the store in memory appends");
            let followed: [&mut dyn Projection; 3] = [&mut cost, &mut time, &mut limits];
            for (projection, at) in followed.into_iter().zip(&mut at) {
                *at =
                    catch_up(projection, &reader, at.as_ref()).expect("the store in memory reads");
            }
        }
        assert!(cost == rebuilt.0, "cost followed in batches of {batch}");
        assert!(time == rebuilt.1, "time followed in batches of {batch}");
        assert!(limits == rebuilt.2, "limits followed in batches of {batch}");
    }
}
