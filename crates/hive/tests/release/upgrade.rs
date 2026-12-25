//! The check of an upgrade: the release before, installed over a home that holds the twelve hours
//! of `ep-7` that its own store wrote ([`super::sample`]), and this release set up over it.
//!
//! The job `upgrade` of `release.yml` fetches the archive of the release before from the forge
//! and the sample that the job `sample` wrote from the checkout of the tag before, and runs these
//! tests through `just release-upgrade`, where `HIVE_UPGRADE_SAMPLE` names the folder of the
//! sample, `HIVE_UPGRADE_BEFORE` the archive of the release before and `HIVE_RELEASE_CHECK` the
//! archive of this release. Without `HIVE_UPGRADE_SAMPLE` each test passes at once.
//!
//! Each install lies under a prefix and a home in a folder of the check, with neither the path nor
//! the start at logon (`--no-path --no-logon`), so the check changes nothing of the user's and runs
//! on any machine: the install with the user's own defaults is the check of [`super::install`].
//! The harness is the fake harness of the test kit, on the path as `claude`, with a profile in the
//! folder of the check.
//!
//! The sample is the whole home, its ids beside its store, and it is put in place before the
//! release before is set up over it, as a person's home stands when they upgrade: the key of the
//! record of the profile that setup writes is derived from the node of the home, so a home whose
//! ids changed after setup holds no record of its profile for undo. Hive itself makes the folder of
//! that home, as it made the person's: one that the test made would take the rights of the folder
//! above it, in which others may write on the drive of a runner, and the doctor says so.
//!
//! The installed daemon reads the clock of the system, on whose day no checkpoint of `ep-7` lies,
//! so the views are read once it has stopped, from a daemon of this build on the upgraded home,
//! in the process of the test, on the simulated clock at the last checkpoint of the log and in
//! the world of the bench, as `tests/daemon/examples.rs` holds the views of each golden log.

use std::ffi::OsString;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration as Wait;

use hive::cli::client::read_answer;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::write_own_file;
use hive::daemon::hub::{Given, ONLINE_AFTER_REPORT_MS};
use hive::daemon::listen::{Config, Started, serve, start_given};
use hive_api::contract::views::{
    AccountView, AgentView, NodeView, Page, PlacementView, ProjectView, RunView, SessionView,
};
use hive_api::server::read::World;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::cost::Count;
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Entry, Reader as _, Scope, Store as _};
use hive_store::sqlite::FILE;
use hive_store::sqlite::schema;
use hive_testkit::fake::args;
use hive_testkit::fake::install::Folder;
use hive_testkit::golden::samples::Sample;
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog};
use hive_testkit::runner::bench;
use serde::de::DeserializeOwned;
use tokio::sync::oneshot;

use super::CHECK_VAR;
use super::install::{outcome, said};
use super::sample::{opened, write};

/// The variable that names the folder of the sample that the release before wrote.
const SAMPLE_VAR: &str = "HIVE_UPGRADE_SAMPLE";

/// The variable that names the archive of the release before.
const BEFORE_VAR: &str = "HIVE_UPGRADE_BEFORE";

/// The most that the check waits for the daemon of this build to start, to answer and to stop.
const WAIT: Wait = Wait::from_secs(60);

/// The most that the daemon of the release before may take to refuse a database.
const REFUSED_WITHIN: Wait = Wait::from_secs(120);

/// What the job names: the sample, the archive of the release before and that of this release.
struct Named {
    sample: PathBuf,
    before: PathBuf,
    after: PathBuf,
}

impl Named {
    /// What the variables name, or `None` where no sample is named.
    fn of_the_job() -> Option<Self> {
        let sample = std::env::var_os(SAMPLE_VAR).map(PathBuf::from)?;
        let archive = |var: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .unwrap_or_else(|| panic!("{SAMPLE_VAR} names a sample, and {var} no archive"))
        };
        Some(Self {
            sample,
            before: archive(BEFORE_VAR),
            after: archive(CHECK_VAR),
        })
    }
}

/// The folders of one check: the programs unpacked, the prefix, the home, the profile, and the
/// path with the fake harness first.
struct Place {
    work: PathBuf,
    prefix: PathBuf,
    home: PathBuf,
    profile: PathBuf,
    path: OsString,
    fake: PathBuf,
}

