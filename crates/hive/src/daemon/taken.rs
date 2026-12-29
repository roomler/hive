//! The inputs of hooks that the daemon took, known by their stamps, so that each is taken once.
//!
//! A stamp names one input: the shim draws its seed from the system's randomness for each input,
//! and the spool keeps an input under its stamp (`stamp.rs`, `spool.rs`). One input can reach the
//! hub more than once. The shim keeps in the spool an input whose answer did not come within its
//! wait, which the daemon may have taken all the same; a pass of the drain can hand over a file
//! that the drain before a hook that ends a turn hands over as well; and a daemon that ends after
//! it took a file of the spool and before it removed it, or after it took an input whose shim then
//! spooled it, finds the file at its next start. A take leans on what Hive took before it
//! (`hive_adapter::Known`), and what Hive took between two takes of one input can change what the
//! second writes under the ids of the first: a `PreToolUse` taken again after the `Interrupt` that
//! refused its call closes the call `interrupted` at the time of that end, under the id and the
//! time of the refusal, and the store holds the text that comes first
//! (`hive_store::contract::held_first`), which is the `interrupted`. So the hub knows each input
//! that it took by its stamp ([`Taken`]): a take of an input that it took observes the input for
//! its answer alone, and writes nothing (`hub.rs`). An input without a stamp, from a shim of an
//! older build, names no input, and is taken each time it comes.
//!
//! # With the commit
//!
//! A take is known once its batch is in the store. The job of a hook records its stamp once the
//! ingest took its batch, with the position of the log at which the batch stands: that of the
//! last event that the batch changed, or the newest of the log where it changed none. The writer
//! commits the group of the job after it (`keep.rs`): a job after it in the group finds the stamp,
//! and where the group does not commit, or the job is undone, the record goes with it
//! ([`Taken::not_kept`]), so an input whose first take was cut before its commit is taken whole by
//! the next. Once the group committed, and before the hook is answered and before a drain removes
//! the file of the input, the stamp is written to the record of the home ([`Taken::kept`]).
//!
//! # Across a restart
//!
//! The record of the home is the folder `<home>/taken/`, made for its user alone, of one file for
//! each generation of the record, named after its generation ([`Taken::forget`]), with one stamp
//! to a line as its header writes it, followed by a space and the position of its take where it
//! has one, and readable by its owner alone. The daemon reads every file at its start, before it
//! serves, and begins a generation of its own ([`Taken::open`]). A line that does not read is
//! passed over, and so is one that does not end in a newline: a line that a crash cut is the last
//! of its file, and one cut right after its stamp would read as a take with no position, which is
//! always held. A file that does not read is said and goes with its generation. A line is not
//! synced: a daemon that ends after it keeps it, since the system holds what the daemon wrote, and
//! a loss of power may lose the last lines. The stop closes the file once the writer of the store
//! has ended and before it lets go of the lock of the home (`listen.rs`), so that a start that
//! follows at once reads it, also on Windows, where a file still open is one that no other open
//! reads.
//!
//! A store put back from a copy while the daemon was stopped (`hive db`) holds the log up to the
//! copy, and the record names the takes after it as well, whose events the store no longer holds;
//! once it has taken changes of its own, it holds other changes under their numbers. So a start
//! holds a stamp only where the store knows the position of its take (`Hub::knows`): a read of the
//! store after the position is not refused as one of another store, one after its newest change,
//! or one at which it holds another change. A take with no position changed no log, and is held.
//! The check of a position is made from every change up to it (`Position::check`), so a store that
//! knows a position of one history knows each position of that history before it. The lines of
//! one file of the record are of one history, since one run of the daemon over one store wrote
//! them, or a start whose store knew them kept them. So the start bisects the positions of each
//! file, of each store in the order of their changes, with a few reads for each file. A read that
//! fails knows no position, which is the safe side.
//!
//! The start writes again without them the files that name stamps that it passes over, and says
//! how many it passed over: the next take of such an input takes it whole, as an input that was
//! never taken. A file that is not written again is said, and keeps those stamps, and each start
//! after it passes them over all the same for as long as its store does not know their positions,
//! however many changes it has taken since. A rewrite that a crash cut leaves its file whole and
//! the new one beside it, `<name>.new`, which the next start removes.
//!
//! Three limits remain, and in each an input of the spool may be taken a second time, as it was
//! before the record, where the ids that its stamp draws keep most of what it writes. All are on
//! the safe side of a second take, since the other side loses events.
//!
//! - A daemon that ends between the commit of a group and the record of its stamps loses those
//!   stamps.
//! - A commit that failed may be found done all the same once the store is opened again, as the
//!   writer of the store says (`hive_store::log::writer`). The group let its stamps go, so the
//!   next take of such an input is a second take.
//! - A stamp is kept past its day only where the spool holds the file of its hook (below), and what lies
//!   aside is no file of the spool. So a hook that a daemon took too late for its shim, and that an earlier
//!   build then set aside for the form of its frame, is taken again where it goes back more than a day later
//!   (`spool/aside.rs`).
//!
//! # How long
//!
//! A stamp is kept while its input can come again. A shim posts an input once, and keeps it in the
//! spool where the answer did not come within its wait, within its own life: its wait and the room
//! that it leaves for the keep, a second and a half at most (`cli/hook`), which the harness ends at
//! the timeout of the hook all the same (block B12). A file that the spool holds stays there until
//! a drain takes it, and a pass or a handing of the drain holds the hooks that it read for the
//! seconds of their handing. So on the tick of the daemon that counts (`listen.rs`, `Hub::tick`),
//! which comes [`CLOSE_EVERY`] after the one before it that counted at the soonest, a generation
//! that is due goes with its file, and of its stamps those whose files the spool holds pass to the
//! generation that stands ([`Taken::forget`]), as do those whose batches are not kept yet, which
//! their keep writes. A generation is due in either of two ways.
//!
//! - **A hold of ticks.** Its end, the beginning of the next, is [`HOLD_TICKS`] ticks ago. A hold
//!   is a day of ticks: far past the life of a shim, and past a night through which a computer
//!   that sleeps may hold a shim between its post and its spool, since the tick waits on the timer
//!   of the daemon (`sources.rs`), for which a sleep is one tick at most.
//! - **A hold of the hooks' own time.** The newest stamp that the record took is [`HOLD_MS`] after
//!   each stamp that the generation holds, its end is [`SETTLE_TICKS`] ticks ago, and it is not the
//!   last generation that a stopped daemon left, the one before the generation that the start
//!   began. The time of a stamp is when its shim ran, by the clock of its node, so where the hooks
//!   come faster than the ticks, as in a simulated week, the record holds about a hold of their
//!   time, and not every hook of a day of ticks.
//!
//! Two kinds of input come again after the hooks' own time moved a hold past them, and the second
//! way keeps both. A daemon that took an input and stopped before the drain removed its file finds
//! the file at a start days later, beside hooks stamped then: the spool holds the file, so its
//! stamp passes on, and the last generation that the daemon left goes only a hold of ticks after
//! the start, as it did before the hooks' own time counted. A computer that sleeps longer than a
//! hold may hold a shim between its post and its spool, and on its wake a hook stamped after the
//! sleep moves the newest stamp past the input of that shim. The shim keeps it within its life,
//! and of the [`SETTLE_TICKS`] ticks after the end of its generation a sleep is one at most, so a
//! minute of that life at least passes before the tick that lets the generation go, and its file
//! is in the spool by then. A pass of the drain that hands a hook which a handing took a moment
//! before is not held by the ticks: the drain looks at the files in flight and at the spool under
//! the lock of the hub, the lock under which a tick forgets (`listen.rs`), and hands only a hook
//! whose file the spool still holds, so each tick before the hand passed its stamp on. The ticks
//! only add room there.
//!
//! A new generation begins once the one that stands is [`HOLD_TICKS`] ticks old, once the newest
//! stamp that the record took is [`TURN_MS`] after the newest when it took the first stamp of that
//! generation, or once its file holds [`FILE_FULL`] bytes. So a stamp is kept for a hold to a hold
//! and a quarter of the hooks' own time, and at least [`SETTLE_TICKS`] ticks after the end of its
//! generation, and for one to two holds of ticks at the most. A daemon that is stopped forgets
//! nothing: the last generation that it left ends at its next start.
//!
//! Neither way reads the clock of the daemon, which is the time of day that a correction moves
//! either way. So within a run a step of the clock back, forward, or back and forward again moves
//! no forgetting. A stamp far ahead of the time, from a node whose clock ran ahead, lets each
//! generation after it go once its [`SETTLE_TICKS`] ticks have passed and the spool does not hold
//! its files, and the hooks' own time begins no generation until the stamps reach it: the hold of
//! ticks bounds the record then. The clock names the generations, which orders them and names
//! their files: the time at which a generation began, in milliseconds, or one after the name of
//! the generation before it where that is later. A start counts no tick of the runs before it, so
//! it reads the age of each generation that it finds from its name and the time of the start, in
//! whole ticks, and none where the name is after that time, and counts the end of each from the
//! start at the soonest for the hooks' own time. So a clock that went back across a restart delays
//! the forgetting by one hold of ticks at most. One that went forward across it may forget at the
//! first tick a generation that ended before the stop, but not the last one that the daemon left,
//! whose stamps live a hold of ticks after the start.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;
use hive_store::contract::{Position, StoreId};

