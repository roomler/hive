//! Event log, projections, blobs, full-text index.
//!
//! Not built yet. Each module named below is a folder that belongs to one block of the build plan.
//! `plan/owners.toml` says which.

pub mod blobs;
pub mod contract;
pub mod ingest;
pub mod probe;
pub mod log;
pub mod projections;
pub mod queue;
pub mod sqlite;
