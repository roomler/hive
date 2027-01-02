//! The wait for a handoff: between the prompt that asks the agent for it and what is carried on.
//!
//! The agent is asked once ([`crate::handoff::ask`]), and one of several things follows ([`Heard`]).
//! [`settle`] says what comes of each. A rotation goes on with a pack where the agent wrote no handoff, and
//! where its session was lost meanwhile. It is let go ([`LetGo`]) where it would end something that works or
//! undo what somebody did:
//!
//! - somebody else prompted the session in between, so it is at work again;
//! - somebody stopped the turn, as one who sits at the session and did not expect the question. Their
//!   session does not end under them a moment later;
//! - the turn failed, as at a limit. The next look at the idle session decides again;
//! - the daemon started again before it knew that the agent took the question up, and the session rests: no answer is
//!   heard then, and the next look decides again;
//! - the time was up and the turn still runs, with a tool or behind a limit that the harness waits for;
//! - somebody stopped or closed the session, which is a word of its own.
//!
//! A rotation that the person asked for goes on over a turn that runs, that failed or that was stopped, with
//! a pack: that was their word.
//!
//! A handoff that is only kept, as the one of an idle session, is written by the agent or not at all: a pack
//! can be built whenever it is needed, so none is kept.
//!
//! The wait has an end ([`MOST_MS`]). A session that does not answer in it is not asked again.

use core::fmt;

use hive_core::event::session::CarryHow;
use hive_core::spine::EndCause;
use hive_core::time::{Duration, Timestamp};
use serde::{Deserialize, Serialize};

use super::listen::Words;
use crate::handoff::ask::answer;
use crate::handoff::format::{Section, Sections, Stands};

/// How long an agent has to write its handoff, in milliseconds: five minutes, which is the shorter
/// lifetime of a cache. One turn without a tool takes less than one of them.
pub const MOST_MS: u64 = 5 * 60_000;

/// What the handoff is for. Whoever keeps a wait on the disk keeps this with it, by its name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum For {
    /// The next generation starts from it at once, since the person rotates the agent.
    Person,
    /// The next generation starts from it by policy: at once where work is open, and otherwise once somebody
    /// speaks to the agent.
    Policy,
    /// It is kept for whoever goes on with the session later.
    Later,
}

/// What came after the agent was asked.
#[derive(Clone, PartialEq, Eq)]
pub enum Heard {
    /// The turn of the question finished, and these were the last words of the agent in it.
    Words(Words),
    /// The turn failed, and nothing runs.
    Failed,
    /// The daemon started again before it knew that the agent took the question up, and nothing runs. So nobody can say
    /// which turn answered.
    Unheard,
    /// Somebody stopped the turn, and nothing runs.
    Interrupted,
    /// The time was up, and the turn still runs.
    Runs,
    /// The session ended, so.
    Ended(EndCause),
    /// Another prompt reached the session.
    Prompted,
}

/// What the agent wrote is no part of what is printed.
impl fmt::Debug for Heard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Words(words) => write!(f, "Words({} bytes)", words.as_str().len()),
            Self::Failed => f.write_str("Failed"),
            Self::Unheard => f.write_str("Unheard"),
            Self::Interrupted => f.write_str("Interrupted"),
            Self::Runs => f.write_str("Runs"),
            Self::Ended(cause) => write!(f, "Ended({cause:?})"),
            Self::Prompted => f.write_str("Prompted"),
        }
    }
}

/// The document that is stored.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Document {
    /// A handoff or a pack.
    pub how: CarryHow,
    /// Its sections.
    pub sections: Sections,
    /// Whether the agent wrote every section itself. Never for a pack.
    pub complete: bool,
}

/// Why nothing is stored and no session starts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum LetGo {
    /// The session was prompted in between.
    Prompted,
    /// Its turn still runs.
    Runs,
    /// Its turn failed.
    Failed,
    /// The daemon started again, and hears no answer.
    Unheard,
    /// Somebody stopped its turn.
    Interrupted,
    /// Somebody ended it.
    Ended,
    /// The agent wrote no handoff, and it was only to be kept.
    NoHandoff,
}

