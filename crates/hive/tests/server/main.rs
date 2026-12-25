//! The server without a socket, against the golden views of the test kit: each route over the views
//! of a checkpoint, the project filter and paging of every list, and the events with their `left`.
//!
//! A type of this test implements `server::read::Whole` over `golden::Views` (`golden.rs`), so the
//! server answers as the mock of the kit answers, from the same views. The mock itself answers over
//! the loopback address, on a port that the system picks, for the test that holds the two alike.

mod absorbed;
mod golden;
mod pages;
mod projected;

use std::collections::BTreeSet;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use hive_api::contract::cost::{self, CostTable};
use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::door::{Asked, CodeView, Credential, Door, Token, admit};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::findings::FindingView;
use hive_api::contract::launch::needs_setting;
use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::query::CostQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::router::RouterSessionView;
use hive_api::contract::routes::ROUTES;
use hive_api::contract::views::{
    AccountView, ActorView, AgentView, Installation, NodeView, One, Page, PlacementView,
    ProjectView, RunTree, RunView, SessionView, Uses,
};
use hive_api::server::events::cursor_of;
use hive_api::server::read::Views;
use hive_api::server::{self, Answer, Answered, Asking, SERVES, State};
use hive_core::actor::Actor;
use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use hive_store::contract::{Reader, Scope, Store, StoreId};
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::mock_api::{MockApi, Options};
use hive_testkit::runner::home::Home;
use proptest::prelude::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use golden::{Golden, Logged};

/// The port that the door of the server of a test names.
const PORT: u16 = 4317;

/// The wait of each step of a request to the mock, a socket timeout: far past what a step takes.
const WAIT: Duration = Duration::from_secs(30);

fn store_id() -> StoreId {
    StoreId::from_uuid(uuid::Uuid::from_bytes([0x5a; 16]))
}

/// A server of a test: a golden log in a store, the views of its checkpoint, and a door.
struct Served {
    logged: Logged,
    views: Golden,
    door: Door,
    token: Token,
}

impl Served {
    fn new(logged: Logged) -> Self {
        let views = logged.views();
        let token = Token::from_bytes([9; 32]);
        let door = Door::new(
            PORT,
            token.clone(),
            Actor::Person {
                person: views.installation().person,
            },
            Vec::new(),
        );
        Self {
            logged,
            views,
            door,
            token,
        }
    }

    /// Asks the server as a client with the token asks it, and gives what it answered.
    fn answered(&mut self, method: &str, target: &str, body: &[u8]) -> Answered {
        self.answered_over(None, method, target, body)
    }

    /// Asks the server as `answered` does, the server reading `over` where it is given and the
    /// golden views of the checkpoint where it is not, at the time of the checkpoint.
    fn answered_over(
        &mut self,
        over: Option<&dyn Views>,
        method: &str,
        target: &str,
        body: &[u8],
    ) -> Answered {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let host = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", self.token.as_str());
        let headers = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
        let asked = Asked {
            method,
            path,
            headers: &headers,
        };
        let passed = admit(&self.door, &asked)
            .unwrap_or_else(|code| panic!("{method} {target} passes the door: {code:?}"));
        let reader = self.logged.store.reader();
        let cursor = cursor_of(self.logged.newest().as_ref(), store_id());
        let installation = self.views.installation();
        let state = State {
            installation: &installation,
            views: over.unwrap_or(&self.views),
            reader: &reader,
            store: store_id(),
            cursor: &cursor,
            at: self.views.checkpoint().at,
        };
        let mut draws = 0_u8;
        let mut draw = || {
            draws += 1;
            Some([draws; 32])
        };
        match server::answer(
            Asking {
                passed,
                query,
                headers: &headers,
                body,
            },
            &state,
            &mut self.door,
            &mut draw,
        ) {
            // The page of a list is read here, on the reader of the state with its views.
            Answered::List(listing) => {
                Answered::Whole(listing.answer(state.reader, &|judge| judge(state.views)))
            }
            answered => answered,
        }
    }

