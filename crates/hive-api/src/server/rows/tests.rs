//! The empty runs in the lists: which runs are empty, that each list leaves out what belongs to
//! them and counts it page by page, and that a list says the same of them from memory, from the
//! rows, and from both.

use core::cell::RefCell;
use std::collections::BTreeSet;

use hive_core::event::ReadEvent;
use hive_core::id::{AgentId, RunId, SessionId};
use hive_store::contract::{MemoryStore, Store as _, Writer as _};
use hive_store::log::fold::{Folded, FoldedWrite as _, MemoryFolds};
use hive_store::log::follow::Followers;
use hive_store::projections::tasks::Tasks;
use serde_json::{Value, json};

use super::*;
use crate::contract::cursor::Cursor;
use crate::contract::routes::ROUTES;
use crate::server::read::fixture::{id, store_id};
use crate::server::read::{Every, Sifted, Unfollowed, Unmade, Whole as _, World};
use crate::server::{InstallationFacts, State, served};

/// What happens in the session of a run of the tests.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    /// It starts and ends: the run is empty.
    Nothing,
    /// It starts and does not end.
    Lives,
    /// It starts and is presumed lost: the run is empty, since that end stands.
    Lost,
    /// A turn starts in it.
    Turn,
    /// A request is made, and no turn is known.
    Request,
    /// A tool is called, and no turn is known.
    Call,
    /// The end of a call is known, and neither the call nor a turn.
    Finished,
    /// A reading of its status states a cost, and no request is known.
    Cost,
    /// A reading of its status states a context and no cost.
    Context,
    /// A request failed.
    Failed,
    /// A request was refused.
    Refused,
    /// A request was retried.
    Retried,
    /// A request fell back to another model.
    FellBack,
    /// A report on a request that did not come.
    Reported,
    /// A permission is decided, and its request is not known.
    Decided,
    /// A reading of its status states no cost: the run is empty.
    Read,
    /// A report on its start names its account: the run is empty.
    Account,
    /// It asks the person for a permission, and no turn is known.
    Asked,
    /// The run has a task.
    Task,
    /// Its context is compacted.
    Compacted,
    /// A worker starts in it.
    Worker,
    /// It ends, goes on and ends again: somebody came back to it, so the run is not empty.
    Resumed,
    /// Hive launched it, in a run of an id that it made, as it makes that of every launch.
    Launched,
    /// The run is one that Hive did not open around the session.
    Named,
    /// The run was stopped.
    Stopped,
}

/// The runs of the log of the tests, the oldest first.
const RUNS_OF_LOG: &[What] = &[
    What::Nothing,
    What::Turn,
    What::Nothing,
    What::Nothing,
    What::Nothing,
    What::Request,
    What::Lost,
    What::Call,
    What::Compacted,
    What::Nothing,
    What::Worker,
    What::Resumed,
    What::Launched,
    What::Nothing,
    What::Nothing,
    What::Named,
    What::Stopped,
    What::Lives,
    What::Asked,
    What::Task,
    What::Nothing,
    What::Finished,
    What::Cost,
    What::Read,
    What::Account,
    What::Context,
    What::Failed,
    What::Refused,
    What::Retried,
    What::FellBack,
    What::Reported,
    What::Decided,
];

/// Whether a run of the log is empty.
fn is_empty(what: What) -> bool {
    matches!(
        what,
        What::Nothing | What::Lost | What::Read | What::Account
    )
}

/// The run, the agent and the session of the run `n` of the log.
fn ids(n: usize, what: What) -> (RunId, AgentId, SessionId) {
    let n = u32::try_from(n).expect("a small number");
    let session: SessionId = id(0x1000 + n);
    let run = match what {
        What::Named | What::Launched => id(0x2000 + n),
        _ => RunId::derived(session),
    };
    (run, AgentId::derived(session), session)
}

