//! The machine of a test of the doctor, and the clean install that each test seeds its fault into.
//!
//! [`Seeded`] gives the environment, the folders, the clock and the system's settings that the
//! test sets, and starts each child for real with the variables of the test on top of its own.
//! [`Clean`] is an install without a fault, in folders of the test alone: the user's folder with
//! the program where the user's layout puts it (the `hive` of this build), a home with a database
//! that the store wrote and, where the fault needs one, the daemon of this build serving it, a
//! profile of the harness whose settings hold Hive's hooks as setup writes them, the folder of a
//! project, and the fake harness on the path as `claude`, at a version that this build names as
//! tested where it names any.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive::daemon::lock::HomeLock;
use hive::doctor::checks::{self, Given};
use hive::doctor::command;
use hive::doctor::machine::{Installed, Machine, Ran, Real, SystemProxy, run_child};
use hive::doctor::report::Report;
use hive::setup::layout::Layout;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock, draw};
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_testkit::fake::args;
use hive_testkit::fake::install::Folder;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::{Value, json};

use hive::setup::joins::read_points;
use hive_claude::setup::{HOME_WORD, HOOK_ARGS, TIMEOUT};

/// The time of the clock of a seeded machine: the first moment of 2030.
pub(crate) const NOW: i64 = 1_893_456_000_000;

/// The time of this build that a clean install gives the checks, `HIVE_BUILT_AT` as the release
/// sets it: the same moment as [`NOW`], in seconds.
pub(crate) const BUILT_AT: &str = "1893456000";

/// The most that a test waits for the daemon to serve, or for the doctor to end: far past what
/// each takes, on a machine that builds and tests in many processes at once.
pub(crate) const WITHIN: Duration = Duration::from_secs(120);

/// The most that a test waits for `hive doctor`, or another command, to end as a child. A run starts the program, and
/// through it the shim of the roundtrip and the fake harness, each a copy new to the system: on a
/// machine whose processors were all busy with some fifty compilers, a run took from 45 to over
/// 120 seconds, where it takes a few on a quiet one.
pub(crate) const DOCTOR_WITHIN: Duration = Duration::from_secs(300);

/// The variables of the person's environment that a child doctor of a test does not inherit: a
/// proxy, trusted certificates and synced folders are the test's to seed.
pub(crate) const NOT_INHERITED: [&str; 17] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "OneDrive",
    "OneDriveConsumer",
    "OneDriveCommercial",
    "CLAUDE_CONFIG_DIR",
    "HIVE_HOME",
    "HIVE_LOGON_TESTS",
];

/// A machine whose every fact the test gives.
pub(crate) struct Seeded {
    pub(crate) vars: BTreeMap<String, OsString>,
    pub(crate) user: PathBuf,
    pub(crate) this: PathBuf,
    pub(crate) here: PathBuf,
    pub(crate) clock: SimulatedClock,
    pub(crate) roots: Roots,
    pub(crate) long_paths: Option<u32>,
    pub(crate) proxy: Option<SystemProxy>,
    pub(crate) logon: Installed,
    pub(crate) managed: Vec<PathBuf>,
}

impl Seeded {
    /// A machine without a fault, whose user's folder is `user`, whose working folder is `here`,
    /// whose program is `this`, and whose clock reads `at`.
    pub(crate) fn clean(user: &Path, here: &Path, this: &Path, at: Timestamp) -> Self {
        Self {
            vars: BTreeMap::new(),
            user: user.to_owned(),
            this: this.to_owned(),
            here: here.to_owned(),
            clock: SimulatedClock::new(at),
            roots: Roots::default(),
            long_paths: Some(1),
            proxy: None,
            logon: Installed::No,
            managed: Vec::new(),
        }
    }

    /// Sets a variable of the machine.
    pub(crate) fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.vars.insert(name.to_owned(), value.into());
    }
}

/// Whether the tests that read the logon entries of the system run: `HIVE_LOGON_TESTS=1`.
pub(crate) fn logon_tests() -> bool {
    std::env::var_os("HIVE_LOGON_TESTS").is_some_and(|on| on == "1")
}

