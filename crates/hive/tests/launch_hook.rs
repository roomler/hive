//! The hook of a launch, through the program itself and with the words that a launch writes: on each of its
//! ordinary ways it ends with the code 0, and what it prints is nothing or one object of JSON.
//!
//! The launch tells Claude Code to stop a call and a prompt where this hook fails
//! (`hive_claude::launch::rules`). To end with another code, and to print what does not read, is to fail
//! there. So a hook that did either where the daemon answers, where it refuses, where none runs, where the
//! spool is full or where the input does not read would stop what the rules let go on, and would say nothing
//! of its own where they refuse.
//!
//! The daemon is the program as well. It makes the list of rules that closes each call, and it knows no
//! session of a launch, so it refuses each hook that comes. What it answers to a session of a launch comes
//! from a listener of the test, which proves itself as the daemon does. No harness runs here: what Claude
//! Code does with a hook that fails is for the live sitting.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive::daemon::home::{HOME_VAR, read_api_file, write_api_file};
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::sources::pause;
use hive::daemon::spool::{BOUND, OPEN, SPOOL};
use hive_api::contract::door::ApiFile;
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_claude::hooks::point::HookPoint;
use hive_claude::launch::rules::{self, Hook};
use hive_claude::setup::{KEEPS_AT, LAUNCHED_SESSION, LAUNCHED_VERSION};
use hive_claude::versions::TESTED;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};

/// The program under test.
const HIVE: &str = env!("CARGO_BIN_EXE_hive");

/// The most that the test waits for the daemon to start and to end.
const WAIT: Duration = Duration::from_secs(120);

/// The pause between two looks for what nothing signals.
const TICK: Duration = Duration::from_millis(20);

/// The points at which the harness stops where the hook fails.
const STOPS: [HookPoint; 2] = [HookPoint::PreToolUse, HookPoint::UserPromptSubmit];

/// A home of the test, with a folder of the user beside it.
struct Place {
    made: Home,
    home: PathBuf,
}

impl Place {
    fn new() -> Self {
        let made = Home::new("launch-hook").unwrap_or_else(|why| panic!("a home: {why}"));
        let home = made.folder().join("home");
        for folder in [&home, &made.folder().join("user")] {
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("a folder: {why}"));
        }
        // No test asks the store of secrets of the system.
        fs::write(home.join("vault.toml"), "system = \"none\"\n")
            .unwrap_or_else(|why| panic!("vault.toml: {why}"));
        Self { made, home }
    }

    /// `program` over the home, with nothing of the person who runs the test.
    fn command(&self, program: &str) -> Command {
        let user = self.made.folder().join("user");
        let mut command = Command::new(program);
        command
            .env(HOME_VAR, &self.home)
            .env("HOME", &user)
            .env("USERPROFILE", &user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CLAUDE_PID")
            .env_remove(LAUNCHED_SESSION)
            .env_remove(LAUNCHED_VERSION)
            .stdin(Stdio::piped());
        command
    }

    /// What the hook of a launch prints of `input` at `point`, started as the file of the launch says.
    fn says(&self, point: HookPoint, input: &[u8], case: &str) -> Option<Value> {
        self.says_at(point.name(), input, case)
    }

    /// The same at the point of this name, which may be one that the adapter does not read.
    fn says_at(&self, point: &str, input: &[u8], case: &str) -> Option<Value> {
        let hook = Hook {
            binary: HIVE.into(),
            home: self.home.clone(),
        };
        let settings = rules::settings(&hook).expect("the settings of a launch");
        let settings: Value = serde_json::from_str(&settings).expect("they read");
        let group = &settings["hooks"][point][0];
        assert_eq!(group.get("matcher"), None, "{point}: some come by no hook");
        let handler = &group["hooks"][0];
        assert_eq!(handler["onFailure"], "block", "{point}");
        let program = handler["command"].as_str().expect("a program");
        let words = handler["args"].as_array().expect("its words");
        let (_, release) = TESTED.last().expect("a release that was tested");
        let mut child = self
            .command(program)
            .args(words.iter().map(|word| word.as_str().expect("a word")))
            .env(LAUNCHED_VERSION, release)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|why| panic!("{case}: the hook starts: {why}"));
        let mut writes = child.stdin.take().expect("its input");
        writes
            .write_all(input)
            .unwrap_or_else(|why| panic!("{case}: the hook reads its input: {why}"));
        drop(writes);
        let ended = child.wait_with_output().expect("the hook ends");
        let errors = String::from_utf8_lossy(&ended.stderr);
        assert_eq!(
            ended.status.code(),
            Some(0),
            "{case}, {point}: another code stops the session: {errors}"
        );
        if ended.stdout.is_empty() {
            return None;
        }
        let said: Value = serde_json::from_slice(&ended.stdout)
            .unwrap_or_else(|why| panic!("{case}, {point}: {why}"));
        assert!(said.is_object(), "{case}, {point}: {said}");
        Some(said)
    }

    /// Holds that the hook leaves out what changed in the settings of the session, whatever becomes of its input.
    fn keeps_the_settings(&self, case: &str) {
        for input in [
            &br#"{"hook_event_name":"ConfigChange","source":"skills"}"#[..],
            b"not json",
        ] {
            let said = self.says_at(KEEPS_AT, input, case);
            let said = said.unwrap_or_else(|| panic!("{case}: the change came in"));
            assert_eq!(said["decision"], "block", "{case}: {said}");
        }
    }

    /// Holds that the hook itself refuses the call, in its own words, and says what it does of the prompt.
    fn refuses_the_call(&self, case: &str) -> Option<Value> {
        let call = self.says(HookPoint::PreToolUse, &call("cargo test"), case);
        let call = call.unwrap_or_else(|| panic!("{case}: a call went on"));
        let said = &call["hookSpecificOutput"];
        assert_eq!(said["permissionDecision"], "deny", "{case}: {call}");
        self.says(HookPoint::UserPromptSubmit, &prompt("go on"), case)
    }

    /// Holds that the hook prints the answer `body` of a daemon, whose `api.json` is `api`, and no word more.
    fn prints_the_answer(&self, api: &ApiFile, (point, input): (HookPoint, &[u8]), body: &str) {
        let answers = Answers::with(body, &api.proof);
        let file = ApiFile {
            port: answers.port,
            ..api.clone()
        };
        write_api_file(&self.home, &file).unwrap_or_else(|why| panic!("api.json: {why}"));
        let wanted = (!body.is_empty()).then(|| serde_json::from_str(body).expect("it reads"));
        let deadline = Deadline::after(WAIT);
        loop {
            let said = self.says(point, input, "a daemon that answers");
            if said == wanted {
                return;
            }
            // On a busy machine an answer may come after the hook gave up, which then says so itself.
            let said = said.unwrap_or_else(|| panic!("{}: the answer is lost", point.name()));
            assert!(
                !deadline.passed(),
                "{}: {said} and never {body}",
                point.name()
            );
        }
    }

    /// Holds that inputs that do not read end the hook with the code 0 as well.
    fn takes_what_does_not_read(&self, case: &str) {
        let whole = call("cargo test");
        for (what, input) in [
            ("no JSON", &b"\x00\xff not json"[..]),
            ("nothing", &[]),
            ("JSON that is cut", &whole[..whole.len() / 2]),
            ("JSON that is no object", b"[1, 2]"),
        ] {
            for point in STOPS {
                let _ = self.says(point, input, &format!("{case}, {what}"));
            }
        }
    }
}

