//! The table of routes: every route that this build holds, once, with what it takes and what it
//! gives: those of phase 1, and those of a resource of a later phase that is built behind the switch
//! of its phase ([`Resource::built`]). The
//! document is generated from it, the mock server dispatches by it, and the daemon builds its
//! router from it. A path is written as the document and the router write it, `{run}` for a
//! parameter.
//!
//! Each route says in the table what it takes at the door ([`Route::takes`]): any credential, the
//! token of `api.json` only, or a one-time code in its body. The door reads it there, so that the
//! table is the one place of each exception.
//!
//! After the door, a server answers a request in this order, and the first step that refuses
//! decides the answer:
//!
//! 1. The path and the method, found by the door from the request that it decided on, and handed
//!    on in what passed ([`Passed::reach`]): `404 not_found` for a path of no route, whatever the
//!    method, `405 method_not_allowed` for the path of a route under the method that it does not
//!    take, and `501 not_built` for a path under a reserved resource and for a route of a resource
//!    that the server does not serve yet, which `GET /v1/installation` does not name under
//!    `serves`.
//! 2. The values of the path, by [`path_value`]: `400 bad_parameter` for one that does not read.
//! 3. The query, by the reader of the route ([`Route::query`]): `400 bad_parameter`, or
//!    `cursor_malformed` for a cursor.
//! 4. The body, by [`read_body`] for a route with a request and by [`no_body`] for one without:
//!    `413 body_too_large` past [`BODY_MOST`](super::door::BODY_MOST) bytes, `400 bad_body` for one
//!    that does not read, or that is no JSON object.
//! 5. The route itself, such as `404 not_found` for an id that names nothing.
//!
//! A method other than `GET` and `POST`, `HEAD` and `OPTIONS` among them, never reaches this
//! order: the door refuses it after the credential, on any path, with `405` and `Allow: GET, POST`
//! ([`admit`]). Only the two routes of the door and the commands ([`Answer::is_command`]) take a
//! `POST`. A `405` always names in `Allow` the
//! methods that its path takes, and only the path of a route is answered `405` by this order.
//!
//! [`admit`]: super::door::admit
//! [`read_body`]: super::door::read_body
//! [`no_body`]: super::door::no_body
//! [`Passed::reach`]: super::door::Passed::reach

use core::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::account_order::{OrderBody, SkipBody};
use super::budgets::{BudgetAccepted, BudgetBody};
use super::caps::CapPage;
use super::cost::CostTable;
use super::door::{CodeView, Credential, OpenRequest};
use super::error::{ErrorCode, Problem};
use super::findings::FindingPage;
use super::inbox::{
    AnswerRequest, ConfirmRulesRequest, DeclaredRules, DeferRequest, InboxItemView, InboxPage,
    ItemWords, RulePage,
};
use super::kept_tasks::{ChangeTask, CreateTask, TaskAccepted, TaskWords, TickLine, UntickLine};
use super::launch::{LaunchBody, PromptBody};
use super::live::{EventItem, EventPage, FRAMES, FrameKind};
use super::messages::SendMessage;
use super::project_moves::{ConfirmMove, MoveAccepted, MovePage};
use super::proposals::{DecideRequest, ProposalPage, ProposalWhole, UnusedSets};
use super::query::{
    AgentsQuery, BadParameter, CostQuery, EventsQuery, FindingsQuery, FromPairs, InboxQuery,
    LiveQuery, MarkedQuery, NoQuery, Pairs, Param, PlacementsQuery, ProjectsQuery, ProposalsQuery,
    RouterSessionsQuery, RunsQuery, SessionsQuery, TasksQuery, TitlesQuery, TranscriptLiveQuery,
    TranscriptQuery,
};
use super::resource::Resource;
use super::rotation::{ContinueBody, RotateBody, RotationView};
use super::router::RouterSessionPage;
use super::secrets::{RotatedBody, ScopeBody, SecretOne, SecretPage, StoreBody, UseBody};
use super::tasks::TaskPage;
use super::templates::{ConfirmTemplatesRequest, DeclaredTemplates};
use super::transcripts::{TRANSCRIPT_FRAMES, TitlePage, TranscriptPage};
use super::unknown_events::{AcceptUnknownRequest, UnknownEvents};
use super::views::{
    AccountPage, ActorView, AgentView, Installation, NodePage, One, PlacementPage, ProjectPage,
    RunTree, RunView, SessionView, SiftedAgents, SiftedRuns, SiftedSessions, Uses,
};

/// The method of a route.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    /// `GET`.
    Get,
    /// `POST`.
    Post,
}

impl Method {
    /// The method as a request writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }

    /// Every method that a route takes, in the order of the header `Allow` that the door sends.
    pub const ALL: [Self; 2] = [Self::Get, Self::Post];

    /// The method that a request names, or `None` for one that no route takes. A method is
    /// written in capitals, and its case counts.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            _ => None,
        }
    }
}

/// The schema of a type, as the document takes it.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// What a route answers with on success.
#[derive(Clone, Copy)]
pub enum Answer {
    /// `200` with a JSON body of this schema.
    Json(SchemaFn),
    /// `201` with a JSON body of this schema.
    Created(SchemaFn),
    /// `202` with a JSON body of [`Accepted`](crate::contract::command::Accepted): a command that
    /// the server took, answered once what it wrote is kept. The variant names no schema of its own.
    Accepted,
    /// `202` with a JSON body of this schema: a command whose answer says more than what every
    /// command is answered with, which it holds whole.
    AcceptedWith(SchemaFn),
    /// `200` with the frames of `text/event-stream`, the data of each of these kinds a JSON body
    /// of its schema ([`crate::contract::live`]).
    Stream(&'static [FrameKind]),
}

impl Answer {
    /// The status of the answer.
    pub fn status(self) -> u16 {
        match self {
            Self::Json(_) | Self::Stream(_) => 200,
            Self::Created(_) => 201,
            Self::Accepted | Self::AcceptedWith(_) => 202,
        }
    }

    /// Whether a route that is answered so is a command ([`crate::contract::command`]).
    pub fn is_command(self) -> bool {
        matches!(self, Self::Accepted | Self::AcceptedWith(_))
    }

    /// The schemas of what a client reads of it: the body, or the data of each kind of frame.
    pub fn schemas(self) -> Vec<SchemaFn> {
        match self {
            Self::Json(schema) | Self::Created(schema) | Self::AcceptedWith(schema) => {
                vec![schema]
            }
            Self::Accepted => vec![schema::<crate::contract::command::Accepted>],
            Self::Stream(frames) => frames.iter().map(|frame| frame.data).collect(),
        }
    }
}

/// A parameter of a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PathParam {
    /// Its name, as in `{run}`.
    pub name: &'static str,
    /// What it names, for the document.
    pub what: &'static str,
    /// A value that reads, for the document and for the checks that run on every route.
    pub example: &'static str,
}

/// What the query of a route takes: its parameters, and the reader that both servers call.
#[derive(Clone, Copy)]
pub struct Query {
    /// The parameters it takes, which its reader reads and the document says.
    pub params: &'static [Param],
    /// Reads the pairs of a request, or says which parameter does not read.
    pub read: fn(&Pairs<'_>) -> Result<(), BadParameter>,
}

impl Query {
    /// The query that `Q` reads.
    pub const fn of<Q: FromPairs>() -> Self {
        Self {
            params: Q::PARAMS,
            read: read::<Q>,
        }
    }
}

fn read<Q: FromPairs>(pairs: &Pairs<'_>) -> Result<(), BadParameter> {
    Q::from_pairs(pairs).map(drop)
}

/// What a route takes at the door, beside the host and the origin, which every route checks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Takes {
    /// A credential, `Authorization: Bearer <token>`, which stands for the actor of the request:
    /// the token of `api.json` or the credential of a page.
    Credential,
    /// The token of `api.json` and no credential of a page, as `POST /v1/codes` takes: a page's
    /// credential is `403 token_needed`, so that a page makes no code that opens another page.
    Installation,
    /// A one-time code in its body and no credential, as `POST /v1/open` does. Such a route has no
    /// actor of its request: the actor is the one that made the code.
    Code,
}

