//! What the routes take in their query, read strictly, in one place for both servers.
//!
//! A server splits the query of a request with [`split`] and hands the pairs to the reader of its
//! route, through [`crate::contract::routes::Route::query`]. Where a reader refuses, the server
//! answers `400` with the [`Problem`] of the refusal: a name that the route does not take, a name
//! given twice, a value that does not read. A list is one parameter with its values separated by
//! commas, `project=<id>,<id>`, each value once, and never the same name twice. So two servers
//! that call these readers refuse the same requests with the same words.
//!
//! Every list of phase 1 takes `project`, a set of projects by id. A parent stands for its
//! subtree: the server expands the set by the project tree when it answers
//! ([`ProjectSet::expand`]), so a request that names a parent covers the children it has then. The
//! answer names the expanded set in its `narrowed`. An id that names no project is refused with
//! `bad_parameter`. A set narrows the view and never the rules. A read of events is the one
//! exception to "when it answers": it admits each event by the tree as it stood at that event
//! ([`ProjectSet::covers`], [`crate::contract::live::Narrowing::admits`]).
//!
//! What belongs to no project is listed under the installation: the events of no run, such as a
//! limit that was read, and an event whose run the server does not know yet. A list or the stream
//! that is narrowed to projects gives them unless the request says `installation=false`, so such an
//! event is shown and never dropped in silence. The ingest (B09) writes the start of a run before
//! any other event of it, so an event of a run that is not known yet is an edge and not a path.
//!
//! A request type refuses a name that it does not know, where an answer takes one
//! ([`crate::contract`]). A value that names a variant of an open list, such as a state of a
//! session, is refused where it is `other`: a request names what this build knows.
//!
//! # The parameters
//!
//! Each query names its parameters in one list ([`FromPairs::PARAMS`]), each a [`Param`]: its
//! name, the schema of its value with the values of a closed list and the bounds of a number, its
//! default, and one sentence. The reader takes a value by its [`Param`] and by nothing else, and
//! refuses a name that the list does not hold, and the document writes each parameter from the
//! same [`Param`]. So a parameter that a reader takes is one that the document says, with the
//! values, the bounds and the default by which it is read.

use std::collections::BTreeSet;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::DeserializeOwned;

use hive_core::event::KindName;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::{AgentName, RunName};
use hive_core::spine::Project;
use hive_core::time::Timestamp;

use super::cost::CostBy;
use super::cursor::{Cursor, Malformed, PageToken, TranscriptCursor};
use super::error::{ErrorCode, Problem};
use super::views::SessionState;

/// The pairs of a query, decoded, in their order.
pub type Pairs<'a> = [(&'a str, &'a str)];

/// Why a query does not read: the parameter, what is wrong with it for a person, and the code of
/// the answer, which is `bad_parameter` or, for a cursor, `cursor_malformed`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadParameter {
    /// The code of the answer.
    pub error: ErrorCode,
    /// The parameter.
    pub parameter: String,
    /// What is wrong with it, for a person.
    pub message: String,
}

impl BadParameter {
    /// A refusal of `parameter` with `bad_parameter`.
    pub fn new(parameter: &str, message: impl Into<String>) -> Self {
        Self {
            error: ErrorCode::BadParameter,
            parameter: parameter.to_owned(),
            message: message.into(),
        }
    }

    /// The body of the answer: `400` with the code, the message and the parameter.
    pub fn problem(&self) -> Problem {
        Problem {
            parameter: Some(self.parameter.clone()),
            ..Problem::new(self.error, format!("{self}"))
        }
    }
}

impl core::fmt::Display for BadParameter {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.parameter, self.message)
    }
}

impl std::error::Error for BadParameter {}

/// Splits the query of a request, the text after `?` without it, into its pairs, decoded as a form
/// is: `+` is a space and `%XX` is a byte, and the bytes are UTF-8. An empty query and an empty
/// piece between two `&` give no pair. A piece without `=` is refused, and so is a `%` that is not
/// followed by two hexadecimal digits and a text that is not UTF-8 once decoded.
pub fn split(query: &str) -> Result<Vec<(String, String)>, BadParameter> {
    let mut pairs = Vec::new();
    for piece in query.split('&').filter(|piece| !piece.is_empty()) {
        let Some((name, value)) = piece.split_once('=') else {
            let name = decode(piece).unwrap_or_else(|_| piece.to_owned());
            return Err(BadParameter::new(
                &name,
                "a parameter is written name=value",
            ));
        };
        let name = decode(name).map_err(|why| BadParameter::new(name, why))?;
        let value = decode(value).map_err(|why| BadParameter::new(&name, why))?;
        pairs.push((name, value));
    }
    Ok(pairs)
}

/// One name or value of a query, decoded.
fn decode(text: &str) -> Result<String, &'static str> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        match first {
            b'+' => bytes.push(b' '),
            b'%' => {
                let hex = tail
                    .get(..2)
                    .and_then(|pair| core::str::from_utf8(pair).ok())
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                    .ok_or("a % is followed by two hexadecimal digits")?;
                bytes.push(hex);
                rest = &tail[2..];
                continue;
            }
            other => bytes.push(other),
        }
        rest = tail;
    }
    String::from_utf8(bytes).map_err(|_| "the text is UTF-8 once decoded")
}

/// A set of projects, as a request names it. Written in a query as `<id>,<id>`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ProjectSet(pub BTreeSet<ProjectId>);

impl ProjectSet {
    /// The set with every subtree expanded by the project tree as it is now, in the order of the
    /// ids, or the first id of the set that names no project of the tree. A project whose parent
    /// is in the set is in the expanded set, at any depth.
    pub fn expand(&self, tree: &[Project]) -> Result<BTreeSet<ProjectId>, ProjectId> {
        let known: BTreeSet<ProjectId> = tree.iter().map(|project| project.id).collect();
        if let Some(unknown) = self.0.iter().find(|id| !known.contains(id)) {
            return Err(*unknown);
        }
        let mut expanded = self.0.clone();
        loop {
            let before = expanded.len();
            for project in tree {
                if project
                    .parent
                    .is_some_and(|parent| expanded.contains(&parent))
                {
                    expanded.insert(project.id);
                }
            }
            if expanded.len() == before {
                return Ok(expanded);
            }
        }
    }

    /// Whether `project` is in the set or lies under a project of the set at any depth, by the
    /// tree `tree`. A project that the tree does not hold is covered only where the set names it.
    /// A read of events asks it of the tree as it stands at each event
    /// ([`crate::contract::live::Narrowing::admits`]).
    pub fn covers(&self, project: ProjectId, tree: &[Project]) -> bool {
        let mut at = Some(project);
        for _ in 0..=tree.len() {
            let Some(id) = at else {
                return false;
            };
            if self.0.contains(&id) {
                return true;
            }
            at = tree
                .iter()
                .find(|known| known.id == id)
                .and_then(|known| known.parent);
        }
        false
    }

    /// The refusal of a request whose set names `unknown`, as both servers word it.
    pub fn unknown(unknown: ProjectId) -> BadParameter {
        BadParameter::new("project", format!("{unknown} names no project"))
    }
}

/// A calendar day in the zone of the installation, `2026-12-06`, from 1970 to 9999. Serialised as
/// that text. Days sort as their texts do.
#[derive(
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "day_schema")]
pub struct Day(String);

impl Day {
    /// The day as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Day {
    type Error = BadParameter;

    fn try_from(text: String) -> Result<Self, BadParameter> {
        let refuse = || BadParameter::new("day", format!("{text:?} is no day: write YYYY-MM-DD"));
        let bytes = text.as_bytes();
        let shape = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(at, b)| at == 4 || at == 7 || b.is_ascii_digit());
        if !shape {
            return Err(refuse());
        }
        let number = |range: core::ops::Range<usize>| text[range].parse::<u32>().unwrap_or(0);
        let (year, month, day) = (number(0..4), number(5..7), number(8..10));
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        if (1970..=9999).contains(&year) && (1..=days).contains(&day) {
            Ok(Self(text))
        } else {
            Err(refuse())
        }
    }
}

