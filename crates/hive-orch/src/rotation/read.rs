//! What runs in a session that lives. No view of the API says it, and neither policy nor a person ends what
//! works without a word on it ([`Seen`](super::policy::Seen)).
//!
//! **A session is free where its harness says so now, and nowhere else.** Whoever holds the process of the session
//! gives that word ([`Word`]): no turn of it runs, no hook, and nothing of what the harness counts in its background.
//! Only a session that Hive launched has it. Nothing here reads a transcript or asks a clock. The log says what that
//! word leaves out, and a session is free ([`Inside::held`]) where the log says none of it:
//!
//! - **A prompt that waits for its time.** An alarm and a schedule are in no line of the harness but in its count at the
//!   end of a turn ([`GoesOn`]). So the last turn has to have an end that counted none. An end that counted nothing at
//!   all, as after a turn that failed or was stopped, says nothing of it, and what is not said is never nothing.
//! - **Work of a kind that nobody has seen the word to hold.** Commands, watches and workers were seen in what the
//!   harness says now. A workflow, a teammate, a session on a machine of the provider, a call of a server's tool that
//!   the harness moved to the background, and whatever a later release brings were not. Where the last end counted
//!   one of them it holds the session, whatever the word says. So does the call of a tool that may leave one
//!   ([`Held::Left`]), until the process is gone, since the count is not known to hold it either.
//! - **A second process on the same session**, as where a person takes it up in a terminal beside the one that Hive
//!   started. The word is that of one process and says nothing of the other. One hook that tells of a session that the
//!   log did not know gives a start and a return of one time: that is one process. One that ended with no word of it
//!   counts on, as where its window was closed.
//! - **A worker that the run tree holds as one that goes on**, where it began behind the last end of a turn. No hook
//!   tells of a worker that an interrupt ended. What the harness says now holds each worker, also one that another
//!   worker began, so one from before that end is over once the harness says that the session rests. It is over as well
//!   where the harness counted no worker at that end, which is what the log has of a session that Hive only observes:
//!   there a worker that an interrupt ended counts until the next turn finishes.
//! - **A question that waits in the inbox.** The answer has to reach the session that asked, whatever it did since.
//! - **An event that this build cannot read**, where it is of the session itself, of a turn or of a call of a tool.
//!
//! **The two orders of the log.** An event has its place in the log and its time, and the two can differ: a hook that
//! waited in the spool comes late, and the clock of a machine is set back.
//!
//! | What | Goes by | What the other order would say |
//! |---|---|---|
//! | the last turn | both: each turn that no other one follows by its place and by the time of its work at once. Each of them has to have an end that counted none | by its place alone the count of a turn that came late stands for the last one, and by its time alone that of a turn from before the clock was set back |
//! | the last end of a turn | its time. Where one comes later with an earlier time, or with the same, both have to have counted nothing | by its place alone a hook that came late hides what the last end counted |
//! | work behind the end of its turn | its time, and both at one and the same time | by its place a hook that came late takes the word of the end back |
//! | a start and an end of a process | their places. An end that has a time from before the last start came late and ends nothing | by their times alone a second process hides once the clock was set back |
//! | a worker that began before the process did, or before the last end of a turn | its time. One that the clock leaves between the end of a process and the start of the next counts as one of the next | the tree holds no place of it |
//!
//! Where the two leave a doubt the session is held. Once the clock was set back that can last until it has caught up.
//!
//! **Which end of a session ends its process.** `closed`, `crashed` and `killed` do. `lost` is what Hive presumes, and it
//! writes `stopped` and `rotated` before it ends the process, which can fail. Where Hive has the session go on in a new
//! process it saw before that the old one is gone, and its record of that says so: it names who asked, and the one that
//! takes back a stop that was not carried out names nobody. An end takes away what ran only where it leaves no
//! process.
//!
//! **What this cannot see.** A program that a command left behind by itself, as a server that a shell started with
//! `nohup`, is no work of the harness's, so the harness does not count it, and it ends with the session. Who ends
//! a session by policy asks the keeper of its processes for that first. A session that `/clear` began runs in the process
//! of the one before it: Hive holds no stream of it under its own id, so it has no word and is never free.
//!
//! **What an adapter closes is no word of an end.** No hook of its own ends a call that somebody refused in the
//! terminal, nor one whose last hook was lost: at the end of its turn the adapter closes each call that still
//! stands, as refused or as interrupted and with the time of that end. So a call whose end has the time of an end of a
//! turn counts here as one without an end, and one that was refused at any other time never ran. How long a call ran
//! the harness reports, and that leaves out the wait for a yes and for the hooks before it. Without a report the time
//! since the agent made the call counts.
//!
//! [`Life`] holds no time of a look, so whoever looks again may keep it and give it what the log took since. An event
//! that came again can leave it holding a session that a new one finds free. Nothing here hears that an event left the
//! session ([`Entry::Left`](hive_store::contract::Entry::Left)) or that the log lost some: that is for whoever reads the
//! log to see.
//!
//! Where one of them does not hold, [`Held`] says which, in words.

