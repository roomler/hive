//! The projection of the tree: the runs, their agents and the sessions of those agents, as the
//! events of the log say them.
//!
//! The walking skeleton reads five kinds: the start of a run, the start and the end of an agent,
//! and the start and the end of a session. Block B09 adds the rest: the turns and the steps, the
//! states of a session, the rotations, the resumes, and the join of two sessions of one
//! conversation. What the skeleton holds stays: the records are those of `hive-core`, whole, and
//! the API embeds them as they stand here (`hive_api::contract::views`).
//!
//! # The order of arrival
//!
//! The tree is a function of the set of events that the log holds, and never of the order in which
//! they came. It keeps each fact under the id of what the fact is about, and makes the records
//! from the facts. So an agent may come before its run, a session before its agent, and the end of
//! an agent or of a session before its start: each is kept until what it names arrives.
//!
//! Where the log holds two events of one fact under two ids, such as two starts of one session,
//! the earlier start stands and the later end, by the time of each event and then by its id. The
//! generation of a session is its place among the sessions of its agent, by their starts and then
//! by their ids, so the contract's count of an agent's generations as its sessions holds.
//!
//! A follower that names no group, [`catch_up`](crate::contract::catch_up), rebuilds the tree where
//! an event comes again. One that takes an event again by its group ([`crate::log::follow`]) does
//! not: see the last point of the list below.
//!
//! A fact makes again only what rests on it: the records of the session, the agent and the run
//! that it names, and of those that a join links to them. The tree keeps the runs and the agents
//! that each absorbed, and the sessions that name each workspace, as the events come, so that it
//! finds what rests on a fact without a scan of all that it holds. So the tree takes an event in a
//! time that grows at most in line with the agents of its run and the sessions of its run, and
//! with nothing else: not with the log, not with other runs, and not with the sessions of its
//! place that are not of its run, but where a start or a record of a workspace changes how the
//! place shows. In detail:
//!
//! - **A start, an end, a resume, a launch or a join** makes its agent again with every session of
//!   it, and its run with every agent of it: the end of an agent reads its sessions, the addresses
//!   of a run read its agents, and the end of a run and the close of an opened run read the
//!   sessions of every agent of the run, where the run or a run absorbed into it holds an end. A
//!   start walks only the agents of its run whose starts stand after it: it takes its address
//!   from what the run kept, and gives those agents theirs again (the module `numbers`), a run
//!   that holds no end reads nothing of its agents for its end, and the end of a run that Hive
//!   made reads no session, but for the close of one that a launch opened by itself. So the
//!   starts of the workers of one session, which come in the order of their times, cost each a
//!   time that does not grow with the workers before them, and so do the starts that the spool
//!   kept while the daemon restarted, which come after the few that the daemon took since. A
//!   start in a run that Hive opened, or that a launch opened by itself, and that holds an end,
//!   a stop or a close that a resume took back, still walks every agent of the run for the end
//!   of the run (`Tree::live_in` and `Tree::quiet`): there its cost grows with the run.
//!   A start of a session makes the record of that session too, also where the session stands under
//!   another agent than its start names and stays there.
//! - **A report on a session and a decision of its placement** make the record of that session
//!   alone, at its place among the sessions of its agent: a placement is read by neither the agent
//!   nor the run.
//! - **A start or a record of a workspace** makes the records of the sessions of a place again only
//!   where the place shows otherwise after it ([`Places::take_changed`]).
//! - **Every other event of a session** from a harness, a turn, a request or a decision of a
//!   permission, a call of a tool, a question, notes the last time that its session went on, and
//!   reads no agent and no session, unless it takes back an end that the records show before it.
//!   The latest end of a run that Hive made stands whatever goes on, so where the record of the
//!   run shows it, an event after it takes nothing back.
//!
//! Values kept for each run, the last end that stands and the last sign of life over its sessions,
//! would take the growth with the sessions of the other agents of a run away; the tree does not
//! keep them yet.
//!
//! # An agent whose start never comes
//!
//! The start of an agent is what states its name, its parent and how it is hosted, so the tree
//! shows an agent from its start on, and an agent whose start the log does not hold is not among
//! the agents of its run. The tree keeps its end, and where the start comes later, the agent shows
//! with that end. Claude Code gives such an agent: a skill that runs forked ends with a
//! `SubagentStop` whose type is empty, and never starts with a `SubagentStart`. It has no name
//! that a start could state, since a name of `hive-core` is never empty, no parent that its end
//! names, since the end of an agent names no session, and no start to stand by among its siblings.
//!
//! The tree tells agents apart by their ids and never by their names.
//!
//! # The address of an agent
//!
//! The name of an agent is its address within its run, so no two agents of a run hold one name
//! (`hive_core::spine::check_agents`). A harness that names a worker by its type names two workers
//! of one type alike, and the log keeps each start with the name as the harness reported it. The
//! tree gives the address, `<name>-<n>` as the spine's `developer-2`, among the agents of the run
//! as its joins make it, absorbed runs among them. The agents stand by the time of their
//! `agent.started` and then by their ids. Each name that a start states is the address of the
//! first agent that states it. Each agent after the first of its name takes, in that order, the
//! first `<name>-<n>` from 2 on that no agent of the run holds yet; where `<name>-<n>` would pass
//! the longest name, the name is cut to make room for `-<n>`. So the address of an agent is the
//! same whatever the order in which the starts arrive, from whichever source, after a gap is
//! filled and after a session is joined to the run that it continues. Every list and lookup of
//! the tree gives an agent with its address.
//!
//! The tree keeps, for each run, what the pass over its agents left: the names that the run holds
//! and the numbers given to each name, with the address of each agent. A start that comes into the
//! run takes back what the agents after it added, takes its address, and gives them theirs again,
//! as the pass over the run with it would give them (the module `numbers`). The whole pass runs
//! again where an agent leaves its run or its start changes, and where a start is the first to
//! state a name that an agent before it holds as its address.
//!
//! # What block B09 adds
//!
//! - **The end of a run**, `run.ended`, and what takes an end back (`docs/concepts/session.md`,
//!   states). A session goes on after an end where a `session.resumed` of it, from any source, or
//!   an event of it that this build reads, from a source other than `hive`, that is no report, no
//!   start, no end and no reading of its status, comes at a later time than the end. A reading of
//!   the status, `session.status_read`, says how the session stood and nothing that it did, and a
//!   harness may send one a moment after the end, so it takes nothing back. An event at the time of
//!   the end takes nothing back, since a harness reports the last events of a session at the time
//!   of its end. A resume at the time of the session's own end comes after the end, as in the order
//!   of the states ([`activity::rank`]), and takes it back. An event of a kind that this build does
//!   not read takes nothing back. One of which the content is lost with its row
//!   (`docs/concepts/storage.md`) may have been any, so it goes on, unless the kind or the source
//!   that is still known of it says otherwise; without its time it stands after the ends of its
//!   session that the log holds before it. Such a session takes back its own end, of every kind, the end
//!   `lost` among them, the end of its agent, and the end of its run where the run is one that Hive
//!   opened around a session started by hand and no template started its agent. A session of an
//!   agent that starts after the end of the agent, or of such a run, takes those back as well. So
//!   an end stands only where nothing of a later time goes on beside it, whatever came first. The
//!   end of a run that Hive made stands, but for the close of one that a launch opened by itself,
//!   which has a point of its own below: a session of it that goes on by hand, or a session by hand
//!   that joins one of it through its lineage, runs again under a run that has ended, and its own
//!   state says so. The tree reads every kind for this, and keeps of the others only the time of
//!   the last event of each session that went on. The start of a session takes back no end of its
//!   own: an end that Hive presumed comes from another clock and may come before it
//!   (`Session::ends_before_start`).
//! - **The close of a run that Hive opened around a session started by hand**, a `run.ended` with
//!   the outcome `closed`, which the ingest writes [`CLOSE_AFTER_MS`] after the last end of the
//!   run's sessions: the last end over every session of every agent of the run that no template
//!   started, joined ones among them, once each of them holds one that stands ([`Tree::to_close`]).
//!   While each of them holds one, before the close and after it, the run is quiet: [`Tree::quiet`]
//!   gives that last end and the time of the close, the one rule that the close of the ingest and
//!   the times of the views both take. The close follows that end, and stands only while the end
//!   stands. Where a later event takes an end back, as an event of the session that the importer
//!   brings does whatever its time, the close is taken back with it, and the run closes again
//!   [`CLOSE_AFTER_MS`] after the next last end that stands. So a run never reads closed while a
//!   session of it has no end that stands. An end of any other outcome, and a close of a run that
//!   the hour does not close, stands as the end of a run does above. A run that Hive opened and
//!   that holds an end that stands of another outcome than the close, such as a stop, is not quiet:
//!   no close of the hour comes to it, its end is its outcome, and a close of it gives way to that
//!   end.
//! - **The close of a run that a launch opened by itself** is the same close: the run of the one
//!   agent of a session that a person launched into no run. The tree knows it by its facts: a
//!   person triggered the run, for one agent, with no parent, step or loop, no event of the plan
//!   family names it, and the first session that Hive launched in it to continue no other is the
//!   first of a root agent of it (`Tree::launch_root`). Only its close gives way to a session that
//!   goes on: its other ends, such as a stop, stand as the end of any run that Hive made does. The
//!   end of every other run that Hive made is for whoever orchestrates it to say.
//! - **The end of the root agent of a run that closes so**, of either kind. No event ends that
//!   agent: it ends with its run. While the close of the run stands, the agent
//!   ends `closed`, at the last end that stands of its own sessions, joined ones among them, unless
//!   an end of its own stands. The tree derives that end, so it does not depend on the order of
//!   arrival, and it is taken back with the close ([`Tree::end`]).
//! - **The start of a run that Hive opened around a session started by hand** is the earlier of
//!   its `run.started` and the start of the session that its id is derived from
//!   (`RunId::derived`): the ingest opens the run at the first event of the session that reaches
//!   it, which a late start can come before.
//! - **Generations across ids of the harness.** A session whose lineage says that the harness
//!   continued another conversation under a new id is the next generation of the agent of that
//!   conversation ([`Tree::continues`]). The lineage is the `derived_from` of the first report on
//!   the start that states one, by the order of sources of the store, then by time, then by id.
//!   Its entries are read nearest first: a `forked` entry ends the walk and joins nothing, and the
//!   first `resumed` entry whose session the tree holds joins the session to the agent of that
//!   session. An entry names the session of the same harness that states that id of the harness
//!   and started before the joining session, by time and then by id, on the node of the joining
//!   session where one did and on any node otherwise, the first to start of them: so no chain of
//!   joins comes back to where it began. Where no entry names such a session, or the reports say
//!   nothing, the session stays with the agent that its start names, a new agent: the harness's
//!   own report decides, and no folder or time does. A session that Hive launched to continue
//!   another names it in `session.launched`, and its start already names the agent.
//! - **Joins.** A joined session takes its run and its agent from the session it continues
//!   ([`Tree::run_and_agent`], [`Tree::joined`]). Where it is the first session of the agent that
//!   its start names, that agent is absorbed into the agent it now stands under, and the run that
//!   Hive opened around it (`RunId::derived` of the session) into the run of that agent. Every list
//!   and lookup of the tree, those of the walking skeleton among them, follows the joins: no list
//!   shows an absorbed agent or run, an absorbed id gives the agent or the run that absorbed it,
//!   the sessions of an absorbed agent are listed under the agent that absorbed it, and its workers
//!   with that agent as their parent, in the run that absorbed theirs. The ends of the agents and
//!   of the runs absorbed into one count as its own: the later stands, unless something goes on
//!   after it. The events of an absorbed run still name it, so a reader that takes the events of
//!   a run by the run they name takes those of the runs absorbed into it too
//!   ([`Tree::runs_absorbed_into`]).
//! - **Which end of a session stands.** An end that says how the session ended stands over the
//!   end `lost` that Hive presumed, whichever came first and whatever their times, where nothing
//!   went on after it; of two of one sort, the later stands, as in the walking skeleton.
//! - **The rotation of a generation** from its `session.launched`, and **the placement of a
//!   session**: the placement of the last `placement.decided` for it at the level `enforce`, or of
//!   a later `session.resumed` that names one. A decision is for the session where the agent of its
//!   envelope is the one that the start of the session names. One that names another agent is for a
//!   worker hosted in the session, or for an agent that the log does not know, and changes nothing
//!   of the record of the session. Where neither set one, the placement is observed, with the
//!   harness, the node and the workspace of its start, and the model, the effort and the account
//!   that the first report on the start that states each says, by the order of sources of the
//!   store, then by time, then by id, as for the lineage: so a source that states a fact fills it
//!   where another is silent, whichever came first. A chosen placement whose reason names the
//!   source `parent` or `kept` for the account, and no account, takes the account of that first
//!   report: the account is shared or kept and not yet known, which is never a placement with no
//!   order of accounts. A first generation has no generation before it, so its record shows no
//!   rotation and no placement that keeps a part of one. [`Tree::placements`] gives every placement
//!   that a session ran with, each from its point. The workspace is that of its place where a
//!   record places it ([`places`]).
//! - **The places of the workspaces** ([`places`]), from `workspace.recorded`.
//! - **The states of the sessions**, with the projection [`activity::Activity`] beside the tree.
//! - **Every decision of a placement**, whatever its level, with the projection
//!   [`decisions::Decisions`] beside the tree: the tree takes those at the level `enforce` alone.
//! - **The fold** ([`fold`]): the tree names the groups of runs that ended before a time, and the
//!   tree, the activity and the decisions forget a group and take it back from the log, so that
//!   memory holds what stands and the world, never the log.
//! - **An event that comes again** with another text ([`crate::log::follow`]): the hook, the
//!   telemetry and the transcript of a session give the same events all day long, so the tree takes
//!   each kind that more than one of them gives in place, and what that costs does not grow with
//!   the length of the run. A start and an end of an agent or of a session takes the place of what
//!   the earlier text stated, since the tree keeps a few of the facts beside the one that stands
//!   ([`facts`]), and a report that of the earlier report. Any other event changes only when its
//!   session last went on, of which the tree keeps the few latest with their events ([`top`]). It
//!   takes the record of a workspace in place too. For an event of a kind that one source alone
//!   writes, and where what it keeps does not say what stands, it steps back from the group of the
//!   event and takes that group's events again.

pub mod activity;
pub mod decisions;
mod facts;
pub mod fold;
pub mod last;
mod numbers;
pub mod places;
mod top;

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::session::{Derivation, DerivedHow, ReportOn};
use hive_core::event::{
    Data, Event, Keying, Kind, KindName, ReadEvent, Source, Unread, agent, model_request,
    permission, placement, plan, run, session, tool, turn, workspace,
};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, WorkspaceId};
use hive_core::name::{AgentName, HarnessName, RunName};
use hive_core::placement::{AccountSource, Placement, PlacementFields, Reason};
use hive_core::spine::{
    Agent, AgentEnd, AgentFields, AgentOutcome, EndCause, Generation, Hosting, Run, RunEnd,
    RunFields, RunOutcome, Session, SessionEnd, SessionFields, Shape, Trigger,
};
use hive_core::time::{Duration, Timestamp};
use uuid::Uuid;

use self::activity::{Activity, Ends, Idle, Online, State, StateAt};
use self::facts::Facts;
use self::fold::Named;
use self::last::{Last, Mark};
use self::numbers::{Numbering, Numbers, Start};
use self::places::{Place, Places};
use self::top::Top;
use crate::contract::{Projection, Reader, Reads, StoreError, Stored};
use crate::sqlite::damaged::stands_for_a_row;

/// The kinds that make the records of the tree, the record of a workspace among them. The
/// projection reads every kind, and of the others keeps only when each session last went on.
pub const KINDS: &[&str] = &[
    run::Started::NAME,
    run::Ended::NAME,
    agent::Started::NAME,
    agent::Finished::NAME,
    session::Started::NAME,
    session::Launched::NAME,
    session::Reported::NAME,
    session::Ended::NAME,
    session::Resumed::NAME,
    placement::Decided::NAME,
    workspace::Recorded::NAME,
    plan::Matched::NAME,
    hive_core::plan::ProposedPlan::NAME,
    plan::QuestionAsked::NAME,
    plan::QuestionAnswered::NAME,
    plan::Approved::NAME,
    plan::Rejected::NAME,
];

/// How long, in milliseconds, every session of a run that Hive opened around a session started by
/// hand, or that a launch opened by itself, has been ended before the run closes: one hour after
/// the last of their ends ([`Tree::to_close`]). A close follows that end by this time and stands
/// only while that end stands, so the time is part of how the tree reads a close.
pub const CLOSE_AFTER_MS: u64 = 60 * 60 * 1000;

/// A run that Hive opened around a session started by hand, or that a launch opened by itself, gone
/// quiet: every session of every agent of it that no template started has an end that stands
/// ([`Tree::quiet`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Quiet {
    /// The last of those ends: the outcome of the run, which its duration reads to.
    pub since: Timestamp,
    /// The time at which the run closes, or closed: [`CLOSE_AFTER_MS`] after `since`.
    pub closes_at: Timestamp,
}

/// A report on the start of a session, where it stands among the reports on one start: by the
/// order of sources of the store, a source that this build does not name by its name, then by its
/// time, then by its id.
type Reported = (u8, String, Timestamp, Uuid);

/// An agent of the tree, with when its start was said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AgentNode {
    /// The agent, as its start and its end say it.
    pub agent: Agent,
    /// The time of its `agent.started`.
    pub said_at: Timestamp,
}

/// Where an event that states a fact stands among the events that state the same fact: its time,
/// and then its id. It is the point of the event.
type Said = (Timestamp, Uuid);

/// The two sorts of the end of a session: an end that says how the session ended, and the end
/// `lost`, which Hive presumes where nothing says it. The first stands over the second.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Sort {
    /// Every end but `lost`.
    Known,
    /// The end `lost`.
    Lost,
}

/// An end of a session, with the change of the log that holds it.
#[derive(Clone, Debug)]
struct HeldEnd {
    end: SessionEnd,
    change: u64,
}

/// Two are equal where the ends are. The change says what the log held before the end
/// ([`Tree::went_on_unseen`]), and no answer shows it.
impl PartialEq for HeldEnd {
    fn eq(&self, other: &Self) -> bool {
        self.end == other.end
    }
}

impl Eq for HeldEnd {}

/// What the start of a session states, before its place among the sessions of its agent is known.
#[derive(Clone, PartialEq, Eq, Debug)]
struct SessionStart {
    agent: AgentId,
    harness: HarnessName,
    harness_id: Option<ExternalId>,
    /// The placement observed at the start: its harness, node and workspace, with no model, effort
    /// or account, which the reports fill.
    placement: Placement,
    /// Whether a `session.met` says it, and no start: Hive met the session first in an event that
    /// is not its start, and shows it in the workspace of no folder of its node
    /// (`WorkspaceId::unplaced`) and as started when it met it, until the first start of it, which
    /// replaces it whatever its time.
    met: bool,
}

/// A placement that an event set in a session, with the agent that a decision is for. The start of
/// the session, which says whether that is its own agent, may come after the decision and may give
/// way to an earlier one, so the tree keeps the agent and reads it against the start that stands
/// each time ([`Tree::placements_as`]).
#[derive(Clone, PartialEq, Eq, Debug)]
struct Placed {
    /// The agent of the envelope of a `placement.decided`, or `None` for a resume, which is
    /// always of the session itself.
    decided_for: Option<AgentId>,
    placement: Placement,
}

/// The tree of every run that the log holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tree {
    // The facts, each with the event that it stands on.
    /// The start of each run, the earlier of two.
    runs: Map<RunId, (Said, Run)>,
    /// Every end of each run: a close that no longer follows the end of its root agent gives way
    /// to an earlier end ([`Tree::run_end`]).
    run_ends: Map<RunId, BTreeMap<Said, RunEnd>>,
    /// The starts and the ends of the agents and of the sessions, of each the one that stands and a
    /// few of the others ([`facts`]).
    agent_starts: Facts<AgentId, AgentFields>,
    agent_ends: Facts<AgentId, AgentEnd>,
    session_starts: Facts<SessionId, SessionStart>,
    /// The ends of each session, the later of each sort.
    session_ends: Facts<(SessionId, Sort), HeldEnd>,
    /// What Hive said of each session that it launched: the session it continues and the cause of
    /// the rotation, the earlier of two.
    launched: Map<SessionId, (Said, session::Launched)>,
    /// The reports on the start of each session, by the session that each names.
    reports: Map<SessionId, BTreeMap<Reported, ReportOn>>,
    /// The placements set in each session, by their events: by `placement.decided` at the level
    /// `enforce`, whichever agent it is for, and by `session.resumed` that names one.
    placed: Map<SessionId, BTreeMap<Said, Placed>>,
    /// The time of the last resume of each session.
    resumed: Map<SessionId, Timestamp>,
    /// What tells of each session that ended or was resumed whose process was the last one on it (`last.rs`).
    last: Map<SessionId, Last>,
    /// The times of the last events of each session that went on, the latest first
    /// ([`Tree::last_on`]).
    went_on: Map<SessionId, Top<Timestamp>>,
    /// The last change at which each session may have gone on by an event of which the time is lost
    /// with its row, with the id of that event ([`Tree::take_lost`]). Few logs hold one.
    unseen: BTreeMap<SessionId, (u64, Uuid)>,

    // What the facts name, so that a fact finds what rests on it.
    /// The agents whose start names each run.
    named_in: Map<RunId, BTreeSet<AgentId>>,
    /// The agents whose start names each parent.
    children: Map<AgentId, BTreeSet<AgentId>>,
    /// The agents whose `agent.finished` names each run, so that the end of an agent whose start
    /// never comes folds with its run ([`fold`]).
    ends_in: Map<RunId, BTreeSet<AgentId>>,
    /// The runs that the `agent.finished` of each agent names: `ends_in` read the other way.
    ended_in: Map<AgentId, BTreeSet<RunId>>,
    /// What one event names together, from either side: for each run, agent, session, needs-you
    /// item, timer and event that a report is about, what an event names beside it
    /// ([`fold::Named`]). So a session whose start never comes folds with its run, and a piece of a
    /// group that shares an event with the rest of it does not fold without it ([`fold`]).
    named: Map<Named, BTreeSet<Named>>,
    /// The events that noted something in `named` by their data which their id does not say, by the
    /// session, the agent or the run of each ([`fold::Odd`]).
    odd: fold::Odd,
    /// The session of each event of a kind that a report of a source can be about, by the id of the
    /// event.
    occurred: Map<Uuid, SessionId>,
    /// The events of `occurred` of each session, which go with it.
    occurred_in: Map<SessionId, BTreeSet<Uuid>>,
    /// The sessions whose start names each agent, by their starts and then by their ids.
    own: Map<AgentId, BTreeSet<(Timestamp, SessionId)>>,
    /// The sessions that state each id of a harness, in the same order.
    by_harness: Map<HarnessName, BTreeMap<ExternalId, BTreeSet<(Timestamp, SessionId)>>>,
    /// The session that the id of each run is derived from, for each session whose start the log
    /// holds: the run that the ingest opens around it.
    opened: Map<RunId, SessionId>,
    /// The sessions that Hive launched in each run to continue no other, in the order in which it
    /// launched them: the first of them opened the run, where a launch did ([`Tree::launch_root`]).
    begun: Map<RunId, BTreeSet<(Said, SessionId)>>,
    /// The launches of each session in `begun`: `begun` read the other way.
    begun_by: Map<SessionId, BTreeSet<(RunId, Said)>>,
    /// The runs that have a plan: an event of the plan family names each.
    planned: Map<RunId, ()>,
    /// The sessions whose lineage names each id of their harness as resumed, before a fork.
    wants: Map<(HarnessName, ExternalId), BTreeSet<SessionId>>,
    /// The sessions whose start that stands or a placement set in them names each workspace, so
    /// that a change of the workspace that shows a place finds the sessions to make again.
    named_at: Map<WorkspaceId, BTreeSet<SessionId>>,

    // What the facts make.
    /// The session that each session continues under a new id of the harness, as its lineage says.
    joins: Map<SessionId, SessionId>,
    /// The sessions that continue each session under a new id of the harness.
    joined_by: Map<SessionId, BTreeSet<SessionId>>,
    /// The agent that each session stands under, with the time of its start.
    stands: Map<SessionId, (Timestamp, AgentId)>,
    /// Each absorbed agent, with the agent that absorbed it.
    absorbed: Map<AgentId, AgentId>,
    /// The agents that each agent absorbed: `absorbed` read the other way.
    absorbed_into: Map<AgentId, BTreeSet<AgentId>>,
    /// Each run that Hive opened around a session that absorbed its agent, with the run of the
    /// agent that absorbed it.
    absorbed_runs: Map<RunId, RunId>,
    /// The runs that each run absorbed: `absorbed_runs` read the other way.
    absorbed_from: Map<RunId, BTreeSet<RunId>>,
    /// The records of the runs that no other absorbed.
    shown: Map<RunId, Run>,
    /// The records of the agents that no other absorbed.
    agents: Map<AgentId, AgentNode>,
    /// The records of the sessions.
    sessions: Map<SessionId, Session>,
    /// The agents of each run, as their records say it.
    of_run: Map<RunId, BTreeSet<AgentId>>,
    /// The sessions that stand under each agent, by their starts and then by their ids: the order
    /// of their generations.
    of_agent: Map<AgentId, BTreeSet<(Timestamp, SessionId)>>,
    /// What the last pass over the agents of each run left for the addresses, where it holds.
    numbers: Numbers,
    /// The places of the workspaces.
    places: Places,
    /// The harnesses that a start or a meeting of a session named: the world, kept whatever folds,
    /// so that the lineage of a session whose start memory does not hold names its ids under each
    /// of them ([`fold`]). Each is held by a few of the events that named it, so that it goes
    /// where the text of an event that comes again names it no more.
    harnesses: BTreeMap<HarnessName, Top<()>>,
    /// What the sessions that folded as parts of their own leave to the agent that they stood
    /// under: how many folded, and the latest life and end among them ([`fold`]).
    folded: Map<AgentId, fold::Left>,
    /// What a session that stands keeps of a session that folded as a part: the agent that it
    /// stands under, the session that it continues, and its generation where it is a part that
    /// came back ([`fold`]).
    kept: Map<SessionId, fold::Kept>,
    /// The time before which no end of a run that Hive opened stands again: the last life of its
    /// agents as a session of it folded as a part, or as the record of its group gives it once it
    /// is taken back. An end before it is not kept ([`fold`]).
    floors: Map<RunId, Timestamp>,
    /// The floors that the records of groups brought back hold, until the end of the bring-back
    /// (`fold::Tree::back_ended`): empty but within a bring-back.
    restored: Map<RunId, Timestamp>,
}

/// What a change of facts reaches, to be made again.
#[derive(Default)]
struct Dirty {
    /// The sessions whose join to find again.
    joins: BTreeSet<SessionId>,
    /// The sessions whose agent to find again, with every session that rests on them.
    stands: BTreeSet<SessionId>,
    /// The agents whose first session to read again: whether each is absorbed.
    firsts: BTreeSet<AgentId>,
    /// The sessions whose run Hive opened around them, to absorb or not again.
    around: BTreeSet<SessionId>,
    /// The agents to make again, with the records of their sessions.
    agents: BTreeSet<AgentId>,
    /// The sessions whose record alone to make again: what changed is a placement of each, which
    /// neither its agent nor its run reads.
    records: BTreeSet<SessionId>,
    /// The runs to make again.
    runs: BTreeSet<RunId>,
}

impl Tree {
    /// The run, where its start came. An absorbed run gives the run that absorbed it.
    pub fn run(&self, run: RunId) -> Option<&Run> {
        self.shown.get(&self.run_as(run))
    }

    /// The runs, newest first: by the time of their start and then by id, both descending. No
    /// absorbed run is among them.
    pub fn runs(&self) -> Vec<&Run> {
        let mut runs: Vec<&Run> = self.shown.values().collect();
        runs.sort_by_key(|run| core::cmp::Reverse((run.started_at, run.id)));
        runs
    }

    /// The runs absorbed into a run, through every chain of absorbed runs, without the run
    /// itself, ascending by id: the runs whose sessions, agents and ends stand in it. None for a
    /// run that absorbed none, and for a run that the tree does not hold. The events of a session
    /// that continues another name the run that Hive opened around it, so these are the runs whose
    /// events count for the run.
    pub fn runs_absorbed_into(&self, run: RunId) -> BTreeSet<RunId> {
        let mut runs = self.through(run);
        runs.remove(&run);
        runs
    }

    /// The agent, where its start came. An absorbed agent gives the agent that absorbed it.
    pub fn agent(&self, agent: AgentId) -> Option<&AgentNode> {
        self.agents.get(&self.joined(agent))
    }

    /// The start of an agent, by which it stands among its siblings: the start of its first
    /// session, or, for an agent hosted in its parent's session that has no session of its own,
    /// the time of its `agent.started`. `None` for an agent of its own session before its first
    /// session starts, and for an agent whose start the log does not hold. An absorbed agent gives
    /// the start of the agent that absorbed it.
    pub fn started_at(&self, agent: AgentId) -> Option<Timestamp> {
        let node = self.agent(agent)?;
        match self.sessions(node.agent.id).first() {
            Some(first) => Some(first.started_at),
            None => (node.agent.hosting == Hosting::InSession).then_some(node.said_at),
        }
    }

    /// The session that hosts an agent hosted in its parent's session: the session of its parent
    /// that it started in, which is the last of the parent's sessions to start no later than the
    /// agent's `agent.started`, or the parent's first session where none did. Where the parent has
    /// no session of its own and is itself hosted in its own parent's session, the session is
    /// found the same way among the sessions of that parent, and so on up. `None` for an agent of
    /// its own session, and where the tree holds no such session.
    pub fn host(&self, agent: AgentId) -> Option<&Session> {
        let node = self.agent(agent)?;
        let mut hosted = node;
        // A ring of agents that name each other as parents hosts nothing: the walk ends after as
        // many steps as the tree has agents.
        for _ in 0..self.agents.len() {
            if hosted.agent.hosting != Hosting::InSession {
                return None;
            }
            let parent = self.agents.get(&hosted.agent.parent?)?;
            let sessions = self.sessions(parent.agent.id);
            if let Some(first) = sessions.first() {
                let live = sessions
                    .iter()
                    .rev()
                    .find(|session| session.started_at <= node.said_at);
                return Some(live.copied().unwrap_or(first));
            }
            hosted = parent;
        }
        None
    }

