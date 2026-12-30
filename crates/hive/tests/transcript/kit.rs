//! What the tests of the conversations stand on: a daemon that serves in the process of the test
//! on a home of its own, a folder of transcripts of an invented session that its importer has on its
//! list, and the stream of a conversation as a client reads it.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::kept::keep_a_port_of_the_system;
use hive::daemon::listen::{Config, serve, start};
use hive::daemon::logs::{Rotating, Rotation, Stamped};
use hive::daemon::sources::pause;
use hive::import::folders;
use hive_api::contract::live::LAST_EVENT_ID;
use hive_api::contract::transcripts::{ItemContent, TranscriptItem, TranscriptPage};
use hive_claude::adapter::HARNESS;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// The most that a test waits for each step, a timeout of a socket or a channel, which only a
/// failure reaches: twelve ticks of the importer.
pub const WAIT: Duration = Duration::from_secs(60);

/// The time from one look of a test for something to the next.
const LOOKS: Duration = Duration::from_millis(20);

/// The same where a test measures how long something takes, for the first hundred looks: each is a
/// connection of its own, and a system has only so many.
const CLOSE_LOOKS: Duration = Duration::from_millis(5);

/// The harness's id of the invented session of the tests.
pub const SESSION: &str = "7c1e2f3a-4b5d-4c6e-8f70-1a2b3c4d5e6f";

/// The harness's id of an invented worker of it.
pub const WORKER: &str = "a7d3c1b9e5f20846a";

/// A line of the person or of the agent, as the harness writes it.
pub fn line(n: u32, by: &str, text: &str) -> String {
    let content = if by == "assistant" {
        json!([{ "type": "text", "text": text }])
    } else {
        json!(text)
    };
    let mut message = json!({ "role": by, "content": content });
    if by == "assistant" {
        message["id"] = json!(format!("msg_{n:020}"));
        message["type"] = json!("message");
        message["model"] = json!("claude-opus-5-5");
        message["stop_reason"] = json!("end_turn");
        message["usage"] = json!({ "input_tokens": 2, "output_tokens": 3 });
    }
    let mut line = json!({
        "parentUuid": Value::Null,
        "isSidechain": false,
        "type": by,
        "message": message,
        "uuid": format!("00000000-0000-4000-8000-{n:012}"),
        "timestamp": format!("2030-01-07T08:{:02}:{:02}.000Z", n / 60 % 60, n % 60),
        "cwd": "/work/shop",
        "sessionId": SESSION,
        "version": "2.1.354",
        "userType": "external",
        "gitBranch": "main",
    });
    if by == "assistant" {
        line["requestId"] = json!(format!("req_{n:020}"));
    }
    format!("{line}\n")
}

/// The lines by which the agent of the session starts [`WORKER`]: the call and its result, after which
/// the worker runs on.
pub fn starts_the_worker(n: u32) -> String {
    let mut call: Value =
        serde_json::from_str(&line(n, "assistant", "")).expect("a line of a test");
    call["message"]["content"] = json!([{
        "type": "tool_use",
        "id": "toolu_1",
        "name": "Agent",
        "input": { "description": "a look", "prompt": "look into the barn", "subagent_type": "Explore" },
    }]);
    let mut result: Value =
        serde_json::from_str(&line(n + 1, "user", "")).expect("a line of a test");
    result["message"]["content"] = json!([{
        "type": "tool_result",
        "tool_use_id": "toolu_1",
        "content": [{ "type": "text", "text": "it runs" }],
    }]);
    result["toolUseResult"] =
        json!({ "status": "async_launched", "agentId": WORKER, "agentType": "Explore" });
    format!("{call}\n{result}\n")
}

/// The same line as one of the worker of the session.
pub fn of_the_worker(line: &str) -> String {
    let mut line: Value = serde_json::from_str(line).expect("a line of a test");
    line["isSidechain"] = json!(true);
    line["agentId"] = json!(WORKER);
    format!("{line}\n")
}

/// The folder of the transcripts of a test, apart from the home of its daemon.
pub struct Transcripts {
    home: Home,
}

impl Transcripts {
    /// A folder with the transcript of [`SESSION`] that holds `text`.
    pub fn of(word: &str, text: &str) -> Self {
        let these = Self {
            home: Home::new(word).expect("a home of the test"),
        };
        fs::create_dir_all(these.project()).expect("the folder of the project");
        these.append(text);
        these
    }

    /// The folder that is on the list of the importer.
    pub fn folder(&self) -> PathBuf {
        self.home.folder().join("projects")
    }

