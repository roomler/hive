//! Why a session is not ended unasked, by what its harness and the log say and by what the keeper of its processes says.
//!
//! The harness says its own work ([`hive_orch::rotation::read`]). A program that a command left behind by itself, as a
//! server that a shell started and put in the background, is none of that, and it ends with the session. The keeper sees
//! it: it holds every process of the session, and what the harness started and still holds has the harness above it.

use core::fmt;

use hive_core::id::SessionId;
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
