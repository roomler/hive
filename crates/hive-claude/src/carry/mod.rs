//! Carrying a session over: a resume under its own id, a fork under a new one, and a fresh session
//! whose brief is a handoff or a pack.
//!
//! A carry-over is a launch with another start ([`Start`]), and goes through the same plan and the
//! same control as a launch, so every rule of a launch holds for it:
//!
//! - a resume goes on under the harness's id of the session that it resumes (`--resume`), and
//!   gives no `--session-id`, so the session keeps its id in Hive and in the harness;
//! - a fork resumes the session with `--fork-session` and the new id that Hive gives
//!   (`--session-id`), and the session it forks stays as it was. Beside `--resume`, Hive gives
//!   `--session-id` only to a fork. A fork whose new id is the id that it forks is refused
//!   ([`Refused::ForkOfItself`]);
//! - a fresh session is a new session whose brief is the handoff or the pack, sent as its first
//!   prompt. One whose brief is empty is refused ([`Refused::NoBrief`]): it would start a session
//!   that carries nothing over.
//!
//! The brief of a resume or a fork, where it has one, is the first prompt of the process, a prompt
//! that goes on from the turns that the session already has.
//!
//! What Hive writes of a carry-over, `session.launched` with its cause, how the state was carried
//! and the session it continues, is the daemon's, which knows the cause; the adapter starts the
//! process and gives the harness's id of the session that runs.

use hive_adapter::{CarryOver, ControlError, Launch};

use crate::launch::control::id_of;
use crate::launch::{Refused, Start};

/// A carry-over as the launch of its new session and the start of its process.
#[derive(Clone, Debug)]
pub struct Carried {
    /// The launch of the new session.
    pub launch: Launch,
    /// How its process starts: a resume, a fork, or a new session.
    pub start: Start,
}

/// The launch and the start of a carry-over, or the refusal of one that would carry nothing over
/// ([`Refused::NoBrief`]) or that the contract adds after this adapter was built
/// ([`ControlError::Cannot`]). A fork or a fresh session takes the id of its launch ([`id_of`]).
pub fn carried(carry: CarryOver) -> Result<Carried, ControlError> {
    match carry {
        CarryOver::Resume {
            launch,
            from,
            fork: false,
        } => Ok(Carried {
            launch,
            start: Start::Resume(from),
        }),
        CarryOver::Resume {
            launch,
            from,
            fork: true,
        } => {
            let id = id_of(&launch)?;
            Ok(Carried {
                launch,
                start: Start::Fork { from, id },
            })
        }
        CarryOver::Fresh { launch, .. } if launch.brief.is_empty() => {
            Err(ControlError::Harness(Box::new(Refused::NoBrief)))
        }
        CarryOver::Fresh { launch, .. } => {
            let id = id_of(&launch)?;
            Ok(Carried {
                launch,
                start: Start::New(id),
            })
        }
        _ => Err(ControlError::Cannot),
    }
}
