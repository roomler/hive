//! The standing of a log at a checkpoint, by the kit's own reading of its events.
//!
//! A golden log states what every view shows at each checkpoint, and those views are what the
//! projections of the daemon are held to. So nothing of the daemon may write them. This module
//! reads the events of a log up to a place, one by one, and gives the views as the contract of the
//! API defines each field (`hive-api`, `contract/views.rs`). It is written to be read against that
//! file, field by field, and not to be fast: it reads a log of twelve thousand events once for
//! each checkpoint.
//!
//! What a scenario states and no event says comes in as [`Stated`]: the zone, the projects, the
//! accounts and the nodes of its world, the prices, the context windows of the models, and how long
//! a node counts as online after it last reported. The world of the seed log of the mock is
//! [`seed_world`].
//!
//! # How a text is taken
//!
//! A text is read with `ReadEvent::from_text`. A text that is no event stops the standing at its
//! position. An event that this build keeps unread, of a kind that no build knows, changes no view,
//! and nor does a second text under an id already taken: the first text of an id stands. A golden
//! log reflects the text of each id that a store holds (`mock_api/golden.rs`), and on every log of
//! the kit the first text gives the views of that text at every checkpoint, which a test holds. An
//! event may come before the start of what it names, and counts from the moment that start is
//! taken.
//!
//! # Where the contract leaves a choice
//!
//! The contract says what each field means. Where it leaves a choice open, the reading makes the
//! one below, and the seed log of the mock, whose views are written by hand, holds the choices
//! that it shows.
//!
//! | Field | The reading |
//! |---|---|
//! | a day | a day in `UTC`: the reading refuses a world in another zone |
//! | a session's placement | the placement of the last `placement.decided` for it at the level `enforce`, or of a later `session.resumed` that names one. A decision is for the session where the agent of its envelope is the one that the start of the session names, whichever of the two the log holds first; one that names another agent, such as a worker hosted in the session, leaves the session as it was. Otherwise observed, with the harness, the node and the workspace of its start, and the model, the effort and the account of the first `session.reported` that says each |
//! | a session's generation | its place among the sessions of its agent, by their starts. The contract counts an agent's generations as its sessions, so each later session counts as the next generation |
//! | a session's state | `starting` from its start; `running` from a turn's start, a permission's decision, or an answer to its question; `waiting` from a permission's request or a question raised in it, and for as long as another request that names its call or another question is open there: a request closes with the decision or the end of its call, the answer, the expiry or the withdrawal of its item, the end of its agent, or a decision that names no call, and the start and the end of a turn close all of them. A request whose call was over before it makes nothing wait, and so does one that a rule refused at its time and for its agent, unless the shim took that back or an item asks the person for it; `idle` from a turn's end, for the person where the turn finished and for nothing known otherwise. A worker's finished turn waits for nothing known too, by the contract's "waits for the person": the worker hands its work to the agent that started it, and that agent goes on; a compaction leaves the state as it was, since its own time; `ended` from its end; a resume takes the end back, `idle` for nothing known; `lost` where it has not ended and its node is offline, since the node went offline. No event says that an agent waits for its workers, so no session is idle for its workers |
//! | whose process was the last one on a session | Hive's from its launch, or from a resume that Hive recorded with an actor, until a process has ended and a resume of another source came, whichever of the two is first. The first such resume behind that record is the hook of Hive's own process, unless an end stands between. A resume that Hive recorded without an actor says that the process of an end runs on |
//! | since when somebody else is in a session | the first resume of another source that is not the hook of Hive's own process, in a session that Hive launched or went on with. Any end and any resume that Hive recorded take it back |
//! | whether Hive goes on with a session | with each that Hive did not launch and whose placement is observed. A launch stays one whoever takes the session up later |
//! | a session's cache | none until a request writes to the cache, as the contract says. Then the lifetime of the last write, the longest where a request wrote with two; cold a lifetime after the last request that wrote to the cache or read from it; the cold start priced as writing the session's context, as the next row states it, to the cache with that lifetime, by the model of its last request and under the conditions of that request without its uses, at the time of the answer: the contract's "its context written again", which leaves open how the next message is billed, so the reading takes it to run as the last one ran. A compaction leaves the cache as it was, and where it states the context after it, the cold start writes that context |
//! | a session's context | the prompt of its last request, or the context after a later compaction where the compaction says it; the window of that request's model as the world states it; its share rounded down |
//! | a request | `model_request.completed` alone; priced at its own time by the prices of the world, and counted unpriced where they cannot price it; it counts where its session has started, under its own agent where that agent has started and under the agent of its session otherwise |
//! | a cold start | a request that writes to the cache of its session when that cache is cold or was never written |
//! | model time | the duration that the first `model_request.reported` about the request says, or the time since the latest event of its agent in its session before it. The start and the end of a worker are events of the worker in the session that they name, and an end that the import of a transcript wrote, at the result that the parent waited for, is one of its parent too. The end of a worker ends its time: where that is the latest event of the worker before the request, the request takes the time since the latest event of the session after that end, whatever its agent, and nothing where there is none |
//! | the end of a call | the `tool.finished` of its session with the harness's id of the call, or where no id pairs them, the first open call of the same tool |
//! | tool time | the duration that the first `tool.reported` about its end says, or the time from the call to its end; a call that was refused never ran and takes none; a call that has not ended counts to the end of its session or to the time of the answer |
//! | whether the tool time is known | not where no call of the agent that ran has a time, and either the log holds the end of a call that ran and not the call, or its session holds a report of a call and not the end that it is about, or the first thing in a session that says who saw the agent at work is what the import of a transcript wrote: a request of the agent, the start or the end of it as a worker, or the end of a worker of it. The import writes no call. A hook and telemetry see calls, and what Hive, the status line and the stream of a launch write says nothing of them |
//! | a failure of a tool | a call that ended `failed` |
//! | an agent's time | from its start, as the contract counts it: the start of its first session, or for an agent hosted in its parent's session that has no session of its own the time of the first `agent.started` of it in the log; none for an agent of its own session before its first session; to its end, as the contract counts it, or to the time of the answer; waiting is what is left of the total, and none where the parts pass it |
//! | an agent's end | its last `agent.finished`, or for an agent hosted in its parent's session the end of the session that hosts it where that comes first, as the contract counts it: the parent's session that the agent started in is the last of the parent's sessions to start no later than the first `agent.started` of the agent in the log |
//! | a quiet run | a run whose id is derived from a session (`RunId::derived`) that is the first session of a root agent of the run, where every session of every agent of the run that no template started has an end, as a session's end above, which a resume takes back: the last of those ends, and the close the hour of the tree after it (`CLOSE_AFTER_MS` of `hive-store`), the one thing that the reading takes from the daemon's code. The duration of such a run reads to that end, whether a close came or not. A run that holds an end that stands of another outcome than the close, such as a stop, is not quiet: that end is its outcome, and its duration reads to it. A resume takes such an end back, as it does the close. Quiet in the same way is a run that a launch opened by itself: one that a person triggered for one agent, with no parent, step or loop, that no event of the plan family names, and where the first session that Hive launched to continue no other is the first session of a root agent of the run that no template started. A resume takes back the close of such a run and no other end of it, and a plan that comes to it takes the close back too |
//! | tasks | all the tasks but the dropped ones, done of them those whose status is `done`; an agent's are those that it owns |
//! | a cost line | the requests of one session, one agent, one day, one model and one placement, in the order of their first request: the contract's "for each day, model and tier", with every key that a table groups by a fact of the line. A request's placement is the one that its session ran with when the request was taken, so that a later decision or resume leaves it where it ran; its account, as the accounts list it, is the account that an account's spending today counts it under |
//! | the uses of an agent | its tools by class, a tool of no known class last, and then by name. An agent that called no tool has no entry |
//! | a node's last report | the newest event at the node from a source other than Hive that names a session or no run: an event of a run or an agent without a session, such as `agent.finished`, is the record of the tree and no report of the node |
//! | a node's state | online for [`Stated::online_for`] after its last report |
//! | a limit | the newest reading of each window, the windows in the order of their kinds. No burn rate, and so no time when the window is used up: the contract leaves open which readings are recent and how many are enough |
//! | an account | the accounts of the world in their order, then the accounts known only by a fingerprint that no account of the world has, by fingerprint. A fingerprint of an account of the world names that account |

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use hive_api::contract::cost::{CostAmounts, CostLine};
use hive_api::contract::query::Day;
use hive_api::contract::views::{
    AccountView, AgentTime, AgentView, CacheView, ContextView, CostSum, HarnessSeen, IdleFor,
    LimitView, NodeState, NodeView, PlacementView, Progress, ProjectView, RunView, SessionState,
    SessionView, ToolUse, Uses,
};
use hive_core::account::{Account, Limit, LimitWindow, Share};
use hive_core::cost::{
    Billing, BillingFields, CacheLifetime, CacheWrite, Count, Money, PriceTable, PriceTableFields,
    TokenClass, TokenCountFields, TokenCounts, TokenRow,
};
use hive_core::event::placement::{Decided, Level};
use hive_core::event::rule::{self, Asked, By, Done};
use hive_core::event::tool::{ToolClass, ToolOutcome};
use hive_core::event::{Data, Event, EventId, ReadEvent, Source, model_request, session, tool};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::name::{HarnessName, LandscapeName};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{
    Agent, AgentEnd, AgentFields, AgentOutcome, AgentRole, EndCause, Generation, Hosting, Project,
    RotationCause, Run, RunEnd, RunFields, RunOutcome, Session, SessionEnd, SessionFields, Shape,
    Trigger, TurnEndCause, current_session,
};
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};
use serde::Serialize;
use serde_json::value::RawValue;

use super::format::{AgentUses, Views};

/// What a scenario states of its world and no event of its log says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stated {
    /// The zone in which a day is counted. The kit counts a day in `UTC`, and its reading refuses
    /// another zone.
    pub zone: String,
    /// The projects of the tree, as the registry holds them.
    pub projects: Vec<Project>,
    /// The person's accounts, in the account order.
    pub accounts: Vec<Account>,
    /// The nodes, each with the name that the person gave it, the home first.
    pub nodes: Vec<(NodeId, Option<LandscapeName>)>,
    /// The prices of the requests.
    pub prices: PriceTable,
    /// The context window of each model whose window is known.
    pub windows: Vec<(DialSetting, Count)>,
    /// How long a node counts as online after it last reported.
    pub online_for: Duration,
}

/// Why the standing of a log cannot be given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoStanding {
    /// The position of the text that it stopped at.
    pub position: u32,
    /// What is wrong with it.
    pub what: String,
}

impl fmt::Display for NoStanding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "position {}: {}", self.position, self.what)
    }
}

impl std::error::Error for NoStanding {}

/// What the start of a session said.
#[derive(Clone)]
struct Start {
    agent: AgentId,
    at: Timestamp,
    node: NodeId,
    harness: HarnessName,
    workspace: WorkspaceId,
    harness_id: Option<ExternalId>,
}

/// What the log said of a session, whatever came first.
#[derive(Default)]
struct SessionFacts {
    start: Option<Start>,
    rotation: Option<RotationCause>,
    model: Option<DialSetting>,
    effort: Option<DialSetting>,
    account: Option<AccountRef>,
    /// The placements of the enforced decisions in the session and of its resumes, in the order of
    /// the log, each decision with the agent that it is for and a resume with none. The start,
    /// which says which agent is the session's own, may come after them.
    placed: Vec<(Option<AgentId>, Placement)>,
    end: Option<SessionEnd>,
    processes: Processes,
    /// Hive launched it. A later process of somebody else takes nothing of that back.
    launched: bool,
    state: Option<(SessionState, Timestamp, Option<IdleFor>)>,
    waits: Waits,
    /// The calls that were decided or ended. No request of one opens after that.
    calls_over: BTreeSet<ExternalId>,
    /// The last moment at which a request came, as long as nothing else moved the session since.
    asked: Option<Moment>,
    compactions: u64,
    /// The context after the last compaction, with the place of the compaction in the log.
    compacted: Option<(u32, Option<Count>)>,
    /// The times of the events of the session, by the agent of each, with the starts and the ends of
    /// the workers that a harness reported in it, for the time of a request.
    moments: BTreeMap<Option<AgentId>, BTreeSet<Timestamp>>,
    /// The ends of the workers that a harness reported in it, each with whether the import of a
    /// transcript wrote it.
    worker_ends: BTreeSet<(AgentId, Timestamp, bool)>,
    /// Who saw each agent at work: the times at which the import of a transcript read work of it
    /// (`true`), and those of the events of a source that sees calls.
    saw: BTreeMap<Option<AgentId>, BTreeSet<(Timestamp, bool)>>,
    /// The agent of each end of a call that ran whose call the log had not given.
    without_a_call: Vec<Option<AgentId>>,
    /// The ends of its calls, by their events.
    call_ends: BTreeSet<EventId>,
    /// The reports of its calls, each by its agent and the end that it is about.
    call_reports: Vec<(Option<AgentId>, EventId)>,
}

/// The processes of a session, as its starts and its ends tell of them in the order of the log.
#[derive(Default)]
struct Processes {
    /// Hive started the last one that anybody was told to start.
    hive: bool,
    /// Hive started one, and its hook did not say so yet.
    hook_to_come: bool,
    /// Somebody else started one since.
    other: bool,
    /// One ended since.
    ended: bool,
    /// When somebody else started one that is in the session still, as far as the log tells.
    others_since: Option<Timestamp>,
}

impl Processes {
    /// Hive starts one, whose hook says a resume where it goes on with a session.
    fn by_hive(goes_on: bool) -> Self {
        Self {
            hive: true,
            hook_to_come: goes_on,
            ..Self::default()
        }
    }

    /// One is gone, and the log does not say which.
    fn one_ended(&mut self) {
        (self.ended, self.hook_to_come, self.others_since) = (true, false, None);
    }

    /// The process of Hive runs on, and is alone in the session.
    fn hives_runs_on(&mut self) {
        (self.ended, self.others_since) = (false, None);
    }

    /// Another source than Hive says at `at` that one started.
    fn started(&mut self, at: Timestamp) {
        if core::mem::take(&mut self.hook_to_come) {
            return;
        }
        self.other = true;
        if self.hive && self.others_since.is_none() {
            self.others_since = Some(at);
        }
    }

    /// Whether the last one is one of Hive.
    fn last_is_hives(&self) -> bool {
        self.hive && !(self.other && self.ended)
    }
}

/// The requests of one time and what the rules of Hive said of them. The state after them is made anew from the one
/// before them with each word of a rule and each item, since a refusal comes behind its request.
struct Moment {
    at: Timestamp,
    before: Option<(SessionState, Timestamp, Option<IdleFor>)>,
    waits: Waits,
    requests: Vec<(EventId, Option<ExternalId>, Option<AgentId>)>,
    /// The refusals: the agent that asked and the decision.
    refusals: Vec<(Option<AgentId>, rule::Decided)>,
    /// The requests that an item asks the person for.
    raised: BTreeSet<EventId>,
}

impl Moment {
    /// Whether a rule refused what an agent asked, and no shim took that back.
    fn refuses(&self, asker: Option<AgentId>) -> bool {
        let of_it = |(agent, _): &&(Option<AgentId>, rule::Decided)| *agent == asker;
        let is_back = |decided: &rule::Decided| {
            self.refusals.iter().filter(of_it).any(|(_, back)| {
                back.done == Done::Unable
                    && (&back.rule, back.project) == (&decided.rule, decided.project)
            })
        };
        (self.refusals.iter().filter(of_it)).any(|(_, decided)| {
            decided.done != Done::Unable && (decided.by.is_some() || !is_back(decided))
        })
    }
}

impl SessionFacts {
    /// Opens the moment at `at`, where the last one is of an earlier time.
    fn asked_at(&mut self, at: Timestamp) {
        if self.asked.as_ref().is_none_or(|moment| moment.at < at) {
            self.asked = Some(Moment {
                at,
                before: self.state,
                waits: self.waits.clone(),
                requests: Vec::new(),
                refusals: Vec::new(),
                raised: BTreeSet::new(),
            });
        }
    }
}

/// What a session waits for, since it last did something else than wait.
#[derive(Clone, Default)]
struct Waits {
    /// The requests of permissions that name their call: the event of each, the call and the agent that asked.
    requests: Vec<(EventId, ExternalId, Option<AgentId>)>,
    /// Whether a request that names no call is among what it waits for.
    unnamed: bool,
    questions: BTreeSet<NeedsYouId>,
    /// Whether it was let go on while it still waited for something else.
    let_go: bool,
}

impl Waits {
    fn left(&self) -> usize {
        self.requests.len() + self.questions.len()
    }
}

/// A model request that completed.
struct Request {
    id: EventId,
    place: u32,
    at: Timestamp,
    session: SessionId,
    agent: Option<AgentId>,
    model: DialSetting,
    tokens: TokenCounts,
    billing: Billing,
    /// How many placements its session had been given when the request was taken
    /// (`SessionFacts::placed`): it ran with the last of them that is the session's own.
    placed: usize,
}

/// A tool call, with its end once the end is taken.
struct Call {
    session: SessionId,
    agent: Option<AgentId>,
    tool: ExternalId,
    class: Option<ToolClass>,
    harness_id: Option<ExternalId>,
    at: Timestamp,
    end: Option<(EventId, Timestamp, ToolOutcome)>,
}

/// A placement that the router decided.
struct Decision {
    event: EventId,
    at: Timestamp,
    session: SessionId,
    agent: Option<AgentId>,
    decided: Decided,
}

/// What the log said of a task, whatever the order of its lines: its run, as its earliest
/// `task.created` says, or its earliest `task.updated` where no creation came, and its owner and
/// its status, as its latest `task.updated` says, or the owner of its creation and `todo` where
/// no change came. Each event of a task is earlier or later by its time and then its id, as the
/// projection of tasks orders them (`hive_store::projections::tasks`), so that a change counts
/// against the creation whatever its time, and two changes that a log holds in another order than
/// their times leave the task as the later of them does.
struct TaskFacts {
    run: Option<((Timestamp, EventId), bool, Option<RunId>)>,
    owner: Option<AgentId>,
    status: TaskStatus,
    changed: Option<(Timestamp, EventId)>,
}

impl Default for TaskFacts {
    /// A task of which the log has said nothing yet: in no run, owned by nobody, `todo`.
    fn default() -> Self {
        Self {
            run: None,
            owner: None,
            status: TaskStatus::Todo,
            changed: None,
        }
    }
}

impl TaskFacts {
    /// The run of the task, where the log names one.
    fn run(&self) -> Option<RunId> {
        self.run.and_then(|(_, _, run)| run)
    }

    /// Takes the run of an event of the task, a creation where `made`, where it is the earliest
    /// creation, or the earliest change of a task with no creation.
    fn take_run(&mut self, order: (Timestamp, EventId), made: bool, run: Option<RunId>) {
        let earlier = self.run.is_none_or(|(had, by_creation, _)| {
            (made && !by_creation) || (made == by_creation && order < had)
        });
        if earlier {
            self.run = Some((order, made, run));
        }
    }
}

/// The reader of a log's standing.
pub struct Standing {
    stated: Stated,
    taken: u32,
    ids: BTreeSet<EventId>,
    runs: BTreeMap<RunId, RunFields>,
    run_ends: BTreeMap<RunId, RunEnd>,
    /// The first session that Hive launched in each run to continue no other, by the times of the launches.
    begun: BTreeMap<RunId, (Timestamp, SessionId)>,
    /// The runs that an event of the plan family names.
    planned: BTreeSet<RunId>,
    agents: BTreeMap<AgentId, AgentFields>,
    /// The time of the first `agent.started` of each agent in the log.
    agent_starts: BTreeMap<AgentId, Timestamp>,
    agent_ends: BTreeMap<AgentId, AgentEnd>,
    sessions: BTreeMap<SessionId, SessionFacts>,
    requests: Vec<Request>,
    request_durations: BTreeMap<EventId, Duration>,
    calls: Vec<Call>,
    call_durations: BTreeMap<EventId, Duration>,
    decisions: Vec<Decision>,
    /// The newest reading of each window of each account, by the account as the accounts list it.
    limits: BTreeMap<(String, LimitWindow), (Limit, Timestamp)>,
    /// The accounts known only by a fingerprint, by the fingerprint as JSON.
    fingerprints: BTreeMap<String, AccountRef>,
    seen: BTreeMap<NodeId, Timestamp>,
    tasks: BTreeMap<TaskId, TaskFacts>,
    /// The session that each question or item of a permission asks in, with the request of the permission.
    items: BTreeMap<NeedsYouId, (SessionId, Option<EventId>)>,
}

/// A value as JSON, the key by which the reading compares references and sorts by text.
fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("a value of hive-core is written as JSON")
}

