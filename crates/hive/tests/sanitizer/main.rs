//! The doors of a session through a daemon (`docs/concepts/sanitizer.md`, The doors): a prompt, a call and
//! the result of one, in a session that Hive launched and in one that the person started by hand.
//!
//! - `doors.rs`: a planted value that comes through each of them stands in no answer, in no file of the
//!   home and in nothing that the daemon says.
//! - `program.rs`: the same through the daemon and the hooks as the binary runs them, while the daemon serves,
//!   while it is silent or starts, and where there is none.
//! - `budget.rs`: how many calls of a launched session go unjudged with ten sessions beside it.
//! - `allow.rs`: a command that a session runs allows no text.
//! - `keeper.rs`: a planted secret that a launched session writes, on its output or among its errors, stands
//!   in no file of the session. It starts the keeper of a session and no daemon.
//! - `yes.rs`: what `hive sanitize` says of an allowed text without a yes of the person.
//!
//! But for `program.rs` and `yes.rs` the daemon serves its socket in the process of the test, with a vault of invented values
//! (`daemon.rs`), since the launches of a home are said by the test. No test opens a store of the system.

mod allow;
mod budget;
mod daemon;
mod doors;
mod keeper;
mod program;
mod yes;
