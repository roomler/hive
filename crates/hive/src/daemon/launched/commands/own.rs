//! Hive goes on with a session of which nothing runs: it starts one process of the harness on it, in its place.
//!
//! The session keeps its ids, in Hive and in the harness, and its conversation. It is the session that the person
//! started in a terminal and closed, or one that Hive ran before. What comes here was found by whoever asks: where the
//! session stood, and that its process is gone (`daemon/hub/own.rs`). Nobody takes that for good: the part asks
//! once more right before the process starts ([`Lets::stands_still`](super::super::part::Lets::stands_still)).
//!
//! **No budget and no role is asked for here.** Whoever asks has done so before, or refuses a session that has one.
//!
//! **Two processes on one session would spoil its conversation**, since both write into one file. So this refuses a
//! session that the part holds or whose launch is under way, in the job of the command, where no other command comes
//! between, and one in whose folder something of an earlier process may be left.
//!
//! The record is `session.resumed` with the person as the actor, and it has no field for the words of the person:
//! they stand as `session.prompted` before it, in the same append. So what the part counts from the record on is what
//! the new process did, and the log holds neither without the other. Both are in the log before the process starts,
//! and so before the words go into its stream: whoever reads what it says of them finds whose they are.

use core::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use hive_adapter::Launch;
use hive_api::server::Answer;
use hive_core::actor::Actor;
use hive_core::event::session::{Prompted, Resumed};
use hive_core::event::{EventFields, EventId, Source};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Scope, StoreError};
use hive_store::projections::tree::last::Mark;

use super::{
    Asked, Asks, Commands, Recording, account, kept_text, not_launched, refused, text_of, uuid_of,
};
use crate::daemon::hub::own::Proof;
use crate::daemon::launched::part::{
    COMES, How, Kept, Launching, RUNS, Shared, What, each_event, is_over, launching_of,
};
use crate::daemon::served::Deciding;

/// Where a session stood when its last process went, as whoever asks found it.
#[derive(Clone, Debug)]
pub struct Stood {
    /// Hive's id of the session.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The id that the harness gave it.
    pub harness_id: ExternalId,
    /// The model, the effort, the account and the rest with which it goes on.
    pub placement: Placement,
    /// The folder in which it worked. The harness finds its conversation from there alone.
    pub workspace: PathBuf,
    /// The folder of the profile that holds its conversation.
    pub profile: PathBuf,
    /// The file of its conversation as it was then.
    pub file: OfTheFile,
    /// What proved that no process runs it.
    pub by: Proof,
    /// Whether the person said that they closed it on another system.
    pub is_closed_there: bool,
}

/// What the person says in the command of what nobody can prove.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Assured {
    /// They closed the session on another system.
    pub is_closed_there: bool,
    /// They know that so many events of the log are lost.
    pub knows: Option<NonZeroU32>,
}

/// What tells that somebody wrote in the file of a conversation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OfTheFile {
    /// How long it is.
    pub length: u64,
    /// When it was last written.
    pub written: Timestamp,
}

/// How a session stood as its command was recorded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Before {
    /// The time of the record. Whatever the log holds of the session behind it, Hive did not do.
    pub at: Timestamp,
    /// The file of its conversation.
    pub file: OfTheFile,
    /// What proved that no process runs it. Right before the start the log holds the record of Hive, so that is not proven
    /// a second time.
    pub by: Proof,
    /// Whether the person said that they closed it on another system.
    pub is_closed_there: bool,
}

/// A command to go on with a session, as the door let it through.
pub(super) struct GoesOn {
    stood: Stood,
    /// What the person says first, with the id of that prompt.
    text: Option<(String, ExternalId)>,
    launching: Launching,
    /// The id of the event that holds the prompt.
    said: EventId,
    /// The folder of the session.
    folder: PathBuf,
}

impl Commands {
    /// The command that goes on with the session that `stood` names, with `text` as the next prompt of the person, where
    /// there is one. Nothing is written yet.
    ///
    /// # Errors
    ///
    /// The refusal, in words for the person: of anybody but a person, without the part or a seam, and of a session that
    /// Hive runs.
    pub fn goes_on(
        &self,
        asked: &Asked<'_>,
        stood: Stood,
        text: Option<String>,
    ) -> Result<Recording, Answer> {
        let Some(Actor::Person { .. }) = asked.actor else {
            return Err(refused(ONLY_A_PERSON));
        };
        let seams = &self.shared.given.seams;
        if let Some(refusal) = seams.launch_missing() {
            return Err(refusal);
        }
        let running = self.shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        let Some(running) = running.as_ref() else {
            return Err(refused(NOT_RUNNING));
        };
        let account = account(&stood.placement);
        if let Some(logins) = &seams.logins {
            (logins.stands(account))
                .map_err(|error| not_launched("login", error, Some(&running.diagnostics)).0)?;
        }
        let folder = hive_claude::launch::folder(&running.sessions, &stood.harness_id);
        if running.held.get(&stood.session).is_some() && !is_over(&folder) {
            let comes = self.shared.may_come(stood.session, &folder);
            return Err(refused(if comes { COMES } else { RUNS }));
        }
        let random = || {
            let drawn = self.shared.given.entropy.draw();
            drawn.map_err(|_| refused("The system gave no randomness for an id of the command."))
        };
        let id = || Ok::<_, Answer>(EventId::new(asked.at, random()?));
        let (event, end, said) = (id()?, id()?, id()?);
        let text = match text {
            Some(text) => Some((text, uuid_of(random()?))),
            None => None,
        };
        let launching = Launching {
            event,
            end,
            // Its run began long before, and goes on whatever comes of this.
            run_end: None,
            node: asked.node,
            session: stood.session,
            run: stood.run,
            agent: stood.agent,
            harness_id: Some(stood.harness_id.clone()),
        };
        let fields = EventFields {
            id: event,
            at: asked.at,
            node: asked.node,
            source: Source::Hive,
            run: Some(stood.run),
            agent: Some(stood.agent),
            session: Some(stood.session),
            turn: None,
            actor: asked.actor.cloned(),
            data: Resumed {
                rotation: None,
                placement: None,
            }
            .into(),
        };
        Ok(Recording {
            shared: Arc::clone(&self.shared),
            fields,
            asks: Asks::GoesOn(Box::new(GoesOn {
                stood,
                text,
                launching,
                said,
                folder,
            })),
            folder: running.launching.clone(),
        })
    }
}

