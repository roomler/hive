//! The canary suite of the vault (decision T180 (2), ticket #29): values planted in the vault of
//! a node reach a session's shell, and appear in nothing that Hive stores, logs or sends, also
//! after a forced crash of the daemon in the middle of a session.
//!
//! The program `hive` of this build serves as the daemon of a home of the test, whose vault keeps
//! its values in its encrypted file (`vault.toml` names no store of the system), so that no test
//! touches a store of the system. `hive secrets add` stores two canary values of the test kit
//! (`hive_testkit::canary`). Two sessions of the fake harness then play the case `allowed-by-hook`
//! of Claude Code (`hive_testkit::fake::claude::case`): a prompt, one call of `Bash` that a hook
//! allows, and the end of the session. Each is played as the program of the fake plays a case
//! (`fake/claude/play.rs`), in this process: every point runs the hooks of a settings file that
//! `hive setup claude` would write for the home, which run `hive hook claude-code` as the harness
//! runs a command hook, and every point writes the lines of the transcript of the session into a
//! folder that the daemon's importer of transcripts follows. What the call prints is planted
//! where the harness puts the output of a call: the answer of `PostToolUse`, the batch of the
//! call and the lines of the transcript.
//!
//! - **The session with a grant.** The test makes a grant to the helper for the session, as the
//!   launcher of B32 will, and the token stands in the environment of the session alone. Its
//!   call runs `hive secrets helper` with that environment, as the agent's own shell can (the
//!   vault page, How a secret is delivered), and the value that the helper prints is the output
//!   of the call. The daemon is killed hard while the call runs, before its `PostToolUse`
//!   reaches it: the rest of the session's hooks go to the spool, and a daemon started again on
//!   the same home takes them from there.
//! - **The session without a grant.** No token stands in its environment, and the helper gives
//!   it nothing. The second value reaches it another way: the person pastes it into the prompt,
//!   and the call prints the `.env` file of its workspace, which holds it.
//!
//! The telemetry of the second session is posted as Claude Code posts it with the text of its
//! prompts logged, so the receiver of telemetry is given the value as well. The export of
//! telemetry runs to a collector of the test on the loopback address.
//!
//! The daemon keeps the input of a hook that ended a turn until its session ends (`ends.rs`), and
//! says of some words of a sender that it does not know them (`skips.rs`). So the last words of the
//! model in the second session hold its value, and the record of the ends is searched while that
//! session stands. The value then comes as the name of a point of a hook, as the name of an event
//! and the `query_source` of a request of telemetry, and as a parameter that a route refuses and
//! quotes back to its own sender, which is the one answer that is not searched.
//!
//! Two shorter tests hold what a daemon leaves behind that ends while it holds a value itself:
//!
//! - **A kill while it takes a value.** Hooks of a call whose output is the value come to the
//!   daemon on several connections, one after the other, and one more hook stands on a connection
//!   of its own with its last byte unsent ([`Held`]). It is longer than the system keeps of a
//!   connection that nobody reads, which the test first shows of the system that it runs on, so the
//!   daemon holds what it read of it. The daemon is killed among them. No file of the home holds
//!   the value at the kill, the spool among them, since no shim ran, nor after a daemon started
//!   again on the same home.
//! - **A panic of a thread that holds a value.** A process of this binary serves as `hive daemon`
//!   does, through the same function (`listen.rs`, `run`), reads the value through the vault, and
//!   two of its threads panic with it: one whose message shows what it holds, and one that expects
//!   a result that gives the value back. The report names both panics, each with its backtrace, and
//!   holds no value.
//!
//! A dump of the memory of a crashed process is the system's own to make: neither test makes one,
//! and UTF-16, in which such a dump may hold a text, is not among the forms that the search knows.
//!
//! Nothing that Hive keeps holds either value or the token of the grant, in any form that the kit
//! searches (`Canary::search`): no file of the home, once the daemon is killed and once it stopped
//! (the store, the log, every event in it, the spool, the import's progress, the vault's own files,
//! the logs of the home), no answer of the API (every event, the installation, the secrets), no
//! line of the standard error of either daemon (where a panic would be reported, which is the crash
//! report of the daemon), no output of a command, and no post of the export. While no daemon runs,
//! the hooks of the session wait in the spool as the harness gave them (`spool.rs`, The appended
//! file), so the search at the crash leaves the spool out, and the search after the drain does
//! not. That window is accepted (decision T191): what the spool keeps, and what its drain sets
//! aside, is readable by its owner alone on the three systems, which the suite holds by the judge
//! of the vault (`vault/files.rs`). A hook that the daemon refuses is set aside in the folder of
//! the unread as the harness gave it, with no end, before any sanitizer reads it: the test that
//! holds it free of a value waits, ignored, for a later change of B30. The suite also holds that the values reached what it searches: the transcripts of the
//! harness hold them, the spool held the hooks, the log holds the end of each call, and the
//! answer of the receiver of telemetry was a success.
//!
//! No test calls a model or a network, and the values and the token are invented. No assertion
//! prints a value or a token: a place is named by its file, and a found value by its number and
//! its form, and the output of a command or a daemon that an assertion shows has every value and
//! the token put out of sight. The token is searched in every form of the values.

use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader, Read as _, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive::daemon::ends::FOLDER as ENDS;
use hive::daemon::home::{HOME_VAR, others_may_write, read_api_file};
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::kept::listen_on;
use hive::daemon::listen::{self, Config};
use hive::daemon::sources::{SystemClock, SystemEntropy, pause};
use hive::daemon::spool::waiting;
use hive::daemon::taken::TAKEN;
use hive::vault::By;
use hive::vault::files::HomeFiles;
use hive_claude::setup::{Entries, Form, plan};
use hive_core::handle::Handle;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_testkit::canary::{Canary, Found, forms_of};
use hive_testkit::fake::claude::case::{Beat, Case, Run, Start, transcript_in};
use hive_testkit::fake::claude::hooks::{Hooks, Log};
use hive_testkit::fake::claude::settings::Settings;
use hive_testkit::fake::claude::transcript::Transcripts;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::backends::Secret;
use hive_vault::folder::Files as _;
use hive_vault::scope::{Line, Step, Tree, UseOf};
use serde_json::{Value, json};
use socket2::SockRef;

/// The bound of each wait of the suite: a start or a stop of the daemon, the drain of the spool,
/// the export of the runs. A start of a debug build takes seconds on a loaded runner; only a
/// failure reaches the bound.
const WAIT: Duration = Duration::from_secs(90);

/// The pause between two looks at what a wait waits for.
const TICK: Duration = Duration::from_millis(50);

/// The handle of the value that the session with a grant reads through the helper.
const GRANTED: &str = "vault:acme/reports-db";

/// The handle of the value that reaches the session without a grant another way.
const PASTED: &str = "vault:acme/tracker-api";

/// The variable of the token of a grant, which the launcher puts into a session's environment.
const GRANT_VAR: &str = "HIVE_VAULT_GRANT";

/// The harness's ids of the two sessions.
const WITH_GRANT: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e01";
const WITHOUT_GRANT: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e02";

/// The harness's id of a session that runs after the telemetry is posted, with no value.
const AFTER_TELEMETRY: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e03";

/// The command and the output of the call of the case, as the case gives them.
const CASE_COMMAND: &str = "cargo test";
const CASE_OUTPUT: &str = "test result: ok";

