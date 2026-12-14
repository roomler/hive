//! The moving parts of the log: the writer thread that owns the one writer of a store on SQLite
//! ([`writer`]), and the framework that follows the log with every projection of the daemon
//! ([`follow`]).

pub mod follow;
pub mod writer;