    /// The end of an agent, as the contract counts it (`AgentView` of `hive-api`): its own end,
    /// or for an agent hosted in its parent's session the end of the session that hosts it
    /// ([`Tree::host`]), where that session ended earlier or the agent has no end of its own. An
    /// agent that the end of its session ended is `stopped` where the session was stopped, and
    /// `closed` otherwise. Of two ends at one time, the agent's own stands. The own end of the root
    /// agent of a run that Hive opened is the close of its run, while it stands.
    pub fn end(&self, agent: AgentId) -> Option<AgentEnd> {
        let own = self.agent(agent)?.agent.end.clone();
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

    /// The agents of a run in the order of the tree: a parent before its children, and siblings by
    /// their start ([`Tree::started_at`]), an agent without one last, and then by id. An absorbed
    /// run gives the agents of the run that absorbed it.
    ///
    /// An agent whose parent the run does not hold stands among the roots, and so does the
    /// earliest agent of a ring of agents that name each other as parents, so that the order
    /// leaves out no agent of the run.
    pub fn agents(&self, run: RunId) -> Vec<&AgentNode> {
        let Some(ids) = self.of_run.get(&self.run_as(run)) else {
            return Vec::new();
        };
        let mut of_run: Vec<(Option<Timestamp>, &AgentNode)> = ids
            .iter()
            .filter_map(|id| self.agents.get(id))
            .map(|node| (self.started_at(node.agent.id), node))
            .collect();
        // Siblings stand by their start and then by id, whatever order their events came in. The
        // id decides only between two starts at one time. In the end-to-end test of the skeleton
        // the times come from the real clock and two starts never share one, since the daemon
        // answers each hook before the next comes; where two did, the ids, which the daemon
        // derives or makes, would decide.
        of_run.sort_by_key(|(start, node)| (start.is_none(), *start, node.agent.id));
        let mut children: BTreeMap<AgentId, Vec<&AgentNode>> = BTreeMap::new();
        let mut roots = Vec::new();
        for (_, node) in &of_run {
            match node.agent.parent.filter(|parent| ids.contains(parent)) {
                Some(parent) => children.entry(parent).or_default().push(*node),
                None => roots.push(*node),
            }
        }
        let mut ordered = Vec::with_capacity(of_run.len());
        let mut placed = BTreeSet::new();
        let mut stack: Vec<&AgentNode> = roots.into_iter().rev().collect();
        loop {
            while let Some(node) = stack.pop() {
                if !placed.insert(node.agent.id) {
                    continue;
                }
                ordered.push(node);
                if let Some(children) = children.get(&node.agent.id) {
                    stack.extend(children.iter().rev().copied());
                }
            }
            match of_run
                .iter()
                .find(|(_, node)| !placed.contains(&node.agent.id))
            {
                Some((_, ring)) => stack.push(ring),
                None => return ordered,
            }
        }
    }

    /// The sessions of an agent, by generation, those that joined it under a new id of the
    /// harness among them. An absorbed agent gives the sessions of the agent that absorbed it.
    pub fn sessions(&self, agent: AgentId) -> Vec<&Session> {
        self.of_agent
            .get(&self.joined(agent))
            .into_iter()
            .flatten()
            .filter_map(|(_, session)| self.sessions.get(session))
            .collect()
    }

    /// Whether the log holds a start of the session, whether or not the start of its agent came. A
    /// meeting of the session (`session.met`) is no start: a source that writes a start where the
    /// log holds none writes it for a session that Hive only met.
    pub fn started(&self, session: SessionId) -> bool {
        self.session_starts
            .get(&session)
            .is_some_and(|(_, start)| !start.met)
    }

    /// The time at which a session that ended unseen is presumed lost: the last time that it
    /// showed life, the later of its start and of the last event by which it went on, so that its
    /// end, and the close of its run after it, do not depend on when Hive found it gone. An event
    /// at the time of an end takes nothing back, and a resume at that time does, so where the
    /// session was last resumed at that time, the end is a millisecond after it. `None` where the
    /// tree holds no record of the session.
    pub fn lost_at(&self, session: SessionId) -> Option<Timestamp> {
        let record = self.sessions.get(&session)?;
        let went_on = self.last_on(session);
        let last = went_on.map_or(record.started_at, |went_on| went_on.max(record.started_at));
        match self.resumed.get(&session) {
            Some(resumed) if *resumed >= last => {
                resumed.checked_add(Duration::from_millis(1).ok()?)
            }
            _ => Some(last),
        }
    }

    /// Whether the session is one that Hive launched, as the log holds its `session.launched`, or one that Hive goes on
    /// with at somebody's word, for as long as its process is the last one on it (`last.rs`). The end of such a
    /// session is seen by who holds its process, never presumed from a quiet transcript.
    pub fn launched(&self, session: SessionId) -> bool {
        self.launched.contains_key(&session) || self.run_by_hive(session)
    }

    /// Whether the last process on the session is one of Hive, which launched the session or started a process to go
    /// on with it (`last.rs`). Unlike [`Tree::launched`] it is not so of a session that Hive launched and that the
    /// person took into a terminal since.
    pub fn run_by_hive(&self, session: SessionId) -> bool {
        self.last.get(&session).is_some_and(Last::is_hives)
    }

    /// Whether Hive goes on with the session once it ended: with one that Hive did not launch. One that it launched has a
    /// budget and a role, which somebody has to ask for before another process starts on it, and nobody does so yet.
    /// Whoever does changes this rule, and so all who ask it: the command, the views that offer it, and the look that
    /// has a process of Hive leave a session that the person took into a terminal.
    ///
    /// The launch itself says it. The placement does so only where the router decided at the level `enforce`, and
    /// otherwise a launch is placed as it was observed. A chosen placement with no launch beside it speaks against it
    /// all the same: the log may have lost the launch.
    pub fn goes_on_in_hive(&self, session: SessionId) -> bool {
        let record = self.sessions.get(&session);
        let is_observed = record.is_some_and(|record| record.placement.reason().is_none());
        is_observed && !self.launched.contains_key(&session)
    }

    /// What the starts and the ends of the session say of its processes (`last.rs`), or `None` of one that the person
    /// started and that neither ended nor was taken up again.
    pub fn processes(&self, session: SessionId) -> Option<&Last> {
        self.last.get(&session)
    }

    /// The run, the agent and the session of the id that a harness gave a session, where the log
    /// holds the start of the session and of the agent it stands under. Where two sessions state
    /// the id, the one that started first is meant.
    pub fn session_of(
        &self,
        harness: &HarnessName,
        harness_id: &ExternalId,
    ) -> Option<(RunId, AgentId, SessionId)> {
        let (_, session) = self.by_harness.get(harness)?.get(harness_id)?.first()?;
        let (run, agent) = self.run_and_agent(*session)?;
        Some((run, agent, *session))
    }

    /// Where a session stands: the run and the agent that hold it, once each session that the
    /// harness continued under a new id is joined to the agent of the session it continues. `None`
    /// where the tree holds no start of the session, or no start of the agent it stands under.
    pub fn run_and_agent(&self, session: SessionId) -> Option<(RunId, AgentId)> {
        let record = self.sessions.get(&session)?;
        let node = self.agents.get(&record.agent)?;
        Some((node.agent.run, record.agent))
    }

    /// The agent that an agent stands as: itself, or where its first session continues a session
    /// of another agent under a new id of the harness, the agent that session stands under.
    pub fn joined(&self, agent: AgentId) -> AgentId {
        self.absorbed.get(&agent).copied().unwrap_or(agent)
    }

    /// The session that a session continues: the one that Hive launched it to continue, or the one
    /// that its lineage joins it to. `None` for a first generation, and for a fork.
    pub fn continues(&self, session: SessionId) -> Option<SessionId> {
        self.launched
            .get(&session)
            .and_then(|(_, launched)| launched.continues)
            .or_else(|| self.joins.get(&session).copied())
    }

    /// The name that a run holds: the name that its start states, where the store gives that name
    /// to this run (`Reader::run_named`). A start whose name another run claimed first holds no
    /// name, and the views show the run by its id. An absorbed run holds the name of the run that
    /// absorbed it.
    pub fn name_held(
        &self,
        run: RunId,
        reader: &dyn Reader,
    ) -> Result<Option<RunName>, StoreError> {
        let Some(record) = self.run(run) else {
            return Ok(None);
        };
        let holder = reader.run_named(record.project, &record.name)?;
        Ok((holder == Some(record.id)).then(|| record.name.clone()))
    }

    /// The placements that a session ran with, in the order of their points. The first is the
    /// placement observed at its start, with no point. Each after it was set by an event, and comes
    /// with the point of that event, its time and then its id: a `placement.decided` at the level
    /// `enforce` for the agent that the start of the session names, or a `session.resumed` that names
    /// a placement. The last is the placement of the record of the session. The decision for a
    /// worker hosted in the session is not among them.
    ///
    /// Each is made as the record's is: the observed one with the model, the effort and the account
    /// of the first report that states each, and a chosen one that shares or keeps an account not
    /// yet known with the account of that first report. Each shows the workspace that shows its
    /// place, where a record places the workspace that it names ([`places`]). A
    /// first generation has no generation before it, so a placement that keeps a part of one is
    /// left out of it. Empty where the tree holds no start of the session.
    pub fn placements(&self, session: SessionId) -> Vec<(Option<(Timestamp, Uuid)>, Placement)> {
        let Some((_, start)) = self.session_starts.get(&session) else {
            return Vec::new();
        };
        let first = self
            .sessions
            .get(&session)
            .is_none_or(|record| record.generation == Generation::FIRST);
        self.placements_as(session, start, first)
    }

    /// The runs to close at a time, each with the time of its close, in the order of their ids:
    /// each run that Hive opened around a session started by hand, and each that a launch opened by
    /// itself ([`Tree::launch_root`]), that holds no standing end, and whose close by the ends that
    /// stand ([`Tree::quiet`]) is at `at` or before it. The close is [`CLOSE_AFTER_MS`] after the
    /// last end of the run's sessions: the last end over every session of every agent of the run
    /// that no template started, joined ones among them, once each of them holds one that stands. A
    /// close that a session of the run would take back at once, since the session went on after the
    /// time of the close, is not given: so each close given stands once written, and the ingest
    /// writes it once.
    pub fn to_close(&self, at: Timestamp) -> Vec<(RunId, Timestamp)> {
        let runs: BTreeSet<&RunId> = self.opened.keys().chain(self.begun.keys()).collect();
        runs.into_iter()
            .filter(|run| {
                self.shown
                    .get(run)
                    .is_some_and(|record| record.end.is_none())
            })
            .filter_map(|run| {
                let closes = self.closes_at(*run).filter(|closes| *closes <= at)?;
                let live = self.live_in(*run);
                live.is_none_or(|live| live <= closes)
                    .then_some((*run, closes))
            })
            .collect()
    }

    /// Whether a run that Hive opened around a session started by hand, or that a launch opened by
    /// itself ([`Tree::launch_root`]), has gone quiet, by the ends that stand now: where every
    /// session of every agent of the run that no template started, joined ones among them, holds an
    /// end that stands, the last of those ends and the time [`CLOSE_AFTER_MS`] after it, at which
    /// the run closes. The run is one whose root agent is the agent that the session of the run's
    /// id (`RunId::derived`) stands under, or that the first session that Hive launched in it does,
    /// where that agent is a root of the run and the session is its first. `None` for every other
    /// run, a run with a plan among them, while a session of the run has no end that stands, and
    /// while the run holds an end that stands of another outcome than the close, such as a stop: no
    /// close of the hour comes to such a run, and that end is its outcome. Both times hold after
    /// the close, which is written at `closes_at` ([`Tree::to_close`]); a session that goes on
    /// takes back its end, and both times with it. This is the one rule of the close: the close
    /// that the ingest writes and the times that a view shows come from it alike.
    pub fn quiet(&self, run: RunId) -> Option<Quiet> {
        self.closing_root(run)?;
        if self.ended_otherwise(run) {
            return None;
        }
        let ends: Option<Vec<Timestamp>> = self
            .of_run
            .get(&run)?
            .iter()
            .inspect(|_| visited(1))
            .filter_map(|agent| self.agents.get(agent))
            .filter(|node| node.agent.template.is_none())
            .flat_map(|node| {
                let folded = self.folded.get(&node.agent.id).map(|left| Some(left.end));
                let sessions = self.of_agent.get(&node.agent.id).into_iter().flatten();
                sessions
                    .inspect(|_| visited(1))
                    .map(|(_, session)| {
                        let record = self.sessions.get(session)?;
                        record.end.as_ref().map(|end| end.at)
                    })
                    .chain(folded)
            })
            .collect();
        let since = ends?.into_iter().max()?;
        let closes_at = since.checked_add(Duration::from_millis(CLOSE_AFTER_MS).ok()?)?;
        Some(Quiet { since, closes_at })
    }

    /// The place of a workspace, where a record of it came.
    pub fn place(&self, workspace: WorkspaceId) -> Option<Place> {
        self.places.place(workspace)
    }

    /// Whether a record of the workspace came, so that the ingest records it once.
    pub fn recorded(&self, workspace: WorkspaceId) -> bool {
        self.places.recorded(workspace)
    }

    /// The state of a session at the time of an answer: the last of its states
    /// ([`Tree::states`]), or `lost` where the session has not ended and its node is not online at
    /// `at` ([`Online`]): since its last report and the time a node counts as online after it, or
    /// since the start of the session where the node never reported. `None` where the tree holds
    /// no start of the session.
    pub fn state(
        &self,
        session: SessionId,
        activity: &Activity,
        at: Timestamp,
        online: Online,
    ) -> Option<StateAt> {
        let record = self.sessions.get(&session)?;
        let last = self.last_state(record, activity)?;
        if record.end.is_some() {
            return Some(last);
        }
        let node = record.placement.node();
        let seen = activity.last_report(node);
        let until = seen.and_then(|seen| seen.checked_add(online.after_report));
        let reports = seen.is_some() && until.is_none_or(|until| until >= at);
        if online.here == Some(node) || reports {
            return Some(last);
        }
        Some(StateAt {
            state: State::Lost,
            since: until.unwrap_or(record.started_at),
        })
    }

    /// The states that a session went through, in order, as its events say them by the rules of
    /// [`activity`], with the ends as the tree has them and a finished turn of a worker waiting
    /// for nothing known, as [`Tree::state`] gives the last of them. It holds no `lost`, which is
    /// judged at the time of an answer. Empty where the tree holds no start of the session.
    pub fn states(&self, session: SessionId, activity: &Activity) -> Vec<StateAt> {
        let Some(record) = self.sessions.get(&session) else {
            return Vec::new();
        };
        let standing = self.standing_end(session);
        let mut states = activity.steps(session, Ends::Tree(standing.as_ref().map(|end| end.0)));
        states.extend(self.beyond(record, standing, states.last().copied()));
        for step in &mut states {
            *step = self.waits_as(record, *step);
        }
        states.dedup();
        states
    }

    /// The last of the states of a session ([`Tree::states`]), read from the one that the activity
    /// keeps of its moves, and not from all of them ([`Activity::last_step`]).
    fn last_state(&self, record: &Session, activity: &Activity) -> Option<StateAt> {
        let standing = self.standing_end(record.id);
        let ends = Ends::Tree(standing.as_ref().map(|end| end.0));
        let last = activity.last_step(record.id, ends);
        let last = self.beyond(record, standing, last).or(last)?;
        Some(self.waits_as(record, last))
    }

    /// The state that the tree adds after `last`, the last one that the moves of a session give, where
    /// it adds one: the end that stands, where the activity has not read it yet, the state after an
    /// end that an event took back which moves no state, and the start where no move gives a state.
    fn beyond(
        &self,
        record: &Session,
        standing: Option<(Said, SessionEnd)>,
        last: Option<StateAt>,
    ) -> Option<StateAt> {
        let ended = standing.map(|(_, end)| StateAt {
            state: State::Ended,
            since: end.at,
        });
        match (ended, last) {
            (Some(ended), last) => (last != Some(ended)).then_some(ended),
            // Idle for nothing known since the session last went on, as after a resume.
            (None, Some(last)) if last.state == State::Ended => {
                self.last_on(record.id).map(|went_on| StateAt {
                    state: State::Idle(Idle::Unknown),
                    since: went_on,
                })
            }
            (None, Some(_)) => None,
            (None, None) => Some(StateAt {
                state: State::Starting,
                since: record.started_at,
            }),
        }
    }

    /// A state of a session as the tree shows it: a finished turn of a worker waits for nothing known.
    fn waits_as(&self, record: &Session, step: StateAt) -> StateAt {
        let is_worker =
            || (self.agents.get(&record.agent)).is_some_and(|node| node.agent.parent.is_some());
        match step.state {
            State::Idle(Idle::Person) if is_worker() => StateAt {
                state: State::Idle(Idle::Unknown),
                ..step
            },
            _ => step,
        }
    }

    /// The run that a run stands as: itself, or the run that absorbed it, followed to a run that
    /// no other absorbed. Runs that absorb each other in a ring stand as the least of the ring.
    fn run_as(&self, run: RunId) -> RunId {
        let mut path: Vec<RunId> = Vec::new();
        let mut at = run;
        while let Some(next) = self.absorbed_runs.get(&at) {
            if let Some(ring) = path.iter().position(|seen| *seen == at) {
                return path[ring..].iter().min().copied().unwrap_or(at);
            }
            path.push(at);
            at = *next;
        }
        at
    }

    /// The runs that stand as a run through it: the run, and every run that a chain of absorbed
    /// runs leads to it from.
    fn through(&self, run: RunId) -> BTreeSet<RunId> {
        let mut found = BTreeSet::from([run]);
        let mut next = vec![run];
        while let Some(into) = next.pop() {
            for from in self.absorbed_from.get(&into).into_iter().flatten() {
                visited(1);
                if found.insert(*from) {
                    next.push(*from);
                }
            }
        }
        found
    }

    fn run_started(&mut self, said: Said, event: &Event, data: &run::Started, dirty: &mut Dirty) {
        let (Some(id), Some(started_by)) = (event.run, event.actor.clone()) else {
            return;
        };
        // The agent that ended with the run, where this start makes the run one that closes no more.
        dirty.agents.extend(self.closing_root(id));
        let run = Run::new(RunFields {
            id,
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
            started_at: event.at,
            end: None,
        });
        if let Ok(run) = run
            && keep(&mut self.runs, id, said, run)
        {
            dirty.runs.insert(id);
        }
    }

    fn agent_started(
        &mut self,
        said: Said,
        event: &Event,
        data: &agent::Started,
        dirty: &mut Dirty,
    ) {
        let Some(fields) = started_as(event, data) else {
            return;
        };
        let id = fields.id;
        let before = self.names_of_start(id);
        if self.agent_starts.take(id, said, fields) {
            self.agent_stands(id, before, dirty);
        }
    }

    /// Takes the start of an agent that comes again in place of the earlier one of its event, and
    /// says whether the start that stands then is known.
    fn agent_started_again(
        &mut self,
        said: Said,
        event: &Event,
        data: &agent::Started,
        dirty: &mut Dirty,
    ) -> bool {
        let Some(fields) = started_as(event, data) else {
            return false;
        };
        let id = fields.id;
        let before = self.names_of_start(id);
        if !(self.agent_starts).take_back(id, said.1, Some((said, &fields))) {
            return false;
        }
        self.agent_starts.take(id, said, fields);
        self.agent_stands(id, before, dirty);
        true
    }

    /// The run and the parent that the start of an agent that stands names.
    fn names_of_start(&self, id: AgentId) -> Option<(RunId, Option<AgentId>)> {
        let (_, fields) = self.agent_starts.get(&id)?;
        Some((fields.run, fields.parent))
    }

    /// Puts the start of an agent that stands now in place of one that named `before`, in what the
    /// facts name, and marks what rests on it.
    fn agent_stands(
        &mut self,
        id: AgentId,
        before: Option<(RunId, Option<AgentId>)>,
        dirty: &mut Dirty,
    ) {
        if let Some((run, parent)) = before {
            drop_from(&mut self.named_in, run, &id);
            if let Some(parent) = parent {
                drop_from(&mut self.children, parent, &id);
            }
            dirty.runs.insert(run);
        }
        if let Some((run, parent)) = self.names_of_start(id) {
            self.named_in.entry(run).or_default().insert(id);
            if let Some(parent) = parent {
                self.children.entry(parent).or_default().insert(id);
            }
            dirty.runs.insert(run);
        }
        dirty.agents.insert(id);
        // A session under the agent absorbs the run around it into the run that the start names.
        dirty.around.extend(
            self.of_agent
                .get(&id)
                .into_iter()
                .flatten()
                .map(|(_, s)| *s),
        );
    }

    fn session_started(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Started,
        dirty: &mut Dirty,
    ) {
        self.session_opened(said, event, data, false, dirty);
    }

    /// Takes a `session.met`: the session as a start of it that says the harness and the harness's
    /// id, in the workspace of no folder of the node of the event, which the first start of the
    /// session replaces.
    fn session_met(&mut self, said: Said, event: &Event, data: &session::Met, dirty: &mut Dirty) {
        let data = session::Started {
            harness: data.harness.clone(),
            workspace: WorkspaceId::unplaced(event.node),
            harness_id: Some(data.harness_id.clone()),
        };
        self.session_opened(said, event, &data, true, dirty);
    }

    /// Takes a start of a session, or a meeting of it where `met`. Of two starts the earlier
    /// stands, and of two meetings the earlier; a start stands over a meeting whatever their times,
    /// so that a hook that comes after telemetry fills the folder and the start of the session.
    fn session_opened(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Started,
        met: bool,
        dirty: &mut Dirty,
    ) {
        let Some((id, start)) = opened_as(event, data, met) else {
            return;
        };
        let wanted = self.wants_of(id);
        let before = self.session_starts.get(&id).cloned();
        // The places take every start of the log, also one that another start of the session
        // stands before, so what they keep is the log's whatever order the starts came in and
        // whatever folded between them. A start touches the sessions of a place only where it
        // changes how the place shows. A session that Hive met names no folder of its own, so its
        // start counts for no place.
        let shown = self.places.place(data.workspace);
        if !met {
            self.places.start(data.workspace, event.at, id, said.1);
        }
        let moved = self.places.place(data.workspace) != shown;
        if self.session_starts.take(id, said, start) {
            self.session_stands(id, before, wanted, dirty);
        }
        if moved {
            self.touch_place(data.workspace, dirty);
        }
    }

    /// Takes the start of a session that comes again in place of the earlier one of its event, and
    /// what it says of the world: the start at its workspace, and the name of its harness. Says
    /// whether what the tree then holds is known.
    fn session_started_again(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Started,
        dirty: &mut Dirty,
    ) -> bool {
        let Some((id, start)) = opened_as(event, data, false) else {
            return false;
        };
        let wanted = self.wants_of(id);
        let before = self.session_starts.get(&id).cloned();
        let mut places = self.places.started_by(&BTreeSet::from([said.1]));
        places.retain(|workspace| *workspace != data.workspace);
        let shown: Vec<_> = (places.iter().copied())
            .chain([data.workspace])
            .map(|workspace| (workspace, self.places.place(workspace)))
            .collect();
        self.places.start(data.workspace, event.at, id, said.1);
        let mut known = self.places.knows(data.workspace);
        for workspace in places {
            known &= self.places.take_back(workspace, &BTreeSet::from([said.1]));
        }
        self.names_harness(&data.harness, said.1);
        for (harness, named) in &mut self.harnesses {
            if *harness != data.harness {
                named.take_back(said.1);
                known &= named.known();
            }
        }
        self.harnesses.retain(|_, named| !named.is_empty());
        if !(known && (self.session_starts).take_back(id, said.1, Some((said, &start)))) {
            return false;
        }
        self.session_starts.take(id, said, start);
        self.session_stands(id, before, wanted, dirty);
        for (workspace, shown) in shown {
            if self.places.place(workspace) != shown {
                self.touch_place(workspace, dirty);
            }
        }
        true
    }

    /// Notes that an event of a session named a harness.
    fn names_harness(&mut self, harness: &HarnessName, id: Uuid) {
        match self.harnesses.get_mut(harness) {
            Some(named) => named.take((), id),
            None => {
                let named = self.harnesses.entry(harness.clone()).or_default();
                named.take((), id);
            }
        }
    }

    /// Puts the start of a session that stands now in place of `before`, in what the facts name,
    /// and marks what rests on it. `wanted` is what the lineage of the session named before.
    fn session_stands(
        &mut self,
        id: SessionId,
        before: Option<(Said, SessionStart)>,
        wanted: Vec<(HarnessName, ExternalId)>,
        dirty: &mut Dirty,
    ) {
        let Some(((at, _), start)) = self.session_starts.get(&id).cloned() else {
            return;
        };
        if let Some(((at, _), before)) = &before {
            let workspace = before.placement.workspace();
            let placed = self.placed.get(&id).is_some_and(|placed| {
                placed
                    .values()
                    .any(|p| p.placement.workspace() == workspace)
            });
            if !placed {
                drop_from(&mut self.named_at, workspace, &id);
            }
            drop_from(&mut self.own, before.agent, &(*at, id));
            if let Some(harness_id) = &before.harness_id {
                if let Some(ids) = self.by_harness.get_mut(&before.harness) {
                    drop_from(ids, harness_id.clone(), &(*at, id));
                    if ids.is_empty() {
                        self.by_harness.remove(&before.harness);
                    }
                }
                self.wanting(&before.harness, harness_id, dirty);
            }
            dirty.stands.extend(
                self.own
                    .get(&before.agent)
                    .into_iter()
                    .flatten()
                    .map(|(_, s)| *s),
            );
            dirty.firsts.insert(before.agent);
            dirty.agents.insert(before.agent);
        }
        let agent = start.agent;
        self.own.entry(agent).or_default().insert((at, id));
        let workspace = start.placement.workspace();
        self.named_at.entry(workspace).or_default().insert(id);
        if let Some(harness_id) = &start.harness_id {
            self.by_harness
                .entry(start.harness.clone())
                .or_default()
                .entry(harness_id.clone())
                .or_default()
                .insert((at, id));
            self.wanting(&start.harness, harness_id, dirty);
        }
        self.opened.insert(RunId::derived(id), id);
        self.set_wants(id, wanted);
        dirty.joins.insert(id);
        dirty
            .stands
            .extend(self.own.get(&agent).into_iter().flatten().map(|(_, s)| *s));
        dirty.firsts.insert(agent);
        dirty.agents.insert(agent);
        // A session that continues another stands under an agent that its start does not name. Where
        // a start of the same time took the place of another, it stands there as before, and then
        // nothing else makes its record again.
        dirty.records.insert(id);
        dirty.runs.insert(RunId::derived(id));
    }

    /// Marks the sessions whose lineage names an id of a harness, to join again.
    fn wanting(&self, harness: &HarnessName, harness_id: &ExternalId, dirty: &mut Dirty) {
        let key = (harness.clone(), harness_id.clone());
        dirty
            .joins
            .extend(self.wants.get(&key).into_iter().flatten().copied());
    }

    /// Notes the run that the end of an agent names.
    fn names_end(&mut self, agent: AgentId, run: Option<RunId>) {
        if let Some(run) = run {
            self.ends_in.entry(run).or_default().insert(agent);
            self.ended_in.entry(agent).or_default().insert(run);
        }
    }

    /// Takes an event that makes a record and comes again in place of the earlier text of its id,
    /// where both are of one kind, of one run, one agent and one session: a start or an end of an
    /// agent or of a session, or a report on the start of one. The tree finds what the earlier text
    /// stated by the id of the event among the facts of what its envelope names. Says whether what
    /// it then holds is known: it is not for an event of another kind, nor where the facts that are
    /// kept beside the one that stands ran out ([`facts`]).
    fn fact_again(&mut self, event: &Event, id: Uuid, change: u64) -> bool {
        let said = (event.at, id);
        let mut dirty = Dirty::default();
        let known = match &event.data {
            Data::AgentStarted(data) => self.agent_started_again(said, event, data, &mut dirty),
            Data::AgentFinished(data) => {
                let Some(agent) = event.agent else {
                    return false;
                };
                self.names_end(agent, event.run);
                let end = finished_as(event, data);
                dirty.agents.insert(self.joined(agent));
                let known = (self.agent_ends).take_back(agent, id, Some((said, &end)));
                self.agent_ends.take(agent, said, end);
                known
            }
            Data::SessionStarted(data) => self.session_started_again(said, event, data, &mut dirty),
            Data::SessionEnded(data) => {
                let Some(session) = event.session else {
                    return false;
                };
                let (sort, end) = ended_as(event, data);
                let end = HeldEnd { end, change };
                let mut known = true;
                for of in [Sort::Known, Sort::Lost] {
                    let next = (of == sort).then_some((said, &end));
                    known &= self.session_ends.take_back((session, of), id, next);
                }
                self.session_ends.take((session, sort), said, end);
                let last = self.last.entry(session).or_default();
                last.take(Mark::End, event.at, event.id);
                self.touch(session, &mut dirty);
                known
            }
            Data::SessionReported(data) => {
                let Some(session) = event.session else {
                    return false;
                };
                let wanted = self.wants_of(session);
                if let Some(reports) = self.reports.get_mut(&session) {
                    reports.retain(|(_, _, _, held), _| *held != id);
                }
                self.set_wants(session, wanted);
                self.session_reported(said, event, data, &mut dirty);
                true
            }
            _ => false,
        };
        if known {
            self.settle(dirty);
        }
        known
    }

    /// Takes an end of a run. Every end is kept, and the one that stands is read from them all
    /// ([`Tree::run_end`]).
    fn run_ended(&mut self, said: Said, event: &Event, data: &run::Ended, dirty: &mut Dirty) {
        let Some(run) = event.run else {
            return;
        };
        if self.floors.get(&run).is_some_and(|floor| event.at < *floor) {
            return;
        }
        let end = RunEnd {
            at: event.at,
            outcome: data.outcome,
        };
        self.run_ends.entry(run).or_default().insert(said, end);
        dirty.runs.insert(run);
    }

    /// Takes what Hive said of a session that it launched: the session it continues, and the
    /// cause of the rotation, which the record of the session carries.
    fn session_launched(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Launched,
        dirty: &mut Dirty,
    ) {
        let Some(session) = event.session else {
            return;
        };
        if let Some(run) = event.run.filter(|_| data.continues.is_none()) {
            // The agent that ended with the run, where this launch is the first of the run now.
            dirty.agents.extend(self.closing_root(run));
            self.begun.entry(run).or_default().insert((said, session));
            let launches = self.begun_by.entry(session).or_default();
            launches.insert((run, said));
            dirty.runs.insert(run);
        }
        if keep(&mut self.launched, session, said, data.clone()) {
            self.touch(session, dirty);
        }
    }

    /// Notes that a run has a plan, as an event of the plan family says that names it. The agent that
    /// ended with the run is made again: such a run closes no more, and the agent ends with it no more.
    fn has_plan(&mut self, run: Option<RunId>, dirty: &mut Dirty) {
        let Some(run) = run else {
            return;
        };
        let root = self.closing_root(run);
        if self.planned.insert(run, ()).is_none() {
            dirty.agents.extend(root);
            dirty.runs.insert(run);
        }
    }

    /// Takes a report on the start of a session: its lineage, which may join the session to the
    /// agent of the session it continues, and the model, the effort and the account of its
    /// placement.
    fn session_reported(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Reported,
        dirty: &mut Dirty,
    ) {
        let Some(session) = event.session else {
            return;
        };
        let wanted = self.wants_of(session);
        let (rank, name) = source_rank(&event.source);
        self.reports
            .entry(session)
            .or_default()
            .insert((rank, name, said.0, said.1), data.on.clone());
        self.set_wants(session, wanted);
        dirty.joins.insert(session);
        dirty.records.insert(session);
    }

    /// Takes a resume of a session: it takes back the ends that came before it, and may set the
    /// placement that the session runs with from its point on.
    fn session_resumed(
        &mut self,
        said: Said,
        event: &Event,
        data: &session::Resumed,
        dirty: &mut Dirty,
    ) {
        let Some(session) = event.session else {
            return;
        };
        let last = self.resumed.entry(session).or_insert(said.0);
        *last = (*last).max(said.0);
        if let Some(placement) = &data.placement {
            self.named_at
                .entry(placement.workspace())
                .or_default()
                .insert(session);
            self.placed.entry(session).or_default().insert(
                said,
                Placed {
                    decided_for: None,
                    placement: placement.clone(),
                },
            );
        }
        self.touch(session, dirty);
    }

    /// Takes a placement that Hive decided in a session: at the level `enforce`, the last for the
    /// session's own agent stands. It is kept with the agent that it is for, since only the start
    /// of the session says whether that is the session's own.
    fn placement_decided(
        &mut self,
        said: Said,
        event: &Event,
        data: &placement::Decided,
        dirty: &mut Dirty,
    ) {
        let (Some(agent), Some(session), placement::Level::Enforce) =
            (event.agent, event.session, data.level)
        else {
            return;
        };
        let Ok(placement) = data.placement.placement() else {
            return;
        };
        self.named_at
            .entry(placement.workspace())
            .or_default()
            .insert(session);
        self.placed.entry(session).or_default().insert(
            said,
            Placed {
                decided_for: Some(agent),
                placement,
            },
        );
        dirty.records.insert(session);
    }

    /// Takes the record of a workspace into the places, and makes again the sessions of its place
    /// ([`Tree::touch_place`]).
    fn workspace_recorded(
        &mut self,
        said: Said,
        event: &Event,
        data: &workspace::Recorded,
        dirty: &mut Dirty,
    ) {
        let changed = self.places.take_changed(places::Record {
            said,
            node: event.node,
            recorded: data.clone(),
        });
        for workspace in changed {
            for session in self.named_at.get(&workspace).into_iter().flatten() {
                visited(1);
                dirty.records.insert(*session);
            }
        }
    }

    /// Marks the sessions whose placements name a workspace of the place of a workspace, to make
    /// their records again, where a start of a session changed how the place shows. A place of
    /// one workspace is shown by that workspace, as a workspace that no record places is, so
    /// nothing of it changes a placement.
    fn touch_place(&self, workspace: WorkspaceId, dirty: &mut Dirty) {
        let joined = self
            .places
            .place(workspace)
            .map(|place| self.places.workspaces(&place))
            .unwrap_or_default();
        if joined.len() < 2 {
            return;
        }
        for workspace in joined {
            for session in self.named_at.get(&workspace).into_iter().flatten() {
                visited(1);
                dirty.records.insert(*session);
            }
        }
    }

    /// Takes the time of an event of a session that went on ([`goes_on`]), and marks what it takes
    /// back: an end of the session, of its agent or of its run that the records show before it,
    /// where it can be taken back. The latest end of a run that Hive made stands whatever goes on
    /// after it ([`Tree::run_end`]), so where the record of the run shows it ([`Tree::stays`]),
    /// an event after it marks nothing for it, and an event of a session that ended nothing
    /// before it marks nothing at all.
    fn take_going_on(&mut self, event: &Event, id: Uuid, dirty: &mut Dirty) {
        if let Some(session) = event.session.filter(|_| goes_on(event)) {
            self.went_on_at(session, event.at, id, dirty);
        }
    }

    /// The same for a session that went on at a time, by the event of an id.
    fn went_on_at(&mut self, session: SessionId, at: Timestamp, id: Uuid, dirty: &mut Dirty) {
        let last = self.last_on(session);
        self.went_on.entry(session).or_default().take(at, id);
        if last.is_some_and(|last| last >= at) {
            return;
        }
        let before = |end: Option<Timestamp>| end.is_some_and(|end| end < at);
        let Some(record) = self.sessions.get(&session) else {
            return;
        };
        let node = self.agents.get(&record.agent);
        let run = node
            .filter(|node| node.agent.template.is_none())
            .and_then(|node| self.shown.get(&node.agent.run));
        if before(record.end.as_ref().map(|end| end.at))
            || before(
                node.and_then(|node| node.agent.end.as_ref())
                    .map(|end| end.at),
            )
            || before(
                run.filter(|run| !self.stays(run))
                    .and_then(|run| run.end.as_ref())
                    .map(|end| end.at),
            )
        {
            dirty.agents.insert(record.agent);
        }
    }

    /// Takes an event of which the content is lost with its row: its session may have gone on by
    /// it, and is taken to have, where nothing that is still known of the event says otherwise
    /// ([`may_go_on`]). A session that is shown as open and is closed costs the person a look, and
    /// one that is shown as closed and works is seen by nobody.
    ///
    /// An event whose time is lost as well stands where the log holds it
    /// ([`Tree::went_on_unseen`]).
    fn take_lost(&mut self, unread: &Unread, change: u64) {
        let Some(session) = unread.session().filter(|_| may_go_on(unread)) else {
            return;
        };
        let mut dirty = Dirty::default();
        if let Some(at) = unread.at() {
            self.went_on_at(session, at, unread.id(), &mut dirty);
        } else {
            let said = (change, unread.id());
            let last = self.unseen.entry(session).or_insert(said);
            *last = (*last).max(said);
            self.touch(session, &mut dirty);
        }
        self.settle(dirty);
    }

    /// The time at which a session went on by an event of which the time is lost: a millisecond
    /// after the last end of the session that the log holds before the event, of the ends that may
    /// stand, and at the latest that of an end that the log holds after it, which stands then. Of the
    /// ends that say how the session ended, and of those that say `lost`, the tree keeps the one of
    /// the latest time each: one after the event that states an earlier time than another of its sort
    /// before the event is not known here, and the session went on. The
    /// end of its agent and of its run may be later by more than that, and stand. `None` where no
    /// such event came, or the log holds no end before it.
    ///
    /// It is read from the ends each time, so it is the same whatever the order in which the tree
    /// takes the events of a group that comes back.
    fn went_on_unseen(&self, session: SessionId) -> Option<Timestamp> {
        let (unseen, _) = self.unseen.get(&session)?;
        let (mut before, mut after) = (None, None);
        for sort in [Sort::Known, Sort::Lost] {
            if let Some(((at, _), held)) = self.session_ends.get(&(session, sort)) {
                if held.change < *unseen {
                    before = before.max(Some(*at));
                } else {
                    after = after.into_iter().chain([*at]).min();
                }
            }
        }
        let went_on = before?.checked_add(Duration::from_millis(1).ok()?)?;
        Some(after.map_or(went_on, |after| went_on.min(after)))
    }

    /// The time of the last event of a session that went on.
    fn last_on(&self, session: SessionId) -> Option<Timestamp> {
        let went_on = self.went_on.get(&session).and_then(Top::first);
        went_on.max(self.went_on_unseen(session))
    }

    /// Takes an event that comes again and that makes no record, of one kind and of one session
    /// and run in every text of its id: it changes when its session last went on, and what that
    /// takes back or lets stand again. Says whether what the tree then holds is known: it is not
    /// where the events kept of the session ran out, nor where a part that folded from its group
    /// left a floor, or its session a generation, that leans on the time before.
    fn goes_on_again(&mut self, session: SessionId, event: &Event, id: Uuid) -> bool {
        let before = self.last_on(session);
        let went_on = self.went_on.entry(session).or_default();
        went_on.take_back(id);
        if goes_on(event) {
            went_on.take(event.at, id);
        }
        if !went_on.known() {
            return false;
        }
        if went_on.is_empty() {
            self.went_on.remove(&session);
        }
        if self.last_on(session) == before {
            return true;
        }
        let floor = (self.stands.get(&session))
            .and_then(|(_, agent)| self.agents.get(agent))
            .is_some_and(|node| self.floors.contains_key(&node.agent.run));
        if floor || self.came_back(session) {
            return false;
        }
        let mut dirty = Dirty::default();
        self.touch(session, &mut dirty);
        self.settle(dirty);
        true
    }

    /// Takes the record of a workspace that comes again in place of the earlier one of its event,
    /// or takes that one back where this build reads the new one no more, and makes again the
    /// sessions of each place that shows otherwise.
    fn recorded_again(&mut self, id: Uuid, record: Option<places::Record>) {
        let mut dirty = Dirty::default();
        for workspace in self.places.take_again(id, record) {
            for session in self.named_at.get(&workspace).into_iter().flatten() {
                visited(1);
                dirty.records.insert(*session);
            }
        }
        self.settle(dirty);
    }

    /// Takes back what the events of some ids gave of the world, which no fold takes back: the
    /// starts at the workspaces, and the names of the harnesses. The sessions of each place that
    /// shows otherwise are made again. Says whether what is left is known.
    fn world_back(&mut self, ids: &BTreeSet<Uuid>, dirty: &mut Dirty) -> bool {
        let mut known = true;
        for workspace in self.places.started_by(ids) {
            let shown = self.places.place(workspace);
            known &= self.places.take_back(workspace, ids);
            if self.places.place(workspace) != shown {
                self.touch_place(workspace, dirty);
            }
        }
        // A start that came again and did not find a place among those kept is of none by now.
        known &= self.places.known();
        for named in self.harnesses.values_mut() {
            ids.iter().for_each(|id| named.take_back(*id));
            known &= named.known();
        }
        self.harnesses.retain(|_, named| !named.is_empty());
        known
    }

    /// Whether the end that the record of a run shows stands whatever goes on after it: the latest
    /// end of the run itself where Hive made it, which no session that goes on takes back
    /// ([`Tree::run_end`]). An earlier end of its own says nothing, even where it equals the end
    /// shown: that end may be one of a run absorbed into it, after its latest, which a session
    /// that goes on takes back, and the latest then stands in its place.
    fn stays(&self, run: &Run) -> bool {
        let Some(end) = &run.end else {
            return false;
        };
        !self.taken_back(run.id, end.outcome)
            && self
                .run_ends
                .get(&run.id)
                .and_then(|ends| ends.values().next_back())
                .is_some_and(|own| own == end)
    }

    /// Marks the agent that a session stands under, to make it and its sessions again.
    fn touch(&self, session: SessionId, dirty: &mut Dirty) {
        if let Some((_, agent)) = self.stands.get(&session) {
            dirty.agents.insert(*agent);
        }
    }

    /// Makes again what a change of facts reaches, in the order in which each part rests on the
    /// parts before it: the joins, the agent that each session stands under, the agents and the
    /// runs absorbed, and then the records of the agents with their sessions, and of the runs.
    fn settle(&mut self, mut dirty: Dirty) {
        for session in core::mem::take(&mut dirty.joins) {
            self.join_again(session, &mut dirty);
        }
        self.stand_again(&mut dirty);
        for agent in core::mem::take(&mut dirty.firsts) {
            self.absorb_again(agent, &mut dirty);
        }
        for session in core::mem::take(&mut dirty.around) {
            self.absorb_run_again(session, &mut dirty);
        }
        let agents = core::mem::take(&mut dirty.agents);
        for agent in &agents {
            self.make_agent(*agent, &mut dirty.runs);
            self.make_sessions(*agent);
        }
        for session in core::mem::take(&mut dirty.records) {
            match self.stands.get(&session) {
                Some((_, agent)) if !agents.contains(agent) => self.make_record(session, *agent),
                _ => {}
            }
        }
        for run in core::mem::take(&mut dirty.runs) {
            self.make_run(run);
            let stands = self.run_as(run);
            if stands != run {
                self.make_run(stands);
            }
            self.end_root(stands);
            self.address(stands);
        }
    }

    /// Makes the end of the root agent of a run that Hive opened again, once the run is made: the
    /// agent ends with the close of its run ([`Tree::agent_end`]).
    fn end_root(&mut self, run: RunId) {
        let Some(root) = self.closing_root(run) else {
            return;
        };
        let end = self.agent_end(root);
        let Some(node) = self.agents.get_mut(&root) else {
            return;
        };
        if node.agent.end == end {
            return;
        }
        let fields = AgentFields {
            end,
            ..node.agent.clone().into_fields()
        };
        if let Ok(agent) = Agent::new(fields) {
            node.agent = agent;
        }
    }

    /// Gives each agent of a run its address, as the module doc says: by the time of their starts
    /// and then by their ids, the first agent of each name keeps it, and each after it takes the
    /// first `<name>-<n>` from 2 on that no agent of the run holds yet. Where the run kept what its
    /// last pass left ([`numbers`]), the agents that came into it since take their addresses from
    /// that, and the agents whose starts stand after the first of them take theirs again: so a
    /// start walks only the agents of its run that stand after it. Otherwise the full pass gives
    /// every address again, in one pass over the agents of the run: a number below the next number
    /// kept for a name was held when that number was found, and what is held stays held, so the
    /// search for a name goes on where the last one ended.
    fn address(&mut self, run: RunId) {
        // An agent noted as come into the run is in it with its start: its record is made, moved
        // and taken away only by `Tree::make_agent`, through `Numbers::moved`, which takes out of
        // the note an agent that leaves the run, and a record is made only from a start.
        let inserted = self.numbers.joined(run).and_then(|joined| {
            let starts: Option<Vec<Start>> = joined
                .into_iter()
                .map(|id| {
                    let ((at, _), fields) = self.agent_starts.get(&id)?;
                    Some((*at, id, fields.name.clone()))
                })
                .collect();
            self.numbers.insert(run, starts?)
        });
        let addresses = inserted.unwrap_or_else(|| {
            let (addresses, numbering) = Numbering::full(self.starts_of(run));
            self.numbers.keep(run, numbering);
            addresses
        });
        for (id, address) in addresses {
            if let Some(node) = self.agents.get_mut(&id)
                && let Some(agent) = renamed(&node.agent, address)
            {
                node.agent = agent;
            }
        }
    }

    /// The starts of the agents of a run, by which the full pass gives their addresses.
    fn starts_of(&self, run: RunId) -> Vec<Start> {
        self.of_run
            .get(&run)
            .into_iter()
            .flatten()
            .filter_map(|id| {
                let ((at, _), fields) = self.agent_starts.get(id)?;
                Some((*at, *id, fields.name.clone()))
            })
            .collect()
    }

    /// Finds the join of a session again, and marks its agent to find again where it moved.
    fn join_again(&mut self, session: SessionId, dirty: &mut Dirty) {
        let join = self.join_of(session);
        let before = self.joins.get(&session).copied();
        if join == before {
            return;
        }
        if let Some(before) = before {
            drop_from(&mut self.joined_by, before, &session);
        }
        match join {
            Some(join) => {
                self.joins.insert(session, join);
                self.joined_by.entry(join).or_default().insert(session);
            }
            None => {
                self.joins.remove(&session);
            }
        }
        dirty.stands.insert(session);
    }

    /// The session that a session continues under a new id of the harness, as its lineage says.
    fn join_of(&self, session: SessionId) -> Option<SessionId> {
        let kept = self.kept.get(&session).and_then(|kept| kept.join);
        self.join_held(session).or(kept)
    }

    /// The session that a session continues among those that memory holds, as [`Tree::join_of`]
    /// finds it.
    fn join_held(&self, session: SessionId) -> Option<SessionId> {
        let ((at, _), start) = self.session_starts.get(&session)?;
        let node = start.placement.node();
        let ids = self.by_harness.get(&start.harness);
        for derivation in self.lineage(session)? {
            if derivation.how == DerivedHow::Forked {
                return None;
            }
            let earlier: Vec<SessionId> = ids
                .and_then(|ids| ids.get(&derivation.session))
                .into_iter()
                .flatten()
                .filter(|(started, other)| (*started, *other) < (*at, session))
                .map(|(_, other)| *other)
                .collect();
            let here = earlier.iter().find(|other| {
                self.session_starts
                    .get(other)
                    .is_some_and(|(_, start)| start.placement.node() == node)
            });
            if let Some(other) = here.or(earlier.first()) {
                return Some(*other);
            }
        }
        None
    }

    /// The lineage of a session: the `derived_from` of the first report on its start that states
    /// one, nearest first.
    fn lineage(&self, session: SessionId) -> Option<&[Derivation]> {
        self.reports
            .get(&session)?
            .values()
            .find_map(|ReportOn::Started { derived_from, .. }| derived_from.as_deref())
    }

    /// The ids of its harness that the lineage of a session names as resumed, before a fork.
    fn wants_of(&self, session: SessionId) -> Vec<(HarnessName, ExternalId)> {
        let (Some((_, start)), Some(lineage)) =
            (self.session_starts.get(&session), self.lineage(session))
        else {
            return Vec::new();
        };
        lineage
            .iter()
            .take_while(|derivation| derivation.how == DerivedHow::Resumed)
            .map(|derivation| (start.harness.clone(), derivation.session.clone()))
            .collect()
    }

    /// Keeps the ids that the lineage of a session names, in place of those it named before.
    fn set_wants(&mut self, session: SessionId, before: Vec<(HarnessName, ExternalId)>) {
        let now = self.wants_of(session);
        if now == before {
            return;
        }
        for key in before {
            drop_from(&mut self.wants, key, &session);
        }
        for key in now {
            self.wants.entry(key).or_default().insert(session);
        }
    }

    /// Finds again the agent that each marked session stands under, and that of every session that
    /// rests on one of them, in the order of their starts, so that what a session rests on is found
    /// before it.
    fn stand_again(&mut self, dirty: &mut Dirty) {
        let mut reached = BTreeSet::new();
        let mut next: Vec<SessionId> = core::mem::take(&mut dirty.stands).into_iter().collect();
        while let Some(session) = next.pop() {
            if reached.insert(session) {
                next.extend(self.dependents(session));
            }
        }
        let mut order = Vec::with_capacity(reached.len());
        for session in reached {
            dirty.around.insert(session);
            if let Some(((at, _), start)) = self.session_starts.get(&session) {
                dirty.firsts.insert(start.agent);
                order.push((*at, session));
            }
        }
        order.sort_unstable();
        for (at, session) in order {
            let Some(agent) = self.standing(session) else {
                continue;
            };
            let now = (at, agent);
            let before = self.stands.insert(session, now);
            if before == Some(now) {
                continue;
            }
            if let Some((was_at, was)) = before {
                drop_from(&mut self.of_agent, was, &(was_at, session));
                dirty.agents.insert(was);
            }
            self.of_agent
                .entry(agent)
                .or_default()
                .insert((at, session));
            dirty.agents.insert(agent);
        }
    }

    /// The sessions whose agent rests on the agent of a session: those that continue it, and where
    /// it is the first session of the agent that its start names, the other sessions of that agent.
    fn dependents(&self, session: SessionId) -> Vec<SessionId> {
        let mut dependents: Vec<SessionId> = self
            .joined_by
            .get(&session)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        if let Some((_, start)) = self.session_starts.get(&session)
            && let Some(own) = self.own.get(&start.agent)
            && own.first().is_some_and(|(_, first)| *first == session)
        {
            dependents.extend(
                own.iter()
                    .map(|(_, other)| *other)
                    .filter(|other| *other != session),
            );
        }
        dependents
    }

    /// The agent that a session stands under, from what the sessions before it stand under: the
    /// agent of the session that it continues, or the agent that its start names, as the first
    /// session of that agent stands. `None` where the tree holds no start of the session.
    fn standing(&self, session: SessionId) -> Option<AgentId> {
        if let Some(join) = self.joins.get(&session)
            && let Some((_, agent)) = self.stands.get(join)
        {
            return Some(*agent);
        }
        let (_, start) = self.session_starts.get(&session)?;
        if let Some(kept) = self.kept.get(&session) {
            return Some(kept.agent);
        }
        let first = self
            .own
            .get(&start.agent)
            .and_then(BTreeSet::first)
            .map(|(_, first)| *first);
        Some(match first {
            Some(first) if first != session => self
                .stands
                .get(&first)
                .map_or(start.agent, |(_, agent)| *agent),
            _ => start.agent,
        })
    }

    /// Finds again whether an agent is absorbed: where its first session stands under another
    /// agent. Its records, those of both agents that absorb it before and now, and those of its
    /// children, which name it as their parent, are marked to be made again.
    fn absorb_again(&mut self, agent: AgentId, dirty: &mut Dirty) {
        let into = self
            .own
            .get(&agent)
            .and_then(BTreeSet::first)
            .and_then(|(_, first)| self.stands.get(first))
            .map(|(_, stands)| *stands)
            .filter(|stands| *stands != agent);
        let before = self.absorbed.get(&agent).copied();
        if into == before {
            return;
        }
        if let Some(before) = before {
            drop_from(&mut self.absorbed_into, before, &agent);
        }
        match into {
            Some(into) => {
                self.absorbed.insert(agent, into);
                self.absorbed_into.entry(into).or_default().insert(agent);
            }
            None => {
                self.absorbed.remove(&agent);
            }
        }
        dirty.agents.insert(agent);
        dirty.agents.extend(before);
        dirty.agents.extend(into);
        dirty
            .agents
            .extend(self.children.get(&agent).into_iter().flatten().copied());
    }

    /// Finds again whether the run that Hive opened around a session is absorbed, and marks the
    /// runs and the agents whose run that changes.
    fn absorb_run_again(&mut self, session: SessionId, dirty: &mut Dirty) {
        let around = RunId::derived(session);
        let into = self.absorbs(session);
        let before = self.absorbed_runs.get(&around).copied();
        if into == before {
            return;
        }
        if let Some(before) = before {
            drop_from(&mut self.absorbed_from, before, &around);
        }
        match into {
            Some(into) => {
                self.absorbed_runs.insert(around, into);
                self.absorbed_from.entry(into).or_default().insert(around);
            }
            None => {
                self.absorbed_runs.remove(&around);
            }
        }
        // A run that is absorbed gives no address, and one that stands again gives every address
        // by the full pass; so what the run kept holds no more either way.
        self.numbers.keep(around, None);
        for run in self.through(around) {
            dirty.runs.insert(run);
            dirty
                .agents
                .extend(self.named_in.get(&run).into_iter().flatten().copied());
        }
        dirty.runs.extend(before);
        dirty.runs.extend(into);
    }

    /// The run that absorbs the run Hive opened around a session: where the session is the first
    /// of the agent that its start names and continues another, the run that the start of the
    /// agent it stands under names.
    fn absorbs(&self, session: SessionId) -> Option<RunId> {
        let (_, start) = self.session_starts.get(&session)?;
        let (_, first) = self.own.get(&start.agent)?.first()?;
        if *first != session || !self.joins.contains_key(&session) {
            return None;
        }
        let (_, agent) = self.stands.get(&session)?;
        if *agent == start.agent {
            return None;
        }
        let (_, fields) = self.agent_starts.get(agent)?;
        let around = RunId::derived(session);
        (fields.run != around).then_some(fields.run)
    }

    /// Makes the record of an agent again from its facts, unless it is absorbed, and moves it to
    /// the run that its record names. Its runs before and now are marked to be made again, since
    /// the sessions of the agent may take back their ends. The record keeps its address where its
    /// run kept its numbering and the agent stays in the run with the start that the address was
    /// given for; otherwise [`Tree::address`] gives it ([`numbers`]).
    fn make_agent(&mut self, id: AgentId, runs: &mut BTreeSet<RunId>) {
        let mut record = if self.absorbed.contains_key(&id) {
            None
        } else {
            self.agent_record(id)
        };
        let before = self.agents.get(&id).map(|node| node.agent.run);
        let after = record.as_ref().map(|node| node.agent.run);
        let start = self
            .agent_starts
            .get(&id)
            .map(|((at, _), fields)| (*at, &fields.name));
        let kept = self.numbers.moved(id, (before, after), start);
        if let (Some(node), Some(address)) = (record.as_mut(), kept)
            && let Some(agent) = renamed(&node.agent, address)
        {
            node.agent = agent;
        }
        match record {
            Some(node) => self.agents.insert(id, node),
            None => self.agents.remove(&id),
        };
        if before != after {
            if let Some(before) = before {
                drop_from(&mut self.of_run, before, &id);
            }
            if let Some(after) = after {
                self.of_run.entry(after).or_default().insert(id);
            }
        }
        runs.extend(before);
        runs.extend(after);
    }

    /// The record of an agent: as its start says it, in the run that its run stands as, under the
    /// agent that its parent stands as, with its standing end. Where that breaks a rule of an
    /// agent, as a parent absorbed into the agent itself does, the parent is the one that its start
    /// names, which no run lists, so the agent stands among the roots of its run ([`Tree::agents`]).
    /// The run is the one that its run stands as in every case, so that a run lists the agent.
    fn agent_record(&self, id: AgentId) -> Option<AgentNode> {
        let ((at, _), fields) = self.agent_starts.get(&id)?;
        let as_started = AgentFields {
            run: self.run_as(fields.run),
            end: self.agent_end(id),
            ..fields.clone()
        };
        let shown = AgentFields {
            parent: fields.parent.map(|parent| self.joined(parent)),
            ..as_started.clone()
        };
        let agent = Agent::new(shown).or_else(|_| Agent::new(as_started)).ok()?;
        Some(AgentNode {
            agent,
            said_at: *at,
        })
    }

    /// The end of an agent that stands: the later of its own end and those of the agents absorbed
    /// into it, unless a session of it went on or started after that end. Where none stands, the
    /// root agent of a run that Hive opened ends with the close of its run that stands: `closed`,
    /// at the last end that stands of its own sessions.
    fn agent_end(&self, agent: AgentId) -> Option<AgentEnd> {
        self.own_end(agent).or_else(|| self.closed_with_run(agent))
    }

    /// The end of an agent that its own `agent.finished` and those of the agents absorbed into it
    /// give, as [`Tree::agent_end`] reads them.
    fn own_end(&self, agent: AgentId) -> Option<AgentEnd> {
        let absorbed = self
            .absorbed_into
            .get(&agent)
            .into_iter()
            .flatten()
            .inspect(|_| visited(1))
            .copied();
        let ((at, _), end) = core::iter::once(agent)
            .chain(absorbed)
            .filter_map(|agent| self.agent_ends.get(&agent))
            .max_by_key(|(said, _)| *said)?;
        self.live(agent)
            .is_none_or(|live| live <= *at)
            .then(|| end.clone())
    }

    /// The end of the root agent of a run that Hive opened, while the close of the run stands:
    /// `closed`, at the last end that stands of the sessions of the agent. `None` for every
    /// other agent, and while the run holds no close that stands.
    fn closed_with_run(&self, agent: AgentId) -> Option<AgentEnd> {
        let (_, fields) = self.agent_starts.get(&agent)?;
        let run = self.run_as(fields.run);
        if self.closing_root(run) != Some(agent) {
            return None;
        }
        let closed = self.run_end(run)?;
        if closed.outcome != RunOutcome::Closed {
            return None;
        }
        let ends: Option<Vec<Timestamp>> = self
            .of_agent
            .get(&agent)?
            .iter()
            .inspect(|_| visited(1))
            .map(|(_, session)| self.session_end(*session).map(|end| end.at))
            .chain(self.folded.get(&agent).map(|left| Some(left.end)))
            .collect();
        Some(AgentEnd {
            at: ends?.into_iter().max()?,
            outcome: AgentOutcome::Closed,
        })
    }

    /// The last time that a session of an agent showed life: the latest of their starts and of the
    /// times that they last went on.
    fn live(&self, agent: AgentId) -> Option<Timestamp> {
        self.of_agent
            .get(&agent)
            .into_iter()
            .flatten()
            .inspect(|_| visited(1))
            .map(|(at, session)| (self.last_on(*session)).map_or(*at, |went_on| (*at).max(went_on)))
            .chain(self.folded.get(&agent).map(|left| left.live))
            .max()
    }

    /// The end of a session that stands, as [`Tree::standing_end`] gives it.
    fn session_end(&self, session: SessionId) -> Option<SessionEnd> {
        self.standing_end(session).map(|(_, end)| end)
    }

    /// The end of a session that stands, with the point of its event: the later end that says how
    /// it ended, or where that is taken back or there is none, the later end `lost`; an end stands
    /// where the session went on at no later time and was not resumed at its time or later.
    fn standing_end(&self, session: SessionId) -> Option<(Said, SessionEnd)> {
        let went_on = self.last_on(session);
        let resumed = self.resumed.get(&session);
        [Sort::Known, Sort::Lost]
            .into_iter()
            .filter_map(|sort| self.session_ends.get(&(session, sort)))
            .find(|((at, _), _)| {
                went_on.is_none_or(|went_on| went_on <= *at)
                    && resumed.is_none_or(|resumed| resumed < at)
            })
            .map(|(said, held)| (*said, held.end.clone()))
    }

    /// Makes the records of the sessions that stand under an agent again from their facts: a later
    /// start before them moves each one generation on.
    fn make_sessions(&mut self, agent: AgentId) {
        let records: Vec<(SessionId, Option<Session>)> = self
            .of_agent
            .get(&agent)
            .into_iter()
            .flatten()
            .inspect(|_| visited(1))
            .scan(0, |place, (_, id)| {
                let generation = self.generation(agent, *id, *place);
                *place += usize::from(!self.came_back(*id));
                Some((*id, generation))
            })
            .map(|(id, generation)| (id, self.session_record(id, agent, generation)))
            .collect();
        for (id, record) in records {
            match record {
                Some(session) => self.sessions.insert(id, session),
                None => self.sessions.remove(&id),
            };
        }
    }

    /// Makes the record of one session that stands under an agent again, at its place among the
    /// sessions of the agent.
    fn make_record(&mut self, session: SessionId, agent: AgentId) {
        let Some(of) = self.of_agent.get(&agent) else {
            return;
        };
        let mut place = 0;
        let mut found = false;
        for (_, id) in of.iter().inspect(|_| visited(1)) {
            if *id == session {
                found = true;
                break;
            }
            place += usize::from(!self.came_back(*id));
        }
        if !found {
            return;
        }
        let generation = self.generation(agent, session, place);
        match self.session_record(session, agent, generation) {
            Some(record) => self.sessions.insert(session, record),
            None => self.sessions.remove(&session),
        };
    }

    /// The generation of a session that stands under an agent, at its place among the sessions of
    /// the agent that memory holds but those that came back as parts: a part that came back keeps
    /// the generation that it folded with, the first session stands first, and every other stands
    /// after the sessions of the agent that folded as parts ([`fold`]).
    fn generation(&self, agent: AgentId, session: SessionId, place: usize) -> Option<u32> {
        if let Some(generation) = self.kept.get(&session).and_then(|kept| kept.generation) {
            return Some(generation);
        }
        let place = u32::try_from(place).ok()?;
        let folded = match place {
            0 => 0,
            _ => self.folded.get(&agent).map_or(0, |left| left.count),
        };
        place.checked_add(1)?.checked_add(folded)
    }

    /// Whether a session that memory holds is a part that folded and came back, with the
    /// generation that it folded with.
    fn came_back(&self, session: SessionId) -> bool {
        self.kept
            .get(&session)
            .is_some_and(|kept| kept.generation.is_some())
    }

    /// The record of a session with its generation among the sessions of the agent it stands
    /// under.
    fn session_record(
        &self,
        id: SessionId,
        agent: AgentId,
        generation: Option<u32>,
    ) -> Option<Session> {
        let ((at, _), start) = self.session_starts.get(&id)?;
        let generation = generation.and_then(Generation::new)?;
        let first = generation == Generation::FIRST;
        // A first generation has no rotation that started it.
        let rotation = self
            .launched
            .get(&id)
            .and_then(|(_, launched)| launched.rotation)
            .filter(|_| !first);
        let (_, placement) = self.placements_as(id, start, first).pop()?;
        Session::new(SessionFields {
            id,
            agent,
            generation,
            rotation,
            placement,
            harness_id: start.harness_id.clone(),
            started_at: *at,
            end: self.session_end(id),
        })
        .ok()
    }

    /// The placements of a session, as [`Tree::placements`] gives them, for a session that is a
    /// first generation or not: a decision for another agent than the one that the start names is
    /// left out. The agent of the start counts, and not the one that the session stands under once
    /// a lineage joined it, as the contract of the kind says it (`hive_core::event::placement`), so
    /// what a join or a fold changes takes no decision away.
    fn placements_as(
        &self,
        session: SessionId,
        start: &SessionStart,
        first: bool,
    ) -> Vec<(Option<Said>, Placement)> {
        let mut placements = vec![(None, self.in_place(self.observed(session, start)))];
        for (said, placed) in self.placed.get(&session).into_iter().flatten() {
            if placed.decided_for.is_some_and(|agent| agent != start.agent) {
                continue;
            }
            let placement = self.filled(session, &placed.placement);
            if first && placement.reason().is_some_and(Reason::keeps_any) {
                continue;
            }
            placements.push((Some(*said), self.in_place(placement)));
        }
        placements
    }

    /// The placement observed at the start of a session: the harness, the node and the workspace
    /// of its start, and the model, the effort and the account of the first report that states
    /// each.
    fn observed(&self, session: SessionId, start: &SessionStart) -> Placement {
        let reports = || {
            self.reports
                .get(&session)
                .into_iter()
                .flat_map(BTreeMap::values)
        };
        let model = reports().find_map(|ReportOn::Started { model, .. }| model.clone());
        let effort = reports().find_map(|ReportOn::Started { effort, .. }| effort.clone());
        let account = reports().find_map(|ReportOn::Started { account, .. }| account.clone());
        Placement::new(PlacementFields::Observed {
            harness: start.harness.clone(),
            node: start.placement.node(),
            workspace: start.placement.workspace(),
            model,
            effort,
            account,
        })
        .unwrap_or_else(|_| start.placement.clone())
    }

    /// A placement with the account of the first report on the start that states one, where the
    /// placement is chosen, names no account, and names the source `parent` or `kept` for it.
    fn filled(&self, session: SessionId, placement: &Placement) -> Placement {
        let PlacementFields::Chosen {
            account: None,
            reason,
            ..
        } = &**placement
        else {
            return placement.clone();
        };
        if !matches!(
            reason.account,
            Some(AccountSource::Parent {} | AccountSource::Kept {})
        ) {
            return placement.clone();
        }
        let Some(reported) = self
            .reports
            .get(&session)
            .into_iter()
            .flat_map(BTreeMap::values)
            .find_map(|ReportOn::Started { account, .. }| account.clone())
        else {
            return placement.clone();
        };
        let mut fields = placement.clone().into_fields();
        if let PlacementFields::Chosen { account, .. } = &mut fields {
            *account = Some(reported);
        }
        Placement::new(fields).unwrap_or_else(|_| placement.clone())
    }

    /// A placement as the tree shows it: in the workspace that shows the place of the workspace
    /// that it names ([`places`]), where a record places that one, so that one place shows as one
    /// workspace. Two placements that name one workspace show one workspace.
    fn in_place(&self, placement: Placement) -> Placement {
        let named = placement.workspace();
        let Some(shown) = self
            .places
            .place(named)
            .map(|place| place.workspace)
            .filter(|shown| *shown != named)
        else {
            return placement;
        };
        let mut fields = placement.clone().into_fields();
        match &mut fields {
            PlacementFields::Chosen { workspace, .. }
            | PlacementFields::Observed { workspace, .. } => *workspace = shown,
        }
        Placement::new(fields).unwrap_or(placement)
    }

    /// Makes the record of a run again from its facts, where it stands as itself.
    fn make_run(&mut self, run: RunId) {
        let record = if self.run_as(run) == run {
            self.run_record(run)
        } else {
            None
        };
        match record {
            Some(record) => self.shown.insert(run, record),
            None => self.shown.remove(&run),
        };
    }

    /// The record of a run: as its start says it, from the start of the session that Hive opened
    /// it around where that is earlier, with its standing end.
    fn run_record(&self, run: RunId) -> Option<Run> {
        let (_, start) = self.runs.get(&run)?;
        let opened_at = self
            .opened
            .get(&run)
            .and_then(|session| self.session_starts.get(session))
            .map(|((at, _), _)| *at);
        let mut fields = start.clone().into_fields();
        fields.started_at = opened_at.map_or(fields.started_at, |at| at.min(fields.started_at));
        fields.end = self.run_end(run);
        Run::new(fields).ok().or_else(|| Some(start.clone()))
    }

    /// The end of a run that stands: the latest, by its point, of the ends of the run and of the
    /// runs absorbed into it that stand. An end of a run that Hive opened around a session started
    /// by hand stands where no session of an agent of the run that no template started went on or
    /// started after it, and an end of a run that Hive made stands whatever goes on after it. A
    /// close of a run that Hive opened around a session started by hand, or that a launch opened by
    /// itself, stands only where no such session went on after it ([`Tree::taken_back`]) and it
    /// also follows the last end of the run's sessions that stands now: at the time of
    /// [`Tree::closes_at`]. So such a close gives way where a later event takes back the end that
    /// it followed, whatever the time of that event, where another end stands in place of that
    /// end, and where an end of another outcome stands, such as a stop ([`Tree::quiet`]).
    ///
    /// A run whose ends the log does not hold, nor those of a run absorbed into it, has none, and
    /// nothing of its sessions is read for it: so a start in a run that has not ended costs its
    /// record no walk of the run.
    fn run_end(&self, run: RunId) -> Option<RunEnd> {
        if !self
            .through(run)
            .iter()
            .any(|named| self.run_ends.contains_key(named))
        {
            return None;
        }
        self.ends_that_stand(run, self.closes_at(run))
            .max_by_key(|(said, _)| **said)
            .map(|(_, end)| end.clone())
    }

    /// The ends of a run and of the runs absorbed into it that stand, as [`Tree::run_end`] reads
    /// them, a close of a run that Hive opened, or that a launch opened by itself, standing only at
    /// `closes`. The last sign of life of the run ([`Tree::live_in`]) is read where an end of a run
    /// that Hive opened, or such a close, asks for it, and once: every other end of a run that Hive
    /// made reads no session.
    fn ends_that_stand(
        &self,
        run: RunId,
        closes: Option<Timestamp>,
    ) -> impl Iterator<Item = (&Said, &RunEnd)> + '_ {
        let live = core::cell::OnceCell::new();
        self.through(run)
            .into_iter()
            .filter_map(|named| self.run_ends.get(&named).map(|ends| (named, ends)))
            .flat_map(|(named, ends)| ends.iter().map(move |(said, end)| (named, said, end)))
            .filter(move |(named, (at, _), end)| {
                let taken_back = self.taken_back(*named, end.outcome);
                let follows =
                    end.outcome != RunOutcome::Closed || !taken_back || closes == Some(*at);
                follows
                    && (!taken_back
                        || live
                            .get_or_init(|| self.live_in(run))
                            .is_none_or(|live| live <= *at))
            })
            .map(|(_, said, end)| (said, end))
    }

