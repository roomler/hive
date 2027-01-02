//! Why a session is not ended unasked, by what its harness and the log say and by what the keeper of its processes says.
//!
//! The harness says its own work ([`hive_orch::rotation::read`]). A program that a command left behind by itself, as a
//! server that a shell started and put in the background, is none of that, and it ends with the session. The keeper sees
//! it: it holds every process of the session, and what the harness started and still holds has the harness above it.

use core::fmt;

use hive_core::event::{Data, Event, Source};
use hive_core::id::SessionId;
use hive_core::spine::EndCause;
use hive_orch::rotation::read::Held;

use super::carry::Carrying;

/// Why a session stays. As a text it goes on from the name of the session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stays {
    /// Something goes on in it, or nobody can say that nothing does.
    Held(Held),
    /// So many programs run in it that a command left behind.
    LeftBehind(usize),
    /// The keeper does not say whether one does, for this reason.
    NotSaid(String),
    /// Hive could not end it for its last rotation, which was given up, and its agent did nothing since.
    GivenUp,
}

impl fmt::Display for Stays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Held(held) => held.fmt(f),
            Self::LeftBehind(1) => {
                f.write_str("has 1 program that a command left running, which ends with it")
            }
            Self::LeftBehind(programs) => write!(
                f,
                "has {programs} programs that a command left running, which end with it"
            ),
            Self::NotSaid(why) => write!(
                f,
                "may have a program that a command left running, since its keeper does not say it: {why}"
            ),
            Self::GivenUp => f.write_str(
                "could not be ended for its last rotation, which Hive gave up, and its agent did nothing since",
            ),
        }
    }
}

/// What became of the last end of a session for the next one of its agent, by the events of the session in the order of
/// the log. Hive writes those of a rotation as they happen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum LastEnd {
    /// It was for no next session, or the agent worked since.
    #[default]
    Other,
    /// The session ended for the next one.
    Rotated,
    /// Hive took that back: the session was not ended, and the rotation is given up.
    GivenUp,
}

impl LastEnd {
    /// Takes an event of the session.
    pub(super) fn take(&mut self, event: &Event) {
        match &event.data {
            Data::SessionEnded(end) if end.cause == (EndCause::Rotated {}) => *self = Self::Rotated,
            Data::SessionEnded(_) | Data::TurnStarted(_) => *self = Self::Other,
            // One that names nobody takes an end back.
            Data::SessionResumed(_)
                if *self == Self::Rotated
                    && event.source == Source::Hive
                    && event.actor.is_none() =>
            {
                *self = Self::GivenUp;
            }
            _ => {}
        }
    }
}

impl Carrying {
    /// What the keeper says of the programs that a command left running in `session`, or `None` where there is
    /// none.
    pub(super) fn left_behind(&self, session: SessionId) -> Option<Stays> {
        match self.sessions().left_behind(session) {
            Ok(0) => None,
            Ok(programs) => Some(Stays::LeftBehind(programs)),
            Err(why) => Some(Stays::NotSaid(why)),
        }
    }
}
