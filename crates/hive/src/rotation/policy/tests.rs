use std::sync::atomic::Ordering;

use hive_claude::launch::rest::Busy;
use hive_core::account::Share;
use hive_core::actor::Actor;
use hive_core::event::session::CarryHow;
use hive_core::spine::RotationCause;
use hive_orch::rotation::decide::LARGE;
use hive_orch::rotation::policy::Doing;
use hive_orch::rotation::read::Inside;

use super::super::carry::said;
use super::super::carry::tests::{Does, Rig, at, idle, plan, unsaid};
use super::super::plan::Plan;
use super::*;
use crate::daemon::served::Decided;

/// Policy as the person switched it on, with its own bounds.
fn on() -> Settings {
    Settings {
        on: true,
        ..Settings::default()
    }
}

/// A session of Hive whose context takes 60 % of its window.
fn full() -> Shown {
    Shown {
        plan: unsaid(),
        share: Some(Settings::default().context),
        ..idle()
    }
}

/// The session with a cold cache, and a prompt for it that nobody typed.
fn cold() -> Shown {
    Shown {
        plan: Plan {
            actor: by_policy(),
            ..plan()
        },
        warm: false,
        ..idle()
    }
}

/// The same session while it does `doing`.
fn does_now(doing: Doing, shown: Shown) -> Shown {
    Shown {
        inside: Inside {
            doing,
            ..Inside::NOTHING
        },
        ..shown
    }
}

/// A home whose log says that Hive launched the session, which the part holds.
fn of_hive(name: &str) -> Rig {
    let rig = Rig::new(name);
    rig.launches();
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig
}

fn asked(rig: &Rig) -> usize {
    rig.sessions.asked.lock().expect("one thread").len()
}

fn does(rig: &Rig, job: Result<Option<Job>, Answer>) -> bool {
    let job = job.unwrap_or_else(|answer| panic!("policy is refused: {}", said(answer)));
    let Some(job) = job else {
        return false;
    };
    let decided = rig.decides(job).expect("the store takes it");
    assert!(matches!(decided, Decided::Recorded { .. }));
    true
}

#[test]
fn a_full_session_of_hive_is_asked_for_its_handoff_and_rotates() {
    let rig = of_hive("rotation-policy");
    let carrying = rig.starts();
    assert!(does(&rig, carrying.due(&on(), full())));
    assert_eq!(asked(&rig), 1);
    assert!(carrying.waits(full().plan.session));
    // It is not asked a second time while it writes.
    assert!(!does(&rig, carrying.due(&on(), full())));
    assert_eq!(asked(&rig), 1);

    // Where the cache is cold, it is asked for nothing. It rests, so it ends and starts nothing, and the pack
    // is made once somebody speaks to the agent. With work that is open it goes on from a pack at once.
    let rig = of_hive("rotation-policy");
    let cold = Shown {
        warm: false,
        ..full()
    };
    let carrying = rig.starts();
    assert!(does(&rig, carrying.due(&on(), cold.clone())));
    assert_eq!((asked(&rig), rig.rested()), (0, 1));
    assert!(rig.rotated().is_empty());
    let rig = of_hive("rotation-policy");
    rig.transcript.says("person", "Then weigh them.");
    assert!(does(&rig, rig.starts().due(&on(), cold)));
    assert_eq!((asked(&rig), rig.rested()), (0, 0));
    assert!(matches!(
        rig.rotated().as_slice(),
        [(CarryHow::Pack, RotationCause::Context, None, _)]
    ));
}

