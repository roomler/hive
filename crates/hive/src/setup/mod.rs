//! `hive setup`: puts Hive in place for one user, with no rights of an administrator, and
//! `hive setup --undo` takes it out again. Block B22 builds it in parts. This part holds what the
//! steps of setup read and write, each with its tests:
//!
//! - [`layout`]: where setup puts the binary and the home, with and without a prefix.
//! - [`record`]: the record of the home, `<home>/setup/install.json`, which undo and
//!   `hive doctor` read.
//! - [`session`]: the user of the process and the session that it runs in, which refuse an
//!   elevated process and say whether the system's start at logon is reached.
//! - [`path`]: the folder of the binary on the user's path, in the start files of the shells on
//!   macOS and Linux and in the value `Path` of the user's registry on Windows (`registry`),
//!   and taken out again.
//! - [`guard`]: refuses to put an older binary over a database that a newer Hive wrote.
//! - [`joins`]: what setup takes from blocks B12 and B14, in one place.
//!
//! The modules named `claude` and `toolbelt` are folders that `plan/owners.toml` gives to blocks
//! B12 and B41. Their lines stay.

pub mod claude;
pub mod toolbelt;

pub mod guard;
pub mod joins;
pub mod layout;
pub mod path;
pub mod record;
#[cfg(windows)]
pub mod registry;
pub mod session;
