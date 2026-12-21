//! The answer rows in the hub (`hive_api::server::rows`): a hub over a store on SQLite, whose log
//! holds the seed log of the mock but for the groups that folded and whose rows hold those groups,
//! as the fold writes them, answers every run, agent and session of the seed, each list in one
//! order across its projections and the rows, and a run that its projections hold from them alone.
//! Its list of the router is the one that a hub over the whole log gives, across the items that its
//! ledger makes and the rows of the family `router`. The other tests of the hub read no rows.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_api::contract::door::{Door, Token};
use hive_api::contract::error::Problem;
use hive_api::contract::findings::FindingView;
use hive_api::contract::router::RouterSessionView;
use hive_api::contract::views::{NodeView, One, Page, RunView, SessionView};
use hive_api::server::InstallationFacts;
use hive_api::server::read::{Every, Keep, Made, Projected, Unmade, Whole, World};
use hive_api::server::rows::{Named, ROUTER, RUNS, SESSIONS, SessionRow, of_group};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::cost::Count;
use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_router::shadow::ledger::Ledger;
use hive_store::contract::{Appended, MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::ingest::{Home, Ingest};
use hive_store::log::fold::{Folded, FoldedRead, FoldedWrite as _, Group, Mark, Narrow, Order};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::limits::Limits;
use hive_store::projections::tasks::Tasks;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::golden::standing::seed_world;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::home::Home as TestHome;
use serde::de::DeserializeOwned;

use super::{Given, Hub, Parts, Request, Served};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::router::{Routed, Routing};

/// The port of the daemon of the test.
const PORT: u16 = 4317;

/// The body of a `GET` to the hub that is answered `200`, read as `T`.
fn got<T: DeserializeOwned>(hub: &mut Hub<SqliteStore>, target: &str) -> T {
    let token = Token::from_bytes([7; 32]);
    let (host, bearer) = (
        format!("127.0.0.1:{PORT}"),
        format!("Bearer {}", token.as_str()),
    );
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let answer = match hub.serve(&Request {
        method: "GET",
        path,
        query,
        headers: &[("Host", &host), ("Authorization", &bearer)],
        body: b"",
    }) {
        Served::Whole(answer) => answer,
        _ => panic!("GET {target} is answered whole"),
    };
    assert_eq!(answer.status, 200, "GET {target}");
    serde_json::from_slice(&answer.body).unwrap_or_else(|why| panic!("GET {target}: {why}"))
}

/// The projections of the seed log, each that folds added as parted.
fn followed(store: &MemoryStore) -> Followers {
    let stated = seed_world();
    let zone = Zone::named(&stated.zone).expect("the zone of the seed");
    let mut followers = Followers::new();
    let added = (|| {
        followers.add_parted(Tree::default())?;
        followers.add_parted(Activity::default())?;
        followers.add_parted(Decisions::default())?;
        followers.add_parted(Cost::new(stated.prices.clone(), zone))?;
        followers.add_parted(Time::default())?;
        followers.add_parted(Limits::default())?;
        followers.add(Tasks::default())
    })();
    added.expect("each projection is added once");
    followers
        .catch_up(&store.reader())
        .expect("the store in memory reads");
    followers
}

/// The views of the seed's projections, in the world of a hub of the node `home` at `at`, with
/// `made` the lists made beside them.
fn projected<'a>(
    followers: &'a Followers,
    world: &'a World,
    home: NodeId,
    at: Timestamp,
    made: &'a dyn Made,
) -> Projected<'a> {
    Projected {
        tree: followers.get().expect("the tree"),
        activity: followers.get().expect("the activity"),
        decisions: followers.get().expect("the decisions"),
        cost: followers.get().expect("cost"),
        time: followers.get().expect("time"),
        limits: followers.get().expect("limits"),
        tasks: followers.get().expect("tasks"),
        projects: &[],
        world,
        made,
        here: Some(home),
        at,
        rows: None,
    }
}

