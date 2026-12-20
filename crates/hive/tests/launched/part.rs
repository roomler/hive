//! The part `launched` and its commands, over the fake harness of the test kit in the dialect of
//! Claude Code and without the hub: each seam of a launch is the test's own, the writer and the log
//! are a store in memory, and each keeper is the helper of [`super::keeper`].
//!
//! The script line of B32: the daemon is killed while three launched sessions run; after its
//! restart all three are attached and none lost a turn.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead as _, BufReader};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::NotWritten;
use hive::daemon::launched::commands::{
    Asked, Bodies, Commands, LaunchSeams, Placed, Placing, Profiles, Recording, Workspaces,
};
use hive::daemon::launched::keeper::{REACH, Reach, Record, STREAM, TREE, start_of};
use hive::daemon::launched::part::{Given, Intake, KEPT, Keeper, Launched, SESSIONS};
use hive::daemon::launched::spawn::{AGAIN_MOST, KeeperSpawn};
use hive::daemon::live::{Growth, Watch};
use hive::daemon::parts::{Known, Log, Part, With};
use hive::daemon::served::{Flight, Handing, PartJob, Write, Writing};
use hive::daemon::sources::SystemClock;
use hive_adapter::{AdapterLevel, Capability, Cx, Known as KnownSessions, Launch, Observed, Tree};
use hive_api::contract::launch::LaunchBody;
use hive_api::contract::proof::ProofKey;
use hive_api::server::Answer;
use hive_api::server::read::World;
use hive_claude::adapter::{declaration, harness};
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Logins, Observing};
use hive_claude::launch::env::Login;
use hive_claude::launch::spawn::Spawn as _;
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::placement::{AccountRef, Placement, PlacementFields};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, MemoryStore, Reader, Scope, Store as _, StoreId, Writer};
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::install::{Folder, Installed};
use hive_testkit::fake::orphan::Orphans;
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;

use super::keeper::{HELPER, ROLE};
use super::tree::{WAIT, gone_within, the_orphan};

/// The version of the fake harness, which the declaration tests.
const VERSION: &str = "2.1.347";

/// The time of the tests.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_790_000_000_000).expect("a time")
}

/// The store of the test, which the writer and the log of the part share. A job writes in a store
/// of its own, and what it wrote reaches the store that the log reads only once the job returned,
/// at the next job of the writer: as the writer of the hub commits a group after its jobs, a read
/// on another thread that does not first wait for the writer comes before that commit, and finds
/// nothing of what the job wrote.
struct Memory(Mutex<Stores>);

/// The two stores of [`Memory`].
struct Stores {
    /// Every event that the jobs wrote.
    written: MemoryStore,
    /// The events that the writer committed, which the log reads.
    committed: MemoryStore,
    /// How many events of `written` are committed.
    count: usize,
}

impl Stores {
    /// Commits what the jobs wrote since the last commit.
    fn commit(&mut self) {
        let texts: Vec<String> = events(&self.written.reader())
            .into_iter()
            .skip(self.count)
            .collect();
        if !texts.is_empty() {
            self.count += texts.len();
            self.committed.append(texts).expect("the store commits");
        }
    }
}

/// The texts of the events that `reader` reads, in their order.
fn events(reader: &dyn Reader) -> Vec<String> {
    let page = reader
        .read(
            &Scope::All,
            None,
            NonZeroUsize::new(10_000).expect("a bound"),
        )
        .expect("the store reads");
    page.entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Event(stored) => Some(stored.text.get().to_owned()),
            Entry::Left { .. } => None,
        })
        .collect()
}

/// The writer of the store as a job holds it.
struct Writes<'a>(&'a mut MemoryStore);

impl Writing for Writes<'_> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        read(&self.0.reader());
    }

    fn writer(&mut self) -> &mut dyn Writer {
        self.0
    }
}

impl Memory {
    fn new() -> Arc<Self> {
        let store = |seed| {
            MemoryStore::new(StoreId::new(hive_core::clock::Draw::given(
                at(),
                [seed; RANDOM_BYTES],
            )))
        };
        Arc::new(Self(Mutex::new(Stores {
            written: store(9),
            committed: store(10),
            count: 0,
        })))
    }

    /// Runs a job on the store, as the writer of the store runs it, once what the jobs before it
    /// wrote is committed.
    fn run<T>(&self, job: impl FnOnce(&mut dyn Writing) -> T) -> T {
        let mut stores = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stores.commit();
        job(&mut Writes(&mut stores.written))
    }

    /// The kinds of the events that the jobs wrote, in their order.
    fn kinds(&self) -> Vec<String> {
        let reader = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .written
            .reader();
        events(&reader)
            .iter()
            .filter_map(|text| {
                serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|value| value["kind"].as_str().map(str::to_owned))
            })
            .collect()
    }
}

impl Write for Memory {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.run(|writing| job(writing)).map_err(NotWritten::Store)
    }

    /// The part hands no input of a harness: what the control makes of a line goes to its intake.
    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::new(Flight::default())
    }
}

/// The log of the part: a reader of what the writer of the test committed.
struct MemoryLog(Arc<Memory>);

impl Log for MemoryLog {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        Ok(Box::new(
            self.0
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .committed
                .reader(),
        ))
    }

    fn watch(&self) -> Watch {
        Growth::new(None).watch()
    }

    fn known(&self) -> Known {
        Known {
            zone: "UTC".into(),
            prices: hive_testkit::runner::bench::prices(Timestamp::MIN),
            world: World::default(),
        }
    }
}

/// What the intake took, by Hive's id of each session.
#[derive(Default)]
struct Taken(Mutex<BTreeMap<SessionId, Vec<Observed>>>);

impl Intake for Taken {
    fn take(&self, session: SessionId, observed: Observed) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .push(observed);
    }
}

impl Taken {
    /// The runs and the agents of the events that the intake took of `session`.
    fn trees(&self, session: SessionId) -> BTreeSet<(Option<RunId>, Option<AgentId>)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .into_iter()
            .flatten()
            .flat_map(|observed| observed.events.iter())
            .map(|event| (event.run, event.agent))
            .collect()
    }

    /// How many observations the intake took of `session`.
    fn count(&self, session: SessionId) -> usize {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .map_or(0, Vec::len)
    }
}

/// Hive knows nothing of any session.
struct Unknown;

impl KnownSessions for Unknown {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The context of the tests: a clock that stands, entropy of a seed, and nothing known.
struct Standing;

impl Observing for Standing {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let clock = SimulatedClock::new(at());
        let entropy = SeededEntropy::new(7);
        observe(&Cx::new(
            NodeId::new(at(), [7; RANDOM_BYTES]),
            &clock,
            &entropy,
            &Unknown,
        ));
    }
}

/// The placement of the tests: one run, a new agent for each launch.
struct Placements(Mutex<u8>);

impl Placing for Placements {
    fn place(&self, _asked: &LaunchBody) -> io::Result<Placed> {
        let mut count = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *count += 1;
        Ok(Placed {
            run: RunId::new(at(), [1; RANDOM_BYTES]),
            agent: AgentId::new(at(), [*count; RANDOM_BYTES]),
            placement: Placement::new(PlacementFields::Observed {
                harness: harness(),
                node: NodeId::new(at(), [7; RANDOM_BYTES]),
                workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
                model: None,
                effort: None,
                account: None,
            })
            .expect("a placement"),
        })
    }
}

/// The folders of the tests: the workspace and the profile, set up for Hive.
struct Folders(PathBuf);

impl Workspaces for Folders {
    fn workspace(&self, _: ProjectId, _: &Placement) -> io::Result<PathBuf> {
        Ok(self.0.join("workspace"))
    }
}

impl Profiles for Folders {
    fn profile(&self, _: &Placement) -> io::Result<PathBuf> {
        Ok(self.0.join("profile"))
    }
}

/// The login of every account is the profile's own.
struct OwnLogin;

impl Logins for OwnLogin {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }
}

