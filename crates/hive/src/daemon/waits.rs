//! The sessions that wait for their folder, and what came of each meanwhile ([`Waits`]).
//!
//! The project of a session is that of the folder in which it starts, and its run keeps it for good. Where the disk
//! gives no answer for that folder, as on a drive that is away, nobody knows the project yet (`picture.rs`). Such a
//! session is not filed by a guess, and whoever writes the log does not wait for the disk. What comes of the session is
//! kept here as it came, and goes to the log once the folder answers. Nobody but that session waits.
//!
//! **A file for each session.** `<home>/spool/<harness>/waits/<session>.log` holds the inputs of one session, each as
//! two frames of the spool that one write puts there (`spool.rs`, The appended file): what is said of the input
//! ([`Said`]), and the input itself with what its shim said of it. No pass of the drain and no build without this
//! module takes anything from that folder, and no byte in it counts for the bound of the spool. So a session that waits
//! takes no room of the others. A write that was cut, as on a full disk or by a kill, leaves bytes behind the last whole
//! input. They are taken away before the next one is written, so that nothing reads with them as an input that nobody sent.
//!
//! **What lies here lies as it came,** with every value in it that the sanitizer would hide in the log, and with bodies that
//! no other file holds, for as long as the folder gives no answer. So each folder and file is for the user alone, as those
//! of the spool are, and goes with the last input of its session. What a write that failed left goes at once where it can,
//! and at the next start otherwise ([`Waits::open`]).
//!
//! **Nothing is taken twice.** An input that came once more, as from its shim that got no answer in time, is kept once,
//! by its stamp. One that went to the log is known by its stamp for as long as its file stands and reads ([`Waits::stamps`],
//! `taken.rs`), so a daemon that ends in the middle hands all of the file at its next start, and what it hands once more
//! writes nothing.
//!
//! **In the order of the stamps.** An input that waited in the spool comes later than those after it, and goes to the log
//! before them.
//!
//! **A bound, and what goes past it is counted.** One session keeps [`BOUNDS`] at most, and all of them together too.
//! An input that has no room is lost, and how many were is kept beside the file ([`Loss`]), so that the person is told, also
//! after a start of the daemon and where nothing of the session had room. An input counts as often as it came without room,
//! as from its shim and then from the drain, also where it has room later. So no more were lost than that.
//!
//! **A file that somebody removed** while the daemon runs held inputs that are lost, and they count as such. Whoever asks next
//! for a sync hears of it, once, whoever met it first ([`Waits::sync`]). So he brings again what he still has. That is kept
//! then, and counts on. What is no file, as a folder in its place, does not read now, and nothing is lost by it.
//!
//! **Where the disk answers, a wait has an end.** It may say that nothing is where the way to the folder leads
//! (`Why::leads_to_nothing` in `picture/asked.rs`). The drive is out then, or it is gone for good. Such a session waits for a
//! day from the time of its oldest input, or until its inputs pass the bound ([`Waits::is_over`]), and is filed without a
//! project then. Where all of them together pass their bound, the wait of each such session is over, also of one that holds
//! little: it is filed as it would be without this module. None of its inputs is lost for want of room
//! ([`Waits::keep_past_the_bound`]). So it is with one whose oldest input is more than a minute from now, as of a clock that
//! was ahead. One whose folder gives no answer waits until it does.
//!
//! **A file that does not read now,** as one that another program holds, holds its session: what comes of it stays with
//! whoever brought it, so that nothing goes to the log before what lies there, until the file reads
//! ([`Waits::reads_again`]). Where a folder of these files does not list, nobody knows which sessions wait there: the person
//! is told, and it is listed again.
//!
//! **What a later build wrote** and this one does not read stays, and holds nobody: a kind of input, or an input with a
//! decision of a later form. A later build hands it to the log. That is so of an input in the two frames of this build alone. Any
//! other form is taken for what a write left. The person is told how much of it lies there. What stands behind the last input is
//! cut off at the start, and a file that holds nothing else goes then.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};

use hive_core::event::workspace::Folder;
use hive_core::event::{Event, ReadEvent};
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_store::contract::StoreError;
use serde::{Deserialize, Serialize};

