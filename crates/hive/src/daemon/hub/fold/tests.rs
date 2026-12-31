//! The fold in the hub (`hub/fold.rs`), over a store on SQLite: every answer of the server is the
//! same from a hub that folds, after a fold on the tick, after a restart, and at several points of
//! a week played through its hooks, as from a hub that holds the whole log; the start folds as it
//! goes; a late hook of a folded session is taken as though nothing folded; the jobs of the
//! scheduler say each line of a fold once; and what memory holds stays level over the folds of
//! the week.

use core::num::{NonZeroU64, NonZeroUsize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use hive_api::contract::door::{Door, Token};
use hive_api::server::InstallationFacts;
use hive_api::server::read::World;
use hive_api::server::rows::{
    AGENTS, COSTS, EMPTY_SESSIONS, Named, PLACEMENTS, RUNS, SESSIONS, TREES, USES,
};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{Clock as _, SeededEntropy, SimulatedClock, draw};
use hive_core::cost::Count;
use hive_core::event::Event;
use hive_core::event::{ReadEvent, Source};
use hive_core::id::{NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::record::Inbox;
use hive_orch::jobs::settings::FILE;
use hive_router::shadow::ledger::Ledger as ShadowLedger;
use hive_store::contract::position::{Position, StoreId};
use hive_store::contract::{
    MemoryStore, Projection, Reader as _, Reads, Scope, Store as _, StoreError, Stored, Writer as _,
};
use hive_store::ingest::{Home, Ingest};
use hive_store::log::fold::{
    Folded, FoldedAt, FoldedRead, FoldedWrite, Folding, Group, Key, Mark, MemoryFolds, Narrow,
    Order, Parted, Place, Row,
};
use hive_store::log::follow::Followers;
use hive_store::log::writer::Log;
use hive_store::projections::cost::Cost;
use hive_store::projections::limits::Limits;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_store::projections::tree::decisions::Decisions;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::{Durability, SqliteStore};
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::nightly::week::{DAY, Week};
use hive_testkit::runner::home::Home as TestHome;
use hive_testkit::runner::process::Deadline;
use serde_json::Value;

use super::super::{Given, Hub, Kept, Outstanding, Parts, Request, Waiting, Writes, tree_of};
use super::{
    ADDED_AT_MOST, AGAIN_MS, ANSWERS_FAIL, Hashes, Held, Joined, STEP, STEP_MS, WRITE_MS, rows_of,
};
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::harness::Role;
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::keep::testing::Holding;
use crate::daemon::listen::{CLOSE_EVERY, tick_of_the_ends};
use crate::daemon::placing::accepted::AcceptedLosses;
use crate::daemon::served::Handing;
use crate::daemon::sources::{Process, Seen, Shown};
use crate::daemon::stamp::{STAMP, Stamp};
use crate::daemon::telemetry::{NotReceived, Received, Receiver, Signal};
use crate::daemon::unseen::Unended;
use crate::daemon::watch::{HARNESS_PROCESS, Processes};
use crate::scheduler::NotJoined;
use hive_adapter::{Cx, Observed};

/// The port of the daemon of a test.
const PORT: u16 = 4317;

/// A day, in milliseconds.
const DAY_MS: i64 = 24 * 3_600_000;

/// A time `millis` after `at`.
fn after(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(at.unix_millis() + millis).expect("a time")
}

/// A home of a test with its store on SQLite, the clock of its hubs and their ids, all drawn from
/// one seed, so that two benches hold stores of one id.
struct Bench {
    home: TestHome,
    clock: Arc<SimulatedClock>,
    ids: (NodeId, PersonId, ProjectId),
    store: Option<SqliteStore>,
    said: Option<Queue>,
    /// The keeper of a hub that handed its store to the writer, which notes what each job asked.
    asked: Option<Holding<Log>>,
}

impl Bench {
    fn new(word: &str, at: Timestamp) -> Self {
        let home = TestHome::new(word).expect("a home of the test");
        let clock = Arc::new(SimulatedClock::new(at));
        let entropy = SeededEntropy::new(11);
        let made = || draw(clock.as_ref(), &entropy).expect("seeded entropy draws");
        let ids = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let store = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the test opens")
        .store;
        Self {
            home,
            clock,
            ids,
            store: Some(store),
            said: None,
            asked: None,
        }
    }

    /// Appends the texts, those the store refuses among them, as one batch: each is a change at a
    /// position of its own, as one at a time would be, and the batch is one commit, so that a
    /// large log costs one sync of the disk and not one a line.
    fn append(&mut self, texts: &[String]) {
        let store = self.store.as_mut().expect("the bench holds its store");
        store
            .append(texts.to_vec())
            .expect("the store takes the lines");
    }

    /// A hub over the store of the bench, that folds or that holds the whole log.
    fn hub(&mut self, folds: bool) -> Hub<SqliteStore> {
        let given = Given {
            token: Some(Token::from_bytes([7; 32])),
            ..Given::default()
        };
        let parts = self.parts();
        if folds {
            Hub::folding(parts, given)
        } else {
            Hub::with(parts, given)
        }
    }

    /// A hub over the store of the bench that folds, and reads the rows of the store through
    /// `read`.
    fn hub_reading(&mut self, read: Box<dyn FoldedRead + Send + Sync>) -> Hub<SqliteStore> {
        self.hub_by(super::rows_of::<SqliteStore>, read)
    }

    /// A hub over the store of the bench that folds, writes the rows of the store through `rows`
    /// and reads them through `read`.
    fn hub_by(
        &mut self,
        rows: super::RowsOf<SqliteStore>,
        read: Box<dyn FoldedRead + Send + Sync>,
    ) -> Hub<SqliteStore> {
        let given = Given {
            token: Some(Token::from_bytes([7; 32])),
            ..Given::default()
        };
        Hub::folding_by(self.parts(), given, rows, read)
    }

    /// A reader of the rows of the store of the bench, that notes what it is asked.
    fn counting(&self, asked: &Asked) -> Box<dyn FoldedRead + Send + Sync> {
        let store = self.store.as_ref().expect("the bench holds its store");
        Box::new(Counting {
            rows: Box::new(store.reader()),
            asked: Arc::clone(&asked.0),
            marks: Arc::clone(&asked.1),
        })
    }

    /// The parts of a hub over the store of the bench.
    fn parts(&mut self) -> Parts<SqliteStore> {
        let (node, person, unfiled) = self.ids;
        let (diagnostics, said) = Diagnostics::new();
        self.said = Some(said);
        Parts {
            store: self.store.take().expect("the bench holds its store"),
            ingest: Ingest::new(Home {
                node,
                person,
                unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(
                PORT,
                Token::from_bytes([7; 32]),
                Actor::Person { person },
                Vec::new(),
            ),
            installation: InstallationFacts {
                node,
                person,
                zone: "UTC".to_owned(),
            },
            clock: Arc::clone(&self.clock) as _,
            entropy: Arc::new(SeededEntropy::new(12)),
            diagnostics,
        }
    }

    /// Takes the store back from a hub that writes it itself.
    fn back(&mut self, hub: Hub<SqliteStore>) {
        self.store = Some(hub.into_store().expect("the hub writes its store itself"));
    }

    /// A reader of the rows of the store of the bench, for a test to read what it holds.
    fn store_reader(&self) -> Box<dyn FoldedRead + Send + Sync> {
        let store = self.store.as_ref().expect("the bench holds its store");
        Box::new(store.reader())
    }

    /// What the hubs of the bench said since the last call.
    fn said(&self) -> String {
        self.said.as_ref().map(Queue::taken).unwrap_or_default()
    }
}

/// The answer to `method target` with the token of `api.json`.
fn asked(
    hub: &mut Hub<SqliteStore>,
    method: &str,
    target: &str,
    more: &[(&str, &str)],
    body: &[u8],
) -> (u16, Value) {
    let host = format!("127.0.0.1:{PORT}");
    let bearer = format!("Bearer {}", Token::from_bytes([7; 32]).as_str());
    let mut headers = vec![("Host", host.as_str()), ("Authorization", bearer.as_str())];
    headers.extend_from_slice(more);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let answer = hub.handle(&Request {
        method,
        path,
        query,
        headers: &headers,
        body,
    });
    let body = serde_json::from_slice(&answer.body)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&answer.body).into_owned()));
    (answer.status, body)
}

/// The routes of the API document that the answers tests do not ask, each by its method, with why.
const LEFT_OUT: &[(&str, &str, &str)] = &[
    (
        "get",
        "/v1/events/live",
        "a stream of the log from a cursor, which reads the store and no projection: `/v1/events` reads the same events",
    ),
    (
        "get",
        "/v1/transcripts/{session}",
        "the conversation of a session, which is read from the transcript of the harness and never from the store: a fold changes nothing of it",
    ),
    (
        "get",
        "/v1/transcripts/{session}/live",
        "a stream of the same conversation, which is read from the transcript of the harness as well",
    ),
];

/// The most ids of one kind that the targets name in the path of a route, evenly spread, so that a
/// large log asks no more than a small.
const IN_PATHS: usize = 20;

/// The most values of one kind that the targets give a parameter of a query.
const IN_QUERIES: usize = 8;

/// An id that names nothing a log holds, for a route whose ids the log holds none of.
const NOTHING: &str = "01900000-0000-7000-8000-000000000001";

/// At most `most` of `all`, evenly spread.
fn spread(all: &[String], most: usize) -> Vec<String> {
    let every = all.len().div_ceil(most).max(1);
    all.iter().step_by(every).cloned().collect()
}

/// The text of a value, or of its `id` where it is an object.
fn text_of(value: &Value) -> Option<String> {
    value
        .as_str()
        .or_else(|| value["id"].as_str())
        .map(str::to_owned)
}

/// The values under `field` of the items of the answer to `target`, each once, in their order.
fn items_of(hub: &mut Hub<SqliteStore>, target: &str, field: &[&str]) -> Vec<String> {
    let (_, page) = asked(hub, "GET", target, &[], b"");
    let mut seen = BTreeSet::new();
    (page["items"].as_array().into_iter().flatten())
        .filter_map(|item| text_of(field.iter().fold(item, |value, key| &value[*key])))
        .filter(|value| seen.insert(value.clone()))
        .collect()
}

/// What the targets fill the parameters of the routes with, read from a hub: by the name of a
/// parameter, the values that it takes.
fn values_of(hub: &mut Hub<SqliteStore>) -> BTreeMap<&'static str, Vec<String>> {
    let runs = items_of(hub, "/v1/runs?limit=1000", &["run"]);
    let agents = items_of(hub, "/v1/agents?limit=1000", &["agent"]);
    let sessions = items_of(hub, "/v1/sessions?limit=1000", &["session"]);
    let events = items_of(hub, "/v1/events?limit=1000", &["id"]);
    let times = items_of(hub, "/v1/events?limit=1000", &["at"]);
    let mut names = spread(&items_of(hub, "/v1/runs?limit=1000", &["run", "name"]), 4);
    names.extend(spread(
        &items_of(hub, "/v1/agents?limit=1000", &["agent", "name"]),
        4,
    ));
    let mut kinds = spread(&items_of(hub, "/v1/events?limit=1000", &["kind"]), 6);
    kinds.extend(
        kinds
            .first()
            .and_then(|kind| kind.split('.').next().map(str::to_owned)),
    );
    let ends: Vec<String> = [times.first(), times.get(times.len() / 2), times.last()]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let days: Vec<String> = (ends.iter())
        .filter_map(|time| time.get(..10).map(str::to_owned))
        .collect();
    let cursors: Vec<String> = [10, 100]
        .into_iter()
        .filter_map(|limit| {
            let (_, page) = asked(hub, "GET", &format!("/v1/events?limit={limit}"), &[], b"");
            page["next"].as_str().map(str::to_owned)
        })
        .collect();
    let yes_no = vec!["true".to_owned(), "false".to_owned()];
    BTreeMap::from([
        ("run", runs),
        ("agent", agents),
        ("session", sessions),
        ("event", events),
        ("item", items_of(hub, "/v1/inbox?limit=1000", &["item"])),
        ("handle", items_of(hub, "/v1/secrets", &["handle"])),
        ("project", items_of(hub, "/v1/projects", &["project"])),
        ("node", items_of(hub, "/v1/nodes", &["node"])),
        ("task", items_of(hub, "/v1/tasks?limit=1000", &["task"])),
        // Only commands name one, and their empty body is refused before the line is looked for.
        ("line", Vec::new()),
        // No log of these tests holds one.
        ("proposal", Vec::new()),
        ("name", names),
        ("kind", kinds),
        ("ended_since", ends),
        ("from", days.clone()),
        ("to", days),
        ("after", cursors),
        ("ended", yes_no.clone()),
        ("decided", yes_no.clone()),
        ("needs_you", yes_no.clone()),
        ("empty", yes_no.clone()),
        ("installation", yes_no),
        ("limit", vec!["1".to_owned(), "1000".to_owned()]),
    ])
}

/// The parameters of an operation of the API document with those of its path, each with its
/// place and its schema, references read.
fn parameters_of(document: &Value, path: &Value, operation: &Value) -> Vec<Value> {
    let resolved = |value: &Value| -> Value {
        let mut value = value.clone();
        while let Some(reference) = value["$ref"].as_str() {
            let pointer = reference.trim_start_matches('#');
            value = document
                .pointer(pointer)
                .unwrap_or_else(|| panic!("the API document holds {reference}"))
                .clone();
        }
        value
    };
    (path["parameters"].as_array().into_iter().flatten())
        .chain(operation["parameters"].as_array().into_iter().flatten())
        .map(|parameter| {
            let mut parameter = resolved(parameter);
            parameter["schema"] = resolved(&parameter["schema"]);
            parameter
        })
        .collect()
}

/// The queries that the targets give a route of the list `parameters`: none, each value of each
/// parameter alone with the largest limit where the route takes one, and the second page of the
/// first page of one item where the route takes `next`, read from `hub`. A parameter of the
/// query that the test gives no value fails it, so that a parameter that the document gains is
/// asked.
fn queries_of(
    hub: &mut Hub<SqliteStore>,
    path: &str,
    parameters: &[Value],
    values: &BTreeMap<&'static str, Vec<String>>,
) -> Vec<String> {
    let names: Vec<&str> = (parameters.iter())
        .filter(|parameter| parameter["in"] == "query")
        .filter_map(|parameter| parameter["name"].as_str())
        .collect();
    let limited = names.contains(&"limit");
    let tail = if limited { "&limit=1000" } else { "" };
    let mut queries = vec![tail.trim_start_matches('&').to_owned()];
    for parameter in parameters
        .iter()
        .filter(|parameter| parameter["in"] == "query")
    {
        let name = parameter["name"].as_str().unwrap_or_default();
        let listed = |schema: &Value| -> Vec<String> {
            (schema["enum"].as_array().into_iter().flatten())
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        };
        let given = match name {
            "next" => continue,
            "limit" => {
                queries.extend(values["limit"].iter().map(|limit| format!("limit={limit}")));
                continue;
            }
            "by" => {
                let mut by = listed(&parameter["schema"]["items"]);
                by.extend(
                    [
                        "project",
                        "run,agent",
                        "account,day,model",
                        "node,harness,session",
                    ]
                    .map(str::to_owned),
                );
                by
            }
            _ => match (listed(&parameter["schema"]["items"]), values.get(name)) {
                (enumed, _) if !enumed.is_empty() => enumed,
                (_, Some(given)) => spread(given, IN_QUERIES),
                (_, None) => panic!(
                    "the answers tests give the parameter {name} of {path} no value: give it values in values_of"
                ),
            },
        };
        queries.extend(given.iter().map(|value| format!("{name}={value}{tail}")));
    }
    if names.contains(&"next") {
        let (_, page) = asked(hub, "GET", &format!("{path}?limit=1"), &[], b"");
        if let Some(next) = page["next"].as_str() {
            queries.push(format!("limit=1&next={next}"));
        }
    }
    queries
}

/// Every route of the API document, by each of its methods, as the answers tests ask a hub, each
/// target its method and its path with its query: derived from the document, so that a route that
/// the document gains is asked, and the test fails where it cannot fill one of its parameters.
/// The parameters of a path take the ids of their kind that `hub` holds, at most [`IN_PATHS`]
/// evenly spread for a read and three for a command, and one id that names nothing where it holds
/// none; those of a query take the values of [`queries_of`]. A command, a method other than
/// `GET`, is asked with an empty object as its body: in this build the server serves no command
/// that reads the projections. The routes of [`LEFT_OUT`] alone are not asked.
fn targets(hub: &mut Hub<SqliteStore>) -> Vec<String> {
    let document = hive_api::contract::document::document();
    let values = values_of(hub);
    let mut targets = Vec::new();
    let paths = document["paths"]
        .as_object()
        .expect("the document names its paths");
    for (path, item) in paths {
        let operations = item
            .as_object()
            .expect("a path of the document is an object");
        for (method, operation) in operations {
            if !["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                continue;
            }
            if LEFT_OUT
                .iter()
                .any(|(out, at, _)| out == method && at == path)
            {
                continue;
            }
            let parameters = parameters_of(&document, item, operation);
            let most = if method == "get" { IN_PATHS } else { 3 };
            let mut filled = vec![path.clone()];
            for parameter in parameters
                .iter()
                .filter(|parameter| parameter["in"] == "path")
            {
                let name = parameter["name"].as_str().unwrap_or_default();
                let ids = values.get(name).unwrap_or_else(|| {
                    panic!("the answers tests fill no path parameter {name} of {path}: give it ids in values_of")
                });
                let ids = if ids.is_empty() {
                    vec![NOTHING.to_owned()]
                } else {
                    spread(ids, most)
                };
                filled = (filled.iter())
                    .flat_map(|at| {
                        ids.iter()
                            .map(move |id| at.replace(&format!("{{{name}}}"), id))
                    })
                    .collect();
            }
            let method = method.to_uppercase();
            if method != "GET" {
                targets.extend(filled.iter().map(|at| format!("{method} {at}")));
                continue;
            }
            let queries = queries_of(hub, path, &parameters, &values);
            for at in &filled {
                for query in &queries {
                    targets.push(match query.as_str() {
                        "" => format!("GET {at}"),
                        query => format!("GET {at}?{query}"),
                    });
                }
            }
        }
    }
    targets
}

/// The answer to each of `targets`, each its method and its target ([`targets`]).
fn answered(hub: &mut Hub<SqliteStore>, targets: &[String]) -> Vec<(String, u16, Value)> {
    targets
        .iter()
        .map(|asking| {
            let (method, target) = asking.split_once(' ').unwrap_or(("GET", asking));
            let body: &[u8] = if method == "GET" { b"" } else { b"{}" };
            let (status, body) = asked(hub, method, target, &[], body);
            (asking.clone(), status, body)
        })
        .collect()
}

/// Asserts that two lists of answers are one, naming the first answer that differs.
fn same(got: &[(String, u16, Value)], want: &[(String, u16, Value)], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: the routes asked");
    for (got, want) in got.iter().zip(want) {
        assert_eq!(got, want, "{what}: {}", want.0);
    }
}

/// The latest time that a text of the log states.
fn latest(texts: &[String]) -> Timestamp {
    texts
        .iter()
        .filter_map(|text| serde_json::from_str::<Value>(text).ok())
        .filter_map(|event| event["at"].as_str().and_then(|at| at.parse().ok()))
        .max()
        .expect("a text of the log states a time")
}

/// The ends that close every session and run of a log that has none, a minute after its last event,
/// as events of the log, whose ids `tag` sets apart from those of another log: the time of the
/// ends, and the texts.
fn ends_of(texts: &[String], tag: u16) -> (Timestamp, Vec<String>) {
    let events: Vec<Value> = (texts.iter())
        .map(|text| serde_json::from_str(text).expect("an event"))
        .collect();
    let ends = after(latest(texts), 60_000);
    let (mut n, mut more) = (0, Vec::new());
    let mut made = |from: &Value, kind: &str, data: Value| {
        n += 1;
        let mut event = from.clone();
        event["id"] = Value::String(format!("01b90000-0000-7000-8{tag:03x}-{n:012}"));
        event["at"] = serde_json::to_value(ends).expect("a time");
        (event["kind"], event["data"]) = (Value::String(kind.to_owned()), data);
        more.push(event.to_string());
    };
    let of_kind = |kind: &'static str| move |event: &&Value| event["kind"] == kind;
    let ended: BTreeSet<String> = (events.iter().filter(of_kind("session.ended")))
        .map(|end| end["session"].to_string())
        .collect();
    let finished: BTreeSet<String> = (events.iter().filter(of_kind("run.ended")))
        .map(|end| end["run"].to_string())
        .collect();
    for start in &events {
        if start["kind"] == "session.started" && !ended.contains(&start["session"].to_string()) {
            made(
                start,
                "session.ended",
                serde_json::json!({"cause": {"kind": "closed"}, "harness_id": null}),
            );
        } else if start["kind"] == "run.started" && !finished.contains(&start["run"].to_string()) {
            made(start, "run.ended", serde_json::json!({"outcome": "met"}));
        }
    }
    (ends, more)
}

/// How many groups that ended before `before` a hub holds, but for the parts of agents that
/// stand, which fold with the rest of their group (`Wholes`).
fn ended(hub: &Hub<SqliteStore>, before: Timestamp) -> usize {
    let followers = hub.projections();
    let tree = tree_of(&followers);
    let ended = tree.ended(before).into_iter();
    ended
        .filter(|group| super::part_of(tree, group).is_none())
        .count()
}

/// Folds every group that ended past the hold a step at a time, as the tick of the ends does, each
/// step's job kept before the next: how many steps it took. A job that is not kept fails the test.
fn fold_all(hub: &mut Hub<SqliteStore>) -> usize {
    let mut steps = 0;
    loop {
        steps += 1;
        if let Some(waiting) = hub.fold_ended() {
            assert!(waiting.kept_now().0.is_ok(), "the rows of a step are kept");
        }
        if !hub.folds_more() {
            return steps;
        }
    }
}

/// How many groups the rows of a hub hold.
fn folded(hub: &Hub<SqliteStore>) -> usize {
    let fold = hub.fold.as_ref().expect("the hub folds");
    fold.joined.folded().expect("the rows read").len()
}

/// The golden logs of the kit and the seed of the mock, each with its name.
fn logs() -> Vec<(String, GoldenLog)> {
    let mut folders: Vec<std::path::PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs reads")
        .map(|entry| entry.expect("an entry of the folder").path())
        .filter(|path| path.join(hive_testkit::golden::format::EVENTS).is_file())
        .collect();
    folders.sort();
    folders.push(hive_testkit::mock_api::seed::folder());
    folders
        .into_iter()
        .map(|folder| {
            let name = folder.display().to_string();
            let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{name}: {why}"));
            (name, log)
        })
        .collect()
}

