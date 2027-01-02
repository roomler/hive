//! The turn that answers a question of Hive.
//!
//! Hive asks for a handoff with a prompt under an id of its own, and the harness names the turn by another id, which
//! it makes itself. So **no id says which turn answers**, and none is derived here from the one that Hive gave. What
//! says it is the time at which the agent took the question up, `session.prompt_reached`: a turn that runs then takes
//! it in, and where none runs one begins with it. Either way the answer is there once that turn ends, which is the
//! first end of a turn of the agent behind that time.
//!
//! - **An end at that very time is of before.** No agent answers within the millisecond, and the harness takes up what
//!   waits as a turn ends.
//! - **Until the log says that the question was taken up nothing answers it**, whatever turn ends.
//! - **The end of a turn of before is no answer once a newer turn has begun.** An agent is in one turn at a time. Where
//!   the question cuts a turn off, the harness tells of the turn that the question begins and only then of the stop.
//! - **Which of two turns it was has to be plain.** Where a turn that the log did not know before the question ended
//!   before the question was taken up, that turn answered and the line that says so was read late, or it ran before, took
//!   nothing in, and the question began the next one. The same doubt is there where an end has its place behind that
//!   line and its time before it, as with a clock that was set back. Nothing counts as the answer then.
//! - **A prompt that the agent took up while no turn ran begins one** ([`Runs`]), and the hook that names it comes some
//!   milliseconds later. So the log can know that a turn runs before it knows which, and the next one that it names is
//!   that one, and of before the question. Without this each question that comes within those milliseconds leaves the
//!   doubt above, where no call of that turn takes it in.
//! - **That can be wrong where the stream is read late.** The line on a prompt that is read behind the end of its own turn
//!   looks like one that begins a turn, and so does that on a prompt which the agent took in as a hook sent it on. The next
//!   turn that the log names counts as of before then, also where it is that of the question. Is the line of the question
//!   read behind the end of that turn too, no doubt is left, and the end of a later turn counts as the answer. The log alone
//!   cannot tell, and no handoff comes of it, by what stands below on the transcript.
//!
//! Where nothing counts as the answer, whoever waits goes on until the time is up. That costs the handoff, and no work.
//! It is so as well where a notice of work in the background began a turn right before the question: no line says so, and
//! its hook can come behind the question. And it is so with **each question that was not taken up as the daemon stopped**:
//! the daemon keeps in memory which prompts it gave, so the next one does not know the line for one of Hive's. Nobody
//! waits for an answer over a start of the daemon.
//!
//! **What the log cannot say the transcript does.** The first end behind that time can be that of a later turn: the
//! agent took the question in as its turn ended and Hive read the word a moment after that end, or the hook of the end
//! was lost. So the words of the answer are read from the transcript, which gives none once the agent said or did
//! anything behind its answer ([`Gather::answer`](crate::pack::gather::Gather::answer)), and no handoff comes of it.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{Data, Event};
use hive_core::id::{ExternalId, TurnId};
use hive_core::spine::TurnEndCause;
use hive_core::time::Timestamp;

use super::kept::worked_at;

/// A question that Hive sent, with what the log has of the agent behind it.
#[derive(Clone, Debug)]
pub(super) struct Question {
    /// The id that Hive gave the harness with it, where it gave one.
    id: Option<ExternalId>,
    /// When Hive recorded it.
    asked: Timestamp,
    /// When the agent took it up, and the place of that in the log.
    reached: Option<(Timestamp, u64)>,
    /// The turns of the agent of before it: those that the log knew, and the one that ran then and is named behind it.
    before: BTreeSet<TurnId>,
    /// Whether the agent is in a turn, until it took the question up.
    runs: Runs,
    /// The turns of the agent that the log names behind it.
    turns: BTreeMap<TurnId, Turn>,
    /// The last work behind it that is in no turn of the agent: a request, and what a worker did ([`worked_at`]).
    beside: Option<(Timestamp, bool)>,
    /// How many events were taken.
    place: u64,
}

