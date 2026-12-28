//! The definition files of the person in a daemon that serves (`hive::daemon::defined`): the start
//! loads the registry over the home, the views hold its projects after the project of the home for
//! unfiled work, a scan on the clock of the daemon adds what a new file defines, and the daemon
//! says how many files changed and how many problems they have, and never what a file holds.
//!
//! A scan that changes the price table of the home prices the sessions again, and one that adds a
//! folder that a project declares files the next run below it: the test reads the first through the
//! views and the second through the hub of the daemon.
//!
//! A run keeps the files that stood when it started (B11's checklist, line 3, and the join of D12
//! of B11): a hook of a run after a scan changed the files lands in that run, under the project
//! that the old files declared, and a session that starts after the scan is filed by the new files.
//! The test posts the hooks to the daemon and reads the runs through the views.
//!
//! Each daemon serves on a thread of the test with the simulated clock of the kit. The scan waits
//! on the timer of the daemon for the time that the registry names on that clock, so the test moves
//! the clock past that time and waits for the scan within [`WAIT`], through the deadline of the
//! kit.

use std::collections::BTreeMap;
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
use hive_api::contract::views::{Page, RunView, SessionView};
use hive_core::clock::{Clock as _, SeededEntropy, SimulatedClock, draw};
use hive_core::id::ProjectId;
use hive_core::place::{Folder, Spelling};
use hive_core::plan::DefinitionVersion;
use hive_core::time::Timestamp;
use hive_registry::version::{SCAN_EVERY_MS, version_of};
use hive_rules::list::Origin;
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

    /// Waits within [`WAIT`] until the daemon said of `files` definition files that they changed, and gives
    /// the lines. The daemon scans by itself too, so what a test writes one file after the other may be taken
    /// by one scan or by two, and each file is counted once.
    fn changed(&self, files: usize) -> String {
        let bound = Deadline::after(WAIT);
        loop {
            let text = self.text();
            let lines: Vec<&str> = text
                .lines()
                .filter(|line| line.contains("the definition files changed"))
                .collect();
            let counted: usize = lines.iter().map(|line| counted_in(line)).sum();
            if counted >= files || bound.passed() {
                assert_eq!(counted, files, "within {WAIT:?} the daemon said: {text}");
                return lines.join("\n");
            }
            pause(Duration::from_millis(20));
        }
    }
}