/// One route. Two routes are the same route where their ids, methods and paths are, since a test
/// holds that no two routes of [`ROUTES`] share an id or a method and a path.
#[derive(Clone, Copy)]
pub struct Route {
    /// Its id, by which the examples and the ledger of routes name it: `runs.list`.
    pub id: &'static str,
    /// The method.
    pub method: Method,
    /// The path, from `/v1`.
    pub path: &'static str,
    /// The resource it belongs to.
    pub resource: Resource,
    /// What it takes at the door. A route takes a credential unless the table says otherwise.
    pub takes: Takes,
    /// The parameters of its path, in their order.
    pub path_params: &'static [PathParam],
    /// What its query takes.
    pub query: Query,
    /// The schema of its body, or `None` for a route that takes no body.
    pub request: Option<SchemaFn>,
    /// What it answers on success.
    pub answer: Answer,
    /// The codes it may answer with beyond those of the door and of finding the route, which every
    /// route may give.
    pub errors: &'static [ErrorCode],
    /// One sentence for the document.
    pub summary: &'static str,
}

impl PartialEq for Route {
    fn eq(&self, other: &Self) -> bool {
        (self.id, self.method, self.path) == (other.id, other.method, other.path)
    }
}

impl Eq for Route {}

impl core::fmt::Debug for Route {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} ({} {})", self.id, self.method.name(), self.path)
    }
}

impl Route {
    /// The path with the example of each parameter in its place: a request that reaches the route.
    pub fn example_path(&self) -> String {
        let mut path = self.path.to_owned();
        for param in self.path_params {
            path = path.replace(&format!("{{{}}}", param.name), param.example);
        }
        path
    }
}

pub(super) fn schema<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

const RUN: PathParam = PathParam {
    name: "run",
    what: "the id of a run",
    example: "019af463-8f9b-7001-8203-040506070809",
};
const AGENT: PathParam = PathParam {
    name: "agent",
    what: "the id of an agent",
    example: "019af463-8f9b-7003-8203-040506070809",
};
const SESSION: PathParam = PathParam {
    name: "session",
    what: "the id of a session",
    example: "019af463-8f9b-7004-8203-040506070809",
};

const ITEM: PathParam = PathParam {
    name: "item",
    what: "the id of a needs-you item",
    example: "019af463-8f9b-7005-8203-040506070809",
};

const PROPOSAL: PathParam = PathParam {
    name: "proposal",
    what: "the id of a proposal",
    example: "019af463-8f9b-7005-8203-040506070809",
};

const EVENT: PathParam = PathParam {
    name: "event",
    what: "the id of an event: a UUID of any version, in its lower-case hyphenated form",
    example: "019af463-8f9b-7007-8203-040506070809",
};

const HANDLE: PathParam = PathParam {
    name: "handle",
    what: "a handle of the vault, percent-encoded as one segment",
    example: "vault%3Aclient%2Freports-db",
};
/// The parameter `task` of a path.
const TASK: PathParam = PathParam {
    name: "task",
    what: "the id of a task",
    example: "019af463-8f9b-7008-8203-040506070809",
};

/// The parameter `line` of a path.
const LINE: PathParam = PathParam {
    name: "line",
    what: "the id of a line of the checklist of a task",
    example: "019af463-8f9b-7009-8203-040506070809",
};

/// What a command can be refused with, beside the refusals of the door: the body, and the rules of
/// [`super::command`].
const COMMAND: &[ErrorCode] = &[
    ErrorCode::BadParameter,
    ErrorCode::BadBody,
    ErrorCode::BodyTooLarge,
    ErrorCode::CommandConflict,
    ErrorCode::CommandRefused,
];
/// What a command on one thing, a handle, an item, a session, an account or the place of a budget, can be
/// refused with: those of every command, and a path or a place that names nothing.
const COMMAND_ON_ONE: &[ErrorCode] = &[
    ErrorCode::BadParameter,
    ErrorCode::NotFound,
    ErrorCode::BadBody,
    ErrorCode::BodyTooLarge,
    ErrorCode::CommandConflict,
    ErrorCode::CommandRefused,
];
const LIST: &[ErrorCode] = &[ErrorCode::BadParameter];
const ONE: &[ErrorCode] = &[ErrorCode::BadParameter, ErrorCode::NotFound];

