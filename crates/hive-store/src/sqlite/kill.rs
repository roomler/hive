//! The kill test: a process that writes a store is ended by the system at a point of its code,
//! and the store that it leaves is opened again and held to what the process was told.
//!
//! A round:
//!
//! 1. draws, from its seed, the batches of texts that the child appends ([`batches`]), and stops
//!    the child either at the visit of a point ([`Stop::Parked`]) or right after a count of
//!    answers ([`Stop::Loose`]). The point says what the child does: a point of an append, or a
//!    loose round, appends the batches through the writer thread; a point of the opening opens a
//!    store that lacks a migration; a point of a put puts a body; the point of a claim claims a
//!    name; a point of a roll-up rolls the steps of a turn up ([`rolled`]); the point of a write of
//!    rows appends each batch and then writes rows after it ([`page_of_rows`]). For all but an append,
//!    the round first writes the store that the child opens, from the first batches, or for a
//!    roll-up from the first texts of the sample `ep-7`, and closes it;
//! 2. starts the child, this test executable with the test [`child`], in a home of the kit and in
//!    a group of the kit's process layer, with the seed and the home in [`ROUND`], the point in
//!    [`PARK_AT`], and its standard output in a pipe. The child appends the batches in waves of
//!    one to four jobs in flight, three waves in four in jobs handed as written, whose groups
//!    commit without a sync, and the fourth in jobs handed as synced, and writes `answered <n>`
//!    once the job of batch `n` was answered. A parked round ends the child at the third visit of
//!    its point. For every point but `DifferenceRecorded` and `OldMoved` that visit falls in one
//!    of the first three waves, so in a group that commits without a sync, and for those two in
//!    the eighth wave, which is handed as synced. The points at which the group's own commit
//!    matters, `Committing`, `Committed` and `Answered`, are among the first: a round holds that a
//!    process ended at any point of an append loses no commit that was written and not synced,
//!    since the system keeps what a process wrote;
//! 3. reads the lines of the child on a thread of its own, which sends each on a channel, and
//!    waits on the channel within [`ROUND_WAIT`] for `parked <point>`, or for the answer that the
//!    loose round counts to. The child of a loose round goes on appending, so the system ends it
//!    somewhere in a later append, inside SQLite as often as not, or once it answered every
//!    batch, when it keeps its store open and stands still;
//! 4. opens the store in this process while the child stands still, which is refused as busy,
//!    since the child's store holds its lock until the child ends; has the system end the child
//!    with what it started (`Group::end` with no wait); and opens the store in this process, which
//!    the lock that the child held does not refuse, and which checks the file where the child's
//!    opening had marked it open. A child that stood still inside the copy before a migration
//!    leaves the copy whole beside its name, and the round cuts it to half, as a stop inside
//!    `VACUUM INTO` leaves it;
//! 5. holds the store to the store in memory: every answered batch is there, once, at the
//!    positions that the store in memory gives; the batch in flight is there whole or not at all;
//!    the counts are those of the store in memory after the same batches. Of a round of the
//!    opening, the put, the claim or the roll-up, it holds what that work leaves, and of the
//!    opening the copy before the migration too, whole under its name; of a write of rows, that
//!    they are behind the log and never ahead of it;
//! 6. appends every batch again, the answered ones among them, and holds the store to the store
//!    in memory given every batch: nothing is there twice.
//!
//! A round of the opening may first put a copy of an earlier state of the store under the name of
//! the copy before the migration ([`Before::OtherState`]), which the child makes again over it. The
//! round then holds that, after the end of the child, the name holds one of the two copies whole.
//!
//! On every change, one parked round for each point of an append, and one for each point of the
//! opening, a put, a claim, a roll-up, a write of rows and a new file of a damaged store, and of the copy over a
//! copy of another state, on the three systems. Every night, a thousand rounds,
//! parked and loose.

use core::fmt::Debug;
use core::num::NonZeroUsize;
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::Event;
use hive_core::id::{NodeId, ProjectId, RunId};
use hive_core::name::RunName;
use hive_core::strategy::{data, event_of, generators, id, name, runner_of, unread_text};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Group;
use proptest::strategy::{Just, Strategy, ValueTree as _};
use proptest::test_runner::TestRunner;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::backup::{self, Depth};
use super::checkpoint::Bounds;
use super::local::Roots;
use super::points::{PARK_AT, Point};
use super::rollup::RollUp;
use super::schema::{self, Migration};
use super::unsynced;
use super::{Care, Durability, FILE, SqliteStore};
use crate::blobs::{FOLDER, clean};
use crate::contract::{
    BlobError, Blobs, Claim, Counts, MemoryStore, Position, Reader, Scope, Store, StoreId, Writer,
};
use crate::log::fold::tests::{every, group, mark, run_row};
use crate::log::fold::{Folded, FoldedRead, FoldedWrite as _, MemoryFolds, Order};
use crate::log::writer::Log;

/// How long a round waits for a line of its child, a timeout of a channel: far past what it
/// takes.
pub const ROUND_WAIT: Duration = Duration::from_secs(60);

/// The variable that gives the child its seed and its home: `<seed>:<home>`.
pub const ROUND: &str = "HIVE_KILL_ROUND";

/// The name of [`child`] among the tests of the executable.
const CHILD: &str = "sqlite::kill::child";

/// The code with which a child ends where its input ended before the round ended it.
const LEASHED: i32 = 3;

/// The batches that a round writes before a child that does not append starts: the store that it
/// opens.
const WRITTEN_BEFORE: usize = 4;

/// The id of the summary of a round of a roll-up: an invented id.
const SUMMARY: &str = "00000000-0000-7000-8000-0000000000b1";

/// How a round ends its child.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stop {
    /// At the visit of a point, where the child parks.
    Parked {
        /// The point.
        point: Point,
        /// The visit, counted from 1.
        visit: u64,
    },
    /// Right after the child wrote this many answers.
    Loose {
        /// The answers.
        answered: u64,
    },
}

/// What the child of a round does, by the point at which it parks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    /// Appends the batches through the writer thread.
    Append,
    /// Opens a store that lacks a migration.
    Open,
    /// Puts a body.
    Put,
    /// Claims a name.
    Claim,
    /// Rolls the steps of a turn up into a summary.
    RollUp,
    /// Appends the batches, and writes a page of rows after each.
    Fold,
    /// Opens a store that SQLite calls damaged, of which the opening makes a new one.
    Anew,
}

impl Work {
    /// The work that passes a point.
    fn of(point: Option<Point>) -> Self {
        match point {
            Some(Point::CopyWritten | Point::Copied | Point::Migrated | Point::Reread) => {
                Self::Open
            }
            Some(Point::BodyWritten | Point::BodyMoved) => Self::Put,
            Some(Point::ClaimWritten) => Self::Claim,
            Some(Point::SummaryWritten | Point::StepsRemoved) => Self::RollUp,
            Some(Point::RowsWritten) => Self::Fold,
            Some(
                Point::AnewLooked
                | Point::AnewSeen
                | Point::AnewAgain
                | Point::AnewBegun
                | Point::AnewWritten
                | Point::AnewNamed
                | Point::AnewKept
                | Point::AnewMoved,
            ) => Self::Anew,
            _ => Self::Append,
        }
    }
}

