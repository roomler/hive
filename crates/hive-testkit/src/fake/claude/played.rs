//! The cases of `case.rs` and the rules of `hooks.rs`, played live by the program: a case runs as
//! a process of its own in a folder of the test, and its settings file registers a hook of the
//! command form on every point, the shim of the program, which sends each input to a recorder of
//! the test on the loopback. The recorder holds what arrived and how it answered, in their order,
//! and holds an answer back where a test says so. No test waits for a time: a hold ends where the
//! input that a test waits for arrives, or where the hook was killed. A test that registers a
//! handler of the type `http` points it at the recorder, which books the headers of each request
//! and answers with the status that the test says.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Value, json};

use super::hooks::{CLAUDECODE, PID, PROJECT_DIR, SESSION_ID, SYSTEM};
use super::play::{CLOSED_TERMINAL, ENDED_TREE, NOT_TRUSTED, QUESTION};
use super::settings::{CONFIG_DIR, Shells};
use crate::fake::args::live::{Process, Scratch, WAIT, the_program};
use crate::fake::args::{CASE, DIALECT, ORDER, TELEMETRY, TRANSCRIPT};
use crate::runner::process::Deadline;

/// Every point that the cases fire, each of which the settings of a test register.
const POINTS: &[&str] = &[
    "Setup",
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "UserPromptExpansion",
    "PreToolUse",
    "PermissionRequest",
    "PermissionDenied",
    "PostToolUse",
    "PostToolUseFailure",
    "PostToolBatch",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "Interrupt",
    "Notification",
    "MessageDisplay",
    "PreSkillShellCommand",
    "PreCompact",
    "PostCompact",
    "PreModelSwitch",
    "PostModelSwitch",
];

/// The name under which the recorder books a run of the status line.
const STATUS: &str = "status line";

/// The name under which the recorder books a body of telemetry.
const LOGS: &str = "telemetry";

/// The path at which the recorder takes the bodies of telemetry, Hive's route of the logs of
/// Claude Code.
const LOGS_PATH: &str = "/telemetry/claude-code/v1/logs";

/// The timeout, in seconds, of the handler of `SessionEnd` that a test does not name. The hooks of
/// `SessionEnd` share a budget of 1.5 s, which the process of a hook can miss as it starts on a
/// busy node; its own timeout raises the budget, as the harness lets it.
const SESSION_END_OWN: u64 = 30;

/// How often a hold looks whether the hook that waits for its answer is gone.
const HOLD_LOOK: Duration = Duration::from_millis(20);

/// What the recorder saw, in its order.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Seen {
    /// An input of this point arrived.
    Arrived(String),
    /// The answer to an input of this point was sent.
    Answered(String),
    /// The hook of an input of this point was gone before its answer.
    Dropped(String),
}

impl Seen {
    /// The point that it saw.
    fn point(&self) -> &str {
        match self {
            Self::Arrived(point) | Self::Answered(point) | Self::Dropped(point) => point,
        }
    }

    /// Whether it saw the end of an input of this point: its answer, or its hook gone.
    fn ends(&self, point: &str) -> bool {
        !matches!(self, Self::Arrived(_)) && self.point() == point
    }
}