impl Machine for Seeded {
    fn system(&self) -> System {
        System::here()
    }

    fn var(&self, name: &str) -> Option<OsString> {
        self.vars.get(name).cloned()
    }

    fn user(&self) -> Option<PathBuf> {
        Some(self.user.clone())
    }

    fn this(&self) -> io::Result<PathBuf> {
        Ok(self.this.clone())
    }

    fn here(&self) -> io::Result<PathBuf> {
        Ok(self.here.clone())
    }

    fn run(
        &self,
        program: &Path,
        words: &[OsString],
        vars: &[(OsString, OsString)],
        input: &[u8],
        most: Duration,
    ) -> io::Result<Ran> {
        let mut all: Vec<(OsString, OsString)> = self
            .vars
            .iter()
            .map(|(name, value)| (OsString::from(name), value.clone()))
            .collect();
        all.extend(vars.iter().cloned());
        run_child(program, words, &all, input, most, &self.clock)
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn roots(&self) -> Roots {
        self.roots.clone()
    }

    fn long_paths(&self) -> io::Result<Option<u32>> {
        Ok(self.long_paths)
    }

    fn system_proxy(&self) -> io::Result<Option<SystemProxy>> {
        Ok(self.proxy.clone())
    }

    /// The logon entries of the system where `HIVE_LOGON_TESTS=1`, and the test's otherwise.
    fn logon(&self, program: &Path, home: &Path) -> io::Result<Installed> {
        if logon_tests() {
            return Real.logon(program, home);
        }
        Ok(self.logon.clone())
    }

    /// Lingering of the system where `HIVE_LOGON_TESTS=1`, and on otherwise.
    fn lingering(&self) -> io::Result<Option<bool>> {
        if logon_tests() {
            return Real.lingering();
        }
        Ok(Some(true))
    }

    fn managed_settings(&self) -> Vec<PathBuf> {
        self.managed.clone()
    }
}

/// How the program of a clean install is put in place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Put {
    /// A hard link to the `hive` of this build, where the file system makes one: the program is
    /// that file, and nothing is written to it.
    Linked,
    /// A copy, which a fault may mark.
    Copied,
}

/// A program on the loopback that holds a port and answers every request with 200 and an empty
/// object, without the proof of the daemon.
pub(crate) struct Pretender {
    port: u16,
    stop: Arc<AtomicBool>,
    heard: Arc<AtomicUsize>,
    serving: Option<JoinHandle<()>>,
}

impl Pretender {
    /// Binds a port of the loopback and answers on it.
    pub(crate) fn start() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let heard = Arc::new(AtomicUsize::new(0));
        let hears = Arc::clone(&heard);
        let serving = thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                hears.fetch_add(1, Ordering::SeqCst);
                if let Ok(stream) = stream {
                    let _ = pretend(stream);
                }
            }
        });
        Ok(Self {
            port,
            stop,
            heard,
            serving: Some(serving),
        })
    }

    /// The port that it holds.
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// How many connections it took.
    pub(crate) fn heard(&self) -> usize {
        self.heard.load(Ordering::SeqCst)
    }
}

/// Reads a request to the end of its head, and answers 200 with `{}`.
fn pretend(mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(WITHIN))?;
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") && head.len() < 64 * 1024 {
        if stream.read(&mut byte)? == 0 {
            break;
        }
        head.push(byte[0]);
    }
    stream.write_all(
        b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}",
    )?;
    stream.flush()
}

impl Drop for Pretender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // A connection wakes the thread from its wait for one, and it sees the stop.
        let _ =
            TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), WITHIN);
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

