use hive_core::id::RANDOM_BYTES;
use hive_core::spine::EndCause;

use super::*;
use crate::rotation::decide::{LARGE, Way, come_back, rotate};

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
        beside: Beside::Nothing,
        share: Share::per_million(599_999).ok(),
        cold_at: Some(at(10)),
        account: Account::Stays,
        restart: false,
    }
}

/// The session with a large context and a warm cache, and no handoff.
fn standing() -> Standing {
    Standing {
        end: None,
        turn_left: true,
        warm: true,
        context: Some(LARGE),
        handoff: Kept::None,
        refused: false,
    }
}

fn account(number: u8) -> AccountId {
    AccountId::new(at(0), [number; RANDOM_BYTES])
}

fn step() -> Pair {
    Pair {
        from: account(1),
        to: account(2),
    }
}

fn passed() -> Account {
    Account::Passed {
        step: step(),
        resets_at: None,
    }
}

fn full() -> Option<Share> {
    Share::per_million(600_000).ok()
}

#[test]
fn a_session_rotates_for_the_cause_that_leaves_the_least_time() {
    let moves = Some(Due::Account(step()));
    let cases = [
        (false, Account::Stays, quiet().share, None),
        (false, Account::Stays, None, None),
        (false, Account::Stays, full(), Some(Due::Context)),
        (false, passed(), quiet().share, moves),
        (false, passed(), full(), moves),
        // The next session would end with the restart as well.
        (true, Account::Stays, full(), None),
        (true, passed(), full(), None),
    ];
    for (row, (restart, account, share, expected)) in cases.into_iter().enumerate() {
        let seen = Seen {
            share,
            account,
            restart,
            ..quiet()
        };
        assert_eq!(due(&on(), &seen, &standing(), at(0)), expected, "row {row}");
        assert_eq!(
            due(&Settings::default(), &seen, &standing(), at(0)),
            None,
            "policy is off"
        );
        let ended = Standing {
            end: Some(EndCause::Closed {}),
            ..standing()
        };
        assert_eq!(due(&on(), &seen, &ended, at(0)), None, "it ended");
    }
    assert_eq!(Due::Context.cause(), RotationCause::Context);
    assert_eq!(Due::Account(step()).cause(), RotationCause::Account);
}

/// Policy ends nothing that works, and asks nothing of a session that does: whether its turn runs, it
/// waits for the person, or a worker or a command runs on in it after its turn. What nobody knows counts
/// as running.
#[test]
fn a_session_in_which_anything_runs_is_left_alone() {
    for doing in [Doing::Idle, Doing::Working, Doing::Waiting] {
        for beside in [Beside::Nothing, Beside::Something, Beside::Unknown] {
            let rests = doing == Doing::Idle && beside == Beside::Nothing;
            for account in [Account::Stays, passed()] {
                let seen = Seen {
                    doing,
                    beside,
                    account,
                    share: full(),
                    ..quiet()
                };
                let restart = Seen {
                    restart: true,
                    ..seen
                };
                assert_eq!(
                    due(&on(), &seen, &standing(), at(0)).is_some(),
                    rests,
                    "{seen:?}"
                );
                assert_eq!(idle_handoff(&seen, &standing(), LARGE), rests, "{seen:?}");
                assert_eq!(
                    before_a_restart(&on(), &restart, &standing()),
                    rests,
                    "{restart:?}"
                );
            }
        }
    }
}

/// A session that only just began has the context that its tools and its instructions take. It is not due
/// for it, whatever share of the window that is.
#[test]
fn a_context_is_due_once_it_is_large() {
    let settings = Settings {
        context: Share::per_million(150_000).expect("a share"),
        ..on()
    };
    for (context, share, expected) in [
        (Some(38_000), 190_000, None),
        (Some(LARGE - 1), 499_995, None),
        (Some(LARGE), 500_000, Some(Due::Context)),
        (Some(LARGE), 149_999, None),
    ] {
        let seen = Seen {
            share: Share::per_million(share).ok(),
            ..quiet()
        };
        let standing = Standing {
            context,
            ..standing()
        };
        assert_eq!(
            due(&settings, &seen, &standing, at(0)),
            expected,
            "{context:?} {share}"
        );
    }
}

