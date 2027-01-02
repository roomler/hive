//! The watch of the harnesses: a session whose harness is gone, and that never reported its end,
//! ends `lost`.
//!
//! A hook may name the process of the harness that ran it, by the header [`HARNESS_PROCESS`]: its
//! id on the node, in decimal digits. The shim sends it where the harness names its process to its hooks. A hook
//! that names none holds no session, and says of one that another hook named a harness of that it goes on in
//! another process (A start that names no harness, An act that names no harness). A session that only such hooks
//! name, with no record and no transcript that moves, ends `lost` once its last event, and the last take of it,
//! lie a day before the clock of the daemon (`unseen.rs`). The job of a hook that names one, on the thread of
//! the writer of the store (`hub.rs`), watches that process for each session that the events of the
//! hook name ([`Watched::watch`]), as the system names it then: by its id and the time at which the
//! system made it (`sources::Process`), so that a later process that the system gives the same id
//! is not taken for the harness.
//!
//! # The order of the hooks
//!
//! The hooks of a harness reach the daemon in any order, and a hook of an earlier process of the
//! harness may come after the hook of a new process that took the session up again. A hook that
//! comes before the hook that named what the watch holds of a session changes nothing of it
//! (`Watched::follows`). What the system says of the two processes orders them first: a hook of a
//! process that the system says runs takes the session from a process that it does not say runs,
//! and a hook of a process that it does not say runs changes nothing of a session held under one
//! that runs, whatever their stamps say. So a session that a new process of the harness took up
//! again after the earlier one ended stays watched in the new process while it runs, whatever the
//! order in which the hooks of the two come and whatever their stamps say, as where the clock of
//! the node was set back between them, where the system answered of the new process at its hook.
//! Where the question of the new process failed there, the watch holds the session under it as
//! unanswered (below), and a late hook of the earlier process, fired before the hook of the new
//! one and taken after it, changes nothing as well. Where the system refused that question, the
//! hook of the new process takes the session out of the watch (below), and such a late hook then
//! holds it as gone, as it holds the first hook of a harness that ended, so the ticks end it
//! `lost`: the watch reads a refusal as gone, as the tick does (The tick).
//!
//! The stamps order two hooks only where the system does not: two hooks that name one id, which the
//! system cannot tell apart, but where the question of the hook that the watch follows failed
//! (below), and the hooks of two processes that both run, or neither of which runs. Beside the
//! process of a session, the watch keeps the time at which the hook that named it was fired: the
//! time of its stamp (`stamp.rs`), or the time at which the daemon took a hook with none. In those
//! cases a hook changes what the watch holds only where it was fired at or after that time. The
//! wall clock orders those cases alone, and it can be set back
//! (`hive_core::clock::Clock`): there a clock set back between two hooks by more than the time
//! between them, or a hook with no stamp, which is taken as fired when the daemon took it, can be
//! taken in another order than the one in which the harness fired them. A hook names its process by
//! its id alone, so where the system gave that id to another process before the job of the hook,
//! the watch may take that process for the harness.
//!
//! A hook that comes after the one before it changes the watch as the system names its process.
//! Where the system says that the process is gone, the session is held as gone, whether the watch
//! held it before, as at a hook that reached the daemon after its harness ended, or not, as at the
//! first hook of a harness that ended before its job. Where the system refuses the question, or the
//! question fails (`sources::Seen`), a session that the watch holds under the same process stays
//! under it, which the next tick asks of again. Where the system refuses the question, a session
//! that the watch holds under another process, which the system does not say runs, is watched no
//! more, since the process that it watched is no longer its harness, and one that it does not hold
//! is not watched. Where the question fails, the watch holds such a session, and one that it does
//! not hold, under the process of the hook as unanswered, with the time of the hook: no tick finds
//! it gone, and the system does not say that it runs, so a hook of another process that the system
//! says runs takes it, and one of another process that it does not say runs, fired before that
//! time, changes nothing of it. A hook of the same process that the system answers of, that it
//! runs or is gone, takes it whatever their stamps say, since the system said nothing of that
//! process at the hook that the watch follows. A session whose every hook after the last that the
//! system answered of failed its question is so watched no more: it ends `lost` at no tick, until a
//! hook that the system answers of moves it.
//!
//! # A start that names no harness
//!
//! A session goes on in another process where the person takes it up again. The hook of that start names
//! its process, or it names none that can be a harness: one of a harness that names no process, one that
//! waited in the spool without the word of its process (below), and one of a harness that another program
//! runs (Which process can be named). The process that the watch held before says nothing of the session
//! from then on, so the watch lets go of it ([`Watched::started`]): the session has no process that is
//! known, and the end of the earlier one is not its end. The earlier process still counts as one of the
//! session for as long as it runs (Every process that was named). A start that names a process of which the
//! system does not tell changes nothing here either, so the session stays known by an earlier process that
//! runs.
//!
//! The spool may give such a start late, after a later hook of the process that the watch follows. It counts all
//! the same: that process may be the one that started then, or one of before it whose own start nobody named
//! either, and nothing says which. It changes nothing only where the last start that named its harness is not
//! older than it. Neither does an input that the hub took once with its process and that comes again without it.
//!
//! The first start of a session, where the watch knows of no process before it, is no such start: nothing
//! ran the session then, so the first hook or record that names the session holds it.
//!
//! The watch keeps that the last start named none, with its time and with the processes that were first named
//! for the session before it. The harness that nobody named may still run while an earlier one goes on, and the
//! record of an earlier one names the session also after it was killed. So no hook and no record holds the
//! session again, but where a later start names its harness. That is so too for a process that nothing had named
//! for the session: it may be the one that started then, where the daemon was down, or one that ran the session
//! before that and whose start waited as well.
//!
//! The end of the session that comes after that start takes away what the watch kept of it. But a session
//! that is lost goes on with its next event, so that end takes nothing away. Nor does one whose hook names a
//! harness ([`Watched::reported_end`]): it is not the end of the one that nobody named, since an earlier harness
//! ends and the session may go on in the later one, beside a third that ran it before as well. One that names no
//! process does, and where a hook of its command reported it live, it does so too where the session went on in an
//! earlier harness since (An act that names no harness). The watch forgets the start as well where the tree holds no
//! such session at two ticks in a row and no earlier process runs. The record of an earlier process that was killed
//! stands, so the watch spends that of each process that is gone, while it keeps the start and as it forgets it (The
//! records): a session that goes on is not ended by it. The home keeps no spent record, so a daemon that starts again
//! after the start was forgotten may end a session that went on once more.
//!
//! A start may come by the spool alone: one that was fired while the daemon was down, or that the daemon did
//! not take in time. Its frame says the process of the harness by its id and by the time at which the system made
//! it, or that the harness named none (`spool.rs`), and it counts as a hook that comes live. Where another process
//! has that id by then, the one of the frame is gone. The frame of an earlier build does not say it, and nor
//! does one whose shim got no answer of the system. A start in such a frame names none, whatever ran it, so a
//! session that was taken up again by it is not known until the next start, whatever its harness does, or until an
//! end that names no process. It is so too where a harness names no process and its record alone does.
//!
//! Nothing holds such a session, and a harness may wait in it all the same, as for the answer of a person who
//! is away. So no silence ends it, of an hour or of a day, while a process that was named for it runs
//! ([`Watched::may_wait`]), one of before that start too: the person may have taken the session up again
//! inside that very process, and nothing says so. So a session that is over stays open for as long as such a
//! process runs, though it may run another session by now. Once none of them runs the silence ends it, and no
//! tick does before, since nobody says whether the harness that nobody named still runs. While the file of the
//! home does not read, the watch knows neither such a start nor the processes that it names, so the silence ends
//! a session whose process nothing has named since the daemon started.
//!
//! The times at which the hooks were fired order the starts. Where the clock was set back after a start that
//! named its harness, the time of that start lies after the clock of the daemon, and a later start would count
//! as an earlier one. So such a time counts no more ([`Watched::clock_is_at`]). A start that the daemon takes
//! only once its clock has passed that time again still counts as the earlier one. Where the clock was set back
//! after a start or an act that named no harness, the next hook of the session that comes live is the later one all
//! the same ([`Watched::come_live`]).
//!
//! Two things make such a session known although the harness that nobody named may still run. A start that
//! names its harness does, whatever runs beside it. And an end that names no process forgets the start, whoever
//! reported it: an earlier harness by the spool, or one of two that nobody named. The next act of the harness
//! that nobody named says that it still runs (An act that names no harness).
//!
//! The home keeps such a start and the processes of before it (`watch/kept.rs`), so that a daemon that starts
//! again takes the next hook or record of an earlier process for no more than the one before it did.
//!
//! # An act that names no harness
//!
//! A harness names its process in every hook that it runs as a command, or in none. So such a hook that
//! names no process, or one that can be no harness, comes from another harness than the one that an earlier hook
//! of the session named. The harness that sent it runs the session, whatever start or end was last,
//! so this act counts as a start that names none ([`Watched::acts_unnamed`]): the session is not known until the
//! next start that names its harness.
//!
//! It says so only where a hook named a harness of the session that still runs, and not where a record alone
//! did. A person whose harness names no process in its hooks keeps a session that its record makes known.
//!
//! A session that Hive launched is known by the record of its keeper too (`watch/keepers.rs`), whatever the hooks
//! say. That record names the harness that Hive started and none that runs the session beside it. So once a hook
//! says that such a one does, the record makes the session known no more, until the end of that one or the next
//! start that names its harness ([`Unnamed::says_so`]). A start of the spool whose frame does not say its process may
//! be of the harness that Hive started, and leaves the session known, so a daemon that starts again refuses nothing
//! of the person.
//!
//! What names no process whoever sent it says nothing. The command of the status line names none, and setup
//! writes it into each profile. The harness posts some hooks itself with the key of the hooks (`hook_key.rs`): in
//! the form `http` those of every point but the start of a session and the points that a rule can close, whose
//! commands name the process, and in a session that Hive launched the second hook of a firing (`twins.rs`). A
//! hook of the spool whose frame does not say that its harness named none may be of the harness that named
//! itself.
//!
//! A hook of such a harness that reports the end of the session is no such act: that harness is gone. So the record
//! of a keeper makes the session known again at once, and so does the next hook or record of an earlier harness,
//! whether a tick came between them or not ([`Watched::ends_unnamed`]). An end that the harness posts itself,
//! or that comes by the spool in a frame that does not say its process, may be of another one, so it takes the start
//! away only where the session is still over at a tick. A harness that was killed reports no end: its start stands
//! until the next one that names its harness, or until the end of the session.
//!
//! What such a harness does after a start that names another is so open until its next hook of these. The harness
//! does not wait for the hook of a call of a tool, so what the first call after that start does at once may come
//! before it. Open too is what a program does that it started before that start, and what it does where its
//! hook waited in the spool in the frame of an earlier build. So is what a harness does that names no process of
//! its own and inherits the id of another system from its environment, as `WSLENV` may hand `CLAUDE_PID` from
//! Windows into WSL: the system says that no such process runs, and a start or an act of a process that is gone
//! changes nothing.
//!
//! # How often it happens
//!
//! Each version of Claude Code that was tried names its process to every hook. One that does so no more would leave
//! every session unknown, and the person refused in every terminal. So the watch counts the starts whose hook says
//! that its harness names no process, or names one that can be no harness, and the first such act in each session of
//! which a hook named a harness ([`Watched::none_named`]). The home keeps the count and the time of the last one
//! ([`Nameless`]), over a restart of the system as well.
//!
//! # The records
//!
//! Claude Code keeps a record of each of its live processes in the profile, which names the
//! process, the time at which the system made it, and the session that it runs
//! (`hive_claude::sessions`). The part of the importer reads the records of the profiles whose
//! transcripts it follows at each of its ticks, keeps those of the processes of this node, and
//! hands them to the hub with its look (`import.rs`, `quiet.rs`). On the tick of the ends, before
//! it looks, the hub watches the process of each record whose session the tree holds the start of
//! and no end of, and that Hive did not launch, as the job of a hook watches the process that the
//! hook names ([`Watched::watch_record`]), as written at the last write of the record. So a
//! session that no hook names, as one that the importer alone knows, ends `lost` once the process
//! of its record is gone, at the last time that it showed life, as one whose hook named its process
//! does.
//!
//! A process id is given again once its process ends, and a record outlives a process that was
//! killed. A record names the time at which the system made its process, so a process of its id
//! that the system made at another time is another one: the session is held as gone, and the ticks
//! end it. A record that a process removed as it ended clean is no longer read, and the watch, which
//! held the session under that process, finds it gone. A folder of records may be shared between
//! machines, and a record of a process of another machine says nothing of the processes of this
//! one: the part passes it over, and its session ends by what this node sees of it, or as a quiet
//! one. Where the form of the time of a record is not known for the system, on Linux and macOS for
//! now, the reader skips every record and counts it, and the hub says the count: the sessions end
//! as quiet ones (`quiet.rs`). So does a session whose record and process were gone before the
//! daemon came back, as after a restart: it has neither record nor hook.
//!
//! A record that ended its session is spent for it. Once the keeper kept the end `lost` that the
//! job of the tick wrote for a session held under a process, by a hook or by a record, the record
//! of that process, its id and the time at which the system made it, holds that session no more
//! ([`Watched::ended`]): a record outlives a killed process, and a line that takes the loss back,
//! as where the import runs behind or where the session goes on on another machine that shares the
//! profile, whose record this node passes over, would otherwise be ended again by it two ticks
//! later, after each such line. A session taken back so ends by the record of a process of this
//! node that runs it, where the harness took it up again here, or as a quiet one. The watch keeps
//! the processes so spent, one for each session that it ended and one for each record that a start
//! which named no harness left behind, until the daemon stops.
//!
//! A process runs the session that its record names now. The harness writes the record of a process
//! again when the process goes on in another session, as after `/clear` or `/resume`, so a session
//! that the watch holds by the record of a process that names another session now is no longer run
//! by it, and the watch lets go of it ([`Watched::moved_on`]): a later hook of it names its process
//! again, a record of a process that runs it holds it, and otherwise it ends as a quiet one. A
//! session that the watch holds by a hook, the last that named its process, is not let go on the
//! word of a record alone: a record that the harness has not yet written again would let go of a
//! live session at each tick. Such a session ends `lost` once its process is gone, as one that no
//! record names.
//!
//! # The tick
//!
//! On the tick of the ends (`listen.rs`) the hub looks at what it watches
//! ([`Hub::lose_gone`](super::hub::Hub::lose_gone), [`Watched::look`]) and hands what it found to a
//! job of the writer of the store, which runs after the jobs of the hooks that came before it, and
//! changes the watch under the lock that those jobs change it under. So the job sees what each
//! hook before it did, though the projections of the hub may not hold it yet:
//!
//! - A session whose end the tree holds, or whose start it does not hold, is watched no more: the
//!   projections of the hub name it, and the job lets go of it where the tree as the writer sees it
//!   says the same.
//! - A session whose harness the system says is gone (held as gone, no process of its id runs, or
//!   one that ended, or a later process under its id, or the system refuses its id) at this tick,
//!   and said so at the tick before in the same process, ends with the end `lost` that the ingest
//!   writes (`Ingest::lost`), at the last time that the session showed life as the tree of the
//!   writer holds it, and not at the time of the daemon's clock, in its run and under its agent,
//!   where the job still finds it held under that process or held as gone. A hook whose job ran
//!   between the look and the job of the tick, and moved the session to a process that runs, keeps
//!   it from the end ([`Watched::still`]).
//!
//! The first tick that finds the harness of a session gone ends nothing: it marks the session, and
//! a hook that moves the session to another process takes the mark away. So a hook of a new process
//! of the harness that was fired before that tick, and whose job runs after the job of that tick,
//! has a whole tick to move the session to its process. One whose job runs after the job of the
//! next tick finds the session ended `lost` at its last sign of life before that hook, and the
//! hook takes the end back where it says that the session went on, as a resume does; otherwise
//! the next act of the new process takes it back. A session whose harness went, held
//! under its process or as gone, is shown as running at most two ticks after it went, and longer
//! only in three cases. A tick whose question of the system fails does not find the harness gone,
//! and the two ticks that end the session are the next two that find it gone. A tick whose job the
//! keeper does not take or keep ends nothing (below). And a hook that moves a session that a tick
//! found gone to another process that is gone as well, as the late first hook of another process
//! of the harness that ended too, fired after the hook that named the process that the watch
//! holds, takes the mark away as well, and the two ticks after that hook end the session: where it
//! comes after the first tick that found the session gone, the session ends at the third.
//!
//! Once the keeper keeps the job, the watch lets go of each session that the job ended so
//! ([`Watched::ended`]), unless a hook took it up again after the end, and the next tick lets go of
//! any other session that ended. A tick whose job the keeper did not take or keep, as a job that
//! failed after it ended one session, whose end the store then rolled back, leaves every session as
//! the job found it, marked, so the next tick that finds it gone ends it. The system answered of
//! the harness of each session that the watch holds under a process, so a refusal of the question
//! of its id says that the harness ended and the system gave its id to a process of another user:
//! the harness is gone. A question of the system that failed at a tick, as a read of `/proc` with
//! too many files open, is no answer: the session stays under its process, and the next tick asks
//! again. One that failed at a hook holds the session as The order of the hooks says, and no tick
//! asks of a session held as unanswered. An end that the harness reported stands over the end
//! `lost` whenever it comes, and a later act of the session takes it back, as the tree reads every
//! end that Hive presumed. The end is at the last sign of life of the session and not at the time
//! of the tick: what the harness did after its last event no source saw, and the ticks that it took
//! the daemon to find it gone, a question of the system that failed among them, are no time of the
//! session. So a line of its transcript that the importer reads after the end, at a later time, as
//! where the import runs behind by more than the two ticks, takes the end back. Once the end was
//! kept, the watch let go of the session, and the record of the process that the job ended it under
//! is spent for it (The records): where a record of a process of this node that runs the session
//! names it, the watch takes the session up again by that record and ends it once that process is
//! gone; otherwise the session ends as a quiet one does (`quiet.rs`), once a whole look finds it
//! read to its end and the line lies an hour before the clock of the daemon. Each end is at the
//! last line that the log holds then, and the watch ends the session by a gone record once at most.
//!
//! # Every process that was named
//!
//! What the watch follows of a session is one process, and a hook moves it: any program of this user
//! can send a hook, and one that names another process, or that reports the end of the session,
//! moves the watch away from the process that runs it. Whose a connection is (`holder.rs`) is judged
//! by more than that. Beside the session it follows, the watch keeps every process that a hook, a
//! record, the file of the home (Over a restart) or a keeper (`watch/keepers.rs`) ever named as the
//! harness of a session, with that session, for as long as the process runs (`Watched::named`), and the
//! keeper itself for as long as that runs. What a keeper named counts also before the first hook of its session. A
//! later hook adds a process and takes none away, whatever the order of the two, and so does the end
//! of the session. A record adds the process that it names also where the session ended or where Hive
//! launched it, which the watch follows by no record. Each look of the tick drops the processes that
//! no longer run, by their ids and their times, and keeps one whose question failed. So
//! [`Watched::harnesses`] is what the watch follows with what it keeps. The file of the home keeps
//! them too, each with the time of the first hook or record that named it, so a restart forgets none.
//!
//! # Which process can be named
//!
//! A hook, a record, the file of the home and a keeper name a process that can be a harness
//! (`harness.rs`), or they name none. One that runs another program, as the terminal of the person or
//! the first process of the system, would make everything below it a session's. So the hook is taken
//! for its events, and the watch stays as it is, as after a hook that names no process: a session of
//! which nothing else named a process has no known one ([`Watched::knows`]). The diagnostics say so
//! once for each process and session, for as long as the process runs. An entry of the file that
//! names such a process, as an earlier build of Hive wrote one, is let go of at the start and leaves
//! the file.
//! Where the system says that the process runs and not which program it runs, the question of it was
//! not answered, and the session is held as unanswered: its process is not known either.
//!
//! # A session with more rights than the daemon
//!
//! The person may run a harness with more rights than the daemon has, as in the terminal of an
//! administrator. The system then says when the process was made and which program it runs, and
//! refuses the daemon its environment, and that of everything that it starts (`sources::shown`). So
//! a sender that the climb does not place, and whose environment does not read, may be that
//! session's. The watch asks this of each process as it is named, once, and keeps the answer beside
//! it (`Watched::named`); one whose question failed is asked again at each tick. While a process
//! runs that is refused, [`Watched::closed`] names it with its session, and `inbox/sender.rs` judges
//! the sender by it.
//!
//! # Over a restart
//!
//! The watch lives in the memory of the daemon, and the home keeps the process of each session that it
//! holds under one (`watch/kept.rs`). A daemon that starts asks the system of each, and holds again the
//! sessions whose processes still run, before it serves; it holds one whose question fails under its
//! process as well, and asks again at each tick. A session so held is held by the file alone until a
//! hook or a record of the harness names its process, and the watch says so
//! ([`Watched::by_the_file_alone`]). A session whose harness ended before the daemon came back is not
//! held, and stays as it was last seen until it ends as a quiet one or as one that nothing sees. A hook
//! taken from the spool holds its session as one that comes live does, where its frame says the
//! process.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use hive_claude::sessions::Record;
use hive_core::id::SessionId;
use hive_core::spine::SessionEnd;
use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::diagnostics::Diagnostics;
use super::harness::{self, Role};
use super::launched::keeper;
use super::sources::{self, Process, Seen, Shown};
use super::spool::Named;

mod keepers;
mod kept;
pub mod ran;

#[cfg(test)]
pub(crate) use keepers::tests::{record_of, record_under, write_reach, write_record};
pub use kept::{WATCH_FILE, nameless};

/// The header that names the process of the harness that ran a hook: its id on the node, in
/// decimal digits without a sign or a leading zero.
pub const HARNESS_PROCESS: &str = "Hive-Harness-Process";

/// A header [`HARNESS_PROCESS`] that does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadProcess(pub String);

impl fmt::Display for BadProcess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the header {HARNESS_PROCESS} does not read: {}", self.0)
    }
}

impl std::error::Error for BadProcess {}

/// The id of the process of the harness that the headers of a request name, `None` where they name
/// none. A header given twice, or one that is no id of a process as the module doc writes it,
/// does not read.
pub fn harness_process(headers: &[(&str, &str)]) -> Result<Option<u32>, BadProcess> {
    let mut given = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(HARNESS_PROCESS))
        .map(|(_, value)| *value);
    let text = match (given.next(), given.next()) {
        (None, _) => return Ok(None),
        (Some(_), Some(_)) => return Err(BadProcess("it is given twice".to_owned())),
        (Some(text), None) => text,
    };
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits || text.starts_with('0') {
        return Err(BadProcess(
            "it is no id of a process in decimal digits".to_owned(),
        ));
    }
    text.parse()
        .map(Some)
        .map_err(|_| BadProcess("it is no id that a process has".to_owned()))
}

/// What the system says of the processes that the hub watches.
pub trait Processes: Send + Sync {
    /// What the system says of the process of the id `id` (`sources::seen`).
    fn process(&self, id: u32) -> Seen;

    /// Whether `process`, which runs, can be the harness of a session (`harness.rs`).
    fn role(&self, process: Process) -> Role;

    /// Whether the system shows the daemon the environment of `process`, which runs
    /// (`sources::shown`).
    fn shown(&self, process: Process) -> Shown;

    /// Whether `process`, which runs, can be the keeper of the session of `harness`: it runs the program of Hive, is
    /// not the daemon, and started the harness (`harness.rs`). No where nobody says.
    fn can_keep(&self, process: Process, harness: Process) -> bool {
        let _ = (process, harness);
        false
    }

    /// How long ago the system started (`sources::up_for`), or `None` where nobody says.
    fn up_for(&self) -> Option<Duration> {
        None
    }
}

/// The system's own processes.
#[derive(Clone, Copy, Debug, Default)]
pub struct OfTheSystem;

impl Processes for OfTheSystem {
    fn process(&self, id: u32) -> Seen {
        sources::seen(id)
    }

    fn role(&self, process: Process) -> Role {
        harness::of_the_system(process)
    }

    fn shown(&self, process: Process) -> Shown {
        sources::shown(process)
    }

    fn can_keep(&self, process: Process, harness: Process) -> bool {
        harness::can_keep(process, harness)
    }

    fn up_for(&self) -> Option<Duration> {
        sources::up_for()
    }
}

/// The process that a hook names as that of its harness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Called {
    /// Its id.
    id: u32,
    /// The time at which the system had made it as the hook ran, and the boot of the system in which that was,
    /// where the hook says it: the frame of the spool does (`spool.rs`), and the header of a hook that comes live
    /// does not.
    made: Option<(u64, Option<Uuid>)>,
}

impl Called {
    /// Its id.
    pub fn id(self) -> u32 {
        self.id
    }
}

impl From<u32> for Called {
    fn from(id: u32) -> Self {
        Self { id, made: None }
    }
}

impl Called {
    /// The process as the frame of the spool names it, with the boot of the system that it states.
    pub fn framed(Process { id, made }: Process, boot: Option<Uuid>) -> Self {
        Self {
            id,
            made: Some((made, boot)),
        }
    }
}

/// The harness of a session, as the watch holds it (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// The process of the harness, as the system named it when a hook named it.
    Under(Process),
    /// The process of this id, which a hook named, and which the system said was gone.
    Gone(u32),
    /// The process of this id, which a hook named, and whose question failed: unanswered. No tick
    /// finds it gone, and the watch keeps it for the time of that hook, before which a hook of a
    /// process that the system does not say runs changes nothing (the module doc, The order of the
    /// hooks).
    Unanswered(u32),
}

impl Held {
    /// The id of the process that a hook named.
    fn id(self) -> u32 {
        match self {
            Self::Under(process) => process.id,
            Self::Gone(id) | Self::Unanswered(id) => id,
        }
    }

    /// The process that it holds the harness under, where the system named it.
    fn process(self) -> Option<Process> {
        match self {
            Self::Under(process) => Some(process),
            Self::Gone(_) | Self::Unanswered(_) => None,
        }
    }

    /// Whether `next` holds the harness in the process that this holds it in: the same process,
    /// or the process of this held as gone. A process under an id held as gone is a later one, and
    /// a hold as unanswered is in the same process as none.
    fn same_process(self, next: Self) -> bool {
        match (self, next) {
            (Self::Under(was), Self::Under(now)) => was == now,
            (Self::Under(was), Self::Gone(id)) => was.id == id,
            (Self::Gone(was), Self::Gone(id)) => was == id,
            (Self::Gone(_), Self::Under(_))
            | (Self::Unanswered(_), _)
            | (_, Self::Unanswered(_)) => false,
        }
    }
}

/// What the watch holds of a session (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Hold {
    /// Its harness.
    held: Held,
    /// When the hook that named the harness was fired: the time of its stamp, or the time at
    /// which the daemon took a hook with none.
    fired: Timestamp,
    /// Whether the last tick found the harness gone, in the process in which it holds it.
    found_gone: bool,
    /// The time at which the system made the process, as the record that named it last says, where
    /// a record and not a hook did ([`Watched::ended`], [`Watched::moved_on`]).
    record: Option<u64>,
    /// Whether a hook named this very process for the session since the start, whatever named it last
    /// ([`Watched::hooked`]).
    by_a_hook: bool,
    /// Whether the daemon before kept it, and the system has not answered of its process since the
    /// start (`watch/kept.rs`, The start).
    untold: bool,
    /// Whether the file of the home alone names its process: no hook and no record of the harness
    /// has named it since the start ([`Watched::by_the_file_alone`]).
    by_the_file: bool,
}

/// A process under which the watch ended a session (the module doc, The records): its id, and the
/// time at which the system made it where the watch knew it.
type Spent = (u32, Option<u64>);

/// What the watch held of a session as the job of the tick ended it `lost` ([`Watched::ending`]),
/// which [`Watched::ended`] takes once the keeper kept the job.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lost {
    /// The session.
    session: SessionId,
    /// What the watch held of it then.
    hold: Hold,
}

/// What the tick found in the watch ([`Watched::look`]).
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Looked {
    /// The sessions that the projections of the hub say the watch is done with.
    pub done: Vec<SessionId>,
    /// The sessions whose harness this tick and the tick before found gone, each as the watch held
    /// it.
    pub gone: Vec<(SessionId, Held)>,
}

impl Looked {
    /// Whether it found nothing.
    pub fn is_empty(&self) -> bool {
        self.done.is_empty() && self.gone.is_empty()
    }
}