/// The person's definitions ask for nothing.
struct NoRole;

impl Definitions for NoRole {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        Ok(Definition::default())
    }
}

/// A store of bodies that names each body by its count, and keeps the texts.
#[derive(Default)]
struct Texts(Mutex<Vec<String>>);

impl Bodies for Texts {
    fn keep(&self, text: &str) -> io::Result<BodyRef> {
        let mut texts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        texts.push(text.to_owned());
        BodyRef::try_from(format!("sha256:{:064x}", texts.len())).map_err(io::Error::other)
    }
}

/// Every seam of a launch, over the folders of `home` and the fake harness.
fn every_seam(home: &Path) -> LaunchSeams {
    let folders = Arc::new(Folders(home.to_owned()));
    std::fs::create_dir_all(home.join("workspace")).expect("the workspace");
    std::fs::create_dir_all(home.join("profile")).expect("the profile");
    let entries = Entries {
        binary: "/opt/hive/bin/hive".into(),
        status_line: format!("/opt/hive/bin/hive{STATUS_WORDS}fedcba9876543210"),
        home: None,
        form: Form::Command,
    };
    let settings = hive_claude::setup::plan(Some(b"{}"), &entries)
        .expect("the setup")
        .after;
    std::fs::write(home.join("profile").join("settings.json"), settings).expect("the settings");
    LaunchSeams {
        placement: Some(Arc::new(Placements(Mutex::new(0)))),
        workspace: Some(Arc::clone(&folders) as Arc<dyn Workspaces>),
        profile: Some(folders),
        logins: Some(Arc::new(OwnLogin)),
        definitions: Some(Arc::new(NoRole)),
        program: Some(hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"))),
        bodies: Some(Arc::new(Texts::default())),
    }
}

/// The fake harness installed in `home`, in the dialect of Claude Code, with no script yet: each
/// launch puts the script of its session ([`script`]).
fn installed(home: &Path) -> PathBuf {
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = Folder::with_dialect(home.join("kit"), kit, HARNESS)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let installed = folder.installed();
    installed
        .install(Some(VERSION))
        .expect("the harness is installed");
    installed.folder().to_path_buf()
}

/// The steps of a session that takes its brief and `prompts` prompts more, and then ends.
fn turns(prompts: usize) -> Vec<Step> {
    let mut steps = vec![Step::Start { resumed_from: None }];
    steps.extend((0..=prompts).map(|_| Step::Await(Awaited::FollowUp)));
    steps.push(Step::End { exit: 0 });
    steps
}

/// Puts the script of the session that the harness installed in `kit` is given the id `session`
/// of, which plays `steps`. The fake finds a session's script by that id, as the harness is given
/// it at its start (`--session-id`).
fn script(kit: &Path, session: &ExternalId, steps: Vec<Step>) {
    Installed::at(kit.to_owned())
        .put(&Script {
            script: SCRIPT,
            harness: HARNESS.into(),
            version: Some(VERSION.into()),
            session: session.as_str().to_owned(),
            parent: None,
            model: "claude-orchard-1".into(),
            workspace: "orchard".into(),
            start_ms: 1_790_000_000_000,
            steps: steps
                .into_iter()
                .zip(0..)
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        })
        .expect("the script");
}

/// The seed of the entropy of the next part: each part of the process draws ids of its own, as a
/// daemon that starts again does from the system.
static SEED: AtomicU64 = AtomicU64::new(11);

/// The part over `seams`, whose keepers are the helper of this executable with the fake harness
/// installed in `kit`, and whose intake is `taken`.
fn part(seams: LaunchSeams, kit: &Path, taken: &Arc<Taken>) -> Launched {
    part_asking(seams, kit, taken, AGAIN_MOST)
}

/// The part of [`part`], whose followers ask again a keeper that closes their asks unanswered for
/// `again_most` milliseconds.
fn part_asking(seams: LaunchSeams, kit: &Path, taken: &Arc<Taken>, again_most: u64) -> Launched {
    part_kept_by(
        seams,
        taken,
        Keeper {
            program: std::env::current_exe().expect("the path of the test executable"),
            words: vec![HELPER.into(), "--exact".into(), "--ignored".into()],
            vars: vec![
                (ROLE.into(), "keep".into()),
                (hive_testkit::fake::args::HOME.into(), kit.into()),
                (hive_testkit::fake::args::DIALECT.into(), HARNESS.into()),
            ],
            again_most,
        },
    )
}

/// The part over `seams`, whose keepers are `keeper`, and whose intake is `taken`.
fn part_kept_by(seams: LaunchSeams, taken: &Arc<Taken>, keeper: Keeper) -> Launched {
    let mut declared = declaration();
    for capability in [Capability::FollowUp, Capability::Interrupt] {
        declared
            .capabilities
            .insert(capability, BTreeSet::from([AdapterLevel::Exec]));
    }
    Launched::new(Given {
        keeper,
        declaration: declared,
        observing: Arc::new(Standing),
        intake: Arc::clone(taken) as Arc<dyn Intake>,
        entropy: Arc::new(SeededEntropy::new(SEED.fetch_add(1, Ordering::SeqCst))),
        seams,
    })
}

/// Ends each session that a keeper in the home still holds when the test ends, whatever it
/// asserts, through the daemon's spawn as a stop ends one, so that no keeper or harness of a
/// failed test runs on.
struct Ends(PathBuf);

impl Drop for Ends {
    fn drop(&mut self) {
        let spawn = KeeperSpawn::new(
            std::env::current_exe().unwrap_or_default(),
            vec![HELPER.into(), "--exact".into(), "--ignored".into()],
            Arc::new(SystemClock),
            Diagnostics::new().0,
        );
        for entry in std::fs::read_dir(self.0.join(SESSIONS))
            .into_iter()
            .flatten()
            .flatten()
        {
            let folder = entry.path();
            if let (true, Some(process)) = (folder.join(REACH).exists(), folder.to_str()) {
                let _ = spawn.end(process);
            }
        }
    }
}

/// What the part said in the diagnostics of the daemon, kept for the message of a failure.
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

/// What a test holds of a daemon for the part: its home, log, writer and clock, and what the
/// part said.
struct Daemon {
    home: PathBuf,
    memory: Arc<Memory>,
    writer: Arc<dyn Write>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    said: Said,
    /// The installed fake harness in which each launch puts the script of its session, and the
    /// steps of that script.
    kit: Option<(PathBuf, Vec<Step>)>,
}

impl Daemon {
    fn new(home: &Path) -> Self {
        let memory = Memory::new();
        let (diagnostics, queue) = Diagnostics::new();
        let said = Said::default();
        queue
            .write_to(said.clone())
            .expect("the thread of the diagnostics starts");
        Self {
            home: home.to_owned(),
            writer: Arc::clone(&memory) as Arc<dyn Write>,
            memory,
            clock: Arc::new(SystemClock),
            diagnostics,
            said,
            kit: None,
        }
    }

    /// The daemon whose launches each put the script of a session that plays `steps`, in the fake
    /// harness installed in `kit`.
    fn with_kit(mut self, kit: &Path, steps: Vec<Step>) -> Self {
        self.kit = Some((kit.to_owned(), steps));
        self
    }

    /// What the part said in the daemon's log so far.
    fn diagnosed(&self) -> String {
        String::from_utf8_lossy(&self.said.0.lock().unwrap_or_else(PoisonError::into_inner))
            .into_owned()
    }

    /// What the part said so far, and what each session's folder holds besides its stream: the
    /// record of the part and the record of the tree whole, the keeper's reach through its
    /// `Debug`, which shows no part of its token or of its proof key, and of any other file its
    /// name alone, as the reach that a keeper killed in its write leaves under another name, since
    /// the message of a failure stands in a public log.
    fn said(&self) -> String {
        let mut text = self.diagnosed();
        for entry in std::fs::read_dir(self.home.join(SESSIONS))
            .into_iter()
            .flatten()
            .flatten()
        {
            let folder = entry.path();
            text.push_str(&format!(
                "\n{}: {} lines in the stream",
                folder.display(),
                stream_lines(&folder).len()
            ));
            for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().into_owned();
                if name == REACH {
                    let reach = std::fs::read(file.path())
                        .ok()
                        .and_then(|bytes| serde_json::from_slice::<Reach>(&bytes).ok());
                    match reach {
                        Some(reach) => text.push_str(&format!("\n  {name}: {reach:?}")),
                        None => text.push_str(&format!("\n  {name}: does not read")),
                    }
                } else if name == KEPT || name == TREE {
                    let bytes = std::fs::read(file.path()).unwrap_or_default();
                    text.push_str(&format!("\n  {name}: {}", String::from_utf8_lossy(&bytes)));
                } else if name != STREAM {
                    text.push_str(&format!("\n  {name}"));
                }
            }
        }
        text
    }

    /// Waits within [`WAIT`] until `until` holds, and says what the part said where it does not.
    fn within(&self, what: &str, mut until: impl FnMut() -> bool) {
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        while !until() {
            assert!(
                !deadline.passed(),
                "{what} within {WAIT:?}; the part said:\n{}",
                self.said()
            );
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
    }

    /// Starts `part` as the daemon starts its parts.
    fn start(&self, part: &mut Launched) {
        let log = MemoryLog(Arc::clone(&self.memory));
        part.start(&With {
            home: &self.home,
            diagnostics: &self.diagnostics,
            writer: &self.writer,
            clock: &self.clock,
            port: 0,
            log: &log,
            grace: Duration::from_secs(1),
        })
        .expect("the part starts");
    }

    /// Asks `part` for the command of `route`, runs its job as the writer does, and gives the
    /// session that the command names or launches. A launch puts the script of its session first,
    /// under the id that the harness is given, and its session is the one that Hive derives from
    /// that id.
    fn ask(
        &self,
        part: &Launched,
        route: &str,
        session: Option<SessionId>,
        body: &serde_json::Value,
    ) -> Result<Option<SessionId>, Answer> {
        self.ask_in(&self.memory, part, route, session, body)
    }

    /// [`Daemon::ask`], with the record written in `memory`.
    fn ask_in(
        &self,
        memory: &Memory,
        part: &Launched,
        route: &str,
        session: Option<SessionId>,
        body: &serde_json::Value,
    ) -> Result<Option<SessionId>, Answer> {
        let recording = recording(part, route, session, body)?;
        if let Some(harness_id) = recording.harness_id() {
            assert_eq!(
                recording.session(),
                Some(SessionId::derived(&harness(), None, harness_id)),
                "a launched session is not the one that Hive derives from the id the harness is given"
            );
            if let Some((kit, steps)) = &self.kit {
                script(kit, harness_id, steps.clone());
            }
        }
        let named = recording.session();
        memory
            .run(|writing| recording.record(writing))
            .expect("the record is written");
        Ok(named)
    }
}

/// The command of `route` that `part` gives for a request of the person, not yet recorded.
fn recording(
    part: &Launched,
    route: &str,
    session: Option<SessionId>,
    body: &serde_json::Value,
) -> Result<Recording, Answer> {
    asked_of(&part.commands(), route, session, body)
}

/// The command of `route` that `commands` give for a request of the person, not yet recorded.
fn asked_of(
    commands: &Commands,
    route: &str,
    session: Option<SessionId>,
    body: &serde_json::Value,
) -> Result<Recording, Answer> {
    let body = body.to_string();
    let person = Actor::Person {
        person: PersonId::new(at(), [5; RANDOM_BYTES]),
    };
    commands.asked(Asked {
        route,
        session,
        body: body.as_bytes(),
        actor: Some(&person),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        at: at(),
    })
}

/// The body of a launch.
fn launch_body(brief: &str) -> serde_json::Value {
    serde_json::json!({
        "project": ProjectId::new(at(), [6; RANDOM_BYTES]).to_string(),
        "run": null,
        "role": null,
        "brief": brief,
    })
}
/// The lines of the stream of the session in `folder`.
fn stream_lines(folder: &Path) -> Vec<String> {
    std::fs::read_to_string(folder.join(STREAM))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The folder of each session that the part kept, by Hive's id.
fn kept_folders(home: &Path) -> BTreeMap<SessionId, PathBuf> {
    let mut folders = BTreeMap::new();
    for entry in std::fs::read_dir(home.join(SESSIONS))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Ok(bytes) = std::fs::read(entry.path().join(KEPT)) {
            let kept: hive::daemon::launched::part::Kept =
                serde_json::from_slice(&bytes).expect("the record reads");
            folders.insert(kept.session, entry.path());
        }
    }
    folders
}

/// Whether the stream of the session in `folder` replayed the prompt `text`.
fn replayed(folder: &Path, text: &str) -> bool {
    stream_lines(folder).iter().any(|line| {
        serde_json::from_str::<serde_json::Value>(line).is_ok_and(|value| {
            value["type"].as_str() == Some("user")
                && value["message"]["content"].as_str() == Some(text)
        })
    })
}

#[test]
fn the_daemon_is_killed_while_three_launched_sessions_run_and_after_its_restart_all_three_are_attached_and_none_lost_a_turn()
 {
    let home = Home::new("launched-part-restart").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(2));
    let first_taken = Arc::new(Taken::default());
    let mut first = part(every_seam(home.folder()), &kit, &first_taken);
    daemon.start(&mut first);
    for brief in ["Pick the apples.", "Pick the pears.", "Pick the plums."] {
        daemon
            .ask(&first, "sessions.launch", None, &launch_body(brief))
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    }
    daemon.within("the three sessions are launched", || {
        first.held().len() == 3
    });
    let sessions = first.held();
    let folders = kept_folders(home.folder());
    assert_eq!(
        folders.keys().copied().collect::<Vec<_>>(),
        sessions,
        "a launched session is not kept for the next start: look at launch in crates/hive/src/daemon/launched/part.rs"
    );
    for (session, folder) in &folders {
        daemon.within("each session takes its brief", || {
            first_taken.count(*session) > 0 && stream_lines(folder).len() >= 2
        });
    }
    for session in &sessions {
        daemon
            .ask(
                &first,
                "sessions.prompt",
                Some(*session),
                &serde_json::json!({ "text": "Count the baskets." }),
            )
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    }
    // The daemon is killed once each prompt is sent: the part takes nothing more, and its sessions
    // run on in their keepers, where the prompt's turn goes on without it. (A command whose record
    // is kept and which the part did not do before a kill is not done after the restart: the
    // module doc of the part.)
    for folder in folders.values() {
        daemon.within("the prompt reaches its session before the kill", || {
            replayed(folder, "Count the baskets.")
        });
    }
    drop(first);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    assert_eq!(
        again.held(),
        sessions,
        "a session is not attached after the restart: look at start in crates/hive/src/daemon/launched/part.rs"
    );
    for (session, folder) in &folders {
        daemon
            .ask(
                &again,
                "sessions.prompt",
                Some(*session),
                &serde_json::json!({ "text": "Carry them in." }),
            )
            .unwrap_or_else(|answer| {
                panic!("the prompt after the restart is refused: {}", answer.status)
            });
        daemon.within(
            "the prompt sent after the restart reaches its session",
            || replayed(folder, "Carry them in."),
        );
    }
    for (session, folder) in &folders {
        daemon.within("each session ends", || !folder.join(REACH).exists());
        let lines = stream_lines(folder);
        daemon.within("the part takes each line of the session", || {
            taken.count(*session) >= lines.len()
        });
        assert_eq!(
            taken.count(*session),
            lines.len(),
            "the part did not take each line of the session's stream once: a line was lost or taken twice"
        );
        for text in ["Count the baskets.", "Carry them in."] {
            assert!(
                replayed(folder, text),
                "the session lost the turn of {text:?}"
            );
        }
    }
    let kinds = daemon.memory.kinds();
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| *kind == "session.launched")
            .count(),
        3,
        "each launch is recorded once"
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| *kind == "session.prompted")
            .count(),
        6,
        "each prompt is recorded once"
    );
}