use core::cmp::Reverse;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::permission::PermissionVerdict;
use hive_core::event::tool::{ReportOn, ToolOutcome};
use hive_core::event::turn::{BackgroundKind, GoesOn};
use hive_core::event::{Data, EventId, ReadEvent, Source};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::NeedsYouKind;
use hive_core::spine::EndCause;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::Stored;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, State, StateAt};

use super::kept::is_work;
use super::policy::{Beside, Doing};
use crate::inbox::record::Inbox;

/// How long a call of a server's tool may take before it counts as one that the harness may have moved to the
/// background, in milliseconds. The harness does so after two minutes, and the hook that told of the call may have
/// come some seconds late.
const MOVED: u64 = 110_000;

/// How the name of a tool begins that a server gives the session.
const SERVED: &str = "mcp__";

/// The tools of the harness that leave nothing running, or whose work is in the word of the harness or in the count at
/// the end of a turn. A tool of any other name may leave something, as one that a later release brings, `Workflow`,
/// `McpEvents`, which has a server wake the session, and `REPL`, which runs a program of the agent's. The tasks of
/// `RemoteTrigger` run at the provider's, and none of them in the session.
const SEEN: [&str; 58] = [
    "Agent",
    "Artifact",
    "AskUserQuestion",
    "Bash",
    "CodeHost",
    "CronCreate",
    "CronDelete",
    "CronList",
    "Edit",
    "EndConversation",
    "EnterPlanMode",
    "EnterWorktree",
    "ExitPlanMode",
    "ExitWorktree",
    "Glob",
    "Grep",
    "LSP",
    "ListAgents",
    "ListConnectors",
    "ListMcpResourcesTool",
    "ListPlugins",
    "ListSkills",
    "Monitor",
    "NotebookEdit",
    "PowerShell",
    "PushNotification",
    "Read",
    "ReadMcpResourceTool",
    "ReadNotifications",
    "RemoteTrigger",
    "ReportFindings",
    "ScheduleWakeup",
    "SearchMcpRegistry",
    "SearchPlugins",
    "SearchSkills",
    "SendFeedback",
    "SendMessage",
    "SendUserFile",
    "ShareOnboardingGuide",
    "Skill",
    "SubagentHandback",
    "SuggestConnectors",
    "SuggestPluginInstall",
    "SuggestSkills",
    "Task",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskOutput",
    "TaskStop",
    "TaskUpdate",
    "TodoWrite",
    "ToolSearch",
    "WaitForMcpServers",
    "WebFetch",
    "WebSearch",
    "Write",
    "propose_skills",
];

/// What whoever holds the process of a session says of it at the moment of the look. It is asked before the log is
/// read: what the harness did up to that word is in the log by then.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Word {
    /// It rests, and the log has all that its hooks told.
    Rests,
    /// Nobody can say so.
    Not {
        /// Why. As a text it goes on from the name of the session.
        why: String,
        /// What runs in it beside its turn. A turn that runs counts as something.
        beside: Beside,
    },
}

