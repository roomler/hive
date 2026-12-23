//! The export of telemetry (block B21, `hive_api::export`) as a part of the daemon (`parts.rs`).
//!
//! It starts where the file `export.toml` stands in the home, and does nothing where it does not.
//! A file that cannot be read, or that does not read as the settings of the export, keeps the
//! export off: the daemon says why in its log and goes on. A change of the file takes effect at the
//! next start.
//!
//! Where it starts, it is given a reader of the log of its own, the clock of the daemon, the zone
//! of the installation, the price table by which the projection of cost counts, and the names of
//! the projects and of the nodes as the files of the person say them at its start. It runs on a
//! thread of its own, which reads the whole log first and then follows it: it wakes when the log
//! grows, when a time that the export asked for comes on the timer of real time, or when the daemon
//! stops. So nothing of the ingest waits for it, and a collector that cannot be reached holds back
//! the export alone.
//!
//! It keeps its state in `export/state.json` in the home, written whole as the daemon writes its
//! own files. A missing file is no state kept, as before the first switch-on, and never an error.
//! What it says goes to the log of the daemon, one line for each change.
//!
//! # The stop
//!
//! The daemon stops it before the store stops: the stop wakes its thread, shuts the socket of a
//! post in flight, and waits for the thread to end. A post ends within a slice of the transport,
//! a fifth of a second, and the time to shut its socket, and the later posts of the pass in hand
//! are refused at once; a stop while the export starts waits besides for its first read of the
//! whole log. Its reader goes with the thread, before the store closes.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use hive_api::export::otlp::http::{self, Http};
use hive_api::export::privacy::Built;
use hive_api::export::settings::{self, Settings};
use hive_api::export::spans::Names;
use hive_api::export::state::Kept;
use hive_api::export::{Exporter, Given, Said, Say, Wake, Woken};
use hive_api::server::read::World;
use hive_api::server::views::project_path;
use hive_core::clock::Clock;
use hive_core::id::{NodeId, ProjectId};
use hive_core::spine::Project;
use hive_core::time::Timestamp;
use hive_store::projections::cost::day::Zone;
use tokio::sync::watch;

use super::diagnostics::Diagnostics;
use super::home::{make_own_folder, write_own};
use super::live::Watch;
use super::parts::{Part, Stands, With, stays};
use super::sources::Deadline;

/// The file of the home that switches the export on.
pub const SETTINGS: &str = "export.toml";

/// The folder of the home that holds the state of the export.
pub const FOLDER: &str = "export";

/// The file of that folder that holds the state.
pub const STATE: &str = "state.json";

/// The export, as a part of the daemon: off until [`Part::start`] finds its settings.
#[derive(Default)]
pub struct Export {
    running: Option<Running>,
    /// What it was told of its home ([`Part::home_stands`]).
    stands: Option<Stands>,
}

/// An export that started.
struct Running {
    /// Its thread.
    thread: JoinHandle<()>,
    /// What wakes the thread at the stop.
    stop: watch::Sender<bool>,
    /// What shuts the post in flight at the stop.
    transport: http::Stop,
}

impl Export {
    /// Whether it started and has not stopped.
    pub fn is_on(&self) -> bool {
        self.running.is_some()
    }
}

impl Part for Export {
    fn name(&self) -> &'static str {
        "export"
    }

    fn home_stands(&mut self, stands: &Stands) {
        self.stands = Some(Arc::clone(stands));
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        let Some(settings) = settings(with.home, with.port, with.diagnostics) else {
            return Ok(());
        };
        let known = with.log.known();
        let watch = with.log.watch();
        let reader = with.log.reader()?;
        let clock = Arc::clone(with.clock);
        let http = Http::new(
            settings.endpoint.clone(),
            settings.headers.clone(),
            Arc::clone(&clock),
        );
        let transport = http.stop();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let (stop, stopped) = watch::channel(false);
        let given = Given {
            reader,
            clock: Arc::clone(&clock),
            settings,
            kept: Box::new(StateFile::of(
                with.home,
                self.stands.clone().unwrap_or_else(stays),
            )),
            names: Box::new(Named::of(&known.world)),
            prices: known.prices,
            zone: Zone::named(&known.zone).unwrap_or_else(|_| Zone::utc()),
            transport: Box::new(http),
            door: Box::new(Built),
            say: Box::new(Saying(with.diagnostics.clone())),
        };
        let diagnostics = with.diagnostics.clone();
        let thread = thread::Builder::new()
            .name("export".to_owned())
            .spawn(move || {
                let mut waking = Waking {
                    runtime,
                    watch,
                    stopped,
                    clock,
                };
                match Exporter::start(given) {
                    Ok(exporter) => exporter.run(&mut waking),
                    Err(error) => diagnostics.say(format!(
                        "hive daemon: the export did not start, and stays off until the next start: {error}"
                    )),
                }
            })?;
        self.running = Some(Running {
            thread,
            stop,
            transport,
        });
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.send_replace(true);
            running.transport.stop();
            let _ = running.thread.join();
        }
    }
}