/// The lines of the log, in the order of their times: each run starts a minute after the one
/// before it.
fn lines() -> Vec<String> {
    let mut lines = Vec::new();
    for (n, what) in RUNS_OF_LOG.iter().enumerate() {
        let (run, agent, session) = ids(n, *what);
        // The start of the session is the third line of its run.
        let started: hive_core::event::EventId =
            id(u32::try_from(0x10000 + lines.len() + 2).expect("a small number"));
        let mut line = |second: usize, kind: &str, source: &str, of: (bool, bool), data: Value| {
            let number = u32::try_from(0x10000 + lines.len()).expect("a small number");
            let turn = matches!(
                kind,
                "turn.started"
                    | "tool.called"
                    | "tool.finished"
                    | "permission.requested"
                    | "model_request.completed"
                    | "model_request.failed"
                    | "model_request.refused"
                    | "model_request.retried"
                    | "model_request.fell_back"
                    | "model_request.reported"
                    | "permission.decided"
            );
            let actor = match kind {
                "run.started" => {
                    json!({"kind": "person", "person": id::<hive_core::id::PersonId>(2)})
                }
                _ => Value::Null,
            };
            lines.push(
                json!({
                    "id": id::<hive_core::event::EventId>(number),
                    "at": format!("2030-01-07T08:{n:02}:{second:02}.000Z"),
                    "node": id::<NodeId>(1),
                    "source": source,
                    "run": run,
                    "agent": of.0.then_some(agent),
                    "session": of.1.then_some(session),
                    "turn": turn.then(|| id::<hive_core::id::TurnId>(0x3000)),
                    "actor": actor,
                    "kind": kind,
                    "version": 1,
                    "data": data,
                })
                .to_string(),
            );
        };
        let (none, of_agent, of_session) = ((false, false), (true, false), (true, true));
        line(
            0,
            "run.started",
            "hive",
            none,
            json!({"project": id::<ProjectId>(3 + u32::try_from(n % 2).expect("a small number")), "name": format!("session-{n}"), "trigger": "person", "parent": null, "step": null, "loop": null, "shape": null, "ticket": null, "owner": id::<hive_core::id::PersonId>(2)}),
        );
        line(
            0,
            "agent.started",
            "hive",
            of_agent,
            json!({"parent": null, "step": null, "template": null, "name": "coordinator", "role": null, "hosting": "own_session", "brief": null, "worker": null}),
        );
        if *what == What::Launched {
            line(
                0,
                "session.launched",
                "hive",
                of_session,
                json!({"rotation": null, "carry": null, "continues": null}),
            );
        }
        line(
            1,
            "session.started",
            "hook",
            of_session,
            json!({"harness": "hive-fake", "workspace": id::<hive_core::id::WorkspaceId>(5), "harness_id": format!("s-{n}")}),
        );
        match what {
            What::Turn => line(
                2,
                "turn.started",
                "hook",
                of_session,
                json!({"harness_id": "t1"}),
            ),
            What::Request => line(
                2,
                "model_request.completed",
                "hook",
                of_session,
                json!({"harness_id": "r1", "model": "fake-model", "tokens": {"input": 1, "output": 1, "cache_read": 0, "cache_write": []}, "billing": {"conditions": [], "uses": []}}),
            ),
            What::Call => line(
                2,
                "tool.called",
                "hook",
                of_session,
                json!({"harness_id": "c1", "tool": "Bash", "class": null}),
            ),
            What::Finished => line(
                2,
                "tool.finished",
                "hook",
                of_session,
                json!({"harness_id": "c1", "tool": "Bash", "outcome": "ok"}),
            ),
            What::Cost | What::Read | What::Context => line(
                2,
                "session.status_read",
                "status_line",
                of_session,
                json!({"harness_version": null, "model": "fake-model", "effort": null, "harness_cost": if *what == What::Cost { 4_160_000 } else { 0 }, "context": if *what == What::Context { json!(9_000) } else { Value::Null }, "context_window": 200_000, "limits": [], "cache": null, "profile": null}),
            ),
            What::Account => line(
                2,
                "session.reported",
                "telemetry",
                of_session,
                json!({"about": started, "on": {"kind": "started", "model": null, "effort": null, "account": {"kind": "listed", "account": id::<hive_core::id::AccountId>(0x7000)}, "derived_from": null}}),
            ),
            What::Failed => line(
                2,
                "model_request.failed",
                "telemetry",
                of_session,
                json!({"harness_id": "r1", "error": "overloaded_error"}),
            ),
            What::Refused => line(
                2,
                "model_request.refused",
                "telemetry",
                of_session,
                json!({"harness_id": "r1"}),
            ),
            What::Retried => line(
                2,
                "model_request.retried",
                "telemetry",
                of_session,
                json!({"harness_id": "r1", "attempt": 2}),
            ),
            What::FellBack => line(
                2,
                "model_request.fell_back",
                "telemetry",
                of_session,
                json!({"harness_id": "r1", "from": "fake-model", "to": "fake-other"}),
            ),
            What::Reported => line(
                2,
                "model_request.reported",
                "telemetry",
                of_session,
                json!({"about": id::<hive_core::event::EventId>(0x9100), "on": {"kind": "completed", "asked": null, "effort": null, "first_token": null, "duration": null, "thinking": null, "harness_cost": null}}),
            ),
            What::Decided => line(
                2,
                "permission.decided",
                "telemetry",
                of_session,
                json!({"harness_id": "p1", "tool": "Bash", "verdict": "allow"}),
            ),
            What::Asked => line(
                2,
                "permission.requested",
                "hook",
                of_session,
                json!({"harness_id": "p1", "tool": "Bash", "class": null}),
            ),
            What::Task => line(
                2,
                "task.created",
                "hive",
                none,
                json!({"id": id::<hive_core::task::TaskId>(0x5000), "title": format!("sha256:{}", "a".repeat(64)), "description": null, "owner": null, "checklist": [], "ticket": null}),
            ),
            What::Compacted => line(
                2,
                "session.compacted",
                "hook",
                of_session,
                json!({"context_before": null, "context_after": null}),
            ),
            _ => {}
        }
        if *what == What::Resumed {
            line(
                3,
                "session.ended",
                "hook",
                of_session,
                json!({"cause": {"kind": "closed"}, "harness_id": null}),
            );
            line(
                4,
                "session.resumed",
                "hook",
                of_session,
                json!({"rotation": null, "placement": null}),
            );
        }
        if *what == What::Worker {
            let data = json!({"parent": agent, "step": null, "template": null, "name": "helper", "role": null, "hosting": "in_session", "brief": null, "worker": {"session": session, "harness_id": "helper"}});
            let mut worker = lines[lines.len() - 1].clone();
            let mut value: Value = serde_json::from_str(&worker).expect("a line");
            value["id"] = json!(id::<hive_core::event::EventId>(0x9000));
            value["agent"] = json!(id::<AgentId>(0x4000));
            value["session"] = Value::Null;
            value["kind"] = json!("agent.started");
            value["data"] = data;
            worker.clone_from(&value.to_string());
            lines.push(worker);
        }
        let mut last = |second: usize, kind: &str, cause: Value, source: &str, whole: bool| {
            let number = u32::try_from(0x20000 + lines.len()).expect("a small number");
            let actor = match whole {
                true => Value::Null,
                false => json!({"kind": "person", "person": id::<hive_core::id::PersonId>(2)}),
            };
            lines.push(json!({"id": id::<hive_core::event::EventId>(number), "at": format!("2030-01-07T08:{n:02}:{second:02}.000Z"), "node": id::<NodeId>(1), "source": source, "run": run, "agent": whole.then_some(agent), "session": whole.then_some(session), "turn": null, "actor": actor, "kind": kind, "version": 1, "data": cause}).to_string());
        };
        match what {
            What::Lives => {}
            What::Lost => last(
                30,
                "session.ended",
                json!({"cause": {"kind": "lost"}, "harness_id": null}),
                "hive",
                true,
            ),
            _ => last(
                30,
                "session.ended",
                json!({"cause": {"kind": "closed"}, "harness_id": null}),
                "hook",
                true,
            ),
        }
        if *what == What::Stopped {
            last(
                31,
                "run.ended",
                json!({"outcome": "stopped"}),
                "hive",
                false,
            );
        }
    }
    lines
}