/// The sessions that the hub watches, each with the harness that it holds for it.
pub struct Watched {
    processes: Arc<dyn Processes>,
    /// The earliest start of the system that it was told ([`Watched::system_started`]).
    system_started: Option<Timestamp>,
    /// The sessions that a hook named since the system started ([`Watched::hears`]).
    heard: BTreeSet<SessionId>,
    sessions: BTreeMap<SessionId, Hold>,
    /// The processes under which it ended each session, and those that were gone while the last start of
    /// one named no harness: their records hold the session no more.
    spent: BTreeMap<SessionId, BTreeSet<Spent>>,
    /// The sessions whose last start named no harness. The watch holds none of them (the module doc, A
    /// start that names no harness).
    unnamed: BTreeMap<SessionId, Unnamed>,
    /// How often a hook said that its harness names no process.
    nameless: Nameless,
    /// When the last start of each session that it holds and that named its harness was fired.
    begun: BTreeMap<SessionId, Timestamp>,
    /// The last start of each session that named no harness and that came before the file of the home read, with
    /// when it was fired. It is taken again once the file reads (`watch/kept.rs`, The start).
    unjudged: BTreeMap<SessionId, (Timestamp, Start)>,
    /// When a harness that nobody names last acted in each session before the file of the home read, which may
    /// name the harness that a hook named. It counts again once the file reads.
    unjudged_acts: BTreeMap<SessionId, Timestamp>,
    /// Every process that a hook, a record or the file of the home named as the harness of a session
    /// and that still runs, each as the session, the id and the time at which the system made it
    /// (the module doc, Every process that was named).
    named: BTreeMap<(SessionId, u32, u64), Naming>,
    /// The time of the last end of each session that a hook which names its process reported, while a process
    /// that was named for the session runs or its last start named no harness.
    reported: BTreeMap<SessionId, Timestamp>,
    /// Every process that was named so, that runs and that can be no harness, as it was said to the
    /// diagnostics once (the module doc, Which process can be named).
    misnamed: BTreeSet<(SessionId, u32, u64)>,
    /// The sessions whose keepers' records named a process that ran, at the last question that asked
    /// them (`watch/keepers.rs`).
    by_a_keeper: BTreeSet<SessionId>,
    /// The sessions whose launch was under way at the last question of whose a connection is and of which no process
    /// can have made that connection unseen, each with its keeper, where one was handed what it starts
    /// (`watch/keepers.rs`, A launch under way).
    beginning: BTreeMap<SessionId, Option<Process>>,
    /// The keeper of each session that Hive launched, as the keeper itself recorded it, for as long as it runs: the
    /// session, the id and the time at which the system made it (`watch/keepers.rs`, The keeper itself).
    keepers: BTreeSet<(SessionId, u32, u64)>,
    /// The sessions that Hive launched and of which no process was known at a question, as it was said once
    /// (`watch/keepers.rs`, What it is worth).
    unplaced: BTreeSet<SessionId>,
    /// Where the home keeps it (`watch/kept.rs`), or `None` for a watch in memory alone.
    keeping: Option<kept::Keeping>,
    /// To which it says what it has to say.
    said: Option<Diagnostics>,
}

/// A start of a session that a hook reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Start {
    /// The session that starts or goes on.
    pub session: SessionId,
    /// Whether it goes on, so that another process may have run it before, also where the watch knew of none.
    pub resumed: bool,
}

/// What the watch keeps of a process that was named as the harness of a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Naming {
    /// When the first hook that named it was fired, or the record that did was written.
    since: Timestamp,
    /// When the last hook that named it was fired. The home keeps no time of it: after a start of the daemon it is that
    /// first one, until a hook names the process again.
    last: Timestamp,
    /// When the last hook of it was fired that told an end of the session, where one did ([`Watched::left`]).
    left: Option<Timestamp>,
    /// Whether the system shows the daemon its environment (the module doc, A session with more rights than
    /// the daemon).
    shown: Shown,
    /// Whether a hook named it, and not a record or a keeper alone.
    by_a_hook: bool,
}

/// How often a hook said that its harness names no process (the module doc, How often it happens).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Nameless {
    /// How many such starts there were, with the first act of each session that says so.
    pub hooks: u64,
    /// When the last of them was fired.
    pub last: Option<Timestamp>,
}

/// A start of a session that named no harness, the last of it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct Unnamed {
    /// When its hook was fired.
    fired: Timestamp,
    /// The processes that were named as the harness of the session before it and ran, each by its id and
    /// the time at which the system made it.
    before: BTreeSet<(u32, u64)>,
    /// Whether a hook said that its harness names no process, beside one that a hook named (the module doc, An act
    /// that names no harness), and not only a start that may be of either.
    #[serde(default)]
    says_so: bool,
    /// When a harness that nobody names reported its own end by a hook of its command, where no start and no act of
    /// one was fired after it: nobody but a named one runs the session then, and the next tick forgets the start.
    #[serde(skip)]
    over: Option<Timestamp>,
    /// Whether the tree held no such session at the last tick.
    #[serde(skip)]
    unheld: bool,
}

/// What the system said of each process within one look, so that the look asks once of each and
/// takes one answer for it everywhere.
#[derive(Default)]
struct AskedOnce {
    seen: BTreeMap<u32, Seen>,
    roles: BTreeMap<u32, Role>,
    shown: BTreeMap<u32, Shown>,
}

impl AskedOnce {
    /// What the system says of the process `id`, asked where this look has not asked yet.
    fn of(&mut self, processes: &dyn Processes, id: u32) -> Seen {
        *(self.seen.entry(id)).or_insert_with(|| processes.process(id))
    }

    /// The role of `process`, which this look found running.
    fn role(&mut self, processes: &dyn Processes, process: Process) -> Role {
        *(self.roles.entry(process.id)).or_insert_with(|| processes.role(process))
    }

    /// Whether the system shows the environment of `process`, which this look found running.
    fn shown(&mut self, processes: &dyn Processes, process: Process) -> Shown {
        *(self.shown.entry(process.id)).or_insert_with(|| processes.shown(process))
    }
}

impl Default for Watched {
    fn default() -> Self {
        Self::new(Arc::new(OfTheSystem))
    }
}

impl Watched {
    /// A watch of nothing yet, which asks `processes` what runs.
    pub fn new(processes: Arc<dyn Processes>) -> Self {
        Self {
            processes,
            system_started: None,
            heard: BTreeSet::new(),
            sessions: BTreeMap::new(),
            spent: BTreeMap::new(),
            unnamed: BTreeMap::new(),
            nameless: Nameless::default(),
            begun: BTreeMap::new(),
            unjudged: BTreeMap::new(),
            unjudged_acts: BTreeMap::new(),
            named: BTreeMap::new(),
            reported: BTreeMap::new(),
            misnamed: BTreeSet::new(),
            by_a_keeper: BTreeSet::new(),
            beginning: BTreeMap::new(),
            keepers: BTreeSet::new(),
            unplaced: BTreeSet::new(),
            keeping: None,
            said: None,
        }
    }

    /// This watch, which says what it has to say to `said`.
    pub fn saying(mut self, said: &Diagnostics) -> Self {
        self.said = Some(said.clone());
        self
    }

    /// What the system says now of the process that a hook called as `called`. Where the hook says when the
    /// system made it, that process is gone once the system runs in another boot than the hook says, once one of its
    /// id runs that was made at another time, and once the system refuses the question, which it answered to the
    /// shim of the hook: the id is another one's by now.
    fn seen(&self, called: Called) -> Seen {
        let Some((made, boot)) = called.made else {
            return self.processes.process(called.id);
        };
        if !kept::in_this_boot(boot, keeper::boot()) {
            return Seen::Gone;
        }
        let seen = self.processes.process(called.id);
        let is_another = match seen {
            Seen::Runs(process) => process.made != made,
            Seen::Refused => true,
            Seen::Gone | Seen::Unanswered => false,
        };
        if is_another { Seen::Gone } else { seen }
    }

    /// The process `called` as the frame of a hook names it, so that it is known later as well, when its id may be that of
    /// another one. Nothing where the system does not say now which one it is.
    pub fn framed(&self, called: Called) -> Option<Named> {
        match (called.made, self.seen(called)) {
            (Some((made, boot)), _) => {
                let id = called.id;
                Some(Named::One(Process { id, made }, boot))
            }
            (None, Seen::Runs(process)) => Some(Named::One(process, keeper::boot())),
            (None, _) => None,
        }
    }

    /// Watches the process `called` for each of `sessions`, as a hook fired at `fired` named it, and as
    /// the system names it now: under the process where it runs, and as gone where the system says
    /// that it is gone. Where the system refuses the question or it fails, a session that the watch
    /// holds under that id stays under it. Otherwise, where the system refuses, a session that the
    /// watch holds under another id is watched no more and one that it does not hold is not
    /// watched, and where the question fails, the session is held under `id` as unanswered. A hook
    /// that comes before the hook that named what the watch holds of a session changes nothing of
    /// it (`Watched::follows`), and so does one that names a process that can be no harness (the
    /// module doc, Which process can be named). Where the process of a session changed, the home
    /// keeps it before the call ends (`watch/kept.rs`).
    pub fn watch(&mut self, sessions: &[SessionId], called: impl Into<Called>, fired: Timestamp) {
        let called = called.into();
        let seen = self.seen(called);
        let Some(seen) = self.as_a_harness(sessions, seen) else {
            self.acts_unnamed(sessions, fired);
            return;
        };
        if self.hold(sessions, (called.id, None), seen, fired) {
            self.keep();
        }
    }

    /// Takes that a harness which nobody names acts in each of `sessions`, by a hook that was fired at
    /// `fired` and says that its harness names no process, or that names one that can be no harness. In a session of
    /// which a hook named a harness that still runs, it counts as a start that names none (the module doc, An act
    /// that names no harness). Where the last start named none already, a start that was fired before this act counts
    /// as the earlier one, whenever it comes. It asks the system of nothing then and writes nothing, so a daemon that
    /// starts again may know the time of an earlier act. One that was fired before the last start that named its
    /// harness says nothing, whatever came after that start.
    pub fn acts_unnamed(&mut self, sessions: &[SessionId], fired: Timestamp) {
        if sessions.is_empty() {
            return;
        }
        let is_later =
            |session: &SessionId| self.begun.get(session).is_none_or(|begun| *begun < fired);
        let sessions: Vec<SessionId> = sessions.iter().copied().filter(is_later).collect();
        if self.unread_since().is_some() {
            for session in &sessions {
                let last = self.unjudged_acts.entry(*session).or_insert(fired);
                *last = fired.max(*last);
            }
        }
        let is_named = |session: &SessionId| {
            let every = (*session, u32::MIN, u64::MIN)..=(*session, u32::MAX, u64::MAX);
            (self.named.range(every)).any(|(_, naming)| naming.by_a_hook)
        };
        let of_a_named: Vec<SessionId> = sessions.iter().copied().filter(is_named).collect();
        let mut goes_on = Vec::new();
        for session in &sessions {
            if let Some(unnamed) = self.unnamed.get_mut(session) {
                if unnamed.over.take_if(|over| *over <= fired).is_some() {
                    unnamed.says_so = false;
                    goes_on.push(*session);
                }
                unnamed.fired = fired.max(unnamed.fired);
            }
        }
        let mut is_new = !goes_on.is_empty();
        for session in goes_on {
            self.let_go(session);
        }
        for session in of_a_named {
            if !self.unnamed.contains_key(&session) {
                let start = Start {
                    session,
                    resumed: true,
                };
                self.goes_on_unnamed(&start, fired);
            }
            if let Some(unnamed) = self.unnamed.get_mut(&session) {
                is_new |= !std::mem::replace(&mut unnamed.says_so, true);
            }
        }
        if is_new {
            self.none_named(fired);
            self.changed();
        }
        self.keep();
    }

    /// Counts a hook fired at `fired` that says that its harness names no process (the module doc, How often it
    /// happens), and leaves the file to the call after it. Of one hook, which may say so by a start and by an act,
    /// it takes the first word.
    pub fn none_named(&mut self, fired: Timestamp) {
        if self.nameless.last == Some(fired) {
            return;
        }
        self.nameless.hooks = self.nameless.hooks.saturating_add(1);
        self.nameless.last = self.nameless.last.max(Some(fired));
        self.changed();
    }

    /// Takes each of `starts`, which a hook fired at `fired` reports and which names the process `called`, where
    /// it names one. Where that is no process of a harness, it lets go of each session that it holds by an
    /// earlier hook or record, so that the session has no process that is known, and keeps that it is so (the
    /// module doc, A start that names no harness), but for a first start with no process before it. A process
    /// of a harness ends that. One that is gone or of which the system does not tell changes nothing here.
    /// What the process changes besides, [`Watched::watch`] says.
    pub fn started(&mut self, starts: &[Start], called: Option<Called>, fired: Timestamp) {
        if starts.is_empty() {
            return;
        }
        let by_a_harness = match called.map(|called| self.seen(called)) {
            None => false,
            Some(Seen::Runs(process)) => match self.processes.role(process) {
                Role::Harness => true,
                Role::Other => {
                    self.none_named(fired);
                    false
                }
                Role::Untold => return,
            },
            Some(Seen::Gone | Seen::Refused | Seen::Unanswered) => return,
        };
        for start in starts {
            if !by_a_harness {
                self.goes_on_unnamed(start, fired);
                continue;
            }
            let begun = self.begun.entry(start.session).or_insert(fired);
            *begun = fired.max(*begun);
            let unnamed = self.unnamed.get(&start.session);
            if unnamed.is_some_and(|last| last.fired <= fired) {
                self.unnamed.remove(&start.session);
                self.changed();
            }
        }
        self.keep();
    }

    /// Takes that a harness which nobody names ended each of `sessions`, by a hook that was fired at `fired` and says
    /// that its harness names no process, or that names one that can be no harness. Where no start and no act of one
    /// was fired after it, that harness runs no more, and the start that named none says nothing from then on: the
    /// record of a keeper makes the session known at once, and the next hook or record of an earlier harness does,
    /// also where the session went on in that one before a tick. The home keeps that start no more, and the next tick
    /// forgets it ([`Watched::forget_starts`]).
    pub fn ends_unnamed(&mut self, sessions: &[SessionId], fired: Timestamp) {
        for session in sessions {
            // What it did before its end counts no more once the file of the home reads.
            if (self.unjudged_acts.get(session)).is_some_and(|acted| *acted <= fired) {
                self.unjudged_acts.remove(session);
            }
            if (self.unjudged.get(session)).is_some_and(|(began, _)| *began <= fired) {
                self.unjudged.remove(session);
            }
            let unnamed = self.unnamed.get_mut(session);
            if let Some(unnamed) = unnamed.filter(|unnamed| unnamed.fired <= fired) {
                unnamed.over = Some(fired);
                self.changed();
                self.keep();
            }
        }
    }

    /// Takes `start`, which was fired at `fired` and named no harness ([`Watched::started`]), and leaves the file
    /// to its caller.
    fn goes_on_unnamed(&mut self, start: &Start, fired: Timestamp) {
        let &Start { session, resumed } = start;
        if self.unread_since().is_some() {
            // One that goes on says so of each of them: another process may have run it before.
            let last = self.unjudged.entry(session).or_insert((fired, *start));
            last.0 = fired.max(last.0);
            last.1.resumed |= resumed;
        }
        let unnamed =
            (self.unnamed.get(&session)).map(|unnamed| unnamed.over.unwrap_or(unnamed.fired));
        let last = unnamed.max(self.begun.get(&session).copied());
        if last.is_some_and(|last| last >= fired) {
            return;
        }
        let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
        // One that was named first after that start may be what started it.
        let named = (self.named.range(every))
            .filter(|(_, naming)| naming.since < fired)
            .map(|(&(_, id, made), _)| (id, made));
        let named: Vec<_> = named.collect();
        let was_held = |hold: &Hold| hold.fired < fired;
        let was_held = self.sessions.get(&session).is_some_and(was_held);
        if !resumed && last.is_none() && named.is_empty() && !was_held {
            return;
        }
        let unnamed = self.unnamed.entry(session).or_insert_with(|| Unnamed {
            fired,
            before: BTreeSet::new(),
            says_so: false,
            over: None,
            unheld: false,
        });
        unnamed.fired = fired;
        // The word of a harness that ended says nothing of the one that starts now.
        unnamed.says_so &= unnamed.over.take().is_none();
        unnamed.before.extend(named);
        self.let_go(session);
        self.changed();
    }

    /// Takes that the clock of the daemon stands at `now`: a start that named its harness and that was fired
    /// after that counts as the last one no more, since the clock was set back after it (the module doc, A
    /// start that names no harness). The hub says so before each hook that it hands over.
    pub fn clock_is_at(&mut self, now: Timestamp) {
        self.begun.retain(|_, begun| *begun <= now);
    }

    /// Takes that a hook of `sessions` came live at `now` and was fired at `fired`. In a session of which the last
    /// start that named no harness lies after `now` it came after that one, since the clock was set back between
    /// them: that one then counts as fired with it, so a start that comes with it is the later one, and the times
    /// say the order of those that come after it. A hook of the spool may be of before that start, so for it the
    /// times alone say the order.
    pub fn come_live(&mut self, sessions: &[SessionId], fired: Timestamp, now: Timestamp) {
        for session in sessions {
            let unnamed = self.unnamed.get_mut(session);
            if let Some(unnamed) = unnamed.filter(|_| fired <= now) {
                for at in [Some(&mut unnamed.fired), unnamed.over.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    if *at > now {
                        *at = fired;
                    }
                }
            }
        }
    }

    /// Takes that a hook or a status line named each of `sessions` at `fired`. It ran since the system
    /// started where it came `live`, whatever the clock says by `now`, and where the spool held it, by its
    /// time. Some hooks write no event by which a session goes on, as the start of one under the id of
    /// another, so the log alone does not say it.
    pub fn hears(
        &mut self,
        sessions: &[SessionId],
        (fired, live): (Timestamp, bool),
        now: Timestamp,
    ) {
        let since = |started| fired >= started;
        if live || self.system_started(now).is_some_and(since) {
            self.heard.extend(sessions);
        }
    }

    /// Whether a hook named `session` since the system started, as far as this daemon heard one.
    pub fn heard_since_the_start(&self, session: SessionId) -> bool {
        self.heard.contains(&session)
    }

    /// Takes that a hook which names the process `called` reported the end of `session` at `at`, whether that
    /// process still runs or not. One that can be no harness counts for none.
    pub fn reported_end(&mut self, session: SessionId, called: impl Into<Called>, at: Timestamp) {
        let seen = self.seen(called.into());
        if matches!(seen, Seen::Runs(process) if self.processes.role(process) == Role::Other) {
            self.ends_unnamed(&[session], at);
            return;
        }
        self.last_end(session, at);
        self.keep();
    }

    /// Keeps that a process reported the end of `session` at `at`, where that is the last such end.
    fn last_end(&mut self, session: SessionId, at: Timestamp) {
        if self.reported.get(&session).is_none_or(|last| *last < at) {
            self.reported.insert(session, at);
            self.changed();
        }
    }