    /// The answer to a request that is answered whole.
    fn ask(&mut self, method: &str, target: &str, body: &[u8]) -> Answer {
        match self.answered(method, target, body) {
            Answered::Whole(answer) => answer,
            Answered::Stream(_) | Answered::List(_) => {
                panic!("{method} {target} is answered whole")
            }
        }
    }

    /// The body of a `GET` answered `200`, read as `T`.
    fn get<T: DeserializeOwned>(&mut self, target: &str) -> T {
        let answer = self.ask("GET", target, b"");
        assert_eq!(
            answer.status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&answer.body)
        );
        serde_json::from_slice(&answer.body).unwrap_or_else(|why| panic!("GET {target}: {why}"))
    }
}

/// Every route over the views of each checkpoint of each golden log, its store holding the lines up
/// to that checkpoint: each list as the views hold it, each thing by its id, the cost summed by the
/// table of the contract, and the events as the store holds them.
#[test]
fn every_route_answers_the_golden_views_of_each_checkpoint() {
    for (folder, log) in golden::logs() {
        let log = Arc::new(log);
        for checkpoint in &log.views.checkpoints {
            let case = format!("{} after {}", folder.display(), checkpoint.after);
            let mut served =
                Served::new(Logged::new(Arc::clone(&log), store_id(), checkpoint.after));
            let views = &checkpoint.views;
            let installation: Installation = served.get("/v1/installation");
            let facts = &log.views.installation;
            assert_eq!(
                (installation.node, installation.person, &installation.zone),
                (facts.node, facts.person, &facts.zone),
                "{case}"
            );
            assert_eq!(installation.serves, SERVES, "{case}");
            let actor: ActorView = served.get("/v1/actor");
            assert_eq!(
                actor.actor,
                Actor::Person {
                    person: facts.person
                },
                "{case}"
            );
            let projects: Page<ProjectView> = served.get("/v1/projects");
            assert_eq!(projects.items, views.projects, "{case}: projects");
            assert_eq!((projects.narrowed, projects.next), (None, None), "{case}");
            let runs: Page<RunView> = served.get("/v1/runs?limit=1000");
            assert_eq!(runs.items, views.runs, "{case}: runs");
            for run in &views.runs {
                let id = run.run.id;
                let one: One<RunView> = served.get(&format!("/v1/runs/{id}"));
                assert_eq!(&one.item, run, "{case}: run {id}");
                let tree: One<RunTree> = served.get(&format!("/v1/runs/{id}/tree"));
                assert_eq!(&tree.item.run, run, "{case}: tree of {id}");
                let agents: BTreeSet<_> = views
                    .agents
                    .iter()
                    .filter(|view| view.agent.run == id)
                    .map(|view| view.agent.id)
                    .collect();
                assert_eq!(
                    tree.item
                        .agents
                        .iter()
                        .map(|view| view.agent.id)
                        .collect::<BTreeSet<_>>(),
                    agents,
                    "{case}: the agents of the tree of {id}"
                );
            }
            let agents: Page<AgentView> = served.get("/v1/agents?limit=1000");
            assert_eq!(agents.items, views.agents, "{case}: agents");
            for agent in &views.agents {
                let id = agent.agent.id;
                let one: One<AgentView> = served.get(&format!("/v1/agents/{id}"));
                assert_eq!(&one.item, agent, "{case}: agent {id}");
                let uses: One<Uses> = served.get(&format!("/v1/agents/{id}/uses"));
                let golden = views
                    .uses
                    .iter()
                    .find(|uses| uses.agent == id)
                    .map_or_else(Vec::new, |uses| uses.uses.tools.clone());
                assert_eq!(uses.item.tools, golden, "{case}: the uses of {id}");
            }
            let sessions: Page<SessionView> = served.get("/v1/sessions?limit=1000");
            assert_eq!(sessions.items, views.sessions, "{case}: sessions");
            for session in &views.sessions {
                let id = session.session.id;
                let one: One<SessionView> = served.get(&format!("/v1/sessions/{id}"));
                assert_eq!(&one.item, session, "{case}: session {id}");
            }
            let placements: Page<PlacementView> = served.get("/v1/placements?limit=1000");
            assert_eq!(placements.items, views.placements, "{case}: placements");
            let router: Page<RouterSessionView> = served.get("/v1/router/sessions?limit=1000");
            assert_eq!(
                router
                    .items
                    .iter()
                    .map(|item| item.session)
                    .collect::<Vec<_>>(),
                views
                    .sessions
                    .iter()
                    .map(|view| view.session.id)
                    .collect::<Vec<_>>(),
                "{case}: the router, one item for each session in the order of the sessions"
            );
            let accounts: Page<AccountView> = served.get("/v1/accounts");
            assert_eq!(accounts.items, views.accounts, "{case}: accounts");
            let nodes: Page<NodeView> = served.get("/v1/nodes");
            assert_eq!(nodes.items, views.nodes, "{case}: nodes");
            let table: CostTable = served.get("/v1/cost?by=day,tier");
            let query = CostQuery {
                by: table.by.clone(),
                ..CostQuery::default()
            };
            let (rows, total) =
                cost::table(&views.cost_lines, &query, None).expect("the cost sums");
            assert_eq!(
                (table.rows, table.total, table.zone.as_str()),
                (rows, total, facts.zone.as_str()),
                "{case}: cost"
            );
            let held = served
                .logged
                .store
                .reader()
                .read(&Scope::All, None, std::num::NonZeroUsize::MAX)
                .expect("the store reads");
            let mut events: Vec<EventItem> = Vec::new();
            let mut target = "/v1/events?limit=1000".to_owned();
            loop {
                let page: EventPage = served.get(&target);
                assert!(
                    !events.is_empty() || page.items.iter().all(|item| !item.again()),
                    "{case}: a read from the beginning says no again"
                );
                events.extend(page.items);
                let Some(next) = page.next else { break };
                target = format!("/v1/events?limit=1000&after={}", next.as_str());
            }
            assert_eq!(
                events
                    .iter()
                    .map(|item| item.cursor().clone())
                    .collect::<Vec<_>>(),
                held.entries
                    .iter()
                    .map(|entry| cursor_of(Some(&entry.position()), store_id()))
                    .collect::<Vec<_>>(),
                "{case}: the events as the store holds them"
            );
            for entry in &held.entries {
                let one: One<EventItem> =
                    served.get(&format!("/v1/events/{}", AnyUuid(entry.id()).0));
                assert_eq!(
                    one.item.cursor(),
                    &cursor_of(Some(&entry.position()), store_id()),
                    "{case}: the event of {}",
                    entry.id()
                );
            }
            let made = served.ask("POST", "/v1/codes", b"");
            assert_eq!(made.status, 201, "{case}: a code");
            let code: CodeView = serde_json::from_slice(&made.body).expect("a code");
            let opened = served.ask(
                "POST",
                "/v1/open",
                format!(r#"{{"code":"{}"}}"#, code.code.as_str()).as_bytes(),
            );
            assert_eq!(opened.status, 200, "{case}: the code opens a page");
            let _: Credential = serde_json::from_slice(&opened.body).expect("a credential");
            assert!(
                matches!(
                    served.answered("GET", "/v1/events/live", b""),
                    Answered::Stream(_)
                ),
                "{case}: the live stream"
            );
        }
    }
}

/// The list of runs narrowed to the runs that ended since a time (`ended_since`, #261), over the
/// views of each checkpoint of each golden log: at the end of each run that ended, and a
/// millisecond after it, before every run and at the time of the checkpoint, alone and beside
/// `ended=true`. It holds the runs whose end is at that time or after it, in the order of the list,
/// and no run that has not ended; beside `ended=false` it is `400 bad_parameter`, named.
#[test]
fn the_runs_that_ended_since_a_time_are_those_that_ended_at_it_or_after_it() {
    let (mut kept, mut left) = (0, 0);
    for (folder, log) in golden::logs() {
        let log = Arc::new(log);
        for checkpoint in &log.views.checkpoints {
            let case = format!("{} after {}", folder.display(), checkpoint.after);
            let mut served =
                Served::new(Logged::new(Arc::clone(&log), store_id(), checkpoint.after));
            let views = &checkpoint.views;
            let mut times = vec![Timestamp::MIN, checkpoint.at];
            for run in &views.runs {
                if let Some(end) = &run.run.end {
                    times.push(end.at);
                    let millisecond =
                        hive_core::time::Duration::from_millis(1).expect("a millisecond");
                    times.extend(end.at.checked_add(millisecond));
                }
            }
            for since in times {
                let golden: Vec<&RunView> = views
                    .runs
                    .iter()
                    .filter(|view| view.run.end.as_ref().is_some_and(|end| end.at >= since))
                    .collect();
                kept += golden.len();
                left += views.runs.len() - golden.len();
                for target in [
                    format!("/v1/runs?limit=1000&ended_since={since}"),
                    format!("/v1/runs?limit=1000&ended=true&ended_since={since}"),
                ] {
                    let runs: Page<RunView> = served.get(&target);
                    assert_eq!(
                        runs.items.iter().collect::<Vec<_>>(),
                        golden,
                        "{case}: {target}"
                    );
                }
                let target = format!("/v1/runs?ended=false&ended_since={since}");
                let answer = served.ask("GET", &target, b"");
                let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
                assert_eq!(
                    (answer.status, problem.error, problem.parameter.as_deref()),
                    (400, ErrorCode::BadParameter, Some("ended_since")),
                    "{case}: {target}"
                );
            }
        }
    }
    assert!(
        kept > 0 && left > 0,
        "the golden logs hold runs that a time keeps and runs that it leaves out"
    );
}

/// The list of the findings holds the findings of one run alone where it is asked for one, and
/// those of the projects asked for alone, page after page: a request for one run gives no finding
/// of another, nor does a request for projects that hold the other run, and the walk of a page of
/// one item gives the list whole, newest first. The findings are those of the test, in two runs of
/// the seed in projects apart, where the sample of the kit holds its two runs in one project.
#[test]
fn the_findings_are_narrowed_to_the_run_and_the_projects_asked_for() {
    let folder = hive_testkit::mock_api::seed::folder();
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let lines = log.len();
    let mut served = Served::new(Logged::new(Arc::new(log), store_id(), lines));
    let runs = hive_api::server::read::Whole::runs(&served.views);
    let first = runs.first().expect("the seed holds a run").run.clone();
    let narrowed: Page<RunView> =
        served.get(&format!("/v1/runs?project={}&limit=1000", first.project));
    let other = runs
        .iter()
        .map(|view| &view.run)
        .find(|run| narrowed.items.iter().all(|view| view.run.id != run.id))
        .expect("the seed holds a run outside the projects of its first run")
        .clone();
    let finding = |n: u32, run: &hive_core::spine::Run, minute: u32| -> FindingView {
        serde_json::from_value(json!({
            "event": format!("019af463-8f9b-7{n:03x}-8203-040506070809"),
            "at": format!("2026-12-06T10:{minute:02}:00.000Z"),
            "run": run.id,
            "project": run.project,
            "detector": "made-up-detector",
            "about": "time",
            "agent": null,
            "session": null,
            "subject": null,
            "numbers": [],
            "rests_on": 0,
            "statement": "made-up-detector",
            "shown": false
        }))
        .expect("a finding of the test")
    };
    let mut findings = vec![
        finding(1, &first, 10),
        finding(2, &other, 20),
        finding(3, &first, 30),
        finding(4, &other, 30),
        finding(5, &first, 50),
    ];
    findings.sort_by_key(|item| core::cmp::Reverse((item.at, item.event)));
    served.views = served.views.clone().with_findings(findings.clone());
    let events = |items: &[FindingView]| items.iter().map(|item| item.event).collect::<Vec<_>>();
    let walked = |served: &mut Served, query: &str| -> Vec<_> {
        walk(
            Listed::Findings,
            &format!("/v1/findings?limit=1&{query}"),
            |target| {
                let answer = served.ask("GET", target, b"");
                (answer.status, answer.body)
            },
        )
        .items
        .into_iter()
        .map(|item| {
            serde_json::from_value::<FindingView>(item)
                .expect("a finding")
                .event
        })
        .collect()
    };
    let whole: Page<FindingView> = served.get("/v1/findings?limit=1000");
    assert_eq!(
        events(&whole.items),
        events(&findings),
        "the list whole, newest first"
    );
    for run in [&first, &other] {
        let of_run: Vec<FindingView> = findings
            .iter()
            .filter(|item| item.run == run.id)
            .cloned()
            .collect();
        assert_eq!(
            walked(&mut served, &format!("run={}", run.id)),
            events(&of_run),
            "the findings about the run {} alone, page after page",
            run.id
        );
    }
    assert_eq!(
        walked(&mut served, &format!("project={}", first.project)),
        events(
            &findings
                .iter()
                .filter(|item| item.run == first.id)
                .cloned()
                .collect::<Vec<_>>()
        ),
        "the findings of the projects of the first run alone"
    );
    assert_eq!(
        walked(
            &mut served,
            &format!("project={}&run={}", first.project, other.id)
        ),
        Vec::new(),
        "no finding of a run outside the projects asked for"
    );
}

/// Over the sample of the kit with findings in two runs of one project (`findings`), the list of
/// one run holds the findings of that run alone, page after page. Both runs are of the same
/// project, so only the narrowing by run keeps out the findings of the other, and the list whole
/// holds those of both, newest first.
#[test]
fn the_findings_of_one_run_of_the_sample_leave_out_those_of_the_other() {
    let folder = hive_testkit::golden::samples::Sample::Findings.folder();
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let lines = log.len();
    let mut served = Served::new(Logged::new(Arc::new(log), store_id(), lines));
    let whole: Page<FindingView> = served.get("/v1/findings?limit=1000");
    let runs: BTreeSet<_> = whole.items.iter().map(|item| item.run).collect();
    let projects: BTreeSet<_> = whole.items.iter().map(|item| item.project).collect();
    assert_eq!(
        (whole.items.len(), runs.len(), projects.len()),
        (5, 2, 1),
        "the sample holds five findings in two runs of one project"
    );
    for run in runs {
        let of_run: Vec<_> = whole
            .items
            .iter()
            .filter(|item| item.run == run)
            .map(|item| item.event)
            .collect();
        let walked: Vec<_> = walk(
            Listed::Findings,
            &format!("/v1/findings?limit=1&run={run}"),
            |target| {
                let answer = served.ask("GET", target, b"");
                (answer.status, answer.body)
            },
        )
        .items
        .into_iter()
        .map(|item| {
            serde_json::from_value::<FindingView>(item)
                .expect("a finding")
                .event
        })
        .collect();
        assert_eq!(
            walked, of_run,
            "the findings of the run {run} alone, page after page"
        );
    }
}

/// A route that a test walks page by page.
#[derive(Clone, Copy, Debug)]
enum Listed {
    Projects,
    Runs,
    Agents,
    Sessions,
    Placements,
    Router,
    Findings,
    Accounts,
    Nodes,
    Cost,
    Events,
}

impl Listed {
    const ALL: [Self; 11] = [
        Self::Projects,
        Self::Runs,
        Self::Agents,
        Self::Sessions,
        Self::Placements,
        Self::Router,
        Self::Findings,
        Self::Accounts,
        Self::Nodes,
        Self::Cost,
        Self::Events,
    ];

    fn path(self) -> &'static str {
        match self {
            Self::Projects => "/v1/projects",
            Self::Runs => "/v1/runs",
            Self::Agents => "/v1/agents",
            Self::Sessions => "/v1/sessions",
            Self::Placements => "/v1/placements",
            Self::Router => "/v1/router/sessions",
            Self::Findings => "/v1/findings",
            Self::Accounts => "/v1/accounts",
            Self::Nodes => "/v1/nodes",
            Self::Cost => "/v1/cost",
            Self::Events => "/v1/events",
        }
    }

    fn pages(self) -> bool {
        matches!(
            self,
            Self::Runs
                | Self::Agents
                | Self::Sessions
                | Self::Placements
                | Self::Router
                | Self::Findings
        )
    }
}

