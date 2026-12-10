//! The adapter of Claude Code: one declaration, and one door for every source of the harness.
//!
//! Each source has a module of its own, and this module sends an input to the module of its
//! source. The walking skeleton reads the hooks ([`crate::hooks`]). The status line, telemetry,
//! the transcript and the launch stream arrive with their blocks, each as one more arm of
//! [`Adapter::observe`].
//!
//! This file is shared within the crate (`plan/owners.toml`): a block of the crate adds the lines
//! that plug in the module of its own source, its arm and its lines of the declaration, and the
//! block that holds this folder, B07 and then B12, writes the rest.

use std::collections::BTreeSet;

use hive_adapter::{
    Adapter, AdapterLevel, Control, Cx, Declaration, IdScope, Input, ObserveError, Observed, Tested,
};
use hive_core::event::Source;
use hive_core::name::HarnessName;
use hive_rules::contract::{Answer, Point};

use crate::hooks;

/// The name of the harness.
pub const HARNESS: &str = "claude-code";

/// The name of the harness, as a name.
pub fn harness() -> HarnessName {
    HARNESS
        .parse()
        .unwrap_or_else(|_| unreachable!("{HARNESS} is a name of a harness"))
}

/// What the adapter declares. The id that Claude Code gives a session is unique everywhere, so the
/// node is no part of a derived id. Every kind that the skeleton reads is keyed by its occurrence,
/// and the hook writes each under the id that the harness's own id derives, so the declaration
/// names no writer of a kind with no key, and none of a keyed kind with a made id.
pub fn declaration() -> Declaration {
    Declaration::new(
        harness(),
        BTreeSet::from([AdapterLevel::Exec]),
        IdScope::Everywhere,
    )
}

/// The adapter of Claude Code.
pub struct ClaudeCode {
    declaration: Declaration,
}

impl ClaudeCode {
    /// An adapter that observes, and controls nothing yet (block B32).
    pub fn observing() -> Self {
        Self {
            declaration: declaration(),
        }
    }
}

impl Adapter for ClaudeCode {
    fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        match input.source {
            Source::Hook => Ok(hooks::observe(&self.declaration, input.bytes, cx)),
            _ => Err(ObserveError::NotMySource),
        }
    }

    fn reply(&self, point: Point, answer: &Answer, _tested: Option<&Tested>) -> Vec<u8> {
        hooks::reply(point, answer)
    }

    fn control(&self) -> Option<&dyn Control> {
        None
    }
}
