//! The adapter contract and capability declarations.
//!
//! An adapter is Hive's translator for one harness, and everything Hive knows about that harness
//! is in it. It does four jobs: it observes what the harness emits and turns it into events, it
//! launches a session from a placement and a brief, it steers a live session, and it carries a
//! session over. Observing comes first and works alone. The other three, and every reply to a hook
//! other than "go on", need the token of a harness version that the adapter was tested against
//! ([`Tested`]), so an unknown version is observed and never steered.
//!
//! What is asked at a hook and what is answered are types of the rule list (`hive_rules`): an
//! adapter makes the [`hive_rules::contract::Ask`] of a hook, and renders the
//! [`hive_rules::contract::Answer`] into its harness's own reply.
//!
//! - [`declare`]: what an adapter declares: its harness, the versions it was tested against, the
//!   levels it reaches the harness on, its capabilities, what each hook point lets an answer do,
//!   which source writes which event, and where the harness's session ids are unique.
//! - [`observe`]: observing, and the reply to a hook.
//! - [`conversation`]: a line of a transcript for the person who reads the conversation, as who said
//!   what.
//! - [`control`]: launching, steering, carrying over and stopping.
//! - `suite`: the tests every adapter passes, under the feature `suite`, which a crate names under
//!   its `[dev-dependencies]` alone.
//!
//! The interface is synchronous. An adapter reads time and randomness only through what it is
//! handed ([`Cx`]). An adapter that reads a process's output does so on a thread of its own, and
//! hands what it read to a [`Sink`].

pub mod control;
pub mod conversation;
pub mod declare;
pub mod observe;
#[cfg(test)]
mod page;
#[cfg(any(test, feature = "suite"))]
pub mod suite;

pub use control::{Alone, CarryOver, Control, ControlError, Launch, Launched, Reach, Sink, Steer};
pub use conversation::{By, Line, Raw, RawInput, Said, What, Whose};
pub use declare::{
    AdapterLevel, Capability, Declaration, HarnessVersion, IdScope, NotVersion, Tested, Untested,
    VersionRange, Writers,
};
pub use observe::{
    Adapter, Asked, Cx, EndedTurn, Input, Known, ObserveError, Observed, OpenCall, OpenRequest,
    Resume, Seen, Skipped, Standing, Tree, Warning,
};
