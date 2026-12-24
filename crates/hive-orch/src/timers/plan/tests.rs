//! The tests of a look.

use hive_core::id::{RANDOM_BYTES, SessionId};
use hive_core::time::Duration;

use super::*;
use crate::timers::record::{Fired, Record, Set, TimerOutcome};

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// The length of `millis` milliseconds.
fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).unwrap()
}

/// One minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// The timer of the number `n`.
fn timer(n: u8) -> TimerId {
    TimerId::new(at(0), [n; RANDOM_BYTES])
}

/// A job of a name.
fn job(name: &str) -> JobName {
    name.parse().unwrap()
}

/// The place of the session of the number `n`.
fn session(n: u8) -> Place {
    Place {
        session: Some(SessionId::new(at(0), [n; RANDOM_BYTES])),
        ..Place::default()
    }
}

/// A rule of every five minutes.
fn every_five() -> When {
    When::Every(millis(5 * 60_000))
}

/// A book that has taken a set of the timer `n` of a job at a place, due at `due`, written at 0.
fn set_in(book: &mut Book, n: u8, name: &str, place: Place, due: i64) {
    let record = Record::Set(Set {
        timer: timer(n),
        job: job(name),
        key: None,
        due: at(due),
    });
    book.take(at(0), place, [n; 16], record);
}

/// A book that has taken the firing of the timer `n`, as a look at `began` fires it.
fn fired_in(book: &mut Book, n: u8, began: i64) {
    let entry = book.entry(timer(n)).unwrap().clone();
    let record = Record::Fired(Fired {
        timer: timer(n),
        job: entry.job,
        due: entry.due,
        began: at(began),
        late: late(entry.due, at(began), at(0)),
        outcome: TimerOutcome::Ran,
    });
    book.take(at(began), entry.place, [n | 0x80; 16], record);
}

/// The timers that a look fires, in its order.
fn fires(steps: &[Step]) -> Vec<TimerId> {
    steps
        .iter()
        .filter_map(|step| match step {
            Step::Fire(firing) => Some(firing.timer),
            _ => None,
        })
        .collect()
}

/// The look at `now` of a daemon that opened at `opened`.
fn at_look(now: i64, opened: i64) -> Look {
    Look {
        now: at(now),
        opened: at(opened),
    }
}

/// The wait is the time to the next timer, never more than a look's bound, and nothing where a
/// timer is due.
#[test]
fn wait_is_the_time_to_the_next_timer_and_never_more_than_look_every() {
    let mut book = Book::new();
    assert_eq!(wait(&book, at(0)), LOOK_EVERY);
    set_in(&mut book, 1, "limits", Place::default(), 60_000);
    assert_eq!(wait(&book, at(0)), LOOK_EVERY);
    assert_eq!(wait(&book, at(57_000)), core::time::Duration::from_secs(3));
    assert_eq!(wait(&book, at(60_000)), core::time::Duration::ZERO);
    assert_eq!(wait(&book, at(90_000)), core::time::Duration::ZERO);
}

/// A timer due before the daemon opened fires late by cause `down`, by the whole time since it
/// was due.
#[test]
fn a_timer_due_while_the_daemon_was_down_fires_late_by_cause_down() {
    let mut book = Book::new();
    set_in(&mut book, 1, "limits", Place::default(), 1_000);
    let wants = [(job("limits"), Want::Again(every_five()))];
    let steps = look(&book, &wants, at_look(10 * MINUTE + 2_000, 10 * MINUTE));
    assert_eq!(
        steps,
        [Step::Fire(Firing {
            timer: timer(1),
            job: job("limits"),
            place: Place::default(),
            key: None,
            due: at(1_000),
            late: Some(Late {
                by: millis(10 * 60_000 + 1_000),
                cause: LateCause::Down,
            }),
        })]
    );
    // Due before the opening, even begun at once it is late by cause `down`.
    assert_eq!(
        late(at(1_000), at(1_000), at(2_000)),
        Some(Late {
            by: Duration::ZERO,
            cause: LateCause::Down,
        })
    );
}

