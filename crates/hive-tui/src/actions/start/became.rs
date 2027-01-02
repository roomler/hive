//! What a launch became where a budget lowered its tier or the session did not start, in the words that the terminal
//! UI says after a launch and that `hive steer launch` says after the yes. The web UI holds the same words in its own
//! code, and its tests hold them to these.
//!
//! The daemon answers a launch once it is recorded, and its answer says nothing of the tier. The decision of the
//! router is written with the launch, so it stands in the events of the session as soon as the event does that
//! records the launch. A start that fails is recorded as the end of a session that has no start.

use std::fmt::Write as _;

use hive_api::contract::live::{EventItem, EventPage};
use hive_core::event::placement::{Chosen, Level};
use hive_core::event::{Data, ReadEvent};
use hive_core::id::SessionId;
use hive_core::placement::{DialSetting, Tier};
use hive_core::spine::EndCause;

use super::TIERS;

/// The kinds of the events that say what became of a launch.
pub const KINDS: &str = "placement.decided,session.launched,session.started,session.ended";

/// What the terminal UI and the web UI say of a session whose start failed. The command line names the file of the log.
/// What a harness wrote before it ended is in no log, since it may hold anything: the log names the file.
pub const NOT_STARTED: &str = "The session did not start. The daemon's log says why, or names the file harness.err in which the harness said it. The log is logs/daemon.log in the home of Hive (~/.hive, where HIVE_HOME names no other), or the window in which hive daemon runs.";

/// What is said after that, since what the launch was sent with is lost with no start that failed. The form of the
/// terminal UI holds it as it is opened with nothing written, and else offers it. That of the web UI held it all the
/// time.
pub const GIVEN_BACK: &str = "What you wrote is kept for the form of a new session.";

/// What is said of one that somebody stopped before it started.
pub const STOPPED: &str = "The session was stopped before it started.";

/// The model and the effort of a session, in words. `shown` gives a name as the surface shows a text that a harness
/// reported.
pub fn dial(
    model: &DialSetting,
    effort: Option<&DialSetting>,
    shown: impl Fn(&str) -> String,
) -> String {
    let mut words = format!("the model {}", shown(&model.reported()));
    if let Some(effort) = effort {
        let _ = write!(words, " at the effort {}", shown(&effort.reported()));
    }
    words
}

/// What the events of a session say of its launch.
#[derive(Default)]
pub struct Stands {
    /// Whether the record of the launch was read, so that a decision made for it was read too.
    pub launched: bool,
    /// What the router decided for the launch, where it is on: the first decision that is not in shadow, since one in
    /// shadow changes nothing and a later one is of a worker of the session.
    pub decided: Option<Chosen>,
    /// Whether the session started.
    pub started: bool,
    /// How it ended.
    pub ended: Option<EndCause>,
}

impl Stands {
    /// What the events of `page` say.
    pub fn of(page: &EventPage) -> Self {
        let mut stands = Self::default();
        for item in &page.items {
            let EventItem::Read { event, .. } = item else {
                continue;
            };
            let Ok(ReadEvent::Read(event)) = event.read() else {
                continue;
            };
            match event.into_fields().data {
                Data::SessionLaunched(_) => stands.launched = true,
                Data::PlacementDecided(decided)
                    if decided.level != Level::Shadow && stands.decided.is_none() =>
                {
                    stands.decided = Some(decided.placement);
                }
                Data::SessionStarted(_) => stands.started = true,
                Data::SessionEnded(ended) => stands.ended = Some(ended.cause),
                _ => {}
            }
        }
        stands
    }

    /// What is said where the session ended and never started.
    pub fn failed(&self) -> Option<&'static str> {
        match self.ended {
            _ if self.started => None,
            None => None,
            Some(EndCause::Stopped {}) => Some(STOPPED),
            Some(_) => Some(NOT_STARTED),
        }
    }
}

/// The line that says of the launch of `session` that a budget lowered its tier, or `None` where none did. `runs` is
/// what the session runs on ([`dial`]), and `not` what may stand after it.
pub fn lowered(session: SessionId, chosen: &Chosen, runs: &str, not: &str) -> Option<String> {
    let from = name(chosen.reason.downgraded_from?);
    let to = name(chosen.tier);
    Some(format!(
        "A budget lowered it from {from} to {to}: it runs on {runs}{not}. hive why {session} names the budget."
    ))
}

/// What is said of a session that runs on the account `shown`, which pays by an API key.
pub fn pays(shown: &str) -> String {
    format!("The session pays by an API key, on the account {shown}, so each request costs money.")
}

/// What is said where the daemon did not say what the router decided.
pub fn not_told(session: SessionId) -> String {
    format!(
        "It is not known whether a budget lowered the tier. hive why {session} says what the session runs on."
    )
}

/// The word of a tier.
fn name(tier: Tier) -> &'static str {
    let named = TIERS.iter().find(|(of, _)| *of == Some(tier));
    named.map_or("another tier", |(_, name)| name)
}