use super::home::{create_own, make_own_folder, read_own, write_own};
use super::listen::CLOSE_EVERY;
use super::spool;
use super::stamp::Stamp;

/// The folder of the home that holds the record of the takes.
pub const TAKEN: &str = "taken";

/// How long a take is kept after the end of its generation at the least, in milliseconds: a day
/// (the module doc, How long).
pub const HOLD_MS: i64 = 24 * 3_600_000;

/// The milliseconds between two ticks of the daemon that count at the soonest, on which the record
/// forgets: [`CLOSE_EVERY`] (`Hub::tick`).
pub const TICK_MS: i64 = CLOSE_EVERY.as_millis() as i64;

/// A hold in ticks of the daemon, on which the record forgets: [`HOLD_MS`] at the least, since a
/// tick comes [`TICK_MS`] after the one before it at the soonest (the module doc, How long).
pub const HOLD_TICKS: i64 = HOLD_MS / TICK_MS;

/// The ticks after the end of a generation before the hooks' own time lets it go: two, of which a
/// sleep of the computer is one at most, so that a shim held across a sleep keeps its input in the
/// spool before them (the module doc, How long).
pub const SETTLE_TICKS: i64 = 2;

/// The hooks' own time, in milliseconds, after which a tick begins a new generation: a quarter of
/// [`HOLD_MS`], counted from the newest stamp that the record took when the generation that stands
/// took its first (the module doc, How long).
pub const TURN_MS: i64 = HOLD_MS / 4;