/// A timer begun more than a second after its due time while the daemon ran is late by cause
/// `away`; one begun within the second is on time.
#[test]
fn a_timer_begun_more_than_a_second_late_while_the_daemon_ran_is_late_by_cause_away() {
    let mut book = Book::new();
    set_in(&mut book, 1, "limits", Place::default(), 5_000);
    let wants = [(job("limits"), Want::Again(every_five()))];
    let on_time = look(&book, &wants, at_look(6_000, 0));
    assert!(matches!(
        &on_time[..],
        [Step::Fire(Firing { late: None, .. })]
    ));
    let away = look(&book, &wants, at_look(6_001, 0));
    let expected = Some(Late {
        by: millis(1_001),
        cause: LateCause::Away,
    });
    assert!(matches!(&away[..], [Step::Fire(Firing { late, .. })] if *late == expected));
    assert_eq!(late(at(5_000), at(4_000), at(0)), None);
}

/// After a night of sleep every timer that came due fires once, in the order of its due time and
/// then of its id, each late, and a timer still to come does not; the next look fires none again.
#[test]
fn a_night_of_sleep_fires_each_due_timer_once_in_order_and_late() {
    let mut book = Book::new();
    let night = 8 * 60 * MINUTE;
    set_in(&mut book, 4, "handoff", session(4), 3 * 60 * MINUTE);
    set_in(&mut book, 2, "handoff", session(2), 60 * MINUTE);
    set_in(&mut book, 3, "handoff", session(3), 60 * MINUTE);
    set_in(&mut book, 1, "handoff", session(1), night + MINUTE);
    let wishes = |book: &Book| -> Vec<Wish> {
        book.live()
            .into_iter()
            .map(|(_, entry)| Wish {
                place: entry.place,
                key: entry.key.clone(),
                due: entry.due,
            })
            .collect()
    };
    let wants = [(job("handoff"), Want::These(wishes(&book)))];
    let steps = look(&book, &wants, at_look(night, 0));
    assert_eq!(fires(&steps), [timer(2), timer(3), timer(4)]);
    assert_eq!(steps.len(), 3, "no set and no cancel: {steps:?}");
    for step in &steps {
        let Step::Fire(firing) = step else {
            unreachable!()
        };
        assert_eq!(firing.late.map(|late| late.cause), Some(LateCause::Away));
    }
    for n in [2, 3, 4] {
        fired_in(&mut book, n, night);
    }
    let again = look(&book, &wants, at_look(night + 1_000, 0));
    assert_eq!(again, [], "a fired wish is neither fired nor set again");
}

/// A job that missed several of its times fires once, and its next time is its rule after that
/// firing, not after the times it missed.
#[test]
fn a_job_that_missed_several_times_fires_once_and_its_next_time_follows_that_firing() {
    let mut book = Book::new();
    set_in(&mut book, 1, "limits", Place::default(), 5 * MINUTE);
    let wants = [(job("limits"), Want::Again(every_five()))];
    let now = 63 * MINUTE;
    let steps = look(&book, &wants, at_look(now, 0));
    assert_eq!(fires(&steps), [timer(1)]);
    assert_eq!(steps.len(), 1);
    fired_in(&mut book, 1, now);
    let next = look(&book, &wants, at_look(now + 10, 0));
    assert_eq!(
        next,
        [Step::Set {
            job: job("limits"),
            wish: Wish {
                place: Place::default(),
                key: None,
                due: at(now + 5 * MINUTE),
            },
        }]
    );
    // A job that never fired wants its first time after the look.
    let first = look(&Book::new(), &wants, at_look(now, 0));
    assert!(matches!(&first[..], [Step::Set { wish, .. }] if wish.due == at(now + 5 * MINUTE)));
}