/// Every route of phase 1.
pub const ROUTES: &[Route] = &[
    Route {
        id: "installation.get",
        method: Method::Get,
        path: "/v1/installation",
        resource: Resource::Installation,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<Installation>),
        errors: &[ErrorCode::BadParameter],
        summary: "The installation: its node, its version, and the resources it serves.",
    },
    Route {
        id: "actor.get",
        method: Method::Get,
        path: "/v1/actor",
        resource: Resource::Actor,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<ActorView>),
        errors: &[ErrorCode::BadParameter],
        summary: "The actor that the credential of the request stands for.",
    },
    Route {
        id: "projects.list",
        method: Method::Get,
        path: "/v1/projects",
        resource: Resource::Projects,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<ProjectsQuery>(),
        request: None,
        answer: Answer::Json(schema::<ProjectPage>),
        errors: LIST,
        summary: "The project tree, in its order.",
    },
    Route {
        id: "runs.list",
        method: Method::Get,
        path: "/v1/runs",
        resource: Resource::Runs,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<RunsQuery>(),
        request: None,
        answer: Answer::Json(schema::<SiftedRuns>),
        errors: LIST,
        summary: "Runs, newest first.",
    },
    Route {
        id: "runs.get",
        method: Method::Get,
        path: "/v1/runs/{run}",
        resource: Resource::Runs,
        takes: Takes::Credential,
        path_params: &[RUN],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<RunView>>),
        errors: ONE,
        summary: "One run, with its totals.",
    },
    Route {
        id: "runs.tree",
        method: Method::Get,
        path: "/v1/runs/{run}/tree",
        resource: Resource::Runs,
        takes: Takes::Credential,
        path_params: &[RUN],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<RunTree>>),
        errors: ONE,
        summary: "One run with its agents and their sessions, in one answer.",
    },
    Route {
        id: "agents.list",
        method: Method::Get,
        path: "/v1/agents",
        resource: Resource::Agents,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<AgentsQuery>(),
        request: None,
        answer: Answer::Json(schema::<SiftedAgents>),
        errors: LIST,
        summary: "Agents, by their starts.",
    },
    Route {
        id: "agents.get",
        method: Method::Get,
        path: "/v1/agents/{agent}",
        resource: Resource::Agents,
        takes: Takes::Credential,
        path_params: &[AGENT],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<AgentView>>),
        errors: ONE,
        summary: "One agent, with its totals.",
    },
    Route {
        id: "agents.uses",
        method: Method::Get,
        path: "/v1/agents/{agent}/uses",
        resource: Resource::Agents,
        takes: Takes::Credential,
        path_params: &[AGENT],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<Uses>>),
        errors: ONE,
        summary: "What one agent used.",
    },
    Route {
        id: "agents.rotate",
        method: Method::Post,
        path: "/v1/agents/{agent}/rotate",
        resource: Resource::Agents,
        takes: Takes::Credential,
        path_params: &[AGENT],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<RotateBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Goes on with the work of an agent in its next session, from a handoff or a pack, and records it as session.launched, or as session.prompted where the agent is asked for its handoff first. By the way pack it ends what still runs in a session that Hive runs, and by every other way it is refused then, 422 command_refused. A session that runs in a process which Hive did not start is rotated by no way. Where the agent goes on in another session than the one that the person was shown, it is 409 command_conflict and nothing is done. It is the person's alone, as a prompt is: a command that a process of a session sends is refused, 422 command_refused. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting.",
    },
    Route {
        id: "sessions.list",
        method: Method::Get,
        path: "/v1/sessions",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<SessionsQuery>(),
        request: None,
        answer: Answer::Json(schema::<SiftedSessions>),
        errors: LIST,
        summary: "Sessions, newest first.",
    },
    Route {
        id: "sessions.get",
        method: Method::Get,
        path: "/v1/sessions/{session}",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<SessionView>>),
        errors: ONE,
        summary: "One session, with its state, its cache and its totals.",
    },
    Route {
        id: "sessions.launch",
        method: Method::Post,
        path: "/v1/sessions",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<LaunchBody>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Launches a session of a new agent with a brief, placed by the router, and records it as session.launched. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting. While the log holds events that are not known and that may have been a stop or a limit of the person, it is refused the same where it does not carry their number as the yes of the person. While the server does not know yet every session that runs, one of which may have sent it, it is 503 busy: nothing was started, and the same command may be sent again.",
    },
    Route {
        id: "sessions.prompt",
        method: Method::Post,
        path: "/v1/sessions/{session}/prompt",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<PromptBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Sends a follow-up prompt into a live session that Hive launched, and records it as session.prompted. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting.",
    },
    Route {
        id: "sessions.interrupt",
        method: Method::Post,
        path: "/v1/sessions/{session}/interrupt",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Interrupts the turn of a live session that Hive launched, which then waits for its next prompt, and records it as session.interrupted. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting.",
    },
    Route {
        id: "sessions.stop",
        method: Method::Post,
        path: "/v1/sessions/{session}/stop",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Stops a live session that Hive launched, with the whole tree of its processes, and records it as session.ended with the end stopped. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting.",
    },
    Route {
        id: "sessions.continue",
        method: Method::Post,
        path: "/v1/sessions/{session}/continue",
        resource: Resource::Sessions,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ContinueBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Goes on with the work of a session that ended, whether Hive launched it or the person started it: in it, recorded as session.resumed, or in the next session of its agent, recorded as session.launched. While its own process still runs, or nothing says that it has ended, it is refused 422 command_refused, since no second process is started on a session. So is a return to a session of the agent while the agent goes on in another one, and one to a session that may be open on another system, until the person says that it is closed there. It is the person's alone, as a prompt is: a command that a process of a session sends is refused, 422 command_refused. While the installation's setting steer is off, it is refused 422 command_refused, which names the setting.",
    },
    Route {
        id: "events.list",
        method: Method::Get,
        path: "/v1/events",
        resource: Resource::Events,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<EventsQuery>(),
        request: None,
        answer: Answer::Json(schema::<EventPage>),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::CursorMalformed,
            ErrorCode::CursorUnknown,
        ],
        summary: "A page of the log, in its order, after a cursor.",
    },
    Route {
        id: "events.live",
        method: Method::Get,
        path: "/v1/events/live",
        resource: Resource::Events,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<LiveQuery>(),
        request: None,
        answer: Answer::Stream(FRAMES),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::CursorMalformed,
            ErrorCode::Busy,
        ],
        summary: "The live stream: the events after a cursor, and then each event as it comes.",
    },
    Route {
        id: "events.get",
        method: Method::Get,
        path: "/v1/events/{event}",
        resource: Resource::Events,
        takes: Takes::Credential,
        path_params: &[EVENT],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<EventItem>>),
        errors: ONE,
        summary: "One event, by its id.",
    },
    Route {
        id: "placements.list",
        method: Method::Get,
        path: "/v1/placements",
        resource: Resource::Placements,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<PlacementsQuery>(),
        request: None,
        answer: Answer::Json(schema::<PlacementPage>),
        errors: LIST,
        summary: "What the router decided for sessions, beside what they run with.",
    },
    Route {
        id: "accounts.list",
        method: Method::Get,
        path: "/v1/accounts",
        resource: Resource::Accounts,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<MarkedQuery>(),
        request: None,
        answer: Answer::Json(schema::<AccountPage>),
        errors: LIST,
        summary: "Accounts with their limits, whole, the share of the chosen projects marked.",
    },
    Route {
        id: "nodes.list",
        method: Method::Get,
        path: "/v1/nodes",
        resource: Resource::Nodes,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<MarkedQuery>(),
        request: None,
        answer: Answer::Json(schema::<NodePage>),
        errors: LIST,
        summary: "Nodes, the sessions of the chosen projects marked.",
    },
    Route {
        id: "cost.get",
        method: Method::Get,
        path: "/v1/cost",
        resource: Resource::Cost,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<CostQuery>(),
        request: None,
        answer: Answer::Json(schema::<CostTable>),
        errors: LIST,
        summary: "Cost, grouped by the keys asked for.",
    },
    Route {
        id: "router.sessions",
        method: Method::Get,
        path: "/v1/router/sessions",
        resource: Resource::Router,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<RouterSessionsQuery>(),
        request: None,
        answer: Answer::Json(schema::<RouterSessionPage>),
        errors: LIST,
        summary: "What the router decided for each session, beside what the session cost and what it would have cost as decided.",
    },
    Route {
        id: "findings.list",
        method: Method::Get,
        path: "/v1/findings",
        resource: Resource::Findings,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<FindingsQuery>(),
        request: None,
        answer: Answer::Json(schema::<FindingPage>),
        errors: LIST,
        summary: "The findings that the detectors recorded about runs, each in the words of its detector and with whether its detector is shown, newest first.",
    },
    Route {
        id: "tasks.list",
        method: Method::Get,
        path: "/v1/tasks",
        resource: Resource::Tasks,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<TasksQuery>(),
        request: None,
        answer: Answer::Json(schema::<TaskPage>),
        errors: LIST,
        summary: "The tasks of the runs, those that Hive keeps and those mirrored from a harness's own list, each with the session whose list holds it, in the order in which they were made. The counts of tasks on a card also take, and this list does not list, a task whose changes the log holds and not its creation, a task whose creation names no run or a run that the views do not hold, and a task whose record the core refuses, such as one whose checklist names an item twice.",
    },
    Route {
        id: "secrets.list",
        method: Method::Get,
        path: "/v1/secrets",
        resource: Resource::Secrets,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<SecretPage>),
        errors: LIST,
        summary: "The handles of the vault, each with where its value is kept, who may use it and whether the sanitizer guards it, and never a value.",
    },
    Route {
        id: "secrets.get",
        method: Method::Get,
        path: "/v1/secrets/{handle}",
        resource: Resource::Secrets,
        takes: Takes::Credential,
        path_params: &[HANDLE],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<SecretOne>),
        errors: ONE,
        summary: "One handle of the vault, and never its value.",
    },
    Route {
        id: "secrets.store",
        method: Method::Post,
        path: "/v1/secrets",
        resource: Resource::Secrets,
        takes: Takes::Installation,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<StoreBody>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Records a value that hive secrets stored under a handle on the node of the daemon, as secret.stored. The value never comes.",
    },
    Route {
        id: "secrets.rotated",
        method: Method::Post,
        path: "/v1/secrets/{handle}/rotated",
        resource: Resource::Secrets,
        takes: Takes::Installation,
        path_params: &[HANDLE],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<RotatedBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Records that the value of a handle was replaced, as secret.rotated. The value never comes.",
    },
    Route {
        id: "secrets.scope",
        method: Method::Post,
        path: "/v1/secrets/{handle}/scope",
        resource: Resource::Secrets,
        takes: Takes::Installation,
        path_params: &[HANDLE],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ScopeBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Records who may use a handle from now, as secret.scoped.",
    },
    Route {
        id: "secrets.remove",
        method: Method::Post,
        path: "/v1/secrets/{handle}/remove",
        resource: Resource::Secrets,
        takes: Takes::Installation,
        path_params: &[HANDLE],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Records that the value of a handle was removed from its backend, as secret.removed.",
    },
    Route {
        id: "secrets.use",
        method: Method::Post,
        path: "/v1/secrets/{handle}/use",
        resource: Resource::Secrets,
        takes: Takes::Installation,
        path_params: &[HANDLE],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<UseBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Admits one use of the value of a handle by the session of a grant before the helper of the vault reads it, and records it as secret.used with the tree of the grant and no actor: the one command whose event does not carry the actor of its credential. A use that the scope does not allow is refused, 422 command_refused, and recorded as secret.denied.",
    },
    Route {
        id: "inbox.list",
        method: Method::Get,
        path: "/v1/inbox",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<InboxQuery>(),
        request: None,
        answer: Answer::Json(schema::<InboxPage>),
        errors: LIST,
        summary: "The needs-you items that wait for the person, in the order of what their wait costs at the time of the answer, then those put aside, each with the agents it blocks and the way an answer goes back. An item that was answered stays in it, in the state answered and in the place that it had, while its answer may not have reached its session: went of its answer says how far that came.",
    },
    Route {
        id: "inbox.rules",
        method: Method::Get,
        path: "/v1/inbox/rules",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<ProjectsQuery>(),
        request: None,
        answer: Answer::Json(schema::<RulePage>),
        errors: LIST,
        summary: "The standing rules in force, the installation's first and then those of each project's file, each with the items it answered or will take.",
    },
    Route {
        id: "inbox.rules.declared",
        method: Method::Get,
        path: "/v1/inbox/rules/declared",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<DeclaredRules>>),
        errors: &[ErrorCode::BadParameter],
        summary: "The standing rules as the definition files declare them now, with the projects and the folders in which they hold: each with its whole form, where it stands, whether it is in force, why it lapsed and what differs from what a person confirmed last, and with the hash that inbox.rules.confirm takes.",
    },
    Route {
        id: "inbox.rules.confirm",
        method: Method::Post,
        path: "/v1/inbox/rules/confirm",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ConfirmRulesRequest>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Confirms the declared standing rules as a whole, by the hash that the person was shown, so that those that answer come into force. Where the files declare something else by now, where the person confirmed since, or where other folders fall to another project than the person was shown, it is 409 command_conflict. It is the person's alone, as an answer is. While the server does not know yet every session that runs, one of which may have sent it, it is 503 busy: nothing was confirmed, and the same command may be sent again.",
    },
    Route {
        id: "inbox.get",
        method: Method::Get,
        path: "/v1/inbox/{item}",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[ITEM],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<InboxItemView>>),
        errors: ONE,
        summary: "One needs-you item, waiting or closed, with the answer in force.",
    },
    Route {
        id: "inbox.words",
        method: Method::Get,
        path: "/v1/inbox/{item}/words",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[ITEM],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<ItemWords>>),
        errors: ONE,
        summary: "The words of one needs-you item whole, each text up to 65536 bytes: its question, its options and the answer in force, which inbox.get gives the start of. It gives no other text of the store.",
    },
    Route {
        id: "inbox.answer",
        method: Method::Post,
        path: "/v1/inbox/{item}/answer",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[ITEM],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<AnswerRequest>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Answers an item as the person of the credential: an option, words, or both. An answer that does not fit its question, to an item that is closed, or from the processes of a session is refused, and one whose seen is not the answer in force is a conflict. An answered item that the list still gives takes another one.",
    },
    Route {
        id: "inbox.defer",
        method: Method::Post,
        path: "/v1/inbox/{item}/defer",
        resource: Resource::Inbox,
        takes: Takes::Credential,
        path_params: &[ITEM],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<DeferRequest>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Puts an item aside until a time, after which it waits again in its place. An answered item that the list still gives is put aside too. A time that has passed, or an item that is closed, is refused.",
    },
    Route {
        id: "transcripts.get",
        method: Method::Get,
        path: "/v1/transcripts/{session}",
        resource: Resource::Transcripts,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<TranscriptQuery>(),
        request: None,
        answer: Answer::Json(schema::<TranscriptPage>),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::CursorMalformed,
            ErrorCode::CursorUnknown,
            ErrorCode::NotFound,
            ErrorCode::Busy,
        ],
        summary: "A page of the conversation of a session of this node, read from the harness's own transcript: the newest items, or those before a cursor. A session with no transcript to read is answered with the reason. A request of which the server can tell that a process of a session sent it is refused 403 origin_refused.",
    },
    Route {
        id: "transcripts.live",
        method: Method::Get,
        path: "/v1/transcripts/{session}/live",
        resource: Resource::Transcripts,
        takes: Takes::Credential,
        path_params: &[SESSION],
        query: Query::of::<TranscriptLiveQuery>(),
        request: None,
        answer: Answer::Stream(TRANSCRIPT_FRAMES),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::CursorMalformed,
            ErrorCode::NotFound,
            ErrorCode::Busy,
        ],
        summary: "The live stream of the conversation of a session of this node: the lines after a cursor, and then each line as the harness writes it. A request of which the server can tell that a process of a session sent it is refused 403 origin_refused.",
    },
    Route {
        id: "budgets.set",
        method: Method::Post,
        path: "/v1/budgets",
        resource: Resource::Budgets,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<BudgetBody>),
        answer: Answer::AcceptedWith(schema::<BudgetAccepted>),
        errors: COMMAND_ON_ONE,
        summary: "Sets the budget of a run, a project or an account, changes its cap or takes it away, and records it as budget.set. It replaces no other cap, so the answer names every other one that holds all the work of the place, whatever is left of it, with where it stands, and says what could not be asked for one. A cap that holds a part of that work alone is not named and may still refuse that part. The last command holds. Only the person sets a budget: a command that a process of a session sends is refused, 422 command_refused.",
    },
    Route {
        id: "titles.list",
        method: Method::Get,
        path: "/v1/titles",
        resource: Resource::Titles,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<TitlesQuery>(),
        request: None,
        answer: Answer::Json(schema::<TitlePage>),
        errors: &[ErrorCode::BadParameter],
        summary: "The titles of sessions of this node, each read from the end of the harness's own transcript. A session without one has no entry, and one that the server does not know is no error. A request of which the server can tell that a process of a session sent it is refused 403 origin_refused.",
    },
    Route {
        id: "project-moves.list",
        method: Method::Get,
        path: "/v1/project-moves",
        resource: Resource::ProjectMoves,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<MovePage>),
        errors: LIST,
        summary: "The projects that have not the place that they had by the project files, or that no file declares any more, so that no work of theirs is launched by the router's rules: each with the place that it had, what the files say now, the pins that hold in each place, and the hash that project-moves.confirm takes.",
    },
    Route {
        id: "project-moves.confirm",
        method: Method::Post,
        path: "/v1/project-moves",
        resource: Resource::ProjectMoves,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ConfirmMove>),
        answer: Answer::AcceptedWith(schema::<MoveAccepted>),
        errors: COMMAND,
        summary: "Says of one project that it moved, so that its new place is the one that is kept, or that it is gone, by the hash of what the person was shown. Where the files say something else by now, or the project waits no more, it is 409 command_conflict. No event records it, so the answer names none. It is the person's alone, as an answer is: a command that a process of a session sends is refused, 422 command_refused.",
    },
    Route {
        id: "templates.list",
        method: Method::Get,
        path: "/v1/templates",
        resource: Resource::Templates,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<DeclaredTemplates>>),
        errors: &[ErrorCode::BadParameter],
        summary: "The templates that Hive ships and those that the definition files declare now: each with its words, the points it stands on, what carries it out, and how it stands against what a person confirmed last, with the projects in whose folders those of a project act, and with the hash that templates.confirm takes.",
    },
    Route {
        id: "templates.confirm",
        method: Method::Post,
        path: "/v1/templates/confirm",
        resource: Resource::Templates,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ConfirmTemplatesRequest>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Confirms the declared templates as a whole, by the hash that the person was shown, so that they come into force, those of a project in the folders that the person was shown: their scripts run as the person. A client sends the hash of what it showed, and nothing where that is another one than the server gives. Where the files declare something else by now, or the person confirmed since, it is 409 command_conflict. Where nobody can confirm them as they stand it is 422 command_refused. It is the person's alone: a command that a process of a session sends is 422 command_refused too.",
    },
    Route {
        id: "account-order.set",
        method: Method::Post,
        path: "/v1/account-order",
        resource: Resource::AccountOrder,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<OrderBody>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Puts the accounts of the person in another order, in the line order of the accounts file, and records it as account.reordered. It names the order that the person was shown, which is judged first: where the list has another one by then, it is 409 command_conflict whatever the new order holds. It is the person's alone: a command that a process of a session sends is refused, 422 command_refused.",
    },
    Route {
        id: "account-order.skip",
        method: Method::Post,
        path: "/v1/account-order/skips",
        resource: Resource::AccountOrder,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<SkipBody>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Leaves an account of the person out of the order until a time or until the person takes it back, or takes that back, and records it as account.skip_set. It is the person's alone: a command that a process of a session sends is refused, 422 command_refused.",
    },
    Route {
        id: "kept-tasks.create",
        method: Method::Post,
        path: "/v1/kept-tasks",
        resource: Resource::KeptTasks,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<CreateTask>),
        answer: Answer::AcceptedWith(schema::<TaskAccepted>),
        errors: COMMAND,
        summary: "Makes a task that Hive keeps, with its checklist of 50 lines at the most, and records it as task.created. It is todo, and the answer names it. A line that names a script starts nothing by being written. A process of a session acts as its agent, in its own run alone. What the sender may not do, an unknown run or owner, and a text in which the sanitizer finds a secret are refused, 422 command_refused, and nothing is kept.",
    },
    Route {
        id: "kept-tasks.change",
        method: Method::Post,
        path: "/v1/kept-tasks/{task}/change",
        resource: Resource::KeptTasks,
        takes: Takes::Credential,
        path_params: &[TASK],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<ChangeTask>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Gives a task another title, status, owner or checklist, and records it as task.retitled and task.updated: where it writes both, the answer names the later one. A change whose seen is not the latest event of the task is a conflict. One that would change nothing, one that the sender may not make, one of a task that mirrors a harness's own list, and one with a text in which the sanitizer finds a secret are refused, 422 command_refused. A line that stays and that the checklist does not have is 404 not_found.",
    },
    Route {
        id: "kept-tasks.tick",
        method: Method::Post,
        path: "/v1/kept-tasks/{task}/lines/{line}/tick",
        resource: Resource::KeptTasks,
        takes: Takes::Credential,
        path_params: &[TASK, LINE],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<TickLine>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Ticks a line of a task with its evidence, as the agent that the line names, and records it as task.item_checked. A seen that is no event of the task is a conflict, and so is a line that was ticked, or a task that was taken back from done, after it. A line that seen knew as ticked is refused, 422 command_refused. A line of a script is ticked by the end of its script, and one of the person by their answer to its review in the inbox: both are refused here, 422 command_refused.",
    },
    Route {
        id: "kept-tasks.untick",
        method: Method::Post,
        path: "/v1/kept-tasks/{task}/lines/{line}/untick",
        resource: Resource::KeptTasks,
        takes: Takes::Credential,
        path_params: &[TASK, LINE],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<UntickLine>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Takes the tick of a line back, whoever gave it, and records it as task.item_unchecked. A tick that no longer counts is a conflict. It is the person's alone, and of a task that is not closed: any other is refused, 422 command_refused.",
    },
    Route {
        id: "kept-tasks.words",
        method: Method::Get,
        path: "/v1/kept-tasks/{task}/words",
        resource: Resource::KeptTasks,
        takes: Takes::Credential,
        path_params: &[TASK],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<TaskWords>>),
        errors: ONE,
        summary: "The texts of a task, each up to 65536 bytes: its title, its description, and of each line what has to hold, the command of its script and what its tick gives to read. With them the latest event of the task and the tick of each line, which kept-tasks.change and kept-tasks.untick take. It gives no other text of the store, and a process of a session those of its own run alone: a task of another run is 404 not_found for it, and where the server cannot tell the session of a process it is refused, 403 origin_refused.",
    },
    Route {
        id: "messages.send",
        method: Method::Post,
        path: "/v1/messages",
        resource: Resource::Messages,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<SendMessage>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Sends a message from the agent of the session whose process asks to another agent of its run, and records it as agent.message_sent. The receiver is told that an agent wrote it: it is never the word of the person. 202 says that it is kept, and not that it was read. Past the bound of what waits for its receiver, or of what the two sent each other, and while the installation's setting steer is off, it is refused, 422 command_refused.",
    },
    Route {
        id: "unknown-events.list",
        method: Method::Get,
        path: "/v1/unknown-events",
        resource: Resource::UnknownEvents,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<UnknownEvents>>),
        errors: &[ErrorCode::BadParameter],
        summary: "The events that the log holds and that are not known any more, since a disk lost what they said: how many wait for the person's word, how many the person accepted, and each of those that wait with its place in the log, why it does not read and what is still known of it. It names each index of the store too that may be the last trace of a lost event. The hash of it all is what unknown-events.accept takes.",
    },
    Route {
        id: "unknown-events.accept",
        method: Method::Post,
        path: "/v1/unknown-events/accept",
        resource: Resource::UnknownEvents,
        takes: Takes::Installation,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<AcceptUnknownRequest>),
        answer: Answer::Accepted,
        errors: COMMAND,
        summary: "Says that the person looked at the events and the indexes of the list and knows of them, by the hash that they were shown, so that Hive asks about these no more and makes such an index anew. Where the list is another one by now, as after a further row was damaged, it is 409 command_conflict and nothing is recorded: a client shows what is new and asks again. It is the person's alone, and a client asks for it at a terminal: it takes no credential of a page, and a command that a process of a session sends is refused, 422 command_refused, as is one while a session runs of which the server knows no process. It turns nothing on.",
    },
    Route {
        id: "proposals.list",
        method: Method::Get,
        path: "/v1/proposals",
        resource: Resource::Proposals,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<ProposalsQuery>(),
        request: None,
        answer: Answer::Json(schema::<ProposalPage>),
        errors: LIST,
        summary: "The proposals to change a file that the person keeps: those that wait, by the saving that each expects, then those that are decided. One that waits and is known to be past accepting is left out and counted in left_out: it is still read by its id and can still be rejected. It is the person's to read: a request that a process of a session sends is refused, 403 origin_refused.",
    },
    Route {
        id: "proposals.sets",
        method: Method::Get,
        path: "/v1/proposals/sets",
        resource: Resource::Proposals,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<ProjectsQuery>(),
        request: None,
        answer: Answer::Json(schema::<UnusedSets>),
        errors: LIST,
        summary: "What the sessions of each role were given and never used, by a count of the log that the server makes beside its answers: the tools, the servers and the skills, with how many sessions were given each and how many requests carried it, and how much is not told since it may have been used. It says when the count was made, from when on it counts the sessions, and whether a new one is being made. It is the person's to read, as the list of the proposals is.",
    },
    Route {
        id: "proposals.get",
        method: Method::Get,
        path: "/v1/proposals/{proposal}",
        resource: Resource::Proposals,
        takes: Takes::Credential,
        path_params: &[PROPOSAL],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<ProposalWhole>>),
        errors: ONE,
        summary: "One proposal as a person judges it: its diff, the findings behind it in words, the effect that is expected, what accepting it would do, and why it could not be accepted as things stand. It is the person's to read, as the list is.",
    },
    Route {
        id: "proposals.decide",
        method: Method::Post,
        path: "/v1/proposals/{proposal}/decide",
        resource: Resource::Proposals,
        takes: Takes::Credential,
        path_params: &[PROPOSAL],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<DecideRequest>),
        answer: Answer::Accepted,
        errors: COMMAND_ON_ONE,
        summary: "Accepts or rejects a proposal, by the reference of the diff that the person was shown. Accepting makes one commit that holds that diff and nothing else, or writes the file where it lies in no repository. Where that cannot be done it is 422 command_refused with the reason and nothing has changed; a proposal that is decided already, another diff, and a decision while another one on the same proposal is under way are 409 command_conflict. So is the rejection of a proposal whose change stands already, as where the server ended between the commit and its record: the message says what stands, and accepting the proposal again records it. It is the person's alone, as an answer is: a command that a process of a session sends is refused, 422 command_refused.",
    },
    Route {
        id: "rotations.get",
        method: Method::Get,
        path: "/v1/rotations/{agent}",
        resource: Resource::Rotations,
        takes: Takes::Credential,
        path_params: &[AGENT],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<One<RotationView>>),
        errors: ONE,
        summary: "What a rotation of one agent would do now, what a return to its session would do once that ended, what each would cost, and what it would be refused with. Nothing is done.",
    },
    Route {
        id: "caps.list",
        method: Method::Get,
        path: "/v1/caps",
        resource: Resource::Caps,
        takes: Takes::Credential,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Json(schema::<CapPage>),
        errors: LIST,
        summary: "Every cap that stands on what a run, a project or an account may spend, whether a command set it or a file holds it, with what was spent of it, what is held of it and what the router has left for new work.",
    },
    Route {
        id: "codes.make",
        method: Method::Post,
        path: "/v1/codes",
        resource: Resource::Codes,
        takes: Takes::Installation,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: None,
        answer: Answer::Created(schema::<CodeView>),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::BadBody,
            ErrorCode::BodyTooLarge,
        ],
        summary: "A one-time code for a page of the web UI, which lives a minute and is used once.",
    },
    Route {
        id: "open.redeem",
        method: Method::Post,
        path: "/v1/open",
        resource: Resource::Open,
        takes: Takes::Code,
        path_params: &[],
        query: Query::of::<NoQuery>(),
        request: Some(schema::<OpenRequest>),
        answer: Answer::Json(schema::<Credential>),
        errors: &[
            ErrorCode::BadParameter,
            ErrorCode::CodeRefused,
            ErrorCode::BadBody,
            ErrorCode::BodyTooLarge,
        ],
        summary: "Hands in a one-time code, without a credential, for a credential of the actor that made it.",
    },
];

