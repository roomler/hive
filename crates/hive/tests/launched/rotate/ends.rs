//! How the session before ends for the next one of its agent, and what becomes of both where it does not.

use hive::daemon::inbox::unstopped::{Harness, NotStopped};

use super::super::unstopped::Told;
use super::*;

/// A session that its rotation ended, or its rest, ended once, as rotated and by who had it ended. That end stands in the
/// log and in the tree, also where the daemon ended between the record and the stop, and where the harness told another
/// end of its own as it was stopped.
#[test]
fn a_session_that_was_rotated_ends_as_rotated_by_who_rotated_it() {
    for rests in [false, true] {
        for case in ["at once", "at the next start", "as it closes"] {
            let home = Home::new("launched-rotate-ends").expect("a folder");
            let _ends = Ends(home.folder().to_owned());
            let kit = installed(home.folder());
            let (daemon, mut part, before, folder) = began(&home, &kit);
            let held = (case != "at once").then(|| EndHeld::before(&folder));
            let of = place(&daemon, None);
            let by = if rests {
                a_rule()
            } else {
                Actor::Person { person: person() }
            };
            let rotating = Rotating {
                actor: by.clone(),
                ..onward(&daemon, of)
            };
            let taken = if rests {
                rest_then(&daemon, &part, rotating, |_| ())
            } else {
                rotate(&daemon, &part, &kit, rotating).map(|_| ())
            };
            taken.unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
            let rotated = (EndCause::Rotated {}, Some(by));
            let mut ends = vec![rotated.clone()];
            if let Some(held) = &held {
                held.is_asked(&daemon);
                if case == "as it closes" {
                    let reason = r#","reason":"other""#;
                    hook(&daemon, &part, &id_in(&folder), "SessionEnd", reason);
                    ends.extend([(EndCause::Closed {}, None), rotated]);
                    held.lets_go();
                } else {
                    drop(part);
                    std::fs::write(folder.join(REACH), &held.own).expect("the keeper answers");
                    part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
                    daemon.start(&mut part);
                }
            }
            daemon.within("the session is let go", || {
                !part.held().contains(&before) && left_launching(home.folder()) == 0
            });
            assert_eq!(ends_of(&daemon, before), ends, "{case}, {rests}");
            assert_eq!(
                stands(&daemon, of),
                Some(EndCause::Rotated {}),
                "{case}, {rests}"
            );
        }
    }
}

/// A writer whose jobs of the thread that hears how a harness ended wait for a while.
struct HeardLate {
    memory: Arc<Memory>,
    waits: AtomicBool,
}

impl Write for HeardLate {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let hears = std::thread::current().name() == Some("hive-launched-ends");
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        while hears && self.waits.load(Ordering::SeqCst) && !deadline.passed() {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// A stop of the person after the rotation is what the end of the session is, also where the clock was set back since, so
/// that the end by the rotation has a later time, where the harness told another end as it was stopped, and where the
/// thread of the session is done before the one that hears how the harness ended.
#[test]
fn a_stop_of_the_person_stands_over_the_rotation_before_it() {
    for case in [
        "at once",
        "the clock was set back",
        "as it closes",
        "its end is heard late",
    ] {
        let home = Home::new("launched-rotate-stop-over").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, mut part, before, folder) = began(&home, &kit);
        if case == "the clock was set back" {
            an_hour_later(&daemon);
        }
        let late = Arc::new(HeardLate {
            memory: Arc::clone(&daemon.memory),
            waits: AtomicBool::new(true),
        });
        if case == "its end is heard late" {
            drop(part);
            daemon.writer = Arc::clone(&late) as Arc<dyn Write>;
            part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut part);
            daemon.within("the session is taken up", || part.held() == [before]);
        }
        let held = EndHeld::before(&folder);
        let of = place(&daemon, None);
        let rotating = Rotating {
            actor: a_rule(),
            ..onward(&daemon, of)
        };
        rest_then(&daemon, &part, rotating, |_| ())
            .unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
        held.is_asked(&daemon);
        daemon
            .ask(&part, "sessions.stop", Some(before), &serde_json::json!({}))
            .unwrap_or_else(|answer| panic!("the stop is refused: {}", words_of(&answer)));
        if case == "as it closes" {
            let reason = r#","reason":"other""#;
            hook(&daemon, &part, &id_in(&folder), "SessionEnd", reason);
        }
        held.lets_go();
        daemon.within("the session is let go", || part.held().is_empty());
        late.waits.store(false, Ordering::SeqCst);
        assert_eq!(stands(&daemon, of), Some(EndCause::Stopped {}), "{case}");
        let by = Some(Actor::Person { person: person() });
        let last = ends_of(&daemon, before).pop();
        assert_eq!(last, Some((EndCause::Stopped {}, by)), "{case}");
    }
}

