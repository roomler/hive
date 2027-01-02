//! The one list: every part that runs in the daemon, and every crate that serves resources of the
//! API, named in one file.
//!
//! A block whose code runs in the daemon gives one function that starts its part ([`Part`]), and a
//! block whose crate serves a resource gives one function that answers the routes of that resource
//! ([`Serve`]). The daemon names each in [`parts`] and [`serves`], one line for each. It starts the
//! parts at its start, in the order of the list, and stops them at its stop in the reverse order.
//! [`serves`] is empty until a block adds its line. The hub answers a route of a resource that the
//! server of phase 1 does not serve (`hive_api::server::SERVES`) through the `Serve` that names it,
//! and a route that no `Serve` names `501 not_built`, as before. A
//! `Serve` is given the state of the daemon and the actor of the request, and answers whole, with
//! a command that runs on the writer of the store and is answered `202` once it is kept, or with
//! work that runs beside the lock of the hub
//! (`served.rs`). A part is given at its start the writer of the store, the clock of the daemon,
//! the port of the daemon and its log ([`With`]). `GET /v1/installation` names the resource of
//! every `Serve` of [`serves`] beside those of the server of phase 1 (`hub.rs`), so a block that
//! adds its line there is named with no other change.
//!
//! This file is a shared path of the ownership map, by a contract change in the name of B01: a
//! block adds the lines that name its own part or its own resource, and changes no other line. In
//! phase 1 it names the parts of phase 1 that run in the daemon: the receiver of the telemetry of
//! Claude Code of block B13 ([`receivers`]), the export of telemetry of block B21 (`export.rs`) and
//! the importer of transcripts of block B13 (`import.rs`), which add their lines. The drain of the
//! spool is no part: the server runs it on a thread of its own once it serves (`listen.rs`, The
//! start).

use std::io;
use std::sync::Arc;

use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_api::server::read::World;
use hive_core::clock::Clock;
use hive_core::cost::PriceTable;
use hive_store::contract::Reader;

use super::defined::OfFiles;
use super::live::Watch;
use super::served::{Reply, Serving, Write};
use super::telemetry::Receiver;
use crate::sanitizer::HomeSanitizer;

/// Whether the home of the daemon is still at its path ([`Part::home_stands`]).
pub type Stands = Arc<dyn Fn() -> bool + Send + Sync>;

/// The home of a part that was told of none: it stays.
pub fn stays() -> Stands {
    Arc::new(|| true)
}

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
    /// The port on which the daemon serves.
    pub port: u16,
    /// The log, as a part reads it beside the hub ([`Log`]).
    pub log: &'a dyn Log,
    /// The grace of the stop of the daemon: a part whose stop waits for a thread of its own waits
    /// no longer (`listen.rs`, [`Bounds::grace`](super::listen::Bounds::grace)).
    pub grace: std::time::Duration,
}

/// The log of the daemon as a part reads it beside the hub: on a reader of its own, woken as the
/// log grows, and with what the daemon knows of its installation at the start of the part.
pub trait Log: Sync {
    /// A reader of the log of its own, which no other part shares.
    fn reader(&self) -> io::Result<Box<dyn Reader>>;

    /// A watch of the growth of the log and of the stop of the daemon.
    fn watch(&self) -> Watch;

    /// What the daemon knows of its installation now.
    fn known(&self) -> Known;
}

/// What the daemon knows of its installation at one time ([`Log::known`]).
#[derive(Clone, Debug)]
pub struct Known {
    /// The zone of the installation, as its facts name it.
    pub zone: String,
    /// The price table by which the projection of cost counts.
    pub prices: PriceTable,
    /// What the files of the person say: the project tree and the names of the nodes among it.
    pub world: World,
}

/// A part that runs in the daemon, beside the server.
pub trait Part: Send {
    /// Its name, in what the daemon says of it.
    fn name(&self) -> &'static str;

    /// Is told before its start how to ask whether the home at its path is still the daemon's
    /// (`listen/standing.rs`). A part that writes a file by the path of the home keeps `stands`, asks
    /// it first, on a thread of its own, and writes nothing where another home is there, or none.
    /// For a part that is not told, the home stays ([`stays`]).
    fn home_stands(&mut self, stands: &Stands) {
        let _ = stands;
    }

    /// Is told before its start of the sanitizer of the home, whatever the setting steer says: a session that Hive
    /// launched runs on after that setting is turned off, and its keeper is handed what changes. A part that holds
    /// no session leaves it.
    fn masks_by(&mut self, guard: &HomeSanitizer) {
        let _ = guard;
    }

    /// Is told before its start what the definition files say (`defined.rs`), whatever the setting steer says, to
    /// read which checkouts there are and whose they are. A part that starts a session by them asks for
    /// [`Part::may_launch_by`]. A part that asks nothing of them leaves it.
    fn reads_files(&mut self, files: &OfFiles) {
        let _ = files;
    }

