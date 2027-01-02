//! The watch over a restart: the home keeps which process is the harness of which session, so that
//! a daemon that starts again holds each session whose harness still runs, and waits for no hook
//! of it.
//!
//! A session that waits for the person sends no hook, for hours or for days. A daemon that came
//! back without the watch would so hold no process for it, and could tell neither that its harness
//! went, nor that a request comes from it and is not the person's (`holder.rs`).
//!
//! # Where it is kept
//!
//! In [`WATCH_FILE`], a file of the home beside `daemon.json`, readable by its owner alone. It is
//! no event and is not in the store: which process runs a session is a fact of this machine and of
//! this boot of its system, which says nothing to another machine that reads the log and nothing
//! after the next boot. The file holds the boot and, for each session that the watch holds under a
//! process ([`Held::Under`](super::Held::Under)), the id of that process and the time at which the
//! system made it, in the unit of `sources::Process`, which together name one process and never a
//! later one under its id; the time of the hook or the record that named it, by which the watch orders
//! a later hook of another process that runs as well; and whether that was a record of the harness and
//! not a hook. A hook that names the same process again writes nothing: after a start the next hook, or
//! a record written since, says anew which of the two holds the session. A session held as gone or as
//! unanswered is held under no process that has a time.
//!
//! Beside them the file holds:
//!
//! - every process that was named as the harness of a session and runs, with the time of the first hook or
//!   record that named it, by which the watch orders a start that named no harness and comes late from the
//!   spool. Without it a program below an earlier harness that still runs would be the person's until the
//!   next hook or record of that harness (`watch.rs`, Every process that was named). With it stands whether a hook
//!   named it and not only a record, since a hook that names none then says that another harness acts (`watch.rs`,
//!   An act that names no harness), and whether its last hook told an end of that session, since it may have gone on in
//!   another one (`watch/ran.rs`, Who is in a session);
//! - each session whose last start named no harness, for as long as the watch keeps that start, with its time
//!   and the processes that were named for the session before it (`watch.rs`, A start that names no harness), and
//!   whether a hook said that its harness names none.
//!   Without it the next hook or record of one of those would hold the session;
//! - the time of the last end of a session whose hook named its harness, while a process that was named for the
//!   session runs or such a start stands. Without it the end of one earlier harness would take that start away
//!   while another one runs.
//!
//! And it holds how often a hook said that its harness names no process, with the time of the last one
//! (`watch.rs`, How often it happens), which `hive doctor` reads ([`nameless`]).
//!
//! A file of an earlier build says none of these, or not of a process whether a hook named it, which the next hook
//! of that process says. The file is as long as the lists of the sessions that the
//! harnesses on the node run, and ran in the processes that they still run in.
//!
//! # When it is written
//!
//! The file is written whole beside its place and moved onto it, so that a reader finds the old one
//! or the new one. It is written where the process of a session changed, or another process was named
//! for one, or one reported its end or came back after it, or a hook said first that a harness beside it names none, or
//! that such a one ended: at a hook by the call that changed it, before the lock of the watch is
//! let go, and at a tick of the ends, which may watch the processes of many records, once for all of them,
//! before the lock of the hub is let go. So whoever asks the watch finds no session held that the file does
//! not hold, but where the write failed, or where the file that is there could not be read yet (The start).
//! A hook that finds its session held under the process that it names writes nothing.
//!
//! The hook that names the process of a session first, or a new one, so waits for one write of a
//! small file, and for no sync of the disk: what a loss of power takes from the file is void after
//! it, as the system then starts again. A session that the watch let go of leaves the file at the
//! next write, at the latest at the next tick of the ends. Until then the file names a session that
//! ended, which a start holds and its first tick lets go of. A write that fails is said once until
//! one passes, and each tick tries it again.
//!
//! A write does not wait for a program that holds the file. On Windows the move onto a file waits
//! for the break of an oplock that another program holds on it, as a scanner or an indexer does, and
//! the hook that writes holds the lock of the watch and the thread of the writer meanwhile. So the
//! write first looks whether another program holds the file, without that wait
//! (`home::held_by_none`), and where one does, the write fails at once and the next tick tries
//! again. An oplock that is taken between that look and the move, which follows it, is waited for.
//!
//! # A daemon that ends at any point
//!
//! The job of a hook hands its events to the store, writes the file, and ends; the store keeps the
//! events after that. A daemon that ends:
//!
//! - before the file has its place, leaves the file as it was, and the events of the hook are not
//!   kept. The harness has no answer, so its shim keeps the hook in the spool, from which it is
//!   taken with the process that its frame says. Where the frame says none, the session is held as
//!   before this hook until the next one that names its process, under an earlier process of its
//!   harness that still runs, or else is known to be live and is not held;
//! - between the file and the store, leaves a file that names a session or a process of which the
//!   store does not know yet. The start holds the session, and the hook in the spool brings its
//!   events. Where it never does, the first tick of the ends lets go of the session.
//!
//! So no point leaves a session held under a process that no hook and no record named for it, nor
//! under one that is gone. At worst a live session is not held, or stays held under the earlier of
//! two processes of its harness that both run.
//!
//! # The start
//!
//! The start reads the file and asks the system of each process that it names
//! ([`Watched::of_home`]), before the runtime of the daemon runs and before a client can find the
//! daemon:
//!
//! - One that runs as it was made is held, as before the restart.
//! - One of which the system says that it is gone, that its id names a process made at another time,
//!   or that its id is one that this user may not ask about, is not held. Nor is one that can be no
//!   harness, as an earlier build of Hive took one at the word of a hook (`watch.rs`, Which process
//!   can be named). The daemon ends nothing for it: the session ends as any session does that no
//!   process holds (`quiet.rs`, `unseen.rs`), and so not before the first whole look of each
//!   importer that runs.
//! - One whose question fails is held under its process as unanswered and never as gone, and each
//!   tick asks again, once, and finds nothing gone before the system has answered. Once the system
//!   says that it is gone, the watch lets go of the session as the start would have, and ends
//!   nothing; once it says that it runs, it is held as one that the start found running.
//!
//! The start asks for [`ASK_FOR_MS`] by the clock of the daemon at the most. The processes that it
//! did not come to are held as those whose question failed, and the first tick asks of them. The
//! file is read to [`FILE_MOST`] bytes and no further, which bounds the questions where the clock
//! does not.
//!
//! A file that is empty or cut short, that is longer, that another version of Hive wrote, that is a
//! link or no plain file, or that others may change names no process: the start says so and goes on,
//! the next tick writes the file anew, and each session is held again from the next hook that names
//! its process, as in a home with no such file.
//!
//! A read that the system refuses says nothing of the file, as where another program holds it for a
//! moment or the daemon has too many files open. The start says so once and goes on, and each tick
//! reads again, holds then what the start would have held, and asks of it at once. A session that a
//! hook or a record named since stays as they named it, but where the last start of it named no harness, by
//! the file or since: then nothing holds it. Until a read passes nobody can say that no session has one, so
//! the daemon knows no session that its hooks or its record alone name, and ends none as its process goes,
//! but those of which a start named the harness since. The silence of one whose process is gone ends it then
//! (`quiet.rs`, `unseen.rs`). Until a read passes nothing is written either, so that no file that is good is
//! lost to one that the daemon could not read.
//!
//! # A restart of the system
//!
//! Nothing that the file names runs after the system started again. Windows and macOS keep the time
//! of a process as a time of day, so a process of a later boot has another time, and the question of
//! the start finds it. Linux counts that time from its boot, so a process of a later boot may have
//! the id and the time of one of the file: the file names the boot in which it was written
//! (`launched::keeper::boot`), and its entries are void in any other, and where the system does not
//! say which boot this is.
//!
//! # What the file is worth
//!
//! An entry is only a hint which process to ask the system about. The system says whether that
//! process runs, and nothing says that it is the harness of the session but the file. So a file
//! that another process of the same user wrote on purpose, while no daemon ran:
//!
//! - may make another process that runs the program of a harness count as the harness of a session.
//!   What comes from it, or from a process below it, is then refused as that session's. A process
//!   that runs any other program, as a terminal of the person, counts as none (`watch.rs`, Which
//!   process can be named);
//! - may leave a session out. The real harness then counts as no session's, and the watch does not
//!   hold the session, as in a home with no file;
//! - may name for a session another process that runs than its own. The real harness then counts as
//!   no session's as well, but the watch holds the session, under a process that is not its own. A
//!   check that takes a request as the person's where it comes from no session, and where the
//!   session that it is about is held, would so let the harness answer for the person, which a home
//!   with no file would refuse.
//!
//! So the watch says of each session whether it holds it by the file alone
//! ([`Watched::by_the_file_alone`]): from the start until a hook or a record of the harness names the
//! process that the file names, or another one. Such a hold counts where it refuses a request, and
//! never where it would let one through: there the session is one whose process is not known, as in
//! a home with no file. There is one exception. A command that starts a session, which any live
//! session may have sent, is not held up by one that the file holds under a process that runs
//! ([`Watched::runs_by_the_file`]), or every start of the daemon would refuse each launch until every
//! session had its next hook. What comes from the process that the file names is found by the climb and
//! refused, and who writes the file by hand gets a page by it already (`inbox/sender.rs`). But no page
//! starts a session, so this is new with the exception: a session that wrote another process into the file for
//! its own may launch one after the next start of the daemon, until its next hook. In everything else a
//! file can only add refusals. The first hook of the session after the
//! start that names its process takes the session back from whatever process the file named, since a
//! time of the file that lies after the start counts as the start; what comes from the process that
//! the file named is refused as the session's still, for as long as that process runs (`watch.rs`,
//! Every process that was named). Where the process that the file named ends before that hook, the
//! session ends `lost`, and its next event takes that back.
//!
//! A hook names its process by a header, which another process of the user may send as well, with a
//! process of its own choice: this file adds no way to pass for the person that a hook does not
//! give. Neither is a wall against a process of the user that means to pass for the person:
//! `holder.rs` says how far the tree of processes goes (The limits).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(test)]
use std::sync::{Mutex, PoisonError};