impl FromStr for Day {
    type Err = BadParameter;

    fn from_str(text: &str) -> Result<Self, BadParameter> {
        Self::try_from(text.to_owned())
    }
}

impl From<Day> for String {
    fn from(day: Day) -> Self {
        day.0
    }
}

fn day_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "pattern": "^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$",
        "minLength": 10,
        "maxLength": 10,
    })
}

/// Where a page starts and how long it is: `limit` from 1 to 1000, 100 where it is not given, and
/// `next` from the page before.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Paging {
    /// The most items of the page.
    pub limit: u32,
    /// Where it starts, or `None` for the first page.
    pub next: Option<PageToken>,
}

impl Paging {
    /// The limit where a request gives none.
    pub const DEFAULT: u32 = 100;
    /// The smallest limit.
    pub const LEAST: u32 = 1;
    /// The greatest limit.
    pub const MOST: u32 = 1000;
}

/// The value of a parameter where a request gives none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Default {
    /// No value: the parameter does not narrow.
    None,
    /// A flag.
    Flag(bool),
    /// A whole number.
    Whole(u32),
}

/// One parameter of a query: what the reader takes and what the document says of it.
#[derive(Clone, Copy)]
pub struct Param {
    /// Its name.
    pub name: &'static str,
    /// The schema of one value, with the values of a closed list and the bounds of a number.
    pub value: fn(&mut SchemaGenerator) -> Schema,
    /// Whether it is a list: its values separated by commas, each once, none empty.
    pub list: bool,
    /// Its value where a request gives none.
    pub default: Default,
    /// What it does, in one sentence.
    pub about: &'static str,
}

impl PartialEq for Param {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.about == other.about
    }
}

impl Eq for Param {}

impl core::fmt::Debug for Param {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Param({})", self.name)
    }
}

fn schema<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

/// The states of a session that a request names: every state of [`SessionState`] but `other`.
pub const STATES: &[&str] = &[
    "starting",
    "running",
    "idle",
    "waiting",
    "compacting",
    "ended",
    "lost",
];

fn states_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "string", "enum": STATES })
}

/// The keys of cost that a request names, every key of [`CostBy::ALL`], by its name.
fn keys_schema(_: &mut SchemaGenerator) -> Schema {
    let keys: Vec<serde_json::Value> = CostBy::ALL
        .iter()
        .filter_map(|key| serde_json::to_value(key).ok())
        .collect();
    json_schema!({ "type": "string", "enum": keys })
}

fn limit_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "minimum": Paging::LEAST, "maximum": Paging::MOST })
}

fn items_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "type": "integer", "minimum": Paging::LEAST, "maximum": TranscriptQuery::MOST })
}

fn kind_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "type": "string",
        "pattern": "^[a-z][a-z0-9_]*([.][a-z][a-z0-9_]*)?$",
        "minLength": 1,
        "maxLength": KindFilter::MAX_LEN,
    })
}

const PROJECT: Param = Param {
    name: "project",
    value: schema::<ProjectId>,
    list: true,
    default: Default::None,
    about: "The projects by id, each standing for its subtree as the tree stands when the server answers, and for a read of events as it stands at each event; an id that names no project when the server answers is refused.",
};
const MARKED: Param = Param {
    name: "project",
    value: schema::<ProjectId>,
    list: true,
    default: Default::None,
    about: "The projects by id, each standing for its subtree, whose share is marked; the list stays whole.",
};
const INSTALLATION: Param = Param {
    name: "installation",
    value: schema::<bool>,
    list: false,
    default: Default::Flag(true),
    about: "Whether a read narrowed to projects gives what is listed under the installation: the events of no run, and an event whose run the server does not know yet.",
};
const RUN: Param = Param {
    name: "run",
    value: schema::<RunId>,
    list: false,
    default: Default::None,
    about: "Only what belongs to this run, by id.",
};
const AGENT: Param = Param {
    name: "agent",
    value: schema::<AgentId>,
    list: false,
    default: Default::None,
    about: "Only what belongs to this agent, by id.",
};
const SESSION: Param = Param {
    name: "session",
    value: schema::<SessionId>,
    list: false,
    default: Default::None,
    about: "Only what belongs to this session, by id.",
};
const TITLED: Param = Param {
    name: "session",
    value: schema::<SessionId>,
    list: true,
    default: Default::None,
    about: "The sessions whose titles are asked for, by id, 100 at most; without it, none.",
};
const WORKER: Param = Param {
    name: "agent",
    value: schema::<AgentId>,
    list: false,
    default: Default::None,
    about: "The in-session worker of the session whose own transcript is read, by id; without it, the session's own.",
};
const BEFORE: Param = Param {
    name: "before",
    value: schema::<TranscriptCursor>,
    list: false,
    default: Default::None,
    about: "The page holds the lines before this cursor, the older of a page; without it, the newest.",
};
const AFTER_LINE: Param = Param {
    name: "after",
    value: schema::<TranscriptCursor>,
    list: false,
    default: Default::None,
    about: "The stream starts after this cursor, the newer of a page, or at the end of the file without it; the header Last-Event-ID comes before it.",
};
const LIMIT_ITEMS: Param = Param {
    name: "limit",
    value: items_schema,
    list: false,
    default: Default::Whole(TranscriptQuery::DEFAULT),
    about: "The items at which the page ends: it may hold some more, or fewer where their text is long.",
};
const TASK_AGENT: Param = Param {
    name: "agent",
    value: schema::<AgentId>,
    list: false,
    default: Default::None,
    about: "Only the tasks that this agent owns now, by id: a task that it made, or owned once and another owns now, is not among them.",
};
const TASK_SESSION: Param = Param {
    name: "session",
    value: schema::<SessionId>,
    list: false,
    default: Default::None,
    about: "Only the tasks mirrored from the harness's own list of this session, by id. A task that Hive keeps is in the list of no session, so it is not among them, even where it was made in this session.",
};
const NODE: Param = Param {
    name: "node",
    value: schema::<NodeId>,
    list: false,
    default: Default::None,
    about: "Only the sessions placed on this node, by id.",
};
const ENDED: Param = Param {
    name: "ended",
    value: schema::<bool>,
    list: false,
    default: Default::None,
    about: "Only the runs that have ended, with true, or that have not, with false.",
};
const ENDED_SINCE: Param = Param {
    name: "ended_since",
    value: schema::<Timestamp>,
    list: false,
    default: Default::None,
    about: "Only the runs that ended at this time or after it, and no run that has not ended; it may be given with ended=true and is refused with ended=false.",
};
const RUN_NAME: Param = Param {
    name: "name",
    value: schema::<RunName>,
    list: false,
    default: Default::None,
    about: "Only the runs that hold this name. One run of a project at most holds a name.",
};
const AGENT_NAME: Param = Param {
    name: "name",
    value: schema::<AgentName>,
    list: false,
    default: Default::None,
    about: "Only the agents of this name, one in each run at most.",
};
const STATE: Param = Param {
    name: "state",
    value: states_schema,
    list: true,
    default: Default::None,
    about: "Only the sessions in one of these states.",
};
const DECIDED: Param = Param {
    name: "decided",
    value: schema::<bool>,
    list: false,
    default: Default::None,
    about: "Only the proposals that the person decided, with true, or that wait, with false. One that waits and is known to be past accepting is in no list.",
};
const NEEDS_YOU: Param = Param {
    name: "needs_you",
    value: schema::<bool>,
    list: false,
    default: Default::None,
    about: "Only the sessions that need the person, with true, or that do not, with false.",
};
/// The first revision of the contract whose lists of runs, agents and sessions take `empty`. A
/// server of an earlier one refuses the parameter as one that it does not know, so a client that
/// may meet such a server, as a program that was brought up to date before its daemon started
/// again, reads the revision of the installation first and leaves the parameter out there.
pub const EMPTY_FROM: u32 = 33;