/// A line of the child.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Said {
    /// The store is open, and the work begins.
    Ready,
    /// The job of a batch was answered.
    Answered(usize),
    /// The child parked at a point.
    Parked(String),
    /// The child did all of its work and waits.
    Done,
    /// The child failed, as the harness of the tests says it.
    Failed,
    /// A line of the harness of the tests.
    Other,
}

impl Said {
    /// What a line says. Where the harness of the tests runs one test at a time, it writes the
    /// name of the test and ` ... ` before the test runs, so the first line of the child follows
    /// on that line; the part after the last ` ... ` is what the line says.
    fn of(line: &str) -> Self {
        let said = line.rsplit_once(" ... ").map_or(line, |(_, said)| said);
        if said == "ready" {
            Self::Ready
        } else if said == "done" {
            Self::Done
        } else if said == "FAILED" {
            Self::Failed
        } else if let Some(point) = said.strip_prefix("parked ") {
            Self::Parked(point.to_owned())
        } else if let Some(n) = said.strip_prefix("answered ").and_then(|n| n.parse().ok()) {
            Self::Answered(n)
        } else {
            Self::Other
        }
    }
}

/// What stands under the name of the copy before the migration when the child of a round of the
/// opening starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Before {
    /// Nothing.
    Nothing,
    /// A whole copy of the store before its last batch, which holds another state than the file.
    OtherState,
}

/// Plays one round from a seed, and gives what broke a rule, where something did.
pub fn round(seed: u64, stop: Stop) -> Result<(), String> {
    round_with(seed, stop, Before::Nothing)
}

/// Plays one round from a seed, with what stands under the name of the copy before a migration
/// at its start, and gives what broke a rule, where something did.
pub fn round_with(seed: u64, stop: Stop, before: Before) -> Result<(), String> {
    let home = Home::new("kill").map_err(|error| format!("a home of the kit: {error}"))?;
    let batches = batches(seed);
    let point = match stop {
        Stop::Parked { point, .. } => Some(point),
        Stop::Loose { .. } => None,
    };
    let work = Work::of(point);
    if work != Work::Append {
        let mut store = opened(home.folder(), schema::MIGRATIONS)?;
        let written = match work {
            Work::RollUp => rolled().0,
            _ => batches[..WRITTEN_BEFORE].to_vec(),
        };
        let other = home.folder().join("a copy of another state");
        let last = written.len() - 1;
        for (at, batch) in written.into_iter().enumerate() {
            if work == Work::Open && before == Before::OtherState && at == last {
                backup::backup(&home.folder().join(FILE), &other)
                    .map_err(|error| format!("the copy of another state: {error}"))?;
            }
            Writer::append(&mut store, batch)
                .map_err(|error| format!("the store before the child: {error}"))?;
        }
        store
            .close()
            .map_err(|error| format!("the store before the child: {error}"))?;
        if other.exists() {
            std::fs::rename(&other, copy_of(home.folder())?.0)
                .map_err(|error| format!("the copy of another state takes the name: {error}"))?;
        }
    }
    if work == Work::Anew {
        names_a_page_free(home.folder())?;
    }
    let answered = ended(&home, seed, stop)?;
    if work == Work::Anew {
        // One of the two files has the name, and the damaged one is not checked.
        return held_after_a_new_file(home.folder(), &batches);
    }
    if point == Some(Point::CopyWritten) {
        // The child stood still with the copy before the migration whole beside its name. A stop
        // inside `VACUUM INTO` leaves it cut, and the next opening makes it again.
        let (_, part) = copy_of(home.folder())?;
        cut(&part)?;
    }
    if work == Work::Open && before == Before::OtherState {
        one_copy_whole(home.folder(), &batches)?;
    }
    let file = home.folder().join(FILE);
    let found = backup::check(&file, Depth::Full)
        .map_err(|error| format!("the file that the child left is not checked: {error}"))?;
    if !found.problems.is_empty() {
        return Err(format!(
            "the check of the file that the child left found {:?}",
            found.problems
        ));
    }
    match work {
        Work::Append => held_after_appends(home.folder(), &batches, &answered),
        Work::Open => held_after_the_opening(home.folder(), &batches),
        Work::Put => held_after_a_put(home.folder(), seed, &batches),
        Work::Claim => held_after_a_claim(home.folder(), seed, &batches),
        Work::RollUp => held_after_a_roll_up(home.folder()),
        Work::Fold => held_after_a_fold(home.folder(), &batches, stop),
        Work::Anew => held_after_a_new_file(home.folder(), &batches),
    }
}

/// The list of the free pages of the store of a home, which was not closed, names a page that a table holds. SQLite calls the file
/// damaged, and nothing of it is lost.
fn names_a_page_free(home: &Path) -> Result<(), String> {
    let file = home.join(FILE);
    let store = opened(home, schema::MIGRATIONS)?;
    let page = super::damaged::bytes::root_of(&store, "differences");
    drop(store);
    let mut bytes = std::fs::read(&file).map_err(|error| format!("its file: {error}"))?;
    let page = u32::try_from(page).map_err(|error| format!("the page: {error}"))?;
    bytes[32..36].copy_from_slice(&page.to_be_bytes());
    bytes[36..40].copy_from_slice(&1_u32.to_be_bytes());
    std::fs::write(&file, &bytes).map_err(|error| format!("its file: {error}"))
}

/// Of an opening that makes a new file of a damaged one: the next opening gives a store with everything that it held, the
/// damaged file is kept under one name and no part of a new one is left.
fn held_after_a_new_file(home: &Path, batches: &[Vec<String>]) -> Result<(), String> {
    let (mut store, _) = opened_again(home, schema::MIGRATIONS)?;
    let mut memory = MemoryStore::new(Writer::store(&store));
    held_written_before(&store, &mut memory, batches)?;
    let kept = super::anew::kept(home).map_err(|error| format!("the home: {error}"))?;
    if kept.len() != 1 || kept[0].lost != 0 {
        return Err(format!("the damaged file is kept as {kept:?}"));
    }
    if home.join(super::anew::PART).exists() {
        return Err("a part of a new file is left".to_owned());
    }
    again(&mut store, &mut memory, batches, "the new file")?;
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))?;
    let found = backup::check(&home.join(FILE), Depth::Full)
        .map_err(|error| format!("the new file is not checked: {error}"))?;
    match found.problems.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "the check of the new file found {:?}",
            found.problems
        )),
    }
}

