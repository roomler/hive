//! A command that acts is done once, also over a restart of the daemon.
//!
//! A client that lost the answer to a command sends the same command again, by the same id
//! (`hive_api::contract::command`), and the daemon answers it as before. What it answered stands in its
//! memory (`served.rs`, `Ledger`), and that goes with the daemon. For most commands a second run does
//! no harm: an answer to an item that has one is refused, and a budget is set to what it is. A launch or
//! a prompt acts anew each time: the same brief would run in a second session. So do a rotation, which would
//! end the session that the first one began, and the return to a session that ended, and so do a new task and
//! a message to an agent, which would be there twice. So the commands of [`ACTS`] stand in the file [`FILE`]
//! of the home as well.
//!
//! # The file
//!
//! It holds lines of JSON, each by one write at its end, and belongs to the user alone (`home.rs`, The
//! appended file).
//!
//! 1. Before the job of a command runs, a line says that it began: its id, the time, and a digest of
//!    its path and its body, by which the same command is told from another one under its id. The line is
//!    on the disk before the job begins. Where it cannot be written the command is refused, and nothing
//!    is done.
//! 2. Once the store kept what the job wrote, or the job wrote nothing, a second line says so: the event
//!    that records the command, or that nothing was done. After a commit that failed the store does not say
//!    whether it kept the event: that is known only once it is opened again. So the second line names the
//!    event all the same, and whoever reads it asks the log for the event.
//!
//! The first line goes to the disk on the thread that writes the store, within its open group, so a hook
//! behind a launch waits for that sync as it does for the one of the store. The second line is written as
//! the job is answered and waits for no sync, but where the file is made anew.
//!
//! The log cannot stand in for the second line, since no event names the command that it records. A
//! prompt may hold a secret, so each digest has random bytes of its own in it, which stand beside it: no
//! two lines with one brief look alike, and none can be looked up in a list made before.
//!
//! # The same command after a restart
//!
//! - One whose event stands in the file and in the log is answered with that event, as before the restart.
//! - One of which nothing was done runs.
//! - Of one that began and has no second line, or whose event the log does not hold, nobody can say whether
//!   it was done. It is not run, in the daemon that took it either.
//! - Its id with another path or body is the conflict that it was before.
//!
//! What came of a command is asked before the part that does it. A part that refuses one at once, as a stop
//! of a session that is gone since, so does not hide that it was done. The door stands before both: with
//! steer off it refuses each of those of a session and that of a message, also one that was done while steer
//! was on. So does the question whose a launch is (`inbox/sender.rs`): while the daemon does not know which
//! process runs a live session, as after a start, it refuses one that was done as well, and says to look at
//! the sessions first.
//!
//! In what this file answers, that nothing was done is said only where the file proves it, with the code
//! `command_refused`. Where nobody knows, the answer says so with the code `internal`, as it does after a
//! write that failed. The door has the code `command_refused` too, and its words speak of steer alone.
//! Those of the question whose a launch is speak of the session that is not known.
//!
//! # What the file no longer says
//!
//! A command is dropped from it once it came more than [`KEPT_HOURS`] ago, by the clock of the daemon and
//! by that of the client that made its id, and never before. That happens at a start and on the tick of
//! the ends. A line that does not read, as after a write that was cut, names no command. In both cases the
//! file says from then on up to which time it is not whole, and the daemon does not run a command that it
//! does not find there and whose own id was made by then: the id is a UUID of version 7 and holds the time
//! at which the client made it. After a line that does not read that is the latest time that the daemon
//! knows of: that of the start, that of the last write of the file, and each that the file names. So
//! neither a broken line nor a clock that is set back lets a command run twice. A line that does not read
//! may also be the second beginning of a command of which nothing was done at first, so of such a command
//! nobody knows either from then on.
//!
//! Where a start finds no file, or an empty one, beside a log that holds a session that Hive launched or went
//! on with, what the file said is lost: the commands of a session are for those sessions alone, and a session
//! that the person started is one of them once Hive went on with it. The file is made anew and
//! is not whole up to that start. Where the log holds no such session, there was no command to lose. No
//! daemon takes a new task or a message yet. The one that does looks for a task that Hive made as well, since
//! one can be there without such a session, and counts the events of both among those by which the log
//! records a command ([`last_act`]).
//!
//! The clock of the daemon may have been set back before that start. A command of before then has an id that
//! was made after the start, and is not told from a new one until the clock has come there again. So the
//! file is not whole up to the newest event by which the log records a command of [`ACTS`] ([`last_act`]),
//! and until then no such command runs, a new one neither: the answer says until when, and that the clock
//! may be wrong. That holds nobody up for longer than [`KEPT_HOURS`], for which a command is known at all.
//! An event that lies further ahead stands in the file, and new commands run: one that was made after the
//! time of the daemon and by the time of that event is then not said to be undone. A command of before then
//! runs a second time only where it is sent again about a day after it was made, or later: the clock went back
//! by more than a day, so the id of any other lies ahead by more than [`AHEAD`]. To hold new commands back
//! until that event would close this too, and would shut the person out for as long as the clock had stood
//! ahead, a year perhaps.
//!
//! One case is left, of [`AHEAD`] at the most: the line of a command does not read or the file is lost, the
//! clock of its client stood ahead of the daemon's as it made the id, and the daemon starts again before its
//! own clock is there. The command then counts as new. And one limit: a file from which another program took
//! whole lines while no daemon ran reads as whole, and the commands of those lines count as new.
//!
//! A client makes a new id for each new command, so a new one does not run only where its clock stands
//! before that time. The answer names the time. A command whose id was made more than [`AHEAD`] after the
//! time of the daemon is refused, so that the clock of no client moves that time far ahead. Where the clock
//! of the daemon itself was far ahead, the person removes the file while no daemon runs, and with it what it
//! knew.
//!
//! Where the file is there and a start cannot read it, the daemon leaves it as it is and takes no command
//! that acts until it reads: another program may have held it for a moment, so each tick of the ends reads
//! it again. No command began meanwhile, so what it says then is what it said at the start. Where the file
//! goes, or something else writes to it, while the daemon runs, it takes none until the next start: it looks
//! before each write and on the tick of the ends. One that is as long as a start reads takes no more commands
//! until old ones are dropped from it, and the log of the daemon says it at half of that.
//!
//! What the daemon holds may be ahead of the file, as where another program has the file open while the end
//! of a command is written. The file is then made anew with all of it before the next line, and on the tick
//! of the ends where no line comes.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write as _};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use hive_api::contract::command::KEPT_HOURS;
use hive_api::contract::cursor::AnyUuid;
use hive_core::event::session::{Ended, Interrupted, Launched, Prompted, Resumed};
use hive_core::event::{EventId, KindName, Source};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Entry, Reader};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::home::{append_own, read_own, write_own_file};
use super::served::Sent;

