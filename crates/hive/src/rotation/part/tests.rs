use core::num::NonZeroU32;
use std::sync::Mutex;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::Receiver as Answers;
use std::time::Duration;

use hive_adapter::Observed;
use hive_claude::launch::rest::Busy;
use hive_orch::rotation::await_handoff::For;
use hive_orch::rotation::decide::LARGE;
use serde_json::json;

use super::super::carry::tests::{Rig, answer, plan};
use super::super::shown::tests::{Log, One};
use super::*;
use crate::daemon::hub::NotWritten;
use crate::daemon::served::{Decided, Flight, Handing, Job, PartJob, Sees};

/// How long the test waits for the thread between two steps of the clock, and the steps that it takes at the most.
const STEP: Duration = Duration::from_millis(20);
const STEPS: u32 = 400;

/// How long a stop waits for the thread, which ends at once in these tests.
const GRACE: Duration = Duration::from_secs(60);

/// The writer of a part over the store of a rig, which says each job that it decided, and how many events it does
/// not know.
pub struct Over(Rig, Mutex<Sender<()>>, Option<One>, AtomicU32);

impl Over {
    pub fn rig(&self) -> &Rig {
        &self.0
    }
}

impl Write for Over {
    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }

    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        Err(NotWritten::Lost)
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn shows(&self, look: &mut Sees<'_>) {
        // A look runs again where the store moved on beside it, so each one here runs twice.
        for _ in 0..2 {
            if let Some(one) = &self.2 {
                let log = Log::at_rest(one);
                look(one, &log.facts(), log.inbox());
            }
        }
    }

    fn unknown_events(&self) -> Option<NonZeroU32> {
        NonZeroU32::new(self.3.load(Ordering::SeqCst))
    }

    fn decide(&self, job: Job) -> Result<Decided, NotWritten> {
        let decided = self.0.decides(job);
        let _ = self.1.lock().expect("one thread at a time").send(());
        decided
    }
}

pub fn over(rig: Rig, shows: Option<One>) -> (Arc<Over>, Answers<()>) {
    let (decided, decides) = channel();
    let over = Over(rig, Mutex::new(decided), shows, AtomicU32::new(0));
    (Arc::new(over), decides)
}

/// The thread sleeps until a session is asked for its handoff, and carries the work on once the answer is
/// there. A second daemon takes up what the first one left.
#[test]
fn the_thread_carries_on_what_waits_and_what_a_daemon_before_it_left() {
    for asked_before in [false, true] {
        let (over, decides) = over(Rig::new("rotation-part"), Some(full()));
        let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
        let answers = |rig: &Rig| {
            rig.transcript.says("agent", &answer(&[]));
            // What has the time of the question itself may have come before it.
            rig.finishes(1);
        };
        if asked_before {
            over.0.asks(&over.0.starts(), For::Policy);
            answers(&over.0);
        }
        let carrying = Arc::new(over.0.starts());
        let mut part = Rotations::start(Arc::clone(&carrying), Settings::default(), &writer, GRACE)
            .expect("a thread");
        if !asked_before {
            over.0.asks(&carrying, For::Policy);
            answers(&over.0);
        }
        // The thread waits by the clock of the daemon, which the test moves.
        let mut steps = 0;
        while decides.recv_timeout(STEP).is_err() {
            steps += 1;
            assert!(steps < STEPS, "the work does not go on");
            over.0.passes(3_000);
        }
        part.stop();
        assert_eq!(over.0.rotated().len(), 1);
        assert!(!carrying.waits(plan().session));
    }
}

/// The session of the rig, as a daemon shows it whose context takes 61 % of its window and is cold.
fn full() -> One {
    let mut one = One::new();
    one.session["session"]["id"] = json!(plan().session);
    one.session["context"]["tokens"] = json!(LARGE);
    one.session["cache"]["warm"] = json!(false);
    one
}

/// Policy looks at the sessions that the daemon holds, at its start and again and again, and rotates one that
/// is due. While it is off it looks at none, and a session that the person started by hand it leaves alone.
#[test]
fn the_thread_rotates_by_policy_what_is_due() {
    let on = Settings {
        on: true,
        ..Settings::default()
    };
    for (settings, launched, due) in [
        (on, true, true),
        (on, false, false),
        (Settings::default(), true, false),
    ] {
        let rig = Rig::new("rotation-part-policy");
        rig.sessions.holds.store(true, Ordering::SeqCst);
        if launched {
            rig.launches();
        }
        let (over, decides) = over(rig, Some(full()));
        let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
        let carrying = Arc::new(over.0.starts());
        let mut part = Rotations::start(carrying, settings, &writer, GRACE).expect("a thread");
        let mut rotates = false;
        for _ in 0..if due { STEPS } else { 20 } {
            rotates = decides.recv_timeout(STEP).is_ok();
            if rotates {
                break;
            }
            over.0.passes(POLICY_AGAIN_MS);
        }
        part.stop();
        assert_eq!(rotates, due, "launched by Hive: {launched}, {settings:?}");
        // It rests, so it ends and nothing starts until somebody speaks to the agent.
        let went = (over.0.rotated().len(), over.0.rested());
        assert_eq!(went, (0, usize::from(due)));
    }
}

