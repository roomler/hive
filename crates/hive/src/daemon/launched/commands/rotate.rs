//! The carrying out of a rotation: the next session of an agent that is there.
//!
//! [`Commands::rotate`] gives its command. It has no route of its own: the part of the daemon that decides
//! rotations calls it, with what was decided. The return to a session in its place is another command. Its job asks
//! the seams of a launch again for the same agent, since the next session may run elsewhere than the one before, and
//! writes the record that [`hive_orch::rotation::record`] makes, in one append, so that no reader sees an agent whose
//! session was rotated and that has no next one. It starts no agent and no run: both are those of the session before.
//!
//! Where the session before lives, the command is a stop and a launch. Both are kept for the next start of
//! the part before the record is written, and handed to the part together. The launch begins only once the
//! session before has left its folder (`part.rs`). Where the session before had ended, the command is the
//! launch alone. Where it ended by itself the part holds it on, and lets go of it here, once nothing of its last process is
//! at work ([`Shared::makes_room`]).
//!
//! A session that rests ends alone where policy rotates it ([`Commands::rest`]). It is ended as rotated, and
//! the command of its next one comes once somebody speaks to the agent. That session had ended then.
//!
//! What was decided is judged again in the job, since a file may have been read in between: a session that
//! was prompted, worked, went on or ended since, and an agent that goes on in another session, are not rotated. So
//! two rotations of one agent that are asked for at once give one launch.
//!
//! What a next session needs is asked for before anything ends: the seams of a launch here and in the job, and the
//! setting steer by the door of the daemon, as it takes the record of any command. Right before the keeper is asked to end
//! the session before, the part asks for steer and for the version of the harness once more, and takes the rotation back
//! where no session may begin any more (`part.rs`, `Worker::takes_back`).
//!
//! **Whose a rotation is** is said by whoever decided it, and nothing in the job can find it out. What only a person can
//! give is held to them here, where each rotation enters the part: one of a rule or a schedule names no tier, goes on
//! over no events that are not known, and is no return to a session.
//!
//! What the person said while the session was rotated, or as they came back, is the end of the first prompt of the
//! next session, after the handoff or the pack. The record names it as any prompt
//! (`session.prompted`), under the id by which the harness reports the turn.

use core::num::NonZeroU32;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError};

use hive_adapter::Launch;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch::LaunchBody;
use hive_api::server::{Answer, problem};
use hive_claude::launch::rest::Busy;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::session::{CarryHow, Prompted};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RoleName;
use hive_core::placement::{Placement, Tier};
use hive_core::spine::RotationCause;
use hive_core::time::Timestamp;
use hive_orch::rotation::kept::worked_at;
use hive_orch::rotation::record::{Before, Next, rests, rotated};
use hive_rules::sanitizer::Masked;
use hive_store::contract::{
    BlobError, Entry, Position, ReadError, Reader, Scope, StoreError, Stored,
};

use super::super::keeper::{REACH, TREE};
use super::super::part::{
    Act, After, EVENTS_PAGE, How, KEPT, Kept, Launching, Onward, Pending, Rests, Shared, What,
    absent, each_after, has_stop, is_over, keep_launching, keep_pending, keeps_a_prompt,
};
use super::{
    Asks, Commands, Recorded, Recording, RunsAt, ToPlace, append, drawn, kept_text, not_kept,
    not_launched, not_taken_by_the_disk, refused, runs_at, text_of, uuid_of, written,
};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::placing::laid::Laid;
use crate::daemon::served::{Decided, Deciding, Writing};
use crate::sanitizer::Closed;

