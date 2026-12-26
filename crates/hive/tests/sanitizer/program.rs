//! The doors through the program: a daemon that the binary starts over a home with a vault and a file
//! `sanitizer.toml`, as it starts for a person, and the hooks of a session that hand their inputs to
//! `hive hook claude-code`.
//!
//! In a session that Hive launched no value goes on at any door, whatever becomes of the daemon: while it
//! serves, where one took the connection and is silent, and where none is there, whether one says that it starts
//! or not. One text goes on that nobody searched: a prompt where no daemon runs, which the spool keeps. After a
//! `/clear`, by which the harness goes on under another id with the hooks of the launch, nothing goes on either.
//! A session that the person started is held nowhere.
//!
//! The length of a text opens no door: a value at the end of one goes on nowhere, where it is searched in time, where
//! it is not, and where the input is too long for the daemon and the hook answers by itself.

use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use hive::daemon::home::{HOME_VAR, read_api_file, write_api_file};
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::launched::part::{KEPT, SESSIONS};
use hive::daemon::sources::pause;
use hive::daemon::spool::waiting;
use hive::daemon::starting::Starting;
use hive_api::contract::door::ApiFile;
use hive_claude::setup::{LAUNCHED_VERSION, LAUNCHED_WORD};
use hive_claude::versions::TESTED;
use hive_testkit::canary::Canary;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};

use crate::daemon::{AGAIN, WAIT, launched};

/// How often each long text goes through a door.
const ROUNDS: usize = 3;

/// The pause between two looks at what a wait waits for.
const TICK: Duration = Duration::from_millis(50);

/// The handle of the value of the vault.
const HANDLE: &str = "vault:shop/planted";

/// What only the file `sanitizer.toml` of the home says is a secret.
const OF_THE_FILE: &str = "shop_plantedxword";

/// The words that say that a session is another one than that of its launch.
const CLEARED: &str = "`/clear`";

fn hive() -> Command {
    Command::new(env!("CARGO_BIN_EXE_hive"))
}

/// A home of Hive with a vault that names no store of the system, a file `sanitizer.toml` and a session that it
/// launched, below a folder that stands for that of the user.
struct Place {
    made: Home,
    home: PathBuf,
}

impl Place {
    fn new() -> Self {
        let made = Home::new("sanitizer-program").unwrap_or_else(|why| panic!("a home: {why}"));
        let home = made.folder().join("home");
        let session = home.join(SESSIONS).join(launched(0));
        for folder in [&session, &made.folder().join("user")] {
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("a folder: {why}"));
        }
        // The second entry does not hold.
        let adds = "[[pattern]]\nname = \"shop\"\nmatch = \"shop_[a-z]{12}\"\n\n[[pattern]]\nname = \"other\"\nmatch = \"o\"\n";
        for (file, text) in [
            (home.join("vault.toml"), "system = \"none\"\n"),
            (home.join("sanitizer.toml"), adds),
            // A record that is cut: the session is judged by the newest version that Hive was tested with.
            (session.join(KEPT), "{"),
        ] {
            fs::write(&file, text).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
        }
        Self { made, home }
    }

    /// `command` over the home, with nothing of the person who runs the test.
    fn of<'c>(&self, command: &'c mut Command) -> &'c mut Command {
        let user = self.made.folder().join("user");
        command
            .env(HOME_VAR, &self.home)
            .env("HOME", &user)
            .env("USERPROFILE", &user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CLAUDE_PID")
            .env_remove("HIVE_LAUNCHED_SESSION")
            .env_remove(LAUNCHED_VERSION)
            .stdin(Stdio::piped())
    }

    /// Puts `value` into the vault.
    fn guards(&self, value: &str) {
        let mut command = hive();
        command.args(["secrets", "add", HANDLE, "--everywhere"]);
        let mut child = self
            .of(&mut command)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|why| panic!("the binary runs: {why}"));
        let mut input = child.stdin.take().expect("its input");
        input.write_all(value.as_bytes()).expect("it reads");
        drop(input);
        let ended = child.wait_with_output().expect("it ends");
        let said = String::from_utf8_lossy(&ended.stderr);
        assert!(ended.status.success(), "{said}");
    }

    /// What the harness reads of the hook `input`: of the launch, or of the person's own session.
    fn hook(&self, of_a_launch: bool, input: &str) -> String {
        let mut command = hive();
        command.args(["hook", "claude-code"]);
        let (_, version) = TESTED.last().expect("a version that was tested");
        let command = self.of(&mut command);
        if of_a_launch {
            command.arg(LAUNCHED_WORD).env(LAUNCHED_VERSION, version);
        }
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("the binary runs: {why}"));
        let mut writes = child.stdin.take().expect("its input");
        writes.write_all(input.as_bytes()).expect("it reads");
        drop(writes);
        let mut said = String::new();
        let mut reads = child.stdout.take().expect("its output");
        reads.read_to_string(&mut said).expect("a text");
        child.wait().expect("it ends");
        said
    }

    /// Has the clients of the home find a daemon at `port`.
    fn serves_at(&self, port: u16) {
        let file = read_api_file(&self.home).unwrap_or_else(|why| panic!("api.json: {why}"));
        write_api_file(&self.home, &ApiFile { port, ..file })
            .unwrap_or_else(|why| panic!("api.json: {why}"));
    }
}