use hive_core::clock::Clock;
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{AskedOnce, Held, Hold, Nameless, Naming, OfTheSystem, Processes, Unnamed, Watched};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::harness::Role;
use crate::daemon::home::{NotOwn, create_own, held_by_none, read_own};
use crate::daemon::launched::keeper;
use crate::daemon::sources::{Process, Seen, Shown};

/// The name of the file in the home that keeps the watch.
pub const WATCH_FILE: &str = "watch.json";

/// The version of the form of [`WATCH_FILE`].
const VERSION: u32 = 1;

/// The most bytes of [`WATCH_FILE`] that a start reads: the entries of some thirty thousand
/// sessions.
const FILE_MOST: usize = 4 * 1024 * 1024;

/// How long a start asks the system of the processes that the file names, in milliseconds.
const ASK_FOR_MS: i64 = 1_000;

/// What [`WATCH_FILE`] holds (the module doc, Where it is kept).
#[derive(Debug, Serialize, Deserialize)]
struct KeptWatch {
    /// The version of its form.
    version: u32,
    /// The boot of the system in which it was written, where the system counts the time of a
    /// process from its boot (`launched::keeper::boot`).
    boot: Option<Uuid>,
    /// The sessions, each with the process of its harness.
    held: Vec<KeptHold>,
    /// Every process that was named as the harness of a session and that ran at the last look.
    #[serde(default)]
    named: Vec<KeptNaming>,
    /// The sessions whose last start named no harness.
    #[serde(default)]
    unnamed: BTreeMap<SessionId, Unnamed>,
    /// The time of the last end of each session whose hook named a process.
    #[serde(default)]
    reported: BTreeMap<SessionId, Timestamp>,
    /// How often a hook said that its harness names no process.
    #[serde(default)]
    nameless: Nameless,
}

