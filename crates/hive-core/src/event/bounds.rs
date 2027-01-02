//! The bounds of a run that Hive leads, and what they do to its workers: kinds of the run family and
//! of the agent family (`docs/concepts/swarm.md`).
//!
//! A run is held by bounds, and a daemon that starts again has to hold it by the same ones and by
//! the same count as the one before it. It has the log alone for that. So the bounds, a pause and a
//! stop stand in the log, and so does every fact by which a worker takes a place and which no
//! source of a harness tells: that Hive let a spawn or a message through, and whose work an agent
//! reviews.
//!
//! Hive alone writes these kinds, so their source is `hive`, and each holds that in its check: what
//! a hook, a stream or a transcript says gives a run no bounds and a worker no place.

use core::num::NonZeroU32;
use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Source, Version, Who};
use crate::actor::Actor;
use crate::id::{AgentId, ExternalId};
use crate::name::{HarnessName, RoleName, SwarmName};
use crate::plan::DefinitionVersion;
use crate::spine::{AgentRole, Hosting};
use crate::time::Timestamp;

/// `run.bounded`: the bounds that hold the run from here on.
///
/// They are taken from the file of the swarm, or from the draft of the planner, and the word of
/// whoever starts the run. The file is not read again, since a session can write it while the run
/// goes on.
///
/// How a reader counts these events:
///
/// - The last one of a run stands, whole: the one with the later `at`, and of two at one time the one
///   with the later id. A bound that was widened comes with all the others.
/// - After one that a build cannot read in full, as one of a later version, the run starts no worker
///   until a later one that it reads. To pass over it would bring back bounds that the event may have
///   narrowed.
///
/// A writer gives it a time that is later than that of the last one that it holds, by a millisecond
/// at least, so that neither a clock that was set back nor two commands at once leave older bounds
/// standing.
///
/// The actor is a person, a schedule or a rule. It is never an agent: work that could widen its own
/// bounds would be held by none.
///
/// The budget of the run is not among them: `budget.set` holds it, as for every run. The kind has
/// no key and a made id. Serialised as
/// `{"swarm":{"swarm":"feature-delivery","version":"sha256:..."},"depth":2,"concurrent":5,"workers":40,"until":"2026-12-25T18:00:00.000Z","roles":[{"role":"developer","most":3,"hosting":"own_session","worktree":true}],"verify":[{"on":"developer","by":"reviewer","harness":"other-family"}],"messages":{"waiting":20,"exchanged":10,"ceiling":100}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Bounded {
    /// The swarm that the run was started from.
    pub swarm: SwarmVersion,
    /// How many agents may stand below one another under the coordinator, from 1. With 1 only the
    /// coordinator starts workers.
    pub depth: NonZeroU32,
    /// How many workers may work at once, from 1. The coordinator is not among them.
    pub concurrent: NonZeroU32,
    /// How many workers may start over the whole run, from 1, those that ended among them.
    pub workers: NonZeroU32,
    /// When the run starts no further worker. Those that work go on.
    pub until: Timestamp,
    /// The roles that may take part, one at least and each once, in the order of the file. A worker
    /// of a role that is not named is refused.
    #[schemars(length(min = 1))]
    pub roles: Vec<RoleBound>,
    /// Who checks a worker that says it is done, each pair once. Empty where nobody does.
    pub verify: Vec<Verify>,
    /// The bounds of the messages between the agents of the run.
    pub messages: MessageBounds,
}

impl Kind for Bounded {
    const NAME: &'static str = "run.bounded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it and no agent is its actor. A role stands once, and one of workers inside a
    /// session gives them no worktree. Work is checked by another role, and by each once.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        if matches!(event.actor, Some(Actor::Agent { .. })) {
            return Err(EventError::Actor);
        }
        let mut roles = BTreeSet::new();
        let roles_fit = self.roles.iter().all(|bound| {
            let has_place = !bound.worktree || bound.hosting == Hosting::OwnSession;
            has_place && roles.insert(&bound.role)
        });
        let mut pairs = BTreeSet::new();
        let mut checks = self.verify.iter();
        let checks_fit =
            checks.all(|verify| verify.on != verify.by && pairs.insert((&verify.on, &verify.by)));
        if self.roles.is_empty() || !roles_fit || !checks_fit {
            return Err(EventError::Bounds);
        }
        Ok(())
    }
}