    /// Forgets the starts that named no harness of each session that ended after such a start, but where
    /// it was lost or where the hook of its end named a process, and of each that the tree held at neither
    /// this tick nor the one before, once no earlier process runs (the module doc, A start that names no
    /// harness). `held` gives what the tree holds of a session: `None` where it holds no such session, and
    /// otherwise its end, where one stands. The records of the earlier processes that are gone are spent as
    /// it forgets one.
    pub fn forget_starts<'e>(
        &mut self,
        held: impl Fn(SessionId) -> Option<Option<&'e SessionEnd>>,
    ) {
        let is_unread = self.unread_since().is_some();
        let Self {
            unnamed,
            named,
            reported,
            spent,
            ..
        } = self;
        let kept = unnamed.len() + reported.len();
        unnamed.retain(|&session, start| {
            let is_gone = |&&(id, made): &&(u32, u64)| !named.contains_key(&(session, id, made));
            let gone: Vec<_> = start.before.iter().filter(is_gone).collect();
            let runs_no_more = gone.len() == start.before.len();
            let held = held(session);
            let is_unheld = held.is_none() && start.unheld;
            start.unheld = held.is_none();
            let last = reported.get(&session);
            let is_done = start.over.is_some()
                || held.flatten().is_some_and(|end| {
                    let is_its_own = last.is_none_or(|last| *last < end.at);
                    end.at >= start.fired && is_its_own && !end.cause.is_loss()
                });
            let forgets = is_done || (is_unheld && runs_no_more);
            if forgets && !gone.is_empty() {
                let gone = gone.into_iter().map(|&(id, made)| (id, Some(made)));
                spent.entry(session).or_default().extend(gone);
            }
            !forgets
        });
        reported.retain(|&session, _| {
            let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
            let runs = named.range(every).next().is_some();
            is_unread || runs || unnamed.contains_key(&session)
        });
        if self.unnamed.len() + self.reported.len() < kept {
            self.changed();
            self.keep();
        }
    }

    /// What `seen`, what the system says of a process that was named as the harness of each of
    /// `sessions`, says of a harness: the same where the process can be one, no answer where the
    /// system does not say its program, and `None` where it can be none, which is said once for each
    /// process and session (the module doc, Which process can be named).
    fn as_a_harness(&mut self, sessions: &[SessionId], seen: Seen) -> Option<Seen> {
        let Seen::Runs(process) = seen else {
            return Some(seen);
        };
        match self.processes.role(process) {
            Role::Harness => Some(seen),
            Role::Untold => Some(Seen::Unanswered),
            Role::Other => {
                for session in sessions {
                    self.is_misnamed(*session, process);
                }
                None
            }
        }
    }

    /// Says once that `process`, which runs, was named as the harness of `session` and can be none.
    fn is_misnamed(&mut self, session: SessionId, process: Process) {
        let first = (self.misnamed).insert((session, process.id, process.made));
        if let Some(said) = self.said.as_ref().filter(|_| first) {
            said.say(format!(
                "hive daemon: the process {} was named as the harness of the session {session} and runs no program of a harness, so it does not count as one",
                process.id
            ));
        }
    }

    /// Watches the process of `record`, a record of a live process of the harness, for `session`,
    /// as [`Watched::watch`] watches the process that a hook names, as written at `fired`: but
    /// where a process of its id runs that the system made at another time than the record names
    /// ([`Record::made_at`]), the process of the record is gone, and a later one took its id, so
    /// the session is held as gone (the module doc, The records). A record of a process under which
    /// the watch ended `session` is spent for it, and changes nothing ([`Watched::ended`]), and so is one
    /// of a process that is gone, where the last start of `session` named no harness: the session went on in
    /// another process. The home keeps what the records of a tick changed at the look of that tick
    /// ([`Watched::look`]).
    pub fn watch_record(&mut self, session: SessionId, record: &Record, fired: Timestamp) {
        let spent = self.spent.get(&session).is_some_and(|spent| {
            spent
                .iter()
                .any(|&(id, made)| id == record.pid && made.is_none_or(|made| record.made_at(made)))
        });
        if spent {
            return;
        }
        let seen = self.seen_of(record);
        if self.spends(session, record, seen) {
            return;
        }
        if let Some(seen) = self.as_a_harness(&[session], seen) {
            self.hold(
                &[session],
                (record.pid, Some(record.proc_start)),
                seen,
                fired,
            );
        }
    }

    /// Spends `record` for `session` where its process is gone, by what the system says of it, and the last
    /// start of the session named no harness, and gives whether it did.
    fn spends(&mut self, session: SessionId, record: &Record, seen: Seen) -> bool {
        let spends = seen == Seen::Gone && self.unnamed.contains_key(&session);
        if spends {
            let gone = (record.pid, Some(record.proc_start));
            self.spent.entry(session).or_default().insert(gone);
        }
        spends
    }

    /// What the system says of the process of `record`: gone, where a process of its id runs that the
    /// system made at another time than the record names.
    fn seen_of(&self, record: &Record) -> Seen {
        match self.processes.process(record.pid) {
            Seen::Runs(process) if !record.made_at(process.made) => Seen::Gone,
            seen => seen,
        }
    }

    /// Keeps the process of `record` as one that runs `session`, which the watch does not follow by
    /// it: a session that ended, or one that Hive launched (the module doc, Every process that was
    /// named). The record was written at `written`. One of a process that is gone is spent as
    /// [`Watched::watch_record`] spends it, since a session that ended may go on.
    pub fn name_record(&mut self, session: SessionId, record: &Record, written: Timestamp) {
        let seen = self.seen_of(record);
        if self.spends(session, record, seen) {
            return;
        }
        if let Some(seen) = self.as_a_harness(&[session], seen)
            && self.name(&[session], seen, written, false)
        {
            self.changed();
        }
    }

    /// Keeps the process that the system says `seen` of as a harness of each of `sessions`, where it
    /// runs (the module doc, Every process that was named), as a hook or a record of `fired` named it. It
    /// asks whether the system shows its environment where that is not kept yet, and gives whether the home
    /// has something to keep of it. `by_a_hook` says whether a hook named it.
    fn name(
        &mut self,
        sessions: &[SessionId],
        seen: Seen,
        fired: Timestamp,
        by_a_hook: bool,
    ) -> bool {
        let Seen::Runs(process) = seen else {
            return false;
        };
        let mut asked = AskedOnce::default();
        let mut changed = false;
        for session in sessions {
            let key = (*session, process.id, process.made);
            changed |= (self.named.get(&key))
                .is_none_or(|naming| fired < naming.since || (by_a_hook && !naming.by_a_hook));
            let naming = self.named.entry(key).or_insert(Naming {
                since: fired,
                last: fired,
                left: None,
                shown: Shown::Unsaid,
                by_a_hook,
            });
            let was_out = naming.is_out();
            naming.since = naming.since.min(fired);
            naming.by_a_hook |= by_a_hook;
            if by_a_hook {
                naming.last = naming.last.max(fired);
            }
            changed |= was_out != naming.is_out();
            if naming.shown == Shown::Unsaid {
                naming.shown = asked.shown(&*self.processes, process);
            }
        }
        changed
    }

    /// Lets go of each session that it holds by a record under the process of `record` but
    /// `session`, the one that the record names now, where the tree holds its start: the harness
    /// went on in that process in another session (the module doc, The records). A session that a
    /// hook holds under that process, the last that named it, stays: a record alone does not move
    /// it.
    pub fn moved_on(&mut self, record: &Record, session: Option<SessionId>) {
        let before = self.sessions.len();
        self.sessions.retain(|held, hold| {
            let by_record = hold.record.is_some()
                && matches!(
                    hold.held,
                    Held::Under(process) if process.id == record.pid && record.made_at(process.made)
                );
            !by_record || Some(*held) == session
        });
        if self.sessions.len() < before {
            self.changed();
        }
    }

    /// What it holds of `session`, which the job of the tick ends `lost` now, for
    /// [`Watched::ended`] once the keeper keeps the job: `None` where it does not hold it.
    pub fn ending(&self, session: SessionId) -> Option<Lost> {
        self.sessions
            .get(&session)
            .map(|&hold| Lost { session, hold })
    }

    /// Spends for the session of `lost`, whose end `lost` the keeper kept, the process under which
    /// the watch held it as the job of the tick ended it (the module doc, The records): a record of
    /// that process holds the session no more. A process held as gone whose time no record named is
    /// spent by its id alone. It lets go of the session where it still holds it as it did then: a
    /// hook whose job ran after the end, before the keeper kept it, and took the session up again
    /// keeps it watched as the hook holds it. A job that the keeper did not keep wrote no end, and
    /// changes nothing of the watch, so the next tick ends the session (the module doc, The tick).
    pub fn ended(&mut self, lost: Lost) {
        let Lost { session, hold } = lost;
        let spent = match hold.held {
            Held::Under(process) => (process.id, Some(process.made)),
            Held::Gone(id) | Held::Unanswered(id) => (id, hold.record),
        };
        self.spent.entry(session).or_default().insert(spent);
        if self.sessions.get(&session) == Some(&hold) {
            self.let_go(session);
        }
    }

    /// Holds each of `sessions` under the process `id` of which the system says `seen`, as a hook or
    /// a record that was written at `fired` names it ([`Watched::watch`]), with the time at which
    /// the system made it where a record names it. It says whether the process of a session changed,
    /// which the home does not keep yet.
    fn hold(
        &mut self,
        sessions: &[SessionId],
        (id, record): (u32, Option<u64>),
        seen: Seen,
        fired: Timestamp,
    ) -> bool {
        let mut changed = self.name(sessions, seen, fired, record.is_none());
        for session in sessions {
            if (self.unnamed.get(session)).is_some_and(|start| start.over.is_none()) {
                // The harness that nobody named runs it, until its end or until a start names one.
                continue;
            }
            // Whatever its time, it names the very process that the file named.
            if let Some(hold) = self.sessions.get_mut(session)
                && let Seen::Runs(process) = seen
                && hold.held == Held::Under(process)
            {
                hold.untold = false;
                hold.by_the_file = false;
            }
            let was = self.sessions.get(session).copied();
            if was.is_some_and(|was| !self.follows(was, id, seen, fired)) {
                // An earlier act of the harness than the one that the watch follows.
                continue;
            }
            let held = match (seen, was) {
                (Seen::Runs(process), _) => Held::Under(process),
                (Seen::Gone, _) => Held::Gone(id),
                (Seen::Refused | Seen::Unanswered, Some(was)) if was.held.id() == id => was.held,
                (Seen::Unanswered, _) => Held::Unanswered(id),
                (Seen::Refused, Some(was)) => {
                    self.sessions.remove(session);
                    changed |= was.held.process().is_some();
                    continue;
                }
                (Seen::Refused, None) => continue,
            };
            let found_gone = was.is_some_and(|was| was.found_gone && was.held.same_process(held));
            let hooked = was.is_some_and(|was| was.by_a_hook && was.held == held);
            changed |= was.and_then(|was| was.held.process()) != held.process();
            self.sessions.insert(
                *session,
                Hold {
                    held,
                    fired,
                    found_gone,
                    record,
                    by_a_hook: hooked || record.is_none(),
                    // The harness ran since the start, so its end is one as any other.
                    untold: false,
                    // The system did not say that the process it named is the one of the file.
                    by_the_file: was.is_some_and(|was| was.by_the_file && was.held == held),
                },
            );
        }
        if changed {
            self.changed();
        }
        changed
    }

    /// Whether a hook fired at `fired`, which names the process `id` that the system says `seen`
    /// of, comes after the hook that named what the watch holds of a session, `was` (the module
    /// doc, The order of the hooks). What the system says of the two processes orders them first,
    /// and their stamps only where it does not. An answer of the id of a session held as
    /// unanswered follows whatever their stamps say.
    fn follows(&self, was: Hold, id: u32, seen: Seen, fired: Timestamp) -> bool {
        let later = fired >= was.fired;
        if was.held.id() == id {
            if seen == Seen::Gone && self.runs(was.held) {
                // By the time in its frame the hook names an earlier process of that id, and the one that the watch
                // follows runs.
                return false;
            }
            // Two hooks that name one id, which the system cannot tell apart; but where it said
            // nothing of the id at the hook that the watch follows, what it says now comes first.
            let answered = matches!(seen, Seen::Runs(_) | Seen::Gone);
            return later || (matches!(was.held, Held::Unanswered(_)) && answered);
        }
        match (matches!(seen, Seen::Runs(_)), self.runs(was.held)) {
            // A process that runs takes the session from one that does not.
            (true, false) => true,
            // A process that does not run displaces none that runs.
            (false, true) => false,
            // Both run at once, or neither runs.
            (true, true) | (false, false) => later,
        }
    }

    /// Whether the system says that the process in which `held` holds the harness runs: that
    /// process itself, and not a later one under its id.
    fn runs(&self, held: Held) -> bool {
        match held {
            Held::Under(process) => self.processes.process(process.id) == Seen::Runs(process),
            Held::Gone(_) | Held::Unanswered(_) => false,
        }
    }

    /// What the tick finds: the sessions that `done` says the watch is done with, as one that
    /// ended, and of the others those whose harness the system says is gone at this tick and said
    /// so at the tick before, in the same process: held as gone, or whose process does not run, or
    /// a later one under its id, or whose question the system refuses, which it answered when the
    /// watch took the harness. It marks the harness of each session as found gone or not, for the
    /// next tick: a session whose question failed is not found gone, and the next tick asks again,
    /// and one held as unanswered is never found gone. It lets go of no session: the job of the tick
    /// does (the module doc). Before it looks, it reads the file of the home where no read has passed
    /// yet, asks again of each process that the daemon before kept and that the system has not
    /// answered of since the start, and lets go of those gone; and it has the home keep what changed
    /// and is not kept yet (`watch/kept.rs`). Of the processes that it keeps beside, it drops those
    /// that no longer run and those that can be no harness (the module doc, Every process that was
    /// named). It asks the system once of each process, for however many sessions it was named.
    pub fn look(&mut self, done: impl Fn(SessionId) -> bool) -> Looked {
        self.take_up();
        let mut asked = AskedOnce::default();
        self.ask_of_the_untold(&mut asked, || true);
        self.keep();
        let processes = &*self.processes;
        self.misnamed
            .retain(|&(_, id, made)| asked.of(processes, id) == Seen::Runs(Process { id, made }));
        let mut misnamed = Vec::new();
        self.named.retain(
            |&(session, id, made), naming| match asked.of(processes, id) {
                Seen::Runs(process) if process.made == made => {
                    let harness = asked.role(processes, process) != Role::Other;
                    if !harness {
                        misnamed.push((session, process));
                    } else if naming.shown == Shown::Unsaid {
                        naming.shown = asked.shown(processes, process);
                    }
                    harness
                }
                Seen::Runs(_) | Seen::Gone | Seen::Refused => false,
                Seen::Unanswered => true,
            },
        );
        for (session, process) in misnamed {
            self.is_misnamed(session, process);
        }
        let processes = &*self.processes;
        let mut looked = Looked::default();
        self.heard.retain(|session| !done(*session));
        self.begun
            .retain(|session, _| self.sessions.contains_key(session));
        let unread_since = self.unread_since();
        for (session, hold) in &mut self.sessions {
            if done(*session) {
                looked.done.push(*session);
                continue;
            }
            let gone = match hold.held {
                Held::Gone(_) => true,
                Held::Unanswered(_) => false,
                // Asked just now, with no answer.
                Held::Under(_) if hold.untold => false,
                Held::Under(process) => match asked.of(processes, process.id) {
                    Seen::Runs(running) => running != process,
                    Seen::Gone | Seen::Refused => true,
                    Seen::Unanswered => false,
                },
            };
            // While the file does not read it may say that the session goes on in a process that nobody named.
            let may_have_gone_on = is_open(unread_since, self.begun.get(session));
            if gone && hold.found_gone && !may_have_gone_on {
                looked.gone.push((*session, hold.held));
            }
            hold.found_gone = gone;
        }
        looked
    }

    /// Whether it still holds `session` as gone, or under the process of `held`, as the tick found
    /// it gone: a hook that moved the session to another process since keeps it from the end `lost`
    /// (the module doc).
    pub fn still(&self, session: SessionId, held: Held) -> bool {
        match self.sessions.get(&session).map(|hold| hold.held) {
            Some(Held::Gone(_)) => true,
            Some(now) => now == held,
            None => false,
        }
    }

    /// Whether it watches `session`: then the watch alone ends it, and no quiet transcript does
    /// ([`Watched::may_wait`]). It does not watch one whose process is gone while the file of the home may
    /// say that the session goes on in another: the watch does not end that one, so its silence does.
    fn holds(&self, session: SessionId) -> bool {
        let hold = self.sessions.get(&session);
        hold.is_some_and(|hold| !hold.found_gone || !self.may_have_gone_on(session))
    }

    /// Whether a harness of `session` may still wait in it, so that a silence of an hour (`quiet.rs`) or of a
    /// day (`unseen.rs`) does not end it: the watch holds it, or its last start named no harness and a
    /// process that was named for it runs, or the system does not tell of that one (the module doc, A start that
    /// names no harness). It asks the system of each such process now. That the session is not known
    /// ([`Watched::knows`]) says nothing of its end.
    pub fn may_wait(&self, session: SessionId) -> bool {
        self.holds(session) || self.may_wait_in(session).is_some()
    }

    /// The first process that was named for `session` and that runs, or of which the system does not tell, where the last start
    /// of the session named no harness.
    fn may_wait_in(&self, session: SessionId) -> Option<u32> {
        let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
        let may_run = |&(_, id, made): &(SessionId, u32, u64)| match self.processes.process(id) {
            Seen::Runs(process) => process.made == made,
            Seen::Unanswered => true,
            Seen::Gone | Seen::Refused => false,
        };
        if !self.unnamed.contains_key(&session) {
            return None;
        }
        let mut named = self.named.range(every).map(|(key, _)| key);
        named.find(|key| may_run(key)).map(|&(_, id, _)| id)
    }

    /// What stands against the word of the person that `session` is over (`hub/over.rs`): that a process may run it by what the
    /// watch knows ([`Watched::may_wait`]), with the id of that process where it can name it. `None` where nobody but the
    /// person can say what became of the session.
    pub fn may_run(&self, session: SessionId) -> Option<Option<u32>> {
        if !self.holds(session) {
            return self.may_wait_in(session).map(Some);
        }
        let hold = self.sessions.get(&session);
        let process = hold.and_then(|hold| hold.held.process());
        Some(process.map(|process| process.id))
    }

    /// Whether it holds `session` by the file of the home alone: the daemon before kept it, and
    /// since the start no hook and no record of the harness named the process that the file names.
    /// Another process of the user may have written the file, so such a hold may refuse a request
    /// as the session's, and lets none through: whoever asks whether the process of the session is
    /// known takes it as not known. A command that starts a session is the one exception
    /// ([`Watched::runs_by_the_file`]; `watch/kept.rs`, What the file is worth).
    pub fn by_the_file_alone(&self, session: SessionId) -> bool {
        self.sessions
            .get(&session)
            .is_some_and(|hold| hold.by_the_file)
    }

    /// Whether the file of the home holds `session` under a process that still runs, and nothing
    /// says that the session went on in another one since. A sender below that process is found by
    /// the climb and refused as the session's ([`Watched::harnesses`]). So a command that starts a session,
    /// which may come from any session, does not wait for this one to be named again
    /// (`inbox/sender.rs`), and what is about this session alone does. The system has to have
    /// answered of that process since the daemon started, and said whether it shows the daemon its
    /// environment: until then a session with more rights would not be told ([`Watched::closed`]). The next
    /// tick asks again.
    pub fn runs_by_the_file(&self, session: SessionId) -> bool {
        let by_the_file = |hold: &&Hold| hold.by_the_file && !hold.untold && self.runs(hold.held);
        let hold = self.sessions.get(&session).filter(by_the_file);
        let naming = (hold.and_then(|hold| hold.held.process()))
            .and_then(|process| self.named.get(&(session, process.id, process.made)));
        naming.is_some_and(|naming| naming.shown != Shown::Unsaid)
            && !self.may_have_gone_on(session)
    }

    /// When the system started, where the clock of the daemon stands at `now`, or `None` where it
    /// does not say. It says how long it ran, which leaves out a pause, as of a virtual machine, and
    /// that is taken from a clock which may have been set forward since: both make the start later
    /// than it was. So each call takes the earlier one of what it is told and what the calls before
    /// it were, and the first one is made as the daemon starts (`watch/kept.rs`, The start).
    pub fn system_started(&mut self, now: Timestamp) -> Option<Timestamp> {
        let up_for =
            (self.processes.up_for()).and_then(|up_for| i64::try_from(up_for.as_millis()).ok());
        let told = up_for
            .and_then(|up_for| now.unix_millis().checked_sub(up_for))
            .and_then(|started| Timestamp::from_unix_millis(started).ok());
        self.system_started = [self.system_started, told].into_iter().flatten().min();
        self.system_started
    }

    /// Whether it knows a process that runs `session` now, by a hook, by a record of the harness or by
    /// the record of its keeper, as last asked ([`Watched::ask_the_keepers`]), or knows of its launch under way that
    /// none does or below which keeper all of them stand ([`Watched::are_beginning`]): then the processes of
    /// that session are told from the person's (`inbox/sender.rs`). A session that it holds by the
    /// file of the home alone is not known ([`Watched::by_the_file_alone`]), nor is one that it holds
    /// as gone or as unanswered, whose last word named a process that did not run or of which the
    /// system did not tell, nor one whose process ended since: the session may go on in another one,
    /// whose hook did not come yet. The ticks end it, where it does not. The record of a keeper makes no
    /// session known in which another harness acts that names no process, as a hook of that one said (the
    /// module doc, An act that names no harness), also where the file of the home did not read yet.
    pub fn knows(&self, session: SessionId) -> bool {
        let is_unnamed = |unnamed: &Unnamed| unnamed.says_so && unnamed.over.is_none();
        let is_later = |at: &Timestamp| self.begun.get(&session).is_none_or(|begun| begun < at);
        let acted = self.unjudged_acts.get(&session).is_some_and(is_later);
        self.told_of(session)
            || ((self.by_a_keeper.contains(&session) || self.beginning.contains_key(&session))
                && !acted
                && !self.unnamed.get(&session).is_some_and(is_unnamed))
    }

    /// Whether the file that the daemon before left may say that `session` goes on in a process that nobody
    /// named: it does not read yet, and no start of the session named its harness since (`watch/kept.rs`, The
    /// start).
    fn may_have_gone_on(&self, session: SessionId) -> bool {
        is_open(self.unread_since(), self.begun.get(&session))
    }

    /// Whether a hook or a record of the harness named the process of `session` and it still runs, and the file
    /// that the daemon before left cannot say that the session goes on in another one since. Then the records
    /// of the keepers are not asked for it.
    pub fn told_of(&self, session: SessionId) -> bool {
        let hold = self.sessions.get(&session);
        hold.is_some_and(|hold| !hold.by_the_file && self.runs(hold.held))
            && !self.may_have_gone_on(session)
    }

    /// A process that was named as the harness of a session, that runs, and whose environment the
    /// system refuses the daemon, with that session: the first, where there are several. `None` where
    /// there is none (the module doc, A session with more rights than the daemon).
    pub fn closed(&self) -> Option<(SessionId, u32)> {
        self.named
            .iter()
            .find(|(_, naming)| naming.shown == Shown::Closed)
            .map(|(&(session, id, _), _)| (session, id))
    }

    /// Lets go of `session`.
    pub fn let_go(&mut self, session: SessionId) {
        if self.sessions.remove(&session).is_some() {
            self.changed();
        }
    }

    /// The harness of each session that it watches, in the order of the sessions, and after them
    /// every other process that was named as the harness of a session and that still runs: what a
    /// climb of `holder.rs` looks for, to tell whether a connection is a session's (the module doc,
    /// Every process that was named). At the end stands the keeper of each session that Hive launched, below which its
    /// harness is: of each launch under way, and of each whose record named it (`watch/keepers.rs`).
    pub fn harnesses(&self) -> Vec<(SessionId, Held)> {
        let watched = self
            .sessions
            .iter()
            .map(|(session, hold)| (*session, hold.held));
        let named = self
            .named
            .keys()
            .map(|&(session, id, made)| (session, Held::Under(Process { id, made })))
            .filter(|(session, held)| {
                self.sessions
                    .get(session)
                    .is_none_or(|hold| hold.held != *held)
            });
        let beginning = (self.beginning.iter())
            .filter_map(|(session, keeper)| Some((*session, (*keeper)?.id, (*keeper)?.made)));
        let keepers: BTreeSet<_> = self.keepers.iter().copied().chain(beginning).collect();
        let keepers = (keepers.into_iter())
            .map(|(session, id, made)| (session, Held::Under(Process { id, made })));
        watched.chain(named).chain(keepers).collect()
    }

    /// The sessions that the process `id` runs now, by the word of a hook or of a record of the harness since the
    /// start of the daemon. The file of the home alone names nobody (`watch/kept.rs`, What the file is worth). A
    /// process that went on in another session, as after `/clear`, stands here for both until a tick lets go of
    /// the one that ended.
    pub fn run_by(&self, id: u32) -> Vec<SessionId> {
        (self.sessions.iter())
            .filter(|(_, hold)| {
                !hold.by_the_file
                    && matches!(hold.held, Held::Under(process) if process.id == id)
                    && self.runs(hold.held)
            })
            .map(|(session, _)| *session)
            .collect()
    }

    /// Whether a hook since the start of the daemon named the process under which it holds `session`. A record of
    /// the harness alone is read a while after the harness went on in another session, and names the one before
    /// until then. One that is read after the hook takes nothing from its word.
    pub fn hooked(&self, session: SessionId) -> bool {
        (self.sessions.get(&session)).is_some_and(|hold| hold.by_a_hook)
    }

    /// How many sessions it watches.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether it watches no session.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