/// The input of a call of the shell with `command`.
fn call(command: &str) -> Vec<u8> {
    let input = json!({
        "hook_event_name": "PreToolUse",
        "session_id": "of-no-launch",
        "cwd": "/work/shop",
        "tool_name": "Bash",
        "tool_input": { "command": command },
    });
    input.to_string().into_bytes()
}

/// The input of the prompt `text`.
fn prompt(text: &str) -> Vec<u8> {
    let input = json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "of-no-launch",
        "cwd": "/work/shop",
        "prompt": text,
    });
    input.to_string().into_bytes()
}

/// The daemon as the program starts it, until its standard input ends.
struct Daemon(Child);

impl Daemon {
    fn start(place: &Place) -> Self {
        let errors = place.made.folder().join("daemon.err");
        let file = File::create(&errors).unwrap_or_else(|why| panic!("a file: {why}"));
        let child = place
            .command(HIVE)
            .args(["daemon", "--until-stdin-ends"])
            .stdout(Stdio::null())
            .stderr(file)
            .spawn()
            .unwrap_or_else(|why| panic!("the daemon starts: {why}"));
        let mut daemon = Self(child);
        let deadline = Deadline::after(WAIT);
        while read_api_file(&place.home).is_err() {
            let ended = daemon.0.try_wait().expect("a process of the test");
            let said = fs::read_to_string(&errors).unwrap_or_default();
            assert!(ended.is_none() && !deadline.passed(), "no daemon: {said}");
            pause(TICK);
        }
        daemon
    }

    fn stop(mut self) {
        drop(self.0.stdin.take());
        let deadline = Deadline::after(WAIT);
        while self.0.try_wait().expect("a process of the test").is_none() {
            assert!(!deadline.passed(), "the daemon does not stop");
            pause(TICK);
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A listener in the place of the daemon, which gives every hook the same answer, until it is dropped.
struct Answers {
    port: u16,
    ends: Arc<AtomicBool>,
    serving: Option<JoinHandle<()>>,
}

impl Answers {
    /// One that answers `200` with `body` and proves itself under `proof`.
    fn with(body: &str, proof: &ProofKey) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the system");
        let port = listener.local_addr().expect("the port").port();
        let ends = Arc::new(AtomicBool::new(false));
        let (ended, body, proof) = (Arc::clone(&ends), body.to_owned(), proof.clone());
        let serving = thread::spawn(move || {
            for stream in listener.incoming() {
                if ended.load(Ordering::SeqCst) {
                    return;
                }
                // A hook that gave up is gone, and the test sees that by what the hook printed.
                let _ = stream.and_then(|stream| answer(stream, &body, &proof));
            }
        });
        Self {
            port,
            ends,
            serving: Some(serving),
        }
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::SeqCst);
        if TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).is_ok()
            && let Some(serving) = self.serving.take()
        {
            let _ = serving.join();
        }
    }
}