/// The time from one moment to another, and none where the second is not later.
fn between(from: Timestamp, to: Timestamp) -> Duration {
    to.since(from).unwrap_or(Duration::ZERO)
}

fn plus(one: Duration, other: Duration) -> Duration {
    one.checked_add(other)
        .expect("a duration of a golden log stays within the bounds of a duration")
}

fn less(one: Duration, other: Duration) -> Duration {
    Duration::from_millis(one.as_millis().saturating_sub(other.as_millis()))
        .expect("a difference of two durations is a duration")
}

fn later(at: Timestamp, by: Duration) -> Timestamp {
    at.checked_add(by)
        .expect("a time of a golden log stays within the bounds of a time")
}

/// How long a run that Hive opened around a session started by hand stays quiet before it closes:
/// the hour of the tree, the one value of the daemon's code that the reading takes.
fn close_after() -> Duration {
    Duration::from_millis(hive_store::projections::tree::CLOSE_AFTER_MS)
        .expect("the hour of the tree is a duration")
}

fn count(n: u64) -> Count {
    Count::new(n).expect("a count of a golden log stays within the bounds of a count")
}

fn add(one: CostSum, other: CostSum) -> CostSum {
    one.checked_add(other)
        .expect("a sum of a golden log stays within the bounds of money")
}

fn add_tokens(one: &TokenCounts, other: &TokenCounts) -> TokenCounts {
    one.checked_add(other)
        .expect("a sum of tokens of a golden log stays within the bounds of a count")
}

/// The day of a time, in `UTC`.
fn day(at: Timestamp) -> Day {
    let text = at.to_string();
    text[..10]
        .parse()
        .expect("a time is written with its day first")
}

/// The placement that a session runs with after the first `taken` placements that decisions and
/// resumes gave in it: the last of a resume or of a decision for the agent of its start. A decision
/// for another agent is that of a worker hosted in the session, or of an agent that the log does
/// not know, and says nothing of the session. Where none is left, the placement observed.
fn runs_with(start: &Start, facts: &SessionFacts, taken: usize) -> Placement {
    facts
        .placed
        .iter()
        .take(taken)
        .rev()
        .find(|(decided_for, _)| decided_for.is_none_or(|agent| agent == start.agent))
        .map_or_else(
            || observed(start, facts),
            |(_, placement)| placement.clone(),
        )
}

/// The placement that a session runs with where no enforced decision and no resume gave it one:
/// the harness, the node and the workspace of its start, and the model, the effort and the account
/// of the first `session.reported` that says each.
fn observed(start: &Start, facts: &SessionFacts) -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: start.harness.clone(),
        node: start.node,
        workspace: start.workspace,
        model: facts.model.clone(),
        effort: facts.effort.clone(),
        account: facts.account.clone(),
    })
    .expect("an observed placement keeps every rule of a placement")
}

/// The model, the account and the tier of a placement, whichever its kind.
fn model_of(placement: &Placement) -> (Option<&DialSetting>, Option<&AccountRef>) {
    match &**placement {
        PlacementFields::Chosen { model, account, .. } => (Some(model), account.as_ref()),
        PlacementFields::Observed { model, account, .. } => (model.as_ref(), account.as_ref()),
    }
}

impl Standing {
    /// The standing of an empty log in this world.
    pub fn new(stated: Stated) -> Self {
        Self {
            stated,
            taken: 0,
            ids: BTreeSet::new(),
            runs: BTreeMap::new(),
            run_ends: BTreeMap::new(),
            begun: BTreeMap::new(),
            planned: BTreeSet::new(),
            agents: BTreeMap::new(),
            agent_starts: BTreeMap::new(),
            agent_ends: BTreeMap::new(),
            sessions: BTreeMap::new(),
            requests: Vec::new(),
            request_durations: BTreeMap::new(),
            calls: Vec::new(),
            call_durations: BTreeMap::new(),
            decisions: Vec::new(),
            limits: BTreeMap::new(),
            fingerprints: BTreeMap::new(),
            seen: BTreeMap::new(),
            tasks: BTreeMap::new(),
            items: BTreeMap::new(),
        }
    }

    /// Takes the next stored text of the log.
    pub fn take(&mut self, text: &str) -> Result<(), NoStanding> {
        self.taken += 1;
        let position = self.taken;
        let refuse = |what: String| NoStanding { position, what };
        if self.stated.zone != "UTC" {
            return Err(refuse(format!(
                "the kit counts a day in UTC, and the world is in the zone {}",
                self.stated.zone
            )));
        }
        let raw = RawValue::from_string(text.to_owned())
            .map_err(|why| refuse(format!("the text is no JSON: {why}")))?;
        let event = match ReadEvent::from_text(raw) {
            Ok(ReadEvent::Read(event)) => event,
            Ok(ReadEvent::Unread(_)) => return Ok(()),
            Err(_) => return Err(refuse("the text does not read as an event".to_owned())),
        };
        if !self.ids.insert(event.id) {
            return Ok(());
        }
        if event.source != Source::Hive && (event.session.is_some() || event.run.is_none()) {
            let seen = self.seen.entry(event.node).or_insert(event.at);
            *seen = (*seen).max(event.at);
        }
        self.apply(&event, position).map_err(refuse)?;
        self.happened(&event);
        Ok(())
    }

    /// Takes the time of an event in its session, and what it says of who saw its agent at work. The
    /// start and the end of a worker name their session in their data alone.
    fn happened(&mut self, event: &Event) {
        let worker = match &event.data {
            Data::AgentStarted(data) => data.worker.as_ref(),
            Data::AgentFinished(data) => data.worker.as_ref(),
            _ => None,
        };
        let Some(session) = (event.session).or(worker.map(|worker| worker.session)) else {
            return;
        };
        let facts = self.sessions.entry(session).or_default();
        (facts.moments.entry(event.agent).or_default()).insert(event.at);
        let imported = event.source == Source::TranscriptImport;
        let at_work = matches!(
            event.data,
            Data::ModelRequestCompleted(_) | Data::AgentStarted(_) | Data::AgentFinished(_)
        );
        let sees_no_call = imported
            || matches!(
                event.source,
                Source::Hive | Source::StatusLine | Source::LaunchStream
            );
        if !sees_no_call || (imported && at_work) {
            (facts.saw.entry(event.agent).or_default()).insert((event.at, imported));
        }
        if let (Data::AgentFinished(_), Some(worker)) = (&event.data, event.agent) {
            facts.worker_ends.insert((worker, event.at, imported));
        }
    }

    /// The account as the accounts list it, or why the world has no such account.
    fn listed(&self, reference: &AccountRef) -> Result<AccountRef, String> {
        match reference {
            AccountRef::Listed { account } => {
                if self
                    .stated
                    .accounts
                    .iter()
                    .any(|known| known.id == *account)
                {
                    Ok(reference.clone())
                } else {
                    Err(format!(
                        "the account {account} is not an account of the world"
                    ))
                }
            }
            AccountRef::Fingerprint { fingerprint } => Ok(self
                .stated
                .accounts
                .iter()
                .find(|known| known.fingerprint.as_ref() == Some(fingerprint))
                .map_or_else(
                    || reference.clone(),
                    |known| AccountRef::Listed { account: known.id },
                )),
        }
    }

    /// Holds an account that an event names to the world, and keeps one known only by its
    /// fingerprint.
    fn account_named(&mut self, reference: Option<&AccountRef>) -> Result<(), String> {
        let Some(reference) = reference else {
            return Ok(());
        };
        let listed = self.listed(reference)?;
        if let AccountRef::Fingerprint { fingerprint } = &listed {
            self.fingerprints.insert(json(fingerprint), listed.clone());
        }
        Ok(())
    }

    /// Moves a session to a state, unless it has ended.
    fn moved(&mut self, event: &Event, state: SessionState, idle_for: Option<IdleFor>) {
        let Some(session) = event.session else {
            return;
        };
        let facts = self.sessions.entry(session).or_default();
        if facts.end.is_none() {
            facts.asked = None;
            facts.state = Some((state, event.at, idle_for));
            if state != SessionState::Waiting {
                facts.waits = Waits::default();
            }
        }
    }

    /// Closes in a session what `closes` takes out of what it waits for. The session goes on where nothing is
    /// left, and where it is `let_go` now or was while something was left, or else where this closed the
    /// last of it and no request without a call is left beside it.
    fn closed(
        &mut self,
        event: &Event,
        session: Option<SessionId>,
        let_go: Option<bool>,
        closes: impl FnOnce(&mut Waits),
    ) {
        let Some(facts) = session.and_then(|session| self.sessions.get_mut(&session)) else {
            return;
        };
        facts.asked = None;
        let before = facts.waits.left();
        closes(&mut facts.waits);
        let left = facts.waits.left();
        if let_go.unwrap_or(left < before && !facts.waits.unnamed) {
            facts.waits.let_go = true;
        }
        let is_waiting = facts
            .state
            .is_some_and(|(state, _, _)| state == SessionState::Waiting);
        if !is_waiting {
            facts.waits = Waits::default();
        } else if left == 0 && facts.waits.let_go {
            facts.state = Some((SessionState::Running, event.at, None));
            facts.waits = Waits::default();
        }
    }

    /// Takes a request, a word of a rule or an item of the moment at which its session was asked last, and makes
    /// the state after that moment anew.
    fn asked(&mut self, session: SessionId, at: Timestamp, takes: impl FnOnce(&mut Moment)) {
        let facts = self.sessions.entry(session).or_default();
        let Some(moment) = facts.asked.as_mut().filter(|moment| moment.at == at) else {
            return;
        };
        takes(moment);
        facts.state = moment.before;
        facts.waits = moment.waits.clone();
        for (request, call, agent) in &moment.requests {
            if moment.refuses(*agent) && !moment.raised.contains(request) {
                continue;
            }
            facts.state = Some((SessionState::Waiting, at, None));
            match call {
                Some(call) => (facts.waits.requests).push((*request, call.clone(), *agent)),
                None => facts.waits.unnamed = true,
            }
        }
    }

    /// The decision or the end of the call `call` in the session of an event.
    fn call_over(&mut self, event: &Event, call: Option<&ExternalId>, let_go: Option<bool>) {
        if let (Some(session), Some(call)) = (event.session, call) {
            let facts = self.sessions.entry(session).or_default();
            facts.calls_over.insert(call.clone());
        }
        self.closed(event, event.session, let_go, |waits| {
            waits
                .requests
                .retain(|(_, asked, _)| call.is_some_and(|call| asked != call));
        });
    }

    fn apply(&mut self, event: &Event, place: u32) -> Result<(), String> {
        let at = event.at;
        let missing = |what: &str| format!("the event {} names no {what}", event.data.name());
        match &event.data {
            Data::RunStarted(data) => {
                let run = event.run.ok_or_else(|| missing("run"))?;
                let started_by = event.actor.clone().ok_or_else(|| missing("actor"))?;
                if !self
                    .stated
                    .projects
                    .iter()
                    .any(|project| project.id == data.project)
                {
                    return Err(format!(
                        "the project {} of the run {run} is not a project of the world",
                        data.project
                    ));
                }
                self.runs.entry(run).or_insert_with(|| RunFields {
                    id: run,
                    project: data.project,
                    name: data.name.clone(),
                    trigger: data.trigger,
                    parent: data.parent,
                    step: data.step.clone(),
                    r#loop: data.r#loop,
                    started_by,
                    owner: data.owner,
                    shape: data.shape.clone(),
                    ticket: data.ticket.clone(),
                    started_at: at,
                    end: None,
                });
            }
            Data::RunEnded(data) => {
                let run = event.run.ok_or_else(|| missing("run"))?;
                self.run_ends.insert(
                    run,
                    RunEnd {
                        at,
                        outcome: data.outcome,
                    },
                );
            }
            Data::AgentStarted(data) => {
                let agent = event.agent.ok_or_else(|| missing("agent"))?;
                let run = event.run.ok_or_else(|| missing("run"))?;
                self.agent_starts.entry(agent).or_insert(at);
                self.agents.entry(agent).or_insert_with(|| AgentFields {
                    id: agent,
                    run,
                    parent: data.parent,
                    step: data.step.clone(),
                    template: data.template.clone(),
                    name: data.name.clone(),
                    role: data.role.clone(),
                    hosting: data.hosting,
                    end: None,
                });
            }
            Data::AgentFinished(data) => {
                let agent = event.agent.ok_or_else(|| missing("agent"))?;
                // The end of a worker names its session in its data alone.
                let session = data.worker.as_ref().map(|worker| worker.session);
                self.closed(event, session, None, |waits| {
                    waits.requests.retain(|(_, _, asked)| *asked != Some(agent));
                });
                self.agent_ends.insert(
                    agent,
                    AgentEnd {
                        at,
                        outcome: data.outcome,
                    },
                );
            }
            Data::SessionStarted(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let agent = event.agent.ok_or_else(|| missing("agent"))?;
                let facts = self.sessions.entry(session).or_default();
                if facts.start.is_none() {
                    facts.start = Some(Start {
                        agent,
                        at,
                        node: event.node,
                        harness: data.harness.clone(),
                        workspace: data.workspace,
                        harness_id: data.harness_id.clone(),
                    });
                }
                if facts.state.is_none() {
                    facts.state = Some((SessionState::Starting, at, None));
                }
            }
            Data::SessionLaunched(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let facts = self.sessions.entry(session).or_default();
                facts.processes = Processes::by_hive(false);
                facts.launched = true;
                if facts.rotation.is_none() {
                    facts.rotation = data.rotation;
                }
                if let (Some(run), None) = (event.run, data.continues) {
                    let first = self.begun.entry(run).or_insert((at, session));
                    if at < first.0 {
                        *first = (at, session);
                    }
                }
            }
            Data::SessionReported(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let session::ReportOn::Started {
                    model,
                    effort,
                    account,
                    ..
                } = &data.on;
                self.account_named(account.as_ref())?;
                let facts = self.sessions.entry(session).or_default();
                if facts.model.is_none() {
                    facts.model.clone_from(model);
                }
                if facts.effort.is_none() {
                    facts.effort.clone_from(effort);
                }
                if facts.account.is_none() {
                    facts.account.clone_from(account);
                }
            }
            Data::SessionEnded(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let facts = self.sessions.entry(session).or_default();
                facts.end = Some(SessionEnd {
                    at,
                    cause: data.cause,
                });
                facts.processes.one_ended();
                facts.state = Some((SessionState::Ended, at, None));
                facts.asked = None;
                facts.waits = Waits::default();
            }
            Data::SessionCompacted(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let facts = self.sessions.entry(session).or_default();
                facts.compactions += 1;
                facts.compacted = Some((place, data.context_after));
                if let Some((state, _, idle_for)) = facts.state {
                    facts.state = Some((state, at, idle_for));
                    facts.asked = None;
                }
            }
            Data::SessionResumed(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                if let Some(placement) = &data.placement {
                    self.account_named(model_of(placement).1)?;
                }
                let facts = self.sessions.entry(session).or_default();
                facts.end = None;
                match (&event.source, &event.actor) {
                    (Source::Hive, Some(_)) => facts.processes = Processes::by_hive(true),
                    (Source::Hive, None) => facts.processes.hives_runs_on(),
                    _ => facts.processes.started(at),
                }
                facts.state = Some((SessionState::Idle, at, Some(IdleFor::Unknown)));
                facts.asked = None;
                facts.waits = Waits::default();
                if let Some(placement) = &data.placement {
                    facts.placed.push((None, placement.clone()));
                }
                if let Some(agent) = event.agent {
                    self.agent_ends.remove(&agent);
                    let by_template = self
                        .agents
                        .get(&agent)
                        .is_some_and(|fields| fields.template.is_some());
                    if let (Some(run), false) = (event.run, by_template) {
                        let closed = (self.run_ends.get(&run))
                            .is_some_and(|end| end.outcome == RunOutcome::Closed);
                        if closed || self.launched_alone(run).is_none() {
                            self.run_ends.remove(&run);
                        }
                    }
                }
            }
            Data::TurnStarted(_) => self.moved(event, SessionState::Running, None),
            Data::TurnEnded(data) => {
                // A worker's session waits for nothing known instead: the reading says so where
                // it gives the view of the session.
                let idle_for = match data.cause {
                    TurnEndCause::Finished {} => IdleFor::Person,
                    TurnEndCause::Interrupted {} | TurnEndCause::SessionEnded {} => {
                        IdleFor::Unknown
                    }
                };
                self.moved(event, SessionState::Idle, Some(idle_for));
            }
            Data::PermissionRequested(data) => {
                let Some(session) = event.session else {
                    return Ok(());
                };
                let facts = self.sessions.entry(session).or_default();
                let call = data.harness_id.clone();
                let is_over = (call.as_ref()).is_some_and(|call| facts.calls_over.contains(call));
                if facts.end.is_some() || is_over {
                    return Ok(());
                }
                // The reading takes a request as it comes, an earlier one too.
                facts.asked = facts.asked.take().filter(|moment| moment.at == at);
                facts.asked_at(at);
                self.asked(session, at, |moment| {
                    moment.requests.push((event.id, call, event.agent));
                });
            }
            Data::RuleDecided(data) => {
                let speaks = data.done != Done::Unable || data.by == Some(By::Shim);
                let of_a_request = data.point.as_str() == "permission.before_ask";
                if let (Some(session), true) = (
                    event.session,
                    of_a_request && data.asked == Asked::Deny && speaks,
                ) {
                    // A refusal can stand before another request of its time.
                    if data.done != Done::Unable {
                        self.sessions.entry(session).or_default().asked_at(at);
                    }
                    self.asked(session, at, |moment| {
                        moment.refusals.push((event.agent, data.clone()));
                    });
                }
            }
            Data::PermissionDecided(data) => {
                self.call_over(event, data.harness_id.as_ref(), Some(true));
            }
            Data::NeedsYouRaised(item) => match (&item.kind, event.session) {
                (NeedsYouKind::Question {}, Some(session)) => {
                    self.items.insert(item.id, (session, None));
                    self.moved(event, SessionState::Waiting, None);
                    let facts = self.sessions.entry(session).or_default();
                    facts.waits.questions.insert(item.id);
                }
                (NeedsYouKind::Permission { request }, Some(session)) => {
                    self.items.insert(item.id, (session, Some(*request)));
                    let asked = self
                        .sessions
                        .get(&session)
                        .and_then(|facts| facts.asked.as_ref());
                    if let Some(at) = asked.map(|moment| moment.at) {
                        self.asked(session, at, |moment| {
                            moment.raised.insert(*request);
                        });
                    }
                }
                _ => {}
            },
            Data::NeedsYouAnswered(data) => self.answered(event, data.item, true),
            Data::NeedsYouExpired(data) => self.answered(event, data.item, true),
            Data::NeedsYouWithdrawn(data) => self.answered(event, data.item, false),
            Data::PlacementDecided(decided) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let agent = event.agent.ok_or_else(|| missing("agent"))?;
                self.account_named(decided.placement.account.as_ref())?;
                if decided.level == Level::Enforce {
                    let placement = decided
                        .placement
                        .placement()
                        .map_err(|why| format!("the chosen placement breaks a rule: {why}"))?;
                    let facts = self.sessions.entry(session).or_default();
                    facts.placed.push((Some(agent), placement));
                }
                self.decisions.push(Decision {
                    event: event.id,
                    at,
                    session,
                    agent: event.agent,
                    decided: decided.clone(),
                });
            }
            Data::ModelRequestCompleted(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let facts = self.sessions.get(&session);
                let placed = facts.map_or(0, |facts| facts.placed.len());
                self.requests.push(Request {
                    id: event.id,
                    place,
                    at,
                    session,
                    agent: event.agent,
                    model: data.model.clone(),
                    tokens: data.tokens.clone(),
                    billing: data.billing.clone(),
                    placed,
                });
            }
            Data::ModelRequestReported(data) => {
                if let model_request::ReportOn::Completed {
                    duration: Some(duration),
                    ..
                } = &data.on
                {
                    self.request_durations
                        .entry(data.about)
                        .or_insert(*duration);
                }
            }
            Data::ToolCalled(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                self.calls.push(Call {
                    session,
                    agent: event.agent,
                    tool: data.tool.clone(),
                    class: data.class.clone(),
                    harness_id: data.harness_id.clone(),
                    at,
                    end: None,
                });
            }
            Data::ToolFinished(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                if data.harness_id.is_some() {
                    self.call_over(event, data.harness_id.as_ref(), None);
                }
                let facts = self.sessions.entry(session).or_default();
                facts.call_ends.insert(event.id);
                let open = |call: &&Call| call.session == session && call.end.is_none();
                let by_id = data.harness_id.as_ref().and_then(|id| {
                    self.calls
                        .iter()
                        .position(|call| open(&call) && call.harness_id.as_ref() == Some(id))
                });
                let by_tool = || {
                    self.calls.iter().position(|call| {
                        open(&call)
                            && call.tool == data.tool
                            && (data.harness_id.is_none() || call.harness_id.is_none())
                    })
                };
                if let Some(call) = by_id.or_else(by_tool) {
                    self.calls[call].end = Some((event.id, at, data.outcome));
                } else if data.outcome != ToolOutcome::Refused {
                    let facts = self.sessions.entry(session).or_default();
                    facts.without_a_call.push(event.agent);
                }
            }
            Data::ToolReported(data) => {
                let session = event.session.ok_or_else(|| missing("session"))?;
                let facts = self.sessions.entry(session).or_default();
                facts.call_reports.push((event.agent, data.about));
                let tool::ReportOn::Finished {
                    duration: Some(duration),
                    ..
                } = &data.on
                else {
                    return Ok(());
                };
                self.call_durations.entry(data.about).or_insert(*duration);
            }
            Data::AccountLimitObserved(limit) => {
                self.account_named(Some(&limit.account))?;
                let key = (json(&self.listed(&limit.account)?), limit.window.clone());
                let newer = self
                    .limits
                    .get(&key)
                    .is_none_or(|(_, read_at)| *read_at <= at);
                if newer {
                    self.limits.insert(key, (limit.clone(), at));
                }
            }
            Data::TaskCreated(data) => {
                let task = self.tasks.entry(data.id).or_default();
                let earliest = task
                    .run
                    .is_none_or(|(had, by_creation, _)| !by_creation || (at, event.id) < had);
                task.take_run((at, event.id), true, event.run);
                if earliest && task.changed.is_none() {
                    task.owner = data.owner;
                }
            }
            Data::TaskUpdated(data) => {
                let task = self.tasks.entry(data.task).or_default();
                task.take_run((at, event.id), false, event.run);
                if task.changed.is_none_or(|had| had < (at, event.id)) {
                    task.changed = Some((at, event.id));
                    task.status = data.status;
                    task.owner = data.owner;
                }
            }
            Data::PlanMatched(_)
            | Data::PlanChecked(_)
            | Data::PlanQuestionAsked(_)
            | Data::PlanQuestionAnswered(_)
            | Data::PlanApproved(_)
            | Data::PlanRejected(_) => {
                if let Some(run) = event.run {
                    let closed = (self.run_ends.get(&run))
                        .is_some_and(|end| end.outcome == RunOutcome::Closed);
                    if closed && self.launched_alone(run).is_some() {
                        self.run_ends.remove(&run);
                    }
                    self.planned.insert(run);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The first session of a run that a person's launch opened for one agent, by the row of a quiet run,
    /// whether or not the run got a plan. `None` for every other run.
    fn launched_alone(&self, run: RunId) -> Option<SessionId> {
        let fields = self.runs.get(&run)?;
        let (_, session) = *self.begun.get(&run)?;
        let alone = fields.trigger == Trigger::Person
            && fields.shape == Some(Shape::OneAgent {})
            && fields.parent.is_none()
            && fields.step.is_none()
            && fields.r#loop.is_none();
        alone.then_some(session)
    }

    /// An answer to a question, or its expiry, lets the session that waits for it go on, and its withdrawal
    /// closes it. The answer to a permission closes its request and says nothing of whether the session has it,
    /// which the decision of the harness says.
    fn answered(&mut self, event: &Event, item: NeedsYouId, answers: bool) {
        let Some(&(session, request)) = self.items.get(&item) else {
            return;
        };
        let let_go = answers.then_some(request.is_none());
        self.closed(event, Some(session), let_go, |waits| {
            waits.questions.remove(&item);
            waits
                .requests
                .retain(|(asked, _, _)| Some(*asked) != request);
        });
    }

    /// What every view shows after the texts taken so far, at this time.
    pub fn views(&self, at: Timestamp) -> Views {
        Reading::new(self, at).views()
    }
}

/// One request as the views count it: where it counts, the placement that it ran with, what it
/// cost and whether it was a cold start.
struct Counted<'a> {
    request: &'a Request,
    agent: AgentId,
    run: RunId,
    project: ProjectId,
    placement: Placement,
    cost: CostSum,
    cold: bool,
}

/// The cache of a session after its requests.
#[derive(Clone, Copy)]
struct Cache {
    lifetime: CacheLifetime,
    cold_at: Timestamp,
}

/// The views at one time, worked out from what the standing took.
struct Reading<'a> {
    standing: &'a Standing,
    at: Timestamp,
    /// The sessions that have started and whose agent and run have started, by id.
    sessions: BTreeMap<SessionId, Session>,
    counted: Vec<Counted<'a>>,
    caches: BTreeMap<SessionId, Cache>,
    paths: BTreeMap<ProjectId, String>,
}

impl<'a> Reading<'a> {
    fn new(standing: &'a Standing, at: Timestamp) -> Self {
        let mut reading = Self {
            standing,
            at,
            sessions: BTreeMap::new(),
            counted: Vec::new(),
            caches: BTreeMap::new(),
            paths: BTreeMap::new(),
        };
        reading.sessions = reading.session_records();
        reading.count_requests();
        reading.paths = reading
            .projects()
            .into_iter()
            .map(|view| (view.project.id, view.path))
            .collect();
        reading
    }

