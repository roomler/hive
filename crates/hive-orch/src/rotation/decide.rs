//! The decision: from why a rotation is due and how the session stands, to how the work goes on.
//!
//! [`chart`] is the chart of the page (`docs/concepts/rotation.md`, the decision) and holds
//! nothing else, and a test walks the chart of the page beside it. Three things ask it:
//!
//! - [`rotate`], where a cause fired;
//! - [`come_back`], where somebody continues a session that ended. A small context or a warm cache
//!   is resumed in place, and a large context on a cold cache is not written again;
//! - [`by_hand`], where a person rotates an agent and may name the way.
//!
//! Three facts stand beside the chart. A handoff takes one more turn, so a session whose account has
//! no turn left counts as one that is gone. Where the session did nothing since its last
//! handoff, that handoff is current: it takes the place of a pack and of a second turn that would
//! ask for the same again. And an agent that was asked for a handoff and wrote none is not asked again
//! before the person prompts it: the work goes on from a pack, unless the person asks for a handoff by
//! that word.

use core::fmt;

use hive_core::spine::{EndCause, RotationCause};

/// The tokens from which a context is large, where the settings name no other number. The first
/// request of a session writes its tools, its instructions and its brief, some tens of thousands of
/// tokens, so from here on a cold resume writes several times what a fresh start does.
pub const LARGE: u64 = 100_000;

/// How the work goes on.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Way {
    /// In the same session, with its whole context. No generation starts.
    Resume,
    /// In the next generation, from a handoff that the agent is asked for in one more turn.
    Ask,
    /// In the next generation, from the handoff that the agent wrote last.
    Latest,
    /// In the next generation, from a pack.
    Pack,
}

/// The last handoff of the session, as it stands to what the session did since.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kept {
    /// There is none.
    None,
    /// The session went on after it.
    Behind,
    /// The session did nothing since.
    Current,
}

/// How a session stands at the time of a decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Standing {
    /// How the session ended, or `None` where it lives.
    pub end: Option<EndCause>,
    /// Whether its account has room for one more turn. An account that is used up has none.
    pub turn_left: bool,
    /// Whether its cache is warm. A cache of which nothing is known is not.
    pub warm: bool,
    /// The tokens of its context: what its next request reads from a warm cache, and writes again
    /// on a cold one. 0 for a session that made no request, and `None` where it made some and none is
    /// known. One that is not known counts as large, so that nobody writes it again unseen.
    pub context: Option<u64>,
    /// Its last handoff.
    pub handoff: Kept,
    /// Whether the agent was asked for a handoff since the person prompted it last, and wrote none.
    pub refused: bool,
}

impl Standing {
    /// Whether the session can be asked for a handoff: it lives, and it has a turn left.
    pub fn can_answer(&self) -> bool {
        self.end.is_none() && self.turn_left
    }

    /// Whether its context is large, where one of `large` tokens is.
    pub fn is_large(&self, large: u64) -> bool {
        self.context.is_none_or(|context| context >= large)
    }

    /// Whether the next request would write a large context again.
    pub fn is_dear(&self, large: u64) -> bool {
        !self.warm && self.is_large(large)
    }

    /// The same session as the next request sees it on another account or with another model: a
    /// cache belongs to one of each, so it is cold there.
    pub fn moved(self) -> Self {
        Self {
            warm: false,
            ..self
        }
    }
}

/// How the work goes on, and what is written of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision {
    /// How the work goes on.
    pub way: Way,
    /// The cause that the next generation names, or that led to the resume in place. `None` where
    /// somebody came back to a session that goes on, which no rotation caused.
    pub cause: Option<RotationCause>,
}

/// The chart of the page: how the work goes on after a cause fired. A cause that moves the work
/// ([`moves`]) is not answered by a session that stays where it is.
pub const fn chart(alive: bool, warm: bool, moves: bool, large: bool) -> Way {
    match (alive, warm, moves || large) {
        (false, _, _) | (true, false, true) => Way::Pack,
        (true, true, _) => Way::Ask,
        (true, false, false) => Way::Resume,
    }
}

/// Whether a cause moves the work: to another account, another model or another place. A resume in place
/// keeps all three.
pub const fn moves(cause: RotationCause) -> bool {
    matches!(
        cause,
        RotationCause::Account | RotationCause::Tier | RotationCause::Place
    )
}

/// How the work of a session goes on after `cause` fired, where a context of `large` tokens is
/// large.
pub fn rotate(cause: RotationCause, standing: &Standing, large: u64) -> Decision {
    let way = match chart(
        standing.can_answer(),
        standing.warm,
        moves(cause),
        standing.is_large(large),
    ) {
        Way::Ask if standing.refused => Way::Pack,
        way => way,
    };
    Decision {
        way: with_what_is_kept(way, standing.handoff),
        cause: Some(named(cause, standing.end)),
    }
}