use super::home::{append_own, cut_own, make_own_folder, open_own, read_own, write_own};
use super::spool::{Note, SPOOL, frame_at, next_mark, noted, plain};
use super::stamp::{SEED_BYTES, Stamp};

/// The folder of the sessions that wait, in the folder of their harness.
const FOLDER: &str = "waits";

/// The ending of the file of a session.
const INPUTS: &str = "log";

/// The ending of the file of what a session lost ([`Loss`]).
const LOST: &str = "lost";

/// The ending behind that of a file that is written beside its place.
const BESIDE: &str = "new";

/// The most bytes of that file: a folder has 131,072 at most, and JSON writes one of them in six.
const LOSS_MOST: usize = 1024 * 1024;

/// The most that is read of a file of inputs. What is written has a bound, and what was written reads.
const READ_MOST: usize = isize::MAX as usize;

/// How long a session waits, in milliseconds, for a folder of which the disk says that nothing is there: a day.
const LONGEST: u64 = 24 * 60 * 60 * 1000;

/// How far after now the time of an input may be, in milliseconds: the shim that gave it and the daemon ask the same clock one
/// after the other.
const AHEAD: u64 = 60 * 1000;

/// How much is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// The most bytes of one session.
    pub of_one: u64,
    /// The most bytes of all of them.
    pub of_all: u64,
}

/// The bounds of the daemon: a long day of a session is some 20 MiB.
pub const BOUNDS: Bounds = Bounds {
    of_one: 64 * 1024 * 1024,
    of_all: 256 * 1024 * 1024,
};

impl Bounds {
    /// Whether they hold `of_one` bytes of one session beside `of_others` of the others.
    fn hold(self, of_one: u64, of_others: u64) -> bool {
        of_one <= self.of_one && of_others + of_one <= self.of_all
    }
}

/// What an input is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A hook of the harness.
    Hook,
    /// What the harness gives its status line.
    StatusLine,
    /// A body of telemetry of this content type. Of its events those of the session alone wait here.
    Telemetry(String),
}

/// What is said of an input that waits, beside what its shim said of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Said {
    /// What it is.
    pub kind: Kind,
    /// The folder that the input named, or that for which its session waited where it named none.
    pub folder: String,
    /// Whether the key of the hooks admitted it, and not the token.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub by_key: bool,
    /// The texts of the events of what was decided on it when it came.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decided: Vec<String>,
}

impl Said {
    /// The events of what was decided on the input when it came.
    ///
    /// # Errors
    ///
    /// Where one does not read as an event of this build. No input that [`Waits`] gives has such a one.
    pub fn events(&self) -> Result<Vec<Event>, StoreError> {
        let read = |text: &String| match text.parse() {
            Ok(ReadEvent::Read(event)) => Ok(*event),
            _ => Err(StoreError::new(format!("a decision does not read: {text}"))),
        };
        self.decided.iter().map(read).collect()
    }
}

/// One input of a session that waits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Input {
    /// Its stamp.
    pub stamp: Stamp,
    /// What is said of it.
    pub said: Said,
    /// What its shim said of it.
    pub note: Note,
    /// The input as it came.
    pub body: Vec<u8>,
}

/// What became of an input that was to wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kept {
    /// It waits, also where it did so before.
    Waits,
    /// There was no room for it, and it is lost.
    Lost,
}

/// A session that waits, for whoever tells the person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Waiting {
    /// The session.
    pub session: SessionId,
    /// The name of its harness.
    pub harness: String,
    /// The folder for which it waits: that of its oldest input, which opens its run, or of the first that was lost where none
    /// is kept.
    pub folder: Folder,
    /// The time of that input.
    pub since: Timestamp,
    /// How many inputs of it wait.
    pub inputs: usize,
    /// How many had no room.
    pub lost: u64,
}

/// What a session lost, with the folder and the time of the first input that it lost: where nothing of it had room, nothing
/// else says that it waits.
#[derive(Clone, Serialize, Deserialize)]
struct Loss {
    lost: u64,
    folder: Folder,
    since: Timestamp,
}

/// An input by its stamp, in the order of time.
type Key = (Timestamp, [u8; SEED_BYTES]);

fn key_of(stamp: &Stamp) -> Key {
    (stamp.at, stamp.seed)
}

