//! The adapter of Claude Code: one declaration, and one door for every source of the harness.
//!
//! Each source has a module of its own, and this module sends an input to the module of its
//! source. It reads the hooks ([`crate::hooks`]) and the status line ([`crate::statusline`]).
//! Telemetry, the transcript and the launch stream arrive with their blocks, each as one more arm
//! of [`Adapter::observe`]. The tests that every adapter passes run on it in `suite`.
//!
//! This file is shared within the crate (`plan/owners.toml`): a block of the crate adds the lines
//! that plug in the module of its own source, its arm and its lines of the declaration, and the
//! block that holds this folder, B07 and then B12, writes the rest.

use std::collections::BTreeSet;

use hive_adapter::{
    Adapter, AdapterLevel, Control, Cx, Declaration, HarnessVersion, IdScope, Input, Line,
    ObserveError, Observed, Tested, Whose,
};
use hive_core::event::Source;
use hive_core::name::HarnessName;
use hive_rules::contract::{Answer, Point};

use crate::launch::control::{ClaudeControl, Seams};
use crate::launch::stream;
use crate::{conversation, hooks, reply, statusline, steer, telemetry, transcript, versions};

#[cfg(test)]
mod suite;

/// The name of the harness.
pub const HARNESS: &str = "claude-code";

/// The name of the harness, as a name.
pub fn harness() -> HarnessName {
    HARNESS
        .parse()
        .unwrap_or_else(|_| unreachable!("{HARNESS} is a name of a harness"))
}

/// What the adapter declares. The id that Claude Code gives a session is unique everywhere, so the
/// node is no part of a derived id. The versions it was tested against, what the harness can do
/// and which source writes the kinds that no harness id keys are [`crate::versions`]'s. What each
/// point lets an answer do, and what the harness can do through one, are [`crate::reply`]'s.
pub fn declaration() -> Declaration {
    let mut declaration = Declaration::new(
        harness(),
        BTreeSet::from([AdapterLevel::Exec]),
        IdScope::Everywhere,
    );
    declaration.tested = versions::tested();
    declaration.capabilities = versions::capabilities();
    for capability in reply::capabilities() {
        declaration
            .capabilities
            .entry(capability)
            .or_default()
            .insert(AdapterLevel::Exec);
    }
    declaration.points = reply::points();
    declaration.writers = versions::writers();
    declaration
}

/// The adapter of Claude Code.
pub struct ClaudeCode {
    declaration: Declaration,
    control: Option<ClaudeControl>,
}

impl ClaudeCode {
    /// An adapter that observes, and controls nothing yet (block B32).
    pub fn observing() -> Self {
        Self {
            declaration: declaration(),
            control: None,
        }
    }

    /// An adapter that observes and controls the sessions that it launches over these seams
    /// (block B32).
    pub fn controlling(seams: Seams) -> Self {
        let mut declaration = declaration();
        declaration.capabilities.extend(steer::capabilities());
        Self {
            control: Some(ClaudeControl::new(declaration.clone(), seams)),
            declaration,
        }
    }
}

impl Adapter for ClaudeCode {
    fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        match input.source {
            Source::Hook => Ok(hooks::observe_stated(
                &self.declaration,
                input.bytes,
                input.stated,
                cx,
            )),
            Source::StatusLine => Ok(statusline::observe(&self.declaration, input.bytes, cx)),
            Source::Telemetry => Ok(telemetry::observe(&self.declaration, input.bytes, cx)),
            Source::TranscriptImport => Ok(transcript::observe(
                &self.declaration,
                input.bytes,
                input.resume,
                cx,
            )),
            Source::LaunchStream => Ok(stream::observe_named(&self.declaration, input, cx)),
            _ => Err(ObserveError::NotMySource),
        }
    }

    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
        // A token that the declaration does not give is none.
        let tested = tested.filter(|tested| self.declaration.gives(tested));
        reply::reply(point, answer, tested)
    }

    fn hooked(
        &self,
        bytes: &[u8],
        stated: Option<&HarnessVersion>,
    ) -> Option<(Point, Option<Tested>)> {
        hooks::hooked(&self.declaration, bytes, stated)
    }

    fn control(&self) -> Option<&dyn Control> {
        self.control.as_ref().map(|control| control as &dyn Control)
    }

    fn read_line(&self, line: &[u8], whose: Whose) -> Option<Line> {
        Some(conversation::read(line, whose))
    }
}