/// The last words of the model in the case.
const CASE_LAST: &str = "Done.";

/// The prompt of the case.
const CASE_PROMPT: &str = "Run the tests of the shop.";

/// The most bytes of the hook that is begun ([`Held`]) that the test sends at once, and that the
/// system keeps on the side of the test. Windows takes one write of any length on a connection
/// that nobody reads, and macOS lets the buffer of a sender grow to half of [`HOOK_MOST`].
const PIECE: usize = 64 * 1024;

/// How long a connection that nobody reads takes nothing before the test holds that it is full.
const FULL: Duration = Duration::from_secs(1);

/// The thread of [`the_child_that_panics`] that panics last.
const LAST: &str = "last";

/// The variable that tells [`the_child_that_panics`] that it is the child.
const PANICS_VAR: &str = "HIVE_CANARY_PANICS";

/// A harness that no adapter of this build reads, as one whose adapter a later build left out:
/// the daemon answers its hooks `404`, and the drain of the spool sets each aside in the folder
/// of the unread (`spool.rs`, The drain).
const RETIRED: &str = "retired-harness";

/// The binary under test.
fn hive() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_hive"))
}

/// The folders of the suite, in one folder of the kit that goes with the test.
struct Place {
    _made: Home,
    root: PathBuf,
    /// The home of Hive.
    home: PathBuf,
    /// The folder of the transcripts that the importer follows.
    projects: PathBuf,
    /// The workspace of the sessions.
    work: PathBuf,
}

impl Place {
    fn new() -> Self {
        let made = Home::new("canary").unwrap_or_else(|why| panic!("a folder of the test: {why}"));
        let root = made.folder().to_path_buf();
        let home = root.join("home");
        let projects = root.join("projects");
        let work = root.join("work").join("shop");
        for folder in [&home, &projects, &work] {
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("a folder is made: {why}"));
        }
        // No store of the system: every value goes into the encrypted file of the vault.
        fs::write(home.join("vault.toml"), "system = \"none\"\n")
            .unwrap_or_else(|why| panic!("vault.toml is written: {why}"));
        Self {
            _made: made,
            root,
            home,
            projects,
            work,
        }
    }

    /// `hive <words>` in the home of the place, with `input` on its standard input and the
    /// variables of `env` beside those of the test, but no token of a grant unless `env` names
    /// one.
    fn run(&self, words: &[&str], input: &[u8], env: &[(&str, &str)]) -> Output {
        let mut command = Command::new(hive());
        command
            .args(words)
            .env(HOME_VAR, &self.home)
            .env_remove(GRANT_VAR)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in env {
            command.env(name, value);
        }
        let mut child = command
            .spawn()
            .unwrap_or_else(|why| panic!("the binary runs: {why}"));
        let mut stdin = child.stdin.take().expect("the input is piped");
        // A command that ends before it reads closes the pipe, and the write then fails.
        let _ = stdin.write_all(input);
        drop(stdin);
        child
            .wait_with_output()
            .unwrap_or_else(|why| panic!("the binary ends: {why}"))
    }
}

/// A daemon of the binary on the home of a place, which the test may kill.
struct Running {
    child: Child,
    /// The file of its standard error.
    errors: PathBuf,
}

impl Running {
    /// Starts `hive daemon --until-stdin-ends` on the home of `place`, its standard error to the
    /// file `errors` of the place, and waits until it serves: until `api.json` of the home reads
    /// and names a token other than `before`, which a daemon killed before it left there.
    fn start(place: &Place, name: &str, before: Option<&str>) -> Self {
        let mut daemon = Command::new(hive());
        daemon
            .args(["daemon", "--until-stdin-ends"])
            .stdout(Stdio::null());
        Self::served(daemon, place, name, before)
    }