/// (a), (b) and the rows through the writer: on every golden log and the seed, a hub that folds
/// answers every route as a hub that holds the whole log, after a fold on the tick of groups that
/// ended past the hold, written by the writer of the store, and after a restart, whose start
/// keeps the rows that hold and holds less than the whole log, and whose next fold leaves in memory
/// no group that ended past the hold but the parts of agents whose run stands.
#[test]
fn every_answer_is_the_same_after_a_fold_on_the_tick_and_after_a_restart() {
    let folds = folded_and_restarted(
        |name| !name.ends_with("ep-7") && !name.ends_with("export-214"),
        false,
    );
    assert!(folds > 0, "a group of the logs folds");
}

/// (a) and (b) on ep-7, the largest golden log, alone ([`folded_and_restarted`]), whose parts wait
/// for the rest of their group, which stands.
#[test]
fn every_answer_of_ep_7_is_the_same_after_a_fold_and_after_a_restart() {
    folded_and_restarted(|name| name.ends_with("ep-7"), false);
}

/// (a) and (b) on export-214 alone ([`folded_and_restarted`]), whose parts wait as those of ep-7.
#[test]
fn every_answer_of_export_214_is_the_same_after_a_fold_and_after_a_restart() {
    folded_and_restarted(|name| name.ends_with("export-214"), false);
}

/// (a) on every golden log and the seed with every session and run ended a minute after its last
/// event ([`ends_of`]), so that every group folds, read at the fold and an hour after it: an agent
/// with no end counts its time to the end of its run at the latest, in memory and in the rows
/// alike, so that a fold freezes nothing that still moves.
#[test]
fn every_answer_of_whole_groups_an_hour_after_the_fold_is_that_of_memory() {
    assert!(folded_and_restarted(|_| true, true) > 0, "the logs fold");
}

/// The body of (a) and (b) over the logs whose name `picks`, each with every session and run ended
/// where `whole` says so ([`ends_of`]): how many groups folded. Each hub is read at the fold and an
/// hour after it, against the whole log at the same times.
fn folded_and_restarted(picks: impl Fn(&str) -> bool, whole: bool) -> usize {
    let mut folds = 0;
    for (name, mut log) in logs().into_iter().filter(|(name, _)| picks(name)) {
        if whole {
            let ends = ends_of(&log.texts, 0).1;
            log.texts.extend(ends);
        }
        let last = latest(&log.texts);
        let at = after(last, 2 * DAY_MS + 3_600_000);
        let later = after(at, 3_600_000);
        let mut bench = Bench::new("fold-all", at);
        bench.append(&log.texts);
        let mut whole = bench.hub(false);
        let targets = targets(&mut whole);
        let want = answered(&mut whole, &targets);
        bench.clock.set(later);
        let want_later = answered(&mut whole, &targets);
        bench.clock.set(at);
        let held = tree_of(&whole.projections()).held();
        bench.back(whole);

        // The fold on the tick, through the writer of the store.
        bench.clock.set(last);
        let mut hub = bench.hub(true);
        let running = hub
            .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
            .expect("the writer of the store starts");
        bench.clock.set(at);
        fold_all(&mut hub);
        let groups = folded(&hub);
        folds += groups;
        hosts_stand(&hub.projections());
        same(
            &answered(&mut hub, &targets),
            &want,
            &format!("{name}, folded on the tick"),
        );
        bench.clock.set(later);
        same(
            &answered(&mut hub, &targets),
            &want_later,
            &format!("{name}, an hour after the fold"),
        );
        bench.clock.set(at);
        let store = running.stop().expect("the writer stops");
        drop(hub);
        bench.store = Some(store);

        // The restart folds as it goes and keeps the rows that hold, but for a group whose parts
        // wait for its rest, which the next fold folds whole.
        let mut restarted = bench.hub(true);
        same(
            &answered(&mut restarted, &targets),
            &want,
            &format!("{name}, restarted"),
        );
        assert_eq!(
            folded(&restarted),
            groups,
            "{name}: the rows of the fold stay"
        );
        fold_all(&mut restarted);
        hosts_stand(&restarted.projections());
        same(
            &answered(&mut restarted, &targets),
            &want,
            &format!("{name}, folded after the restart"),
        );
        let before = after(at, -DAY_MS);
        assert_eq!(
            ended(&restarted, before),
            0,
            "{name}: what ended folds, but for parts of what stands"
        );
        if groups > 0 {
            assert!(
                tree_of(&restarted.projections()).held() < held,
                "{name}: the start holds less than the whole log"
            );
        }
    }
    folds
}

/// A crash in the middle of a round: the job of a step asks only that its rows be written, and
/// waits for no sync of the journal, so a loss of power may take the commits of the last steps of
/// a round, each step whole, as one job commits whole, and the log, which holds every event of
/// their groups, stays. On every golden log but the two largest, and on the seed, each with every
/// session and run ended, a round folds through the writer a step at a time, and the rows of the
/// later half of its steps, and of its last step at the least, are then gone from the store, as a
/// loss of those commits leaves it. The restart reads the log and keeps the rows that hold: every
/// answer is that of a hub that never folded, and its next fold folds every group of the round
/// again, so that the crash loses nothing.
#[test]
fn the_steps_that_a_crash_took_are_folded_again_after_the_restart() {
    let mut lost = 0;
    for (name, mut log) in logs()
        .into_iter()
        .filter(|(name, _)| !name.ends_with("ep-7") && !name.ends_with("export-214"))
    {
        log.texts.extend(ends_of(&log.texts, 0).1);
        let last = latest(&log.texts);
        let at = after(last, 2 * DAY_MS + 3_600_000);
        let mut bench = Bench::new("fold-crash", at);
        bench.append(&log.texts);
        let mut whole = bench.hub(false);
        let targets = targets(&mut whole);
        let want = answered(&mut whole, &targets);
        bench.back(whole);

        bench.clock.set(last);
        let mut hub = bench.hub(true);
        let running = hub
            .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
            .expect("the writer of the store starts");
        bench.clock.set(at);
        let groups = |hub: &Hub<SqliteStore>| -> BTreeSet<RunId> {
            let fold = hub.fold.as_ref().expect("the hub folds");
            (fold.joined.folded().expect("the rows read").iter())
                .map(|folded| folded.group)
                .collect()
        };
        let mut steps: Vec<BTreeSet<RunId>> = Vec::new();
        loop {
            let before = groups(&hub);
            if let Some(waiting) = hub.fold_ended() {
                assert!(waiting.kept_now().0.is_ok(), "the rows of a step are kept");
            }
            steps.push(groups(&hub).difference(&before).copied().collect());
            if !hub.folds_more() {
                break;
            }
        }
        let round = groups(&hub);
        let mut store = running.stop().expect("the writer stops");
        drop(hub);
        let kept = steps.len() / 2;
        let gone: Vec<RunId> = steps[kept..].iter().flatten().copied().collect();
        rows_of(&mut store)
            .unfold(&gone)
            .expect("the rows of the lost commits go");
        lost += gone.len();
        bench.store = Some(store);

        let mut restarted = bench.hub(true);
        same(
            &answered(&mut restarted, &targets),
            &want,
            &format!("{name}, restarted after the crash"),
        );
        fold_all(&mut restarted);
        same(
            &answered(&mut restarted, &targets),
            &want,
            &format!("{name}, folded after the crash"),
        );
        assert_eq!(
            groups(&restarted),
            round,
            "{name}: every group of the round is folded again"
        );
    }
    assert!(lost > 0, "a crash takes the rows of some groups");
}

/// A row written twice: on the golden logs but the two largest, and on the seed, the rows of the
/// groups that ended, kept by the store while they still wait in memory, as between the commit of
/// the writer's job and its settle, are read once, on every family of the rows and in either order.
#[test]
fn rows_kept_while_they_wait_are_read_once() {
    let limit = NonZeroUsize::new(1_000_000).expect("a limit");
    let small =
        |(name, _): &(String, GoldenLog)| !name.ends_with("ep-7") && !name.ends_with("export-214");
    for (name, log) in logs().into_iter().filter(small) {
        let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
        let mut bench = Bench::new("fold-once", at);
        bench.append(&log.texts);
        let hub = bench.hub(false);
        let followers = hub.projections();
        let world = (
            hub.projects.as_slice(),
            hub.world.as_ref(),
            hub.installation.node,
            at,
        );
        let mark = super::mark_of(&followers, &hub.installation.zone);
        let store =
            StoreId::new(draw(bench.clock.as_ref(), &SeededEntropy::new(3)).expect("a draw"));
        let folded: Vec<Folded> = (followers.ended(after(at, -DAY_MS)).into_iter())
            .map(|group| {
                let rows = super::answers(&followers, &group, world, &hub.routing)
                    .expect("the rows of a group");
                let at = Position::new(store, NonZeroU64::MIN, 0);
                Folded {
                    group,
                    mark,
                    at,
                    rows,
                }
            })
            .collect();
        let mut kept = MemoryFolds::default();
        kept.fold(&folded).expect("the rows are kept");
        let joined = Joined {
            store: Box::new(kept.clone()),
            held: Mutex::new(Held {
                rows: kept.clone(),
                ..Held::default()
            }),
            known: Mutex::default(),
            read: Arc::default(),
        };
        for family in [RUNS, TREES, AGENTS, USES, SESSIONS, PLACEMENTS, COSTS] {
            for order in [Order::NewestFirst, Order::OldestFirst] {
                let read = |rows: &dyn FoldedRead| {
                    (rows.page(&mark, family, order, None, &Narrow::default(), limit))
                        .expect("the rows read")
                };
                assert_eq!(read(&joined), read(&kept), "{name}: {family}, {order:?}");
            }
        }
        let folded = |rows: &dyn FoldedRead| rows.folded().expect("the rows read").len();
        assert_eq!(folded(&joined), folded(&kept), "{name}: the groups");
    }
}

/// The hooks of the first session of the week at scale 1, as a shim posts them, each with its
/// stamp.
fn session_of_the_week() -> Vec<(Stamp, String)> {
    Week::at(1)
        .step(0)
        .into_iter()
        .map(|hook| {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            (stamp, hook.input)
        })
        .collect()
}

/// A reader of the rows of the store that notes each key but that of an event that it is asked to
/// find, and the mark of each page and row that it is asked to read.
struct Counting {
    rows: Box<dyn FoldedRead + Send + Sync>,
    asked: Arc<Mutex<Vec<Key>>>,
    marks: Arc<Mutex<Vec<Mark>>>,
}

/// What the readers of [`Counting`] of a test were asked: the keys, and the marks of the rows.
#[derive(Default)]
struct Asked(Arc<Mutex<Vec<Key>>>, Arc<Mutex<Vec<Mark>>>);

impl Asked {
    /// The keys asked since the last call.
    fn keys(&self) -> Vec<Key> {
        core::mem::take(&mut *self.0.lock().expect("the keys asked"))
    }

    /// The marks of the rows read since the last call.
    fn marks(&self) -> Vec<Mark> {
        core::mem::take(&mut *self.1.lock().expect("the marks read"))
    }
}

impl FoldedRead for Counting {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.marks.lock().expect("the marks read").push(*mark);
        self.rows.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.marks.lock().expect("the marks read").push(*mark);
        self.rows.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        if !matches!(key, Key::Event(_)) {
            self.asked.lock().expect("the keys asked").push(key.clone());
        }
        self.rows.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows.folded()
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        self.rows.keys(each)
    }
}

/// The hooks of a session that never folded read no row of the store, once some groups folded, as
/// the hub screens the keys of the folded groups ([`Joined::know`]); a late hook of a folded
/// session reads the store once, which brings its group back, and its keys leave the screen, so
/// that its next hook reads no store either.
#[test]
fn a_hook_of_a_session_that_never_folded_reads_no_row_of_the_store() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-known", first.at);
    let asked = Asked::default();
    let mut hub = bench.hub_reading(bench.counting(&asked));
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let sessions = sessions_of(tree_of(&hub.projections()));
    let ended_at = bench.clock.now();
    bench.clock.set(after(ended_at, 2 * DAY_MS));
    tick(&mut hub);
    assert!(folded(&hub) > 0, "the session folded into rows");
    let keeps = |hub: &Hub<SqliteStore>, session: SessionId| {
        let fold = hub.fold.as_ref().expect("the hub folds");
        fold.joined.may_hold(&Key::Session(session))
    };
    assert!(
        sessions.iter().all(|session| keeps(&hub, *session)),
        "the hub keeps the keys of the folded session"
    );
    let hook: Value = serde_json::from_str(&hooks[0].1).expect("a hook");
    let named = hook["session_id"]
        .as_str()
        .expect("the harness id of the session");
    let other = "0b1e0000-0000-4000-8000-0000000000a1";
    let base = bench.clock.now();
    let _ = asked.keys();
    for (stamp, input) in &hooks {
        let mut seed = stamp.seed;
        seed[0] ^= 0x5a;
        let stamp = Stamp {
            at: after(
                base,
                stamp.at.unix_millis() - first.at.unix_millis() + 60_000,
            ),
            seed,
        };
        post(&bench, &mut hub, &stamp, &input.replace(named, other));
    }
    assert!(
        !sessions_of(tree_of(&hub.projections())).is_empty(),
        "the other session stands"
    );
    assert_eq!(
        asked.keys(),
        Vec::<Key>::new(),
        "the hooks of a session that never folded read no row of the store"
    );
    // A restart before the late hook, so that the keys that the hub keeps of
    // the folded session are those that its start read from the store (`Joined::know`).
    bench.back(hub);
    let mut hub = bench.hub_reading(bench.counting(&asked));
    assert!(
        sessions.iter().all(|session| keeps(&hub, *session)),
        "a restart keeps the keys of the folded session, as its start reads them from the store"
    );
    let _ = asked.keys();
    let starts = starts_of(&texts(&hub));
    let late = Stamp {
        at: bench.clock.now(),
        seed: [5; 16],
    };
    let (_, input) = hooks
        .iter()
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .unwrap_or(&hooks[1]);
    post(&bench, &mut hub, &late, input);
    let read = asked.keys();
    assert_eq!(
        starts_of(&texts(&hub)),
        starts,
        "a late hook of a session folded before a restart writes no second start"
    );
    assert!(
        sessions
            .iter()
            .all(|session| read.contains(&Key::Session(*session))),
        "a late hook of a folded session reads the store: {read:?}"
    );
    assert!(
        sessions
            .iter()
            .all(|session| sessions_of(tree_of(&hub.projections())).contains(session)),
        "the group stands in memory again"
    );
    assert!(
        sessions.iter().all(|session| !keeps(&hub, *session)),
        "the keys of a group brought back leave what the hub keeps"
    );
    let _ = asked.keys();
    let again = Stamp {
        at: after(bench.clock.now(), 60_000),
        seed: [6; 16],
    };
    post(&bench, &mut hub, &again, input);
    assert_eq!(
        asked.keys(),
        Vec::<Key>::new(),
        "a hook of a group brought back reads no row of the store"
    );
}

/// Posts a hook under its stamp, with the hub's clock at the time of the stamp.
fn post(bench: &Bench, hub: &mut Hub<SqliteStore>, stamp: &Stamp, input: &str) {
    bench.clock.set(stamp.at);
    let text = stamp.text();
    let (status, body) = asked(
        hub,
        "POST",
        "/hooks/claude-code",
        &[(STAMP, text.as_str())],
        input.as_bytes(),
    );
    assert_eq!(status, 200, "the hook is taken: {body}");
}

/// The tick of the ends at the time of the clock: the runs that are due close, and the groups that
/// ended past the hold fold.
fn tick(hub: &mut Hub<SqliteStore>) {
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    fold_all(hub);
}

/// The texts of the log of a hub.
fn texts(hub: &Hub<SqliteStore>) -> Vec<String> {
    let mut texts = Vec::new();
    let mut at = None;
    loop {
        let page = hub
            .reader
            .read(
                &Scope::All,
                at.as_ref(),
                core::num::NonZeroUsize::MIN.saturating_add(511),
            )
            .expect("the log reads");
        texts.extend(
            page.entries
                .iter()
                .filter_map(|entry| entry.event().map(|stored| stored.text.get().to_owned())),
        );
        match page.until {
            Some(until) if page.more => at = Some(until),
            _ => return texts,
        }
    }
}

/// How many runs a log starts.
fn starts_of(log: &[String]) -> usize {
    (log.iter())
        .filter(|text| text.contains("\"kind\":\"run.started\""))
        .count()
}

/// What stands open in each session, as the projections of a hub and the view of its writer hold
/// it.
fn open_of(hub: &Hub<SqliteStore>) -> (Outstanding, Outstanding) {
    let writer = hub.viewed.lock().expect("the writer's view").open.clone();
    let projections = hub.projections();
    let open = projections
        .get::<Outstanding>()
        .expect("the hub follows what stands open");
    (open.clone(), writer)
}

/// The sessions with no end (`unseen.rs`) as the projections of a hub hold them, and as the
/// projections rebuilt from its log hold them, settled against their tree as a catch up settles
/// them: a projection that no fold parts, which the fold and a bring-back leave as a hub that
/// never folded holds it.
fn unended_of(hub: &Hub<SqliteStore>) -> (Unended, Unended) {
    let kept = super::super::one_of::<Unended>(&hub.projections()).clone();
    let mut followers = super::super::followed(
        &hub.installation.zone,
        Some(hub.priced.clone()),
        &AcceptedLosses::default(),
    );
    followers.rebuild(&hub.reader).expect("the store reads");
    super::super::settled(&followers);
    (kept, super::super::one_of::<Unended>(&followers).clone())
}

/// The sessions that a tree holds under its runs.
fn sessions_of(tree: &Tree) -> Vec<SessionId> {
    tree.runs()
        .iter()
        .flat_map(|run| tree.agents(run.id))
        .flat_map(|node| tree.sessions(node.agent.id))
        .map(|session| session.id)
        .collect()
}

/// (c) and the writer's tree: a late hook of a session that folded brings its group back into the
/// projections and the writer's tree, and what stands open in it with them, its rows go, and the
/// log takes what a hub that never folded takes of the same hooks. What stands open forgets the
/// session as it folds, in the projections and in the writer's view alike.
#[test]
fn a_late_hook_of_a_folded_session_is_taken_as_though_nothing_folded() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut logs = Vec::new();
    for folds in [false, true] {
        let mut bench = Bench::new("fold-late", first.at);
        let mut hub = bench.hub(folds);
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let sessions = sessions_of(tree_of(&hub.projections()));
        assert!(!sessions.is_empty(), "the hooks start a session");
        let ended_at = bench.clock.now();
        // The session closes on the tick, and stands for the hold of a day after its last end
        // before it folds.
        for hours in [2, 24] {
            bench.clock.set(after(ended_at, hours * 3_600_000));
            tick(&mut hub);
            let stands = sessions_of(tree_of(&hub.projections()));
            assert!(
                sessions.iter().all(|session| stands.contains(session)),
                "the session stands {hours} hours after its end"
            );
        }
        bench.clock.set(after(ended_at, 2 * DAY_MS));
        tick(&mut hub);
        if folds {
            let writer = hub.viewed.lock().expect("the writer's tree");
            assert!(
                sessions
                    .iter()
                    .all(|session| !writer.tree.holds(&Key::Session(*session))),
                "the writer's tree forgot the session"
            );
            drop(writer);
            let (open, writer) = open_of(&hub);
            for (open, whose) in [(&open, "the projection"), (&writer, "the writer's view")] {
                assert!(
                    sessions
                        .iter()
                        .all(|session| !open.holds(&Key::Session(*session))),
                    "what stands open forgot the session in {whose}"
                );
            }
            assert!(
                sessions_of(tree_of(&hub.projections())).is_empty(),
                "the session folded"
            );
            assert!(folded(&hub) > 0, "the session folded into rows");
        }
        let (kept, rebuilt) = unended_of(&hub);
        assert_eq!(kept, rebuilt, "the sessions with no end, after the fold");
        let late = Stamp {
            at: bench.clock.now(),
            seed: [5; 16],
        };
        let (_, input) = hooks
            .iter()
            .find(|(_, input)| input.contains("UserPromptSubmit"))
            .unwrap_or(&hooks[1]);
        post(&bench, &mut hub, &late, input);
        if folds {
            let back = sessions_of(tree_of(&hub.projections()));
            assert!(
                sessions.iter().all(|session| back.contains(session)),
                "the group stands in memory again"
            );
            let writer = hub.viewed.lock().expect("the writer's tree");
            assert!(
                sessions
                    .iter()
                    .all(|session| writer.tree.holds(&Key::Session(*session))),
                "the writer's tree holds the session again"
            );
            drop(writer);
            let (open, writer) = open_of(&hub);
            assert!(
                sessions
                    .iter()
                    .all(|session| open.holds(&Key::Session(*session))),
                "what stands open holds the session again"
            );
            assert_eq!(
                writer, open,
                "the writer's view takes what stands open again"
            );
            let fold = hub.fold.as_ref().expect("the hub folds");
            let held: usize = tree_of(&hub.projections())
                .runs()
                .iter()
                .map(|run| {
                    fold.joined
                        .found(&Key::Run(run.id))
                        .expect("the rows read")
                        .len()
                })
                .sum();
            assert_eq!(held, 0, "no group stands both in memory and in the rows");
        }
        let (kept, rebuilt) = unended_of(&hub);
        assert_eq!(
            kept, rebuilt,
            "the sessions with no end, after the late hook"
        );
        logs.push(texts(&hub));
    }
    assert_eq!(logs[0], logs[1], "the log is the same, folded or not");
}

/// The start through the rebuild that folds: a restart after the log moved on keeps the rows that
/// hold their groups as they stand, as their fold wrote them, and takes none of them back.
#[test]
fn a_restart_keeps_the_rows_that_hold() {
    let (name, log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("findings"))
        .expect("the log of the findings");
    let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
    let mut bench = Bench::new("fold-start", at);
    bench.append(&log.texts);
    let mut hub = bench.hub(true);
    let written = |hub: &Hub<SqliteStore>| {
        let fold = hub.fold.as_ref().expect("the hub folds");
        let mut written = fold.joined.folded().expect("the rows read");
        written.sort_by_key(|folded| folded.group);
        written
    };
    let before = written(&hub);
    assert!(!before.is_empty(), "{name}: the start folds");
    let (stamp, input) = &session_of_the_week()[0];
    post(&bench, &mut hub, &Stamp { at, ..*stamp }, input);
    bench.back(hub);
    let restarted = bench.hub(true);
    assert_eq!(
        written(&restarted),
        before,
        "{name}: the rows stay as written"
    );
}