    /// Whether an end of a run is taken back by a session of it that goes on after it: every end of
    /// a run that Hive opened around a session started by hand, and the close alone of a run that a
    /// launch opened by itself, whose other ends somebody said of it. A plan that comes to such a run
    /// later changes nothing of that: a close that was taken back stands no more.
    fn taken_back(&self, run: RunId, outcome: RunOutcome) -> bool {
        self.opened.contains_key(&run)
            || (outcome == RunOutcome::Closed && self.launched_alone(run).is_some())
    }

    /// Whether a run holds an end that stands of another outcome than the close, such as a stop.
    /// It reads no close, so [`Tree::quiet`] can read it and the close can read that.
    fn ended_otherwise(&self, run: RunId) -> bool {
        self.ends_that_stand(run, None)
            .any(|(_, end)| end.outcome != RunOutcome::Closed)
    }

    /// The time at which a run that Hive opened around a session started by hand closes, by the
    /// ends that stand now: the `closes_at` of [`Tree::quiet`], so that the close that the ingest
    /// writes and the time that a view shows are one computation.
    fn closes_at(&self, run: RunId) -> Option<Timestamp> {
        self.quiet(run).map(|quiet| quiet.closes_at)
    }

    /// The root agent of a run that Hive opened around a session started by hand: the agent that
    /// the session of the run's id (`RunId::derived`) stands under, where that agent is a root of
    /// the run, absorbed into no other, and the session is its first. `None` for every other run.
    fn opened_root(&self, run: RunId) -> Option<AgentId> {
        self.root_of(run, *self.opened.get(&run)?)
    }

