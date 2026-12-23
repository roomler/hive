//! The part of the daemon that holds the sessions Hive launched (block B32, step 6).
//!
//! Each launched session runs under a keeper of its own: a process that the daemon starts
//! detached, which holds the harness and every process that the harness starts, so that a restart
//! of the daemon never ends a session and a stop leaves no process of it behind.
//!
//! - [`tree`]: the tree of a session's processes, and its end on the three systems.
//! - [`start`]: the start of the harness, with an environment that is built in one piece and
//!   overwritten after it, since it may hold a value of the vault.
//! - [`keeper`]: the keeper of one session, which the program runs in its mode `keep`: it holds
//!   the harness in its tree, keeps the stream, and answers the daemon on the loopback address.
//! - [`spawn`]: the daemon's spawn of the processes of launched sessions, each in a keeper of its
//!   own, which the control of Claude Code starts, steers, ends and takes up again.
//! - [`part`]: the part `launched`, which holds the sessions that the daemon launched across its
//!   restarts, takes each up again at its start, and does what their commands ask.
//! - [`commands`]: the commands of the sessions, launch, prompt, interrupt and stop, answered over
//!   what the part holds, and the seams through which a launch goes.

pub mod commands;
pub mod keeper;
pub mod part;
pub mod spawn;
pub mod start;
pub mod tree;
