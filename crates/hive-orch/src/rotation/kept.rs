//! The document that is kept of a session, and how it stands to what the session did since.
//!
//! A session has one where it wrote a handoff (`session.handed_off`), and from its launch on where it is a
//! later generation: the handoff or the pack that it started from, which its launch names. So a session
//! whose launch never began still has the document that it was to go on from.
//!
//! The document is current while the log holds no prompt and no work of the agent that it cannot tell of. A
//! prompt shows in the log as the prompt that Hive sent (`session.prompted`), and as the turn that it starts,
//! which is all that the log holds of a prompt that the person typed in a terminal. Whatever names a turn says that
//! this turn was. Work is a start or an end of a turn, a call of a tool or the end of one, a permission that was
//! asked for or decided, and a request that the model answered (`is_work`), of the agent and of a worker in the
//! session. That a worker began shows as the call that began it. A handoff tells of what the agent knew as it
//! answered: the turns that were over by then, and the turn that took the question in up to its last end
//! (`rotation/question.rs`). Each other one outdoes it, and so does work behind that end. One that came of a question to
//! which the log has no answer may tell of less, so it is old at once. The document that a session started from tells of
//! no turn of it, so the first one outdoes that.
//!
//! The harness asks the model for more than the work needs, as for a title or for a prompt to suggest. Telemetry
//! alone writes such a request, and the transcript writes those of the work, so the source tells the two apart. One of
//! the work that telemetry alone has is taken for such a one, as where the harness gives it a name that this build does
//! not know. A request comes some seconds late into the log, and a good handoff stays current then: its
//! time says that it was before the answer. Where the clock was set back in between, it can make one old.
//!
//! **The two orders of the log.** An event has its place in the log and its time, and the two can differ: a hook
//! that waited in the spool comes late, a better source of an event gives it a new place, and the clock of a
//! machine is set back.
//!
//! | What | Goes by | What the other order would say |
//! |---|---|---|
//! | what Hive writes itself: a prompt, a launch, a handoff | its place, since Hive writes it as it happens | by its time a prompt of after a handoff stands before it, once the clock was set back |
//! | a turn of which the log did not know before the answer, by any event that names it | its place alone: that the log has it is enough | by its time a turn of after the handoff is missed, once the clock was set back |
//! | a turn that began between the question and the answer | its place and its time: both have to be of before the end of the answer | by one alone a turn of after it is missed, as its hooks came late or the clock was set back |
//! | work in a turn of before the question or in that of the question, or of a worker that the log knew before the handoff | its time: later than the last end of the answer, or as late as the handoff where it comes behind that | by its place a hook that came late outdoes the handoff |
//! | a request, which names no turn | its time, in the same way | by its place the request of the answer itself outdoes the handoff, since a transcript is read after the fact |
//! | a worker of which the log did not know before the handoff, but for its requests | its place alone | by its time it is missed, once the clock was set back |
//! | one more end of the turn that answered | its place: that turn ended before, so it went on | by its time it is missed, once the clock was set back |
//! | the last end of a turn, for [`Documents::stopped`] | its time, and its place behind a prompt of Hive | by its place the end of an earlier turn that comes late is the last one |
//!
//! Where the two leave a doubt the document is called old: that costs a turn, and one that is wrongly called current
//! loses work. So work at the time of the handoff itself counts, and so does work at that of the last end of the
//! answer, but for what the adapter closes with the turn and for a request ([`worked_at`]). What a clock that was set
//! back hides is work of a turn that the handoff tells of, work of a worker that was there, and a request: each is
//! taken for a hook that came late, until the turn that answered ends once more.
//!
//! **What it asks of whoever writes the handoff down.** The turn of the question can end more than once, and no event
//! says which of its ends the handoff was read at. So the words are read behind the last end that the log holds, and
//! it is known then that nothing sends the agent on: `listen.rs` gives the words of no other answer
//! ([`Answer::words`](super::listen::Answer::words)). That holds for the handoff of an idle session as well, which
//! is only kept. Where a hook of the person's sends the agent on at each end, one that is written down at the first
//! end is called old at the second, and no answer comes of one that is asked for after it.
//!
//! An agent that was asked for a handoff and wrote none is not asked again before the person prompts it, through Hive
//! or in the harness itself ([`Documents::refused`]). Hive's question is a prompt like any other in the log, and it is known by its
//! text, whoever had it sent, and by that of an earlier build ([`questions`]).
//!
//! A turn that somebody stopped says that they are there, and policy leaves the session to them until it is
//! prompted again ([`Documents::stopped`]). That goes by the times where no prompt of Hive stands between, so
//! once the clock was set back a stop can count as over, or as the last word for as long as the clock went back.
//!
//! [`Documents`] is given the events of one session in the order of the log, by whoever reads it when it is
//! asked. What a worker in it does counts behind the answer that the document came of and nowhere else: until then it
//! works for the turn that began it.
//!
//! [`Prompts`] is given them as well, and says to a pack who gave a prompt that Hive sent. The harness writes
//! such a prompt down as one that nobody named.

