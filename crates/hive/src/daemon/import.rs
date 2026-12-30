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
//! # The sessions that Hive launched
//!
//! Before each tick the part tells the importer which sessions this home launched and on which profile
//! ([`Conversations`]), so that it follows their transcripts and those of their workers also where the
//! person did not list the folder ([`Importer::follow_alone`]). Where the folder of these sessions does not
//! list, those that it named before stay. A folder that is not on the list counts for no whole look and
//! gives no records of live processes (The looks), as nothing of it is shown but these sessions, whose
//! processes their keepers watch.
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
//! The hooks come first. Before each part of lines, the keeper gives way to the jobs of the hub by
//! the one pace of the parts (`served.rs`, The pace, [`Flight::give_way`]): it hands the part only
//! once the writer of the store holds none of them, and the hub has handed it none for [`QUIET`],
//! the budget of the answer to a hook, on the clock of the daemon. It waits on the answers of those
//! jobs and on the timer of the daemon's sources, never longer than [`GIVE_WAY_MOST`] before one
//! part, after which it hands the part whatever comes, so that hooks that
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
//! # The looks
//!
//! After each tick, the part tells the hub what the tick found ([`Write::looked`]): the sessions in
//! whose transcripts the tick read on, the transcripts of their workers among them, by the progress
//! that the importer holds of each transcript before the tick and after it; the sessions whose
//! transcripts the importer held a progress of before the tick and the part did not know yet, and
//! in none of which the tick read on; the sessions of which the keeper left a transcript for later,
//! which keep no look from being whole and are not read to their end by one; and whether the tick
//! looked at every transcript: a whole look. A look is whole where the keeper refused none of its parts, the importer said nothing that
//! went wrong at the tick, the list of folders read, and each listed folder that is there opens,
//! passes the judgement of a listed folder and lists its names, as the walk of the importer asks of
//! it. The importer says a trouble once until it goes right, so the part asks the list and each
//! listed folder itself after each tick, and a list or a folder that stays unreadable or refused
//! keeps every look from being whole for as long as it does. A folder that is not there holds no
//! transcript, and a look is whole without it. The part keeps the answers of the looks over the
//! accounts that its judgements make for the ticks of a minute, as the importer keeps its own
//! (`crate::import::folders::Looks`). The first tick after a start finds every transcript whose
//! progress the log holds for the first time, and one that did not grow while no daemon ran is read
//! to its end where that look is whole. So the hub sees which sessions the import alone keeps alive
//! and which it has read to their end, and ends `lost` one read to its end whose last event, and
//! the last growth of its transcripts that a look saw after the first that read them, lie an hour
//! or more before the clock of the daemon (`quiet.rs`), at the first whole look after a start
//! where it was quiet before it. With the look go the records of the live processes of Claude Code
//! of this node in each profile whose folder of projects is on the list of the importer, where
//! setup puts it, which the part reads after the tick, on its own thread: the hub watches the
//! process of each (`watch.rs`, The records).
//!
//! # The tick after an answer
//!
//! A transcript whose folder nobody asked for yet is left by the tick that finds it, as the writer of the store
//! waits for no disk (`hub/waiting.rs`). Its folder answers within milliseconds, and the next tick is
//! seconds away. So after a tick that left something the part waits for the disk, for [`SOON`] at most and on its own
//! thread, and looks once more at once where something that was left is taken now ([`ticks_again`]). It does
//! so again only after a look that took a part. A folder that is known to give no answer is not waited for.
//!
//! What the importer and the hub count in ticks stands for time. So such a look counts for no tick
//! ([`Importer::look_again`]). Over a slow disk many of them follow one another at the first start, and a transcript that
//! was left would otherwise rest for a minute after a few seconds.
//!
//! # The stop
//!
//! The daemon stops the importer before the store stops. The stop wakes its thread, and the keeper
//! refuses each part of lines from then on, so that a tick under way ends at its next part, as it
//! ends where the store refuses one, and no other tick comes. The importer says then that it stops with
//! the daemon ([`DaemonStops`]), and no failure of the store. A part of lines that the writer of the
//! store holds as the stop comes, or that waits for it, is dropped before its events are appended, and
//! the next start reads it again; one whose events are being appended is kept. A keeper that gives way looks again
//! at once, and a read of the log at the start ends at its next page. The importer then writes
//! every progress that waits, through the writer of the store, which still takes jobs, and its
//! thread ends. So a start that follows goes on from where the import stood, and reads no line
//! twice. The stop waits for the thread no longer than the grace of the stop of the daemon
//! ([`With::grace`]): a thread that has not ended by then is said, and the stop goes on without it.
//! The part tells the hub that the importer runs before its thread starts, and that it stopped as
//! the thread ends, where it ends by a panic as well, so that no session that nothing sees waits
//! for a whole look of an importer that is gone (`unseen.rs`, The first looks).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_adapter::Observed;
use hive_claude::sessions;
use hive_core::clock::Clock;
use hive_core::event::import::Progressed;
use hive_core::event::{Data, KindName, ReadEvent, Source};
use hive_core::place::Folder;
use hive_store::contract::{Entry, Reader, StoreError};
use serde_json::Value;
use tokio::sync::oneshot;

