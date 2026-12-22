//! The carrier: Roomler's command line, held against the fake carrier, which answers in its words
//! and runs each command on this computer.

use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};

use super::{LIMIT, device, fixtures, shell_here, world as make_world};
use crate::nodes::carrier::bounded;
use crate::nodes::carrier::fake::{self, Fault, Planned, WORLD_VAR, World};
use crate::nodes::carrier::roomler::{self, Roomler, WORDS, answer_wait, failure_of};
use crate::nodes::carrier::{Carrier, Failure, MARGIN, PAUSES, Ran, Sent, TRIES, Target, send};
use crate::nodes::landscape::CarrierSettings;
use crate::runner::home::Home;

/// The node of the tests, an invented name.
const NODE: &str = "box-e";

/// The limit of a command of a test.
const STEP: Duration = Duration::from_secs(60);

/// The target of the tests, in the shell of this computer.
fn target() -> Target<'static> {
    Target {
        name: NODE,
        shell: shell_here(),
    }
}

/// The node of the tests, online.
fn one_node() -> Value {
    json!([device(NODE, true)])
}

/// A fault of the node of the tests for its `count`th command.
fn fault(count: u32, fault: Fault) -> Planned {
    Planned {
        node: NODE.to_owned(),
        count,
        fault,
    }
}

/// Sends `command` with a pause that waits for nothing and notes each wait it was given.
fn send_noted(carrier: &dyn Carrier, command: &str) -> (Sent, Vec<Duration>) {
    let paused = Mutex::new(Vec::new());
    let sent = send(carrier, &target(), command, STEP, &|wait| {
        paused
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(wait);
    });
    (sent, paused.into_inner().unwrap_or_default())
}

/// What the fake answered each command of its journal.
fn answers(world: &World) -> Vec<String> {
    world
        .journal()
        .expect("the journal reads")
        .into_iter()
        .filter(|got| got.verb == "exec")
        .map(|got| got.answer)
        .collect()
}

/// A fixture of the carrier's answers.
fn fixture(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).expect("the fixture reads")
}

/// The carrier lists every page of its nodes, a hundred to a page, and reads every name, address
/// and flag of each, a key that a newer carrier adds and a `null` among them.
#[test]
fn the_carrier_lists_every_page_of_devices() {
    let names: Vec<String> = (1..=230).map(|n| format!("node-{n:03}")).collect();
    let devices: Vec<Value> = names.iter().map(|name| device(name, true)).collect();
    let (_home, world, carrier) = make_world("carrier-list", &json!(devices), &[]);
    let listed = carrier.devices().expect("the nodes are listed");
    let got: Vec<&str> = listed.iter().map(|device| device.name.as_str()).collect();
    assert_eq!(got, names, "every node, in the carrier's order");
    let pages: Vec<Vec<String>> = world
        .journal()
        .expect("the journal reads")
        .into_iter()
        .filter(|got| got.verb == "devices")
        .map(|got| got.words)
        .collect();
    assert_eq!(pages.len(), 3, "three pages of a hundred: {pages:?}");
    for (n, words) in pages.iter().enumerate() {
        let page = (n + 1).to_string();
        assert!(
            words
                .windows(2)
                .any(|pair| pair[0] == "--page" && pair[1] == page)
                && words
                    .windows(2)
                    .any(|pair| pair[0] == "--per-page" && pair[1] == "100")
                && words.contains(&"--json".to_owned()),
            "{words:?}"
        );
    }

    let (page, pages) = Roomler::read_devices(&fixture("devices.json")).expect("the page reads");
    assert_eq!(pages, 1);
    let laptop = &page[0];
    assert_eq!(
        (
            laptop.name.as_str(),
            laptop.os.as_str(),
            laptop.online,
            laptop.this
        ),
        ("laptop-a", "windows", true, true)
    );
    for alias in [
        "Laptop A",
        "192.0.2.11",
        "laptop-a.mesh.example",
        "0a1b2c3d4e5f",
    ] {
        assert!(
            laptop.aliases.contains(&alias.to_owned()),
            "{alias}: {:?}",
            laptop.aliases
        );
    }
    assert_eq!(laptop.tags, ["hive-test", "daily"]);
    assert!(!page[1].online && !page[1].this);
    assert!(page[2].tags.is_empty() && page[2].aliases.is_empty());

    let (_home, _world, carrier) = make_world(
        "carrier-list-down",
        &json!(devices),
        &[Planned {
            node: String::new(),
            count: 1,
            fault: Fault::NoService,
        }],
    );
    assert!(
        matches!(carrier.devices(), Err(Failure::NoService(_))),
        "a carrier whose service is down lists nothing"
    );
}

