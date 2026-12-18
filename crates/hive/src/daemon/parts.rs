//! The one list: every part that runs in the daemon, and every crate that serves resources of the
//! API, named in one file.
//!
//! A block whose code runs in the daemon gives one function that starts its part ([`Part`]), and a
//! block whose crate serves a resource gives one function that answers the routes of that resource
//! ([`Serve`]). The daemon names each in [`parts`] and [`serves`], one line for each. It starts the
//! parts at its start, in the order of the list, and stops them at its stop in the reverse order.
//! No crate serves a resource in phase 1, so [`serves`] is empty. The hub answers a route of a
//! resource that the server of phase 1 does not serve (`hive_api::server::SERVES`) through the
//! `Serve` that names it, and a route that no `Serve` names `501 not_built`, as before. A
//! `Serve` is given the state of the daemon and the actor of the request, and answers whole or
//! with a command that runs on the writer of the store and is answered `202` once it is kept
//! (`served.rs`). A part is given the writer of the store and the clock of the daemon at its start
//! ([`With`]). The block that adds the first line of [`serves`] names its resource in
//! `GET /v1/installation`.
//!
//! This file becomes a shared path of the ownership map, by a contract change in the name of B01
//! once this block merges: a block adds the lines that name its own part or its own resource, and
//! changes no other line. In phase 1 it names the parts of phase 1 that run in the daemon: the
//! receiver of telemetry ([`receivers`]) and the importer of transcripts of block B13, which add
//! their lines. The drain of the spool is no part: the server runs it on a thread of its own once
//! it serves (`listen.rs`, The start).

use std::io;
use std::sync::Arc;

use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_core::clock::Clock;

use super::served::{Reply, Serving, Write};
use super::telemetry::Receiver;

/// What a part is given at its start: what it may use of the daemon.
pub struct With<'a> {
    /// The home.
    pub home: &'a std::path::Path,
    /// What the part says, through the writer of diagnostics.
    pub diagnostics: &'a super::diagnostics::Diagnostics,
    /// The writer of the store, through which the part writes from a thread of its own
    /// (`served.rs`, A part that writes).
    pub writer: &'a Arc<dyn Write>,
    /// The clock of the daemon.
    pub clock: &'a Arc<dyn Clock>,
}

/// A part that runs in the daemon, beside the server.
pub trait Part: Send {
    /// Its name, in what the daemon says of it.
    fn name(&self) -> &'static str;

    /// Starts it. A part that cannot start ends the start of the daemon with its error.
    fn start(&mut self, with: &With<'_>) -> io::Result<()>;

    /// Stops it, before the store stops.
    fn stop(&mut self);
}

/// A crate that serves resources of the API beside the server of phase 1.
pub trait Serve: Send + Sync {
    /// The resources whose routes it answers.
    fn resources(&self) -> &'static [Resource];

    /// The answer to a request that passed the door to a route of one of its resources, given
    /// the state of the daemon and the actor of the request: an answer whole, or a command
    /// (`served.rs`). It is called under the lock of the hub, so it never waits for a write.
    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply;
}

/// The parts of the daemon, in the order of their starts.
pub fn parts() -> Vec<Box<dyn Part>> {
    Vec::new()
}

/// The crates that serve resources beside the server of phase 1.
pub fn serves() -> Vec<Box<dyn Serve>> {
    Vec::new()
}

/// The receivers of telemetry, one for each harness whose telemetry the daemon takes
/// (`telemetry.rs`). Block B13 adds the receiver of Claude Code.
pub fn receivers() -> Vec<Arc<dyn Receiver>> {
    Vec::new()
}