use super::diagnostics::Diagnostics;
use super::launched::conversation::Conversations;
use super::parts::{Part, Stands, With, stays};
use super::quiet::Look;
#[cfg(doc)]
use super::served::QUIET;
use super::served::{Flight, Handing, Write};
use super::sources::Deadline;
use crate::import::handle::Handle;
use crate::import::importer::{self, DaemonStops, Importer, Keep, NotNow, Progressing};
use crate::import::{folders, progress};

/// The entries of one page of the read of the log at the start.
const PAGE: NonZeroUsize = NonZeroUsize::MIN.saturating_add(4095);

/// The longest that the importer gives way before one part: a minute, after which it hands the
/// part whatever comes, so that hooks that never pause hold the import back and never stop it.
pub const GIVE_WAY_MOST: Duration = Duration::from_secs(60);

/// The longest that the importer waits after a tick for the folders of what it left (the module doc, The tick after an
/// answer): well past what a disk takes that answers, and well within the grace of the stop, which waits for it.
const SOON: Duration = Duration::from_millis(500);

/// The importer of transcripts, as a part of the daemon: off until [`Part::start`].
#[derive(Default)]
pub struct Import {
    running: Option<Running>,
    /// What it was told of its home ([`Part::home_stands`]).
    stands: Option<Stands>,
}

/// The word to the hub that the importer of Claude Code runs, for as long as it stands: told as it
/// is made, before the thread of the importer starts, and taken back as it goes, with the thread,
/// whether the thread ends in order or by a panic, or where it never started. So no session that
/// nothing sees waits for a whole look of an importer that is gone (`unseen.rs`, The first looks).
struct Importing(Arc<dyn Write>);

impl Importing {
    /// Tells `writer` that the importer runs.
    fn told(writer: &Arc<dyn Write>) -> Self {
        writer.importing(hive_claude::adapter::HARNESS, true);
        Self(Arc::clone(writer))
    }
}

impl Drop for Importing {
    fn drop(&mut self) {
        // An importer that does not run holds no session that nothing sees back.
        self.0.importing(hive_claude::adapter::HARNESS, false);
    }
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

    fn home_stands(&mut self, stands: &Stands) {
        self.stands = Some(Arc::clone(stands));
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
        let mut keeper = Keeper::of(with, reader, &stopping);
        let home = with.home.to_owned();
        let diagnostics = with.diagnostics.clone();
        let stands = self.stands.clone().unwrap_or_else(stays);
        // No session that nothing sees ends before the first whole look (`unseen.rs`).
        let importing = Importing::told(with.writer);
        let (stop, stopped) = oneshot::channel();
        let (ending, ended) = oneshot::channel::<()>();
        let said = diagnostics.clone();
        let thread = thread::Builder::new()
            .name("import".to_owned())
            .spawn(move || {
                // It goes with the thread, and so ends the wait of the stop.
                let _ending = ending;
                // It goes with the thread before it, by a panic as well, and tells the hub that the
                // importer stopped before the stop ends its wait.
                let _importing = importing;
                match Importer::claude_code(&home, &mut keeper) {
                    Ok(started) => {
                        let say = |line: String| said.say(format!("hive daemon: {line}"));
                        run(started, &mut keeper, &say, &stands, stopped);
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
                    "hive daemon: the importer of transcripts did not end within the grace of the stop, {} ms, and the stop goes on without it: the store keeps the part that it is writing before it closes, and the next start reads any other",
                    running.grace.as_millis()
                ));
            }
        }
    }
}