/// What a part says of a stop that it could not carry out, of a session that folded since, brings the session back
/// first: the job sees what the person was told of that stop and what became of it, so the log takes what a hub that
/// never folded takes, and no item has the id of an earlier one.
#[test]
fn a_stop_of_a_folded_session_is_told_as_though_nothing_folded() {
    use hive_core::event::session::{Ended, Launched};
    use hive_core::event::{Data, EventFields, EventId};
    use hive_core::spine::EndCause;

    use crate::daemon::inbox::unstopped::{Harness, NotStopped};

    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut logs = Vec::new();
    for folds in [false, true] {
        let mut bench = Bench::new("fold-unstopped", first.at);
        let mut hub = bench.hub(folds);
        hub.door.steer = true;
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let started: Value = (texts(&hub).iter())
            .map(|text| serde_json::from_str::<Value>(text).expect("an event"))
            .find(|event| event["kind"] == "session.started")
            .expect("the hooks start a session");
        let (run, agent, session) = (
            serde_json::from_value(started["run"].clone()).expect("a run"),
            serde_json::from_value(started["agent"].clone()).expect("an agent"),
            serde_json::from_value(started["session"].clone()).expect("a session"),
        );
        let at = after(bench.clock.now(), 1_000);
        bench.clock.set(at);
        let stop = EventId::new(at, [2; 10]);
        let events = [
            (
                EventId::new(at, [1; 10]),
                Data::SessionLaunched(Launched {
                    rotation: None,
                    carry: None,
                    continues: None,
                }),
            ),
            (
                stop,
                Data::SessionEnded(Ended {
                    cause: EndCause::Stopped {},
                    harness_id: None,
                }),
            ),
        ];
        let events = events.map(|(id, data)| {
            let event = Event::new(EventFields {
                id,
                at,
                node: bench.ids.0,
                source: Source::Hive,
                run: Some(run),
                agent: Some(agent),
                session: Some(session),
                turn: None,
                actor: (id == stop).then_some(Actor::Person {
                    person: bench.ids.1,
                }),
                data,
            });
            serde_json::to_string(&event.expect("an event")).expect("a text")
        });
        let waiting = hub
            .write(Box::new(move |writing| {
                writing.writer().append(events.to_vec()).map(drop)
            }))
            .expect("the job of the part is taken");
        hub.written(waiting.kept_now()).expect("it is kept");
        let told = |hub: &mut Hub<SqliteStore>| {
            let told = NotStopped {
                session,
                run,
                agent,
                stop,
                harness: Harness::Unknown(None),
            };
            let waiting = hub.not_stopped(told, Box::new(|| true));
            let kept = waiting.expect("the writer takes the job").kept_now();
            hub.written(kept).expect("the job is kept");
        };
        told(&mut hub);
        let waiting = hub.stop_over((session, agent), stop);
        let kept = waiting.expect("the writer takes the job").kept_now();
        hub.written(kept).expect("the job is kept");
        let ended_at = bench.clock.now();
        for hours in [2, 24, 48] {
            bench.clock.set(after(ended_at, hours * 3_600_000));
            tick(&mut hub);
        }
        if folds {
            assert!(folded(&hub) > 0, "the session folded");
            assert!(sessions_of(tree_of(&hub.projections())).is_empty());
        }
        told(&mut hub);
        told(&mut hub);
        let said: Vec<(Value, Value)> = (texts(&hub).iter())
            .map(|text| serde_json::from_str::<Value>(text).expect("an event"))
            .filter(|event| {
                let kind = event["kind"].as_str().expect("a kind");
                kind.starts_with("needs_you.") || kind == "run.started"
            })
            .map(|event| (event["kind"].clone(), event["data"]["id"].clone()))
            .collect();
        logs.push(said);
        bench.back(hub);
    }
    assert_eq!(logs[0], logs[1]);
    let raised: Vec<&Value> = (logs[1].iter())
        .filter(|(kind, _)| kind == "needs_you.raised")
        .map(|(_, id)| id)
        .collect();
    assert_eq!(raised.len(), 2, "{raised:?}");
    assert_ne!(raised[0], raised[1]);
}

/// A late event of a group that ended past the hold with parts brings the group back with its
/// parts, so that its run answers its whole figures again: ep-7, whose run and last session are
/// ended here, folds whole, and an event that names its run comes after the fold.
#[test]
fn a_late_event_brings_a_group_back_with_its_parts() {
    let (name, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("ep-7"))
        .expect("the log ep-7");
    let (ends, more) = ends_of(&log.texts, 0);
    let late = (more.last().expect("the end of the run"))
        .replace("run.ended", "later.thing")
        .replace("-8000-", "-8001-");
    log.texts.extend(more);
    let at = after(ends, 2 * DAY_MS);
    let mut bench = Bench::new("fold-parts", at);
    bench.append(&log.texts);
    let mut hub = bench.hub(false);
    let (run, sessions) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let run = (tree.runs().into_iter())
            .max_by_key(|run| tree.agents(run.id).len())
            .expect("a run");
        (run.id, sessions_of(tree))
    };
    assert!(sessions.len() > 1, "{name}: the run has parts");
    let figures = |hub: &mut Hub<SqliteStore>| {
        let (status, body) = asked(hub, "GET", &format!("/v1/runs/{run}"), &[], b"");
        assert_eq!(status, 200, "{name}: the run answers: {body}");
        (body["requests"].clone(), body["cost"].clone())
    };
    let whole = figures(&mut hub);
    bench.back(hub);
    let mut hub = bench.hub(true);
    tick(&mut hub);
    let folded = sessions_of(tree_of(&hub.projections()));
    assert!(
        sessions.iter().all(|session| !folded.contains(session)),
        "{name}: the run folded"
    );
    assert_eq!(figures(&mut hub), whole, "{name}: the rows of the run");
    let Writes::Own(store) = &mut hub.writes else {
        panic!("the hub writes its store");
    };
    store
        .append(vec![late])
        .expect("the store takes the late event");
    hub.catch_up_under_the_lock();
    let back = sessions_of(tree_of(&hub.projections()));
    assert!(
        sessions.iter().all(|session| back.contains(session)),
        "{name}: the parts came back"
    );
    // What the catch up brought back leaves the rows, and the writer's tree holds it again.
    let fold = hub.fold.as_ref().expect("the hub folds");
    assert!(
        (fold.joined.found(&Key::Run(run)).expect("the rows read")).is_empty(),
        "{name}: the rows of the group brought back are gone"
    );
    let writer = hub.viewed.lock().expect("the writer's tree");
    assert!(
        (sessions.iter()).all(|session| writer.tree.holds(&Key::Session(*session))),
        "{name}: the writer's tree holds the group brought back"
    );
    // And the writer's inbox holds of it what the inbox of the hub holds.
    let inbox_holds = |inbox: &Inbox| -> Vec<bool> {
        (sessions.iter())
            .map(|session| inbox.holds(&Key::Session(*session)))
            .collect()
    };
    let of_hub =
        inbox_holds((hub.projections().get::<Inbox>()).expect("the hub follows the inbox"));
    assert!(
        of_hub.contains(&true),
        "{name}: the inbox of the hub holds the group brought back"
    );
    assert_eq!(
        inbox_holds(&writer.inbox),
        of_hub,
        "{name}: the writer's inbox holds the group brought back"
    );
    // So does the writer's ledger of shadow mode, which holds each session of it that has a start.
    let ledger_holds = |ledger: &ShadowLedger| -> Vec<bool> {
        (sessions.iter())
            .map(|session| Parted::holds(ledger, &Key::Session(*session)))
            .collect()
    };
    let of_hub = ledger_holds(
        (hub.projections().get::<ShadowLedger>()).expect("the hub follows the ledger"),
    );
    assert!(
        of_hub.contains(&true),
        "{name}: the ledger of the hub holds the group brought back"
    );
    assert_eq!(
        ledger_holds(&writer.ledger),
        of_hub,
        "{name}: the writer's ledger holds the group brought back"
    );
    drop(writer);
    assert_eq!(
        figures(&mut hub),
        whole,
        "{name}: the run's figures after the bring-back"
    );
}

/// What the inbox of each copy holds of each folded session and run: the keys that it says it
/// holds, and the items at the sessions that no longer wait.
fn inbox_of_folded(inbox: &Inbox, runs: &[RunId], sessions: &[SessionId]) -> Vec<String> {
    let waiting: BTreeSet<String> = (inbox.waiting().iter())
        .map(|entry| format!("{entry:?}"))
        .collect();
    let mut held: Vec<String> = (runs.iter().map(|run| Key::Run(*run)))
        .chain(sessions.iter().map(|session| Key::Session(*session)))
        .filter(|key| inbox.holds(key))
        .map(|key| format!("{key:?}"))
        .collect();
    for session in sessions {
        held.extend(
            (inbox.entries_at(*session).iter())
                .map(|entry| format!("{entry:?}"))
                .filter(|entry| !waiting.contains(entry)),
        );
    }
    held
}

/// A folded group leaves nothing of the inbox in either copy: the first day of the week at scale
/// 1, played through the hooks and the writer of the store, and folded a day after it ended,
/// leaves no item that no longer waits at a folded session, and no folded session or run that the
/// inbox says it holds, in the projections of the hub and in the writer's view alike.
#[test]
fn a_folded_group_leaves_nothing_of_the_inbox_in_either_copy() {
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-inbox", start);
    let mut hub = bench.hub(true);
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    for step in 0..DAY {
        for hook in week.step(step) {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            post(&bench, &mut hub, &stamp, &hook.input);
        }
        let at = i64::from(step + 1) * hive_testkit::nightly::week::STEP_MS;
        bench.clock.set(after(start, at));
    }
    let (runs_before, sessions_before, held_before) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let inbox = followers.get::<Inbox>().expect("the hub follows the inbox");
        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        let sessions = sessions_of(tree);
        let held = (sessions.iter())
            .filter(|session| inbox.holds(&Key::Session(**session)))
            .count();
        (runs, sessions, held)
    };
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    tick(&mut hub);
    let (runs, sessions) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let standing: BTreeSet<SessionId> = sessions_of(tree).into_iter().collect();
        let runs: Vec<RunId> = (runs_before.iter())
            .filter(|run| tree.run(**run).is_none())
            .copied()
            .collect();
        let sessions: Vec<SessionId> = (sessions_before.iter())
            .filter(|session| !standing.contains(session))
            .copied()
            .collect();
        (runs, sessions)
    };
    assert!(
        !runs.is_empty() && !sessions.is_empty(),
        "groups folded: {} runs and {} sessions",
        runs.len(),
        sessions.len()
    );
    assert!(
        held_before > 0,
        "the inbox of the hub held sessions of the day before the fold"
    );
    let hub_copy = {
        let followers = hub.projections();
        let inbox = followers.get::<Inbox>().expect("the hub follows the inbox");
        inbox_of_folded(inbox, &runs, &sessions)
    };
    let writer_copy = {
        let viewed = hub.viewed.lock().expect("the writer's view");
        inbox_of_folded(&viewed.inbox, &runs, &sessions)
    };
    bench.store = Some(running.stop().expect("the writer stops"));
    assert!(
        hub_copy.is_empty(),
        "the inbox of the hub holds of {} folded sessions: {hub_copy:?}",
        sessions.len()
    );
    assert!(
        writer_copy.is_empty(),
        "the writer's inbox holds of {} folded sessions: {writer_copy:?}",
        sessions.len()
    );
}

/// Asserts that the ledger of shadow mode of the hub holds the session that hosts each worker of
/// a run that stands. The ledger keeps a worker by its own start and the session that hosts it by
/// the session, so a host that folded while a worker that it hosts stands would leave the worker
/// waiting with no fact of its host and no mark for a writer: the tree never folds such a session,
/// and this holds it after each fold of the tests.
fn hosts_stand(followers: &Followers) {
    let tree = tree_of(followers);
    let ledger = followers
        .get::<ShadowLedger>()
        .expect("the hub follows the ledger");
    for run in tree.runs() {
        for node in tree.agents(run.id) {
            let Some(host) = ledger.agent(node.agent.id).and_then(|facts| facts.host) else {
                continue;
            };
            assert!(
                Parted::holds(ledger, &Key::Session(host)),
                "the worker {} that stands is hosted in the session {host}, which folded",
                node.agent.id
            );
        }
    }
}

/// What the ledger of shadow mode of a copy holds of the folded runs and sessions: the keys that it
/// says it holds, and the sessions that it would list or give a writer.
fn ledger_of_folded(ledger: &ShadowLedger, runs: &[RunId], sessions: &[SessionId]) -> Vec<String> {
    let folded: BTreeSet<&SessionId> = sessions.iter().collect();
    let mut held: Vec<String> = (runs.iter().map(|run| Key::Run(*run)))
        .chain(sessions.iter().map(|session| Key::Session(*session)))
        .filter(|key| Parted::holds(ledger, key))
        .map(|key| format!("{key:?}"))
        .collect();
    held.extend(
        (ledger.sessions())
            .chain(ledger.pending().iter().map(|facts| facts.session))
            .filter(|session| folded.contains(session))
            .map(|session| format!("listed {session}")),
    );
    held
}

/// A folded group leaves nothing of the ledger of shadow mode in either copy: the first day of the
/// week at scale 1, played through the hooks and the writer of the store, and folded a day after it
/// ended, leaves no folded session or run that the ledger says it holds, lists or gives a writer, in
/// the projections of the hub and in the writer's view alike, and the count of the subjects decided
/// twice stays as it was. The list of the router gives the same items before and after the fold.
#[test]
fn a_folded_group_leaves_nothing_of_the_ledger_in_either_copy() {
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-ledger", start);
    let mut hub = bench.hub(true);
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    for step in 0..DAY {
        for hook in week.step(step) {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            post(&bench, &mut hub, &stamp, &hook.input);
        }
        let at = i64::from(step + 1) * hive_testkit::nightly::week::STEP_MS;
        bench.clock.set(after(start, at));
    }
    let listed = "/v1/router/sessions?limit=1000";
    let (runs_before, sessions_before, held_before, twice) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let ledger = followers
            .get::<ShadowLedger>()
            .expect("the hub follows the ledger");
        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        let sessions = sessions_of(tree);
        let held = (sessions.iter())
            .filter(|session| Parted::holds(ledger, &Key::Session(**session)))
            .count();
        (runs, sessions, held, ledger.twice())
    };
    // The items of the list: the time of the answer and its cursor move with the clock and the log.
    let items = |hub: &mut Hub<SqliteStore>| {
        let (status, body) = asked(hub, "GET", listed, &[], b"");
        assert_eq!(status, 200, "GET {listed}");
        body["items"].clone()
    };
    let before = items(&mut hub);
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    tick(&mut hub);
    let (runs, sessions) = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        let standing: BTreeSet<SessionId> = sessions_of(tree).into_iter().collect();
        let runs: Vec<RunId> = (runs_before.iter())
            .filter(|run| tree.run(**run).is_none())
            .copied()
            .collect();
        let sessions: Vec<SessionId> = (sessions_before.iter())
            .filter(|session| !standing.contains(session))
            .copied()
            .collect();
        (runs, sessions)
    };
    assert!(
        !runs.is_empty() && !sessions.is_empty(),
        "groups folded: {} runs and {} sessions",
        runs.len(),
        sessions.len()
    );
    assert!(
        held_before > 0,
        "the ledger of the hub held sessions of the day before the fold"
    );
    let after_fold = items(&mut hub);
    assert!(
        after_fold.as_array().is_some_and(|items| !items.is_empty()),
        "the list of the router holds items"
    );
    assert_eq!(after_fold, before, "the list of the router after the fold");
    let (hub_copy, hub_twice) = {
        let followers = hub.projections();
        hosts_stand(&followers);
        let ledger = followers
            .get::<ShadowLedger>()
            .expect("the hub follows the ledger");
        (ledger_of_folded(ledger, &runs, &sessions), ledger.twice())
    };
    let (writer_copy, writer_twice) = {
        let viewed = hub.viewed.lock().expect("the writer's view");
        (
            ledger_of_folded(&viewed.ledger, &runs, &sessions),
            viewed.ledger.twice(),
        )
    };
    bench.store = Some(running.stop().expect("the writer stops"));
    assert!(
        hub_copy.is_empty(),
        "the ledger of the hub holds of {} folded sessions: {hub_copy:?}",
        sessions.len()
    );
    assert!(
        writer_copy.is_empty(),
        "the writer's ledger holds of {} folded sessions: {writer_copy:?}",
        sessions.len()
    );
    assert_eq!(
        (hub_twice, writer_twice),
        (twice, twice),
        "the fold keeps the count of the subjects decided twice"
    );
}

/// A key of a test, of the number `n`.
fn key_of(n: u64) -> Key {
    let mut random = [0; hive_core::id::RANDOM_BYTES];
    random[2..].copy_from_slice(&n.to_be_bytes());
    Key::Session(SessionId::new(Timestamp::MIN, random))
}

/// The screen of the keys of the folded groups: a key added is held, and a key never added is
/// not; the keys added and removed join the sorted array once they are more than 4,096, in one
/// pass and in order, and a key let go of is no longer held while every other stays. The hashes
/// of 10,000 keys take 8 bytes each.
#[test]
fn the_keys_of_the_folded_groups_are_held_as_hashes_of_8_bytes() {
    let hash = |n: u64| Hashes::of(&key_of(n));
    let mut hashes = Hashes::from_hashes((0..2_000).map(hash).collect());
    assert_eq!(hashes.len(), 2_000);
    for n in 2_000..10_000 {
        hashes.add(hash(n));
    }
    assert_eq!(hashes.len(), 10_000, "each key added is held once");
    assert!(
        hashes.added.len() + hashes.removed.len() <= ADDED_AT_MOST,
        "the keys added joined the array: {} wait",
        hashes.added.len()
    );
    assert!(
        hashes.sorted.windows(2).all(|pair| pair[0] <= pair[1]),
        "the array is sorted"
    );
    assert!(
        (0..10_000).all(|n| hashes.holds(hash(n))),
        "every key added is held"
    );
    assert!(
        (10_000..20_000).all(|n| !hashes.holds(hash(n))),
        "no key that was never added is held"
    );
    for n in (0..10_000).step_by(2) {
        hashes.remove(hash(n));
    }
    assert!(
        (0..10_000).all(|n| hashes.holds(hash(n)) == (n % 2 == 1)),
        "the keys let go of are no longer held, and every other is"
    );
    assert_eq!(hashes.len(), 5_000, "half the keys stand");
    let all = Hashes::from_hashes((0..10_000).map(hash).collect());
    assert!(
        all.bytes() <= 10_000 * 8,
        "the hashes of 10,000 keys take {} bytes",
        all.bytes()
    );
}

/// The screen counts the keys of a hash: two keys of one hash, as two texts whose SHA-256 begins
/// alike would give, stand until both go, and the removal of one never hides the other, wherever
/// each stands, in the sorted array or among the keys added since; a hash that no key holds is
/// not held, and a removal of it more changes nothing. A removal moves no part of the array: it
/// waits beside it until the keys that wait join it in one pass.
#[test]
fn a_key_stays_held_when_another_key_of_its_hash_goes() {
    let (shared, other) = (Hashes::of(&key_of(1)), Hashes::of(&key_of(2)));
    let placed = [
        ("both in the array", vec![shared, shared, other], 0),
        ("one in the array, one added", vec![shared, other], 1),
        ("both added", vec![other], 2),
    ];
    for (place, sorted, adds) in placed {
        let mut hashes = Hashes::from_hashes(sorted);
        for _ in 0..adds {
            hashes.add(shared);
        }
        let array = hashes.sorted.clone();
        hashes.remove(shared);
        assert!(
            hashes.holds(shared),
            "{place}: the other key of the hash stands"
        );
        assert_eq!(
            hashes.sorted, array,
            "{place}: a removal moves no part of the array"
        );
        hashes.remove(shared);
        assert!(!hashes.holds(shared), "{place}: no key of the hash stands");
        hashes.remove(shared);
        assert!(
            !hashes.holds(shared) && hashes.holds(other),
            "{place}: a removal of a hash that no key holds changes nothing"
        );
        hashes.add(shared);
        assert!(
            hashes.holds(shared),
            "{place}: a key of the hash stands again"
        );
    }
}

/// (d): a fold says once each line that the jobs of the scheduler say of the groups that folded,
/// and a fold where nothing folds says none.
#[test]
fn a_fold_says_each_line_of_the_scheduler_once() {
    let (_, seed) = logs().pop().expect("the seed");
    let last = latest(&seed.texts);
    let mut bench = Bench::new("fold-said", last);
    std::fs::write(bench.home.folder().join(FILE), "[analysis]\non = true\n")
        .expect("the file of the jobs is written");
    bench.append(&seed.texts);
    let mut hub = bench.hub(true);
    hub.schedule(bench.home.folder(), last, Arc::new(NotJoined));
    let _ = bench.said();
    bench.clock.set(after(last, 2 * DAY_MS));
    fold_all(&mut hub);
    let said = bench.said();
    let lines: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("gives up the run"))
        .collect();
    assert!(
        !lines.is_empty(),
        "the analysis gives up a run that folded: {said}"
    );
    let once: BTreeSet<&str> = lines.iter().copied().collect();
    assert_eq!(once.len(), lines.len(), "each line once: {said}");
    assert!(folded(&hub) > 0, "a group folded");
    fold_all(&mut hub);
    assert!(
        !bench.said().contains("gives up the run"),
        "a fold where nothing folds says nothing"
    );
}

/// What the memory of a hub holds, by what each projection that folds holds: the entries of the
/// tree, of the activity, of the decisions and of the writer's tree, and the length of the state
/// of cost, time and limits as they show it.
fn held(hub: &Hub<SqliteStore>) -> [usize; 7] {
    let followers = hub.projections();
    let shown =
        |state: Option<&dyn core::fmt::Debug>| state.map_or(0, |state| format!("{state:?}").len());
    let writer = hub.viewed.lock().expect("the writer's tree").tree.held();
    [
        tree_of(&followers).held(),
        followers.get::<Activity>().map_or(0, Activity::held),
        followers.get::<Decisions>().map_or(0, Decisions::held),
        writer,
        shown(followers.get::<Cost>().map(|cost| cost as _)),
        shown(followers.get::<Time>().map(|time| time as _)),
        shown(followers.get::<Limits>().map(|limits| limits as _)),
    ]
}

/// The days of the week that the test of memory plays.
const DAYS: u32 = 4;

/// The steps of an hour of the week, at which the test of memory ticks, as a fold is due once an
/// hour.
const HOUR: u32 = 6;