/// A rotation as it was decided.
#[derive(Clone, Debug)]
pub struct Rotating {
    /// The session that the work leaves, and how it ended, if it did.
    pub before: Before,
    /// The harness's own id of that session, by which Hive finds what it kept of a process of its own there.
    pub named: ExternalId,
    /// The project of its run.
    pub project: ProjectId,
    /// The role of its agent.
    pub role: Option<RoleName>,
    /// Where the session before ran: the work goes on in the same workspace.
    pub ran: Placement,
    /// The tier that the person gives the session, where they name one.
    pub tier: Option<Tier>,
    /// How many events that are not known the person was shown before they said yes to this, where they were asked.
    pub unknown_events: Option<NonZeroU32>,
    /// Whether it is the return to the session before, which the command names itself. A rotation is of whatever session
    /// the person was shown, so that the agent goes on in another one by then is a conflict (`409`), and for a return it
    /// is a refusal (`422`).
    ///
    /// The log may hold no end of a session that the person ran, as where its terminal was killed. Whoever asks for the
    /// return to one that the part does not hold has proof that no process runs it, or the word of the person for it. It
    /// ends as rotated then, and nothing is stopped.
    pub returns: bool,
    /// What the next session starts from.
    pub from: StartsFrom,
    /// What the person said, which stands at the end of the first prompt of the next session.
    pub words: Option<String>,
    /// Who asked for it.
    pub actor: Actor,
    /// The daemon's node.
    pub node: NodeId,
    /// The time at which it was decided, by the daemon's clock. The record is not written before the last
    /// event of the session, whatever that clock says.
    pub at: Timestamp,
    /// What the decision saw of the session before.
    pub saw: Saw,
    /// What was read of the disk for the launch ([`Rotating::launch`]), by which the job places it. Without it a
    /// launch is refused as one for which nobody looked in time.
    pub laid: Option<Arc<Laid>>,
}

impl Rotating {
    /// Whether nothing in it is a word that only a person can give, where no person asked for it.
    fn is_of_its_actor(&self) -> bool {
        let names = self.tier.is_some() || self.unknown_events.is_some() || self.returns;
        !names || matches!(self.actor, Actor::Person { .. })
    }

    /// The launch as it is to be placed: in the workspace of the session before. It says no brief, which the
    /// job makes, since the document may be in the store.
    pub fn launch(&self) -> LaunchBody {
        LaunchBody {
            run: Some(self.before.run),
            role: self.role.clone(),
            workspace: Some(self.ran.workspace()),
            tier: self.tier,
            unknown_events: self.unknown_events,
            ..LaunchBody::new(self.project, String::new())
        }
    }
}

/// What a decision saw of a session in the log. The job of the rotation reads on from there.
///
/// What is new is found by its place in the log. Whether it says that the session went on goes by its place where it is a
/// prompt, a turn that began, a resume or an end, each once: by their times one that came behind a clock that was set
/// back would be passed over, and a session that works would end. Work in a turn and the end of one go by their time
/// against the latest event that was seen: a hook that waited in the spool comes late and tells of work that the
/// decision knew to be over, and by its place each of them would refuse a rotation. Once the clock was set back such
/// work is passed over, for as long as it takes to catch up. Where the person ends what works ([`Saw::cuts`]), the work
/// of a turn that they saw refuses nothing.
#[derive(Clone, Debug, Default)]
pub struct Saw {
    /// The last place that was read, or `None` where the log was empty.
    until: Option<Position>,
    /// The events that move the session ([`moves`]). One of them that comes again later, as from the
    /// transcript, says nothing new.
    moved: BTreeSet<EventId>,
    /// The time of the latest event.
    last: Option<Timestamp>,
    /// Whether what works in the session ends all the same.
    cuts: bool,
    /// Whether the harness of the session said that it rests.
    rests: bool,
}

impl Saw {
    /// The person ends what works in the session, by their word or since their agent did not answer in time.
    pub fn cuts(&mut self) {
        self.cuts = true;
        self.rests = false;
    }

    /// The harness of the session said that it rests, and the session ends by that word.
    pub fn rests(&mut self) {
        self.rests = true;
    }

    /// Whether the session ends by the word of its harness that it rests.
    pub fn is_by_its_rest(&self) -> bool {
        self.rests
    }

    /// Whether the harness of `session` says no longer that it rests, where the session ends by that word. What the
    /// harness began since may stand in no log yet, so it is asked once more right before the end is written.
    fn works_again(&self, session: SessionId, shared: &Shared) -> bool {
        self.rests && shared.busy(session).is_some()
    }

    /// Reads what the log says of `session` now, and hands each event of it to `each`, one that this build does
    /// not read among them.
    ///
    /// # Errors
    ///
    /// The error of a log that does not read.
    pub fn of(
        reader: &dyn Reader,
        session: SessionId,
        each: &mut dyn FnMut(&Stored),
    ) -> Result<Self, ReadError> {
        let mut saw = Self::default();
        saw.on(reader, session, each)?;
        Ok(saw)
    }

