//! `hive setup`: puts Hive in place for one user, with no rights of an administrator, and
//! `hive setup --undo` takes it out again. Block B22 builds it in parts. This part holds what the
//! steps of setup read and write, each with its tests:
//!
//! - [`layout`]: where setup puts the binary and the home, with and without a prefix.
//! - [`record`]: the record of the home, `<home>/setup/install.json`, which undo and
//!   `hive doctor` read.
//! - [`session`]: the user of the process and the session that it runs in, which refuse an
//!   elevated process and say whether the system's start at logon is reached.
//! - [`path`]: the marked block of a start file of a shell, and the list of folders of Windows'
//!   `Path` value, as pure functions.
//! - [`joins`]: what setup takes from blocks B12 and B14, in one place.
//!
//! The modules named `claude` and `toolbelt` are folders that `plan/owners.toml` gives to blocks
//! B12 and B41. Their lines stay.

pub mod claude;
pub mod toolbelt;

pub mod joins;
pub mod layout;
pub mod path;
pub mod record;
pub mod session;