/// What runs in a session at one time, as the run tree and the inbox say it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inside {
    /// What it does. A session that has had no prompt yet counts as one that works: its brief is on its way.
    /// One that rests waits while a question of it is open.
    pub doing: Doing,
    /// When each worker that it hosts began, of those that have not ended. Each of them ends with its process.
    pub workers: Vec<Timestamp>,
}

/// What runs in `session`, or `None` where the tree holds no start of it.
pub fn inside(
    session: SessionId,
    tree: &Tree,
    activity: &Activity,
    inbox: &Inbox,
) -> Option<Inside> {
    let (run, _) = tree.run_and_agent(session)?;
    let doing = match doing(&tree.states(session, activity))? {
        Doing::Idle if asks(inbox, session) => Doing::Waiting,
        doing => doing,
    };
    let workers = workers(tree, run, session);
    Some(Inside { doing, workers })
}

/// Whether a question of `session` waits for the person.
fn asks(inbox: &Inbox, session: SessionId) -> bool {
    let entries = inbox.entries_at(session);
    (entries.iter()).any(|entry| entry.state().waits() && is_asked(&entry.raised.kind))
}

/// Whether the answer to an item of this kind goes back to the session that raised it, which waits for it.
/// The match names every kind, so that a new one is sorted here.
const fn is_asked(kind: &NeedsYouKind) -> bool {
    match kind {
        NeedsYouKind::Permission { .. }
        | NeedsYouKind::Question {}
        | NeedsYouKind::Plan {}
        | NeedsYouKind::Secret { .. }
        | NeedsYouKind::Handle { .. } => true,
        // The answer goes to a run, an account, a budget, a task or a schedule, or is the next prompt.
        NeedsYouKind::Gate { .. }
        | NeedsYouKind::Done {}
        | NeedsYouKind::Limit { .. }
        | NeedsYouKind::Budget { .. }
        | NeedsYouKind::Failure { .. }
        | NeedsYouKind::Review { .. }
        | NeedsYouKind::Firing { .. } => false,
    }
}

/// What a session does after these states, or `None` where it has none. Where the last thing that it did
/// before it came to rest was to wait, the wait has no answer yet: an answer lets the turn go on, and it
/// rests after that.
fn doing(states: &[StateAt]) -> Option<Doing> {
    let last = states.last()?.state;
    let before = states
        .iter()
        .rev()
        .map(|step| step.state)
        .find(|state| !matches!(state, State::Idle(_)));
    Some(match last {
        State::Idle(_) if before == Some(State::Waiting) => Doing::Waiting,
        State::Idle(_) | State::Ended | State::Lost => Doing::Idle,
        State::Waiting => Doing::Waiting,
        State::Starting | State::Running | State::Compacting => Doing::Working,
    })
}

/// When each agent that `session` hosts began, of those that have not ended.
fn workers(tree: &Tree, run: RunId, session: SessionId) -> Vec<Timestamp> {
    let agents = tree.agents(run).into_iter();
    let go_on = agents.filter(|node| {
        let host = tree.host(node.agent.id);
        host.is_some_and(|host| host.id == session) && tree.end(node.agent.id).is_none()
    });
    go_on.map(|node| node.said_at).collect()
}

/// What the log says of one turn.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Turn {
    /// How many turns of the session the log knew before it.
    before: usize,
    /// The last time that an event of it has.
    last: Timestamp,
    /// Its end, or `None` where it has none or went on after it.
    end: Option<End>,
}

/// The last end of one turn.
#[derive(Clone, PartialEq, Eq, Debug)]
struct End {
    at: Timestamp,
    /// What the harness counted then, where it counted. There are several where the log does not say which of them
    /// was the last one.
    counts: Vec<Option<GoesOn>>,
}

