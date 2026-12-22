//! The checks of a release on a clean runner of the workflow `release.yml`: the install of the
//! archive of the release as a person makes it, and its undo.
//!
//! [`install`] changes the user's own folder, path, start at logon and a profile of the harness,
//! so it runs only where `HIVE_RELEASE_CHECK` names the archive under test, which the job
//! `install` of the workflow sets on a fresh runner of the forge, through `just release-check`.
//! Nobody sets it on a machine of their own: without it the test of [`install`] that sets Hive up
//! passes at once and touches nothing. The harness is the fake harness of the test kit, on the path as `claude`.
//!
//! - [`files`]: the list of every file and folder under a folder, and what differs between two
//!   lists (decision D9 of block B22: the signatures of block B25's `nodes::files`, which this
//!   module gives way to once B25's test kit holds it).
//! - [`install`]: the list of the user's folder and of what the system holds for the user, setup
//!   from the archive, `hive doctor --json` green, the web UI served, a scenario played through the
//!   hooks that setup wrote ([`scenario`]), setup again changing nothing, undo with
//!   `--remove-home`, and the lists again, equal.
//! - [`page`]: the page `docs/install.md`, whose commands the check of the install runs, and whose
//!   names of commands a test holds to the program on every machine.
//! - [`sample`]: the twelve hours of `ep-7` written into a home by the store of this checkout,
//!   where `HIVE_SAMPLE_OUT` names the folder: the database that the check of the upgrade of the
//!   release after this one starts from.
//! - [`scenario`]: a case of Claude Code that the fake harness of the test kit plays through the
//!   hooks and the status line that setup wrote, into the daemon that setup started, and what that
//!   daemon holds of it.
//! - [`upgrade`]: the release before set up over the sample and this release over it, under a
//!   prefix and a home of the check, where `HIVE_UPGRADE_SAMPLE` names the sample: setup, the
//!   doctor, the events and the views of `ep-7` after the upgrade, and the release before refusing
//!   a database of a newer schema.

mod files;
mod install;
mod page;
mod sample;
mod scenario;
mod upgrade;

/// The variable that names the archive under test, and lets these tests change the user's own
/// settings.
pub(crate) const CHECK_VAR: &str = "HIVE_RELEASE_CHECK";