    /// Reads on in the log of the same session, and hands each event that is new to `each`.
    ///
    /// # Errors
    ///
    /// The error of a log that does not read, as one that no longer knows the last place. What was seen
    /// says nothing then.
    pub fn on(
        &mut self,
        reader: &dyn Reader,
        session: SessionId,
        each: &mut dyn FnMut(&Stored),
    ) -> Result<(), ReadError> {
        let scope = Scope::Session(session);
        let (moved, last) = (&mut self.moved, &mut self.last);
        self.until = each_after(reader, &scope, self.until, &mut |stored| {
            if let ReadEvent::Read(event) = &stored.event {
                if moves(&event.data) {
                    moved.insert(event.id);
                }
                *last = (*last).max(Some(event.at));
            }
            each(stored);
        })?;
        Ok(())
    }

    /// Whether `session`, of which this was seen, was prompted, worked, went on or ended since, as a job of the
    /// writer finds it. An event that this build cannot read counts as work.
    ///
    /// # Errors
    ///
    /// The error of a log that does not read.
    pub fn went_on(&self, session: SessionId, writing: &dyn Writing) -> Result<bool, StoreError> {
        let scope = Scope::Session(session);
        let (mut went_on, mut read) = (false, Ok(None));
        writing.view(&mut |reader| {
            read = each_after(reader, &scope, self.until, &mut |stored| {
                match &stored.event {
                    ReadEvent::Read(event) => {
                        went_on |= moves(&event.data) && !self.moved.contains(&event.id);
                        went_on |= !self.cuts
                            && worked_at(event).is_some_and(|(at, _)| Some(at) > self.last);
                    }
                    // Nobody knows what it says.
                    _ => went_on |= !self.cuts,
                }
            });
        });
        read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
        Ok(went_on)
    }
}

/// The text of the brief that `agent` of `run` started from, as the log names it. The log of the run is read up to
/// the start of the agent.
///
/// # Errors
///
/// The error of a log that does not read.
pub fn brief_of(
    reader: &dyn Reader,
    run: RunId,
    agent: AgentId,
) -> Result<Option<BodyRef>, ReadError> {
    let (scope, mut after) = (Scope::Run(run), None);
    loop {
        let page = reader.read(&scope, after.as_ref(), EVENTS_PAGE)?;
        let events = page.entries.iter().filter_map(Entry::event);
        for stored in events {
            if let ReadEvent::Read(event) = &stored.event
                && event.agent == Some(agent)
                && let Data::AgentStarted(started) = &event.data
            {
                return Ok(started.brief.clone());
            }
        }
        if !page.more || page.until.is_none() || page.until == after {
            return Ok(None);
        }
        after = page.until;
    }
}

/// Whether an event says that its session was prompted, went on or ended.
fn moves(data: &Data) -> bool {
    matches!(
        data,
        Data::SessionPrompted(_)
            | Data::SessionResumed(_)
            | Data::SessionEnded(_)
            | Data::TurnStarted(_)
    )
}

/// The document that the next session starts from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Document {
    /// One that was made for it.
    Made(String),
    /// One that the store holds, as the last handoff of the session before. It is masked once more before it is sent.
    Stored(BodyRef),
}

/// What the next session of an agent starts from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StartsFrom {
    /// Why the session before could not or should not go on.
    pub cause: RotationCause,
    /// Whether the document is a handoff or a pack.
    pub how: CarryHow,
    /// The document.
    pub document: Document,
}

/// A rotation that was checked, whose job asks where it runs and writes its record.
pub(super) struct ToCarry {
    before: Before,
    /// The harness's id of the session before.
    named: ExternalId,
    returns: bool,
    from: StartsFrom,
    words: Option<String>,
    actor: Actor,
    asked: ToPlace,
    harness_id: ExternalId,
    prompt: ExternalId,
    kept: Kept,
    launching: Launching,
    /// The id of the end of the session before, where it lives.
    end: EventId,
    /// The id of the record of the prompt, where the person said something.
    prompted: EventId,
    /// What the decision saw of the session before.
    saw: Saw,
    /// What was read of the disk for the launch.
    laid: Option<Arc<Laid>>,
}