/// The person's rule: a session that they started by hand is never rotated, packed, ended or sent anything by
/// policy, and neither is one that Hive launched and holds no more. Nothing is due either while policy is
/// off, a turn runs, or nothing is full.
#[test]
fn policy_leaves_every_other_session_alone() {
    let by_hand = Rig::new("rotation-policy");
    by_hand.sessions.holds.store(true, Ordering::SeqCst);
    let taken_up = Rig::new("rotation-policy");
    taken_up.launches();
    for (rig, whose) in [(by_hand, "started by hand"), (taken_up, "held no more")] {
        let carrying = rig.starts();
        assert!(!does(&rig, carrying.due(&on(), full())), "{whose}");
        assert!(!does(&rig, carrying.idle(idle())), "{whose}");
        assert_eq!((asked(&rig), rig.rotated().len()), (0, 0), "{whose}");
    }

    let rig = of_hive("rotation-policy");
    let carrying = rig.starts();
    let working = does_now(Doing::Working, full());
    let waiting = does_now(Doing::Waiting, full());
    let below = Shown {
        share: Some(Share::per_million(590_000).expect("a share")),
        ..idle()
    };
    // A full window that is small by itself starts no rotation, since the next session would fill it alike.
    let small = Shown {
        context: Some(LARGE - 1),
        ..full()
    };
    for (settings, shown) in [
        (Settings::default(), full()),
        (on(), working),
        (on(), waiting),
        (on(), below),
        (on(), small),
    ] {
        assert!(!does(&rig, carrying.due(&settings, shown)));
    }
    assert_eq!((asked(&rig), rig.rotated().len()), (0, 0));
}