impl Place {
    /// The folders of the check named `word`, made anew, with the fake harness in place.
    fn new(word: &str) -> Self {
        let temporary =
            std::env::var_os("RUNNER_TEMP").map_or_else(std::env::temp_dir, PathBuf::from);
        let work = temporary.join("hive-upgrade-check").join(word);
        let _ = fs::remove_dir_all(&work);
        let harness = work.join("harness");
        let profile = work.join("profile");
        for folder in [&harness, &profile] {
            fs::create_dir_all(folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()));
        }
        let built = args::program().expect("the fake harness is built");
        let claude = harness.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        fs::copy(&built, &claude).unwrap_or_else(|why| panic!("{}: {why}", claude.display()));
        let fake = Folder::new(work.join("fake"), claude)
            .expect("the folder of the fake harness")
            .installed();
        let version = hive::doctor::checks::harness::tested_versions()
            .first()
            .map_or_else(|| "1.0.0".to_owned(), |(first, _)| first.clone());
        fake.install(Some(&version))
            .expect("the version of the fake harness");
        // The path of the user, less each folder that holds a program `hive`, as the check of the
        // install makes it.
        let hive = format!("hive{}", std::env::consts::EXE_SUFFIX);
        let mut path = vec![harness];
        path.extend(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|folder| !folder.join(&hive).is_file()),
        );
        Self {
            prefix: work.join("prefix"),
            home: work.join("home"),
            profile,
            path: std::env::join_paths(path).expect("the path joins"),
            fake: fake.folder().to_owned(),
            work,
        }
    }

    /// The program of `archive`, unpacked into the folder `into` of the check with the system's
    /// `tar`, which reads a zip on Windows as well.
    fn unpack(&self, archive: &Path, into: &str) -> PathBuf {
        let folder = self.work.join(into);
        fs::create_dir_all(&folder).unwrap_or_else(|why| panic!("{}: {why}", folder.display()));
        let output = Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&folder)
            .output()
            .unwrap_or_else(|why| panic!("tar does not run: {why}"));
        let program = folder.join(format!("hive{}", std::env::consts::EXE_SUFFIX));
        assert!(
            output.status.success() && program.is_file(),
            "{} unpacks: {}",
            archive.display(),
            said(&output)
        );
        program
    }

    /// Runs `program` with `words` in the home, the path, the profile and the fake harness of
    /// the check.
    fn run(&self, program: &Path, words: &[&str]) -> Output {
        Command::new(program)
            .args(words)
            .env("HIVE_HOME", &self.home)
            .env("PATH", &self.path)
            .env("CLAUDE_CONFIG_DIR", &self.profile)
            .env(args::HOME, &self.fake)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap_or_else(|why| panic!("{} {words:?} does not run: {why}", program.display()))
    }

    /// The words of setup under the prefix and in the home of the check.
    fn setup_words(&self) -> [String; 8] {
        [
            "setup".to_owned(),
            "--prefix".to_owned(),
            self.prefix.display().to_string(),
            "--home".to_owned(),
            self.home.display().to_string(),
            "--no-path".to_owned(),
            "--no-logon".to_owned(),
            "--json".to_owned(),
        ]
    }

    /// `hive setup` from `program`, which must end with 0 and every step done.
    fn setup(&self, program: &Path) {
        let words = self.setup_words();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        outcome(&self.run(program, &words))
            .unwrap_or_else(|why| panic!("setup from {}: {why}", program.display()));
    }

    /// The installed program, as the record of setup names it.
    fn installed(&self) -> PathBuf {
        hive::setup::record::read(&self.home)
            .unwrap_or_else(|why| panic!("the record of setup: {why:?}"))
            .expect("setup left a record")
            .program
    }

    /// `hive daemon stop` from the installed program.
    fn stop(&self) {
        let output = self.run(&self.installed(), &["daemon", "stop"]);
        assert!(
            output.status.success(),
            "the daemon stops: {}",
            said(&output)
        );
    }

    /// `hive setup --undo --remove-home` from the installed program, which leaves nothing running
    /// in the folders of the check, and the folders gone.
    fn undo(self) {
        let output = self.run(
            &self.installed(),
            &["setup", "--undo", "--remove-home", "--json"],
        );
        outcome(&output).unwrap_or_else(|why| panic!("undo: {why}"));
        let _ = fs::remove_dir_all(&self.work);
    }
}

/// Puts the sample in place as the home `home`, which Hive makes with its first file, for its user
/// alone, and which hands its rights to the rest.
fn put_home(sample: &Path, home: &Path) {
    write_own_file(home, FILE, b"")
        .unwrap_or_else(|why| panic!("the home {} is made: {why}", home.display()));
    put(sample, home);
}

/// Puts every file of the folder `from` into the folder `to`, in place of a file of the same
/// name.
fn put(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap_or_else(|why| panic!("{}: {why}", to.display()));
    let entries = fs::read_dir(from).unwrap_or_else(|why| panic!("{}: {why}", from.display()));
    for entry in entries.flatten() {
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if source.is_dir() {
            put(&source, &target);
        } else {
            fs::copy(&source, &target).unwrap_or_else(|why| {
                panic!("{} to {}: {why}", source.display(), target.display())
            });
        }
    }
}