/// Starts the child of a round in a home, waits for its stop, has the system end it, and gives
/// the batches that it was answered for, in the order of their answers.
fn ended(home: &Home, seed: u64, stop: Stop) -> Result<Vec<usize>, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("the path of the test executable: {error}"))?;
    let failures = home.folder().join("child-errors.txt");
    let errors = std::fs::File::create(&failures)
        .map_err(|error| format!("{}: {error}", failures.display()))?;
    let mut command = Command::new(executable);
    // Where the tests run with line coverage, a child that the system ends while it writes its
    // profile at its exit leaves a profile cut short, and one such profile fails the merge of the
    // whole run. So the child writes its profile into its home, which the test removes: a child
    // that is ended at a point it never passes gives no coverage that counts.
    command
        .args([CHILD, "--exact", "--ignored", "--nocapture"])
        .env(ROUND, format!("{seed}:{}", home.folder().display()))
        .env("LLVM_PROFILE_FILE", home.folder().join("child-%p.profraw"))
        .env_remove(PARK_AT);
    if let Stop::Parked { point, visit } = stop {
        command.env(PARK_AT, format!("{}:{visit}", point.name()));
    }
    let mut group = Group::new();
    let place = group
        .start_with("child", command, Stdio::piped(), Stdio::from(errors))
        .map_err(|error| format!("the child did not start: {error}"))?;
    let output = group
        .at(place)
        .and_then(|child| child.take_output())
        .ok_or("the child has no output")?;
    let (sender, lines) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if line.as_ref().is_err() || sender.send(line.unwrap_or_default()).is_err() {
                break;
            }
        }
    });
    let mut answered = Vec::new();
    let waited = wait(&lines, stop, &mut answered);
    let busy = match waited {
        Ok(()) => refused_beside_the_child(home.folder()),
        Err(_) => Ok(()),
    };
    let end = group.end(place, Duration::ZERO);
    let rest = drain(&lines, &mut answered);
    let _ = reader.join();
    let left = group.left();
    let why_failed = || std::fs::read_to_string(&failures).unwrap_or_default();
    waited.map_err(|why| {
        format!(
            "{why}. What the child wrote on its errors: {}",
            why_failed()
        )
    })?;
    end.map_err(|error| format!("the child was not ended: {error}"))?;
    busy?;
    rest?;
    if !left.is_empty() {
        return Err(format!("the round left processes that run: {left:?}"));
    }
    Ok(answered)
}

/// Opens the store of a home in this process while the child writes it, which is refused at once
/// as busy: the child's writer holds the lock of the file, in a process of its own.
fn refused_beside_the_child(home: &Path) -> Result<(), String> {
    match SqliteStore::open_with(
        home,
        made(),
        &Roots::default(),
        super::moving::Pause::none(),
        schema::MIGRATIONS,
        Care::ALL,
    ) {
        Err(super::OpenError::Busy(_)) => Ok(()),
        Err(error) => Err(format!(
            "a second writer beside the child is refused, but not as busy: {error}"
        )),
        Ok(_) => {
            Err("a second writer opened the store beside the child, which writes it".to_owned())
        }
    }
}

/// Waits for the line of the child at which the round ends it.
fn wait(lines: &Receiver<String>, stop: Stop, answered: &mut Vec<usize>) -> Result<(), String> {
    loop {
        let line = match lines.recv_timeout(ROUND_WAIT) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "the child wrote no line within {ROUND_WAIT:?}, where the round waits for {stop:?}, after the answers {answered:?}"
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "the child ended its output, where the round waits for {stop:?}, after the answers {answered:?}"
                ));
            }
        };
        match (Said::of(&line), stop) {
            (Said::Answered(n), Stop::Loose { answered: count }) => {
                answered.push(n);
                if answered.len() as u64 >= count {
                    return Ok(());
                }
            }
            (Said::Answered(n), Stop::Parked { .. }) => answered.push(n),
            (Said::Ready, Stop::Loose { answered: 0 }) | (Said::Done, Stop::Loose { .. }) => {
                return Ok(());
            }
            (Said::Parked(at), Stop::Parked { point, .. }) if at == point.name() => return Ok(()),
            (Said::Parked(at), _) => {
                return Err(format!(
                    "the child parked at {at}, where the round waits for {stop:?}"
                ));
            }
            (Said::Done, Stop::Parked { .. }) => {
                return Err(format!(
                    "the child did all of its work and never reached {stop:?}, after the answers {answered:?}"
                ));
            }
            (Said::Failed, _) => return Err(format!("the child failed: {line}")),
            (Said::Ready | Said::Other, _) => {}
        }
    }
}

/// Reads the lines that the child wrote before its end, until the pipe ends.
fn drain(lines: &Receiver<String>, answered: &mut Vec<usize>) -> Result<(), String> {
    loop {
        match lines.recv_timeout(ROUND_WAIT) {
            Ok(line) => {
                if let Said::Answered(n) = Said::of(&line) {
                    answered.push(n);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "the output of the ended child did not end within {ROUND_WAIT:?}"
                ));
            }
        }
    }
}

/// Of an append: the store holds what the store in memory holds after the batches in order, up
/// to the last that was answered or past it, one whole batch at a time; and after every batch
/// came again, it holds what the store in memory holds after them.
///
/// The batches are queued in their order, and a group commits the jobs that it took in theirs,
/// so what a store holds is the batches up to one, and an answer of a batch says that the store
/// holds it and every batch before it, whatever order the answers of a group came in.
fn held_after_appends(
    home: &Path,
    batches: &[Vec<String>],
    answered: &[usize],
) -> Result<(), String> {
    let (mut store, checked) = opened_again(home, schema::MIGRATIONS)?;
    if !checked {
        return Err(NOT_CHECKED.to_owned());
    }
    let mut memory = MemoryStore::new(Writer::store(&store));
    let least = answered.iter().max().map_or(0, |last| last + 1);
    let whole = held_to_a_prefix(&store, &mut memory, batches, least)?;
    again(
        &mut store,
        &mut memory,
        batches,
        &format!("the {whole} batches that were there"),
    )?;
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))
}

/// What a round says where the opening after the end of the child did not check the file.
const NOT_CHECKED: &str =
    "the opening after the end of the child did not check the file, which the child had open";

/// The number of batches, from `least` on, after which the store in memory holds what the store
/// holds, with the store in memory left there.
fn held_to_a_prefix(
    store: &SqliteStore,
    memory: &mut MemoryStore,
    batches: &[Vec<String>],
    least: usize,
) -> Result<usize, String> {
    let (log, counts) = state(store)?;
    for batch in &batches[..least] {
        append(memory, batch)?;
    }
    for whole in least..=batches.len() {
        if state(&*memory)? == (log.clone(), counts) {
            return Ok(whole);
        }
        if let Some(batch) = batches.get(whole) {
            append(memory, batch)?;
        }
    }
    Err(format!(
        "the store holds no state that the batches give in order from the {least} that were answered: it holds {} events, the last at {:?}, and the counts {counts:?}",
        log.len(),
        log.last().map(|(position, _)| position)
    ))
}

/// Appends every batch again to both stores, and holds the store to the store in memory.
fn again(
    store: &mut SqliteStore,
    memory: &mut MemoryStore,
    batches: &[Vec<String>],
    after: &str,
) -> Result<(), String> {
    for batch in batches {
        Writer::append(store, batch.clone())
            .map_err(|error| format!("an append after the end of the child: {error}"))?;
        append(memory, batch)?;
    }
    let (found, expected) = (state(&*store)?, state(&*memory)?);
    if found != expected {
        return Err(format!(
            "after {after}, and every batch again, the store holds {} events and the counts {:?}, where the store in memory holds {} events and the counts {:?}: something is there twice, or missing",
            found.0.len(),
            found.1,
            expected.0.len(),
            expected.1
        ));
    }
    Ok(())
}

/// Of the opening of a store that lacks a migration: the store opens with the migration, at its
/// version, and holds what it held before, and the copy before the migration is whole under its
/// name.
fn held_after_the_opening(home: &Path, batches: &[Vec<String>]) -> Result<(), String> {
    let later = with_one_more();
    let (mut store, _) = opened_again(home, later)?;
    let version: u32 = store
        .connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| format!("the version of the store: {error}"))?;
    if version != schema::known() + 1 {
        return Err(format!(
            "the store opened at the version {version}, where its migrations end at {}",
            schema::known() + 1
        ));
    }
    let mut memory = MemoryStore::new(Writer::store(&store));
    held_written_before(&store, &mut memory, batches)?;
    held_in_the_copy(home, &memory)?;
    again(&mut store, &mut memory, batches, "the opening")?;
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))
}

