//! The daemon without a socket: one request in, one answer out.
//!
//! Every request passes the door of the API (`hive_api::contract::door::admit`), whatever its
//! path, so its four rules hold for a hook as for a route. What passed goes one of two ways:
//!
//! - **A hook**, `POST /hooks/<harness>`, with the harness's own input as its body. The adapter of
//!   that harness reads it into events, the ingest appends them, the projections catch up, and
//!   the answer is what the harness reads as the answer to its hook. The path is no route of the
//!   API: its body and its answer are the harness's own, and no client of the API asks it. After
//!   the door it is answered in the order of a route: the path, where a harness that no adapter
//!   reads is `404 not_found` whatever the method, and a method other than `POST` is `405` with
//!   `Allow: POST`; the query, which a hook does not take (`400 bad_parameter`); and the body, of
//!   at most [`HOOK_MOST`] bytes (`413 body_too_large`).
//! - **A route of the API**, which the server of `hive-api` answers from the projections.
//!
//! A hook is answered after its events are in the log and in the tree, so a read that follows the
//! answer sees them. The hub is held by one lock, which makes it the one writer of the store. The
//! walking skeleton writes to the store in memory: nothing outlives the daemon until block B08
//! brings the database.
//!
//! A reading that an adapter skipped, with why, is said on the daemon's standard error, one line
//! for each, and nothing of the input with it but the name of a point. The hub hands its lines to
//! the writer of diagnostics (`diagnostics.rs`) and writes none itself, so that no request waits
//! on a standard error that nobody reads. An input of a point that the adapter does not read is
//! said once for each harness and point, for the life of the daemon, since such a point may come
//! with every call of a tool. Any other skip is said each time. The hook is answered all the
//! same: a harness goes on whatever Hive could not read, and the person sees what Hive did not
//! take.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_adapter::{Adapter, Cx, Input, Known, ObserveError, Skipped, Tree as SessionTree};
use hive_api::contract::cursor::Cursor;
use hive_api::contract::door::{Asked, Door, admit, headers};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::routes::Method;
use hive_api::server::{self, Answer, InstallationFacts, State};
use hive_core::clock::{Clock, Entropy};
use hive_core::event::Source;
use hive_core::id::{ExternalId, ProjectId, ReportedName, SessionId};
use hive_core::spine::{EndCause, Project, ProjectFields};
use hive_rules::contract::Answer as RuleAnswer;
use hive_store::contract::{Position, Reader, Store, catch_up};
use hive_store::ingest::Ingest;
use hive_store::projections::tree::Tree;

use super::diagnostics::Diagnostics;

/// The path under which a hook is posted, before the name of its harness.
pub const HOOKS: &str = "/hooks/";

/// The most bytes of the input of a hook that the daemon reads.
pub const HOOK_MOST: usize = 8 * 1024 * 1024;

/// The name of the project that the home keeps for a folder that no project declares.
pub const UNFILED: &str = "unfiled";

/// One request, as the socket read it.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The method.
    pub method: &'a str,
    /// The path, without the query.
    pub path: &'a str,
    /// The query, without its `?`, or empty.
    pub query: &'a str,
    /// The headers, by name and value, in their order.
    pub headers: &'a [(&'a str, &'a str)],
    /// The body.
    pub body: &'a [u8],
}

/// The daemon of one home, over one store.
pub struct Hub<S: Store> {
    store: S,
    reader: S::Reader,
    tree: Tree,
    reached: Option<Position>,
    ingest: Ingest,
    projects: Vec<Project>,
    adapters: Vec<Arc<dyn Adapter>>,
    door: Door,
    installation: InstallationFacts,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    /// Where each reading that an adapter skipped is said: the writer of diagnostics.
    diagnostics: Diagnostics,
    /// The points that an adapter does not read that the hub said, each with its harness.
    said: BTreeSet<(String, ReportedName)>,
}

/// What the hub is made of.
pub struct Parts<S: Store> {
    /// The store.
    pub store: S,
    /// The ingest of the home.
    pub ingest: Ingest,
    /// The adapters, one for each harness that the daemon reads.
    pub adapters: Vec<Arc<dyn Adapter>>,
    /// The door of the API.
    pub door: Door,
    /// What the daemon says of its installation: its node, its person and its zone. The rest of
    /// what `GET /v1/installation` gives is the server's own.
    pub installation: InstallationFacts,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// The source of randomness.
    pub entropy: Arc<dyn Entropy>,
    /// The writer of diagnostics, to which the hub hands what it says.
    pub diagnostics: Diagnostics,
}

