//! Work of a served resource beside the lock of the hub (`live.rs`, Beside the lock), and whose a
//! request for what only the person reads is (`inbox/sender.rs`, A conversation), over the socket.
//! The daemon serves no resource that does either, so a [`Stand`] of the tests answers the routes of
//! the findings in place of the server of phase 1.

use std::collections::VecDeque;
use std::process::{Child, Command as Program, Stdio};

use hive_api::contract::door::Asked;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Method, ROUTES};
use hive_api::contract::transcripts::VIEWERS_MOST;
use hive_api::server::Asking;
use hive_core::event::EventId;

use super::*;
use crate::daemon::harness::{Around, Role};
use crate::daemon::holder::{Untold, Whose};
use crate::daemon::hub::testing::{Hubbed, code, hub_with};
use crate::daemon::live::{Place, WORKS_MOST};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Aside, Command, Decided, Frames, Next, Reply, Serving};
use crate::daemon::sources::{Process, Seen, Shown, seen};
use crate::daemon::watch::{HARNESS_PROCESS, Processes};

/// The route that the stand answers.
const ROUTE: &str = "/v1/findings";

/// The replies of a stand that wait for their requests.
type Replies = Arc<Mutex<VecDeque<Reply>>>;

/// A served resource of a test: each request takes the next of its replies.
struct Stand {
    replies: Replies,
    /// Whether its route is the person's to read.
    the_persons: bool,
}

impl Serve for Stand {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Findings]
    }

    fn answer(&self, _asking: Asking<'_>, _serving: &Serving<'_>) -> Reply {
        let next = lock(&self.replies).pop_front();
        next.expect("the test gives a reply for each request")
    }

    fn the_persons(&self, route: &str) -> bool {
        self.the_persons && route == "findings.list"
    }
}

fn lock<T: ?Sized>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The answer `200` whose body is `name`.
fn named(name: &str) -> Beside {
    Beside::Whole(server::json(200, &name))
}

/// Work of a test that runs until the test lets it end, or ends itself, and answers with its name. It
/// gives up at no time of its own, so a slow machine finds it running as a fast one does.
struct Held {
    began: mpsc::Receiver<()>,
    ends: mpsc::Sender<()>,
}

fn held(name: &'static str) -> (Reply, Held) {
    let (begins, began) = mpsc::channel();
    let (ends, ended) = mpsc::channel::<()>();
    let work = move || {
        let _ = begins.send(());
        let _ = ended.recv();
        named(name)
    };
    (Reply::Aside(Aside::new(work)), Held { began, ends })
}

impl Held {
    /// Waits until it runs.
    fn runs(&self, what: &str) {
        self.began
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("{what} does not run within {WAIT:?}: {why}"));
    }

    /// Lets it end.
    fn ends(self) {
        drop(self.ends);
    }
}

/// The frames of a stream of a test: the first is `retry`, and then `then` at each call.
struct Told {
    retried: bool,
    then: Box<dyn FnMut() -> Next + Send>,
    /// Its watch, which moves where the test moves it.
    changed: watch::Sender<u64>,
    /// Told that the stream went, by its drop.
    _here: mpsc::Sender<()>,
}

impl Frames for Told {
    fn next(&mut self) -> Next {
        if !std::mem::replace(&mut self.retried, true) {
            return Next::Frame("retry: 2000\n\n".to_owned());
        }
        (self.then)()
    }

    fn watch(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }
}

/// The reply of a stream that does `then` after its `retry`, and what tells that the stream went.
fn stream(then: impl FnMut() -> Next + Send + 'static) -> (Reply, mpsc::Receiver<()>) {
    let (here, gone) = mpsc::channel();
    let frames = Told {
        retried: false,
        then: Box::new(then),
        changed: watch::Sender::new(0),
        _here: here,
    };
    let work = move || Beside::Stream(Box::new(frames));
    (Reply::Aside(Aside::new(work)), gone)
}

/// Waits until what tells `gone` was dropped, with nothing told before.
fn went(gone: &mpsc::Receiver<()>, what: &str) {
    assert_eq!(
        gone.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected),
        "{what}"
    );
}

/// A daemon of a test on its socket, whose findings a stand answers.
struct Daemon {
    port: u16,
    /// The headers of the host and the token.
    head: String,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    replies: Replies,
    file: ApiFile,
    stop: oneshot::Sender<()>,
    served: mpsc::Receiver<io::Result<()>>,
    _home: TestHome,
}

impl Daemon {
    fn start(bounds: Bounds, the_persons: bool) -> Self {
        let home = TestHome::new("aside").expect("a home of the test");
        let started = started(&home);
        let (port, hub, replies) = (started.port, Arc::clone(&started.hub), Replies::default());
        lock(&hub).serving_in_place_of_the_server(Box::new(Stand {
            replies: Arc::clone(&replies),
            the_persons,
        }));
        let (stop, served) = serving_within(started, bounds);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let token = file.token.as_str();
        Self {
            port,
            head: format!("Host: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n"),
            hub,
            replies,
            file,
            stop,
            served,
            _home: home,
        }
    }