/// A session, which waits where anything of it was kept or lost.
struct Waiter {
    harness: String,
    file: PathBuf,
    /// The end of the last whole input in its file, behind which the next one goes.
    end: u64,
    /// Where the inputs that did not go to the log yet stand in the file.
    left: BTreeMap<Key, (u64, u64)>,
    /// Those that went.
    went: BTreeSet<Key>,
    /// Where the inputs stand that this build does not read, which a later one wrote.
    later: Vec<Range<usize>>,
    /// The oldest input that the file holds, and its folder.
    oldest: Option<(Key, Folder)>,
    loss: Option<Loss>,
    /// Whether the disk may not hold all of the file.
    is_new: bool,
}

/// A session whose file does not read now.
struct Unread {
    harness: String,
    /// What the person is told of it.
    line: String,
}

/// The sessions that wait.
pub struct Waits {
    home: PathBuf,
    bounds: Bounds,
    of: BTreeMap<SessionId, Waiter>,
    unread: BTreeMap<SessionId, Unread>,
    /// What the person is told of each folder that does not list now.
    unlisted: Vec<String>,
    /// The files that somebody removed with what they held, of which no sync said so yet.
    gone: Vec<PathBuf>,
    /// The sessions of whose files the person was told that they hold bytes of no input.
    told: BTreeSet<SessionId>,
}

impl Waits {
    /// The sessions that wait in `home` from before, as [`Waits::read`] gives them, for the daemon of the home. What no session
    /// needs is taken away: a copy that a write left beside its place, the part of an input behind the last whole one, and a file
    /// that holds no input and no count at all. Each may hold a part of an input as it came.
    pub fn open(home: &Path, bounds: Bounds) -> (Self, Vec<String>) {
        let (waits, mut lines) = Self::read(home, bounds);
        for (harness, file) in found_in(home).0 {
            let is_beside = file.extension().is_some_and(|ending| ending == BESIDE);
            let of = if is_beside {
                file.with_extension("")
            } else {
                file.clone()
            };
            let Some(session) = session_of(&of) else {
                continue;
            };
            let cleaned = if is_beside {
                removed(&file).map(|()| None)
            } else {
                waits.cleans((&harness, session), &file)
            };
            match cleaned {
                Ok(line) => lines.extend(line),
                Err(error) => lines.push(format!(
                    "{} may hold a part of an input as it came, and does not go now: {error}",
                    file.display()
                )),
            }
        }
        (waits, lines)
    }

    /// Takes from the disk what no build needs of `file`, one of the two of a session. It gives a line where a file goes that
    /// holds something.
    fn cleans(
        &self,
        (harness, session): (&str, SessionId),
        file: &Path,
    ) -> io::Result<Option<String>> {
        if self.unread.contains_key(&session) {
            return Ok(None);
        }
        let end = match self.of.get(&session) {
            Some(waiter) => waiter.end,
            None => {
                let (there, passed) = earlier(harness, file.with_extension(INPUTS))?;
                if there.later.is_empty() {
                    removed(file)?;
                    let line = format!("{} held no input at all, and is removed", file.display());
                    return Ok((passed > 0).then_some(line));
                }
                there.end
            }
        };
        let is_of_inputs = file.extension().is_some_and(|ending| ending == INPUTS);
        if is_of_inputs && fs::symlink_metadata(file)?.len() > end {
            cut_own(file, end)?;
        }
        Ok(None)
    }

    /// The sessions that wait in `home`, with a line for each file that does not read whole and each folder that does not list.
    /// Each file is read from its start to its end. For as much as [`BOUNDS`] let them hold, that takes some three seconds.
    /// Nothing is written, so whoever has no daemon asks it beside one that runs.
    pub fn read(home: &Path, bounds: Bounds) -> (Self, Vec<String>) {
        let mut waits = Self {
            home: home.to_owned(),
            bounds,
            of: BTreeMap::new(),
            unread: BTreeMap::new(),
            unlisted: Vec::new(),
            gone: Vec::new(),
            told: BTreeSet::new(),
        };
        waits.lists();
        let mut lines = waits.reads_again();
        lines.extend(waits.unlisted.iter().cloned());
        lines.extend(waits.unread.values().map(|unread| unread.line.clone()));
        (waits, lines)
    }