/// What the log says of the life of one session, gathered from its events in the order in which the log took them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Life {
    /// The agent of the session, the first that the log names.
    agent: Option<AgentId>,
    turns: BTreeMap<TurnId, Turn>,
    /// Every time at which a turn of it ended.
    ends: BTreeSet<Timestamp>,
    /// The starts and the ends of its processes that were taken. One can come again at a new place, and is the same one.
    told: BTreeSet<EventId>,
    /// How many processes of the harness have it, and when the last of them began.
    processes: usize,
    began: Option<Timestamp>,
    /// When the last process began that the log has a start of, until no process is left.
    started: Option<Timestamp>,
    /// When the last of its processes ended that left none behind.
    over: Option<Timestamp>,
    /// Whether an event of it does not read that may be of one of these.
    unread: bool,
    /// The calls that may leave something, by their ids.
    calls: BTreeMap<ExternalId, Call>,
    /// The tools that may leave something and whose call has no id.
    unnamed: BTreeSet<ExternalId>,
    /// How long the harness says that a call ran, by the event of its end.
    ran: BTreeMap<EventId, Duration>,
}

/// What the log says of one call that may leave something.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Call {
    tool: ExternalId,
    /// When the agent made it.
    called: Option<Timestamp>,
    /// When it ended, and whether it was refused, so that it never ran.
    ended: Option<(Timestamp, bool)>,
    /// The event of its end, which a report of the harness names.
    end: Option<EventId>,
}

impl Call {
    /// Whether it may have left what it leaves, or a call of a server's tool may run on: the harness moves one that
    /// ran for [`MOVED`] to the background, and what the log does not say of its time is no proof that it was
    /// shorter. An end at the time of an end of a turn of this `life` is a closing of the adapter's, which saw no
    /// end of the call. One that was refused at any other time never ran.
    fn may_go_on(&self, life: &Life) -> bool {
        let is_served = self.tool.as_str().starts_with(SERVED);
        let ran = self.end.and_then(|end| life.ran.get(&end));
        // What the harness reports leaves out every wait before the call ran.
        if let Some(ran) = ran.filter(|_| is_served) {
            return ran.as_millis() >= MOVED;
        }
        match (self.called, self.ended) {
            (_, Some((at, _))) if life.ends.contains(&at) => true,
            (_, Some((_, true))) => false,
            (Some(called), Some((at, _))) if is_served => {
                (at.since(called)).is_none_or(|took| took.as_millis() >= MOVED)
            }
            _ => true,
        }
    }
}

/// Whether a session that Hive, or whoever else tells of it, ended for this cause has no process of it any more. One
/// that Hive presumed proves nothing, and neither does one that Hive writes before it ends the process.
const fn is_gone(cause: EndCause) -> bool {
    match cause {
        EndCause::Closed {} | EndCause::Crashed {} | EndCause::Killed {} => true,
        EndCause::Lost {} | EndCause::Stopped {} | EndCause::Rotated {} => false,
    }
}