/// What the part does for a return, what is kept of it until it began, and the texts that stand before its record.
type Placed = (What, Launching, Vec<String>);

impl GoesOn {
    /// Makes the folder of the session ready, and gives what the part does, with the text that stands before the record
    /// `fields`, or the answer that refuses it. It runs in the job of the command, so
    /// no other command of the daemon comes between this look and the record, which it puts behind the end of the last
    /// process. `kept` is the folder of the launches that are under way.
    pub(super) fn placed(
        self,
        shared: &Shared,
        deciding: &mut dyn Deciding,
        fields: &mut EventFields,
        kept: &Path,
    ) -> Result<Result<Placed, Answer>, StoreError> {
        let Self {
            stood,
            text,
            launching,
            said,
            folder,
        } = self;
        let is_beginning = shared.beginning().contains_key(&stood.session);
        let under_way = launching_of(kept, stood.agent);
        if is_beginning {
            return Ok(Err(refused(RUNS)));
        }
        // A start that an earlier daemon left and that is not settled yet: nobody knows whether anything runs.
        if under_way == Some(stood.session) {
            return Ok(Err(refused(COMES)));
        }
        // A rotation may have begun the next session of the agent since somebody looked whether there is one.
        if under_way.is_some() || shared.holds_another(stood.agent, stood.session) {
            return Ok(Err(refused(ANOTHER_BEGINS)));
        }
        if let Err(why) = shared.makes_room(stood.session, &folder) {
            return Ok(Err(refused(why)));
        }
        fields.at = behind(deciding, stood.session, fields.at)?;
        let mut texts = Vec::new();
        let (brief, prompt) = match text {
            Some((text, prompt)) => {
                let body = match kept_text(shared, deciding, &text)? {
                    Ok(body) => body,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                texts.push(text_of(EventFields {
                    id: said,
                    data: Prompted::new(Some(prompt.clone()), body).into(),
                    ..fields.clone()
                })?);
                (text, Some(prompt))
            }
            None => (String::new(), None),
        };
        let mut launch = Launch::new(
            stood.session,
            stood.placement,
            stood.workspace,
            stood.profile,
            brief,
        );
        launch.harness_id = Some(stood.harness_id);
        launch.prompt = prompt;
        let kept = Kept {
            session: stood.session,
            run: stood.run,
            agent: stood.agent,
            reach: String::new(),
        };
        let left = Before {
            at: fields.at,
            file: stood.file,
            by: stood.by,
            is_closed_there: stood.is_closed_there,
        };
        let what = What::Launch(Box::new(launch), kept, How::InItsPlace(left));
        Ok(Ok((what, launching, texts)))
    }
}

/// The first moment from `asked` on behind each end that the log holds of `session`, and behind each start of a process of
/// Hive. The command waited for its turn at the log, and the end of the last process may have come meanwhile. The record of
/// the next one would stand in front of that end, which would be read as its own.
///
/// A terminal that came meanwhile stays behind the record. So the look right before the process starts sees it, as it
/// sees whatever came into the session since ([`Lets::stands_still`](super::super::part::Lets::stands_still)).
fn behind(
    deciding: &dyn Deciding,
    session: SessionId,
    asked: Timestamp,
) -> Result<Timestamp, StoreError> {
    let (mut last, mut read) = (None, Ok(()));
    deciding.view(&mut |log| {
        read = each_event(log, &Scope::Session(session), &mut |event| {
            let mark = Mark::of(event).filter(|mark| *mark != Mark::Taken);
            last = last.max(mark.map(|_| event.at));
        });
    });
    read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
    let next = last.and_then(|last| last.checked_add(Duration::from_millis(1).ok()?));
    Ok(next.map_or(asked, |next| next.max(asked)))
}

/// Nobody else may: an agent or a rule would take a session of the person over.
const ONLY_A_PERSON: &str = "Only the person goes on with a session that ended.";

/// Another session of the agent is on its way.
const ANOTHER_BEGINS: &str =
    "Hive starts another session of this agent right now. Ask again in a minute.";

/// The part does not run.
const NOT_RUNNING: &str =
    "The part launched does not run in this daemon, so it goes on with no session.";
