//! The scenario runner: a person at a terminal, for a test.
//!
//! It plays a scenario two ways.
//!
//! - **On the bench** ([`bench`](mod@bench)). The fake sessions run on engines of the test's
//!   process, what they say is carried straight to an adapter, and the events go into a golden
//!   log. No process, no socket and no clock but the scenario's own is in play. It is how a golden
//!   log is made, and how twelve hours play in seconds.
//! - **Live** ([`play`]). The runner starts a server on a temporary home and a port that the
//!   system hands out ([`server`]), starts each fake session as a process ([`process`]), grants
//!   their steps one at a time ([`conductor`]), drives the command line and the API where the
//!   scenario says so, and ends every process that it started.
//!
//! Until the daemon exists, the server of a live play is the mock server on a golden log. The
//! daemon takes its place behind the same trait, [`server::Server`]. [`live`] holds the live
//! phase of the API on a server whose log grows.

pub mod bench;
pub mod conductor;
pub mod home;
pub mod live;
pub mod play;
pub mod process;
pub mod server;
