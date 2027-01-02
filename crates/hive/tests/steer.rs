//! `hive steer` as a person runs it: the binary of this build, against `hive daemon` of this build
//! over a home of the test (`hive_testkit::runner::server::Daemon`), and against a home where no
//! daemon runs.
//!
//! The daemon of this build holds the installation's setting steer off, so it refuses a stop and a
//! pause `422 command_refused` at its door, with a message that names the setting: the command
//! says that refusal and ends with 1. A stop asks once more before it sends anything, and an
//! answer that is not yes sends nothing. Without a daemon, each ends with 3 and asks nothing.
//!
//! A budget needs no setting: the person sets one on the mock server of the test kit and on the daemon, which refuses it to a
//! command that the harness of a session started.
//!
//! The person says at a terminal alone that a session is over, so that test runs the command in a
//! pseudo-terminal of its own.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive_testkit::mock_api;
use hive_testkit::runner::server::{Daemon, Mock, Server as _};
use hive_tui::actions::budget::{Place, RULES_OF_BEFORE, Router, row};
use serde_json::{Value, json};

/// The most that a test waits for the daemon to serve: a bound far past what a start of a debug
/// build takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// An invented session: the door refuses a command before it reads the path.
const SESSION: &str = "019af463-8f9b-7101-8203-040506070809";

/// `hive steer <words>` in `home`, with `input` on its standard input.
fn steer(home: &Path, words: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hive"))
        .arg("steer")
        .args(words)
        .env(HOME_VAR, home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("the input is piped");
    // A command that ends before it reads closes the pipe, and the write then fails.
    let _ = stdin.write_all(input);
    drop(stdin);
    child.wait_with_output().expect("the binary ends")
}

/// The text of the standard error.
fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `hive daemon` of this build over a home of the test.
fn serving() -> Daemon {
    let daemon = Daemon::start_with(WAIT, |home| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    });
    daemon.expect("the daemon of the test serves")
}

#[test]
fn the_daemon_of_this_build_refuses_a_stop_and_a_pause_while_steer_is_off() {
    let mut daemon = serving();
    let home = daemon.home().to_path_buf();
    for words in [&["stop", SESSION, "--yes"][..], &["pause", SESSION]] {
        let output = steer(&home, words, b"");
        let said = errors(&output);
        assert_eq!(
            output.status.code(),
            Some(1),
            "hive steer {words:?}: {said}"
        );
        assert!(output.stdout.is_empty(), "{words:?}");
        assert!(
            said.contains("422 command_refused") && said.contains("setting steer"),
            "the refusal names the setting: {said}"
        );
    }
    let output = steer(&home, &["stop", SESSION], b"no\n");
    let said = errors(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("Type yes to stop it"), "{said}");
    assert!(
        !said.contains("command_refused"),
        "an answer that is not yes sends nothing: {said}"
    );
    daemon.stop(WAIT).expect("the daemon stops");
}

#[test]
fn without_a_daemon_each_action_ends_with_three_and_asks_nothing() {
    let home = tempfile_home();
    for words in [&["stop", SESSION][..], &["pause", SESSION]] {
        let output = steer(home.folder(), words, b"yes\n");
        let said = errors(&output);
        assert_eq!(output.status.code(), Some(3), "{words:?}: {said}");
        assert!(!said.contains("Type yes"), "{said}");
    }
}

/// Whether `name` is one of the variables by which Claude Code marks what it starts. Others with its name are settings, which a
/// person may keep in a terminal of their own.
fn is_of_a_harness(name: &std::ffi::OsStr) -> bool {
    ["CLAUDE_PID", "CLAUDECODE"].contains(&&*name.to_string_lossy().to_uppercase())
}

/// Fires a hook of an invented session, whose harness names no process, as its settings have it fired.
fn fires(home: &Path, point: &str, more: &Value) {
    fires_from(home, point, more, None);
}