/// What gives one seam of the second to the first.
type Give = fn(&mut LaunchSeams, &LaunchSeams);

#[test]
fn a_launch_is_refused_naming_the_first_seam_that_the_daemon_is_not_given() {
    let home = Home::new("launched-part-seams").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let every = every_seam(home.folder());
    let steps: [(&str, Give); 7] = [
        ("placement (B36", |seams, every| {
            seams.placement.clone_from(&every.placement)
        }),
        ("workspace (B27", |seams, every| {
            seams.workspace.clone_from(&every.workspace)
        }),
        ("profile (B31", |seams, every| {
            seams.profile.clone_from(&every.profile)
        }),
        ("logins (B29", |seams, every| {
            seams.logins.clone_from(&every.logins)
        }),
        ("definitions (B11", |seams, every| {
            seams.definitions.clone_from(&every.definitions);
        }),
        ("program of the harness (B12", |seams, every| {
            seams.program.clone_from(&every.program);
        }),
        ("store of bodies (B08", |seams, every| {
            seams.bodies.clone_from(&every.bodies)
        }),
    ];
    let mut seams = LaunchSeams::default();
    for (named, give) in steps {
        let taken = Arc::new(Taken::default());
        let mut launched = part(seams.clone(), home.folder(), &taken);
        daemon.start(&mut launched);
        let refused = daemon
            .ask(
                &launched,
                "sessions.launch",
                None,
                &launch_body("Pick the apples."),
            )
            .expect_err("a launch without each seam is refused");
        assert_eq!(
            refused.status, 422,
            "a launch without a seam is no command_refused"
        );
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert!(
            words.contains("command_refused") && words.contains(named),
            "the refusal does not name the seam {named:?}: {words}"
        );
        give(&mut seams, &every);
    }
    assert!(
        daemon.memory.kinds().is_empty(),
        "a refused launch wrote an event"
    );
}

