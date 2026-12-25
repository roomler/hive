//! The way back: the job of a hook asks the list in force, and its decisions become events of the
//! log in the batch of the input that asked, before the reply goes back to the harness.
//!
//! The hub's job of a hook (block B14) observes the input, asks the list where the adapter gave an
//! ask ([`decide`]), keeps the observed events and the decisions ([`events`]) in one batch, and
//! answers once the batch is kept, through the adapter's reply of the list's answer. The ask goes
//! through the daemon's one [`Asker`], bounded by the bound that the job gives, [`ASK_MOST`] at a
//! point of milliseconds, so a rule that panics or hangs costs one bound and gives the answer of a
//! list that cannot be reached. A test gives a longer bound, so that the asker's thread answers
//! within it on a loaded machine.
//!
//! [`ASK_MOST`]: hive_rules::list::asker::ASK_MOST
//!
//! The rules of the way back:
//!
//! - The job asks only where the adapter gave an ask, and never for an input taken from the spool:
//!   the shim answered that one already, by the table (`fallback.rs`), and the harness has gone on.
//! - Each rule whose answer counted gives one decision, in the order of the list
//!   ([`record::decisions`]). Where the list was not reached, the answer names no rule that
//!   matched, so the decision of the rule that closed the point is made here
//!   ([`record::unreached`]), and a point that goes on gives none.
//! - The ids of the decisions are drawn from the seed of the hook's stamp under a label of their
//!   own (`ids.rs`), so an input observed again keeps them, and asking moves no draw of the
//!   observed events.
//! - An input of the spool whose frame names the rule by which the shim closed its point gives one
//!   decision, that rule's, as unreached ([`by_the_shim`]), and none where the point cannot refuse:
//!   the shim then let the harness go on, as the daemon does where it cannot reach the list. The drain records it, with the id of
//!   the shim's decision (`ids.rs`), beside whatever a daemon that answered too late decided.
//! - Where the frame names a rule of the sanitizer that searches a prompt or a result, the shim held the prompt or
//!   put words in the place of the result, since the daemon that took the hook gave no answer in time. The decision
//!   says so: that rule asked for a hold or a rewrite, unreached.
//! - A decision at the point of a call names the call by the observed `tool.called` or
//!   `tool.finished` of the same input, so that it joins its end.
//! - `took` is the time of the whole ask on the daemon's clock, in whole milliseconds (B28 D7). In
//!   the decision of the shim it is the time that the shim waited for the daemon, and the event
//!   says that the shim made it, so that a count takes that one as what was applied.
//! - The record holds no reason and no text of what passed: the event says the rule, the point,
//!   the call, what was asked and what was done.
//! - A match of the sanitizer is no such event. It is `secret.caught`, one for each secret, with its door
//!   and what was done, and with its handle or its pattern and never the value (`crate::sanitizer::guards`).

use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source, rule};

use hive_core::name::RuleName;
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Answer, Ask, Go, Point};
use hive_rules::list::asker::{Asked, Asker, Unreached};
use hive_rules::list::record::{self, Decision, Outcome};
use hive_rules::points;
use hive_rules::sanitizer::rules::{PROMPT, RESULT};

use super::fallback::Fallback;
use crate::sanitizer::guards::caught;

/// What the list decided for one ask, and when the ask began and ended on the daemon's clock.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decided {
    /// The ask as the job asked it.
    pub ask: Ask,
    /// What the asker gave.
    pub asked: Asked,
    /// One decision for each rule whose answer counted, in the order of the list.
    pub decisions: Vec<Decision>,
    /// When the ask began.
    pub started: Timestamp,
    /// When its answer came, or its bound passed.
    pub ended: Timestamp,
    /// Who gave the answer, or `None` for the daemon.
    pub by: Option<rule::By>,
}

impl Decided {
    /// How long the whole ask took, in whole milliseconds, and nothing where the clock went back.
    pub fn took(&self) -> Duration {
        self.ended.since(self.started).unwrap_or(Duration::ZERO)
    }
}

/// The decisions of what the asker gave at `point`: those of the rules that matched where the list
/// answered, and where it did not, the one of the rule that closed the point, if any.
pub fn decisions(point: Point, asked: &Asked) -> Vec<Decision> {
    match asked {
        Asked::Answered(answer) => record::decisions(point, answer),
        Asked::Unreached { answer, .. } => match &answer.go {
            Go::Refused { by, .. } => vec![record::unreached(point, by.clone())],
            _ => Vec::new(),
        },
    }
}

/// Asks the list in force of `asker` with `ask`, waiting `within` at most for its answer, and gives
/// what it decided, timed on `clock`. The hub's job gives [`ASK_MOST`].
///
/// [`ASK_MOST`]: hive_rules::list::asker::ASK_MOST
pub fn decide(asker: &Asker, ask: Ask, within: std::time::Duration, clock: &dyn Clock) -> Decided {
    let started = clock.now();
    let asked = asker.ask(ask.clone(), within);
    let ended = clock.now();
    let decisions = decisions(ask.point, &asked);
    Decided {
        ask,
        asked,
        decisions,
        started,
        ended,
        by: None,
    }
}