/// A timer of a job that is off, of a job that these settings or this build do not know, is
/// cancelled as `off` and never fires, however due it is.
#[test]
fn a_timer_of_a_job_that_is_off_or_unknown_is_cancelled_and_never_fires() {
    let mut book = Book::new();
    set_in(&mut book, 1, "cache", session(1), MINUTE);
    set_in(&mut book, 2, "retired", Place::default(), MINUTE);
    set_in(&mut book, 3, "limits", Place::default(), MINUTE);
    let wants = [
        (job("cache"), Want::Off),
        (job("limits"), Want::Again(every_five())),
    ];
    let steps = look(&book, &wants, at_look(2 * MINUTE, 0));
    assert_eq!(
        steps,
        [
            cancel(timer(1), &job("cache"), CancelWhy::Off),
            cancel(timer(2), &job("retired"), CancelWhy::Off),
            Step::Fire(Firing {
                timer: timer(3),
                job: job("limits"),
                place: Place::default(),
                key: None,
                due: at(MINUTE),
                late: Some(Late {
                    by: millis(60_000),
                    cause: LateCause::Away,
                }),
            }),
        ]
    );
}

/// A timer whose wish is gone, as a new turn ends the idle time of a session, is cancelled as
/// `unwanted`, due or not, and does not fire.
#[test]
fn a_wish_that_is_gone_cancels_its_timer_as_unwanted() {
    let mut book = Book::new();
    set_in(&mut book, 1, "handoff", session(1), MINUTE);
    set_in(&mut book, 2, "handoff", session(2), 9 * MINUTE);
    set_in(&mut book, 3, "handoff", session(3), 9 * MINUTE);
    let kept = Wish {
        place: session(3),
        key: None,
        due: at(9 * MINUTE),
    };
    let wants = [(job("handoff"), Want::These(vec![kept]))];
    let steps = look(&book, &wants, at_look(2 * MINUTE, 0));
    assert_eq!(
        steps,
        [
            cancel(timer(1), &job("handoff"), CancelWhy::Unwanted),
            cancel(timer(2), &job("handoff"), CancelWhy::Unwanted),
        ]
    );
    // Of a job that comes again, a timer that stands at a place is not its timer.
    let mut book = Book::new();
    set_in(&mut book, 4, "limits", session(4), 9 * MINUTE);
    let wants = [(job("limits"), Want::Again(every_five()))];
    let steps = look(&book, &wants, at_look(2 * MINUTE, 0));
    assert_eq!(
        steps[0],
        cancel(timer(4), &job("limits"), CancelWhy::Unwanted)
    );
    assert!(matches!(&steps[1..], [Step::Set { wish, .. }] if wish.place == Place::default()));
}

/// A wish whose due time changed cancels its timer as `replaced` and sets a new one at the new
/// time, and the old timer does not fire though it is due.
#[test]
fn a_wish_whose_due_changed_replaces_its_timer() {
    let mut book = Book::new();
    set_in(&mut book, 1, "cache", session(1), MINUTE);
    let moved = Wish {
        place: session(1),
        key: None,
        due: at(6 * MINUTE),
    };
    let wants = [(job("cache"), Want::These(vec![moved.clone()]))];
    let steps = look(&book, &wants, at_look(2 * MINUTE, 0));
    assert_eq!(
        steps,
        [
            cancel(timer(1), &job("cache"), CancelWhy::Replaced),
            Step::Set {
                job: job("cache"),
                wish: moved,
            },
        ]
    );
}

/// A wish that goes back to a due time at which its timer fired is not set again, and the timer
/// of the due time that it had since is cancelled as `unwanted`.
#[test]
fn a_wish_back_at_a_due_time_that_fired_is_not_set_again() {
    let mut book = Book::new();
    set_in(&mut book, 1, "cache", session(1), MINUTE);
    fired_in(&mut book, 1, MINUTE);
    set_in(&mut book, 2, "cache", session(1), 6 * MINUTE);
    let back = Wish {
        place: session(1),
        key: None,
        due: at(MINUTE),
    };
    let wants = [(job("cache"), Want::These(vec![back]))];
    let steps = look(&book, &wants, at_look(2 * MINUTE, 0));
    assert_eq!(
        steps,
        [cancel(timer(2), &job("cache"), CancelWhy::Unwanted)]
    );
}

