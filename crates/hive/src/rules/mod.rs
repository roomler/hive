//! The interceptor in the daemon: the list in force, made from the build and the installation's
//! file, published for the shim and printed by `hive rules`.
//!
//! - [`file`](mod@file) reads the installation's file `rules.toml` through the registry into the
//!   definitions of the list, and gives none where the file does not load.
//! - [`making`] makes the list in force from the sanitizer's rules of the build, the rules built
//!   into Hive ([`order`]) and the rules of the file `rules.toml` of the installation. A list
//!   that is refused leaves the one before it in force. At the start of the daemon there is no list
//!   before it, and [`start`] holds what a refused file would decide and asks the person.
//! - [`table`] is the file `<home>/rules/list.json`, which the daemon writes at each change of
//!   the list in force and which the shim and `hive rules` read.
//! - [`daemon`] is what the daemon keeps of them: the asker of the list in force, made at its
//!   start and again after each scan that changed the file.
//!
//! - [`hook`] is the way back: the job of a hook asks the list in force, and its decisions become
//!   events of the log in the batch of the input that asked, before the reply.
//! - [`ids`] draws the ids of those decisions from the seed of the hook's stamp.
//! - [`fallback`] is the shim's answer where the daemon did not answer in time, by the table.

pub mod daemon;
pub mod fallback;
pub mod file;
pub mod hook;
pub mod ids;
pub mod making;
pub mod order;
pub mod start;
pub mod table;
