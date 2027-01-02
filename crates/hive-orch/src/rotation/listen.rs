//! What the log says of a session since its agent was asked for a handoff.
//!
//! [`Listening`] is given the events of the session in the order of the log, from its first one, by whoever
//! waits. The question is a prompt that Hive sent, and the turn that answers it is the one that took it in, which no id
//! says (`rotation/question.rs`). Any other prompt that Hive sent means that the session is at work again, and so does
//! another turn of the agent behind the answer.
//!
//! **The two orders of the log.** An event has its place in the log and its time, and the two can differ: a hook
//! that waited in the spool comes late, a better source of an event gives it a new place, and the clock of a
//! machine is set back.
//!
//! - What Hive writes itself goes by its place, since Hive writes it as it happens: the question, another
//!   prompt, a handoff, a return and an end. By its time a prompt behind the question stands before it, once the
//!   clock was set back.
//! - A turn that the log knew before the question is one of before, wherever its events stand, unless it took the
//!   question in. By its place it would say that the session is at work again, and the handoff that the agent wrote is
//!   lost.
//! - Any other turn goes by its time against the first end of the answer: one that was over by then ran before it, and
//!   its hooks can come late. Once the clock was set back such a turn is passed over, though it is a new one. So
//!   whoever ends the session for a rotation asks first whether it is at work, and a handoff that such a turn outdid is
//!   called old (`rotation/kept.rs`).
//! - A return and an end that the harness tells go by their time against the question: what has one of before came late.
//! - The turn of the question can end more than once, where a hook of the person's sends the agent on, and the
//!   session can. The later by its time counts, whichever came first. An end of the turn that was cut off stands over
//!   each other one of it behind the question: nothing of that turn comes after an interrupt, and the answer is lost.
//! - Work in the turn of the question, and a request, which names no turn, goes by its time against the last end of
//!   that turn. Where it is later the agent was sent on, and no answer is there before the turn ends again. Work at
//!   the time of the end counts as later, but for what the adapter closes with the turn and for a request
//!   ([`worked_at`](super::kept::worked_at)). By its place a hook that came late takes the answer, and so does each such
//!   closing. Once the clock was set back within that turn, its end can stand before its work or before the time at which
//!   it took the question in, and once it was set back before the question, before a request of the turn before that
//!   comes late. The wait goes on until its time is up then.
//!
//! The harness says the end of a turn as the hooks of that end begin, so an answer can be one that another hook
//! sends back, and the log does not have it at once. So an answer is read only with the word that the session stands
//! still behind it ([`Still`]).

use core::mem;
use std::collections::BTreeSet;

use hive_core::event::{Data, Event, Source};
use hive_core::id::{AgentId, ExternalId, TurnId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;

use super::question::{Question, Runs};

/// What became of the question so far. Where the log says two of them, the later one in this list counts: a
/// handoff stands where the session ended after it, and nothing stands once the session works again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoFar {
    /// The log holds no record of the question: it was never sent.
    NotAsked,
    /// The agent has not answered yet.
    Waits,
    /// The turn of the question ended with a request that failed, as at a limit of the account, and nothing runs. So
    /// nobody waits for words of it.
    Failed,
    /// The turn of the question was interrupted.
    CutOff,
    /// The session ended.
    Ended,
    /// The turn of the question finished, and the log holds no work of it that is later. The harness says so before it
    /// knows whether another hook sends the agent on, so this alone ends no session and keeps no handoff:
    /// [`Answer::words`] asks for the word that the session stands still.
    Answered(Answer),
    /// The handoff is kept already, as where the daemon stopped after it.
    HandedOff,
    /// Hive sent another prompt, or another turn began behind the answer.
    Prompted,
}

/// The last end of the turn of the question, as the log holds it. [`Listening`] alone makes one, so whoever has one
/// heard that end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Answer(Timestamp);

/// How it is known that nothing sends the agent on behind the end that was heard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Still {
    /// The session lives, and a look at this time found nothing at work in it. What the end of the turn says of the
    /// background of the session is no such look: the harness counts that before the other hooks of the end answer.
    Rests(Timestamp),
    /// The session is gone. Nobody can be asked any more whether it rested, so the log alone says what it did behind
    /// the end, and it has to hold what the hooks left in the spool.
    Gone,
}

impl Answer {
    /// When the turn ended.
    pub fn at(self) -> Timestamp {
        self.0
    }

    /// The answer of the agent, which `read` takes from the transcript now that the end was heard
    /// ([`Gather::answer`](crate::pack::gather::Gather::answer)). `None` where the transcript has no word of it yet or
    /// says that the agent went on behind it, and where the look at the session is not later than the end.
    pub fn words(self, still: Still, read: impl FnOnce() -> Option<String>) -> Option<Words> {
        match still {
            Still::Rests(looked) if looked <= self.0 => None,
            Still::Rests(_) | Still::Gone => read().map(|text| Words { text, answer: self }),
        }
    }
}