/// What memory holds stays level over the folds of four days of the week at scale 1, played
/// through the hooks of the hub and the writer of the store, as in the daemon, with the tick of
/// the ends every hour: from the third day on, a day adds to each measure of [`held`] no more than
/// a twentieth of what the first day held. At the end of the last day, every route
/// answers from the hub that folded at every hour, from a hub that holds the whole log, and from
/// the hub restarted, alike.
#[test]
fn the_memory_of_a_hub_that_folds_stays_level_over_the_days() {
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-week", start);
    let mut hub = bench.hub(true);
    // The hooks go through the writer of the store, as in the daemon, which syncs apart from them.
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    let mut days: Vec<[usize; 7]> = Vec::new();
    for step in 0..DAYS * DAY {
        for hook in week.step(step) {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            post(&bench, &mut hub, &stamp, &hook.input);
        }
        bench.clock.set(after(
            start,
            i64::from(step + 1) * hive_testkit::nightly::week::STEP_MS,
        ));
        if (step + 1) % HOUR == 0 {
            tick(&mut hub);
        }
        if (step + 1) % DAY == 0 {
            days.push(held(&hub));
        }
    }
    let targets = targets(&mut hub);
    let want = answered(&mut hub, &targets);
    bench.store = Some(running.stop().expect("the writer stops"));
    drop(hub);
    let mut whole = bench.hub(false);
    same(
        &answered(&mut whole, &targets),
        &want,
        "the last day, the whole log",
    );
    bench.back(whole);
    let mut restarted = bench.hub(true);
    same(
        &answered(&mut restarted, &targets),
        &want,
        "the last day, restarted",
    );
    eprintln!("held at the end of each day: {days:?}");
    // From the third day on, a day adds to each measure at most a twentieth of what the first day
    // held: without the fold a day adds about what the first day held.
    let first = days[0];
    for (day, pair) in days.windows(2).enumerate().skip(2) {
        for (measure, ((was, now), first)) in pair[0].iter().zip(pair[1]).zip(first).enumerate() {
            assert!(
                now.saturating_sub(*was) <= first / 20,
                "measure {measure} rose from {was} to {now} on day {}, over a twentieth of {first} of day 1: {days:?}",
                day + 2
            );
        }
    }
}

/// The first day of the week at `scale`, played through the hooks and the writer of the store with
/// the close of the runs on each step and no fold, folded a day later a step at a time: how many
/// groups each step folded, and how long each step held the hub, as `Hub::fold_ended` holds it.
fn a_day_folded_in_steps(scale: u32) -> (Vec<usize>, Vec<std::time::Duration>) {
    let week = Week::at(scale);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-step", start);
    let mut hub = bench.hub(true);
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    let close = |hub: &mut Hub<SqliteStore>| {
        if let Some(waiting) = hub.close_runs() {
            let kept = waiting.kept_now();
            hub.closed(kept);
        }
    };
    for step in 0..DAY {
        for hook in week.step(step) {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            post(&bench, &mut hub, &stamp, &hook.input);
        }
        let at = i64::from(step + 1) * hive_testkit::nightly::week::STEP_MS;
        bench.clock.set(after(start, at));
        close(&mut hub);
    }
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    close(&mut hub);
    let (mut counts, mut holds) = (Vec::new(), Vec::new());
    let most = std::time::Duration::from_secs(3600);
    // The search of the round, which the catch up of the close started with the writer, off the
    // lock of the hub: a step waits for it.
    let search = Arc::clone(&hub.fold.as_ref().expect("the hub folds").search);
    loop {
        let found = matches!(*search.lock().expect("the search"), super::Search::Found(_));
        if found {
            break;
        }
        let waiting = hub.find_ended().or_else(|| hub.fold_ended());
        let waiting = waiting.expect("the search of the round, or the wait for it");
        assert!(waiting.kept_now().0.is_ok(), "the search is kept");
    }
    // The same search of the writer's tree, timed.
    let search = {
        let fold = hub.fold.as_ref().expect("the hub folds");
        let before = fold.folding.before(bench.clock.as_ref());
        let viewed = hub.viewed.lock().expect("the writer's tree");
        let deadline = Deadline::after(most);
        let rests = (viewed.tree.ended(before).iter())
            .filter(|group| super::part_of(&viewed.tree, group).is_none())
            .count();
        let took = most.saturating_sub(deadline.left());
        assert!(rests > 0, "the search finds the rests that ended");
        took
    };
    loop {
        let before = folded(&hub);
        let deadline = Deadline::after(most);
        let waiting = hub.fold_ended();
        holds.push(most.saturating_sub(deadline.left()));
        if let Some(waiting) = waiting {
            assert!(waiting.kept_now().0.is_ok(), "the rows of a step are kept");
        }
        counts.push(folded(&hub) - before);
        if !hub.folds_more() {
            break;
        }
    }
    let left = ended(&hub, after(bench.clock.now(), -DAY_MS));
    bench.store = Some(running.stop().expect("the writer stops"));
    assert_eq!(left, 0, "every group that ended past the hold folded");
    let mut sorted = holds.clone();
    sorted.sort();
    eprintln!(
        "a day at scale {scale} folded {} groups in {} steps, the search of the writer {search:?}, the hold of a step at most {:?} and at the median {:?}: steps of {counts:?}, holding the hub {holds:?}",
        counts.iter().sum::<usize>(),
        counts.len(),
        sorted.last().copied().unwrap_or_default(),
        sorted.get(sorted.len() / 2).copied().unwrap_or_default(),
    );
    (counts, holds)
}

/// A backlog folds a step at a time: the first day of the week at scale 1, folded a day
/// later, folds in steps of at most [`STEP`] groups, each step but the last at least half full, so
/// that a backlog of `n` groups takes `n / STEP` steps rounded up, or one more where a rest and its
/// parts do not fit the end of a step.
#[test]
fn a_backlog_folds_a_step_at_a_time() {
    let (steps, _) = a_day_folded_in_steps(1);
    let total: usize = steps.iter().sum();
    assert!(
        total > STEP,
        "the backlog takes more than a step: {steps:?}"
    );
    assert!(
        steps.iter().all(|n| *n <= STEP),
        "a step folds at most {STEP} groups: {steps:?}"
    );
    let (_, full) = steps.split_last().expect("a step");
    assert!(
        full.iter().all(|n| *n >= STEP / 2),
        "each step but the last is at least half full: {steps:?}"
    );
    assert!(
        (total.div_ceil(STEP)..=total.div_ceil(STEP) + 1).contains(&steps.len()),
        "{total} groups take {} steps: {steps:?}",
        steps.len()
    );
}

/// Posts a hook under its stamp, with the clock of the hub where it stands, as the soak posts the
/// hooks of its week a day and an hour or more after their time.
fn post_at_present(hub: &mut Hub<SqliteStore>, stamp: &Stamp, input: &str) {
    let text = stamp.text();
    let (status, body) = asked(
        hub,
        "POST",
        "/hooks/claude-code",
        &[(STAMP, text.as_str())],
        input.as_bytes(),
    );
    assert_eq!(status, 200, "the hook is taken: {body}");
}

/// What one tick of the ends did, as [`tick_as_the_daemon`] plays it.
#[derive(Debug)]
struct Ticked {
    /// Whether it counted, and so ran the watch of the harnesses and the forget of the takes,
    /// which the bench leaves out (`Hub::tick`).
    counts: bool,
    /// How many groups each of its steps folded.
    steps: Vec<usize>,
    /// The wait before the next tick (`Hub::ticked`).
    wait: std::time::Duration,
    /// What the job of its close asked of the store, where it closed runs and the bench notes it.
    closed: Option<Durability>,
}

impl Ticked {
    /// How many groups the tick folded.
    fn folded(&self) -> usize {
        self.steps.iter().sum()
    }
}

/// How long each call of the hub that a tick makes held it, and how long each job of the writer
/// that a tick hands took to be kept, each by what it is, on the real clock of a measure.
#[derive(Default)]
struct Timed {
    hub: Vec<(&'static str, std::time::Duration)>,
    writer: Vec<(&'static str, std::time::Duration)>,
}

impl Timed {
    /// Calls the hub, timed.
    fn hub<T>(&mut self, what: &'static str, call: impl FnOnce() -> T) -> T {
        let most = std::time::Duration::from_secs(3600);
        let deadline = Deadline::after(most);
        let answer = call();
        self.hub.push((what, most.saturating_sub(deadline.left())));
        answer
    }

    /// Waits for a job of the writer, timed.
    fn writer(&mut self, what: &'static str, waiting: Waiting) -> Kept {
        let most = std::time::Duration::from_secs(3600);
        let deadline = Deadline::after(most);
        let kept = waiting.kept_now();
        self.writer
            .push((what, most.saturating_sub(deadline.left())));
        kept
    }

    /// The longest of each kind of a list, in the order of their names.
    fn longest(
        list: &[(&'static str, std::time::Duration)],
    ) -> BTreeMap<&'static str, std::time::Duration> {
        let mut longest = BTreeMap::new();
        for (what, took) in list {
            let entry = longest.entry(*what).or_insert(*took);
            *entry = (*entry).max(*took);
        }
        longest
    }
}

/// How many groups the fold folded since the tick of the ends began.
fn folded_in_the_tick(hub: &Hub<SqliteStore>) -> usize {
    hub.fold.as_ref().map_or(0, |fold| fold.ticks.folded)
}

/// One tick of the ends as the daemon plays it (`listen.rs`), at the time of the clock, which then
/// moves on by the wait that the tick gives, as the timer of the daemon waits it: the tick begins
/// (`Hub::tick`), the runs that are due close, the groups that ended past the hold fold a step at
/// a time, each step's job kept before the next, and the tick ends (`Hub::ticked`). The parts
/// that the bench holds nothing for, the watch of the harnesses, the quiet sessions, the inbox
/// and the takes, are left out. Each call of the hub and each job of the writer is timed.
fn tick_as_the_daemon(bench: &Bench, hub: &mut Hub<SqliteStore>, timed: &mut Timed) -> Ticked {
    let counts = timed.hub("the begin of the tick", || hub.tick());
    let asked_before = bench.asked.as_ref().map_or(0, |asked| asked.asked().len());
    let mut closed = None;
    if let Some(waiting) = timed.hub("the close", || hub.close_runs()) {
        closed = (bench.asked.as_ref()).and_then(|asked| asked.asked().get(asked_before).copied());
        let kept = timed.writer("the close", waiting);
        timed.hub("the catch up after the close", || hub.closed(kept));
    }
    let mut steps = Vec::new();
    loop {
        let before = folded_in_the_tick(hub);
        let waiting = timed.hub("a step of the fold", || hub.fold_ended());
        let folded = folded_in_the_tick(hub) - before;
        if let Some(waiting) = waiting {
            let what = if folded == 0 {
                "the search"
            } else {
                "the rows of a step"
            };
            let kept = timed.writer(what, waiting);
            assert!(kept.0.is_ok(), "the job of the fold is kept");
        }
        if folded > 0 {
            steps.push(folded);
        }
        if !hub.folds_more() {
            break;
        }
    }
    let wait = timed.hub("the end of the tick", || hub.ticked());
    if let Some(asked) = &bench.asked {
        asked.sync();
    }
    let millis = u64::try_from(wait.as_millis()).expect("a wait in milliseconds");
    bench
        .clock
        .advance(hive_core::time::Duration::from_millis(millis).expect("a length"));
    Ticked {
        counts,
        steps,
        wait,
        closed,
    }
}

/// What [`a_day_posted_between_ticks`] played: each tick, how many groups that ended past the hold
/// stood unfolded after each, and how long each call of the hub and each job of the writer took.
struct Played {
    ticks: Vec<Ticked>,
    standing: Vec<usize>,
    timed: Timed,
    /// The index of the first tick after the last hook.
    after: usize,
}

/// The first day of the week at `scale`, posted through the hooks and the writer of the store as
/// the soak posts it, with the clock of the hub two days and two hours after the start of the
/// week, so that each group is past the hold as it ends, and a tick of the ends as the daemon plays
/// it after the hooks of every `between` steps of the week ([`tick_as_the_daemon`]), and after the
/// last hook until a tick folds no group. Before tick `n`, the clock moves by `shift(n)`
/// milliseconds, back where it is less than 0.
fn a_day_posted_between_ticks(scale: u32, between: u32, shift: impl Fn(usize) -> i64) -> Played {
    let week = Week::at(scale);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-ticks", start);
    let mut hub = bench.hub(true);
    let mut holding = None;
    let running = hub
        .hand_over(|store| {
            let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
            let held = Holding::over(log);
            holding = Some(held.clone());
            Ok((held, running))
        })
        .expect("the writer of the store starts");
    bench.asked = holding;
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    let mut played = Played {
        ticks: Vec::new(),
        standing: Vec::new(),
        timed: Timed::default(),
        after: 0,
    };
    let tick = |bench: &Bench, hub: &mut Hub<SqliteStore>, played: &mut Played| {
        let n = played.ticks.len();
        bench.clock.set(after(bench.clock.now(), shift(n)));
        let ticked = tick_as_the_daemon(bench, hub, &mut played.timed);
        let fold = hub.fold.as_ref().expect("the hub folds");
        let before = fold.folding.before(bench.clock.as_ref());
        played.standing.push(ended(hub, before));
        let folded = ticked.folded();
        played.ticks.push(ticked);
        folded
    };
    for step in 0..DAY {
        for hook in week.step(step) {
            let stamp = Stamp {
                at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                seed: hook.seed,
            };
            post_at_present(&mut hub, &stamp, &hook.input);
        }
        if (step + 1) % between == 0 {
            tick(&bench, &mut hub, &mut played);
        }
    }
    played.after = played.ticks.len();
    for _ in 0..4 {
        if tick(&bench, &mut hub, &mut played) == 0 {
            break;
        }
    }
    bench.store = Some(running.stop().expect("the writer stops"));
    played
}

/// A backlog of many groups past the hold folds in ticks that come back to back until none is
/// left, and then the tick waits a minute: the first day of the week at scale 1 posted as the soak
/// posts it, with a tick after the hooks of each hour of the week. Each tick that folds a group
/// comes again after [`AGAIN_MS`], each that folds none after a minute, no group that ended past
/// the hold stands unfolded after a tick, and the ticks after the last hook end with one that
/// folds none and waits a minute.
#[test]
fn a_backlog_folds_in_ticks_back_to_back_until_none_is_left() {
    let played = a_day_posted_between_ticks(1, 6, |_| 0);
    let again = std::time::Duration::from_millis(AGAIN_MS);
    let ticks = &played.ticks;
    let shown: Vec<(usize, u128)> = (ticks.iter())
        .map(|ticked| (ticked.folded(), ticked.wait.as_millis()))
        .collect();
    for (n, ticked) in ticks.iter().enumerate() {
        let want = if ticked.folded() > 0 {
            again
        } else {
            CLOSE_EVERY
        };
        assert_eq!(
            ticked.wait,
            want,
            "tick {n} folded {} groups and waits {want:?}: {shown:?}",
            ticked.folded()
        );
    }
    assert!(
        played.standing.iter().all(|standing| *standing == 0),
        "no group that ended past the hold stands unfolded after a tick: {:?}",
        played.standing
    );
    let back_to_back = (ticks[..played.after].iter())
        .filter(|ticked| ticked.wait == again)
        .count();
    assert!(
        back_to_back * 2 > played.after,
        "most ticks of the posting fold and come back to back: {shown:?}"
    );
    let (last, rest) = ticks[played.after..]
        .split_last()
        .expect("a tick after the last hook");
    assert_eq!(
        (last.folded(), last.wait),
        (0, CLOSE_EVERY),
        "the last tick folds none and waits a minute: {shown:?}"
    );
    assert!(
        rest.len() <= 1 && rest.iter().all(|ticked| ticked.folded() > 0),
        "the ticks after the last hook fold the rest, and then none: {shown:?}"
    );
    let total: usize = ticks.iter().map(Ticked::folded).sum();
    assert!(total > STEP, "the day folds many groups: {total}");
}

/// A tick that folds nothing waits a minute, and counts: the ticks of a hub with a session that
/// ended within the hold, and of a hub that does not fold. Once the hold passed, the tick that
/// folds the session comes again after [`AGAIN_MS`], and the tick after it folds none and waits
/// a minute.
#[test]
fn a_tick_that_folds_nothing_waits_a_minute() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-tick-none", first.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let ended_at = bench.clock.now();
    let mut timed = Timed::default();
    for hours in [0, 2, 23] {
        bench.clock.set(after(ended_at, hours * 3_600_000));
        let ticked = tick_as_the_daemon(&bench, &mut hub, &mut timed);
        assert_eq!(
            (ticked.folded(), ticked.counts, ticked.wait),
            (0, true, CLOSE_EVERY),
            "a tick {hours} hours after the end folds nothing, counts and waits a minute"
        );
    }
    bench.clock.set(after(ended_at, 2 * DAY_MS));
    let folds = tick_as_the_daemon(&bench, &mut hub, &mut timed);
    let none = tick_as_the_daemon(&bench, &mut hub, &mut timed);
    let after_it = tick_as_the_daemon(&bench, &mut hub, &mut timed);
    let shown = |ticked: &Ticked| (ticked.folded() > 0, ticked.counts, ticked.wait);
    let again = std::time::Duration::from_millis(AGAIN_MS);
    assert_eq!(
        [shown(&folds), shown(&none), shown(&after_it)],
        [
            (true, true, again),
            (false, false, CLOSE_EVERY),
            (false, true, CLOSE_EVERY)
        ],
        "the tick that folds comes again soon, and the one after it folds none and waits a minute"
    );
    bench.back(hub);
    let mut whole = bench.hub(false);
    for _ in 0..3 {
        assert!(whole.tick(), "each tick of a hub that does not fold counts");
        assert_eq!(whole.ticked(), CLOSE_EVERY, "and waits a minute");
    }
}

/// The ticks that come back to back keep to their bounds: none comes at once, each of their holds
/// of the hub folds a step of at most [`STEP`] groups, and the two parts that count the ticks run
/// about once a minute. The first tick counts, and then a tick counts where the waits since the
/// last that counted add to a minute, and only there, whatever the clock of the hub does. The
/// close of a tick that counts asks for a sync of the store, and that of a tick back to back that
/// does not count only that it be written. Played over the first day of the week at scale 1 with
/// a tick after each step of the week, the clock of the hub moved back an hour before one tick,
/// and a minute on before every seventh, as a long tick or a step of the clock moves it, which
/// brings no tick that counts sooner: the two looks of the watch of the harnesses stay a minute
/// of waits apart.
#[test]
fn back_to_back_ticks_keep_to_their_bounds() {
    const BACK: usize = 20;
    // Every seventh tick, from the third, comes after a step of the clock of a minute forward.
    let stepped = |n: usize| n % 7 == 3;
    let played = a_day_posted_between_ticks(1, 1, |n| match n {
        BACK => -3_600_000,
        n if stepped(n) => 61_000,
        _ => 0,
    });
    let ticks = &played.ticks;
    let minute = CLOSE_EVERY;
    let shown: Vec<(usize, bool, u128)> = (ticks.iter())
        .map(|ticked| (ticked.folded(), ticked.counts, ticked.wait.as_millis()))
        .collect();
    assert!(
        ticks[..played.after]
            .iter()
            .filter(|ticked| ticked.folded() > 0)
            .count()
            > 2 * 60_000 / usize::try_from(AGAIN_MS).expect("a wait"),
        "the ticks of the posting come back to back for more than two minutes: {shown:?}"
    );
    for (n, ticked) in ticks.iter().enumerate() {
        assert!(
            ticked.wait >= std::time::Duration::from_secs(1),
            "tick {n} waits a second or more: {shown:?}"
        );
        assert!(
            ticked.steps.iter().all(|step| *step <= STEP),
            "each step of tick {n} folds at most {STEP} groups: {:?}",
            ticked.steps
        );
    }
    assert!(ticks[0].counts, "the first tick counts: {shown:?}");
    let mut waited = std::time::Duration::ZERO;
    let mut stepped_early = 0;
    for (n, ticked) in ticks.iter().enumerate().skip(1) {
        waited += ticks[n - 1].wait;
        assert_eq!(
            ticked.counts,
            waited >= minute,
            "tick {n} counts where the waits since the last that counted add to a minute, and only there, after {waited:?}: {shown:?}"
        );
        if stepped(n) && waited < minute {
            stepped_early += 1;
        }
        if ticked.counts {
            waited = std::time::Duration::ZERO;
        }
    }
    assert!(
        stepped_early > 0,
        "a step of the clock forward came within a minute of waits of a tick that counted: {shown:?}"
    );
    let closes: Vec<(bool, Durability)> = (ticks.iter())
        .filter_map(|ticked| ticked.closed.map(|asked| (ticked.counts, asked)))
        .collect();
    for (counts, asked) in &closes {
        let want = if *counts {
            Durability::Synced
        } else {
            Durability::Written
        };
        assert_eq!(
            *asked, want,
            "the close of a tick that counts asks for a sync, and of one back to back only to be written: {closes:?}"
        );
    }
    assert!(
        closes.iter().any(|(counts, _)| !counts),
        "a tick back to back closed runs: {closes:?}"
    );
    let counted = ticks[..played.after]
        .iter()
        .filter(|ticked| ticked.counts)
        .count();
    assert!(
        counted >= 3,
        "a run of ticks back to back counts about once a minute: {counted} of {shown:?}"
    );
}

/// How many groups wait in memory for the writer of a hub, and how many units of them the budget
/// of a job left to the next step.
fn waiting_for_the_writer(hub: &Hub<SqliteStore>) -> (usize, usize) {
    let fold = hub.fold.as_ref().expect("the hub folds");
    let held = fold.joined.held();
    let rows = held.rows.folded().expect("the rows that wait read").len();
    (rows, held.left.len())
}

/// A hook waits behind a step of the fold no longer than its budget: the writer's job of each step
/// keeps to [`WRITE_MS`] on the clock of the hub and one unit of rows past it, a rest with the
/// parts of its group. The first day of the week at scale 1 is posted as the soak posts it, the
/// hooks of four hours of the week before each tick of the ends, and a hook between every two
/// steps of the fold, over rows whose write takes 4 ms of the clock of the hub for each group, so
/// that a step of [`STEP`] groups would hold the writer 128 ms. Each job of a step holds the
/// writer within the budget of a hook, 50 ms, and some leave units to the next steps; every
/// session that leaves memory is read from the rows, those that wait for the writer or those of
/// the store, after every step; no group leaves memory while units wait; and in the end every
/// group that ended past the hold folded, its rows written once, and nothing waits for the writer.
#[test]
fn a_hook_waits_behind_a_step_of_the_fold_no_longer_than_its_budget() {
    hooks_between_the_steps_of_a_fold(24);
}

/// The units of rows that the budget of a job leaves go before the groups that the round has
/// still to take: the day of [`a_hook_waits_behind_a_step_of_the_fold_no_longer_than_its_budget`]
/// with the hooks of sixteen hours of the week before each tick, so that a tick folds several
/// steps, and units wait while the round has groups left. No group leaves memory while they wait.
#[test]
fn the_units_that_a_job_leaves_go_before_the_groups_left_to_the_round() {
    let contested = hooks_between_the_steps_of_a_fold(96);
    assert!(
        contested > 0,
        "units waited for the writer while the round had groups left to take"
    );
}

/// The day of [`a_hook_waits_behind_a_step_of_the_fold_no_longer_than_its_budget`], with the hooks
/// of `steps_a_tick` steps of the week before each tick. Gives how many steps found units of rows
/// waiting while the round had groups left to take.
fn hooks_between_the_steps_of_a_fold(steps_a_tick: u32) -> usize {
    const COST_MS: u64 = 4;
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-paced", start);
    let read = Box::new(
        bench
            .store
            .as_ref()
            .expect("the bench holds its store")
            .reader(),
    );
    let mut hub = bench.hub_by(unfolds_not, read);
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    PACE.set(Some(Pace::of(&bench.clock, COST_MS)));
    let mut steps: VecDeque<VecDeque<(Stamp, String)>> = (0..DAY.div_ceil(steps_a_tick))
        .map(|tick| {
            (tick * steps_a_tick..DAY.min((tick + 1) * steps_a_tick))
                .flat_map(|step| week.step(step))
                .map(|hook| {
                    let stamp = Stamp {
                        at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
                        seed: hook.seed,
                    };
                    (stamp, hook.input)
                })
                .collect()
        })
        .collect();
    let budget = u64::try_from(STEP_MS).expect("a budget");
    let (mut jobs, mut leaving, mut between, mut contested) = (Vec::new(), 0, 0, 0);
    let mut ticks = 0;
    loop {
        ticks += 1;
        assert!(ticks <= 4 * DAY, "the day folds within its ticks");
        let mut hooks = steps.pop_front().unwrap_or_default();
        while let Some((stamp, input)) = hooks.pop_front() {
            post_at_present(&mut hub, &stamp, &input);
        }
        hub.tick();
        if let Some(waiting) = hub.close_runs() {
            let kept = waiting.kept_now();
            hub.closed(kept);
        }
        let mut folded = 0;
        loop {
            let (_, units_before) = waiting_for_the_writer(&hub);
            if units_before > 0 && hub.fold.as_ref().expect("the hub folds").more {
                contested += 1;
            }
            let before_sessions = sessions_of(tree_of(&hub.projections()));
            let (before, was) = (bench.clock.now(), folded_in_the_tick(&hub));
            if let Some(waiting) = hub.fold_ended() {
                assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
            }
            let spent = u64::from(bench.clock.now().since(before).expect("the clock moves on"));
            let gone = folded_in_the_tick(&hub) - was;
            folded += gone;
            jobs.push(spent);
            assert!(
                units_before == 0 || gone == 0,
                "no group leaves memory while units of rows wait for the writer"
            );
            let (_, units_after) = waiting_for_the_writer(&hub);
            if units_after > 0 {
                leaving += 1;
            }
            let fold = hub.fold.as_ref().expect("the hub folds");
            let stands = sessions_of(tree_of(&hub.projections()));
            for session in before_sessions.iter().filter(|s| !stands.contains(s)) {
                let found = fold
                    .joined
                    .found(&Key::Session(*session))
                    .expect("the rows read");
                assert!(
                    !found.is_empty(),
                    "a session that left memory is read from the rows, after step {} of tick {ticks}",
                    jobs.len()
                );
            }
            // A hook between two steps, as the hooks of the harnesses come while a fold runs.
            if let Some(next) = steps.front_mut()
                && let Some((stamp, input)) = next.pop_front()
            {
                post_at_present(&mut hub, &stamp, &input);
                between += 1;
            }
            if !hub.folds_more() {
                break;
            }
        }
        let wait = hub.ticked();
        let millis = i64::try_from(wait.as_millis()).expect("a wait in milliseconds");
        bench.clock.set(after(bench.clock.now(), millis));
        if steps.is_empty() && folded == 0 {
            break;
        }
    }
    let pace = PACE.take().expect("the pace of the test");
    let longest = jobs.iter().max().copied().unwrap_or_default();
    assert!(
        longest <= budget,
        "a job of a step held the writer {longest} ms, past the budget of a hook of {budget} ms, which a hook behind it waits for: WRITE_MS in crates/hive/src/daemon/hub/fold.rs, {jobs:?}"
    );
    assert!(
        leaving > 0 && jobs.iter().any(|spent| *spent >= WRITE_MS),
        "the budget left units to the next steps: {leaving} jobs, {jobs:?}"
    );
    assert!(between > 0, "hooks came between the steps");
    let before = after(bench.clock.now(), -DAY_MS);
    assert_eq!(
        ended(&hub, before),
        0,
        "every group that ended past the hold folded"
    );
    assert_eq!(
        waiting_for_the_writer(&hub),
        (0, 0),
        "nothing waits for the writer"
    );
    assert_eq!(
        folded(&hub),
        pace.written.len(),
        "the rows of each group that folded are in the store"
    );
    assert!(
        pace.written.values().all(|times| *times == 1),
        "the rows of each group are written once: {:?}",
        pace.written.values().filter(|times| **times > 1).count()
    );
    contested
}

/// ep-7, a rest with its parts that ended past the hold, folded out of memory by a hub whose store
/// refuses its rows once, so that they wait to be handed again: gives the bench, the hub, the
/// sessions of the group and a reader of the rows of the store.
fn ep_7_refused_once(
    name: &str,
) -> (
    Bench,
    Hub<SqliteStore>,
    Vec<SessionId>,
    Box<dyn FoldedRead + Send + Sync>,
) {
    let (_, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("ep-7"))
        .expect("the log ep-7");
    let (ends, more) = ends_of(&log.texts, 0);
    log.texts.extend(more);
    let mut bench = Bench::new(name, after(ends, 2 * DAY_MS));
    bench.append(&log.texts);
    let (read, store) = (bench.store_reader(), bench.store_reader());
    let mut hub = bench.hub_by(unfolds_not, read);
    let sessions = sessions_of(tree_of(&hub.projections()));
    assert!(sessions.len() > 1, "ep-7 has parts");
    FOLDS_NOT.set(true);
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    fold_all(&mut hub);
    FOLDS_NOT.set(false);
    assert!(
        sessions_of(tree_of(&hub.projections())).is_empty(),
        "the group left memory"
    );
    (bench, hub, sessions, store)
}

/// The runs of the groups whose rows wait to be handed again, unit by unit.
fn runs_handed_again(hub: &Hub<SqliteStore>) -> Vec<Vec<RunId>> {
    let fold = hub.fold.as_ref().expect("the hub folds");
    let held = fold.joined.held();
    (held.again.iter())
        .map(|unit| unit.iter().map(|folded| folded.group.run).collect())
        .collect()
}

/// Folds until no rows wait to be handed again and the round is done, and gives the runs whose rows
/// each job wrote, in their order, as [`PACE`] records them.
fn written_by_job(hub: &mut Hub<SqliteStore>) -> Vec<Vec<RunId>> {
    let mut jobs = Vec::new();
    for _ in 0..20 {
        let before = PACE.with_borrow(|pace| pace.as_ref().expect("the pace").order.len());
        if let Some(waiting) = hub.fold_ended() {
            assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
        }
        let wrote =
            PACE.with_borrow(|pace| pace.as_ref().expect("the pace").order[before..].to_vec());
        if !wrote.is_empty() {
            jobs.push(wrote);
        }
        if runs_handed_again(hub).is_empty() && !hub.folds_more() {
            return jobs;
        }
    }
    panic!("the rows handed again are written within 20 jobs: {jobs:?}");
}

/// That the writer's tree holds none of `sessions`: its view forgot each group whose rows it wrote.
fn the_writer_forgot(hub: &Hub<SqliteStore>, sessions: &[SessionId]) {
    let writer = hub.viewed.lock().expect("the writer's tree");
    let held: Vec<&SessionId> = (sessions.iter())
        .filter(|session| writer.tree.holds(&Key::Session(**session)))
        .collect();
    assert!(
        held.is_empty(),
        "the writer's tree holds {} of the {} sessions of the group after its rows were written: the ended of write_rows in crates/hive/src/daemon/hub/fold.rs",
        held.len(),
        sessions.len()
    );
}

/// A rest and its parts whose write the store did not take are handed again as one unit, and
/// written in one job however long their rows take: ep-7, a rest with its parts, folds while the
/// store refuses its rows, which are then written at 30 ms of the clock of the hub a group, past
/// the budget of a job ([`WRITE_MS`]) at the first. One job writes them all, once, in their order,
/// and the writer's tree holds none of the sessions of the group after it.
#[test]
fn a_rest_and_its_parts_handed_again_are_written_in_one_job() {
    let (bench, mut hub, sessions, _) = ep_7_refused_once("fold-again-whole");
    let again = runs_handed_again(&hub);
    assert_eq!(
        again.len(),
        1,
        "the rest and its parts wait as one unit: Joined::settled in crates/hive/src/daemon/hub/fold.rs, {again:?}"
    );
    assert!(again[0].len() > 1, "a rest with its parts");
    PACE.set(Some(Pace::of(&bench.clock, 30)));
    let jobs = written_by_job(&mut hub);
    let pace = PACE.take().expect("the pace");
    assert_eq!(
        jobs, again,
        "one job writes the rest and its parts, in their order"
    );
    assert!(
        pace.written.values().all(|times| *times == 1),
        "each group is written once"
    );
    the_writer_forgot(&hub, &sessions);
}

/// A unit is in the store whole or not at all: ep-7 waits to be handed again after one refusal,
/// and the store then refuses the rows of a part in the middle of its unit. The job takes back the
/// rows of the parts that it wrote before it, so that the store holds no group of the unit, says
/// the refusal once, and the whole unit waits as one; once the store takes the rows, one job
/// writes the unit, each group once, and the writer's tree holds none of the sessions of the
/// group.
#[test]
fn a_unit_whose_rows_are_refused_leaves_none_of_it_in_the_store() {
    let (bench, mut hub, sessions, store) = ep_7_refused_once("fold-refused-part");
    let unit = runs_handed_again(&hub).remove(0);
    let middle = unit.len() / 2;
    assert!(middle > 0, "parts come before the refused one");
    let _ = bench.said();
    REFUSED.set(Some(unit[middle]));
    if let Some(waiting) = hub.fold_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
    }
    REFUSED.set(None);
    let stored: Vec<RunId> = (unit.iter().copied())
        .filter(|run| matches!(store.group(*run), Ok(Some(_))))
        .collect();
    assert!(
        stored.is_empty(),
        "the store holds no group of a unit whose rows it refused, {} of {}: write_rows in crates/hive/src/daemon/hub/fold.rs",
        stored.len(),
        unit.len()
    );
    assert_eq!(
        runs_handed_again(&hub),
        vec![unit.clone()],
        "the whole unit waits as one"
    );
    let said = bench.said();
    assert_eq!(
        said.matches("the store refused the rows of the group")
            .count(),
        1,
        "the refusal is said once for the unit: {said}"
    );
    PACE.set(Some(Pace::of(&bench.clock, 1)));
    let jobs = written_by_job(&mut hub);
    let pace = PACE.take().expect("the pace");
    assert_eq!(jobs, vec![unit.clone()], "one job writes the unit");
    assert!(
        pace.written.values().all(|times| *times == 1),
        "each group is written once"
    );
    assert!(
        unit.iter()
            .all(|run| matches!(store.group(*run), Ok(Some(_)))),
        "the store holds every group of the unit"
    );
    the_writer_forgot(&hub, &sessions);
}

/// A start after a refused rest answers as the whole log: ep-7 waits to be handed again after one
/// refusal, the store then refuses the rows of its rest, which comes last in its unit, and the hub
/// stops before the rows land, so that what waited in memory is gone. The start takes the log, and
/// its answers, and those after its fold, are those of a hub that folded nothing, as they are
/// while the first hub ran: no part of the group stood in the store without its rest.
#[test]
fn a_start_after_a_refused_rest_answers_as_the_whole_log() {
    let (_, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("ep-7"))
        .expect("the log ep-7");
    let (ends, more) = ends_of(&log.texts, 0);
    log.texts.extend(more);
    let mut bench = Bench::new("fold-refused-rest", after(ends, 2 * DAY_MS));
    bench.append(&log.texts);
    let mut whole = bench.hub(false);
    let targets = targets(&mut whole);
    let want = answered(&mut whole, &targets);
    bench.back(whole);
    let read = Box::new(
        (bench.store.as_ref())
            .expect("the bench holds its store")
            .reader(),
    );
    let mut hub = bench.hub_by(unfolds_not, read);
    let rest = {
        let followers = hub.projections();
        let tree = tree_of(&followers);
        (tree.runs().into_iter())
            .max_by_key(|run| tree.agents(run.id).len())
            .expect("a run")
            .id
    };
    FOLDS_NOT.set(true);
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    fold_all(&mut hub);
    FOLDS_NOT.set(false);
    REFUSED.set(Some(rest));
    if let Some(waiting) = hub.fold_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
    }
    REFUSED.set(None);
    same(&answered(&mut hub, &targets), &want, "the hub that runs");
    bench.back(hub);
    let mut started = bench.hub(true);
    same(
        &answered(&mut started, &targets),
        &want,
        "the start after the stop: write_rows in crates/hive/src/daemon/hub/fold.rs",
    );
    fold_all(&mut started);
    same(
        &answered(&mut started, &targets),
        &want,
        "the start after its fold",
    );
}