/// [`fires`], where the harness names its process `harness` as Claude Code does.
fn fires_from(home: &Path, point: &str, more: &Value, harness: Option<&str>) {
    let mut input = json!({
        "session_id": "7d1f0c52-3c55-4c0e-9a57-0a8f0c1d2e3f", "cwd": home, "hook_event_name": point,
    });
    let keys = input.as_object_mut().expect("keys");
    keys.extend(more.as_object().cloned().into_iter().flatten());
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    for (name, _) in std::env::vars_os().filter(|(name, _)| is_of_a_harness(name)) {
        command.env_remove(name);
    }
    if let Some(harness) = harness {
        command.env("CLAUDE_PID", harness);
    }
    let mut hook = command
        .args(["hook", "claude-code"])
        .env(HOME_VAR, home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("the hook runs");
    let mut stdin = hook.stdin.take().expect("its input is piped");
    stdin
        .write_all(input.to_string().as_bytes())
        .expect("it takes its input");
    drop(stdin);
    assert!(hook.wait().expect("the hook ends").success());
}

/// The sessions that `hive steer over` lists, once they are as many as `expected`: a hook that the daemon did not take at once
/// waits in the spool for a moment.
fn listed(home: &Path, expected: usize) -> Vec<String> {
    let mut last = Vec::new();
    for _ in 0..200 {
        let output = steer(home, &["over", "--json"], b"");
        assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
        let list: Value = serde_json::from_slice(&output.stdout).expect("one line of JSON");
        let sessions = list["sessions"].as_array().expect("the sessions");
        let ids = sessions.iter().filter_map(|one| one["session"].as_str());
        last = ids.map(str::to_owned).collect();
        if last.len() == expected {
            break;
        }
    }
    assert_eq!(last.len(), expected, "{last:?}");
    last
}

/// Runs `hive steer over <session>` in a terminal, types `answer` once the question stands there, and gives what the terminal
/// showed up to one of `ends`, with the code of the command.
fn says_at_a_terminal(home: &Path, session: &str, answer: &str, ends: &[&str]) -> (String, u32) {
    // Wide enough for each line whole, since a console breaks a longer one between two cells.
    let size = portable_pty::PtySize {
        rows: 40,
        cols: 1200,
        pixel_width: 0,
        pixel_height: 0,
    };
    let system = portable_pty::native_pty_system();
    let pair = system.openpty(size).expect("a pseudo-terminal opens");
    let mut command = hive_testkit::pty::command(env!("CARGO_BIN_EXE_hive"));
    command.args(["steer", "over", session]);
    command.env(HOME_VAR, home);
    command.env("TERM", "xterm-256color");
    command.cwd(home);
    let mut child = pair.slave.spawn_command(command).expect("hive starts");
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().expect("its output reads");
    let mut keys = pair.master.take_writer().expect("its input writes");
    let mut types = |typed: &str| {
        let typed = keys.write_all(typed.as_bytes()).and_then(|()| keys.flush());
        typed.expect("the keys are typed");
    };
    let (sends, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(n @ 1..) = reader.read(&mut buffer) {
            if sends.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let (mut seen, mut has_answered, mut places) = (String::new(), false, 0);
    while !ends.iter().any(|end| seen.contains(end)) {
        let piece = output.recv_timeout(WAIT);
        let piece = piece.unwrap_or_else(|why| panic!("none of {ends:?} came, {why}: {seen}"));
        seen.push_str(&String::from_utf8_lossy(&piece));
        // The pseudo console of Windows asks where the cursor stands, and waits for it.
        while places < seen.matches("\u{1b}[6n").count() {
            places += 1;
            types("\u{1b}[1;1R");
        }
        if !has_answered && seen.contains("Type yes to say so") {
            has_answered = true;
            types(answer);
        }
    }
    // The end has a bound as well, and a command that passes it is not left behind.
    let mut killer = child.clone_killer();
    let (tells, ended) = mpsc::channel();
    std::thread::spawn(move || tells.send(child.wait()));
    let Ok(status) = ended.recv_timeout(WAIT) else {
        let _ = killer.kill();
        panic!("the command said its end and runs on: {seen}");
    };
    (seen, status.expect("the command ends").exit_code())
}

/// A session whose hooks name no process stands in the list of the daemon. At a terminal the command asks, and a no leaves it.
/// The yes ends it, and its next hook brings it back.
///
/// Where a harness runs the tests, it stands above the terminal, and the daemon takes the word of nothing below a harness. The
/// test holds that then, and the rest where the person or the forge runs it.
#[test]
fn the_person_says_at_a_terminal_that_a_session_is_over() {
    let mut daemon = serving();
    let home = daemon.home().to_path_buf();
    fires(&home, "SessionStart", &json!({ "source": "startup" }));
    let session = listed(&home, 1).remove(0);
    let (said, code) = says_at_a_terminal(&home, &session, "no\r", &["no line said yes"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(listed(&home, 1), [session.as_str()], "a no leaves it");

    let (taken, refused) = ("is over by your word", "Only the person says");
    let (said, code) = says_at_a_terminal(&home, &session, "yes\r", &[taken, refused]);
    if std::env::vars_os().any(|(name, _)| is_of_a_harness(&name)) {
        assert!(said.contains(refused), "a harness runs the test: {said}");
        assert_eq!(code, 1, "{said}");
        listed(&home, 1);
    } else {
        assert!(said.contains(taken), "{said}");
        assert_eq!(code, 0, "{said}");
        listed(&home, 0);
        let call = json!({
            "prompt_id": "p1", "tool_name": "Bash", "tool_use_id": "toolu_01",
            "tool_input": { "command": "ls" },
        });
        fires(&home, "PreToolUse", &call);
        assert_eq!(listed(&home, 1), [session.as_str()], "it goes on");
    }
    daemon.stop(WAIT).expect("the daemon stops");
}

/// An empty home of the test, removed when it drops.
fn tempfile_home() -> hive_testkit::runner::home::Home {
    hive_testkit::runner::home::Home::new("steer").expect("a home of the test")
}

/// The account of the person's list in the tests of the budgets.
const ACCOUNT: &str = "019af463-8f9b-7b01-8203-040506070809";

/// `hive daemon` of this build over a home whose file of the accounts lists [`ACCOUNT`] by the name `spare`.
fn serving_an_account() -> Daemon {
    let daemon = Daemon::start_with(WAIT, |home| {
        let listed = format!(
            "[[account]]\nid = \"{ACCOUNT}\"\nname = \"spare\"\nprovider = \"anthropic\"\nkind = \"api\"\n"
        );
        std::fs::write(home.join("accounts.toml"), listed).expect("the file of the accounts");
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    });
    daemon.expect("the daemon of the test serves")
}

/// The budgets that `hive steer budget` lists in `home`.
fn budgets(home: &Path) -> Vec<Value> {
    let output = steer(home, &["budget", "--json"], b"");
    assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("one line of JSON");
    list["budgets"].as_array().expect("the budgets").clone()
}

/// The mock server holds the seed log and keeps no budget, so the command sets one there and finds none after it.
#[test]
fn a_budget_is_sent_to_the_mock_server_and_one_that_takes_none_is_said() {
    let log = mock_api::logs().join("seed");
    let takes = Mock::start(log.clone(), |options| options.budgets = true);
    let takes = takes.expect("the mock server starts");
    let set = ["budget", "set", "80.50usd", "--project", "media"];
    let output = steer(takes.home(), &set, b"yes\n");
    let said = errors(&output);
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("Type yes to set it to $80.50: "), "{said}");
    let took = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        took.starts_with("$80.50 on each day is the cap of the project media now, "),
        "{took}"
    );
    assert!(budgets(takes.home()).is_empty());

    let older = Mock::start(log, |_| {}).expect("the mock server starts");
    let output = steer(older.home(), &set, b"yes\n");
    let said = errors(&output);
    assert_eq!(output.status.code(), Some(5), "{said}");
    assert!(
        said.contains("takes no budget") && !said.contains("Type yes"),
        "{said}"
    );
}

/// The person sets a budget, changes it, sees it and takes it away. Of two that set one place at the same time each is taken and
/// one stands. Then a session runs in the home, and a command that its harness started sets none: it passes the door that
/// every command of the person passes.
#[test]
fn the_person_sets_a_budget_of_the_daemon_and_a_command_of_a_session_sets_none() {
    let mut daemon = serving_an_account();
    let home = daemon.home().to_path_buf();
    assert!(budgets(&home).is_empty());
    let does = |words: &[&str], input: &[u8]| {
        let output = steer(&home, words, input);
        let said = errors(&output);
        let out = String::from_utf8_lossy(&output.stdout).into_owned();
        assert_eq!(output.status.code(), Some(0), "{words:?}: {said}");
        (out, said)
    };
    let (_, said) = does(&["budget", "set", "80usd", "--account", "spare"], b"yes\n");
    assert!(
        said.contains("The budget of the account spare: $80.00 on each day."),
        "{said}"
    );
    let set = |cap: &'static str| ["budget", "set", cap, "--account", "spare", "--yes"];
    let (out, _) = does(&set("12.345678usd"), b"");
    assert!(
        out.starts_with("$12.345678 on each day is the cap of the account spare now, ")
            && out.contains("It was $80.00 before."),
        "{out}"
    );
    let stands = budgets(&home);
    assert_eq!(stands.len(), 1, "{stands:?}");
    assert_eq!(stands[0]["cap"], 12_345_678);
    assert_eq!(stands[0]["name"], "account spare");
    assert_eq!(stands[0].get("left"), None, "nobody says what is held");

    let both: Vec<_> = ["20usd", "30usd"]
        .map(|cap| {
            let home = home.clone();
            std::thread::spawn(move || steer(&home, &set(cap), b"").status.code())
        })
        .into_iter()
        .map(|one| one.join().expect("the command ends"))
        .collect();
    assert_eq!(both, [Some(0), Some(0)]);
    let stands = budgets(&home);
    assert_eq!(stands.len(), 1, "{stands:?}");
    let cap = stands[0]["cap"].as_u64().expect("its cap");
    assert!([20_000_000, 30_000_000].contains(&cap), "{cap}");

    does(&["budget", "remove", "--account", "spare", "--yes"], b"");
    assert!(budgets(&home).is_empty());

    let here = std::process::id().to_string();
    fires_from(
        &home,
        "SessionStart",
        &json!({ "source": "startup" }),
        Some(&here),
    );
    listed_as_running(&home);
    let output = steer(&home, &set("5usd"), b"");
    let said = errors(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("422 command_refused"), "{said}");
    assert!(output.stdout.is_empty());
    daemon.stop(WAIT).expect("the daemon stops");
}

/// Waits until the daemon shows the session of [`fires`]: a hook that it did not take at once waits in the spool for a moment.
fn listed_as_running(home: &Path) {
    let mut said = String::new();
    for _ in 0..200 {
        let output = Command::new(env!("CARGO_BIN_EXE_hive"))
            .args(["sessions", "--json"])
            .env(HOME_VAR, home)
            .output()
            .expect("the binary runs");
        said = String::from_utf8_lossy(&output.stdout).into_owned();
        let list: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        if list["items"]
            .as_array()
            .is_some_and(|items| items.len() == 1)
        {
            return;
        }
    }
    panic!("the daemon shows no session: {said}");
}

/// The project of the home in the test of the levels.
const PROJECT: &str = "019af463-8f9b-7002-8203-040506070801";

/// `hive daemon` of this build over a home that lists [`ACCOUNT`] by the name `spare`, declares [`PROJECT`] as `shop` and has
/// these rules.
fn serving_with_rules(rules: Option<&str>) -> Daemon {
    let daemon = Daemon::start_with(WAIT, |home| {
        let listed = format!(
            "[[account]]\nid = \"{ACCOUNT}\"\nname = \"spare\"\nprovider = \"anthropic\"\nkind = \"api\"\n"
        );
        std::fs::write(home.join("accounts.toml"), listed).expect("the file of the accounts");
        let folder = home.join("projects").join("shop");
        std::fs::create_dir_all(&folder).expect("the folder of the project");
        std::fs::write(folder.join("project.toml"), format!("id = \"{PROJECT}\"\n"))
            .expect("the file of the project");
        if let Some(rules) = rules {
            std::fs::write(home.join("rules.toml"), rules).expect("the file of the rules");
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    });
    daemon.expect("the daemon of the test serves")
}

const PLACES: [(&str, &str, Place); 2] = [
    ("--project", "shop", Place::Project),
    ("--account", "spare", Place::Account),
];

/// The daemon publishes the list of the rules in force, and by that and the file of rules the command says what a cap does: in a
/// home as it is made the router works in shadow, and where the file did not read at the start nobody knows the level.
#[test]
fn what_a_cap_does_is_said_by_its_place_and_by_the_level_of_the_router() {
    for (rules, level, named) in [
        (None, Router::Shadow, json!("shadow")),
        (
            Some("[router]\nlevel = \"shadow\"\n"),
            Router::Shadow,
            json!("shadow"),
        ),
        (
            Some("[router]\nlevel = \"advise\"\n"),
            Router::Advise,
            json!("advise"),
        ),
        (
            Some("[router]\nlevel = \"enforce\"\n"),
            Router::Enforce,
            json!("enforce"),
        ),
        (
            Some("[router]\nlevel = \"advice\"\n"),
            Router::Refused,
            Value::Null,
        ),
        (
            Some("[router]\nlevel = advise\n"),
            Router::Refused,
            Value::Null,
        ),
    ] {
        let mut daemon = serving_with_rules(rules);
        let home = daemon.home().to_path_buf();
        let file = home.join("rules.toml").display().to_string();
        for (word, name, place) in PLACES {
            // The cap of the account stands from its own turn on, which is the last one.
            let says = row(place, level).says;
            let set = ["budget", "set", "80usd", word, name];
            let asked = errors(&steer(&home, &set, b"no\n"));
            let question = asked.find("Type yes");
            assert!(
                asked.find(says).is_some_and(|at| Some(at) < question),
                "{rules:?}: {asked}"
            );
            let unasked = steer(&home, &[&set[..], &["--yes"]].concat(), b"");
            let said = String::from_utf8_lossy(&unasked.stdout);
            assert!(said.contains(says), "{rules:?}: {said}{}", errors(&unasked));
            // Whoever is told to write into the file reads where it is.
            assert_eq!(
                said.contains(&file),
                says.contains("file of rules"),
                "{rules:?}: {said}"
            );
        }
        let list = steer(&home, &["budget"], b"");
        let said = String::from_utf8_lossy(&list.stdout);
        for (_, _, place) in PLACES {
            // Above advise the budget of the account stops every launch, and its sentence stands alone.
            let is_said = (place, level) != (Place::Project, Router::Enforce);
            let says = row(place, level).says;
            assert_eq!(said.contains(says), is_said, "{rules:?}: {said}");
        }
        let again = ["budget", "set", "90usd", "--project", "shop"];
        let asked = errors(&steer(&home, &again, b"no\n"));
        let place = match level {
            Router::Enforce => Place::Account,
            _ => Place::Project,
        };
        assert!(asked.contains(row(place, level).says), "{rules:?}: {asked}");
        let let_start = row(Place::Project, Router::Enforce).says;
        assert!(!asked.contains(let_start), "{rules:?}: {asked}");
        assert!(!said.contains(RULES_OF_BEFORE), "{rules:?}: {said}");
        let json = steer(&home, &["budget", "--json"], b"");
        let json: Value = serde_json::from_slice(&json.stdout).expect("one line of JSON");
        assert_eq!(json["level"], named, "{rules:?}");
        daemon.stop(WAIT).expect("the daemon stops");
    }
}

/// A daemon that runs takes the two lines with no restart. Where the file does not read later, it goes by what it read before, and
/// the command says so.
#[test]
fn the_level_is_taken_with_no_restart_and_a_file_that_does_not_read_later_is_said() {
    let mut daemon = serving_with_rules(None);
    let home = daemon.home().to_path_buf();
    let set = ["budget", "set", "80usd", "--project", "shop", "--yes"];
    assert_eq!(steer(&home, &set, b"").status.code(), Some(0));
    let listed = || {
        let list = steer(&home, &["budget"], b"");
        String::from_utf8_lossy(&list.stdout).into_owned()
    };
    let writes = |rules: &str| {
        std::fs::write(home.join("rules.toml"), rules).expect("the file of the rules");
    };
    // The command that a person writes wrongly says so at once: the daemon works in shadow still.
    writes("[router]\nlevel = advise\n");
    let said = listed();
    let shadow = row(Place::Project, Router::Shadow).says;
    assert!(
        said.contains(shadow) && said.contains(RULES_OF_BEFORE),
        "{said}"
    );
    writes("[router]\nlevel = \"advise\"\n");
    let advise = row(Place::Project, Router::Advise).says;
    let taken = (0..2_000).any(|_| listed().contains(advise));
    assert!(taken, "the daemon takes the level: {}", listed());
    writes("[router]\nlevel = advise\n");
    let said = listed();
    assert!(said.contains(RULES_OF_BEFORE), "{said}");
    daemon.stop(WAIT).expect("the daemon stops");
}
