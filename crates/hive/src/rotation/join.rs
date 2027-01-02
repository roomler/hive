//! The joining of rotation to the daemon. The part that holds the launched sessions
//! (`daemon/launching.rs`) calls [`join`] once it runs, answers its commands through the [`Steered`] that it
//! is given, and stops the [`Rotations`] before it stops itself.
//!
//! The job `handoff` of the scheduler asks the sessions through it from then on ([`Scheduled`]).
//!
//! The settings are read once, at the start. A file that does not read leaves policy off, and the daemon says
//! why.

use std::io;
use std::sync::{Arc, Weak};

use hive_api::contract::rotation::Held;
use hive_orch::rotation::settings::{FILE, Settings, Unread};
use hive_rules::sanitizer::Finder;

use super::carry::{Carrying, Given};
use super::part::Rotations;
use super::scheduled::Scheduled;
use super::serve::Steered;
use super::shown;
use super::wait::FOLDER;
use super::word::waits_in;
use crate::daemon::launched::commands::Commands;
use crate::daemon::parts::With;
use crate::daemon::sources::SystemEntropy;
use crate::sanitizer::HomeSanitizer;
use crate::transcript::shelf::Imported;

/// Starts the waiting for handoffs, and gives it with what answers the commands of the sessions.
///
/// # Errors
///
/// The error of a folder of the home that does not read, of a log that gives no reader, or of a system that
/// starts no thread.
pub fn join(with: &With<'_>, commands: Commands) -> io::Result<(Rotations, Steered)> {
    let settings = settings(with);
    let sanitizer = HomeSanitizer::of(with.home, Arc::clone(with.clock));
    let diagnostics = with.diagnostics.clone();
    // The daemon drops its writer at its stop, and no rotation keeps it from that.
    let writer = Arc::downgrade(with.writer);
    let (counts, runs, tells) = (
        Weak::clone(&writer),
        Weak::clone(&writer),
        Weak::clone(&writer),
    );
    let home = with.home.to_owned();
    let carrying = Arc::new(Carrying::new(Given {
        folder: with.home.join(FOLDER),
        sessions: Arc::new(commands.clone()),
        lays: Arc::new(move |launch| writer.upgrade()?.reads_for_launch(launch)),
        unknown: Arc::new(move || counts.upgrade()?.unknown_events()),
        runs: Arc::new(move |session| shown::inside(runs.upgrade()?.as_ref(), session)),
        spooled: Arc::new(move |plan| waits_in(&home, plan)),
        // No part looks for such a process yet, and no word of the person takes its place.
        open: Arc::new(|session, _| {
            Some(Held {
                message: format!(
                    "Hive did not start the last process on the session {session} and cannot say whether it still runs, so the work goes on in that session alone."
                ),
                parameter: None,
            })
        }),
        shelf: Arc::new(Imported::new(with.home)),
        readers: vec![(hive_claude::adapter::HARNESS, |line, whose| {
            Some(hive_claude::conversation::read(line, whose))
        })],
        guards: Arc::new(move || {
            // Whoever makes a document waits for a vault that changed: it holds neither the writer of the
            // store nor the lock of the hub.
            sanitizer.ready();
            let values = sanitizer.values().map_err(|closed| closed.0)?;
            Ok(values as Arc<dyn Finder + Send + Sync>)
        }),
        log: with.log.reader()?,
        gives_back: Arc::new(move |told| {
            let writer = tells.upgrade().ok_or("the daemon stops")?;
            (writer.not_rotated(told)).map_err(|error| error.to_string())
        }),
        clock: Arc::clone(with.clock),
        entropy: Arc::new(SystemEntropy),
        says: Arc::new(move |line| diagnostics.say(line)),
    })?);
    let rotations = Rotations::start(Arc::clone(&carrying), settings, with.writer, with.grace)?;
    // It runs under the lock of the hub: it makes the seams and takes no lock.
    with.writer.jobs_ask(&mut |others| {
        Arc::new(Scheduled::new(
            others,
            Arc::clone(&carrying),
            settings,
            with.writer,
        ))
    });
    let steered = Steered::new(Box::new(commands), carrying, settings);
    Ok((rotations, steered))
}

/// The settings of the home, with policy off where its file does not read.
fn settings(with: &With<'_>) -> Settings {
    let (settings, unread) = match std::fs::read_to_string(with.home.join(FILE)) {
        Ok(text) => Settings::of_home(Some(&text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Settings::of_home(None),
        Err(error) => (Settings::default(), Some(Unread::Text(error.to_string()))),
    };
    if let Some(unread) = unread {
        with.diagnostics.say(format!("hive daemon: {unread}."));
    }
    settings
}
