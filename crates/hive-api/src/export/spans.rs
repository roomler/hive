//! The trace of a run, built from the projections of the export.
//!
//! A run is a trace, and its span is the root: `invoke_workflow <run name>`. Below it stands an
//! agent's span, `invoke_agent <agent name>`, under the span of its parent agent or, for an agent
//! with no parent, under the run's. Below an agent stands the span of each session that stands
//! under it, `session g<n>`, in the order of the generations. Below a session stand its model
//! requests, `chat <model>`, and its tool calls, `execute_tool <tool>`, each in the conventions
//! for generative-AI systems ([`super::conventions`]).
//!
//! The parent of a step, a request or a call, is the first of these that the trace holds:
//!
//! 1. the span of the agent of its envelope, where that agent is hosted in the step's session;
//! 2. the span of its session, where the session stands under the agent of its envelope, the
//!    envelope names no agent, or the trace holds no span of that agent;
//! 3. the span of the agent of its envelope;
//! 4. the span of the run.
//!
//! So a step whose session the tree does not hold yet stands under its agent, else under its run,
//! and every span but the run's has a parent in the trace. The trace of a run holds the steps of
//! such a session where the steps name the run in their envelopes ([`super::steps`]), and
//! [`run_of`] names the run whose trace holds a session.
//!
//! The ids follow from the ids of Hive and from nothing else: the trace's id is the id of the run,
//! and a span's id is the first eight bytes of the SHA-256 of a tag of its kind and the id of what
//! it stands for. The same log gives the same trace on every node, at every start, and for every
//! order in which its events came.
//!
//! The builder is a function of the projections and the names, and reads no clock. A span that
//! is still open ends at the time of the latest event under it, which the projections hold, and
//! carries the attribute `hive.open`: a run or an agent that has not ended, a session that has not
//! ended, and a tool call whose end has not come while its session goes on. A run that another run
//! absorbed gives no trace of its own: the trace of the run that absorbed it holds its spans.

use core::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::tool::ToolOutcome;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::placement::PlacementFields;
use hive_core::spine::{AgentRole, Run, Session};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cost::{Point, Request};
use hive_store::projections::time::{Call, Track};
use hive_store::projections::tree::AgentNode;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::conventions::{hive, key, operation, provider};
use super::follow::Seen;
use super::steps::Failed;

/// The names of what the tree names by id, which the projections of the export do not hold.
/// The daemon gives them from its own views, as the person gave them.
pub trait Names: Send {
    /// The path of a project in the project tree.
    fn project(&self, project: ProjectId) -> Option<String>;
    /// The name of a node.
    fn node(&self, node: NodeId) -> Option<String>;
}

/// The id of a trace: sixteen bytes, never all zero.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TraceId(pub [u8; 16]);

/// The id of a span: eight bytes, never all zero.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SpanId(pub [u8; 8]);

/// What a span stands for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Of {
    /// A run.
    Run(RunId),
    /// An agent.
    Agent(AgentId),
    /// A session.
    Session(SessionId),
    /// A model request, by the id of its event `completed` or `failed`.
    Request(Uuid),
    /// A tool call, by the id of its event `tool.called`.
    Call(Uuid),
}

impl Of {
    /// The tag of its kind and the sixteen bytes of the id that it names.
    fn tagged(self) -> (&'static [u8], [u8; 16]) {
        match self {
            Self::Run(run) => (b"run", *run.as_bytes()),
            Self::Agent(agent) => (b"agent", *agent.as_bytes()),
            Self::Session(session) => (b"session", *session.as_bytes()),
            Self::Request(event) => (b"request", *event.as_bytes()),
            Self::Call(event) => (b"call", *event.as_bytes()),
        }
    }
}

/// The id of the trace of a run: the sixteen bytes of the run's id. The id of a run is a UUID of
/// version 7 or 8, whose version is never zero, so the id of a trace never is all zero.
pub fn trace_id(run: RunId) -> TraceId {
    TraceId(*run.as_bytes())
}

/// The id of the span of what it stands for: the first eight bytes of the SHA-256 of the tag of
/// its kind, a colon, and the sixteen bytes of its id.
pub fn span_id(of: Of) -> SpanId {
    let (tag, id) = of.tagged();
    let mut hash = Sha256::new();
    hash.update(tag);
    hash.update(b":");
    hash.update(id);
    SpanId(not_zero(first_eight(&hash.finalize())))
}

/// The first eight bytes of a digest.
fn first_eight(digest: &[u8]) -> [u8; 8] {
    let mut bytes = [0; 8];
    for (to, from) in bytes.iter_mut().zip(digest) {
        *to = *from;
    }
    bytes
}

/// Eight bytes that are not all zero: OTLP reads an id of zeros as no id. A digest gives eight
/// zeros once in 2^64 ids; their last byte then becomes one.
fn not_zero(mut bytes: [u8; 8]) -> [u8; 8] {
    if bytes == [0; 8] {
        bytes[7] = 1;
    }
    bytes
}

/// The kind of a span, as OpenTelemetry has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpanKind {
    /// Work within Hive: a run, an agent, a session, a tool call.
    Internal,
    /// A call to a model's provider.
    Client,
}

/// The status of a span.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Status {
    /// Nothing failed.
    Unset,
    /// It failed, with the class of the error, which is also its `error.type`.
    Error(String),
}

/// The value of an attribute.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    /// A text.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// A number with a fraction, such as a time in seconds.
    Float(f64),
    /// A truth.
    Bool(bool),
}

/// A span, as the export builds it.
#[derive(Clone, PartialEq, Debug)]
pub struct Span {
    /// What it stands for.
    pub of: Of,
    /// Its id.
    pub id: SpanId,
    /// The id of its parent; `None` for the run's span alone.
    pub parent: Option<SpanId>,
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: SpanKind,
    /// When it started.
    pub start: Timestamp,
    /// When it ended, or for an open span the time of the latest event under it.
    pub end: Timestamp,
    /// Its attributes, by their keys, which [`super::conventions`] names.
    pub attributes: BTreeMap<&'static str, Value>,
    /// Its status.
    pub status: Status,
}

/// The trace of a run.
#[derive(Clone, PartialEq, Debug)]
pub struct Trace {
    /// The run.
    pub run: RunId,
    /// The id of the trace.
    pub id: TraceId,
    /// Its spans: the run's first, then each agent's in the order of the tree, each followed by
    /// its sessions, each followed by its steps in the order of their points; then the steps of
    /// the sessions that the tree does not hold, by session and then by point.
    pub spans: Vec<Span>,
}

/// Builds the trace of a run as the projections stand. `None` where the tree does not hold the
/// run, or holds it as absorbed by another, whose trace holds it.
pub fn trace(run: RunId, seen: &Seen, names: &dyn Names) -> Option<Trace> {
    let tree = &seen.tree;
    let record = tree.run(run).filter(|record| record.id == run)?;
    let run_span = span_id(Of::Run(run));
    let agents = tree.agents(run);
    // The parent of an agent is its parent's span where that stands before it in the order of the
    // tree, which puts a parent before its children; an agent of a ring of agents that name each
    // other stands under the run, so the spans hold no ring.
    let mut placed = BTreeSet::new();
    let mut parents = BTreeMap::new();
    for node in &agents {
        let parent = node
            .agent
            .parent
            .map(|parent| tree.joined(parent))
            .filter(|parent| placed.contains(parent))
            .map_or(run_span, |parent| span_id(Of::Agent(parent)));
        parents.insert(node.agent.id, parent);
        placed.insert(node.agent.id);
    }
    let sessions: Vec<(&AgentNode, Vec<&Session>)> = agents
        .iter()
        .map(|node| (*node, tree.sessions(node.agent.id)))
        .collect();
    let mut present = BTreeSet::from([run_span]);
    for (node, of_agent) in &sessions {
        present.insert(span_id(Of::Agent(node.agent.id)));
        present.extend(
            of_agent
                .iter()
                .map(|session| span_id(Of::Session(session.id))),
        );
    }
    let mut build = Build {
        seen,
        run_span,
        present,
        spans: Vec::new(),
        open: BTreeSet::new(),
        own: BTreeMap::new(),
    };
    build.run(record, names);
    for (node, of_agent) in &sessions {
        let parent = parents.get(&node.agent.id).copied().unwrap_or(run_span);
        build.agent(node, parent);
        for session in of_agent {
            build.session(session, names);
            build.steps(session.id, Some(session));
        }
    }
    for session in seen.steps.sessions() {
        if tree.run_and_agent(session).is_none() && run_of(seen, session) == Some(run) {
            build.steps(session, None);
        }
    }
    let Build {
        mut spans,
        open,
        own,
        ..
    } = build;
    settle(&mut spans, &open, &own);
    Some(Trace {
        run,
        id: trace_id(run),
        spans,
    })
}

/// The run whose trace holds the spans of a session: the run that the tree places it in, or for a
/// session that the tree does not place, the least of the runs that its steps name; each as the
/// run that absorbed it, where one did. `None` where neither the tree nor a step names one.
pub fn run_of(seen: &Seen, session: SessionId) -> Option<RunId> {
    let shown = |run: RunId| seen.tree.run(run).map_or(run, |record| record.id);
    match seen.tree.run_and_agent(session) {
        Some((run, _)) => Some(shown(run)),
        None => seen.steps.runs_of(session).map(shown).min(),
    }
}