/// One process of [`KeptWatch`] that was named as the harness of a session.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
struct KeptNaming {
    /// The session.
    session: SessionId,
    /// The id of the process.
    process: u32,
    /// The time at which the system made it, in the unit of `sources::Process`.
    made: u64,
    /// When the first hook that named it was fired, or the record that did was written.
    since: Timestamp,
    /// Whether a hook named it. A file of an earlier build does not say so, and the next hook does.
    #[serde(default)]
    by_a_hook: bool,
    /// When its last hook was fired, where that told an end of the session. A file of an earlier build does not say so
    /// either, and then the process counts as one that is in the session, until it tells an end.
    #[serde(default)]
    left: Option<Timestamp>,
}

/// One session of [`KeptWatch`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct KeptHold {
    /// The session.
    session: SessionId,
    /// The id of the process of its harness.
    process: u32,
    /// The time at which the system made that process, in the unit of `sources::Process`.
    made: u64,
    /// When the hook that named it first was fired, or the record that did was written.
    fired: Timestamp,
    /// Whether a record of the harness named it first, and not a hook.
    by_record: bool,
}

impl KeptHold {
    /// What the file keeps of `hold`, where it holds `session` under a process.
    fn of(session: SessionId, hold: &Hold) -> Option<Self> {
        let process = hold.held.process()?;
        Some(Self {
            session,
            process: process.id,
            made: process.made,
            fired: hold.fired,
            by_record: hold.record.is_some(),
        })
    }