/// A clean install in folders of the test (the module doc).
pub(crate) struct Clean {
    /// What a fault keeps open while the doctor runs, on Windows, where a file held open with no
    /// share opens for no other. It drops first, so that the folders go.
    #[cfg(windows)]
    pub(crate) held: Vec<fs::File>,
    /// A program that holds a port that a fault names.
    pub(crate) pretender: Option<Pretender>,
    /// The daemon, where the install has one: its home is the home of the install.
    pub(crate) daemon: Option<Daemon>,
    /// The home where no daemon serves.
    alone: Option<Home>,
    /// The folder of the test: the user's folder, the profile, the project, the fake harness.
    root: Home,
    /// The machine.
    pub(crate) machine: Seeded,
    /// The installed program.
    pub(crate) program: PathBuf,
    /// The installed fake harness.
    pub(crate) fake: hive_testkit::fake::install::Installed,
    /// The profile of the harness.
    pub(crate) profile: PathBuf,
    /// The time of the build that the checks are given.
    pub(crate) built_at: Option<&'static str>,
    /// Whether a command of the test may have started a daemon of the home, which the drop stops:
    /// setup starts one of its own in the place of the daemon that the install began with.
    started: AtomicBool,
    /// The folder that the person moved the home to, where they did.
    moved: Option<PathBuf>,
}

impl Drop for Clean {
    /// Ends each daemon that the test or its setup started, and looks that the home has none.
    fn drop(&mut self) {
        if !self.started.load(Ordering::SeqCst) {
            return;
        }
        let _ = self.hive(&hive(), &["daemon", "stop"], None);
        let home = self.home();
        let runs = HomeLock::probe(&home).unwrap_or(false);
        assert!(
            !runs || thread::panicking(),
            "a daemon of the test still runs in {}",
            home.display()
        );
    }
}

/// The `hive` of this build.
pub(crate) fn hive() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hive"))
}

/// The settings of a profile as `hive setup claude` writes them: Hive's hook at every point that
/// the adapter reads, which runs `program` with the words of the hook and the home, and Hive's
/// status line.
pub(crate) fn set_up(program: &Path, home: &Path) -> Value {
    let mut hooks = serde_json::Map::new();
    let mut words: Vec<Value> = HOOK_ARGS.iter().map(|word| json!(word)).collect();
    words.extend([json!(HOME_WORD), json!(home)]);
    for point in read_points() {
        hooks.insert(
            point.to_owned(),
            json!([{"hooks": [{
                "type": "command",
                "command": program,
                "args": words,
                "timeout": TIMEOUT,
            }]}]),
        );
    }
    json!({
        "hooks": hooks,
        "statusLine": {
            "type": "command",
            "command": format!(
                "{} statusline --profile 0123456789abcdef {HOME_WORD} {}",
                program.display(),
                home.display()
            ),
        },
    })
}

/// Makes the database of `home` as the store makes it, and closes it, so that the file holds all
/// that the store wrote and its log is empty: a fault of the database is seeded into its pages.
/// The daemon of a home that it serves opens it after this.
fn stored(home: &Path, at: Timestamp) {
    let made = draw(&SimulatedClock::new(at), &SeededEntropy::new(22))
        .expect("a seeded source never fails");
    SqliteStore::open(home, made, &Roots::default(), Pause::none())
        .expect("a store opens in the home of the test")
        .store
        .close()
        .expect("the store closes");
}

