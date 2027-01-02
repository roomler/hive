//! What the routes of phase 1 give: a view of each resource, and the envelope around it.
//!
//! A view is a record of `hive-core` as it stands, where the core has one, with what the cockpit
//! shows beside it in a wrapper of this contract. The record is embedded whole and never copied
//! field by field, so that it has one definition and one schema: `run` in [`RunView`] is the
//! `Run` that the projection of the tree holds. What the projections add (totals, durations, the
//! state of a session, its cache) is a field of the wrapper. A fact that a later build adds goes
//! into the wrapper as a new field, and a client ignores a field that it does not know.
//!
//! Every answer that shows the state of things says as of when: the cursor of the last event that
//! it reflects, and the time at which it was made. A client that loads a view and then opens the
//! live stream after that cursor misses nothing between the two.
//!
//! A view is written by the server and read by a client. The wrappers of this module take a field
//! that they do not know, and each of their lists of values reads a value that it does not know as
//! `other`. The records of `hive-core` inside them are closed: they are the stored form of events,
//! and they refuse a field that they do not know, as `hive-core` says. So a client that reads with
//! these types reads the answers of its own revision, and asks `GET /v1/installation` first, whose
//! type holds no such record and no closed list ([`Installation`]). What a request takes is strict
//! instead ([`crate::contract::query`]).
//!
//! # The first screen
//!
//! Every figure of the cockpit's first screen (`docs/concepts/cockpit.md`, the terminal layout)
//! and every line of an agent's card (`docs/concepts/run.md`, "What an agent's card shows"), with
//! the field of a view that gives it, or the block that brings it where phase 1 cannot know it. A
//! route is named by its id in [`crate::contract::routes::ROUTES`]. `at` is the `at` of the answer,
//! and "its session" is the session that [`AgentView::current`] names.
//!
//! A field of a view is there when an event can say it: a projection fills every field from the
//! events of the log, so a field whose fact no kind of event carries yet would stay empty in every
//! server. Such a figure waits for the block that adds its kind, and the field comes with it, which
//! costs nothing, since a revision within a major version only adds.
//!
//! | Where | Figure | From |
//! |---|---|---|
//! | header | the node, `laptop` | `nodes.list`: [`NodeView::name`] of the node whose `home` is true. A landscape names it (B54), and it is `null` before |
//! | header | `3 nodes online` | `nodes.list`: the items whose [`NodeView::state`] is `online` |
//! | header | `projects: all` | the `narrowed` of the answers, `null` for all |
//! | header | the day and the time | `at`, in [`Installation::zone`] |
//! | needs you | the count, `(4)` | `sessions.list?needs_you=true`: its items ([`SessionView::needs_you`]) |
//! | needs you | the agent, `reviewer` | [`AgentView::agent`] of the session's agent: its name and its role |
//! | needs you | the run, `shop/export-214` | [`RunView::project_path`] and the name of [`RunView::run`], by [`SessionView::run`] |
//! | needs you | the question, `keep the retry?` | the inbox (B33, phase 2). Phase 1 knows that the session waits, by [`SessionView::state`] |
//! | needs you | `3 blocked` | the inbox (B33) |
//! | needs you | `cold in 9m` | [`CacheView::cold_at`] of the session, against `at` |
//! | needs you | a budget, `budget $229 of $250: raise it?` | budgets (B36, phase 2) |
//! | needs you | a plan, `plan: 1 question`, `not started` | the planner (B45, phase 3) |
//! | runs | the count, `(4 active)` | `runs.list?ended=false` |
//! | runs | the run and its project, `export-214 shop-backend` | the name of [`RunView::run`], [`RunView::project_path`] |
//! | runs | `3h12m` | [`RunView::duration`] |
//! | runs | `$18.40` | [`RunView::cost`] |
//! | runs | `[#####---] 4/6` | [`RunView::tasks`] |
//! | runs | `needs you`, `running`, `done` | [`RunView::needs_you`], the end of [`RunView::run`] |
//! | runs | `quiet since 14:02, closes 15:02` | [`RunView::quiet_since`] and [`RunView::closes_at`] |
//! | runs | the plan row, `plan code <1s matched` | the card of the plan (B45, B50, phase 3) |
//! | agent row | `coordinator`, `developer-1` | [`AgentView::agent`]: its name and its role, and its parent for the tree |
//! | agent row | `deep`, `standard` | the tier of the placement of its session, [`SessionView::session`] |
//! | agent row | `A`, `B`, `C` | the account of that placement, as [`AccountView::reference`] names it, with [`AccountView::account`] and [`AccountView::order`] |
//! | agent row | `laptop` | the node of that placement, and [`NodeView::name`] |
//! | agent row | `w1`, `w2` | the workspace of that placement, by its id. Its name comes with the workspaces of the orchestrator (B43, phase 3) |
//! | agent row | `in-session` | the hosting of [`AgentView::agent`] |
//! | agent row | `codex` | the harness of that placement |
//! | agent row | `g2` | [`AgentView::generations`] |
//! | agent row | `3h12m` | [`AgentTime::total`] |
//! | agent row | `warm 38m` | [`CacheView::warm`] and [`CacheView::cold_at`] of its session |
//! | agent row | `ctx 41%` | [`ContextView::share`] of its session |
//! | agent row | `$6.10` | [`AgentView::cost`] |
//! | agent row | `done`, `running`, `WAITING 12m` | the end of [`AgentView::agent`], [`SessionView::state`] and [`SessionView::since`] of its session |
//! | limits | the account, `A` | [`AccountView`], in the list's order |
//! | limits | `5h [####----] 46%`, `wk [######--]` | [`AccountView::limits`]: the window of [`LimitView::limit`], [`LimitView::used_now`] |
//! | today | `$251` | `cost.get?from=<today>&to=<today>`: the cost of its `total`, today by `at` in [`Installation::zone`] |
//! | today | `deep 61%`, `standard 30%`, `fast 6%`, `bulk 3%` | `cost.get?by=tier` of the same days: the cost of each row against the total |
//! | today | `cache hit 97%` | the tokens of the same total: the cache read against the input of every class |
//! | today | `cold starts 4  $11` | `cold_starts` and `cold_start_cost` of the same total, added for this screen |
//! | card, identity | role, name, hosting | [`AgentView::agent`] |
//! | card, identity | workspace | the workspace of the placement of its session, by its id. Its name comes with B43 |
//! | card, placement | harness, tier, model and effort, account, node | the placement of its session |
//! | card, placement | and why | the reason of that placement, and `placements.list` for what the router decided |
//! | card, session | generation | [`AgentView::generations`], and the generation of each session in `runs.tree` |
//! | card, session | cache state and time left | [`SessionView::cache`] |
//! | card, session | context share | [`SessionView::context`] |
//! | card, session | compactions | [`SessionView::compactions`] |
//! | card, work | status | the end of [`AgentView::agent`], [`SessionView::state`] |
//! | card, work | tasks | [`AgentView::tasks`] |
//! | card, work | checklist progress | tasks and checklists (B42, phase 3) |
//! | card, uses | tools by class with their counts | `agents.uses`: [`Uses::tools`] |
//! | card, uses | MCP servers | the servers attached to a session and the calls of their tools, once an event says them: the adapters report them (B12, B32) and the optimizer reads them (B37) |
//! | card, uses | skills loaded | the skills offered to a session and loaded, once an event says them: the adapters report them (B12, B32) and the optimizer reads them (B37) |
//! | card, uses | connectors | connectors (B55, phase 4) |
//! | card, uses | scripts | script steps and checklist scripts (B44, B42, phase 3) |
//! | card, uses | templates | templates (B46, phase 3) |
//! | card, totals | duration, split into model, tools and waiting | [`AgentView::time`] |
//! | card, totals | requests | [`AgentView::requests`] |
//! | card, totals | tokens by class | [`AgentView::tokens`], added for this card |
//! | card, totals | cost | [`AgentView::cost`] |

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::account::{Account, Limit, LimitWindow, Share};
use hive_core::actor::Actor;
use hive_core::cost::{CostError, Count, Money, TokenCounts};
use hive_core::event::EventId;
use hive_core::event::placement::Decided;
use hive_core::event::tool::ToolClass;
use hive_core::event::workspace::Folder;
use hive_core::handle::Handle;
use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::name::{HarnessName, LandscapeName};
use hive_core::needs::NeedsYouId;
use hive_core::placement::{AccountRef, Placement};
use hive_core::spine::{Agent, Project, Run, Session};
use hive_core::time::{Duration, Timestamp};