// The contract holds the parameter that it says it holds.
const _: () = assert!(
    EMPTY_FROM <= super::REVISION,
    "empty came with a revision that is not yet"
);

const EMPTY_RUNS: Param = Param {
    name: "empty",
    value: schema::<bool>,
    list: false,
    default: Default::None,
    about: "Only the runs in which nothing was asked, with true, or every other run, with false: the page then says in left_out how many it passed over. An empty run is one that Hive opened around a session started by hand, of one agent, whose every session ended without a turn, a request, a tool call or a task.",
};
const EMPTY: Param = Param {
    name: "empty",
    value: schema::<bool>,
    list: false,
    default: Default::None,
    about: "Only what belongs to a run in which nothing was asked, as the list of the runs says it, with true, or to every other run, with false: the page then says in left_out how many it passed over.",
};
const LIMIT: Param = Param {
    name: "limit",
    value: limit_schema,
    list: false,
    default: Default::Whole(Paging::DEFAULT),
    about: "The most items of the page, written as a plain whole number.",
};
const NEXT: Param = Param {
    name: "next",
    value: schema::<PageToken>,
    list: false,
    default: Default::None,
    about: "Where the page starts: the next of the page before, handed back unread; without it the page is the first. A page asked with it is narrowed only by the parameters given again with it, the same as those of the first page.",
};
const BY: Param = Param {
    name: "by",
    value: keys_schema,
    list: true,
    default: Default::None,
    about: "The keys that the rows are grouped by, in their order; without it the table has one row, the total.",
};
const FROM: Param = Param {
    name: "from",
    value: schema::<Day>,
    list: false,
    default: Default::None,
    about: "The first day counted, in the zone of the installation.",
};
const TO: Param = Param {
    name: "to",
    value: schema::<Day>,
    list: false,
    default: Default::None,
    about: "The last day counted, in the zone of the installation, not before from.",
};
const KIND: Param = Param {
    name: "kind",
    value: kind_schema,
    list: true,
    default: Default::None,
    about: "Only the events of these kinds, family.kind, or of every kind of these families, family; a name that this build does not know is taken.",
};
const AFTER: Param = Param {
    name: "after",
    value: schema::<Cursor>,
    list: false,
    default: Default::None,
    about: "The list starts after this cursor, or at the beginning of the log without it; a text that is no cursor is cursor_malformed.",
};
const AFTER_LIVE: Param = Param {
    name: "after",
    value: schema::<Cursor>,
    list: false,
    default: Default::None,
    about: "The stream starts after this cursor, or after the newest event without it; the header Last-Event-ID comes before it.",
};

/// A query of no parameter, for a route that takes none: every name is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct NoQuery;

/// `GET /v1/projects`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ProjectsQuery {
    /// The projects, with their subtrees.
    pub project: Option<ProjectSet>,
}

/// `GET /v1/runs`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// Runs that have ended (`true`), or that have not (`false`).
    pub ended: Option<bool>,
    /// Runs that ended at this time or after it, and no run that has not ended. It may be given
    /// with `ended=true`, and it is refused with `ended=false`. The order of the list and its
    /// pages stay as they are: newest first by the start.
    pub ended_since: Option<Timestamp>,
    /// Runs that hold this name. One run of a project at most holds a name.
    pub name: Option<RunName>,
    /// Runs in which nothing was asked (`true`), or every other run (`false`). An empty run is
    /// one that Hive opened around a session started by hand, of one agent, whose every session
    /// ended without a turn, a request, a tool call or a task. A run that Hive launched, that a
    /// person stopped or that has a session which has not ended is never empty.
    pub empty: Option<bool>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/agents`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AgentsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The agents of one run.
    pub run: Option<RunId>,
    /// Agents of this name, one in each run at most.
    pub name: Option<AgentName>,
    /// The agents of the empty runs (`true`), or of every other run (`false`), as
    /// [`RunsQuery::empty`] says.
    pub empty: Option<bool>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/sessions`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SessionsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The sessions of one run.
    pub run: Option<RunId>,
    /// The sessions of one agent.
    pub agent: Option<AgentId>,
    /// The sessions on one node.
    pub node: Option<NodeId>,
    /// The sessions in one of these states.
    pub state: Option<BTreeSet<SessionState>>,
    /// The sessions that need the person (`true`), or that do not (`false`), as
    /// [`crate::contract::views::SessionView::needs_you`] says.
    pub needs_you: Option<bool>,
    /// The sessions of the empty runs (`true`), or of every other run (`false`), as
    /// [`RunsQuery::empty`] says.
    pub empty: Option<bool>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/placements`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlacementsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The placements of one run.
    pub run: Option<RunId>,
    /// The placements of one session.
    pub session: Option<SessionId>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/router/sessions`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RouterSessionsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The sessions of one run.
    pub run: Option<RunId>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/findings`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FindingsQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The findings about one run.
    pub run: Option<RunId>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/inbox`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InboxQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The items of one run.
    pub run: Option<RunId>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/proposals`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ProposalsQuery {
    /// The projects. A proposal for the person's own file is of none, so a list that names one leaves
    /// it out.
    pub project: Option<ProjectSet>,
    /// Whether the person decided it.
    pub decided: Option<bool>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/tasks`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TasksQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The tasks of one run.
    pub run: Option<RunId>,
    /// The tasks that one agent owns now.
    pub agent: Option<AgentId>,
    /// The tasks of the harness's own list of one session: never a task that Hive keeps.
    pub session: Option<SessionId>,
    /// The page.
    pub paging: Paging,
}

/// `GET /v1/accounts` and `GET /v1/nodes`: the whole list, with the share of the chosen projects
/// marked. The set never leaves an account or a node out.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MarkedQuery {
    /// The projects whose share is marked.
    pub project: Option<ProjectSet>,
}

/// `GET /v1/cost`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CostQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// The requests of one run.
    pub run: Option<RunId>,
    /// The keys, in their order, each once. None gives one row, the total.
    pub by: Vec<CostBy>,
    /// The first day, or `None` for no first day.
    pub from: Option<Day>,
    /// The last day, or `None` for no last day. `to` is not before `from`.
    pub to: Option<Day>,
}

/// A kind or a family of events, as a query names it: `session.started` for one kind, or
/// `session` for every kind of the family. Each part is a word of a stored name, as
/// [`KindName::is_word`] says, and the whole is at most [`KindName::MAX_LEN`] characters, as the
/// stored name of a kind is. A name that this build does not know is taken: it narrows to what a
/// later writer wrote.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct KindFilter(String);

impl KindFilter {
    /// The longest filter, in characters: the longest stored name of a kind.
    pub const MAX_LEN: usize = KindName::MAX_LEN;

    /// The filter as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the stored name of a kind, such as `session.started`, is admitted by the filter.
    pub fn admits(&self, kind: &str) -> bool {
        match self.0.split_once('.') {
            Some(_) => kind == self.0,
            None => kind
                .split_once('.')
                .is_some_and(|(family, _)| family == self.0),
        }
    }
}

impl FromStr for KindFilter {
    type Err = BadParameter;

    fn from_str(text: &str) -> Result<Self, BadParameter> {
        let word = KindName::is_word;
        let fits = text.len() <= Self::MAX_LEN
            && match text.split_once('.') {
                Some((family, kind)) => word(family) && word(kind),
                None => word(text),
            };
        if fits {
            Ok(Self(text.to_owned()))
        } else {
            Err(BadParameter::new(
                "kind",
                format!("{text:?} is no kind and no family: write family.kind or family"),
            ))
        }
    }
}