impl Life {
    /// Takes the next event that the log holds of the session.
    pub fn take(&mut self, event: &Stored) {
        let (Some(at), Some(kind)) = (event.stated.at, &event.stated.kind) else {
            self.unread = true;
            return;
        };
        let ReadEvent::Read(event) = &event.event else {
            let family = kind.as_str().split('.').next().unwrap_or_default();
            self.unread |= ["permission", "session", "tool", "turn"].contains(&family);
            return;
        };
        match &event.data {
            // A worker may call a tool as well.
            Data::ToolCalled(call) => {
                if let Some(call) = self.call(call.harness_id.as_ref(), &call.tool) {
                    call.called = Some(at);
                }
            }
            // The first hook of a call can be lost, so its end names the tool as well.
            Data::ToolFinished(end) => {
                if let Some(call) = self.call(end.harness_id.as_ref(), &end.tool) {
                    call.ended = Some((at, end.outcome == ToolOutcome::Refused));
                    call.end = Some(event.id);
                }
            }
            Data::ToolReported(report) => {
                let ReportOn::Finished { duration, .. } = &report.on;
                if let Some(duration) = duration {
                    // Of two reports of one end, the longer time.
                    let ran = self.ran.entry(report.about).or_insert(*duration);
                    *ran = (*ran).max(*duration);
                }
            }
            _ => {}
        }
        // Every event of a session names its agent or a worker of it.
        if let Some(agent) = event.agent
            && agent != *self.agent.get_or_insert(agent)
        {
            return;
        }
        match &event.data {
            Data::SessionStarted(_) | Data::SessionResumed(_) | Data::SessionEnded(_)
                if !self.told.insert(event.id) => {}
            Data::SessionResumed(_) if event.source == Source::Hive => {
                // Hive saw that no process has it, and starts one that tells of itself. A return that names nobody
                // takes back a stop that was not carried out: that process never ended.
                if event.actor.is_some() {
                    self.leaves(at);
                }
            }
            // One hook told of both, where the log did not know the session.
            Data::SessionResumed(_) if self.started == Some(at) => {}
            start @ (Data::SessionStarted(_) | Data::SessionResumed(_)) => {
                self.processes += 1;
                self.began = Some(at);
                if matches!(start, Data::SessionStarted(_)) {
                    self.started = Some(at);
                }
            }
            Data::SessionEnded(end) if is_gone(end.cause) && Some(at) >= self.began => {
                self.processes = self.processes.saturating_sub(1);
                if self.processes == 0 {
                    self.leaves(at);
                }
            }
            Data::TurnEnded(end) => {
                self.ends.insert(at);
                self.works(event.turn, at, Some(end.goes_on.as_ref()));
            }
            work if is_work(event) && !self.is_closed(event.turn, at, work) => {
                self.works(event.turn, at, None);
            }
            _ => {}
        }
    }

    /// Whether this is how the end of its turn closed a call that stood open at it. The adapter writes that behind the
    /// end, with the time of the end: a no, and the end of a call that was refused or interrupted.
    fn is_closed(&self, turn: Option<TurnId>, at: Timestamp, data: &Data) -> bool {
        let closes = match data {
            Data::PermissionDecided(decided) => decided.verdict == PermissionVerdict::Deny,
            Data::ToolFinished(end) => {
                matches!(end.outcome, ToolOutcome::Refused | ToolOutcome::Interrupted)
            }
            _ => false,
        };
        let turn = turn.and_then(|turn| self.turns.get(&turn));
        closes
            && turn
                .and_then(|turn| turn.end.as_ref())
                .is_some_and(|end| end.at == at)
    }

    /// No process has the session from here on, and what ran in one is gone with it. A prompt that waits for its time
    /// is not: the harness gives it back to a session that goes on.
    fn leaves(&mut self, at: Timestamp) {
        self.processes = 0;
        self.started = None;
        self.over = Some(at);
        self.calls.clear();
        self.unnamed.clear();
    }

    /// Takes work in this turn, or an end of it with what the harness counted then.
    fn works(&mut self, turn: Option<TurnId>, at: Timestamp, ends: Option<Option<&GoesOn>>) {
        let Some(id) = turn else { return };
        let before = self.turns.len();
        let turn = self.turns.entry(id).or_insert(Turn {
            before,
            last: at,
            end: None,
        });
        match (ends, &mut turn.end) {
            (Some(counted), Some(end)) if at <= end.at => {
                if !end.counts.iter().any(|count| count.as_ref() == counted) {
                    end.counts.push(counted.cloned());
                }
            }
            (Some(counted), _) if at >= turn.last => {
                let counts = vec![counted.cloned()];
                turn.end = Some(End { at, counts });
            }
            // Its turn has work of a later time, which came before this end.
            (Some(_), _) => {}
            (None, Some(end)) if at >= end.at => turn.end = None,
            (None, _) => {}
        }
        turn.last = turn.last.max(at);
    }

    /// What the log says of the call `id` of the tool `tool`, or `None` where it leaves nothing or has no id: nobody
    /// can tell which end is that of a call without one, so its tool is noted by itself.
    fn call(&mut self, id: Option<&ExternalId>, tool: &ExternalId) -> Option<&mut Call> {
        if SEEN.contains(&tool.as_str()) {
            return None;
        }
        let Some(id) = id else {
            self.unnamed.insert(tool.clone());
            return None;
        };
        let first = || Call {
            tool: tool.clone(),
            called: None,
            ended: None,
            end: None,
        };
        Some(self.calls.entry(id.clone()).or_insert_with(first))
    }