/// The definition of a swarm as it stood when a run took its bounds from it: its name and the
/// version of its file. A leaf type of `run.bounded`. Serialised as
/// `{"swarm":"feature-delivery","version":"sha256:..."}`, and a drafted one as
/// `{"swarm":"feature-delivery","version":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwarmVersion {
    /// The swarm, by its name.
    pub swarm: SwarmName,
    /// The version of its file, opaque here as everywhere, or `None` where the planner drafted the
    /// swarm and no file holds it. Then the last `plan.checked` of the run names the draft.
    pub version: Option<DefinitionVersion>,
}

/// How many workers of a role may work at once, and how they are hosted. A leaf type of
/// `run.bounded`. Serialised as
/// `{"role":"developer","most":3,"hosting":"own_session","worktree":true}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleBound {
    /// The role.
    pub role: RoleName,
    /// The most of them at once, from 1.
    pub most: NonZeroU32,
    /// Whether they run inside the session of the agent that starts them or in one of their own.
    pub hosting: Hosting,
    /// Whether each gets a worktree of its own. A worker inside a session shares the folder of its
    /// parent and gets none.
    pub worktree: bool,
}

/// Which role checks the work of which. A leaf type of `run.bounded`. Serialised as
/// `{"on":"developer","by":"reviewer","harness":"other-family"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Verify {
    /// The role whose work is checked. Hive names one of the roles with a session of their own here: a
    /// worker inside a session ends with it, and could not go on with what the check found. No check
    /// of the event holds that, since the sanitizer may have masked a name in one of the two places.
    pub on: RoleName,
    /// The role that checks it, in a fresh session, and never the same one. It needs no bound of its
    /// own, since a reviewer works in the place of the worker that it checks.
    pub by: RoleName,
    /// The harness that the router is asked for when it places the reviewer, in the word of the file: the
    /// name of one, or `other-family` as in a rule of the router, or `None` where the file names none.
    pub harness: Option<HarnessName>,
}

/// The bounds of the messages between the agents of a run. A leaf type of `run.bounded`. Serialised
/// as `{"waiting":20,"exchanged":10,"ceiling":100}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessageBounds {
    /// How many messages may wait for one agent, from 1.
    pub waiting: NonZeroU32,
    /// How many messages may go between two agents before something else has to come of them, from 1,
    /// as the file of the swarm says it: a word of the person, or work of theirs that was checked.
    pub exchanged: NonZeroU32,
    /// How many messages may go between two agents since the last word of the person to one of them,
    /// whatever came of them in between, from 1. Past it neither sends another without the person.
    pub ceiling: NonZeroU32,
}

/// `run.paused`: Hive starts no worker of the run and sends no prompt into it, until it is resumed.
///
/// What runs goes on to the end of its turn.
///
/// How a reader counts these events and those of `run.resumed`, the two kinds together:
///
/// - The last one of a run stands: the one with the later `at`, and of two at one time a pause.
/// - One of either kind that a build cannot read in full, as one of a later version, counts as a
///   pause, until a later one that it reads. To pass over it could let a run go on that was paused.
///
/// A writer gives each a time that is later than that of the last one of the two kinds that it holds,
/// by a millisecond at least, so that neither a clock that was set back nor two commands at once
/// leave an older word standing.
///
/// The actor is a person or a rule. The kind has no key and a made id. Serialised as `{}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Paused {}

impl Kind for Paused {
    const NAME: &'static str = "run.paused";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_a_person_or_a_rule(event)
    }
}

/// `run.resumed`: a run that was paused goes on.
///
/// It stands or falls with the pauses of the run, as `run.paused` says, and never takes a stop back.
/// The actor is a person or a rule. The kind has no key and a made id. Serialised as `{}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resumed {}

impl Kind for Resumed {
    const NAME: &'static str = "run.resumed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_a_person_or_a_rule(event)
    }
}

/// `run.stopping`: the run was told to stop, and from here on nothing of it starts.
///
/// `run.ended` with the outcome `stopped` and the same actor follows once nothing of the run lives.
/// A daemon that is ended in between finds the stop here and goes on with it. The stop
/// stands whether a build can read it in full or not, and until that `run.ended` no other event takes
/// it back, whatever comes after it. With that end it is over, so a run whose end is taken back is
/// not stopped by it once more. The actor is a person or a rule. The kind has no key and a made id. Serialised as
/// `{}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stopping {}

impl Kind for Stopping {
    const NAME: &'static str = "run.stopping";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_a_person_or_a_rule(event)
    }
}