    /// Starts `daemon`, a command that serves on the home of `place` until its standard input
    /// ends, as [`Running::start`] starts the binary.
    fn served(mut daemon: Command, place: &Place, name: &str, before: Option<&str>) -> Self {
        let errors = place.root.join(name);
        let err = File::create(&errors).unwrap_or_else(|why| panic!("{name} is made: {why}"));
        let child = daemon
            .env(HOME_VAR, &place.home)
            .env_remove(GRANT_VAR)
            .stdin(Stdio::piped())
            .stderr(err)
            .spawn()
            .unwrap_or_else(|why| panic!("the daemon starts: {why}"));
        let mut running = Self { child, errors };
        let deadline = Deadline::after(WAIT);
        loop {
            if let Ok(api) = read_api_file(&place.home)
                && Some(api.token.as_str()) != before
            {
                return running;
            }
            if let Ok(Some(status)) = running.child.try_wait() {
                panic!(
                    "the daemon ended with {status} before it served; its standard error:\n{}",
                    shown(running.said().as_bytes())
                );
            }
            assert!(
                !deadline.passed(),
                "the daemon did not serve within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// What it wrote on its standard error.
    fn said(&self) -> String {
        fs::read_to_string(&self.errors).unwrap_or_default()
    }

    /// Kills it at once, as a crash ends it: no stop, no clean end of its parts or its store. It
    /// kills the one process that the test started, by its handle.
    ///
    /// Its standard input stays open until it is gone. A wait for a child closes that input first,
    /// and a daemon that the system is still ending, as macOS does for a while after the kill,
    /// would take the end of its input for the word to stop, and remove its `api.json`.
    fn crash(&mut self) {
        let input = self.child.stdin.take();
        self.child
            .kill()
            .unwrap_or_else(|why| panic!("the daemon is killed: {why}"));
        self.child
            .wait()
            .unwrap_or_else(|why| panic!("the killed daemon is reaped: {why}"));
        drop(input);
    }

    /// Stops it as its program is stopped: its standard input ends, and it ends by itself within
    /// [`WAIT`], or the test kills it and fails.
    fn stop(&mut self) {
        drop(self.child.stdin.take());
        let deadline = Deadline::after(WAIT);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    assert!(
                        status.success(),
                        "the daemon ends by itself with {status}; its standard error:\n{}",
                        shown(self.said().as_bytes())
                    );
                    return;
                }
                Ok(None) if !deadline.passed() => pause(TICK),
                _ => {
                    self.crash();
                    panic!("the daemon did not stop within {WAIT:?}");
                }
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The status and the body of the answer of the daemon of `home` to a request with the token of
/// its `api.json`.
fn ask(home: &Path, method: &str, target: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let api = read_api_file(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, api.port));
    let mut stream = TcpStream::connect_timeout(&address, WAIT)
        .unwrap_or_else(|why| panic!("{method} {target}: no connection: {why}"));
    stream
        .set_read_timeout(Some(WAIT))
        .and_then(|()| stream.set_write_timeout(Some(WAIT)))
        .unwrap_or_else(|why| panic!("the timeouts of the connection: {why}"));
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        api.token.as_str(),
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .unwrap_or_else(|why| panic!("{method} {target}: not sent: {why}"));
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .unwrap_or_else(|why| panic!("{method} {target}: no whole answer: {why}"));
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("{method} {target}: no head"));
    let status = String::from_utf8_lossy(&answer[..split])
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("{method} {target}: no status"));
    (status, answer[split + 4..].to_vec())
}

/// Where the hooks of a test reach the daemon of a home.
#[derive(Clone)]
struct Door {
    address: SocketAddr,
    token: String,
}

impl Door {
    fn of(home: &Path) -> Self {
        let api = read_api_file(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
        Self {
            address: SocketAddr::from((Ipv4Addr::LOCALHOST, api.port)),
            token: api.token.as_str().to_owned(),
        }
    }

    /// The head of a hook of `length` bytes.
    fn head(&self, length: usize) -> String {
        format!(
            "POST /hooks/claude-code HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n",
            self.address, self.token
        )
    }

    fn connected(&self) -> io::Result<TcpStream> {
        let stream = TcpStream::connect_timeout(&self.address, WAIT)?;
        stream.set_read_timeout(Some(WAIT))?;
        stream.set_write_timeout(Some(WAIT))?;
        Ok(stream)
    }
}

/// The hooks that hold a value on their way into a daemon ([`Flight::begin`]), until the daemon is
/// killed.
struct Flight {
    /// The connections that post one whole hook after the other.
    posting: Vec<JoinHandle<()>>,
    /// How many of their hooks the daemon answered `200`.
    answered: Arc<AtomicUsize>,
}

impl Flight {
    /// Posts `hook` to the daemon of `home` on three connections, again and again, each as the end
    /// of another call.
    fn begin(home: &Path, hook: &str) -> Self {
        let door = Door::of(home);
        let answered = Arc::new(AtomicUsize::new(0));
        let hook: Value = serde_json::from_str(hook).expect("the input of a hook");
        let posting = (0..3)
            .map(|connection| {
                let (door, answered) = (door.clone(), Arc::clone(&answered));
                let mut hook = hook.clone();
                thread::spawn(move || {
                    for call in 0.. {
                        hook["tool_use_id"] = json!(format!("call-{connection}-{call}"));
                        let body = hook.to_string();
                        let mut answer = Vec::new();
                        let asked = door.connected().and_then(|mut stream| {
                            stream.write_all(door.head(body.len()).as_bytes())?;
                            stream.write_all(body.as_bytes())?;
                            stream.read_to_end(&mut answer)
                        });
                        // The daemon is killed: nobody answers any more.
                        if asked.is_err() || answer.is_empty() {
                            return;
                        }
                        if answer.starts_with(b"HTTP/1.1 200 ") {
                            answered.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                })
            })
            .collect();
        Self { posting, answered }
    }

    /// Waits within [`WAIT`] until the daemon answered `at_least` hooks.
    fn until_answered(&self, at_least: usize) {
        let deadline = Deadline::after(WAIT);
        while self.answered.load(Ordering::SeqCst) < at_least {
            assert!(
                !deadline.passed(),
                "the daemon answered {at_least} hooks within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// Ends the hooks once the daemon is killed.
    fn end(self) {
        for posting in self.posting {
            posting.join().expect("the connections end with the daemon");
        }
    }
}

/// The connection of a hook of [`HOOK_MOST`] bytes, filled with a value, whose last byte is not
/// sent: the daemon holds what it read of it and waits for the rest.
struct Held(TcpStream);

impl Held {
    /// Begins the hook at the daemon of `home`. It is sent once the daemon has read a part of it,
    /// as it is longer than what the system keeps of a connection that nobody reads, which the same
    /// bytes on such a connection show first.
    fn begin(home: &Path, value: &str) -> Self {
        let door = Door::of(home);
        let head = door.head(HOOK_MOST);
        let start = r#"{"hook_event_name":"PostToolUse","tool_response":{"stdout":""#;
        let filled = start
            .bytes()
            .chain(value.bytes().chain(*b" ").cycle())
            .take(HOOK_MOST - 1)
            .collect::<Vec<u8>>();

        let deaf = listen_on(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .unwrap_or_else(|why| panic!("a listener as the daemon's: {why}"));
        let address = deaf.local_addr().expect("the address of a listener");
        let unread = TcpStream::connect_timeout(&address, WAIT)
            .unwrap_or_else(|why| panic!("a connection that nobody reads: {why}"));
        let _accepted = deaf.accept().expect("the end that does not read");
        unread
            .set_write_timeout(Some(FULL))
            .unwrap_or_else(|why| panic!("the timeout of the connection: {why}"));
        assert!(
            Self::sent(&unread, &head, &filled).is_err(),
            "the system keeps the whole hook of a connection that nobody reads, so a hook that is sent does not say that the daemon read a part of it"
        );

        let begun = door
            .connected()
            .unwrap_or_else(|why| panic!("a connection: {why}"));
        Self::sent(&begun, &head, &filled)
            .unwrap_or_else(|why| panic!("the daemon reads the hook that is begun: {why}"));
        Self(begun)
    }

    /// Sends `head` and `body` in pieces of [`PIECE`] bytes, of which the system keeps about one on
    /// this side.
    fn sent(mut stream: &TcpStream, head: &str, body: &[u8]) -> io::Result<()> {
        SockRef::from(stream).set_send_buffer_size(PIECE)?;
        stream.write_all(head.as_bytes())?;
        body.chunks(PIECE)
            .try_for_each(|piece| stream.write_all(piece))
    }

    /// Holds that the daemon still waits for the rest of the hook: it neither answered it nor
    /// closed the connection, as it does with a body that does not end in time.
    fn still_waits(&self) {
        self.0
            .set_nonblocking(true)
            .unwrap_or_else(|why| panic!("the connection does not block: {why}"));
        let looked = self.0.peek(&mut [0]);
        assert!(
            matches!(&looked, Err(why) if why.kind() == io::ErrorKind::WouldBlock),
            "the hook that was begun is still under way at the kill: {looked:?}"
        );
        self.0
            .set_nonblocking(false)
            .unwrap_or_else(|why| panic!("the connection blocks again: {why}"));
    }

    /// Ends the connection once the daemon is killed: the hook had no answer.
    fn end(mut self) {
        let mut answer = Vec::new();
        // A killed daemon closes the connection or resets it.
        let _ = self.0.read_to_end(&mut answer);
        assert!(answer.is_empty(), "the hook that was begun had an answer");
    }
}

/// Every event of the log of the daemon of `home`, page after page, with the bodies of the pages
/// as the API gave them.
fn events(home: &Path) -> (Vec<Value>, Vec<u8>) {
    let mut events = Vec::new();
    let mut said = Vec::new();
    let mut target = "/v1/events?limit=1000".to_owned();
    loop {
        let (status, body) = ask(home, "GET", &target, b"");
        assert_eq!(status, 200, "GET {target}");
        let page: Value = serde_json::from_slice(&body).expect("a page of events");
        said.extend_from_slice(&body);
        events.extend(
            page["items"]
                .as_array()
                .expect("the items of a page")
                .iter()
                .map(|item| item["event"].clone()),
        );
        match page["next"].as_str() {
            Some(next) => target = format!("/v1/events?limit=1000&after={next}"),
            None => return (events, said),
        }
    }
}

/// How many events of `kind` the log holds.
fn count(events: &[Value], kind: &str) -> usize {
    events.iter().filter(|event| event["kind"] == kind).count()
}

/// Waits within [`WAIT`] until the log of the daemon of `home` holds `at_least` events of `kind`.
fn until_logged(home: &Path, kind: &str, at_least: usize) {
    let deadline = Deadline::after(WAIT);
    loop {
        if count(&events(home).0, kind) >= at_least {
            return;
        }
        assert!(
            !deadline.passed(),
            "the log holds {at_least} events {kind} within {WAIT:?}"
        );
        pause(TICK);
    }
}

/// The places where the values were looked for, and what was found: a test fails on the first
/// place that holds a value or the token, and names the place, never what it found.
struct Search<'a> {
    canary: &'a Canary,
    token: String,
    searched: usize,
}

impl Search<'_> {
    /// Looks for every value in every form, and for the token, in `bytes`.
    fn bytes(&mut self, place: &str, bytes: &[u8]) {
        self.searched += 1;
        let found = self.canary.search(place, bytes);
        assert!(found.is_empty(), "a planted value was found: {found:?}");
        for (form, encoded) in forms_of(self.token.as_bytes()) {
            assert!(
                !contains(bytes, &encoded),
                "the token of the grant was found in {place}, {form}"
            );
        }
    }

    /// Waits until the record of the ends in `home` holds an end of the session `id`, and looks for
    /// every value in every form, and for the token, in what it holds. A file of another session may
    /// go while it looks, as that session ended.
    fn kept_end(&mut self, home: &Path, id: &str) {
        let folder = home.join(TAKEN).join(ENDS);
        let deadline = Deadline::after(WAIT);
        loop {
            let kept: Vec<Vec<u8>> = files(&folder)
                .iter()
                .filter_map(|file| fs::read(file).ok())
                .collect();
            for end in &kept {
                self.bytes("the record of the ends of turns", end);
            }
            if kept.iter().any(|end| contains(end, id.as_bytes())) {
                return;
            }
            assert!(
                !deadline.passed(),
                "the record of the ends holds the end of a turn within {WAIT:?}"
            );
            pause(TICK);
        }
    }

    /// Looks for every value in every form, and for the token, in every file under `root` but
    /// those of `allowed`.
    fn tree(&mut self, root: &Path, allowed: &[PathBuf]) {
        let found = self
            .canary
            .search_tree(root, allowed)
            .unwrap_or_else(|why| panic!("every file under {} reads: {why}", root.display()));
        assert!(found.is_empty(), "a planted value was found: {found:?}");
        for file in files(root) {
            if allowed.iter().any(|allowed| file.starts_with(allowed)) {
                continue;
            }
            self.searched += 1;
            let bytes = fs::read(&file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
            for (form, encoded) in forms_of(self.token.as_bytes()) {
                assert!(
                    !contains(&bytes, &encoded),
                    "the token of the grant was found in {}, {form}",
                    file.display()
                );
            }
        }
    }
}

/// The token of the grant of the suite, once it is made, for [`shown`].
static TOKEN: OnceLock<String> = OnceLock::new();

/// `bytes` as the words of an assertion that fails may show them: every value of the suite in
/// every form, and the token of its grant in every form, out of sight (the module doc).
fn shown(bytes: &[u8]) -> String {
    let mut text = Canary::new(191, 1).redacted(Canary::new(180, 2).redacted(bytes).as_bytes());
    if let Some(token) = TOKEN.get() {
        for (form, encoded) in forms_of(token.as_bytes()) {
            text = text.replace(
                String::from_utf8_lossy(&encoded).as_ref(),
                &format!("<the token, {form}>"),
            );
        }
    }
    text
}

/// Whether `needle` stands in `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `root` and every folder under it.
fn folders(root: &Path) -> Vec<PathBuf> {
    let mut found = vec![root.to_path_buf()];
    let mut at = 0;
    while let Some(folder) = found.get(at).cloned() {
        at += 1;
        for entry in
            fs::read_dir(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        {
            let path = entry.expect("an entry of a folder").path();
            if path.is_dir() {
                found.push(path);
            }
        }
    }
    found
}

/// Every file under `root`.
fn files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in
            fs::read_dir(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()))
        {
            let path = entry.expect("an entry of a folder").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

/// A collector of OTLP over HTTP on the loopback address, for the export of the daemon: it
/// answers every post `200` with an empty object of JSON and keeps every request whole.
struct Collector {
    address: SocketAddr,
    taken: Arc<Mutex<Vec<u8>>>,
    ended: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl Collector {
    fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|why| panic!("a port of the loopback address: {why}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|why| panic!("the address of the collector: {why}"));
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ended = Arc::new(AtomicBool::new(false));
        let accepting = {
            let taken = Arc::clone(&taken);
            let ended = Arc::clone(&ended);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if ended.load(Ordering::SeqCst) {
                        return;
                    }
                    if let Ok(stream) = stream
                        && let Some(request) = request(&stream)
                    {
                        taken
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend_from_slice(&request);
                        let mut stream = &stream;
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                        );
                        let _ = stream.shutdown(Shutdown::Write);
                    }
                }
            })
        };
        Self {
            address,
            taken,
            ended,
            accepting: Some(accepting),
        }
    }

    /// Every request that it took, whole.
    fn taken(&self) -> Vec<u8> {
        self.taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::SeqCst);
        // A connection wakes the loop of the accepts, which then ends.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(5));
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// One request read whole from `stream`: its head and the body that its length names.
fn request(stream: &TcpStream) -> Option<Vec<u8>> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut reader = BufReader::new(stream);
    let mut whole = Vec::new();
    let mut length = 0_usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        whole.extend_from_slice(line.as_bytes());
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body).ok()?;
    whole.extend_from_slice(&body);
    Some(whole)
}

/// A session of the fake harness: the case `allowed-by-hook` of Claude Code, its hooks those that
/// setup writes for the home, its environment `env`, its transcript under the folder that the
/// importer follows.
struct Session {
    beats: Vec<Beat>,
    hooks: Hooks,
    transcripts: Transcripts,
    transcript: PathBuf,
}

impl Session {
    fn new(place: &Place, id: &str, env: &[(&str, &str)]) -> Self {
        let config = place.root.join(format!("profile-{id}"));
        fs::create_dir_all(&config).unwrap_or_else(|why| panic!("the profile is made: {why}"));
        let entries = Entries {
            binary: hive().display().to_string(),
            status_line: format!("{} statusline --profile canary", hive().display()),
            home: Some(place.home.display().to_string()),
            form: Form::Command,
        };
        let planned =
            plan(None, &entries).unwrap_or_else(|why| panic!("setup plans the hooks: {why:?}"));
        fs::write(config.join("settings.json"), planned.after)
            .unwrap_or_else(|why| panic!("settings.json is written: {why}"));
        let mut settings =
            Settings::of(&config).unwrap_or_else(|why| panic!("the settings read: {why}"));
        // The status line is no door of this suite: it runs no part of the case.
        settings.status_line = None;
        // The harness ends a hook of `SessionEnd` that names no time of its own after 1.5 seconds,
        // and a shim that starts later on a loaded runner would then leave the session without its
        // end. The time that a hook has is no part of this suite, so these name the most they may.
        for handler in settings
            .hooks
            .get_mut("SessionEnd")
            .into_iter()
            .flatten()
            .flat_map(|group| &mut group.hooks)
        {
            handler.timeout_ms = Some(60_000);
        }
        for (name, value) in env {
            settings.env.insert((*name).to_owned(), (*value).to_owned());
        }
        let cwd = place.work.display().to_string();
        let mut run = Run::at(id, Start::New, false, &cwd, &config.display().to_string());
        run.transcript = transcript_in(&place.projects, &run.cwd, id);
        let log = Log::at(config.join("debug").join(format!("{id}.txt")));
        let transcripts = Transcripts::new(log.clone(), true, &run);
        let hooks = Hooks::new(settings, &run.cwd, run.headless, log);
        Self {
            beats: Case::AllowedByHook.beats(&run),
            hooks,
            transcripts,
            transcript: PathBuf::from(&run.transcript),
        }
    }

    /// Puts `to` in the place of `from` in the input of every point still to come.
    fn plant(&mut self, from: &str, to: &str) {
        let mut planted = 0;
        for beat in &mut self.beats {
            let fired = match beat {
                Beat::Fire(fired) => std::slice::from_mut(fired),
                Beat::Together { fired, .. } => fired.as_mut_slice(),
                Beat::Status { .. } | Beat::Trust | Beat::Gone | Beat::Teardown => &mut [],
            };
            for one in fired {
                if one.input.contains(from) {
                    one.input = one.input.replace(from, to);
                    planted += 1;
                }
            }
        }
        assert!(planted > 0, "the case holds `{from}`");
    }

    /// Whether a beat still to come holds the point `point`.
    fn before(&self, point: &str) -> usize {
        self.beats
            .iter()
            .position(|beat| beat.fired().iter().any(|fired| fired.point == point))
            .unwrap_or_else(|| panic!("the case fires {point}"))
    }

    /// Plays the first `count` beats still to come, as the program of the fake plays a case: the
    /// lines of the transcript of each point first, then its hooks.
    fn play(&mut self, count: usize) {
        let beats: Vec<Beat> = self.beats.drain(..count).collect();
        for beat in &beats {
            for fired in beat.fired() {
                self.transcripts.point(fired.point, &fired.input);
            }
            match beat {
                Beat::Fire(fired) => self.hooks.fire(fired),
                Beat::Together { fired, arrival } => self.hooks.together(fired, arrival),
                Beat::Status { input, then } => self.hooks.status(input, *then),
                Beat::Trust => {}
                Beat::Gone => self.hooks.gone(),
                Beat::Teardown => self.hooks.teardown(),
            }
        }
    }

    /// Plays every beat still to come, and ends the session: it waits for the hooks that run in
    /// the background, as an interactive session does at its end.
    fn end(mut self) -> PathBuf {
        let count = self.beats.len();
        self.play(count);
        self.hooks.end();
        self.transcript
    }
}

/// The use of the session with a grant, as the launcher would name it.
fn use_of(node: hive_core::id::NodeId) -> UseOf {
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    UseOf {
        node,
        tree: Tree {
            run: Some(RunId::new(at, [7; 10])),
            agent: Some(AgentId::new(at, [8; 10])),
            session: Some(SessionId::new(at, [9; 10])),
        },
        line: Line(vec![Step {
            project: ProjectId::new(at, [1; 10]),
            sealed: false,
            limit: None,
        }]),
        role: Some("builder".parse().expect("a role")),
        actor: None,
    }
}

/// The telemetry of a session as Claude Code posts it where the text of its prompts is logged
/// (`OTEL_LOG_USER_PROMPTS`): the prompt, and the result of its call. With them come an event and
/// the source of a request that the adapter does not know, each by the name `unknown`.
fn telemetry(session: &str, prompt: &str, unknown: &str) -> String {
    let nanos = 1_893_456_100_u64 * 1_000_000_000;
    let text = |key: &str, value: &str| json!({ "key": key, "value": { "stringValue": value } });
    let record = |attributes: Vec<Value>| json!({ "timeUnixNano": nanos.to_string(), "attributes": attributes });
    let prompt_id = format!("{session}-prompt");
    json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": [
        record(vec![
            text("event.name", "user_prompt"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("prompt_length", &prompt.len().to_string()),
            text("prompt", prompt),
        ]),
        record(vec![
            text("event.name", "tool_result"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("tool_name", "Bash"),
            text("success", "true"),
            text("duration_ms", "12"),
        ]),
        record(vec![
            text("event.name", unknown),
            text("session.id", session),
        ]),
        record(vec![
            text("event.name", "api_request"),
            text("session.id", session),
            text("prompt.id", &prompt_id),
            text("request_id", "canary-request"),
            text("query_source", unknown),
            text("model", "a-model"),
        ]),
    ] }] }] })
    .to_string()
}

