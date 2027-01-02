//! A rotation as it was decided: which session the work leaves, what its document says above the text, and
//! what the next session is given beside it.
//!
//! All of it is known when the rotation is asked for, from what the daemon shows of the session. So the
//! wait for a handoff keeps it as it stands ([`super::wait`]), and nothing is read a second time.

use core::num::NonZeroU32;

use hive_core::actor::Actor;
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::{HarnessName, RoleName};
use hive_core::placement::{Placement, Tier};
use hive_core::spine::{EndCause, Generation, RotationCause};
use hive_orch::handoff::format::{From, Front};
use hive_orch::rotation::await_handoff::For;
use hive_orch::rotation::record::Before;
use serde::{Deserialize, Serialize};

use crate::transcript::file::Key;

/// What was asked of the launch of the next session. Each of these is a word of a person ([`Plan::is_of_its_actor`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asks {
    /// The tier that the person names, where they name one.
    pub tier: Option<Tier>,
    /// How many events that are not known the person was shown before they said yes, where they were asked.
    pub unknown_events: Option<NonZeroU32>,
    /// Whether the person says that they closed the session on another system.
    pub closed_elsewhere: bool,
    /// Whether it is the return to a session, which the command names itself, and not the rotation of an agent.
    pub returns: bool,
}

/// A rotation as it was decided.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The project of the run.
    pub project: ProjectId,
    /// The run.
    pub run: RunId,
    /// The name of the run.
    pub run_name: String,
    /// The agent.
    pub agent: AgentId,
    /// The name of the agent.
    pub agent_name: String,
    /// Its role, where it has one.
    pub role: Option<RoleName>,
    /// The session that the work leaves.
    pub session: SessionId,
    /// The harness's own id of it.
    pub harness_id: ExternalId,
    /// Its generation.
    pub generation: Generation,
    /// The node on which it runs.
    pub node: NodeId,
    /// Where it ran, as the log says it.
    pub ran: Placement,
    /// The harness.
    pub harness: HarnessName,
    /// The tier that the router chose, where it chose one.
    pub tier: Option<Tier>,
    /// The name of its account, where it is known.
    pub account: Option<String>,
    /// The name of its node, where it is known.
    pub node_name: Option<String>,
    /// How it ended, or `None` where it lives.
    pub end: Option<EndCause>,
    /// Why the work leaves it.
    pub cause: RotationCause,
    /// What was said to the agent, which the next session takes after the document.
    pub words: Option<String>,
    /// Who asked for the rotation.
    pub actor: Actor,
    /// What they asked of the launch of the next session.
    pub asks: Asks,
}

impl Plan {
    /// Whether what the plan says can be of who asked for it, where its handoff is for `wanted`. A person alone names a
    /// tier, goes on over events that are not known, says that a session is closed elsewhere and returns to one, and only
    /// for them does a session end that lives and did not answer. What policy or the scheduler decides is never theirs.
    pub fn is_of_its_actor(&self, wanted: For) -> bool {
        let is_by_hand = wanted == For::Person;
        match self.actor {
            Actor::Person { .. } => is_by_hand,
            _ => self.asks == Asks::default() && (!is_by_hand || self.end.is_some()),
        }
    }

    /// The session as the record of a rotation names it.
    pub fn before(&self) -> Before {
        Before {
            run: self.run,
            agent: self.agent,
            session: self.session,
            node: self.node,
            end: self.end,
        }
    }

    /// The front matter of the document.
    pub fn front(&self) -> Front {
        Front {
            agent: format!("{}/{}", self.run_name, self.agent_name),
            run: self.run_name.clone(),
            generation: self.generation,
            from: From {
                harness: self.harness.clone(),
                tier: self.tier,
                account: self.account.clone(),
                node: self.node_name.clone(),
            },
            cause: self.cause,
        }
    }

    /// The transcript of the session.
    pub fn transcript(&self) -> Key {
        Key {
            session: self.session,
            harness_id: self.harness_id.clone(),
            worker: None,
        }
    }

    /// The same rotation of a session that ended meanwhile. A crash, a kill or a loss is then the cause.
    #[must_use]
    pub fn ended(self, end: EndCause) -> Self {
        Self {
            end: Some(end),
            cause: if end.is_loss() {
                RotationCause::Loss
            } else {
                self.cause
            },
            ..self
        }
    }
}

/// Who acts where a session rotates by policy: a rule of the installation's own.
///
/// # Panics
///
/// Never: the name reads, as a test of `policy.rs` holds.
pub fn by_policy() -> Actor {
    Actor::Rule {
        rule: "rotation".parse().expect("the name of a rule"),
        project: None,
    }
}

/// Who acts where an idle session writes its handoff: the job of the scheduler that asks for it.
///
/// # Panics
///
/// Never: the name reads, as a test of `policy.rs` holds.
pub fn by_the_job() -> Actor {
    Actor::Schedule {
        schedule: hive_orch::jobs::handoff::NAME
            .parse()
            .expect("the name of a schedule"),
        project: None,
    }
}

#[cfg(test)]
mod tests;