/// Whether the file of the home may say that the last start of a session named no harness: it was not read since
/// the daemon started at `unread_since`, and `begun`, the last start that named the harness, is of before that.
fn is_open(unread_since: Option<Timestamp>, begun: Option<&Timestamp>) -> bool {
    unread_since.is_some_and(|since| begun.is_none_or(|begun| *begun < since))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use hive_api::contract::error::ErrorCode;
    use hive_core::clock::{Clock, Entropy, NoEntropy, SimulatedClock};
    use hive_core::id::RANDOM_BYTES;
    use hive_core::spine::EndCause;

    use super::super::hub::testing::{Hubbed, PORT, code, hub_with};
    use super::super::hub::{Given, Hub, Request, Served, Waiting};
    use super::super::spool::{Named, Note};
    use super::*;

    /// Processes of a test, which run as the test says. An id that the test names nowhere names
    /// no process. Each that runs is a harness, where the test does not give it another role.
    /// The system shows the environment of each, where the test does not say otherwise.
    #[derive(Default)]
    pub(super) struct Told {
        seen: Mutex<BTreeMap<u32, Seen>>,
        roles: Mutex<BTreeMap<u32, Role>>,
        shown: Mutex<BTreeMap<u32, Shown>>,
        /// Those that run the program of Hive.
        of_hive: Mutex<BTreeSet<u32>>,
        /// The processes that were asked for, in their order.
        asked: Mutex<Vec<u32>>,
        /// The processes whose environments were asked for, in their order.
        asked_shown: Mutex<Vec<u32>>,
    }

    impl Told {
        /// Says `seen` of the process `id`.
        pub(super) fn says(&self, id: u32, seen: Seen) {
            self.seen
                .lock()
                .expect("the processes of the test")
                .insert(id, seen);
        }

        /// The process `id` runs, made at `made`.
        pub(super) fn runs(&self, id: u32, made: u64) {
            self.says(id, Seen::Runs(Process { id, made }));
        }

        /// The process `id` has the role `role`.
        pub(super) fn plays(&self, id: u32, role: Role) {
            self.roles
                .lock()
                .expect("the roles of the test")
                .insert(id, role);
        }

        /// The process `id` runs the program of Hive, which is no harness, and started every harness.
        pub(super) fn keeps(&self, id: u32) {
            self.plays(id, Role::Other);
            let mut of_hive = self.of_hive.lock().expect("the programs of the test");
            of_hive.insert(id);
        }

        /// The system says `shown` of the environment of the process `id`.
        pub(super) fn shows(&self, id: u32, shown: Shown) {
            self.shown
                .lock()
                .expect("the environments of the test")
                .insert(id, shown);
        }

        /// The processes that were asked for since the last call.
        fn asked(&self) -> Vec<u32> {
            std::mem::take(&mut *self.asked.lock().expect("what was asked"))
        }

        /// The processes whose environments were asked for since the last call.
        pub(super) fn asked_shown(&self) -> Vec<u32> {
            std::mem::take(&mut *self.asked_shown.lock().expect("what was asked"))
        }

        /// The process `id` runs no more.
        pub(super) fn ended(&self, id: u32) {
            self.says(id, Seen::Gone);
        }

        /// The question of the process `id` fails.
        pub(super) fn fails(&self, id: u32) {
            self.says(id, Seen::Unanswered);
        }

        /// The system refuses the question of the process `id`.
        pub(super) fn refuses(&self, id: u32) {
            self.says(id, Seen::Refused);
        }
    }

    /// The system's own processes, each of which counts as a harness, whatever program it runs.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    struct AnyProgram;

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    impl Processes for AnyProgram {
        fn process(&self, id: u32) -> Seen {
            OfTheSystem.process(id)
        }

        fn role(&self, _: Process) -> Role {
            Role::Harness
        }

        fn shown(&self, process: Process) -> Shown {
            OfTheSystem.shown(process)
        }
    }

    impl Processes for Told {
        fn process(&self, id: u32) -> Seen {
            (self.asked.lock().expect("what was asked")).push(id);
            self.seen
                .lock()
                .expect("the processes of the test")
                .get(&id)
                .copied()
                .unwrap_or(Seen::Gone)
        }

        fn role(&self, process: Process) -> Role {
            self.roles
                .lock()
                .expect("the roles of the test")
                .get(&process.id)
                .copied()
                .unwrap_or(Role::Harness)
        }

        fn shown(&self, process: Process) -> Shown {
            (self.asked_shown.lock().expect("what was asked")).push(process.id);
            self.shown
                .lock()
                .expect("the environments of the test")
                .get(&process.id)
                .copied()
                .unwrap_or(Shown::Open)
        }

        fn can_keep(&self, process: Process, _: Process) -> bool {
            let of_hive = self.of_hive.lock().expect("the programs of the test");
            of_hive.contains(&process.id)
        }
    }

    /// The randomness of the daemon of a test, which fails while `fails` is set, as the system's
    /// may.
    struct Failing {
        drawn: Arc<dyn Entropy>,
        fails: Arc<AtomicBool>,
    }

    impl Entropy for Failing {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            if self.fails.load(Ordering::SeqCst) {
                return Err(NoEntropy);
            }
            self.drawn.draw()
        }
    }

    /// A hub of a test that asks `told` what runs, with the adapter of the tests that reads a
    /// `PreToolUse` of a session (`hub/closer.rs`), and whose randomness fails while `fails` is set.
    fn hub_failing(told: &Arc<Told>, fails: &Arc<AtomicBool>) -> Hubbed {
        let told: Arc<dyn Processes> = Arc::clone(told) as _;
        let fails = Arc::clone(fails);
        hub_with(3, move |mut parts, token| {
            parts.adapters = vec![Arc::new(crate::daemon::hub::closer::Closer::new())];
            parts.entropy = Arc::new(Failing {
                drawn: parts.entropy,
                fails,
            });
            let mut hub = Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            );
            hub.watch_with(told);
            hub
        })
    }

    /// A hub of a test that asks `told` what runs, as [`hub_failing`] makes it, whose randomness
    /// never fails.
    pub(super) fn hub(told: &Arc<Told>) -> Hubbed {
        hub_failing(told, &Arc::new(AtomicBool::new(false)))
    }

    /// A hub of a test that asks `told` what runs, as [`hub`] makes it, on the clock `clock`,
    /// which the test moves.
    fn hub_clocked(told: &Arc<Told>, clock: &Arc<SimulatedClock>) -> Hubbed {
        let told: Arc<dyn Processes> = Arc::clone(told) as _;
        let clock: Arc<dyn Clock> = Arc::clone(clock) as _;
        hub_with(3, move |mut parts, token| {
            parts.adapters = vec![Arc::new(crate::daemon::hub::closer::Closer::new())];
            parts.clock = clock;
            let mut hub = Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            );
            hub.watch_with(told);
            hub
        })
    }

    /// The time `minutes` after the time on the clock of the daemon of a test.
    pub(super) fn minute(minutes: i64) -> Timestamp {
        Timestamp::from_unix_millis(NOW + minutes * 60 * 1000).expect("a time")
    }

    /// The input of a hook of Claude Code at `point` of the session `session`.
    pub(super) fn hook(point: &str, session: &str) -> String {
        let more = match point {
            "SessionStart" => r#","cwd":"/work/shop","source":"startup""#,
            "SessionEnd" => r#","cwd":"/work/shop","reason":"prompt_input_exit""#,
            "PreToolUse" => r#","prompt_id":"p1","tool_name":"Read","tool_use_id":"t1""#,
            _ => "",
        };
        format!(r#"{{"hook_event_name":"{point}","session_id":"{session}"{more}}}"#)
    }

    /// Posts a hook that names the process `id`, and gives its status.
    pub(super) fn post(hubbed: &mut Hubbed, input: &str, id: Option<&str>) -> u16 {
        let token = hubbed.token.clone();
        let named: Vec<(&str, &str)> = id.map(|id| (HARNESS_PROCESS, id)).into_iter().collect();
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &named,
            input.as_bytes(),
        );
        answer.status
    }

    /// The time on the clock of the daemon of a test (`hub::testing`).
    const NOW: i64 = 1_893_484_800_000;

    /// The stamp of a hook that the harness fired `before` milliseconds before the time on the
    /// clock of the daemon, with a seed of the byte `seed`.
    fn fired(before: i64, seed: u8) -> String {
        format!("{}.{}", NOW - before, format!("{seed:02x}").repeat(16))
    }

    /// Posts a hook that names the process `id` and that the harness fired `before` milliseconds
    /// before the time on the clock of the daemon, and gives its status.
    fn post_fired(hubbed: &mut Hubbed, input: &str, id: &str, before: i64) -> u16 {
        let seed = u8::try_from(before % 251).expect("a byte");
        post_stamped(hubbed, input, id, &fired(before, seed))
    }

    /// Posts a hook that names the process `id`, with the stamp `stamp`, and gives its status.
    fn post_stamped(hubbed: &mut Hubbed, input: &str, id: &str, stamp: &str) -> u16 {
        let token = hubbed.token.clone();
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(HARNESS_PROCESS, id), (crate::daemon::stamp::STAMP, stamp)],
            input.as_bytes(),
        );
        answer.status
    }

    /// The ends of sessions in the log, by their causes.
    pub(super) fn ends(hubbed: &Hubbed) -> Vec<String> {
        hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .filter(|event| event["kind"] == "session.ended")
            .map(|event| {
                event["data"]["cause"]["kind"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect()
    }

    /// The tick of the ends: looks at what the hub watches, and waits for the job of what it found,
    /// where it found anything.
    pub(super) fn tick(hubbed: &mut Hubbed) {
        if let Some(waiting) = hubbed.hub.lose_gone() {
            hubbed.hub.lost(waiting.kept_now());
        }
    }

    /// The tick of the ends of the quiet sessions (`quiet.rs`), and the wait for its job.
    fn tick_quiet(hubbed: &mut Hubbed) {
        if let Some(waiting) = hubbed.hub.lose_quiet() {
            hubbed.hub.lost_quiet(waiting.kept_now());
        }
    }

    /// The ticks of the ends, `n` of them.
    pub(super) fn ticks(hubbed: &mut Hubbed, n: usize) {
        for _ in 0..n {
            tick(hubbed);
        }
    }

    /// The sessions of `watched` whose harness the system says is gone at two looks in a row, as
    /// the second finds them.
    fn gone(watched: &mut Watched) -> Vec<SessionId> {
        watched.look(|_| false);
        watched
            .look(|_| false)
            .gone
            .into_iter()
            .map(|(session, _)| session)
            .collect()
    }

    /// The first tick that finds the harness of a session gone ends nothing, and the second ends
    /// the session `lost`, once.
    #[test]
    fn a_session_whose_harness_is_gone_ends_lost_once() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a harness that runs ends nothing"
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first tick that finds the harness gone ends nothing"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the second tick that finds the harness gone ends its session"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty(), "and is watched no more");
    }

    /// A session whose process ended has none that is known, before any tick as well: the session may go
    /// on in another one. A later process under the same id is none of it either.
    #[test]
    fn a_session_whose_process_ended_is_known_by_none() {
        let told = Arc::new(Told::default());
        let session = draw_session(1);
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        for after in ["gone", "of another", "unanswered", "refused"] {
            told.runs(41, 1);
            watched.watch(&[session], 41, minute(0));
            assert!(watched.knows(session), "{after}: the premise");
            match after {
                "gone" => told.ended(41),
                "of another" => told.runs(41, 2),
                "unanswered" => told.fails(41),
                _ => told.refuses(41),
            }
            assert!(!watched.knows(session), "{after}");
            assert!(watched.holds(session), "{after}: the ticks end it");
        }
        told.runs(41, 1);
        assert!(
            watched.knows(session),
            "the question is asked anew each time"
        );
    }

    fn resumed(session: SessionId) -> Start {
        Start {
            session,
            resumed: true,
        }
    }

    /// The first start of a session that names no harness leaves the session to the first record that names it,
    /// written at that time or before, as no process ran the session before. It lets go of a process that the
    /// watch knew of the session. A resume leaves the session to no record that was written before it, also
    /// where the watch knew of no process, by the start alone and over the hub.
    #[test]
    fn a_first_start_that_names_no_harness_leaves_the_session_to_its_record() {
        let one = draw_session(1);
        let first = Start {
            session: one,
            resumed: false,
        };
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        for (start, at, holds) in [
            (first, 1, true),
            (first, 2, true),
            (resumed(one), 1, false),
            (resumed(one), 2, false),
            (resumed(one), 3, false),
        ] {
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.started(&[start], None, minute(2));
            watched.watch_record(one, &record(41, 7, "one", minute(at)), minute(at));
            assert_eq!(watched.knows(one), holds, "{start:?}, written at {at}");
        }
        for gone in [false, true] {
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[one], 41, minute(1));
            if gone {
                told.ended(41);
                watched.look(|_| false);
            }
            watched.started(&[first], None, minute(2));
            let case = format!("a process that was known before it, gone: {gone}");
            assert!(!watched.holds(one), "{case}");
        }

        let told = Arc::new(Told::default());
        told.runs(52, 7);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
        clock.set(minute(5));
        let again = hook("SessionStart", "one").replace("startup", "resume");
        assert_eq!(post(&mut hubbed, &again, None), 200);
        for at in [4, 6] {
            clock.set(minute(7));
            let written = vec![record(52, 7, "one", minute(at))];
            hubbed.hub.looked(look_at(7, &["one"], written));
            ticks(&mut hubbed, 1);
            assert!(hubbed.hub.watched().is_empty(), "written at {at}");
        }
    }

    /// A start that names no harness lets go of the process that the watch held of the session, and of no
    /// other session's, also where it was fired before the first hook that named the process. One that names a
    /// process of a harness, one that is gone or one of which the system does not tell is left to the watch.
    #[test]
    fn a_start_that_names_no_harness_leaves_the_session_with_no_process() {
        let [one, two] = [1, 2].map(draw_session);
        for (id, at, stays) in [
            (None, 2, false),
            (None, 1, false),
            (None, 0, false),
            (Some(42), 2, false),
            (Some(42), 0, false),
            (Some(43), 2, true),
            (Some(44), 2, true),
            (Some(45), 2, true),
            (Some(46), 2, true),
            (Some(47), 2, true),
        ] {
            let told = Arc::new(Told::default());
            for process in [41, 42, 43, 45] {
                told.runs(process, 1);
            }
            told.plays(42, Role::Other);
            told.plays(45, Role::Untold);
            told.fails(46);
            told.refuses(47);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[one, two], 41, minute(1));
            watched.started(&[resumed(one)], id.map(Into::into), minute(at));
            let case = format!("{id:?} at {at}");
            assert_eq!(watched.holds(one), stays, "{case}");
            assert!(watched.knows(two), "{case}: another session");
            let of_the_first = watched
                .harnesses()
                .into_iter()
                .any(|(of, held)| of == one && held == Held::Under(Process { id: 41, made: 1 }));
            assert!(
                of_the_first,
                "{case}: it runs, so what comes from it is the session's"
            );
        }
    }

    /// The spool gives such a start after later hooks of the process that the watch follows, as where a daemon
    /// that starts again takes those first. It counts all the same, since nothing says that the process is the
    /// one that started then. Only one after which a start named a harness changes nothing, and the first start
    /// of all, before which nothing was named.
    #[test]
    fn a_start_that_names_no_harness_counts_where_it_comes_late() {
        let session = draw_session(1);
        let again = [resumed(session)];
        for (hooks, begun, at, goes_on, stays) in [
            (&[1, 5][..], None, 3, true, false),
            (&[2, 5], None, 1, true, false),
            (&[5, 2], None, 2, true, false),
            (&[1, 5], Some(4), 3, true, true),
            (&[1, 5], Some(4), 4, true, true),
            (&[1, 6], Some(4), 5, true, false),
            (&[2, 5], None, 1, false, true),
            (&[2, 5], None, 2, false, true),
            (&[1, 5], None, 3, false, false),
            (&[5, 2], None, 3, false, false),
        ] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            for &at in hooks {
                watched.watch(&[session], 41, minute(at));
            }
            if let Some(at) = begun {
                watched.started(&again, Some(41.into()), minute(at));
                watched.watch(&[session], 41, minute(at));
            }
            let start = Start {
                session,
                resumed: goes_on,
            };
            watched.started(&[start], None, minute(at));
            let case = format!(
                "the hooks at {hooks:?}, a start of it at {begun:?}, the start at {at}, it goes on: {goes_on}"
            );
            assert_eq!(watched.knows(session), stays, "Watched::started: {case}");
            watched.watch(&[session], 41, minute(9));
            assert_eq!(watched.knows(session), stays, "a later hook of it: {case}");
        }
    }

    /// The daemon was down as one harness ran a session and another one took it up, so both starts come by the
    /// spool and name none. The first one that names its process afterwards may be the earlier one, so neither
    /// its hook nor its record makes the session known. An hour without a word does not end the session while
    /// that one runs. Where the system does not show the process to the daemon then, that hour ends it, which
    /// changes nothing of what is known. A start that names a harness does.
    #[test]
    fn a_harness_that_nobody_named_before_such_a_start_makes_nothing_known() {
        for (by_a_record, late) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!("by its record: {by_a_record}, the starts come after it: {late}");
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let clock = Arc::new(SimulatedClock::new(minute(5)));
            let mut hubbed = hub_clocked(&told, &clock);
            let start = hook("SessionStart", "one");
            let again = start.replace("startup", "resume");
            let spooled = |hubbed: &mut Hubbed| {
                assert_eq!(post_fired_unnamed(hubbed, &start, 60_000, 1), 200);
                assert_eq!(post_fired_unnamed(hubbed, &again, 30_000, 2), 200);
            };
            if !late {
                spooled(&mut hubbed);
            }
            clock.set(minute(6));
            let written = if by_a_record {
                vec![record(41, 7, "one", minute(6))]
            } else {
                assert_eq!(
                    post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
                    200
                );
                Vec::new()
            };
            if late {
                spooled(&mut hubbed);
            }
            hubbed.hub.looked(look_at(6, &["one"], written.clone()));
            ticks(&mut hubbed, 2);
            let session = started(&hubbed, 0).0;
            assert!(!hubbed.hub.watched().knows(session), "{case}");
            clock.set(minute(96));
            hubbed.hub.looked(look_at(96, &[], written.clone()));
            ticks(&mut hubbed, 1);
            assert!(hubbed.hub.lose_quiet().is_none(), "it runs, {case}");
            told.refuses(41);
            tick_quiet(&mut hubbed);
            assert_eq!(
                ends(&hubbed),
                ["lost"],
                "the premise: the quiet hour, {case}"
            );
            told.runs(41, 7);
            ticks(&mut hubbed, 2);
            clock.set(minute(97));
            let call = hook("PreToolUse", "one").replace("\"t1\"", "\"t2\"");
            assert_eq!(post(&mut hubbed, &call, Some("41")), 200);
            hubbed.hub.looked(look_at(97, &["one"], written));
            ticks(&mut hubbed, 1);
            assert!(
                !hubbed.hub.watched().knows(session),
                "after a quiet hour, {case}"
            );
            clock.set(minute(98));
            assert_eq!(post(&mut hubbed, &again, Some("41")), 200);
            assert!(
                hubbed.hub.watched().knows(session),
                "a start names it, {case}"
            );
        }
    }

    /// The harness that ran the session before such a start may be gone as the spool gives it, and then the
    /// system no longer says when its process was made. The watch lets go of it all the same, so its end is not
    /// that of the session, which goes on in the harness that nobody named.
    #[test]
    fn a_late_start_lets_go_of_a_harness_that_is_gone() {
        let session = draw_session(1);
        for (by_a_record, ticked) in [(true, false), (true, true), (false, false), (false, true)] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[session], 41, minute(1));
            told.ended(41);
            if ticked {
                assert!(watched.look(|_| false).gone.is_empty(), "the first tick");
            }
            if by_a_record {
                watched.watch_record(session, &record(41, 7, "one", minute(5)), minute(5));
            } else {
                watched.watch(&[session], 41, minute(5));
            }
            watched.started(&[resumed(session)], None, minute(3));
            for _ in 0..3 {
                assert!(
                    watched.look(|_| false).gone.is_empty(),
                    "Watched::started: a record of it {by_a_record}, a tick before {ticked}"
                );
            }
        }
    }

    /// An input that the hub took with the process of its harness may lie in the spool as well, in a frame that
    /// does not say it. The watch was told of it then, so it changes nothing, also in a daemon that starts again and
    /// knows of that process only that a hook of before that start named it.
    #[test]
    fn a_start_that_comes_again_without_its_process_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut hubbed = hub(&told);
        let start = hook("SessionStart", "one");
        assert_eq!(post_fired(&mut hubbed, &start, "41", 9_000), 200);
        let session = started(&hubbed, 0).0;
        let again = start.replace("startup", "resume");
        let stamp = fired(5_000, 9);
        for process in [Some("41"), None] {
            let token = hubbed.token.clone();
            let mut headers = vec![(crate::daemon::stamp::STAMP, stamp.as_str())];
            headers.extend(process.map(|id| (HARNESS_PROCESS, id)));
            let answer = hubbed.ask(
                "POST",
                "/hooks/claude-code",
                &token,
                &headers,
                again.as_bytes(),
            );
            assert_eq!(answer.status, 200);
            let call = hook("PreToolUse", "one");
            assert_eq!(post_fired(&mut hubbed, &call, "41", 1_000), 200);
            let mut watch = hubbed.hub.watched();
            assert!(watch.knows(session), "{process:?}");
            watch.begun.clear();
        }
    }

    /// The watch forgets such a start of a session that the tree holds no more, as one of a group that
    /// folded, once two ticks in a row say so and no earlier process runs.
    #[test]
    fn a_start_of_a_session_that_the_tree_holds_no_more_is_forgotten() {
        let session = draw_session(1);
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        watched.watch(&[session], 41, minute(1));
        watched.started(&[resumed(session)], None, minute(2));
        let mut tick = |held: bool| {
            watched.look(|_| false);
            watched.forget_starts(|_| held.then_some(None));
            watched.unnamed.len()
        };
        assert_eq!([tick(false), tick(false), tick(false)], [1; 3], "41 runs");
        told.ended(41);
        assert_eq!([tick(true), tick(false), tick(true), tick(false)], [1; 4]);
        assert_eq!(tick(false), 0, "Watched::forget_starts");
        let left = record(41, 7, "one", minute(3));
        watched.watch_record(session, &left, minute(3));
        assert!(!watched.holds(session), "its record is spent");
    }

    /// A harness was killed while no daemon ran, so nobody named its process, and the session goes on in one that
    /// nobody named either. The record that the first one left is spent while the watch keeps that start, so it
    /// ends nothing once an end took the start away. It is so too where the tick reads the record as the tree
    /// holds an end of the session, which the next event takes back.
    #[test]
    fn the_record_of_a_harness_that_nobody_named_ends_nothing_after_such_a_start() {
        for ended in [false, true] {
            let session = draw_session(1);
            let told = Arc::new(Told::default());
            told.ended(41);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.started(&[resumed(session)], None, minute(2));
            let left = record(41, 7, "one", minute(1));
            if ended {
                watched.name_record(session, &left, minute(1));
            } else {
                watched.watch_record(session, &left, minute(1));
            }
            assert!(!watched.holds(session), "the start stands");
            let end = SessionEnd {
                at: minute(60),
                cause: EndCause::Closed {},
            };
            watched.forget_starts(|_| Some(Some(&end)));
            assert!(
                watched.unnamed.is_empty(),
                "the premise: the end took the start away"
            );
            watched.watch_record(session, &left, minute(1));
            assert!(!watched.holds(session), "Watched::spends, ended: {ended}");
        }
    }

    /// After a start that named no harness, neither a record nor a hook of any process holds the session again,
    /// whether that one ran it before, runs or was killed, and whenever it was written. The process that a later
    /// start names does.
    #[test]
    fn a_session_whose_last_start_named_no_harness_is_held_by_no_earlier_process() {
        let [one, two] = [1, 2].map(draw_session);
        let told = Arc::new(Told::default());
        let begun = || {
            for process in [41, 42] {
                told.runs(process, 7);
            }
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[one, two], 41, minute(1));
            watched.started(&[resumed(one)], None, minute(2));
            assert!(!watched.knows(one) && !watched.holds(one), "the premise");
            watched
        };
        let named = |id, at: i64| record(id, 7, "one", minute(at));
        let not = |watched: &Watched, case: &str| {
            assert!(!watched.knows(one) && !watched.holds(one), "{case}");
            assert!(watched.knows(two), "{case}: another session");
        };
        for at in [1, 2, 3] {
            let mut watched = begun();
            watched.watch_record(one, &named(41, at), minute(at));
            not(&watched, "a record of the earlier process");
            watched.watch(&[one, two], 41, minute(at));
            not(&watched, "a hook of the earlier process");
            watched.started(&[resumed(one)], None, minute(4));
            watched.watch_record(one, &named(41, 5), minute(5));
            not(&watched, "a second such start");
            watched.watch(&[one], 42, minute(3));
            not(&watched, "a hook of before the second one");
        }
        for at in [1, 3] {
            let mut watched = begun();
            told.runs(41, 8);
            watched.watch_record(one, &named(41, at), minute(at));
            let mut killed = begun();
            told.ended(41);
            killed.watch_record(one, &named(41, at), minute(at));
            killed.watch(&[one], 41, minute(at));
            for watched in [&mut watched, &mut killed] {
                assert!(!watched.holds(one), "its process is gone");
                for _ in 0..3 {
                    let looked = watched.look(|_| false);
                    let gone = looked.gone.iter().any(|(session, _)| *session == one);
                    assert!(!gone, "the end of the earlier process is not its end");
                }
            }
        }
        let mut late = begun();
        late.watch_record(one, &named(42, 2), minute(2));
        late.watch(&[one], 42, minute(1));
        not(&late, "written before that start");
        late.watch(&[one], 42, minute(3));
        not(&late, "a process that was not named before");
        late.started(&[resumed(one)], Some(42.into()), minute(3));
        late.watch(&[one], 42, minute(3));
        assert!(late.knows(one), "a start named it");
        late.watch(&[one], 41, minute(4));
        assert!(late.knows(one), "and the watch follows as ever");
        told.ended(42);
        assert!(late.knows(one), "the later hook moved the session back");
        let mut again = begun();
        again.started(&[resumed(one)], Some(41.into()), minute(1));
        again.watch(&[one], 41, minute(1));
        not(&again, "an earlier start");
        again.started(&[resumed(one)], Some(41.into()), minute(3));
        again.watch(&[one], 41, minute(3));
        assert!(again.knows(one), "a later start that names it");
        // A start that names a process of which the system does not tell ends nothing of that, nor do the hooks
        // after it, and the next start does once the system tells.
        let mut untold = begun();
        told.fails(42);
        untold.started(&[resumed(one)], Some(42.into()), minute(3));
        untold.watch(&[one], 42, minute(3));
        not(&untold, "a process that the system does not tell of");
        told.runs(42, 7);
        untold.watch(&[one], 42, minute(4));
        not(&untold, "it tells now, and a hook is no start");
        untold.started(&[resumed(one)], Some(42.into()), minute(5));
        untold.watch(&[one], 42, minute(5));
        assert!(untold.knows(one), "it tells of the next start");
    }

    /// The end of a session takes away that its last start named no harness, where it came after that start.
    /// A session that was lost goes on with its next event, so there no process holds it, whether an earlier one
    /// runs or not.
    #[test]
    fn the_end_of_a_session_forgets_that_its_start_named_no_harness() {
        let session = draw_session(1);
        let end = |cause, at| {
            Some(SessionEnd {
                at: minute(at),
                cause,
            })
        };
        for (ended, runs, forgets) in [
            (None, true, false),
            (end(EndCause::Closed {}, 1), true, false),
            (end(EndCause::Closed {}, 2), true, true),
            (end(EndCause::Closed {}, 3), true, true),
            (end(EndCause::Lost {}, 3), true, false),
            (end(EndCause::Lost {}, 3), false, false),
        ] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[session], 41, minute(1));
            watched.started(&[resumed(session)], None, minute(2));
            if !runs {
                told.ended(41);
            }
            watched.look(|_| false);
            watched.forget_starts(|_| Some(ended.as_ref()));
            told.runs(41, 7);
            watched.watch(&[session], 41, minute(4));
            assert_eq!(watched.knows(session), forgets, "{ended:?}, runs: {runs}");
        }
    }

    /// Two harnesses ran a session that goes on in a third, which nobody named. The end that one of the first two
    /// reports names its process, so it is not that of the third, and neither a record nor a hook of the other
    /// holds the session again. It is so too where the start of the third comes only after that end, and where
    /// both of the first two are gone. The end of the third names no process, and forgets its start.
    #[test]
    fn an_end_that_names_its_harness_forgets_no_start_that_named_none() {
        let session = draw_session(1);
        for (by, other) in [(41, 43), (43, 41)] {
            for late in [false, true] {
                let case = format!("{by} reports its end, the start comes after it: {late}");
                let told = Arc::new(Told::default());
                told.runs(41, 7);
                told.runs(43, 7);
                let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
                watched.watch(&[session], 41, minute(1));
                watched.watch(&[session], 43, minute(1));
                let ticks = |watched: &mut Watched, at| {
                    let end = SessionEnd {
                        at: minute(at),
                        cause: EndCause::Closed {},
                    };
                    for _ in 0..2 {
                        for ended in watched.look(|_| true).done {
                            watched.let_go(ended);
                        }
                        watched.forget_starts(|_| Some(Some(&end)));
                    }
                    watched.unnamed.len()
                };
                let start = |watched: &mut Watched| {
                    watched.started(&[resumed(session)], None, minute(2));
                };
                if !late {
                    start(&mut watched);
                }
                watched.watch(&[session], by, minute(3));
                watched.reported_end(session, by, minute(3));
                told.ended(by);
                ticks(&mut watched, 3);
                if late {
                    start(&mut watched);
                }
                assert_eq!(ticks(&mut watched, 3), 1, "Watched::forget_starts: {case}");
                let named = record(other, 7, "one", minute(4));
                watched.watch_record(session, &named, minute(4));
                watched.watch(&[session], other, minute(4));
                assert!(!watched.knows(session), "{case}");
                watched.reported_end(session, other, minute(4));
                told.ended(other);
                assert_eq!(ticks(&mut watched, 4), 1, "none of them runs: {case}");
                assert_eq!(ticks(&mut watched, 5), 0, "the end of the third: {case}");
                assert!(watched.reported.is_empty(), "{case}");
            }
        }
    }

    /// The ends that two earlier harnesses report may come in the wrong order. The later of them is not the end
    /// of the one that nobody named, whichever was told last.
    #[test]
    fn of_the_ends_that_name_their_harness_the_latest_counts_and_not_the_last_told() {
        let session = draw_session(1);
        for ends in [[(43, 3), (41, 4)], [(41, 4), (43, 3)]] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            told.runs(43, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[session], 41, minute(1));
            watched.watch(&[session], 43, minute(1));
            watched.started(&[resumed(session)], None, minute(2));
            for (by, at) in ends {
                watched.reported_end(session, by, minute(at));
            }
            let mut left = |at| {
                let end = SessionEnd {
                    at: minute(at),
                    cause: EndCause::Closed {},
                };
                watched.forget_starts(|_| Some(Some(&end)));
                watched.unnamed.len()
            };
            assert_eq!(left(4), 1, "Watched::last_end: {ends:?}");
            assert_eq!(left(5), 0, "the end of the third");
        }
    }

    /// The end that the hook of a harness reports counts as the end of one that nobody named where the process
    /// that it names can be none, as `node`, which runs some installations of Claude Code.
    #[test]
    fn an_end_that_names_no_harness_forgets_such_a_start() {
        let session = draw_session(1);
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        told.runs(42, 7);
        told.plays(42, Role::Other);
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        watched.watch(&[session], 41, minute(1));
        watched.started(&[resumed(session)], Some(42.into()), minute(2));
        watched.reported_end(session, 42, minute(3));
        let end = SessionEnd {
            at: minute(3),
            cause: EndCause::Closed {},
        };
        assert_eq!(watched.unnamed.len(), 1, "the premise");
        watched.look(|_| true);
        watched.forget_starts(|_| Some(Some(&end)));
        assert!(watched.unnamed.is_empty(), "Watched::reported_end");
    }

    /// A second start that names none keeps the processes of before the first: the record of a harness that was
    /// killed between the two holds nothing after both are forgotten.
    #[test]
    fn a_second_start_that_names_none_keeps_the_processes_of_before_the_first() {
        let session = draw_session(1);
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        watched.watch(&[session], 41, minute(1));
        watched.started(&[resumed(session)], None, minute(2));
        told.ended(41);
        watched.look(|_| false);
        watched.started(&[resumed(session)], None, minute(3));
        let end = SessionEnd {
            at: minute(4),
            cause: EndCause::Closed {},
        };
        watched.forget_starts(|_| Some(Some(&end)));
        assert!(watched.unnamed.is_empty(), "the premise");
        watched.watch_record(session, &record(41, 7, "one", minute(1)), minute(1));
        assert!(!watched.holds(session), "Unnamed::before");
    }

    /// Of a start that names none and one of the same time that names its harness, the second counts,
    /// whichever comes first.
    #[test]
    fn a_start_that_names_its_harness_counts_before_one_of_the_same_time_that_names_none() {
        for named_first in [true, false] {
            let session = draw_session(1);
            let told = Arc::new(Told::default());
            told.runs(43, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            for id in if named_first {
                [Some(43), None]
            } else {
                [None, Some(43)]
            } {
                watched.started(&[resumed(session)], id.map(Into::into), minute(1));
            }
            watched.watch(&[session], 43, minute(1));
            assert!(watched.knows(session), "the named one first: {named_first}");
        }
    }

    /// The harness of a session was killed and left its record, and the session goes on in a second one that
    /// nobody named. An hour without a word ends the session, and its next event takes that back: the record
    /// of the first harness says nothing of the second, so it does not end the session once more. So it is
    /// where the first one was killed only after that hour, which ended nothing while it ran.
    #[test]
    fn the_record_of_a_killed_harness_ends_no_session_that_goes_on_after_a_quiet_hour() {
        for killed_first in [true, false] {
            a_quiet_hour_after_a_killed_harness(killed_first);
        }
    }

    fn a_quiet_hour_after_a_killed_harness(killed_first: bool) {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        let left = || vec![record(41, 7, "one", minute(0))];
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        hubbed.hub.looked(look_at(0, &["one"], left()));
        ticks(&mut hubbed, 1);
        if killed_first {
            told.ended(41);
        }
        clock.set(minute(1));
        let again = hook("SessionStart", "one").replace("startup", "resume");
        assert_eq!(post(&mut hubbed, &again, None), 200);
        hubbed.hub.looked(look_at(1, &["one"], left()));
        ticks(&mut hubbed, 3);
        assert_eq!(ends(&hubbed), Vec::<String>::new(), "it goes on");
        clock.set(minute(90));
        hubbed.hub.looked(look_at(90, &[], left()));
        ticks(&mut hubbed, 1);
        tick_quiet(&mut hubbed);
        let of_the_hour: &[&str] = if killed_first { &["lost"] } else { &[] };
        assert_eq!(ends(&hubbed), of_the_hour, "killed first: {killed_first}");
        told.ended(41);
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the premise: the quiet hour");
        clock.set(minute(91));
        let call = hook("PreToolUse", "one");
        assert_eq!(post(&mut hubbed, &call, None), 200);
        for at in 92..95 {
            clock.set(minute(at));
            hubbed.hub.looked(look_at(at, &["one"], left()));
            ticks(&mut hubbed, 2);
        }
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the session runs, and the record of a harness that was killed before it ended it"
        );
        assert!(!hubbed.hub.watched().knows(started(&hubbed, 0).0));
    }

    /// A hook that starts nothing asks the system of its process once, as each asked before there was
    /// anything to know of a start: the watch stands under a lock for that time.
    #[test]
    fn a_hook_that_starts_nothing_asks_the_system_once() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut hubbed = hub(&told);
        let start = hook("SessionStart", "one");
        assert_eq!(post(&mut hubbed, &start, Some("41")), 200);
        told.asked();
        let call = hook("PreToolUse", "one");
        assert_eq!(post(&mut hubbed, &call, Some("41")), 200);
        assert_eq!(told.asked(), [41]);
    }

    /// Who sends a hook of a test, and how it comes.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum By {
        /// Live, with the id of the process that it names.
        Process(&'static str),
        /// Live, and it names none.
        Nobody,
        /// Live, as the harness posts it itself with the key of the hooks.
        TheKey,
        /// Live, as the command of the status line posts it, whatever the input says.
        TheStatusLine,
        /// From the spool, in a frame that does not say its process.
        TheSpool,
        /// From the spool, in a frame that says this.
        Framed(Named),
    }

    /// Hands the hook `input` over as `by` says.
    fn hands(hubbed: &mut Hubbed, input: &str, by: By) {
        let token = hubbed.token.clone();
        let status = match by {
            By::Process(id) => post(hubbed, input, Some(id)),
            By::Nobody => post(hubbed, input, None),
            By::TheKey => {
                let given = hubbed.ask("POST", "/daemon/hook-key", &token, &[], b"{}");
                let given: serde_json::Value = serde_json::from_slice(&given.body).expect("a key");
                let key = format!("Bearer {}", given["key"].as_str().expect("a key"));
                let path = "/hooks/claude-code";
                hubbed.ask("POST", path, &key, &[], input.as_bytes()).status
            }
            By::TheStatusLine => {
                let line = br#"{"profile":null,"status":{"session_id":"one","cwd":"/work/shop","version":"2.1.300"}}"#;
                hubbed
                    .ask("POST", "/statusline/claude-code", &token, &[], line)
                    .status
            }
            By::TheSpool => spooled(hubbed, input, None, None),
            By::Framed(named) => spooled(hubbed, input, Some(named), None),
        };
        assert_eq!(status, 200, "{input} by {by:?}");
    }

    /// Hands the hook `input` over from the spool, in a frame that says `named` and with the stamp `stamp`, and
    /// gives its status.
    fn spooled(hubbed: &mut Hubbed, input: &str, named: Option<Named>, stamp: Option<&str>) -> u16 {
        let (token, host) = (hubbed.token.clone(), format!("127.0.0.1:{PORT}"));
        let mut headers = vec![("Host", host.as_str()), ("Authorization", token.as_str())];
        headers.extend(stamp.map(|stamp| (crate::daemon::stamp::STAMP, stamp)));
        let request = Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &headers,
            body: input.as_bytes(),
        };
        let note = Note {
            process: named,
            ..Note::default()
        };
        let Served::Waits(waiting) = hubbed.hub.serve_spooled(&request, &note, None, None) else {
            panic!("a hook of the spool is a job of the hub");
        };
        hubbed.hub.answer_kept(waiting.kept_now()).status
    }

    /// The word of a frame that names the process `id`, made at `made` in this boot of the system.
    fn framed(id: u32, made: u64) -> Named {
        Named::One(Process { id, made }, keeper::boot())
    }

    /// The word of a frame that names the process `id`, made at `made` in another boot of the system.
    fn of_another_boot(id: u32, made: u64) -> Named {
        Named::One(Process { id, made }, Some(Uuid::from_u128(0x0b)))
    }

    /// A story of hooks over the hub, one a minute.
    struct Story {
        told: Arc<Told>,
        clock: Arc<SimulatedClock>,
        hubbed: Hubbed,
        at: i64,
    }

    impl Story {
        /// The processes 41 and 43 are harnesses, and 44 runs another program.
        fn new() -> Self {
            let told = Arc::new(Told::default());
            for id in [41, 43, 44] {
                told.runs(id, 7);
            }
            told.plays(44, Role::Other);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let hubbed = hub_clocked(&told, &clock);
            Self {
                told,
                clock,
                hubbed,
                at: 0,
            }
        }

        /// The hook `what` comes a minute after the last one, and the tick after it. It is a point of the
        /// harness, or the source of a `SessionStart`.
        fn says(&mut self, what: &str, by: By) -> &mut Self {
            self.tells(what, by);
            tick(&mut self.hubbed);
            self
        }

        /// The hook `what` comes so, and no tick after it.
        fn tells(&mut self, what: &str, by: By) -> &mut Self {
            self.at += 1;
            self.clock.set(minute(self.at));
            let input = match what {
                "startup" | "resume" => hook("SessionStart", "one").replace("startup", what),
                _ => hook(what, "one").replace("\"t1\"", &format!("\"t{}\"", self.at)),
            };
            hands(&mut self.hubbed, &input, by);
            self
        }

        /// Whether the watch knows the session.
        fn knows(&self) -> bool {
            let session = started(&self.hubbed, 0).0;
            self.hubbed.hub.watched().knows(session)
        }
    }

    /// Another harness than the one that the hooks named acts in the session: its hook comes live and names no
    /// process, or one that runs another program. From then on the session is
    /// not known until the next start that names its harness, however it was known before: by the start of
    /// the named one, by a start beside the other one, or by a hook after an end that named nobody.
    #[test]
    fn an_act_that_names_no_harness_makes_the_session_unknown_until_the_next_start() {
        let first = By::Process("41");
        let third = By::Process("43");
        for before in [
            &[("startup", first)][..],
            &[
                ("startup", first),
                ("resume", By::Nobody),
                ("resume", third),
            ],
            &[
                ("startup", first),
                ("resume", third),
                ("resume", By::Nobody),
                ("SessionEnd", By::TheSpool),
                ("PreToolUse", third),
            ],
            &[
                ("startup", first),
                ("resume", By::Nobody),
                ("resume", By::TheSpool),
                ("SessionEnd", By::Nobody),
                ("PreToolUse", first),
            ],
        ] {
            for by in [By::Nobody, By::Process("44")] {
                let mut story = Story::new();
                for (what, by) in before {
                    story.says(what, *by);
                }
                assert!(story.knows(), "the premise: {before:?}");
                story.says("PreToolUse", by);
                assert!(!story.knows(), "{by:?} after {before:?}");
                story.says("PreToolUse", first).says("PreToolUse", third);
                assert!(!story.knows(), "the others act: {by:?} after {before:?}");
                story.says("resume", third);
                assert!(story.knows(), "a start names one: {by:?} after {before:?}");
            }
        }
    }

    /// A hook of the spool may be of the harness that was named, an end is forgotten with the session that it
    /// ended, and an act of before the last start says nothing of what runs after it: none of them leaves a
    /// session unknown.
    #[test]
    fn what_says_nothing_of_another_harness_leaves_the_session_known() {
        let mut story = Story::new();
        story.says("startup", By::Process("41"));
        story.says("PreToolUse", By::TheSpool);
        assert!(story.knows(), "a hook of the spool");
        story.says("SessionEnd", By::Nobody);
        story.says("PreToolUse", By::Process("41"));
        assert!(story.knows(), "an end");
        story.says("resume", By::Process("43"));
        let late = hook("PreToolUse", "one").replace("\"t1\"", "\"late\"");
        let before = -(story.at - 1) * 60_000;
        assert_eq!(post_fired_unnamed(&mut story.hubbed, &late, before, 9), 200);
        assert!(story.knows(), "an act of before the last start");
    }

    /// A person whose harness names no process in its hooks keeps the session that its record makes known.
    /// Once a hook names a harness of it, one that names none is of another.
    #[test]
    fn a_session_that_a_record_alone_names_stays_known_by_it() {
        let mut story = Story::new();
        let looks = |story: &mut Story| {
            let left = vec![record(41, 7, "one", minute(story.at))];
            story.hubbed.hub.looked(look_at(story.at, &["one"], left));
            tick(&mut story.hubbed);
        };
        story.says("startup", By::Nobody);
        looks(&mut story);
        assert!(story.knows(), "the premise: by its record");
        for by in [By::Nobody, By::TheKey, By::Process("44")] {
            story.says("PreToolUse", by);
            assert!(story.knows(), "{by:?}");
        }
        story.says("PreToolUse", By::Process("41"));
        story.says("PreToolUse", By::Nobody);
        looks(&mut story);
        assert!(!story.knows(), "a hook named the harness");
    }

    /// The frame of the spool says which process ran its hook, or that the harness named none, and the hook then
    /// counts as one that comes live. One of an earlier process whose id another one has by now does not name
    /// that other one, also where that one was made at the same time of another boot, and one that runs another
    /// program is no harness.
    #[test]
    fn a_hook_of_the_spool_counts_as_a_live_one_where_its_frame_says_its_process() {
        let runs = |id: u32| By::Framed(framed(id, 7));
        let nobody = By::Framed(Named::None);
        let of_before = By::Framed(framed(43, 6));
        let of_a_boot_before = By::Framed(of_another_boot(43, 7));
        let first = By::Process("41");
        for (hooks, by) in [
            (&[("startup", runs(41))][..], Some(41)),
            (&[("startup", first), ("resume", runs(43))], Some(43)),
            (&[("startup", first), ("resume", nobody)], None),
            (&[("startup", first), ("PreToolUse", nobody)], None),
            (&[("startup", first), ("PreToolUse", runs(44))], None),
            (
                &[("startup", first), ("resume", nobody), ("resume", runs(43))],
                Some(43),
            ),
            (
                &[
                    ("startup", first),
                    ("resume", By::Nobody),
                    ("resume", of_before),
                    ("PreToolUse", By::Process("43")),
                ],
                None,
            ),
            (&[("startup", first), ("PreToolUse", of_before)], Some(41)),
            (
                &[("startup", first), ("PreToolUse", of_a_boot_before)],
                Some(41),
            ),
            (
                &[
                    ("startup", first),
                    ("resume", By::Nobody),
                    ("resume", of_a_boot_before),
                ],
                None,
            ),
        ] {
            let mut story = Story::new();
            for (what, by) in hooks {
                story.says(what, *by);
            }
            // The session's own harness stands first, and the others that were named after it.
            let own = story.hubbed.hub.watched().harnesses()[0].1.id();
            assert_eq!(story.knows().then_some(own), by, "{hooks:?}");
        }
    }

    /// A harness ran and went while the daemon was down, and its hooks waited in the spool. Their frame says its
    /// process, so the ticks end the session, and no hour of silence has to pass. The id may be of another process by
    /// now: one that was made at another time, one of another boot, or one of another user, of which the system says
    /// nothing.
    #[test]
    fn a_harness_that_went_while_the_daemon_was_down_ends_its_session_by_the_word_of_the_spool() {
        for (named, is_refused, ended) in [
            (framed(41, 7), false, &[][..]),
            (framed(41, 6), false, &["lost"]),
            (of_another_boot(41, 7), false, &["lost"]),
            (framed(41, 7), true, &["lost"]),
        ] {
            let mut story = Story::new();
            if is_refused {
                story.told.refuses(41);
            }
            let by = By::Framed(named);
            story.says("startup", by);
            story.says("PreToolUse", by);
            ticks(&mut story.hubbed, 2);
            assert_eq!(
                ends(&story.hubbed),
                ended,
                "{named:?}, refused: {is_refused}"
            );
        }
    }

    /// The harness of a session runs, and a frame names another process of its id: one made at another time, or in
    /// another boot. That one is gone, so its hook changes nothing of the session, whenever it was fired.
    #[test]
    fn a_frame_of_an_earlier_process_of_the_same_id_takes_no_session_from_the_one_that_runs() {
        for named in [framed(41, 6), of_another_boot(41, 7)] {
            let mut story = Story::new();
            story.says("startup", By::Process("41"));
            story.says("PreToolUse", By::Framed(named));
            assert!(story.knows(), "{named:?}");
            ticks(&mut story.hubbed, 3);
            assert_eq!(ends(&story.hubbed), Vec::<String>::new(), "{named:?}");
            story.told.ended(41);
            ticks(&mut story.hubbed, 2);
            assert_eq!(ends(&story.hubbed), ["lost"], "it is held: {named:?}");
        }
    }

    /// A frame reports the end of a harness whose id another program has by now. The end is that harness's own and
    /// not one of a harness that nobody names, which still runs in the session: so it stays unknown.
    #[test]
    fn an_end_in_a_frame_is_of_the_harness_that_it_names_and_not_of_the_one_with_its_id_now() {
        let mut story = Story::new();
        story.says("startup", By::Process("41"));
        story.says("resume", By::Nobody);
        story.told.runs(43, 8);
        story.told.plays(43, Role::Other);
        story.says("SessionEnd", By::Framed(framed(43, 7)));
        story.says("PreToolUse", By::Process("41"));
        assert!(!story.knows(), "the one that nobody names still runs");
    }

    /// A start that was taken from a frame that did not say its process says it as it comes again, and the watch
    /// takes it then.
    #[test]
    fn a_start_that_comes_again_with_its_process_makes_the_session_known() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        told.runs(43, 7);
        let mut hubbed = hub(&told);
        let start = hook("SessionStart", "one");
        assert_eq!(post_fired(&mut hubbed, &start, "41", 9_000), 200);
        let session = started(&hubbed, 0).0;
        let (again, stamp) = (start.replace("startup", "resume"), fired(5_000, 9));
        for (named, knows) in [(None, false), (Some(framed(43, 7)), true)] {
            assert_eq!(spooled(&mut hubbed, &again, named, Some(&stamp)), 200);
            assert_eq!(hubbed.hub.watched().knows(session), knows, "{named:?}");
        }
    }

    /// A hook that says that its harness named no process counts once. As it comes again it says nothing more of a
    /// session that a harness took up after it, also in a daemon that knows no more when that was.
    #[test]
    fn an_act_that_names_no_harness_and_comes_again_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        told.runs(43, 7);
        let mut hubbed = hub(&told);
        let start = hook("SessionStart", "one");
        assert_eq!(post_fired(&mut hubbed, &start, "41", 9_000), 200);
        let session = started(&hubbed, 0).0;
        let (act, stamp) = (hook("PreToolUse", "one"), fired(7_000, 9));
        let acts = |hubbed: &mut Hubbed| {
            let status = spooled(hubbed, &act, Some(Named::None), Some(&stamp));
            assert_eq!(status, 200);
            hubbed.hub.watched().knows(session)
        };
        assert!(!acts(&mut hubbed), "the premise: an act that names none");
        let resume = start.replace("startup", "resume");
        assert_eq!(post_fired(&mut hubbed, &resume, "43", 5_000), 200);
        assert!(hubbed.hub.watched().knows(session), "the premise: 43");
        hubbed.hub.watched().begun.clear();
        assert!(acts(&mut hubbed), "it was taken before");
    }

    /// What names no process whoever sent it says nothing of another harness, in a session that Hive launched and
    /// in one that a person started: the status line, and a hook that the harness posts itself. The session stays
    /// known, and held by its harness, whose end the ticks find.
    #[test]
    fn what_no_harness_names_its_process_in_leaves_the_session_known_and_held() {
        for is_launched in [false, true] {
            for by in [By::TheStatusLine, By::TheKey] {
                let mut story = Story::new();
                story.says("startup", By::Process("41"));
                if is_launched {
                    launched(&mut story.hubbed, "one");
                }
                story.says("PreToolUse", By::Process("41"));
                story.says("PreToolUse", by).says("PreToolUse", by);
                let case = format!("{by:?}, launched: {is_launched}");
                assert!(story.knows(), "{case}");
                story.told.says(41, Seen::Gone);
                ticks(&mut story.hubbed, 3);
                assert_eq!(ends(&story.hubbed).len(), 1, "{case}");
                let mut story = Story::new();
                story.says("startup", By::Process("41"));
                story.says("PreToolUse", By::Nobody).says("PreToolUse", by);
                story
                    .says("resume", By::Process("43"))
                    .says("PreToolUse", by);
                assert!(story.knows(), "after a start that names one: {case}");
            }
        }
    }

    /// A harness that nobody names ends in order, and the earlier one goes on: its next hook makes the session known,
    /// whether a tick came between them or not. What such a harness does after that end is of another one, and makes
    /// the session unknown again.
    #[test]
    fn a_harness_that_names_none_is_done_with_its_own_end() {
        let first = By::Process("41");
        for by in [By::Nobody, By::Process("44"), By::Framed(Named::None)] {
            for (before, knows) in [
                (&["resume", "PreToolUse", "SessionEnd"][..], true),
                (&["PreToolUse", "SessionEnd"], true),
                (&["SessionEnd"], true),
                (&["resume", "SessionEnd", "PreToolUse"], false),
                (&["resume", "SessionEnd", "resume"], false),
                (&["resume", "PreToolUse"], false),
            ] {
                for ticks in [false, true] {
                    let mut story = Story::new();
                    story.says("startup", first);
                    for what in before {
                        story.tells(what, by);
                    }
                    if ticks {
                        tick(&mut story.hubbed);
                    }
                    story.tells("PreToolUse", first);
                    let case = format!("{before:?} by {by:?}, a tick: {ticks}");
                    assert_eq!(story.knows(), knows, "{case}");
                    story.tells("PreToolUse", by).tells("PreToolUse", first);
                    assert!(!story.knows(), "another one acts: {case}");
                    story.says("resume", first);
                    assert!(story.knows(), "a start names one: {case}");
                }
            }
        }
    }

    /// An end that the harness posts itself with the key, or that comes by the spool, names no process whoever ended.
    /// So it takes nothing back of what a harness that nobody names did, where the session goes on before a tick.
    #[test]
    fn an_end_that_may_be_of_any_harness_takes_no_act_back_before_a_tick() {
        for end in [By::TheKey, By::TheSpool] {
            let mut story = Story::new();
            story.says("startup", By::Process("41"));
            story.tells("PreToolUse", By::Nobody);
            story.tells("SessionEnd", end);
            story.says("PreToolUse", By::Process("41"));
            assert!(!story.knows(), "an end by {end:?}");
        }
    }

    /// The clock is set back after an act of a harness that nobody names, and that one ends: the end is the later of
    /// the two all the same, and the next hook of the first harness makes the session known.
    #[test]
    fn an_end_after_the_clock_was_set_back_counts() {
        let mut story = Story::new();
        story.says("startup", By::Process("41"));
        story.at = 20;
        story.tells("PreToolUse", By::Nobody);
        story.at = 4;
        story.tells("SessionEnd", By::Nobody);
        story.tells("PreToolUse", By::Process("41"));
        assert!(story.knows());
    }

    /// The clock is set back after an act that names no harness, and the harness acts again. That act has the time
    /// that the clock says now, so a start that was fired before it and comes late is the earlier one, and a start
    /// that was fired after it makes the session known.
    #[test]
    fn an_act_after_the_clock_was_set_back_counts_from_its_own_time() {
        let session = draw_session(1);
        let again = [Start {
            session,
            resumed: true,
        }];
        for ended_before in [false, true] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
            watched.watch(&[session], 41, minute(1));
            watched.acts_unnamed(&[session], minute(20));
            if ended_before {
                watched.ends_unnamed(&[session], minute(20));
            }
            watched.come_live(&[session], minute(5), minute(5));
            watched.acts_unnamed(&[session], minute(5));
            for (fired, now, knows) in [(4, 6, false), (7, 7, true)] {
                watched.come_live(&[session], minute(fired), minute(now));
                watched.started(&again, Some(41.into()), minute(fired));
                watched.watch(&[session], 41, minute(fired));
                let case = format!("a start at {fired}, an end before: {ended_before}");
                assert_eq!(watched.knows(session), knows, "{case}");
            }
        }
    }

    /// Of a harness that nobody names the watch takes what was fired before its end for its own, also where it comes
    /// after that end: an act, and a start of the spool.
    #[test]
    fn what_was_fired_before_an_end_that_names_none_changes_nothing_after_it() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let session = draw_session(1);
        let again = [Start {
            session,
            resumed: true,
        }];
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        watched.watch(&[session], 41, minute(1));
        watched.acts_unnamed(&[session], minute(2));
        watched.ends_unnamed(&[session], minute(1));
        watched.watch(&[session], 41, minute(3));
        assert!(!watched.knows(session), "an end of before the act");
        watched.ends_unnamed(&[session], minute(9));
        watched.watch(&[session], 41, minute(10));
        assert!(watched.knows(session), "the end");
        watched.acts_unnamed(&[session], minute(7));
        watched.started(&again, None, minute(8));
        assert!(watched.knows(session), "both were fired before the end");
        watched.started(&again, None, minute(11));
        watched.watch(&[session], 41, minute(12));
        assert!(!watched.knows(session), "a start after it");
    }

    /// Each start counts whose hook says that its harness names no process, or names one that is no harness, and so
    /// does the first act that says so in a session of which a hook named a harness. What names no process
    /// whichever harness it is counts for nothing, and neither does one that names its harness.
    #[test]
    fn the_starts_that_name_no_process_are_counted() {
        for (hooks, count) in [
            (
                &[("startup", By::Nobody), ("PreToolUse", By::Nobody)][..],
                1,
            ),
            (&[("startup", By::Process("44")), ("resume", By::Nobody)], 2),
            (
                &[
                    ("startup", By::Process("41")),
                    ("PreToolUse", By::Nobody),
                    ("PreToolUse", By::Nobody),
                ],
                1,
            ),
            (&[("startup", By::Process("41")), ("resume", By::Nobody)], 1),
            (
                &[
                    ("startup", By::Process("41")),
                    ("PreToolUse", By::TheStatusLine),
                    ("PreToolUse", By::TheKey),
                    ("resume", By::TheSpool),
                    ("PreToolUse", By::Process("41")),
                ],
                0,
            ),
        ] {
            let mut story = Story::new();
            let mut last = None;
            for (at, (what, by)) in (1..).zip(hooks) {
                let before = story.hubbed.hub.watched().nameless.hooks;
                story.says(what, *by);
                if story.hubbed.hub.watched().nameless.hooks > before {
                    last = Some(minute(at));
                }
            }
            let nameless = Nameless { hooks: count, last };
            assert_eq!(story.hubbed.hub.watched().nameless, nameless, "{hooks:?}");
        }
    }

    /// The times of the acts are held against those of the starts. A start that comes late and was fired between
    /// two acts of a harness that nobody names is the earlier one, and where the clock was set back after the
    /// start of the named one, an act of any such harness is the later one.
    #[test]
    fn an_act_after_a_start_leaves_the_session_unknown_whatever_the_order_and_the_clock() {
        for acts_again in [true, false] {
            let mut story = Story::new();
            story.says("startup", By::Process("41"));
            story.says("PreToolUse", By::Nobody);
            story.at = 5;
            if acts_again {
                story.says("PreToolUse", By::Nobody);
            }
            let start = hook("SessionStart", "one").replace("startup", "resume");
            let between = fired(-4 * 60_000, 9);
            assert_eq!(post_stamped(&mut story.hubbed, &start, "43", &between), 200);
            assert_eq!(story.knows(), !acts_again, "it acts again: {acts_again}");
        }
        for by in [By::Nobody, By::Process("44")] {
            let mut story = Story::new();
            story.at = 9;
            story.says("startup", By::Process("41"));
            story.at = 4;
            story.says("PreToolUse", by);
            assert!(!story.knows(), "after the clock was set back: {by:?}");
        }
    }

    /// The first act of a harness that nobody names is kept, and the ones after it ask the system of nothing.
    #[test]
    fn an_act_that_names_no_process_asks_the_system_of_nothing() {
        let mut story = Story::new();
        story.says("startup", By::Process("41"));
        let call = |n: u32| hook("PreToolUse", "one").replace("\"t1\"", &format!("\"c{n}\""));
        for n in 0..3 {
            story.told.asked();
            hands(&mut story.hubbed, &call(n), By::Nobody);
            assert_eq!(story.told.asked(), Vec::<u32>::new(), "act {n}");
        }
    }

    /// Over the hub, the tick forgets such a start once the session ended after it, and not where the session
    /// ended before it and goes on.
    #[test]
    fn a_tick_forgets_a_start_that_named_no_harness_once_the_session_ended_after_it() {
        for goes_on in [false, true] {
            let told = Arc::new(Told::default());
            told.runs(41, 1);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            let mut order = vec![("SessionStart", Some("41")), ("SessionStart", None)];
            order.insert(if goes_on { 1 } else { 2 }, ("SessionEnd", None));
            for (at, (point, process)) in (1..).zip(order) {
                clock.set(minute(at));
                let mut input = hook(point, "one");
                if process.is_none() {
                    input = input.replace("startup", "resume");
                }
                assert_eq!(post(&mut hubbed, &input, process), 200);
            }
            let session = started(&hubbed, 0).0;
            ticks(&mut hubbed, 3);
            clock.set(minute(4));
            let call = hook("PreToolUse", "one");
            assert_eq!(post(&mut hubbed, &call, Some("41")), 200);
            let watch = hubbed.hub.watched();
            assert_eq!(watch.knows(session), !goes_on, "it goes on: {goes_on}");
        }
    }

    /// The first of two harnesses of a session ends in order after the second started, which nobody named: its
    /// end names its process, which goes then. The second goes on, so nothing of the first ends the session as
    /// lost.
    #[test]
    fn an_end_of_the_earlier_harness_loses_no_session_that_goes_on_in_an_unnamed_one() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        let resume = hook("SessionStart", "one").replace("startup", "resume");
        for (at, (input, process)) in (1..).zip([
            (hook("SessionStart", "one"), Some("41")),
            (resume, None),
            (hook("SessionEnd", "one"), Some("41")),
            (hook("PreToolUse", "one"), None),
        ]) {
            clock.set(minute(at));
            assert_eq!(post(&mut hubbed, &input, process), 200);
        }
        assert!(!hubbed.hub.watched().holds(started(&hubbed, 0).0));
        told.ended(41);
        ticks(&mut hubbed, 3);
        assert!(!ends(&hubbed).contains(&"lost".to_owned()));
    }

    /// Two harnesses ran a session, and it goes on in a third that nobody named. One of the first two ends in
    /// order, the third goes on, and then the other one acts: the session is not known by it, and nothing ends
    /// it as lost. Once the third ends as well, the next hook of a harness that runs is the session's.
    #[test]
    fn an_end_of_one_of_two_earlier_harnesses_makes_the_other_known_for_none() {
        for (by, other) in [("41", "43"), ("43", "41")] {
            let told = Arc::new(Told::default());
            told.runs(41, 1);
            told.runs(43, 1);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            let start = hook("SessionStart", "one");
            let resume = start.replace("startup", "resume");
            let end = hook("SessionEnd", "one");
            let call = |n: u32| hook("PreToolUse", "one").replace("\"t1\"", &format!("\"t{n}\""));
            for (at, input, process) in [
                (1, start, Some("41")),
                (2, resume.clone(), Some("43")),
                (3, resume, None),
                (4, end.clone(), Some(by)),
            ] {
                clock.set(minute(at));
                assert_eq!(post(&mut hubbed, &input, process), 200);
            }
            told.ended(by.parse().expect("an id"));
            ticks(&mut hubbed, 2);
            let session = started(&hubbed, 0).0;
            for (at, process) in [(5, None), (6, Some(other))] {
                clock.set(minute(at));
                let call = call(u32::try_from(at).expect("small"));
                assert_eq!(post(&mut hubbed, &call, process), 200);
                ticks(&mut hubbed, 2);
                assert!(!hubbed.hub.watched().knows(session), "{by} ended, at {at}");
            }
            assert!(!ends(&hubbed).contains(&"lost".to_owned()));
            clock.set(minute(7));
            assert_eq!(post(&mut hubbed, &end, None), 200);
            ticks(&mut hubbed, 2);
            clock.set(minute(8));
            assert_eq!(post(&mut hubbed, &call(8), Some(other)), 200);
            assert!(
                hubbed.hub.watched().knows(session),
                "{by} ended, and the third"
            );
        }
    }

    /// A question of the system that fails is no answer that the harness is gone: the session
    /// stays, a tick whose question fails does not find the harness gone, and the second tick in a
    /// row that finds it gone ends it `lost`.
    #[test]
    fn a_question_of_the_system_that_failed_ends_no_session() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.fails(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a failed question of the system ends nothing"
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "and the session stays watched"
        );
        told.ended(41);
        tick(&mut hubbed);
        told.fails(41);
        tick(&mut hubbed);
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a tick whose question failed between two that find the harness gone ends nothing"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the second tick in a row that finds it gone ends it"
        );
    }

    /// A harness whose id the system answered of at a hook, and refuses later, is gone: its id
    /// names a process of another user now. A hook whose process the system refuses is not
    /// watched, and a later hook of a watched session whose process the system refuses leaves the
    /// session as the watch held it.
    #[test]
    fn a_harness_whose_id_the_system_then_refuses_is_gone() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.refuses(42);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "two"), Some("42")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the session of a process that the system refuses to say anything of is not watched"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a harness that runs ends nothing"
        );
        told.refuses(41);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "a hook whose process the system refuses leaves the session watched"
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the ticks after the system refuses the question of the harness end its session"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty());
    }

    /// At a hook, a question of the system that fails leaves the watch of the session on the
    /// process that the hook names, and holds a session that the hook moves to another process,
    /// where the system does not say that the process that it watched runs either (the question of
    /// it fails here as well), as unanswered: that process is no longer its harness, and no tick
    /// finds the new one gone.
    #[test]
    fn a_hook_whose_question_failed_keeps_the_watch_of_its_own_process_alone() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        for session in ["one", "two"] {
            assert_eq!(
                post(&mut hubbed, &hook("SessionStart", session), Some("41")),
                200
            );
        }
        told.fails(41);
        told.fails(42);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "two"), Some("42")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            2,
            "the session of the same process stays watched, and the moved one is held unanswered"
        );
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "only the session of the same process"
        );
    }

    #[test]
    fn a_session_that_reported_its_end_is_watched_no_more() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionEnd", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["closed"],
            "a session that ended is not lost"
        );
        assert!(hubbed.hub.watched().is_empty());
    }

    /// What a climb looks for of the sessions of `watched`: each process that runs one, once.
    fn processes_of(watched: &Watched) -> Vec<(u32, u64)> {
        let mut processes: Vec<(u32, u64)> = watched
            .harnesses()
            .into_iter()
            .filter_map(|(_, held)| match held {
                Held::Under(process) => Some((process.id, process.made)),
                Held::Gone(_) | Held::Unanswered(_) => None,
            })
            .collect();
        processes.sort_unstable();
        processes
    }

    /// Any program of the user can send a hook. One that names another process moves what the watch
    /// follows, and an end that no harness reported lets go of it, and neither takes away the process
    /// that was named before while that process runs.
    #[test]
    fn a_later_hook_and_a_reported_end_take_no_named_process_away_while_it_runs() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(77, 3);
        let mut hubbed = hub(&told);
        let post = |hubbed: &mut Hubbed, point: &str, process| {
            assert_eq!(post(hubbed, &hook(point, "one"), Some(process)), 200);
        };
        post(&mut hubbed, "SessionStart", "41");
        assert_eq!(processes_of(&hubbed.hub.watched()), [(41, 1)]);
        post(&mut hubbed, "PreToolUse", "77");
        assert_eq!(
            processes_of(&hubbed.hub.watched()),
            [(41, 1), (77, 3)],
            "the hook adds the process that it names"
        );
        post(&mut hubbed, "SessionEnd", "77");
        for _ in 0..3 {
            tick(&mut hubbed);
        }
        assert!(hubbed.hub.watched().is_empty(), "the session is let go");
        assert_eq!(
            processes_of(&hubbed.hub.watched()),
            [(41, 1), (77, 3)],
            "both processes run, and each is a session's still"
        );
        // A question that fails is no answer that the process is gone; its end is one, and so is a
        // later process under its id.
        told.fails(41);
        told.runs(77, 9);
        tick(&mut hubbed);
        assert_eq!(processes_of(&hubbed.hub.watched()), [(41, 1)]);
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(processes_of(&hubbed.hub.watched()), []);
    }

    /// A process that runs no program of a harness is none, whoever names it: the hook is taken for
    /// its events, and the watch stays as it was, so a session that nothing else named a process of
    /// has no known one. It is said once for each process and session, while the process runs.
    #[test]
    fn a_process_that_can_be_no_harness_counts_for_no_session_and_is_said_once() {
        let told = Arc::new(Told::default());
        let (said, lines) = Diagnostics::new();
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>).saying(&said);
        let (one, two) = (draw_session(1), draw_session(2));
        // The terminal of the person, and a harness.
        told.runs(77, 3);
        told.plays(77, Role::Other);
        told.runs(41, 7);
        watched.watch(&[one, two], 77, minute(0));
        assert_eq!(watched.harnesses(), []);
        assert!(!watched.knows(one) && !watched.holds(one));
        let line = |session: SessionId| {
            format!("the process 77 was named as the harness of the session {session} and runs no")
        };
        let words = lines.taken();
        assert_eq!(words.lines().count(), 2, "{words}");
        assert!(
            words.contains(&line(one)) && words.contains(&line(two)),
            "{words}"
        );
        watched.watch(&[one], 41, minute(1));
        assert!(watched.knows(one));
        // Neither a later hook nor a record of it takes the session away, and neither is said again.
        watched.watch(&[one], 77, minute(2));
        watched.watch_record(one, &record(77, 3, "one", minute(3)), minute(3));
        watched.name_record(one, &record(77, 3, "one", minute(3)), minute(3));
        assert_eq!(processes_of(&watched), [(41, 7)]);
        assert_eq!(gone(&mut watched), []);
        watched.watch(&[one], 77, minute(4));
        assert_eq!(lines.taken(), "", "it was said");
        // Another process of its id is another one.
        told.runs(77, 4);
        assert_eq!(gone(&mut watched), []);
        watched.watch(&[one], 77, minute(5));
        assert!(lines.taken().contains(&line(one)));
        // The hub says it, and takes the hook all the same.
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("77")),
            200
        );
        assert!(hubbed.hub.watched().is_empty());
        assert!(kinds(&hubbed).contains(&"session.started".to_owned()));
    }

    /// A process whose program the system does not say is one whose question was not answered: the
    /// session is held so, and is not known to run in it once it is found to be none.
    #[test]
    fn a_process_whose_program_the_system_does_not_say_is_held_as_unanswered() {
        let told = Arc::new(Told::default());
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        let session = draw_session(1);
        told.runs(41, 7);
        told.plays(41, Role::Untold);
        watched.watch(&[session], 41, minute(0));
        assert_eq!(watched.harnesses(), [(session, Held::Unanswered(41))]);
        assert!(
            watched.holds(session) && !watched.knows(session),
            "no climb is sure to find it, so its process is not known"
        );
        told.plays(41, Role::Harness);
        watched.watch(&[session], 41, minute(1));
        assert_eq!(processes_of(&watched), [(41, 7)]);
        assert!(watched.knows(session));
        // Neither is one of whose process the system says nothing at all.
        let other = draw_session(2);
        told.fails(42);
        watched.watch(&[other], 42, minute(1));
        assert!(watched.holds(other) && !watched.knows(other));
    }

    /// Whether the system shows the environment of a harness is asked once, as a hook names it, and
    /// kept with the process: a later hook and the end of the session take it away no more than the
    /// process, which counts until it runs no more. Where the system did not say it, each tick
    /// asks again, once for all the sessions of the process.
    #[test]
    fn a_harness_with_more_rights_is_told_once_and_for_as_long_as_it_runs() {
        let told = Arc::new(Told::default());
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        let [one, two] = [1, 2].map(draw_session);
        told.runs(41, 7);
        told.runs(42, 7);
        told.shows(42, Shown::Closed);
        watched.watch(&[one], 41, minute(0));
        assert_eq!(watched.closed(), None);
        watched.watch(&[two], 42, minute(0));
        assert_eq!(watched.closed(), Some((two, 42)));
        assert_eq!(told.asked_shown(), [41, 42]);
        watched.watch(&[two], 42, minute(1));
        assert_eq!(watched.look(|_| false), Looked::default());
        assert_eq!(told.asked_shown(), Vec::<u32>::new(), "it is kept");
        watched.watch(&[two], 41, minute(2));
        watched.let_go(two);
        assert_eq!(watched.closed(), Some((two, 42)), "it still runs");
        told.ended(42);
        watched.look(|_| false);
        assert_eq!(watched.closed(), None, "it runs no more");
        // A process of which the system did not say it.
        told.asked_shown();
        told.runs(43, 7);
        told.shows(43, Shown::Unsaid);
        watched.watch(&[one, two], 43, minute(3));
        assert_eq!((watched.closed(), told.asked_shown()), (None, vec![43]));
        watched.look(|_| false);
        assert_eq!((watched.closed(), told.asked_shown()), (None, vec![43]));
        told.shows(43, Shown::Closed);
        watched.look(|_| false);
        assert!(watched.closed().is_some_and(|(_, id)| id == 43));
        assert_eq!(told.asked_shown(), [43]);
    }

    /// A session whose last word named a process that did not run is one of which no process is
    /// known, so its answers are told from the person's by nothing.
    #[test]
    fn a_session_held_as_gone_is_one_of_which_no_process_is_known() {
        let told = Arc::new(Told::default());
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        let session = draw_session(1);
        watched.watch(&[session], 41, minute(0));
        assert!(watched.holds(session) && !watched.knows(session));
        told.runs(42, 7);
        watched.watch(&[session], 42, minute(1));
        assert!(watched.knows(session));
    }

    /// The process of a record is a session's as well where the watch does not follow the session by
    /// it, as one that ended, and only where it is the process that the record names.
    #[test]
    fn a_record_names_the_process_of_a_session_that_the_watch_does_not_follow() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        let session = draw_session(1);
        watched.name_record(session, &record(41, 8, "one", minute(0)), minute(0));
        assert_eq!(processes_of(&watched), [], "a later process of its id");
        watched.name_record(session, &record(41, 7, "one", minute(0)), minute(0));
        assert_eq!(processes_of(&watched), [(41, 7)]);
        assert!(!watched.holds(session), "the watch follows it no more");
        // The hub names it so on the tick, for a session that a hook reported as ended.
        let mut hubbed = hub(&told);
        for point in ["SessionStart", "SessionEnd"] {
            assert_eq!(post(&mut hubbed, &hook(point, "one"), None), 200);
        }
        let live = record(41, 7, "one", minute(0));
        hubbed.hub.looked(look_at(0, &["one"], vec![live]));
        tick(&mut hubbed);
        assert!(hubbed.hub.watched().is_empty());
        assert_eq!(processes_of(&hubbed.hub.watched()), [(41, 7)]);
    }

    #[test]
    fn a_later_process_that_the_system_gave_the_same_id_is_not_the_harness() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.runs(41, 2);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the harness is gone, whatever runs under its id now"
        );
    }

    #[test]
    fn a_hook_that_names_no_process_is_not_watched() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
        assert!(hubbed.hub.watched().is_empty());
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "nothing is lost that was never watched"
        );
    }

    /// The first hook of a harness that ended before the hook was taken holds its session as gone,
    /// and the second tick that finds it so ends it `lost`.
    #[test]
    fn a_first_hook_whose_harness_ended_before_it_was_taken_ends_its_session_lost() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(hubbed.hub.watched().len(), 1, "the session is held as gone");
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"]);
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a session ends lost once");
        assert!(hubbed.hub.watched().is_empty());
    }

    /// A hook that the harness ran and that reaches the daemon after the harness ended takes its
    /// session out of no watch: the session is held as gone, in the process that the tick before
    /// found gone, and the next tick ends it `lost`.
    #[test]
    fn a_hook_that_comes_after_its_harness_ended_keeps_its_session_watched() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the late hook keeps the session watched"
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the tick after the one that first found the harness gone ends its session"
        );
    }

    #[test]
    fn a_session_taken_up_by_a_new_process_is_watched_in_it() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("42")),
            200
        );
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first process is no longer the harness of the session"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"]);
    }

    /// Holds the thread of `keeper` busy with a job until the sender that it gives is dropped: the
    /// jobs handed over meanwhile wait in its queue, in their order.
    fn hold(keeper: &crate::daemon::keep::InMemory) -> std::sync::mpsc::Sender<()> {
        use crate::daemon::keep::Keeper as _;

        let wait = std::time::Duration::from_secs(30);
        let (began, beginning) = std::sync::mpsc::channel::<()>();
        let (release, released) = std::sync::mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(wait);
                    Ok(())
                },
                |_: Result<(), hive_store::contract::StoreError>| {},
            )
            .expect("the keeper takes the job that holds it");
        beginning
            .recv_timeout(wait)
            .expect("the keeper runs the job that holds it");
        release
    }

    /// Hands the store of the hub of `hubbed` to a keeper on a thread of its own, as the daemon
    /// does, and gives the keeper and its thread.
    fn kept(
        hubbed: &mut Hubbed,
    ) -> (
        crate::daemon::keep::InMemory,
        crate::daemon::keep::InMemoryRunning,
    ) {
        hubbed
            .hub
            .hand_over(|store| {
                let (keeper, running) = crate::daemon::keep::InMemory::start(
                    store,
                    crate::daemon::keep::QUEUE_OF_JOBS,
                )?;
                Ok((keeper.clone(), (keeper, running)))
            })
            .expect("the keeper starts")
    }

    /// Serves a hook that names the process `id`, with the stamp `stamp` where it has one, and
    /// gives the wait for its job on the keeper.
    fn handed(hubbed: &mut Hubbed, input: &str, id: &str, stamp: Option<&str>) -> Waiting {
        let host = format!("127.0.0.1:{PORT}");
        let token = hubbed.token.clone();
        let mut headers = vec![
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            (HARNESS_PROCESS, id),
        ];
        headers.extend(stamp.map(|stamp| (crate::daemon::stamp::STAMP, stamp)));
        match hubbed.hub.serve(&Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &headers,
            body: input.as_bytes(),
        }) {
            Served::Waits(waiting) => waiting,
            other => panic!("the hook goes to the keeper: {other:?}"),
        }
    }

    /// A session whose harness ended, and that a new process of the harness takes up, ends no
    /// `lost` where the second tick that finds the harness gone looked before the job of the hook
    /// of the new process ran, and its job runs after it: the job of the hook moves the watch to
    /// the new process, and the job of the tick, which finds the session in it, writes nothing,
    /// though the hub answers the hook after both.
    #[test]
    fn a_tick_ends_no_session_that_a_hook_before_its_job_moved_to_a_process_that_runs() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        let (keeper, running) = kept(&mut hubbed);
        told.ended(41);
        tick(&mut hubbed);
        let release = hold(&keeper);
        let resumed = handed(&mut hubbed, &hook("PreToolUse", "one"), "42", None);
        let lost = hubbed
            .hub
            .lose_gone()
            .expect("the second tick finds the harness of the session gone");
        drop(release);
        hubbed.hub.lost(lost.kept_now());
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the job of the tick finds the session in the new process"
        );
        let answer = hubbed.hub.answer_kept(resumed.kept_now());
        assert_eq!(answer.status, 200);
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        running.stop().expect("the keeper stops");
    }

    /// A hook of a new process of the harness that was fired before the first tick that finds the
    /// earlier process gone, and whose job runs after the job of that tick, moves the session to
    /// the new process before the next tick: the first tick ends nothing, and the next finds the
    /// session in the new process.
    #[test]
    fn a_resume_fired_before_a_tick_and_taken_after_its_job_keeps_its_session_from_the_end() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        let (keeper, running) = kept(&mut hubbed);
        told.ended(41);
        let release = hold(&keeper);
        let first = hubbed.hub.lose_gone();
        let stamp = fired(1_000, 0xbb);
        let resumed = handed(
            &mut hubbed,
            &hook("PreToolUse", "one"),
            "42",
            Some(stamp.as_str()),
        );
        drop(release);
        if let Some(first) = first {
            hubbed.hub.lost(first.kept_now());
        }
        let answer = hubbed.hub.answer_kept(resumed.kept_now());
        assert_eq!(answer.status, 200);
        tick(&mut hubbed);
        let held = hubbed.hub.watched().len();
        assert_eq!(
            (ends(&hubbed), held),
            (Vec::<String>::new(), 1),
            "the first tick ended nothing, and the next finds the session in the new process"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        running.stop().expect("the keeper stops");
    }

    /// A tick lets go of a session that the projections of the hub hold no start of only where the
    /// tree of the writer holds none either: a session whose start the job of its hook took, and
    /// that the projections do not hold yet when the tick looks, stays watched.
    #[test]
    fn a_tick_lets_go_of_no_session_whose_start_the_writer_holds_though_the_projections_do_not() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        let (_keeper, running) = kept(&mut hubbed);
        let started = handed(&mut hubbed, &hook("SessionStart", "one"), "41", None).kept_now();
        let looked = hubbed
            .hub
            .lose_gone()
            .expect("the projections hold no start of the session that the watch holds");
        hubbed.hub.lost(looked.kept_now());
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the tree of the writer holds the start of the session"
        );
        let answer = hubbed.hub.answer_kept(started);
        assert_eq!(answer.status, 200);
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the session is watched to its end");
        running.stop().expect("the keeper stops");
    }

    /// A hook of an earlier process of the harness that was fired before the hook of the process
    /// that took the session up again, and that reaches the daemon after it, changes nothing,
    /// though the system says that its process is gone: the session stays watched in the new
    /// process, and ends `lost` once that is gone.
    #[test]
    fn a_late_hook_of_an_earlier_process_after_a_resume_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// A hook of an earlier process of the harness that was fired before the hook of the process
    /// that took the session up again, that reaches the daemon after it, and whose question the
    /// system refuses, takes the session out of no watch: it ends `lost` once the new process is
    /// gone.
    #[test]
    fn a_late_hook_of_an_earlier_process_that_the_system_refuses_keeps_the_watch() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        told.refuses(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the session stays watched in the new process"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
        tick(&mut hubbed);
        assert!(hubbed.hub.watched().is_empty(), "and is watched no more");
    }

    /// A hook of a new process of the harness that runs takes the session from an earlier process
    /// that ended, whatever their stamps say: here the clock of the node was set back between the
    /// last hook of the earlier process and the first of the new one, so that the stamps of the new
    /// process read before that of the earlier one. The session ends nothing while the new process
    /// runs, and ends `lost` once it is gone.
    #[test]
    fn a_new_process_that_runs_takes_the_session_from_one_that_ended_though_the_clock_went_back() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 1_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 9_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 8_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A late hook without a stamp of an earlier process of the harness that ended, which counts as
    /// fired when the daemon took it, and so after the stamp of the hook of the process that took
    /// the session up again, changes nothing of a session held under a process that runs.
    #[test]
    fn a_late_hook_without_a_stamp_of_a_process_that_ended_moves_no_session_from_one_that_runs() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A late hook of an earlier process of the harness that ended, whose stamp reads the
    /// millisecond of the stamp of the hook of the process that took the session up again, with
    /// another seed, as only a clock set back makes it, changes nothing of a session held under a
    /// process that runs.
    #[test]
    fn a_late_hook_of_a_process_that_ended_stamped_at_the_time_of_the_resume_changes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        let (resumed, late) = (fired(1_000, 0x11), fired(1_000, 0x22));
        assert_eq!(
            post_stamped(&mut hubbed, &hook("PreToolUse", "one"), "42", &resumed),
            200
        );
        assert_eq!(
            post_stamped(&mut hubbed, &hook("PreToolUse", "one"), "41", &late),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is the harness");
    }

    /// A hook that moves a session that a tick found gone to another process that runs takes the
    /// mark of that tick away. Where that process ends in turn, the next tick finds the session
    /// gone for the first time and ends nothing, so that a third process of the harness, whose
    /// hook was fired before that tick and is taken after its job, still has a whole tick to take
    /// the session up.
    #[test]
    fn a_hook_that_moves_a_session_found_gone_to_a_process_that_runs_takes_the_mark_away() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(42, 2);
        told.runs(43, 3);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 4_000),
            200
        );
        told.ended(42);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "43", 3_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the tick after the move found the second process gone for the first time"
        );
        told.ended(43);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the third process is the harness");
    }

    /// The late first hook of another process of the harness that ended as well, fired after the
    /// hook that named the process that the watch holds, and taken after a tick found the session
    /// gone, moves the session to that process, held as gone, and takes the mark away: the two
    /// ticks after it end the session, the third after its harness went (the module doc, The
    /// tick).
    #[test]
    fn a_late_hook_of_another_process_that_ended_too_ends_the_session_at_the_third_tick() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "43", 1_000),
            200
        );
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the first tick after the hook finds the session gone in its process for the first time"
        );
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the second ends it");
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once");
    }

    /// A late hook of an earlier process of the harness that ended, fired before the resume of a
    /// new process whose question failed and taken after it, ends nothing: the resume holds the
    /// session under the new process as unanswered, with the time of the resume, before which the
    /// late hook was fired. Once the system answers of the new process at its next hook, the
    /// session is watched in it, and ends `lost` once it is gone.
    #[test]
    fn a_late_hook_after_a_resume_whose_question_failed_ends_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
        told.runs(42, 2);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 0),
            200
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// As `a_late_hook_after_a_resume_whose_question_failed_ends_nothing`, where the resume whose
    /// question failed is the first hook of the session that the watch takes: the late hook of the
    /// earlier process, fired before it, is no first hook of the session, and ends nothing.
    #[test]
    fn a_late_hook_after_a_first_hook_whose_question_failed_ends_nothing() {
        let told = Arc::new(Told::default());
        let mut hubbed = hub(&told);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "42", 1_000),
            200
        );
        told.ended(41);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session ends nothing while the new process runs"
        );
    }

    /// An earlier hook of a process whose later hook's question failed, taken after it, whose
    /// question the system answers, takes the session whatever their stamps say: here the system
    /// says that the process is gone, and the session ends `lost`.
    #[test]
    fn an_answer_of_a_process_held_unanswered_takes_the_session_whatever_its_stamp() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        told.ended(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 2_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "the new process is gone");
    }

    /// The question of a new process of the harness that the system answers of fails at its later
    /// hook alone, which is taken before its earlier one: a late hook of the process that ended,
    /// fired before both and taken between them, ends nothing, the earlier hook of the new process,
    /// whose question the system answers, takes the session up in the new process whatever their
    /// stamps say, and the session ends `lost` once that process is gone.
    #[test]
    fn a_question_that_fails_at_a_later_hook_of_a_new_process_alone_ends_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        assert_eq!(
            post_fired(&mut hubbed, &hook("SessionStart", "one"), "41", 5_000),
            200
        );
        told.ended(41);
        told.fails(42);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 1_000),
            200
        );
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "41", 3_000),
            200
        );
        ticks(&mut hubbed, 3);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the late hook of the process that ended ends nothing"
        );
        told.runs(42, 2);
        assert_eq!(
            post_fired(&mut hubbed, &hook("PreToolUse", "one"), "42", 2_000),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the session is watched in the new process while it runs"
        );
        told.ended(42);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost"], "and ends lost once it is gone");
    }

    /// A tick whose job is not kept ends nothing, and the session stays watched as the tick found
    /// it: the next tick ends it `lost`, once.
    #[test]
    fn a_tick_whose_job_was_not_kept_ends_the_session_at_the_next_tick_once() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let fails = Arc::new(AtomicBool::new(false));
        let mut hubbed = hub_failing(&told, &fails);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        told.ended(41);
        tick(&mut hubbed);
        fails.store(true, Ordering::SeqCst);
        tick(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a job that was not kept wrote nothing"
        );
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "and the session stays watched"
        );
        fails.store(false, Ordering::SeqCst);
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the next tick ends it");
        tick(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once");
        assert!(hubbed.hub.watched().is_empty());
    }

    #[test]
    fn a_hook_whose_process_does_not_read_is_refused_and_writes_nothing() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let mut hubbed = hub(&told);
        for bad in ["", "0", "041", "-41", "+41", "4 1", "x", "4294967296"] {
            let token = hubbed.token.clone();
            let answer = hubbed.ask(
                "POST",
                "/hooks/claude-code",
                &token,
                &[(HARNESS_PROCESS, bad)],
                hook("SessionStart", "one").as_bytes(),
            );
            assert_eq!(
                (answer.status, code(&answer)),
                (400, Some(ErrorCode::BadParameter)),
                "{bad:?}"
            );
        }
        let token = hubbed.token.clone();
        let twice = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(HARNESS_PROCESS, "41"), ("hive-harness-process", "41")],
            hook("SessionStart", "one").as_bytes(),
        );
        assert_eq!(twice.status, 400, "a process named twice");
        assert_eq!(hubbed.texts(), Vec::<String>::new());
        assert_eq!(
            harness_process(&[(HARNESS_PROCESS, "4294967295")]),
            Ok(Some(u32::MAX))
        );
    }

    /// The end `lost` is written by no actor, from the source `hive`, at the last event of the
    /// session and not at the time of the daemon's clock at the tick that ends it.
    #[test]
    fn the_end_lost_is_hives_at_the_last_event_of_the_session() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        clock.set(minute(5));
        assert_eq!(
            post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
            200
        );
        clock.set(minute(30));
        told.ended(41);
        ticks(&mut hubbed, 2);
        let lost = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| event["kind"] == "session.ended")
            .expect("the end of the session");
        assert_eq!(lost["source"], "hive", "{lost}");
        assert!(
            lost.get("actor").is_none_or(serde_json::Value::is_null),
            "{lost}"
        );
        assert_eq!(
            lost["at"],
            minute(5).to_string(),
            "at the call of the tool, and not at the tick: {lost}"
        );
    }

    /// A record of a live process of the harness: the process `pid`, made at `made`, runs the
    /// session whose harness's id is `session`, and the record was last written at `updated`.
    pub(super) fn record(
        pid: u32,
        made: u64,
        session: &str,
        updated: Timestamp,
    ) -> hive_claude::sessions::Record {
        hive_claude::sessions::Record {
            pid,
            session: hive_core::id::ExternalId::from_reported(session).expect("an id"),
            proc_start: made,
            domain: format!("{}:sample-node", hive_claude::sessions::SYSTEM),
            folder: None,
            version: None,
            updated_ms: Some(updated.unix_millis()),
        }
    }

    /// A record names the process of its session as a hook does: the watch holds the session
    /// under it while it runs, and finds it gone once it ends. A process of the id of the record
    /// that the system made at another time is a later one, and the session is held as gone.
    #[test]
    fn a_record_names_the_process_of_its_session_and_a_later_process_of_its_id_is_none() {
        let told = Arc::new(Told::default());
        let mut watched = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        let session = draw_session(3);
        let written = minute(10);
        told.runs(52, 7);
        watched.watch_record(session, &record(52, 7, "one", written), written);
        assert_eq!(gone(&mut watched), Vec::new(), "its process runs");
        assert!(watched.holds(session));
        // The harness ended, and the system gave its id to a process made a tick later.
        told.runs(52, 8);
        watched.watch_record(session, &record(52, 7, "one", written), written);
        assert_eq!(gone(&mut watched), vec![session], "two looks find it gone");
        // A record whose process the system says is gone.
        let mut ended = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        told.ended(53);
        ended.watch_record(session, &record(53, 7, "one", written), written);
        assert_eq!(gone(&mut ended), vec![session]);
        // A record whose process runs, made at the tick that it names.
        let mut runs = Watched::new(Arc::clone(&told) as Arc<dyn Processes>);
        told.runs(54, 9);
        runs.watch_record(session, &record(54, 9, "one", written), written);
        assert_eq!(gone(&mut runs), Vec::new());
    }

    /// A session id of the tests, drawn from the seed `seed`.
    pub(super) fn draw_session(seed: u64) -> SessionId {
        use hive_core::clock::{SeededEntropy, draw};
        draw(&SimulatedClock::new(minute(0)), &SeededEntropy::new(seed))
            .expect("seeded entropy draws")
            .id(SessionId::new)
    }

    /// A session that the import alone knows, and whose record names its process, is not ended by
    /// its quiet transcript while that process runs, and ends `lost` once at its last event, by the
    /// watch, once the process is gone. A session with neither record nor hook ends as a quiet one.
    #[test]
    fn a_session_whose_record_names_a_process_that_is_gone_ends_lost_once_at_its_last_event() {
        use crate::daemon::quiet::Look;

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
        clock.set(minute(5));
        assert_eq!(post(&mut hubbed, &hook("PreToolUse", "one"), None), 200);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "two"), None), 200);
        told.runs(52, 7);
        let look = |minutes: i64, grown: &[&str]| Look {
            harness: "claude-code".to_owned(),
            grown: grown.iter().map(|session| (*session).to_owned()).collect(),
            found: std::collections::BTreeSet::new(),
            left: std::collections::BTreeSet::new(),
            began: minute(minutes),
            ended: minute(minutes),
            whole: true,
            is_cut: false,
            records: hive_claude::sessions::Read {
                records: vec![record(52, 7, "one", minute(5))],
                ..hive_claude::sessions::Read::default()
            },
        };
        hubbed.hub.looked(look(5, &["one", "two"]));
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), Vec::<String>::new(), "its process runs");
        assert_eq!(
            hubbed.hub.watched().len(),
            1,
            "the record's session is watched"
        );
        clock.set(minute(90));
        hubbed.hub.looked(look(90, &[]));
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "the session with no record, after the quiet hour"
        );
        told.ended(52);
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost", "lost"],
            "the watch ends the record's session"
        );
        let at: Vec<String> = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .filter(|event| event["kind"] == "session.ended")
            .map(|event| event["at"].as_str().unwrap_or("").to_owned())
            .collect();
        assert_eq!(
            at,
            [minute(5).to_string(), minute(5).to_string()],
            "each at its last event, the start of the one and the call of the other"
        );
        hubbed.hub.looked(look(91, &[]));
        ticks(&mut hubbed, 3);
        tick_quiet(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost", "lost"], "once each");
    }

    /// Writes a turn of the session whose harness's id is `harness_id` at `at`, as the importer of
    /// transcripts writes a line of its transcript, in the run and under the agent of its start.
    fn imported_turn(hubbed: &mut Hubbed, harness_id: &str, at: Timestamp, seed: u8) {
        use hive_core::clock::Draw;
        use hive_core::event::{Data, Event, EventFields, EventId, Source, turn};
        use hive_core::id::TurnId;

        let started = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| {
                event["kind"] == "session.started" && event["data"]["harness_id"] == harness_id
            })
            .expect("the start of the session");
        fn id<T: core::str::FromStr>(event: &serde_json::Value, field: &str) -> T {
            let text = event[field].as_str().expect("an id");
            text.parse().unwrap_or_else(|_| panic!("an id: {text}"))
        }
        let event = Event::new(EventFields {
            id: Draw::given(at, [seed; RANDOM_BYTES]).id(EventId::new),
            at,
            node: id(&started, "node"),
            source: Source::TranscriptImport,
            run: Some(id(&started, "run")),
            agent: Some(id(&started, "agent")),
            session: Some(id(&started, "session")),
            turn: Some(Draw::given(at, [seed; RANDOM_BYTES]).id(TurnId::new)),
            actor: None,
            data: Data::TurnStarted(turn::Started { harness_id: None }),
        })
        .expect("a turn");
        let text = serde_json::to_string(&event).expect("a text");
        let waiting = hubbed
            .hub
            .write(Box::new(move |writing| {
                writing.writer().append(vec![text]).map(|_| ())
            }))
            .expect("the keeper takes the job");
        hubbed
            .hub
            .written(waiting.kept_now())
            .expect("the turn is kept");
    }

    /// The times of the ends of the sessions of the hub, in their order.
    fn ends_at(hubbed: &Hubbed) -> Vec<String> {
        hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .filter(|event| event["kind"] == "session.ended")
            .map(|event| event["at"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    /// A look of the importer at `minutes` that found the sessions `grown` grown, and that hands
    /// `records` of this node and passes over one of another machine.
    fn look_at(
        minutes: i64,
        grown: &[&str],
        records: Vec<hive_claude::sessions::Record>,
    ) -> crate::daemon::quiet::Look {
        crate::daemon::quiet::Look {
            harness: "claude-code".to_owned(),
            grown: grown.iter().map(|session| (*session).to_owned()).collect(),
            found: std::collections::BTreeSet::new(),
            left: std::collections::BTreeSet::new(),
            began: minute(minutes),
            ended: minute(minutes),
            whole: true,
            is_cut: false,
            records: hive_claude::sessions::Read {
                records,
                elsewhere: 1,
                ..hive_claude::sessions::Read::default()
            },
        }
    }

    /// The order hook, loss, a late imported line, and the end again. The watch lets go of a
    /// session once its end stands, so a line of its transcript later than its last hook, which
    /// the importer reads after the loss, takes the loss back with nothing watching it. The record
    /// of the process that the watch ended it under is spent for it, so where no record or that
    /// one names the session the quiet hour ends it, once a whole look found it read to its end
    /// and the late line, and the look that read it, lie an hour before the clock, at that line;
    /// where the record of another process of this node that runs it names it, the watch holds it
    /// by that record, and ends it at the late line once that process is gone.
    #[test]
    fn a_late_imported_line_takes_the_loss_back_and_the_session_ends_again() {
        for by in [
            "no record",
            "the gone record",
            "a record of a process that runs",
        ] {
            let told = Arc::new(Told::default());
            told.runs(41, 1);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            assert_eq!(
                post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
                200
            );
            clock.set(minute(5));
            assert_eq!(
                post(&mut hubbed, &hook("PreToolUse", "one"), Some("41")),
                200
            );
            hubbed.hub.looked(look_at(5, &["one"], Vec::new()));
            // The harness goes, and the watch ends the session at its last hook.
            clock.set(minute(30));
            told.ended(41);
            ticks(&mut hubbed, 2);
            assert_eq!(ends_at(&hubbed), [minute(5).to_string()], "the loss");
            ticks(&mut hubbed, 1);
            assert!(hubbed.hub.watched().is_empty(), "the watch let go of it");
            // The importer, behind, reads a line written at minute 20, after the loss.
            clock.set(minute(31));
            imported_turn(&mut hubbed, "one", minute(20), 9);
            let records = match by {
                "no record" => Vec::new(),
                "the gone record" => vec![record(41, 1, "one", minute(20))],
                _ => {
                    told.runs(43, 2);
                    vec![record(43, 2, "one", minute(20))]
                }
            };
            hubbed.hub.looked(look_at(31, &["one"], records.clone()));
            ticks(&mut hubbed, 3);
            tick_quiet(&mut hubbed);
            assert_eq!(ends_at(&hubbed), [minute(5).to_string()], "{by}: not yet");
            if by == "a record of a process that runs" {
                assert_eq!(hubbed.hub.watched().len(), 1, "held by the record");
                told.ended(43);
                ticks(&mut hubbed, 2);
            } else {
                assert!(hubbed.hub.watched().is_empty(), "{by}: not held");
                clock.set(minute(90));
                hubbed.hub.looked(look_at(90, &[], records.clone()));
                ticks(&mut hubbed, 3);
                tick_quiet(&mut hubbed);
                assert_eq!(
                    ends_at(&hubbed),
                    [minute(5).to_string()],
                    "{by}: 59 minutes after the look that read the line"
                );
                clock.set(minute(91));
                hubbed.hub.looked(look_at(91, &[], records.clone()));
                ticks(&mut hubbed, 2);
                tick_quiet(&mut hubbed);
            }
            assert_eq!(
                ends_at(&hubbed),
                [minute(5).to_string(), minute(20).to_string()],
                "{by}: ended again, at the late line"
            );
            hubbed.hub.looked(look_at(92, &[], records));
            ticks(&mut hubbed, 3);
            tick_quiet(&mut hubbed);
            assert_eq!(ends_at(&hubbed).len(), 2, "{by}: once more, and no more");
        }
    }

    /// A record that ended its session is spent for it. A session that the record of a killed
    /// process of this node names ends `lost` once, two ticks after the look; the session then goes
    /// on on another machine that shares the profile, whose record this node passes over, and three
    /// of its lines, each read after the end, take the loss back. The stale record ends it no more:
    /// the quiet hour ends it once, at its last line, or where the harness takes it up again in a
    /// process of this node, the watch ends it by the record of that process once it is gone.
    #[test]
    fn a_record_that_ended_its_session_holds_it_no_more() {
        for here in [false, true] {
            let told = Arc::new(Told::default());
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), None), 200);
            clock.set(minute(5));
            assert_eq!(post(&mut hubbed, &hook("PreToolUse", "one"), None), 200);
            // The process of the record was killed, and the record stays.
            told.ended(52);
            let stale = record(52, 7, "one", minute(5));
            hubbed.hub.looked(look_at(5, &["one"], vec![stale.clone()]));
            ticks(&mut hubbed, 2);
            assert_eq!(
                ends_at(&hubbed),
                [minute(5).to_string()],
                "its process is gone"
            );
            for (seed, at) in [(9, 20), (10, 30), (11, 40)] {
                clock.set(minute(at + 1));
                imported_turn(&mut hubbed, "one", minute(at), seed);
                hubbed
                    .hub
                    .looked(look_at(at + 1, &["one"], vec![stale.clone()]));
                ticks(&mut hubbed, 3);
                tick_quiet(&mut hubbed);
            }
            assert_eq!(
                ends_at(&hubbed),
                [minute(5).to_string()],
                "the stale record ends it no more"
            );
            assert!(hubbed.hub.watched().is_empty(), "nor holds it");
            if here {
                told.runs(53, 9);
                clock.set(minute(45));
                let records = vec![stale.clone(), record(53, 9, "one", minute(44))];
                hubbed.hub.looked(look_at(45, &[], records));
                ticks(&mut hubbed, 2);
                assert_eq!(ends_at(&hubbed).len(), 1, "its process here runs");
                told.ended(53);
                ticks(&mut hubbed, 2);
            } else {
                clock.set(minute(100));
                hubbed.hub.looked(look_at(100, &[], vec![stale.clone()]));
                ticks(&mut hubbed, 2);
                tick_quiet(&mut hubbed);
                assert_eq!(
                    ends_at(&hubbed).len(),
                    1,
                    "59 minutes after the look that read its last line"
                );
                clock.set(minute(101));
                hubbed.hub.looked(look_at(101, &[], vec![stale.clone()]));
                ticks(&mut hubbed, 2);
                tick_quiet(&mut hubbed);
            }
            assert_eq!(
                ends_at(&hubbed),
                [minute(5).to_string(), minute(40).to_string()],
                "ended again once, at its last line"
            );
            hubbed.hub.looked(look_at(102, &[], vec![stale]));
            ticks(&mut hubbed, 3);
            tick_quiet(&mut hubbed);
            assert_eq!(ends_at(&hubbed).len(), 2, "and no more");
        }
    }

    /// The harness writes the record of a process again where the process goes on in another
    /// session, as after `/clear`: a session that the watch held under that process by its record,
    /// whether a hook named the process first or not, is let go, and ends once as a quiet one, at
    /// its last event, while the session that the process runs now stays held and does not end.
    #[test]
    fn a_session_whose_process_goes_on_in_another_session_is_let_go() {
        for by_hook in [false, true] {
            let told = Arc::new(Told::default());
            told.runs(52, 7);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            let pid = by_hook.then_some("52");
            assert_eq!(post(&mut hubbed, &hook("SessionStart", "one"), pid), 200);
            clock.set(minute(5));
            assert_eq!(post(&mut hubbed, &hook("PreToolUse", "one"), pid), 200);
            let named = |minutes: i64, grown: &[&str], session: &str| {
                look_at(
                    minutes,
                    grown,
                    vec![record(52, 7, session, minute(minutes))],
                )
            };
            hubbed.hub.looked(named(5, &["one"], "one"));
            ticks(&mut hubbed, 2);
            assert_eq!(hubbed.hub.watched().len(), 1, "held under its process");
            // The process goes on in another session.
            clock.set(minute(6));
            assert_eq!(post(&mut hubbed, &hook("SessionStart", "two"), pid), 200);
            hubbed.hub.looked(named(6, &["two"], "two"));
            ticks(&mut hubbed, 2);
            tick_quiet(&mut hubbed);
            assert_eq!(ends(&hubbed), Vec::<String>::new(), "its process runs");
            clock.set(minute(206));
            hubbed.hub.looked(named(206, &[], "two"));
            ticks(&mut hubbed, 2);
            tick_quiet(&mut hubbed);
            assert_eq!(
                ends_at(&hubbed),
                [minute(5).to_string()],
                "by hook {by_hook}: the first session ends at its last event"
            );
            ticks(&mut hubbed, 3);
            tick_quiet(&mut hubbed);
            assert_eq!(ends_at(&hubbed).len(), 1, "once");
            assert_eq!(hubbed.hub.watched().len(), 1, "the second stays held");
        }
    }

    /// A session that a hook holds is not let go on the word of the record of its process alone.
    /// Where the harness goes on in another session, as after `/clear`, and its record still names
    /// the session before, the session that the hook named stays held under the process, and no
    /// quiet hour ends it while the process runs. Once the process is gone, each of the two ends
    /// `lost` once, at its last event.
    #[test]
    fn a_session_that_a_hook_holds_is_not_let_go_by_a_record_that_lags_behind() {
        let told = Arc::new(Told::default());
        told.runs(52, 7);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("52")),
            200
        );
        // The record names the first session, and the harness does not write it again.
        let lagging = |minutes: i64, grown: &[&str]| {
            look_at(minutes, grown, vec![record(52, 7, "one", minute(0))])
        };
        hubbed.hub.looked(lagging(0, &["one"]));
        ticks(&mut hubbed, 2);
        // The process goes on in another session, whose hook names it.
        clock.set(minute(6));
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "two"), Some("52")),
            200
        );
        hubbed.hub.looked(lagging(6, &["two"]));
        ticks(&mut hubbed, 2);
        assert_eq!(
            hubbed.hub.watched().len(),
            2,
            "the record holds the first session, and the hook the second"
        );
        clock.set(minute(206));
        hubbed.hub.looked(lagging(206, &[]));
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "no quiet hour ends a session whose process runs"
        );
        told.ended(52);
        ticks(&mut hubbed, 2);
        let mut ended = ends_at(&hubbed);
        ended.sort();
        assert_eq!(
            ended,
            [minute(0).to_string(), minute(6).to_string()],
            "each ends once its process is gone, at its last event"
        );
        ticks(&mut hubbed, 3);
        tick_quiet(&mut hubbed);
        assert_eq!(ends_at(&hubbed).len(), 2, "once");
        assert!(hubbed.hub.watched().is_empty());
    }

    /// The quiet sessions end within the budget of time of the job of a tick, on the clock of the
    /// daemon: a backlog of 1,000 sessions, each quiet at the first whole look that found it, as
    /// after a restart over a home of old transcripts, clears over the ticks, each tick ending as
    /// many as the time of their appends fits in
    /// [`QUIET_ENDS_BUDGET_MS`](crate::daemon::quiet::QUIET_ENDS_BUDGET_MS), and each session once.
    #[test]
    fn a_backlog_of_quiet_sessions_clears_over_ticks_each_within_the_budget() {
        use std::collections::BTreeSet;

        use crate::daemon::hub::testing::{Costly, hub_over};
        use crate::daemon::quiet::{Look, QUIET_ENDS_BUDGET_MS};

        /// The sessions of the backlog.
        const BACKLOG: usize = 1000;
        /// What each append of the writer costs on the clock of the daemon, in milliseconds.
        const COST: u64 = 1;

        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let cost = hive_core::time::Duration::from_millis(COST).expect("a cost");
        let mut hubbed = hub_over(
            3,
            |store| Costly {
                store,
                clock: Arc::clone(&clock),
                cost,
            },
            |mut parts, token| {
                parts.clock = Arc::clone(&clock) as Arc<dyn Clock>;
                Hub::with(
                    parts,
                    Given {
                        token: Some(token),
                        ..Given::default()
                    },
                )
            },
        );
        let sessions: Vec<String> = (0..BACKLOG).map(|n| format!("s-{n:04}")).collect();
        let token = hubbed.token.clone();
        for session in &sessions {
            let input = hook("SessionStart", session);
            let answer = hubbed.ask("POST", "/hooks/claude-code", &token, &[], input.as_bytes());
            assert_eq!(answer.status, 200);
        }
        hubbed.hub.looked(Look {
            harness: "claude-code".to_owned(),
            grown: BTreeSet::new(),
            found: sessions.iter().cloned().collect(),
            left: BTreeSet::new(),
            began: clock.now(),
            ended: clock.now(),
            whole: true,
            is_cut: false,
            records: hive_claude::sessions::Read::default(),
        });
        let ended = |hubbed: &Hubbed<Costly>| -> Vec<String> {
            hubbed
                .texts()
                .iter()
                .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                .filter(|event| event["kind"] == "session.ended")
                .map(|event| event["session"].as_str().unwrap_or("").to_owned())
                .collect()
        };
        let fits = usize::try_from(QUIET_ENDS_BUDGET_MS / COST).expect("a count");
        let mut ticks = 0;
        let mut at = 120;
        while ended(&hubbed).len() < BACKLOG {
            ticks += 1;
            assert!(ticks <= BACKLOG.div_ceil(fits), "the backlog clears");
            clock.set(minute(at));
            at += 1;
            let before = ended(&hubbed).len();
            let began = clock.now();
            if let Some(waiting) = hubbed.hub.lose_quiet() {
                hubbed.hub.lost_quiet(waiting.kept_now());
            }
            let spent = u64::from(clock.now().since(began).expect("the clock moves on"));
            let now_ended = ended(&hubbed).len() - before;
            assert!(
                spent <= QUIET_ENDS_BUDGET_MS,
                "tick {ticks}: {now_ended} ends took {spent} ms of the writer, past the budget: Spent::more in crates/hive/src/daemon/quiet.rs"
            );
            assert_eq!(
                now_ended,
                fits.min(BACKLOG - before),
                "tick {ticks}: as many as the budget holds"
            );
        }
        assert_eq!(ticks, BACKLOG.div_ceil(fits), "over the ticks");
        let all = ended(&hubbed);
        assert_eq!(
            all.iter().collect::<BTreeSet<_>>().len(),
            BACKLOG,
            "each once"
        );
        clock.set(minute(at));
        assert!(hubbed.hub.lose_quiet().is_none(), "nothing more to end");
        assert_eq!(ended(&hubbed).len(), BACKLOG);
        assert!(hubbed.hub.quiet().is_empty(), "each forgotten once ended");
    }

    /// A session that a hook holds under the process of its harness, or that the record of a live
    /// process of this node names, is never quiet, however old its last event: the first whole look
    /// after a restart finds its transcript read to its end, and the looks and ticks of hours after
    /// it end it not while that process runs. Once the process is gone, the watch ends it, once.
    #[test]
    fn a_session_that_a_hook_or_a_live_record_holds_is_never_quiet() {
        let told = Arc::new(Told::default());
        told.runs(41, 1);
        told.runs(52, 7);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "hooked"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "recorded"), None),
            200
        );
        let found = |minutes: i64| crate::daemon::quiet::Look {
            found: ["hooked", "recorded"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            ..look_at(minutes, &[], vec![record(52, 7, "recorded", minute(0))])
        };
        // A restart: the first whole look finds both read to their end, hours after their last
        // events.
        clock.set(minute(300));
        hubbed.hub.looked(found(300));
        for at in 300..310 {
            clock.set(minute(at));
            hubbed
                .hub
                .looked(look_at(at, &[], vec![record(52, 7, "recorded", minute(0))]));
            ticks(&mut hubbed, 1);
            tick_quiet(&mut hubbed);
            assert_eq!(
                ends(&hubbed),
                Vec::<String>::new(),
                "minute {at}: their processes run: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
            );
        }
        assert_eq!(hubbed.hub.watched().len(), 2, "both held");
        told.ended(41);
        told.ended(52);
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(0).to_string(), minute(0).to_string()],
            "the watch ends each once its process is gone, at its last event"
        );
        hubbed.hub.looked(look_at(311, &[], Vec::new()));
        ticks(&mut hubbed, 3);
        tick_quiet(&mut hubbed);
        assert_eq!(ends_at(&hubbed).len(), 2, "once each");
    }

    /// The hub says the records that it skips once for each set of their versions, and not again
    /// where only the count of the live processes of a version changes.
    #[test]
    fn the_records_skipped_are_said_once_for_each_set_of_their_versions() {
        let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
        let mut hubbed = hub_with(3, move |mut parts, token| {
            parts.diagnostics = diagnostics;
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            )
        });
        let mut skipped = |counts: &[(&str, u64)]| {
            let mut look = look_at(0, &[], Vec::new());
            look.records.skipped = counts
                .iter()
                .map(|(version, count)| ((*version).to_owned(), *count))
                .collect();
            hubbed.hub.looked(look);
            said.taken()
        };
        assert!(skipped(&[("2.1.353", 2)]).contains("2 of version 2.1.353"));
        assert_eq!(skipped(&[("2.1.353", 3)]), "", "a count alone changed");
        assert!(skipped(&[("2.1.353", 3), ("2.1.400", 1)]).contains("1 of version 2.1.400"));
        assert_eq!(skipped(&[]), "", "none skipped");
        assert!(skipped(&[("2.1.353", 1)]).contains("1 of version 2.1.353"));
    }

    /// Writes the launch of the session whose harness's id is `harness_id`, as Hive writes it for a
    /// session that it launched, in the run and under the agent of its start.
    fn launched(hubbed: &mut Hubbed, harness_id: &str) {
        use hive_core::clock::Draw;
        use hive_core::event::{Data, Event, EventFields, EventId, Source, session};

        let started = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| {
                event["kind"] == "session.started" && event["data"]["harness_id"] == harness_id
            })
            .expect("the start of the session");
        fn id<T: core::str::FromStr>(event: &serde_json::Value, field: &str) -> T {
            let text = event[field].as_str().expect("an id");
            text.parse().unwrap_or_else(|_| panic!("an id: {text}"))
        }
        let event = Event::new(EventFields {
            id: Draw::given(minute(0), [5; RANDOM_BYTES]).id(EventId::new),
            at: minute(0),
            node: id(&started, "node"),
            source: Source::Hive,
            run: Some(id(&started, "run")),
            agent: Some(id(&started, "agent")),
            session: Some(id(&started, "session")),
            turn: None,
            actor: None,
            data: Data::SessionLaunched(session::Launched {
                rotation: None,
                carry: None,
                continues: None,
            }),
        })
        .expect("a launch");
        let text = serde_json::to_string(&event).expect("a text");
        let waiting = hubbed
            .hub
            .write(Box::new(move |writing| {
                writing.writer().append(vec![text]).map(|_| ())
            }))
            .expect("the keeper takes the job");
        hubbed
            .hub
            .written(waiting.kept_now())
            .expect("the launch is kept");
    }

    /// A session that the import knows and that a hook then names with the process of its harness
    /// is watched from then on: a quiet transcript ends it not, and the watch ends it once its
    /// harness is gone. A session that Hive launched ends by its launch, and no quiet transcript
    /// ends it either. A session that a hook names with no process is not watched, and ends as a
    /// quiet one does, at its last event.
    #[test]
    fn a_quiet_transcript_ends_no_session_that_a_hook_watches() {
        use crate::daemon::quiet::Look;

        let told = Arc::new(Told::default());
        told.runs(41, 1);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        let look = |minutes: i64, grown: &[&str]| Look {
            harness: "claude-code".to_owned(),
            grown: grown.iter().map(|session| (*session).to_owned()).collect(),
            found: std::collections::BTreeSet::new(),
            left: std::collections::BTreeSet::new(),
            began: minute(minutes),
            ended: minute(minutes),
            whole: true,
            is_cut: false,
            records: hive_claude::sessions::Read::default(),
        };
        hubbed.hub.looked(look(0, &["one", "two", "three"]));
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "one"), Some("41")),
            200
        );
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "two"), None), 200);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "three"), None), 200);
        launched(&mut hubbed, "three");
        clock.set(minute(80));
        hubbed.hub.looked(look(80, &[]));
        tick_quiet(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "the session that no hook watches");
        let lost = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| event["kind"] == "session.ended")
            .expect("the end of the session");
        assert_eq!(lost["at"], minute(0).to_string(), "at its start: {lost}");
        assert_eq!(hubbed.hub.watched().len(), 1, "the watched session stands");
        tick_quiet(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once, and not the watched one");
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_eq!(ends(&hubbed), ["lost", "lost"], "the watch ends its own");
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost", "lost"],
            "and never the launched one"
        );
        assert_eq!(
            hubbed.hub.quiet().len(),
            1,
            "the quiet ones that ended are forgotten, and the launched one waits"
        );
    }

    /// The watch on the system's own processes: a child of the test that runs is not gone, and
    /// one that ended is.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_system_says_that_a_child_that_ended_is_gone() {
        use hive_core::clock::{SeededEntropy, SimulatedClock, draw};

        let at = Timestamp::from_unix_millis(0).expect("a time");
        let clock = SimulatedClock::new(at);
        let session = draw(&clock, &SeededEntropy::new(5))
            .expect("seeded entropy draws")
            .id(SessionId::new);
        let mut child = std::process::Command::new("sort")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the system's sort starts");
        let mut watched = Watched::new(Arc::new(AnyProgram));
        watched.watch(&[session], child.id(), at);
        assert_eq!(gone(&mut watched), Vec::new(), "a child that runs");
        assert_eq!(watched.len(), 1, "the child is watched");
        drop(child.stdin.take());
        child.wait().expect("the child ends");
        assert_eq!(gone(&mut watched), [session], "a child that ended");
        assert_eq!(
            watched.look(|_| true),
            Looked {
                done: vec![session],
                gone: Vec::new(),
            },
            "a session done with is not asked of"
        );
        watched.let_go(session);
        assert!(watched.is_empty());
    }

    /// Lets no one ask Windows about the process of `child`, as a process of another user does:
    /// its process gets a list of access that grants nothing. The handle of the child that the test
    /// holds keeps its access.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that set the access of a process, which the standard library does not give"
    )]
    fn let_no_one_ask(child: &std::process::Child) {
        use std::os::windows::io::AsRawHandle as _;

        use windows_sys::Win32::Security::Authorization::{SE_KERNEL_OBJECT, SetSecurityInfo};
        use windows_sys::Win32::Security::{
            ACL, ACL_REVISION, DACL_SECURITY_INFORMATION, InitializeAcl,
        };

        let mut empty = ACL::default();
        let size = u32::try_from(size_of::<ACL>()).expect("the size of a list of access");
        // SAFETY: the list is a place of its own of that size.
        let made = unsafe { InitializeAcl(&raw mut empty, size, ACL_REVISION) };
        assert_ne!(made, 0, "Windows makes an empty list of access");
        // SAFETY: the handle of the child is open, and the list is made.
        let set = unsafe {
            SetSecurityInfo(
                child.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw const empty,
                std::ptr::null(),
            )
        };
        assert_eq!(set, 0, "Windows sets the access of the child");
    }

    /// The thread of a test asks Windows under a copy of the token of the test without the
    /// privilege to debug, until it is dropped, and then under the token of the test again: a test
    /// that holds that privilege, as one that runs elevated on a hosted runner may, would be let
    /// into any process, whatever its list of access says.
    #[cfg(windows)]
    struct WithoutDebugging;

    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that copy the token of the test, take a privilege from the copy and ask under it, which the standard library does not give"
    )]
    impl WithoutDebugging {
        fn ask() -> Self {
            use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

            use windows_sys::Win32::Foundation::{
                ERROR_NOT_ALL_ASSIGNED, ERROR_SUCCESS, GetLastError, LUID,
            };
            use windows_sys::Win32::Security::{
                AdjustTokenPrivileges, DuplicateTokenEx, LUID_AND_ATTRIBUTES,
                LookupPrivilegeValueW, SE_DEBUG_NAME, SE_PRIVILEGE_REMOVED, SecurityImpersonation,
                TOKEN_ADJUST_PRIVILEGES, TOKEN_DUPLICATE, TOKEN_IMPERSONATE, TOKEN_PRIVILEGES,
                TOKEN_QUERY, TokenImpersonation,
            };
            use windows_sys::Win32::System::Threading::{
                GetCurrentProcess, OpenProcessToken, SetThreadToken,
            };

            let mut own = std::ptr::null_mut();
            // SAFETY: the handle of this process needs no closing, and the token is a place of its
            // own.
            let opened = unsafe {
                OpenProcessToken(
                    GetCurrentProcess(),
                    TOKEN_DUPLICATE | TOKEN_QUERY,
                    &raw mut own,
                )
            };
            assert_ne!(opened, 0, "Windows opens the token of the test");
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let own = unsafe { OwnedHandle::from_raw_handle(own) };
            let mut copy = std::ptr::null_mut();
            // SAFETY: the token is open, no attributes are given, and the copy is a place of its
            // own.
            let copied = unsafe {
                DuplicateTokenEx(
                    own.as_raw_handle(),
                    TOKEN_ADJUST_PRIVILEGES | TOKEN_IMPERSONATE | TOKEN_QUERY,
                    std::ptr::null(),
                    SecurityImpersonation,
                    TokenImpersonation,
                    &raw mut copy,
                )
            };
            assert_ne!(copied, 0, "Windows copies the token of the test");
            // SAFETY: the handle is open and nothing else owns it, so it is closed once.
            let copy = unsafe { OwnedHandle::from_raw_handle(copy) };
            let mut debugging = LUID {
                LowPart: 0,
                HighPart: 0,
            };
            // SAFETY: the name is a string of Windows that ends in zero, and the id is a place of
            // its own.
            let named = unsafe {
                LookupPrivilegeValueW(std::ptr::null(), SE_DEBUG_NAME, &raw mut debugging)
            };
            assert_ne!(named, 0, "Windows names the privilege to debug");
            let taken = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: debugging,
                    Attributes: SE_PRIVILEGE_REMOVED,
                }],
            };
            // SAFETY: the copy is open for its privileges, the list is a place of its own, and no
            // list of what stood before is asked for.
            let adjusted = unsafe {
                AdjustTokenPrivileges(
                    copy.as_raw_handle(),
                    0,
                    &raw const taken,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            // SAFETY: the call reads the last error of this thread.
            let error = unsafe { GetLastError() };
            assert!(
                adjusted != 0 && (error == ERROR_SUCCESS || error == ERROR_NOT_ALL_ASSIGNED),
                "Windows takes the privilege to debug from the copy, or the copy has none: {error}"
            );
            // SAFETY: the copy is open for impersonation, and the thread is this one.
            let set = unsafe { SetThreadToken(std::ptr::null(), copy.as_raw_handle()) };
            assert_ne!(set, 0, "the thread of the test asks under the copy");
            Self
        }
    }

    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that ends the impersonation of a thread, which the standard library does not give"
    )]
    impl Drop for WithoutDebugging {
        fn drop(&mut self) {
            // SAFETY: the call takes nothing, and ends the impersonation of this thread alone.
            let reverted = unsafe { windows_sys::Win32::Security::RevertToSelf() };
            debug_assert_ne!(reverted, 0, "the thread of the test asks as itself again");
        }
    }

    /// The watch on the system's own processes, on Windows, where a test can make the system refuse
    /// the question of a process: a child of the test that lets no one ask about it is refused, as
    /// a process of another user is, and the watch, which took it while the system answered, counts
    /// it gone. The test asks under a copy of its token without the privilege to debug
    /// ([`WithoutDebugging`]), so the system refuses it the child wherever it runs.
    #[cfg(windows)]
    #[test]
    fn the_system_refuses_a_child_that_lets_no_one_ask_and_the_watch_counts_it_gone() {
        use hive_core::clock::{SeededEntropy, SimulatedClock, draw};

        let at = Timestamp::from_unix_millis(0).expect("a time");
        let clock = SimulatedClock::new(at);
        let session = draw(&clock, &SeededEntropy::new(5))
            .expect("seeded entropy draws")
            .id(SessionId::new);
        let mut child = std::process::Command::new("sort")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the system's sort starts");
        let mut watched = Watched::new(Arc::new(AnyProgram));
        {
            let _asking = WithoutDebugging::ask();
            watched.watch(&[session], child.id(), at);
            assert_eq!(gone(&mut watched), Vec::new(), "a child that runs");
            let_no_one_ask(&child);
            assert_eq!(
                sources::seen(child.id()),
                Seen::Refused,
                "the system refuses the question of the child"
            );
            assert_eq!(
                gone(&mut watched),
                [session],
                "a harness whose question the system refuses"
            );
        }
        drop(child.stdin.take());
        child.wait().expect("the child ends");
    }

    /// The minutes of the day after which a session that nothing sees ends `lost`
    /// ([`UNSEEN_FOR_MS`](crate::daemon::unseen::UNSEEN_FOR_MS)).
    const DAY_MINUTES: i64 = 24 * 60;

    /// The tick of the ends, the watch and then the quiet sessions, as the socket runs them.
    fn tick_ends(hubbed: &mut Hubbed) {
        ticks(hubbed, 1);
        tick_quiet(hubbed);
    }

    /// A session that nothing sees ends `lost` at its last event once a day has passed since
    /// it on the clock of the daemon, and not a millisecond before, once: the crash of a harness
    /// after a start and a call of a tool, under a session whose hooks named no process, with no
    /// record of its process and no transcript that the importer follows, as the crash of the week
    /// of the soak.
    #[test]
    fn a_session_that_nothing_sees_ends_lost_at_its_last_event_once_a_day_has_passed() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "crashed"), None),
            200
        );
        clock.set(minute(5));
        assert_eq!(post(&mut hubbed, &hook("PreToolUse", "crashed"), None), 200);
        assert!(hubbed.hub.watched().is_empty(), "no hook named a process");
        assert_eq!(
            u64::try_from(DAY_MINUTES * 60_000).ok(),
            Some(crate::daemon::unseen::UNSEEN_FOR_MS),
            "a day"
        );
        for at in [6, 60, DAY_MINUTES, 4 + DAY_MINUTES] {
            clock.set(minute(at));
            tick_ends(&mut hubbed);
        }
        let before = minute(5 + DAY_MINUTES).unix_millis() - 1;
        clock.set(Timestamp::from_unix_millis(before).expect("a time"));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a millisecond before the day: Unseen::due in crates/hive/src/daemon/unseen.rs"
        );
        clock.set(minute(5 + DAY_MINUTES));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            ["lost"],
            "at the day: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
        );
        assert_eq!(
            ends_at(&hubbed),
            [minute(5).to_string()],
            "at the call of the tool, its last event"
        );
        clock.set(minute(6 + 2 * DAY_MINUTES));
        tick_ends(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "once");
    }

    /// A session that a hook or a record of this node holds by a live process, of the id and the
    /// time at which the system made it, is never ended after a day, however long it stays
    /// silent: the watch alone ends it, once its process is gone, at its last event.
    #[test]
    fn a_session_that_a_hook_or_a_record_holds_by_a_live_process_never_ends_after_a_day() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        told.runs(41, 1);
        told.runs(52, 7);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "hooked"), Some("41")),
            200
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "recorded"), None),
            200
        );
        let records = || vec![record(52, 7, "recorded", minute(0))];
        for day in 1..=3 {
            let at = day * DAY_MINUTES + 5;
            clock.set(minute(at));
            hubbed.hub.looked(look_at(at, &[], records()));
            ticks(&mut hubbed, 1);
            assert!(
                hubbed.hub.lose_quiet().is_none(),
                "day {day}: their processes run, so the tick hands no job: judged in crates/hive/src/daemon/hub.rs"
            );
            assert_eq!(ends(&hubbed), Vec::<String>::new(), "day {day}");
        }
        assert_eq!(hubbed.hub.watched().len(), 2, "both held");
        told.ended(41);
        told.ended(52);
        ticks(&mut hubbed, 2);
        tick_quiet(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(0).to_string(), minute(0).to_string()],
            "the watch ends each once its process is gone, at its last event"
        );
    }

    /// A session whose transcript the importer reads on in is not ended after a day, though no
    /// event of it came: a transcript still read, in the middle of its file, at every look. Once
    /// no look read on in it for a day, in a folder whose looks are no longer whole, so that it
    /// is never quiet, it ends at its last event.
    #[test]
    fn a_session_whose_transcript_moves_is_not_ended_after_a_day() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "followed"), None),
            200
        );
        let mut at = 0;
        while at <= 2 * DAY_MINUTES {
            clock.set(minute(at));
            hubbed.hub.looked(look_at(at, &["followed"], Vec::new()));
            tick_ends(&mut hubbed);
            assert_eq!(
                ends(&hubbed),
                Vec::<String>::new(),
                "minute {at}: its transcript moves: Quiet::moved_since in crates/hive/src/daemon/quiet.rs"
            );
            at += 60;
        }
        let last = at - 60;
        let not_whole = |at: i64| crate::daemon::quiet::Look {
            whole: false,
            ..look_at(at, &[], Vec::new())
        };
        while at < last + DAY_MINUTES {
            clock.set(minute(at));
            hubbed.hub.looked(not_whole(at));
            tick_ends(&mut hubbed);
            assert_eq!(
                ends(&hubbed),
                Vec::<String>::new(),
                "minute {at}: within the day"
            );
            at += 60;
        }
        clock.set(minute(last + DAY_MINUTES));
        hubbed.hub.looked(not_whole(last + DAY_MINUTES));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(0).to_string()],
            "a day after the last look that read on in it, at its last event"
        );
    }

    /// The sessions that nothing sees end within the budget of time of the job of a tick, which
    /// they share with the quiet ones: a backlog of 200, as at the first tick of a daemon that
    /// comes to a home where they stood for days, clears over the ticks, each ending as many as the
    /// time of their appends fits in
    /// [`QUIET_ENDS_BUDGET_MS`](crate::daemon::quiet::QUIET_ENDS_BUDGET_MS), and each once.
    #[test]
    fn a_backlog_of_sessions_that_nothing_sees_clears_over_ticks_each_within_the_budget() {
        use std::collections::BTreeSet;

        use crate::daemon::hub::testing::{Costly, hub_over};
        use crate::daemon::quiet::QUIET_ENDS_BUDGET_MS;

        const BACKLOG: usize = 200;
        const COST: u64 = 1;

        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let cost = hive_core::time::Duration::from_millis(COST).expect("a cost");
        let mut hubbed = hub_over(
            3,
            |store| Costly {
                store,
                clock: Arc::clone(&clock),
                cost,
            },
            |mut parts, token| {
                parts.clock = Arc::clone(&clock) as Arc<dyn Clock>;
                Hub::with(
                    parts,
                    Given {
                        token: Some(token),
                        ..Given::default()
                    },
                )
            },
        );
        let token = hubbed.token.clone();
        for n in 0..BACKLOG {
            let input = hook("SessionStart", &format!("s-{n:04}"));
            let answer = hubbed.ask("POST", "/hooks/claude-code", &token, &[], input.as_bytes());
            assert_eq!(answer.status, 200);
        }
        let ended = |hubbed: &Hubbed<Costly>| -> Vec<String> {
            hubbed
                .texts()
                .iter()
                .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                .filter(|event| event["kind"] == "session.ended")
                .map(|event| event["session"].as_str().unwrap_or("").to_owned())
                .collect()
        };
        let fits = usize::try_from(QUIET_ENDS_BUDGET_MS / COST).expect("a count");
        let mut ticks = 0;
        let mut at = 2 * DAY_MINUTES;
        while ended(&hubbed).len() < BACKLOG {
            ticks += 1;
            assert!(ticks <= BACKLOG.div_ceil(fits), "the backlog clears");
            clock.set(minute(at));
            at += 1;
            let before = ended(&hubbed).len();
            let began = clock.now();
            if let Some(waiting) = hubbed.hub.lose_quiet() {
                hubbed.hub.lost_quiet(waiting.kept_now());
            }
            let spent = u64::from(clock.now().since(began).expect("the clock moves on"));
            let now_ended = ended(&hubbed).len() - before;
            assert!(
                spent <= QUIET_ENDS_BUDGET_MS,
                "tick {ticks}: {now_ended} ends took {spent} ms of the writer, past the budget: Spent::more in crates/hive/src/daemon/quiet.rs"
            );
            assert_eq!(
                now_ended,
                fits.min(BACKLOG - before),
                "tick {ticks}: as many as the budget holds"
            );
        }
        assert_eq!(ticks, BACKLOG.div_ceil(fits), "over the ticks");
        assert_eq!(
            ended(&hubbed).iter().collect::<BTreeSet<_>>().len(),
            BACKLOG,
            "each once"
        );
        clock.set(minute(at));
        assert!(hubbed.hub.lose_quiet().is_none(), "nothing more to end");
    }

    /// Posts a hook that names no process and that the harness fired `before` milliseconds before
    /// the time of the clock of the daemon of a test at its start, with the seed `seed` in its
    /// stamp, and gives its status.
    fn post_fired_unnamed(hubbed: &mut Hubbed, input: &str, before: i64, seed: u8) -> u16 {
        let token = hubbed.token.clone();
        let stamp = fired(before, seed);
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(crate::daemon::stamp::STAMP, stamp.as_str())],
            input.as_bytes(),
        );
        answer.status
    }

    /// The kinds of the events in the log, in their order.
    fn kinds(hubbed: &Hubbed) -> Vec<String> {
        hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .map(|event| event["kind"].as_str().unwrap_or("").to_owned())
            .collect()
    }

    /// The first event of the kind `kind` in the log.
    fn first_of(hubbed: &Hubbed, kind: &str) -> serde_json::Value {
        hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .find(|event| event["kind"] == kind)
            .unwrap_or_else(|| panic!("an event {kind}"))
    }

    /// The id that the field `name` of `event` holds.
    fn field<T: core::str::FromStr>(event: &serde_json::Value, name: &str) -> T {
        let text = event[name].as_str().expect("an id");
        text.parse().unwrap_or_else(|_| panic!("an id: {text}"))
    }

    /// An event of the session that `started` starts, at `at`, of the source `source`, with the
    /// data `data`.
    fn of_the_session(
        started: &serde_json::Value,
        at: Timestamp,
        source: hive_core::event::Source,
        data: hive_core::event::Data,
    ) -> String {
        use hive_core::clock::Draw;
        use hive_core::event::{Event, EventFields, EventId};

        let event = Event::new(EventFields {
            id: Draw::given(at, [9; RANDOM_BYTES]).id(EventId::new),
            at,
            node: field(started, "node"),
            source,
            run: Some(field(started, "run")),
            agent: Some(field(started, "agent")),
            session: Some(field(started, "session")),
            turn: None,
            actor: None,
            data,
        })
        .expect("an event");
        serde_json::to_string(&event).expect("a text")
    }

    /// Appends `texts` to the log through the keeper, and brings the hub up to them.
    fn append(hubbed: &mut Hubbed, texts: Vec<String>) {
        let waiting = hubbed
            .hub
            .write(Box::new(move |writing| {
                writing.writer().append(texts).map(|_| ())
            }))
            .expect("the keeper takes the job");
        hubbed
            .hub
            .written(waiting.kept_now())
            .expect("the texts are kept");
    }

    /// A session whose events still come is never ended by the day, however old the times that
    /// they state: a start stamped two days back, as from a spool that the shim kept while no
    /// daemon ran, or as in the week of the soak, then a tick, then a call and an end of it, gives
    /// the end `closed` alone, and no end of its run before it. The day runs from the last take
    /// of an event of it on the clock of the daemon as well as from the time that it states.
    #[test]
    fn a_session_whose_events_still_come_never_ends_by_the_day_however_old_their_times() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        let two_days = 2 * DAY_MINUTES * 60_000;
        let start = hook("SessionStart", "spooled");
        assert_eq!(post_fired_unnamed(&mut hubbed, &start, two_days, 1), 200);
        clock.set(minute(1));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "taken a minute ago: Unseen::due in crates/hive/src/daemon/unseen.rs"
        );
        let call = hook("PreToolUse", "spooled");
        assert_eq!(
            post_fired_unnamed(&mut hubbed, &call, two_days - 1_000, 2),
            200
        );
        let end = hook("SessionEnd", "spooled");
        assert_eq!(
            post_fired_unnamed(&mut hubbed, &end, two_days - 2_000, 3),
            200
        );
        assert_eq!(ends(&hubbed), ["closed"], "its own end alone");
        let kinds = kinds(&hubbed);
        let closed = (kinds.iter())
            .position(|kind| kind == "session.ended")
            .expect("the end");
        assert!(
            !kinds[..closed].iter().any(|kind| kind == "run.ended"),
            "no end of its run before its end: {kinds:?}"
        );
    }

    /// No session that nothing sees ends before the first whole look of each importer of
    /// transcripts that runs, as before it the records of the live processes have not reached
    /// the watch; a look that is not whole is not enough. An importer that stopped holds nothing
    /// back.
    #[test]
    fn no_session_that_nothing_sees_ends_before_the_first_whole_look_of_each_importer() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        hubbed.hub.importing("claude-code", true);
        hubbed.hub.importing("stopped-harness", true);
        hubbed.hub.importing("stopped-harness", false);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "unread"), None),
            200
        );
        clock.set(minute(DAY_MINUTES + 5));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "no look yet: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
        );
        let part = crate::daemon::quiet::Look {
            whole: false,
            ..look_at(DAY_MINUTES + 6, &[], Vec::new())
        };
        clock.set(minute(DAY_MINUTES + 6));
        hubbed.hub.looked(part);
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "a look that is not whole"
        );
        clock.set(minute(DAY_MINUTES + 7));
        hubbed.hub.looked(look_at(DAY_MINUTES + 7, &[], Vec::new()));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(0).to_string()],
            "after the first whole look, the importer that stopped aside: Unseen::importing in crates/hive/src/daemon/unseen.rs"
        );
    }

    /// A session whose last start waited in the spool, and that nothing but its hooks says anything of, does not
    /// end by the day while a process that a hook named for it runs, or while the system does not tell of that
    /// one. A later process under its id is another one.
    #[test]
    fn no_day_ends_a_session_whose_start_named_no_harness_while_one_that_was_named_runs() {
        let told = Arc::new(Told::default());
        told.runs(43, 7);
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        let start = hook("SessionStart", "waits").replace("startup", "resume");
        assert_eq!(post(&mut hubbed, &start, None), 200);
        let call = hook("PreToolUse", "waits");
        assert_eq!(post(&mut hubbed, &call, Some("43")), 200);
        for day in 1..=3 {
            if day == 2 {
                told.fails(43);
            }
            clock.set(minute(day * DAY_MINUTES + 5));
            hubbed
                .hub
                .looked(look_at(day * DAY_MINUTES + 5, &[], Vec::new()));
            ticks(&mut hubbed, 2);
            assert!(
                hubbed.hub.lose_quiet().is_none(),
                "day {day}: judged in crates/hive/src/daemon/hub.rs"
            );
        }
        told.runs(43, 8);
        tick_quiet(&mut hubbed);
        assert_eq!(ends(&hubbed), ["lost"], "a later process under its id");
    }

    /// Processes of a test that the system refuses for so many questions more, and tells of after that.
    struct Refused(Arc<Told>, Mutex<u32>);

    impl Processes for Refused {
        fn process(&self, id: u32) -> Seen {
            let mut more = self.1.lock().expect("the questions of the test");
            if *more == 0 {
                return self.0.process(id);
            }
            *more -= 1;
            Seen::Refused
        }

        fn role(&self, process: Process) -> Role {
            self.0.role(process)
        }

        fn shown(&self, process: Process) -> Shown {
            self.0.shown(process)
        }
    }

    /// The tick picks a session of which the system says that no harness runs. Its job asks once more, and ends
    /// nothing where one runs then.
    #[test]
    fn the_job_of_the_tick_asks_once_more_whether_a_harness_may_wait() {
        for (refused, ended) in [(1, &[][..]), (2, &["lost"])] {
            let told = Arc::new(Told::default());
            told.runs(43, 7);
            let clock = Arc::new(SimulatedClock::new(minute(0)));
            let mut hubbed = hub_clocked(&told, &clock);
            let asked = Arc::new(Refused(told, Mutex::new(0)));
            (hubbed.hub).watch_with(Arc::clone(&asked) as Arc<dyn Processes>);
            let start = hook("SessionStart", "waits").replace("startup", "resume");
            assert_eq!(post(&mut hubbed, &start, None), 200);
            let call = hook("PreToolUse", "waits");
            assert_eq!(post(&mut hubbed, &call, Some("43")), 200);
            for at in [0, DAY_MINUTES + 5] {
                assert!(hubbed.hub.lose_quiet().is_none(), "at {at}, the premise");
                clock.set(minute(at));
                hubbed.hub.looked(look_at(at, &[], Vec::new()));
            }
            *asked.1.lock().expect("the questions of the test") = refused;
            let waiting = hubbed.hub.lose_quiet().expect("the tick picks the session");
            hubbed.hub.lost_quiet(waiting.kept_now());
            assert_eq!(ends(&hubbed), ended, "refused {refused} times");
        }
    }

    /// The clock of the node is set back after a harness took a session up, and another one, which nobody
    /// names, takes it up after that. The time of the first start lies after the clock then, and does not make
    /// the second one an earlier start: no hook of the first makes the session known, also once the clock has
    /// passed that time.
    #[test]
    fn a_start_after_the_clock_was_set_back_is_no_earlier_one() {
        for set_back in [true, false] {
            let told = Arc::new(Told::default());
            told.runs(41, 7);
            let clock = Arc::new(SimulatedClock::new(minute(10)));
            let mut hubbed = hub_clocked(&told, &clock);
            let mut says = |at: i64, seed: u8, input: &str, id: Option<&str>| {
                let before = -at * 60_000;
                let status = match id {
                    Some(id) => post_stamped(&mut hubbed, input, id, &fired(before, seed)),
                    None => post_fired_unnamed(&mut hubbed, input, before, seed),
                };
                assert_eq!(status, 200);
                let session = started(&hubbed, 0).0;
                hubbed.hub.watched().knows(session)
            };
            let start = hook("SessionStart", "one");
            let again = start.replace("startup", "resume");
            assert!(says(10, 1, &start, Some("41")), "the premise");
            clock.set(minute(if set_back { 5 } else { 11 }));
            // Where the clock was not set back, the start of an earlier time waited.
            let knows = says(5, 2, &again, None);
            assert_eq!(knows, !set_back, "set back: {set_back}");
            clock.set(minute(20));
            let call = hook("PreToolUse", "one");
            let knows = says(20, 3, &call, Some("41"));
            assert_eq!(knows, !set_back, "later, set back: {set_back}");
        }
    }

    /// So it is the other way round: the clock is set back after a harness that nobody names took the session up,
    /// and one that names itself takes it up after that. It makes the session known, also once the clock has
    /// passed the time of the first start. One that was fired before that start and comes later does not.
    #[test]
    fn a_named_start_after_the_clock_was_set_back_is_the_later_one() {
        for set_back in [true, false] {
            let mut story = Story::new();
            story.told.runs(43, 7);
            story.says("startup", By::Process("41"));
            story.at = 10;
            story.says("resume", By::Nobody);
            assert!(!story.knows(), "the premise");
            story.clock.set(minute(if set_back { 5 } else { 11 }));
            let again = hook("SessionStart", "one").replace("startup", "resume");
            let status = post_stamped(&mut story.hubbed, &again, "43", &fired(-5 * 60_000, 9));
            assert_eq!(status, 200);
            assert_eq!(story.knows(), set_back, "set back: {set_back}");
            story.at = 20;
            story.says("PreToolUse", By::Process("43"));
            assert_eq!(story.knows(), set_back, "later, set back: {set_back}");
        }
        // The spool may bring one of before that start, so there the times alone say the order.
        let mut story = Story::new();
        story.says("startup", By::Process("41"));
        story.at = 10;
        story.says("resume", By::Nobody);
        story.at = 4;
        story.says("resume", By::Framed(framed(43, 7)));
        assert!(!story.knows(), "a start that waited");
    }

    /// A session that the daemon only met, with no start of it, comes under the rule as a started
    /// one does: where nothing sees it, it ends `lost` at its meeting a day after it.
    #[test]
    fn a_session_only_met_ends_lost_once_nothing_saw_it_for_a_day() {
        use hive_core::event::{Data, Source, session};

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        // A start of the session on another daemon names its run and its agent.
        let mut elsewhere = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut elsewhere, &hook("SessionStart", "met"), None),
            200
        );
        let started = first_of(&elsewhere, "session.started");
        let met = Data::SessionMet(session::Met {
            harness: "claude-code".parse().expect("a harness"),
            harness_id: hive_core::id::ExternalId::from_reported("met").expect("an id"),
        });
        let texts = vec![
            serde_json::to_string(&first_of(&elsewhere, "run.started")).expect("a text"),
            serde_json::to_string(&first_of(&elsewhere, "agent.started")).expect("a text"),
            of_the_session(&started, minute(0), Source::Hive, met),
        ];
        let mut hubbed = hub_clocked(&told, &clock);
        append(&mut hubbed, texts);
        assert_eq!(
            kinds(&hubbed).last().map(String::as_str),
            Some("session.met")
        );
        clock.set(minute(DAY_MINUTES - 1));
        tick_ends(&mut hubbed);
        assert_eq!(ends(&hubbed), Vec::<String>::new(), "within the day");
        clock.set(minute(DAY_MINUTES));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(0).to_string()],
            "a day after its meeting: judged in crates/hive/src/daemon/hub.rs"
        );
    }

    /// An event of a session that the writer takes after the tick picked the session keeps it, as
    /// the job holds each end to the last sign of life that the hub saw: an event that lands
    /// between the pick and the job ends nothing, and the session ends a day after it instead.
    #[test]
    fn an_event_taken_after_the_pick_keeps_a_session_that_nothing_sees() {
        use hive_core::event::{Data, Source, session};

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "landing"), None),
            200
        );
        let compacted = Data::SessionCompacted(session::Compacted {
            context_before: None,
            context_after: None,
        });
        let text = of_the_session(
            &first_of(&hubbed, "session.started"),
            minute(1),
            Source::Hook,
            compacted,
        );
        clock.set(minute(DAY_MINUTES));
        let landing = hubbed
            .hub
            .write(Box::new(move |writing| {
                writing.writer().append(vec![text]).map(|_| ())
            }))
            .expect("the keeper takes the job");
        let waiting = hubbed.hub.lose_quiet().expect("the tick picks the session");
        hubbed
            .hub
            .written(landing.kept_now())
            .expect("the event is kept");
        hubbed.hub.lost_quiet(waiting.kept_now());
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "the job ends nothing: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
        );
        clock.set(minute(2 * DAY_MINUTES - 1));
        tick_ends(&mut hubbed);
        assert_eq!(ends(&hubbed), Vec::<String>::new(), "a day from its take");
        clock.set(minute(2 * DAY_MINUTES));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(1).to_string()],
            "a day after the event that landed, at it"
        );
    }

    /// A session that Hive launched never ends by the day, however long nothing sees it: its
    /// launch ends it.
    #[test]
    fn a_session_that_hive_launched_never_ends_by_the_day() {
        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "launched-one"), None),
            200
        );
        launched(&mut hubbed, "launched-one");
        for day in 1..=3 {
            clock.set(minute(day * DAY_MINUTES + 5));
            tick_ends(&mut hubbed);
            assert_eq!(
                ends(&hubbed),
                Vec::<String>::new(),
                "day {day}: Hive launched it: judged in crates/hive/src/daemon/hub.rs"
            );
        }
    }

    /// The day runs from the time that the last event of a session states as well: where the clock
    /// of its harness runs an hour ahead of the daemon's, an event taken at the start of the day
    /// that states a time an hour later keeps the session until a day after that time, and it
    /// ends then, at that time.
    #[test]
    fn a_session_whose_harness_runs_ahead_waits_a_day_from_the_time_that_its_last_event_states() {
        use hive_core::event::{Data, Source, session};

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "ahead"), None), 200);
        let compacted = Data::SessionCompacted(session::Compacted {
            context_before: None,
            context_after: None,
        });
        let ahead = of_the_session(
            &first_of(&hubbed, "session.started"),
            minute(60),
            Source::Hook,
            compacted,
        );
        append(&mut hubbed, vec![ahead]);
        clock.set(minute(DAY_MINUTES + 59));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends(&hubbed),
            Vec::<String>::new(),
            "taken a day ago, stated within the day: held_past in crates/hive/src/daemon/unseen.rs"
        );
        clock.set(minute(DAY_MINUTES + 60));
        tick_ends(&mut hubbed);
        assert_eq!(
            ends_at(&hubbed),
            [minute(60).to_string()],
            "a day after the time that it states, at it"
        );
    }
    /// The session of the start of the place `place` among the starts in the log, with that
    /// start.
    fn started(hubbed: &Hubbed, place: usize) -> (SessionId, serde_json::Value) {
        let start = hubbed
            .texts()
            .iter()
            .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
            .filter(|event| event["kind"] == "session.started")
            .nth(place)
            .unwrap_or_else(|| panic!("a start at the place {place}"));
        (field(&start, "session"), start)
    }

    /// The sessions with no end (`unseen.rs`), in the order of the changes of their last events,
    /// as the hub keeps them up, once it is held that a rebuild from the log, as at a start, gives
    /// the same.
    fn unended_of(hubbed: &Hubbed) -> Vec<SessionId> {
        let [kept, rebuilt] = hubbed.unended();
        assert_eq!(
            kept, rebuilt,
            "kept up as a rebuild gives it: Unended in crates/hive/src/daemon/unseen.rs"
        );
        kept.between(None, core::num::NonZeroU64::MAX)
    }

    /// A compaction of a session, an event by which it goes on.
    fn compacted() -> hive_core::event::Data {
        use hive_core::event::{Data, session};

        Data::SessionCompacted(session::Compacted {
            context_before: None,
            context_after: None,
        })
    }

    /// An end of a session, `closed`.
    fn closed() -> hive_core::event::Data {
        use hive_core::event::{Data, session};

        Data::SessionEnded(session::Ended {
            cause: hive_core::spine::EndCause::Closed {},
            harness_id: None,
        })
    }

    /// An event that comes again under another session, as the store lets it, leaves the sessions
    /// with no end as a rebuild from the log does: the end of the session `a` comes again as an
    /// event of the session `b`, so `a` has no end again, and both stand among them, kept up as at
    /// a start.
    #[test]
    fn an_event_that_comes_again_under_another_session_leaves_the_sessions_as_a_rebuild_does() {
        use hive_core::event::Source;

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "a"), None), 200);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "b"), None), 200);
        let ((a, started_a), (b, started_b)) = (started(&hubbed, 0), started(&hubbed, 1));
        assert_eq!(unended_of(&hubbed), [a, b], "two starts");
        // The two texts state one time, so they hold one id (`of_the_session`).
        append(
            &mut hubbed,
            vec![of_the_session(
                &started_a,
                minute(1),
                Source::Hook,
                closed(),
            )],
        );
        assert_eq!(unended_of(&hubbed), [b], "a ended");
        append(
            &mut hubbed,
            vec![of_the_session(
                &started_b,
                minute(1),
                Source::Hook,
                compacted(),
            )],
        );
        assert_eq!(
            unended_of(&hubbed),
            [a, b],
            "the end of a came again as an event of b, and a has no end again"
        );
    }

    /// An event of which the content is lost comes after the end of its session was settled: the tree takes the end back,
    /// so the session stands among those with no end, as after a rebuild from the log, and ends `lost` a day later. One of
    /// a later build takes nothing back and leaves it out.
    #[test]
    fn a_lost_event_after_the_end_of_a_session_brings_it_back_among_those_with_no_end() {
        use hive_core::event::Source;

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "a"), None), 200);
        let (a, start) = started(&hubbed, 0);
        clock.set(minute(5));
        assert_eq!(post(&mut hubbed, &hook("SessionEnd", "a"), None), 200);
        assert_eq!(unended_of(&hubbed), [], "it ended");
        let whole = |at| of_the_session(&start, minute(at), Source::Hook, compacted());
        let later = whole(6).replacen("session.compacted", "session.later_mark", 1);
        assert_ne!(later, whole(6));
        append(&mut hubbed, vec![later]);
        assert_eq!(unended_of(&hubbed), [], "an event of a later build");
        let of: serde_json::Value = serde_json::from_str(&whole(7)).expect("JSON");
        let lost = format!(
            r#"{{"row_damaged":{{"change":1,"why":"its text is no JSON"}},"id":{},"session":{}}}"#,
            of["id"], of["session"]
        );
        append(&mut hubbed, vec![lost]);
        assert_eq!(unended_of(&hubbed), [a], "it may have gone on");
        clock.set(minute(DAY_MINUTES + 6));
        tick_ends(&mut hubbed);
        assert_eq!(unended_of(&hubbed), [], "a day passed with no event of it");
    }

    /// An event of a later build takes no end back, and it is one of its session all the same: a session of which nothing
    /// came since but such an event, 12 hours after its start, ends `lost` a day after that event and not a day after the start.
    #[test]
    fn the_day_of_a_session_runs_from_an_event_of_a_later_build_as_well() {
        use hive_core::event::Source;

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(post(&mut hubbed, &hook("SessionStart", "a"), None), 200);
        let (a, start) = started(&hubbed, 0);
        clock.set(minute(DAY_MINUTES / 2));
        let whole = of_the_session(&start, minute(DAY_MINUTES / 2), Source::Hook, compacted());
        append(
            &mut hubbed,
            vec![whole.replacen("session.compacted", "session.later_mark", 1)],
        );
        for at in [DAY_MINUTES + 1, DAY_MINUTES + 60, DAY_MINUTES * 3 / 2 - 2] {
            clock.set(minute(at));
            tick_ends(&mut hubbed);
            assert_eq!(unended_of(&hubbed), [a], "{at} minutes after the start");
        }
        clock.set(minute(DAY_MINUTES * 3 / 2 + 2));
        tick_ends(&mut hubbed);
        assert_eq!(
            (unended_of(&hubbed), ends(&hubbed)),
            (vec![], vec!["lost".to_owned()])
        );
    }

    /// The sessions with no end are those that the tree holds with no end that stands, and no
    /// other, kept up as a rebuild from the log gives them: an end takes a session out; a line of
    /// its transcript read after the end that states a time before it takes nothing back, and
    /// leaves no entry, however many days pass; a line that states a later time takes the end
    /// back, and the session in again; and an end that states a time before the session last went
    /// on does not stand, and takes nothing out.
    #[test]
    fn the_sessions_with_no_end_are_those_that_the_tree_holds_with_no_end_that_stands() {
        use hive_core::event::Source;

        let told = Arc::new(Told::default());
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let mut hubbed = hub_clocked(&told, &clock);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "closes"), None),
            200
        );
        clock.set(minute(5));
        assert_eq!(post(&mut hubbed, &hook("SessionEnd", "closes"), None), 200);
        let (closes, started_closes) = started(&hubbed, 0);
        assert_eq!(unended_of(&hubbed), [], "closed");
        let late = of_the_session(
            &started_closes,
            minute(2),
            Source::TranscriptImport,
            compacted(),
        );
        append(&mut hubbed, vec![late]);
        assert_eq!(
            unended_of(&hubbed),
            [],
            "a late line stated before the end takes nothing back: Unended::settle in crates/hive/src/daemon/unseen.rs"
        );
        for day in 1..=3 {
            clock.set(minute(day * DAY_MINUTES + 10));
            tick_ends(&mut hubbed);
        }
        assert_eq!(unended_of(&hubbed), [], "three days on");
        assert_eq!(ends(&hubbed), ["closed"], "its end stands alone");
        let after = of_the_session(
            &started_closes,
            minute(7),
            Source::TranscriptImport,
            compacted(),
        );
        append(&mut hubbed, vec![after]);
        assert_eq!(
            unended_of(&hubbed),
            [closes],
            "a line after the end takes it back"
        );
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "goes-on"), None),
            200
        );
        let (goes_on, started_goes_on) = started(&hubbed, 1);
        let on = of_the_session(
            &started_goes_on,
            minute(3 * DAY_MINUTES + 20),
            Source::Hook,
            compacted(),
        );
        append(&mut hubbed, vec![on]);
        let early = of_the_session(
            &started_goes_on,
            minute(3 * DAY_MINUTES + 18),
            Source::Hook,
            closed(),
        );
        append(&mut hubbed, vec![early]);
        assert_eq!(
            unended_of(&hubbed),
            [closes, goes_on],
            "an end stated before the session last went on does not stand"
        );
    }
}