    /// Finds the sessions that have a file and are not known yet. Their files are to be read.
    fn lists(&mut self) {
        let (files, unlisted) = found_in(&self.home);
        self.unlisted = unlisted;
        for (harness, file) in files {
            if let Some(session) = session_of(&file)
                && !self.of.contains_key(&session)
            {
                let line = String::new();
                self.unread.insert(session, Unread { harness, line });
            }
        }
    }

    /// Reads each file again that did not read before, with a line for each that reads now and holds bytes of no input. That is said
    /// once of a file.
    pub fn reads_again(&mut self) -> Vec<String> {
        if !self.unlisted.is_empty() {
            self.lists();
        }
        let mut lines = Vec::new();
        for (session, unread) in std::mem::take(&mut self.unread) {
            let file = self.file_of(&unread.harness, session);
            match earlier(&unread.harness, file.clone()) {
                Ok((waiter, passed)) => {
                    if passed > 0 && self.told.insert(session) {
                        lines.push(format!(
                            "{passed} bytes of {} hold no input that this build reads, and are passed over",
                            file.display()
                        ));
                    }
                    self.puts(session, waiter);
                }
                Err(error) => {
                    let line = format!(
                        "the inputs of a session that waits for its folder do not read now, {}: {error}",
                        file.display()
                    );
                    self.unread.insert(session, Unread { line, ..unread });
                }
            }
        }
        lines
    }

    fn file_of(&self, harness: &str, session: SessionId) -> PathBuf {
        let folder = self.home.join(SPOOL).join(harness).join(FOLDER);
        folder.join(format!("{session}.{INPUTS}"))
    }

    /// The session waits from now on where `waiter` has anything for which it does.
    fn puts(&mut self, session: SessionId, waiter: Waiter) {
        if waiter.waits_for().is_some() {
            self.of.insert(session, waiter);
        }
    }

    /// Whether the session waits, for its folder or for its file to read.
    pub fn holds(&self, session: SessionId) -> bool {
        self.of.contains_key(&session) || self.unread.contains_key(&session)
    }

    /// Whether the file of each session that waits reads, so that [`Waits::waiting`] names them all.
    pub fn are_known(&self) -> bool {
        self.unread.is_empty() && self.unlisted.is_empty()
    }

    /// The folder for which the session waits, as its oldest input named it, where it waits. Where its file does not read,
    /// nobody knows the folder and nothing more of the session can be kept: the text is empty.
    pub fn folder_of(&self, session: SessionId) -> Option<String> {
        if self.unread.contains_key(&session) {
            return Some(String::new());
        }
        let (folder, _) = self.of.get(&session)?.waits_for()?;
        Some(folder.as_str().to_owned())
    }

    /// Whether the session waited for a day, from the time of its oldest input, or the bound is passed, of its own inputs or of
    /// those of all. A start of the daemon changes nothing in that. A time after now is of a clock that was ahead, and tells
    /// nothing of how long it waited.
    pub fn is_over(&self, session: SessionId, now: Timestamp) -> bool {
        self.of.get(&session).is_some_and(|waiter| {
            let is_long = |(_, since): (_, Timestamp)| match now.since(since) {
                Some(gone) => gone.as_millis() >= LONGEST,
                None => since
                    .since(now)
                    .is_some_and(|ahead| ahead.as_millis() > AHEAD),
            };
            waiter.waits_for().is_some_and(is_long)
                || !self.bounds.hold(waiter.end, self.of_others(session))
        })
    }

    /// How many bytes the files of the other sessions hold.
    fn of_others(&self, session: SessionId) -> u64 {
        let others = self.of.iter().filter(|(one, _)| **one != session);
        others.map(|(_, waiter)| waiter.end).sum()
    }

    /// How many inputs of the session had no room.
    pub fn lost(&self, session: SessionId) -> u64 {
        self.of.get(&session).map_or(0, Waiter::lost)
    }

