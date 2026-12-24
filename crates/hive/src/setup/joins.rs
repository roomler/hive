//! What setup takes from blocks B12 and B14, in one place: the modules of setup take these from
//! here alone.
//!
//! | Item | Block | Used by | What it is |
//! |---|---|---|---|
//! | [`pause`] | B14 | `steps.rs`, `remove.rs`, `record.rs` | the one wait of real time outside the runtime, between two tries of a step that the system refused |
//! | `HomeLock` | B14 | `steps.rs` | the lock of a home, which its daemon holds as long as it runs |
//! | `make_own_folder`, `create_own`, `read_own` | B14 | `record.rs` | a folder and a file of the home, with the rights of the home, and the reading of a file of the home that refuses a link and a file that is not the user's own |
//! | `let_others_write` | B14 | the tests of `record.rs` | a file of the home that others may change, on every system: on Windows through the DACL of the file |
//! | [`is_hives_own_handler`], [`is_hives_own_status_line`] | B12 | `harness.rs` | whose an entry of a profile of Claude Code is |
//! | [`names_profile`] | B12 | `harness.rs` | whether a status line that is not as setup wrote it is of a profile all the same |
//! | [`wraps_hive`], [`runs_hives_line`] | B12 | `harness.rs` | whether an entry that is not Hive's own runs its program all the same |
//! | [`read_points`] | B12 | `harness.rs` | the points of Claude Code that the adapter reads and its setup registers |
//! | [`setup_claude`] | B12 | `command.rs` | the command `hive setup claude`, which alone writes a profile |

#[cfg(test)]
pub(crate) use crate::daemon::home::testing::let_others_write;
pub(crate) use crate::daemon::home::{create_own, make_own_folder, read_own};
pub(crate) use crate::daemon::lock::HomeLock;
pub use crate::daemon::sources::pause;
pub(crate) use crate::setup::claude::files::{Files, OsFiles};
pub use crate::setup::claude::main as setup_claude;
pub(crate) use crate::setup::claude::record::{
    read as read_kept, read_http as read_kept_http, record_folder, remove as remove_kept,
};
pub(crate) use crate::setup::claude::{home_node, options as claude_options, profile_key};
pub use hive_claude::setup::whose::{names_profile, runs_hives_line};
pub use hive_claude::setup::{is_hives_own_handler, is_hives_own_status_line, wraps_hive};

use hive_claude::hooks::point::HookPoint;

/// The names of the points of Claude Code that block B12's adapter reads and its setup registers.
pub fn read_points() -> impl Iterator<Item = &'static str> {
    HookPoint::READ.iter().map(|point| point.name())
}
