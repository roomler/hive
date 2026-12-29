//! The routes of `transcripts` and of `titles`, and the part of the daemon that holds what they read
//! with.
//!
//! # Where each step runs
//!
//! Whose transcript a request asks for is read from the views under the lock of the hub, as each
//! read of the API is: the session, the harness's own id of it, its node, and for a worker that it
//! is one of that session. All else runs beside the lock, on a thread that may block
//! ([`Reply::Aside`]): the vault, the file, the adapter. Nothing here writes to the store or waits
//! for its writer.
//!
//! # Who may read
//!
//! The person. The routes are named in [`Serve::the_persons`], so the hub refuses a request that
//! comes from a process of a session before the work begins (`daemon/inbox/sender.rs`).
//!
//! # A worker of another session
//!
//! A worker is asked for under the session that hosted it. The views say whose worker it is and not
//! in which of the sessions of that agent, so one that started before the session began or after it
//! ended is answered `404` where the session holds no transcript of it. Where it holds one, the
//! transcript decides, and not the times, which two sources may have written.
//!
//! # The titles
//!
//! They are asked for together, so the accounts of the system are asked about once for all of a
//! request, while each file and each folder over it is judged as it is opened. One that cannot be read
//! has no entry and no reason: the conversation says why.
//!
//! # Whose a prompt is
//!
//! What a line of the session's own transcript says of nobody named goes once more past the record of the
//! prompts that Hive handed to that session (`prompts.rs`), on the page and on the stream alike.
//!
//! # What is held
//!
//! [`TranscriptPart`] makes one [`Open`] at the start of the daemon and takes it away at the stop,
//! and [`TranscriptServe`] finds it by the node of the request, as the vault is found
//! (`vault/serve.rs`). It holds no text but the newest frames of what somebody views.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_adapter::{Line, Whose};
use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::door::{Reached, no_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::live::start_after;
use hive_api::contract::query::{
    FromPairs, TitlesQuery, TranscriptLiveQuery, TranscriptQuery, split,
};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::path_value;
use hive_api::contract::transcripts::{
    SessionTitle, TitlePage, TitledBy, TranscriptFrame, TranscriptPage, UnreadWhy,
};
use hive_api::server::{Answer, Asking, State, json, problem};
use hive_core::clock::Clock;
use hive_core::id::{AgentId, NodeId, SessionId};
use hive_core::spine::{Hosting, Session};
use hive_core::time::Timestamp;
use tokio::sync::watch;

use super::file::{Key, Shelf};
use super::guard::Guard;
use super::page::{Page, Reads, page};
use super::prompts::{Prompts, ReadsHanded};
use super::show::counted;
use super::tail::{EVERY, Next, Reader, Tails, Viewer};
use super::title::{ReadsTitles, title};
use super::{BOUNDS, unread};
use crate::daemon::parts::{Part, Serve, With};
use crate::daemon::served::{Aside, Beside, Frames, Next as Turn, Reply, Serving};
use crate::import::folders::Looks;
use crate::vault;

/// How often a page is read again where the file was cut while it was read.
const AGAIN: usize = 3;

/// What reads the lines of the transcripts of one harness.
type ReadsLines = fn(&[u8], Whose) -> Option<Line>;

/// What reads the transcripts of one harness.
#[derive(Clone, Copy)]
struct Harness {
    name: &'static str,
    lines: ReadsLines,
    titles: ReadsTitles,
    handed: ReadsHanded,
}

/// The conversations of one daemon.
pub struct Open {
    shelf: Arc<dyn Shelf>,
    guard: Arc<Guard>,
    tails: Tails,
    /// What reads the lines of each harness.
    readers: Vec<Harness>,
    /// The prompts that Hive handed to the sessions, by its own record.
    prompts: Arc<Prompts>,
    /// The clock of the daemon.
    clock: Arc<dyn Clock>,
}

/// What the views say of whose transcript a request asks for.
enum Asked {
    /// This one, whose lines this reads.
    Of(Key, Harness),
    /// One that this daemon cannot read, for this reason, which no wait changes.
    Never(UnreadWhy),
    /// One of a session that the harness has not named yet.
    NotNamed,
}

/// The daemons of this process that serve conversations, by their node: one, but in a test that
/// runs several.
static OPEN: Mutex<Vec<(NodeId, Arc<Open>)>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn not_found(what: &str) -> Problem {
    Problem::new(
        ErrorCode::NotFound,
        format!("There is no {what} of this id."),
    )
}

impl Open {
    /// The conversations that stand on `shelf`, masked by `guard` and read by `readers`, with the
    /// prompts that Hive handed over as `prompts` holds them.
    fn new(
        shelf: Arc<dyn Shelf>,
        guard: Guard,
        readers: Vec<Harness>,
        prompts: Prompts,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let guard = Arc::new(guard);
        let (guards, now) = (Arc::clone(&guard), Arc::clone(&clock));
        Self {
            tails: Tails::new(
                Arc::clone(&shelf),
                Arc::new(move || guards.masks(now.now())),
                BOUNDS,
                Some(EVERY),
            ),
            shelf,
            guard,
            readers,
            prompts: Arc::new(prompts),
            clock,
        }
    }

    /// What reads a line of the transcript of `key`, and says whose its prompt is.
    fn reader(&self, key: &Key, harness: Harness) -> Reader {
        let (session, whose) = (key.session, whose(key));
        let prompts = Arc::clone(&self.prompts);
        Arc::new(move |text| {
            let line = (harness.lines)(text, whose)?;
            Some(match whose {
                Whose::Session => prompts.settled(session, text, harness.handed, line),
                Whose::Worker => line,
            })
        })
    }

    /// Ends each look at a file, and lets the log go.
    fn stop(&self) {
        self.tails.stop();
        self.prompts.close();
    }

    /// Whose transcript `session` and `worker` name, from the views of the hub, and whether the
    /// worker ran apart from the session, by its times.
    fn asked(
        &self,
        state: &State<'_>,
        session: SessionId,
        worker: Option<AgentId>,
    ) -> Result<(Asked, bool), Problem> {
        let view = state
            .views
            .session(session)?
            .ok_or_else(|| not_found("session"))?;
        let mut ran_apart = false;
        if let Some(worker) = worker {
            within(view.session.agent, worker, |agent| {
                let view = state.views.agent(agent)?;
                Ok(view
                    .filter(|view| view.agent.hosting == Hosting::InSession)
                    .and_then(|view| view.agent.parent))
            })?;
            let started = state.views.agent(worker)?.and_then(|view| view.started_at);
            ran_apart = started.is_some_and(|started| apart(&view.session, started));
        }
        let asked = self.of(&view.session, worker, state.installation.node);
        Ok((asked, ran_apart))
    }

    /// Whether no transcript of what `asked` names is known, as of a worker of another session.
    fn knows_none(&self, asked: &Asked) -> bool {
        let Asked::Of(key, _) = asked else {
            return false;
        };
        let looks = Looks::default();
        matches!(self.shelf.open(key, &looks), Err(UnreadWhy::NoneListed))
    }

    /// Whose transcript that of `session`, or of its in-session worker `worker`, is on the node
    /// `here`.
    fn of(&self, session: &Session, worker: Option<AgentId>, here: NodeId) -> Asked {
        if session.placement.node() != here {
            return Asked::Never(UnreadWhy::OtherNode);
        }
        let harness = session.placement.harness().as_str();
        let Some(reads) = self.readers.iter().find(|reads| reads.name == harness) else {
            return Asked::Never(UnreadWhy::NoReader);
        };
        match &session.harness_id {
            None => Asked::NotNamed,
            Some(harness_id) => Asked::Of(
                Key {
                    session: session.id,
                    harness_id: harness_id.clone(),
                    worker,
                },
                *reads,
            ),
        }
    }

    /// The answer with the page that `query` asks for of `session`, or of its worker `agent`. Its
    /// time is taken here, right before the file is read: what the views said may be old by then.
    fn paged(
        &self,
        session: SessionId,
        agent: Option<AgentId>,
        asked: &Asked,
        query: &TranscriptQuery,
    ) -> Answer {
        let at = self.clock.now();
        paged(at, session, agent, self.page(asked, query))
    }

    /// The page that `query` asks for of what `asked` names.
    fn page(&self, asked: &Asked, query: &TranscriptQuery) -> Result<Page, Not> {
        let (key, read) = match asked {
            Asked::Of(key, harness) => (key, self.reader(key, *harness)),
            Asked::Never(why) => return Err(Not::Unread(*why)),
            Asked::NotNamed => return Err(Not::Unread(UnreadWhy::NotLooked)),
        };
        let masks = self
            .guard
            .masks(self.clock.now())
            .ok_or(Not::Unread(UnreadWhy::Unmasked))?;
        let limit = usize::try_from(query.limit).unwrap_or(usize::MAX);
        let looks = Looks::default();
        for _ in 0..AGAIN {
            let look = self.shelf.open(key, &looks).map_err(Not::Unread)?;
            let reads = Reads {
                key,
                read: read.as_ref(),
                masks: &masks,
                bounds: &BOUNDS,
            };
            if let Some(page) =
                page(&look, reads, query.before.as_ref(), limit).map_err(Not::Unread)?
            {
                return Ok(page);
            }
            if query.before.is_some() {
                return Err(Not::CursorUnknown);
            }
        }
        Err(Not::Unread(UnreadWhy::Other))
    }

    /// The transcripts of `sessions` that may hold a title, each with what reads it, in their order. A
    /// session that the views do not hold is none of them.
    fn titled(
        &self,
        state: &State<'_>,
        sessions: &[SessionId],
    ) -> Result<Vec<(Key, ReadsTitles)>, Problem> {
        let mut titled = Vec::new();
        for session in sessions {
            let Some(view) = state.views.session(*session)? else {
                continue;
            };
            let harness = view.session.placement.harness().as_str();
            let reads = self.readers.iter().find(|reads| reads.name == harness);
            if let Some(reads) = reads
                && let Asked::Of(key, _) = self.of(&view.session, None, state.installation.node)
            {
                titled.push((key, reads.titles));
            }
        }
        Ok(titled)
    }

    /// The titles that `titled` hold now.
    fn titles(&self, titled: &[(Key, ReadsTitles)]) -> TitlePage {
        let looks = Looks::default();
        // While the vault gives no matcher, no file is opened.
        let masks = self.guard.masks(self.clock.now());
        let of = |(key, reads): &(Key, ReadsTitles)| {
            let masks = masks.as_deref()?;
            let look = self.shelf.open(key, &looks).ok()?;
            let (title, by) = title(&look, *reads, masks).ok()??;
            Some(SessionTitle {
                session: key.session,
                title,
                by,
            })
        };
        TitlePage {
            at: self.clock.now(),
            items: titled.iter().filter_map(of).collect(),
        }
    }

    /// The frames of what `asked` names, after the cursor `after`.
    fn live(&self, asked: Asked, after: Option<TranscriptCursor>) -> io::Result<Streamed> {
        Ok(match asked {
            Asked::Of(key, harness) => {
                let reader = self.reader(&key, harness);
                Streamed::Viewer(self.tails.view(&key, &reader, after)?)
            }
            Asked::Never(why) => Streamed::told(why, false),
            Asked::NotNamed => Streamed::told(UnreadWhy::NotLooked, true),
        })
    }
}

/// Why a page is not given.
enum Not {
    /// There is nothing to read.
    Unread(UnreadWhy),
    /// The cursor fits the file no longer.
    CursorUnknown,
}

/// Whose lines the transcript of `key` holds.
fn whose(key: &Key) -> Whose {
    match key.worker {
        None => Whose::Session,
        Some(_) => Whose::Worker,
    }
}

/// Whether what started at `started` ran before `session` began or after it ended.
fn apart(session: &Session, started: Timestamp) -> bool {
    let ended = session.end.as_ref().map(|end| end.at);
    started < session.started_at || ended.is_some_and(|ended| started > ended)
}

/// Whether `worker` works within the session of the agent `host`: by a chain of in-session workers
/// up to that agent. `parent` gives who started an in-session worker, and nobody for another agent.
fn within(
    host: AgentId,
    worker: AgentId,
    parent: impl Fn(AgentId) -> Result<Option<AgentId>, Problem>,
) -> Result<(), Problem> {
    let mut seen = std::collections::BTreeSet::new();
    let mut at = worker;
    while seen.insert(at) {
        match parent(at)? {
            Some(parent) if parent == host => return Ok(()),
            Some(parent) => at = parent,
            None => break,
        }
    }
    Err(not_found(WORKER))
}

/// What is not there where an agent is no worker of the session.
const WORKER: &str = "in-session worker of this session";

/// The frames of one connection.
enum Streamed {
    /// Those of a transcript.
    Viewer(Viewer),
    /// The reason why there is none, after the time of a reconnect.
    Told {
        /// What is still to be told, the last first.
        frames: Vec<TranscriptFrame>,
        /// Whether the stream ends then, so that its client asks again.
        ends: bool,
        /// A watch that never moves.
        still: watch::Sender<u64>,
    },
}

impl Streamed {
    fn told(why: UnreadWhy, ends: bool) -> Self {
        Self::Told {
            frames: vec![
                TranscriptFrame::Unread(unread::says(why)),
                TranscriptFrame::Retry,
            ],
            ends,
            still: watch::Sender::new(0),
        }
    }
}

impl Frames for Streamed {
    fn next(&mut self) -> Turn {
        match self {
            Self::Viewer(viewer) => match viewer.gives() {
                Next::Frame(text) => Turn::Frame(text.as_ref().to_owned()),
                Next::Wait => Turn::Wait,
                Next::End => Turn::End,
            },
            Self::Told { frames, ends, .. } => match frames.pop() {
                Some(frame) => Turn::Frame(frame.text()),
                None if *ends => Turn::End,
                None => Turn::Wait,
            },
        }
    }

    fn watch(&self) -> watch::Receiver<u64> {
        match self {
            Self::Viewer(viewer) => viewer.watch(),
            Self::Told { still, .. } => still.subscribe(),
        }
    }
}

/// The part of the daemon that holds what the conversations are read with.
#[derive(Default)]
pub struct TranscriptPart {
    node: Option<NodeId>,
}

impl Part for TranscriptPart {
    fn name(&self) -> &'static str {
        "transcripts"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        let node = match vault::node(with.home) {
            Ok(node) => node,
            Err(error) => {
                with.diagnostics
                    .say(format!("The daemon reads no conversations: {error}."));
                return Ok(());
            }
        };
        let log = with.log.reader().map_err(|error| {
            with.diagnostics.say(format!(
                "The daemon does not say in a conversation which prompts were the person's: its log does not open: {error}."
            ));
        });
        let open = Open::new(
            Arc::new(super::shelf::Imported::new(with.home)),
            Guard::new(with.home),
            vec![Harness {
                name: hive_claude::adapter::HARNESS,
                lines: |line, whose| Some(hive_claude::conversation::read(line, whose)),
                titles: |line| {
                    let title = hive_claude::conversation::title(line)?;
                    let by = if title.given {
                        TitledBy::Given
                    } else {
                        TitledBy::Harness
                    };
                    Some((title.text, by))
                },
                handed: hive_claude::conversation::handed,
            }],
            Prompts::new(node, log.ok()),
            Arc::clone(with.clock),
        );
        hold(node, Arc::new(open));
        self.node = Some(node);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(node) = self.node.take() {
            let_go(node);
        }
    }
}