/// The most bytes of one file of the record that a start reads.
const FILE_MOST: usize = 64 * 1024 * 1024;

/// The bytes of the file of the generation that stands from which the next line begins a new
/// generation: a quarter of `FILE_MOST`, the most bytes of one file that a start reads. A line is
/// at most 116 bytes, a stamp of 52 and a position of 62 with a space and its end, so no file of
/// the record that the daemon writes is refused by its own read.
pub const FILE_FULL: usize = 16 * 1024 * 1024;

/// The inputs that the hub took, by their stamps (the module doc).
#[derive(Debug)]
pub struct Taken {
    /// Each stamp taken, with its generation and the position of its take.
    held: HashMap<Stamp, Held>,
    /// The generations, oldest first. The last one stands, and takes the new stamps.
    generations: Vec<Generation>,
    /// The ticks counted since the record was opened or made ([`Taken::forget`]).
    ticks: i64,
    /// The hooks' own time: the newest stamp that the record holds or held, in milliseconds, and
    /// `i64::MIN` before it took one (the module doc, How long).
    latest: i64,
    /// The name of the generation that the start began, where a start opened the record of a home:
    /// the one before it is the last that a stopped daemon left.
    started: Option<i64>,
    /// The stamps taken whose batches are not kept or let go yet, which no tick forgets.
    pending: HashSet<Stamp>,
    /// The home whose record this is, and the file of the generation that stands, where the record
    /// is kept on the disk.
    record: Option<Record>,
    /// The bytes of a file from which a new generation begins, [`FILE_FULL`] but in a test.
    full: usize,
    /// What the record does to its files.
    files: Files,
    /// The first error of a write of the record since one was said.
    unwritten: Option<io::Error>,
    /// The first file of a generation that was not removed since one was said, with the error.
    unremoved: Option<(PathBuf, io::Error)>,
}

