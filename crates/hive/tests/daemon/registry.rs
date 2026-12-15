//! The definition files of the person in a daemon that serves (`hive::daemon::defined`): the start
//! loads the registry over the home, the views hold its projects after the project of the home for
//! unfiled work, a scan on the clock of the daemon adds what a new file defines, and the daemon
//! says how many files changed and how many problems they have, and never what a file holds.
//!
//! A scan that changes the price table of the home prices the sessions again, and one that adds a
//! folder that a project declares files the next run below it: the test reads the first through the
//! views and the second through the hub of the daemon.
//!
//! Each daemon serves on a thread of the test with the simulated clock of the kit. The scan waits
//! on the timer of the daemon for the time that the registry names on that clock, so the test moves
//! the clock past that time and waits for the scan within [`WAIT`], through the deadline of the
//! kit.

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::Hub;
use hive::daemon::listen::{Config, serve, start};
use hive::daemon::sources::pause;
use hive_api::contract::door::ApiFile;
use hive_api::contract::views::{Page, SessionView};
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::ProjectId;
use hive_core::place::{Folder, Spelling};
use hive_core::time::Timestamp;
use hive_registry::version::SCAN_EVERY_MS;
use hive_store::contract::Writer as _;
use hive_store::ingest::places::{Disk, Resolve as _};
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::Value;
use tokio::sync::oneshot;

/// The most that a test waits for each step, a socket and channel timeout, and the bound of the
/// wait for a scan: far past what a step takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(30);

/// The first time of the clock of a test.
const FROM_MS: i64 = 1_893_456_000_000;

/// What the daemon of a test said, as its writer of diagnostics writes it.
#[derive(Clone, Default)]
struct Said(Arc<Mutex<Vec<u8>>>);

impl io::Write for Said {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Said {
    /// Everything said so far.
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }

    /// Waits within [`WAIT`] until the daemon said a line that holds `words`, and gives that line.
    fn line_with(&self, words: &str) -> String {
        let bound = Deadline::after(WAIT);
        loop {
            if let Some(line) = self.text().lines().find(|line| line.contains(words)) {
                return line.to_owned();
            }
            assert!(
                !bound.passed(),
                "the daemon said no line with {words:?} within {WAIT:?}: {}",
                self.text()
            );
            pause(Duration::from_millis(20));
        }
    }
}

/// A daemon of a test, serving on a thread, with its clock and what it says.
struct Serving {
    /// The hub of the daemon, through which a test holds what the hub was given. It is declared
    /// before the home, so that its readers close the store before the home is removed: a file
    /// still open on Windows holds its folder.
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    home: Home,
    file: ApiFile,
    clock: Arc<SimulatedClock>,
    said: Said,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<io::Result<()>>,
}

impl Serving {
    /// A daemon started in `home`, on a simulated clock and seeded randomness.
    fn start(home: Home) -> Self {
        let at = Timestamp::from_unix_millis(FROM_MS).expect("a time");
        hive::daemon::kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let clock = Arc::new(SimulatedClock::new(at));
        let (diagnostics, queue) = Diagnostics::new();
        let said = Said::default();
        queue
            .write_to(said.clone())
            .expect("the writer of diagnostics starts");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::clone(&clock) as _,
            Arc::new(SeededEntropy::new(7)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let hub = Arc::clone(&started.hub);
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self {
            home,
            file,
            clock,
            said,
            hub,
            stop: Some(stop),
            end,
        }
    }

    /// The status and the body of the answer to `GET target`, read whole.
    fn get(&self, target: &str) -> (u16, Value) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.file.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        write!(
            stream,
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            self.file.port,
            self.file.token.as_str()
        )
        .expect("the request is written");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).expect("the answer is read");
        let text = String::from_utf8(answer).expect("an answer of text");
        let (head, body) = text.split_once("\r\n\r\n").expect("a head and a body");
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .expect("a status");
        (status, serde_json::from_str(body).expect("a body of JSON"))
    }

    /// The paths of the projects of the views, in their order.
    fn paths(&self) -> Vec<String> {
        let (status, page) = self.get("/v1/projects");
        assert_eq!(status, 200, "{page}");
        page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .map(|item| item["path"].as_str().expect("a path").to_owned())
            .collect()
    }

    /// Moves the clock of the daemon past the time of the next scan that the registry names.
    fn past_the_next_scan(&self) {
        self.clock.advance(
            hive_core::time::Duration::from_millis(SCAN_EVERY_MS)
                .expect("the interval of the scans"),
        );
    }

    /// Asks the daemon to stop, and waits within [`WAIT`] for the end of its serving.
    fn ended(&mut self) -> Result<io::Result<()>, mpsc::RecvTimeoutError> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end.recv_timeout(WAIT)
    }

    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well.
    fn stop(mut self) {
        self.ended()
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        assert!(
            read_api_file(self.home.folder()).is_err(),
            "the daemon removes api.json at its stop"
        );
    }
}