    fn project(&self) -> PathBuf {
        self.folder().join("p-shop")
    }

    /// The transcript of the session.
    pub fn path(&self) -> PathBuf {
        self.project().join(format!("{SESSION}.jsonl"))
    }

    /// The transcript of the worker.
    pub fn worker(&self) -> PathBuf {
        self.project()
            .join(SESSION)
            .join("subagents")
            .join(format!("agent-{WORKER}.jsonl"))
    }

    /// Appends `text` to the transcript of the session, as the harness appends its lines.
    pub fn append(&self, text: &str) {
        append(&self.path(), text);
    }
}

/// Appends `text` to the file at `path`.
pub fn append(path: &Path, text: &str) {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .expect("the transcript is appended to");
}

/// A home of a daemon whose importer has the folder of `transcripts` on its list.
pub fn home(word: &str, transcripts: &Transcripts) -> Home {
    let home = Home::new(word).expect("a home of the test");
    folders::add(home.folder(), HARNESS, &transcripts.folder()).expect("the folder is listed");
    keep_a_port_of_the_system(home.folder(), at(1_893_456_000_000)).expect("a port is kept");
    home
}

fn at(ms: i64) -> Timestamp {
    Timestamp::from_unix_millis(ms).expect("a time")
}

/// A daemon of a test, serving on a thread. Its clock stands still but where a test waits for what
/// the importer takes in ([`Serving::soon`]): the importer gives way to the hub until some time
/// passed on that clock.
pub struct Serving {
    clock: Arc<SimulatedClock>,
    port: u16,
    token: String,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// The daemon of `home`, on a simulated clock and the randomness of `seed`.
    pub fn start(home: &Path, seed: u64) -> Self {
        Self::saying(home, seed, Diagnostics::new().0)
    }

    /// The daemon of `home` as [`Serving::start`] starts it, with the log in its home that one which
    /// runs detached writes, and the end of the log that takes lines.
    pub fn logged(home: &Path, seed: u64) -> (Self, Diagnostics) {
        let (diagnostics, queue) = Diagnostics::new();
        let log = Rotating::open(home, Rotation::DAEMON).expect("the log opens");
        let clock = Arc::new(SimulatedClock::new(at(1_893_456_000_000)));
        queue
            .write_to(Stamped::new(log, clock))
            .expect("the log has its thread");
        (Self::saying(home, seed, diagnostics.clone()), diagnostics)
    }