    /// The text of the request `method path` with the headers `more`, after whose answer the
    /// connection closes.
    fn request(&self, method: &str, path: &str, more: &str, body: &str) -> String {
        format!(
            "{method} {path} HTTP/1.1\r\n{}{more}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
            self.head,
            body.len()
        )
    }

    /// The status and the body of the answer to `method path`.
    fn ask(&self, method: &str, path: &str, more: &str, body: &str) -> (u16, String) {
        let (status, body) = raw(self.port, &self.request(method, path, more, body));
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    /// The connection of a request that the stand answered with `reply`, whose answer may not have
    /// come yet.
    fn asks(&self, reply: Reply) -> TcpStream {
        let [stream] = self.asks_each(vec![reply]).try_into().expect("one request");
        stream
    }

    /// The connections of as many requests as there are `replies`, asked together: the stand took a
    /// reply for each of them, in no order that the test knows.
    fn asks_each(&self, replies: Vec<Reply>) -> Vec<TcpStream> {
        let often = replies.len();
        lock(&self.replies).extend(replies);
        let request = self.request("GET", ROUTE, "", "");
        let asks = |_| {
            let mut stream = connected(self.port);
            let written = stream.write_all(request.as_bytes());
            written.expect("the request is written");
            stream
        };
        let streams = (0..often).map(asks).collect();
        assert!(
            comes(|| lock(&self.replies).is_empty()),
            "a request does not reach the stand"
        );
        streams
    }

    /// The connection of a request whose work runs, and that work, which is held. Requests that are
    /// asked one behind the other may come to their work in another order, so a test that says which
    /// of them run asks for each of these once the one before it runs.
    fn runs(&self, name: &'static str) -> (TcpStream, Held) {
        let (reply, work) = held(name);
        let asking = self.asks(reply);
        work.runs(name);
        (asking, work)
    }

    /// The connection of a request that the stand answered with `reply`, and the status of its
    /// answer once its head came.
    fn opens(&self, reply: Reply) -> (TcpStream, u16) {
        lock(&self.replies).push_back(reply);
        let request = self.request("GET", ROUTE, "", "");
        let (stream, head) = head_answer(self.port, request.as_bytes());
        (stream, status_in(&head))
    }

    /// The places of the streams of served resources that are free now, taken.
    fn viewers(&self) -> Vec<Place> {
        let room = lock(&self.hub).room();
        (0..VIEWERS_MOST).filter_map(|_| room.place()).collect()
    }

    fn stops(self) {
        stop_serving(self.stop, &self.served);
    }
}

/// The status and the body of the answer that comes on `stream`.
fn answered(stream: &TcpStream) -> (u16, String) {
    let whole = rest_of(stream).expect("the answer comes");
    let answer = read_answer(&whole).unwrap_or_else(|| {
        let whole = String::from_utf8_lossy(&whole).into_owned();
        panic!("the answer does not read: {whole}")
    });
    let body = String::from_utf8_lossy(&answer.body).into_owned();
    (answer.status, body)
}

/// While as much work runs as may run at once, a hook, a command and a read are answered: the work
/// holds neither the lock of the hub nor the thread of the writer.
#[test]
fn a_hook_a_command_and_a_read_are_answered_while_the_work_runs() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let works = ["one", "two"].map(|name| (name, daemon.runs(name)));
    let json = "Content-Type: application/json\r\n";
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", json, &session_start("beside"));
    assert_eq!(status, 200, "a hook: {body}");
    let id = "019af463-8f9b-7000-8203-040506070801";
    let text = format!(
        r#"{{"id":"{id}","at":"2026-12-06T09:00:00.000Z","node":"019af463-8f9b-7000-8203-040506070900","source":"hook","run":null,"agent":null,"session":null,"turn":null,"actor":null,"kind":"later.mark","version":1,"data":{{}}}}"#
    );
    let event: EventId = serde_json::from_value(serde_json::json!(id)).expect("an id");
    let command = Command::new(
        move |writing| match writing.writer().append(vec![text])?.first() {
            Some(Appended::New(at)) => Ok(Decided::Recorded { event, at: *at }),
            other => Err(StoreError::new(format!("the text was not new: {other:?}"))),
        },
        server::refuse(ErrorCode::Internal),
    );
    lock(&daemon.replies).push_back(Reply::Command(command));
    let sent = "Hive-Command: 019af463-8f9b-7001-8203-040506070809\r\n";
    let (status, body) = daemon.ask("GET", ROUTE, sent, "");
    assert_eq!(status, 202, "a command: {body}");
    let (status, body) = daemon.ask("GET", "/v1/events", "", "");
    assert_eq!(status, 200, "a read: {body}");
    assert!(body.contains(id), "it holds what the command wrote: {body}");
    for (name, (asking, work)) in works {
        work.ends();
        assert_eq!(answered(&asking), (200, format!("\"{name}\"")));
    }
    daemon.stops();
}