/// Whether a group that ended is whole, as the tests of the server judge it
/// (`tests/server/pages.rs`): a run shown as itself, closed over its agents and their sessions,
/// and apart from the agents of other groups. A part leaves the figures of what stands to the fold.
fn whole(tree: &Tree, group: &Group) -> bool {
    let of = |agent: &AgentId| group.agents.contains(agent);
    let shown = tree.run(group.run).is_some_and(|run| run.id == group.run);
    let closed = group
        .runs
        .iter()
        .flat_map(|run| tree.agents(*run))
        .all(|node| {
            of(&node.agent.id)
                && tree
                    .sessions(node.agent.id)
                    .iter()
                    .all(|session| group.sessions.contains(&session.id))
        });
    let apart = tree
        .runs()
        .iter()
        .flat_map(|run| tree.agents(run.id))
        .all(|node| {
            node.agent
                .parent
                .is_none_or(|parent| of(&parent) == of(&node.agent.id))
        });
    shown && closed && apart
}

/// A hub over a store on SQLite reads the answers of the groups that folded from the rows of
/// its store, beside its projections: each list holds every run and session of the seed once, in
/// one order across the two, page by page as whole, and each folded run and session is answered
/// by its id. A row of a run that its projections hold is not read: they win. What the folded
/// groups name of the world is seeded from the rows as the job that folds adds it, and the nodes
/// list it.
#[test]
fn a_hub_on_sqlite_answers_the_folded_groups_from_its_rows() {
    let seed = GoldenLog::read(&hive_testkit::mock_api::seed::folder())
        .unwrap_or_else(|why| panic!("{why}"));
    let mut memory = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_bytes([3; 16])));
    for text in &seed.texts {
        memory
            .append(vec![text.clone()])
            .expect("the store takes a line");
    }
    let at = seed.views.checkpoints.last().expect("a checkpoint").at;
    let clock = Arc::new(SimulatedClock::new(at));
    let entropy = Arc::new(SeededEntropy::new(11));
    let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
    let (node, person, unfiled) = (
        made().id(NodeId::new),
        made().id(PersonId::new),
        made().id(ProjectId::new),
    );
    let world = World {
        nodes: vec![(node, None)],
        ..World::default()
    };
    let mut followers = followed(&memory);
    let unfolded = followed(&memory);
    let every = Every(projected(&unfolded, &world, node, at, &Unmade));
    let before: Timestamp = "2100-01-01T00:00:00.000Z".parse().expect("a time");
    let tree: &Tree = followers.get().expect("the tree");
    let groups: Vec<_> = followers
        .ended(before)
        .into_iter()
        .filter(|group| whole(tree, group))
        .step_by(2)
        .collect();
    assert!(!groups.is_empty(), "a group of the seed ended");
    let mark = Mark::of("build", "prices", "UTC", &[("tree", 1)], &[0; 32]);
    let fold_at = *followers.at().expect("the projections took the log");
    let mut folded: Vec<Folded> = groups
        .iter()
        .map(|group| Folded {
            group: group.clone(),
            mark,
            at: fold_at,
            rows: of_group(&projected(&followers, &world, node, at, &Unmade), group)
                .expect("the rows of a group are made"),
        })
        .collect();
    for group in &groups {
        followers.forget_group(group);
    }
    // A row of a run that the projections of the hub hold, with a figure of its own: the hub
    // answers the run from its projections.
    let standing = Whole::runs(&every)
        .into_iter()
        .find(|view| {
            groups
                .iter()
                .all(|group| !group.runs.contains(&view.run.id))
        })
        .expect("a run of the seed stands");
    let mut stale = standing.clone();
    stale.agents += 7;
    let mut row = hive_store::log::fold::Row::new(
        RUNS,
        standing.run.id.to_string(),
        hive_store::log::fold::Place {
            at: Some(standing.run.started_at),
            id: uuid::Uuid::from_bytes(*standing.run.id.as_bytes()),
        },
    );
    row.run = Some(standing.run.id);
    row.data = Some(serde_json::to_string(&stale).expect("a view is written"));
    folded.push(Folded {
        group: Group::of(standing.run.id),
        mark,
        at: fold_at,
        rows: vec![row],
    });
    let folded_runs: BTreeSet<RunId> = groups.iter().flat_map(|g| g.runs.clone()).collect();
    let folded_sessions: BTreeSet<SessionId> =
        groups.iter().flat_map(|g| g.sessions.clone()).collect();

    let home = TestHome::new("rows").expect("a home of the test");
    let mut store = SqliteStore::open(
        home.folder(),
        made(),
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .expect("the store of the test opens")
    .store;
    for text in &seed.texts {
        let event: serde_json::Value = serde_json::from_str(text).expect("a line of JSON");
        let of_folded = |field: &str| {
            event[field].as_str().is_some_and(|id| {
                folded_runs.iter().any(|run| run.to_string() == id)
                    || folded_sessions
                        .iter()
                        .any(|session| session.to_string() == id)
            })
        };
        if !(of_folded("run") || of_folded("session")) {
            let appended = store
                .append(vec![text.clone()])
                .expect("the store takes a line");
            assert!(
                !matches!(appended.as_slice(), [Appended::Refused(_)]),
                "the store takes the line: {appended:?}"
            );
        }
    }
    store.fold(&folded).expect("the rows are written");
    let reader = store.reader();
    let held = reader
        .page(
            &mark,
            RUNS,
            Order::NewestFirst,
            None,
            &Narrow::default(),
            core::num::NonZeroUsize::MIN.saturating_add(99),
        )
        .expect("the rows read");
    assert!(held.len() > 1, "the store holds the rows of runs");
    let token = Token::from_bytes([7; 32]);
    let mut hub = Hub::new(Parts {
        store,
        ingest: Ingest::new(Home {
            node,
            person,
            unfiled,
        }),
        adapters: vec![Arc::new(ClaudeCode::observing())],
        door: Door::new(PORT, token, Actor::Person { person }, Vec::new()),
        installation: InstallationFacts {
            node,
            person,
            zone: "UTC".to_owned(),
        },
        clock: Arc::clone(&clock) as _,
        entropy,
        diagnostics: Diagnostics::new().0,
    });
    let ids = |runs: &[RunView]| -> Vec<RunId> { runs.iter().map(|view| view.run.id).collect() };
    let page: Page<RunView> = got(&mut hub, "/v1/runs?limit=1000");
    assert!(
        ids(&page.items)
            .iter()
            .all(|run| !folded_runs.contains(run)),
        "a hub that reads no rows answers from its projections alone"
    );
    hub.read_rows(reader, mark).expect("the rows read");
    // What the folded groups name, seeded from the rows, is what the job that folds adds of each
    // group, and the nodes list the node and the harness of each folded session.
    let seeded = hub.rows.as_ref().map(|rows| rows.named.clone());
    if let Some(rows) = hub.rows.as_mut() {
        rows.named = Named::default();
    }
    for group in &folded {
        hub.rows_folded(&group.rows)
            .expect("the rows name what they hold");
    }
    assert_eq!(
        hub.rows.as_ref().map(|rows| rows.named.clone()),
        seeded,
        "the named of the fold"
    );
    let nodes: serde_json::Value = got(&mut hub, "/v1/nodes");
    let nodes: Vec<NodeView> =
        serde_json::from_value(nodes["items"].clone()).expect("the nodes are a list");
    for row in folded.iter().flat_map(|group| &group.rows) {
        if row.family != SESSIONS {
            continue;
        }
        let held: SessionRow =
            serde_json::from_str(row.data.as_deref().unwrap_or_default()).expect("a session row");
        let placement = &held.view.session.placement;
        let listed = nodes.iter().find(|view| view.node == placement.node());
        assert!(
            listed.is_some_and(|view| view
                .harnesses
                .iter()
                .any(|seen| seen.harness == *placement.harness())),
            "the node and the harness of the folded session {}",
            held.view.session.id
        );
    }
    let page: Page<RunView> = got(&mut hub, "/v1/runs?limit=1000");
    assert_eq!(ids(&page.items), ids(&Whole::runs(&every)), "the runs");
    let mut walked = Vec::new();
    let mut target = "/v1/runs?limit=1".to_owned();
    loop {
        let page: Page<RunView> = got(&mut hub, &target);
        walked.extend(ids(&page.items));
        match page.next {
            Some(next) => target = format!("/v1/runs?limit=1&next={}", next.as_str()),
            None => break,
        }
    }
    assert_eq!(walked, ids(&page.items), "the runs page by page");
    let listed = page
        .items
        .iter()
        .find(|view| view.run.id == standing.run.id)
        .expect("the run that stands is listed");
    assert_ne!(listed.agents, stale.agents, "the projections win");
    for run in &folded_runs {
        let one: One<RunView> = got(&mut hub, &format!("/v1/runs/{run}"));
        assert_eq!(one.item.run.id, *run, "the folded run {run}");
    }
    let sessions: Page<SessionView> = got(&mut hub, "/v1/sessions?limit=1000");
    let session_ids: Vec<SessionId> = sessions.items.iter().map(|view| view.session.id).collect();
    let all: Vec<SessionId> = Whole::sessions(&every)
        .iter()
        .map(|view| view.session.id)
        .collect();
    assert_eq!(session_ids, all, "the sessions");
    for session in folded_sessions
        .iter()
        .filter(|session| all.contains(session))
    {
        let one: One<SessionView> = got(&mut hub, &format!("/v1/sessions/{session}"));
        assert_eq!(
            one.item.session.id, *session,
            "the folded session {session}"
        );
    }
}