use super::cursor::{Cursor, PageToken};
use super::resource::Resource;

/// A page of a list. Serialised as
/// `{"cursor":"...","at":"...","narrowed":null,"items":[...],"next":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "{T}Page")]
pub struct Page<T> {
    /// The cursor of the last event that the page reflects.
    pub cursor: Cursor,
    /// When the server made the page. A duration of something that is still open is as of then.
    pub at: Timestamp,
    /// The projects that the page covers, every subtree expanded, or `null` where the request named
    /// none and the page covers them all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The items, in the order of the list.
    pub items: Vec<T>,
    /// Where the next page starts, or `null` on the last page.
    pub next: Option<PageToken>,
}

/// A page of a list that can leave out what belongs to an empty run, which the lists of the runs,
/// the agents and the sessions are. It says how many it left out.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "{T}Page")]
pub struct SiftedPage<T> {
    /// The cursor of the last event that the page reflects.
    pub cursor: Cursor,
    /// When the server made the page. A duration of something that is still open is as of then.
    pub at: Timestamp,
    /// The projects that the page covers, every subtree expanded, or `null` where the request named
    /// none and the page covers them all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The items, in the order of the list.
    pub items: Vec<T>,
    /// Where the next page starts, or `null` on the last page.
    pub next: Option<PageToken>,
    /// How many items the page passed over because they belong to an empty run, where the request
    /// said `empty=false`: those that the rest of the request keeps, from the place where the page
    /// starts to the place where the next one does, or to the end of the list on the last page. So
    /// the pages of a walk add up to all that the list leaves out. Without `empty=false` it is
    /// `null`, and an answer leaves it out then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<Count>,
}

impl<T> SiftedPage<T> {
    /// A page with how many items it left out.
    pub fn of(page: Page<T>, left_out: Option<Count>) -> Self {
        let Page {
            cursor,
            at,
            narrowed,
            items,
            next,
        } = page;
        Self {
            cursor,
            at,
            narrowed,
            items,
            next,
            left_out,
        }
    }
}

