//! Who may send which message to whom.

use core::fmt;

use hive_core::body::BodyRef;
use hive_core::event::agent::{MessageSent, MessageType};
use hive_core::spine::{Agent, Hosting};
use hive_core::time::Timestamp;

use super::exchange::{Bounds, Exchange};
use super::text::name;
use crate::tasks::later;

/// Why a message is not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The two agents work on two runs.
    OtherRun,
    /// No agent of the run has the name of the address.
    NoAgent,
    /// The sender has ended.
    YouEnded,
    /// The sender lives inside the session of the agent that started it, where the harness carries what
    /// is said.
    YouInSession,
    /// A type that a worker sends goes to the agent that started it, and to no other.
    NotYourLead,
    /// The sender has nobody above it, so a type that a worker sends has nowhere to go.
    NoLead,
    /// A type that goes down goes to a worker that the sender started, and to no other.
    NotYourWorker,
    /// The receiver has ended.
    Ended,
    /// The receiver lives inside the session of the agent that started it, where Hive prompts
    /// nobody: the harness carries what is said there.
    InSession,
    /// The harness of the receiver never says that a prompt reached it.
    NoSign,
    /// The type says nothing without words.
    NoWords,
    /// A `stop` or a `pause` of the sender waits for the receiver already.
    Waits(MessageType),
    /// As many messages wait for the receiver as may ([`Bounds::waiting`]).
    Full(usize),
    /// The two sent each other as many messages as they may until the pair is freed
    /// ([`Bounds::exchanged`], [`mod@super::exchange`]). The person is asked ([`super::Messages::closed`]).
    TooMany(usize),
    /// The two sent each other as many messages as they may until the person says a word to one of
    /// them, whatever was checked in between ([`Bounds::ceiling`]). The person is asked.
    Ceiling(usize),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::OtherRun => "A message goes to an agent of your own run.",
            Self::NoAgent => "No agent of your run has that name.",
            Self::YouEnded => "You have ended, so you send no message.",
            Self::YouInSession => {
                "You run inside the session of the agent that started you: speak to it as the harness does."
            }
            Self::NotYourLead => "A message of this type goes to the agent that started you.",
            Self::NoLead => {
                "No agent started you, so there is nobody to report to: a question goes to the person."
            }
            Self::NotYourWorker => "A message of this type goes to a worker that you started.",
            Self::Ended => "That agent has ended and reads no message.",
            Self::InSession => {
                "That worker runs inside your own session: speak to it as the harness does."
            }
            Self::NoSign => {
                "The harness of that agent does not say whether a message reached it, so it is sent none: ask the person."
            }
            Self::NoWords => "A message of this type says something: write it in its words.",
            Self::Waits(message) => {
                return write!(
                    f,
                    "That agent has not read the {} yet that you sent it before, so this one was not sent.",
                    name(*message)
                );
            }
            Self::Full(most) => {
                return write!(
                    f,
                    "{most} messages wait for that agent, which is the most. This one was not sent: go on with your work."
                );
            }
            Self::Ceiling(most) => {
                return write!(
                    f,
                    "You and that agent sent each other {most} messages since the person last said something to either of you, which is the most, whatever was checked in between. This one was not sent, and the person is asked: go on with your work. One done and one blocked go through past it, and no second one."
                );
            }
            Self::TooMany(most) => {
                return write!(
                    f,
                    "You and that agent sent each other {most} messages, which is the most until the person says a word to either of you or ticks a line of your tasks, or until a script, or a verifier that the owner of the task did not start, checks for the first time a line that no owner of the task wrote. This one was not sent, and the person is asked: go on with your work. One done and one blocked go through past it, and no second one."
                );
            }
        };
        f.write_str(text)
    }
}

impl std::error::Error for Refusal {}

/// The receiver of a message, with what the daemon knows of it beside its record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct To<'a> {
    /// The agent.
    pub agent: &'a Agent,
    /// Whether its harness gives a prompt back under its id ([`super::Receiver::signs`]).
    pub signs: bool,
    /// What stands between the sender and it ([`super::Messages::exchange`]).
    pub exchange: Exchange,
}

/// The event of a message from one agent to another, with the time at which it is written: that of the
/// clock, or a later one where a message or a word of the two is not earlier, so that a clock that
/// was set back changes neither the order nor the bound. The daemon knows the sender by the process
/// that asked, and the words went through the sanitizer. It asks in the job of the writer that
/// writes the event, so that two messages at once are both counted, and that job keeps the words as
/// `body` together with the event: of a message that is refused no words stay.
///
/// # Errors
///
/// The first [`Refusal`] that holds: of the sender, of the way that the type goes, of the receiver,
/// of the words, and of the bounds last.
pub fn send(
    from: &Agent,
    to: &To<'_>,
    message: MessageType,
    body: Option<BodyRef>,
    bounds: &Bounds,
    clock: Timestamp,
) -> Result<(Timestamp, MessageSent), Refusal> {
    let (exchange, signs, to) = (&to.exchange, to.signs, to.agent);
    if from.end.is_some() {
        return Err(Refusal::YouEnded);
    }
    if from.hosting == Hosting::InSession {
        return Err(Refusal::YouInSession);
    }
    if from.run != to.run {
        return Err(Refusal::OtherRun);
    }
    if message.is_up() {
        match from.parent {
            None => return Err(Refusal::NoLead),
            Some(lead) if lead != to.id => return Err(Refusal::NotYourLead),
            Some(_) => {}
        }
    } else if to.parent != Some(from.id) {
        return Err(Refusal::NotYourWorker);
    }
    if to.end.is_some() {
        return Err(Refusal::Ended);
    }
    if to.hosting == Hosting::InSession {
        return Err(Refusal::InSession);
    }
    if !signs {
        return Err(Refusal::NoSign);
    }
    if body.is_none() && needs_words(message) {
        return Err(Refusal::NoWords);
    }
    bounds.admit(message, exchange)?;
    let at = exchange.last.map_or(clock, |last| later(clock, last));
    let sent = MessageSent {
        to: to.id,
        message,
        body,
    };
    Ok((at, sent))
}

/// Whether a type of message says nothing by itself.
fn needs_words(message: MessageType) -> bool {
    match message {
        MessageType::Milestone
        | MessageType::Question
        | MessageType::Blocked
        | MessageType::Answer
        | MessageType::Nudge => true,
        MessageType::Started
        | MessageType::Done
        | MessageType::Pause
        | MessageType::Resume
        | MessageType::Stop
        | MessageType::Rotate => false,
    }
}