/// The route of an id, such as `runs.list`.
pub fn route(id: &str) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.id == id)
}

/// What a path and a method lead to. The door finds it, and a server takes it from what passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Found<'a> {
    /// A route, with the values of its path parameters by name, as the path has them.
    Route(&'static Route, Vec<(&'static str, &'a str)>),
    /// The path of a route under a method that it does not take: `405`, with the methods that the
    /// path takes, for the header `Allow`, never none.
    Method(Vec<Method>),
    /// A path under a reserved resource: `501 not_built`.
    Reserved(Resource),
    /// No route: `404`.
    Nothing,
}

impl Found<'_> {
    /// The body of the answer where the request reaches no route, or `None` where it does.
    pub fn problem(&self) -> Option<Problem> {
        match self {
            Self::Route(..) => None,
            Self::Method(_) => Some(Problem::new(
                ErrorCode::MethodNotAllowed,
                "This path does not take this method.",
            )),
            Self::Reserved(resource) => Some(Problem::new(
                ErrorCode::NotBuilt,
                format!(
                    "The resource {} is reserved for phase {} and is not built yet.",
                    resource.name(),
                    resource.phase().unwrap_or(0)
                ),
            )),
            Self::Nothing => Some(Problem::new(ErrorCode::NotFound, "No route has this path.")),
        }
    }
}