impl Drop for Serving {
    /// A test that fails stops its daemon too, before its home goes.
    fn drop(&mut self) {
        if self.stop.is_some() {
            let _ = self.ended();
        }
    }
}

/// Writes the file `path`, its folders made, below `folder`.
fn write(folder: &Path, path: &str, text: &str) {
    let file = path
        .split('/')
        .fold(folder.to_owned(), |file, name| file.join(name));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).expect("the folders of a file of a test");
    }
    std::fs::write(&file, text).expect("a file of a test");
}

/// A project file kept in the home under `name`, with the id of its number `n`.
fn keep_project(home: &Path, name: &str, n: u8) {
    write(
        home,
        &format!("projects/{name}/project.toml"),
        &format!("id = \"019af463-8f9b-700{n}-8203-040506070809\"\n"),
    );
}

/// The start loads the registry over the home: the views hold its projects after the project of
/// the home for unfiled work. A project file written while the daemon serves is in the views
/// after the next scan on the clock of the daemon, which says how many files changed and nothing
/// that a file holds.
#[test]
fn the_projects_of_the_home_are_in_the_views_and_a_scan_adds_a_new_one() {
    let home = Home::new("registry").expect("a home of the test");
    keep_project(home.folder(), "shop", 1);
    let serving = Serving::start(home);
    assert_eq!(
        serving.paths(),
        ["unfiled", "shop"],
        "the projects of the files of the home, after the home's own"
    );
    keep_project(serving.home.folder(), "lab", 2);
    serving.past_the_next_scan();
    let said = serving.said.line_with("the definition files changed");
    assert!(said.contains("(1 of them)"), "{said}");
    assert!(
        !said.contains("lab") && !said.contains("019af463"),
        "what the daemon says names nothing that a file holds: {said}"
    );
    let bound = Deadline::after(WAIT);
    while serving.paths().len() < 3 && !bound.passed() {
        pause(Duration::from_millis(20));
    }
    assert_eq!(
        serving.paths(),
        ["unfiled", "lab", "shop"],
        "the new project, in the order of the tree"
    );
    serving.stop();
}

/// A project file that does not load leaves its project out, the daemon serves, and what it says at
/// the start counts the problems and names nothing that the file holds.
#[test]
fn a_file_that_does_not_load_is_said_by_the_count_of_its_problems_and_the_daemon_serves() {
    let home = Home::new("registry-problem").expect("a home of the test");
    write(
        home.folder(),
        "projects/shop/project.toml",
        "id = \"no-id-of-the-test\"\n",
    );
    let serving = Serving::start(home);
    assert_eq!(
        serving.paths(),
        ["unfiled"],
        "the project that does not load is left out"
    );
    let said = serving.said.line_with("problems, which hive check names");
    assert!(!said.contains("no-id-of-the-test"), "{said}");
    serving.stop();
}

/// The sessions of the views, each with its cost.
fn costs(serving: &Serving) -> Vec<(String, Value)> {
    let (status, page) = serving.get("/v1/sessions");
    assert_eq!(status, 200, "{page}");
    let page: Page<SessionView> = serde_json::from_value(page).expect("a page of sessions");
    page.items
        .iter()
        .map(|view| {
            (
                view.session.id.to_string(),
                serde_json::to_value(view.cost).expect("a cost"),
            )
        })
        .collect()
}