/// From the moment at which the keeper is asked to end a session no prompt is taken, whatever it is ended for: the harness
/// would be given it and end, and the next session would know nothing of it. The words name the session in which the agent
/// goes on. A prompt that was checked before that moment is refused as it is recorded, also once the session was let go.
#[test]
fn a_prompt_is_refused_from_the_moment_at_which_the_keeper_is_asked_for_the_end() {
    for ended_by in ["a rotation", "its rest", "a stop"] {
        let home = Home::new("launched-rotate-ending").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, before, folder) = began(&home, &kit);
        let prompts = || recording(&part, "sessions.prompt", Some(before), &text(COUNT));
        let [checked, slower] = [(), ()].map(|()| {
            prompts()
                .unwrap_or_else(|answer| panic!("the prompt is refused: {}", words_of(&answer)))
        });
        let held = EndHeld::before(&folder);
        let rotating = onward(&daemon, place(&daemon, None));
        let ended = match ended_by {
            "a rotation" => rotate(&daemon, &part, &kit, rotating).map(Some),
            "its rest" => rest_then(&daemon, &part, rotating, |_| ()).map(|()| None),
            _ => {
                let nothing = serde_json::json!({});
                let stopped = daemon.ask(&part, "sessions.stop", Some(before), &nothing);
                stopped.map(|_| None)
            }
        };
        let next = ended.unwrap_or_else(|answer| panic!("{ended_by}: {}", words_of(&answer)));
        held.is_asked(&daemon);
        let asked_anew = prompts().map(|_| ());
        for refused in [asked_anew, recorded_then(&daemon, checked, |_| ())] {
            let refused = refused.expect_err("the prompt would be lost");
            let words = words_of(&refused);
            assert_eq!(refused.status, 422, "{ended_by}: {words}");
            assert!(words.contains("is being ended"), "{ended_by}: {words}");
            let names = |next: SessionId| words.contains(&format!("goes on in the session {next}"));
            assert!(next.is_none_or(names), "{ended_by}: {words}");
        }
        assert_eq!(recorded(&daemon, "session.prompted"), 0, "{ended_by}");
        held.lets_go();
        daemon.within("the session is let go", || {
            part.held() == next.as_slice() && left_launching(home.folder()) == 0
        });
        let refused = recorded_then(&daemon, slower, |_| ()).expect_err("nobody would be given it");
        let words = words_of(&refused);
        assert!(words.contains("has ended"), "{ended_by}: {words}");
        assert_eq!(recorded(&daemon, "session.prompted"), 0, "{ended_by}");
        assert!(!daemon.diagnosed().contains("is not sent"), "{ended_by}");
    }
}

/// Where a try to end the session before fails and its harness runs, the rotation is over at once: the hub is told, as of
/// any stop, which takes the end back and asks the person, and the next session does not begin. The session takes prompts
/// again, and what the person was told goes with the first one of theirs. What becomes of the stop is in `given_up.rs`.
#[test]
fn a_session_before_that_does_not_stop_goes_on_and_the_next_one_is_given_up_at_once() {
    let home = Home::new("launched-rotate-runs-on").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, part, before, folder) = began(&home, &kit);
    drop(part);
    let told = Told::before(&daemon.memory, false);
    daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
    let mut part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut part);
    daemon.within("the session is taken up", || part.held() == [before]);
    let own = busy_keeper(&folder);
    let of = place(&daemon, None);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, of))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    let ended = of_kind(&daemon, "session.ended").remove(0).id;
    daemon.within("the next session is said not to begin", || {
        !ends_of(&daemon, next).is_empty() && left_launching(home.folder()) == 0
    });
    assert_eq!(ends_of(&daemon, next), [(EndCause::Lost {}, None)]);
    let words = format!(
        "the launch of the session {next} is not sent: the session before it was not ended, and runs on or may"
    );
    daemon.within("why is said", || daemon.diagnosed().contains(&words));
    daemon.within("the end is taken back", || stands(&daemon, of).is_none());
    let found = told.of.lock().expect("the list").clone();
    assert!(
        matches!(found[..], [NotStopped { session, stop, harness: Harness::Runs(_), .. }] if (session, stop) == (before, ended)),
        "{found:?}"
    );
    daemon
        .ask(&part, "sessions.prompt", Some(before), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", words_of(&answer)));
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    let prompt = of_kind(&daemon, "session.prompted").remove(0).id;
    assert!(told.over.lock().expect("the list").contains(&prompt));
    assert_eq!(part.held(), [before]);
    assert!(run_ends(&daemon).is_empty());
}

