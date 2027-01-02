//! Whether Hive may go on with a session that ended, in the session itself (`POST /v1/sessions/{session}/continue`).
//!
//! The harness holds no lock on a session. A second process on one writes into the same file as the first, neither
//! sees what the other does, and the conversation has two branches from then on. So Hive starts a process on a session
//! only where it can prove that no other one runs it. The kind of the end in the log is no proof: `lost` stands for a
//! process that is gone and for a long silence alike. What is not proven is refused, with the one thing that helps.
//!
//! # What is a proof
//!
//! | Proof | By what | Of what |
//! |---|---|---|
//! | [`Proof::ItsEnd`] | the end that the harness or the keeper of Hive told, with nothing after it, where nobody took the session up whose process no one can name | `/exit`, a terminal closed in order |
//! | [`Proof::Gone`] | each process that was seen to run it is gone (`watch/ran.rs`) | a crash, a kill |
//! | [`Proof::Restart`] | the machine was started after its last sign of life | a loss of power, a restart |
//! | [`Proof::Word`] | the person said that it is over (`over.rs`), and it was silent for [`SILENT_MS`] since its last sign of life | a session without the hooks of Hive |
//!
//! # What stands against each of them
//!
//! | [`Open`] | By what |
//! |---|---|
//! | [`Open::Here`] | Hive holds it |
//! | [`Open::Runs`] | a process that was named for it runs, or nobody can say that it does not. So a session in the background and one in an editor are found as one in a terminal is |
//! | [`Open::Another`] | the agent works in another session of it: held by Hive, with a process that may run, or with no end in the log. Two at work would be two of one agent in one folder |
//! | [`Open::Elsewhere`] | the harness keeps a record of it in its profile that is of another system or machine |
//! | [`Open::Unnamed`] | the profile holds a record that names no session, or one that does not read, or the system does not list its records to the end: one may be of this session |
//! | [`Open::Waits`] | a hook of it waits that the log does not hold yet |
//! | [`Open::Untold`] | the harness keeps a record of it that is of this system, and nobody can say whether its process is the one of the record still |
//! | [`Open::Written`] | its file was written more than a minute behind the end that the harness told |
//! | [`Open::JustWritten`] | its file was written within the last minute |
//!
//! **What the file says** is the one sign of a process that Hive does not know, as of a terminal without its hooks. It
//! counts against each proof:
//!
//! | Proof | The file stands against it where it was written |
//! |---|---|
//! | [`Proof::ItsEnd`] | more than [`WRITES_ON_MS`] behind that end, for good. More than [`LAST_LINES_MS`] behind it, for a minute |
//! | [`Proof::Gone`] | within the last minute. Not for good, since a harness that crashed may have written behind its last hook |
//! | [`Proof::Restart`] | after the start of the machine, for good |
//! | [`Proof::Word`] | within [`SILENT_MS`], as each other sign of life |
//!
//! **A record of another system** goes away when its process ends in order. One that was killed there leaves it
//! behind, and nothing on this side can tell that from one that runs, so it would refuse for good. There the word of
//! the person counts that they closed the session on that side (`is_closed_there` of [`judged`]), which they give in
//! the command. It stands against such a record alone, and is no proof: one of the four has to stand beside it. So it
//! is asked for last, once everything else lets the session go on, and nobody is asked for a yes that helps nothing.
//!
//! # When it is asked
//!
//! When the command comes ([`judged`]), and once more right before the harness starts ([`stands_still`]): the two
//! looks at the file have to find the same length ([`OnDisk::is_as`]). What the hub holds is taken under its lock
//! ([`Hub::facts_of`]), and the disk is looked at with no lock, so the judgement stands apart from both.
//!
//! **The gaps that stay.** Between the second look and the first line of the new process somebody can take the
//! session up in a terminal. Its first hook names that process then, and the watch knows of two. A terminal without the
//! hooks of Hive in which nobody wrote for a minute is not seen at all where each process that was named is gone. And
//! where the proof was the restart of the machine or the word of the person, a terminal whose hooks name no process is
//! seen at the second look by what it wrote alone, if it came right between the first look and the record.
//!
//! Of two terminals on one session the watch may know one alone: it forgets one that names no process that it can ask
//! about where it sees the other one run (`watch/ran.rs`). Once that other one is closed or gone, its end counts as the
//! end of the session. What speaks for the forgotten one then is the file of the session, and the record of it in the
//! profile where there is one.

use core::num::NonZeroU32;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::spine::{EndCause, SessionEnd};
use hive_core::time::Timestamp;
use hive_store::contract::{Reader, Store};
use hive_store::projections::tree::last::Last;

