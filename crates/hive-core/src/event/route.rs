//! The route family: a route was checked (`docs/concepts/node-and-landscape.md`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::name::LandscapeName;
use crate::time::Duration;

/// `route.checked`: the node agent at a route's start checked whether the route is usable.
///
/// The route starts at the envelope's node, which ran the check, and its time is the envelope's
/// time. The check runs when a person asks, in the planner's preflight of a run, and when a
/// connector fails. The actor is none, a person, an agent, a schedule or a rule: the person where a
/// person asked for it, and none where a failed connector began the check. The verdict follows from
/// the parts: a route is reachable when every part answered. The check is the measurement. Whether
/// a route that a plan needs is ready is the planner's verdict from the latest check from that node
/// to the landscape of that connector, and a new verdict is a new `plan.checked`. Serialised as
/// `{"landscape":"office","to":"database","parts":[{"kind":"vpn","name":"corp","answer":"up","round_trip":null}],"took":400}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Checked {
    /// The landscape that declares the route, in which the node and the parts are named. A name is
    /// unique only within its landscape.
    pub landscape: LandscapeName,
    /// The node at the route's end, by the name the person gave it in the landscape.
    pub to: LandscapeName,
    /// What each part of the route answered, in the order of the route from its start.
    #[schemars(length(min = 1))]
    pub parts: Vec<RoutePart>,
    /// How long the check took.
    pub took: Duration,
}

impl Checked {
    /// Whether the route is usable: every part answered.
    pub fn verdict(&self) -> RouteVerdict {
        if self.parts.iter().all(|part| part.answer == PartAnswer::Up) {
            RouteVerdict::Reachable
        } else {
            RouteVerdict::Unreachable
        }
    }
}

impl Kind for Checked {
    const NAME: &'static str = "route.checked";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Run);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// A route has at least one part: the last hop to its end.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        if self.parts.is_empty() {
            return Err(EventError::NoParts);
        }
        Ok(())
    }
}

/// One part of a route, and what it answered.
///
/// Serialised as `{"kind":"tunnel","name":"app-vm","answer":"up","round_trip":38}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoutePart {
    /// What kind of part it is.
    pub kind: PartKind,
    /// The part by the name the person gave it: the VPN, or the node that the tunnel, the jump or
    /// the direct hop reaches.
    pub name: LandscapeName,
    /// What the part answered.
    pub answer: PartAnswer,
    /// How long a round trip through the part took, where it was measured.
    pub round_trip: Option<Duration>,
}

/// The kinds of part of a route.
///
/// Serialised as `"direct"`, `"jump"`, `"vpn"` or `"tunnel"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// A node reached directly.
    Direct,
    /// A jump node that the route goes through.
    Jump,
    /// A VPN that must be up.
    Vpn,
    /// A tunnel that must be open.
    Tunnel,
}

/// What a part of a route answered.
///
/// Serialised as `"up"`, `"down"` or `"no_answer"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartAnswer {
    /// The VPN is up, the tunnel open, the node reached.
    Up,
    /// The part said that it is down or closed.
    Down,
    /// The part did not answer in time.
    NoAnswer,
}

/// Whether a route is usable.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RouteVerdict {
    /// Every part answered.
    Reachable,
    /// A part is down or did not answer.
    Unreachable,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Data;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    const VPN: &str = r#"{"kind":"vpn","name":"corp","answer":"up","round_trip":null}"#;

    fn checked(parts: &str) -> String {
        format!(r#"{{"landscape":"office","to":"database","parts":[{parts}],"took":400}}"#)
    }

    #[test]
    fn a_route_is_reachable_when_every_part_answered() {
        let tunnel = r#"{"kind":"tunnel","name":"app-vm","answer":"up","round_trip":38}"#;
        let direct =
            r#"{"kind":"direct","name":"database","answer":"no_answer","round_trip":null}"#;
        let verdict = |parts: &str, actor, depth| {
            let event = round_trip(&text(EVENT, "route.checked", &checked(parts), actor, depth));
            let Data::RouteChecked(checked) = &event.data else {
                panic!("{event:?}");
            };
            checked.verdict()
        };
        let up = format!("{VPN},{tunnel}");
        assert_eq!(
            verdict(&up, PERSON, Depth::Installation),
            RouteVerdict::Reachable
        );
        let down = format!("{VPN},{tunnel},{direct}");
        assert_eq!(
            verdict(&down, "null", Depth::Run),
            RouteVerdict::Unreachable
        );
        let none = read(&text(
            EVENT,
            "route.checked",
            &checked(""),
            "null",
            Depth::Run,
        ));
        assert_eq!(none.unwrap_err(), EventError::NoParts);
    }
}
