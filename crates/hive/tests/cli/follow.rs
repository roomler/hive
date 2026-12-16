//! `hive events --follow` through a restart of the daemon and into a pipe that closes (D11).
//!
//! The first test follows the daemon of this build, in the process of the test on the store of its
//! home ([`crate::daemon::Serving`]), through two restarts on a store that grew while the daemon
//! was stopped: the follower runs in this process, with a wait between two connections that the
//! test holds, and goes on when the test has started the daemon again, so no test waits for real
//! time. The second runs the binary with its standard output in a pipe against the mock server of
//! the test kit, which gives out the events of its log one by one while it runs: the daemon takes
//! its events from the harnesses of its node, which no test drives here. Every wait of the tests is
//! the timeout of a channel or the bound of the end of a program, and a failure names what did not
//! come.

use std::fs::File;
use std::io::{self, BufRead as _, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use hive::cli::client::{Api as _, Client};
use hive::cli::code::Code;
use hive::cli::events::follow::{self, BACK, Follower, GONE};
use hive::cli::out::{Out, Style};
use hive::daemon::ids::write_ids;
use hive_api::contract::live::EventPage;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::mock_api::{self, MockApi};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Ended, Group};
use serde_json::Value;

use super::hive;
use crate::daemon::{Serving, append, own_ids, world_of};

/// The most that a test waits for what it waits for: far past what it takes.
const WITHIN: Duration = Duration::from_secs(60);

/// The mock server on the seed log in `home`, nothing of the log released until the test releases
/// it.
fn mock(home: &Path) -> MockApi {
    let mut options = mock_api::Options::new(
        mock_api::logs().join("seed"),
        home.to_path_buf(),
        mock_api::draw(),
    );
    options.hold = true;
    options.request = Duration::from_secs(5);
    MockApi::start(options).unwrap_or_else(|why| panic!("the mock server starts: {why}"))
}

/// A page of the log of the server of `home`, as `GET <target>` gives it.
fn page(home: &Path, target: &str) -> EventPage {
    let client = Client::find(home).expect("the api.json of the server reads");
    let answered = client.get(target).expect("the server answers");
    assert_eq!(answered.status, 200, "{target}");
    serde_json::from_slice(&answered.body).expect("a page of events reads")
}

/// The standard output of a follower of a test: each line goes to the test, and a write after the
/// test closed it fails as a pipe whose reader went.
struct Pipe {
    lines: Sender<String>,
    closed: Arc<AtomicBool>,
    line: Vec<u8>,
}

impl Write for Pipe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.line.extend_from_slice(bytes);
        while let Some(end) = self.line.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.line.drain(..=end).collect();
            let _ = self
                .lines
                .send(String::from_utf8_lossy(&line[..end]).into_owned());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(())
    }
}

/// Takes the frames that the follower prints, each line one frame as JSON, until `count` frames
/// of the name `frame` came.
fn until(lines: &Receiver<String>, frames: &mut Vec<Value>, frame: &str, count: usize) {
    while frames.iter().filter(|got| got["frame"] == frame).count() < count {
        let line = lines.recv_timeout(WITHIN).unwrap_or_else(|_| {
            panic!("the follower printed no {frame} #{count} within {WITHIN:?}: {frames:?}")
        });
        frames.push(
            serde_json::from_str(&line)
                .unwrap_or_else(|why| panic!("each line is one frame as JSON ({why}): {line}")),
        );
    }
}