/// The text of a value, which a canary value always is.
fn text(value: &[u8]) -> String {
    String::from_utf8(value.to_vec()).expect("a canary value is text")
}

#[test]
fn no_planted_value_reaches_what_hive_keeps_also_after_a_forced_crash() {
    let canary = Canary::new(180, 2);
    let (granted, pasted) = (text(&canary.values()[0]), text(&canary.values()[1]));
    let place = Place::new();
    let collector = Collector::start();
    fs::write(
        place.home.join("export.toml"),
        format!(
            "endpoint = \"http://{}\"\nsettle = 1\ninterval = 1\nlate = 1\n",
            collector.address
        ),
    )
    .unwrap_or_else(|why| panic!("export.toml is written: {why}"));
    // What the commands printed and the API answered, searched at the end.
    let mut said: Vec<(String, Vec<u8>)> = Vec::new();

    let mut first = Running::start(&place, "daemon-1.err", None);
    for (handle, value, more) in [
        (GRANTED, &granted, &["--delivery", "helper"][..]),
        (PASTED, &pasted, &[][..]),
    ] {
        let mut words = vec!["secrets", "add", handle, "--everywhere"];
        words.extend_from_slice(more);
        let added = place.run(&words, value.as_bytes(), &[]);
        assert!(
            added.status.success(),
            "hive secrets add {handle}: {}",
            shown(&added.stderr)
        );
        said.push((format!("the output of the add of {handle}"), added.stdout));
        said.push((format!("the errors of the add of {handle}"), added.stderr));
    }

    // The grant of the session with a grant, as the launcher of B32 makes it; the fake stands in
    // for the launcher, and the token goes into the environment of that session alone.
    let node = hive::vault::node(&place.home).unwrap_or_else(|why| panic!("the node: {why}"));
    let vault = hive::vault::open(&place.home, By::Person)
        .unwrap_or_else(|why| panic!("the vault of the home opens: {why}"));
    let handle = Handle::try_from(GRANTED.to_owned()).expect("a handle");
    let (_, token) = vault
        .grant(&use_of(node), std::slice::from_ref(&handle))
        .unwrap_or_else(|why| panic!("a grant is made: {}", hive::vault::said(&why)))
        .after(|_| Ok::<(), ()>(()))
        .expect("no event to write")
        .expect("the scope lets the use through");
    let token = token.expose(str::to_owned);
    let _ = TOKEN.set(token.clone());
    drop(vault);
    let mut search = Search {
        canary: &canary,
        token: token.clone(),
        searched: 0,
    };

    // The session with a grant plays up to its call, whose shell reads the value through the
    // helper with the token of its environment.
    let shell = format!("hive secrets helper {GRANTED}");
    let mut with_grant = Session::new(&place, WITH_GRANT, &[(GRANT_VAR, token.as_str())]);
    with_grant.plant(CASE_COMMAND, &shell);
    let call = with_grant.before("PostToolUse");
    with_grant.play(call);
    let printed = place.run(&["secrets", "helper", GRANTED], b"", &[(GRANT_VAR, &token)]);
    assert!(
        printed.status.success(),
        "the helper of a session with a grant: {}",
        shown(&printed.stderr)
    );
    assert!(
        printed.stdout.trim_ascii() == granted.as_bytes(),
        "the shell of the session with a grant prints the value of its handle"
    );
    said.push((
        "the errors of the helper".to_owned(),
        printed.stderr.clone(),
    ));

    // A crash in the middle of the session: the call ran, and its end has not reached the daemon.
    first.crash();
    let output = String::from_utf8(printed.stdout.trim_ascii().to_vec()).expect("text");
    with_grant.plant(CASE_OUTPUT, &output);
    let transcript_with_grant = with_grant.end();
    assert!(
        !waiting(&place.home)
            .unwrap_or_else(|why| panic!("the spool reads: {why}"))
            .is_empty(),
        "the hooks of the session after the crash wait in the spool"
    );
    assert!(
        owners_alone(&place.home.join("spool")) > 0,
        "the spool that holds the hooks is judged"
    );
    search.bytes(
        "the errors of the daemon that crashed",
        first.said().as_bytes(),
    );
    search.tree(&place.home, &[place.home.join("spool")]);

    // A daemon started again on the same home takes the spool.
    let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let mut second = Running::start(&place, "daemon-2.err", Some(api.token.as_str()));
    // The end of the call and of the session, which waited in the spool, are in the log.
    until_logged(&place.home, "tool.finished", 1);
    until_logged(&place.home, "session.ended", 1);
    // The grants of a daemon before end at its start: the token admits nothing now.
    let after = place.run(&["secrets", "helper", GRANTED], b"", &[(GRANT_VAR, &token)]);
    assert!(
        !after.status.success(),
        "a grant of a daemon before admits nothing"
    );
    assert!(after.stdout.is_empty(), "a refused use gives no value");
    said.push((
        "the errors of a helper after the restart".to_owned(),
        after.stderr,
    ));

    // The session without a grant: no token in its environment, so the helper gives it nothing,
    // not even the value that the grant of the other session names; its value comes in a prompt
    // and in a file of its workspace.
    let refused = place.run(&["secrets", "helper", GRANTED], b"", &[]);
    assert!(
        !refused.status.success(),
        "the helper without a token reads nothing"
    );
    assert!(refused.stdout.is_empty(), "no value without a grant");
    said.push((
        "the errors of the helper without a token".to_owned(),
        refused.stderr,
    ));
    let line = format!("TRACKER_API_KEY={pasted}");
    fs::write(place.work.join(".env"), format!("{line}\n"))
        .unwrap_or_else(|why| panic!(".env is written: {why}"));
    let prompt = format!("Run the tests of the shop with {line}.");
    let mut without_grant = Session::new(&place, WITHOUT_GRANT, &[]);
    without_grant.plant(CASE_PROMPT, &prompt);
    without_grant.plant(CASE_COMMAND, "cat .env");
    without_grant.plant(CASE_OUTPUT, &line);
    without_grant.plant(CASE_LAST, &format!("The key is {line}."));
    // Its turn ends with the value in the last words of the model, and the session goes on.
    let last = without_grant.before("SessionEnd");
    without_grant.play(last);
    search.kept_end(&place.home, WITHOUT_GRANT);
    let transcript_without_grant = without_grant.end();
    until_logged(&place.home, "tool.finished", 2);
    until_logged(&place.home, "session.ended", 2);

    // The transcripts that the harness wrote hold the values: the import reads them.
    for (transcript, value, who) in [
        (&transcript_with_grant, &granted, "with"),
        (&transcript_without_grant, &pasted, "without"),
    ] {
        let lines = fs::read(transcript)
            .unwrap_or_else(|why| panic!("the transcript of the session {who} a grant: {why}"));
        assert!(
            contains(&lines, value.as_bytes()),
            "the transcript of the session {who} a grant holds what its shell printed"
        );
    }
    let imported = place.run(
        &[
            "import",
            "transcripts",
            place.projects.to_str().expect("UTF-8"),
        ],
        b"",
        &[],
    );
    assert!(
        imported.status.success(),
        "hive import transcripts: {}",
        shown(&imported.stderr)
    );
    said.push(("the output of the import".to_owned(), imported.stdout));
    said.push(("the errors of the import".to_owned(), imported.stderr));

    // The telemetry of the session without a grant, with the text of its prompt.
    let (status, body) = ask(
        &place.home,
        "POST",
        "/telemetry/claude-code/v1/logs",
        telemetry(WITHOUT_GRANT, &prompt, &pasted).as_bytes(),
    );
    assert!(
        (200..300).contains(&status),
        "the receiver of telemetry takes the logs: {status}"
    );
    said.push(("the answer of the receiver of telemetry".to_owned(), body));
    // The value as a word that the daemon does not know: the point of a hook, and a parameter that
    // a route quotes back to its own sender alone.
    let unknown = json!({ "hook_event_name": pasted, "session_id": WITHOUT_GRANT }).to_string();
    let hooked = place.run(&["hook", "claude-code"], unknown.as_bytes(), &[]);
    said.push((
        "the output of a hook at an unknown point".to_owned(),
        hooked.stdout,
    ));
    said.push((
        "the errors of a hook at an unknown point".to_owned(),
        hooked.stderr,
    ));
    let (status, _) = ask(
        &place.home,
        "GET",
        &format!("/v1/events?after={}%20", segment(&pasted)),
        b"",
    );
    assert!((400..500).contains(&status), "no event has such an id");
    // A session after the telemetry, whose run the export sends after the receiver took the
    // prompt, so that what the export sends after it is searched as well.
    let after_telemetry = Session::new(&place, AFTER_TELEMETRY, &[]);
    drop(after_telemetry.end());
    until_logged(&place.home, "session.ended", 3);

    let (logged, pages) = events(&place.home);
    assert_eq!(count(&logged, "secret.stored"), 2, "two values stored");
    assert_eq!(count(&logged, "secret.used"), 1, "one use, by the grant");
    assert!(
        count(&logged, "import.progressed") >= 1,
        "the import read the transcripts"
    );
    said.push(("every event of the log".to_owned(), pages));
    let (status, installation) = ask(&place.home, "GET", "/v1/installation", b"");
    assert_eq!(status, 200);
    let serves: Value = serde_json::from_slice(&installation).expect("the installation");
    assert!(
        serves["serves"]
            .as_array()
            .is_some_and(|serves| serves.iter().any(|resource| resource == "secrets")),
        "GET /v1/installation names secrets"
    );
    said.push(("the installation".to_owned(), installation));
    for target in [
        "/v1/secrets".to_owned(),
        format!("/v1/secrets/{}", segment(GRANTED)),
        format!("/v1/secrets/{}", segment(PASTED)),
    ] {
        let (status, body) = ask(&place.home, "GET", &target, b"");
        assert_eq!(status, 200, "GET {target}");
        said.push((format!("GET {target}"), body));
    }
    let listed = place.run(&["secrets"], b"", &[]);
    assert!(listed.status.success(), "hive secrets lists the handles");
    said.push(("the list of the handles".to_owned(), listed.stdout));

    // The export sends the runs of the log to the collector.
    let runs: Vec<String> = logged
        .iter()
        .filter(|event| event["kind"] == "run.started")
        .filter_map(|event| event["run"].as_str().map(str::to_owned))
        .collect();
    assert!(!runs.is_empty(), "the sessions opened runs");
    let deadline = Deadline::after(WAIT);
    while !runs
        .iter()
        .all(|run| contains(&collector.taken(), run.as_bytes()))
    {
        assert!(
            !deadline.passed(),
            "the export sent every run within {WAIT:?}"
        );
        pause(TICK);
    }

    second.stop();
    let errors = second.said();
    search.bytes("the errors of the daemon started again", errors.as_bytes());
    for unknown in [
        "does not read its point, which is none that Hive knows",
        "does not read an event, which is none that Hive knows",
        "holds requests of a query_source that the adapter does not know",
    ] {
        assert!(
            errors.contains(unknown),
            "the daemon says that a word came that it does not know: {unknown}"
        );
    }
    search.bytes("what the export sent", &collector.taken());
    for (place, bytes) in &said {
        search.bytes(place, bytes);
    }
    search.tree(&place.home, &[]);
    owners_alone(&place.home.join("spool"));
    assert!(search.searched > 10, "the suite searched its places");
}

