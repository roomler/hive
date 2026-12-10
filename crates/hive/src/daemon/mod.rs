//! The daemon: one process for a home, which takes what the harnesses say, keeps the log, and
//! serves the API on the loopback address.
//!
//! - [`home`]: the home directory, and the file that says where the API is.
//! - [`sources`]: the system's clock and the system's randomness, the one place that reads them.
//! - [`hub`]: the daemon without a socket: one request in, one answer out.
//! - [`listen`]: the socket, the start and the clean stop.
//! - [`diagnostics`]: the writer of what the daemon says on its standard error while it serves,
//!   which no request waits on.
//!
//! The walking skeleton runs in the foreground: `hive daemon` serves until it is interrupted, or
//! with `--until-stdin-ends` until its standard input ends, which is how a program that started it
//! stops it on every system. Block B14 adds the lock of the home, the start in the background, the
//! stop from another command line and the start at logon.

pub mod diagnostics;
pub mod home;
pub mod hub;
pub mod listen;
pub mod sources;