/// The writes to hand again go before the groups of a new step: the first step of a day at scale 1
/// folds while the store refuses its rows, which wait to be handed again, and the round has groups
/// left. Once the store takes rows, at 4 ms of the clock of the hub a group, the next job writes
/// what waits before any group of the next step, within its budget ([`WRITE_MS`]).
#[test]
fn the_writes_handed_again_go_before_a_new_step() {
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-again-first", start);
    let read = Box::new(
        (bench.store.as_ref())
            .expect("the bench holds its store")
            .reader(),
    );
    let mut hub = bench.hub_by(unfolds_not, read);
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    for hook in (0..DAY).flat_map(|step| week.step(step)) {
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
            seed: hook.seed,
        };
        post_at_present(&mut hub, &stamp, &hook.input);
    }
    hub.tick();
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    FOLDS_NOT.set(true);
    if let Some(waiting) = hub.fold_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
    }
    FOLDS_NOT.set(false);
    let again: BTreeSet<RunId> = runs_handed_again(&hub).into_iter().flatten().collect();
    assert!(
        again.len() > 1 && hub.fold.as_ref().expect("the hub folds").more,
        "a step's rows wait to be handed again, and the round has groups left"
    );
    PACE.set(Some(Pace::of(&bench.clock, 4)));
    if let Some(waiting) = hub.fold_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
    }
    let pace = PACE.take().expect("the pace");
    assert!(!pace.order.is_empty(), "the job writes");
    assert!(
        pace.order.iter().all(|run| again.contains(run)),
        "the job writes what waits to be handed again before any group of a new step: fold_ended in crates/hive/src/daemon/hub/fold.rs"
    );
}

/// A fold that fails keeps no cadence of two seconds: a tick counts the groups that left memory
/// alone, and not those that it tried or handed again. A session of the week, past the hold: while
/// the answers of its group fail, it stands, and every tick folds none and waits a minute; while
/// the store refuses its rows, the tick that folds it out of memory comes again after
/// [`AGAIN_MS`], and the ticks that hand its rows again fold none and wait a minute, the rows
/// waiting in memory; once the store takes them, they are written, and the tick still waits a
/// minute.
#[test]
fn a_fold_that_fails_keeps_the_tick_to_a_minute() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-fails", first.at);
    let read = Box::new(
        bench
            .store
            .as_ref()
            .expect("the bench holds its store")
            .reader(),
    );
    let mut hub = bench.hub_by(unfolds_not, read);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    // The close of its run, so that its group ended, after which the hub folds as a batch, while
    // the answers of its group fail.
    ANSWERS_FAIL.set(true);
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    let mut timed = Timed::default();
    let mut ticks = |hub: &mut Hub<SqliteStore>, n: usize| -> Vec<(bool, std::time::Duration)> {
        (0..n)
            .map(|_| {
                let ticked = tick_as_the_daemon(&bench, hub, &mut timed);
                (ticked.folded() > 0, ticked.wait)
            })
            .collect()
    };
    let (again, minute) = (std::time::Duration::from_millis(AGAIN_MS), CLOSE_EVERY);
    let standing = |hub: &Hub<SqliteStore>| {
        let fold = hub.fold.as_ref().expect("the hub folds");
        ended(hub, fold.folding.before(bench.clock.as_ref()))
    };
    let stood = standing(&hub);
    assert!(stood > 0, "a group ended past the hold");
    let failing = ticks(&mut hub, 3);
    ANSWERS_FAIL.set(false);
    assert_eq!(
        failing,
        vec![(false, minute); 3],
        "a group whose answers fail folds at no tick, and each waits a minute: Hub::fold_ended counts the groups folded alone"
    );
    assert_eq!(standing(&hub), stood, "and it stands");
    FOLDS_NOT.set(true);
    let refused = ticks(&mut hub, 3);
    let (rows, _) = waiting_for_the_writer(&hub);
    FOLDS_NOT.set(false);
    assert_eq!(
        refused,
        vec![(true, again), (false, minute), (false, minute)],
        "the tick that folds a group out of memory comes again soon, and the ticks that hand its refused rows again wait a minute: Hub::fold_ended counts the groups folded alone"
    );
    assert_eq!(standing(&hub), 0, "the group left memory");
    assert!(rows > 0, "and its rows wait for the writer");
    let taken = ticks(&mut hub, 1);
    assert_eq!(
        taken,
        vec![(false, minute)],
        "the tick whose job writes them folds no group out of memory and waits a minute"
    );
    assert_eq!(
        waiting_for_the_writer(&hub),
        (0, 0),
        "the store took the rows"
    );
    assert!(folded(&hub) > 0, "which it holds");
}

/// The processes of the harnesses of a test: each runs until `gone` is set, and then none does.
struct Harnesses(Arc<AtomicBool>);

impl Processes for Harnesses {
    fn process(&self, id: u32) -> Seen {
        if self.0.load(Ordering::SeqCst) {
            Seen::Gone
        } else {
            Seen::Runs(Process { id, made: 1 })
        }
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// The tick of the daemon (`listen.rs`, [`tick_of_the_ends`]) runs the watch of the harnesses and
/// the forget of the takes only on a tick that counts (`Hub::tick`). A hub that folds holds a
/// session whose harness the watch holds, and a session of the week past the hold. The first tick
/// counts: its watch finds the harness gone and ends nothing yet, its takes count a tick, and it
/// folds the session of the week and comes again after [`AGAIN_MS`]. The second comes back to back
/// and does not count: no look of the watch ends the session, and the takes count no tick. The
/// third, after a minute of waits, counts: the second look of the watch ends the session `lost`,
/// and the takes count their second tick.
#[test]
fn the_tick_of_the_daemon_watches_and_forgets_only_where_it_counts() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-tick-wiring", first.at);
    let mut hub = bench.hub(true);
    let gone = Arc::new(AtomicBool::new(false));
    hub.watch_with(Arc::new(Harnesses(Arc::clone(&gone))));
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    let watched = r#"{"hook_event_name":"SessionStart","session_id":"watched","cwd":"/work/shop","source":"startup"}"#;
    let (status, body) = asked(
        &mut hub,
        "POST",
        "/hooks/claude-code",
        &[(HARNESS_PROCESS, "41")],
        watched.as_bytes(),
    );
    assert_eq!(status, 200, "the hook is taken: {body}");
    assert_eq!(hub.watched().len(), 1, "the watch holds its session");
    gone.store(true, Ordering::SeqCst);
    let hub = Arc::new(Mutex::new(hub));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let lost = |hub: &Arc<Mutex<Hub<SqliteStore>>>| -> usize {
        let hub = hub.lock().expect("the hub");
        (texts(&hub).iter())
            .filter_map(|text| serde_json::from_str::<Value>(text).ok())
            .filter(|event| {
                event["kind"] == "session.ended" && event["data"]["cause"]["kind"] == "lost"
            })
            .count()
    };
    let takes = |hub: &Arc<Mutex<Hub<SqliteStore>>>| {
        let taken = hub.lock().expect("the hub").takes();
        taken.lock().expect("the takes").ticks()
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        let wait = runtime.block_on(tick_of_the_ends(&hub));
        seen.push((wait, lost(&hub), takes(&hub)));
        let millis = i64::try_from(wait.as_millis()).expect("a wait in milliseconds");
        bench.clock.set(after(bench.clock.now(), millis));
    }
    let again = std::time::Duration::from_millis(AGAIN_MS);
    assert_eq!(
        seen,
        vec![(again, 0, 1), (CLOSE_EVERY, 0, 1), (CLOSE_EVERY, 1, 2)],
        "the watch and the forget of the takes run on the first and the third tick alone: tick_of_the_ends in crates/hive/src/daemon/listen.rs (wait, ends lost, ticks of the takes)"
    );
    let hub = Arc::into_inner(hub).expect("the test holds the hub alone");
    bench.back(hub.into_inner().expect("the hub"));
}

/// A receiver of telemetry of a test, which reads a body as the texts of events, one a line, as a
/// reader of telemetry gives the events of a session that it names.
struct Replays;

impl Receiver for Replays {
    fn harness(&self) -> &str {
        "claude-code"
    }

    fn takes(&self, _: Signal, _: &str) -> Result<(), NotReceived> {
        Ok(())
    }

    fn parts(&self, body: &[u8], _: usize) -> Vec<Vec<u8>> {
        vec![body.to_vec()]
    }