/// The number of files in `line`, by which the daemon says that definition files changed.
fn counted_in(line: &str) -> usize {
    line.split_once("changed (")
        .and_then(|(_, rest)| rest.split_once(" of them)"))
        .and_then(|(files, _)| files.parse().ok())
        .unwrap_or_else(|| panic!("a number of files: {line}"))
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
        Self::start_at(home, FROM_MS, 7)
    }

    /// A daemon started in `home`, on a simulated clock from `from_ms` and the randomness of
    /// `seed`.
    fn start_at(home: Home, from_ms: i64, seed: u64) -> Self {
        let at = Timestamp::from_unix_millis(from_ms).expect("a time");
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
            Arc::new(SeededEntropy::new(seed)),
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
        self.ask("GET", target)
    }

    /// The status and the body of the answer to `method target` with no body, read whole.
    fn ask(&self, method: &str, target: &str) -> (u16, Value) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.file.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        write!(
            stream,
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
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

    /// Stops the daemon, and starts another in the same home an hour later on the clock, with
    /// other randomness, as a restart does.
    fn restarted(mut self) -> Self {
        self.ended()
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        let later = self.clock.now().unix_millis().saturating_add(3_600_000);
        let home = std::mem::replace(
            &mut self.home,
            Home::new("registry-spare").expect("a home of the test"),
        );
        drop(self);
        Self::start_at(home, later, 8)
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

    /// Posts the hook of Claude Code `body` and holds it to an answer of 200.
    fn hook(&self, body: &Value) {
        let body = body.to_string();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.file.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        write!(
            stream,
            "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.file.port,
            self.file.token.as_str(),
            body.len()
        )
        .expect("the hook is written");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).expect("the answer is read");
        let text = String::from_utf8_lossy(&answer);
        assert!(text.starts_with("HTTP/1.1 200 "), "the hook {body}: {text}");
    }

    /// The project that the hub files a run in `folder` under, as the snapshot that stands says it.
    fn declared(&self, folder: &Path) -> Option<ProjectId> {
        self.hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .declared(&spelled(folder))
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
    // Moved into its place whole, so that a scan beside the test finds no half of it.
    let whole = folder.join("a-file-of-the-test");
    std::fs::write(&whole, text).expect("a file of a test");
    std::fs::rename(&whole, &file).expect("the file comes into its place");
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
    let said = serving.said.changed(1);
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
/// the start counts the problems, says that such a file does not hold, and names nothing that the file
/// holds.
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
    assert!(
        said.contains("one that never loaded does not hold"),
        "{said}"
    );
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
    serving.said.changed(2);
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

/// The project file kept in the home under `name`, with the id of its number `n`, declaring the
/// folder `work` where it is given.
fn keep_declaring(home: &Path, name: &str, n: u8, work: Option<&Path>) {
    let declared = work.map_or_else(String::new, |work| {
        format!("\n[[workspace]]\npath = '{}'\n", work.display())
    });
    write(
        home,
        &format!("projects/{name}/project.toml"),
        &format!("id = \"019af463-8f9b-700{n}-8203-040506070809\"\n{declared}"),
    );
}

/// The runs of the views, newest first, each with its id, the project that it is filed under and
/// the number of its agents.
fn runs(serving: &Serving) -> Vec<(String, ProjectId, String, u32)> {
    let (status, page) = serving.get("/v1/runs");
    assert_eq!(status, 200, "{page}");
    let page: Page<RunView> = serde_json::from_value(page).expect("a page of runs");
    page.items
        .iter()
        .map(|view| {
            (
                view.run.id.to_string(),
                view.run.project,
                view.project_path.clone(),
                view.agents,
            )
        })
        .collect()
}

/// The events of the log that the query `query` of `GET /v1/events` lists, in the order of the
/// log, each read by the build of the daemon.
fn events(serving: &Serving, query: &str) -> Vec<Value> {
    let (status, page) = serving.get(&format!("/v1/events?{query}&limit=1000"));
    assert_eq!(status, 200, "{page}");
    page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .map(|item| {
            assert_eq!(item["state"], "read", "{item}");
            item["event"].clone()
        })
        .collect()
}

/// The ids of `events`.
fn ids(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|event| event["id"].as_str().expect("the id of an event").to_owned())
        .collect()
}

/// A run keeps the files that stood when it started, and a run that starts after a scan takes the
/// new ones (B11's checklist, line 3, through the join of D12). The files of the home declare the
/// folder of the work for `shop` when the first session starts in it; then they declare it for
/// `lab`, and a scan on the clock of the daemon takes them. A worker of the first session, posted
/// after the scan, lands in the first run, which stays under `shop`, and a second session in the
/// same folder opens a run under `lab`. The test reads it on the views and on the log: each run
/// starts once, under the project of the files that stood at its start, and every event of the
/// first run, the start of the worker among them, is listed under `shop` and none under `lab`. A
/// daemon that filed a run again at a later hook, by the newest files, would write a second start
/// of the first run; one that kept the old files would file the second run under `shop`.
///
/// Each run's log names, by their hashes, the versions of the definitions that stood at its start
/// (`run.defined`): the first run the project file of `shop` and the role of the home as they were
/// before the scan, and the second run the project file of `lab` and the role as they are after
/// it. A role of the home stands for both runs, so the change of its file shows the first run kept
/// on the old version and the second on the new one. Neither run names the project file of the
/// other's project, and both name the files that Hive ships alike.
#[test]
fn a_run_keeps_the_files_that_stood_at_its_start_and_a_new_run_takes_the_new_ones() {
    let home = Home::new("registry-keeps").expect("a home of the test");
    let work = home.folder().join("work");
    std::fs::create_dir_all(&work).expect("the folder of the work");
    keep_declaring(home.folder(), "shop", 1, Some(&work));
    keep_declaring(home.folder(), "lab", 2, None);
    write(home.folder(), "roles/reviewer.md", ROLE_BEFORE);
    let (shop, lab): (ProjectId, ProjectId) = (
        "019af463-8f9b-7001-8203-040506070809"
            .parse()
            .expect("an id"),
        "019af463-8f9b-7002-8203-040506070809"
            .parse()
            .expect("an id"),
    );
    let serving = Serving::start(home);
    assert_eq!(
        serving.declared(&work),
        Some(shop),
        "the files of the start declare the folder for shop"
    );
    let cwd = work.display().to_string();
    serving.hook(&serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "first",
        "cwd": cwd,
        "source": "startup",
    }));
    let opened = runs(&serving);
    let first = opened
        .first()
        .expect("the run of the first session")
        .0
        .clone();
    assert_eq!(
        opened,
        [(first.clone(), shop, "shop".to_owned(), 1)],
        "the first session opens a run under the files of the start"
    );
    let shop_before = version_in(serving.home.folder(), "projects/shop/project.toml");
    keep_declaring(serving.home.folder(), "shop", 1, None);
    keep_declaring(serving.home.folder(), "lab", 2, Some(&work));
    write(serving.home.folder(), "roles/reviewer.md", ROLE_AFTER);
    let lab_after = version_in(serving.home.folder(), "projects/lab/project.toml");
    serving.past_the_next_scan();
    serving.said.changed(3);
    let bound = Deadline::after(WAIT);
    while serving.declared(&work) != Some(lab) && !bound.passed() {
        pause(Duration::from_millis(20));
    }
    assert_eq!(
        serving.declared(&work),
        Some(lab),
        "the hub takes the files of the scan"
    );
    serving.hook(&serde_json::json!({
        "hook_event_name": "SubagentStart",
        "session_id": "first",
        "agent_id": "a1",
        "agent_type": "Explore",
    }));
    serving.hook(&serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "second",
        "cwd": cwd,
        "source": "startup",
    }));
    let filed = runs(&serving);
    let second = filed.first().expect("the newest run").0.clone();
    assert_eq!(
        filed,
        [
            (second.clone(), lab, "lab".to_owned(), 1),
            (first.clone(), shop, "shop".to_owned(), 2)
        ],
        "the newest run first: the second session under the new files, and the first run, with \
         the worker that started after the scan, under the files of its start"
    );
    let starts: Vec<(String, String)> = events(&serving, "kind=run.started")
        .iter()
        .map(|event| {
            (
                event["run"]
                    .as_str()
                    .expect("the run of a start")
                    .to_owned(),
                event["data"]["project"]
                    .as_str()
                    .expect("the project of a start")
                    .to_owned(),
            )
        })
        .collect();
    assert_eq!(
        starts,
        [
            (first.clone(), shop.to_string()),
            (second.clone(), lab.to_string())
        ],
        "each run starts once on the log, under the project of the files of its start"
    );
    let of_first = events(&serving, &format!("run={first}"));
    assert_eq!(
        of_first
            .iter()
            .filter(|event| event["kind"] == "agent.started")
            .count(),
        2,
        "the first run holds its root agent and the worker that started after the scan: {of_first:?}"
    );
    let (under_shop, under_lab) = (
        ids(&events(
            &serving,
            &format!("project={shop}&installation=false"),
        )),
        ids(&events(
            &serving,
            &format!("project={lab}&installation=false"),
        )),
    );
    for id in ids(&of_first) {
        assert!(
            under_shop.contains(&id) && !under_lab.contains(&id),
            "the event {id} of the first run is listed under shop alone"
        );
    }
    let records: Vec<(String, Vec<Value>)> = events(&serving, "kind=run.defined")
        .iter()
        .map(|event| {
            (
                event["run"]
                    .as_str()
                    .expect("the run of a record")
                    .to_owned(),
                event["data"]["definitions"]
                    .as_array()
                    .expect("the definitions of a record")
                    .clone(),
            )
        })
        .collect();
    let [(first_run, of_first), (second_run, of_second)] = records.as_slice() else {
        panic!(
            "each run's log names the definitions of its start once: {records:?}. The ingest writes run.defined from Declarations::defined, which Declared gives in crates/hive/src/daemon/defined.rs"
        );
    };
    assert_eq!(
        (first_run, second_run),
        (&first, &second),
        "the records of the two runs"
    );
    let role = |text: &str| {
        serde_json::json!({
            "kind": "role",
            "origin": {"kind": "installation"},
            "role": "reviewer",
            "version": version_of(text).as_str(),
        })
    };
    let project_file = |project: ProjectId, version: &DefinitionVersion| {
        serde_json::json!({
            "kind": "project",
            "origin": {"kind": "project", "project": project.to_string()},
            "version": version.as_str(),
        })
    };
    for (record, named, not_named, of) in [
        (
            of_first,
            [project_file(shop, &shop_before), role(ROLE_BEFORE)],
            [lab],
            "the first run, which keeps the versions of its start after the scan",
        ),
        (
            of_second,
            [project_file(lab, &lab_after), role(ROLE_AFTER)],
            [shop],
            "the second run, which names the versions after the scan",
        ),
    ] {
        for definition in &named {
            assert!(
                record.contains(definition),
                "{of} names {definition}: {record:?}. Definitions::for_run_of in crates/hive/src/daemon/defined.rs gives the files of the snapshot that filed the run"
            );
        }
        assert!(
            record
                .iter()
                .all(|definition| definition["origin"]["project"] != not_named[0].to_string()),
            "{of} names no file of the other project: {record:?}"
        );
    }
    let shipped = |record: &[Value]| -> Vec<Value> {
        record
            .iter()
            .filter(|definition| definition["origin"]["kind"] == "shipped")
            .cloned()
            .collect()
    };
    assert!(
        !shipped(of_first).is_empty() && shipped(of_first) == shipped(of_second),
        "both runs name the files that Hive ships alike: {of_first:?} {of_second:?}"
    );
    assert_ne!(
        version_of(ROLE_BEFORE),
        version_of(ROLE_AFTER),
        "the role changed"
    );
    serving.stop();
}

