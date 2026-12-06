//! Runs, the planner, swarms, the workflow state machine, loops, scheduler, inbox.
//!
//! Not built yet. Each module named below is a folder that belongs to one block of the build plan.
//! `plan/owners.toml` says which.

pub mod handoff;
pub mod inbox;
pub mod jobs;
pub mod loops;
pub mod messages;
pub mod pack;
pub mod planner;
pub mod rotation;
pub mod routes;
pub mod runs;
pub mod schedules;
pub mod swarm;
pub mod tasks;
pub mod templates;
pub mod timers;
pub mod tracker;
pub mod turns;
pub mod workflow;
pub mod worktree;