#[test]
fn a_command_on_a_session_that_the_part_does_not_hold_is_not_found_and_writes_nothing() {
    let home = Home::new("launched-part-unknown").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let taken = Arc::new(Taken::default());
    let mut launched = part(every_seam(home.folder()), home.folder(), &taken);
    daemon.start(&mut launched);
    let stranger = SessionId::new(at(), [8; RANDOM_BYTES]);
    for (route, body) in [
        ("sessions.prompt", serde_json::json!({ "text": "Go on." })),
        ("sessions.interrupt", serde_json::json!({})),
        ("sessions.stop", serde_json::json!({})),
    ] {
        let refused = daemon
            .ask(&launched, route, Some(stranger), &body)
            .expect_err("a command on a session that the part does not hold is refused");
        assert_eq!(refused.status, 404, "{route} on a stranger is not 404");
    }
    let stopped = part(every_seam(home.folder()), home.folder(), &taken);
    let refused = daemon
        .ask(
            &stopped,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .expect_err("a part that does not run launches nothing");
    assert_eq!(refused.status, 422);
    assert!(
        daemon.memory.kinds().is_empty(),
        "a refused command wrote an event"
    );
}

/// Whether the session in `folder` answered an interrupt, as the harness takes one.
fn answered_interrupt(folder: &Path) -> bool {
    stream_lines(folder).iter().any(|line| {
        serde_json::from_str::<serde_json::Value>(line).is_ok_and(|value| {
            value["type"].as_str() == Some("control_response")
                && value["response"]["subtype"].as_str() == Some("success")
        })
    })
}

/// The part of a test that launches one session playing `steps` in the fake harness installed in
/// `kit`, once its brief is taken: the daemon, the part, the session and its folder.
fn one_session(
    home: &Home,
    kit: &Path,
    steps: Vec<Step>,
) -> (Daemon, Launched, SessionId, PathBuf) {
    let daemon = Daemon::new(home.folder()).with_kit(kit, steps);
    let taken = Arc::new(Taken::default());
    let mut launched = part(every_seam(home.folder()), kit, &taken);
    daemon.start(&mut launched);
    let session = daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    daemon.within("the session is launched", || launched.held() == [session]);
    let folder = kept_folders(home.folder())
        .remove(&session)
        .expect("the launched session is kept for the next start");
    daemon.within("the session takes its brief", || {
        !taken.trees(session).is_empty() && stream_lines(&folder).len() >= 2
    });
    (daemon, launched, session, folder)
}

/// How many events of `kind` the store of `daemon` holds.
fn recorded(daemon: &Daemon, kind: &str) -> usize {
    daemon
        .memory
        .kinds()
        .iter()
        .filter(|held| *held == kind)
        .count()
}

#[test]
fn an_interrupt_through_the_part_is_recorded_once_and_reaches_its_session_which_goes_on() {
    let home = Home::new("launched-part-interrupt").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(
        &home,
        &kit,
        vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            Step::Await(Awaited::Interrupt),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    daemon
        .ask(
            &launched,
            "sessions.interrupt",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the interrupt is refused: {}", answer.status));
    daemon.within("the interrupt reaches its session", || {
        answered_interrupt(&folder)
    });
    assert_eq!(
        recorded(&daemon, "session.interrupted"),
        1,
        "the interrupt is not recorded once: look at asked in crates/hive/src/daemon/launched/commands.rs"
    );
    assert_eq!(
        launched.held(),
        [session],
        "an interrupted session is no longer held: look at steer in crates/hive/src/daemon/launched/part.rs"
    );
    daemon
        .ask(
            &launched,
            "sessions.prompt",
            Some(session),
            &serde_json::json!({ "text": "Carry them in." }),
        )
        .unwrap_or_else(|answer| {
            panic!(
                "the prompt after the interrupt is refused: {}",
                answer.status
            )
        });
    daemon.within("the session goes on after the interrupt", || {
        replayed(&folder, "Carry them in.")
    });
    daemon.within("the session ends", || !folder.join(REACH).exists());
}

#[test]
fn a_stop_through_the_part_is_recorded_once_ends_its_session_and_the_part_holds_it_no_more() {
    let home = Home::new("launched-part-stop").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(
        &home,
        &kit,
        vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    daemon
        .ask(
            &launched,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the part holds the stopped session no more", || {
        launched.held().is_empty()
    });
    daemon.within("the keeper ends with its stopped session", || {
        !folder.join(REACH).exists()
    });
    assert!(
        !folder.join(KEPT).exists(),
        "a stopped session is kept for the next start: look at stop in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(
        recorded(&daemon, "session.ended"),
        1,
        "the stop is not recorded once as an end"
    );
    let refused = daemon
        .ask(
            &launched,
            "sessions.prompt",
            Some(session),
            &serde_json::json!({ "text": "Go on." }),
        )
        .expect_err("a prompt to a stopped session is refused");
    assert_eq!(
        refused.status, 404,
        "a prompt to a stopped session is not 404"
    );
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), home.folder(), &taken);
    daemon.start(&mut again);
    assert!(
        again.held().is_empty(),
        "a stopped session is taken up again at the next start"
    );
}

#[test]
fn a_kept_session_whose_keeper_does_not_answer_is_kept_and_asked_again_and_forgotten_once_its_keeper_no_longer_runs()
 {
    let home = Home::new("launched-part-unanswered").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    // A port that reads the first line of each connection and closes it unanswered, as a keeper
    // whose places are all taken does, until the test lets it go.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("JSON"),
    )
    .expect("the reach");
    std::fs::write(folder.join(STREAM), b"{\"type\":\"system\"}\n").expect("the stream");
    let session = SessionId::new(at(), [12; RANDOM_BYTES]);
    let kept = hive::daemon::launched::part::Kept {
        session,
        run: RunId::new(at(), [1; RANDOM_BYTES]),
        agent: AgentId::new(at(), [2; RANDOM_BYTES]),
        reach: serde_json::json!({
            "session": "1b4e28ba-2fa1-41d2-883f-0016d3cca427",
            "version": VERSION,
            "process": folder.to_str().expect("a folder of UTF-8"),
        })
        .to_string(),
    };
    std::fs::write(folder.join(KEPT), serde_json::to_vec(&kept).expect("JSON"))
        .expect("the record");
    let letting_go = Arc::new(AtomicBool::new(false));
    let closer = {
        let letting_go = Arc::clone(&letting_go);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if letting_go.load(Ordering::SeqCst) {
                    return;
                }
                if let Ok(stream) = stream {
                    let _ = stream.set_read_timeout(Some(WAIT));
                    let _ = BufReader::new(&stream).read_line(&mut String::new());
                }
            }
        })
    };
    let taken = Arc::new(Taken::default());
    let mut launched = part_asking(LaunchSeams::default(), home.folder(), &taken, 300);
    daemon.start(&mut launched);
    daemon.within("the part asks the keeper again", || {
        daemon.diagnosed().matches("did not answer").count() >= 2
    });
    assert_eq!(
        launched.held(),
        [session],
        "a session whose keeper did not answer is taken for gone: look at Attacher in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        folder.join(KEPT).exists(),
        "a session whose keeper did not answer is not kept for the next start"
    );
    // The keeper goes: its port closes.
    letting_go.store(true, Ordering::SeqCst);
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port));
    closer.join().expect("the port of the test closes");
    daemon.within(
        "the part forgets the session whose keeper no longer runs",
        || launched.held().is_empty() && !folder.join(KEPT).exists(),
    );
}