/// The store of the log.
fn store() -> MemoryStore {
    store_of(lines())
}

/// The store of some lines.
fn store_of(lines: Vec<String>) -> MemoryStore {
    let mut store = MemoryStore::new(store_id());
    for line in lines {
        let read: ReadEvent = line.parse().expect("an event");
        assert!(
            matches!(read, ReadEvent::Read(_)),
            "a line that this build does not read says nothing: {line}"
        );
        let appended = store
            .append(vec![line.clone()])
            .expect("the store takes a line");
        assert!(
            !format!("{appended:?}").contains("Refused"),
            "{appended:?}: {line}"
        );
    }
    store
}

/// The projections of a store, each that folds added as parted.
fn followed(store: &MemoryStore) -> Followers {
    let of = Unfollowed::default();
    let mut followers = Followers::new();
    let added = (|| {
        followers.add_parted(Tree::default())?;
        followers.add_parted(Activity::default())?;
        followers.add_parted(Decisions::default())?;
        followers.add_parted(of.cost)?;
        followers.add_parted(Time::default())?;
        followers.add_parted(Limits::default())?;
        followers.add(Tasks::default())
    })();
    added.expect("each projection is added once");
    (followers.catch_up(&store.reader())).expect("the store in memory reads");
    followers
}

/// The views of the projections a day after the log, with `rows` beside them.
fn over<'a>(followers: &'a Followers, world: &'a World, rows: Option<Rows<'a>>) -> Projected<'a> {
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
        here: Some(id(1)),
        at: "2030-01-08T08:00:00.000Z".parse().expect("a time"),
        rows,
    }
}

/// The body of a route over `views`.
fn got(views: &dyn super::super::read::Views, route: &str, query: &str) -> Value {
    tried(views, route, query).unwrap_or_else(|why| panic!("{route} {query}: {why}"))
}

/// The body of a route over `views`, or why there is none.
fn tried(views: &dyn super::super::read::Views, route: &str, query: &str) -> Result<Value, String> {
    let installation = InstallationFacts {
        node: id(1),
        person: id(2),
        zone: "UTC".to_owned(),
    };
    let cursor = Cursor::of("test", "1").expect("a cursor");
    let store = MemoryStore::new(store_id());
    let reader = store.reader();
    let state = State {
        installation: &installation,
        views,
        reader: &reader,
        store: store_id(),
        cursor: &cursor,
        at: "2030-01-08T08:00:00.000Z".parse().expect("a time"),
    };
    let route = (ROUTES.iter())
        .find(|known| known.id == route)
        .expect("a route");
    let answer = served(route, &[], None, query, b"", &state).map_err(|why| format!("{why:?}"))?;
    Ok(serde_json::from_slice(&answer.body).expect("a page"))
}

/// The pages of a list, from its first to its last.
fn walked(views: &dyn super::super::read::Views, route: &str, query: &str) -> Vec<Value> {
    let mut pages = vec![got(views, route, query)];
    while let Some(next) = pages[pages.len() - 1]["next"].as_str() {
        let query = format!("{query}&next={next}");
        pages.push(got(views, route, &query));
    }
    pages
}

/// The run of each item of the pages, in their order.
fn runs_of(pages: &[Value]) -> Vec<String> {
    let items = pages.iter().flat_map(|page| page["items"].as_array());
    let run = |item: &Value| match item {
        item if item["session"].is_object() => item["run"].clone(),
        item if item["agent"].is_object() => item["agent"]["run"].clone(),
        item => item["run"]["id"].clone(),
    };
    (items.flatten())
        .map(|item| run(item).as_str().expect("the run of an item").to_owned())
        .collect()
}

/// The three lists that sift, each with whether its order is the newest first.
const LISTS: [(&str, bool); 3] = [
    ("runs.list", true),
    ("agents.list", false),
    ("sessions.list", true),
];

/// The runs of the log, whether each is empty, in the order of a list, a run once for each item
/// that it has in the list.
fn stated(route: &str, newest: bool) -> Vec<(String, bool)> {
    let mut stated: Vec<(String, bool)> = (RUNS_OF_LOG.iter().enumerate())
        .flat_map(|(n, what)| {
            let run = ids(n, *what).0.to_string();
            let times = match (route, what) {
                ("agents.list", What::Worker) => 2,
                _ => 1,
            };
            core::iter::repeat_n((run, is_empty(*what)), times)
        })
        .collect();
    if newest {
        stated.reverse();
    }
    stated
}