impl Commands {
    /// The sessions of Hive whose process may run now, but for those that somebody is stopping. One that ended by itself is
    /// none of them, though the part holds it on until another process or another session goes on with its work
    /// ([`Shared::makes_room`]).
    pub fn held(&self) -> Vec<SessionId> {
        let held: Vec<(SessionId, PathBuf)> = {
            let running = self.shared.running.lock();
            let running = running.unwrap_or_else(PoisonError::into_inner);
            let held = running.iter().flat_map(|running| running.held.iter());
            held.filter(|(_, holding)| !holding.stopped)
                .map(|(session, holding)| (*session, holding.folder.clone()))
                .collect()
        };
        let may_run = held.into_iter().filter(|(_, folder)| !is_over(folder));
        may_run.map(|(session, _)| session).collect()
    }

    /// Why the harness of `session` does not say that the session rests, or `None` where it does.
    pub fn busy(&self, session: SessionId) -> Option<Busy> {
        let shared = Arc::clone(&self.shared);
        Rests { shared }.busy(session)
    }

    /// Keeps `text` as a body, as the text of a prompt is kept, or gives the answer where none is kept.
    ///
    /// # Errors
    ///
    /// The error of the store of bodies.
    pub fn keep(
        &self,
        deciding: &mut dyn Deciding,
        text: &str,
    ) -> Result<Result<BodyRef, Answer>, StoreError> {
        kept_text(&self.shared, deciding, text)
    }

    /// The command that carries the work of an agent on as `rotating` says, not yet recorded.
    ///
    /// # Errors
    ///
    /// The answer to one refused before anything is written: one that holds what its actor cannot give, a seam that the
    /// daemon is not given, or a part that does not run.
    pub fn rotate(&self, rotating: Rotating) -> Result<Recording, Answer> {
        if !rotating.is_of_its_actor() {
            return Err(refused("Only a person asks for that."));
        }
        let body = rotating.launch();
        let Rotating {
            before,
            named,
            returns,
            from,
            words,
            actor,
            node,
            at,
            saw,
            laid,
            ..
        } = rotating;
        // A clock that went back would end the session before what it did, and the tree would hold it as one
        // that goes on.
        let at = saw.last.map_or(at, |last| at.max(last));
        let given = &self.shared.given;
        if let Some(refusal) = given.seams.launch_missing() {
            return Err(refusal);
        }
        let folder = self.launching()?;
        // As of a first launch: what it would refuse only as the session starts is refused before the one before ends.
        if let Some(definitions) = &given.seams.definitions {
            let stands = definitions.stands(body.role.as_ref());
            stands.map_err(|error| not_launched("definition", error, self.says().as_ref()).0)?;
        }
        let mut random = || {
            given
                .entropy
                .draw()
                .map_err(|_| refused("The system gave no randomness for an id of the command."))
        };
        let (harness_id, session) = drawn(&given.declaration, node, &mut random)?;
        let id = || random().map(|random| EventId::new(at, random));
        let kept = Kept {
            session,
            run: before.run,
            agent: before.agent,
            reach: String::new(),
        };
        let launching = Launching {
            event: id()?,
            end: id()?,
            // The run is not the launch's own, so a launch that never begins ends none.
            run_end: None,
            node,
            session,
            run: before.run,
            agent: before.agent,
            harness_id: Some(harness_id.clone()),
        };
        let asked = ToPlace {
            body,
            actor: Some(actor.clone()),
            node,
            at,
            run: before.run,
            opens: false,
            agent: before.agent,
            session,
        };
        let carry = ToCarry {
            prompt: uuid_of(random()?),
            end: id()?,
            prompted: id()?,
            saw,
            before,
            returns,
            named,
            from,
            words,
            actor,
            asked,
            harness_id,
            kept,
            launching,
            laid,
        };
        Ok(Recording {
            shared: Arc::clone(&self.shared),
            fields: carry.fields(carry.launching.event),
            asks: Asks::Rotate(Box::new(carry)),
            folder,
        })
    }
}

impl Commands {
    /// The folder in which the part keeps a launch until it began, or the refusal where the part does not run.
    fn launching(&self) -> Result<PathBuf, Answer> {
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let running = running.as_ref().ok_or_else(does_not_run)?;
        Ok(running.launching.clone())
    }