/// One stamp of the record.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// The name of its generation.
    generation: i64,
    /// The position of the log at which the batch of its take stands, where the log held one.
    at: Option<Position>,
}

/// One generation of the record (the module doc, How long).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Generation {
    /// Its name, in milliseconds, which orders the generations and names the file.
    name: i64,
    /// The tick at which it began, from which its hold is counted: of the ticks since the record
    /// was opened, and before the first of them for a generation that the start found.
    began: i64,
    /// The newest stamp that it holds, in milliseconds, and `i64::MIN` where it holds none.
    newest: i64,
    /// The hooks' own time when it took its first stamp, from which [`TURN_MS`] begins the next
    /// generation, where it took one.
    since: Option<i64>,
}

impl Generation {
    /// A generation named `name` that began at the tick `began` and holds no stamp yet.
    const fn named(name: i64, began: i64) -> Self {
        Self {
            name,
            began,
            newest: i64::MIN,
            since: None,
        }
    }
}

/// The record of the takes in a home.
#[derive(Debug)]
struct Record {
    /// The home.
    home: PathBuf,
    /// The file of the generation that stands, where it was made.
    file: Option<File>,
    /// The bytes written to the file of the generation that stands, a line that failed among them.
    written: usize,
}

/// What the record does to its files: the ways of the home, but in a test, which makes one fail.
#[derive(Clone, Copy, Debug)]
struct Files {
    /// Writes a file of the record again, at a start (the module doc, Across a restart).
    rewrite: fn(&Path, &[u8]) -> io::Result<()>,
    /// Removes the file of a generation, or a file that a rewrite left beside it.
    remove: fn(&Path) -> io::Result<()>,
}

impl Files {
    /// The ways of the home.
    const OWN: Self = Self {
        rewrite: write_own,
        remove: removed,
    };
}

