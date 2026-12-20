//! The part of the daemon that holds the sessions Hive launched (block B32, step 6).
//!
//! Each launched session runs under a keeper of its own: a process that the daemon starts
//! detached, which holds the harness and every process that the harness starts, so that a restart
//! of the daemon never ends a session and a stop leaves no process of it behind.
//!
//! - [`tree`]: the tree of a session's processes, and its end on the three systems.

pub mod tree;