/// Holds `open` as the conversations of the daemon of `node`.
fn hold(node: NodeId, open: Arc<Open>) {
    let mut held = lock(&OPEN);
    held.retain(|(of, _)| *of != node);
    held.push((node, open));
}

/// Lets go of the conversations of the daemon of `node`, ends each look at a file and lets the log go.
fn let_go(node: NodeId) {
    lock(&OPEN).retain(|(of, open)| {
        if *of == node {
            open.stop();
        }
        *of != node
    });
}

/// The routes of `transcripts` and `titles`, over what the part of the daemon holds for its node.
#[derive(Default)]
pub struct TranscriptServe;

/// A request whose path, query and body read.
enum Route {
    Page(TranscriptQuery),
    Live(Option<AgentId>, Option<TranscriptCursor>),
}

impl TranscriptServe {
    fn answered(asking: Asking<'_>, serving: &Serving<'_>) -> Result<Reply, Answer> {
        let (route, params) = match asking.passed.reach() {
            Reached::Credential { route, params, .. } | Reached::Code { route, params } => {
                (route, params)
            }
            Reached::Refused {
                problem: refused,
                allow,
            } => return Err(problem(&refused, &allow)),
        };
        let refused = |refused: Problem| problem(&refused, &[]);
        let node = serving.state.installation.node;
        let open = || {
            let held = lock(&OPEN);
            let open = held.iter().find(|(of, _)| *of == node);
            open.map(|(_, open)| Arc::clone(open)).ok_or_else(|| {
                refused(Problem::new(
                    ErrorCode::Internal,
                    "This daemon reads no conversations: the part that does has not started.",
                ))
            })
        };
        if route.id == "titles.list" {
            let query: TitlesQuery = read(asking.query).map_err(refused)?;
            no_body(asking.body).map_err(refused)?;
            let open = open()?;
            let titled = open
                .titled(serving.state, &query.sessions)
                .map_err(refused)?;
            return Ok(Reply::Aside(Aside::new(move || {
                Beside::Whole(json(200, &open.titles(&titled)))
            })));
        }
        let session: SessionId =
            path_value(&params, "session").map_err(|bad| refused(bad.problem()))?;
        let read = match route.id {
            "transcripts.get" => read(asking.query).map(Route::Page),
            _ => read(asking.query).and_then(|query: TranscriptLiveQuery| {
                let after = start_after(asking.headers, query.after.as_ref())
                    .map_err(|bad| bad.problem())?;
                Ok(Route::Live(query.agent, after))
            }),
        }
        .map_err(refused)?;
        no_body(asking.body).map_err(refused)?;
        let open = open()?;
        let (Route::Page(TranscriptQuery { agent, .. }) | Route::Live(agent, _)) = &read;
        let agent = *agent;
        let (asked, ran_apart) = open.asked(serving.state, session, agent).map_err(refused)?;
        Ok(Reply::Aside(Aside::new(move || {
            if ran_apart && open.knows_none(&asked) {
                return Beside::Whole(problem(&not_found(WORKER), &[]));
            }
            match read {
                Route::Page(query) => Beside::Whole(open.paged(session, agent, &asked, &query)),
                Route::Live(_, after) => match open.live(asked, after) {
                    Ok(frames) => Beside::Stream(Box::new(frames)),
                    Err(_) => Beside::Whole(problem(
                        &Problem::new(
                            ErrorCode::Busy,
                            "The system starts no thread that would look at the transcript.",
                        ),
                        &[],
                    )),
                },
            }
        })))
    }
}

