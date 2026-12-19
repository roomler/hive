//! The interceptor in the daemon: the list in force, made from the build and the installation's
//! file, published for the shim and printed by `hive rules`.
//!
//! - [`file`](mod@file) reads the installation's file `rules.toml` through the registry into the
//!   definitions of the list, and gives none where the file does not load.
//! - [`making`] makes the list in force from the sanitizer's rules of the build, the rules built
//!   into Hive ([`order`]) and the rules of the file `rules.toml` of the installation. A list
//!   that is refused leaves the one before it in force.
//! - [`table`] is the file `<home>/rules/list.json`, which the daemon writes at each change of
//!   the list in force and which the shim and `hive rules` read.
//!
//! The way back from the job of a hook to the harness, the shim's answer where the daemon is not
//! in time and the ids of the decisions come with the third lane of block B28.

pub mod file;
pub mod making;
pub mod order;
pub mod table;