/// The role of the home before the scan, and after it.
const ROLE_BEFORE: &str = "---\ntier: fast\n---\nYou review a change.\n";
const ROLE_AFTER: &str = "---\ntier: deep\n---\nYou review a change.\n";

/// The version of the file at `path` below `folder`, as the registry gives it.
fn version_in(folder: &Path, path: &str) -> DefinitionVersion {
    let text = std::fs::read_to_string(folder.join(path)).expect("the file of a definition");
    version_of(&text)
}

/// A router file of a checkout of the test: its default tier `tier`, with a dial of that tier on
/// Claude Code to the model `model`, which the files of the home lack.
fn routed(tier: &str, model: &str) -> String {
    format!(
        "[default]\ntier = \"{tier}\"\n\n[tiers.claude-code]\n{tier} = {{ model = \"{model}\", effort = \"low\" }}\n"
    )
}

/// The decision of the list of the router for the session of each project, by the id of the
/// project, once the list holds a session of each of `projects` and that of the first is decided,
/// within [`WAIT`]: the pass of shadow mode that decides a session runs after its hook is answered
/// (the module doc of `daemon/router.rs`).
fn decisions_of(serving: &Serving, projects: &[&str]) -> BTreeMap<String, String> {
    let bound = Deadline::after(WAIT);
    loop {
        let (status, page) = serving.get("/v1/router/sessions?limit=100");
        assert_eq!(status, 200, "{page}");
        let decided: BTreeMap<String, String> = page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .map(|item| {
                (
                    item["project"].as_str().expect("a project").to_owned(),
                    item["decision"].to_string(),
                )
            })
            .collect();
        // A pass decides one session after another, so the list may name one before the router said
        // anything of it.
        if projects.iter().all(|project| {
            decided
                .get(*project)
                .is_some_and(|decision| !decision.contains("\"undecided\""))
        }) && projects
            .first()
            .and_then(|first| decided.get(*first))
            .is_some_and(|decision| decision.contains("\"decided\""))
        {
            return decided;
        }
        assert!(
            !bound.passed(),
            "the list of the router holds no session of each project within {WAIT:?}: {decided:?}"
        );
        pause(Duration::from_millis(20));
    }
}