/// One thing. Serialised as `{"cursor":"...","at":"...","item":{...}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "{T}One")]
pub struct One<T> {
    /// The cursor of the last event that the answer reflects.
    pub cursor: Cursor,
    /// When the server made the answer.
    pub at: Timestamp,
    /// The thing.
    pub item: T,
}

/// `GET /v1/installation`: one Hive, and what it serves.
///
/// It is what a client of another revision reads first, to learn the revision of the server and
/// what it serves. So it holds no record of `hive-core` and no closed list, at any depth: every
/// object in it takes a field that it does not know, and every list of values reads a value that
/// it does not know as `other`. A test holds that for the type as it is generated.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Installation {
    /// The version of the API: the major version of every path, and its revision.
    pub api: ApiVersion,
    /// The version of the build that answers, such as `0.1.0`.
    pub build: String,
    /// The node of the home: the node the daemon runs on.
    pub node: NodeId,
    /// The person of the installation, the actor of its own token.
    pub person: PersonId,
    /// The time zone in which a day of the cost is counted: an IANA name such as `Europe/Vienna`,
    /// or `UTC`.
    pub zone: String,
    /// The resources this server serves.
    pub serves: Vec<Resource>,
    /// The resources that are reserved by name.
    pub reserved: Vec<Resource>,
    /// What a person has to know of the sanitizer now, and left out where that is nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sanitizer: Option<SanitizerState>,
    /// The sessions that wait for their folder, and left out where none does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<SessionsThatWait>,
    /// How many events of the log of the server are not known that may have been a stop or a limit of the person, or
    /// money that was spent, as where a disk lost what they said. One that the person accepted
    /// (`unknown-events.accept`) is not counted. It is left out where there is none. The command `hive db check`
    /// names each event that is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_events: Option<NonZeroU32>,
}

/// The most sessions that [`SessionsThatWait::first`] names.
pub const WAIT_MOST: usize = 50;

/// The sessions of which the daemon keeps the inputs until their folder answers. The project of a session
/// is that of the folder in which it began, and the disk gives no answer for that folder yet. Once it does,
/// the daemon files what it kept.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SessionsThatWait {
    /// How many sessions these are.
    pub count: u32,
    /// The first of them, the one that waits longest before the others, 50 at most
    /// ([`WAIT_MOST`]).
    pub first: Vec<SessionThatWaits>,
}

/// One session that waits for its folder. Serialised as `{"session":"<id>","harness":"claude-code",
/// "folder":"/work/shop","since":"2026-12-23T17:00:00.000Z","kept":12}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SessionThatWaits {
    /// The session.
    pub session: SessionId,
    /// Its harness.
    pub harness: HarnessName,
    /// The folder for which it waits, as the harness named it. It is given only where the sanitizer of the
    /// server passes it as it is, by its values and its patterns. It is left out where the sanitizer does
    /// not, and where the server has none that passes a text. It may hold a sign that a screen does not
    /// show, and a client looks through it itself before it shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<Folder>,
    /// Since when it waits: when its first input came, also where nothing of it is kept.
    pub since: Timestamp,
    /// How many of its inputs are kept.
    pub kept: u32,
    /// How many of its inputs had no room and are lost, and left out where none is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lost: Option<u32>,
}

/// What a person has to know now of the sanitizer of an installation (`docs/concepts/sanitizer.md`, the
/// rules): that it is closed, and which secrets have to be rotated.
///
/// Each state is a name of its own, so that a client reads one that a later revision adds as a state
/// of which it can say nothing, and not as a sanitizer that does all that it is for. Serialised as
/// `{"closed":{"since":"2026-12-23T17:00:00.000Z","why":"..."},"rotate":{"count":1,"first":[...]}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SanitizerState {
    /// The vault gives no values: no body is stored, and a name in an event is checked against no more
    /// than the values that were known last. It ends by itself once the vault answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<SanitizerClosed>,
    /// The secrets to rotate: each secret whose value went where it cannot be taken back, into the log or
    /// to a model, until it is marked as rotated or is removed. Left out where there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<SecretsToRotate>,
}

/// The most secrets that [`SecretsToRotate::first`] names.
pub const ROTATE_MOST: usize = 50;

/// The secrets that a person has to rotate, since their value went where it cannot be taken back: into
/// the log, which only grows, or to a model, in a prompt that was sent, in the result of a call or in the
/// words with which a call failed. One that both hold is one entry.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretsToRotate {
    /// How many there are in all.
    pub count: u32,
    /// The first of them by the name of the handle, 50 at most ([`ROTATE_MOST`]).
    pub first: Vec<SecretToRotate>,
}

/// One secret that a person has to rotate: its handle alone, and nothing of its value. Serialised as
/// `{"handle":"vault:acme/reports-db","event":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretToRotate {
    /// The handle.
    pub handle: Handle,
    /// The first event that holds the value, and left out where the log names none, as for a value that
    /// went to a model alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<EventId>,
}

/// Since when the sanitizer is closed, and why.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SanitizerClosed {
    /// When the server found it closed.
    pub since: Timestamp,
    /// Why, in the words of the server. They hold no value of a secret.
    pub why: String,
}