/// The settings in the home, or `None` where the export is off: where the file is not there, and,
/// said in the log, where it cannot be read or does not read as settings.
fn settings(home: &Path, port: u16, diagnostics: &Diagnostics) -> Option<Settings> {
    let path = home.join(SETTINGS);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => {
            diagnostics.say(format!(
                "hive daemon: the export is off, since {} could not be read: {error}",
                path.display()
            ));
            return None;
        }
    };
    match settings::read(&bytes, Some(port)) {
        Ok(settings) => Some(settings),
        Err(error) => {
            diagnostics.say(format!(
                "hive daemon: the export is off, since {} does not read: {error}",
                path.display()
            ));
            None
        }
    }
}

/// The state of the export in `export/state.json` of the home.
struct StateFile {
    folder: PathBuf,
    file: PathBuf,
    /// Whether the home at the path is still the daemon's: the state of another daemon stays.
    stands: Stands,
}

impl StateFile {
    fn of(home: &Path, stands: Stands) -> Self {
        let folder = home.join(FOLDER);
        Self {
            file: folder.join(STATE),
            folder,
            stands,
        }
    }
}

impl Kept for StateFile {
    fn load(&mut self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(&self.file) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn save(&mut self, bytes: &[u8]) -> io::Result<()> {
        if !(self.stands)() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the home of the daemon was deleted or replaced under it",
            ));
        }
        make_own_folder(&self.folder)?;
        write_own(&self.file, bytes)
    }
}

/// The names of the projects and of the nodes, as the files of the person said them at the start
/// of the export.
struct Named {
    projects: Vec<Project>,
    nodes: BTreeMap<NodeId, String>,
}

impl Named {
    fn of(world: &World) -> Self {
        Self {
            projects: world
                .projects
                .last()
                .map(|(_, projects)| projects.clone())
                .unwrap_or_default(),
            nodes: world
                .nodes
                .iter()
                .filter_map(|(node, name)| name.clone().map(|name| (*node, name)))
                .collect(),
        }
    }
}

impl Names for Named {
    fn project(&self, project: ProjectId) -> Option<String> {
        self.projects
            .iter()
            .any(|known| known.id == project)
            .then(|| project_path(&self.projects, project))
    }

    fn node(&self, node: NodeId) -> Option<String> {
        self.nodes.get(&node).cloned()
    }
}

/// What the export says, as lines of the log of the daemon.
struct Saying(Diagnostics);

impl Say for Saying {
    fn say(&mut self, said: &Said) {
        self.0.say(format!("hive daemon: {}", line(said)));
    }
}

/// The line that says `said`, with no header and no body in it.
fn line(said: &Said) -> String {
    match said {
        Said::On {
            endpoint,
            names_in_clear,
            headers_in_clear,
        } => {
            let clear = match (names_in_clear, headers_in_clear) {
                (false, _) => "",
                (true, false) => {
                    ", a host off the node, to which the names of runs, agents, projects and nodes go in clear"
                }
                (true, true) => {
                    ", a host off the node, to which the names of runs, agents, projects and nodes go in clear, and the headers with them"
                }
            };
            format!("the export sends traces and metrics to {endpoint}{clear}")
        }
        Said::Afresh { why } => {
            format!("the kept state of the export did not read, so it sends from now: {why}")
        }
        Said::Unread { why } => format!(
            "the kept state of the export could not be read, so it sends from now and tries the state again at each pass: {why}"
        ),
        Said::Ahead { since } => format!(
            "the kept time of the switch-on of the export, {since}, stands after now, so the export takes now"
        ),
        Said::Behind { signal, why } => format!(
            "the export is behind with its {}, and tries again after a wait: {why}",
            signal_name(*signal)
        ),
        Said::Refused { signal, status } => format!(
            "the collector refused the {} of the export with the status {status}, which the export tries again at the longest wait",
            signal_name(*signal)
        ),
        Said::Dropped { status, spans } => format!(
            "the collector refused a batch of {spans} spans for good with the status {status}, and the export dropped it"
        ),
        Said::Partly { refused } => {
            format!("the collector took a batch of the export and refused {refused} of its items")
        }
        Said::Held { spans } => {
            format!("the door held a batch of {spans} spans of the export, which was not sent")
        }
        Said::CaughtUp { signal } => format!(
            "the collector takes the {} of the export again",
            signal_name(*signal)
        ),
        Said::Failed { why } => {
            format!("a pass of the export failed, and the export tries again after a wait: {why}")
        }
        other => format!("the export: {other:?}"),
    }
}