    /// Keeps `input` of a session of `harness` until its folder answers.
    ///
    /// # Errors
    ///
    /// Where it could not be written, or what is kept of the session does not read. It is neither kept nor lost then, and
    /// whoever brought it brings it again.
    pub fn keep(&mut self, of: (&str, SessionId), input: &Input) -> io::Result<Kept> {
        self.keep_within(of, input, self.bounds)
    }

    /// The same for a session whose wait has an end. What passes the bound is kept, and the wait is over by it.
    ///
    /// # Errors
    ///
    /// As [`Waits::keep`].
    pub fn keep_past_the_bound(
        &mut self,
        of: (&str, SessionId),
        input: &Input,
    ) -> io::Result<Kept> {
        let none = Bounds {
            of_one: u64::MAX,
            of_all: u64::MAX,
        };
        self.keep_within(of, input, none)
    }

    fn keep_within(
        &mut self,
        (harness, session): (&str, SessionId),
        input: &Input,
        bounds: Bounds,
    ) -> io::Result<Kept> {
        if !plain(harness) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{harness:?} names no harness of the spool"),
            ));
        }
        let of_others = self.of_others(session);
        let mut waiter = match self.of.remove(&session) {
            Some(waiter) => waiter,
            None => earlier(harness, self.file_of(harness, session))?.0,
        };
        self.unread.remove(&session);
        let kept = waiter.keeps(input, bounds, of_others, &mut self.gone);
        self.puts(session, waiter);
        kept
    }

    /// The oldest inputs of the session that did not go to the log yet, `most` of them and `bytes` bytes of them at most,
    /// but one at least where any is left. Where somebody removed the file none is, and they count as lost.
    ///
    /// # Errors
    ///
    /// Where the file does not read now, or does not hold what was written.
    pub fn next(&mut self, session: SessionId, most: usize, bytes: u64) -> io::Result<Vec<Input>> {
        let waiter = self.of.get_mut(&session);
        let Some(waiter) = waiter.filter(|waiter| !waiter.left.is_empty()) else {
            return Ok(Vec::new());
        };
        let Some(mut file) = waiter.opens()? else {
            waiter.is_gone(&mut self.gone)?;
            return Ok(Vec::new());
        };
        let (mut inputs, mut read) = (Vec::new(), 0);
        for &(at, length) in waiter.left.values().take(most) {
            read += length;
            if read > bytes && !inputs.is_empty() {
                break;
            }
            file.seek(SeekFrom::Start(at))?;
            let mut frames = Vec::new();
            (&mut file).take(length).read_to_end(&mut frames)?;
            let input = input_at(&frames).and_then(|(_, input)| input);
            let input = input.ok_or_else(|| {
                let place = waiter.file.display();
                io::Error::other(format!("{place} holds no input at {at} any more"))
            })?;
            inputs.push(input);
        }
        Ok(inputs)
    }

    /// Lets go of the inputs of the session with these stamps, which went to the log. With the last one the session waits
    /// no more, and gives how many of its inputs were lost.
    ///
    /// # Errors
    ///
    /// Where the file of a session that waits no more could not be removed. It waits on, with nothing left, and is let go
    /// when this is asked again. What a later build wrote there stays.
    pub fn went(&mut self, session: SessionId, stamps: &[Stamp]) -> io::Result<Option<u64>> {
        let Some(waiter) = self.of.get_mut(&session) else {
            return Ok(None);
        };
        for key in stamps.iter().map(key_of) {
            if waiter.left.remove(&key).is_some() {
                waiter.went.insert(key);
            }
        }
        if !waiter.left.is_empty() {
            return Ok(None);
        }
        waiter.leaves()?;
        let lost = waiter.lost();
        self.of.remove(&session);
        Ok(Some(lost))
    }

    /// Has the disk hold what was kept since the last time, for whoever removes the place where it stood before.
    ///
    /// # Errors
    ///
    /// Where the system does not say that it does, for the first of them: the others are held all the same. And where somebody
    /// removed a file with what it held since the last time. That is said once, also where another call found it, and what the
    /// file held counts as lost, also where it comes again.
    pub fn sync(&mut self) -> io::Result<()> {
        let mut synced = Ok(());
        for waiter in self.of.values_mut().filter(|waiter| waiter.is_new) {
            synced = synced.and(waiter.syncs(&mut self.gone));
        }
        let gone = std::mem::take(&mut self.gone);
        synced.and(gone.first().map_or(Ok(()), |file| {
            let gone = format!("{} is gone, with what it held", file.display());
            Err(io::Error::new(io::ErrorKind::NotFound, gone))
        }))
    }

    /// The stamps of the inputs that stand in the files, those among them that went to the log. Those of a file that does not
    /// read now are not among them. So whoever forgets the stamps that are not here asks [`Waits::are_known`] first.
    pub fn stamps(&self) -> impl Iterator<Item = Stamp> + '_ {
        let keys = (self.of.values()).flat_map(|waiter| waiter.left.keys().chain(&waiter.went));
        keys.map(|&(at, seed)| Stamp { at, seed })
    }

    /// The sessions that wait, the one that waits longest first.
    pub fn waiting(&self) -> Vec<Waiting> {
        let waiting = self.of.iter().filter_map(|(session, waiter)| {
            let (folder, since) = waiter.waits_for()?;
            Some(Waiting {
                session: *session,
                harness: waiter.harness.clone(),
                folder: folder.clone(),
                since,
                inputs: waiter.left.len(),
                lost: waiter.lost(),
            })
        });
        let mut waiting: Vec<_> = waiting.collect();
        waiting.sort_by_key(|waiting| (waiting.since, waiting.session));
        waiting
    }
}