/// `agent.worker_allowed`: the envelope's agent asked its harness for a worker, and Hive let it
/// through.
///
/// The worker takes its place in the run from here on, before it shows. The envelope is that of the
/// call, as far as Hive knew it when it was asked: the session and the id of the call pair this
/// event with `tool.called` and `tool.finished`. The agent is the one that asks, which may be a
/// worker inside the session. It is in the log before the harness gets its answer. A worker that Hive
/// starts by itself has its `agent.started` for that, and none of these.
///
/// The kind is keyed by its occurrence, as `tool.called` is: a question that a hook sends twice is
/// one event and takes one place. Serialised as `{"harness_id":"toolu_01","role":"researcher"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerAllowed {
    /// The harness's own id of the call.
    pub harness_id: ExternalId,
    /// The role of Hive that the worker was let through in. The worker comes with the harness's own
    /// word for its type, which is never read as a role, so its role is the one that stands here.
    pub role: RoleName,
}

impl Kind for WorkerAllowed {
    const NAME: &'static str = "agent.worker_allowed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        Some(&self.harness_id)
    }

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)
    }
}

/// `agent.worker_messaged`: the envelope's agent asked its harness to send a message to a worker
/// inside the same session, and Hive let it through.
///
/// It is written whether the worker still works or has ended, since at that moment only the harness
/// knows. One that had ended works again from here on and takes a place of the run. For one that
/// still works it changes nothing. The envelope is that of the call, as in `agent.worker_allowed`,
/// and the event is in the log before the harness gets its answer. What the message says is the
/// input of the call. A message that Hive itself carries has its `agent.message_sent`, and none of
/// these.
///
/// The kind is keyed by its occurrence, as `tool.called` is: a question that a hook sends twice is
/// one event. Serialised as `{"harness_id":"toolu_02","worker":"<agent id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerMessaged {
    /// The harness's own id of the call.
    pub harness_id: ExternalId,
    /// The worker that the message is for, by the id under which its `agent.started` stands. It is
    /// never the envelope's own agent.
    pub worker: AgentId,
}

impl Kind for WorkerMessaged {
    const NAME: &'static str = "agent.worker_messaged";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        Some(&self.harness_id)
    }

    /// Hive writes it, and nobody sends a message to itself.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        of_another(event, self.worker)
    }
}

/// `agent.worker_refused`: the envelope's agent asked for a worker, or for one that ended to go on,
/// and a bound of the run refused it.
///
/// A budget that refuses is `budget.refused`. An agent that the run does not have gets its answer
/// and no event, since no event of the run can name it.
///
/// Where the agent asked its harness, the envelope is that of the call, as in
/// `agent.worker_allowed`, and `harness_id` names the call. A call that was let through first and was
/// refused when it was asked again is joined to its `agent.worker_allowed` by it. The kind has no key
/// and a made id, since two answers to one call may differ in their numbers, and two events under one
/// id may not. So a question that a hook sends twice can stand as two refusals. A reader counts those
/// of one call, by its session and its id, once: the last one, with the later `at`, and of two at
/// one time the one with the later id.
///
/// Serialised as
/// `{"harness_id":"toolu_03","role":{"kind":"role","role":"developer"},"worker":null,"bound":"role","most":3,"now":3,"unknown":1,"for_person":0}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerRefused {
    /// The harness's own id of the call, or `None` where the agent asked through a tool of Hive. An
    /// event that names a call names the session of it, since the id is one of its session alone.
    pub harness_id: Option<ExternalId>,
    /// The role that was asked for, or that of the worker that was to go on: a role of Hive by its
    /// name, or the harness's own word for a type of worker, kept as reported and never read as a
    /// role. Where the bound is `role` or `hosting` it is the role of Hive whose bound that is, also
    /// for a worker whose own role the log does not tell. `None` where another bound refused and the
    /// request named no role or the log does not tell it.
    pub role: Option<AgentRole>,
    /// The worker that was to go on, or `None` where a new one was asked for. It is never the
    /// envelope's own agent.
    pub worker: Option<AgentId>,
    /// What refused it.
    pub bound: WorkerBound,
    /// The most that the bound allows, from 1. It is given with `now`, `unknown` and `for_person`
    /// where the bound is a number, `depth`, `concurrent`, `workers` or `role`, and for no other.
    pub most: Option<NonZeroU32>,
    /// How many there were. For `depth`, how deep the worker would have stood.
    pub now: Option<u32>,
    /// By how much `now` might be lower, since the log does not tell: workers of a role that is not
    /// known, which count against every role that they could have, and for `depth` the levels between
    /// the deepest and the least deep that the agent may stand. It is 0 where nothing is unknown.
    pub unknown: Option<u32>,
    /// How many of `now` said that they are done and wait for the decision of the person, who can free
    /// their places. It is 0 where none does, and for `depth` and `workers`, which no decision frees.
    pub for_person: Option<u32>,
}

