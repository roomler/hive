//! What a daemon answers while it still reads its store.
//!
//! A start binds its port and then reads the whole log into the projections (the module doc of
//! `listen.rs`, The start). On a home of many events that takes minutes, and a request that reached
//! the port waited unanswered meanwhile: a page stayed blank, and a command ran into its timeout.
//! So a start that takes longer than [`OPENS_AFTER`] answers at its port from then on, without the
//! hub, until the daemon serves:
//!
//! - The door judges each request as ever, by the same rules in the same order, and its refusal is
//!   the answer. The key of the hooks passes on the path of a hook, as it does later.
//! - A document of the web UI is a small page that says that Hive starts, and asks again by itself
//!   until the web UI is there (`ui::starts`). A file under `/assets/` is served as ever, since a
//!   page that is open may still load one.
//! - Every other request is `503 busy` with `Retry-After`, and says how far the start is, in the
//!   words of `starting.rs`. The one route that takes no credential is told that Hive starts and no
//!   more, since how far it is says how many events the home holds. A shim that hands a hook over keeps it in the spool then, which the
//!   daemon drains once it serves, and a command says it to the person.
//!
//! Each answer carries the proof of its nonce, and closes its connection, so that no connection
//! stays with these answers once the hub gives them. The front has the listener of the start and
//! gives it back at its end: the port listens all the while, and no clone of the listener is made,
//! which a child process would inherit on Windows.
//!
//! At its end the front takes no more connections: those wait for the hub. A client that is connected
//! and whose request has not come has [`SENDS`] to send it, and is answered as before, so that no
//! hook of the form `http` is closed unanswered for the moment in which it came. One that sends
//! nothing within that, as a connection that a browser opens ahead, is closed unanswered.
//!
//! No client passes the door without the token of this start, so the front writes `api.json` as it
//! opens. The word of the start stands beside it until the daemon serves, and the commands that
//! wait for a daemon read the word first (`command.rs`). The start writes the same `api.json` once
//! more at its end, and reads it back. Where the start fails, the front removes the file.
//!
//! A start that ends sooner opens no front. A request that came meanwhile waits in the queue of the
//! listener and is answered by the hub, so a hook of the form `http`, which has no spool, is not
//! refused for a start of a moment.

use std::io;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axum::extract::ConnectInfo;
use axum::http::HeaderValue;
use axum::http::header::CONNECTION;
use axum::response::Response;
use hive_api::contract::door::{ApiFile, Asked, Door, Reached, admit};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::routes::Method;
use hive_api::server;
use hive_core::clock::Clock;
use tokio::sync::oneshot;

use super::{
    Bounds, Connections, Diagnostics, Keys, Next, Own, Pace, PathBuf, Phase, Starting, body_most,
    carried, from_binary, proven_by, read_body, remove_api_file, response, ui, write_api_file,
};
use crate::daemon::hook_key::Judged;
use crate::daemon::sources::Deadline;

/// How long a start takes, from the bind of its port, before its front opens: less than a command waits
/// for an answer, and more than the start of a small home takes on a busy machine.
pub const OPENS_AFTER: Duration = Duration::from_secs(3);

/// How long the end of the front waits for the clients that are connected and whose request has not
/// come. A front with no such client ends at once.
pub const SENDS: Duration = Duration::from_millis(250);

/// How often the end of the front looks whether such a client is left.
const LOOKS: Duration = Duration::from_millis(5);

/// How long the end of the front waits after that for the requests under way, which it answers at once: a
/// client that sends its request slowly holds the start no longer.
const GRACE: Duration = Duration::from_millis(500);

/// The bounds of a request to the front.
pub const BOUNDS: Bounds = Bounds {
    grace: GRACE,
    ..Bounds::DAEMON
};

/// The seconds that `Retry-After` names, after which a page asks again.
const RETRY_AFTER: &str = "2";