    fn views(&self) -> Views {
        let sessions = self.session_views();
        let agents = self.agent_views();
        Views {
            projects: self.projects(),
            runs: self.run_views(&agents, &sessions),
            placements: self.placement_views(),
            accounts: self.account_views(),
            nodes: self.node_views(),
            cost_lines: self.cost_lines(),
            uses: self.uses(&agents),
            agents,
            sessions,
        }
    }

    /// The run of an agent that has started, where its run has started too.
    fn run_of(&self, agent: AgentId) -> Option<&RunFields> {
        let fields = self.standing.agents.get(&agent)?;
        self.standing.runs.get(&fields.run)
    }

    /// The agent that an event of a session counts under: the agent of its envelope where that
    /// agent has started, as an agent inside the session of another does, and the agent of the
    /// session otherwise.
    fn counts_under(&self, agent: Option<AgentId>, session: &Session) -> AgentId {
        agent
            .filter(|agent| self.run_of(*agent).is_some())
            .unwrap_or(session.agent)
    }

    /// The agent that a call counts under, or `None` where its session does not count.
    fn call_counts_under(&self, call: &Call) -> Option<AgentId> {
        let session = self.sessions.get(&call.session)?;
        Some(self.counts_under(call.agent, session))
    }

    /// The record of each session that counts: started, with its agent and its run started.
    fn session_records(&self) -> BTreeMap<SessionId, Session> {
        let standing = self.standing;
        let mut of_agent: BTreeMap<AgentId, Vec<(Timestamp, SessionId)>> = BTreeMap::new();
        for (id, facts) in &standing.sessions {
            if let Some(start) = facts
                .start
                .as_ref()
                .filter(|start| self.run_of(start.agent).is_some())
            {
                of_agent
                    .entry(start.agent)
                    .or_default()
                    .push((start.at, *id));
            }
        }
        let mut records = BTreeMap::new();
        for sessions in of_agent.values_mut() {
            sessions.sort();
            for (place, (_, id)) in sessions.iter().enumerate() {
                let facts = &standing.sessions[id];
                let Some(start) = facts.start.clone() else {
                    continue;
                };
                let generation = u32::try_from(place + 1)
                    .ok()
                    .and_then(Generation::new)
                    .expect("an agent has fewer than 2^32 sessions");
                let placement = runs_with(&start, facts, facts.placed.len());
                let record = Session::new(SessionFields {
                    id: *id,
                    agent: start.agent,
                    generation,
                    rotation: facts.rotation,
                    placement,
                    harness_id: start.harness_id,
                    started_at: start.at,
                    end: facts.end.clone(),
                })
                .unwrap_or_else(|why| panic!("the session {id} breaks a rule of a session: {why}"));
                records.insert(*id, record);
            }
        }
        records
    }

    /// The price of tokens of a model at a time, unpriced where the prices cannot price them.
    fn price(
        &self,
        model: &DialSetting,
        at: Timestamp,
        tokens: &TokenCounts,
        billing: &Billing,
    ) -> CostSum {
        match self.standing.stated.prices.cost(model, at, tokens, billing) {
            Ok(money) => CostSum {
                money,
                unpriced: Count::ZERO,
            },
            Err(_) => CostSum {
                money: hive_core::cost::Money::ZERO,
                unpriced: count(1),
            },
        }
    }

    /// Counts each request whose session counts, in the order of the log, with its cost and
    /// whether it was a cold start, and leaves the cache of each session after them.
    fn count_requests(&mut self) {
        let standing = self.standing;
        let mut caches: BTreeMap<SessionId, Cache> = BTreeMap::new();
        let mut counted = Vec::new();
        for request in &standing.requests {
            let Some(session) = self.sessions.get(&request.session) else {
                continue;
            };
            let agent = self.counts_under(request.agent, session);
            let Some(run) = self.run_of(agent) else {
                continue;
            };
            let cache = caches.get(&request.session).copied();
            let mut cold = false;
            if let Some(write) = request.tokens.cache_write.last() {
                cold = cache.is_none_or(|cache| request.at >= cache.cold_at);
                caches.insert(
                    request.session,
                    Cache {
                        lifetime: write.lifetime,
                        cold_at: later(request.at, write.lifetime.duration()),
                    },
                );
            } else if let Some(cache) = cache.filter(|_| request.tokens.cache_read.get() > 0) {
                caches.insert(
                    request.session,
                    Cache {
                        cold_at: later(request.at, cache.lifetime.duration()),
                        ..cache
                    },
                );
            }
            // The placement that the request ran with: a later decision or resume changes the
            // placement of the session from then on, and leaves this request where it ran.
            let facts = &standing.sessions[&request.session];
            let start = facts
                .start
                .as_ref()
                .expect("a session that counts has started");
            let placement = runs_with(start, facts, request.placed);
            counted.push(Counted {
                request,
                agent,
                run: run.id,
                project: run.project,
                placement,
                cost: self.price(
                    &request.model,
                    request.at,
                    &request.tokens,
                    &request.billing,
                ),
                cold,
            });
        }
        self.caches = caches;
        self.counted = counted;
    }

    /// What a group of counted requests consumed.
    fn amounts<'b>(&self, requests: impl Iterator<Item = &'b Counted<'b>>) -> CostAmounts
    where
        'a: 'b,
    {
        let mut amounts = CostAmounts::default();
        for counted in requests {
            amounts.cost = add(amounts.cost, counted.cost);
            amounts.requests = amounts
                .requests
                .checked_add(count(1))
                .expect("a count of requests stays within its bounds");
            amounts.tokens = add_tokens(&amounts.tokens, &counted.request.tokens);
            if counted.cold {
                amounts.cold_starts = amounts
                    .cold_starts
                    .checked_add(count(1))
                    .expect("a count of cold starts stays within its bounds");
                amounts.cold_start_cost = add(amounts.cold_start_cost, counted.cost);
            }
        }
        amounts
    }

    /// The model time of a request.
    fn model_time(&self, request: &Request) -> Duration {
        self.standing
            .request_durations
            .get(&request.id)
            .copied()
            .unwrap_or_else(|| {
                self.asked_since(request)
                    .map_or(Duration::ZERO, |since| between(since, request.at))
            })
    }

    /// Since when a request that no source timed ran: the latest event of its agent in its session
    /// before it, or where that is the end of the agent, the latest event of the session after it.
    fn asked_since(&self, request: &Request) -> Option<Timestamp> {
        let facts = self.standing.sessions.get(&request.session)?;
        let latest = |times: &BTreeSet<Timestamp>| times.range(..request.at).next_back().copied();
        let returned = Self::returned(self.standing, facts)
            .filter(|(parent, at)| Some(*parent) == request.agent && *at < request.at)
            .map(|(_, at)| at)
            .max();
        let own = facts.moments.get(&request.agent).and_then(latest);
        let last = own.max(returned)?;
        let ended = (facts.worker_ends.iter())
            .any(|(worker, at, _)| Some(*worker) == request.agent && *at == last);
        if !ended {
            return Some(last);
        }
        let of_any = facts.moments.values().filter_map(latest).max();
        of_any.filter(|woken| *woken > last)
    }