    fn saying(home: &Path, seed: u64, diagnostics: Diagnostics) -> Self {
        let clock = Arc::new(SimulatedClock::new(at(1_893_456_000_000)));
        let started = start(
            &Config {
                home: home.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::clone(&clock) as Arc<dyn Clock>,
            Arc::new(SeededEntropy::new(seed)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
        let (port, token) = (started.port, started.token.as_str().to_owned());
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self {
            clock,
            port,
            token,
            stop: Some(stop),
            end,
        }
    }

    /// Stops the daemon, and waits until its serving ended well.
    pub fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end
            .recv_timeout(WAIT)
            .expect("the serving ends")
            .expect("the serving ends well");
    }

    /// The connection on which `GET target` was sent, with the heads `more`.
    fn sent(&self, target: &str, more: &str) -> TcpStream {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut stream = TcpStream::connect(address).expect("a connection to the daemon");
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        let head = format!(
            "GET {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\n{more}\r\n",
            self.token
        );
        stream.write_all(head.as_bytes()).expect("the request");
        stream
    }

    /// A connection on which one hook after another is posted.
    pub fn kept(&self) -> Kept {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let stream = TcpStream::connect(address).expect("a connection to the daemon");
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream.set_nodelay(true).expect("no delay");
        Kept {
            head: format!(
                "POST /hooks/{HARNESS} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\n",
                self.token
            ),
            stream: BufReader::new(stream),
        }
    }

    /// What `look` finds, looked for again until it does. The clock of the daemon moves with each
    /// look.
    pub fn soon<T>(&self, what: &str, look: impl FnMut() -> Option<T>) -> T {
        self.soon_by(what, |_| LOOKS, look)
    }

    /// The same, with the time `apart` after each look by its number.
    fn soon_by<T>(
        &self,
        what: &str,
        apart: impl Fn(u32) -> Duration,
        mut look: impl FnMut() -> Option<T>,
    ) -> T {
        let bound = Deadline::after(WAIT);
        let mut looks = 0;
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert!(!bound.passed(), "within {WAIT:?}: {what}");
            let apart = apart(looks);
            looks += 1;
            pause(apart);
            let moves = u64::try_from(apart.as_millis()).unwrap_or(u64::MAX);
            let moves = hive_core::time::Duration::from_millis(moves).expect("a time");
            self.clock.advance(moves);
        }
    }

    /// The status and the body of the answer to `GET target`.
    pub fn get(&self, target: &str) -> (u16, Value) {
        let (status, body) = self.answer(target);
        (status, serde_json::from_str(&body).expect("a body of JSON"))
    }

    /// The status and the text of the answer to `GET target`, read whole.
    fn answer(&self, target: &str) -> (u16, String) {
        let mut stream = self.sent(target, "Connection: close\r\n");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).expect("the answer is read");
        let text = String::from_utf8(answer).expect("an answer of text");
        let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains("content-length:"), "in one piece: {head}");
        (status(head), body.to_owned())
    }

    /// The page that `target` asks for.
    pub fn page(&self, target: &str) -> TranscriptPage {
        let (status, body) = self.answer(target);
        assert_eq!(status, 200, "GET {target}");
        TranscriptPage::read(body.as_bytes()).expect("a page of a conversation")
    }

    /// The id of the one session of the log, once the importer has taken it in.
    pub fn session(&self) -> String {
        self.soon("the importer takes the session in", || self.listed())
    }

    /// The same for a test that measures how long that takes, which looks more often.
    pub fn session_at_once(&self) -> String {
        let apart = |looks| if looks < 100 { CLOSE_LOOKS } else { LOOKS };
        self.soon_by("the importer takes the session in", apart, || self.listed())
    }

    /// The id of the first session of the list, where it holds one.
    fn listed(&self) -> Option<String> {
        let (_, page) = self.get("/v1/sessions?limit=1000");
        let id = page["items"][0]["session"]["id"].as_str();
        id.map(str::to_owned)
    }

    /// The id of the one in-session worker of the log, once the importer has taken it in.
    pub fn worker(&self) -> String {
        self.soon("the importer takes the worker in", || {
            let (_, page) = self.get("/v1/agents?limit=1000");
            page["items"].as_array()?.iter().find_map(|item| {
                (item["agent"]["hosting"] == "in_session")
                    .then(|| item["agent"]["id"].as_str().map(str::to_owned))?
            })
        })
    }

    /// The page of the session `id` once the daemon has a file for it.
    pub fn read(&self, id: &str) -> TranscriptPage {
        self.soon("the transcript is found", || {
            let page = self.page(&format!("/v1/transcripts/{id}"));
            page.unread.is_none().then_some(page)
        })
    }

    /// The stream of `target`, after the cursor `after`, and the status of its answer.
    pub fn live(&self, target: &str, after: Option<&str>) -> (u16, Stream) {
        let more = after.map_or_else(String::new, |after| format!("{LAST_EVENT_ID}: {after}\r\n"));
        let mut reader = BufReader::new(Socket(Arc::new(self.sent(target, &more))));
        let head = head(&mut reader);
        (
            status(&head),
            Stream {
                reader: BufReader::new(Chunked::new(reader)),
                waiting: VecDeque::new(),
            },
        )
    }
}

/// A connection of the hooks of one session.
pub struct Kept {
    head: String,
    stream: BufReader<TcpStream>,
}

impl Kept {
    /// Posts the hook `body`, and reads its answer whole.
    pub fn hook(&mut self, body: &str) {
        let request = format!("{}Content-Length: {}\r\n\r\n{body}", self.head, body.len());
        (self.stream.get_mut().write_all(request.as_bytes())).expect("the hook is written");
        let head = head(&mut self.stream);
        assert_eq!(status(&head), 200, "{head}");
        let length = head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, length)| length.trim().parse().ok())
            .unwrap_or(0);
        let mut answer = vec![0; length];
        self.stream.read_exact(&mut answer).expect("the answer");
    }
}

fn head(reader: &mut impl BufRead) -> String {
    let mut head = String::new();
    loop {
        let from = head.len();
        let read = reader.read_line(&mut head).expect("the head of the answer");
        assert!(read > 0, "the connection ended before its head: {head}");
        if &head[from..] == "\r\n" {
            return head;
        }
    }
}

fn status(head: &str) -> u16 {
    head.split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .expect("a status")
}

/// The body of a chunked answer, read as it comes.
struct Chunked<R> {
    inner: R,
    left: usize,
    first: bool,
    ended: bool,
}