impl Waiter {
    /// The folder for which it waits and since when, where it waits for any.
    fn waits_for(&self) -> Option<(&Folder, Timestamp)> {
        let oldest = self.oldest.as_ref().map(|((at, _), folder)| (folder, *at));
        oldest.or_else(|| self.loss.as_ref().map(|loss| (&loss.folder, loss.since)))
    }

    fn lost(&self) -> u64 {
        self.loss.as_ref().map_or(0, |loss| loss.lost)
    }

    /// The file, or `None` where somebody removed it. One that is shorter than what was written is another.
    fn opens(&self) -> io::Result<Option<fs::File>> {
        let Some(file) = there(open_own(&self.file))? else {
            return Ok(None);
        };
        let is_whole = length_of(&file, &self.file)? >= self.end;
        Ok(is_whole.then_some(file))
    }

    /// Has the disk hold the file.
    fn syncs(&mut self, gone: &mut Vec<PathBuf>) -> io::Result<()> {
        let Some(file) = self.opens()? else {
            return self.is_gone(gone);
        };
        file.sync_all()?;
        self.is_new = false;
        Ok(())
    }

    /// The file is not there. What it held and did not go to the log counts as lost, and the next sync tells it by `gone`. Where it
    /// held no such input, as one that the daemon itself removed, there is nothing to tell.
    fn is_gone(&mut self, gone: &mut Vec<PathBuf>) -> io::Result<()> {
        let held = self.left.len() as u64;
        if let Some(((since, _), folder)) = self.oldest.clone().filter(|_| held > 0) {
            self.loses(held, &folder, since)?;
            self.left.clear();
            gone.push(self.file.clone());
        }
        self.end = 0;
        self.went.clear();
        self.later.clear();
        Ok(())
    }

    /// As [`Waits::keep`], where the files of the other sessions hold `of_others` bytes.
    fn keeps(
        &mut self,
        input: &Input,
        bounds: Bounds,
        of_others: u64,
        gone: &mut Vec<PathBuf>,
    ) -> io::Result<Kept> {
        let key = key_of(&input.stamp);
        if self.left.contains_key(&key) {
            return Ok(Kept::Waits);
        }
        let frames = frames_of(input)?;
        let length = frames.len() as u64;
        let folder = folder_of(&input.said)?;
        if !bounds.hold(self.end + length, of_others) {
            self.loses(1, &folder, input.stamp.at)?;
            return Ok(Kept::Lost);
        }
        let mut file = in_its_folder(&self.file, append_own)?;
        let there = length_of(&file, &self.file)?;
        if there < self.end {
            self.is_gone(gone)?;
        }
        if there > self.end {
            cut_own(&self.file, self.end)?;
        }
        if let Err(error) = appended(&mut file, &frames) {
            drop(file);
            // Nothing more may come of the session, so what was written goes now. Where it does not, the next start takes it.
            let _ = if self.end == 0 {
                removed(&self.file)
            } else {
                cut_own(&self.file, self.end)
            };
            return Err(error);
        }
        self.is_new = true;
        if self.left.is_empty() && self.went.is_empty() {
            // The file holds none of those from before, so none of them opens the run.
            self.oldest = None;
        }
        self.left.insert(key, (self.end, length));
        self.end += length;
        self.names(key, folder);
        Ok(Kept::Waits)
    }