/// A command that ran is its answer, with its exit code, its output and its errors, whatever its
/// code: a code other than 0 is no failure of the carrier. The command reached the node as one
/// word after `--`, for the shell of the target, with the limit of the step.
#[test]
fn a_command_runs_and_its_code_is_the_answer_not_a_failure() {
    let (_home, world, carrier) = make_world("carrier-runs", &one_node(), &[]);
    let failed = carrier
        .run(&target(), "echo hello; exit 3", STEP)
        .expect("the command ran");
    assert_eq!(failed.code, 3, "{failed:?}");
    assert!(failed.output.contains("hello"), "{failed:?}");
    assert!(!failed.truncated);
    let passed = carrier.run(&target(), "echo passed", STEP).expect("ran");
    assert_eq!(passed.code, 0, "{passed:?}");
    let journal = world.journal().expect("the journal reads");
    assert_eq!(journal.len(), 2);
    for got in &journal {
        assert_eq!(got.shell, shell_here().name());
        assert_eq!(got.timeout, STEP.as_secs());
        assert_eq!(got.words.len(), 1, "one word after --: {:?}", got.words);
        assert_eq!(got.answer, "ran");
    }
    assert_eq!(journal[0].words[0], "echo hello; exit 3");

    let ran = Roomler::read_exec(&fixture("exec-failed.json"), Some(3), "").expect("it ran");
    assert_eq!(
        ran,
        Ran {
            code: 3,
            output: String::new(),
            errors: "tar: not found\n".to_owned(),
            truncated: false,
            took_ms: 38,
        }
    );
    assert_eq!(
        Roomler::read_exec(&fixture("exec-ran.json"), Some(0), "").map(|ran| ran.code),
        Ok(0)
    );
}

/// Each fault that the fake plays is read as the failure that it names, and a node that is not
/// online or not known is offline.
#[test]
fn each_fault_of_the_fake_is_the_failure_it_names() {
    let big = if cfg!(windows) {
        "'x' * 4096"
    } else {
        "head -c 4096 /dev/zero | tr '\\0' x"
    };
    for planned in Fault::ALL {
        if planned == Fault::Stall {
            continue;
        }
        let (_home, world, carrier) =
            make_world("carrier-fault", &one_node(), &[fault(1, planned)]);
        let answer = carrier.run(&target(), big, STEP);
        let right = match planned {
            Fault::NoService => matches!(answer, Err(Failure::NoService(_))),
            Fault::Offline => answer == Err(Failure::Offline),
            Fault::Busy => answer == Err(Failure::Busy),
            Fault::Refused => matches!(answer, Err(Failure::Refused(_))),
            Fault::TimedOut => answer == Err(Failure::TimedOut),
            Fault::Garbled => matches!(answer, Err(Failure::Unread(_))),
            Fault::Truncate => {
                matches!(&answer, Ok(ran) if ran.truncated && ran.code == 0 && ran.output.len() <= fake::TRUNCATE_AT)
            }
            Fault::Stall => false,
        };
        assert!(right, "{planned:?} was answered {answer:?}");
        assert_eq!(answers(&world), [planned.name()]);
    }
    let devices = json!([device(NODE, false)]);
    let (_home, world, carrier) = make_world("carrier-offline", &devices, &[]);
    assert_eq!(
        carrier.run(&target(), "echo hi", STEP),
        Err(Failure::Offline)
    );
    let (_home, _world, unknown) = make_world("carrier-unknown", &json!([]), &[]);
    assert_eq!(
        unknown.run(&target(), "echo hi", STEP),
        Err(Failure::Offline)
    );
    assert_eq!(answers(&world), ["offline"]);
}