/// Finds the route of a request by its method, as it came, and its path, without the query.
///
/// A path under a reserved resource is [`Found::Reserved`], whatever the method. Of the routes
/// whose path fits, the one with a static segment where another has a parameter comes first, at
/// the first segment where they differ, so `/v1/events/live` is the stream and `/v1/events/<id>`
/// one event. A parameter takes one segment that is not empty, as it came. A path that a route
/// has with another method is [`Found::Method`], and a path that no route has is
/// [`Found::Nothing`], whatever the method.
///
/// The door calls it on the request that it decides on, and no server calls it: a server takes the
/// route from what passed the door, so that what passed and the route are of one request.
pub(crate) fn find(method: Method, path: &str) -> Found<'_> {
    find_in(ROUTES, method, path)
}

fn find_in<'a>(routes: &'static [Route], method: Method, path: &'a str) -> Found<'a> {
    let Some(rest) = path.strip_prefix("/v1/") else {
        return Found::Nothing;
    };
    let segments: Vec<&'a str> = rest.split('/').collect();
    if let Some(resource) = Resource::named(segments[0])
        && resource.reserved()
    {
        return Found::Reserved(resource);
    }
    let fits = |route: &Route| -> Option<Vec<bool>> {
        let template: Vec<&str> = route.path.strip_prefix("/v1/")?.split('/').collect();
        (template.len() == segments.len()).then_some(())?;
        template
            .iter()
            .zip(&segments)
            .map(|(part, segment)| {
                let param = part.starts_with('{');
                (param && !segment.is_empty() || *part == *segment).then_some(param)
            })
            .collect()
    };
    let best = routes
        .iter()
        .filter_map(|route| fits(route).map(|rank| (rank, route.path)))
        .min_by(|(a, _), (b, _)| a.cmp(b));
    let Some((_, template)) = best else {
        return Found::Nothing;
    };
    let at_path: Vec<&'static Route> = routes.iter().filter(|r| r.path == template).collect();
    let Some(route) = at_path.iter().find(|route| route.method == method) else {
        return Found::Method(at_path.iter().map(|route| route.method).collect());
    };
    let params = route
        .path
        .trim_start_matches("/v1/")
        .split('/')
        .zip(&segments)
        .filter_map(|(part, segment)| {
            let name = part.strip_prefix('{')?.strip_suffix('}')?;
            let param = route.path_params.iter().find(|p| p.name == name)?;
            Some((param.name, *segment))
        })
        .collect();
    Found::Route(route, params)
}