    fn receive(&self, body: &[u8], _: &Cx<'_>) -> Result<Received, NotReceived> {
        let body = core::str::from_utf8(body).map_err(|why| NotReceived::Body(why.to_string()))?;
        let events = (body.lines())
            .map(|text| {
                let raw =
                    serde_json::from_str(text).map_err(|why| NotReceived::Body(why.to_string()))?;
                match ReadEvent::from_text(raw) {
                    Ok(ReadEvent::Read(event)) => Ok(*event),
                    _ => Err(NotReceived::Body("not an event of this build".to_owned())),
                }
            })
            .collect::<Result<Vec<Event>, NotReceived>>()?;
        Ok(Received {
            observed: {
                let mut observed = Observed::default();
                observed.events = events;
                observed
            },
            said: Vec::new(),
            said_once: Vec::new(),
        })
    }
}

/// How a late event of a session comes to the hub ([`a_late_event_writes_no_second_start`]).
#[derive(Clone, Copy, Debug)]
enum Late {
    /// As telemetry, through the job of telemetry, which takes events with the writer's tree.
    Telemetry,
    /// As a part writes, through the writer of the store.
    Part,
    /// As the importer of transcripts hands a transcript of the session (`Hub::hand`), which the
    /// adapter observes with the writer's tree.
    Import,
}

/// The recorded transcript of the kit, as the transcript of the session of the harness id `named`.
fn transcript_of(named: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join("transcripts")
        .join("first-session")
        .join("transcript.jsonl");
    let recorded = std::fs::read_to_string(path).expect("the recorded transcript reads");
    let first: Value = serde_json::from_str(recorded.lines().next().expect("a first line"))
        .expect("the first line is JSON");
    let id = first["sessionId"]
        .as_str()
        .expect("the line names its session");
    recorded.replace(id, named).into_bytes()
}

/// One door back: a late event of a session that folded, written by telemetry or by a part,
/// brings its group back before it is taken, so that the log takes what a hub that never folded
/// takes of it, with no second start of the run, and every answer is the same. The job of a hook
/// is (c), [`a_late_hook_of_a_folded_session_is_taken_as_though_nothing_folded`].
fn a_late_event_writes_no_second_start(late: Late) {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let (mut logs, mut answers) = (Vec::new(), Vec::new());
    let mut targets = Vec::new();
    for folds in [false, true] {
        let mut bench = Bench::new("fold-door", first.at);
        let mut hub = bench.hub(folds);
        hub.receiving(Arc::new(Replays));
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let ended_at = bench.clock.now();
        bench.clock.set(after(ended_at, 2 * DAY_MS));
        tick(&mut hub);
        if folds {
            assert!(folded(&hub) > 0, "{late:?}: the session folded");
        }
        let turn = (texts(&hub).into_iter().rev())
            .find(|text| text.contains("\"kind\":\"turn.started\""))
            .expect("a turn of the session");
        let mut event: Value = serde_json::from_str(&turn).expect("an event");
        event["id"] = Value::String("01b90000-0000-7000-8ffe-000000000001".to_owned());
        let text = event.to_string();
        match late {
            Late::Telemetry => {
                let (status, body) = asked(
                    &mut hub,
                    "POST",
                    "/telemetry/claude-code/v1/logs",
                    &[("Content-Type", "application/json")],
                    text.as_bytes(),
                );
                assert!(
                    status < 300,
                    "{late:?}: the telemetry is taken: {status} {body}"
                );
            }
            Late::Part => {
                let waiting = hub
                    .write(Box::new(move |writing| {
                        writing.writer().append(vec![text]).map(drop)
                    }))
                    .expect("the job of the part is taken");
                hub.written(waiting.kept_now())
                    .expect("the part's write is kept");
            }
            Late::Import => {
                let hook: Value = serde_json::from_str(&hooks[0].1).expect("a hook");
                let named = hook["session_id"]
                    .as_str()
                    .expect("the harness id of the session");
                let handing = Handing {
                    harness: "claude-code".to_owned(),
                    source: Source::TranscriptImport,
                    bytes: transcript_of(named),
                    file: None,
                    resume: None,
                    adding: Box::new(|_| Ok(Vec::new())),
                };
                let reading = hub.doors().read(&handing.bytes);
                let (waiting, _) = hub.hand(handing, reading).expect("the import is taken");
                hub.written(waiting.kept_now()).expect("the import is kept");
            }
        }
        if folds {
            let sessions = sessions_of(tree_of(&hub.projections()));
            assert!(!sessions.is_empty(), "{late:?}: the group stands again");
        }
        let (kept, rebuilt) = unended_of(&hub);
        assert_eq!(
            kept, rebuilt,
            "{late:?}: the sessions with no end, after the late event"
        );
        if targets.is_empty() {
            targets = self::targets(&mut hub);
        }
        answers.push(answered(&mut hub, &targets));
        logs.push(texts(&hub));
    }
    let starts = |log: &[String]| {
        (log.iter())
            .filter(|text| text.contains("\"kind\":\"run.started\""))
            .count()
    };
    assert_eq!(
        starts(&logs[1]),
        starts(&logs[0]),
        "{late:?}: no second start"
    );
    // An import has no stamp, so its take draws the ids of its events from the daemon's source
    // of randomness, and the door that observes it again draws others: the log and the answers
    // are the same once each id of the second is read as the id at its place in the first, and
    // with no cursor, which reads the ids.
    let drawn: BTreeMap<String, String> = if matches!(late, Late::Import) {
        let id = |text: &String| {
            let event: Value = serde_json::from_str(text).expect("an event");
            event["id"].as_str().expect("an id").to_owned()
        };
        (logs[1].iter().map(id))
            .zip(logs[0].iter().map(id))
            .collect()
    } else {
        BTreeMap::new()
    };
    let none = BTreeMap::new();
    let read = |value: &mut Value, second: bool| {
        let drawn = if second { &drawn } else { &none };
        scrubbed(value, drawn, !drawn.is_empty());
    };
    let log = |log: &[String], second: bool| -> Vec<Value> {
        (log.iter())
            .map(|text| {
                let mut event = serde_json::from_str(text).expect("an event");
                read(&mut event, second);
                event
            })
            .collect()
    };
    assert_eq!(
        log(&logs[0], false),
        log(&logs[1], true),
        "{late:?}: the log is the same, folded or not"
    );
    let cursors = !drawn.is_empty();
    let answer = |answers: &[(String, u16, Value)], second: bool| -> Vec<(String, u16, Value)> {
        (answers.iter().cloned())
            .map(|(route, status, mut body)| {
                scrubbed(&mut body, if second { &drawn } else { &none }, cursors);
                (route, status, body)
            })
            .collect()
    };
    same(
        &answer(&answers[1], true),
        &answer(&answers[0], false),
        &format!("{late:?}: every answer"),
    );
}

/// `value` with each string that `drawn` names read as the string it gives, and, where
/// `cursors` says so, with no field `cursor`.
fn scrubbed(value: &mut Value, drawn: &BTreeMap<String, String>, cursors: bool) {
    match value {
        Value::String(text) => {
            if let Some(first) = drawn.get(text.as_str()) {
                first.clone_into(text);
            }
        }
        Value::Array(values) => {
            (values.iter_mut()).for_each(|value| scrubbed(value, drawn, cursors))
        }
        Value::Object(fields) => {
            if cursors {
                fields.remove("cursor");
            }
            (fields.values_mut()).for_each(|value| scrubbed(value, drawn, cursors));
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// One door back for the job of telemetry ([`a_late_event_writes_no_second_start`]).
#[test]
fn a_late_event_of_telemetry_writes_no_second_start() {
    a_late_event_writes_no_second_start(Late::Telemetry);
}

/// One door back for the importer of transcripts, through `Hub::hand`
/// ([`a_late_event_writes_no_second_start`]).
#[test]
fn a_late_import_of_a_transcript_writes_no_second_start() {
    a_late_event_writes_no_second_start(Late::Import);
}

/// One door back for a part that writes events itself ([`a_late_event_writes_no_second_start`]).
#[test]
fn a_late_event_of_a_part_writes_no_second_start() {
    a_late_event_writes_no_second_start(Late::Part);
}

/// Nothing derived is frozen: on the log of the cache with its session and run ended, the
/// windows defined after the fold give the context of the folded session the window and the share
/// that a hub that holds the whole log gives it; and a later start at another workspace of the
/// same place, with an earlier time, moves the workspace that shows the place of the folded
/// session, as it moves it in memory.
#[test]
fn what_the_world_says_after_a_fold_is_read_as_memory_reads_it() {
    let (_, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("cache"))
        .expect("the log of the cache");
    let started = (log.texts.iter())
        .find(|text| text.contains("\"kind\":\"session.started\""))
        .expect("a start")
        .clone();
    let start: Value = serde_json::from_str(&started).expect("an event");
    let (node, w1) = (start["node"].clone(), start["data"]["workspace"].clone());
    let w2 = "2e33a951-3bd9-8358-a370-0000000000c2";
    for (n, (workspace, folder)) in [(w1.as_str().expect("an id"), "a"), (w2, "b")]
        .into_iter()
        .enumerate()
    {
        let record = serde_json::json!({
            "id": format!("01b90000-0000-7000-8ffd-00000000000{n}"),
            "at": start["at"], "node": node, "source": "hive",
            "run": null, "agent": null, "session": null, "turn": null, "actor": null,
            "kind": "workspace.recorded", "version": 1,
            "data": {"workspace": workspace, "system": "macos",
                "folder": format!("/Users/dev/{folder}"), "resolved": "/Users/dev/shop",
                "source": null, "checkout": null, "repository": null},
        });
        log.texts.insert(0, record.to_string());
    }
    log.texts.extend(ends_of(&log.texts, 0).1);
    // The start of another run at the second workspace of the place, an hour before the first.
    let (run, agent, session) = (
        start["run"].clone(),
        start["agent"].clone(),
        start["session"].clone(),
    );
    let mut later: Vec<String> = Vec::new();
    for (n, kind) in ["run.started", "agent.started", "session.started"]
        .into_iter()
        .enumerate()
    {
        let text = (log.texts.iter())
            .find(|text| text.contains(&format!("\"kind\":\"{kind}\"")))
            .expect("a start of each kind");
        let mut event: Value = serde_json::from_str(text).expect("an event");
        event["id"] = Value::String(format!("01b90000-0000-7000-8ffc-00000000000{n}"));
        let at: Timestamp = event["at"]
            .as_str()
            .expect("a time")
            .parse()
            .expect("a time");
        event["at"] = serde_json::to_value(after(at, -3_600_000)).expect("a time");
        if kind == "session.started" {
            event["data"]["workspace"] = Value::String(w2.to_owned());
        }
        let text = event
            .to_string()
            .replace(
                run.as_str().expect("a run"),
                "01b9061d-e500-7c4d-a41f-0000000000b1",
            )
            .replace(
                agent.as_str().expect("an agent"),
                "01b9061d-e500-7fce-a31d-0000000000b2",
            )
            .replace(
                session.as_str().expect("a session"),
                "01b9061d-e500-7465-943b-0000000000b3",
            );
        later.push(text);
    }
    let windows = World {
        windows: vec![(
            DialSetting::try_from("fake-model".to_owned()).expect("a model"),
            Count::new(200_000).expect("a count"),
        )],
        ..World::default()
    };
    let last = latest(&log.texts);
    let at = after(last, 2 * DAY_MS + 3_600_000);
    // Both benches start at one time, so that their stores have one id, which the cursors name.
    let mut bench = Bench::new("fold-world", last);
    bench.append(&log.texts);
    bench.append(&later);
    bench.clock.set(at);
    let mut whole = bench.hub(false);
    whole.define(windows.clone(), None);
    let targets = targets(&mut whole);
    let want = answered(&mut whole, &targets);
    let said = format!("{want:?}");
    assert!(said.contains("200000"), "the window of the model is read");
    assert!(said.contains(w2), "the place shows the second workspace");
    bench.back(whole);
    // The hub that folds holds the log before the later start, and folds before the windows.
    let mut bench = Bench::new("fold-world", last);
    bench.append(&log.texts);
    let mut hub = bench.hub(true);
    bench.clock.set(at);
    fold_all(&mut hub);
    assert!(folded(&hub) > 0, "the session folded");
    hub.define(windows, None);
    assert!(
        sessions_of(tree_of(&hub.projections())).is_empty(),
        "no rebuild took it back"
    );
    let Writes::Own(store) = &mut hub.writes else {
        panic!("the hub writes its store");
    };
    store
        .append(later)
        .expect("the store takes the later start");
    hub.catch_up_under_the_lock();
    same(
        &answered(&mut hub, &targets),
        &want,
        "the world after the fold",
    );
}

/// Closes the runs of the hub two hours after the last hook, as the tick does, when no group has
/// ended past the hold, so that the fold that the catch up of the close starts folds nothing, and
/// then moves the clock two days on, with nothing caught up: the groups ended past the hold, and
/// no step of the fold took them yet.
fn closed_before_the_hold(bench: &Bench, hub: &mut Hub<SqliteStore>) {
    let ended = bench.clock.now();
    bench.clock.set(after(ended, 2 * 3_600_000));
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    assert_eq!(folded(hub), 0, "nothing ended past the hold at the close");
    bench.clock.set(after(ended, 2 * DAY_MS));
}

/// A late event of the session of a log: its latest start of a turn, under an id of its own.
fn late_turn(hub: &Hub<SqliteStore>) -> String {
    let turn = (texts(hub).into_iter().rev())
        .find(|text| text.contains("\"kind\":\"turn.started\""))
        .expect("a turn of the session");
    let mut event: Value = serde_json::from_str(&turn).expect("an event");
    event["id"] = Value::String("01b90000-0000-7000-8ffe-000000000001".to_owned());
    event.to_string()
}

/// A job of a part that appends `text` to the log, as the importer of transcripts does.
fn appends(text: String) -> crate::daemon::served::PartJob {
    Box::new(move |writing| writing.writer().append(vec![text]).map(drop))
}

/// A late hook of the first session of the week, at the time of the clock.
fn late_hook(bench: &Bench, hub: &mut Hub<SqliteStore>, hooks: &[(Stamp, String)], seed: u8) {
    let (_, input) = (hooks.iter())
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .unwrap_or(&hooks[1]);
    let stamp = Stamp {
        at: bench.clock.now(),
        seed: [seed; 16],
    };
    post(bench, hub, &stamp, input);
}

/// Hands the store of a hub to a writer with a queue of one job: the writer and its handle.
fn kept_by_a_queue_of_one(hub: &mut Hub<SqliteStore>) -> (Log, hive_store::log::writer::Running) {
    hub.hand_over(|store| {
        let (log, running) = Log::start(store, NonZeroUsize::MIN)?;
        Ok((log.clone(), (log, running)))
    })
    .expect("the writer of the store starts")
}

/// Holds the writer busy with a job, and fills its queue of one with another, until it is let go
/// ([`let_go`]): a job handed meanwhile is refused ([`Busy::Full`]).
fn held_full(log: &Log) -> (mpsc::Sender<()>, mpsc::Receiver<()>) {
    let (began, beginning) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    log.try_run(
        move |_store| {
            let _ = began.send(());
            let _ = released.recv();
            Ok(())
        },
        |_: Result<(), StoreError>| {},
    )
    .expect("the writer takes the job that holds it");
    beginning.recv().expect("the writer is held");
    let (ran, filled) = mpsc::channel::<()>();
    log.try_run(
        move |_store| {
            let _ = ran.send(());
            Ok(())
        },
        |_: Result<(), StoreError>| {},
    )
    .expect("a job fills the queue of one");
    (release, filled)
}

/// Lets go the writer that [`held_full`] holds, and waits until it runs the job that filled its
/// queue, so that its queue takes a job again.
fn let_go((release, filled): (mpsc::Sender<()>, mpsc::Receiver<()>)) {
    drop(release);
    filled
        .recv()
        .expect("the writer runs the job that filled its queue");
}

thread_local! {
    /// How many of the next removals the rows of a test fail ([`Rows`]), on the thread of the test.
    static UNFOLDS_NOT: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    /// Whether the rows of a test refuse each write of a group ([`Rows`]), on the thread of the
    /// test.
    static FOLDS_NOT: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
    /// The run of a group whose rows the rows of a test refuse ([`Rows`]), on the thread of the
    /// test.
    static REFUSED: core::cell::Cell<Option<RunId>> = const { core::cell::Cell::new(None) };
    /// What each write of a group of the rows of a test costs ([`Rows`]), on the thread of the
    /// test.
    static PACE: RefCell<Option<Pace>> = const { RefCell::new(None) };
    /// Whom the rows of a test tell of each write of a group ([`Rows`]), on the thread that writes.
    static WRITES: RefCell<Option<mpsc::Sender<()>>> = const { RefCell::new(None) };
}

/// What each write of the rows of a group costs on the clock of the hub of a test, as a writer of
/// the store that takes that long for it, how many times the rows of each group were written, and
/// the runs of the groups written in their order.
struct Pace {
    clock: Arc<SimulatedClock>,
    cost: hive_core::time::Duration,
    written: BTreeMap<RunId, usize>,
    order: Vec<RunId>,
}

impl Pace {
    /// A pace of `cost` milliseconds of `clock` a group.
    fn of(clock: &Arc<SimulatedClock>, cost: u64) -> Self {
        Self {
            clock: Arc::clone(clock),
            cost: hive_core::time::Duration::from_millis(cost).expect("a cost"),
            written: BTreeMap::new(),
            order: Vec::new(),
        }
    }
}

/// The rows of the store of a test: they fail as many removals as [`UNFOLDS_NOT`] says on the
/// thread of the test, as a store that cannot remove them fails, refuse each write of a group while
/// [`FOLDS_NOT`] holds, and the write of the group of [`REFUSED`], and move the clock of [`PACE`]
/// on by its cost for each group that they write, where a test sets it; where `older` holds they
/// write each row as a build of an earlier format of the rows would have, with a name and data that
/// this build reads otherwise.
struct Rows<'s> {
    store: &'s mut SqliteStore,
    older: bool,
}

/// That the store of a test removes no rows, where [`UNFOLDS_NOT`] says so.
fn removes_rows() -> Result<(), StoreError> {
    match UNFOLDS_NOT.get() {
        0 => Ok(()),
        left => {
            UNFOLDS_NOT.set(left - 1);
            Err(StoreError::new("the store of the test removes no rows"))
        }
    }
}

impl FoldedRead for Rows<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        FoldedRead::page(self.store, mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        FoldedRead::row(self.store, mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        FoldedRead::found(self.store, key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        FoldedRead::group(self.store, run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        FoldedRead::group_under(self.store, mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        FoldedRead::folded(self.store)
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        FoldedRead::keys(self.store, each)
    }
}

impl FoldedWrite for Rows<'_> {
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError> {
        let refused = REFUSED.get();
        if FOLDS_NOT.get()
            || folded
                .iter()
                .any(|folded| Some(folded.group.run) == refused)
        {
            return Err(StoreError::new("the store of the test refuses the rows"));
        }
        WRITES.with_borrow(|told| {
            if let Some(told) = told {
                let _ = told.send(());
            }
        });
        PACE.with_borrow_mut(|pace| {
            if let Some(pace) = pace {
                for folded in folded {
                    pace.clock.advance(pace.cost);
                    *pace.written.entry(folded.group.run).or_default() += 1;
                    pace.order.push(folded.group.run);
                }
            }
        });
        if !self.older {
            return FoldedWrite::fold(self.store, folded);
        }
        let older: Vec<Folded> = (folded.iter().cloned())
            .map(|mut folded| {
                for row in &mut folded.rows {
                    row.name = row.name.as_ref().map(|_| "of an earlier format".to_owned());
                    row.data = row.data.as_ref().map(|_| "{\"format\":1}".to_owned());
                }
                folded
            })
            .collect();
        FoldedWrite::fold(self.store, &older)
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        removes_rows()?;
        FoldedWrite::unfold(self.store, groups)
    }

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        removes_rows()?;
        FoldedWrite::unfold_under(self.store, mark, groups)
    }

    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError> {
        FoldedWrite::drop_mark(self.store, mark)
    }
}

/// The rows of the writer of a test that fail the removals of [`UNFOLDS_NOT`], refuse
/// each write while [`FOLDS_NOT`] holds, and take the pace of [`PACE`] ([`Rows`]): each call
/// leaks the little that it borrows, as a test makes few.
fn unfolds_not(store: &mut SqliteStore) -> &mut dyn FoldedWrite {
    Box::leak(Box::new(Rows {
        store,
        older: false,
    }))
}

/// The rows of the writer of a test that writes rows of an earlier format ([`Rows`]), as
/// [`unfolds_not`] leaks them.
fn older(store: &mut SqliteStore) -> &mut dyn FoldedWrite {
    Box::leak(Box::new(Rows { store, older: true }))
}

/// How the job that removes the rows of a group that the catch up brought back does not happen.
#[derive(Clone, Copy, Debug)]
enum Unfold {
    /// The writer refuses it, as a full queue refuses a job.
    Refused,
    /// It fails, as a store that cannot remove the rows fails it.
    Failed,
}

/// A part writes a late event of a folded session, as the importer does, and
/// the net of the catch up brings its group back. Where the job that removes its rows, and gives
/// the writer's tree the group again, is refused or fails, the keys of the group stay with the
/// hub, so that a late hook of the session reads the store, finds the rows that stayed, brings the
/// group into the writer's tree, and writes no second start of its run.
fn a_late_hook_after_an_unfold_that_did_not_happen_writes_no_second_start(unfold: Unfold) {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-unfold", first.at);
    let mut hub = match unfold {
        Unfold::Refused => bench.hub(true),
        Unfold::Failed => {
            let store = bench.store.as_ref().expect("the bench holds its store");
            let read = Box::new(store.reader());
            bench.hub_by(unfolds_not, read)
        }
    };
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let sessions = sessions_of(tree_of(&hub.projections()));
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    assert!(folded(&hub) > 0, "{unfold:?}: the session folded");
    let text = late_turn(&hub);
    let running = match unfold {
        Unfold::Refused => {
            let (log, running) = kept_by_a_queue_of_one(&mut hub);
            let waiting = hub
                .write(appends(text))
                .expect("the job of the part is taken");
            let kept = waiting.kept_now();
            let held = held_full(&log);
            hub.written(kept).expect("the part's write is kept");
            let_go(held);
            Some(running)
        }
        Unfold::Failed => {
            UNFOLDS_NOT.set(usize::MAX);
            let waiting = hub
                .write(appends(text))
                .expect("the job of the part is taken");
            let written = hub.written(waiting.kept_now());
            UNFOLDS_NOT.set(0);
            written.expect("the part's write is kept");
            None
        }
    };
    let stands = sessions_of(tree_of(&hub.projections()));
    assert!(
        sessions.iter().all(|session| stands.contains(session)),
        "{unfold:?}: the catch up brought the group back"
    );
    let fold = hub.fold.as_ref().expect("the hub folds");
    assert!(
        (sessions.iter()).all(|session| fold.joined.may_hold(&Key::Session(*session))),
        "{unfold:?}: the keys of the group stay with the hub while its rows stay"
    );
    let starts = starts_of(&texts(&hub));
    late_hook(&bench, &mut hub, &hooks, 5);
    assert_eq!(
        starts_of(&texts(&hub)),
        starts,
        "{unfold:?}: a late hook writes no second start"
    );
    let writer = hub.viewed.lock().expect("the writer's tree");
    assert!(
        (sessions.iter()).all(|session| writer.tree.holds(&Key::Session(*session))),
        "{unfold:?}: the writer's tree holds the group again"
    );
    drop(writer);
    // The rows that stayed go with the job of the late hook, which finds them. A key of a row that
    // the store holds still reads the store.
    let fold = hub.fold.as_ref().expect("the hub folds");
    assert!(
        (sessions.iter()).all(|session| {
            let key = Key::Session(*session);
            fold.joined.found(&key).expect("the rows read").is_empty() || fold.joined.may_hold(&key)
        }),
        "{unfold:?}: no row of the store stays without its keys"
    );
    if let Some(running) = running {
        running.stop().expect("the writer stops");
    }
}

/// The unfold that did not happen, where the writer refuses the job ([`a_late_hook_after_an_unfold_that_did_not_happen_writes_no_second_start`]).
#[test]
fn a_late_hook_after_a_refused_unfold_writes_no_second_start() {
    a_late_hook_after_an_unfold_that_did_not_happen_writes_no_second_start(Unfold::Refused);
}

/// The unfold that did not happen, where the job fails ([`a_late_hook_after_an_unfold_that_did_not_happen_writes_no_second_start`]).
#[test]
fn a_late_hook_after_a_failed_unfold_writes_no_second_start() {
    a_late_hook_after_an_unfold_that_did_not_happen_writes_no_second_start(Unfold::Failed);
}

/// More groups come back than one job removes ([`UNFOLD`]). The first job, which takes the writer's
/// tree again as well, fails, and the second removes the rows of its group, so neither the rows nor
/// that tree know the group. A late hook of its session writes no second start all the same.
#[test]
fn a_late_hook_after_the_first_of_two_unfolds_failed_writes_no_second_start() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-unfold-first", first.at);
    let read = bench.store_reader();
    let mut hub = bench.hub_by(unfolds_not, read);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let keys: Vec<Key> = (sessions_of(tree_of(&hub.projections())).into_iter())
        .map(Key::Session)
        .collect();
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    assert!(folded(&hub) > 0, "the session folded");
    let joined = Arc::clone(&hub.fold.as_ref().expect("the hub folds").joined);
    let brought = (hub.projections())
        .back(&hub.reader, joined.as_ref(), &keys)
        .expect("the group comes back");
    assert!(!brought.is_empty(), "the group stands again");
    let others = (0..super::UNFOLD).map(|n| {
        let run = format!("01b9f000-0000-7000-8000-{n:012}");
        serde_json::from_value(run.into()).expect("the id of a run")
    });
    let back: Vec<RunId> = others.chain(brought).collect();
    UNFOLDS_NOT.set(1);
    hub.unfold_back(&back);
    assert_eq!(UNFOLDS_NOT.get(), 0, "the first job failed");
    assert!(
        (keys.iter()).all(|key| joined.found(key).expect("the rows read").is_empty()),
        "the second job removed the rows"
    );
    let starts = starts_of(&texts(&hub));
    late_hook(&bench, &mut hub, &hooks, 5);
    assert_eq!(starts_of(&texts(&hub)), starts, "no second start");
}

/// The job of a step writes no rows of a group that the catch up
/// brought back after the step handed the job, so that the store holds no row of a group that
/// stands. Here the job that would remove the rows after it is refused, as a full queue refuses
/// it, so that the store keeps what the job of the step left.
#[test]
fn the_job_of_a_step_writes_no_group_brought_back_before_it_runs() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-l1", first.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let sessions = sessions_of(tree_of(&hub.projections()));
    closed_before_the_hold(&bench, &mut hub);
    let text = late_turn(&hub);
    let (log, running) = kept_by_a_queue_of_one(&mut hub);
    // A part writes a late event of the session, which the projections have not taken yet.
    let waiting = hub
        .write(appends(text))
        .expect("the job of the part is taken");
    let kept = waiting.kept_now();
    if let Some(waiting) = hub.find_ended() {
        assert!(
            waiting.kept_now().0.is_ok(),
            "the search of the round is kept"
        );
    }
    let (began, beginning) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    log.try_run(
        move |_store| {
            let _ = began.send(());
            let _ = released.recv();
            Ok(())
        },
        |_: Result<(), StoreError>| {},
    )
    .expect("the writer takes the job that holds it");
    beginning.recv().expect("the writer is held");
    let step = hub
        .fold_ended()
        .expect("the step hands its rows to the writer");
    assert!(folded(&hub) > 0, "the session folds in the step");
    hub.written(kept).expect("the part's write is kept");
    drop(release);
    assert!(step.kept_now().0.is_ok(), "the job of the step is kept");
    let stands = sessions_of(tree_of(&hub.projections()));
    assert!(
        sessions.iter().all(|session| stands.contains(session)),
        "the catch up brought the group back"
    );
    let fold = hub.fold.as_ref().expect("the hub folds");
    assert!(
        (sessions.iter()).all(|session| {
            (fold.joined.found(&Key::Session(*session)))
                .expect("the rows read")
                .is_empty()
        }),
        "the store holds no row of a group that stands"
    );
    running.stop().expect("the writer stops");
}

/// A step reads again whether each group that the search of its round found
/// still ended, so that a group that a late event keeps from ending between the search and the
/// step does not fold: here an event of the session at the time of the clock, which a part
/// writes.
#[test]
fn a_group_that_a_late_event_keeps_from_its_step_does_not_fold() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-search", first.at);
    let mut hub = bench.hub(true);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let sessions = sessions_of(tree_of(&hub.projections()));
    closed_before_the_hold(&bench, &mut hub);
    if let Some(waiting) = hub.find_ended() {
        assert!(
            waiting.kept_now().0.is_ok(),
            "the search of the round is kept"
        );
    }
    assert!(
        matches!(&*hub.fold.as_ref().expect("the hub folds").search.lock().expect("the search"), super::Search::Found(found) if !found.is_empty()),
        "the search finds the session ended"
    );
    let mut event: Value = serde_json::from_str(&late_turn(&hub)).expect("an event");
    event["at"] = serde_json::to_value(bench.clock.now()).expect("a time");
    let waiting = (hub.write(appends(event.to_string()))).expect("the job of the part is taken");
    hub.written(waiting.kept_now())
        .expect("the part's write is kept");
    fold_all(&mut hub);
    assert_eq!(
        folded(&hub),
        0,
        "the session that a late event kept from ending does not fold"
    );
    let stands = sessions_of(tree_of(&hub.projections()));
    assert!(
        sessions.iter().all(|session| stands.contains(session)),
        "the session stands"
    );
}

/// A part that the writer forgets beside a session of its agent that stands. The log findings with
/// two more sessions of the agent of its first session, both ended: the group ended past the hold,
/// with the session in the middle of its agent as a part. A hook that starts a fourth session of
/// that agent is handed to the writer before the step of the group and kept after the step was
/// made, so that the job of the step finds, in the writer's tree, the rest of the group standing
/// and the part still ended, and the writer's tree, inbox and ledger forget the part alone, beside
/// the sessions of its agent that stand. Every answer, the list of the router among them, is that
/// of a hub that never folded and took the same hook, and so after a restart. A ledger that forgot
/// with the part what a session that stands still needs fails here.
#[test]
fn a_part_that_the_writer_forgets_beside_a_session_that_stands_changes_no_answer() {
    let (_, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("findings"))
        .expect("the log findings");
    let (part, more) = more_sessions_of_an_agent(&mut log.texts);
    let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
    let fourth = more
        .replace("-8f00-000000000003", "-8f00-000000000004")
        .replace("-8f01-000000000002", "-8f01-000000000003");
    let mut fourth: Value = serde_json::from_str(&fourth).expect("an event");
    fourth["at"] = serde_json::to_value(at).expect("a time");
    let fourth = fourth.to_string();

    let mut whole = Bench::new("part-whole", at);
    whole.append(&log.texts);
    whole.append(core::slice::from_ref(&fourth));
    let mut never = whole.hub(false);
    let targets = targets(&mut never);
    let want = answered(&mut never, &targets);

    let mut bench = Bench::new("part-beside", at);
    bench.append(&log.texts);
    let mut hub = bench.hub(true);
    if let Some(waiting) = hub.find_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the search is kept");
    }
    let late = (hub.write(appends(fourth.clone()))).expect("the job of the hook is taken");
    let step = hub.fold_ended().expect("the step folds the group");
    // The writer runs its jobs in turn: the hook, then the step.
    assert!(step.kept_now().0.is_ok(), "the rows of the step are kept");
    {
        let viewed = hub.viewed.lock().expect("the writer's view");
        let stands = sessions_of(&viewed.tree);
        let (latest, fourth) = (more_id(&more), more_id(&fourth));
        assert!(
            !stands.contains(&part) && stands.contains(&latest) && stands.contains(&fourth),
            "the writer forgot the part alone: {stands:?}"
        );
        let listed: Vec<SessionId> = viewed.ledger.sessions().collect();
        assert!(
            !listed.contains(&part),
            "the writer's ledger forgot the part"
        );
        for session in [latest, fourth] {
            assert!(
                viewed.ledger.facts(session).is_some(),
                "the writer's ledger keeps what the session {session} that stands needs: {listed:?}"
            );
        }
    }
    hub.written(late.kept_now()).expect("the hook is kept");
    fold_all(&mut hub);
    same(&answered(&mut hub, &targets), &want, "after the step");
    bench.back(hub);
    let mut restarted = bench.hub(true);
    same(&answered(&mut restarted, &targets), &want, "restarted");
    fold_all(&mut restarted);
    same(
        &answered(&mut restarted, &targets),
        &want,
        "folded after the restart",
    );
}