    /// The ends of workers that the import wrote in a session, each at the result that the parent of the
    /// worker waited for, by that parent.
    fn returned<'b>(
        standing: &'b Standing,
        facts: &'b SessionFacts,
    ) -> impl Iterator<Item = (AgentId, Timestamp)> + 'b {
        (facts.worker_ends.iter())
            .filter(|(_, _, imported)| *imported)
            .filter_map(|(worker, at, _)| Some((standing.agents.get(worker)?.parent?, *at)))
    }

    /// Whether the time inside the tool calls of an agent is known, by the row of the module doc.
    fn knows_the_tools(&self, agent: AgentId) -> bool {
        let standing = self.standing;
        let refused = |call: &Call| matches!(call.end, Some((_, _, ToolOutcome::Refused)));
        let timed = (standing.calls.iter())
            .any(|call| !refused(call) && self.call_counts_under(call) == Some(agent));
        timed
            || !(self.sessions.iter()).any(|(id, session)| {
                let facts = &standing.sessions[id];
                let mine = |of: Option<AgentId>| self.counts_under(of, session) == agent;
                let saw = (facts.saw.iter())
                    .filter(|(of, _)| mine(**of))
                    .filter_map(|(_, saw)| saw.first().copied());
                let returned = Self::returned(standing, facts)
                    .filter(|(parent, _)| mine(Some(*parent)))
                    .map(|(_, at)| (at, true));
                let first = saw.chain(returned).min();
                facts.without_a_call.iter().any(|of| mine(*of))
                    || (facts.call_reports.iter())
                        .any(|(of, end)| mine(*of) && !facts.call_ends.contains(end))
                    || first.is_some_and(|(_, imported)| imported)
            })
    }

    /// The time inside a tool call.
    fn tool_time(&self, call: &Call) -> Duration {
        match call.end {
            Some((_, _, ToolOutcome::Refused)) => Duration::ZERO,
            Some((end, at, _)) => self
                .standing
                .call_durations
                .get(&end)
                .copied()
                .unwrap_or_else(|| between(call.at, at)),
            None => {
                let until = self
                    .sessions
                    .get(&call.session)
                    .and_then(|session| session.end.as_ref())
                    .map_or(self.at, |end| end.at.min(self.at));
                between(call.at, until)
            }
        }
    }

    /// The projects in the order of the tree, a parent before its children and siblings by name,
    /// each with its path.
    fn projects(&self) -> Vec<ProjectView> {
        let projects = &self.standing.stated.projects;
        let children = |parent: Option<ProjectId>| {
            let mut list: Vec<&Project> = projects
                .iter()
                .filter(|project| project.parent == parent)
                .collect();
            list.sort_by(|one, other| {
                (one.name.as_str(), one.id).cmp(&(other.name.as_str(), other.id))
            });
            list
        };
        let mut views = Vec::new();
        let mut stack: Vec<(&Project, String)> = children(None)
            .into_iter()
            .rev()
            .map(|project| (project, project.name.as_str().to_owned()))
            .collect();
        while let Some((project, path)) = stack.pop() {
            for child in children(Some(project.id)).into_iter().rev() {
                stack.push((child, format!("{path}/{}", child.name.as_str())));
            }
            views.push(ProjectView {
                project: project.clone(),
                path,
            });
        }
        views
    }

    /// The state of each node at the time of the answer: when it last reported and whether it is
    /// online.
    fn node_state(&self, node: NodeId) -> (Option<Timestamp>, NodeState) {
        let seen = self.standing.seen.get(&node).copied();
        let online =
            seen.is_some_and(|seen| later(seen, self.standing.stated.online_for) >= self.at);
        (
            seen,
            if online {
                NodeState::Online
            } else {
                NodeState::Offline
            },
        )
    }

    fn session_views(&self) -> Vec<SessionView> {
        let standing = self.standing;
        let mut views = Vec::new();
        for (id, record) in &self.sessions {
            let facts = &standing.sessions[id];
            let run = self
                .run_of(record.agent)
                .expect("a session counts where its run has started");
            let (mut state, mut since, mut idle_for) =
                facts
                    .state
                    .unwrap_or((SessionState::Starting, record.started_at, None));
            // A worker's finished turn hands its work to the agent that started it, which goes
            // on with it: the session waits for that agent, which no value of the contract names,
            // and not for the person. Its agent may start after the end of the turn in the log,
            // so the reading asks here, where every agent taken so far is known.
            let worker = standing
                .agents
                .get(&record.agent)
                .is_some_and(|fields| fields.parent.is_some());
            if worker && idle_for == Some(IdleFor::Person) {
                idle_for = Some(IdleFor::Unknown);
            }
            if record.end.is_none() {
                let (seen, node_state) = self.node_state(record.placement.node());
                if node_state == NodeState::Offline {
                    state = SessionState::Lost;
                    since = seen.map_or(record.started_at, |seen| {
                        later(seen, standing.stated.online_for)
                    });
                    idle_for = None;
                }
            }
            let mine: Vec<&Counted<'_>> = self
                .counted
                .iter()
                .filter(|counted| counted.request.session == *id)
                .collect();
            let amounts = self.amounts(mine.iter().copied());
            let last = mine.last().map(|counted| counted.request);
            // The context of the session: the prompt of its last request, or the context after a
            // later compaction where the compaction states it. The view of the context shows it,
            // and the cold start writes it to the cache again.
            let context_tokens = last.map(|request| {
                facts
                    .compacted
                    .filter(|(place, _)| *place > request.place)
                    .and_then(|(_, after)| after)
                    .unwrap_or_else(|| {
                        count(
                            u64::try_from(request.tokens.prompt())
                                .expect("a prompt of a golden log is a count"),
                        )
                    })
            });
            let cache = self.caches.get(id).map(|cache| {
                let cold_start = match (
                    last,
                    context_tokens.and_then(|tokens| Count::<1>::new(tokens.get()).ok()),
                ) {
                    (Some(request), Some(tokens)) => {
                        let written = TokenCounts::new(TokenCountFields {
                            cache_write: vec![CacheWrite {
                                lifetime: cache.lifetime,
                                tokens,
                            }],
                            ..TokenCountFields::default()
                        })
                        .expect("one write to the cache is a count of tokens");
                        // The next message runs as the last one ran: under its conditions, such
                        // as its speed, and without its uses, such as a web search, which were
                        // its own and no part of writing the context again.
                        let billing = Billing::new(BillingFields {
                            conditions: request.billing.conditions.clone(),
                            uses: Vec::new(),
                        })
                        .expect("the conditions of a billing keep its rules without its uses");
                        self.price(&request.model, self.at, &written, &billing)
                    }
                    _ => CostSum::default(),
                };
                CacheView {
                    warm: self.at < cache.cold_at,
                    lifetime: cache.lifetime.duration(),
                    cold_at: cache.cold_at,
                    cold_start,
                }
            });
            let context = last.zip(context_tokens).map(|(request, tokens)| {
                let window = standing
                    .stated
                    .windows
                    .iter()
                    .find(|(model, _)| *model == request.model)
                    .map(|(_, window)| *window);
                let share = window.filter(|window| window.get() > 0).map(|window| {
                    let parts = (u128::from(tokens.get()) * 1_000_000 / u128::from(window.get()))
                        .min(1_000_000);
                    Share::per_million(u32::try_from(parts).expect("a share is at most a million"))
                        .expect("a share is at most a million parts")
                });
                ContextView {
                    tokens,
                    window,
                    share,
                }
            });
            views.push(SessionView {
                session: record.clone(),
                run: run.id,
                project: run.project,
                state,
                since,
                idle_for: if state == SessionState::Idle {
                    idle_for
                } else {
                    None
                },
                cache,
                context,
                compactions: count(facts.compactions),
                cost: amounts.cost,
                requests: amounts.requests,
                tokens: amounts.tokens,
                run_by_hive: facts.processes.last_is_hives(),
                taken_since: facts.processes.others_since,
                goes_on_in_hive: !facts.launched && record.placement.reason().is_none(),
            });
        }
        views.sort_by(|one, other| {
            (other.session.started_at, other.session.id)
                .cmp(&(one.session.started_at, one.session.id))
        });
        views
    }

    /// The tasks among `tasks` as a card counts them, or `None` where there are none.
    fn progress<'b>(tasks: impl Iterator<Item = &'b TaskFacts>) -> Option<Progress> {
        let mut progress: Option<Progress> = None;
        for task in tasks {
            let entry = progress.get_or_insert(Progress { done: 0, of: 0 });
            if task.status != TaskStatus::Dropped {
                entry.of += 1;
            }
            if task.status == TaskStatus::Done {
                entry.done += 1;
            }
        }
        progress
    }

    /// The session that hosts an agent hosted in its parent's session, as the contract finds it
    /// (`AgentView`): the session of its parent that it started in, which is the last of the
    /// parent's sessions to start no later than the agent's first `agent.started`, or the
    /// parent's first session where none did. Where the parent has no session of its own and is
    /// itself hosted in its own parent's session, the session is found the same way among the
    /// sessions of that parent, and so on up.
    fn host(&self, agent: AgentId) -> Option<&Session> {
        let standing = self.standing;
        let at = *standing.agent_starts.get(&agent)?;
        let mut hosted = standing.agents.get(&agent)?;
        // A ring of agents that name each other as parents hosts nothing.
        for _ in 0..standing.agents.len() {
            if hosted.hosting != Hosting::InSession {
                return None;
            }
            let parent = hosted.parent?;
            hosted = standing.agents.get(&parent)?;
            let mut sessions: Vec<&Session> = self
                .sessions
                .values()
                .filter(|session| session.agent == parent)
                .collect();
            sessions.sort_by_key(|session| (session.started_at, session.id));
            if let Some(first) = sessions.first().copied() {
                let live = sessions
                    .iter()
                    .rev()
                    .find(|session| session.started_at <= at)
                    .copied();
                return Some(live.unwrap_or(first));
            }
        }
        None
    }

    /// The end of an agent, as the contract counts it (`AgentView`): its own end, or for an agent
    /// hosted in its parent's session the end of the session that hosts it, where that session
    /// ended earlier or the agent has no end of its own, `stopped` where the session was stopped
    /// and `closed` otherwise. Of two ends at one time, the agent's own stands.
    fn end_of(&self, agent: AgentId) -> Option<AgentEnd> {
        let own = self.standing.agent_ends.get(&agent).cloned();
        let hosting = self.host(agent).and_then(|session| session.end.as_ref());
        match (own, hosting) {
            (Some(own), Some(hosting)) if own.at <= hosting.at => Some(own),
            (own, None) => own,
            (_, Some(hosting)) => Some(AgentEnd {
                at: hosting.at,
                outcome: match hosting.cause {
                    EndCause::Stopped {} => AgentOutcome::Stopped,
                    _ => AgentOutcome::Closed,
                },
            }),
        }
    }

    fn agent_views(&self) -> Vec<AgentView> {
        let standing = self.standing;
        let mut views = Vec::new();
        for (id, fields) in &standing.agents {
            let Some(run) = self.run_of(*id) else {
                continue;
            };
            let end = self.end_of(*id);
            let sessions: Vec<Session> = self
                .sessions
                .values()
                .filter(|session| session.agent == *id)
                .cloned()
                .collect();
            // An agent hosted in its parent's session that has no session of its own starts with
            // its agent.started, as the contract counts it.
            let started_at = sessions
                .iter()
                .map(|session| session.started_at)
                .min()
                .or_else(|| {
                    (fields.hosting == Hosting::InSession)
                        .then(|| standing.agent_starts.get(id).copied())
                        .flatten()
                });
            let mine: Vec<&Counted<'_>> = self
                .counted
                .iter()
                .filter(|counted| counted.agent == *id)
                .collect();
            let amounts = self.amounts(mine.iter().copied());
            let time = match started_at {
                None => AgentTime {
                    total: Duration::ZERO,
                    model: Duration::ZERO,
                    tools: Duration::ZERO,
                    tools_unknown: false,
                    waiting: Duration::ZERO,
                },
                Some(started_at) => {
                    let until = end.as_ref().map_or(self.at, |end| end.at);
                    let total = between(started_at, until);
                    let model = mine.iter().fold(Duration::ZERO, |sum, counted| {
                        plus(sum, self.model_time(counted.request))
                    });
                    let tools = standing
                        .calls
                        .iter()
                        .filter(|call| self.call_counts_under(call) == Some(*id))
                        .fold(Duration::ZERO, |sum, call| plus(sum, self.tool_time(call)));
                    AgentTime {
                        total,
                        model,
                        tools,
                        tools_unknown: !self.knows_the_tools(*id),
                        waiting: less(total, plus(model, tools)),
                    }
                }
            };
            let agent = Agent::new(AgentFields {
                end,
                ..fields.clone()
            })
            .unwrap_or_else(|why| panic!("the agent {id} breaks a rule of an agent: {why}"));
            views.push(AgentView {
                agent,
                project: run.project,
                started_at,
                current: current_session(&sessions).map(|session| session.id),
                generations: u32::try_from(sessions.len()).expect("fewer than 2^32 sessions"),
                time,
                cost: amounts.cost,
                requests: amounts.requests,
                tokens: amounts.tokens,
                tasks: Self::progress(
                    standing
                        .tasks
                        .values()
                        .filter(|task| task.owner == Some(*id)),
                ),
            });
        }
        views.sort_by(|one, other| {
            (one.started_at.is_none(), one.started_at, one.agent.id).cmp(&(
                other.started_at.is_none(),
                other.started_at,
                other.agent.id,
            ))
        });
        views
    }

    /// Where a run that Hive opened around a session started by hand has gone quiet, as the
    /// contract counts `RunView::quiet_since`: the last end over the sessions of every agent of the
    /// run that no template started, where each of them has ended. The run is one whose id is
    /// derived from a session that is the first session of a root agent of the run, or one that a
    /// launch opened by itself, by the first session that Hive launched in it. `None` for every
    /// other run, while a session of the run has no end, and while the run holds an end that
    /// stands of another outcome than the close, such as a stop: no close of the hour comes to it,
    /// and that end is its outcome. A resume takes such an end back, as it does the close.
    fn quiet_since(&self, run: RunId) -> Option<Timestamp> {
        let agent_of = |session: &Session| {
            self.standing
                .agents
                .get(&session.agent)
                .filter(|agent| agent.run == run)
        };
        let standing = self.standing;
        let launched = (standing.launched_alone(run)).filter(|_| !standing.planned.contains(&run));
        let opened = self.sessions.values().any(|session| {
            let by_hand = RunId::derived(session.id) == run;
            (by_hand || launched == Some(session.id))
                && session.generation == Generation::FIRST
                && agent_of(session)
                    .is_some_and(|agent| agent.parent.is_none() && agent.template.is_none())
        });
        let stopped = self
            .standing
            .run_ends
            .get(&run)
            .is_some_and(|end| end.outcome != RunOutcome::Closed);
        if !opened || stopped {
            return None;
        }
        let ends: Option<Vec<Timestamp>> = self
            .sessions
            .values()
            .filter(|session| agent_of(session).is_some_and(|agent| agent.template.is_none()))
            .map(|session| session.end.as_ref().map(|end| end.at))
            .collect();
        ends?.into_iter().max()
    }

    fn run_views(&self, agents: &[AgentView], sessions: &[SessionView]) -> Vec<RunView> {
        let standing = self.standing;
        let mut views = Vec::new();
        for (id, fields) in &standing.runs {
            let end = standing.run_ends.get(id).cloned();
            let quiet_since = self.quiet_since(*id);
            let until = quiet_since.unwrap_or_else(|| end.as_ref().map_or(self.at, |end| end.at));
            let mine: Vec<&AgentView> =
                agents.iter().filter(|view| view.agent.run == *id).collect();
            let amounts = self.amounts(self.counted.iter().filter(|counted| counted.run == *id));
            let run = Run::new(RunFields {
                end,
                ..fields.clone()
            })
            .unwrap_or_else(|why| panic!("the run {id} breaks a rule of a run: {why}"));
            views.push(RunView {
                project_path: self.paths.get(&fields.project).cloned().unwrap_or_default(),
                duration: between(fields.started_at, until),
                agent_time: mine
                    .iter()
                    .fold(Duration::ZERO, |sum, view| plus(sum, view.time.total)),
                cost: amounts.cost,
                requests: amounts.requests,
                agents: u32::try_from(mine.len()).expect("fewer than 2^32 agents"),
                needs_you: u32::try_from(
                    sessions
                        .iter()
                        .filter(|view| view.run == *id && view.needs_you())
                        .count(),
                )
                .expect("fewer than 2^32 sessions"),
                tasks: Self::progress(
                    standing
                        .tasks
                        .values()
                        .filter(|task| task.run() == Some(*id)),
                ),
                quiet_since,
                closes_at: quiet_since.map(|since| later(since, close_after())),
                run,
            });
        }
        views.sort_by(|one, other| {
            (other.run.started_at, other.run.id).cmp(&(one.run.started_at, one.run.id))
        });
        views
    }

    fn placement_views(&self) -> Vec<PlacementView> {
        let mut views = Vec::new();
        for decision in &self.standing.decisions {
            let Some(agent) = decision.agent else {
                continue;
            };
            let Some(run) = self.run_of(agent) else {
                continue;
            };
            views.push(PlacementView {
                event: decision.event,
                at: decision.at,
                session: decision.session,
                agent,
                run: run.id,
                project: run.project,
                decided: decision.decided.clone(),
                runs_with: self
                    .sessions
                    .get(&decision.session)
                    .map(|session| session.placement.clone()),
            });
        }
        views.sort_by_key(|view| std::cmp::Reverse((view.at, view.event)));
        views
    }

    /// The account of a placement, as the accounts list it.
    fn account_of(&self, placement: &Placement) -> Option<AccountRef> {
        model_of(placement)
            .1
            .and_then(|reference| self.standing.listed(reference).ok())
    }

    fn account_views(&self) -> Vec<AccountView> {
        let standing = self.standing;
        let today = day(self.at);
        let listed = standing
            .stated
            .accounts
            .iter()
            .enumerate()
            .map(|(place, account)| {
                (
                    AccountRef::Listed {
                        account: account.id,
                    },
                    Some(account.clone()),
                    Some(u32::try_from(place + 1).expect("fewer than 2^32 accounts")),
                )
            });
        let known = standing
            .fingerprints
            .values()
            .map(|reference| (reference.clone(), None, None));
        listed
            .chain(known)
            .map(|(reference, account, order)| {
                let key = json(&reference);
                let limits = standing
                    .limits
                    .iter()
                    .filter(|((account, _), _)| *account == key)
                    .map(|(_, (limit, read_at))| LimitView {
                        limit: limit.clone(),
                        read_at: *read_at,
                        used_now: limit.used_at(self.at),
                        burn_per_hour: None,
                        used_up_at: None,
                    })
                    .collect();
                let live_sessions = self
                    .sessions
                    .values()
                    .filter(|session| {
                        session.end.is_none()
                            && self.account_of(&session.placement).as_ref() == Some(&reference)
                    })
                    .count();
                // A request is spent on the account of the placement that it ran with.
                let spent = self.counted.iter().filter(|counted| {
                    day(counted.request.at) == today
                        && self.account_of(&counted.placement).as_ref() == Some(&reference)
                });
                AccountView {
                    today: self.amounts(spent).cost,
                    reference,
                    account,
                    order,
                    limits,
                    live_sessions: u32::try_from(live_sessions).expect("fewer than 2^32 sessions"),
                    narrowed_today: None,
                    state: None,
                    last: None,
                }
            })
            .collect()
    }

    fn node_views(&self) -> Vec<NodeView> {
        let standing = self.standing;
        let mut nodes: Vec<(NodeId, Option<LandscapeName>, bool)> = standing
            .stated
            .nodes
            .iter()
            .enumerate()
            .map(|(place, (node, name))| (*node, name.clone(), place == 0))
            .collect();
        let mut unnamed: BTreeSet<NodeId> = standing.seen.keys().copied().collect();
        unnamed.extend(
            self.sessions
                .values()
                .map(|session| session.placement.node()),
        );
        unnamed.retain(|node| !nodes.iter().any(|(known, _, _)| known == node));
        nodes.extend(unnamed.into_iter().map(|node| (node, None, false)));
        nodes.sort_by(|one, other| {
            let key = |(node, name, home): &(NodeId, Option<LandscapeName>, bool)| {
                (
                    !*home,
                    name.is_none(),
                    name.as_ref().map(|name| name.as_str().to_owned()),
                    *node,
                )
            };
            key(one).cmp(&key(other))
        });
        nodes
            .into_iter()
            .map(|(node, name, home)| {
                let (seen_at, state) = self.node_state(node);
                let on_node: Vec<&Session> = self
                    .sessions
                    .values()
                    .filter(|session| session.placement.node() == node)
                    .collect();
                let mut harnesses: Vec<HarnessName> = on_node
                    .iter()
                    .map(|session| session.placement.harness().clone())
                    .collect();
                harnesses.sort_by(|one, other| one.as_str().cmp(other.as_str()));
                harnesses.dedup();
                NodeView {
                    node,
                    name,
                    home,
                    state,
                    seen_at,
                    live_sessions: u32::try_from(
                        on_node
                            .iter()
                            .filter(|session| session.end.is_none())
                            .count(),
                    )
                    .expect("fewer than 2^32 sessions"),
                    narrowed_sessions: None,
                    harnesses: harnesses
                        .into_iter()
                        .map(|harness| HarnessSeen {
                            harness,
                            version: None,
                        })
                        .collect(),
                }
            })
            .collect()
    }

    fn cost_lines(&self) -> Vec<CostLine> {
        let standing = self.standing;
        let mut keys: Vec<(SessionId, AgentId, String, String, String)> = Vec::new();
        let mut groups: Vec<Vec<&Counted<'_>>> = Vec::new();
        for counted in &self.counted {
            // Every key that a table groups by is a fact of the line, so the requests that ran
            // with two placements of one session, as before and after a change of account, make
            // two lines.
            let key = (
                counted.request.session,
                counted.agent,
                day(counted.request.at).as_str().to_owned(),
                counted.request.model.as_str().to_owned(),
                json(&counted.placement),
            );
            match keys.iter().position(|known| *known == key) {
                Some(place) => groups[place].push(counted),
                None => {
                    keys.push(key);
                    groups.push(vec![counted]);
                }
            }
        }
        groups
            .into_iter()
            .map(|group| {
                let first = group[0];
                let placement = &first.placement;
                let tier = match &**placement {
                    PlacementFields::Chosen { tier, .. } => Some(*tier),
                    PlacementFields::Observed { .. } => None,
                };
                let role =
                    standing
                        .agents
                        .get(&first.agent)
                        .and_then(|fields| match &fields.role {
                            Some(AgentRole::Role { role }) => Some(role.clone()),
                            _ => None,
                        });
                CostLine {
                    project: first.project,
                    run: first.run,
                    agent: first.agent,
                    session: first.request.session,
                    tier,
                    role,
                    account: self.account_of(placement),
                    node: placement.node(),
                    harness: placement.harness().clone(),
                    model: Some(first.request.model.clone()),
                    day: day(first.request.at),
                    last_at: group
                        .iter()
                        .map(|counted| counted.request.at)
                        .max()
                        .unwrap_or(first.request.at),
                    amounts: self.amounts(group.iter().copied()),
                }
            })
            .collect()
    }

    fn uses(&self, agents: &[AgentView]) -> Vec<AgentUses> {
        let mut uses = Vec::new();
        for view in agents {
            let mut tools: Vec<ToolUse> = Vec::new();
            for call in self
                .standing
                .calls
                .iter()
                .filter(|call| self.call_counts_under(call) == Some(view.agent.id))
            {
                let failed = matches!(call.end, Some((_, _, ToolOutcome::Failed)));
                let time = self.tool_time(call);
                match tools
                    .iter_mut()
                    .find(|tool| tool.tool == call.tool && tool.class == call.class)
                {
                    Some(tool) => {
                        tool.calls = tool.calls.checked_add(count(1)).expect("a count of calls");
                        if failed {
                            tool.failures = tool
                                .failures
                                .checked_add(count(1))
                                .expect("a count of calls");
                        }
                        tool.time = plus(tool.time, time);
                    }
                    None => tools.push(ToolUse {
                        tool: call.tool.clone(),
                        class: call.class.clone(),
                        calls: count(1),
                        failures: count(u64::from(failed)),
                        time,
                    }),
                }
            }
            if tools.is_empty() {
                continue;
            }
            tools.sort_by(|one, other| {
                (one.class.is_none(), &one.class, one.tool.as_str()).cmp(&(
                    other.class.is_none(),
                    &other.class,
                    other.tool.as_str(),
                ))
            });
            uses.push(AgentUses {
                agent: view.agent.id,
                uses: Uses { tools },
            });
        }
        uses
    }
}

/// The two models of the seed log that a price covers, as the seed log names them.
const PRICED: [&str; 2] = ["claude-opus-4-5", "claude-sonnet-4-5"];

/// The world of the seed log of the mock (`mock_api::seed`), in which its views were made: its
/// zone; the projects, the accounts and the nodes that its views state before its first event,
/// which no event says; the prices and the context windows that give the money and the contexts of
/// its views; and how long a node counts as online after it last reported, as on the bench
/// ([`crate::runner::bench`]).
///
/// The views of each checkpoint of the seed are the standing of its log in this world. The log
/// states the model and the account of each session in a report of the source of its start right
/// after the start, as the views show them, so the log alone gives the views. A test of this module
/// holds it so.
pub fn seed_world() -> Stated {
    let views = crate::mock_api::seed::views();
    let empty = &views.checkpoints[0];
    assert_eq!(
        empty.after, 0,
        "the first checkpoint of the seed log is before its events"
    );
    Stated {
        zone: views.installation.zone.clone(),
        projects: empty
            .views
            .projects
            .iter()
            .map(|view| view.project.clone())
            .collect(),
        accounts: empty
            .views
            .accounts
            .iter()
            .filter_map(|view| view.account.clone())
            .collect(),
        nodes: empty
            .views
            .nodes
            .iter()
            .map(|view| (view.node, view.name.clone()))
            .collect(),
        prices: seed_prices(empty.at),
        windows: PRICED
            .iter()
            .map(|model| (priced(model), count(200_000)))
            .collect(),
        online_for: Duration::from_millis(crate::runner::bench::ONLINE_MS)
            .expect("the time that a node counts as online is a duration"),
    }
}

/// A model of [`PRICED`] as a setting of the dial.
fn priced(model: &str) -> DialSetting {
    DialSetting::from_reported(model).expect("a model of the seed log is a setting of the dial")
}

/// The prices that give the money of the seed log's views. Its views state the cost of each
/// request and of each cold start, chosen by hand: no price list gives both with round prices, so
/// the rows are fitted to them, each a whole number of micro-dollars per million tokens. A write to
/// the cache of the seed log lives an hour.
fn seed_prices(from: Timestamp) -> PriceTable {
    let hour = Duration::from_millis(3_600_000).expect("an hour is a duration");
    let lifetime = CacheLifetime::new(hour).expect("an hour is a lifetime of a cache");
    let row = |model: &str, class: TokenClass, per_million: u64| TokenRow {
        model: priced(model),
        class,
        conditions: Vec::new(),
        prompt_above: None,
        from,
        per_million: Money::from_micros(per_million).expect("a price of the seed log"),
    };
    let [opus, sonnet] = PRICED;
    PriceTable::new(PriceTableFields {
        as_of: from,
        neutral: Vec::new(),
        tokens: vec![
            row(opus, TokenClass::Input {}, 15_000_000),
            row(opus, TokenClass::Output {}, 164_385_245),
            row(opus, TokenClass::CacheWrite { lifetime }, 24_590_164),
            row(sonnet, TokenClass::Input {}, 3_000_000),
            row(sonnet, TokenClass::Output {}, 87_815_220),
            row(sonnet, TokenClass::CacheWrite { lifetime }, 8_695_652),
        ],
        uses: Vec::new(),
    })
    .expect("the prices of the seed log")
}

#[cfg(test)]
mod tests {
    use hive_core::event::{EventFields, KindName, ReportKey};

    use super::*;
    use crate::golden::format::{Checkpoint, GoldenLog};
    use crate::mock_api::seed;

    fn seed_log() -> GoldenLog {
        GoldenLog::of_texts(&seed::events_text(), &seed::views_text())
            .unwrap_or_else(|why| panic!("the seed log reads: {why}"))
    }

    fn dial(model: &str) -> DialSetting {
        DialSetting::from_reported(model).expect("a model of the test")
    }