    /// Takes what this build wrote for the session from the disk. It may be asked again.
    fn leaves(&mut self) -> io::Result<()> {
        let count = self.file.with_extension(LOST);
        removed(&beside(&self.file))?;
        removed(&beside(&count))?;
        if self.later.is_empty() {
            removed(&self.file)?;
            self.end = 0;
            self.went.clear();
        } else {
            self.leaves_the_later()?;
        }
        // The count goes last: a daemon that ends before says it once more, and not never.
        removed(&count)
    }

    /// Takes everything from the file but what a later build wrote.
    fn leaves_the_later(&mut self) -> io::Result<()> {
        let Some(whole) = there(read_own(&self.file, READ_MOST))? else {
            return Ok(());
        };
        let later = self.later.iter().filter_map(|at| whole.get(at.clone()));
        let later: Vec<_> = later.collect();
        let text = later.concat();
        let written = write_own(&self.file, &text);
        // It has its place also where the disk only does not say that it holds the move.
        let is_there = || {
            let now = there(read_own(&self.file, READ_MOST));
            now.is_ok_and(|now| now.as_deref() == Some(&text[..]))
        };
        if written.is_ok() || is_there() {
            let mut end = 0;
            let now = later.iter().map(|one| {
                let at = end..end + one.len();
                end = at.end;
                at
            });
            self.later = now.collect();
            self.end = end as u64;
            self.went.clear();
        }
        written
    }

    /// Goes by `folder` where the input `key` that names it is the oldest. One that lay in the spool is older than what came
    /// before it, and opens the run.
    fn names(&mut self, key: Key, folder: Folder) {
        if self.oldest.as_ref().is_none_or(|(oldest, _)| key < *oldest) {
            self.oldest = Some((key, folder));
        }
    }

    /// Counts `more` inputs as lost, the first of which named `folder` at `since`.
    fn loses(&mut self, more: u64, folder: &Folder, since: Timestamp) -> io::Result<()> {
        let mut loss = self.loss.clone().unwrap_or_else(|| Loss {
            lost: 0,
            folder: folder.clone(),
            since,
        });
        loss.lost += more;
        let text = serde_json::to_vec(&loss)?;
        in_its_folder(&self.file.with_extension(LOST), |file| {
            write_own(file, &text)
        })?;
        self.loss = Some(loss);
        Ok(())
    }
}

/// How long `file` is, which was opened at `at`. Windows opens what is no file as well, as a folder in its place or a link.
fn length_of(file: &fs::File, at: &Path) -> io::Result<u64> {
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other(format!("{} is no file", at.display())));
    }
    Ok(metadata.len())
}

/// What `write` makes of `file`, whose folders are made where they are not there: that of the spool, that of the harness and
/// that of the sessions that wait, each for the user alone.
fn in_its_folder<T>(file: &Path, write: impl Fn(&Path) -> io::Result<T>) -> io::Result<T> {
    match write(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let folders: Vec<_> = file.ancestors().skip(1).take(3).collect();
            for folder in folders.into_iter().rev() {
                make_own_folder(folder)?;
            }
            write(file)
        }
        written => written,
    }
}

/// Writes `frames` at the end of `file`. A test has the disk full in the middle of it.
fn appended(file: &mut fs::File, frames: &[u8]) -> io::Result<()> {
    #[cfg(test)]
    if let Some(most) = tests::FULL.take() {
        file.write_all(&frames[..most.min(frames.len())])?;
        return Err(io::ErrorKind::StorageFull.into());
    }
    file.write_all(frames)
}

/// The place beside `file` at which it is written whole before it is moved (`home.rs`, `write_own`).
fn beside(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{BESIDE}"));
    PathBuf::from(name)
}