/// The session of the event `more`.
fn more_id(more: &str) -> SessionId {
    let event: Value = serde_json::from_str(more).expect("an event");
    (event["session"].as_str().expect("a session"))
        .parse()
        .expect("the id of a session")
}

/// Adds two sessions of the agent of the first session of a log after its last event, the first
/// ended a minute after its start and the second ended a minute after the first. Gives the id of
/// the first, the session in the middle of its agent, and the start of the second.
fn more_sessions_of_an_agent(texts: &mut Vec<String>) -> (SessionId, String) {
    let events: Vec<Value> = (texts.iter())
        .map(|text| serde_json::from_str(text).expect("an event"))
        .collect();
    let start = (events.iter())
        .find(|event| event["kind"] == "session.started")
        .expect("the start of a session")
        .clone();
    let end = (events.iter())
        .find(|event| event["kind"] == "session.ended" && event["session"] == start["session"])
        .expect("the end of the first session")
        .clone();
    let last = latest(texts);
    let (part, latest) = (
        "01b90000-0000-7000-8f01-000000000001",
        "01b90000-0000-7000-8f01-000000000002",
    );
    let made = |from: &Value, n: u64, session: &str, minutes: i64| {
        let mut event = from.clone();
        event["id"] = Value::String(format!("01b90000-0000-7000-8f00-{n:012}"));
        event["session"] = Value::String(session.to_owned());
        event["at"] = serde_json::to_value(after(last, minutes * 60_000)).expect("a time");
        event.to_string()
    };
    let more = made(&start, 3, latest, 3);
    texts.extend([
        made(&start, 1, part, 1),
        made(&end, 2, part, 2),
        more.clone(),
        made(&end, 5, latest, 4),
    ]);
    (part.parse().expect("the id of a session"), more)
}

/// What the stand-in of [`Ends`] notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    /// It took an event of this session, or of none.
    Took(Option<SessionId>),
    /// It heard the end of a bring-back.
    Ended,
}

/// A parted projection of a test that holds nothing, and notes each event that it takes and each
/// end of a bring-back that it hears, in their order.
#[derive(Debug, Default)]
struct Ends(Arc<Mutex<Vec<Note>>>);

impl PartialEq for Ends {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Projection for Ends {
    fn name(&self) -> &'static str {
        "the ends of a test"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        let session = match &stored.event {
            ReadEvent::Read(event) => event.session,
            _ => None,
        };
        self.0.lock().expect("the notes").push(Note::Took(session));
    }

    fn reset(&mut self) {}
}

impl Parted for Ends {
    fn forget(&mut self, _: &Group) {}

    fn back_ended(&mut self) {
        self.0.lock().expect("the notes").push(Note::Ended);
    }

    fn holds(&self, _: &Key) -> bool {
        false
    }
}

/// That `heard` ends with the one end of a bring-back, after an event of each of `sessions`.
fn ends_after(heard: &[Note], sessions: &[SessionId], place: &str) {
    let ends = heard.iter().filter(|note| **note == Note::Ended).count();
    assert_eq!(ends, 1, "{place}: the bring-back ends once: {heard:?}");
    assert_eq!(
        heard.last(),
        Some(&Note::Ended),
        "{place}: the end comes last: {heard:?}"
    );
    for session in sessions {
        assert!(
            heard.contains(&Note::Took(Some(*session))),
            "{place}: the end comes after the events of the session {session}: {heard:?}"
        );
    }
}

/// With #751: a session that the person resumes by hand three days after it ended, or that a
/// harness starts anew then under its old id, once its group folded, its run closed an hour after its end, and the daemon started again. The resume
/// brings the group back through the door, and its run closes again an hour after the second end.
/// The log is that of a hub that never folded, and so is every answer, of the hub that folded and
/// of a start that rebuilds the whole log without a fold.
#[test]
fn a_session_resumed_after_a_restart_reads_as_its_log_rebuilt() {
    for source in ["resume", "startup"] {
        reads_as_its_log_rebuilt(source);
    }
}

fn reads_as_its_log_rebuilt(source: &str) {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let (mut logs, mut answers) = (Vec::new(), Vec::new());
    let mut targets = Vec::new();
    for folds in [false, true] {
        let mut bench = Bench::new("fold-resumed", first.at);
        let mut hub = bench.hub(folds);
        for (stamp, input) in &hooks {
            post(&bench, &mut hub, stamp, input);
        }
        let ended_at = bench.clock.now();
        for hours in [2, 48] {
            bench.clock.set(after(ended_at, hours * 3_600_000));
            tick(&mut hub);
        }
        if folds {
            assert!(folded(&hub) > 0, "the session folded");
            bench.back(hub);
            hub = bench.hub(folds);
            assert!(
                sessions_of(tree_of(&hub.projections())).is_empty(),
                "the start holds the session in rows alone"
            );
        }
        let resumed_at = after(ended_at, 3 * DAY_MS);
        for (n, (stamp, input)) in hooks.iter().enumerate() {
            let mut seed = stamp.seed;
            seed[0] ^= 0x5a;
            let stamp = Stamp {
                at: after(resumed_at, i64::try_from(n).expect("a count")),
                seed,
            };
            let again = format!("\"source\":\"{source}\"");
            let input = input.replace("\"source\":\"startup\"", &again);
            post(&bench, &mut hub, &stamp, &input);
        }
        let ended_again = bench.clock.now();
        bench.clock.set(after(ended_again, 2 * 3_600_000));
        tick(&mut hub);
        if targets.is_empty() {
            targets = self::targets(&mut hub);
        }
        answers.push(answered(&mut hub, &targets));
        logs.push(texts(&hub));
        if folds {
            bench.back(hub);
            let mut rebuilt = bench.hub(false);
            answers.push(answered(&mut rebuilt, &targets));
            bench.back(rebuilt);
        }
    }
    assert!(
        (logs[0].iter()).any(|text| text.contains("\"kind\":\"session.resumed\"")),
        "the hooks resume the session: {source}"
    );
    assert_eq!(starts_of(&logs[1]), starts_of(&logs[0]), "no second start");
    assert_eq!(logs[1], logs[0], "the log is the same, folded or not");
    same(
        &answers[1],
        &answers[0],
        "every answer of the hub that folded",
    );
    same(
        &answers[2],
        &answers[0],
        "every answer of a start that rebuilds the log",
    );
}

/// The projections hear the end of a bring-back once, after the parts that come back with
/// their group, in both places that bring a group back: the catch up of the hub, whose net brings
/// it back as a part writes a late event of its run, and the door of a job, which brings it back
/// by the keys of a late event of telemetry. ep-7 folds whole with its parts.
#[test]
fn a_bring_back_ends_once_after_its_parts_in_each_place() {
    let (name, mut log) = (logs().into_iter())
        .find(|(name, _)| name.ends_with("ep-7"))
        .expect("the log ep-7");
    let (ends, more) = ends_of(&log.texts, 0);
    let late = (more.last().expect("the end of the run"))
        .replace("run.ended", "later.thing")
        .replace("-8000-", "-8001-");
    log.texts.extend(more);
    let turn = (log.texts.iter().rev())
        .find(|text| text.contains("\"kind\":\"turn.started\""))
        .expect("a turn of ep-7");
    let mut event: Value = serde_json::from_str(turn).expect("an event");
    event["id"] = Value::String("01b90000-0000-7000-8ffe-000000000002".to_owned());
    let telemetry = event.to_string();
    let mut bench = Bench::new("fold-ends", after(ends, 2 * DAY_MS));
    bench.append(&log.texts);
    let mut hub = bench.hub(true);
    hub.receiving(Arc::new(Replays));
    let notes = Arc::new(Mutex::new(Vec::new()));
    (hub.projections())
        .add_parted(Ends(Arc::clone(&notes)))
        .expect("the stand-in is added once");
    hub.catch_up_under_the_lock();
    let sessions = sessions_of(tree_of(&hub.projections()));
    assert!(sessions.len() > 1, "{name}: the run has parts");
    let heard = || core::mem::take(&mut *notes.lock().expect("the notes"));
    let folds = |hub: &mut Hub<SqliteStore>| {
        tick(hub);
        let stands = sessions_of(tree_of(&hub.projections()));
        assert!(
            sessions.iter().all(|session| !stands.contains(session)),
            "{name}: the run folded"
        );
    };
    folds(&mut hub);
    let Writes::Own(store) = &mut hub.writes else {
        panic!("the hub writes its store");
    };
    store
        .append(vec![late])
        .expect("the store takes the late event");
    let _ = heard();
    hub.catch_up_under_the_lock();
    ends_after(&heard(), &sessions, "the catch up");
    folds(&mut hub);
    let _ = heard();
    let (status, body) = asked(
        &mut hub,
        "POST",
        "/telemetry/claude-code/v1/logs",
        &[("Content-Type", "application/json")],
        telemetry.as_bytes(),
    );
    assert!(
        status < 300,
        "{name}: the telemetry is taken: {status} {body}"
    );
    let heard = heard();
    let door = (heard.iter())
        .position(|note| *note == Note::Ended)
        .expect("the door ends its bring-back");
    ends_after(&heard[..=door], &sessions, "the door");
    assert_eq!(
        heard.iter().filter(|note| **note == Note::Ended).count(),
        2,
        "{name}: the door ends its bring-back, and the catch up after the job its own: {heard:?}"
    );
}

/// Rows of an earlier format of the rows, which a build before
/// `rows::FORMAT` wrote under a mark that names no format, are never read as rows of this build.
/// The start writes each of their groups again under the mark of this build, every page and row
/// that the routes read is of that mark, and every answer is that of the whole log, while the rows
/// of the earlier format stay in the store.
#[test]
fn rows_of_an_earlier_format_are_written_again_and_never_read_as_rows_of_this_build() {
    let hooks = session_of_the_week();
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-format", first.at);
    let store = bench.store.as_ref().expect("the bench holds its store");
    let read = Box::new(store.reader());
    let mut hub = bench.hub_by(older, read);
    let built = format!(
        "{} {}",
        env!("CARGO_PKG_VERSION"),
        option_env!("HIVE_BUILT_AT").unwrap_or_default()
    );
    let earlier = super::mark_built(&hub.projections(), "UTC", &built);
    hub.fold.as_mut().expect("the hub folds").mark = earlier;
    hub.rows.as_mut().expect("the hub reads rows").mark = earlier;
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    let fold = hub.fold.as_ref().expect("the hub folds");
    let written = fold.joined.folded().expect("the rows read");
    assert!(
        !written.is_empty() && written.iter().all(|at| at.mark == earlier),
        "the session folds under the mark of the earlier format"
    );
    bench.back(hub);
    let mut whole = bench.hub(false);
    let targets = targets(&mut whole);
    let want = answered(&mut whole, &targets);
    bench.back(whole);
    let asked = Asked::default();
    let mut hub = bench.hub_reading(bench.counting(&asked));
    let fold = hub.fold.as_ref().expect("the hub folds");
    let mark = fold.mark;
    assert_ne!(
        mark, earlier,
        "the mark of this build names the format of its rows"
    );
    for at in &written {
        let again = fold
            .joined
            .group_under(&mark, at.group)
            .expect("the rows read");
        assert!(
            again.is_some(),
            "the start writes the group again under this build's mark"
        );
        let stays = fold
            .joined
            .group_under(&earlier, at.group)
            .expect("the rows read");
        assert!(
            stays.is_some(),
            "the rows of the earlier format stay in the store"
        );
    }
    let _ = asked.marks();
    let got = answered(&mut hub, &targets);
    same(&got, &want, "the answers over the rows written again");
    let read = asked.marks();
    assert!(
        !read.is_empty() && read.iter().all(|read| *read == mark),
        "every page and row read is of this build's mark: {read:?}"
    );
}

/// The log of the cache with every session and run ended, appended to a bench whose hub folds and
/// hands its store to a writer, with every group that ended past the hold folded: the bench, the
/// hub, its writer, and the time of the fold.
fn cache_folded(
    word: &str,
) -> (
    Bench,
    Hub<SqliteStore>,
    hive_store::log::writer::Running,
    Timestamp,
) {
    let (_, mut log) = logs()
        .into_iter()
        .find(|(name, _)| name.ends_with("cache"))
        .expect("the log of the cache");
    let ends = ends_of(&log.texts, 0).1;
    log.texts.extend(ends);
    let last = latest(&log.texts);
    let at = after(last, 2 * DAY_MS + 3_600_000);
    let mut bench = Bench::new(word, at);
    bench.append(&log.texts);
    bench.clock.set(last);
    let mut hub = bench.hub(true);
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    bench.clock.set(at);
    fold_all(&mut hub);
    assert!(folded(&hub) > 0, "groups fold");
    assert_eq!(
        ended(&hub, after(at, -DAY_MS)),
        0,
        "every group that ended folded"
    );
    (bench, hub, running, at)
}

/// How many groups that ended before `before` the writer's view holds, but for the parts of
/// agents that stand.
fn ended_in_the_writer(hub: &Hub<SqliteStore>, before: Timestamp) -> usize {
    let viewed = hub.viewed.lock().expect("the writer's view");
    let tree = &viewed.tree;
    (tree.ended(before).into_iter())
        .filter(|group| super::part_of(tree, group).is_none())
        .count()
}

