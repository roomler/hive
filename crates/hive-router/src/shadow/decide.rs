//! A shadow decision: what the rules would have chosen for a session that Hive observes, or for a
//! worker that a harness started inside such a session, from the facts of its start.
//!
//! The decision is made when the start of the session is taken, from what is known then, as the
//! router decides a launch before it starts: so the report compares the session with what the
//! router would have done in its place, and never with a choice that knew how the session went.
//! The time of the decision is the time of the start, which the state carries; the router reads no
//! other.

use hive_core::event::placement::{Decided, Level};
use hive_core::event::{Data, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;

use crate::contract::{For, NoPlacement, Request, Router, State};

/// What Hive knows of a session when its start is taken, or of a worker hosted in a session when
/// the worker's start is taken: the session that hosts it, with the worker as the agent, the time
/// of the worker's start and its role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The session, or the session that hosts the worker.
    pub session: SessionId,
    /// Its agent, or the worker.
    pub agent: AgentId,
    /// Its run.
    pub run: RunId,
    /// The project of its run, as the run's start names it.
    pub project: ProjectId,
    /// The time of its start.
    pub started_at: Timestamp,
    /// The role its agent was started in, where something gave it one.
    pub role: Option<AgentRole>,
    /// The session as it was found: its harness, its node and its workspace, observed, with the
    /// model, the effort and the account left unknown, since the decision reads none of them.
    pub found: Placement,
}

/// The request of a session's facts: `For::Observed`, in its run's project, with the role of its
/// agent where that is a role of Hive, the kind that [`super::kind::of`] gives, no path (no fact of
/// a start names one), no need, no workspace and no retry.
pub fn request(facts: &Facts) -> Request {
    let mut request = Request::new(
        For::Observed {
            placement: facts.found.clone(),
        },
        facts.project,
    );
    request.run = Some(facts.run);
    request.role = match &facts.role {
        Some(AgentRole::Role { role }) => Some(role.clone()),
        _ => None,
    };
    request.kind = super::kind::of(facts.role.as_ref());
    request
}

/// The event of a shadow decision, but for its id and its node, which the writer gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShadowEvent {
    /// The time of the decision: the time of the session's start.
    pub at: Timestamp,
    /// The run.
    pub run: RunId,
    /// The agent.
    pub agent: AgentId,
    /// The session the decision is for.
    pub session: SessionId,
    /// The decision at the level `shadow`.
    pub decided: Decided,
}

impl ShadowEvent {
    /// The fields of the event: a `placement.decided` of the source `hive`, at the session's depth,
    /// with no turn and no actor, under the id and on the node that the writer gives: a made id
    /// (the kind has no key) and the node where Hive decided.
    pub fn fields(self, id: EventId, node: NodeId) -> EventFields {
        EventFields {
            id,
            at: self.at,
            node,
            source: Source::Hive,
            run: Some(self.run),
            agent: Some(self.agent),
            session: Some(self.session),
            turn: None,
            actor: None,
            data: Data::PlacementDecided(self.decided),
        }
    }
}

/// The shadow decision of a session: its request routed with a state that holds the time of its
/// start and nothing else (no harness to declare, no account, no node, no cache, no budget), and
/// recorded at the level `shadow`. The router's [`NoPlacement`] where it gives none, which for an
/// observed session is a tier with no dial on its harness.
pub fn decide<R: Router>(router: &R, facts: &Facts) -> Result<ShadowEvent, NoPlacement> {
    let request = request(facts);
    let state = State::new(facts.started_at, &[], &[], &[]);
    let decision = router.route(&request, &state)?;
    let decided = decision
        .record(Level::Shadow)
        .unwrap_or_else(|refused| panic!("a decision for an observed session: {refused}"));
    Ok(ShadowEvent {
        at: facts.started_at,
        run: facts.run,
        agent: facts.agent,
        session: facts.session,
        decided,
    })
}

#[cfg(test)]
mod tests {
    use hive_core::event::placement::Level;
    use hive_core::event::{Data, Event, Source};
    use hive_core::id::ReportedName;
    use hive_core::placement::{Placement, PlacementFields, Tier, TierSource};
    use hive_core::spine::AgentRole;

    use super::{Facts, decide, request};
    use crate::contract::{For, Router};
    use crate::rules::Rules;
    use crate::shadow::world::{
        agent_id, event_id, harness, kind, model_of, node_id, on_kind, on_role, policy, project_id,
        role, run_id, session_id, time, workspace_id,
    };

    /// Where the rules of a shadow decision are stated.
    const DECIDE: &str = "the module doc and decide of crates/hive-router/src/shadow/decide.rs";