/// The version of the API. Serialised as `{"major":1,"revision":0}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ApiVersion {
    /// The version in every path.
    pub major: u32,
    /// What has been added within it.
    pub revision: u32,
}

/// `GET /v1/actor`: who the credential of the request stands for. Every command that a later phase
/// accepts records this actor, and no request names another.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ActorView {
    /// The actor.
    pub actor: Actor,
}

/// A project of the tree, with its path. The list is in the order of the tree: a parent before its
/// children, and siblings by name.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProjectView {
    /// The project, as the registry holds it.
    pub project: Project,
    /// The names from the root down to it, joined by `/`, such as `clients/acme`. A label: the
    /// project is named in a request by its id.
    pub path: String,
}

/// Money with the requests that could not be priced beside it. An unknown cost is shown as unknown
/// and never as nothing.
///
/// Serialised as `{"money":18400000,"unpriced":0}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct CostSum {
    /// The sum of the requests whose cost is known, in micro-dollars.
    pub money: Money,
    /// The requests whose cost is unknown, which the sum leaves out.
    pub unpriced: Count,
}

impl CostSum {
    /// The sum of two, part by part, or [`CostError::TooLarge`] past what a JSON reader holds
    /// exactly. Nothing is rounded.
    pub fn checked_add(self, other: Self) -> Result<Self, CostError> {
        Ok(Self {
            money: self.money.checked_add(other.money)?,
            unpriced: self.unpriced.checked_add(other.unpriced)?,
        })
    }
}

/// Done of all, as a card shows `4/6`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Progress {
    /// Done.
    pub done: u32,
    /// All.
    pub of: u32,
}

/// A run, with its totals. The list is newest first: by `run.started_at`, then by id, both
/// descending.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RunView {
    /// The run, as the projection of the tree holds it.
    pub run: Run,
    /// The path of its project, as [`ProjectView::path`].
    pub project_path: String,
    /// From the trigger to the outcome, or to the `at` of the answer. The outcome of a run that Hive
    /// opened around a session started by hand, or that a launch opened by itself, is the last end of
    /// its sessions, so where [`RunView::quiet_since`] is set the duration reads to it, whether the
    /// run has closed or not.
    /// Where such a run holds an end that stands of another outcome than the close, such as a stop,
    /// that end is its outcome, and the duration reads to it.
    pub duration: Duration,
    /// The sum of the durations of its agents.
    pub agent_time: Duration,
    /// The cost of all its requests.
    pub cost: CostSum,
    /// Its model requests.
    pub requests: Count,
    /// Its agents.
    pub agents: u32,
    /// Its sessions that need the person ([`SessionView::needs_you`]).
    pub needs_you: u32,
    /// Its tasks, or `null` while it records none.
    pub tasks: Option<Progress>,
    /// For a run that Hive opened around a session started by hand, or that a launch opened by
    /// itself, where every session of it has an end that stands, the last of those ends: the run is
    /// quiet since then. `null` for every other run, such as one with a plan, while a session of the
    /// run has not ended, and for a run that holds an end that stands of another outcome than the
    /// close, such as a stop, since no close of the hour comes to it. A session that goes on takes
    /// it back. An answer leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_since: Option<Timestamp>,
    /// For the same run, the time at which it closes, or closed, by the rule of the run tree: an
    /// hour after [`RunView::quiet_since`] (`CLOSE_AFTER_MS` and `Tree::quiet` of the projection
    /// of the tree). `null` where `quiet_since` is, a run that holds a stop among them. An answer
    /// leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closes_at: Option<Timestamp>,
}

/// An agent, with its totals. The list is by `started_at`, an agent without a start last, then by
/// id.
///
/// An agent hosted in its parent's session ends no later than that session: the session of its
/// parent that it started in, the last of the parent's sessions to start no later than the
/// agent's `agent.started`, or the parent's first session where none did. Where the parent is
/// itself hosted in its own parent's session, that session is found the same way among the
/// sessions of that parent, and so on up. Where the session ended before the agent's own end, or
/// the agent has none, the agent ends with the session: at its time, `stopped` where the session
/// was stopped and `closed` otherwise. So its time counts to its own end or to the session's end,
/// whichever comes first, and it shows as running no longer once the session ended.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AgentView {
    /// The agent, as the projection of the tree holds it, with its end as the paragraph above
    /// counts it.
    pub agent: Agent,
    /// The project of its run.
    pub project: ProjectId,
    /// Its start: the start of its first session, or for an agent hosted in its parent's session
    /// that has no session of its own the time of its `agent.started`. `null` for an agent of
    /// its own session before its first session.
    pub started_at: Option<Timestamp>,
    /// Its current session: the live one, or where none is live the one that ended last.
    pub current: Option<SessionId>,
    /// How many sessions it had, which is its last generation.
    pub generations: u32,
    /// Its time, from its `started_at` to its end, as `agent` states it, or to the `at` of the
    /// answer, and none while it has no start.
    pub time: AgentTime,
    /// The cost of its requests.
    pub cost: CostSum,
    /// Its model requests.
    pub requests: Count,
    /// The tokens of its requests by class, over all its sessions.
    pub tokens: TokenCounts,
    /// Its tasks, or `null` while it records none.
    pub tasks: Option<Progress>,
}