/// The file of the home.
pub const FILE: &str = "commands.jsonl";

/// The routes whose command acts each time that it runs. A test holds that each other command of the
/// contract is named as one that does not. A name may stand here before the contract has its command.
pub const ACTS: [&str; 8] = [
    "agents.rotate",
    "sessions.continue",
    "sessions.launch",
    "sessions.prompt",
    "sessions.interrupt",
    "sessions.stop",
    "kept-tasks.create",
    "messages.send",
];

/// The most bytes of the file that a start reads: far more than the commands of a person fill in a day.
const READ_MOST: usize = 64 << 20;

/// The length from which on the file takes no more commands. What is left to [`READ_MOST`] is for the second
/// lines of those that it took.
const FULL: u64 = 63 << 20;

/// The length from which on the person is told how long the file is.
pub const HALF: u64 = 32 << 20;

/// For how long the file names a command, in milliseconds.
const KEPT: u64 = KEPT_HOURS as u64 * 3_600_000;

/// How far the clock of a client may stand before that of the daemon, in milliseconds.
const AHEAD: u32 = 5 * 60_000;

/// How many events one read of the log asks for.
const PAGE: NonZeroUsize = NonZeroUsize::new(64).expect("more than none");

/// What the person reads where Hive cannot say whether a command was done.
pub const UNSAID: &str = "It is not known whether this was done: the command began, and nothing says what came of it. Look at the sessions, and send it as a new command where it was not done.";

