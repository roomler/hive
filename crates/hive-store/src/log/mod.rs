//! The moving parts of the log: the writer thread that owns the one writer of a store on SQLite
//! ([`writer`]), and the framework that follows the log with every projection of the daemon
//! ([`follow`]), with the fold of the groups that ended past the hold ([`fold`]).

pub mod fold;
pub mod follow;
pub mod writer;