    /// The turns that may be the last one: each that no other one follows in the log and by the time of its work at
    /// once.
    fn last_turns(&self) -> Vec<&Turn> {
        let mut turns: Vec<&Turn> = self.turns.values().collect();
        turns.sort_unstable_by_key(|turn| Reverse(turn.before));
        let mut latest = None;
        turns.retain(|turn| {
            let may_be_last = Some(turn.last) >= latest;
            latest = latest.max(Some(turn.last));
            may_be_last
        });
        turns
    }

    /// Whether a worker that began at this time is over, though the run tree holds no end of it: its process is gone,
    /// or a turn ended since and nothing says that the worker went on. `rests` is whether the harness says that the
    /// session rests.
    fn outlived(&self, worker: Timestamp, rests: bool) -> bool {
        let counted_none = |count: &Option<GoesOn>| {
            let goes_on = count.as_ref().map(|count| &count.background);
            goes_on.is_some_and(|work| work.iter().all(|of| of.kind != BackgroundKind::Worker))
        };
        let is_told = |end: &End| end.at > worker && (rests || end.counts.iter().all(counted_none));
        let last = self.last_turns();
        let is_told = |turn: &&Turn| turn.end.as_ref().is_some_and(is_told);
        self.is_gone(worker) || (!last.is_empty() && last.iter().all(is_told))
    }

    /// Whether the process that a worker ran in is gone, where the worker began at this time.
    fn is_gone(&self, worker: Timestamp) -> bool {
        // The clock was set back between the end of that process and the start of the one that lives.
        let is_of_next =
            self.processes > 0 && self.began <= self.over && Some(worker) >= self.began;
        Some(worker) <= self.over && !is_of_next
    }

    /// Why the log does not say that nothing goes on in the session beside what its harness says now, or `None` where
    /// it does. `rests` is whether the harness says that it rests.
    fn held(&self, rests: bool) -> Option<Held> {
        let last = self.last_turns();
        let counts = || {
            let ends = last.iter().filter_map(|turn| turn.end.as_ref());
            ends.flat_map(|end| &end.counts)
        };
        let mut counted = counts().flatten();
        if let Some(counted) = counted.find_map(|counted| unseen(counted, rests)) {
            return Some(Held::Counted(counted));
        }
        if self.unread {
            return Some(Held::NotRead);
        }
        if self.processes > 1 {
            return Some(Held::Processes(self.processes));
        }
        if self.turns.is_empty() {
            return Some(Held::NotCounted);
        }
        if last.iter().any(|turn| turn.end.is_none()) {
            return Some(Held::NoEnd);
        }
        if counts().any(Option::is_none) {
            return Some(Held::NotCounted);
        }
        let calls = self.calls.values().filter(|call| call.may_go_on(self));
        let left = (self.unnamed.iter()).chain(calls.map(|call| &call.tool));
        left.min().map(|tool| Held::Left(tool.clone()))
    }
}

/// What of this count goes on, where anything of it may: a prompt that waits for its time, work of a kind that nobody
/// has seen the harness say as it ends, and any other where the harness does not say that the session `rests`.
fn unseen(counted: &GoesOn, rests: bool) -> Option<GoesOn> {
    let is_said = |kind| {
        matches!(
            kind,
            BackgroundKind::Command | BackgroundKind::Worker | BackgroundKind::Monitor
        )
    };
    let goes_on = GoesOn {
        background: (counted.background.iter().copied())
            .filter(|of| !(rests && is_said(of.kind)))
            .collect(),
        timed_prompts: counted.timed_prompts,
    };
    (!goes_on.is_nothing()).then_some(goes_on)
}

