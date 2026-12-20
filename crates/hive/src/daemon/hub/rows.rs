//! The answer rows in the hub (`hive_api::server::rows`): a hub over a store on SQLite, whose log
//! holds the seed log of the mock but for the groups that folded and whose rows hold those groups,
//! as the fold writes them, answers every run, agent and session of the seed, each list in one
//! order across its projections and the rows, and a run that its projections hold from them alone.
//! The other tests of the hub read no rows.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_api::contract::door::{Door, Token};
use hive_api::contract::views::{NodeView, One, Page, RunView, SessionView};
use hive_api::server::InstallationFacts;
use hive_api::server::read::{Every, Projected, Unmade, Whole, World};
use hive_api::server::rows::{Named, RUNS, SESSIONS, SessionRow, of_group};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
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

use super::{Hub, Parts, Request, Served};
use crate::daemon::diagnostics::Diagnostics;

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

/// The views of the seed's projections, in the world of a hub of the node `home` at `at`.
fn projected<'a>(
    followers: &'a Followers,
    world: &'a World,
    home: NodeId,
    at: Timestamp,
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
        made: &Unmade,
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
    let every = Every(projected(&unfolded, &world, node, at));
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
            rows: of_group(&projected(&followers, &world, node, at), group)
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