impl Kind for WorkerRefused {
    const NAME: &'static str = "agent.worker_refused";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, and one that names a call names its session. The numbers stand exactly where
    /// the bound is one, and what is unknown of them and what waits for the person are parts of them.
    /// Nothing waits for the person where no decision frees a place. A role that refuses is named, and is
    /// one of Hive. One that was to go on is refused by no bound
    /// that holds new workers alone.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        if self.harness_id.is_some() && event.session.is_none() {
            return Err(EventError::TooShallow);
        }
        let numbers_fit = match (self.most, self.now, self.unknown, self.for_person) {
            (Some(_), Some(now), Some(unknown), Some(for_person)) => {
                let may_wait = for_person == 0 || self.bound.is_freed_by_the_person();
                self.bound.is_a_number() && may_wait && unknown <= now && for_person <= now
            }
            (None, None, None, None) => !self.bound.is_a_number(),
            _ => false,
        };
        let role_fits = matches!(self.role, Some(AgentRole::Role { .. }))
            || !matches!(self.bound, WorkerBound::Role | WorkerBound::Hosting);
        if !numbers_fit || !role_fits {
            return Err(EventError::Bounds);
        }
        match self.worker {
            Some(_) if self.bound.is_for_new_workers() => Err(EventError::Bounds),
            Some(worker) => of_another(event, worker),
            None => Ok(()),
        }
    }
}

/// What refused a worker: a bound of its run, or how the run or the agent that asks stands.
/// Serialised as those words.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkerBound {
    /// It would stand too deep.
    Depth,
    /// As many workers are at work as may be.
    Concurrent,
    /// The run started as many workers as it may over its whole life.
    Workers,
    /// As many workers of the role are at work as may be.
    Role,
    /// The swarm names no such role.
    NotNamed,
    /// The role is hosted otherwise than it was asked for.
    Hosting,
    /// The agent that asks reviews the work of another, waits for the review of its own, or has
    /// ended.
    Asker,
    /// The time of the run for new workers is over.
    Until,
    /// The node has no room for it: a cap of the node itself, of sessions, of memory or of another
    /// measure, which holds a run as well. It gives no number, since these have no one unit.
    Node,
    /// The run is paused.
    Paused,
    /// The run was told to stop.
    Stopping,
    /// The run has ended.
    Ended,
}

impl WorkerBound {
    /// Whether the bound is a number, so that the refusal says how much of it was taken.
    pub const fn is_a_number(self) -> bool {
        matches!(
            self,
            Self::Depth | Self::Concurrent | Self::Workers | Self::Role
        )
    }

    /// Whether a place that it counts can be freed by a decision of the person: that of a worker who said
    /// that it is done and waits for it. How deep an agent stands and how many were started stay as they
    /// are.
    pub const fn is_freed_by_the_person(self) -> bool {
        matches!(self, Self::Concurrent | Self::Role)
    }

    /// Whether it holds new workers alone. One that ended and goes on stands where it stood, in the
    /// role that it had, and is counted among those that started already.
    pub const fn is_for_new_workers(self) -> bool {
        matches!(
            self,
            Self::Depth | Self::Workers | Self::NotNamed | Self::Hosting | Self::Until
        )
    }
}

/// `agent.review_started`: the work of the envelope's agent is reviewed from here on.
///
/// It is written in one step with the start of the agent that reviews, right before it, whoever
/// starts that agent. A reviewer that a template starts names no parent, and this is the only word on
/// whose work it looks at. The reviewer works in the place of the worker that it reviews.
///
/// The actor is none or a person. It is none where the swarm asks for the review, and a person where
/// the person asked for one more after the work came back with findings as often as it may. The count
/// of the reviews begins anew from that one on. The kind has no key and a made id. Serialised as
/// `{"reviewer":"<agent id>","role":"reviewer"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewStarted {
    /// The agent that reviews, never the envelope's own.
    pub reviewer: AgentId,
    /// The role that the check of the swarm names for it.
    pub role: RoleName,
}

