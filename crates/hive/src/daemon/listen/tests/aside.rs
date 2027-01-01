//! Work of a served resource beside the lock of the hub (`live.rs`, Beside the lock), the work before a
//! command (`served.rs`, Work before a command), and whose a
//! request for what only the person reads is (`inbox/sender.rs`, A conversation), over the socket.
//! The daemon serves no resource that does either, so a [`Stand`] of the tests answers the routes of
//! the findings in place of the server of phase 1.

use std::collections::VecDeque;
use std::process::{Child, Command as Program, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize};

use hive_api::contract::door::{Asked, PAGES_MOST};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Method, ROUTES, Route};
use hive_api::contract::transcripts::VIEWERS_MOST;
use hive_api::server::Asking;
use hive_api::server::read::Keep;
use hive_core::event::EventId;
use hive_store::projections::tasks::Narrowed;

use super::reads::TO_COME;
use super::*;
use crate::daemon::harness::{Around, Role};
use crate::daemon::holder::{self, Below, Untold, Whose};
use crate::daemon::hub::TOLD_TO_A_SESSION;
use crate::daemon::hub::testing::{Hubbed, Orders, code, hub_with};
use crate::daemon::inbox::sender::{Learns, Unsure};
use crate::daemon::live::{Place, WORK_WAITS, WORKS_MOST};
use crate::daemon::parts::Serve;
use crate::daemon::paths;
use crate::daemon::served::{
    Aside, Command, Decided, Frames, Job, Judges, Next, Reply, Serving, Working,
};
use crate::daemon::sources::{Process, Seen, Shown, seen};
use crate::daemon::watch::{HARNESS_PROCESS, OfTheSystem, Processes, Watched};
use crate::transcript::serve::TranscriptServe;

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

/// The route of a command that [`Tells`] answers, one that the door asks nobody about.
const COMMAND: &str = "/v1/kept-tasks/019af463-8f9b-7001-8203-040506070809/change";

/// Served resources of a test that ask who sent a request, a read or a command, and answer with what they
/// are told.
#[derive(Default)]
struct Tells {
    /// Whether its read is the person's as well.
    the_persons: bool,
    /// Whether it reads a page of the sessions first, whose rows are read between two calls.
    reads_rows: bool,
    /// How often it was called.
    called: Arc<AtomicUsize>,
}

impl Serve for Tells {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Findings, Resource::KeptTasks]
    }

    fn answer(&self, _asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        self.called.fetch_add(1, Ordering::SeqCst);
        if self.reads_rows {
            let _ = serving.state.views.sessions(&Keep::default(), None, 1);
        }
        Reply::Whole(server::json(200, &format!("{:?}", serving.sender)))
    }

    fn the_persons(&self, route: &str) -> bool {
        self.the_persons && route == "findings.list"
    }

    fn asks_sender(&self, route: &str) -> bool {
        ["findings.list", "kept-tasks.change"].contains(&route)
    }
}

/// What a request that `sender` sent is answered by it.
fn told(sender: &Sender) -> String {
    serde_json::to_string(&format!("{sender:?}")).expect("a text is written")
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
    home: TestHome,
}

impl Daemon {
    fn start(bounds: Bounds, the_persons: bool) -> Self {
        let replies = Replies::default();
        let stand = Stand {
            replies: Arc::clone(&replies),
            the_persons,
        };
        Self::start_with(bounds, Box::new(stand), replies)
    }

    /// A daemon whose findings `serve` answers.
    fn start_with(bounds: Bounds, serve: Box<dyn Serve>, replies: Replies) -> Self {
        let home = TestHome::new("aside").expect("a home of the test");
        Self::start_in(home, bounds, serve, replies)
    }

    /// Such a daemon in `home`.
    fn start_in(home: TestHome, bounds: Bounds, serve: Box<dyn Serve>, replies: Replies) -> Self {
        let started = started(&home);
        let (port, hub) = (started.port, Arc::clone(&started.hub));
        lock(&hub).serving_in_place_of_the_server(serve);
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
            home,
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

    /// The status and the body of the answer to `request`, or nothing where the daemon closed the
    /// connection with no answer, as it closes one past those that it serves at once.
    fn tries(&self, request: &str) -> Option<(u16, String)> {
        let mut stream = connected(self.port);
        // A connection that is closed already may refuse the request, and gives no answer either.
        let _ = stream.write_all(request.as_bytes());
        let whole = rest_of(&stream).expect("the daemon answers or closes");
        let answer = read_answer(&whole)?;
        Some((
            answer.status,
            String::from_utf8_lossy(&answer.body).into_owned(),
        ))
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

    /// The connection of a command with the headers `more` and this body, which the stand answered with
    /// `reply`.
    fn sends(&self, more: &str, body: &str, reply: Reply) -> TcpStream {
        self.sends_it(&self.request("GET", ROUTE, more, body), reply)
    }

    /// The connection of `request`, which the stand answered with `reply`.
    fn sends_it(&self, request: &str, reply: Reply) -> TcpStream {
        lock(&self.replies).push_back(reply);
        let mut stream = connected(self.port);
        let written = stream.write_all(request.as_bytes());
        written.expect("the request is written");
        let reached = comes(|| lock(&self.replies).is_empty());
        assert!(reached, "a request does not reach the stand");
        stream
    }

    /// Whether the log holds the event `n`.
    fn holds(&self, n: u8) -> bool {
        let (status, body) = self.ask("GET", "/v1/events", "", "");
        assert_eq!(status, 200, "{body}");
        body.contains(&event(n))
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

/// The job of a command that writes the event `id`, which has to be new.
fn appends(id: &str) -> Job {
    let text = format!(
        r#"{{"id":"{id}","at":"2026-12-06T09:00:00.000Z","node":"019af463-8f9b-7000-8203-040506070900","source":"hook","run":null,"agent":null,"session":null,"turn":null,"actor":null,"kind":"later.mark","version":1,"data":{{}}}}"#
    );
    let event: EventId = serde_json::from_value(serde_json::json!(id)).expect("an id");
    Box::new(
        move |writing| match writing.writer().append(vec![text])?.first() {
            Some(Appended::New(at)) => Ok(Decided::Recorded { event, at: *at }),
            other => Err(StoreError::new(format!("the text was not new: {other:?}"))),
        },
    )
}

/// The header of a command of the test, by a number.
fn named_as(n: u8) -> String {
    format!("Hive-Command: 019af463-8f9b-7001-8203-0405060709{n:02}\r\n")
}

/// The id of an event of the test, by a number.
fn event(n: u8) -> String {
    format!("019af463-8f9b-7000-8203-0405060710{n:02}")
}

/// A command with this work before it.
fn working(work: impl FnOnce() -> Result<Job, Answer> + Send + 'static) -> Reply {
    Reply::Working(Working::new(
        work,
        server::refuse(ErrorCode::CommandConflict),
    ))
}

/// A command whose work is held, and then writes the event `n`.
fn held_before(n: u8) -> (Reply, Held) {
    let (begins, began) = mpsc::channel();
    let (ends, ended) = mpsc::channel::<()>();
    let work = move || {
        let _ = begins.send(());
        let _ = ended.recv();
        Ok(appends(&event(n)))
    };
    (working(work), Held { began, ends })
}

/// A command whose work no request may run.
fn never() -> Reply {
    working(|| panic!("this work never runs"))
}

/// The same command waits for the first and gets its answer, and its id with another body is the conflict
/// at once: one work ran, and one event stands.
#[test]
fn the_id_of_a_command_is_judged_before_its_work_runs() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let (reply, work) = held_before(1);
    let first = daemon.sends(&named_as(1), "one", reply);
    work.runs("the work of the first");
    let again = daemon.sends(&named_as(1), "one", never());
    let other = daemon.sends(&named_as(1), "two", never());
    assert_eq!(answered(&other).0, 409);
    assert!(!came(&again), "it waits for the first");
    // Once the first ended the stand is asked again, and the ledger answers.
    lock(&daemon.replies).push_back(never());
    work.ends();
    let answer = answered(&first);
    assert_eq!(answer.0, 202, "{}", answer.1);
    assert_eq!(answered(&again), answer);
    for (body, status) in [("one", 202), ("two", 409)] {
        let late = daemon.sends(&named_as(1), body, never());
        assert_eq!(answered(&late).0, status);
    }
    assert!(daemon.holds(1));
    lock(&daemon.replies).push_back(never());
    assert_eq!(daemon.ask("GET", ROUTE, "", "").0, 400, "without its id");
    daemon.stops();
}

/// A command that has no work before it is judged by the id of one whose work runs as well: another body is
/// the conflict at once, and the same waits. The first is answered as if nobody had come.
#[test]
fn the_id_of_a_command_whose_work_runs_is_no_other_command() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let conflict = || server::refuse(ErrorCode::CommandConflict);
    let plain = || Reply::Command(Command::deciding(appends(&event(9)), conflict()));
    let (reply, work) = held_before(1);
    let first = daemon.sends(&named_as(1), "one", reply);
    work.runs("the work of the first");
    let other = daemon.sends(&named_as(1), "two", plain());
    assert_eq!(answered(&other).0, 409);
    let again = daemon.sends(&named_as(1), "one", plain());
    assert!(!came(&again), "it waits for the first");
    lock(&daemon.replies).push_back(plain());
    work.ends();
    let answer = answered(&first);
    assert_eq!(answer.0, 202, "{}", answer.1);
    assert_eq!(answered(&again), answer);
    assert!(daemon.holds(1) && !daemon.holds(9));
    daemon.stops();
}

/// The credential is judged again as well: one that gave way while the work ran writes nothing.
#[test]
fn a_command_whose_credential_is_gone_once_its_work_ran_writes_nothing() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let page = page_of(&daemon.hub, &daemon.file.token, daemon.port);
    let own = format!("Bearer {}", daemon.file.token.as_str());
    let sent = daemon.request("GET", ROUTE, &named_as(1), "");
    let (reply, work) = held_before(1);
    let asks = daemon.sends_it(&sent.replace(&own, &page), reply);
    work.runs("the work");
    for _ in 0..PAGES_MOST {
        page_of(&daemon.hub, &daemon.file.token, daemon.port);
    }
    work.ends();
    let (status, body) = answered(&asks);
    assert_eq!(status, 401, "{body}");
    assert!(!daemon.holds(1));
    let late = daemon.sends(&named_as(1), "", working(|| Ok(appends(&event(2)))));
    assert_eq!(answered(&late).0, 202, "nothing is left under its id");
    daemon.stops();
}

/// The stop waits for the work of each command whose client went, also of one that waits for its turn, and
/// each is recorded.
#[test]
fn the_stop_waits_for_the_work_whose_client_went() {
    let bounds = Bounds {
        grace: WAIT,
        ..Bounds::DAEMON
    };
    let daemon = Daemon::start(bounds, false);
    let (reply, work) = held_before(1);
    let client = daemon.sends(&named_as(1), "", reply);
    work.runs("the work");
    let (reply, second) = held_before(2);
    drop([client, daemon.sends(&named_as(2), "", reply)]);
    let Daemon {
        hub,
        stop,
        served,
        home,
        ..
    } = daemon;
    stop.send(()).expect("the serving waits for its stop");
    // Long enough for a stop that waits for nothing to be through, else its writer would take the job yet.
    assert!(served.recv_timeout(10 * SHORT).is_err(), "it waits");
    work.ends();
    second.runs("the second work");
    assert!(served.recv_timeout(10 * SHORT).is_err(), "it waits on");
    second.ends();
    (served.recv_timeout(WAIT).expect("the stop ends")).expect("the daemon stops cleanly");
    drop(hub);
    let again = started(&home);
    let (_, page) = super::asked(&again, "GET", "/v1/events?limit=1000", b"");
    let page = String::from_utf8_lossy(&page).into_owned();
    for n in [1, 2] {
        assert!(page.contains(&event(n)), "{n}: {page}");
    }
    super::stop(again).expect("the daemon stops");
}

/// Work that does not end holds the stop for its grace and no longer.
#[test]
fn work_that_does_not_end_holds_the_stop_for_its_grace_alone() {
    let bounds = Bounds {
        grace: SHORT,
        ..Bounds::DAEMON
    };
    let daemon = Daemon::start(bounds, false);
    let (reply, work) = held_before(1);
    drop(daemon.sends(&named_as(1), "", reply));
    work.runs("the work");
    daemon.stops();
    work.ends();
}

/// No hook, no read and no other command waits for the work, and a second piece of it waits for the
/// first. One that panics gives its place and its id back.
#[test]
fn work_before_a_command_holds_nothing_but_the_next_of_its_kind() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let (reply, work) = held_before(1);
    let first = daemon.sends(&named_as(1), "", reply);
    work.runs("the work of the first");
    let (reply, second_work) = held_before(2);
    let second = daemon.sends(&named_as(2), "", reply);
    let json = "Content-Type: application/json\r\n";
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", json, &session_start("held"));
    assert_eq!(status, 200, "a hook: {body}");
    assert_eq!(daemon.ask("GET", "/v1/events", "", "").0, 200, "a read");
    let command = Command::deciding(appends(&event(3)), server::refuse(ErrorCode::Internal));
    let command = daemon.sends(&named_as(3), "", Reply::Command(command));
    assert_eq!(answered(&command).0, 202, "a command");
    let aside = daemon.asks(Reply::Aside(Aside::new(|| named("aside"))));
    assert_eq!(answered(&aside).0, 200, "a read of files");
    assert!(second_work.began.try_recv().is_err(), "one at a time");
    assert!(!daemon.holds(1));
    work.ends();
    assert_eq!(answered(&first).0, 202);
    second_work.runs("the work of the second");
    second_work.ends();
    assert_eq!(answered(&second).0, 202);
    let fails = daemon.sends(&named_as(4), "", working(|| panic!("the test")));
    assert_eq!(answered(&fails).0, 500);
    let next = daemon.sends(&named_as(4), "", working(|| Ok(appends(&event(4)))));
    assert_eq!(answered(&next).0, 202, "its id is free");
    daemon.stops();
}