#[test]
fn a_session_whose_keeper_was_killed_is_given_from_its_file_at_the_next_start_its_tree_is_ended_and_it_is_forgotten()
 {
    let home = Home::new("launched-part-killed").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let orphans = Orphans::of(&kit);
    let (daemon, launched, session, folder) = one_session(
        &home,
        &kit,
        vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            Step::Orphan { new_session: false },
            Step::Prompt {
                text: "Run the build in the background.".into(),
                nobody: false,
            },
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    let orphan = the_orphan(&orphans);
    let reach: Reach =
        serde_json::from_slice(&std::fs::read(folder.join(REACH)).expect("the reach"))
            .expect("the reach reads");
    let record: Record =
        serde_json::from_slice(&std::fs::read(folder.join(TREE)).expect("the record of the tree"))
            .expect("the record of the tree reads");
    assert_eq!(
        record.keeper_start,
        start_of(reach.keeper),
        "the keeper does not record its own start: look at keep in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert!(
        record.keeper_start.is_some(),
        "the record holds no start of the keeper: look at start_of in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert_eq!(
        record.boot.is_some(),
        cfg!(target_os = "linux"),
        "the record holds no boot of the system on Linux: look at keep in crates/hive/src/daemon/launched/keeper.rs"
    );
    // The daemon is killed, and then the keeper, which leaves the harness's tree on Linux and
    // macOS.
    drop(launched);
    hive_testkit::fake::orphan::kill(reach.keeper);
    assert!(
        gone_within(reach.keeper),
        "the keeper runs on after it was killed"
    );
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within(
        "the part forgets the session whose keeper was killed",
        || again.held().is_empty() && !folder.join(KEPT).exists(),
    );
    assert!(
        gone_within(orphan),
        "the tree that the killed keeper left runs on after the restart: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    let lines = stream_lines(&folder);
    assert_eq!(
        taken.count(session),
        lines.len(),
        "the lines of the session whose keeper was killed are not given from its file once each"
    );
}

#[test]
fn a_command_whose_record_the_log_does_not_hold_does_nothing() {
    let home = Home::new("launched-part-unkept").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    // The record of this prompt is written in another store than the one the part reads.
    let elsewhere = Memory::new();
    daemon
        .ask_in(
            &elsewhere,
            &launched,
            "sessions.prompt",
            Some(session),
            &serde_json::json!({ "text": "Lost on the way." }),
        )
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the part says that the record was not kept", || {
        daemon.diagnosed().contains("was not kept")
    });
    daemon
        .ask(
            &launched,
            "sessions.prompt",
            Some(session),
            &serde_json::json!({ "text": "Carry them in." }),
        )
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within(
        "the prompt whose record is kept reaches its session",
        || replayed(&folder, "Carry them in."),
    );
    assert!(
        !replayed(&folder, "Lost on the way."),
        "a prompt whose record the log does not hold reached its session: look at kept in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The person's definitions, which ask for nothing, and which look first at what the launch's
/// folder holds, and at whether the part holds the session: a launch asks for its definition
/// before its keeper starts.
struct Peeking {
    sessions: PathBuf,
    /// The commands of the part, through which it asks whether the part holds the session: an
    /// interrupt of a session that the part does not hold is refused before anything is written.
    commands: Mutex<Option<Commands>>,
    /// What it found at each launch.
    found: Mutex<Vec<Found>>,
}

/// What [`Peeking`] found at a launch, as the launch asked for its definition.
struct Found {
    /// What the part kept in the launch's folder ([`KEPT`]).
    kept: Option<Vec<u8>>,
    /// Whether its keeper's reach was there.
    reached: bool,
    /// Whether the part held the session.
    held: bool,
}

impl Definitions for Peeking {
    fn definition(&self, launch: &Launch) -> io::Result<Definition> {
        let folder = launch
            .harness_id
            .as_ref()
            .map(|id| hive_claude::launch::folder(&self.sessions, id));
        let kept = folder
            .as_ref()
            .and_then(|folder| std::fs::read(folder.join(KEPT)).ok());
        let reached = folder.is_some_and(|folder| folder.join(REACH).exists());
        let held = launch.harness_id.as_ref().is_some_and(|id| {
            let session = SessionId::derived(&harness(), None, id);
            self.commands
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .is_some_and(|commands| {
                    asked_of(
                        commands,
                        "sessions.interrupt",
                        Some(session),
                        &serde_json::json!({}),
                    )
                    .is_ok()
                })
        });
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Found {
                kept,
                reached,
                held,
            });
        Ok(Definition::default())
    }
}

/// The person's definitions, which do not read.
struct Unreadable;

impl Definitions for Unreadable {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        Err(io::Error::other("the definition of the test does not read"))
    }
}

#[test]
fn a_launch_keeps_its_session_before_its_keeper_starts_so_that_a_daemon_killed_after_finds_it_again()
 {
    let home = Home::new("launched-part-kept-first").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let peeking = Arc::new(Peeking {
        sessions: home.folder().join(SESSIONS),
        commands: Mutex::new(None),
        found: Mutex::new(Vec::new()),
    });
    let mut seams = every_seam(home.folder());
    seams.definitions = Some(Arc::clone(&peeking) as Arc<dyn Definitions>);
    let taken = Arc::new(Taken::default());
    let mut first = part(seams, &kit, &taken);
    *peeking
        .commands
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(first.commands());
    daemon.start(&mut first);
    let session = daemon
        .ask(
            &first,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    daemon.within("the session is launched", || first.held() == [session]);
    let folder = kept_folders(home.folder())
        .remove(&session)
        .expect("the launched session is kept for the next start");
    // The commands of the part hold what holds the seam: taken out, so that nothing holds itself.
    peeking
        .commands
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let found = std::mem::take(&mut *peeking.found.lock().unwrap_or_else(PoisonError::into_inner));
    let [
        Found {
            kept: Some(before),
            reached: false,
            held,
        },
    ] = found.as_slice()
    else {
        panic!(
            "the launch did not keep its session before its keeper started: look at launch in crates/hive/src/daemon/launched/part.rs"
        );
    };
    assert!(
        *held,
        "the part did not hold the session from its record on, before its keeper started: look at launch in crates/hive/src/daemon/launched/part.rs"
    );
    // What a kill at any step after the record leaves is the record that the launch ends with.
    assert_eq!(
        Some(before),
        std::fs::read(folder.join(KEPT)).ok().as_ref(),
        "the record kept before the keeper started is not the one that the launch ends with"
    );
    daemon.within("the session takes its brief", || {
        taken.count(session) > 0 && stream_lines(&folder).len() >= 2
    });
    let placed = BTreeSet::from([(
        Some(RunId::new(at(), [1; RANDOM_BYTES])),
        Some(AgentId::new(at(), [1; RANDOM_BYTES])),
    )]);
    assert_eq!(
        taken.trees(session),
        placed,
        "the events of the session's stream do not carry the run and the agent of its launch: look at Answering in crates/hive/src/daemon/launched/part.rs"
    );
    drop(first);
    let again_taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &again_taken);
    daemon.start(&mut again);
    assert_eq!(
        again.held(),
        [session],
        "the session is not found again after the kill"
    );
    daemon
        .ask(
            &again,
            "sessions.prompt",
            Some(session),
            &serde_json::json!({ "text": "Carry them in." }),
        )
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt after the kill reaches its session", || {
        replayed(&folder, "Carry them in.")
    });
    // The prompt reaches the keeper apart from the lines that the part takes again.
    daemon.within("the part takes events of the session again", || {
        !again_taken.trees(session).is_empty()
    });
    assert_eq!(
        again_taken.trees(session),
        placed,
        "the events of a session taken up again do not carry the run and the agent of its launch"
    );
    daemon.within("the session ends", || !folder.join(REACH).exists());
}