/// Removes a file of the record.
fn removed(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

impl Taken {
    /// A record with no generation yet, on the disk of `record` or in memory alone.
    fn new(record: Option<Record>) -> Self {
        Self {
            held: HashMap::new(),
            generations: Vec::new(),
            ticks: 0,
            latest: i64::MIN,
            started: None,
            pending: HashSet::new(),
            record,
            full: FILE_FULL,
            files: Files::OWN,
            unwritten: None,
            unremoved: None,
        }
    }

    /// A record in memory alone, whose first generation begins at `now`: that of a hub of a test,
    /// and of a hub that the daemon has not given the record of its home yet.
    pub fn in_memory(now: Timestamp) -> Self {
        let mut taken = Self::new(None);
        taken.begin(now.unix_millis());
        taken
    }

    /// The record of `home`: every generation that its folder holds, read, and a generation of its
    /// own begun at `now` (the module doc, Across a restart), with the lines that the start says
    /// of it. A stamp is held where its take has no position, or where `knows` says that the store
    /// knows the position of its take, which the start asks of a few positions of each file. Where
    /// the folder cannot be made or read, the record is kept in memory alone, and a line says so.
    pub fn open(
        home: &Path,
        now: Timestamp,
        knows: impl FnMut(&Position) -> bool,
    ) -> (Self, Vec<String>) {
        Self::opened(home, now, knows, Files::OWN)
    }

    /// [`Taken::open`], with the files of the record written and removed through `files`.
    fn opened(
        home: &Path,
        now: Timestamp,
        mut knows: impl FnMut(&Position) -> bool,
        files: Files,
    ) -> (Self, Vec<String>) {
        let folder = home.join(TAKEN);
        let mut said = Vec::new();
        let found = make_own_folder(&folder).and_then(|()| found(&folder));
        let (named, beside) = match found {
            Ok(found) => found,
            Err(error) => {
                said.push(format!(
                    "hive daemon: the record of the hooks taken in {} does not open, so the daemon keeps it in memory alone: {error}",
                    folder.display()
                ));
                return (Self::in_memory(now), said);
            }
        };
        let now = now.unix_millis();
        let mut taken = Self::new(Some(Record {
            home: home.to_owned(),
            file: None,
            written: 0,
        }));
        taken.files = files;
        for left in beside {
            match (files.remove)(&left) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => said.push(format!(
                    "hive daemon: the file {} that a rewrite of the record of the hooks taken left was not removed, so it stays until a later start removes it: {error}",
                    left.display()
                )),
                _ => {}
            }
        }
        let mut passed_over = 0_usize;
        for (name, file) in named {
            taken
                .generations
                .push(Generation::named(name, found_at(name, now)));
            let bytes = match read_own(&file, FILE_MOST) {
                Ok(bytes) => bytes,
                Err(error) => {
                    said.push(format!(
                        "hive daemon: the record of the hooks taken in {} does not read, so a hook of the spool that it names may be taken again: {error}",
                        file.display()
                    ));
                    continue;
                }
            };
            let lines: Vec<(&[u8], Stamp, Option<Position>)> = bytes
                .split_inclusive(|byte| *byte == b'\n')
                .filter_map(|line| {
                    let line = line.strip_suffix(b"\n")?;
                    let (stamp, at) = core::str::from_utf8(line).ok().and_then(line_of)?;
                    Some((line, stamp, at))
                })
                .collect();
            let known = known(
                lines.iter().filter_map(|(_, _, at)| at.as_ref()),
                &mut knows,
            );
            let mut kept_lines = Vec::new();
            let mut unknown = 0_usize;
            let mut newest = i64::MIN;
            for (line, stamp, at) in lines {
                if at.is_none_or(|at| known.contains(&at)) {
                    taken.held.insert(
                        stamp,
                        Held {
                            generation: name,
                            at,
                        },
                    );
                    newest = newest.max(stamp.at.unix_millis());
                    kept_lines.extend_from_slice(line);
                    kept_lines.push(b'\n');
                } else {
                    unknown += 1;
                }
            }
            taken.latest = taken.latest.max(newest);
            if let Some(found) = taken.generations.last_mut() {
                found.newest = newest;
            }
            if unknown > 0 {
                passed_over += unknown;
                if let Err(error) = (files.rewrite)(&file, &kept_lines) {
                    said.push(format!(
                        "hive daemon: the file {} of the record of the hooks taken was not written again without the takes that the store does not hold, so it keeps them, and each start passes them over for as long as its store does not hold them: {error}",
                        file.display()
                    ));
                }
            }
        }
        if passed_over > 0 {
            said.push(format!(
                "hive daemon: {passed_over} takes that the record of the hooks taken in {} names stand at changes that the store does not hold, as they do once a store is put back from a copy, so the daemon takes their hooks again where they come again",
                folder.display()
            ));
        }
        taken.begin(now);
        taken.started = Some(taken.standing().name);
        said.extend(taken.said());
        (taken, said)
    }

    /// Whether the hub took the input of `stamp`, or a job before this one in its group took it.
    pub fn holds(&self, stamp: &Stamp) -> bool {
        self.held.contains_key(stamp)
    }

    /// Records the take of the input of `stamp`, whose batch the ingest took at the position `at`
    /// of the log in a job that is not kept yet (the module doc, With the commit).
    pub fn take(&mut self, stamp: Stamp, at: Option<Position>) {
        let generation = self.standing().name;
        self.held.insert(stamp, Held { generation, at });
        self.pending.insert(stamp);
    }

    /// The batch of the take of `stamp` is kept, at `now`: the stamp passes to the generation that
    /// stands, and is written to the record of the home.
    pub fn kept(&mut self, stamp: &Stamp, now: Timestamp) {
        self.pending.remove(stamp);
        let Some(at) = self.held.get(stamp).map(|held| held.at) else {
            return;
        };
        let generation = self.write(stamp, at.as_ref(), now.unix_millis());
        if let Some(held) = self.held.get_mut(stamp) {
            held.generation = generation;
        }
    }

    /// The batch of the take of `stamp` is not kept: its job was undone, or its group did not
    /// commit, and the next take of the input takes it whole.
    pub fn not_kept(&mut self, stamp: &Stamp) {
        self.pending.remove(stamp);
        self.held.remove(stamp);
    }

    /// The ticks counted since the record was opened or made, which a test reads.
    /// The position of the take of `stamp`, for a test.
    #[cfg(test)]
    pub(crate) fn at_of(&self, stamp: &Stamp) -> Option<Position> {
        self.held.get(stamp)?.at
    }

    #[cfg(test)]
    pub(crate) fn ticks(&self) -> i64 {
        self.ticks
    }

    /// Counts a tick of the daemon, at `now` by its clock, and on it forgets the generations that
    /// are due, by a hold of ticks or by a hold of the hooks' own time, with their files, but the
    /// stamps whose files the spool of the home holds and those whose batches are not kept yet,
    /// which pass to the generation that stands; begins a new generation, named after `now`, where
    /// the one that stands is [`HOLD_TICKS`] ticks old or the hooks' own time moved [`TURN_MS`]
    /// past it; and gives the lines that say a write of the record that failed and a file that was
    /// not removed, since the last such lines (the module doc, How long). The stamps in
    /// `waiting`, of the inputs that wait for their folder (`waits.rs`), pass on too. A spool that does
    /// not read forgets nothing until a later tick, and so does a `waiting` of `None`, where nobody
    /// knows them now. A generation whose file was not removed is kept, with its stamps, until a later
    /// tick removes it.
    pub fn forget(&mut self, now: Timestamp, waiting: Option<HashSet<Stamp>>) -> Vec<String> {
        let now = now.unix_millis();
        self.ticks = self.ticks.saturating_add(1);
        let ticks = self.ticks;
        let (latest, started) = (self.latest, self.started);
        let due: Vec<i64> = self
            .generations
            .windows(2)
            .filter(|pair| {
                let (generation, next) = (pair[0], pair[1]);
                let ticked = next.began.saturating_add(HOLD_TICKS) <= ticks;
                let passed = generation.newest.saturating_add(HOLD_MS) <= latest
                    && next.began.max(0).saturating_add(SETTLE_TICKS) <= ticks
                    && started != Some(next.name);
                ticked || passed
            })
            .map(|pair| pair[0].name)
            .collect();
        let spooled: Option<HashSet<Stamp>> = match &self.record {
            _ if due.is_empty() => None,
            Some(record) => spool::waiting(&record.home)
                .ok()
                .map(|hooks| hooks.into_iter().map(|hook| hook.stamp).collect()),
            None => Some(HashSet::new()),
        };
        if let (Some(mut spooled), Some(waiting)) = (spooled, waiting) {
            spooled.extend(waiting);
            // Written to the generation that stands before the files of their own go.
            let passed: Vec<(Stamp, Option<Position>)> = self
                .held
                .iter()
                .filter(|(stamp, held)| due.contains(&held.generation) && spooled.contains(stamp))
                .map(|(stamp, held)| (*stamp, held.at))
                .collect();
            for (stamp, at) in passed {
                let generation = self.write(&stamp, at.as_ref(), now);
                if let Some(held) = self.held.get_mut(&stamp) {
                    held.generation = generation;
                }
            }
            // A take whose batch is not kept yet passes as it is: its keep writes it.
            let standing = self.standing().name;
            for stamp in &self.pending {
                if let Some(held) = self.held.get_mut(stamp)
                    && due.contains(&held.generation)
                {
                    held.generation = standing;
                }
            }
            let gone: Vec<i64> = due.into_iter().filter(|name| self.removes(*name)).collect();
            self.held.retain(|_, held| !gone.contains(&held.generation));
            self.generations
                .retain(|generation| !gone.contains(&generation.name));
        }
        let standing = self.standing();
        let turned = standing
            .since
            .is_some_and(|since| since.saturating_add(TURN_MS) <= self.latest);
        if turned || standing.began.saturating_add(HOLD_TICKS) <= ticks {
            self.begin(now);
        }
        self.said()
    }

    /// Closes the file of the generation that stands and keeps the record in memory alone from
    /// here on: the stop, once the writer of the store has ended and before it lets go of the lock
    /// of the home (the module doc, Across a restart).
    pub fn close(&mut self) {
        self.record = None;
    }

    /// The generation that stands.
    fn standing(&self) -> Generation {
        self.generations
            .last()
            .copied()
            .unwrap_or(Generation::named(i64::MIN, i64::MIN))
    }

    /// Begins a generation at the tick that stands, named after `now`, after the one that stands,
    /// and its file where the record is kept on the disk.
    fn begin(&mut self, now: i64) {
        let name = self
            .generations
            .last()
            .map_or(now, |last| last.name.saturating_add(1).max(now));
        self.generations.push(Generation::named(name, self.ticks));
        let Some(record) = &mut self.record else {
            return;
        };
        record.file = None;
        record.written = 0;
        match create_own(&record.home.join(TAKEN).join(name.to_string())) {
            Ok(file) => record.file = Some(file),
            Err(error) => {
                self.unwritten.get_or_insert(error);
            }
        }
    }

    /// Writes the line of `stamp`, taken at `at`, to the file of the generation that stands, where
    /// the record is kept on the disk, after a new generation named after `now` where that file is
    /// full, and gives the name of the generation that holds the line, whose newest stamp and the
    /// hooks' own time it moves on to the stamp where that is later.
    fn write(&mut self, stamp: &Stamp, at: Option<&Position>, now: i64) -> i64 {
        let full = self.full;
        if self
            .record
            .as_ref()
            .is_some_and(|record| record.file.is_some() && record.written >= full)
        {
            self.begin(now);
        }
        let stamped = stamp.at.unix_millis();
        self.latest = self.latest.max(stamped);
        let latest = self.latest;
        let generation = match self.generations.last_mut() {
            Some(standing) => {
                standing.newest = standing.newest.max(stamped);
                standing.since.get_or_insert(latest);
                standing.name
            }
            None => self.standing().name,
        };
        let Some(record) = &mut self.record else {
            return generation;
        };
        let Some(file) = &mut record.file else {
            return generation;
        };
        let line = match at {
            Some(at) => format!("{} {at}\n", stamp.text()),
            None => format!("{}\n", stamp.text()),
        };
        // A line that failed may be written in part, so it counts all the same.
        record.written = record.written.saturating_add(line.len());
        if let Err(error) = file.write_all(line.as_bytes()) {
            self.unwritten.get_or_insert(error);
        }
        generation
    }

    /// Removes the file of the generation `name`, where the record is kept on the disk, and gives
    /// whether it is gone.
    fn removes(&mut self, name: i64) -> bool {
        let Some(record) = &self.record else {
            return true;
        };
        let file = record.home.join(TAKEN).join(name.to_string());
        match (self.files.remove)(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                self.unremoved.get_or_insert((file, error));
                false
            }
            _ => true,
        }
    }

    /// The lines that say the first write of the record that failed and the first file that was not
    /// removed, since the last such lines.
    fn said(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        if let Some(error) = self.unwritten.take() {
            let folder = self
                .record
                .as_ref()
                .map_or_else(PathBuf::new, |record| record.home.join(TAKEN));
            said.push(format!(
                "hive daemon: the record of the hooks taken in {} was not written, so after a restart a hook of the spool that the daemon took may be taken again: {error}",
                folder.display()
            ));
        }
        if let Some((file, error)) = self.unremoved.take() {
            said.push(format!(
                "hive daemon: the file {} of the record of the hooks taken was not removed, so it stays and the takes that it names are kept longer, until a later tick removes it: {error}",
                file.display()
            ));
        }
        said
    }
}

