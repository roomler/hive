//! Tests only: a scripted fake harness, golden logs, the scenario runner. Never linked into the release binary.
//!
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.

pub mod acp;
pub mod canary;
pub mod fake;
pub mod golden;
pub mod mock_api;
pub mod nightly;
pub mod nodes;
pub mod proxy;
pub mod pty;
pub mod runner;
pub mod scenario;
pub mod scrub;
pub mod suite;
