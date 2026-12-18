//! What a process of a session starts with, as the control of a session decides it and hands it
//! to whatever starts the process.

use std::path::PathBuf;

use hive_core::id::ExternalId;

use super::env::EnvPlan;

/// What a process of a session starts with. Its `Debug` shows no key: the environment holds a key
/// only as a [`super::env::KeyValue`].
#[derive(Clone, Debug)]
pub struct Plan {
    /// The harness's program, by an absolute path.
    pub program: PathBuf,
    /// The words of its flags, as [`super::args::render`] gave them.
    pub args: Vec<String>,
    /// What its environment changes.
    pub env: EnvPlan,
    /// The workspace, which is its working folder.
    pub dir: PathBuf,
    /// The session's own folder under the home of the daemon, which holds what was rendered for
    /// it, its stream and the state of what holds its process.
    pub folder: PathBuf,
    /// The harness's id of the session that the process runs: the id that Hive gave a new session
    /// or a fork, or the id of the session that it resumes.
    pub session: ExternalId,
}