/// The stamp of a line of the record, and the position of its take where the line gives one: a
/// stamp alone, or a stamp, a space and a position.
fn line_of(line: &str) -> Option<(Stamp, Option<Position>)> {
    match line.split_once(' ') {
        None => Some((Stamp::parse(line).ok()?, None)),
        Some((stamp, at)) => Some((Stamp::parse(stamp).ok()?, Some(at.parse().ok()?))),
    }
}

/// Of `positions`, those of the takes of one file of the record, the ones that the store knows, by
/// `knows`. The positions of each store are of one history, and the ones that the store knows are
/// the first of them in the order of their changes (the module doc, Across a restart), so a
/// bisection asks `knows` of a few of them.
fn known<'a>(
    positions: impl Iterator<Item = &'a Position>,
    knows: &mut impl FnMut(&Position) -> bool,
) -> HashSet<Position> {
    let mut of_stores: HashMap<StoreId, Vec<Position>> = HashMap::new();
    for at in positions {
        of_stores.entry(at.store()).or_default().push(*at);
    }
    let mut known = HashSet::new();
    for mut positions in of_stores.into_values() {
        positions.sort_by_key(|at| (at.change(), at.check()));
        positions.dedup();
        let first = positions.partition_point(|at| knows(at));
        positions.truncate(first);
        known.extend(positions);
    }
    known
}