/// The time of an agent in its three parts. Model, tools and waiting add up to the total.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AgentTime {
    /// From the agent's `started_at`.
    pub total: Duration,
    /// The time its requests took.
    pub model: Duration,
    /// The time inside its tool calls, and nothing where `tools_unknown` says that it is not known.
    pub tools: Duration,
    /// Whether the time inside its tool calls is not known. It is `true` where the agent was at work and
    /// the log holds no time of any call of it: in a session that was only imported, since the import
    /// of a transcript writes no call, and where the log holds the ends of its calls and not the
    /// calls, or reports of its calls and not their ends. Where some of its calls have a time, `tools`
    /// is the time of those, and counts as known.
    /// An answer leaves out a member that is `false`.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub tools_unknown: bool,
    /// The rest: it stood still for a worker, for the person or for a limit. Where `tools_unknown` is
    /// `true`, the time of its tools is in `model` or in the rest, and nothing tells how much of it is
    /// in either, so a client shows the rest as neither tools nor waiting.
    pub waiting: Duration,
}

/// The tree of one run, in one answer: `GET /v1/runs/{run}/tree`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RunTree {
    /// The run.
    pub run: RunView,
    /// Its agents, in the order of the tree: a parent before its children, siblings by
    /// `started_at`, an agent without a start last, and then by id. Each names its parent, so a
    /// client builds the tree from the list.
    pub agents: Vec<AgentView>,
    /// Their sessions, by agent in the order above and then by generation.
    pub sessions: Vec<SessionView>,
}

/// What an agent used: `GET /v1/agents/{agent}/uses`. Phase 1 fills the tools, which the events
/// of tool calls say. The MCP servers, the skills, the connectors, the scripts and the templates of
/// the card arrive as fields of their own with the blocks whose events say them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Uses {
    /// Each tool it called, by class and then by name.
    pub tools: Vec<ToolUse>,
}

/// One tool that an agent called.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ToolUse {
    /// The tool as the harness names it.
    pub tool: ExternalId,
    /// Its class, or `null` where the adapter does not know the tool.
    pub class: Option<ToolClass>,
    /// Its calls.
    pub calls: Count,
    /// The calls that failed.
    pub failures: Count,
    /// The time inside the calls.
    pub time: Duration,
}

/// The state of a session, as the projection derives it from events.
///
/// Serialised as its name. A state that a later revision adds is read as `other`, and a query
/// cannot name `other`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Started, before its first prompt.
    Starting,
    /// In a turn.
    Running,
    /// Between turns.
    Idle,
    /// In a turn, waiting for a permission or for an answer to a question.
    Waiting,
    /// Compacting its context.
    Compacting,
    /// Ended.
    Ended,
    /// Its node no longer reports it, and nothing says how it ended.
    Lost,
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What an idle session waits for. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdleFor {
    /// Its agent waits for workers of its own.
    Workers,
    /// It finished its turn and waits for the person.
    Person,
    /// Nothing says.
    Unknown,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A session, with its state, its cache and its totals. The list is newest first: by
/// `session.started_at`, then by id, both descending.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SessionView {
    /// The session, as the projection of the tree holds it, its placement included.
    pub session: Session,
    /// The run of its agent.
    pub run: RunId,
    /// The project of that run.
    pub project: ProjectId,
    /// Its state now.
    pub state: SessionState,
    /// Since when it is in that state.
    pub since: Timestamp,
    /// What it waits for, where its state is `idle`.
    pub idle_for: Option<IdleFor>,
    /// Its prompt cache, or `null` until a request writes to it. A session that uses several models has
    /// one for each, and this is the one that a request wrote or renewed last.
    pub cache: Option<CacheView>,
    /// Its context, or `null` before its first request.
    pub context: Option<ContextView>,
    /// Its compactions.
    pub compactions: Count,
    /// The cost of its requests.
    pub cost: CostSum,
    /// Its model requests.
    pub requests: Count,
    /// Its tokens by class.
    pub tokens: TokenCounts,
    /// Whether the last process on the session is one of Hive, as far as the log tells it: Hive launched the session
    /// or started a process to go on with it, and the log holds no other process that stayed when that one was gone.
    /// Of a session that ended it says whose process was the last one.
    ///
    /// The log does not hold everything. Where the process of Hive went while no daemon ran and the person took the
    /// session into a terminal, it is `true` until the log holds that the process was lost. Where a terminal beside the
    /// process of Hive was closed and that process runs on, it is `false` until the log holds that it runs on. So it is
    /// no leave to write to the session or to start a process on it: the server judges each command as it comes.
    ///
    /// The field is left out where it is `false`. A server of a revision before 55 never says it, so its absence there
    /// says nothing.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub run_by_hive: bool,
    /// Since when a process that Hive did not start is in a session in which Hive had one, as where the person opened
    /// it in a terminal beside the process of Hive, or took it into one after that process was gone. It is the first
    /// start that the log holds of such a process behind the last end. The field is left out again once an end of the
    /// session follows, as where the person leaves that terminal, and once the server found the other process gone.
    ///
    /// It says what the log was told and proves nothing of now. It is left out of a session in which Hive never had a
    /// process, whoever runs it. Its absence is no proof that nobody else is in the session: where two terminals are open
    /// and one of them is closed, it is left out though the other one stays. A server of a revision before 57 never says
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_since: Option<Timestamp>,
    /// Whether the session is one that `sessions.continue` may take: one that Hive did not launch. One that Hive launched
    /// has a budget and a role, and this server does not go on with it. A client offers the act for no session without
    /// this field, and goes by it and not by the placement: where the router decided in shadow or as advice, a session
    /// that Hive launched is placed as it was observed.
    ///
    /// It is no promise. It does not say whether the session ended, and the server judges each call as it comes. It can
    /// refuse one for another reason, as where something still runs in the session, where its agent goes on in another
    /// one, or where it is of another machine or of a harness that this server starts no process of. The field is left
    /// out where it is `false`. A server of a revision before 57 never says it, so a client offers nothing there.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub goes_on_in_hive: bool,
}