/// A session that starts below a checkout is decided in shadow mode by the router file of that
/// checkout, which the files of the home lack (D15 of B19), by the pass after the hook that starts
/// it, though no scan gave the hub the checkout yet. A session whose checkout's router file never
/// loaded waits, and the list names the file (D14 of B19); once the file loads, the start of the daemon after a
/// restart, whose registry holds the home alone, decides it by that file, and decides the first
/// session nothing again. A decision made on the files of the home alone would name the shipped
/// default, the tier `standard`, and neither model of the checkouts.
#[test]
fn a_session_below_a_checkout_is_decided_in_shadow_by_the_router_file_of_the_checkout() {
    let work = Home::new("registry-checkouts").expect("a folder of the work of the test");
    let projects = [
        "019af463-8f9b-7003-8203-040506070809",
        "019af463-8f9b-7004-8203-040506070809",
    ];
    let (first, second) = (work.folder().join("first"), work.folder().join("second"));
    for (checkout, (id, name)) in [&first, &second]
        .into_iter()
        .zip(projects.iter().zip(["first", "second"]))
    {
        std::fs::create_dir_all(checkout.join("src")).expect("the folders of a checkout");
        write(
            checkout,
            ".hive/project.toml",
            &format!("id = \"{id}\"\nname = \"{name}\"\n"),
        );
    }
    write(
        &first,
        ".hive/router.toml",
        &routed("deep", "claude-first-checkout"),
    );
    write(&second, ".hive/router.toml", "[default\n");
    let serving = Serving::start(Home::new("registry-router").expect("a home of the test"));
    // The second session starts first, so the pass that decides the first has asked the second.
    for (session, checkout) in [("second", &second), ("first", &first)] {
        let hook = serde_json::json!({
            "hook_event_name": "SessionStart",
            "session_id": session,
            "cwd": checkout.join("src").display().to_string(),
            "source": "startup",
        });
        serving.hook(&hook);
    }
    let at_the_hooks = decisions_of(&serving, &projects);
    let first_decided = &at_the_hooks[projects[0]];
    assert!(
        first_decided.contains("\"decided\"")
            && first_decided.contains("claude-first-checkout")
            && first_decided.contains("\"deep\""),
        "decided at the hook by the router file of its checkout: {first_decided}"
    );
    assert!(
        at_the_hooks[projects[1]].contains("\"waits\"")
            && at_the_hooks[projects[1]].contains("router.toml never loaded"),
        "a router file of the checkout that never loaded withholds the policy: {}",
        at_the_hooks[projects[1]]
    );

    write(
        &second,
        ".hive/router.toml",
        &routed("fast", "claude-second-checkout"),
    );
    let serving = serving.restarted();
    let at_the_start = decisions_of(&serving, &projects);
    let second_decided = &at_the_start[projects[1]];
    assert!(
        second_decided.contains("\"decided\"")
            && second_decided.contains("claude-second-checkout")
            && second_decided.contains("\"fast\""),
        "decided at the start by the router file of its checkout: {second_decided}"
    );
    assert_eq!(
        at_the_start[projects[0]], *first_decided,
        "the start decides the first session nothing again"
    );
    serving.stop();
}