/// The folder `folder` spelled on this node, as the ingest spells the working folder of a run.
fn spelled(folder: &Path) -> Spelling {
    let folder = Folder::new(folder.display().to_string()).expect("a folder");
    let resolved = Disk.resolve(&folder).resolved;
    Spelling::of(Disk.system(), resolved.as_ref().unwrap_or(&folder))
}

/// A scan that changes the price table of the home prices the sessions of the views again by it,
/// and one that adds a folder that a project declares gives the hub that folder for the next run
/// The log of the home is the golden log `cache`, whose model the shipped table does not price:
/// once the home's table prices it as the kit does, each session costs what the golden views say. A
/// scan that dropped the new table, or the new declarations, would leave the sessions unpriced, or
/// the folder of no project.
#[test]
fn a_scan_that_changes_the_prices_and_the_declarations_prices_the_sessions_and_files_the_folder() {
    let home = Home::new("registry-prices").expect("a home of the test");
    let log = GoldenLog::read(&hive_testkit::golden::logs().join("cache"))
        .unwrap_or_else(|why| panic!("{why}"));
    {
        let made = draw(
            &SimulatedClock::new(Timestamp::MIN),
            &SeededEntropy::new(11),
        )
        .expect("seeded entropy draws");
        let mut store = SqliteStore::open(
            home.folder(),
            made,
            &Roots::of_this_process(),
            hive::cli::db::pause(),
        )
        .unwrap_or_else(|why| panic!("the store of the home opens: {why}"))
        .store;
        store
            .append(log.texts.clone())
            .unwrap_or_else(|why| panic!("the store takes the log: {why}"));
        store
            .close()
            .unwrap_or_else(|why| panic!("the store closes: {why}"));
    }
    let work = home.folder().join("work");
    std::fs::create_dir_all(&work).expect("the folder of the work");
    let serving = Serving::start(home);
    let unpriced = costs(&serving);
    assert!(
        !unpriced.is_empty()
            && unpriced
                .iter()
                .all(|(_, cost)| cost["money"] == 0 && cost["unpriced"] != 0),
        "the shipped table prices no request of the model of the kit: {unpriced:?}"
    );
    let shop: ProjectId = "019af463-8f9b-7001-8203-040506070809"
        .parse()
        .expect("an id");
    assert_eq!(
        serving
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .declared(&spelled(&work)),
        None,
        "no project declares the folder before the scan"
    );
    let model = &hive_testkit::runner::bench::MODELS[0];
    let dollars = |micros: u64| format!("\"{}.{:06}\"", micros / 1_000_000, micros % 1_000_000);
    write(
        serving.home.folder(),
        "prices.toml",
        &format!(
            "as_of = 2030-01-01\n\n[[model]]\nnames = [\"{}\"]\nwindow = {}\n\n\
             [[model.price]]\nfrom = 1970-01-01\ninput = {}\noutput = {}\n\
             cache_read = {}\ncache_write = {{ \"5m\" = {} }}\n",
            model.name,
            model.window,
            dollars(model.input),
            dollars(model.output),
            dollars(model.cache_read),
            dollars(model.cache_write),
        ),
    );
    write(
        serving.home.folder(),
        "projects/shop/project.toml",
        &format!(
            "id = \"{shop}\"\n\n[[workspace]]\npath = '{}'\n",
            work.display()
        ),
    );
    serving.past_the_next_scan();
    let said = serving.said.line_with("the definition files changed");
    assert!(said.contains("(2 of them)"), "{said}");
    let golden: Vec<(String, Value)> = log
        .views
        .checkpoints
        .last()
        .expect("a last checkpoint")
        .views
        .sessions
        .iter()
        .map(|view| {
            (
                view.session.id.to_string(),
                serde_json::to_value(view.cost).expect("a cost"),
            )
        })
        .collect();
    let bound = Deadline::after(WAIT);
    while costs(&serving) != golden && !bound.passed() {
        pause(Duration::from_millis(20));
    }
    assert_eq!(
        costs(&serving),
        golden,
        "the sessions are priced again after the scan, as the golden views price them"
    );
    assert_eq!(
        serving
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .declared(&spelled(&work)),
        Some(shop),
        "the folder that the new project declares, for the next run"
    );
    serving.stop();
}
