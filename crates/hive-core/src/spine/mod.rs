//! The spine: the nested things that carry every number in Hive.
//!
//! A run belongs to a project, and projects form a tree. A run owns its agents, which form a tree
//! below its coordinator, or in a workflow one tree for each step that started an agent, and one
//! tree for each agent that a template started. An agent
//! lives through sessions, one generation after another. A session holds turns, and a turn holds
//! steps (`docs/architecture.md`, section 4). Cost, time and status are measured on steps and
//! summed upward.
//!
//! The run, the agent, the session, the turn and the step are projections, as the crate says: each
//! is the state of one thing as the events so far leave it, built again from the events when its
//! shape changes. No event carries one of them whole, so a record holds its end beside its start
//! and fills in a field, such as the model of an observed placement, once the harness has reported
//! it.
//!
//! An end is what the record says now. A later event can take it back, as when a session is
//! resumed or the agent of an adopted run comes back. That is why every `end` is an `Option`.
//!
//! A rule that holds within one value is kept when the value is made and when it is read: such a
//! value is made from its fields by `new`, which refuses fields that break a rule, and it is read
//! through the same check. A rule that spans several values (a tree, the generations of an agent)
//! is checked by a function here. The daemon calls such a function before it accepts a command,
//! and a projection calls it and reports a breach as a finding. Reading an event never calls it,
//! because events arrive late and out of order. That an end does not come before its start is a
//! finding and no reason to refuse a value: the two times may come from the clocks of two nodes,
//! and clocks on different nodes differ (`docs/concepts/event.md`).

use core::fmt;
use std::collections::BTreeMap;

mod agent;
mod project;
mod run;
mod session;
mod turn;
mod workflow;

pub use agent::{Agent, AgentEnd, AgentFields, AgentOutcome, AgentRole, Hosting, check_agents};
pub use project::{Project, ProjectFields, check_projects};
pub use run::{Run, RunEnd, RunFields, RunOutcome, Shape, Trigger, check_runs, shape_of};
pub use session::{
    EndCause, Generation, RotationCause, Session, SessionEnd, SessionFields, check_generations,
    current_session,
};
pub use turn::{Prompter, Step, StepKind, Turn, TurnEnd, TurnEndCause};
pub use workflow::StepInstance;

/// A rule of the spine that a value breaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpineError {
    /// A project or an agent names itself as its parent.
    OwnParent,
    /// A parent that is not among the values checked.
    UnknownParent,
    /// Parents that lead in a circle, so the values do not form a tree.
    Cycle,
    /// The same id twice among the values checked.
    Duplicate,
    /// Two projects with one name under one parent, two runs with one name in one project, or two
    /// agents with one name in one run, so that one address names two things.
    DuplicateName,
    /// A run started by another run that does not name it, or a run that names a parent run
    /// without having been started by one.
    RunParent,
    /// A run whose actor cannot have pulled its trigger, such as a schedule for a person's prompt.
    StartedBy,
    /// A run that a ticket event started and that names no ticket.
    NoTicket,
    /// A run that names the step of a workflow that opened it while no rule of a parent run's
    /// workflow started it, or one that a rule of a parent run started and that names no step.
    RunStep,
    /// A run that names the going of a loop while no loop started it, or one that a loop started
    /// and that names none.
    RunLoop,
    /// A run of one agent or of a swarm with more than one agent that names neither a parent nor a
    /// template, or a run of no shape with an agent that names neither.
    Root,
    /// An agent that names a step of a workflow in a run that is no workflow, or an agent without
    /// a parent in a workflow run that names neither a step nor a template.
    Step,
    /// An agent that names more than one of the agent, the step of a workflow and the template that
    /// started it. One of them started it, or the run itself did.
    ParentAndStep,
    /// An agent of another run among the agents of a run.
    OtherRun,
    /// An in-session worker without a parent. Its sessions are hosted inside its parent's
    /// harness session, so it has a parent.
    InSessionRoot,
    /// A chosen placement whose account is not one the person listed, while the source of the
    /// account can only choose a listed one.
    AccountNotListed,
    /// A chosen placement that names an account while its reason names no source of the account.
    AccountWithoutSource,
    /// A chosen placement that names its own tier as the tier it was lowered from.
    DowngradedToSame,
    /// A chosen placement at the tier `max` that names a tier it was lowered from. Nothing is
    /// lowered to `max`.
    DowngradedToMax,
    /// A session of another agent among the sessions of one.
    OtherAgent,
    /// A generation of 0. The first generation is 1.
    GenerationZero,
    /// Generations of one agent that do not run 1, 2, 3 without a gap.
    GenerationGap,
    /// More than one session of one agent that has not ended, whichever generations they are. An
    /// agent has at most one live session.
    TwoLiveSessions,
    /// A first session that names the cause of a rotation.
    RotationCause,
    /// A first session whose harness, account, node or workspace was kept from the generation
    /// before it, which it does not have.
    KeptOnFirst,
    /// A session whose harness, node or workspace was kept from the generation before, and that
    /// runs on another one than that generation did.
    KeptMoved,
    /// A generation after one that crashed, was killed or was lost, that names a rotation cause
    /// other than `loss`. One that names no cause is no finding.
    LossNotNamed,
}