/// Three checkouts lose their project files while the daemon runs: the top of a repository, a folder without
/// git, and one below the top of a repository. After a restart of the daemon a session that starts in a folder of
/// one waits for the file, though the folder shows no checkout any more, since the home keeps which checkouts the
/// daemon had read (`daemon/defined/kept.rs`).
#[test]
fn a_restart_ends_no_wait_for_a_checkout_that_lost_its_project_file() {
    let work = Home::new("registry-kept-work").expect("a folder of the work of the test");
    let names = ["stays", "loses", "plain", "deep"];
    let projects = [5, 6, 7, 8].map(|n| format!("019af463-8f9b-700{n}-8203-040506070809"));
    let work = work.folder();
    let folders = [
        work.join("stays"),
        work.join("loses"),
        work.join("plain"),
        work.join("whole").join("deep"),
    ];
    for (checkout, (id, name)) in folders.iter().zip(projects.iter().zip(names)) {
        let project = format!("id = \"{id}\"\nname = \"{name}\"\n");
        write(checkout, ".hive/project.toml", &project);
        std::fs::create_dir(checkout.join("src")).expect("a folder of the checkout");
    }
    // The log names the top of a repository by its git folder.
    for top in ["stays", "loses", "whole"] {
        std::fs::create_dir(work.join(top).join(".git")).expect("a git folder");
    }
    let [stays, lose @ ..] = &folders;
    let starts = |serving: &Serving, when: &str| {
        // The one that keeps its file starts last, so the pass that decides it has asked the others.
        for checkout in lose.iter().chain([stays]) {
            let name = checkout.file_name().expect("a name").to_string_lossy();
            serving.hook(&serde_json::json!({
                "hook_event_name": "SessionStart",
                "session_id": format!("{when}-{name}"),
                "cwd": checkout.join("src").display().to_string(),
                "source": "startup",
            }));
        }
    };
    let serving = Serving::start(Home::new("registry-kept").expect("a home of the test"));
    starts(&serving, "before");
    let bound = Deadline::after(WAIT);
    let file = serving.home.folder().join("checkouts.json");
    while !std::fs::read_to_string(&file)
        .is_ok_and(|kept| names.iter().all(|name| kept.contains(name)))
    {
        assert!(
            !bound.passed(),
            "no scan kept the checkouts within {WAIT:?}"
        );
        serving.past_the_next_scan();
        pause(Duration::from_millis(20));
    }
    for checkout in lose {
        std::fs::remove_file(checkout.join(".hive").join("project.toml")).expect("the file goes");
    }

    let serving = serving.restarted();
    starts(&serving, "after");
    let bound = Deadline::after(WAIT);
    let of_the_other = loop {
        let (status, page) = serving.get("/v1/router/sessions?limit=100");
        assert_eq!(status, 200, "{page}");
        let items = page["items"].as_array().expect("the items of a page");
        let decided = |item: &&Value| {
            item["project"] == projects[0] && item["decision"].to_string().contains("\"decided\"")
        };
        if items.iter().filter(decided).count() == 2 {
            let other = |item: &&Value| projects.iter().all(|project| item["project"] != *project);
            let other: Vec<String> = (items.iter().filter(other))
                .map(|item| item["decision"].to_string())
                .collect();
            break other;
        }
        assert!(!bound.passed(), "no pass decided within {WAIT:?}: {page}");
        pause(Duration::from_millis(20));
    };
    assert_eq!(
        of_the_other.len(),
        lose.len(),
        "each is filed as unfiled work"
    );
    for decision in of_the_other {
        assert!(
            !decision.contains("\"decided\""),
            "a session waits for the project file that its checkout lost: {decision}"
        );
    }
    serving.stop();
}