    /// Is told before its start what the definition files say (`defined.rs`), where the setting steer of the
    /// installation is on: with it off the daemon starts no session, and no part is told. A part that starts
    /// none leaves it. `guard` is the sanitizer of the home, by which it searches what it sends.
    fn may_launch_by(&mut self, files: &OfFiles, guard: Option<&HomeSanitizer>) {
        let _ = (files, guard);
    }

    /// Starts it. A part that cannot start ends the start of the daemon with its error.
    fn start(&mut self, with: &With<'_>) -> io::Result<()>;

    /// Stops it, before the store stops.
    fn stop(&mut self);
}

/// A crate that serves resources of the API beside the server of phase 1.
pub trait Serve: Send + Sync {
    /// The resources whose routes it answers.
    fn resources(&self) -> &'static [Resource];

    /// Whether it answers where the installation's setting steer is as `steer` says. Where it does
    /// not, its routes answer `501 not_built` and `GET /v1/installation` names none of its
    /// resources, as those of a resource that no `Serve` names.
    fn stands(&self, steer: bool) -> bool {
        let _ = steer;
        true
    }

    /// The answer to a request that passed the door to a route of one of its resources, given
    /// the state of the daemon and the actor of the request: an answer whole, a command, or work
    /// that runs once the lock of the hub is free (`served.rs`). It is called under that lock, so it
    /// never waits for a write, and leaves the reading of files to the work.
    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply;

    /// Whether the route of the id `route`, one of its resources, gives what the person alone reads,
    /// as the conversation of a session. A request for it that a process of a session sent is refused
    /// `403 origin_refused` before [`Serve::answer`] is called, with the setting steer and without it
    /// (`inbox/sender.rs`, A conversation). So is every read that the hub does not name as one that a
    /// session is answered (`hub.rs`, `TOLD_TO_A_SESSION`), whatever is said here.
    fn the_persons(&self, route: &str) -> bool {
        let _ = route;
        false
    }

    /// Whether the answer of the route of the id `route`, one of its resources, depends on who sent
    /// the request, the person or the agent of a session. The system is asked for it then, and
    /// [`Serving::sender`] says it. A route that does not ask is told nothing.
    ///
    /// No route says yes yet, which a test holds
    /// (`no_route_asks_who_sent_a_request_while_a_session_can_be_told_as_the_person`). What an agent sends can
    /// still be told as the person's in the ways that stand among the limits of a name (`inbox/sender.rs`, Who sent
    /// it). The first route that asks takes the test out, once each of those limits is borne for it.
    ///
    /// It has a price at each request. On Linux, under the lock of the hub, with 200 live sessions that are all
    /// known, the question was measured at 2.3 ms and the judgement after it at 2.5 ms, and at 7.4 ms for a
    /// harness that went through all of them. Where a session is not known and the home keeps the records of 200
    /// launches, which are read then, the question takes 5 ms on Linux, and took 25 ms on a busy Windows. The
    /// look at the processes holds no lock, one after the other for all that wait: on Linux up to 14 ms beside
    /// 500 processes and 86 ms beside 2000, and on Windows 50 ms beside 1500, also while no session is known. And the request comes after every hook that the spool holds, a read
    /// as well, and is answered `503 busy` where the hub does not hold them all in time. So no route asks that a
    /// page reads again and again.
    fn asks_sender(&self, route: &str) -> bool {
        let _ = route;
        false
    }
}

/// The parts of the daemon, in the order of their starts.
pub fn parts() -> Vec<Box<dyn Part>> {
    vec![
        Box::new(super::export::Export::default()),
        Box::new(super::import::Import::default()),
        Box::new(super::launching::Launching::default()),
        Box::new(crate::vault::serve::VaultPart::default()),
        Box::new(crate::transcript::serve::TranscriptPart::default()),
        Box::new(super::proposals::serve::ProposalsPart::default()),
        Box::new(crate::accounts::serve::OrderPart::default()),
    ]
}

/// The crates that serve resources beside the server of phase 1.
pub fn serves() -> Vec<Box<dyn Serve>> {
    vec![
        Box::new(crate::vault::serve::SecretsServe),
        Box::new(crate::transcript::serve::TranscriptServe),
        Box::new(super::inbox::serve::InboxServe),
        Box::new(super::placing::setting::BudgetsServe),
        Box::new(super::defined::moves::MovesServe),
        Box::new(super::placing::accepted::UnknownEventsServe),
        Box::new(super::proposals::serve::ProposalsServe),
        Box::new(crate::accounts::serve::OrderServe),
    ]
}

/// The receivers of telemetry, one for each harness whose telemetry the daemon takes
/// (`telemetry.rs`): that of Claude Code, of block B13.
pub fn receivers() -> Vec<Arc<dyn Receiver>> {
    vec![Arc::new(super::telemetry::Joined::new())]
}