/// How the work goes on where somebody continues a session that ended, whichever generation of its
/// agent it is. The measure is what the next request would cost: a context that is small or whose
/// cache is warm is resumed in place, and one that is large and cold starts a new generation. A warm
/// cache of an account that has no turn left reads nothing: the session is refused there, and on another
/// account it is written again. One that ended before its first request, as a launch that never began,
/// starts a new generation as well: the harness holds no conversation of it. A session that lives goes on.
pub fn come_back(standing: &Standing, large: u64) -> Decision {
    let began = standing.context != Some(0);
    let reads = standing.warm && standing.turn_left;
    let cheap = began && (reads || !standing.is_large(large));
    if standing.end.is_none() || cheap {
        return Decision {
            way: Way::Resume,
            cause: None,
        };
    }
    in_the_next(standing)
}

/// How the work of a session that ended goes on in the next generation of its agent, whatever the next request in the
/// session itself would cost.
pub fn in_the_next(standing: &Standing) -> Decision {
    Decision {
        way: with_what_is_kept(Way::Pack, standing.handoff),
        cause: Some(named(RotationCause::Cache, standing.end)),
    }
}

/// How the work goes on where somebody speaks to an agent whose last session policy ended while it rested:
/// that session ended to rotate, and no generation came after it.
/// Its rotation goes on now, whatever its cache, from the handoff that it wrote. The next generation names
/// what policy rotated it for: its account where that has no turn left, and its context otherwise.
pub fn go_on(standing: &Standing) -> Decision {
    let cause = if standing.turn_left {
        RotationCause::Context
    } else {
        RotationCause::Account
    };
    Decision {
        way: with_what_is_kept(Way::Pack, standing.handoff),
        cause: Some(cause),
    }
}

/// The way that a person names for a rotation by hand.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Word {
    /// From a handoff that the agent writes now.
    Handoff,
    /// From the handoff that the agent wrote last, whatever it did since.
    Latest,
    /// From a pack.
    Pack,
}

/// What a person asks the next generation to change.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    /// Another account.
    pub account: bool,
    /// Another tier.
    pub tier: bool,
    /// Another node or workspace.
    pub place: bool,
}

/// How the work goes on where a person rotates an agent by hand. Without a word it goes on as after
/// any other cause. The word of the person decides against the chart, but for what cannot be done.
pub fn by_hand(
    word: Option<Word>,
    asked: Asked,
    standing: &Standing,
    large: u64,
) -> Result<Decision, Refused> {
    let cause = cause_by_hand(asked, standing);
    let way = match (word, standing.handoff) {
        (None, _) => return Ok(rotate(cause, standing, large)),
        (Some(Word::Pack), _) => Way::Pack,
        (Some(Word::Handoff), Kept::Current)
        | (Some(Word::Latest), Kept::Current | Kept::Behind) => Way::Latest,
        (Some(Word::Handoff), _) if standing.can_answer() => Way::Ask,
        (Some(Word::Handoff), _) if standing.end.is_some() => return Err(Refused::Ended),
        (Some(Word::Handoff), _) => return Err(Refused::NoTurnLeft),
        (Some(Word::Latest), Kept::None) => return Err(Refused::NoHandoff),
    };
    Ok(Decision {
        way,
        cause: Some(cause),
    })
}

/// The cause that a rotation by hand names, since a person gives a wish and no cause: that the work
/// moves, its account or its tier where the person changes one, and otherwise what the cache says.
fn cause_by_hand(asked: Asked, standing: &Standing) -> RotationCause {
    let cause = if asked.place {
        RotationCause::Place
    } else if asked.account {
        RotationCause::Account
    } else if asked.tier {
        RotationCause::Tier
    } else if standing.warm {
        RotationCause::Context
    } else {
        RotationCause::Cache
    };
    named(cause, standing.end)
}

/// Why a word of the person cannot be followed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// The session ended, so it writes no handoff.
    Ended,
    /// The account of the session is used up, so it writes no handoff.
    NoTurnLeft,
    /// The session never wrote a handoff.
    NoHandoff,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ended => {
                "the session ended, so it cannot write a handoff: a pack is possible without it"
            }
            Self::NoTurnLeft => {
                "the account of the session is used up, so it cannot write a handoff: a pack is possible without it"
            }
            Self::NoHandoff => {
                "the session wrote no handoff yet: ask it for one, or start from a pack"
            }
        })
    }
}

impl std::error::Error for Refused {}

/// The cause that the next generation names: `loss` after a session that crashed, was killed or was
/// lost, whatever fired, since that is what ended it.
pub(super) fn named(cause: RotationCause, end: Option<EndCause>) -> RotationCause {
    if end.is_some_and(EndCause::is_loss) {
        RotationCause::Loss
    } else {
        cause
    }
}

/// The way with a handoff that is current in the place of a pack, and of the turn that would ask for
/// the same again.
fn with_what_is_kept(way: Way, handoff: Kept) -> Way {
    match (way, handoff) {
        (Way::Ask | Way::Pack, Kept::Current) => Way::Latest,
        (way, _) => way,
    }
}

#[cfg(test)]
mod tests;