/// The copy before the migration of a round of the opening is whole under its name: it keeps
/// every rule of the full check, at the version before the migration, and it opens as the store
/// that it copied, which the store in memory holds. Nothing of it is left beside its name.
fn held_in_the_copy(home: &Path, before: &MemoryStore) -> Result<(), String> {
    let (copy, part) = copy_of(home)?;
    if part.exists() {
        return Err(format!(
            "the opening left {} beside the copy before the migration",
            part.display()
        ));
    }
    let (found, expected) = (state_of_the_copy(&copy)?, state(before)?);
    if found != expected {
        return Err(format!(
            "the copy before the migration holds {} events and the counts {:?}, where the store before it held {} events and the counts {:?}",
            found.0.len(),
            found.1,
            expected.0.len(),
            expected.1
        ));
    }
    Ok(())
}

/// Of a round that started with a copy of another state under the name of the copy: after the
/// end of the child, the name holds a whole copy, of the store before its last batch, as it stood,
/// or of the store as the child found it, as the child made it.
fn one_copy_whole(home: &Path, batches: &[Vec<String>]) -> Result<(), String> {
    let (copy, _) = copy_of(home)?;
    let found = state_of_the_copy(&copy)?;
    let mut memory = MemoryStore::new(StoreId::new(made()));
    for batch in &batches[..WRITTEN_BEFORE - 1] {
        append(&mut memory, batch)?;
    }
    let other = state(&memory)?;
    append(&mut memory, &batches[WRITTEN_BEFORE - 1])?;
    let made_again = state(&memory)?;
    if found != other && found != made_again {
        return Err(format!(
            "after the end of the child, the copy under its name holds {} events and the counts {:?}, which is neither the copy that was there, with {} events, nor the copy of the store, with {} events",
            found.0.len(),
            found.1,
            other.0.len(),
            made_again.0.len()
        ));
    }
    Ok(())
}

/// What a copy before a migration holds, once it is whole: it keeps every rule of the full check,
/// at the version before the migration, and it opens, apart, as a store.
fn state_of_the_copy(copy: &Path) -> Result<(Vec<(Position, String)>, Counts), String> {
    let found = backup::check(copy, Depth::Full)
        .map_err(|error| format!("the copy before the migration is not checked: {error}"))?;
    if !found.problems.is_empty() || found.schema != schema::known() {
        return Err(format!(
            "the copy before the migration is not whole: it states the version {} and the check found {:?}",
            found.schema, found.problems
        ));
    }
    let apart = Home::new("kill-copy").map_err(|error| format!("a home of the kit: {error}"))?;
    std::fs::copy(copy, apart.folder().join(FILE))
        .map_err(|error| format!("the copy before the migration is not read: {error}"))?;
    let copied = opened(apart.folder(), schema::MIGRATIONS)?;
    let found = state(&copied)?;
    copied
        .close()
        .map_err(|error| format!("the copy before the migration does not close: {error}"))?;
    Ok(found)
}

/// The copy before the migration of a round of the opening, under its name, which says the last
/// change of the store in the home, and the name beside it under which the opening writes it
/// first.
fn copy_of(home: &Path) -> Result<(PathBuf, PathBuf), String> {
    let (last, _) = super::reading(&home.join(FILE))
        .and_then(|connection| super::read::last(&connection))
        .map_err(|error| format!("the last change of the store: {error}"))?;
    let copy = super::copy_name(home, schema::known(), last);
    let mut part = copy.as_os_str().to_owned();
    part.push(".part");
    Ok((copy, PathBuf::from(part)))
}

/// Cuts a file to half its length, as a stop inside the write of it leaves it.
fn cut(file: &Path) -> Result<(), String> {
    std::fs::metadata(file)
        .and_then(|metadata| {
            std::fs::OpenOptions::new()
                .write(true)
                .open(file)?
                .set_len(metadata.len() / 2)
        })
        .map_err(|error| {
            format!(
                "{} is not cut, where the child left it: {error}",
                file.display()
            )
        })
}

/// Of a put: the store opens, holds what it held, and knows no reference of the body, which no
/// answer gave; nothing of the put is left beside the places of the bodies, and no file of the
/// body is left under its name, which a stop between the move and the commit leaves; and the body
/// is put again and read back.
fn held_after_a_put(home: &Path, seed: u64, batches: &[Vec<String>]) -> Result<(), String> {
    let (mut store, checked) = opened_again(home, schema::MIGRATIONS)?;
    if !checked {
        return Err(NOT_CHECKED.to_owned());
    }
    let mut memory = MemoryStore::new(Writer::store(&store));
    held_written_before(&store, &mut memory, batches)?;
    let left = parts(&home.join(FOLDER));
    if !left.is_empty() {
        return Err(format!(
            "the opening left what the put wrote beside its place: {left:?}"
        ));
    }
    let body = body_of(seed);
    let reference = reference_of(&body);
    let named = files_of_the_bodies(&home.join(FOLDER));
    if !named.is_empty() {
        return Err(format!(
            "the opening left files of bodies whose rows are not there: {named:?}"
        ));
    }
    match Blobs::get(&store, &reference) {
        Err(BlobError::Unknown) => {}
        other => {
            return Err(format!(
                "the body of a put that no answer gave reads as {other:?}, where it is unknown"
            ));
        }
    }
    let put = store
        .put(clean::passed(&body))
        .map_err(|error| format!("the body is put again: {error}"))?;
    if put != reference || Blobs::get(&store, &reference).ok().as_deref() != Some(&body[..]) {
        return Err("the body put again does not read back as it passed".to_owned());
    }
    again(&mut store, &mut memory, batches, "the put")?;
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))
}

/// Of a claim: the name is held by the run of the claim or by none, and a claim again holds it.
fn held_after_a_claim(home: &Path, seed: u64, batches: &[Vec<String>]) -> Result<(), String> {
    let (mut store, checked) = opened_again(home, schema::MIGRATIONS)?;
    if !checked {
        return Err(NOT_CHECKED.to_owned());
    }
    let mut memory = MemoryStore::new(Writer::store(&store));
    held_written_before(&store, &mut memory, batches)?;
    let (project, name, run) = claimed(seed);
    let holder = store
        .run_named(project, &name)
        .map_err(|error| format!("the holder of the name: {error}"))?;
    if holder.is_some_and(|holder| holder != run) {
        return Err(format!(
            "the name is held by {holder:?}, where the claim that the child made was for {run}"
        ));
    }
    let claim = store
        .claim(project, &name, run)
        .map_err(|error| format!("the claim again: {error}"))?;
    if claim != Claim::Held {
        return Err(format!(
            "the claim again gives {claim:?}, where the run holds the name"
        ));
    }
    again(&mut store, &mut memory, batches, "the claim")?;
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))
}