/// The body of the thread of the importer: a tick at once and then every [`TICK`](importer::TICK),
/// on the timer of the daemon's sources, as [`importer::run`] ticks, each through [`tick`], until
/// `stop` is sent or dropped, and then the progress that waits. What a tick says goes to `say`. It
/// ends where the home is not the daemon's any more, as `stands` says before each tick and at the
/// stop: the memory of the importer is written by the path of the home, and there it would take the
/// place of the memory of another daemon.
fn run(
    mut importer: Importer,
    keeper: &mut Keeper,
    say: &dyn Fn(String),
    stands: &Stands,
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
    let mut is_again = false;
    while stands() {
        let mut ticked = if is_again {
            look_again(&mut importer, keeper)
        } else {
            tick(&mut importer, keeper)
        };
        for line in std::mem::take(&mut ticked.said) {
            say(line);
        }
        // The time to the next tick goes on while this one waits for the disk.
        let next = {
            let _timer = runtime.enter();
            Deadline::after(importer::TICK)
        };
        is_again = ticks_again(&ticked, keeper, is_again);
        if is_again {
            continue;
        }
        let stopped = runtime.block_on(async {
            tokio::select! {
                _ = &mut stop => true,
                () = next => false,
            }
        });
        if stopped {
            if stands() {
                for line in importer.stop(keeper).said {
                    say(line);
                }
            }
            return;
        }
    }
}

/// Whether one more look follows `ticked` at once (the module doc, The tick after an answer), where that one did so
/// itself as `is_again` says. It waits for [`SOON`] at most, and for nothing where nothing was left or the daemon stops. A stop
/// that comes meanwhile is met before that look.
fn ticks_again(ticked: &importer::Ticked, keeper: &Keeper, is_again: bool) -> bool {
    let may = !ticked.left.is_empty() && !(is_again && ticked.parts == 0);
    let stops = || keeper.stopping.load(Ordering::SeqCst);
    may && !keeper.refused && !stops() && keeper.writer.takes_soon(SOON) && !stops()
}

/// One tick of `importer` through `keeper`, then what it found told to the hub (the module doc,
/// The looks), and then one ask for a pass of the writer of shadow mode where the tick handed a
/// part of lines that was kept (the module doc, The pass of shadow mode).
fn tick(importer: &mut Importer, keeper: &mut Keeper) -> importer::Ticked {
    // The answers of the looks over the accounts hold for the ticks of a minute.
    if keeper.ticks.is_multiple_of(importer::PROGRESS_TICKS) {
        keeper.looks.forget();
    }
    keeper.ticks = keeper.ticks.saturating_add(1);
    look_by(Importer::tick, importer, keeper)
}

/// The same right behind a tick, which counts for none (the module doc, The tick after an answer).
fn look_again(importer: &mut Importer, keeper: &mut Keeper) -> importer::Ticked {
    look_by(Importer::look_again, importer, keeper)
}

/// A look of `importer` as `by` makes it.
fn look_by(
    by: fn(&mut Importer, &mut dyn Keep) -> importer::Ticked,
    importer: &mut Importer,
    keeper: &mut Keeper,
) -> importer::Ticked {
    keeper.handed = false;
    keeper.refused = false;
    // The transcripts that the importer held a progress of before the tick and that the part
    // did not know yet: at the first tick after a start, every one whose progress the log holds.
    let first = known_first(&mut keeper.known, importer.progressed());
    if let Ok(launched) = keeper.conversations.of(&keeper.home) {
        importer.follow_alone(launched);
    }
    let began = keeper.clock.now();
    let ticked = by(importer, keeper);
    let ended = keeper.clock.now();
    let listed = folders::listed(&keeper.home, hive_claude::adapter::HARNESS);
    let whole = !keeper.refused
        && ticked.said.is_empty()
        && listed
            .as_ref()
            .is_ok_and(|listed| listed.iter().all(|folder| opens(folder, &keeper.looks)));
    let grown = grown(&mut keeper.known, importer.progressed());
    let found = first
        .into_iter()
        .filter(|session| !grown.contains(session))
        .collect();
    let left = ticked.left.iter().map(|key| session_of(key).to_owned());
    let look = Look {
        harness: hive_claude::adapter::HARNESS.to_owned(),
        grown,
        found,
        left: left.collect(),
        began,
        ended,
        whole,
        is_cut: keeper.refused,
        records: listed
            .map(|listed| records(&listed, &keeper.names))
            .unwrap_or_default(),
    };
    keeper.writer.looked(look);
    if std::mem::take(&mut keeper.handed) {
        keeper.writer.ask_shadow();
    }
    ticked
}

/// Whether the walk of the importer looks into the listed folder `folder` (the module doc, The
/// looks): where it is there, it opens as a listed folder, passes the judgement of a listed
/// folder by its handle and by its way, and its names read, as `walk::listed` asks of it before it
/// walks under it, with the looks over the accounts of `looks`. A folder that is not there holds
/// no transcript to look at.
fn opens(folder: &Path, looks: &folders::Looks) -> bool {
    use crate::import::walk::Judge as _;

    let handle = match Handle::listed(folder) {
        Ok(handle) => handle,
        Err(error) => return error.kind() == io::ErrorKind::NotFound,
    };
    handle.judge_listed(looks).is_ok() && looks.way(folder).is_ok() && handle.names().is_ok()
}

