//! An answer given in one surface shows in the others within a second: the hub of a daemon with the
//! setting steer on, whose socket the test serves, an item of the inbox that a session raised, and
//! the surfaces as a person runs them. The command line is `hive answer` and `hive inbox`, whole.
//! The terminal UI is its cockpit with its own loader, caller and connection of the live stream,
//! which the test drives by hand, so the time that it takes is that of the clock of the cockpit
//! alone. The page of the browser is what it sends, an answer with the credential of a page; that a
//! page shows an answer in time is held where it is drawn (`ui/tests/steer/second.test.ts`).
//!
//! The hub is the daemon's own, with the inbox that it serves: what an answer does, whom it takes one from
//! and what it writes is not the test's. No daemon of this build turns the setting on, so the socket is the
//! test's own. It hands each request to the hub as it came, and drives the live stream as the daemon
//! does (`crate::daemon::live`): the growth of the log wakes it.

use std::io::Write as _;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_adapter::{
    Adapter, Control, Cx, Declaration, Input as Said, ObserveError, Observed, Tested,
};
use hive_api::contract::door::Token;
use hive_api::contract::live::{ALIVE_AFTER_MS, EventItem, EventPage};
use hive_core::clock::SimulatedClock;
use hive_core::event::permission::Requested;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, EventKey, KindName, Source};
use hive_core::id::ExternalId;
use hive_core::time::{self, Timestamp};
use hive_rules::contract::{Answer, Point};
use hive_testkit::runner::home::Home;
use hive_tui::cockpit::inputs::{self, Inputs, Post};
use hive_tui::cockpit::{Cockpit, Effect, Input, SETTLE_MS};
use hive_tui::draw::{Screen as _, TextScreen};
use hive_tui::live;
use hive_tui::load::{self, Loaded};
use hive_tui::page::Need;
use hive_tui::view::keys::Key;
use serde_json::{Value, json};

use super::hub::{Taken, api_file, take, write};
use crate::cli::events::testing::ran;
use crate::cli::tui::api::Asker;
use crate::cli::tui::stream::Stream;
use crate::daemon::home::write_api_file;
use crate::daemon::hub::closer::Closer;
use crate::daemon::hub::testing::{PORT, hub_with};
use crate::daemon::hub::{Given, Hub, Request, Served};
use crate::daemon::live::{Feeding, Live, OwnReader};
use crate::daemon::stamp::STAMP;
use crate::sanitizer::HomeSanitizer;

/// How long the test waits for what comes at once, before it fails. A stream looks at the log again
/// after a silence of [`ALIVE_AFTER_MS`], so a longer wait would take a growth that woke nothing.
const WAIT: Duration = Duration::from_millis(ALIVE_AFTER_MS - 5_000);

/// The most that an answer takes to show, by the clock of the surface that shows it.
const SECOND_MS: u64 = 1000;

/// The time of the hub, and of the cockpit as it starts, in milliseconds since the epoch.
const T0: u64 = 1_893_484_800_000;

fn at(ms: u64) -> Timestamp {
    Timestamp::from_unix_millis(i64::try_from(T0 + ms).expect("a time")).expect("a time")
}

/// What keeps the log of the hub of a test. The surfaces and the test read that log through the API.
trait Keeps: OwnReader<Reader: Send + Sync> + Send + 'static {}

impl<K: OwnReader<Reader: Send + Sync> + Send + 'static> Keeps for K {}

/// The call that the session of the tests asks the person for.
const CALL: &str = "toolu_01";

/// The adapter of the tests of the daemon, for a session that Hive launched. Such a session asks for a
/// permission on its stream, by the id of the call, and the answer goes back there. So the request that
/// a hook gives here is written as one of the stream.
struct OnItsStream(Closer);

impl Adapter for OnItsStream {
    fn declaration(&self) -> &Declaration {
        self.0.declaration()
    }

    fn observe(&self, input: Said<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        let mut observed = self.0.observe(input, cx)?;
        for event in &mut observed.events {
            let mut fields = event.clone().into_fields();
            let Data::PermissionRequested(requested) = &mut fields.data else {
                continue;
            };
            let call = ExternalId::from_reported(CALL).expect("an id");
            requested.harness_id = Some(call.clone());
            fields.id = EventId::derived(&EventKey {
                session: fields.session.expect("a request has a session"),
                kind: KindName::of::<Requested>(),
                harness_id: call,
            });
            fields.source = Source::LaunchStream;
            for asked in &mut observed.asked {
                asked.request = fields.id;
            }
            *event = Event::new(fields).expect("an event");
        }
        Ok(observed)
    }

    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
        self.0.reply(point, answer, tested)
    }

    fn control(&self) -> Option<&dyn Control> {
        self.0.control()
    }
}

