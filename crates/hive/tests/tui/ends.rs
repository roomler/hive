//! The cockpit wired as the binary wires it (`hive::cli::tui::wires::cockpit`), on a screen of
//! text, against the mock server of the test kit. A scenario runs while the cockpit is open, and
//! the frame that it ends on is the page of the answers at the end, drawn as a snapshot draws it.
//!
//! The scenarios hold the log of the server and release it while the cockpit is open, or kill the
//! server and start another: the mock server does both, and the daemon, whose log grows by what it
//! ingests, does neither. The daemon answers the golden views of the kit at every checkpoint of
//! every golden log (`views_match_the_golden_views_at_every_checkpoint` in the tests of the
//! daemon), and the smoke in the pseudo-terminal and the budgets run against it (`pty`, `budget`).
//!
//! The cockpit runs on a simulated clock, which the test moves on by [`STEP`] at each look, so that
//! a load that waits for its gap starts; every wait of the test is the timeout of a channel, and a
//! failure names what did not come.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration as Wait;

use hive::cli::tui::api::Asker;
use hive::cli::tui::stream::Sink;
use hive::cli::tui::wires;
use hive::cli::tui::{Failed, Options};
use hive_api::contract::live::Frame;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::time::{Duration, Timestamp};
use hive_testkit::mock_api::{self, MockApi};
use hive_testkit::runner::home::Home;
use hive_tui::cockpit::inputs::{self as channel, Gone, Post};
use hive_tui::cockpit::{Connection, Ended, Input, RELOAD_GAP_MS};
use hive_tui::draw::{Drawn, Screen, Shown, TextScreen};
use hive_tui::live::Got;
use hive_tui::load::{self, Stale};
use hive_tui::page::Page;
use hive_tui::page::zone::Zone;
use hive_tui::view::View;
use hive_tui::view::keys::Key;

/// The size of the screen of these tests.
const WIDTH: u16 = 120;
const HEIGHT: u16 = 40;

/// How far the simulated clock moves at each look: one gap between two loads.
const STEP: u64 = RELOAD_GAP_MS;

/// How long one look waits for a frame, by the timeout of its channel.
const LOOK: Wait = Wait::from_millis(100);

/// How many looks a test takes at most before it says what did not come: 30 s of looks, and 75 s
/// of the simulated clock.
const LOOKS: u32 = 300;

/// How long the cockpit takes at most to end after `q`.
const ENDS_WITHIN: Wait = Wait::from_secs(10);

/// A screen of text that sends each frame that it draws.
pub(crate) struct Tap {
    screen: TextScreen,
    frames: Sender<String>,
}

impl Screen for Tap {
    fn size(&mut self) -> std::io::Result<(u16, u16)> {
        self.screen.size()
    }

    fn draw(&mut self, shown: &Shown<'_>) -> std::io::Result<Drawn> {
        let drawn = self.screen.draw(shown)?;
        let _ = self.frames.send(self.screen.last().to_owned());
        Ok(drawn)
    }
}

/// A cockpit that runs on a thread of its own, wired to the home of a test.
pub(crate) struct Open {
    pub(crate) clock: SimulatedClock,
    keys: Post,
    pub(crate) frames: Receiver<String>,
    last: Option<String>,
    ended: Receiver<Result<wires::Left, Failed>>,
    thread: Option<JoinHandle<()>>,
}

impl Open {
    /// Starts the cockpit of `home` at the time `at`.
    pub(crate) fn start(home: &Path, at: Timestamp) -> Self {
        let clock = SimulatedClock::new(at);
        let shared: Arc<dyn Clock> = Arc::new(clock.clone());
        let (keys, inputs) = channel::channel();
        let (sent, frames) = mpsc::channel();
        let (done, ended) = mpsc::channel();
        let home = home.to_path_buf();
        let sender = keys.clone();
        let thread = std::thread::spawn(move || {
            let mut tap = Tap {
                screen: TextScreen::new(WIDTH, HEIGHT),
                frames: sent,
            };
            let driven = wires::cockpit(
                &home,
                &Options::default(),
                shared,
                &mut tap,
                (sender, inputs),
            );
            let _ = done.send(driven);
        });
        Self {
            clock,
            keys,
            frames,
            last: None,
            ended,
            thread: Some(thread),
        }
    }