/// Of a roll-up: each point of a roll-up stands inside its one transaction, before the commit, so
/// the store holds what a store made apart from the same texts holds before the roll-up, its
/// spans of roll-ups among them, and nothing of the roll-up. The roll-up made again gives what
/// the store apart holds after it, and the file then keeps every rule of the schema.
fn held_after_a_roll_up(home: &Path) -> Result<(), String> {
    let (written, roll) = rolled();
    let (mut store, checked) = opened_again(home, schema::MIGRATIONS)?;
    if !checked {
        return Err(NOT_CHECKED.to_owned());
    }
    let apart = Home::new("kill-apart").map_err(|error| format!("a home of the kit: {error}"))?;
    let mut made_apart = opened(apart.folder(), schema::MIGRATIONS)?;
    for batch in written {
        Writer::append(&mut made_apart, batch)
            .map_err(|error| format!("the store apart: {error}"))?;
    }
    let before = spanned(&made_apart)?;
    made_apart
        .roll_up(roll.clone())
        .map_err(|error| format!("the roll-up of the store apart: {error}"))?;
    let after = spanned(&made_apart)?;
    made_apart
        .close()
        .map_err(|error| format!("the store apart does not close: {error}"))?;
    let found = spanned(&store)?;
    if found != before {
        let whole = if found == after {
            ", the roll-up whole, which a stop before its commit cannot leave"
        } else {
            ""
        };
        return Err(format!(
            "the store holds {} events, the counts {:?} and the spans {:?}{whole}, where a stop inside the transaction of the roll-up leaves the store before it, with {} events and the spans {:?}",
            found.0.len(),
            found.1,
            found.2,
            before.0.len(),
            before.2
        ));
    }
    store
        .roll_up(roll)
        .map_err(|error| format!("the roll-up again: {error}"))?;
    let again = spanned(&store)?;
    if again != after {
        return Err(format!(
            "the roll-up made again gives {} events and the spans {:?}, where the store apart holds {} events and the spans {:?} after it",
            again.0.len(),
            again.2,
            after.0.len(),
            after.2
        ));
    }
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))?;
    let rules = backup::check(&home.join(FILE), Depth::Full)
        .map_err(|error| format!("the file after the roll-up is not checked: {error}"))?;
    if !rules.problems.is_empty() {
        return Err(format!(
            "the check of the file after the roll-up found {:?}",
            rules.problems
        ));
    }
    Ok(())
}

/// The store holds what the batches written before the child give, and the store in memory is
/// left after them.
fn held_written_before(
    store: &SqliteStore,
    memory: &mut MemoryStore,
    batches: &[Vec<String>],
) -> Result<(), String> {
    for batch in &batches[..WRITTEN_BEFORE] {
        append(memory, batch)?;
    }
    let (found, expected) = (state(store)?, state(&*memory)?);
    if found != expected {
        return Err(format!(
            "the store holds {} events and the counts {:?}, where the batches written before the child give {} events and the counts {:?}",
            found.0.len(),
            found.1,
            expected.0.len(),
            expected.1
        ));
    }
    Ok(())
}

/// Every event of a store, by position, with its text, and its counts.
fn state<S: Store>(store: &S) -> Result<(Vec<(Position, String)>, Counts), String> {
    let reader = store.reader();
    let mut log = Vec::new();
    let mut after: Option<Position> = None;
    loop {
        let page = reader
            .read(
                &Scope::All,
                after.as_ref(),
                NonZeroUsize::new(256).unwrap_or(NonZeroUsize::MIN),
            )
            .map_err(|error| format!("a read of every event: {error}"))?;
        log.extend(
            page.entries
                .iter()
                .filter_map(|entry| entry.event())
                .map(|stored| (stored.position, stored.text.get().to_owned())),
        );
        after = page.until;
        if !page.more {
            break;
        }
    }
    let counts = reader
        .counts()
        .map_err(|error| format!("the counts: {error}"))?;
    Ok((log, counts))
}

/// What a store holds with the spans of its roll-ups: every event by position with its text, its
/// counts, and each span as the change of its summary and the least change that it covers.
type Spanned = (Vec<(Position, String)>, Counts, Vec<(i64, i64)>);

/// The state of a store on SQLite with the spans of its roll-ups.
fn spanned(store: &SqliteStore) -> Result<Spanned, String> {
    let (log, counts) = state(store)?;
    let spans = store
        .connection
        .prepare("SELECT at, least FROM pruned ORDER BY at")
        .and_then(|mut spans| {
            spans
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        })
        .map_err(|error| format!("the spans of the roll-ups: {error}"))?;
    Ok((log, counts, spans))
}

/// Appends a batch to the store in memory.
fn append(memory: &mut MemoryStore, batch: &[String]) -> Result<(), String> {
    memory
        .append(batch.to_vec())
        .map(|_| ())
        .map_err(|error| format!("the store in memory: {error}"))
}

/// The draw that makes the id of a store of a round.
fn made() -> Draw {
    draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(11),
    )
    .expect("a seeded source never fails")
}

/// Opens the store of a home with a list of migrations.
fn opened(home: &Path, migrations: &'static [Migration]) -> Result<SqliteStore, String> {
    SqliteStore::open_with(
        home,
        made(),
        &Roots::default(),
        super::moving::Pause::none(),
        migrations,
        Care::ALL,
    )
    .map(|opened| opened.store)
    .map_err(|error| format!("the store of {} does not open: {error}", home.display()))
}

/// Opens the store that the child left, and gives it with whether the opening checked it.
fn opened_again(
    home: &Path,
    migrations: &'static [Migration],
) -> Result<(SqliteStore, bool), String> {
    SqliteStore::open_with(
        home,
        made(),
        &Roots::default(),
        super::moving::Pause::none(),
        migrations,
        Care::ALL,
    )
    .map(|opened| (opened.store, opened.checked.is_some()))
    .map_err(|error| format!("the store that the child left does not open: {error}"))
}

/// The migrations of this build and one after them, which a store of an earlier build lacks.
fn with_one_more() -> &'static [Migration] {
    let mut migrations = schema::MIGRATIONS.to_vec();
    migrations.push(Migration {
        version: schema::known() + 1,
        name: "later",
        sql: "CREATE TABLE later (one INTEGER PRIMARY KEY) STRICT;",
        then: None,
    });
    Box::leak(migrations.into_boxed_slice())
}

/// The files under a folder, at any depth, whose names end as a put names what it writes beside
/// its place.
fn parts(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(parts(&path));
        } else if path.to_string_lossy().ends_with(".part") {
            found.push(path);
        }
    }
    found
}