/// The records of the live processes of this node of Claude Code in the profiles whose folder of
/// projects is among the folders `listed` on the list of the importer (`crate::import::folders`),
/// where setup puts it (the module doc, The looks): the reader gives only the records whose domain
/// names this system and one of `names`, and passes over and counts a record of a process of
/// another machine (`watch.rs`, The records).
fn records(listed: &[PathBuf], names: &[String]) -> sessions::Read {
    let mut read = sessions::Read::default();
    let mut profiles: Vec<&Path> = listed
        .iter()
        .filter_map(|folder| sessions::profile_of(folder))
        .collect();
    profiles.sort();
    profiles.dedup();
    for profile in profiles {
        let found = sessions::read(profile, names);
        read.records.extend(found.records);
        read.elsewhere = read.elsewhere.saturating_add(found.elsewhere);
        for (version, count) in found.skipped {
            let all = read.skipped.entry(version).or_default();
            *all = all.saturating_add(count);
        }
        read.unread = read.unread.saturating_add(found.unread);
    }
    read
}

/// The names that the system gives this node, as the selftest finds them
/// (`crate::selftest::names`): the domain of a record of a process of this node names one of them.
fn node_names() -> Vec<String> {
    let vars: BTreeMap<String, std::ffi::OsString> = std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value)))
        .collect();
    crate::selftest::names::nodes(&vars, crate::selftest::names::hosts())
}

/// Where the import of one transcript stands, as a look compares it: the bytes read, and how far
/// a line longer than a part was scanned.
type Mark = (u64, Option<u64>);

/// The harness's ids of the sessions of the transcripts whose progress `progressed` holds and
/// `known` does not, the transcripts of workers, `<session>.<worker>`, counted for their sessions;
/// `known` takes where each stands now. Before a tick, they are those that the importer held a
/// progress of and the part did not know yet (the module doc, The looks).
fn known_first(
    known: &mut BTreeMap<String, Mark>,
    progressed: &progress::Progressed,
) -> BTreeSet<String> {
    let mut first = BTreeSet::new();
    for (key, progress) in &progressed.0 {
        if known.contains_key(key) {
            continue;
        }
        let followed = &progress.followed;
        known.insert(
            key.clone(),
            (followed.read, followed.scanned.as_ref().map(|scan| scan.to)),
        );
        first.insert(session_of(key).to_owned());
    }
    first
}

/// The harness's id of the session of the transcript whose key is `key`: the key of the
/// transcript of a worker is `<session>.<worker>`.
fn session_of(key: &str) -> &str {
    key.split_once('.').map_or(key, |(session, _)| session)
}