/// Of two live timers at the place of a wish, as while the firing of the first is in flight and
/// its wish changed, the wish keeps the one of its own due time, whichever is due first, and sets
/// none: look after look the same timer stands.
#[test]
fn a_wish_keeps_the_timer_of_its_due_time_beside_one_in_flight() {
    let mut book = Book::new();
    set_in(&mut book, 1, "cache", session(1), MINUTE);
    set_in(&mut book, 2, "cache", session(1), 6 * MINUTE);
    for (due, other) in [(6 * MINUTE, 1), (MINUTE, 2)] {
        let wish = Wish {
            place: session(1),
            key: None,
            due: at(due),
        };
        let wants = [(job("cache"), Want::These(vec![wish]))];
        let steps = look(&book, &wants, at_look(0, 0));
        assert_eq!(
            steps,
            [cancel(timer(other), &job("cache"), CancelWhy::Unwanted)]
        );
    }
}

/// A timer still to come that no longer keeps its rule, as after the clock was moved back, is
/// replaced by one at the next time of the rule from now; a due one fires and is not replaced.
#[test]
fn a_timer_that_no_longer_keeps_its_rule_is_set_again_at_its_next_time() {
    let mut book = Book::new();
    set_in(&mut book, 1, "limits", Place::default(), 65 * MINUTE);
    fired_in(&mut book, 1, 61 * MINUTE);
    set_in(&mut book, 2, "limits", Place::default(), 66 * MINUTE);
    let wants = [(job("limits"), Want::Again(every_five()))];
    // The clock was moved back by an hour, to minute 1.
    let steps = look(&book, &wants, at_look(MINUTE, 0));
    let reset = Step::Set {
        job: job("limits"),
        wish: Wish {
            place: Place::default(),
            key: None,
            due: at(6 * MINUTE),
        },
    };
    assert_eq!(
        steps,
        [cancel(timer(2), &job("limits"), CancelWhy::Replaced), reset]
    );
    // With no timer live, the next time after the last firing does not keep the rule either.
    let mut empty = book.clone();
    empty.take(
        at(61 * MINUTE),
        Place::default(),
        [0xee; 16],
        Record::Cancelled(crate::timers::record::Cancelled {
            timer: timer(2),
            job: job("limits"),
            why: CancelWhy::Replaced,
        }),
    );
    assert_eq!(
        again(&empty, &job("limits"), &every_five(), at(MINUTE)),
        Some(at(6 * MINUTE))
    );
}

/// A timer of a time of day that came due while nothing looked fires, late, though the next time
/// of its rule from now is on the next day: only a timer still to come is set again.
#[test]
fn a_timer_that_came_due_fires_and_is_not_set_again_first() {
    use crate::timers::when::{Daily, JobZone};
    let daily = When::Daily(Daily {
        hour: 3,
        minute: 30,
        zone: JobZone::utc(),
    });
    let due: Timestamp = "2026-06-01T03:30:00.000Z".parse().unwrap();
    let now: Timestamp = "2026-06-01T07:00:00.000Z".parse().unwrap();
    assert!(!daily.keeps(due, now));
    let mut book = Book::new();
    let record = Record::Set(Set {
        timer: timer(1),
        job: job("retention"),
        key: None,
        due,
    });
    book.take(at(0), Place::default(), [1; 16], record);
    let wants = [(job("retention"), Want::Again(daily))];
    let look_now = Look { now, opened: now };
    let steps = look(&book, &wants, look_now);
    assert_eq!(fires(&steps), [timer(1)]);
    assert_eq!(steps.len(), 1, "no cancel and no set: {steps:?}");
}