/// What the person reads of a command that the file does not name, and that was made by a time up to which
/// it is not whole.
pub const NOT_WHOLE: &str = "It is not known whether this was done: the file commands.jsonl of Hive's home no longer names each command that was made by the time below, and does not name this one. Look at the sessions, and send it as a new command where it was not done. A new one is taken where the clock of the device that sends it is past the time below too. The time is";

/// What the person reads of such a command where that time is still to come, so that a new one does not run
/// either.
pub const NOT_YET: &str = "It is not known whether this was done, and Hive takes no command of a session before the time below: the file commands.jsonl of Hive's home, which says what was done, was lost or does not read whole, and the clock of the daemon stood later before than it does now. Where that clock is wrong now, set it right. Where it is right now, wait until then, or, where that is more than a day away, start Hive again without that file. Look at the sessions, and send it as a new command then where it was not done. The time is";

/// What the person reads of a command where the file did not read at the start, or went since.
pub const UNREAD: &str = "It is not known whether this was done: the file commands.jsonl of Hive's home, which says it, does not read or is gone, and Hive takes no command of a session until it is started again with a file that reads, or with none. A file that did not read for a moment as Hive started is read again by itself. The log of the daemon says why. Look at the sessions, and send it as a new command then where it was not done.";

/// What the person reads of a command that was made far ahead of the clock of the daemon.
pub const MADE_AHEAD: &str = "Nothing was done: this command was made more than five minutes after the time of Hive's daemon, which tells by that time which commands it knows. Set the clock of the device that sent it, and send it as a new command. The time of the daemon is";

/// What the person reads where the file does not take the command.
pub const NOT_WRITTEN: &str = "Nothing was done: Hive keeps in the file commands.jsonl of its home which commands it took, so that a restart does none twice, and the file does not take this one. The log of the daemon says why.";

/// What the person reads beside it of a stop, since a session that they mean to end goes on.
pub const STOP_BY_HAND: &str = "To end the session all the same, end the process that keeps it: the file keeper.json in the folder of the session, under sessions in Hive's home, names it.";

/// One line of the file.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Line {
    /// The file does not name every command whose id was made by this time.
    NotWhole {
        /// The time.
        to: Timestamp,
    },
    /// The file was lost, and the log records a command by this time, which was further ahead of the start
    /// than the file names a command.
    LostTo {
        /// The time.
        to: Timestamp,
    },
    /// The job of a command begins.
    Began {
        /// The id of the command.
        command: AnyUuid,
        /// When it was handed.
        at: Timestamp,
        /// The random bytes in the digest.
        drawn: [u8; RANDOM_BYTES],
        /// The digest of the random bytes and of the path and the body ([`digest`]).
        sent: [u8; 32],
    },
    /// The job wrote an event, which the log holds unless the commit failed.
    Kept {
        /// The id of the command.
        command: AnyUuid,
        /// The event that records it.
        event: EventId,
    },
    /// The job wrote nothing.
    Nothing {
        /// The id of the command.
        command: AnyUuid,
    },
}

/// The digest of a line: SHA-256 over the random bytes and what the command sent.
fn digest(drawn: &[u8], sent: &Sent) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(drawn);
    digest.update(sent.bytes());
    digest.finalize().into()
}

/// What the file says became of a command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Became {
    /// Nothing says it.
    Unsaid,
    /// Nothing was done.
    Nothing,
    /// This event records it, where the log holds it.
    Kept(EventId),
}

/// A command of the file.
#[derive(Clone, Copy)]
struct Known {
    at: Timestamp,
    drawn: [u8; RANDOM_BYTES],
    sent: [u8; 32],
    became: Became,
}

/// What came of a command before this daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Before {
    /// Nothing was done under its id: its job runs.
    New,
    /// This event records it, where the log holds it.
    Took(EventId),
    /// Its id came with another path or body.
    Conflict,
    /// It began, and nobody can say whether it was done.
    Unsaid,
    /// The file does not name it, and it was made by this time, up to which the file is not whole.
    NotWhole(Timestamp),
    /// The file was lost, and it was made more than [`AHEAD`] after now and by this time, by which the log
    /// records a command.
    Lost(Timestamp),
    /// The file did not read, or went since.
    Unread,
    /// Nothing was done under its id, and it was made more than [`AHEAD`] after now.
    Ahead,
}