/// Why a session is not free. As a text it goes on from the name of the session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Held {
    /// A turn of it runs, or its first prompt is on its way.
    Works,
    /// It waits for the person.
    Asks,
    /// This many workers that it hosts go on.
    Workers(usize),
    /// The harness counted this as going on at the end of its last turn.
    Counted(GoesOn),
    /// Whoever holds its process does not say that it rests, for this reason, and this runs beside its turn.
    Said(String, Beside),
    /// An event of it says no time or no kind that this build reads, or is one of a turn, a call or the session itself
    /// that it cannot read.
    NotRead,
    /// This many processes of the harness have it, by the starts and the ends that the log holds.
    Processes(usize),
    /// Nobody counted: no turn of it ended, or the last one failed or was stopped, or what told of its end does
    /// not count.
    NotCounted,
    /// Its last turn has no end, or went on after it.
    NoEnd,
    /// A call of this tool may have left something that the harness is not known to say.
    Left(ExternalId),
}

impl Held {
    /// What runs beside the turn of a session that this holds.
    const fn beside(&self) -> Beside {
        match self {
            Self::Workers(_) | Self::Counted(_) | Self::NoEnd | Self::Processes(_) => {
                Beside::Something
            }
            Self::Said(_, beside) => *beside,
            _ => Beside::Unknown,
        }
    }
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Works => f.write_str("is at work"),
            Self::Asks => f.write_str("waits for your answer"),
            Self::Workers(1) => f.write_str("has a worker that is at work"),
            Self::Workers(workers) => write!(f, "has {workers} workers that are at work"),
            Self::Counted(counted) if counted.background.is_empty() => {
                f.write_str("has a prompt that waits for its time")
            }
            Self::Counted(_) => f.write_str("has work in its background"),
            Self::Said(why, _) => f.write_str(why),
            Self::NotRead => f.write_str("has events that this version of Hive cannot read"),
            Self::Processes(processes) => write!(
                f,
                "may be open {processes} times, as in a terminal beside the one in which it began"
            ),
            Self::NotCounted => f.write_str(
                "did not say at the end of its last turn whether anything goes on in it",
            ),
            Self::NoEnd => f.write_str("began a turn of which the log holds no end"),
            Self::Left(tool) => write!(
                f,
                "called {}, which may have left something running that this version of Hive cannot see",
                tool.as_str()
            ),
        }
    }
}

impl Inside {
    /// What runs in a session that ended.
    pub const NOTHING: Self = Self {
        doing: Doing::Idle,
        workers: Vec::new(),
    };

    /// Why the session is not free, or `None` where it is. `life` is what the log says of it, and `word` what whoever
    /// holds its process says now. What is known to run is said first.
    pub fn held(&self, life: &Life, word: &Word) -> Option<Held> {
        match self.doing {
            Doing::Working => return Some(Held::Works),
            Doing::Waiting => return Some(Held::Asks),
            Doing::Idle => {}
        }
        let rests = *word == Word::Rests;
        let go_on = (self.workers.iter()).filter(|began| !life.outlived(**began, rests));
        let workers = go_on.count();
        if workers > 0 {
            return Some(Held::Workers(workers));
        }
        match (word, life.held(rests)) {
            (Word::Not { beside, .. }, Some(held))
                if held.beside() == Beside::Something && *beside != Beside::Something =>
            {
                Some(held)
            }
            (Word::Not { why, beside }, _) => Some(Held::Said(why.clone(), *beside)),
            (Word::Rests, held) => held,
        }
    }

    /// What runs in the session beside its turn. `life` is what the log says of it, and `word` what whoever holds its
    /// process says now. Where nobody can say it, the word of the person is enough to end the session, and policy leaves
    /// it alone. A turn without an end is taken for one that runs, so that the person hears of it first.
    pub fn beside(&self, life: &Life, word: &Word) -> Beside {
        let held = self.held(life, word);
        held.map_or(Beside::Nothing, |held| held.beside())
    }

    /// Whether the session can be free, for somebody who has not read the log yet: its turn is over.
    pub fn may_be_free(&self) -> bool {
        self.doing == Doing::Idle
    }
}

#[cfg(test)]
mod tests;