/// `GET /v1/events`, and what the live stream takes beside its cursor.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventsQuery {
    /// The projects. An event of a run of another project is left out.
    pub project: Option<ProjectSet>,
    /// Whether a narrowed request gives what is listed under the installation: the events of no
    /// run, and an event whose run the server does not know yet. It does unless the request says
    /// `installation=false`. A request without `project` gives every event.
    pub installation: bool,
    /// The events of one run.
    pub run: Option<RunId>,
    /// The events of one agent.
    pub agent: Option<AgentId>,
    /// The events of one session.
    pub session: Option<SessionId>,
    /// The events of these kinds or families.
    pub kind: Option<BTreeSet<KindFilter>>,
    /// The list starts after this cursor, or at the beginning of the log, and gives each id at most
    /// once, at its last change. A text that is no cursor is refused with `cursor_malformed`.
    pub after: Option<Cursor>,
    /// The most items of the page, 1 to 1000, 100 where it is not given.
    pub limit: u32,
}

/// `GET /v1/events/live`: what the list takes but its page. The header `Last-Event-ID` comes
/// before `after`, as the live stream says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LiveQuery {
    /// The projects.
    pub project: Option<ProjectSet>,
    /// Whether a narrowed stream gives what is listed under the installation, as
    /// [`EventsQuery::installation`] says.
    pub installation: bool,
    /// The events of one run.
    pub run: Option<RunId>,
    /// The events of one agent.
    pub agent: Option<AgentId>,
    /// The events of one session.
    pub session: Option<SessionId>,
    /// The events of these kinds or families.
    pub kind: Option<BTreeSet<KindFilter>>,
    /// The stream starts after this cursor, or at the newest event, and gives each id at most once
    /// in the backlog, at its last change.
    pub after: Option<Cursor>,
}

/// `GET /v1/transcripts/{session}`: whose transcript, and which page of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TranscriptQuery {
    /// The in-session worker whose own transcript is read, and not the session's.
    pub agent: Option<AgentId>,
    /// The page holds the lines before this cursor, or the newest where it is not given. A text
    /// that is no cursor is refused with `cursor_malformed`.
    pub before: Option<TranscriptCursor>,
    /// The items at which the page ends, 1 to [`TranscriptQuery::MOST`],
    /// [`TranscriptQuery::DEFAULT`] where it is not given.
    pub limit: u32,
}

impl TranscriptQuery {
    /// The limit where a request gives none.
    pub const DEFAULT: u32 = 50;
    /// The greatest limit.
    pub const MOST: u32 = 200;
}

/// `GET /v1/transcripts/{session}/live`: whose transcript, and from where. The header
/// `Last-Event-ID` comes before `after`, as on the stream of events.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TranscriptLiveQuery {
    /// The in-session worker whose own transcript is read, and not the session's.
    pub agent: Option<AgentId>,
    /// The stream starts after this cursor, or at the end of the file.
    pub after: Option<TranscriptCursor>,
}

/// `GET /v1/titles`: of which sessions.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TitlesQuery {
    /// The sessions, each once, [`TitlesQuery::MOST`] at most.
    pub sessions: Vec<SessionId>,
}

impl TitlesQuery {
    /// The most sessions of one request, as many as a page of a list holds where a request gives no
    /// limit: the server opens a file for each.
    pub const MOST: usize = 100;
}

/// A query that a route reads from its pairs.
pub trait FromPairs: Sized {
    /// The parameters it takes, for the document and for the refusal of any other name.
    const PARAMS: &'static [Param];

    /// Reads the query, or says which parameter does not read. It refuses a name that
    /// [`FromPairs::PARAMS`] does not hold and a name given twice before it reads a value.
    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter>;
}

/// Refuses a name that `params` does not hold and a name given twice, the first such pair first.
/// Each reader calls it before it reads a value.
pub fn check_names(pairs: &Pairs<'_>, params: &[Param]) -> Result<(), BadParameter> {
    for (at, (name, _)) in pairs.iter().enumerate() {
        if !params.iter().any(|param| param.name == *name) {
            let takes = if params.is_empty() {
                "the route takes no parameter".to_owned()
            } else {
                let names: Vec<&str> = params.iter().map(|param| param.name).collect();
                format!("the route takes {}", names.join(", "))
            };
            return Err(BadParameter::new(name, takes));
        }
        if pairs[..at].iter().any(|(before, _)| before == name) {
            return Err(BadParameter::new(
                name,
                "it is given twice: write a list as one parameter, its values separated by commas",
            ));
        }
    }
    Ok(())
}

/// The pairs of a query that passed [`check_names`], read value by value, each by its [`Param`].
struct Read<'p, 'a>(&'p Pairs<'a>);

impl<'a> Read<'_, 'a> {
    fn raw(&self, param: &Param) -> Option<&'a str> {
        self.0
            .iter()
            .find(|(given, _)| *given == param.name)
            .map(|(_, value)| *value)
    }

    /// One value of a type that reads from text.
    fn one<T: FromStr>(&self, param: &Param, what: &str) -> Result<Option<T>, BadParameter> {
        self.raw(param)
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| BadParameter::new(param.name, format!("{value:?} is no {what}")))
            })
            .transpose()
    }

    /// A list of values, each once and none empty, in the order given.
    fn list<T: PartialEq>(
        &self,
        param: &Param,
        read: impl Fn(&str) -> Result<T, BadParameter>,
    ) -> Result<Option<Vec<T>>, BadParameter> {
        let Some(value) = self.raw(param) else {
            return Ok(None);
        };
        let mut items = Vec::new();
        for item in value.split(',') {
            if item.is_empty() {
                return Err(BadParameter::new(
                    param.name,
                    "a list holds no empty value: write a,b",
                ));
            }
            let read = read(item)?;
            if items.contains(&read) {
                return Err(BadParameter::new(
                    param.name,
                    format!("{item:?} is in the list twice"),
                ));
            }
            items.push(read);
        }
        Ok(Some(items))
    }

    /// A value of an open list of the contract, by its name, where `other` and an unknown name are
    /// refused.
    fn known<T: DeserializeOwned + PartialEq>(
        param: &Param,
        item: &str,
        other: T,
        what: &str,
    ) -> Result<T, BadParameter> {
        serde_json::from_value::<T>(serde_json::Value::String(item.to_owned()))
            .ok()
            .filter(|read| *read != other)
            .ok_or_else(|| BadParameter::new(param.name, format!("{item:?} is no {what}")))
    }

    /// A flag, `true` or `false`, or the default of its [`Param`] where the request gives none.
    fn flag(&self, param: &Param) -> Result<Option<bool>, BadParameter> {
        match self.raw(param) {
            None => Ok(match param.default {
                Default::Flag(flag) => Some(flag),
                Default::None | Default::Whole(_) => None,
            }),
            Some("true") => Ok(Some(true)),
            Some("false") => Ok(Some(false)),
            Some(value) => Err(BadParameter::new(
                param.name,
                format!("{value:?} is no flag: write true or false"),
            )),
        }
    }

    fn projects(&self, param: &Param) -> Result<Option<ProjectSet>, BadParameter> {
        let ids = self.list(param, |item| {
            item.parse::<ProjectId>().map_err(|_| {
                BadParameter::new(param.name, format!("{item:?} is no id of a project"))
            })
        })?;
        Ok(ids.map(|ids| ProjectSet(ids.into_iter().collect())))
    }

    /// The limit of a page, a plain whole number within [`Paging::LEAST`] and [`Paging::MOST`],
    /// or the default of [`LIMIT`].
    fn limit(&self) -> Result<u32, BadParameter> {
        self.limit_of(&LIMIT, Paging::MOST)
    }

    /// The limit of a page by `param`, a plain whole number within [`Paging::LEAST`] and `most`,
    /// or the default of the parameter.
    fn limit_of(&self, param: &Param, most: u32) -> Result<u32, BadParameter> {
        let Some(value) = self.raw(param) else {
            return Ok(match param.default {
                Default::Whole(limit) => limit,
                Default::None | Default::Flag(_) => Paging::DEFAULT,
            });
        };
        let digits = !value.is_empty()
            && !value.starts_with('0')
            && value.bytes().all(|b| b.is_ascii_digit());
        value
            .parse::<u32>()
            .ok()
            .filter(|limit| digits && (Paging::LEAST..=most).contains(limit))
            .ok_or_else(|| {
                BadParameter::new(
                    param.name,
                    format!(
                        "{value:?} is no limit: write a whole number from {} to {most}",
                        Paging::LEAST
                    ),
                )
            })
    }

    fn paging(&self) -> Result<Paging, BadParameter> {
        Ok(Paging {
            limit: self.limit()?,
            next: self.one(&NEXT, "page token: hand back the next of the page before")?,
        })
    }

    fn kinds(&self) -> Result<Option<BTreeSet<KindFilter>>, BadParameter> {
        let kinds = self.list(&KIND, str::parse::<KindFilter>)?;
        Ok(kinds.map(|kinds| kinds.into_iter().collect()))
    }

    fn after(&self, param: &Param) -> Result<Option<Cursor>, BadParameter> {
        self.cursor(param)
    }

    /// A cursor of the log or of a transcript: both are read from text alike, and refused alike.
    fn cursor<C: TryFrom<String, Error = Malformed>>(
        &self,
        param: &Param,
    ) -> Result<Option<C>, BadParameter> {
        self.raw(param)
            .map(|value| {
                C::try_from(value.to_owned()).map_err(|why| BadParameter {
                    error: ErrorCode::CursorMalformed,
                    parameter: param.name.to_owned(),
                    message: format!("{value:?} is no cursor: a cursor is {why}"),
                })
            })
            .transpose()
    }
}