impl SessionView {
    /// Whether the session needs the person: it waits for a permission or an answer, or it
    /// finished its turn and waits for the person. This is the list of needs-you items that phase 1
    /// can show, before the inbox of phase 2.
    pub fn needs_you(&self) -> bool {
        self.state == SessionState::Waiting
            || (self.state == SessionState::Idle && self.idle_for == Some(IdleFor::Person))
    }
}

/// The prompt cache of a session.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CacheView {
    /// Whether it is warm at the `at` of the answer.
    pub warm: bool,
    /// The lifetime that the harness wrote with last.
    pub lifetime: Duration,
    /// When it goes cold, or went cold.
    pub cold_at: Timestamp,
    /// What the next message costs on a cold cache: its context written again.
    pub cold_start: CostSum,
}

/// The context of a session.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ContextView {
    /// Its size at the last request, in tokens.
    pub tokens: Count,
    /// The window of its model, where it is known.
    pub window: Option<Count>,
    /// The share of the window it fills, where the window is known.
    pub share: Option<Share>,
}

/// A placement that the router decided for a session, or for a worker hosted in a session, beside
/// what the session runs with. The list is newest first: by `at`, then by event id, both
/// descending.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PlacementView {
    /// The event `placement.decided`.
    pub event: hive_core::event::EventId,
    /// When the router decided.
    pub at: Timestamp,
    /// The session it is for.
    pub session: SessionId,
    /// The agent it is for: the agent of that session, where the decision is the session's, or a
    /// worker hosted in that session, where it is the worker's.
    pub agent: AgentId,
    /// The run of that agent.
    pub run: RunId,
    /// The project of that run.
    pub project: ProjectId,
    /// What the router decided, and what became of it: reported, shown or applied.
    pub decided: Decided,
    /// What the session runs with, as its record holds it, or `null` before it started.
    pub runs_with: Option<Placement>,
}

/// An account, with its limits. The list is in the person's order, then the accounts known only by
/// fingerprint, by fingerprint.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AccountView {
    /// The account as a reading or a placement names it.
    pub reference: AccountRef,
    /// The account of the person's list, or `null` for one known only by its fingerprint.
    pub account: Option<Account>,
    /// Its place in the person's order, from 1, or `null` where it has none.
    pub order: Option<u32>,
    /// The newest reading of each of its windows. A narrowed request leaves them whole, because an
    /// account serves every project.
    pub limits: Vec<LimitView>,
    /// Its sessions that have not ended.
    pub live_sessions: u32,
    /// What it spent today, in the zone of the installation.
    pub today: CostSum,
    /// What the chosen projects spent on it today, or `null` where the request named none: the
    /// share that those projects used, marked beside the whole.
    pub narrowed_today: Option<CostSum>,
    /// How the order of the person uses the account at the `at` of the answer, or `null` where the server
    /// does not say: for an account known only by its fingerprint, and on a server that does not keep the
    /// order. An answer leaves out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<AccountState>,
    /// The newest decision of the router that chose the account, or `null` where none did or the server
    /// does not say. Its level says whether it was applied: in shadow mode it was not. An answer leaves
    /// out a member that is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<LastPlacement>,
}

/// How the order of the person uses an account. Serialised with its kind, such as
/// `{"kind":"in_use"}` or `{"kind":"skipped","until":null}`.
///
/// It is what holds for the account wherever work runs. That a project may not use it, or that a node has
/// no profile of it, holds for some work alone, and the decision on that work says it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccountState {
    /// New sessions start on it.
    InUse {},
    /// No new session starts on it, and sessions that have not ended still run on it.
    Draining {
        /// The window that is past its threshold. Of several it is the one that resets last.
        window: LimitWindow,
        /// When that window resets, or `null` where no reset is known.
        resets_at: Option<Timestamp>,
    },
    /// It has room and stands behind an account that takes the new sessions.
    Fallback {},
    /// It has room, and no new session starts on it: the setting `never` holds the step to it, or the
    /// person's answer to wait does. It is said also while an account before it takes the new sessions.
    /// Where none takes them, an account behind a step that is held or asked about is held as well.
    Held {},
    /// The person leaves it out.
    Skipped {
        /// Until when, or `null` until the person takes it back.
        until: Option<Timestamp>,
    },
    /// It is past the threshold for new sessions, and no session runs on it.
    UsedUp {
        /// The window that is past its threshold. Of several it is the one that resets last.
        window: LimitWindow,
        /// When that window resets, or `null` where no reset is known.
        resets_at: Option<Timestamp>,
    },
    /// It has room, and new sessions start on it once the person has agreed.
    Asking {
        /// The item of the inbox that asks, or `null` while the question is not raised yet.
        item: Option<NeedsYouId>,
    },
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The newest decision of the router that chose an account, as its event `placement.decided` says it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct LastPlacement {
    /// The event of the decision.
    pub event: EventId,
    /// When it was made.
    pub at: Timestamp,
    /// The session.
    pub session: SessionId,
    /// What was decided and why, with the accounts that were passed over for this one where the decision
    /// holds them.
    pub decided: Decided,
}