    /// The agent that a session stands under, where it is a root of the run that no template
    /// started, absorbed into no other, and the session is its first.
    fn root_of(&self, run: RunId, first: SessionId) -> Option<AgentId> {
        let (_, root) = self.stands.get(&first)?;
        let (_, fields) = self.agent_starts.get(root)?;
        let is_root = !self.absorbed.contains_key(root)
            && fields.parent.is_none()
            && fields.template.is_none()
            && self.run_as(fields.run) == run;
        let sessions = self.of_agent.get(root)?;
        (is_root && sessions.first().map(|(_, session)| *session) == Some(first)).then_some(*root)
    }

    /// The root agent of a run that a launch opened by itself and that has no plan, so that nobody
    /// says what became of a goal of it ([`Tree::launched_alone`]).
    fn launch_root(&self, run: RunId) -> Option<AgentId> {
        self.launched_alone(run)
            .filter(|_| !self.planned.contains_key(&run))
    }

    /// The root agent of a run that a person's launch opened for one agent, whether or not the run
    /// got a plan since: the agent of the first session that Hive launched in the run to continue no
    /// other, where that agent is a root of the run, absorbed into no other, and the session is its
    /// first. `None` for every other run: one that Hive opened around a session started by hand, one
    /// of another shape, and one that a schedule, a loop, a step or another run opened.
    fn launched_alone(&self, run: RunId) -> Option<AgentId> {
        let (_, first) = self.begun.get(&run)?.first()?;
        let (_, start) = self.runs.get(&run)?;
        let alone = start.trigger == Trigger::Person
            && start.shape == Some(Shape::OneAgent {})
            && start.parent.is_none()
            && start.step.is_none()
            && start.r#loop.is_none();
        if !alone || self.opened.contains_key(&run) {
            return None;
        }
        self.root_of(run, *first)
    }

    /// The root agent of a run that closes an hour after the last end of its sessions
    /// ([`Tree::quiet`]): one that Hive opened around a session started by hand, or one that a
    /// launch opened by itself.
    fn closing_root(&self, run: RunId) -> Option<AgentId> {
        self.opened_root(run).or_else(|| self.launch_root(run))
    }

    /// The last time that a session of an agent of a run, of an agent that no template started,
    /// showed life ([`Tree::live`]).
    fn live_in(&self, run: RunId) -> Option<Timestamp> {
        self.of_run
            .get(&run)
            .into_iter()
            .flatten()
            .inspect(|_| visited(1))
            .filter(|agent| {
                self.agent_starts
                    .get(agent)
                    .is_none_or(|(_, fields)| fields.template.is_none())
            })
            .filter_map(|agent| self.live(*agent))
            .max()
    }
}

// The entries that the tree visits as it takes an event, counted for the tests alone, which hold
// what an event costs: every entry of a walk of a whole map of the tree ([`Map`]), and every
// entry of the walks over what an event rests on, the absorbed runs and agents, the agents of a
// run, the sessions of an agent and of a place, and the numbers of the addresses.
#[cfg(test)]
thread_local! {
    static VISITED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// Counts entries of the maps of the tree visited, for the tests.
#[cfg(test)]
fn visited(count: u64) {
    VISITED.with(|visited| visited.set(visited.get() + count));
}

/// Counts nothing outside the tests.
#[cfg(not(test))]
fn visited(_count: u64) {}

/// The record of an agent under an address: `None` where it holds that address already, or where
/// the address would break a rule of an agent.
fn renamed(agent: &Agent, address: AgentName) -> Option<Agent> {
    if agent.name == address {
        return None;
    }
    let fields = AgentFields {
        name: address,
        ..agent.clone().into_fields()
    };
    Agent::new(fields).ok()
}

/// A map of the facts or the records of the tree: a [`BTreeMap`] whose walks over its entries the
/// tests count ([`visited`]), so that a walk of a whole map as the tree takes an event shows in the
/// test of the cost, wherever it is written. A lookup is not counted.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Map<K, V>(BTreeMap<K, V>);

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K, V> core::ops::Deref for Map<K, V> {
    type Target = BTreeMap<K, V>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K, V> core::ops::DerefMut for Map<K, V> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K, V> Map<K, V> {
    /// Every entry, each counted. The taking of an event walks no whole map, so nothing but a test
    /// calls it: it stands so that a walk written as `iter` is counted and does not pass by it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the taking of an event walks no whole map")
    )]
    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.0.iter().inspect(|_| visited(1))
    }

    /// Every key, each counted.
    fn keys(&self) -> impl Iterator<Item = &K> {
        self.0.keys().inspect(|_| visited(1))
    }

    /// Every value, each counted.
    fn values(&self) -> impl Iterator<Item = &V> {
        self.0.values().inspect(|_| visited(1))
    }
}

impl<'a, K, V> IntoIterator for &'a Map<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter =
        core::iter::Inspect<std::collections::btree_map::Iter<'a, K, V>, fn(&(&'a K, &'a V))>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().inspect(|_| visited(1))
    }
}

/// Whether an event says that its session went on: a resume of it, from any source, or an event
/// of it of a kind that this build reads, from a source other than `hive`, that is no report, no
/// start, no end and no reading of its status. A reading says how the session stood and nothing
/// that it did, and a harness may send one a moment after the end (`docs/concepts/session.md`).
fn goes_on(event: &Event) -> bool {
    match &event.data {
        Data::SessionResumed(_) => true,
        Data::SessionStarted(_)
        | Data::SessionEnded(_)
        | Data::SessionStatusRead(_)
        | Data::AgentFinished(_)
        | Data::RunEnded(_) => false,
        data => event.source != Source::Hive && data.keying() != Keying::Report,
    }
}

/// Whether an event of which the content is lost may have said that its session went on: as
/// [`goes_on`] says of an event that reads, by its kind and its source where they are still known.
/// Where the kind alone is, one that Hive alone writes says that it did not, and of one that a
/// harness writes too, such as `task.updated`, nothing says who wrote it, so it may have. Of a kind
/// that this build does not know, the whole event would say nothing either.
fn may_go_on(unread: &Unread) -> bool {
    let says_otherwise = |kind: &str| {
        [
            session::Started::NAME,
            session::Ended::NAME,
            session::StatusRead::NAME,
            agent::Finished::NAME,
            run::Ended::NAME,
        ]
        .contains(&kind)
            || REPORTS.contains(&kind)
            || OF_HIVE_ALONE.contains(&kind)
            || !Data::KINDS.contains(&kind)
    };
    match unread.kind().map(KindName::as_str) {
        // Hive writes the resumes itself, so its name alone says nothing.
        None | Some(session::Resumed::NAME) => true,
        Some(kind) if says_otherwise(kind) => false,
        Some(_) => unread.source() != Some(&Source::Hive),
    }
}

/// The kinds that are a report of a source on another event.
const REPORTS: [&str; 6] = [
    model_request::Reported::NAME,
    permission::Reported::NAME,
    session::Reported::NAME,
    session::Given::NAME,
    tool::Reported::NAME,
    turn::Reported::NAME,
];

/// The kinds that Hive alone writes, by their stored names: no session goes on by one.
const OF_HIVE_ALONE: [&str; 68] = [
    "session.instructed",
    "session.launched",
    "placement.decided",
    "schedule.fired",
    "workflow.step_started",
    "route.checked",
    "secret.used",
    "secret.denied",
    "secret.caught",
    "secret.exposed",
    "rule.decided",
    "secret.stored",
    "secret.rotated",
    "secret.scoped",
    "secret.removed",
    "needs_you.answered",
    "needs_you.expired",
    "needs_you.withdrawn",
    "needs_you.deferred",
    "task.check_failed",
    "plan.matched",
    "plan.checked",
    "plan.question_asked",
    "plan.question_answered",
    "plan.approved",
    "plan.rejected",
    "analysis.finding_recorded",
    "analysis.proposal_made",
    "analysis.proposal_decided",
    "loop.iteration",
    "workflow.step_finished",
    "template.ran",
    "agent.message_sent",
    "artifact.produced",
    "workspace.recorded",
    "import.progressed",
    "timer.set",
    "timer.fired",
    "timer.cancelled",
    "session.prompted",
    "session.interrupted",
    "run.defined",
    "session.met",
    "session.handed_off",
    "budget.set",
    "budget.reached",
    "budget.refused",
    "needs_you.rules_confirmed",
    "needs_you.rules_lapsed",
    "steer.switched",
    "secret.passed",
    "secret.allowed",
    "task.retitled",
    "task.item_unchecked",
    "template.confirmed",
    "secret.searched",
    "secret.allowance_ended",
    "secret.file_allowed",
    "log.loss_accepted",
    "run.bounded",
    "run.paused",
    "run.resumed",
    "run.stopping",
    "agent.worker_allowed",
    "agent.worker_messaged",
    "agent.worker_refused",
    "agent.review_started",
    "agent.review_finished",
];

/// Where a source stands in the order of sources of the store (`contract::held`): the six sources
/// that this build names, in their order, then any other by its name.
fn source_rank(source: &Source) -> (u8, String) {
    match source {
        Source::Hive => (0, String::new()),
        Source::LaunchStream => (1, String::new()),
        Source::Hook => (2, String::new()),
        Source::Telemetry => (3, String::new()),
        Source::StatusLine => (4, String::new()),
        Source::TranscriptImport => (5, String::new()),
        Source::Other(name) => (6, name.as_str().to_owned()),
    }
}

/// What the start of an agent says of it, where it breaks no rule of an agent.
fn started_as(event: &Event, data: &agent::Started) -> Option<AgentFields> {
    let fields = AgentFields {
        id: event.agent?,
        run: event.run?,
        parent: data.parent,
        step: data.step.clone(),
        template: data.template.clone(),
        name: data.name.clone(),
        role: data.role.clone(),
        hosting: data.hosting,
        end: None,
    };
    Agent::new(fields.clone()).ok().map(|_| fields)
}

/// What the end of an agent says of it.
fn finished_as(event: &Event, data: &agent::Finished) -> AgentEnd {
    AgentEnd {
        at: event.at,
        outcome: data.outcome,
    }
}

/// What the start of a session says of it, or a meeting of it where `met`.
fn opened_as(
    event: &Event,
    data: &session::Started,
    met: bool,
) -> Option<(SessionId, SessionStart)> {
    let placement = Placement::new(PlacementFields::Observed {
        harness: data.harness.clone(),
        node: event.node,
        workspace: data.workspace,
        model: None,
        effort: None,
        account: None,
    });
    let start = SessionStart {
        agent: event.agent?,
        harness: data.harness.clone(),
        harness_id: data.harness_id.clone(),
        placement: placement.ok()?,
        met,
    };
    Some((event.session?, start))
}

/// What the end of a session says of it, and its sort.
fn ended_as(event: &Event, data: &session::Ended) -> (Sort, SessionEnd) {
    let sort = match data.cause {
        EndCause::Lost {} => Sort::Lost,
        _ => Sort::Known,
    };
    let end = SessionEnd {
        at: event.at,
        cause: data.cause,
    };
    (sort, end)
}

/// Keeps the earlier event of a fact, of the one held and the one given, and says whether the
/// given one stands now.
fn keep<K: Ord, T>(facts: &mut BTreeMap<K, (Said, T)>, key: K, said: Said, fact: T) -> bool {
    let held = facts.get(&key).is_some_and(|(held, _)| *held <= said);
    if !held {
        facts.insert(key, (said, fact));
    }
    !held
}

/// Takes an item out of the set under a key, and the key out of the map where its set is empty.
fn drop_from<K: Ord, T: Ord>(sets: &mut BTreeMap<K, BTreeSet<T>>, key: K, item: &T) {
    if let Some(set) = sets.get_mut(&key) {
        set.remove(item);
        if set.is_empty() {
            sets.remove(&key);
        }
    }
}

