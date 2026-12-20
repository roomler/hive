//! The importer of transcripts of block B13 (`crate::import`) as a part of the daemon
//! (`parts.rs`).
//!
//! It starts at the start of the daemon, on a thread of its own: it reads the progress of each
//! transcript from the log, on a reader of its own, and then follows the folders on its list, with
//! a tick at once and then one on each [`TICK`](importer::TICK) of the timer of the daemon's
//! sources, as [`importer::run`] ticks, and with one ask for a pass of the writer of shadow mode
//! after each tick that handed a part of lines (The pass of shadow mode, below). It is the
//! importer of Claude Code ([`Importer::claude_code`]): the resume of a file read again from its
//! start is that of its adapter, and each part goes to the adapter of the daemon for that harness.
//! A start that fails, where the memory of the import in the home or the log does not read, is
//! said in the log of the daemon, and the importer stays off until the next start: the daemon and
//! its other parts go on, as they do where the export stays off.
//!
//! # The keeper
//!
//! The importer writes through the keeper of this part ([`Keep`]), and the keeper through the
//! writer of the store that the part is given ([`Write::hand`]). Each part of a transcript is one
//! job of the one writer, in which the adapter reads the part over the tree as the writer sees it,
//! as it reads the input of a hook, the importer makes the progress of the part from what the
//! adapter gave, and the ingest appends the events of the part and its `import.progressed` in one
//! batch. So no event of the import reaches the store by another way, and a part and its progress
//! are one change of the log. The progress that the log holds is read once, at the start, on the
//! reader of the part, which goes once it is read.
//!
//! # The pace
//!
//! The hooks come first. Before each part of lines, the keeper gives way to the jobs of the hub
//! ([`Flight`]): it hands the part only once the writer of the store holds none of them, and the
//! hub has handed it none for [`QUIET`], the budget of the answer to a hook, on the clock of the
//! daemon. It waits on the answers of those jobs and on the timer of the daemon's sources, never
//! longer than [`GIVE_WAY_MOST`], after which it hands one part whatever comes, so that hooks that
//! never pause hold the import back and never stop it. A progress alone does not wait. So a dense
//! history is read in the pauses of the hooks, and at the full rate of the writer where no hook
//! comes.
//!
//! What one part holds is bounded by the importer of block B13, which caps its parts in lines and
//! in bytes (`crate::import::importer`, `crate::import::follow`): whole lines within both caps, or
//! the one line that is longer, handed in one job of the writer and caught up in one hold of the
//! hub. So a part holds the writer and the hub briefly, and a hook that comes while the writer
//! holds a part waits for that part at most, and for no sync of the disk, as the batch of a part
//! asks only to be written (`served.rs`, A part that hands an input). Measured in a build for tests
//! on a machine that other builds shared, before the cap of lines, a part of 1 MiB of a dense
//! transcript, a model request on each line and about a thousand events, held the writer for 70 to
//! 100 ms and the hub for about 20 ms at the median; a part of 64 KiB, about sixty events, held
//! them for 6 ms and 1.4 ms.
//!
//! # The pass of shadow mode
//!
//! A tick that handed one part of lines or more, kept, asks once, at its end, for a pass of the
//! writer of shadow mode ([`Write::ask_shadow`]), as the kept job of a hook asks, so that a session
//! that came by the import alone is decided with no start of the daemon again, at the latest by the
//! pass after the tick that read it. A part does not ask on its own: the pass is a job of the hub,
//! to which the next part gives way, and then to the quiet after it, so a pass for each part would
//! cost a dense import about one pass and one quiet for each part. Measured in a build for tests on
//! a machine that other builds shared, a dense transcript of 16 MiB, 195 parts read on two ticks,
//! took 16 to 53 s from its first part to its last, with 107 to 193 passes among its parts, where
//! each part asked, and 8 to 11 s, with one pass between its two ticks, where each tick asks.
//!
//! # The stop
//!
//! The daemon stops the importer before the store stops. The stop wakes its thread, and the keeper
//! refuses each part of lines from then on, so that a tick under way ends at its next part, as it
//! ends where the store refuses one, and no other tick comes; a keeper that gives way looks again
//! at once, and a read of the log at the start ends at its next page. The importer then writes
//! every progress that waits, through the writer of the store, which still takes jobs, and its
//! thread ends. So a start that follows goes on from where the import stood, and reads no line
//! twice. The stop waits for the thread no longer than the grace of the stop of the daemon
//! ([`With::grace`]): a thread that has not ended by then is said, and the stop goes on without it.