/// A job that comes again, has no live timer, and whose next time after its last firing has
/// passed, gets one timer at that missed time, so it fires once and late for every time it
/// missed, and not at its next time to come.
#[test]
fn a_job_with_no_live_timer_gets_one_timer_at_the_first_time_it_missed() {
    use crate::timers::when::{Daily, JobZone};
    let daily = When::Daily(Daily {
        hour: 3,
        minute: 30,
        zone: JobZone::utc(),
    });
    let due: Timestamp = "2026-06-01T03:30:00.000Z".parse().unwrap();
    let mut book = Book::new();
    let set = Record::Set(Set {
        timer: timer(1),
        job: job("retention"),
        key: None,
        due,
    });
    book.take(at(0), Place::default(), [1; 16], set);
    let fired = Record::Fired(Fired {
        timer: timer(1),
        job: job("retention"),
        due,
        began: due,
        late: None,
        outcome: TimerOutcome::Ran,
    });
    book.take(due, Place::default(), [2; 16], fired);
    assert!(book.live().is_empty());
    let now: Timestamp = "2026-06-03T07:00:00.000Z".parse().unwrap();
    let wants = [(job("retention"), Want::Again(daily))];
    let steps = look(&book, &wants, Look { now, opened: now });
    assert_eq!(
        steps,
        [Step::Set {
            job: job("retention"),
            wish: Wish {
                place: Place::default(),
                key: None,
                due: "2026-06-02T03:30:00.000Z".parse().unwrap(),
            },
        }]
    );
}

/// A job that `wants` names twice is read at its first: the second never cancels or sets.
#[test]
fn a_job_named_twice_in_the_wants_is_read_at_its_first() {
    let mut book = Book::new();
    set_in(&mut book, 1, "limits", Place::default(), 5 * MINUTE);
    let on_then_off = [
        (job("limits"), Want::Again(every_five())),
        (job("limits"), Want::Off),
    ];
    assert_eq!(look(&book, &on_then_off, at_look(MINUTE, 0)), []);
    let off_then_on = [
        (job("limits"), Want::Off),
        (job("limits"), Want::Again(every_five())),
    ];
    assert_eq!(
        look(&book, &off_then_on, at_look(MINUTE, 0)),
        [Step::Cancel {
            timer: timer(1),
            job: job("limits"),
            why: CancelWhy::Off,
        }]
    );
}

/// A timer due at the very instant that the daemon opened was not due while it was down: begun
/// within the second it is on time, and later it is late by cause `away`.
#[test]
fn a_timer_due_at_the_opening_is_not_late_by_cause_down() {
    assert_eq!(late(at(1_000), at(1_000), at(1_000)), None);
    assert_eq!(late(at(1_000), at(2_000), at(1_000)), None);
    assert_eq!(
        late(at(1_000), at(2_001), at(1_000)),
        Some(Late {
            by: millis(1_001),
            cause: LateCause::Away,
        })
    );
}

/// A job that wants its timer now gets one that is due at the look, in place of the one still to come,
/// and nothing more once that one is due. The next time of the rule follows the firing.
#[test]
fn a_job_that_wants_its_timer_now_gets_one_and_not_two() {
    let now = [(job("limits"), Want::Now(every_five()))];
    let at_once = |look: i64| Step::Set {
        job: job("limits"),
        wish: Wish {
            place: Place::default(),
            key: None,
            due: at(look),
        },
    };
    let mut book = Book::new();
    assert_eq!(look(&book, &now, at_look(MINUTE, 0)), [at_once(MINUTE)]);
    set_in(&mut book, 1, "limits", Place::default(), 5 * MINUTE);
    let replaced = Step::Cancel {
        timer: timer(1),
        job: job("limits"),
        why: CancelWhy::Replaced,
    };
    assert_eq!(
        look(&book, &now, at_look(MINUTE, 0)),
        [replaced, at_once(MINUTE)]
    );
    let steps = look(&book, &now, at_look(5 * MINUTE, 0));
    assert!(
        matches!(&steps[..], [Step::Fire(firing)] if firing.timer == timer(1)),
        "one that is due fires and none is set beside it: {steps:?}"
    );
    // One that stands at a place is not the one of the job, due or not.
    let mut book = Book::new();
    let place = Place {
        session: Some(SessionId::new(at(0), [7; RANDOM_BYTES])),
        ..Place::default()
    };
    set_in(&mut book, 1, "limits", place, 0);
    let unwanted = Step::Cancel {
        timer: timer(1),
        job: job("limits"),
        why: CancelWhy::Unwanted,
    };
    assert_eq!(
        look(&book, &now, at_look(MINUTE, 0)),
        [unwanted, at_once(MINUTE)]
    );
}
