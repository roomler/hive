//! The binary: the daemon, the node agent, the terminal UI and the command line, as modes of one program.
//!
//! Not built yet. Each module named below is a folder that belongs to one block of the build plan.
//! `plan/owners.toml` says which.

pub mod accounts;
pub mod attach;
pub mod cli;
pub mod converse;
pub mod daemon;
pub mod doctor;
pub mod enforce;
pub mod import;
pub mod node;
pub mod rotation;
pub mod rules;
pub mod sanitizer;
pub mod scheduler;
pub mod selftest;
pub mod setup;
pub mod templates;
pub mod transcript;
pub mod update;
pub mod vault;