/// What the log has of a turn behind the question.
#[derive(Clone, Debug)]
struct Turn {
    /// The place at which the log names it first there.
    known: u64,
    /// The first time that an event of it has there.
    since: Timestamp,
    /// The last time that an event of it has.
    told: Timestamp,
    /// The last time of its start and of its ends.
    edge: Option<Timestamp>,
    /// Its last work between the two ([`worked_at`]).
    worked: Option<(Timestamp, bool)>,
    /// When a request of it failed last. Where it ends by that, the hook of the end says both at one time.
    failed: Option<Timestamp>,
    /// Its ends. One that only says that the session ended is none: the turn ran until then, and the end of the session
    /// says the rest.
    ends: Vec<End>,
}

/// An end of a turn.
#[derive(Clone, Copy, Debug)]
struct End {
    at: Timestamp,
    place: u64,
    is_cut: bool,
}

/// Whether the agent is in a turn, as far as the log says. It is in one at a time.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Runs {
    /// The turn that the log named last, until it says that this one ended.
    named: Option<TurnId>,
    /// The agent took a prompt up while none ran, and nothing names the turn yet that began with it.
    nameless: bool,
}

impl Runs {
    /// Takes the next event of the agent, which names a turn for the first time where `is_first` says so. Gives whether
    /// that turn is the one that began with a prompt which the agent had taken up before.
    pub fn take(&mut self, event: &Event, is_first: bool) -> bool {
        if matches!(event.data, Data::SessionPromptReached(_)) {
            self.nameless |= self.named.is_none();
        }
        let is_it = is_first && self.nameless;
        if is_first {
            (self.named, self.nameless) = (event.turn, false);
        }
        if matches!(event.data, Data::TurnEnded(_)) && self.named == event.turn {
            self.named = None;
        }
        is_it
    }
}

/// How the turn that took the question in ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Ending {
    /// The turn, as the harness names it.
    pub turn: TurnId,
    /// Its last end. A hook of the person's can send the agent on behind each.
    pub at: Timestamp,
    /// Whether somebody cut it off, which is the last word on it.
    pub is_cut: bool,
    /// Whether it ended with a request that failed, as at a limit of the account. The agent answered nothing then.
    pub has_failed: bool,
    /// Its first end behind the question, and the place of that in the log.
    first: (Timestamp, u64),
}

impl Question {
    /// The question that Hive recorded at `asked` with a prompt under `id`, where the log knew the turns `before` and said
    /// this of the one that `runs`.
    pub fn new(
        id: Option<ExternalId>,
        asked: Timestamp,
        before: BTreeSet<TurnId>,
        runs: Runs,
    ) -> Self {
        Self {
            id,
            asked,
            reached: None,
            before,
            runs,
            turns: BTreeMap::new(),
            beside: None,
            place: 0,
        }
    }

    /// Takes the next event of the agent behind the question.
    pub fn take(&mut self, event: &Event) {
        self.place += 1;
        let place = self.place;
        if let Data::SessionPromptReached(reached) = &event.data
            && self.id.as_ref() == Some(&reached.harness_id)
        {
            self.reached.get_or_insert((event.at, place));
        } else if self.reached.is_none() {
            let is_first = |turn| !self.before.contains(turn) && !self.turns.contains_key(turn);
            let is_first = event.turn.as_ref().is_some_and(is_first);
            if self.runs.take(event, is_first) {
                self.before.extend(event.turn);
            }
        }
        let Some(turn) = event.turn else {
            return self.works_beside(event);
        };
        let turn = self.turns.entry(turn).or_insert(Turn {
            known: place,
            since: event.at,
            told: event.at,
            edge: None,
            worked: None,
            failed: None,
            ends: Vec::new(),
        });
        turn.since = turn.since.min(event.at);
        turn.told = turn.told.max(event.at);
        match &event.data {
            Data::TurnStarted(_) => turn.edge = turn.edge.max(Some(event.at)),
            Data::TurnEnded(ended) => {
                turn.edge = turn.edge.max(Some(event.at));
                let is_cut = match ended.cause {
                    TurnEndCause::Finished {} => false,
                    TurnEndCause::Interrupted {} => true,
                    TurnEndCause::SessionEnded {} => {
                        turn.worked = turn.worked.max(Some((event.at, true)));
                        return;
                    }
                };
                turn.ends.push(End {
                    at: event.at,
                    place,
                    is_cut,
                });
            }
            Data::ModelRequestFailed(_) => turn.failed = turn.failed.max(Some(event.at)),
            _ => turn.worked = turn.worked.max(worked_at(event)),
        }
    }

