use hive_core::spine::EndCause;

use super::*;
use crate::rotation::decide::{LARGE, Way, come_back};

fn at(minute: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_700_000_000_000 + minute * 60_000)
        .unwrap_or_else(|error| panic!("{error:?}"))
}

fn on() -> Settings {
    Settings {
        on: true,
        ..Settings::default()
    }
}

/// A session that is idle and that nothing moves: its context takes the least share under the
/// bound, and its cache is warm for ten minutes.
fn quiet() -> Seen {
    Seen {
        launcher: Launcher::Hive,
        doing: Doing::Idle,
        share: Share::per_million(599_999).ok(),
        cold_at: Some(at(10)),
        account: Account::Stays,
        restart: false,
    }
}

const PASSED: Account = Account::Passed { resets_at: None };

fn full() -> Option<Share> {
    Share::per_million(600_000).ok()
}

#[test]
fn a_session_rotates_for_the_cause_that_leaves_the_least_time() {
    let cases = [
        (false, Account::Stays, quiet().share, None),
        (false, Account::Stays, None, None),
        (false, Account::Stays, full(), Some(RotationCause::Context)),
        (false, PASSED, quiet().share, Some(RotationCause::Account)),
        (false, PASSED, full(), Some(RotationCause::Account)),
        (true, Account::Stays, None, Some(RotationCause::Loss)),
        (true, PASSED, full(), Some(RotationCause::Loss)),
    ];
    for (restart, account, share, cause) in cases {
        let seen = Seen {
            share,
            account,
            restart,
            ..quiet()
        };
        assert_eq!(due(&on(), &seen, at(0)), cause, "{seen:?}");
        assert_eq!(
            due(&Settings::default(), &seen, at(0)),
            None,
            "policy is off"
        );
        for doing in [Doing::Working, Doing::Waiting] {
            let busy = Seen { doing, ..seen };
            assert_eq!(due(&on(), &busy, at(0)), None, "{busy:?}");
        }
    }
}

/// The person's rule: a session that they started by hand is never rotated, ended or sent anything
/// by a policy, whatever holds of it. Each row is one that a session of Hive's is acted on for.
#[test]
fn a_session_started_by_hand_is_left_alone() {
    let mut acted = 0;
    for restart in [false, true] {
        for account in [Account::Stays, PASSED] {
            for share in [None, quiet().share, full(), Some(Share::WHOLE)] {
                for cold_at in [None, Some(at(0)), Some(at(10))] {
                    let of_hive = Seen {
                        share,
                        cold_at,
                        account,
                        restart,
                        ..quiet()
                    };
                    let by_hand = Seen {
                        launcher: Launcher::Person,
                        ..of_hive
                    };
                    acted += usize::from(due(&on(), &of_hive, at(0)).is_some());
                    assert_eq!(due(&on(), &by_hand, at(0)), None, "{by_hand:?}");
                }
            }
        }
    }
    assert_eq!(acted, 42);
    let idle = Standing {
        end: None,
        turn_left: true,
        warm: true,
        context: u64::MAX,
        handoff: Kept::None,
    };
    assert!(idle_handoff(Launcher::Hive, &idle, LARGE));
    assert!(!idle_handoff(Launcher::Person, &idle, LARGE));
}

/// The open point of the ticket: wait where the reset comes before the cache expires.
#[test]
fn a_reset_before_the_cache_goes_cold_is_waited_for() {
    let wait = |minute| WaitOrMove::Wait { until: at(minute) };
    let cases = [
        // The reset, when the cache goes cold, and what the session does at minute 0.
        (Some(5), Some(10), wait(5)),
        (Some(10), Some(10), wait(10)),
        (Some(11), Some(10), WaitOrMove::Move),
        (None, Some(10), WaitOrMove::Move),
        (Some(5), None, WaitOrMove::Move),
        (Some(5), Some(0), WaitOrMove::Move),
        (Some(-2), Some(-1), WaitOrMove::Move),
    ];
    for (resets_at, cold_at, what) in cases {
        assert_eq!(
            wait_or_move(resets_at.map(at), cold_at.map(at), at(0)),
            what,
            "reset {resets_at:?}, cold {cold_at:?}"
        );
    }
}

/// A session that waits for the reset still rotates for a full context.
#[test]
fn a_wait_for_the_reset_holds_back_no_other_cause() {
    let waits = Seen {
        account: Account::Passed {
            resets_at: Some(at(5)),
        },
        ..quiet()
    };
    assert_eq!(due(&on(), &waits, at(0)), None);
    let full = Seen {
        share: full(),
        ..waits
    };
    assert_eq!(due(&on(), &full, at(0)), Some(RotationCause::Context));
    // Once its cache went cold before the reset came, it moves.
    assert_eq!(due(&on(), &waits, at(10)), Some(RotationCause::Account));
}

/// An idle handoff is asked for exactly where a later return would read it: the return to the same
/// session, closed and cold, starts from that handoff, and one to a session that was asked for none
/// goes on without one.
#[test]
fn an_idle_handoff_is_written_where_a_return_would_use_it() {
    for end in [None, Some(EndCause::Closed {})] {
        for turn_left in [false, true] {
            for warm in [false, true] {
                for context in [0, LARGE - 1, LARGE, u64::MAX] {
                    for handoff in [Kept::None, Kept::Behind, Kept::Current] {
                        let standing = Standing {
                            end,
                            turn_left,
                            warm,
                            context,
                            handoff,
                        };
                        let asked = idle_handoff(Launcher::Hive, &standing, LARGE);
                        let possible = end.is_none() && turn_left && warm;
                        let returned = Standing {
                            end: Some(EndCause::Closed {}),
                            warm: false,
                            ..standing
                        };
                        let without = come_back(&returned, LARGE).way;
                        assert_eq!(asked, possible && without == Way::Pack, "{standing:?}");
                        if asked {
                            let kept = Standing {
                                handoff: Kept::Current,
                                ..returned
                            };
                            assert_eq!(come_back(&kept, LARGE).way, Way::Latest);
                        }
                    }
                }
            }
        }
    }
}
