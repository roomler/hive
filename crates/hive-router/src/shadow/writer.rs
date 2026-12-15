//! Which sessions wait for a shadow decision, and the events that decide them.
//!
//! The daemon calls [`Shadow::decide`] in the job that takes events, after the ingest and before
//! the job commits, with the ledger caught up on what the job wrote: so a session's start and its
//! shadow decision are kept together, and the next job sees the decision and decides nothing
//! again. At its own start the daemon calls it once over the whole log, which decides the sessions
//! that ran while no router was there. A session whose decision the router refuses (no dial of the
//! tier on its harness) is kept in memory and tried again only after a restart or a new policy,
//! and the report counts it with the sessions that have no decision. A session that has no policy,
//! as one of a project that the tree of the registry does not hold, is kept in memory too, so that
//! no job makes its policy again, and it is asked again only after the files change, when the
//! daemon calls [`Shadow::forget`] on a new snapshot (D16 of B19). It counts as undecided.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::SessionId;

use super::decide::{Facts, ShadowEvent, decide};
use super::ledger::Ledger;
use crate::contract::{NoPlacement, Policy, Router};
use crate::rules::Rules;

/// The writer's memory: the sessions the router refused, and why, and the sessions that have no
/// policy.
#[derive(Clone, Debug, Default)]
pub struct Shadow {
    refused: BTreeMap<SessionId, NoPlacement>,
    unplaced: BTreeSet<SessionId>,
}

impl Shadow {
    /// A writer that has refused nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The events that decide every pending session of the ledger that the router does not refuse,
    /// in the order of their session ids. `policy_of` gives the policy of a session's facts, the
    /// one that the registry snapshot of its run gives its project from the checkout of its
    /// workspace as its own (D15 of B19), or `None` where there is none, and then the session
    /// waits. A refused session is not asked again, nor a session without a policy, and a refusal
    /// of a session that the ledger now holds a decision of, such as one that another writer
    /// wrote, is forgotten, as is that it had no policy.
    pub fn decide(
        &mut self,
        ledger: &Ledger,
        policy_of: &mut dyn FnMut(&Facts) -> Option<Policy>,
    ) -> Vec<ShadowEvent> {
        self.refused
            .retain(|session, _| ledger.decision(*session).is_none());
        self.unplaced
            .retain(|session| ledger.decision(*session).is_none());
        let mut decided = Vec::new();
        for facts in ledger.pending() {
            if self.refused.contains_key(&facts.session) || self.unplaced.contains(&facts.session) {
                continue;
            }
            let Some(policy) = policy_of(&facts) else {
                self.unplaced.insert(facts.session);
                continue;
            };
            match decide(&Rules::new(policy), &facts) {
                Ok(event) => decided.push(event),
                Err(refused) => {
                    self.refused.insert(facts.session, refused);
                }
            }
        }
        decided
    }

    /// Forgets every refusal and every session without a policy, as when the files of the
    /// registry change: a new snapshot may give a session a policy, or a policy that decides it.
    pub fn forget(&mut self) {
        self.refused.clear();
        self.unplaced.clear();
    }

