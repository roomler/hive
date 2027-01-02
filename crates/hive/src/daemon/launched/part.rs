//! The part `launched`: the sessions that the daemon launched, held across its restarts.
//!
//! At its start the part makes the control of Claude Code over the daemon's spawn
//! ([`super::spawn::KeeperSpawn`]), whose keepers are the program in its mode [`KEEP`], and takes
//! up again each session that it kept ([`KEPT`] in the session's folder under `sessions` of the
//! home). It holds each such session at once, so that a command may name it, and takes them up beside
//! each other, each on a thread of its own that also asks for it again: a keeper that takes a connection and
//! says nothing holds back no session but its own. The control follows such a session's
//! stream from its first byte, so the intake is given every line again: the events of the stream
//! have the ids that the harness's own ids derive, so the store takes each once, and no line that
//! the session wrote while no daemon ran is lost.
//!
//! A kept session whose reach does not read, as one that another build wrote, is said in the log
//! and left as it is: it is neither taken up nor ended. A kept session whose folder holds neither
//! its keeper's reach nor its stream was cut before its keeper started, and is forgotten. One whose keeper took the
//! start and has no reach yet is waited for, and that keeper is ended after a minute ([`claim`]). A session
//! whose keeper no longer runs is given from its stream's file, and then forgotten once what its
//! keeper left of its tree is ended, since a keeper gone is no tree ended: on Linux and macOS the
//! part ends the harness's group, only where the group is surely of the session's tree
//! (`left::end`); on Windows, where the keeper's job ends the tree as it closes,
//! the part ends the harness where it still runs, and keeps the session and asks again where it
//! cannot (`end_left_tree`). A session whose keeper runs and did not answer is no session gone:
//! the part keeps it, says so in the daemon's log, and asks again after a pause that grows from
//! [`AGAIN_FIRST`] to [`AGAIN_LONGEST`] by the daemon's clock. A session kept for a tree that may
//! run is asked again after a pause of its own that grows to [`AGAIN_TREE_LONGEST`], and what the
//! part says of it is said once, and again only where it changes. The keeper and the harness are
//! each named by their ids and the starts that the keeper recorded ([`Record`]), and a start is
//! compared for equality with the start of the process that holds the id now, so that no change of the clock makes
//! another process the keeper or the harness. The spawn takes on Windows any process that holds the keeper's id for the
//! keeper; a process that Windows created at another time than the keeper recorded of itself is
//! not the keeper, and the part takes such a session up as one whose keeper no longer runs
//! (`keeper_is_gone`). Only where a record tells no start are times of day put in an order, and never against a keeper
//! that answers.
//!
//! A session that ends by itself, with no stop, gets its end in the log from the part (`Ender`), since a harness
//! that is killed, or whose hook does not reach Hive, tells of none: `closed` where its process ended with the
//! exit code 0, `crashed` with another, `killed` where a signal ended it on Linux or macOS, and `lost` where
//! nothing says how it ended, as where it ended while no daemon ran and its keeper is gone. Where a keeper went without
//! a word, no end is written before its harness is gone. A loss is at the last
//! time that the session showed life, as every loss is (`Tree::lost_at`), and not at the time at which the part
//! found it. Where an end of the session stands already, by the rule of the tree, the part writes none. One that
//! stands no more, since the session went on after it, counts for nothing, but where it was a stop that no
//! person prompted the session after: a line that came after the record of the stop takes that back, and the
//! session then ends `stopped` once more, by who stopped it, or `rotated` by who rotated its agent. So it does while
//! the part stops it, or a stop of it is kept that no person took back, whatever came after the record of that stop: the
//! first hook of a session that was stopped as it started, or the end that a hook of the stopped harness told, which then
//! counts for nothing. A stop of the person stands over the end of a rotation that was recorded before it. The part
//! lets go of no session that ended or was stopped before an end of it stands in the log, and an end that the log does
//! not take holds up no other. A session that somebody resumed by hand in a terminal runs in a process that no keeper
//! holds: the part writes no loss of it, and the daemon's watch of the processes that the hooks name says when it ends.
//! Where the log holds no end of the harness that Hive started, the part writes the loss of that one at the time at
//! which the other process took the session up. So the session goes on, and the log says whose process runs it
//! (`Last::in_it_since` of the run tree).
//!
//! Of a session that ended before it started, as one whose harness refused an option, the log holds no start, and the
//! run that its launch opened would stand as one that runs for ever. The part records the end `not_started` of that run
//! and says in the daemon's log how the harness ended ([`super::unstarted`]).
//!
//! A launch keeps what reaches its session in the session's folder before the keeper starts, so
//! that a daemon killed at any step of the launch leaves the session to its next start, and the
//! part holds the session from then on. The context of observation that the part hands the
//! control answers the tree of each session that the part holds, so the events of its stream carry
//! the run and the agent that its launch was placed in from its first line. A launch
//! whose folder is there already is refused, so that an id of the harness drawn again never takes
//! the folder of another session. A launch that fails removes what it kept, where the folder
//! holds no reach of a keeper and no record of a tree, as it holds none once a start whose keeper did not answer has
//! ended that keeper and all that it started ([`super::spawn`]). Where it holds one, a harness may run, so the part holds
//! the session on: its hooks stay those of a launched session, and a stop ends it, also where its keeper is
//! gone. A start takes the session up, or writes its end.
//!
//! A launch is kept in the folder [`LAUNCHING`] of the home from before its record is written until
//! its session began, so that the record `session.launched` never stands in the log with nothing
//! after it. Of a launch that was recorded and did not begin, since it failed or since the daemon was
//! killed first, the part records the end `lost` of the session, once, and with it the end `not_started` of
//! the run that the launch opened, since no agent of its work began. A run that the launch joined goes on, and
//! so does one that it opened and that another launch joined. The part says it in the daemon's log, and the
//! session is not launched again. A start of the part takes a launch for begun where it holds the session and its
//! folder holds a reach or a stream, and where the log holds the start and the end of the session. It takes each start
//! from its keeper before it looks, where that did not take it yet ([`claim`]), so what never began then begins no more.
//! Where the keeper of
//! such a session says that the harness was never given its brief, since the daemon ended between the two, and where
//! neither its stream, the spool nor the log says that it works all the same, the launch did not begin: the part ends the
//! session and tells the person (`daemon/inbox/unbriefed.rs`).
//!
//! A next generation of an agent is a stop and a launch that are recorded together, or a launch alone where the session
//! before it had ended. The launch begins only once the part holds the session before no more: its tree ended and its
//! stream was taken to its end, so two sessions of one agent never work in one folder at once. From its record on no
//! process goes on with the session before either (`commands/own.rs`). Where the session before
//! goes on, since the person prompted it after the rotation and before its keeper was asked to end it, the next one
//! does not begin. Neither does it where the session before is stopped after the rotation, which ends the work of the
//! agent, nor where a try to end that one failed while its harness runs or may run: the rotation is over then, the end
//! of the session before is taken back as that of a stop is, and the person is told. A stop of the next one while it
//! waits calls it off as well. Where no session may begin any more once the session before is to be ended, since steer
//! went off or another harness was installed in between, the rotation is taken back and the session before goes on
//! (`Worker::takes_back`), so that no agent is left with none. That its stop ends nothing any more is kept in the place of
//! the stop first, so no later start ends the session that went on. A daemon that is killed between the two finds both kept:
//! its next start does the stop, and says of the launch that it did not begin. That ends no run, since the agent was
//! there before it.
//!
//! The commands of the sessions ([`super::commands`]) are checked under the lock of the hub and
//! recorded on the writer of the store. What a command asks of a session is done on a thread of
//! that session, once the event that records it is kept: the thread waits for the writer to keep
//! what came before it, and does the act only where the log then holds that event. A command whose
//! record the store did not keep does nothing.
//!
//! The commands of one session are done in the order in which they were recorded. Where the
//! writer does not tell yet whether a record is kept, or the keeper of the session does not answer,
//! the command is tried again after a pause that grows from [`AGAIN_FIRST`] to [`AGAIN_LONGEST`], and
//! the later commands of that session wait, while those of the other sessions go on. So does the
//! wait for a keeper that takes a connection and says nothing: it holds the thread of its own
//! session alone. Such a thread starts with a command and ends once none is left. Where a fault ends
//! it before that, the log says so, and the thread that the next command of the session starts takes
//! first the prompts and stops that it left, in their order, a prompt that reached its session once by
//! its id. It takes each a second time and no more, so that one at which the thread ends each time holds
//! up no other, and what it leaves then is for the next start of the part. A stop that nobody took back by a
//! later prompt does not lie until a next command: it is taken again at once, that one time. An interrupt lets go
//! of every prompt that was left, those that were taken twice among them, since nothing more is to begin, and
//! of the stop that such a prompt took back. They are said as not sent. A keeper that
//! does not answer is asked for [`ACT_MOST`] at the most: a prompt is then given up, and of a stop whose harness is
//! gone the keeper itself is ended (below). What a running part does not do of a command whose record is
//! kept, it says in the daemon's log, and so does a start of a prompt or a stop that an earlier
//! daemon kept. An interrupt that did not reach its session, or of which nobody knows whether it did, is told to the
//! person as well (`daemon/inbox/uninterrupted.rs`), also by the next start where the end of the daemon cut it: its event is
//! kept for that alone ([`INTERRUPTS`]), and it is never sent late. Two
//! commands do not wait:
//!
//! - A stop of the person goes ahead of what was not done yet. Those prompts are said as not sent.
//!   A stop names its session by Hive's id, and the folder of that session refuses any other
//!   launch, so a stop tried again reaches the session that it was given for and no other. Where the
//!   person prompts the session after a stop that has not ended it, the prompt wins: the kept stop
//!   is taken away before the prompt is sent, and that is said, so that no start of the part ends a
//!   session that the person used since. Where steer goes off before that prompt went out, also over a restart, the
//!   prompt is given up, and the stop is given back and done. So until the prompt is over, the file of the stop says that
//!   it was taken back ([`Pending::TakenBack`]). The stop of a rotation is not given back: the rotation is over with that
//!   prompt, and the session goes on. A prompt of any other actor, as of a rule or an agent, takes
//!   no stop away: it is said as not sent. From the moment at which the keeper is asked to end the session
//!   ([`Worker::asks_for_the_end`]) a prompt is refused, since the session would be given it and end: the words name the
//!   session in which the agent goes on, where there is one. Every prompt that was recorded before that moment is
//!   looked at first. Where the try fails the session takes prompts again. Once a stop ended the session, a prompt is
//!   refused, also while the session is still held for its stream.
//! - An interrupt is tried once. Where a command before it waits, it goes ahead of it, since a late
//!   one would cut a later turn.
//!
//! A stop is recorded as the end of its session before it is done. So where a try of it fails, the part looks at the
//! harness itself, by the id, the start and the boot that its keeper recorded (`harness_in`), and never takes another
//! process that holds the id now for it:
//!
//! - It runs: the part says so through [`Write::not_stopped`], by which the end is taken back and the person asked
//!   (`daemon/inbox/unstopped.rs`), also where the session was ended for the next one of its agent. It says it once for
//!   each stop and each thing that it found. What it found is asked for again in the job of the writer, so that no
//!   session is said to run that this part let go of since.
//! - The record or the system does not say whether it runs: the person is told that, and the end stands.
//! - It is gone, or was never there: an end of the session is made to stand, by the stop, and what was told goes.
//!
//! **A rotation is given up at the first try of its stop that fails**, where the harness runs or may run and nobody
//! stopped the session since. Its stop is given up with it: the session goes on as if nobody had asked, and no start of
//! the part ends it. That is kept in the place of the stop ([`Pending::GivenUp`]) before the end is taken back, so a daemon
//! that ends between the two asks its keeper nothing either, and tells the person at its next start. What was asked of the
//! keeper before may still be carried out, as it takes an ask up after nobody waits for the answer. So an end that the
//! session has within [`ACT_MOST`] is that of the rotation, by who rotated it, and the person is told that no next
//! session began. Meanwhile the session is none that rests ([`Rests::busy`]), so that no rule gives it work that the end
//! would cut. A later end is its own, and a stop of the person is theirs at any time. A prompt does not change whose end
//! it is.
//!
//! While the harness may run, every other stop is tried for as long as it takes, with no bound. Where the keeper itself is gone
//! and left the harness, a try of the stop ends what is left by itself, as a start of the part does. Where the harness is
//! gone and the keeper took no stop for [`ACT_MOST`], the part ends the keeper, by its id and the start that it recorded
//! of itself, and the next try takes the session as one whose keeper is gone. A keeper that recorded no start is not
//! ended by its id alone: that stop is left to the next start of the part, and the session stays held.
//!
//! No session is let go, and with it the rules that close its calls, but where its harness is gone (`harness_of`). The part
//! holds the record of the harness in memory from the end of the launch, or from its own start on. A record in the folder
//! that is not that one, that does not read or that went alone is "does not know": the session stays
//! held, no process is ended or named by it, and the look at the harness goes by the record in memory. Where the whole
//! folder went, a stop writes there again what the part knows, and ends the harness by it (`Worker::keeps_again`). After a start
//! the file is all there is, and a folder without it and without a reach is that of a session that ended. A record that
//! does not name its harness by a start, or that does not read, holds the session until its harness is seen to be gone or
//! until the system was started since it was written. Nothing but the
//! rights of the folder guards it, which are the person's: a session runs as that user and could write or remove it, and
//! no rule of Hive refuses that. A forged one can bring the end of a process of that user, which the session can end by
//! itself, and one that names no process that runs has the next start of the daemon let the session go with its rules.
//!
//! A resume that Hive wrote is no resume by hand: the end after it is written as that of any session that the part holds, at a time after it.
//!
//! A session is let go after a stop only once its stream was given to its end: the lines of the turn
//! that it wrote while no daemon ran, or as it was stopped, reach the intake first, and a daemon
//! killed before that takes the stream and the stop up again at its next start. A line counts as
//! given only where the intake says that it is kept ([`Intake::take`]). One that it does not keep is
//! given again after a pause that grows as that of a command, before the lines after it, and until
//! each is kept the part removes nothing that it keeps of the session.
//!
//! An answer of the person to a permission that a session asked for comes from another part of the
//! daemon, the inbox, through [`Answers`]. It names the event that records it, the session and the
//! harness's id of the call that waits, and takes its turn among the commands of the session: the
//! session's thread waits for the writer to pass the job that wrote the event, and sends nothing where
//! the log does not hold it. What became of the answer is told once, as [`Outcome`], whatever
//! happens to the session or to the part. An answer that did not reach the session is also said in
//! the daemon's log, with its call.
//!
//! Which calls wait is known from the stream of the session. After a restart the part reads that
//! stream from its start, so an answer is held until the stream was read to its end, with what the
//! session wrote while the answer waited, and is sent only then: a request that the session closed takes nothing and
//! is told as gone, and a call that was asked again takes the answer under the request that waits. A
//! call that took its answer before the restart waits again in that reading, while the tool that it
//! allowed still runs. Its keeper lives on and refuses a second answer to one request
//! ([`super::keeper::once`]), so the first verdict stands. It names the event that records the first,
//! by which the part tells an answer that reached the session at an earlier try from one that came
//! second. Where an answer went out to the keeper and nothing tells what came of it, it is told as
//! not known, and never as gone or as not reached. The keeper of an earlier build, whose session runs
//! on across an update, refuses an ask that names a record: no answer reaches such a session, each is
//! told as not reached, and the person answers in the session itself.
//!
//! A session can ask for the permission of a call before the daemon holds that call, as where the hook
//! that tells of it waits in the spool. The person is told of the request once the daemon holds the
//! call: a thread of the part looks at each such request again for as long as it waits, after pauses
//! that grow from `LOOKS_FIRST` to [`AGAIN_FIRST`] by the daemon's clock, and holds back no other
//! line of any session. Where the call does not come within `UNHEARD_MOST`, as where its hook failed,
//! the part raises the request without it, in the last turn of the session's own agent that
//! the log names, whether or not the log holds an end of it: a request that waits is over with no end that
//! came before it. Where the log names none, as where no hook reached Hive, the request has a turn of its
//! own. Where the part can raise none, the daemon's log says once that nobody was asked, and the part tries
//! on. The log says the same of a request that closed before anybody was told of it, for which nothing
//! waits any more.
//!
//! An answer and a prompt may wait for minutes in the line of their session, and a prompt over a restart of
//! the daemon too. Meanwhile the person may take back that Hive steers its sessions, or give another answer.
//! So before each try of either, the first after a restart too, the part asks the daemon whether it may go
//! still ([`Lets`]). What may not go is not sent: a prompt is given up and said, and an answer is told as
//! [`Outcome::Withheld`]. Where the daemon cannot tell of an answer, nothing goes out either, and it is
//! tried again within the bound. A stop and an interrupt are asked of nobody, since they only take away, and
//! a prompt that may not go does not go before a stop that waits. A launch waits for the writer and asks what
//! is installed before its harness starts, so it asks the daemon last. One that may not go any more did not begin,
//! and that is recorded as of every other launch that failed. Between that question and the act the part waits for a
//! keeper or writes a file, so each act itself is done under what the daemon gives for it (`acts.rs`): where steer went
//! off in between, nothing goes out, and it is told as if the question had said so.
//!
//! An answer is not kept for the next start of the part, unlike a prompt: who handed it is told
//! that it was not given, holds its event, and may hand it again.
//!
//! A part that stops, or that the daemon drops as a killed daemon would, takes nothing more of the
//! streams that it followed: the sessions run on in their keepers, and the next start of the part
//! takes them up again. The followers of a part that stops while its process goes on run on until
//! their sessions end or their keepers go, each holding a place of its keeper. The stop waits for
//! the thread of the commands no longer than the grace of the stop of the daemon ([`With::grace`]):
//! that thread may wait for the writer or for a keeper. One that has not ended by then is said, and
//! does nothing more once its wait is over.
//!
//! A session that a budget holds is launched with the most that it may spend, and its harness holds it to that
//! ([`hive_claude::launch::args::Arg::MaxBudget`]). Once its stream says that it has spent it, the part keeps
//! that in the session's folder ([`SPENT`]) and says it in the daemon's log. The session runs on and does
//! nothing more, so it is given no prompt, also after a restart of the daemon. That it has spent its budget is no
//! failure of it: nothing is written of one, and a stop ends it as it ends any other.
//!
//! A prompt and a stop are kept in the session's folder ([`PENDING`]) before their record is
//! written, and removed once the part did them or said that it does not, so that a daemon killed, or
//! a part stopped, between the record and the act does not lose the command: the part that starts
//! next takes up each command so kept whose record the log holds, once, in the order in which they
//! were recorded, and removes one whose record the log does not hold, which does nothing. The thread of
//! a session gets all of them before it starts, since the later ones say whether a stop stands and
//! whether a prompt before it is sent. A prompt
//! still kept in the folder of a session that the part let go is said and removed. A prompt that the
//! session took before the kill, as its stream says, is not said as not sent. A prompt that
//! reached its session before the kill is not given to the harness twice: its keeper writes each id
//! of a prompt once and refuses the line of an id that it wrote ([`super::keeper`]). The id is what
//! makes a prompt one: the same words sent again under another id are another prompt. The keeper of an
//! earlier build, whose session runs on across an update, does not refuse it: such a session may
//! take the prompt a second time, where the daemon was killed between the send and the removal of
//! the file. A stop of a session that its keeper ended
//! already ends nothing more. An interrupt is never done after a restart, since a late one would cut a
//! later turn: its event alone is kept, for the next start to tell of ([`INTERRUPTS`]). What is kept survives the kill of the daemon's process, which
//! leaves what the process wrote to the system; a loss of the system's power before the system
//! wrote it out is not held.
//!
//! On a full disk neither can be kept nor recorded, so both are refused, and a stop is not done
//! unrecorded. The session is then ended by hand, by the end of its keeper's process, whose id
//! [`REACH`] holds, and the next start of the part ends what is left of its tree.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SendError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, TryLockError};
use std::thread::{JoinHandle, ThreadId};

use serde::{Deserialize, Serialize};

use hive_adapter::{
    Capability, CarryOver, Control, ControlError, Cx, Declaration, EndedTurn, HarnessVersion,
    IdScope, Known, Launch, Observed, Reach, Sink, Standing, Steer, Tested, Tree,
};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_claude::launch::control::{
    AsksAQuestion, Came, ClaudeControl, Definitions, HoldsASecret, Judged, Observing, Raised,
    Seams, ShownAnother, Unheard, account, id_of,
};
use hive_claude::launch::rest::Busy;
use hive_claude::launch::rules::Hook;
use hive_claude::launch::spawn::{Held, Spawn, Untold, WrittenBefore};
use hive_claude::launch::stream;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy};
use hive_core::event::session::{CarryHow, Ended, Resumed};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source, run};
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_core::placement::AccountRef;
use hive_core::spine::{EndCause, RunOutcome};
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, Position, Projection as _, Scope, StoreError, Stored};
use hive_store::projections::tree::last::Mark;

use super::acts::{Acting, NotLet, by_steer};
use super::claim;
use super::commands::own::{Assured, Before, Stood};
use super::commands::{Commands, LaunchSeams, Recorded, text_of};
use super::ending::{Own, Processes};
#[cfg(target_os = "linux")]
use super::keeper::boot;
use super::keeper::{
    ARRIVED, ERRORS, REACH, Record, STREAM, TREE, arrived, once, start_of, the_prompt,
};
use super::keys::Signs;
use super::seeking::{HandedOver, Seeker};
use super::spawn::{AGAIN_MOST, AGAIN_PACE, Ends, Given as Gave, KeeperSpawn, Keeps, was_prompted};
use super::unstarted::{Ended as EndedUnstarted, Unstarted, at_work_in, waits_in, works};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::inbox::unbriefed::{AGAIN, NotBriefed};
use crate::daemon::inbox::uninterrupted::{Became, NotInterrupted};
use crate::daemon::inbox::unstopped::{Harness, NotStopped};
use crate::daemon::parts::{Part, With};
use crate::daemon::served::Write;
use crate::sanitizer::HomeSanitizer;

/// The word of the program's mode `keep`, in which it runs the keeper of one session
/// ([`super::keeper::run`]).
pub const KEEP: &str = "keep";

/// The file in a session's folder in which the part keeps what it holds of the session ([`Kept`]).
pub const KEPT: &str = "launched.json";

/// The folder of the home that holds the launched sessions' own folders.
pub const SESSIONS: &str = "sessions";

/// The folder in a session's folder that holds each prompt and stop of the session from before its
/// record is written until the part did it ([`Pending`]): one file each, named by its place in the
/// order of the session's commands and its event.
pub const PENDING: &str = "pending";

/// The folder in a session's folder that holds the event of each interrupt of the session from before its record is
/// written until it arrived, the person was told of it, or it is over: one file each, named by that event. It is not
/// kept to be done, since a late interrupt would cut a later turn, but so that the next start tells the person of one
/// that the end of the daemon cut.
pub const INTERRUPTS: &str = "interrupts";

/// The folder of the home that holds what is kept of each launch from before its record is written
/// until the launch began or was said as not begun ([`Launching`]): one file each, named by the
/// launch's event. The session's own folder cannot hold it, since a launch into a folder that is
/// there already is refused.
pub const LAUNCHING: &str = "launching";

/// How the name of a file ends that a write of a command left before the file had its place
/// (`home::write_own_file`).
const CUT: &str = ".json.new";

/// A command of a session that the part is to do, kept in [`PENDING`] from before its record is
/// written until the part did it, so that a daemon killed between the two leaves it to its next
/// start.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case", deny_unknown_fields)]
pub enum Pending {
    /// A prompt: its text and the id that Hive gave it.
    Prompt {
        /// The event that records it.
        event: EventId,
        /// The text.
        text: String,
        /// The id of the prompt.
        prompt: ExternalId,
        /// Whether a person asked for it: no other prompt takes a stop away.
        person: bool,
    },
    /// A stop.
    Stop {
        /// The event that records it.
        event: EventId,
    },
    /// A stop that the next prompt of the person took back, until that prompt is over. Nothing does it. Where steer off
    /// keeps the prompt from the session, it is a stop again. However else the prompt ends, the file goes, and before
    /// that of the prompt, so that none stays without its prompt. An older build, which does not read it, lets the prompt
    /// alone go. So it names its prompt and counts beside that one alone: a later prompt gives no stop back that it did
    /// not take back.
    TakenBack {
        /// The event that records the stop.
        event: EventId,
        /// The event that records the prompt. `None` in a file of the build that did not name it, which counts for nothing.
        #[serde(default)]
        by: Option<EventId>,
    },
    /// No command any more: the stop of a rotation that was given up, in the place of that stop.
    GivenUp {
        /// The event that recorded it.
        event: EventId,
        /// When it was given up.
        at: Timestamp,
        /// Whether the hub was told of it.
        told: bool,
    },
}

impl Pending {
    /// The event that records the command.
    pub fn event(&self) -> EventId {
        match self {
            Self::Prompt { event, .. }
            | Self::Stop { event }
            | Self::TakenBack { event, .. }
            | Self::GivenUp { event, .. } => *event,
        }
    }
}

/// A launch, kept in [`LAUNCHING`] from before its record is written until it began, so that the
/// next start of the part says of a launch that was recorded and never began that it did not. It
/// holds nothing of what the session was to do.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launching {
    /// The event that records it.
    pub event: EventId,
    /// The id of the event that says that it did not begin, made with the launch, so that a daemon
    /// killed as it says so says it once.
    pub end: EventId,
    /// The id of the event that ends the run that the launch opened, where it did not begin, and `None`
    /// where it joined a run.
    #[serde(default)]
    pub run_end: Option<EventId>,
    /// The node of the session.
    pub node: NodeId,
    /// Hive's id of the session.
    pub session: SessionId,
    /// The run of the session.
    pub run: RunId,
    /// The agent of the session.
    pub agent: AgentId,
    /// The id that the harness was to be given, which names the session's folder.
    pub harness_id: Option<ExternalId>,
}

/// The first pause, in milliseconds by the daemon's clock, before the part asks again to take up a
/// session whose keeper did not answer. Each pause after it is twice as long, up to
/// [`AGAIN_LONGEST`].
pub const AGAIN_FIRST: u64 = 1_000;

/// The longest pause, in milliseconds by the daemon's clock, before the part asks again to take up
/// a session whose keeper did not answer.
pub const AGAIN_LONGEST: u64 = 60_000;

/// How long, in milliseconds by the daemon's clock, the part tries a command of a session whose
/// keeper does not answer: ten minutes. A stop is tried on for as long as the harness may run. For as long after a rotation
/// was given up, an end of its session is the one that it had asked for.
pub const ACT_MOST: u64 = 600_000;

/// How often a launch looks whether the session before it left its folder, where a stop is tried for `act_most`
/// milliseconds: for twice as long, with [`AGAIN_FIRST`] between two looks once the first few are over.
const fn looks_most(act_most: u64) -> u64 {
    2 * (act_most / AGAIN_FIRST) + 8
}

/// The first pause, in milliseconds by the daemon's clock, before the part looks again whether the
/// stream of a session that it stopped was given to its end. Each pause after it is twice as long,
/// up to [`AGAIN_FIRST`].
const LOOK_FIRST: u64 = 20;

/// How often the part looks whether the follower of a session whose launch failed was told of the end of its harness,
/// with [`LOOK_FIRST`] between two of these looks: about ten seconds. The keeper tells it at once, and a machine at its
/// limit takes a while to pass it on. Only the thread of that session waits.
const TELLS_MOST: u32 = 500;

/// How often the follower of a stream looks at what is kept of a limit that does not read, as while
/// another program holds the file, before it goes on without it. A session of which that happened is
/// looked at once for each line after it, until a look reads again.
const LOOKS_MOST: u32 = 5;

/// The first pause, in milliseconds by the daemon's clock, between two of these looks. Each pause
/// after it is twice as long.
const LOOKS_FIRST: u64 = 50;

/// How many events of a session one read of the log takes, where the part looks for the last turn or for the
/// requests of a permission.
pub(super) const EVENTS_PAGE: NonZeroUsize = NonZeroUsize::new(1_000).expect("not zero");

/// How long, in milliseconds by the daemon's clock, a request for a permission waits for the daemon to
/// hold its call before it is raised without it: half a minute, in which a start
/// of the daemon takes what waited in the spool.
const UNHEARD_MOST: u64 = 30_000;

/// The longest pause, in milliseconds by the daemon's clock, before the part asks again for the end
/// of the tree of a session whose keeper is gone, where a process of the tree may run that the part
/// could not end: an hour, since what holds the harness's id then, often a process of another user
/// of which Windows does not tell, may hold it for as long as it runs.
pub const AGAIN_TREE_LONGEST: u64 = 3_600_000;

/// What the part keeps of a session that it launched, in the session's folder, so that the part
/// that starts next holds it again: Hive's ids of the session, its run and its agent, and the
/// reach that the control gave, which no event holds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Hive's id of the session.
    pub session: SessionId,
    /// The run of the session.
    pub run: RunId,
    /// The agent of the session.
    pub agent: AgentId,
    /// The reach that the control gave for the session.
    pub reach: String,
}

/// The file in a session's folder in which the part keeps what it needs for the limits that the
/// session's stream tells ([`Limits`]).
pub const LIMITS: &str = "limits.json";

/// The file in a session's folder which says that the session has spent what its budget left it when it was
/// launched ([`hive_adapter::Launch::cap`]), as its stream said once.
pub const SPENT: &str = "spent";

/// What the part keeps for the limits in the stream of a session. A session that an earlier build
/// launched has none, and its limits are of no known account.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    /// The account under which Hive placed the session, where the placement names one.
    account: Option<AccountRef>,
    /// The place in the stream before which each limit was taken. It is kept once the intake took
    /// what the line of a limit says, so that a line which it refuses is given again: a daemon
    /// killed in between gives that one reading a second time, with the time at which it came.
    taken: u64,
}

impl Limits {
    /// What is kept in `folder`: nothing yet where the file is not there.
    fn of(folder: &Path) -> io::Result<Self> {
        match fs::read(folder.join(LIMITS)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
                // The words name no part of the file.
                io::Error::other(format!("{LIMITS} does not read"))
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// Keeps it in `folder`, as [`keep`] keeps a session.
    fn keep(&self, folder: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        crate::daemon::home::write_own_file(folder, LIMITS, &bytes).map(|_| ())
    }
}

/// The program that runs a keeper, with the words before which it runs one and the variables it
/// starts with besides the daemon's own.
#[derive(Clone, Debug)]
pub struct Keeper {
    /// The program.
    pub program: PathBuf,
    /// The words before which it runs a keeper.
    pub words: Vec<OsString>,
    /// The variables that it starts with besides the daemon's own.
    pub vars: Vec<(OsString, OsString)>,
    /// How long, in milliseconds by the daemon's clock, a follower asks again a keeper that closes
    /// its asks unanswered: [`AGAIN_MOST`] unless a test makes it shorter.
    pub again_most: u64,
    /// How long, in milliseconds by the daemon's clock, the part tries a command of a session whose
    /// keeper does not answer: [`ACT_MOST`] unless a test makes it shorter.
    pub act_most: u64,
}

impl Keeper {
    /// This program in its mode [`KEEP`]: the keeper of the daemon.
    ///
    /// # Errors
    ///
    /// Where the system does not say where this program is.
    pub fn this_program() -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            words: vec![KEEP.into()],
            vars: Vec::new(),
            again_most: AGAIN_MOST,
            act_most: ACT_MOST,
        })
    }
}

/// Where what the control made of a launched session's lines goes: the daemon's intake, which
/// takes each observation once its batch is kept.
pub trait Intake: Send + Sync {
    /// Takes what the control made of one line of the session `session`, in the order of its
    /// lines, and returns once it is kept.
    ///
    /// # Errors
    ///
    /// Why it is not kept. The part gives it again.
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()>;
}

/// What the part is given besides what the daemon gives every part ([`With`]): the keeper, the
/// declaration of the adapter, the context of observation, the intake, the source of randomness of
/// made ids, and the seams of a launch.
pub struct Given {
    /// The program that runs a keeper.
    pub keeper: Keeper,
    /// The declaration of the adapter of Claude Code, with what a launched session takes among its
    /// capabilities ([`hive_claude::steer::capabilities`]), which the declaration of the adapter
    /// that only observes does not name: the control refuses each steer that it does not find here,
    /// after its command was recorded.
    pub declaration: Declaration,
    /// The context in which the lines of the sessions are observed.
    pub observing: Arc<dyn Observing>,
    /// Where what the control made of the lines goes.
    pub intake: Arc<dyn Intake>,
    /// The source of randomness of the ids that the part makes.
    pub entropy: Arc<dyn Entropy>,
    /// The seams of a launch, each given by the block that owns its truth.
    pub seams: LaunchSeams,
}

/// What the daemon lets the part give to a session now. The part asks it on the thread of the session,
/// before each try and with no lock held, so it may wait for the writer of the store.
pub trait Lets: Send + Sync {
    /// Whether the answer that the event `record` records may go into its session now. `None` where the
    /// daemon cannot tell.
    fn answer(&self, record: EventId) -> Option<bool>;

    /// Whether a command that starts a session or gives something to one may go now, as a launch or a prompt.
    fn command(&self) -> bool;

    /// What is held over one act toward the session `session`, and `None` where nothing may go to a session now. It is
    /// asked right before the act, with no lock held, and let go right after it (`acts.rs`). One that holds nothing
    /// lets each act go that [`Self::command`] or [`Self::answer`] let go before.
    fn acts(&self, session: SessionId) -> Option<Acting> {
        let _ = session;
        Some(Acting::with(()))
    }

    /// Where the session `session` stood when its last process went, where it is proven that none runs it. It looks at
    /// the disk. `is_closed_there` is the word of the person that they closed it on another system, which stands
    /// against a record of that system alone.
    ///
    /// # Errors
    ///
    /// Why Hive cannot go on with it, in words for the person. So answers a daemon that has nobody who proves it.
    fn stood(&self, session: SessionId, word: &Assured) -> Result<Stood, Problem> {
        let _ = (session, word);
        Err(unproven())
    }

    /// Whether nothing happened to the session `session` since `left` was seen, at which Hive goes on with it. It is
    /// asked right before the process starts, since the person can take the session up in a terminal once the command
    /// was let through.
    ///
    /// # Errors
    ///
    /// What happened, in words.
    fn stands_still(&self, session: SessionId, left: &Before) -> Result<(), String> {
        let _ = (session, left);
        Err(NOBODY_PROVES.into())
    }
}

/// Nobody can say whether another process runs a session.
const NOBODY_PROVES: &str = "Hive cannot tell here whether another process runs this session.";

/// The refusal of a command for it.
fn unproven() -> Problem {
    Problem::new(ErrorCode::CommandRefused, NOBODY_PROVES)
}

/// The part `launched`.
pub struct Launched {
    shared: Arc<Shared>,
}

/// What the part and its commands share.
pub(super) struct Shared {
    pub(super) given: Given,
    pub(super) running: Mutex<Option<Running>>,
    /// Whether the part may hold a session, read without the lock of `running` ([`Sessions`]).
    any: Arc<AtomicBool>,
    /// The sessions of which a reading of the stream left a line that the intake did not keep, and
    /// no reading since gave each line: none of them is let go.
    short: Mutex<BTreeSet<SessionId>>,
    /// Held while the place of the limits of a session is read and kept anew ([`Limits`]), since
    /// two readings of one stream may go on at once.
    limits: Mutex<()>,
    /// The line of a limit that each thread gives to its sink now, which keeps its place once the
    /// intake took it.
    places: Mutex<HashMap<ThreadId, Place>>,
    /// The sessions of which what is kept of their limits did not read at the last look.
    unread: Mutex<BTreeMap<SessionId, Unread>>,
    /// The threads of the part that read a stream themselves now ([`reattached`]), each with why
    /// its reading gives nothing more, where a look did not read.
    readings: Mutex<HashMap<ThreadId, Option<String>>>,
    /// The interrupts that an earlier daemon left, until the person was told of them or a later interrupt of the
    /// session was tried ([`Cut`]).
    cut: Mutex<LeftInterrupts>,
    /// The requests that closed before the control told anybody of them, by their sessions, each with
    /// whether it named its call, until the listener looked into the log for them ([`Listener`]).
    unasked: Mutex<BTreeMap<SessionId, Vec<(String, bool)>>>,
    /// What each session that runs was handed of the vault and of `sanitizer.toml` ([`Seeker`]).
    pub(super) handed_over: Mutex<HandedOver>,
    /// Who says what may go into a session still ([`Launched::asks`]). Where nobody was named, everything
    /// may.
    lets: OnceLock<Arc<dyn Lets>>,
    /// How far each launch under way is ([`Launched::beginning`]).
    beginning: Mutex<BTreeMap<SessionId, Begins>>,
    /// The session of each launch under way, by its agent: from before its record is written until it is done or the log
    /// holds that it did not begin. Of one that an earlier daemon left, from the start of the part on.
    launches: Mutex<BTreeMap<AgentId, SessionId>>,
    /// The starts of an earlier daemon that the system did not let this one call off yet, by their sessions: a keeper of each
    /// may come still ([`Shared::calls_off`]).
    uncalled: Mutex<BTreeMap<SessionId, EventId>>,
    /// The sessions of which nobody settled yet whether their process has its first words, since an earlier daemon ended as
    /// it started that ([`Worker::cut`]).
    unsettled: Mutex<BTreeSet<SessionId>>,
}

impl Shared {
    /// The sessions whose first words may have gone with an earlier daemon. None takes a prompt until that is settled: it
    /// would go in ahead of them, or in their place, and nobody would know that they went nowhere.
    pub(super) fn unsettled(&self) -> std::sync::MutexGuard<'_, BTreeSet<SessionId>> {
        self.unsettled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Calls the start off that an earlier daemon left of the session `session` in `folder`, where the system refused that as
    /// the part started ([`not_begun_in`]). Each who judges the session by its folder asks this first.
    ///
    /// # Errors
    ///
    /// Why a keeper of it may come still.
    fn calls_off(&self, session: SessionId, folder: &Path) -> io::Result<()> {
        let mut uncalled = self.uncalled.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(start) = uncalled.get(&session) {
            // One whose reach stands came.
            if absent(&folder.join(REACH)) {
                claim::calls_off(folder, *start)?;
            }
            uncalled.remove(&session);
        }
        Ok(())
    }

    /// Whether a keeper may come still to the session `session` in `folder`: one that is on its way, or one that could not be
    /// called off.
    pub(super) fn may_come(&self, session: SessionId, folder: &Path) -> bool {
        self.calls_off(session, folder).is_err() || claim::is_on_its_way(folder)
    }

    /// How far each launch under way is.
    pub(super) fn beginning(&self) -> std::sync::MutexGuard<'_, BTreeMap<SessionId, Begins>> {
        self.beginning
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The session of the launch under way of each agent that has one.
    fn launches(&self) -> std::sync::MutexGuard<'_, BTreeMap<AgentId, SessionId>> {
        self.launches.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session of the launch under way of `agent`, where there is one. It is no question to the folder of the
    /// launches: what lies there may be left over, and may not read.
    pub(super) fn launch_of(&self, agent: AgentId) -> Option<SessionId> {
        self.launches().get(&agent).copied()
    }

    /// The launch of `session` for `agent` is under way, which is known before its record is written: so the log holds no
    /// launch of which that is not known.
    pub(super) fn begins(&self, session: SessionId, agent: AgentId) {
        self.beginning().insert(session, Begins::NotYet);
        self.launches().insert(agent, session);
    }

    /// The launch of `session` is under way no more.
    pub(super) fn is_settled(&self, session: SessionId) {
        self.beginning().remove(&session);
        self.launches().retain(|_, of| *of != session);
    }

    /// The interrupts that an earlier daemon left.
    fn cut(&self) -> std::sync::MutexGuard<'_, LeftInterrupts> {
        self.cut.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes room for another process on the session `session`, whose folder is `folder`: lets go of the session
    /// where the part holds it still though nothing of it runs, as one that ended by itself, and takes out of the
    /// folder what its last process left there. A keeper writes on behind the stream that it finds, and its follower
    /// would give every line once more. The log holds what those lines said, and the end of that process.
    ///
    /// **No process starts on a session while anything that the part does for the last one is under way**: an end that is
    /// not in the log yet, a follower of its stream, a command that is kept and not done. It is the only place that
    /// makes room, and it is asked in the job that records the next process, so nothing comes between. Each such act asks
    /// for itself as well whether the process is still its own ([`Sessions::still`]).
    ///
    /// # Errors
    ///
    /// The words for the person where a process of Hive runs on the session, and where something of one may be left.
    pub(super) fn makes_room(&self, session: SessionId, folder: &Path) -> Result<(), &'static str> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(running) = running.as_mut() else {
            return Err(NOT_FINISHED);
        };
        if self.calls_off(session, folder).is_err() {
            return Err(COMES);
        }
        match claim::comes(folder) {
            Ok(false) => {}
            Ok(true) => return Err(COMES),
            Err((path, why)) => return Err(running.refused(session, &path, &why.to_string())),
        }
        if running.held.get(&session).is_some() {
            if !is_over(folder) {
                return Err(RUNS);
            }
            // Each line of its stream is taken first.
            let is_read = (folder.to_str()).and_then(|process| running.spawn.given(process));
            let short = self.short.lock().unwrap_or_else(PoisonError::into_inner);
            if is_read != Some(Gave::Whole) || short.contains(&session) {
                return Err(NOT_FINISHED);
            }
        } else if let Err(why) = kept_at(folder) {
            return Err(running.refused(session, &folder.join(KEPT), &why));
        } else if [KEPT, REACH, TREE]
            .iter()
            .any(|name| !absent(&folder.join(name)))
        {
            return Err(NOT_FINISHED);
        }
        if (running.unwritten.get(&session)).is_some_and(|told| Arc::strong_count(told) > 1) {
            return Err(NOT_FINISHED);
        }
        // A follower of its stream that is left tells of the end by the folder, whoever is in that by then.
        if (folder.to_str()).is_some_and(|process| running.spawn.is_followed(process)) {
            return Err(NOT_FINISHED);
        }
        // The thread of the session sees the end of a stop a moment after the session is let go, and until then it would
        // take what comes behind that stop for stopped with it. A next start would stop the new process with it, and hand it
        // a prompt that was meant for the last one.
        match undone(folder) {
            Undone::Nothing => {}
            Undone::Waits => return Err(NOT_FINISHED),
            Undone::Refused(path, why) => {
                return Err(running.refused(session, &path, &why.to_string()));
            }
        }
        // What an earlier daemon left of interrupts is told of the process that it was meant for, or of none. Not waited
        // for: the thread that tells it holds them until the writer did its job, and this is one of the writer.
        match self.cut.try_lock() {
            Ok(mut cut) => drop(cut.remove(&session)),
            Err(TryLockError::Poisoned(cut)) => drop(cut.into_inner().remove(&session)),
            Err(TryLockError::WouldBlock) => return Err(NOT_FINISHED),
        }
        for name in [STREAM, ARRIVED, ERRORS] {
            let gone = fs::remove_file(folder.join(name));
            if gone.is_err_and(|error| error.kind() != io::ErrorKind::NotFound) {
                return Err(NOT_FINISHED);
            }
        }
        forget(folder);
        running.held.remove(session);
        running.unwritten.remove(&session);
        // What the follower of that process was given says nothing of the next one.
        if let Some(process) = folder.to_str() {
            running.spawn.forgets(process);
        }
        let unread = self.unread.lock();
        (unread.unwrap_or_else(PoisonError::into_inner)).remove(&session);
        let unasked = self.unasked.lock();
        (unasked.unwrap_or_else(PoisonError::into_inner)).remove(&session);
        Ok(())
    }

    /// Whether the part holds another session of `agent` than `session` of which a process may run.
    pub(super) fn holds_another(&self, agent: AgentId, session: SessionId) -> bool {
        let running = self.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let mut held = running.iter().flat_map(|running| running.held.values());
        held.any(|held| {
            held.kept.agent == agent && held.kept.session != session && !is_over(&held.folder)
        })
    }

    /// The folder of each session that the part holds and whose keeper told where it is reached.
    pub(super) fn running_folders(&self) -> BTreeMap<SessionId, PathBuf> {
        let folders: BTreeMap<_, _> = {
            let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            let held = running.iter().flat_map(|running| running.held.iter());
            held.map(|(session, holding)| (*session, holding.folder.clone()))
                .collect()
        };
        // The disk is asked outside the lock, for which each command waits.
        (folders.into_iter())
            .filter(|(_, folder)| !absent(&folder.join(REACH)))
            .collect()
    }

    /// Does `act` with the process of `of` as the part holds it now, and gives what comes of it ([`Sessions::still`]). Nothing
    /// is done with one that the part let go, and a part that shut holds none.
    ///
    /// # Errors
    ///
    /// [`Another`] where another process is in its place, with which nothing is done.
    fn still<T>(
        &self,
        of: &Holding,
        act: impl FnOnce(&mut Holding) -> T,
    ) -> Result<Option<T>, Another> {
        let running = self.running.lock();
        let mut running = running.unwrap_or_else(PoisonError::into_inner);
        let held = running.as_mut().map(|running| running.held.still(of));
        Ok(held.transpose()?.flatten().map(act))
    }

    /// The process of `of` as the part holds it now, where it does ([`Shared::still`]).
    fn held_still(&self, of: &Holding) -> Option<Holding> {
        self.still(of, |held| held.clone()).ok().flatten()
    }

    /// Ends what the keeper of the process of `of` left of its tree, as that one is held now ([`end_left_tree`]). `None`, with
    /// nothing ended, where the part holds it no more.
    fn ends_left_tree(&self, of: &Holding, clock: &dyn Clock) -> Option<Left> {
        let held = self.held_still(of)?;
        Some(end_left_tree(&held.folder, held.harness, clock))
    }

    /// Takes the files `names` out of the folder of the process of `of`, where the part holds that one still.
    fn takes_away(&self, of: &Holding, names: &[&str]) {
        let _ = self.still(of, |held| {
            for name in names {
                let _ = fs::remove_file(held.folder.join(name));
            }
        });
    }

    /// The id of Hive of the session that the harness names `harness_id` on `node`.
    fn session_of(&self, harness_id: &ExternalId, node: NodeId) -> SessionId {
        let declaration = &self.given.declaration;
        let scope = match declaration.session_ids {
            IdScope::Node => Some(node),
            IdScope::Everywhere => None,
        };
        SessionId::derived(&declaration.harness, scope, harness_id)
    }

    /// What the daemon says to [`Lets::answer`], and yes where nobody was named who says it.
    fn lets_answer(&self, record: EventId) -> Option<bool> {
        (self.lets.get()).map_or(Some(true), |lets| lets.answer(record))
    }

    /// What the daemon says to [`Lets::command`], and yes where nobody was named who says it.
    fn lets_command(&self) -> bool {
        self.lets.get().is_none_or(|lets| lets.command())
    }

    /// What the daemon says to [`Lets::stands_still`], and no where nobody was named who says it.
    fn stands_still(&self, session: SessionId, left: &Before) -> Result<(), String> {
        let lets = self.lets.get().ok_or(NOBODY_PROVES)?;
        lets.stands_still(session, left)
    }
}

/// Whether the control read the stream of the session `holding` to its end, as it is now, and `None` where it reads that
/// stream no more.
fn read_to_its_end(spawn: &KeeperSpawn, holding: &Holding) -> Option<bool> {
    let held: Held = serde_json::from_str(&holding.kept.reach).ok()?;
    match spawn.given(&held.process) {
        Some(Gave::Whole) => Some(true),
        // The end is asked for at each look: what the session wrote while an answer waited may close its request too.
        Some(Gave::Following) => Some(match fs::metadata(holding.folder.join(STREAM)) {
            Ok(stream) => spawn.read_to(&held.process) >= stream.len(),
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        }),
        Some(Gave::Broken) => None,
        // The part did not take the session up again yet.
        None => Some(false),
    }
}

/// The sessions that the part holds, by Hive's id, with a flag that says whether there is any. The flag
/// is set before the first is held and taken back after the last is gone, so one that reads it without
/// a lock may take a lock in vain and never misses a session.
pub(super) struct Sessions {
    held: BTreeMap<SessionId, Holding>,
    any: Arc<AtomicBool>,
}

impl Sessions {
    fn new(held: BTreeMap<SessionId, Holding>, any: Arc<AtomicBool>) -> Self {
        any.store(!held.is_empty(), Ordering::SeqCst);
        Self { held, any }
    }

    fn insert(&mut self, session: SessionId, holding: Holding) {
        self.any.store(true, Ordering::SeqCst);
        self.held.insert(session, holding);
    }

    fn remove(&mut self, session: SessionId) {
        self.held.remove(&session);
        self.any.store(!self.held.is_empty(), Ordering::SeqCst);
    }

    /// The process of `of` as the part holds it now, and `None` where it let go of it and holds none in its place.
    ///
    /// **Every act on a session asks this that comes after a wait, at another try or on a thread of its own**, with what it
    /// was begun for. Beside another process it does nothing: it writes no end, takes away no file and lets go of nothing.
    ///
    /// # Errors
    ///
    /// [`Another`] where another process is in its place.
    fn still(&mut self, of: &Holding) -> Result<Option<&mut Holding>, Another> {
        match self.held.get_mut(&of.kept.session) {
            Some(held) if held.process != of.process => Err(Another),
            held => Ok(held),
        }
    }

    /// Lets go of the process of `of`, with what the part keeps of it and what its keeper left ([`forget`]). False, with
    /// nothing done, where it is held no more.
    fn forgets(&mut self, of: &Holding) -> bool {
        let is_held = matches!(self.still(of), Ok(Some(_)));
        if is_held {
            forget(&of.folder);
            self.remove(of.kept.session);
        }
        is_held
    }

    pub(super) fn get_mut(&mut self, session: SessionId) -> Option<&mut Holding> {
        self.held.get_mut(&session)
    }
}

impl std::ops::Deref for Sessions {
    type Target = BTreeMap<SessionId, Holding>;

    fn deref(&self) -> &Self::Target {
        &self.held
    }
}

/// What came of the looks at what is kept of the limits of a session, where it does not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unread {
    /// A thread of the part looked once, and reads the stream again later.
    Once,
    /// Each look failed, and the lines go on without it.
    GivenUp,
}

/// The part while it runs.
pub(super) struct Running {
    /// The sessions that the part holds, by Hive's id.
    pub(super) held: Sessions,
    /// What was said of the files that keep the next process off a session, since the system does not give them
    /// ([`Running::refused`]).
    said_of_files: BTreeSet<String>,
    /// Where the commands hand what they ask of a session.
    acts: Sender<Word>,
    /// Where a stream says that a request waits of which nobody is told ([`Listener`]).
    unheard: Sender<()>,
    /// Where the followers tell of a session that ended, and the stop of the part ends the thread that writes
    /// their ends ([`Ender`]): the followers run on after it.
    finished: Sender<Option<Finished>>,
    /// What each end of a session that its follower told of holds until it is written ([`Finished`]), and each session
    /// that the start of the part takes up until that came to its end, which writes one too ([`Attacher`]). No other
    /// process starts on the session before ([`Shared::makes_room`]): the end would be taken for that of the new one.
    ///
    /// The log alone does not tell it. Where the person closed a terminal beside Hive's process, an end stands behind the
    /// record of Hive already, and it is none of that process.
    unwritten: BTreeMap<SessionId, Arc<()>>,
    /// Where the ends of the sessions that never started are told, and the stop of the part ends the thread that
    /// settles them ([`Unstarted`]).
    unstarted: Sender<Option<EndedUnstarted>>,
    /// Open while the part runs: the intake takes nothing once it is shut.
    open: Arc<AtomicBool>,
    /// The thread that gives the commands to the threads of their sessions, and what is dropped as
    /// it ends, once each of those has ended.
    worker: Option<(JoinHandle<()>, Receiver<()>)>,
    /// The grace of the stop, for which the stop waits for that thread at most.
    grace: std::time::Duration,
    /// Held while the part runs: the thread that takes up the kept sessions, the one that hands their keepers what
    /// they search by and the one that tells of the interrupts left end their pauses once these are dropped.
    _awake: [Sender<()>; 3],
    /// The daemon's log, in which the commands say what they do not tell the client.
    pub(super) diagnostics: Diagnostics,
    /// The folder in which each launch is kept until it began ([`LAUNCHING`]).
    pub(super) launching: PathBuf,
    /// Who reads the streams of the sessions, and who knows how far each was read ([`Rests`]).
    control: Arc<ClaudeControl>,
    /// The folder in which each session has its own ([`SESSIONS`]).
    pub(super) sessions: PathBuf,
    /// What starts and follows the keepers.
    spawn: Arc<KeeperSpawn>,
    clock: Arc<dyn Clock>,
}

impl Running {
    /// Whether the process of Hive in the session `session` is over, where the part holds the session ([`is_gone`]).
    pub(super) fn is_over(&self, session: &SessionId) -> bool {
        let reach = (self.held.get(session)).map(|holding| Reach::new(holding.kept.reach.clone()));
        reach.is_some_and(|reach| is_gone(&self.spawn, &reach))
    }
}

/// Which of the processes that the part holds or held one is. Each gets its own as the part begins to hold it: at a launch,
/// as Hive goes on with a session, and as the part starts over what an earlier daemon kept. None is given twice while the
/// daemon runs.
///
/// The id of a session names all of its processes, one after another, and they share its folder. So what the part does late,
/// which is after a wait, at another try or on a thread of its own, goes by this and not by the id
/// ([`Sessions::still`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Nth(u64);

impl Nth {
    /// The next one.
    fn next() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::SeqCst))
    }
}

/// Another process stands in the place of the one that is asked for ([`Sessions::still`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Another;

/// A session that the part holds.
#[derive(Clone, Debug)]
pub(super) struct Holding {
    /// Which process of the session it is that the part holds.
    process: Nth,
    /// What the part keeps of it.
    pub(super) kept: Kept,
    /// The session's own folder.
    pub(super) folder: PathBuf,
    /// The account of its limits ([`Limits`]).
    account: Option<AccountRef>,
    /// The token of the version that the session started with, where the declaration gives one.
    tested: Option<Tested>,
    /// Whether a stop ended it, and it is held only until its stream was taken to its end.
    pub(super) stopped: bool,
    /// Whether its keeper is asked to end it now ([`Worker::asks_for_the_end`]).
    ending: bool,
    /// The prompts that were recorded and that the thread of the session does not have yet, by their events.
    coming: BTreeSet<EventId>,
    /// The session of its agent that waits for it to leave its folder.
    pub(super) onward: Option<Onward>,
    /// The record of its tree ([`TREE`]) as the part read it once the launch was done, or as it started over the
    /// session, by which it knows the harness from then on ([`harness_of`]). `None` where there was none that reads.
    harness: Option<Record>,
}

impl Holding {
    /// Whether the session has spent what its budget left it ([`SPENT`]).
    pub(super) fn has_spent(&self) -> bool {
        !absent(&self.folder.join(SPENT))
    }

    /// Why it takes no prompt, where a stop ended it or is ending it: the prompt would be lost with it.
    pub(super) fn ends(&self) -> Option<String> {
        let session = self.kept.session;
        let words = match (self.stopped, self.ending) {
            (true, _) => {
                format!("The session {session} was stopped and has ended, so it takes no prompt.")
            }
            (_, true) => format!("The session {session} is being ended, so it takes no prompt."),
            _ => return None,
        };
        Some(match &self.onward {
            Some(onward) => format!(
                "{words} Its agent goes on in the session {}. Give the prompt to that one once it has begun.",
                onward.session
            ),
            None => words,
        })
    }

    /// A prompt is on its way to the thread of the session, under the event that records it.
    pub(super) fn comes(&mut self, prompt: EventId) {
        self.coming.insert(prompt);
    }

    /// Has the session that waits for this one not begin, where one does.
    pub(super) fn calls_off(&mut self, why: CalledOff) {
        if let Some(onward) = self.onward.take() {
            let _ = onward.off.set(why);
        }
    }
}

/// The session of an agent that waits for the one before it to leave its folder.
#[derive(Clone, Debug)]
pub(super) struct Onward {
    /// The session.
    pub(super) session: SessionId,
    /// Why it does not begin, once it is called off.
    pub(super) off: Arc<OnceLock<CalledOff>>,
}

/// Why a session that waits for the one before it does not begin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CalledOff {
    /// The person stopped the one before once more after the rotation, so the work of its agent ends with it.
    Stopped,
    /// The person stopped the session that waits.
    Itself,
    /// No session may begin now, so the one before was not ended ([`Worker::takes_back`]).
    TakenBack,
    /// A try to end the one before failed, and its harness runs or may run: the person was told so, and a next one that
    /// begins behind that would take them by surprise.
    RunsOn,
    /// The stop of the one before is left to the next start of the daemon.
    Left,
}

impl CalledOff {
    /// The same in words for the log of the daemon.
    const fn words(self) -> &'static str {
        match self {
            Self::Stopped => "the session before it was stopped after the rotation",
            Self::Itself => "it was stopped before it began",
            Self::TakenBack => "the rotation was taken back, and the session before it goes on",
            Self::RunsOn => "the session before it was not ended, and runs on or may",
            Self::Left => {
                "the stop of the session before it is left to the next start of the daemon"
            }
        }
    }
}

/// How far the launch of a session is whose record `session.launched` stands in the log and of which the part does
/// not know the harness yet ([`Launched::beginning`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Begins {
    /// No keeper was handed what it starts, or the one that was is gone with all that it started: no program of the
    /// session runs.
    NotYet,
    /// This keeper starts the harness, or started it and the launch is not done yet. What the harness starts stands
    /// below the keeper.
    Under {
        /// The id of its process.
        id: u32,
        /// The start of its process, as [`Record::start`] states that of the harness.
        start: u64,
    },
}

/// What a command asks of a session, done once its record is kept.
pub(super) struct Act {
    /// The event that records the command.
    pub(super) record: Recorded,
    /// What it asks.
    pub(super) what: What,
    /// Where it is kept until it is done, where it is kept ([`PENDING`]).
    pub(super) pending: Option<PathBuf>,
}

/// How a launch starts its session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum How {
    /// As a new one.
    Anew,
    /// In its place: a process of the harness goes on with the session that the launch names, which ran before and of
    /// which nothing runs any more. It keeps its ids, and the brief is the next prompt of it. Right before its
    /// process starts it has to stand as it was left.
    InItsPlace(Before),
    /// As the next one of an agent that is there, whose brief is a handoff or a pack.
    Next {
        /// Which of the two it is.
        how: CarryHow,
        /// The session that is stopped first, where one runs.
        after: Option<After>,
    },
}

impl How {
    /// The session that is stopped first.
    fn after(&self) -> Option<&After> {
        match self {
            Self::Next { after, .. } => after.as_ref(),
            Self::Anew | Self::InItsPlace(_) => None,
        }
    }
}

/// What a command asks.
pub(super) enum What {
    /// A launch of a session, which the part then holds.
    Launch(Box<Launch>, Kept, How),
    /// A prompt under its id, and whether a person asked for it.
    Prompt(SessionId, String, ExternalId, bool),
    /// An interrupt.
    Interrupt(SessionId),
    /// The person's answer to a permission that the session asked for.
    Answer(SessionId, Answer),
    /// A stop, after which the part holds the session no more.
    Stop(SessionId),
    /// No command: a launch that was recorded and did not begin, which the part records as the end
    /// of the session, and as the end of the run that the launch opened and that no other launch joined.
    NotBegun(SessionId),
    /// No command: a launch that the end of the daemon cut once its keeper had started. Where the session never had its
    /// brief, the part ends it, and it did not begin.
    Cut(SessionId),
    /// No command: a rotation that was given up, of which the hub is still to be told ([`Pending::GivenUp`]).
    GivenUp(SessionId),
    /// No command: this process of a session ended by a rotation that was given up, so the part holds it no more, as after a
    /// stop.
    EndedLate(Box<Holding>),
}

/// The session that a launch takes over from, which has to leave its folder first.
#[derive(Clone, Debug)]
pub(super) struct After {
    /// The session.
    pub(super) session: SessionId,
    /// Where its stop is kept ([`PENDING`]).
    pub(super) stop: PathBuf,
    /// Why the launch is called off, once it is ([`Holding::onward`]).
    pub(super) off: Arc<OnceLock<CalledOff>>,
}

/// Two are the same where they wait for the same stop.
impl PartialEq for After {
    fn eq(&self, other: &Self) -> bool {
        (self.session, &self.stop) == (other.session, &other.stop)
    }
}

impl Eq for After {}

/// Whether the session before a launch left its folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Preceding {
    /// The part holds it no more.
    Gone,
    /// Its stop is not done yet.
    NotYet,
    /// Its stop was taken away, so it goes on.
    Stays,
    /// Whatever becomes of it, the launch does not begin.
    Off(CalledOff),
}

impl Preceding {
    /// What became of it, where the part `holds` it or does not, the launch is called `off` or is not, and its stop is
    /// kept or is not. A part that shut holds nothing and says nothing (`None`): the harness may run on then.
    const fn of(holds: Option<bool>, off: Option<CalledOff>, stop_is_kept: bool) -> Self {
        match (holds, off) {
            (None, _) => Self::NotYet,
            (_, Some(why)) => Self::Off(why),
            (Some(false), None) => Self::Gone,
            (Some(true), None) if stop_is_kept => Self::NotYet,
            (Some(true), None) => Self::Stays,
        }
    }
}

impl What {
    /// The session that it is asked of.
    fn session(&self) -> SessionId {
        match self {
            Self::Launch(_, kept, _) => kept.session,
            Self::EndedLate(of) => of.kept.session,
            Self::Prompt(session, ..)
            | Self::Interrupt(session)
            | Self::Answer(session, ..)
            | Self::NotBegun(session)
            | Self::Cut(session)
            | Self::GivenUp(session)
            | Self::Stop(session) => *session,
        }
    }
}

impl Act {
    /// What is still to do of an act that is not done, since a stop goes ahead of it: the ends of a launch that
    /// never begins, or never began. The act itself, as the error, where nothing is.
    fn left(self) -> Result<Self, Box<Self>> {
        match self.what {
            What::Launch(_, Kept { session, .. }, _) => Ok(Self {
                what: What::NotBegun(session),
                ..self
            }),
            What::NotBegun(_) | What::Cut(_) => Ok(self),
            _ => Err(Box::new(self)),
        }
    }
}

/// The person's answers to the permissions that the sessions of the part ask for: a handle for
/// another part of the daemon, which works for as long as the part runs, and finds the sessions
/// that the part holds again after it started again.
#[derive(Clone)]
pub struct Answers {
    shared: Arc<Shared>,
}

/// The versions of the harness with which the sessions of the part were launched, the trees in which they stand and
/// which harness of them runs: a handle for another part of the daemon, as [`Answers`] is. By it a hook that states a
/// version is told from one that only says so, and its events carry the run and the agent of the launch, as those of
/// the stream do.
#[derive(Clone)]
pub struct Versions {
    shared: Arc<Shared>,
}

impl Versions {
    /// Whether the part may hold a session, read without a lock: false only where it holds none. It is
    /// true from before the keeper of a session starts, so no hook of a launched session comes before it.
    pub fn any(&self) -> bool {
        self.shared.any.load(Ordering::SeqCst)
    }

    /// The version with which the part launched the session that the harness `harness` names
    /// `session`, while it holds that session, from before its first line to the end of its stream.
    /// `None` for every other session, and where the part does not run. It answers from memory.
    pub fn of(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        if !self.any() || harness != self.shared.given.declaration.harness.as_str() {
            return None;
        }
        let (holding, ..) = named(&self.shared, session)?;
        let held: Held = serde_json::from_str(&holding.kept.reach).ok()?;
        HarnessVersion::from_reported(&held.version).ok()
    }

    /// The run, the agent and the session of the session that the harness `harness` names
    /// `session`, for as long as [`Versions::of`] gives its version.
    pub fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        if !self.any() || harness != self.shared.given.declaration.harness.as_str() {
            return None;
        }
        let (holding, ..) = named(&self.shared, session)?;
        let kept = &holding.kept;
        Some(Tree::new(kept.run, kept.agent, kept.session))
    }

    /// Those of `sessions` that the part holds and whose harness runs, each with the process that it is, by what the
    /// system says now ([`harness_of`]).
    ///
    /// It is for an end in the log of which nobody knows whose it is. The person may open a session that Hive runs in
    /// a terminal beside it, and the hook that tells the end of that terminal names no process. So a harness is named
    /// here only where nothing that the part knows says that it ends: no stop is kept for it, and its stream is still
    /// followed. Of one whose keeper said that it ended the system says so too. A harness that is about to end by
    /// itself runs on for some seconds after its own hook told the end, and is named for as long: whoever asks looks
    /// once more, later, and holds the two processes against each other.
    ///
    /// It asks the system and the disk with no lock held.
    pub fn runs(&self, sessions: &BTreeSet<SessionId>) -> BTreeMap<SessionId, Record> {
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let Some(spawn) = running.as_ref().map(|running| Arc::clone(&running.spawn)) else {
            return BTreeMap::new();
        };
        drop(running);
        let runs = |session: &SessionId| {
            let holding = holding(&self.shared, *session)?;
            let held = serde_json::from_str::<Held>(&holding.kept.reach).ok()?;
            let follows = spawn.given(&held.process) == Some(Gave::Following);
            let is_stopped = holding.stopped || stop_meant(&holding.folder).is_some();
            let record = holding.harness.filter(|_| follows && !is_stopped)?;
            (harness_of(&holding) == Found::Runs(record.harness)).then_some((*session, record))
        };
        sessions.iter().filter_map(runs).collect()
    }
}

/// Whether a session of the part rests, as its harness says it: a handle for another part of the daemon, as
/// [`Answers`] is.
#[derive(Clone)]
pub struct Rests {
    pub(super) shared: Arc<Shared>,
}

impl Rests {
    /// Why nobody can say that the session `session` rests, or `None` where the last line of its stream leaves it at
    /// rest ([`hive_claude::launch::rest`]): no turn of it runs, no hook, and nothing in its background, and where Hive
    /// keeps no prompt that it is still to be given ([`PENDING`]). The end of the stream is asked for at each look, so
    /// every line that its keeper wrote down by then counts. One whose process ended is at rest no more, but
    /// [`Busy::Unheld`]: another process may have gone on with it. That is known once its keeper told the end, up to
    /// [`OUTPUT_WAIT`](super::keeper::OUTPUT_WAIT) later where something outside of its tree holds its output. One with a
    /// stop that is not done yet is [`Busy::Stopped`], whatever its keeper answers meanwhile: who stopped it wants nothing
    /// to go on in its place. So is one whose rotation was given up, for as long as that may still end it ([`ACT_MOST`]).
    ///
    /// **It is the answer of one moment**, and nothing holds the session where it was. Whoever ends the process by it
    /// first holds back what Hive itself would give the session, asks again right before the end, and gives back what
    /// waited meanwhile. Nobody is told that a session came to rest, and [`Busy::Woken`] is over by the clock alone, so
    /// whoever waits for the rest asks again by itself. It is the word of the process that the part started alone, and
    /// says nothing of another that went on with the same session. A prompt that waits for its time, as a wakeup, is in
    /// the event of the end of the turn ([`GoesOn`](hive_core::event::turn::GoesOn)).
    pub fn busy(&self, session: SessionId) -> Option<Busy> {
        self.shared.busy(session)
    }
}

impl Shared {
    /// What [`Rests::busy`] says. A job of the writer asks it too: it waits for no process and for nothing that waits for
    /// the writer.
    pub(super) fn busy(&self, session: SessionId) -> Option<Busy> {
        let (holding, control, spawn, clock) = {
            let running = self.running.lock();
            let running = running.unwrap_or_else(PoisonError::into_inner);
            let held = (running.as_ref())
                .and_then(|running| Some((running, running.held.get(&session)?)))
                .filter(|(_, holding)| !holding.stopped);
            let Some((running, holding)) = held else {
                return Some(Busy::Unheld);
            };
            let (control, spawn) = (Arc::clone(&running.control), Arc::clone(&running.spawn));
            let clock = Arc::clone(&running.clock);
            (holding.clone(), control, spawn, clock)
        };
        // A stop is kept from before its record until the keeper did it, which may not answer for long. One that was given
        // up may still be carried out.
        let most = self.given.keeper.act_most;
        if Meant::of(&holding.folder, most).is_some_and(|meant| meant.counts(clock.now())) {
            return Some(Busy::Stopped);
        }
        // The disk is asked outside the lock, for which each command waits. A prompt is kept until the control was given
        // it, so that one which goes between the two looks is seen by the second.
        if keeps_a_prompt(&holding.folder) {
            return Some(Busy::Prompted);
        }
        // Before what the lines said: a line that comes meanwhile counts.
        let read = read_to_its_end(&spawn, &holding);
        let reach = Reach::new(holding.kept.reach);
        let busy = match read {
            Some(true) => control.busy(&reach),
            Some(false) => Some(Busy::Behind),
            None => Some(Busy::Unheld),
        };
        // Last, so that an end of the process counts that came meanwhile.
        if is_gone(&spawn, &reach) {
            return Some(Busy::Unheld);
        }
        busy
    }
}

/// Whether the process of `reach` is over: its stream was given to its end.
fn is_gone(spawn: &KeeperSpawn, reach: &Reach) -> bool {
    let held: Option<Held> = serde_json::from_str(reach.as_str()).ok();
    held.and_then(|held| spawn.given(&held.process)) == Some(Gave::Whole)
}

/// What became of an answer that the part took ([`Answers::answer`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The session was given it.
    Reached,
    /// The session was given an answer to that request before, the one that this event records, and
    /// that one stands.
    AlreadyAnswered(EventId),
    /// No call of that id waits for an answer: the session never asked for it, closed it, or
    /// ended. A call that was answered before the part last started, and that the session closed
    /// since, is told so too.
    Gone,
    /// The call asks the person a question, and a yes gives it no answer. It waits on.
    AsksAQuestion,
    /// The call that waits has another input than the person was shown, and a yes lets no other call
    /// run than the one that was shown. The session was given nothing and the call waits on. The same
    /// yes handed again is refused again: the person refuses the call, or answers in the session.
    ShownAnother,
    /// The call holds a secret, or a part that could not be searched for one, and Hive keeps its input masked,
    /// so a yes would let another call run than the one that asked. The session was given nothing and the call waits on: the person refuses it.
    HoldsASecret,
    /// The session was not given it, and the call may wait still: the log does not hold its event,
    /// the session was stopped first, its keeper took no ask, or the part stopped.
    NotReached,
    /// The session was not given it, since the daemon did not let it go when the part last asked, or could
    /// not tell whether it may ([`Lets::answer`]). The call may wait still.
    Withheld,
    /// The session may have it and may not: it went out to the keeper, and nothing told what came of
    /// it before the call closed, the session ended, the part stopped or the bound of the tries
    /// passed. The person looks at the session.
    Unknown,
}

/// Who is told what became of an answer.
type Told = Box<dyn FnOnce(Outcome) + Send>;

/// An answer to a permission, with who is told what became of it.
pub(super) struct Answer {
    session: SessionId,
    /// The harness's id of the call that waits.
    call: ExternalId,
    judged: Judged,
    /// Who is told, until they were.
    told: Mutex<Option<Told>>,
    /// Whether a try went out to the keeper that then did not say what came of it.
    out: AtomicBool,
    /// Whether the daemon did not let it go when the part last asked ([`Lets::answer`]).
    is_withheld: AtomicBool,
    diagnostics: Diagnostics,
}

impl Answer {
    /// What an answer is told as whose tries are over with nothing given.
    fn left(&self) -> Outcome {
        if self.is_withheld.load(Ordering::SeqCst) {
            Outcome::Withheld
        } else {
            Outcome::NotReached
        }
    }

    /// Whether a try of it may have reached the session, though nothing says so.
    fn may_have_reached(&self) -> bool {
        self.out.load(Ordering::SeqCst)
    }

    /// What the daemon's log says of the answer where it did not reach the session for the reason
    /// `why`, or where nothing tells whether it did.
    fn words(&self, why: &str) -> String {
        let (call, session) = (self.call.reported(), self.session);
        if self.may_have_reached() {
            format!(
                "launched: whether the answer to the call {call} reached the session {session} is not known: {why}; look at the session"
            )
        } else {
            format!(
                "launched: the answer to the call {call} of the session {session} is not sent: {why}"
            )
        }
    }

    /// Tells what became of the answer, where nothing was told of it yet, and whether it was told
    /// now. One that may have reached the session is never told as gone, as refused for what was shown, as
    /// withheld or as not reached.
    fn tell(&self, answered: Outcome) -> bool {
        let answered = match answered {
            Outcome::Gone
            | Outcome::ShownAnother
            | Outcome::HoldsASecret
            | Outcome::NotReached
            | Outcome::Withheld
                if self.may_have_reached() =>
            {
                Outcome::Unknown
            }
            answered => answered,
        };
        let told = self
            .told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match told {
            Some(told) => {
                told(answered);
                true
            }
            None => false,
        }
    }
}

impl Drop for Answer {
    /// An answer that the part lets go without a word, as one that still waited when the part
    /// stopped, was not given, or may have been.
    fn drop(&mut self) {
        if self.tell(self.left()) {
            self.diagnostics.say(self.words("the part stopped"));
        }
    }
}

/// The part gives a session no answer: it holds no session of that id, it does not run, or it
/// cannot answer the session, whose version the declaration does not test, or whose harness takes
/// no answer from outside as the declaration has it. The person answers in the session itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotHeld;

impl fmt::Display for NotHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the daemon holds no launched session of that id that it can answer")
    }
}

impl std::error::Error for NotHeld {}

impl Answers {
    /// Hands the part what the person `judged` of the permission that `session` asked for, for the
    /// call `call`, the harness's id that `permission.requested` names. `record` is the event that
    /// records the answer. A yes names the input that the person was shown, and is given only where
    /// the call that waits has that input, byte for byte: where it has another, the session is given
    /// nothing, the call waits on, and the answer is told as [`Outcome::ShownAnother`].
    ///
    /// The job of the store's writer that writes that event may call this once it wrote it, before
    /// its commit, as the commands of the part do: the part waits for the writer to pass the job,
    /// and gives the session nothing where the log then does not hold the event. So the caller
    /// waits for no commit. This waits only for the lock of the part, and returns before the
    /// session is given the verdict.
    ///
    /// `told` is called once with what became of the answer, on the thread that does the commands
    /// of the part, so it hands that on and returns. It is called too where the part stops first.
    ///
    /// # Errors
    ///
    /// [`NotHeld`], with nothing handed and `told` never called, where the part can give that
    /// session no answer. A session that ended by itself is held until the part lets it go: an
    /// answer to it is taken, and told as [`Outcome::Gone`].
    pub fn answer(
        &self,
        record: EventId,
        session: SessionId,
        call: ExternalId,
        judged: Judged,
        told: impl FnOnce(Outcome) + Send + 'static,
    ) -> Result<(), NotHeld> {
        if !self
            .shared
            .given
            .declaration
            .can(Capability::AnswerPermission)
        {
            return Err(NotHeld);
        }
        let running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let part = running.as_ref().ok_or(NotHeld)?;
        let holding = part.held.get(&session).ok_or(NotHeld)?;
        if holding.tested.is_none() {
            return Err(NotHeld);
        }
        let untaken = part.hand(Act {
            record: Recorded { event: record },
            what: What::Answer(
                session,
                Answer {
                    session,
                    call,
                    judged,
                    told: Mutex::new(Some(Box::new(told))),
                    out: AtomicBool::new(false),
                    is_withheld: AtomicBool::new(false),
                    diagnostics: part.diagnostics.clone(),
                },
            ),
            pending: None,
        });
        // What the part did not take is told outside its lock.
        drop(running);
        drop(untaken);
        Ok(())
    }
}

impl Launched {
    /// Tells `ends` of each session that ended while the part holds it, with what is held of it: it is looked
    /// up as the follower tells it, since a stopped session is let go a moment later. No other process is in the folder by
    /// then, since none starts while a follower is left ([`Shared::makes_room`]).
    fn tells_ends(&self, ends: Sender<Option<Finished>>, clock: Arc<dyn Clock>) -> Ends {
        let (shared, ends) = (Arc::clone(&self.shared), Mutex::new(ends));
        Arc::new(move |process, code| {
            let seen = clock.now();
            let finished = (shared.running.lock())
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
                .and_then(|running| {
                    let mut held = running.held.values();
                    let of = held
                        .find(|holding| holding.folder == Path::new(process))?
                        .clone();
                    Some(Finished {
                        _unwritten: running.unwritten(of.kept.session),
                        of,
                        code,
                        seen,
                    })
                });
            if let Some(finished) = finished {
                let _ = (ends.lock())
                    .unwrap_or_else(PoisonError::into_inner)
                    .send(Some(finished));
            }
        })
    }

    /// Keeps which keeper starts the session of a launch, told before it is handed what it starts.
    fn keeps_keepers(&self) -> Keeps {
        let shared = Arc::clone(&self.shared);
        Arc::new(move |folder, id| {
            let session = {
                let running = shared.running.lock();
                let running = running.unwrap_or_else(PoisonError::into_inner);
                let mut held = running.iter().flat_map(|running| running.held.iter());
                held.find(|(_, holding)| holding.folder == folder)
                    .map(|(session, _)| *session)
            };
            let Some(session) = session else { return };
            // Where the system does not say its start, nobody knows from here on what runs of the session.
            match start_of(id) {
                Some(start) => shared
                    .beginning()
                    .insert(session, Begins::Under { id, start }),
                None => shared.beginning().remove(&session),
            };
        })
    }

    /// The part, given this.
    pub fn new(given: Given) -> Self {
        Self {
            shared: Arc::new(Shared {
                given,
                running: Mutex::new(None),
                any: Arc::default(),
                short: Mutex::default(),
                unasked: Mutex::default(),
                handed_over: Mutex::default(),
                limits: Mutex::default(),
                places: Mutex::default(),
                unread: Mutex::default(),
                readings: Mutex::default(),
                cut: Mutex::default(),
                lets: OnceLock::new(),
                beginning: Mutex::default(),
                launches: Mutex::default(),
                uncalled: Mutex::default(),
                unsettled: Mutex::default(),
            }),
        }
    }

    /// Has the part ask `lets` before each try of an answer and of a prompt. It is named before the part
    /// starts, since a start sends the prompts that an earlier daemon kept, and the first that is named stays.
    pub fn asks(&self, lets: Arc<dyn Lets>) {
        let _ = self.shared.lets.set(lets);
    }

    /// The commands of the sessions, which answer over what the part holds.
    pub fn commands(&self) -> Commands {
        Commands::over(Arc::clone(&self.shared))
    }

    /// The person's answers to the sessions, for the part of the daemon that takes them.
    pub fn answers(&self) -> Answers {
        Answers {
            shared: Arc::clone(&self.shared),
        }
    }

    /// The versions with which the sessions were launched, for the part of the daemon that judges what
    /// a hook states.
    pub fn versions(&self) -> Versions {
        Versions {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Whether its sessions rest, for the part of the daemon that ends one that does.
    pub fn rests(&self) -> Rests {
        Rests {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Hive's ids of the sessions that the part holds now.
    pub fn held(&self) -> Vec<SessionId> {
        self.shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|running| running.held.keys().copied().collect())
            .unwrap_or_default()
    }

    /// The sessions whose launch is under way, each with how far it is: from before its record is written until the
    /// record of its tree ([`TREE`]) names its harness, or until the log holds that it did not begin. The hub counts
    /// a session as one that runs from its `session.started` on, which its first hook brings and not the record of its
    /// launch. That may come before the launch is done, as where the machine is slow. A harness is recorded before its
    /// program runs, so its hooks come after that record. One whose launch failed and that the part holds on, since
    /// something of it may run, is not among them, and neither is one whose keeper the system did not name.
    pub fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        self.shared.beginning().clone()
    }

    /// Has the part say of the session `session` that its launch is as far as `begins`, for a test of who asks it.
    #[cfg(test)]
    pub fn begins(&self, session: SessionId, begins: Begins) {
        self.shared.beginning().insert(session, begins);
    }

    /// The sessions whose keeper took what the vault and `sanitizer.toml` held at the last look
    /// ([`super::seeking`]), for whoever waits for that.
    pub fn handed(&self) -> Vec<SessionId> {
        self.shared.handed_over().all()
    }

    /// Shuts the part as a killed daemon leaves it: its streams give nothing more, its threads
    /// take no command and take up no session, and nothing of its sessions changes. The thread
    /// that takes up the kept sessions is not waited for, since an attach may wait a minute for a
    /// keeper: it does nothing more once the part is shut, which it reads under the lock. The
    /// followers of the streams are not ended: each runs on until its session ends or its keeper
    /// goes, and gives its sink nothing more (the module doc).
    fn shut(&self) {
        let running = {
            let mut running = self
                .shared
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(running) = running.as_ref() {
                running.open.store(false, Ordering::SeqCst);
            }
            running.take()
        };
        if let Some(mut running) = running {
            let _ = running.acts.send(Word::Shut);
            let _ = running.finished.send(None);
            let _ = running.unstarted.send(None);
            if let Some((worker, ended)) = running.worker.take() {
                if ended.recv_timeout(running.grace) == Err(RecvTimeoutError::Timeout) {
                    running.diagnostics.say(format!(
                        "launched: a command under way did not end within the grace of the stop, {} ms, and the stop goes on without it",
                        running.grace.as_millis()
                    ));
                } else {
                    let _ = worker.join();
                }
            }
        }
    }
}

impl Drop for Launched {
    fn drop(&mut self) {
        self.shut();
    }
}

/// A seam of a launch that the daemon was not given: a launch never reaches it, since the
/// commands refuse a launch while a seam is missing ([`super::commands`]).
struct NotGiven;

impl Definitions for NotGiven {
    fn definition(&self, _: &Launch) -> io::Result<hive_claude::launch::args::Definition> {
        Err(io::Error::other("the daemon is given no definitions"))
    }
}

/// The sink of one reading of the stream of one session: the intake, while the part runs. A line
/// that the intake does not keep is given again, before those after it. The follower of a stream
/// waits for that on its own thread. A thread of the part that reads a stream itself does not wait,
/// since other sessions wait for it: it gives the intake nothing after such a line, and reads the
/// stream again later ([`SessionSink::whole`]).
struct SessionSink {
    session: SessionId,
    /// The process whose stream it is.
    of: Holding,
    shared: Arc<Shared>,
    open: Arc<AtomicBool>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    /// The thread that asked for the reading.
    asker: ThreadId,
    /// Why the intake did not keep a line that this thread gave.
    short: Mutex<Option<String>>,
}

impl SessionSink {
    /// The sink of a reading of the stream of the process of `of`, for which this thread asks.
    fn new(
        of: &Holding,
        shared: &Arc<Shared>,
        open: &Arc<AtomicBool>,
        clock: &Arc<dyn Clock>,
        diagnostics: &Diagnostics,
    ) -> Arc<Self> {
        Arc::new(Self {
            session: of.kept.session,
            of: of.clone(),
            shared: Arc::clone(shared),
            open: Arc::clone(open),
            clock: Arc::clone(clock),
            diagnostics: diagnostics.clone(),
            asker: std::thread::current().id(),
            short: Mutex::default(),
        })
    }

    /// Whether the intake kept each line of a reading that this thread did to its end.
    ///
    /// # Errors
    ///
    /// Why it did not keep one.
    fn whole(&self) -> Result<(), String> {
        if let Some(why) = &*self.short.lock().unwrap_or_else(PoisonError::into_inner) {
            return Err(why.clone());
        }
        self.shared
            .short
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.session);
        Ok(())
    }
}

impl SessionSink {
    /// Keeps that the session has spent what its budget left it, and says it once. A stream that is read again
    /// says it again, which changes nothing.
    fn spent(&self) {
        let Some(holding) = self.shared.held_still(&self.of) else {
            return;
        };
        if holding.has_spent() {
            return;
        }
        let session = self.session;
        self.diagnostics.say(format!(
            "launched: the session {session} has spent what its budget left it when it was launched; its harness does nothing more, and it takes no prompt; a stop ends it"
        ));
        if let Err(error) = crate::daemon::home::write_own_file(&holding.folder, SPENT, b"") {
            self.diagnostics.say(format!(
                "launched: that the session {session} has spent its budget is not kept, so a prompt that it takes is lost: {error}"
            ));
        }
    }

    /// Leaves the rest of a reading that this thread does itself, for `why`, so that the stream is
    /// read again later. It is marked before the reading ends, so that no thread takes the stream
    /// for given.
    fn cut(&self, why: String) {
        self.shared
            .short
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(self.session);
        *self.short.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
    }

    /// Keeps that the limit of the line at `place` was taken. Where that cannot be kept, the
    /// reading is given again at the next start, with the time at which it came.
    fn took(&self, place: &Place) {
        let _one = self
            .shared
            .limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let kept = Limits::of(&place.folder).and_then(|mut limits| {
            limits.taken = limits.taken.max(place.at + 1);
            limits.keep(&place.folder)
        });
        if let Err(error) = kept {
            self.diagnostics.say(format!(
                "launched: that a limit in the stream of the session {} was taken is not kept: {error}",
                self.session
            ));
        }
    }
}

impl Sink for SessionSink {
    fn take(&self, observed: Observed) {
        let place = self
            .shared
            .places
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&std::thread::current().id());
        // The control holds a request of a stream with its sink, and may hand it on once another process is there.
        if self.shared.still(&self.of, |_| ()).is_err() {
            return;
        }
        let asker = std::thread::current().id() == self.asker;
        if asker
            && self
                .short
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some()
        {
            return;
        }
        if asker && let Some(why) = cut_here(&self.shared) {
            return self.cut(why);
        }
        if stream::spent(&observed) {
            self.spent();
        }
        let (_awake, pauses) = mpsc::channel();
        let mut again = Again::default();
        let mut said = false;
        while self.open.load(Ordering::SeqCst) {
            let Err(error) = self
                .shared
                .given
                .intake
                .take(self.session, observed.clone())
            else {
                if let Some(place) = place {
                    self.took(&place);
                }
                return;
            };
            if asker {
                return self.cut(error.to_string());
            }
            if !said {
                self.diagnostics.say(format!(
                    "launched: a line of the session {} is not kept ({error}); it is given again, and the lines after it wait",
                    self.session
                ));
                said = true;
            }
            let pause = again.pause;
            again.after(0, AGAIN_LONGEST);
            if !paused(&*self.clock, pause, &pauses, &self.open) {
                return;
            }
        }
    }
}

/// Has `control` take up the session of `reach` again into `sink`, on a thread of the part. Where the
/// session has no keeper, this thread reads the stream itself, and is known for that meanwhile
/// ([`Answering::looked`]).
///
/// # Errors
///
/// Those of [`Control::reattach`].
fn reattached(
    shared: &Shared,
    control: &ClaudeControl,
    reach: &Reach,
    sink: &Arc<SessionSink>,
) -> Result<(), ControlError> {
    let here = std::thread::current().id();
    let readings = || {
        shared
            .readings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    readings().insert(here, None);
    let attached = control.reattach(reach, Arc::clone(sink) as Arc<dyn Sink>);
    readings().remove(&here);
    attached
}

/// Why the reading that this thread of the part does itself gives nothing more, where a look at what
/// is kept of a limit did not read in it.
fn cut_here(shared: &Shared) -> Option<String> {
    shared
        .readings
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&std::thread::current().id())
        .cloned()
        .flatten()
}

/// The context of observation that the part hands the control: the daemon's, in which the part
/// itself answers the tree of each session that it holds, by the harness's id from which Hive's id
/// of the session derives. So the events of a launched session's stream carry the run and the
/// agent that its launch was placed in, whatever the daemon's context knows of the launch.
struct Answering {
    shared: Arc<Shared>,
    clock: Arc<dyn Clock>,
}

impl Answering {
    /// Runs `observe` with the daemon's context `cx`, in which the part answers for its sessions.
    fn answered<T>(&self, cx: &Cx<'_>, observe: &mut dyn FnMut(&Cx<'_>) -> T) -> T {
        let known = Answered {
            shared: &self.shared,
            node: cx.node,
            known: cx.known,
        };
        observe(&Cx::new(cx.node, cx.clock, cx.entropy, &known).with_person(cx.person))
    }

    /// What `look` says of a line from what is kept of the limits of the session `session`. Where
    /// a file does not read, it looks again after a pause, so that no limit loses its time because of
    /// a moment, and then goes on with what `look` gives beside the error. The follower of a stream
    /// looks at most [`LOOKS_MOST`] times, on its own thread. A thread of the part that reads a
    /// stream itself does not wait, since other sessions wait for it: it looks once and leaves the
    /// rest of the reading, and goes on without the file where the next reading finds it no better.
    /// Nothing more is given once the part shuts.
    fn looked(
        &self,
        session: SessionId,
        diagnostics: &Diagnostics,
        open: &AtomicBool,
        look: impl Fn() -> Result<Came, (io::Error, Came)>,
    ) -> Came {
        if cut_here(&self.shared).is_some() {
            return Came::Given;
        }
        let here = std::thread::current().id();
        let readings = || {
            self.shared
                .readings
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let of_the_part = readings().contains_key(&here);
        let unread = || {
            self.shared
                .unread
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let before = unread().get(&session).copied();
        let say = |error: &io::Error, then: &str| {
            diagnostics.say(format!(
                "launched: what is kept of a limit in the stream of the session {session} does not read: {error}; {then}"
            ));
        };
        let (_awake, pauses) = mpsc::channel();
        let looks = if of_the_part || before == Some(Unread::GivenUp) {
            1
        } else {
            LOOKS_MOST
        };
        let mut pause = LOOKS_FIRST;
        for left in (0..looks).rev() {
            match look() {
                Ok(came) => {
                    // A line that was given before is known by its place, and tells nothing of the
                    // file that did not read.
                    if came != Came::Given {
                        unread().remove(&session);
                    }
                    return came;
                }
                Err((error, _)) if of_the_part && before.is_none() => {
                    say(&error, "it is looked at again");
                    unread().insert(session, Unread::Once);
                    readings().insert(here, Some(error.to_string()));
                    return Came::Given;
                }
                Err((error, instead)) if left == 0 => {
                    say(&error, "the line is read without it");
                    unread().insert(session, Unread::GivenUp);
                    return instead;
                }
                Err((error, _)) => {
                    if pause == LOOKS_FIRST {
                        say(&error, "it is looked at again");
                    }
                    if !paused(&*self.clock, pause, &pauses, open) {
                        break;
                    }
                    pause *= 2;
                }
            }
        }
        Came::Given
    }
}

impl Observing for Answering {
    fn left(&self, request: &Unheard) {
        let Some((holding, diagnostics, _)) = named(&self.shared, &request.session.reported())
        else {
            return;
        };
        diagnostics.say(format!(
            "launched: the session {} asked for the permission of its call {}, and whether it still waits is not known, since its stream was not read to where it stood",
            holding.kept.session,
            shown(&self.masked(&request.call))
        ));
    }

    fn another_login(&self, session: &ExternalId, source: Option<&str>) {
        let Some((holding, diagnostics, _)) = named(&self.shared, &session.reported()) else {
            return;
        };
        let source = source.map(|source| shown(&self.masked(source)));
        diagnostics.say(format!(
            "launched: the session {} was launched on an account that pays by an API key, and its harness says that it has its key from {}, so the session is ended: it would pay by another login",
            holding.kept.session,
            source.as_deref().unwrap_or("nowhere")
        ));
    }

    fn unasked(&self, request: &Unheard, names: bool) {
        let mut node = None;
        self.shared
            .given
            .observing
            .with(&mut |cx| node = Some(cx.node));
        // No daemon observes any more, so none says anything.
        let Some(node) = node else {
            return;
        };
        let session = self.shared.session_of(&request.session, node);
        // Asked before the lock is taken: the context may wait for what reads the text.
        let call = self.masked(&request.call);
        self.shared
            .unasked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .push((call, names));
        let running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Where no thread hears it the part shuts, and its next start reads the stream again.
        if let Some(running) = running.as_ref() {
            let _ = running.unheard.send(());
        }
    }

    fn unheard(&self) -> bool {
        // A thread of the part reads only the stream of a session with no keeper, which nobody can
        // answer any more.
        let here = std::thread::current().id();
        let of_the_part = self
            .shared
            .readings
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(&here);
        let running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Where no thread hears it the part shuts, and its next start reads the stream again.
        !of_the_part
            && running
                .as_ref()
                .is_some_and(|running| running.unheard.send(()).is_ok())
    }

    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        (self.shared.given.observing).with(&mut |cx| self.answered(cx, observe));
    }

    fn read(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<Observed> {
        self.shared.given.observing.read(line, &mut |cx, line| {
            self.answered(cx, &mut |cx| observe(cx, line))
        })
    }

    fn masked(&self, text: &str) -> String {
        self.shared.given.observing.masked(text)
    }

    fn came(&self, session: &ExternalId, at: u64, now: Timestamp) -> Came {
        let Some((holding, diagnostics, open)) = named(&self.shared, &session.reported()) else {
            return Came::Given;
        };
        let folder = holding.folder;
        // A clock that was set, or a time that was cut, gives no time before the launch of the
        // session or after now.
        let within = |came: &Timestamp| {
            *came <= now
                && holding
                    .kept
                    .agent
                    .made_at()
                    .is_none_or(|made| made <= *came)
        };
        let came = self.looked(holding.kept.session, &diagnostics, &open, || {
            // Where its limits do not read, neither its account nor what was given of it is known,
            // so nothing more is given.
            let limits = Limits::of(&folder).map_err(|error| (error, Came::Given))?;
            if at < limits.taken {
                return Ok(Came::Given);
            }
            let came = arrived(&folder, at).map_err(|error| (error, Came::Unknown))?;
            Ok(came.filter(within).map_or(Came::Unknown, Came::At))
        });
        if came != Came::Given {
            self.shared
                .places
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(std::thread::current().id(), Place { folder, at });
        }
        came
    }
}

/// The place of the line of a limit that a thread gives to its sink.
struct Place {
    /// The folder of the session.
    folder: PathBuf,
    /// The byte of the stream at which the line begins.
    at: u64,
}

/// The session that the harness names `session`, as the part holds it, with the daemon's log and
/// whether the part is open.
fn named(shared: &Shared, session: &str) -> Option<(Holding, Diagnostics, Arc<AtomicBool>)> {
    let running = shared
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let running = running.as_ref()?;
    let holding = running.held.values().find(|holding| {
        serde_json::from_str::<Held>(&holding.kept.reach).is_ok_and(|held| held.session == session)
    })?;
    Some((
        holding.clone(),
        running.diagnostics.clone(),
        Arc::clone(&running.open),
    ))
}

/// What Hive knows of the sessions in the context of [`Answering`].
struct Answered<'a> {
    shared: &'a Shared,
    node: NodeId,
    known: &'a dyn Known,
}

impl Known for Answered<'_> {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        let session = self.shared.session_of(harness_id, self.node);
        holding(self.shared, session)
            .map(|holding| Tree::new(holding.kept.run, holding.kept.agent, session))
            .or_else(|| self.known.session(harness_id))
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        self.known.ended(session)
    }

    fn started(&self, session: SessionId) -> bool {
        self.known.started(session)
    }

    fn ended_at(&self, session: SessionId) -> Option<Timestamp> {
        self.known.ended_at(session)
    }

    fn standing(&self, session: SessionId) -> Standing {
        self.known.standing(session)
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.known.turn_ends(session, turn)
    }

    fn account(&self, session: SessionId) -> Option<AccountRef> {
        holding(self.shared, session)
            .and_then(|holding| holding.account)
            .or_else(|| self.known.account(session))
    }
}

impl Part for Launched {
    fn name(&self) -> &'static str {
        "launched"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        self.shut();
        let given = &self.shared.given;
        let sessions = with.home.join(SESSIONS);
        let (ends_told, finished) = mpsc::channel();
        let is_given = given.seams.sanitizer.is_some();
        let sanitizer = (given.seams.sanitizer.clone())
            .unwrap_or_else(|| HomeSanitizer::of(with.home, Arc::clone(with.clock)));
        let mut spawn = KeeperSpawn::new(
            given.keeper.program.clone(),
            given.keeper.words.clone(),
            Arc::clone(with.clock),
            with.diagnostics.clone(),
        )
        .with_sanitizer(sanitizer.clone())
        .with_again_most(given.keeper.again_most)
        .with_ends(self.tells_ends(ends_told.clone(), Arc::clone(with.clock)))
        .with_keeps(self.keeps_keepers());
        for (name, value) in &given.keeper.vars {
            spawn = spawn.with_var(name.clone(), value.clone());
        }
        let spawn = Arc::new(spawn);
        let control = ClaudeControl::new(
            given.declaration.clone(),
            Seams {
                spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
                logins: Arc::new(Signs::over(&given.seams, Arc::clone(with.writer), {
                    let shared = Arc::clone(&self.shared);
                    move |session| {
                        holding(&shared, session).map(|one| (one.kept.run, one.kept.agent))
                    }
                })),
                definitions: given
                    .seams
                    .definitions
                    .clone()
                    .unwrap_or_else(|| Arc::new(NotGiven)),
                program: given.seams.program.clone().unwrap_or_default(),
                hook: Hook {
                    binary: given.keeper.program.clone(),
                    home: with.home.to_owned(),
                },
                managed: given.seams.managed.clone(),
                sessions: sessions.clone(),
                observing: Arc::new(Answering {
                    shared: Arc::clone(&self.shared),
                    clock: Arc::clone(with.clock),
                }),
            },
        );
        let control = Arc::new(control.with_clock(Arc::clone(with.clock)));
        let open = Arc::new(AtomicBool::new(true));
        let mut held = BTreeMap::new();
        for (folder, kept) in kept_in(&sessions, with.diagnostics)? {
            if !reads(&kept.reach) {
                with.diagnostics.say(format!(
                    "launched: the reach of the session {} in {} does not read; the session is neither taken up again nor ended",
                    kept.session,
                    folder.display()
                ));
                continue;
            }
            let tested = tested_of(&given.declaration, &kept.reach);
            let stopped = ended_by_a_stop(&folder);
            let harness = recorded(&folder);
            let account = Limits::of(&folder).ok().and_then(|limits| limits.account);
            held.insert(
                kept.session,
                Holding {
                    process: Nth::next(),
                    kept,
                    folder,
                    account,
                    tested,
                    stopped,
                    harness,
                    ending: false,
                    coming: BTreeSet::new(),
                    onward: None,
                },
            );
        }
        if !is_given && !held.is_empty() {
            with.diagnostics.say(format!(
                "launched: this daemon is not given the seam of the sanitizer (B30, the sanitizer), so what the {} sessions that it takes up again write is searched for the values of the vault and for the patterns that ship with Hive, and not for what sanitizer.toml adds",
                held.len()
            ));
        }
        let (acts, taken) = mpsc::channel();
        // What the commands kept and the part did not do before the daemon went, done first.
        let launching = with.home.join(LAUNCHING);
        let log = with.log.reader()?;
        let (mut before, uncalled) =
            not_begun_in(&self.shared, &launching, &sessions, &*log, with.diagnostics);
        // Read before any command of this daemon comes.
        *(self.shared.uncalled.lock()).unwrap_or_else(PoisonError::into_inner) = uncalled;
        *self.shared.unsettled() = (before.iter())
            .filter(|act| matches!(act.what, What::Cut(_)))
            .map(|act| act.what.session())
            .collect();
        *self.shared.cut() = (held.iter())
            .map(|(session, holding)| (*session, interrupts_in(&holding.folder)))
            .filter(|(_, left)| !left.is_empty())
            .collect();
        for (session, holding) in &held {
            before.extend(pending_in(&holding.folder, *session, with.diagnostics));
        }
        let before = by_session(before);
        let_go_with(&sessions, with.diagnostics);
        let (tells_unstarted, unstarted) = mpsc::channel();
        let settles = Unstarted {
            shared: Arc::clone(&self.shared),
            writer: Arc::clone(with.writer),
            reader: with.log.reader()?,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
            home: with.home.to_owned(),
            sessions: sessions.clone(),
        };
        let ender = Ender {
            unstarted: tells_unstarted.clone(),
            shared: Arc::clone(&self.shared),
            writer: Arc::clone(with.writer),
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        let worker = Arc::new(Worker {
            shared: Arc::clone(&self.shared),
            control: Arc::clone(&control),
            spawn,
            home: with.home.to_owned(),
            sessions,
            writer: Arc::clone(with.writer),
            reader: Mutex::new(with.log.reader()?),
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            ender: ender.clone(),
            open: Arc::clone(&open),
            answered: Mutex::default(),
            said_of: Mutex::default(),
        });
        let (awake, pauses) = mpsc::channel();
        let (looks, looked) = mpsc::channel();
        let seeker = Seeker {
            shared: Arc::clone(&self.shared),
            sanitizer,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        let (unheard, told) = mpsc::channel();
        let listener = Listener {
            shared: Arc::clone(&self.shared),
            control: Arc::clone(&control),
            reader: with.log.reader()?,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            spawn: Arc::clone(&worker.spawn),
            open: Arc::clone(&open),
        };
        let reads = (Arc::clone(&control), Arc::clone(&worker.spawn));
        let attacher = Attacher {
            ender: ender.clone(),
            shared: Arc::clone(&self.shared),
            control,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        let (tells, waits) = mpsc::channel();
        let cut = Cut {
            shared: Arc::clone(&self.shared),
            writer: Arc::clone(with.writer),
            reader: with.log.reader()?,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        // The part runs before any of its threads starts, so that each finds what it holds.
        let mut running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Nothing else starts on a session before its end, if it ended meanwhile, is in the log.
        let unwritten: BTreeMap<SessionId, Arc<()>> =
            held.keys().map(|one| (*one, Arc::default())).collect();
        let kept: Vec<TakesUp> = (held.iter())
            .map(|(session, of)| (of.clone(), Arc::clone(&unwritten[session])))
            .collect();
        let (ends, ended) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("hive-launched".into())
            .spawn({
                let words = acts.clone();
                move || {
                    // Dropped as the thread ends, by a panic as well.
                    let _ends: Sender<()> = ends;
                    Hands::new(worker, words).run(before, &taken);
                }
            })?;
        *running = Some(Running {
            held: Sessions::new(held, Arc::clone(&self.shared.any)),
            said_of_files: BTreeSet::new(),
            acts,
            unheard,
            finished: ends_told,
            unwritten,
            unstarted: tells_unstarted,
            open: Arc::clone(&open),
            worker: Some((thread, ended)),
            grace: with.grace,
            _awake: [awake, looks, tells],
            diagnostics: with.diagnostics.clone(),
            launching,
            sessions: with.home.join(SESSIONS),
            control: reads.0,
            spawn: reads.1,
            clock: Arc::clone(with.clock),
        });
        drop(running);
        // The listener before the attacher, whose readings of the streams have requests for it.
        if let Err(error) = std::thread::Builder::new()
            .name("hive-launched-unheard".into())
            .spawn(move || listener.run(&told))
            .and_then(|_| {
                std::thread::Builder::new()
                    .name("hive-launched-attach".into())
                    .spawn(move || attacher.run(kept, &pauses))
            })
            .and_then(|_| {
                std::thread::Builder::new()
                    .name("hive-launched-seeks".into())
                    .spawn(move || seeker.run(&looked))
            })
            .and_then(|_| {
                std::thread::Builder::new()
                    .name("hive-launched-ends".into())
                    .spawn(move || ender.run(&finished))
            })
            .and_then(|_| {
                std::thread::Builder::new()
                    .name("hive-launched-cut".into())
                    .spawn(move || cut.run(&waits))
            })
            .and_then(|_| {
                std::thread::Builder::new()
                    .name("hive-launched-unstarted".into())
                    .spawn(move || settles.run(&unstarted))
            })
        {
            self.shut();
            return Err(error);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.shut();
    }
}

impl Running {
    /// Says once in the log of the daemon that the file at `path`, which the part kept of the session `session`, does not
    /// read, and `why`, and gives the words for the person. Nobody can say then what is left to do for its last process, so no
    /// other one starts, for as long as that file is there.
    fn refused(&mut self, session: SessionId, path: &Path, why: &str) -> &'static str {
        let line = format!(
            "launched: Hive does not go on with the session {session}, since what it kept of it in {} does not read ({why})",
            path.display()
        );
        if self.said_of_files.insert(line.clone()) {
            self.diagnostics.say(line);
        }
        UNREAD
    }

    /// What holds the next process of the session `session` back for as long as it lives ([`Running::unwritten`]).
    fn unwritten(&mut self, session: SessionId) -> Arc<()> {
        Arc::clone(self.unwritten.entry(session).or_default())
    }

    /// Hands `act` to the thread of the part, and gives it back where that thread ended.
    pub(super) fn hand(&self, act: Act) -> Option<Act> {
        match self.acts.send(Word::Act(act)) {
            Err(SendError(Word::Act(act))) => Some(act),
            _ => None,
        }
    }
}

impl Holding {
    /// The folder in which the session's commands are kept ([`PENDING`]).
    pub(super) fn pending(&self) -> PathBuf {
        self.folder.join(PENDING)
    }
}

/// Keeps `pending` in `folder` ([`Holding::pending`]), before its record is written, as the last
/// of the session's commands kept there, and gives the path of its file. The jobs of the store's
/// writer call it, one at a time and outside the lock of the part, for which each command's check
/// waits: a write of a file waits for the disk. It asks nothing of the part, so that a command
/// recorded once the part shut is kept for its next start too.
pub(super) fn keep_pending(folder: &Path, pending: &Pending) -> io::Result<PathBuf> {
    let place = places_in(folder).last().map_or(1, |(place, _)| place + 1);
    let name = format!(
        "{place:020}-{}.json",
        uuid::Uuid::from_bytes(*pending.event().as_bytes())
    );
    let bytes = serde_json::to_vec(pending).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, &name, &bytes)
}

/// Puts `pending` in the place of what the file `path` of a kept command holds.
fn rewritten(path: &Path, pending: &Pending) -> io::Result<()> {
    let (Some(folder), Some(name)) = (
        path.parent(),
        path.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(io::ErrorKind::InvalidFilename.into());
    };
    let bytes = serde_json::to_vec(pending).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, name, &bytes).map(|_| ())
}

/// Keeps the interrupt that `event` records in the session's `folder` ([`INTERRUPTS`]), before its record is written, and
/// gives the path of its file.
pub(super) fn keep_interrupt(folder: &Path, event: EventId) -> io::Result<PathBuf> {
    let name = format!("{}.json", uuid::Uuid::from_bytes(*event.as_bytes()));
    let bytes = serde_json::to_vec(&event).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(&folder.join(INTERRUPTS), &name, &bytes)
}

/// The interrupts of each session that an earlier daemon kept and said nothing of, each with its file.
type LeftInterrupts = BTreeMap<SessionId, Vec<(EventId, PathBuf)>>;

/// The interrupts kept in the session's `folder` ([`INTERRUPTS`]), each with its file. One that does not read, as what a
/// daemon killed as it wrote one left, is none.
fn interrupts_in(folder: &Path) -> Vec<(EventId, PathBuf)> {
    let kept = fs::read_dir(folder.join(INTERRUPTS));
    let paths = kept
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    paths
        .filter_map(|path| Some((serde_json::from_slice(&fs::read(&path).ok()?).ok()?, path)))
        .collect()
}

/// Keeps `launching` in `folder` ([`LAUNCHING`]), before its record is written, and gives the path of
/// its file.
pub(super) fn keep_launching(folder: &Path, launching: &Launching) -> io::Result<PathBuf> {
    let name = format!(
        "{}.json",
        uuid::Uuid::from_bytes(*launching.event.as_bytes())
    );
    let bytes = serde_json::to_vec(launching).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, &name, &bytes)
}

/// The launch kept in the file `path`.
///
/// # Errors
///
/// Why it does not read.
fn launching_at(path: &Path) -> Result<Launching, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| super::unread(&error))
}

/// The session of the launch kept in `folder` ([`LAUNCHING`]) for the agent `agent`, where one is.
pub(super) fn launching_of(folder: &Path, agent: AgentId) -> Option<SessionId> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| launching_at(&entry.path()).ok())
        .find(|launching| launching.agent == agent)
        .map(|launching| launching.session)
}

/// The launch of the session `session` that the end of a daemon cut is not settled yet, for the reason `why`.
fn not_settled(session: SessionId, why: &str) -> Tried {
    Tried::Unanswered(format!(
        "launched: a daemon ended while it launched the session {session}, and that is not settled yet: {why}"
    ))
}

/// The launches kept in `folder` ([`LAUNCHING`]) that did not begin, each as the act that says so.
/// The start of each is taken from its keeper first ([`claim`]). One whose session is kept ([`KEPT`]) and has a reach in
/// its folder under `sessions`, or a keeper on its way, may have begun: its keeper is
/// asked whether the session had its brief ([`What::Cut`]), whatever the log says of it, since a daemon may have ended
/// between the record of the end and the end of the harness. One that has a stream alone began, and is kept no longer: the
/// session of one that failed after its keeper made the stream is not kept. Neither is one whose file the system did not let
/// the part remove and whose session ran and ended since ([`ran_and_ended`]). What a daemon killed as it wrote one left goes
/// as well. A file that does not read is said and left. Until each is settled, no other session of its agent begins
/// ([`Shared::launch_of`]).
///
/// With them it gives the starts that the system did not let it call off, by their sessions. A keeper of such a one may come
/// still, so it is none that did not begin ([`Shared::calls_off`]).
fn not_begun_in(
    shared: &Shared,
    folder: &Path,
    sessions: &Path,
    log: &dyn hive_store::contract::Reader,
    diagnostics: &Diagnostics,
) -> (Vec<Act>, BTreeMap<SessionId, EventId>) {
    let (mut acts, mut uncalled) = (Vec::new(), BTreeMap::new());
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(CUT))
        {
            let _ = fs::remove_file(&path);
            continue;
        }
        let launching = match launching_at(&path) {
            Ok(launching) => launching,
            Err(error) => {
                diagnostics.say(format!(
                    "launched: a launch kept in {} does not read ({error}); whether it began is not said",
                    path.display()
                ));
                continue;
            }
        };
        let of_it = (launching.harness_id.as_ref())
            .map(|harness_id| hive_claude::launch::folder(sessions, harness_id))
            .filter(|folder| !absent(&folder.join(KEPT)));
        // First, so that what the folder says from here on is so for good.
        if let Some(folder) = &of_it
            && let Err(error) = claim::calls_off(folder, launching.event)
        {
            diagnostics.say(format!(
                "launched: a daemon ended while it launched the session {}, and a keeper of it may begin still, since the system does not let it be called off: {error}; the session is held, and it is tried again",
                launching.session
            ));
            uncalled.insert(launching.session, launching.event);
        }
        let comes = uncalled.contains_key(&launching.session)
            || (of_it.as_deref()).is_some_and(claim::is_on_its_way);
        let has = |name: &str| (of_it.as_ref()).is_some_and(|folder| !absent(&folder.join(name)));
        let what = if comes || has(REACH) {
            Some(What::Cut(launching.session))
        } else if ran_and_ended(log, &launching) || has(STREAM) {
            None
        } else {
            Some(What::NotBegun(launching.session))
        };
        let Some(what) = what else {
            let _ = fs::remove_file(&path);
            continue;
        };
        (shared.launches()).insert(launching.agent, launching.session);
        acts.push(Act {
            record: Recorded {
                event: launching.event,
            },
            what,
            pending: Some(path),
        });
    }
    (acts, uncalled)
}

/// Whether `log` holds the start of the session of `launching` and an end of it since that launch. The end of a run
/// stands for good, so nothing is recorded of a launch whose session has both.
fn ran_and_ended(log: &dyn hive_store::contract::Reader, launching: &Launching) -> bool {
    let (mut started, mut ended) = (false, false);
    // Of a log that does not read, `not_begun` asks again.
    let _ = each_event(log, &Scope::Session(launching.session), &mut |event| {
        started |= matches!(event.data, Data::SessionStarted(_));
        ended |= matches!(event.data, Data::SessionEnded(_));
        // A session with which Hive goes on ended before, which says nothing of this launch.
        ended &= event.id != launching.event;
    });
    started && ended
}

/// The event that records the last stop kept in `folder` ([`PENDING`]) which no later prompt of a person took back:
/// the end of the session is what that stop meant, until it is done or given up.
fn stop_meant(folder: &Path) -> Option<EventId> {
    places_in(&folder.join(PENDING))
        .iter()
        .filter_map(|(_, path)| pending_at(path).ok())
        .fold(None, |meant, pending| match pending {
            Pending::Stop { event } => Some(event),
            Pending::Prompt { person: true, .. } => None,
            Pending::Prompt { .. } | Pending::TakenBack { .. } | Pending::GivenUp { .. } => meant,
        })
}

/// What the end of a session is meant to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Meant {
    /// The event that records it: a stop, or the end for a next session.
    by: EventId,
    /// Until when an end of the session is this one, where it was given up. Nothing bounds it otherwise.
    until: Option<Timestamp>,
}

impl Meant {
    /// The stop that `by` records, which is still to be done.
    const fn stop(by: EventId) -> Self {
        Self { by, until: None }
    }

    /// What is kept in `folder` ([`PENDING`]): the stop that is meant ([`stop_meant`]), and otherwise the last rotation that
    /// was given up, for `act_most` milliseconds since.
    fn of(folder: &Path, act_most: u64) -> Option<Self> {
        if let Some(by) = stop_meant(folder) {
            return Some(Self::stop(by));
        }
        let given_up = (places_in(&folder.join(PENDING)).iter().rev()).find_map(|(_, path)| {
            let Ok(Pending::GivenUp { event, at, .. }) = pending_at(path) else {
                return None;
            };
            Some((event, at))
        });
        given_up.map(|(by, at)| Self {
            by,
            until: Some(until(at, act_most)),
        })
    }

    /// Whether an end of the session at the time `at` is this one.
    fn counts(&self, at: Timestamp) -> bool {
        self.until.is_none_or(|until| at <= until)
    }
}

/// The time `act_most` milliseconds after `at`.
fn until(at: Timestamp, act_most: u64) -> Timestamp {
    let most = hive_core::time::Duration::from_millis(act_most).ok();
    (most.and_then(|most| at.checked_add(most))).unwrap_or(Timestamp::MAX)
}

/// Whether `act` is what is still to be told of a rotation that was given up.
const fn gives_up(act: &Act) -> bool {
    matches!(act.what, What::GivenUp(_))
}

/// Keeps in the file `path`, in the place of the stop that `event` records, that the rotation which asked for it is given
/// up, now where that was not kept yet, and that the hub was `told`, where it was. One that was given up before it goes.
///
/// # Errors
///
/// Why it is not kept.
fn keep_given_up(path: &Path, event: EventId, now: Timestamp, told: bool) -> io::Result<()> {
    let (at, told) = match pending_at(path) {
        Ok(Pending::GivenUp { at, told: was, .. }) => (at, told || was),
        _ => (now, told),
    };
    let (Some(folder), Some(name)) = (
        path.parent(),
        path.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    for (_, other) in places_in(folder) {
        if other != path && matches!(pending_at(&other), Ok(Pending::GivenUp { .. })) {
            fs::remove_file(&other)?;
        }
    }
    let given_up = Pending::GivenUp { event, at, told };
    let bytes = serde_json::to_vec(&given_up).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, name, &bytes).map(|_| ())
}

/// Whether a stop ended the session in `folder` before the part started: a stop of it is kept, and
/// its keeper, which wrote the stream, is gone with its harness.
fn ended_by_a_stop(folder: &Path) -> bool {
    absent(&folder.join(REACH))
        && !absent(&folder.join(STREAM))
        && harness_in(folder) == Found::Gone
        && has_stop(folder)
}

/// Whether a stop is kept in `folder` ([`PENDING`]), and so not done yet.
pub(super) fn has_stop(folder: &Path) -> bool {
    (places_in(&folder.join(PENDING)).iter())
        .any(|(_, path)| matches!(pending_at(path), Ok(Pending::Stop { .. })))
}

/// What the folder of a session keeps of commands ([`undone`]).
enum Undone {
    /// None that is to be done still.
    Nothing,
    /// A stop or a prompt.
    Waits,
    /// Nobody can say: the system does not give this file or folder now, and why.
    Refused(PathBuf, io::Error),
}

/// Whether a stop or a prompt is kept in `folder` ([`PENDING`]), and so not done yet, or may be, as in a file that the
/// system does not give now. So is a rotation that was given up until the hub was told of it. One that no build reads is never done. A stop that was taken back counts beside its prompt
/// alone, which holds for as long as it may become a stop again.
fn undone(folder: &Path) -> Undone {
    let place = folder.join(PENDING);
    let mut found = Undone::Nothing;
    let mut refused = |path: PathBuf, error: io::Error| {
        if error.kind() != io::ErrorKind::NotFound {
            found = Undone::Refused(path, error);
        }
    };
    let listed = fs::read_dir(&place).and_then(Iterator::collect::<io::Result<Vec<_>>>);
    let entries = listed.unwrap_or_else(|error| {
        refused(place, error);
        Vec::new()
    });
    for (_, path) in places_of(entries) {
        match fs::read(&path) {
            Ok(kept) => {
                if let Ok(
                    Pending::Stop { .. }
                    | Pending::Prompt { .. }
                    | Pending::GivenUp { told: false, .. },
                ) = serde_json::from_slice(&kept)
                {
                    return Undone::Waits;
                }
            }
            Err(error) => refused(path, error),
        }
    }
    found
}

/// The files of the commands kept in `folder` ([`PENDING`]), each with its place, in the order of
/// their places. A file whose name names no place is no such file.
fn places_in(folder: &Path) -> Vec<(u64, PathBuf)> {
    places_of(fs::read_dir(folder).into_iter().flatten().flatten())
}

/// The same of the files `entries` of such a folder.
fn places_of(entries: impl IntoIterator<Item = fs::DirEntry>) -> Vec<(u64, PathBuf)> {
    let mut places: Vec<(u64, PathBuf)> = (entries.into_iter())
        .filter_map(|entry| {
            let name = entry.file_name();
            let (place, rest) = name.to_str()?.split_once('-')?;
            let place = place.parse().ok()?;
            rest.ends_with(".json").then(|| (place, entry.path()))
        })
        .collect();
    places.sort();
    places
}

/// Whether a prompt is kept in `folder` ([`PENDING`]) that its session is still to be given. One that does not read may
/// be one, and so may any in a folder that does not list. A stop is none, nor is one that was taken back.
pub(super) fn keeps_a_prompt(folder: &Path) -> bool {
    let listed = fs::read_dir(folder.join(PENDING));
    match listed.and_then(Iterator::collect::<io::Result<Vec<_>>>) {
        Ok(entries) => (places_of(entries).iter()).any(|(_, path)| {
            let kept = pending_at(path);
            !matches!(
                kept,
                Ok(Pending::Stop { .. } | Pending::TakenBack { .. } | Pending::GivenUp { .. })
            )
        }),
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

/// The stops that are kept before the prompt of a person in the file `prompt`, each with its file, in their order.
#[derive(Default)]
struct StopsBefore {
    /// As they are kept: one that a prompt took back which is kept as well ([`Pending::TakenBack`]), or a
    /// [`Pending::Stop`] that the prompt goes ahead of and did not come to yet.
    stand: Vec<(PathBuf, Pending)>,
    /// The files of those that were taken back by a prompt that is kept no more, or that they do not name.
    over: Vec<PathBuf>,
}

/// The stops before the file `prompt`. A file that does not read as a command is none.
///
/// # Errors
///
/// Where the system does not give a file now.
fn stops_before(prompt: &Path) -> io::Result<StopsBefore> {
    let places = prompt.parent().map_or_else(Vec::new, places_in);
    let (mut stops, mut prompts) = (Vec::new(), BTreeSet::new());
    // The prompt as well, which a stop before it may name.
    let own = places.iter().position(|(_, path)| path == prompt);
    for (_, path) in (places.into_iter()).take(own.map_or(usize::MAX, |own| own + 1)) {
        let bytes = match fs::read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            read => read?,
        };
        match serde_json::from_slice(&bytes) {
            Ok(Pending::Prompt { event, .. }) => _ = prompts.insert(event),
            // A rotation that was given up is no stop any more, and its note outlives the prompt.
            Ok(Pending::GivenUp { .. }) | Err(_) => {}
            Ok(stop) => stops.push((path, stop)),
        }
    }
    let stands = |(_, stop): &(PathBuf, Pending)| match stop {
        Pending::TakenBack { by, .. } => by.is_some_and(|by| prompts.contains(&by)),
        _ => true,
    };
    let (stand, over): (Vec<_>, Vec<_>) = stops.into_iter().partition(stands);
    Ok(StopsBefore {
        stand,
        over: over.into_iter().map(|(path, _)| path).collect(),
    })
}

/// The files that go once the prompt of a person in the file `prompt` is over, in the order in which they go: each stop
/// that was taken back before it, and the prompt last. So a daemon that is killed between two leaves no such stop
/// without its prompt.
///
/// # Errors
///
/// Where the system does not give a file now.
fn files_of(prompt: &Path) -> io::Result<Vec<PathBuf>> {
    let StopsBefore { stand, over } = stops_before(prompt)?;
    let is_back = |stop: &Pending| matches!(stop, Pending::TakenBack { .. });
    let back = stand.into_iter().filter(|(_, stop)| is_back(stop));
    let mut files = over;
    files.extend(back.map(|(path, _)| path));
    files.push(prompt.to_owned());
    Ok(files)
}

/// The command kept in the file `path`.
///
/// # Errors
///
/// Why it does not read.
fn pending_at(path: &Path) -> Result<Pending, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| super::unread(&error))
}

/// The commands kept in the folder of the session `session` that the part is to do, in the order in
/// which they were recorded. A file that does not read, as one that another build wrote, is said in
/// the log and left where it is.
fn pending_in(folder: &Path, session: SessionId, diagnostics: &Diagnostics) -> Vec<Act> {
    let mut acts = Vec::new();
    for (_, path) in places_in(&folder.join(PENDING)) {
        let pending = match pending_at(&path) {
            Ok(pending) => pending,
            Err(error) => {
                diagnostics.say(format!(
                    "launched: a command of the session {session} kept in {} does not read ({error}); it is not done",
                    path.display()
                ));
                continue;
            }
        };
        let event = pending.event();
        let what = match pending {
            Pending::Prompt {
                text,
                prompt,
                person,
                ..
            } => What::Prompt(session, text, prompt, person),
            Pending::Stop { .. } => What::Stop(session),
            // Its prompt says what becomes of it.
            Pending::TakenBack { .. } => continue,
            Pending::GivenUp { told: true, .. } => continue,
            Pending::GivenUp { .. } => What::GivenUp(session),
        };
        acts.push(Act {
            record: Recorded { event },
            what,
            pending: Some(path),
        });
    }
    acts
}

/// Says and removes each prompt still kept in the folder of a session that the part let go, as a
/// daemon killed between the two leaves it, and removes a stop, which is done, and a prompt that the
/// session took. In the folder of every session it removes what a daemon killed as it wrote a
/// command left of the write, which holds the text of a prompt and is no command: its record was not
/// written.
fn let_go_with(sessions: &Path, diagnostics: &Diagnostics) {
    for entry in fs::read_dir(sessions).into_iter().flatten().flatten() {
        let folder = entry.path();
        for cut in fs::read_dir(folder.join(PENDING))
            .into_iter()
            .flatten()
            .flatten()
        {
            if cut
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(CUT))
            {
                let _ = fs::remove_file(cut.path());
            }
        }
        if !absent(&folder.join(KEPT)) {
            continue;
        }
        for (_, path) in places_in(&folder.join(PENDING)) {
            match pending_at(&path).ok() {
                Some(Pending::Prompt { prompt, .. }) if took(&folder, &prompt) => {}
                Some(Pending::Prompt { prompt, .. }) => diagnostics.say(format!(
                    "launched: the prompt {prompt} kept in {} is not sent: its session is no longer held",
                    folder.display()
                )),
                Some(Pending::Stop { .. } | Pending::TakenBack { .. } | Pending::GivenUp { .. }) => {}
                // One that does not read is left, as in the folder of a session that is held.
                None => continue,
            }
            let _ = fs::remove_file(&path);
        }
    }
}

/// The token of the version of the session that `reach` reaches, where the declaration gives one.
fn tested_of(declaration: &Declaration, reach: &str) -> Option<Tested> {
    let held: Held = serde_json::from_str(reach).ok()?;
    let version = HarnessVersion::from_reported(&held.version).ok()?;
    declaration.tested(&version).ok()
}

/// Whether `reach` reads as a reach of the control: the harness's id of its session, its version
/// and its folder. One that does not, as one that another build wrote, says nothing of whether its
/// session runs, so the part neither takes it up nor ends it.
fn reads(reach: &str) -> bool {
    serde_json::from_str::<Held>(reach).is_ok_and(|held| {
        ExternalId::from_reported(&held.session).is_ok()
            && HarnessVersion::from_reported(&held.version).is_ok()
    })
}

/// Whether nothing is at `path`, as the system says it: a path that it cannot look at is no path
/// known to be gone.
pub(super) fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// What the part kept of the session in `folder` ([`KEPT`]), where it kept one.
///
/// # Errors
///
/// Why that does not read, without a word of what stands in it.
fn kept_at(folder: &Path) -> Result<Option<Kept>, String> {
    match fs::read(folder.join(KEPT)) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(kept) => Ok(Some(kept)),
            Err(error) => Err(super::unread(&error)),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// What the part kept in each folder of `sessions`, with the folder. A record that does not read
/// is said in the log and left where it is.
///
/// # Errors
///
/// Where the folder of the sessions does not list ([`folders_in`]).
fn kept_in(sessions: &Path, diagnostics: &Diagnostics) -> io::Result<Vec<(PathBuf, Kept)>> {
    let mut kept = Vec::new();
    for folder in folders_in(sessions)? {
        let unread = match kept_at(&folder) {
            Ok(Some(record)) => {
                kept.push((folder, record));
                continue;
            }
            Ok(None) => continue,
            Err(unread) => unread,
        };
        diagnostics.say(format!(
            "launched: the record of a session in {} does not read ({unread}); the session is not taken up again",
            folder.display()
        ));
    }
    Ok(kept)
}

/// The folder of the sessions does not list, for this reason, so which sessions Hive launched is not known.
#[derive(Debug)]
struct Unlisted(io::Error);

impl std::fmt::Display for Unlisted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let why = &self.0;
        write!(f, "the folder {SESSIONS} of the home does not list: {why}")
    }
}

impl std::error::Error for Unlisted {}

/// Whether `error` is that of a folder of the sessions that does not list ([`folders_in`]), and none of
/// another cause.
pub fn unlisted(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<Unlisted>())
}

/// The folders of the sessions in `sessions`, and none where nothing is there yet. A link whose target is
/// away is there.
///
/// # Errors
///
/// Where it does not list whole ([`unlisted`]): which sessions Hive launched is not known then.
pub fn folders_in(sessions: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(sessions) {
        Err(_) if absent(sessions) => return Ok(Vec::new()),
        entries => entries.map_err(does_not_list)?,
    };
    whole(entries.map(|entry| Ok(entry?.path())))
}

/// Every one of `entries`, or the error of the first that does not read: a session could be that one.
fn whole(entries: impl Iterator<Item = io::Result<PathBuf>>) -> io::Result<Vec<PathBuf>> {
    entries.collect::<io::Result<_>>().map_err(does_not_list)
}

/// The error of a folder of the sessions that does not list, for `why`.
fn does_not_list(why: io::Error) -> io::Error {
    io::Error::new(why.kind(), Unlisted(why))
}

/// The record of the tree that the keeper of the session in `folder` wrote, where it reads.
pub(super) fn recorded(folder: &Path) -> Option<Record> {
    serde_json::from_slice(&fs::read(folder.join(TREE)).ok()?).ok()
}

/// Whether the file `path` was written before the system started, by `clock` and by how long the system says that it is
/// up: whatever wrote it runs no more, and neither does what it names. Both are times of day, so a clock that was put
/// forward since the file was written makes it older than it is. So it is asked only of a record that says nothing else,
/// and only once the keeper is gone.
fn is_of_an_earlier_start(path: &Path, clock: &dyn Clock) -> bool {
    let written = fs::metadata(path).and_then(|of| of.modified());
    let written = written
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
    let now = u64::try_from(clock.now().unix_millis()).map(std::time::Duration::from_millis);
    let started = (now.ok().zip(crate::daemon::sources::up_for()))
        .and_then(|(now, up_for)| now.checked_sub(up_for));
    matches!((written, started), (Some(written), Some(started)) if written < started)
}

/// What the system says of the process of a harness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Found {
    /// It runs, as the process of this id.
    Runs(u32),
    /// Nothing tells whether it runs. It was the process of this id, where the record of its keeper names one.
    Unknown(Option<u32>),
    /// It runs no more.
    Gone,
}

/// Looks at the harness of the session in `folder`, by what its keeper recorded of it ([`looked_at`]). Where the record
/// does not read, nobody knows. A folder without the record is that of a session whose harness never ran or
/// ended with its whole tree, unless its keeper still holds its reach. A folder that is gone as a whole says nothing: no
/// keeper removes it.
pub(super) fn harness_in(folder: &Path) -> Found {
    if absent(&folder.join(TREE)) {
        return if !absent(folder) && keeper_is_gone(folder) {
            Found::Gone
        } else {
            Found::Unknown(None)
        };
    }
    recorded(folder).map_or(Found::Unknown(None), |record| looked_at(&record))
}

/// Looks at the harness of the session of `holding` ([`harness_by`]).
fn harness_of(holding: &Holding) -> Found {
    harness_by(&holding.folder, holding.harness.as_ref())
}

/// Looks at the harness of the session in `folder`, by the record `held` that the part holds of it, and as [`harness_in`]
/// where it holds none. A record in the folder that is not that one, or is gone while the harness that the part holds may
/// run, was written by another hand. Nobody knows of that harness then, so that no process that another hand names
/// is ended, or named to the person.
fn harness_by(folder: &Path, held: Option<&Record>) -> Found {
    let Some(held) = held else {
        return harness_in(folder);
    };
    match looked_at(held) {
        Found::Gone => Found::Gone,
        found if recorded(folder).as_ref() == Some(held) => found,
        _ => Found::Unknown(None),
    }
}

/// Has the part hold the record of the tree of the process of `of` from now on, where it holds none yet.
fn knows_harness(shared: &Shared, of: &Holding) {
    let _ = shared.still(of, |held| {
        if held.harness.is_none() {
            held.harness = recorded(&held.folder);
        }
    });
}

/// Looks at the harness that `record` names: the process that holds its id now is the harness where it started at the
/// recorded time, and on Linux in the recorded boot, and is another one where it did not, or where it is of another
/// user. A zombie runs no more, and no process holds an id beyond those that the system gives. Where the record names no
/// start or no boot while a process holds the id, and where the system does not tell, nobody knows.
pub(super) fn looked_at(record: &Record) -> Found {
    let id = record.harness;
    #[cfg(unix)]
    {
        let Some(process) = left::id_of(id) else {
            return if id > 1 {
                Found::Gone
            } else {
                Found::Unknown(None)
            };
        };
        #[cfg(target_os = "linux")]
        let boots = match (record.boot, boot()) {
            (Some(then), Some(now)) if then != now => return Found::Gone,
            (then, now) => then.is_some() && now.is_some(),
        };
        #[cfg(not(target_os = "linux"))]
        let boots = true;
        // The start first: a process that ends between the two is gone, and not unknown.
        let start = start_of(id);
        let runs = left::lives(process);
        match (start, record.start) {
            (Some(now), Some(then)) if now != then => Found::Gone,
            _ if !runs => Found::Gone,
            // macOS tells no start of a process of another user, nor does a Linux that hides those.
            (None, _) if left::is_of_another_user(process) => Found::Gone,
            (Some(_), Some(_)) if boots => Found::Runs(id),
            _ => Found::Unknown(Some(id)),
        }
    }
    #[cfg(windows)]
    {
        use processes::Created;
        match (processes::created(id), record.start) {
            (Created::None, _) => Found::Gone,
            (Created::At(at), Some(start)) if at == start => Found::Runs(id),
            (Created::At(_), Some(_)) => Found::Gone,
            // The id 0 is that of no process of a launch.
            _ => Found::Unknown((id > 0).then_some(id)),
        }
    }
}

/// Ends the process `keeper` where it is the keeper that wrote `record`, by the start that it recorded of itself, and says
/// whether it did.
pub(super) fn end_keeper(keeper: u32, record: &Record) -> bool {
    #[cfg(unix)]
    {
        left::end_keeper(keeper, record)
    }
    #[cfg(windows)]
    {
        (record.keeper_start).is_some_and(|start| processes::end(keeper, start))
    }
}

/// Whether the keeper of the session in `folder` surely runs no more: it removed its reach, as it does as it ends, no
/// process holds its id, or the one that holds it started at another time than the keeper recorded of itself. Where the
/// record tells no start of the keeper, a process that Windows created after the reach was written is not the one that wrote it.
/// One that is on its way has no reach yet ([`claim`]).
pub(super) fn keeper_is_gone(folder: &Path) -> bool {
    if claim::is_on_its_way(folder) {
        return false;
    }
    if absent(&folder.join(REACH)) {
        return true;
    }
    let Some(keeper) = keeper_in(folder) else {
        return false;
    };
    let recorded = recorded(folder).and_then(|record| record.keeper_start);
    #[cfg(unix)]
    {
        let start = start_of(keeper);
        let another = matches!((start, recorded), (Some(now), Some(then)) if now != then);
        another || left::id_of(keeper).is_some_and(|keeper| !left::lives(keeper))
    }
    #[cfg(windows)]
    {
        use processes::Created;
        match (processes::created(keeper), recorded) {
            (Created::None, _) => true,
            (Created::At(at), Some(start)) => at != start,
            (Created::At(at), None) => {
                use std::os::windows::fs::MetadataExt as _;
                let written = fs::metadata(folder.join(REACH)).map(|of| of.last_write_time());
                written.is_ok_and(|written| at > written.saturating_add(REACH_WRITTEN_WITHIN))
            }
            _ => false,
        }
    }
}

/// How long after its start a keeper has written its reach at the latest, in the units of 100 ns in which Windows tells
/// both: ten seconds, more than any file system rounds the time of a file by.
#[cfg(windows)]
const REACH_WRITTEN_WITHIN: u64 = 10 * 10_000_000;

/// What [`end_left_tree`] did of the tree of a session whose keeper no longer runs.
pub(super) struct Left {
    /// Whether the session may be forgotten: its harness is gone, and nothing of its tree runs that the part could end.
    pub(super) forget: bool,
    /// Whether something was ended.
    ended: bool,
    /// What the part says of it.
    words: Option<String>,
}

/// Ends what a keeper that no longer runs left of its tree in `folder`, where it is surely of the
/// session's tree, and says whether the session may be forgotten, with what to say of it: a keeper
/// gone is no tree ended (#750). `held` is the record of the tree that the part holds, where it
/// holds one. On Linux and macOS the harness's group is ended (`left::end`).
/// On Windows the keeper's job ends the tree as the job closes, which the end of the keeper's
/// process does not prove: the harness is ended where the process of its id was created at the
/// start that the keeper recorded, which no change of the clock moves, and a process of its id
/// created at another time is another one, under which nothing of the tree runs. **The session is forgotten only
/// where its harness is gone** ([`harness_of`]), or where the record tells no start of it and is older than the start of
/// the system by `clock`: the rules hold the calls of a session for as long as the part holds
/// it. The record stays until the end of the session is written ([`forget`]). Where the harness runs and cannot be ended, or was sent its end a moment ago, where the system does not tell, and
/// where the record does not read, holds no start of the harness, as one of an earlier build, while a process holds its
/// id, or is not the one that the part holds, the session is kept, with the record of its tree, and asked again: an id
/// alone ends nothing.
pub(super) fn end_left_tree(folder: &Path, held: Option<Record>, clock: &dyn Clock) -> Left {
    let record = recorded(folder);
    let by_no_start = |record: Option<Record>| record.is_none_or(|record| record.start.is_none());
    if by_no_start(record) && by_no_start(held) && is_of_an_earlier_start(&folder.join(TREE), clock)
    {
        return Left {
            forget: true,
            ended: false,
            words: Some(format!(
                "launched: the record of the tree in {} names its harness by no start, or does not read, and it was written before the system started, so nothing of it runs",
                folder.display()
            )),
        };
    }
    let record = record.filter(|record| held.is_none_or(|held| held == *record));
    let Some(record) = record else {
        let was_there = !absent(&folder.join(TREE));
        // The keeper removes the record once the whole tree ended.
        let forget = if was_there || held.is_some() || absent(folder) {
            harness_by(folder, held.as_ref()) == Found::Gone
        } else {
            true
        };
        return Left {
            forget,
            ended: false,
            words: (!forget || was_there).then(|| {
                let then = if forget {
                    "its harness no longer runs"
                } else if was_there && held.is_none() {
                    "the session is kept and asked again until that file is removed, which only a person can do who sees that no harness of it runs"
                } else {
                    "the session is kept and asked again until its harness is gone"
                };
                format!(
                    "launched: the record of the tree in {} is gone, does not read or is not the one that its keeper wrote; nothing of the tree is ended, and {then}",
                    folder.display()
                )
            }),
        };
    };
    #[cfg(unix)]
    let (said, ended) = if left::end(&record, keeper_in(folder)) {
        ("the group of its harness that it left is ended", true)
    } else {
        (
            "no group of its harness runs that is surely of its tree, and nothing is ended",
            false,
        )
    };
    #[cfg(windows)]
    let (said, ended) = {
        use processes::Created;
        match (processes::created(record.harness), record.start) {
            (Created::None, _) => ("no harness of its tree runs", false),
            (Created::At(at), Some(start)) if at != start => (
                "the process that holds the id of its harness was created at another time than the harness, so no harness of its tree runs, and nothing is ended",
                false,
            ),
            (Created::At(at), Some(_)) if processes::end(record.harness, at) => {
                ("the harness that it left ran, and is ended", true)
            }
            _ => ("nothing is ended", false),
        }
    };
    let found = harness_by(folder, held.as_ref());
    let then = match found {
        Found::Gone => "",
        _ if ended => "; the session is kept until its harness is gone",
        Found::Unknown(Some(_)) if record.start.is_none() => {
            "; a process holds the id of its harness, which the record of an earlier build names by no start, so the session is kept and asked again"
        }
        _ => {
            "; a harness of its tree may run and is not ended, so the session is kept and asked again"
        }
    };
    Left {
        forget: found == Found::Gone,
        ended,
        words: Some(format!(
            "launched: the keeper of the session in {} no longer runs; {said}{then}",
            folder.display()
        )),
    }
}

/// The id of the keeper of the session in `folder`, from the reach that it wrote, whose bytes are
/// wiped once read: on Linux and macOS also the id of the session that it made.
fn keeper_in(folder: &Path) -> Option<u32> {
    #[derive(Deserialize)]
    struct KeeperOf {
        keeper: u32,
    }
    fs::read(folder.join(REACH)).ok().and_then(|mut bytes| {
        let of = serde_json::from_slice::<KeeperOf>(&bytes).ok();
        bytes.fill(0);
        std::hint::black_box(&bytes);
        of.map(|of| of.keeper)
    })
}

/// Whether the process of an id ended, and its end, which the standard library does not give.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "OpenProcess, WaitForSingleObject and TerminateProcess, by which Windows opens the process of an id, tells whether it ended, and ends it"
)]
mod processes {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        TerminateProcess, WaitForSingleObject,
    };

    use super::super::keeper::windows::created as created_at;
    use crate::daemon::holder::{Named, OfTheSystem, Tree as _};

    /// When the process that holds an id was created.
    pub(super) enum Created {
        /// No process that runs holds the id.
        None,
        /// The one that holds it was created then, as the keeper records a start
        /// (`keeper::start_of`).
        At(u64),
        /// Windows does not tell.
        Unknown,
    }

    /// The process of `id`, opened with `rights` and the right to wait for it, where one holds it.
    fn open(id: u32, rights: u32) -> Result<OwnedHandle, Created> {
        if id == 0 {
            return Err(Created::Unknown);
        }
        // SAFETY: the call takes numbers and gives a handle or null.
        let handle = unsafe { OpenProcess(rights | PROCESS_SYNCHRONIZE, 0, id) };
        if handle.is_null() {
            let error = std::io::Error::last_os_error();
            return Err(
                if error.raw_os_error() == i32::try_from(ERROR_INVALID_PARAMETER).ok() {
                    Created::None
                } else {
                    Created::Unknown
                },
            );
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// When the process `process` was created, or `None` where it ended.
    fn created_of(process: &OwnedHandle) -> Created {
        // SAFETY: the handle is open, with the right to wait for the process.
        if unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
            return Created::None;
        }
        created_at(process).map_or(Created::Unknown, Created::At)
    }

    /// When the process that holds the id `id` was created.
    pub(super) fn created(id: u32) -> Created {
        match open(id, PROCESS_QUERY_LIMITED_INFORMATION) {
            Ok(process) => created_of(&process),
            Err(Created::Unknown) if id > 0 => listed(id),
            Err(created) => created,
        }
    }

    /// The same as the list of all processes says it, which names those that this user may not open: Windows gives the
    /// id of a harness to a service as well.
    fn listed(id: u32) -> Created {
        match OfTheSystem::default().named(id) {
            Named::Runs { made: Some(at), .. } => Created::At(at),
            Named::Gone => Created::None,
            _ => Created::Unknown,
        }
    }

    /// How long [`end`] waits for the end of the process that it ended, which Windows ends after
    /// the call returns: as the tree of a session waits for its processes (`tree.rs`).
    const ENDED_WITHIN_MILLIS: u32 = 5_000;

    /// Ends the process that holds the id `id` where Windows created it at `at`, and says whether
    /// it ended, within [`ENDED_WITHIN_MILLIS`].
    pub(super) fn end(id: u32, at: u64) -> bool {
        let Ok(process) = open(id, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE) else {
            return false;
        };
        if !matches!(created_of(&process), Created::At(created) if created == at) {
            return false;
        }
        // A process that ends already refuses the call, and is ended all the same.
        // SAFETY: the handle is open with the right to end the process, which its creation just
        // named the harness.
        let _ = unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        // SAFETY: the handle is open, with the right to wait for the process.
        unsafe {
            WaitForSingleObject(process.as_raw_handle(), ENDED_WITHIN_MILLIS) == WAIT_OBJECT_0
        }
    }
}

/// The end of a tree that a killed keeper left, on Linux and macOS.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "killpg, kill, getsid, the information of a process and the listing of a process group on macOS, the calls of the system that signal a group, say whether a process runs and name its session and its group, which the standard library does not give"
)]
pub(super) mod left {
    use super::super::keeper::{Record, start_of};

    /// Kills the group of the recorded harness where it is surely of the session's tree, and says
    /// whether it did. The group is of the tree where its leader is the harness, the process of
    /// the recorded id that started when the record says; or, once that process ended and
    /// the system reaped it, as a harness does that ends at the end of its input once its keeper
    /// is killed, where a process of the group runs in the session that the keeper made, named by
    /// `keeper`, the keeper's id. The system gives no process an id while a group or a
    /// session of that id lives, so a process of that group in that session is of the tree, as
    /// long as the keeper's id still names the keeper or no process at all: where another process
    /// runs under it, both ids may have been given again since the tree ended, and the session of
    /// that id is that process's, so the session names nothing of the tree. A process that runs
    /// under the keeper's id is the keeper only where it started when the record says
    /// (`keeper_start`). The ids 0 and 1 are refused: `killpg(0)` signals the caller's own group,
    /// and 1 is the system's first process. On Linux, where a start counts from the boot of the
    /// system, a record of another boot names nothing that runs, and nothing is ended.
    pub(crate) fn end(record: &Record, keeper: Option<u32>) -> bool {
        #[cfg(target_os = "linux")]
        if record.boot.is_some() && record.boot != super::boot() {
            return false;
        }
        let Some(group) = id_of(record.harness) else {
            return false;
        };
        let leader = record.start.is_some() && start_of(record.harness) == record.start;
        let left = keeper.and_then(id_of).is_some_and(|session| {
            keeper_or_none(session, record.keeper_start) && in_session(group, session)
        });
        if leader || left {
            // SAFETY: killpg only sends a signal to the group of the recorded harness, which the
            // start of its leader or the session of one of its processes just named the tree's.
            unsafe {
                libc::killpg(group, libc::SIGKILL);
            }
        }
        leader || left
    }

    /// Kills the process `keeper` where it is the keeper that wrote `record`, by the start and, on Linux, the boot that
    /// it recorded of itself, and says whether it did.
    pub(crate) fn end_keeper(keeper: u32, record: &Record) -> bool {
        #[cfg(target_os = "linux")]
        if record.boot.is_none() || record.boot != super::boot() {
            return false;
        }
        let Some(id) = id_of(keeper) else {
            return false;
        };
        let is_it = record.keeper_start.is_some() && start_of(keeper) == record.keeper_start;
        // SAFETY: kill only sends a signal to the process of this id, which its start just named the keeper.
        is_it && lives(id) && unsafe { libc::kill(id, libc::SIGKILL) } == 0
    }

    /// Whether the process of the id `id` is one of another user, which the system does not let this one signal. No
    /// harness is: its keeper starts it as this user.
    pub(crate) fn is_of_another_user(id: libc::pid_t) -> bool {
        // SAFETY: a signal of 0 is sent to nobody: the call only says whether it might be.
        let refused = unsafe { libc::kill(id, 0) } == -1;
        refused && std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// The id of a process, a group or a session of the system, where it may name one that a
    /// launch made: not 0 or 1, and within the system's ids.
    pub(crate) fn id_of(id: u32) -> Option<libc::pid_t> {
        libc::pid_t::try_from(id).ok().filter(|id| *id > 1)
    }

    /// Whether the keeper's id `keeper` names no process that runs, or the keeper itself, the
    /// process that started at `start`. A zombie runs no more, and holds its session's id.
    fn keeper_or_none(keeper: libc::pid_t, start: Option<u64>) -> bool {
        if !lives(keeper) {
            return true;
        }
        let Ok(id) = u32::try_from(keeper) else {
            return false;
        };
        start.is_some() && start_of(id) == start
    }

    /// Whether a process of the id `id` runs and is no zombie, by the state that `/proc` gives;
    /// where it cannot be read, whether the system says that a process of that id is there.
    #[cfg(target_os = "linux")]
    pub(crate) fn lives(id: libc::pid_t) -> bool {
        match std::fs::read_to_string(format!("/proc/{id}/stat")) {
            Ok(text) => text
                .rsplit_once(')')
                .and_then(|(_, after)| after.split_whitespace().next())
                .is_none_or(|state| state != "Z" && state != "X"),
            Err(_) => is_there(id),
        }
    }

    /// Whether a process of the id `id` runs and is no zombie, by the information of macOS, which
    /// the argument 1 asks of a zombie too: without it the call finds no zombie, and the system
    /// says that a zombie is there. Where it cannot be read, whether the system says that a
    /// process of that id is there.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn lives(id: libc::pid_t) -> bool {
        // SAFETY: the information is plain data, of which all zeros is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let Ok(size) = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()) else {
            return is_there(id);
        };
        // SAFETY: the call writes at most `size` bytes into `info`, which lives through it.
        let written = unsafe {
            libc::proc_pidinfo(id, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size)
        };
        if written == size {
            info.pbi_status != libc::SZOMB
        } else {
            is_there(id)
        }
    }

    /// Whether the system says that a process of the id `id` is there, one of another user too.
    fn is_there(id: libc::pid_t) -> bool {
        // SAFETY: a signal of 0 is sent to nobody: the call only says whether the process is there.
        let there = unsafe { libc::kill(id, 0) } == 0;
        there || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// Whether a process of the group `group` that has not ended runs in the session `session`,
    /// by the state, the group and the session that `/proc` gives of each process.
    #[cfg(target_os = "linux")]
    pub(crate) fn in_session(group: libc::pid_t, session: libc::pid_t) -> bool {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return false;
        };
        entries.flatten().any(|entry| {
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                return false;
            };
            let Ok(text) = std::fs::read_to_string(format!("/proc/{id}/stat")) else {
                return false;
            };
            let Some((_, after)) = text.rsplit_once(')') else {
                return false;
            };
            let fields: Vec<&str> = after.split_whitespace().collect();
            matches!(
                (fields.first(), fields.get(2), fields.get(3)),
                (Some(state), Some(of_group), Some(of_session))
                    if *state != "Z"
                        && of_group.parse() == Ok(group)
                        && of_session.parse() == Ok(session)
            )
        })
    }

    /// Whether a process of the group `group` runs in the session `session`, by the processes
    /// of the group that macOS lists and the session of each.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn in_session(group: libc::pid_t, session: libc::pid_t) -> bool {
        let mut ids: Vec<libc::pid_t> = vec![0; 4096];
        let Ok(room) = libc::c_int::try_from(ids.len() * size_of::<libc::pid_t>()) else {
            return false;
        };
        // SAFETY: the call writes at most `room` bytes of ids into `ids`, which lives through it.
        let listed = unsafe { libc::proc_listpgrppids(group, ids.as_mut_ptr().cast(), room) };
        if listed < 0 {
            return false;
        }
        ids.iter()
            .filter(|id| **id > 0)
            // SAFETY: getsid only reads the session of the process of this id.
            .any(|id| unsafe { libc::getsid(*id) } == session)
    }
}

/// What the thread of the part is told.
enum Word {
    /// A command.
    Act(Act),
    /// The thread of the session, with its number ([`Hand::number`]), has done each of the commands
    /// that it was given, which were this many.
    Idle(SessionId, u64, u64),
    /// A fault ended the thread of the session with that number.
    Gone(SessionId, u64),
    /// The part stops.
    Shut,
}

/// The thread of the part, which gives the commands of each session to a thread of that session, so
/// that one whose keeper is slow to answer holds up no other. The thread of a session starts with a
/// command and ends once it has done all that it was given.
struct Hands {
    worker: Arc<Worker>,
    /// Where the thread of a session says that it is idle.
    words: Sender<Word>,
    threads: BTreeMap<SessionId, Hand>,
    /// How many threads of sessions started.
    started: u64,
    /// The commands that a thread was given which a fault ended, by the events that record them: what is
    /// kept of them is for the next thread of their session.
    left: BTreeMap<SessionId, BTreeSet<EventId>>,
    /// The commands at which two threads ended, by the events that record them: what is kept of them is for
    /// the next start of the part, unless an interrupt lets go of it first.
    twice: BTreeMap<SessionId, BTreeSet<EventId>>,
}

/// The thread of one session.
struct Hand {
    acts: Sender<Act>,
    /// Which of the threads that started it is, since a word of one may come once another took its
    /// place.
    number: u64,
    /// How many commands it was given.
    given: u64,
    /// Those of them that no thread was given before, by the events that record them.
    first: BTreeSet<EventId>,
    /// Those that a thread was given before.
    again: BTreeSet<EventId>,
    thread: JoinHandle<()>,
}

impl Hands {
    fn new(worker: Arc<Worker>, words: Sender<Word>) -> Self {
        Self {
            worker,
            words,
            threads: BTreeMap::new(),
            started: 0,
            left: BTreeMap::new(),
            twice: BTreeMap::new(),
        }
    }

    /// Gives the commands of `before` and each command told to the thread of their session, until the
    /// part shuts, and then waits for the threads, each of which ends after the ask under way.
    fn run(mut self, before: BTreeMap<SessionId, Vec<Act>>, told: &Receiver<Word>) {
        for (session, acts) in before {
            self.start(session, acts);
        }
        for word in told {
            match word {
                Word::Act(act) => self.give(act),
                Word::Idle(session, number, done) => {
                    if self.is_that(session, number) {
                        idle(&mut self.threads, session, done);
                    }
                }
                Word::Gone(session, number) => {
                    if self.is_that(session, number) {
                        self.gone(session);
                        if self.stop_left(session) {
                            self.start(session, Vec::new());
                        }
                    }
                }
                Word::Shut => break,
            }
        }
        let threads: Vec<JoinHandle<()>> = std::mem::take(&mut self.threads)
            .into_values()
            .map(|hand| hand.thread)
            .collect();
        for thread in threads {
            let _ = thread.join();
        }
    }

    /// Whether the thread of `session` that is given its commands now is the one with that number.
    fn is_that(&self, session: SessionId, number: u64) -> bool {
        (self.threads.get(&session)).is_some_and(|hand| hand.number == number)
    }

    /// Gives `act` to the thread of its session, which starts where none runs.
    fn give(&mut self, mut act: Act) {
        let session = act.what.session();
        let event = act.record.event;
        if let Some(hand) = self.threads.get_mut(&session) {
            match hand.acts.send(act) {
                Ok(()) => {
                    hand.given += 1;
                    hand.first.insert(event);
                    return;
                }
                // The thread ended before its time: another takes its place.
                Err(SendError(unsent)) => act = unsent,
            }
            self.gone(session);
        }
        self.start(session, vec![act]);
    }

    /// Starts the thread of `session`, where none runs, with what an ended thread of it left and with `acts`.
    /// It has all of them before it starts: a thread that saw a stop and not yet the prompt after it would end
    /// the session, and one that saw a prompt and not yet the stop after it would send the prompt.
    fn start(&mut self, session: SessionId, acts: Vec<Act>) {
        let mut all = self.left_in(session);
        self.left.remove(&session);
        let again: BTreeSet<EventId> = all.iter().map(|act| act.record.event).collect();
        let first: BTreeSet<EventId> = acts.iter().map(|act| act.record.event).collect();
        // An interrupt is done before the prompts that were left, which are not sent then, and behind the
        // last stop, so that it does not count as one that the person stopped the session after. It comes
        // alone, since none is kept over a start.
        let place = match acts.as_slice() {
            [act] if matches!(act.what, What::Interrupt(_)) => {
                last_stop(&all).map_or(0, |stop| stop + 1)
            }
            _ => all.len(),
        };
        all.splice(place..place, acts);
        let left = LeftByFaults {
            again: again.clone(),
            twice: self.twice.get(&session).cloned().unwrap_or_default(),
        };
        let given = u64::try_from(all.len()).unwrap_or(u64::MAX);
        let events: Vec<EventId> = all.iter().map(|act| act.record.event).collect();
        let (acts, taken) = mpsc::channel();
        for act in all {
            let _ = acts.send(act);
        }
        self.started += 1;
        let number = self.started;
        let (worker, words) = (Arc::clone(&self.worker), self.words.clone());
        let started = std::thread::Builder::new()
            .name("hive-launched-session".into())
            .spawn(move || {
                let _tells = TellsFault(words.clone(), session, number);
                worker.run(session, left, &taken, &|done| {
                    let _ = words.send(Word::Idle(session, number, done));
                });
            });
        match started {
            Ok(thread) => {
                self.threads.insert(
                    session,
                    Hand {
                        acts,
                        number,
                        given,
                        first,
                        again,
                        thread,
                    },
                );
            }
            Err(error) => {
                // None of them is on its way, so a later stop waits for none.
                at_holding(&self.worker.shared, session, |holding| {
                    holding.coming.retain(|prompt| !events.contains(prompt));
                });
                self.worker.diagnostics.say(format!(
                    "launched: a command of the session {session} is not done, since no thread starts for it: {error}"
                ));
            }
        }
    }

    /// Lets the thread of `session` go, which ended before its time. Where a fault ended it, and not the
    /// stop of the part, that is said, and what it was given for the first time is left to the next
    /// thread of the session, and the rest to the next start of the part.
    fn gone(&mut self, session: SessionId) {
        let Some(hand) = self.threads.remove(&session) else {
            return;
        };
        drop(hand.acts);
        if hand.thread.join().is_ok() {
            return;
        }
        // The fault may have ended it as it asked the keeper for the end. A prompt that it did not take yet is on its way
        // still ([`Holding::coming`]): the next thread has it before it looks at a stop.
        at_holding(&self.worker.shared, session, |holding| {
            holding.ending = false;
        });
        // What it did not settle is left to the next start of the part, as that of one that was tried for too long.
        self.worker.shared.unsettled().remove(&session);
        self.left.entry(session).or_default().extend(hand.first);
        self.twice.entry(session).or_default().extend(hand.again);
        self.worker.diagnostics.say(format!(
            "launched: a fault ended the thread that does the commands of the session {session}; what it left undone is taken again once, a stop now and a prompt with the next command of the session, and what is left after that by the next start of the daemon"
        ));
    }

    /// Whether an ended thread of `session` left a stop to the next one that no later prompt of a person
    /// took back. A prompt that is recorded and not yet given to a thread counts too, by its file.
    fn stop_left(&self, session: SessionId) -> bool {
        let Some(left) = self.left.get(&session) else {
            return false;
        };
        let kept = self.worker.kept_in(session);
        let stop = kept
            .iter()
            .rposition(|act| matches!(act.what, What::Stop(_)) && left.contains(&act.record.event));
        stop.is_some_and(|stop| {
            !kept[stop..]
                .iter()
                .any(|act| matches!(act.what, What::Prompt(.., true)))
        })
    }

    /// The prompts and stops kept in the folder of `session` that a thread of it left as a fault ended
    /// it, in the order in which they were recorded. One that a thread took again is no more among them.
    fn left_in(&self, session: SessionId) -> Vec<Act> {
        (self.left.get(&session)).map_or_else(Vec::new, |left| self.worker.kept_of(session, left))
    }
}

/// The commands of `acts` by their session, those of one in the order in which they stand there.
fn by_session(acts: Vec<Act>) -> BTreeMap<SessionId, Vec<Act>> {
    let mut of = BTreeMap::<SessionId, Vec<Act>>::new();
    for act in acts {
        of.entry(act.what.session()).or_default().push(act);
    }
    of
}

/// The place of the last stop of `acts`.
fn last_stop(acts: &[Act]) -> Option<usize> {
    acts.iter()
        .rposition(|act| matches!(act.what, What::Stop(_)))
}

/// The commands that ended threads of a session left, by the events that record them.
#[derive(Default)]
struct LeftByFaults {
    /// Those that this thread takes again.
    again: BTreeSet<EventId>,
    /// Those at which two threads ended, which it does not take.
    twice: BTreeSet<EventId>,
}

/// Tells the thread of the part, as it is dropped by a panic, that a fault ended the thread of this
/// session with this number.
struct TellsFault(Sender<Word>, SessionId, u64);

impl Drop for TellsFault {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = self.0.send(Word::Gone(self.1, self.2));
        }
    }
}

/// Lets the thread of `session` go, which says that it did `done` commands and has none left, and waits
/// for its end. Where it was given another since, it stays: that one is still to be done.
fn idle(threads: &mut BTreeMap<SessionId, Hand>, session: SessionId, done: u64) {
    if threads.get(&session).is_some_and(|hand| hand.given == done)
        && let Some(hand) = threads.remove(&session)
    {
        drop(hand.acts);
        let _ = hand.thread.join();
    }
}

/// What does the commands, on the thread of each session, once their records are kept.
struct Worker {
    shared: Arc<Shared>,
    control: Arc<ClaudeControl>,
    /// The spawn of the control, which ends a session whose version the declaration does not test.
    spawn: Arc<KeeperSpawn>,
    /// The home.
    home: PathBuf,
    /// The folder of the home that holds the sessions' own folders.
    sessions: PathBuf,
    writer: Arc<dyn Write>,
    reader: Mutex<Box<dyn hive_store::contract::Reader>>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    /// What writes the end of a stopped session whose recorded stop stands no more.
    ender: Ender,
    open: Arc<AtomicBool>,
    /// The calls that were given an answer, as the part learnt since it started, with their
    /// sessions, and the event that records each.
    answered: Mutex<BTreeMap<(SessionId, String), EventId>>,
    /// What was said of an answer that has not arrived, by its session and the event that records it
    /// ([`Worker::is_new`]).
    said_of: Mutex<BTreeMap<(SessionId, EventId), BTreeSet<String>>>,
}

/// The commands of a session that its thread has not done, in the order in which they were
/// recorded.
#[derive(Default)]
struct Queue {
    acts: VecDeque<Act>,
    /// When the first of them is tried.
    again: Again,
    /// When its keeper did not answer it for the first time, by the milliseconds that the thread of
    /// the session counted.
    since: Option<u64>,
    /// How often a launch that is the first of them was looked at while the session before it was there.
    looks: u64,
    /// What the part last said of it, which it does not say again.
    said: Option<String>,
    /// Whether the session was stopped, and only its stream is still taken.
    ended: bool,
    /// Whether the harness that a gone keeper left was ended, and only the next look tells whether it is gone.
    killed: bool,
    /// Whether a keeper that held on though its harness was gone was ended.
    keeper_ended: bool,
    /// What was last said of what a gone keeper left, and why the hub was not told of a stop that failed: each beside
    /// what is said of the first command (`said`), so that none has another one said again at each try.
    said_of_left: Option<String>,
    untold: Option<String>,
    /// What was said of the end of a launch that was cut, which stands while the rest is tried again ([`Worker::cut`]).
    said_of_cut: Option<String>,
    /// Whether a launch that was cut was looked at while a hook of its session was on its way to the log.
    looked: bool,
    /// The stop that stands as the end of the session, whose harness was found gone ([`Worker::not_stopped`]).
    settled: Option<EventId>,
    /// The commands that earlier threads of the session left as a fault ended them.
    left: LeftByFaults,
}

impl Queue {
    /// Puts `act` behind the others. A stop and an interrupt are seen to at once, whatever waits, and
    /// so is a prompt behind a stop, which it goes ahead of.
    fn join(&mut self, act: Act, now: u64) {
        let stops = |act: &Act| matches!(act.what, What::Stop(_));
        let passes = |act: &Act| matches!(act.what, What::Prompt(.., true));
        let cuts = matches!(act.what, What::Stop(_) | What::Interrupt(_)) && !self.ended;
        let goes_ahead = passes(&act) && self.acts.front().is_some_and(gives_up);
        if self.acts.is_empty() || (stops(&act) && !self.acts.iter().any(stops)) {
            self.next(now);
        } else if cuts || goes_ahead {
            self.again.at = now;
        }
        self.acts.push_back(act);
        if self.prompted_since().is_some() {
            self.again.at = self.again.at.min(now);
        }
    }

    /// The place of the last stop of the queue and that of the first prompt of a person that was
    /// recorded after it, where the session is not stopped yet.
    fn prompted_since(&self) -> Option<(usize, usize)> {
        let stop = self
            .acts
            .iter()
            .rposition(|act| matches!(act.what, What::Stop(_)))?;
        let since = self
            .acts
            .iter()
            .skip(stop)
            .position(|act| matches!(act.what, What::Prompt(.., true)))?;
        (!self.ended).then_some((stop, stop + since))
    }

    /// The first act is done or given up, or another goes ahead of it: what is first now is tried
    /// at `now`, and nothing is counted of it yet. What an earlier thread left stays known.
    fn next(&mut self, now: u64) {
        *self = Self {
            acts: std::mem::take(&mut self.acts),
            left: std::mem::take(&mut self.left),
            again: Again {
                at: now,
                ..Again::default()
            },
            ..Self::default()
        };
    }
}

/// The milliseconds by which the daemon's clock moved on since the thread that counts began, so
/// that a clock set back lengthens no pause.
struct Counted<'a> {
    clock: &'a dyn Clock,
    last: hive_core::time::Timestamp,
    count: u64,
}

impl<'a> Counted<'a> {
    fn new(clock: &'a dyn Clock) -> Self {
        Self {
            clock,
            last: clock.now(),
            count: 0,
        }
    }

    /// The count now.
    fn now(&mut self) -> u64 {
        let read = self.clock.now();
        let moved = read.since(self.last).map_or(0, |moved| moved.as_millis());
        self.count = self.count.saturating_add(moved);
        self.last = read;
        self.count
    }
}

/// What the part steers a session with. An answer to a permission is none of it, so that no yes goes out
/// but by [`Worker::answer`], which sends it to the call that the person was shown and to no other:
/// [`Control::steer`] would give it to any call that waits under the id.
enum Steered {
    /// A prompt, under the id that Hive gave it.
    Prompt { text: String, prompt: ExternalId },
    /// An interrupt.
    Interrupt,
}

/// What became of a rotation as its stop was to be carried out.
enum TakenBack {
    /// It goes ahead.
    No,
    /// The session goes on, and the log says so.
    Yes,
    /// It is given up, and the log does not say yet that the session goes on, for this reason.
    Unwritten(String),
}

/// What a try of an act came to.
enum Tried {
    /// It is done.
    Done,
    /// It is not done, and never will be, for the reason that these words say.
    GivenUp(String),
    /// The same of a prompt, since steer went off before it went out: a stop that it took back is done then.
    Withheld(String),
    /// Nothing answered, as these words say: it is tried again, up to a bound.
    Unanswered(String),
    /// It goes on, and is looked at again after a pause of at most this many milliseconds.
    Goes(u64),
}

impl Worker {
    /// Does each act of the session `session` that is handed, until the part shuts, in their order,
    /// each once the one before it is done or given up (the module doc). `idle` is told, with how
    /// many it was handed, each time that none is left. `left` names what earlier threads left.
    fn run(
        &self,
        session: SessionId,
        left: LeftByFaults,
        taken: &Receiver<Act>,
        idle: &dyn Fn(u64),
    ) {
        let mut queue = Queue {
            left,
            ..Queue::default()
        };
        let mut handed = 0;
        let mut counted = Counted::new(&*self.clock);
        loop {
            let now = counted.now();
            // Everything handed so far joins before the next try, so that a stop is seen before a
            // prompt that it goes ahead of is sent.
            loop {
                match taken.try_recv() {
                    Ok(act) => {
                        handed += 1;
                        self.has(session, &act);
                        queue.join(act, now);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if !self.open.load(Ordering::SeqCst) {
                return;
            }
            if queue.acts.is_empty() {
                idle(handed);
                let Ok(act) = taken.recv() else { return };
                handed += 1;
                self.has(session, &act);
                queue.join(act, counted.now());
            } else if queue.again.at <= now {
                self.step(session, &mut queue, &mut counted);
            } else {
                let slice = std::time::Duration::from_millis(AGAIN_PACE.min(queue.again.at - now));
                match taken.recv_timeout(slice) {
                    Ok(act) => {
                        handed += 1;
                        self.has(session, &act);
                        queue.join(act, counted.now());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }

    /// The thread of the session `session` has the act `act` now.
    fn has(&self, session: SessionId, act: &Act) {
        if matches!(act.what, What::Prompt(..)) {
            at_holding(&self.shared, session, |holding| {
                holding.coming.remove(&act.record.event);
            });
        }
    }

    /// Has the session `session` take no prompt from now on, since its keeper is asked to end it next. False, and it
    /// takes prompts on, where one was recorded that its thread does not have yet: that one may take the stop back. `None`
    /// where the writer does not tell.
    ///
    /// It is a job of the writer, as the record of each prompt is. So a prompt is recorded before it, and the stop waits
    /// for it, or behind it, and is refused ([`Holding::ends`]).
    fn asks_for_the_end(&self, session: SessionId) -> Option<bool> {
        let shared = Arc::clone(&self.shared);
        let (may, told) = mpsc::channel();
        let written = self.writer.write(Box::new(move |_| {
            let is_free = at_holding(&shared, session, |holding| {
                holding.ending = holding.coming.is_empty();
                holding.ending
            });
            let _ = may.send(is_free.unwrap_or(true));
            Ok(())
        }));
        written.ok()?;
        told.try_recv().ok()
    }

    /// Takes the end `end` of the session `session` back, which is to be carried out next, where its agent was to go on in
    /// a next session and none may begin now: steer went off since the record, or the harness that is installed is none
    /// that Hive starts. The session goes on then, and its agent is not left with none. True where that was done, and the
    /// log of the daemon says why. A stop of the person is done whatever may begin, and so is the end of a session whose
    /// harness is gone or may be: nothing of it goes on.
    ///
    /// That the rotation is given up is kept in the place of the stop before the log says that the session goes on: a file
    /// that stays, and a daemon that ends between the two, would have the next start end a session that went on.
    ///
    /// # Errors
    ///
    /// Why that is not kept. Nothing was done then.
    fn takes_back(&self, session: SessionId, stop: &Act) -> Result<TakenBack, String> {
        let end = stop.record.event;
        if !self.is_of_a_rotation(end) {
            return Ok(TakenBack::No);
        }
        let why = if self.shared.lets_command() {
            match self.control.installed() {
                Ok(_) => return Ok(TakenBack::No),
                Err(error) => error.to_string(),
            }
        } else {
            "the daemon lets no launch begin now".to_owned()
        };
        let Some(held) = holding(&self.shared, session) else {
            return Ok(TakenBack::No);
        };
        let Found::Runs(_) = harness_of(&held) else {
            return Ok(TakenBack::No);
        };
        let keeps = |told| match &stop.pending {
            Some(path) => keep_given_up(path, end, self.clock.now(), told),
            None => Ok(()),
        };
        keeps(false).map_err(|error| error.to_string())?;
        match self.ender.takes_back(&held, end) {
            Ok(true) => {}
            Ok(false) => return Ok(TakenBack::No),
            Err(why) => return Ok(TakenBack::Unwritten(why)),
        }
        // The keeper was asked for nothing, so nothing of it is left to come. What stays of the file says that it is done.
        let _ = keeps(true);
        if let Some(path) = &stop.pending {
            let _ = fs::remove_file(path);
        }
        let _ = (self.shared).still(&held, |held| held.calls_off(CalledOff::TakenBack));
        self.diagnostics.say(format!(
            "launched: the rotation of the session {session} is taken back before its keeper was asked to end it, and the session goes on: {why}"
        ));
        Ok(TakenBack::Yes)
    }

    /// Whether the event `event` of the log ends a session whose agent goes on in the next one.
    fn is_of_a_rotation(&self, event: EventId) -> bool {
        let reader = self.reader.lock();
        let reader = reader.unwrap_or_else(PoisonError::into_inner);
        let stored = reader.get(uuid::Uuid::from_bytes(*event.as_bytes()));
        let Ok(Some(stored)) = stored else {
            return false;
        };
        matches!(&stored.event, ReadEvent::Read(event) if matches!(&event.data, Data::SessionEnded(end) if end.cause == (EndCause::Rotated {})))
    }

    /// Tries what is next of the commands of the session `session`: a stop where there is one and
    /// the person did not prompt the session after it, and the first of them otherwise. What it
    /// waits for next is counted from the end of the try, however long its keeper took to answer:
    /// else the pause would be over at once, and a slow keeper would be asked without a rest.
    fn step(&self, session: SessionId, queue: &mut Queue, counted: &mut Counted<'_>) {
        if let Some((stop, later)) = queue.prompted_since() {
            match queue.acts.get(later).map(|act| self.kept(act.record.event)) {
                // The later will of the person: the prompt goes first, and takes the kept stop away
                // before it is sent. Where the daemon lets no prompt go, the stop is done.
                Some(Some(true)) if self.shared.lets_command() => {
                    let before = queue.acts.drain(..=stop).collect::<Vec<_>>();
                    let ends = before
                        .into_iter()
                        .filter(|act| !matches!(act.what, What::Stop(_)))
                        .filter_map(|act| {
                            self.passed(session, act, "the person stopped the session after it")
                        })
                        .collect::<Vec<_>>();
                    for act in ends.into_iter().rev() {
                        queue.acts.push_front(act);
                    }
                    return queue.next(counted.now());
                }
                Some(None) => {
                    self.say_once(
                        queue,
                        format!(
                            "launched: whether a prompt after the stop of the session {session} is kept is not known yet; it is asked again, and the stop waits"
                        ),
                    );
                    return queue.again.after(counted.now(), AGAIN_LONGEST);
                }
                Some(Some(_)) | None => {}
            }
        }
        let stop = queue
            .acts
            .iter()
            .position(|act| matches!(act.what, What::Stop(_)));
        let place = stop.unwrap_or_default();
        let Some(mut act) = queue.acts.remove(place) else {
            return;
        };
        match self.kept(act.record.event) {
            Some(true) => {}
            Some(false) => {
                let why = format!("its record {} was not kept", act.record.event);
                if let What::Answer(_, answer) = &act.what {
                    self.diagnostics.say(answer.words(&why));
                    answer.tell(Outcome::NotReached);
                } else {
                    self.diagnostics.say(format!(
                        "launched: a command of the session {session} does nothing: {why}"
                    ));
                }
                self.unkept(&act);
                return queue.next(counted.now());
            }
            // Neither done nor dropped: the log is asked again, and the commands after it wait.
            None => {
                let words = format!(
                    "launched: whether the record {} of a command is kept is not known yet; it is asked again, and the later commands of the session {session} wait",
                    act.record.event
                );
                queue.acts.insert(place, act);
                self.say_once(queue, words);
                self.interrupt_ahead(session, queue);
                return queue.again.after(counted.now(), AGAIN_LONGEST);
            }
        }
        if stop.is_some() && !queue.ended {
            match self.takes_back(session, &act) {
                Ok(TakenBack::No) => {}
                Ok(TakenBack::Yes) => return queue.next(counted.now()),
                // It is given up by what is kept, and the hub takes the end back then, as after a try that failed.
                Ok(TakenBack::Unwritten(why)) => {
                    act.what = What::GivenUp(session);
                    queue.acts.insert(place, act);
                    self.untold(session, queue, &why);
                    return queue.again.after(counted.now(), AGAIN_LONGEST);
                }
                Err(why) => {
                    queue.acts.insert(place, act);
                    self.say_once(
                        queue,
                        format!(
                            "launched: that the rotation of the session {session} is taken back is not recorded yet ({why}); it is tried again, and the stop waits"
                        ),
                    );
                    return queue.again.after(counted.now(), AGAIN_LONGEST);
                }
            }
            match self.asks_for_the_end(session) {
                Some(true) => {}
                Some(false) => {
                    queue.acts.insert(place, act);
                    return queue.again.after(counted.now(), AGAIN_FIRST);
                }
                None => {
                    queue.acts.insert(place, act);
                    self.say_once(
                        queue,
                        format!(
                            "launched: whether a prompt came after the stop of the session {session} is not known yet; it is asked again, and the stop waits"
                        ),
                    );
                    return queue.again.after(counted.now(), AGAIN_LONGEST);
                }
            }
        }
        if stop.is_some() {
            // The stop goes ahead of what was not done before it, and of what came since.
            queue.acts = std::mem::take(&mut queue.acts)
                .into_iter()
                .filter_map(|other| match other.what {
                    What::Stop(_) => Some(other),
                    _ => self.passed(session, other, "the session is stopped first"),
                })
                .collect();
        }
        if let What::Launch(launch, kept, how) = act.what {
            let now = counted.now();
            if queue.looks == 0 {
                queue.again.pause = LOOK_FIRST;
            }
            queue.looks += 1;
            let why = match how.after().map(|after| self.left(after)) {
                None | Some(Preceding::Gone) => None,
                Some(Preceding::Stays) => Some("the session before it goes on"),
                Some(Preceding::Off(why)) => Some(why.words()),
                // Whoever ends the one before says what became of it ([`CalledOff`]), and has a bound of its own. This one
                // is for a thread that never says it. It counts looks and no time, as a machine may sleep in between.
                Some(Preceding::NotYet)
                    if queue.looks < looks_most(self.shared.given.keeper.act_most) =>
                {
                    queue.acts.push_front(Act {
                        what: What::Launch(launch, kept, how),
                        ..act
                    });
                    return queue.again.after(now, AGAIN_FIRST);
                }
                Some(Preceding::NotYet) => {
                    // Nobody is sent on to a session that does not begin.
                    if let Some(after) = how.after() {
                        at_holding(&self.shared, after.session, |holding| {
                            holding.onward.take_if(|onward| onward.session == session);
                        });
                    }
                    Some("the session before it is not stopped")
                }
            };
            let act = Act {
                what: What::NotBegun(session),
                ..act
            };
            if let Some(why) = why {
                self.diagnostics.say(format!(
                    "launched: the launch of the session {session} is not sent: {why}"
                ));
                queue.acts.push_front(act);
            } else if self.launch(*launch, kept, &how, act.record.event) {
                self.unkept(&act);
            } else {
                queue.acts.push_front(act);
            }
            return queue.next(counted.now());
        }
        let began = counted.now();
        // Whether what is kept of the command stays for the next start.
        let mut is_left = false;
        let tried = match &act.what {
            // Asked first, so that a prompt that may not go takes no stop away.
            What::Prompt(_, _, prompt, _) if !self.shared.lets_command() => {
                Tried::Withheld(format!(
                    "launched: the prompt {prompt} of the session {session} is not sent{}: the daemon lets no prompt into a session now",
                    if queue.since.is_some() { " again" } else { "" }
                ))
            }
            What::Prompt(_, text, prompt, person) => {
                match self.stops_given_up(session, &act, *person) {
                    Ok(false) => Tried::GivenUp(format!(
                        "launched: the prompt {prompt} of the session {session} is not sent: a stop is kept before it, which only a prompt of the person takes away"
                    )),
                    Ok(true) => self.steer(
                        session,
                        Steered::Prompt {
                            text: text.clone(),
                            prompt: prompt.clone(),
                        },
                        "prompt",
                        &mut false,
                    ),
                    Err(error) => Tried::Unanswered(format!(
                        "launched: the prompt of the session {session} is not sent yet: a stop kept before it is not removed: {error}"
                    )),
                }
            }
            What::Interrupt(_) => {
                self.let_go_of_left(session, queue);
                let (tried, is_over) = self.interrupt(session, act.record.event);
                is_left = !is_over;
                tried
            }
            What::Answer(_, answer) => self.answer(session, answer, act.record.event, queue),
            What::Stop(_) | What::EndedLate(_) => {
                if matches!(act.what, What::Stop(_)) {
                    self.keeps_again(session, &act);
                }
                let before = queue.ended;
                let tried = self.stop(session, &act, queue);
                if queue.ended && !before {
                    // Only the stream is waited for from now on.
                    queue.again.pause = LOOK_FIRST;
                }
                if !queue.ended && !matches!(tried, Tried::Done | Tried::Goes(_)) {
                    at_holding(&self.shared, session, |holding| holding.ending = false);
                }
                tried
            }
            What::NotBegun(_) => self.not_begun(session, &act),
            What::Cut(_) => self.cut(session, &act, queue),
            What::GivenUp(_) => self.gives_up(session, &act, queue),
            What::Launch(..) => Tried::Done,
        };
        if is_left {
            act.pending = None;
        }
        let now = counted.now();
        match tried {
            Tried::Done => {
                if matches!(act.what, What::Answer(..)) {
                    let mut said_of = self.said_of.lock().unwrap_or_else(PoisonError::into_inner);
                    said_of.remove(&(session, act.record.event));
                }
                self.unkept(&act);
                if stop.is_some() {
                    // Each other stop of the session asked for what is done.
                    queue.acts.retain(|other| {
                        // A launch that was cut is settled by the stop.
                        let ends = matches!(other.what, What::NotBegun(_));
                        if !ends {
                            self.unkept(other);
                        }
                        ends
                    });
                }
                queue.next(now);
            }
            Tried::GivenUp(words) => {
                if !sent_before(&act) && self.is_new(session, &act, &words) {
                    self.diagnostics.say(words);
                }
                self.lets_go(session, &act);
                self.unkept(&act);
                queue.next(now);
            }
            Tried::Withheld(words) => {
                // One that the session took at an earlier try was used by the person since.
                if !sent_before(&act) {
                    if self.is_new(session, &act, &words) {
                        self.diagnostics.say(words);
                    }
                    let (stops, are_kept) = match self.stops_given_back(session, &act) {
                        Ok(given_back) => given_back,
                        Err(error) => {
                            queue.acts.push_front(act);
                            self.say_once(
                                queue,
                                format!(
                                    "launched: whether a stop of the session {session} was taken back by the prompt that is not sent is not known yet: {error}; it is looked at again"
                                ),
                            );
                            return queue.again.after(counted.now(), AGAIN_LONGEST);
                        }
                    };
                    if !are_kept {
                        // Its file stays, so that the next start gives the stop back where this part does not do it.
                        act.pending = None;
                    }
                    for stop in stops.into_iter().rev() {
                        queue.acts.push_front(stop);
                    }
                }
                self.unkept(&act);
                queue.next(now);
            }
            // What nobody knows yet of a rotation that was given up holds nothing else back.
            Tried::Goes(_) if gives_up(&act) && !queue.acts.iter().all(gives_up) => {
                queue.acts.push_back(act);
                queue.next(now);
            }
            Tried::Goes(longest) => {
                queue.acts.push_front(act);
                queue.since = None;
                queue.again.after(now, longest);
            }
            Tried::Unanswered(words)
                if stop.is_some() && self.is_to_be_given_up(session, &act, queue) =>
            {
                self.diagnostics.say(format!(
                    "{words}; the rotation is given up, and the session goes on"
                ));
                act.what = What::GivenUp(session);
                queue.acts.push_front(act);
                queue.next(now);
            }
            Tried::Unanswered(words) => {
                let runs_on = stop.is_some() && self.not_stopped(session, act.record.event, queue);
                // The bound counts from when the harness of a stopped session was last not known to be gone.
                let since = *queue.since.get_or_insert(began);
                if runs_on {
                    queue.since = None;
                }
                let tried = now.saturating_sub(since);
                if runs_on || tried < self.shared.given.keeper.act_most {
                    let words = format!("{words}; it is tried again");
                    let is_new = self.is_new(session, &act, &words);
                    queue.acts.push_front(act);
                    if is_new {
                        self.say_once(queue, words);
                    }
                    self.interrupt_ahead(session, queue);
                    return queue.again.after(counted.now(), AGAIN_LONGEST);
                }
                if stop.is_some() && !queue.ended && !queue.keeper_ended {
                    queue.keeper_ended = self.ends_keeper(session, tried);
                    if queue.keeper_ended {
                        // The next try takes the session as one whose keeper is gone.
                        queue.acts.push_front(act);
                        queue.since = None;
                        queue.again = Again::default();
                        return queue.again.after(counted.now(), AGAIN_LONGEST);
                    }
                }
                let tried = tried / 1000;
                if stop.is_some()
                    || matches!(
                        act.what,
                        What::NotBegun(_) | What::Cut(_) | What::EndedLate(_)
                    )
                {
                    self.diagnostics.say(format!(
                        "{words}; it was tried for {tried} s, and is left to the next start of the daemon"
                    ));
                    // Until then the person may work in the session.
                    self.shared.unsettled().remove(&session);
                    if stop.is_some() {
                        at_holding(&self.shared, session, |holding| {
                            holding.calls_off(CalledOff::Left);
                        });
                        queue.acts.clear();
                    }
                } else {
                    // How long it was tried differs each time, and is no reason of its own.
                    let reason = format!("{words}; it is given up");
                    if !sent_before(&act) && self.is_new(session, &act, &reason) {
                        self.diagnostics.say(format!(
                            "{words}; it was tried for {tried} s, and is given up, though a try whose line is still on its way may yet reach the session"
                        ));
                    }
                    if let What::Answer(_, answer) = &act.what {
                        answer.tell(answer.left());
                    }
                    self.lets_go(session, &act);
                    self.unkept(&act);
                }
                queue.next(now);
            }
        }
    }

    /// Lets go of each prompt that the ended threads of the session `session` left, as its turn is interrupted:
    /// who interrupts it wants none of them to begin.
    fn let_go_of_left(&self, session: SessionId, queue: &mut Queue) {
        let left = std::mem::take(&mut queue.left);
        for act in self.kept_of(session, &left.twice) {
            self.interrupted(session, &act);
        }
        queue.acts.retain(|act| {
            !left.again.contains(&act.record.event) || !self.interrupted(session, act)
        });
    }

    /// Tries each interrupt of `queue`, whose first command waits, once and ahead of it, and lets go of what
    /// was left as an interrupt that is first does. Where that takes the command that waits, nothing is counted
    /// yet of the one that is first then.
    fn interrupt_ahead(&self, session: SessionId, queue: &mut Queue) {
        let first = |queue: &Queue| queue.acts.front().map(|act| act.record.event);
        let waits = first(queue);
        let stopped = queue
            .acts
            .iter()
            .any(|act| matches!(act.what, What::Stop(_)));
        let (interrupts, others): (VecDeque<Act>, VecDeque<Act>) = std::mem::take(&mut queue.acts)
            .into_iter()
            .partition(|act| matches!(act.what, What::Interrupt(_)));
        queue.acts = others;
        for mut act in interrupts {
            let kept = self.kept(act.record.event);
            if stopped {
                self.not_done(session, &act, "the session is stopped first");
            } else if kept == Some(true) {
                self.let_go_of_left(session, queue);
                let (tried, is_over) = self.interrupt(session, act.record.event);
                if let Tried::GivenUp(words) = tried {
                    self.diagnostics.say(words);
                }
                if is_over {
                    self.unkept(&act);
                }
            } else {
                if kept.is_none() {
                    // The next start finds out whether the log holds it, and tells of it.
                    act.pending = None;
                }
                self.not_done(session, &act, "its record is not known to be kept");
            }
        }
        if first(queue) != waits {
            queue.next(queue.again.at);
        }
    }

    /// The command `act` of the session `session`, which a stop goes ahead of, is not done, for this
    /// reason ([`Worker::not_done`]). A launch that the stop passes over never begins, and one that did not
    /// begin has a run that is still to end, so what is left of either is given back.
    fn passed(&self, session: SessionId, act: Act, why: &str) -> Option<Act> {
        if matches!(act.what, What::Launch(..)) {
            self.diagnostics.say(format!(
                "launched: the launch of the session {session} is not sent: {why}"
            ));
        }
        act.left()
            .map_err(|act| self.not_done(session, &act, why))
            .ok()
    }

    /// The commands of `events` that are kept in the folder of the session `session`, in the order in which
    /// they were recorded.
    fn kept_of(&self, session: SessionId, events: &BTreeSet<EventId>) -> Vec<Act> {
        if events.is_empty() {
            return Vec::new();
        }
        let mut kept = self.kept_in(session);
        kept.retain(|act| events.contains(&act.record.event));
        kept
    }

    /// Every command that is kept in the folder of the session `session`, in the order in which they were
    /// recorded.
    fn kept_in(&self, session: SessionId) -> Vec<Act> {
        holding(&self.shared, session).map_or_else(Vec::new, |held| {
            pending_in(&held.folder, session, &self.diagnostics)
        })
    }

    /// Lets go of the command `act`, which an ended thread of the session `session` left, as the turn of the
    /// session is interrupted after it, where it is a prompt, and says whether it is one. A stop that the
    /// prompt of a person took back goes with it, or a later start would end the session.
    fn interrupted(&self, session: SessionId, act: &Act) -> bool {
        let What::Prompt(_, _, _, person) = act.what else {
            return false;
        };
        if person && let Err(error) = self.stops_given_up(session, act, true) {
            self.diagnostics.say(format!(
                "launched: a stop of the session {session} that a later prompt took back is still kept ({error}), and the next start of the daemon does it"
            ));
        }
        self.not_done(session, act, "its turn is interrupted first");
        true
    }

    /// Says that the command `act` of the session `session` is not done, for this reason, and keeps
    /// it no longer. Of a prompt that the session took before the daemon went it says nothing.
    fn not_done(&self, session: SessionId, act: &Act, why: &str) {
        if sent_before(act) {
            return self.unkept(act);
        }
        let what = match &act.what {
            What::Prompt(_, _, prompt, _) => format!("the prompt {prompt}"),
            What::Interrupt(_) => "the interrupt".into(),
            What::Answer(_, answer) => {
                let words = answer.words(why);
                if self.is_new(session, act, &words) {
                    self.diagnostics.say(words);
                }
                answer.tell(Outcome::NotReached);
                return self.unkept(act);
            }
            What::Stop(_) => "the stop".into(),
            What::Launch(..) => "the launch".into(),
            // It is no command, and stays kept until its ends are recorded.
            What::NotBegun(_) | What::Cut(_) | What::GivenUp(_) | What::EndedLate(_) => return,
        };
        self.diagnostics.say(format!(
            "launched: {what} of the session {session} is not sent: {why}"
        ));
        self.lets_go(session, act);
        self.unkept(act);
    }

    /// Tells the control that the session `session` is not given the prompt `act` any more, where it is one. One that
    /// the session took already is its own.
    fn lets_go(&self, session: SessionId, act: &Act) {
        if let What::Prompt(_, _, prompt, _) = &act.what
            && !sent_before(act)
            && let Some(holding) = holding(&self.shared, session)
        {
            let reach = Reach::new(holding.kept.reach);
            self.control.lets_go(&reach, prompt);
        }
    }

    /// Takes away each stop of the session `session` that is kept from before the prompt `act`, as
    /// one left at its bound is, so that no start of the part ends a session that the person used
    /// since, and says so. Until the prompt is over its file tells of it, and steer off gives it back
    /// ([`Worker::stops_given_back`]). Where no `person` asked for the prompt it takes none away, and gives false
    /// where there is one. What the person was told of a rotation that was given up goes as well, and what is kept of it
    /// once it can end the session no more.
    fn stops_given_up(&self, session: SessionId, act: &Act, person: bool) -> io::Result<bool> {
        let Some((pending, folder)) = act
            .pending
            .as_ref()
            .and_then(|pending| Some((pending, pending.parent()?)))
        else {
            return Ok(true);
        };
        let before = places_in(folder)
            .into_iter()
            .map(|(_, path)| path)
            .take_while(|path| path != pending);
        for path in before {
            let (event, given_up) = match pending_at(&path) {
                Ok(Pending::Stop { .. }) if !person => return Ok(false),
                Ok(Pending::Stop { event }) => (event, None),
                Ok(Pending::GivenUp { event, at, .. }) if person => (event, Some(at)),
                _ => continue,
            };
            // What the person was told of that stop goes with it, and first, so that no try leaves it behind.
            if let Some(holding) = holding(&self.shared, session) {
                let over = (self.writer).stop_over(session, holding.kept.agent, act.record.event);
                over.map_err(|error| io::Error::other(error.to_string()))?;
            }
            if let Some(at) = given_up {
                let now = self.clock.now();
                if now <= until(at, self.shared.given.keeper.act_most) {
                    keep_given_up(&path, event, now, true)?;
                } else {
                    fs::remove_file(&path)?;
                }
                continue;
            }
            if self.is_of_a_rotation(event) {
                // No session begins behind it any more, so it is never given back.
                match fs::remove_file(&path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    _ => {}
                }
            } else {
                let by = Some(act.record.event);
                rewritten(&path, &Pending::TakenBack { event, by })?;
            }
            self.diagnostics.say(format!(
                "launched: the stop of the session {session} is given up: the person prompted the session after it"
            ));
            // The session that waits finds the stop gone.
            at_holding(&self.shared, session, |holding| holding.onward = None);
        }
        Ok(true)
    }

    /// Gives back the stops of the session `session` that the prompt `act` of a person went ahead of, in their order, since
    /// steer off keeps that prompt from the session: a stop makes things safer, and is not lost to what turns steer off. It
    /// says as well whether each is kept as a stop. One that is not is done all the same.
    ///
    /// # Errors
    ///
    /// Where the system does not say now whether there is one.
    fn stops_given_back(&self, session: SessionId, act: &Act) -> io::Result<(Vec<Act>, bool)> {
        let (mut stops, mut are_kept) = (Vec::new(), true);
        // The prompt of any other actor goes ahead of no stop.
        let prompt = act
            .pending
            .as_deref()
            .filter(|_| matches!(act.what, What::Prompt(.., true)));
        let before = prompt.map(stops_before).transpose()?.unwrap_or_default();
        for (path, stop) in before.stand {
            let event = stop.event();
            let kept = match stop {
                Pending::TakenBack { .. } => rewritten(&path, &Pending::Stop { event }),
                _ => Ok(()),
            };
            are_kept &= kept.is_ok();
            let but = kept.map_or_else(
                |error| format!(", though it is not kept for a next start: {error}"),
                |()| String::new(),
            );
            self.diagnostics.say(format!(
                "launched: the stop of the session {session} is done after all, since the prompt after it is not sent{but}"
            ));
            stops.push(Act {
                record: Recorded { event },
                what: What::Stop(session),
                pending: Some(path),
            });
        }
        Ok((stops, are_kept))
    }

    /// Records that the launch of the session `session`, kept as `act` says, did not begin: by the end
    /// `lost` of the session, since the log has no kind for it, with the words in the daemon's log, and by the
    /// end `not_started` of the run that the launch opened. A session that the person stopped meanwhile has its
    /// end already, and its run ends all the same. A run that another launch joined meanwhile goes on, since the
    /// end of a run that Hive made stands for good, whatever its sessions do. The job that writes the ends looks
    /// for both, so that nothing is recorded between the look and the ends.
    ///
    /// Where a keeper made the stream of the session, its harness may have run, and a hook of it that still waits may say
    /// that the session started. So the end of the run is then left to the thread that looks for that ([`Unstarted`]),
    /// which says as well where the words of the harness stand.
    fn not_begun(&self, session: SessionId, act: &Act) -> Tried {
        let not_yet = |why: String| {
            Tried::Unanswered(format!(
                "launched: that the launch of the session {session} did not begin is not recorded yet: {why}"
            ))
        };
        let Some(path) = &act.pending else {
            return Tried::Done;
        };
        let launching = match launching_at(path) {
            Ok(launching) => launching,
            Err(why) => return not_yet(why),
        };
        let ran = (launching.harness_id.as_ref())
            .map(|harness_id| hive_claude::launch::folder(&self.sessions, harness_id))
            .filter(|folder| !absent(&folder.join(STREAM)));
        let run_end = launching.run_end.filter(|_| ran.is_none());
        let unstarted = |folder: &Path, wrote| {
            let _ = self.ender.unstarted.send(Some(EndedUnstarted {
                session,
                folder: folder.to_owned(),
                code: None,
                wrote,
                failed: true,
            }));
        };
        // The last that is written. An earlier daemon recorded it, and was killed before it removed the file.
        match self.kept(run_end.unwrap_or(launching.end)) {
            Some(true) => {
                if let Some(folder) = &ran {
                    unstarted(folder, false);
                }
                return Tried::Done;
            }
            Some(false) => {}
            None => return not_yet("whether the log holds it is not known".into()),
        }
        match self.ends_launch(&launching, run_end, (ran.is_some(), false)) {
            Ok(wrote) => {
                if let Some(folder) = &ran {
                    unstarted(folder, wrote == Some(true));
                } else {
                    self.diagnostics.say(format!(
                        "launched: the session {session} was recorded as launched and never began; its end is recorded"
                    ));
                }
                Tried::Done
            }
            Err(why) => not_yet(why),
        }
    }

    /// Writes the ends of the launch `launching` that did not begin: that of its session, where it has none, and that of its
    /// run under the id `run_end`, where that goes on for nobody else. It says whether it wrote that of the session.
    /// `None` where `unless_it_works` is set and the log says that the session works ([`works`]): it writes nothing then.
    /// Where no harness of it can have run, as `may_have_run` says, the end of the session stands right behind the record of
    /// the launch, whenever it is written (`ending.rs`).
    ///
    /// # Errors
    ///
    /// Why they are not recorded.
    fn ends_launch(
        &self,
        launching: &Launching,
        run_end: Option<EventId>,
        (may_have_run, unless_it_works): (bool, bool),
    ) -> Result<Option<bool>, String> {
        let session_ended = EventFields {
            id: launching.end,
            at: self.clock.now(),
            node: launching.node,
            source: Source::Hive,
            run: Some(launching.run),
            agent: Some(launching.agent),
            session: Some(launching.session),
            turn: None,
            actor: None,
            data: Data::SessionEnded(Ended {
                cause: EndCause::Lost {},
                harness_id: None,
            }),
        };
        let run_ended = run_end.map(|id| EventFields {
            id,
            agent: None,
            session: None,
            data: Data::RunEnded(run::Ended {
                outcome: RunOutcome::NotStarted,
            }),
            ..session_ended.clone()
        });
        let (run, agent) = (launching.run, launching.agent);
        let (session, launch) = (launching.session, launching.event);
        let found = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
        let finds = Arc::clone(&found);
        let written = self.writer.write(Box::new(move |writing| {
            let (mut ended, mut over, mut at_work) = (false, false, false);
            let (mut recorded, mut processes) = (None, Processes::default());
            let mut read = Ok(());
            writing.view(&mut |reader| {
                read = each_stored(reader, &Scope::Session(session), &mut |stored| {
                    at_work |= unless_it_works && works(&stored.event);
                    if let ReadEvent::Read(event) = &stored.event {
                        ended |= matches!(event.data, Data::SessionEnded(_));
                        processes.takes(event);
                        // What a session with which Hive goes on did before says nothing of this launch, and neither
                        // does the prompt that stands before its record.
                        if event.id == launch {
                            recorded = Some(event.at);
                            (ended, at_work) = (false, false);
                        }
                    }
                })
                .and_then(|()| {
                    // Another agent joined it, or it has its end already, as after a stop.
                    each_event(reader, &Scope::Run(run), &mut |event| {
                        over |= matches!(event.data, Data::RunEnded(_))
                            || matches!(event.data, Data::AgentStarted(_))
                                && event.agent != Some(agent);
                    })
                });
            });
            read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
            finds.0.store(at_work, Ordering::SeqCst);
            if at_work {
                return Ok(());
            }
            let own = match recorded {
                Some(recorded) if !may_have_run => Own::NeverBegan(recorded),
                _ => Own::Ran(session_ended.at),
            };
            let at = (processes.end(own, session_ended.id)).filter(|_| !ended);
            finds.1.store(at.is_some(), Ordering::SeqCst);
            let texts = [
                at.map(|at| EventFields {
                    at,
                    ..session_ended
                }),
                run_ended.filter(|_| !over),
            ]
            .into_iter()
            .flatten()
            .map(text_of)
            .collect::<Result<Vec<String>, StoreError>>()?;
            if texts.is_empty() {
                return Ok(());
            }
            writing.writer().append(texts).map(|_| ())
        }));
        written.map_err(|error| error.to_string())?;
        let (at_work, wrote) = &*found;
        Ok((!at_work.load(Ordering::SeqCst)).then(|| wrote.load(Ordering::SeqCst)))
    }

    /// Settles a launch that the end of a daemon cut once the keeper of its session had started, kept as `act` says. The
    /// brief is the first prompt of a session. Where its harness was given none, it waits for words that nobody sends any
    /// more: the brief is not sent late, since the person may have launched the same again since. So the launch did not
    /// begin, and the session is ended, unless it works or may do so ([`Worker::ends_idle`]): its ends are recorded, the log
    /// of the daemon says it, the person is told ([`Write::not_briefed`]), and the harness is ended last.
    ///
    /// Once its end stands under the id of the launch, the rest is done whatever came after it. So a daemon that is killed
    /// in between leaves the rest to the next start, and a prompt that waits behind this act is not given to a session that
    /// is over. Each daemon that has a part in it says it once.
    fn cut(&self, session: SessionId, act: &Act, queue: &mut Queue) -> Tried {
        let Some(path) = &act.pending else {
            return Tried::Done;
        };
        let launching = match launching_at(path) {
            Ok(launching) => launching,
            Err(why) => return not_settled(session, &why),
        };
        let Some(harness_id) = &launching.harness_id else {
            return Tried::Done;
        };
        let folder = hive_claude::launch::folder(&self.sessions, harness_id);
        if let Err(error) = self.shared.calls_off(session, &folder) {
            let why = format!(
                "a keeper of it may begin still, since the system does not let it be called off: {error}"
            );
            return not_settled(session, &why);
        }
        match self.kept(launching.end) {
            Some(true) => {}
            Some(false) => {
                // Its keeper went on its way, so no harness of it ever ran, and nobody else writes its end.
                if keeper_is_gone(&folder) && absent(&folder.join(STREAM)) {
                    return self.not_begun(session, act);
                }
                if let Err(tried) = self.ends_idle(&launching, harness_id, &folder, queue) {
                    return tried;
                }
            }
            None => return not_settled(session, "whether the log holds its end is not known"),
        }
        let words = format!(
            "launched: a daemon ended while it launched the session {session}, before the session had its brief, so the session is ended; to start it again, give the brief once more in the folder of its project: {AGAIN}"
        );
        self.say_new(&mut queue.said_of_cut, words);
        let mut brief = None;
        let read = {
            let reader = self.reader.lock();
            let reader = reader.unwrap_or_else(PoisonError::into_inner);
            each_event(&**reader, &Scope::Run(launching.run), &mut |event| {
                match &event.data {
                    Data::AgentStarted(started) if event.agent == Some(launching.agent) => {
                        brief.clone_from(&started.brief);
                    }
                    // A later generation starts from a document, and no longer from the brief of its agent.
                    Data::SessionLaunched(launched) if event.id == launching.event => {
                        if let Some(carry) = &launched.carry {
                            brief = Some(carry.body.clone());
                        }
                    }
                    _ => {}
                }
            })
        };
        if let Err(error) = read {
            return not_settled(session, &format!("the log does not read: {error}"));
        }
        let told = self.writer.not_briefed(NotBriefed {
            session,
            run: launching.run,
            agent: launching.agent,
            launch: launching.event,
            brief,
        });
        if let Err(error) = told {
            return not_settled(session, &format!("the person is not told: {error}"));
        }
        let ended = (folder.to_str()).map_or(Ok(()), |process| self.spawn.end(process));
        if let Err(error) = ended {
            return not_settled(session, &format!("its harness is not ended: {error}"));
        }
        Tried::Done
    }

    /// Writes the ends of the launch `launching` that the end of a daemon cut, where its session, which has `folder`, waits
    /// for its brief and does nothing.
    ///
    /// It may work: the person may have used it since, where this was not settled in time and was left to a later start, a
    /// hook of the profile may have given it words of its own, and nobody took what it did while no daemon ran. So it is
    /// ended only where all is known of it. One goes on that was given any prompt, whose stream or log holds a turn or a
    /// prompt, whose keeper is gone, or whose keeper refuses the ask, as one of an earlier build does. Such a one may wait
    /// for its brief for ever, so the log says how to stop it where nobody knows that it had a prompt. A keeper that runs
    /// and does not answer is asked again, and so is the log while a hook of the session is still on its way to it. The
    /// spool is looked at before the log, which a hook reaches before it leaves the spool.
    ///
    /// # Errors
    ///
    /// What the try came to where they are not written: the session goes on, or is looked at again.
    fn ends_idle(
        &self,
        launching: &Launching,
        harness_id: &ExternalId,
        folder: &Path,
        queue: &mut Queue,
    ) -> Result<(), Tried> {
        let session = launching.session;
        let goes_on = |why: &str| {
            self.diagnostics.say(format!(
                "launched: a daemon ended while it launched the session {session}, {why}, so it goes on; where it does nothing, hive steer stop {session} ends it"
            ));
            Err(Tried::Done)
        };
        let not_yet = |why: &str| Err(not_settled(session, why));
        match was_prompted(folder) {
            Ok(false) => {}
            Ok(true) => return Err(Tried::Done),
            Err(_) if keeper_is_gone(folder) => return Err(Tried::Done),
            Err(error) if error.kind() == io::ErrorKind::Other => {
                return goes_on(&format!(
                    "and its keeper does not say whether the session had its brief ({error})"
                ));
            }
            Err(error) => return not_yet(&format!("its keeper does not answer: {error}")),
        }
        if let Some(why) = at_work_in(folder) {
            return goes_on(&format!("before the session had its brief, and {why}"));
        }
        let harness = self.shared.given.declaration.harness.as_str();
        match waits_in(&self.home, harness, session, harness_id, || {}) {
            Ok(false) => {}
            // What waited as the daemon started reaches the log within a moment, so the first look says nothing of it.
            Ok(true) if !std::mem::replace(&mut queue.looked, true) => {
                return Err(Tried::Goes(AGAIN_FIRST));
            }
            Ok(true) => return not_yet("a hook of it is not in the log yet"),
            Err(error) => return not_yet(&format!("the spool does not read: {error}")),
        }
        match self.ends_launch(launching, launching.run_end, (true, true)) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => goes_on(
                "before the session had its brief, and the log holds a prompt or a turn of it",
            ),
            Err(why) => not_yet(&why),
        }
    }

    /// Says `words` of the first command of `queue`, where they are not what was last said of it.
    fn say_once(&self, queue: &mut Queue, words: String) {
        self.say_new(&mut queue.said, words);
    }

    /// Says `words` where they are not what `said` holds, which holds them then.
    fn say_new(&self, said: &mut Option<String>, words: String) {
        if said.as_ref() != Some(&words) {
            self.diagnostics.say(words.clone());
            *said = Some(words);
        }
    }

    /// Whether `words` were not said yet of the act `act` of the session `session`, where that is an answer: the
    /// daemon hands an answer that did not arrive again, about once a minute, for as long as its request
    /// waits. What is said of any other act is new.
    fn is_new(&self, session: SessionId, act: &Act, words: &str) -> bool {
        if !matches!(act.what, What::Answer(..)) {
            return true;
        }
        let mut said_of = self.said_of.lock().unwrap_or_else(PoisonError::into_inner);
        let said = said_of.entry((session, act.record.event)).or_default();
        said.insert(words.to_owned())
    }

    /// Removes the file in which `act` was kept, where it was, and before that of a prompt of the person those of the
    /// stops that it took back. A launch is under way no more then: its harness is recorded, or the log holds that it did
    /// not begin. That a rotation was given up is kept on, since its session may still end by it.
    fn unkept(&self, act: &Act) {
        if let What::GivenUp(_) = act.what {
            return;
        }
        if let What::Launch(..) | What::NotBegun(_) | What::Cut(_) = act.what {
            self.shared.is_settled(act.what.session());
            self.shared.unsettled().remove(&act.what.session());
        }
        let Some(pending) = &act.pending else {
            return;
        };
        let files = match act.what {
            What::Prompt(.., true) => files_of(pending),
            _ => Ok(vec![pending.clone()]),
        };
        let removed = files.and_then(|files| {
            (files.iter()).try_for_each(|path| match fs::remove_file(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            })
        });
        if let Err(error) = removed {
            self.diagnostics.say(format!(
                "launched: a command done is still kept in {} ({error}), and the next start does it again",
                pending.display()
            ));
        }
    }

    /// Whether the log holds `event` once the writer kept what came before this call, and `None`
    /// where the writer or the log does not tell.
    fn kept(&self, event: EventId) -> Option<bool> {
        self.writer.write(Box::new(|_| Ok(()))).ok()?;
        self.reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(uuid::Uuid::from_bytes(*event.as_bytes()))
            .ok()
            .map(|stored| stored.is_some())
    }

    /// Whether the session that a launch takes over from left its folder: the part holds it no more, which it
    /// does until its tree ended and its stream was taken to its end. A stop that is done removes what is
    /// kept of the session under the lock of the part, so one whose file alone is gone was taken away. A
    /// part that shut holds nothing, which says nothing of the session.
    fn left(&self, after: &After) -> Preceding {
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let holds = (running.as_ref()).map(|running| running.held.contains_key(&after.session));
        Preceding::of(holds, after.off.get().copied(), !absent(&after.stop))
    }

    /// Launches a session and holds it. What reaches the session is known before its keeper
    /// starts: the harness's id that the launch gives, the folder of that id and the version that
    /// the control tests, which the program must report for the launch to start. It is kept in the
    /// session's folder first, so that a daemon killed at any step after leaves the session to its
    /// next start, and a folder that is there already refuses the launch (the module doc). That of a
    /// session with which Hive goes on is there where Hive ran it before, and was cleared before the
    /// record ([`Shared::makes_room`]). False where the launch did not begin and left nothing that may run.
    fn launch(&self, launch: Launch, mut kept: Kept, how: &How, start: EventId) -> bool {
        let session = kept.session;
        let failed = |why: String| {
            self.diagnostics.say(format!(
                "launched: the launch of the session {session} failed: {why}"
            ));
            false
        };
        let tested = match self.control.installed() {
            Ok(tested) => tested,
            Err(error) => return failed(error.to_string()),
        };
        let harness_id = match id_of(&launch) {
            Ok(harness_id) => harness_id,
            Err(error) => return failed(error.to_string()),
        };
        let folder = hive_claude::launch::folder(&self.sessions, &harness_id);
        let has_room = matches!(how, How::InItsPlace(_)) && is_cleared(&folder);
        if !has_room && !absent(&folder) {
            return failed(format!(
                "its folder {} is there already, so it would be another session's",
                folder.display()
            ));
        }
        let Some(process) = folder.to_str() else {
            return failed("its folder is no text, which its reach must be".into());
        };
        let reach = serde_json::to_string(&Held {
            session: harness_id.reported().into_owned(),
            version: tested.version().as_str().to_owned(),
            process: process.to_owned(),
        });
        kept.reach = match reach {
            Ok(reach) => reach,
            Err(error) => return failed(error.to_string()),
        };
        // It may read many files, so it comes before the question that is asked last.
        if let Some(profiles) = &self.shared.given.seams.profile
            && let Err(error) = profiles.still(&launch)
        {
            return failed(error.to_string());
        }
        // This waits for the turn at what the log says, so it comes before the question that is asked last too.
        if let How::InItsPlace(left) = how
            && let Err(why) = self.shared.stands_still(session, left)
        {
            return failed(why);
        }
        // Asked last, and before anything is kept, so that what the person took back meanwhile holds.
        if !self.shared.lets_command() {
            return failed("the daemon lets no launch begin now".into());
        }
        // The account first, so that a session that is kept has it.
        let account = account(&launch.placement).cloned();
        let limits = Limits {
            account: account.clone(),
            taken: 0,
        };
        let kept_there = (limits.keep(&folder))
            .and_then(|()| super::conversation::keep(&folder, &launch.profile))
            .and_then(|()| keep(&folder, &kept));
        if let Err(error) = kept_there {
            return failed(format!("what reaches it is not kept: {error}"));
        }
        // Held from here on, so that the context of observation answers the session's tree from
        // its first line; a command that names it meanwhile is done after the launch, on this
        // thread.
        let mut holding = Holding {
            process: Nth::next(),
            kept,
            folder,
            account,
            tested: Some(tested.clone()),
            stopped: false,
            harness: None,
            ending: false,
            coming: BTreeSet::new(),
            onward: None,
        };
        self.hold(holding.clone());
        let sink = SessionSink::new(
            &holding,
            &self.shared,
            &self.open,
            &self.clock,
            &self.diagnostics,
        );
        // By the event that records the launch, which the next start of the daemon knows from what is kept of it.
        if let Some(process) = holding.folder.to_str() {
            self.spawn.names(process, start);
        }
        let starts = || match how {
            How::Anew => self.control.launch(launch, &tested, sink),
            How::InItsPlace(_) => {
                let (from, fork) = (harness_id, false);
                let resume = CarryOver::Resume { launch, from, fork };
                self.control.carry(resume, &tested, sink)
            }
            How::Next { how, .. } => {
                let next = CarryOver::Fresh { launch, how: *how };
                self.control.carry(next, &tested, sink)
            }
        };
        match by_steer(self.shared.lets.get(), session, starts) {
            Ok(launched) if launched.reach.as_str() != holding.kept.reach => {
                launched.reach.as_str().clone_into(&mut holding.kept.reach);
                if let Err(error) = keep(&holding.folder, &holding.kept) {
                    self.diagnostics.say(format!(
                        "launched: the reach of the session {session} is not kept for the next start of the daemon: {error}"
                    ));
                }
                // What the commands said of it meanwhile stays.
                let _ = self
                    .shared
                    .still(&holding, |held| held.kept = holding.kept.clone());
                knows_harness(&self.shared, &holding);
                true
            }
            Ok(_) => {
                knows_harness(&self.shared, &holding);
                true
            }
            Err(error) => {
                let why = match met_by(&error) {
                    Some(met) if NotLet::is(met) => "the daemon lets no launch begin now".into(),
                    _ => error.to_string(),
                };
                failed(why);
                self.ends_by_itself(&holding);
                // Held on where a keeper or a tree of it may be left: its hooks are still those of a session
                // that Hive launched, and a stop has to reach it.
                let may_be_left = self.may_be_left(session, &holding.folder);
                if may_be_left {
                    knows_harness(&self.shared, &holding);
                } else {
                    // Its keeper is gone, where there was one, and nothing that it started runs.
                    self.shared.beginning().insert(session, Begins::NotYet);
                    self.forgets(&holding);
                }
                may_be_left
            }
        }
    }

    /// Writes how the harness of the session of `holding` ended, whose launch failed since it did, as one that ends
    /// within a moment does. Its follower tells that by what the part holds, which lets go of the session next.
    fn ends_by_itself(&self, holding: &Holding) {
        let Some(process) = holding.folder.to_str() else {
            return;
        };
        let (_open, pause) = mpsc::channel::<()>();
        for _ in 0..TELLS_MOST {
            let is_open = self.open.load(Ordering::SeqCst);
            if !is_open || self.spawn.given(process) != Some(Gave::Following) {
                break;
            }
            let _ = pause.recv_timeout(std::time::Duration::from_millis(LOOK_FIRST));
        }
        if let Some(code) = self.spawn.code_of(process) {
            // Where the log does not take it, the thread that writes the ends tries on, and so does `not_begun`.
            let _ = self.ender.end(holding, code, self.clock.now());
        }
    }

    /// Holds its session as `holding` says.
    fn hold(&self, holding: Holding) {
        let running = self.shared.running.lock();
        let mut running = running.unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = running.as_mut() {
            running.held.insert(holding.kept.session, holding);
        }
    }

    /// Lets go of the process of `of` ([`Sessions::forgets`]).
    fn forgets(&self, of: &Holding) {
        let running = self.shared.running.lock();
        let mut running = running.unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = running.as_mut() {
            running.held.forgets(of);
        }
    }

    /// Whether a keeper or a tree of a launch of the session `session` that failed may be left: its `folder` holds a reach
    /// or a record of a tree. The session is held on then, and the next start takes it up or ends what is left.
    fn may_be_left(&self, session: SessionId, folder: &Path) -> bool {
        let may_be_left = claim::is_on_its_way(folder)
            || !absent(&folder.join(REACH))
            || !absent(&folder.join(TREE));
        if may_be_left {
            self.diagnostics.say(format!(
                "launched: the session {session} whose launch failed is kept, since a keeper or a tree of it may be left in {}; a stop ends it, and the next start of the daemon takes it up or ends what is left",
                folder.display()
            ));
        }
        may_be_left
    }

    /// The session `session` as the part holds it, and `None` where it holds it no more, since the
    /// session ended. A part that shut holds nothing, which says nothing of the session: the command
    /// is not done, and what is kept of it is left to the next start.
    fn held(&self, session: SessionId) -> Result<Option<Holding>, Tried> {
        let holding = holding(&self.shared, session);
        if holding.is_none() && !self.open.load(Ordering::SeqCst) {
            return Err(Tried::Goes(AGAIN_FIRST));
        }
        Ok(holding)
    }

    /// Steers the session `session`. A keeper that is there and did not answer is asked again. The
    /// keeper that says that it wrote the id of the prompt before got it at an earlier try. `went` says afterwards whether
    /// it went out and the keeper did not say that it is written.
    fn steer(&self, session: SessionId, steer: Steered, what: &str, went: &mut bool) -> Tried {
        let steer = match steer {
            Steered::Prompt { text, prompt } => Steer::Prompt { text, prompt },
            Steered::Interrupt => Steer::Interrupt,
        };
        let not_sent = |why: &str| {
            Tried::GivenUp(format!(
                "launched: the {what} of the session {session} is not sent: {why}"
            ))
        };
        let holding = match self.held(session) {
            Ok(Some(holding)) => holding,
            Ok(None) => return not_sent("the session ended"),
            Err(shut) => return shut,
        };
        // It was recorded before the session said so.
        if matches!(steer, Steer::Prompt { .. }) && holding.has_spent() {
            return not_sent("the session has spent what its budget left it");
        }
        let Some(tested) = &holding.tested else {
            return not_sent("its version is not tested");
        };
        let reach = Reach::new(holding.kept.reach.clone());
        // An interrupt only takes away, so it asks nobody.
        let lets = (self.shared.lets.get()).filter(|_| !matches!(steer, Steer::Interrupt));
        match by_steer(lets, session, || self.control.steer(&reach, steer, tested)) {
            Ok(()) => Tried::Done,
            Err(error) if met_by(&error).is_some_and(NotLet::is) => Tried::Withheld(format!(
                "launched: the {what} of the session {session} is not sent: the daemon lets no prompt into a session now"
            )),
            Err(ControlError::Gone) if absent(&holding.folder.join(REACH)) => {
                not_sent("the session no longer runs")
            }
            Err(error) => match kind_of(&error) {
                Some(io::ErrorKind::AlreadyExists) => Tried::Done,
                // The keeper refused. A tell of it that does not read refuses nothing: it is asked again,
                // and says whether it wrote the line.
                Some(io::ErrorKind::Other) if !met_by(&error).is_some_and(Untold::is) => {
                    Tried::GivenUp(format!(
                        "launched: the {what} of the session {session} failed: {error}"
                    ))
                }
                Some(_) if met_by(&error).is_some_and(Untold::is) => {
                    *went = true;
                    Tried::Unanswered(format!(
                        "launched: the {what} of the session {session} went to its keeper, which has not said that it is written, so it may still arrive: {error}"
                    ))
                }
                Some(_) => Tried::Unanswered(format!(
                    "launched: the {what} of the session {session} is not sent yet: {error}"
                )),
                None if matches!(error, ControlError::Gone) => Tried::Unanswered(format!(
                    "launched: the {what} of the session {session} is not sent yet: its keeper closed the connection"
                )),
                None => Tried::GivenUp(format!(
                    "launched: the {what} of the session {session} failed: {error}"
                )),
            },
        }
    }

    /// Gives the session `session` the answer `answer`, which `record` records, and tells what became of
    /// it. It is sent only once the stream was read as far as it goes now, so that a request which the
    /// session closed since takes nothing. A keeper that is there and did not answer is asked again: it
    /// writes one answer to a request, and names the record of the one that it wrote.
    fn answer(
        &self,
        session: SessionId,
        answer: &Answer,
        record: EventId,
        queue: &mut Queue,
    ) -> Tried {
        let call = answer.call.reported().into_owned();
        let ended = |answered: Outcome, why: &str| {
            let words = answer.words(why);
            answer.tell(answered);
            Tried::GivenUp(words)
        };
        let again = |why: &str| {
            Tried::Unanswered(if answer.may_have_reached() {
                format!(
                    "launched: whether the answer to the call {call} reached the session {session} is not known yet: {why}"
                )
            } else {
                format!(
                    "launched: the answer to the call {call} of the session {session} is not sent yet: {why}"
                )
            })
        };
        let holding = match self.held(session) {
            Ok(Some(holding)) => holding,
            Ok(None) => return ended(Outcome::Gone, "the session ended"),
            Err(shut) => return shut,
        };
        let Some(tested) = &holding.tested else {
            return ended(Outcome::NotReached, "its version is not tested");
        };
        match read_to_its_end(&self.spawn, &holding) {
            Some(true) => {}
            Some(false) => {
                queue.again.pause = LOOK_FIRST;
                return again("the stream of the session is not read again yet");
            }
            None => {
                return ended(
                    Outcome::NotReached,
                    "the stream of the session is read no more",
                );
            }
        }
        // The answer that the session was given to this call, told as the first of two.
        let given = |by: EventId| {
            self.answered
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert((session, call.clone()), by);
            if by == record {
                // Told first: of an answer whose request ended before anything was told, nobody would know whether it
                // arrived. Where the daemon stops in between, the next one hears it from the keeper again.
                answer.tell(Outcome::Reached);
                if !matches!(answer.judged, Judged::No) {
                    self.allowed(session, &holding, answer, tested);
                }
                return Tried::Done;
            }
            answer.tell(Outcome::AlreadyAnswered(by));
            Tried::GivenUp(format!(
                "launched: the answer to the call {call} of the session {session} is not sent: the session was given the answer {by} before"
            ))
        };
        // The last question before the line goes out, so that what the person changed while the answer waited
        // for its keeper or for the stream holds.
        let lets = self.shared.lets_answer(record);
        answer
            .is_withheld
            .store(lets != Some(true), Ordering::SeqCst);
        match lets {
            Some(true) => {}
            Some(false) => return ended(Outcome::Withheld, "the daemon does not let it go now"),
            None => return again("whether the daemon lets it go is not known yet"),
        }
        let reach = Reach::new(holding.kept.reach.clone());
        let answers = || {
            let (judged, by) = (&answer.judged, record.to_string());
            (self.control).answer_permission(&reach, &answer.call, judged, tested, &by)
        };
        let error = match by_steer(self.shared.lets.get(), session, answers) {
            Ok(()) => return given(record),
            Err(error) if met_by(&error).is_some_and(NotLet::is) => {
                answer.is_withheld.store(true, Ordering::SeqCst);
                return ended(Outcome::Withheld, "the daemon does not let it go now");
            }
            Err(error) => error,
        };
        let error = match error {
            ControlError::Gone => {
                let before = self
                    .answered
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&(session, call.clone()))
                    .copied();
                return match before {
                    Some(by) => given(by),
                    None if absent(&holding.folder.join(REACH)) => {
                        ended(Outcome::Gone, "the session no longer runs")
                    }
                    None => ended(Outcome::Gone, "no call of that id waits for an answer"),
                };
            }
            ControlError::Harness(why) if why.is::<AsksAQuestion>() => {
                return ended(Outcome::AsksAQuestion, &why.to_string());
            }
            ControlError::Harness(why) if why.is::<ShownAnother>() => {
                return ended(Outcome::ShownAnother, &why.to_string());
            }
            ControlError::Harness(why) if why.is::<HoldsASecret>() => {
                return ended(Outcome::HoldsASecret, &why.to_string());
            }
            error => error,
        };
        let Some(met) = met_by(&error) else {
            return ended(Outcome::NotReached, &error.to_string());
        };
        match met.kind() {
            io::ErrorKind::AlreadyExists => {
                let by = met
                    .get_ref()
                    .and_then(|inner| inner.downcast_ref::<WrittenBefore>())
                    .and_then(|before| before.by.as_deref()?.parse().ok());
                match by {
                    Some(by) => given(by),
                    // No answer of the part goes out without its record.
                    None => {
                        answer.out.store(true, Ordering::SeqCst);
                        ended(Outcome::Unknown, "its request was answered by no record")
                    }
                }
            }
            // A tell that does not read says nothing of the answer, whatever kind its error has.
            io::ErrorKind::Other if !Untold::is(met) => {
                ended(Outcome::NotReached, &error.to_string())
            }
            _ => {
                if Untold::is(met) {
                    answer.out.store(true, Ordering::SeqCst);
                }
                again(&error.to_string())
            }
        }
    }

    /// Keeps that the call of `answer` may run, since the session `session` was given that yes, or the words of
    /// the person to its question. The harness says so itself only as the call ends, and the session would show
    /// until then as one that waits. Where it cannot be kept, that end says it.
    fn allowed(&self, session: SessionId, holding: &Holding, answer: &Answer, tested: &Tested) {
        let reach = Reach::new(holding.kept.reach.clone());
        let Some(observed) = self.control.allowed(&reach, &answer.call, tested) else {
            return;
        };
        if observed.events.is_empty() {
            return;
        }
        if let Err(error) = self.shared.given.intake.take(session, observed) {
            self.diagnostics.say(format!(
                "launched: the session {session} was given the answer to its call {}, and that the call may run is not kept ({error}); the session shows as waiting until the call ends",
                answer.call.reported()
            ));
        }
    }

    /// Interrupts the session `session` as the event `by` records it, which is asked once. Where that did not reach the
    /// session, or nobody knows whether it did, the person is told while the harness runs or may run
    /// ([`Write::not_interrupted`]), and one that reached it takes away what was told of an earlier one. It says as well
    /// whether the interrupt is over: it arrived, the person was told, or nothing of the session goes on. Of one that is
    /// not, since the part shut meanwhile or the log did not take it, the next start tells.
    fn interrupt(&self, session: SessionId, by: EventId) -> (Tried, bool) {
        let mut went = false;
        let tried = match self.steer(session, Steered::Interrupt, "interrupt", &mut went) {
            Tried::Unanswered(words) => Tried::GivenUp(format!(
                "{words}; it is not tried again, since a late one would cut a later turn"
            )),
            tried => tried,
        };
        let arrived = matches!(tried, Tried::Done);
        // A part that shut holds nothing any more, which says nothing of the session.
        let Ok(held) = self.held(session) else {
            return (tried, arrived);
        };
        let Some(held) = held.filter(|held| harness_of(held) != Found::Gone) else {
            return (tried, true);
        };
        // What an earlier daemon left is older than this one, so nobody is told of it any more.
        for (_, path) in self.shared.cut().remove(&session).unwrap_or_default() {
            let _ = fs::remove_file(path);
        }
        let (run, agent) = (held.kept.run, held.kept.agent);
        let told = if arrived {
            self.writer.interrupt_over(session, agent, by)
        } else {
            self.writer.not_interrupted(NotInterrupted {
                session,
                run,
                agent,
                interrupt: by,
                became: if went {
                    Became::MayArrive
                } else {
                    Became::NotSent
                },
            })
        };
        let is_over = arrived || told.is_ok();
        if let Err(why) = told {
            self.diagnostics.say(format!(
                "launched: what became of the interrupt of the session {session} is not told to the person: {why}"
            ));
        }
        (tried, is_over)
    }

    /// Looks at the harness of the session `session`, whose stop was not carried out, and says whether it may run. The hub
    /// is told what it finds after each try ([`Write::not_stopped`]), as of the last stop whose record is kept, also where
    /// this thread does not have it yet, or of `by` where there is no other: a session that runs is none that ended. It is
    /// told each time, since an end may have been written meanwhile, as by the hook of a harness that says that it ends and runs on, and it
    /// writes nothing twice. Where the harness is gone, the stop stands as the
    /// end, and what the person was told goes: what is left of the stop is the keeper's, and the daemon's log says it.
    fn not_stopped(&self, session: SessionId, by: EventId, queue: &mut Queue) -> bool {
        if queue.ended {
            return false;
        }
        let Ok(Some(held)) = self.held(session) else {
            return false;
        };
        // A later stop counts once its record is kept. That of `by` is, since it was tried.
        let later = queue.acts.iter().rev();
        let later = later.filter(|act| matches!(act.what, What::Stop(_)));
        let mut later = later.map(|act| act.record.event);
        let mut stop = later.find(|stop| self.kept(*stop) == Some(true));
        if stop.is_none() {
            stop = stop_meant(&held.folder).filter(|stop| self.kept(*stop) == Some(true));
        }
        let stop = stop.unwrap_or(by);
        let found = harness_of(&held);
        let harness = match found {
            Found::Runs(process) => Harness::Runs(process),
            Found::Unknown(process) => Harness::Unknown(process),
            Found::Gone => {
                if queue.settled != Some(stop) {
                    match self.ender.settles(&held, stop) {
                        Ok(()) => queue.settled = Some(stop),
                        Err(why) => self.untold(session, queue, &why),
                    }
                }
                return false;
            }
        };
        // The person is told that it was not ended, so nothing begins behind it.
        let _ = (self.shared).still(&held, |held| held.calls_off(CalledOff::RunsOn));
        match self.tells(&held, stop, (harness, found)) {
            Ok(_) => queue.untold = None,
            Err(why) => self.untold(session, queue, &why),
        }
        true
    }

    /// Tells the hub that `stop` did not end the process of `of`, whose harness was `found` as `harness` says, and says
    /// whether that held still as the writer took the job: the part may have let the session go by then, or its harness may
    /// have ended.
    ///
    /// # Errors
    ///
    /// Why what was written is not kept.
    fn tells(
        &self,
        of: &Holding,
        stop: EventId,
        (harness, found): (Harness, Found),
    ) -> Result<bool, String> {
        let kept = &of.kept;
        let session = kept.session;
        let told = NotStopped {
            session,
            run: kept.run,
            agent: kept.agent,
            stop,
            harness,
        };
        let (open, shared, of) = (Arc::clone(&self.open), Arc::clone(&self.shared), of.clone());
        let held = Arc::new(AtomicBool::new(false));
        let holds = Arc::clone(&held);
        let still = move || {
            let is_so = open.load(Ordering::SeqCst)
                && (shared.held_still(&of))
                    .is_some_and(|held| !held.stopped && harness_of(&held) == found);
            holds.store(is_so, Ordering::SeqCst);
            is_so
        };
        let written = self.writer.not_stopped(told, Box::new(still));
        written.map_err(|error| error.to_string())?;
        Ok(held.load(Ordering::SeqCst))
    }

    /// Whether the stop `act` of the session `session`, of which a try failed, is that of a rotation that is given up now:
    /// the harness runs or may run, and nobody stopped the session since. Who did wants it ended. Such a stop is read from
    /// what is kept: one that was recorded during the try did not reach this thread yet.
    fn is_to_be_given_up(&self, session: SessionId, act: &Act, queue: &Queue) -> bool {
        let by = act.record.event;
        let is_stopped = |held: &Holding| {
            let stop = stop_meant(&held.folder).filter(|stop| *stop != by);
            stop.is_some_and(|stop| self.kept(stop) != Some(false))
        };
        !queue.ended
            && self.is_of_a_rotation(by)
            && holding(&self.shared, session)
                .is_some_and(|held| harness_of(&held) != Found::Gone && !is_stopped(&held))
    }

    /// Gives up the rotation whose stop `act` was to end the session `session`: keeps that in the place of the stop, has the
    /// next session not begin, and tells the hub, which takes the end back where the harness runs. It is done once the hub
    /// was told that, and not asked for again at the next start then. Where nobody knows whether the harness runs, the end
    /// stands, and it is looked at again until that is known, or until a person prompts the session. The keeper is asked for
    /// nothing, and of a rotation with a stop after it the hub writes nothing.
    fn gives_up(&self, session: SessionId, act: &Act, queue: &mut Queue) -> Tried {
        let held = match self.held(session) {
            Ok(Some(held)) => held,
            Ok(None) => return Tried::Done,
            Err(shut) => return shut,
        };
        let Some(path) = &act.pending else {
            return Tried::Done;
        };
        if let Ok(Pending::GivenUp { told: true, .. }) = pending_at(path) {
            return Tried::Done;
        }
        let by = act.record.event;
        let keeps = |told| {
            let kept = keep_given_up(path, by, self.clock.now(), told);
            kept.map_err(|error| error.to_string())
        };
        let given_up = keeps(false);
        // The person is told that the session was not ended, so nothing begins behind it.
        let _ = (self.shared).still(&held, |held| held.calls_off(CalledOff::RunsOn));
        let found = harness_of(&held);
        let told = given_up.and_then(|()| match found {
            // Its end may have been written before this was kept, and then nobody was told that no session begins.
            Found::Gone => {
                let ended = self.ender.end_of_given_up(&held);
                ended.map(|()| Tried::Done)
            }
            Found::Runs(process) => {
                match self.tells(&held, by, (Harness::Runs(process), found))? {
                    true => keeps(true).map(|()| Tried::Done),
                    false => Ok(Tried::Goes(AGAIN_FIRST)),
                }
            }
            Found::Unknown(process) => {
                let told = self.tells(&held, by, (Harness::Unknown(process), found))?;
                Ok(Tried::Goes(if told { AGAIN_LONGEST } else { AGAIN_FIRST }))
            }
        });
        told.unwrap_or_else(|why| {
            self.untold(session, queue, &why);
            Tried::Goes(AGAIN_LONGEST)
        })
    }

    /// Ends the keeper of the session `session`, whose harness is gone and which took no stop for `tried` milliseconds,
    /// where the process of its id started when it recorded of itself, and says whether it did. Such a keeper holds
    /// nothing of the session any more, and the part would hold the session for as long as it hangs.
    fn ends_keeper(&self, session: SessionId, tried: u64) -> bool {
        let held = holding(&self.shared, session).filter(|held| harness_of(held) == Found::Gone);
        let Some((keeper, record)) =
            held.and_then(|held| Some((keeper_in(&held.folder)?, held.harness?)))
        else {
            return false;
        };
        let ended = end_keeper(keeper, &record);
        if ended {
            self.diagnostics.say(format!(
                "launched: the harness of the session {session} is gone, and its keeper, the process {keeper}, took no stop for {} s; the keeper is ended",
                tried / 1000
            ));
        }
        ended
    }

    /// Says that the hub does not know yet what became of the stop of the session `session`, for this reason.
    fn untold(&self, session: SessionId, queue: &mut Queue, why: &str) {
        self.say_new(
            &mut queue.untold,
            format!(
                "launched: what became of the stop of the session {session} is not told to the person yet: {why}"
            ),
        );
    }

    /// Ends what the keeper of the session of `holding` left of its tree, where that keeper surely runs no more, as the
    /// start of the part does. A keeper that ended after it removed the record of the tree and before it removed its reach
    /// left nothing. `None` where the keeper may run, or the harness may still run after an end that an earlier
    /// try sent, and otherwise whether the harness is gone: on Linux and macOS the end counts after the call returned.
    fn ends_left(&self, holding: &Holding, queue: &mut Queue) -> Option<bool> {
        let folder = &holding.folder;
        if !keeper_is_gone(folder) {
            return None;
        }
        let left = self.shared.ends_left_tree(holding, &*self.clock)?;
        if let Some(words) = left.words {
            self.say_new(&mut queue.said_of_left, words);
        }
        let is_first = !queue.killed;
        queue.killed |= left.ended;
        if left.forget {
            return Some(true);
        }
        (left.ended && is_first).then_some(false)
    }

    /// Writes again what the part knows of the session `session`, which the stop `act` is to end, where the folder
    /// of the session went with all of that while its harness runs or may run: what the part keeps of it, the record of
    /// its tree and that stop. The stop then ends the harness by the record that the part held, and a daemon that starts
    /// before that does so too. Without a stop nothing is written, since a start ends a harness that no keeper answers
    /// for.
    fn keeps_again(&self, session: SessionId, act: &Act) {
        let gone = |held: &Holding| {
            [KEPT, TREE]
                .iter()
                .all(|name| absent(&held.folder.join(name)))
        };
        let held = holding(&self.shared, session).filter(gone);
        let Some((held, record)) = held.and_then(|held| Some((held.clone(), held.harness?))) else {
            return;
        };
        if looked_at(&record) == Found::Gone {
            return;
        }
        let written = || {
            let bytes = serde_json::to_vec(&record).map_err(io::Error::other)?;
            crate::daemon::home::write_own_file(&held.folder, TREE, &bytes)?;
            let place = act.pending.as_deref();
            if let Some((folder, name)) =
                place.and_then(|path| Some((path.parent()?, path.file_name()?.to_str()?)))
            {
                let stop = Pending::Stop {
                    event: act.record.event,
                };
                let bytes = serde_json::to_vec(&stop).map_err(io::Error::other)?;
                crate::daemon::home::write_own_file(folder, name, &bytes)?;
            }
            // Last, since a start holds the session by it.
            keep(&held.folder, &held.kept)
        };
        self.diagnostics.say(match written() {
            Ok(()) => format!(
                "launched: the folder of the session {session} was removed while its harness ran; what the part knows of the session is written there again, so that the stop ends that harness"
            ),
            Err(error) => format!(
                "launched: the folder of the session {session} was removed while its harness ran, and what the part knows of the session is not written there again: {error}"
            ),
        });
    }

    /// Stops the session `session`, as the event of `act` records it, takes its stream to its end, and holds it no
    /// more once that stop stands in the log as its end. The same lets go of one that ended by a rotation which was given up
    /// ([`What::EndedLate`]): that end stands already, and what the person was told of it stays. `queue` says whether an earlier try stopped it. A session whose version the declaration does not test, as
    /// after an update of the harness, is ended through the spawn: its keeper ends its tree whatever
    /// the harness's version. What a keeper that is gone left of the tree is ended here ([`Worker::ends_left`]). A
    /// session that the part no longer holds was given to its end and
    /// forgotten, and nothing of it is left to stop.
    fn stop(&self, session: SessionId, act: &Act, queue: &mut Queue) -> Tried {
        let by = act.record.event;
        // Another process may be in its place by now.
        if let What::EndedLate(of) = &act.what
            && self.shared.held_still(of).is_none()
        {
            return Tried::Done;
        }
        let holding = match self.held(session) {
            Ok(Some(holding)) => holding,
            Ok(None) => return Tried::Done,
            Err(shut) => return shut,
        };
        let Ok(held) = serde_json::from_str::<Held>(&holding.kept.reach) else {
            return Tried::GivenUp(format!(
                "launched: the stop of the session {session} failed: its reach does not read"
            ));
        };
        let reach = Reach::new(holding.kept.reach.clone());
        if !queue.ended {
            if let Err(error) = self.shared.calls_off(session, &holding.folder) {
                return Tried::Unanswered(format!(
                    "launched: the stop of the session {session} is not done yet: a keeper of it may begin still, since the system does not let it be called off: {error}"
                ));
            }
            let stopped = match &holding.tested {
                Some(tested) => self.control.stop(&reach, tested),
                None => self
                    .spawn
                    .end(&held.process)
                    .map_err(|error| ControlError::Harness(Box::new(error))),
            };
            let mut ended = false;
            if let Err(error) = stopped {
                match self.ends_left(&holding, queue) {
                    Some(true) => ended = true,
                    Some(false) => return Tried::Goes(AGAIN_FIRST),
                    None => {
                        return Tried::Unanswered(format!(
                            "launched: the stop of the session {session} is not done yet: {error}"
                        ));
                    }
                }
            }
            // The keeper removes its record once it ended the whole tree. A harness that the part knows and that runs on
            // all the same is no ended one, and a folder that is gone as a whole tells of no end.
            ended |= match &holding.harness {
                Some(held) => looked_at(held) == Found::Gone,
                None => !absent(&holding.folder),
            };
            if !ended {
                return Tried::Unanswered(format!(
                    "launched: the stop of the session {session} is not done yet: its harness may still run"
                ));
            }
            queue.ended = true;
            let _ = self.shared.still(&holding, |held| held.stopped = true);
        }
        // The stream is given to its end before the session is let go. A session that never had one
        // was stopped before its first line.
        if !absent(&holding.folder.join(STREAM)) {
            let short = self
                .shared
                .short
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&session);
            match self.spawn.given(&held.process) {
                Some(Gave::Whole) if !short => {}
                Some(Gave::Following) => return Tried::Goes(AGAIN_FIRST),
                // No follower gives it, or a line of it was not kept: it is taken here, from its
                // first byte.
                None | Some(Gave::Broken | Gave::Whole) => {
                    let sink = SessionSink::new(
                        &holding,
                        &self.shared,
                        &self.open,
                        &self.clock,
                        &self.diagnostics,
                    );
                    let read = reattached(&self.shared, &self.control, &reach, &sink);
                    match read {
                        Err(ControlError::Gone) => {
                            if let Err(why) = sink.whole() {
                                return Tried::Unanswered(format!(
                                    "launched: the session {session} is stopped, and a line of its stream is not kept yet: {why}"
                                ));
                            }
                        }
                        Ok(()) => return Tried::Goes(AGAIN_FIRST),
                        Err(error) => {
                            return Tried::Unanswered(format!(
                                "launched: the session {session} is stopped, and its stream is not taken to its end yet: {error}"
                            ));
                        }
                    }
                }
            }
        }
        // What the session did after the record of the stop took the end of that record back, or a hook of its
        // harness told another, or Hive took it back since the harness ran on.
        // A stop of the person after the rotation is what the end was meant to be, also where this thread does not have it
        // yet.
        let meant = stop_meant(&holding.folder).filter(|stop| self.kept(*stop) == Some(true));
        let stands = meant.is_none() && matches!(act.what, What::EndedLate(_));
        let settled = if stands {
            Ok(())
        } else {
            self.ender.settles(&holding, meant.unwrap_or(by))
        };
        if let Err(why) = settled {
            return Tried::Unanswered(format!(
                "launched: the session {session} is stopped, and its end is not recorded yet: {why}"
            ));
        }
        let mut running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // A part that shut took none of the lines given since: the next start takes them.
        if !self.open.load(Ordering::SeqCst) {
            return Tried::Goes(AGAIN_FIRST);
        }
        if let Some(running) = running.as_mut() {
            running.held.forgets(&holding);
        }
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(answered, _), _| *answered != session);
        self.said_of
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(answered, _), _| *answered != session);
        Tried::Done
    }
}

/// Whether `act` is a prompt that its session took already, as one that an earlier daemon sent before
/// it was killed: the harness gives each prompt back on its stream under its id.
fn sent_before(act: &Act) -> bool {
    let What::Prompt(_, _, prompt, _) = &act.what else {
        return false;
    };
    act.pending
        .as_deref()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .is_some_and(|folder| took(folder, prompt))
}

/// Whether the stream of the session in `folder` holds the prompt of the id `prompt`.
fn took(folder: &Path, prompt: &ExternalId) -> bool {
    let Ok(stream) = fs::File::open(folder.join(STREAM)) else {
        return false;
    };
    let prompt = prompt.reported();
    let taken = the_prompt(&prompt);
    io::BufRead::split(io::BufReader::new(stream), b'\n')
        .map_while(Result::ok)
        .filter_map(|line| String::from_utf8(line).ok())
        .any(|line| line.contains(&*prompt) && once(&line).as_deref() == Some(&*taken))
}

/// The kind of the error of the system that the control met, where it met one.
fn kind_of(error: &ControlError) -> Option<io::ErrorKind> {
    met_by(error).map(io::Error::kind)
}

/// The error of the system that the control met, where it met one.
fn met_by(error: &ControlError) -> Option<&io::Error> {
    let ControlError::Harness(error) = error else {
        return None;
    };
    error.downcast_ref::<io::Error>()
}

/// Hands each event of `scope` that reads to `each`, in the order of the log.
pub(super) fn each_event(
    reader: &dyn hive_store::contract::Reader,
    scope: &Scope,
    each: &mut dyn FnMut(&Event),
) -> Result<(), hive_store::contract::ReadError> {
    each_stored(reader, scope, &mut |stored| {
        if let ReadEvent::Read(event) = &stored.event {
            each(event);
        }
    })
}

/// Hands each event of `scope` to `each` as the store holds it, in the order of the log.
pub(super) fn each_stored(
    reader: &dyn hive_store::contract::Reader,
    scope: &Scope,
    each: &mut dyn FnMut(&Stored),
) -> Result<(), hive_store::contract::ReadError> {
    each_after(reader, scope, None, each).map(drop)
}

/// Hands each event of `scope` after the place `after` to `each`, in the order of the log, and gives the last
/// place that it read.
pub(super) fn each_after(
    reader: &dyn hive_store::contract::Reader,
    scope: &Scope,
    mut after: Option<Position>,
    each: &mut dyn FnMut(&Stored),
) -> Result<Option<Position>, hive_store::contract::ReadError> {
    loop {
        let page = reader.read(scope, after.as_ref(), EVENTS_PAGE)?;
        page.entries
            .iter()
            .filter_map(Entry::event)
            .for_each(&mut *each);
        if !page.more || page.until.is_none() || page.until == after {
            return Ok(page.until.or(after));
        }
        after = page.until;
    }
}

/// The turn of the last event of `agent` in `session`, in the order of the log and not of the times, since a
/// clock can be set back. An end of a turn, which can come late from the spool, names it only where nothing
/// else does. `None` where the log names no turn of the agent, as where no hook reached Hive.
fn last_turn(
    reader: &dyn hive_store::contract::Reader,
    session: SessionId,
    agent: AgentId,
) -> Result<Option<TurnId>, hive_store::contract::ReadError> {
    let (mut last, mut ended) = (None, None);
    each_event(reader, &Scope::Session(session), &mut |event| {
        if event.agent == Some(agent) {
            let named = match event.data {
                Data::TurnEnded(_) => &mut ended,
                _ => &mut last,
            };
            *named = event.turn.or(*named);
        }
    })?;
    Ok(last.or(ended))
}

/// What names the turn of a request in a session of which the log names no turn.
const UNTOLD_TURN: &str = "hive-untold";

/// The thread of the part that looks again at the requests of which nobody is told, since the daemon
/// did not hold their calls when their lines were read ([`ClaudeControl::look_again`]).
struct Listener {
    shared: Arc<Shared>,
    control: Arc<ClaudeControl>,
    reader: Box<dyn hive_store::contract::Reader>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    /// The spawn that gives the streams, which knows of each whether it came to its end.
    spawn: Arc<KeeperSpawn>,
    open: Arc<AtomicBool>,
}

/// The id of a call as the daemon's log names it: of one line, and no longer than an id that reads.
fn shown(call: &str) -> String {
    let short = call.chars().take(ExternalId::MAX_LEN);
    short.flat_map(char::escape_debug).collect()
}

/// Whether a session may still wait for an answer: it was not `stopped`, and its stream was not `given` to
/// its end.
fn may_wait(stopped: bool, given: Option<Gave>) -> bool {
    !stopped && given != Some(Gave::Whole)
}

impl Listener {
    /// Sleeps until `told` says that a request waits, and then looks until none does, until the part
    /// shuts.
    fn run(&self, told: &Receiver<()>) {
        while told.recv().is_ok() {
            let (_awake, pauses) = mpsc::channel();
            // How long each request waited, in milliseconds of the pauses.
            let mut waited: BTreeMap<Unheard, u64> = BTreeMap::new();
            let mut pause = LOOKS_FIRST;
            loop {
                if !paused(&*self.clock, pause, &pauses, &self.open) {
                    return;
                }
                let unheard = self
                    .control
                    .look_again(&|session| self.runs(&session.reported()));
                // A part that shuts holds no session any more, which says nothing of what waits in one.
                if !self.open.load(Ordering::SeqCst) {
                    return;
                }
                self.say_unasked();
                let before = std::mem::take(&mut waited);
                for request in unheard {
                    let last = before.get(&request).copied().unwrap_or_default();
                    let now = last.saturating_add(pause);
                    // Asked of the log once in each such time, since it reads the whole session.
                    if last / UNHEARD_MOST < now / UNHEARD_MOST {
                        let raised = self.raise(&request);
                        if raised.is_some() || last < UNHEARD_MOST {
                            self.say(&request, raised);
                        }
                        if raised.is_some() {
                            continue;
                        }
                    }
                    waited.insert(request, now);
                }
                if waited.is_empty() {
                    break;
                }
                // One that is new is looked at soon, whatever the others waited.
                pause = if told.try_iter().count() > 0 {
                    LOOKS_FIRST
                } else {
                    (pause * 2).min(AGAIN_FIRST)
                };
            }
        }
    }

    /// Whether the part holds the session that the harness names `session` and its process may still wait
    /// for an answer: nobody is asked on behalf of one whose stream was given to its end.
    fn runs(&self, session: &str) -> bool {
        named(&self.shared, session).is_some_and(|(holding, ..)| {
            let held = serde_json::from_str::<Held>(&holding.kept.reach);
            held.is_ok_and(|held| may_wait(holding.stopped, self.spawn.given(&held.process)))
        })
    }

    /// Raises `request` without its call, in the last turn of its session, or in one of its own
    /// ([`UNTOLD_TURN`]) where the log names none or does not read. `None` where the control does not raise
    /// it.
    fn raise(&self, request: &Unheard) -> Option<Raised> {
        let (holding, ..) = named(&self.shared, &request.session.reported())?;
        let session = holding.kept.session;
        let last = last_turn(&*self.reader, session, holding.kept.agent).unwrap_or_else(|error| {
            self.diagnostics.say(format!(
                "launched: the turn of the session {session} is not known, since the log does not read: {error}"
            ));
            None
        });
        let turn = last.unwrap_or_else(|| {
            let untold = ExternalId::from_reported(UNTOLD_TURN).expect("a plain word");
            TurnId::derived(session, &untold)
        });
        self.control.raise(request, turn)
    }

    /// Says of each request that closed before the control told anybody of it that nobody was asked, where
    /// the log of its session holds no request of it: a stream that is read again from its start closes
    /// each of its requests again. One that did not name its call is known in the log by nothing, so where
    /// the session has any such request there, nothing is said.
    fn say_unasked(&self) {
        let unasked = std::mem::take(
            &mut *self
                .shared
                .unasked
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for (session, requests) in unasked {
            let (mut asked, mut unnamed) = (BTreeSet::new(), false);
            let read = each_event(&*self.reader, &Scope::Session(session), &mut |event| {
                if let Data::PermissionRequested(requested) = &event.data {
                    match &requested.harness_id {
                        Some(call) => {
                            asked.insert(call.reported().into_owned());
                        }
                        None => unnamed |= event.source == Source::LaunchStream,
                    }
                }
            });
            if let Err(error) = read {
                self.diagnostics.say(format!(
                    "launched: the session {session} closed requests of a permission, and whether anybody was asked is not known, since the log does not read: {error}"
                ));
                continue;
            }
            for (call, names) in requests {
                let known = names && asked.contains(&call) || !names && unnamed;
                if known {
                    continue;
                }
                self.diagnostics.say(format!(
                    "launched: the session {session} waited for the permission of its call {} and waits no longer, and nobody was asked",
                    shown(&call)
                ));
            }
        }
    }

    /// Says that `request` waited for its call in vain, and as what it is `raised` without it.
    fn say(&self, request: &Unheard, raised: Option<Raised>) {
        if let Some((holding, ..)) = named(&self.shared, &request.session.reported()) {
            let session = holding.kept.session;
            let call = shown(&self.shared.given.observing.masked(&request.call));
            self.diagnostics.say(match raised {
                Some(Raised::Named) => format!(
                    "launched: the session {session} waits for the permission of its call {call}, which the daemon does not hold; the person is asked by what the stream of the session says"
                ),
                Some(Raised::Unread) => format!(
                    "launched: the session {session} waits for the permission of a call whose id or tool does not read; the person is told, and no answer of theirs reaches it from here"
                ),
                None => format!(
                    "launched: the session {session} waits for the permission of its call {}, which the daemon does not hold; nobody was asked, and the request is looked at again until the daemon holds the call",
                    shown(&call)
                ),
            });
        }
    }
}

/// An end of a session that stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Stands {
    /// Its event.
    end: EventId,
    /// Whether it came by a rotation that was given up.
    is_late: bool,
}

/// The end of a session that a follower was told of: what the part held of the process that ended, the exit code of the
/// harness where the keeper told one ([`super::keeper::Tell::Ended`]), and when it was told.
struct Finished {
    of: Holding,
    code: Option<i32>,
    seen: Timestamp,
    /// Goes with this once the end is written ([`Running::unwritten`]).
    _unwritten: Arc<()>,
}

/// Has `done` do what is to be done for each of `before` and for each that `told` gives, until that gives none as the
/// part shuts. One that is not done yet, or not for the reason that `done` gives as its error, is tried again after a
/// pause that grows, while the others go on. The first such reason of each is handed to `says`.
pub(super) fn until_done<T>(
    told: &Receiver<Option<T>>,
    before: Vec<T>,
    clock: &dyn Clock,
    done: impl Fn(&T) -> Result<bool, String>,
    says: impl Fn(&T, String),
) {
    let mut counted = Counted::new(clock);
    let begins = |at| Again {
        at,
        ..Again::default()
    };
    let mut waiting: Vec<(T, Again, bool)> = (before.into_iter())
        .map(|one| (one, begins(0), false))
        .collect();
    loop {
        let next = waiting.iter().map(|(_, again, _)| again.at).min();
        let told = match next {
            None => told.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(next) => {
                let left = AGAIN_PACE.min(next.saturating_sub(counted.now()));
                told.recv_timeout(std::time::Duration::from_millis(left))
            }
        };
        let now = counted.now();
        match told {
            Ok(Some(one)) => waiting.push((one, begins(now), false)),
            Ok(None) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        waiting.retain_mut(|(one, again, said)| {
            if again.at > now {
                return true;
            }
            match done(one) {
                Ok(true) => return false,
                Ok(false) => {}
                Err(why) => {
                    if !std::mem::replace(said, true) {
                        says(one, why);
                    }
                }
            }
            again.after(now, AGAIN_LONGEST);
            true
        });
    }
}

/// What writes the end of a session that ended by itself, and of a stopped one whose recorded end stands no more.
#[derive(Clone)]
struct Ender {
    /// Where the end of a session that never started is told ([`Unstarted`]).
    unstarted: Sender<Option<EndedUnstarted>>,
    shared: Arc<Shared>,
    writer: Arc<dyn Write>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    open: Arc<AtomicBool>,
}

impl Ender {
    /// Writes each end that a follower tells of, until `told` gives none as the part shuts. One that the log does
    /// not take is tried again after a pause, while the others go on, and is left to the next start of the part
    /// where this one shuts first.
    fn run(&self, told: &Receiver<Option<Finished>>) {
        let ended = |finished: &Finished| {
            self.end(&finished.of, finished.code, finished.seen)
                .map(|()| true)
        };
        until_done(told, Vec::new(), &*self.clock, ended, |finished, why| {
            self.diagnostics.say(format!(
                "launched: the end of the session {} is not recorded yet ({why}); it is tried again",
                finished.of.kept.session
            ));
        });
    }

    /// Writes the end of the process of `of`, whose harness ended with this exit code, where it gave one. It writes none
    /// where another process is in its place ([`Sessions::still`]), which would read as ended while it runs. It
    /// writes none where an end of the session stands, which the job looks for itself: the stop of the person,
    /// the end that a hook told, or the one of an earlier try. Where the last of them is a stop that stands no
    /// more and no person prompted the session after it, the end is that stop again. So it is while a stop is
    /// kept that nobody took back ([`stop_meant`]), also where the session was resumed since: the hook of a
    /// session that was stopped as it started comes as a resume. An end of another cause does not stand then,
    /// since the harness that Hive stops tells one by its hook, and the stop is written after it. The end is at
    /// `seen`, when the part saw it, and a loss at the last time that the session showed life: that of its launch,
    /// where the log holds no start of it. Where no stop is meant and a process of the person is in the session, the
    /// end stands before the start of that one, or none is written where the log holds it already (`ending.rs`): the
    /// watch of the processes sees when that one ends.
    ///
    /// Where the keeper went without a word on its harness (`code` is `None`), it writes nothing before that harness is
    /// gone, and gives an error, so that it is asked again: a session whose harness runs did not end, whether a stop is
    /// meant or not. Such a session may have gone on until the look that finds its harness gone, so its end is at the time
    /// of that look, and not at `seen`. A part that shut holds nothing any more, which says nothing of the harness: it
    /// leaves the end to the next start.
    ///
    /// With the end that stands then, whoever wrote it, goes what the person was told of the session ([`Ender::is_over`]),
    /// and what such a keeper left ([`Ender::clears_left`]).
    ///
    /// The job reads the whole session while it holds the writer, once for each end and once more at each start
    /// of the part that still holds the session: 35 ms with 5,000 events, on the store in memory.
    fn end(&self, of: &Holding, code: Option<i32>, seen: Timestamp) -> Result<(), String> {
        let Ok(held) = self.shared.still(of, |held| held.clone()) else {
            return Ok(());
        };
        let kept = &of.kept;
        let meant = held.as_ref().and_then(|held| self.meant(&held.folder));
        let seen = match (code, &held) {
            (Some(_), _) => seen,
            (None, None) if !self.open.load(Ordering::SeqCst) => return Ok(()),
            (None, Some(held)) if harness_of(held) != Found::Gone => {
                return Err(
                    "its keeper went without a word, and its harness runs or may run".into(),
                );
            }
            (None, _) => self.clock.now(),
        };
        let stands = self.end_of(kept, code, seen, meant)?;
        self.is_settled(kept, meant, stands)?;
        if let Some(held) = held.filter(|_| code.is_none()) {
            self.clears_left(&held);
        }
        self.lets_go_late(of, meant, stands);
        Ok(())
    }

    /// What the end of the session in `folder` is meant to be.
    fn meant(&self, folder: &Path) -> Option<Meant> {
        Meant::of(folder, self.shared.given.keeper.act_most)
    }

    /// Writes the end of the session `held`, whose harness is gone and whose rotation was given up, where none stands, and
    /// tells the person of it.
    fn end_of_given_up(&self, held: &Holding) -> Result<(), String> {
        let meant = self.meant(&held.folder);
        let stands = self.end_of(&held.kept, None, self.clock.now(), meant)?;
        self.is_settled(&held.kept, meant, stands)?;
        self.lets_go_late(held, meant, stands);
        Ok(())
    }

    /// Has the thread of the session let the process of `of` go, where the end `stands` of it came by a rotation that was given up,
    /// as `meant` says. The part holds each other session that ended by itself on, and the agent of this one could not go on
    /// in a next session until the next start of the daemon.
    fn lets_go_late(&self, of: &Holding, meant: Option<Meant>, stands: Option<Stands>) {
        let (Some(Meant { by, .. }), Some(Stands { is_late: true, .. })) = (meant, stands) else {
            return;
        };
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = running.as_ref() {
            running.hand(Act {
                record: Recorded { event: by },
                what: What::EndedLate(Box::new(of.clone())),
                pending: None,
            });
        }
    }

    /// Tells the hub what the end `stands` of the session of `kept`, which was `meant` to be that, says of a stop that was
    /// not carried out: what the person was told of it goes. Where that end came by a rotation that was given up, they are
    /// told so in its place, and that no next session began.
    fn is_settled(
        &self,
        kept: &Kept,
        meant: Option<Meant>,
        stands: Option<Stands>,
    ) -> Result<(), String> {
        match (meant, stands) {
            (Some(meant), Some(Stands { is_late: true, .. })) => {
                let told = NotStopped {
                    session: kept.session,
                    run: kept.run,
                    agent: kept.agent,
                    stop: meant.by,
                    harness: Harness::EndedLate,
                };
                let told = self.writer.not_stopped(told, Box::new(|| true));
                told.map_err(|error| error.to_string())
            }
            (Some(Meant { by, until: None }), _) => self.is_over(kept, by),
            (_, Some(stands)) => self.is_over(kept, stands.end),
            (_, None) => Ok(()),
        }
    }

    /// Ends what the keeper of the session of `held`, which went without a word, left of its tree, as the start of the part
    /// does ([`end_left_tree`]), and takes away what that keeper takes away as it ends: the record of the tree, and then its
    /// reach. So the session counts as one that ended by itself, and Hive can go on with it, before the daemon starts again.
    /// It is asked once its harness is gone and its end is in the log.
    fn clears_left(&self, held: &Holding) {
        if !keeper_is_gone(&held.folder) {
            return;
        }
        let Some(left) = self.shared.ends_left_tree(held, &*self.clock) else {
            return;
        };
        if let Some(words) = left.words {
            self.diagnostics.say(words);
        }
        if left.forget {
            self.shared.takes_away(held, &[TREE, REACH]);
        }
    }

    /// Writes the end of the process of `of`, of whose tree nothing runs any more, before it is let go: the stop that is
    /// meant, and otherwise its loss where `lost` says that the log is to have one. False, with nothing written, where the
    /// part holds that process no more: its stop let it go first, or the part shut, which leaves the end to the next start.
    ///
    /// The thread of the session may have found the harness alive just before, and have taken the end back. Once the
    /// session is marked as one that a stop ended it does that no more.
    fn end_of_left(&self, of: &Holding, lost: bool) -> Result<bool, String> {
        let meant = self.meant(&of.folder);
        let marks = |held: &mut Holding| held.stopped |= meant.is_some();
        if !matches!(self.shared.still(of, marks), Ok(Some(()))) {
            return Ok(false);
        }
        if lost || meant.is_some() {
            let stands = self.end_of(&of.kept, None, self.clock.now(), meant)?;
            self.is_settled(&of.kept, meant, stands)?;
        }
        Ok(true)
    }

    /// Has the stop that `by` records stand as the end of the process of `of`, whose harness is gone, and takes away
    /// what the person was told of a stop that was not carried out. It does nothing where another process is in its place.
    fn settles(&self, of: &Holding, by: EventId) -> Result<(), String> {
        if self.shared.still(of, |_| ()).is_err() {
            return Ok(());
        }
        self.end_of(&of.kept, None, self.clock.now(), Some(Meant::stop(by)))?;
        self.is_over(&of.kept, by)
    }

    /// Takes the end that `by` records of the session of `of` back, whose process goes on, by a resume that names nobody, as
    /// that of a stop that was not carried out (`daemon/inbox/unstopped.rs`). False, with nothing written, where a later end
    /// was recorded, and where another process is in its place.
    fn takes_back(&self, of: &Holding, by: EventId) -> Result<bool, String> {
        if self.shared.still(of, |_| ()).is_err() {
            return Ok(false);
        }
        let (kept, now) = (&of.kept, self.clock.now());
        let random = (self.shared.given.entropy.draw())
            .map_err(|_| "the system gave no randomness for its id".to_owned())?;
        let (session, run, agent) = (kept.session, kept.run, kept.agent);
        let (may, told) = mpsc::channel();
        let written =
            self.writer.write(Box::new(move |writing| {
                let (mut last, mut stands, mut read) = (None, false, Ok(()));
                writing.view(&mut |reader| {
                    read = each_event(reader, &Scope::Session(session), &mut |event| match &event
                        .data
                    {
                        Data::SessionEnded(_) => {
                            (last, stands) = (Some((event.id, event.at, event.node)), true);
                        }
                        Data::SessionResumed(_) => stands = false,
                        _ => {}
                    });
                });
                read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
                let Some((_, at, node)) = last.filter(|(id, ..)| *id == by) else {
                    let _ = may.send(false);
                    return Ok(());
                };
                if stands {
                    // Of an end and a resume at one time the end may stand.
                    let least = hive_core::time::Duration::from_millis(1).ok();
                    let after = least.and_then(|least| at.checked_add(least));
                    let resumed = EventFields {
                        id: EventId::new(now, random),
                        at: after.map_or(now, |after| after.max(now)),
                        node,
                        source: Source::Hive,
                        run: Some(run),
                        agent: Some(agent),
                        session: Some(session),
                        turn: None,
                        actor: None,
                        data: Data::SessionResumed(Resumed {
                            rotation: None,
                            placement: None,
                        }),
                    };
                    writing.writer().append(vec![text_of(resumed)?])?;
                }
                let _ = may.send(true);
                Ok(())
            }));
        written.map_err(|error| error.to_string())?;
        Ok(told.try_recv().unwrap_or_default())
    }

    /// Takes away what the person was told of a stop or an interrupt of the session of `kept` that was not carried out,
    /// once the end that `by` records stands. Nothing else in the daemon does, so each end that the part writes or finds
    /// comes here.
    fn is_over(&self, kept: &Kept, by: EventId) -> Result<(), String> {
        let over = self.writer.stop_over(kept.session, kept.agent, by);
        over.map_err(|error| error.to_string())
    }

    /// Writes the end of a session as [`Ender::end`] does, where `meant` says what that is meant to be, if something does.
    /// It gives the end that stands then, if one does.
    fn end_of(
        &self,
        kept: &Kept,
        code: Option<i32>,
        seen: Timestamp,
        meant: Option<Meant>,
    ) -> Result<Option<Stands>, String> {
        let cause = match code {
            Some(0) => EndCause::Closed {},
            Some(..0) if cfg!(unix) => EndCause::Killed {},
            Some(_) => EndCause::Crashed {},
            None => EndCause::Lost {},
        };
        let now = self.clock.now();
        let random = self
            .shared
            .given
            .entropy
            .draw()
            .map_err(|_| "the system gave no randomness for its id".to_owned())?;
        let (session, run, agent) = (kept.session, kept.run, kept.agent);
        let stands = Arc::new(OnceLock::new());
        let found = Arc::clone(&stands);
        // Whether this call wrote the end of a session that never started, or found it.
        let unstarted = Arc::new(OnceLock::new());
        let never = Arc::clone(&unstarted);
        let written = self.writer.write(Box::new(move |writing| {
            let (mut launch, mut ended, mut read) = (None, false, Ok(()));
            let mut last = None;
            let mut stopped = None;
            let mut processes = Processes::default();
            // When Hive last took an end back since the harness ran on (`inbox/unstopped.rs`).
            let mut taken_back = None;
            let mut meant_by = None;
            let mut tree = hive_store::projections::tree::Tree::default();
            writing.view(&mut |reader| {
                read = each_stored(reader, &Scope::Session(session), &mut |stored| {
                    if let ReadEvent::Read(event) = &stored.event {
                        processes.takes(event);
                        match &event.data {
                            Data::SessionLaunched(_) => launch = Some((event.node, event.at)),
                            // Hive goes on with it, which is a launch of it once more.
                            Data::SessionResumed(_) if Mark::of(event) == Some(Mark::Hive) => {
                                launch = Some((event.node, event.at));
                                (ended, last, stopped) = (false, None, None);
                                taken_back = taken_back.max(Some(event.at));
                            }
                            Data::SessionEnded(end) => {
                                (ended, last) = (true, Some(event.id));
                                let by = event.actor.clone().filter(|_| is_a_command(end.cause));
                                stopped = by.map(|actor| (end.cause, actor));
                                if meant.is_some_and(|meant| meant.by == event.id) {
                                    meant_by.clone_from(&stopped);
                                }
                            }
                            // Not by hand: the harness runs under its keeper, and the stop is still meant.
                            // A rotation is given up with that, or taken back.
                            Data::SessionResumed(_) if event.source == Source::Hive => {
                                (ended, taken_back) = (false, taken_back.max(Some(event.at)));
                                stopped.take_if(|(cause, _): &mut (EndCause, _)| {
                                    *cause == (EndCause::Rotated {})
                                });
                            }
                            Data::SessionResumed(_) => stopped = None,
                            Data::SessionPrompted(_)
                                if matches!(event.actor, Some(Actor::Person { .. })) =>
                            {
                                stopped = None;
                            }
                            _ => {}
                        }
                    }
                    tree.apply(stored);
                });
            });
            read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
            // The tree says whether an end stands. It holds no session that the log holds no start of, and
            // nothing went on in such a one.
            let of_agent = tree.sessions(agent);
            let record = of_agent.iter().find(|record| record.id == session);
            let told = record.and_then(|record| record.end.as_ref());
            let launched_at = launch.map_or(seen, |(_, at)| at);
            let seen = match cause {
                EndCause::Lost {} => tree.lost_at(session).unwrap_or(launched_at).min(seen),
                _ => seen,
            };
            // What was given up ends the session for a while alone.
            let ended_at = told.map_or(seen, |end| end.at);
            let meant_by = meant_by.filter(|_| meant.is_some_and(|meant| meant.counts(ended_at)));
            let was_given_up = meant.is_some_and(|meant| meant.until.is_some());
            let is_rotated = told.is_some_and(|end| end.cause == EndCause::Rotated {});
            // The end that is meant stands over one that the harness told, and a stop over the rotation before it.
            let told = told
                .filter(|end| match (&meant_by, end.cause) {
                    (Some((EndCause::Stopped {}, _)), EndCause::Rotated {}) => true,
                    (meant, cause) => meant.is_some() && !is_a_command(cause),
                })
                .map(|end| end.at);
            let stands = told.is_none() && record.map_or(ended, |record| record.end.is_some());
            let is_rotated = is_rotated || (!stands && meant_by.is_some());
            let stopped = meant_by.or(stopped);
            if let Some(last) = last.filter(|_| stands) {
                let _ = found.set(Stands {
                    end: last,
                    is_late: was_given_up && is_rotated,
                });
            }
            let started = record.is_some();
            if stands && !started {
                let _ = never.set(false);
            }
            // A session whose launch the log does not hold has no node to name, and no end to get.
            let (Some((node, _)), false) = (launch, stands) else {
                return Ok(());
            };
            let id = EventId::new(now, random);
            // A stop and a rotation are the word of whoever had the session ended. Each other end is that of the process of
            // Hive alone.
            let at = match &stopped {
                Some(_) => Some(seen),
                None => processes.end(Own::Ran(seen), id),
            };
            let Some(at) = at else {
                // Another process is in the session, and the one of Hive is over by an end that the log holds.
                if let Some(end) = last {
                    let _ = found.set(Stands {
                        end,
                        is_late: false,
                    });
                }
                return Ok(());
            };
            // Of two ends at one time the one of the later id stands, so the stop comes after the end told.
            let after = |told: Timestamp| {
                let least = hive_core::time::Duration::from_millis(1).ok()?;
                told.checked_add(least)
            };
            let at = told
                .max(taken_back)
                .and_then(after)
                .map_or(at, |after| at.max(after));
            let (cause, actor) = match stopped {
                Some((cause, actor)) => (cause, Some(actor)),
                None => (cause, None),
            };
            let end = EventFields {
                id,
                at,
                node,
                source: Source::Hive,
                run: Some(run),
                agent: Some(agent),
                session: Some(session),
                turn: None,
                actor,
                data: Data::SessionEnded(Ended {
                    cause,
                    harness_id: None,
                }),
            };
            writing.writer().append(vec![text_of(end)?])?;
            let _ = found.set(Stands {
                end: id,
                is_late: was_given_up && is_rotated,
            });
            if !started {
                let _ = never.set(true);
            }
            Ok(())
        }));
        written.map_err(|error| error.to_string())?;
        if let Some(wrote) = unstarted.get().copied()
            && let Ok(held) = serde_json::from_str::<Held>(&kept.reach)
        {
            let _ = self.unstarted.send(Some(EndedUnstarted {
                session,
                folder: held.process.into(),
                code,
                wrote,
                failed: false,
            }));
        }
        Ok(stands.get().copied())
    }
}

/// The thread of the part that tells the person of the interrupts that an earlier daemon recorded and said nothing of
/// before it ended ([`INTERRUPTS`]). It sends none.
struct Cut {
    shared: Arc<Shared>,
    writer: Arc<dyn Write>,
    reader: Box<dyn hive_store::contract::Reader>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    open: Arc<AtomicBool>,
}

impl Cut {
    /// Tells of them [`UNHEARD_MOST`] after the start: the hook of a turn that ended while no daemon ran waited in the
    /// spool, and the hub says nothing of an interrupt after which a turn ended.
    fn run(&self, pauses: &Receiver<()>) {
        let left: Vec<SessionId> = self.shared.cut().keys().copied().collect();
        if left.is_empty() || !paused(&*self.clock, UNHEARD_MOST, pauses, &self.open) {
            return;
        }
        for session in left {
            if let Err(why) = self.tells(session) {
                self.diagnostics.say(format!(
                    "launched: that an earlier daemon cut an interrupt of the session {session} is not told to the person: {why}"
                ));
            }
        }
    }

    /// Tells of the last one of the session `session` whose record the log holds, while its harness runs or may run, and
    /// lets go of all of them. Where the log does not read or does not take it, they are left for the next start, or until
    /// a later one of the session is tried. The interrupts stay locked all the while, so that a later one is told after
    /// them.
    fn tells(&self, session: SessionId) -> Result<(), String> {
        let mut cut = self.shared.cut();
        let Some(left) = cut.get_mut(&session) else {
            return Ok(());
        };
        let held = holding(&self.shared, session);
        // A part that shut holds nothing any more, which says nothing of the session.
        if held.is_none() && !self.open.load(Ordering::SeqCst) {
            return Ok(());
        }
        left.sort();
        if let Some(held) = held.filter(|held| harness_of(held) != Found::Gone)
            && let Some(interrupt) = self.last_recorded(left)?
        {
            let told = self.writer.not_interrupted(NotInterrupted {
                session,
                run: held.kept.run,
                agent: held.kept.agent,
                interrupt,
                became: Became::Cut,
            });
            told.map_err(|error| error.to_string())?;
            self.diagnostics.say(format!(
                "launched: the daemon ended before the interrupt of the session {session} was known to arrive; it is not sent again, and the person is told where no turn ended since"
            ));
        }
        for (_, path) in cut.remove(&session).unwrap_or_default() {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    /// The last of `left` whose record the log holds once the writer kept what came before this call: the daemon may have
    /// ended between the file of an interrupt and its record.
    fn last_recorded(&self, left: &[(EventId, PathBuf)]) -> Result<Option<EventId>, String> {
        let written = self.writer.write(Box::new(|_| Ok(())));
        written.map_err(|error| error.to_string())?;
        for (event, _) in left.iter().rev() {
            let stored = self.reader.get(uuid::Uuid::from_bytes(*event.as_bytes()));
            if stored.map_err(|error| error.to_string())?.is_some() {
                return Ok(Some(*event));
            }
        }
        Ok(None)
    }
}

/// The thread of the part that takes up again the sessions that it kept, at its start, each on a thread of its own.
struct Attacher {
    ender: Ender,
    shared: Arc<Shared>,
    control: Arc<ClaudeControl>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    open: Arc<AtomicBool>,
}

/// When the part asks again for a session that it keeps, by the milliseconds that the pauses of
/// its thread counted, and the pause after which it asks the time after.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Again {
    at: u64,
    pause: u64,
}

impl Default for Again {
    fn default() -> Self {
        Self {
            at: 0,
            pause: AGAIN_FIRST,
        }
    }
}

impl Again {
    /// The next ask a pause after `now`, and the pause after it twice as long, up to `longest`.
    fn after(&mut self, now: u64, longest: u64) {
        self.at = now.saturating_add(self.pause.min(longest));
        self.pause = self.pause.saturating_mul(2).min(longest);
    }
}

/// How far the take-up of a session that the part keeps came.
#[derive(Default)]
struct Taking {
    /// When it is asked for again.
    again: Again,
    /// How often its keeper did not answer.
    asked: u32,
    /// Since when its keeper is on its way ([`claim`]).
    comes: Option<Timestamp>,
    /// Where its keeper is gone and its stream was given, so that it waits only for the end of what the keeper left. Its
    /// stream is not given again.
    over: Option<Over>,
}

/// A session whose keeper is gone and whose stream was given.
struct Over {
    /// Whether the log is to have an end of it once its harness is gone: none is written of one that was cut before its
    /// keeper started.
    ends: bool,
    /// Whether its harness is gone and what the keeper left is ended, so that only its end in the log is waited for.
    gone: bool,
    /// What the part last said of it, which it does not say again.
    said: Option<String>,
}

/// A session that the start of the part takes up, and what holds the next process of it back until that is done
/// ([`Running::unwritten`]).
type TakesUp = (Holding, Arc<()>);

impl Attacher {
    /// Takes up each session of `kept` again, each on a thread of its own ([`Attacher::takes`]), so that no session waits
    /// for the keeper of another, however often it is asked for. One to which the system gives no thread has one after a
    /// pause. `pauses` gives nothing, and ends a pause once the part shuts.
    fn run(&self, mut kept: Vec<TakesUp>, pauses: &Receiver<()>) {
        std::thread::scope(|beside| {
            loop {
                kept.retain(|(of, unwritten)| {
                    let (of, unwritten) = (of.clone(), Arc::clone(unwritten));
                    let thread = std::thread::Builder::new().name("hive-launched-take".into());
                    let begun = thread.spawn_scoped(beside, move || {
                        self.takes(&of);
                        drop(unwritten);
                    });
                    begun.is_err()
                });
                if kept.is_empty() || !paused(&*self.clock, AGAIN_FIRST, pauses, &self.open) {
                    return;
                }
            }
        });
    }

    /// Takes up the session of `of` again, and asks for it again after a pause where its keeper did not answer, where
    /// its keeper is gone and its tree may run, and where a fault ended the ask, until it is taken up or forgotten or the
    /// part shuts.
    fn takes(&self, of: &Holding) {
        let (_awake, pauses) = mpsc::channel();
        let mut taking = Taking::default();
        // The milliseconds by the daemon's clock that the pauses of this thread counted.
        let mut now = 0_u64;
        loop {
            let asked = AssertUnwindSafe(|| self.take_up(of, &mut taking));
            let Some(longest) = catch_unwind(asked).unwrap_or(Some(AGAIN_LONGEST)) else {
                return;
            };
            taking.again.after(now, longest);
            let next = taking.again.at;
            if !paused(&*self.clock, next.saturating_sub(now), &pauses, &self.open) {
                return;
            }
            now = next;
        }
    }

    /// Takes up the session of `of` again, which came as far as `taking`, and gives the longest pause after which it
    /// is asked again where it is kept, or `None` where it is taken up, forgotten or no longer held.
    fn take_up(&self, of: &Holding, taking: &mut Taking) -> Option<u64> {
        if !self.open.load(Ordering::SeqCst) {
            return Some(AGAIN_LONGEST);
        }
        // A session no longer held was stopped first.
        let holding = self.shared.held_still(of)?;
        let session = holding.kept.session;
        // The pause after which it would be asked again.
        let pause = taking.again.pause;
        // A session whose harness is gone waits for its end in the log alone, and is shown as one that runs until then: it
        // is asked again within a minute, as one whose keeper did not answer.
        let kept_for_its_tree = |over: &mut Over| {
            let kept = !self.forget(&holding, over);
            kept.then_some(if over.gone {
                AGAIN_LONGEST
            } else {
                AGAIN_TREE_LONGEST
            })
        };
        if let Some(over) = &mut taking.over {
            return kept_for_its_tree(over);
        }
        let comes = self.shared.may_come(session, &holding.folder);
        if comes {
            let now = self.clock.now();
            let since = *taking.comes.get_or_insert(now);
            if now.since(since).map_or(0, |waits| waits.as_millis()) >= claim::COMES_MOST {
                let ended = claim::ends(&holding.folder);
                for keeper in &ended {
                    self.diagnostics.say(format!(
                        "launched: the keeper of the session {session}, the process {keeper}, did not say within {} s where it is reached; it had started no harness, and it is ended",
                        claim::COMES_MOST / 1000
                    ));
                }
                // The system may take a moment for it.
                if !ended.is_empty() {
                    return Some(AGAIN_FIRST);
                }
            }
        }
        if !comes && absent(&holding.folder.join(REACH)) && absent(&holding.folder.join(STREAM)) {
            let failed = !absent(&holding.folder.join(TREE));
            self.diagnostics.say(if failed {
                format!(
                    "launched: the session {session} has a harness and neither a keeper nor a stream, as after a launch that failed; what is left of it is ended"
                )
            } else {
                format!(
                    "launched: the session {session} was cut before its keeper started; it is forgotten"
                )
            });
            return kept_for_its_tree(taking.over.insert(Over {
                ends: failed,
                gone: false,
                said: None,
            }));
        }
        let sink = SessionSink::new(
            &holding,
            &self.shared,
            &self.open,
            &self.clock,
            &self.diagnostics,
        );
        let reach = Reach::new(holding.kept.reach.clone());
        let mut attached = reattached(&self.shared, &self.control, &reach, &sink);
        // The attach may have waited a minute for a keeper. What a keeper left is no more this part's once it shut.
        if !self.open.load(Ordering::SeqCst) {
            return Some(AGAIN_LONGEST);
        }
        let mut over = Over {
            ends: true,
            gone: false,
            said: None,
        };
        if matches!(attached, Err(ControlError::Harness(_))) && keeper_is_gone(&holding.folder) {
            // The reach is a keeper's that is gone: without it the spawn gives the stream's lines
            // from its file and says that the keeper no longer runs. It names that keeper, by which alone the group of a
            // harness that is gone is known, so what is left of the tree is ended before the reach goes.
            self.diagnostics.say(format!(
                "launched: the keeper of the session {session} no longer runs, though its id or its port answers for another process; the session is taken up as one whose keeper no longer runs"
            ));
            self.ends_what_is_left(&holding, &mut over);
            self.shared.takes_away(&holding, &[REACH]);
            attached = reattached(&self.shared, &self.control, &reach, &sink);
        }
        match attached {
            Ok(()) => {
                if taking.asked > 0 {
                    self.diagnostics.say(format!(
                        "launched: the session {session} is taken up again, after {} asks that its keeper did not answer",
                        taking.asked
                    ));
                }
                knows_harness(&self.shared, &holding);
                None
            }
            Err(ControlError::Gone) => {
                if let Err(why) = sink.whole() {
                    self.diagnostics.say(format!(
                        "launched: a line of the session {session}, whose keeper no longer runs, is not kept ({why}); the session is kept, and its stream is read again in {} s",
                        pause.min(AGAIN_LONGEST) / 1000
                    ));
                    return Some(AGAIN_LONGEST);
                }
                kept_for_its_tree(taking.over.insert(over))
            }
            Err(error) => {
                taking.asked += 1;
                self.diagnostics.say(format!(
                    "launched: the keeper of the session {session} did not answer ({error}); the session is kept, and asked again in {} s",
                    pause.min(AGAIN_LONGEST) / 1000
                ));
                Some(AGAIN_LONGEST)
            }
        }
    }

    /// Forgets the session of `holding`, whose keeper no longer runs: ends the tree that its keeper
    /// left, writes the end of the session, removes what the part kept of it, and holds it no more. False, and the
    /// session kept, where its harness may run (`end_left_tree`) and where the log does not take the end. What the
    /// part says of a session that it keeps is said once, and again only where it changes, as
    /// `over` holds what was said last of it. The end is done outside the lock of the part, since on
    /// Windows it may wait for the end of a harness and on Linux it reads every process, while each
    /// command's check waits for that lock. Nothing is forgotten once the part is shut, which it
    /// reads under the lock, so that a part started since is not changed.
    fn forget(&self, holding: &Holding, over: &mut Over) -> bool {
        if !self.open.load(Ordering::SeqCst) {
            return true;
        }
        let session = holding.kept.session;
        if !over.gone {
            self.ends_what_is_left(holding, over);
        }
        if !over.gone {
            return false;
        }
        match self.ender.end_of_left(holding, over.ends) {
            Ok(true) => {}
            Ok(false) => return true,
            Err(why) => {
                let words = format!(
                    "launched: the harness of the session {session} is gone, and its end is not recorded yet: {why}; the session is kept and asked again"
                );
                if over.said.as_ref() != Some(&words) {
                    self.diagnostics.say(words.clone());
                }
                over.said = Some(words);
                return false;
            }
        }
        let mut running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !self.open.load(Ordering::SeqCst) {
            return true;
        }
        if let Some(running) = running.as_mut() {
            running.held.forgets(holding);
        }
        true
    }

    /// Ends what the keeper of the session of `holding`, which no longer runs, left of its tree (`end_left_tree`), and
    /// keeps in `over` whether its harness is gone and what the part said of it. Of one that is held no more it does nothing.
    fn ends_what_is_left(&self, holding: &Holding, over: &mut Over) {
        let Some(left) = self.shared.ends_left_tree(holding, &*self.clock) else {
            return;
        };
        if let Some(words) = left.words {
            if left.forget || over.said.as_ref() != Some(&words) {
                self.diagnostics.say(words.clone());
            }
            over.said = Some(words);
        }
        over.gone = left.forget;
    }
}

/// Waits `millis` by `clock`, in slices of real time of at most [`AGAIN_PACE`], counting only the
/// time by which the clock moves on, so that a clock set back does not lengthen the pause. False
/// where `pauses` ends first or the part shuts, which `open` says.
pub fn paused(clock: &dyn Clock, millis: u64, pauses: &Receiver<()>, open: &AtomicBool) -> bool {
    let mut last = clock.now();
    let mut passed = 0_u64;
    while passed < millis {
        let slice = std::time::Duration::from_millis(AGAIN_PACE.min(millis - passed));
        if !matches!(pauses.recv_timeout(slice), Err(RecvTimeoutError::Timeout))
            || !open.load(Ordering::SeqCst)
        {
            return false;
        }
        let now = clock.now();
        passed = passed.saturating_add(now.since(last).map_or(0, |moved| moved.as_millis()));
        last = now;
    }
    true
}

/// Hands what the part holds of the session `session` to `of`, under the lock of the part, and gives `None` where it
/// holds it no more.
pub(super) fn at_holding<T>(
    shared: &Shared,
    session: SessionId,
    of: impl FnOnce(&mut Holding) -> T,
) -> Option<T> {
    let running = shared.running.lock();
    let mut running = running.unwrap_or_else(PoisonError::into_inner);
    running.as_mut()?.held.get_mut(session).map(of)
}

/// Whether an end of a session of this cause is one that a command of Hive records before it is done: a stop, or the end
/// of a session whose agent goes on in the next one. No harness tells of either.
pub(super) const fn is_a_command(cause: EndCause) -> bool {
    matches!(cause, EndCause::Stopped {} | EndCause::Rotated {})
}

/// The session `session` as the part holds it.
fn holding(shared: &Shared, session: SessionId) -> Option<Holding> {
    shared
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|running| running.held.get(&session).cloned())
}

/// Writes `kept` in `folder`, for its user alone, whole or not at all, and makes the folder for
/// its user alone where it is missing.
fn keep(folder: &Path, kept: &Kept) -> io::Result<()> {
    let bytes = serde_json::to_vec(kept).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, KEPT, &bytes).map(|_| ())
}

/// A process of Hive runs on the session, or is about to.
pub(super) const RUNS: &str = "Hive runs this session already. Write to it.";

/// The keeper of the last process is on its way ([`claim`]). Where it does not come, the next start of the daemon ends it after
/// [`claim::COMES_MOST`] and writes the end of the process within [`AGAIN_LONGEST`] more.
pub(super) const COMES: &str =
    "Hive is still starting a process on this session. Ask again in two minutes.";

/// Something of the last process that Hive ran on a session may be left.
const NOT_FINISHED: &str = "Hive has not finished with the last process that it ran on this session. Ask again in a minute.";

/// The system does not give what the part kept of the last process, or no build reads it. That may pass, as where another
/// program holds the file.
const UNREAD: &str = "Hive cannot read what it kept of the last process that it ran on this session. Ask again in a minute. Where it says so again, the log of the daemon names the file.";

/// Whether nothing runs any more of the session in `folder`, which the part holds: as it ends, the keeper takes away
/// the record of the tree once no process of the tree runs, and then its own reach. The file for the errors of the
/// harness is made before the harness starts, so without it the keeper did not come to that yet.
pub(super) fn is_over(folder: &Path) -> bool {
    !absent(&folder.join(ERRORS)) && absent(&folder.join(TREE)) && absent(&folder.join(REACH))
}

/// Whether the folder `folder` of a session holds nothing of a process before ([`Shared::makes_room`]).
fn is_cleared(folder: &Path) -> bool {
    ([KEPT, REACH, TREE, STREAM].iter()).all(|name| absent(&folder.join(name)))
}

/// Removes what the part keeps of a session in `folder`, and what a keeper that went left there, so that no start holds
/// it again. Where its conversation lies stays ([`super::conversation`]). The record of the session goes after those two: a start that finds it without them holds the session once more
/// and lets it go.
fn forget(folder: &Path) {
    let _ = fs::remove_file(folder.join(REACH));
    let _ = fs::remove_file(folder.join(TREE));
    let _ = fs::remove_file(folder.join(KEPT));
    let _ = fs::remove_file(folder.join(LIMITS));
    let _ = fs::remove_file(folder.join(SPENT));
    let _ = fs::remove_dir_all(folder.join(INTERRUPTS));
    claim::clears(folder);
    // An end of the next process in the folder comes by no rotation of this one.
    for (_, path) in places_in(&folder.join(PENDING)) {
        if let Ok(Pending::GivenUp { .. }) = pending_at(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod late;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::hub::NotWritten;
    use crate::daemon::served::{Flight, Handing, PartJob};

    #[test]
    fn a_record_reads_back_and_takes_no_field_it_does_not_name() {
        let at = hive_core::time::Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let kept = Kept {
            session: SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]),
            run: RunId::new(at, [2; hive_core::id::RANDOM_BYTES]),
            agent: AgentId::new(at, [3; hive_core::id::RANDOM_BYTES]),
            reach: "{}".into(),
        };
        let text = serde_json::to_string(&kept).expect("a record");
        assert_eq!(serde_json::from_str::<Kept>(&text).ok(), Some(kept));
        let mut value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        value["more"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Kept>(value).is_err());
    }

    /// A file is of an earlier start of the system where it was written before that, and of this one where it was written
    /// since or where the clock says nothing of it.
    #[test]
    fn a_file_older_than_the_start_of_the_system_is_of_an_earlier_start() {
        use hive_core::clock::SimulatedClock;

        let home = hive_testkit::runner::home::Home::new("launched-earlier").expect("a folder");
        let path = home.folder().join(TREE);
        let since = |seconds| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        let now = crate::daemon::sources::SystemClock.now();
        let up_for = crate::daemon::sources::up_for().expect("the system says it");
        let written = u64::try_from(now.unix_millis()).expect("a time") / 1_000;
        let started = written - up_for.as_secs();
        for (at, earlier) in [
            (1, true),
            (started - 60, true),
            (started + 60, false),
            (written, false),
        ] {
            fs::write(&path, "no record").expect("a file");
            let file = fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .expect("the file");
            file.set_modified(since(at)).expect("the time of the file");
            drop(file);
            assert_eq!(
                is_of_an_earlier_start(&path, &SimulatedClock::new(now)),
                earlier,
                "{at} of {started}"
            );
        }
        let stands = hive_core::time::Timestamp::from_unix_millis(1).expect("a time");
        fs::write(&path, "no record").expect("a file");
        assert!(!is_of_an_earlier_start(&path, &SimulatedClock::new(stands)));
        assert!(!is_of_an_earlier_start(
            &home.folder().join("none"),
            &SimulatedClock::new(now)
        ));
    }

    /// A process of another user that holds the id of a harness is not that harness, though the system tells this user less
    /// of it.
    #[test]
    fn a_process_of_another_user_is_no_harness() {
        #[cfg(windows)]
        let others: Vec<u32> = vec![4];
        #[cfg(unix)]
        let others: Vec<u32> = (2..50_000)
            .filter(|id| left::id_of(*id).is_some_and(left::is_of_another_user))
            .collect();
        for id in others {
            // Another start than its own: on Linux the first processes of the system started at the first ticks of the boot.
            let own = super::super::keeper::start_of(id);
            let record = Record {
                harness: id,
                start: Some(own.map_or(1, |own| own.wrapping_add(1))),
                keeper_start: None,
                boot: super::super::keeper::boot(),
            };
            assert_eq!(looked_at(&record), Found::Gone, "{id}");
        }
    }

    /// Only the process of the recorded id, start and boot is the harness. Another one that holds the id now is not it,
    /// and where the record or the system leaves a part of that open nobody says that the harness runs, or that it is
    /// gone.
    #[test]
    fn a_harness_runs_only_where_its_id_its_start_and_its_boot_say_so() {
        use super::super::keeper::{boot, start_of};

        let own = std::process::id();
        let start = start_of(own);
        assert!(
            start.is_some(),
            "the start of the test's process is not read"
        );
        // A process that ended and that its parent waited for: the system may give its id again, and to a process of
        // another start.
        let ended = {
            let program = std::env::current_exe().expect("the program of the tests");
            let mut child = std::process::Command::new(program)
                .arg("--list")
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("a process");
            let of = (child.id(), start_of(child.id()));
            child.wait().expect("it ends");
            of
        };
        let record = |harness, start, boot| Record {
            harness,
            start,
            keeper_start: None,
            boot,
        };
        let another = Some(uuid::Uuid::from_bytes([7; 16]));
        let other = start.map(|start| start.wrapping_add(1));
        let on_linux = |then, otherwise| {
            if cfg!(target_os = "linux") {
                then
            } else {
                otherwise
            }
        };
        for (case, record, found) in [
            ("itself", record(own, start, boot()), Found::Runs(own)),
            ("no such id", record(u32::MAX - 2, None, None), Found::Gone),
            ("the id 0", record(0, start, boot()), Found::Unknown(None)),
            ("another start", record(own, other, boot()), Found::Gone),
            (
                "no start",
                record(own, None, boot()),
                Found::Unknown(Some(own)),
            ),
            (
                "another boot",
                record(own, start, another),
                on_linux(Found::Gone, Found::Runs(own)),
            ),
            (
                "no boot",
                record(own, start, None),
                on_linux(Found::Unknown(Some(own)), Found::Runs(own)),
            ),
            ("ended", record(ended.0, ended.1, boot()), Found::Gone),
        ] {
            let home = hive_testkit::runner::home::Home::new("launched-found").expect("a folder");
            let bytes = serde_json::to_vec(&record).expect("JSON");
            fs::write(home.folder().join(TREE), bytes).expect("the record");
            assert_eq!(
                harness_in(home.folder()),
                found,
                "{case}: look at harness_in"
            );
        }
        let home = hive_testkit::runner::home::Home::new("launched-found").expect("a folder");
        assert_eq!(
            harness_in(&home.folder().join("removed")),
            Found::Unknown(None),
            "a folder that is gone tells of no end"
        );
        assert_eq!(
            harness_in(home.folder()),
            Found::Gone,
            "nothing was ever there"
        );
        assert!(keeper_is_gone(home.folder()));
        fs::write(home.folder().join(REACH), format!(r#"{{"keeper":{own}}}"#)).expect("a reach");
        assert_eq!(
            harness_in(home.folder()),
            Found::Unknown(None),
            "a keeper with no record"
        );
        fs::write(home.folder().join(TREE), "no record").expect("the record");
        assert_eq!(
            harness_in(home.folder()),
            Found::Unknown(None),
            "a record that does not read"
        );
        for (case, keeper_start, gone) in [("itself", start, false), ("another start", other, true)]
        {
            let record = Record {
                keeper_start,
                ..record(own, start, boot())
            };
            let bytes = serde_json::to_vec(&record).expect("JSON");
            fs::write(home.folder().join(TREE), bytes).expect("the record");
            assert_eq!(
                keeper_is_gone(home.folder()),
                gone,
                "{case}: look at keeper_is_gone"
            );
        }
        // A record that tells no start of the keeper: on Windows its reach is older than a process that holds its id since.
        fs::write(home.folder().join(TREE), "no record").expect("the record");
        assert!(!keeper_is_gone(home.folder()), "it may be the keeper");
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let reach = fs::OpenOptions::new()
            .write(true)
            .open(home.folder().join(REACH));
        let aged = reach.and_then(|reach| reach.set_modified(long_ago));
        aged.expect("the time of the reach");
        assert_eq!(
            keeper_is_gone(home.folder()),
            cfg!(windows),
            "an old reach: look at keeper_is_gone"
        );
        let reach = format!(r#"{{"keeper":{}}}"#, ended.0);
        fs::write(home.folder().join(REACH), reach).expect("a reach");
        assert!(
            keeper_is_gone(home.folder()),
            "an ended keeper: look at keeper_is_gone"
        );
    }

    /// The end of a session is the last stop that is kept, but where a person prompted it after that stop. The
    /// prompt of a rule takes no stop back.
    #[test]
    fn a_stop_is_meant_until_a_person_prompts_the_session_after_it() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let event = |number: u8| EventId::new(at, [number; hive_core::id::RANDOM_BYTES]);
        let stop = |number| Pending::Stop {
            event: event(number),
        };
        let given_up = |number| Pending::GivenUp {
            event: event(number),
            at: Timestamp::MIN,
            told: false,
        };
        let prompt = |number, person| Pending::Prompt {
            event: event(number),
            text: "Go on.".into(),
            prompt: ExternalId::from_reported("p1").expect("an id"),
            person,
        };
        for (case, kept, meant) in [
            ("nothing", vec![], None),
            ("a prompt alone", vec![prompt(1, true)], None),
            ("a prompt before", vec![prompt(1, true), stop(2)], Some(2)),
            ("a person's after", vec![stop(1), prompt(2, true)], None),
            ("a rule's after", vec![stop(1), prompt(2, false)], Some(1)),
            ("two stops", vec![stop(1), stop(2)], Some(2)),
            (
                "a stop after the person's",
                vec![stop(1), prompt(2, true), stop(3)],
                Some(3),
            ),
            ("one that was given up", vec![given_up(1)], None),
            ("a stop after that", vec![given_up(1), stop(2)], Some(2)),
            ("a stop before that", vec![stop(1), given_up(2)], Some(1)),
        ] {
            let home =
                hive_testkit::runner::home::Home::new("launched-stop-meant").expect("a folder");
            let folder = home.folder().join(PENDING);
            fs::create_dir_all(&folder).expect("the folder of the commands");
            for pending in &kept {
                keep_pending(&folder, pending).expect("the command is kept");
            }
            assert_eq!(
                stop_meant(home.folder()),
                meant.map(event),
                "{case}: look at stop_meant in crates/hive/src/daemon/launched/part.rs"
            );
        }
    }

    /// Once a prompt is over, the stops that were taken back before it go, also one that no prompt kept there took back,
    /// and its own file goes last. One that no prompt went ahead of stays. Of those, a stop counts beside its prompt alone.
    #[test]
    fn the_file_of_a_prompt_goes_after_those_of_the_stops_that_it_took_back() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let event = |number: u8| EventId::new(at, [number; hive_core::id::RANDOM_BYTES]);
        let back = |number, by: Option<u8>| Pending::TakenBack {
            event: event(number),
            by: by.map(event),
        };
        let home = hive_testkit::runner::home::Home::new("launched-files-of").expect("a folder");
        let folder = home.folder().join(PENDING);
        fs::create_dir_all(&folder).expect("the folder of the commands");
        let keep = |pending: &Pending| keep_pending(&folder, pending).expect("it is kept");
        let unnamed = keep(&back(1, None));
        let gone = keep(&back(2, Some(9)));
        let [one, two] = [3, 4].map(|stop| keep(&back(stop, Some(6))));
        let stop = keep(&Pending::Stop { event: event(5) });
        let prompt = keep(&Pending::Prompt {
            event: event(6),
            text: "Go on.".into(),
            prompt: ExternalId::from_reported("p1").expect("an id"),
            person: true,
        });
        let files = files_of(&prompt).expect("they read");
        assert_eq!(
            files,
            [&unnamed, &gone, &one, &two, &prompt].map(Clone::clone)
        );
        let before = stops_before(&prompt).expect("they read");
        let stand: Vec<_> = before.stand.into_iter().map(|(path, _)| path).collect();
        assert_eq!(stand, [one, two, stop]);
    }

    /// A rotation that is given up is kept in the place of its stop, once and with the first time, and is neither a stop
    /// nor a prompt. An end of the session counts as the one that it had asked for until the bound is over. What the hub was
    /// told it is not told again.
    #[test]
    fn a_rotation_that_was_given_up_is_kept_in_the_place_of_its_stop() {
        let at = |ms: i64| Timestamp::from_unix_millis(1_790_000_000_000 + ms).expect("a time");
        let event = |number: u8| EventId::new(at(0), [number; hive_core::id::RANDOM_BYTES]);
        let session = SessionId::new(at(0), [9; hive_core::id::RANDOM_BYTES]);
        let home = hive_testkit::runner::home::Home::new("launched-given-up").expect("a folder");
        let folder = home.folder().join(PENDING);
        fs::create_dir_all(&folder).expect("the folder of the commands");
        let diagnostics = Diagnostics::new().0;
        let asked = || -> Vec<bool> {
            (pending_in(home.folder(), session, &diagnostics).iter())
                .map(gives_up)
                .collect()
        };
        let keeps = |number, ms: i64, told| {
            let stop = Pending::Stop {
                event: event(number),
            };
            let path = match places_in(&folder).pop() {
                Some((_, path))
                    if pending_at(&path).is_ok_and(|kept| kept.event() == stop.event()) =>
                {
                    path
                }
                _ => {
                    let path = keep_pending(&folder, &stop).expect("the stop is kept");
                    assert_eq!(
                        Meant::of(home.folder(), 1_000),
                        Some(Meant::stop(event(number)))
                    );
                    path
                }
            };
            keep_given_up(&path, event(number), at(ms), told).expect("it is kept");
            assert_eq!(places_in(&folder).len(), 1, "it is kept once");
            assert!(!has_stop(home.folder()) && !keeps_a_prompt(home.folder()));
        };
        keeps(1, 0, false);
        assert_eq!(asked(), [true], "the hub is still to be told");
        keeps(1, 500, true);
        assert!(asked().is_empty());
        keeps(1, 700, false);
        assert!(asked().is_empty(), "the hub was told");
        let meant = Meant::of(home.folder(), 1_000).expect("it may still come");
        assert_eq!((meant.by, meant.until), (event(1), Some(at(1_000))));
        assert!(meant.counts(at(1_000)) && !meant.counts(at(1_001)));
        keeps(2, 2_000, false);
        let meant = Meant::of(home.folder(), 1_000).expect("the next one may come");
        assert_eq!((meant.by, meant.until), (event(2), Some(at(3_000))));
    }

    /// The thread of a session that says that it has nothing left stays where it was given a command
    /// since, and goes once it did that one too.
    #[test]
    fn a_thread_that_was_given_a_command_as_it_fell_idle_stays() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]);
        let (acts, taken) = mpsc::channel::<Act>();
        let ended = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let ended = Arc::clone(&ended);
            move || {
                taken.iter().for_each(drop);
                ended.store(true, Ordering::SeqCst);
            }
        });
        let hand = Hand {
            acts,
            number: 1,
            given: 2,
            first: BTreeSet::new(),
            again: BTreeSet::new(),
            thread,
        };
        let mut threads = BTreeMap::from([(session, hand)]);
        idle(&mut threads, session, 1);
        assert!(threads.contains_key(&session), "a command is left undone");
        assert!(!ended.load(Ordering::SeqCst));
        idle(&mut threads, session, 2);
        assert!(threads.is_empty());
        assert!(ended.load(Ordering::SeqCst), "its end is waited for");
    }

    /// The commands that an earlier daemon kept come to the thread of their session together and in their
    /// order, so that none is judged without those after it.
    #[test]
    fn the_kept_commands_of_a_session_stand_together_in_their_order() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let of = |byte| SessionId::new(at, [byte; hive_core::id::RANDOM_BYTES]);
        let act = |n, what| Act {
            record: Recorded {
                event: EventId::new(at, [n; hive_core::id::RANDOM_BYTES]),
            },
            what,
            pending: None,
        };
        let (one, other) = (of(1), of(2));
        let grouped = by_session(vec![
            act(3, What::Stop(other)),
            act(1, What::Stop(one)),
            act(4, What::Stop(other)),
            act(2, What::Stop(one)),
        ]);
        let events: Vec<_> = (grouped.iter())
            .map(|(session, acts)| {
                let events = acts.iter().map(|act| act.record.event.as_bytes()[15]);
                (*session, events.collect::<Vec<_>>())
            })
            .collect();
        assert_eq!(events, [(one, vec![1, 2]), (other, vec![3, 4])]);
    }

    /// The last turn of a session is that of its last event, however many events lie before it.
    #[test]
    fn the_last_turn_is_found_past_the_first_page_of_the_log() {
        use hive_core::clock::Draw;
        use hive_core::id::RANDOM_BYTES;
        use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};

        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; RANDOM_BYTES]);
        let agent = AgentId::new(at, [3; RANDOM_BYTES]);
        let turn = |name: &str| {
            let name = ExternalId::from_reported(name).expect("an id");
            TurnId::derived(session, &name)
        };
        let text = |count: usize, turn: TurnId| {
            let mut random = [0; RANDOM_BYTES];
            random[..8].copy_from_slice(&count.to_be_bytes());
            let event = Event::new(EventFields {
                id: EventId::new(at, random),
                at,
                node: NodeId::new(at, [4; RANDOM_BYTES]),
                source: Source::Hook,
                run: Some(RunId::new(at, [2; RANDOM_BYTES])),
                agent: Some(agent),
                session: Some(session),
                turn: Some(turn),
                actor: None,
                data: Data::TurnStarted(hive_core::event::turn::Started { harness_id: None }),
            });
            serde_json::to_string(&event.expect("an event of a turn")).expect("JSON")
        };
        let page = EVENTS_PAGE.get();
        let mut texts: Vec<String> = (0..page).map(|count| text(count, turn("one"))).collect();
        texts.push(text(page, turn("two")));
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [0; RANDOM_BYTES])));
        store.append(texts).expect("the store takes the texts");
        let last = last_turn(&store.reader(), session, agent).expect("the log reads");
        assert_eq!(last, Some(turn("two")));
    }

    /// Nobody is asked on behalf of a session that was stopped, or whose stream was given to its end.
    #[test]
    fn a_session_may_wait_until_it_is_stopped_or_its_stream_has_ended() {
        for given in [None, Some(Gave::Following), Some(Gave::Broken)] {
            assert!(
                may_wait(false, given) && !may_wait(true, given),
                "{given:?}"
            );
        }
        assert!(!may_wait(false, Some(Gave::Whole)));
    }

    /// An answer of which nothing says whether an earlier try reached the session is told as not known,
    /// whatever refuses a later try. One that surely did not is told as what refused it.
    #[test]
    fn an_answer_that_may_have_reached_the_session_is_told_as_not_known() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        for refused in [
            Outcome::Gone,
            Outcome::ShownAnother,
            Outcome::HoldsASecret,
            Outcome::NotReached,
        ] {
            for (out, expected) in [(false, refused), (true, Outcome::Unknown)] {
                let (told, became) = mpsc::channel();
                let answer = Answer {
                    session: SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]),
                    call: ExternalId::from_reported("call-1").expect("an id"),
                    judged: Judged::No,
                    told: Mutex::new(Some(Box::new(move |outcome| {
                        let _ = told.send(outcome);
                    }))),
                    out: AtomicBool::new(out),
                    is_withheld: AtomicBool::new(false),
                    diagnostics: Diagnostics::new().0,
                };
                assert!(answer.tell(refused));
                drop(answer);
                assert_eq!(became.iter().collect::<Vec<_>>(), [expected]);
            }
        }
    }

    /// A launch that a stop goes ahead of leaves its ends to do, under its record and its file, and so does one
    /// that did not begin. No other act leaves anything.
    #[test]
    fn a_launch_that_a_stop_goes_ahead_of_leaves_its_ends() {
        use hive_core::id::{RANDOM_BYTES, WorkspaceId};
        use hive_core::placement::{Placement, PlacementFields};

        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; RANDOM_BYTES]);
        let event = EventId::new(at, [5; RANDOM_BYTES]);
        let act = |what| Act {
            record: Recorded { event },
            what,
            pending: Some("launching/1.json".into()),
        };
        let placement = Placement::new(PlacementFields::Observed {
            harness: hive_claude::adapter::harness(),
            node: NodeId::new(at, [4; RANDOM_BYTES]),
            workspace: WorkspaceId::new(at, [6; RANDOM_BYTES]),
            account: None,
            model: None,
            effort: None,
        });
        let launch = Launch::new(
            session,
            placement.expect("a placement"),
            "workspace".into(),
            "profile".into(),
            "Pick the apples.".into(),
        );
        let kept = Kept {
            session,
            run: RunId::new(at, [2; RANDOM_BYTES]),
            agent: AgentId::new(at, [3; RANDOM_BYTES]),
            reach: String::new(),
        };
        for what in [
            What::Launch(Box::new(launch), kept, How::Anew),
            What::NotBegun(session),
        ] {
            let left = act(what).left().ok().expect("the ends are still to do");
            assert!(matches!(left.what, What::NotBegun(of) if of == session));
            assert_eq!(left.record.event, event);
            assert!(left.pending.is_some(), "the launch is kept no longer");
        }
        for what in [What::Stop(session), What::Interrupt(session)] {
            assert!(act(what).left().is_err());
        }
    }

    /// The flag of the sessions stands while any is held, and goes with the last.
    #[test]
    fn the_flag_of_the_sessions_stands_until_the_last_is_gone() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let id = |n| SessionId::new(at, [n; hive_core::id::RANDOM_BYTES]);
        let kept = Kept {
            session: id(1),
            run: RunId::new(at, [3; hive_core::id::RANDOM_BYTES]),
            agent: AgentId::new(at, [4; hive_core::id::RANDOM_BYTES]),
            reach: "{}".into(),
        };
        let holding = || Holding {
            process: Nth::next(),
            kept: kept.clone(),
            folder: PathBuf::new(),
            account: None,
            tested: None,
            stopped: false,
            harness: None,
            ending: false,
            coming: BTreeSet::new(),
            onward: None,
        };
        let any = Arc::new(AtomicBool::new(true));
        let stands = || any.load(Ordering::SeqCst);
        let mut sessions = Sessions::new(BTreeMap::new(), Arc::clone(&any));
        assert!(!stands(), "none is held at a start");
        sessions.insert(id(1), holding());
        sessions.insert(id(2), holding());
        sessions.remove(id(1));
        assert!(stands(), "one is held still");
        sessions.remove(id(2));
        assert!(!stands(), "the last is gone");
        let one = BTreeMap::from([(id(1), holding())]);
        let _sessions = Sessions::new(one, Arc::clone(&any));
        assert!(stands(), "one was kept from an earlier daemon");
    }

    /// A next session begins where the part runs, holds the one before no more and did not call it off. A part that shut
    /// holds no session and says nothing of one.
    #[test]
    fn a_next_session_begins_only_where_a_part_that_runs_let_the_one_before_go() {
        let off = CalledOff::Stopped;
        for (holds, called, kept, is) in [
            (Some(false), None, false, Preceding::Gone),
            (Some(false), None, true, Preceding::Gone),
            (Some(true), None, true, Preceding::NotYet),
            (Some(true), None, false, Preceding::Stays),
            (Some(true), Some(off), true, Preceding::Off(off)),
            (Some(false), Some(off), false, Preceding::Off(off)),
            (None, None, false, Preceding::NotYet),
            (None, None, true, Preceding::NotYet),
            (None, Some(off), false, Preceding::NotYet),
        ] {
            let gives = Preceding::of(holds, called, kept);
            assert_eq!(gives, is, "{holds:?}, {called:?}, {kept}");
        }
    }

    /// A part that is given nothing.
    pub(super) struct Nothing;

    impl Observing for Nothing {
        fn with(&self, _: &mut dyn FnMut(&Cx<'_>)) {}
    }

    impl Intake for Nothing {
        fn take(&self, _: SessionId, _: Observed) -> io::Result<()> {
            Ok(())
        }
    }

    /// A writer that counts what it is asked to write, and keeps none of it.
    #[derive(Default)]
    struct KeepsNone(std::sync::atomic::AtomicUsize);

    impl Write for KeepsNone {
        fn write(&self, _: PartJob) -> Result<(), NotWritten> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(NotWritten::Lost)
        }

        fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
            Err(NotWritten::Lost)
        }

        fn ask_shadow(&self) {}

        fn flight(&self) -> Arc<Flight> {
            Arc::default()
        }
    }

    /// A part that shut holds no session, which says nothing of a harness. Its threads that are not waited for write no
    /// loss of a session then, whose harness may run on: the next start sees to it. The end that a keeper told with its
    /// code is written all the same, since no later start is told it.
    #[test]
    fn a_part_that_shut_loses_no_session() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let launched = Launched::new(Given {
            keeper: Keeper::this_program().expect("the program of the test"),
            declaration: hive_claude::adapter::declaration(),
            observing: Arc::new(Nothing),
            intake: Arc::new(Nothing),
            entropy: Arc::new(hive_core::clock::SeededEntropy::new(1)),
            seams: LaunchSeams::default(),
        });
        let home = hive_testkit::runner::home::Home::new("launched-shut").expect("a folder");
        let kept = Kept {
            session: SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]),
            run: RunId::new(at, [2; hive_core::id::RANDOM_BYTES]),
            agent: AgentId::new(at, [3; hive_core::id::RANDOM_BYTES]),
            reach: "{}".into(),
        };
        let writer = Arc::new(KeepsNone::default());
        let ender = Ender {
            unstarted: mpsc::channel().0,
            shared: Arc::clone(&launched.shared),
            writer: Arc::clone(&writer) as Arc<dyn Write>,
            clock: Arc::new(Hurries(1_790_000_000_000.into())),
            diagnostics: Diagnostics::new().0,
            open: Arc::new(AtomicBool::new(false)),
        };
        let of = Holding {
            process: Nth::next(),
            kept,
            folder: home.folder().to_owned(),
            account: None,
            tested: None,
            stopped: false,
            harness: None,
            ending: false,
            coming: BTreeSet::new(),
            onward: None,
        };
        assert_eq!(ender.end(&of, None, at), Ok(()));
        assert_eq!(ender.end_of_left(&of, true), Ok(false));
        assert_eq!(writer.0.load(Ordering::SeqCst), 0, "a loss is written");
        assert!(ender.end(&of, Some(0), at).is_err());
        assert_eq!(writer.0.load(Ordering::SeqCst), 1, "the end that is told");
    }

    /// The daemon, which holds one session: it ended at the time.
    struct Over(SessionId, Timestamp);

    impl Known for Over {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }

        fn ended(&self, session: SessionId) -> Option<EndCause> {
            (session == self.0).then_some(EndCause::Closed {})
        }

        fn started(&self, session: SessionId) -> bool {
            session == self.0
        }

        fn ended_at(&self, session: SessionId) -> Option<Timestamp> {
            (session == self.0).then_some(self.1)
        }
    }

    impl Observing for Over {
        fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
            let node = NodeId::new(self.1, [5; hive_core::id::RANDOM_BYTES]);
            let entropy = hive_core::clock::SeededEntropy::new(1);
            observe(&Cx::new(node, &Hurries(0.into()), &entropy, self));
        }
    }

    /// An adapter that reads the stream of a launched session is told of the start of a session and of its
    /// end what the daemon holds, of that session and of no other. The trait answers that no session ended
    /// where an implementor says nothing, so a question that the part does not pass on would be silent.
    #[test]
    fn the_end_of_a_session_reaches_an_adapter_through_the_part() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let [session, other] = [1, 2].map(|n| SessionId::new(at, [n; hive_core::id::RANDOM_BYTES]));
        let launched = Launched::new(Given {
            keeper: Keeper::this_program().expect("the program of the test"),
            declaration: hive_claude::adapter::declaration(),
            observing: Arc::new(Over(session, at)),
            intake: Arc::new(Nothing),
            entropy: Arc::new(hive_core::clock::SeededEntropy::new(1)),
            seams: LaunchSeams::default(),
        });
        let answering = Answering {
            shared: Arc::clone(&launched.shared),
            clock: Arc::new(Hurries(0.into())),
        };
        let mut told = Vec::new();
        answering.with(&mut |cx| {
            for of in [session, other] {
                told.push((
                    cx.known.started(of),
                    cx.known.ended(of),
                    cx.known.ended_at(of),
                ));
            }
        });
        let holds = (true, Some(EndCause::Closed {}), Some(at));
        assert_eq!(
            told,
            [holds, (false, None, None)],
            "impl Known for Answered"
        );
    }

    /// An entry of the folder of the sessions that does not read makes the whole list an error, which says so.
    /// An error of another cause is none of a folder that does not list.
    #[test]
    fn a_list_of_the_sessions_with_an_entry_that_does_not_read_is_no_list() {
        let read = || Ok(PathBuf::from("one"));
        let listed = whole([read(), read()].into_iter()).expect("a list");
        assert_eq!(listed.len(), 2);
        let error = whole([read(), Err(io::Error::other("it is torn")), read()].into_iter())
            .expect_err("a session could be the entry that does not read");
        assert!(unlisted(&error), "{error}");
        assert_eq!(
            error.to_string(),
            "the folder sessions of the home does not list: it is torn"
        );
        assert!(!unlisted(&io::Error::other("it is torn")));
    }

    /// A clock that moves on by a second at each look, so that no pause by it is long.
    struct Hurries(std::sync::atomic::AtomicI64);

    impl Clock for Hurries {
        fn now(&self) -> Timestamp {
            let at = self.0.fetch_add(1_000, Ordering::SeqCst);
            Timestamp::from_unix_millis(at).expect("a time")
        }
    }

    /// What is kept of the limits of a session is looked at five times where it does not read, and
    /// once for each line after that. A line that was given before does not begin that again. Once
    /// a look reads, the next one that does not is worth five looks again.
    #[test]
    fn a_session_whose_times_do_not_read_is_waited_for_once_until_they_read_again() {
        let launched = Launched::new(Given {
            keeper: Keeper::this_program().expect("the program of the test"),
            declaration: hive_claude::adapter::declaration(),
            observing: Arc::new(Nothing),
            intake: Arc::new(Nothing),
            entropy: Arc::new(hive_core::clock::SeededEntropy::new(1)),
            seams: LaunchSeams::default(),
        });
        let answering = Answering {
            shared: Arc::clone(&launched.shared),
            clock: Arc::new(Hurries(1_790_000_000_000.into())),
        };
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]);
        let (diagnostics, _said) = Diagnostics::new();
        let looks = |reads: Option<Came>| {
            let count = std::cell::Cell::new(0);
            let came = answering.looked(session, &diagnostics, &AtomicBool::new(true), || {
                count.set(count.get() + 1);
                reads.ok_or_else(|| (io::Error::other("held"), Came::Unknown))
            });
            (count.get(), came)
        };
        assert_eq!(looks(None), (LOOKS_MOST, Came::Unknown));
        assert_eq!(looks(None), (1, Came::Unknown), "it waits for each line");
        assert_eq!(looks(Some(Came::Given)), (1, Came::Given));
        assert_eq!(
            looks(None),
            (1, Came::Unknown),
            "each reading of the stream waits again"
        );
        assert_eq!(looks(Some(Came::At(at))), (1, Came::At(at)));
        assert_eq!(
            looks(None),
            (LOOKS_MOST, Came::Unknown),
            "a session whose times read again loses the next to a moment"
        );
    }

    /// Waits within the wait of the test kit until `until` holds, and says whether it did.
    #[cfg(unix)]
    fn within(mut until: impl FnMut() -> bool) -> bool {
        let deadline =
            hive_testkit::runner::process::Deadline::after(std::time::Duration::from_secs(60));
        let (_open, pause) = mpsc::channel::<()>();
        loop {
            if until() {
                return true;
            }
            if deadline.passed() {
                return false;
            }
            let _ = pause.recv_timeout(std::time::Duration::from_millis(20));
        }
    }

    /// A process that the test started, killed and reaped as this is dropped, whatever the test
    /// asserts.
    #[cfg(unix)]
    struct Sleeping(std::process::Child);

    #[cfg(unix)]
    impl Drop for Sleeping {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(unix)]
    impl Sleeping {
        /// Whether it ends within the wait of the test kit.
        fn ends(&mut self) -> bool {
            within(|| matches!(self.0.try_wait(), Ok(Some(_))))
        }

        /// Whether it still runs.
        fn runs(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(None))
        }
    }

    /// A process that a process of the test started, killed by its id as this is dropped where
    /// that id still names it by its start, whatever the test asserts.
    #[cfg(unix)]
    struct Started {
        id: u32,
        start: Option<u64>,
    }

    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "kill, which ends a process that the test made by its id and the standard library gives no other way to end, since it is no child of the test"
    )]
    impl Drop for Started {
        fn drop(&mut self) {
            if let Some(id) = left::id_of(self.id)
                && self.start.is_some()
                && start_of(self.id) == self.start
            {
                // SAFETY: kill only sends a signal to the process of this id, which its start
                // just named the one that the test made.
                unsafe {
                    libc::kill(id, libc::SIGKILL);
                }
            }
        }
    }

    #[cfg(unix)]
    impl Started {
        /// Whether it runs and is no zombie.
        fn lives(&self) -> bool {
            left::id_of(self.id).is_some_and(left::lives)
        }
    }

    /// A process that leads a session of its own, as a keeper does: `sh` with `script`, its
    /// output piped to the test.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "setsid in the child before it runs, so that it leads a session of its own as a keeper does, which the standard library does not give"
    )]
    fn leader(script: &str) -> Sleeping {
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        let mut leader = Command::new("sh");
        leader
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        // SAFETY: setsid is safe to call between fork and exec, and touches no memory.
        unsafe {
            leader.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Sleeping(leader.spawn().expect("a shell in a session of its own"))
    }

    /// A [`leader`] whose first line of output is the id of a job that it put in a group of its
    /// own in its session, as a harness is. Gives the leader and the job.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "getpgid, which names the group of the job, and which the standard library does not give"
    )]
    fn session_with_a_job(script: &str) -> (Sleeping, Started) {
        use std::io::BufRead as _;
        let mut leader = leader(script);
        let mut line = String::new();
        let mut output =
            std::io::BufReader::new(leader.0.stdout.take().expect("the shell's output"));
        output
            .read_line(&mut line)
            .expect("the shell names its job");
        // The output is given back, for a test that waits for its end.
        leader.0.stdout = Some(output.into_inner());
        let id: u32 = line.trim().parse().expect("the id of the job");
        let job = Started {
            id,
            start: start_of(id),
        };
        let group = left::id_of(id).expect("an id of a job");
        assert!(
            // SAFETY: getpgid only reads the group of the process of this id.
            within(|| unsafe { libc::getpgid(group) } == group),
            "the job of the shell is in no group of its own"
        );
        (leader, job)
    }

    /// The job of [`session_with_a_job`]: a `sleep` in a group of its own, which writes nothing on
    /// the output of its shell.
    #[cfg(unix)]
    const JOB: &str = "perl -e 'setpgrp(0, 0); exec q(sleep), q(120)' >/dev/null 2>&1 & echo $!";

    /// The sweep names no group by the ids 0 and 1, nor by an id beyond those of processes:
    /// `killpg` of 0 signals the daemon's own group, and 1 is the system's first process. Windows
    /// ends no group by an id.
    #[cfg(unix)]
    #[test]
    fn the_ids_0_and_1_name_no_group_of_a_launch() {
        assert_eq!(
            left::id_of(0),
            None,
            "killpg(0) signals the daemon's own group"
        );
        assert_eq!(left::id_of(1), None, "1 is the system's first process");
        assert_eq!(left::id_of(u32::MAX), None);
        assert_eq!(left::id_of(2), Some(2));
    }

    /// The sweep by the start of the group's leader alone: with no keeper named, a group
    /// whose leader is the recorded harness by its start is ended, and one whose leader started
    /// at another time is not.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_whose_leader_is_the_harness_by_its_start() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let id = harness.0.id();
        let start = start_of(id);
        assert!(
            start.is_some(),
            "the start of a process that runs is not read"
        );
        let stale = Record {
            harness: id,
            start: start.map(|start| start.wrapping_add(1)),
            keeper_start: None,
            boot: None,
        };
        assert!(
            !left::end(&stale, None) && harness.runs(),
            "a group whose leader started at another time than the record says was ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        let record = Record {
            harness: id,
            start,
            keeper_start: None,
            boot: None,
        };
        assert!(
            left::end(&record, None),
            "the sweep did not take the harness by its start: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            harness.ends(),
            "the group of the harness runs on after the sweep"
        );
    }

    /// The sweep of a killed keeper's tree where the harness ended: the keeper, a leader of
    /// its own session, ended and left a job in a group of its own in that session, as a killed
    /// keeper leaves the orphans of its harness. The record's start of the harness is stale, as
    /// where the harness ended, so only the keeper's session names the group.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_left_in_the_session_of_a_keeper_that_no_longer_runs() {
        let (mut keeper, job) = session_with_a_job(JOB);
        let keeper_id = keeper.0.id();
        let keeper_start = start_of(keeper_id);
        assert!(
            keeper.ends(),
            "the shell does not end once it named its job"
        );
        assert!(job.lives(), "the job ended with its shell");
        let record = Record {
            harness: job.id,
            start: Some(1),
            keeper_start,
            boot: None,
        };
        assert!(
            left::end(&record, Some(keeper_id)),
            "a group in the session of a keeper that no longer runs was not ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(within(|| !job.lives()), "the group runs on after the sweep");
    }

    /// A live session leader that is not the keeper, as a process that the system gave the
    /// keeper's id again once the keeper's tree ended, with a job in a group of its own, as a
    /// harness's id given again. Nothing is ended, whatever start the record holds of the keeper,
    /// but the leader's own.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_nothing_where_another_process_than_the_keeper_runs_under_its_id() {
        let (leader, job) = session_with_a_job(&format!("{JOB}; exec sleep 120"));
        let leader_id = leader.0.id();
        let leader_start = start_of(leader_id);
        for keeper_start in [
            None,
            Some(1),
            leader_start.map(|start| start.wrapping_add(1)),
        ] {
            let record = Record {
                harness: job.id,
                start: Some(1),
                keeper_start,
                boot: None,
            };
            assert!(
                !left::end(&record, Some(leader_id)),
                "a group in the session of a process that is not the keeper by its start ({keeper_start:?}) was ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
            );
            assert!(job.lives(), "the job of another session was ended");
        }
    }

    /// The guard of the keeper's id holds the sweep by the keeper's session, and not the
    /// sweep by the start of the group's leader. Under the keeper's id runs a live session leader
    /// that is not the keeper by its start, with a job in a group of its own: the sweep by the
    /// session ends nothing, while the harness, the leader of a group of its own by its start, is
    /// ended all the same.
    #[cfg(unix)]
    #[test]
    fn the_guard_of_the_keepers_id_holds_the_sweep_by_the_session_and_not_the_sweep_by_the_start() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let (leader, job) = session_with_a_job(&format!("{JOB}; exec sleep 120"));
        let leader_id = leader.0.id();
        let other = start_of(leader_id).map(|start| start.wrapping_add(1));
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let harness_id = harness.0.id();
        assert!(
            !left::end(
                &Record {
                    harness: job.id,
                    start: Some(1),
                    keeper_start: other,
                    boot: None,
                },
                Some(leader_id),
            ) && job.lives(),
            "the sweep by the session ended a group under a keeper's id that another process holds: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            left::end(
                &Record {
                    harness: harness_id,
                    start: start_of(harness_id),
                    keeper_start: other,
                    boot: None,
                },
                Some(leader_id),
            ),
            "the sweep by the leader's start was held back by the guard of the keeper's id: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(harness.ends(), "the harness runs on after the sweep");
        assert!(job.lives(), "the job of another session was ended");
    }

    /// A group that the record names in another session than the keeper's is left alone, and a
    /// group in the session of the keeper, which runs and is the keeper by its start, is ended.
    /// A group of an id lives in one session only, so a process of the named group outside the
    /// keeper's session is a group in another session: the test's own.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_in_the_keepers_session_and_leaves_alone_a_group_of_the_id_in_another()
    {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut keeper = leader("exec sleep 120");
        let mut outside = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let keeper_id = keeper.0.id();
        let keeper_start = start_of(keeper_id);
        // The group of `outside` named as the harness's, with no start, under the keeper's
        // session: `outside` runs in the test's session.
        assert!(!left::end(
            &Record {
                harness: outside.0.id(),
                start: None,
                keeper_start,
                boot: None,
            },
            Some(keeper_id),
        ));
        assert!(
            outside.runs(),
            "a group of the named id in another session than the keeper's was ended: look at left::in_session in crates/hive/src/daemon/launched/part.rs"
        );
        // The group of the keeper's own session, whose leader the record does not name by its
        // start.
        assert!(left::end(
            &Record {
                harness: keeper_id,
                start: None,
                keeper_start,
                boot: None,
            },
            Some(keeper_id),
        ));
        assert!(
            keeper.ends(),
            "a group in the keeper's session runs on after the sweep: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        // With no keeper named, and no start, nothing is ended.
        assert!(!left::end(
            &Record {
                harness: outside.0.id(),
                start: None,
                keeper_start: None,
                boot: None,
            },
            None,
        ));
        assert!(
            outside.runs(),
            "a group was ended with no start and no keeper named"
        );
    }

    /// The pause before a session is asked again grows twice as long at each ask: up to a minute
    /// for a keeper that does not answer, and up to an hour for a tree that may run and that the
    /// part could not end, so that a process that holds the harness's id for as long as it runs is
    /// not asked of each minute.
    #[test]
    fn the_pause_before_an_ask_again_grows_to_a_minute_for_a_keeper_and_to_an_hour_for_a_tree() {
        let pauses = |longest| {
            let (mut again, mut now) = (Again::default(), 0);
            let mut pauses = Vec::new();
            for _ in 0..14 {
                again.after(now, longest);
                pauses.push(again.at - now);
                now = again.at;
            }
            pauses
        };
        assert_eq!(
            pauses(AGAIN_LONGEST),
            [
                1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 60_000, 60_000, 60_000, 60_000, 60_000,
                60_000, 60_000, 60_000
            ]
        );
        assert_eq!(
            pauses(AGAIN_TREE_LONGEST),
            [
                1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 128_000, 256_000, 512_000,
                1_024_000, 2_048_000, 3_600_000, 3_600_000
            ],
            "the pause before the end of a tree is asked again does not grow past a minute: look at Again in crates/hive/src/daemon/launched/part.rs"
        );
    }

    /// A zombie under the keeper's id runs no more: the keeper ended, and its parent has not yet
    /// reaped it. The sweep by its session then ends the group that it left, whatever start the
    /// record holds of the keeper, since no other process holds its id.
    #[cfg(unix)]
    #[test]
    fn a_zombie_under_the_keepers_id_is_no_process_that_runs_and_the_sweep_by_its_session_ends_the_group()
     {
        let (mut keeper, job) = session_with_a_job(JOB);
        let keeper_id = keeper.0.id();
        let other = start_of(keeper_id).map(|start| start.wrapping_add(1));
        // The shell ends once it named its job, so its output ends, since the job writes on none
        // of it; and the test does not reap it until the end.
        let mut rest = Vec::new();
        std::io::Read::read_to_end(
            &mut keeper.0.stdout.take().expect("the shell's output"),
            &mut rest,
        )
        .expect("the shell's output ends");
        assert!(
            start_of(keeper_id).is_some(),
            "the shell is reaped: it is no zombie"
        );
        assert!(
            within(|| left::id_of(keeper_id).is_some_and(|id| !left::lives(id))),
            "a shell that ended and is not reaped counts as a process that runs: look at left::lives in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(job.lives(), "the job ended with its shell");
        assert!(
            left::end(
                &Record {
                    harness: job.id,
                    start: Some(1),
                    keeper_start: other,
                    boot: None,
                },
                Some(keeper_id),
            ),
            "a group in the session of a keeper that is a zombie was not ended: look at left::lives in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(within(|| !job.lives()), "the group runs on after the sweep");
        drop(keeper);
    }

    /// On Linux a start counts from the boot of the system, so a record of another boot names no
    /// process that runs, even one of the id and the start that it holds: the sweep ends nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_sweep_ends_nothing_by_a_record_of_another_boot_of_the_system() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let id = harness.0.id();
        let boot = crate::daemon::launched::keeper::boot();
        assert!(boot.is_some(), "the boot of the system is not read");
        let other = Record {
            harness: id,
            start: start_of(id),
            keeper_start: None,
            boot: boot.map(|boot| uuid::Uuid::from_u128(boot.as_u128() ^ 1)),
        };
        assert!(
            !left::end(&other, None) && harness.runs(),
            "a record of another boot ended a group of this one: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            left::end(&Record { boot, ..other }, None),
            "a record of this boot did not end the harness by its start"
        );
        assert!(harness.ends(), "the harness runs on after the sweep");
    }
}
