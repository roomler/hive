//! The checks of a release on a clean runner of the workflow `release.yml`: the install of the
//! archive of the release as a person makes it, and its undo.
//!
//! [`install`] changes the user's own folder, path, start at logon and a profile of the harness,
//! so it runs only where `HIVE_RELEASE_CHECK` names the archive under test, which the job
//! `install` of the workflow sets on a fresh runner of the forge, through `just release-check`.
//! Nobody sets it on a machine of their own: without it each test of [`install`] passes at once
//! and touches nothing. The harness is the fake harness of the test kit, on the path as `claude`.
//!
//! - [`files`]: the list of every file and folder under a folder, and what differs between two
//!   lists (decision D9 of block B22: the signatures of block B25's `nodes::files`, which this
//!   module gives way to once B25's test kit holds it).
//! - [`install`]: the list of the user's folder and of what the system holds for the user, setup
//!   from the archive, `hive doctor --json` green, the web UI served, setup again changing
//!   nothing, undo with `--remove-home`, and the lists again, equal.

mod files;
mod install;

/// The variable that names the archive under test, and lets these tests change the user's own
/// settings.
pub(crate) const CHECK_VAR: &str = "HIVE_RELEASE_CHECK";