    /// The daemon's log, while the part runs.
    fn says(&self) -> Option<Diagnostics> {
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        running.as_ref().map(|running| running.diagnostics.clone())
    }
}

/// The end of a session that rests, which was checked and whose job writes its record.
pub(super) struct ToRest {
    before: Before,
    actor: Actor,
    at: Timestamp,
    end: EventId,
    saw: Saw,
}

impl Commands {
    /// The command that ends the session `before` as rotated and starts nothing, not yet recorded. `saw` is
    /// what the decision saw of the session, and `at` when it was decided.
    ///
    /// # Errors
    ///
    /// The answer to one refused before anything is written: a system that gives no randomness, or a part that
    /// does not run.
    pub fn rest(
        &self,
        before: Before,
        actor: Actor,
        at: Timestamp,
        saw: Saw,
    ) -> Result<Recording, Answer> {
        let at = saw.last.map_or(at, |last| at.max(last));
        let folder = self.launching()?;
        let random = self.shared.given.entropy.draw();
        let random = random
            .map_err(|_| refused("The system gave no randomness for an id of the command."))?;
        let end = EventId::new(at, random);
        Ok(Recording {
            shared: Arc::clone(&self.shared),
            fields: EventFields {
                id: end,
                at,
                node: before.node,
                source: Source::Hive,
                run: Some(before.run),
                agent: Some(before.agent),
                session: Some(before.session),
                turn: None,
                actor: Some(actor.clone()),
                data: hive_core::event::session::Interrupted {}.into(),
            },
            asks: Asks::Rest(Box::new(ToRest {
                before,
                actor,
                at,
                end,
                saw,
            })),
            folder,
        })
    }
}

impl ToRest {
    /// Writes the end of the session and hands the part its stop: the job of the command.
    pub(super) fn record(
        self,
        shared: &Shared,
        deciding: &mut dyn Deciding,
    ) -> Result<Decided, StoreError> {
        let session = self.before.session;
        if let Err(refusal) = is_last(&self.before, shared, ErrorCode::CommandConflict) {
            return Ok(Decided::Refused(refusal));
        }
        if self.saw.went_on(session, &*deciding)? || self.saw.works_again(session, shared) {
            return Ok(Decided::Refused(went_on(session)));
        }
        let pending = match stops(&self.before, false, shared) {
            Ok(Some(pending)) => pending,
            Ok(None) => return Ok(Decided::Refused(went_on(session))),
            Err(refusal) => return Ok(Decided::Refused(refusal)),
        };
        let ended = rests(&self.before, &self.actor, self.at, self.end)
            .map_err(|error| StoreError::new(format!("the record does not make: {error}")))?;
        let text = written(&ended)?;
        // It is kept before the record is written, so that a daemon killed in between does nothing of it.
        let what = What::Stop(session);
        let path = match keep_pending(&pending, &Pending::Stop { event: self.end }) {
            Ok(path) => path,
            Err(error) => {
                not_kept(shared, &pending, &error);
                return Ok(Decided::Refused(not_taken_by_the_disk(&what, &pending)));
            }
        };
        let kept = std::slice::from_ref(&path);
        let at = append(shared, deciding, vec![text], 0, kept, None)?;
        let mut running = shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = running.as_mut() {
            running.hand(Act {
                record: Recorded { event: self.end },
                what,
                pending: Some(path),
            });
        }
        Ok(Decided::Recorded {
            event: self.end,
            at,
        })
    }
}

/// `422 command_refused` where the part of the launched sessions does not run.
fn does_not_run() -> Answer {
    refused("The part launched does not run in this daemon, so it rotates no session.")
}

/// `422 command_refused` where the session moved since the decision.
fn went_on(session: SessionId) -> Answer {
    refused(&format!(
        "The session {session} went on or ended since this was asked for. Ask again."
    ))
}

/// The text of a document that the store holds, or `None` where it holds it no longer.
fn stored_text(deciding: &mut dyn Deciding, body: &BodyRef) -> Result<Option<String>, StoreError> {
    match deciding.blobs().get(body) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
        Err(BlobError::Unknown | BlobError::Removed) => Ok(None),
        Err(BlobError::Store(error)) => Err(error),
        Err(error) => Err(StoreError::new(format!(
            "a document does not read: {error}"
        ))),
    }
}