#[test]
fn follow_goes_on_through_a_restart_of_the_daemon_and_misses_nothing() {
    let (name, folder) = crate::snapshot::logs()
        .into_iter()
        .find(|(name, _)| name == "seed")
        .expect("the seed log");
    let log = GoldenLog::read(&folder).expect("the seed log reads");
    let checkpoint = log
        .views
        .checkpoints
        .last()
        .expect("a checkpoint of the seed");
    let home = Home::new("cli").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    let (third, two_thirds) = (log.texts.len() / 3, log.texts.len() * 2 / 3);
    let daemon = || {
        Serving::start(
            home.folder(),
            checkpoint.at,
            world_of(&name, &log, checkpoint),
        )
    };
    append(home.folder(), &log, 0..third);
    let first = daemon();
    let (lines, printed) = mpsc::channel();
    let (said, errors) = mpsc::channel();
    let (paused, pauses) = mpsc::channel();
    let (go, goes) = mpsc::channel::<()>();
    let closed = Arc::new(AtomicBool::new(false));
    let folder: PathBuf = home.folder().to_path_buf();
    let shut = Arc::clone(&closed);
    let (done, ended) = mpsc::channel();
    let following = std::thread::spawn(move || {
        let mut pipe = Pipe {
            lines,
            closed: shut,
            line: Vec::new(),
        };
        let mut out = Out::new(&mut pipe, Style::PLAIN);
        let mut errors = Pipe {
            lines: said,
            closed: Arc::new(AtomicBool::new(false)),
            line: Vec::new(),
        };
        let pause = |_: Duration| {
            let _ = paused.send(());
            let _ = goes.recv_timeout(WITHIN);
        };
        let code = follow::follow(
            &folder,
            "/v1/events/live",
            Follower::new(None, true),
            &mut out,
            &mut errors,
            &pause,
        );
        let _ = done.send(code);
    });
    // The follower starts after the newest event of the first third.
    let mut frames = Vec::new();
    until(&printed, &mut frames, "caught_up", 1);
    let from = frames
        .iter()
        .find(|frame| frame["frame"] == "caught_up")
        .and_then(|frame| frame["data"]["cursor"].as_str())
        .expect("the cursor of caught_up")
        .to_owned();
    first.stop();
    pauses
        .recv_timeout(WITHIN)
        .expect("the follower waits once the daemon went");
    assert_eq!(
        errors.try_iter().collect::<Vec<_>>(),
        [format!("hive events: {GONE}")],
        "the daemon is said gone"
    );
    // It asks once more while no daemon answers, and waits again.
    go.send(()).expect("the follower waits");
    pauses
        .recv_timeout(WITHIN)
        .expect("the follower waits again while no daemon answers");
    assert_eq!(
        errors.try_iter().collect::<Vec<_>>(),
        Vec::<String>::new(),
        "the daemon is said gone once, however often it is asked for"
    );
    // The store grew while the daemon was stopped: the second third.
    append(home.folder(), &log, third..two_thirds);
    let again = daemon();
    go.send(()).expect("the follower waits");
    let want: Vec<String> = page(
        home.folder(),
        &format!("/v1/events?after={from}&limit=1000"),
    )
    .items
    .iter()
    .map(|item| item.cursor().as_str().to_owned())
    .collect();
    assert!(
        !want.is_empty(),
        "the second third of the seed holds events"
    );
    until(&printed, &mut frames, "caught_up", 2);
    let got: Vec<String> = frames
        .iter()
        .skip_while(|frame| frame["frame"] != "caught_up")
        .filter(|frame| frame["frame"] == "event")
        .map(|frame| {
            frame["data"]["cursor"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        got, want,
        "every event after the place once, in the order of the log: {frames:?}"
    );
    assert_eq!(
        errors.recv_timeout(WITHIN).ok(),
        Some(format!("hive events: {BACK}")),
        "the daemon is said back once"
    );
    again.stop();
    pauses
        .recv_timeout(WITHIN)
        .expect("the follower waits once the daemon went again");
    // The reader of the output went: the follower ends with 0 at the next event that it would
    // print, which the last third brings after one more restart. The output closes only while the
    // follower waits: the line of a frame reaches the test at its write, before the flush that
    // follows it, and a flush of `caught_up` after the close would end the follower before the
    // daemon went.
    closed.store(true, Ordering::SeqCst);
    append(home.folder(), &log, two_thirds..log.texts.len());
    let last = daemon();
    go.send(()).expect("the follower waits");
    assert_eq!(
        ended.recv_timeout(WITHIN).ok(),
        Some(Code::Done),
        "a closed output ends the follower with 0"
    );
    assert_eq!(
        errors.try_iter().collect::<Vec<String>>(),
        [
            format!("hive events: {GONE}"),
            format!("hive events: {BACK}")
        ],
        "gone and back, each said once"
    );
    let _ = following.join();
    last.stop();
}

#[test]
fn follow_into_a_pipe_that_closes_ends_with_0() {
    let home = Home::new("cli").expect("a home of the test");
    let api = mock(home.folder());
    let start = page(home.folder(), "/v1/events?limit=1").cursor;
    let said = home.folder().join("errors.txt");
    let mut command = hive();
    command
        .args(["events", "--follow", "--after", start.as_str()])
        .env("HIVE_HOME", home.folder());
    let mut group = Group::new();
    let place = group
        .start_with(
            "hive",
            command,
            Stdio::piped(),
            Stdio::from(File::create(&said).expect("the file of the errors")),
        )
        .expect("the binary starts");
    let output = group
        .at(place)
        .and_then(|started| started.take_output())
        .expect("the output of the binary is a pipe");
    let (sent, lines) = mpsc::channel();
    // The reader takes one line, and then closes the pipe.
    let reader = std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(output).read_line(&mut line);
        let _ = sent.send(line);
    });
    api.release(1);
    let first = lines
        .recv_timeout(WITHIN)
        .expect("the binary prints the first event");
    assert!(first.contains("run.started"), "{first:?}");
    let _ = reader.join();
    api.release(2);
    let ended = group.end(place, WITHIN).expect("the binary ends");
    assert_eq!(
        ended,
        Ended::Exit(0),
        "the binary ends with 0 at its next write after the pipe closed"
    );
    assert_eq!(
        std::fs::read_to_string(&said).expect("the file of the errors reads"),
        "",
        "and says nothing"
    );
}