    /// Looks until the last frame drawn holds what `wanted` asks, moving the clock on at each look,
    /// and gives that frame.
    fn until(&mut self, what: &str, wanted: impl Fn(&str) -> bool) -> String {
        for _ in 0..LOOKS {
            match self.frames.recv_timeout(LOOK) {
                Ok(frame) => {
                    self.last = Some(frame);
                    while let Ok(more) = self.frames.try_recv() {
                        self.last = Some(more);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if let Some(last) = &self.last
                && wanted(last)
            {
                return last.clone();
            }
            self.clock
                .advance(Duration::from_millis(STEP).expect("a step"));
        }
        let ended = self.ended.try_recv().ok();
        panic!(
            "the cockpit drew no frame that {what} within {LOOKS} looks of {LOOK:?}; it ended with {ended:?}, and its last frame:\n{}",
            self.last.as_deref().unwrap_or("(none)")
        );
    }

    /// Quits with `q`, and waits for the cockpit to end.
    pub(crate) fn quit(mut self) {
        let _ = self.keys.send(Input::Key(Key::Char('q'), self.clock.now()));
        let ended = self
            .ended
            .recv_timeout(ENDS_WITHIN)
            .unwrap_or_else(|_| panic!("the cockpit did not end within {ENDS_WITHIN:?} of q"));
        assert!(
            matches!(&ended, Ok(left) if left.ended.is_ok()),
            "the cockpit ended with {ended:?}"
        );
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Open {
    /// Ends the cockpit of a test that failed, with `q` as the person ends it.
    fn drop(&mut self) {
        let _ = self.keys.send(Input::Key(Key::Char('q'), self.clock.now()));
    }
}

/// The mock server on the seed log in `home`, held where `hold` says.
fn mock(home: &Path, hold: bool) -> MockApi {
    mock_of(&mock_api::logs().join("seed"), home, hold)
}

/// The mock server on the golden log in the folder `log`, in `home`, held where `hold` says.
fn mock_of(log: &Path, home: &Path, hold: bool) -> MockApi {
    let mut options =
        mock_api::Options::new(log.to_path_buf(), home.to_path_buf(), mock_api::draw());
    options.hold = hold;
    options.request = Wait::from_secs(5);
    MockApi::start(options)
        .unwrap_or_else(|why| panic!("the mock server starts on {}: {why}", log.display()))
}

/// The frame of a cockpit that has just loaded what the server of `home` answers now: the page at
/// the time of the answers, with nothing selected, as a snapshot draws it, and with the keys of the
/// extensions that the cockpit names in its key line.
fn snapshot(home: &Path) -> String {
    let (mut asker, narrowing, stale) = (Asker::new(home), Default::default(), Stale::all());
    let loaded = load::load(&mut asker, &narrowing, &stale, None).expect("the server answers");
    let inbox = load::inbox(&mut asker, &narrowing, &stale, &loaded)
        .expect("a load of everything asks the inbox");
    let page = Page::with_inbox(&loaded, &inbox, loaded.at, &Zone::utc());
    let view = View::new();
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: hive_tui::EXTENSIONS,
    };
    hive_tui::draw::text(&shown, WIDTH, HEIGHT)
}

/// The time of the clock of the cockpit at its start.
pub(crate) fn start() -> Timestamp {
    "2026-12-06T10:00:00.000Z".parse().expect("a time")
}

#[test]
fn a_log_released_while_the_cockpit_is_open_ends_on_the_snapshot_of_its_last_checkpoint() {
    let home = Home::new("tui-ends-released").expect("a home");
    let server = mock(home.folder(), true);
    let first = snapshot(home.folder());
    let mut cockpit = Open::start(home.folder(), start());
    cockpit.until("is the page of nothing released", |frame| frame == first);
    let log = mock_api::golden::GoldenLog::read(&mock_api::logs().join("seed"))
        .expect("the seed log reads");
    let events = u32::try_from(log.texts.len()).expect("a count");
    for released in 1..=events {
        server.release(released);
        if released % 4 == 0 {
            cockpit
                .clock
                .advance(Duration::from_millis(STEP).expect("a step"));
        }
    }
    let last = snapshot(home.folder());
    assert_ne!(first, last, "the log changes the page");
    cockpit.until("is the snapshot of the last checkpoint", |frame| {
        frame == last
    });
    cockpit.quit();
}

#[test]
fn a_killed_mock_reads_as_no_daemon_and_the_cockpit_finds_the_next_one() {
    let home = Home::new("tui-ends-killed").expect("a home");
    let server = mock(home.folder(), false);
    let page = snapshot(home.folder());
    let mut cockpit = Open::start(home.folder(), start());
    cockpit.until("is the page of the whole log", |frame| frame == page);
    drop(server);
    let gone = cockpit.until("says that no daemon runs", |frame| {
        frame.contains("no daemon runs in this home")
    });
    let kept = |line: &str| !line.trim_start().starts_with("HIVE");
    assert_eq!(
        gone.lines().filter(|line| kept(line)).collect::<Vec<_>>(),
        page.lines().filter(|line| kept(line)).collect::<Vec<_>>(),
        "the page stays below its head"
    );
    let _next = mock(home.folder(), false);
    cockpit.until("is the page again, with nothing wrong", |frame| {
        frame == page
    });
    cockpit.quit();
}

/// What the thread of a connection handed on, with the number of the connection: a frame, a frame
/// of a later revision with an id, or the end.
#[derive(Debug)]
enum Came {
    Frame(Connection, Frame),
    Later(Connection),
    Ended(Connection, Ended),
}

/// A sink that keeps every frame and the end, in their order, on a channel.
struct Keep(Sender<Came>);

impl Sink for Keep {
    fn frames(&self, connection: Connection, frames: Vec<Got>) -> Result<(), Gone> {
        for got in frames {
            let came = match got {
                Got::Frame(frame) => Came::Frame(connection, frame),
                Got::Later => Came::Later(connection),
            };
            self.0.send(came).map_err(|_| Gone)?;
        }
        Ok(())
    }

    fn ended(&self, connection: Connection, how: Ended) -> Result<(), Gone> {
        self.0.send(Came::Ended(connection, how)).map_err(|_| Gone)
    }
}

/// The frames that the connection numbered `number` gives until `enough` holds of them, each
/// within [`ENDS_WITHIN`], each with that number. An end before is a failure.
fn frames_until(
    inputs: &Receiver<Came>,
    number: Connection,
    enough: impl Fn(&[Frame]) -> bool,
) -> Vec<Frame> {
    let mut frames = Vec::new();
    while !enough(&frames) {
        match inputs.recv_timeout(ENDS_WITHIN) {
            Ok(Came::Frame(of, frame)) => {
                assert_eq!(of, number, "a frame carries the number of its connection");
                frames.push(frame);
            }
            Ok(Came::Later(_)) => panic!("a frame of a later revision after {frames:?}"),
            Ok(Came::Ended(_, how)) => panic!("the stream ended with {how:?} after {frames:?}"),
            Err(_) => panic!("no frame within {ENDS_WITHIN:?} after {frames:?}"),
        }
    }
    frames
}

#[test]
fn an_idle_stream_wakes_nobody_and_an_event_wakes_the_drawing() {
    use hive::cli::tui::stream::Stream;
    let home = Home::new("tui-ends-alive").expect("a home");
    let mut options = mock_api::Options::new(
        mock_api::logs().join("seed"),
        home.folder().to_path_buf(),
        mock_api::draw(),
    );
    options.hold = true;
    options.alive = Wait::from_millis(20);
    options.request = Wait::from_secs(5);
    let server = MockApi::start(options).expect("the mock server starts");
    let target = hive_tui::live::target(&Default::default(), None);
    let (stream, reader) = Stream::open(home.folder(), &target, None).expect("the stream opens");
    let (post, inputs) = channel::channel();
    let _follows = stream.follow(reader, Connection(7), post);
    let opened = inputs.recv_timeout(ENDS_WITHIN).expect("the first news");
    let Input::Stream(Connection(7), news) = opened else {
        panic!("the news of the stream, with the number of its connection")
    };
    assert!(news.opened, "retry came: {news:?}");
    // Fifty silences after which the server writes `: alive`: nothing wakes the drawing.
    let idle = Wait::from_millis(1_000);
    match inputs.recv_timeout(idle) {
        Err(RecvTimeoutError::Timeout) => {}
        Ok(Input::Stream(_, news)) if news.stale.is_empty() && news.ended.is_none() => {
            // The caught_up of the backlog, where it came after the first news.
            assert!(
                matches!(inputs.recv_timeout(idle), Err(RecvTimeoutError::Timeout)),
                "a sign of life wakes nobody"
            );
        }
        Ok(Input::Stream(_, news)) => panic!("a sign of life wakes nobody: {news:?}"),
        Ok(_) => panic!("an input that is no news"),
        Err(why) => panic!("the stream is gone: {why:?}"),
    }
    // The connection still lives: an event wakes the drawing with what it marked.
    server.release(1);
    match inputs.recv_timeout(ENDS_WITHIN) {
        Ok(Input::Stream(_, news)) => {
            assert!(news.stale.lists, "the event marks the lists: {news:?}");
        }
        Ok(_) => panic!("an input that is no news"),
        Err(why) => panic!("no news of the event within {ENDS_WITHIN:?}: {why:?}"),
    }
    stream.shut();
}

#[test]
fn the_stream_of_the_server_gives_its_frames_and_a_connection_again_goes_on_after_the_last() {
    use hive::cli::tui::stream::Stream;

    for (case, chunked, line_end) in [
        ("plain", false, "\n"),
        ("chunked", true, "\r\n"),
        ("chunked", true, "\r"),
    ] {
        let home = Home::new("tui-ends-stream").expect("a home");
        let mut options = mock_api::Options::new(
            mock_api::logs().join("seed"),
            home.folder().to_path_buf(),
            mock_api::draw(),
        );
        options.hold = true;
        options.chunked = chunked;
        options.wire.line_end = line_end;
        options.wire.chunk_most = 7;
        options.request = Wait::from_secs(5);
        let server = MockApi::start(options).expect("the mock server starts");
        // A server that frames in chunks frames every answer so, which the client of the command
        // line does not read: the stream starts after the newest event, none while the log is held.
        let target = hive_tui::live::target(&Default::default(), None);
        let (stream, reader) =
            Stream::open(home.folder(), &target, None).expect("the stream opens");
        let (sent, inputs) = mpsc::channel();
        let follows = stream.follow(reader, Connection(1), Keep(sent.clone()));
        let caught = |frames: &[Frame]| {
            frames
                .iter()
                .any(|frame| matches!(frame, Frame::CaughtUp(_)))
        };
        let opened = frames_until(&inputs, Connection(1), caught);
        assert_eq!(
            opened.first(),
            Some(&Frame::Retry),
            "{case}: retry comes first"
        );
        server.release(3);
        let three = |frames: &[Frame]| {
            frames
                .iter()
                .filter(|frame| matches!(frame, Frame::Event(_)))
                .count()
                >= 3
        };
        let events = frames_until(&inputs, Connection(1), three);
        let mut position = hive_tui::live::Position::default();
        for frame in opened.iter().chain(&events) {
            position.take(frame);
        }
        stream.shut();
        let _ = follows.join();
        assert!(
            inputs.try_recv().is_err(),
            "{case}: a connection that the cockpit ended sends nothing more"
        );
        server.release(5);
        let (again, reader) =
            Stream::open(home.folder(), &target, position.last()).expect("the stream opens again");
        let _follows = again.follow(reader, Connection(2), Keep(sent));
        let more = frames_until(&inputs, Connection(2), |frames| {
            frames
                .iter()
                .filter(|frame| matches!(frame, Frame::Event(_)))
                .count()
                >= 2
        });
        let cursors: Vec<_> = events
            .iter()
            .chain(&more)
            .filter_map(|frame| match frame {
                Frame::Event(item) => Some(item.cursor().clone()),
                _ => None,
            })
            .collect();
        let mut unique = cursors.clone();
        unique.dedup();
        assert_eq!(
            cursors.len(),
            5,
            "{case}: the five events, each once: {cursors:?}"
        );
        assert_eq!(unique, cursors, "{case}: none given twice");
        // The server stops: the end of the second connection carries its number too.
        drop(server);
        loop {
            match inputs.recv_timeout(ENDS_WITHIN) {
                Ok(Came::Frame(of, _) | Came::Later(of)) => assert_eq!(of, Connection(2), "{case}"),
                Ok(Came::Ended(of, how)) => {
                    assert_eq!(
                        of,
                        Connection(2),
                        "{case}: the end carries the number of its connection: {how:?}"
                    );
                    break;
                }
                Err(_) => panic!("{case}: no end within {ENDS_WITHIN:?} of the stop of the server"),
            }
        }
        again.shut();
    }
}