/// The files under a folder, at any depth.
fn files_of_the_bodies(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_of_the_bodies(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// The body that the child of a round of a put puts.
fn body_of(seed: u64) -> Vec<u8> {
    format!("the body of the round {seed} of the kill test").into_bytes()
}

/// The reference of a body, as the store makes it.
fn reference_of(body: &[u8]) -> BodyRef {
    let digest: String = Sha256::digest(body)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    BodyRef::try_from(format!("sha256:{digest}")).expect("a reference of the scheme sha256")
}

/// The claim that the child of a round of a claim makes.
fn claimed(seed: u64) -> (ProjectId, RunName, RunId) {
    let mut runner = runner_of(&format!("the claim of the round {seed} of the kill test"));
    (
        drawn(&mut runner, id(ProjectId::new)),
        drawn(&mut runner, name::<RunName>()),
        drawn(&mut runner, id(RunId::new)),
    )
}

/// What a round of a roll-up writes before its child, in batches of three: the first sixty texts
/// of the sample `ep-7`. With it, the roll-up that the child makes, as the tests of the roll-up
/// make theirs: of the turn that the most of those texts state, every event of the turn but the
/// last two, into a summary that is a text of the turn under an id of its own.
pub(super) fn rolled() -> (Vec<Vec<String>>, RollUp) {
    let texts: Vec<String> = Sample::Ep7
        .read()
        .expect("the sample ep-7 reads")
        .texts
        .into_iter()
        .take(60)
        .collect();
    let values: Vec<Value> = texts
        .iter()
        .map(|text| serde_json::from_str(text).expect("a text of the sample is JSON"))
        .collect();
    let mut stated = BTreeMap::<&str, usize>::new();
    for value in &values {
        if let Some(turn) = value["turn"].as_str() {
            *stated.entry(turn).or_default() += 1;
        }
    }
    let turn = stated
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(turn, _)| turn.to_owned())
        .expect("the sample states a turn");
    let of_turn: Vec<&Value> = values
        .iter()
        .filter(|value| value["turn"].as_str() == Some(turn.as_str()))
        .collect();
    let mut steps: Vec<Uuid> = Vec::new();
    for value in &of_turn[..of_turn.len() - 2] {
        let step =
            serde_json::from_value(value["id"].clone()).expect("a text of the sample has an id");
        if !steps.contains(&step) {
            steps.push(step);
        }
    }
    let mut summary = of_turn[of_turn.len() - 3].clone();
    summary["id"] = Value::String(SUMMARY.to_owned());
    let roll = RollUp {
        turn: turn.parse().expect("a turn of the sample"),
        summary: summary.to_string(),
        steps,
    };
    (texts.chunks(3).map(<[String]>::to_vec).collect(), roll)
}

/// One value of a generator.
fn drawn<T: Debug>(runner: &mut TestRunner, strategy: impl Strategy<Value = T>) -> T {
    strategy
        .new_tree(runner)
        .unwrap_or_else(|why| panic!("a generator gave no value: {why}"))
        .current()
}

/// The text of an event as this build writes it.
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).expect("an event is JSON")
}

/// A text with the string of a field of its envelope set to `value`, a JSON string, and every
/// other byte as it was. The field is the first of its name, which is the envelope's: an event
/// writes its envelope before its data, and its id, its time and its node hold no quote.
fn with(text: &str, field: &str, value: &str) -> String {
    let name = format!("\"{field}\":\"");
    let start = text
        .find(&name)
        .map(|at| at + name.len() - 1)
        .expect("an event writes each field of its envelope as a string");
    let end = text[start + 1..]
        .find('"')
        .map(|at| start + 1 + at + 1)
        .expect("a string ends");
    format!("{}{value}{}", &text[..start], &text[end..])
}

/// The batches of a round, drawn from its seed, in the order in which the child appends them.
///
/// The first two batches hold what every point of an append needs: a start of a run, which claims
/// its name, and new events; an event that replaces the event of its id, which comes first by its
/// earlier time; one that differs from the event of its id in its node and is kept out; and a
/// text that is no event. The batches after them, of one to four texts, hold more of each,
/// enough for the fifth visit of every point, with events of every kind, texts that a reader
/// keeps unread, and texts that came before.
pub fn batches(seed: u64) -> Vec<Vec<String>> {
    const EARLIER: &str = "\"2026-01-01T00:00:00.001Z\"";
    const LATER: &str = "\"2026-01-01T00:00:00.002Z\"";
    let mut runner = runner_of(&format!("the batches of the round {seed} of the kill test"));
    let starts = generators()
        .into_iter()
        .find(|generator| generator.name == "run.started")
        .expect("hive-core has a generator of run.started")
        .data;
    let start = |runner: &mut TestRunner| text_of(&drawn(runner, event_of(starts.clone())));
    let event = |runner: &mut TestRunner| text_of(&drawn(runner, event_of(data())));
    // An event that a twin of an earlier time replaces.
    let replaced = |runner: &mut TestRunner| {
        let text = event(runner);
        (with(&text, "at", LATER), with(&text, "at", EARLIER))
    };
    // An event, and a twin of another node and a later time, which is kept out and differs.
    let differing = |runner: &mut TestRunner| {
        let text = with(&event(runner), "at", EARLIER);
        let node = serde_json::to_string(&drawn(runner, id(NodeId::new))).expect("an id is JSON");
        let twin = with(&with(&text, "at", LATER), "node", &node);
        (text, twin)
    };
    let no_event = ["this text is no event".to_owned(), "[1, 2, 3]".to_owned()];

    let (first_replaced, first_twin) = replaced(&mut runner);
    let (first_differing, first_kept_out) = differing(&mut runner);
    let mut all = vec![
        vec![start(&mut runner), first_replaced, first_differing],
        vec![first_twin, first_kept_out, no_event[0].clone()],
    ];
    let mut early = Vec::new();
    let mut late = vec![no_event[1].clone()];
    for _ in 0..6 {
        early.push(start(&mut runner));
        let (text, twin) = replaced(&mut runner);
        early.push(text);
        late.push(twin);
        let (text, twin) = differing(&mut runner);
        early.push(text);
        late.push(twin);
    }
    for _ in 0..18 {
        early.push(event(&mut runner));
    }
    for _ in 0..3 {
        early.push(drawn(&mut runner, unread_text()).0);
    }
    late.extend(early[..4].iter().cloned());
    let early = drawn(&mut runner, Just(early).prop_shuffle());
    let late = drawn(&mut runner, Just(late).prop_shuffle());
    let mut texts = early.into_iter().chain(late).peekable();
    while texts.peek().is_some() {
        let size = drawn(&mut runner, 1..=4_usize);
        all.push(texts.by_ref().take(size).collect());
    }
    all
}

/// Writes a line on the standard output at once, for the round that reads it.
fn say(line: &str) {
    let mut output = std::io::stdout().lock();
    let _ = writeln!(output, "{line}");
    let _ = output.flush();
}

/// Waits for a message that never comes, so that the child stands still until the system ends it.
fn stand_still() -> ! {
    let (_keep, never) = mpsc::channel::<()>();
    let _ = never.recv();
    unreachable!("a message came on a channel that has none")
}

/// The work of the child of a round, and the store that the child keeps open until the system
/// ends it: the store of an append.
fn work(seed: u64, home: &Path) -> Result<Option<SqliteStore>, String> {
    let point = std::env::var(PARK_AT).ok().and_then(|at| {
        let named = at
            .split_once(':')
            .map_or(at.as_str(), |(point, _)| point)
            .to_owned();
        Point::ALL
            .iter()
            .copied()
            .find(|point| point.name() == named)
    });
    match Work::of(point) {
        Work::Append => {
            let store = opened(home, schema::MIGRATIONS)?;
            appended(seed, store).map(Some)
        }
        Work::Open => {
            let _ = opened(home, with_one_more())?;
            say("ready");
            Ok(None)
        }
        Work::Anew => {
            let _ = opened(home, schema::MIGRATIONS)?;
            say("ready");
            Ok(None)
        }
        Work::Put => {
            let mut store = opened(home, schema::MIGRATIONS)?;
            say("ready");
            store
                .put(clean::passed(&body_of(seed)))
                .map(|_| None)
                .map_err(|error| format!("the put: {error}"))
        }
        Work::Claim => {
            let mut store = opened(home, schema::MIGRATIONS)?;
            say("ready");
            let (project, name, run) = claimed(seed);
            store
                .claim(project, &name, run)
                .map(|_| None)
                .map_err(|error| format!("the claim: {error}"))
        }
        Work::RollUp => {
            let mut store = opened(home, schema::MIGRATIONS)?;
            say("ready");
            store
                .roll_up(rolled().1)
                .map(|_| None)
                .map_err(|error| format!("the roll-up: {error}"))
        }
        Work::Fold => {
            let mut store = opened(home, schema::MIGRATIONS)?;
            say("ready");
            for (n, batch) in batches(seed).into_iter().enumerate().skip(WRITTEN_BEFORE) {
                Writer::append(&mut store, batch)
                    .map_err(|error| format!("the batch {n}: {error}"))?;
                let at = state(&store)?.0.last().map(|(at, _)| *at);
                let page = page_of_rows(n, at.ok_or("the log holds an event")?);
                (store.fold(&page)).map_err(|error| format!("the rows after {n}: {error}"))?;
            }
            Ok(None)
        }
    }
}