/// Holds the three lists over `views` to the log: without the parameter each list is whole and
/// says nothing left out, with `empty=true` it holds what belongs to the empty runs alone, and
/// with `empty=false` the rest, and each page says how many stand between the place where it starts
/// and the one where the next does.
fn hold(views: &dyn super::super::read::Views, note: &str) {
    for (route, newest) in LISTS {
        let all = stated(route, newest);
        let of = |empty: bool| -> Vec<String> {
            let kept = all.iter().filter(|(_, is)| *is == empty);
            kept.map(|(run, _)| run.clone()).collect()
        };
        for limit in [1, 2, 3, 1000] {
            let note = format!("{note}: {route} by {limit}");
            let whole = walked(views, route, &format!("limit={limit}"));
            let every: Vec<String> = all.iter().map(|(run, _)| run.clone()).collect();
            assert_eq!(runs_of(&whole), every, "{note}");
            let empties = walked(views, route, &format!("empty=true&limit={limit}"));
            assert_eq!(runs_of(&empties), of(true), "{note}: the empty ones");
            for page in whole.iter().chain(&empties) {
                assert!(page.get("left_out").is_none(), "{note}: {page}");
            }
            let pages = walked(views, route, &format!("empty=false&limit={limit}"));
            assert_eq!(runs_of(&pages), of(false), "{note}: the others");
            let mut rest = all.as_slice();
            for (at, page) in pages.iter().enumerate() {
                let kept = runs_of(core::slice::from_ref(page)).len();
                let end = match at + 1 == pages.len() {
                    true => rest.len(),
                    false => {
                        let mut others = (rest.iter().enumerate()).filter(|(_, (_, is))| !is);
                        others.nth(kept - 1).expect("the last item of a page").0 + 1
                    }
                };
                let (passed, after) = rest.split_at(end);
                let left = passed.iter().filter(|(_, is)| *is).count();
                assert_eq!(page["left_out"], json!(left), "{note}: page {at}");
                rest = after;
            }
        }
    }
}

/// The group of each run of the log that ended, `keep` of them by their number.
fn groups(tree: &Tree, keep: impl Fn(usize) -> bool) -> Vec<Group> {
    (RUNS_OF_LOG.iter().enumerate())
        .filter(|(n, what)| **what != What::Lives && keep(*n))
        .map(|(n, what)| {
            let mut group = Group::of(ids(n, *what).0);
            for node in tree.agents(group.run) {
                group.agents.insert(node.agent.id);
                let sessions = tree.sessions(node.agent.id);
                group
                    .sessions
                    .extend(sessions.iter().map(|session| session.id));
            }
            group
        })
        .collect()
}

/// A mark of the tests.
fn mark() -> Mark {
    Mark::of("build", "prices", "UTC", &[("tree", 1)], &[0; 32])
}

/// The rows of `groups` under [`mark`].
fn folded(
    state: &Projected<'_>,
    at: hive_store::contract::Position,
    groups: &[Group],
) -> Vec<Folded> {
    (groups.iter())
        .map(|group| Folded {
            group: group.clone(),
            mark: mark(),
            at,
            rows: of_group(state, group).expect("the rows of a group are made"),
        })
        .collect()
}

#[test]
fn a_list_leaves_out_the_empty_runs_and_counts_them_page_by_page() {
    let store = store();
    let followers = followed(&store);
    let world = World::default();
    let memory = over(&followers, &world, None);
    hold(&memory, "from memory");
    hold(&Every(memory), "from whole lists");
}

/// Hive goes on with each session of the log but the one that it launched, and again with one that it went on with. The
/// router said nothing of that launch, so its placement is observed as that of every other one, and the launch alone
/// tells it.
#[test]
fn a_session_says_whether_hive_goes_on_with_it() {
    let world = World::default();
    let followers = followed(&store_of(lines()));
    let page = got(
        &over(&followers, &world, None),
        "sessions.list",
        "limit=1000",
    );
    let items = page["items"].as_array().expect("the sessions");
    let launched = (RUNS_OF_LOG.iter()).position(|what| *what == What::Launched);
    let (_, _, session) = ids(launched.expect("one that Hive launched"), What::Launched);
    let (own, others): (Vec<&Value>, Vec<&Value>) =
        (items.iter()).partition(|item| item["session"]["id"] == json!(session));
    assert_eq!(own.len(), 1);
    assert!(own[0]["session"]["placement"]["reason"].is_null());
    assert!(own[0]["goes_on_in_hive"].is_null(), "{}", own[0]);
    assert!(!others.is_empty());
    for item in others {
        assert_eq!(item["goes_on_in_hive"], json!(true), "{item}");
    }
    // Hive went on with one of the person's. It did not launch it for that, so it goes on with it again.
    let turn = (RUNS_OF_LOG.iter()).position(|what| *what == What::Turn);
    let (_, _, session) = ids(turn.expect("one of the person"), What::Turn);
    let mut lines = lines();
    let ended = (lines.iter())
        .find(|line| line.contains("session.ended") && line.contains(&session.to_string()));
    let mut resumed: Value = serde_json::from_str(ended.expect("its end")).expect("a line");
    resumed["id"] = json!(id::<hive_core::event::EventId>(0x30001));
    resumed["at"] = json!("2030-01-07T09:00:01.000Z");
    resumed["source"] = json!("hive");
    resumed["actor"] = json!({"kind": "person", "person": id::<hive_core::id::PersonId>(2)});
    resumed["kind"] = json!("session.resumed");
    resumed["data"] = json!({"rotation": null, "placement": null});
    lines.push(resumed.to_string());
    let followers = followed(&store_of(lines));
    let page = got(
        &over(&followers, &world, None),
        "sessions.list",
        "limit=1000",
    );
    let item = (page["items"].as_array().expect("the sessions").iter())
        .find(|item| item["session"]["id"] == json!(session))
        .expect("the session of the person");
    assert_eq!(item["run_by_hive"], json!(true), "{item}");
    assert_eq!(item["goes_on_in_hive"], json!(true), "{item}");
}