#[test]
fn a_session_kept_by_a_launch_cut_before_its_keeper_started_is_forgotten_at_the_next_start() {
    let home = Home::new("launched-part-cut").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("cut");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let kept = hive::daemon::launched::part::Kept {
        session: SessionId::new(at(), [13; RANDOM_BYTES]),
        run: RunId::new(at(), [1; RANDOM_BYTES]),
        agent: AgentId::new(at(), [2; RANDOM_BYTES]),
        reach: serde_json::json!({
            "session": "1b4e28ba-2fa1-41d2-883f-0016d3cca427",
            "version": VERSION,
            "process": folder.to_str().expect("a folder of UTF-8"),
        })
        .to_string(),
    };
    std::fs::write(folder.join(KEPT), serde_json::to_vec(&kept).expect("JSON"))
        .expect("the record");
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within(
        "the part forgets a session whose keeper never started",
        || launched.held().is_empty() && !folder.join(KEPT).exists(),
    );
    assert!(
        daemon.diagnosed().contains("cut before its keeper started"),
        "the part does not say why it forgets the session"
    );
}

#[test]
fn a_kept_session_whose_reach_does_not_read_is_neither_taken_up_nor_ended() {
    let home = Home::new("launched-part-unread").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("other");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let session = SessionId::new(at(), [14; RANDOM_BYTES]);
    let kept = hive::daemon::launched::part::Kept {
        session,
        run: RunId::new(at(), [1; RANDOM_BYTES]),
        agent: AgentId::new(at(), [2; RANDOM_BYTES]),
        reach: serde_json::json!({ "written": "by another build" }).to_string(),
    };
    std::fs::write(folder.join(KEPT), serde_json::to_vec(&kept).expect("JSON"))
        .expect("the record");
    std::fs::write(folder.join(TREE), br#"{"harness":4242,"start":null}"#)
        .expect("a record of a tree");
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the part says that the reach does not read", || {
        daemon.diagnosed().contains("does not read")
    });
    assert!(
        launched.held().is_empty(),
        "a session whose reach does not read is held"
    );
    assert!(
        folder.join(KEPT).exists() && folder.join(TREE).exists(),
        "a session whose reach does not read is taken for gone: look at start in crates/hive/src/daemon/launched/part.rs"
    );
}

#[test]
fn a_launch_that_fails_before_its_keeper_starts_keeps_nothing() {
    let home = Home::new("launched-part-failed").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    seams.definitions = Some(Arc::new(Unreadable));
    let taken = Arc::new(Taken::default());
    let mut launched = part(seams, &kit, &taken);
    daemon.start(&mut launched);
    daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within(
        "the part says that the launch failed at its definition",
        || {
            daemon
                .diagnosed()
                .contains("the definition of the test does not read")
        },
    );
    assert!(
        launched.held().is_empty() && kept_folders(home.folder()).is_empty(),
        "a launch that failed is kept for the next start: look at unkeep in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The variable that makes [`cut_keeper`] play a keeper cut once it wrote a file of its own: the
/// name of that file.
const CUT_ROLE: &str = "HIVE_LAUNCHED_CUT";

/// The name of [`cut_keeper`] among the tests of the executable.
const CUT: &str = "part::cut_keeper";

/// A program of the test below, which plays a keeper cut after it wrote a file of its own in the
/// session's folder and before it told its reach: it reads the spec of its session on its standard
/// input, writes in the session's folder the file that its variable names, and ends without a word.
/// Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn cut_keeper() {
    let Some(name) = std::env::var_os(CUT_ROLE) else {
        return;
    };
    let mut text = Vec::new();
    io::Read::read_to_end(&mut io::stdin().lock(), &mut text).expect("the spec of the session");
    let spec: serde_json::Value = serde_json::from_slice(&text).expect("a spec that reads");
    let folder = PathBuf::from(spec["folder"].as_str().expect("the session's folder"));
    std::fs::write(folder.join(name), b"{}").expect("the file of the keeper");
    std::process::exit(1);
}

/// A launch that fails once its keeper wrote its reach, or the record of its tree, keeps its
/// session for the next start of the daemon: a keeper or a tree of it may be left, which the next
/// start takes up or ends. The keeper is a program of the test that writes the one file and ends
/// before it tells its reach, as a keeper cut there does, and the launch fails.
#[test]
fn a_launch_that_fails_once_its_keeper_wrote_its_reach_or_its_tree_keeps_its_session_for_the_next_start()
 {
    for (left, word) in [
        (REACH, "launched-part-cut-reach"),
        (TREE, "launched-part-cut-tree"),
    ] {
        let home = Home::new(word).expect("a folder");
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
        let taken = Arc::new(Taken::default());
        let mut launched = part_kept_by(
            every_seam(home.folder()),
            &taken,
            Keeper {
                program: std::env::current_exe().expect("the path of the test executable"),
                words: vec![CUT.into(), "--exact".into(), "--ignored".into()],
                // The variables of the fake harness, whose version the launch asks for with them.
                vars: vec![
                    (CUT_ROLE.into(), left.into()),
                    (hive_testkit::fake::args::HOME.into(), kit.clone().into()),
                    (hive_testkit::fake::args::DIALECT.into(), HARNESS.into()),
                ],
                again_most: AGAIN_MOST,
            },
        );
        daemon.start(&mut launched);
        let session = daemon
            .ask(
                &launched,
                "sessions.launch",
                None,
                &launch_body("Pick the apples."),
            )
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
            .expect("a launch names its session");
        // The part says that the launch failed once it kept or removed what the launch kept.
        daemon.within("the part says that the launch failed", || {
            daemon
                .diagnosed()
                .contains(&format!("the launch of the session {session} failed"))
        });
        assert!(
            launched.held().is_empty(),
            "a session whose launch failed is held"
        );
        let folder = kept_folders(home.folder())
            .remove(&session)
            .unwrap_or_else(|| {
                panic!(
                    "a launch that failed once its keeper wrote {left} is not kept for the next start: look at unkeep in crates/hive/src/daemon/launched/part.rs"
                )
            });
        assert!(
            folder.join(left).exists(),
            "the file that the keeper wrote is gone"
        );
        assert!(
            daemon.diagnosed().contains("whose launch failed is kept"),
            "the part does not say why it keeps the session"
        );
    }
}

#[test]
fn a_launch_whose_folder_is_there_already_is_refused_and_starts_no_keeper() {
    let home = Home::new("launched-part-folder").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let taken = Arc::new(Taken::default());
    let mut launched = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut launched);
    let recording = recording(
        &launched,
        "sessions.launch",
        None,
        &launch_body("Pick the apples."),
    )
    .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    let harness_id = recording
        .harness_id()
        .expect("a launch gives the harness an id")
        .clone();
    // The folder of that id is an earlier session's, as where the id was drawn again.
    let folder = hive_claude::launch::folder(&home.folder().join(SESSIONS), &harness_id);
    std::fs::create_dir_all(&folder).expect("an earlier session's folder");
    std::fs::write(folder.join("earlier.txt"), b"an earlier session").expect("its file");
    daemon
        .memory
        .run(|writing| recording.record(writing))
        .expect("the record is written");
    daemon.within("the part says that the folder is there already", || {
        daemon.diagnosed().contains("is there already")
    });
    assert!(
        launched.held().is_empty(),
        "a launch into a folder that is there already is held: look at launch in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        !folder.join(KEPT).exists() && !folder.join(REACH).exists(),
        "a launch into a folder that is there already wrote into it"
    );
    assert_eq!(
        std::fs::read(folder.join("earlier.txt")).ok().as_deref(),
        Some(&b"an earlier session"[..]),
        "the earlier session's folder is changed"
    );
}

