//! The placement family: the router decided a placement.
//!
//! A decision is for the agent of its envelope, in the session of its envelope. Where that agent is
//! the agent of the session, as its `session.started` names it, the decision is the session's own.
//! Where it is another agent, it is the decision of a worker hosted in that session: a worker that a
//! harness started inside the session of another agent, as Claude Code starts its native workers,
//! which has no session of its own and whose own events sit in its host's session under its own
//! agent. A router decides such a worker once, when the worker's start is taken, at any level.
//!
//! The data is the same for both, and no rule of the kind tells them apart, since an event does
//! not say which agent its session belongs to. A reader that takes a decision as the session's
//! holds the agent of its envelope against the session's start, and a reader that keys decisions
//! by the session alone takes a worker's decision for its host's. A decision that names the agent
//! of its session reads as the session's own.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::id::{NodeId, WorkspaceId};
use crate::name::HarnessName;
use crate::placement::{AccountRef, DialSetting, Placement, PlacementFields, Reason, Tier};

/// `placement.decided`: the router chose a placement for a session, with its reason
/// (`docs/concepts/router.md`).
///
/// The envelope's session is the session the placement is for. Hive makes the session's id when it
/// decides, so the decision comes before the session's start. A decision is always a choice, so
/// the event carries the chosen placement as it is, with no kind beside it.
///
/// What the router decided and what the session runs with, which the sources of the session
/// report in `session.reported`, may differ. In shadow mode the session is one that Hive observes
/// and the decision is what the router would have chosen, and at the level advise the person or
/// the coordinator may apply it or not: that difference is the point of both levels. So the record
/// of the session holds the chosen placement only where the level is `enforce`, and otherwise
/// what the session's start and its reports observed.
///
/// The router decides and names no actor. A dial that a person set says so in its source, and who
/// asked for the launch or the rotation is the actor of `session.launched`. Only Hive writes the
/// kind, which has no key and a made id. Serialised as
/// `{"placement":{"harness":"claude-code","node":"<id>","workspace":"<id>","tier":"deep","model":"...","effort":"high","account":null,"reason":{...}},"level":"enforce"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decided {
    /// The choice and the reason.
    pub placement: Chosen,
    /// What became of the choice: reported, shown, or applied.
    pub level: Level,
}

impl Decided {
    /// A decision of the router that was held to nothing beside it.
    ///
    /// Who makes a decision makes it here and not by its fields, so that a later version of the
    /// kind adds a field without a change to them.
    pub fn by_the_router(placement: Chosen, level: Level) -> Self {
        Self { placement, level }
    }
}

/// A placement that the router chose: the fields of a chosen [`Placement`], which keep its rules.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Chosen {
    /// The harness the session runs in.
    pub harness: HarnessName,
    /// The node the session runs on.
    pub node: NodeId,
    /// The workspace the session runs in.
    pub workspace: WorkspaceId,
    /// The tier.
    pub tier: Tier,
    /// The model the tier resolved to on the harness.
    pub model: DialSetting,
    /// The effort the tier resolved to, or `null` where the model has no effort to set.
    pub effort: Option<DialSetting>,
    /// The account, or `null` where it is not known, because no order of accounts is known or
    /// because no source has reported the account that the session runs on.
    pub account: Option<AccountRef>,
    /// What decided each part: the harness, the tier, the account, the node and the workspace.
    pub reason: Reason,
}

impl Chosen {
    /// The placement that this choice is, or the rule of a placement that it breaks.
    pub fn placement(&self) -> Result<Placement, EventError> {
        Ok(Placement::new(PlacementFields::Chosen {
            harness: self.harness.clone(),
            node: self.node,
            workspace: self.workspace,
            tier: self.tier,
            model: self.model.clone(),
            effort: self.effort.clone(),
            account: self.account.clone(),
            reason: self.reason.clone(),
        })?)
    }
}

impl Kind for Decided {
    const NAME: &'static str = "placement.decided";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The choice keeps the rules of a chosen placement: an account that the strategy `priority`
    /// or `most-headroom` or the person chose is one that the person listed, a reason without a
    /// source of the account names no account, a tier is not lowered to itself, and no tier is
    /// lowered to `max`. The agent of the envelope is the session's or a worker hosted in it, which
    /// no rule here can tell apart (the module doc).
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        self.placement.placement().map(|_| ())
    }
}