impl FromPairs for NoQuery {
    const PARAMS: &'static [Param] = &[];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        Ok(Self)
    }
}

impl FromPairs for ProjectsQuery {
    const PARAMS: &'static [Param] = &[PROJECT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
        })
    }
}

impl FromPairs for RunsQuery {
    const PARAMS: &'static [Param] = &[
        PROJECT,
        ENDED,
        ENDED_SINCE,
        RUN_NAME,
        EMPTY_RUNS,
        LIMIT,
        NEXT,
    ];

    /// Reads every value first, and then refuses `ended_since` beside `ended=false`, which asks
    /// for runs that have not ended where `ended_since` gives only runs that have.
    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        let query = Self {
            project: read.projects(&PROJECT)?,
            ended: read.flag(&ENDED)?,
            ended_since: read.one(
                &ENDED_SINCE,
                "time: write it in UTC as 2026-12-06T09:00:00.000Z, with three digits of the second's fraction",
            )?,
            name: read.one(&RUN_NAME, "name of a run")?,
            empty: read.flag(&EMPTY_RUNS)?,
            paging: read.paging()?,
        };
        if query.ended == Some(false) && query.ended_since.is_some() {
            return Err(BadParameter::new(
                ENDED_SINCE.name,
                "it gives runs that have ended, and ended=false asks for runs that have not: give it with ended=true or without ended",
            ));
        }
        Ok(query)
    }
}

impl FromPairs for AgentsQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, AGENT_NAME, EMPTY, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            name: read.one(&AGENT_NAME, "name of an agent")?,
            empty: read.flag(&EMPTY)?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for SessionsQuery {
    const PARAMS: &'static [Param] = &[
        PROJECT, RUN, AGENT, NODE, STATE, NEEDS_YOU, EMPTY, LIMIT, NEXT,
    ];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        let state = read.list(&STATE, |item| {
            if !STATES.contains(&item) {
                return Err(BadParameter::new(
                    STATE.name,
                    format!("{item:?} is no state of a session"),
                ));
            }
            Read::known(&STATE, item, SessionState::Other, "state of a session")
        })?;
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            agent: read.one(&AGENT, "id of an agent")?,
            node: read.one(&NODE, "id of a node")?,
            state: state.map(|states| states.into_iter().collect()),
            needs_you: read.flag(&NEEDS_YOU)?,
            empty: read.flag(&EMPTY)?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for PlacementsQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, SESSION, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            session: read.one(&SESSION, "id of a session")?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for RouterSessionsQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for FindingsQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for InboxQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for ProposalsQuery {
    const PARAMS: &'static [Param] = &[PROJECT, DECIDED, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            decided: read.flag(&DECIDED)?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for TasksQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, TASK_AGENT, TASK_SESSION, LIMIT, NEXT];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            agent: read.one(&AGENT, "id of an agent")?,
            session: read.one(&SESSION, "id of a session")?,
            paging: read.paging()?,
        })
    }
}

impl FromPairs for MarkedQuery {
    const PARAMS: &'static [Param] = &[MARKED];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&MARKED)?,
        })
    }
}

impl FromPairs for CostQuery {
    const PARAMS: &'static [Param] = &[PROJECT, RUN, BY, FROM, TO];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        let by = read.list(&BY, |item| {
            Read::known(&BY, item, CostBy::Other, "key of cost")
        })?;
        let from: Option<Day> = read.one(&FROM, "day: write YYYY-MM-DD")?;
        let to: Option<Day> = read.one(&TO, "day: write YYYY-MM-DD")?;
        if let (Some(from), Some(to)) = (&from, &to)
            && to < from
        {
            return Err(BadParameter::new(
                TO.name,
                format!("{} comes before from, {}", to.as_str(), from.as_str()),
            ));
        }
        Ok(Self {
            project: read.projects(&PROJECT)?,
            run: read.one(&RUN, "id of a run")?,
            by: by.unwrap_or_default(),
            from,
            to,
        })
    }
}

impl FromPairs for EventsQuery {
    const PARAMS: &'static [Param] = &[
        PROJECT,
        INSTALLATION,
        RUN,
        AGENT,
        SESSION,
        KIND,
        AFTER,
        LIMIT,
    ];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            installation: read.flag(&INSTALLATION)?.unwrap_or(true),
            run: read.one(&RUN, "id of a run")?,
            agent: read.one(&AGENT, "id of an agent")?,
            session: read.one(&SESSION, "id of a session")?,
            kind: read.kinds()?,
            after: read.after(&AFTER)?,
            limit: read.limit()?,
        })
    }
}

impl FromPairs for LiveQuery {
    const PARAMS: &'static [Param] =
        &[PROJECT, INSTALLATION, RUN, AGENT, SESSION, KIND, AFTER_LIVE];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            project: read.projects(&PROJECT)?,
            installation: read.flag(&INSTALLATION)?.unwrap_or(true),
            run: read.one(&RUN, "id of a run")?,
            agent: read.one(&AGENT, "id of an agent")?,
            session: read.one(&SESSION, "id of a session")?,
            kind: read.kinds()?,
            after: read.after(&AFTER_LIVE)?,
        })
    }
}

impl FromPairs for TranscriptQuery {
    const PARAMS: &'static [Param] = &[WORKER, BEFORE, LIMIT_ITEMS];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            agent: read.one(&WORKER, "id of an agent")?,
            before: read.cursor(&BEFORE)?,
            limit: read.limit_of(&LIMIT_ITEMS, Self::MOST)?,
        })
    }
}