#[test]
fn a_session_whose_version_is_no_longer_tested_is_stopped_through_its_keeper() {
    let home = Home::new("launched-part-untested").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    drop(launched);
    // The harness was updated while the daemon was down: the declaration tests its version no
    // more.
    let mut kept: hive::daemon::launched::part::Kept =
        serde_json::from_slice(&std::fs::read(folder.join(KEPT)).expect("the record"))
            .expect("the record reads");
    let mut reach: serde_json::Value = serde_json::from_str(&kept.reach).expect("the reach reads");
    reach["version"] = serde_json::json!("9.9.9");
    kept.reach = reach.to_string();
    std::fs::write(folder.join(KEPT), serde_json::to_vec(&kept).expect("JSON"))
        .expect("the record");
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    assert_eq!(again.held(), [session], "the session is not held again");
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the session whose version is not tested is stopped", || {
        again.held().is_empty() && !folder.join(REACH).exists()
    });
    assert!(
        !folder.join(KEPT).exists(),
        "a stopped session is kept for the next start"
    );
}

/// A workspace seam whose error names a folder of the node.
struct Missing;

impl Workspaces for Missing {
    fn workspace(&self, _: ProjectId, _: &Placement) -> io::Result<PathBuf> {
        Err(io::Error::other(
            "the workspace folder /projects/orchard is missing",
        ))
    }
}

#[test]
fn a_seam_that_fails_refuses_the_launch_with_words_that_name_no_folder_of_the_node() {
    let home = Home::new("launched-part-seam-error").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    seams.workspace = Some(Arc::new(Missing));
    let taken = Arc::new(Taken::default());
    let mut launched = part(seams, home.folder(), &taken);
    daemon.start(&mut launched);
    let refused = daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .expect_err("a launch whose seam fails is refused");
    assert_eq!(refused.status, 422);
    let words = String::from_utf8_lossy(&refused.body).into_owned();
    assert!(
        words.contains("workspace") && !words.contains("/projects/orchard"),
        "the refusal gives the client the words of the seam: look at launch_of in crates/hive/src/daemon/launched/commands.rs"
    );
    daemon.within("the daemon's log says why the seam failed", || {
        daemon.diagnosed().contains("/projects/orchard")
    });
}

/// A port of the loopback address that refuses connections: one that the test bound and closed.
fn closed_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|listener| listener.local_addr())
        .expect("a port")
        .port()
}

/// Writes in `folder` the record of a session `session` that the part kept, whose reach names
/// the folder, and one line of its stream.
fn kept_with_a_line(folder: &Path, session: SessionId) {
    std::fs::create_dir_all(folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"type\":\"system\"}\n").expect("the stream");
    let kept = hive::daemon::launched::part::Kept {
        session,
        run: RunId::new(at(), [1; RANDOM_BYTES]),
        agent: AgentId::new(at(), [2; RANDOM_BYTES]),
        reach: serde_json::json!({
            "session": "1b4e28ba-2fa1-41d2-883f-0016d3cca427",
            "version": VERSION,
            "process": folder.to_str().expect("a folder of UTF-8"),
        })
        .to_string(),
    };
    std::fs::write(folder.join(KEPT), serde_json::to_vec(&kept).expect("JSON"))
        .expect("the record");
}

/// Writes in `folder` the reach of a keeper of the id `keeper` whose port refuses connections, as
/// a keeper that no longer runs leaves it.
fn reach_left(folder: &Path, keeper: u32) {
    let reach = Reach {
        port: closed_port(),
        token: "d4".repeat(32),
        proof: ProofKey::from_bytes([0x3c; 32]),
        keeper,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("JSON"),
    )
    .expect("the reach");
}

/// Writes in `folder` the record of the tree `record`, as a keeper writes it once its harness
/// runs: whole or not at all, by a file of another name moved onto it, since the part may read it
/// meanwhile.
fn tree_left(folder: &Path, record: &Record) {
    let written = folder.join("tree.json.test");
    std::fs::write(&written, serde_json::to_vec(record).expect("JSON"))
        .and_then(|()| std::fs::rename(&written, folder.join(TREE)))
        .expect("the record of the tree");
}

/// The id that no process holds: Windows gives no id so high, and Linux and macOS none beyond
/// the ids of their processes.
const NO_PROCESS: u32 = u32::MAX - 2;

#[test]
fn a_kept_session_whose_keepers_id_a_process_of_another_start_holds_is_taken_up_as_one_whose_keeper_no_longer_runs()
 {
    let home = Home::new("launched-part-reused").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("reused");
    let session = SessionId::new(at(), [15; RANDOM_BYTES]);
    kept_with_a_line(&folder, session);
    // The process that holds the keeper's id is the test's own, which runs, as where the system
    // gave the id of a keeper gone to another process. The keeper recorded another start of
    // itself: the start is the seam, since the system cannot be made to give an id again, and it
    // is never ordered against the clock, so a process of a later time is no more the keeper than
    // one of an earlier, as after a restart of the system with its clock behind.
    reach_left(&folder, std::process::id());
    let own = start_of(std::process::id());
    assert!(own.is_some(), "the start of the test's process is not read");
    tree_left(
        &folder,
        &Record {
            harness: NO_PROCESS,
            start: None,
            keeper_start: own.map(|start| start.wrapping_sub(1)),
            boot: None,
        },
    );
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within(
        "the part takes up the session as one whose keeper no longer runs",
        || launched.held().is_empty() && !folder.join(KEPT).exists(),
    );
    assert_eq!(
        taken.count(session),
        1,
        "the line of the session's file is not given once: look at Attacher in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The other side of the test above, on Windows, where the spawn takes any process that holds the
/// keeper's id for the keeper: a process under the keeper's id that Windows created at the start
/// that the keeper recorded of itself is the keeper, whatever the clock says now, and a keeper
/// that does not answer keeps its session, which is asked again and loses nothing.
#[cfg(windows)]
#[test]
fn a_kept_session_whose_keepers_id_names_a_process_of_the_start_that_the_keeper_recorded_is_kept_and_asked_again()
 {
    let home = Home::new("launched-part-same-start").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("same");
    let session = SessionId::new(at(), [18; RANDOM_BYTES]);
    kept_with_a_line(&folder, session);
    reach_left(&folder, std::process::id());
    // The reach's file says that it was written long before the process was created, as where the
    // clock was set back while the keeper started: the time of a file names no process.
    std::fs::OpenOptions::new()
        .write(true)
        .open(folder.join(REACH))
        .and_then(|file| {
            file.set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(978_307_200))
        })
        .expect("the time of the reach is set");
    tree_left(
        &folder,
        &Record {
            harness: NO_PROCESS,
            start: None,
            keeper_start: start_of(std::process::id()),
            boot: None,
        },
    );
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the part says that the keeper did not answer", || {
        daemon.diagnosed().contains("did not answer")
    });
    assert_eq!(
        launched.held(),
        [session],
        "a session whose keeper runs by its start is not held: look at not_the_keeper in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        folder.join(KEPT).exists() && folder.join(REACH).exists() && folder.join(TREE).exists(),
        "the session of a keeper that runs by its start is taken for gone: look at not_the_keeper in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(
        taken.count(session),
        0,
        "the lines of a session whose keeper runs are given from its file"
    );
}