/// The rows that the child of a round of a write of rows writes in one call after the batch `n`, whose
/// last event stands at `at`: three groups, each with the row of its run.
fn page_of_rows(n: usize, at: Position) -> Vec<Folded> {
    let first = 3 * u64::try_from(n).unwrap_or_default();
    (first..first + 3)
        .map(|run| Folded {
            group: group(run),
            mark: mark("a build"),
            at,
            rows: vec![run_row(run, 1, 1, true, "a row")],
        })
        .collect()
}

/// Of a write of rows: the log holds every batch up to the one before the rows that were written and
/// not committed, and the rows of each batch before that one are there whole, at a position that the
/// log knows. Nothing of the rows that were not committed is there. Written again, they are.
fn held_after_a_fold(home: &Path, batches: &[Vec<String>], stop: Stop) -> Result<(), String> {
    let Stop::Parked { visit, .. } = stop else {
        return Err("a round of a write of rows parks".to_owned());
    };
    let (mut store, checked) = opened_again(home, schema::MIGRATIONS)?;
    if !checked {
        return Err(NOT_CHECKED.to_owned());
    }
    let mut memory = MemoryStore::new(Writer::store(&store));
    let mut rows = MemoryFolds::default();
    for batch in &batches[..WRITTEN_BEFORE] {
        append(&mut memory, batch)?;
    }
    let last = WRITTEN_BEFORE + usize::try_from(visit).unwrap_or_default() - 1;
    for (n, batch) in batches
        .iter()
        .enumerate()
        .take(last + 1)
        .skip(WRITTEN_BEFORE)
    {
        append(&mut memory, batch)?;
        let at = state(&memory)?.0.last().map(|(at, _)| *at);
        let page = page_of_rows(n, at.ok_or("the log holds an event")?);
        if n < last {
            (rows.fold(&page)).map_err(|error| format!("the rows in memory: {error}"))?;
            continue;
        }
        if state(&store)? != state(&memory)? {
            return Err(format!("the log is not that of the batches up to {last}"));
        }
        rows_are(&store, &rows, "after the end of the child")?;
        (store.fold(&page)).map_err(|error| format!("the rows again: {error}"))?;
        (rows.fold(&page)).map_err(|error| format!("the rows in memory: {error}"))?;
        rows_are(&store, &rows, "once they are written again")?;
    }
    store
        .close()
        .map_err(|error| format!("the store does not close: {error}"))
}

/// Holds the groups and the rows of the runs of a store to those in memory.
fn rows_are(store: &SqliteStore, memory: &MemoryFolds, when: &str) -> Result<(), String> {
    let of = |rows: &dyn FoldedRead| {
        let mut groups = rows
            .folded()
            .map_err(|error| format!("the groups: {error}"))?;
        groups.sort_by_key(|at| at.group);
        let runs = every(rows, &mark("a build"), "runs", Order::NewestFirst, 100);
        Ok::<_, String>((groups, runs))
    };
    let (found, expected) = (of(&store.reader())?, of(memory)?);
    if found != expected {
        return Err(format!(
            "{when}, the store holds {found:?}, and not {expected:?}"
        ));
    }
    Ok(())
}

/// Appends the batches of a round through the writer thread, in waves of one to four jobs in
/// flight, the jobs of every fourth wave handed as synced and those of the others as written, and
/// says each answer. Once every batch is answered it stops the thread and gives the
/// store back open, for the child to keep.
fn appended(seed: u64, mut store: SqliteStore) -> Result<SqliteStore, String> {
    let batches = batches(seed);
    let copy = parked_in_a_copy();
    // Where the child parks in a pass of the checkpointer, each pass says that it began, and
    // waits inside its copy for the next commit: a commit comes during the pass, so SQLite leaves
    // the sync of the file to the checkpointer. Each wave waits until a pass began, so that each
    // wave after the first gives the commit that one pass waits for, and the child parks before
    // its waves end, however the system runs the threads.
    let (began, passes) = mpsc::channel();
    let in_a_pass = copy.filter(|point| *point != Point::WriterCopied).map(|_| {
        unsynced::layer::register();
        store.checkpoints.through(unsynced::layer::NAME);
        let syncs = store.syncs();
        unsynced::layer::in_a_pass(move |synced| {
            if synced == unsynced::layer::Held::Journal {
                let next = syncs.committed() + 1;
                let _ = began.send(());
                syncs.reached(next, ROUND_WAIT);
            }
        })
    });
    if let Some(point) = copy {
        // The journal is copied after a few groups: by the writer alone where the child parks in
        // its copy, as where no checkpointer runs, and by the checkpointer alone otherwise.
        if point == Point::WriterCopied {
            store.checkpoints.alone();
        }
        store.checkpoints.bound(match point {
            Point::WriterCopied => Bounds {
                after: u32::MAX,
                most: 16,
            },
            _ => Bounds {
                after: 2,
                most: u32::MAX,
            },
        });
    }
    let queue = NonZeroUsize::new(8).unwrap_or(NonZeroUsize::MIN);
    let (log, running) =
        Log::start(store, queue).map_err(|error| format!("the writer thread: {error}"))?;
    say("ready");
    let (answers, answered) = mpsc::channel();
    let mut batches = batches.into_iter().enumerate().peekable();
    let mut wave = 0;
    while batches.peek().is_some() {
        let size = 1 + usize::try_from((seed + wave) % 4).unwrap_or_default();
        let durable = match wave % 4 {
            3 => Durability::Synced,
            _ => Durability::Written,
        };
        wave += 1;
        let jobs: Vec<(usize, Vec<String>)> = batches.by_ref().take(size).collect();
        let count = jobs.len();
        for (n, batch) in jobs {
            let answers = answers.clone();
            log.run_as(
                durable,
                move |store: &mut SqliteStore| Writer::append(store, batch),
                move |appended| {
                    let _ =
                        answers.send((n, appended.map(|_| ()).map_err(|error| error.to_string())));
                },
            )
            .map_err(|refused| format!("the writer thread refused the batch {n}: {refused:?}"))?;
        }
        for _ in 0..count {
            let (n, appended) = answered
                .recv_timeout(ROUND_WAIT)
                .map_err(|_| format!("no answer came within {ROUND_WAIT:?}"))?;
            appended.map_err(|error| format!("the batch {n}: {error}"))?;
            say(&format!("answered {n}"));
        }
        if in_a_pass.is_some() {
            passes
                .recv_timeout(ROUND_WAIT)
                .map_err(|_| format!("no pass of the checkpointer began within {ROUND_WAIT:?}"))?;
        }
    }
    if in_a_pass.is_some() {
        // The pass parks once a commit comes during it, which the waves after the first gave.
        stand_still();
    }
    running
        .stop()
        .map_err(|error| format!("the writer thread: {error}"))
}