impl<S: Store> Hub<S>
where
    S::Reader: Reader,
{
    /// A hub over a store, with its projections rebuilt from what the store holds.
    pub fn new(parts: Parts<S>) -> Self {
        let reader = parts.store.reader();
        let mut hub = Self {
            store: parts.store,
            reader,
            tree: Tree::default(),
            reached: None,
            projects: vec![unfiled(parts.ingest.home().unfiled)],
            ingest: parts.ingest,
            adapters: parts.adapters,
            door: parts.door,
            installation: parts.installation,
            clock: parts.clock,
            entropy: parts.entropy,
            diagnostics: parts.diagnostics,
            said: BTreeSet::new(),
        };
        hub.catch_up();
        hub
    }

    /// The door of the API, through which the socket passes the head of a request before it reads
    /// the body (the module doc of `listen.rs`, The serving).
    pub fn door(&self) -> &Door {
        &self.door
    }

    /// Hands what the hub says to a writer of diagnostics of its own, and gives the queue of that
    /// writer, which a test reads (`Queue::taken`).
    #[cfg(test)]
    fn own_queue(&mut self) -> super::diagnostics::Queue {
        let (diagnostics, queue) = Diagnostics::new();
        self.diagnostics = diagnostics;
        queue
    }

    /// Answers one request.
    pub fn handle(&mut self, request: &Request<'_>) -> Answer {
        let asked = Asked {
            method: request.method,
            path: request.path,
            headers: request.headers,
        };
        let passed = match admit(&self.door, &asked) {
            Ok(passed) => passed,
            Err(code) => return server::refuse(code),
        };
        if let Some(harness) = passed.path().strip_prefix(HOOKS) {
            return self.hook(passed.method(), harness, request.query, request.body);
        }
        let cursor = self.cursor();
        let state = State {
            installation: &self.installation,
            tree: &self.tree,
            projects: &self.projects,
            cursor: &cursor,
            at: self.clock.now(),
        };
        server::answer(passed, request.query, request.body, &state)
    }

    /// Takes the input of one hook of a harness, and gives what the harness reads as its answer.
    fn hook(&mut self, method: &str, harness: &str, query: &str, body: &[u8]) -> Answer {
        let adapter = self
            .adapters
            .iter()
            .find(|adapter| adapter.declaration().harness.as_str() == harness)
            .cloned();
        let Some(adapter) = adapter else {
            return refused(
                ErrorCode::NotFound,
                "No adapter reads a harness of this name.",
            );
        };
        if method != "POST" {
            return server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, "A hook is posted."),
                &[Method::Post],
            );
        }
        if !query.is_empty() {
            return refused(ErrorCode::BadParameter, "A hook takes no query.");
        }
        if body.len() > HOOK_MOST {
            return refused(ErrorCode::BodyTooLarge, "The input of a hook is too large.");
        }
        let known = KnownSessions { tree: &self.tree };
        let cx = Cx::new(
            self.installation.node,
            self.clock.as_ref(),
            self.entropy.as_ref(),
            &known,
        );
        let observed = match adapter.observe(Input::new(&Source::Hook, body), &cx) {
            Ok(observed) => observed,
            Err(ObserveError::NotMySource) => {
                return refused(
                    ErrorCode::NotFound,
                    "The adapter of this harness reads no hook.",
                );
            }
            Err(_) => return refused(ErrorCode::Internal, "The adapter did not take the hook."),
        };
        for skipped in &observed.skipped {
            // A point that the adapter does not read is said once (the module doc).
            if let Skipped::PointNotRead { point } = skipped
                && !self.said.insert((harness.to_owned(), point.clone()))
            {
                continue;
            }
            self.diagnostics.say(skip_line(harness, skipped));
        }
        let taken = self.ingest.take(
            observed.events,
            &self.tree,
            &mut self.store,
            self.clock.as_ref(),
            self.entropy.as_ref(),
        );
        if taken.is_err() {
            return refused(ErrorCode::Internal, "The log could not be written.");
        }
        self.catch_up();
        // The skeleton runs no rule. A hook that waits is answered as the rules answer where no
        // rule matches, and a hook that waits for nothing is answered with nothing.
        let reply = observed.ask.map_or_else(Vec::new, |ask| {
            adapter.reply(ask.point, &RuleAnswer::go_on(), observed.tested.as_ref())
        });
        Answer {
            status: 200,
            headers: headers(200, &[]),
            body: reply,
        }
    }

    /// Brings the projections up to the log.
    fn catch_up(&mut self) {
        if let Ok(reached) = catch_up(&mut self.tree, &self.reader, self.reached.as_ref()) {
            self.reached = reached.or(self.reached);
        }
    }

    /// The cursor of the last event that the projections reflect: the text of its position in the
    /// store, which is the cursor of the API (block B04). Before its first event the store has no
    /// position, and the cursor of an answer over an empty log is the server's own: the id of the
    /// store and the change 0, which no position of a store holds (`contract/cursor.rs`).
    fn cursor(&self) -> Cursor {
        let text = self.reached.map_or_else(
            || format!("{}.0", self.reader.store()),
            |position| position.to_string(),
        );
        Cursor::try_from(text)
            .unwrap_or_else(|_| unreachable!("a position or the id of a store makes a cursor"))
    }
}

/// The project that the home keeps for a folder that no project declares: the one project of the
/// project tree until block B09 reads the projects of the person.
fn unfiled(id: ProjectId) -> Project {
    let name = UNFILED
        .parse()
        .unwrap_or_else(|_| unreachable!("the name of the unfiled project reads"));
    Project::new(ProjectFields {
        id,
        name,
        parent: None,
        sealed: false,
    })
    .unwrap_or_else(|_| unreachable!("a project at the top of the tree is a project"))
}

fn refused(code: ErrorCode, message: &str) -> Answer {
    server::problem(&Problem::new(code, message), &[])
}

/// The line that the daemon says for a reading that the adapter of `harness` skipped: what it was
/// and why, in the adapter's words, and no text of the input but the name of a point.
fn skip_line(harness: &str, skipped: &Skipped) -> String {
    let why = match skipped {
        Skipped::PointNotRead { point } => {
            return format!(
                "hive daemon: a hook of {harness} was skipped: the adapter does not read the point {point}, and later hooks at it are skipped without a word"
            );
        }
        Skipped::BadId { what } => format!("{what} is no external id"),
        Skipped::Unreadable { what } => format!("{what} is not read"),
        Skipped::NoId { what } => format!("no id could be made for {what}"),
        other => format!("{other:?}"),
    };
    format!("hive daemon: a hook of {harness} was skipped in part: {why}")
}

/// What the daemon knows of the sessions, for an adapter: those that Hive launched and ended, and
/// those whose start the log holds.
///
/// Hive launches no session and ends none before block B32, so the daemon knows none. The tree
/// holds the sessions that the person started by hand too, but the contract asks for the sessions
/// that Hive launched, and an adapter, or a later block, may read a tree that it is given as a
/// launch. So a session is answered `None` whatever the tree holds of it, and the adapter derives
/// the tree of a session started by hand from the harness's own id of it. Whether a session
/// started is the tree's to answer, for a session by hand as for any: the log holds its start.
struct KnownSessions<'t> {
    tree: &'t Tree,
}