/// The level of control the router decided at (`docs/concepts/router.md`, three levels).
///
/// Serialised as `"shadow"`, `"advise"` or `"enforce"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Computed for a session Hive observes, to report the difference in cost. Nothing changed.
    Shadow,
    /// Shown to the person or the coordinator, who applies it.
    Advise,
    /// Set at the launch of the session.
    Enforce,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Data;
    use crate::event::tests::{AGENT, EVENT, SESSION, read, round_trip, text};
    use crate::id::{AgentId, ExternalId, SessionId};
    use crate::spine::SpineError;

    const PLACE: &str = r#""harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7006-8203-040506070809""#;

    fn chosen(tier: &str, downgraded_from: &str) -> String {
        format!(
            r#"{{{PLACE},"tier":"{tier}","model":"claude-opus-4-5","effort":"high","account":null,"reason":{{"harness":null,"tier":{{"kind":"rule","rule":"reviewers","project":null}},"downgraded_from":{downgraded_from},"account":{{"kind":"kept"}},"node":null,"workspace":null}}}}"#
        )
    }

    #[test]
    fn a_placement_decided_is_a_chosen_one_with_its_level() {
        for level in ["shadow", "advise", "enforce"] {
            let data = format!(
                r#"{{"placement":{},"level":"{level}"}}"#,
                chosen("deep", "null")
            );
            round_trip(&text(
                EVENT,
                "placement.decided",
                &data,
                "null",
                Depth::Session,
            ));
        }
        let decided = format!(
            r#"{{"placement":{},"level":"enforce"}}"#,
            chosen("deep", "null")
        );
        let rule = r#"{"kind":"rule","rule":"reviewers","project":null}"#;
        assert_eq!(
            read(&text(
                EVENT,
                "placement.decided",
                &decided,
                rule,
                Depth::Session
            ))
            .unwrap_err(),
            EventError::Actor
        );
        let tagged = format!(
            r#"{{"placement":{},"level":"shadow"}}"#,
            chosen("deep", "null")
        )
        .replace(r#"{"placement":{"#, r#"{"placement":{"kind":"chosen","#);
        assert!(matches!(
            read(&text(
                EVENT,
                "placement.decided",
                &tagged,
                "null",
                Depth::Session
            )),
            Err(EventError::Data { .. })
        ));
        let to_itself = format!(
            r#"{{"placement":{},"level":"advise"}}"#,
            chosen("fast", r#""fast""#)
        );
        assert_eq!(
            read(&text(
                EVENT,
                "placement.decided",
                &to_itself,
                "null",
                Depth::Session
            ))
            .unwrap_err(),
            EventError::Spine(SpineError::DowngradedToSame)
        );
    }

    /// A decision for a worker hosted in the session names the worker as the agent of its envelope,
    /// in the session of its envelope, and is the same data as a decision of the session: at each
    /// of the three levels it reads and writes back as it came, in the first version of the kind,
    /// and nothing in the event tells it from the session's, which a reader learns from the start
    /// of the session (the module doc).
    #[test]
    fn a_decision_for_a_worker_hosted_in_the_session_names_the_worker_as_its_agent() {
        let session: SessionId = serde_json::from_str(&format!(r#""{SESSION}""#)).unwrap();
        let harness_id = ExternalId::try_from("a3f9c2e17b6d04e58".to_owned()).unwrap();
        let worker = AgentId::worker(session, &harness_id);
        for level in ["shadow", "advise", "enforce"] {
            let data = format!(
                r#"{{"placement":{},"level":"{level}"}}"#,
                chosen("standard", "null")
            );
            let of_the_session = round_trip(&text(
                EVENT,
                "placement.decided",
                &data,
                "null",
                Depth::Session,
            ));
            let text_of_the_worker =
                text(EVENT, "placement.decided", &data, "null", Depth::Session).replace(
                    &format!(r#""agent":"{AGENT}""#),
                    &format!(r#""agent":"{worker}""#),
                );
            let of_the_worker = round_trip(&text_of_the_worker);
            assert!(text_of_the_worker.contains(r#""version":1,"#), "{level}");
            assert_eq!(of_the_worker.agent, Some(worker), "{level}");
            assert_eq!(of_the_worker.session, Some(session), "{level}");
            assert_eq!(of_the_worker.data.version(), Version::FIRST, "{level}");
            assert_eq!(of_the_worker.data, of_the_session.data, "{level}");
            assert!(
                matches!(of_the_worker.data, Data::PlacementDecided(_)),
                "{level}"
            );
        }
    }
}