/// A rebuild of the projections by a new price table holds the whole log, the groups that folded
/// among them; the hub marks the rebuild for its writer's view, which takes the projections again,
/// so that the next fold finds every group that ended past the hold and folds it under the mark
/// of the new table, in the projections and in the writer's view, and memory holds no more than
/// before the new table.
#[test]
fn a_rebuild_by_a_new_price_table_folds_again() {
    let (bench, mut hub, running, at) = cache_folded("fold-prices");
    let groups = folded(&hub);
    let before = after(at, -DAY_MS);
    let mark = hub.fold.as_ref().expect("the hub folds").mark;
    hub.define(World::default(), Some(a_new_table()));
    assert_ne!(
        hub.fold.as_ref().expect("the hub folds").mark,
        mark,
        "the new table is a new mark"
    );
    let brought = ended(&hub, before);
    assert!(brought > 0, "the rebuild holds the groups that folded");
    let later = after(at, 2 * 3_600_000);
    bench.clock.set(later);
    fold_all(&mut hub);
    let left = ended(&hub, after(later, -DAY_MS));
    let in_the_writer = ended_in_the_writer(&hub, after(later, -DAY_MS));
    let _ = running.stop();
    assert_eq!(
        (left, in_the_writer),
        (0, 0),
        "after the fold that follows the new table, groups that ended past the hold stand in the projections and in the writer's view ({brought} after the rebuild, {groups} folded before)"
    );
}

/// A price table that no hub of the tests begins with.
fn a_new_table() -> hive_core::cost::PriceTable {
    hive_core::cost::PriceTable::new(hive_core::cost::PriceTableFields {
        as_of: Timestamp::from_unix_millis(1).expect("a time"),
        neutral: Vec::new(),
        tokens: Vec::new(),
        uses: Vec::new(),
    })
    .expect("a table")
}

/// A refold while rows wait that the budget of a job left holds their groups whole, under the mark
/// that the rows have: nothing waits after it, and the rounds that follow fold every group that ended
/// past the hold, out of the projections and out of the writer's view. The first step of a day at
/// scale 1, whose rows take 4 ms of the clock of the hub a group, leaves the units.
#[test]
fn a_refold_while_units_wait_folds_their_groups_again() {
    let week = Week::at(1);
    let start = Timestamp::from_unix_millis(hive_testkit::nightly::week::FROM_MS).expect("a time");
    let mut bench = Bench::new("fold-refold-left", start);
    let read = bench.store_reader();
    let mut hub = bench.hub_by(unfolds_not, read);
    bench.clock.set(after(start, 2 * DAY_MS + 2 * 3_600_000));
    for hook in (0..DAY).flat_map(|step| week.step(step)) {
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
            seed: hook.seed,
        };
        post_at_present(&mut hub, &stamp, &hook.input);
    }
    hub.tick();
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    PACE.set(Some(Pace::of(&bench.clock, 4)));
    if let Some(waiting) = hub.fold_ended() {
        assert!(waiting.kept_now().0.is_ok(), "the job of the fold is kept");
    }
    PACE.take().expect("the pace");
    let (_, units) = waiting_for_the_writer(&hub);
    assert!(units > 0, "the budget left units");
    let mark = hub.fold.as_ref().expect("the hub folds").mark;
    // As after a fold of the log that failed.
    *hub.projections() = super::super::followed("UTC", None, &AcceptedLosses::default());
    hub.unfolded = Some(StoreError::new("the test fails the fold"));
    let rebuild = hub.refold().expect("a hub whose fold failed refolds");
    hub.rebuilt(rebuild.run());
    assert_eq!(
        hub.fold.as_ref().expect("the hub folds").mark,
        mark,
        "the mark"
    );
    let waits = waiting_for_the_writer(&hub);
    let now = after(bench.clock.now(), 2 * 3_600_000);
    bench.clock.set(now);
    // What is left of the round that stood before the refold, and a round that searches again.
    fold_all(&mut hub);
    fold_all(&mut hub);
    assert_eq!(
        (
            ended(&hub, after(now, -DAY_MS)),
            ended_in_the_writer(&hub, after(now, -DAY_MS))
        ),
        (0, 0),
        "groups that ended past the hold stand in the projections and in the writer's view, {units} units left before the refold"
    );
    assert_eq!(waits, (0, 0), "the rows that waited go with the refold");
}

/// A refold of the projections after a fold of the log that failed, as the tick asks for it
/// (`Hub::refold`), holds the whole log as a new table does, and the next fold folds every group
/// that ended past the hold again, in the projections and in the writer's view.
#[test]
fn a_refold_after_a_fold_that_failed_folds_again() {
    let (bench, mut hub, running, at) = cache_folded("fold-refold");
    // As after a fold of the log that failed: the projections stand reset, and the hub keeps the
    // error until a fold passes.
    *hub.projections() = super::super::followed("UTC", None, &AcceptedLosses::default());
    hub.unfolded = Some(StoreError::new("the test fails the fold"));
    let rebuild = hub.refold().expect("a hub whose fold failed refolds");
    hub.rebuilt(rebuild.run());
    assert!(hub.unfolded().is_none(), "the refold passed");
    let before = after(at, -DAY_MS);
    assert!(
        ended(&hub, before) > 0,
        "the refold holds the groups that folded"
    );
    let later = after(at, 2 * 3_600_000);
    bench.clock.set(later);
    fold_all(&mut hub);
    let left = ended(&hub, after(later, -DAY_MS));
    let in_the_writer = ended_in_the_writer(&hub, after(later, -DAY_MS));
    let _ = running.stop();
    assert_eq!(
        (left, in_the_writer),
        (0, 0),
        "after the fold that follows the refold, groups that ended past the hold stand in the projections and in the writer's view"
    );
}

/// A way that the writer's view of a hub loses its place in the log.
type Lose = fn(&mut super::super::Viewed);

/// The writer's view of a hub that folds takes the projections of the hub again wherever it
/// would be built from the whole log: after a read that failed, which leaves it with no position,
/// and after a commit rolled back, whose position the store no longer knows. So it holds no group
/// that folded, which no fold would find again, and a job finds what the projections hold.
#[test]
fn the_writer_s_view_takes_the_projections_again_where_it_lost_its_place() {
    let lose: [(&str, Lose); 2] = [
        ("a read that failed", |viewed| viewed.lost()),
        ("a commit rolled back", |viewed| {
            let at = viewed.at.expect("the writer's view holds a position");
            let gone = NonZeroU64::new(at.change().get() + 1_000).expect("a change");
            viewed.at = Some(Position::new(at.store(), gone, at.check()));
        }),
    ];
    for (case, lose) in lose {
        let (bench, mut hub, running, at) = cache_folded("fold-lost");
        let held = tree_of(&hub.projections()).held();
        lose(&mut hub.viewed.lock().expect("the writer's view"));
        // The next job of the writer catches its view up: the search of the next round.
        let later = after(at, 2 * 3_600_000);
        bench.clock.set(later);
        fold_all(&mut hub);
        let in_the_writer = ended_in_the_writer(&hub, after(later, -DAY_MS));
        let writer = hub.viewed.lock().expect("the writer's view").tree.held();
        let _ = running.stop();
        assert_eq!(
            (in_the_writer, writer),
            (0, held),
            "{case}: the writer's view holds what the projections hold, and no group that folded"
        );
    }
}

/// An event of a folded group comes again in a run and a session that nothing else names, and the
/// writer's view takes it before the projections of the hub do: nothing in memory says what the
/// earlier text gave, so the four are built from the whole log and hold every group that folded.
/// They do so only until the hub has taken the event: the next catch up takes its projections
/// again, and the view holds what they hold.
#[test]
fn the_writer_s_view_holds_no_folded_group_once_the_hub_took_the_event_that_came_again() {
    let mut texts = Vec::new();
    for (tag, wanted) in ["cache", "permission"].into_iter().enumerate() {
        let mut logs = logs().into_iter();
        let log = logs.find(|(name, _)| name.ends_with(wanted));
        let (_, log) = log.expect("a golden log of this name");
        let tag = u16::try_from(tag).expect("few logs");
        let ends = ends_of(&log.texts, tag).1;
        texts.extend(log.texts.into_iter().chain(ends));
    }
    let last = latest(&texts);
    let clock = SimulatedClock::new(after(last, 2 * DAY_MS));
    let made = draw(&clock, &SeededEntropy::new(7)).expect("seeded entropy draws");
    let mut store = MemoryStore::new(StoreId::new(made));
    store.append(texts.clone()).expect("the store appends");
    let mut followers = super::super::followed("UTC", None, &AcceptedLosses::default());
    (followers.catch_up(&store.reader())).expect("the projections catch up");
    let mark = super::mark_of(&followers, "UTC");
    let mut rows = MemoryFolds::default();
    let hold = Duration::from_millis(DAY_MS.unsigned_abs()).expect("a duration");
    let done = (followers.fold(
        &clock,
        &mut Folding::new(hold, hold),
        &mark,
        &store.reader(),
        &mut rows,
        |_, _| Ok(Vec::new()),
    ))
    .expect("the groups fold");
    assert!(done.failed.is_empty(), "{:?}", done.failed);
    let folded = rows.folded().expect("the rows read").len();
    assert!(folded > 1, "groups fold beside that of the event");

    let projections = Arc::new(Mutex::new(followers));
    let seed = super::Seed {
        projections: super::Apart::of(&projections, &Arc::default()),
        again: Arc::new(AtomicBool::new(false)),
    };
    let mut viewed = super::Viewed::of(&super::lock(&projections), Some(seed));
    let view: super::Viewing<MemoryStore> = |store, read| read(&store.reader());
    let ended = |viewed: &super::Viewed| viewed.tree.ended(clock.now()).len();
    assert_eq!(ended(&viewed), 0, "every group that ended folded");

    let asked = (texts.iter().map(|text| serde_json::from_str(text)))
        .map(|event| event.expect("an event"))
        .find(|event: &Value| event["kind"] == "model_request.completed");
    let mut again = asked.expect("a request to a model");
    let at: Timestamp = (again["at"].as_str().expect("a time").parse()).expect("a time");
    again["at"] = serde_json::to_value(after(at, -1)).expect("a time");
    again["source"] = "hive".into();
    again["run"] = "01b90000-0000-7000-8fff-000000000002".into();
    again["session"] = "01b90000-0000-7000-8fff-000000000003".into();
    (again["agent"], again["turn"]) = (Value::Null, Value::Null);
    (store.append(vec![again.to_string()])).expect("the store appends");
    viewed.catch_up(&store, view).expect("the view catches up");
    assert_eq!(
        ended(&viewed),
        folded,
        "the view is built from the whole log while the hub has not taken the event"
    );
    viewed.catch_up(&store, view).expect("the view catches up");
    assert_eq!(ended(&viewed), folded, "and stays so until then");

    let caught = (super::lock(&projections).catch_up_folded(&store.reader(), &rows))
        .expect("the projections catch up");
    rows.unfold(&caught.back).expect("the rows go");
    viewed.catch_up(&store, view).expect("the view catches up");
    let projections = super::lock(&projections);
    assert_eq!(
        rows.folded().expect("the rows read").len(),
        folded - 1,
        "the group of the event came back, and no other"
    );
    assert!(
        &viewed.tree == tree_of(&projections)
            && Some(&viewed.open) == projections.get::<Outstanding>()
            && Some(&viewed.inbox) == projections.get::<Inbox>(),
        "the view holds what the projections hold"
    );
    assert!(viewed.whole.is_none(), "and no group more");
}

/// A start whose first fold of the log failed folds again before it serves (`listen.rs`,
/// `followed`), through the rebuild that folds as it goes, which writes and removes rows while the
/// hub writes its store itself: the screen of the keys and what the folded groups name are read
/// again after it, so that every key of a folded group passes the screen, and the names are those
/// that the rows hold.
#[test]
fn a_second_fold_of_the_start_keeps_the_screen_exact() {
    let (_, mut log) = logs()
        .into_iter()
        .find(|(name, _)| name.ends_with("cache"))
        .expect("the log of the cache");
    let ends = ends_of(&log.texts, 0).1;
    log.texts.extend(ends);
    let last = latest(&log.texts);
    let at = after(last, 2 * DAY_MS + 3_600_000);
    let mut bench = Bench::new("fold-again", last);
    bench.append(&log.texts);
    let mut hub = bench.hub(true);
    assert_eq!(folded(&hub), 0, "nothing folds at the first start");
    // As after a first fold of the start that failed: the projections stand reset, and the start
    // folds again while the hub still writes its store.
    bench.clock.set(at);
    *hub.projections() = super::super::followed("UTC", None, &AcceptedLosses::default());
    hub.fold();
    let fold = hub.fold.as_ref().expect("the hub folds");
    let joined = Arc::clone(&fold.joined);
    let groups = joined.folded().expect("the rows read");
    assert!(!groups.is_empty(), "the second fold of the start folds");
    assert!(joined.known().is_some(), "the screen of the keys is read");
    let mut hidden = Vec::new();
    for at in groups {
        let group = joined.group(at.group).expect("a read").expect("a group");
        for key in group.keys() {
            if !matches!(key, Key::Event(_)) && !joined.may_hold(&key) {
                hidden.push(format!("{key:?}"));
            }
        }
    }
    assert!(
        hidden.is_empty(),
        "keys of folded groups screened out: {hidden:?}"
    );
    let named = Named::seed(joined.as_ref(), &fold.mark).expect("the rows read");
    assert_eq!(
        hub.rows.as_ref().expect("the hub reads rows").named,
        named,
        "what the folded groups name is read again"
    );
}

/// A reader of the rows that counts its reads of the store: the passes over the keys, and the reads
/// of a group or of the list of the groups.
struct Passes {
    rows: MemoryFolds,
    reads: Arc<Mutex<[usize; 2]>>,
}

impl Passes {
    fn read(&self, which: usize) {
        self.reads.lock().expect("the reads")[which] += 1;
    }
}

impl FoldedRead for Passes {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.rows.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.rows.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read(1);
        self.rows.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read(1);
        self.rows.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.read(1);
        self.rows.folded()
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        self.read(0);
        self.rows.keys(each)
    }
}

/// The start reads the screen of the keys in one pass over the keys of the store
/// (`FoldedRead::keys`, one read of its table of the keys) and reads no group, however many groups
/// folded, and the screen then holds every key of every folded group but those of events.
#[test]
fn the_start_reads_the_keys_in_one_pass() {
    let (_, mut log) = logs()
        .into_iter()
        .find(|(name, _)| name.ends_with("forty"))
        .expect("the log of forty agents");
    let ends = ends_of(&log.texts, 0).1;
    log.texts.extend(ends);
    let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
    let mut bench = Bench::new("fold-pass", at);
    bench.append(&log.texts);
    let hub = bench.hub(false);
    let followers = hub.projections();
    let world = (
        hub.projects.as_slice(),
        hub.world.as_ref(),
        hub.installation.node,
        at,
    );
    let mark = super::mark_of(&followers, &hub.installation.zone);
    let store = StoreId::new(draw(bench.clock.as_ref(), &SeededEntropy::new(3)).expect("a draw"));
    let mut kept = MemoryFolds::default();
    for group in followers.ended(after(at, -DAY_MS)) {
        let rows =
            super::answers(&followers, &group, world, &hub.routing).expect("the rows of a group");
        let folded = Folded {
            group,
            mark,
            at: Position::new(store, NonZeroU64::MIN, 0),
            rows,
        };
        kept.fold(core::slice::from_ref(&folded))
            .expect("the rows are kept");
    }
    drop(followers);
    let groups = kept.folded().expect("the rows read");
    assert!(groups.len() > 1, "groups folded: {}", groups.len());
    let reads = Arc::new(Mutex::new([0_usize; 2]));
    let joined = Joined {
        store: Box::new(Passes {
            rows: kept.clone(),
            reads: Arc::clone(&reads),
        }),
        held: Mutex::new(Held { ..Held::default() }),
        known: Mutex::default(),
        read: Arc::default(),
    };
    joined.know().expect("the keys read");
    assert_eq!(
        *reads.lock().expect("the reads"),
        [1, 0],
        "one pass over the keys and no read of a group, for {} groups",
        groups.len()
    );
    let mut hidden = Vec::new();
    for at in &groups {
        let group = kept.group(at.group).expect("a read").expect("a group");
        for key in group.keys() {
            if !matches!(key, Key::Event(_)) && !joined.may_hold(&key) {
                hidden.push(format!("{key:?}"));
            }
        }
    }
    assert!(
        hidden.is_empty(),
        "keys of folded groups screened out: {hidden:?}"
    );
}

/// A hook that names one folded group, whose rows cannot be removed, is refused, and leaves the
/// word of another that came back while the writer's tree did not hold it.
#[test]
fn a_bring_that_fails_leaves_the_word_of_a_group_that_came_back() {
    let [first, other] = [before::of_the_step(0), before::of_the_step(6)];
    let mut bench = Bench::new("fold-bring-fails", first[0].0.at);
    let read = bench.store_reader();
    let mut hub = bench.hub_by(unfolds_not, read);
    for (stamp, input) in &first {
        post(&bench, &mut hub, stamp, input);
    }
    let keys: Vec<Key> = (sessions_of(tree_of(&hub.projections())).into_iter())
        .map(Key::Session)
        .collect();
    for (stamp, input) in &other {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    tick(&mut hub);
    assert!(
        sessions_of(tree_of(&hub.projections())).is_empty(),
        "both sessions folded"
    );
    let joined = Arc::clone(&hub.fold.as_ref().expect("the hub folds").joined);
    let brought = (hub.projections())
        .back(&hub.reader, joined.as_ref(), &keys)
        .expect("the group comes back");
    let others = (0..super::UNFOLD).map(|n| {
        let run = format!("01b9f000-0000-7000-8000-{n:012}");
        serde_json::from_value(run.into()).expect("the id of a run")
    });
    let back: Vec<RunId> = others.chain(brought).collect();
    UNFOLDS_NOT.set(1);
    hub.unfold_back(&back);
    assert!(
        joined.is_gone(),
        "the group came back, and the tree was not taken again"
    );
    let starts = starts_of(&texts(&hub));

    UNFOLDS_NOT.set(1);
    let (_, input) = (other.iter())
        .find(|(_, input)| input.contains("UserPromptSubmit"))
        .expect("the other session has a prompt");
    let stamp = Stamp {
        at: bench.clock.now(),
        seed: [6; 16],
    };
    let text = stamp.text();
    let (status, _) = asked(
        &mut hub,
        "POST",
        "/hooks/claude-code",
        &[(STAMP, text.as_str())],
        input.as_bytes(),
    );
    assert_eq!((status, UNFOLDS_NOT.get()), (500, 0), "the removal failed");
    late_hook(&bench, &mut hub, &first, 5);
    assert_eq!(starts_of(&texts(&hub)), starts, "no second start");
}

mod ahead;
mod apart;
mod before;
mod bodies;
mod given;
mod line;
mod ready;
mod soak;

/// The sessions of a run that folded are read from its rows, those of an empty run from the family
/// of their own among them, a page of either at a time.
#[test]
fn the_sessions_of_a_folded_run_are_read_from_the_rows_of_empty_ones_too() {
    let id = |n: u32| -> String { format!("019af463-8f9b-7001-8203-0405060708{n:02x}") };
    let run: RunId = id(1).parse().expect("an id");
    let mark = Mark::of("build", "prices", "UTC", &[("tree", 1)], &[0; 32]);
    let store = StoreId::from_uuid(id(2).parse().expect("an id"));
    let row = |n: u32, family: &str| {
        let place = Place {
            at: None,
            id: id(n).parse().expect("an id"),
        };
        let mut row = Row::new(family, id(n), place);
        row.run = Some(run);
        row.session = Some(id(n).parse().expect("an id"));
        row
    };
    let folded = Folded {
        group: Group::of(run),
        mark,
        at: Position::new(store, NonZeroU64::MIN, 0),
        rows: vec![row(3, SESSIONS), row(4, EMPTY_SESSIONS), row(5, SESSIONS)],
    };
    let mut rows = MemoryFolds::default();
    rows.fold(&[folded]).expect("the rows are written");
    let mut read = BTreeSet::new();
    (super::sessions_of(&rows, &mark, run, &mut |session: SessionId| {
        read.insert(session.to_string());
    }))
    .expect("the rows read");
    assert_eq!(read, BTreeSet::from([id(3), id(4), id(5)]));
}

/// Where the job that should remove the rows of a group failed, and a later hook gives the writer's
/// tree the group again, the job of that hook removes them. So a run in which something was asked
/// after its rows were written as those of an empty one stands once in the lists, and is counted
/// by none, also while its new rows wait for the writer.
#[test]
fn a_run_whose_rows_were_not_removed_stands_once_when_it_folds_again() {
    let hooks = before::of_the_step(1);
    let (first, _) = hooks[0];
    let mut bench = Bench::new("fold-stale", first.at);
    let store = bench.store.as_ref().expect("the bench holds its store");
    let read = Box::new(store.reader());
    let mut hub = bench.hub_by(unfolds_not, read);
    for (stamp, input) in &hooks {
        post(&bench, &mut hub, stamp, input);
    }
    let listed = |hub: &mut Hub<SqliteStore>| -> Vec<(usize, Value)> {
        ["", "?empty=true", "?empty=false"]
            .iter()
            .map(|query| {
                let (_, page) = asked(hub, "GET", &format!("/v1/runs{query}"), &[], b"");
                let items = page["items"].as_array().map_or(0, Vec::len);
                (items, page["left_out"].clone())
            })
            .collect()
    };
    for days in [1, 2] {
        bench.clock.set(after(bench.clock.now(), days * DAY_MS));
        tick(&mut hub);
    }
    assert_eq!(folded(&hub), 1, "the run folded");
    let none = || Value::Null;
    assert_eq!(
        listed(&mut hub),
        [(1, none()), (1, none()), (0, Value::from(1))],
        "nothing was asked in it"
    );
    let start = (texts(&hub).into_iter())
        .find(|text| text.contains("\"kind\":\"session.started\""))
        .expect("the start of the session");
    let mut turn: Value = serde_json::from_str(&start).expect("an event");
    turn["id"] = Value::from("01b90000-0000-7000-8ffe-000000000002");
    turn["kind"] = Value::from("turn.started");
    turn["version"] = Value::from(1);
    turn["turn"] = Value::from("01b90000-0000-8000-8ffd-000000000002");
    turn["data"] = serde_json::json!({"harness_id": "late"});
    UNFOLDS_NOT.set(usize::MAX);
    let waiting = hub
        .write(appends(turn.to_string()))
        .expect("the job of the part is taken");
    let written = hub.written(waiting.kept_now());
    UNFOLDS_NOT.set(0);
    written.expect("the part's write is kept");
    late_hook(&bench, &mut hub, &hooks, 5);
    bench.clock.set(after(bench.clock.now(), DAY_MS));
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    FOLDS_NOT.set(true);
    tick(&mut hub);
    FOLDS_NOT.set(false);
    assert_eq!(
        sessions_of(tree_of(&hub.projections())).len(),
        0,
        "the run folded again, and its rows wait for the writer"
    );
    let once = [(1, none()), (0, none()), (1, Value::from(0))];
    assert_eq!(listed(&mut hub), once, "while its rows wait");
    tick(&mut hub);
    assert_eq!(listed(&mut hub), once, "once they are written");
}