use core::iter;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::{CarryHow, Prompted};
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{Data, Event, Source};
use hive_core::id::{AgentId, TurnId};
use hive_core::spine::TurnEndCause;
use hive_core::time::Timestamp;
use sha2::{Digest as _, Sha256};

use super::decide::Kept;
use super::question::{Question, Runs};
use crate::handoff::ask;
use crate::pack::gather::{Giver, Givers};

/// The reference under which a text is kept as a body.
pub fn reference(text: &str) -> BodyRef {
    let mut name = "sha256:".to_owned();
    for byte in Sha256::digest(text) {
        name.push_str(&format!("{byte:02x}"));
    }
    // A digest in this form is a reference.
    BodyRef::try_from(name).unwrap_or_else(|error| unreachable!("{error}"))
}

/// The questions for a handoff as the log names a prompt: that of this build first, and those of earlier ones
/// ([`ask::EARLIER`]).
pub fn questions() -> Vec<BodyRef> {
    let earlier = (ask::EARLIER.iter()).filter_map(|one| BodyRef::try_from((*one).to_owned()).ok());
    iter::once(reference(&ask::prompt()))
        .chain(earlier)
        .collect()
}

/// Whether this event is work of the agent that it names, and no mere word on it. A request that the model answered
/// is, but for one that telemetry tells of: the harness made that one beside the work, as for a title.
pub(super) fn is_work(event: &Event) -> bool {
    match &event.data {
        Data::TurnStarted(_)
        | Data::TurnEnded(_)
        | Data::ToolCalled(_)
        | Data::ToolFinished(_)
        | Data::PermissionRequested(_)
        | Data::PermissionDecided(_) => true,
        Data::ModelRequestCompleted(_) => event.source != Source::Telemetry,
        _ => false,
    }
}

/// How much earlier than its turn ended the hook of the end can say that it did, in milliseconds. It says when the system
/// made its process, and a system keeps that by the ticks of its timer: a hundredth of a second on Linux, and a
/// sixty-fourth of one on Windows. The rest is for what is cut off below a millisecond.
const TICK_MS: i64 = 20;

/// When this event worked, if it is work, and whether it counts as behind an end of its turn at that very time.
///
/// What the adapter closes with a turn does not: a no, and the end of a call that was refused or cut off. It stands
/// behind the end in the log and has its time to the millisecond, and would else take the answer of each turn that lost
/// the hook of a call. Any other work of that time leaves a doubt, so it counts. That takes the answer of no turn while
/// the clock runs, since the model answers once more between the last call of a turn and its end. A hook that does not
/// say when it came, as an older one of Hive's, has the time at which the daemon reads it, anew for each of its events:
/// such a closing can lie a millisecond behind the end then, and makes the document old.
///
/// Neither does a request, which ends before the hooks of the end begin. The transcript says its time to the
/// millisecond, and the hook of the end only to the tick ([`TICK_MS`]), so the last request of a turn can have a later
/// time than the end that came of it. It counts as of so much earlier: no model answers the next one within those
/// milliseconds.
pub fn worked_at(event: &Event) -> Option<(Timestamp, bool)> {
    if matches!(event.data, Data::ModelRequestCompleted(_)) {
        let earlier = Timestamp::from_unix_millis(event.at.unix_millis() - TICK_MS);
        return is_work(event).then_some((earlier.unwrap_or(event.at), false));
    }
    let is_of_before = match &event.data {
        Data::PermissionDecided(decided) => decided.verdict == PermissionVerdict::Deny,
        Data::ToolFinished(finished) => {
            matches!(
                finished.outcome,
                ToolOutcome::Refused | ToolOutcome::Interrupted
            )
        }
        _ => false,
    };
    is_work(event).then_some((event.at, !is_of_before))
}