impl Known for KnownSessions<'_> {
    /// Hive launches no session before block B32.
    fn session(&self, _harness_id: &ExternalId) -> Option<SessionTree> {
        None
    }

    /// Hive ends no session before block B32.
    fn ended(&self, _session: SessionId) -> Option<EndCause> {
        None
    }

    /// The log holds a start of the session, as the tree reads it. A hook is taken whole, the tree
    /// caught up, before the next is read, so the start of one hook is held at the next.
    fn started(&self, session: SessionId) -> bool {
        self.tree.started(session)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use hive_adapter::Known;
    use hive_api::contract::cursor::Cursor;
    use hive_api::contract::document::document;
    use hive_api::contract::door::{Door, Token};
    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_api::contract::resource::Resource;
    use hive_api::contract::routes::ROUTES;
    use hive_api::contract::views::{ApiVersion, Installation, One, Page, RunTree, RunView};
    use hive_api::contract::{MAJOR, REVISION};
    use hive_api::server::{Answer, InstallationFacts, SERVES};
    use hive_claude::adapter::{ClaudeCode, harness};
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId};
    use hive_core::spine::{Agent, AgentOutcome, check_agents};
    use hive_core::time::{Duration, Timestamp};
    use hive_store::contract::{MemoryStore, Reader, StoreId};
    use hive_store::ingest::{Home, Ingest};

    use super::{HOOK_MOST, Hub, KnownSessions, Parts, Request};
    use crate::cli::tree::render;
    use crate::daemon::diagnostics::Diagnostics;

    const PORT: u16 = 4317;

    fn hub(clock: &Arc<SimulatedClock>) -> (Hub<MemoryStore>, String) {
        hub_of(clock, 7)
    }

    /// A hub whose ids come from the source of randomness of `seed`.
    fn hub_of(clock: &Arc<SimulatedClock>, seed: u64) -> (Hub<MemoryStore>, String) {
        let entropy = Arc::new(SeededEntropy::new(seed));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let token = Token::from_bytes([7; 32]);
        let bearer = format!("Bearer {}", token.as_str());
        let hub = Hub::new(Parts {
            store: MemoryStore::new(StoreId::new(made())),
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
            clock: Arc::clone(clock) as _,
            entropy,
            // A test that reads what the hub says gives it a queue of its own (`own_queue`).
            diagnostics: Diagnostics::new().0,
        });
        (hub, bearer)
    }

    fn start() -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000).expect("a time")
    }

    fn seconds(n: u64) -> Duration {
        Duration::from_millis(n * 1000).expect("a duration")
    }

    fn host() -> String {
        format!("127.0.0.1:{PORT}")
    }

    /// Asks the hub with the host of the daemon and `bearer`, and nothing else in the head.
    fn ask(
        hub: &mut Hub<MemoryStore>,
        bearer: &str,
        method: &str,
        path: &str,
        body: &str,
    ) -> (u16, Vec<u8>) {
        let host = host();
        let answer = ask_with(
            hub,
            &[("Host", &host), ("Authorization", bearer)],
            method,
            path,
            body.as_bytes(),
        );
        (answer.status, answer.body)
    }

    /// Asks the hub with these headers. A query comes after the path, as a client writes it.
    fn ask_with(
        hub: &mut Hub<MemoryStore>,
        headers: &[(&str, &str)],
        method: &str,
        target: &str,
        body: &[u8],
    ) -> Answer {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        hub.handle(&Request {
            method,
            path,
            query,
            headers,
            body,
        })
    }

    /// The code of a refusal, or `None` for an answer whose body is no problem, so that a request
    /// that passed where it should have been refused fails its assertion with its case.
    fn code(answer: &Answer) -> Option<ErrorCode> {
        serde_json::from_slice::<Problem>(&answer.body)
            .ok()
            .map(|problem| problem.error)
    }

    fn header<'a>(answer: &'a Answer, name: &str) -> Option<&'a str> {
        answer
            .headers
            .iter()
            .find(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn held(hub: &Hub<MemoryStore>) -> u64 {
        hub.reader.counts().expect("the store counts").held
    }

    /// The body of a `GET` that is answered `200`.
    fn got(hub: &mut Hub<MemoryStore>, bearer: &str, target: &str) -> Vec<u8> {
        let (status, body) = ask(hub, bearer, "GET", target, "");
        assert_eq!(
            status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&body)
        );
        body
    }

    /// The answer of a `GET` that is answered `200`, read as the type that the caller names.
    macro_rules! get {
        ($hub:expr, $bearer:expr, $target:expr $(,)?) => {{
            let target: &str = &$target;
            serde_json::from_slice(&got($hub, $bearer, target))
                .unwrap_or_else(|why| panic!("GET {target}: {why}"))
        }};
    }

    fn session_start(id: &str) -> String {
        format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{id}","cwd":"/work/shop","source":"startup"}}"#
        )
    }

    fn worker(event: &str, session: &str, agent: &str, kind: &str) -> String {
        format!(
            r#"{{"hook_event_name":"{event}","session_id":"{session}","agent_id":"{agent}","agent_type":"{kind}"}}"#
        )
    }

    /// Posts each hook, a second apart on the clock, and holds each to an empty answer.
    fn post(hub: &mut Hub<MemoryStore>, bearer: &str, clock: &SimulatedClock, hooks: &[String]) {
        for hook in hooks {
            let (status, body) = ask(hub, bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            clock.advance(seconds(1));
        }
    }

    fn newest_tree(hub: &mut Hub<MemoryStore>, bearer: &str) -> RunTree {
        let runs: Page<RunView> = get!(hub, bearer, "/v1/runs");
        let run = runs.items[0].run.id;
        let tree: One<RunTree> = get!(hub, bearer, format!("/v1/runs/{run}/tree"));
        tree.item
    }

    /// The path of the skeleton without a socket: four hooks of one coordinator and two workers
    /// go in, and the tree that `hive tree` prints comes out.
    #[test]
    fn hooks_of_one_coordinator_and_two_workers_print_the_tree() {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(start));
        let (mut hub, bearer) = hub(&clock);
        let second = Duration::from_millis(1000).expect("a second");
        for hook in [
            r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop","source":"startup"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"coordinator","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"coordinator","agent_id":"a2","agent_type":"reviewer"}"#,
            r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#,
            r#"{"hook_event_name":"SubagentStop","session_id":"coordinator","agent_id":"a1"}"#,
        ] {
            let (status, body) = ask(&mut hub, &bearer, "POST", "/hooks/claude-code", hook);
            assert_eq!((status, body.as_slice()), (200, &b""[..]), "{hook}");
            clock.advance(second);
        }
        let (status, body) = ask(&mut hub, &bearer, "GET", "/v1/runs", "");
        assert_eq!(status, 200);
        let runs: Page<RunView> = serde_json::from_slice(&body).expect("a page of runs");
        let run = runs.items[0].run.id;
        let (status, body) = ask(
            &mut hub,
            &bearer,
            "GET",
            &format!("/v1/runs/{run}/tree"),
            "",
        );
        assert_eq!(status, 200);
        let tree: One<RunTree> = serde_json::from_slice(&body).expect("a tree");
        assert_eq!(
            render(&tree.item),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator  claude-code  g1  starting\n\
             \x20 |- explore   in-session       done\n\
             \x20 `- reviewer  in-session       running\n"
        );
        let (status, _) = ask(&mut hub, "Bearer wrong", "POST", "/hooks/claude-code", "{}");
        assert_eq!(status, 401);
        let (status, _) = ask(&mut hub, &bearer, "GET", "/v1/agents", "");
        assert_eq!(status, 501);
    }

    /// A session that the person started is in the tree, and still no session that Hive launched:
    /// the daemon answers `None` for it, as the contract of an adapter asks, and the adapter
    /// derives its tree by hand, so a later hook of it lands in the run that its start opened.
    #[test]
    fn a_session_started_by_hand_is_no_session_that_hive_launched() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
            ],
        );
        let id = ExternalId::from_reported("coordinator").expect("an external id");
        let (run, _, session) = hub
            .tree
            .session_of(&harness(), &id)
            .expect("the tree holds the session that the person started");
        let known = KnownSessions { tree: &hub.tree };
        assert_eq!(known.session(&id), None, "no session that Hive launched");
        assert_eq!(known.ended(session), None, "no session that Hive ended");
        assert!(
            known.started(session),
            "a session whose start the log holds"
        );
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(tree.run.run.id, run);
        assert_eq!(tree.agents.len(), 2, "the coordinator and its worker");
    }

    /// A session starts once. Claude Code reports the start of a session again when it compacts
    /// it, with the folder that the session moved to by a `cd`: the session keeps the folder of
    /// its first start, the log holds no second start, and the store counts no difference.
    #[test]
    fn a_compact_start_after_a_cd_keeps_the_folder_of_the_first_start() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let id = ExternalId::from_reported("coordinator").expect("an external id");
        let (_, agent, _) = hub
            .tree
            .session_of(&harness(), &id)
            .expect("the tree holds the session that the person started");
        let folder = |hub: &Hub<MemoryStore>| {
            let sessions = hub.tree.sessions(agent);
            assert_eq!(sessions.len(), 1, "one session of the coordinator");
            sessions[0].placement.workspace()
        };
        let first = (folder(&hub), held(&hub));
        let compacted = r#"{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"/work/shop/app","source":"compact"}"#;
        post(&mut hub, &bearer, &clock, &[compacted.to_owned()]);
        let counts = hub.reader.counts().expect("the store counts");
        assert_eq!(
            counts.differing, 0,
            "a compaction of a session that started is no second start of it"
        );
        assert_eq!((folder(&hub), held(&hub)), first);
    }

    /// The reviewer's folder: a deep folder of Cyrillic names, 65 characters and 312 once
    /// percent-encoded, which no external id holds. Its session opens its run, and nothing of its
    /// hooks is skipped.
    #[test]
    fn a_session_in_a_deep_folder_of_any_script_opens_its_run() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        let folder = "/home/user/Документи/Проекти/Клиентски портал/фронтенд/компоненти";
        let started = format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"coordinator","cwd":"{folder}","source":"startup"}}"#
        );
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                started,
                worker("SubagentStart", "coordinator", "a1", "Explore"),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(tree.agents.len(), 2, "the coordinator and its worker");
        assert_eq!(said.taken(), "", "nothing of the two hooks was skipped");
    }

    /// Each reading that an adapter skips is said with why, one line each: here a point that the
    /// adapter does not read yet, and a start that names no folder.
    #[test]
    fn each_reading_that_an_adapter_skips_is_said_with_why() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                r#"{"hook_event_name":"UserPromptSubmit","session_id":"coordinator","prompt":"x"}"#
                    .to_owned(),
                no_folder("coordinator"),
            ],
        );
        let text = said.taken();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "hive daemon: a hook of claude-code was skipped: the adapter does not read the point UserPromptSubmit, and later hooks at it are skipped without a word",
                NO_FOLDER_LINE,
            ]
        );
        assert!(text.ends_with('\n'), "each line ends: {text:?}");
    }

    /// What the hub says of a start that names no folder.
    const NO_FOLDER_LINE: &str = "hive daemon: a hook of claude-code was skipped in part: a start of a session that names no folder is not read";

    /// The input of a start of the session `id` that names no folder.
    fn no_folder(id: &str) -> String {
        format!(r#"{{"hook_event_name":"SessionStart","session_id":"{id}","source":"startup"}}"#)
    }

    /// A point that the adapter does not read may come with every call of a tool: the hub says it
    /// once for each harness and point, for the life of the daemon, and any other skip each time.
    #[test]
    fn a_point_not_read_yet_is_said_once_and_any_other_skip_each_time() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let said = hub.own_queue();
        let at = |point: &str| {
            format!(
                r#"{{"hook_event_name":"{point}","session_id":"coordinator","cwd":"/work/shop"}}"#
            )
        };
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                at("Stop"),
                at("Stop"),
                at("PreToolUse"),
                no_folder("one"),
                at("Stop"),
                at("PreToolUse"),
                no_folder("one"),
                at("Notification"),
            ],
        );
        let line = |point: &str| {
            format!(
                "hive daemon: a hook of claude-code was skipped: the adapter does not read the point {point}, and later hooks at it are skipped without a word"
            )
        };
        assert_eq!(
            said.taken().lines().collect::<Vec<_>>(),
            [
                line("Stop"),
                line("PreToolUse"),
                NO_FOLDER_LINE.to_owned(),
                NO_FOLDER_LINE.to_owned(),
                line("Notification"),
            ],
            "each point that the adapter does not read is said at its first hook alone, and a start that names no folder at each"
        );
    }

    /// A request that the door refuses: what is wrong with it, its method, its headers, and the
    /// status and the code of its refusal.
    type Refusal<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>, u16, ErrorCode);

    #[test]
    fn a_hook_passes_the_four_rules_of_the_door() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let hook = session_start("coordinator");
        let host = host();
        let other_name = format!("page.test:{PORT}");
        let other_port = format!("127.0.0.1:{}", PORT + 1);
        let page = format!("http://127.0.0.1:{}", PORT + 1);
        let cases: [Refusal<'_>; 10] = [
            (
                "a Host of another name",
                "POST",
                vec![("Host", &other_name), ("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "a Host of another port",
                "POST",
                vec![("Host", &other_port), ("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "no Host",
                "POST",
                vec![("Authorization", &bearer)],
                403,
                ErrorCode::HostRefused,
            ),
            (
                "a page of another port",
                "POST",
                vec![
                    ("Host", &host),
                    ("Origin", &page),
                    ("Authorization", &bearer),
                ],
                403,
                ErrorCode::OriginRefused,
            ),
            (
                "a request of another site",
                "POST",
                vec![
                    ("Host", &host),
                    ("Sec-Fetch-Site", "cross-site"),
                    ("Authorization", &bearer),
                ],
                403,
                ErrorCode::OriginRefused,
            ),
            (
                "no credential",
                "POST",
                vec![("Host", &host)],
                401,
                ErrorCode::TokenMissing,
            ),
            (
                "a credential of another scheme",
                "POST",
                vec![("Host", &host), ("Authorization", "Basic aGl2ZQ==")],
                401,
                ErrorCode::TokenMissing,
            ),
            (
                "a token that the daemon does not know",
                "POST",
                vec![("Host", &host), ("Authorization", "Bearer wrong")],
                401,
                ErrorCode::TokenRefused,
            ),
            (
                "a method that the API does not take",
                "PUT",
                vec![("Host", &host), ("Authorization", &bearer)],
                405,
                ErrorCode::MethodNotAllowed,
            ),
            (
                "a method that the path of a hook does not take",
                "GET",
                vec![("Host", &host), ("Authorization", &bearer)],
                405,
                ErrorCode::MethodNotAllowed,
            ),
        ];
        let mut answers = Vec::new();
        for (case, method, headers, status, error) in &cases {
            let answer = ask_with(
                &mut hub,
                headers,
                method,
                "/hooks/claude-code",
                hook.as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (*status, Some(*error)),
                "a hook with {case} is refused at the door"
            );
            assert_eq!(held(&hub), 0, "a hook with {case} writes nothing");
            answers.push((*case, answer));
        }
        let header_of = |case: &str, name: &str| {
            answers
                .iter()
                .find(|(named, _)| *named == case)
                .and_then(|(_, answer)| header(answer, name))
                .map(str::to_owned)
        };
        assert_eq!(
            header_of("no credential", "WWW-Authenticate").as_deref(),
            Some("Bearer")
        );
        assert_eq!(
            header_of("a method that the API does not take", "Allow").as_deref(),
            Some("GET, POST")
        );
        assert_eq!(
            header_of("a method that the path of a hook does not take", "Allow").as_deref(),
            Some("POST"),
            "the path of a hook takes POST alone"
        );
        let answer = ask_with(
            &mut hub,
            &[
                ("host", &format!("LOCALHOST:{PORT}")),
                ("Origin", &format!("http://localhost:{PORT}")),
                ("Sec-Fetch-Site", "same-origin"),
                ("authorization", &bearer),
            ],
            "POST",
            "/hooks/claude-code",
            hook.as_bytes(),
        );
        assert_eq!(
            answer.status,
            200,
            "a hook that keeps the four rules is taken: {}",
            String::from_utf8_lossy(&answer.body)
        );
        assert!(held(&hub) > 0, "a hook that is taken writes its events");
    }

    #[test]
    fn a_hook_of_a_harness_without_an_adapter_is_not_found() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let hook = session_start("coordinator");
        let host = host();
        for (method, path) in [
            ("POST", "/hooks/no-such-harness"),
            ("GET", "/hooks/no-such-harness"),
            ("POST", "/hooks/"),
            ("POST", "/hooks/claude-code/start"),
            ("POST", "/hooks/Claude-Code"),
            ("POST", "/hooks"),
        ] {
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                method,
                path,
                hook.as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (404, Some(ErrorCode::NotFound)),
                "{method} {path} names no adapter"
            );
        }
        assert_eq!(held(&hub), 0, "a hook that no adapter reads writes nothing");
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code?from=test",
            hook.as_bytes(),
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadParameter)),
            "a hook takes no query"
        );
        assert_eq!(held(&hub), 0, "a hook with a query writes nothing");
    }

    #[test]
    fn a_hook_larger_than_the_bound_is_refused() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        // JSON takes white space after its value, so a hook grows to any length and still reads.
        let padded = |length: usize| {
            let mut hook = session_start("coordinator").into_bytes();
            hook.resize(length, b' ');
            hook
        };
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code",
            &padded(HOOK_MOST + 1),
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (413, Some(ErrorCode::BodyTooLarge)),
            "a hook one byte past HOOK_MOST is refused"
        );
        assert_eq!(held(&hub), 0, "a hook past the bound writes nothing");
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "POST",
            "/hooks/claude-code",
            &padded(HOOK_MOST),
        );
        assert_eq!(answer.status, 200, "a hook of HOOK_MOST bytes is taken");
        assert_eq!(
            newest_tree(&mut hub, &bearer).sessions.len(),
            1,
            "the session of a hook of HOOK_MOST bytes is in the tree"
        );
    }

    #[test]
    fn a_route_that_is_not_served_is_not_built() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        for route in ROUTES {
            let path = route.example_path();
            let method = route.method.name();
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                method,
                &path,
                b"",
            );
            if SERVES.contains(&route.resource) {
                assert_ne!(
                    answer.status, 501,
                    "{method} {path} is a route of a resource that the daemon serves"
                );
            } else {
                assert_eq!(
                    (answer.status, code(&answer)),
                    (501, Some(ErrorCode::NotBuilt)),
                    "{method} {path} is a route of a resource that the daemon does not serve"
                );
            }
        }
        // A route that is not served is answered before its query, which a route that is served
        // reads first.
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/agents?colour=red",
            b"",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (501, Some(ErrorCode::NotBuilt)),
            "a route that is not served"
        );
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/runs?colour=red",
            b"",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadParameter)),
            "a route that is served reads its query"
        );
    }

    /// Every answer of the daemon to a route stands under the operation of that route in the
    /// document of the API: its status, and for a refusal its code under that status. A route of
    /// a resource that the daemon does not serve yet answers `501 not_built`, which the document
    /// lists for every route.
    #[test]
    fn every_answer_to_a_route_stands_under_its_operation_in_the_document() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let document = document();
        let mut undocumented = Vec::new();
        for route in ROUTES {
            let method = route.method.name();
            let (status, body) = ask(&mut hub, &bearer, method, &route.example_path(), "");
            let answer = &document["paths"][route.path][method.to_lowercase()]["responses"]
                [status.to_string()];
            let listed = match serde_json::from_slice::<Problem>(&body) {
                Ok(problem) => {
                    let code = serde_json::to_value(problem.error).expect("a code writes");
                    answer["x-hive-codes"]
                        .as_array()
                        .is_some_and(|codes| codes.contains(&code))
                }
                Err(_) => answer.is_object(),
            };
            if !listed {
                undocumented.push(format!("{method} {} -> {status}", route.path));
            }
        }
        assert!(
            undocumented.is_empty(),
            "the document lists no such answer under the operation: {undocumented:?}"
        );
    }

    #[test]
    fn the_installation_names_what_is_served() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let host = host();
        let installation: Installation = get!(&mut hub, &bearer, "/v1/installation");
        let mut answered = BTreeSet::new();
        for route in ROUTES {
            let answer = ask_with(
                &mut hub,
                &[("Host", &host), ("Authorization", &bearer)],
                route.method.name(),
                &route.example_path(),
                b"",
            );
            if answer.status != 501 {
                answered.insert(route.resource);
            }
        }
        assert_eq!(
            installation.serves.iter().copied().collect::<BTreeSet<_>>(),
            answered,
            "GET /v1/installation names the resources whose routes the daemon answers"
        );
        assert_eq!(
            installation.reserved,
            Resource::ALL
                .into_iter()
                .filter(|resource| resource.reserved())
                .collect::<Vec<_>>(),
            "GET /v1/installation names the resources that are reserved"
        );
        let facts = &hub.installation;
        assert_eq!(
            (
                installation.node,
                installation.person,
                installation.zone.as_str()
            ),
            (facts.node, facts.person, facts.zone.as_str()),
            "the node, the person and the zone are what the daemon says of its installation"
        );
        assert_eq!(
            (installation.api, installation.build.as_str()),
            (
                ApiVersion {
                    major: MAJOR,
                    revision: REVISION
                },
                env!("CARGO_PKG_VERSION")
            ),
            "the versions of the API and of the build are those of this build"
        );
    }

    #[test]
    fn the_first_answer_has_a_cursor() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut one, bearer) = hub_of(&clock, 7);
        let (mut other, _) = hub_of(&clock, 8);
        let first: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert!(first.items.is_empty(), "the log of a new daemon is empty");
        let again: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert_eq!(
            first.cursor, again.cursor,
            "the cursor of an empty log stands until an event comes"
        );
        let of_other: Page<RunView> = get!(&mut other, &bearer, "/v1/runs");
        assert_ne!(
            first.cursor, of_other.cursor,
            "the cursor of an empty log tells its store apart from another"
        );
        post(&mut one, &bearer, &clock, &[session_start("coordinator")]);
        let after: Page<RunView> = get!(&mut one, &bearer, "/v1/runs");
        assert_ne!(
            first.cursor, after.cursor,
            "the cursor moves with the first event"
        );
        let position = one.reached.expect("the tree reflects an event");
        assert_eq!(
            Some(after.cursor),
            Cursor::try_from(position.to_string()).ok(),
            "the cursor of a log with events is the position of the store"
        );
    }

    #[test]
    fn the_tree_of_an_unknown_run_is_not_found() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let known = newest_tree(&mut hub, &bearer).run.run.id;
        let unknown: RunId = "019af463-8f9b-7001-8203-040506070809"
            .parse()
            .expect("a run id");
        assert_ne!(known, unknown);
        for target in [
            format!("/v1/runs/{unknown}/tree"),
            format!("/v1/runs/{unknown}"),
        ] {
            let (status, body) = ask(&mut hub, &bearer, "GET", &target, "");
            let problem: Problem = serde_json::from_slice(&body).expect("a problem");
            assert_eq!(
                (status, problem.error),
                (404, ErrorCode::NotFound),
                "GET {target} names a run that the log does not hold"
            );
        }
        let (status, body) = ask(&mut hub, &bearer, "GET", "/v1/runs/run-7/tree", "");
        let problem: Problem = serde_json::from_slice(&body).expect("a problem");
        assert_eq!(
            (status, problem.error),
            (400, ErrorCode::BadParameter),
            "an id that does not read is refused before the route looks for it"
        );
    }

    #[test]
    fn an_agent_in_its_parents_session_counts_from_its_start() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                worker("SubagentStart", "coordinator", "a2", "reviewer"),
                worker("SubagentStop", "coordinator", "a1", "Explore"),
                worker("SubagentStop", "coordinator", "forked", ""),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        let at = |second: i64| {
            Timestamp::from_unix_millis(start().unix_millis() + second * 1000).expect("a time")
        };
        let starts: Vec<(&str, Option<Timestamp>, Duration)> = tree
            .agents
            .iter()
            .map(|view| (view.agent.name.as_str(), view.started_at, view.time.total))
            .collect();
        // The answer comes at second 5: the session of the coordinator started at 0, the explorer
        // started at 1 and ended at 3, and the reviewer started at 2 and goes on.
        assert_eq!(
            starts,
            [
                ("coordinator", Some(at(0)), seconds(5)),
                ("explore", Some(at(1)), seconds(2)),
                ("reviewer", Some(at(2)), seconds(3)),
            ],
            "an agent in its parent's session counts its start and its time from its agent.started"
        );
        assert_eq!(tree.run.agent_time, seconds(10));
        assert!(
            tree.agents
                .iter()
                .all(|view| view.time.waiting == view.time.total),
            "the skeleton counts no time in a model or a tool"
        );
    }

    /// A worker hosted in its parent's session whose SubagentStop never came ends with the session
    /// that hosts it: its time counts to the end of that session, and it shows as running no
    /// longer. A worker that stopped before the session ended keeps its own end.
    #[test]
    fn a_worker_without_a_stop_ends_with_the_session_that_hosts_it() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                worker("SubagentStart", "coordinator", "a2", "reviewer"),
                worker("SubagentStop", "coordinator", "a2", "reviewer"),
                r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","reason":"prompt_input_exit"}"#.to_owned(),
            ],
        );
        // The answer comes an hour after the session ended at second 4.
        clock.advance(seconds(3600));
        let tree = newest_tree(&mut hub, &bearer);
        let at = |second: i64| {
            Timestamp::from_unix_millis(start().unix_millis() + second * 1000).expect("a time")
        };
        let ends: Vec<Ending<'_>> = tree
            .agents
            .iter()
            .map(|view| {
                let end = view.agent.end.as_ref().map(|end| (end.at, end.outcome));
                (view.agent.name.as_str(), end, view.time.total)
            })
            .collect();
        assert_eq!(
            ends,
            [
                ("coordinator", None, seconds(3605)),
                ("explore", Some((at(4), AgentOutcome::Closed)), seconds(3)),
                ("reviewer", Some((at(3), AgentOutcome::Done)), seconds(1)),
            ],
            "the explorer ends with the session that hosts it, the reviewer by its own stop"
        );
        assert_eq!(tree.run.agent_time, seconds(3609));
        assert_eq!(
            render(&tree),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator  claude-code  g1  ended\n\
             \x20 |- explore   in-session       closed\n\
             \x20 `- reviewer  in-session       done\n"
        );
    }

    /// An agent of a tree as a test reads it: its name, the time and the outcome of its end, and its
    /// time.
    type Ending<'a> = (&'a str, Option<(Timestamp, AgentOutcome)>, Duration);

    /// Two sub-agents of one type keep the rule of the agents of a run: an address names one
    /// agent, so the second takes `<type>-2`, and the agents of the run pass `check_agents`. A
    /// start that comes again keeps the name that it took.
    #[test]
    fn two_workers_of_one_type_keep_the_rule_of_the_agents_of_a_run() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let second = worker("SubagentStart", "coordinator", "a2", "Explore");
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("coordinator"),
                worker("SubagentStart", "coordinator", "a1", "Explore"),
                second.clone(),
                worker("SubagentStart", "coordinator", "a3", "Explore"),
            ],
        );
        let names = |tree: &RunTree| -> Vec<String> {
            tree.agents
                .iter()
                .map(|view| view.agent.name.as_str().to_owned())
                .collect()
        };
        let tree = newest_tree(&mut hub, &bearer);
        assert_eq!(
            names(&tree),
            ["coordinator", "explore", "explore-2", "explore-3"]
        );
        let agents: Vec<Agent> = tree.agents.iter().map(|view| view.agent.clone()).collect();
        assert_eq!(
            check_agents(tree.run.run.id, tree.run.run.shape.as_ref(), &agents),
            Ok(())
        );
        post(&mut hub, &bearer, &clock, &[second]);
        assert_eq!(
            names(&newest_tree(&mut hub, &bearer)),
            ["coordinator", "explore", "explore-2", "explore-3"],
            "the second start keeps its name when it comes again"
        );
    }

    /// Hooks that come again, later, as the spool of the shim will send them (block B12), write
    /// nothing new: the start and the stop of a worker and the end of the session have the ids
    /// that the harness's own ids derive, so the store keeps out each second event and counts no
    /// difference, and the agents and the session stand as they did the first time.
    #[test]
    fn a_replay_of_subagent_start_subagent_stop_and_session_end_writes_nothing_new() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        let replayed = [
            worker("SubagentStart", "coordinator", "a1", "Explore"),
            worker("SubagentStop", "coordinator", "a1", "Explore"),
            r#"{"hook_event_name":"SessionEnd","session_id":"coordinator","cwd":"/work/shop","reason":"prompt_input_exit"}"#.to_owned(),
        ];
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        post(&mut hub, &bearer, &clock, &replayed);
        // What the tree says of the agents and the session, without the times that run to now.
        let facts = |tree: &RunTree| {
            let agents: Vec<_> = tree
                .agents
                .iter()
                .map(|view| (view.agent.clone(), view.started_at))
                .collect();
            let sessions: Vec<_> = tree
                .sessions
                .iter()
                .map(|view| view.session.clone())
                .collect();
            (agents, sessions)
        };
        let before = hub.reader.counts().expect("the store counts");
        let first = facts(&newest_tree(&mut hub, &bearer));
        clock.advance(seconds(60));
        post(&mut hub, &bearer, &clock, &replayed);
        let after = hub.reader.counts().expect("the store counts");
        assert_eq!(
            (after.held, after.kept_out, after.replaced, after.differing),
            (before.held, before.kept_out + 3, before.replaced, 0),
            "a replay of SubagentStart, SubagentStop and SessionEnd writes nothing new. Derive the ids of agent.started, agent.finished and session.ended from the ids that the harness gave, in crates/hive-claude/src/hooks/mod.rs"
        );
        assert_eq!(
            facts(&newest_tree(&mut hub, &bearer)),
            first,
            "the agents and the session stand as they did the first time"
        );
    }

    /// Two sub-agents of one type stand by their starts, the second as `<type>-2`. A skill that
    /// runs forked ends with a stop of an empty type and never starts, and is not shown.
    #[test]
    fn workers_of_one_type_and_a_forked_skill_print_by_their_starts() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(&mut hub, &bearer, &clock, &[session_start("coordinator")]);
        let session = newest_tree(&mut hub, &bearer).sessions[0].session.id;
        let id = |agent: &str| {
            AgentId::worker(session, &ExternalId::from_reported(agent).expect("an id"))
        };
        // The worker that starts first has the larger id, so an order by id alone would put it
        // second.
        let (first, second) = if id("a1") > id("a2") {
            ("a1", "a2")
        } else {
            ("a2", "a1")
        };
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                worker("SubagentStart", "coordinator", first, "Explore"),
                worker("SubagentStart", "coordinator", second, "Explore"),
                worker("SubagentStop", "coordinator", "forked", ""),
                worker("SubagentStop", "coordinator", second, "Explore"),
            ],
        );
        let tree = newest_tree(&mut hub, &bearer);
        let ids: Vec<AgentId> = tree.agents.iter().map(|view| view.agent.id).collect();
        assert_eq!(ids[1..], [id(first), id(second)]);
        assert_eq!(
            render(&tree),
            "session-coordina · unfiled · 3 agents · needs you: 0\n\
             \x20 coordinator   claude-code  g1  starting\n\
             \x20 |- explore    in-session       running\n\
             \x20 `- explore-2  in-session       done\n"
        );
    }

    #[test]
    fn the_list_of_runs_reads_its_query_and_comes_by_pages() {
        let clock = Arc::new(SimulatedClock::new(start()));
        let (mut hub, bearer) = hub(&clock);
        post(
            &mut hub,
            &bearer,
            &clock,
            &[
                session_start("alpha"),
                session_start("bravo"),
                session_start("charlie"),
            ],
        );
        let names = |page: &Page<RunView>| -> Vec<String> {
            page.items
                .iter()
                .map(|view| view.run.name.as_str().to_owned())
                .collect()
        };
        let all: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs");
        assert_eq!(
            names(&all),
            ["session-charlie", "session-bravo", "session-alpha"],
            "runs come newest first"
        );
        assert_eq!((all.narrowed.as_ref(), all.next.as_ref()), (None, None));
        let first: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?limit=2");
        assert_eq!(names(&first), ["session-charlie", "session-bravo"]);
        let next = first.next.expect("a page that more follow names the next");
        let rest: Page<RunView> = get!(
            &mut hub,
            &bearer,
            format!("/v1/runs?limit=2&next={}", next.as_str()),
        );
        assert_eq!(names(&rest), ["session-alpha"]);
        assert_eq!(rest.next, None, "the last page names no next");
        let ended: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?ended=true");
        assert!(ended.items.is_empty(), "no run has ended");
        let named: Page<RunView> = get!(&mut hub, &bearer, "/v1/runs?name=session-bravo");
        assert_eq!(names(&named), ["session-bravo"]);
        let unfiled = hub.ingest.home().unfiled;
        let narrowed: Page<RunView> =
            get!(&mut hub, &bearer, format!("/v1/runs?project={unfiled}"));
        assert_eq!(
            (narrowed.items.len(), narrowed.narrowed),
            (3, Some(vec![unfiled])),
            "a narrowing names the projects that it covers"
        );
        let other = "019af463-8f9b-7001-8203-040506070809";
        for target in [
            format!("/v1/runs?project={other}"),
            "/v1/runs?next=p.1.x".to_owned(),
            "/v1/runs?limit=0".to_owned(),
            "/v1/runs?colour=red".to_owned(),
        ] {
            let (status, body) = ask(&mut hub, &bearer, "GET", &target, "");
            let problem: Problem = serde_json::from_slice(&body).expect("a problem");
            assert_eq!(
                (status, problem.error),
                (400, ErrorCode::BadParameter),
                "GET {target} is refused"
            );
        }
        let host = host();
        let answer = ask_with(
            &mut hub,
            &[("Host", &host), ("Authorization", &bearer)],
            "GET",
            "/v1/runs",
            b"{}",
        );
        assert_eq!(
            (answer.status, code(&answer)),
            (400, Some(ErrorCode::BadBody)),
            "a list takes no body"
        );
    }
}