/// What of `text`, a document that the store holds, may be sent now: the same with each value masked that the vault guards
/// by now, or `None` where it holds none. Whoever kept it masked what the vault guarded then, and hours can lie between
/// the two. The answer refuses one that cannot be searched, and nothing ended by then.
fn masked_again(shared: &Shared, text: &str) -> Result<Option<String>, Answer> {
    let Some(sanitizer) = &shared.given.seams.sanitizer else {
        return Err(refused(
            "This daemon has no sanitizer, and a handoff that nobody searched for your secrets is not sent.",
        ));
    };
    match sanitizer.mask(text.as_bytes()) {
        Ok(Masked::Clean) => Ok(None),
        // A value can end within a character, and what is left of that character is no text.
        Ok(Masked::Rewritten(rewritten)) => {
            Ok(Some(String::from_utf8_lossy(rewritten.text()).into_owned()))
        }
        Ok(Masked::Held(_)) => Err(refused(
            "The handoff that is kept could not be searched for your secrets to its end, so it is not sent. Rotate with a pack.",
        )),
        Err(Closed(why)) => Err(refused(&format!(
            "The handoff that is kept could not be searched for your secrets: {why}. Ask again in a moment, and where that stays so, hive secrets check says what is wrong."
        ))),
    }
}

impl ToCarry {
    /// The id that the harness is given for the session.
    pub(super) fn harness_id(&self) -> &ExternalId {
        &self.harness_id
    }

    /// The fields of an event under `id` at the session, whose data the job makes.
    fn fields(&self, id: EventId) -> EventFields {
        EventFields {
            id,
            at: self.asked.at,
            node: self.asked.node,
            source: Source::Hive,
            run: Some(self.kept.run),
            agent: Some(self.kept.agent),
            session: Some(self.kept.session),
            turn: None,
            actor: Some(self.actor.clone()),
            data: hive_core::event::session::Interrupted {}.into(),
        }
    }

