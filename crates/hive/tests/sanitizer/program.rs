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
//! A key of Hive itself goes on at no door either, and `hive open`, the page, `hive steer` and the hooks of the form
//! `http` go on with it, also once the daemon was started again.
//!
//! The length of a text opens no door: a value at the end of one goes on nowhere, where it is searched in time, where
//! it is not, and where the input is too long for the daemon and the hook answers by itself.

use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use hive::cli::client::{Client, read_answer};
use hive::daemon::home::{HOME_VAR, read_api_file, write_api_file};
use hive::daemon::hook_key;
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::launched::part::{KEPT, SESSIONS};
use hive::daemon::sources::pause;
use hive::daemon::spool::waiting;
use hive::daemon::starting::Starting;
use hive_api::contract::door::{API_FILE, ApiFile};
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

/// Asks the daemon at `port` on a connection of its own with the credential `key`, and gives the status and the body.
fn asked(port: u16, asks: &str, key: Option<&str>, body: &str) -> (u16, String) {
    let key = key.map_or_else(String::new, |key| {
        format!("Authorization: Bearer {key}\r\n")
    });
    let request = format!(
        "{asks} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{key}Content-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    stream.write_all(request.as_bytes()).expect("it is written");
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let read = read_answer(&answer).unwrap_or_else(|| panic!("no answer to {asks}"));
    let body = String::from_utf8(read.body).expect("a body of text");
    (read.status, body)
}

/// The files below `folder` in which `value` stands.
fn holding(folder: &Path, value: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding(&path, value));
        } else if fs::read(&path).is_ok_and(|bytes| {
            (bytes.windows(value.len())).any(|window| window == value.as_bytes())
        }) {
            found.push(path);
        }
    }
    found
}

impl Place {
    /// What `hive <words>` over the home ends with and prints on both of its outputs.
    fn runs(&self, words: &[&str]) -> (Option<i32>, String) {
        let mut command = hive();
        let output = (self.of(&mut command).args(words).stdin(Stdio::null()))
            .output()
            .expect("the binary runs");
        let said = [output.stdout, output.stderr].concat();
        (
            output.status.code(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }

    /// Holds that `value` goes on at no door of the launched session, and that each door names `handle` for it.
    fn names(&self, value: &str, handle: &str) {
        for (nth, input) in hooks_with(value, &launched(0)).iter().enumerate() {
            let mut last = String::new();
            let is_named = (0..AGAIN).any(|_| {
                last = self.hook(true, input);
                assert!(is_held(nth, &last, value), "{handle}, {nth}: {last}");
                last.contains(handle)
            });
            assert!(is_named, "{handle} at the door {nth}: {last}");
        }
    }

    /// Holds that what carries a key of Hive itself works as it is meant to: `hive open` and the page that it opens,
    /// `hive steer`, and a hook of the form `http` with the key `of_hooks`.
    fn ways_are_open(&self, of_hooks: &str) {
        let port = read_api_file(&self.home).expect("api.json").port;
        let (code, said) = self.runs(&["open", "--print"]);
        assert_eq!(code, Some(0), "{said}");
        let (_, once) = said.split_once("#code=").expect("an address with a code");
        let once = once.split_whitespace().next().expect("a code");
        let (status, opened) = asked(
            port,
            "POST /v1/open",
            None,
            &json!({"code": once}).to_string(),
        );
        assert_eq!(status, 200, "{opened}");
        let opened: Value = serde_json::from_str(&opened).expect("a body of JSON");
        let page = opened["token"].as_str().expect("the credential of a page");
        let (status, said) = asked(port, "GET /v1/sessions", Some(page), "");
        assert_eq!(status, 200, "{said}");
        // Steer is off in this build, which the daemon says once it took the token.
        let (code, said) = self.runs(&["steer", "pause", "019af463-8f9b-7101-8203-040506070809"]);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains("steer"), "{said}");
        let by_hand = "9c1e9c2d-7a40-4f3e-9d61-000000000003";
        let [prompt, ..] = hooks_with("a word", by_hand);
        let (status, said) = asked(port, "POST /hooks/claude-code", Some(of_hooks), &prompt);
        assert_eq!(status, 200, "{said}");
    }
}

/// The keys of Hive itself, which stand in its home, go on at no door, and whatever Hive does with them goes on. A
/// daemon that starts again draws another token, which is known from then on.
#[test]
fn a_key_of_hive_itself_goes_on_at_no_door_and_opens_what_it_opened() {
    let place = Place::new();
    let mut daemon = Daemon::start(&place);
    let made = Client::find(&place.home)
        .expect("the daemon is found")
        .ask("POST", "/daemon/hook-key", b"{}", WAIT)
        .expect("it answers");
    assert_eq!(made.status, 200);
    let made: Value = serde_json::from_slice(&made.body).expect("a body of JSON");
    let of_hooks = made["key"].as_str().expect("the key in the clear");
    let mut before: Option<String> = None;
    for _ in 0..2 {
        let token = read_api_file(&place.home).expect("api.json").token;
        let token = token.as_str().to_owned();
        assert_ne!(before.as_ref(), Some(&token), "a start draws a token");
        place.names(&token, "vault:hive/api-token");
        place.names(of_hooks, "vault:hive/hook-key");
        place.ways_are_open(of_hooks);
        daemon.stop();
        for (value, file) in [(token.as_str(), API_FILE), (of_hooks, hook_key::FILE)] {
            let found = holding(place.made.folder(), value);
            let is_its_own = |path: &PathBuf| path == &place.home.join(file);
            assert!(found.iter().all(is_its_own), "{file}: {found:?}");
        }
        before = Some(token);
        daemon = Daemon::start(&place);
    }
    daemon.stop();
}