/// The commands that act, as the file of a home holds them.
pub(crate) struct Once {
    home: PathBuf,
    held: Mutex<Held>,
}

/// How the file is written, of which a test has a step fail.
#[derive(Clone, Copy)]
struct Disk {
    /// Makes the file anew.
    writes: fn(&Path, &str, &[u8]) -> io::Result<PathBuf>,
    /// Opens it for a line at its end.
    opens: fn(&Path) -> io::Result<File>,
    /// Has its bytes on the disk.
    syncs: fn(&File) -> io::Result<()>,
}

impl Default for Disk {
    fn default() -> Self {
        Self {
            writes: write_own_file,
            opens: append_own,
            syncs: File::sync_data,
        }
    }
}

#[derive(Default)]
struct Held {
    disk: Disk,
    known: BTreeMap<AnyUuid, Known>,
    /// The file does not name every command whose id was made by this time.
    not_whole_to: Option<Timestamp>,
    /// The time of the newest command of a file that was lost, where it is further ahead than that.
    lost_to: Option<Timestamp>,
    /// The lines of the file.
    lines: usize,
    /// Its length in bytes.
    length: u64,
    /// Whether the file may end within a line, so that it is made anew before the next one.
    torn: bool,
    /// Whether something that is held may not stand in the file, so that it is made anew before the next
    /// line, and on the tick of the ends.
    behind: bool,
    /// The length of the file that a write that failed may have put there all the same.
    replaced: Option<u64>,
    /// Why the file did not read, or that it went since.
    unread: Option<String>,
    /// Whether it did not read at the start, so that the tick of the ends reads it again.
    unread_at_start: bool,
    /// Whether it was said that the file is at half of its length.
    said_half: bool,
    /// What the log said of its commands at the start, where there was no file or an empty one.
    asked: Option<Acted>,
}

/// When the client made the id of a command.
fn made(id: AnyUuid) -> Option<Timestamp> {
    let (seconds, nanos) = id.0.get_timestamp()?.to_unix();
    let millis = i64::try_from(seconds).ok()?.checked_mul(1000)?;
    Timestamp::from_unix_millis(millis.checked_add(i64::from(nanos / 1_000_000))?).ok()
}

/// The time at which the system last saw the file written.
fn written_at(path: &Path) -> Option<Timestamp> {
    let since = std::fs::metadata(path).ok()?.modified().ok()?;
    let millis = since.duration_since(UNIX_EPOCH).ok()?.as_millis();
    Timestamp::from_unix_millis(i64::try_from(millis).ok()?).ok()
}

impl Held {
    /// Takes the lines of `bytes`, and whether each of them read. A last line without its end was cut, and
    /// what came after it may be gone as well.
    fn read(&mut self, bytes: &[u8]) -> bool {
        self.length = bytes.len() as u64;
        let mut whole = true;
        for line in bytes.split_inclusive(|byte| *byte == b'\n') {
            let ends = line.ends_with(b"\n");
            self.torn |= !ends;
            self.lines += 1;
            whole &= serde_json::from_slice(line).is_ok_and(|line| self.take(line)) && ends;
        }
        whole
    }

    /// Takes `line`, and says whether it fits those before it.
    fn take(&mut self, line: Line) -> bool {
        let (command, became) = match line {
            Line::NotWhole { to } => {
                self.not_whole_to = self.not_whole_to.max(Some(to));
                return true;
            }
            Line::LostTo { to } => {
                self.lost_to = self.lost_to.max(Some(to));
                return true;
            }
            Line::Began {
                command,
                at,
                drawn,
                sent,
            } => {
                let became = Became::Unsaid;
                self.known.insert(
                    command,
                    Known {
                        at,
                        drawn,
                        sent,
                        became,
                    },
                );
                return true;
            }
            Line::Kept { command, event } => (command, Became::Kept(event)),
            Line::Nothing { command } => (command, Became::Nothing),
        };
        let known = self.known.get_mut(&command);
        known.map(|known| known.became = became).is_some()
    }

