//! An interrupt that is recorded and that does not reach its session, or of which nobody knows whether it does: the part
//! tells the person once, also where the end of a daemon cut it, and never sends it late.

use hive::daemon::launched::part::INTERRUPTS;

use super::*;

/// What the part told of the interrupts so far.
fn told(case: &Case) -> Vec<(EventId, Became)> {
    case.told.interrupts.lock().expect("the list").clone()
}

/// The event of the last interrupt.
fn last(case: &Case) -> EventId {
    let interrupts = of_kind(&case.daemon, "session.interrupted");
    interrupts.last().expect("an interrupt").id
}

/// How many interrupts are kept for the next start.
fn kept(case: &Case) -> usize {
    std::fs::read_dir(case.folder.join(INTERRUPTS)).map_or(0, Iterator::count)
}

/// The person interrupts the session.
fn interrupts(case: &Case, part: &Launched) {
    case.asks(part, "sessions.interrupt", &serde_json::json!({}));
}

/// A daemon that records `count` interrupts and ends before it does them.
fn cut(case: &Case, count: usize) {
    let interrupt = ("sessions.interrupt", case.session, serde_json::json!({}));
    left_kept(&case.daemon, case.starts(), &vec![interrupt; count]);
    case.nothing_runs_on();
    assert_eq!(kept(case), count);
}

/// Waits until the next start, by a clock that the test moves, told the person that the last interrupt was cut, and
/// keeps none. The keeper answers, and none is sent.
fn is_told_by_the_next_start(case: &mut Case, of: &str) {
    case.answers();
    let clock = case.by_hand();
    let part = case.starts();
    case.daemon.within("the next start tells of it", || {
        passes(&clock);
        kept(case) == 0
    });
    assert_eq!(told(case), [(last(case), Became::Cut)], "{of}");
    assert!(harness_runs(case) && case.is_held(&part), "{of}");
    assert!(!answered_interrupt(&case.folder), "{of}: it is sent late");
    let said = case.daemon.diagnosed();
    assert!(
        said.contains("it is not sent again, and the person is told"),
        "{of}: the log says nothing of it: {said}"
    );
}

/// An interrupt that no keeper took is told as not sent, and one that a keeper took and said nothing of as one that may
/// arrive. Each is told once and kept no more, and a later one that reached the session is told as such.
#[test]
fn an_interrupt_that_no_keeper_carries_out_is_told_once() {
    for became in [Became::NotSent, Became::MayArrive] {
        let case = Case::new("launched-part-not-interrupted", false);
        if became == Became::MayArrive {
            case.answers();
        }
        let part = case.starts_within(ACT_MOST);
        if became == Became::MayArrive {
            let _ = lossy_keeper(&case.folder, Loses::Tell);
        }
        interrupts(&case, &part);
        case.daemon.within("the person is told", || {
            told(&case) == [(last(&case), became)]
        });
        case.daemon
            .within("it is kept no more", || kept(&case) == 0);
        assert!(harness_runs(&case) && case.is_held(&part));
        case.answers();
        interrupts(&case, &part);
        case.daemon.within("the next one arrives", || {
            *case.told.arrived.lock().expect("the list") == [last(&case)]
        });
        assert_eq!(told(&case).len(), 1, "{became:?}");
        case.daemon
            .within("that is kept no more", || kept(&case) == 0);
    }
}

/// An interrupt that goes ahead of a prompt which waits is told as well.
#[test]
fn an_interrupt_ahead_of_a_prompt_that_waits_is_told() {
    let case = Case::new("launched-part-ahead-told", false);
    let part = case.starts_within(ACT_MOST);
    case.asks(&part, "sessions.prompt", &text(COUNT));
    case.daemon.within("the prompt waits", || {
        case.daemon.diagnosed().contains("; it is tried again")
    });
    interrupts(&case, &part);
    case.daemon.within("the person is told", || {
        told(&case) == [(last(&case), Became::NotSent)]
    });
    case.daemon
        .within("it is kept no more", || kept(&case) == 0);
    case.answers();
}

/// Nothing is told of an interrupt of a session whose harness is gone, though its keeper takes nothing: no turn goes on.
#[test]
fn an_interrupt_of_a_harness_that_is_gone_is_told_to_nobody() {
    let case = Case::new("launched-part-interrupt-gone", false);
    let harness = waiting();
    case.holds(&harness);
    let part = case.starts_within(ACT_MOST);
    drop(harness);
    interrupts(&case, &part);
    case.daemon.within("it is given up", || {
        case.daemon.diagnosed().contains("it is not tried again")
    });
    case.daemon
        .within("it is kept no more", || kept(&case) == 0);
    assert_eq!(told(&case), []);
}