impl<R> Chunked<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            left: 0,
            first: true,
            ended: false,
        }
    }
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.ended {
            return Ok(0);
        }
        if self.left == 0 {
            let mut line = String::new();
            if !self.first {
                self.inner.read_line(&mut line)?;
                line.clear();
            }
            self.first = false;
            self.inner.read_line(&mut line)?;
            self.left = usize::from_str_radix(line.trim(), 16).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "no size of a chunk")
            })?;
            if self.left == 0 {
                self.ended = true;
                return Ok(0);
            }
        }
        let most = buf.len().min(self.left);
        let read = self.inner.read(&mut buf[..most])?;
        self.left -= read;
        if read == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(read)
    }
}

/// The socket of a stream, which another thread may end while it is read.
struct Socket(Arc<TcpStream>);

impl Read for Socket {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.0.as_ref().read(into)
    }
}

/// The stream of a conversation, read frame by frame.
pub struct Stream {
    reader: BufReader<Chunked<BufReader<Socket>>>,
    /// The words of the last frame that [`Stream::word`] has not given yet.
    waiting: VecDeque<String>,
}

/// One frame of it.
#[derive(Debug, Default)]
pub struct Got {
    /// Its cursor.
    pub id: Option<String>,
    /// Its name.
    pub event: String,
    /// What it holds.
    pub data: Value,
}

impl Stream {
    /// The next frame that has a name, or `None` where the stream ended whole.
    pub fn next(&mut self) -> Option<Got> {
        self.next_of("a frame of any name")
    }

    /// [`Stream::next`] for a test that waits for `what`, which it says where no frame came within
    /// [`WAIT`]. The timeout of the socket alone never passes: the daemon keeps a stream that rests
    /// open with comments.
    fn next_of(&mut self, what: &str) -> Option<Got> {
        let bound = Deadline::after(WAIT);
        let mut got = Got::default();
        loop {
            assert!(!bound.passed(), "no frame within {WAIT:?}: {what}");
            let mut line = String::new();
            let read = (self.reader.read_line(&mut line))
                .unwrap_or_else(|why| panic!("no line of a frame, {why}: {what}"));
            if read == 0 {
                return None;
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if got.event.is_empty() {
                    continue;
                }
                return Some(got);
            }
            if let Some(id) = line.strip_prefix("id: ") {
                got.id = Some(id.to_owned());
            } else if let Some(event) = line.strip_prefix("event: ") {
                got.event = event.to_owned();
            } else if let Some(data) = line.strip_prefix("data: ") {
                got.data = serde_json::from_str(data).expect("the data of a frame");
            }
        }
    }

    /// The words of the next item, over the frames that carry them.
    pub fn word(&mut self) -> String {
        loop {
            if let Some(word) = self.waiting.pop_front() {
                return word;
            }
            let got = self.one("transcript_appended");
            let items: Vec<TranscriptItem> =
                serde_json::from_value(got.data["items"].clone()).expect("the items of a frame");
            self.waiting.extend(words(&items));
        }
    }

    /// The socket of the stream, by which its reading is ended from outside.
    pub fn socket(&self) -> Arc<TcpStream> {
        Arc::clone(&self.reader.get_ref().inner.get_ref().0)
    }

    /// Reads the stream until it ends or its socket is shut, and gives nothing of it.
    pub fn drain(mut self) {
        let _ = std::io::copy(&mut self.reader, &mut std::io::sink());
    }

    /// The next frame, which has this name.
    pub fn one(&mut self, event: &str) -> Got {
        let got =
            (self.next_of(event)).unwrap_or_else(|| panic!("the stream ended before {event}"));
        assert_eq!(got.event, event, "{got:?}");
        got
    }

    /// The texts of the frames up to the one that ends with `last`, and the cursor of that one.
    pub fn until(&mut self, last: &str) -> (Vec<String>, String) {
        let mut said = Vec::new();
        loop {
            let got = self.one("transcript_appended");
            let items: Vec<TranscriptItem> =
                serde_json::from_value(got.data["items"].clone()).expect("the items of a frame");
            said.extend(words(&items));
            if said.last().is_some_and(|text| text == last) {
                return (said, got.id.expect("the cursor of a frame"));
            }
        }
    }
}

/// The words of `items`, in their order.
pub fn words(items: &[TranscriptItem]) -> Vec<String> {
    items
        .iter()
        .filter_map(|item| match &item.content {
            ItemContent::Words { text } => Some(text.text.clone()),
            _ => None,
        })
        .collect()
}