/// The document that is kept of a session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Document {
    /// The document, as a body.
    pub body: BodyRef,
    /// Whether it is a handoff or a pack.
    pub how: CarryHow,
}

/// What a document of the session tells of, and whether something else came.
#[derive(Clone, Debug, Default)]
struct Tells {
    /// It tells of each turn that the log knew before this place.
    until: u64,
    /// The turn that wrote it, and when that turn finished last before the record of the document.
    answer: Option<(TurnId, Timestamp)>,
    /// Whether the log has a prompt, a turn or work that it does not tell of.
    outdone: bool,
}

impl Tells {
    /// Takes an event in a turn, with the place at which the log knew first of it, or work that names no turn. Gives
    /// whether it can tell of that.
    fn meets(&mut self, turn: Option<(TurnId, u64)>) -> bool {
        // The document that a session started from tells of nothing in it.
        let told = turn.map_or(self.until > 0, |(_, known)| known < self.until);
        self.outdone |= !told;
        told
    }

    /// Whether this work is behind the last end of the turn that wrote it.
    fn is_read_before(&self, worked: Option<(Timestamp, bool)>) -> bool {
        (self.answer).is_some_and(|(_, end)| worked > Some((end, false)))
    }

    /// Whether this event is in the turn that wrote it.
    fn is_written_in(&self, event: &Event) -> bool {
        event.turn.is_some() && event.turn == self.answer.map(|(turn, _)| turn)
    }
}

/// The last question for a handoff, until the handoff is there.
#[derive(Clone, Debug)]
struct Asked {
    question: Question,
    /// Whether Hive prompted the session again since.
    is_over: bool,
}

/// The last document of a session.
#[derive(Clone, Debug)]
struct Last {
    document: Document,
    /// When Hive wrote it down, and its place in the log.
    at: Timestamp,
    place: u64,
    tells: Tells,
}

/// The last end of a turn.
#[derive(Clone, Copy, Debug)]
struct End {
    at: Timestamp,
    cut: bool,
    turn: TurnId,
}

/// What the events of one session say of its documents.
#[derive(Clone, Debug)]
pub struct Documents {
    questions: Vec<BodyRef>,
    /// The agent of the session. Any other that the log names there is a worker.
    agent: AgentId,
    /// The place at which the log knew first of each worker in the session.
    workers: BTreeMap<AgentId, u64>,
    /// How many events were taken.
    place: u64,
    /// The place at which the log knew first of each turn.
    turns: BTreeMap<TurnId, u64>,
    /// Whether the agent is in one.
    runs: Runs,
    asked: Option<Asked>,
    /// The last document.
    last: Option<Last>,
    /// Whether the agent was asked since the person prompted it, and wrote nothing since.
    refused: bool,
    /// The place of the last question for a handoff.
    asked_at: u64,
    /// The turn that began last, or the prompt that Hive sent last, of which nothing says the turn.
    began: Option<(Timestamp, Option<TurnId>)>,
    /// The last end of a turn since Hive prompted the session.
    ended: Option<End>,
}

impl Documents {
    /// Those of a session of the agent `agent` of which nothing was read yet.
    pub fn new(agent: AgentId) -> Self {
        Self {
            questions: questions(),
            agent,
            workers: BTreeMap::new(),
            place: 0,
            turns: BTreeMap::new(),
            runs: Runs::default(),
            asked: None,
            last: None,
            refused: false,
            asked_at: 0,
            began: None,
            ended: None,
        }
    }