/// A session that Hive launched is run by Hive, and no other one of the log is. Once the person takes it into a
/// terminal, it is theirs, and Hive's again once Hive goes on with it at their word. It says since when somebody else
/// is in it, and no more once an end follows.
#[test]
fn a_session_says_whether_the_last_process_on_it_is_one_of_hive() {
    let world = World::default();
    let whose = |lines: Vec<String>| -> Vec<Value> {
        let followers = followed(&store_of(lines));
        let page = got(
            &over(&followers, &world, None),
            "sessions.list",
            "limit=1000",
        );
        let items = page["items"].as_array().expect("the sessions").iter();
        let said = items.filter(|item| {
            let of_hive = [&item["run_by_hive"], &item["taken_since"]];
            of_hive.iter().any(|said| !said.is_null())
        });
        said.map(|item| {
            json!([
                item["session"]["id"],
                item["run_by_hive"],
                item["taken_since"]
            ])
        })
        .collect()
    };
    let launched = (RUNS_OF_LOG.iter()).position(|what| *what == What::Launched);
    let (_, _, session) = ids(launched.expect("one that Hive launched"), What::Launched);
    let hives = vec![json!([session, true, null])];
    let taken = |second: u32| json!(format!("2030-01-07T09:00:{second:02}.000Z"));
    let mut lines = lines();
    assert_eq!(whose(lines.clone()), hives, "Hive launched it");
    let ended = lines
        .iter()
        .find(|line| line.contains("session.ended") && line.contains(&session.to_string()));
    let ended: Value = serde_json::from_str(ended.expect("its end")).expect("a line");
    let mut then = |number: u32, kind: &str, source: &str, actor: Value| {
        let mut line = ended.clone();
        line["id"] = json!(id::<hive_core::event::EventId>(0x30000 + number));
        line["at"] = taken(number);
        (line["source"], line["actor"]) = (json!(source), actor);
        if kind == "session.resumed" {
            line["kind"] = json!(kind);
            line["data"] = json!({"rotation": null, "placement": null});
        }
        lines.push(line.to_string());
        whose(lines.clone())
    };
    let none = Vec::<Value>::new();
    let person = json!({"kind": "person", "person": id::<hive_core::id::PersonId>(2)});
    assert_eq!(
        then(1, "session.resumed", "hook", Value::Null),
        [json!([session, null, taken(1)])],
        "in a terminal"
    );
    assert_eq!(
        then(2, "session.ended", "hook", Value::Null),
        none,
        "closed there"
    );
    assert_eq!(
        then(3, "session.resumed", "hive", person),
        hives,
        "Hive goes on with it"
    );
    assert_eq!(
        then(4, "session.resumed", "hook", Value::Null),
        hives,
        "the hook of Hive's own process"
    );
    assert_eq!(
        then(5, "session.ended", "hook", Value::Null),
        hives,
        "it ended as one of Hive"
    );
    let person = json!({"kind": "person", "person": id::<hive_core::id::PersonId>(2)});
    assert_eq!(then(6, "session.resumed", "hive", person), hives, "anew");
    assert_eq!(
        then(7, "session.resumed", "hook", Value::Null),
        hives,
        "the hook of that process"
    );
    for (second, what) in [(8, "a terminal beside it"), (9, "a second one")] {
        assert_eq!(
            then(second, "session.resumed", "hook", Value::Null),
            [json!([session, true, taken(8)])],
            "{what}"
        );
    }
    assert_eq!(
        then(10, "session.resumed", "hive", Value::Null),
        hives,
        "Hive's process is alone in it"
    );
}

/// With every run that ended folded, or every second or third of them, each list and each item
/// says what it says from memory.
#[test]
fn a_list_leaves_out_the_empty_runs_that_folded_and_counts_them() {
    let store = store();
    let reader = store.reader();
    let world = World::default();
    let unfolded = followed(&store);
    let memory = over(&unfolded, &world, None);
    for step in [1, 2, 3] {
        let mut followers = followed(&store);
        let at = *followers.at().expect("the projections took the log");
        let groups = groups(followers.get().expect("the tree"), |n| n % step == 0);
        let written = folded(&over(&followers, &world, None), at, &groups);
        let mut folds = MemoryFolds::default();
        folds.fold(&written).expect("the rows are written");
        let named = Named::seed(&folds, &mark()).expect("the rows read");
        let mut added = Named::default();
        for one in &written {
            added.add(&one.rows).expect("the rows name what they hold");
        }
        assert_eq!(added, named, "the named of the fold");
        let rows = Rows {
            folds: &folds,
            mark: mark(),
            log: &reader,
            named: &named,
        };
        // While memory holds the groups too, as after they came back, each is counted once.
        hold(&over(&followers, &world, Some(rows)), "memory and its rows");
        for group in &groups {
            followers.forget_group(group);
        }
        let joined = over(&followers, &world, Some(rows));
        hold(&joined, &format!("one of {step} from the rows"));
        for (route, _) in LISTS {
            for query in ["limit=1000", "empty=true", "empty=false"] {
                let (one, other) = (got(&joined, route, query), got(&memory, route, query));
                assert_eq!(one, other, "{route} {query}");
            }
        }
        for view in Every(memory).sessions() {
            let one = session(&joined, view.session.id).expect("the rows read");
            assert_eq!(one.as_ref(), Some(&view), "one session");
            let one = agent(&joined, view.session.agent).expect("the rows read");
            assert_eq!(
                one,
                agent(&memory, view.session.agent).expect("memory reads")
            );
            let one = uses(&joined, view.session.agent).expect("the rows read");
            assert_eq!(
                one,
                uses(&memory, view.session.agent).expect("memory reads")
            );
            let one = run(&joined, view.run).expect("the rows read");
            assert_eq!(one, run(&memory, view.run).expect("memory reads"));
        }
        assert_eq!(nodes(&joined, None), nodes(&memory, None), "the nodes");
    }
}