impl Clean {
    /// A clean install, with the daemon of this build serving its home where `serving` is set.
    pub(crate) fn new(serving: bool, put: Put) -> Self {
        let root = Home::new("doctor").expect("the folder of the test");
        let at = Timestamp::from_unix_millis(NOW).expect("a time");
        let (daemon, alone) = if serving {
            let daemon = Daemon::start_with(WITHIN, |home| {
                stored(home, at);
                let mut command = Command::new(hive());
                command
                    .args(["daemon", "--until-stdin-ends"])
                    .env(HOME_VAR, home);
                command
            })
            .expect("the daemon of the test serves");
            (Some(daemon), None)
        } else {
            let alone = Home::new("doctor-home").expect("the home of the test");
            stored(alone.folder(), at);
            (None, Some(alone))
        };
        let folder = root.folder().to_owned();
        let user = folder.join("user");
        let here = folder.join("project");
        for made in [&user, &here] {
            fs::create_dir_all(made).expect("a folder of the test");
        }
        let mut machine = Seeded::clean(&user, &here, Path::new("hive"), at);
        machine.set("LOCALAPPDATA", user.join("AppData").join("Local"));
        let home = match (&daemon, &alone) {
            (Some(daemon), _) => daemon.home().to_owned(),
            (None, Some(alone)) => alone.folder().to_owned(),
            (None, None) => unreachable!("a clean install has a home"),
        };
        let layout = Layout::of_user(
            System::here(),
            &|name| machine.var(name),
            Some(&user),
            &home,
        )
        .expect("the layout of the user of the test");
        let program = layout.program();
        fs::create_dir_all(&layout.bin).expect("the folder of the program");
        let linked = put == Put::Linked && fs::hard_link(hive(), &program).is_ok();
        if !linked {
            fs::copy(hive(), &program).expect("a copy of the program");
        }
        machine.this = program.clone();
        let harness = folder.join("harness");
        fs::create_dir_all(&harness).expect("the folder of the harness");
        let built = args::program().expect("the fake harness of the test kit is built");
        let claude = harness.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        if fs::hard_link(&built, &claude).is_err() {
            fs::copy(&built, &claude).expect("a copy of the fake harness");
        }
        let fake = Folder::new(folder.join("fake"), claude)
            .expect("the folder of the fake harness")
            .installed();
        let version = hive::doctor::checks::harness::tested_versions()
            .first()
            .map_or_else(|| "1.0.0".to_owned(), |(first, _)| first.clone());
        fake.install(Some(&version))
            .expect("the version of the fake harness");
        machine.set(args::HOME, fake.folder());
        machine.set(
            "PATH",
            std::env::join_paths([layout.bin.clone(), harness]).expect("a path"),
        );
        let profile = folder.join("profile");
        fs::create_dir_all(&profile).expect("the profile");
        fs::write(
            profile.join("settings.json"),
            format!("{:#}\n", set_up(&program, &home)),
        )
        .expect("the settings of the profile");
        Self {
            #[cfg(windows)]
            held: Vec::new(),
            pretender: None,
            daemon,
            alone,
            root,
            machine,
            program,
            fake,
            profile,
            built_at: Some(BUILT_AT),
            started: AtomicBool::new(false),
            moved: None,
        }
    }

    /// Starts the daemon of the home as a person does, with `hive daemon start`.
    pub(crate) fn start(&mut self) {
        let program = self.program.clone();
        self.done(&program, &["daemon", "start"], None);
    }

    /// Stops the daemon that a command of the test started, and moves the home to `folder`.
    pub(crate) fn move_home(&mut self, folder: &Path) {
        self.done(&hive(), &["daemon", "stop"], None);
        self.started.store(false, Ordering::SeqCst);
        copied(&self.home(), folder);
        self.moved = Some(folder.to_owned());
    }

    /// `hive setup` of `program` with `words`, which leaves the path and the start at logon of the
    /// person alone, for the profile that the test names or for the one of the user's folder of
    /// the test. Gives what it said.
    pub(crate) fn setup(
        &mut self,
        program: &Path,
        words: &[&str],
        profile: Option<&Path>,
    ) -> String {
        let mut all = vec!["setup", "--no-path", "--no-logon"];
        all.extend(words);
        self.done(program, &all, profile)
    }

    /// A command of Hive that must end with 0, and what it said.
    pub(crate) fn done(&self, program: &Path, words: &[&str], profile: Option<&Path>) -> String {
        let (code, output, errors) = self.hive(program, words, profile);
        assert_eq!(code, Some(0), "hive {words:?}: {output}\n{errors}");
        output
    }

    /// The report of `hive doctor` without a word, in this process: the profiles are those that
    /// the record of the home or the environment of the machine names.
    pub(crate) fn as_typed(&self) -> Report {
        checks::run(
            &command::given(&self.machine, &self.home(), &command::Asked::default()),
            &[],
        )
    }

    /// The home.
    pub(crate) fn home(&self) -> PathBuf {
        if let Some(moved) = &self.moved {
            return moved.clone();
        }
        match (&self.daemon, &self.alone) {
            (Some(daemon), _) => daemon.home().to_owned(),
            (None, Some(alone)) => alone.folder().to_owned(),
            (None, None) => unreachable!("a clean install has a home"),
        }
    }

    /// The folder of the test.
    pub(crate) fn folder(&self) -> &Path {
        self.root.folder()
    }