    /// Takes an event behind the question that is in no turn of the agent, or one of a worker.
    pub fn works_beside(&mut self, event: &Event) {
        self.beside = self.beside.max(worked_at(event));
    }

    /// How the turn that took the question in ended, or `None` where the log does not say that one did, or not which.
    pub fn ending(&self) -> Option<Ending> {
        let (reached, place) = self.reached?;
        let ends = || {
            self.turns
                .iter()
                .flat_map(|(turn, of)| of.ends.iter().map(move |end| (*turn, end)))
        };
        let leaves_a_doubt = |(turn, end): (TurnId, &End)| {
            (self.asked..=reached).contains(&end.at)
                && (!self.before.contains(&turn) || end.place > place)
        };
        if ends().any(leaves_a_doubt) {
            return None;
        }
        // What the log did not know before the question and has an earlier time came late. A clock that was set back
        // behind the question gives the sign that it was taken up an earlier time as well.
        let from = self.asked.min(reached);
        let is_new =
            |(turn, of): &(&TurnId, &Turn)| !self.before.contains(turn) && of.since >= from;
        let newer = (self.turns.iter().filter(is_new))
            .map(|(_, turn)| turn.since)
            .min();
        let is_over = |turn: TurnId, end: &End| {
            self.before.contains(&turn) && newer.is_some_and(|began| began < end.at)
        };
        let behind = || ends().filter(|(turn, end)| end.at > reached && !is_over(*turn, end));
        let (turn, first) = behind().min_by_key(|(_, end)| (end.at, end.place))?;
        let of_it = || behind().filter(|(of, _)| *of == turn).map(|(_, end)| end);
        let at = of_it().map(|end| end.at).max().unwrap_or(first.at);
        let failed = self.turns.get(&turn).and_then(|turn| turn.failed);
        Some(Ending {
            turn,
            at,
            is_cut: of_it().any(|end| end.is_cut),
            has_failed: failed == Some(at),
            first: (first.at, first.place),
        })
    }

    /// Whether the agent works on behind this end: in the turn of it, or with a request.
    pub fn goes_on(&self, ending: &Ending) -> bool {
        let of_it = self.turns.get(&ending.turn).and_then(|turn| turn.worked);
        of_it.max(self.beside) > Some((ending.at, false))
    }

    /// Whether a turn that the log did not know before the question goes on behind this end, by its time. One that was
    /// over by then ran before the answer, so the agent knew of it, and its hooks can come late. Where the answer was cut
    /// off, one that began behind it is the one that cut it off.
    pub fn has_another(&self, ending: &Ending) -> bool {
        let began = self.turns.get(&ending.turn).map(|turn| turn.since);
        let is_behind = |(turn, of): (&TurnId, &Turn)| {
            let cuts_it = ending.is_cut && Some(of.since) > began;
            let goes_on = of.told >= ending.first.0 || cuts_it;
            *turn != ending.turn && !self.before.contains(turn) && goes_on
        };
        self.turns.iter().any(is_behind)
    }

    /// Whether the answer that came with this end tells of all that the log has of the agent and of its workers. Here
    /// the place counts as well as the time: a turn that the log knew only behind that end is one of after it, whatever
    /// its time.
    pub fn is_told(&self, ending: &Ending) -> bool {
        let is_of_before = |(turn, of): (&TurnId, &Turn)| {
            let is_known = self.before.contains(turn) || of.known < ending.first.1;
            let is_over = of.edge < Some(ending.at) && of.worked <= Some((ending.at, false));
            *turn == ending.turn || (is_known && is_over)
        };
        !ending.is_cut
            && !ending.has_failed
            && !self.goes_on(ending)
            && !self.has_another(ending)
            && self.turns.iter().all(is_of_before)
    }
}

#[cfg(test)]
mod tests;
