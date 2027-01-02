use std::sync::atomic::Ordering;

use hive_core::actor::Actor;
use hive_orch::rotation::decide::LARGE;
use serde_json::json;

use super::super::carry::tests::{Rig, plan};
use super::super::part::tests::over;
use super::super::shown::tests::One;
use super::*;
use crate::scheduler::NotJoined;

/// The seams of the others: one proposes, and the rest has not joined.
struct Others;

impl Seams for Others {
    fn limits(&self) -> Answer {
        NotJoined.limits()
    }

    fn keep_warm(&self, session: SessionId) -> Answer {
        NotJoined.keep_warm(session)
    }

    fn handoff(&self, _session: SessionId) -> Answer {
        panic!("a handoff is asked of the one that joined")
    }

    fn analyse(&self) -> Answer {
        NotJoined.analyse()
    }

    fn roll_up(&self, turns: &[TurnId]) -> Answer {
        NotJoined.roll_up(turns)
    }

    fn propose(&self) -> Answer {
        Answer::Done(2)
    }
}

/// The seams over a session whose cache is warm and whose context holds `tokens`, which Hive launched where
/// `launched`.
fn seams(tokens: u64, launched: bool, asked: impl FnOnce(&dyn Seams, &Rig)) {
    let rig = Rig::new("rotation-scheduled");
    rig.sessions.holds.store(true, Ordering::SeqCst);
    if launched {
        rig.launches();
    }
    let mut one = One::new();
    one.session["session"]["id"] = json!(plan().session);
    one.session["context"]["tokens"] = json!(tokens);
    one.session["cache"]["warm"] = json!(true);
    let (over, _decides) = over(rig, Some(one));
    let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
    let carrying = Arc::new(over.rig().starts());
    let settings = Settings::default();
    let scheduled = Scheduled::new(Arc::new(Others), carrying, settings, &writer);
    asked(&scheduled, over.rig());
}

/// The job works while policy is off, since the person switches it on by itself. The agent is asked once for
/// as long as it has not answered, and the record names the schedule.
#[test]
fn an_idle_session_is_asked_for_its_handoff_by_the_job() {
    seams(LARGE, true, |seams, rig| {
        assert_eq!(seams.handoff(plan().session), Answer::Done(1));
        assert_eq!(seams.handoff(plan().session), Answer::Done(0));
        assert_eq!(rig.sessions.asked.lock().expect("one thread").len(), 1);
        let asks = rig.sessions.asks.lock().expect("one thread");
        assert!(matches!(*asks, Some(Actor::Schedule { .. })));
        assert!(rig.rotated().is_empty());
    });
}

/// A handoff that is worth nothing is not asked for, a session that the person started by hand is left
/// alone, and what no seam does yet is said to be missing.
#[test]
fn the_job_leaves_every_other_session_alone() {
    for (tokens, launched) in [(LARGE - 1, true), (LARGE, false)] {
        seams(tokens, launched, |seams, rig| {
            assert_eq!(seams.handoff(plan().session), Answer::Done(0));
            assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
            assert_eq!(seams.limits(), Answer::NotBuilt);
            assert_eq!(seams.keep_warm(plan().session), Answer::NotBuilt);
            assert_eq!(seams.propose(), Answer::Done(2));
        });
    }
}