    /// What a watch that starts at `now` holds of it before the system said anything of its
    /// process.
    fn hold(self, now: Timestamp) -> Hold {
        Hold {
            held: Held::Under(Process {
                id: self.process,
                made: self.made,
            }),
            fired: self.fired.min(now),
            found_gone: false,
            record: self.by_record.then_some(self.made),
            by_a_hook: false,
            untold: true,
            by_the_file: true,
        }
    }
}

/// Where a watch is kept, and how the file stands to it.
pub(super) struct Keeping {
    /// The file.
    path: PathBuf,
    /// The boot of the system.
    boot: Option<Uuid>,
    /// To which a read and a write that failed are said.
    said: Diagnostics,
    /// When the watch started, by the clock of the daemon.
    started: Timestamp,
    /// How far the read of the file that the daemon before left has come.
    read: Reading,
    /// Whether the file lags behind the watch.
    behind: bool,
    /// Whether the last write failed, and was said.
    failed: bool,
}

/// How far the read of the file that the daemon before left has come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reading {
    /// It was not tried yet.
    ToCome,
    /// The system refused it, which was said, and the next tick tries again.
    Refused,
    /// The file was read, or is known to be none, and is the watch's to write.
    Done,
}

/// Why the file does not read.
#[derive(Debug)]
enum Unread {
    /// The system refused the read, which says nothing of the file.
    Refused(io::Error),
    /// The file is no watch of this version, or not the user's own.
    NoWatch(String),
}

impl Watched {
    /// The watch that the daemons of `home` kept, with the sessions whose harnesses still run (the
    /// module doc, The start), which keeps what it holds in the home from now on. What it has to
    /// say goes to `said`.
    pub fn of_home(home: &Path, clock: &dyn Clock, said: &Diagnostics) -> Self {
        Self::kept_in(home, (Arc::new(OfTheSystem), keeper::boot()), clock, said)
    }

    /// [`Watched::of_home`], which asks `processes` what runs, in the boot `boot` of the system.
    pub(in crate::daemon) fn kept_in(
        home: &Path,
        (processes, boot): (Arc<dyn Processes>, Option<Uuid>),
        clock: &dyn Clock,
        said: &Diagnostics,
    ) -> Self {
        let now = clock.now();
        let mut watched = Self::new(processes).saying(said);
        watched.keeping = Some(Keeping {
            path: home.join(WATCH_FILE),
            boot,
            said: said.clone(),
            started: now,
            read: Reading::ToCome,
            behind: false,
            failed: false,
        });
        // Asked now, since a pause of the system or another time of its clock from here on would make its
        // start a later one.
        watched.system_started(now);
        watched.take_up();
        let until = now.unix_millis().saturating_add(ASK_FOR_MS);
        watched.ask_of_the_untold(&mut AskedOnce::default(), || {
            clock.now().unix_millis() < until
        });
        watched
    }

    /// Goes on as a watch that started at `started` and whose file in `home` the system did not let it read
    /// yet.
    #[cfg(test)]
    pub(in crate::daemon) fn could_not_read(&mut self, home: &Path, started: Timestamp) {
        self.keeping = Some(Keeping {
            path: home.join(WATCH_FILE),
            boot: None,
            said: Diagnostics::new().0,
            started,
            read: Reading::Refused,
            behind: false,
            failed: false,
        });
    }