/// A failure that passes, after which the command did not reach the node, is tried again, a pause
/// of each of `PAUSES` apart, three times in all and no more. Any other is tried once.
#[test]
fn a_failure_that_passes_is_tried_three_times_and_no_more() {
    let faults: Vec<Planned> = (1..=5).map(|count| fault(count, Fault::Busy)).collect();
    let (_home, world, carrier) = make_world("carrier-tries", &one_node(), &faults);
    let (sent, paused) = send_noted(&carrier, "echo hi");
    assert_eq!(sent.answer, Err(Failure::Busy));
    assert_eq!(sent.tries, TRIES);
    assert_eq!(paused, PAUSES);
    assert_eq!(answers(&world), ["busy", "busy", "busy"], "no fourth try");

    for passing in [Fault::NoService, Fault::Offline, Fault::Busy] {
        let (_home, world, carrier) =
            make_world("carrier-again", &one_node(), &[fault(1, passing)]);
        let (sent, paused) = send_noted(&carrier, "echo again");
        assert_eq!(sent.tries, 2, "{passing:?}: {sent:?}");
        assert!(matches!(sent.answer, Ok(Ran { code: 0, .. })), "{sent:?}");
        assert_eq!(paused, [PAUSES[0]]);
        assert_eq!(answers(&world), [passing.name(), "ran"]);
    }

    let (_home, world, carrier) =
        make_world("carrier-refused", &one_node(), &[fault(1, Fault::Refused)]);
    let (sent, paused) = send_noted(&carrier, "echo hi");
    assert!(matches!(sent.answer, Err(Failure::Refused(_))), "{sent:?}");
    assert_eq!(
        (sent.tries, paused.len()),
        (1, 0),
        "a gate of the carrier is the person's"
    );
    assert_eq!(answers(&world), ["refused"]);
}

/// A command that ran is never sent again: not where it failed, not where it timed out on the
/// node, not where its answer did not read, and not where the node did not answer within its time.
#[test]
fn a_command_that_ran_is_never_sent_again() {
    let (_home, world, carrier) = make_world("carrier-once", &one_node(), &[]);
    let (sent, paused) = send_noted(&carrier, "exit 7");
    assert!(matches!(sent.answer, Ok(Ran { code: 7, .. })), "{sent:?}");
    assert_eq!((sent.tries, paused.len()), (1, 0));
    assert_eq!(answers(&world), ["ran"]);

    for ran in [Fault::TimedOut, Fault::Garbled, Fault::Truncate] {
        let (_home, world, carrier) = make_world("carrier-once", &one_node(), &[fault(1, ran)]);
        let (sent, paused) = send_noted(&carrier, "echo once");
        assert_eq!((sent.tries, paused.len()), (1, 0), "{ran:?}: {sent:?}");
        assert_eq!(answers(&world), [ran.name()]);
    }

    let late = json!({"node": NODE, "exit_code": null, "stdout": "", "stderr": "", "truncated": false, "duration_ms": 0, "error": "no answer from the device within 330s"});
    let failure = Roomler::read_exec(&late.to_string(), Some(1), "").expect_err("no answer");
    assert_eq!(failure, Failure::TimedOut);
    for failure in [
        Failure::TimedOut,
        Failure::NoAnswer,
        Failure::Unread(String::new()),
        Failure::Refused(String::new()),
        Failure::NoProgram(String::new()),
    ] {
        assert!(
            !failure.passes(),
            "{failure:?} may come after the command ran"
        );
    }
}

/// A carrier's program that does not answer is ended at the limit of the command and the margin,
/// and that is a failure that is not tried again: the command may have run.
#[test]
fn a_stalled_carrier_is_ended_at_the_limit_and_the_margin() {
    let limit = Duration::from_secs(270);
    assert_eq!(answer_wait(limit), limit + MARGIN);
    assert_eq!(MARGIN, Duration::from_secs(30));
    let (_home, world, carrier) =
        make_world("carrier-stall", &one_node(), &[fault(1, Fault::Stall)]);
    // The wait leaves a machine under load the time to start the fake, which notes the command
    // before it stalls.
    let answer = carrier.run_waiting(
        &target(),
        "echo never",
        Duration::from_secs(1),
        Duration::from_secs(5),
    );
    assert_eq!(answer, Err(Failure::NoAnswer));
    assert_eq!(answers(&world), ["stall"]);
    assert!(!Failure::NoAnswer.passes());
}