    /// How many starts of a session in the seed log the next text follows with a report of the
    /// same source about that start, which states a model and an account.
    fn reported_after_starts(log: &GoldenLog) -> usize {
        let events: Vec<Option<Event>> = log
            .texts
            .iter()
            .map(|text| {
                let raw =
                    RawValue::from_string(text.clone()).expect("a text of the seed log is JSON");
                match ReadEvent::from_text(raw) {
                    Ok(ReadEvent::Read(event)) => Some(*event),
                    _ => None,
                }
            })
            .collect();
        events
            .windows(2)
            .filter(|pair| {
                let [Some(start), Some(report)] = pair else {
                    return false;
                };
                let Data::SessionReported(reported) = &report.data else {
                    return false;
                };
                matches!(start.data, Data::SessionStarted(_))
                    && reported.about == start.id
                    && report.source == start.source
                    && matches!(
                        &reported.on,
                        session::ReportOn::Started {
                            model: Some(_),
                            account: Some(_),
                            ..
                        }
                    )
            })
            .count()
    }

    #[test]
    fn the_standing_of_the_seed_log_is_its_views_at_every_checkpoint() {
        let log = seed_log();
        let world = seed_world();
        let reported = reported_after_starts(&log);
        assert_eq!(
            reported, 5,
            "the seed log states the model and the account of each of its five sessions in a session.reported right after its start, which mock_api/seed.rs builds"
        );
        for checkpoint in &log.views.checkpoints {
            let after = checkpoint.after;
            let mut standing = Standing::new(world.clone());
            for text in log.texts.iter().take(after as usize) {
                standing
                    .take(text)
                    .unwrap_or_else(|why| panic!("after {after}: {why}"));
            }
            let views = standing.views(checkpoint.at);
            let held = &checkpoint.views;
            assert_eq!(day(checkpoint.at), checkpoint.today, "after {after}");
            assert_eq!(views.projects, held.projects, "the projects after {after}");
            assert_eq!(views.runs, held.runs, "the runs after {after}");
            assert_eq!(views.agents, held.agents, "the agents after {after}");
            assert_eq!(views.sessions, held.sessions, "the sessions after {after}");
            assert_eq!(
                views.placements, held.placements,
                "the placements after {after}"
            );
            assert_eq!(views.accounts, held.accounts, "the accounts after {after}");
            assert_eq!(views.nodes, held.nodes, "the nodes after {after}");
            assert_eq!(
                views.cost_lines, held.cost_lines,
                "the cost lines after {after}"
            );
            assert_eq!(views.uses, held.uses, "the uses after {after}");
        }
    }

    /// The world of a log of the kit at a checkpoint, as its views state it and the bench states
    /// it ([`crate::runner::bench`]): the projects of the checkpoint, the accounts and the nodes of
    /// the first checkpoint, the kit's prices and windows, and the time that the bench counts a node
    /// as online.
    fn kit_world(log: &GoldenLog, checkpoint: &Checkpoint) -> Stated {
        use crate::runner::bench::{MODELS, prices};
        let first = &log.views.checkpoints[0];
        Stated {
            zone: log.views.installation.zone.clone(),
            projects: checkpoint
                .views
                .projects
                .iter()
                .map(|view| view.project.clone())
                .collect(),
            accounts: first
                .views
                .accounts
                .iter()
                .filter_map(|view| view.account.clone())
                .collect(),
            nodes: first
                .views
                .nodes
                .iter()
                .map(|view| (view.node, view.name.clone()))
                .collect(),
            prices: prices(Timestamp::MIN),
            windows: MODELS
                .iter()
                .map(|model| (dial(model.name), count(model.window)))
                .collect(),
            online_for: Duration::from_millis(crate::runner::bench::ONLINE_MS)
                .expect("the time that a node counts as online is a duration"),
        }
    }