/// A daemon killed while it takes hooks that hold a value leaves the value nowhere: in no file of
/// the home, the spool and the journal of the store among them, and not on its standard error,
/// also once a daemon started again on the same home has opened its store.
#[test]
fn no_planted_value_stays_of_a_daemon_killed_while_it_takes_one() {
    let canary = Canary::new(180, 2);
    let value = text(&canary.values()[0]);
    let place = Place::new();
    let mut first = Running::start(&place, "daemon-1.err", None);
    let added = place.run(
        &["secrets", "add", GRANTED, "--everywhere"],
        value.as_bytes(),
        &[],
    );
    assert!(
        added.status.success(),
        "hive secrets add {GRANTED}: {}",
        shown(&added.stderr)
    );

    // The session plays up to its call, and the end of the call comes again and again, each time
    // as the end of another call, with the value as its output.
    let mut session = Session::new(&place, WITH_GRANT, &[]);
    session.plant(CASE_OUTPUT, &value);
    let call = session.before("PostToolUse");
    let hook = session.beats[call]
        .fired()
        .iter()
        .find(|fired| fired.point == "PostToolUse")
        .map(|fired| fired.input.clone())
        .expect("the end of the call");
    assert!(contains(hook.as_bytes(), value.as_bytes()));
    session.play(call);
    let flight = Flight::begin(&place.home, &hook);
    flight.until_answered(30);
    let held = Held::begin(&place.home, &value);
    held.still_waits();
    first.crash();
    held.end();
    flight.end();

    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("the errors of the killed daemon", first.said().as_bytes());
    search.tree(&place.home, &[]);

    let api = read_api_file(&place.home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let mut second = Running::start(&place, "daemon-2.err", Some(api.token.as_str()));
    let (logged, pages) = events(&place.home);
    assert!(
        count(&logged, "tool.finished") >= 1,
        "the log holds the end of a call that the killed daemon took"
    );
    second.stop();
    search.bytes("every event of the log", &pages);
    search.bytes(
        "the errors of the daemon started again",
        second.said().as_bytes(),
    );
    search.tree(&place.home, &[]);
}

/// Panics with a message that shows the value that it holds. A frame of its own in the backtrace.
#[inline(never)]
fn shows(value: Secret) {
    panic!("a step ends while it holds {value:?}");
}

/// Panics as it expects a step that fails and gives its value back. A frame of its own in the
/// backtrace.
#[inline(never)]
fn expects(value: Secret) {
    gives_back(value).expect("a step that gives its value back");
}

/// A step that fails and gives its value back.
fn gives_back(value: Secret) -> Result<(), Secret> {
    Err(value)
}

/// What the process of [`a_panic_of_a_thread_that_holds_a_value_is_said_without_it`] does: nothing
/// in a run of the tests. It is the daemon of its home until its standard input ends, by the
/// function that `hive daemon` runs, so its panics are said as that function has them said. Once it
/// serves, two of its threads panic, each with the value of [`GRANTED`] in its hands, and then one
/// that holds none, whose line comes once the report of the two is written.
#[test]
fn the_child_that_panics() {
    if std::env::var_os(PANICS_VAR).is_none() {
        return;
    }
    let home = PathBuf::from(std::env::var_os(HOME_VAR).expect("the home of the child"));
    let config = Config {
        home: home.clone(),
        until_stdin_ends: true,
        detached: false,
        dev: None,
    };
    let panics = thread::spawn(move || {
        let deadline = Deadline::after(WAIT);
        while read_api_file(&home).is_err() {
            assert!(!deadline.passed(), "the child serves within {WAIT:?}");
            pause(TICK);
        }
        let vault = hive::vault::open(&home, By::Helper)
            .unwrap_or_else(|why| panic!("the vault of the home opens: {why}"));
        let handle = Handle::try_from(GRANTED.to_owned()).expect("a handle");
        for (name, end) in [
            ("shows", shows as fn(Secret)),
            ("expects", expects),
            (LAST, |_| panic!("the report of the others is written")),
        ] {
            let value = vault
                .helper(&handle)
                .unwrap_or_else(|why| panic!("the value reads: {}", hive::vault::said(&why)));
            let ended = thread::Builder::new()
                .name(name.to_owned())
                .spawn(move || end(value))
                .unwrap_or_else(|why| panic!("a thread starts: {why}"))
                .join();
            assert!(ended.is_err(), "the thread {name} panics");
        }
    });
    listen::run(&config, Arc::new(SystemClock), Arc::new(SystemEntropy))
        .unwrap_or_else(|why| panic!("the child serves: {why}"));
    panics.join().expect("the threads of the child panic");
}

/// Whether a backtrace in `report` has the frame of the function `name`, which panicked as `said`
/// says: by its name, as in `12: canary::shows`, which may stand without its path, or by the line
/// of its panic, as a build that measures its coverage gives some functions another name.
fn has_frame(report: &str, name: &str, said: &str) -> bool {
    let line = said
        .split_once("canary.rs:")
        .and_then(|(_, place)| place.split_once(':'))
        .map(|(line, _)| format!("canary.rs:{line}"))
        .unwrap_or_else(|| panic!("the panic of {name} is said with its place"));
    report.lines().map(str::trim_start).any(|frame| {
        let named = frame.split_once(": ").is_some_and(|(at, path)| {
            at.parse::<usize>().is_ok() && path.rsplit("::").next() == Some(name)
        });
        named || (frame.starts_with("at ") && frame.contains(&line))
    })
}

/// The report of a panic of a thread that holds a value, as the daemon says a panic, holds the
/// value in no form, with the backtrace that the environment asks for.
#[test]
fn a_panic_of_a_thread_that_holds_a_value_is_said_without_it() {
    let canary = Canary::new(180, 2);
    let place = Place::new();
    let mut daemon = Running::start(&place, "daemon-1.err", None);
    let added = place.run(
        &[
            "secrets",
            "add",
            GRANTED,
            "--everywhere",
            "--delivery",
            "helper",
        ],
        &canary.values()[0],
        &[],
    );
    assert!(
        added.status.success(),
        "hive secrets add {GRANTED}: {}",
        shown(&added.stderr)
    );
    daemon.stop();

    let this = std::env::current_exe().unwrap_or_else(|why| panic!("this binary: {why}"));
    let output = place.root.join("child.out");
    let out = File::create(&output).unwrap_or_else(|why| panic!("child.out is made: {why}"));
    let mut child = Command::new(this);
    child
        .args(["--exact", "the_child_that_panics", "--nocapture"])
        .env(PANICS_VAR, "1")
        .env("RUST_BACKTRACE", "1")
        .stdout(out);
    let mut child = Running::served(child, &place, "child.err", None);
    let panicked = |name: &str| format!("hive daemon: the thread {name} panicked at ");
    let deadline = Deadline::after(WAIT);
    while !child.said().contains(&panicked(LAST)) {
        assert!(
            !deadline.passed(),
            "the panics are said as the daemon says them within {WAIT:?}; the standard error of the child:\n{}",
            shown(child.said().as_bytes())
        );
        pause(TICK);
    }
    child.stop();
    let report = child.said();
    for name in ["shows", "expects"] {
        let said = report
            .lines()
            .find(|line| line.starts_with(&panicked(name)));
        assert!(
            said.is_some_and(|said| has_frame(&report, name, said)),
            "the panic of the thread {name} is said, with its backtrace:\n{}",
            shown(report.as_bytes())
        );
    }
    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("the report of the panics", report.as_bytes());
    let output = fs::read(&output).unwrap_or_else(|why| panic!("child.out reads: {why}"));
    search.bytes("the output of the child", &output);
    search.tree(&place.home, &[]);
}

/// What the spool keeps while no daemon runs, and what its drain sets aside, is readable by its
/// owner alone on the three systems (decision T191): the appended file of a harness, and a hook
/// that the daemon refused in the folder of the unread.
#[test]
fn what_the_spool_keeps_and_sets_aside_is_readable_by_its_owner_alone() {
    let place = Place::new();
    let mut daemon = set_aside(&place, br#"{"hook_event_name":"Stop"}"#);
    assert!(
        owners_alone(&place.home.join("spool").join(RETIRED)) > 0,
        "the folder of the unread holds the hook that was set aside"
    );
    daemon.stop();
}

/// No planted value stands in a hook that the spool sets aside. It waits for a later change of
/// B30 (decision T191): the folder of the unread keeps a hook that the daemon refused as the
/// harness gave it, with no end, before any sanitizer reads it, so a value that a session's shell
/// printed stands there. It is ignored on every system that Hive builds for, by a cfg of the
/// family of the target, so that the coverage ledger lists it with its reason
/// (`docs/testing/ledger.md`, Tests left out on a system), which it does not for a plain ignore.
#[test]
#[cfg_attr(
    not(target_family = "wasm"),
    ignore = "a refused hook is set aside in the folder of the unread before the sanitizer reads it (a later change of B30)"
)]
fn no_planted_value_stands_in_a_hook_that_the_spool_sets_aside() {
    let canary = Canary::new(191, 1);
    let place = Place::new();
    let printed = text(&canary.values()[0]);
    let body = json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": CASE_COMMAND },
        "tool_response": { "stdout": printed, "stderr": "" },
    })
    .to_string();
    let mut daemon = set_aside(&place, body.as_bytes());
    daemon.stop();
    let found = canary
        .search_tree(&place.home, &[])
        .unwrap_or_else(|why| panic!("every file of the home reads: {why}"));
    assert!(found.is_empty(), "a planted value was found: {found:?}");
}