/// A part that shuts while its keeper is asked for an interrupt, or for a prompt that the interrupt goes ahead of, tells
/// nobody any more, and neither says nor forgets it: the next start tells the person.
#[test]
fn an_interrupt_under_way_as_the_part_shuts_is_told_by_the_next_start() {
    for ahead in [false, true] {
        let mut case = Case::new("launched-part-interrupt-shut", false);
        case.answers();
        // The clock stands, so that nothing but the command asks the keeper.
        let _stands = case.by_hand();
        let mut part = case.starts_within(ACT_MOST);
        case.is_followed();
        case.asks(&part, "sessions.prompt", &text(CARRY));
        case.daemon.within("the keeper took what it is told", || {
            replays(&case.folder, CARRY) == 1
        });
        let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let mut reach: serde_json::Value =
            serde_json::from_slice(&case.own).expect("the reach reads");
        let port = silent.local_addr().expect("the port's address").port();
        reach["port"] = serde_json::json!(port);
        std::fs::write(case.folder.join(REACH), reach.to_string()).expect("the reach");
        if ahead {
            case.asks(&part, "sessions.prompt", &text(COUNT));
        } else {
            interrupts(&case, &part);
        }
        let asked = silent.accept().expect("the keeper is asked");
        if ahead {
            interrupts(&case, &part);
        }
        let (versions, named) = (part.versions(), id_in(&case.folder));
        let stopping = std::thread::spawn(move || {
            part.stop();
            part
        });
        case.daemon.within("the part is shut", || {
            versions.of(HARNESS, named.as_str()).is_none()
        });
        drop((asked, silent));
        drop(stopping.join().expect("the thread of the stop"));
        let of = format!("ahead of a prompt: {ahead}");
        assert_eq!((told(&case), kept(&case)), (Vec::new(), 1), "{of}");
        if ahead {
            // The prompt that waited is none of this.
            std::fs::remove_dir_all(case.folder.join(PENDING)).expect("the prompt");
        }
        is_told_by_the_next_start(&mut case, &of);
    }
}

/// An interrupt of which the log does not take what became of it, also one that went ahead of a prompt which waits, and
/// one of which the store does not say whether its record is kept, is not forgotten: the next start tells the person.
#[test]
fn an_interrupt_that_the_store_does_not_take_is_told_by_the_next_start() {
    for (unknown, ahead) in [(false, false), (true, false), (false, true)] {
        let of = format!("unknown: {unknown}, ahead of a prompt: {ahead}");
        let mut case = Case::new("launched-part-interrupt-lost", false);
        let part = case.starts_within(ACT_MOST);
        if ahead {
            case.asks(&part, "sessions.prompt", &text(COUNT));
            case.daemon.within("the prompt waits", || {
                case.daemon.diagnosed().contains("; it is tried again")
            });
        }
        let (fails, says) = if unknown {
            (&case.told.loses, "its record is not known to be kept")
        } else {
            (&case.told.refuses, "is not told to the person")
        };
        fails.store(true, Ordering::SeqCst);
        interrupts(&case, &part);
        case.daemon.within("the part says that it is not told", || {
            case.daemon.diagnosed().contains(says)
        });
        drop(part);
        fails.store(false, Ordering::SeqCst);
        assert_eq!((told(&case), kept(&case)), (Vec::new(), 1), "{of}");
        if ahead {
            // The prompt that waited is none of this.
            std::fs::remove_dir_all(case.folder.join(PENDING)).expect("the prompt");
        }
        is_told_by_the_next_start(&mut case, &of);
    }
}