/// A `GET` to the mock over the loopback address with its token, and the status and the body of
/// its answer. The request says `Connection: close`, and the mock closes after its answer.
fn get_of_mock(address: SocketAddr, token: &str, target: &str) -> (u16, Vec<u8>) {
    let mut stream = TcpStream::connect(address)
        .unwrap_or_else(|why| panic!("no connection to the mock: {why}"));
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    stream.set_write_timeout(Some(WAIT)).expect("a timeout");
    stream
        .write_all(
            format!(
                "GET {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .unwrap_or_else(|why| panic!("GET {target}: no answer within {WAIT:?}: {why}"));
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| {
            panic!(
                "GET {target}: no head: {}",
                String::from_utf8_lossy(&answer)
            )
        });
    let head = String::from_utf8_lossy(&answer[..split]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("GET {target}: no status: {head}"));
    (status, answer[split + 4..].to_vec())
}

/// What a walk of a list gave: its first answer, without what tells two servers apart, and every
/// item, each without its cursor and its time.
#[derive(PartialEq, Debug)]
struct Walked {
    status: u16,
    narrowed: Value,
    refusal: Option<(Value, Value)>,
    items: Vec<Value>,
}

/// An item, or a whole answer, without what tells two servers apart: the cursors, which name each
/// server's own store.
fn plain(mut value: Value) -> Value {
    if let Some(fields) = value.as_object_mut() {
        fields.remove("cursor");
        fields.remove("next");
    }
    value
}

/// Walks a list of either server through `ask`, page after page from `target`, each page after the
/// `next` of the one before: by the page token of a list, and by the cursor of the events.
fn walk(listed: Listed, target: &str, mut ask: impl FnMut(&str) -> (u16, Vec<u8>)) -> Walked {
    let (status, body) = ask(target);
    let first: Value =
        serde_json::from_slice(&body).unwrap_or_else(|why| panic!("GET {target}: no JSON: {why}"));
    if status != 200 {
        return Walked {
            status,
            narrowed: Value::Null,
            refusal: Some((first["error"].clone(), first["parameter"].clone())),
            items: Vec::new(),
        };
    }
    let narrowed = first["narrowed"].clone();
    let mut page = first;
    let mut items = Vec::new();
    for _ in 0..1000 {
        match listed {
            Listed::Cost => {
                items.push(plain(page.clone()));
                break;
            }
            _ => items.extend(
                page["items"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(plain),
            ),
        }
        let Some(next) = page["next"].as_str() else {
            break;
        };
        let parameter = if matches!(listed, Listed::Events) {
            "after"
        } else {
            "next"
        };
        let target = format!("{target}&{parameter}={next}");
        let (status, body) = ask(&target);
        assert_eq!(
            status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&body)
        );
        page = serde_json::from_slice(&body).expect("a page");
    }
    Walked {
        status,
        narrowed,
        refusal: None,
        items,
    }
}

/// The projects of the seed log, and one id that names none.
fn projects_of(served: &Served) -> Vec<ProjectId> {
    let mut ids: Vec<ProjectId> = served
        .views
        .checkpoint()
        .views
        .projects
        .iter()
        .map(|view| view.project.id)
        .collect();
    ids.push(
        "019af463-8f9b-7001-8203-040506070809"
            .parse()
            .expect("a project id"),
    );
    ids
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// Every list of the server, narrowed to any projects and walked with any limit, gives what the
    /// mock of the kit gives over the same golden log: the same items in the same order, the same
    /// `narrowed`, and the same refusal of a project that names nothing.
    #[test]
    fn every_list_narrows_and_pages_as_the_mock_does(
        listed in prop::sample::select(Listed::ALL.to_vec()),
        chosen in prop::collection::vec(any::<prop::sample::Index>(), 0..3),
        limit in 1..5_u32,
        installation in any::<bool>(),
    ) {
        let (mock, mut served, _home) = servers(&log_of(listed));
        let projects = projects_of(&served);
        let chosen: BTreeSet<ProjectId> = chosen.iter().map(|index| *index.get(&projects)).collect();
        let mut query = Vec::new();
        if !chosen.is_empty() {
            query.push(format!(
                "project={}",
                chosen.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
            ));
        }
        if listed.pages() || matches!(listed, Listed::Events) {
            query.push(format!("limit={limit}"));
        }
        if matches!(listed, Listed::Events) && !installation {
            query.push("installation=false".to_owned());
        }
        if matches!(listed, Listed::Cost) {
            query.push("by=project,day".to_owned());
        }
        let target = format!("{}?{}", listed.path(), query.join("&"));
        let token = mock.token().as_str().to_owned();
        let address = mock.address();
        let of_mock = walk(listed, &target, |target| get_of_mock(address, &token, target));
        let of_server = walk(listed, &target, |target| {
            let answer = served.ask("GET", target, b"");
            (answer.status, answer.body)
        });
        if of_server != of_mock {
            let first = of_server
                .items
                .iter()
                .zip(&of_mock.items)
                .position(|(server, mock)| server != mock);
            let at = |walked: &Walked| first.and_then(|index| walked.items.get(index).cloned());
            prop_assert!(
                false,
                "{}: the server gave {} items and the mock {}, first apart at {:?}:\nserver {:?}\nmock {:?}\n{:?} {:?}",
                target,
                of_server.items.len(),
                of_mock.items.len(),
                first,
                at(&of_server),
                at(&of_mock),
                (of_server.status, &of_server.narrowed, &of_server.refusal),
                (of_mock.status, &of_mock.narrowed, &of_mock.refusal)
            );
        }
    }
}

/// The golden log whose events the property holds the two servers to: one that the store holds
/// line by line, each line at a position of its own, as the format of a golden log says of every
/// line. The seed log is not such a log (see `servers`).
const EVENTS_LOG: &str = "nightly-import";

/// The mock over a golden log in a home of its own, and the server over the same log at its end.
/// The home goes after the mock, which removes its file from it when it stops.
///
/// Where the store keeps a line of the log out, the two servers hold different events: the format
/// says that a later line under the id of an earlier one takes its place, and the store holds the
/// text that comes first by the rule of the held event, which is the earlier one where the two
/// state one version and one source. So the events are held to the mock only over a log whose
/// every line the store takes.
fn servers(folder: &std::path::Path) -> (MockApi, Served, Home) {
    let home = Home::new("server").expect("a home of the test");
    let mock = MockApi::start(Options::new(
        folder.to_owned(),
        home.folder().to_owned(),
        hive_testkit::mock_api::draw(),
    ))
    .unwrap_or_else(|why| panic!("the mock starts: {why}"));
    let log = GoldenLog::read(folder)
        .unwrap_or_else(|why| panic!("the golden log {} reads: {why}", folder.display()));
    let log = Arc::new(log);
    let lines = log.len();
    (mock, Served::new(Logged::new(log, store_id(), lines)), home)
}

/// The folder of the log of the property for a list. The seed holds no finding, so the findings
/// are walked over the sample of the kit with findings in two runs (`findings`).
fn log_of(listed: Listed) -> std::path::PathBuf {
    match listed {
        Listed::Events => hive_testkit::golden::logs().join(EVENTS_LOG),
        Listed::Findings => hive_testkit::golden::samples::Sample::Findings.folder(),
        _ => hive_testkit::mock_api::seed::folder(),
    }
}

/// The log of the events of the property is one that the store takes line by line, so that the
/// property compares two servers that hold one log.
#[test]
fn the_store_holds_every_line_of_the_log_of_the_events_of_the_property() {
    let folder = log_of(Listed::Events);
    let log = GoldenLog::read(&folder)
        .unwrap_or_else(|why| panic!("the golden log {} reads: {why}", folder.display()));
    let lines = log.len();
    let logged = Logged::new(Arc::new(log), store_id(), lines);
    let kept_out: Vec<usize> = logged
        .positions
        .iter()
        .enumerate()
        .filter(|(_, position)| position.is_none())
        .map(|(index, _)| index + 1)
        .collect();
    assert_eq!(
        kept_out,
        Vec::<usize>::new(),
        "the store keeps these lines of {} out, so the property would compare two logs: name another log in EVENTS_LOG",
        folder.display()
    );
}

/// A page token that no page of the server made, on every list that pages, and a project that
/// names nothing on every route that takes a project: each is `400 bad_parameter`, named. A route
/// of a resource that this build does not serve, a command among them, is `501 not_built` whatever
/// its query and its body, as the check expects of such a server, but for a command that needs the
/// setting steer: the door refuses it first while that is off, as it is here. Those resources are every one that
/// is neither served nor reserved, as the server's list of what it serves gives them, so that a
/// resource that a contract change adds before the server serves it is held here, also one that has
/// commands alone. The set follows `SERVES` and holds no floor of what is served:
/// `every_route_answers_the_golden_views_of_each_checkpoint` asks every resource of `SERVES` for an
/// answer.
#[test]
fn a_token_that_no_page_made_and_an_unknown_project_are_refused_on_every_route() {
    let (_mock, mut served, _home) = servers(&hive_testkit::mock_api::seed::folder());
    let unknown = projects_of(&served).pop().expect("an unknown project");
    let mut unserved = BTreeSet::new();
    for route in ROUTES {
        let takes = |name: &str| route.query.params.iter().any(|param| param.name == name);
        let (method, path) = (route.method.name(), route.example_path());
        if !SERVES.contains(&route.resource) {
            // The command has neither the header that names it nor a body: nobody comes to read them.
            let answer = served.ask(method, &format!("{path}?next=p.1.x&project={unknown}"), b"");
            let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
            let (status, error) = if needs_setting(route) {
                (422, ErrorCode::CommandRefused)
            } else {
                (501, ErrorCode::NotBuilt)
            };
            assert_eq!(
                (answer.status, problem.error, problem.parameter.as_deref()),
                (status, error, None),
                "{method} {path}"
            );
            unserved.insert(route.resource.name());
            continue;
        }
        if method != "GET" {
            continue;
        }
        if takes("next") {
            let answer = served.ask("GET", &format!("{path}?next=p.1.x"), b"");
            let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
            assert_eq!(
                (answer.status, problem.error, problem.parameter.as_deref()),
                (400, ErrorCode::BadParameter, Some("next")),
                "{path}"
            );
        }
        if takes("project") {
            let answer = served.ask("GET", &format!("{path}?project={unknown}"), b"");
            let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
            assert_eq!(
                (answer.status, problem.error, problem.parameter.as_deref()),
                (400, ErrorCode::BadParameter, Some("project")),
                "{path}"
            );
        }
    }
    let not_served: BTreeSet<&str> = Resource::ALL
        .into_iter()
        .filter(|resource| !resource.reserved() && !SERVES.contains(resource))
        .map(Resource::name)
        .collect();
    assert_eq!(
        unserved, not_served,
        "the resources whose routes this build does not serve"
    );
}