/// The point of a copy of the journal at which this child parks, where it parks at one.
fn parked_in_a_copy() -> Option<Point> {
    let at = std::env::var(PARK_AT).ok()?;
    Point::COPY
        .iter()
        .copied()
        .find(|point| at.starts_with(&format!("{}:", point.name())))
}

/// One parked round for each point of a copy of the journal beside appends, at its third visit,
/// with bounds of the journal that the batches of a round pass many times: a process ended after a
/// pass of the checkpointer copied a part of the journal and left the file unsynced, after the
/// checkpointer synced the file, or after the writer's own copy, loses nothing that was answered.
/// Each pass of the checkpointer waits inside its copy for the next commit, so that a commit
/// overtakes it, as a stream overtakes a pass.
#[test]
fn a_process_ended_at_any_point_of_a_copy_of_the_journal_loses_nothing_that_was_answered() {
    for (at, point) in Point::COPY.iter().enumerate() {
        let stop = Stop::Parked {
            point: *point,
            visit: 3,
        };
        if let Err(why) = round(300 + u64::try_from(at).unwrap_or_default(), stop) {
            panic!("the round of {stop:?}: {why}");
        }
    }
}

/// One parked round for each point of an append, at its third visit, so that the groups before it
/// were answered, and the end falls in an append that follows others.
#[test]
fn a_process_ended_at_any_point_of_an_append_loses_nothing_that_was_answered() {
    for (at, point) in Point::APPEND.iter().enumerate() {
        let stop = Stop::Parked {
            point: *point,
            visit: 3,
        };
        if let Err(why) = round(at as u64, stop) {
            panic!("the round of {stop:?}: {why}");
        }
    }
}

/// One parked round for each point of the opening of a store that lacks a migration, of a put, of
/// a claim, of a roll-up and of the new file of a damaged store.
#[test]
fn a_process_ended_at_any_point_of_an_opening_a_put_or_a_roll_up_leaves_a_store_that_opens() {
    let points = [
        Point::CopyWritten,
        Point::Copied,
        Point::Migrated,
        Point::Reread,
        Point::BodyWritten,
        Point::BodyMoved,
        Point::ClaimWritten,
        Point::SummaryWritten,
        Point::StepsRemoved,
        Point::AnewLooked,
        Point::AnewSeen,
        Point::AnewAgain,
        Point::AnewBegun,
        Point::AnewWritten,
        Point::AnewNamed,
        Point::AnewKept,
        Point::AnewMoved,
    ];
    for (at, point) in points.iter().enumerate() {
        let stop = Stop::Parked {
            point: *point,
            visit: 1,
        };
        if let Err(why) = round(100 + at as u64, stop) {
            panic!("the round of {stop:?}: {why}");
        }
    }
}

/// A process ended before the commit of a page of rows, at its first and at its third page, leaves the
/// rows of the pages before it whole, nothing of that page, and the whole log: the rows are behind
/// the log and never ahead of it.
#[test]
fn a_process_ended_before_a_page_of_rows_is_kept_leaves_the_rows_behind_the_log() {
    for visit in [1, 3] {
        let stop = Stop::Parked {
            point: Point::RowsWritten,
            visit,
        };
        if let Err(why) = round(400 + visit, stop) {
            panic!("the round of {stop:?}: {why}");
        }
    }
}

/// One parked round for each point of the copy before a migration, and the point after it, where
/// a copy of another state stands under the name of the copy: the name holds one of them whole
/// after the end of the child, and the copy of the state of the store after the opening.
#[test]
fn a_process_ended_inside_a_copy_over_a_copy_of_another_state_leaves_one_of_them_whole() {
    let points = [Point::CopyWritten, Point::Copied, Point::Migrated];
    for (at, point) in points.iter().enumerate() {
        let stop = Stop::Parked {
            point: *point,
            visit: 1,
        };
        if let Err(why) = round_with(200 + at as u64, stop, Before::OtherState) {
            panic!("the round of {stop:?} over a copy of another state: {why}");
        }
    }
}

/// A thousand rounds: a third of them loose, ended after up to sixteen answers, and the others
/// parked at the first to the fifth visit of each point of an append.
#[test]
#[ignore = "every night: a thousand rounds, parked and loose"]
fn a_thousand_rounds_of_ending_the_writer() {
    for seed in 0..1000 {
        let stop = match seed % 3 {
            0 => Stop::Loose {
                answered: seed % 17,
            },
            _ => Stop::Parked {
                point: Point::APPEND
                    [usize::try_from(seed).unwrap_or_default() % Point::APPEND.len()],
                visit: 1 + seed % 5,
            },
        };
        if let Err(why) = round(seed, stop) {
            panic!("the round {seed}, {stop:?}: {why}");
        }
    }
}

/// The batches of a round visit every point of an append five times at the least: the store in
/// memory, given them, counts the replacements, the differences, the texts kept out and refused
/// that those points need, and the starts of runs are there.
#[test]
fn the_batches_of_a_round_visit_every_point_of_an_append_five_times() {
    for seed in [0, 1, 2, 999] {
        let batches = batches(seed);
        let mut memory = MemoryStore::new(StoreId::new(made()));
        for batch in &batches {
            append(&mut memory, batch).expect("the store in memory appends");
        }
        let counts = memory
            .reader()
            .counts()
            .expect("the store in memory counts");
        let starts = batches
            .iter()
            .flatten()
            .filter(|text| text.contains(r#""kind":"run.started""#))
            .count();
        assert!(
            counts.replaced >= 5
                && counts.differing >= 5
                && counts.kept_out >= 5
                && counts.refused >= 2
                && counts.unread >= 1
                && starts >= 5
                && batches.len() >= 20,
            "the batches of the round {seed} give {counts:?}, {starts} starts of runs and {} batches",
            batches.len()
        );
    }
}

/// The child of a round. Run without the variable of a round, it does nothing.
#[test]
#[ignore = "the child of the kill test, which a round starts"]
fn child() {
    let Some(round) = std::env::var_os(ROUND) else {
        return;
    };
    let round = round.to_string_lossy().into_owned();
    let Some((seed, home)) = round
        .split_once(':')
        .and_then(|(seed, home)| Some((seed.parse::<u64>().ok()?, PathBuf::from(home))))
    else {
        panic!("{ROUND} is {round}, where it is <seed>:<home>");
    };
    // The child ends with its input, as a program of the kit does: the round holds the input, so
    // a round that stops without ending its child, or a runner of the tests that stops the round,
    // leaves no child that stands still.
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        std::process::exit(LEASHED);
    });
    // The store of an append stays open until the system ends the child: a child of a loose round
    // that answered every batch before the round opened the store beside it still holds the lock
    // of the writer, so that opening is refused while the child lives, as it is in an append.
    let _kept = match work(seed, &home) {
        Ok(kept) => kept,
        Err(why) => panic!("the child of the round {seed}: {why}"),
    };
    say("done");
    stand_still();
}