use super::{Hub, end_of, lock, tree_of};
use crate::daemon::watch::ran::Ran;
use crate::enforce::launch;

/// The field of `sessions.continue` with which the person says that they closed the session on another system.
pub const CLOSED_ELSEWHERE: &str = "closed_elsewhere";

/// The field of `sessions.continue` with which the person says that they know how many events of the log are lost.
pub const UNKNOWN_EVENTS: &str = "unknown_events";

/// How long a session has to be silent for the word of the person to count, in milliseconds: five minutes.
pub const SILENT_MS: i64 = 5 * 60 * 1000;

/// How long after its end, in milliseconds, the harness may still write into the file of a session: a minute, for its
/// last lines and for the hooks that the end runs. For as long after the last write Hive waits for what comes next.
pub const WRITES_ON_MS: i64 = 60 * 1000;

/// How long after its end, in milliseconds, a line in the file of a session counts as one of the harness that told the
/// end: ten seconds. A later one is a sign that somebody else writes in it, and for a minute Hive waits for more.
pub const LAST_LINES_MS: i64 = 10 * 1000;

/// What the hub holds of a session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Facts {
    /// Whether the part of the launches holds it.
    pub here: bool,
    /// What the watch knows of its processes.
    pub ran: Ran,
    /// Another session of its agent that is at work, where one is.
    pub another: Option<SessionId>,
    /// Whether the last process on it was one of Hive.
    pub is_hives: bool,
    /// Its end, where one stands.
    pub end: Option<SessionEnd>,
    /// Its last sign of life in the log.
    pub last: Timestamp,
    /// Whether a hook of it waits.
    pub waits: bool,
    /// When the system started, where it says so.
    pub started: Option<Timestamp>,
    /// The time of the daemon.
    pub now: Timestamp,
}

/// What the disk says of a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OnDisk {
    /// How long the file of its conversation is.
    pub length: u64,
    /// When that was last written.
    pub written: Timestamp,
    /// What the records say that the harness keeps in the profile for other systems and machines.
    pub elsewhere: Elsewhere,
}

/// What the records of other systems and machines say of a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elsewhere {
    /// None is of it.
    No,
    /// One names it.
    Named,
    /// None names it, and one may be of it: the one of this process id, which names no session, or one that the
    /// system did not list.
    Unnamed(Option<u32>),
    /// One of this system names it, and nobody can say whether the process of this id is still the one that it names.
    Untold(u32),
}

impl OnDisk {
    /// Whether the file is as it was at the look `before`.
    pub fn is_as(&self, before: &Self) -> bool {
        (self.length, self.written) == (before.length, before.written)
    }
}

/// What proves that no process runs a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Proof {
    /// Its harness, or the keeper of Hive, told its end.
    ItsEnd,
    /// Each process that ran it is gone.
    Gone,
    /// The machine was started since.
    Restart,
    /// The person said it.
    Word,
}

impl Proof {
    /// Whether it says something of each process, also of one that nobody can name.
    fn is_of_every_process(self) -> bool {
        matches!(self, Self::Restart | Self::Word)
    }
}

/// Why Hive starts no process on a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    /// Hive runs it.
    Here,
    /// This process runs it, or may.
    Runs(u32),
    /// Its agent works in this other session.
    Another(SessionId),
    /// It is open on another machine or system.
    Elsewhere,
    /// It may be open on another machine or system: the record of this process id does not say of which session it
    /// is, or the system does not list the records.
    Unnamed(Option<u32>),
    /// The harness keeps a record by which this process runs it, and nobody can say whether that is still so.
    Untold(u32),
    /// The log does not hold yet what it did last.
    Waits,
    /// Somebody wrote in it after its end.
    Written,
    /// Somebody wrote in it within the last minute.
    JustWritten,
    /// The person said that it is over, and it was not silent for long enough.
    Silent {
        /// How many minutes are left, one at the least.
        minutes: i64,
    },
    /// The log holds no end of it, and nobody can say whether it runs.
    Unsaid,
    /// It counts as lost, and nobody can say whether it runs.
    Lost,
}