    /// A session that the person started by hand in the project 1, in the harness `cli` on the
    /// node 1, as found with a model, an effort and an account unknown.
    fn facts(role: Option<AgentRole>) -> Facts {
        Facts {
            session: session_id(1),
            agent: agent_id(1),
            run: run_id(1),
            project: project_id(1),
            started_at: time(30),
            role,
            found: Placement::new(PlacementFields::Observed {
                harness: harness("cli"),
                node: node_id(1),
                workspace: workspace_id(1),
                model: None,
                effort: None,
                account: None,
            })
            .expect("an observed placement"),
        }
    }

    fn reported(name: &str) -> Option<AgentRole> {
        Some(AgentRole::Reported {
            name: ReportedName::from_reported(name).expect("a reported name of the tests"),
        })
    }

    /// The request of a session is the session as found, in its run's project, with its role of
    /// Hive or the kind of its reported worker, and nothing else.
    #[test]
    fn the_request_of_a_session_carries_its_role_or_its_kind_and_nothing_else() {
        let by_hand = request(&facts(None));
        assert_eq!(
            by_hand.for_,
            For::Observed {
                placement: facts(None).found
            }
        );
        assert_eq!(by_hand.project, project_id(1));
        assert_eq!(by_hand.run, Some(run_id(1)));
        assert_eq!((by_hand.role, by_hand.kind), (None, None));
        assert!(by_hand.paths.is_empty() && by_hand.needs.is_empty());
        assert!(by_hand.workspaces.is_empty() && by_hand.retry.is_none());

        let hive = request(&facts(Some(AgentRole::Role {
            role: role("reviewer"),
        })));
        assert_eq!((hive.role, hive.kind), (Some(role("reviewer")), None));

        let worker = request(&facts(reported("Code Reviewer")));
        assert_eq!(
            (worker.role, worker.kind),
            (None, Some(kind("code-reviewer")))
        );
    }

    /// The decision is made at the session's start, at the level `shadow`, by the rule that
    /// matches the kind of its reported worker, and names the tier's source alone: the router chose
    /// nothing else of a session that it found.
    #[test]
    fn a_shadow_decision_carries_no_actor_and_only_the_tier_source() {
        let rules = Rules::new(policy(
            &[Tier::Fast, Tier::Standard],
            vec![on_kind("explorers", "explore", Tier::Fast)],
        ));
        let event = decide(&rules, &facts(reported("Explore"))).expect("a decision");
        assert_eq!(event.at, time(30), "the time of the start: {DECIDE}");
        assert_eq!(
            (event.run, event.agent, event.session),
            (run_id(1), agent_id(1), session_id(1))
        );
        assert_eq!(event.decided.level, Level::Shadow);
        let chosen = &event.decided.placement;
        assert_eq!(chosen.tier, Tier::Fast);
        assert_eq!(chosen.model, model_of(Tier::Fast));
        assert_eq!(chosen.harness, harness("cli"));
        assert_eq!(
            (chosen.node, chosen.workspace),
            (node_id(1), workspace_id(1))
        );
        assert_eq!(chosen.account, None);
        assert_eq!(
            chosen.reason.tier,
            TierSource::Rule {
                rule: "explorers".parse().expect("a name"),
                project: None
            }
        );
        assert!(
            chosen.reason.harness.is_none()
                && chosen.reason.account.is_none()
                && chosen.reason.node.is_none()
                && chosen.reason.workspace.is_none()
                && chosen.reason.downgraded_from.is_none(),
            "no source but the tier's: {DECIDE}"
        );

        let fields = event.clone().fields(event_id(1), node_id(2));
        assert_eq!((fields.actor.as_ref(), fields.turn), (None, None));
        assert_eq!(fields.source, Source::Hive);
        assert_eq!(fields.node, node_id(2), "the node where Hive decided");
        assert_eq!(fields.at, time(30));
        assert_eq!(fields.data, Data::PlacementDecided(event.decided.clone()));
        Event::new(fields).expect("a shadow decision keeps every rule of its kind");
    }

    /// A rule on a role of Hive decides a session of an agent in that role, and a session that no
    /// rule matches takes the default.
    #[test]
    fn a_role_rule_decides_a_role_and_no_rule_gives_the_default() {
        let rules = Rules::new(policy(
            &[Tier::Deep, Tier::Standard],
            vec![on_role("reviewers", 1, "reviewer", Tier::Deep)],
        ));
        let reviewer = facts(Some(AgentRole::Role {
            role: role("reviewer"),
        }));
        let event = decide(&rules, &reviewer).expect("a decision");
        assert_eq!(event.decided.placement.tier, Tier::Deep);
        assert_eq!(
            event.decided.placement.reason.tier,
            TierSource::Rule {
                rule: "reviewers".parse().expect("a name"),
                project: Some(project_id(1))
            }
        );
        let by_hand = decide(&rules, &facts(None)).expect("a decision");
        assert_eq!(by_hand.decided.placement.tier, Tier::Standard);
        assert_eq!(
            by_hand.decided.placement.reason.tier,
            TierSource::Default {}
        );
    }
}