/// Reads one request of `stream` and answers it.
fn answer(stream: TcpStream, body: &str, proof: &ProofKey) -> io::Result<()> {
    // The thread of the listener waits for no hook for ever.
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream);
    let (mut length, mut nonce) = (0, None);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            if line == "\r\n" {
                break;
            }
            continue;
        };
        if name.eq_ignore_ascii_case("Content-Length") {
            length = value.parse().unwrap_or(0);
        } else if name.eq_ignore_ascii_case(NONCE) {
            nonce = Nonce::read(value);
        }
    }
    reader.by_ref().take(length).read_to_end(&mut Vec::new())?;
    let proven = nonce.map_or_else(String::new, |nonce| proof.prove(&nonce));
    let head = format!(
        "HTTP/1.1 200 OK\r\n{PROOF}: {proven}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut stream = reader.into_inner();
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

/// Fills the spool of `home` up to its bound, with nothing written: the file is only made that long.
fn fill(home: &Path) {
    let file = home.join(SPOOL).join("claude-code").join(OPEN);
    let file = OpenOptions::new().write(true).open(file);
    let made = file.and_then(|file| file.set_len(BOUND.bytes));
    made.unwrap_or_else(|why| panic!("the file of the spool: {why}"));
}

/// The files of the spool of `home` and how long each is.
fn spooled(home: &Path) -> BTreeMap<String, u64> {
    let files = fs::read_dir(home.join(SPOOL).join("claude-code"));
    let files = files.unwrap_or_else(|why| panic!("the folder of the spool: {why}"));
    files
        .map(|file| {
            let file = file.unwrap_or_else(|why| panic!("a file of the spool: {why}"));
            let long = file.metadata().map(|about| about.len());
            let long = long.unwrap_or_else(|why| panic!("the length of a file: {why}"));
            (file.file_name().to_string_lossy().into_owned(), long)
        })
        .collect()
}

#[test]
fn the_hook_of_a_launch_ends_with_0_on_each_of_its_ordinary_ways() {
    let place = Place::new();
    let daemon = Daemon::start(&place);
    let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json: {why}"));

    let held = place.refuses_the_call("a daemon that refuses");
    assert_eq!(held.expect("a prompt that is held")["decision"], "block");
    place.takes_what_does_not_read("a daemon that refuses");
    place.keeps_the_settings("a daemon that refuses");
    daemon.stop();

    let went_on = place.refuses_the_call("no daemon");
    assert_eq!(went_on, None, "a prompt goes on once the spool keeps it");
    place.takes_what_does_not_read("no daemon");
    place.keeps_the_settings("no daemon");
    let long = "a".repeat(HOOK_MOST + 1);
    for (point, input) in [
        (HookPoint::PreToolUse, call(&long)),
        (HookPoint::UserPromptSubmit, prompt(&long)),
    ] {
        let said = place.says(point, &input, "an input over the bound");
        assert!(said.is_some(), "{}: nobody judged it", point.name());
    }

    let refused = r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"The test says so."}}"#;
    let held = r#"{"decision":"block","reason":"The test says so."}"#;
    let (call, prompt) = (call("cargo test"), prompt("go on"));
    for (point, input, stopped) in [
        (HookPoint::PreToolUse, &call, refused),
        (HookPoint::UserPromptSubmit, &prompt, held),
    ] {
        for body in ["", stopped] {
            place.prints_the_answer(&api, (point, input), body);
        }
    }

    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the system");
    let port = silent.local_addr().expect("the port").port();
    write_api_file(&place.home, &ApiFile { port, ..api })
        .unwrap_or_else(|why| panic!("api.json: {why}"));
    let held = place.refuses_the_call("a daemon that hangs");
    assert_eq!(held.expect("a prompt that is held")["decision"], "block");
    drop(silent);
    fs::remove_file(place.home.join("api.json")).unwrap_or_else(|why| panic!("api.json: {why}"));

    fill(&place.home);
    let full = spooled(&place.home);
    let held = place.refuses_the_call("a full spool");
    assert_eq!(held.expect("a prompt that is held")["decision"], "block");
    assert_eq!(
        spooled(&place.home),
        full,
        "the spool was not full, so the way was another"
    );
}