    /// Asks where the session runs, writes the record, and hands the part what is to be done: the job of the
    /// command. `folder` is where a launch is kept until it began.
    pub(super) fn record(
        mut self,
        shared: &Shared,
        deciding: &mut dyn Deciding,
        folder: &Path,
    ) -> Result<Decided, StoreError> {
        let session = self.before.session;
        let elsewhere = if self.returns {
            ErrorCode::CommandRefused
        } else {
            ErrorCode::CommandConflict
        };
        if let Err(refusal) = is_last(&self.before, shared, elsewhere) {
            return Ok(Decided::Refused(refusal));
        }
        if self.saw.went_on(session, &*deciding)? || self.saw.works_again(session, shared) {
            return Ok(Decided::Refused(went_on(session)));
        }
        let stops = match stops(&self.before, self.returns, shared) {
            Ok(stops) => stops,
            Err(refusal) => return Ok(Decided::Refused(refusal)),
        };
        if stops.is_none()
            && let Err(refusal) = left_nothing(session, &self.named, shared)
        {
            return Ok(Decided::Refused(refusal));
        }
        if let Some(laid) = self.laid.take() {
            deciding.goes_by(laid);
        }
        let RunsAt {
            placed,
            cap,
            workspace,
            profile,
            ..
        } = match runs_at(shared, deciding, &self.asked)? {
            Ok(runs) => runs,
            Err(refusal) => return Ok(Decided::Refused(refusal)),
        };
        let of_the_words = self.fields(self.prompted);
        // The store of bodies keeps the text of the document and of the prompt, each by itself.
        let StartsFrom {
            cause,
            how,
            document,
        } = self.from;
        let (document, body) = match document {
            Document::Stored(body) => {
                let Some(text) = stored_text(deciding, &body)? else {
                    return Ok(Decided::Refused(refused(
                        "The document that the next session was to start from is no longer kept. Rotate with a pack.",
                    )));
                };
                match masked_again(shared, &text) {
                    Err(refusal) => return Ok(Decided::Refused(refusal)),
                    Ok(None) => (text, body),
                    Ok(Some(masked)) => match kept_text(shared, deciding, &masked)? {
                        Ok(body) => (masked, body),
                        Err(refusal) => return Ok(Decided::Refused(refusal)),
                    },
                }
            }
            Document::Made(text) => match kept_text(shared, deciding, &text)? {
                Ok(body) => (text, body),
                Err(refusal) => return Ok(Decided::Refused(refusal)),
            },
        };
        self.asked.body.brief = match &self.words {
            Some(words) => format!("{document}\n\n{words}"),
            None => document,
        };
        let keep = |text: &str| kept_text(shared, deciding, text);
        let said = match self.words.as_deref().map(keep).transpose()? {
            None => None,
            Some(Ok(body)) => Some(body),
            Some(Err(refusal)) => return Ok(Decided::Refused(refusal)),
        };
        let (id, at) = (self.launching.event, self.asked.at);
        let next = Next {
            session: self.kept.session,
            node: self.asked.node,
            cause,
            how,
            body,
        };
        let made = rotated(&self.before, next, &self.actor, at, [self.end, id]);
        let mut made: Vec<Event> =
            made.map_err(|error| StoreError::new(format!("the record does not make: {error}")))?;
        // The record of the command is the last that was made. What the log keeps of the placement stands
        // before it, and the prompt after it.
        let launched = made
            .pop()
            .ok_or_else(|| StoreError::new("a rotation has no record"))?;
        let mut texts = made
            .iter()
            .chain(&placed.events)
            .chain([&launched])
            .map(written)
            .collect::<Result<Vec<String>, StoreError>>()?;
        let record = texts.len() - 1;
        if let Some(body) = said {
            let prompted = Prompted::new(Some(self.prompt.clone()), body);
            texts.push(text_of(EventFields {
                data: prompted.into(),
                ..of_the_words
            })?);
        }

        let mut launch = Launch::new(
            self.kept.session,
            placed.placement,
            workspace,
            profile,
            self.asked.body.brief,
        );
        launch.harness_id = Some(self.harness_id);
        launch.role = self.asked.body.role;
        launch.prompt = Some(self.prompt);
        launch.cap = cap;

        // Both are kept before the record is written, so that a daemon killed at any step after finds both or
        // neither, and does nothing of one whose record the log does not hold.
        let mut kept: Vec<PathBuf> = Vec::new();
        let mut acts = Vec::new();
        let mut after = None;
        let off = Arc::new(OnceLock::new());
        if let Some(pending) = stops {
            let what = What::Stop(self.before.session);
            match keep_pending(&pending, &Pending::Stop { event: self.end }) {
                Ok(path) => {
                    kept.push(path.clone());
                    after = Some(After {
                        session: self.before.session,
                        stop: path.clone(),
                        off: Arc::clone(&off),
                    });
                    acts.push(Act {
                        record: Recorded { event: self.end },
                        what,
                        pending: Some(path),
                    });
                }
                Err(error) => {
                    not_kept(shared, &pending, &error);
                    return Ok(Decided::Refused(not_taken_by_the_disk(&what, &pending)));
                }
            }
        }
        let next = self.kept.clone();
        let what = What::Launch(Box::new(launch), self.kept, How::Next { how, after });
        match keep_launching(folder, &self.launching) {
            Ok(path) => {
                kept.push(path.clone());
                acts.push(Act {
                    record: Recorded { event: id },
                    what,
                    pending: Some(path),
                });
            }
            Err(error) => {
                for path in &kept {
                    let _ = std::fs::remove_file(path);
                }
                not_kept(shared, folder, &error);
                return Ok(Decided::Refused(not_taken_by_the_disk(&what, folder)));
            }
        }
        let at = append(shared, deciding, texts, record, &kept, Some(&next))?;
        if let Some(running) = shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            if let Some(holding) = running.held.get_mut(self.before.session) {
                holding.onward = Some(Onward {
                    session: self.launching.session,
                    off,
                });
            }
            for act in acts {
                running.hand(act);
            }
        }
        Ok(Decided::Recorded { event: id, at })
    }
}

