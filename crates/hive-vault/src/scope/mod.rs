//! Scope: the projects, the roles and the nodes that may use a handle (`docs/concepts/vault.md`,
//! scope and audit).
//!
//! A scope is three lists, and no policy language. Each list is every one, or only those named.
//!
//! - **Projects.** A project that the scope names covers the projects below it. A sealed project
//!   inherits no handle: it, and what lies below it, is covered only where the scope names it or a
//!   project between it and its seal. "Every project" is the installation: it covers a use
//!   outside any project, and every project but those under a seal.
//! - **Roles.** A use by an agent of a role that the list does not name is refused. A use with no
//!   role, as one of Hive's own or outside any run, needs every role.
//! - **Nodes.** A use on a node that the list does not name is refused, and so is a use on any
//!   node but the one that holds the value: the value never leaves its node.
//!
//! The files of a project tighten what its line may use as well: a project whose file lists
//! handles under `[limits]` lets the projects below it, down to the next seal, use those alone
//! ([`Step::limit`]). Above a seal, no limit and no scope reaches below it.
//!
//! [`allows`] decides a use from what the record of the handle holds, its handle, its node and its
//! scope, and the use alone, and names the first rule that refuses it, in the order node, project,
//! role, as the reason of `secret.denied`. A handle that the vault does not hold is refused as
//! `unknown` before any of them, by the vault.
//!
//! [`Scope`] and [`Reach`] are those of the core (`hive_core::handle`), where the kinds of the
//! vault carry them.

use hive_core::actor::Actor;
use hive_core::event::secret::DenyReason;
use hive_core::handle::Handle;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RoleName;
use hive_registry::kinds::project::HandlePattern;

pub use hive_core::handle::{Reach, Scope};

#[cfg(test)]
mod tests;

/// One project of the line of a use, as the project tree gives it (block B27).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The project.
    pub project: ProjectId,
    /// Whether it is sealed.
    pub sealed: bool,
    /// The handles that its file lets it and the projects below it use, down to the next seal, or
    /// `None` where its file lists none. A sealed project with no list is given no handle.
    pub limit: Option<Vec<HandlePattern>>,
}

/// The project of a use and the projects above it, the nearest first, up to the root of the tree.
/// Empty for a use outside any project.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Line(pub Vec<Step>);

/// The ids of the tree of a use, each with the ids above it: none, a run, an agent of it, or a
/// session of that agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tree {
    /// The run.
    pub run: Option<RunId>,
    /// The agent.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: Option<SessionId>,
}

/// A use that someone asks the vault for: where, in which run, project and role, and who asks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UseOf {
    /// The node of the use.
    pub node: NodeId,
    /// The run, the agent and the session of the use, which the event of the use names.
    pub tree: Tree,
    /// The project of the use and its line.
    pub line: Line,
    /// The role of the agent, or `None`.
    pub role: Option<RoleName>,
    /// Who asked: none where Hive delivers at the start of a session, a person, a schedule or a
    /// rule. Never an agent: the agent of a use is the tree's. A use outside any run names
    /// someone.
    pub actor: Option<Actor>,
}

/// Whether a handle held on `node` under `scope` may be used by `of`, or the first rule that refuses
/// it, in the order node, project, role.
pub fn allows(handle: &Handle, node: &NodeId, scope: &Scope, of: &UseOf) -> Result<(), DenyReason> {
    if of.node != *node || !scope.nodes.covers(&of.node) {
        return Err(DenyReason::Node {});
    }
    if !project_allows(handle, &scope.projects, &of.line) {
        return Err(DenyReason::Project {});
    }
    let role = match &of.role {
        Some(role) => scope.roles.covers(role),
        None => matches!(scope.roles, Reach::Every {}),
    };
    if !role {
        return Err(DenyReason::Role {});
    }
    Ok(())
}

/// Whether the projects of a scope, `projects`, cover a use of `handle` on `line`.
///
/// The line is walked up from the project of the use. Each project up to and including the nearest
/// seal must let the handle through its file: a list of handles that covers it, or no list where
/// the project is not sealed. A project named on the way covers the use. Past the nearest seal
/// nothing reaches below it, so the use is covered where a project up to it was named; at the root
/// of a line with no seal, `Every` covers it too. A use with no project needs `Every`.
fn project_allows(handle: &Handle, projects: &Reach<ProjectId>, line: &Line) -> bool {
    let mut named = false;
    for step in &line.0 {
        let through = match &step.limit {
            Some(limit) => limit.iter().any(|pattern| pattern.covers(handle)),
            None => !step.sealed,
        };
        if !through {
            return false;
        }
        if let Reach::Only { only } = projects
            && only.contains(&step.project)
        {
            named = true;
        }
        if step.sealed {
            return named;
        }
    }
    named || matches!(projects, Reach::Every {})
}
