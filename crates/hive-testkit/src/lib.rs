//! Tests only: a scripted fake harness, golden logs, the scenario runner. Never linked into the release binary.
//!
//! Not built yet. `plan/owners.toml` names the block that fills this crate in.
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.

pub mod acp;
pub mod canary;
pub mod mock_api;
pub mod nodes;