/// What is due changes something: no session rotates for a cause for which it would then go on where it
/// is, and be due again at the next look.
#[test]
fn what_is_due_never_leaves_the_session_as_it_is() {
    let mut acted = 0;
    for share in [None, quiet().share, full(), Some(Share::WHOLE)] {
        for account in [Account::Stays, passed()] {
            for warm in [false, true] {
                for turn_left in [false, true] {
                    for context in [None, Some(0), Some(1), Some(LARGE - 1), Some(LARGE)] {
                        for refused in [false, true] {
                            let seen = Seen {
                                share,
                                account,
                                cold_at: None,
                                ..quiet()
                            };
                            let standing = Standing {
                                warm,
                                turn_left,
                                context,
                                refused,
                                ..standing()
                            };
                            let Some(due) = due(&on(), &seen, &standing, at(0)) else {
                                continue;
                            };
                            acted += 1;
                            let way = rotate(due.cause(), &standing, on().large).way;
                            assert_ne!(way, Way::Resume, "{seen:?} {standing:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(acted > 100, "{acted}");
}

/// The person's rule: a session that they started by hand is never rotated, ended or sent anything
/// by a policy, whatever holds of it. Each row is one that a session of Hive's is acted on for.
#[test]
fn a_session_started_by_hand_is_left_alone() {
    let mut acted = 0;
    let acts = |seen: &Seen| {
        due(&on(), seen, &standing(), at(0)).is_some()
            || before_a_restart(&on(), seen, &standing())
            || idle_handoff(seen, &standing(), LARGE)
    };
    for restart in [false, true] {
        for account in [Account::Stays, passed()] {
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
                    acted += usize::from(acts(&of_hive));
                    assert!(!acts(&by_hand), "{by_hand:?}");
                }
            }
        }
    }
    assert_eq!(acted, 48);
}

/// Before a restart the agent is asked for its handoff while that costs little, and nothing starts.
#[test]
fn a_restart_asks_for_a_handoff_and_starts_nothing() {
    let restart = Seen {
        restart: true,
        share: full(),
        account: passed(),
        ..quiet()
    };
    assert!(before_a_restart(&on(), &restart, &standing()));
    assert!(!before_a_restart(
        &Settings::default(),
        &restart,
        &standing()
    ));
    let none = Seen {
        restart: false,
        ..restart
    };
    assert!(!before_a_restart(&on(), &none, &standing()));
    for quiet in [
        Standing {
            handoff: Kept::Current,
            ..standing()
        },
        Standing {
            refused: true,
            ..standing()
        },
        Standing {
            context: Some(LARGE - 1),
            ..standing()
        },
        Standing {
            warm: false,
            ..standing()
        },
        Standing {
            turn_left: false,
            ..standing()
        },
    ] {
        assert!(!before_a_restart(&on(), &restart, &quiet), "{quiet:?}");
        assert_eq!(due(&on(), &restart, &quiet, at(0)), None);
    }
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
            step: step(),
            resets_at: Some(at(5)),
        },
        ..quiet()
    };
    assert_eq!(due(&on(), &waits, &standing(), at(0)), None);
    let full = Seen {
        share: full(),
        ..waits
    };
    assert_eq!(due(&on(), &full, &standing(), at(0)), Some(Due::Context));
    // Once its cache went cold before the reset came, it moves.
    assert_eq!(
        due(&on(), &waits, &standing(), at(10)),
        Some(Due::Account(step()))
    );
}

/// An idle handoff is asked for exactly where a later return would read it: the return to the same
/// session, closed and cold, starts from that handoff, and one to a session that was asked for none
/// goes on without one. An agent that wrote none is not asked again.
#[test]
fn an_idle_handoff_is_written_where_a_return_would_use_it() {
    let mut asked_for = 0;
    for end in [None, Some(EndCause::Closed {})] {
        for turn_left in [false, true] {
            for warm in [false, true] {
                for context in [None, Some(1), Some(LARGE - 1), Some(LARGE), Some(u64::MAX)] {
                    for handoff in [Kept::None, Kept::Behind, Kept::Current] {
                        for refused in [false, true] {
                            let standing = Standing {
                                end,
                                turn_left,
                                warm,
                                context,
                                handoff,
                                refused,
                            };
                            let asked = idle_handoff(&quiet(), &standing, LARGE);
                            let possible = end.is_none() && turn_left && warm && !refused;
                            let returned = Standing {
                                end: Some(EndCause::Closed {}),
                                warm: false,
                                ..standing
                            };
                            let without = come_back(&returned, LARGE).way;
                            assert_eq!(asked, possible && without == Way::Pack, "{standing:?}");
                            if asked {
                                asked_for += 1;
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
    assert_eq!(asked_for, 6);
}