impl fmt::Display for LetGo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Prompted => "the session was prompted while it was asked for its handoff, so it goes on",
            Self::Runs => {
                "the agent was asked for its handoff and still works after five minutes, so its session goes on"
            }
            Self::Failed => {
                "the turn in which the agent was asked for its handoff failed, so its session goes on"
            }
            Self::Unheard => {
                "the daemon started again while the agent was asked for its handoff and cannot tell its answer, so its session goes on"
            }
            Self::Interrupted => {
                "somebody stopped the turn in which the agent was asked for its handoff, so its session goes on"
            }
            Self::Ended => "the session was ended while it was asked for its handoff, so nothing starts",
            Self::NoHandoff => "the agent wrote no handoff, so none is kept",
        })
    }
}

/// Whether an agent wrote this under a heading that has nothing. The question asks for `None.`
fn is_none(text: &str) -> bool {
    let word = text.trim();
    word.strip_suffix('.')
        .unwrap_or(word)
        .eq_ignore_ascii_case("none")
}

/// What the agent wrote of its work, or `None` where it wrote no handoff. One that has nothing under any heading says
/// nothing, so it is none.
fn written(words: &str) -> Option<Sections> {
    let sections = answer(words)?;
    let mut texts = Section::ALL
        .into_iter()
        .filter_map(|section| sections.get(section));
    texts.any(|text| !is_none(text)).then_some(sections)
}

/// The document that comes of what was heard, or why none does. `pack` builds the pack of the session, and
/// is called only where it is needed. Work has a goal, so an agent that writes that it has none left that
/// section out.
///
/// # Errors
///
/// Why nothing is stored and no session starts. The session stays as it is.
pub fn settle(
    wanted: For,
    heard: &Heard,
    pack: impl FnOnce() -> Sections,
) -> Result<Document, LetGo> {
    let written = match heard {
        Heard::Words(words) => written(words.as_str()),
        Heard::Failed | Heard::Unheard | Heard::Interrupted | Heard::Runs
            if wanted == For::Person =>
        {
            None
        }
        Heard::Ended(cause) if cause.is_loss() => None,
        Heard::Failed => return Err(LetGo::Failed),
        Heard::Unheard => return Err(LetGo::Unheard),
        Heard::Interrupted => return Err(LetGo::Interrupted),
        Heard::Runs => return Err(LetGo::Runs),
        Heard::Ended(_) => return Err(LetGo::Ended),
        Heard::Prompted => return Err(LetGo::Prompted),
    };
    match (written, wanted) {
        (Some(mut sections), _) => {
            if sections.get(Section::Goal).is_some_and(is_none) {
                sections.set(Section::Goal, "");
            }
            let complete = sections.missing().is_empty();
            let sections = if complete {
                sections
            } else {
                sections.filled_from(&pack())
            };
            Ok(Document {
                how: CarryHow::Handoff,
                sections,
                complete,
            })
        }
        (None, For::Person | For::Policy) => Ok(Document {
            how: CarryHow::Pack,
            sections: pack(),
            complete: false,
        }),
        (None, For::Later) => Err(LetGo::NoHandoff),
    }
}

/// Whether the next session starts at once from the document of a session that stands so, or once somebody
/// speaks to the agent. A session that rests never starts to work by itself after a rotation by policy: a
/// start that nobody needs costs the start of a context, and the next session would work with nobody there.
pub fn starts(wanted: For, stands: Stands) -> bool {
    match wanted {
        For::Person => true,
        For::Policy => stands == Stands::Open,
        For::Later => false,
    }
}

/// Whether the wait of an agent that was asked at `asked` is over at `now`. It is over as well where the
/// clock went back behind the question, since nobody can say then how long it lasted.
pub fn over(asked: Timestamp, now: Timestamp) -> bool {
    let until = Duration::from_millis(MOST_MS)
        .ok()
        .and_then(|most| asked.checked_add(most));
    now < asked || until.is_none_or(|until| now >= until)
}

#[cfg(test)]
mod tests;