impl FromPairs for TranscriptLiveQuery {
    const PARAMS: &'static [Param] = &[WORKER, AFTER_LINE];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = Read(pairs);
        Ok(Self {
            agent: read.one(&WORKER, "id of an agent")?,
            after: read.cursor(&AFTER_LINE)?,
        })
    }
}

impl FromPairs for TitlesQuery {
    const PARAMS: &'static [Param] = &[TITLED];

    fn from_pairs(pairs: &Pairs<'_>) -> Result<Self, BadParameter> {
        check_names(pairs, Self::PARAMS)?;
        let read = |item: &str| {
            item.parse().map_err(|_| {
                BadParameter::new(TITLED.name, format!("{item:?} is no id of a session"))
            })
        };
        let sessions = Read(pairs).list(&TITLED, read)?.unwrap_or_default();
        if sessions.len() > Self::MOST {
            return Err(BadParameter::new(
                TITLED.name,
                format!(
                    "it names {} sessions, and a request takes {}",
                    sessions.len(),
                    Self::MOST
                ),
            ));
        }
        Ok(Self { sessions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::spine::ProjectFields;

    #[test]
    fn the_titles_are_asked_of_a_hundred_sessions_at_most_each_once() {
        let of = |n: usize| format!("019af463-8f9b-7008-8203-{n:012x}");
        let ids = |n: usize| (0..n).map(of).collect::<Vec<_>>().join(",");
        let read = |value: &str| TitlesQuery::from_pairs(&[("session", value)]);
        let most = read(&ids(TitlesQuery::MOST)).expect("a hundred are taken");
        assert_eq!(most.sessions.len(), TitlesQuery::MOST);
        assert_eq!(most.sessions[1].to_string(), of(1), "in their order");
        let none = TitlesQuery::from_pairs(&[]).expect("no session is asked for");
        assert_eq!(none.sessions, []);
        for refused in [
            ids(TitlesQuery::MOST + 1),
            format!("{},{}", of(1), of(1)),
            format!("{},", of(1)),
            "session-of-two".to_owned(),
        ] {
            let bad = read(&refused).expect_err("it is refused");
            assert_eq!(bad.problem().parameter.as_deref(), Some("session"));
        }
    }

    const P1: &str = "019af463-8f9b-7002-8203-040506070801";
    const P2: &str = "019af463-8f9b-7002-8203-040506070802";
    const P3: &str = "019af463-8f9b-7002-8203-040506070803";
    const P4: &str = "019af463-8f9b-7002-8203-040506070804";
    const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
    const AGENT_ID: &str = "019af463-8f9b-7007-8203-04050607080a";
    const SESSION_ID: &str = "019af463-8f9b-7008-8203-04050607080b";

    fn id(text: &str) -> ProjectId {
        text.parse().expect("a text of the test reads as its type")
    }

    fn project(at: &str, parent: Option<&str>, name: &str) -> Project {
        Project::new(ProjectFields {
            id: id(at),
            name: name.parse().expect("a text of the test reads as its type"),
            parent: parent.map(id),
            sealed: false,
        })
        .expect("a project of the test is a project")
    }

    fn read<Q: FromPairs>(query: &str) -> Result<Q, BadParameter> {
        let owned = split(query).expect("the query of the test splits");
        let pairs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        Q::from_pairs(&pairs)
    }

    #[test]
    fn a_query_is_split_and_decoded_as_a_form() {
        assert_eq!(split("").expect("the query of the test splits"), []);
        assert_eq!(
            split("a=1&&b=x+y&c=%2C%e2%82%ac&d=").expect("the query of the test splits"),
            [
                ("a".into(), "1".into()),
                ("b".into(), "x y".into()),
                ("c".into(), ",\u{20ac}".into()),
                ("d".into(), String::new()),
            ]
        );
        for (bad, parameter) in [("a", "a"), ("a=%2", "a"), ("a=%zz", "a"), ("a=%ff", "a")] {
            let refused = split(bad).expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, parameter, "{bad:?}");
            assert_eq!(refused.error, ErrorCode::BadParameter);
        }
    }

    #[test]
    fn a_name_the_route_does_not_take_or_takes_twice_is_refused_first() {
        let refused =
            read::<RunsQuery>("limit=0&token=x").expect_err("the query of the test is refused");
        assert_eq!(
            refused.parameter, "token",
            "an unknown name is refused before a value is read"
        );
        let refused = read::<RunsQuery>("ended=true&ended=false")
            .expect_err("the query of the test is refused");
        assert_eq!(refused.parameter, "ended");
        assert!(refused.message.contains("twice"), "{refused}");
        let refused =
            read::<NoQuery>("access_token=x").expect_err("the query of the test is refused");
        assert_eq!(refused.message, "the route takes no parameter");
        let problem = refused.problem();
        assert_eq!(problem.status(), 400);
        assert_eq!(problem.parameter.as_deref(), Some("access_token"));
    }

    #[test]
    fn a_set_of_projects_reads_as_ids_each_once() {
        let query: ProjectsQuery =
            read(&format!("project={P1},{P2}")).expect("the query of the test reads");
        assert_eq!(query.project, Some(ProjectSet([id(P1), id(P2)].into())));
        for bad in [
            format!("project={P1},{P1}"),
            format!("project={P1},"),
            "project=".to_owned(),
            "project=shop-backend".to_owned(),
            format!("project={}", P1.to_uppercase()),
        ] {
            let refused =
                read::<ProjectsQuery>(&bad).expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "project", "{bad}");
        }
    }

    #[test]
    fn a_parent_stands_for_its_subtree_at_any_depth() {
        // P1 > P2 > P3, and P4 beside them.
        let tree = [
            project(P3, Some(P2), "leaf"),
            project(P1, None, "root"),
            project(P2, Some(P1), "mid"),
            project(P4, None, "other"),
        ];
        let expanded = ProjectSet([id(P1)].into())
            .expand(&tree)
            .expect("P1 is a project of the tree");
        assert_eq!(expanded, [id(P1), id(P2), id(P3)].into());
        let expanded = ProjectSet([id(P2), id(P4)].into())
            .expand(&tree)
            .expect("P2 and P4 are projects of the tree");
        assert_eq!(expanded, [id(P2), id(P3), id(P4)].into());
        let unknown = "019af463-8f9b-7002-8203-0405060708ff";
        assert_eq!(
            ProjectSet([id(P1), id(unknown)].into()).expand(&tree),
            Err(id(unknown))
        );
        assert_eq!(ProjectSet::unknown(id(unknown)).parameter, "project");
        for set in [vec![P1], vec![P2, P4], vec![P3], vec![P4]] {
            let set = ProjectSet(set.into_iter().map(id).collect());
            let expanded = set.expand(&tree).expect("a set of the tree");
            for project in [P1, P2, P3, P4] {
                assert_eq!(
                    set.covers(id(project), &tree),
                    expanded.contains(&id(project)),
                    "ProjectSet::covers and ProjectSet::expand in query.rs differ on {project} for {set:?}"
                );
            }
        }
        let alone = ProjectSet([id(unknown)].into());
        assert!(
            alone.covers(id(unknown), &tree) && !alone.covers(id(P1), &tree),
            "a project that the tree does not hold is covered only where the set names it"
        );
    }

    /// The name of a state of a session, through a match that the compiler holds complete, so that
    /// a state added to the enum and forgotten in STATES fails here.
    fn state_name(state: SessionState) -> Option<&'static str> {
        match state {
            SessionState::Starting => Some("starting"),
            SessionState::Running => Some("running"),
            SessionState::Idle => Some("idle"),
            SessionState::Waiting => Some("waiting"),
            SessionState::Compacting => Some("compacting"),
            SessionState::Ended => Some("ended"),
            SessionState::Lost => Some("lost"),
            SessionState::Other => None,
        }
    }