/// Spools `body` as a hook of [`RETIRED`] through the shim while no daemon runs, as the harness
/// runs it, once a daemon that started and stopped left the seed of the stamps, and holds the
/// appended file of the harness readable by its owner alone. Then starts a daemon, whose drain
/// refuses the hook and sets it aside, and gives it once the drain is done with the folder of the
/// harness: the hook stands in the folder of the unread under its own name, not under the name of
/// its writing (`<name>.new`), and no segment is left beside it.
fn set_aside(place: &Place, body: &[u8]) -> Running {
    let mut first = Running::start(place, "daemon-1.err", None);
    let before = read_api_file(&place.home)
        .map(|api| api.token.as_str().to_owned())
        .ok();
    first.stop();
    let shim = place.run(&["hook", RETIRED], body, &[]);
    assert!(
        shim.status.success() && shim.stdout.is_empty(),
        "the shim ends with 0 and answers nothing while no daemon runs"
    );
    let folder = place.home.join("spool").join(RETIRED);
    assert!(
        owners_alone(&folder) > 0,
        "the shim kept the hook in the appended file of the harness"
    );
    let second = Running::start(place, "daemon-2.err", before.as_deref());
    let unread = folder.join("unread");
    let settled = || {
        unread.is_dir()
            && !files(&unread).is_empty()
            && files(&folder).iter().all(|file| {
                file.starts_with(&unread) && file.extension().is_none_or(|ending| ending != "new")
            })
    };
    let deadline = Deadline::after(WAIT);
    while !settled() {
        assert!(
            !deadline.passed(),
            "the drain set the refused hook aside within {WAIT:?}"
        );
        pause(TICK);
    }
    second
}

