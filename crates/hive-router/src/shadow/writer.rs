//! Which sessions, and which workers hosted in them, wait for a shadow decision, and the events
//! that decide them.
//!
//! The daemon calls [`Shadow::decide`] in a job of the writer of its store, with the ledger caught
//! up on what the jobs before it wrote, and writes what it gives in that job: so the next job sees
//! the decisions and decides nothing again. At its own start the daemon calls it once over the whole log, which decides the sessions
//! that ran while no router was there. A session whose decision the router refuses (no dial of the
//! tier on its harness) is kept in memory and tried again only after a restart or a new policy,
//! and the report counts it with the sessions that have no decision. A session that has no policy,
//! as one of a project that the tree of the registry does not hold, is kept in memory too, so that
//! no job makes its policy again, and it is asked again only after the files change, when the
//! daemon calls [`Shadow::forget`] on a new snapshot (D16 of B19). It counts as undecided.
//!
//! So is a session whose launch would wait under `enforce`, as where a router file in reach never loaded
//! ([`crate::rules::ways::Why`]). The writer keeps why ([`Shadow::waiting`]), and records no decision that
//! `enforce` would not have made.
//!
//! A worker that a harness started inside a session is decided as a session is, once, when its
//! start is taken, and the writer keeps it in memory in the same ways, under its session and its
//! agent ([`Subject`]).
//!
//! **What a decision costs.** Each call asks only the subjects that came to wait since the call
//! before ([`Ledger::take_fresh`]), and after [`Shadow::forget`] those that it refused or found no
//! policy for, and those whose launch would wait. So a job of the daemon that starts one session asks
//! one, however many sessions the log holds that wait from before, and a refusal of a subject that
//! the ledger decided since is forgotten as the ledger gives that decision.
//!
//! **A decision that is not written.** No take of the ledger gives a subject twice, so a caller
//! that gets a decision and does not write it, as where its write fails, gives it back
//! ([`Shadow::unwritten`]): the next call asks that subject again, where the ledger holds no
//! decision of it by then. A forget does not ask it again, since a decision that is written and not
//! yet taken by the ledger would then be made twice.

use std::collections::{BTreeMap, BTreeSet};

use super::decide::{Facts, ShadowEvent, decide};
use super::ledger::{Ledger, Subject};
use crate::contract::{NoPlacement, Policy, Router};
use crate::rules::Rules;
use crate::rules::ways::{Answer, Why};

/// What the routes give a subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfRoutes {
    /// The policy by which it is decided.
    By(Policy),
    /// Nobody read any files, as in a daemon without a registry.
    NoRoutes,
    /// Its launch would wait.
    Waits(Why),
}

impl From<Option<Policy>> for OfRoutes {
    fn from(policy: Option<Policy>) -> Self {
        policy.map_or(Self::NoRoutes, Self::By)
    }
}

impl From<Answer<'_>> for OfRoutes {
    fn from(answer: Answer<'_>) -> Self {
        match answer {
            Answer::By { policy, .. } => Self::By(policy),
            Answer::Waits(why) => Self::Waits(why),
        }
    }
}

/// The writer's memory: the subjects the router refused, and why, those whose launch would wait, and
/// why, and those that have no policy, each a session or a worker hosted in one, and those to ask again
/// since the writer last forgot.
#[derive(Clone, Debug, Default)]
pub struct Shadow {
    refused: BTreeMap<Subject, NoPlacement>,
    waiting: BTreeMap<Subject, Why>,
    unplaced: BTreeSet<Subject>,
    again: BTreeSet<Subject>,
}