/// The query `query` as `Q` reads it.
fn read<Q: FromPairs>(query: &str) -> Result<Q, Problem> {
    let pairs = split(query).map_err(|bad| bad.problem())?;
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Q::from_pairs(&pairs).map_err(|bad| bad.problem())
}

/// The answer with the page that was read, or with why there is none.
fn paged(
    at: Timestamp,
    session: SessionId,
    agent: Option<AgentId>,
    read: Result<Page, Not>,
) -> Answer {
    let page = match read {
        Ok(page) => TranscriptPage {
            at,
            session,
            agent,
            unread: None,
            items: page.items,
            older: page.older,
            held_back: page.held_back.then(unread::held_back),
            newer: Some(page.newer),
            passed: page.passed,
            unfinished: counted(page.unfinished),
        },
        Err(Not::Unread(why)) => TranscriptPage {
            at,
            session,
            agent,
            unread: Some(unread::says(why)),
            items: Vec::new(),
            older: None,
            held_back: None,
            newer: None,
            passed: 0,
            unfinished: counted(0),
        },
        Err(Not::CursorUnknown) => {
            return problem(
                &Problem::new(
                    ErrorCode::CursorUnknown,
                    "The transcript no longer holds the place of this cursor: it was cut or replaced. Load the newest page again.",
                ),
                &[],
            );
        }
    };
    json(200, &page)
}