impl Projection for Tree {
    fn name(&self) -> &'static str {
        "tree"
    }

    fn version(&self) -> u32 {
        9
    }

    fn reads(&self) -> Reads {
        // Every kind: an event of a session that goes on after its end takes the end back.
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        self.names_together(&stored.event);
        let event = match &stored.event {
            ReadEvent::Read(event) => event,
            ReadEvent::Unread(unread) => {
                if stands_for_a_row(&stored.text) {
                    self.take_lost(unread, stored.position.change().get());
                }
                return;
            }
        };
        let said = (event.at, stored.event.id());
        let mut dirty = Dirty::default();
        self.take_going_on(event, said.1, &mut dirty);
        if let Some((session, mark)) = event.session.zip(Mark::of(event)) {
            let last = self.last.entry(session).or_default();
            last.take(mark, event.at, event.id);
        }
        match &event.data {
            Data::SessionStarted(data) => self.names_harness(&data.harness, said.1),
            Data::SessionMet(data) => self.names_harness(&data.harness, said.1),
            _ => {}
        }
        match &event.data {
            Data::RunStarted(data) => self.run_started(said, event, data, &mut dirty),
            Data::AgentStarted(data) => self.agent_started(said, event, data, &mut dirty),
            Data::AgentFinished(data) => {
                if let Some(agent) = event.agent {
                    self.names_end(agent, event.run);
                    let end = finished_as(event, data);
                    if self.agent_ends.take(agent, said, end) {
                        dirty.agents.insert(self.joined(agent));
                    }
                }
            }
            Data::SessionStarted(data) => self.session_started(said, event, data, &mut dirty),
            Data::SessionMet(data) => self.session_met(said, event, data, &mut dirty),
            Data::SessionEnded(data) => {
                if let Some(session) = event.session {
                    let (sort, end) = ended_as(event, data);
                    let change = stored.position.change().get();
                    let end = HeldEnd { end, change };
                    if self.session_ends.take((session, sort), said, end) {
                        self.touch(session, &mut dirty);
                    }
                }
            }
            Data::RunEnded(data) => self.run_ended(said, event, data, &mut dirty),
            Data::SessionLaunched(data) => self.session_launched(said, event, data, &mut dirty),
            Data::SessionReported(data) => self.session_reported(said, event, data, &mut dirty),
            Data::SessionResumed(data) => self.session_resumed(said, event, data, &mut dirty),
            Data::PlacementDecided(data) => self.placement_decided(said, event, data, &mut dirty),
            Data::WorkspaceRecorded(data) => self.workspace_recorded(said, event, data, &mut dirty),
            Data::PlanMatched(_)
            | Data::PlanChecked(_)
            | Data::PlanQuestionAsked(_)
            | Data::PlanQuestionAnswered(_)
            | Data::PlanApproved(_)
            | Data::PlanRejected(_) => self.has_plan(event.run, &mut dirty),
            _ => {}
        }
        self.settle(dirty);
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::placement::{Chosen, Level};
    use hive_core::event::{
        EventFields, EventId, EventKey, KindName, ReportKey, Source, plan, tool, turn,
    };
    use hive_core::id::{
        AccountId, NodeId, PersonId, ProjectId, RANDOM_BYTES, TurnId, WorkspaceId,
    };
    use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
    use hive_core::place::{Folder, System};
    use hive_core::placement::{AccountRef, DialSetting, Tier, TierSource};
    use hive_core::spine::{AgentOutcome, EndCause, RotationCause, RunOutcome, TurnEndCause};
    use hive_core::time::Duration;

    use super::*;
    use crate::contract::suite::check_order_of_arrival;
    use crate::contract::{MemoryStore, Position, Store, StoreId, Writer, catch_up};

    mod fold;
    mod gone_on;
    mod kept;
    mod lost;
    mod waits;

    /// Where the order of the tree is made.
    const ORDER: &str = "Tree::agents in crates/hive-store/src/projections/tree/mod.rs";

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    /// Ten bytes for a made id: a byte for the type, and the number of the thing.
    fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1] = number;
        random
    }

    /// Random bits of a made id of the tests, of a kind and a number that may pass 255.
    fn wide(of: u8, number: u32) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[1..5].copy_from_slice(&number.to_be_bytes());
        random
    }

    fn run_id(number: u8) -> RunId {
        RunId::new(time(0), random(1, number))
    }

    fn agent_id(number: u8) -> AgentId {
        AgentId::new(time(0), random(2, number))
    }

    fn session_id(number: u8) -> SessionId {
        SessionId::new(time(0), random(3, number))
    }

    /// A new store in memory with an id of its own.
    fn store() -> MemoryStore {
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    /// The texts of events of the kinds of the tree, as `hive-core` writes them.
    struct Log {
        node: NodeId,
        person: PersonId,
        project: ProjectId,
        harness: HarnessName,
        made: u32,
        /// The id of the last start of each session in the log, which a report names.
        starts: BTreeMap<SessionId, EventId>,
        texts: Vec<String>,
    }

    impl Log {
        fn new() -> Self {
            Self {
                node: NodeId::new(time(0), random(4, 1)),
                person: PersonId::new(time(0), random(5, 1)),
                project: ProjectId::new(time(0), random(6, 1)),
                harness: "claude-code".parse().expect("a name"),
                made: 0,
                starts: BTreeMap::new(),
                texts: Vec::new(),
            }
        }

        /// An event from Hive at a second after the start of the test, with a made id, or for the
        /// start of a session that states the id of its harness, from the hook under the id
        /// derived from its key.
        fn push(
            &mut self,
            second: u64,
            tree: (RunId, Option<AgentId>, Option<SessionId>),
            actor: Option<Actor>,
            data: Data,
        ) {
            self.push_from(Source::Hive, second, tree, actor, data);
        }

        /// An event as [`Log::push`] writes it, from the source given, in a turn of its own where
        /// its kind is the start of one. A report has the id derived from the start that it is
        /// about, the last start of its session in the log, and what a harness reports of a worker
        /// has the id derived from the harness's own id of it.
        fn push_from(
            &mut self,
            source: Source,
            second: u64,
            tree: (RunId, Option<AgentId>, Option<SessionId>),
            actor: Option<Actor>,
            data: Data,
        ) {
            self.made += 1;
            let at = time(second);
            let in_turn = matches!(
                data,
                Data::TurnStarted(_)
                    | Data::TurnEnded(_)
                    | Data::ToolCalled(_)
                    | Data::PermissionRequested(_)
            );
            let turn = in_turn.then(|| TurnId::new(at, wide(9, self.made)));
            let mut fields = EventFields {
                id: EventId::new(at, wide(7, self.made)),
                at,
                node: self.node,
                source,
                run: Some(tree.0),
                agent: tree.1,
                session: tree.2,
                turn,
                actor,
                data,
            };
            if let Data::SessionStarted(start) = &fields.data
                && let (Some(harness_id), Some(session)) = (&start.harness_id, fields.session)
            {
                fields.source = Source::Hook;
                fields.id = EventId::derived(&EventKey {
                    session,
                    kind: KindName::of::<session::Started>(),
                    harness_id: harness_id.clone(),
                });
            }
            if let (Data::AgentStarted(_) | Data::AgentFinished(_), Some(key)) =
                (&fields.data, fields.key())
            {
                fields.source = Source::Hook;
                fields.id = EventId::derived(&key);
            }
            if let Data::SessionReported(report) = &fields.data {
                fields.id = EventId::reported(&ReportKey {
                    about: report.about,
                    kind: KindName::of::<session::Reported>(),
                    source: fields.source.clone(),
                });
            }
            if let (Data::SessionStarted(_), Some(session)) = (&fields.data, fields.session) {
                self.starts.insert(session, fields.id);
            }
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        }

        /// The id of the last event of the log, as its text states it.
        fn last_id(&self) -> Uuid {
            let text = self.texts.last().expect("an event");
            let event: serde_json::Value = serde_json::from_str(text).expect("an event is JSON");
            event["id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("an event states its id")
        }

        fn run(&mut self, second: u64, run: RunId, name: &str) {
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
            let person = Actor::Person {
                person: self.person,
            };
            self.push(second, (run, None, None), Some(person), data.into());
        }

        fn agent(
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
            self.push(second, (run, Some(agent), None), None, data.into());
        }

        fn finished(&mut self, second: u64, (run, agent): (RunId, AgentId)) {
            let data = agent::Finished::of(AgentOutcome::Done, None);
            self.push(second, (run, Some(agent), None), None, data.into());
        }

        /// The start of a session that Hive named, with no id of its harness.
        fn session(&mut self, second: u64, (run, agent): (RunId, AgentId), session: SessionId) {
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: None,
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
        }

        /// The start of a session that its harness named, under the id derived from that name,
        /// with the node where `on_node` says so.
        fn named(
            &mut self,
            second: u64,
            (run, agent): (RunId, AgentId),
            harness_id: &str,
            on_node: bool,
        ) -> SessionId {
            let harness_id = ExternalId::from_reported(harness_id).expect("an id");
            let node = on_node.then_some(self.node);
            let session = SessionId::derived(&self.harness, node, &harness_id);
            let data = session::Started {
                harness: self.harness.clone(),
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                harness_id: Some(harness_id),
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
            session
        }

        fn ended(&mut self, second: u64, (run, agent): (RunId, AgentId), session: SessionId) {
            let data = session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
        }

        /// A session started by hand under the id that its harness gave it, in the run and under
        /// the root agent that the ingest opens around it, all three at one second.
        fn by_hand(&mut self, second: u64, harness_id: &str) -> Ids {
            let id = ExternalId::from_reported(harness_id).expect("an id");
            let session = SessionId::derived(&self.harness, None, &id);
            let (run, agent) = (RunId::derived(session), AgentId::derived(session));
            self.run(second, run, &format!("session-{harness_id}"));
            self.agent(second, (run, agent), None, "root", Hosting::OwnSession);
            self.named(second, (run, agent), harness_id, false);
            (run, agent, session)
        }

        /// A report of a source on the last start of a session in the log.
        fn report(
            &mut self,
            second: u64,
            (run, agent, session): Ids,
            source: Source,
            on: ReportOn,
        ) {
            let about = *self
                .starts
                .get(&session)
                .expect("the start comes first in the log");
            let data = session::Reported { about, on };
            self.push_from(
                source,
                second,
                (run, Some(agent), Some(session)),
                None,
                data.into(),
            );
        }

        /// An end of a session from a source.
        fn end(
            &mut self,
            second: u64,
            (run, agent, session): Ids,
            cause: EndCause,
            source: Source,
        ) {
            let data = session::Ended {
                cause,
                harness_id: None,
            };
            self.push_from(
                source,
                second,
                (run, Some(agent), Some(session)),
                None,
                data.into(),
            );
        }

        /// The start of a turn of a session, from the hook: the session goes on.
        fn turn(&mut self, second: u64, (run, agent, session): Ids) {
            let data = turn::Started { harness_id: None };
            let tree = (run, Some(agent), Some(session));
            self.push_from(Source::Hook, second, tree, None, data.into());
        }

        /// The end of a turn of a session, from the hook.
        fn turn_ended(&mut self, second: u64, (run, agent, session): Ids, cause: TurnEndCause) {
            let data = turn::Ended::of(cause);
            let tree = (run, Some(agent), Some(session));
            self.push_from(Source::Hook, second, tree, None, data.into());
        }

        /// A call of a tool in a turn of a session, from the hook: it moves no state.
        fn call(&mut self, second: u64, (run, agent, session): Ids) {
            let data = tool::Called {
                harness_id: None,
                tool: ExternalId::from_reported("Bash").expect("an id"),
                class: None,
            };
            let tree = (run, Some(agent), Some(session));
            self.push_from(Source::Hook, second, tree, None, data.into());
        }

        /// A reading of the status of a session from the status line, which says nothing of it.
        fn read(&mut self, second: u64, (run, agent, session): Ids) {
            let data = session::StatusRead {
                harness_version: None,
                model: None,
                effort: None,
                harness_cost: None,
                context: None,
                context_window: None,
                limits: Vec::new(),
                cache: None,
                profile: None,
            };
            let tree = (run, Some(agent), Some(session));
            self.push_from(Source::StatusLine, second, tree, None, data.into());
        }

        /// A resume of a session from the hook, with the placement that it runs with from then on,
        /// where one is given.
        fn resumed(
            &mut self,
            second: u64,
            (run, agent, session): Ids,
            placement: Option<Placement>,
        ) {
            let data = session::Resumed {
                rotation: None,
                placement,
            };
            let tree = (run, Some(agent), Some(session));
            self.push_from(Source::Hook, second, tree, None, data.into());
        }

        fn run_ended(&mut self, second: u64, run: RunId, outcome: RunOutcome) {
            let data = run::Ended { outcome };
            self.push(second, (run, None, None), None, data.into());
        }

        /// The stop of a run by the person.
        fn stopped(&mut self, second: u64, run: RunId) {
            let data = run::Ended {
                outcome: RunOutcome::Stopped,
            };
            let person = Actor::Person {
                person: self.person,
            };
            self.push(second, (run, None, None), Some(person), data.into());
        }

        fn decided(
            &mut self,
            second: u64,
            (run, agent, session): Ids,
            chosen: Chosen,
            level: Level,
        ) {
            let data = placement::Decided::by_the_router(chosen, level);
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
        }

        /// What Hive said of a later generation that it launched, at the person's word, to continue
        /// a session.
        fn launched(&mut self, second: u64, (run, agent, session): Ids, continues: SessionId) {
            let body = BodyRef::try_from(format!("sha256:{}", "ab".repeat(32))).expect("a body");
            let data = session::Launched {
                rotation: Some(RotationCause::Context),
                carry: Some(session::Carry {
                    how: session::CarryHow::Handoff,
                    body,
                }),
                continues: Some(continues),
            };
            let person = Actor::Person {
                person: self.person,
            };
            let tree = (run, Some(agent), Some(session));
            self.push(second, tree, Some(person), data.into());
        }

        /// What Hive said of a session that it launched, at the person's word, to continue no
        /// other.
        fn begins(&mut self, second: u64, (run, agent, session): Ids) {
            let data = session::Launched {
                rotation: None,
                carry: None,
                continues: None,
            };
            let person = Actor::Person {
                person: self.person,
            };
            let tree = (run, Some(agent), Some(session));
            self.push(second, tree, Some(person), data.into());
        }

        /// A run that a launch opened by itself, as the daemon writes it: the start of the run, of
        /// its one agent and the launch, and then the start of the session.
        fn by_launch(&mut self, second: u64, number: u8) -> Ids {
            let ids = (run_id(number), agent_id(number), session_id(number));
            let place = (ids.0, ids.1);
            self.run(second, ids.0, &format!("launch-{number}"));
            self.agent(second, place, None, "coordinator", Hosting::OwnSession);
            self.begins(second, ids);
            self.session(second, place, ids.2);
            ids
        }

        /// The person's word on the plan of a run.
        fn planned(&mut self, second: u64, run: RunId) {
            let person = Actor::Person {
                person: self.person,
            };
            let data = plan::Approved { edited: false };
            self.push(second, (run, None, None), Some(person), data.into());
        }

        /// An agent that Hive started for a template, at the root of its run.
        fn templated(&mut self, second: u64, (run, agent): (RunId, AgentId), template: &str) {
            let data = agent::Started {
                parent: None,
                step: None,
                template: Some(template.parse().expect("a name")),
                name: "reviewer".parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            };
            self.push(second, (run, Some(agent), None), None, data.into());
        }

        /// A placement that the router chose for a session of the log, with what chose its
        /// account and the account.
        fn chosen(
            &self,
            by: Option<AccountSource>,
            account: Option<AccountRef>,
            model: &str,
        ) -> Chosen {
            Chosen {
                harness: self.harness.clone(),
                node: self.node,
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                tier: Tier::Deep,
                model: DialSetting::from_reported(model).expect("a model"),
                effort: None,
                account,
                reason: Reason {
                    harness: None,
                    tier: TierSource::Rule {
                        rule: "reviewers".parse().expect("a name"),
                        project: None,
                    },
                    downgraded_from: None,
                    account: by,
                    node: None,
                    workspace: None,
                },
            }
        }

        /// A placement observed of a session of the log, with a model and an account.
        fn observed(&self, model: Option<&str>, account: Option<AccountRef>) -> Placement {
            Placement::new(PlacementFields::Observed {
                harness: self.harness.clone(),
                node: self.node,
                workspace: WorkspaceId::new(time(0), random(8, 1)),
                model: model.map(|model| DialSetting::from_reported(model).expect("a model")),
                effort: None,
                account,
            })
            .expect("an observed placement keeps its rules")
        }
    }

    /// The run, the agent and the session of a session of a log.
    type Ids = (RunId, AgentId, SessionId);

    /// An account of the person's own list.
    fn listed(number: u8) -> AccountRef {
        AccountRef::Listed {
            account: AccountId::new(time(0), random(10, number)),
        }
    }

    /// What a source reports of the start of a session: a model, an account, and a lineage of
    /// `(how, id of the harness)`, nearest first.
    fn on(
        model: Option<&str>,
        account: Option<AccountRef>,
        lineage: Option<&[(DerivedHow, &str)]>,
    ) -> ReportOn {
        ReportOn::Started {
            model: model.map(|model| DialSetting::from_reported(model).expect("a model")),
            effort: None,
            account,
            derived_from: lineage.map(|lineage| {
                lineage
                    .iter()
                    .map(|(how, id)| Derivation {
                        how: *how,
                        session: ExternalId::from_reported(id).expect("an id"),
                    })
                    .collect()
            }),
        }
    }

    /// The tree that follows a store, caught up after each batch.
    struct Follower {
        store: MemoryStore,
        tree: Tree,
        reached: Option<Position>,
    }

    impl Follower {
        fn new() -> Self {
            Self {
                store: store(),
                tree: Tree::default(),
                reached: None,
            }
        }

        fn take(&mut self, texts: &[String]) {
            self.store
                .append(texts.to_vec())
                .expect("the store in memory appends");
            self.reached = catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref())
                .expect("the store in memory reads");
        }
    }

    /// The ids of the agents of a run in the order of the tree.
    fn order(tree: &Tree, run: RunId) -> Vec<AgentId> {
        tree.agents(run).iter().map(|node| node.agent.id).collect()
    }

    /// The tree and the activity of a log, each rebuilt from one store.
    fn both(texts: &[String]) -> (Tree, Activity) {
        let mut follower = Follower::new();
        follower.take(texts);
        let mut activity = Activity::default();
        crate::contract::rebuild(&mut activity, &follower.store.reader())
            .expect("the store in memory reads");
        (follower.tree, activity)
    }

    /// A state since a second of the tests.
    fn since(second: u64, state: State) -> StateAt {
        StateAt {
            state,
            since: time(second),
        }
    }

    /// A node counts as online for an hour after its last report, and no node is the daemon's.
    fn hour() -> Online {
        Online {
            after_report: Duration::from_millis(3_600_000).expect("a duration"),
            here: None,
        }
    }

    /// The tree with joins, resumes, reports, placements and ends of every kind depends on the set
    /// of events and not on their order: the suite's check, over a log of lineages. It is a test of
    /// this module, since the suite is built for the tests of this crate's library alone.
    #[test]
    fn the_tree_with_joins_does_not_depend_on_the_order_of_arrival() {
        let mut log = Log::new();
        // Four sessions started by hand. By the report of the hook, which stands over that of a
        // transcript, the second continues the first under a new id of the harness. The third
        // forks the second, which ends its walk before the first. The fourth names a conversation
        // that the tree does not hold, and then the second, whose agent it joins.
        let first = log.by_hand(0, "first");
        let second = log.by_hand(10, "second");
        let third = log.by_hand(20, "third");
        let fourth = log.by_hand(30, "fourth");
        let resumed = DerivedHow::Resumed;
        log.report(
            1,
            first,
            Source::Hook,
            on(Some("model-one"), None, Some(&[])),
        );
        log.report(
            11,
            second,
            Source::Hook,
            on(None, None, Some(&[(resumed, "first")])),
        );
        let transcript = on(
            Some("model-two"),
            Some(listed(1)),
            Some(&[(resumed, "nowhere")]),
        );
        log.report(12, second, Source::TranscriptImport, transcript);
        let forked = [(DerivedHow::Forked, "second"), (resumed, "first")];
        log.report(21, third, Source::StatusLine, on(None, None, Some(&forked)));
        let nearest = [(resumed, "missing"), (resumed, "second")];
        log.report(31, fourth, Source::Hook, on(None, None, Some(&nearest)));
        // A worker in the session of the second, in the run that the ingest opened around it.
        let worker = AgentId::worker(
            second.2,
            &ExternalId::from_reported("worker").expect("an id"),
        );
        log.agent(
            13,
            (second.0, worker),
            Some(second.1),
            "explore",
            Hosting::InSession,
        );
        // The first ends, with an event of it at the time of its end, which takes nothing back.
        // The second is presumed lost, and the hook reports an earlier end of it, which stands.
        // The agent and the run of the first end, then the fourth, which goes on after all three.
        log.end(5, first, EndCause::Closed {}, Source::Hook);
        log.turn(5, first);
        log.end(40, second, EndCause::Lost {}, Source::Hive);
        log.end(35, second, EndCause::Closed {}, Source::Hook);
        log.finished(41, (first.0, first.1));
        log.run_ended(42, first.0, RunOutcome::Closed);
        log.end(45, fourth, EndCause::Closed {}, Source::Hook);
        log.turn(50, fourth);
        // A run of an agent that Hive started for a template, with a placement that it enforced
        // and one that it only shadowed. The session ends, then the agent and the run, and a
        // resume that names a placement takes back the ends of the session and of the agent, and
        // not that of the run. A later generation that Hive launched continues the session.
        let templated: Ids = (run_id(5), agent_id(5), session_id(5));
        let later: Ids = (run_id(5), agent_id(5), session_id(6));
        log.run(55, templated.0, "templated");
        log.templated(55, (templated.0, templated.1), "second-opinion");
        let enforced = log.chosen(Some(AccountSource::Parent {}), None, "model-one");
        log.decided(54, templated, enforced, Level::Enforce);
        log.decided(
            57,
            templated,
            log.chosen(None, None, "model-two"),
            Level::Shadow,
        );
        log.session(56, (templated.0, templated.1), templated.2);
        log.end(60, templated, EndCause::Closed {}, Source::Hook);
        log.finished(61, (templated.0, templated.1));
        log.run_ended(62, templated.0, RunOutcome::Met);
        log.resumed(
            63,
            templated,
            Some(log.observed(Some("model-three"), Some(listed(2)))),
        );
        log.session(70, (later.0, later.1), later.2);
        log.launched(70, later, templated.2);
        // An event of a kind that this build does not read, after the end of the second.
        log.turn(80, second);
        let unread = log.texts.pop().expect("a text");
        log.texts
            .push(unread.replacen("\"kind\":\"turn.started\"", "\"kind\":\"later.mark\"", 1));
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        // The log holds what the check is about.
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let tree = &follower.tree;
        let continued: Vec<Option<SessionId>> = [second, third, fourth, later]
            .map(|ids| tree.continues(ids.2))
            .into();
        assert_eq!(
            continued,
            [Some(first.2), None, Some(second.2), Some(templated.2)],
            "the session that each continues"
        );
        let generations: Vec<(SessionId, u32)> = tree
            .sessions(fourth.1)
            .iter()
            .map(|session| (session.id, session.generation.get()))
            .collect();
        assert_eq!(
            generations,
            [(first.2, 1), (second.2, 2), (fourth.2, 3)],
            "the sessions of the agent that absorbed the agents of the second and of the fourth"
        );
        let mut runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        runs.sort_unstable();
        let mut shown = vec![first.0, third.0, templated.0];
        shown.sort_unstable();
        assert_eq!(runs, shown, "the runs that no other absorbed");
        assert_eq!(order(tree, second.0), [first.1, worker]);
        assert_eq!(
            tree.agent(worker)
                .map(|node| (node.agent.run, node.agent.parent)),
            Some((first.0, Some(first.1))),
            "the worker of an absorbed agent stands under the agent that absorbed it"
        );
        let ends: Vec<Option<Timestamp>> = [first, second, third, fourth, templated]
            .map(|ids| {
                tree.sessions(ids.1)
                    .iter()
                    .find(|session| session.id == ids.2)
                    .and_then(|session| session.end.as_ref().map(|end| end.at))
            })
            .into();
        assert_eq!(
            ends,
            [Some(time(5)), Some(time(35)), None, None, None],
            "the ends of the sessions that stand"
        );
        let agents = [first.1, templated.1]
            .map(|agent| tree.agent(agent).and_then(|node| node.agent.end.clone()));
        assert_eq!(
            agents,
            [None, None],
            "the ends of the agents, each taken back"
        );
        let runs = [first.0, templated.0].map(|run| tree.run(run).and_then(|run| run.end.clone()));
        assert_eq!(
            runs,
            [
                None,
                Some(RunEnd {
                    at: time(62),
                    outcome: RunOutcome::Met
                })
            ],
            "the end of the run of a template stands"
        );
    }

    /// A session that continues another stands under the agent of that one, also where its start
    /// takes the place of a meeting, or of another start, of the same time. It shows the folder and
    /// the harness's id of the start that stands, whichever of the two came last.
    #[test]
    fn a_start_of_the_time_of_the_one_before_it_makes_its_session_again() {
        for met in [true, false] {
            let mut log = Log::new();
            let first = log.by_hand(10, "first");
            let harness = log.harness.clone();
            // The start that stands: the one of a session that Hive met, or the first of two that
            // Hive made, of which the lesser id stands.
            let (second, shown) = if met {
                let id = ExternalId::from_reported("second").expect("an id");
                (log.by_hand(30, "second"), (workspace(1), Some(id)))
            } else {
                let made = (run_id(2), agent_id(2), session_id(2));
                log.run(30, made.0, "made");
                log.agent(30, (made.0, made.1), None, "root", Hosting::OwnSession);
                let start = session::Started {
                    harness: harness.clone(),
                    workspace: workspace(2),
                    harness_id: None,
                };
                let ids = (made.0, Some(made.1), Some(made.2));
                log.push(30, ids, None, start.into());
                (made, (workspace(2), None))
            };
            let start = log.texts.len() - 1;
            let resumed = [(DerivedHow::Resumed, "first")];
            log.report(31, second, Source::Hook, on(None, None, Some(&resumed)));
            if let Some(harness_id) = shown.1.clone() {
                let ids = (second.0, Some(second.1), Some(second.2));
                let data = session::Met {
                    harness,
                    harness_id,
                };
                log.push(30, ids, None, data.into());
            } else {
                log.session(30, (second.0, second.1), second.2);
            }
            // It comes last, once the session stands under the agent of the first.
            let last = log.texts.len() - 1;
            log.texts.swap(start, last);
            let (tree, _) = both(&log.texts);
            let sessions = tree.sessions(first.1);
            let held = (sessions.iter())
                .find(|session| session.id == second.2)
                .map(|session| (session.placement.workspace(), session.harness_id.clone()));
            assert_eq!(
                held,
                Some(shown),
                "a meeting before it: {met}: Tree::session_stands in \
                 crates/hive-store/src/projections/tree/mod.rs"
            );
            check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        }
    }

    /// The placement observed at the start of a session comes first, with no point. It takes the
    /// model, the effort and the account of the first report that states each, by the order of
    /// sources, whatever came first.
    #[test]
    fn a_session_runs_with_what_its_start_observed_until_a_placement_is_set() {
        let mut log = Log::new();
        let session = log.by_hand(0, "observed");
        let status = on(Some("model-two"), Some(listed(1)), None);
        log.report(2, session, Source::StatusLine, status);
        log.report(1, session, Source::Hook, on(Some("model-one"), None, None));
        let mut follower = Follower::new();
        for text in log.texts.iter().rev() {
            follower.take(core::slice::from_ref(text));
        }
        let tree = &follower.tree;
        let observed = log.observed(Some("model-one"), Some(listed(1)));
        assert_eq!(tree.placements(session.2), [(None, observed.clone())]);
        assert_eq!(
            tree.sessions(session.1)
                .first()
                .map(|session| &session.placement),
            Some(&observed),
            "the record's placement is the last of its placements"
        );
        assert_eq!(
            tree.placements(session_id(99)),
            [],
            "a session that never started"
        );
    }

    /// Each decision at the level `enforce`, and each resume that names a placement, sets the
    /// placement of a session from its point on, whatever order they came in. A decision that
    /// Hive only advised, and a resume that names none, set nothing.
    #[test]
    fn each_enforced_decision_and_resume_sets_the_placement_from_its_point() {
        let mut log = Log::new();
        let session = log.by_hand(0, "placed");
        let one = log.chosen(None, None, "model-one");
        log.decided(1, session, one.clone(), Level::Enforce);
        let one = (time(1), log.last_id(), one);
        log.decided(
            2,
            session,
            log.chosen(None, None, "model-two"),
            Level::Advise,
        );
        let three = log.observed(Some("model-three"), Some(listed(3)));
        log.resumed(3, session, Some(three.clone()));
        let three = (time(3), log.last_id(), three);
        log.resumed(4, session, None);
        let five = log.chosen(None, None, "model-five");
        log.decided(5, session, five.clone(), Level::Enforce);
        let five = (time(5), log.last_id(), five);
        let mut follower = Follower::new();
        for text in log.texts.iter().rev() {
            follower.take(core::slice::from_ref(text));
        }
        let tree = &follower.tree;
        let placed = |chosen: &Chosen| chosen.placement().expect("a chosen placement");
        let expected = vec![
            (None, log.observed(None, None)),
            (Some((one.0, one.1)), placed(&one.2)),
            (Some((three.0, three.1)), three.2),
            (Some((five.0, five.1)), placed(&five.2)),
        ];
        assert_eq!(tree.placements(session.2), expected);
        assert_eq!(
            tree.sessions(session.1)
                .first()
                .map(|session| session.placement.clone()),
            Some(placed(&five.2)),
            "the record's placement is the last of its placements"
        );
    }

    /// The decision for a worker that the session of another agent hosts leaves the record of its
    /// host as it was, in whatever order the events come and after a rebuild: over an observed
    /// placement, over an enforced one, over that of a resume, before the start of the host, and
    /// before the start of the worker, or with none. A session that a lineage joined to the agent
    /// of another keeps the decision that names the agent of its start.
    #[test]
    fn the_decision_for_a_hosted_worker_never_sets_the_placement_of_its_host() {
        let mut log = Log::new();
        let model = |name: &str| on(Some(name), None, None);
        let [observed, decided, joined, resumed] = [
            (10, "observed"),
            (20, "decided"),
            (30, "joined"),
            (40, "resumed"),
        ]
        .map(|(second, name)| log.by_hand(second, name));
        for ids in [observed, decided, resumed] {
            log.report(50, ids, Source::Hook, model("reported"));
        }
        let lineage = [(DerivedHow::Resumed, "decided")];
        log.report(50, joined, Source::Hook, on(None, None, Some(&lineage)));
        // The decision for the host stands before its start, as the decision of a launch does.
        let own = log.chosen(None, None, "chosen");
        log.decided(19, decided, own.clone(), Level::Enforce);
        let later = log.chosen(None, None, "chosen-later");
        log.decided(29, joined, later.clone(), Level::Enforce);
        let kept = log.observed(Some("kept"), None);
        log.resumed(60, resumed, Some(kept.clone()));
        for host in [observed, decided, joined, resumed] {
            let worker = |name: &str| {
                AgentId::worker(host.2, &ExternalId::from_reported(name).expect("an id"))
            };
            let (known, unknown) = (worker("known"), worker("unknown"));
            for (second, agent) in [(5, known), (70, known), (71, unknown)] {
                let chosen = log.chosen(Some(AccountSource::Parent {}), None, "of-the-worker");
                log.decided(second, (host.0, agent, host.2), chosen, Level::Enforce);
            }
            let tree = (host.0, known);
            log.agent(65, tree, Some(host.1), "explore", Hosting::InSession);
        }
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        let tree = &follower.tree;
        assert_eq!(
            tree.continues(joined.2),
            Some(decided.2),
            "the lineage joins the session to the agent of another"
        );
        let expected = [
            (observed, log.observed(Some("reported"), None)),
            (decided, own.placement().expect("a placement")),
            (joined, later.placement().expect("a placement")),
            (resumed, kept),
        ];
        for (ids, placement) in expected {
            let record = tree
                .sessions(ids.1)
                .into_iter()
                .find(|session| session.id == ids.2)
                .expect("the host has a record");
            assert_eq!(
                record.placement, placement,
                "the record of a host that hosts a decided worker: Tree::placements_as in {ORDER}"
            );
            assert_eq!(
                tree.placements(ids.2).last().map(|(_, last)| last),
                Some(&placement),
                "the last placement that the host ran with"
            );
        }
    }

    /// Of two starts of a session the earlier stands, and with it the agent that a decision is held
    /// against: the decision for the agent of the later start sets nothing once the earlier came.
    #[test]
    fn a_decision_is_held_against_the_agent_of_the_start_that_stands() {
        let mut log = Log::new();
        let (run, one, other) = (run_id(1), agent_id(1), agent_id(2));
        let session = session_id(1);
        log.run(0, run, "one");
        for (agent, name) in [(one, "one"), (other, "other")] {
            log.agent(0, (run, agent), None, name, Hosting::OwnSession);
        }
        let [of_one, of_other] = ["of-one", "of-other"].map(|model| log.chosen(None, None, model));
        log.decided(1, (run, one, session), of_one.clone(), Level::Enforce);
        log.decided(2, (run, other, session), of_other.clone(), Level::Enforce);
        log.session(9, (run, other), session);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let shown = |tree: &Tree, agent: AgentId| {
            let sessions = tree.sessions(agent);
            let placements = sessions.iter().map(|session| session.placement.clone());
            placements.collect::<Vec<_>>()
        };
        let placed = |chosen: &Chosen| vec![chosen.placement().expect("a placement")];
        assert_eq!(shown(&follower.tree, other), placed(&of_other));
        log.session(8, (run, one), session);
        follower.take(&log.texts[log.texts.len() - 1..]);
        assert_eq!(shown(&follower.tree, one), placed(&of_one));
        assert_eq!(shown(&follower.tree, other), []);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    /// A chosen placement that shares the account of its parent's session, or keeps the account of
    /// the generation before, names no account while none is known. It takes the account of the
    /// first report on the start that states one.
    #[test]
    fn a_chosen_placement_that_shares_or_keeps_an_unknown_account_takes_the_reported_one() {
        let mut log = Log::new();
        let (run, agent) = (run_id(1), agent_id(1));
        log.run(0, run, "one");
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        let before: Ids = (run, agent, session_id(1));
        let after: Ids = (run, agent, session_id(2));
        log.session(0, (run, agent), before.2);
        log.session(10, (run, agent), after.2);
        let shared = log.chosen(Some(AccountSource::Parent {}), None, "model-one");
        log.decided(0, before, shared.clone(), Level::Enforce);
        let kept = log.chosen(Some(AccountSource::Kept {}), None, "model-one");
        log.decided(9, after, kept.clone(), Level::Enforce);
        log.report(1, before, Source::Hook, on(None, Some(listed(1)), None));
        log.report(11, after, Source::Hook, on(None, Some(listed(2)), None));
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let tree = &follower.tree;
        let with = |chosen: Chosen, account: AccountRef| {
            Chosen {
                account: Some(account),
                ..chosen
            }
            .placement()
            .expect("a placement")
        };
        let accounts: Vec<Placement> = tree
            .sessions(agent)
            .iter()
            .map(|session| session.placement.clone())
            .collect();
        assert_eq!(
            accounts,
            [with(shared, listed(1)), with(kept, listed(2))],
            "the account of each chosen placement is the reported one: Tree::filled in crates/hive-store/src/projections/tree/mod.rs"
        );
    }

    /// A first generation has no generation before it, so its record shows no rotation and no
    /// placement that keeps a part of one. Once a session of its agent starts before it, it is the
    /// second generation and shows both.
    #[test]
    fn a_first_generation_keeps_no_part_of_a_generation_before_it() {
        let mut log = Log::new();
        let (run, agent) = (run_id(1), agent_id(1));
        log.run(0, run, "one");
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        let later: Ids = (run, agent, session_id(2));
        log.session(10, (run, agent), later.2);
        log.launched(10, later, session_id(1));
        let kept = log.chosen(Some(AccountSource::Kept {}), None, "model-two");
        log.decided(9, later, kept.clone(), Level::Enforce);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let shown = |tree: &Tree| {
            tree.sessions(agent)
                .iter()
                .map(|session| {
                    let kept = session.placement.reason().is_some_and(Reason::keeps_any);
                    (session.id, session.generation.get(), session.rotation, kept)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&follower.tree), [(later.2, 1, None, false)]);
        assert_eq!(follower.tree.placements(later.2).len(), 1);
        log.session(0, (run, agent), session_id(1));
        follower.take(&log.texts[log.texts.len() - 1..]);
        assert_eq!(
            shown(&follower.tree),
            [
                (session_id(1), 1, None, false),
                (later.2, 2, Some(RotationCause::Context), true)
            ]
        );
        assert_eq!(follower.tree.placements(later.2).len(), 2);
    }

    #[test]
    fn the_tree_does_not_depend_on_the_order_of_arrival() {
        let mut log = Log::new();
        let (one, two) = (run_id(1), run_id(2));
        let [a, b, c, d, e, f, g, h] = [1, 2, 3, 4, 5, 6, 7, 8].map(agent_id);
        // Two starts of one run, and of one agent: the earlier stands.
        log.run(0, one, "one");
        log.run(6, one, "one-again");
        log.run(1, two, "two");
        log.agent(0, (one, a), None, "coordinator", Hosting::OwnSession);
        log.agent(7, (one, a), None, "renamed", Hosting::OwnSession);
        // Two siblings at one time, a sibling of its own session, an agent whose parent the run
        // does not hold, a ring of two, and an agent that a later start puts in another run.
        log.agent(2, (one, b), Some(a), "explore", Hosting::InSession);
        log.agent(2, (one, c), Some(a), "reviewer", Hosting::InSession);
        log.agent(3, (one, d), Some(a), "builder", Hosting::OwnSession);
        log.agent(
            3,
            (one, e),
            Some(agent_id(99)),
            "orphan",
            Hosting::OwnSession,
        );
        log.agent(4, (one, f), Some(g), "ring-one", Hosting::OwnSession);
        log.agent(4, (one, g), Some(f), "ring-two", Hosting::OwnSession);
        log.agent(1, (two, h), None, "coordinator", Hosting::OwnSession);
        log.agent(5, (two, b), Some(h), "explore", Hosting::InSession);
        // Two ends of one agent, the later stands, and the end of an agent that never started.
        log.finished(5, (one, b));
        log.finished(8, (one, b));
        log.finished(5, (one, agent_id(98)));
        // Two generations of one agent, two sessions that state one id of their harness, and two
        // starts of one session for two agents, of which the earlier stands.
        let first = log.named(0, (one, a), "first", false);
        log.named(4, (one, a), "second", false);
        log.named(3, (one, d), "first", true);
        log.session(1, (two, h), session_id(1));
        log.session(5, (one, d), session_id(2));
        log.session(2, (one, a), session_id(2));
        // Two ends of one session, the later stands, and the end of a session that never started.
        log.ended(5, (one, a), first);
        log.ended(3, (one, a), first);
        log.ended(6, (one, a), session_id(97));
        // A start of a session in a version that this build does not read, which the tree leaves.
        log.session(6, (two, h), session_id(3));
        let later = log.texts.pop().expect("a text");
        log.texts
            .push(later.replacen("\"version\":1", "\"version\":9", 1));
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    #[test]
    fn siblings_stand_by_their_start_and_then_by_id() {
        let mut log = Log::new();
        let run = run_id(1);
        let root = agent_id(9);
        // Of the two workers that started at one second, the one with the smaller id stands first.
        // They are of one type, and share its name.
        let (tied, tied_too) = if agent_id(1) < agent_id(2) {
            (agent_id(1), agent_id(2))
        } else {
            (agent_id(2), agent_id(1))
        };
        let (late, own, waiting) = (agent_id(3), agent_id(4), agent_id(5));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        log.named(0, (run, root), "root", false);
        log.agent(
            1,
            (run, tied_too),
            Some(root),
            "explore",
            Hosting::InSession,
        );
        log.agent(1, (run, tied), Some(root), "explore", Hosting::InSession);
        log.agent(4, (run, late), Some(root), "late", Hosting::InSession);
        // An agent of its own session counts its start from its first session, not its own start.
        log.agent(3, (run, own), Some(root), "own", Hosting::OwnSession);
        log.named(2, (run, own), "own-first", false);
        log.named(6, (run, own), "own-second", false);
        // An agent of its own session without a session has no start, and stands last.
        log.agent(
            0,
            (run, waiting),
            Some(root),
            "waiting",
            Hosting::OwnSession,
        );
        let mut follower = Follower::new();
        for text in log.texts.iter().rev() {
            follower.take(core::slice::from_ref(text));
        }
        let tree = &follower.tree;
        assert_eq!(
            order(tree, run),
            [root, tied, tied_too, own, late, waiting],
            "siblings stand by their start, the start of the first session for an agent of its own session and the time of agent.started for one in its parent's session, one without a start last, and then by id: {ORDER}"
        );
        let starts: Vec<Option<Timestamp>> = [root, tied, own, late, waiting]
            .into_iter()
            .map(|agent| tree.started_at(agent))
            .collect();
        assert_eq!(
            starts,
            [
                Some(time(0)),
                Some(time(1)),
                Some(time(2)),
                Some(time(4)),
                None
            ],
            "the start of each agent, as Tree::started_at gives it"
        );
        let generations: Vec<u32> = tree
            .sessions(own)
            .iter()
            .map(|session| session.generation.get())
            .collect();
        assert_eq!(
            generations,
            [1, 2],
            "the sessions of an agent by generation"
        );
    }

    #[test]
    fn an_agent_whose_start_never_comes_is_not_shown() {
        let mut log = Log::new();
        let (run, root, worker) = (run_id(1), agent_id(1), agent_id(2));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        let session = log.named(0, (run, root), "root", false);
        log.agent(1, (run, worker), Some(root), "explore", Hosting::InSession);
        // A skill that ran forked in the session of the root: its end alone, under the id of a
        // worker of that session.
        let skill = AgentId::worker(
            session,
            &ExternalId::from_reported("forked-skill").expect("an id"),
        );
        log.finished(2, (run, skill));
        log.finished(3, (run, worker));
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let tree = &follower.tree;
        assert_eq!(
            order(tree, run),
            [root, worker],
            "an agent whose start the log does not hold is not among the agents of its run, since only its start states its name, its parent and its hosting: {ORDER}"
        );
        assert_eq!(tree.agent(skill), None);
        assert_eq!(tree.started_at(skill), None);
        assert_eq!(
            tree.agent(worker)
                .and_then(|node| node.agent.end.as_ref())
                .map(|end| end.at),
            Some(time(3)),
            "the end of an agent that started is its own"
        );
    }

    #[test]
    fn an_end_that_comes_before_its_start_is_kept() {
        let mut log = Log::new();
        let (run, root, worker) = (run_id(1), agent_id(1), agent_id(2));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        let session = log.named(0, (run, root), "root", false);
        log.agent(1, (run, worker), Some(root), "worker", Hosting::InSession);
        log.finished(2, (run, worker));
        log.ended(3, (run, root), session);
        // The ends come first, each alone, and the tree is caught up after each text.
        let mut follower = Follower::new();
        for at in [4, 5, 0, 1, 2, 3] {
            follower.take(core::slice::from_ref(&log.texts[at]));
        }
        let tree = &follower.tree;
        let ended = tree.agent(worker).and_then(|node| node.agent.end.clone());
        assert_eq!(
            ended,
            Some(AgentEnd {
                at: time(2),
                outcome: AgentOutcome::Done
            }),
            "the end of an agent that came before its start is kept until the start comes: Tree::apply in crates/hive-store/src/projections/tree/mod.rs"
        );
        let ended = tree
            .sessions(root)
            .first()
            .and_then(|session| session.end.clone());
        assert_eq!(
            ended,
            Some(SessionEnd {
                at: time(3),
                cause: EndCause::Closed {}
            }),
            "the end of a session that came before its start is kept until the start comes"
        );
        assert_eq!(
            tree.session_of(
                &log.harness,
                &ExternalId::from_reported("root").expect("an id")
            ),
            Some((run, root, session))
        );
    }

    /// A session that has not ended is lost where its node is not online: since the hour after its
    /// last report, or since its start where the node never reported. The node of the daemon is
    /// online for as long as it answers, an ended session is never lost, and no step of the states
    /// of a session is a loss.
    #[test]
    fn a_session_is_lost_where_its_node_no_longer_reports() {
        let mut log = Log::new();
        let here = log.node;
        let reported = log.by_hand(0, "reported");
        log.turn(10, reported);
        let ended = log.by_hand(0, "ended");
        log.end(20, ended, EndCause::Closed {}, Source::Hook);
        // A session that only Hive wrote of, on a node that never reported.
        log.node = NodeId::new(time(0), random(1, 9));
        let (run, agent, silent) = (run_id(3), agent_id(3), session_id(3));
        log.run(30, run, "silent");
        log.agent(30, (run, agent), None, "coordinator", Hosting::OwnSession);
        log.session(30, (run, agent), silent);
        let (tree, activity) = both(&log.texts);
        let state = |session, second| tree.state(session, &activity, time(second), hour());

        // The node of the first two last reported at the end of the second.
        let running = since(10, State::Running);
        assert_eq!(state(reported.2, 20 + 3600), Some(running));
        assert_eq!(
            state(reported.2, 20 + 3601),
            Some(since(20 + 3600, State::Lost)),
            "lost since the hour after the last report of its node: Tree::state in {ORDER}"
        );
        let daemon = Online {
            here: Some(here),
            ..hour()
        };
        assert_eq!(
            tree.state(reported.2, &activity, time(20 + 3601), daemon),
            Some(running),
            "the node of the daemon is online while it answers"
        );
        assert_eq!(
            tree.states(reported.2, &activity),
            [since(0, State::Starting), running],
            "the states hold no loss"
        );
        assert_eq!(state(ended.2, 99_999), Some(since(20, State::Ended)));
        assert_eq!(
            state(silent, 31),
            Some(since(30, State::Lost)),
            "a session on a node that never reported is lost since its start"
        );
        assert_eq!(state(session_id(99), 0), None, "a session with no start");
        assert_eq!(tree.states(session_id(99), &activity), []);
    }

    /// The states of a session are those that its events move it through, with the ends as the
    /// tree has them: an end that the harness reported stands over a presumed loss whatever their
    /// times, nothing moves the state after the end that stands, and a session that went on after
    /// its end by an event that moves no state is idle for nothing known since then. The state is
    /// the last of the states where the node is online.
    #[test]
    fn the_states_of_a_session_end_at_the_end_that_stands() {
        let mut log = Log::new();
        let later = log.by_hand(0, "later");
        log.end(10, later, EndCause::Lost {}, Source::Hive);
        log.end(20, later, EndCause::Closed {}, Source::Hook);
        let earlier = log.by_hand(0, "earlier");
        log.end(10, earlier, EndCause::Closed {}, Source::Hook);
        log.end(20, earlier, EndCause::Lost {}, Source::Hive);
        // A question that Hive raises in the session after its end takes no end back, and moves
        // no state after the end that stands.
        let question = RaisedItem::new(RaisedItemFields {
            id: NeedsYouId::new(time(0), random(12, 1)),
            kind: NeedsYouKind::Question {},
            question: BodyRef::try_from(format!("sha256:{}", "ab".repeat(32))).expect("a body"),
            options: Vec::new(),
            recommended: None,
            deadline: None,
        })
        .expect("an item of the test");
        let tree_of = (earlier.0, Some(earlier.1), Some(earlier.2));
        log.push(15, tree_of, None, question.into());
        let called = log.by_hand(0, "called");
        log.end(10, called, EndCause::Closed {}, Source::Hook);
        log.call(15, called);
        let again = log.by_hand(0, "again");
        log.end(10, again, EndCause::Closed {}, Source::Hook);
        log.turn(15, again);
        log.end(30, again, EndCause::Lost {}, Source::Hive);
        for ids in [later, earlier, called, again] {
            log.turn(1, ids);
        }
        let (tree, activity) = both(&log.texts);
        let states = |ids: Ids| tree.states(ids.2, &activity);

        let begun = [since(0, State::Starting), since(1, State::Running)];
        let then = |more: &[StateAt]| [&begun[..], more].concat();
        assert_eq!(
            states(later),
            then(&[since(20, State::Ended)]),
            "a presumed loss is no step where a reported end stands: Tree::states in {ORDER}"
        );
        assert_eq!(
            states(earlier),
            then(&[since(10, State::Ended)]),
            "nothing moves the state after the end that stands"
        );
        assert_eq!(
            states(called),
            then(&[
                since(10, State::Ended),
                since(15, State::Idle(Idle::Unknown))
            ]),
            "a call after the end: idle for nothing known since then"
        );
        assert_eq!(
            states(again),
            then(&[
                since(10, State::Ended),
                since(15, State::Running),
                since(30, State::Ended)
            ])
        );
        for ids in [later, earlier, called, again] {
            assert_eq!(
                tree.state(ids.2, &activity, time(30), hour()),
                states(ids).last().copied(),
                "the state is the last of the states"
            );
        }
    }

    /// A reading of the status of a session after its end says how the session stood and nothing
    /// that it did (`docs/concepts/session.md`): it takes back no end of the session, of its agent
    /// or of its run, it moves no state, and the run that Hive opened around the session closes an
    /// hour after the end all the same, whatever order the events came in.
    #[test]
    fn a_reading_of_the_status_after_an_end_takes_nothing_back() {
        /// Where a reading is told from an event that says the session went on.
        const GOES_ON: &str = "goes_on in crates/hive-store/src/projections/tree/mod.rs";
        /// Where the runs to close are given.
        const TO_CLOSE: &str = "Tree::to_close in crates/hive-store/src/projections/tree/mod.rs";

        let close = CLOSE_AFTER_MS / 1000;
        let mut log = Log::new();
        let read = log.by_hand(0, "read");
        log.turn(1, read);
        log.end(10, read, EndCause::Closed {}, Source::Hook);
        log.read(12, read);
        log.read(10 + close + 5, read);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        let (tree, activity) = both(&log.texts);

        assert_eq!(
            tree.states(read.2, &activity),
            [
                since(0, State::Starting),
                since(1, State::Running),
                since(10, State::Ended)
            ],
            "a reading after the end takes it back: {GOES_ON}"
        );
        assert_eq!(
            tree.to_close(time(99_999)),
            [(read.0, time(10 + close))],
            "a reading after the end holds off the close: {TO_CLOSE}"
        );

        log.run_ended(10 + close, read.0, RunOutcome::Closed);
        log.read(10 + close + 9, read);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        let (tree, activity) = both(&log.texts);
        assert_eq!(
            tree.run(read.0).and_then(|run| run.end.clone()),
            Some(RunEnd {
                at: time(10 + close),
                outcome: RunOutcome::Closed
            }),
            "a reading after the close takes it back: {GOES_ON}"
        );
        assert_eq!(
            tree.agent(read.1)
                .and_then(|node| node.agent.end.as_ref())
                .map(|end| (end.at, end.outcome)),
            Some((time(10), AgentOutcome::Closed)),
            "the root agent ends with its run"
        );
        assert_eq!(
            tree.state(read.2, &activity, time(10 + close + 9), hour()),
            Some(since(10, State::Ended))
        );
    }

    /// The tree and the activity each follow the store on their own, so the activity may not have
    /// read the end that stands yet: the states end at that end all the same, as the record of the
    /// session does.
    #[test]
    fn the_states_end_at_the_end_that_stands_before_the_activity_reads_it() {
        let mut log = Log::new();
        let fresh = log.by_hand(0, "fresh");
        let ids = log.by_hand(0, "lagging");
        log.turn(1, ids);
        log.end(10, ids, EndCause::Closed {}, Source::Hook);
        let read = log.texts.len();
        log.end(20, ids, EndCause::Closed {}, Source::Hook);
        let (tree, activity) = both(&log.texts);
        let (_, behind) = both(&log.texts[..read]);
        let states = [
            since(0, State::Starting),
            since(1, State::Running),
            since(10, State::Ended),
            since(20, State::Ended),
        ];
        assert_eq!(tree.states(ids.2, &activity), states);
        assert_eq!(
            tree.states(ids.2, &behind),
            states,
            "the end that stands, before the activity reads it: Tree::states in {ORDER}"
        );
        let (_, before_any_end) = both(&log.texts[..read - 1]);
        assert_eq!(
            tree.states(ids.2, &before_any_end),
            [states[0], states[1], states[3]]
        );
        // A session with no end, which the activity has not read yet, is starting since its
        // start.
        let starting = [since(0, State::Starting)];
        assert_eq!(tree.states(fresh.2, &activity), starting);
        assert_eq!(
            tree.states(fresh.2, &Activity::default()),
            starting,
            "a session that the activity has not read yet: Tree::states in {ORDER}"
        );
    }

    /// A finished turn of a worker waits for nothing known, in its state and in each of its
    /// states, and that of the agent that started it waits for the person.
    #[test]
    fn a_worker_that_finished_its_turn_waits_for_nothing_known() {
        let mut log = Log::new();
        let (run, root, worker) = (run_id(1), agent_id(1), agent_id(2));
        log.run(0, run, "one");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        log.agent(
            0,
            (run, worker),
            Some(root),
            "developer",
            Hosting::OwnSession,
        );
        let ours: Ids = (run, root, session_id(1));
        let theirs: Ids = (run, worker, session_id(2));
        log.session(0, (run, root), ours.2);
        log.session(1, (run, worker), theirs.2);
        for ids in [ours, theirs] {
            log.turn(2, ids);
            log.turn_ended(3, ids, TurnEndCause::Finished {});
        }
        let (tree, activity) = both(&log.texts);
        let state = |ids: Ids| tree.state(ids.2, &activity, time(3), hour());
        assert_eq!(state(ours), Some(since(3, State::Idle(Idle::Person))));
        assert_eq!(
            state(theirs),
            Some(since(3, State::Idle(Idle::Unknown))),
            "a worker waits for nothing known: Tree::states in {ORDER}"
        );
        assert_eq!(
            tree.states(theirs.2, &activity),
            [
                since(1, State::Starting),
                since(2, State::Running),
                since(3, State::Idle(Idle::Unknown))
            ]
        );
    }

    /// A run that Hive opened around a session started by hand closes an hour after the last end
    /// of its sessions, here those of its root agent, joined ones among them, and no other run
    /// closes. A
    /// resume after the close takes it back, and the next close follows the next end.
    #[test]
    fn an_opened_run_closes_an_hour_after_the_last_end_of_its_root_agent() {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        log.end(10, first, EndCause::Closed {}, Source::Hook);
        let second = log.by_hand(20, "second");
        let continues = on(None, None, Some(&[(DerivedHow::Resumed, "first")]));
        log.report(21, second, Source::Hook, continues);
        log.end(30, second, EndCause::Closed {}, Source::Hook);
        // A session by hand that has not ended, a run that Hive started for a session that ended,
        // and a run by hand that the ingest closed already.
        log.by_hand(0, "open");
        let (run, agent) = (run_id(5), agent_id(5));
        log.run(0, run, "launched");
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        log.session(0, (run, agent), session_id(5));
        log.ended(10, (run, agent), session_id(5));
        let closed = log.by_hand(0, "closed");
        log.end(10, closed, EndCause::Closed {}, Source::Hook);
        log.run_ended(10 + 3600, closed.0, RunOutcome::Closed);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let close = |follower: &Follower, second| follower.tree.to_close(time(second));

        assert_eq!(close(&follower, 30 + 3599), []);
        assert_eq!(
            close(&follower, 30 + 3600),
            [(first.0, time(30 + 3600))],
            "Tree::to_close in {ORDER}"
        );
        let taken = log.texts.len();
        log.run_ended(30 + 3600, first.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert_eq!(close(&follower, 99_999), [], "a run closes once");
        let taken = log.texts.len();
        log.resumed(4000, second, None);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.run(first.0).and_then(|run| run.end.clone()),
            None,
            "the resume takes the close back"
        );
        assert_eq!(close(&follower, 99_999), [], "while the session goes on");
        let taken = log.texts.len();
        log.end(5000, second, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            close(&follower, 5000 + 3600),
            [(first.0, time(5000 + 3600))]
        );
    }

    /// A close of a run that Hive opened stands only while the last end of its sessions that it
    /// followed stands, whatever order the events came in. An event of the session dated after
    /// that end takes the close back with the end, also where it is dated before the close, and
    /// the next end that stands gives the next close. Where another end of the session stands in
    /// place of the one that the close followed, as an end that the harness reported does over a
    /// presumed loss, the close gives way too. Each close that the tree gives stands once written,
    /// so it is given once: no close is given while a worker in a session of its own has no end.
    #[test]
    fn a_close_stands_only_while_the_end_that_it_followed_stands() {
        let hour = 3600;
        let mut log = Log::new();
        // Lost at 100 and closed an hour later; then it went on at 130, ended at 145, and was
        // closed an hour after that.
        let went_on = log.by_hand(0, "went-on");
        log.end(100, went_on, EndCause::Lost {}, Source::Hive);
        log.run_ended(100 + hour, went_on.0, RunOutcome::Closed);
        log.turn(130, went_on);
        log.end(145, went_on, EndCause::Closed {}, Source::Hook);
        log.run_ended(145 + hour, went_on.0, RunOutcome::Closed);
        // Lost at 100 and closed an hour later, and its harness reported its end at 90.
        let reported = log.by_hand(0, "reported");
        log.end(100, reported, EndCause::Lost {}, Source::Hive);
        log.run_ended(100 + hour, reported.0, RunOutcome::Closed);
        log.end(90, reported, EndCause::Closed {}, Source::Hook);
        // Ended at 100 and closed an hour later.
        let ended = log.by_hand(0, "ended");
        log.end(100, ended, EndCause::Closed {}, Source::Hook);
        log.run_ended(100 + hour, ended.0, RunOutcome::Closed);
        // Ended at 100, with a worker in a session of its own that went on after the hour.
        let busy = log.by_hand(0, "busy");
        log.end(100, busy, EndCause::Closed {}, Source::Hook);
        let worker: Ids = (busy.0, agent_id(1), session_id(1));
        log.agent(
            1,
            (worker.0, worker.1),
            Some(busy.1),
            "developer",
            Hosting::OwnSession,
        );
        log.session(1, (worker.0, worker.1), worker.2);
        log.turn(100 + hour + 1, worker);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        let ends = |follower: &Follower| {
            [went_on, reported, ended, busy]
                .map(|ids| follower.tree.run(ids.0).and_then(|run| run.end.clone()))
        };
        let closed = |second| {
            Some(RunEnd {
                at: time(second),
                outcome: RunOutcome::Closed,
            })
        };
        assert_eq!(
            ends(&follower),
            [closed(145 + hour), None, closed(100 + hour), None],
            "a close stands only while the end that it followed stands: Tree::run_end in {ORDER}"
        );
        assert_eq!(
            follower.tree.to_close(time(99_999)),
            [(reported.0, time(90 + hour))],
            "the run whose close gave way closes an hour after the end that stands, and no close is given that a session would take back: Tree::to_close in {ORDER}"
        );
        let taken = log.texts.len();
        log.run_ended(90 + hour, reported.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            ends(&follower),
            [
                closed(145 + hour),
                closed(90 + hour),
                closed(100 + hour),
                None
            ]
        );
        assert_eq!(
            follower.tree.to_close(time(99_999)),
            [],
            "a close given stands once written"
        );
    }

    /// Where the close of a run is decided: [`Tree::quiet`].
    const CLOSES: &str = "Tree::quiet in crates/hive-store/src/projections/tree/mod.rs";

    /// A run that Hive opened closes only where the session of its id stands under a root of the
    /// run. Here the start of that session names a worker of the run, so the run stays open
    /// however long ago the session ended, while a session by hand beside it, ended at the same
    /// time, closes its run.
    #[test]
    fn a_run_whose_session_stands_under_a_worker_does_not_close() {
        let mut log = Log::new();
        let named = ExternalId::from_reported("under-a-worker").expect("an id");
        let session = SessionId::derived(&log.harness, None, &named);
        let run = RunId::derived(session);
        let (root, worker) = (agent_id(1), agent_id(2));
        log.run(0, run, "session-under-a-worker");
        log.agent(0, (run, root), None, "root", Hosting::OwnSession);
        log.agent(
            0,
            (run, worker),
            Some(root),
            "developer",
            Hosting::OwnSession,
        );
        log.named(0, (run, worker), "under-a-worker", false);
        log.end(
            10,
            (run, worker, session),
            EndCause::Closed {},
            Source::Hook,
        );
        let beside = log.by_hand(0, "beside");
        log.end(10, beside, EndCause::Closed {}, Source::Hook);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.to_close(time(99_999)),
            [(beside.0, time(10 + 3600))],
            "a run closes only where the session of its id stands under a root of the run: {CLOSES}"
        );
    }

    /// A run that Hive opened closes only where the session of its id is the first session of the
    /// root agent that it stands under. Here the root agent of the run had a session before it,
    /// so the run stays open however long ago both ended, while a session by hand beside it,
    /// ended at the same time, closes its run.
    #[test]
    fn a_run_whose_session_is_not_the_first_of_its_agent_does_not_close() {
        let mut log = Log::new();
        let named = ExternalId::from_reported("not-the-first").expect("an id");
        let session = SessionId::derived(&log.harness, None, &named);
        let (run, agent) = (RunId::derived(session), agent_id(1));
        log.run(0, run, "session-not-the-first");
        log.agent(0, (run, agent), None, "root", Hosting::OwnSession);
        log.session(0, (run, agent), session_id(1));
        log.ended(5, (run, agent), session_id(1));
        log.named(6, (run, agent), "not-the-first", false);
        log.end(10, (run, agent, session), EndCause::Closed {}, Source::Hook);
        let beside = log.by_hand(0, "beside");
        log.end(10, beside, EndCause::Closed {}, Source::Hook);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.to_close(time(99_999)),
            [(beside.0, time(10 + 3600))],
            "a run closes only where the session of its id is the first of its root agent: {CLOSES}"
        );
    }

    /// The run of a log of D21.1: a run that Hive opened around a session started by hand, whose
    /// root ended at 100, with a worker in a session of its own.
    fn with_a_worker(log: &mut Log, harness_id: &str, number: u8) -> (Ids, Ids) {
        let root = log.by_hand(0, harness_id);
        log.end(100, root, EndCause::Closed {}, Source::Hook);
        let worker: Ids = (root.0, agent_id(number), session_id(number));
        log.agent(
            1,
            (worker.0, worker.1),
            Some(root.1),
            "developer",
            Hosting::OwnSession,
        );
        log.session(1, (worker.0, worker.1), worker.2);
        (root, worker)
    }

    /// A run that Hive opened closes an hour after the last end over every session of the run,
    /// and not while one of them has no end that stands. A worker in a session of its own that
    /// runs when the hour after the root's end is over keeps the run open; a worker that goes on
    /// after that hour and then ends closes it an hour after its end; and a session of the run
    /// that is lost ends as lost, and the run closes an hour after it.
    #[test]
    fn an_opened_run_closes_an_hour_after_the_last_end_of_its_sessions() {
        let hour = 3600;
        let mut log = Log::new();
        let (calm, calm_worker) = with_a_worker(&mut log, "calm", 1);
        log.turn(200, calm_worker);
        let (busy, busy_worker) = with_a_worker(&mut log, "busy", 2);
        log.turn(100 + hour + 1, busy_worker);
        log.end(
            100 + hour + 50,
            busy_worker,
            EndCause::Closed {},
            Source::Hook,
        );
        let (gone, gone_worker) = with_a_worker(&mut log, "gone", 3);
        log.turn(150, gone_worker);
        log.end(400, gone_worker, EndCause::Lost {}, Source::Hive);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.to_close(time(100 + hour)),
            [],
            "no run closes while a session of it has no end: {CLOSES}"
        );
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            BTreeMap::from([
                (busy.0, time(100 + hour + 50 + hour)),
                (gone.0, time(400 + hour)),
            ])
            .into_iter()
            .collect::<Vec<_>>(),
            "a run closes an hour after the last end of its sessions, a loss among them: {CLOSES}"
        );
        let taken = log.texts.len();
        log.run_ended(100 + hour, calm.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.run(calm.0).and_then(|run| run.end.clone()),
            None,
            "a close written while a worker runs does not stand: Tree::run_end in {ORDER}"
        );
        let taken = log.texts.len();
        log.end(500, calm_worker, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert!(
            follower
                .tree
                .to_close(time(100_000))
                .contains(&(calm.0, time(500 + hour))),
            "the worker's end closes the run an hour after it: {CLOSES}"
        );
    }

    /// A property, from `hive_core::strategy::config()`: for any log of one run that Hive opened,
    /// with workers in sessions of their own that go on and end or not, the end of the root's
    /// session among them, and a stop of the run by the person or none, taken in any order of
    /// arrival and in any batches, with the closes that the tree gives at any time of asking
    /// written after each batch, the run reads closed only where every session of it has an end
    /// that stands, and then at the `closes_at` of [`Tree::quiet`], and a run whose end is the stop
    /// is not quiet. Once every event has come, the times of `Tree::quiet` are those of the log
    /// taken in its order with no close: neither the order of arrival nor a close changes them.
    #[test]
    fn a_run_reads_closed_only_where_every_session_of_it_has_an_end() {
        use proptest::collection::vec;
        use proptest::prelude::{Just, Strategy, any};
        use proptest::test_runner::TestRunner;

        /// A session of the log: when it goes on, and how it ends, at a second and as lost or not.
        type Drawn = (Vec<u64>, Option<(u64, bool)>);
        let session = || {
            (
                vec(1..8_000_u64, 0..3),
                proptest::option::of((1..8_000_u64, any::<bool>())),
            )
        };
        let stop = proptest::option::of(1..8_000_u64);
        let drawn = (session(), vec(session(), 0..3), stop, any::<bool>()).prop_flat_map(
            |(root, workers, stop, launched)| {
                let mut log = Log::new();
                let texts = texts_of(&mut log, &root, &workers, stop, launched).1.len();
                let order: Vec<usize> = (0..texts).collect();
                (
                    Just((root, workers, stop, launched)),
                    Just(order).prop_shuffle(),
                    vec(proptest::option::of(0..12_000_u64), texts),
                )
            },
        );

        /// The texts of the log, and the run and the sessions of it.
        fn texts_of(
            log: &mut Log,
            root: &Drawn,
            workers: &[Drawn],
            stop: Option<u64>,
            launched: bool,
        ) -> (RunId, Vec<String>) {
            let ids = if launched {
                log.by_launch(0, 9)
            } else {
                log.by_hand(0, "drawn")
            };
            let mut all = vec![(ids, root)];
            for (number, worker) in (1..).zip(workers) {
                let worker_ids: Ids = (ids.0, agent_id(number), session_id(number));
                let hosted = (worker_ids.0, worker_ids.1);
                log.agent(1, hosted, Some(ids.1), "developer", Hosting::OwnSession);
                log.session(1, hosted, worker_ids.2);
                all.push((worker_ids, worker));
            }
            for (ids, (turns, end)) in all {
                for turn in turns {
                    log.turn(*turn, ids);
                }
                if let Some((at, lost)) = end {
                    let (cause, source) = if *lost {
                        (EndCause::Lost {}, Source::Hive)
                    } else {
                        (EndCause::Closed {}, Source::Hook)
                    };
                    log.end(*at, ids, cause, source);
                }
            }
            if let Some(stop) = stop {
                log.stopped(stop, ids.0);
            }
            (ids.0, log.texts.clone())
        }

        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |((root, workers, stop, launched), order, asks)| {
                let mut log = Log::new();
                let (run, texts) = texts_of(&mut log, &root, &workers, stop, launched);
                let mut follower = Follower::new();
                for (at, ask) in order.iter().zip(&asks) {
                    follower.take(core::slice::from_ref(&texts[*at]));
                    if let Some(ask) = ask {
                        for (closed, close) in follower.tree.to_close(time(*ask)) {
                            let second =
                                u64::try_from((close.unix_millis() - time(0).unix_millis()) / 1000)
                                    .expect("a close after the start of the test");
                            let taken = log.texts.len();
                            log.run_ended(second, closed, RunOutcome::Closed);
                            follower.take(&log.texts[taken..]);
                        }
                    }
                    let end = follower.tree.run(run).and_then(|run| run.end.clone());
                    if let Some(stopped) =
                        end.as_ref().filter(|end| end.outcome != RunOutcome::Closed)
                    {
                        proptest::prop_assert_eq!(
                            follower.tree.quiet(run),
                            None,
                            "a run whose end is the stop at {} is not quiet: {}",
                            stopped.at,
                            CLOSES
                        );
                    }
                    let closed = end.filter(|end| end.outcome == RunOutcome::Closed);
                    if let Some(closed) = &closed {
                        proptest::prop_assert_eq!(
                            follower.tree.quiet(run).map(|quiet| quiet.closes_at),
                            Some(closed.at),
                            "the close stands only at the time of Tree::quiet: {}",
                            CLOSES
                        );
                        for node in follower.tree.agents(run) {
                            for session in follower.tree.sessions(node.agent.id) {
                                proptest::prop_assert!(
                                    session.end.is_some(),
                                    "the run reads closed while {} has no end: {}",
                                    session.id,
                                    CLOSES
                                );
                            }
                        }
                    }
                }
                let mut in_order = Follower::new();
                in_order.take(&texts);
                proptest::prop_assert_eq!(
                    follower.tree.quiet(run),
                    in_order.tree.quiet(run),
                    "the order of arrival changes neither time of Tree::quiet: {}",
                    CLOSES
                );
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
    }

    /// A run that Hive opened is quiet from the last end that stands over every session of it,
    /// until a session of it goes on: `since` is that end, and `closes_at` is [`CLOSE_AFTER_MS`]
    /// after it, before the close and after it. A run with a session that has no end is not quiet,
    /// nor is a run in which Hive launched nothing, and the close that `Tree::to_close` gives is at
    /// `closes_at`.
    #[test]
    fn an_opened_run_is_quiet_from_the_last_end_of_its_sessions() {
        let hour = 3600;
        let mut log = Log::new();
        let (quiet, worker) = with_a_worker(&mut log, "quiet", 1);
        log.end(250, worker, EndCause::Closed {}, Source::Hook);
        let (open, _) = with_a_worker(&mut log, "open", 2);
        let (launched, coordinator) = (run_id(5), agent_id(5));
        log.run(0, launched, "launched");
        log.agent(
            0,
            (launched, coordinator),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        log.session(0, (launched, coordinator), session_id(5));
        log.ended(10, (launched, coordinator), session_id(5));
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        let mut follower = Follower::new();
        follower.take(&log.texts);
        let quiet_since = |second: u64| {
            Some(Quiet {
                since: time(second),
                closes_at: time(second + hour),
            })
        };
        assert_eq!(
            follower.tree.quiet(quiet.0),
            quiet_since(250),
            "a run is quiet from the last end of its sessions, the worker's after the root's: {CLOSES}"
        );
        assert_eq!(
            follower.tree.quiet(open.0),
            None,
            "a run is not quiet while a session of it has no end: {CLOSES}"
        );
        assert_eq!(
            follower.tree.quiet(launched),
            None,
            "a run that Hive made and in which it launched no session is never quiet: {CLOSES}"
        );
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(quiet.0, time(250 + hour))],
            "the close given is at closes_at: Tree::to_close in {ORDER}"
        );

        let taken = log.texts.len();
        log.run_ended(250 + hour, quiet.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.run(quiet.0).and_then(|run| run.end.clone()),
            Some(RunEnd {
                at: time(250 + hour),
                outcome: RunOutcome::Closed,
            })
        );
        assert_eq!(
            follower.tree.quiet(quiet.0),
            quiet_since(250),
            "both times hold after the close: {CLOSES}"
        );

        let taken = log.texts.len();
        log.turn(5000, worker);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.quiet(quiet.0),
            None,
            "a session that goes on takes both times back: {CLOSES}"
        );
        assert_eq!(
            follower.tree.run(quiet.0).and_then(|run| run.end.clone()),
            None,
            "and the close with them"
        );

        let taken = log.texts.len();
        log.end(5100, worker, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.quiet(quiet.0),
            quiet_since(5100),
            "the next last end gives both again: {CLOSES}"
        );
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(quiet.0, time(5100 + hour))]
        );
    }

    /// A run that a launch opened by itself closes as one that Hive opened around a session started
    /// by hand: an hour after the last end over every session of it, a worker's among them, with
    /// its root agent, and a session that goes on takes both back. The order of arrival changes
    /// none of it.
    #[test]
    fn a_run_that_a_launch_opened_closes_an_hour_after_the_last_end_of_its_sessions() {
        let hour = 3600;
        let mut log = Log::new();
        let ids = log.by_launch(0, 1);
        let worker: Ids = (ids.0, agent_id(2), session_id(2));
        let place = (worker.0, worker.1);
        log.agent(1, place, Some(ids.1), "developer", Hosting::OwnSession);
        log.begins(1, worker);
        log.session(1, place, worker.2);
        log.end(100, ids, EndCause::Closed {}, Source::Hook);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [],
            "the worker has no end: {CLOSES}"
        );

        let taken = log.texts.len();
        log.end(250, worker, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert_eq!(follower.tree.to_close(time(250 + hour - 1)), []);
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(ids.0, time(250 + hour))],
            "a run that a launch opened closes: Tree::launch_root in {ORDER}"
        );
        assert_eq!(
            follower.tree.end(ids.1),
            None,
            "its agent ends with the run and not before it"
        );

        let taken = log.texts.len();
        log.run_ended(250 + hour, ids.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        let end_of_run = |tree: &Tree| tree.run(ids.0).and_then(|run| run.end.clone());
        assert_eq!(
            end_of_run(&follower.tree),
            Some(RunEnd {
                at: time(250 + hour),
                outcome: RunOutcome::Closed,
            })
        );
        assert_eq!(
            follower.tree.end(ids.1),
            Some(AgentEnd {
                at: time(100),
                outcome: AgentOutcome::Closed,
            }),
            "the root agent ends with the run, at the end of its own session"
        );
        assert_eq!(follower.tree.to_close(time(100_000)), [], "it closes once");

        let taken = log.texts.len();
        log.turn(9000, ids);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            (end_of_run(&follower.tree), follower.tree.end(ids.1)),
            (None, None),
            "a session that goes on takes back the close and the end of the agent: Tree::taken_back in {ORDER}"
        );
        // The session is presumed lost, the run closes by that, and the import then brings the end.
        let taken = log.texts.len();
        log.end(9000, ids, EndCause::Lost {}, Source::Hive);
        log.run_ended(9000 + hour, ids.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert!(end_of_run(&follower.tree).is_some());
        let taken = log.texts.len();
        log.end(9100, ids, EndCause::Closed {}, Source::TranscriptImport);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            (
                end_of_run(&follower.tree),
                follower.tree.to_close(time(100_000))
            ),
            (None, vec![(ids.0, time(9100 + hour))]),
            "an end that comes late moves the close: {CLOSES}"
        );
        log.run_ended(9100 + hour, ids.0, RunOutcome::Closed);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    /// A close that a session took back stands no more, also where the run gets a plan after that:
    /// the run works, and ends with its goal or by a stop.
    #[test]
    fn a_plan_brings_back_no_close_that_a_session_took_back() {
        let mut log = Log::new();
        let ids = log.by_launch(0, 1);
        log.end(100, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(100 + 3600, ids.0, RunOutcome::Closed);
        log.turn(9000, ids);
        log.planned(9100, ids.0);
        log.turn(9200, ids);
        let mut follower = Follower::new();
        for text in &log.texts {
            follower.take(core::slice::from_ref(text));
        }
        let end = follower.tree.run(ids.0).and_then(|run| run.end.clone());
        assert_eq!(end, None, "Tree::taken_back in {ORDER}");
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    /// What makes a run one that closes by the hour no more takes the end of its root agent with it,
    /// whether it comes after the close or before the rest: a plan, an earlier launch in the run,
    /// and an earlier start of it with another shape.
    #[test]
    fn the_root_agent_ends_with_no_run_that_closes_by_the_hour_no_more() {
        for what in ["a plan", "an earlier launch", "an earlier start"] {
            let mut log = Log::new();
            let ids = log.by_launch(1000, 1);
            log.end(1100, ids, EndCause::Closed {}, Source::Hook);
            log.run_ended(1100 + 3600, ids.0, RunOutcome::Closed);
            let held = log.texts.len();
            match what {
                "a plan" => log.planned(9000, ids.0),
                "an earlier launch" => log.begins(500, (ids.0, agent_id(9), session_id(9))),
                _ => {
                    let data = run::Started {
                        project: log.project,
                        name: "other".parse().expect("a name"),
                        trigger: Trigger::Person,
                        parent: None,
                        step: None,
                        r#loop: None,
                        shape: None,
                        ticket: None,
                        owner: log.person,
                    };
                    let person = Actor::Person { person: log.person };
                    log.push(500, (ids.0, None, None), Some(person), data.into());
                }
            }
            let (closed, later) = log.texts.split_at(held);
            let mut after = Follower::new();
            after.take(closed);
            assert!(after.tree.end(ids.1).is_some(), "the agent ends: {ORDER}");
            after.take(later);
            assert_eq!(after.tree.end(ids.1), None, "after {what}: {ORDER}");
            let mut ahead = Follower::new();
            ahead.take(later);
            ahead.take(closed);
            assert!(after.tree == ahead.tree, "{what} first or last: {ORDER}");
        }
    }

    /// A second launch of a session, which continues no other as the first one did, makes its run
    /// one that a launch opened by itself, though it changes nothing of the session: the close of
    /// the run stands by the hour from then on, with the end of the root agent, and one that a
    /// session took back stands no more.
    #[test]
    fn a_second_launch_of_a_session_makes_its_run_and_its_root_agent_again() {
        for goes_on in [false, true] {
            let mut log = Log::new();
            let ids = (run_id(1), agent_id(1), session_id(1));
            log.run(0, ids.0, "launch-1");
            log.agent(0, (ids.0, ids.1), None, "coordinator", Hosting::OwnSession);
            log.launched(0, ids, session_id(9));
            log.session(0, (ids.0, ids.1), ids.2);
            log.end(100, ids, EndCause::Closed {}, Source::Hook);
            log.run_ended(100 + 3600, ids.0, RunOutcome::Closed);
            if goes_on {
                log.turn(9000, ids);
            }
            let held = log.texts.len();
            log.begins(9100, ids);
            let (first, second) = log.texts.split_at(held);
            let mut after = Follower::new();
            after.take(first);
            let ended = |follower: &Follower| {
                let run = follower.tree.run(ids.0).expect("the run");
                (run.end.is_some(), follower.tree.end(ids.1).is_some())
            };
            assert!(ended(&after).0, "the close of another run stands: {ORDER}");
            after.take(second);
            assert_eq!(
                ended(&after),
                (!goes_on, !goes_on),
                "goes on: {goes_on}: Tree::session_launched in {ORDER}"
            );
            let mut ahead = Follower::new();
            ahead.take(second);
            ahead.take(first);
            assert!(after.tree == ahead.tree, "goes on: {goes_on}: {ORDER}");
        }
    }

    /// The hour closes a run that a launch opened by itself and no other that Hive made: not one
    /// with a plan, whenever the plan came, one of another shape or trigger, one whose only launch
    /// continues a session, one whose first launched session is of a worker or of an agent that a
    /// template started, nor one that holds another end, which stands although a session of it goes
    /// on.
    #[test]
    fn no_other_run_that_hive_made_closes_by_the_hour() {
        let mut log = Log::new();
        let alone = log.by_launch(0, 1);
        let ahead = log.by_launch(0, 2);
        log.planned(0, ahead.0);
        let later = log.by_launch(0, 3);
        let stopped = log.by_launch(0, 4);
        let started = |shape, trigger, name: &str, log: &Log| run::Started {
            project: log.project,
            name: name.parse().expect("a name"),
            trigger,
            parent: None,
            step: None,
            r#loop: None,
            shape,
            ticket: None,
            owner: log.person,
        };
        let person = Actor::Person { person: log.person };
        let schedule = Actor::Schedule {
            schedule: "nightly-import".parse().expect("a name of a schedule"),
            project: None,
        };
        for (number, shape, trigger, actor) in [
            (5, None, Trigger::Person, person),
            (6, Some(Shape::OneAgent {}), Trigger::Schedule, schedule),
        ] {
            let ids: Ids = (run_id(number), agent_id(number), session_id(number));
            let data = started(shape, trigger, &format!("other-{number}"), &log);
            log.push(0, (ids.0, None, None), Some(actor), data.into());
            log.agent(0, (ids.0, ids.1), None, "coordinator", Hosting::OwnSession);
            log.begins(0, ids);
            log.session(0, (ids.0, ids.1), ids.2);
            log.end(100, ids, EndCause::Closed {}, Source::Hook);
        }
        // The one launch of this run continues a session, so it opened no run.
        let ids: Ids = (run_id(10), agent_id(10), session_id(10));
        log.run(0, ids.0, "carried-on");
        log.agent(0, (ids.0, ids.1), None, "coordinator", Hosting::OwnSession);
        log.launched(0, ids, session_id(99));
        log.session(0, (ids.0, ids.1), ids.2);
        log.end(100, ids, EndCause::Closed {}, Source::Hook);
        // The first launch of this run is of an agent that a template started, and an agent that none
        // started joined later.
        let ids: Ids = (run_id(11), agent_id(11), session_id(11));
        let joined: Ids = (ids.0, agent_id(12), session_id(12));
        log.run(0, ids.0, "of-a-template");
        log.templated(0, (ids.0, ids.1), "reviewer");
        log.agent(10, (ids.0, joined.1), None, "helper", Hosting::OwnSession);
        for (second, ids) in [(0, ids), (10, joined)] {
            log.begins(second, ids);
            log.session(second, (ids.0, ids.1), ids.2);
            log.end(100, ids, EndCause::Closed {}, Source::Hook);
        }
        // The root of this run stands in no session that Hive launched, and its worker does.
        let (run, root, worker) = (run_id(7), agent_id(7), agent_id(8));
        log.run(0, run, "hosted");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        log.agent(0, (run, worker), Some(root), "worker", Hosting::OwnSession);
        let of_worker: Ids = (run, worker, session_id(8));
        log.begins(0, of_worker);
        log.session(0, (run, worker), of_worker.2);
        log.end(100, of_worker, EndCause::Closed {}, Source::Hook);

        for ids in [alone, ahead, later, stopped] {
            log.end(100, ids, EndCause::Closed {}, Source::Hook);
        }
        log.stopped(200, stopped.0);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let close = time(100 + 3600);
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(alone.0, close), (later.0, close)],
            "Tree::launch_root in {ORDER}"
        );

        let taken = log.texts.len();
        log.planned(300, later.0);
        log.turn(400, stopped);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(alone.0, close)],
            "a run that gets a plan ends with its goal: Tree::has_plan in {ORDER}"
        );
        assert_eq!(
            follower
                .tree
                .run(stopped.0)
                .and_then(|run| run.end.clone())
                .map(|end| end.outcome),
            Some(RunOutcome::Stopped),
            "a stop of a run that Hive made stands whatever goes on: Tree::taken_back in {ORDER}"
        );
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    /// A run that Hive opened and that a person stopped is not quiet while the stop stands: no
    /// close of the hour comes to it, so `Tree::quiet` gives nothing, `Tree::to_close` gives no
    /// close of it, and its end is the stop, whatever the order of arrival. A close of it that came
    /// all the same gives way to the stop. A session that goes on after the stop takes the stop
    /// back, as it takes back any end of such a run, and the run is quiet again from the next last
    /// end of its sessions.
    #[test]
    fn an_opened_run_that_was_stopped_is_not_quiet() {
        /// Where the end of a run is read.
        const RUN_END: &str = "Tree::run_end in crates/hive-store/src/projections/tree/mod.rs";

        let hour = 3600;
        let mut log = Log::new();
        let (stopped, worker) = with_a_worker(&mut log, "stopped", 1);
        log.end(250, worker, EndCause::Closed {}, Source::Hook);
        log.stopped(300, stopped.0);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        let stop = Some(RunEnd {
            at: time(300),
            outcome: RunOutcome::Stopped,
        });

        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.quiet(stopped.0),
            None,
            "a run that was stopped is not quiet: {CLOSES}"
        );
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [],
            "and no close of the hour comes to it: {CLOSES}"
        );
        assert_eq!(
            follower.tree.run(stopped.0).and_then(|run| run.end.clone()),
            stop,
            "its end is the stop"
        );

        let taken = log.texts.len();
        log.run_ended(250 + hour, stopped.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        assert_eq!(
            follower.tree.run(stopped.0).and_then(|run| run.end.clone()),
            stop,
            "a close that came all the same gives way to the stop: {RUN_END}"
        );
        assert_eq!(follower.tree.quiet(stopped.0), None);

        let taken = log.texts.len();
        log.turn(5000, worker);
        log.end(5100, worker, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.quiet(stopped.0),
            Some(Quiet {
                since: time(5100),
                closes_at: time(5100 + hour),
            }),
            "a session that goes on after the stop takes it back, and the run is quiet from the next last end: {CLOSES}"
        );
        assert_eq!(
            follower.tree.to_close(time(100_000)),
            [(stopped.0, time(5100 + hour))]
        );
    }

    /// The root agent of a run that Hive opened ends with the close of its run: `closed`, at the
    /// last end of its sessions, in `Tree::end` and in its record alike, and the close that is
    /// taken back takes that end back. The time of the agent, read as the API reads it (`agent_time`
    /// of `crates/hive-api/src/server/views.rs`, from `Tree::started_at` to `Tree::end` or to the
    /// time of the answer), stops at that end.
    #[test]
    fn the_root_agent_of_a_closed_opened_run_ends_with_it() {
        let mut log = Log::new();
        let ids = log.by_hand(0, "adopted");
        log.turn(5, ids);
        log.end(10, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(10 + 3600, ids.0, RunOutcome::Closed);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let closed = Some(AgentEnd {
            at: time(10),
            outcome: AgentOutcome::Closed,
        });
        let record = |follower: &Follower| {
            follower
                .tree
                .agent(ids.1)
                .and_then(|node| node.agent.end.clone())
        };
        // The time of an agent as the API reads it at a time of answer.
        let time_at = |follower: &Follower, second: u64| {
            let from = follower.tree.started_at(ids.1).expect("the agent started");
            let until = follower.tree.end(ids.1).map_or(time(second), |end| end.at);
            until.unix_millis() - from.unix_millis()
        };
        assert_eq!(
            follower.tree.end(ids.1),
            closed,
            "the root agent ends with the close of its run: Tree::closed_with_run in {ORDER}"
        );
        assert_eq!(record(&follower), closed, "and so does its record");
        assert_eq!(
            time_at(&follower, 100_000),
            10_000,
            "its time stops at its end"
        );

        let taken = log.texts.len();
        log.resumed(5000, ids, None);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.run(ids.0).and_then(|run| run.end.clone()),
            None
        );
        assert_eq!(
            follower.tree.end(ids.1),
            None,
            "a close taken back takes the end of the root agent back"
        );
        assert_eq!(record(&follower), None);
        assert_eq!(time_at(&follower, 6000), 6_000_000, "its time runs again");

        let taken = log.texts.len();
        log.end(6000, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(6000 + 3600, ids.0, RunOutcome::Closed);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            follower.tree.end(ids.1),
            Some(AgentEnd {
                at: time(6000),
                outcome: AgentOutcome::Closed,
            }),
            "the next close ends the agent at the next last end of its sessions"
        );
    }

    /// The end of a run that Hive made stands: a resume of its session by hand after the end of the
    /// run, and a session by hand that joins a session of the run through its lineage, run again
    /// under a run that has ended, and each session reads its own state. A close of a run that Hive
    /// opened around such a joined session, written before the join was known, does not end the run
    /// that Hive made.
    #[test]
    fn the_end_of_a_run_that_hive_made_stands() {
        let met = Some(RunEnd {
            at: time(11),
            outcome: RunOutcome::Met,
        });
        // A run that Hive made, whose session ended at 10 and whose run ended at 11; the person
        // resumes the session by hand at 20, and it ends again at 30.
        let mut log = Log::new();
        let made: Ids = (run_id(7), agent_id(7), session_id(7));
        log.run(0, made.0, "made");
        log.agent(
            0,
            (made.0, made.1),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        log.session(0, (made.0, made.1), made.2);
        log.ended(10, (made.0, made.1), made.2);
        log.run_ended(11, made.0, RunOutcome::Met);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        let run_end = |follower: &Follower, run: RunId| {
            follower.tree.run(run).and_then(|run| run.end.clone())
        };
        let session_end = |follower: &Follower, ids: Ids| {
            follower
                .tree
                .sessions(ids.1)
                .iter()
                .find(|session| session.id == ids.2)
                .and_then(|session| session.end.clone())
        };
        assert_eq!(run_end(&follower, made.0), met);
        let taken = log.texts.len();
        log.resumed(20, made, None);
        follower.take(&log.texts[taken..]);
        assert_eq!(
            run_end(&follower, made.0),
            met,
            "a resume by hand takes back no end of a run that Hive made: Tree::run_end in {ORDER}"
        );
        assert_eq!(session_end(&follower, made), None, "the session runs again");
        let taken = log.texts.len();
        log.end(30, made, EndCause::Closed {}, Source::Hook);
        follower.take(&log.texts[taken..]);
        assert_eq!(run_end(&follower, made.0), met);
        assert_eq!(
            session_end(&follower, made).map(|end| end.at),
            Some(time(30))
        );
        assert_eq!(follower.tree.to_close(time(100_000)), []);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);

        // A run that Hive made, whose session the harness named, ended; a session by hand joins
        // it through its lineage and goes on. The ingest closed the run that it opened around the
        // session by hand before the join was known.
        let mut log = Log::new();
        let (run, agent) = (run_id(8), agent_id(8));
        log.run(0, run, "launched");
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        let named = log.named(0, (run, agent), "launched", false);
        log.ended(10, (run, agent), named);
        log.run_ended(11, run, RunOutcome::Met);
        let by_hand = log.by_hand(20, "by-hand");
        log.turn(25, by_hand);
        log.end(30, by_hand, EndCause::Closed {}, Source::Hook);
        log.run_ended(30 + 3600, by_hand.0, RunOutcome::Closed);
        let continues = on(None, None, Some(&[(DerivedHow::Resumed, "launched")]));
        log.report(31, by_hand, Source::TranscriptImport, continues);
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
        let mut follower = Follower::new();
        follower.take(&log.texts);
        assert_eq!(
            follower.tree.run(by_hand.0).map(|shown| shown.id),
            Some(run),
            "the run around the session by hand is absorbed"
        );
        assert_eq!(
            run_end(&follower, run),
            Some(RunEnd {
                at: time(11),
                outcome: RunOutcome::Met,
            }),
            "a session by hand that joins a run that Hive made takes back no end of it, and the close of the absorbed run does not end it: Tree::run_end in {ORDER}"
        );
        assert_eq!(follower.tree.to_close(time(100_000)), []);
    }

    /// A run that Hive made ends met and then failed at one second, and the run that Hive opened
    /// around a session by hand that continues a session of it, and so is absorbed into it, ends
    /// met at that second after both. The end shown is the absorbed one, equal by value to the
    /// earlier end of the run itself and not to its latest. A turn of the session by hand later
    /// takes the absorbed end back, so the failed end stands: whether the turn comes after the
    /// ends, before them or in one batch with them, in every order of arrival, and in a record
    /// that is what its facts make now.
    #[test]
    fn an_absorbed_end_equal_to_an_earlier_end_of_a_made_run_gives_way() {
        let mut log = Log::new();
        let run = RunId::new(time(0), wide(31, 1));
        let root = AgentId::new(time(0), wide(32, 1));
        log.run(0, run, "made");
        log.agent(0, (run, root), None, "coordinator", Hosting::OwnSession);
        log.named(1, (run, root), "made-first", false);
        let by_hand = log.by_hand(5, "by-hand-second");
        let resumed = [(DerivedHow::Resumed, "made-first")];
        log.report(6, by_hand, Source::Hook, on(None, None, Some(&resumed)));
        log.run_ended(100, run, RunOutcome::Met);
        log.run_ended(100, run, RunOutcome::Failed);
        log.run_ended(100, by_hand.0, RunOutcome::Met);
        let ends = log.texts.len();
        log.turn(200, by_hand);
        let failed = Some(RunEnd {
            at: time(100),
            outcome: RunOutcome::Failed,
        });
        let turn_first: Vec<String> = log.texts[ends..]
            .iter()
            .chain(&log.texts[..ends])
            .cloned()
            .collect();
        for (texts, cut, how) in [
            (&log.texts, ends, "the turn after the ends"),
            (&turn_first, log.texts.len() - ends, "the turn first"),
            (&log.texts, log.texts.len(), "one batch"),
        ] {
            let mut follower = Follower::new();
            follower.take(&texts[..cut]);
            follower.take(&texts[cut..]);
            let tree = &follower.tree;
            assert_eq!(
                tree.run(by_hand.0).map(|shown| shown.id),
                Some(run),
                "{how}: the run around the session by hand is absorbed"
            );
            assert_eq!(
                tree.run(run).and_then(|shown| shown.end.clone()),
                failed,
                "{how}: the latest end of the run that Hive made stands: Tree::stays in {ORDER}"
            );
            assert_eq!(
                tree.run(run).cloned(),
                tree.run_record(run),
                "{how}: the record of the run is what its facts make now: Tree::stays in {ORDER}"
            );
        }
        check_order_of_arrival(store, Tree::default, Tree::clone, &log.texts);
    }

    /// What the maps that the tree keeps as the events come hold, read by a scan of what they
    /// replace: the runs and the agents that each absorbed, and the sessions that name each
    /// workspace by their starts that stand and by the placements set in them.
    #[expect(
        clippy::type_complexity,
        reason = "the three maps of the tree, each named where it is read"
    )]
    fn scanned(
        tree: &Tree,
    ) -> (
        BTreeMap<RunId, BTreeSet<RunId>>,
        BTreeMap<AgentId, BTreeSet<AgentId>>,
        BTreeMap<WorkspaceId, BTreeSet<SessionId>>,
    ) {
        let mut runs: BTreeMap<RunId, BTreeSet<RunId>> = BTreeMap::new();
        for (from, into) in tree.absorbed_runs.iter() {
            runs.entry(*into).or_default().insert(*from);
        }
        let mut agents: BTreeMap<AgentId, BTreeSet<AgentId>> = BTreeMap::new();
        for (from, into) in &tree.absorbed {
            agents.entry(*into).or_default().insert(*from);
        }
        let mut named: BTreeMap<WorkspaceId, BTreeSet<SessionId>> = BTreeMap::new();
        for (session, (_, start)) in tree.session_starts.iter() {
            named
                .entry(start.placement.workspace())
                .or_default()
                .insert(*session);
        }
        for (session, placed) in &tree.placed {
            for placed in placed.values() {
                named
                    .entry(placed.placement.workspace())
                    .or_default()
                    .insert(*session);
            }
        }
        (runs, agents, named)
    }

    /// A property, from `hive_core::strategy::config()`: on a log of sessions by hand, each of which
    /// may continue an earlier one through its lineage, may have a second start in another
    /// workspace and may be resumed in another workspace, taken in any order of arrival, the maps
    /// that the tree keeps as the events come equal what a scan of what they replace gives, after
    /// every event.
    #[test]
    fn the_maps_of_the_tree_equal_the_scans_that_they_replace() {
        use proptest::collection::vec;
        use proptest::prelude::{Just, Strategy, any};
        use proptest::test_runner::TestRunner;

        /// A session of the log: the earlier session that it continues, a workspace of a second
        /// start, and a workspace that a resume sets.
        type Drawn = (Option<usize>, Option<u8>, Option<u8>);
        fn texts_of(drawn: &[Drawn]) -> Vec<String> {
            let mut log = Log::new();
            let workspace = |number: u8| WorkspaceId::new(time(0), random(8, number));
            for (at, (continues, again, resumed)) in drawn.iter().enumerate() {
                let second = u64::try_from(at).expect("a few") * 100;
                let ids = log.by_hand(second, &format!("s{at}"));
                if let Some(before) = continues.filter(|before| *before < at) {
                    let lineage = [(DerivedHow::Resumed, format!("s{before}"))];
                    let lineage: Vec<(DerivedHow, &str)> = lineage
                        .iter()
                        .map(|(how, id)| (*how, id.as_str()))
                        .collect();
                    log.report(
                        second + 1,
                        ids,
                        Source::Hook,
                        on(None, None, Some(&lineage)),
                    );
                }
                if let Some(number) = again {
                    // A session that Hive launched in a run of its own, whose two starts name two
                    // workspaces: the earlier, which stands, comes second in the log.
                    let made = u8::try_from(at + 1).expect("a few");
                    let (run, agent, session) = (run_id(made), agent_id(made), session_id(made));
                    log.run(second, run, &format!("made-{at}"));
                    log.agent(
                        second,
                        (run, agent),
                        None,
                        "coordinator",
                        Hosting::OwnSession,
                    );
                    for (start, number) in [(second + 2, 1), (second + 1, *number)] {
                        let data = session::Started {
                            harness: log.harness.clone(),
                            workspace: workspace(number),
                            harness_id: None,
                        };
                        log.push(start, (run, Some(agent), Some(session)), None, data.into());
                    }
                }
                if let Some(number) = resumed {
                    let mut placement = log.observed(None, None).into_fields();
                    if let PlacementFields::Observed { workspace: at, .. } = &mut placement {
                        *at = workspace(*number);
                    }
                    let placement = Placement::new(placement).expect("a placement");
                    log.resumed(second + 50, ids, Some(placement));
                }
            }
            log.texts
        }
        let drawn = vec(
            (
                proptest::option::of(0..6_usize),
                proptest::option::of(1..4_u8),
                proptest::option::of(1..4_u8),
            ),
            1..6,
        )
        .prop_flat_map(|drawn| {
            let texts = texts_of(&drawn).len();
            let order: Vec<usize> = (0..texts).collect();
            (Just(drawn), Just(order).prop_shuffle(), any::<bool>())
        });
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |(drawn, order, whole)| {
                let texts = texts_of(&drawn);
                let mut follower = Follower::new();
                if whole {
                    follower.take(&texts);
                }
                for at in order {
                    follower.take(core::slice::from_ref(&texts[at]));
                    let tree = &follower.tree;
                    let maps = (
                        tree.absorbed_from.0.clone(),
                        tree.absorbed_into.0.clone(),
                        tree.named_at.0.clone(),
                    );
                    proptest::prop_assert_eq!(maps, scanned(tree), "{}", ORDER);
                }
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
    }

    /// The folders that the records of the tests of the cost resolved to.
    const SHOP: &str = "/srv/shop";
    const BAY: &str = "/srv/bay";

    /// A workspace of the tests by its number: the first is the workspace of every start of a
    /// session that the log writes without one.
    fn workspace(number: u8) -> WorkspaceId {
        WorkspaceId::new(time(0), random(8, number))
    }

    /// The entries that the tree visits as it takes the texts `measured`, after the texts
    /// `before`: the count of the test of the cost ([`visited`]).
    fn visits(before: &[String], measured: &[String]) -> u64 {
        let mut follower = Follower::new();
        follower.take(before);
        VISITED.with(|visited| visited.set(0));
        follower.take(measured);
        VISITED.with(core::cell::Cell::get)
    }

    /// The double of a size costs no more than a little over the double: in line with the size.
    fn in_line(small: u64, double: u64) -> bool {
        double * 8 <= small * 17
    }

    impl Log {
        /// The record of a workspace of the node of the log, on Linux, of a folder as reported and
        /// the folder that it resolved to: two records that resolved to one folder are two
        /// spellings of it, one place.
        fn record(
            &mut self,
            second: u64,
            workspace: WorkspaceId,
            (reported, resolved): (&str, &str),
        ) {
            let folder = |text: &str| Folder::new(text).expect("a folder");
            let data = workspace::Recorded {
                workspace,
                system: System::Linux,
                folder: folder(reported),
                resolved: Some(folder(resolved)),
                source: None,
                checkout: None,
                repository: None,
            };
            self.made += 1;
            let at = time(second);
            let fields = EventFields {
                id: EventId::new(at, wide(7, self.made)),
                at,
                node: self.node,
                source: Source::Hive,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: data.into(),
            };
            let event = Event::new(fields).expect("the event keeps the rules of its kind");
            self.texts
                .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        }

        /// A session started by hand, as [`Log::by_hand`] writes it, in the workspace given.
        fn by_hand_in(&mut self, second: u64, harness_id: &str, workspace: WorkspaceId) -> Ids {
            let id = ExternalId::from_reported(harness_id).expect("an id");
            let session = SessionId::derived(&self.harness, None, &id);
            let (run, agent) = (RunId::derived(session), AgentId::derived(session));
            self.run(second, run, &format!("session-{harness_id}"));
            self.agent(second, (run, agent), None, "root", Hosting::OwnSession);
            let data = session::Started {
                harness: self.harness.clone(),
                workspace,
                harness_id: Some(id),
            };
            self.push(second, (run, Some(agent), Some(session)), None, data.into());
            (run, agent, session)
        }

        /// A chain of continued generations: sessions by hand of the ids `<prefix><n>`, each of
        /// which continues the one before it by its lineage, has a turn and ends, from the second
        /// `from` on, in the workspace that `at` gives for each. The index of the first text of
        /// its last generation.
        fn chain(
            &mut self,
            prefix: &str,
            from: u64,
            generations: u64,
            at: impl Fn(u64) -> WorkspaceId,
        ) -> usize {
            let mut last = self.texts.len();
            for n in 0..generations {
                last = self.texts.len();
                let second = from + n * 100;
                let ids = self.by_hand_in(second, &format!("{prefix}{n}"), at(n));
                if n > 0 {
                    let before = format!("{prefix}{}", n - 1);
                    let resumed = [(DerivedHow::Resumed, before.as_str())];
                    self.report(
                        second + 1,
                        ids,
                        Source::Hook,
                        on(None, None, Some(&resumed)),
                    );
                }
                self.turn(second + 2, ids);
                self.end(second + 50, ids, EndCause::Closed {}, Source::Hook);
            }
            last
        }

        /// A run that Hive made, with a coordinator and `workers` workers, each in a session of
        /// its own, every session ended and the run ended `met`: the ids of the coordinator and
        /// its session. Each number of `made` gives other ids.
        fn made_run(&mut self, second: u64, made: u32, workers: u32) -> Ids {
            let run = RunId::new(time(0), wide(21, made));
            let root = (
                run,
                AgentId::new(time(0), wide(22, made)),
                SessionId::new(time(0), wide(23, made)),
            );
            self.run(second, run, "made");
            self.agent(
                second,
                (run, root.1),
                None,
                "coordinator",
                Hosting::OwnSession,
            );
            self.session(second, (run, root.1), root.2);
            for n in 0..workers {
                let number = made * 10_000 + n;
                let agent = AgentId::new(time(0), wide(24, number));
                let session = SessionId::new(time(0), wide(25, number));
                let at = second + u64::from(n) + 1;
                self.agent(
                    at,
                    (run, agent),
                    Some(root.1),
                    &format!("worker-{n}"),
                    Hosting::OwnSession,
                );
                self.session(at, (run, agent), session);
                self.ended(at + 1, (run, agent), session);
            }
            let ended = second + u64::from(workers) + 10;
            self.ended(ended, (run, root.1), root.2);
            self.run_ended(ended + 1, run, RunOutcome::Met);
            root
        }
    }

    /// The test of the cost, its first part: the entries that the tree visits for the last
    /// generation of a chain stay the same where the log grows by what that generation does not
    /// rest on: runs that Hive made, other chains, and sessions by hand of the same place. With
    /// `place`, the records of two spellings of one folder make one place of the workspaces of the
    /// chain and of those sessions, and the texts measured add a record of a third spelling of it
    /// and the earliest start in a second place of two spellings: so a start or a record that made
    /// every session of its place again, or a walk over the sessions of every workspace, would
    /// show in the count.
    fn the_last_generation_of_a_fixed_chain(unrelated: u32, place: bool) -> u64 {
        let mut log = Log::new();
        let at = |n: u64| {
            if place && n % 2 == 1 {
                workspace(2)
            } else {
                workspace(1)
            }
        };
        if place {
            log.record(0, workspace(1), ("/srv/shop", SHOP));
            log.record(0, workspace(2), ("/srv/./shop", SHOP));
            // A second place, of a session late in it, and a session late in a spelling of the
            // first place that comes to it with the record that the event measured makes.
            log.record(0, workspace(5), ("/srv/bay", BAY));
            log.record(0, workspace(6), ("/srv/./bay", BAY));
            log.by_hand_in(30_000_000, "late-bay", workspace(5));
            log.by_hand_in(30_000_000, "late-shop", workspace(3));
        }
        for u in 0..unrelated {
            let second = 10 + u64::from(u) * 1000;
            let ids = log.by_hand_in(second, &format!("u{u}"), at(u64::from(u)));
            log.turn(second + 2, ids);
            log.end(second + 50, ids, EndCause::Closed {}, Source::Hook);
            log.chain(&format!("c{u}-"), second + 100, 3, at);
            log.made_run(second + 500, u, 2);
        }
        let last = log.chain("g", 10_000_000, 20, at);
        if place {
            // A record of a third spelling of the first place, which changes how no workspace of
            // it shows but the third, and the earliest start in the second place, which changes
            // how every workspace of that place shows.
            log.record(20_000_000, workspace(3), ("/srv/shop/", SHOP));
            log.by_hand_in(5, "first-bay", workspace(6));
        }
        visits(&log.texts[..last], &log.texts[last..])
    }

    /// The tree takes an event in a time that does not grow with the log, with other runs or with
    /// the sessions of its place: the count for the last generation of one fixed chain is the same
    /// beside no other runs, beside 10 and beside 40 runs that Hive made, chains and sessions by
    /// hand, with each part in one place of two spellings and without it. A walk of a whole map of
    /// the tree, put back wherever it is written, makes the count grow with them.
    #[test]
    fn an_event_costs_the_same_beside_what_it_does_not_rest_on() {
        for place in [false, true] {
            let alone = the_last_generation_of_a_fixed_chain(0, place);
            assert!(alone > 0, "the count is read");
            for unrelated in [10, 40] {
                assert_eq!(
                    the_last_generation_of_a_fixed_chain(unrelated, place),
                    alone,
                    "the count for the last generation of a chain beside {unrelated} unrelated \
                     runs, chains and sessions, in one place: {place}: {ORDER}"
                );
            }
        }
    }

    /// The entries visited for the last generation of a chain of continued generations, which
    /// stand as sessions of one agent: they grow in line with the chain, the double of a chain
    /// costing no more than a little over the double, in one place of two spellings and without.
    #[test]
    fn an_event_costs_in_line_with_the_sessions_of_its_agent() {
        for place in [false, true] {
            let cost = |generations: u64| {
                let mut log = Log::new();
                if place {
                    log.record(0, workspace(1), ("/srv/shop", SHOP));
                    log.record(0, workspace(2), ("/srv/./shop", SHOP));
                }
                let at = |n: u64| workspace(if place { 1 + u8::from(n % 2 == 1) } else { 1 });
                let last = log.chain("g", 100, generations, at);
                visits(&log.texts[..last], &log.texts[last..])
            };
            let (small, double) = (cost(50), cost(100));
            assert!(
                in_line(small, double),
                "a chain of 50 and of 100 generations, in one place: {place}: {small} and \
                 {double} entries: {ORDER}"
            );
        }
    }

    /// The entries visited for the last worker of a run, its start, the start of its session, a
    /// turn and the end, grow in line with the workers of the run, with names that differ and with
    /// one name for all, whose numbers the tree gives in one pass.
    #[test]
    fn an_event_costs_in_line_with_the_agents_of_its_run() {
        for one_name in [false, true] {
            let cost = |workers: u32| {
                let mut log = Log::new();
                let root = log.by_hand(0, "root");
                let mut last = 0;
                for n in 0..workers {
                    last = log.texts.len();
                    let agent = AgentId::new(time(0), wide(11, n));
                    let session = SessionId::new(time(0), wide(12, n));
                    let second = u64::from(n) * 10 + 1;
                    let name = if one_name {
                        "explore".to_owned()
                    } else {
                        format!("explore-{n}x")
                    };
                    log.agent(
                        second,
                        (root.0, agent),
                        Some(root.1),
                        &name,
                        Hosting::OwnSession,
                    );
                    log.session(second, (root.0, agent), session);
                    log.turn(second + 1, (root.0, agent, session));
                    log.end(
                        second + 5,
                        (root.0, agent, session),
                        EndCause::Closed {},
                        Source::Hook,
                    );
                }
                visits(&log.texts[..last], &log.texts[last..])
            };
            let (small, double) = (cost(60), cost(120));
            assert!(
                in_line(small, double),
                "60 and 120 workers, of one name: {one_name}: {small} and {double} entries: \
                 Tree::address in {ORDER}"
            );
        }
    }

    /// An event that changes no start, no session and no end of its run costs the same however
    /// many agents the run holds: a call of a tool in a session that goes on by hand after the end
    /// of a run that Hive made, whose end stands whatever goes on, a report on that session and a
    /// placement that Hive decided for it at the level `enforce`, in runs of 20 and of 40 workers.
    #[test]
    fn an_event_that_changes_no_end_reads_no_agent_of_its_run() {
        let cost = |workers: u32| {
            let mut log = Log::new();
            let root = log.made_run(0, 1, workers);
            log.resumed(1000, root, None);
            log.turn(1001, root);
            let last = log.texts.len();
            log.call(1002, root);
            log.report(1003, root, Source::Hook, on(Some("opus"), None, None));
            let chosen = log.chosen(None, None, "model-one");
            log.decided(1004, root, chosen, Level::Enforce);
            visits(&log.texts[..last], &log.texts[last..])
        };
        assert_eq!(
            cost(20),
            cost(40),
            "a call, a report and a placement in a session of a run of 20 and of 40 workers: \
             Tree::take_going_on, Tree::session_reported and Tree::placement_decided in {ORDER}"
        );
    }

    /// Where the addresses kept as the starts come are given, for the messages of the tests.
    const NUMBERS: &str = "Tree::address and Numbering::insert in \
                           crates/hive-store/src/projections/tree/numbers.rs";

    /// The rule of the module doc, "The address of an agent", written plainly and apart from the
    /// code of the tree: by the time of the starts and then by the ids of their agents, the first
    /// start of each name keeps it, and each after it takes the first `<name>-<n>` from 2 on, cut
    /// to the longest name, that no agent of the run holds yet, where every name that a start
    /// states is held from the outset. A name that finds no such number is kept.
    fn by_the_rule(mut starts: Vec<Start>) -> BTreeMap<AgentId, AgentName> {
        fn numbered(name: &AgentName, number: usize) -> Option<AgentName> {
            let suffix = format!("-{number}");
            let keep = hive_core::name::MAX_LEN.checked_sub(suffix.len())?;
            let cut: String = name.as_str().chars().take(keep).collect();
            format!("{cut}{suffix}").parse().ok()
        }
        starts.sort();
        let mut held: BTreeSet<AgentName> = starts.iter().map(|(.., name)| name.clone()).collect();
        let mut seen = BTreeSet::new();
        let mut addresses = BTreeMap::new();
        for (_, id, name) in &starts {
            let address = if seen.insert(name.clone()) {
                name.clone()
            } else {
                let found = (2..100_000)
                    .filter_map(|number| numbered(name, number))
                    .find(|address| !held.contains(address));
                found.unwrap_or_else(|| name.clone())
            };
            held.insert(address.clone());
            addresses.insert(*id, address);
        }
        addresses
    }

    /// Each agent of each run that stands as itself, with the name that its record holds, the
    /// address that the rule gives it now ([`by_the_rule`]), and the address that the full pass
    /// over its run gives it now ([`Numbering::full`]).
    fn beside_the_rule(
        tree: &Tree,
    ) -> Vec<(AgentId, Option<AgentName>, Option<AgentName>, AgentName)> {
        let runs: Vec<RunId> = tree
            .of_run
            .keys()
            .copied()
            .filter(|run| tree.run_as(*run) == *run)
            .collect();
        runs.into_iter()
            .flat_map(|run| {
                let rule = by_the_rule(tree.starts_of(run));
                Numbering::full(tree.starts_of(run))
                    .0
                    .into_iter()
                    .map(move |(id, full)| (id, rule.get(&id).cloned(), full))
            })
            .map(|(id, rule, full)| {
                let holds = tree.agents.get(&id).map(|node| node.agent.name.clone());
                (id, holds, rule, full)
            })
            .collect()
    }

    /// A property, from `hive_core::strategy::config()`: on a log of two sessions by hand, the
    /// second of which starts a second after the first and may continue it, so that its run is
    /// absorbed into the run of the first, and of a run that Hive made, with workers in each whose
    /// names are drawn from a few that clash (a name and its own number, and the longest names,
    /// whose numbers are cut to one address), at seconds drawn so that starts share a time, some
    /// with a second start of another name, time and run, so that an agent moves between runs, a
    /// session of their own and an end, and with a stop of one of the runs, taken in any order of
    /// arrival, or in the order of their times with any of them held back to the end, as the spool
    /// holds the hooks of a daemon that restarts, so that most starts land before others, and in
    /// any batches: after each batch every agent of every run that stands holds the address that
    /// the rule gives it ([`by_the_rule`]), and so does the full pass over its run; once every
    /// event has come, the tree, with what it keeps of the numbers of each run, equals the tree of
    /// the log taken whole.
    #[test]
    fn the_addresses_kept_as_the_starts_come_equal_those_of_the_full_pass() {
        use proptest::collection::vec;
        use proptest::prelude::{Just, Strategy, any};
        use proptest::test_runner::TestRunner;

        /// A worker: the run that its start names (the two sessions by hand, then the run that
        /// Hive made), its name, the second of its start, whether it has a session of its own, a
        /// second start at a second, of a name and in a run, and the second of its end.
        type Worker = (
            usize,
            usize,
            u64,
            bool,
            Option<(u64, usize, usize)>,
            Option<u64>,
        );
        /// The log: the second at which the second session says that it continues the first, the
        /// workers, and a stop of a run at a second.
        type Drawn = (Option<u64>, Vec<Worker>, Option<(usize, u64)>);

        fn names() -> [String; 6] {
            [
                "explore".to_owned(),
                "explore-2".to_owned(),
                "review".to_owned(),
                "a".repeat(hive_core::name::MAX_LEN),
                format!("{}b", "a".repeat(hive_core::name::MAX_LEN - 1)),
                format!("{}-2", "a".repeat(hive_core::name::MAX_LEN - 2)),
            ]
        }

        /// The texts of the log, the workers by the seconds of their starts.
        fn texts_of((continues, workers, stop): &Drawn) -> Vec<String> {
            let mut workers = workers.clone();
            workers.sort_by_key(|(_, _, at, ..)| *at);
            let names = names();
            let mut log = Log::new();
            let first = log.by_hand(0, "s0");
            let second = log.by_hand(1, "s1");
            let made = (run_id(1), agent_id(1));
            log.run(0, made.0, "made");
            log.agent(0, made, None, "coordinator", Hosting::OwnSession);
            let roots = [(first.0, first.1), (second.0, second.1), made];
            if let Some(at) = continues {
                let lineage = [(DerivedHow::Resumed, "s0")];
                log.report(
                    *at,
                    second,
                    Source::Hook,
                    on(None, None, Some(&lineage[..])),
                );
            }
            for (number, (run, name, at, own, again, end)) in (10_u8..).zip(&workers) {
                let (run, root) = roots[*run];
                let hosted = (run, agent_id(number));
                let hosting = if *own {
                    Hosting::OwnSession
                } else {
                    Hosting::InSession
                };
                log.agent(*at, hosted, Some(root), &names[*name], hosting);
                if let Some((at, name, run)) = again {
                    let (run, root) = roots[*run];
                    log.agent(*at, (run, hosted.1), Some(root), &names[*name], hosting);
                }
                if *own {
                    log.session(*at, hosted, session_id(number));
                }
                if let Some(end) = end {
                    log.finished(*end, hosted);
                    if *own {
                        log.ended(*end, hosted, session_id(number));
                    }
                }
            }
            if let Some((run, at)) = stop {
                log.stopped(*at, roots[*run].0);
            }
            log.texts
        }

        let worker = (
            0..3_usize,
            0..6_usize,
            1..30_u64,
            any::<bool>(),
            proptest::option::of((1..30_u64, 0..6_usize, 0..3_usize)),
            proptest::option::of(30..60_u64),
        );
        let drawn = (
            proptest::option::of(1..40_u64),
            vec(worker, 0..14),
            proptest::option::of((0..3_usize, 1..60_u64)),
        )
            .prop_flat_map(|drawn| {
                let texts = texts_of(&drawn).len();
                let order: Vec<usize> = (0..texts).collect();
                (
                    Just(drawn),
                    Just(order).prop_shuffle(),
                    vec(any::<bool>(), texts),
                    proptest::option::of(vec(any::<bool>(), texts)),
                )
            });
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |(drawn, shuffled, cuts, held_back)| {
                let texts = texts_of(&drawn);
                let order: Vec<usize> = match held_back {
                    Some(back) => {
                        let (now, late): (Vec<usize>, Vec<usize>) =
                            (0..texts.len()).partition(|at| !back[*at]);
                        now.into_iter().chain(late).collect()
                    }
                    None => shuffled,
                };
                let mut follower = Follower::new();
                let mut batch = Vec::new();
                for (at, cut) in order.iter().zip(&cuts) {
                    batch.push(texts[*at].clone());
                    if *cut {
                        follower.take(&core::mem::take(&mut batch));
                        for (id, holds, rule, full) in beside_the_rule(&follower.tree) {
                            proptest::prop_assert_eq!(&rule, &Some(full), "{}: {}", id, NUMBERS);
                            proptest::prop_assert_eq!(holds, rule, "{}: {}", id, NUMBERS);
                        }
                    }
                }
                if !batch.is_empty() {
                    follower.take(&batch);
                }
                for (id, holds, rule, full) in beside_the_rule(&follower.tree) {
                    proptest::prop_assert_eq!(&rule, &Some(full), "{}: {}", id, NUMBERS);
                    proptest::prop_assert_eq!(holds, rule, "{}: {}", id, NUMBERS);
                }
                let mut whole = Follower::new();
                whole.take(&texts);
                let names = |tree: &Tree| -> Vec<(AgentId, AgentName)> {
                    tree.agents
                        .iter()
                        .map(|(id, node)| (*id, node.agent.name.clone()))
                        .collect()
                };
                proptest::prop_assert_eq!(names(&follower.tree), names(&whole.tree), "{}", NUMBERS);
                proptest::prop_assert!(follower.tree == whole.tree, "{}", NUMBERS);
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
    }

    /// Agents whose parent is absorbed into the agent itself are in the run that the run of their
    /// starts stands as ([`Tree::agent_record`]), once that run is absorbed into the run of a session
    /// that it continues. Four events that come late, the start of the root agent of that run, the
    /// report that absorbs it, and the ends of two such agents that state one name, give one tree in
    /// each of their 24 orders of arrival, with what it keeps of the numbers of each run, and in each
    /// the run that stands gives the two an address of their own.
    #[test]
    fn agents_of_an_absorbed_run_take_their_addresses_in_every_order_of_arrival() {
        let mut log = Log::new();
        log.by_hand(0, "sy");
        let continuing = ExternalId::from_reported("sx").expect("an id");
        let session = SessionId::derived(&log.harness, None, &continuing);
        let (run, root) = (RunId::derived(session), AgentId::derived(session));
        log.run(1, run, "session-sx");
        log.agent(1, (run, root), None, "root", Hosting::OwnSession);
        let mut late = vec![log.texts.pop().expect("a start")];
        log.named(1, (run, root), "sx", false);
        let mut left = Vec::new();
        for (number, (own, parents)) in (0_u32..).zip([("c", "p"), ("c2", "p2")]) {
            let parent = AgentId::new(time(0), wide(21, number));
            let agent = AgentId::new(time(0), wide(22, number));
            log.agent(2, (run, parent), Some(root), "parent", Hosting::OwnSession);
            log.agent(
                2,
                (run, agent),
                Some(parent),
                "explore",
                Hosting::OwnSession,
            );
            log.named(2, (run, agent), own, false);
            let of_parent = log.named(3, (run, parent), parents, false);
            let lineage = [(DerivedHow::Resumed, own)];
            let on_parent = on(None, None, Some(&lineage[..]));
            log.report(4, (run, parent, of_parent), Source::Hook, on_parent);
            left.push(agent);
        }
        let lineage = [(DerivedHow::Resumed, "sy")];
        let on_root = on(None, None, Some(&lineage[..]));
        log.report(5, (run, root, session), Source::Hook, on_root);
        late.push(log.texts.pop().expect("a report"));
        for agent in &left {
            log.finished(6, (run, *agent));
            late.push(log.texts.pop().expect("an end"));
        }

        let mut first: Option<Tree> = None;
        for order in 0..24_usize {
            let mut rest: Vec<usize> = (0..4).collect();
            let mut code = order;
            let mut follower = Follower::new();
            follower.take(&log.texts);
            for left_over in (1..=4).rev() {
                let at = rest.remove(code % left_over);
                code /= left_over;
                follower.take(&[late[at].clone()]);
            }
            assert_ne!(
                follower.tree.run_as(run),
                run,
                "order {order}: the run is absorbed"
            );
            for (agent, address) in left.iter().zip(["explore", "explore-2"]) {
                let holds = follower
                    .tree
                    .agent(*agent)
                    .map(|node| node.agent.name.to_string());
                assert_eq!(holds.as_deref(), Some(address), "order {order}: {NUMBERS}");
            }
            match &first {
                None => first = Some(follower.tree),
                Some(first) => assert!(*first == follower.tree, "order {order}: {NUMBERS}"),
            }
        }
    }

    /// The entries visited for the start of one more worker of a run, which stands after every other
    /// agent of the run: no more in a run of 5000 workers than in a run of 5, and a few. So it is
    /// in a run that Hive opened around a session by hand, whether the workers share one name or
    /// each has its own, and whether they are hosted in the session of the root or have sessions
    /// of their own that go on, and in a run that Hive made and that was stopped. The address of
    /// the start is given from what its run kept, neither the record of a run that holds no end nor
    /// the end of its root agent reads an agent of it, and the end of a run that Hive made reads no
    /// session.
    #[test]
    fn a_start_after_every_other_agent_of_its_run_costs_the_same_in_a_run_of_thousands() {
        for (opened, one_name, hosting) in [
            (true, true, Hosting::InSession),
            (true, false, Hosting::InSession),
            (true, true, Hosting::OwnSession),
            (false, true, Hosting::InSession),
        ] {
            let cost = |workers: u32| {
                let mut log = Log::new();
                let root = if opened {
                    let root = log.by_hand(0, "root");
                    (root.0, root.1)
                } else {
                    let made = (run_id(1), agent_id(1));
                    log.run(0, made.0, "made");
                    log.agent(0, made, None, "coordinator", Hosting::OwnSession);
                    log.stopped(0, made.0);
                    made
                };
                let mut last = 0;
                for n in 0..=workers {
                    last = log.texts.len();
                    let agent = AgentId::new(time(0), wide(11, n));
                    let name = if one_name {
                        "explore".to_owned()
                    } else {
                        format!("explore-{n}x")
                    };
                    let second = 1 + u64::from(n);
                    log.agent(second, (root.0, agent), Some(root.1), &name, hosting);
                    if hosting == Hosting::OwnSession && n < workers {
                        let session = SessionId::new(time(0), wide(12, n));
                        log.session(second, (root.0, agent), session);
                    }
                }
                visits(&log.texts[..last], &log.texts[last..])
            };
            let (few, many) = (cost(5), cost(5000));
            assert!(
                many == few && many <= 4,
                "the start of the last worker of 5 and of 5000, in a run opened: {opened}, of one \
                 name: {one_name}, hosted {hosting:?}: {few} and {many} entries: {NUMBERS}, and \
                 Tree::run_end and Tree::ends_that_stand"
            );
        }
    }

    /// The entries visited for the start of a worker that lands before the last 40 workers of its
    /// run, as a hook that the spool kept while the daemon restarted lands before those that the
    /// daemon took since: no more in a run of 5000 workers than in a run of 1000, and in line with
    /// the 40, whether the workers share one name or each has its own. The 40 take back what they
    /// added, and take their addresses again after it.
    #[test]
    fn a_start_before_the_last_forty_agents_of_its_run_costs_in_line_with_the_forty() {
        const LATE: u32 = 40;
        for one_name in [true, false] {
            let cost = |workers: u32| {
                let mut log = Log::new();
                let root = log.by_hand(0, "root");
                let mut late = None;
                for n in 0..=workers {
                    if n == workers - LATE {
                        late = Some(log.texts.len());
                    }
                    let agent = AgentId::new(time(0), wide(11, n));
                    let name = if one_name {
                        "explore".to_owned()
                    } else {
                        format!("explore-{n}x")
                    };
                    let hosted = (root.0, agent);
                    log.agent(
                        1 + u64::from(n),
                        hosted,
                        Some(root.1),
                        &name,
                        Hosting::InSession,
                    );
                }
                let late = log.texts.remove(late.expect("a late start"));
                visits(&log.texts, &[late])
            };
            let (few, many) = (cost(1000), cost(5000));
            assert!(
                many == few && many <= 4 * (u64::from(LATE) + 1),
                "the start before the last {LATE} workers of 1000 and of 5000, of one name: \
                 {one_name}: {few} and {many} entries: {NUMBERS}"
            );
        }
    }

    /// A start of a session replaces a meeting of it (`session.met`) and leaves nothing of it
    /// behind, whichever of the two the log holds first: the sessions of the agent, of the id of
    /// the harness and of each workspace, and the starts of the places, are those of a log that
    /// holds the start alone.
    #[test]
    fn a_start_that_replaces_a_meeting_leaves_nothing_of_it() {
        let held = |meeting: Option<bool>| {
            let mut log = Log::new();
            let id = ExternalId::from_reported("met-first").expect("an id");
            let session = SessionId::derived(&log.harness, None, &id);
            let (run, agent) = (RunId::derived(session), AgentId::derived(session));
            log.run(10, run, "session-met-first");
            log.agent(10, (run, agent), None, "root", Hosting::OwnSession);
            let met = session::Met {
                harness: log.harness.clone(),
                harness_id: id,
            };
            let ids = (run, Some(agent), Some(session));
            if meeting == Some(true) {
                log.push(10, ids, None, met.clone().into());
            }
            log.named(30, (run, agent), "met-first", false);
            if meeting == Some(false) {
                log.push(10, ids, None, met.into());
            }
            let mut follower = Follower::new();
            follower.take(&log.texts);
            let tree = follower.tree;
            assert!(tree.started(session), "{meeting:?}");
            (tree.own.0, tree.by_harness.0, tree.named_at.0, tree.places)
        };
        let alone = held(None);
        assert_eq!(
            held(Some(true)),
            alone,
            "the meeting first: Tree::session_opened in crates/hive-store/src/projections/tree/mod.rs"
        );
        assert_eq!(
            held(Some(false)),
            alone,
            "the start first: Tree::session_opened in crates/hive-store/src/projections/tree/mod.rs"
        );
    }
}