/// The filters of a list hold of the count too: what another filter leaves out is not said to be
/// left out as empty.
#[test]
fn the_count_holds_the_other_filters_of_the_list() {
    let store = store();
    let reader = store.reader();
    let world = World::default();
    let mut followers = followed(&store);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(followers.get().expect("the tree"), |n| n > 4);
    let written = folded(&over(&followers, &world, None), at, &groups);
    let mut folds = MemoryFolds::default();
    folds.fold(&written).expect("the rows are written");
    let named = Named::seed(&folds, &mark()).expect("the rows read");
    for group in &groups {
        followers.forget_group(group);
    }
    let rows = Rows {
        folds: &folds,
        mark: mark(),
        log: &reader,
        named: &named,
    };
    let joined = over(&followers, &world, Some(rows));
    let left = |list: Sifted, keep: Keep| {
        let keep = Keep {
            empty: Some(false),
            ..keep
        };
        left_out(&joined, list, &keep, None, None).expect("a count")
    };
    let odd = |n: &usize| n % 2 == 1;
    let of_odd: BTreeSet<usize> = (RUNS_OF_LOG.iter().enumerate())
        .filter(|(n, what)| odd(n) && is_empty(**what))
        .map(|(n, _)| n)
        .collect();
    let projects = Some(BTreeSet::from([id::<ProjectId>(4)]));
    for list in [Sifted::Runs, Sifted::Agents, Sifted::Sessions] {
        let keep = Keep {
            projects: projects.clone(),
            ..Keep::default()
        };
        assert_eq!(
            left(list, keep),
            of_odd.len() as u64,
            "{list:?} of a project"
        );
    }
    let states = |state| Keep {
        states: Some(BTreeSet::from([state])),
        ..Keep::default()
    };
    let all = RUNS_OF_LOG.iter().filter(|what| is_empty(**what)).count() as u64;
    assert_eq!(left(Sifted::Sessions, states(SessionState::Ended)), all);
    assert_eq!(left(Sifted::Sessions, states(SessionState::Running)), 0);
    for (n, empty) in [(2, 1), (6, 1), (7, 0)] {
        let (run, agent, _) = ids(n, RUNS_OF_LOG[n]);
        let of_run = Keep {
            run: Some(run),
            ..Keep::default()
        };
        assert_eq!(left(Sifted::Sessions, of_run.clone()), empty, "run {n}");
        assert_eq!(left(Sifted::Agents, of_run), empty, "run {n}");
        let of_agent = Keep {
            agent: Some(agent),
            ..Keep::default()
        };
        assert_eq!(left(Sifted::Sessions, of_agent), empty, "agent {n}");
        let named = Keep {
            name: Some(format!("session-{n}")),
            ..Keep::default()
        };
        assert_eq!(left(Sifted::Runs, named), empty, "the name of run {n}");
    }
}

/// The rows of an empty run stand in families of their own and hold no data: a list that leaves
/// them out, or counts them, loads none of their answers, whose one copy is the tree of the run.
#[test]
fn the_rows_of_an_empty_run_stand_apart_without_data() {
    let store = store();
    let followers = followed(&store);
    let world = World::default();
    let memory = over(&followers, &world, None);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(memory.tree, |_| true);
    let empty: BTreeSet<RunId> = (RUNS_OF_LOG.iter().enumerate())
        .filter(|(_, what)| is_empty(**what))
        .map(|(n, what)| ids(n, *what).0)
        .collect();
    for one in folded(&memory, at, &groups) {
        let is = empty.contains(&one.group.run);
        for row in &one.rows {
            let apart = [EMPTY_RUNS, EMPTY_AGENTS, EMPTY_SESSIONS].contains(&row.family.as_str());
            let plain = [RUNS, AGENTS, SESSIONS].contains(&row.family.as_str());
            assert!(!(apart && !is) && !(plain && is), "{row:?}");
            assert_eq!(row.data.is_none(), apart, "{row:?}");
        }
    }
}