use std::io;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_adapter::Observed;
use hive_core::clock::Clock;
use hive_core::event::import::Progressed;
use hive_core::event::{Data, ReadEvent, Source};
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, Reader, Scope, StoreError};
use serde_json::Value;
use tokio::sync::oneshot;

use super::diagnostics::Diagnostics;
use super::parts::{Part, With};
use super::served::{Aloft, Flight, Handing, Write};
use super::sources::Deadline;
use crate::import::importer::{self, Importer, Keep, Progressing};

/// The entries of one page of the read of the log at the start.
const PAGE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(4095);

/// How long the hub must have handed no job to the writer before the importer hands its next part
/// (the module doc, The pace): the budget of the answer to a hook (block B12).
pub const QUIET: Duration = Duration::from_millis(50);

/// The longest that the importer gives way before one part: a minute, after which it hands the
/// part whatever comes, so that hooks that never pause hold the import back and never stop it.
pub const GIVE_WAY_MOST: Duration = Duration::from_secs(60);

/// The importer of transcripts, as a part of the daemon: off until [`Part::start`].
#[derive(Default)]
pub struct Import {
    running: Option<Running>,
}

/// An importer that started.
struct Running {
    /// Its thread.
    thread: JoinHandle<()>,
    /// What wakes the thread at the stop.
    stop: oneshot::Sender<()>,
    /// What ends once the thread ends, as its other end goes with the thread.
    ended: oneshot::Receiver<()>,
    /// Whether the daemon stops: the keeper refuses each part of lines from then on, and the read
    /// of the log at the start ends at its next page.
    stopping: Arc<AtomicBool>,
    /// The grace of the stop, for which the stop waits for the thread at most.
    grace: Duration,
    /// The writer of diagnostics.
    diagnostics: Diagnostics,
    /// The jobs of the hub, whose watch the stop wakes.
    flight: Arc<Flight>,
}

impl Import {
    /// Whether it started and has not stopped. A start that failed on its thread, as the module doc
    /// says, is said, and the thread ends.
    pub fn is_on(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|running| !running.thread.is_finished())
    }
}

impl Part for Import {
    fn name(&self) -> &'static str {
        "import"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        let reader = match with.log.reader() {
            Ok(reader) => reader,
            Err(error) => {
                with.diagnostics.say(off(&error));
                return Ok(());
            }
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let mut keeper = Keeper {
            writer: Arc::clone(with.writer),
            reader: Some(reader),
            stopping: Arc::clone(&stopping),
            clock: Arc::clone(with.clock),
            handed: false,
        };
        let home = with.home.to_owned();
        let diagnostics = with.diagnostics.clone();
        let (stop, stopped) = oneshot::channel();
        let (ending, ended) = oneshot::channel::<()>();
        let said = diagnostics.clone();
        let thread = thread::Builder::new()
            .name("import".to_owned())
            .spawn(move || {
                // It goes with the thread, and so ends the wait of the stop.
                let _ending = ending;
                match Importer::claude_code(&home, &mut keeper) {
                    Ok(started) => {
                        let say = |line: String| said.say(format!("hive daemon: {line}"));
                        run(started, &mut keeper, &say, stopped);
                    }
                    Err(error) => said.say(off(&error)),
                }
            })?;
        self.running = Some(Running {
            thread,
            stop,
            ended,
            stopping,
            grace: with.grace,
            diagnostics,
            flight: with.writer.flight(),
        });
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stopping.store(true, Ordering::SeqCst);
            // A part that gives way looks again, and finds the stop.
            running.flight.wake();
            let _ = running.stop.send(());
            if ended_within(running.ended, running.grace) {
                let _ = running.thread.join();
            } else {
                running.diagnostics.say(format!(
                    "hive daemon: the importer of transcripts did not end within the grace of the stop, {} ms, and the stop goes on without it",
                    running.grace.as_millis()
                ));
            }
        }
    }
}