    /// Takes the `bytes` of the file at `place` in `home` as a daemon finds it at `now`, and gives what the log
    /// of the daemon says where the file is not whole.
    fn found(&mut self, home: &Path, bytes: &[u8], now: Timestamp) -> Option<String> {
        let place = home.join(FILE);
        let mut said = None;
        let whole = self.read(bytes);
        if !whole {
            // The clock may have been set back since the line that does not read was written.
            let came = self.known.values().map(|known| known.at).max();
            let latest = self.known.keys().filter_map(|id| made(*id)).max().max(came);
            let to = Some(now).max(written_at(&place)).max(latest);
            self.not_whole_to = self.not_whole_to.max(to);
            // The line may say that one of which nothing was done began again.
            for known in self.known.values_mut() {
                if known.became == Became::Nothing {
                    known.became = Became::Unsaid;
                }
            }
            said = Some(format!(
                "hive daemon: a line of {} does not read. A command of a session that was sent before this start and does not stand there is refused, since it may have been done. The file may be removed while no daemon runs, and with it what it says",
                place.display()
            ));
        }
        // Where it is not made anew here, it is before the next line.
        if self.drop_old(now) || !whole || self.torn {
            let _ = self.rewrite(home);
        }
        said
    }

    /// Takes a start at `now` that finds no file in `home` or an empty one, though the log records commands,
    /// the newest at `last`, and gives what the log of the daemon says of it.
    fn lost(&mut self, home: &Path, last: Option<Timestamp>, now: Timestamp) -> String {
        // A command that is made from now on is a new one.
        let before = now.unix_millis().saturating_sub(1);
        self.not_whole_to = Timestamp::from_unix_millis(before).ok().or(Some(now));
        // Unless the clock was set back since the newest one.
        let ahead = last.and_then(|last| Some((last, last.since(now)?)));
        let mut until = String::new();
        if let Some((last, ahead)) = ahead {
            if ahead.as_millis() <= KEPT {
                self.not_whole_to = Some(last);
                until = format!(
                    ". The clock stood later then than it does now, so no session is launched, continued, prompted, interrupted or stopped before {last}"
                );
            } else {
                self.lost_to = Some(last);
            }
        }
        let _ = self.rewrite(home);
        format!(
            "hive daemon: {} is gone or empty, though Hive launched sessions here or went on with some. Of a command of a session that was sent before this start it is not known whether it was done, and it is not done again{until}",
            home.join(FILE).display()
        )
    }

    /// Drops each command that came longer ago than the ledger keeps one at `now`, also by the clock of
    /// the client that made its id, and says whether there was any. A client whose clock is ahead has its
    /// lines kept until then, so that no line that is dropped has others refused.
    fn drop_old(&mut self, now: Timestamp) -> bool {
        let old = |at: Timestamp| {
            now.since(at)
                .is_some_and(|passed| passed.as_millis() > KEPT)
        };
        let mut dropped = None;
        self.known.retain(|id, known| {
            let made = made(*id).filter(|made| old(known.at) && old(*made));
            dropped = dropped.max(made);
            made.is_none()
        });
        self.not_whole_to = self.not_whole_to.max(dropped);
        dropped.is_some()
    }

    /// Reads the file of `home` again at `now`, where it did not read at the start, and gives what the log of the
    /// daemon says once it reads. One that is gone or empty by now waits for the next start.
    fn reads_again(&mut self, home: &Path, now: Timestamp) -> Option<String> {
        let place = home.join(FILE);
        // One that is too long is not read on each tick.
        let fits = |there: std::fs::Metadata| there.len() > 0 && there.len() <= READ_MOST as u64;
        if !self.unread_at_start || !std::fs::symlink_metadata(&place).is_ok_and(fits) {
            return None;
        }
        let bytes = read_own(&place, READ_MOST).ok()?;
        (self.unread, self.unread_at_start) = (None, false);
        let said = self.found(home, &bytes, now);
        Some(said.unwrap_or_else(|| {
            format!(
                "hive daemon: {} reads now, so sessions are launched, continued, prompted, interrupted and stopped again",
                place.display()
            )
        }))
    }