/// A session starts in a checkout whose project file does not load, so it is filed under no project, and the checkout
/// moves away. The daemon says that the session waits for it, and so does the next one, since the home keeps such a
/// checkout while the log knows a session of it that lives, and for a time after its end (`daemon/defined/kept.rs`).
#[test]
fn a_restart_forgets_no_checkout_that_is_gone_while_a_session_of_it_lives() {
    let work = Home::new("registry-gone-work").expect("a folder of the work of the test");
    let shop = work.folder().join("shop");
    write(&shop, ".hive/project.toml", "id = ");
    let hook = |event: &str| {
        serde_json::json!({
            "hook_event_name": event,
            "session_id": "s1",
            "cwd": shop.display().to_string(),
            "source": "startup",
            "reason": "exit",
        })
    };
    let serving = Serving::start(Home::new("registry-gone").expect("a home of the test"));
    serving.hook(&hook("SessionStart"));
    // What the file says of the checkout: whether it is gone, and whether a time ends that.
    let kept = |serving: &Serving| {
        let text = std::fs::read(serving.home.folder().join("checkouts.json")).ok()?;
        let kept: Value = serde_json::from_slice(&text).ok()?;
        let shop = kept["checkouts"].as_array()?.first()?.clone();
        Some((!shop["gone"].is_null(), !shop["until"].is_null()))
    };
    let waits = |serving: &Serving, for_what: &dyn Fn(&Serving) -> bool, what: &str| {
        let bound = Deadline::after(WAIT);
        while !for_what(serving) {
            assert!(
                !bound.passed(),
                "{what} within {WAIT:?}: {:?}",
                kept(serving)
            );
            serving.past_the_next_scan();
            pause(Duration::from_millis(20));
        }
    };
    waits(
        &serving,
        &|serving| kept(serving) == Some((false, false)),
        "it is kept",
    );
    std::fs::rename(&shop, work.folder().join("left")).expect("the checkout moves");
    let said = |serving: &Serving| {
        let text = serving.said.text();
        text.contains("is gone with its folder, and 1 sessions that began in it")
    };
    waits(&serving, &said, "the daemon says it");
    assert_eq!(kept(&serving), Some((true, false)));

    let serving = serving.restarted();
    waits(&serving, &said, "the next daemon says it");
    assert_eq!(kept(&serving), Some((true, false)));
    serving.hook(&hook("SessionEnd"));
    waits(
        &serving,
        &|serving| kept(serving) == Some((true, true)),
        "its end is seen",
    );
    serving.stop();
}

