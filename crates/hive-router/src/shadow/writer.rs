//! Which sessions, and which workers hosted in them, wait for a shadow decision, and the events
//! that decide them.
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
//!
//! A worker that a harness started inside a session is decided as a session is, once, when its
//! start is taken, and the writer keeps it in memory in the same ways, under its session and its
//! agent ([`Subject`]).

use std::collections::{BTreeMap, BTreeSet};

use super::decide::{Facts, ShadowEvent, decide};
use super::ledger::{Ledger, Subject};
use crate::contract::{NoPlacement, Policy, Router};
use crate::rules::Rules;

/// The writer's memory: the subjects the router refused, and why, and the subjects that have no
/// policy, each a session or a worker hosted in one.
#[derive(Clone, Debug, Default)]
pub struct Shadow {
    refused: BTreeMap<Subject, NoPlacement>,
    unplaced: BTreeSet<Subject>,
}

impl Shadow {
    /// A writer that has refused nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The events that decide every pending subject of the ledger that the router does not refuse,
    /// sessions and workers hosted in them alike, in the order of their session ids and then of
    /// their agents. `policy_of` gives the policy of a session's facts, the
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
            .retain(|subject, _| ledger.decided(*subject).is_none());
        self.unplaced
            .retain(|subject| ledger.decided(*subject).is_none());
        let mut decided = Vec::new();
        for facts in ledger.pending() {
            let subject = (facts.session, facts.agent);
            if self.refused.contains_key(&subject) || self.unplaced.contains(&subject) {
                continue;
            }
            let Some(policy) = policy_of(&facts) else {
                self.unplaced.insert(subject);
                continue;
            };
            match decide(&Rules::new(policy), &facts) {
                Ok(event) => decided.push(event),
                Err(refused) => {
                    self.refused.insert(subject, refused);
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

    /// The subjects refused, and why: each a session with its own agent, or a worker hosted in a
    /// session with that session.
    pub fn refused(&self) -> &BTreeMap<Subject, NoPlacement> {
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
            shadow.refused().get(&(session_id(1), agent_id(1))),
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
    /// Claude Code are, has no session of its own and is decided once all the same, at its own
    /// start, from the name that the harness reported for it (`docs/concepts/router.md`, "Shadow
    /// mode"): the host is decided by its own facts, and the worker by the kind of its name, each
    /// under its own agent in the session of the host.
    #[test]
    fn a_worker_hosted_in_a_session_is_decided_once_at_its_start_from_its_reported_name() {
        let mut log = started();
        log.push(worker_started(11, (1, 1, 1), "worker-1", "Explore"));
        let worker = worker_of(1, "worker-1");
        let mut explorers = standing();
        explorers.routes = vec![on_kind("explorers", "explore", Tier::Fast)];
        let mut shadow = Shadow::new();
        let events = shadow.decide(&ledger_of(&log), &mut |_| Some(explorers.clone()));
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
            [
                (
                    session_id(1),
                    agent_id(1),
                    Tier::Standard,
                    TierSource::Default {}
                ),
                (
                    session_id(1),
                    worker,
                    Tier::Fast,
                    TierSource::Rule {
                        rule: "explorers".parse().expect("a name of a rule"),
                        project: None,
                    }
                ),
            ],
            "one decision of the host by the default, and one of the worker by its kind: {WRITER}"
        );
        assert_eq!(
            events.iter().map(|event| event.at).collect::<Vec<_>>(),
            [time(10), time(11)],
            "each at its own start: {WRITER}"
        );
        log.extend(
            events
                .into_iter()
                .zip([20, 21])
                .map(|(event, id)| written(event, id)),
        );
        let ledger = ledger_of(&log);
        assert_eq!(
            shadow.decide(&ledger, &mut |_| Some(explorers.clone())),
            [],
            "the worker is decided once: {WRITER}"
        );
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(20)),
            "the session's own decision is the host's: {WRITER}"
        );
        assert_eq!(
            ledger
                .workers(session_id(1))
                .iter()
                .map(|(agent, id, _)| (*agent, *id))
                .collect::<Vec<_>>(),
            [(worker, event_id(21))],
            "the worker's decision stands beside it: {WRITER}"
        );
        assert_eq!(ledger.twice(), 0, "no subject is decided twice: {WRITER}");
    }

    /// A worker waits for the start of the session that hosts it, as a session waits for its
    /// agent, and a worker whose start reports no name is decided by the default.
    #[test]
    fn a_worker_waits_for_the_session_that_hosts_it() {
        let mut log = vec![
            run_started(1, 0, 1, 1),
            agent_started(2, 0, 1, 1, None),
            worker_started(11, (1, 1, 1), "worker-1", "Explore"),
        ];
        let mut explorers = standing();
        explorers.routes = vec![on_kind("explorers", "explore", Tier::Fast)];
        assert_eq!(
            Shadow::new().decide(&ledger_of(&log), &mut |_| Some(explorers.clone())),
            [],
            "no session hosts the worker yet: {WRITER}"
        );
        log.push(session_started(3, 10, (1, 1, 1), "cli", 1));
        let subjects: Vec<_> = Shadow::new()
            .decide(&ledger_of(&log), &mut |_| Some(explorers.clone()))
            .into_iter()
            .map(|event| (event.session, event.agent, event.decided.placement.tier))
            .collect();
        assert_eq!(
            subjects,
            [
                (session_id(1), agent_id(1), Tier::Standard),
                (session_id(1), worker_of(1, "worker-1"), Tier::Fast),
            ],
            "once the host started, both are decided: {WRITER}"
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