/// Where every run that folded is empty, the lists of the nodes and of the accounts still read what
/// their sessions name, as the fold writes the rows and as a start of the daemon reads them.
#[test]
fn what_an_empty_run_names_of_the_world_is_kept() {
    let store = store();
    let followers = followed(&store);
    let world = World::default();
    let memory = over(&followers, &world, None);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(memory.tree, |n| is_empty(RUNS_OF_LOG[n]));
    let written = folded(&memory, at, &groups);
    let mut added = Named::default();
    for one in &written {
        added.add(&one.rows).expect("the rows name what they hold");
    }
    assert!(
        !added.seen.is_empty(),
        "the node and the harness of a session"
    );
    assert!(!added.accounts.is_empty(), "the account of a session");
    let mut folds = MemoryFolds::default();
    folds.fold(&written).expect("the rows are written");
    let seeded = Named::seed(&folds, &mark()).expect("the rows read");
    assert_eq!(added, seeded);
}

/// The rows as the daemon lends them to an answer: an ask that was not read before the answer is
/// noted and fails, and what was noted is read before the next try.
struct Ahead<'a> {
    folds: &'a MemoryFolds,
    read: BTreeSet<String>,
    asked: RefCell<BTreeSet<String>>,
}

impl Ahead<'_> {
    /// What `read` gives, where `ask` was read before.
    fn given<T>(
        &self,
        ask: String,
        read: impl FnOnce(&MemoryFolds) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        if self.read.contains(&ask) {
            return read(self.folds);
        }
        self.asked.borrow_mut().insert(ask);
        Err(StoreError::new("not read yet"))
    }
}

impl FoldedRead for Ahead<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: fold::Order,
        after: Option<fold::Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let ask = format!("page {family} {order:?} {after:?} {narrow:?} {limit}");
        self.given(ask, |folds| {
            folds.page(mark, family, order, after, narrow, limit)
        })
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.given(format!("row {family} {key}"), |folds| {
            folds.row(mark, family, key)
        })
    }

    fn found(&self, key: &Key) -> Result<Vec<fold::FoldedAt>, StoreError> {
        self.given(format!("found {}", key.text()), |folds| folds.found(key))
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.given(format!("group {run}"), |folds| folds.group(run))
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.given(format!("group {run} under"), |folds| {
            folds.group_under(mark, run)
        })
    }

    fn folded(&self) -> Result<Vec<fold::FoldedAt>, StoreError> {
        self.given("folded".to_owned(), FoldedRead::folded)
    }
}

/// The answer of a list whose rows are read before it, in how many rounds they were read, and what was
/// asked for.
fn read_ahead(
    followers: &Followers,
    world: &World,
    folds: &MemoryFolds,
    (route, query): (&str, &str),
) -> (Value, usize, BTreeSet<String>) {
    let store = store();
    let reader = store.reader();
    let named = Named::default();
    let mut ahead = Ahead {
        folds,
        read: BTreeSet::new(),
        asked: RefCell::default(),
    };
    for rounds in 0..100 {
        let rows = Rows {
            folds: &ahead,
            mark: mark(),
            log: &reader,
            named: &named,
        };
        let said = tried(&over(followers, world, Some(rows)), route, query);
        let asked = ahead.asked.take();
        if asked.is_empty() {
            return (said.expect("the list answers"), rounds, ahead.read);
        }
        ahead.read.extend(asked);
    }
    panic!("{route} {query} asks for more rows on and on");
}

/// A list asks for the rows of both families at once, and then for the trees of all its empty
/// runs, so that the rounds in which the daemon reads its rows before the answer do not grow with
/// the runs, and says what memory says.
#[test]
fn the_rows_of_a_list_with_empty_runs_are_read_in_few_rounds() {
    let store = store();
    let world = World::default();
    let unfolded = followed(&store);
    let memory = over(&unfolded, &world, None);
    let mut followers = followed(&store);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(memory.tree, |_| true);
    let mut folds = MemoryFolds::default();
    (folds.fold(&folded(&memory, at, &groups))).expect("the rows are written");
    for group in &groups {
        followers.forget_group(group);
    }
    for (route, _) in LISTS {
        for (query, most) in [("limit=1000", 2), ("empty=true", 2), ("empty=false", 2)] {
            let (said, rounds, _) = read_ahead(&followers, &world, &folds, (route, query));
            assert_eq!(said, got(&memory, route, query), "{route} {query}");
            assert!(rounds <= most, "{route} {query}: {rounds} rounds");
        }
    }
}

/// A page of a list with the empty runs asks for the trees of the empty runs that are on it, and of
/// no other: the answer of each is read out of the whole tree of its run, so a tree of an empty run
/// behind the page is read and parsed for an answer that the page does not give.
#[test]
fn a_page_reads_the_trees_of_its_own_empty_runs_alone() {
    let store = store();
    let world = World::default();
    let unfolded = followed(&store);
    let memory = over(&unfolded, &world, None);
    let mut followers = followed(&store);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(memory.tree, |_| true);
    let mut folds = MemoryFolds::default();
    (folds.fold(&folded(&memory, at, &groups))).expect("the rows are written");
    for group in &groups {
        followers.forget_group(group);
    }
    let folded: BTreeSet<String> = (groups.iter())
        .flat_map(|group| group.runs.iter().map(RunId::to_string))
        .collect();
    let (mut without, mut with) = (0, 0);
    for (route, newest) in LISTS {
        let empty: BTreeSet<String> = (stated(route, newest).into_iter())
            .filter_map(|(id, empty)| empty.then_some(id))
            .collect();
        for limit in 1..RUNS_OF_LOG.len() {
            let query = format!("limit={limit}");
            let (said, _, asked) = read_ahead(&followers, &world, &folds, (route, &query));
            let runs = runs_of(&[said]);
            let on_it = runs.iter().filter(|id| empty.contains(*id)).count();
            let stood = runs.iter().filter(|id| !folded.contains(*id)).count();
            let trees = (asked.iter())
                .filter(|ask| ask.starts_with(&format!("row {TREES} ")))
                .count();
            // The rows are read for a page that memory has no part in, and one more, by which the page
            // knows whether more follow.
            assert!(
                (on_it..=on_it + stood + 1).contains(&trees),
                "{route} {query}: {trees} trees for {on_it} empty runs"
            );
            *(if trees == 0 { &mut without } else { &mut with }) += 1;
        }
    }
    assert!(without > 0 && with > 0, "pages with empty runs and without");
}