/// The hub of the daemon, with the setting steer on, and the bearers of a client.
struct Daemon<K: Keeps> {
    hub: Arc<Mutex<Hub<K>>>,
    token: String,
    page: String,
    port: u16,
    stops: Arc<AtomicBool>,
    socket: Option<JoinHandle<()>>,
}

/// The daemon of `home` whose one session waits for a permission. The words of the call pass the sanitizer of
/// a home without a vault, so the item shows the call whole and offers to let it run.
fn daemon(home: &Path) -> Daemon<impl Keeps> {
    let sanitizer = HomeSanitizer::of(home, Arc::new(SimulatedClock::new(at(0))));
    sanitizer.ready();
    let hubbed = hub_with(7, |mut parts, token: Token| {
        parts.adapters = vec![Arc::new(OnItsStream(Closer::new()))];
        parts.door.steer = true;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                sanitizer: Some(Arc::new(sanitizer)),
                ..Given::default()
            },
        )
    });
    Daemon::start(home, hubbed.hub, hubbed.token, hubbed.page)
}

impl<K: Keeps> Daemon<K> {
    /// The daemon of `home` with this hub, and the bearers of a program and of a page.
    fn start(home: &Path, hub: Hub<K>, token: String, page: String) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the loopback");
        let port = listener.local_addr().expect("an address").port();
        let mut daemon = Self {
            hub: Arc::new(Mutex::new(hub)),
            token,
            page,
            port,
            stops: Arc::default(),
            socket: None,
        };
        daemon.asks();
        write_api_file(home, &api_file(port)).expect("api.json is written");
        let (hub, stops) = (Arc::clone(&daemon.hub), Arc::clone(&daemon.stops));
        daemon.socket = Some(thread::spawn(move || {
            let mut open = Vec::new();
            for stream in listener.incoming() {
                if stops.load(Ordering::SeqCst) {
                    break;
                }
                let (hub, stream) = (Arc::clone(&hub), stream.expect("the client connects"));
                open.push(thread::spawn(move || serve(&hub, stream)));
            }
            for connection in open {
                connection.join().expect("the connection ends");
            }
        }));
        daemon
    }

    /// The answer of the hub to a request, by its status and its body.
    fn ask(&self, method: &str, target: &str, more: &[(&str, &str)], body: &[u8]) -> (u16, String) {
        let host = format!("127.0.0.1:{PORT}");
        let mut headers = vec![("Host", host.as_str())];
        headers.extend_from_slice(more);
        let mut hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let answer = hub.handle(&Request {
            method,
            path: target,
            query: "",
            headers: &headers,
            body,
        });
        (
            answer.status,
            String::from_utf8(answer.body).expect("a text"),
        )
    }

    /// The hooks of a session that Hive launched, which asks the person for the permission of a call on
    /// its stream ([`OnItsStream`]). An answer reaches such a session, so every surface offers one.
    fn asks(&self) {
        self.hook(1, "s1", "SessionStart", r#","source":"startup""#);
        self.launched();
        let call = format!(r#","tool_name":"Bash","tool_use_id":"{CALL}","tool_input":{{}}"#);
        self.hook(2, "s1", "PreToolUse", &call);
        let request = r#","tool_name":"Bash","tool_input":{}"#;
        self.hook(3, "s1", "PermissionRequest", request);
    }

    /// Writes that Hive launched the one session of the log, as the part that launches one does.
    fn launched(&self) {
        let headers = [("Authorization", self.token.as_str())];
        let (status, said) = self.ask("GET", "/v1/events", &headers, b"");
        assert_eq!(status, 200, "{said}");
        let page: EventPage = serde_json::from_str(&said).expect("a page of the events");
        let started = (page.items.iter())
            .filter_map(|item| match item {
                EventItem::Read { event, .. } => serde_json::from_str(event.as_str()).ok(),
                _ => None,
            })
            .find(|event: &Value| event["kind"] == "session.started")
            .expect("the session started");
        let launched = Event::new(EventFields {
            id: EventId::new(at(0), [40; 10]),
            at: at(0),
            node: serde_json::from_value(started["node"].clone()).expect("a node"),
            source: Source::Hive,
            run: serde_json::from_value(started["run"].clone()).expect("a run"),
            agent: serde_json::from_value(started["agent"].clone()).expect("an agent"),
            session: serde_json::from_value(started["session"].clone()).expect("a session"),
            turn: None,
            actor: None,
            data: Data::SessionLaunched(Launched {
                rotation: None,
                carry: None,
                continues: None,
            }),
        })
        .expect("an event");
        let text = serde_json::to_string(&launched).expect("a text");
        let mut hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(hub.grow(vec![text]).is_ok(), "the log takes the launch");
    }

    /// One more session starts, which asks nothing, so that the log grows and no item changes.
    fn grows(&self) {
        self.hook(4, "s2", "SessionStart", r#","source":"startup""#);
    }

    /// A hook of a session, with the members of `more`.
    fn hook(&self, seed: u8, session: &str, point: &str, more: &str) {
        let input = format!(
            r#"{{"hook_event_name":"{point}","session_id":"{session}","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
        );
        let stamp = format!("{}.{}", T0, format!("{seed:02x}").repeat(16));
        let headers = [("Authorization", self.token.as_str()), (STAMP, &stamp)];
        let (status, said) = self.ask("POST", "/hooks/claude-code", &headers, input.as_bytes());
        assert_eq!(status, 200, "{point}: {said}");
    }

    /// The items of the inbox that wait for the person, as the API lists them.
    fn open(&self) -> Vec<Value> {
        let headers = [("Authorization", self.token.as_str())];
        let (status, said) = self.ask("GET", "/v1/inbox", &headers, b"");
        assert_eq!(status, 200, "{said}");
        let mut page: Value = serde_json::from_str(&said).expect("a page");
        let Value::Array(items) = page["items"].take() else {
            panic!("a page holds its items: {said}");
        };
        items
            .into_iter()
            .filter(|item| item["answer"].is_null())
            .collect()
    }
}

impl<K: Keeps> Drop for Daemon<K> {
    /// Ends the live streams, then the socket.
    fn drop(&mut self) {
        let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub.ending().end();
        drop(hub);
        self.stops.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        let ended = self.socket.take().map(JoinHandle::join);
        if !thread::panicking() {
            assert!(matches!(ended, Some(Ok(()))), "the socket ends");
        }
    }
}

/// Serves one connection: one request, whole or as the live stream.
fn serve(hub: &Arc<Mutex<Hub<impl Keeps>>>, mut stream: TcpStream) {
    let Some(Taken {
        method,
        target,
        headers,
        body,
        proven,
    }) = take(&mut stream)
    else {
        return;
    };
    let host = format!("127.0.0.1:{PORT}");
    let mut given: Vec<(&str, &str)> = vec![("Host", &host)];
    given.extend(
        headers
            .iter()
            .filter(|(name, _)| !name.eq_ignore_ascii_case("Host"))
            .map(|(name, value)| (name.as_str(), value.as_str())),
    );
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let request = Request {
        method: &method,
        path,
        query,
        headers: &given,
        body: &body,
    };
    let mut held = hub.lock().unwrap_or_else(PoisonError::into_inner);
    // Every other route is answered whole.
    if path != "/v1/events/live" {
        let answer = held.handle(&request);
        drop(held);
        write(&mut stream, answer, &proven);
        return;
    }
    let Served::Stream(asked) = held.serve(&request) else {
        panic!("the live stream is served: {target}");
    };
    let (place, watch) = (held.place().expect("a place"), held.watch());
    let Ok(reader) = held.stream_reader() else {
        panic!("a stream has a reader of its own");
    };
    drop(held);
    let mut live = Live::new(
        asked,
        Arc::new(Feeding::new(Arc::clone(hub), reader)),
        watch,
        place,
    );
    let head = format!(
        "HTTP/1.1 200 OK\r\n{}: {proven}\r\nContent-Type: text/event-stream\r\n\r\n",
        hive_api::contract::proof::PROOF
    );
    stream.write_all(head.as_bytes()).expect("the head goes");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        // A client that left takes no frame, which ends the stream.
        while let Some(frame) = live.next_frame().await {
            if stream.write_all(frame.as_bytes()).is_err() {
                return;
            }
        }
    });
}