#[test]
fn what_the_work_did_is_recorded_though_the_client_went() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let (reply, work) = held_before(1);
    let client = daemon.sends(&named_as(1), "", reply);
    work.runs("the work");
    drop(client);
    work.ends();
    assert!(comes(|| daemon.holds(1)), "its event is written");
    daemon.stops();
}

/// What the work refused is the answer to its id from then on, and a job that the store did not keep
/// leaves nothing under it.
#[test]
fn a_refusal_of_the_work_is_kept_and_a_write_that_failed_is_not() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let refuses = || Err(refused_by_the_test());
    let sends = |n, reply| answered(&daemon.sends(&named_as(n), "", reply)).0;
    assert_eq!(sends(1, working(refuses)), 422);
    assert_eq!(sends(1, never()), 422);
    let fails = || -> Result<Job, Answer> { Ok(Box::new(|_| Err(StoreError::new("the test")))) };
    assert_eq!(sends(2, working(fails)), 500);
    assert_eq!(sends(2, working(|| Ok(appends(&event(2))))), 202);
    daemon.stops();
}

fn refused_by_the_test() -> Answer {
    server::refuse(ErrorCode::CommandRefused)
}

/// A stand whose setting may go off, and whose route may ask who sent a request.
struct Switched {
    stand: Stand,
    on: Arc<AtomicBool>,
    asks_sender: bool,
}

impl Serve for Switched {
    fn resources(&self) -> &'static [Resource] {
        self.stand.resources()
    }

    fn stands(&self, _steer: bool) -> bool {
        self.on.load(Ordering::SeqCst)
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        self.stand.answer(asking, serving)
    }

    fn the_persons(&self, route: &str) -> bool {
        self.stand.the_persons(route)
    }

    fn asks_sender(&self, _route: &str) -> bool {
        self.asks_sender
    }
}

/// The setting and the sender are judged again once the work ran, and a command that does not pass any
/// more writes nothing and leaves nothing under its id: of a route that is the person's, and of one that
/// asks who sent it.
#[test]
fn a_command_is_judged_again_once_its_work_ran() {
    judged_again(true, 403);
    judged_again(false, 422);
}

/// The two looks at a command of the person's route, or of one that asks its sender, which is answered
/// `status` once it came from a session.
fn judged_again(the_persons: bool, status: u16) {
    let (replies, on) = (Replies::default(), Arc::new(AtomicBool::new(true)));
    let stand = Switched {
        stand: Stand {
            replies: Arc::clone(&replies),
            the_persons,
        },
        on: Arc::clone(&on),
        asks_sender: !the_persons,
    };
    let daemon = Daemon::start_with(Bounds::DAEMON, Box::new(stand), replies);
    let (reply, work) = held_before(1);
    let asks = daemon.sends(&named_as(1), "", reply);
    work.runs("the work of the first");
    on.store(false, Ordering::SeqCst);
    work.ends();
    assert_eq!(answered(&asks).0, 422, "the setting went off");
    on.store(true, Ordering::SeqCst);

    let (reply, work) = held_before(2);
    let asks = daemon.sends(&named_as(1), "", reply);
    work.runs("the work of the second");
    lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
    let mine = std::process::id();
    let named = format!("{HARNESS_PROCESS}: {mine}\r\nContent-Type: application/json\r\n");
    let start = session_start("late");
    let (taken, body) = daemon.ask("POST", "/hooks/claude-code", &named, &start);
    assert_eq!(taken, 200, "{body}");
    work.ends();
    let (gave, body) = answered(&asks);
    assert_eq!(gave, status, "a session's by now: {body}");
    // The log is read as the person reads it.
    lock(&daemon.hub).watch_with(Arc::new(OfTheSystem));
    assert!(!daemon.holds(1) && !daemon.holds(2));
    daemon.stops();
}

/// A command whose work is held, acts where it is judged to pass still, is held once more, and then writes the
/// event `n`. It says whether it acted.
fn acting(n: u8) -> (Reply, [Held; 2], Arc<AtomicBool>) {
    let acted = Arc::new(AtomicBool::new(false));
    let acts = Arc::clone(&acted);
    let ((before, one), (after, other)) = (pausing(), pausing());
    let work = move |still: Judges<'_>| {
        before();
        still()?;
        acts.store(true, Ordering::SeqCst);
        after();
        Ok(appends(&event(n)))
    };
    let conflict = server::refuse(ErrorCode::CommandConflict);
    (
        Reply::Working(Working::acting(work, conflict)),
        [one, other],
        acted,
    )
}

/// A call that is held, and what holds it.
fn pausing() -> (impl FnOnce() + Send + 'static, Held) {
    let (begins, began) = mpsc::channel();
    let (ends, ended) = mpsc::channel::<()>();
    let call = move || {
        let _ = begins.send(());
        let _ = ended.recv();
    };
    (call, Held { began, ends })
}

/// Work that acts is judged right before it does. A command whose sender is known for a session's by then is
/// refused, and nothing was done. One that is known for it only after the act is recorded, since what was done holds.
#[test]
fn work_that_acts_is_judged_right_before_it_acts_and_not_after() {
    for known_before in [true, false] {
        let (replies, on) = (Replies::default(), Arc::new(AtomicBool::new(true)));
        let stand = Switched {
            stand: Stand {
                replies: Arc::clone(&replies),
                the_persons: true,
            },
            on,
            asks_sender: false,
        };
        let daemon = Daemon::start_with(Bounds::DAEMON, Box::new(stand), replies);
        let (reply, [before, after], acted) = acting(1);
        let asks = daemon.sends(&named_as(1), "", reply);
        before.runs("the work before its act");
        let becomes_known = || {
            lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
            let mine = std::process::id();
            let named = format!("{HARNESS_PROCESS}: {mine}\r\nContent-Type: application/json\r\n");
            let start = session_start("late");
            let (taken, body) = daemon.ask("POST", "/hooks/claude-code", &named, &start);
            assert_eq!(taken, 200, "{body}");
        };
        if known_before {
            becomes_known();
            before.ends();
        } else {
            before.ends();
            after.runs("the work after its act");
            becomes_known();
            after.ends();
        }
        let (gave, body) = answered(&asks);
        assert_eq!(gave, if known_before { 403 } else { 202 }, "{body}");
        assert_eq!(acted.load(Ordering::SeqCst), !known_before);
        // The log is read as the person reads it.
        lock(&daemon.hub).watch_with(Arc::new(OfTheSystem));
        assert_eq!(daemon.holds(1), !known_before);
        daemon.stops();
    }
}

/// A stand whose route hangs on the setting steer.
struct BySteer(Stand);

impl Serve for BySteer {
    fn resources(&self) -> &'static [Resource] {
        self.0.resources()
    }

    fn stands(&self, steer: bool) -> bool {
        steer
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        self.0.answer(asking, serving)
    }
}