/// The next session waits for what becomes of the one before, and not for ever: a stop that is left to the next start of
/// the daemon gives it up, and so do its own looks where nothing comes of a keeper that holds the ask.
#[test]
fn a_next_session_waits_no_longer_than_its_bound() {
    for (is_left, words) in [
        (
            true,
            "the stop of the session before it is left to the next start of the daemon",
        ),
        (false, "the session before it is not stopped"),
    ] {
        let home = Home::new("launched-rotate-bound").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, before, folder) = began(&home, &kit);
        drop(part);
        let tree = std::fs::read(folder.join(TREE)).expect("the record of its tree");
        if is_left {
            harness_seems_gone(&folder);
        }
        let mut part = part_into(home.folder(), &kit, Arc::new(Taken::default()), 1_000);
        daemon.start(&mut part);
        daemon.within("the session is taken up", || part.held() == [before]);
        let (held, own) = if is_left {
            (None, Some(busy_keeper(&folder)))
        } else {
            (Some(EndHeld::before(&folder)), None)
        };
        let next = rotate(&daemon, &part, &kit, onward(&daemon, place(&daemon, None)))
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        daemon.within("the next session is said not to begin", || {
            !ends_of(&daemon, next).is_empty() && left_launching(home.folder()) == 0
        });
        let words = format!("the launch of the session {next} is not sent: {words}");
        daemon.within("why is said", || daemon.diagnosed().contains(&words));
        assert_eq!(part.held(), [before]);
        if !is_left {
            // The keeper holds the ask still, and nobody is sent on to the session that does not begin.
            let prompted = daemon.ask(&part, "sessions.prompt", Some(before), &text(COUNT));
            let words = words_of(&prompted.expect_err("the session is being ended"));
            assert!(words.contains("is being ended"), "{words}");
            assert!(!words.contains(&next.to_string()), "{words}");
            let stopped = daemon.ask(&part, "sessions.stop", Some(next), &serde_json::json!({}));
            stopped.expect_err("there is nothing to stop");
            assert_eq!(ends_of(&daemon, next), [(EndCause::Lost {}, None)]);
        }
        // What the end of the test ends its session by.
        std::fs::write(folder.join(TREE), tree).expect("the record of its tree");
        if let Some(own) = own.or_else(|| held.as_ref().map(|held| held.own.clone())) {
            std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        }
    }
}

/// The person may stop the next session while it waits for the one before to leave its folder: it does not begin then, and
/// its end is theirs. It takes nothing else before it began, and says for which session it waits.
#[test]
fn a_stop_of_the_next_session_while_it_waits_has_it_not_begin() {
    let home = Home::new("launched-rotate-waits").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = began(&home, &kit);
    let held = EndHeld::before(&folder);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, place(&daemon, None)))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    held.is_asked(&daemon);
    let nothing = serde_json::json!({});
    for (route, body) in [
        ("sessions.prompt", &text(COUNT)),
        ("sessions.interrupt", &nothing),
    ] {
        let refused = recording(&part, route, Some(next), body).map(|_| ());
        let refused = refused.expect_err("it has not begun");
        let words = words_of(&refused);
        assert_eq!(refused.status, 422, "{route}: {words}");
        let waits = format!("it waits until the session {before} has ended");
        assert!(words.contains(&waits), "{route}: {words}");
    }
    let stops = || {
        recording(&part, "sessions.stop", Some(next), &nothing)
            .unwrap_or_else(|answer| panic!("the stop is refused: {}", words_of(&answer)))
    };
    let second = stops();
    recorded_then(&daemon, stops(), |_| ())
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", words_of(&answer)));
    // It is given up by then, and a second end of it would say nothing.
    let refused = recorded_then(&daemon, second, |_| ()).expect_err("it is given up");
    assert!(words_of(&refused).contains("was given up"));
    held.lets_go();
    daemon.within("both are over", || {
        part.held().is_empty() && left_launching(home.folder()) == 0
    });
    let by = Some(Actor::Person { person: person() });
    assert_eq!(ends_of(&daemon, next), [(EndCause::Stopped {}, by)]);
    assert_eq!(
        folder_of(home.folder(), next),
        None,
        "it began all the same"
    );
    daemon.within("why is said", || {
        (daemon.diagnosed()).contains("it was stopped before it began")
    });
    assert!(run_ends(&daemon).is_empty());
}