/// Two pieces of work run at once and a third waits until one of them ended. Work that panics is
/// answered `500 internal` and makes way for the next.
#[test]
fn a_third_piece_of_work_waits_and_one_that_panics_makes_way() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    for _ in 0..2 {
        let reply = Reply::Aside(Aside::new(|| panic!("work of the test")));
        let (status, body) = answered(&daemon.asks(reply));
        assert_eq!(status, 500, "{body}");
        assert!(body.contains("internal"), "{body}");
    }
    let [one, two] = ["one", "two"].map(|name| daemon.runs(name));
    let (reply, work) = held("three");
    let three = (daemon.asks(reply), work);
    // A read that comes after the third was served passes through the same threads.
    assert_eq!(daemon.ask("GET", "/v1/installation", "", "").0, 200);
    assert_eq!(
        three.1.began.try_recv(),
        Err(mpsc::TryRecvError::Empty),
        "a third piece of work runs beside two others"
    );
    two.1.ends();
    three.1.runs("the third once the second ended");
    assert_eq!(answered(&two.0), (200, "\"two\"".to_owned()));
    for (asking, work, name) in [(one.0, one.1, "one"), (three.0, three.1, "three")] {
        work.ends();
        assert_eq!(answered(&asking), (200, format!("\"{name}\"")));
    }
    daemon.stops();
}

/// Whether an answer, or the end, came on `stream`: looked at without a wait.
fn came(stream: &TcpStream) -> bool {
    stream.set_nonblocking(true).expect("no wait");
    let look = stream.peek(&mut [0]);
    stream.set_nonblocking(false).expect("a wait again");
    !matches!(look, Err(why) if why.kind() == io::ErrorKind::WouldBlock)
}

/// Work that does not end leaves the hooks their connections. Beside two such works a client asks for
/// as many more as the daemon serves connections: every request but those that may wait is told that
/// the daemon is busy, none of them runs, and a hook beside them is answered.
///
/// Which of them wait is not said by the order in which they were asked. On a slow machine one that
/// waited its time is told so before the last is asked, and another waits in its place, so the test
/// counts over all of them and holds no moment.
#[test]
fn work_that_does_not_end_leaves_the_hooks_their_connections() {
    const TOGETHER: usize = 32;
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let held = ["one", "two"].map(|name| daemon.runs(name));
    let mut waiting = Vec::new();
    while waiting.len() < CONNECTIONS_MOST - held.len() {
        let now = TOGETHER.min(CONNECTIONS_MOST - held.len() - waiting.len());
        let late = || Reply::Aside(Aside::new(|| named("late")));
        waiting.extend(daemon.asks_each((0..now).map(|_| late()).collect()));
    }
    let past = CONNECTIONS_MOST - WORKS_MOST;
    let mut told = Vec::new();
    let all = comes(|| {
        let (answers, waits): (Vec<_>, Vec<_>) = waiting.drain(..).partition(came);
        told.extend(answers.iter().map(answered));
        waiting = waits;
        told.len() >= past
    });
    assert!(
        all,
        "{} are told, and not the {past} past those that may wait",
        told.len()
    );
    for (status, body) in &told {
        assert_eq!(*status, 503, "none runs beside the two: {body}");
        assert!(body.contains("no more work of this kind now"), "{body}");
    }
    let json = "Content-Type: application/json\r\n";
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", json, &session_start("beside"));
    assert_eq!(status, 200, "a hook: {body}");
    // Those that waited have their time once the two end, but for one that waited too long before.
    drop(held);
    for waits in &waiting {
        let (status, body) = answered(waits);
        assert!(status == 503 || body == "\"late\"", "{status}: {body}");
    }
    daemon.stops();
}

/// Moves the clock on by a second at a time until `there` holds. One move of the whole time would come
/// too early where what waits, on a busy machine, has not begun to wait yet.
async fn moves_until(mut there: impl FnMut() -> bool) {
    for _ in 0..600 {
        if there() {
            return;
        }
        tokio::time::advance(Duration::from_secs(1)).await;
        let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
    }
    panic!("nothing came in ten minutes of the clock");
}