/// What the agent wrote, read behind the end of its turn. Nothing else makes a handoff
/// ([`settle`](super::await_handoff::settle)).
#[derive(Clone, PartialEq, Eq)]
pub struct Words {
    text: String,
    answer: Answer,
}

impl Words {
    /// The text.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether the answer that they were read at still stands. Whoever writes the handoff down hears the log once more
    /// right before it: the turn can have ended again since.
    pub fn stand(&self, so_far: SoFar) -> bool {
        so_far == SoFar::Answered(self.answer)
    }
}

/// The wait for the answer to one question.
#[derive(Clone, Debug)]
pub struct Listening {
    agent: AgentId,
    /// The id that Hive gave the harness with the question.
    id: ExternalId,
    /// The turns that the log knew before the question.
    before: BTreeSet<TurnId>,
    /// Whether the agent is in one, until the question.
    runs: Runs,
    /// When Hive recorded the question, and what came of it.
    asked: Option<(Timestamp, Question)>,
    /// Whether the handoff is kept.
    handed_off: bool,
    /// Whether Hive prompted the session again, or it was gone on with.
    works: bool,
    /// The last end of the session.
    ended: Option<(Timestamp, EndCause)>,
}

impl Listening {
    /// Listens to a session of the agent `agent` for the answer to the prompt that Hive gave the harness under the id
    /// `question`.
    pub fn new(agent: AgentId, question: ExternalId) -> Self {
        Self {
            agent,
            id: question,
            before: BTreeSet::new(),
            runs: Runs::default(),
            asked: None,
            handed_off: false,
            works: false,
            ended: None,
        }
    }

    /// Takes the next event of the session.
    pub fn take(&mut self, event: &Event) {
        if event.agent != Some(self.agent) {
            return;
        }
        let Some((asked, question)) = &mut self.asked else {
            return self.before_the_question(event);
        };
        // What the harness tells of a time before the question came late.
        let is_late = event.source != Source::Hive && event.at < *asked;
        match &event.data {
            Data::SessionPrompted(prompted) => {
                self.works |= prompted.prompt.as_ref() != Some(&self.id);
            }
            Data::SessionResumed(_) => self.works |= !is_late,
            Data::SessionEnded(ended) if !is_late => {
                let rotated = |cause| cause == EndCause::Rotated {};
                let (at, cause) = (event.at, ended.cause);
                let stands = self
                    .ended
                    .is_some_and(|(before, one)| (rotated(one), before) > (rotated(cause), at));
                if !stands {
                    self.ended = Some((at, cause));
                }
            }
            Data::SessionHandedOff(_) => self.handed_off = true,
            _ => question.take(event),
        }
    }

    /// Takes an event that the log has before the question, which says nothing but which turns are older.
    fn before_the_question(&mut self, event: &Event) {
        let is_first = event.turn.is_some_and(|turn| self.before.insert(turn));
        self.runs.take(event, is_first);
        if let Data::SessionPrompted(prompted) = &event.data
            && prompted.prompt.as_ref() == Some(&self.id)
        {
            let before = mem::take(&mut self.before);
            let question = Question::new(Some(self.id.clone()), event.at, before, self.runs);
            self.asked = Some((event.at, question));
        }
    }

    /// What became of the question.
    pub fn so_far(&self) -> SoFar {
        let Some((_, question)) = &self.asked else {
            return SoFar::NotAsked;
        };
        let ending = question.ending();
        let has_another = ending.is_some_and(|ending| question.has_another(&ending));
        match ending {
            _ if self.works || has_another => SoFar::Prompted,
            _ if self.handed_off => SoFar::HandedOff,
            Some(ending) if !ending.is_cut && !ending.has_failed && !question.goes_on(&ending) => {
                SoFar::Answered(Answer(ending.at))
            }
            _ if self.ended.is_some() => SoFar::Ended,
            Some(ending) if ending.is_cut => SoFar::CutOff,
            Some(ending) if ending.has_failed && !question.goes_on(&ending) => SoFar::Failed,
            _ => SoFar::Waits,
        }
    }

    /// How the session ended after the question, if it did, whatever else became of the question. Of two ends
    /// the later one counts, but one to rotate stands: the work goes on in another session since.
    pub fn ended(&self) -> Option<EndCause> {
        self.ended.map(|(_, cause)| cause)
    }
}

#[cfg(test)]
impl Words {
    /// What an agent said, for a test that heard no end.
    pub(super) fn said(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            answer: Answer(Timestamp::MIN),
        }
    }
}

#[cfg(test)]
mod tests;