/// The person turns steer off beside a command by steer whose work acts. Right before its act it is refused, and
/// nothing was done. Right after it, it is recorded: what was done holds, and the log says so.
#[test]
fn work_by_steer_that_acted_is_recorded_though_steer_went_off_after_its_act() {
    for off_before in [true, false] {
        let replies = Replies::default();
        let stand = BySteer(Stand {
            replies: Arc::clone(&replies),
            the_persons: false,
        });
        let daemon = Daemon::start_with(Bounds::DAEMON, Box::new(stand), replies);
        lock(&daemon.hub).steers();
        let (reply, [before, after], acted) = acting(1);
        let asks = daemon.sends(&named_as(1), "", reply);
        before.runs("the work before its act");
        let turns_off = || {
            let (status, body) = daemon.ask("POST", paths::STEER_OFF, "", "");
            assert_eq!(status, 200, "a turn off waits for no work: {body}");
        };
        if off_before {
            turns_off();
            before.ends();
        } else {
            before.ends();
            after.runs("the work after its act");
            turns_off();
            after.ends();
        }
        let (gave, body) = answered(&asks);
        assert_eq!(gave == 202, !off_before, "{gave}: {body}");
        assert_eq!(acted.load(Ordering::SeqCst), !off_before);
        assert_eq!(daemon.holds(1), !off_before);
        daemon.stops();
    }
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
    let command = Command::deciding(appends(id), server::refuse(ErrorCode::Internal));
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

/// The job of a command reaches the bodies of the store, as that of a part does. One that does not is
/// answered `500`.
#[test]
fn the_job_of_a_command_puts_a_body_and_reads_it() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let command = Command::new(
        |writing| {
            let none = || StoreError::new("the job was given no bodies");
            let bodies = writing.bodies().ok_or_else(none)?;
            let put = bodies.put(hive_store::blobs::clean::passed(b"a body"));
            let read = bodies.get(&put.map_err(StoreError::new)?);
            assert_eq!(read.map_err(StoreError::new)?, b"a body");
            Ok(Decided::Refused(server::refuse(ErrorCode::CommandRefused)))
        },
        server::refuse(ErrorCode::Internal),
    );
    lock(&daemon.replies).push_back(Reply::Command(command));
    let sent = "Hive-Command: 019af463-8f9b-7001-8203-040506070811\r\n";
    let (status, body) = daemon.ask("GET", ROUTE, sent, "");
    assert_eq!(status, 422, "{body}");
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
/// the daemon is busy, none of them runs, and once it has let one of them go, a hook is answered.
///
/// The daemon sees that a client closed a moment after the client did. Until then it holds as many
/// connections as it serves, and closes another at once, unread, so the hook is sent until one is read,
/// for [`WAIT`] at the most. Those that wait for the works end by themselves after a while, so the hook
/// would come through a daemon that lets them all wait: that most are told is held by itself.
///
/// Which of them wait is not said by the order in which they were asked. On a slow machine one that
/// waited its time is told so before the last is asked, and another waits in its place, so the test
/// counts over all of them and holds no moment.
#[test]
fn work_that_does_not_end_leaves_the_hooks_their_connections() {
    const TOGETHER: usize = 32;
    const PAST: usize = CONNECTIONS_MOST - WORKS_MOST;
    const {
        assert!(
            PAST > CONNECTIONS_MOST / 2,
            "most are told, and do not wait"
        )
    };
    let daemon = Daemon::start(Bounds::DAEMON, false);
    let held = ["one", "two"].map(|name| daemon.runs(name));
    let mut waiting = Vec::new();
    while waiting.len() < CONNECTIONS_MOST - held.len() {
        let now = TOGETHER.min(CONNECTIONS_MOST - held.len() - waiting.len());
        let late = || Reply::Aside(Aside::new(|| named("late")));
        waiting.extend(daemon.asks_each((0..now).map(|_| late()).collect()));
    }
    let mut told = Vec::new();
    let all = comes(|| {
        let (answers, waits): (Vec<_>, Vec<_>) = waiting.drain(..).partition(came);
        told.extend(answers.iter().map(answered));
        waiting = waits;
        told.len() >= PAST
    });
    assert!(
        all,
        "{} are told, and not the {PAST} past those that may wait",
        told.len()
    );
    for (status, body) in &told {
        assert_eq!(*status, 503, "none runs beside the two: {body}");
        assert!(body.contains("no more work of this kind now"), "{body}");
    }
    let json = "Content-Type: application/json\r\n";
    let hook = daemon.request("POST", "/hooks/claude-code", json, &session_start("beside"));
    let mut beside = None;
    let read = comes(|| {
        beside = daemon.tries(&hook);
        beside.is_some()
    });
    assert!(
        read,
        "no hook is read within {WAIT:?}: none that was told leaves it its connection"
    );
    let (status, body) = beside.expect("the answer that was read");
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

/// A hub whose stand is asked over the socket's own function, on a clock that the test moves.
struct OnAClock {
    replies: Replies,
    /// What the daemon said.
    queue: crate::daemon::diagnostics::Queue,
    sends: Box<dyn Fn(u8, Reply) -> tokio::task::JoinHandle<Response>>,
}

impl OnAClock {
    fn runs(test: impl AsyncFnOnce(&Self)) {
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
        let sends = move |id: u8| {
            let request = axum::http::Request::builder()
                .method("GET")
                .uri(ROUTE)
                .header("Host", format!("127.0.0.1:{PORT}"))
                .header("Authorization", &token)
                .header(
                    "Hive-Command",
                    named_as(id)["Hive-Command: ".len()..].trim_end(),
                )
                .body(Body::empty())
                .expect("a request");
            let hub = Arc::clone(&hub);
            tokio::spawn(async move {
                let proof = ProofKey::from_bytes([3; 32]);
                answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await
            })
        };
        let next = Arc::clone(&replies);
        let on = Self {
            replies,
            queue,
            sends: Box::new(move |id, reply| {
                lock(&next).push_back(reply);
                sends(id)
            }),
        };
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime of the test")
            .block_on(test(&on));
    }

    /// Sends the command `id`, or a read, which looks at no id, and hands the stand its reply.
    fn asks(&self, id: u8, reply: Reply) -> tokio::task::JoinHandle<Response> {
        (self.sends)(id, reply)
    }

    /// Waits until `there` holds and moves no clock, which stands still as long as a call runs on a thread that
    /// may block.
    async fn stands_until(&self, mut there: impl FnMut() -> bool) {
        for _ in 0..100_000 {
            if there() {
                return;
            }
            let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
        }
        panic!("it does not come while the clock stands");
    }

    /// Waits until the stand gave its every reply and whoever was given one waits for its time.
    async fn all_wait(&self) {
        self.stands_until(|| lock(&self.replies).is_empty()).await;
        for _ in 0..200 {
            let _ = tokio::task::spawn_blocking(std::thread::yield_now).await;
        }
    }
}

/// The status and the body of an answer.
async fn told_in(answer: Response) -> (u16, Vec<u8>) {
    let status = answer.status().as_u16();
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX);
    (status, body.await.expect("the body").to_vec())
}

/// A request whose work waits its time for two that do not end is `503 busy`, as one is that waits for the same
/// command. Those take the places of requests with work, and past [`WORKS_MOST`] each is told at once. Of the first
/// nothing was done, as of another command whose work does not begin, and what the others sent may stand yet, so
/// each is told in its own words. What does not come
/// back is said by the id of its route and never by its path.
#[test]
fn a_request_behind_work_that_does_not_end_is_told_and_the_daemon_says_the_work() {
    const PAST: usize = 8;
    OnAClock::runs(async |on| {
        let mut works = Vec::new();
        for (reply, work) in [held("one"), held("two"), held_before(1)] {
            let asking = on.asks(1, reply);
            on.stands_until(|| work.began.try_recv().is_ok()).await;
            works.push((asking, work));
        }
        let ended = |waits: &tokio::task::JoinHandle<Response>| waits.is_finished();
        let aside = Reply::Aside(Aside::new(|| panic!("work of the test")));
        // One by one, so that each takes the reply that is meant for it.
        let aside = on.asks(1, aside);
        on.all_wait().await;
        let other = on.asks(2, never());
        on.all_wait().await;
        // The first of them holds a place as well, and so does the other command.
        let behind = (0..WORKS_MOST - 2 + PAST).map(|_| on.asks(1, never()));
        let behind: Vec<_> = behind.collect();
        let told = || behind.iter().filter(|waits| ended(waits)).count();
        on.stands_until(|| told() >= PAST).await;
        on.all_wait().await;
        assert_eq!(told(), PAST, "at once");
        assert!(!ended(&aside) && !ended(&other), "they wait for their time");
        moves_until(|| ended(&aside) && ended(&other) && behind.iter().all(ended)).await;
        let nothing = "The daemon takes no more work of this kind now. Ask again in a moment.";
        let may_stand = "The same command is still under way, and what it does may stand yet. Send it again with the same id for its answer.";
        let behind = behind.into_iter().map(|waits| (waits, may_stand));
        for (waits, says) in behind.chain([(aside, nothing), (other, nothing)]) {
            let (status, body) = told_in(waits.await.expect("a request behind them")).await;
            assert_eq!(status, 503);
            let body: serde_json::Value = serde_json::from_slice(&body).expect("a problem");
            assert_eq!(body["error"], "busy");
            assert_eq!(body["message"], says);
        }
        let mut said = String::new();
        moves_until(|| {
            said.push_str(&on.queue.taken());
            said.matches("findings.list has not come back").count() == 3
        })
        .await;
        let of_a_command = "the work before a command of findings.list has not come back";
        assert_eq!(said.matches(of_a_command).count(), 1, "{said}");
        assert!(!said.contains(ROUTE), "no path is said: {said}");
        let mut first = None;
        for ((asking, work), status) in works.into_iter().zip([200, 200, 202]) {
            work.ends();
            let gave = told_in(asking.await.expect("the work ends")).await;
            assert_eq!(gave.0, status, "work that began is not cut off");
            first = Some(gave);
        }
        // Whoever was told so sends it again, and gets what the first got.
        let again = on.asks(1, never()).await.expect("an answer");
        assert_eq!(Some(told_in(again).await), first);
    });
}

/// Whoever waits for the same command has one time for it, also where the first of them ended without an answer
/// and it waits for the next one.
#[test]
fn the_time_behind_the_same_command_is_one_over_all_that_it_waits_for() {
    OnAClock::runs(async |on| {
        let (begins, began) = mpsc::channel();
        let (ends, ended) = mpsc::channel::<()>();
        let first = on.asks(
            1,
            working(move || {
                let _ = begins.send(());
                let _ = ended.recv();
                panic!("the test")
            }),
        );
        on.stands_until(|| began.try_recv().is_ok()).await;
        let behind = [never(), never()].map(|reply| on.asks(1, reply));
        on.all_wait().await;
        tokio::time::advance(WORK_WAITS - Duration::from_secs(4)).await;
        // Both ask the stand again, and one of them is the first now.
        let (reply, work) = held_before(1);
        lock(&on.replies).extend([reply, never()]);
        drop(ends);
        assert_eq!(first.await.expect("an answer").status().as_u16(), 500);
        on.stands_until(|| work.began.try_recv().is_ok()).await;
        on.all_wait().await;
        // Four seconds are left of its time, and the clock moves on by one between two looks.
        let mut looks = 0;
        moves_until(|| {
            looks += 1;
            behind.iter().any(|waits| waits.is_finished())
        })
        .await;
        assert!(looks < 8, "it is told after {looks} looks");
        work.ends();
        let mut gave = Vec::new();
        for waits in behind {
            gave.push(waits.await.expect("an answer").status().as_u16());
        }
        gave.sort_unstable();
        assert_eq!(gave, [202, 503]);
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

/// A daemon whose findings and commands on moves `serve` answers, on which each process that is named is a
/// harness.
fn of_harnesses(serve: Box<dyn Serve>) -> Daemon {
    let daemon = Daemon::start_with(Bounds::DAEMON, serve, Replies::default());
    lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
    daemon
}

/// Posts the hook `input`, which names this process as its harness.
fn hooked(daemon: &Daemon, input: &str) {
    let named = format!(
        "{HARNESS_PROCESS}: {}\r\nContent-Type: application/json\r\n",
        std::process::id()
    );
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", &named, input);
    assert_eq!(status, 200, "{body}");
}

/// The end of the session `session`, whose harness goes on.
fn cleared(session: &str) -> String {
    format!(
        r#"{{"hook_event_name":"SessionEnd","session_id":"{session}","cwd":"/work/shop","reason":"clear"}}"#
    )
}

/// The sessions that the watch of `daemon` was ever told a harness of that runs.
fn watched(daemon: &Daemon) -> Vec<SessionId> {
    let harnesses = lock(&daemon.hub).watched().harnesses();
    harnesses.into_iter().map(|(session, _)| session).collect()
}

/// Over the socket a route that asks is told who sent the request, a read or a command: the person, and
/// once a session runs whose harness is the process that asks, the agent of that session, with the token
/// of the person. A request whose rows are read between two calls is told so at each of them.
#[test]
fn a_route_that_asks_is_told_who_sent_the_request() {
    for reads_rows in [false, true] {
        let called = Arc::new(AtomicUsize::new(0));
        let daemon = of_harnesses(Box::new(Tells {
            reads_rows,
            called: Arc::clone(&called),
            ..Tells::default()
        }));
        let asks = |sender: &Sender| {
            for (method, route) in [("GET", ROUTE), ("POST", COMMAND)] {
                let case = format!("{method}, reads rows {reads_rows}");
                assert_eq!(
                    daemon.ask(method, route, "", ""),
                    (200, told(sender)),
                    "{case}"
                );
                let twice = reads_rows && method == "GET";
                let times = called.swap(0, Ordering::SeqCst);
                assert_eq!(times, 1 + usize::from(twice), "{case}");
            }
        };
        asks(&Sender::Person);
        hooked(&daemon, &session_start("sends"));
        let session = watched(&daemon)[0];
        asks(&Sender::Agent { session });
        daemon.stops();
    }
}

/// One process of a harness goes on in another session, as after `/clear`: from the start of the next one on
/// the agent is that of the next. Once the session ended it is nobody's, and where the end of the last one
/// was not told nobody says which of the two it is.
#[test]
fn an_agent_is_that_of_the_session_that_its_process_runs_now() {
    let daemon = of_harnesses(Box::<Tells>::default());
    let asks = || daemon.ask("GET", ROUTE, "", "");
    let unsure = |named_for, runs| {
        told(&Sender::Unknown(Unsure::OfAProcess {
            process: std::process::id(),
            named_for,
            runs,
        }))
    };
    let mut known: Vec<SessionId> = Vec::new();
    let new = |known: &[SessionId]| {
        let new = watched(&daemon)
            .into_iter()
            .find(|one| !known.contains(one));
        new.expect("the hook names the process for the session")
    };
    // The ids of sessions are in no order of time, so one pair alone would pass by chance.
    for n in 0..8 {
        hooked(&daemon, &session_start_from(&format!("one-{n}"), "clear"));
        let session = new(&known);
        assert_eq!(asks(), (200, told(&Sender::Agent { session })), "{n}");
        known.push(session);
        hooked(&daemon, &cleared(&format!("one-{n}")));
        let (status, body) = asks();
        let nobody = known.iter().any(|one| body == unsure(*one, Vec::new()));
        assert!(status == 200 && nobody, "{n} ended: {body}");
    }
    let mut both = Vec::new();
    for name in ["not-ended", "next"] {
        hooked(&daemon, &session_start_from(name, "clear"));
        let session = new(&known);
        known.push(session);
        both.push(session);
    }
    both.sort_unstable();
    let (_, body) = asks();
    let either = known.iter().any(|one| body == unsure(*one, both.clone()));
    assert!(either, "two that stand: {body}");
    daemon.stops();
}

/// A session that a hook named the process for, and whose start the tree does not hold yet, is not named, and
/// the one that stands beside it is not named in its place: which of the two sent a request is not known.
#[test]
fn a_session_whose_start_did_not_come_yet_lets_no_other_be_named() {
    let (hubbed, session) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
    let asked = read(ROUTE, &headers);
    let sender = || hubbed.hub.sender(&asked, Whose::Session(session, 41));
    assert_eq!(sender(), Sender::Agent { session });
    let next = SessionId::new(Timestamp::MIN, [9; hive_core::id::RANDOM_BYTES]);
    hubbed.hub.watched().watch(&[next], 41, Timestamp::MIN);
    let runs = |sender| match sender {
        Sender::Unknown(Unsure::OfAProcess { runs, .. }) => runs,
        other => panic!("nobody is named: {other:?}"),
    };
    let mut both = vec![session, next];
    both.sort_unstable();
    assert_eq!(runs(sender()), both);
    hubbed.hub.watched().let_go(session);
    assert_eq!(runs(sender()), Vec::<SessionId>::new(), "alone");
}

/// While the file that the daemon before left does not read, it may say that a session goes on in a process
/// that nobody named, so the agent of that session is not named by the process that a hook named.
#[test]
fn a_session_that_may_go_on_elsewhere_by_an_unread_file_is_not_named() {
    let (hubbed, session) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let home = TestHome::new("asks-unread").expect("a home of the test");
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
    let asked = read(ROUTE, &headers);
    let sender = || hubbed.hub.sender(&asked, Whose::Session(session, 41));
    assert_eq!(sender(), Sender::Agent { session });
    // The hook that named the process came before that start.
    (hubbed.hub.watched()).could_not_read(home.folder(), Timestamp::MAX);
    let nobody = Unsure::OfAProcess {
        process: 41,
        named_for: session,
        runs: Vec::new(),
    };
    assert_eq!(sender(), Sender::Unknown(nobody));
}

/// After a new start of the daemon a session that the file of the home holds under a process that runs stands
/// in the way of no sender, as of no launch: what comes from there is found by the climb. The file names nobody,
/// so such a session has no agent until its next hook.
#[test]
fn a_session_that_the_home_holds_leaves_the_person_a_sender() {
    let (hubbed, session) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let home = TestHome::new("asks-held").expect("a home of the test");
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
    let asked = read(ROUTE, &headers);
    let starts = || {
        let (said, _lines) = Diagnostics::new();
        let system: Arc<dyn Processes> = Arc::new(Mine(Shown::Open));
        let boot = Some(uuid::Uuid::from_u128(0x5a));
        let clock = SimulatedClock::new(Timestamp::MIN);
        *hubbed.hub.watched() = Watched::kept_in(home.folder(), (system, boot), &clock, &said);
    };
    starts();
    let unheld = hubbed.hub.sender(&asked, Whose::NoSession);
    assert!(matches!(unheld, Sender::Unknown(Unsure::Unheld(..))));
    (hubbed.hub.watched()).watch(&[session], 41, Timestamp::MIN);
    starts();
    assert_eq!(hubbed.hub.watched().harnesses()[0].0, session);
    let sender = |whose| hubbed.hub.sender(&asked, whose);
    assert_eq!(sender(Whose::NoSession), Sender::Person);
    let nobody = Unsure::OfAProcess {
        process: 41,
        named_for: session,
        runs: Vec::new(),
    };
    let sent = sender(Whose::Session(session, 41));
    assert_eq!(sent, Sender::Unknown(nobody.clone()));
    // A record of the harness that is read after the start names nobody either.
    let record = record_of("asks", 41);
    (hubbed.hub.watched()).watch_record(session, &record, Timestamp::MIN);
    assert!(!hubbed.hub.watched().by_the_file_alone(session));
    let sent = sender(Whose::Session(session, 41));
    assert_eq!(sent, Sender::Unknown(nobody));
}

/// A record of the harness, which names the process `pid` for `session`, later than every hook of the tests.
fn record_of(session: &str, pid: u32) -> hive_claude::sessions::Record {
    hive_claude::sessions::Record {
        pid,
        session: hive_core::id::ExternalId::from_reported(session).expect("an id"),
        proc_start: 1,
        domain: format!("{}:sample-node", hive_claude::sessions::SYSTEM),
        folder: None,
        version: None,
        updated_ms: Some(1_900_000_000_000),
    }
}

/// Gives `hubbed` what a look of the importer hands, a record that names the process `pid` for `session`, and
/// then the tick of the ends that takes it in.
fn looks(hubbed: &mut Hubbed, session: &str, pid: u32) {
    hubbed.hub.looked(crate::daemon::quiet::Look {
        harness: "claude-code".to_owned(),
        grown: std::collections::BTreeSet::new(),
        found: std::collections::BTreeSet::new(),
        left: std::collections::BTreeSet::new(),
        began: Timestamp::MIN,
        ended: Timestamp::MIN,
        whole: true,
        is_cut: false,
        records: hive_claude::sessions::Read {
            records: vec![record_of(session, pid)],
            ..hive_claude::sessions::Read::default()
        },
    });
    drop(hubbed.hub.lose_gone());
}

/// A hook named a process for one session, the end of which nobody told, and a record of the harness says that
/// the process runs the next one, whose hooks named none. Nobody says which of the two sent a request, so
/// neither is named and both are listed.
#[test]
fn a_session_that_a_record_names_beside_the_one_of_a_hook_lets_neither_be_named() {
    let (mut hubbed, hooked) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let token = hubbed.token.clone();
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let start = session_start_from("next", "clear");
    let started = hubbed.ask("POST", "/hooks/claude-code", &token, &[], start.as_bytes());
    assert_eq!(started.status, 200);
    let sender = |hubbed: &Hubbed| {
        let asked = read(ROUTE, &headers);
        hubbed.hub.sender(&asked, Whose::Session(hooked, 41))
    };
    assert_eq!(sender(&hubbed), Sender::Agent { session: hooked });
    looks(&mut hubbed, "next", 41);
    let harnesses = hubbed.hub.watched().harnesses();
    let mut both: Vec<_> = harnesses.into_iter().map(|(session, _)| session).collect();
    both.sort_unstable();
    assert_eq!(both.len(), 2, "the record names the process for the next");
    let nobody = Unsure::OfAProcess {
        process: 41,
        named_for: hooked,
        runs: both,
    };
    assert_eq!(sender(&hubbed), Sender::Unknown(nobody));
}

/// A record of the harness is read a while after the harness went on in another session. So a session that a
/// record alone names has no agent, neither before the harness goes on nor while the record is old, and one that
/// a hook named keeps its agent whatever a later record says of it.
#[test]
fn a_session_that_a_record_alone_names_has_no_agent() {
    let (mut hubbed, hooked) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let token = hubbed.token.clone();
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let sender = |hubbed: &Hubbed, session, process| {
        let asked = read(ROUTE, &headers);
        hubbed.hub.sender(&asked, Whose::Session(session, process))
    };
    let agent = Sender::Agent { session: hooked };
    looks(&mut hubbed, "asks", 41);
    assert_eq!(sender(&hubbed, hooked, 41), agent, "a hook named it");
    let starts = |hubbed: &mut Hubbed, name| {
        let start = session_start_from(name, "clear");
        let started = hubbed.ask("POST", "/hooks/claude-code", &token, &[], start.as_bytes());
        assert_eq!(started.status, 200);
    };
    starts(&mut hubbed, "one");
    looks(&mut hubbed, "one", 43);
    let harnesses = hubbed.hub.watched().harnesses();
    let mut under_43 = harnesses.into_iter().filter(
        |(_, held)| matches!(held, crate::daemon::watch::Held::Under(process) if process.id == 43),
    );
    let (one, _) = under_43.next().expect("the record names its process");
    let nobody = Sender::Unknown(Unsure::OfAProcess {
        process: 43,
        named_for: one,
        runs: Vec::new(),
    });
    assert_eq!(sender(&hubbed, one, 43), nobody, "a record alone names it");
    starts(&mut hubbed, "two");
    assert_eq!(sender(&hubbed, one, 43), nobody, "the record is old");
    looks(&mut hubbed, "two", 43);
    assert_eq!(sender(&hubbed, one, 43), nobody, "the record says it");
    // The first session goes on in another process, by a record alone: the hook named the one before.
    looks(&mut hubbed, "asks", 45);
    let nobody = Sender::Unknown(Unsure::OfAProcess {
        process: 45,
        named_for: hooked,
        runs: Vec::new(),
    });
    assert_eq!(
        sender(&hubbed, hooked, 45),
        nobody,
        "no hook named that one"
    );
}

/// Processes of a test that all run the program of a harness and were made at the time that the test sets, so
/// that another one runs under each id once it sets a later one.
struct MadeAt(AtomicU64);

impl Processes for MadeAt {
    fn process(&self, id: u32) -> Seen {
        let made = self.0.load(Ordering::SeqCst);
        Seen::Runs(Process { id, made })
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// A session whose harness ended, and whose id the system gave to the harness of another session, leaves
/// that one its name, also before a tick let go of the first.
#[test]
fn a_harness_that_ended_leaves_its_id_to_the_next_one() {
    let (mut hubbed, _) = with_a_session(true, 41, Shown::Open, Box::<Tells>::default());
    let processes = Arc::new(MadeAt(AtomicU64::new(1)));
    let watches: Arc<MadeAt> = Arc::clone(&processes);
    hubbed.hub.watch_with(watches);
    let token = hubbed.token.clone();
    let host = format!("127.0.0.1:{PORT}");
    let mut known = Vec::new();
    // The ids of sessions are in no order of time, so one pair alone would pass by chance.
    for n in 1..=4 {
        processes.0.store(n, Ordering::SeqCst);
        let start = session_start(&format!("under-41-{n}"));
        let named = [(HARNESS_PROCESS, "41")];
        let started = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &named,
            start.as_bytes(),
        );
        assert_eq!(started.status, 200);
        let mut named = (hubbed.hub.watched().harnesses().into_iter()).map(|(session, _)| session);
        let session = (named.find(|one| !known.contains(one))).expect("the hook names it");
        known.push(session);
        let headers = [("Host", host.as_str()), ("Authorization", &*token)];
        let asked = read(ROUTE, &headers);
        let sent = hubbed.hub.sender(&asked, Whose::Session(session, 41));
        assert_eq!(sent, Sender::Agent { session }, "{n}");
    }
}

/// A request to a route that asks who sent it, a read or a command, comes after every hook that the spool holds,
/// though no pass of the drain came: a program of a session whose start waits there is not taken for the
/// person. Where the hub cannot have them all, the request is answered `503 busy` and the route is not
/// called, while any other read is answered with what the hub holds.
#[test]
fn a_route_that_asks_comes_after_the_hooks_that_the_spool_holds() {
    for (method, path) in [("GET", ROUTE), ("POST", COMMAND)] {
        let home = TestHome::new("asks-spool").expect("a home of the test");
        // A hook spooled before the start shows when the first pass ran, and no tick follows it. Its session
        // ended, so it stands in nobody's way.
        spooled_at(&home, &stamp_of(1), &session_start("early"));
        spooled_at(&home, &stamp_of(2), &cleared("early"));
        let called = Arc::new(AtomicUsize::new(0));
        let tells = Tells {
            called: Arc::clone(&called),
            ..Tells::default()
        };
        let bounds = Bounds {
            spool: NEVER,
            ..Bounds::DAEMON
        };
        let daemon = Daemon::start_in(home, bounds, Box::new(tells), Replies::default());
        let empty = || spool::waiting(daemon.home.folder()).is_ok_and(|hooks| hooks.is_empty());
        assert!(comes(empty), "the first pass did not drain the spool");
        let ask = || daemon.ask(method, path, "", "");
        assert_eq!(ask(), (200, told(&Sender::Person)), "{method}: nobody runs");
        spooled_at(&daemon.home, &stamp_of(3), &session_start("late"));
        let (status, body) = ask();
        assert_eq!(status, 200, "{method}: {body}");
        assert!(body.contains("Unknown(Unheld("), "{method}: {body}");
        assert!(
            comes(empty),
            "the file of a hook taken ahead of the request goes once it is settled"
        );
        assert_eq!(called.swap(0, Ordering::SeqCst), 2, "{method}");
        let folder = daemon.home.folder().join("spool");
        fs::remove_dir_all(&folder).expect("the spool goes");
        fs::write(&folder, "a file and no folder").expect("a file");
        let (status, body) = ask();
        assert_eq!(status, 503, "{method}: {body}");
        assert!(body.contains("did not take every hook"), "{method}: {body}");
        assert_eq!(called.load(Ordering::SeqCst), 0, "{method}");
        let (status, body) = daemon.ask("GET", "/v1/runs", "", "");
        assert_eq!(status, 200, "a read that does not ask: {body}");
        daemon.stops();
    }
}

/// A session of which no hook named a harness, and that Hive launched, is known by the record of its keeper,
/// for a route that asks as for a launch: the person is the person then. The record alone makes no agent,
/// since it tells no session that the process runs now. So it is for a route that is the person's to read as
/// well.
#[test]
fn the_record_of_a_keeper_is_read_for_a_route_that_asks() {
    for the_persons in [false, true] {
        the_record_of_a_keeper_is_read_for(Tells {
            the_persons,
            ..Tells::default()
        });
    }
}

fn the_record_of_a_keeper_is_read_for(tells: Tells) {
    let mine = std::process::id();
    let home = TestHome::new("asks-keeper").expect("a home of the test");
    let (mut hubbed, session, _) =
        crate::daemon::hub::inboxed::asked_in_a_home(None, home.folder());
    (hubbed.hub).serving_in_place_of_the_server(Box::new(tells));
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
    let asked = read(ROUTE, &headers);
    let sender = |whose| {
        hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
        hubbed.hub.sender(&asked, whose)
    };
    let Sender::Unknown(Unsure::Unheld(unheld, _)) = sender(Whose::NoSession) else {
        panic!("a session that is not known stands in the way");
    };
    assert_eq!(unheld, [session]);
    let start = crate::daemon::launched::keeper::start_of(mine);
    let record = crate::daemon::watch::record_of(mine, Some(start.expect("it runs")));
    crate::daemon::watch::write_record(home.folder(), session, &record);
    assert_eq!(sender(Whose::NoSession), Sender::Person);
    let nobody = Unsure::OfAProcess {
        process: mine,
        named_for: session,
        runs: Vec::new(),
    };
    let sent = sender(Whose::Session(session, mine));
    assert_eq!(sent, Sender::Unknown(nobody));
}

/// A hook that names a harness while the system is asked whose a request is makes what the system said old: it
/// is asked again, against the harness as well. Where one comes at every question, the request is refused.
#[test]
fn what_the_system_said_before_a_hook_named_a_harness_makes_nobody_the_person() {
    for path in [COMMAND, paths::OVER] {
        what_the_system_said_is_old_for(path);
    }
}

fn what_the_system_said_is_old_for(path: &str) {
    let daemon = of_harnesses(Box::<Tells>::default());
    let headers = (daemon.head.lines())
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    let owned = Arc::new(Owned {
        method: "POST".to_owned(),
        path: path.to_owned(),
        query: String::new(),
        headers,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let asked = AtomicUsize::new(0);
    let judges = |hooks: usize| {
        asked.store(0, Ordering::SeqCst);
        runtime.block_on(judged(&daemon.hub, &owned, b"", |harnesses, for_a_name| {
            assert!(for_a_name, "the route asks");
            let n = asked.fetch_add(1, Ordering::SeqCst);
            // No lock of the hub is held here, so the hook is taken.
            if n < hooks {
                hooked(&daemon, &session_start(&format!("between-{hooks}-{n}")));
            }
            let mine = harnesses.last().map(|(session, _)| *session);
            let id = std::process::id();
            let whose = mine.map_or(Whose::NoSession, |one| Whose::Session(one, id));
            std::future::ready(whose.into())
        }))
    };
    let sent = judges(1).expect("it is judged");
    let session = watched(&daemon)[0];
    assert_eq!(sent, Sender::Agent { session });
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    let refused = judges(ASKS_MOST).expect_err("a hook at each question");
    assert_eq!(code(&refused), Some(ErrorCode::Busy));
    assert_eq!(asked.load(Ordering::SeqCst), ASKS_MOST);
    daemon.stops();
}

/// A route that does not ask who sent a request is judged by whose the connection is alone. The system is not asked
/// for it whether a harness that no session names started the program, and what a look says of that changes nothing.
#[test]
fn a_route_that_does_not_ask_is_judged_without_the_question_for_a_name() {
    let daemon = of_harnesses(Box::<Tells>::default());
    let headers: Vec<(String, String)> = (daemon.head.lines())
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    for (path, asks) in [("/v1/codes", false), (COMMAND, true), (paths::OVER, true)] {
        let owned = Arc::new(Owned {
            method: "POST".to_owned(),
            path: path.to_owned(),
            query: String::new(),
            headers: headers.clone(),
        });
        let asked = Mutex::new(Vec::new());
        let sent = runtime.block_on(judged(&daemon.hub, &owned, b"{}", |_, for_a_name| {
            lock(&asked).push(for_a_name);
            std::future::ready(holder::Told {
                whose: Whose::NoSession,
                below: Below::Harness(9),
            })
        }));
        assert_eq!(*lock(&asked), [asks], "{path}");
        let expected = if asks {
            Sender::Unknown(Unsure::BelowAHarness(9))
        } else {
            UNASKED.clone()
        };
        assert_eq!(sent.expect("nobody is refused by it"), expected, "{path}");
    }
    daemon.stops();
}

/// The word that a session is over goes over the socket from the person, and not from a process of another session. Its
/// answer comes once the log holds the end.
#[test]
fn a_process_of_a_session_says_over_no_connection_that_another_is_over() {
    let daemon = Daemon::start(Bounds::DAEMON, true);
    lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
    let json = "Content-Type: application/json\r\n";
    let hook = |more: &str, name: &str| {
        let (status, body) = daemon.ask("POST", "/hooks/claude-code", more, &session_start(name));
        assert_eq!(status, 200, "{body}");
    };
    let listed = || {
        let (status, body) = daemon.ask("GET", paths::OVER, "", "");
        assert_eq!(status, 200, "{body}");
        let list: crate::daemon::hub::over::Silents = serde_json::from_str(&body).expect("a list");
        let sessions = list.sessions.into_iter().map(|one| one.session);
        sessions.collect::<Vec<_>>()
    };
    let says = |session| {
        let body = serde_json::json!({ "session": session }).to_string();
        daemon.ask("POST", paths::OVER, json, &body)
    };
    hook(json, "first");
    hook(json, "second");
    let [first, second] = listed()[..] else {
        panic!("two sessions that nobody knows");
    };
    let (status, body) = says(first);
    assert_eq!(status, 200, "of the person: {body}");
    assert_eq!(listed(), [second]);
    let mine = std::process::id();
    hook(&format!("{HARNESS_PROCESS}: {mine}\r\n{json}"), "mine");
    let (status, body) = says(second);
    assert_eq!(status, 422, "of a session: {body}");
    assert!(body.contains("Only the person says"), "{body}");
    assert_eq!(listed(), [second]);
    daemon.stops();
}

/// A route that is the person's to read and asks who sent the request as well is asked about with either
/// credential. That of a page is refused by nobody, as on a route that does not ask, and names nobody where
/// a process of a session holds it.
#[test]
fn a_route_of_the_person_that_asks_is_told_of_a_page() {
    let tells = Tells {
        the_persons: true,
        ..Tells::default()
    };
    let (hubbed, session) = with_a_session(true, 41, Shown::Open, Box::new(tells));
    let host = format!("127.0.0.1:{PORT}");
    let of_a_session = Whose::Session(session, 41);
    let page = Sender::Unknown(Unsure::PageOfASession(session, 41));
    for (credential, whose, refused, sender) in [
        (&hubbed.token, Whose::NoSession, false, Some(Sender::Person)),
        (&hubbed.token, of_a_session, true, None),
        (&hubbed.page, Whose::NoSession, false, Some(Sender::Person)),
        (&hubbed.page, of_a_session, false, Some(page)),
    ] {
        let headers = [("Host", host.as_str()), ("Authorization", &**credential)];
        let asked = read(ROUTE, &headers);
        assert!(hubbed.hub.asks_whose(&asked, b"").is_some(), "{whose:?}");
        let not = hubbed.hub.not_the_persons(&asked, b"", whose);
        assert_eq!(not.is_some(), refused, "{whose:?}");
        if let Some(sender) = sender {
            assert_eq!(hubbed.hub.sender(&asked, whose), sender, "{whose:?}");
        }
    }
}

/// A served resource of a test that answers with how many tasks it is given.
struct Counts;

impl Serve for Counts {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Findings]
    }

    fn answer(&self, _asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let tasks = serving.tasks.tasks(&Narrowed::default());
        Reply::Whole(server::json(200, &tasks.len()))
    }
}

/// A served resource is given the tasks as the hub holds them.
#[test]
fn a_served_resource_is_given_the_tasks() {
    let daemon = Daemon::start_with(Bounds::DAEMON, Box::new(Counts), Replies::default());
    let asks = || daemon.ask("GET", ROUTE, "", "");
    assert_eq!(asks(), (200, "0".to_owned()));
    let text = r#"{"id":"019af463-8f9b-7000-8203-040506070801","at":"2026-12-06T09:00:00.000Z","node":"019af463-8f9b-7000-8203-040506070900","source":"hive","run":"019af463-8f9b-7000-8203-040506070803","agent":null,"session":null,"turn":null,"actor":null,"kind":"task.created","version":1,"data":{"id":"019af463-8f9b-7000-8203-040506070802","title":"sha256:5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a","description":null,"owner":null,"checklist":[],"ticket":null}}"#;
    let grown = lock(&daemon.hub).grow(vec![text.to_owned()]);
    assert!(grown.is_ok(), "the log takes the task");
    assert_eq!(asks(), (200, "1".to_owned()));
    daemon.stops();
}

/// A session of which the watch knows no process sets no budget that holds its work, over the socket, with the token
/// or with a page that it made itself: nobody can tell it from the person. Nothing of it stands in the log.
#[test]
fn a_session_of_no_known_process_sets_no_budget_over_the_socket() {
    let daemon = Daemon::start(Bounds::DAEMON, true);
    let host = format!("Host: 127.0.0.1:{}\r\n", daemon.port);
    let json = "Content-Type: application/json\r\n";
    let begins = session_start("mine");
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", json, &begins);
    assert_eq!(status, 200, "{body}");
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).expect("JSON");
    let (_, runs) = daemon.ask("GET", "/v1/runs", "", "");
    let run = read(&runs)["items"][0]["run"]["id"].clone();
    assert!(run.is_string(), "a run stands: {runs}");
    let (status, made) = daemon.ask("POST", "/v1/codes", "", "");
    assert_eq!(status, 201, "a code for a page");
    let with = |head: &str, path: &str, more: &str, body: &str| {
        let long = body.len();
        let request = format!(
            "POST {path} HTTP/1.1\r\n{head}{json}{more}Connection: close\r\nContent-Length: {long}\r\n\r\n{body}"
        );
        let (status, body) = raw(daemon.port, &request);
        (status, String::from_utf8_lossy(&body).into_owned())
    };
    let given = serde_json::json!({ "code": read(&made)["code"] }).to_string();
    let (status, opened) = with(&host, "/v1/open", "", &given);
    assert_eq!(status, 200, "the page of the session");
    let bearer = read(&opened)["token"].as_str().expect("a page").to_owned();
    let of_the_page = format!("{host}Authorization: Bearer {bearer}\r\n");
    let mut n = 0;
    for cap in [
        serde_json::json!(900_000_000_000_u64),
        serde_json::Value::Null,
    ] {
        for (by, head) in [("the token", &daemon.head), ("a page", &of_the_page)] {
            n += 1;
            let place = serde_json::json!({ "kind": "run", "run": run });
            let body = serde_json::json!({ "place": place, "cap": cap, "unit": "money" });
            let id = format!("Hive-Command: 019af463-8f9b-7000-8000-0000000000{n:02x}\r\n");
            let (status, words) = with(head, "/v1/budgets", &id, &body.to_string());
            assert_eq!(status, 422, "{cap} by {by}: {words}");
            assert!(
                words.contains("does not know which process"),
                "{by}: {words}"
            );
        }
    }
    let (_, events) = daemon.ask("GET", "/v1/events?limit=100", "", "");
    assert!(
        events.contains("session.started"),
        "the log is read: {events}"
    );
    assert!(!events.contains("budget.set"), "none is set: {events}");
    daemon.stops();
}

/// A hub whose findings are the person's to read, with the setting steer as `steer`, where the hooks
/// of a session name the process `process`, which shows its environment as `shown` says, and the
/// session.
fn of_a_session(steer: bool, process: u32, shown: Shown) -> (Hubbed, Replies, SessionId) {
    let replies = Replies::default();
    let stand = Stand {
        replies: Arc::clone(&replies),
        the_persons: true,
    };
    let (hubbed, session) = with_a_session(steer, process, shown, Box::new(stand));
    (hubbed, replies, session)
}

/// Such a hub whose findings `serve` answers, and the session.
pub(super) fn with_a_session(
    steer: bool,
    process: u32,
    shown: Shown,
    serve: Box<dyn Serve>,
) -> (Hubbed, SessionId) {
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
    hubbed.hub.serving_in_place_of_the_server(serve);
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
    (hubbed, session)
}

/// Whether a daemon of this build serves `route` where its setting steer is as `steer` says: the server of phase 1,
/// or a crate that the daemon names. The contract has a route before a daemon serves it, and such a one is
/// `501 not_built` whoever sent it.
pub(super) fn is_served(route: &Route, steer: bool) -> bool {
    server::SERVES.contains(&route.resource)
        || crate::daemon::parts::serves()
            .iter()
            .any(|serve| serve.stands(steer) && serve.resources().contains(&route.resource))
}

/// The request that reads `path` with `headers`.
pub(super) fn read<'a>(path: &'a str, headers: &'a [(&'a str, &'a str)]) -> Asked<'a> {
    Asked {
        method: "GET",
        path,
        headers,
    }
}

/// Whose a read of what the person alone reads is, for everything that the system may say, with the
/// setting steer and without it: it is refused to a session, to a sender that shows no
/// environment while a session with more rights than the daemon runs, and to one that ended, does not say
/// what started it, or of which the question failed, since a child of it may read the answer, and to nobody
/// else. The
/// credential of a page is asked about never, and so is every read that a session is answered as well.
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
        // The rest of the reads: `reads.rs` goes over each route of the contract.
        for id in TOLD_TO_A_SESSION
            .iter()
            .filter(|id| **id != "findings.list")
        {
            let Some(route) = ROUTES.iter().find(|route| route.id == *id) else {
                assert!(TO_COME.contains(id), "{id} is no route of the contract");
                continue;
            };
            let path = route.example_path();
            let asks = hub.asks_whose(&read(&path, &of_the_token), b"").is_some();
            assert!(!asks, "{id}, {case}");
        }
        let refused = |whose| {
            let answer = hub.not_the_persons(&token, b"", whose)?;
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
                "or that program ended, so it may be a session's. Run the command again",
            ),
            (Untold::Bare, "with the command hive in a terminal"),
        ] {
            let words = refused(Whose::Untold(why)).expect("it is refused");
            assert!(words.contains(says), "{why:?}, {case}: {words}");
        }
        for why in whys {
            let words = refused(Whose::Untold(why));
            let taken = why == Untold::Refused && holder::REFUSED_MAY_BE_ELSEWHERE;
            assert_eq!(words.is_none(), taken, "{why:?}, {case}");
            assert!(
                words.is_none_or(|words| words.contains("Run the command again")),
                "{why:?}"
            );
            let names = Around::Names(7);
            for around in [Around::Silent, names, Around::Empty, Around::Unread] {
                let words = refused(Whose::Unplaced(why, around));
                let unread = matches!(around, Around::Empty | Around::Unread);
                let may_be = unread && shown == Shown::Closed;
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

/// Who sent a request to a route that asks, with either credential and whatever the setting steer says:
/// nobody is refused, the agent of a session is known by its process, and the person where no session
/// can have sent it. While a live session is not known the person is not, and an agent still is. A page that
/// a process of a session holds makes neither. Every other route is told nothing, and nobody asks the system
/// about it.
#[test]
fn a_route_that_asks_is_told_the_person_from_an_agent_and_from_nobody() {
    let host = format!("127.0.0.1:{PORT}");
    for (steer, shown) in [
        (false, Shown::Open),
        (true, Shown::Open),
        (false, Shown::Closed),
    ] {
        let (mut hubbed, session) = with_a_session(steer, 41, shown, Box::<Tells>::default());
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        let of_the_token = [("Host", host.as_str()), ("Authorization", token.as_str())];
        let of_the_page = [("Host", host.as_str()), ("Authorization", page.as_str())];
        let agent = Sender::Agent { session };
        let person = Sender::Person;
        let of_a_page = Sender::Unknown(Unsure::PageOfASession(session, 41));
        let untold = Sender::Unknown(Unsure::Untold);
        let may_be = if shown == Shown::Closed {
            Sender::Unknown(Unsure::MayBeOfASession(session, 41))
        } else {
            Sender::Person
        };
        let why = Untold::Gone;
        for known in [true, false] {
            let mut in_the_way = None;
            if !known {
                // The hooks of these two name no process.
                for name in ["not-known", "nor-this"] {
                    let start = session_start(name);
                    let started =
                        hubbed.ask("POST", "/hooks/claude-code", &token, &[], start.as_bytes());
                    assert_eq!(started.status, 200);
                }
                let asked = read(ROUTE, &of_the_token);
                let sent = hubbed.hub.sender(&asked, Whose::NoSession);
                let Sender::Unknown(Unsure::Unheld(sessions, learns)) = &sent else {
                    panic!("a session that is not known stands in the way: {sent:?}");
                };
                assert_eq!(*learns, Learns::ByUse);
                // The records of an importer that runs tell of a process on Windows alone.
                hubbed.hub.importing("claude-code", true);
                let soon = if cfg!(windows) {
                    Learns::Soon
                } else {
                    Learns::ByUse
                };
                let still = Sender::Unknown(Unsure::Unheld(sessions.clone(), soon));
                assert_eq!(hubbed.hub.sender(&asked, Whose::NoSession), still);
                hubbed.hub.importing("claude-code", false);
                assert!(
                    sessions.len() == 2 && !sessions.contains(&session),
                    "each of them is named: {sessions:?}"
                );
                in_the_way = Some(sent);
            }
            // While a session is not known, it is said before anything else.
            let or = |sender: &Sender| in_the_way.clone().unwrap_or_else(|| sender.clone());
            let silent = Whose::Unplaced(why, Around::Silent);
            let unread = Whose::Unplaced(why, Around::Unread);
            let rows = [
                (
                    Whose::Session(session, 41),
                    agent.clone(),
                    of_a_page.clone(),
                ),
                (Whose::NoSession, or(&person), or(&person)),
                // By a page alone a browser of another machine may have sent it, where the look says that much.
                (Whose::Untold(why), untold.clone(), untold.clone()),
                (
                    Whose::Untold(Untold::Hidden),
                    untold.clone(),
                    person.clone(),
                ),
                (
                    Whose::Untold(Untold::AnotherUsers),
                    untold.clone(),
                    may_be.clone(),
                ),
                (silent, or(&person), or(&person)),
                (unread, or(&may_be), or(&may_be)),
            ];
            let hub = &hubbed.hub;
            for (whose, by_the_token, by_a_page) in rows {
                let case = format!("{whose:?}, known {known}, steer {steer}, {shown:?}");
                let (token, page) = (&of_the_token, &of_the_page);
                for (method, path, headers, expected) in [
                    ("GET", ROUTE, token, &by_the_token),
                    ("GET", ROUTE, page, &by_a_page),
                    ("POST", COMMAND, token, &by_the_token),
                    ("POST", COMMAND, page, &by_a_page),
                ] {
                    let asked = Asked {
                        method,
                        path,
                        headers,
                    };
                    let harnesses = hub.asks_whose(&asked, b"").expect("it is asked about");
                    assert_eq!(harnesses[0].0, session, "{case}");
                    assert!(hub.not_the_persons(&asked, b"", whose).is_none(), "{case}");
                    assert_eq!(&hub.sender(&asked, whose), expected, "{case}");
                }
            }
            for path in ["/v1/runs", "/v1/installation"] {
                let asked = read(path, &of_the_token);
                assert!(hub.asks_whose(&asked, b"").is_none(), "{path}");
                assert_eq!(hub.sender(&asked, Whose::NoSession), UNASKED, "{path}");
            }
        }
        let request = Request {
            method: "GET",
            path: ROUTE,
            query: "",
            headers: &of_the_token,
            body: b"",
        };
        for sender in [&person, &agent, &untold] {
            let answer = hubbed.hub.handle_of(&request, sender);
            assert_eq!(answer.body, told(sender).into_bytes());
        }
        assert_eq!(
            hubbed.hub.handle(&request).body,
            told(&UNASKED).into_bytes(),
            "nobody is the person unasked"
        );
    }
}

/// Whose a read of the route `id` with the token is, as the daemon serves that route: a terminal of the
/// person reads, also one whose starter ended, and so does a program of another user. A sender that the system
/// does not name since it ended is refused, as a session may have left the connection to a child, and so are one
/// that hides below a session and one of which the question failed. The page of the person is not asked about.
fn a_terminal_reads_and_what_ended_does_not(id: &str) {
    let mut routes = ROUTES.iter();
    let route = routes.find(|route| route.id == id).expect("a route");
    let (path, host) = (route.example_path(), format!("127.0.0.1:{PORT}"));
    for steer in [false, true] {
        let (mut hubbed, _, known) = of_a_session(steer, 41, Shown::Open);
        hubbed.hub.serving_resource(Box::new(TranscriptServe));
        let of = |credential| [("Host", host.as_str()), ("Authorization", credential)];
        let (token, page) = (of(hubbed.token.as_str()), of(hubbed.page.as_str()));
        let (token, page) = (read(&path, &token), read(&path, &page));
        assert!(
            hubbed.hub.asks_whose(&token, b"").is_some(),
            "{id}, steer {steer}"
        );
        assert!(
            hubbed.hub.asks_whose(&page, b"").is_none(),
            "{id}, steer {steer}"
        );
        for why in [
            Untold::Gone,
            Untold::Unanswered,
            Untold::HiddenBelow(known, 41),
        ] {
            let refused = hubbed.hub.not_the_persons(&token, b"", Whose::Untold(why));
            let refused = refused.unwrap_or_else(|| panic!("{id} is read by a sender: {why:?}"));
            let words = String::from_utf8_lossy(&refused.body).into_owned();
            assert_eq!(refused.status, 403, "{id}, {why:?}: {words}");
            let below = matches!(why, Untold::HiddenBelow(..));
            let says = if below {
                "the process 41"
            } else {
                "Run the command again"
            };
            assert!(words.contains(says), "{id}, {why:?}: {words}");
        }
        for whose in [
            Whose::NoSession,
            Whose::Unplaced(Untold::Gone, Around::Silent),
            Whose::Untold(Untold::AnotherUsers),
        ] {
            assert!(
                hubbed.hub.not_the_persons(&token, b"", whose).is_none(),
                "{id}, {whose:?}"
            );
        }
    }
}

#[test]
fn a_page_of_a_transcript_is_read_by_a_terminal_and_not_by_what_ended() {
    a_terminal_reads_and_what_ended_does_not("transcripts.get");
}

#[test]
fn the_live_stream_of_a_transcript_is_read_by_a_terminal_and_not_by_what_ended() {
    a_terminal_reads_and_what_ended_does_not("transcripts.live");
}

#[test]
fn the_titles_are_read_by_a_terminal_and_not_by_what_ended() {
    a_terminal_reads_and_what_ended_does_not("titles.list");
}

/// Over real connections a program of the person that belongs to no session reads what the person alone reads,
/// and so does one that it started. Once that one ended, the system names nobody and the read is refused, with
/// the word to run the command again.
#[test]
fn a_terminal_of_the_person_reads_a_conversation_over_the_socket() {
    let (hubbed, replies, _) = of_a_session(false, 41, Shown::Open);
    let (token, hub) = (hubbed.token.clone(), Arc::new(Mutex::new(hubbed.hub)));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let mut listening = Listening {
            listener: Some(listener.expect("a port that the system gives")),
            next: None,
            bounds: Bounds::DAEMON,
            connections: Arc::default(),
        };
        let address = listening.local_addr().expect("the address of the listener");
        let ((own, _), client) =
            tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
        let client = client.expect("a connection of the test");
        let mut child = child_that_connects(address.port(), None);
        let (below, _) = listening.accept().await;
        for taken in [&own, &below] {
            lock(&replies).push_back(Reply::Aside(Aside::new(|| named("whole"))));
            let (status, words) = reads_with(&hub, &token, taken).await;
            assert_eq!(status, 200, "{words}");
            assert!(words.contains("whole"), "{words}");
        }
        child.kill().expect("the program ends");
        child.wait().expect("the program ended");
        // macOS does not tell an end that nobody holds from one that it does not show. It names a child that
        // holds the end, so nobody is there to read the answer.
        if !cfg!(target_os = "macos") {
            let (status, words) = reads_with(&hub, &token, &below).await;
            assert_eq!(status, 403, "{words}");
            assert!(words.contains("Run the command again"), "{words}");
        }
        drop((client, own, below));
    });
}

/// The answer to a read of [`ROUTE`] with the credential `token` over the connection `taken`.
async fn reads_with<S>(hub: &Arc<Mutex<Hub<S>>>, token: &str, taken: &Paced) -> (u16, String)
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let mut request = axum::http::Request::builder()
        .uri(ROUTE)
        .header("Host", format!("127.0.0.1:{PORT}"))
        .header("Authorization", token)
        .body(Body::empty())
        .expect("a request");
    let ends = ConnectInfo(taken.pace.clone());
    request.extensions_mut().insert(ends);
    let proof = ProofKey::from_bytes([3; 32]);
    let served = answer(hub, &proof, &Stop::default(), &None, ruling(), request).await;
    let status = served.status().as_u16();
    let body = axum::body::to_bytes(served.into_body(), usize::MAX)
        .await
        .expect("the body of the answer");
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// The requests that the socket asks about are those for what only the person does or reads, told by
/// their route alone: the way to a page, the command that sets a budget, the decision of a proposal, the two on
/// the order of the accounts, the yes to lost events and what is the person's to read whatever the setting steer says, and an answer, a confirmation and the commands on a
/// session where they do something. The reads are held by `reads.rs`, but the one that the stand says is
/// the person's.
#[test]
fn the_door_tells_by_the_route_what_only_the_person_does() {
    let host = format!("127.0.0.1:{PORT}");
    let always = [
        "account-order.set",
        "account-order.skip",
        "budgets.set",
        "codes.make",
        "findings.list",
        "open.redeem",
        "proposals.decide",
        "unknown-events.accept",
    ];
    let steered = [
        "agents.rotate",
        "inbox.answer",
        "inbox.defer",
        "inbox.rules.confirm",
        "project-moves.confirm",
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
        let mut asked_about: Vec<_> = (ROUTES.iter())
            .filter(|route| route.method != Method::Get || route.id == "findings.list")
            .filter(|route| {
                let path = route.example_path();
                let asked = Asked {
                    method: route.method.name(),
                    path: &path,
                    headers: sent(route.id),
                };
                let passed = admit(hubbed.hub.door(), &asked);
                passed.is_ok_and(|passed| hubbed.hub.for_the_person(&passed))
            })
            .map(|route| route.id)
            .collect();
        asked_about.sort_unstable();
        // What the setting does not hang on is asked about once a daemon serves it.
        let is_here = |id: &&&str| {
            let mut routes = ROUTES.iter();
            routes.any(|route| route.id == **id && is_served(route, steer))
        };
        let always = always.iter().filter(is_here);
        let steered = steered.iter().filter(|_| steer);
        let held = always.chain(steered).copied();
        let mut held: Vec<_> = held.filter(in_the_contract).collect();
        held.sort_unstable();
        assert_eq!(asked_about, held, "steer {steer}");
    }
    // The commands that the door asks nobody about. One that joins the contract stands here or in the list above,
    // by a decision and not by its silence, or this test is red: `Hub::persons` lets one that it does not name
    // through as the person's. The one that confirms a template is the person's, and a request that has a daemon
    // serve it moves it to the list above. The commands of the
    // vault say what `hive secrets` did already, and a use of a secret is judged by its grant. The commands of the
    // tasks that Hive keeps and that of a message are an agent's as well as the person's. No daemon serves them
    // yet, so each is `501 not_built`, that of a message refused while steer is off, and all are done in nobody's
    // name. The request that has a daemon serve them has their routes ask who sent each
    // (`Serve::asks_sender`), and says so here.
    // None may before a session can no more be told as the person
    // (`no_route_asks_who_sent_a_request_while_a_session_can_be_told_as_the_person`).
    let not_asked_about = [
        "kept-tasks.change",
        "kept-tasks.create",
        "kept-tasks.tick",
        "kept-tasks.untick",
        "messages.send",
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
        .chain(&[
            "account-order.set",
            "account-order.skip",
            "budgets.set",
            "codes.make",
            "open.redeem",
            "proposals.decide",
            "unknown-events.accept",
        ])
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

/// Any live session may have sent a command on the order of the accounts, so a terminal is refused both while the
/// watch knows no process of one of them, whatever the setting steer says. A page of the person takes them then
/// too, but from a session that is known. While no part serves them nobody is asked about them.
#[test]
fn the_order_of_the_accounts_is_refused_to_a_terminal_while_a_live_session_is_not_known() {
    let host = format!("127.0.0.1:{PORT}");
    let paths = ["/v1/account-order/skips", "/v1/account-order"];
    let of_a_part = crate::daemon::parts::serves()
        .iter()
        .any(|serve| serve.resources().contains(&Resource::AccountOrder));
    for steer in [true, false] {
        let (mut hubbed, _, known) = of_a_session(steer, 41, Shown::Open);
        let refused = |hubbed: &Hubbed, path: &str, credential: &str, whose: Whose| {
            let asked = Asked {
                method: "POST",
                path,
                headers: &[("Host", host.as_str()), ("Authorization", credential)],
            };
            let answer = hubbed.hub.not_the_persons(&asked, b"{}", whose);
            answer.map(|answer| answer.status)
        };
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        for path in paths {
            let of_a_session = refused(&hubbed, path, &token, Whose::Session(known, 41));
            assert_eq!(of_a_session, of_a_part.then_some(422), "{path}");
        }
        hubbed.hub.serving_resource(Box::new(Orders));
        for path in paths {
            let of_a_session = refused(&hubbed, path, &token, Whose::Session(known, 41));
            assert_eq!(of_a_session, Some(422), "{path}");
            let by_nobody = refused(&hubbed, path, &token, Whose::NoSession);
            assert_eq!(by_nobody, None, "{path}");
        }
        let start = session_start("names-no-process");
        let started = hubbed.ask("POST", "/hooks/claude-code", &token, &[], start.as_bytes());
        assert_eq!(started.status, 200);
        for path in paths {
            for (credential, whose, status) in [
                (&token, Whose::NoSession, Some(422)),
                (&page, Whose::NoSession, None),
                (&page, Whose::Session(known, 41), Some(422)),
            ] {
                let answered = refused(&hubbed, path, credential, whose);
                assert_eq!(answered, status, "{path}, steer {steer}, {whose:?}");
            }
        }
    }
}

/// No part of a started daemon has a route that asks who sent a request, with the setting steer off and on. The
/// parts are started as the daemon starts them, as some hand the hub what serves their commands. What an agent sends
/// can still be told as the person's: by deliberate tricks, by a Chromium on Linux and the programs of macOS itself
/// that a session left in the background, by what another harness than Claude Code starts, and in the other ways that
/// stand among the limits of a name (`inbox/sender.rs`, Who sent it). The first request that has a route ask takes this test out, once those limits
/// are borne for it.
#[test]
fn no_route_asks_who_sent_a_request_while_a_session_can_be_told_as_the_person() {
    let home = TestHome::new("asks-nobody").expect("a home of the test");
    let started = started(&home);
    let (diagnostics, _said) = Diagnostics::new();
    let stands: Stands = Arc::new(|| true);
    let mut parts = started_parts(
        home.folder(),
        &stands,
        (None, None),
        &diagnostics,
        9,
        &started.hub,
        WAIT,
    )
    .expect("the parts start");
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let headers = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
    for steer in [false, true] {
        let mut passed = 0;
        let mut hub = lock(&started.hub);
        if steer {
            hub.steered();
        }
        for route in ROUTES {
            let path = route.example_path();
            let asked = Asked {
                method: route.method.name(),
                path: &path,
                headers: &headers,
            };
            let Ok(reached) = admit(hub.door(), &asked) else {
                continue;
            };
            passed += 1;
            assert!(
                !hub.asks_sender(&reached.reach()),
                "{} asks who sent a request. The first route that does takes this test out, once the limits of a name are borne for it (`Serve::asks_sender`)",
                route.id
            );
        }
        assert!(passed > ROUTES.len() / 2, "the door lets {passed} through");
    }
    for part in parts.iter_mut().rev() {
        part.stop();
    }
    drop(parts);
    closed(started.running).expect("the store closes");
}

/// The program of the tests of `holder.rs` that connects to the port `port` of the loopback address,
/// a child of this process, and holds the connection until it is closed. Its environment names the harness
/// `below` as the one below which it was started, or none.
pub(super) fn child_that_connects(port: u16, below: Option<u32>) -> Child {
    let named = below.map(|id| ("CLAUDE_PID", id.to_string()));
    Program::new(std::env::current_exe().expect("the test knows its program"))
        .args(["daemon::holder::tests::system::helper", "--exact"])
        .args(["--ignored", "--nocapture", "--quiet"])
        .env("HIVE_HOLDER_HELPER", format!("connects:{port}"))
        // The tests may run below a harness themselves.
        .env_remove("CLAUDE_PID")
        .envs(named)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the helper does not start: {why}"))
}

/// A program of a session that sends an answer or a confirmation of the standing rules, which that session
/// may have written, with the credential of a page is refused as that session's
/// while it runs. Where it ends at once, the system names nobody that sent the answer, and it is refused all
/// the same: the credential alone makes nobody the person. The person's own program is taken.
#[test]
fn a_program_of_a_session_that_sends_with_the_credential_of_a_page_and_ends_is_not_the_person() {
    let mine = std::process::id().to_string();
    let hub =
        |process: &str| crate::daemon::hub::inboxed::asked_on_a_socket(Some(process), false, false);
    let (of_mine, of_another) = (hub(&mine), hub("41"));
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
        let sends = child.insert(child_that_connects(address.port(), None));
        let (below, _) = listening.accept().await;
        let (hubbed, item) = of_mine;
        let (page, mine) = (hubbed.page.clone(), Arc::new(Mutex::new(hubbed.hub)));
        let answers = |item| (format!("/v1/inbox/{item}/answer"), r#"{"choice":0}"#);
        let sent = [answers(item), ("/v1/inbox/rules/confirm".to_owned(), "{}")];
        for sent in &sent {
            let (status, words) = sends_with(&mine, &page, sent, &below).await;
            assert_eq!(status, 422, "{sent:?} while it runs: {words}");
            assert!(words.contains("a process of a session"), "{words}");
        }
        sends.kill().expect("the program ends");
        sends.wait().expect("the program ended");
        for sent in &sent {
            let (status, words) = sends_with(&mine, &page, sent, &below).await;
            assert_eq!(status, 422, "{sent:?} once it ended: {words}");
            assert!(!words.contains("a process of a session"), "{words}");
            assert!(
                words.contains("which program sent"),
                "{sent:?} is refused for its sender: {words}"
            );
        }
        let (hubbed, item) = of_another;
        let (page, another) = (hubbed.page.clone(), Arc::new(Mutex::new(hubbed.hub)));
        let (status, words) = sends_with(&another, &page, &answers(item), &own).await;
        assert_eq!(status, 202, "the person's own program: {words}");
        drop((client, own, below));
    });
}

/// What the daemon says to a command with this path and body and the credential `page` over the connection
/// `taken`.
async fn sends_with<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    page: &str,
    (path, body): &(String, &'static str),
    taken: &Paced,
) -> (u16, String)
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri(path)
        .header("Host", format!("127.0.0.1:{PORT}"))
        .header("Authorization", page)
        .header("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1")
        .body(Body::from(*body))
        .expect("a request");
    let ends = ConnectInfo(taken.pace.clone());
    request.extensions_mut().insert(ends);
    let proof = ProofKey::from_bytes([3; 32]);
    let served = answer(hub, &proof, &Stop::default(), &None, ruling(), request).await;
    let status = served.status().as_u16();
    let body = axum::body::to_bytes(served.into_body(), usize::MAX)
        .await
        .expect("the body of the answer");
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// A read of what the person alone reads that comes over a connection of a session's harness, or of a
/// process below it, is refused before the resource is asked, with the setting steer and without it.
/// The page and a process outside the session are answered. A connection that the system does not name is
/// refused with the word to run the command again.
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
        child = Some(child_that_connects(address.port(), None));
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
                let refused = bearer == &token && (of_mine || taken.is_none());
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
                    let named = match taken {
                        Some(_) => format!("the process {mine}, which runs the session {session}"),
                        None => "Run the command again".to_owned(),
                    };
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

/// A request that a program sends which a harness started that no hook named is nobody's on a route that asks,
/// over its connection, and one of a program that no harness started is the person's.
#[test]
fn a_program_of_a_harness_that_no_session_names_is_nobody_over_its_connection() {
    let harness = crate::daemon::harness::testing::Claude::start();
    // No session runs here. Beside one the climb goes on past this process, and whoever runs the tests may do so
    // in a session of their own.
    let mut hubbed = hub_with(7, |parts, token| {
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    (hubbed.hub).serving_in_place_of_the_server(Box::<Tells>::default());
    let token = hubbed.token.clone();
    let hub = Arc::new(Mutex::new(hubbed.hub));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    for (below, expected) in [
        (None, Sender::Person),
        (
            Some(harness.id()),
            Sender::Unknown(Unsure::BelowAHarness(harness.id())),
        ),
    ] {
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
            child = Some(child_that_connects(address.port(), below));
            let (taken, _) = listening.accept().await;
            let mut request = axum::http::Request::builder()
                .method("GET")
                .uri(ROUTE)
                .header("Host", format!("127.0.0.1:{PORT}"))
                .header("Authorization", &token)
                .body(Body::empty())
                .expect("a request");
            request
                .extensions_mut()
                .insert(ConnectInfo(taken.pace.clone()));
            let proof = ProofKey::from_bytes([3; 32]);
            let served = answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
            assert_eq!(served.status().as_u16(), 200, "{below:?}");
            let words = axum::body::to_bytes(served.into_body(), usize::MAX)
                .await
                .expect("the body of the answer");
            let words = String::from_utf8_lossy(&words).into_owned();
            assert_eq!(words, told(&expected), "{below:?}");
        });
        let mut child = child.expect("the child started");
        let ended = comes(|| !matches!(child.try_wait(), Ok(None)));
        if !ended {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(ended, "the child ends once its connection closed");
    }
}

/// The socket asks the system whose a turn of the setting steer is, on and off, while the setting is
/// off: once this process is named as the harness of a session, its own connection turns nothing. Before
/// that it is taken for the person's.
#[test]
fn a_process_of_a_session_turns_steer_over_no_connection() {
    let daemon = Daemon::start(Bounds::DAEMON, false);
    lock(&daemon.hub).watch_with(Arc::new(Mine(Shown::Open)));
    let turns = [paths::STEER_ON, paths::STEER_OFF];
    for path in turns {
        let (status, body) = daemon.ask("POST", path, "", "");
        assert_eq!(status, 200, "{path} of the person: {body}");
    }
    let mine = std::process::id();
    let named = format!("{HARNESS_PROCESS}: {mine}\r\nContent-Type: application/json\r\n");
    let start = session_start("mine");
    let (status, body) = daemon.ask("POST", "/hooks/claude-code", &named, &start);
    assert_eq!(status, 200, "{body}");
    for path in turns {
        let (status, body) = daemon.ask("POST", path, "", "");
        assert_eq!(status, 422, "{path} of a session: {body}");
        assert!(
            body.contains("only the person turns steer"),
            "{path}: {body}"
        );
        assert!(
            body.contains(&format!("the process {mine}")),
            "{path}: {body}"
        );
    }
    let (status, body) = daemon.ask("GET", paths::STEER, "", "");
    assert_eq!(
        status, 200,
        "how it stands is not the person's alone to ask: {body}"
    );
    daemon.stops();
}