/// What goes on in a session keeps it, whoever says so: its harness, the spool, the run tree, the inbox or the log. It is
/// not rotated, asked for nothing, and takes a prompt itself. Where it is due, policy says what holds it.
#[test]
fn what_works_in_a_session_is_not_ended() {
    let inside = |inside: Inside| {
        move |rig: &Rig| *rig.inside.lock().expect("one thread") = Some(inside.clone())
    };
    let hosts = inside(Inside {
        workers: vec![at(0)],
        ..Inside::NOTHING
    });
    let asks = inside(Inside {
        doing: Doing::Waiting,
        ..Inside::NOTHING
    });
    let cases: [(&str, Does<'_>); 6] = [
        ("has a worker that is at work", &hosts),
        ("waits for your answer", &asks),
        ("has one task in its background", &|rig| {
            rig.says(Some(Busy::Background(1)));
        }),
        ("has not taken in yet", &|rig| {
            rig.spooled.store(true, Ordering::SeqCst);
        }),
        ("did not say at the end of its last turn", &|rig| {
            rig.finishes_uncounted(10);
        }),
        ("the log holds no end", &|rig| rig.starts_a_turn(10)),
    ];
    for (says, holds) in cases {
        let rig = of_hive("rotation-works");
        holds(&rig);
        let carrying = rig.starts();
        let answer = carrying.due(&on(), full()).err().expect("policy says why");
        assert_eq!(answer.status, 422, "{says}");
        let words = String::from_utf8(answer.body).expect("words");
        assert!(words.contains(says), "{words}");
        assert!(!does(&rig, carrying.idle(full())), "{says}");
        assert!(!does(&rig, carrying.replays(&on(), cold())), "{says}");
        assert_eq!((asked(&rig), rig.rotated().len()), (0, 0), "{says}");
    }
}

/// The harness is asked before the log is read, so what the session did up to its word is seen, and the run tree and the
/// inbox are asked after that. What comes behind the look is found by the job.
#[test]
fn what_a_session_does_during_the_look_is_seen_or_refuses_the_job() {
    for at_the_tree in [false, true] {
        let rig = of_hive("rotation-order");
        let carrying = rig.starts();
        rig.is_sent_on_at_a_look(10, at_the_tree);
        let due = carrying.due(&on(), full());
        if at_the_tree {
            let job = due.unwrap_or_else(|answer| panic!("refused: {}", answer.status));
            let decided = rig.decides(job.expect("it is due"));
            assert!(matches!(decided, Ok(Decided::Refused(_))));
        } else {
            assert_eq!(due.err().expect("the log says it").status, 422);
        }
        assert_eq!((asked(&rig), rig.rested()), (usize::from(at_the_tree), 0));
        assert!(!carrying.waits(full().plan.session));
    }
}

/// The harness counted nothing, and a program that a command left behind still runs, or nobody can say whether one
/// does: policy ends the session neither way and says why, and once it has ended the session is due. The handoff of
/// an idle session ends nothing, so it is asked for all the same.
#[test]
fn a_program_that_a_command_left_behind_keeps_its_session() {
    for (left, says) in [
        (Ok(1), "has 1 program that a command left running"),
        (Ok(3), "has 3 programs that a command left running"),
        (
            Err("the keeper does not answer".to_owned()),
            "the keeper does not answer",
        ),
    ] {
        let rig = of_hive("rotation-left");
        let says_now = |left| *rig.sessions.left.lock().expect("one thread") = left;
        says_now(Some(left));
        let carrying = rig.starts();
        let answer = carrying.due(&on(), full()).err().expect("policy says why");
        let words = String::from_utf8(answer.body).expect("words");
        assert!(words.contains(says), "{words}");
        assert!(!does(&rig, carrying.replays(&on(), cold())), "{says}");
        assert_eq!((asked(&rig), rig.rotated().len()), (0, 0), "{says}");
        says_now(None);
        assert!(does(&rig, carrying.due(&on(), full())), "{says}");
    }
    let rig = of_hive("rotation-left");
    *rig.sessions.left.lock().expect("one thread") = Some(Ok(1));
    assert!(does(&rig, rig.starts().idle(full())));
}

/// A session that could not be ended for its rotation is not ended again every ten minutes: policy says why and leaves it
/// alone until its agent works once more, and a prompt that nobody typed stays in it. Its handoff ends nothing.
#[test]
fn a_session_whose_rotation_was_given_up_is_tried_again_once_its_agent_worked() {
    let rig = of_hive("rotation-given-up");
    let carrying = rig.starts();
    rig.is_given_up(10);
    let answer = carrying.due(&on(), full()).err().expect("policy says why");
    let words = String::from_utf8(answer.body).expect("words");
    assert!(words.contains("which Hive gave up"), "{words}");
    assert!(!does(&rig, carrying.replays(&on(), cold())));
    assert_eq!((asked(&rig), rig.rotated().len()), (0, 0));
    rig.starts_a_turn(20);
    rig.comes_to_rest(30);
    assert!(does(&rig, carrying.due(&on(), full())));

    let rig = of_hive("rotation-given-up-idle");
    rig.is_given_up(10);
    assert!(does(&rig, rig.starts().idle(idle())));

    // Somebody else's return to a session that ended so is no such word.
    let rig = of_hive("rotation-given-up-not");
    rig.is_taken_up(10);
    let words = (rig.starts().due(&on(), full()).err()).map(said);
    assert!(!words.is_some_and(|words| words.contains("gave up")));
}

/// An idle session writes its handoff once, while its cache is warm and its context large, and goes on: no
/// rotation follows.
#[test]
fn an_idle_session_writes_its_handoff_and_does_not_rotate() {
    let rig = of_hive("rotation-idle");
    let carrying = rig.starts();
    let small = Shown {
        context: Some(LARGE - 1),
        ..idle()
    };
    let cold = Shown {
        warm: false,
        ..idle()
    };
    let working = does_now(Doing::Working, idle());
    for shown in [small, cold, working] {
        assert!(!does(&rig, carrying.idle(shown)));
    }
    assert_eq!(asked(&rig), 0);

    assert!(does(&rig, carrying.idle(idle())));
    rig.finishes(10);
    rig.answers();
    rig.look(&carrying, 20);
    assert!(!carrying.waits(idle().plan.session));
    assert!(rig.rotated().is_empty());
    // The handoff is current, so it is not asked for again, and it is once the session went on.
    assert!(!does(&rig, carrying.idle(idle())));
    rig.starts_a_turn(30);
    rig.comes_to_rest(40);
    assert!(does(&rig, carrying.idle(idle())));
    assert_eq!(asked(&rig), 2);
}

/// An agent that was asked and wrote no handoff is asked once more after the next prompt of the person, and
/// not because time goes by or a turn runs that nobody asked for.
#[test]
fn an_agent_that_wrote_no_handoff_is_not_asked_all_night() {
    let rig = of_hive("rotation-refused");
    let carrying = rig.starts();
    assert!(does(&rig, carrying.idle(idle())));
    rig.finishes(10);
    rig.transcript
        .says("hive", &hive_orch::handoff::ask::prompt());
    rig.transcript.says("agent", "I cannot do that.");
    rig.look(&carrying, 20);
    assert!(!carrying.waits(idle().plan.session));
    assert!(!does(&rig, carrying.idle(idle())));
    rig.starts_a_turn(30);
    rig.comes_to_rest(35);
    assert!(!does(&rig, carrying.idle(idle())));
    assert_eq!(asked(&rig), 1);
    rig.prompts(100, "Count them.");
    rig.comes_to_rest(110);
    assert!(does(&rig, carrying.idle(idle())));
    assert_eq!(asked(&rig), 2);
}

/// A prompt that nobody typed goes to the next session, which starts from a pack, where this one would write
/// a large context again for it. Any other session takes it, and so does one that the person started.
#[test]
fn a_prompt_that_nobody_typed_does_not_write_a_large_context_again() {
    let cold = cold();
    let warm = Shown {
        warm: true,
        ..cold.clone()
    };
    let typed = Shown {
        plan: plan(),
        ..cold.clone()
    };
    let rig = of_hive("rotation-replay");
    assert!(does(&rig, rig.starts().replays(&on(), cold.clone())));
    assert!(matches!(
        rig.rotated().as_slice(),
        [(CarryHow::Pack, RotationCause::Cache, None, _)]
    ));
    let words = rig.sessions.rotated.lock().expect("one thread")[0]
        .words
        .clone();
    assert_eq!(words, idle().plan.words);

    let small = Shown {
        context: Some(LARGE - 1),
        ..cold.clone()
    };
    let working = does_now(Doing::Working, cold.clone());
    let rig = of_hive("rotation-replay");
    for (settings, shown) in [
        (on(), warm),
        (on(), typed),
        (on(), small),
        (on(), working),
        (Settings::default(), cold.clone()),
    ] {
        assert!(!does(&rig, rig.starts().replays(&settings, shown)));
    }
    let by_hand = Rig::new("rotation-replay");
    by_hand.sessions.holds.store(true, Ordering::SeqCst);
    assert!(!does(&by_hand, by_hand.starts().replays(&on(), cold)));
    assert_eq!((rig.rotated().len(), by_hand.rotated().len()), (0, 0));
}

/// Whoever stopped the last turn of a session is there. Policy leaves it to them, and acts again once the
/// session was prompted and rests.
#[test]
fn a_session_whose_turn_somebody_stopped_is_left_to_them() {
    let rig = of_hive("rotation-stopped");
    let carrying = rig.starts();
    assert!(does(&rig, carrying.idle(idle())));
    rig.is_stopped(10);
    rig.look(&carrying, 20);
    assert!(!carrying.waits(idle().plan.session));
    for due in [full(), cold()] {
        assert!(!does(&rig, carrying.due(&on(), due.clone())));
        assert!(!does(&rig, carrying.idle(due.clone())));
        assert!(!does(&rig, carrying.replays(&on(), due)));
    }
    assert_eq!((rig.rotated().len(), rig.rested(), asked(&rig)), (0, 0, 1));
    rig.prompts(30, "Count them.");
    rig.comes_to_rest(40);
    assert!(does(&rig, carrying.due(&on(), full())));
}

/// A question that was decided before the person typed is not sent into their turn, and neither is one into a turn that
/// a hook of theirs sent on.
#[test]
fn nothing_is_asked_of_a_session_that_went_on_meanwhile() {
    let happens: [&dyn Fn(&Rig); 2] = [&|rig| rig.starts_a_turn(30), &|rig| rig.is_sent_on(30)];
    for happens in happens {
        let rig = of_hive("rotation-meanwhile");
        let carrying = rig.starts();
        let job = carrying.idle(idle());
        let job = job
            .unwrap_or_else(|answer| panic!("refused: {}", answer.status))
            .expect("a handoff is due");
        happens(&rig);
        let decided = rig.decides(job).expect("the store reads");
        assert!(matches!(decided, Decided::Refused(_)));
        assert!(!carrying.waits(idle().plan.session));
    }
}

#[test]
fn a_rule_and_a_schedule_act_and_no_person() {
    assert!(matches!(by_policy(), Actor::Rule { project: None, .. }));
    assert!(matches!(
        by_the_job(),
        Actor::Schedule { project: None, .. }
    ));
}