/// How the recorder answers an input of a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hold {
    /// At once.
    Now,
    /// Once an input of this point arrived.
    Until(&'static str),
    /// Once an input of this point was answered.
    Answered(&'static str),
    /// Once this many inputs of this point arrived, this one among them.
    Count(&'static str, usize),
    /// Never: until its hook is gone or the recorder ends.
    Never,
    /// Once the test released it ([`Recorder::release`]), after the end of the program: a hook
    /// whose connection is still open then gets its answer, and one whose connection ended does
    /// not. The system closes the connection of a program that it ended some time after the
    /// program is gone ([`GONE_WAIT`]).
    Released,
}

/// What the recorder holds, under its lock.
#[derive(Default)]
struct Book {
    seen: Vec<Seen>,
    /// Each input that arrived, with its point, in their order.
    inputs: Vec<(String, Value)>,
    /// The headers of the request of each input, with its point, in their order.
    heads: Vec<(String, Vec<(String, String)>)>,
    /// What the shim `env` reported, for each input that it sent.
    reports: Vec<Report>,
    /// Each input of a hook that names a transcript in `transcript_path`, with the text of that
    /// file as the input arrived, where it was there.
    found: Vec<(Value, String)>,
    /// Whether the test released the inputs held [`Hold::Released`].
    released: bool,
    ending: bool,
}

/// What the shim `env` reported of its environment, with the point of its input.
#[derive(Clone, Debug)]
struct Report {
    point: String,
    input: Value,
    /// The names of all its variables.
    names: Vec<String>,
    /// The values of those that a harness sets.
    values: Value,
    /// The words that it got after its address.
    words: Vec<String>,
}

impl Book {
    fn arrived(&self, point: &str) -> usize {
        self.seen
            .iter()
            .filter(|seen| matches!(seen, Seen::Arrived(one) if one == point))
            .count()
    }

    fn answered(&self, point: &str) -> bool {
        self.seen
            .iter()
            .any(|seen| matches!(seen, Seen::Answered(one) if one == point))
    }
}

/// How the recorder answers the hook of an input of a point: with nothing, or with a text that
/// the shim prints.
type Says = fn(&str) -> &'static str;

/// The status with which the recorder answers the hook of an input of a point.
type Status = fn(&str) -> u16;

/// The recorder: a server of the loopback that takes each connection on a thread of its own.
struct Recorder {
    address: SocketAddr,
    shared: Arc<(Mutex<Book>, Condvar)>,
    accepting: Option<JoinHandle<()>>,
}

impl Recorder {
    fn start(hold: fn(&str, &Value) -> Hold, says: Says, status: Status) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|error| panic!("the recorder did not bind: {error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("the recorder has no address: {error}"));
        let shared = Arc::new((Mutex::new(Book::default()), Condvar::new()));
        let book = Arc::clone(&shared);
        let accepting = thread::spawn(move || {
            for stream in listener.incoming() {
                if lock(&book.0).ending {
                    return;
                }
                if let Ok(stream) = stream {
                    let book = Arc::clone(&book);
                    thread::spawn(move || serve(&stream, &book, hold, (says, status)));
                }
            }
        });
        Self {
            address,
            shared,
            accepting: Some(accepting),
        }
    }

    /// The URL of a hook of the type `http` that posts its input here.
    fn url(&self) -> String {
        format!("http://{}/hooks/claude-code", self.address)
    }

    /// The headers of the requests of the inputs of one point, in their order.
    fn heads(&self, point: &str) -> Vec<Vec<(String, String)>> {
        lock(&self.shared.0)
            .heads
            .iter()
            .filter(|(one, _)| one == point)
            .map(|(_, head)| head.clone())
            .collect()
    }

    /// The command of a hook in the exec form, which sends its input here.
    fn hook(&self) -> Value {
        json!({
            "type": "command",
            "command": the_program().display().to_string(),
            "args": ["shim", "hook", "--to", self.address.to_string()],
        })
    }

    /// The same command in the shell form, the program in double quotes.
    fn hook_line(&self) -> String {
        format!(
            "\"{}\" shim hook --to {}",
            the_program().display(),
            self.address
        )
    }

    /// The shim that reports its environment, in the exec form.
    fn env_hook(&self) -> Value {
        json!({
            "type": "command",
            "command": the_program().display().to_string(),
            "args": ["shim", "env", "--to", self.address.to_string()],
        })
    }

    /// The same as the command of a status line, in the shell form.
    fn env_line(&self) -> String {
        format!(
            "\"{}\" shim env --to {}",
            the_program().display(),
            self.address
        )
    }

    /// The status line in the exec form, with no shell.
    fn status_exec(&self) -> Value {
        json!({
            "type": "command",
            "command": the_program().display().to_string(),
            "args": ["shim", "status-line", "--to", self.address.to_string()],
        })
    }

    /// The command of the status line, in the shell form.
    fn status_line(&self) -> String {
        format!(
            "\"{}\" shim status-line --to {}",
            the_program().display(),
            self.address
        )
    }

    /// Waits within `wait` until what the recorder holds satisfies `ready`, and says whether it
    /// did: the test goes on either way.
    fn within(&self, wait: Duration, ready: impl Fn(&Book) -> bool) -> bool {
        let (lock_of, signal) = &*self.shared;
        let by = Deadline::after(wait);
        let mut book = lock(lock_of);
        while !ready(&book) {
            if by.passed() {
                return false;
            }
            book = signal
                .wait_timeout(book, by.left())
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    /// Waits within [`WAIT`] until what the recorder holds satisfies `ready`, and gives what it
    /// saw.
    fn once(&self, what: &str, ready: impl Fn(&Book) -> bool) -> Vec<Seen> {
        let (lock_of, signal) = &*self.shared;
        let by = Deadline::after(WAIT);
        let mut book = lock(lock_of);
        while !ready(&book) {
            assert!(
                !by.passed(),
                "the recorder did not see {what} within {WAIT:?}: it saw {:?}",
                book.seen
            );
            book = signal
                .wait_timeout(book, by.left())
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        book.seen.clone()
    }

    fn seen(&self) -> Vec<Seen> {
        lock(&self.shared.0).seen.clone()
    }

    fn inputs(&self) -> Vec<(String, Value)> {
        lock(&self.shared.0).inputs.clone()
    }

    /// Answers the inputs held [`Hold::Released`].
    fn release(&self) {
        lock(&self.shared.0).released = true;
        self.shared.1.notify_all();
    }

    fn reports(&self) -> Vec<Report> {
        lock(&self.shared.0).reports.clone()
    }

    fn found(&self) -> Vec<(Value, String)> {
        lock(&self.shared.0).found.clone()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        lock(&self.shared.0).ending = true;
        self.shared.1.notify_all();
        // A connection of its own lets the thread that accepts see the end.
        let _ = TcpStream::connect(self.address);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

fn lock(book: &Mutex<Book>) -> MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One request of HTTP/1.1: its path, its headers and its body.
type Asked = (String, Vec<(String, String)>, Vec<u8>);

/// Reads one request of HTTP/1.1.
fn request(stream: &TcpStream) -> Option<Asked> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split(' ').nth(1)?.to_owned();
    let mut length = 0;
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok()?;
            }
            headers.push((name.to_owned(), value.trim().to_owned()));
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some((path, headers, body))
}

/// Whether the client of a connection whose request was read is gone: a client that waits for
/// its answer sends nothing more, and one that was killed closed its end.
fn gone(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut byte = [0_u8; 1];
    let gone = match (&*stream).read(&mut byte) {
        Ok(_) => true,
        Err(error) => error.kind() != ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    gone
}

/// Serves one connection: books its input, holds its answer as the test says, and answers.
fn serve(
    stream: &TcpStream,
    shared: &Arc<(Mutex<Book>, Condvar)>,
    hold: fn(&str, &Value) -> Hold,
    (says, status): (Says, Status),
) {
    let (book_of, signal) = &**shared;
    let _ = stream.set_read_timeout(Some(WAIT));
    let Some((path, head, body)) = request(stream) else {
        return;
    };
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // The shim `env` sends the input that it got beside its environment: a hook's, or a run's of
    // the status line, which names no point.
    let (input, report) = if path == "/env" {
        let input: Value = body["input"]
            .as_str()
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or(Value::Null);
        (input, Some(body))
    } else {
        (body, None)
    };
    let point = match input["hook_event_name"].as_str() {
        _ if path == LOGS_PATH => LOGS.to_owned(),
        Some(point) if path != "/status-line" => point.to_owned(),
        _ => STATUS.to_owned(),
    };
    // The transcript that a hook names, as the hook found it.
    let found = input["transcript_path"]
        .as_str()
        .and_then(|path| std::fs::read_to_string(path).ok());
    // A body of telemetry is answered at once, with nothing.
    let rule = if point == LOGS {
        Hold::Now
    } else {
        hold(&point, &input)
    };
    let count = {
        let mut book = lock(book_of);
        if let Some(report) = report {
            book.reports.push(Report {
                point: point.clone(),
                input: input.clone(),
                names: serde_json::from_value(report["names"].clone()).unwrap_or_default(),
                words: serde_json::from_value(report["words"].clone()).unwrap_or_default(),
                values: report["values"].clone(),
            });
        }
        if let Some(found) = found {
            book.found.push((input.clone(), found));
        }
        book.seen.push(Seen::Arrived(point.clone()));
        book.heads.push((point.clone(), head));
        book.inputs.push((point.clone(), input));
        signal.notify_all();
        book.inputs.len()
    };
    let by = Deadline::after(WAIT);
    loop {
        let book = lock(book_of);
        let released = match rule {
            Hold::Now => true,
            Hold::Until(other) => book.arrived(other) > 0,
            Hold::Answered(other) => book.answered(other),
            Hold::Count(other, many) => book.arrived(other) >= many,
            Hold::Never => false,
            Hold::Released => book.released,
        };
        if released || book.ending || by.passed() {
            break;
        }
        drop(
            signal
                .wait_timeout(book, HOLD_LOOK)
                .unwrap_or_else(PoisonError::into_inner),
        );
        if gone(stream) {
            let mut book = lock(book_of);
            book.seen.push(Seen::Dropped(point));
            signal.notify_all();
            return;
        }
    }
    // A run of the status line is answered with a line that names its place, and a hook with
    // what the test says.
    let (line, code) = if point == STATUS {
        (format!("line {count}\n"), 200)
    } else if point == LOGS {
        (String::new(), 200)
    } else {
        (says(&point).to_owned(), status(&point))
    };
    let answer = format!(
        "HTTP/1.1 {code} Said\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{line}",
        line.len()
    );
    let seen = if !gone(stream) && (&*stream).write_all(answer.as_bytes()).is_ok() {
        Seen::Answered(point)
    } else {
        Seen::Dropped(point)
    };
    let mut book = lock(book_of);
    book.seen.push(seen);
    signal.notify_all();
}

/// The settings of a test: each point with one handler, `hook`, but where `own` gives others, the
/// status line where one is given, and the variables `env` where the test names some. The handler
/// of `SessionEnd` that the test does not name has a timeout of its own ([`SESSION_END_OWN`]).
fn settings(
    hook: &Value,
    own: &dyn Fn(&str) -> Option<Vec<Value>>,
    status: Option<Value>,
    env: &[(&str, String)],
) -> Value {
    let mut hooks = serde_json::Map::new();
    for point in POINTS {
        let handlers = own(point).unwrap_or_else(|| {
            let mut handler = hook.clone();
            if *point == "SessionEnd" {
                handler["timeout"] = json!(SESSION_END_OWN);
            }
            vec![handler]
        });
        hooks.insert((*point).to_owned(), json!([{ "hooks": handlers }]));
    }
    let mut settings = json!({ "hooks": hooks });
    if let Some(status) = status {
        settings["statusLine"] = status;
    }
    if !env.is_empty() {
        settings["env"] = env
            .iter()
            .map(|(name, value)| ((*name).to_owned(), Value::from(value.as_str())))
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    settings
}

/// A case played to its end.
struct Played {
    recorder: Recorder,
    /// The id of the process that played it.
    pid: u32,
    code: i32,
    /// What it wrote on its standard output.
    out: Vec<String>,
    /// Its debug file.
    log: String,
    /// The folder of the test, kept for a second play of the same session.
    scratch: Scratch,
}

impl Played {
    /// The points of the hooks that arrived, in their order.
    fn points(&self) -> Vec<String> {
        self.recorder
            .seen()
            .into_iter()
            .filter_map(|seen| match seen {
                Seen::Arrived(point) if point != STATUS && point != LOGS => Some(point),
                _ => None,
            })
            .collect()
    }

    /// The inputs of the hooks of one point, in their order.
    fn inputs_of(&self, point: &str) -> Vec<Value> {
        self.recorder
            .inputs()
            .into_iter()
            .filter(|(one, _)| one == point)
            .map(|(_, input)| input)
            .collect()
    }

    /// The lines of the debug file that name a point or the status line.
    fn logged(&self, point: &str) -> Vec<&str> {
        self.log
            .lines()
            .filter(|line| {
                line.starts_with(&format!("Hooks: {point} "))
                    || line.starts_with(&format!("Hooks: {point}:"))
                    || (point == STATUS && line.starts_with("Status line: "))
            })
            .collect()
    }
}

/// The hooks that a test names at a point in the place of the shim of the recorder, or `None`.
type Own = Box<dyn Fn(&str, &Recorder) -> Option<Vec<Value>>>;

/// How a test plays a case.
struct Play {
    case: &'static str,
    flags: Vec<&'static str>,
    order: Option<&'static str>,
    hold: fn(&str, &Value) -> Hold,
    own: Own,
    /// The name of the folder of the session in the folder of the test.
    work: &'static str,
    status: bool,
    /// Whether the status line is in the exec form, with no shell.
    status_exec: bool,
    shell: bool,
    answer: Option<&'static str>,
    says: Says,
    /// The status of the recorder's answers.
    answers: Status,
    /// Whether every hook and the status line are the shim that reports its environment.
    reporting: bool,
    /// Variables of an outer session of the harness, in the environment of the program.
    outer: &'static [(&'static str, &'static str)],
    /// The variables `env` of the settings file.
    env: Vec<(&'static str, String)>,
    /// Other variables of the program, which a test sets for the program alone.
    vars: Vec<(&'static str, OsString)>,
    /// Whether the case writes its transcripts in the folder `transcripts` of the test.
    transcripts: bool,
    /// Whether the case posts its telemetry to the recorder.
    telemetry: bool,
}

impl Play {
    /// A case played interactively, every hook in the exec form answered at once.
    fn of(case: &'static str) -> Self {
        Self {
            case,
            flags: vec!["--session-id", "s1"],
            order: None,
            hold: |_, _| Hold::Now,
            own: Box::new(|_, _| None),
            work: "work",
            status: false,
            status_exec: false,
            shell: false,
            answer: None,
            says: |_| "",
            answers: |_| 200,
            reporting: false,
            outer: &[],
            env: Vec::new(),
            vars: Vec::new(),
            transcripts: false,
            telemetry: false,
        }
    }

    /// Writing its transcripts in the folder `transcripts` of the test, and posting its
    /// telemetry to the recorder.
    fn recording(mut self) -> Self {
        self.transcripts = true;
        self.telemetry = true;
        self
    }

    /// Played headless, with `-p`.
    fn headless(mut self) -> Self {
        self.flags.push("-p");
        self
    }

    fn flags(mut self, flags: &[&'static str]) -> Self {
        self.flags = flags.to_vec();
        self
    }

    fn reversed(mut self) -> Self {
        self.order = Some("reversed");
        self
    }

    fn hold(mut self, hold: fn(&str, &Value) -> Hold) -> Self {
        self.hold = hold;
        self
    }

    fn own(mut self, own: impl Fn(&str, &Recorder) -> Option<Vec<Value>> + 'static) -> Self {
        self.own = Box::new(own);
        self
    }

    /// The session runs in a folder of this name.
    fn in_folder(mut self, work: &'static str) -> Self {
        self.work = work;
        self
    }

    fn with_status(mut self) -> Self {
        self.status = true;
        self
    }

    /// With the status line in the exec form: the run is the shim itself, which a cancel ends
    /// with no shell between them.
    fn with_status_in_exec_form(mut self) -> Self {
        self.status = true;
        self.status_exec = true;
        self
    }

    fn in_shell_form(mut self) -> Self {
        self.shell = true;
        self
    }

    fn answering(mut self, line: &'static str) -> Self {
        self.answer = Some(line);
        self
    }

    fn saying(mut self, says: Says) -> Self {
        self.says = says;
        self
    }

    /// The recorder answers a hook with the status that `status` gives for its point.
    fn answering_with(mut self, status: Status) -> Self {
        self.answers = status;
        self
    }

    /// Every hook and the status line report their environment, and the program runs with
    /// `outer` in its own, as it does in a session of the harness.
    fn reporting(mut self, outer: &'static [(&'static str, &'static str)]) -> Self {
        self.reporting = true;
        self.outer = outer;
        self
    }

    /// The settings file gives every hook and the status line this variable.
    fn with_env(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.env.push((name, value.into()));
        self
    }

    /// The program runs with this variable, and the case is told nothing of it.
    fn with_var(mut self, name: &'static str, value: impl Into<OsString>) -> Self {
        self.vars.push((name, value.into()));
        self
    }

    /// Plays the case in a new folder.
    fn played(self) -> Played {
        self.played_in(Scratch::new())
    }

    /// Plays the case in the folder of a test, whose configuration folder it keeps.
    fn played_in(self, scratch: Scratch) -> Played {
        let config = scratch.path().join("config");
        let work = scratch.path().join(self.work);
        for folder in [&config, &work] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| {
                panic!("the folder {} was not made: {error}", folder.display())
            });
        }
        let recorder = Recorder::start(self.hold, self.says, self.answers);
        let hook = if self.reporting {
            recorder.env_hook()
        } else if self.shell {
            json!({ "type": "command", "command": recorder.hook_line() })
        } else {
            recorder.hook()
        };
        let own = self.own;
        let status = self.status.then(|| {
            if self.status_exec {
                recorder.status_exec()
            } else if self.reporting {
                json!({ "type": "command", "command": recorder.env_line() })
            } else {
                json!({ "type": "command", "command": recorder.status_line() })
            }
        });
        let written = settings(&hook, &|point| own(point, &recorder), status, &self.env);
        std::fs::write(config.join("settings.json"), written.to_string())
            .unwrap_or_else(|error| panic!("the settings of the test were not written: {error}"));
        let mut vars: Vec<(&str, OsString)> = vec![
            (DIALECT, "claude-code".into()),
            (CASE, self.case.into()),
            (CONFIG_DIR, config.clone().into_os_string()),
        ];
        if let Some(order) = self.order {
            vars.push((ORDER, order.into()));
        }
        vars.extend(
            self.outer
                .iter()
                .map(|(name, value)| (*name, (*value).into())),
        );
        vars.extend(self.vars);
        if self.transcripts {
            vars.push((
                TRANSCRIPT,
                scratch.path().join("transcripts").into_os_string(),
            ));
        }
        if self.telemetry {
            vars.push((
                TELEMETRY,
                format!("http://{}{LOGS_PATH}", recorder.address).into(),
            ));
        }
        let mut process = Process::start_in(&self.flags, &vars, &work);
        let pid = process.id();
        if let Some(answer) = self.answer {
            process.send(answer);
        }
        let (out, code) = process.rest();
        let session = self
            .flags
            .iter()
            .position(|flag| *flag == "--session-id" || *flag == "--resume")
            .and_then(|at| self.flags.get(at + 1))
            .copied()
            .unwrap_or_default();
        let session = if self.flags.contains(&"--fork-session") {
            self.flags
                .iter()
                .position(|flag| *flag == "--session-id")
                .and_then(|at| self.flags.get(at + 1))
                .copied()
                .unwrap_or(session)
        } else {
            session
        };
        let log_file: PathBuf = config.join("debug").join(format!("{session}.txt"));
        let log = std::fs::read_to_string(&log_file).unwrap_or_default();
        Played {
            recorder,
            pid,
            code,
            out,
            log,
            scratch,
        }
    }
}

/// Plays a case and holds the points that arrived to `expected`, in their order, and the exit
/// code to 0.
fn holds(play: Play, expected: &[&str]) -> Played {
    let case = play.case;
    let played = play.played();
    assert_eq!(
        played.points(),
        expected,
        "the case `{case}` sent these points: look at the case in crates/hive-testkit/src/fake/claude/case.rs. Its debug file says:\n{}",
        played.log
    );
    played
}

/// The `prompt_id` of an input.
fn prompt_of(input: &Value) -> &str {
    input["prompt_id"].as_str().unwrap_or("")
}

#[test]
fn a_prompt_ends_its_turn_with_stop_and_message_display() {
    let played = holds(
        Play::of("prompt"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, 0);
    let start = &played.inputs_of("SessionStart")[0];
    assert_eq!(start["source"], "startup");
    assert!(start.get("prompt_id").is_none(), "{start}");
    assert_eq!(start["model"], "claude-haiku-5-5");
    let end = &played.inputs_of("SessionEnd")[0];
    assert_eq!(end["reason"], "prompt_input_exit");
    assert_ne!(
        prompt_of(end),
        prompt_of(&played.inputs_of("UserPromptSubmit")[0]),
        "the end by /exit has a prompt_id of its own"
    );
}

#[test]
fn a_resume_keeps_its_session_and_starts_new_prompts() {
    let played = holds(
        Play::of("prompt")
            .headless()
            .flags(&["--resume", "s1", "-p"]),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    let start = &played.inputs_of("SessionStart")[0];
    assert_eq!(start["source"], "resume");
    assert_eq!(start["session_id"], "s1");
    assert_eq!(start["prompt_cache_likely_expired"], true);
    assert!(start.get("scratchpad_dir").is_none(), "headless: {start}");
    let fresh = Play::of("prompt").headless().played();
    assert_ne!(
        prompt_of(&played.inputs_of("UserPromptSubmit")[0]),
        prompt_of(&fresh.inputs_of("UserPromptSubmit")[0]),
        "a resume names prompts that the first run did not"
    );
    assert_eq!(played.inputs_of("SessionEnd")[0]["reason"], "other");
}

#[test]
fn a_fork_starts_a_new_session() {
    let played = holds(
        Play::of("prompt").flags(&[
            "--resume",
            "s1",
            "--fork-session",
            "--session-id",
            "s2",
            "-p",
        ]),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    let start = &played.inputs_of("SessionStart")[0];
    assert_eq!(start["source"], "fork");
    assert_eq!(start["session_id"], "s2");
    assert!(
        start["transcript_path"]
            .as_str()
            .is_some_and(|path| path.ends_with("s2.jsonl")),
        "{start}"
    );
}

#[test]
fn a_resume_closed_before_any_input_twice_says_its_start_and_its_end() {
    let first = holds(
        Play::of("closed-at-once").flags(&["--resume", "s1", "-p"]),
        &["SessionStart", "SessionEnd"],
    );
    let again = holds(
        Play::of("closed-at-once").flags(&["--resume", "s1", "-p"]),
        &["SessionStart", "SessionEnd"],
    )
    .recorder
    .inputs();
    for (_, input) in first.recorder.inputs().iter().chain(&again) {
        assert_eq!(input["session_id"], "s1");
        assert!(input.get("prompt_id").is_none(), "{input}");
    }
    assert_eq!(first.inputs_of("SessionStart")[0]["source"], "resume");
    assert_eq!(first.inputs_of("SessionEnd")[0]["reason"], "other");
}

#[test]
fn a_start_without_a_conversation_runs_setup() {
    let played = holds(
        Play::of("init-only").headless(),
        &["Setup", "SessionStart", "SessionEnd"],
    );
    assert_eq!(played.inputs_of("Setup")[0]["trigger"], "init");
    assert!(played.inputs_of("SessionEnd")[0].get("prompt_id").is_none());
}

#[test]
fn an_end_by_exit_has_a_prompt_id_that_no_prompt_gave() {
    let played = holds(Play::of("exit"), &["SessionStart", "SessionEnd"]);
    let end = &played.inputs_of("SessionEnd")[0];
    assert_eq!(end["reason"], "prompt_input_exit");
    assert!(!prompt_of(end).is_empty(), "{end}");
}

#[test]
fn a_tree_ended_says_nothing_after_its_last_point() {
    let played = holds(
        Play::of("tree-ended").headless(),
        &["SessionStart", "UserPromptSubmit", "PreToolUse"],
    );
    assert_eq!(played.code, ENDED_TREE);
}

#[test]
fn a_closed_terminal_ends_the_session_with_other_alone() {
    let played = holds(
        Play::of("terminal-closed").headless(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, CLOSED_TERMINAL);
    assert_eq!(played.inputs_of("SessionEnd")[0]["reason"], "other");
}

#[test]
fn a_waited_worker_nests_in_its_call() {
    let played = holds(
        Play::of("worker-waited").headless(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "SubagentStart",
            "PreToolUse",
            "PostToolUse",
            "PostToolBatch",
            "SubagentStop",
            "PostToolUse",
            "PostToolBatch",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    let worker = played.inputs_of("SubagentStart")[0]["agent_id"].clone();
    let calls = played.inputs_of("PreToolUse");
    assert_eq!(calls[0]["tool_name"], "Agent");
    assert_eq!(calls[1]["agent_id"], worker);
    let ends = played.inputs_of("PostToolUse");
    assert_eq!(ends[1]["tool_response"]["status"], "completed");
    assert_eq!(ends[1]["tool_response"]["agentId"], worker);
}

#[test]
fn a_worker_in_the_background_comes_after_the_stop_that_names_it() {
    let played = holds(
        Play::of("worker-background"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "SubagentStart",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "PreToolUse",
            "PostToolUse",
            "PostToolBatch",
            "SubagentStop",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let launched = &played.inputs_of("PostToolUse")[0]["tool_response"];
    assert_eq!(launched["status"], "async_launched");
    let stop = &played.inputs_of("Stop")[0];
    assert_eq!(stop["background_tasks"][0]["id"], launched["agentId"]);
    assert_eq!(stop["background_tasks"][0]["status"], "running");
    let prompts = played.inputs_of("UserPromptSubmit");
    assert!(
        prompts[1]["prompt"]
            .as_str()
            .is_some_and(|prompt| prompt.starts_with("<task-notification>")),
        "{}",
        prompts[1]
    );
    assert_ne!(prompt_of(&prompts[0]), prompt_of(&prompts[1]));
}

#[test]
fn a_worker_in_the_background_reports_into_a_turn_that_runs() {
    let played = holds(
        Play::of("worker-background-in-turn"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "SubagentStart",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "UserPromptSubmit",
            "PreToolUse",
            "PreToolUse",
            "PostToolUse",
            "PostToolBatch",
            "SubagentStop",
            "UserPromptSubmit",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let prompts = played.inputs_of("UserPromptSubmit");
    assert_eq!(prompt_of(&prompts[1]), prompt_of(&prompts[2]));
    let worker = &played.inputs_of("SubagentStop")[0];
    assert_eq!(prompt_of(worker), prompt_of(&prompts[1]));
}

#[test]
fn the_harness_s_own_agents_stop_with_no_type_and_no_start() {
    let played = holds(
        Play::of("own-agents"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SubagentStop",
            "PreCompact",
            "SubagentStop",
            "SessionStart",
            "PostCompact",
            "SessionEnd",
        ],
    );
    for stop in played.inputs_of("SubagentStop") {
        assert_eq!(stop["agent_type"], "", "{stop}");
        assert!(stop.get("last_assistant_message").is_none(), "{stop}");
    }
}

#[test]
fn a_prompt_typed_while_a_call_runs_joins_its_turn() {
    let played = holds(
        Play::of("typed-while-running"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "UserPromptSubmit",
            "PostToolUse",
            "PostToolBatch",
            "MessageDisplay",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    let prompts = played.inputs_of("UserPromptSubmit");
    assert_eq!(prompt_of(&prompts[0]), prompt_of(&prompts[1]));
    let shown = played.inputs_of("MessageDisplay");
    assert_eq!(
        (&shown[0]["final"], &shown[1]["final"]),
        (&json!(false), &json!(true))
    );
}

#[test]
fn a_call_that_the_person_allows() {
    let played = holds(
        Play::of("allowed").in_shell_form(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "Notification",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let asked = &played.inputs_of("PermissionRequest")[0];
    assert!(asked.get("tool_use_id").is_none(), "{asked}");
    assert_eq!(
        played.inputs_of("Notification")[0]["notification_type"],
        "permission_prompt"
    );
}

#[test]
fn a_call_that_a_hook_allows_at_once() {
    holds(
        Play::of("allowed-by-hook"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
}

#[test]
fn a_call_that_the_person_refuses_ends_its_turn_with_an_interrupt() {
    let played = holds(
        Play::of("refused-by-person"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "Interrupt",
            "SessionEnd",
        ],
    );
    let refused = &played.inputs_of("Interrupt")[0];
    assert_eq!(
        (&refused["source"], &refused["reason"], &refused["via"]),
        (
            &json!("user"),
            &json!("permission_denied"),
            &json!("terminal")
        )
    );
}

#[test]
fn a_call_refused_where_nobody_can_be_asked() {
    holds(
        Play::of("refused-unasked").headless(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "PostToolBatch",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
}

#[test]
fn a_call_refused_in_auto_mode() {
    let played = holds(
        Play::of("refused-auto"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionDenied",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let denied = &played.inputs_of("PermissionDenied")[0];
    assert_eq!(denied["permission_mode"], "auto");
    assert_eq!(
        denied["tool_use_id"],
        played.inputs_of("PreToolUse")[0]["tool_use_id"]
    );
}

#[test]
fn a_call_refused_by_a_rule_says_nothing_after_its_start_but_the_batch() {
    holds(
        Play::of("refused-by-rule"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
}

#[test]
fn an_interrupt_of_a_call_that_runs_has_no_failure() {
    let played = holds(
        Play::of("interrupted"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "Interrupt",
            "SessionEnd",
        ],
    );
    assert_eq!(played.inputs_of("Interrupt")[0]["reason"], "stop");
}

/// The points of the two cases of an interrupt and the turn that follows it, up to the question
/// of the slow call: the launch of the command in the background in a turn of its own, whose end
/// arrives as `end` says, and the start of the next turn.
fn up_to_the_slow_call(end: [&'static str; 2]) -> Vec<&'static str> {
    let mut points = vec![
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "PostToolBatch",
    ];
    points.extend(end);
    points.extend(["UserPromptSubmit", "PreToolUse", "PermissionRequest"]);
    points
}

#[test]
fn a_task_notification_follows_an_interrupt_at_once_with_its_own_stop() {
    let mut expected = up_to_the_slow_call(["Stop", "MessageDisplay"]);
    expected.extend([
        "Interrupt",
        "UserPromptSubmit",
        "Stop",
        "MessageDisplay",
        "SessionEnd",
    ]);
    let played = holds(Play::of("interrupted-then-notified"), &expected);
    assert_eq!(played.code, 0);
    let launch = &played.inputs_of("PostToolUse")[0];
    assert_eq!(launch["tool_input"]["run_in_background"], true);
    let task = &launch["tool_response"]["backgroundTaskId"];
    let stops = played.inputs_of("Stop");
    assert_eq!(&stops[0]["background_tasks"][0]["id"], task);
    assert_eq!(stops[0]["background_tasks"][0]["type"], "shell");
    let prompts = played.inputs_of("UserPromptSubmit");
    let interrupt = &played.inputs_of("Interrupt")[0];
    assert_eq!(interrupt["reason"], "stop");
    assert_eq!(prompt_of(interrupt), prompt_of(&prompts[1]));
    assert_ne!(prompt_of(&prompts[2]), prompt_of(&prompts[1]));
    assert!(
        prompts[2]["prompt"]
            .as_str()
            .is_some_and(|text| text.starts_with("<task-notification>")),
        "{}",
        prompts[2]
    );
    assert_eq!(prompt_of(&stops[1]), prompt_of(&prompts[2]));
    // The notification's prompt and the interrupt arrive the other way round, as they reached
    // the recorders of the recording, and the end of the notification's turn after both.
    let mut reversed = up_to_the_slow_call(["MessageDisplay", "Stop"]);
    reversed.extend([
        "UserPromptSubmit",
        "Interrupt",
        "MessageDisplay",
        "Stop",
        "SessionEnd",
    ]);
    holds(Play::of("interrupted-then-notified").reversed(), &reversed);
}

/// The `Stop` of the turn that follows an interrupt arrives before the `Interrupt` where the
/// order says so, as the harness starts that turn while the hook of `Interrupt` runs, and never
/// before the `UserPromptSubmit` of its own turn, whose hook the harness waits for. Headless, the
/// harness fires the message of the end of a turn before its `Stop`.
#[test]
fn the_end_of_the_turn_after_an_interrupt_can_arrive_before_the_interrupt() {
    let mut expected = up_to_the_slow_call(["Stop", "MessageDisplay"]);
    expected.extend([
        "UserPromptSubmit",
        "MessageDisplay",
        "Stop",
        "Interrupt",
        "SessionEnd",
    ]);
    let played = holds(
        Play::of("interrupted-beside-next-turn")
            .headless()
            .reversed(),
        &expected,
    );
    let prompts = played.inputs_of("UserPromptSubmit");
    let stops = played.inputs_of("Stop");
    assert_eq!(prompt_of(&stops[1]), prompt_of(&prompts[2]));
    assert_eq!(
        prompt_of(&played.inputs_of("Interrupt")[0]),
        prompt_of(&prompts[1])
    );
    let mut harness = up_to_the_slow_call(["Stop", "MessageDisplay"]);
    harness.extend([
        "Interrupt",
        "UserPromptSubmit",
        "Stop",
        "MessageDisplay",
        "SessionEnd",
    ]);
    holds(Play::of("interrupted-beside-next-turn"), &harness);
}

/// The case `teardown` cancels the `async` hooks that still run at the end of its last turn,
/// before `SessionEnd` fires: its debug file says so before the end of the hook of
/// `SessionEnd`. The hooks of `PostToolBatch` and of `Stop`, which the harness waits for, are
/// answered once the hooks of `PreToolUse` and of `PostToolUse` arrived, so that the teardown
/// ends hooks that wait for their answer. The two arrive in no order of their own beside the
/// points after them, as hooks in the background do.
#[test]
fn a_headless_teardown_at_the_end_of_the_last_turn_cancels_before_session_end() {
    let played = Play::of("teardown")
        .headless()
        .own(|point, recorder| {
            let mut hook = recorder.hook();
            hook["async"] = json!(true);
            hook["timeout"] = json!(5);
            matches!(point, "PreToolUse" | "PostToolUse").then(|| vec![hook])
        })
        .hold(|point, _| match point {
            "PreToolUse" | "PostToolUse" => Hold::Never,
            "PostToolBatch" => Hold::Until("PreToolUse"),
            "Stop" => Hold::Until("PostToolUse"),
            _ => Hold::Now,
        })
        .played();
    assert_eq!(played.code, 0, "{}", played.log);
    let mut points = played.points();
    points.sort();
    let mut expected = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "PostToolBatch",
        "MessageDisplay",
        "Stop",
        "SessionEnd",
    ];
    expected.sort_unstable();
    assert_eq!(points, expected, "{}", played.log);
    let lines: Vec<&str> = played.log.lines().collect();
    let place = |wanted: &dyn Fn(&str) -> bool| lines.iter().position(|line| wanted(line));
    let session_end = place(&|line| line.starts_with("Hooks: SessionEnd"));
    for point in ["PreToolUse", "PostToolUse"] {
        let cancelled = place(&|line| {
            line.starts_with(&format!("Hooks: {point}:")) && line.ends_with(" cancelled")
        });
        assert!(
            cancelled.is_some() && session_end.is_some() && cancelled < session_end,
            "the async hook of {point} was not cancelled at the end of the last turn, before SessionEnd: look at Beat::Teardown in crates/hive-testkit/src/fake/claude/case.rs and Hooks::teardown in hooks.rs. The debug file says:\n{}",
            played.log
        );
    }
    played.recorder.once("both hooks gone", |book| {
        ["PreToolUse", "PostToolUse"].iter().all(|point| {
            book.seen
                .iter()
                .any(|seen| matches!(seen, Seen::Dropped(one) if one == point))
        })
    });
    holds(
        Play::of("teardown"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
}

/// The records of the bodies of telemetry that the recorder took, in their order, each as its
/// event and its attributes by key.
fn records(played: &Played) -> Vec<(String, serde_json::Map<String, Value>)> {
    let mut all = Vec::new();
    for body in played.inputs_of(LOGS) {
        let list = |value: &Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
        for logs in list(&body, "resourceLogs") {
            for scope in list(&logs, "scopeLogs") {
                for record in list(&scope, "logRecords") {
                    let attributes = list(&record, "attributes")
                        .iter()
                        .map(|attribute| {
                            let value = attribute["value"]
                                .as_object()
                                .and_then(|value| value.values().next().cloned())
                                .unwrap_or_default();
                            (
                                attribute["key"].as_str().unwrap_or_default().to_owned(),
                                value,
                            )
                        })
                        .collect();
                    let event = record["body"]["stringValue"].as_str().unwrap_or_default();
                    all.push((event.to_owned(), attributes));
                }
            }
        }
    }
    all
}

/// The lines of a transcript file.
fn lines_of(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("the transcript {} was not read: {error}", path.display()))
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_default())
        .collect()
}

/// A case writes its transcripts where its hooks name them, under the folder that
/// `HIVE_FAKE_TRANSCRIPT` names, and the worker's beside them, and posts its telemetry to the
/// endpoint that `HIVE_FAKE_TELEMETRY` names: the records of a turn before the hooks of its
/// `Stop`, with the ids of the hooks and of the transcript.
#[test]
fn a_case_writes_its_transcripts_and_posts_its_telemetry_where_its_variables_say() {
    let played = Play::of("worker-waited").recording().played();
    assert_eq!(played.code, 0, "{}", played.log);
    let folder = played.scratch.path().join("transcripts");
    let named = |input: &Value, key: &str| PathBuf::from(input[key].as_str().unwrap_or_default());
    let main = named(&played.inputs_of("SessionStart")[0], "transcript_path");
    assert!(
        main.starts_with(&folder),
        "the hooks name {} outside {}: look at setup in crates/hive-testkit/src/fake/claude/play.rs",
        main.display(),
        folder.display()
    );
    let lines = lines_of(&main);
    assert_eq!(lines[0]["type"], "mode");
    assert_eq!(lines[1]["type"], "permission-mode");
    let prompt = &played.inputs_of("UserPromptSubmit")[0];
    assert!(
        lines
            .iter()
            .any(|line| line["promptId"] == prompt["prompt_id"]
                && line["uuid"] != line["promptId"]
                && line["origin"]["kind"] == "human"),
        "{lines:#?}"
    );
    let mut requests = Vec::new();
    let worker = played
        .inputs_of("SubagentStop")
        .into_iter()
        .find(|input| input["agent_type"] != "")
        .unwrap_or_else(|| panic!("no worker with a type stopped"));
    let worker_lines = lines_of(&named(&worker, "agent_transcript_path"));
    for line in &worker_lines {
        assert_eq!(line["agentId"], worker["agent_id"], "{line}");
        assert_eq!(line["isSidechain"], true, "{line}");
    }
    for line in lines.iter().chain(&worker_lines) {
        if let Some(request) = line["requestId"].as_str() {
            requests.push(request.to_owned());
        }
    }
    let seen = played.recorder.seen();
    let first = |point: &str| {
        seen.iter()
            .position(|one| *one == Seen::Arrived(point.to_owned()))
    };
    assert!(
        first(LOGS).is_some() && first(LOGS) < first("Stop"),
        "no telemetry came before the hooks of Stop: look at play in crates/hive-testkit/src/fake/claude/play.rs. The recorder saw {seen:?}"
    );
    let records = records(&played);
    // A command and a side request write no line of the transcript, and name no prompt or request
    // of it.
    let side = [
        "generate_session_title",
        "prompt_suggestion",
        "web_search_tool",
        "compact",
    ];
    let of = |event: &str, key: &str| -> Vec<Value> {
        records
            .iter()
            .filter(|(one, attributes)| {
                one == &format!("claude_code.{event}")
                    && attributes.get("command_name").is_none()
                    && !attributes
                        .get("query_source")
                        .is_some_and(|source| side.iter().any(|one| source == one))
            })
            .map(|(_, attributes)| attributes.get(key).cloned().unwrap_or_default())
            .collect()
    };
    assert_eq!(
        of("user_prompt", "prompt.id"),
        [prompt["prompt_id"].clone()]
    );
    let asked: Vec<Value> = of("api_request", "request_id");
    assert!(!asked.is_empty());
    for request in &asked {
        assert!(
            requests.iter().any(|one| *request == *one),
            "the request {request} of the telemetry is in no transcript: {requests:?}"
        );
    }
    let calls: Vec<Value> = played
        .inputs_of("PreToolUse")
        .iter()
        .map(|input| input["tool_use_id"].clone())
        .collect();
    // The launch of the worker is allowed as the worker starts, before the calls of the worker.
    assert_eq!(of("tool_decision", "tool_use_id"), calls);
    let ended: Vec<Value> = played
        .inputs_of("PostToolUse")
        .iter()
        .map(|input| input["tool_use_id"].clone())
        .collect();
    assert_eq!(of("tool_result", "tool_use_id"), ended);
    assert!(
        of("user_prompt", "session.id")
            .iter()
            .all(|session| session == "s1"),
        "{records:?}"
    );
}

/// The harness writes the lines of a point before its hooks run, so that a hook finds the line of
/// its prompt, its call, its result or its answer in the transcript that it names.
#[test]
fn the_lines_of_a_point_are_in_its_transcript_when_its_hooks_run() {
    let played = Play::of("allowed").recording().played();
    assert_eq!(played.code, 0, "{}", played.log);
    let mut held = Vec::new();
    for (input, text) in played.recorder.found() {
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap_or_default())
            .collect();
        let has = |wanted: &dyn Fn(&Value) -> bool| lines.iter().any(wanted);
        let point = input["hook_event_name"].as_str().unwrap_or_default();
        let written = match point {
            "UserPromptSubmit" => has(&|line| {
                line["promptId"] == input["prompt_id"]
                    && line["message"]["content"] == input["prompt"]
            }),
            "PreToolUse" => {
                has(&|line| line["message"]["content"][0]["id"] == input["tool_use_id"])
            }
            "PostToolUse" => {
                has(&|line| line["message"]["content"][0]["tool_use_id"] == input["tool_use_id"])
            }
            "Stop" => has(&|line| {
                line["message"]["content"][0]["text"] == input["last_assistant_message"]
            }),
            _ => continue,
        };
        assert!(
            written,
            "the line of {point} was not in its transcript as its hook ran: look at play in crates/hive-testkit/src/fake/claude/play.rs"
        );
        held.push(point.to_owned());
    }
    assert_eq!(
        held,
        ["UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop"]
    );
}

/// A post of telemetry that fails is let go: the debug file says so, and the session goes on to
/// its end.
#[test]
fn a_post_of_telemetry_that_fails_is_logged_and_the_session_goes_on() {
    // A port on loopback that nothing listens on, once the listener that the system gave it to
    // is dropped.
    let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .unwrap_or_else(|error| panic!("no port was given: {error}"));
    let endpoint = format!("http://{closed}{LOGS_PATH}");
    let played = holds(
        Play::of("prompt").with_var(TELEMETRY, endpoint.clone()),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, 0, "{}", played.log);
    let failed = format!("Telemetry: the post to {endpoint} failed: ");
    assert!(
        played.log.lines().any(|line| line.starts_with(&failed)),
        "the debug file does not say that the post failed: look at Telemetry::send in crates/hive-testkit/src/fake/claude/telemetry.rs. It says:\n{}",
        played.log
    );
}

#[test]
fn a_call_that_fails() {
    let played = holds(
        Play::of("failed"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUseFailure",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(
        played.inputs_of("PostToolUseFailure")[0]["is_interrupt"],
        false
    );
}

#[test]
fn a_call_that_is_aborted() {
    let played = holds(
        Play::of("aborted"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUseFailure",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(
        played.inputs_of("PostToolUseFailure")[0]["is_interrupt"],
        true
    );
}

#[test]
fn two_calls_in_one_batch_of_which_one_asks() {
    let played = holds(
        Play::of("batch"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PreToolUse",
            "PostToolUse",
            "PermissionRequest",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let batch = &played.inputs_of("PostToolBatch")[0]["tool_calls"];
    assert_eq!(batch.as_array().map(Vec::len), Some(2));
    assert!(batch[1]["tool_response"].is_string(), "{batch}");
}

#[test]
fn a_tool_of_an_mcp_server_found_through_tool_search() {
    let played = holds(
        Play::of("connector"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PostToolBatch",
            "PreToolUse",
            "PermissionRequest",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let calls = played.inputs_of("PreToolUse");
    assert_eq!(calls[0]["tool_name"], "ToolSearch");
    assert_eq!(calls[1]["mcp_server"]["name"], "notes");
    assert_eq!(
        played.inputs_of("PermissionRequest")[0]["mcp_server"]["name"],
        "notes"
    );
}

#[test]
fn a_skill_that_the_model_loads() {
    let played = holds(
        Play::of("skill-by-model"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "PreSkillShellCommand",
            "PostToolUse",
            "PostToolBatch",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let loaded = &played.inputs_of("PostToolUse")[0];
    assert_eq!(loaded["tool_input"]["skill"], "tidy");
    assert_eq!(loaded["tool_response"]["success"], true);
    assert_eq!(
        played.inputs_of("PreSkillShellCommand")[0]["invoked_by"],
        "claude"
    );
}

#[test]
fn a_skill_that_the_person_refuses() {
    holds(
        Play::of("skill-refused"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PermissionRequest",
            "Interrupt",
            "SessionEnd",
        ],
    );
}

#[test]
fn a_skill_that_the_person_types_runs_no_tool() {
    let played = holds(
        Play::of("skill-typed"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "UserPromptExpansion",
            "PreSkillShellCommand",
            "Stop",
            "MessageDisplay",
            "UserPromptSubmit",
            "UserPromptExpansion",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let expanded = played.inputs_of("UserPromptExpansion");
    assert_eq!(expanded[0]["expansion_type"], "slash_command");
    assert_eq!(expanded[1]["expansion_type"], "mcp_prompt");
    assert_eq!(
        played.inputs_of("PreSkillShellCommand")[0]["invoked_by"],
        "user"
    );
}

#[test]
fn a_compaction_starts_the_session_again_under_its_command() {
    let played = holds(
        Play::of("compaction"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "PreCompact",
            "SubagentStop",
            "SessionStart",
            "PostCompact",
            "SessionEnd",
        ],
    );
    let starts = played.inputs_of("SessionStart");
    assert_eq!(starts[1]["source"], "compact");
    assert_eq!(
        prompt_of(&starts[1]),
        prompt_of(&played.inputs_of("PreCompact")[0])
    );
    assert!(!prompt_of(&starts[1]).is_empty());
}

#[test]
fn a_change_of_the_model_runs_the_status_line_twice_with_the_new_model() {
    let played = holds(
        Play::of("model-switch").with_status(),
        &[
            "SessionStart",
            "PreModelSwitch",
            "PostModelSwitch",
            "SessionEnd",
        ],
    );
    assert_eq!(played.inputs_of("PreModelSwitch")[0]["source"], "picker");
    let readings = played.inputs_of(STATUS);
    let models: Vec<&Value> = readings
        .iter()
        .map(|reading| &reading["model"]["id"])
        .collect();
    assert_eq!(
        models,
        [
            &json!("claude-haiku-5-5"),
            &json!("claude-sonnet-5-5"),
            &json!("claude-sonnet-5-5")
        ]
    );
    let headless = holds(
        Play::of("model-switch").headless().with_status(),
        &[
            "SessionStart",
            "PreModelSwitch",
            "PostModelSwitch",
            "SessionEnd",
        ],
    );
    assert_eq!(headless.inputs_of("PreModelSwitch")[0]["source"], "command");
    assert!(headless.inputs_of(STATUS).is_empty());
}

#[test]
fn a_turn_that_ends_on_an_error_of_the_service() {
    let played = holds(
        Play::of("service-error"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "StopFailure",
            "SessionEnd",
        ],
    );
    assert_eq!(played.inputs_of("StopFailure")[0]["error"], "rate_limit");
}

#[test]
fn the_question_of_trust_stands_on_no() {
    let trusted = holds(
        Play::of("trust").answering("1"),
        &["SessionStart", "SessionEnd"],
    );
    assert_eq!(trusted.out.concat(), QUESTION);
    assert_eq!(trusted.code, 0);
    let refused = holds(Play::of("trust").answering(""), &[]);
    assert_eq!(refused.code, NOT_TRUSTED);
    let headless = holds(
        Play::of("trust").headless(),
        &["SessionStart", "SessionEnd"],
    );
    assert!(headless.out.is_empty(), "{:?}", headless.out);
}

/// The status case holds back the update of the cost 0.0125 that it cancels.
fn holds_the_cancelled_run(point: &str, input: &Value) -> Hold {
    if point == STATUS && input["cost"]["total_cost_usd"] == json!(0.0125) {
        Hold::Never
    } else {
        Hold::Now
    }
}

/// The status line runs in the exec form here: a run that is cancelled as soon as it started may
/// still be a shell that starts the program of its line, which the end of its tree misses on
/// Windows once it starts it (`hooks.rs`), and which then holds its answer and the output of the
/// fake until the recorder ends the hold, past the wait of the test on a loaded runner.
#[test]
fn the_status_line_shows_its_readings_held_back_and_cancelled() {
    shows_its_readings_held_back_and_cancelled(Play::with_status_in_exec_form);
}

/// Plays the case `status` with its status line in the form that `form` gives, and holds what
/// it shows: its readings, the update held back, which never runs, and the run in flight, which
/// the next update cancels.
fn shows_its_readings_held_back_and_cancelled(form: fn(Play) -> Play) {
    let played = holds(
        form(Play::of("status")).hold(holds_the_cancelled_run),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "PreCompact",
            "SubagentStop",
            "SessionStart",
            "PostCompact",
            "SessionEnd",
        ],
    );
    let readings = played.inputs_of(STATUS);
    let first = &readings[0];
    for missing in ["rate_limits", "prompt_id", "session_name", "prompt_cache"] {
        assert!(
            first.get(missing).is_none(),
            "the first run has {missing}: {first}"
        );
    }
    assert!(first["context_window"]["current_usage"].is_null());
    assert!(first["context_window"]["used_percentage"].is_null());
    assert!(
        readings
            .iter()
            .any(|reading| reading["context_window"]["current_usage"]["input_tokens"] == 0),
        "no reading after the compaction has all zeros"
    );
    let costs: Vec<f64> = readings
        .iter()
        .filter_map(|reading| reading["cost"]["total_cost_usd"].as_f64())
        .collect();
    assert!(
        !costs.contains(&0.0124),
        "the update held back ran: {costs:?}. Look at Shows::run in crates/hive-testkit/src/fake/claude/hooks.rs"
    );
    let last = &readings[readings.len() - 1];
    assert_eq!(last["cost"]["total_cost_usd"], 0.0126);
    assert!(last["rate_limits"].get("five_hour").is_none(), "{last}");
    assert_eq!(last["rate_limits"]["spend_limit"]["used_percentage"], 112.5);
    let status = played.logged(STATUS);
    assert_eq!(
        status
            .iter()
            .filter(|line| line.ends_with(" cancelled"))
            .count(),
        1,
        "the run in flight was not cancelled by the next update: {status:?}"
    );
    let headless = form(Play::of("status").headless()).played();
    assert!(
        headless.inputs_of(STATUS).is_empty(),
        "a headless session ran its status line"
    );
    assert!(played.scratch.path().is_dir());
}

/// The status line in the shell form, on Linux and macOS, where its cancel is not raced: what
/// `hooks.rs` says the end of a tree does not hold is said of Windows alone.
#[cfg(unix)]
#[test]
fn the_status_line_in_the_shell_form_shows_its_readings_held_back_and_cancelled() {
    shows_its_readings_held_back_and_cancelled(Play::with_status);
}

#[test]
fn the_hooks_of_one_point_run_side_by_side() {
    let played = Play::of("prompt")
        .headless()
        .own(|point, recorder| {
            let mut hook = recorder.hook();
            hook["timeout"] = json!(5);
            (point == "UserPromptSubmit").then(|| vec![hook.clone(), hook])
        })
        .hold(|point, _| {
            if point == "UserPromptSubmit" {
                Hold::Count("UserPromptSubmit", 2)
            } else {
                Hold::Now
            }
        })
        .played();
    let prompts: Vec<Seen> = played
        .recorder
        .seen()
        .into_iter()
        .filter(|seen| seen.point() == "UserPromptSubmit")
        .collect();
    let arrived = Seen::Arrived("UserPromptSubmit".into());
    let answered = Seen::Answered("UserPromptSubmit".into());
    assert_eq!(
        prompts,
        [arrived.clone(), arrived, answered.clone(), answered],
        "the two hooks of UserPromptSubmit did not run side by side: look at Hooks::fire in crates/hive-testkit/src/fake/claude/hooks.rs. The debug file says:\n{}",
        played.log
    );
}

#[test]
fn an_async_hook_is_not_waited_for() {
    let played = Play::of("failed")
        .headless()
        .own(|point, recorder| {
            let mut hook = recorder.hook();
            hook["async"] = json!(true);
            hook["timeout"] = json!(5);
            (point == "PreToolUse").then(|| vec![hook])
        })
        // The end waits for the answer to the hook in the background, which the teardown would
        // end where its process started late.
        .hold(|point, _| match point {
            "PreToolUse" => Hold::Until("PostToolUseFailure"),
            "SessionEnd" => Hold::Answered("PreToolUse"),
            _ => Hold::Now,
        })
        .played();
    let seen = played.recorder.once("the answer to PreToolUse", |book| {
        book.seen.iter().any(|seen| seen.ends("PreToolUse"))
    });
    let at = |wanted: &Seen| seen.iter().position(|one| one == wanted);
    let failure = at(&Seen::Arrived("PostToolUseFailure".into()));
    let answer = at(&Seen::Answered("PreToolUse".into()));
    assert!(
        failure.is_some() && answer.is_some() && failure < answer,
        "the session waited for the async hook of PreToolUse before it went on: it saw {seen:?}. Look at Hooks::settle in crates/hive-testkit/src/fake/claude/hooks.rs"
    );
    let logged = played.logged("PreToolUse");
    assert!(
        logged
            .first()
            .is_some_and(|line| line.ends_with(" moved to the background")),
        "{logged:?}"
    );
}

#[test]
fn an_async_hook_of_interrupt_is_waited_for() {
    let played = Play::of("interrupted")
        .own(|point, recorder| {
            let mut hook = recorder.hook();
            hook["async"] = json!(true);
            (point == "Interrupt").then(|| vec![hook])
        })
        .played();
    let logged = played.logged("Interrupt");
    assert_eq!(
        logged.len(),
        1,
        "the hook of Interrupt ran in the background, where the harness ignores async at Interrupt: {logged:?}. Look at Hooks::start in crates/hive-testkit/src/fake/claude/hooks.rs"
    );
    assert!(logged[0].contains(" finished with status 0;"), "{logged:?}");
    let seen = played.recorder.seen();
    let at = |wanted: &Seen| seen.iter().position(|one| one == wanted);
    assert!(
        at(&Seen::Answered("Interrupt".into())) < at(&Seen::Arrived("SessionEnd".into())),
        "{seen:?}"
    );
}

#[test]
fn a_headless_teardown_ends_an_async_hook_that_runs() {
    let played = Play::of("prompt")
        .headless()
        .own(|point, recorder| {
            let mut hook = recorder.hook();
            hook["async"] = json!(true);
            hook["timeout"] = json!(5);
            (point == "Stop").then(|| vec![hook])
        })
        // The end waits for the hook of Stop to arrive, so that the teardown ends a hook that
        // waits for its answer, and not one whose process has not yet started.
        .hold(|point, _| match point {
            "Stop" => Hold::Never,
            "SessionEnd" => Hold::Until("Stop"),
            _ => Hold::Now,
        })
        .played();
    assert_eq!(played.code, 0);
    let logged = played.logged("Stop");
    assert_eq!(
        logged.last().map(|line| line.ends_with(" cancelled")),
        Some(true),
        "the async hook of Stop was not ended at the teardown of the headless session: {logged:?}. Look at Hooks::end in crates/hive-testkit/src/fake/claude/hooks.rs"
    );
    played.recorder.once("the hook of Stop gone", |book| {
        book.seen
            .iter()
            .any(|seen| matches!(seen, Seen::Dropped(point) if point == "Stop"))
    });
}

/// The hook of `Stop` of a test of the end of a hook of the shell form: the shim in the shell
/// form, in the background, which a headless teardown ends.
fn stop_in_the_shell_form(point: &str, recorder: &Recorder) -> Option<Vec<Value>> {
    let hook = json!({
        "type": "command",
        "command": recorder.hook_line(),
        "async": true,
        "timeout": 5,
    });
    (point == "Stop").then(|| vec![hook])
}

/// The answers of a test of the end of a hook of the shell form: the hook of `Stop` is answered
/// once the test released it, after the end of the fake, and the end waits for its arrival, so
/// that the teardown ends a hook that waits for its answer.
fn stop_released(point: &str, _: &Value) -> Hold {
    match point {
        "Stop" => Hold::Released,
        "SessionEnd" => Hold::Until("Stop"),
        _ => Hold::Now,
    }
}

/// How long a test of the end of a hook of the shell form waits, after the end of the fake, for
/// the connection of the hook to end, before it answers the hook. The system closes the connection
/// of a program that it ended some time after the program is gone, on a busy node after the end
/// of the fake, and the recorder writes an answer that comes before that to a connection that no
/// program reads, as it would to one that a program reads. A program that outlived its shell holds
/// its connection open for as long as its shim waits for an answer, a minute: well past this
/// wait, so that the program is still there to take the answer that follows it.
const GONE_WAIT: Duration = Duration::from_secs(WAIT.as_secs() / 2);

/// A hook of the shell form that the fake ends is ended with what its shell started, which a kill
/// of the shell alone leaves running: the hook is answered after the end of the fake, once its
/// connection ended or [`GONE_WAIT`] passed, and a program that outlived its shell would take the
/// answer.
#[test]
fn a_hook_of_the_shell_form_is_ended_with_what_its_shell_started() {
    let played = Play::of("prompt")
        .headless()
        .own(stop_in_the_shell_form)
        .hold(stop_released)
        .played();
    assert_eq!(played.code, 0);
    let logged = played.logged("Stop");
    assert!(
        logged
            .last()
            .is_some_and(|line| line.ends_with(" cancelled")),
        "{logged:?}"
    );
    let ended = played.recorder.within(GONE_WAIT, |book| {
        book.seen.iter().any(|seen| seen.ends("Stop"))
    });
    played.recorder.release();
    let seen = played.recorder.once("the end of the hook of Stop", |book| {
        book.seen.iter().any(|seen| seen.ends("Stop"))
    });
    assert!(
        seen.contains(&Seen::Dropped("Stop".into())),
        "the program that the shell of the hook of Stop started outlived the end of the hook and took its answer, and its connection {} within {GONE_WAIT:?} after the end of the fake: {seen:?}. Look at end_tree in crates/hive-testkit/src/fake/claude/hooks.rs",
        if ended { "ended" } else { "did not end" }
    );
}

/// Where `pgrep` cannot be started, the fake cannot look for what the shell of a hook started,
/// which may outlive the hook and take its answer: the end of the hook fails, and its line in the
/// debug file says so and why, in the place of `cancelled`. The program runs with a path of
/// programs that holds none; Windows ends a tree with `taskkill` of its system folder.
#[cfg(unix)]
#[test]
fn the_end_of_a_hook_of_the_shell_form_fails_where_pgrep_cannot_be_started() {
    let scratch = Scratch::new();
    let nothing = scratch.path().join("no programs");
    std::fs::create_dir_all(&nothing)
        .unwrap_or_else(|error| panic!("{} was not made: {error}", nothing.display()));
    let played = Play::of("prompt")
        .headless()
        .with_var("PATH", nothing)
        .own(stop_in_the_shell_form)
        .hold(stop_released)
        .played_in(scratch);
    assert_eq!(played.code, 0, "{}", played.log);
    let logged = played.logged("Stop");
    assert!(
        logged.last().is_some_and(|line| {
            line.contains("] failed to end: `pgrep` could not be started, so what the shell started was not looked for: ")
        }),
        "the end of the hook of Stop, under whose shell the fake could not look, did not fail: {logged:?}. Look at end_tree in crates/hive-testkit/src/fake/claude/hooks.rs"
    );
    // Whatever outlived the shell takes its answer now, and ends.
    played.recorder.release();
    played.recorder.once("the end of the hook of Stop", |book| {
        book.seen.iter().any(|seen| seen.ends("Stop"))
    });
}

#[test]
fn the_hooks_of_session_end_share_a_budget_that_a_timeout_raises() {
    let played = Play::of("exit")
        .own(|point, recorder| {
            let mut own = recorder.hook();
            own["timeout"] = json!(2);
            (point == "SessionEnd").then(|| vec![recorder.hook(), own])
        })
        .hold(|point, _| {
            if point == "SessionEnd" {
                Hold::Never
            } else {
                Hold::Now
            }
        })
        .played();
    let mut logged = played.logged("SessionEnd");
    logged.sort_unstable();
    let ends: Vec<&str> = logged
        .iter()
        .filter_map(|line| line.rsplit_once("] ").map(|(_, outcome)| outcome))
        .collect();
    assert_eq!(
        ends,
        ["timed out after 1500ms", "timed out after 2000ms"],
        "{logged:?}"
    );
}

/// Each order that the adapter has to hold, sent the other way round.
#[test]
fn the_points_fired_side_by_side_arrive_the_other_way_round_where_the_order_says_so() {
    holds(
        Play::of("allowed").reversed(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PermissionRequest",
            "PreToolUse",
            "Notification",
            "PostToolBatch",
            "PostToolUse",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    let played = holds(
        Play::of("worker-background").reversed(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "SubagentStart",
            "PostToolUse",
            "PostToolBatch",
            "PreToolUse",
            "MessageDisplay",
            "Stop",
            "PostToolUse",
            "PostToolBatch",
            "SubagentStop",
            "UserPromptSubmit",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
    assert!(played.inputs_of("PreToolUse")[1].get("agent_id").is_some());
    holds(
        Play::of("refused-by-person").reversed(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "Interrupt",
            "PermissionRequest",
            "SessionEnd",
        ],
    );
    holds(
        Play::of("allowed-by-hook").reversed(),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PermissionRequest",
            "PostToolBatch",
            "MessageDisplay",
            "Stop",
            "SessionEnd",
        ],
    );
}

/// The value of each variable of [`OUTER`], which no file of a case holds.
const OUTER_VALUE: &str = "an-outer-value";

/// Variables of the process that runs the tests, as a session of Claude Code that runs them, and
/// the launcher of such a session, set them: names that the harness gives a hook as well, names of
/// such a session, and names of no harness.
const OUTER: &[(&str, &str)] = &[
    ("CLAUDECODE", OUTER_VALUE),
    ("CLAUDE_CODE_SESSION_ID", OUTER_VALUE),
    ("CLAUDE_PID", OUTER_VALUE),
    ("CLAUDE_PROJECT_DIR", OUTER_VALUE),
    ("CLAUDE_CODE_OUTER_MARK", OUTER_VALUE),
    ("CLAUDE_EFFORT", OUTER_VALUE),
    ("AI_AGENT", OUTER_VALUE),
    ("GIT_EDITOR", OUTER_VALUE),
    ("OUTER_SESSION_MARK", OUTER_VALUE),
];

/// The names of [`OUTER`] that the harness gives a hook no value of its own for.
fn outer_alone() -> Vec<&'static str> {
    OUTER
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| ![CLAUDECODE, SESSION_ID, PID, PROJECT_DIR].contains(name))
        .collect()
}

/// The names of a report that a harness gives or a session of a harness holds: those that begin
/// with `CLAUDE`, but `CLAUDE_CONFIG_DIR`, which the person sets.
fn names_of_a_harness(report: &Report) -> Vec<&str> {
    report
        .names
        .iter()
        .map(String::as_str)
        .filter(|name| name.starts_with("CLAUDE") && *name != CONFIG_DIR)
        .collect()
}

/// Every file under a folder, with its text.
fn files_under(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()).into_owned();
                files.push((path, text));
            }
        }
    }
    files
}

/// The variable that the runtime of line coverage sets in the process of a program built with it,
/// as the shim is where the tests run with line coverage. The shim's own runtime sets it as the
/// shim starts, and the fake gives it to no process.
const OWN_OF_COVERAGE: &str = "__LLVM_PROFILE_RT_INIT_ONCE";

#[test]
fn a_hook_and_the_status_line_get_the_environment_of_the_case_and_no_variable_of_the_tests() {
    let played = Play::of("clear").with_status().reporting(OUTER).played();
    assert_eq!(played.code, 0);
    let reports = played.recorder.reports();
    let (status, hooks): (Vec<&Report>, Vec<&Report>) =
        reports.iter().partition(|report| report.point == STATUS);
    assert!(!hooks.is_empty() && !status.is_empty(), "{reports:?}");
    let pid = played.pid.to_string();
    let look =
        "look at environment and Hooks::command in crates/hive-testkit/src/fake/claude/hooks.rs";
    // A hook runs in the exec form, with no shell between it and the fake: it has the variables
    // of the system that the fake has, and the case's own, and no other.
    let given: Vec<&str> = SYSTEM
        .iter()
        .copied()
        .chain([CONFIG_DIR, CLAUDECODE, SESSION_ID, PID, PROJECT_DIR])
        .collect();
    for report in &hooks {
        let other: Vec<&String> = report
            .names
            .iter()
            .filter(|name| name.as_str() != OWN_OF_COVERAGE)
            .filter(|name| !given.iter().any(|one| one.eq_ignore_ascii_case(name)))
            .collect();
        assert!(
            other.is_empty(),
            "the hook of {} got the variables {other:?}, which neither the system nor the case gives: {look}",
            report.point
        );
        assert_eq!(
            names_of_a_harness(report),
            [CLAUDECODE, SESSION_ID, PID, PROJECT_DIR],
            "the hook of {} got these variables: {look}",
            report.point
        );
        let values = &report.values;
        assert_eq!(values[CLAUDECODE], "1", "{look}");
        assert_eq!(values[SESSION_ID], report.input["session_id"], "{look}");
        assert_eq!(values[PID], pid.as_str(), "{look}");
        assert_eq!(values[PROJECT_DIR], report.input["cwd"], "{look}");
    }
    // The session that a hook is told of follows the `/clear`.
    let sessions: std::collections::BTreeSet<&str> = hooks
        .iter()
        .filter_map(|report| report.values[SESSION_ID].as_str())
        .collect();
    assert_eq!(
        sessions.into_iter().collect::<Vec<_>>(),
        ["s1", "s1.cleared"]
    );
    // The status line runs in the shell form, and its shell adds variables of its own.
    for report in &status {
        assert_eq!(
            names_of_a_harness(report),
            [CLAUDECODE],
            "the status line got these variables: look at Shows::begin in crates/hive-testkit/src/fake/claude/hooks.rs"
        );
        assert_eq!(report.values[CLAUDECODE], "1");
        assert_eq!(report.values["COLUMNS"], "120");
        assert_eq!(report.values["LINES"], "40");
    }
    let alone = outer_alone();
    for report in &reports {
        let reached: Vec<&&str> = alone
            .iter()
            .filter(|name| {
                report
                    .names
                    .iter()
                    .any(|one| one.eq_ignore_ascii_case(name))
            })
            .collect();
        assert!(
            reached.is_empty(),
            "{reached:?} of the process that runs the tests reached the run of {}: {look}",
            report.point
        );
    }
    // No file of the case holds a name or a value of those, though each hook printed the names
    // of its variables into the debug file.
    let files = files_under(played.scratch.path());
    assert!(
        files
            .iter()
            .any(|(_, text)| text.contains("stdout: \"names: ")),
        "the debug file holds no names that a hook printed: {:?}",
        files.iter().map(|(path, _)| path).collect::<Vec<_>>()
    );
    for (path, text) in &files {
        for word in alone.iter().chain([&OUTER_VALUE]) {
            assert!(
                !text.contains(word),
                "{} holds `{word}`: {look}",
                path.display()
            );
        }
    }
}

/// A value that the settings file gives a variable that the case gives as well.
const SETTINGS_VALUE: &str = "a-value-of-the-settings";

/// The home of Hive of the process that runs the tests, which the settings file gives another.
const OUTER_HIVE_HOME: &[(&str, &str)] = &[("HIVE_HOME", OUTER_VALUE)];

/// The settings file gives every hook and the status line its variables `env`, each in the place
/// of a variable of the system of the same name and under the case's own, and no variable of the
/// process that runs the tests reaches them: so a test of B12 gives the shim the home of its own
/// daemon, and never the person's.
#[test]
fn the_variables_of_the_settings_file_reach_every_hook_and_the_status_line() {
    let scratch = Scratch::new();
    let hive_home = scratch.path().join("the hive of the test");
    let hive_home = hive_home.display().to_string();
    let home = scratch
        .path()
        .join("the home of the test")
        .display()
        .to_string();
    let played = Play::of("prompt")
        .with_status()
        .reporting(OUTER_HIVE_HOME)
        .with_env("HIVE_HOME", hive_home.as_str())
        .with_env("HOME", home.as_str())
        .with_env(PROJECT_DIR, SETTINGS_VALUE)
        .with_env(CLAUDECODE, SETTINGS_VALUE)
        .played_in(scratch);
    assert_eq!(played.code, 0, "{}", played.log);
    let reports = played.recorder.reports();
    let (status, hooks): (Vec<&Report>, Vec<&Report>) =
        reports.iter().partition(|report| report.point == STATUS);
    assert!(!hooks.is_empty() && !status.is_empty(), "{reports:?}");
    let look = "look at environment and Hooks::command in crates/hive-testkit/src/fake/claude/hooks.rs, and Settings::read in settings.rs";
    for report in &reports {
        assert_eq!(
            report.values["HIVE_HOME"],
            hive_home.as_str(),
            "the run of {} got this home of Hive: {look}",
            report.point
        );
        assert_eq!(report.values[CLAUDECODE], "1", "{look}");
    }
    // A hook runs in the exec form, with no shell that changes its home between it and the fake.
    for report in &hooks {
        assert_eq!(
            report.values["HOME"],
            home.as_str(),
            "the hook of {} got this home: {look}",
            report.point
        );
        assert_eq!(
            report.values[PROJECT_DIR], report.input["cwd"],
            "the hook of {} got this folder: {look}",
            report.point
        );
    }
}

#[test]
fn the_debug_file_holds_what_a_hook_printed_and_its_exit_code() {
    let played = Play::of("prompt")
        .headless()
        .own(|point, recorder| {
            // A shim that is no shim, which the program refuses with 2 and a message.
            let mut refused = recorder.hook();
            refused["args"][1] = json!("nowhere");
            (point == "UserPromptSubmit").then(|| vec![recorder.hook(), refused])
        })
        .saying(|point| {
            if point == "UserPromptSubmit" {
                "Keep to the shop."
            } else {
                ""
            }
        })
        .played();
    let look = "look at Printed and finished in crates/hive-testkit/src/fake/claude/hooks.rs";
    let logged = played.logged("UserPromptSubmit");
    let said = logged
        .iter()
        .find(|line| line.contains(" shim hook "))
        .unwrap_or_else(|| panic!("{logged:?}"));
    assert!(
        said.ends_with(r#"] finished with status 0; stdout: "Keep to the shop."; stderr: """#),
        "{said}: {look}"
    );
    let refused = logged
        .iter()
        .find(|line| line.contains(" shim nowhere "))
        .unwrap_or_else(|| panic!("{logged:?}"));
    assert!(
        refused.contains(
            r#"] finished with status 2; stdout: ""; stderr: "hive-fake-harness: `shim nowhere`"#
        ),
        "{refused}: {look}"
    );
    let silent = played
        .log
        .lines()
        .filter(|line| line.contains(" finished with ") && !line.contains("UserPromptSubmit"));
    for line in silent {
        assert!(
            line.ends_with(r#"] finished with status 0; stdout: ""; stderr: """#),
            "{line}: {look}"
        );
    }
}

#[test]
fn a_clear_ends_the_session_and_starts_another_in_the_same_process() {
    let played = holds(
        Play::of("clear"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, 0);
    starts_again(&played, "clear", "s1.cleared");
}

#[test]
fn a_resume_in_a_running_session_starts_the_one_picked_in_the_same_process() {
    let played = holds(
        Play::of("switched"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, 0);
    starts_again(&played, "resume", "s1.earlier");
}

/// Holds that the first session ended with `reason` and that `session` started after it with
/// the source of the same word, and ended the process by `/exit`.
fn starts_again(played: &Played, reason: &str, session: &str) {
    let ends = played.inputs_of("SessionEnd");
    let starts = played.inputs_of("SessionStart");
    assert_eq!(ends[0]["reason"], reason, "{:?}", ends[0]);
    assert_eq!(ends[0]["session_id"], "s1");
    assert_eq!(starts[1]["source"], reason, "{:?}", starts[1]);
    assert_eq!(starts[1]["session_id"], session);
    assert_eq!(ends[1]["session_id"], session);
    assert_eq!(ends[1]["reason"], "prompt_input_exit");
    assert_ne!(prompt_of(&ends[0]), prompt_of(&ends[1]));
}

#[test]
fn a_logout_ends_the_session_with_logout() {
    let played = holds(
        Play::of("logout"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    assert_eq!(played.code, 0);
    assert_eq!(played.inputs_of("SessionEnd")[0]["reason"], "logout");
}

#[test]
fn an_interrupt_beside_a_worker_leaves_the_call_of_the_worker_to_end_after_it() {
    let played = holds(
        Play::of("interrupted-beside-worker"),
        &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "SubagentStart",
            "PostToolBatch",
            "PreToolUse",
            "PreToolUse",
            "Interrupt",
            "PostToolUse",
            "PostToolBatch",
            "SubagentStop",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ],
    );
    let starts = played.inputs_of("PreToolUse");
    let ends = played.inputs_of("PostToolUse");
    // The worker's call, open at the interrupt, and the session's, which asked nothing.
    assert_eq!(starts[1]["tool_name"], "Read");
    assert!(starts[1]["agent_id"].is_string(), "{:?}", starts[1]);
    assert_eq!(starts[2]["tool_name"], "Bash");
    assert!(starts[2].get("agent_id").is_none(), "{:?}", starts[2]);
    assert!(played.inputs_of("PermissionRequest").is_empty());
    assert_eq!(played.inputs_of("Interrupt")[0]["reason"], "stop");
    // The worker's call ends after the interrupt, and the session's never does.
    assert_eq!(ends[1]["tool_use_id"], starts[1]["tool_use_id"]);
    assert!(
        ends.iter()
            .all(|end| end["tool_use_id"] != starts[2]["tool_use_id"]),
        "{ends:?}"
    );
    assert!(played.inputs_of("PostToolUseFailure").is_empty());
}

/// A path as B12's setup writes it in a command of the shell form: with forward slashes on
/// Windows, which Git Bash and PowerShell both read.
fn written(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// Whether a path stands bare in setup's command: letters, digits and `_ . / : -` alone.
fn bare(path: &str) -> bool {
    !path.starts_with('-')
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_./:-".contains(&byte))
}

/// The three forms of the command that B12's setup writes, a bare path, a path in single quotes
/// for `sh` and Git Bash, and a path after `&` in single quotes for PowerShell, and a form whose
/// meaning the shell changes: each runs in the shell that the rule of the harness names, and the
/// shell gives the program the words that it reads in the line.
#[test]
fn the_shell_form_runs_in_the_shell_that_the_rule_of_the_harness_names() {
    let scratch = Scratch::new();
    // The program in a folder whose name holds a space and an apostrophe, which setup quotes.
    let program = the_program();
    let folder = scratch.path().join("the dev's bin");
    std::fs::create_dir_all(&folder)
        .unwrap_or_else(|error| panic!("{} was not made: {error}", folder.display()));
    let copy = folder.join(program.file_name().unwrap_or_default());
    std::fs::copy(&program, &copy).unwrap_or_else(|error| {
        panic!("the program was not copied to {}: {error}", copy.display())
    });
    let plain = written(&program);
    let plain = bare(&plain).then_some(plain);
    let has_plain = plain.is_some();
    let quoted = format!("'{}'", written(&copy).replace('\'', r"'\''"));
    let in_powershell = format!("& '{}'", written(&copy).replace('\'', "''"));
    let played = Play::of("prompt")
        .headless()
        .in_folder("the work")
        .own(move |point, recorder| {
            (point == "UserPromptSubmit").then(|| {
                let to = format!("shim env --to {}", recorder.address);
                let line = |text: String, shell: Option<&str>| {
                    let mut hook = json!({ "type": "command", "command": text });
                    if let Some(shell) = shell {
                        hook["shell"] = json!(shell);
                    }
                    hook
                };
                let placed = "${CLAUDE_PROJECT_DIR}/hook";
                let mut hooks = vec![
                    line(format!("{quoted} {to} quoted"), Some("bash")),
                    line(
                        format!("{in_powershell} {to} powershell {placed}"),
                        Some("powershell"),
                    ),
                    line(
                        format!(r"{quoted} {to} changed C:\tools\hive.exe {placed}"),
                        None,
                    ),
                ];
                if let Some(plain) = &plain {
                    hooks.push(line(format!("{plain} {to} bare"), None));
                }
                hooks
            })
        })
        .played_in(scratch);
    assert_eq!(played.code, 0, "{}", played.log);
    let reports = played.recorder.reports();
    let words_of = |label: &str| {
        reports
            .iter()
            .find(|report| report.words.first().map(String::as_str) == Some(label))
            .map(|report| {
                (
                    report.words.clone(),
                    report.input["cwd"].as_str().unwrap_or_default().to_owned(),
                )
            })
    };
    let refused = |label: &str, shell: &str| {
        played.logged("UserPromptSubmit").iter().any(|line| {
            line.contains(&format!(" {label}"))
                && line.contains("failed to start")
                && line.contains(shell)
        })
    };
    let look = "look at Command::launch in crates/hive-testkit/src/fake/claude/settings.rs";
    let shells = Shells::find();
    let bash = if cfg!(windows) { "Git Bash" } else { "/bin/sh" };
    let log = &played.log;
    // A path in single quotes, an apostrophe in it, in `sh` or Git Bash.
    if shells.bash.is_some() {
        assert_eq!(
            words_of("quoted").map(|(words, _)| words),
            Some(vec!["quoted".to_owned()]),
            "{look}\n{log}"
        );
    } else {
        assert!(refused("quoted", bash), "{look}\n{log}");
    }
    // The same in PowerShell, which reads the placeholder from its environment as one word.
    if shells.powershell.is_some() {
        let (words, cwd) = words_of("powershell").unwrap_or_else(|| panic!("{look}\n{log}"));
        assert_eq!(
            words,
            ["powershell".to_owned(), format!("{cwd}/hook")],
            "{look}\n{log}"
        );
    } else {
        assert!(refused("powershell", "PowerShell"), "{look}\n{log}");
    }
    // A line whose meaning the shell changes: it takes the backslashes of a path that stands
    // outside quotes, and splits the folder of the session where its name has a space.
    if shells.bash.is_some() {
        let (words, cwd) = words_of("changed").unwrap_or_else(|| panic!("{look}\n{log}"));
        let mut wanted = vec!["changed".to_owned(), "C:toolshive.exe".to_owned()];
        let placed = format!("{cwd}/hook");
        wanted.extend(
            placed
                .split(' ')
                .filter(|word| !word.is_empty())
                .map(str::to_owned),
        );
        assert!(cwd.contains("the work"), "{cwd}");
        assert_eq!(words, wanted, "{look}\n{log}");
    } else if !cfg!(windows) {
        assert!(refused("changed", bash), "{look}\n{log}");
    }
    // A bare path reads alike in each shell.
    if has_plain && (shells.bash.is_some() || shells.powershell.is_some()) {
        assert_eq!(
            words_of("bare").map(|(words, _)| words),
            Some(vec!["bare".to_owned()]),
            "{look}\n{log}"
        );
    }
}

/// A hook of the shell form that exits with 2 is seen to exit with 2 in each shell. PowerShell
/// ends with 1 where the last program of its line failed, whatever its code, and the line of the
/// fake's own after the command ends it with the code of that program.
#[test]
fn a_hook_of_the_shell_form_that_exits_with_2_is_seen_to_exit_with_2_in_each_shell() {
    let program = written(&the_program());
    let quoted = format!("'{}'", program.replace('\'', r"'\''"));
    let in_powershell = format!("& '{}'", program.replace('\'', "''"));
    let played = Play::of("prompt")
        .headless()
        .own(move |point, recorder| {
            (point == "UserPromptSubmit").then(|| {
                // A shim that is no shim, which the program refuses with 2.
                let refused = format!("shim nowhere --to {}", recorder.address);
                vec![
                    json!({
                        "type": "command",
                        "command": format!("{quoted} {refused}"),
                        "shell": "bash",
                    }),
                    json!({
                        "type": "command",
                        "command": format!("{in_powershell} {refused}"),
                        "shell": "powershell",
                    }),
                    // A line whose last statement succeeds exits with 0, whatever a program
                    // before it gave.
                    json!({
                        "type": "command",
                        "command": format!("{in_powershell} {refused}; Write-Output after"),
                        "shell": "powershell",
                    }),
                ]
            })
        })
        .played();
    assert_eq!(played.code, 0, "{}", played.log);
    let logged = played.logged("UserPromptSubmit");
    let shells = Shells::find();
    let bash = if cfg!(windows) { "Git Bash" } else { "/bin/sh" };
    let look = "look at Command::launch in crates/hive-testkit/src/fake/claude/settings.rs";
    for (form, after, found, shell, status) in [
        ("UserPromptSubmit ['", false, shells.bash.is_some(), bash, 2),
        (
            "UserPromptSubmit [& '",
            false,
            shells.powershell.is_some(),
            "PowerShell",
            2,
        ),
        (
            "UserPromptSubmit [& '",
            true,
            shells.powershell.is_some(),
            "PowerShell",
            0,
        ),
    ] {
        let line = logged
            .iter()
            .find(|line| line.contains(form) && line.contains("; Write-Output after]") == after)
            .unwrap_or_else(|| panic!("no line of `{form}`: {logged:?}"));
        if found {
            assert!(
                line.contains(&format!("] finished with status {status}; ")),
                "{line}: the hook exited with {status} in {shell}: {look}"
            );
        } else {
            assert!(
                line.contains("failed to start") && line.contains(shell),
                "{line}: {look}"
            );
        }
    }
}

/// The value of the header `name` among the headers of a request, in any case.
fn header<'a>(head: &'a [(String, String)], name: &str) -> Option<&'a str> {
    head.iter()
        .find(|(given, _)| given.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// A hook of the type `http` posts the input of its point with its headers, its variables in
/// place where `allowedEnvVars` lists them, and the fake reads the answer as the page says: a
/// status of 2xx with an empty body or an object of JSON is success, and any other body or status
/// is a non-blocking error. The start takes no hook of this type.
#[test]
fn a_hook_of_the_type_http_posts_its_input_and_reads_its_answer() {
    let played = Play::of("prompt")
        .with_env("HIVE_KEY", "k1")
        .with_env("NOT_LISTED", "x")
        .own(|_, recorder| {
            Some(vec![json!({
                "type": "http",
                "url": recorder.url(),
                "headers": {
                    "Authorization": "Bearer $HIVE_KEY",
                    "X-Mixed": "${HIVE_KEY}-$NOT_LISTED-${CLAUDE_CODE_SESSION_ID}-$-${}-a$",
                },
                "allowedEnvVars": ["HIVE_KEY", "CLAUDE_CODE_SESSION_ID"],
                "timeout": 30,
            })])
        })
        .saying(|point| match point {
            "Stop" => r#"{"continue":true}"#,
            "MessageDisplay" => "plain words",
            _ => "",
        })
        .answering_with(|point| if point == "SessionEnd" { 401 } else { 200 })
        .played();
    let look = "look at Request and wait_out in crates/hive-testkit/src/fake/claude/hooks.rs";
    assert_eq!(played.code, 0, "{}", played.log);
    assert_eq!(
        played.points(),
        ["UserPromptSubmit", "Stop", "MessageDisplay", "SessionEnd"],
        "every point but the start posts its input, as the start takes no hook of the type http: {look}. The debug file says:\n{}",
        played.log
    );
    let heads = played.recorder.heads("UserPromptSubmit");
    let head = &heads[0];
    assert_eq!(
        header(head, "Content-Type"),
        Some("application/json"),
        "{head:?}: {look}"
    );
    assert_eq!(
        header(head, "Host"),
        Some(played.recorder.address.to_string().as_str()),
        "{head:?}: {look}"
    );
    assert_eq!(
        header(head, "Authorization"),
        Some("Bearer k1"),
        "{head:?}: {look}"
    );
    assert_eq!(
        header(head, "X-Mixed"),
        Some("k1--s1-$-${}-a$"),
        "a variable that allowedEnvVars does not list is an empty string, and a $ that names none stays: {head:?}: {look}"
    );
    let url = played.recorder.url();
    assert_eq!(
        played.logged("UserPromptSubmit"),
        [format!(
            "Hooks: UserPromptSubmit [{url}] answered with status 200; body: \"\""
        )],
        "{look}"
    );
    assert_eq!(
        played.logged("Stop"),
        [format!(
            "Hooks: Stop [{url}] answered with status 200; body: \"{{\\\"continue\\\":true}}\""
        )],
        "{look}"
    );
    assert_eq!(
        played.logged("MessageDisplay"),
        [format!(
            "Hooks: MessageDisplay [{url}] failed with a non-blocking error: status 200 with a body that is neither empty nor an object of JSON; body: \"plain words\""
        )],
        "{look}"
    );
    assert_eq!(
        played.logged("SessionEnd"),
        [format!(
            "Hooks: SessionEnd:prompt_input_exit [{url}] failed with a non-blocking error: status 401; body: \"\""
        )],
        "{look}"
    );
    assert!(played.logged("SessionStart").is_empty(), "{}", played.log);
}

/// A hook of the type `http` that finds nothing on its port, or whose answer does not come within
/// its wait, is a non-blocking error, or one that blocks the action where its `onFailure` says
/// so, and the session goes on. A URL off loopback is posted to by no test.
#[test]
fn a_hook_of_the_type_http_that_fails_is_said_and_the_session_goes_on() {
    let nobody = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .unwrap_or_else(|error| panic!("no port was handed out: {error}"));
    let played = Play::of("prompt")
        .hold(|point, _| {
            if point == "MessageDisplay" {
                Hold::Never
            } else {
                Hold::Now
            }
        })
        .own(move |point, recorder| match point {
            "UserPromptSubmit" => Some(vec![json!({
                "type": "http",
                "url": format!("http://{nobody}/hooks/claude-code"),
                "timeout": 30,
            })]),
            "Stop" => Some(vec![json!({
                "type": "http",
                "url": format!("http://{nobody}/hooks/claude-code"),
                "timeout": 30,
                "onFailure": "block",
            })]),
            "MessageDisplay" => Some(vec![json!({
                "type": "http",
                "url": recorder.url(),
                "timeout": 0.5,
            })]),
            "SessionEnd" => Some(vec![
                json!({ "type": "http", "url": "http://192.0.2.1/hooks", "timeout": 30 }),
                json!({ "type": "http", "url": format!("https://{}/hooks", recorder.address), "timeout": 30 }),
            ]),
            _ => None,
        })
        .played();
    let look = "look at Request and wait_out in crates/hive-testkit/src/fake/claude/hooks.rs";
    assert_eq!(
        played.code, 0,
        "the session goes on after every failure: {}",
        played.log
    );
    assert_eq!(
        played.points(),
        ["SessionStart", "MessageDisplay"],
        "{look}. The debug file says:\n{}",
        played.log
    );
    let refused = format!(
        "Hooks: UserPromptSubmit [http://{nobody}/hooks/claude-code] failed with a non-blocking error: the request failed: "
    );
    let prompt = played.logged("UserPromptSubmit");
    assert!(
        prompt.len() == 1 && prompt[0].starts_with(&refused),
        "{prompt:?}: {look}"
    );
    let blocked = format!(
        "Hooks: Stop [http://{nobody}/hooks/claude-code] failed, which blocks the action: the request failed: "
    );
    let stop = played.logged("Stop");
    assert!(
        stop.len() == 1 && stop[0].starts_with(&blocked),
        "{stop:?}: {look}"
    );
    assert_eq!(
        played.logged("MessageDisplay"),
        [format!(
            "Hooks: MessageDisplay [{}] failed with a non-blocking error: timed out after 500ms",
            played.recorder.url()
        )],
        "{look}"
    );
    let end = played.logged("SessionEnd");
    assert_eq!(end.len(), 2, "{end:?}");
    for (line, why) in end.iter().zip([
        "its host is not on loopback",
        "it does not start with `http://`",
    ]) {
        assert!(
            line.contains("failed to start: the fake posts to a URL of `http` on loopback alone")
                && line.ends_with(why),
            "{line}: {look}"
        );
    }
}

/// The harness waits for every hook of the type `http`, as `async` is a field of a command alone:
/// a hook whose answer is held until a later point arrives runs out of its wait, and its request
/// is cancelled, its connection closed, before the later point arrives.
#[test]
fn a_hook_of_the_type_http_is_waited_for_whatever_its_async_says() {
    let played = Play::of("prompt")
        .hold(|point, _| {
            if point == "UserPromptSubmit" {
                Hold::Until("Stop")
            } else {
                Hold::Now
            }
        })
        .own(|point, recorder| {
            (point == "UserPromptSubmit").then(|| {
                vec![json!({ "type": "http", "url": recorder.url(), "async": true, "timeout": 1 })]
            })
        })
        .played();
    let look = "look at Hooks::start in crates/hive-testkit/src/fake/claude/hooks.rs";
    assert_eq!(
        played.logged("UserPromptSubmit"),
        [format!(
            "Hooks: UserPromptSubmit [{}] failed with a non-blocking error: timed out after 1000ms",
            played.recorder.url()
        )],
        "{look}. The debug file says:\n{}",
        played.log
    );
    let seen = played.recorder.seen();
    assert!(
        seen.contains(&Seen::Dropped("UserPromptSubmit".into()))
            && !seen.contains(&Seen::Answered("UserPromptSubmit".into())),
        "the answer that the end of the turn released found the request of the prompt cancelled: {seen:?}: {look}"
    );
}