/// The terminal UI of a home, driven by hand: what the binary does on its threads happens here at
/// once, on the clock `now` of the test.
struct Terminal<'h> {
    home: &'h Path,
    cockpit: Cockpit,
    asker: Asker,
    loaded: Option<Loaded>,
    /// How often it loaded the page.
    loads: u32,
    channel: (Post, Inputs),
    stream: Option<Stream>,
    screen: TextScreen,
    now: Timestamp,
}

impl<'h> Terminal<'h> {
    /// A terminal that shows the page, and has the live stream up to the newest event.
    fn open(home: &'h Path) -> Self {
        let (cockpit, first) = Cockpit::new(Default::default());
        let mut terminal = Self {
            home,
            cockpit,
            asker: Asker::new(home),
            loaded: None,
            loads: 0,
            channel: inputs::channel(),
            stream: None,
            screen: TextScreen::new(100, 40),
            now: at(0),
        };
        terminal.act(first);
        assert!(terminal.stream.is_some(), "the cockpit follows the stream");
        terminal.hears();
        terminal
    }

    /// Does what the cockpit asks, and what comes of it, until it asks nothing more.
    fn act(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Draw => {
                    let shown = self.cockpit.shown(hive_tui::EXTENSIONS);
                    let drawn = self.screen.draw(&shown).expect("a frame");
                    self.cockpit.drawn(self.now, drawn);
                }
                Effect::Load { stale, narrowing } => {
                    self.loads += 1;
                    let answer =
                        load::load(&mut self.asker, &narrowing, &stale, self.loaded.as_ref());
                    let loaded = answer.as_ref().expect("the daemon answers");
                    self.loaded = Some(loaded.clone());
                    if let Some(inbox) = load::inbox(&mut self.asker, &narrowing, &stale, loaded) {
                        self.on(Input::Inbox(Box::new(inbox)));
                    }
                    self.on(Input::Loaded(Box::new(answer)));
                }
                Effect::Stream {
                    connection,
                    narrowing,
                    after,
                    last,
                } => {
                    let target = live::target(&narrowing, Some(&after));
                    let (stream, reader) = Stream::open(self.home, &target, last.as_ref())
                        .unwrap_or_else(|why| panic!("the stream opens: {why:?}"));
                    stream.follow(reader, connection, self.channel.0.clone());
                    self.stream = Some(stream);
                }
                Effect::Ask(ask) => {
                    let answer = self.asker.call(&ask);
                    self.on(Input::Going {
                        what: ask.what.clone(),
                    });
                    self.on(Input::Answered {
                        what: ask.what,
                        answer,
                    });
                }
                Effect::Talk(_) | Effect::Read(..) => {
                    panic!("an answer opens no conversation and reads no route")
                }
                Effect::Remember(_) | Effect::Quit => {}
            }
        }
    }

    fn on(&mut self, input: Input) {
        let effects = self.cockpit.on(input, self.now);
        self.act(effects);
    }

    /// Takes the next news of the stream, which the daemon sent as its log grew.
    fn hears(&mut self) {
        let news = (self.channel.1)
            .recv_timeout(WAIT)
            .expect("the stream says that the log grew");
        self.on(news);
    }

    /// Presses a key after a rest of the keys, as a person does who reads.
    fn press(&mut self, key: Key) {
        self.lets(SETTLE_MS);
        self.on(Input::Key(key, self.now));
    }

    /// Lets the clock run on by `ms`, with what falls due on the way.
    fn lets(&mut self, ms: u64) {
        let until = after(self.now, ms);
        while let Some(due) = self.cockpit.next_due().filter(|due| *due <= until) {
            self.now = self.now.max(due);
            let effects = self.cockpit.due(self.now);
            self.act(effects);
        }
        self.now = until;
    }

    /// Whether the page asks the person for an answer to an item.
    fn asks(&self) -> bool {
        let page = self.cockpit.page().expect("a page");
        page.needs_you
            .iter()
            .any(|row| row.open && matches!(row.need, Need::Item(_)))
    }

    /// Loads the page now, as the log grew. What comes next then waits the whole gap between two
    /// loads, which is the longest that it can take.
    fn loads_now(&mut self, daemon: &Daemon<impl Keeps>) {
        let before = self.loads;
        daemon.grows();
        while self.loads == before {
            self.hears();
        }
    }

    /// How long it takes from now, by its own clock, until the page asks for no answer any more.
    fn takes(&mut self) -> u64 {
        let from = self.now;
        while self.asks() {
            self.hears();
            let due = self.cockpit.next_due().expect("a cockpit has a timer");
            let waits = due.since(self.now).map_or(0, time::Duration::as_millis);
            if self.asks() && waits <= SECOND_MS {
                self.lets(waits);
            }
        }
        self.now.since(from).map_or(0, time::Duration::as_millis)
    }
}