/// The value of the path parameter `name`, read as its type, or the refusal of the request:
/// `400 bad_parameter` with the name of the parameter. A value that reads and names nothing is the
/// route's to answer, with `404`.
pub fn path_value<T: FromStr>(
    params: &[(&'static str, &str)],
    name: &str,
) -> Result<T, BadParameter> {
    let value = params
        .iter()
        .find(|(given, _)| *given == name)
        .map(|(_, value)| *value)
        .ok_or_else(|| BadParameter::new(name, "the path has no such parameter"))?;
    value
        .parse()
        .map_err(|_| BadParameter::new(name, format!("{value:?} is no id of what the path names")))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::id::RunId;

    use super::*;

    /// The surface of phase 1, written out by hand: every route by its id, method and path. A
    /// route that is added to [`ROUTES`] is added here as well, in the same change, so that the
    /// checks that run over every route are seen to take it in, and the reviewer reads the new
    /// surface in one place.
    const SURFACE: &[(&str, &str, &str)] = &[
        ("installation.get", "GET", "/v1/installation"),
        ("actor.get", "GET", "/v1/actor"),
        ("projects.list", "GET", "/v1/projects"),
        ("runs.list", "GET", "/v1/runs"),
        ("runs.get", "GET", "/v1/runs/{run}"),
        ("runs.tree", "GET", "/v1/runs/{run}/tree"),
        ("agents.list", "GET", "/v1/agents"),
        ("agents.get", "GET", "/v1/agents/{agent}"),
        ("agents.uses", "GET", "/v1/agents/{agent}/uses"),
        ("agents.rotate", "POST", "/v1/agents/{agent}/rotate"),
        ("sessions.list", "GET", "/v1/sessions"),
        ("sessions.get", "GET", "/v1/sessions/{session}"),
        ("sessions.launch", "POST", "/v1/sessions"),
        ("sessions.prompt", "POST", "/v1/sessions/{session}/prompt"),
        (
            "sessions.interrupt",
            "POST",
            "/v1/sessions/{session}/interrupt",
        ),
        ("sessions.stop", "POST", "/v1/sessions/{session}/stop"),
        (
            "sessions.continue",
            "POST",
            "/v1/sessions/{session}/continue",
        ),
        ("events.list", "GET", "/v1/events"),
        ("events.live", "GET", "/v1/events/live"),
        ("events.get", "GET", "/v1/events/{event}"),
        ("placements.list", "GET", "/v1/placements"),
        ("accounts.list", "GET", "/v1/accounts"),
        ("nodes.list", "GET", "/v1/nodes"),
        ("cost.get", "GET", "/v1/cost"),
        ("router.sessions", "GET", "/v1/router/sessions"),
        ("findings.list", "GET", "/v1/findings"),
        ("tasks.list", "GET", "/v1/tasks"),
        ("secrets.list", "GET", "/v1/secrets"),
        ("secrets.get", "GET", "/v1/secrets/{handle}"),
        ("secrets.store", "POST", "/v1/secrets"),
        ("secrets.rotated", "POST", "/v1/secrets/{handle}/rotated"),
        ("secrets.scope", "POST", "/v1/secrets/{handle}/scope"),
        ("secrets.remove", "POST", "/v1/secrets/{handle}/remove"),
        ("secrets.use", "POST", "/v1/secrets/{handle}/use"),
        ("inbox.list", "GET", "/v1/inbox"),
        ("inbox.rules", "GET", "/v1/inbox/rules"),
        ("inbox.rules.declared", "GET", "/v1/inbox/rules/declared"),
        ("inbox.rules.confirm", "POST", "/v1/inbox/rules/confirm"),
        ("inbox.get", "GET", "/v1/inbox/{item}"),
        ("inbox.words", "GET", "/v1/inbox/{item}/words"),
        ("inbox.answer", "POST", "/v1/inbox/{item}/answer"),
        ("inbox.defer", "POST", "/v1/inbox/{item}/defer"),
        ("transcripts.get", "GET", "/v1/transcripts/{session}"),
        ("transcripts.live", "GET", "/v1/transcripts/{session}/live"),
        ("budgets.set", "POST", "/v1/budgets"),
        ("titles.list", "GET", "/v1/titles"),
        ("project-moves.list", "GET", "/v1/project-moves"),
        ("project-moves.confirm", "POST", "/v1/project-moves"),
        ("templates.list", "GET", "/v1/templates"),
        ("templates.confirm", "POST", "/v1/templates/confirm"),
        ("account-order.set", "POST", "/v1/account-order"),
        ("account-order.skip", "POST", "/v1/account-order/skips"),
        ("kept-tasks.create", "POST", "/v1/kept-tasks"),
        ("kept-tasks.change", "POST", "/v1/kept-tasks/{task}/change"),
        (
            "kept-tasks.tick",
            "POST",
            "/v1/kept-tasks/{task}/lines/{line}/tick",
        ),
        (
            "kept-tasks.untick",
            "POST",
            "/v1/kept-tasks/{task}/lines/{line}/untick",
        ),
        ("kept-tasks.words", "GET", "/v1/kept-tasks/{task}/words"),
        ("messages.send", "POST", "/v1/messages"),
        ("unknown-events.list", "GET", "/v1/unknown-events"),
        ("unknown-events.accept", "POST", "/v1/unknown-events/accept"),
        ("proposals.list", "GET", "/v1/proposals"),
        ("proposals.sets", "GET", "/v1/proposals/sets"),
        ("proposals.get", "GET", "/v1/proposals/{proposal}"),
        (
            "proposals.decide",
            "POST",
            "/v1/proposals/{proposal}/decide",
        ),
        ("rotations.get", "GET", "/v1/rotations/{agent}"),
        ("caps.list", "GET", "/v1/caps"),
        ("codes.make", "POST", "/v1/codes"),
        ("open.redeem", "POST", "/v1/open"),
    ];

    /// The routes that take a `POST`: the commands of a session, behind the setting steer, the
    /// commands of the vault, of the budgets and of the inbox, behind the switch of phase 2, the
    /// confirmation of the templates, and the two of the door.
    const POSTS: &[&str] = &[
        "agents.rotate",
        "sessions.launch",
        "sessions.prompt",
        "sessions.interrupt",
        "sessions.stop",
        "sessions.continue",
        "secrets.store",
        "secrets.rotated",
        "secrets.scope",
        "secrets.remove",
        "secrets.use",
        "inbox.rules.confirm",
        "inbox.answer",
        "inbox.defer",
        "budgets.set",
        "project-moves.confirm",
        "templates.confirm",
        "account-order.set",
        "account-order.skip",
        "kept-tasks.create",
        "kept-tasks.change",
        "kept-tasks.tick",
        "kept-tasks.untick",
        "messages.send",
        "unknown-events.accept",
        "proposals.decide",
        "codes.make",
        "open.redeem",
    ];

    /// The routes of the door, which take a `POST` and are no command.
    const DOOR: &[&str] = &["codes.make", "open.redeem"];

    #[test]
    fn the_table_is_the_surface_of_phase_one() {
        for route in ROUTES {
            let row = (route.id, route.method.name(), route.path);
            assert!(
                SURFACE.contains(&row),
                "the route {} ({} {}) of ROUTES is not in SURFACE in routes.rs: add it there, so that the checks that run over every route take it in, and check that the door, the readers and the evolution tests pass on it",
                route.id,
                route.method.name(),
                route.path
            );
        }
        for (id, method, path) in SURFACE {
            assert!(
                ROUTES
                    .iter()
                    .any(|r| (r.id, r.method.name(), r.path) == (*id, *method, *path)),
                "SURFACE in routes.rs names {id} ({method} {path}), which ROUTES does not have: add the route to ROUTES or take the line out of SURFACE"
            );
        }
        let ids: BTreeSet<&str> = ROUTES.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), ROUTES.len(), "two routes share an id in ROUTES");
        let places: BTreeSet<(&str, &str)> =
            ROUTES.iter().map(|r| (r.method.name(), r.path)).collect();
        assert_eq!(
            places.len(),
            ROUTES.len(),
            "two routes share a method and a path in ROUTES"
        );
    }

    #[test]
    fn every_route_belongs_under_its_resource() {
        for route in ROUTES {
            let base = format!("/v1/{}", route.resource.name());
            assert!(
                route.path == base || route.path.starts_with(&format!("{base}/")),
                "the route {} has the path {}, outside {base}: a path starts with the name of its resource",
                route.id,
                route.path
            );
            assert!(
                route.id.starts_with(&format!("{}.", route.resource.name())),
                "the id {} does not start with the name of its resource",
                route.id
            );
            assert!(
                !route.resource.reserved(),
                "{} serves a reserved resource",
                route.id
            );
            let named: Vec<&str> = route
                .path
                .split('/')
                .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
                .collect();
            let params: Vec<&str> = route.path_params.iter().map(|p| p.name).collect();
            assert_eq!(
                named, params,
                "the parameters in the path of {} are not its path_params, in their order",
                route.id
            );
        }
    }

    #[test]
    fn every_route_is_found_by_its_example() {
        for route in ROUTES {
            let path = route.example_path();
            let params: Vec<(&str, &str)> = route
                .path_params
                .iter()
                .map(|p| (p.name, p.example))
                .collect();
            assert_eq!(
                find(route.method, &path),
                Found::Route(route, params),
                "find does not lead {} {path} to the route {}: a route of the same path comes first, or find does not read the path as routes.rs says",
                route.method.name(),
                route.id
            );
        }
    }

    #[test]
    fn a_static_segment_comes_before_a_parameter() {
        const EVENTS: &[Route] = &[
            Route {
                id: "events.get",
                path: "/v1/events/{event}",
                path_params: &[PathParam {
                    name: "event",
                    what: "an event",
                    example: "x",
                }],
                ..ROUTES[0]
            },
            Route {
                id: "events.live",
                path: "/v1/events/live",
                ..ROUTES[0]
            },
        ];
        assert_eq!(
            find_in(EVENTS, Method::Get, "/v1/events/live"),
            Found::Route(&EVENTS[1], vec![])
        );
        assert_eq!(
            find_in(EVENTS, Method::Get, "/v1/events/0193"),
            Found::Route(&EVENTS[0], vec![("event", "0193")])
        );
        assert_eq!(find_in(EVENTS, Method::Get, "/v1/events/"), Found::Nothing);
        assert_eq!(
            find_in(EVENTS, Method::Get, "/v1/events/live/x"),
            Found::Nothing
        );
    }

    #[test]
    fn a_path_of_no_route_is_nothing_and_a_method_it_does_not_take_is_405() {
        for path in [
            "/",
            "/v1",
            "/v1/",
            "/v2/runs",
            "/v1/runs/",
            "/v1/Runs",
            "/v1/run",
            "/v1/runs//tree",
            "/v1/installation/x",
            "/v1/runs?x",
            "/v1/runs/019af463-8f9b-7001-8203-040506070809/stop",
            "/v1/nothing",
            "/elsewhere",
        ] {
            for method in Method::ALL {
                let found = find(method, path);
                assert_eq!(
                    found,
                    Found::Nothing,
                    "{} {path} is not 404: a path that no route has is Found::Nothing under every method, in find_in of routes.rs",
                    method.name()
                );
                assert_eq!(found.problem().map(|problem| problem.status()), Some(404));
            }
        }
        for route in ROUTES {
            let path = route.example_path();
            let allow: Vec<Method> = ROUTES
                .iter()
                .filter(|other| other.path == route.path)
                .map(|other| other.method)
                .collect();
            for method in Method::ALL
                .into_iter()
                .filter(|method| !allow.contains(method))
            {
                let found = find(method, &path);
                assert_eq!(
                    found,
                    Found::Method(allow.clone()),
                    "{} {path} is not 405 with Allow {allow:?}: the path of a route under another method names the methods of the path, in find_in of routes.rs",
                    method.name()
                );
                assert_eq!(found.problem().map(|problem| problem.status()), Some(405));
            }
        }
    }

    #[test]
    fn a_post_reaches_only_the_door_and_the_commands() {
        let posts: Vec<&str> = ROUTES
            .iter()
            .filter(|r| r.method == Method::Post)
            .map(|r| r.id)
            .collect();
        assert_eq!(
            posts, POSTS,
            "only the routes of POSTS in routes.rs take a POST"
        );
        for route in ROUTES {
            if let Found::Route(reached, _) = find(Method::Post, &route.example_path()) {
                assert!(
                    POSTS.contains(&reached.id),
                    "POST {} reaches {reached:?}, which is not one of POSTS in routes.rs",
                    route.example_path()
                );
            }
        }
        for resource in Resource::ALL.into_iter().filter(|r| r.reserved()) {
            let path = format!("/v1/{}/x/answer", resource.name());
            let found = find(Method::Post, &path);
            assert_eq!(
                found,
                Found::Reserved(resource),
                "POST {path} is not the reserved resource {}: a path under a reserved name is 501 whatever the method",
                resource.name()
            );
            assert_eq!(found.problem().map(|problem| problem.status()), Some(501));
        }
    }

    #[test]
    fn no_built_path_under_a_reserved_name() {
        for resource in Resource::ALL.into_iter().filter(|r| r.reserved()) {
            let base = format!("/v1/{}", resource.name());
            for route in ROUTES {
                assert!(
                    route.path != base && !route.path.starts_with(&format!("{base}/")),
                    "the route {} lies under the reserved resource {}: build the resource by moving it out of the reserved list in resource.rs",
                    route.id,
                    resource.name()
                );
            }
            for path in [base.clone(), format!("{base}/"), format!("{base}/a/b/c")] {
                for method in Method::ALL {
                    let found = find(method, &path);
                    assert_eq!(found, Found::Reserved(resource), "{method:?} {path}");
                    let problem = found.problem().unwrap_or_else(|| {
                        panic!("{method:?} {path} reaches a route, where it is 501 not_built")
                    });
                    assert_eq!(problem.error, ErrorCode::NotBuilt);
                    assert!(
                        problem.message.contains(resource.name()),
                        "the problem of {path} does not name the resource {}: {}",
                        resource.name(),
                        problem.message
                    );
                }
            }
        }
    }

    #[test]
    fn every_route_refuses_a_name_it_does_not_take_and_reads_each_it_does() {
        for route in ROUTES {
            let read = route.query.read;
            assert_eq!(read(&[]), Ok(()), "{} refuses an empty query", route.id);
            for unknown in ["token", "access_token", "hive_later"] {
                let refused = read(&[(unknown, "x")]).expect_err(route.id);
                assert_eq!(
                    refused.parameter, unknown,
                    "{} takes the name {unknown}, which it does not list",
                    route.id
                );
            }
            for param in route.query.params {
                let name = param.name;
                let refused = read(&[(name, "!")]).err().unwrap_or_else(|| {
                    panic!(
                        "{} takes {name}=! without reading it: the reader of its query does not read {name}, though its PARAMS list it",
                        route.id
                    )
                });
                assert_eq!(refused.parameter, name, "{}", route.id);
                let twice = read(&[(name, "!"), (name, "!")]).expect_err(name);
                assert_eq!(twice.parameter, name, "{}", route.id);
            }
        }
    }

    #[test]
    fn a_value_of_the_path_reads_as_its_type() {
        let Found::Route(found, params) = find(Method::Get, "/v1/runs/7/tree") else {
            panic!("no route");
        };
        assert_eq!(found.id, "runs.tree");
        let refused =
            path_value::<RunId>(&params, "run").expect_err("a path that holds no id is refused");
        assert_eq!(refused.parameter, "run");
        assert_eq!(refused.problem().status(), 400);
        let path = route("runs.get")
            .expect("the route is in the table of routes")
            .example_path();
        let Found::Route(_, params) = find(Method::Get, &path) else {
            panic!("no route");
        };
        assert_eq!(
            path_value::<RunId>(&params, "run")
                .expect("the path holds the id")
                .to_string(),
            RUN.example
        );
        assert!(
            path_value::<RunId>(&params, "agent").is_err(),
            "a path value that the path does not hold is refused"
        );
        assert!(
            route("runs.nothing").is_none(),
            "a name of no route finds nothing"
        );
    }

    /// A command is answered `202` with the body of `Accepted`, whichever route runs it.
    #[test]
    fn an_accepted_command_is_202_with_the_body_of_accepted() {
        assert_eq!(Answer::Accepted.status(), 202);
        let made = |schemas: Vec<SchemaFn>| {
            let mut generator = SchemaGenerator::default();
            schemas
                .into_iter()
                .map(|schema| schema(&mut generator))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            made(Answer::Accepted.schemas()),
            made(vec![schema::<crate::contract::command::Accepted>])
        );
        assert_ne!(
            made(Answer::Accepted.schemas()),
            made(vec![schema::<Problem>])
        );
    }

    #[test]
    fn the_handle_of_a_secret_is_read_from_its_one_segment() {
        let path = route("secrets.rotated")
            .expect("the route is in the table of routes")
            .example_path();
        let Found::Route(found, params) = find(Method::Post, &path) else {
            panic!("POST {path} reaches no route");
        };
        assert_eq!(found.id, "secrets.rotated");
        let handle = super::super::secrets::path_handle(&params, "handle")
            .expect("the example of the path holds a handle");
        assert_eq!(handle.as_str(), "vault:client/reports-db");
        assert_eq!(
            find(Method::Post, "/v1/secrets/vault:client/reports-db/rotated"),
            Found::Nothing,
            "a handle whose / is not encoded is two segments, and no route"
        );
    }

    #[test]
    fn every_answer_is_a_success() {
        for route in ROUTES {
            assert!(
                matches!(route.answer.status(), 200..=202),
                "{} answers with {}",
                route.id,
                route.answer.status()
            );
            let command = route.answer.is_command();
            assert_eq!(
                command,
                route.method == Method::Post && !DOOR.contains(&route.id),
                "{}: a POST that is not of the door is a command, answered 202 Accepted, and only a command is",
                route.id
            );
            if command {
                for code in [ErrorCode::CommandConflict, ErrorCode::CommandRefused] {
                    assert!(
                        route.errors.contains(&code),
                        "the command {} does not list {code} in its errors in routes.rs",
                        route.id
                    );
                }
            }
            assert!(
                route.method == Method::Post || route.request.is_none(),
                "{} takes a body with a GET: a GET takes none",
                route.id
            );
            if route.method == Method::Post {
                for code in [ErrorCode::BadBody, ErrorCode::BodyTooLarge] {
                    assert!(
                        route.errors.contains(&code),
                        "the POST route {} does not list {code} in its errors in routes.rs, though read_body or no_body of door.rs gives it",
                        route.id
                    );
                }
            }
        }
    }
}