    /// Reads the file that the daemon before left, where no read has passed yet, and holds each
    /// session that it names and that the watch does not hold, as one of which the system has not
    /// told ([`Watched::ask_of_the_untold`]). It keeps each process that the file names beside, also
    /// where a hook named another one since (`watch.rs`, Every process that was named). A session whose
    /// last start named no harness, by the file or by a hook since, stays held by none. A read that
    /// the system refuses is said once, and the next call tries again (the module doc, The start).
    pub(super) fn take_up(&mut self) {
        let Some(keeping) = (self.keeping.as_mut()).filter(|keeping| keeping.read != Reading::Done)
        else {
            return;
        };
        let read = read(&keeping.path);
        // It names no process, so it holds in every boot of the system.
        let nameless = (read.as_ref().ok())
            .and_then(Option::as_ref)
            .map_or_else(Nameless::default, |kept| kept.nameless);
        let kept = match read {
            Ok(None) => None,
            Ok(Some(kept)) if in_this_boot(kept.boot, keeping.boot) => Some(kept),
            Ok(Some(_)) => {
                // Another boot of the system: nothing that the file names runs.
                keeping.behind = true;
                None
            }
            Err(Unread::NoWatch(why)) => {
                keeping.said.say(format!(
                    "hive daemon: {} does not name the processes of the sessions, so each session is watched again from the next hook that names its process: {why}",
                    keeping.path.display()
                ));
                keeping.behind = true;
                None
            }
            Err(Unread::Refused(error)) => {
                if std::mem::replace(&mut keeping.read, Reading::Refused) == Reading::ToCome {
                    keeping.said.say(format!(
                        "hive daemon: the processes of the sessions in {} cannot be read now, and each tick tries again: {error}",
                        keeping.path.display()
                    ));
                }
                return;
            }
        };
        keeping.read = Reading::Done;
        let started = keeping.started;
        self.nameless.hooks = self.nameless.hooks.saturating_add(nameless.hooks);
        self.nameless.last = self.nameless.last.max(nameless.last);
        // What came before the file read is laid over what the file says, in the order of its times.
        let unjudged = std::mem::take(&mut self.unjudged);
        self.unnamed.clear();
        if let Some(kept) = kept {
            self.take_up_what_was_kept(kept, started);
        }
        for (fired, start) in unjudged.into_values() {
            self.started(&[start], None, fired);
        }
        for (session, fired) in std::mem::take(&mut self.unjudged_acts) {
            self.acts_unnamed(&[session], fired);
        }
    }

    /// Holds what `kept`, the file of the daemon before, says, beside what the hooks and the records said
    /// since the start at `started`.
    fn take_up_what_was_kept(&mut self, kept: KeptWatch, started: Timestamp) {
        // A file of an earlier build names no process but those that hold a session.
        let holding = kept.held.iter().map(|hold| KeptNaming {
            session: hold.session,
            process: hold.process,
            made: hold.made,
            since: hold.fired,
            by_a_hook: false,
            left: None,
        });
        for kept in holding.chain(kept.named) {
            let since = kept.since.min(started);
            let left = kept.left.map(|left| left.min(started));
            let naming = Naming {
                since,
                last: since,
                left,
                shown: Shown::Unsaid,
                by_a_hook: kept.by_a_hook,
            };
            let key = (kept.session, kept.process, kept.made);
            let naming = self.named.entry(key).or_insert(naming);
            naming.since = naming.since.min(since);
            naming.left = naming.left.max(left);
            naming.by_a_hook |= kept.by_a_hook;
        }
        for (session, at) in kept.reported {
            self.last_end(session, at);
        }
        for (session, mut kept) in kept.unnamed {
            kept.fired = kept.fired.min(started);
            let begun = self.begun.get(&session);
            if begun.is_some_and(|begun| *begun >= kept.fired) {
                continue;
            }
            self.unnamed.insert(session, kept);
            // Neither a hook nor a record that came since says that it runs in another process.
            if self.sessions.remove(&session).is_some() {
                self.changed();
            }
        }
        for kept in kept.held {
            (self.sessions.entry(kept.session)).or_insert_with(|| kept.hold(started));
        }
    }