/// Over the socket's own function, on a clock that the test moves: a request whose work waits its
/// time for two that do not end is `503 busy`, and what does not come back is said by the id of its
/// route and never by its path.
#[test]
fn a_request_behind_work_that_does_not_end_is_told_and_the_daemon_says_the_work() {
    let (diagnostics, queue) = Diagnostics::new();
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.diagnostics = diagnostics;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    let replies = Replies::default();
    hubbed.hub.serving_in_place_of_the_server(Box::new(Stand {
        replies: Arc::clone(&replies),
        the_persons: false,
    }));
    let (token, hub) = (hubbed.token.clone(), Arc::new(Mutex::new(hubbed.hub)));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("a runtime of the test");
    runtime.block_on(async {
        let asks = |reply: Reply| {
            lock(&replies).push_back(reply);
            let request = axum::http::Request::builder()
                .method("GET")
                .uri(ROUTE)
                .header("Host", format!("127.0.0.1:{PORT}"))
                .header("Authorization", &token)
                .body(Body::empty())
                .expect("a request");
            let hub = Arc::clone(&hub);
            tokio::spawn(async move {
                let proof = ProofKey::from_bytes([3; 32]);
                answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await
            })
        };
        let mut works = Vec::new();
        for name in ["one", "two"] {
            let (reply, work) = held(name);
            let asking = asks(reply);
            // The clock stands still as long as a call runs on a thread that may block.
            while work.began.try_recv().is_err() {
                let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
            }
            works.push((asking, work));
        }
        let waits = asks(Reply::Aside(Aside::new(|| panic!("work of the test"))));
        while !lock(&replies).is_empty() {
            let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
        }
        for _ in 0..8 {
            let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
        }
        assert!(!waits.is_finished(), "it waits for its time");
        moves_until(|| waits.is_finished()).await;
        let busy = waits.await.expect("the request behind them");
        assert_eq!(busy.status().as_u16(), 503);
        let mut said = String::new();
        moves_until(|| {
            said.push_str(&queue.taken());
            said.matches("findings.list has not come back").count() == 2
        })
        .await;
        assert!(!said.contains(ROUTE), "no path is said: {said}");
        for (asking, work) in works {
            work.ends();
            let read = asking.await.expect("the work ends");
            assert_eq!(
                read.status().as_u16(),
                200,
                "work that began is not cut off"
            );
        }
    });
}

/// A client that goes while its work waits takes it out of the queue, and it never runs. One that
/// goes while it runs leaves its place among the two once it ended, and one that goes while its
/// stream is open leaves its place among the viewers.
#[test]
fn a_client_that_goes_leaves_its_place() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let [one, two] = ["one", "two"].map(|name| daemon.runs(name));
    let (reply, waits) = held("waits");
    drop(daemon.asks(reply));
    went(&waits.began, "work whose client went as it waited runs");
    drop(one.0);
    one.1.ends();
    let (reply, next) = held("next");
    let asking = daemon.asks(reply);
    next.runs("the next, once the work of a client that went ended");
    next.ends();
    assert_eq!(answered(&asking), (200, "\"next\"".to_owned()));
    two.1.ends();
    assert_eq!(answered(&two.0), (200, "\"two\"".to_owned()));

    let (reply, gone) = stream(|| Next::Wait);
    let (viewer, status) = daemon.opens(reply);
    assert_eq!(status, 200);
    assert_eq!(daemon.viewers().len(), VIEWERS_MOST - 1);
    drop(viewer);
    went(&gone, "the stream of a client that went stands");
    assert!(
        comes(|| daemon.viewers().len() == VIEWERS_MOST),
        "its place does not come back"
    );
    daemon.stops();
}

/// The call for a frame that waits for its time leaves the queue with the client of its stream, and
/// never runs.
#[test]
fn a_waiting_call_of_a_stream_goes_with_its_client() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let (began, begins) = mpsc::channel();
    let (here, gone) = mpsc::channel();
    let moves = watch::Sender::new(0);
    let frames = Told {
        retried: false,
        then: Box::new(move || {
            let _ = began.send(());
            Next::Wait
        }),
        changed: moves.clone(),
        _here: here,
    };
    let work = move || Beside::Stream(Box::new(frames));
    let (viewer, status) = daemon.opens(Reply::Aside(Aside::new(work)));
    assert_eq!(status, 200);
    begins.recv_timeout(WAIT).expect("the first call runs");
    let works = ["one", "two"].map(|name| daemon.runs(name));
    // The stream asks again as its watch moves, and the call waits, since two others run.
    moves.send_replace(1);
    assert_eq!(daemon.ask("GET", "/v1/installation", "", "").0, 200);
    drop(viewer);
    went(
        &gone,
        "the frames wait in the queue after their client went",
    );
    for (asking, work) in works {
        work.ends();
        assert_eq!(answered(&asking).0, 200);
    }
    assert!(begins.try_recv().is_err(), "a call after the client went");
    daemon.stops();
}

