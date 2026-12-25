//! The points on an agent's path where a rule can stand.

use super::ask::Can;

/// A point on an agent's path: a hook of the harness's lifecycle, or the tool gateway.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum Point {
    /// A prompt is submitted, typed by the person or put in by nobody.
    PromptSubmitted,
    /// A tool is about to be called.
    ToolAboutToRun,
    /// A tool's result comes back.
    ToolResultBack,
    /// The harness asks whether a tool call may run.
    ///
    /// The rule list never grants a permission. An answer that goes on
    /// ([`Go::On`](super::Go::On)) says that the list did not decide, and the harness asks as it
    /// would without Hive. A rule's [`Allow`](super::Action::Allow) says that this rule has no
    /// objection, and the next rule is asked. A yes comes as the answer to the needs-you item that
    /// a rule raised ([`Raise`](super::Action::Raise)), given by the person or by a standing rule
    /// (`docs/concepts/needs-you.md`, the path of an item), and goes back through the adapter's
    /// command that answers a permission. A refusal of the list is a no.
    PermissionRequested,
    /// A worker is about to start: a sub-agent spawn.
    WorkerAboutToStart,
    /// A worker stopped.
    WorkerStopped,
    /// The session waits for the person.
    Idle,
    /// The harness is about to compact the session.
    Compacting,
    /// The session is about to be rotated.
    SessionAboutToRotate,
    /// The session is about to be closed or cleared.
    SessionAboutToClose,
    /// An agent says it is done.
    AgentSaysDone,
    /// A run is about to start.
    RunAboutToStart,
    /// A run has ended.
    RunEnded,
}

impl Point {
    /// Every point.
    pub const ALL: &'static [Point] = &[
        Self::PromptSubmitted,
        Self::ToolAboutToRun,
        Self::ToolResultBack,
        Self::PermissionRequested,
        Self::WorkerAboutToStart,
        Self::WorkerStopped,
        Self::Idle,
        Self::Compacting,
        Self::SessionAboutToRotate,
        Self::SessionAboutToClose,
        Self::AgentSaysDone,
        Self::RunAboutToStart,
        Self::RunEnded,
    ];

    /// The most that an answer may do at the point, whatever the harness lets a hook do there.
    /// What an answer may do at a point is what the harness lets it do
    /// ([`Ask::can`](super::Ask::can)) and this, both ([`Can::and`]).
    ///
    /// At [`Point::PermissionRequested`] it leaves out a rewrite: a rewritten request is a yes in
    /// the harness's own form, and the reply never grants a permission. It refuses, holds and adds
    /// context there.
    ///
    /// A use of a template is started at the points of minutes alone ([`Can::start`]). At the others
    /// the harness waits in the ask, for less time than a script or an agent may take. Nothing else
    /// is left out at any point.
    pub const fn most(self) -> Can {
        let most = match self {
            Self::PermissionRequested => Can::new(true, true, false, true),
            _ => Can::new(true, true, true, true),
        };
        match self.wait() {
            Wait::Minutes => most.starting(),
            Wait::Milliseconds | Wait::Seconds => most,
        }
    }

    /// How long the point can wait for its answer. Every request of every session passes the
    /// points of milliseconds.
    pub const fn wait(self) -> Wait {
        match self {
            Self::PromptSubmitted
            | Self::ToolAboutToRun
            | Self::ToolResultBack
            | Self::PermissionRequested => Wait::Milliseconds,
            Self::WorkerAboutToStart
            | Self::WorkerStopped
            | Self::Idle
            | Self::Compacting
            | Self::SessionAboutToRotate
            | Self::SessionAboutToClose => Wait::Seconds,
            Self::AgentSaysDone | Self::RunAboutToStart | Self::RunEnded => Wait::Minutes,
        }
    }
}

/// How long a point can wait.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Wait {
    /// Milliseconds: code only.
    Milliseconds,
    /// Seconds: code or a script.
    Seconds,
    /// Minutes, where nothing runs or nothing depends on the answer yet: code, a script or an
    /// agent.
    Minutes,
}

impl Wait {
    /// Whether a rule that runs this may stand on a point that waits this long. An agent never
    /// stands on a point of milliseconds or seconds.
    pub const fn may_run(self, runner: Runner) -> bool {
        match runner {
            Runner::Code => true,
            Runner::Script => !matches!(self, Self::Milliseconds),
            Runner::Agent => matches!(self, Self::Minutes),
        }
    }
}

/// What a rule's action runs: built-in code, or a template that is a script or an agent.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Runner {
    /// Code, built in.
    Code,
    /// A template that runs a script.
    Script,
    /// A template that runs an agent.
    Agent,
}
