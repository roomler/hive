//! What a placement is asked for.

use core::fmt;
use core::str::FromStr;
use std::collections::BTreeSet;

use hive_adapter::Capability;
use hive_core::event::artifact::WorkspacePath;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::name::{RoleName, RuleName};
use hive_core::placement::{Placement, Tier};

/// A request for a placement: what it is for, and what the work is.
///
/// It names places by their ids and paths inside a workspace, and never a place on a machine.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Request {
    /// What the placement is for, which decides the parts that the router chooses.
    pub for_: For,
    /// The project of the work, which is the run's where there is a run. The routes of the policy
    /// may be of this project, of its ancestors or of the installation's own, and a placement names
    /// the project of the route that chose a part and not this one.
    pub project: ProjectId,
    /// The run, where there is one.
    pub run: Option<RunId>,
    /// The role of the agent, where it has one. A route may match on it.
    pub role: Option<RoleName>,
    /// The kind of the task, as the plan names it or a label gives it. A route may match on it.
    pub kind: Option<TaskKind>,
    /// The paths the task will touch, inside its workspace. A route may match on them.
    pub paths: Vec<WorkspacePath>,
    /// The capabilities the role needs of a harness, such as a hook that can block.
    pub needs: BTreeSet<Capability>,
    /// The workspaces of the project that the task may run in, in the order the project gives
    /// them. On a node that has more than one of them, the first is taken.
    pub workspaces: Vec<WorkspaceId>,
    /// The failure this request retries after, where it is a step of escalation.
    pub retry: Option<Retry>,
}

impl Request {
    /// A request for a placement in a project, with nothing more said: no role, no kind, no path,
    /// no need, no workspace and no retry.
    pub fn new(for_: For, project: ProjectId) -> Self {
        Self {
            for_,
            project,
            run: None,
            role: None,
            kind: None,
            paths: Vec::new(),
            needs: BTreeSet::new(),
            workspaces: Vec::new(),
            retry: None,
        }
    }
}

/// What a placement is for. It decides which parts of the placement the router chooses, and so
/// which sources of the reason it fills (the doc of [`Router`](super::Router)).
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum For {
    /// A session that Hive launches: the router chooses the harness, the tier, the account, the
    /// node and the workspace. Its decision is recorded at the level `advise` or `enforce`.
    Launch,
    /// A worker inside its parent's session. It runs in the parent's harness, on the parent's node,
    /// in the parent's workspace and on the parent's account, and the router chooses its tier.
    Worker {
        /// The parent agent.
        parent: AgentId,
        /// The placement of the parent's session.
        placement: Placement,
    },
    /// The next session of a rotation. It keeps the harness, the node and the workspace of the
    /// session before it, and the tier binds again. Where the cache of the session before is warm
    /// and the tier is the same, it keeps the model, the effort and the account as well.
    Rotation {
        /// The session rotated.
        of: SessionId,
        /// The placement of the session rotated.
        placement: Placement,
    },
    /// A session that Hive observes and did not place, such as one the person started by hand.
    /// The router decides its tier, and takes everything else as the session was found. The
    /// decision is recorded at the level `shadow` and nowhere else.
    Observed {
        /// What the session was found with.
        placement: Placement,
    },
}

/// A retry after a failed check, one step up the ladder of the route that it names by its name
/// and its project, as the source of the tier of the placement that failed names them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Retry {
    /// The tier that failed.
    pub failed: Tier,
    /// The name of the route whose ladder it is.
    pub rule: RuleName,
    /// The project whose routes file declares that route, or `None` for a route of the
    /// installation's own. A route of the same name that another project declares has a ladder of
    /// its own, which the retry does not climb.
    pub project: Option<ProjectId>,
}

/// The kind of a task, such as `mechanical` or `bulk-read`, as a plan names it or a label gives
/// it. It is a name by the rule of every name of `hive_core::name`: 1 to 64 of lowercase ASCII
/// letters, digits, `-` and `_`, with a letter or a digit first, and none that Windows reserves.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TaskKind(String);

impl TaskKind {
    /// The kind of this name, or `None` where the text is no name.
    pub fn new(name: &str) -> Option<Self> {
        RoleName::from_str(name).ok().map(|_| Self(name.to_owned()))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TaskKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