/// What stands in a folder, and nothing where no folder is there.
fn listed(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let files = match fs::read_dir(folder) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Vec::new());
        }
        files => files?,
    };
    let files = files.map(|file| Ok(file?.path()));
    let mut files = files.collect::<io::Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

/// The files in the folders of the sessions that wait, each with its harness, and a line for each folder that does not list.
fn found_in(home: &Path) -> (Vec<(String, PathBuf)>, Vec<String>) {
    let (mut files, mut unlisted) = (Vec::new(), Vec::new());
    let mut lists = |folder: &Path| {
        listed(folder).unwrap_or_else(|error| {
            unlisted.push(format!(
                "the sessions that wait for their folder do not list now, {}: {error}",
                folder.display()
            ));
            Vec::new()
        })
    };
    for folder in lists(&home.join(SPOOL)) {
        if let Some(harness) = name_of(&folder) {
            let of = lists(&folder.join(FOLDER)).into_iter();
            files.extend(of.map(|file| (harness.to_owned(), file)));
        }
    }
    (files, unlisted)
}

/// The session of a file, where it is one of the two of a session.
fn session_of(file: &Path) -> Option<SessionId> {
    let ending = file.extension()?;
    [INPUTS, LOST].into_iter().find(|one| ending == *one)?;
    file.file_stem()?.to_str()?.parse().ok()
}

fn name_of(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()
}

/// The two frames of an input.
fn frames_of(input: &Input) -> io::Result<Vec<u8>> {
    let said = serde_json::to_vec(&input.said)?;
    let mut frames = noted(&input.stamp, &Note::default(), &said)?;
    frames.extend(noted(&input.stamp, &input.note, &input.body)?);
    Ok(frames)
}

fn folder_of(said: &Said) -> io::Result<Folder> {
    let folder = Folder::new(said.folder.clone());
    folder.map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "it names no folder"))
}

/// The session of `file` as an earlier daemon left it, with nothing where it left none, and how many bytes of the file hold no
/// input that this build reads.
fn earlier(harness: &str, file: PathBuf) -> io::Result<(Waiter, u64)> {
    let loss = there(read_own(&file.with_extension(LOST), LOSS_MOST))?;
    let bytes = there(read_own(&file, READ_MOST))?;
    let mut waiter = Waiter {
        harness: harness.to_owned(),
        file,
        end: 0,
        left: BTreeMap::new(),
        went: BTreeSet::new(),
        later: Vec::new(),
        oldest: None,
        // One that does not read counts from nothing.
        loss: loss.and_then(|text| serde_json::from_slice(&text).ok()),
        is_new: bytes.is_some(),
    };
    let bytes = bytes.unwrap_or_default();
    let (mut at, mut passed) = (0, 0);
    while at < bytes.len() {
        let Some((length, input)) = input_at(&bytes[at..]) else {
            let next = next_mark(&bytes[at..]);
            passed += next as u64;
            at += next;
            continue;
        };
        let input = input.filter(|one| one.said.events().is_ok());
        let folder = input.as_ref().and_then(|one| folder_of(&one.said).ok());
        if let (Some(input), Some(folder)) = (input, folder) {
            let key = key_of(&input.stamp);
            waiter.left.insert(key, (at as u64, length as u64));
            waiter.names(key, folder);
        } else {
            passed += length as u64;
            waiter.later.push(at..at + length);
        }
        at += length;
        waiter.end = at as u64;
    }
    Ok((waiter, passed))
}

/// What was read or opened, or `None` where the file is not there.
fn there<T>(read: io::Result<T>) -> io::Result<Option<T>> {
    match read {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

/// The input at the start of `bytes`, where this build reads what is said of it, and the length of its two frames, where both
/// are whole.
fn input_at(bytes: &[u8]) -> Option<(usize, Option<Input>)> {
    let (stamp, _, said, first) = frame_at(bytes)?;
    let (of, flags, rest, second) = frame_at(&bytes[first..])?;
    if of != stamp {
        return None;
    }
    let input = || {
        let (note, body) = Note::read(flags, rest)?;
        Some(Input {
            stamp,
            said: serde_json::from_slice(said).ok()?,
            note,
            body: body.to_vec(),
        })
    };
    Some((first + second, input()))
}

fn removed(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