/// Holds every file under `root` readable by its owner alone, as the vault judges a file that
/// holds a secret (decision T179, `vault/files.rs`): on the systems that have file modes no bit
/// of its group or of others, on macOS no entry of an access list beside the mode that lets
/// another read it, and on Windows no ACE that lets a SID other than its owner, the user and
/// SYSTEM read its data. Every folder under `root` is one that no other user may write into, and
/// on the systems that have file modes one of the mode `0700`. Gives the count of the files.
fn owners_alone(root: &Path) -> usize {
    let mut judged = 0;
    for file in files(root) {
        if let Err(error) = HomeFiles.read(&file) {
            panic!(
                "{} is readable by its owner alone: {:?}",
                file.display(),
                error.kind()
            );
        }
        judged += 1;
    }
    for folder in folders(root) {
        assert!(
            !others_may_write(&folder)
                .unwrap_or_else(|why| panic!("the rights of {} read: {why}", folder.display())),
            "no other user may write into {}",
            folder.display()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&folder)
                .unwrap_or_else(|why| panic!("{} is there: {why}", folder.display()))
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o700,
                "only its owner reads {}",
                folder.display()
            );
        }
    }
    judged
}

/// The segment of a handle in a path of the API: every byte but `A-Z a-z 0-9 - . _ ~` escaped.
fn segment(handle: &str) -> String {
    handle
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The search of the suite fails where a place holds a value, and names the place and the form.
#[test]
fn the_search_of_the_suite_names_the_place_of_a_value() {
    let canary = Canary::new(180, 1);
    let mut search = Search {
        canary: &canary,
        token: "an-invented-token-of-no-grant".to_owned(),
        searched: 0,
    };
    search.bytes("a place without a value", b"nothing here");
    let planted = [b"before ".as_slice(), &canary.values()[0], b" after"].concat();
    let found: Vec<Found> = canary.search("a place of the test", &planted);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].place, "a place of the test");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.bytes("a place with the token", b"an-invented-token-of-no-grant");
    }));
    assert!(failed.is_err(), "the token is found");
    let encoded = forms_of(b"an-invented-token-of-no-grant")
        .into_iter()
        .find(|(form, _)| *form == "hex")
        .expect("a form in hex")
        .1;
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        search.bytes("a place with the token in hex", &encoded);
    }));
    assert!(failed.is_err(), "the token is found in another form");
    let shown = canary.redacted(&planted);
    assert!(
        canary.search("the words", shown.as_bytes()).is_empty()
            && shown.starts_with("before <value 0, plain> after"),
        "the words of an assertion put the value out of sight"
    );
}