impl Serve for TranscriptServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Transcripts, Resource::Titles]
    }

    fn the_persons(&self, route: &str) -> bool {
        matches!(
            route,
            "transcripts.get" | "transcripts.live" | "titles.list"
        )
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        Self::answered(asking, serving).unwrap_or_else(Reply::Whole)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hive_adapter::Raw;
    use hive_api::contract::routes::ROUTES;
    use hive_api::contract::views::{Page as Listed, SessionView};
    use hive_core::clock::SimulatedClock;
    use hive_core::id::ExternalId;
    use hive_core::time::Duration;

    use super::super::file::{Bytes, Glance, Look};
    use super::*;
    use crate::daemon::hub::testing::{Hubbed, PORT, hub_with};
    use crate::daemon::hub::{Hub, Request, Served};
    use crate::vault::NotOpened;

    /// A shelf that is never opened, since nothing asks for a file.
    struct Closed;

    impl Shelf for Closed {
        fn open<'a>(&self, _: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
            panic!("no file is asked for")
        }

        fn glance(&self, _: &Key) -> Option<Glance> {
            panic!("no file is asked for")
        }
    }

    /// A folder that stands and holds no vault, which is all that these tests need of a home.
    const HOME: &str = env!("CARGO_MANIFEST_DIR");

    /// A harness of whose transcripts nothing is read.
    const ONE_HARNESS: Harness = Harness {
        name: "one-harness",
        lines: |_, _| None,
        titles: |_| None,
        handed: |_| None,
    };

    fn conversations() -> Open {
        conversations_on(Closed)
    }

    fn conversations_on(shelf: impl Shelf + 'static) -> Open {
        conversations_at(shelf, SimulatedClock::new(Timestamp::MIN))
    }

    fn conversations_at(shelf: impl Shelf + 'static, clock: SimulatedClock) -> Open {
        Open::new(
            Arc::new(shelf),
            Guard::opening(Path::new(HOME), |_| Ok(None)),
            vec![ONE_HARNESS],
            Prompts::new(HERE.parse().expect("the id of a node"), None),
            Arc::new(clock),
        )
    }

    const HERE: &str = "01a1b016-1680-7002-8001-000000000000";

    /// A session of `harness` on the node `node`, which its harness calls `named`.
    fn session(harness: &str, node: &str, named: Option<&str>) -> Session {
        session_that(serde_json::Value::Null, harness, node, named)
    }

    /// A session that ended as `end` says, or runs where that is null.
    fn session_that(
        end: serde_json::Value,
        harness: &str,
        node: &str,
        named: Option<&str>,
    ) -> Session {
        serde_json::from_value(serde_json::json!({
            "agent": "01a24a95-c8e0-7007-8001-000000000000",
            "end": end,
            "generation": 1,
            "harness_id": named,
            "id": "01a24a96-b340-7008-8001-000000000000",
            "placement": {
                "account": { "account": "01a1b016-1680-7004-8001-000000000000", "kind": "listed" },
                "effort": null,
                "harness": harness,
                "kind": "observed",
                "model": "a-model",
                "node": node,
                "workspace": "01a1b016-1680-7005-8001-000000000000",
            },
            "rotation": null,
            "started_at": "2030-01-07T08:00:00.000Z",
        }))
        .expect("a session")
    }

    #[test]
    fn a_session_that_this_daemon_cannot_read_says_why() {
        let open = conversations();
        let here: NodeId = HERE.parse().expect("the id of a node");
        let elsewhere = "01a1b016-1680-7002-8001-000000000009";
        let of = |session: &Session| open.of(session, None, here);
        let known = session("one-harness", HERE, Some("a-name"));
        let Asked::Of(key, _) = of(&known) else {
            panic!("the session of this node is read");
        };
        assert_eq!(key.session, known.id);
        assert_eq!(
            Some(key.harness_id),
            ExternalId::from_reported("a-name").ok()
        );
        for (asked, want, ends) in [
            (
                of(&session("one-harness", elsewhere, Some("a-name"))),
                UnreadWhy::OtherNode,
                false,
            ),
            (
                of(&session("another", HERE, Some("a-name"))),
                UnreadWhy::NoReader,
                false,
            ),
            // The harness names its session with its first hook, so the client asks again.
            (
                of(&session("one-harness", HERE, None)),
                UnreadWhy::NotLooked,
                true,
            ),
        ] {
            let query = TranscriptQuery {
                agent: None,
                before: None,
                limit: 1,
            };
            assert!(
                matches!(open.page(&asked, &query), Err(Not::Unread(why)) if why == want),
                "{want:?}"
            );
            let mut stream = open.live(asked, None).expect("no thread is asked for");
            // A frame is words of a conversation and is never printed.
            assert!(stream.next() == Turn::Frame(TranscriptFrame::Retry.text()));
            let said = TranscriptFrame::Unread(unread::says(want)).text();
            assert!(stream.next() == Turn::Frame(said));
            let then = if ends { Turn::End } else { Turn::Wait };
            assert!(stream.next() == then, "{want:?}");
        }
    }

    #[test]
    fn no_page_is_read_while_the_vault_gives_no_matcher() {
        let guard = Guard::opening(Path::new(HOME), |_| Err(NotOpened::NoIds));
        // The guard looks at the files of the vault first, and this folder holds none.
        let clock = Arc::new(SimulatedClock::new(Timestamp::MIN));
        let here: NodeId = HERE.parse().expect("the id of a node");
        let prompts = Prompts::new(here, None);
        let open = Open::new(Arc::new(Closed), guard, vec![ONE_HARNESS], prompts, clock);
        let asked = open.of(&session("one-harness", HERE, Some("a-name")), None, here);
        let query = TranscriptQuery {
            agent: None,
            before: None,
            limit: 1,
        };
        let read = open.page(&asked, &query);
        assert!(matches!(read, Err(Not::Unread(UnreadWhy::Unmasked))));
    }

    /// A shelf that takes a minute to say that it holds no file.
    struct Slow(SimulatedClock);

    impl Shelf for Slow {
        fn open<'a>(&self, _: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
            self.0
                .advance(Duration::from_millis(60_000).expect("a minute"));
            Err(UnreadWhy::NoneListed)
        }

        fn glance(&self, _: &Key) -> Option<Glance> {
            None
        }
    }

    #[test]
    fn the_time_of_a_page_is_that_right_before_its_file_is_read() {
        let clock = SimulatedClock::new("2030-01-07T09:00:00.000Z".parse().expect("a time"));
        let open = conversations_at(Slow(clock.clone()), clock);
        let here: NodeId = HERE.parse().expect("the id of a node");
        let known = session("one-harness", HERE, Some("a-name"));
        let query = TranscriptQuery {
            agent: None,
            before: None,
            limit: 1,
        };
        let read = || {
            let asked = open.of(&known, None, here);
            let answer = open.paged(known.id, None, &asked, &query);
            let page = TranscriptPage::read(&answer.body).expect("a page");
            page.at.to_string()
        };
        assert_eq!(read(), "2030-01-07T09:00:00.000Z");
        assert_eq!(read(), "2030-01-07T09:01:00.000Z");
    }

    /// The files of some sessions, by what the harness calls each, and how often one was opened.
    #[derive(Default)]
    struct Files {
        held: Vec<(&'static str, &'static str)>,
        opened: Mutex<usize>,
    }

    impl Shelf for Files {
        fn open<'a>(&self, key: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
            *lock(&self.opened) += 1;
            let named = |(name, _): &&(&str, &str)| *name == key.harness_id.as_str();
            let (_, text) = self.held.iter().find(named).ok_or(UnreadWhy::NoneListed)?;
            Ok(Look {
                file: Box::new(Text(text)),
                from: 0,
            })
        }

        fn glance(&self, _: &Key) -> Option<Glance> {
            None
        }
    }

    /// The bytes of an open file of these.
    struct Text(&'static str);

    impl Bytes for Text {
        fn length(&self) -> Result<u64, UnreadWhy> {
            Ok(self.0.len() as u64)
        }

        fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
            let at = usize::try_from(at).expect("an offset");
            Ok(self.0.bytes().skip(at).take(most).collect())
        }
    }

    /// What the harness calls the sessions of [`three_sessions`].
    const NAMES: [&str; 3] = ["gone", "one", "two"];

    /// A hub with the ids that the seed `seed` draws, which answers for the conversations, and its
    /// node.
    fn hub_of(seed: u64) -> (Hubbed, NodeId) {
        let mut node = None;
        let mut hubbed = hub_with(seed, |parts, _| {
            node = Some(parts.installation.node);
            Hub::new(parts)
        });
        hubbed.hub.serving_resource(Box::new(TranscriptServe));
        (hubbed, node.expect("the node of the hub"))
    }

    /// Three sessions that start on `hubbed`: their ids, in the order of [`NAMES`].
    fn three_sessions(hubbed: &mut Hubbed) -> [SessionId; 3] {
        let bearer = hubbed.token.clone();
        for name in NAMES {
            let hook = serde_json::json!({
                "hook_event_name": "SessionStart",
                "session_id": name,
                "cwd": "/work/shop",
                "source": "startup",
            });
            let hook = hook.to_string();
            let taken = hubbed.ask("POST", "/hooks/claude-code", &bearer, &[], hook.as_bytes());
            assert_eq!(taken.status, 200, "{name}");
        }
        let listed = hubbed.ask("GET", "/v1/sessions", &bearer, &[], b"");
        let listed: Listed<SessionView> =
            serde_json::from_slice(&listed.body).expect("the sessions");
        NAMES.map(|name| {
            let mut sessions = listed.items.iter().map(|view| &view.session);
            let named = |session: &&Session| {
                (session.harness_id.as_ref()).is_some_and(|given| given.as_str() == name)
            };
            sessions.find(named).expect("a session").id
        })
    }

    /// The titles that `hubbed`, of the node `here`, gives over `files` of the sessions `of`, which it
    /// knows: each with its session.
    fn titles_of(
        files: &Arc<Files>,
        (hubbed, here): &mut (Hubbed, NodeId),
        of: [SessionId; 3],
    ) -> Vec<(SessionId, String)> {
        let reads: ReadsTitles = |line| {
            let text = std::str::from_utf8(line).ok()?;
            Some((Raw::new(text), TitledBy::Harness))
        };
        let open = Open::new(
            Arc::clone(files) as Arc<dyn Shelf>,
            Guard::opening(Path::new(HOME), |_| Ok(None)),
            vec![Harness {
                name: "claude-code",
                titles: reads,
                ..ONE_HARNESS
            }],
            Prompts::new(*here, None),
            Arc::new(SimulatedClock::new(Timestamp::MIN)),
        );
        hold(*here, Arc::new(open));
        let bearer = hubbed.token.clone();
        for session in of {
            let known = hubbed.ask("GET", &format!("/v1/sessions/{session}"), &bearer, &[], b"");
            assert_eq!(known.status, 200, "the hub knows the session");
        }
        let host = format!("127.0.0.1:{PORT}");
        let served = hubbed.hub.serve(&Request {
            method: "GET",
            path: "/v1/titles",
            query: &format!("session={},{},{}", of[0], of[1], of[2]),
            headers: &[("Host", &host), ("Authorization", &bearer)],
            body: b"",
        });
        // The hub is free again before a file is opened.
        assert_eq!(*lock(&files.opened), 0);
        let Served::Aside(aside, _) = served else {
            panic!("the titles are read beside the lock of the hub");
        };
        let Beside::Whole(answer) = aside.work() else {
            panic!("the titles are an answer whole");
        };
        let_go(*here);
        let page: TitlePage = serde_json::from_slice(&answer.body).expect("a page of titles");
        let title = |item: SessionTitle| (item.session, item.title.text);
        page.items.into_iter().map(title).collect()
    }

    #[test]
    fn each_session_has_its_own_title_and_one_that_does_not_open_takes_none_away() {
        let mut hub = hub_of(1329);
        let of = three_sessions(&mut hub.0);
        let files = Arc::new(Files {
            held: vec![("one", "The barn\n"), ("two", "The orchard\n")],
            ..Files::default()
        });
        assert_eq!(
            titles_of(&files, &mut hub, of),
            [
                (of[1], "The barn".to_owned()),
                (of[2], "The orchard".to_owned())
            ]
        );
        assert_eq!(*lock(&files.opened), 3);
    }

    #[test]
    fn no_file_is_opened_for_the_title_of_a_session_of_another_node() {
        let (mut there, _) = hub_of(1330);
        let of = three_sessions(&mut there);
        let mut here = hub_of(1331);
        let grown = here.0.hub.grow(there.texts());
        assert!(grown.is_ok(), "the log of the other node is taken in");
        let files = Arc::new(Files {
            held: NAMES.map(|name| (name, "The barn\n")).to_vec(),
            ..Files::default()
        });
        assert_eq!(titles_of(&files, &mut here, of), []);
        assert_eq!(*lock(&files.opened), 0);
    }

    #[test]
    fn a_worker_is_one_of_the_session_through_in_session_workers_alone() {
        let id = |n: u32| -> AgentId {
            format!("01a24a95-c8e0-7007-8001-{n:012}")
                .parse()
                .expect("the id of an agent")
        };
        // 1 is the agent of the session, 2 its worker and 3 that of 2. 4 is of a session of its own,
        // and 5 its worker. 6 and 7 name each other.
        let parent = |agent: AgentId| {
            Ok([(2, 1), (3, 2), (5, 4), (6, 7), (7, 6)]
                .into_iter()
                .find(|(worker, _)| id(*worker) == agent)
                .map(|(_, parent)| id(parent)))
        };
        for (worker, is) in [
            (1, false),
            (2, true),
            (3, true),
            (4, false),
            (5, false),
            (6, false),
            (8, false),
        ] {
            let found = within(id(1), id(worker), parent);
            assert_eq!(found.is_ok(), is, "the agent {worker}");
            if let Err(problem) = found {
                assert_eq!(problem.error, ErrorCode::NotFound);
            }
        }
    }

    #[test]
    fn a_worker_that_ran_before_the_session_or_after_it_is_of_another_one() {
        let at = |text: &str| -> Timestamp { text.parse().expect("a time") };
        let session = session("one-harness", HERE, Some("a-name"));
        assert!(apart(&session, at("2030-01-07T07:59:59.999Z")));
        assert!(!apart(&session, at("2030-01-07T08:00:00.000Z")));
        assert!(
            !apart(&session, at("2030-01-08T08:00:00.000Z")),
            "it runs on"
        );
        let end = serde_json::json!({
            "at": "2030-01-07T09:00:00.000Z",
            "cause": { "kind": "closed" },
        });
        let session = session_that(end, "one-harness", HERE, Some("a-name"));
        assert!(!apart(&session, at("2030-01-07T09:00:00.000Z")));
        assert!(apart(&session, at("2030-01-07T09:00:00.001Z")));
    }

    /// A shelf that gives one reason.
    struct Without(UnreadWhy);

    impl Shelf for Without {
        fn open<'a>(&self, _: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
            Err(self.0)
        }

        fn glance(&self, _: &Key) -> Option<Glance> {
            None
        }
    }

    #[test]
    fn a_worker_is_of_another_session_only_where_no_transcript_of_it_is_known() {
        let here: NodeId = HERE.parse().expect("the id of a node");
        let known = session("one-harness", HERE, Some("a-name"));
        for (why, none) in [
            (UnreadWhy::NoneListed, true),
            (UnreadWhy::NotLooked, false),
            (UnreadWhy::Gone, false),
            (UnreadWhy::Refused, false),
        ] {
            let open = conversations_on(Without(why));
            assert_eq!(
                open.knows_none(&open.of(&known, None, here)),
                none,
                "{why:?}"
            );
        }
        let open = conversations();
        assert!(!open.knows_none(&Asked::NotNamed), "no file is asked for");
    }

    #[test]
    fn every_route_of_a_conversation_is_the_persons() {
        let routes: Vec<&str> = ROUTES
            .iter()
            .filter(|route| TranscriptServe.resources().contains(&route.resource))
            .map(|route| route.id)
            .collect();
        assert_eq!(routes.len(), 3, "{routes:?}");
        for route in routes {
            assert!(TranscriptServe.the_persons(route), "{route}");
        }
        assert!(!TranscriptServe.the_persons("sessions.get"));
    }

    #[test]
    fn a_cursor_that_fits_no_longer_is_410() {
        let at: Timestamp = "2030-01-07T08:00:00.000Z".parse().expect("a time");
        let session = session("one-harness", HERE, None).id;
        let answer = paged(at, session, None, Err(Not::CursorUnknown));
        assert_eq!(answer.status, 410);
    }
}
