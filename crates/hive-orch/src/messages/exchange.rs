//! How many messages may wait for an agent and go to and fro between two, so that no two agents
//! talk on for ever with nobody watching.
//!
//! Each message wakes its receiver and costs it a turn. A pair of agents may send each other a
//! number of messages, and then the pair is freed only by what neither of the two can make:
//!
//! - a word of the person to one of the two: a prompt, or an answer to an item that it asked;
//! - a tick of the person on a task of one of the two;
//! - the first tick of a line of such a task, by a script or by a verifier that is none of the two and
//!   does not stand below the one whose task it is, where nobody wrote the line who owned the task by
//!   then ([`Tasks::proved`]).
//!
//! The first tick alone: a line that ticks again, once its task was taken back from `done`, was
//! checked before, and two agents can take a task back as often as they like. No line of an owner:
//! one who writes the check of its own work passes it with anything. And no verifier of an owner: one
//! that an agent started for its own work, or that its workers did, says what it was told to. One that
//! the lead started for the work of its worker frees the two. Who owns the task after the tick changes
//! nothing, so a pair that was freed is never closed again by a change of the task.
//!
//! Whoever gives a task and never owned it can still write a new line for each round. So a pair has a
//! ceiling as well ([`CEILING`]), which no tick frees, be it the first of a line or one of the person:
//! only a word of the person does. It holds where no budget does, which may be off or only watch. A
//! worker that was started since is a new pair with its lead: what ends those is the budget of the run.
//!
//! Nothing else frees a pair: no change of a task, whoever made it, no event that names no actor, as
//! those of a harness's own list of tasks do, no prompt of a schedule or a rule, and no message of a
//! third agent, or the workers of one lead would free each other for ever. So a swarm whose work is
//! checked goes on, and one that only talks comes to the person.
//!
//! Past either bound a worker still says once that it is `done` and once that it is `blocked`, until the
//! pair is freed. It is once for the pair and not for each task: a message names no task, and an
//! agent makes tasks for itself. A `stop` is held by no bound. One `stop` and one `pause` wait for a
//! receiver at a time.
//!
//! A word of the person frees a pair where it is later than what the two sent before. The daemon writes
//! a prompt and an answer of the person so ([`super::Messages::word_at`]). A turn that the person typed
//! into a harness has the time of its node: where that clock lags, the pair waits for the next word. A
//! tick has the time that its task gives it, so whoever writes one asks for the same time first.
//!
//! **A pair that is closed is told to the person once**, with what helps: [`super::Messages::closed`] gives
//! the item, one for each time that the pair was freed.
//!
//! [`Tasks::proved`]: hive_store::projections::tasks::Tasks::proved

use hive_core::actor::Actor;
use hive_core::event::agent::MessageType;
use hive_core::event::{Data, Event};
use hive_core::id::AgentId;
use hive_core::time::Timestamp;

use super::Refusal;
use super::record::At;

/// How many messages may go between two agents since the pair was last freed.
pub const EXCHANGED: usize = 10;

/// How many messages may go between two agents since the person last said a word to one of them,
/// whatever freed the pair in between.
pub const CEILING: usize = 10 * EXCHANGED;

/// The bounds. The default holds everywhere until a swarm can set its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How many messages may wait for one receiver.
    pub waiting: usize,
    /// How many messages may go between two agents since the pair was last freed ([`EXCHANGED`]).
    pub exchanged: usize,
    /// How many may go between them since the last word of the person ([`CEILING`]).
    pub ceiling: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            waiting: 20,
            exchanged: EXCHANGED,
            ceiling: CEILING,
        }
    }
}

/// What stands between the sender of a message and its receiver, as the log says it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Exchange {
    /// How many messages that a bound holds wait for the receiver, whoever sent them.
    pub waiting: usize,
    /// The types of the messages of the sender that wait for the receiver.
    pub open: Vec<MessageType>,
    /// The types of the messages that the two sent each other since the pair was last freed, in the
    /// order of the log, without those that no bound holds.
    pub sent: Vec<MessageType>,
    /// What freed the pair last: the time and the id of its event, or `None` where nothing did yet.
    /// The person is asked about a pair that came to its bound once for each ([`super::Messages::closed`]).
    pub since: Option<At>,
    /// The types of the messages that the two sent each other since the last word of the person, as
    /// `sent` holds those since the pair was last freed.
    pub unspoken: Vec<MessageType>,
    /// The last word of the person to one of the two: the time and the id of its event. The person is
    /// asked about a pair that came to its ceiling once for each.
    pub word: Option<At>,
    /// The time of the latest message to one of the two and of the latest word to one of them. The
    /// next message is written later, so that the order of the log is the order of the sending.
    pub last: Option<Timestamp>,
}

impl Bounds {
    /// Whether the bounds let a type of message go.
    pub(super) fn admit(&self, message: MessageType, held: &Exchange) -> Result<(), Refusal> {
        let waits = held.open.contains(&message);
        if waits && matches!(message, MessageType::Stop | MessageType::Pause) {
            return Err(Refusal::Waits(message));
        }
        if !is_bounded(message) {
            return Ok(());
        }
        let ends = matches!(message, MessageType::Done | MessageType::Blocked);
        if held.waiting >= self.waiting && (waits || !ends) {
            return Err(Refusal::Full(self.waiting));
        }
        let is_past = |sent: &[MessageType], most: usize| {
            let past = sent.get(most..);
            past.is_some_and(|past| past.contains(&message) || !ends)
        };
        if is_past(&held.unspoken, self.ceiling) {
            return Err(Refusal::Ceiling(self.ceiling));
        }
        if is_past(&held.sent, self.exchanged) {
            return Err(Refusal::TooMany(self.exchanged));
        }
        Ok(())
    }
}

/// Whether the bounds hold a type of message.
pub(super) fn is_bounded(message: MessageType) -> bool {
    message != MessageType::Stop
}

/// The agent to which the person said a word by an event, where they did.
pub(super) fn word_of_person(event: &Event) -> Option<AgentId> {
    let says = matches!(
        event.data,
        Data::SessionPrompted(_) | Data::TurnReported(_) | Data::NeedsYouAnswered(_)
    );
    let person = matches!(event.actor, Some(Actor::Person { .. }));
    event.agent.filter(|_| says && person)
}