/// A page that leaves out a few empty runs reads a few rows to count them, and not a whole scan: each
/// row that lies behind the page is read for nothing.
#[test]
fn a_count_of_few_reads_few_rows() {
    let store = store();
    let world = World::default();
    let unfolded = followed(&store);
    let memory = over(&unfolded, &world, None);
    let mut followers = followed(&store);
    let at = *followers.at().expect("the projections took the log");
    let groups = groups(memory.tree, |_| true);
    let mut folds = MemoryFolds::default();
    (folds.fold(&folded(&memory, at, &groups))).expect("the rows are written");
    for group in &groups {
        followers.forget_group(group);
    }
    for ((route, _), family) in LISTS.iter().zip([EMPTY_RUNS, EMPTY_AGENTS, EMPTY_SESSIONS]) {
        let list = (*route, "limit=2&empty=false");
        let (said, _, asked) = read_ahead(&followers, &world, &folds, list);
        assert_eq!(said, got(&memory, list.0, list.1), "{route}");
        let of_the_count: Vec<usize> = (asked.iter())
            .filter(|ask| ask.starts_with(&format!("page {family} ")))
            .filter_map(|ask| ask.rsplit(' ').next()?.parse().ok())
            .collect();
        assert_eq!(of_the_count, [128], "{route}: {asked:?}");
    }
}

/// The reads of a count grow, so that a list which leaves out thousands of empty runs reads its
/// rows in few rounds too, and counts each of them.
#[test]
fn a_count_of_thousands_takes_few_reads() {
    const MANY: u64 = 6_000;
    let store = store();
    let world = World::default();
    let followers = followed(&store);
    let at = *followers.at().expect("the projections took the log");
    let run = ids(0, What::Nothing).0;
    let rows = (0..MANY).map(|n| {
        let uuid = uuid::Uuid::from_u128(0x019a_f463_8f9b_7001_8203_0000_0000_0000 + u128::from(n));
        let place = fold::Place { at: None, id: uuid };
        Row::new(EMPTY_RUNS, uuid.to_string(), place)
    });
    let written = Folded {
        group: Group::of(run),
        mark: mark(),
        at,
        rows: rows.collect(),
    };
    let mut folds = MemoryFolds::default();
    folds.fold(&[written]).expect("the rows are written");
    let list = ("runs.list", "empty=false");
    let (said, rounds, _) = read_ahead(&followers, &world, &folds, list);
    let memory = got(&over(&followers, &world, None), list.0, list.1);
    let left_out = memory["left_out"].as_u64().expect("a count");
    assert_eq!(said["left_out"], json!(left_out + MANY));
    assert!(rounds <= 4, "{rounds} rounds");
}

/// A run of which a session folded apart from its agent is not taken as empty, though nothing was
/// asked in those that stand: what the one that folded held is not read here.
#[test]
fn a_run_of_which_a_session_folded_apart_is_not_empty() {
    let (run, agent, first) = ids(0, What::Nothing);
    let mut lines = lines();
    let (middle, last): (SessionId, SessionId) = (id(0x6001), id(0x6002));
    let of_first: Vec<Value> = (lines.iter())
        .map(|line| serde_json::from_str::<Value>(line).expect("a line"))
        .filter(|line| line["session"] == json!(first))
        .collect();
    let [start, end] = of_first.as_slice() else {
        panic!("a session that starts and ends: {of_first:?}");
    };
    let mut turn = start.clone();
    turn["kind"] = json!("turn.started");
    turn["turn"] = json!(id::<hive_core::id::TurnId>(0x3000));
    turn["data"] = json!({"harness_id": "t1"});
    for (line, session, second) in [
        (start, middle, 35),
        (&turn, middle, 36),
        (end, middle, 40),
        (start, last, 45),
        (end, last, 50),
    ] {
        let mut line = line.clone();
        let number = u32::try_from(0x30000 + lines.len()).expect("a small number");
        line["id"] = json!(id::<hive_core::event::EventId>(number));
        line["session"] = json!(session);
        line["at"] = json!(format!("2030-01-07T08:00:{second:02}.000Z"));
        if line["kind"] == "session.started" {
            line["data"]["harness_id"] = json!(format!("s-{session}"));
        }
        lines.push(line.to_string());
    }
    let mut followers = followed(&store_of(lines));
    let world = World::default();
    let mut part = Group::of(RunId::derived(middle));
    part.sessions.insert(middle);
    followers.forget_group(&part);
    let state = over(&followers, &world, None);
    let stand: Vec<SessionId> = (state.tree.sessions(agent).iter())
        .map(|session| session.id)
        .collect();
    assert_eq!(stand, [first, last], "the session in the middle folded");
    let record = state.tree.run(run).expect("the run stands");
    assert!(state.tree.quiet(run).is_some(), "every session of it ended");
    assert!(!views::empty_run(&state, record));
}