/// The daemon ended after the record of two interrupts and before it did them. The next start tells the person of the
/// last one, half a minute after it began, so that the hook of a turn that ended meanwhile comes out of the spool first,
/// and sends neither, though the keeper answers. A daemon that ends before that leaves both, and so does one whose log
/// does not take what it says. A harness that is gone has no turn that goes on, so nothing is said of it.
#[test]
fn an_interrupt_that_the_end_of_a_daemon_cut_is_told_after_the_next_start_and_not_sent() {
    for (refuses, runs) in [(false, true), (true, true), (false, false)] {
        let of = format!("refuses: {refuses}, runs: {runs}");
        let mut case = Case::new("launched-part-interrupt-cut", false);
        cut(&case, 2);
        let clock = case.by_hand();
        if runs {
            case.answers();
            let part = case.starts();
            case.is_followed();
            for _ in 0..29 {
                passes(&clock);
            }
            case.asks(&part, "sessions.prompt", &text(CARRY));
            case.daemon
                .within("the part goes on", || replays(&case.folder, CARRY) == 1);
            assert_eq!((told(&case), kept(&case)), (Vec::new(), 2), "{of}");
        } else {
            case.both_are_killed();
            // The daemon asks for its keeper in vain, so it holds the session as it looks.
            let _ = busy_keeper(&case.folder);
        }
        if refuses {
            case.told.refuses.store(true, Ordering::SeqCst);
            let _part = case.starts();
            case.daemon.within("the part says it", || {
                passes(&clock);
                case.daemon.diagnosed().contains("cut an interrupt")
            });
            assert_eq!(kept(&case), 2, "{of}");
            case.told.refuses.store(false, Ordering::SeqCst);
        }
        let part = case.starts();
        case.daemon.within("none is kept", || {
            passes(&clock);
            kept(&case) == 0
        });
        drop(part);
        let latest = of_kind(&case.daemon, "session.interrupted");
        let latest = latest.iter().map(|event| event.id).max();
        let expected: Vec<_> = (latest.filter(|_| runs).into_iter())
            .map(|event| (event, Became::Cut))
            .collect();
        assert_eq!(told(&case), expected, "{of}");
        assert!(!answered_interrupt(&case.folder), "{of}: it is sent late");
    }
}

/// The daemon ended between the file of an interrupt and its record, so the log does not hold it: the person is told of
/// the one before it.
#[test]
fn an_interrupt_that_was_not_recorded_hides_none_that_was() {
    let mut case = Case::new("launched-part-unrecorded", false);
    cut(&case, 1);
    let far = Timestamp::from_unix_millis(4_102_444_800_000).expect("a time");
    let unrecorded = EventId::new(far, [1; RANDOM_BYTES]);
    let bytes = serde_json::to_vec(&unrecorded).expect("JSON");
    std::fs::write(case.folder.join(INTERRUPTS).join("last.json"), bytes).expect("a file");
    is_told_by_the_next_start(&mut case, "one is not recorded");
}

/// A later interrupt, which arrived or of which the person was told, leaves nothing to say of one that the end of the
/// daemon before cut, also where the log did not take the word of that one first.
#[test]
fn a_later_interrupt_takes_the_place_of_one_that_the_end_of_a_daemon_cut() {
    for (arrives, refused) in [(true, false), (false, false), (true, true)] {
        let mut case = Case::new("launched-part-interrupt-later", false);
        cut(&case, 1);
        if arrives {
            case.answers();
        }
        let clock = case.by_hand();
        let part = case.starts_within(ACT_MOST);
        if refused {
            case.told.refuses.store(true, Ordering::SeqCst);
            case.daemon.within("the first is not told", || {
                passes(&clock);
                case.daemon.diagnosed().contains("cut an interrupt")
            });
            case.told.refuses.store(false, Ordering::SeqCst);
        }
        interrupts(&case, &part);
        case.daemon.within("neither is kept", || kept(&case) == 0);
        for _ in 0..60 {
            passes(&clock);
        }
        case.asks(&part, "sessions.stop", &serde_json::json!({}));
        case.answers();
        case.daemon.within("the session is let go", || {
            passes(&clock);
            part.held().is_empty()
        });
        let arrived = case.told.arrived.lock().expect("the list").clone();
        let (is, not) = (vec![last(&case)], vec![(last(&case), Became::NotSent)]);
        let expected = if arrives {
            (is, Vec::new())
        } else {
            (Vec::new(), not)
        };
        assert_eq!((arrived, told(&case)), expected, "{arrives}");
    }
}

/// The end of a session takes away what is kept of its interrupts, and an interrupt whose file the disk does not take is
/// done all the same.
#[test]
fn what_is_kept_of_an_interrupt_goes_with_the_session_and_holds_none_up() {
    let case = Case::new("launched-part-interrupt-file", false);
    cut(&case, 1);
    case.answers();
    let part = case.starts();
    case.stops(&part);
    case.lets_go(&part);
    assert!(!case.folder.join(INTERRUPTS).exists());

    let case = Case::new("launched-part-interrupt-full", false);
    std::fs::write(case.folder.join(INTERRUPTS), "").expect("a file in its place");
    case.answers();
    let part = case.starts_within(ACT_MOST);
    interrupts(&case, &part);
    case.daemon.within("it arrives", || {
        *case.told.arrived.lock().expect("the list") == [last(&case)]
    });
}