    /// The lines of a log, as the reading takes them, and as a store holds them: of each id, the
    /// text that the store in memory of the store's contract holds after it took those lines in
    /// their order, at the place of the first line of the id.
    fn as_read_and_as_held(lines: &[String]) -> (Vec<String>, Vec<String>) {
        use hive_core::clock::Draw;
        use hive_core::id::RANDOM_BYTES;
        use hive_store::contract::{MemoryStore, Reader, Store, StoreId, Writer};
        let mut store =
            MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [3; RANDOM_BYTES])));
        store.append(lines.to_vec()).expect("the store appends");
        let reader = store.reader();
        let mut ids = BTreeSet::new();
        let held = lines
            .iter()
            .filter_map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a line is JSON");
                let id = hive_core::event::Stated::of(&raw)
                    .expect("a line states its id")
                    .id;
                ids.insert(id).then(|| {
                    let stored = reader.get(id).expect("the store reads");
                    let stored = stored.expect("the store holds each id of its lines");
                    stored.text.get().to_owned()
                })
            })
            .collect();
        (lines.to_vec(), held)
    }

    /// The reading that writes the views of a golden log takes the first text of each id. Where it
    /// took the text that a store holds of each id in its place, it would give the same views, at
    /// every checkpoint of every log of the kit and of the seed log of the mock, and these are the
    /// views of the log. So the views of the format, which reflect the text that a store holds,
    /// cannot part from the views that the bench writes without this test failing.
    #[test]
    fn the_first_text_of_each_id_gives_the_views_of_the_text_that_a_store_holds() {
        let mut logs: Vec<(String, GoldenLog)> = vec![("the seed log".to_owned(), seed_log())];
        let mut folders: Vec<std::path::PathBuf> = std::fs::read_dir(crate::golden::logs())
            .expect("the folder of the logs of the kit reads")
            .map(|entry| entry.expect("an entry of the folder of the logs").path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        for folder in folders {
            let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
            logs.push((format!("the log {}", folder.display()), log));
        }
        let mut apart = 0;
        for (name, log) in &logs {
            let seed = name == "the seed log";
            for checkpoint in &log.views.checkpoints {
                let after = checkpoint.after as usize;
                let lines: Vec<String> = log.texts.iter().take(after).cloned().collect();
                let world = if seed {
                    seed_world()
                } else {
                    kit_world(log, checkpoint)
                };
                let (read, held) = as_read_and_as_held(&lines);
                apart += read.iter().filter(|text| !held.contains(text)).count();
                let first = standing_of(&world, &read).views(checkpoint.at);
                let stored = standing_of(&world, &held).views(checkpoint.at);
                assert!(
                    first == stored,
                    "the views of {name} after {after} by the first text of each id are not the views by the text that a store holds of it: the reading in golden/standing.rs and the format in mock_api/golden.rs part"
                );
                assert!(
                    stored == checkpoint.views,
                    "the views of {name} after {after} by the text that a store holds of each id are not the views of the log"
                );
            }
        }
        assert!(
            apart > 0,
            "no log holds a line that a store does not hold, where the seed log and the logs of export-214, cache, permission and project-moved hold such lines"
        );
    }

    /// The standing after `texts`.
    fn standing_of<'t>(world: &Stated, texts: impl IntoIterator<Item = &'t String>) -> Standing {
        let mut standing = Standing::new(world.clone());
        for text in texts {
            standing
                .take(text)
                .unwrap_or_else(|why| panic!("the texts of the test are taken: {why}"));
        }
        standing
    }

    /// The event of the first text of the seed log that holds `part`.
    fn event_with(log: &GoldenLog, part: &str) -> Event {
        let text = log
            .texts
            .iter()
            .find(|text| text.contains(part))
            .unwrap_or_else(|| panic!("the seed log holds a text with {part}"));
        let raw = RawValue::from_string(text.clone()).expect("a text of the seed log is JSON");
        match ReadEvent::from_text(raw) {
            Ok(ReadEvent::Read(event)) => *event,
            _ => panic!("the text with {part} reads"),
        }
    }

    /// The time `minute` minutes after the start of the seed log.
    fn minute(log: &GoldenLog, minute: i64) -> Timestamp {
        let start = log.views.checkpoints[0].at.unix_millis();
        Timestamp::from_unix_millis(start + minute * 60_000).expect("a time of the test")
    }

    /// The text of a new event with the envelope of `like`, at `at`, the turn of `like` where
    /// `turn` says so, and `data`. Its id is the one that `Event::new` asks of its kind: derived
    /// from the event it reports on, or from the harness's id of the occurrence, and otherwise made
    /// from `n`.
    fn like(
        like: &Event,
        at: Timestamp,
        n: u8,
        turn: bool,
        actor: Option<hive_core::actor::Actor>,
        data: impl Into<Data>,
    ) -> String {
        let mut random = [0; hive_core::id::RANDOM_BYTES];
        random[1] = 0x1e;
        random[3] = n;
        let data: Data = data.into();
        let kind = KindName::try_from(data.name().to_owned()).expect("a kind of this build");
        let mut fields = EventFields {
            id: EventId::new(at, random),
            at,
            node: like.node,
            source: like.source.clone(),
            run: like.run,
            agent: like.agent,
            session: like.session,
            turn: if turn { like.turn } else { None },
            actor,
            data,
        };
        if let Some(about) = fields.data.about() {
            fields.id = EventId::reported(&ReportKey {
                about,
                kind,
                source: like.source.clone(),
            });
        } else if let Some(key) = fields.key() {
            fields.id = EventId::derived(&key);
        }
        let event = Event::new(fields)
            .unwrap_or_else(|why| panic!("the event of the test keeps every rule: {why}"));
        serde_json::to_string(&event).expect("an event is written as JSON")
    }

    /// A body of the test, by one letter of its hash.
    fn body(letter: char) -> hive_core::body::BodyRef {
        hive_core::body::BodyRef::try_from(format!("sha256:{}", letter.to_string().repeat(64)))
            .expect("a body of the test")
    }

    fn session_view(views: &Views, session: Option<SessionId>) -> &SessionView {
        views
            .sessions
            .iter()
            .find(|view| Some(view.session.id) == session)
            .expect("the session of the test is in the views")
    }

    /// The one agent of the views that `name` names. A name is unique within a run alone, so a
    /// name that two runs give is refused: [`agent_of_run`] names the run as well.
    fn agent_view<'v>(views: &'v Views, name: &str) -> &'v AgentView {
        let mut named = views
            .agents
            .iter()
            .filter(|view| view.agent.name.as_str() == name);
        let view = named
            .next()
            .unwrap_or_else(|| panic!("the agent {name} is in the views"));
        assert!(
            named.next().is_none(),
            "the name {name} names more than one agent of the views: name its run"
        );
        view
    }

    /// The agent `name` of the run `run`.
    fn agent_of_run<'v>(views: &'v Views, run: &str, name: &str) -> &'v AgentView {
        let run = views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == run)
            .unwrap_or_else(|| panic!("the run {run} is in the views"))
            .run
            .id;
        views
            .agents
            .iter()
            .find(|view| view.agent.run == run && view.agent.name.as_str() == name)
            .unwrap_or_else(|| panic!("the agent {name} of its run is in the views"))
    }

    fn minutes(n: u64) -> Duration {
        Duration::from_millis(n * 60_000).expect("a duration of the test")
    }

    #[test]
    fn a_text_that_is_no_event_or_that_the_world_does_not_hold_stops_the_standing() {
        let log = seed_log();
        let world = seed_world();
        let mut standing = standing_of(&world, &log.texts[..3]);
        let refused = standing
            .take("no event")
            .expect_err("a text that is no JSON");
        assert_eq!(refused.position, 4);
        assert!(refused.what.contains("no JSON"), "{refused}");
        let refused = standing
            .take(r#"{"id":1,"kind":"run.started"}"#)
            .expect_err("a text that is no event");
        assert_eq!(refused.position, 5);
        assert!(
            refused.what.contains("does not read as an event"),
            "{refused}"
        );

        let elsewhere = Stated {
            zone: "Europe/Vienna".to_owned(),
            ..world.clone()
        };
        let refused = Standing::new(elsewhere)
            .take(&log.texts[0])
            .expect_err("a world in another zone");
        assert_eq!(refused.position, 1);
        assert!(refused.what.contains("UTC"), "{refused}");

        let without_a = Stated {
            accounts: world.accounts[1..].to_vec(),
            ..world.clone()
        };
        let without_clips = Stated {
            projects: world
                .projects
                .iter()
                .filter(|project| project.name.as_str() != "clips")
                .cloned()
                .collect(),
            ..world.clone()
        };
        // Without the reports of the sessions, the first text that names the account a is the
        // decision of the router, whose placement names it.
        let unreported: Vec<String> = log
            .texts
            .iter()
            .filter(|text| !text.contains(r#""kind":"session.reported""#))
            .cloned()
            .collect();
        assert!(
            unreported[8].contains(r#""kind":"placement.decided""#),
            "the ninth text of the seed log without its reports is the decision of the router"
        );
        for (world, texts, position, what) in [
            (
                without_a.clone(),
                &log.texts,
                4,
                "is not an account of the world",
            ),
            (without_a, &unreported, 9, "is not an account of the world"),
            (
                without_clips,
                &log.texts,
                18,
                "is not a project of the world",
            ),
        ] {
            let mut standing = Standing::new(world);
            let refused = texts
                .iter()
                .find_map(|text| standing.take(text).err())
                .unwrap_or_else(|| panic!("a world without what the log names: {what}"));
            assert_eq!(refused.position, position, "{refused}");
            assert!(refused.what.contains(what), "{refused}");
        }
    }

    #[test]
    fn an_unread_text_and_a_second_text_under_one_id_change_nothing() {
        let log = seed_log();
        let world = seed_world();
        let texts = log.texts.clone();
        let end = minute(&log, 60);
        let all = standing_of(&world, &texts).views(end);
        let mut ids = BTreeSet::new();
        let fewer: Vec<String> = texts
            .iter()
            .filter(|text| {
                let raw = RawValue::from_string((*text).clone()).expect("a text is JSON");
                match ReadEvent::from_text(raw) {
                    Ok(ReadEvent::Read(event)) => ids.insert(event.id),
                    _ => false,
                }
            })
            .cloned()
            .collect();
        assert_eq!(
            texts.len() - fewer.len(),
            10,
            "nine unread texts and one repeated id"
        );
        assert_eq!(standing_of(&world, &fewer).views(end), all);
    }

    #[test]
    fn a_session_waits_runs_ends_comes_back_and_is_lost_as_its_events_and_its_node_say() {
        let log = seed_log();
        let world = seed_world();
        let mut texts = log.texts.clone();
        let asked = event_with(&log, r#""kind":"permission.requested""#);
        let person = log.views.installation.person;
        let item = hive_core::needs::RaisedItem::new(hive_core::needs::RaisedItemFields {
            id: hive_core::needs::NeedsYouId::new(
                minute(&log, 58),
                [0; hive_core::id::RANDOM_BYTES],
            ),
            kind: NeedsYouKind::Question {},
            question: body('a'),
            options: Vec::new(),
            recommended: None,
            deadline: None,
        })
        .expect("an item of the test");
        let steps: Vec<(i64, String, SessionState, Option<IdleFor>)> = vec![
            (
                56,
                like(
                    &asked,
                    minute(&log, 56),
                    1,
                    true,
                    None,
                    hive_core::event::permission::Decided {
                        harness_id: None,
                        tool: asked_tool(&asked),
                        verdict: hive_core::event::permission::PermissionVerdict::Allow,
                    },
                ),
                SessionState::Running,
                None,
            ),
            (
                57,
                like(
                    &asked,
                    minute(&log, 57),
                    2,
                    true,
                    None,
                    hive_core::event::turn::Ended::of(TurnEndCause::Interrupted {}),
                ),
                SessionState::Idle,
                Some(IdleFor::Unknown),
            ),
            (
                58,
                like(&asked, minute(&log, 58), 3, false, None, item.clone()),
                SessionState::Waiting,
                None,
            ),
            (
                59,
                like(
                    &asked,
                    minute(&log, 59),
                    4,
                    false,
                    Some(hive_core::actor::Actor::Person { person }),
                    hive_core::event::needs::Answered::new(item.id, None, Some(body('c'))),
                ),
                SessionState::Running,
                None,
            ),
            (
                59,
                like(
                    &asked,
                    minute(&log, 59),
                    5,
                    false,
                    None,
                    session::Ended {
                        cause: hive_core::spine::EndCause::Closed {},
                        harness_id: None,
                    },
                ),
                SessionState::Ended,
                None,
            ),
        ];
        for (at, text, state, idle_for) in steps {
            texts.push(text);
            let views = standing_of(&world, &texts).views(minute(&log, 60));
            let view = session_view(&views, asked.session);
            assert_eq!(
                (view.state, view.since, view.idle_for),
                (state, minute(&log, at), idle_for),
                "after the event at minute {at}"
            );
        }
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let laptop = &views.nodes[0];
        assert_eq!(laptop.live_sessions, 1, "the coordinator's session alone");
        assert_eq!(views.accounts[0].live_sessions, 1);
        let episode = views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == "ep-7")
            .expect("the run ep-7");
        assert_eq!(episode.needs_you, 1, "the coordinator waits for the person");
        texts.push(like(
            &asked,
            minute(&log, 59),
            6,
            false,
            None,
            session::Resumed {
                rotation: None,
                placement: None,
            },
        ));
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let view = session_view(&views, asked.session);
        assert_eq!(
            (
                view.state,
                view.since,
                view.idle_for,
                view.session.end.clone()
            ),
            (
                SessionState::Idle,
                minute(&log, 59),
                Some(IdleFor::Unknown),
                None
            ),
            "a resume takes the end back"
        );
        let late = standing_of(&world, &texts).views(minute(&log, 120));
        let view = session_view(&late, asked.session);
        assert_eq!(
            (view.state, view.since, view.idle_for),
            (SessionState::Lost, minute(&log, 119), None),
            "the node of the session last reported at minute 59, and an hour later it is offline"
        );
        assert_eq!(late.nodes[0].state, NodeState::Offline);
        assert_eq!(late.nodes[1].state, NodeState::Offline);
    }

    /// Two calls of a session wait at once. The decision of one leaves it waiting, and it goes on from the
    /// decision, the end or the answer of the other, or from a decision that names no call.
    #[test]
    fn a_session_waits_until_the_last_of_its_requests_closes() {
        let log = seed_log();
        let world = seed_world();
        let asked = event_with(&log, r#""kind":"permission.requested""#);
        let session = asked.session.expect("a session");
        let tool = asked_tool(&asked);
        let id = |call: &str| ExternalId::from_reported(call).expect("an id of a call");
        let requested = |call: &str| hive_core::event::permission::Requested {
            harness_id: Some(id(call)),
            tool: tool.clone(),
            class: None,
        };
        let decided = |call: Option<&str>| -> Data {
            hive_core::event::permission::Decided {
                harness_id: call.map(id),
                tool: tool.clone(),
                verdict: hive_core::event::permission::PermissionVerdict::Allow,
            }
            .into()
        };
        let request = EventId::derived(&hive_core::event::EventKey {
            session,
            kind: KindName::of::<hive_core::event::permission::Requested>(),
            harness_id: id("two"),
        });
        let item =
            hive_core::needs::NeedsYouId::new(minute(&log, 57), [0; hive_core::id::RANDOM_BYTES]);
        let raised = hive_core::needs::RaisedItem::new(hive_core::needs::RaisedItemFields {
            id: item,
            kind: NeedsYouKind::Permission { request },
            question: body('a'),
            options: Vec::new(),
            recommended: None,
            deadline: None,
        })
        .expect("an item of the test");
        let finished = tool::Finished {
            harness_id: Some(id("two")),
            tool: tool.clone(),
            outcome: tool::ToolOutcome::Refused,
        };
        let (waiting, running) = (SessionState::Waiting, SessionState::Running);
        let cases: [(&str, Data, SessionState); 5] = [
            ("its decision", decided(Some("two")), running),
            ("the end of its call", finished.into(), running),
            ("a decision that names no call", decided(None), running),
            (
                "its item",
                hive_core::event::needs::Expired { item }.into(),
                running,
            ),
            ("another decision", decided(Some("three")), waiting),
        ];
        for (what, closes, state) in cases {
            let mut texts = log.texts.clone();
            let mut push = |at: i64, n: u8, turn: bool, data: Data| {
                texts.push(like(&asked, minute(&log, at), n, turn, None, data));
            };
            push(55, 1, true, decided(None));
            push(56, 2, true, requested("one").into());
            push(57, 3, true, requested("two").into());
            push(57, 4, false, raised.clone().into());
            push(58, 5, true, decided(Some("one")));
            let views = standing_of(&world, &texts).views(minute(&log, 60));
            let view = session_view(&views, asked.session);
            assert_eq!(
                (view.state, view.since),
                (waiting, minute(&log, 57)),
                "{what}"
            );
            let in_turn = closes.name() != "needs_you.expired";
            texts.push(like(&asked, minute(&log, 59), 6, in_turn, None, closes));
            let views = standing_of(&world, &texts).views(minute(&log, 60));
            let view = session_view(&views, asked.session);
            let since = if state == running { 59 } else { 57 };
            assert_eq!(
                (view.state, view.since),
                (state, minute(&log, since)),
                "{what}"
            );
        }
    }

    /// The tool of a permission's request.
    fn asked_tool(asked: &Event) -> ExternalId {
        match &asked.data {
            Data::PermissionRequested(data) => data.tool.clone(),
            _ => panic!("the event of the test is a permission's request"),
        }
    }

    #[test]
    fn a_failed_call_and_the_durations_that_sources_report_are_counted() {
        let log = seed_log();
        let world = seed_world();
        let called = event_with(&log, r#""kind":"tool.called""#);
        let finished = event_with(&log, r#""kind":"tool.finished""#);
        let request = event_with(&log, r#""kind":"model_request.completed""#);
        let tool = ExternalId::from_reported("Bash").expect("a tool");
        let mut texts = log.texts.clone();
        texts.extend([
            like(
                &called,
                minute(&log, 8),
                1,
                true,
                None,
                tool::Called {
                    harness_id: None,
                    tool: tool.clone(),
                    class: Some(ToolClass::Execute),
                },
            ),
            like(
                &called,
                minute(&log, 9),
                2,
                true,
                None,
                tool::Finished {
                    harness_id: None,
                    tool: tool.clone(),
                    outcome: ToolOutcome::Failed,
                },
            ),
            like(
                &finished,
                minute(&log, 10),
                3,
                true,
                None,
                tool::Reported {
                    about: finished.id,
                    on: tool::ReportOn::Finished {
                        result_size: None,
                        duration: Some(Duration::from_millis(30_000).expect("a duration")),
                    },
                },
            ),
            like(
                &request,
                minute(&log, 10),
                4,
                true,
                None,
                model_request::Reported {
                    about: request.id,
                    on: model_request::ReportOn::Completed {
                        asked: None,
                        effort: None,
                        first_token: None,
                        duration: Some(Duration::from_millis(90_000).expect("a duration")),
                        thinking: None,
                        harness_cost: None,
                    },
                },
            ),
        ]);
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let ninety = Duration::from_millis(90_000).expect("a duration");
        assert_eq!(
            views.uses[0].uses.tools,
            [ToolUse {
                tool,
                class: Some(ToolClass::Execute),
                calls: count(2),
                failures: count(1),
                time: ninety,
            }]
        );
        let coordinator = agent_of_run(&views, "ep-7", "coordinator");
        assert_eq!(
            coordinator.time,
            AgentTime {
                total: minutes(58),
                model: ninety,
                tools: ninety,
                tools_unknown: false,
                waiting: minutes(55),
            }
        );
    }

    #[test]
    fn a_decision_at_the_level_enforce_is_the_placement_of_its_session() {
        let log = seed_log();
        let world = seed_world();
        let texts: Vec<String> = log
            .texts
            .clone()
            .into_iter()
            .map(|text| text.replace(r#""level":"shadow""#, r#""level":"enforce""#))
            .collect();
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        // The seed log holds one at the level advise as well, which stays what it is.
        let mut placements = views.placements.iter();
        let placed = placements
            .find(|placed| placed.decided.level == Level::Enforce)
            .expect("a decision at the level enforce");
        let decided = &placed.decided;
        let chosen = decided.placement.placement().expect("a chosen placement");
        assert_eq!(placed.runs_with.as_ref(), Some(&chosen));
        let session = session_view(&views, Some(placed.session));
        assert_eq!(session.session.placement, chosen);
        let line = views
            .cost_lines
            .iter()
            .find(|line| line.session == session.session.id)
            .expect("the session has a cost line");
        assert_eq!(line.tier, Some(decided.placement.tier));
    }

    /// The decision for a worker that a session hosts leaves the session, its cost lines and the
    /// spending of its account as they were, over an observed placement and over an enforced one,
    /// for a worker that the log knows and for one that it does not, and wherever the log holds the
    /// decision: before the start of the session, before a request of it and after every request.
    #[test]
    fn the_decision_for_a_hosted_worker_never_sets_the_placement_of_its_host() {
        let log = seed_log();
        let world = seed_world();
        let decision = event_with(&log, r#""kind":"placement.decided""#);
        let Data::PlacementDecided(decided) = &decision.data else {
            panic!("the decision of the seed log");
        };
        let host = decision.session.expect("a decision names its session");
        let known = log
            .views
            .checkpoints
            .iter()
            .flat_map(|checkpoint| &checkpoint.views.agents)
            .map(|view| view.agent.id)
            .find(|agent| Some(*agent) != decision.agent)
            .expect("the seed log holds a second agent");
        let unknown = AgentId::worker(host, &ExternalId::from_reported("worker").expect("an id"));
        let of_worker = |agent: AgentId, n: u8| {
            let mut data = decided.clone();
            data.level = Level::Enforce;
            data.placement.model = DialSetting::from_reported("of-the-worker").expect("a model");
            let envelope = Event::new(EventFields {
                agent: Some(agent),
                ..(*decision).clone()
            })
            .expect("the decision of a worker");
            like(&envelope, decision.at, n, false, None, data)
        };
        let shown = |texts: &[String]| {
            let views = standing_of(&world, texts).views(minute(&log, 60));
            let accounts: Vec<_> = views.accounts.iter().map(|view| view.today).collect();
            let session = session_view(&views, Some(host)).clone();
            (session, views.cost_lines, accounts)
        };
        let first_of = |texts: &[String], kind: &str| {
            let session = host.to_string();
            texts
                .iter()
                .position(|text| text.contains(kind) && text.contains(&session))
                .expect("the seed log holds the kind for the session")
        };
        for level in ["shadow", "enforce"] {
            let level = format!(r#""level":"{level}""#);
            let texts: Vec<String> = (log.texts.iter())
                .map(|text| text.replace(r#""level":"shadow""#, &level))
                .collect();
            let alone = shown(&texts);
            let places = [
                first_of(&texts, r#""kind":"session.started""#),
                first_of(&texts, r#""kind":"model_request.completed""#),
                texts.len(),
            ];
            for (agent, n) in [(known, 1), (unknown, 2)] {
                for place in places {
                    let mut with = texts.clone();
                    with.insert(place, of_worker(agent, n));
                    assert_eq!(
                        shown(&with),
                        alone,
                        "{level}: the decision for the worker {agent} at the place {place} of the log"
                    );
                }
            }
        }
    }

    #[test]
    fn a_request_that_finds_the_cache_cold_is_a_cold_start() {
        let log = seed_log();
        let world = seed_world();
        let request = event_with(&log, r#""kind":"model_request.completed""#);
        let Data::ModelRequestCompleted(first) = &request.data else {
            panic!("the first request of the seed log");
        };
        let mut texts = log.texts.clone();
        for (n, at) in [(1, 50), (2, 115)] {
            texts.push(like(
                &request,
                minute(&log, at),
                n,
                true,
                None,
                model_request::Completed {
                    harness_id: None,
                    ..first.clone()
                },
            ));
        }
        let views = standing_of(&world, &texts).views(minute(&log, 120));
        let session = session_view(&views, request.session);
        let cache = session.cache.as_ref().expect("the session has a cache");
        assert_eq!(cache.cold_at, minute(&log, 175));
        assert!(cache.warm);
        let line = views
            .cost_lines
            .iter()
            .find(|line| Some(line.session) == request.session)
            .expect("the session has a cost line");
        assert_eq!(line.amounts.requests, count(3));
        assert_eq!(
            line.amounts.cold_starts,
            count(2),
            "the first request and the one after the cache went cold at minute 110"
        );
        assert_eq!(line.last_at, minute(&log, 115));
    }

    /// The contract prices the cold start as "its context written again", so the cold start and
    /// the view of the context count the same tokens: after a compaction that states the context
    /// after it, after one that does not, and after a request that follows a compaction.
    #[test]
    fn the_cold_start_writes_the_context_of_its_session_again_after_a_compaction_too() {
        let log = seed_log();
        let world = seed_world();
        let compaction = event_with(&log, r#""kind":"session.compacted""#);
        let Data::SessionCompacted(compacted) = &compaction.data else {
            panic!("the compaction of the seed log");
        };
        let request = event_with(&log, r#""kind":"model_request.completed""#);
        let Data::ModelRequestCompleted(first) = &request.data else {
            panic!("the first request of the seed log");
        };
        assert_eq!(
            request.session, compaction.session,
            "the first request and the compaction of the seed log are of one session"
        );
        let cold_start_and_context = |texts: &[String]| {
            let views = standing_of(&world, texts).views(minute(&log, 60));
            let session = session_view(&views, compaction.session);
            let cache = session.cache.as_ref().expect("the session has a cache");
            let context = session.context.as_ref().expect("the session has a context");
            (
                cache.cold_start.money.micros(),
                cache.cold_start.unpriced.get(),
                context.tokens.get(),
            )
        };
        let texts = log.texts.clone();
        assert_eq!(
            cold_start_and_context(&texts),
            (61_475, 0, 2_500),
            "the 2,500 tokens after the compaction, at the price that gives 300,000 for 12,200"
        );
        let unstated: Vec<String> = texts
            .iter()
            .map(|text| {
                if text.contains(r#""kind":"session.compacted""#) {
                    like(
                        &compaction,
                        compaction.at,
                        7,
                        false,
                        None,
                        session::Compacted {
                            context_after: None,
                            ..compacted.clone()
                        },
                    )
                } else {
                    text.clone()
                }
            })
            .collect();
        assert_eq!(
            cold_start_and_context(&unstated),
            (300_000, 0, 12_200),
            "a compaction that does not state the context after it leaves the prompt of the last request"
        );
        let mut later = texts.clone();
        later.push(like(
            &request,
            minute(&log, 58),
            3,
            true,
            None,
            model_request::Completed {
                harness_id: None,
                ..first.clone()
            },
        ));
        assert_eq!(
            cold_start_and_context(&later),
            (300_000, 0, 12_200),
            "a request after the compaction makes its prompt the context again"
        );
    }

    /// The next message writes the context again as the last one ran: under its conditions, and
    /// without its uses.
    #[test]
    fn the_cold_start_is_priced_under_the_conditions_of_the_last_request_without_its_uses() {
        let log = seed_log();
        let mut world = seed_world();
        let request = event_with(&log, r#""kind":"model_request.completed""#);
        let text = |name: &str| ExternalId::from_reported(name).expect("a name of the test");
        // The world prices a write to the cache in fast mode at 40 dollars a million tokens, and
        // has no price for a web search.
        let mut prices = (*world.prices).clone();
        let standard = prices
            .tokens
            .iter()
            .find(|row| {
                row.model == dial(PRICED[0])
                    && matches!(row.class, hive_core::cost::TokenClass::CacheWrite { .. })
            })
            .expect("the seed's prices write to the cache")
            .clone();
        prices.tokens.push(TokenRow {
            conditions: vec![hive_core::cost::Condition {
                name: text("speed"),
                setting: text("fast"),
            }],
            per_million: Money::from_micros(40_000_000).expect("a price of the test"),
            ..standard
        });
        world.prices = PriceTable::new(prices).expect("the prices of the test");
        let billed = r#""billing":{"conditions":[{"name":"speed","setting":"fast"}],"uses":[{"unit":"web_search_requests","count":2}]}"#;
        let texts: Vec<String> = log
            .texts
            .clone()
            .into_iter()
            .map(|line| {
                if line.contains(&request.id.to_string()) {
                    line.replace(r#""billing":{"conditions":[],"uses":[]}"#, billed)
                } else {
                    line
                }
            })
            .collect();
        assert!(
            texts.iter().any(|line| line.contains(billed)),
            "the first request of the seed log is billed in fast mode with two web searches"
        );
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let cache = session_view(&views, request.session)
            .cache
            .as_ref()
            .expect("the session has a cache");
        assert_eq!(
            (
                cache.cold_start.money.micros(),
                cache.cold_start.unpriced.get()
            ),
            (100_000, 0),
            "the 2,500 tokens of the context written in fast mode, and no web search"
        );
    }

    /// A resume that changes the placement of a session, as after a change of account, changes it
    /// for the requests after it: each request counts under the placement that it ran with, in its
    /// cost line and in its account's spending today.
    #[test]
    fn a_request_counts_under_the_placement_that_it_ran_with() {
        let log = seed_log();
        let world = seed_world();
        let request = event_with(&log, r#""kind":"model_request.completed""#);
        let Data::ModelRequestCompleted(first) = &request.data else {
            panic!("the first request of the seed log");
        };
        let decision = event_with(&log, r#""kind":"placement.decided""#);
        let Data::PlacementDecided(decided) = &decision.data else {
            panic!("the decision of the seed log");
        };
        let texts = log.texts.clone();
        let lines = |views: &Views| -> Vec<CostLine> {
            views
                .cost_lines
                .iter()
                .filter(|line| Some(line.session) == request.session)
                .cloned()
                .collect()
        };
        let today = |views: &Views, reference: &AccountRef| {
            views
                .accounts
                .iter()
                .find(|view| view.reference == *reference)
                .expect("the account is listed")
                .today
        };
        let before = standing_of(&world, &texts).views(minute(&log, 60));
        let [was] = &lines(&before)[..] else {
            panic!("the session has one cost line before the resume");
        };
        let ran_on = was.account.clone().expect("the session runs on an account");
        let other = world
            .accounts
            .iter()
            .map(|account| AccountRef::Listed {
                account: account.id,
            })
            .find(|reference| *reference != ran_on)
            .expect("the world lists a second account");
        let mut fields = (*decided.placement.placement().expect("a chosen placement")).clone();
        if let PlacementFields::Chosen { account, .. } = &mut fields {
            *account = Some(other.clone());
        }
        let moved = Placement::new(fields).expect("the placement of the test");
        let mut resumed = texts.clone();
        resumed.push(like(
            &request,
            minute(&log, 56),
            4,
            false,
            None,
            session::Resumed {
                rotation: None,
                placement: Some(moved),
            },
        ));
        resumed.push(like(
            &request,
            minute(&log, 57),
            5,
            true,
            None,
            model_request::Completed {
                harness_id: None,
                ..first.clone()
            },
        ));
        let after = standing_of(&world, &resumed).views(minute(&log, 60));
        let after_lines = lines(&after);
        let [kept, new] = &after_lines[..] else {
            panic!("the session has a line for each placement: {after_lines:?}");
        };
        assert_eq!(kept, was, "the request before the resume keeps its line");
        assert_eq!(
            (new.tier, new.account.as_ref(), new.amounts.requests),
            (Some(decided.placement.tier), Some(&other), count(1)),
            "the request after the resume counts under the placement that the resume gave"
        );
        assert_eq!(
            today(&after, &ran_on),
            today(&before, &ran_on),
            "the account that the first request ran on keeps its spending"
        );
        assert_eq!(
            today(&after, &other),
            add(today(&before, &other), new.amounts.cost),
            "the second request is spent on the account that it ran on"
        );
    }

    /// A worker's finished turn hands its work to the agent that started it: its session waits for
    /// nothing known, and needs no one. The finished turn of an agent that no agent started waits
    /// for the person.
    #[test]
    fn a_finished_turn_of_a_worker_waits_for_nothing_known() {
        let log = seed_log();
        let world = seed_world();
        let asked = event_with(&log, r#""kind":"permission.requested""#);
        let parent = |views: &Views, agent: AgentId| {
            views
                .agents
                .iter()
                .find(|view| view.agent.id == agent)
                .expect("the agent is in the views")
                .agent
                .parent
        };
        let needs_you = |views: &Views| {
            views
                .runs
                .iter()
                .find(|view| Some(view.run.id) == asked.run)
                .expect("the run of the worker is in the views")
                .needs_you
        };
        let texts = log.texts.clone();
        let before = standing_of(&world, &texts).views(minute(&log, 60));
        let mut finished = texts.clone();
        finished.push(like(
            &asked,
            minute(&log, 58),
            6,
            true,
            None,
            hive_core::event::turn::Ended::of(TurnEndCause::Finished {}),
        ));
        let after = standing_of(&world, &finished).views(minute(&log, 60));
        let worker = session_view(&after, asked.session);
        assert!(
            parent(&after, worker.session.agent).is_some(),
            "the session that asked is a worker's"
        );
        assert_eq!(
            (worker.state, worker.idle_for, worker.needs_you()),
            (SessionState::Idle, Some(IdleFor::Unknown), false),
            "the worker finished its turn and waits for nothing known"
        );
        assert_eq!(
            needs_you(&after),
            needs_you(&before) - 1,
            "the worker waited for a permission before, and needs no one now"
        );
        let for_the_person: Vec<&SessionView> = after
            .sessions
            .iter()
            .filter(|view| view.idle_for == Some(IdleFor::Person))
            .collect();
        assert!(
            !for_the_person.is_empty()
                && for_the_person
                    .iter()
                    .all(|view| parent(&after, view.session.agent).is_none()),
            "the agent that no agent started finished its turn and waits for the person"
        );
    }

    #[test]
    fn tasks_count_done_of_all_but_the_dropped_ones() {
        let log = seed_log();
        let world = seed_world();
        let started = event_with(&log, r#""name":"ep-7""#);
        let editor = event_with(&log, r#""name":"editor-1""#)
            .agent
            .expect("the editor's start names it");
        let person = log.views.installation.person;
        let by = Some(hive_core::actor::Actor::Person { person });
        let title = body('b');
        let mut texts = log.texts.clone();
        let mut ids = Vec::new();
        for n in 1..=3 {
            let at = minute(&log, 50 + i64::from(n));
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[3] = n;
            let id = TaskId::new(at, random);
            ids.push(id);
            texts.push(like(
                &started,
                at,
                n,
                false,
                by.clone(),
                hive_core::event::task::Created {
                    id,
                    title: Some(title.clone()),
                    description: None,
                    owner: (n < 3).then_some(editor),
                    checklist: Vec::new(),
                    ticket: None,
                    harness_id: None,
                },
            ));
        }
        for (n, (task, status)) in [(ids[0], TaskStatus::Done), (ids[1], TaskStatus::Dropped)]
            .into_iter()
            .enumerate()
        {
            let n = u8::try_from(n).expect("a small number") + 4;
            texts.push(like(
                &started,
                minute(&log, 54),
                n,
                false,
                by.clone(),
                hive_core::event::task::Updated {
                    task,
                    status,
                    owner: Some(editor),
                    checklist: None,
                },
            ));
        }
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let run = views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == "ep-7")
            .expect("the run ep-7");
        assert_eq!(run.tasks, Some(Progress { done: 1, of: 2 }));
        assert_eq!(
            agent_view(&views, "editor-1").tasks,
            Some(Progress { done: 1, of: 1 })
        );
        assert_eq!(agent_of_run(&views, "ep-7", "coordinator").tasks, None);
        let trailer = views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == "trailer-2")
            .expect("the run trailer-2");
        assert_eq!(trailer.tasks, None, "trailer-2 records no task");
    }

    /// A task mirrored from a harness's own list is written in the second version of
    /// `task.created`, with the harness's id of it and no title, and counts as any task does: for
    /// its run, and for the agent that owns it.
    #[test]
    fn a_task_mirrored_from_a_harness_list_counts_as_any_task() {
        let log = seed_log();
        let world = seed_world();
        let editor = event_with(&log, r#""name":"editor-1""#)
            .agent
            .expect("the editor's start names it");
        let in_session = event_with(&log, &format!(r#""agent":"{editor}","session":""#));
        let session = in_session
            .session
            .expect("an event of the editor's session");
        let harness = |id: &str| hive_core::id::ExternalId::try_from(id.to_owned()).expect("an id");
        let mut texts = log.texts.clone();
        for n in 1..=2 {
            let harness_id = harness(&n.to_string());
            let text = like(
                &in_session,
                minute(&log, 50 + i64::from(n)),
                n,
                false,
                None,
                hive_core::event::task::Created {
                    id: TaskId::derived(session, &harness_id),
                    title: None,
                    description: None,
                    owner: Some(editor),
                    checklist: Vec::new(),
                    ticket: None,
                    harness_id: Some(harness_id),
                },
            );
            assert!(text.contains(r#""version":2,"#), "{text}");
            texts.push(text);
        }
        texts.push(like(
            &in_session,
            minute(&log, 53),
            3,
            false,
            None,
            hive_core::event::task::Updated {
                task: TaskId::derived(session, &harness("1")),
                status: TaskStatus::Done,
                owner: Some(editor),
                checklist: None,
            },
        ));
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let run = views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == "ep-7")
            .expect("the run ep-7");
        assert_eq!(run.tasks, Some(Progress { done: 1, of: 2 }));
        assert_eq!(
            agent_view(&views, "editor-1").tasks,
            Some(Progress { done: 1, of: 2 })
        );
    }

    /// A task stands as the latest of its events by time left it, whatever the order of the lines
    /// of the log: of two changes that the log holds in another order than their times, the later
    /// one gives the status and the owner; a change counts against a creation that comes after it,
    /// and a creation gives the run where a change in another run came first; and of two creations
    /// the earlier one gives the run, and the owner where no change came.
    #[test]
    fn a_task_stands_as_its_latest_change_left_it_whatever_the_order_of_the_log() {
        let log = seed_log();
        let world = seed_world();
        let ep7 = event_with(&log, r#""name":"ep-7""#);
        let trailer = event_with(&log, r#""name":"trailer-2""#);
        let editor = event_with(&log, r#""name":"editor-1""#)
            .agent
            .expect("the editor's start names it");
        let seed_views = &log.views.checkpoints[log.views.checkpoints.len() - 1].views;
        let coordinator = Some(agent_of_run(seed_views, "ep-7", "coordinator").agent.id);
        let person = log.views.installation.person;
        let by = Some(hive_core::actor::Actor::Person { person });
        let title = body('b');
        let id = |n: u8| {
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[3] = n;
            TaskId::new(minute(&log, 50), random)
        };
        let made = |like_event: &Event, at: i64, n: u8, task: TaskId, owner: Option<AgentId>| {
            like(
                like_event,
                minute(&log, at),
                n,
                false,
                by.clone(),
                hive_core::event::task::Created {
                    id: task,
                    title: Some(title.clone()),
                    description: None,
                    owner,
                    checklist: Vec::new(),
                    ticket: None,
                    harness_id: None,
                },
            )
        };
        let moved = |like_event: &Event,
                     at: i64,
                     n: u8,
                     task: TaskId,
                     status: TaskStatus,
                     owner: Option<AgentId>| {
            like(
                like_event,
                minute(&log, at),
                n,
                false,
                by.clone(),
                hive_core::event::task::Updated {
                    task,
                    status,
                    owner,
                    checklist: None,
                },
            )
        };
        let mut texts = log.texts.clone();
        texts.extend([
            // The first task: done at 55, then a line of doing at 53 after it.
            made(&ep7, 51, 1, id(1), Some(editor)),
            moved(&ep7, 55, 2, id(1), TaskStatus::Done, Some(editor)),
            moved(&ep7, 53, 3, id(1), TaskStatus::Doing, coordinator),
            // The second task: its change, in another run, before its creation, and a later
            // creation in another run before the earlier one.
            moved(&trailer, 54, 4, id(2), TaskStatus::Dropped, coordinator),
            made(&trailer, 57, 5, id(2), Some(editor)),
            made(&ep7, 52, 6, id(2), Some(editor)),
            // The third task: a later creation in another run, then the earlier one, no change.
            made(&trailer, 58, 7, id(3), coordinator),
            made(&ep7, 52, 8, id(3), Some(editor)),
            // The fourth task: its creation, then a later creation in another run.
            made(&ep7, 51, 9, id(4), Some(editor)),
            made(&trailer, 59, 10, id(4), coordinator),
        ]);
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        let run = |name: &str| {
            views
                .runs
                .iter()
                .find(|view| view.run.name.as_str() == name)
                .unwrap_or_else(|| panic!("the run {name}"))
                .tasks
        };
        assert_eq!(
            (run("ep-7"), run("trailer-2")),
            (Some(Progress { done: 1, of: 3 }), None),
            "the four tasks are of ep-7, by their earliest creations: the first done, the second dropped, the third and the fourth todo"
        );
        assert_eq!(
            (
                agent_view(&views, "editor-1").tasks,
                agent_of_run(&views, "ep-7", "coordinator").tasks
            ),
            (
                Some(Progress { done: 1, of: 3 }),
                Some(Progress { done: 0, of: 0 })
            ),
            "the editor owns the first by its latest change, and the third and the fourth by their earliest creations; the coordinator the dropped second"
        );
    }

    #[test]
    fn a_fingerprint_names_an_account_of_the_world_or_an_account_of_its_own() {
        let log = seed_log();
        let provider = "anthropic".parse().expect("a provider");
        let fingerprint = |organisation: &str| {
            hive_core::id::AccountFingerprint::derive(
                &provider,
                &ExternalId::from_reported(organisation).expect("an organisation"),
            )
        };
        let mut world = seed_world();
        let mut fields = world.accounts[1].clone().into_fields();
        fields.fingerprint = Some(fingerprint("org-b"));
        world.accounts[1] = Account::new(fields).expect("an account of the test");
        let reading = event_with(&log, r#""kind":"account.limit_observed""#);
        let Data::AccountLimitObserved(limit) = &reading.data else {
            panic!("a reading of a limit");
        };
        let mut texts = log.texts.clone();
        for (n, organisation) in [(1, "org-b"), (2, "org-x")] {
            texts.push(like(
                &reading,
                minute(&log, 50),
                n,
                false,
                None,
                Limit {
                    account: AccountRef::Fingerprint {
                        fingerprint: fingerprint(organisation),
                    },
                    ..limit.clone()
                },
            ));
        }
        let views = standing_of(&world, &texts).views(minute(&log, 60));
        assert_eq!(views.accounts.len(), 3);
        assert_eq!(
            views.accounts[1].limits.len(),
            1,
            "the reading of org-b is account B's"
        );
        let own = &views.accounts[2];
        assert_eq!(
            (
                &own.reference,
                own.account.as_ref(),
                own.order,
                own.limits.len()
            ),
            (
                &AccountRef::Fingerprint {
                    fingerprint: fingerprint("org-x")
                },
                None,
                None,
                1
            )
        );
    }

    #[test]
    fn an_agent_in_its_parents_session_counts_from_its_start() {
        let log = seed_log();
        let world = seed_world();
        let coordinator = event_with(&log, r#""name":"coordinator""#);
        let parent = coordinator.agent.expect("the start of an agent names it");
        let at = |minutes: i64| {
            Timestamp::from_unix_millis(coordinator.at.unix_millis() + minutes * 60_000)
                .expect("a time of the test")
        };
        let mut random = [0; hive_core::id::RANDOM_BYTES];
        random[1] = 0x1e;
        let started = Event::new(EventFields {
            id: EventId::new(at(1), random),
            at: at(1),
            node: coordinator.node,
            source: coordinator.source.clone(),
            run: coordinator.run,
            agent: Some(AgentId::new(at(1), random)),
            session: None,
            turn: None,
            actor: Some(hive_core::actor::Actor::Agent { agent: parent }),
            data: hive_core::event::agent::Started {
                parent: Some(parent),
                step: None,
                template: None,
                name: "helper".parse().expect("a name of the test"),
                role: None,
                hosting: Hosting::InSession,
                brief: None,
                worker: None,
            }
            .into(),
        })
        .unwrap_or_else(|why| panic!("the start of the helper keeps every rule: {why}"));
        // The starts of the run, of its coordinator and of a helper in the coordinator's session,
        // before the coordinator's own session starts.
        let texts: Vec<String> = log.texts[..2]
            .iter()
            .cloned()
            .chain([serde_json::to_string(&started).expect("an event is written as JSON")])
            .collect();
        let views = standing_of(&world, &texts).views(at(4));
        let helper = agent_view(&views, "helper");
        assert_eq!(
            (helper.started_at, helper.time.total),
            (Some(at(1)), minutes(3)),
            "an agent hosted in its parent's session that has no session of its own counts its start and its time from its agent.started"
        );
        let coordinator = agent_view(&views, "coordinator");
        assert_eq!(
            (coordinator.started_at, coordinator.time.total),
            (None, Duration::ZERO),
            "an agent of its own session before its first session has no start and no time"
        );
        let order: Vec<&str> = views
            .agents
            .iter()
            .map(|view| view.agent.name.as_str())
            .collect();
        assert_eq!(
            order,
            ["helper", "coordinator"],
            "an agent without a start stands last"
        );
    }

    /// Two workers in the coordinator's session: one finishes before the session ends and keeps
    /// its own end, and one never finishes and ends with the session, `closed`, its time counted
    /// to the end of the session.
    #[test]
    fn an_agent_in_its_parents_session_ends_no_later_than_that_session() {
        let log = seed_log();
        let world = seed_world();
        let coordinator = event_with(&log, r#""name":"coordinator""#);
        let session = event_with(&log, r#""kind":"session.started""#);
        assert_eq!(
            session.agent, coordinator.agent,
            "the first session of the seed log is the coordinator's"
        );
        let parent = coordinator.agent.expect("the start of an agent names it");
        let at = |minutes: i64| {
            Timestamp::from_unix_millis(session.at.unix_millis() + minutes * 60_000)
                .expect("a time of the test")
        };
        let worker = |n: u8, name: &str| {
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[1] = 0x1e;
            random[2] = n;
            Event::new(EventFields {
                id: EventId::new(at(1), random),
                at: at(1),
                node: session.node,
                source: session.source.clone(),
                run: session.run,
                agent: Some(AgentId::new(at(1), random)),
                session: None,
                turn: None,
                actor: Some(hive_core::actor::Actor::Agent { agent: parent }),
                data: hive_core::event::agent::Started {
                    parent: Some(parent),
                    step: None,
                    template: None,
                    name: name.parse().expect("a name of the test"),
                    role: None,
                    hosting: Hosting::InSession,
                    brief: None,
                    worker: None,
                }
                .into(),
            })
            .unwrap_or_else(|why| panic!("the start of {name} keeps every rule: {why}"))
        };
        let (done, lost) = (worker(1, "done"), worker(2, "lost"));
        let mut texts: Vec<String> = log.texts[..3].to_vec();
        texts.extend(
            [&done, &lost].map(|event| serde_json::to_string(event).expect("an event writes")),
        );
        texts.push(like(
            &done,
            at(2),
            3,
            false,
            None,
            hive_core::event::agent::Finished::of(AgentOutcome::Done, None),
        ));
        texts.push(like(
            &session,
            at(3),
            4,
            false,
            None,
            session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            },
        ));
        let views = standing_of(&world, &texts).views(at(10));
        let ends: Vec<(Option<AgentEnd>, Duration)> = ["done", "lost"]
            .map(|name| agent_view(&views, name))
            .iter()
            .map(|view| (view.agent.end.clone(), view.time.total))
            .collect();
        assert_eq!(
            ends,
            [
                (
                    Some(AgentEnd {
                        at: at(2),
                        outcome: AgentOutcome::Done,
                    }),
                    minutes(1)
                ),
                (
                    Some(AgentEnd {
                        at: at(3),
                        outcome: AgentOutcome::Closed,
                    }),
                    minutes(2)
                ),
            ],
            "a worker in its parent's session ends no later than that session"
        );
    }

    /// A run that Hive opened around a session started by hand is quiet from the last end of its
    /// sessions, an hour before it closes, and its duration reads to that end, before the close
    /// and after it. A resume takes both times back; a stop gives neither and its duration reads to
    /// the stop, until a resume takes the stop back; and a run that Hive made and in which it launched
    /// nothing is never quiet.
    #[test]
    fn a_run_opened_by_hand_is_quiet_from_the_last_end_of_its_sessions() {
        use hive_core::spine::RunOutcome;

        let log = seed_log();
        let world = seed_world();
        // The first three texts of the seed: a run, its root agent and the agent's first session,
        // here in the run that Hive opens around that session.
        let start = event_with(&log, r#""kind":"session.started""#);
        let opened = RunId::derived(start.session.expect("a start names its session"));
        let moved: Vec<Event> = log.texts[..3]
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a text of the seed log");
                let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
                    panic!("a text of the seed log reads");
                };
                Event::new(EventFields {
                    run: Some(opened),
                    ..event.into_fields()
                })
                .unwrap_or_else(|why| panic!("the moved event keeps every rule: {why}"))
            })
            .collect();
        let (run_started, session_started) = (&moved[0], &moved[2]);
        let at = |minutes: i64| {
            Timestamp::from_unix_millis(session_started.at.unix_millis() + minutes * 60_000)
                .expect("a time of the test")
        };
        let ended = |like_event: &Event, minute: i64, n: u8| {
            like(
                like_event,
                at(minute),
                n,
                false,
                None,
                session::Ended {
                    cause: EndCause::Closed {},
                    harness_id: None,
                },
            )
        };
        let view = |texts: &[String], minute: i64| {
            let views = standing_of(&world, texts).views(at(minute));
            let view = views
                .runs
                .iter()
                .find(|view| view.run.id == opened)
                .expect("the run opened around the session")
                .clone();
            (view.quiet_since, view.closes_at, view.duration)
        };
        let since_start = |minute: i64| between(run_started.at, at(minute));
        let hour = 60;
        let mut texts: Vec<String> = moved
            .iter()
            .map(|event| serde_json::to_string(event).expect("an event writes"))
            .collect();
        assert_eq!(
            view(&texts, 10),
            (None, None, since_start(10)),
            "not quiet while its session runs"
        );

        texts.push(ended(session_started, 3, 1));
        let quiet = (Some(at(3)), Some(at(3 + hour)), since_start(3));
        assert_eq!(
            view(&texts, 10),
            quiet,
            "quiet from the end of its session, closing an hour later, its duration to that end"
        );
        texts.push(like(
            run_started,
            at(3 + hour),
            2,
            false,
            None,
            hive_core::event::run::Ended {
                outcome: RunOutcome::Closed,
            },
        ));
        assert_eq!(view(&texts, 300), quiet, "both times hold after the close");

        texts.push(like(
            session_started,
            at(100),
            3,
            false,
            None,
            session::Resumed {
                rotation: None,
                placement: None,
            },
        ));
        let (quiet_since, closes_at, _) = view(&texts, 300);
        assert_eq!(
            (quiet_since, closes_at),
            (None, None),
            "a resume takes both back"
        );
        texts.push(ended(session_started, 120, 4));
        assert_eq!(
            view(&texts, 300),
            (Some(at(120)), Some(at(120 + hour)), since_start(120)),
            "the next end gives both again"
        );
        texts.push(like(
            run_started,
            at(130),
            6,
            false,
            run_started.actor.clone(),
            hive_core::event::run::Ended {
                outcome: RunOutcome::Stopped,
            },
        ));
        assert_eq!(
            view(&texts, 300),
            (None, None, since_start(130)),
            "a stop gives neither time, and the duration reads to the stop"
        );
        texts.push(like(
            session_started,
            at(140),
            7,
            false,
            None,
            session::Resumed {
                rotation: None,
                placement: None,
            },
        ));
        texts.push(ended(session_started, 150, 8));
        assert_eq!(
            view(&texts, 300),
            (Some(at(150)), Some(at(150 + hour)), since_start(150)),
            "a resume after the stop takes the stop back, and the next end gives both again"
        );

        let mut launched: Vec<String> = log.texts[..3].to_vec();
        launched.push(ended(&start, 3, 5));
        let views = standing_of(&world, &launched).views(at(10));
        let view = views
            .runs
            .iter()
            .find(|view| Some(view.run.id) == start.run)
            .expect("the run of the seed");
        assert_eq!(
            (view.quiet_since, view.closes_at),
            (None, None),
            "a run that Hive made and in which it launched nothing is never quiet"
        );
    }

    /// A run that a launch opened by itself is quiet from the last end of its session, as one that Hive
    /// opened around a session started by hand. A resume takes the close back and leaves a stop, and a
    /// run that has a plan is not quiet.
    #[test]
    fn a_run_that_a_launch_opened_by_itself_is_quiet_from_the_last_end_of_its_session() {
        use hive_core::event::{plan, run};

        let log = seed_log();
        let world = seed_world();
        let read = |text: &String| {
            let raw = RawValue::from_string(text.clone()).expect("a text of the seed log");
            let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
                panic!("a text of the seed log reads");
            };
            event
        };
        let (started, session) = (read(&log.texts[0]), read(&log.texts[2]));
        let person = started.actor.clone().expect("who started the run");
        let Data::RunStarted(data) = &started.data else {
            panic!("the first text of the seed starts a run");
        };
        let alone = run::Started {
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ..data.clone()
        };
        let at = |minutes: i64| {
            Timestamp::from_unix_millis(session.at.unix_millis() + minutes * 60_000)
                .expect("a time of the test")
        };
        let launched = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        let ended = session::Ended {
            cause: EndCause::Closed {},
            harness_id: None,
        };
        let resumed = session::Resumed {
            rotation: None,
            placement: None,
        };
        let end = |outcome| run::Ended { outcome };
        let by = Some(person);
        let mut texts = vec![
            like(&started, started.at, 1, false, by.clone(), alone.clone()),
            log.texts[1].clone(),
            like(&session, session.at, 2, false, by.clone(), launched),
            log.texts[2].clone(),
            like(&session, at(3), 3, false, None, ended.clone()),
        ];
        let view = |texts: &[String]| {
            let views = standing_of(&world, texts).views(at(300));
            let mut runs = views.runs.iter();
            let view = runs.find(|view| Some(view.run.id) == started.run);
            let view = view.expect("the run of the launch");
            let outcome = view.run.end.as_ref().map(|end| end.outcome);
            (view.quiet_since, view.closes_at, outcome)
        };
        let hour = 60;
        assert_eq!(view(&texts), (Some(at(3)), Some(at(3 + hour)), None));
        let swarm = Shape::Swarm {
            swarm: "review".parse().expect("a name"),
        };
        let nightly = hive_core::actor::Actor::Schedule {
            schedule: "nightly".parse().expect("a name"),
            project: Some(data.project),
        };
        for (what, shape, trigger, by) in [
            ("a swarm", swarm, Trigger::Person, by.clone()),
            (
                "a schedule",
                Shape::OneAgent {},
                Trigger::Schedule,
                Some(nightly),
            ),
        ] {
            let other = run::Started {
                shape: Some(shape),
                trigger,
                ..alone.clone()
            };
            let mut texts = texts.clone();
            texts[0] = like(&started, started.at, 1, false, by, other);
            assert_eq!(view(&texts), (None, None, None), "the run of {what}");
        }
        let plan = like(
            &started,
            at(70),
            4,
            false,
            by.clone(),
            plan::Approved { edited: false },
        );
        let closed = like(&started, at(63), 5, false, None, end(RunOutcome::Closed));
        let quiet = texts.clone();
        texts.push(closed);
        let is_closed = (Some(at(3)), Some(at(3 + hour)), Some(RunOutcome::Closed));
        assert_eq!(view(&texts), is_closed);
        texts.push(plan.clone());
        assert_eq!(view(&texts), (None, None, None), "a plan after the close");
        texts.pop();
        texts.push(like(&session, at(80), 6, false, None, resumed.clone()));
        assert_eq!(view(&texts), (None, None, None), "a resume after the close");

        let mut texts = quiet;
        texts.push(like(
            &started,
            at(10),
            7,
            false,
            by,
            end(RunOutcome::Stopped),
        ));
        texts.push(like(&session, at(80), 8, false, None, resumed));
        texts.push(like(&session, at(90), 9, false, None, ended));
        assert_eq!(
            view(&texts),
            (None, None, Some(RunOutcome::Stopped)),
            "a stop stands although the session goes on"
        );
    }

    /// Hive goes on with a session of the person, and they take it back into a terminal while the process of Hive
    /// runs on.
    #[test]
    fn a_session_is_run_by_hive_while_its_process_is_the_last_one() {
        let log = seed_log();
        let world = seed_world();
        let session = event_with(&log, r#""kind":"session.started""#);
        let resumed = session::Resumed {
            rotation: None,
            placement: None,
        };
        let ended = session::Ended {
            cause: EndCause::Closed {},
            harness_id: None,
        };
        let by_hive = Event::new(EventFields {
            id: EventId::new(session.at, [0x2e; hive_core::id::RANDOM_BYTES]),
            source: Source::Hive,
            data: resumed.clone().into(),
            ..(*session).clone()
        });
        let by_hive = by_hive.expect("an event of Hive");
        let person = Some(hive_core::actor::Actor::Person {
            person: log.views.installation.person,
        });
        let goes_on = |of: &Event, minutes: i64, actor| {
            let n = u8::try_from(minutes).expect("a small number");
            like(of, minute(&log, minutes), n, false, actor, resumed.clone())
        };
        let ends = |minutes: i64| {
            let n = u8::try_from(minutes).expect("a small number");
            like(
                &session,
                minute(&log, minutes),
                n,
                false,
                None,
                ended.clone(),
            )
        };
        let launched = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        let launched = like(
            &by_hive,
            minute(&log, 85),
            85,
            false,
            person.clone(),
            launched,
        );
        let mut texts = log.texts.clone();
        for (what, text, run_by_hive, taken) in [
            (
                "the person is alone in it, in a second terminal",
                goes_on(&session, 69, None),
                false,
                None,
            ),
            ("the person closed it", ends(70), false, None),
            (
                "a stop was not carried out",
                goes_on(&by_hive, 71, None),
                false,
                None,
            ),
            (
                "Hive goes on with it",
                goes_on(&by_hive, 72, person.clone()),
                true,
                None,
            ),
            (
                "the hook of its process",
                goes_on(&session, 73, None),
                true,
                None,
            ),
            (
                "a terminal beside it",
                goes_on(&session, 74, None),
                true,
                Some(74),
            ),
            ("a stop of Hive's process", ends(75), false, None),
            (
                "which was not carried out",
                goes_on(&by_hive, 76, None),
                true,
                None,
            ),
            ("Hive's process is gone", ends(77), false, None),
            (
                "Hive goes on once more",
                goes_on(&by_hive, 78, person.clone()),
                true,
                None,
            ),
            (
                "the hook of that process",
                goes_on(&session, 79, None),
                true,
                None,
            ),
            ("which ends, and nobody else came", ends(80), true, None),
            (
                "Hive goes on again",
                goes_on(&by_hive, 81, person),
                true,
                None,
            ),
            (
                "its process ends before its hook came",
                ends(82),
                true,
                None,
            ),
            (
                "so the next hook is that of a terminal",
                goes_on(&session, 83, None),
                false,
                Some(83),
            ),
            (
                "and of a second one",
                goes_on(&session, 84, None),
                false,
                Some(83),
            ),
            ("Hive launches it", launched.clone(), true, None),
            (
                "no hook of a launch says a resume, so this is a terminal",
                goes_on(&session, 86, None),
                true,
                Some(86),
            ),
            (
                "which was killed, and Hive says that its own process runs on",
                goes_on(&by_hive, 87, None),
                true,
                None,
            ),
            (
                "one more terminal",
                goes_on(&session, 88, None),
                true,
                Some(88),
            ),
            ("which stays as Hive's process ends", ends(89), false, None),
        ] {
            texts.push(text);
            let views = standing_of(&world, &texts).views(minute(&log, 90));
            let view = session_view(&views, session.session);
            assert_eq!(view.run_by_hive, run_by_hive, "{what}");
            let taken = taken.map(|minutes| minute(&log, minutes));
            assert_eq!(view.taken_since, taken, "{what}");
            let is_launched = texts.contains(&launched);
            assert_eq!(view.goes_on_in_hive, !is_launched, "{what}");
        }
    }

    /// A placement that the router chose speaks against it without the launch, which a log may have lost.
    #[test]
    fn hive_goes_on_with_no_session_that_the_router_placed() {
        let folder = crate::golden::logs().join("export-214");
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let last = log.views.checkpoints.last().expect("a checkpoint");
        let launch = r#""kind":"session.launched""#;
        let rest = log.texts.iter().filter(|text| !text.contains(launch));
        let views = standing_of(&kit_world(&log, last), rest).views(last.at);
        let (chosen, observed): (Vec<_>, Vec<_>) =
            (views.sessions.iter()).partition(|view| view.session.placement.reason().is_some());
        assert!(!chosen.is_empty() && !observed.is_empty());
        assert!(chosen.iter().all(|view| !view.goes_on_in_hive));
        assert!(observed.iter().all(|view| view.goes_on_in_hive));
    }

    /// A run is quiet only where its id is derived from the first session of a root agent of the
    /// run: not where it is derived from the session of a worker, nor from a later session of the
    /// root agent, however long ago every session of the run ended. The sessions of an agent that a
    /// template started do not count.
    #[test]
    fn a_run_is_quiet_only_where_its_id_comes_from_the_first_session_of_a_root_agent() {
        let log = seed_log();
        let world = seed_world();
        let start = event_with(&log, r#""kind":"session.started""#);
        let root = start.agent.expect("a start names its agent");
        let at = |minutes: i64| {
            Timestamp::from_unix_millis(start.at.unix_millis() + minutes * 60_000)
                .expect("a time of the test")
        };
        let new_id = |n: u8| {
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[1] = 0x1e;
            random[2] = n;
            random
        };
        let event = |minute: i64,
                     n: u8,
                     agent: AgentId,
                     session: Option<SessionId>,
                     actor: Option<hive_core::actor::Actor>,
                     data: Data| {
            Event::new(EventFields {
                id: EventId::new(at(minute), new_id(n)),
                at: at(minute),
                node: start.node,
                source: start.source.clone(),
                run: start.run,
                agent: Some(agent),
                session,
                turn: None,
                actor,
                data,
            })
            .unwrap_or_else(|why| panic!("the event of the test keeps every rule: {why}"))
        };
        let (worker, templated) = (
            AgentId::new(at(1), new_id(1)),
            AgentId::new(at(1), new_id(7)),
        );
        let (of_worker, later, of_templated) = (
            SessionId::new(at(1), new_id(2)),
            SessionId::new(at(2), new_id(3)),
            SessionId::new(at(1), new_id(8)),
        );
        let started = |minute: i64, n: u8, agent: AgentId, session: SessionId| {
            event(
                minute,
                n,
                agent,
                Some(session),
                None,
                session::Started {
                    harness: "claude-code".parse().expect("a harness"),
                    workspace: match &start.data {
                        Data::SessionStarted(data) => data.workspace,
                        _ => panic!("the start of a session"),
                    },
                    harness_id: None,
                }
                .into(),
            )
        };
        let agent_started = |n: u8, agent: AgentId, name: &str, template: Option<&str>| {
            event(
                1,
                n,
                agent,
                None,
                Some(match template {
                    None => hive_core::actor::Actor::Agent { agent: root },
                    Some(_) => hive_core::actor::Actor::Person {
                        person: log.views.installation.person,
                    },
                }),
                hive_core::event::agent::Started {
                    parent: template.is_none().then_some(root),
                    step: None,
                    template: template.map(|template| template.parse().expect("a template")),
                    name: name.parse().expect("a name of the test"),
                    role: None,
                    hosting: Hosting::OwnSession,
                    brief: None,
                    worker: None,
                }
                .into(),
            )
        };
        let mut events: Vec<Event> = log.texts[..3]
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a text of the seed log");
                let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
                    panic!("a text of the seed log reads");
                };
                *event
            })
            .collect();
        events.push(agent_started(1, worker, "developer", None));
        events.push(started(1, 2, worker, of_worker));
        events.push(started(2, 3, root, later));
        // An agent that a template started, whose session never ends: no session of it counts.
        events.push(agent_started(7, templated, "reviewer", Some("review")));
        events.push(started(1, 8, templated, of_templated));
        let ended: Vec<Event> = [(&start, 5, 4), (&events[4], 6, 5), (&events[5], 7, 6)]
            .into_iter()
            .map(|(like_event, minute, n)| {
                let text = like(
                    like_event,
                    at(minute),
                    n,
                    false,
                    None,
                    session::Ended {
                        cause: EndCause::Closed {},
                        harness_id: None,
                    },
                );
                let raw = RawValue::from_string(text).expect("a text of the test");
                let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
                    panic!("a text of the test reads");
                };
                *event
            })
            .collect();
        let quiet_with = |derived_from: SessionId, ends: usize| {
            let run = RunId::derived(derived_from);
            let texts: Vec<String> = events
                .iter()
                .chain(&ended[..ends])
                .map(|event| {
                    let moved = Event::new(EventFields {
                        run: Some(run),
                        ..event.clone().into_fields()
                    })
                    .unwrap_or_else(|why| panic!("the moved event keeps every rule: {why}"));
                    serde_json::to_string(&moved).expect("an event writes")
                })
                .collect();
            let views = standing_of(&world, &texts).views(at(600));
            let view = views
                .runs
                .iter()
                .find(|view| view.run.id == run)
                .expect("the run of the test");
            (view.quiet_since, view.closes_at)
        };
        let quiet = |derived_from: SessionId| quiet_with(derived_from, ended.len());
        let first = start.session.expect("a start names its session");
        assert_eq!(
            quiet(first),
            (Some(at(7)), Some(at(67))),
            "quiet from the last end, where its id comes from the first session of its root"
        );
        assert_eq!(
            quiet_with(first, 2),
            (None, None),
            "not while a session of it has no end"
        );
        assert_eq!(
            quiet(of_worker),
            (None, None),
            "not where its id comes from the session of a worker"
        );
        assert_eq!(
            quiet(later),
            (None, None),
            "not where its id comes from a later session of its root"
        );
    }

    /// A log of one session, made event by event: a run of the world of the seed log, an agent and its
    /// session, begun by Hive at second 0. What Hive writes says nothing of who saw the agent at work.
    struct Made {
        texts: Vec<String>,
        run: hive_core::id::RunId,
        coordinator: AgentId,
        session: SessionId,
        n: u8,
    }

    impl Made {
        fn at(second: u64) -> Timestamp {
            Timestamp::from_unix_millis(1_893_484_800_000 + i64::try_from(second * 1000).unwrap())
                .expect("a time of the test")
        }

        fn random(&mut self) -> [u8; hive_core::id::RANDOM_BYTES] {
            self.n += 1;
            let mut random = [0; hive_core::id::RANDOM_BYTES];
            random[1] = 0x1e;
            random[3] = self.n;
            random
        }

        fn new(world: &Stated) -> Self {
            let ids = [
                [1; hive_core::id::RANDOM_BYTES],
                [2; hive_core::id::RANDOM_BYTES],
            ];
            let mut log = Self {
                texts: Vec::new(),
                run: hive_core::id::RunId::new(Self::at(0), ids[0]),
                coordinator: AgentId::new(Self::at(0), ids[0]),
                session: SessionId::new(Self::at(0), ids[1]),
                n: 0,
            };
            let person = hive_core::id::PersonId::new(Self::at(0), ids[0]);
            let run = hive_core::event::run::Started {
                project: world.projects[0].id,
                name: "made".parse().expect("a name"),
                trigger: hive_core::spine::Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: None,
                ticket: None,
                owner: person,
            };
            log.push((0, Source::Hive), None, false, run);
            log.starts((0, Source::Hive), log.coordinator, "coordinator", None);
            let session = session::Started {
                harness: "claude-code".parse().expect("a name"),
                workspace: hive_core::id::WorkspaceId::new(Self::at(0), ids[0]),
                harness_id: None,
            };
            log.push((0, Source::Hive), Some(log.coordinator), true, session);
            log
        }

        fn push(
            &mut self,
            (second, source): (u64, Source),
            agent: Option<AgentId>,
            in_session: bool,
            data: impl Into<Data>,
        ) -> EventId {
            let at = Self::at(second);
            let random = self.random();
            let data: Data = data.into();
            let name = data.name().to_owned();
            let in_turn = name.starts_with("tool.") || name.starts_with("turn.");
            let actor = (name == "run.started").then(|| hive_core::actor::Actor::Person {
                person: hive_core::id::PersonId::new(Self::at(0), [1; hive_core::id::RANDOM_BYTES]),
            });
            let mut fields = EventFields {
                id: EventId::new(at, random),
                at,
                node: hive_core::id::NodeId::new(Self::at(0), [1; hive_core::id::RANDOM_BYTES]),
                source: source.clone(),
                run: Some(self.run),
                agent,
                session: in_session.then_some(self.session),
                turn: in_turn.then(|| {
                    hive_core::id::TurnId::new(Self::at(0), [1; hive_core::id::RANDOM_BYTES])
                }),
                actor,
                data,
            };
            if let Some(about) = fields.data.about() {
                let kind = KindName::try_from(name).expect("a kind");
                fields.id = EventId::reported(&ReportKey {
                    about,
                    kind,
                    source,
                });
            } else if let Some(key) = fields.key() {
                fields.id = EventId::derived(&key);
            }
            let id = fields.id;
            let event = Event::new(fields).unwrap_or_else(|why| panic!("an event: {why}"));
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
            id
        }

        fn starts(
            &mut self,
            by: (u64, Source),
            agent: AgentId,
            name: &str,
            worker: Option<hive_core::event::agent::Worker>,
        ) {
            let data = hive_core::event::agent::Started {
                parent: worker.is_some().then_some(self.coordinator),
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting: if worker.is_some() {
                    Hosting::InSession
                } else {
                    Hosting::OwnSession
                },
                brief: None,
                worker,
            };
            self.push(by, Some(agent), false, data);
        }

        fn worker(&self, name: &str) -> (AgentId, hive_core::event::agent::Worker) {
            let worker = hive_core::event::agent::Worker {
                session: self.session,
                harness_id: ExternalId::from_reported(name).expect("an id"),
            };
            (AgentId::worker(self.session, &worker.harness_id), worker)
        }

        fn worker_starts(&mut self, by: (u64, Source), name: &str) -> AgentId {
            let (agent, worker) = self.worker(name);
            self.starts(by, agent, name, Some(worker));
            agent
        }

        fn worker_ends(&mut self, by: (u64, Source), name: &str) {
            let (agent, worker) = self.worker(name);
            let data = hive_core::event::agent::Finished::of(AgentOutcome::Done, Some(worker));
            self.push(by, Some(agent), false, data);
        }

        /// The request that the import of a transcript wrote, as it writes every one of a session that
        /// Hive did not launch, whether hooks watched it or not.
        fn request(&mut self, second: u64, agent: AgentId) {
            let data = model_request::Completed {
                harness_id: None,
                model: DialSetting::from_reported("model-a").expect("a model"),
                tokens: TokenCounts::ZERO,
                billing: Billing::NONE,
            };
            self.push((second, Source::TranscriptImport), Some(agent), true, data);
        }

        fn prompt(&mut self, second: u64) {
            self.prompt_by((second, Source::Hook));
        }

        fn prompt_by(&mut self, by: (u64, Source)) {
            let data = hive_core::event::turn::Started { harness_id: None };
            self.push(by, Some(self.coordinator), true, data);
        }

        fn call(&mut self, second: u64, agent: AgentId) {
            let data = tool::Called {
                harness_id: None,
                tool: ExternalId::from_reported("Read").expect("a tool"),
                class: None,
            };
            self.push((second, Source::Hook), Some(agent), true, data);
        }

        /// The report by telemetry of a call whose end is `about`, or of one that failed, of which it
        /// writes no end.
        fn reported(&mut self, second: u64, agent: AgentId, about: Option<EventId>, took: u64) {
            let random = self.random();
            let data = tool::Reported {
                about: about.unwrap_or_else(|| EventId::new(Self::at(second), random)),
                on: tool::ReportOn::Finished {
                    result_size: None,
                    duration: Some(Duration::from_millis(took * 1000).expect("a duration")),
                },
            };
            self.push((second, Source::Telemetry), Some(agent), true, data);
        }

        fn end(&mut self, second: u64, agent: AgentId, outcome: ToolOutcome) -> EventId {
            let data = tool::Finished {
                harness_id: None,
                tool: ExternalId::from_reported("Read").expect("a tool"),
                outcome,
            };
            self.push((second, Source::Telemetry), Some(agent), true, data)
        }

        /// Each agent at second 200, by its name: the seconds of its model and of its tools, and whether
        /// those are not known. The projection of time gives the same of the same texts.
        fn times(&self, world: &Stated) -> Vec<(String, u64, u64, bool)> {
            use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
            use hive_store::projections::cost::spine::Spine;

            let at = Self::at(200);
            let views = standing_of(world, &self.texts).views(at);
            let id = hive_core::clock::Draw::given(at, [7; hive_core::id::RANDOM_BYTES]);
            let mut store = MemoryStore::new(StoreId::new(id));
            store
                .append(self.texts.clone())
                .expect("the texts are kept");
            let mut time = hive_store::projections::time::Time::default();
            let mut tree = hive_store::projections::tree::Tree::default();
            rebuild(&mut time, &store.reader()).expect("the store reads");
            rebuild(&mut tree, &store.reader()).expect("the store reads");
            let spine = Spine::of(&tree);
            (views.agents.iter())
                .map(|view| {
                    let name = view.agent.name.as_str().to_owned();
                    let split = time.agent(&spine, view.agent.id, at).expect("a time");
                    assert_eq!(
                        view.time,
                        AgentTime {
                            total: split.total,
                            model: split.model,
                            tools: split.tools,
                            tools_unknown: split.tools_unknown,
                            waiting: split.waiting,
                        },
                        "the kit reads the time of {name} as the projection does"
                    );
                    let seconds = |time: Duration| time.as_millis() / 1000;
                    let AgentTime {
                        model,
                        tools,
                        tools_unknown,
                        ..
                    } = view.time;
                    (name, seconds(model), seconds(tools), tools_unknown)
                })
                .collect()
        }
    }

    fn said(rows: &[(&str, u64, u64, bool)]) -> Vec<(String, u64, u64, bool)> {
        (rows.iter())
            .map(|(name, model, tools, unknown)| ((*name).to_owned(), *model, *tools, *unknown))
            .collect()
    }

    #[test]
    fn a_request_that_no_source_timed_takes_the_time_since_the_latest_event_of_its_own_agent() {
        let world = seed_world();
        let mut log = Made::new(&world);
        let coordinator = log.coordinator;
        log.prompt(1);
        let one = log.worker_starts((10, Source::Hook), "one");
        let two = log.worker_starts((12, Source::Hook), "two");
        log.request(30, one);
        log.request(31, two);
        log.request(40, coordinator);
        // A stop that a hook saw is no event of the parent. The worker is taken up again after the
        // request of its parent, and its pause is none of its model.
        log.worker_ends((45, Source::Hook), "one");
        log.request(90, coordinator);
        log.request(100, one);
        assert_eq!(
            log.times(&world),
            said(&[
                ("coordinator", 39 + 50, 0, false),
                ("one", 20 + 10, 0, false),
                ("two", 19, 0, false),
            ]),
            "Reading::asked_since in crates/hive-testkit/src/golden/standing.rs"
        );
    }

    #[test]
    fn the_time_of_the_tools_of_a_session_that_was_only_imported_is_not_known() {
        let world = seed_world();
        let mut log = Made::new(&world);
        let coordinator = log.coordinator;
        log.request(5, coordinator);
        let one = log.worker_starts((10, Source::TranscriptImport), "one");
        log.request(30, one);
        // The end stands at the result that the parent waited for.
        log.worker_ends((45, Source::TranscriptImport), "one");
        log.request(50, coordinator);
        assert_eq!(
            log.times(&world),
            said(&[("coordinator", 5 + 5, 0, true), ("one", 20, 0, true)])
        );
        // It goes on under the hooks: a call that was refused has no time, and the next one has.
        log.prompt(60);
        log.call(70, coordinator);
        log.end(75, coordinator, ToolOutcome::Refused);
        let first = |log: &Made| log.times(&world).swap_remove(0);
        assert_eq!(first(&log), ("coordinator".to_owned(), 10, 0, true));
        log.call(80, coordinator);
        log.end(84, coordinator, ToolOutcome::Ok);
        assert_eq!(first(&log), ("coordinator".to_owned(), 10, 4, false));
    }

    #[test]
    fn an_end_without_its_call_is_a_call_whose_time_is_not_known() {
        let world = seed_world();
        for (outcome, unknown) in [
            (ToolOutcome::Ok, true),
            (ToolOutcome::Failed, true),
            (ToolOutcome::Interrupted, true),
            (ToolOutcome::Refused, false),
        ] {
            let mut log = Made::new(&world);
            let coordinator = log.coordinator;
            log.prompt(1);
            let one = log.worker_starts((2, Source::Hook), "one");
            log.end(9, one, outcome);
            assert_eq!(
                log.times(&world),
                said(&[("coordinator", 0, 0, false), ("one", 0, 0, unknown)]),
                "{outcome:?}"
            );
            log.call(20, one);
            log.end(23, one, ToolOutcome::Ok);
            log.request(30, coordinator);
            assert_eq!(
                log.times(&world),
                said(&[("coordinator", 29, 0, false), ("one", 0, 3, false)]),
                "{outcome:?}, and a call with its time"
            );
        }
    }

    #[test]
    fn a_report_without_the_end_of_its_call_is_a_call_whose_time_is_not_known() {
        let world = seed_world();
        let mut log = Made::new(&world);
        log.prompt(1);
        let one = log.worker_starts((2, Source::Hook), "one");
        log.reported(9, one, None, 3);
        assert_eq!(
            log.times(&world),
            said(&[("coordinator", 0, 0, false), ("one", 0, 0, true)])
        );
        // Where the log holds the end, the end says it: a call that was refused never ran.
        let mut log = Made::new(&world);
        let coordinator = log.coordinator;
        log.prompt(1);
        let end = log.end(9, coordinator, ToolOutcome::Refused);
        log.reported(9, coordinator, Some(end), 3);
        assert_eq!(log.times(&world), said(&[("coordinator", 0, 0, false)]));
        // The stream of a launch leaves the calls to the hooks, and says nothing of who saw them.
        let mut log = Made::new(&world);
        let coordinator = log.coordinator;
        log.prompt_by((1, Source::LaunchStream));
        log.request(5, coordinator);
        assert_eq!(log.times(&world), said(&[("coordinator", 4, 0, true)]));
    }
}