/// A connection that its client keeps takes its next request after a whole answer of work.
#[test]
fn a_kept_connection_goes_on_after_the_answer_of_work() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    lock(&daemon.replies).push_back(Reply::Aside(Aside::new(|| named("whole"))));
    let kept = format!("GET {ROUTE} HTTP/1.1\r\n{}\r\n", daemon.head);
    let (mut stream, head) = head_answer(daemon.port, kept.as_bytes());
    assert_eq!(status_in(&head), 200);
    let mut body = [0; "\"whole\"".len()];
    stream
        .read_exact(&mut body)
        .expect("the body of the answer");
    assert_eq!(&body, b"\"whole\"");
    stream
        .write_all(daemon.request("GET", "/v1/installation", "", "").as_bytes())
        .expect("the next request is written");
    assert_eq!(
        answered(&stream).0,
        200,
        "the next request on the connection"
    );
    daemon.stops();
}

/// The streams of served resources have places of their own beside those of the events: with all of
/// them held one more is `503 busy`, and a stream of events is served, and the other way round.
#[test]
fn the_viewers_and_the_streams_of_events_take_no_place_of_each_other() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let mut viewers: Vec<TcpStream> = (0..VIEWERS_MOST)
        .map(|n| {
            let (viewer, status) = daemon.opens(stream(|| Next::Wait).0);
            assert_eq!(status, 200, "the viewer {n}");
            viewer
        })
        .collect();
    assert_eq!(free(&daemon.hub), STREAMS_MOST, "the places of the events");
    let (reply, gone) = stream(|| Next::Wait);
    let (busy, status) = daemon.opens(reply);
    assert_eq!(status, 503, "a viewer past the places");
    let words = rest_of(&busy).expect("the answer ends");
    let words = String::from_utf8_lossy(&words);
    assert!(words.contains("busy"), "{words}");
    went(&gone, "the frames of a viewer that was busy stand");
    let live = daemon.request("GET", "/v1/events/live", "", "");
    let (events, head) = head_answer(daemon.port, live.as_bytes());
    assert_eq!(
        status_in(&head),
        200,
        "a stream of events beside 16 viewers"
    );
    drop(events);
    drop(viewers.pop());
    assert!(comes(|| daemon.viewers().len() == 1));
    assert!(comes(|| free(&daemon.hub) == STREAMS_MOST));
    let events: Vec<Place> = {
        let hub = lock(&daemon.hub);
        (0..STREAMS_MOST).filter_map(|_| hub.place()).collect()
    };
    assert_eq!(events.len(), STREAMS_MOST);
    let (viewer, status) = daemon.opens(stream(|| Next::Wait).0);
    assert_eq!(status, 200, "a viewer beside 16 streams of events");
    drop((viewer, viewers, events));
    daemon.stops();
}

/// The stop ends a stream whose call for a frame runs with a clean end, and waits for neither that
/// call nor its grace. Work of an answer that runs holds the stop no longer than the grace.
#[test]
fn the_stop_waits_for_no_call_past_its_grace() {
    let daemon = Daemon::start(
        Bounds {
            grace: NEVER,
            ..Bounds::DAEMON
        },
        false,
    );
    let (began, begins) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let (reply, _gone) = stream(move || {
        let _ = began.send(());
        let _ = released.recv();
        Next::Wait
    });
    let (viewer, status) = daemon.opens(reply);
    assert_eq!(status, 200);
    begins
        .recv_timeout(WAIT)
        .expect("the call for a frame runs");
    daemon.stops();
    let rest = rest_of(&viewer).expect("the stream ends");
    let rest = String::from_utf8_lossy(&rest);
    assert!(rest.contains("retry: 2000"), "{rest}");
    assert!(rest.ends_with("0\r\n\r\n"), "a clean end: {rest}");
    drop(release);

    let daemon = Daemon::start(
        Bounds {
            grace: SHORT,
            ..Bounds::DAEMON
        },
        false,
    );
    let (reply, work) = held("held");
    let asking = daemon.asks(reply);
    work.runs("the work");
    daemon.stops();
    let rest = rest_of(&asking).expect("the connection closes");
    assert!(
        rest.is_empty(),
        "work that outlasts the grace is unanswered"
    );
    work.ends();
}

/// A client that takes nothing of a stream of a served resource is cut off as one of the events is,
/// once a write waited its bound, and leaves its place.
#[test]
fn a_viewer_that_takes_nothing_is_cut_off() {
    let daemon = Daemon::start(
        Bounds {
            write: SHORT,
            ..Bounds::DAEMON
        },
        false,
    );
    let part = format!("data: {}\n\n", "x".repeat(64 * 1024));
    let (reply, gone) = stream(move || Next::Frame(part.clone()));
    let (viewer, status) = daemon.opens(reply);
    assert_eq!(status, 200);
    went(&gone, "the stream of a client that takes nothing goes on");
    assert!(comes(|| daemon.viewers().len() == VIEWERS_MOST));
    drop(viewer);
    daemon.stops();
}

/// The processes of a test: this one as the system names it, and any other as one that runs. Each
/// runs the program of a harness, and shows the daemon its environment as the test says.
struct Mine(Shown);