impl Drop for Terminal<'_> {
    fn drop(&mut self) {
        if let Some(stream) = self.stream.take() {
            stream.shut();
        }
    }
}

fn after(now: Timestamp, ms: u64) -> Timestamp {
    now.checked_add(time::Duration::from_millis(ms).expect("a span"))
        .expect("a time")
}

/// The item that waits, by its id, on a daemon, on the command line and in a terminal UI.
fn waits(daemon: &Daemon<impl Keeps>, home: &Path, terminal: &Terminal<'_>) -> String {
    let open = daemon.open();
    let [item] = open.as_slice() else {
        panic!("one item waits: {open:?}");
    };
    let (_, listed, errors) = ran(&["inbox"], home);
    assert!(listed.contains("permission"), "{listed}{errors}");
    assert!(terminal.asks(), "{}", terminal.screen.last());
    item["item"].as_str().expect("an id").to_owned()
}

/// The command line lists nothing that waits for an answer.
fn command_line_shows_it(home: &Path) {
    let (_, listed, errors) = ran(&["inbox", "--json"], home);
    let page: Value = serde_json::from_str(&listed).unwrap_or_else(|_| panic!("{listed}{errors}"));
    let items = page["items"].as_array().expect("the items");
    assert!(
        items.iter().all(|item| !item["answer"].is_null()),
        "{listed}"
    );
}