/// The newest reading of one window of an account.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct LimitView {
    /// The reading.
    pub limit: Limit,
    /// When it was read.
    pub read_at: Timestamp,
    /// The share used at the `at` of the answer: none once the reset time has passed.
    pub used_now: Share,
    /// The share per hour that the readings of the hour before the newest show, or `null` with too few
    /// of them, where the newest is more than an hour older than the `at` of the answer, and once the
    /// window has reset.
    pub burn_per_hour: Option<Share>,
    /// When the window is used up at that rate, or `null` without a rate, and where that time lies
    /// before the `at` of the answer or not before the reset. Of a window that is read whole it is the
    /// time of the first reading that read it whole, until the reset.
    pub used_up_at: Option<Timestamp>,
}

/// Whether a node reports. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeState {
    /// It reported within the time the server allows.
    Online,
    /// It did not.
    Offline,
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// A node. The list is the home first, then by name, a node without a name last, then by id.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NodeView {
    /// The node.
    pub node: NodeId,
    /// The name the person gave it, never a host name, or `null` before a landscape names it.
    pub name: Option<LandscapeName>,
    /// Whether it is the node of the home.
    pub home: bool,
    /// Whether it reports.
    pub state: NodeState,
    /// When it last reported, or `null` where it never did.
    pub seen_at: Option<Timestamp>,
    /// Its sessions that have not ended.
    pub live_sessions: u32,
    /// Those of them of the chosen projects, or `null` where the request named none.
    pub narrowed_sessions: Option<u32>,
    /// The harnesses seen on it, by name.
    pub harnesses: Vec<HarnessSeen>,
}

/// A harness seen on a node.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct HarnessSeen {
    /// The harness.
    pub harness: HarnessName,
    /// The version it reported last, or `null` where it reported none.
    pub version: Option<ExternalId>,
}

/// A page of projects.
pub type ProjectPage = Page<ProjectView>;
/// A page of runs.
pub type RunPage = Page<RunView>;
/// A page of agents.
pub type AgentPage = Page<AgentView>;
/// A page of sessions.
pub type SessionPage = Page<SessionView>;
/// The answer of the list of the runs: a [`RunPage`] that says how many it left out, which a client
/// reads that asks it with `empty=false`.
pub type SiftedRuns = SiftedPage<RunView>;
/// The answer of the list of the agents, as [`SiftedRuns`].
pub type SiftedAgents = SiftedPage<AgentView>;
/// The answer of the list of the sessions, as [`SiftedRuns`].
pub type SiftedSessions = SiftedPage<SessionView>;
/// A page of placements.
pub type PlacementPage = Page<PlacementView>;
/// The accounts, on one page.
pub type AccountPage = Page<AccountView>;
/// The nodes, on one page.
pub type NodePage = Page<NodeView>;

#[cfg(test)]
mod tests {
    use super::*;

    const STATES: [SessionState; 8] = [
        SessionState::Starting,
        SessionState::Running,
        SessionState::Idle,
        SessionState::Waiting,
        SessionState::Compacting,
        SessionState::Ended,
        SessionState::Lost,
        SessionState::Other,
    ];

    /// What [`SessionView::needs_you`] says for a state and what an idle session waits for.
    fn needs_you(state: SessionState, idle_for: Option<IdleFor>) -> bool {
        match state {
            SessionState::Waiting => true,
            SessionState::Idle => idle_for == Some(IdleFor::Person),
            SessionState::Starting
            | SessionState::Running
            | SessionState::Compacting
            | SessionState::Ended
            | SessionState::Lost
            | SessionState::Other => false,
        }
    }

    fn session_view(state: SessionState, idle_for: Option<IdleFor>) -> SessionView {
        let text = format!(
            r#"{{"session":{{"id":"019af463-8f9b-7004-8203-040506070809","agent":"019af463-8f9b-7003-8203-040506070809","generation":1,"rotation":null,"placement":{{"kind":"observed","harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7006-8203-040506070809","model":null,"effort":null,"account":null}},"harness_id":null,"started_at":"2026-12-06T15:25:00.000Z","end":null}},"run":"019af463-8f9b-7001-8203-040506070809","project":"019af463-8f9b-7002-8203-040506070809","state":{},"since":"2026-12-06T15:25:00.000Z","idle_for":{},"cache":null,"context":null,"compactions":0,"cost":{{"money":0,"unpriced":0}},"requests":0,"tokens":{{"input":0,"output":0,"cache_read":0,"cache_write":[]}},"later":"a field of a later revision"}}"#,
            serde_json::to_string(&state).expect("a value of the test writes as JSON"),
            serde_json::to_string(&idle_for).expect("a value of the test writes as JSON"),
        );
        serde_json::from_str(&text).expect("the JSON of the test reads as its type")
    }