/// The daemon as the binary starts it, until its standard input ends.
struct Daemon(Child);

impl Daemon {
    fn start(place: &Place) -> Self {
        let errors = place.made.folder().join("daemon.err");
        let file = File::create(&errors).unwrap_or_else(|why| panic!("a file: {why}"));
        let mut command = hive();
        command.args(["daemon", "--until-stdin-ends"]);
        let child = place
            .of(&mut command)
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

/// The hooks of `session` in which `secret` stands: at the prompt, at the call and at its result.
fn hooks_with(secret: &str, session: &str) -> [String; 3] {
    let result = json!({"stdout": format!("it is {secret}"), "stderr": ""});
    hooks_of(
        session,
        &format!("connect with {secret}"),
        &format!("deploy --with '{secret}'"),
        &result,
    )
}

/// The hooks of the launched session whose text is `length` bytes long and ends with `secret`.
fn long_hooks_with(secret: &str, length: usize) -> [String; 3] {
    let text = format!("{}{secret}", "a word ".repeat((length - secret.len()) / 7));
    hooks_of(
        &launched(0),
        &text,
        &text,
        &json!({"stdout": text, "stderr": ""}),
    )
}

/// The hooks of `session` with this prompt, this command and this result.
fn hooks_of(session: &str, prompt: &str, command: &str, response: &Value) -> [String; 3] {
    let hook = |point: &str, more: Value| {
        let mut hook = json!({
            "session_id": session, "cwd": "/work/shop", "hook_event_name": point, "prompt_id": "prompt-1",
            "permission_mode": "default",
        });
        let keys = hook.as_object_mut().expect("an object");
        keys.extend(more.as_object().expect("an object").clone());
        hook.to_string()
    };
    let call = |id: &str, command: &str| json!({"tool_name": "Bash", "tool_use_id": id, "tool_input": {"command": command}});
    let mut result = call("call-2", "just show");
    result["tool_response"] = response.clone();
    [
        hook("UserPromptSubmit", json!({"prompt": prompt})),
        hook("PreToolUse", call("call-1", command)),
        hook("PostToolUse", result),
    ]
}

/// What the harness reads where the text of the door `nth` of [`hooks_with`] does not go on.
const HOLDS: [&str; 3] = [
    r#""decision":"block""#,
    r#""permissionDecision":"deny""#,
    "updatedToolOutput",
];

/// Whether `said` holds back what passed the door `nth`, and names neither secret.
fn is_held(nth: usize, said: &str, secret: &str) -> bool {
    !said.contains(secret) && said.contains(HOLDS[nth])
}

/// Holds each door of the launched session where no daemon judges, and that the reason says `why`.
fn all_are_held(place: &Place, secret: &str, what: &str, why: &str) {
    for (nth, input) in hooks_with(secret, &launched(0)).iter().enumerate() {
        let said = place.hook(true, input);
        assert!(is_held(nth, &said, secret), "{what}, {nth}: {said}");
        // The rule that closes a call says by itself that nobody could ask it.
        assert!(nth == 1 || said.contains(why), "{what}, {nth}: {said}");
    }
}

/// How long the texts are whose end holds a value: up to the most that the daemon takes, and past it.
const LENGTHS: [usize; 4] = [256 << 10, 1 << 20, HOOK_MOST - 1024, HOOK_MOST + 1024];

/// A value at the end of a long text goes on at no door. Each answer counts, and the test prints which of them say
/// what stands in the text, and how long each took.
#[test]
fn no_value_goes_on_at_the_end_of_a_long_text() {
    let canary = Canary::new(308, 1);
    let value = String::from_utf8(canary.values()[0].clone()).expect("a value of text");
    let place = Place::new();
    let _daemon = Daemon::start(&place);
    place.guards(&value);
    for length in LENGTHS {
        for (nth, input) in long_hooks_with(&value, length).iter().enumerate() {
            let mut answers = Vec::new();
            for _ in 0..ROUNDS {
                let since = Deadline::after(WAIT);
                let said = place.hook(true, input);
                let took = WAIT.saturating_sub(since.left()).as_millis();
                let start: String = said.chars().take(400).collect();
                assert!(is_held(nth, &said, &value), "{length}, {nth}: {start}");
                answers.push((said.contains(HANDLE), took));
            }
            println!(
                "{length} bytes at the door {nth}, whether it names the handle, and ms: {answers:?}"
            );
        }
    }
}

/// The doors through the program (the module doc).
#[test]
fn no_value_goes_on_through_the_program_whatever_becomes_of_the_daemon() {
    let canary = Canary::new(307, 1);
    let value = String::from_utf8(canary.values()[0].clone()).expect("a value of text");
    let place = Place::new();
    let session = launched(0);
    let daemon = Daemon::start(&place);
    place.guards(&value);
    // The daemon says at its start what of the file does not hold.
    let log = fs::read_to_string(place.made.folder().join("daemon.err")).expect("its log");
    let words = "what does not hold in `sanitizer.toml` is not looked for, at line 7: ";
    assert!(log.contains(words), "{log}");

    // While it serves. Each answer holds the text back, and one says what stood in it, once the machine lets the
    // rules answer in time.
    for (secret, says) in [(value.as_str(), HANDLE), (OF_THE_FILE, "shop")] {
        for (nth, input) in hooks_with(secret, &session).iter().enumerate() {
            let mut last = String::new();
            let is_judged = (0..AGAIN).any(|_| {
                last = place.hook(true, input);
                assert!(is_held(nth, &last, secret), "{nth}: {last}");
                last.contains(says)
            });
            assert!(
                is_judged,
                "nobody says what stands at the door {nth}: {last}"
            );
        }
    }
    // After a `/clear`.
    let cleared = "7c1e9c2d-7a40-4f3e-9d61-000000000001";
    for (nth, input) in hooks_with(&value, cleared).iter().enumerate() {
        let said = place.hook(true, input);
        assert!(is_held(nth, &said, &value), "{nth}: {said}");
        assert!(said.contains(CLEARED), "{nth}: {said}");
    }
    let by_hand = "8c1e9c2d-7a40-4f3e-9d61-000000000002";
    for input in hooks_with(&value, by_hand) {
        let said = place.hook(false, &input);
        assert!(!HOLDS.iter().any(|holds| said.contains(holds)), "{said}");
    }

    // One took the connection and says nothing.
    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the system");
    let port = silent.local_addr().expect("its address").port();
    let served_at = read_api_file(&place.home).expect("api.json").port;
    thread::spawn(move || {
        let held: Vec<_> = silent.incoming().collect();
        drop(held);
    });
    place.serves_at(port);
    all_are_held(&place, &value, "a silent one", "does not answer");
    place.serves_at(served_at);

    // None is there, and then one says that it starts, which opens nothing.
    daemon.stop();
    let kept = |home: &Path| waiting(home).expect("the spool reads").len();
    let [prompt, call, result] = hooks_with(&value, &session);
    for (says, why) in [(false, "does not answer"), (true, "is starting")] {
        let begun = says.then(|| Starting::begin(&place.home));
        let before = kept(&place.home);
        assert_eq!(place.hook(true, &prompt), "", "no daemon runs");
        assert_eq!(kept(&place.home), before + 1, "the spool keeps the prompt");
        let refused = place.hook(true, &call);
        assert!(is_held(1, &refused, &value), "{refused}");
        let given = place.hook(true, &result);
        assert!(is_held(2, &given, &value) && given.contains(why), "{given}");
        drop(begun);
    }
}