/// The harness's ids of the sessions whose transcripts moved since `known`, each one that
/// `known` does not hold among them, the transcripts of workers, `<session>.<worker>`, counted for
/// their sessions; `known` takes where each stands now, and the key of a transcript that it does
/// not hold yet.
fn grown(
    known: &mut BTreeMap<String, Mark>,
    progressed: &progress::Progressed,
) -> BTreeSet<String> {
    let mut grown = BTreeSet::new();
    for (key, progress) in &progressed.0 {
        let followed = &progress.followed;
        let mark = (followed.read, followed.scanned.as_ref().map(|scan| scan.to));
        let moved = match known.get_mut(key) {
            Some(was) if *was == mark => false,
            Some(was) => {
                *was = mark;
                true
            }
            None => {
                known.insert(key.clone(), mark);
                true
            }
        };
        if moved {
            grown.insert(session_of(key).to_owned());
        }
    }
    grown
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

/// The folder of the home as text. A home that is none is taken for a folder that says no place, beside
/// which the folders of this node alone are asked for.
fn beside(home: &Path) -> Folder {
    let whole = home.to_str().and_then(|home| Folder::new(home).ok());
    whole.unwrap_or_else(|| Folder::new(".").expect("a folder"))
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
    /// Whether it refused a part, or the writer did, since the tick began: the look of the tick is
    /// not whole (the module doc, The looks).
    refused: bool,
    /// Where the import of each transcript stood at the end of the last tick, by its key.
    known: BTreeMap<String, Mark>,
    /// The home of the daemon, whose list of folders names the profiles whose records of live
    /// processes the looks read.
    home: PathBuf,
    /// The sessions that this home launched, whose transcripts are followed wherever their profile lies.
    conversations: Conversations,
    /// The folder beside which the folders that a transcript names are asked for: that of the home,
    /// since the importer does not say where a transcript lies ([`beside`]).
    beside: Folder,
    /// The names of this node, which the domain of a record of a process of this node names.
    names: Vec<String>,
    /// The answers of the looks over the accounts that the judgements of the listed folders made,
    /// which it forgets every [`PROGRESS_TICKS`](importer::PROGRESS_TICKS) ticks, as the importer
    /// forgets its own (the module doc, The looks).
    looks: folders::Looks,
    /// The ticks so far.
    ticks: u64,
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
            self.goes_on()?;
            // Many may be left at once, so none of them waits until the hub is quiet.
            if self.writer.leaves(part.bytes) {
                return Err(NotNow.into());
            }
            // The jobs of the hub come first (the module doc, The pace).
            self.give_way();
            self.goes_on()?;
        }
        let lines = !part.bytes.is_empty();
        let stopping = Arc::clone(&self.stopping);
        // Whether the writer dropped the part for the stop, and not for an error of the store.
        let dropped = Arc::new(AtomicBool::new(false));
        let drops = Arc::clone(&dropped);
        let handing = Handing {
            harness: part.harness.to_owned(),
            source: Source::TranscriptImport,
            bytes: part.bytes.to_vec(),
            file: Some(self.beside.clone()),
            resume: part.resume.cloned(),
            adding: Box::new(move |observed| {
                // The batch is not appended yet: the next start reads the part again.
                if lines && stopping.load(Ordering::SeqCst) {
                    drops.store(true, Ordering::SeqCst);
                    return Err(StoreError::new(DaemonStops));
                }
                progressed(progress(observed))
            }),
        };
        let observed = self.writer.hand(handing).map_err(|not| {
            if not.is_taken_later() {
                return NotNow.into();
            }
            self.refused = true;
            if dropped.load(Ordering::SeqCst) {
                DaemonStops.into()
            } else {
                io::Error::other(not.to_string())
            }
        })?;
        self.handed |= lines;
        Ok(observed)
    }
}

impl Keeper {
    /// The keeper of the part that the daemon starts `with`, which reads the log once with `reader`.
    fn of(with: &With<'_>, reader: Box<dyn Reader>, stopping: &Arc<AtomicBool>) -> Self {
        Self {
            writer: Arc::clone(with.writer),
            reader: Some(reader),
            stopping: Arc::clone(stopping),
            clock: Arc::clone(with.clock),
            handed: false,
            refused: false,
            known: BTreeMap::new(),
            home: with.home.to_owned(),
            conversations: Conversations::default(),
            beside: beside(with.home),
            names: node_names(),
            looks: folders::Looks::default(),
            ticks: 0,
        }
    }

    /// Refuses the part where the daemon stops, which ends the tick.
    fn goes_on(&mut self) -> io::Result<()> {
        if self.stopping.load(Ordering::SeqCst) {
            self.refused = true;
            return Err(DaemonStops.into());
        }
        Ok(())
    }

    /// Waits until the writer holds no job of the hub and the hub has handed it none for [`QUIET`]
    /// on the clock of the daemon, until the daemon stops, or for [`GIVE_WAY_MOST`] at most, on the
    /// timer of the daemon's sources, by the one pace of the parts (`served.rs`, The pace). Where
    /// the timer cannot be had, it does not wait.
    fn give_way(&self) {
        let flight = self.writer.flight();
        if !flight.holds(self.clock.now()) {
            return;
        }
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        else {
            return;
        };
        let stopping = &self.stopping;
        let stops = move || stopping.load(Ordering::SeqCst);
        runtime.block_on(async {
            let mut most = Deadline::after(GIVE_WAY_MOST);
            flight
                .give_way(self.clock.as_ref(), &mut most, &stops)
                .await;
        });
    }
}

/// The bodies of the events of `kind` that the log of `reader` holds, in its order: the data of
/// each event of the kind that this build reads. Once the daemon stops, the read ends at its next
/// page, with an error.
fn bodies(reader: &dyn Reader, kind: &str, stopping: &AtomicBool) -> io::Result<Vec<Value>> {
    let name = KindName::try_from(kind.to_owned()).map_err(io::Error::other)?;
    let mut bodies = Vec::new();
    let mut after = None;
    loop {
        if stopping.load(Ordering::SeqCst) {
            return Err(io::Error::other("the daemon stops"));
        }
        let page = reader
            .of_kind(&name, after.as_ref(), PAGE)
            .map_err(io::Error::other)?;
        for entry in page.entries {
            let Entry::Event(stored) = entry else {
                continue;
            };
            let ReadEvent::Read(_) = &stored.event else {
                continue;
            };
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