/// While the log holds events that are not known, policy neither ends a session nor starts one, and says so once.
/// What is due rotates once they are known.
#[test]
fn policy_waits_while_events_are_not_known() {
    let on = Settings {
        on: true,
        ..Settings::default()
    };
    let rig = Rig::new("rotation-part-unknown");
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig.launches();
    let (over, decides) = over(rig, Some(full()));
    over.3.store(2, Ordering::SeqCst);
    let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
    let carrying = Arc::new(over.0.starts());
    let mut part = Rotations::start(carrying, on, &writer, GRACE).expect("a thread");
    for _ in 0..20 {
        assert!(decides.recv_timeout(STEP).is_err());
        over.0.passes(POLICY_AGAIN_MS);
    }
    let said = over.0.said();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("2 events"), "{said:?}");
    over.3.store(0, Ordering::SeqCst);
    let rotates = (0..STEPS).any(|_| {
        over.0.passes(POLICY_AGAIN_MS);
        decides.recv_timeout(STEP).is_ok()
    });
    part.stop();
    assert!(rotates);
}

/// The same of a handoff that policy waits for: it is kept once it is there, and the session goes on.
#[test]
fn what_policy_waits_for_ends_no_session_while_events_are_not_known() {
    for (unknown, ends) in [(0, 1), (2, 0)] {
        let (over, decides) = over(Rig::new("rotation-part-waits"), Some(full()));
        over.0.asks(&over.0.starts(), For::Policy);
        over.0.transcript.says("agent", &answer(&[]));
        over.0.finishes(1);
        over.3.store(unknown, Ordering::SeqCst);
        let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
        let carrying = Arc::new(over.0.starts());
        let mut part =
            Rotations::start(carrying, Settings::default(), &writer, GRACE).expect("a thread");
        let is_decided = (0..STEPS).any(|_| {
            over.0.passes(3_000);
            decides.recv_timeout(STEP).is_ok()
        });
        part.stop();
        assert!(is_decided, "the handoff is kept");
        let ended = over.0.rotated().len() + over.0.rested();
        assert_eq!(ended, ends, "{unknown}");
    }
}

/// While steer is off the inbox takes nothing, so the words of a rotation that was let go are told once it is on. The thread
/// looks for that though no session is waited for and policy is off.
#[test]
fn the_thread_gives_the_words_back_once_somebody_takes_them() {
    let (over, decides) = over(Rig::new("rotation-part-owes"), Some(full()));
    over.0.takes(false);
    over.0.asks(&over.0.starts(), For::Person);
    over.0.prompts(5, "Count them.");
    let writer: Arc<dyn Write> = Arc::clone(&over) as Arc<dyn Write>;
    let carrying = Arc::new(over.0.starts());
    let mut part = Rotations::start(Arc::clone(&carrying), Settings::default(), &writer, GRACE)
        .expect("a thread");
    let steps = |is: &dyn Fn() -> bool| {
        (0..STEPS).any(|_| {
            over.0.passes(POLICY_AGAIN_MS);
            // The thread has a while, whatever it decides in it.
            while decides.recv_timeout(STEP).is_ok() {}
            is()
        })
    };
    assert!(steps(&|| carrying.owes() && !carrying.waits(plan().session)));
    assert!(over.0.given_back().is_empty());
    over.0.takes(true);
    assert!(steps(&|| !carrying.owes()));
    part.stop();
    let back = over.0.given_back();
    assert!(
        matches!(&back[..], [(_, words)] if *words == plan().words),
        "{back:?}"
    );
}

/// A session is shown once, however often the look runs.
#[test]
fn a_look_that_runs_again_shows_each_session_once() {
    let (over, _decides) = over(Rig::new("rotation-part-shows"), Some(full()));
    let session = plan().session;
    let shown = shown::each(over.as_ref(), &[session], &actor(), LARGE);
    assert_eq!(shown.len(), 1);
    assert!(shown::inside(over.as_ref(), session).is_some());
}

/// What holds a session back that is due is said once, however often policy looks, and again where it is
/// something else. It is said from the second look on that finds it: what is over by then was no reason.
#[test]
fn what_holds_a_session_back_is_said_once() {
    let on = Settings {
        on: true,
        ..Settings::default()
    };
    let rig = Rig::new("rotation-part-held");
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig.launches();
    let (over, _decides) = over(rig, Some(full()));
    let carrying = over.0.starts();
    let mut held_off = HeldOff::new();
    let (hook, task) = (Busy::Hook("Stop".to_owned()), Busy::Background(1));
    // More looks than a session is left alone for once it was said.
    let round = HELD_OFF_MS / POLICY_AGAIN_MS + 1;
    for (busy, looks, said) in [
        (&hook, 1, 0),
        (&task, 1, 0),
        (&hook, 1, 0),
        (&hook, 1, 1),
        (&hook, 2 * round, 1),
        (&task, 2 * round, 2),
    ] {
        over.0.says(Some(busy.clone()));
        for _ in 0..looks {
            by_policy(&carrying, &on, over.as_ref(), &mut held_off);
            over.0.passes(POLICY_AGAIN_MS);
        }
        assert_eq!(over.0.said().len(), said, "{busy:?}, {looks}");
    }
    let said = over.0.said();
    assert!(said[0].contains(&hook.to_string()) && said[1].contains(&task.to_string()));
    assert_eq!((over.0.rotated().len(), over.0.rested()), (0, 0));
    // It rotates once nothing holds it and it was left alone for its while.
    over.0.says(None);
    for looked in 0..=round {
        assert_eq!(over.0.rested(), 0, "{looked}");
        by_policy(&carrying, &on, over.as_ref(), &mut held_off);
        over.0.passes(POLICY_AGAIN_MS);
        if over.0.rested() == 1 {
            assert!(looked > 1, "it was left alone");
            return;
        }
    }
    panic!("it rotates");
}
