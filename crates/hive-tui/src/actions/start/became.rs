//! What a launch became where a budget lowered its tier, in the words that the terminal UI says after a launch and
//! that `hive steer launch` says after the yes. The web UI holds the same words in its own code, and its tests hold
//! them to these.
//!
//! The daemon answers a launch once it is recorded, and its answer says nothing of the tier. The decision of the
//! router is written with the launch, so it stands in the events of the session as soon as the event does that
//! records the launch.

use std::fmt::Write as _;

use hive_api::contract::live::{EventItem, EventPage};
use hive_core::event::placement::{Chosen, Level};
use hive_core::event::{Data, ReadEvent};
use hive_core::id::SessionId;
use hive_core::placement::{DialSetting, Tier};

use super::TIERS;

/// The kind of the event that holds a decision of the router.
pub const DECIDED: &str = "placement.decided";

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

/// The choice of the router for a launch, by the decisions of its session: the first that is not in shadow, since a
/// decision in shadow changes nothing and a later one is of a worker of the session.
pub fn decided(page: &EventPage) -> Option<Chosen> {
    page.items.iter().find_map(|item| {
        let EventItem::Read { event, .. } = item else {
            return None;
        };
        let Ok(ReadEvent::Read(event)) = event.read() else {
            return None;
        };
        match event.into_fields().data {
            Data::PlacementDecided(decided) if decided.level != Level::Shadow => {
                Some(decided.placement)
            }
            _ => None,
        }
    })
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