impl Kind for ReviewStarted {
    const NAME: &'static str = "agent.review_started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, nobody but a person asks for one, and no agent reviews itself.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        if !matches!(event.actor, None | Some(Actor::Person { .. })) {
            return Err(EventError::Actor);
        }
        of_another(event, self.reviewer)
    }
}

/// `agent.review_finished`: the agent that reviews the envelope's agent came to its end with a
/// result.
///
/// With findings the worker goes on, in the place that it had. Without, the review holds. A reviewer
/// that was stopped or lost has its `agent.finished` and none of these, and its review does not count
/// as one that came back. The kind has no key and a made id. Serialised as
/// `{"reviewer":"<agent id>","findings":true}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewFinished {
    /// The agent that reviewed, as `agent.review_started` names it.
    pub reviewer: AgentId,
    /// Whether it found something that the worker has to mend.
    pub findings: bool,
}

impl Kind for ReviewFinished {
    const NAME: &'static str = "agent.review_finished";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Agent, Depth::Agent);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, and no agent reviews itself.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_hive(event)?;
        of_another(event, self.reviewer)
    }
}

/// Holds that Hive wrote an event.
fn by_hive(event: &EventFields) -> Result<(), EventError> {
    if event.source == Source::Hive {
        return Ok(());
    }
    Err(EventError::Bounds)
}

/// Holds that Hive wrote an event, and that a person or a rule is its actor.
fn by_a_person_or_a_rule(event: &EventFields) -> Result<(), EventError> {
    by_hive(event)?;
    if matches!(event.actor, Some(Actor::Person { .. } | Actor::Rule { .. })) {
        return Ok(());
    }
    Err(EventError::Actor)
}