/// The name of a signal in a line.
fn signal_name(signal: hive_api::export::otlp::Signal) -> &'static str {
    match signal {
        hive_api::export::otlp::Signal::Traces => "traces",
        hive_api::export::otlp::Signal::Metrics => "metrics",
    }
}

/// What wakes the export between two passes: the growth of the log, a time of the clock of the
/// daemon on the timer of real time, or the stop.
struct Waking {
    runtime: tokio::runtime::Runtime,
    watch: Watch,
    stopped: watch::Receiver<bool>,
    clock: Arc<dyn Clock>,
}

impl Wake for Waking {
    fn wait(&mut self, until: Option<Timestamp>) -> Woken {
        let Self {
            runtime,
            watch,
            stopped,
            clock,
        } = self;
        if *stopped.borrow_and_update() {
            return Woken::Stop;
        }
        let wait = until.map(|until| {
            let left = until.since(clock.now()).map_or(0, |left| left.as_millis());
            std::time::Duration::from_millis(left)
        });
        runtime.block_on(async {
            let due = async {
                match wait {
                    Some(wait) => Deadline::after(wait).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                _ = stopped.changed() => Woken::Stop,
                grown = watch.grown() => if grown { Woken::Grown } else { Woken::Stop },
                () = due => Woken::Due,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    use hive_api::export::otlp::http::{IO, SLICE};
    use hive_core::clock::SimulatedClock;
    use hive_core::time::Duration;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;
    use crate::daemon::diagnostics::Queue;
    use hive_store::contract::MemoryStore;

    use crate::daemon::hub::Hub;
    use crate::daemon::hub::testing::hub_with;
    use crate::daemon::served::{Through, Write};

    /// A port of the loopback address that the daemon of a test does not serve on.
    const PORT: u16 = 9;

    /// The clock of a test.
    fn clock() -> Arc<SimulatedClock> {
        Arc::new(SimulatedClock::new(
            "2030-01-07T10:00:00.000Z".parse().expect("a time"),
        ))
    }

    /// The start of a run, invented, at the time of [`clock`].
    const RUN: &str = r#"{"id":"01b8fbd1-2d00-725e-807a-9950676169c3","at":"2030-01-07T10:00:00.000Z","node":"01b8fbd1-2d00-73cb-a1e4-59320dd7044c","source":"hive","run":"01b8fbd1-2d00-77cb-84a1-33c2d0f653fc","agent":null,"session":null,"turn":null,"actor":{"kind":"person","person":"01b8fbd1-2d00-7698-8080-bab12a02953a"},"kind":"run.started","version":1,"data":{"project":"01b8fbd1-2d00-73d3-bb66-6a1e21da3fda","name":"invented","trigger":"person","parent":null,"step":null,"loop":null,"shape":null,"ticket":null,"owner":"01b8fbd1-2d00-7698-8080-bab12a02953a"}}"#;

    /// Starts `export` in `home` on `clock`, beside a hub over a store in memory whose log holds
    /// the start of one run. It gives the queue of the writer of diagnostics of the part, and the
    /// hub, which the test holds while the export runs: the growth of its log ends with it, and the
    /// export takes that end for the stop of the daemon.
    fn started(
        export: &mut Export,
        home: &Path,
        clock: &Arc<SimulatedClock>,
    ) -> (io::Result<()>, Queue, Arc<Mutex<Hub<MemoryStore>>>) {
        let hub = Arc::new(Mutex::new(hub_with(21, |parts, _| Hub::new(parts)).hub));
        hub.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .grow(vec![RUN.to_owned()])
            .unwrap_or_else(|_| panic!("the log of the hub grows"));
        let clock: Arc<dyn Clock> = Arc::clone(clock) as Arc<dyn Clock>;
        let (diagnostics, queue) = Diagnostics::new();
        let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
        let started = export.start(&With {
            home,
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &*hub,
            grace: std::time::Duration::ZERO,
        });
        (started, queue, hub)
    }

    /// The export keeps no state in the home at the path once that is another daemon's, or none.
    #[test]
    fn a_state_is_not_kept_in_a_home_that_is_another() {
        let home = TestHome::new("export-replaced").expect("a home of the test");
        let file = home.folder().join(FOLDER).join(STATE);
        let mut gone = StateFile::of(home.folder(), Arc::new(|| false));
        gone.save(b"{\"kept\":1}").expect_err("the home is gone");
        assert!(!home.folder().join(FOLDER).exists(), "it makes no folder");
        let mut other = StateFile::of(home.folder(), stays());
        other.save(b"{\"kept\":2}").expect("the state is kept");
        gone.save(b"{\"kept\":1}").expect_err("the home is another");
        assert_eq!(fs::read(file).expect("the state"), b"{\"kept\":2}");
    }

    /// The state of a home that holds no file of it reads as none kept, never as an error, and a
    /// state that was kept reads back, in a folder of its own that the save makes.
    #[test]
    fn a_missing_state_reads_as_none_and_a_kept_one_reads_back() {
        let home = TestHome::new("export-state").expect("a home of the test");
        let mut state = StateFile::of(home.folder(), stays());
        assert_eq!(state.load().expect("a missing file is no error"), None);
        state.save(b"{\"kept\":1}").expect("the state is kept");
        assert!(home.folder().join(FOLDER).join(STATE).is_file());
        assert_eq!(
            state.load().expect("the kept state reads"),
            Some(b"{\"kept\":1}".to_vec())
        );
    }

    /// The export is off in a home without `export.toml`, and in one whose file does not read as
    /// its settings, and the start of the daemon goes on in both.
    #[test]
    fn the_export_is_off_without_its_settings_and_where_they_do_not_read() {
        let home = TestHome::new("export-off").expect("a home of the test");
        let clock = clock();
        let mut export = Export::default();
        let (begun, queue, _hub) = started(&mut export, home.folder(), &clock);
        begun.expect("the start goes on");
        assert!(!export.is_on(), "no export.toml, no export");
        assert_eq!(
            queue.taken(),
            "",
            "the daemon says nothing of an export that is off"
        );
        fs::write(home.folder().join(SETTINGS), "endpoint = 3\n").expect("the file is written");
        let (begun, queue, _hub) = started(&mut export, home.folder(), &clock);
        begun.expect("the start goes on");
        assert!(
            !export.is_on(),
            "settings that do not read keep the export off"
        );
        let said = queue.taken();
        assert!(
            said.contains("the export is off, since") && said.contains("does not read"),
            "{said}"
        );
        export.stop();
    }

    /// The export starts where `export.toml` stands, and its stop ends a post in flight to a
    /// collector that never answers well within the bound of that post's read, [`IO`]: a slice of
    /// the transport and the time to shut its socket, with a margin for a busy machine.
    #[test]
    fn the_export_starts_with_its_settings_and_its_stop_ends_a_post_in_flight() {
        let home = TestHome::new("export-on").expect("a home of the test");
        let clock = clock();
        // A collector that takes the connection and never reads or answers.
        let deaf = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = deaf.local_addr().expect("its address").port();
        let (accepted, taken) = mpsc::channel();
        let holding = thread::spawn(move || {
            let held = deaf.accept().map(|(stream, _)| stream);
            let _ = accepted.send(());
            held
        });
        fs::write(
            home.folder().join(SETTINGS),
            format!("endpoint = \"http://127.0.0.1:{port}\"\nsettle = 1\ninterval = 1\n"),
        )
        .expect("the file is written");
        let mut export = Export::default();
        let (begun, queue, _hub) = started(&mut export, home.folder(), &clock);
        begun.expect("the export starts");
        assert!(export.is_on(), "export.toml switches the export on");
        // The run is due once it has been still for a second on the clock of the export, which
        // the test moves a second at a time until the post comes, a hundred times at most.
        let posted = (0..100).any(|_| {
            clock.advance(Duration::from_millis(1000).expect("a second"));
            taken.recv_timeout(SLICE).is_ok()
        });
        assert!(
            posted,
            "the export posts the run once it is due; it said: {}",
            queue.taken()
        );
        let (ended, end) = mpsc::channel();
        let stopping = thread::spawn(move || {
            export.stop();
            let _ = ended.send(());
            export
        });
        assert!(
            end.recv_timeout(IO / 2).is_ok(),
            "the stop ends the post in flight within a slice of {SLICE:?} and the time to shut its socket, well before the bound of its read"
        );
        let export = stopping.join().expect("the stop");
        assert!(!export.is_on());
        let kept = fs::read_to_string(home.folder().join(FOLDER).join(STATE)).unwrap_or_default();
        assert!(
            kept.contains("\"since\":\"2030-01-07T10:00"),
            "the export keeps the time of its switch-on by the clock of the daemon: {kept}"
        );
        drop(holding.join());
    }
}