/// Holds that the agent of the session `before` goes on in no other one by now: the refusal of the code `elsewhere`
/// names that one. It is asked first, since the rotation that began that session also ended this one, and "it ended"
/// would say less. The launches under way are asked for before what the part holds: one is under way until the part
/// holds its session.
fn is_last(before: &Before, shared: &Shared, elsewhere: ErrorCode) -> Result<(), Answer> {
    let session = before.session;
    let goes_on = |other: SessionId| {
        let words = format!("The agent goes on in the session {other} already.");
        problem(&Problem::new(elsewhere, words), &[])
    };
    match shared.launch_of(before.agent) {
        Some(own) if own == session => {
            return Err(refused(&format!(
                "The session {session} is still being launched. Ask again in a moment."
            )));
        }
        Some(other) => return Err(goes_on(other)),
        None => {}
    }
    let running = shared.running.lock();
    let running = running.unwrap_or_else(PoisonError::into_inner);
    let running = running.as_ref().ok_or_else(does_not_run)?;
    let mut others = running.held.values().map(|holding| &holding.kept);
    let other = others.find(|kept| kept.agent == before.agent && kept.session != session);
    let Some(other) = other.map(|kept| kept.session) else {
        return Ok(());
    };
    if running.is_over(&other) {
        return Err(refused(&format!(
            "The process that Hive ran in the session {other} of this agent is over, and Hive has not finished with that session. Ask again in a moment."
        )));
    }
    Err(goes_on(other))
}

/// Holds that nothing is left of a process that Hive ran in the session `session`, which nothing runs by the log or by the
/// word of the person, and which the part does not hold. `named` is the harness's id of it. Where what was kept of it did not read as the daemon started, the
/// part takes it up no more, and its harness may run.
fn left_nothing(session: SessionId, named: &ExternalId, shared: &Shared) -> Result<(), Answer> {
    let folder = {
        let running = shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let running = running.as_ref().ok_or_else(does_not_run)?;
        hive_claude::launch::folder(&running.sessions, named)
    };
    if [KEPT, REACH, TREE]
        .iter()
        .all(|name| absent(&folder.join(name)))
    {
        return Ok(());
    }
    Err(refused(&format!(
        "Hive has not finished with its last process in the session {session}, which may run. Ask again in a minute. Where this stays so, the log of the daemon says what of that session does not read."
    )))
}

/// Where the stop of the session `before` is kept, where it lives, and `None` where it had ended, or the refusal
/// where it cannot be stopped. `returns` is [`Rotating::returns`].
///
/// One that ended by itself, as where its process was lost, is let go here, by the same gate as where Hive goes on with it
/// in its place ([`Shared::makes_room`]). So its next session begins once nothing of the last process runs, each line of it was
/// read and its end is written, and until then the rotation is refused.
fn stops(before: &Before, returns: bool, shared: &Shared) -> Result<Option<PathBuf>, Answer> {
    let session = before.session;
    let (folder, pending, ended) = {
        let running = shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let running = running.as_ref().ok_or_else(does_not_run)?;
        match (before.end, running.held.get(&session)) {
            (Some(_), None) => return Ok(None),
            (None, None) if returns => return Ok(None),
            // The process of Hive is over and the log holds no end, as where the person took the session up in a terminal since.
            (None, Some(_)) if running.is_over(&session) => {
                return Err(refused(&format!(
                    "The process that Hive ran in the session {session} is over, and the log says that the session goes on. Where you went on with it in a terminal, close it there first. Else ask again in a moment."
                )));
            }
            (end, Some(holding)) => (holding.folder.clone(), holding.pending(), end.is_some()),
            (None, None) => {
                return Err(refused(&format!(
                    "This daemon holds no session {session}: it ended, or Hive did not launch it."
                )));
            }
        }
    };
    if ended {
        // One that ended by itself is held on, as its harness may run where it was only told to have ended.
        let room = shared.makes_room(session, &folder).map(|()| None);
        return room.map_err(|_| {
            refused(&format!(
                "The session {session} ended, and Hive has not finished with its last process. Ask again in a minute."
            ))
        });
    }
    if has_stop(&folder) {
        return Err(refused(&format!(
            "The session {session} is being stopped already."
        )));
    }
    // The stop would go ahead of it, and no later session would know of it.
    if keeps_a_prompt(&folder) {
        return Err(refused(&format!(
            "A prompt is still on its way to the session {session}. Ask again in a moment."
        )));
    }
    Ok(Some(pending))
}