impl Open {
    /// What the person reads of the session that the harness calls `id`: why, and the one thing that helps.
    pub fn says(self, session: SessionId, id: &str) -> String {
        match self {
            Self::Here => "Hive runs this session already. Send it a prompt.".into(),
            Self::Runs(_) => "This session is still open in a terminal or an editor. Type /exit there, then continue it here.".into(),
            Self::Another(other) => format!("The agent of this session works in another one now: {other}. Close that one, then continue here."),
            Self::Elsewhere => "This session is open on another machine or in another system on this one. Close it there and confirm that it is closed.".into(),
            Self::Unnamed(Some(process)) => format!("The record sessions/{process}.json in the profile of this session does not say which session it is of, so this one may be open on another system. Make sure that it is closed there and confirm it."),
            Self::Unnamed(None) => "Hive cannot read which sessions are open in the profile of this one, so it may be open on another system. Make sure that it is closed there and confirm it.".into(),
            Self::Untold(process) => format!("The record sessions/{process}.json in the profile of this session says that it is open, and Hive cannot tell whether it still is. Make sure that it is closed everywhere and confirm it."),
            Self::Waits => "Hive has not read yet what this session did last. Try again in a moment.".into(),
            Self::JustWritten => "Something wrote in this session less than a minute ago. Make sure that it is closed everywhere and try again in a minute.".into(),
            // A file that was written behind the end stays so. Only a new end takes that away.
            Self::Written => format!(
                "Something wrote in this session after it ended. Close it where it is open, then open it in a terminal with: claude --resume {id}. Type /exit there, then continue it here."
            ),
            Self::Silent { minutes } => format!(
                "You said that this session is over. Hive takes your word once the session was silent for five minutes. Try again in {minutes} {}.",
                if minutes == 1 { "minute" } else { "minutes" }
            ),
            Self::Unsaid => format!(
                "Hive does not know whether this session still runs. Where it is closed everywhere, say so in a terminal with: hive steer over {session}"
            ),
            Self::Lost => format!(
                "Hive lost sight of this session and does not know whether it still runs. Open it in a terminal with: claude --resume {id}. Type /exit there, then continue it here."
            ),
        }
    }
}

impl Open {
    /// The refusal of a command to go on with the session, in these words. Where the word of the person takes it
    /// away, it names the field of the command that says it, so that a page offers that step without reading the
    /// words.
    pub fn refuses(self, session: SessionId, id: &str) -> Problem {
        let mut problem = Problem::new(ErrorCode::CommandRefused, self.says(session, id));
        if let Self::Elsewhere | Self::Unnamed(_) | Self::Untold(_) = self {
            problem.parameter = Some(CLOSED_ELSEWHERE.into());
        }
        problem
    }
}

/// Whether what the hub holds and what the disk says prove that no process runs the session. `is_closed_there` is the
/// word of the person that they closed it on the other system.
///
/// # Errors
///
/// What stands against it.
pub fn judged(facts: &Facts, disk: &OnDisk, is_closed_there: bool) -> Result<Proof, Open> {
    let proof = proven(facts, disk)?;
    elsewhere(disk, is_closed_there).map(|()| proof)
}

/// The same but for the records of other systems.
fn proven(facts: &Facts, disk: &OnDisk) -> Result<Proof, Open> {
    let Facts { ran, end, now, .. } = facts;
    if facts.here {
        return Err(Open::Here);
    }
    if let Ran::May(id) = ran {
        return Err(Open::Runs(*id));
    }
    if let Some(other) = facts.another {
        return Err(Open::Another(other));
    }
    if facts.waits {
        return Err(Open::Waits);
    }
    let past = |from: Timestamp, to: Timestamp| to.unix_millis().saturating_sub(from.unix_millis());
    let is_each_known = !matches!(ran, Ran::Unseen | Ran::Unread);
    // The one sign by which Hive sees a process that it does not know, as a terminal without its hooks.
    let is_fresh = past(disk.written, *now) < WRITES_ON_MS;
    if let Some(SessionEnd { at, cause }) = end
        && is_told(*cause, facts.is_hives)
        && is_each_known
    {
        return match past(*at, disk.written) {
            behind if behind > WRITES_ON_MS => Err(Open::Written),
            behind if behind > LAST_LINES_MS && is_fresh => Err(Open::JustWritten),
            _ => Ok(Proof::ItsEnd),
        };
    }
    if *ran == Ran::NoMore {
        // A harness that crashed may have written its last lines behind its last hook, so this is no refusal for good.
        return if is_fresh {
            Err(Open::JustWritten)
        } else {
            Ok(Proof::Gone)
        };
    }
    let last = facts.last.max(disk.written);
    if facts.started.is_some_and(|started| last < started) {
        return Ok(Proof::Restart);
    }
    match end.as_ref().map(|end| end.cause) {
        // Where Hive held it, that was no word on anybody else's process.
        Some(EndCause::Stopped {} | EndCause::Rotated {}) if !facts.is_hives => {
            let left = SILENT_MS - past(last, *now);
            if left <= 0 {
                return Ok(Proof::Word);
            }
            let minutes = left.saturating_add(59_999) / 60_000;
            Err(Open::Silent { minutes })
        }
        _ if *ran == Ran::Unread => Err(Open::Waits),
        Some(_) => Err(Open::Lost),
        None => Err(Open::Unsaid),
    }
}