/// The tick at which a generation named `name` that a start at `now` finds began: as many whole
/// ticks before the start as the name is before its time, and the start where the name is after
/// it (the module doc, How long).
fn found_at(name: i64, now: i64) -> i64 {
    -(now.saturating_sub(name).max(0) / TICK_MS)
}

/// The time in milliseconds that `name` names, where it is a name of a generation: digits alone,
/// with no leading zero.
fn generation_named(name: &str) -> Option<i64> {
    let canonical = !name.is_empty()
        && name.bytes().all(|byte| byte.is_ascii_digit())
        && (name == "0" || !name.starts_with('0'));
    canonical.then(|| name.parse().ok()).flatten()
}

/// The generations that the folder of a record holds, by their names, oldest first, each with its
/// file, and the files that a rewrite left beside them, `<name>.new`. A file of another name is
/// passed over.
type Found = (Vec<(i64, PathBuf)>, Vec<PathBuf>);

/// What the folder of a record holds ([`Found`]).
fn found(folder: &Path) -> io::Result<Found> {
    let (mut named, mut beside) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        match name.strip_suffix(".new") {
            Some(of) if generation_named(of).is_some() => beside.push(entry.path()),
            Some(_) => {}
            None => {
                if let Some(millis) = generation_named(&name) {
                    named.push((millis, entry.path()));
                }
            }
        }
    }
    named.sort();
    Ok((named, beside))
}

#[cfg(test)]
mod tests;