    #[test]
    fn a_session_needs_the_person_where_it_waits_or_waits_idle_for_the_person() {
        let reasons = [
            None,
            Some(IdleFor::Workers),
            Some(IdleFor::Person),
            Some(IdleFor::Unknown),
            Some(IdleFor::Other),
        ];
        for state in STATES {
            for idle_for in reasons {
                let view = session_view(state, idle_for);
                assert_eq!(
                    view.needs_you(),
                    needs_you(state, idle_for),
                    "SessionView::needs_you is wrong for {state:?} with {idle_for:?}"
                );
            }
        }
    }

    /// An answer of a server of before the field, or one that leaves it out, says that the tool time is
    /// known, and an answer names the field only where it is not.
    #[test]
    fn a_tool_time_is_known_where_the_answer_does_not_say_otherwise() {
        let known = r#"{"total":60000,"model":20000,"tools":10000,"waiting":30000}"#;
        let time: AgentTime = serde_json::from_str(known).expect("a time of an earlier revision");
        assert!(
            !time.tools_unknown,
            "a time without the field is known: AgentTime in crates/hive-api/src/contract/views.rs"
        );
        assert_eq!(serde_json::to_string(&time).expect("a time"), known);
        let unknown =
            r#"{"total":60000,"model":20000,"tools":0,"tools_unknown":true,"waiting":40000}"#;
        let time: AgentTime = serde_json::from_str(unknown).expect("a time");
        assert!(
            time.tools_unknown,
            "the field is read: AgentTime in crates/hive-api/src/contract/views.rs"
        );
        assert_eq!(serde_json::to_string(&time).expect("a time"), unknown);
    }

    #[test]
    fn a_state_of_a_later_revision_is_read_as_other() {
        let state: SessionState = serde_json::from_str(r#""hibernating""#)
            .expect("the JSON of the test reads as its type");
        assert_eq!(state, SessionState::Other);
        let idle: IdleFor =
            serde_json::from_str(r#""rain""#).expect("the JSON of the test reads as its type");
        assert_eq!(idle, IdleFor::Other);
        let node: NodeState =
            serde_json::from_str(r#""draining""#).expect("the JSON of the test reads as its type");
        assert_eq!(node, NodeState::Other);
        // A state of an account may bring members of its own, and the list reads all the same.
        let account: AccountState =
            serde_json::from_str(r#"{"kind":"resting","until":"2026-12-06T11:00:00.000Z"}"#)
                .expect("the JSON of the test reads as its type");
        assert_eq!(account, AccountState::Other);
        let written: Vec<String> = STATES
            .iter()
            .map(|state| serde_json::to_string(state).expect("a value of the test writes as JSON"))
            .collect();
        assert_eq!(
            written.join(","),
            r#""starting","running","idle","waiting","compacting","ended","lost","other""#
        );
    }

    /// An account is held with no more to say, and one is asked about before its question has an item.
    #[test]
    fn an_account_says_that_it_is_held_and_that_its_question_is_not_raised_yet() {
        let id = "019af463-8f9b-7007-8203-040506070809";
        let item = id.parse().expect("a text of the test reads as its type");
        for (state, text) in [
            (AccountState::Held {}, r#"{"kind":"held"}"#.to_owned()),
            (
                AccountState::Asking { item: None },
                r#"{"kind":"asking","item":null}"#.to_owned(),
            ),
            (
                AccountState::Asking { item: Some(item) },
                format!(r#"{{"kind":"asking","item":"{id}"}}"#),
            ),
        ] {
            let written =
                serde_json::to_string(&state).expect("a value of the test writes as JSON");
            assert_eq!(written, text);
            let read: AccountState =
                serde_json::from_str(&text).expect("the JSON of the test reads as its type");
            assert_eq!(read, state);
        }
    }

    #[test]
    fn a_page_says_as_of_when_and_what_it_covers() {
        let page: Page<ProjectId> = Page {
            cursor: "m1.ab.7"
                .parse()
                .expect("a text of the test reads as its type"),
            at: hive_core::time::Timestamp::from_unix_millis(0).expect("a time of the test"),
            narrowed: None,
            items: vec![],
            next: None,
        };
        assert_eq!(
            serde_json::to_string(&page).expect("a value of the test writes as JSON"),
            r#"{"cursor":"m1.ab.7","at":"1970-01-01T00:00:00.000Z","narrowed":null,"items":[],"next":null}"#
        );
        let sum = CostSum {
            money: Money::from_micros(5).expect("an amount within the bounds of money"),
            unpriced: Count::new(1).expect("an amount within the bounds of money"),
        };
        assert_eq!(
            sum.checked_add(sum)
                .expect("a sum within the bounds of money"),
            CostSum {
                money: Money::from_micros(10).expect("an amount within the bounds of money"),
                unpriced: Count::new(2).expect("an amount within the bounds of money")
            }
        );
        let most = CostSum {
            money: Money::from_micros(hive_core::cost::MAX_EXACT)
                .expect("an amount within the bounds of money"),
            unpriced: Count::default(),
        };
        assert_eq!(most.checked_add(sum), Err(CostError::TooLarge));
    }
}