/// Whether an end of this cause was told by who saw the process go: the harness itself, the watch of the processes
/// or, of one that Hive held, its keeper. The stop of a session that Hive did not hold is the word of the person, and
/// `lost` is nobody's.
fn is_told(cause: EndCause, is_hives: bool) -> bool {
    match cause {
        EndCause::Closed {} | EndCause::Crashed {} | EndCause::Killed {} => true,
        EndCause::Stopped {} | EndCause::Rotated {} => is_hives,
        EndCause::Lost {} => false,
    }
}

/// Whether no record of another system speaks against it.
fn elsewhere(disk: &OnDisk, is_closed_there: bool) -> Result<(), Open> {
    match disk.elsewhere {
        Elsewhere::Named if !is_closed_there => Err(Open::Elsewhere),
        Elsewhere::Unnamed(record) if !is_closed_there => Err(Open::Unnamed(record)),
        Elsewhere::Untold(process) if !is_closed_there => Err(Open::Untold(process)),
        _ => Ok(()),
    }
}

/// Whether nothing took the session up between `at`, when Hive recorded that it goes on with it and found `before` on
/// the disk, and now. The record took the end back, so it is no proof a second time: what counts is that nothing came
/// since, in the log, on the disk or among the processes. That the part holds it says nothing, since it is the one that
/// asks. Where somebody took it up whom nobody can name, `proof` has to be one that says something of each process.
///
/// # Errors
///
/// What stands against it.
pub fn stands_still(
    facts: &Facts,
    (at, proof): (Timestamp, Proof),
    (before, now): (&OnDisk, &OnDisk),
    is_closed_there: bool,
) -> Result<(), Open> {
    match facts.ran {
        Ran::May(id) => return Err(Open::Runs(id)),
        Ran::Unseen if !proof.is_of_every_process() => return Err(Open::Written),
        Ran::Unread if !proof.is_of_every_process() => return Err(Open::Waits),
        Ran::Unseen | Ran::Unread | Ran::Unknown | Ran::NoMore => {}
    }
    if let Some(other) = facts.another {
        return Err(Open::Another(other));
    }
    if facts.waits {
        return Err(Open::Waits);
    }
    // The tree gives the millisecond after a resume that is the last sign of life.
    let is_later = facts.last.unix_millis().saturating_sub(at.unix_millis()) > 1;
    if is_later || !now.is_as(before) {
        return Err(Open::Written);
    }
    elsewhere(now, is_closed_there)
}

/// What the log holds of a session that whoever goes on with it has to know.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Known {
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The id that its harness gave it, where the log holds one.
    pub harness_id: Option<ExternalId>,
    /// Its last placement.
    pub placement: Placement,
    /// Whether Hive goes on with such a session at all, as the run tree says it of who started it.
    pub goes_on: bool,
    /// Whether it is of the node of this daemon.
    pub is_of_this_node: bool,
    /// What the log lost that waits for the word of the person.
    pub lost: Option<Lost>,
}

/// What the log lost, as the person is told of it before Hive starts a session. One of the events may have been a
/// stop or a limit of theirs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lost {
    /// How many events, as the installation shows the number and the person gives it back.
    pub shown: Option<NonZeroU32>,
    /// What is said of them.
    pub says: String,
}

impl Lost {
    /// The refusal of a command that does not carry the number.
    pub fn refuses(&self) -> Problem {
        let mut problem = Problem::new(ErrorCode::CommandRefused, self.says.as_str());
        problem.parameter = Some(UNKNOWN_EVENTS.into());
        problem
    }
}