/// The list of the router of a ledger and a projection of cost that followed the whole log, as the
/// daemon makes it ([`Routed`]), and no finding.
struct Router<'a>(Routed<'a>);

impl Made for Router<'_> {
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        self.0.items()
    }

    fn router_session(&self, session: SessionId) -> Result<Option<RouterSessionView>, Problem> {
        self.0.item(session)
    }

    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        Ok(Vec::new())
    }
}

/// The ids of the hubs of the router test.
#[derive(Clone, Copy)]
struct Ids {
    node: NodeId,
    person: PersonId,
    unfiled: ProjectId,
}

/// A hub over `store` that prices the seed's requests by the seed's table, in the seed's zone,
/// with the seed's projects in its world.
fn seeded_hub(store: SqliteStore, ids: Ids, at: Timestamp) -> Hub<SqliteStore> {
    let stated = seed_world();
    let token = Token::from_bytes([7; 32]);
    Hub::with(
        Parts {
            store,
            ingest: Ingest::new(Home {
                node: ids.node,
                person: ids.person,
                unfiled: ids.unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(
                PORT,
                token,
                Actor::Person { person: ids.person },
                Vec::new(),
            ),
            installation: InstallationFacts {
                node: ids.node,
                person: ids.person,
                zone: stated.zone.clone(),
            },
            clock: Arc::new(SimulatedClock::new(at)),
            entropy: Arc::new(SeededEntropy::new(13)),
            diagnostics: Diagnostics::new().0,
        },
        Given {
            world: World {
                projects: vec![(None, stated.projects.clone())],
                ..World::default()
            },
            prices: Some(stated.prices.clone()),
            ..Given::default()
        },
    )
}

/// A store on SQLite in `home` that holds `texts`.
fn sqlite_of(home: &TestHome, texts: &[String], made: hive_core::clock::Draw) -> SqliteStore {
    let mut store = SqliteStore::open(
        home.folder(),
        made,
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .expect("the store of the test opens")
    .store;
    for text in texts {
        let appended = store
            .append(vec![text.clone()])
            .expect("the store takes a line");
        assert!(
            !matches!(appended.as_slice(), [Appended::Refused(_)]),
            "the store takes the line: {appended:?}"
        );
    }
    store
}

/// The items of every page of `target`, a list of the router, read `limit` at a time by
/// following the `next` of each page.
fn router_walked(hub: &mut Hub<SqliteStore>, target: &str, limit: usize) -> Vec<RouterSessionView> {
    let join = if target.contains('?') { '&' } else { '?' };
    let first = format!("{target}{join}limit={limit}");
    let mut items = Vec::new();
    let mut page: Page<RouterSessionView> = got(hub, &first);
    loop {
        items.extend(page.items);
        match page.next {
            Some(next) => page = got(hub, &format!("{first}&next={}", next.as_str())),
            None => return items,
        }
    }
}

/// The text of a decision of shadow mode for the session whose start is `started`, made from the
/// seed's own decision `decided`: of the session's run, agent and node, for its workspace.
fn decision_for(decided: &str, started: &str) -> String {
    let mut decision: serde_json::Value = serde_json::from_str(decided).expect("a line of JSON");
    let started: serde_json::Value = serde_json::from_str(started).expect("a line of JSON");
    decision["id"] = "01a24aff-0000-700e-80ff-000000000000".into();
    for field in ["at", "node", "run", "agent", "session"] {
        decision[field] = started[field].clone();
    }
    decision["data"]["placement"]["node"] = started["node"].clone();
    decision["data"]["placement"]["workspace"] = started["data"]["workspace"].clone();
    serde_json::to_string(&decision).expect("a decision is written")
}

/// The list of the router of a hub whose groups folded is answered as before the fold: the hub
/// over a store on SQLite whose log holds the seed log but for the groups that folded, and whose
/// rows hold those groups as the fold writes them, with the items of the list of the router that
/// a ledger and a projection of cost that followed the whole log make, answers
/// `GET /v1/router/sessions` as a hub over the whole log does: whole, a page of one at a time,
/// and filtered by a project and by a run. A folded session with a decision and requests is among
/// them. Memory wins: a session that memory and a row both hold is listed once, both where the
/// projections hold the session and where the ledger alone does. A hub opened again over the same
/// store answers the same.
#[test]
fn a_folded_groups_router_sessions_are_answered_as_before_the_fold() {
    let seed = GoldenLog::read(&hive_testkit::mock_api::seed::folder())
        .unwrap_or_else(|why| panic!("{why}"));
    let at = seed.views.checkpoints.last().expect("a checkpoint").at;
    let clock = SimulatedClock::new(at);
    let entropy = SeededEntropy::new(17);
    let made = || draw(&clock, &entropy).expect("seeded entropy draws");
    let ids = Ids {
        node: made().id(NodeId::new),
        person: made().id(PersonId::new),
        unfiled: made().id(ProjectId::new),
    };
    let world = World {
        nodes: vec![(ids.node, None)],
        ..World::default()
    };
    let store_of = |texts: &[String]| {
        let mut memory = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_bytes([5; 16])));
        for text in texts {
            memory
                .append(vec![text.clone()])
                .expect("the store takes a line");
        }
        memory
    };
    let kind_of =
        |text: &str| -> serde_json::Value { serde_json::from_str(text).expect("a line of JSON") };
    let session_of = |text: &str| kind_of(text)["session"].as_str().map(str::to_owned);
    let requested: BTreeSet<String> = seed
        .texts
        .iter()
        .filter(|text| kind_of(text)["kind"] == "model_request.completed")
        .filter_map(|text| session_of(text))
        .collect();
    // The whole groups that ended and hold a session that made requests fold: the others stand,
    // so that a page interleaves the sessions that stand with those that folded.
    let before: Timestamp = "2100-01-01T00:00:00.000Z".parse().expect("a time");
    let groups_of = |followers: &Followers| -> Vec<Group> {
        let tree: &Tree = followers.get().expect("the tree");
        followers
            .ended(before)
            .into_iter()
            .filter(|group| {
                whole(tree, group)
                    && group
                        .sessions
                        .iter()
                        .any(|session| requested.contains(&session.to_string()))
            })
            .collect()
    };

    // The seed's one decision is for a session that does not fold: one more is added for a folded
    // session that made requests, before its start, so that its prediction is not empty.
    let mut texts = seed.texts.clone();
    let groups = groups_of(&followed(&store_of(&texts)));
    assert!(
        !groups.is_empty(),
        "a group of the seed that made requests ended"
    );
    let folded_sessions: BTreeSet<SessionId> =
        groups.iter().flat_map(|g| g.sessions.clone()).collect();
    let asked = requested
        .iter()
        .find(|session| folded_sessions.iter().any(|id| id.to_string() == **session))
        .expect("a folded session made requests")
        .clone();
    let decided = texts
        .iter()
        .find(|text| kind_of(text)["kind"] == "placement.decided")
        .expect("the seed decides a placement")
        .clone();
    let start = texts
        .iter()
        .position(|text| {
            kind_of(text)["kind"] == "session.started"
                && session_of(text).as_deref() == Some(asked.as_str())
        })
        .expect("the folded session started");
    let decision = decision_for(&decided, &texts[start]);
    texts.insert(start, decision);
    let memory = store_of(&texts);

    let mut followers = followed(&memory);
    assert_eq!(
        groups_of(&followers),
        groups,
        "the decision folds no other group"
    );
    let unfolded = followed(&memory);
    let mut ledgered = Followers::new();
    ledgered
        .add(Ledger::new())
        .expect("the ledger is added once");
    ledgered
        .catch_up(&memory.reader())
        .expect("the store in memory reads");
    let routing = Routing::default();
    let router = Router(Routed {
        ledger: ledgered.get().expect("the ledger"),
        cost: unfolded.get().expect("cost"),
        routing: &routing,
    });
    let mark = Mark::of("build", "prices", "UTC", &[("tree", 1)], &[0; 32]);
    let fold_at = *followers.at().expect("the projections took the log");
    let folded: Vec<Folded> = groups
        .iter()
        .map(|group| Folded {
            group: group.clone(),
            mark,
            at: fold_at,
            rows: of_group(&projected(&followers, &world, ids.node, at, &router), group)
                .expect("the rows of a group are made"),
        })
        .collect();
    for group in &groups {
        followers.forget_group(group);
    }
    let folded_runs: BTreeSet<RunId> = groups.iter().flat_map(|g| g.runs.clone()).collect();
    let of_folded = |text: &String| {
        let event = kind_of(text);
        ["run", "session"].iter().any(|field| {
            event[*field].as_str().is_some_and(|id| {
                folded_runs.iter().any(|run| run.to_string() == id)
                    || folded_sessions
                        .iter()
                        .any(|session| session.to_string() == id)
            })
        })
    };
    let kept: Vec<String> = texts
        .iter()
        .filter(|text| !of_folded(text))
        .cloned()
        .collect();

    // The hub over the whole log, and its answers before it reads any row.
    let whole_home = TestHome::new("router-whole").expect("a home of the test");
    let mut whole_store = sqlite_of(&whole_home, &texts, made());
    whole_store.fold(&folded).expect("the rows are written");
    let whole_reader = whole_store.reader();
    let mut whole_hub = seeded_hub(whole_store, ids, at);
    let all: Page<RouterSessionView> = got(&mut whole_hub, "/v1/router/sessions?limit=1000");
    let all = all.items;
    let sessions = |items: &[RouterSessionView]| -> Vec<SessionId> {
        items.iter().map(|item| item.session).collect()
    };
    let listed_folded: Vec<&RouterSessionView> = all
        .iter()
        .filter(|item| folded_sessions.contains(&item.session))
        .collect();
    assert!(
        listed_folded.iter().any(|item| item.prediction.is_some()
            && item.requests != Count::ZERO
            && item.session.to_string() == asked),
        "a folded session with a decision and requests is listed: {listed_folded:?}"
    );
    let of_rows: Vec<bool> = all
        .iter()
        .map(|item| folded_sessions.contains(&item.session))
        .collect();
    let (first, last) = (
        of_rows.iter().position(|folded| !folded),
        of_rows.iter().rposition(|folded| !folded),
    );
    assert!(
        first
            .zip(last)
            .is_some_and(|(first, last)| of_rows[first..last].contains(&true)),
        "a folded session is listed between two that stand: {of_rows:?}"
    );
    let filters: Vec<String> = all
        .iter()
        .flat_map(|item| {
            [
                format!("project={}", item.project),
                format!("run={}", item.run),
            ]
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let answers = |hub: &mut Hub<SqliteStore>| -> Vec<Vec<RouterSessionView>> {
        let mut answers = vec![
            got::<Page<RouterSessionView>>(hub, "/v1/router/sessions?limit=1000").items,
            router_walked(hub, "/v1/router/sessions", 1),
        ];
        for filter in &filters {
            answers.push(router_walked(
                hub,
                &format!("/v1/router/sessions?{filter}"),
                1,
            ));
        }
        answers
    };
    let expected = answers(&mut whole_hub);
    assert_eq!(expected[1], all, "the list of the whole log page by page");

    // The hub whose groups folded answers the same from its rows.
    let folded_home = TestHome::new("router-folded").expect("a home of the test");
    let mut folded_store = sqlite_of(&folded_home, &kept, made());
    folded_store.fold(&folded).expect("the rows are written");
    let folded_reader = folded_store.reader();
    let side_reader = folded_store.reader();
    let mut folded_hub = seeded_hub(folded_store, ids, at);
    let unread: Page<RouterSessionView> = got(&mut folded_hub, "/v1/router/sessions?limit=1000");
    assert!(
        unread
            .items
            .iter()
            .all(|item| !folded_sessions.contains(&item.session)),
        "a hub that reads no rows lists no folded session"
    );
    folded_hub
        .read_rows(folded_reader, mark)
        .expect("the rows read");
    assert_eq!(answers(&mut folded_hub), expected, "the folded hub");
    let routed_rows = folded
        .iter()
        .flat_map(|group| &group.rows)
        .filter(|row| row.family == ROUTER)
        .count();
    assert!(routed_rows > 0, "the fold writes rows of the router");

    // Memory wins: the hub over the whole log lists each session once when it reads the rows.
    whole_hub
        .read_rows(whole_reader, mark)
        .expect("the rows read");
    assert_eq!(
        answers(&mut whole_hub),
        expected,
        "the whole hub over the rows"
    );
    // And where the projections forgot the folded groups but the ledger did not, as on a daemon
    // whose ledger is not parted.
    let named = Named::default();
    let over_rows = Projected {
        rows: Some(hive_api::server::read::Rows {
            folds: &side_reader,
            mark,
            log: &side_reader,
            named: &named,
        }),
        ..projected(&followers, &world, ids.node, at, &router)
    };
    let (listed, more) =
        hive_api::server::read::Views::router_sessions(&over_rows, &Keep::default(), None, 1000)
            .expect("the list is made");
    assert!(!more, "one page holds the list");
    assert_eq!(sessions(&listed), sessions(&all), "memory wins over a row");

    // A hub opened again over the same store answers the same.
    drop(folded_hub);
    let reopened = SqliteStore::open(
        folded_home.folder(),
        made(),
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .expect("the store of the test opens again")
    .store;
    let reopened_reader = reopened.reader();
    let mut reopened_hub = seeded_hub(reopened, ids, at);
    reopened_hub
        .read_rows(reopened_reader, mark)
        .expect("the rows read");
    assert_eq!(answers(&mut reopened_hub), expected, "the hub opened again");
}