/// Where no next session may begin any more as the keeper is about to be asked for the end, since steer went off or another
/// version of the harness is there, the rotation is taken back: the session goes on, and its agent is not left with none.
#[test]
fn a_rotation_is_taken_back_where_no_session_may_begin_any_more() {
    for (by_steer, rests) in [(true, false), (true, true), (false, false)] {
        let case = format!("steer: {by_steer}, rests: {rests}");
        let home = Home::new("launched-rotate-taken-back").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, before, folder) = began(&home, &kit);
        let lets = Letting::new(Some(true));
        part.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        // The end that is taken back stands a hundred years ahead, as where the clock was set back since: the daemon of the
        // test goes by that of the system.
        hours_later(&daemon, 100 * 365 * 24);
        let of = place(&daemon, None);
        let changes = |_: &mut dyn Deciding| {
            if by_steer {
                lets.says(Some(false));
            } else {
                let updated = Installed::at(kit.clone()).install(Some("9.9.9"));
                updated.expect("another version is installed");
            }
        };
        let rotating = onward(&daemon, of);
        let next = if rests {
            rest_then(&daemon, &part, rotating, changes).map(|()| None)
        } else {
            rotate_then(&daemon, &part, &kit, rotating, changes).map(Some)
        };
        let next = next.unwrap_or_else(|answer| panic!("{case}: {}", words_of(&answer)));
        daemon.within("the rotation is taken back", || {
            left_pending(&folder) == 0 && left_launching(home.folder()) == 0
        });
        let words = format!(
            "the rotation of the session {before} is taken back before its keeper was asked to end it"
        );
        daemon.within(&case, || daemon.diagnosed().contains(&words));
        assert_eq!(stands(&daemon, of), None, "{case}");
        assert_eq!(part.held(), [before], "{case}");
        assert!(folder.join(REACH).exists(), "{case}");
        if let Some(next) = next {
            assert_eq!(ends_of(&daemon, next), [(EndCause::Lost {}, None)]);
            let words = format!("{next} is not sent: the rotation was taken back");
            daemon.within(&case, || daemon.diagnosed().contains(&words));
        }
        // It takes the next prompt as if nothing had been.
        lets.says(Some(true));
        daemon
            .ask(&part, "sessions.prompt", Some(before), &text(COUNT))
            .unwrap_or_else(|answer| panic!("{case}: {}", words_of(&answer)));
        daemon.within("the prompt reaches the session", || {
            replays(&folder, COUNT) == 1
        });
    }
}

/// What ends a session hangs on no setting. A stop of the person is done while steer is off, also one after a rotation that
/// would be taken back else, and a session whose harness is gone is let go as rotated: nothing of it goes on.
#[test]
fn what_the_person_stops_ends_also_while_no_session_may_begin() {
    for case in [
        "a stop",
        "a stop after a rotation",
        "a harness that is gone",
    ] {
        let home = Home::new("launched-rotate-steer-off").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, mut part, before, folder) = began(&home, &kit);
        if case == "a harness that is gone" {
            drop(part);
            harness_seems_gone(&folder);
            part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut part);
            daemon.within("the session is taken up", || part.held() == [before]);
        }
        let lets = Letting::new(Some(true));
        part.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        let of = place(&daemon, None);
        let stop = recording(&part, "sessions.stop", Some(before), &serde_json::json!({}));
        let stop = stop.unwrap_or_else(|answer| panic!("{case}: {}", words_of(&answer)));
        let taken = if case == "a stop" {
            recorded_then(&daemon, stop, |_| lets.says(Some(false)))
        } else {
            let stops = (case == "a stop after a rotation").then_some(stop);
            let rotating = onward(&daemon, of);
            let rotated = rotate_then(&daemon, &part, &kit, rotating, |deciding| {
                lets.says(Some(false));
                if let Some(stop) = stops {
                    a_while();
                    assert!(matches!(
                        stop.record(deciding),
                        Ok(Decided::Recorded { .. })
                    ));
                }
            });
            rotated.map(|_| ())
        };
        taken.unwrap_or_else(|answer| panic!("{case}: {}", words_of(&answer)));
        daemon.within("the session is let go", || {
            part.held().is_empty() && left_launching(home.folder()) == 0
        });
        let cause = if case == "a harness that is gone" {
            EndCause::Rotated {}
        } else {
            EndCause::Stopped {}
        };
        assert_eq!(stands(&daemon, of), Some(cause), "{case}");
        assert!(!daemon.diagnosed().contains("is taken back"), "{case}");
    }
}