/// Every event that the store of `home` holds, as its text, in the order of its position.
fn held(home: &Path) -> Vec<String> {
    let store = opened(home);
    let page = store
        .reader()
        .read(&Scope::All, None, NonZeroUsize::MAX)
        .unwrap_or_else(|why| panic!("the store of {} reads: {why}", home.display()));
    let texts = page
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Event(stored) => stored.text.get().to_owned(),
            Entry::Left { id, .. } => panic!("a read of every event names {id} as gone"),
        })
        .collect();
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
    texts
}

/// A daemon of this build in the process of the test, serving on a thread until it is stopped.
struct Serving {
    port: u16,
    token: String,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// The daemon of `home`, at the time of `checkpoint` of `log`, in the world of the bench.
    fn start(home: &Path, log: &GoldenLog, checkpoint: &Checkpoint) -> Self {
        let started: Started = start_given(
            &Config {
                home: home.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(checkpoint.at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            Given {
                world: world(log, checkpoint),
                prices: Some(bench::prices(Timestamp::MIN)),
                ..Given::default()
            },
        )
        .unwrap_or_else(|why| {
            panic!("the daemon of this build starts on the upgraded home: {why}")
        });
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
            port,
            token,
            stop: Some(stop),
            end,
        }
    }

    /// The body of `GET target`, answered `200`, read as `T`.
    fn get<T: DeserializeOwned>(&self, target: &str) -> T {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            self.port, self.token
        );
        stream
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("GET {target}: the request is not written: {why}"));
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "GET {target}: the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            answered.status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&answered.body)
        );
        serde_json::from_slice(&answered.body)
            .unwrap_or_else(|why| panic!("GET {target}: the body is JSON: {why}"))
    }

    /// Every item of a list that pages, page after page.
    fn all<T: DeserializeOwned>(&self, path: &str) -> Vec<T> {
        let mut items = Vec::new();
        let mut target = format!("{path}?limit=1000");
        loop {
            let page: Page<T> = self.get(&target);
            items.extend(page.items);
            let Some(next) = page.next else { break };
            target = format!("{path}?limit=1000&next={}", next.as_str());
        }
        items
    }

    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well.
    fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }
}

/// The world in which the bench plays a log at a checkpoint, as `tests/daemon/examples.rs` makes
/// it: the projects of the checkpoint, the accounts and the nodes of the first checkpoint, the
/// windows of the models of the bench, and a node online for the hour after its last report.
fn world(log: &GoldenLog, checkpoint: &Checkpoint) -> World {
    let first = &log.views.checkpoints[0];
    World {
        projects: vec![(
            None,
            checkpoint
                .views
                .projects
                .iter()
                .map(|view| view.project.clone())
                .collect(),
        )],
        accounts: first
            .views
            .accounts
            .iter()
            .filter_map(|view| view.account.clone())
            .collect(),
        profiles: Vec::new(),
        nodes: first
            .views
            .nodes
            .iter()
            .map(|view| (view.node, view.name.as_ref().map(ToString::to_string)))
            .collect(),
        online_after: Duration::from_millis(ONLINE_AFTER_REPORT_MS).expect("an hour"),
        windows: bench::MODELS
            .iter()
            .map(|model| {
                (
                    DialSetting::from_reported(model.name).expect("a model of the bench"),
                    Count::new(model.window).expect("a window is a count"),
                )
            })
            .collect(),
    }
}

/// The views of a list without what no projection counts yet: the tasks of runs and agents.
fn without_tasks(runs: Vec<RunView>, agents: Vec<AgentView>) -> (Vec<RunView>, Vec<AgentView>) {
    (
        runs.into_iter()
            .map(|view| RunView {
                tasks: None,
                ..view
            })
            .collect(),
        agents
            .into_iter()
            .map(|view| AgentView {
                tasks: None,
                ..view
            })
            .collect(),
    )
}