impl fmt::Display for SpineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OwnParent => "a project or an agent is not its own parent",
            Self::UnknownParent => "the parent is not known",
            Self::Cycle => "parents lead in a circle",
            Self::Duplicate => "the same id appears twice",
            Self::DuplicateName => "one name appears twice where it is an address",
            Self::RunParent => "a run names a parent run exactly when another run started it",
            Self::StartedBy => "the actor does not fit the trigger",
            Self::NoTicket => "a run that a ticket started names the ticket",
            Self::RunStep => {
                "a run names the step that opened it exactly when a rule of a parent run started it"
            }
            Self::RunLoop => "a run names the going of a loop exactly when a loop started it",
            Self::Root => {
                "a run of one agent or of a swarm has one root that no template started, and a run of no shape none"
            }
            Self::Step => {
                "an agent names a step only in a workflow run, where every root names a step or a template"
            }
            Self::ParentAndStep => "an agent names at most one of a parent, a step and a template",
            Self::OtherRun => "an agent works on another run",
            Self::InSessionRoot => "an in-session worker has a parent",
            Self::AccountNotListed => "this source of an account chooses a listed account",
            Self::AccountWithoutSource => "a reason without a source of the account names no account",
            Self::DowngradedToSame => "a tier is not lowered to itself",
            Self::DowngradedToMax => "no tier is lowered to max",
            Self::OtherAgent => "a session belongs to another agent",
            Self::GenerationZero => "a generation is 1 or more",
            Self::GenerationGap => "generations run 1, 2, 3 without a gap",
            Self::TwoLiveSessions => "an agent has at most one session that has not ended",
            Self::RotationCause => "g1 names no cause of a rotation",
            Self::KeptOnFirst => "g1 has no generation before it whose part it kept",
            Self::KeptMoved => {
                "a harness, a node or a workspace that was kept is the one of the generation before"
            }
            Self::LossNotNamed => {
                "a generation after a crash, a kill or a loss that names a cause names the loss"
            }
        })
    }
}

impl std::error::Error for SpineError {}

/// Defines a value that keeps the rules of its fields: a newtype over them, made by `new` and read
/// through the same check. The fields are read through the value and never changed in it.
macro_rules! checked {
    ($(#[$doc:meta])* $name:ident($fields:ident) = $text:tt) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(try_from = $text, into = $text)]
        pub struct $name($fields);

        impl $name {
            /// Makes the value from its fields, or says which rule they break.
            pub fn new(fields: $fields) -> Result<Self, $crate::spine::SpineError> {
                fields.check()?;
                Ok(Self(fields))
            }

            /// The fields, to change them and make the value again.
            pub fn into_fields(self) -> $fields {
                self.0
            }
        }

        impl core::ops::Deref for $name {
            type Target = $fields;

            fn deref(&self) -> &$fields {
                &self.0
            }
        }

        impl TryFrom<$fields> for $name {
            type Error = $crate::spine::SpineError;

            fn try_from(fields: $fields) -> Result<Self, $crate::spine::SpineError> {
                Self::new(fields)
            }
        }

        impl From<$name> for $fields {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}
pub(crate) use checked;

/// Where the walk of [`check_forest`] has been.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// On the walk that is under way.
    OnWalk,
    /// Known to lead to a root.
    Settled,
}

/// Checks that ids with at most one parent each form a forest: no id appears twice, every parent is
/// known, and following parents always reaches a root.
///
/// Each id is walked over once: a walk upward stops at a root or at an id already settled, and
/// then everything on it is settled. So a chain of n ids costs n steps, and not n times n.
fn check_forest<K: Ord + Copy>(
    links: impl IntoIterator<Item = (K, Option<K>)>,
) -> Result<(), SpineError> {
    let mut parents = BTreeMap::new();
    for (id, parent) in links {
        if parents.insert(id, parent).is_some() {
            return Err(SpineError::Duplicate);
        }
    }
    let mut seen = BTreeMap::new();
    let mut walk = Vec::new();
    for &start in parents.keys() {
        let mut at = Some(start);
        while let Some(id) = at {
            match seen.get(&id) {
                Some(Seen::Settled) => break,
                Some(Seen::OnWalk) => return Err(SpineError::Cycle),
                None => {}
            }
            seen.insert(id, Seen::OnWalk);
            walk.push(id);
            at = parents.get(&id).copied().flatten();
            if at.is_some_and(|parent| !parents.contains_key(&parent)) {
                return Err(SpineError::UnknownParent);
            }
        }
        for id in walk.drain(..) {
            seen.insert(id, Seen::Settled);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forest_has_known_parents_and_no_circle() {
        let forest = check_forest([(1, None), (2, Some(1)), (3, Some(1)), (4, None)]);
        assert_eq!(forest, Ok(()));
        for (links, error) in [
            (vec![(1, None), (2, Some(9))], SpineError::UnknownParent),
            (vec![(1, None), (1, None)], SpineError::Duplicate),
            (vec![(1, Some(1))], SpineError::Cycle),
            (
                vec![(1, None), (2, Some(3)), (3, Some(2))],
                SpineError::Cycle,
            ),
            (
                vec![(5, Some(1)), (1, Some(2)), (2, Some(3)), (3, Some(1))],
                SpineError::Cycle,
            ),
        ] {
            assert_eq!(check_forest(links.clone()), Err(error), "{links:?}");
        }
    }

    #[test]
    fn a_long_chain_is_walked_once() {
        // Walked from every id to the root, this chain takes some five thousand million steps. The
        // first id walked is the far end, so the first walk is the whole chain.
        let n: u32 = 100_000;
        let chain = (0..n).map(|id| (id, (id + 1 < n).then_some(id + 1)));
        assert_eq!(check_forest(chain), Ok(()));
        let circle = (0..n).map(|id| (id, Some((id + 1) % n)));
        assert_eq!(check_forest(circle), Err(SpineError::Cycle));
    }
}