impl<S: Store> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// What the log holds of `session`, and `None` where it holds no start of it.
    pub(crate) fn known_of(&self, session: SessionId) -> Option<Known> {
        let followers = self.projections();
        let tree = tree_of(&followers);
        let (run, agent) = tree.run_and_agent(session)?;
        let records = tree.sessions(agent);
        let record = records.into_iter().find(|record| record.id == session)?;
        let last = tree.placements(session).pop();
        let placement = last.map_or_else(|| record.placement.clone(), |(_, last)| last);
        Some(Known {
            run,
            agent,
            harness_id: record.harness_id.clone(),
            is_of_this_node: placement.node() == self.installation.node,
            placement,
            goes_on: tree.goes_on_in_hive(session),
            lost: self.lost_now(),
        })
    }

    /// What the log lost that waits for the word of the person, where something did.
    fn lost_now(&self) -> Option<Lost> {
        let lost = self.standing.lost()?;
        let waits = lost.waits()?;
        let what = launch::lost(waits.told().into());
        let apart = waits.apart().map(|apart| format!(" {apart}"));
        Some(Lost {
            shown: lost.shown(),
            says: format!(
                "{what} Until then Hive goes on with no session without your yes, for each return anew.{}",
                apart.unwrap_or_default()
            ),
        })
    }

    /// What the hub holds of `session`, and `None` where the log holds no start of it.
    pub(crate) fn facts_of(&self, session: SessionId) -> Option<Facts> {
        let waits = self.waiting_live().contains_key(&session);
        let here = |session: SessionId| {
            self.launches.now().is_some_and(|launches| {
                let held = launches.held();
                // Nobody says what it holds as before it runs, so nothing is started then.
                launches.beginning().contains_key(&session)
                    || held.is_none_or(|held| held.contains(&session))
            })
        };
        let now = self.clock.now();
        let followers = self.projections();
        let tree = tree_of(&followers);
        let mut watch = lock(&self.watch);
        let (_, agent) = tree.run_and_agent(session)?;
        let others = tree.sessions(agent).into_iter().map(|other| other.id);
        let another = others.filter(|other| *other != session).find(|other| {
            let may_run = matches!(watch.ran(*other), Ran::May(_));
            may_run || here(*other) || end_of(tree, *other).is_none()
        });
        Some(Facts {
            here: here(session),
            ran: watch.ran(session),
            another,
            is_hives: (tree.processes(session)).is_some_and(Last::is_hives),
            end: end_of(tree, session).cloned(),
            last: tree.lost_at(session)?,
            waits,
            started: watch.system_started(now),
            now,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The time `minutes` after the hour at which each test begins.
    fn minute(minutes: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + minutes * 60_000).expect("a time")
    }

    fn a_session() -> SessionId {
        let project = "sample".parse().expect("a name of a harness");
        let id = hive_core::id::ExternalId::from_reported("one").expect("an id");
        SessionId::derived(&project, None, &id)
    }

    fn end(cause: EndCause, at: i64) -> Option<SessionEnd> {
        let at = minute(at);
        Some(SessionEnd { at, cause })
    }

    /// A session of which Hive saw everything: a process ran it and is gone, and its harness told the end at the tenth
    /// minute. It is the eleventh.
    fn closed() -> (Facts, OnDisk) {
        let facts = Facts {
            here: false,
            ran: Ran::NoMore,
            another: None,
            is_hives: false,
            end: end(EndCause::Closed {}, 10),
            last: minute(10),
            waits: false,
            started: Some(minute(-60)),
            now: minute(11),
        };
        let disk = OnDisk {
            length: 9_000,
            written: minute(10),
            elsewhere: Elsewhere::No,
        };
        (facts, disk)
    }

    /// Each proof by itself, with none of the others beside it.
    #[test]
    fn each_proof_lets_a_session_go_on() {
        let (facts, disk) = closed();
        let unknown = Facts {
            ran: Ran::Unknown,
            ..facts.clone()
        };
        let lost = end(EndCause::Lost {}, 10);
        for (what, facts, proof) in [
            ("its harness told the end", unknown.clone(), Proof::ItsEnd),
            (
                "the person stopped it where Hive held it, and its keeper saw it go",
                Facts {
                    is_hives: true,
                    end: end(EndCause::Stopped {}, 10),
                    ..unknown.clone()
                },
                Proof::ItsEnd,
            ),
            (
                "its process is gone and the log holds no end yet",
                Facts {
                    end: None,
                    ..facts.clone()
                },
                Proof::Gone,
            ),
            (
                "its process is gone and it counts as lost",
                Facts {
                    end: lost.clone(),
                    ..facts
                },
                Proof::Gone,
            ),
            (
                "the machine was started since",
                Facts {
                    end: lost,
                    started: Some(minute(11)),
                    now: minute(12),
                    ..unknown.clone()
                },
                Proof::Restart,
            ),
            (
                "the person said it, five minutes ago",
                Facts {
                    end: end(EndCause::Stopped {}, 10),
                    now: minute(15),
                    ..unknown
                },
                Proof::Word,
            ),
        ] {
            assert_eq!(judged(&facts, &disk, false), Ok(proof), "{what}");
        }
    }

    /// Each thing that speaks against it, where everything else would prove it.
    #[test]
    fn whatever_speaks_against_it_counts_more_than_a_proof() {
        let (facts, disk) = closed();
        let but = |change: &dyn Fn(&mut Facts, &mut OnDisk)| {
            let (mut facts, mut disk) = (facts.clone(), disk);
            change(&mut facts, &mut disk);
            judged(&facts, &disk, false)
        };
        assert_eq!(but(&|_, _| {}), Ok(Proof::ItsEnd), "the premise");
        assert_eq!(but(&|facts, _| facts.here = true), Err(Open::Here));
        let runs = but(&|facts, _| facts.ran = Ran::May(41));
        assert_eq!(runs, Err(Open::Runs(41)));
        let other = but(&|facts, _| facts.another = Some(a_session()));
        assert_eq!(other, Err(Open::Another(a_session())));
        for (elsewhere, open) in [
            (Elsewhere::Named, Open::Elsewhere),
            (Elsewhere::Unnamed(Some(4100)), Open::Unnamed(Some(4100))),
            (Elsewhere::Unnamed(None), Open::Unnamed(None)),
            (Elsewhere::Untold(4100), Open::Untold(4100)),
        ] {
            assert_eq!(but(&|_, disk| disk.elsewhere = elsewhere), Err(open));
        }
        assert_eq!(but(&|facts, _| facts.waits = true), Err(Open::Waits));
        let second = |second: i64| {
            Timestamp::from_unix_millis(minute(10).unix_millis() + second * 1000).expect("a time")
        };
        // The seconds after the end at which the file was written, and at which Hive is asked.
        for (written, now, says) in [
            (0, 1, Ok(Proof::ItsEnd)),
            (10, 11, Ok(Proof::ItsEnd)),
            (11, 12, Err(Open::JustWritten)),
            (60, 119, Err(Open::JustWritten)),
            (60, 120, Ok(Proof::ItsEnd)),
            (61, 62, Err(Open::Written)),
            (61, 36_000, Err(Open::Written)),
        ] {
            let said = but(&|facts, disk| {
                (facts.now, disk.written) = (second(now), second(written));
            });
            assert_eq!(said, says, "written after {written} s, asked after {now}");
        }
    }

    /// Each process that was named is gone, and somebody writes in the file, as in a terminal without the hooks of Hive.
    /// Whatever the log calls the end of the session, Hive waits until the file was silent for a minute.
    #[test]
    fn a_file_that_was_just_written_stands_against_the_proof_that_every_process_is_gone() {
        let (facts, disk) = closed();
        for (end, is_hives) in [
            (end(EndCause::Lost {}, 10), false),
            (end(EndCause::Lost {}, 10), true),
            (end(EndCause::Stopped {}, 10), false),
            (None, false),
        ] {
            for (now, says) in [(300, Err(Open::JustWritten)), (301, Ok(Proof::Gone))] {
                let facts = Facts {
                    end: end.clone(),
                    is_hives,
                    now: minute(now),
                    ..facts.clone()
                };
                let written = minute(300);
                let said = judged(&facts, &OnDisk { written, ..disk }, false);
                assert_eq!(said, says, "{end:?} at {now}");
            }
        }
    }

    /// What nobody can say is no proof, whatever the log calls the end of the session.
    #[test]
    fn what_nobody_knows_is_no_proof() {
        let (facts, disk) = closed();
        let unknown = |end, now| {
            let ran = Ran::Unknown;
            let facts = Facts {
                ran,
                end,
                now: minute(now),
                ..facts.clone()
            };
            judged(&facts, &disk, false)
        };
        assert_eq!(unknown(None, 600), Err(Open::Unsaid));
        let lost = end(EndCause::Lost {}, 10);
        assert_eq!(unknown(lost, 600), Err(Open::Lost));
        // Nor does the end that one process told prove anything of another one that nobody can name.
        for (ran, ended, open) in [
            (Ran::Unseen, Open::Lost, Open::Unsaid),
            (Ran::Unread, Open::Waits, Open::Waits),
        ] {
            let of = |change: &dyn Fn(&mut Facts)| {
                let mut facts = Facts {
                    ran,
                    ..facts.clone()
                };
                change(&mut facts);
                judged(&facts, &disk, false)
            };
            for cause in [
                EndCause::Closed {},
                EndCause::Crashed {},
                EndCause::Killed {},
                EndCause::Lost {},
            ] {
                let told = of(&|facts| facts.end = end(cause, 10));
                assert_eq!(told, Err(ended), "{ran:?}, {cause:?}");
            }
            assert_eq!(of(&|facts| facts.end = None), Err(open), "{ran:?}");
            let restarted = of(&|facts| facts.started = Some(minute(11)));
            assert_eq!(restarted, Ok(Proof::Restart), "{ran:?}");
            let stopped = |is_hives, now| {
                of(&|facts| {
                    facts.end = end(EndCause::Stopped {}, 10);
                    (facts.is_hives, facts.now) = (is_hives, minute(now));
                })
            };
            let silent = Err(Open::Silent { minutes: 4 });
            assert_eq!(stopped(false, 11), silent, "{ran:?}");
            assert_eq!(stopped(false, 15), Ok(Proof::Word), "{ran:?}");
            // The stop of a process of Hive is no word on that other one.
            assert_eq!(stopped(true, 15), Err(ended), "{ran:?}");
        }
        // The word of the person counts after five minutes of silence, by the log and by the file.
        for cause in [EndCause::Stopped {}, EndCause::Rotated {}] {
            for (now, minutes) in [(10, 5), (11, 4), (14, 1)] {
                let silent = Err(Open::Silent { minutes });
                assert_eq!(unknown(end(cause, 10), now), silent, "{now}");
            }
            assert_eq!(unknown(end(cause, 10), 15), Ok(Proof::Word));
        }
        let (mut said, mut written) = (facts.clone(), disk);
        said.ran = Ran::Unknown;
        said.end = end(EndCause::Stopped {}, 10);
        said.now = minute(15);
        written.written = minute(13);
        let silent = Err(Open::Silent { minutes: 3 });
        assert_eq!(
            judged(&said, &written, false),
            silent,
            "the file was written since"
        );
        // The file was written after the machine was started, by a process that nobody knows.
        said.end = None;
        said.started = Some(minute(12));
        assert_eq!(judged(&said, &written, false), Err(Open::Unsaid));
    }

    /// The two looks at the file have to find the same one.
    #[test]
    fn a_file_that_changed_between_two_looks_is_not_as_it_was() {
        let (_, disk) = closed();
        assert!(disk.is_as(&disk));
        let longer = OnDisk {
            length: 9_001,
            ..disk
        };
        let later = OnDisk {
            written: minute(11),
            ..disk
        };
        assert!(!longer.is_as(&disk) && !later.is_as(&disk));
    }

    /// Each refusal says one thing to do, in two or three short sentences, and the most common one comes first in
    /// plain words.
    #[test]
    fn each_refusal_names_one_thing_to_do() {
        let session = a_session();
        let mut asked_for = Vec::new();
        for open in [
            Open::Here,
            Open::Runs(41),
            Open::Another(session),
            Open::Elsewhere,
            Open::Unnamed(Some(7)),
            Open::Unnamed(None),
            Open::Untold(7),
            Open::Waits,
            Open::Written,
            Open::JustWritten,
            Open::Silent { minutes: 1 },
            Open::Silent { minutes: 4 },
            Open::Unsaid,
            Open::Lost,
        ] {
            let says = open.says(session, "abc");
            assert!(says.len() < 230, "{says}");
            assert!(
                !says.contains("41"),
                "a person does nothing with it: {says}"
            );
            let refusal = open.refuses(session, "abc");
            assert_eq!(refusal.message, says);
            if refusal.parameter.as_deref() == Some(CLOSED_ELSEWHERE) {
                asked_for.push(open);
            }
        }
        // A page offers the word of the person there, and nowhere else.
        assert_eq!(
            asked_for,
            [
                Open::Elsewhere,
                Open::Unnamed(Some(7)),
                Open::Unnamed(None),
                Open::Untold(7),
            ]
        );
        assert!(
            Open::Runs(41)
                .says(session, "abc")
                .contains("Type /exit there")
        );
        // Closing it helps against neither: the one has no end that was told, and the other was written behind its end.
        for open in [Open::Lost, Open::Written] {
            let says = open.says(session, "abc");
            assert!(
                says.contains("claude --resume abc. Type /exit there, then"),
                "{says}"
            );
        }
        let unsaid = Open::Unsaid.says(session, "abc");
        assert!(unsaid.ends_with(&format!("hive steer over {session}")));
    }

    /// The word of the person that they closed it on the other system stands against a record of that system, whether
    /// it names the session or none, and against nothing else. Without one of the proofs beside it, it opens nothing,
    /// and then nobody is asked for it either.
    #[test]
    fn the_word_that_it_is_closed_there_stands_against_a_record_of_another_system_alone() {
        let (facts, disk) = closed();
        let every = [
            Elsewhere::Named,
            Elsewhere::Unnamed(Some(4100)),
            Elsewhere::Unnamed(None),
            Elsewhere::Untold(4100),
        ];
        for (elsewhere, is_said) in every.into_iter().flat_map(|of| [(of, true), (of, false)]) {
            let with = |change: &dyn Fn(&mut Facts, &mut OnDisk)| {
                let (mut facts, mut disk) = (facts.clone(), OnDisk { elsewhere, ..disk });
                change(&mut facts, &mut disk);
                judged(&facts, &disk, is_said)
            };
            assert_eq!(with(&|_, _| {}).is_ok(), is_said);
            assert_eq!(with(&|facts, _| facts.here = true), Err(Open::Here));
            let runs = with(&|facts, _| facts.ran = Ran::May(41));
            assert_eq!(runs, Err(Open::Runs(41)));
            let other = with(&|facts, _| facts.another = Some(a_session()));
            assert_eq!(other, Err(Open::Another(a_session())));
            assert_eq!(with(&|facts, _| facts.waits = true), Err(Open::Waits));
            let written = with(&|_, disk| disk.written = minute(12));
            assert_eq!(written, Err(Open::Written));
            let just = with(&|facts, disk| {
                (facts.end, disk.written) = (None, facts.now);
            });
            assert_eq!(just, Err(Open::JustWritten));
            let unproven = with(&|facts, _| (facts.ran, facts.end) = (Ran::Unknown, None));
            assert_eq!(unproven, Err(Open::Unsaid));
            let lost = with(&|facts, _| {
                facts.ran = Ran::Unknown;
                facts.end = end(EndCause::Lost {}, 10);
            });
            assert_eq!(lost, Err(Open::Lost));
        }
    }

    /// Between the record and the start of the process each sign of somebody else stops it, and the record of Hive
    /// itself, which took the end back, does not.
    #[test]
    fn a_session_that_somebody_took_up_meanwhile_does_not_stand_still() {
        let (facts, disk) = closed();
        let at = minute(11);
        let recorded = Facts {
            here: true,
            ran: Ran::Unknown,
            end: None,
            last: Timestamp::from_unix_millis(at.unix_millis() + 1).expect("a time"),
            ..facts
        };
        let but = |is_closed_there, change: &dyn Fn(&mut Facts, &mut OnDisk)| {
            let (mut facts, mut now) = (recorded.clone(), disk);
            change(&mut facts, &mut now);
            stands_still(&facts, (at, Proof::ItsEnd), (&disk, &now), is_closed_there)
        };
        assert_eq!(but(false, &|_, _| {}), Ok(()), "the premise");
        for (ran, open) in [(Ran::Unseen, Open::Written), (Ran::Unread, Open::Waits)] {
            for (proof, stands) in [
                (Proof::ItsEnd, Err(open)),
                (Proof::Gone, Err(open)),
                (Proof::Restart, Ok(())),
                (Proof::Word, Ok(())),
            ] {
                let facts = Facts {
                    ran,
                    ..recorded.clone()
                };
                let still = stands_still(&facts, (at, proof), (&disk, &disk), false);
                assert_eq!(still, stands, "{ran:?}, {proof:?}");
            }
        }
        for is_closed_there in [false, true] {
            let runs = but(is_closed_there, &|facts, _| facts.ran = Ran::May(41));
            assert_eq!(runs, Err(Open::Runs(41)));
            let other = but(is_closed_there, &|facts, _| {
                facts.another = Some(a_session())
            });
            assert_eq!(other, Err(Open::Another(a_session())));
            let waits = but(is_closed_there, &|facts, _| facts.waits = true);
            assert_eq!(waits, Err(Open::Waits));
            let heard = but(is_closed_there, &|facts, _| facts.last = minute(12));
            assert_eq!(heard, Err(Open::Written));
            let longer = but(is_closed_there, &|_, disk| disk.length += 1);
            assert_eq!(longer, Err(Open::Written));
            let touched = but(is_closed_there, &|_, disk| disk.written = minute(11));
            assert_eq!(touched, Err(Open::Written));
        }
        for (elsewhere, open) in [
            (Elsewhere::Named, Open::Elsewhere),
            (Elsewhere::Unnamed(Some(4100)), Open::Unnamed(Some(4100))),
            (Elsewhere::Unnamed(None), Open::Unnamed(None)),
            (Elsewhere::Untold(4100), Open::Untold(4100)),
        ] {
            let change = |_: &mut Facts, disk: &mut OnDisk| disk.elsewhere = elsewhere;
            assert_eq!(but(false, &change), Err(open));
            assert_eq!(but(true, &change), Ok(()));
        }
    }
}