    #[test]
    fn the_states_that_a_request_names_are_every_state_but_other() {
        for name in STATES {
            let state: SessionState = serde_json::from_value(serde_json::Value::from(*name))
                .expect("every name of STATES reads as a state of a session");
            assert_eq!(
                state_name(state),
                Some(*name),
                "STATES in query.rs names {name}, which is no state of SessionState but other"
            );
        }
        let named: Vec<&str> = [
            SessionState::Starting,
            SessionState::Running,
            SessionState::Idle,
            SessionState::Waiting,
            SessionState::Compacting,
            SessionState::Ended,
            SessionState::Lost,
        ]
        .into_iter()
        .filter_map(state_name)
        .collect();
        assert_eq!(
            named, STATES,
            "STATES in query.rs is not every state of SessionState but other, in its order"
        );
    }

    #[test]
    fn a_limit_is_a_plain_whole_number_from_1_to_1000() {
        let query: RunsQuery = read("").expect("the query of the test reads");
        assert_eq!(query.paging.limit, Paging::DEFAULT);
        assert_eq!(
            read::<RunsQuery>("limit=1")
                .expect("the query of the test reads")
                .paging
                .limit,
            1
        );
        assert_eq!(
            read::<RunsQuery>("limit=1000")
                .expect("the query of the test reads")
                .paging
                .limit,
            1000
        );
        for bad in ["0", "1001", "+5", "05", "-1", "", "1e3", "4294967296"] {
            let refused = read::<RunsQuery>(&format!("limit={bad}"))
                .expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "limit", "{bad:?} reads as a limit");
        }
    }

    #[test]
    fn a_page_of_a_transcript_takes_a_limit_of_its_own_and_a_cursor_that_reads() {
        let nothing = read::<TranscriptQuery>("").expect("a query of nothing");
        assert_eq!(
            (nothing.agent, nothing.before, nothing.limit),
            (None, None, 50)
        );
        for (query, limit) in [("limit=1", 1), ("limit=200", 200)] {
            let taken = read::<TranscriptQuery>(query).expect(query);
            assert_eq!(taken.limit, limit, "{query}");
        }
        for query in ["limit=0", "limit=201", "limit=01", "limit="] {
            let refused = read::<TranscriptQuery>(query).expect_err(query);
            assert_eq!(
                (refused.parameter.as_str(), refused.error),
                ("limit", ErrorCode::BadParameter),
                "{query}"
            );
        }
        let refused = read::<TranscriptQuery>("before=a~b").expect_err("no cursor");
        assert_eq!(
            (refused.parameter.as_str(), refused.error),
            ("before", ErrorCode::CursorMalformed)
        );
        let live = read::<TranscriptLiveQuery>("after=120.a").expect("a cursor");
        assert_eq!(
            live.after.as_ref().map(TranscriptCursor::as_str),
            Some("120.a")
        );
        assert_eq!(
            read::<TranscriptLiveQuery>("limit=1")
                .expect_err("no page")
                .parameter,
            "limit"
        );
    }

    #[test]
    fn a_flag_is_true_or_false() {
        assert_eq!(
            read::<RunsQuery>("ended=true")
                .expect("the query of the test reads")
                .ended,
            Some(true)
        );
        assert_eq!(
            read::<RunsQuery>("ended=false")
                .expect("the query of the test reads")
                .ended,
            Some(false)
        );
        for bad in ["1", "yes", "True", ""] {
            assert!(
                read::<RunsQuery>(&format!("ended={bad}")).is_err(),
                "{bad:?}"
            );
        }
    }

    /// The three lists that leave out what belongs to an empty run take the same flag, and a
    /// request that does not name it asks for the whole list, as before the flag was.
    #[test]
    fn the_three_lists_take_empty_and_are_whole_without_it() {
        for (query, want) in [
            ("", None),
            ("empty=true", Some(true)),
            ("empty=false", Some(false)),
        ] {
            let runs = read::<RunsQuery>(query).expect("a query of the runs");
            let agents = read::<AgentsQuery>(query).expect("a query of the agents");
            let sessions = read::<SessionsQuery>(query).expect("a query of the sessions");
            assert_eq!(
                (runs.empty, agents.empty, sessions.empty),
                (want, want, want),
                "{query:?}"
            );
        }
        for refused in [
            read::<RunsQuery>("empty=1").expect_err("no flag"),
            read::<AgentsQuery>("empty=1").expect_err("no flag"),
            read::<SessionsQuery>("empty=1").expect_err("no flag"),
        ] {
            assert_eq!(refused.parameter, "empty", "{refused}");
        }
    }

    #[test]
    fn ended_since_is_a_time_given_without_ended_or_with_ended_true() {
        let since: Timestamp = "2026-12-06T09:00:00.000Z"
            .parse()
            .expect("a text of the test reads as its type");
        for query in [
            "ended_since=2026-12-06T09:00:00.000Z",
            "ended=true&ended_since=2026-12-06T09:00:00.000Z",
            "ended_since=2026-12-06T09:00:00.000Z&ended=true",
        ] {
            let read = read::<RunsQuery>(query).expect("the query of the test reads");
            assert_eq!(read.ended_since, Some(since), "{query}");
        }
        assert_eq!(
            read::<RunsQuery>("")
                .expect("the query of the test reads")
                .ended_since,
            None,
            "without ended_since the list of runs is narrowed by no end"
        );
        for refused in [
            "ended=false&ended_since=2026-12-06T09:00:00.000Z",
            "ended_since=2026-12-06T09:00:00.000Z&ended=false",
        ] {
            let refused = read::<RunsQuery>(refused).expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "ended_since", "{refused}");
            assert_eq!(refused.error, ErrorCode::BadParameter);
            assert!(refused.message.contains("ended=false"), "{refused}");
        }
        for bad in [
            "",
            "2026-12-06",
            "2026-12-06T09:00:00Z",
            "2026-12-06T09:00:00.000+00:00",
            "2026-12-06T09:00:00.000z",
            "2026-02-30T09:00:00.000Z",
            "1969-12-31T23:59:59.999Z",
        ] {
            let refused = read::<RunsQuery>(&format!("ended_since={bad}"))
                .expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "ended_since", "{bad:?} reads as a time");
            assert_eq!(refused.error, ErrorCode::BadParameter);
        }
        let refused = read::<RunsQuery>("ended=false&ended_since=x")
            .expect_err("the query of the test is refused");
        assert!(
            refused.message.contains("is no time"),
            "a value that does not read is refused before the two are held together: {refused}"
        );
    }

    #[test]
    fn a_value_of_an_open_list_is_refused_as_other_or_unknown() {
        let query: SessionsQuery =
            read("state=waiting,idle&needs_you=true").expect("the query of the test reads");
        assert_eq!(
            query.state,
            Some([SessionState::Waiting, SessionState::Idle].into())
        );
        for bad in ["other", "asleep", "Waiting"] {
            let refused = read::<SessionsQuery>(&format!("state={bad}"))
                .expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "state", "{bad:?} reads as a state");
        }
        let query: CostQuery = read("by=tier,day").expect("the query of the test reads");
        assert_eq!(query.by, [CostBy::Tier, CostBy::Day]);
        for bad in ["other", "week", "tier,tier"] {
            let refused = read::<CostQuery>(&format!("by={bad}"))
                .expect_err("the query of the test is refused");
            assert_eq!(refused.parameter, "by", "{bad:?} reads as keys of cost");
        }
    }

    #[test]
    fn a_day_is_a_date_of_the_calendar() {
        for good in [
            "1970-01-01",
            "2024-02-29",
            "2000-02-29",
            "9999-12-31",
            "2026-12-06",
        ] {
            assert_eq!(
                good.parse::<Day>()
                    .expect("a text of the test reads as its type")
                    .as_str(),
                good
            );
        }
        for bad in [
            "1969-12-31",
            "2026-02-29",
            "1900-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "2026-1-01",
            "2026/01/01",
            "+026-01-01",
            "2026-01-0a",
        ] {
            assert!(bad.parse::<Day>().is_err(), "{bad:?} reads as a day");
            assert!(
                serde_json::from_str::<Day>(&format!("{bad:?}")).is_err(),
                "{bad:?} is refused as a day"
            );
        }
        let query: CostQuery =
            read("from=2026-12-01&to=2026-12-06").expect("the query of the test reads");
        assert_eq!(
            query.from.expect("the query names it").as_str(),
            "2026-12-01"
        );
        let refused = read::<CostQuery>("from=2026-12-06&to=2026-12-01")
            .expect_err("the query of the test is refused");
        assert_eq!(refused.parameter, "to");
    }

    #[test]
    fn a_kind_filter_names_a_kind_or_a_family() {
        let query: EventsQuery =
            read("kind=session,run.started").expect("the query of the test reads");
        let kinds = query.kind.expect("the query names it");
        let session: KindFilter = "session"
            .parse()
            .expect("a text of the test reads as its type");
        let started: KindFilter = "run.started"
            .parse()
            .expect("a text of the test reads as its type");
        assert!(
            kinds.contains(&session) && kinds.contains(&started),
            "the query holds both kinds"
        );
        assert!(
            session.admits("session.started"),
            "the kind session admits session.started"
        );
        assert!(
            !session.admits("sessions.started"),
            "the kind session is a whole part of a name and does not admit sessions.started"
        );
        assert!(
            started.admits("run.started"),
            "the kind run.started admits itself"
        );
        assert!(
            !started.admits("run.ended"),
            "the kind run.started does not admit run.ended"
        );
        assert_eq!(started.as_str(), "run.started");
        let long = format!("a.{}", "b".repeat(63));
        for bad in [
            "",
            "Session",
            "a.b.c",
            ".b",
            "a.",
            "1a",
            "a-b",
            long.as_str(),
        ] {
            assert!(
                bad.parse::<KindFilter>().is_err(),
                "{bad:?} reads as a kind"
            );
        }
    }

    #[test]
    fn the_installation_is_given_unless_the_request_says_otherwise() {
        let query: EventsQuery =
            read(&format!("project={P1}")).expect("the query of the test reads");
        assert!(
            query.installation,
            "the installation is given unless the request says otherwise"
        );
        assert_eq!(query.limit, Paging::DEFAULT);
        let query: LiveQuery = read("installation=false").expect("the query of the test reads");
        assert!(
            !query.installation,
            "installation=false leaves the installation out"
        );
        assert!(
            read::<LiveQuery>("limit=5").is_err(),
            "the stream has no page"
        );
    }

    #[test]
    fn a_cursor_that_does_not_read_is_cursor_malformed() {
        let query: EventsQuery = read("after=m1.ab.7").expect("the query of the test reads");
        assert_eq!(query.after.expect("the query names it").as_str(), "m1.ab.7");
        let refused =
            read::<EventsQuery>("after=a/b").expect_err("the query of the test is refused");
        assert_eq!(refused.error, ErrorCode::CursorMalformed);
        assert_eq!(refused.problem().status(), 400);
        let refused = read::<LiveQuery>("after=").expect_err("the query of the test is refused");
        assert_eq!(refused.error, ErrorCode::CursorMalformed);
        let refused = read::<RunsQuery>("next=a b").expect_err("the query of the test is refused");
        assert_eq!(refused.error, ErrorCode::BadParameter);
        assert_eq!(refused.parameter, "next");
    }

    #[test]
    fn ids_and_names_read_by_their_types() {
        let query: AgentsQuery =
            read(&format!("run={RUN}&name=developer-1")).expect("the query of the test reads");
        assert_eq!(
            query.run,
            Some(RUN.parse().expect("a text of the test reads as its type"))
        );
        assert_eq!(
            query.name,
            Some(
                "developer-1"
                    .parse()
                    .expect("a text of the test reads as its type")
            )
        );
        for (query, parameter) in [("run=7", "run"), ("name=Developer%201", "name")] {
            assert_eq!(
                read::<AgentsQuery>(query)
                    .expect_err("the query of the test is refused")
                    .parameter,
                parameter
            );
        }
        let query: PlacementsQuery =
            read(&format!("run={RUN}&limit=2")).expect("the query of the test reads");
        assert_eq!(query.paging.limit, 2);
        let query: RouterSessionsQuery =
            read(&format!("project={P1}&run={RUN}&limit=3")).expect("the query of the test reads");
        assert!(
            query.project.is_some(),
            "the list of the router takes a project"
        );
        assert_eq!(
            query.run,
            Some(RUN.parse().expect("a text of the test reads as its type"))
        );
        assert_eq!(query.paging.limit, 3);
        for name in ["session", "from", "level"] {
            assert_eq!(
                read::<RouterSessionsQuery>(&format!("{name}=x"))
                    .expect_err("the query of the test is refused")
                    .parameter,
                name,
                "the list of the router takes projects, a run and a page, and refuses any other name"
            );
        }
        let query: FindingsQuery =
            read(&format!("project={P1}&run={RUN}&limit=4")).expect("the query of the test reads");
        assert!(query.project.is_some(), "the findings take a project");
        assert_eq!(
            query.run,
            Some(RUN.parse().expect("a text of the test reads as its type"))
        );
        assert_eq!(query.paging.limit, 4);
        for name in ["agent", "detector", "shown"] {
            assert_eq!(
                read::<FindingsQuery>(&format!("{name}=x"))
                    .expect_err("the query of the test is refused")
                    .parameter,
                name,
                "the findings take projects, a run and a page, and refuse any other name"
            );
        }
        let query: ProposalsQuery = read(&format!("project={P1}&decided=false&limit=4"))
            .expect("the query of the test reads");
        assert!(query.project.is_some(), "the proposals take a project");
        assert_eq!((query.decided, query.paging.limit), (Some(false), 4));
        let query: ProposalsQuery = read("").expect("the query of the test reads");
        assert_eq!(query.decided, None, "without the flag both are listed");
        for name in ["run", "verdict"] {
            assert_eq!(
                read::<ProposalsQuery>(&format!("{name}=x"))
                    .expect_err("the query of the test is refused")
                    .parameter,
                name,
                "the proposals take projects, a flag and a page, and refuse any other name"
            );
        }
        let query: TasksQuery = read(&format!(
            "project={P1}&run={RUN}&agent={AGENT_ID}&session={SESSION_ID}&limit=4"
        ))
        .expect("the query of the test reads");
        assert!(query.project.is_some(), "the tasks take a project");
        assert_eq!(
            (query.run, query.agent, query.session),
            (
                Some(RUN.parse().expect("a text of the test reads as its type")),
                Some(
                    AGENT_ID
                        .parse()
                        .expect("a text of the test reads as its type")
                ),
                Some(
                    SESSION_ID
                        .parse()
                        .expect("a text of the test reads as its type")
                )
            )
        );
        assert_eq!(query.paging.limit, 4);
        for name in ["status", "node", "harness_id"] {
            assert_eq!(
                read::<TasksQuery>(&format!("{name}=x"))
                    .expect_err("the query of the test is refused")
                    .parameter,
                name,
                "the tasks take projects, a run, an agent, a session and a page, and refuse any other name"
            );
        }
        let query: MarkedQuery =
            read(&format!("project={P1}")).expect("the query of the test reads");
        assert!(query.project.is_some(), "the marked list takes a project");
        assert!(
            read::<SessionsQuery>("node=laptop").is_err(),
            "a parameter that the route does not take is refused"
        );
    }
}