/// What the front answers with.
pub struct Facing {
    /// The home, into which it writes `api.json`.
    pub home: PathBuf,
    /// What it writes there: the port, the token and the proof key of this start.
    pub file: ApiFile,
    /// The door of the daemon.
    pub door: Door,
    /// The key of the hooks of the form `http`.
    pub keys: Arc<Keys>,
    /// The clock, by which the key of the hooks is judged.
    pub clock: Arc<dyn Clock>,
    /// The origin of the dev server, to which a page is sent.
    pub dev: Option<String>,
    /// How far the start is.
    pub starting: Arc<Starting>,
    /// Where it says what failed.
    pub diagnostics: Diagnostics,
    /// The bounds of a request, [`BOUNDS`] outside a test.
    pub bounds: Bounds,
    /// How long its end waits for a request that has not come, [`SENDS`] outside a test.
    pub sends: Duration,
}

/// The front of a start: [`Front::over`] ends it where the start passed, and its drop where the
/// start failed.
pub struct Front {
    home: PathBuf,
    ends: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<io::Result<TcpListener>>>,
    /// Whether it wrote `api.json`.
    named: Arc<AtomicBool>,
}

impl Front {
    /// The front of `listener`, which opens once `after` has passed, on a thread of its own, as the
    /// thread of the start reads the log.
    pub fn open(listener: TcpListener, facing: Facing, after: Duration) -> io::Result<Self> {
        let named = Arc::new(AtomicBool::new(false));
        let (ends, ended) = oneshot::channel();
        let home = facing.home.clone();
        let names = Arc::clone(&named);
        let thread = thread::Builder::new()
            .name("front".to_owned())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        facing.says_nothing(&error);
                        return Ok(listener);
                    }
                };
                runtime.block_on(faced(listener, facing, (after, ended), &names))
            })?;
        Ok(Self {
            home,
            ends: Some(ends),
            thread: Some(thread),
            named,
        })
    }

    /// Ends the front of a start that passed, and gives the listener back. The requests under way are
    /// answered first, and `api.json` stays: the start writes it again.
    pub fn over(mut self) -> io::Result<TcpListener> {
        let listener = self.end()?;
        self.named.store(false, Ordering::SeqCst);
        Ok(listener)
    }

    fn end(&mut self) -> io::Result<TcpListener> {
        if let Some(ends) = self.ends.take() {
            let _ = ends.send(());
        }
        self.thread
            .take()
            .and_then(|thread| thread.join().ok())
            .unwrap_or_else(|| Err(io::Error::other("the front of the start panicked")))
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        let _ = self.end();
        if self.named.load(Ordering::SeqCst) {
            let _ = remove_api_file(&self.home);
        }
    }
}

/// Waits `after`, and answers from then on until `ended`. It gives the listener back.
async fn faced(
    listener: TcpListener,
    facing: Facing,
    (after, mut ended): (Duration, oneshot::Receiver<()>),
    named: &AtomicBool,
) -> io::Result<TcpListener> {
    let mut opens = Deadline::after(after);
    tokio::select! {
        biased;
        _ = &mut ended => return Ok(listener),
        () = &mut opens => {}
    }
    // The port listens since the start bound it, so a client that finds the file is answered.
    if let Err(error) = write_api_file(&facing.home, &facing.file) {
        facing.says_nothing(&error);
        return Ok(listener);
    }
    named.store(true, Ordering::SeqCst);
    let facing = Arc::new(facing);
    let faces = Arc::clone(&facing);
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let facing = Arc::clone(&faces);
        async move { facing.answer(request).await }
    });
    let connections = Arc::<Connections>::default();
    let (rests, resting) = oneshot::channel();
    let (held, sends) = (Arc::clone(&connections), facing.sends);
    let ends = async move {
        let _ = ended.await;
        let _ = rests.send(());
        let mut within = Deadline::after(sends);
        while held.awaits_a_first() {
            tokio::select! {
                biased;
                () = &mut within => break,
                () = Deadline::after(LOOKS) => {}
            }
        }
    };
    let (back, given) = oneshot::channel();
    let next = Next {
        back,
        rests: resting,
    };
    let carrying = carried(listener, app, ends, facing.bounds, connections, Some(next));
    if let (Err(error), _) = carrying.await {
        facing.says_nothing(&error);
    }
    given
        .await
        .map_err(|_| io::Error::other("the listener of the start is gone"))?
        .into_std()
}

impl Facing {
    /// Says that the front does not answer, and why. The start goes on.
    fn says_nothing(&self, error: &io::Error) {
        self.diagnostics.say(format!(
            "hive daemon: no request is answered until the store is read: {error}"
        ));
    }