    /// Whether the file of `home` is still as it was left here. Where it is not, whoever took it away or
    /// wrote to it may have wanted what it says to go, and nobody knows what the next start finds, so from
    /// then on it counts as one that does not read.
    fn stands(&mut self, home: &Path) -> io::Result<()> {
        let length = match std::fs::symlink_metadata(home.join(FILE)) {
            // A folder where there was no file yet: the write says why it fails, and the next one tries again.
            Ok(there) if self.lines == 0 && !there.is_file() => None,
            Ok(there) => Some(there.len()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let stands = match length {
            // It comes with its first line.
            None => self.lines == 0,
            // The last one that was made anew, of which a later step failed.
            Some(length) if self.replaced == Some(length) => true,
            // The last write may have been cut.
            Some(length) if self.torn => length >= self.length,
            Some(length) => length == self.length,
        };
        if stands {
            self.length = length.unwrap_or(self.length);
            return Ok(());
        }
        let why = "it went or changed while the daemon ran, so no session is launched, continued, prompted, interrupted or stopped until the next start";
        self.unread = Some(why.to_owned());
        Err(io::Error::other(why))
    }

    /// Makes the file anew with what is held.
    fn rewrite(&mut self, home: &Path) -> io::Result<()> {
        self.behind = true;
        self.stands(home)?;
        let mut bytes = Vec::new();
        let mut lines = 0;
        let mut put = |line: Line| {
            lines += 1;
            text(&line, &mut bytes)
        };
        if let Some(to) = self.not_whole_to {
            put(Line::NotWhole { to })?;
        }
        if let Some(to) = self.lost_to {
            put(Line::LostTo { to })?;
        }
        for (&command, known) in &self.known {
            put(Line::Began {
                command,
                at: known.at,
                drawn: known.drawn,
                sent: known.sent,
            })?;
            match known.became {
                Became::Unsaid => {}
                Became::Nothing => put(Line::Nothing { command })?,
                Became::Kept(event) => put(Line::Kept { command, event })?,
            }
        }
        let length = bytes.len() as u64;
        self.replaced = Some(length);
        (self.disk.writes)(home, FILE, &bytes)?;
        (self.lines, self.length) = (lines, length);
        (self.torn, self.behind, self.replaced) = (false, false, None);
        Ok(())
    }

    /// Writes `line`, which is held already, at the end of the file, and to the disk where `synced`.
    fn append(&mut self, home: &Path, line: &Line, synced: bool) -> io::Result<()> {
        // The first line of a file makes it by the way that has the name of the file on the disk too.
        if self.torn || self.behind || self.lines == 0 {
            return self.rewrite(home);
        }
        // From here on, whatever step fails.
        self.behind = true;
        let mut bytes = Vec::new();
        text(line, &mut bytes)?;
        self.stands(home)?;
        let mut file = (self.disk.opens)(&home.join(FILE))?;
        self.torn = true;
        file.write_all(&bytes)?;
        if synced {
            (self.disk.syncs)(&file)?;
        }
        (self.torn, self.behind) = (false, false);
        self.lines += 1;
        self.length += bytes.len() as u64;
        Ok(())
    }
}

/// What the log says of the commands of [`ACTS`], where the file that names them is lost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Acted {
    /// It holds no session that Hive launched or went on with, so there was no command.
    Never,
    /// There may have been some, and the newest event by which Hive records one is of this time, where the
    /// log says it.
    Last(Option<Timestamp>),
}

/// What the log of `reader` says of the commands of [`ACTS`]. A log that does not read may hold some.
pub(crate) fn last_act(reader: &dyn Reader) -> Acted {
    let others = [
        KindName::of::<Prompted>(),
        KindName::of::<Interrupted>(),
        KindName::of::<Ended>(),
    ];
    let launched = found_of(reader, &KindName::of::<Launched>());
    // A harness states that a session was resumed as well, and only one that Hive wrote says of a command.
    let resumed = found_of(reader, &KindName::of::<Resumed>());
    if !launched.some && !resumed.of_hive {
        return Acted::Never;
    }
    let mut newest = launched.newest.max(resumed.newest);
    for kind in &others {
        newest = newest.max(found_of(reader, kind).newest);
    }
    Acted::Last(newest)
}

/// What a log holds of the events of one kind. Where it does not read it may hold any.
#[derive(Default)]
struct OfKind {
    /// Whether it holds one.
    some: bool,
    /// Whether it holds one that Hive wrote, or one that does not say who did.
    of_hive: bool,
    /// The time of the newest one that Hive wrote. A harness or a file that was imported may state any time.
    newest: Option<Timestamp>,
}

/// What the log of `reader` holds of the events of `kind`.
fn found_of(reader: &dyn Reader, kind: &KindName) -> OfKind {
    let (mut found, mut after) = (OfKind::default(), None);
    loop {
        let Ok(page) = reader.of_kind(kind, after.as_ref(), PAGE) else {
            (found.some, found.of_hive) = (true, true);
            return found;
        };
        for stored in page.entries.iter().filter_map(Entry::event) {
            found.some = true;
            match &stored.stated.source {
                Some(Source::Hive) => {
                    found.of_hive = true;
                    found.newest = found.newest.max(stored.stated.at);
                }
                Some(_) => {}
                None => found.of_hive = true,
            }
        }
        if !page.more {
            return found;
        }
        after = page.until;
    }
}

/// Puts the text of `line` at the end of `bytes`.
fn text(line: &Line, bytes: &mut Vec<u8>) -> io::Result<()> {
    serde_json::to_writer(&mut *bytes, line)?;
    bytes.push(b'\n');
    Ok(())
}

impl Once {
    /// The commands of the file of `home` at the start of a daemon at `now`, and what the log of the
    /// daemon says where the file is not whole. `acted` says whether there was a command to lose
    /// ([`last_act`]), and is asked where there is no file or an empty one.
    pub(crate) fn open(
        home: &Path,
        now: Timestamp,
        acted: impl FnOnce() -> Acted,
    ) -> (Self, Option<String>) {
        let mut held = Held::default();
        let place = home.join(FILE);
        let read = match read_own(&place, READ_MOST) {
            Ok(bytes) => Ok(Some(bytes).filter(|bytes| !bytes.is_empty())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        };
        let said = match read {
            Ok(Some(bytes)) => held.found(home, &bytes, now),
            Ok(None) => {
                let acted = acted();
                held.asked = Some(acted);
                match acted {
                    Acted::Never => None,
                    Acted::Last(last) => Some(held.lost(home, last, now)),
                }
            }
            Err(error) => {
                (held.unread, held.unread_at_start) = (Some(error.to_string()), true);
                Some(format!(
                    "hive daemon: {} does not read, so until it does no session is launched, continued, prompted, interrupted or stopped: {error}",
                    place.display()
                ))
            }
        };
        let once = Self {
            home: home.to_owned(),
            held: Mutex::new(held),
        };
        (once, said)
    }

    /// Asks the log once more at `now` what it says of the commands of a file that is lost, as [`Once::open`] did, and
    /// gives what the log of the daemon says where that is another answer. The start asks it where an index of the
    /// events by which it was answered was damaged (`listen.rs`), and before it takes a command.
    pub(crate) fn asks_again(
        &self,
        now: Timestamp,
        acted: impl FnOnce() -> Acted,
    ) -> Option<String> {
        let mut held = self.held();
        let before = held.asked?;
        let acted = acted();
        held.asked = Some(acted);
        match acted {
            Acted::Last(last) if acted != before => Some(held.lost(&self.home, last, now)),
            _ => None,
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops the commands of more than a day ago at `now`, on the tick of the ends, makes the file anew
    /// where it may lack something, and gives what the log of the daemon says where the file went or changed
    /// since, or is at half of its length. Where it is not made anew here, it is before the next line. A file
    /// that did not read at the start is read again, and the log says where it reads.
    pub(crate) fn tidies(&self, now: Timestamp) -> Option<String> {
        let mut held = self.held();
        if held.unread.is_some() {
            return held.reads_again(&self.home, now);
        }
        if held.stands(&self.home).is_ok() && (held.drop_old(now) || held.behind) {
            let _ = held.rewrite(&self.home);
        }
        let Some(why) = &held.unread else {
            drop(held);
            return self.fills();
        };
        let place = self.home.join(FILE);
        Some(format!("hive daemon: {}: {why}", place.display()))
    }

    /// Whether the daemon writes again what the file did not take, with the next line or on the tick of the
    /// ends. Where the file went or changed, nothing is written before the next start.
    pub(crate) fn writes_again(&self) -> bool {
        self.held().unread.is_none()
    }

    /// What the log of the daemon says once the file is at half of the length up to which it takes commands.
    pub(crate) fn fills(&self) -> Option<String> {
        let mut held = self.held();
        let (half, said) = (held.length >= HALF, held.said_half);
        held.said_half = half;
        drop(held);
        (half && !said).then(|| {
            format!(
                "hive daemon: {} holds half of what it takes. At {} MiB no session is launched, continued, prompted, interrupted or stopped until the commands of more than a day ago go. Something sends very many commands",
                self.home.join(FILE).display(),
                FULL >> 20
            )
        })
    }

    /// What came of the command `id`, which sends `sent`, before it comes at `now`.
    pub(crate) fn before(&self, id: AnyUuid, sent: &Sent, now: Timestamp) -> Before {
        let held = self.held();
        // What this daemon read or wrote itself stands, also where the file went since.
        let Some(known) = held.known.get(&id) else {
            if held.unread.is_some() {
                return Before::Unread;
            }
            let by = |to: &Timestamp| made(id).is_none_or(|made| made <= *to);
            if let Some(to) = held.not_whole_to.filter(by) {
                return Before::NotWhole(to);
            }
            let most = Duration::from_millis(AHEAD.into()).ok();
            let most = most.and_then(|most| now.checked_add(most)).unwrap_or(now);
            if made(id).is_none_or(|made| made <= most) {
                return Before::New;
            }
            return held.lost_to.filter(by).map_or(Before::Ahead, Before::Lost);
        };
        if digest(&known.drawn, sent) != known.sent {
            return Before::Conflict;
        }
        match known.became {
            Became::Unsaid => Before::Unsaid,
            Became::Nothing => Before::New,
            Became::Kept(event) => Before::Took(event),
        }
    }

    /// Writes that the job of the command `id`, which sends `sent` and was handed at `at`, begins, with
    /// the random bytes `drawn` in its digest. It is on the disk when this returns.
    ///
    /// # Errors
    ///
    /// Why the file does not take it. The job must not run then.
    pub(crate) fn begins(
        &self,
        id: AnyUuid,
        sent: &Sent,
        at: Timestamp,
        drawn: [u8; RANDOM_BYTES],
    ) -> io::Result<()> {
        let mut held = self.held();
        if let Some(why) = &held.unread {
            return Err(io::Error::other(why.clone()));
        }
        if held.length >= FULL {
            held.behind |= held.drop_old(at);
            if held.behind {
                held.rewrite(&self.home)?;
            }
            if held.length >= FULL {
                return Err(io::Error::other(
                    "it is as long as a start reads, with the commands of a day",
                ));
            }
        }
        let line = Line::Began {
            command: id,
            at,
            drawn,
            sent: digest(&drawn, sent),
        };
        let before = held.known.get(&id).copied();
        held.take(line.clone());
        let written = held.append(&self.home, &line, true);
        if written.is_err() {
            match before {
                Some(known) => held.known.insert(id, known),
                None => held.known.remove(&id),
            };
        }
        written
    }

    /// Writes what became of the command `id`, which began: the event that records it, or `None` where
    /// nothing was done.
    ///
    /// # Errors
    ///
    /// Why the file does not take it. The next line that it takes brings this one along, or the tick of the
    /// ends. After a start before that nobody knows whether the command was done.
    pub(crate) fn ends(&self, id: AnyUuid, event: Option<EventId>) -> io::Result<()> {
        let line = match event {
            Some(event) => Line::Kept { command: id, event },
            None => Line::Nothing { command: id },
        };
        let mut held = self.held();
        held.take(line.clone());
        held.append(&self.home, &line, false)
    }
}

#[cfg(test)]
mod tests;