/// The carrier's program is an `.exe` on Windows: a `.cmd` or a `.bat`, whose words the standard
/// library quotes for `cmd.exe`, is refused, by its path and on the path of programs. Elsewhere a
/// program is found by its path and on the path of programs.
#[test]
fn a_carrier_program_that_is_a_script_is_refused() {
    let home = Home::new("carrier-program").expect("a home");
    let folder = home.folder();
    for file in ["roomler.cmd", "roomler.bat", "other.exe", "plain"] {
        std::fs::write(folder.join(file), b"").expect("a file");
    }
    let path = Some(folder.as_os_str());
    let refused =
        |program: &str, says: &str| match roomler::find(std::path::Path::new(program), path) {
            Err(Failure::NoProgram(why)) => assert!(why.contains(says), "{program}: {why}"),
            other => panic!("{program} was not refused: {other:?}"),
        };
    if cfg!(windows) {
        refused(
            &folder.join("roomler.cmd").to_string_lossy(),
            "is a script,",
        );
        refused(
            &folder.join("roomler.bat").to_string_lossy(),
            "is a script,",
        );
        refused("roomler", "is only a script on the path");
        refused("roomler.cmd", "is a script,");
        refused(&folder.join("plain").to_string_lossy(), "no .exe");
        assert_eq!(
            roomler::find(std::path::Path::new("other"), path),
            Ok(folder.join("other.exe"))
        );
        let settings = CarrierSettings {
            kind: "roomler".to_owned(),
            program: folder.join("roomler.cmd"),
            org: None,
            limit_s: 300,
        };
        assert!(matches!(Roomler::of(&settings), Err(Failure::NoProgram(_))));
    } else {
        assert_eq!(
            roomler::find(std::path::Path::new("plain"), path),
            Ok(folder.join("plain"))
        );
        assert_eq!(
            roomler::find(&folder.join("plain"), None),
            Ok(folder.join("plain"))
        );
    }
    refused("missing", "not on the path");
    refused(&folder.join("missing.exe").to_string_lossy(), "no file");
}

/// The limit that the runner gives the carrier for a command is in whole seconds, at least one,
/// and never above the carrier's own.
#[test]
fn the_limit_sent_is_never_above_the_carriers_own() {
    let carrier = Roomler {
        program: "roomler".into(),
        org: None,
        limit: LIMIT,
        vars: Vec::new(),
    };
    let timeout = |limit: Duration| {
        let words = carrier.exec_words(&target(), "echo", limit);
        let at = words
            .iter()
            .position(|word| word == "--timeout")
            .expect("--timeout");
        words[at + 1].clone()
    };
    assert_eq!(timeout(Duration::from_secs(600)), "300");
    assert_eq!(timeout(Duration::from_millis(1500)), "2");
    assert_eq!(timeout(Duration::ZERO), "1");
    let words = carrier.exec_words(&target(), "a b", STEP);
    assert_eq!(
        words[words.len() - 2..],
        ["--".to_owned(), "a b".to_owned()]
    );

    let (_home, world, fake) = make_world("carrier-limit", &one_node(), &[]);
    fake.run(&target(), "echo limit", Duration::from_secs(900))
        .expect("ran");
    assert_eq!(world.journal().expect("journal")[0].timeout, 300);
}

/// The runner waits for the answer to a command the limit that it gave the carrier and the margin,
/// and that limit is never above the carrier's own.
#[test]
fn the_wait_for_an_answer_is_the_limit_sent_and_the_margin() {
    let carrier = Roomler {
        program: "roomler".into(),
        org: None,
        limit: LIMIT,
        vars: Vec::new(),
    };
    let minute = Duration::from_secs(60);
    assert_eq!(carrier.bounds(minute), (minute, minute + MARGIN));
    assert_eq!(
        carrier.bounds(Duration::from_secs(900)),
        (LIMIT, LIMIT + MARGIN)
    );
}