impl Processes for Mine {
    fn process(&self, id: u32) -> Seen {
        if id == std::process::id() {
            seen(id)
        } else {
            Seen::Runs(Process { id, made: 1 })
        }
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        self.0
    }
}

/// Each answer of work beside the lock carries the proof of the nonce of its request: an answer
/// whole, a stream, one past the places, work that panicked, and the refusal of a session's process.
#[test]
fn each_answer_of_the_work_carries_its_proof() {
    let daemon = Daemon::start(Bounds::DAEMON, true);
    let nonce = Nonce::from_bytes([9; 16]);
    let proof = daemon.file.proof.prove(&nonce);
    let request = daemon.request("GET", ROUTE, &format!("{NONCE}: {}\r\n", nonce.text()), "");
    let ask = |status: u16, reply: Option<Reply>| {
        lock(&daemon.replies).extend(reply);
        let (stream, head) = head_answer(daemon.port, request.as_bytes());
        let head_text = String::from_utf8_lossy(&head).into_owned();
        assert_eq!(status_in(&head), status, "{head_text}");
        assert_eq!(proofs_in(&head), vec![proof.clone()], "{head_text}");
        assert!(
            lock(&daemon.replies).is_empty(),
            "the request took its reply"
        );
        stream
    };
    ask(200, Some(Reply::Aside(Aside::new(|| named("whole")))));
    ask(500, Some(Reply::Aside(Aside::new(|| panic!("the test")))));
    let viewer = ask(200, Some(stream(|| Next::Wait).0));
    let places = daemon.viewers();
    ask(503, Some(stream(|| Next::Wait).0));
    drop((viewer, places));
    lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
    let named = format!(
        "{HARNESS_PROCESS}: {}\r\nContent-Type: application/json\r\n",
        std::process::id()
    );
    let start = session_start("mine");
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", &named, &start);
    assert_eq!(status, 200, "{body}");
    ask(403, None);
    daemon.stops();
}

/// A hub whose findings are the person's to read, with the setting steer as `steer`, where the hooks
/// of a session name the process `process`, which shows its environment as `shown` says, and the
/// session.
fn of_a_session(steer: bool, process: u32, shown: Shown) -> (Hubbed, Replies, SessionId) {
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.door.steer = steer;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    let replies = Replies::default();
    hubbed.hub.serving_in_place_of_the_server(Box::new(Stand {
        replies: Arc::clone(&replies),
        the_persons: true,
    }));
    hubbed.hub.watch_with(Arc::new(Mine(shown)));
    let (token, named) = (hubbed.token.clone(), process.to_string());
    let named = [(HARNESS_PROCESS, named.as_str())];
    let start = session_start("asks");
    let started = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &named,
        start.as_bytes(),
    );
    assert_eq!(started.status, 200);
    let (session, _) = hubbed.hub.watched().harnesses()[0];
    (hubbed, replies, session)
}

/// The request that reads `path` with `headers`.
fn read<'a>(path: &'a str, headers: &'a [(&'a str, &'a str)]) -> Asked<'a> {
    Asked {
        method: "GET",
        path,
        headers,
    }
}