/// The body of the thread of the importer: a tick at once and then every [`TICK`](importer::TICK),
/// on the timer of the daemon's sources, as [`importer::run`] ticks, each through [`tick`], until
/// `stop` is sent or dropped, and then the progress that waits. What a tick says goes to `say`.
fn run(
    mut importer: Importer,
    keeper: &mut Keeper,
    say: &dyn Fn(String),
    mut stop: oneshot::Receiver<()>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            say(format!(
                "the importer of transcripts did not start: {error}"
            ));
            return;
        }
    };
    loop {
        for line in tick(&mut importer, keeper).said {
            say(line);
        }
        let stopped = runtime.block_on(async {
            tokio::select! {
                _ = &mut stop => true,
                () = Deadline::after(importer::TICK) => false,
            }
        });
        if stopped {
            for line in importer.stop(keeper).said {
                say(line);
            }
            return;
        }
    }
}

/// One tick of `importer` through `keeper`, and then one ask for a pass of the writer of shadow
/// mode where the tick handed a part of lines that was kept (the module doc, The pass of shadow
/// mode).
fn tick(importer: &mut Importer, keeper: &mut Keeper) -> importer::Ticked {
    keeper.handed = false;
    let ticked = importer.tick(keeper);
    if std::mem::take(&mut keeper.handed) {
        keeper.writer.ask_shadow();
    }
    ticked
}

/// Whether the thread of the importer ended within `grace`, on the timer of the daemon's sources:
/// `ended` ends once it does. Where the timer cannot be had, it waits for the end.
fn ended_within(mut ended: oneshot::Receiver<()>, grace: Duration) -> bool {
    match tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        Ok(runtime) => runtime.block_on(async {
            tokio::select! {
                _ = &mut ended => true,
                () = Deadline::after(grace) => false,
            }
        }),
        Err(_) => {
            let _ = ended.blocking_recv();
            true
        }
    }
}

/// What the daemon says where the importer did not start.
fn off(error: &io::Error) -> String {
    format!(
        "hive daemon: the importer of transcripts did not start, and stays off until the next start: {error}"
    )
}

/// The keeper of the importer: the writer of the store that the part is given, and the reader of
/// the part until the importer read the progress of the log at its start.
struct Keeper {
    /// The writer of the store.
    writer: Arc<dyn Write>,
    /// The reader of the part, which goes once the log is read.
    reader: Option<Box<dyn Reader>>,
    /// Whether the daemon stops.
    stopping: Arc<AtomicBool>,
    /// The clock of the daemon, on which the hub stamps its hand-offs.
    clock: Arc<dyn Clock>,
    /// Whether it handed a part of lines that was kept since the last ask for a pass of the writer
    /// of shadow mode (the module doc, The pass of shadow mode).
    handed: bool,
}

impl Keep for Keeper {
    fn stored(&mut self, kind: &str) -> io::Result<Vec<Value>> {
        let reader = self
            .reader
            .take()
            .ok_or_else(|| io::Error::other("the importer reads the log once, at its start"))?;
        bodies(reader.as_ref(), kind, &self.stopping)
    }

    fn take(&mut self, part: importer::Part<'_>, progress: Progressing) -> io::Result<Observed> {
        if !part.bytes.is_empty() {
            // The jobs of the hub come first (the module doc, The pace).
            self.give_way();
            if self.stopping.load(Ordering::SeqCst) {
                return Err(io::Error::other("the daemon stops"));
            }
        }
        let handing = Handing {
            harness: part.harness.to_owned(),
            source: Source::TranscriptImport,
            bytes: part.bytes.to_vec(),
            resume: part.resume.cloned(),
            adding: Box::new(move |observed| progressed(progress(observed))),
        };
        let lines = !part.bytes.is_empty();
        let observed = self
            .writer
            .hand(handing)
            .map_err(|not| io::Error::other(not.to_string()))?;
        self.handed |= lines;
        Ok(observed)
    }
}