    /// Takes the next event of the session. An event that this build cannot read has no way in here, and nobody knows
    /// what it says: whoever meets one behind the document calls that old.
    pub fn take(&mut self, event: &Event) {
        let Some(agent) = event.agent else { return };
        self.place += 1;
        if agent != self.agent {
            return self.hosts(agent, event);
        }
        match &event.data {
            Data::SessionHandedOff(handed) => {
                let document = Document {
                    body: handed.body.clone(),
                    how: CarryHow::Handoff,
                };
                let tells = self.tells();
                self.last = Some(self.written(document, event, tells));
                self.refused = false;
            }
            Data::SessionLaunched(launched) => {
                if let Some(carry) = &launched.carry {
                    let document = Document {
                        body: carry.body.clone(),
                        how: carry.how,
                    };
                    self.last = Some(self.written(document, event, Tells::default()));
                }
            }
            Data::SessionPrompted(prompted) => self.is_prompted(prompted, event),
            Data::TurnStarted(_) => {
                self.does(event);
                self.began = self.began.max(Some((event.at, event.turn)));
            }
            Data::TurnEnded(ended) => {
                self.does(event);
                let Some(turn) = event.turn else { return };
                let (at, cut) = (event.at, ended.cause == (TurnEndCause::Interrupted {}));
                // Of two ends at one time the stop is the last word.
                if (self.ended).is_none_or(|end| (end.at, end.cut) <= (at, cut)) {
                    self.ended = Some(End { at, cut, turn });
                }
            }
            Data::TurnReported(_) => {
                self.does(event);
                // The person typed the prompt of this turn into the harness. That of a turn of before the question can
                // be told of behind it.
                let known = event.turn.and_then(|turn| self.turns.get(&turn));
                let is_behind = known.is_some_and(|known| *known > self.asked_at);
                if is_behind && matches!(event.actor, Some(Actor::Person { .. })) {
                    self.refused = false;
                }
            }
            _ => self.does(event),
        }
    }

    /// The document that this event writes down, the last one from now on.
    fn written(&self, document: Document, event: &Event, tells: Tells) -> Last {
        Last {
            document,
            at: event.at,
            place: self.place,
            tells,
        }
    }

    /// What the handoff that is written down here tells of: of all that the log has, where the agent answered behind it.
    fn tells(&mut self) -> Tells {
        let asked = self.asked.take();
        let ending = asked.as_ref().and_then(|asked| asked.question.ending());
        let is_told = match (&asked, &ending) {
            (None, _) => true,
            (Some(asked), Some(ending)) => !asked.is_over && asked.question.is_told(ending),
            (Some(_), None) => false,
        };
        Tells {
            until: self.place,
            answer: ending.map(|ending| (ending.turn, ending.at)),
            outdone: !is_told,
        }
    }

    /// Takes an event of the worker `agent` in the session.
    fn hosts(&mut self, agent: AgentId, event: &Event) {
        let known = *self.workers.entry(agent).or_insert(self.place);
        let worked = worked_at(event);
        if worked.is_none() {
            return;
        }
        if let Some(asked) = &mut self.asked {
            asked.question.works_beside(event);
        }
        if let Some(last) = &mut self.last {
            // A transcript is read after the fact, so its place says nothing of a request.
            let is_new =
                known > last.place && !matches!(event.data, Data::ModelRequestCompleted(_));
            last.tells.outdone |=
                is_new || last.tells.is_read_before(worked) || event.at >= last.at;
        }
    }