/// Whose a read of what the person alone reads is, for everything that the system may say, with the
/// setting steer and without it: it is refused to a session, and to a sender that shows no
/// environment while a session with more rights than the daemon runs, to one that ended or does not say
/// what started it, and to nobody else. The
/// credential of a page is asked about never, and so is every other read.
#[test]
fn a_conversation_is_refused_to_a_session_whatever_the_setting_says() {
    let whys = [Untold::Gone, Untold::Refused, Untold::Unanswered];
    let host = format!("127.0.0.1:{PORT}");
    for (steer, shown) in [
        (false, Shown::Open),
        (false, Shown::Closed),
        (true, Shown::Open),
        (true, Shown::Closed),
    ] {
        let (hubbed, _, session) = of_a_session(steer, 41, shown);
        let hub = &hubbed.hub;
        let case = format!("steer {steer}, {shown:?}");
        let of_the_token = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
        let of_the_page = [("Host", host.as_str()), ("Authorization", &hubbed.page)];
        let token = read(ROUTE, &of_the_token);
        let harnesses = hub
            .asks_whose(&token, b"")
            .expect("the token is asked about");
        assert_eq!(harnesses[0].0, session, "{case}");
        assert!(
            hub.asks_whose(&read(ROUTE, &of_the_page), b"").is_none(),
            "a page is the person's, {case}"
        );
        // The routes of a conversation and that of the titles of sessions are left out: the tests of the
        // resources that read them hold them.
        let left_out = |id: &str| id.starts_with("transcripts.") || id == "titles.list";
        let others = ROUTES
            .iter()
            .filter(|route| route.method == Method::Get && !left_out(route.id));
        for route in others {
            let path = route.example_path();
            let asks = hub.asks_whose(&read(&path, &of_the_token), b"").is_some();
            assert_eq!(asks, route.id == "findings.list", "{}, {case}", route.id);
        }
        let refused = |whose| {
            let answer = hub.not_the_persons(&token, whose)?;
            assert_eq!(answer.status, 403, "{whose:?}, {case}");
            assert_eq!(code(&answer), Some(ErrorCode::OriginRefused));
            Some(String::from_utf8_lossy(&answer.body).into_owned())
        };
        let words = refused(Whose::Session(session, 41)).expect("a session is refused");
        let session = session.to_string();
        for says in [
            "the process 41",
            session.as_str(),
            "If you typed the command in the shell of that session yourself",
            "a terminal that no session started",
            "the web UI",
        ] {
            assert!(words.contains(says), "{says:?}, {case}: {words}");
        }
        assert_eq!(refused(Whose::NoSession), None, "{case}");
        for (why, says) in [
            (
                Untold::Ended,
                "ended before the system said what started it",
            ),
            (Untold::Bare, "with the command hive in a terminal"),
        ] {
            let words = refused(Whose::Untold(why)).expect("it is refused");
            assert!(words.contains(says), "{why:?}, {case}: {words}");
        }
        for why in whys {
            assert_eq!(refused(Whose::Untold(why)), None, "{why:?}, {case}");
            for around in [Around::Silent, Around::Names(7), Around::Unread] {
                let words = refused(Whose::Unplaced(why, around));
                let may_be = around == Around::Unread && shown == Shown::Closed;
                assert_eq!(words.is_some(), may_be, "{why:?}, {around:?}, {case}");
                if let Some(words) = words {
                    for says in ["the process 41 with more rights", "by itself in a terminal"] {
                        assert!(words.contains(says), "{says:?}, {case}: {words}");
                    }
                }
            }
        }
    }
}

/// The requests that the socket asks about are those for what only the person does or reads, told by
/// their route alone: the way to a page and what a resource names as the person's to read whatever the
/// setting steer says, and an answer, a confirmation and the commands on a session where they do something.
#[test]
fn the_door_tells_by_the_route_what_only_the_person_does() {
    let host = format!("127.0.0.1:{PORT}");
    let always = ["codes.make", "findings.list", "open.redeem"];
    let steered = [
        "agents.rotate",
        "inbox.answer",
        "inbox.defer",
        "inbox.rules.confirm",
        "sessions.continue",
        "sessions.interrupt",
        "sessions.launch",
        "sessions.prompt",
        "sessions.stop",
    ];
    // A name of these lists that the contract does not have yet counts for nothing, so a row may stand here
    // before its command does.
    let in_the_contract = |id: &&str| ROUTES.iter().any(|route| route.id == *id);
    for steer in [false, true] {
        let (hubbed, ..) = of_a_session(steer, 41, Shown::Open);
        let headers = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
        // The use of a code carries no credential.
        let sent = |id: &str| &headers[..if id == "open.redeem" { 1 } else { 2 }];
        // The tests of the resources that give a conversation hold their routes.
        let left_out = |id: &str| id.starts_with("transcripts.") || id == "titles.list";
        let mut asked_about: Vec<_> = (ROUTES.iter())
            .filter(|route| !left_out(route.id))
            .filter(|route| {
                let path = route.example_path();
                let asked = Asked {
                    method: route.method.name(),
                    path: &path,
                    headers: sent(route.id),
                };
                let passed = admit(hubbed.hub.door(), &asked);
                passed.is_ok_and(|passed| hubbed.hub.for_the_person(&passed.reach()))
            })
            .map(|route| route.id)
            .collect();
        asked_about.sort_unstable();
        let steered = steered.iter().filter(|_| steer);
        let held = always.iter().chain(steered).copied();
        let mut held: Vec<_> = held.filter(in_the_contract).collect();
        held.sort_unstable();
        assert_eq!(asked_about, held, "steer {steer}");
    }
    // The commands that the door asks nobody about. One that joins the contract stands here or in the list above,
    // by a decision and not by its silence, or this test is red: `Hub::persons` lets one that it does not name
    // through as the person's. The two on the order of the accounts, the one that sets a budget and those that
    // confirm are the person's, and a request that has a daemon serve one of them moves it to the list above. The
    // commands of the vault say what `hive secrets` did already, and a use of a secret is judged by its grant. The
    // commands of the tasks that Hive keeps and that of a message are an agent's as well as the person's. No
    // daemon serves them yet, so each is `501 not_built`, that of a message refused while steer is off, and all
    // are done in nobody's name. The request that has a daemon serve them has their routes ask who sent each
    // (`Serve::asks_sender`), and says so here.
    let not_asked_about = [
        "account-order.set",
        "account-order.skip",
        "budgets.set",
        "kept-tasks.change",
        "kept-tasks.create",
        "kept-tasks.tick",
        "kept-tasks.untick",
        "messages.send",
        "project-moves.confirm",
        "secrets.remove",
        "secrets.rotated",
        "secrets.scope",
        "secrets.store",
        "secrets.use",
        // The person's as well.
        "templates.confirm",
    ];
    let mut posts: Vec<_> = (ROUTES.iter())
        .filter(|route| route.method != Method::Get)
        .map(|route| route.id)
        .collect();
    posts.sort_unstable();
    let mut named: Vec<_> = (not_asked_about.iter())
        .chain(&steered)
        .chain(&["codes.make", "open.redeem"])
        .copied()
        .filter(in_the_contract)
        .collect();
    named.sort_unstable();
    assert_eq!(posts, named);
    // Each command of a session is the person's. A message needs steer too, and an agent sends it.
    let of_a_session = (hive_api::contract::launch::COMMANDS.iter())
        .filter(|id| **id != hive_api::contract::launch::MESSAGE);
    for id in of_a_session {
        assert!(steered.contains(id), "{id} is the person's");
    }
}