/// A digest of a span, by which the export finds the spans that changed since they were sent: the
/// first eight bytes of the SHA-256 of every field of the span, each written in one way. Two spans
/// have one digest where every field is the same, and another where any field differs.
pub fn digest(span: &Span) -> u64 {
    let mut hash = Sha256::new();
    let (tag, id) = span.of.tagged();
    text(&mut hash, tag);
    hash.update(id);
    hash.update(span.id.0);
    match span.parent {
        Some(parent) => {
            hash.update([1]);
            hash.update(parent.0);
        }
        None => hash.update([0]),
    }
    text(&mut hash, span.name.as_bytes());
    hash.update([match span.kind {
        SpanKind::Internal => 1,
        SpanKind::Client => 3,
    }]);
    hash.update(span.start.unix_millis().to_be_bytes());
    hash.update(span.end.unix_millis().to_be_bytes());
    hash.update((span.attributes.len() as u64).to_be_bytes());
    for (key, value) in &span.attributes {
        text(&mut hash, key.as_bytes());
        match value {
            Value::Text(value) => {
                hash.update([1]);
                text(&mut hash, value.as_bytes());
            }
            Value::Integer(value) => {
                hash.update([2]);
                hash.update(value.to_be_bytes());
            }
            Value::Float(value) => {
                hash.update([3]);
                hash.update(value.to_bits().to_be_bytes());
            }
            Value::Bool(value) => hash.update([4, u8::from(*value)]),
        }
    }
    match &span.status {
        Status::Unset => hash.update([0]),
        Status::Error(error) => {
            hash.update([2]);
            text(&mut hash, error.as_bytes());
        }
    }
    u64::from_be_bytes(first_eight(&hash.finalize()))
}

/// Writes a text into a digest with its length before it, so that no two lists of texts write the
/// same bytes.
fn text(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_be_bytes());
    hash.update(bytes);
}

/// The spans of a trace as they are built, with what settles their ends.
struct Build<'a> {
    /// The projections.
    seen: &'a Seen,
    /// The span of the run.
    run_span: SpanId,
    /// The spans of the run, its agents and its sessions, which a step may stand under.
    present: BTreeSet<SpanId>,
    /// The spans built.
    spans: Vec<Span>,
    /// The spans that are still open, whose end is the latest event under them.
    open: BTreeSet<SpanId>,
    /// The latest event of its own that each open span holds, beside those of the spans under it.
    own: BTreeMap<SpanId, Timestamp>,
}

/// A step of a session, in the order of its point.
enum Step<'a> {
    /// A request that completed.
    Request(&'a Request),
    /// A request that failed.
    Failed(&'a Failed),
    /// A tool call, with the point of the end that the projection of time pairs with it.
    Call(&'a Call, Option<Point>),
}

impl Build<'_> {
    /// Adds a span.
    fn push(&mut self, span: Span, open: Option<Timestamp>) {
        if let Some(latest) = open {
            self.open.insert(span.id);
            self.own.insert(span.id, latest);
        }
        self.spans.push(span);
    }

    /// The span of the run.
    fn run(&mut self, record: &Run, names: &dyn Names) {
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, text_value(operation::INVOKE_WORKFLOW));
        attributes.insert(key::AGENT_NAME, text_value(record.name.as_str()));
        attributes.insert(hive::RUN_ID, Value::Text(record.id.to_string()));
        attributes.insert(hive::PROJECT_ID, Value::Text(record.project.to_string()));
        if let Some(path) = names.project(record.project) {
            attributes.insert(hive::PROJECT_PATH, Value::Text(path));
        }
        if let Some(trigger) = spelling(&record.trigger) {
            attributes.insert(hive::RUN_TRIGGER, Value::Text(trigger));
        }
        if let Some(outcome) = record.end.as_ref().and_then(|end| spelling(&end.outcome)) {
            attributes.insert(hive::RUN_OUTCOME, Value::Text(outcome));
        }
        let end = record.end.as_ref().map(|end| end.at);
        self.push(
            Span {
                of: Of::Run(record.id),
                id: self.run_span,
                parent: None,
                name: format!("{} {}", operation::INVOKE_WORKFLOW, record.name.as_str()),
                kind: SpanKind::Internal,
                start: record.started_at,
                end: end.unwrap_or(record.started_at),
                attributes,
                status: Status::Unset,
            },
            end.is_none().then_some(record.started_at),
        );
    }

    /// The span of an agent.
    fn agent(&mut self, node: &AgentNode, parent: SpanId) {
        let tree = &self.seen.tree;
        let agent = &node.agent;
        let start = tree.started_at(agent.id).unwrap_or(node.said_at);
        let end = tree.end(agent.id);
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, text_value(operation::INVOKE_AGENT));
        attributes.insert(key::AGENT_NAME, text_value(agent.name.as_str()));
        attributes.insert(hive::AGENT_ID, Value::Text(agent.id.to_string()));
        if let Some(role) = &agent.role {
            attributes.insert(hive::AGENT_ROLE, Value::Text(role_text(role)));
        }
        if let Some(outcome) = end.as_ref().and_then(|end| spelling(&end.outcome)) {
            attributes.insert(hive::AGENT_OUTCOME, Value::Text(outcome));
        }
        let at = end.as_ref().map(|end| end.at);
        self.push(
            Span {
                of: Of::Agent(agent.id),
                id: span_id(Of::Agent(agent.id)),
                parent: Some(parent),
                name: format!("{} {}", operation::INVOKE_AGENT, agent.name.as_str()),
                kind: SpanKind::Internal,
                start,
                end: at.unwrap_or(start),
                attributes,
                status: Status::Unset,
            },
            at.is_none().then_some(start),
        );
    }

    /// The span of a session that the tree holds.
    fn session(&mut self, session: &Session, names: &dyn Names) {
        let placement: &PlacementFields = &session.placement;
        let mut attributes = BTreeMap::new();
        if let Some(harness_id) = &session.harness_id {
            attributes.insert(
                key::CONVERSATION_ID,
                Value::Text(harness_id.reported().into_owned()),
            );
        }
        attributes.insert(hive::SESSION_ID, Value::Text(session.id.to_string()));
        attributes.insert(
            hive::SESSION_GENERATION,
            Value::Integer(i64::from(session.generation.get())),
        );
        if let Some(end) = session.end.as_ref().and_then(|end| spelling(&end.cause)) {
            attributes.insert(hive::SESSION_END, Value::Text(end));
        }
        attributes.insert(hive::HARNESS, text_value(placement.harness().as_str()));
        if let Some(node) = names.node(placement.node()) {
            attributes.insert(hive::NODE, Value::Text(node));
        }
        let (model, effort) = match placement {
            PlacementFields::Chosen { model, effort, .. } => (Some(model), effort.as_ref()),
            PlacementFields::Observed { model, effort, .. } => (model.as_ref(), effort.as_ref()),
        };
        if let Some(model) = model {
            attributes.insert(
                key::REQUEST_MODEL,
                Value::Text(model.reported().into_owned()),
            );
        }
        if let Some(effort) = effort {
            attributes.insert(
                key::REASONING_LEVEL,
                Value::Text(effort.reported().into_owned()),
            );
        }
        let end = session.end.as_ref().map(|end| end.at);
        let latest = self.latest_of(session.id).max(Some(session.started_at));
        self.push(
            Span {
                of: Of::Session(session.id),
                id: span_id(Of::Session(session.id)),
                parent: Some(span_id(Of::Agent(session.agent))),
                name: format!("session {}", session.generation),
                kind: SpanKind::Internal,
                start: session.started_at,
                end: end.unwrap_or(session.started_at),
                attributes,
                status: Status::Unset,
            },
            if end.is_none() { latest } else { None },
        );
    }

    /// The time of the latest event of a session that the projection of time holds.
    fn latest_of(&self, session: SessionId) -> Option<Timestamp> {
        self.seen
            .time
            .track(session)
            .and_then(|track| track.events.last())
            .map(|point| point.0)
    }

    /// The parent of a step of a session, by the rule of the module.
    fn parent_of(
        &self,
        agent: Option<AgentId>,
        session: SessionId,
        known: Option<&Session>,
    ) -> SpanId {
        let tree = &self.seen.tree;
        let shown = agent
            .and_then(|agent| tree.agent(agent))
            .map(|node| node.agent.id)
            .filter(|agent| self.present.contains(&span_id(Of::Agent(*agent))));
        if let (Some(shown), Some(known)) = (shown, known) {
            let hosted =
                shown != known.agent && tree.host(shown).is_some_and(|host| host.id == session);
            if hosted {
                return span_id(Of::Agent(shown));
            }
        }
        let session_span = span_id(Of::Session(session));
        if let Some(known) = known
            && self.present.contains(&session_span)
            && shown.is_none_or(|shown| shown == known.agent)
        {
            return session_span;
        }
        shown.map_or(self.run_span, |shown| span_id(Of::Agent(shown)))
    }

    /// The spans of the steps of a session: those that the tree holds under the run, and those of
    /// a session that it does not place, whose steps name the run.
    fn steps(&mut self, session: SessionId, known: Option<&Session>) {
        let seen = self.seen;
        let harness = match known {
            Some(known) => Some(known.placement.harness().as_str().to_owned()),
            None => seen
                .tree
                .placements(session)
                .first()
                .map(|(_, placement)| placement.harness().as_str().to_owned()),
        };
        let provider = harness.as_deref().and_then(provider);
        let track = seen.time.track(session);
        let ended = known.and_then(|known| known.end.as_ref()).map(|end| end.at);
        let latest = self.latest_of(session);
        let mut steps: BTreeMap<Point, Step<'_>> = BTreeMap::new();
        if let Some(chain) = seen.cost.chain(session) {
            for (point, request) in &chain.requests {
                steps.insert(*point, Step::Request(request));
            }
        }
        if let Some(failed) = seen.steps.failed(session) {
            for (point, failed) in failed {
                steps.insert(*point, Step::Failed(failed));
            }
        }
        if let Some(track) = track {
            let ends: BTreeMap<Point, Point> = track
                .pairs
                .iter()
                .map(|(end, call)| (*call, *end))
                .collect();
            for (point, call) in &track.calls {
                steps.insert(*point, Step::Call(call, ends.get(point).copied()));
            }
        }
        for (point, step) in steps {
            let span = match step {
                Step::Request(request) => {
                    let parent = self.parent_of(request.agent, session, known);
                    self.request(point, request, track, (parent, provider))
                }
                Step::Failed(failed) => {
                    let parent = self.parent_of(failed.agent, session, known);
                    self.failed(point, failed, (parent, provider))
                }
                Step::Call(call, end) => {
                    let parent = self.parent_of(call.agent, session, known);
                    let span = self.call(point, call, track.zip(end), parent);
                    if end.is_none() && ended.is_none() {
                        let own = latest.unwrap_or(point.0).max(point.0);
                        self.push(span, Some(own));
                        continue;
                    }
                    let mut span = span;
                    if end.is_none() {
                        span.end = ended.unwrap_or(point.0);
                    }
                    span
                }
            };
            self.push(span, None);
        }
    }

    /// The span of a request that completed.
    fn request(
        &self,
        point: Point,
        request: &Request,
        track: Option<&Track>,
        (parent, provider): (SpanId, Option<&'static str>),
    ) -> Span {
        let id = point.1;
        let cost = &self.seen.cost;
        let model_time = track
            .and_then(|track| track.requests.get(&point))
            .map_or(Duration::ZERO, |timed| timed.model);
        let answered = request
            .model
            .as_ref()
            .map(|model| model.reported().into_owned());
        let asked = cost
            .asked(id)
            .map(|model| model.reported().into_owned())
            .or_else(|| answered.clone());
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, text_value(operation::CHAT));
        if let Some(provider) = provider {
            attributes.insert(key::PROVIDER_NAME, text_value(provider));
        }
        if let Some(asked) = &asked {
            attributes.insert(key::REQUEST_MODEL, Value::Text(asked.clone()));
        }
        if let Some(answered) = answered {
            attributes.insert(key::RESPONSE_MODEL, Value::Text(answered));
            let tokens = &request.tokens;
            let written: u64 = tokens
                .cache_write
                .iter()
                .map(|write| write.tokens.get())
                .sum();
            attributes.insert(key::INPUT_TOKENS, integer(tokens.prompt()));
            attributes.insert(key::OUTPUT_TOKENS, integer(tokens.output.get()));
            attributes.insert(key::CACHE_READ_TOKENS, integer(tokens.cache_read.get()));
            attributes.insert(key::CACHE_WRITE_TOKENS, integer(written));
        }
        if let Some(harness_id) = &request.harness_id {
            attributes.insert(
                key::RESPONSE_ID,
                Value::Text(harness_id.reported().into_owned()),
            );
        }
        if let Some(first) = self.seen.steps.first_token(id) {
            attributes.insert(key::TIME_TO_FIRST_CHUNK, Value::Float(in_seconds(first)));
        }
        if let Some(turn) = request.turn {
            attributes.insert(hive::TURN_ID, Value::Text(turn.to_string()));
        }
        if let Ok(money) = &request.cost {
            attributes.insert(hive::COST, integer(money.micros()));
        }
        if let Some(figure) = cost.figure(id) {
            attributes.insert(hive::HARNESS_COST, integer(figure.micros()));
        }
        Span {
            of: Of::Request(id),
            id: span_id(Of::Request(id)),
            parent: Some(parent),
            name: named(operation::CHAT, asked.as_deref()),
            kind: SpanKind::Client,
            start: before(point.0, model_time),
            end: point.0,
            attributes,
            status: Status::Unset,
        }
    }

    /// The span of a request that failed: at its time, with the class of its error.
    fn failed(
        &self,
        point: Point,
        failed: &Failed,
        (parent, provider): (SpanId, Option<&'static str>),
    ) -> Span {
        let id = point.1;
        let asked = self
            .seen
            .steps
            .asked(id)
            .map(|model| model.reported().into_owned());
        let error = failed.error.reported().into_owned();
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, text_value(operation::CHAT));
        if let Some(provider) = provider {
            attributes.insert(key::PROVIDER_NAME, text_value(provider));
        }
        if let Some(asked) = &asked {
            attributes.insert(key::REQUEST_MODEL, Value::Text(asked.clone()));
        }
        attributes.insert(key::ERROR_TYPE, Value::Text(error.clone()));
        if let Some(turn) = failed.turn {
            attributes.insert(hive::TURN_ID, Value::Text(turn.to_string()));
        }
        Span {
            of: Of::Request(id),
            id: span_id(Of::Request(id)),
            parent: Some(parent),
            name: named(operation::CHAT, asked.as_deref()),
            kind: SpanKind::Client,
            start: point.0,
            end: point.0,
            attributes,
            status: Status::Error(error),
        }
    }

    /// The span of a tool call, to its end as the projection of time pairs them where it ended.
    fn call(
        &self,
        point: Point,
        call: &Call,
        ended: Option<(&Track, Point)>,
        parent: SpanId,
    ) -> Span {
        let id = point.1;
        let tool = call.tool.reported().into_owned();
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, text_value(operation::EXECUTE_TOOL));
        attributes.insert(key::TOOL_NAME, Value::Text(tool.clone()));
        if let Some(harness_id) = &call.harness_id {
            attributes.insert(
                key::TOOL_CALL_ID,
                Value::Text(harness_id.reported().into_owned()),
            );
        }
        if let Some(class) = &call.class {
            attributes.insert(hive::TOOL_CLASS, Value::Text(class.to_string()));
        }
        if let Some(turn) = self.seen.steps.turn(id) {
            attributes.insert(hive::TURN_ID, Value::Text(turn.to_string()));
        }
        let mut status = Status::Unset;
        let mut end = point.0;
        if let Some((track, at)) = ended {
            end = at.0;
            if let Some(size) = self.seen.steps.result_size(at.1) {
                attributes.insert(hive::RESULT_SIZE, integer(size));
            }
            let outcome = track.ends.get(&at).map(|end| end.outcome);
            if let Some(outcome) = outcome.filter(|outcome| *outcome != ToolOutcome::Ok)
                && let Some(error) = spelling(&outcome)
            {
                attributes.insert(key::ERROR_TYPE, Value::Text(error.clone()));
                status = Status::Error(error);
            }
        }
        Span {
            of: Of::Call(id),
            id: span_id(Of::Call(id)),
            parent: Some(parent),
            name: named(operation::EXECUTE_TOOL, Some(&tool)),
            kind: SpanKind::Internal,
            start: point.0,
            end,
            attributes,
            status,
        }
    }
}