/// What the shim decided of `ask` where no daemon answered it in time and the rule `closed` closed
/// its point (`fallback.rs`), for the drain to record: that rule's decision, unreached, or none
/// where the harness lets an answer refuse nothing there, so that the answer of the shim went on.
/// The shim `waited` so long for the daemon before it answered, from the time of the ask on. The
/// events of the decision say that the shim made it.
///
/// A rule of the sanitizer that searches a text closes no point. Where the frame names it, the shim put the text
/// back, and the decision says what it did.
pub fn by_the_shim(ask: Ask, closed: RuleName, waited: Duration) -> Decided {
    let put_back = match (ask.point, closed.as_str()) {
        (Point::PromptSubmitted, PROMPT) => Some(record::Asked::Hold),
        (Point::ToolResultBack, RESULT) => Some(record::Asked::Rewrite),
        _ => None,
    };
    let (answer, own) = match put_back {
        Some(asked) => (
            Answer::go_on(),
            Some(Decision {
                asked,
                ..record::unreached(ask.point, closed)
            }),
        ),
        None => (Fallback::Closed(closed).answer(ask.point, ask.can), None),
    };
    let asked = Asked::Unreached {
        why: Unreached::Gone,
        answer,
    };
    let at = ask.at;
    Decided {
        decisions: own.map_or_else(|| decisions(ask.point, &asked), |own| vec![own]),
        asked,
        ask,
        started: at,
        ended: at.checked_add(waited).unwrap_or(at),
        by: Some(rule::By::Shim),
    }
}

/// The events of the decisions of `decided`, one `rule.decided` for each decision in order, in the
/// envelope of the ask, at the time of `clock` and with ids drawn from `entropy`: the clock and
/// the source of the hook's stamp, where it has one (`ids.rs`). The call is the one that the
/// events `observed` of the same input name, where the point is one of a call.
///
/// A rule of the sanitizer that found secrets and was applied has one `secret.caught` for each of them
/// in the place of `rule.decided` (`docs/concepts/interceptor.md`).
///
/// # Errors
///
/// Where `entropy` gives no bytes, or an event does not hold together.
pub fn events(
    decided: &Decided,
    observed: &[Event],
    clock: &dyn Clock,
    entropy: &dyn Entropy,
) -> Result<Vec<Event>, NotRecorded> {
    let call = call_of(decided.ask.point, observed);
    let took = decided.took();
    let ask = &decided.ask;
    decided
        .decisions
        .iter()
        .flat_map(|decision| {
            if decision.outcome == Outcome::Applied {
                let caught = caught(decision.rule.as_str(), call.as_ref(), &decision.found);
                if !caught.is_empty() {
                    return caught.into_iter().map(Data::SecretCaught).collect();
                }
            }
            let made = rule::Decided::by_the_daemon(
                decision.rule.clone(),
                None,
                points::stored(decision.point),
                call.clone(),
                asked_of(decision.asked),
                done_of(decision.outcome),
                took,
            );
            vec![Data::RuleDecided(match decided.by {
                None => made,
                Some(rule::By::Shim) => made.made_by_the_shim(),
            })]
        })
        .map(|data| {
            let id = draw(clock, entropy)
                .map_err(NotRecorded::Entropy)?
                .id(EventId::new);
            Event::new(EventFields {
                id,
                at: clock.now(),
                node: ask.node,
                source: Source::Hive,
                run: ask.run,
                agent: ask.agent,
                session: ask.session,
                turn: ask.turn,
                actor: None,
                data,
            })
            .map_err(NotRecorded::Event)
        })
        .collect()
}

/// Why the decisions of an ask were not made into events.
#[derive(Debug)]
pub enum NotRecorded {
    /// The source of randomness gave no bytes.
    Entropy(NoEntropy),
    /// An event did not hold together.
    Event(EventError),
}

impl core::fmt::Display for NotRecorded {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Entropy(_) => formatter.write_str("the source of randomness gave no bytes"),
            Self::Event(error) => write!(formatter, "a decision makes no event: {error}"),
        }
    }
}

impl std::error::Error for NotRecorded {}

/// The call that the observed events of an input name, where the point is one of a call.
fn call_of(point: Point, observed: &[Event]) -> Option<rule::Call> {
    if !matches!(
        point,
        Point::ToolAboutToRun | Point::PermissionRequested | Point::ToolResultBack
    ) {
        return None;
    }
    observed.iter().find_map(|event| match &event.data {
        Data::ToolCalled(called) => Some(rule::Call {
            harness_id: called.harness_id.clone(),
            tool: called.tool.clone(),
        }),
        Data::ToolFinished(finished) => Some(rule::Call {
            harness_id: finished.harness_id.clone(),
            tool: finished.tool.clone(),
        }),
        _ => None,
    })
}

/// What a decision asked for, as the event says it.
fn asked_of(asked: record::Asked) -> rule::Asked {
    match asked {
        record::Asked::Allow => rule::Asked::Allow,
        record::Asked::Deny => rule::Asked::Deny,
        record::Asked::Hold => rule::Asked::Hold,
        record::Asked::Rewrite => rule::Asked::Rewrite,
        record::Asked::Raise => rule::Asked::Raise,
        record::Asked::AddContext => rule::Asked::AddContext,
        record::Asked::Template => rule::Asked::Template,
    }
}

/// What was done of a decision, as the event says it.
fn done_of(outcome: Outcome) -> rule::Done {
    match outcome {
        Outcome::Applied => rule::Done::Applied,
        Outcome::Unable => rule::Done::Unable,
        Outcome::Unreached => rule::Done::Unreached,
    }
}

#[cfg(test)]
mod tests;