    /// What the checks are given.
    pub(crate) fn given(&self) -> Given<'_> {
        Given {
            machine: &self.machine,
            home: self.home(),
            record: None,
            record_unread: None,
            profiles: vec![self.profile.clone()],
            beside: Vec::new(),
            hive: env!("CARGO_PKG_VERSION"),
            built_at: self.built_at,
        }
    }

    /// The report of the doctor on the install, in this process.
    pub(crate) fn report(&self) -> Report {
        checks::run(&self.given(), &[])
    }

    /// `hive doctor` with these words, run as the installed program in a child with the
    /// environment of the install: its exit code, its output and its errors.
    pub(crate) fn command(&self, words: &[&str]) -> (Option<i32>, String, String) {
        let mut all = vec!["doctor"];
        all.extend(words);
        self.hive(&self.program, &all, Some(&self.profile))
    }

    /// `program` with these words, run in a child with the environment of the install, where
    /// `profile` is the profile that `CLAUDE_CONFIG_DIR` names, or none: its exit code, its output
    /// and its errors.
    pub(crate) fn hive(
        &self,
        program: &Path,
        words: &[&str],
        profile: Option<&Path>,
    ) -> (Option<i32>, String, String) {
        if matches!(words, ["setup", ..] | ["daemon", "start" | "restart"]) {
            self.started.store(true, Ordering::SeqCst);
        }
        let mut command = Command::new(program);
        command.args(words);
        for name in NOT_INHERITED {
            command.env_remove(name);
        }
        for (name, value) in &self.machine.vars {
            command.env(name, value);
        }
        command
            .env("HIVE_HOME", self.home())
            // An agent may run the tests, and the command may start a daemon in its shell.
            .env(hive::daemon::command::START_IN_SESSION, "1")
            .env("HOME", &self.machine.user)
            .env("USERPROFILE", &self.machine.user);
        if let Some(profile) = profile {
            command.env("CLAUDE_CONFIG_DIR", profile);
        }
        command
            .current_dir(&self.machine.here)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (sent, came) = mpsc::channel();
        thread::spawn(move || {
            let _ = sent.send(command.output());
        });
        let output = came
            .recv_timeout(DOCTOR_WITHIN)
            .expect("hive ends within the wait")
            .expect("hive starts");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }

    /// The folders that the doctor could change: the user's folder, the profile, the project and
    /// the home.
    pub(crate) fn folders(&self) -> Vec<PathBuf> {
        let folder = self.root.folder();
        vec![
            folder.join("user"),
            folder.join("profile"),
            folder.join("project"),
            self.home(),
        ]
    }
}

/// Copies the folder `from` with all that it holds to `to`.
fn copied(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the folder is made");
    for entry in fs::read_dir(from).expect("the folder lists") {
        let entry = entry.expect("an entry").path();
        let target = to.join(entry.file_name().expect("a name"));
        if entry.is_dir() {
            copied(&entry, &target);
        } else {
            fs::copy(&entry, &target).expect("the file is copied");
        }
    }
}

/// Every file and folder under `folders`, each with its size and its bytes, but for those that
/// `left_out` names.
pub(crate) fn listing(
    folders: &[PathBuf],
    left_out: &dyn Fn(&Path) -> bool,
) -> BTreeMap<PathBuf, (u64, Vec<u8>)> {
    let mut listed = BTreeMap::new();
    let mut open: Vec<PathBuf> = folders.to_vec();
    while let Some(folder) = open.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            listed.insert(folder, (0, b"does not list".to_vec()));
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if left_out(&path) {
                continue;
            }
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_dir() => {
                    listed.insert(path.clone(), (0, Vec::new()));
                    open.push(path);
                }
                Ok(metadata) => {
                    let bytes = if metadata.len() <= 1024 * 1024 {
                        fs::read(&path).unwrap_or_else(|_| b"does not read".to_vec())
                    } else {
                        Vec::new()
                    };
                    listed.insert(path, (metadata.len(), bytes));
                }
                Err(_) => {
                    listed.insert(path, (0, b"does not read".to_vec()));
                }
            }
        }
    }
    listed
}