/// Sets the end of each open span to the latest event under it: of its own, and the ends of the
/// spans under it, which are settled first; and no span ends before it starts. Each open span
/// carries `hive.open`.
fn settle(spans: &mut [Span], open: &BTreeSet<SpanId>, own: &BTreeMap<SpanId, Timestamp>) {
    let index: BTreeMap<SpanId, usize> = spans
        .iter()
        .enumerate()
        .map(|(at, span)| (span.id, at))
        .collect();
    let parent_of = |spans: &[Span], at: usize| {
        spans[at]
            .parent
            .and_then(|parent| index.get(&parent).copied())
    };
    let depths: Vec<usize> = (0..spans.len())
        .map(|at| {
            let (mut depth, mut up) = (0, at);
            while let Some(parent) = parent_of(spans, up) {
                depth += 1;
                up = parent;
                // A ring of parents, which the builder never makes, ends the walk.
                if depth > spans.len() {
                    break;
                }
            }
            depth
        })
        .collect();
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|at| Reverse(depths[*at]));
    let mut latest: Vec<Timestamp> = spans
        .iter()
        .map(|span| {
            own.get(&span.id)
                .copied()
                .unwrap_or(span.start)
                .max(span.start)
        })
        .collect();
    for at in order {
        let parent = parent_of(spans, at);
        let span = &mut spans[at];
        if open.contains(&span.id) {
            span.end = latest[at];
            span.attributes.insert(hive::OPEN, Value::Bool(true));
        }
        span.end = span.end.max(span.start);
        if let Some(parent) = parent {
            latest[parent] = latest[parent].max(span.end);
        }
    }
}

/// The name of a span of an operation: the operation, and what it acts on where that is known.
fn named(operation: &str, on: Option<&str>) -> String {
    match on {
        Some(on) => format!("{operation} {on}"),
        None => operation.to_owned(),
    }
}

/// A text as the value of an attribute.
fn text_value(text: &str) -> Value {
    Value::Text(text.to_owned())
}

/// A count as the value of an attribute: the largest whole number of 64 bits where it passes it,
/// which no count of Hive does.
fn integer<T: TryInto<i64>>(count: T) -> Value {
    Value::Integer(count.try_into().unwrap_or(i64::MAX))
}

/// A duration in seconds.
pub(crate) fn in_seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1000.0
}

/// The time a duration before a time, or the earliest time where there is none.
fn before(at: Timestamp, duration: Duration) -> Timestamp {
    let millis = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
    Timestamp::from_unix_millis(at.unix_millis().saturating_sub(millis)).unwrap_or(Timestamp::MIN)
}

/// The role of an agent as text: the name of a role of Hive, or the kind of a worker as the
/// harness reported it.
fn role_text(role: &AgentRole) -> String {
    match role {
        AgentRole::Role { role } => role.as_str().to_owned(),
        AgentRole::Reported { name } => name.as_str().to_owned(),
    }
}

/// How the log spells a value of `hive-core`: its text, or the kind of a value written with one.
fn spelling<T: Serialize>(value: &T) -> Option<String> {
    match serde_json::to_value(value).ok()? {
        serde_json::Value::String(text) => Some(text),
        serde_json::Value::Object(fields) => fields.get("kind")?.as_str().map(str::to_owned),
        _ => None,
    }
}