    /// The answer to one request, with the proof of its nonce.
    async fn answer(&self, request: axum::extract::Request) -> Response {
        let pace = request
            .extensions()
            .get::<ConnectInfo<Pace>>()
            .map_or_else(Pace::default, |ConnectInfo(pace)| pace.clone());
        let (head, body) = request.into_parts();
        let headers: Vec<(&str, &str)> = head
            .headers
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)))
            .collect();
        let asked = Asked {
            method: head.method.as_str(),
            path: head.uri.path(),
            headers: &headers,
        };
        let own = Own::of(asked.path);
        let judged = self.judges(&asked, own.as_ref());
        if judged.is_ok() {
            // The body is read and dropped, so that the client that sends it reads the answer.
            pace.begin(Phase::Body);
            let _ = read_body(&head.headers, body, body_most(own.as_ref())).await;
        }
        pace.begin(Phase::Answer);
        let mut answered = match (judged, own) {
            (Err(code), _) => response(server::refuse(code), true),
            (Ok(_), Some(Own::Page { path })) => {
                self.page(&asked, path, head.uri.query().unwrap_or(""))
            }
            (Ok(known), _) => response(self.starts(known), true),
        };
        answered
            .headers_mut()
            .extend(proven_by(&self.file.proof, &headers));
        answered
    }

    /// What the door says of a request, as it does once the daemon serves, but for the key of the
    /// hooks on the path of a hook and for a page (`paths.rs`): whether the request that passes
    /// brought a credential, or the code of its refusal.
    fn judges(&self, asked: &Asked<'_>, own: Option<&Own<'_>>) -> Result<bool, ErrorCode> {
        let code = match admit(&self.door, asked) {
            Ok(passed) => return Ok(!matches!(passed.reach(), Reached::Code { .. })),
            Err(code) => code,
        };
        match own {
            Some(Own::Page { .. }) if ui::served_after(code, asked) => Ok(false),
            // Whether the session of a key that was turned stood before the turn is in the log, and
            // the hub alone knows it. Such a hook is asked to come again.
            Some(Own::Hook { .. })
                if code == ErrorCode::TokenRefused
                    && asked.method == "POST"
                    && matches!(
                        self.keys.judge(asked.headers, self.clock.now(), |_| true),
                        Judged::Key | Judged::Previous
                    ) =>
            {
                Ok(true)
            }
            _ => Err(code),
        }
    }

    /// What a path of the web UI is answered with.
    fn page(&self, asked: &Asked<'_>, path: &str, query: &str) -> Response {
        if asked.method != "GET" {
            let problem = Problem::new(ErrorCode::MethodNotAllowed, "A page is got.");
            return response(server::problem(&problem, &[Method::Get]), true);
        }
        match ui::page(path, self.dev.as_deref()) {
            ui::Served::Dev { origin } => response(ui::to_dev(origin, path, query), true),
            _ if ui::is_document(path) => response(ui::starts(path, query, RETRY_AFTER), true),
            ui::Served::Asset(asset) => {
                let mut sent = from_binary(asset);
                sent.headers_mut()
                    .insert(CONNECTION, HeaderValue::from_static("close"));
                sent
            }
            ui::Served::Nothing => {
                let problem = Problem::new(ErrorCode::NotFound, "No page has this path.");
                response(server::problem(&problem, &[]), true)
            }
        }
    }

    /// The answer to a request that the hub would answer: `503 busy`, with how far the start is
    /// where the request is `known` by its credential.
    fn starts(&self, known: bool) -> server::Answer {
        let says = match self.starting.step().filter(|_| known) {
            Some(step) => format!("Hive starts: {step}. Ask again in a moment."),
            None => "Hive starts. Ask again in a moment.".to_owned(),
        };
        let mut answer = server::problem(&Problem::new(ErrorCode::Busy, says), &[]);
        answer.headers.push(("Retry-After", RETRY_AFTER.to_owned()));
        answer
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{Ipv4Addr, TcpStream};
    use std::path::Path;
    use std::sync::{Mutex, PoisonError, mpsc};

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{API_FILE, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::id::{PersonId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::super::{Config, serve, start_read_by};
    use super::*;
    use crate::daemon::home::read_api_file;
    use crate::daemon::hook_key::Ask;
    use crate::daemon::kept;
    use crate::daemon::sources::pause;
    use crate::daemon::starting::{Begun, Step, word};

    /// The wait of each step of a request, and for what another thread does: far past what it
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// The time of the clock of a test.
    fn at() -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
    }

    /// Sends a request to `port` on a connection of its own, and gives the connection.
    fn sent(port: u16, line: &str, headers: &[(&str, &str)], body: &str) -> TcpStream {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the port listens");
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        let mut text = format!("{line} HTTP/1.1\r\n");
        for (name, value) in headers {
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        text.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        stream.write_all(text.as_bytes()).expect("the request goes");
        stream
    }

    /// The whole answer on a connection that the daemon closes after it.
    fn read(mut stream: TcpStream) -> String {
        let mut answer = String::new();
        stream
            .read_to_string(&mut answer)
            .expect("the answer comes");
        answer
    }

    /// What a request gets on `stream`, which the daemon may have closed meanwhile.
    fn asked_late(mut stream: TcpStream, host: &str) -> String {
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        let _ =
            stream.write_all(format!("GET /ui/runs HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        String::from_utf8_lossy(&answer).into_owned()
    }

    /// Waits until `done`.
    fn until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..WAIT.as_millis() / 20 {
            if done() {
                return;
            }
            pause(Duration::from_millis(20));
        }
        panic!("{what} did not come within {WAIT:?}");
    }

    /// A clock that stands still, and holds the first that reads it while the start reads the log,
    /// which is the start itself, until the test lets it go.
    struct Holds {
        home: PathBuf,
        goes_on: Mutex<Option<mpsc::Receiver<()>>>,
    }

    impl Clock for Holds {
        fn now(&self) -> Timestamp {
            let reads =
                word(&self.home).is_some_and(|word| matches!(word.step, Step::Reads { .. }));
            if reads {
                let held = self
                    .goes_on
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take();
                if let Some(goes_on) = held {
                    let _ = goes_on.recv_timeout(WAIT);
                }
            }
            at()
        }
    }

    /// A start that reads a large store answers meanwhile: the door judges each request as ever, a
    /// page says that Hive starts, and what the hub would answer is `503` with how far the start
    /// is. Such a daemon answered nothing for minutes, and a page stayed blank. A request that
    /// comes once the start is over is answered by the hub.
    #[test]
    fn a_start_that_takes_long_answers_that_it_starts() {
        let home = Home::new("front-start").expect("a home of the test");
        kept::keep_a_port_of_the_system(home.folder(), at()).expect("a port is kept");
        let (lets_go, goes_on) = mpsc::channel();
        let clock = Arc::new(Holds {
            home: home.folder().to_owned(),
            goes_on: Mutex::new(Some(goes_on)),
        });
        let folder = home.folder().to_owned();
        let starts = thread::spawn(move || {
            start_read_by(
                &Config {
                    home: folder,
                    until_stdin_ends: false,
                    detached: false,
                    dev: None,
                },
                clock,
                Arc::new(SeededEntropy::new(7)),
                Diagnostics::new().0,
                read_api_file,
            )
        });
        until("the api.json of the start", || {
            read_api_file(home.folder()).is_ok()
        });
        assert!(word(home.folder()).is_some(), "the start still says so");
        let file = read_api_file(home.folder()).expect("api.json reads");
        let host = format!("127.0.0.1:{}", file.port);
        let bearer = format!("Bearer {}", file.token.as_str());
        let nonce = "05".repeat(16);
        let proof = file.proof.prove(&Nonce::read(&nonce).expect("a nonce"));
        let known = [
            ("Host", host.as_str()),
            ("Authorization", bearer.as_str()),
            (NONCE, nonce.as_str()),
        ];
        for (line, body) in [
            ("GET /v1/installation", ""),
            ("GET /v1/runs?limit=10", ""),
            ("POST /hooks/claude-code", "{\"hook_event_name\":\"Stop\"}"),
            ("POST /daemon/stop", ""),
        ] {
            let said = read(sent(file.port, line, &known, body));
            let lower = said.to_ascii_lowercase();
            assert!(said.starts_with("HTTP/1.1 503 "), "{line}: {said}");
            assert!(
                lower.contains("retry-after: 2\r\n") && lower.contains("connection: close\r\n"),
                "{line}: {said}"
            );
            assert!(
                lower.contains(&format!("{}: {proof}\r\n", PROOF.to_ascii_lowercase())),
                "{line} is answered with the proof of its nonce: {said}"
            );
            assert!(
                said.contains("\"error\":\"busy\"")
                    && said.contains("Hive starts: it has read 0 of its "),
                "{line}: {said}"
            );
        }
        let page = read(sent(
            file.port,
            "GET /ui/runs?project=a&b",
            &[("Host", &host)],
            "",
        ));
        assert!(
            page.starts_with("HTTP/1.1 503 ")
                && page.contains("text/html")
                && page.contains("<h1>Hive starts</h1>")
                && page.contains("content=\"2;url=/ui/runs?project=a&amp;b\""),
            "it asks for its own address again: {page}"
        );
        // The one route that takes no credential.
        for given in [
            &known[..1],
            &[known[0], ("Authorization", "Bearer of-nobody")],
        ] {
            let said = read(sent(file.port, "POST /v1/open", given, "{}"));
            assert!(
                said.starts_with("HTTP/1.1 503 ")
                    && said.contains("Hive starts. Ask again")
                    && !said.contains("events"),
                "it is not told how many events the home holds: {said}"
            );
        }
        // Connected, and its request comes once no word says that the daemon starts.
        let late = TcpStream::connect((Ipv4Addr::LOCALHOST, file.port)).expect("the port listens");
        for (line, host, status) in [
            ("GET /v1/runs", host.as_str(), "401"),
            ("GET /v1/runs", "example.com", "403"),
            ("GET /", "example.com", "403"),
            ("POST /", host.as_str(), "405"),
        ] {
            let said = read(sent(file.port, line, &[("Host", host)], ""));
            assert!(
                said.starts_with(&format!("HTTP/1.1 {status} ")),
                "the door judges {line} at {host} as ever: {said}"
            );
        }
        lets_go.send(()).expect("the start waits");
        until("the end of the word", || word(home.folder()).is_none());
        let said = asked_late(late, &host);
        assert!(
            !said.contains(" 503 "),
            "no answer says that it starts once the word is gone: {said}"
        );
        let started = starts
            .join()
            .expect("the start ran")
            .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        assert_eq!(word(home.folder()), None, "the start is over");
        // It comes before the daemon serves, and waits for the hub.
        let waits = sent(
            file.port,
            "GET /v1/installation",
            &[known[0], known[1], ("Connection", "close")],
            "",
        );
        let served = thread::spawn(move || serve(started, core::future::pending()));
        let answer = read(waits);
        assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
        let stops = read(sent(file.port, "POST /daemon/stop", &known, ""));
        assert!(stops.starts_with("HTTP/1.1 2"), "{stops}");
        served
            .join()
            .expect("the serving ran")
            .expect("the daemon stops");
    }

    /// What a front of a test answers with, in `home`, and the word of the start.
    fn facing(home: &Path, port: u16) -> (Facing, Begun) {
        let token = Token::from_bytes([7; 32]);
        let person = PersonId::new(at(), [3; RANDOM_BYTES]);
        let begun = Starting::begin(home);
        let facing = Facing {
            home: home.to_owned(),
            file: ApiFile {
                api: MAJOR,
                port,
                token: token.clone(),
                proof: ProofKey::from_bytes([9; 32]),
            },
            door: Door::new(port, token, Actor::Person { person }, Vec::new()),
            keys: Arc::new(Keys::load(home).0),
            clock: Arc::new(SimulatedClock::new(at())),
            dev: None,
            starting: begun.starting(),
            diagnostics: Diagnostics::new().0,
            bounds: BOUNDS,
            sends: SENDS,
        };
        (facing, begun)
    }

    /// The front of a start that fails takes its `api.json` away, and that of a start that passed
    /// leaves it. A start that ends before the front opens writes none.
    #[test]
    fn a_front_leaves_its_api_json_only_where_the_start_passed() {
        let home = Home::new("front-file").expect("a home of the test");
        let file = home.folder().join(API_FILE);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let opened = |listener, after| {
            let (facing, begun) = facing(home.folder(), port);
            let front = Front::open(listener, facing, after).expect("the front opens");
            (front, begun)
        };
        let (front, _begun) = opened(listener, Duration::ZERO);
        until("the api.json of the front", || file.exists());
        let listener = front.over().expect("the listener comes back");
        assert!(file.exists(), "the start passed");
        assert_eq!(listener.local_addr().expect("its address").port(), port);
        let (front, _begun) = opened(listener, Duration::from_secs(3600));
        std::fs::remove_file(&file).expect("the file goes");
        let listener = front.over().expect("the listener comes back");
        assert!(!file.exists(), "a start of a moment opens no front");
        let (front, _begun) = opened(listener, Duration::ZERO);
        until("the api.json of the front", || file.exists());
        drop(front);
        assert!(!file.exists(), "the start failed");
    }

    /// The key of the hooks of the form `http` passes on the path of a hook alone, as it does once
    /// the daemon serves.
    #[test]
    fn the_key_of_the_hooks_passes_on_the_path_of_a_hook_alone() {
        let home = Home::new("front-key").expect("a home of the test");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let (facing, _begun) = facing(home.folder(), port);
        let key = facing
            .keys
            .give(Ask::Give, at(), port, || Some([4; 32]))
            .expect("the key is kept")
            .expect("a key");
        let front = Front::open(listener, facing, Duration::ZERO).expect("the front opens");
        let host = format!("127.0.0.1:{port}");
        let bearer = format!("Bearer {}", key.as_str());
        for (line, given, status) in [
            ("POST /hooks/claude-code", bearer.as_str(), "503"),
            ("POST /hooks/claude-code", "Bearer of-nobody", "401"),
            ("GET /hooks/claude-code", bearer.as_str(), "401"),
            ("GET /v1/runs", bearer.as_str(), "401"),
        ] {
            let headers = [("Host", host.as_str()), ("Authorization", given)];
            let said = read(sent(port, line, &headers, ""));
            assert!(
                said.starts_with(&format!("HTTP/1.1 {status} ")),
                "{line}: {said}"
            );
        }
        front.over().expect("the listener comes back");
    }

    /// A front whose end waits for `sends` and that gives a head no bound, a client that is connected
    /// to it, and the wait for its end, which begins once the front took that client.
    fn ends_beside_a_client(name: &str, sends: Duration) -> (Home, TcpStream, String, Ending) {
        let home = Home::new(name).expect("a home of the test");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let (mut facing, begun) = facing(home.folder(), port);
        facing.bounds.head = Duration::from_secs(3600);
        facing.sends = sends;
        let front = Front::open(listener, facing, Duration::ZERO).expect("the front opens");
        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the port listens");
        let host = format!("127.0.0.1:{port}");
        // The front takes connections in their order, so once it answers this one it has the first.
        let page = read(sent(port, "GET /", &[("Host", &host)], ""));
        assert!(page.starts_with("HTTP/1.1 503 "), "{page}");
        let (over, ended) = mpsc::channel();
        thread::spawn(move || {
            let listener = front.over();
            drop(begun);
            let _ = over.send(listener.is_ok());
        });
        (home, client, host, ended)
    }

    /// Says that a front ended, and whether it gave its listener back.
    type Ending = mpsc::Receiver<bool>;

    /// A client that connected before the front ended and sends its request after is answered: a hook
    /// of the form `http`, which has no spool, was closed with no answer.
    #[test]
    fn a_client_that_is_connected_as_the_front_ends_is_answered() {
        let (_home, client, host, ended) =
            ends_beside_a_client("front-sends", Duration::from_secs(3600));
        // The end is under way: a front that waits for no such client has closed it by then.
        pause(Duration::from_millis(100));
        let said = asked_late(client, &host);
        assert!(said.starts_with("HTTP/1.1 503 "), "{said}");
        assert_eq!(ended.recv_timeout(WAIT), Ok(true), "the front ends then");
    }

    /// A client that sends a part of its request, or nothing, holds the end of the front no longer
    /// than its bounds, and so the start: neither has a bound of its own here.
    #[test]
    fn a_request_that_does_not_come_holds_the_end_of_the_front_no_longer_than_its_bounds() {
        for part in ["", "GET /ui/runs HTTP/1.1\r\nHost: "] {
            let (_home, mut client, _, ended) = ends_beside_a_client("front-holds", SENDS);
            client.write_all(part.as_bytes()).expect("the part goes");
            assert_eq!(ended.recv_timeout(WAIT), Ok(true), "held by {part:?}");
        }
    }
}