#[test]
fn an_answer_of_the_command_line_shows_in_the_terminal_ui_within_a_second() {
    let home = Home::new("second-cli").expect("a home");
    let daemon = daemon(home.folder());
    let mut terminal = Terminal::open(home.folder());
    let item = waits(&daemon, home.folder(), &terminal);
    terminal.loads_now(&daemon);
    let (code, said, errors) = ran(&["answer", &item, "yes", "--yes"], home.folder());
    assert_eq!(code, std::process::ExitCode::SUCCESS, "{said}{errors}");
    let took = terminal.takes();
    assert!((1..=SECOND_MS).contains(&took), "{took} ms");
    command_line_shows_it(home.folder());
}

#[test]
fn an_answer_of_the_terminal_ui_shows_on_the_command_line_and_in_another_terminal_ui_within_a_second()
 {
    let home = Home::new("second-tui").expect("a home");
    let daemon = daemon(home.folder());
    let mut other = Terminal::open(home.folder());
    let mut terminal = Terminal::open(home.folder());
    waits(&daemon, home.folder(), &terminal);
    other.loads_now(&daemon);
    for key in [Key::Down, Key::Char('a'), Key::Char('1'), Key::Enter] {
        terminal.press(key);
    }
    assert!(daemon.open().is_empty(), "{}", terminal.screen.last());
    command_line_shows_it(home.folder());
    let took = other.takes();
    assert!((1..=SECOND_MS).contains(&took), "{took} ms");
}

#[test]
fn an_answer_of_a_page_shows_on_the_command_line_and_in_the_terminal_ui_within_a_second() {
    let home = Home::new("second-page").expect("a home");
    let daemon = daemon(home.folder());
    let mut terminal = Terminal::open(home.folder());
    let item = waits(&daemon, home.folder(), &terminal);
    terminal.loads_now(&daemon);
    let headers = [
        ("Authorization", daemon.page.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let body = json!({"choice": 0, "text": null, "seen": null}).to_string();
    let (status, said) = daemon.ask(
        "POST",
        &format!("/v1/inbox/{item}/answer"),
        &headers,
        body.as_bytes(),
    );
    assert_eq!(status, 202, "{said}");
    command_line_shows_it(home.folder());
    let took = terminal.takes();
    assert!((1..=SECOND_MS).contains(&took), "{took} ms");
}
