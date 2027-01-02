//! The words and the ids of the items about a stop. What the hub writes is held in `hub/inboxed/unstopped.rs`.

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::id::{NodeId, PersonId, RANDOM_BYTES};
use hive_store::blobs::clean::Clean;
use hive_store::contract::{MemoryStore, StoreId};

use super::*;

/// The kinds and the times of what is written of a stop whose harness was found as `harness`, five milliseconds after
/// the start of the case, where `ends` is what the log says of the ends of its session.
fn written(harness: Harness, ends: &Ends) -> Vec<(String, i64)> {
    let ((session, stop), start) = (of(1), Timestamp::MIN);
    let clock = SimulatedClock::new(start);
    clock.advance(Duration::from_millis(5).expect("a duration"));
    let around = Around {
        node: NodeId::new(start, [3; RANDOM_BYTES]),
        clock: &clock,
        entropy: &SeededEntropy::new(3),
        sanitizer: &Clean,
    };
    let not_stopped = NotStopped {
        session,
        run: RunId::new(start, [4; RANDOM_BYTES]),
        agent: AgentId::new(start, [5; RANDOM_BYTES]),
        stop,
        harness,
    };
    let store = StoreId::new(hive_core::clock::Draw::given(start, [6; RANDOM_BYTES]));
    let mut store = MemoryStore::new(store);
    let inbox = Inbox::new();
    let events = told(not_stopped, (ends, &inbox), (true, &mut store), &around);
    (events.expect("the events are made").iter())
        .map(|event| {
            let at = event.at.unix_millis() - start.unix_millis();
            let event = serde_json::to_value(event).expect("JSON");
            (event["kind"].as_str().expect("a kind").to_owned(), at)
        })
        .collect()
}

/// An end that stands is taken back also where the inbox does not know of it, and one that a clock set back since left
/// ahead of the time as well. Where no end stands, nothing is.
#[test]
fn an_end_that_stands_is_taken_back_after_its_time() {
    let ends = |stands, last: i64| Ends {
        launched: true,
        stops: vec![(of(1).1, Asked::Stop)],
        interrupts: Vec::new(),
        stands,
        last: Timestamp::from_unix_millis(Timestamp::MIN.unix_millis() + last).ok(),
        end: None,
    };
    let (resumed, raised) = ("session.resumed", "needs_you.raised");
    let runs = Harness::Runs(4321);
    let of = |found: &[(&str, i64)]| -> Vec<(String, i64)> {
        (found.iter().map(|(kind, at)| ((*kind).to_owned(), *at))).collect()
    };
    assert_eq!(
        written(runs, &ends(true, 0)),
        of(&[(resumed, 5), (raised, 5)])
    );
    assert_eq!(
        written(runs, &ends(true, 90)),
        of(&[(resumed, 91), (raised, 91)])
    );
    assert_eq!(written(runs, &ends(false, 0)), of(&[(raised, 5)]));
    let unknown = Harness::Unknown(Some(4321));
    assert_eq!(written(unknown, &ends(true, 0)), of(&[(raised, 5)]));
}

fn of(n: u8) -> (SessionId, EventId) {
    (
        SessionId::new(Timestamp::MIN, [n; RANDOM_BYTES]),
        EventId::new(Timestamp::MIN, [n; RANDOM_BYTES]),
    )
}

/// The question names the session, the process and one command of the system on which the daemon runs, which stands alone
/// on its last line. Where Hive does not know, it does not say that the harness runs.
#[test]
fn a_question_names_the_process_and_the_command_that_ends_it() {
    let (session, _) = of(1);
    for (on_windows, command) in [
        (true, "taskkill -F -T -PID 4321"),
        (false, "kill -s KILL -- -4321"),
    ] {
        let question = |harness| question(session, Asked::Stop, harness, on_windows);
        let runs = question(Harness::Runs(4321));
        assert!(runs.contains("still runs, as the process 4321"), "{runs}");
        let unknown = question(Harness::Unknown(Some(4321)));
        for words in [&runs, &unknown] {
            assert_eq!(words.lines().last(), Some(command), "{words}");
            assert!(words.contains(&session.to_string()), "{words}");
        }
        for harness in [Harness::Unknown(Some(4321)), Harness::Unknown(None)] {
            let words = question(harness);
            assert!(
                words.contains("does not know whether it still runs"),
                "{words}"
            );
            assert!(!words.contains("its harness still runs"), "{words}");
            assert!(words.contains(&session.to_string()), "{words}");
        }
    }
}