    /// The sessions refused, and why.
    pub fn refused(&self) -> &BTreeMap<SessionId, NoPlacement> {
        &self.refused
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::placement::Level;
    use hive_core::placement::{Tier, TierSource};

    use super::Shadow;
    use crate::contract::{NoPlacement, Policy};
    use crate::shadow::decide::Facts;
    use crate::shadow::world::{
        agent_id, agent_started, decided, event_id, ledger_of, on_kind, policy, run_started,
        session_id, session_resumed, session_started, time, worker_of, worker_started, written,
    };

    /// Where the rules of the writer are stated.
    const WRITER: &str =
        "the module doc and Shadow::decide of crates/hive-router/src/shadow/writer.rs";

    /// The run 1 and its agent 1, which a person started by hand, and the start of its session 1.
    fn started() -> Vec<String> {
        vec![
            run_started(1, 0, 1, 1),
            agent_started(2, 0, 1, 1, None),
            session_started(3, 10, (1, 1, 1), "cli", 1),
        ]
    }

    /// A policy whose default tier `standard` has a dial on the harness `cli`.
    fn standing() -> Policy {
        policy(&[Tier::Standard, Tier::Fast], Vec::new())
    }

    /// A policy with no dial of its default tier `standard` on the harness `cli`.
    fn no_dial() -> Policy {
        policy(&[Tier::Fast], Vec::new())
    }

    /// A session is decided once, at its start: the writer's event, once in the log, leaves
    /// nothing to decide, and the ledger names it as the session's decision.
    #[test]
    fn an_observed_session_gets_one_shadow_decision_at_its_start() {
        let mut log = started();
        let mut shadow = Shadow::new();
        let events = shadow.decide(&ledger_of(&log), &mut |_| Some(standing()));
        assert_eq!(
            events.len(),
            1,
            "one decision for the one session: {WRITER}"
        );
        let event = events.into_iter().next().expect("one event");
        assert_eq!((event.session, event.at), (session_id(1), time(10)));
        assert_eq!(event.decided.level, Level::Shadow);
        log.push(written(event, 20));

        let ledger = ledger_of(&log);
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(20))
        );
        assert_eq!(
            shadow.decide(&ledger, &mut |_| Some(standing())),
            [],
            "a decided session is not decided again: {WRITER}"
        );
        assert_eq!(ledger.twice(), 0);
    }

    /// A session that the router refuses gets no event: the refusal is kept and the session is
    /// not asked again, until the refusals are forgotten, as on a new policy.
    #[test]
    fn a_session_the_router_refuses_gets_no_event() {
        let ledger = ledger_of(&started());
        let mut shadow = Shadow::new();
        let mut asked = 0;
        let mut refusing = |_: &Facts| {
            asked += 1;
            Some(no_dial())
        };
        assert_eq!(shadow.decide(&ledger, &mut refusing), []);
        assert_eq!(shadow.decide(&ledger, &mut refusing), []);
        assert_eq!(asked, 1, "a refused session is not asked again: {WRITER}");
        assert_eq!(
            shadow.refused().get(&session_id(1)),
            Some(&NoPlacement::NoHarness {
                needs: Vec::new(),
                tier: Tier::Standard
            }),
            "no dial of the tier on the session's harness"
        );

        shadow.forget();
        assert_eq!(shadow.refused().len(), 0);
        let events = shadow.decide(&ledger, &mut |_| Some(standing()));
        assert_eq!(events.len(), 1, "a new policy decides it: {WRITER}");
        assert_eq!(shadow.refused().len(), 0);
    }

    /// A refusal of a session that the log has since decided, as another writer did, is
    /// forgotten.
    #[test]
    fn a_refusal_of_a_session_decided_since_is_forgotten() {
        let mut log = started();
        let mut shadow = Shadow::new();
        assert_eq!(
            shadow.decide(&ledger_of(&log), &mut |_| Some(no_dial())),
            []
        );
        assert_eq!(shadow.refused().len(), 1);
        log.push(decided(20, 11, (1, 1, 1), Level::Shadow, Tier::Fast));
        assert_eq!(
            shadow.decide(&ledger_of(&log), &mut |_| Some(no_dial())),
            []
        );
        assert_eq!(shadow.refused().len(), 0, "{WRITER}");
    }

    /// A session that has no policy, as one of a project that the tree does not hold, waits and
    /// is not refused. The writer keeps that it has none, so that no job asks for its policy
    /// again, and asks once more only after the files change, when the daemon makes it forget
    /// (D16 of B19). A policy then decides it.
    #[test]
    fn a_session_without_a_policy_is_asked_again_only_after_the_files_change() {
        let ledger = ledger_of(&started());
        let mut shadow = Shadow::new();
        let mut asked = 0;
        let mut none = |_: &Facts| {
            asked += 1;
            None
        };
        for _ in 0..3 {
            assert_eq!(shadow.decide(&ledger, &mut none), []);
        }
        assert_eq!(
            asked, 1,
            "a session without a policy is asked once: {WRITER}"
        );
        assert_eq!(shadow.refused().len(), 0, "{WRITER}");
        shadow.forget();
        assert_eq!(
            shadow.decide(&ledger, &mut |_| Some(standing())).len(),
            1,
            "the files changed, and a policy decides it: {WRITER}"
        );
    }

    /// A worker that a harness starts in the session of another agent, as the native workers of
    /// Claude Code are, has no session of its own and gets no decision yet
    /// (`docs/concepts/router.md`, "Shadow mode"): the one decision is its host's, by the host's
    /// own facts, and a rule on the kind of the worker decides nothing.
    #[test]
    fn a_worker_hosted_in_a_session_gets_no_decision_yet() {
        let mut log = started();
        log.push(worker_started(11, (1, 1, 1), "worker-1", "Explore"));
        let ledger = ledger_of(&log);
        assert!(
            ledger.agent(worker_of(1, "worker-1")).is_some(),
            "the ledger holds the worker and its reported role"
        );
        let mut explorers = standing();
        explorers.routes = vec![on_kind("explorers", "explore", Tier::Fast)];
        let events = Shadow::new().decide(&ledger, &mut |_| Some(explorers.clone()));
        let decided: Vec<_> = events
            .iter()
            .map(|event| {
                (
                    event.session,
                    event.agent,
                    event.decided.placement.tier,
                    event.decided.placement.reason.tier.clone(),
                )
            })
            .collect();
        assert_eq!(
            decided,
            [(
                session_id(1),
                agent_id(1),
                Tier::Standard,
                TierSource::Default {}
            )],
            "one decision, of the host by the default: {WRITER}"
        );
    }

    /// The next session of a rotation is a new session with a decision of its own; a resume in
    /// place, the harness's start again and the event of the resume, decides nothing.
    #[test]
    fn a_rotation_is_decided_a_resume_is_not() {
        let mut log = started();
        let mut shadow = Shadow::new();
        let first = shadow.decide(&ledger_of(&log), &mut |_| Some(standing()));
        log.extend(first.into_iter().map(|event| written(event, 20)));

        log.push(session_started(21, 40, (1, 1, 1), "cli", 1));
        log.push(session_resumed(22, 40, (1, 1, 1)));
        assert_eq!(
            shadow.decide(&ledger_of(&log), &mut |_| Some(standing())),
            [],
            "a resume in place gets no decision: {WRITER}"
        );

        log.push(session_started(23, 50, (1, 1, 2), "cli", 1));
        let rotated = shadow.decide(&ledger_of(&log), &mut |_| Some(standing()));
        assert_eq!(
            rotated
                .iter()
                .map(|event| (event.session, event.at))
                .collect::<Vec<_>>(),
            [(session_id(2), time(50))],
            "the next session of a rotation is decided at its own start: {WRITER}"
        );
    }
}