/// A file of one rule, `name`, that refuses the call of a tool and closes its point while the
/// daemon does not answer.
fn a_rule(name: &str) -> String {
    format!(
        "[[rule]]\nname = \"{name}\"\nat = [\"tool.before_call\"]\ndo = \"deny\"\nreason = \"a reason of the test\"\nunreachable = \"closed\"\n"
    )
}

/// Whether a rule of the name `rule` that comes `from` there is one that the tests here weigh: a rule
/// of the file, the one that holds what a refused file would decide, and the one that keeps the
/// answers the person's. The list may hold more that are built into Hive.
fn weighed(rule: &str, from: &Origin) -> bool {
    let built_in = [hive::rules::start::HELD, hive_rules::guard::answers::NAME];
    *from == Origin::File || built_in.contains(&rule)
}

impl Serving {
    /// The names of the rules of the list in force, in their order ([`weighed`]).
    fn in_force(&self) -> Vec<String> {
        let rules = self
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .rules()
            .expect("the daemon keeps the rules of its home");
        let list = rules.asker().in_force();
        list.rules()
            .filter(|(rule, from)| weighed(rule.name().as_str(), from))
            .map(|(rule, _)| rule.name().as_str().to_owned())
            .collect()
    }

    /// The names of the rules of the table that the home holds for the shim, in their order
    /// ([`weighed`]).
    fn published(&self) -> Vec<String> {
        hive::rules::table::read(self.home.folder())
            .expect("the daemon published the table of its rules")
            .rules
            .iter()
            .filter(|row| weighed(row.name.as_str(), &row.from))
            .map(|row| row.name.as_str().to_owned())
            .collect()
    }
}

/// The start puts the list of the home's file of rules in force and publishes its table before it
/// serves, and a home without that file has a list of no rule. A scan that finds the file changed
/// puts its new list in force and publishes that one, while the daemon serves.
#[test]
fn the_rules_of_the_home_are_in_force_from_the_start_and_a_scan_takes_their_file_again() {
    let serving = Serving::start(Home::new("registry-rules").expect("a home of the test"));
    assert_eq!(serving.in_force(), Vec::<String>::new(), "no file, no rule");
    assert_eq!(serving.published(), Vec::<String>::new());
    write(
        serving.home.folder(),
        "rules.toml",
        &a_rule("no-force-push"),
    );
    serving.past_the_next_scan();
    let bound = Deadline::after(WAIT);
    while serving.published().is_empty() && !bound.passed() {
        pause(Duration::from_millis(20));
    }
    assert_eq!(serving.published(), ["no-force-push"], "taken by the scan");
    assert_eq!(serving.in_force(), ["no-force-push"]);
    let serving = serving.restarted();
    assert_eq!(serving.in_force(), ["no-force-push"], "taken by the start");
    assert_eq!(serving.published(), ["no-force-push"]);
    serving.stop();
}