    /// Hive sent this prompt: whatever the log holds came before it, and no document tells of it.
    fn is_prompted(&mut self, prompted: &Prompted, event: &Event) {
        if let Some(last) = &mut self.last {
            last.tells.outdone = true;
        }
        if self.questions.contains(&prompted.body) {
            let before: BTreeSet<TurnId> = self.turns.keys().copied().collect();
            self.asked = Some(Asked {
                question: Question::new(prompted.prompt.clone(), event.at, before, self.runs),
                is_over: false,
            });
            self.refused = true;
            self.asked_at = self.place;
        } else {
            if let Some(asked) = &mut self.asked {
                asked.is_over = true;
            }
            if matches!(event.actor, Some(Actor::Person { .. })) {
                self.refused = false;
            }
        }
        self.began = Some((event.at, None));
        self.ended = None;
    }

    /// Takes what the agent did, or what is told of a turn of it.
    fn does(&mut self, event: &Event) {
        if let Some(asked) = &mut self.asked {
            asked.question.take(event);
        }
        let is_first = (event.turn).is_some_and(|turn| !self.turns.contains_key(&turn));
        self.runs.take(event, is_first);
        let worked = worked_at(event);
        if event.turn.is_none() && worked.is_none() {
            return;
        }
        let place = self.place;
        let turn = (event.turn).map(|turn| (turn, *self.turns.entry(turn).or_insert(place)));
        if let Some(Last { at, tells, .. }) = &mut self.last
            && tells.meets(turn)
            && worked.is_some()
        {
            // A hook of before that came late, unless the turn that wrote the document went on.
            let went_on = matches!(event.data, Data::TurnEnded(_)) && tells.is_written_in(event);
            tells.outdone |= went_on || tells.is_read_before(worked) || event.at >= *at;
        }
    }

    /// The document that is kept, and how it stands.
    pub fn kept(&self) -> (Kept, Option<&Document>) {
        match &self.last {
            None => (Kept::None, None),
            Some(last) if last.tells.outdone => (Kept::Behind, Some(&last.document)),
            Some(last) => (Kept::Current, Some(&last.document)),
        }
    }

    /// Whether the agent was asked for a handoff since the person prompted it last, and wrote none. While it
    /// still answers it has written none yet.
    pub fn refused(&self) -> bool {
        self.refused
    }

    /// Whether somebody stopped the last turn of the session, and no prompt came since.
    pub fn stopped(&self) -> bool {
        self.ended.is_some_and(|end| {
            let over = |(at, turn)| at > end.at && turn != Some(end.turn);
            end.cut && !self.began.is_some_and(over)
        })
    }
}

/// Who gave the prompts of a session, as the log says it.
#[derive(Clone, Debug, Default)]
pub struct Prompts {
    /// Who asked for the launch, and so gave the brief, where the session started from no document.
    first: Option<Giver>,
    /// Who gave each prompt that Hive sent, by the reference of its text. Nobody knows it of one that two gave.
    given: BTreeMap<BodyRef, Giver>,
}

impl Prompts {
    /// Takes an event of the session. Of a text that two gave the log does not say who gave one line of it.
    pub fn take(&mut self, event: &Event) {
        let giver = event.actor.as_ref().map_or(Giver::Unknown, Giver::from);
        match &event.data {
            Data::SessionLaunched(launched) if launched.carry.is_none() => {
                self.first = Some(giver);
            }
            Data::SessionPrompted(prompted) => self.gave(giver, &prompted.body),
            _ => {}
        }
    }

    /// Takes the text of the brief that the session started from, which the start of its agent names: whoever
    /// asked for the launch gave it.
    pub fn started_from(&mut self, brief: &BodyRef) {
        if let Some(giver) = self.first {
            self.gave(giver, brief);
        }
    }

    fn gave(&mut self, giver: Giver, text: &BodyRef) {
        let held = self.given.entry(text.clone()).or_insert(giver);
        if *held != giver {
            *held = Giver::Unknown;
        }
    }

    /// Hands `of` who gave each prompt, as a pack asks for it: with each line of the transcript, and once more
    /// as it is made.
    pub fn with<T>(&self, of: impl FnOnce(&Givers<'_>) -> T) -> T {
        of(&Givers {
            first: self.first,
            of: &|text| self.given.get(&reference(text)).copied(),
        })
    }
}

#[cfg(test)]
mod tests;