/// Holds that an agent that the data names is not the envelope's own.
fn of_another(event: &EventFields, agent: AgentId) -> Result<(), EventError> {
    if event.agent == Some(agent) {
        return Err(EventError::Bounds);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, made, read, round_trip, text};
    use crate::event::{EventId, EventKey, KindName};
    use crate::strategy::HARNESS_SOURCES;

    const RULE: &str = r#"{"kind":"rule","rule":"until-green","project":null}"#;
    const SCHEDULE: &str = r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#;
    const DEVELOPER: &str =
        r#"{"role":"developer","most":3,"hosting":"own_session","worktree":true}"#;
    const SCOUT: &str = r#"{"role":"scout","most":2,"hosting":"in_session","worktree":false}"#;
    const CHECK: &str = r#"{"on":"developer","by":"reviewer","harness":null}"#;

    /// The text of an event that Hive wrote.
    fn hive(kind: &str, data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, kind, data, actor, depth).replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    fn by_an_agent() -> String {
        format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#)
    }

    /// The data of bounds with these roles and checks.
    fn bounds(roles: &[&str], verify: &[&str]) -> String {
        format!(
            r#"{{"swarm":{{"swarm":"feature-delivery","version":"14"}},"depth":2,"concurrent":5,"workers":40,"until":"2026-12-25T18:00:00.000Z","roles":[{}],"verify":[{}],"messages":{{"waiting":20,"exchanged":10,"ceiling":100}}}}"#,
            roles.join(","),
            verify.join(",")
        )
    }

    fn bounded(roles: &[&str], verify: &[&str]) -> Result<(), EventError> {
        let data = bounds(roles, verify);
        read(&hive("run.bounded", &data, PERSON, Depth::Run)).map(|_| ())
    }

    #[test]
    fn a_run_is_bounded_by_a_person_a_schedule_or_a_rule_and_never_by_an_agent() {
        let data = bounds(&[DEVELOPER, SCOUT], &[CHECK]);
        for actor in [PERSON, SCHEDULE, RULE] {
            round_trip(&hive("run.bounded", &data, actor, Depth::Run));
        }
        for (actor, error) in [
            (by_an_agent(), EventError::Actor),
            ("null".to_owned(), EventError::NoActor),
        ] {
            let whole = hive("run.bounded", &data, &actor, Depth::Run);
            assert_eq!(read(&whole).unwrap_err(), error, "{actor}");
        }
    }

    #[test]
    fn a_run_of_a_drafted_swarm_has_bounds_and_no_version_of_a_file() {
        let data = bounds(&[DEVELOPER], &[]);
        let drafted = data.replace(r#""version":"14""#, r#""version":null"#);
        assert_ne!(drafted, data);
        round_trip(&hive("run.bounded", &drafted, PERSON, Depth::Run));
    }

    #[test]
    fn each_role_of_the_bounds_stands_once_and_has_a_folder_where_it_gets_a_worktree() {
        assert_eq!(bounded(&[DEVELOPER, SCOUT], &[]), Ok(()));
        let shared = SCOUT.replace("false", "true");
        let twice = DEVELOPER.replace("3", "1");
        for roles in [vec![], vec![DEVELOPER, &twice], vec![shared.as_str()]] {
            assert_eq!(bounded(&roles, &[]), Err(EventError::Bounds), "{roles:?}");
        }
    }

    #[test]
    fn work_is_checked_by_another_role_and_by_each_once() {
        let second = CHECK.replace("reviewer", "tester");
        let roles = [DEVELOPER, SCOUT];
        assert_eq!(bounded(&roles, &[CHECK, &second]), Ok(()));
        let elsewhere = CHECK.replace("null", r#""other-family""#);
        assert_eq!(bounded(&roles, &[&elsewhere]), Ok(()));
        let itself = CHECK.replace("reviewer", "developer");
        for verify in [
            &[CHECK, CHECK][..],
            &[CHECK, &elsewhere][..],
            &[itself.as_str()][..],
        ] {
            let said = bounded(&roles, verify);
            assert_eq!(said, Err(EventError::Bounds), "{verify:?}");
        }
    }

    #[test]
    fn a_bound_of_0_is_none() {
        let data = bounds(&[DEVELOPER], &[]);
        for (number, zero) in [
            (r#""depth":2"#, r#""depth":0"#),
            (r#""concurrent":5"#, r#""concurrent":0"#),
            (r#""workers":40"#, r#""workers":0"#),
            (r#""most":3"#, r#""most":0"#),
            (r#""waiting":20"#, r#""waiting":0"#),
            (r#""exchanged":10"#, r#""exchanged":0"#),
            (r#""ceiling":100"#, r#""ceiling":0"#),
        ] {
            let whole = hive("run.bounded", &data, PERSON, Depth::Run).replace(number, zero);
            let error = read(&whole).unwrap_err();
            assert!(
                matches!(error, EventError::Data { .. }),
                "{zero}: {error:?}"
            );
        }
    }

    #[test]
    fn a_person_or_a_rule_pauses_a_run_lets_it_go_on_and_stops_it() {
        for kind in ["run.paused", "run.resumed", "run.stopping"] {
            for actor in [PERSON, RULE] {
                round_trip(&hive(kind, "{}", actor, Depth::Run));
            }
            for (actor, error) in [
                (SCHEDULE.to_owned(), EventError::Actor),
                (by_an_agent(), EventError::Actor),
                ("null".to_owned(), EventError::NoActor),
            ] {
                let whole = hive(kind, "{}", &actor, Depth::Run);
                assert_eq!(read(&whole).unwrap_err(), error, "{kind} by {actor}");
            }
        }
    }

    /// A question that a hook sends twice is one event, so the id comes from the session, the kind
    /// and the call, whatever Hive knew of the turn.
    #[test]
    fn a_call_that_was_let_through_is_one_event_under_the_id_of_its_call() {
        let messaged = format!(r#"{{"harness_id":"toolu_01","worker":"{OTHER}"}}"#);
        for (kind, data) in [
            (
                "agent.worker_allowed",
                r#"{"harness_id":"toolu_01","role":"researcher"}"#,
            ),
            ("agent.worker_messaged", messaged.as_str()),
        ] {
            let whole = hive(kind, data, "null", Depth::Turn);
            let event = round_trip(&whole);
            let id = EventId::derived(&EventKey {
                session: event.session.expect("a session"),
                kind: KindName::known(kind),
                harness_id: ExternalId::try_from("toolu_01".to_owned()).unwrap(),
            });
            for depth in [Depth::Session, Depth::Turn] {
                let of_its_key = hive(kind, data, "null", depth).replace(EVENT, &id.to_string());
                assert_eq!(made(&of_its_key).map(|event| event.id), Ok(id), "{kind}");
            }
            assert_eq!(made(&whole).unwrap_err(), EventError::Id, "{kind}");
            let shallow = hive(kind, data, "null", Depth::Agent);
            assert_eq!(read(&shallow).unwrap_err(), EventError::TooShallow);
        }
    }

    /// The data of a refusal through a tool of Hive. `numbers` are `most`, `now`, `unknown` and
    /// `for_person`.
    fn refusal(role: &str, worker: &str, bound: &str, numbers: [&str; 4]) -> String {
        let [most, now, unknown, for_person] = numbers;
        format!(
            r#"{{"harness_id":null,"role":{role},"worker":{worker},"bound":"{bound}","most":{most},"now":{now},"unknown":{unknown},"for_person":{for_person}}}"#
        )
    }

    fn refused(data: &str) -> Result<(), EventError> {
        read(&hive("agent.worker_refused", data, "null", Depth::Agent)).map(|_| ())
    }

    const NUMBERS: [&str; 4] = ["depth", "concurrent", "workers", "role"];
    const DEVELOPERS: &str = r#"{"kind":"role","role":"developer"}"#;
    const WORDS: [&str; 8] = [
        "not_named",
        "hosting",
        "asker",
        "until",
        "node",
        "paused",
        "stopping",
        "ended",
    ];
    const FULL: [&str; 4] = ["3", "3", "0", "0"];
    const NONE: [&str; 4] = ["null"; 4];

    #[test]
    fn a_refusal_gives_its_numbers_exactly_where_the_bound_is_one() {
        for bound in NUMBERS {
            for (numbers, answer) in [
                (FULL, Ok(())),
                (["3", "3", "3", "0"], Ok(())),
                (["3", "3", "4", "0"], Err(EventError::Bounds)),
                (["3", "3", "0", "4"], Err(EventError::Bounds)),
                (["3", "3", "null", "0"], Err(EventError::Bounds)),
                (["3", "3", "0", "null"], Err(EventError::Bounds)),
                (["null", "3", "0", "0"], Err(EventError::Bounds)),
                (NONE, Err(EventError::Bounds)),
            ] {
                let data = refusal(DEVELOPERS, "null", bound, numbers);
                assert_eq!(refused(&data), answer, "{data}");
            }
        }
        for bound in WORDS {
            assert_eq!(refused(&refusal(DEVELOPERS, "null", bound, NONE)), Ok(()));
            let data = refusal(DEVELOPERS, "null", bound, FULL);
            assert_eq!(refused(&data), Err(EventError::Bounds), "{data}");
        }
    }

    /// The decision of the person ends a worker that is done and waits for it. So it frees a place among
    /// those that are at work, and neither one of a depth nor one of those that were started.
    #[test]
    fn what_waits_for_the_person_is_counted_where_their_decision_frees_a_place() {
        for (bound, answer) in [
            ("concurrent", Ok(())),
            ("role", Ok(())),
            ("depth", Err(EventError::Bounds)),
            ("workers", Err(EventError::Bounds)),
        ] {
            for for_person in ["1", "3"] {
                let data = refusal(DEVELOPERS, "null", bound, ["3", "3", "0", for_person]);
                assert_eq!(refused(&data), answer, "{data}");
            }
        }
    }

    #[test]
    fn a_refusal_names_the_role_of_hive_where_the_role_refused() {
        for (bound, numbers, answer) in [
            ("role", FULL, Err(EventError::Bounds)),
            ("hosting", NONE, Err(EventError::Bounds)),
            ("not_named", NONE, Ok(())),
            ("concurrent", FULL, Ok(())),
            ("paused", NONE, Ok(())),
        ] {
            for role in ["null", r#"{"kind":"reported","name":"Explore"}"#] {
                let data = refusal(role, "null", bound, numbers);
                assert_eq!(refused(&data), answer, "{data}");
            }
        }
    }

    /// The id of a call is one of its session, so a refusal that names the call alone could not be joined
    /// to it. Two refusals of one call are two events.
    #[test]
    fn a_refusal_of_a_call_names_the_session_of_the_call() {
        let data = refusal("null", "null", "paused", NONE);
        let of_a_call = data.replace(r#""harness_id":null"#, r#""harness_id":"toolu_01""#);
        assert_ne!(of_a_call, data);
        for depth in [Depth::Session, Depth::Turn] {
            let whole = hive("agent.worker_refused", &of_a_call, "null", depth);
            round_trip(&whole);
            let second = whole.replace(EVENT, OTHER);
            assert_ne!(made(&whole).unwrap().id, made(&second).unwrap().id);
        }
        let of_no_session = hive("agent.worker_refused", &of_a_call, "null", Depth::Agent);
        assert_eq!(read(&of_no_session).unwrap_err(), EventError::TooShallow);
    }

    #[test]
    fn a_worker_that_was_to_go_on_is_another_and_is_held_by_no_bound_for_new_ones() {
        let worker = format!(r#""{OTHER}""#);
        for bound in NUMBERS.into_iter().chain(WORDS) {
            let number = NUMBERS.contains(&bound);
            let numbers = if number { FULL } else { NONE };
            let data = refusal(DEVELOPERS, &worker, bound, numbers);
            let goes_on = [
                "role",
                "concurrent",
                "asker",
                "node",
                "paused",
                "stopping",
                "ended",
            ];
            let answer = if goes_on.contains(&bound) {
                Ok(())
            } else {
                Err(EventError::Bounds)
            };
            assert_eq!(refused(&data), answer, "{data}");
        }
        let own = refusal("null", &format!(r#""{AGENT}""#), "paused", NONE);
        assert_eq!(refused(&own), Err(EventError::Bounds));
    }

    #[test]
    fn a_review_is_of_another_agent_and_only_a_person_asks_for_one_more() {
        let started = |reviewer: &str, actor: &str| {
            let data = format!(r#"{{"reviewer":"{reviewer}","role":"reviewer"}}"#);
            hive("agent.review_started", &data, actor, Depth::Agent)
        };
        for actor in ["null", PERSON] {
            round_trip(&started(OTHER, actor));
        }
        for actor in [RULE.to_owned(), SCHEDULE.to_owned(), by_an_agent()] {
            let error = read(&started(OTHER, &actor)).unwrap_err();
            assert_eq!(error, EventError::Actor, "{actor}");
        }
        let finished = |reviewer: &str, findings: bool| {
            let data = format!(r#"{{"reviewer":"{reviewer}","findings":{findings}}}"#);
            hive("agent.review_finished", &data, "null", Depth::Agent)
        };
        for findings in [true, false] {
            round_trip(&finished(OTHER, findings));
        }
        for of_itself in [started(AGENT, "null"), finished(AGENT, false)] {
            assert_eq!(read(&of_itself).unwrap_err(), EventError::Bounds);
        }
        let itself = format!(r#"{{"harness_id":"toolu_02","worker":"{AGENT}"}}"#);
        let to_itself = hive("agent.worker_messaged", &itself, "null", Depth::Turn);
        assert_eq!(read(&to_itself).unwrap_err(), EventError::Bounds);
    }

    /// They hold a run and give its workers their places, and what a hook, a stream, a transcript or a
    /// source of a later build says does neither.
    #[test]
    fn hive_alone_bounds_a_run_and_gives_or_refuses_a_place() {
        let messaged = format!(r#"{{"harness_id":"toolu_02","worker":"{OTHER}"}}"#);
        let review = format!(r#"{{"reviewer":"{OTHER}","role":"reviewer"}}"#);
        let result = format!(r#"{{"reviewer":"{OTHER}","findings":true}}"#);
        for (kind, data, actor, depth) in [
            ("run.bounded", bounds(&[DEVELOPER], &[]), PERSON, Depth::Run),
            ("run.paused", "{}".to_owned(), PERSON, Depth::Run),
            ("run.resumed", "{}".to_owned(), PERSON, Depth::Run),
            ("run.stopping", "{}".to_owned(), PERSON, Depth::Run),
            (
                "agent.worker_allowed",
                r#"{"harness_id":"toolu_01","role":"researcher"}"#.to_owned(),
                "null",
                Depth::Turn,
            ),
            ("agent.worker_messaged", messaged, "null", Depth::Turn),
            (
                "agent.worker_refused",
                refusal("null", "null", "paused", NONE),
                "null",
                Depth::Agent,
            ),
            ("agent.review_started", review, "null", Depth::Agent),
            ("agent.review_finished", result, "null", Depth::Agent),
        ] {
            let whole = hive(kind, &data, actor, depth);
            round_trip(&whole);
            let sources = HARNESS_SOURCES.iter().map(Source::as_str);
            for source in sources.chain(["api"]) {
                let other = whole.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
                assert_eq!(
                    read(&other).unwrap_err(),
                    EventError::Bounds,
                    "{kind} from the source {source} is read. Only Hive writes it: hold that in the kind's check in src/event/bounds.rs"
                );
            }
        }
    }
}