/// The words of the fake's failures are the words of the answers in the fixtures, which hold
/// Roomler's own words and form, and both read as the same failure. Every entry of the table of
/// the words reads as its own failure.
#[test]
fn the_words_of_the_fake_are_the_words_of_the_recorded_answers() {
    for (words, name) in WORDS {
        let failure = failure_of(&format!("x: {}", words.to_uppercase()))
            .unwrap_or_else(|| panic!("{words} reads as no failure"));
        assert_eq!(
            Some(std::mem::discriminant(&failure)),
            roomler::failure_named(name, "").map(|named| std::mem::discriminant(&named)),
            "{words}"
        );
    }
    let program = fake::program().expect("the fake carrier is built");
    let digits = regex::Regex::new("[0-9]+").expect("a form");
    let keys = |value: &Value| -> BTreeSet<String> {
        value
            .as_object()
            .map(|object| object.keys().cloned().collect())
            .unwrap_or_default()
    };
    let shape = |value: &Value| -> Vec<(String, &'static str)> {
        value
            .as_object()
            .map(|object| {
                object
                    .iter()
                    .map(|(key, value)| {
                        let kind = match value {
                            Value::Null => "null",
                            Value::Bool(_) => "flag",
                            Value::Number(_) => "number",
                            Value::String(_) => "text",
                            Value::Array(_) | Value::Object(_) => "more",
                        };
                        (key.clone(), kind)
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    for (planned, file) in [
        (None, "exec-ran.json"),
        (Some(Fault::Offline), "exec-offline.json"),
        (Some(Fault::Busy), "exec-busy.json"),
        (Some(Fault::Refused), "exec-refused.json"),
        (Some(Fault::TimedOut), "exec-timed-out.json"),
        (Some(Fault::NoService), "no-service.txt"),
    ] {
        let faults: Vec<Planned> = planned
            .map(|planned| fault(1, planned))
            .into_iter()
            .collect();
        let (_home, world, _) = make_world("carrier-words", &one_node(), &faults);
        let mut command = Command::new(&program);
        command
            .args([
                "exec",
                NODE,
                "--shell",
                shell_here().name(),
                "--timeout",
                "30",
                "--json",
                "--",
            ])
            .arg("exit 0")
            .env(WORLD_VAR, world.folder());
        let answered = bounded::run("fake", command, None, STEP, roomler::ANSWER_MOST)
            .expect("the fake answered");
        let output = String::from_utf8_lossy(&answered.output).into_owned();
        let errors = String::from_utf8_lossy(&answered.errors).into_owned();
        let recorded = fixture(file);
        if planned == Some(Fault::NoService) {
            assert_eq!(output, "");
            assert_eq!(
                errors, recorded,
                "the words of a carrier whose service is down"
            );
            assert!(matches!(
                Roomler::read_exec("", Some(1), &recorded),
                Err(Failure::NoService(_))
            ));
            continue;
        }
        let fake: Value = serde_json::from_str(output.trim()).expect("the fake answers JSON");
        let real: Value = serde_json::from_str(recorded.trim()).expect("the fixture is JSON");
        assert_eq!(keys(&fake), keys(&real), "{file}");
        if planned.is_some() {
            assert_eq!(shape(&fake), shape(&real), "{file}");
            let said = |value: &Value| {
                digits
                    .replace_all(value["error"].as_str().unwrap_or(""), "0")
                    .into_owned()
            };
            assert_eq!(said(&fake), said(&real), "{file}");
            assert_eq!(answered.code, Some(1), "{file}");
        }
        let read = |text: &str| {
            Roomler::read_exec(text, answered.code, "")
                .map_err(|failure| std::mem::discriminant(&failure))
        };
        assert_eq!(
            read(&output).map(|ran| ran.code),
            read(&recorded).map(|ran| ran.code),
            "{file}"
        );
    }
}

/// A program with no command `devices` is answered with its own first line: here the program of
/// these tests, which knows no `--page`. So is one that ends with 0 and lists its nodes in a form
/// that the runner does not read.
#[test]
fn a_program_with_no_list_of_nodes_is_answered_with_its_own_words() {
    let carrier = Roomler {
        program: std::env::current_exe().expect("the program of the tests"),
        org: None,
        limit: Duration::from_secs(300),
        vars: Vec::new(),
    };
    match carrier.devices() {
        Err(Failure::Unread(why)) => assert!(why.contains("Unrecognized option"), "{why}"),
        other => panic!("{other:?}"),
    }

    let (_home, _world, carrier) = make_world(
        "carrier-list-garbled",
        &one_node(),
        &[Planned {
            node: String::new(),
            count: 1,
            fault: Fault::Garbled,
        }],
    );
    match carrier.devices() {
        Err(Failure::Unread(why)) => assert!(
            why.lines()
                .next()
                .is_some_and(|line| line.contains(fake::GARBLED)),
            "{why}"
        ),
        other => panic!("{other:?}"),
    }
}