/// A process of the test that waits on its input, killed and reaped as this is dropped, whatever
/// the test asserts.
#[cfg(windows)]
struct Waiting(std::process::Child);

#[cfg(windows)]
impl Drop for Waiting {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A process of the test that waits on its input, as a harness that waits for its next prompt.
#[cfg(windows)]
fn waiting() -> Waiting {
    use std::process::{Command, Stdio};
    Waiting(
        Command::new(std::env::current_exe().expect("the path of the test executable"))
            .args([HELPER, "--exact", "--ignored"])
            .env(ROLE, "keep")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a process of the test"),
    )
}

/// A keeper gone is no tree ended (#750): on Windows the keeper's job ends the tree as it closes,
/// which the end of the keeper does not prove, so the part ends the harness that the record of the
/// tree names, where the process of its id was created at the start that the keeper recorded,
/// before it forgets the session. Linux and macOS end the harness's group, which the tests of the
/// part's sweep and the killed keeper hold.
#[cfg(windows)]
#[test]
fn a_session_whose_keeper_is_gone_has_the_harness_that_it_left_ended_before_it_is_forgotten() {
    let home = Home::new("launched-part-left-harness").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("left");
    let session = SessionId::new(at(), [16; RANDOM_BYTES]);
    kept_with_a_line(&folder, session);
    // The harness that a keeper gone left running, as a killed keeper's job may for a while.
    let mut harness = waiting();
    tree_left(
        &folder,
        &Record {
            harness: harness.0.id(),
            start: start_of(harness.0.id()),
            keeper_start: None,
            boot: None,
        },
    );
    reach_left(&folder, NO_PROCESS);
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the part forgets the session", || {
        launched.held().is_empty() && !folder.join(KEPT).exists()
    });
    assert!(
        matches!(harness.0.try_wait(), Ok(Some(_))),
        "the harness that a keeper gone left runs on after its session was forgotten: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
}

/// After a restart of the system Windows may give the id of a harness gone to a process of the new
/// boot, and where the clock of the new boot stands behind, that process was created before the
/// record of the tree was written: a process under the harness's id that Windows created at another
/// time than the harness is another one, which is never ended, and the session is forgotten. The
/// process is one of the test, created before the record, and the record names another start of
/// it: the start is the seam, since the system cannot be made to give an id again.
#[cfg(windows)]
#[test]
fn a_process_under_the_id_of_the_harness_created_at_another_time_than_the_harness_is_never_ended() {
    let home = Home::new("launched-part-other-harness").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let folder = home.folder().join(SESSIONS).join("other");
    let session = SessionId::new(at(), [19; RANDOM_BYTES]);
    kept_with_a_line(&folder, session);
    let mut other = waiting();
    let created = start_of(other.0.id());
    assert!(
        created.is_some(),
        "the start of a process that runs is not read"
    );
    tree_left(
        &folder,
        &Record {
            harness: other.0.id(),
            start: created.map(|start| start.wrapping_add(1)),
            keeper_start: None,
            boot: None,
        },
    );
    reach_left(&folder, NO_PROCESS);
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the part forgets the session", || {
        launched.held().is_empty() && !folder.join(KEPT).exists()
    });
    assert!(
        matches!(other.0.try_wait(), Ok(None)),
        "a process under the harness's id that is not the harness by its start was ended: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        daemon
            .diagnosed()
            .contains("created at another time than the harness"),
        "the part does not say why it ends nothing"
    );
}

/// A clock of the daemon that moves an hour on at each reading, so that each pause of the part
/// ends after one slice of its wait, and that counts its readings: each pause of the part's thread
/// that takes the kept sessions up reads it twice.
#[cfg(windows)]
#[derive(Default)]
struct Stepping(AtomicU64);

#[cfg(windows)]
impl Clock for Stepping {
    fn now(&self) -> Timestamp {
        let read = i64::try_from(self.0.fetch_add(1, Ordering::SeqCst)).unwrap_or(i64::MAX);
        Timestamp::from_unix_millis(
            read.saturating_mul(3_600_000)
                .saturating_add(1_790_000_000_000),
        )
        .unwrap_or(Timestamp::MIN)
    }
}

#[cfg(windows)]
impl Stepping {
    /// Waits until the part's thread paused six more times, and so asked again at least five
    /// times.
    fn asked_again(&self, daemon: &Daemon) {
        let read = self.0.load(Ordering::SeqCst);
        daemon.within("the part asks again five times", || {
            self.0.load(Ordering::SeqCst) >= read + 12
        });
    }
}

/// On Windows a session whose keeper is gone, and whose harness may run where Windows does not
/// tell, is kept with the record of its tree and asked again, and the lines of its file are given
/// once: a session that waits for the end of its tree is not given again. What the part says of it
/// is said once, and again only where it changes: a record of an earlier build, which names the
/// harness by no start while a process of the test holds its id, is said once, and that process is
/// never ended by the id alone; once it ended, the session is forgotten. The id 0, which no process
/// of a launch holds, is one of which Windows tells nothing.
#[cfg(windows)]
#[test]
fn a_session_kept_for_a_tree_that_may_run_is_given_once_and_said_once_until_what_is_said_changes() {
    let home = Home::new("launched-part-untold-harness").expect("a folder");
    let mut daemon = Daemon::new(home.folder());
    let clock = Arc::new(Stepping::default());
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let folder = home.folder().join(SESSIONS).join("untold");
    let session = SessionId::new(at(), [17; RANDOM_BYTES]);
    kept_with_a_line(&folder, session);
    let untold = Record {
        harness: 0,
        start: None,
        keeper_start: None,
        boot: None,
    };
    tree_left(&folder, &untold);
    reach_left(&folder, NO_PROCESS);
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    let may_run = "may run and is not ended";
    daemon.within("the part says that a harness of the tree may run", || {
        daemon.diagnosed().contains(may_run)
    });
    clock.asked_again(&daemon);
    assert_eq!(
        daemon.diagnosed().matches(may_run).count(),
        1,
        "the part says the same of a session that it keeps at each ask: look at Attacher::forget in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(
        launched.held(),
        [session],
        "a session whose harness may run is forgotten: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        folder.join(KEPT).exists() && folder.join(TREE).exists(),
        "a session whose harness may run is not kept with the record of its tree"
    );
    // What changes is said once: a record of an earlier build while a process holds the id.
    let mut holder = waiting();
    tree_left(
        &folder,
        &Record {
            harness: holder.0.id(),
            ..untold
        },
    );
    let earlier = "the record of an earlier build names by no start";
    daemon.within("the part says what changed", || {
        daemon.diagnosed().contains(earlier)
    });
    let runs = |holder: &mut Waiting| matches!(holder.0.try_wait(), Ok(None));
    assert!(
        runs(&mut holder),
        "a process was ended by the id of a harness alone: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    clock.asked_again(&daemon);
    assert_eq!(
        daemon.diagnosed().matches(earlier).count(),
        1,
        "the part says the same of a session that it keeps at each ask"
    );
    assert!(
        runs(&mut holder),
        "a process was ended by the id of a harness alone at a later ask"
    );
    assert_eq!(launched.held(), [session]);
    // Once that process ended, no harness of the tree runs, and the session is forgotten.
    let _ = holder.0.kill();
    let _ = holder.0.wait();
    daemon.within("the part forgets the session", || {
        launched.held().is_empty() && !folder.join(KEPT).exists()
    });
    assert_eq!(
        taken.count(session),
        1,
        "the lines of a session whose tree is not yet ended are given again: look at Attacher in crates/hive/src/daemon/launched/part.rs"
    );
}