/// Logs of the tests of the export, written as `hive-core` writes their events, and the
/// projections of the export made from them.
#[cfg(test)]
pub(crate) mod sample {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::cost::{CacheLifetime, CacheWrite, Count, Money, TokenCountFields, TokenCounts};
    use hive_core::event::session::{Derivation, DerivedHow};
    use hive_core::event::tool::{ToolClass, ToolOutcome};
    use hive_core::event::{
        Data, Event, EventFields, EventId, KindName, ReportKey, Source, agent, model_request, run,
        session, tool, workspace,
    };
    use hive_core::id::{
        AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
        WorkspaceId,
    };
    use hive_core::name::HarnessName;
    use hive_core::placement::DialSetting;
    use hive_core::spine::{AgentOutcome, EndCause, Hosting, RunOutcome, Shape, Trigger};
    use hive_core::time::{Duration, Timestamp};
    use hive_store::contract::{MemoryStore, Projection, Store, StoreId, Writer, rebuild};
    use hive_store::projections::cost::Point;
    use hive_store::projections::cost::day::Zone;
    use uuid::Uuid;

    use super::super::follow::Seen;
    use super::Names;

    /// A time, a number of seconds after the start of the tests: 2030-01-01.
    pub(crate) fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        start.checked_add(seconds(second)).expect("a time")
    }

    /// A number of seconds.
    pub(crate) fn seconds(count: u64) -> Duration {
        Duration::from_millis(count * 1000).expect("a duration")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u16) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..3].copy_from_slice(&number.to_be_bytes());
        random
    }

    pub(crate) fn run_id(number: u16) -> RunId {
        RunId::new(time(0), random(1, number))
    }

    pub(crate) fn agent_id(number: u16) -> AgentId {
        AgentId::new(time(0), random(2, number))
    }

    pub(crate) fn session_id(number: u16) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    /// An id that a harness gave, or the name of a tool.
    pub(crate) fn external(text: &str) -> ExternalId {
        ExternalId::from_reported(text).expect("an id of the test")
    }

    /// A model of the kit's price list.
    pub(crate) fn model(name: &str) -> DialSetting {
        DialSetting::from_reported(name).expect("a model of the test")
    }

    /// The id of the event at a point.
    pub(crate) fn event_id(point: Point) -> EventId {
        point.1.to_string().parse().expect("the id of an event")
    }

    /// A new store in memory with an id of its own.
    pub(crate) fn store() -> MemoryStore {
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    /// The projections of the export, each rebuilt from the texts of a log in their order, with
    /// the kit's prices in the zone UTC.
    pub(crate) fn seen(texts: &[String]) -> Seen {
        let mut store = store();
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let reader = store.reader();
        let mut seen = Seen::new(
            hive_testkit::runner::bench::prices(Timestamp::MIN),
            Zone::utc(),
        );
        let projections: [&mut dyn Projection; 4] = [
            &mut seen.tree,
            &mut seen.time,
            &mut seen.cost,
            &mut seen.steps,
        ];
        for projection in projections {
            rebuild(projection, &reader).expect("the store in memory reads");
        }
        seen
    }

    /// The names of the tests: a path for each project and a name for each node, where the test
    /// gives one.
    #[derive(Clone, Default, Debug)]
    pub(crate) struct Named {
        pub(crate) projects: BTreeMap<ProjectId, String>,
        pub(crate) nodes: BTreeMap<NodeId, String>,
    }

    impl Names for Named {
        fn project(&self, project: ProjectId) -> Option<String> {
            self.projects.get(&project).cloned()
        }

        fn node(&self, node: NodeId) -> Option<String> {
            self.nodes.get(&node).cloned()
        }
    }

    /// Where a step of a session sits: its run, the agent of its envelope and its session.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(crate) struct Place {
        pub(crate) run: RunId,
        pub(crate) agent: Option<AgentId>,
        pub(crate) session: SessionId,
    }

    impl Place {
        /// The same session, with another agent in the envelopes of its steps.
        pub(crate) fn by(self, agent: AgentId) -> Self {
            Self {
                agent: Some(agent),
                ..self
            }
        }
    }

    /// The tokens of a request: fresh input, output, read from the cache, written to it for five
    /// minutes.
    pub(crate) fn tokens(input: u64, output: u64, read: u64, written: u64) -> TokenCounts {
        let lifetime = CacheLifetime::new(Duration::from_millis(300_000).expect("a duration"))
            .expect("five minutes is a lifetime");
        let cache_write = match Count::<1>::new(written) {
            Ok(tokens) => vec![CacheWrite { lifetime, tokens }],
            Err(_) => Vec::new(),
        };
        TokenCounts::new(TokenCountFields {
            input: Count::new(input).expect("a count"),
            output: Count::new(output).expect("a count"),
            cache_read: Count::new(read).expect("a count"),
            cache_write,
        })
        .expect("tokens of the test")
    }

    /// What a source reports of a request that completed.
    #[derive(Clone, Default, Debug)]
    pub(crate) struct Said {
        /// The time to the first token, in milliseconds.
        pub(crate) first_token: Option<u64>,
        /// The duration, in milliseconds.
        pub(crate) duration: Option<u64>,
        /// The model that it asked for.
        pub(crate) asked: Option<&'static str>,
        /// The harness's figure of its cost, in micro-dollars.
        pub(crate) harness_cost: Option<u64>,
    }

    /// The texts of the events of a test, as `hive-core` writes them, each at a number of seconds
    /// after the start of the test.
    pub(crate) struct Log {
        pub(crate) node: NodeId,
        person: PersonId,
        pub(crate) project: ProjectId,
        made: u16,
        harness: HarnessName,
        /// The event of the start of each session.
        starts: BTreeMap<SessionId, EventId>,
        pub(crate) texts: Vec<String>,
    }

    impl Log {
        pub(crate) fn new() -> Self {
            Self {
                node: NodeId::new(time(0), random(4, 1)),
                person: PersonId::new(time(0), random(5, 1)),
                project: ProjectId::new(time(0), random(6, 1)),
                made: 0,
                harness: "claude-code".parse().expect("a harness"),
                starts: BTreeMap::new(),
                texts: Vec::new(),
            }
        }

        /// The place of the agent and the session of a number, in the run of number 1.
        pub(crate) fn place(&self, number: u16) -> Place {
            Place {
                run: run_id(1),
                agent: Some(agent_id(number)),
                session: session_id(number),
            }
        }

        /// The turn of every step of the tests.
        pub(crate) fn turn_id(&self) -> TurnId {
            TurnId::new(time(0), random(7, 1))
        }

        /// Writes an event under the id that its kind asks for: derived from its key where it
        /// states an id of its harness, derived from what it is about where it is a report, and
        /// made otherwise. It gives the point of the event.
        pub(crate) fn push(
            &mut self,
            second: u64,
            tree: (RunId, Option<AgentId>, Option<SessionId>),
            source: Source,
            data: Data,
        ) -> Point {
            self.made += 1;
            let at = time(second);
            let stepped = data.name().starts_with("tool.")
                || data.name().starts_with("turn.")
                || data.name().starts_with("model_request.");
            let turn = (stepped && tree.2.is_some()).then(|| self.turn_id());
            let actor = match &data {
                Data::RunStarted(_) => Some(Actor::Person {
                    person: self.person,
                }),
                _ => None,
            };
            let mut fields = EventFields {
                id: EventId::new(at, random(9, self.made)),
                at,
                node: self.node,
                source: source.clone(),
                run: Some(tree.0),
                agent: tree.1,
                session: tree.2,
                turn,
                actor,
                data,
            };
            if let Some(key) = fields.key() {
                fields.id = EventId::derived(&key);
            }
            if let Some(about) = fields.data.about() {
                fields.id = EventId::reported(&ReportKey {
                    about,
                    kind: KindName::try_from(fields.data.name().to_owned()).expect("a kind"),
                    source,
                });
            }
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            (at, Uuid::from_bytes(*event.id.as_bytes()))
        }

        /// The start of a run of the project, by the person.
        pub(crate) fn run(&mut self, second: u64, run: RunId, name: &str) {
            let data = run::Started {
                project: self.project,
                name: name.parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: self.person,
            };
            self.push(second, (run, None, None), Source::Hive, data.into());
        }

        /// The end of a run, as the person closed or the rule ended it.
        pub(crate) fn run_ended(&mut self, second: u64, run: RunId, outcome: RunOutcome) {
            self.push(
                second,
                (run, None, None),
                Source::Hive,
                run::Ended { outcome }.into(),
            );
        }

        /// The start of an agent.
        pub(crate) fn agent(
            &mut self,
            second: u64,
            (run, agent): (RunId, AgentId),
            parent: Option<AgentId>,
            name: &str,
            hosting: Hosting,
        ) {
            let data = agent::Started {
                parent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting,
                brief: None,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), Source::Hive, data.into());
        }

        /// The end of an agent, done.
        pub(crate) fn agent_finished(&mut self, second: u64, (run, agent): (RunId, AgentId)) {
            let data = agent::Finished {
                outcome: AgentOutcome::Done,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), Source::Hive, data.into());
        }

        /// The start of the session of a place, by Claude Code. Its id is made, so its start states
        /// no id of its harness, from which the id would be derived.
        pub(crate) fn session(&mut self, second: u64, place: Place) {
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: None,
            };
            let start = self.push(
                second,
                (place.run, place.agent, Some(place.session)),
                Source::Hive,
                data.into(),
            );
            self.starts.insert(place.session, event_id(start));
        }

        /// The end of the session of a place.
        pub(crate) fn session_ended(&mut self, second: u64, place: Place, cause: EndCause) {
            let data = session::Ended {
                cause,
                harness_id: None,
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hive, data.into());
        }

        /// What a source reports of the start of a session: the model and the effort, and the
        /// session of the harness that it resumed.
        pub(crate) fn session_reported(
            &mut self,
            second: u64,
            place: Place,
            (model, effort): (Option<&str>, Option<&str>),
            resumed: Option<&str>,
        ) {
            let about = *self
                .starts
                .get(&place.session)
                .expect("the start of the session comes first in the log");
            let derived_from = resumed.map(|resumed| {
                vec![Derivation {
                    how: DerivedHow::Resumed,
                    session: external(resumed),
                }]
            });
            let data = session::Reported {
                about,
                on: session::ReportOn::Started {
                    model: model.map(self::model),
                    effort: effort.map(self::model),
                    account: None,
                    derived_from,
                },
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hook, data.into());
        }

        /// A run, its root agent and its session, all at one second: the place of the number.
        pub(crate) fn opened(&mut self, second: u64, place: Place) {
            let agent = place.agent.expect("the place names its agent");
            self.run(second, place.run, "one");
            self.agent(
                second,
                (place.run, agent),
                None,
                "root",
                Hosting::OwnSession,
            );
            self.session(second, place);
        }

        /// A session that the person started by hand, of an id of the harness, with the run and
        /// the root agent that Hive opens around it.
        pub(crate) fn by_hand(&mut self, second: u64, harness_id: &str) -> Place {
            let session = SessionId::derived(&self.harness, None, &external(harness_id));
            let (run, agent) = (RunId::derived(session), AgentId::derived(session));
            self.run(second, run, &format!("session-{harness_id}"));
            self.agent(second, (run, agent), None, "root", Hosting::OwnSession);
            let place = Place {
                run,
                agent: Some(agent),
                session,
            };
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: Some(external(harness_id)),
            };
            let start = self.push(
                second,
                (run, Some(agent), Some(session)),
                Source::Hook,
                data.into(),
            );
            self.starts.insert(session, event_id(start));
            place
        }

        /// A request that completed, of a model, with no tokens.
        pub(crate) fn request(&mut self, second: u64, place: Place, model: &str) -> Point {
            self.request_of(second, place, (model, tokens(0, 0, 0, 0)), None)
        }

        /// A request that completed, of a model with its tokens and the harness's id of it.
        pub(crate) fn request_of(
            &mut self,
            second: u64,
            place: Place,
            (model, tokens): (&str, TokenCounts),
            harness_id: Option<&str>,
        ) -> Point {
            let data = model_request::Completed {
                harness_id: harness_id.map(external),
                model: self::model(model),
                tokens,
                billing: hive_core::cost::Billing::NONE,
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        /// What a source reports of the time to the first token of a request, in seconds.
        pub(crate) fn request_reported(
            &mut self,
            second: u64,
            source: Source,
            place: Place,
            about: Point,
            first_token: Option<u64>,
        ) -> Point {
            let said = Said {
                first_token: first_token.map(|seconds| seconds * 1000),
                ..Said::default()
            };
            self.request_said(second, source, place, about, &said)
        }

        /// What a source reports of a request that completed.
        pub(crate) fn request_said(
            &mut self,
            second: u64,
            source: Source,
            place: Place,
            about: Point,
            said: &Said,
        ) -> Point {
            let millis = |millis: u64| Duration::from_millis(millis).expect("a duration");
            let data = model_request::Reported {
                about: event_id(about),
                on: model_request::ReportOn::Completed {
                    asked: said.asked.map(self::model),
                    effort: None,
                    first_token: said.first_token.map(millis),
                    duration: said.duration.map(millis),
                    thinking: None,
                    harness_cost: said
                        .harness_cost
                        .map(|micros| Money::from_micros(micros).expect("an amount")),
                },
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, source, data.into())
        }

        /// A request that failed, with the class of its error.
        pub(crate) fn failed(&mut self, second: u64, place: Place, error: &str) -> Point {
            let data = model_request::Failed {
                harness_id: None,
                error: external(error),
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        /// What a source reports of the model that a failed request asked for.
        pub(crate) fn failed_reported(
            &mut self,
            second: u64,
            source: Source,
            place: Place,
            about: Point,
            asked: &str,
        ) -> Point {
            let data = model_request::Reported {
                about: event_id(about),
                on: model_request::ReportOn::Failed {
                    asked: Some(model(asked)),
                    status: None,
                },
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, source, data.into())
        }

        /// A tool call, of the class `read`.
        pub(crate) fn called(
            &mut self,
            second: u64,
            place: Place,
            harness_id: Option<&str>,
            tool: &str,
        ) -> Point {
            let data = tool::Called {
                harness_id: harness_id.map(external),
                tool: external(tool),
                class: Some(ToolClass::Read),
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        /// The end of a tool call.
        pub(crate) fn finished(
            &mut self,
            second: u64,
            place: Place,
            harness_id: Option<&str>,
            tool: &str,
            outcome: ToolOutcome,
        ) -> Point {
            let data = tool::Finished {
                harness_id: harness_id.map(external),
                tool: external(tool),
                outcome,
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, Source::Hook, data.into())
        }

        /// What a source reports of the end of a tool call: the size of its result, and its
        /// duration in seconds.
        pub(crate) fn call_reported(
            &mut self,
            second: u64,
            source: Source,
            place: Place,
            about: Point,
            (result_size, duration): (Option<u64>, Option<u64>),
        ) -> Point {
            let data = tool::Reported {
                about: event_id(about),
                on: tool::ReportOn::Finished {
                    result_size: result_size.map(|size| Count::new(size).expect("a count")),
                    duration: duration.map(seconds),
                },
            };
            let tree = (place.run, place.agent, Some(place.session));
            self.push(second, tree, source, data.into())
        }

        /// A run planted beside the runs of a log: the run of the place, its agent with a brief,
        /// the session of the place, and the record of a workspace in a folder.
        pub(crate) fn planted(&mut self, second: u64, place: Place, brief: BodyRef, folder: &str) {
            let agent = place.agent.expect("the place names its agent");
            self.run(second, place.run, "planted");
            let data = agent::Started {
                parent: None,
                step: None,
                template: None,
                name: "root".parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: Some(brief),
                worker: None,
            };
            self.push(
                second,
                (place.run, Some(agent), None),
                Source::Hive,
                data.into(),
            );
            self.session(second, place);
            let data = workspace::Recorded {
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                system: workspace::System::Linux,
                folder: workspace::Folder::new(folder).expect("a folder"),
                resolved: None,
                source: None,
                checkout: None,
                repository: None,
            };
            self.made += 1;
            let at = time(second);
            let event = Event::new(EventFields {
                id: EventId::new(at, random(9, self.made)),
                at,
                node: self.node,
                source: Source::Hive,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: data.into(),
            })
            .expect("a record of a workspace");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        }
    }

    /// The texts of every golden log of the kit, by the name of its folder, in the order of the
    /// names.
    pub(crate) fn golden_logs() -> Vec<(String, Vec<String>)> {
        let folder = hive_testkit::golden::logs();
        let mut logs: Vec<(String, Vec<String>)> = std::fs::read_dir(&folder)
            .expect("the folder of the golden logs reads")
            .map(|entry| entry.expect("an entry of the folder").path())
            .filter(|path| path.is_dir())
            .map(|path| {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let log = hive_testkit::golden::format::GoldenLog::read(&path)
                    .unwrap_or_else(|error| panic!("the golden log {name} reads: {error}"));
                (name, log.texts)
            })
            .collect();
        logs.sort();
        assert!(logs.len() >= 7, "the kit holds its golden logs");
        logs
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::event::Source;
    use hive_core::event::tool::ToolOutcome;
    use hive_core::spine::{EndCause, Hosting, RunOutcome};
    use proptest::prelude::{Just, Strategy, any};
    use proptest::test_runner::TestRunner;

    use super::sample::{
        Log, Named, Place, Said, agent_id, golden_logs, run_id, seen, session_id, time, tokens,
    };
    use super::*;

    /// The trace of a run of a log, with no names.
    fn traced(texts: &[String], run: RunId) -> Option<Trace> {
        trace(run, &seen(texts), &Named::default())
    }

    /// The span of what it stands for.
    fn span_of(trace: &Trace, of: Of) -> &Span {
        trace
            .spans
            .iter()
            .find(|span| span.of == of)
            .unwrap_or_else(|| panic!("the trace holds a span of {of:?}"))
    }

    /// The parent of the span of what it stands for, as what that stands for.
    fn parent_of(trace: &Trace, of: Of) -> Option<Of> {
        let parent = span_of(trace, of).parent?;
        trace
            .spans
            .iter()
            .find(|span| span.id == parent)
            .map(|span| span.of)
    }

    /// The text of an attribute of a span.
    fn text_of<'a>(span: &'a Span, key: &str) -> Option<&'a str> {
        match span.attributes.get(key) {
            Some(Value::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The whole number of an attribute of a span.
    fn integer_of(span: &Span, key: &str) -> Option<i64> {
        match span.attributes.get(key) {
            Some(Value::Integer(number)) => Some(*number),
            _ => None,
        }
    }

    #[test]
    fn the_trace_id_is_the_run_id() {
        let mut log = Log::new();
        let place = log.place(1);
        log.opened(0, place);
        let trace = traced(&log.texts, place.run).expect("the run has a trace");
        assert_eq!(trace.id.0, *place.run.as_bytes(), "trace_id in {FILE}");
        assert_eq!(trace.run, place.run);
        let hand = log.by_hand(10, "by-hand");
        assert_eq!(trace_id(hand.run).0, *hand.run.as_bytes());
    }

    /// The file of the rules that these tests hold.
    const FILE: &str = "crates/hive-api/src/export/spans.rs";

    #[test]
    fn a_span_id_follows_from_its_kind_and_its_id_alone() {
        let id = Uuid::from_bytes(*run_id(1).as_bytes());
        let kinds = [
            Of::Run(run_id(1)),
            Of::Agent(AgentId::new(time(0), [0; 10])),
            Of::Session(SessionId::new(time(0), [0; 10])),
            Of::Request(id),
            Of::Call(id),
        ];
        let ids: BTreeSet<SpanId> = kinds.iter().map(|of| span_id(*of)).collect();
        assert_eq!(
            ids.len(),
            kinds.len(),
            "one id under each kind gives a span id of its own: span_id in {FILE}"
        );
        for of in kinds {
            assert_eq!(
                span_id(of),
                span_id(of),
                "the id is a function of what it stands for"
            );
        }
        // The id of a span is the first eight bytes of the SHA-256 of its tag, a colon and its id.
        let mut hash = Sha256::new();
        hash.update(b"run:");
        hash.update(run_id(1).as_bytes());
        let digest = hash.finalize();
        assert_eq!(span_id(Of::Run(run_id(1))).0, digest[..8]);
        // The same log gives the same ids, however often it is read.
        let mut log = Log::new();
        let place = log.place(1);
        log.opened(0, place);
        log.request(5, place, "opus-5.5");
        let first = traced(&log.texts, place.run).expect("a trace");
        let second = traced(&log.texts, place.run).expect("a trace");
        assert_eq!(first, second, "a trace is a function of the log");
    }

    #[test]
    fn no_id_is_all_zero() {
        assert_eq!(
            not_zero([0; 8]),
            [0, 0, 0, 0, 0, 0, 0, 1],
            "not_zero in {FILE}"
        );
        assert_eq!(not_zero([0, 0, 0, 0, 0, 0, 0, 7]), [0, 0, 0, 0, 0, 0, 0, 7]);
        let least = RunId::new(Timestamp::MIN, [0; 10]);
        assert_ne!(
            trace_id(least).0,
            [0; 16],
            "the version of a run's id is never zero"
        );
        let derived = RunId::derived(SessionId::new(Timestamp::MIN, [0; 10]));
        assert_ne!(trace_id(derived).0, [0; 16]);
        for number in 0..64 {
            let id = Uuid::from_u128(number);
            for of in [
                Of::Request(id),
                Of::Call(id),
                Of::Run(run_id(number as u16)),
                Of::Agent(agent_id(number as u16)),
                Of::Session(session_id(number as u16)),
            ] {
                assert_ne!(span_id(of).0, [0; 8], "{of:?}");
            }
        }
    }

    #[test]
    fn a_run_with_two_levels_of_agents_gives_the_tree_of_spans() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let (lead, worker) = (log.place(2), log.place(3));
        let ids = |place: Place| (place.run, place.agent.expect("an agent"));
        log.agent(10, ids(lead), root.agent, "lead", Hosting::OwnSession);
        log.session(11, lead);
        log.agent(20, ids(worker), lead.agent, "worker", Hosting::OwnSession);
        log.session(21, worker);
        let request = log.request(30, worker, "opus-5.5");
        let call = log.called(31, worker, Some("toolu_1"), "Read");
        let trace = traced(&log.texts, root.run).expect("a trace");
        let agent = |place: Place| Of::Agent(place.agent.expect("an agent"));
        let pairs: Vec<(Of, Option<Of>)> = trace
            .spans
            .iter()
            .map(|span| (span.of, parent_of(&trace, span.of)))
            .collect();
        assert_eq!(
            pairs,
            [
                (Of::Run(root.run), None),
                (agent(root), Some(Of::Run(root.run))),
                (Of::Session(root.session), Some(agent(root))),
                (agent(lead), Some(agent(root))),
                (Of::Session(lead.session), Some(agent(lead))),
                (agent(worker), Some(agent(lead))),
                (Of::Session(worker.session), Some(agent(worker))),
                (Of::Request(request.1), Some(Of::Session(worker.session))),
                (Of::Call(call.1), Some(Of::Session(worker.session))),
            ],
            "a run, its agents on two levels below the root, their sessions and their steps: trace in {FILE}"
        );
        let run = span_of(&trace, Of::Run(root.run));
        assert_eq!(run.name, "invoke_workflow one");
        assert_eq!(text_of(run, key::OPERATION_NAME), Some("invoke_workflow"));
        assert_eq!(text_of(run, key::AGENT_NAME), Some("one"));
        assert_eq!(text_of(run, hive::RUN_TRIGGER), Some("person"));
        let worker_span = span_of(&trace, agent(worker));
        assert_eq!(worker_span.name, "invoke_agent worker");
        assert_eq!(
            text_of(worker_span, key::OPERATION_NAME),
            Some("invoke_agent")
        );
        assert!(
            trace
                .spans
                .iter()
                .all(|span| span.kind == SpanKind::Internal || matches!(span.of, Of::Request(_)))
        );
    }

    #[test]
    fn a_session_stands_under_its_agent_in_the_order_of_generations() {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        log.request(5, first, "opus-5.5");
        log.session_ended(50, first, EndCause::Closed {});
        // The second generation continues the first under a new id of the harness, and comes
        // first in the log.
        let mut later = Log::new();
        let second = later.by_hand(100, "second");
        later.session_reported(101, second, (Some("opus-5.5"), Some("high")), Some("first"));
        let mut texts = later.texts.clone();
        texts.extend(log.texts.clone());
        let trace = traced(&texts, first.run).expect("a trace");
        let agent = Of::Agent(first.agent.expect("an agent"));
        let sessions: Vec<&Span> = trace
            .spans
            .iter()
            .filter(|span| matches!(span.of, Of::Session(_)))
            .collect();
        assert_eq!(
            sessions
                .iter()
                .map(|span| (span.of, span.name.as_str()))
                .collect::<Vec<_>>(),
            [
                (Of::Session(first.session), "session g1"),
                (Of::Session(second.session), "session g2"),
            ],
            "the sessions of an agent stand in the order of their generations: trace in {FILE}"
        );
        for session in &sessions {
            assert_eq!(parent_of(&trace, session.of), Some(agent));
        }
        let second_span = sessions[1];
        assert_eq!(integer_of(second_span, hive::SESSION_GENERATION), Some(2));
        assert_eq!(text_of(second_span, key::CONVERSATION_ID), Some("second"));
        assert_eq!(text_of(second_span, key::REQUEST_MODEL), Some("opus-5.5"));
        assert_eq!(text_of(second_span, key::REASONING_LEVEL), Some("high"));
        assert_eq!(text_of(second_span, hive::HARNESS), Some("claude-code"));
        assert_eq!(text_of(sessions[0], hive::SESSION_END), Some("closed"));
        assert_eq!(
            traced(&texts, second.run),
            None,
            "the run opened around the second session was absorbed"
        );
    }

    #[test]
    fn a_step_of_a_hosted_agent_stands_under_the_hosted_agent() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let helper = agent_id(9);
        log.agent(
            10,
            (root.run, helper),
            root.agent,
            "helper",
            Hosting::InSession,
        );
        // The helper's steps come in the session of the root, under the helper's id.
        let hosted = root.by(helper);
        let request = log.request(12, hosted, "haiku-5.5");
        let call = log.called(13, hosted, Some("toolu_1"), "Grep");
        let failed = log.failed(14, hosted, "overloaded_error");
        let own = log.request(15, root, "opus-5.5");
        let trace = traced(&log.texts, root.run).expect("a trace");
        for of in [
            Of::Request(request.1),
            Of::Call(call.1),
            Of::Request(failed.1),
        ] {
            assert_eq!(
                parent_of(&trace, of),
                Some(Of::Agent(helper)),
                "a step of an agent hosted in the session stands under it: parent_of in {FILE}"
            );
        }
        assert_eq!(
            parent_of(&trace, Of::Request(own.1)),
            Some(Of::Session(root.session)),
            "a step of the session's own agent stands under the session"
        );
        assert_eq!(
            parent_of(&trace, Of::Agent(helper)),
            root.agent.map(Of::Agent)
        );
    }

    #[test]
    fn a_step_whose_session_is_not_known_stands_under_its_agent_or_its_run() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        // A worker whose agent started and whose session's start has not come, and steps of a
        // session whose agent and start never came.
        let worker = log.place(2);
        let ids = (worker.run, worker.agent.expect("an agent"));
        log.agent(10, ids, root.agent, "worker", Hosting::OwnSession);
        let of_worker = log.request(12, worker, "opus-5.5");
        let stranger = log.place(3);
        let of_stranger = log.called(13, stranger, None, "Bash");
        let of_unknown = log.request(14, stranger, "opus-5.5");
        let trace = traced(&log.texts, root.run).expect("a trace");
        assert_eq!(
            parent_of(&trace, Of::Request(of_worker.1)),
            Some(Of::Agent(ids.1)),
            "a step whose session is unknown stands under its agent: parent_of in {FILE}"
        );
        for of in [Of::Call(of_stranger.1), Of::Request(of_unknown.1)] {
            assert_eq!(
                parent_of(&trace, of),
                Some(Of::Run(root.run)),
                "a step whose session and agent are unknown stands under the run"
            );
        }
        let projections = seen(&log.texts);
        for place in [worker, stranger] {
            assert_eq!(
                run_of(&projections, place.session),
                Some(root.run),
                "the trace of the run that the steps name holds a session that the tree does not place: run_of in {FILE}"
            );
        }
        assert_eq!(run_of(&projections, session_id(99)), None);
        // Once the worker's session starts, its step moves under the session, under the same id.
        log.session(11, worker);
        let later = traced(&log.texts, root.run).expect("a trace");
        assert_eq!(
            parent_of(&later, Of::Request(of_worker.1)),
            Some(Of::Session(worker.session))
        );
        assert_eq!(
            span_of(&later, Of::Request(of_worker.1)).id,
            span_of(&trace, Of::Request(of_worker.1)).id
        );
    }

    #[test]
    fn an_absorbed_run_gives_no_trace_of_its_own() {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        let second = log.by_hand(100, "second");
        log.session_reported(101, second, (None, None), Some("first"));
        let request = log.request(110, second, "opus-5.5");
        assert_eq!(traced(&log.texts, second.run), None, "trace in {FILE}");
        let trace = traced(&log.texts, first.run).expect("the run that absorbed it");
        assert_eq!(
            parent_of(&trace, Of::Request(request.1)),
            Some(Of::Session(second.session)),
            "the run that absorbed it holds its spans"
        );
        assert_eq!(
            traced(&log.texts, run_id(77)),
            None,
            "a run whose start the log does not hold has no trace"
        );
    }

    #[test]
    fn an_open_span_ends_at_the_latest_event_under_it_and_says_so() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let worker = log.place(2);
        let ids = (worker.run, worker.agent.expect("an agent"));
        log.agent(10, ids, root.agent, "worker", Hosting::OwnSession);
        log.session(11, worker);
        let ended = log.called(20, worker, Some("toolu_1"), "Read");
        log.finished(25, worker, Some("toolu_1"), "Read", ToolOutcome::Ok);
        let running = log.called(30, worker, Some("toolu_2"), "Bash");
        log.request(40, root, "opus-5.5");
        log.session_ended(35, worker, EndCause::Closed {});
        log.agent_finished(36, ids);
        let trace = traced(&log.texts, root.run).expect("a trace");
        let open = |of: Of| span_of(&trace, of).attributes.get(hive::OPEN).cloned();
        let end = |of: Of| span_of(&trace, of).end;
        assert_eq!(
            end(Of::Run(root.run)),
            time(40),
            "the run ends at its latest event: settle in {FILE}"
        );
        assert_eq!(open(Of::Run(root.run)), Some(Value::Bool(true)));
        assert_eq!(end(Of::Session(root.session)), time(40));
        assert_eq!(open(Of::Session(root.session)), Some(Value::Bool(true)));
        assert_eq!(
            end(Of::Agent(ids.1)),
            time(36),
            "an ended agent ends at its end"
        );
        assert_eq!(
            open(Of::Agent(ids.1)),
            None,
            "an ended span says nothing of being open"
        );
        assert_eq!(end(Of::Call(ended.1)), time(25));
        assert_eq!(
            end(Of::Call(running.1)),
            time(35),
            "a call that has not ended ends with its session"
        );
        assert_eq!(open(Of::Call(running.1)), None);
        // Before the session ends, the call runs to the latest event of its session.
        let before: Vec<String> = log.texts[..log.texts.len() - 2].to_vec();
        let trace = traced(&before, root.run).expect("a trace");
        let call = span_of(&trace, Of::Call(running.1));
        assert_eq!(call.end, time(30));
        assert_eq!(call.attributes.get(hive::OPEN), Some(&Value::Bool(true)));
        let agent = span_of(&trace, Of::Agent(ids.1));
        assert_eq!(
            agent.end,
            time(30),
            "an open agent ends at the latest event under it"
        );
        assert_eq!(span_of(&trace, Of::Run(root.run)).end, time(40));
    }

    #[test]
    fn a_request_span_carries_the_usage_of_the_conventions() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let request = log.request_of(
            10,
            root,
            ("opus-5.5", tokens(12, 3400, 171_000, 2200)),
            Some("req_1"),
        );
        let said = Said {
            first_token: Some(1500),
            asked: Some("opus-5.5"),
            harness_cost: Some(4321),
            ..Said::default()
        };
        log.request_said(11, Source::Telemetry, root, request, &said);
        let trace = traced(&log.texts, root.run).expect("a trace");
        let span = span_of(&trace, Of::Request(request.1));
        assert_eq!(span.name, "chat opus-5.5", "{FILE}");
        assert_eq!(span.kind, SpanKind::Client);
        assert_eq!(text_of(span, key::OPERATION_NAME), Some("chat"));
        assert_eq!(text_of(span, key::PROVIDER_NAME), Some("anthropic"));
        assert_eq!(text_of(span, key::REQUEST_MODEL), Some("opus-5.5"));
        assert_eq!(text_of(span, key::RESPONSE_MODEL), Some("opus-5.5"));
        assert_eq!(text_of(span, key::RESPONSE_ID), Some("req_1"));
        assert_eq!(
            integer_of(span, key::INPUT_TOKENS),
            Some(12 + 171_000 + 2200),
            "the input counts the reads of the cache and the writes to it"
        );
        assert_eq!(integer_of(span, key::OUTPUT_TOKENS), Some(3400));
        assert_eq!(integer_of(span, key::CACHE_READ_TOKENS), Some(171_000));
        assert_eq!(integer_of(span, key::CACHE_WRITE_TOKENS), Some(2200));
        assert_eq!(
            span.attributes.get(key::TIME_TO_FIRST_CHUNK),
            Some(&Value::Float(1.5))
        );
        assert_eq!(integer_of(span, hive::HARNESS_COST), Some(4321));
        // The kit's prices: 5, 25, 0.5 and 6.25 dollars a million tokens of opus-5.5.
        let micros = (12 * 5 + 3400 * 25 + 171_000 / 2 + 2200 * 25 / 4) as i64;
        assert_eq!(integer_of(span, hive::COST), Some(micros));
        assert_eq!(
            text_of(span, hive::TURN_ID),
            Some(log.turn_id().to_string().as_str())
        );
    }

    #[test]
    fn a_request_starts_its_model_time_before_it_completed() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let timed = log.request(30, root, "opus-5.5");
        let said = Said {
            duration: Some(4500),
            ..Said::default()
        };
        log.request_said(31, Source::Telemetry, root, timed, &said);
        let untimed = log.request(50, root, "opus-5.5");
        let trace = traced(&log.texts, root.run).expect("a trace");
        let span = span_of(&trace, Of::Request(timed.1));
        assert_eq!(
            span.end,
            time(30),
            "a request ends when it completed: request in {FILE}"
        );
        assert_eq!(
            span.start.unix_millis(),
            time(30).unix_millis() - 4500,
            "and starts its reported model time before"
        );
        let span = span_of(&trace, Of::Request(untimed.1));
        assert_eq!(
            (span.start, span.end),
            (time(31), time(50)),
            "a request without a report takes the time since the event before it, as the projection of time does"
        );
    }

    #[test]
    fn a_failed_request_is_a_span_with_its_error_type() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let failed = log.failed(20, root, "overloaded_error");
        log.failed_reported(21, Source::Telemetry, root, failed, "opus-5.5");
        let bare = log.failed(22, root, "rate_limit_error");
        let trace = traced(&log.texts, root.run).expect("a trace");
        let span = span_of(&trace, Of::Request(failed.1));
        assert_eq!(span.name, "chat opus-5.5", "failed in {FILE}");
        assert_eq!(span.kind, SpanKind::Client);
        assert_eq!((span.start, span.end), (time(20), time(20)));
        assert_eq!(text_of(span, key::ERROR_TYPE), Some("overloaded_error"));
        assert_eq!(span.status, Status::Error("overloaded_error".to_owned()));
        assert_eq!(
            parent_of(&trace, Of::Request(failed.1)),
            Some(Of::Session(root.session))
        );
        let span = span_of(&trace, Of::Request(bare.1));
        assert_eq!(
            span.name, "chat",
            "a request whose model is not known names the operation alone"
        );
        assert_eq!(span.status, Status::Error("rate_limit_error".to_owned()));
    }

    #[test]
    fn a_tool_call_pairs_with_its_end_as_the_projection_of_time_pairs_them() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        // Two calls of one tool without ids and one with an id, ended out of order.
        let first = log.called(10, root, None, "Read");
        let second = log.called(11, root, None, "Read");
        let marked = log.called(12, root, Some("toolu_9"), "Read");
        let marked_end = log.finished(13, root, Some("toolu_9"), "Read", ToolOutcome::Refused);
        let first_end = log.finished(14, root, None, "Read", ToolOutcome::Ok);
        log.finished(16, root, None, "Read", ToolOutcome::Failed);
        log.call_reported(
            17,
            Source::Telemetry,
            root,
            first_end,
            (Some(2048), Some(1)),
        );
        let seen = seen(&log.texts);
        let trace = trace(root.run, &seen, &Named::default()).expect("a trace");
        let track = seen
            .time
            .track(root.session)
            .expect("the session has events");
        for (end, call) in &track.pairs {
            let span = span_of(&trace, Of::Call(call.1));
            assert_eq!(
                (span.start, span.end),
                (call.0, end.0),
                "a call ends at the end that the projection of time pairs with it: call in {FILE}"
            );
        }
        assert_eq!(track.pairs.len(), 3);
        assert_eq!(span_of(&trace, Of::Call(first.1)).end, time(14));
        assert_eq!(span_of(&trace, Of::Call(second.1)).end, time(16));
        let marked_span = span_of(&trace, Of::Call(marked.1));
        assert_eq!(marked_span.end, marked_end.0);
        assert_eq!(text_of(marked_span, key::ERROR_TYPE), Some("refused"));
        assert_eq!(text_of(marked_span, key::TOOL_CALL_ID), Some("toolu_9"));
        let first_span = span_of(&trace, Of::Call(first.1));
        assert_eq!(first_span.name, "execute_tool Read");
        assert_eq!(integer_of(first_span, hive::RESULT_SIZE), Some(2048));
        assert_eq!(text_of(first_span, hive::TOOL_CLASS), Some("read"));
        assert_eq!(first_span.status, Status::Unset);
        assert_eq!(
            span_of(&trace, Of::Call(second.1)).status,
            Status::Error("failed".to_owned())
        );
    }

    #[test]
    fn the_digest_changes_with_any_field_and_only_then() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let request = log.request_of(10, root, ("opus-5.5", tokens(1, 2, 3, 4)), None);
        let trace = traced(&log.texts, root.run).expect("a trace");
        let span = span_of(&trace, Of::Request(request.1)).clone();
        assert_eq!(digest(&span), digest(&span.clone()), "digest in {FILE}");
        let other = SpanId([9; 8]);
        /// A change of one field, by its name.
        type Change = (&'static str, Box<dyn Fn(&mut Span)>);
        let changes: Vec<Change> = vec![
            ("of", Box::new(|span| span.of = Of::Call(Uuid::nil()))),
            ("id", Box::new(move |span| span.id = other)),
            ("parent", Box::new(|span| span.parent = None)),
            ("name", Box::new(|span| span.name.push('x'))),
            ("kind", Box::new(|span| span.kind = SpanKind::Internal)),
            ("start", Box::new(|span| span.start = time(1))),
            ("end", Box::new(|span| span.end = time(99))),
            (
                "a value",
                Box::new(|span| {
                    span.attributes
                        .insert(key::OUTPUT_TOKENS, Value::Integer(3));
                }),
            ),
            (
                "the type of a value",
                Box::new(|span| {
                    span.attributes
                        .insert(key::OUTPUT_TOKENS, Value::Float(2.0));
                }),
            ),
            (
                "a key",
                Box::new(|span| {
                    span.attributes.insert(hive::OPEN, Value::Bool(true));
                }),
            ),
            (
                "a key left out",
                Box::new(|span| {
                    span.attributes.remove(key::OUTPUT_TOKENS);
                }),
            ),
            (
                "status",
                Box::new(|span| span.status = Status::Error("x".to_owned())),
            ),
        ];
        let mut digests = BTreeSet::from([digest(&span)]);
        for (field, change) in changes {
            let mut changed = span.clone();
            change(&mut changed);
            assert_ne!(changed, span);
            assert!(
                digests.insert(digest(&changed)),
                "a change of {field} changes the digest"
            );
        }
        // Two texts that differ only in where one ends and the next begins differ in digest.
        let (mut one, mut two) = (span.clone(), span.clone());
        one.attributes
            .insert(hive::NODE, Value::Text("ab".to_owned()));
        one.attributes
            .insert(hive::HARNESS, Value::Text("c".to_owned()));
        two.attributes
            .insert(hive::NODE, Value::Text("a".to_owned()));
        two.attributes
            .insert(hive::HARNESS, Value::Text("bc".to_owned()));
        assert_ne!(digest(&one), digest(&two));
    }

    /// The parts of a drawn log: for each agent, its parent among those before it, whether it is
    /// hosted in its parent's session, whether its start is in the log, and its sessions, each
    /// with whether its start is in the log and whether it ended; and the steps, each with the
    /// agent of its envelope, its session, its kind and its second.
    type Drawn = (
        Vec<(Option<usize>, bool, bool, Vec<(bool, bool)>)>,
        Vec<(usize, usize, u8, u64)>,
        bool,
    );

    /// Draws the parts of a log of one run.
    fn drawn() -> impl Strategy<Value = Drawn> {
        use proptest::collection::vec;
        let agent = (
            proptest::option::of(0..4_usize),
            any::<bool>(),
            proptest::bool::weighted(0.8),
            vec((proptest::bool::weighted(0.8), any::<bool>()), 0..3),
        );
        (
            vec(agent, 1..5),
            vec((0..8_usize, 0..8_usize, 0..5_u8, 1..400_u64), 0..14),
            any::<bool>(),
        )
    }

    /// The texts of a drawn log, in the order in which it writes them.
    fn texts_of((agents, steps, ended): &Drawn) -> Vec<String> {
        let mut log = Log::new();
        let run = run_id(1);
        log.run(0, run, "drawn");
        let mut places: Vec<Place> = Vec::new();
        let ids: Vec<AgentId> = (0..agents.len())
            .map(|at| agent_id(at as u16 + 1))
            .collect();
        for (at, (parent, hosted, started, sessions)) in agents.iter().enumerate() {
            let parent = parent
                .filter(|parent| *parent < at)
                .map(|parent| ids[parent]);
            let hosting = if *hosted && parent.is_some() {
                Hosting::InSession
            } else {
                Hosting::OwnSession
            };
            if *started {
                log.agent(at as u64, (run, ids[at]), parent, "agent", hosting);
            }
            for (number, (opened, closed)) in sessions.iter().enumerate() {
                let place = Place {
                    run,
                    agent: Some(ids[at]),
                    session: session_id((at * 10 + number) as u16 + 1),
                };
                if *opened && hosting == Hosting::OwnSession {
                    log.session(5 + number as u64 * 50, place);
                }
                if *closed {
                    log.session_ended(300 + number as u64, place, EndCause::Closed {});
                }
                places.push(place);
            }
        }
        if places.is_empty() {
            return log.texts;
        }
        for (agent, session, kind, second) in steps {
            let place = places[session % places.len()].by(ids[agent % ids.len()]);
            match kind {
                0 => {
                    log.request(*second, place, "opus-5.5");
                }
                1 => {
                    log.failed(*second, place, "overloaded_error");
                }
                2 => {
                    log.called(*second, place, None, "Read");
                }
                3 => {
                    log.called(*second, place, None, "Read");
                    log.finished(second + 3, place, None, "Read", ToolOutcome::Ok);
                }
                _ => {
                    let request = log.request(*second, place, "sonnet-5.5");
                    log.request_reported(second + 1, Source::Telemetry, place, request, Some(1));
                }
            }
        }
        if *ended {
            log.run_ended(500, run, RunOutcome::Met);
        }
        log.texts
    }

    /// Every span of a trace but the run's has a parent in the trace, and the run's has none.
    fn parents_exist(trace: &Trace) -> Result<(), String> {
        let ids: BTreeSet<SpanId> = trace.spans.iter().map(|span| span.id).collect();
        if ids.len() != trace.spans.len() {
            return Err("two spans share an id".to_owned());
        }
        for span in &trace.spans {
            match (span.of, span.parent) {
                (Of::Run(_), None) => {}
                (Of::Run(_), Some(_)) => return Err("the run's span has a parent".to_owned()),
                (of, None) => return Err(format!("{of:?} has no parent")),
                (of, Some(parent)) if !ids.contains(&parent) => {
                    return Err(format!("the parent of {of:?} is not in the trace"));
                }
                _ => {}
            }
            if span.end < span.start {
                return Err(format!("{:?} ends before it starts", span.of));
            }
        }
        Ok(())
    }

    /// A property, from `hive_core::strategy::config()`: for any log of one run, with agents whose
    /// starts may be missing, hosted agents, sessions whose starts may be missing, and steps of
    /// any agent in any session, every span of the trace but the run's has a parent that the
    /// trace holds.
    #[test]
    fn in_the_trace_of_any_drawn_log_every_span_but_the_runs_has_its_parent() {
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn(), |drawn| {
                let texts = texts_of(&drawn);
                let trace = traced(&texts, run_id(1)).expect("the run has a trace");
                proptest::prop_assert_eq!(
                    parents_exist(&trace),
                    Ok(()),
                    "parents_exist in {}",
                    FILE
                );
                Ok(())
            })
            .expect("every span but the run's has a parent in the trace");
    }

    /// A property, from `hive_core::strategy::config()`: a drawn log taken in any order of
    /// arrival gives the same trace.
    #[test]
    fn the_trace_is_the_same_for_every_order_of_arrival() {
        let drawn = drawn().prop_flat_map(|drawn| {
            let count = texts_of(&drawn).len();
            (
                Just(drawn),
                Just((0..count).collect::<Vec<usize>>()).prop_shuffle(),
            )
        });
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |(drawn, order)| {
                let texts = texts_of(&drawn);
                let shuffled: Vec<String> = order.iter().map(|at| texts[*at].clone()).collect();
                proptest::prop_assert_eq!(
                    traced(&shuffled, run_id(1)),
                    traced(&texts, run_id(1)),
                    "the trace is a function of the set of events: trace in {}",
                    FILE
                );
                Ok(())
            })
            .expect("the trace is the same for every order of arrival");
    }

    #[test]
    fn the_names_go_out_as_the_person_gave_them() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let mut names = Named::default();
        names
            .projects
            .insert(log.project, "clients/example-shop".to_owned());
        names.nodes.insert(log.node, "workbench".to_owned());
        let trace = trace(root.run, &seen(&log.texts), &names).expect("a trace");
        assert_eq!(
            text_of(span_of(&trace, Of::Run(root.run)), hive::PROJECT_PATH),
            Some("clients/example-shop")
        );
        assert_eq!(
            text_of(span_of(&trace, Of::Session(root.session)), hive::NODE),
            Some("workbench")
        );
        let unnamed = traced(&log.texts, root.run).expect("a trace");
        assert_eq!(
            text_of(span_of(&unnamed, Of::Run(root.run)), hive::PROJECT_PATH),
            None,
            "a name that the daemon does not give is left out"
        );
    }

    /// A replay over every golden log of the kit: each run that the tree shows gives a trace in
    /// which every span but the run's has a parent, and no span ends before it starts.
    #[test]
    fn every_sample_run_gives_a_trace_in_which_each_span_has_its_parent() {
        let mut kinds = BTreeSet::new();
        for (name, texts) in golden_logs() {
            let seen = seen(&texts);
            for run in seen.tree.runs() {
                let trace = trace(run.id, &seen, &Named::default())
                    .unwrap_or_else(|| panic!("a run that the tree of {name} shows has a trace"));
                assert_eq!(parents_exist(&trace), Ok(()), "{name}: trace in {FILE}");
                kinds.extend(trace.spans.iter().map(|span| span.of.tagged().0));
            }
        }
        let all: [&[u8]; 5] = [b"run", b"agent", b"session", b"request", b"call"];
        assert_eq!(
            kinds,
            BTreeSet::from(all),
            "the samples give spans of every kind"
        );
    }
}