/// The sample is put in place as a home, the release before is set up over it and its daemon
/// started on it, and this release is set up over that install, which stops the daemon of the
/// release before through the installed program and starts its own on the sample. Each setup ends
/// with every step done, and `hive doctor --json` of the installed program is green. Once the
/// daemon stopped, the store of the home holds the events that the store of this build holds of
/// `ep-7`, text for text and in their order, and a daemon of this build on the home answers the
/// golden views of the last checkpoint of `ep-7`. Undo then takes the install out.
#[test]
fn an_upgrade_keeps_the_twelve_hours_of_ep7_intact() {
    let Some(named) = Named::of_the_job() else {
        return;
    };
    let place = Place::new("keeps");
    let before = place.unpack(&named.before, "before");
    let after = place.unpack(&named.after, "after");
    put_home(&named.sample, &place.home);
    place.setup(&before);
    place.setup(&after);
    let doctor = place.run(&place.installed(), &["doctor", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&doctor.stdout)
        .unwrap_or_else(|why| panic!("the report reads ({why}): {}", said(&doctor)));
    assert!(
        report["green"] == true && doctor.status.success(),
        "the doctor is green over the upgraded home: {report:#}"
    );
    place.stop();

    let log = Sample::Ep7.read().expect("the sample ep-7 reads");
    let reference = place.work.join("reference");
    write(&reference, &log);
    assert_eq!(
        held(&place.home),
        held(&reference),
        "the upgraded store holds the events of ep-7 as the store of this build holds them"
    );

    let last = log.views.checkpoints.last().expect("a last checkpoint");
    let serving = Serving::start(&place.home, &log, last);
    let views = &last.views;
    let projects: Page<ProjectView> = serving.get("/v1/projects");
    assert_eq!(projects.items, views.projects, "the projects");
    let (runs, agents) = without_tasks(
        serving.all::<RunView>("/v1/runs"),
        serving.all::<AgentView>("/v1/agents"),
    );
    let (golden_runs, golden_agents) = without_tasks(views.runs.clone(), views.agents.clone());
    assert_eq!(runs, golden_runs, "the runs");
    assert_eq!(agents, golden_agents, "the agents");
    let sessions: Vec<SessionView> = serving.all("/v1/sessions");
    assert_eq!(sessions, views.sessions, "the sessions");
    let placements: Vec<PlacementView> = serving.all("/v1/placements");
    assert_eq!(placements, views.placements, "the placements");
    // A window read whole is used up at its first whole reading, a time that the kit does not
    // state, so it is taken out as `tests/daemon/examples.rs` takes it out. So is what the order of the
    // person makes of each account, where the daemon says it.
    let mut accounts: Page<AccountView> = serving.get("/v1/accounts");
    for account in &mut accounts.items {
        for limit in &mut account.limits {
            limit.used_up_at = None;
        }
        account.state = None;
        account.last = None;
    }
    assert_eq!(accounts.items, views.accounts, "the accounts");
    let nodes: Page<NodeView> = serving.get("/v1/nodes");
    assert_eq!(nodes.items, views.nodes, "the nodes");
    serving.stop();
    place.undo();
}

/// A copy of the sample whose schema is one above what this build knows: the daemon of the
/// release before refuses it with the message of the store, and its setup refuses it before it
/// changes anything. The file is as it was.
#[test]
fn the_release_before_refuses_a_database_of_a_newer_schema() {
    let Some(named) = Named::of_the_job() else {
        return;
    };
    let place = Place::new("refuses");
    let before = place.unpack(&named.before, "before");
    put_home(&named.sample, &place.home);
    let file = place.home.join(FILE);
    let mut bytes = fs::read(&file).expect("the database of the sample reads");
    // The user version of the header, in which the store keeps its schema, at byte 60.
    let newer = schema::known() + 1;
    bytes[60..64].copy_from_slice(&newer.to_be_bytes());
    fs::write(&file, &bytes).expect("the newer database is written");

    let daemon = Command::new(&before)
        .args(["daemon", "--until-stdin-ends"])
        .env("HIVE_HOME", &place.home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|why| panic!("the daemon of the release before starts: {why}"));
    let (ended, end) = mpsc::channel();
    thread::spawn(move || {
        let _ = ended.send(daemon.wait_with_output());
    });
    let refused = end
        .recv_timeout(REFUSED_WITHIN)
        .unwrap_or_else(|_| {
            panic!("the daemon of the release before ran on past {REFUSED_WITHIN:?}")
        })
        .expect("the daemon of the release before ends");
    assert!(
        !refused.status.success() && said(&refused).contains("newer Hive"),
        "the daemon of the release before refuses the newer database: {}",
        said(&refused)
    );

    let words = place.setup_words();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let setup = place.run(&before, &words);
    assert!(
        !setup.status.success() && said(&setup).contains("newer Hive"),
        "setup of the release before refuses the newer database: {}",
        said(&setup)
    );
    assert!(
        !place.prefix.exists(),
        "setup of the release before put nothing under the prefix"
    );
    assert_eq!(
        fs::read(&file).expect("the database reads"),
        bytes,
        "the newer database is as it was"
    );
    let _ = fs::remove_dir_all(&place.work);
}