impl Shadow {
    /// A writer that has refused nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// The events that decide each subject of the ledger that came to wait since the call before,
    /// or that the writer refused or found no policy for before it last forgot, and that the
    /// router does not refuse, sessions and workers hosted in them alike, in the order of their
    /// session ids and then of their agents (the module doc, What a decision costs). `policy_of`
    /// gives what the routes give a session's facts: the policy, the one that the registry snapshot of
    /// its run gives its project from the checkout of its workspace as its own (D15 of B19), or that
    /// there is none, or why its launch would wait, and then the session waits. A refused session is
    /// not asked again, nor a session without a policy or one that waits, and a refusal of a session
    /// that the ledger now holds a decision of, such as one that another writer wrote, is forgotten,
    /// as is that it had no policy or waited. A caller that does not write what it gets gives it back to [`Shadow::unwritten`], or no call
    /// asks those subjects again until the ledger is built again (the module doc, A decision that
    /// is not written).
    pub fn decide<G: Into<OfRoutes>>(
        &mut self,
        ledger: &mut Ledger,
        policy_of: &mut dyn FnMut(&Facts) -> G,
    ) -> Vec<ShadowEvent> {
        let fresh = ledger.take_fresh();
        if fresh.first {
            let waits = |subject: &Subject| ledger.decided(*subject).is_none();
            self.refused.retain(|subject, _| waits(subject));
            self.waiting.retain(|subject, _| waits(subject));
            self.unplaced.retain(waits);
            self.again.retain(waits);
        }
        for subject in &fresh.decided {
            self.refused.remove(subject);
            self.waiting.remove(subject);
            self.unplaced.remove(subject);
            self.again.remove(subject);
        }
        let mut asked: BTreeMap<Subject, Facts> = fresh
            .pending
            .into_iter()
            .map(|facts| ((facts.session, facts.agent), facts))
            .collect();
        for subject in core::mem::take(&mut self.again) {
            if ledger.decided(subject).is_none()
                && let Some(facts) = ledger.subject_facts(subject)
            {
                asked.entry(subject).or_insert(facts);
            }
        }
        let mut decided = Vec::new();
        for (subject, facts) in asked {
            if self.refused.contains_key(&subject)
                || self.waiting.contains_key(&subject)
                || self.unplaced.contains(&subject)
            {
                continue;
            }
            let policy = match policy_of(&facts).into() {
                OfRoutes::By(policy) => policy,
                OfRoutes::NoRoutes => {
                    self.unplaced.insert(subject);
                    continue;
                }
                OfRoutes::Waits(why) => {
                    self.waiting.insert(subject, why);
                    continue;
                }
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

    /// Forgets every refusal, every session that waits and every session without a policy, as when the
    /// files of the registry change: a new snapshot may give a session a policy, or one that decides it.
    /// The next call asks each of them again.
    pub fn forget(&mut self) {
        self.again
            .extend(core::mem::take(&mut self.refused).into_keys());
        self.again
            .extend(core::mem::take(&mut self.waiting).into_keys());
        self.again.append(&mut self.unplaced);
    }

    /// Gives back the decisions `events`, which [`Shadow::decide`] gave and the caller did not
    /// write: the next call asks each of their subjects again, where the ledger holds no decision
    /// of it by then (the module doc, A decision that is not written).
    pub fn unwritten(&mut self, events: &[ShadowEvent]) {
        self.again
            .extend(events.iter().map(|event| (event.session, event.agent)));
    }

    /// The subjects refused, and why: each a session with its own agent, or a worker hosted in a
    /// session with that session.
    pub fn refused(&self) -> &BTreeMap<Subject, NoPlacement> {
        &self.refused
    }

    /// The subjects whose launch would wait, and why, as [`Self::refused`] gives those refused.
    pub fn waiting(&self) -> &BTreeMap<Subject, Why> {
        &self.waiting
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::placement::Level;
    use hive_core::placement::{Tier, TierSource};

    use hive_store::contract::{Store as _, Writer as _, catch_up};

    use super::{Ledger, OfRoutes, Shadow, Why};
    use crate::contract::{NoPlacement, Policy};
    use crate::shadow::decide::Facts;
    use crate::shadow::world::{
        agent_id, agent_started, decided, event_id, ledger_of, on_kind, policy, run_started,
        session_id, session_resumed, session_started, store_of, time, worker_of, worker_started,
        written,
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
        let events = shadow.decide(&mut ledger_of(&log), &mut |_| Some(standing()));
        assert_eq!(
            events.len(),
            1,
            "one decision for the one session: {WRITER}"
        );
        let event = events.into_iter().next().expect("one event");
        assert_eq!((event.session, event.at), (session_id(1), time(10)));
        assert_eq!(event.decided.level, Level::Shadow);
        log.push(written(event, 20));

        let mut ledger = ledger_of(&log);
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(20))
        );
        assert_eq!(
            shadow.decide(&mut ledger, &mut |_| Some(standing())),
            [],
            "a decided session is not decided again: {WRITER}"
        );
        assert_eq!(ledger.twice(), 0);
    }

    /// A session that the router refuses gets no event: the refusal is kept and the session is
    /// not asked again, until the refusals are forgotten, as on a new policy.
    #[test]
    fn a_session_the_router_refuses_gets_no_event() {
        let mut ledger = ledger_of(&started());
        let mut shadow = Shadow::new();
        let mut asked = 0;
        let mut refusing = |_: &Facts| {
            asked += 1;
            Some(no_dial())
        };
        assert_eq!(shadow.decide(&mut ledger, &mut refusing), []);
        assert_eq!(shadow.decide(&mut ledger, &mut refusing), []);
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
        let events = shadow.decide(&mut ledger, &mut |_| Some(standing()));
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
            shadow.decide(&mut ledger_of(&log), &mut |_| Some(no_dial())),
            []
        );
        assert_eq!(shadow.refused().len(), 1);
        log.push(decided(20, 11, (1, 1, 1), Level::Shadow, Tier::Fast));
        assert_eq!(
            shadow.decide(&mut ledger_of(&log), &mut |_| Some(no_dial())),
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
        let mut ledger = ledger_of(&started());
        let mut shadow = Shadow::new();
        let mut asked = 0;
        let mut none = |_: &Facts| {
            asked += 1;
            None::<Policy>
        };
        for _ in 0..3 {
            assert_eq!(shadow.decide(&mut ledger, &mut none), []);
        }
        assert_eq!(
            asked, 1,
            "a session without a policy is asked once: {WRITER}"
        );
        assert_eq!(shadow.refused().len(), 0, "{WRITER}");
        shadow.forget();
        assert_eq!(
            shadow.decide(&mut ledger, &mut |_| Some(standing())).len(),
            1,
            "the files changed, and a policy decides it: {WRITER}"
        );
    }

    /// A session whose launch would wait is recorded so, with why, and is no refusal and no decision. It
    /// is asked once, and again after the files change. One that the log has since decided is forgotten.
    #[test]
    fn a_session_whose_launch_would_wait_is_kept_with_the_reason_until_the_files_change() {
        let mut log = started();
        let mut ledger = ledger_of(&log);
        let mut shadow = Shadow::new();
        let why = Why::NeverLoaded {
            file: "/w/shop/.hive/router.toml".to_owned(),
        };
        let mut asked = 0;
        let mut waits = |_: &Facts| {
            asked += 1;
            OfRoutes::Waits(why.clone())
        };
        for _ in 0..3 {
            assert_eq!(shadow.decide(&mut ledger, &mut waits), []);
        }
        // Nor does a ledger that is built again, which gives every subject anew.
        assert_eq!(shadow.decide(&mut ledger_of(&log), &mut waits), []);
        assert_eq!(asked, 1, "it is asked once: {WRITER}");
        let subject = (session_id(1), agent_id(1));
        assert_eq!(shadow.waiting().get(&subject), Some(&why), "{WRITER}");
        assert_eq!(shadow.refused().len(), 0, "{WRITER}");

        let mut other = shadow.clone();
        shadow.forget();
        assert_eq!(shadow.waiting().len(), 0, "{WRITER}");
        let events = shadow.decide(&mut ledger, &mut |_| Some(standing()));
        assert_eq!(events.len(), 1, "the files changed: {WRITER}");

        log.push(decided(20, 11, (1, 1, 1), Level::Shadow, Tier::Fast));
        let events = other.decide(&mut ledger_of(&log), &mut |_| Some(standing()));
        assert_eq!(events, [], "{WRITER}");
        assert_eq!(other.waiting().len(), 0, "{WRITER}");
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
        let events = shadow.decide(&mut ledger_of(&log), &mut |_| Some(explorers.clone()));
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
        let mut ledger = ledger_of(&log);
        assert_eq!(
            shadow.decide(&mut ledger, &mut |_| Some(explorers.clone())),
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
            Shadow::new().decide(&mut ledger_of(&log), &mut |_| Some(explorers.clone())),
            [],
            "no session hosts the worker yet: {WRITER}"
        );
        log.push(session_started(3, 10, (1, 1, 1), "cli", 1));
        let subjects: Vec<_> = Shadow::new()
            .decide(&mut ledger_of(&log), &mut |_| Some(explorers.clone()))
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
        let first = shadow.decide(&mut ledger_of(&log), &mut |_| Some(standing()));
        log.extend(first.into_iter().map(|event| written(event, 20)));

        log.push(session_started(21, 40, (1, 1, 1), "cli", 1));
        log.push(session_resumed(22, 40, (1, 1, 1)));
        assert_eq!(
            shadow.decide(&mut ledger_of(&log), &mut |_| Some(standing())),
            [],
            "a resume in place gets no decision: {WRITER}"
        );

        log.push(session_started(23, 50, (1, 1, 2), "cli", 1));
        let rotated = shadow.decide(&mut ledger_of(&log), &mut |_| Some(standing()));
        assert_eq!(
            rotated
                .iter()
                .map(|event| (event.session, event.at))
                .collect::<Vec<_>>(),
            [(session_id(2), time(50))],
            "the next session of a rotation is decided at its own start: {WRITER}"
        );
    }

    /// A decision asks only the subjects that came to wait since the one before (the module doc,
    /// What a decision costs): with 8 or 200 sessions refused from before, a session more is asked
    /// alone and decided, a second call before its decision is written asks nothing and decides
    /// nothing again, and once the writer forgets, the refused sessions alone are asked again.
    #[test]
    fn a_decision_asks_only_the_subjects_that_came_to_wait_since_the_one_before() {
        for before in [8_u8, 200] {
            let mut log = vec![run_started(1, 0, 1, 1), agent_started(2, 0, 1, 1, None)];
            log.extend((1..=before).map(|session| {
                session_started(session.saturating_add(2), 10, (1, 1, session), "cli", 1)
            }));
            let mut store = store_of(&log);
            let mut ledger = Ledger::new();
            let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
            let mut shadow = Shadow::new();
            let mut asked = Vec::new();
            assert_eq!(
                shadow.decide(&mut ledger, &mut |facts: &Facts| {
                    asked.push(facts.session);
                    Some(no_dial())
                }),
                []
            );
            assert_eq!(asked.len(), usize::from(before));
            assert_eq!(shadow.refused().len(), usize::from(before));

            let next = before.saturating_add(1);
            store
                .append(vec![session_started(
                    next.saturating_add(2),
                    20,
                    (1, 1, next),
                    "cli",
                    1,
                )])
                .expect("the store appends");
            catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
            let mut asked = Vec::new();
            let mut standing_asked = |facts: &Facts| {
                asked.push(facts.session);
                Some(standing())
            };
            let events = shadow.decide(&mut ledger, &mut standing_asked);
            assert_eq!(
                events.iter().map(|event| event.session).collect::<Vec<_>>(),
                [session_id(next)],
                "{WRITER}"
            );
            assert_eq!(
                shadow.decide(&mut ledger, &mut standing_asked),
                [],
                "a subject is asked once: {WRITER}"
            );
            assert_eq!(
                asked,
                [session_id(next)],
                "a session more is asked alone, with {before} refused from before: {WRITER}"
            );

            shadow.forget();
            assert_eq!(
                shadow.decide(&mut ledger, &mut |_| Some(standing())).len(),
                usize::from(before),
                "once the writer forgets, the refused sessions are asked again: {WRITER}"
            );
            assert_eq!(shadow.refused().len(), 0, "{WRITER}");
        }
    }

    /// A refusal is forgotten once the ledger, kept across the calls as the daemon keeps it, gives
    /// the subject as decided, as where another writer decided it.
    #[test]
    fn a_refusal_is_forgotten_once_the_ledger_kept_across_the_calls_gives_the_subject_decided() {
        let mut store = store_of(&started());
        let mut ledger = Ledger::new();
        let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
        let mut shadow = Shadow::new();
        assert_eq!(shadow.decide(&mut ledger, &mut |_| Some(no_dial())), []);
        assert_eq!(shadow.refused().len(), 1);
        store
            .append(vec![decided(20, 11, (1, 1, 1), Level::Shadow, Tier::Fast)])
            .expect("the store appends");
        catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(shadow.decide(&mut ledger, &mut |_| Some(no_dial())), []);
        assert_eq!(shadow.refused().len(), 0, "{WRITER}");
    }

    /// A decision that the caller does not write is asked again once it is given back, and
    /// neither before nor after a forget alone; a decision given back whose subject the ledger
    /// has decided since is not asked again (the module doc, A decision that is not written).
    #[test]
    fn a_decision_that_is_not_written_is_asked_again_once_it_is_given_back() {
        let mut store = store_of(&started());
        let mut ledger = Ledger::new();
        let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
        let mut shadow = Shadow::new();
        let lost = shadow.decide(&mut ledger, &mut |_| Some(standing()));
        assert_eq!(lost.len(), 1);
        shadow.forget();
        assert_eq!(
            shadow.decide(&mut ledger, &mut |_| Some(standing())),
            [],
            "no take gives it twice, nor does a forget: {WRITER}"
        );
        shadow.unwritten(&lost);
        let again = shadow.decide(&mut ledger, &mut |_| Some(standing()));
        assert_eq!(
            again
                .iter()
                .map(|event| (event.session, event.agent))
                .collect::<Vec<_>>(),
            [(session_id(1), agent_id(1))],
            "{WRITER}"
        );
        shadow.unwritten(&again);
        let kept = again.into_iter().next().expect("a decision");
        store
            .append(vec![written(kept, 20)])
            .expect("the store appends");
        catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(
            shadow.decide(&mut ledger, &mut |_| Some(standing())),
            [],
            "the ledger holds its decision now: {WRITER}"
        );
    }
}