    /// Asks the system of each process that the file named and of which it has not answered since
    /// the start, while `more` says so, and lets go of each session whose process is gone or can be no
    /// harness, which ends nothing (the module doc, The start). A session whose question failed, or
    /// that it did not come to, stays as it is.
    pub(super) fn ask_of_the_untold(&mut self, asked: &mut AskedOnce, more: impl Fn() -> bool) {
        let Self {
            processes,
            sessions,
            named,
            keeping,
            ..
        } = self;
        let mut misnamed = Vec::new();
        sessions.retain(|session, hold| {
            let Some(process) = hold.held.process().filter(|_| hold.untold && more()) else {
                return true;
            };
            let holds = match asked.of(&**processes, process.id) {
                Seen::Unanswered => return true,
                Seen::Runs(runs) if runs == process => match asked.role(&**processes, process) {
                    Role::Untold => return true,
                    Role::Harness => {
                        let key = (*session, process.id, process.made);
                        if let Some(naming) = named.get_mut(&key)
                            && naming.shown == Shown::Unsaid
                        {
                            naming.shown = asked.shown(&**processes, process);
                        }
                        true
                    }
                    Role::Other => {
                        misnamed.push((*session, process));
                        false
                    }
                },
                Seen::Runs(_) | Seen::Gone | Seen::Refused => false,
            };
            hold.untold = false;
            if !holds {
                named.remove(&(*session, process.id, process.made));
                if let Some(keeping) = keeping {
                    keeping.behind = true;
                }
            }
            holds
        });
        // The others that the file named hold no session, and count as a session's all the same.
        named.retain(|&(session, id, made), naming| {
            if naming.shown != Shown::Unsaid || !more() {
                return true;
            }
            let process = Process { id, made };
            match asked.of(&**processes, id) {
                Seen::Unanswered => true,
                Seen::Runs(runs) if runs == process => {
                    match asked.role(&**processes, process) {
                        Role::Untold => {}
                        Role::Harness => naming.shown = asked.shown(&**processes, process),
                        Role::Other => misnamed.push((session, process)),
                    }
                    true
                }
                Seen::Runs(_) | Seen::Gone | Seen::Refused => false,
            }
        });
        for (session, process) in misnamed {
            self.is_misnamed(session, process);
        }
    }

    /// When the daemon started, where the file that the one before left has not read yet.
    pub(super) fn unread_since(&self) -> Option<Timestamp> {
        let keeping = self.keeping.as_ref()?;
        (keeping.read != Reading::Done).then_some(keeping.started)
    }

    /// Says that the process of a session changed, or that it let go of one: the file lags behind
    /// until [`Watched::keep`] writes it.
    pub(super) fn changed(&mut self) {
        if let Some(keeping) = &mut self.keeping {
            keeping.behind = true;
        }
    }

    /// Writes the file of the home where it lags behind what the watch holds (the module doc, When
    /// it is written). A write that fails is said, once until one passes, and the next call tries
    /// again. A watch in memory alone writes nothing, nor does one that has not read yet what the
    /// daemon before left.
    pub(super) fn keep(&mut self) {
        let Some(keeping) = (self.keeping.as_mut())
            .filter(|keeping| keeping.behind && keeping.read == Reading::Done)
        else {
            return;
        };
        let kept = KeptWatch {
            version: VERSION,
            boot: keeping.boot,
            held: (self.sessions.iter())
                .filter_map(|(session, hold)| KeptHold::of(*session, hold))
                .collect(),
            named: (self.named.iter())
                .map(|(&(session, process, made), naming)| KeptNaming {
                    session,
                    process,
                    made,
                    since: naming.since,
                    by_a_hook: naming.by_a_hook,
                    left: naming.left.filter(|_| naming.is_out()),
                })
                .collect(),
            // One whose harness ended since says nothing more, though no tick forgot it yet.
            unnamed: (self.unnamed.iter())
                .filter(|(_, start)| start.over.is_none())
                .map(|(&session, start)| (session, start.clone()))
                .collect(),
            reported: self.reported.clone(),
            nameless: self.nameless,
        };
        match write(&keeping.path, &kept) {
            Ok(()) => {
                keeping.behind = false;
                keeping.failed = false;
            }
            Err(error) => {
                if !std::mem::replace(&mut keeping.failed, true) {
                    keeping.said.say(format!(
                        "hive daemon: the processes of the sessions are not kept in {}, so after a restart a session may be watched again only from the next hook that names its process, and the next tick tries again: {error}",
                        keeping.path.display()
                    ));
                }
            }
        }
    }
}