/// The question says who asked for the end, and that no new session begins where the agent was to go on in one. An end
/// that no command of Hive asked for is none.
#[test]
fn a_question_says_who_asked_for_the_end_and_what_becomes_of_the_agent() {
    let (session, _) = of(1);
    let person = Actor::Person {
        person: PersonId::new(Timestamp::MIN, [9; RANDOM_BYTES]),
    };
    let rule = Actor::Rule {
        rule: "rotation".parse().expect("the name of a rule"),
        project: None,
    };
    for (cause, actor, begins, no_new) in [
        (
            EndCause::Stopped {},
            &person,
            "You stopped the session",
            false,
        ),
        (EndCause::Rotated {}, &person, "You had the session", true),
        (EndCause::Rotated {}, &rule, "A rule had the session", true),
    ] {
        let asked = Asked::of(cause, Some(actor)).expect("a command of Hive");
        for harness in [
            Harness::Runs(4321),
            Harness::Unknown(Some(4321)),
            Harness::Unknown(None),
        ] {
            let words = question(session, asked, harness, true);
            assert!(words.starts_with(&format!("{begins} {session}")), "{words}");
            assert_eq!(words.contains("No new session begins."), no_new, "{words}");
        }
    }
    for (actor, begins) in [
        (&person, "You had the session"),
        (&rule, "A rule had the session"),
    ] {
        let asked = Asked::of(EndCause::Rotated {}, Some(actor)).expect("a command of Hive");
        let runs = question(session, asked, Harness::Runs(4321), true);
        for part in [begins, "Hive gave that up, so the session goes on."] {
            assert!(runs.contains(part), "{part}: {runs}");
        }
        for part in ["every minute", "by hand", "taskkill"] {
            assert!(!runs.contains(part), "{part}: {runs}");
        }
        let late = question(session, asked, Harness::EndedLate, true);
        for part in [
            begins,
            "ended after that all the same",
            "No new session began",
        ] {
            assert!(late.contains(part), "{part}: {late}");
        }
        for found in Found::ALL {
            assert!(!asked.seen(found).contains("trying to stop"), "{found:?}");
        }
    }
    for cause in [EndCause::Closed {}, EndCause::Lost {}] {
        assert_eq!(Asked::of(cause, Some(&person)), None, "{cause:?}");
    }
}

/// A process that can be no harness is none, on whichever system the daemon runs.
#[test]
fn a_process_that_can_be_no_harness_is_unknown() {
    for process in [0, 1, std::process::id(), 1 << 31, u32::MAX] {
        for harness in [Harness::Runs(process), Harness::Unknown(Some(process))] {
            assert_eq!(harness.checked(), Harness::Unknown(None), "{harness:?}");
        }
    }
    let last = i32::MAX.unsigned_abs();
    for harness in [
        Harness::Runs(last),
        Harness::Unknown(Some(last)),
        Harness::Unknown(None),
    ] {
        assert_eq!(harness.checked(), harness);
    }
}

/// The command of the item ends the process with what it started, in each shell of this node in which a person may
/// type it.
#[test]
fn the_command_that_a_question_names_ends_a_tree_in_each_shell() {
    use std::io::Read as _;
    use std::process::{Command, Stdio};

    let shells: &[&[&str]] = if cfg!(windows) {
        &[
            &["cmd", "/D", "/C"],
            &["powershell", "-NoProfile", "-Command"],
        ]
    } else {
        &[
            &["sh", "-c"],
            &["bash", "-c"],
            &["zsh", "-c"],
            &["dash", "-c"],
        ]
    };
    let mut ran = 0;
    for shell in shells {
        // A process that waits for its input, with a child that waits for the same: both hold the output open.
        let mut waits = if cfg!(windows) {
            let mut waits = Command::new("cmd");
            waits.args(["/D", "/C", "cmd /D /C set /p x= & set /p y="]);
            waits
        } else {
            let mut waits = Command::new("sh");
            waits.args(["-c", "sh -c 'read x' <&0 & read y; wait"]);
            waits
        };
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut waits, 0);
        let mut waits = waits
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("a process that waits");
        let command = by_hand(waits.id(), cfg!(windows));
        let typed = Command::new(shell[0])
            .args(&shell[1..])
            .arg(&command)
            .stdin(Stdio::null())
            .output();
        let Ok(typed) = typed else {
            // This node has no such shell.
            waits.kill().expect("it ends");
            waits.wait().expect("it ended");
            continue;
        };
        ran += 1;
        if !typed.status.success() {
            waits.kill().expect("it ends");
        }
        let said = String::from_utf8_lossy(&typed.stderr);
        assert!(typed.status.success(), "{shell:?}: {command}: {said}");
        // The output ends once the last of the two is gone, while the input is still open.
        let mut told = String::new();
        let mut output = waits.stdout.take().expect("its output");
        output.read_to_string(&mut told).expect("its output ends");
        waits.wait().expect("it ended");
    }
    assert!(ran > 0, "this node has none of the shells");
}

/// Each telling of a stop has an id of its own, whoever makes it again.
#[test]
fn the_id_of_an_item_is_that_of_its_stop_its_sort_and_its_number() {
    let ((session, stop), (_, later)) = (of(1), of(2));
    let mut ids = Vec::new();
    for stop in [stop, later] {
        for found in Found::ALL {
            for number in [0, 1] {
                let id = item_of(session, stop, found, number).expect("an id");
                assert!(!ids.contains(&id));
                ids.push(id);
            }
        }
    }
    assert_eq!(item_of(session, stop, Found::Runs, 0), Some(ids[0]));
}
