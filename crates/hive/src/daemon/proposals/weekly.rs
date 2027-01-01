//! The job `proposals` of the scheduler, over the desk of the daemon.

use hive_core::id::{NodeId, SessionId, TurnId};
use hive_orch::timers::drive::Answer;

use super::serve::desk_of;
use crate::scheduler::{NotJoined, Seams};

/// The seams of the daemon of a node: the pass of the optimizer, and [`NotJoined`] for the work of the blocks that
/// have not joined.
#[derive(Clone, Copy, Debug)]
pub struct Weekly(pub NodeId);

impl Seams for Weekly {
    fn limits(&self) -> Answer {
        NotJoined.limits()
    }

    fn keep_warm(&self, session: SessionId) -> Answer {
        NotJoined.keep_warm(session)
    }

    fn handoff(&self, session: SessionId) -> Answer {
        NotJoined.handoff(session)
    }

    fn analyse(&self) -> Answer {
        NotJoined.analyse()
    }

    fn roll_up(&self, turns: &[TurnId]) -> Answer {
        NotJoined.roll_up(turns)
    }

    /// A daemon without a desk fails the firing: an idle one would say that nothing was found.
    fn propose(&self) -> Answer {
        let Some(desk) = desk_of(self.0) else {
            return Answer::Failed("this daemon holds no desk for the proposals".to_owned());
        };
        desk.proposes().map_or_else(Answer::Failed, Answer::Done)
    }
}