impl Keeper {
    /// Waits until the writer holds no job of the hub and the hub has handed it none for [`QUIET`]
    /// on the clock of the daemon, until the daemon stops, or for [`GIVE_WAY_MOST`] at most, on the
    /// timer of the daemon's sources (the module doc, The pace). Where the timer cannot be had, it
    /// does not wait.
    fn give_way(&self) {
        let flight = self.writer.flight();
        let mut watch = flight.watch();
        let waits = |aloft: &Aloft| waits(aloft, self.clock.now());
        if waits(&watch.borrow_and_update()) == Waits::Nothing {
            return;
        }
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        else {
            return;
        };
        runtime.block_on(async {
            let mut most = Deadline::after(GIVE_WAY_MOST);
            loop {
                if self.stopping.load(Ordering::SeqCst) {
                    return;
                }
                let looked = match waits(&watch.borrow_and_update()) {
                    Waits::Nothing => return,
                    Waits::Answers => None,
                    Waits::Quiet(rest) => Some(rest),
                };
                // The rest of the quiet, on the timer; the answers of the jobs, on the watch.
                let looked = async {
                    match looked {
                        Some(rest) => Deadline::after(rest).await,
                        None => std::future::pending().await,
                    }
                };
                tokio::select! {
                    changed = watch.changed() => {
                        if changed.is_err() {
                            return;
                        }
                    }
                    () = looked => {}
                    () = &mut most => return,
                }
            }
        });
    }
}

/// What the importer waits for before its next part (the module doc, The pace).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Waits {
    /// Nothing: the writer holds no job of the hub, and the hub has handed it none for [`QUIET`],
    /// or none ever, or its last one later than now, as a clock set back gives.
    Nothing,
    /// The answers of the jobs of the hub that the writer holds.
    Answers,
    /// The rest of the quiet after the last job that the hub handed.
    Quiet(Duration),
}

/// What the importer waits for at `now`, where the jobs of the hub stand as `aloft` says.
fn waits(aloft: &Aloft, now: Timestamp) -> Waits {
    if aloft.jobs > 0 {
        return Waits::Answers;
    }
    let Some(since) = aloft.last.and_then(|last| now.since(last)) else {
        return Waits::Nothing;
    };
    QUIET
        .checked_sub(Duration::from_millis(u64::from(since)))
        .filter(|rest| !rest.is_zero())
        .map_or(Waits::Nothing, Waits::Quiet)
}

/// The bodies of the events of `kind` that the log of `reader` holds, in its order: the data of
/// each event of the kind that this build reads. Once the daemon stops, the read ends at its next
/// page, with an error.
fn bodies(reader: &dyn Reader, kind: &str, stopping: &AtomicBool) -> io::Result<Vec<Value>> {
    let mut bodies = Vec::new();
    let mut after = None;
    loop {
        if stopping.load(Ordering::SeqCst) {
            return Err(io::Error::other("the daemon stops"));
        }
        let page = reader
            .read(&Scope::All, after.as_ref(), PAGE)
            .map_err(io::Error::other)?;
        for entry in page.entries {
            let Entry::Event(stored) = entry else {
                continue;
            };
            let ReadEvent::Read(event) = &stored.event else {
                continue;
            };
            if event.data.name() != kind {
                continue;
            }
            let text: Value = serde_json::from_str(stored.text.get()).map_err(io::Error::other)?;
            bodies.extend(text.get("data").cloned());
        }
        if !page.more {
            return Ok(bodies);
        }
        after = page.until;
    }
}

/// The data that the batch of a part adds, from the body of its progress where the importer made
/// one: the event `import.progressed` of that body.
fn progressed(body: Option<Value>) -> Result<Vec<Data>, StoreError> {
    body.map(serde_json::from_value::<Progressed>)
        .transpose()
        .map(|progress| progress.map(Data::ImportProgressed).into_iter().collect())
        .map_err(StoreError::new)
}

#[cfg(test)]
mod tests;