/// A start whose file of rules is refused serves all the same: the list in force holds what the
/// rules of the file would decide, the table says so to the shim, and the daemon says why. A scan
/// that finds the file mended puts its list in force, and one that finds it refused again leaves
/// that list and says that the file has a problem.
#[test]
fn a_refused_file_of_rules_is_said_and_held_until_a_scan_finds_it_mended() {
    let home = Home::new("registry-refused").expect("a home of the test");
    // An agent on a point that every request passes.
    let refused = "[[rule]]\nname = \"look\"\nat = [\"tool.before_call\"]\ndo = \"template\"\ntemplate = \"look\"\nruns = \"agent\"\nlimit = \"30m\"\n";
    write(home.folder(), "rules.toml", refused);
    let serving = Serving::start(home);
    let said = serving
        .said
        .line_with("the file of rules is refused at the start of the daemon");
    assert!(said.contains("is held and asked of the person"), "{said}");
    serving
        .said
        .line_with("an agent stands only on a point of minutes");
    assert_eq!(serving.in_force(), [hive::rules::start::HELD]);
    assert_eq!(serving.published(), [hive::rules::start::HELD]);
    assert_eq!(serving.get("/v1/projects").0, 200, "the daemon serves");
    write(
        serving.home.folder(),
        "rules.toml",
        &a_rule("no-force-push"),
    );
    serving.past_the_next_scan();
    let bound = Deadline::after(WAIT);
    while serving.published() != ["no-force-push"] && !bound.passed() {
        pause(Duration::from_millis(20));
    }
    assert_eq!(serving.in_force(), ["no-force-push"], "the mended file");
    write(serving.home.folder(), "rules.toml", refused);
    serving.past_the_next_scan();
    serving.said.line_with(
        "each run that starts from now on takes them; hive daemon: the definition files have 1 problem",
    );
    assert_eq!(serving.in_force(), ["no-force-push"], "the list stays");
    assert_eq!(serving.published(), ["no-force-push"]);
    serving.stop();
}

/// A start that cannot write the table of its rules serves and says so, and a scan that finds no
/// file changed writes it once it can, so that the shim closes the points of the list again
/// without a restart or an edit of the file.
#[test]
fn a_table_of_rules_that_the_start_could_not_write_is_written_by_a_later_scan() {
    let home = Home::new("registry-unwritten").expect("a home of the test");
    write(home.folder(), "rules.toml", &a_rule("no-force-push"));
    // A file where the folder of the table would stand, so that the table cannot be written.
    let blocked = home.folder().join(hive::rules::table::FOLDER);
    std::fs::write(&blocked, b"not a folder").expect("the file of the test");
    let serving = Serving::start(home);
    serving
        .said
        .line_with("the table of the rules in force was not written");
    assert_eq!(serving.in_force(), ["no-force-push"], "the daemon answers");
    std::fs::remove_file(&blocked).expect("the file of the test goes");
    serving.past_the_next_scan();
    serving
        .said
        .line_with("the table of the rules in force is written now");
    assert_eq!(serving.published(), ["no-force-push"]);
    serving.stop();
}

/// The rule that keeps the answers to the items of the inbox with the person stands in the list
/// of the daemon where its door says that the setting steer is on, which is where the daemon
/// takes such answers, and nowhere else. So the setting does not go on without the rule: a turn
/// on changes neither before the next start, and that start both. A turn off holds at once, and the
/// rule, which only refuses, stays until the next start.
#[test]
fn the_rule_of_the_answers_goes_on_with_steer_and_never_after_it() {
    let mut serving = Serving::start(Home::new("registry-answers").expect("a home of the test"));
    let rule = hive_rules::guard::answers::NAME.to_owned();
    let holds = |serving: &Serving| {
        let hub = serving.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let steer = hub.door().steer;
        drop(hub);
        assert_eq!(serving.in_force().contains(&rule), steer, "the list");
        assert_eq!(serving.published().contains(&rule), steer, "the table");
        steer
    };
    for on in [false, true] {
        assert_eq!(holds(&serving), on);
        let (status, said) = serving.ask("POST", hive::daemon::paths::STEER_ON);
        assert_eq!(status, 200, "steer is turned on: {said}");
        assert_eq!(holds(&serving), on, "the daemon that runs holds it");
        serving = serving.restarted();
    }
    serving.stop();
}