/// How often a hook said that its harness names no process, as the file of `home` keeps it, for `hive doctor`: none
/// where the file is not there or does not read, which the daemon says at its start.
pub fn nameless(home: &Path) -> Nameless {
    let kept = read(&home.join(WATCH_FILE)).ok().flatten();
    kept.map_or_else(Nameless::default, |kept| kept.nameless)
}

/// Whether what a file wrote in the boot `kept` names processes of the boot `now` (the module doc,
/// A restart of the system). Linux names each boot, and one that it does not name is no boot of a
/// file; the other systems name none, as the times of their processes tell the boots apart.
pub(super) fn in_this_boot(kept: Option<Uuid>, now: Option<Uuid>) -> bool {
    kept == now && (now.is_some() || !cfg!(target_os = "linux"))
}

/// Reads the file at `path`: `None` where there is none, and why where it does not read. Its reader
/// follows no link, waits for no other program, and takes the file only where it is the user's own
/// (`home.rs`, The readers).
fn read(path: &Path) -> Result<Option<KeptWatch>, Unread> {
    /// The version alone, which every version of the file states.
    #[derive(Deserialize)]
    struct Stated {
        version: u32,
    }

    let bytes = match read_own(path, FILE_MOST) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(match NotOwn::of(&error) {
                Some(why) => Unread::NoWatch(why.to_string()),
                None => Unread::Refused(error),
            });
        }
    };
    let not = |error: serde_json::Error| Unread::NoWatch(error.to_string());
    let Stated { version } = serde_json::from_slice(&bytes).map_err(not)?;
    if version != VERSION {
        return Err(Unread::NoWatch(format!(
            "it is of the version {version}, and this build reads the version {VERSION}"
        )));
    }
    serde_json::from_slice(&bytes).map(Some).map_err(not)
}

/// Writes `kept` as the file at `path`: whole beside its place, readable by its owner alone, and
/// moved onto it. Nothing of it is synced to the disk, and where another program holds the file, the
/// write fails and does not wait for it (the module doc, When it is written).
fn write(path: &Path, kept: &KeptWatch) -> io::Result<()> {
    let text = serde_json::to_vec(kept).map_err(io::Error::other)?;
    let beside = path.with_extension("json.new");
    held_by_none(&beside)?;
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = create_own(&beside)?;
    file.write_all(&text)?;
    drop(file);
    passed(path, Step::Beside);
    held_by_none(path)?;
    fs::rename(&beside, path)?;
    passed(path, Step::Moved);
    Ok(())
}

/// A step of a write of the file, at which a test ends the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// The file is written beside its place.
    Beside,
    /// It was moved onto its place.
    Moved,
}

/// The files at a step of whose next write a test ends the daemon. Each test has a home of its own,
/// so the tests that run at one moment do not meet here.
#[cfg(test)]
static ENDS_AT: Mutex<Vec<(PathBuf, Step)>> = Mutex::new(Vec::new());

/// Ends the job that writes the file at `path` where a test ends the daemon at `step`; nothing
/// otherwise.
fn passed(path: &Path, step: Step) {
    #[cfg(test)]
    {
        let ends = {
            let mut ends_at = ENDS_AT.lock().unwrap_or_else(PoisonError::into_inner);
            let before = ends_at.len();
            ends_at.retain(|(file, at)| file != path || *at != step);
            ends_at.len() < before
        };
        assert!(!ends, "the daemon of the test ends at {step:?}");
    }
    #[cfg(not(test))]
    let _ = (path, step);
}

#[cfg(test)]
mod tests;