/// The program of the tests of `holder.rs` that connects to the port `port` of the loopback address,
/// a child of this process, and holds the connection until it is closed.
fn child_that_connects(port: u16) -> Child {
    Program::new(std::env::current_exe().expect("the test knows its program"))
        .args(["daemon::holder::tests::system::helper", "--exact"])
        .args(["--ignored", "--nocapture", "--quiet"])
        .env("HIVE_HOLDER_HELPER", format!("connects:{port}"))
        // The tests may run below a harness themselves.
        .env_remove("CLAUDE_PID")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the helper does not start: {why}"))
}

/// A read of what the person alone reads that comes over a connection of a session's harness, or of a
/// process below it, is refused before the resource is asked, with the setting steer and without it.
/// The page, a connection that the system does not name, and a process outside the session are
/// answered.
#[test]
fn a_process_of_a_session_reads_no_conversation_over_its_connection() {
    let mine = std::process::id();
    // The hubs are made ahead of the runtime, as the hub blocks where it writes.
    let cases = [(false, mine), (true, mine), (false, 41), (true, 41)].map(|(steer, process)| {
        let (hubbed, replies, session) = of_a_session(steer, process, Shown::Open);
        let case = format!("steer {steer}, a session of the process {process}");
        (case, hubbed, replies, session, process == mine)
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let mut child = None;
    runtime.block_on(async {
        let mut listening = Listening {
            listener: Some(
                tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                    .await
                    .expect("a port that the system gives"),
            ),
            next: None,
            bounds: Bounds::DAEMON,
            connections: Arc::default(),
        };
        let address = listening.local_addr().expect("the address of the listener");
        let ((own, _), client) =
            tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
        let client = client.expect("a connection of the test");
        child = Some(child_that_connects(address.port()));
        let (below, _) = listening.accept().await;
        for (case, hubbed, replies, session, of_mine) in cases {
            let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
            let hub = Arc::new(Mutex::new(hubbed.hub));
            for (bearer, taken, from) in [
                (&token, Some(&own), "the harness"),
                (&token, Some(&below), "a process below it"),
                (&token, None, "one that the system does not name"),
                (&page, Some(&own), "the page"),
            ] {
                let mut request = axum::http::Request::builder()
                    .method("GET")
                    .uri(ROUTE)
                    .header("Host", format!("127.0.0.1:{PORT}"))
                    .header("Authorization", bearer)
                    .body(Body::empty())
                    .expect("a request");
                if let Some(taken) = taken {
                    let ends = ConnectInfo(taken.pace.clone());
                    request.extensions_mut().insert(ends);
                }
                lock(&replies).push_back(Reply::Aside(Aside::new(|| named("read"))));
                let proof = ProofKey::from_bytes([3; 32]);
                let served = answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                let status = served.status().as_u16();
                let words = axum::body::to_bytes(served.into_body(), usize::MAX)
                    .await
                    .expect("the body of the answer");
                let words = String::from_utf8_lossy(&words).into_owned();
                let refused = of_mine && taken.is_some() && bearer == &token;
                assert_eq!(
                    status,
                    if refused { 403 } else { 200 },
                    "{from}, {case}: {words}"
                );
                assert_eq!(
                    lock(&replies).drain(..).count(),
                    usize::from(refused),
                    "a refused read reaches no resource: {from}, {case}"
                );
                if refused {
                    let named = format!("the process {mine}, which runs the session {session}");
                    assert!(words.contains(&named), "{from}, {case}: {words}");
                }
            }
        }
        drop((client, own, below));
    });
    let mut child = child.expect("the child started");
    let ended = comes(|| !matches!(child.try_wait(), Ok(None)));
    if !ended {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(ended, "the child ends once its connection closed");
}
