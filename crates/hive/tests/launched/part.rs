//! The part `launched` and its commands, over the fake harness of the test kit in the dialect of
//! Claude Code and without the hub: each seam of a launch is the test's own, the writer and the log
//! are a store in memory, and each keeper is the helper of [`super::keeper`].
//!
//! The script line of B32: the daemon is killed while three launched sessions run; after its
//! restart all three are attached and none lost a turn.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, BufRead as _, BufReader, Read as _};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::hub::NotWritten;
use hive::daemon::launched::commands::{
    Asked, Bodies, Commands, LaunchSeams, NotLaunched, Placed, Placing, Profiles, Recording, Runs,
    ToPlace, WithoutHub, Workspaces, sessions_in,
};
use hive::daemon::launched::conversation::{Conversations, transcripts};
use hive::daemon::launched::keeper::{
    ARRIVED, Ask, ERRORS, REACH, Reach, Record, STREAM, TREE, Tell, boot, start_of,
};
use hive::daemon::launched::part::{
    ACT_MOST, Answers, Begins, Given, Intake, KEPT, Keeper, LAUNCHING, LIMITS, Launched, Launching,
    Lets, NotHeld, Outcome, PENDING, Pending, Rests, SESSIONS, SPENT, Versions,
};
use hive::daemon::launched::seeking::LOOK;
use hive::daemon::launched::spawn::{AGAIN_MOST, KeeperSpawn};
use hive::daemon::live::{Growth, Watch};
use hive::daemon::parts::{Known, Log, Part, With};
use hive::daemon::served::{Decided, Deciding, Flight, Handing, OverStore, PartJob, Write};
use hive::daemon::sources::SystemClock;
use hive::enforce::launch::Left;
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark, VaultOf};
use hive_adapter::{
    Adapter as _, AdapterLevel, Capability, Cx, HarnessVersion, Input, Known as KnownSessions,
    Launch, Observed, OpenCall, Standing as Stands, Tree,
};
use hive_api::contract::proof::ProofKey;
use hive_api::server::Answer;
use hive_api::server::read::{Projected, Unmade, World};
use hive_claude::adapter::{ClaudeCode, declaration, harness};
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Judged, Logins, Observing};
use hive_claude::launch::env::Login;
use hive_claude::launch::rest::{Busy, SAYS, WAKES_WITHIN};
use hive_claude::launch::spawn::Spawn as _;
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_core::account::Limit;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock};
use hive_core::cost::{Count, Money};
use hive_core::event::permission::{PermissionVerdict, Requested};
use hive_core::event::session::Started;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReadEvent, Source, budget, run, turn,
};
use hive_core::handle::Handle;
use hive_core::id::{
    AccountFingerprint, AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId,
    SessionId, TurnId, WorkspaceId,
};
use hive_core::name::{RoleName, RunName};
use hive_core::placement::{AccountRef, Placement, PlacementFields};
use hive_core::plan::DefinitionVersion;
use hive_core::spine::{EndCause, RunOutcome, Shape, Trigger, TurnEndCause};
use hive_core::time::Timestamp;
use hive_store::contract::{
    Appended, Blobs, Claim, Counts, Difference, Entry, MemoryStore, Page, Position, ReadError,
    Reader, Scope, Store as _, StoreError, StoreId, Stored, Writer, catch_up,
};
use hive_store::ingest::Ingest;
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::claude::stream::HOOK_WROTE;
use hive_testkit::fake::install::{Folder, Installed, Reached};
use hive_testkit::fake::orphan::Orphans;
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, State, Step, Timed, ToolEnd, Usage};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::{MatchKey, Matcher};

use super::keeper::{HELPER, ONE_THREAD, ROLE};
use super::spawn::{MISHEARD, MISHEARD_HELPER};
use super::tree::{WAIT, gone_within, the_orphan};

mod rotate;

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
    /// Whether the log does not read.
    unread: Arc<AtomicBool>,
    /// Every event that the jobs wrote.
    written: MemoryStore,
    /// The events that the writer committed, which the log reads.
    committed: MemoryStore,
}

impl Stores {
    /// Commits what the jobs wrote since the last commit. An event that took the place of a
    /// committed one would be passed over here without a word, so two ids of one draw fail the test.
    fn commit(&mut self) {
        let written = events(&self.written.reader());
        let committed = events(&self.committed.reader());
        assert!(
            written.starts_with(&committed),
            "a job wrote an event under an id that the log holds already: give each part and each process of the test a seed of its own"
        );
        let texts = written[committed.len()..].to_vec();
        if !texts.is_empty() {
            self.committed.append(texts).expect("the store commits");
        }
    }
}

/// Runs `job` on `writer`, whose store `reader` reads, as the hub runs the job of a command. The bodies go into
/// a store of their own.
fn decided<T>(
    writer: &mut dyn Writer,
    reader: impl Reader,
    job: impl FnOnce(&mut dyn Deciding) -> T,
) -> T {
    let draw = hive_core::clock::Draw::given(at(), [14; RANDOM_BYTES]);
    let mut bodies = MemoryStore::new(StoreId::new(draw));
    let mut writing = OverStore::new(writer, reader);
    job(&mut WithoutHub::new(&mut writing, &mut bodies))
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

impl Memory {
    fn new() -> Arc<Self> {
        let store = |seed| {
            MemoryStore::new(StoreId::new(hive_core::clock::Draw::given(
                at(),
                [seed; RANDOM_BYTES],
            )))
        };
        Arc::new(Self(Mutex::new(Stores {
            unread: Arc::default(),
            written: store(9),
            committed: store(10),
        })))
    }

    /// Runs a job on the store, as the writer of the store runs it, once what the jobs before it
    /// wrote is committed.
    fn run<T>(&self, job: impl FnOnce(&mut dyn Deciding) -> T) -> T {
        let mut stores = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stores.commit();
        let reader = stores.written.reader();
        decided(&mut stores.written, reader, job)
    }

    /// Brings the telling `text` of an event that the log holds already, in whose place the store puts it. A job does
    /// not bring one here ([`Stores::commit`]), so both stores take it.
    fn takes_the_place(&self, text: &str) {
        let mut stores = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stores.commit();
        let Stores {
            written, committed, ..
        } = &mut *stores;
        for store in [written, committed] {
            store
                .append(vec![text.to_owned()])
                .expect("the store takes it");
        }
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

/// A reader of the log, which reads no events of a scope while the log is `unread`.
struct Halting {
    reader: Box<dyn Reader>,
    unread: Arc<AtomicBool>,
}

impl Reader for Halting {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        if self.unread.load(Ordering::SeqCst) {
            let error = StoreError::new("the log of the test does not read");
            return Err(ReadError::Store(error));
        }
        self.reader.read(scope, after, limit)
    }

    fn get(&self, id: uuid::Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: uuid::Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

impl Log for MemoryLog {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        let stores = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Box::new(Halting {
            reader: Box::new(stores.committed.reader()),
            unread: Arc::clone(&stores.unread),
        }))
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

/// What the intake took, by Hive's id of each session, each with the thread that gave it: a stream
/// that two readers read is given twice, each time by a thread of its own.
#[derive(Default)]
struct Taken(Mutex<BTreeMap<SessionId, Vec<(ThreadId, Observed)>>>);

impl Intake for Taken {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .push((std::thread::current().id(), observed));
        Ok(())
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
            .flat_map(|(_, observed)| observed.events.iter())
            .map(|event| (event.run, event.agent))
            .collect()
    }

    /// The decisions of permissions that the intake took of `session`: the id of each, its call and what it said.
    fn decided(&self, session: SessionId) -> Vec<(EventId, String, PermissionVerdict)> {
        let taken = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let observed = taken.get(&session).into_iter().flatten();
        let events = observed.flat_map(|(_, observed)| observed.events.iter());
        let decided = events.filter_map(|event| match &event.data {
            Data::PermissionDecided(decided) => {
                let call = decided.harness_id.as_ref()?.reported().into_owned();
                Some((event.id, call, decided.verdict))
            }
            _ => None,
        });
        decided.collect()
    }

    /// The turn of each request of a permission that the intake took of `session`.
    fn asked_in(&self, session: SessionId) -> Vec<Option<TurnId>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .into_iter()
            .flatten()
            .flat_map(|(_, observed)| observed.events.iter())
            .filter(|event| matches!(event.data, Data::PermissionRequested(_)))
            .map(|event| event.turn)
            .collect()
    }

    /// The account and the time of each limit that the intake took of `session`.
    fn limited(&self, session: SessionId) -> Vec<(AccountRef, Timestamp)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .into_iter()
            .flatten()
            .flat_map(|(_, observed)| observed.events.iter())
            .filter_map(|event| match &event.data {
                Data::AccountLimitObserved(limit) => Some((limit.account.clone(), event.at)),
                _ => None,
            })
            .collect()
    }

    /// The most observations of `session` that one reader gave: as many as its stream holds lines
    /// once one reader gave it whole, whatever another gave.
    fn by_one(&self, session: SessionId) -> usize {
        let mut readers = HashMap::<ThreadId, usize>::new();
        for (reader, _) in self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .into_iter()
            .flatten()
        {
            *readers.entry(*reader).or_default() += 1;
        }
        readers.into_values().max().unwrap_or_default()
    }

    /// The calls of the requests for a permission that the intake took of `session`.
    fn requested(&self, session: SessionId) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .into_iter()
            .flatten()
            .flat_map(|(_, observed)| observed.events.iter())
            .filter_map(|event| match &event.data {
                Data::PermissionRequested(requested) => requested.harness_id.as_ref(),
                _ => None,
            })
            .map(|call| call.reported().into_owned())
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

/// Hive knows nothing of any session, but the account of each where one is given.
struct Unknown(Option<AccountRef>);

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

    fn account(&self, _: SessionId) -> Option<AccountRef> {
        self.0.clone()
    }
}

/// The context of the tests: a clock, which stands unless a test gives another, entropy of a seed that
/// each observation has of its own, as each draw of a daemon is new, and nothing known but the
/// account of each session, where one is given.
struct Standing(Option<AccountRef>, Arc<dyn Clock>);

impl Observing for Standing {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        static SEEDS: AtomicU64 = AtomicU64::new(1);
        let entropy = SeededEntropy::new(SEEDS.fetch_add(1, Ordering::SeqCst));
        observe(&Cx::new(
            NodeId::new(at(), [7; RANDOM_BYTES]),
            &*self.1,
            &entropy,
            &Unknown(self.0.clone()),
        ));
    }
}

/// A daemon that knows nothing of any session but the calls `call-1` and `call-2` of `Bash`, which it holds open
/// in each once it is told so. They are of the session's own agent, as the part in the home kept that one.
#[derive(Clone, Default)]
struct HeldLater(Arc<AtomicBool>, PathBuf);

impl KnownSessions for HeldLater {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }

    fn standing(&self, session: SessionId) -> Stands {
        if !self.0.load(Ordering::SeqCst) {
            return Stands::default();
        }
        let id = |text| ExternalId::from_reported(text).expect("an id");
        let folders = kept_folders(&self.1);
        let folder = folders.get(&session).expect("a session of the home");
        let kept = std::fs::read(folder.join(KEPT)).expect("the record of the session");
        let kept: hive::daemon::launched::part::Kept =
            serde_json::from_slice(&kept).expect("the record reads");
        let turn = TurnId::new(at(), [2; RANDOM_BYTES]);
        let calls = ["call-1", "call-2"]
            .map(|call| OpenCall::new(Some(id(call)), id("Bash"), kept.agent, turn));
        Stands::new(calls.into(), vec![])
    }
}

impl Observing for HeldLater {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        observe(&Cx::new(
            NodeId::new(at(), [7; RANDOM_BYTES]),
            &SimulatedClock::new(at()),
            &SeededEntropy::new(SEED.fetch_add(1, Ordering::SeqCst)),
            self,
        ));
    }
}

/// [`HeldLater`] with a log that names the call `call-1` as `call-of-a-secret`, in the lines that it reads
/// and in what the log of the daemon says.
#[derive(Clone, Default)]
struct Masks {
    held: HeldLater,
    read: Arc<AtomicU64>,
}

impl Observing for Masks {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        self.held.with(observe);
    }

    fn read(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<Observed> {
        self.read.fetch_add(1, Ordering::SeqCst);
        let line = self.masked(std::str::from_utf8(line).expect("a line is text"));
        let mut observed = None;
        self.with(&mut |cx| observed = Some(observe(cx, line.as_bytes())));
        observed
    }

    fn masked(&self, text: &str) -> String {
        text.replace("call-1", "call-of-a-secret")
    }
}

/// The placement of the tests, which says that this agent started that of each launch.
struct Placements(Option<AgentId>);

/// The definitions that stand for a run of the tests: a router that Hive ships.
struct Shipped;

impl Runs for Shipped {
    fn defined(&self, _: ProjectId) -> io::Result<run::Defined> {
        let version = format!("sha256:{}", "ab".repeat(32));
        Ok(run::Defined {
            definitions: vec![run::Definition::Router {
                origin: run::DefinitionOrigin::Shipped {},
                version: DefinitionVersion::new(
                    ExternalId::from_reported(&version).expect("a version"),
                ),
            }],
        })
    }
}

/// The account under which the tests place their sessions.
fn placed_account() -> AccountRef {
    AccountRef::Fingerprint {
        fingerprint: AccountFingerprint::try_from(String::from("3f9a0c12b7e4d561"))
            .expect("a fingerprint"),
    }
}

/// Where every session of the tests runs.
fn placed_here() -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: harness(),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
        model: None,
        effort: None,
        account: Some(placed_account()),
    })
    .expect("a placement")
}

impl Placing for Placements {
    fn place(&self, _: &ToPlace, _: &mut dyn Deciding) -> io::Result<Placed> {
        Ok(Placed {
            events: Vec::new(),
            left: Left::Unheld,
            parent: self.0,
            step: None,
            placement: placed_here(),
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
    fn keep(&self, _: &mut dyn Blobs, text: &str) -> io::Result<BodyRef> {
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
        placement: Some(Arc::new(Placements(None))),
        workspace: Some(Arc::clone(&folders) as Arc<dyn Workspaces>),
        profile: Some(folders),
        logins: Some(Arc::new(OwnLogin)),
        definitions: Some(Arc::new(NoRole)),
        runs: Some(Arc::new(Shipped)),
        program: Some(hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"))),
        managed: Vec::new(),
        bodies: Some(Arc::new(Texts::default())),
        sanitizer: Some(HomeSanitizer::of(home, Arc::new(SystemClock))),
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
pub(crate) fn turns(prompts: usize) -> Vec<Step> {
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
            version: Installed::at(kit.to_owned()).version(),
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
/// daemon that starts again does from the system. A daemon that runs as a process of its own begins
/// at [`SEED_APART`], since each process begins to count anew.
static SEED: AtomicU64 = AtomicU64::new(11);

/// The first seed of [`stalled_daemon`], past every seed of the process that starts it: with one of
/// those it would draw the ids of the events that are in the log of the test already, and the store
/// holds two events of one id as one.
const SEED_APART: u64 = 1_000_000;

/// The part over `seams`, whose keepers are the helper of this executable with the fake harness
/// installed in `kit`, and whose intake is `taken`.
fn part(seams: LaunchSeams, kit: &Path, taken: &Arc<Taken>) -> Launched {
    part_asking(seams, kit, taken, AGAIN_MOST)
}

/// The part of [`part`], whose followers ask again a keeper that closes their asks unanswered for
/// `again_most` milliseconds.
fn part_asking(seams: LaunchSeams, kit: &Path, taken: &Arc<Taken>, again_most: u64) -> Launched {
    part_kept_by(seams, taken, helper(kit, again_most))
}

/// The keeper that is the helper of this executable, with the fake harness installed in `kit`.
fn helper(kit: &Path, again_most: u64) -> Keeper {
    Keeper {
        program: std::env::current_exe().expect("the path of the test executable"),
        words: vec![
            HELPER.into(),
            "--exact".into(),
            "--ignored".into(),
            ONE_THREAD.into(),
        ],
        vars: vec![
            (ROLE.into(), "keep".into()),
            (hive_testkit::fake::args::HOME.into(), kit.into()),
            (hive_testkit::fake::args::DIALECT.into(), HARNESS.into()),
        ],
        again_most,
        act_most: ACT_MOST,
    }
}

/// The part over `seams`, whose keepers are `keeper`, and whose intake is `taken`.
fn part_kept_by(seams: LaunchSeams, taken: &Arc<Taken>, keeper: Keeper) -> Launched {
    part_with(seams, Arc::clone(taken) as Arc<dyn Intake>, keeper)
}

/// The part over `seams`, whose keepers are `keeper`, and whose intake is `intake`.
fn part_with(seams: LaunchSeams, intake: Arc<dyn Intake>, keeper: Keeper) -> Launched {
    part_able(
        seams,
        intake,
        keeper,
        &[
            Capability::FollowUp,
            Capability::Interrupt,
            Capability::AnswerPermission,
        ],
    )
}

/// The part of [`part_with`], whose declaration names these capabilities besides its own.
fn part_able(
    seams: LaunchSeams,
    intake: Arc<dyn Intake>,
    keeper: Keeper,
    able: &[Capability],
) -> Launched {
    part_knowing(None, seams, intake, keeper, able)
}

/// The part of [`part_able`], in a daemon that knows this account of every session.
fn part_knowing(
    account: Option<AccountRef>,
    seams: LaunchSeams,
    intake: Arc<dyn Intake>,
    keeper: Keeper,
    able: &[Capability],
) -> Launched {
    let standing = Arc::new(SimulatedClock::new(at()));
    part_observing(Standing(account, standing), seams, intake, keeper, able)
}

/// The part of [`part_able`], whose streams are observed in this context.
fn part_observing(
    observing: impl Observing + 'static,
    seams: LaunchSeams,
    intake: Arc<dyn Intake>,
    keeper: Keeper,
    able: &[Capability],
) -> Launched {
    let mut declared = declaration();
    for capability in able {
        declared
            .capabilities
            .insert(*capability, BTreeSet::from([AdapterLevel::Exec]));
    }
    declared
        .writers
        .unkeyed
        .insert(KindName::of::<Limit>(), Source::LaunchStream);
    Launched::new(Given {
        keeper,
        declaration: declared,
        observing: Arc::new(observing),
        intake,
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
            vec![
                HELPER.into(),
                "--exact".into(),
                "--ignored".into(),
                ONE_THREAD.into(),
            ],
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
    /// The grace of the stop of the daemon.
    grace: Duration,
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
            grace: WAIT,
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
    /// `Debug`, which shows no part of its token or of its proof key, the last lines that the harness of
    /// the test wrote on its standard error, and of any other file its name alone, as the reach that a keeper killed in its write leaves under another name, since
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
                } else if name == ERRORS {
                    let said = std::fs::read(file.path()).unwrap_or_default();
                    let said = String::from_utf8_lossy(&said);
                    let mut last: Vec<&str> = said.lines().rev().take(5).collect();
                    last.reverse();
                    text.push_str(&format!("\n  {name}, its last lines: {last:#?}"));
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
            grace: self.grace,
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
        let decided = memory.run(|writing| recording.record(writing));
        match decided.expect("the record is written") {
            Decided::Recorded { .. } => Ok(named),
            Decided::Refused(answer) => Err(answer),
        }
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
    let person = Actor::Person {
        person: PersonId::new(at(), [5; RANDOM_BYTES]),
    };
    asked_by(commands, &person, route, session, body)
}

/// The command of `route` that `commands` give for a request of `actor`, not yet recorded.
fn asked_by(
    commands: &Commands,
    actor: &Actor,
    route: &str,
    session: Option<SessionId>,
    body: &serde_json::Value,
) -> Result<Recording, Answer> {
    let body = body.to_string();
    commands.asked(Asked {
        route,
        session,
        body: body.as_bytes(),
        actor: Some(actor),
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
            first_taken.count(*session) > 0 && !prompts_taken(folder).is_empty()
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
    // is kept and which the part did not do before a kill is done after the restart: the tests of
    // the kept commands below hold it.)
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
    let steps: [(&str, Give); 9] = [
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
        ("definitions of a run (B11", |seams, every| {
            seams.runs.clone_from(&every.runs);
        }),
        ("found no program of Claude Code", |seams, every| {
            seams.program.clone_from(&every.program);
        }),
        ("store of bodies (B08", |seams, every| {
            seams.bodies.clone_from(&every.bodies)
        }),
        ("sanitizer (B30", |seams, every| {
            seams.sanitizer.clone_from(&every.sanitizer);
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

/// The command that begins a conversation anew is refused as a prompt, and the person reads why. Nothing of
/// it is written or sent, and a prompt that only begins like it reaches the session.
#[test]
fn a_prompt_that_would_begin_the_conversation_anew_is_refused_and_reaches_nobody() {
    let home = Home::new("launched-part-anew").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    let asks = |text: &str| {
        let body = serde_json::json!({ "text": text });
        daemon.ask(&launched, "sessions.prompt", Some(session), &body)
    };
    let anew = "/reset and count again.";
    let refused = asks(anew).expect_err("the command is refused");
    let words = String::from_utf8_lossy(&refused.body).into_owned();
    assert_eq!(refused.status, 422, "{words}");
    let why = "Hive does not follow a session through /clear yet. Start a new session instead.";
    assert!(words.contains(why), "{words}");
    let written = recorded(&daemon, "session.prompted");
    assert_eq!(written, 0, "a refused prompt wrote an event");
    let prompt = "/clearing of the orchard: count it.";
    asks(prompt).unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt reaches its session", || {
        replayed(&folder, prompt)
    });
    assert!(!replayed(&folder, anew), "the refused one was sent");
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
    one_session_in(home.folder(), kit, steps)
}

/// The same with the home in the folder `home`.
fn one_session_in(
    home: &Path,
    kit: &Path,
    steps: Vec<Step>,
) -> (Daemon, Launched, SessionId, PathBuf) {
    one_session_of(Daemon::new(home).with_kit(kit, steps), home, kit)
}

/// The same with what the test holds of the daemon.
fn one_session_of(
    daemon: Daemon,
    home: &Path,
    kit: &Path,
) -> (Daemon, Launched, SessionId, PathBuf) {
    one_session_kept_by(daemon, home, helper(kit, AGAIN_MOST))
}

/// The same with the keeper `keeper`.
fn one_session_kept_by(
    daemon: Daemon,
    home: &Path,
    keeper: Keeper,
) -> (Daemon, Launched, SessionId, PathBuf) {
    let taken = Arc::new(Taken::default());
    let mut launched = part_kept_by(every_seam(home), &taken, keeper);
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
    let folder = kept_folders(home)
        .remove(&session)
        .expect("the launched session is kept for the next start");
    daemon.within("the session takes its brief", || {
        !taken.trees(session).is_empty() && !prompts_taken(&folder).is_empty()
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
    // The person reads the conversation once the session has ended.
    let conversations = Conversations::default().of(home.folder());
    let conversations = conversations.expect("the sessions list");
    let profile = home.folder().join("profile");
    let named = folder.file_name().and_then(std::ffi::OsStr::to_str);
    let followed: Vec<_> = (conversations.get(&transcripts(&profile)))
        .into_iter()
        .flatten()
        .map(|one| Some(one.as_str()))
        .collect();
    assert_eq!(
        (conversations.len(), followed),
        (1, vec![named]),
        "nobody knows where the conversation of the session lies: look at launch in crates/hive/src/daemon/launched/part.rs"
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
    let keeper = waiting();
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: keeper.0.id(),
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
        daemon.diagnosed().matches("and asked again in").count() >= 2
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
    // The keeper goes: its process ends and its port closes.
    drop(keeper);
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
    // The part holds the session from its record on, which is before the launch asks for its
    // definition, so the look is waited for by itself.
    daemon.within("the launch asks for its definition", || {
        !peeking
            .found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    });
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
        !taken.trees(session).is_empty() && !prompts_taken(&folder).is_empty()
    });
    let launch = of_kind(&daemon, "session.launched").remove(0);
    let placed = BTreeSet::from([(launch.run, launch.agent)]);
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
    daemon.within("the part says why it forgets the session", || {
        daemon.diagnosed().contains("cut before its keeper started")
    });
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
    // The part says why before it removes what the launch kept.
    daemon.within(
        "a launch that failed is not kept for the next start: look at unkeep in crates/hive/src/daemon/launched/part.rs",
        || launched.held().is_empty() && kept_folders(home.folder()).is_empty(),
    );
    daemon.within("the launch is recorded as one that never began", || {
        ends(&daemon) == ["lost"] && left_launching(home.folder()) == 0
    });
    assert_eq!(
        run_ends(&daemon),
        [RunOutcome::NotStarted],
        "the run of a launch that failed stands for ever: look at not_begun in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The person's definitions, which tell the test that a launch asks for them, and answer once the test says so.
struct Waited {
    asked: mpsc::Sender<()>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Definitions for Waited {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        let _ = self.asked.send(());
        let goes = self.goes.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = goes.recv_timeout(WAIT);
        Ok(Definition::default())
    }
}

/// The variable that makes [`waiting_keeper`] play a keeper that starts nothing yet.
const WAITING_ROLE: &str = "HIVE_LAUNCHED_WAITING";

/// The files by which it says which process it is, and by which the test ends it.
const IS: &str = "is.txt";
const GOES: &str = "goes.txt";

/// The spec that the daemon hands to the keeper that this program plays, behind the name of its start.
fn handed() -> serde_json::Value {
    let mut text = Vec::new();
    io::Read::read_to_end(&mut io::stdin().lock(), &mut text).expect("what the daemon hands");
    let values = serde_json::Deserializer::from_slice(&text).into_iter::<serde_json::Value>();
    let spec = values.last().expect("the spec of the session");
    spec.expect("a spec that reads")
}

/// A program of the test below, which plays a keeper that was handed what it starts and did not start it yet: it
/// writes the id of its process in the session's folder, waits for the word of the test and ends without a word of
/// its own. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn waiting_keeper() {
    if std::env::var_os(WAITING_ROLE).is_none() {
        return;
    }
    let spec = handed();
    let folder = PathBuf::from(spec["folder"].as_str().expect("the session's folder"));
    std::fs::write(folder.join(IS), std::process::id().to_string()).expect("its id");
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while !folder.join(GOES).exists() && !deadline.passed() {
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    std::process::exit(1);
}

/// While a launch is under way the part says how far it is: that no program of the session ran before a keeper was
/// handed what it starts, and then which keeper that is. A launch that failed has no program again until the log
/// holds that it did not begin, and is under way no more then.
#[test]
fn a_launch_under_way_says_whether_a_keeper_starts_it_and_which() {
    let home = Home::new("launched-part-beginning").expect("a folder");
    let kit = installed(home.folder());
    let mut daemon = Daemon::new(home.folder());
    let refusing = TakesNoEvent::before(&daemon.memory);
    daemon.writer = Arc::clone(&refusing) as Arc<dyn Write>;
    let clock = after_the_start(0);
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let (asked, asks) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let mut seams = every_seam(home.folder());
    let goes = Mutex::new(goes);
    seams.definitions = Some(Arc::new(Waited { asked, goes }));
    let mut keeper = helper(&kit, AGAIN_MOST);
    keeper.words[0] = "part::waiting_keeper".into();
    keeper.vars.push((WAITING_ROLE.into(), "yes".into()));
    let mut launched = part_kept_by(seams, &Arc::new(Taken::default()), keeper);
    daemon.start(&mut launched);
    assert!(launched.beginning().is_empty(), "nothing was launched");
    let body = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    let is = |begins| BTreeMap::from([(session, begins)]);
    assert_eq!(launched.beginning(), is(Begins::NotYet), "as it is taken");
    asks.recv_timeout(WAIT).expect("the launch begins");
    assert_eq!(launched.beginning(), is(Begins::NotYet), "without a keeper");
    go.send(()).expect("it goes on");
    let folder = || kept_folders(home.folder()).remove(&session);
    let mut id = None::<u32>;
    daemon.within("the keeper says which process it is", || {
        let said = folder().and_then(|folder| std::fs::read_to_string(folder.join(IS)).ok());
        id = said.and_then(|said| said.parse().ok());
        id.is_some()
    });
    let id = id.expect("its id");
    let start = start_of(id).expect("the system names it");
    assert_eq!(launched.beginning(), is(Begins::Under { id, start }));
    refusing.refuses.store(true, Ordering::SeqCst);
    std::fs::write(folder().expect("kept").join(GOES), "").expect("the word of the test");
    daemon.within("the log refuses the end", || {
        daemon.diagnosed().contains("is not recorded yet")
    });
    assert_eq!(
        launched.beginning(),
        is(Begins::NotYet),
        "its keeper is gone, and the log holds no end of it"
    );
    refusing.refuses.store(false, Ordering::SeqCst);
    daemon.within("the launch is recorded as one that never began", || {
        clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
        ends(&daemon) == ["lost"] && launched.beginning().is_empty()
    });
}

/// Of two launches that are under way at once, each stands under its own keeper. Neither keeper starts before the part
/// holds both sessions, so that one written down for the wrong session shows whichever of them comes first.
#[test]
fn two_launches_under_way_stand_each_under_its_own_keeper() {
    let home = Home::new("launched-part-two").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let (asked, asks) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let mut seams = every_seam(home.folder());
    let goes = Mutex::new(goes);
    seams.definitions = Some(Arc::new(Waited { asked, goes }));
    let mut keeper = helper(&kit, AGAIN_MOST);
    keeper.words[0] = "part::waiting_keeper".into();
    keeper.vars.push((WAITING_ROLE.into(), "yes".into()));
    let mut launched = part_kept_by(seams, &Arc::new(Taken::default()), keeper);
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let both = [(); 2].map(|()| {
        daemon
            .ask(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
            .expect("a launch names its session")
    });
    for _ in both {
        asks.recv_timeout(WAIT).expect("each launch begins");
    }
    assert_eq!(launched.held().len(), 2, "the part holds both");
    for _ in both {
        go.send(()).expect("it goes on");
    }
    let mut ids = BTreeMap::<SessionId, u32>::new();
    daemon.within("each keeper says which process it is", || {
        for (session, folder) in kept_folders(home.folder()) {
            let said = std::fs::read_to_string(folder.join(IS)).ok();
            ids.extend(said.and_then(|said| Some((session, said.parse().ok()?))));
        }
        ids.len() == 2
    });
    let is = both.map(|session| {
        let id = ids[&session];
        let start = start_of(id).expect("the system names it");
        (session, Begins::Under { id, start })
    });
    assert_eq!(launched.beginning(), BTreeMap::from(is));
    for folder in kept_folders(home.folder()).into_values() {
        std::fs::write(folder.join(GOES), "").expect("the word of the test");
    }
    daemon.within("both launches are over", || launched.beginning().is_empty());
}

/// A launch that began is under way until its keeper recorded the harness, and no longer.
#[test]
fn a_launch_is_under_way_until_its_harness_is_recorded() {
    let home = Home::new("launched-part-begun").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    daemon.within("the launch is over", || launched.beginning().is_empty());
    let folder = kept_folders(home.folder()).remove(&session).expect("kept");
    assert!(folder.join(TREE).exists(), "nothing names its harness");
}

/// A launch whose keeper recorded the harness and then answers nothing, until the daemon gives it up at a step of the
/// test: the part, the session, the record, and the file with whose sight that step comes.
fn launch_of_a_misheard_keeper(
    home: &Home,
    daemon: &Daemon,
    kit: &Path,
) -> (Launched, SessionId, Record, PathBuf) {
    let goes = home.folder().join("goes");
    let mut keeper = helper(kit, AGAIN_MOST);
    keeper.words[0] = MISHEARD_HELPER.into();
    keeper.vars.push((MISHEARD.into(), goes.clone().into()));
    let mut launched = part_kept_by(
        every_seam(home.folder()),
        &Arc::new(Taken::default()),
        keeper,
    );
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    let mut record = None::<Record>;
    daemon.within("its keeper records the harness", || {
        let folder = kept_folders(home.folder()).remove(&session);
        let bytes = folder.and_then(|folder| std::fs::read(folder.join(TREE)).ok());
        record = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        record.is_some()
    });
    let begins = launched.beginning().remove(&session);
    assert!(matches!(begins, Some(Begins::Under { .. })), "{begins:?}");
    (launched, session, record.expect("the record"), goes)
}

/// The keeper of a launch does not answer once it started the harness, and the daemon ends it. The harness is ended
/// with it, and the launch is then recorded as one that did not begin, and its run with it: nobody is told of an end
/// while something of the session runs.
#[test]
fn a_launch_whose_keeper_does_not_answer_ends_with_nothing_that_runs() {
    let home = Home::new("launched-part-misheard").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let (launched, session, record, goes) = launch_of_a_misheard_keeper(&home, &daemon, &kit);
    let runs = || hive_testkit::fake::orphan::runs(record.harness).expect("the system tells it");
    assert!(runs(), "the harness is not there");
    std::fs::write(&goes, "").expect("the word of the test");
    daemon.within("the launch is recorded as one that did not begin", || {
        let is_told = !ends(&daemon).is_empty();
        assert!(!is_told || !runs(), "an end is told while the harness runs");
        is_told && launched.beginning().is_empty()
    });
    assert_eq!(ends(&daemon), ["lost"]);
    daemon.within("its run ends", || !run_ends(&daemon).is_empty());
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
    assert_eq!(launched.held(), [], "the session {session} is held");
    let words = format!(
        "the keeper was ended; the harness that its record names, the process {}, runs no more",
        record.harness
    );
    daemon.within("the log says it", || daemon.diagnosed().contains(&words));
}

/// The daemon is killed after it ended such a keeper and before the log took the end of the launch. The next start
/// records it, though the stream that the keeper made is there.
#[test]
fn a_launch_that_failed_and_was_not_recorded_so_is_recorded_by_the_next_start() {
    let home = Home::new("launched-part-misheard-cut").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let refusing = TakesNoEvent::before(&daemon.memory);
    daemon.writer = Arc::clone(&refusing) as Arc<dyn Write>;
    let (launched, session, _, goes) = launch_of_a_misheard_keeper(&home, &daemon, &kit);
    refusing.refuses.store(true, Ordering::SeqCst);
    std::fs::write(&goes, "").expect("the word of the test");
    daemon.within("the log refuses the end", || {
        daemon.diagnosed().contains("is not recorded yet")
    });
    assert_eq!(
        launched.beginning(),
        BTreeMap::from([(session, Begins::NotYet)]),
        "nothing of it runs, and the log holds no end of it"
    );
    drop(launched);
    refusing.refuses.store(false, Ordering::SeqCst);
    assert_eq!(ends(&daemon), Vec::<String>::new());
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within(
        "the next start records it: look at not_begun_in in crates/hive/src/daemon/launched/part.rs",
        || ends(&daemon) == ["lost"],
    );
    daemon.within("its run ends", || !run_ends(&daemon).is_empty());
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
}

/// A profile on which nothing may start any more once the launch is recorded.
struct Changed(Folders);

impl Profiles for Changed {
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf> {
        self.0.profile(placement)
    }

    fn still(&self, launch: &Launch) -> io::Result<()> {
        assert_eq!(launch.profile, self.0.0.join("profile"));
        assert_eq!(launch.workspace, self.0.0.join("workspace"));
        Err(NotLaunched::because("the profile changed").into())
    }
}

/// The profile is asked once more right before the start, and what changed since the launch was taken keeps the
/// session from starting: no harness runs, nothing is kept, and the log says that it did not begin.
#[test]
fn a_launch_whose_profile_changed_since_does_not_begin() {
    let home = Home::new("launched-part-changed").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(0));
    let mut seams = every_seam(home.folder());
    seams.profile = Some(Arc::new(Changed(Folders(home.folder().to_owned()))));
    let taken = Arc::new(Taken::default());
    let mut launched = part(seams, &kit, &taken);
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    (daemon.ask(&launched, "sessions.launch", None, &body))
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within("the launch is recorded as one that never began", || {
        ends(&daemon) == ["lost"] && left_launching(home.folder()) == 0
    });
    let says = "look at launch in crates/hive/src/daemon/launched/part.rs";
    daemon.within(&format!("the log says why: {says}"), || {
        daemon.diagnosed().contains("failed: the profile changed")
    });
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted], "{says}");
    assert!(launched.held().is_empty(), "{says}");
    assert!(kept_folders(home.folder()).is_empty(), "{says}");
}

/// The events of the kind `kind` that the store of `daemon` holds, in their order.
fn of_kind(daemon: &Daemon, kind: &str) -> Vec<Event> {
    let stores = daemon.memory.0.lock().expect("the store");
    events(&stores.written.reader())
        .iter()
        .map(|text| match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => *event,
            _ => panic!("an event of the store does not read"),
        })
        .filter(|event| event.data.name() == kind)
        .collect()
}

/// A writer that counts the events of each append.
struct Counting(MemoryStore, Vec<usize>);

impl Writer for Counting {
    fn store(&self) -> StoreId {
        Writer::store(&self.0)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.1.push(batch.len());
        self.0.append(batch)
    }

    fn claim(&mut self, of: ProjectId, name: &RunName, run: RunId) -> Result<Claim, StoreError> {
        self.0.claim(of, name, run)
    }
}

/// A launch writes the start of a run of its own, its definitions, the start of its agent and its record in
/// one append, all in one tree, so that no daemon that stops between them leaves a session without its run.
#[test]
fn a_launch_opens_its_run_and_its_agent_in_one_append_with_its_record() {
    let home = Home::new("launched-part-opens").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut launched = part(
        every_seam(home.folder()),
        home.folder(),
        &Arc::new(Taken::default()),
    );
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let launch = recording(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    let harness_id = launch.harness_id().expect("an id").clone();
    drop(launched);
    let store = StoreId::new(hive_core::clock::Draw::given(at(), [12; RANDOM_BYTES]));
    let mut counting = Counting(MemoryStore::new(store), Vec::new());
    let reader = counting.0.reader();
    let decided =
        decided(&mut counting, reader, |deciding| launch.record(deciding)).expect("a record");
    assert_eq!(
        counting.1,
        [4],
        "the starts and the record are not one append: look at record in crates/hive/src/daemon/launched/commands.rs"
    );
    let texts = events(&counting.0.reader());
    let read: Vec<Event> = texts
        .iter()
        .map(|text| match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => *event,
            _ => panic!("an event of the launch does not read"),
        })
        .collect();
    let [run_start, defined, agent_start, record] = read.as_slice() else {
        panic!("a launch writes {} events", read.len());
    };
    let Data::RunStarted(run) = &run_start.data else {
        panic!("the run starts first");
    };
    let person = PersonId::new(at(), [5; RANDOM_BYTES]);
    assert_eq!(run_start.actor, Some(Actor::Person { person }));
    assert_eq!((run.owner, run.trigger), (person, Trigger::Person));
    assert_eq!(run.project, ProjectId::new(at(), [6; RANDOM_BYTES]));
    assert_eq!(run.shape, Some(Shape::OneAgent {}));
    assert_eq!(
        run.name.as_str(),
        format!("session-{}", &harness_id.as_str()[..8])
    );
    let Data::RunDefined(definitions) = &defined.data else {
        panic!("the definitions of the run come right after its start");
    };
    assert_eq!(definitions.definitions.len(), 1);
    let Data::AgentStarted(agent) = &agent_start.data else {
        panic!("the agent starts before its session is launched");
    };
    assert_eq!(agent.name.as_str(), "coordinator");
    assert!(agent.parent.is_none() && agent.worker.is_none() && agent.brief.is_some());
    assert!(matches!(record.data, Data::SessionLaunched(_)));
    assert!(
        matches!(decided, Decided::Recorded { event, .. } if event == record.id),
        "the command is answered with another event than its record"
    );
    assert!(record.run.is_some() && record.agent.is_some());
    for start in [run_start, defined, agent_start] {
        assert_eq!(start.run, record.run, "a start of another run");
        assert_eq!((start.at, start.node), (record.at, record.node));
    }
    assert_eq!(agent_start.agent, record.agent);
}

/// What the daemon knows of the sessions for the hooks, over what the part holds.
struct Holds(hive::daemon::launched::part::Versions);

impl KnownSessions for Holds {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        self.0.tree(HARNESS, harness_id.as_str())
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The tree of what the store of `daemon` holds.
fn tree_of(stores: &Stores) -> hive_store::projections::tree::Tree {
    let mut tree = hive_store::projections::tree::Tree::default();
    catch_up(&mut tree, &stores.written.reader(), None).expect("the store reads");
    tree
}

/// Takes the hook `point` of the session `harness_id` as the daemon does: the adapter observes it over what
/// `part` holds, and the ingest takes what it gives.
fn hook(daemon: &Daemon, part: &Launched, harness_id: &ExternalId, point: &str, more: &str) {
    hook_after(daemon, part.versions(), 0, harness_id, point, more);
}

/// [`hook`] over what `versions` hold, `millis` milliseconds after the time of the tests.
fn hook_after(
    daemon: &Daemon,
    versions: hive::daemon::launched::part::Versions,
    millis: u64,
    harness_id: &ExternalId,
    point: &str,
    more: &str,
) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"{}","prompt_id":"p1","cwd":"/work/orchard"{more}}}"#,
        harness_id.as_str()
    );
    let node = NodeId::new(at(), [7; RANDOM_BYTES]);
    let clock = SimulatedClock::new(at());
    clock.advance(hive_core::time::Duration::from_millis(millis).expect("a duration"));
    let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::SeqCst));
    let known = Holds(versions);
    let observed = ClaudeCode::observing()
        .observe(
            Input::new(&Source::Hook, input.as_bytes()),
            &Cx::new(node, &clock, &entropy, &known),
        )
        .unwrap_or_else(|_| panic!("the hook {point} is not observed"));
    assert!(
        !observed.events.is_empty(),
        "the hook {point} gives nothing"
    );
    let ingest = Ingest::new(hive_store::ingest::Home {
        node,
        person: PersonId::new(at(), [5; RANDOM_BYTES]),
        unfiled: ProjectId::new(at(), [44; RANDOM_BYTES]),
    });
    let mut stores = daemon.memory.0.lock().expect("the store");
    stores.commit();
    let tree = tree_of(&stores);
    ingest
        .take(
            observed.events,
            &tree,
            &mut stores.written,
            &clock,
            &entropy,
        )
        .expect("the ingest takes the hook");
}

/// The hooks of a launched session stand under the run and the agent that its launch started, also those
/// that come after a restart of the daemon: no second run and no second agent stand beside them.
#[test]
fn the_first_hooks_of_a_launched_session_open_no_second_run_and_no_second_agent() {
    let home = Home::new("launched-part-first-hooks").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    for restarted in [false, true] {
        let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
        let mut first = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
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
        daemon.within("the launch began", || {
            kept_folders(home.folder()).contains_key(&session) && left_launching(home.folder()) == 0
        });
        let folder = kept_folders(home.folder())
            .remove(&session)
            .expect("a folder");
        let kept: hive::daemon::launched::part::Kept =
            serde_json::from_slice(&std::fs::read(folder.join(KEPT)).expect("the record"))
                .expect("JSON");
        let reach: serde_json::Value = serde_json::from_str(&kept.reach).expect("JSON");
        let harness_id =
            ExternalId::from_reported(reach["session"].as_str().expect("an id")).expect("an id");
        let holds = if restarted {
            drop(first);
            let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
            daemon.start(&mut again);
            again
        } else {
            first
        };
        hook(
            &daemon,
            &holds,
            &harness_id,
            "SessionStart",
            r#","source":"startup""#,
        );
        hook(
            &daemon,
            &holds,
            &harness_id,
            "UserPromptSubmit",
            r#","prompt":"Pick the apples.""#,
        );
        let launch = of_kind(&daemon, "session.launched").remove(0);
        let (run, agent) = (launch.run.expect("a run"), launch.agent.expect("an agent"));
        assert_eq!(of_kind(&daemon, "session.started").len(), 1);
        for kind in ["run.started", "run.defined", "agent.started"] {
            assert_eq!(
                of_kind(&daemon, kind).len(),
                1,
                "a second {kind} of one session, restarted {restarted}"
            );
        }
        let tree = tree_of(&daemon.memory.0.lock().expect("the store"));
        assert_eq!(tree.runs().len(), 1, "one run, restarted {restarted}");
        assert_eq!(
            tree.agents(run).len(),
            1,
            "one agent, restarted {restarted}"
        );
        assert_eq!(tree.run_and_agent(session), Some((run, agent)));
    }
}

/// The text of an event of Hive's own of the run `run`, `millis` milliseconds after the time of the tests.
fn of_a_run(run: RunId, millis: i64, actor: Option<Actor>, data: Data) -> String {
    let event = Event::new(EventFields {
        id: EventId::new(
            at(),
            [SEED_OF_EVENTS.fetch_add(1, Ordering::SeqCst); RANDOM_BYTES],
        ),
        at: Timestamp::from_unix_millis(at().unix_millis() + millis).expect("a time"),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        source: Source::Hive,
        run: Some(run),
        agent: None,
        session: None,
        turn: None,
        actor,
        data,
    });
    serde_json::to_string(&event.expect("an event of a run")).expect("JSON")
}

/// The bytes of the ids of [`of_a_run`], far from those that the tests name themselves.
static SEED_OF_EVENTS: AtomicU8 = AtomicU8::new(100);

/// The person of the tests.
fn person() -> PersonId {
    PersonId::new(at(), [5; RANDOM_BYTES])
}

/// The text of the start of the run `run` of the person in the project of the launches.
fn started_run(run: RunId, name: &str) -> String {
    let actor = Actor::Person { person: person() };
    of_a_run(run, 0, Some(actor), started(name).into())
}

/// The start of a run of this name in the project of the tests, by the person.
fn started(name: &str) -> run::Started {
    run::Started {
        project: ProjectId::new(at(), [6; RANDOM_BYTES]),
        name: name.parse().expect("a name"),
        trigger: Trigger::Person,
        parent: None,
        step: None,
        r#loop: None,
        shape: Some(Shape::OneAgent {}),
        ticket: None,
        owner: person(),
    }
}

/// The text of the end of the run `run` with this outcome, a second after the time of the tests.
fn ended_run(run: RunId, outcome: RunOutcome) -> String {
    let person = Actor::Person { person: person() };
    let actor = (outcome == RunOutcome::Stopped).then_some(person);
    of_a_run(run, 1_000, actor, run::Ended { outcome }.into())
}

/// A launch into a run whose end stands is refused and writes nothing, whatever the outcome. The end of a
/// run that Hive opened around a session started by hand is taken back once that session goes on, and a
/// launch into it is taken then. The placement is asked of that one alone, so nothing is held for the others.
#[test]
fn a_launch_into_a_run_that_ended_is_refused_until_the_run_goes_on() {
    let home = Home::new("launched-part-into-ended").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    let placement = Arc::new(Counted {
        gives: Placements(Some(parent)),
        asked: AtomicU8::new(0),
    });
    seams.placement = Some(Arc::clone(&placement) as Arc<dyn Placing>);
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let into = |run: RunId, project: ProjectId| {
        let mut body = launch_body("Pick the pears.");
        body["run"] = serde_json::json!(run);
        body["project"] = serde_json::json!(project);
        recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
    };
    let outcomes = [
        ("met", RunOutcome::Met),
        ("stopped", RunOutcome::Stopped),
        ("not-started", RunOutcome::NotStarted),
    ];
    let project = ProjectId::new(at(), [6; RANDOM_BYTES]);
    let mut ended = Vec::new();
    for (count, (name, outcome)) in (40..).zip(outcomes) {
        let run = RunId::new(at(), [count; RANDOM_BYTES]);
        let mut stores = daemon.memory.0.lock().expect("the store");
        (stores.written)
            .append(vec![started_run(run, name), ended_run(run, outcome)])
            .expect("the store takes it");
        drop(stores);
        ended.push((name, into(run, project)));
    }
    // The run around a session that the person started by hand, which the ingest files as it does any other.
    let by_hand = ExternalId::from_reported("by-hand").expect("an id");
    hook(
        &daemon,
        &launched,
        &by_hand,
        "SessionStart",
        r#","source":"startup""#,
    );
    let adopted = RunId::derived(SessionId::derived(&harness(), None, &by_hand));
    let unfiled = ProjectId::new(at(), [44; RANDOM_BYTES]);
    let (stopped, goes_on) = (into(adopted, unfiled), into(adopted, unfiled));
    let versions = launched.versions();
    // The part goes first, so that none of the launches begins.
    drop(launched);
    let record = |launch: Recording| {
        let before = daemon.memory.kinds().len();
        let decided = daemon.memory.run(|writing| launch.record(writing));
        let wrote = daemon.memory.kinds().len() - before;
        (decided.expect("a decision"), wrote)
    };
    let mut stores = daemon.memory.0.lock().expect("the store");
    (stores.written)
        .append(vec![ended_run(adopted, RunOutcome::Stopped)])
        .expect("the store takes it");
    drop(stores);
    ended.push(("around a session by hand", stopped));
    for (name, launch) in ended {
        let (Decided::Refused(answer), wrote) = record(launch) else {
            panic!("a launch into a run that ended is taken: {name}");
        };
        assert_eq!((answer.status, wrote), (422, 0), "{name}");
        assert!(
            String::from_utf8_lossy(&answer.body).contains("has ended"),
            "{name}"
        );
    }
    assert_eq!(placement.asked.load(Ordering::SeqCst), 0);
    hook_after(
        &daemon,
        versions,
        2_000,
        &by_hand,
        "UserPromptSubmit",
        r#","prompt":"Go on.""#,
    );
    let (decided, wrote) = record(goes_on);
    assert!(
        matches!(decided, Decided::Recorded { .. }),
        "a launch into a run that went on is refused: look at not_joined in crates/hive/src/daemon/launched/commands.rs"
    );
    assert_eq!(wrote, 2, "the start of the agent and the record");
    assert_eq!(placement.asked.load(Ordering::SeqCst), 1);
}

/// The run around a session that the person started by hand is open again where that conversation went on under a
/// new id of the harness: the run around the later session is absorbed into it. A launch joins it then, by the
/// name of either run, once it is told the sessions of the run, and none does once the later session's run
/// ended, whether or not the first run holds an end of its own.
#[test]
fn a_launch_joins_a_run_that_goes_on_in_a_run_absorbed_into_it() {
    for ended_before in [true, false] {
        joins_through_an_absorbed_run(ended_before);
    }
}

/// The sessions of `run` that the daemon tells a launch into it, over the views of what the log holds.
fn sessions_shown(daemon: &Daemon, run: RunId) -> BTreeSet<SessionId> {
    use hive_store::contract::Projection;
    fn rebuilt<P: Projection>(mut projection: P, reader: &dyn Reader) -> P {
        hive_store::contract::rebuild(&mut projection, reader).expect("the store in memory reads");
        projection
    }
    let world = World::default();
    let mut shown = None;
    daemon.memory.run(|writing| {
        writing.view(&mut |reader| {
            let prices = hive_testkit::runner::bench::prices(Timestamp::MIN);
            let zone = hive_store::projections::cost::day::Zone::named("UTC").expect("a zone");
            let views = Projected {
                tree: &rebuilt(Default::default(), reader),
                activity: &rebuilt(Default::default(), reader),
                decisions: &rebuilt(Default::default(), reader),
                cost: &rebuilt(
                    hive_store::projections::cost::Cost::new(prices, zone),
                    reader,
                ),
                time: &rebuilt(Default::default(), reader),
                limits: &rebuilt(Default::default(), reader),
                tasks: &rebuilt(Default::default(), reader),
                projects: &[],
                world: &world,
                made: &Unmade,
                here: None,
                at: at(),
                rows: None,
            };
            shown = Some(sessions_in(&views, run).expect("the views read"));
        });
    });
    BTreeSet::from_iter(shown.expect("the store is viewed"))
}

fn joins_through_an_absorbed_run(ended_before: bool) {
    let home = Home::new("launched-part-absorbed").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    seams.placement = Some(Arc::new(Placements(Some(parent))));
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let id = |text: &str| ExternalId::from_reported(text).expect("an id");
    let session = |text: &str| SessionId::derived(&harness(), None, &id(text));
    let sessions = ["by-hand", "went-on"].map(session);
    let [run, later] = sessions.map(RunId::derived);
    let into = |run: RunId| {
        let mut body = launch_body("Pick the pears.");
        body["run"] = serde_json::json!(run);
        body["project"] = serde_json::json!(ProjectId::new(at(), [44; RANDOM_BYTES]));
        let launch = recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        assert_eq!(launch.joins(), Some(run));
        launch.beside(sessions)
    };
    let (open, ended) = ([into(run), into(later)], [into(run), into(later)]);
    // A run that the log does not hold, beside the sessions of the two that it holds.
    let unheld = into(RunId::new(at(), [77; RANDOM_BYTES]));
    let versions = [(); 3].map(|()| launched.versions());
    // The part goes first, so that none of the launches begins.
    drop(launched);
    let [first, second, third] = versions;
    let source = |how: &str| format!(r#","source":"{how}""#);
    let of = "SessionStart";
    hook_after(&daemon, first, 0, &id("by-hand"), of, &source("startup"));
    let append = |text: String| {
        daemon
            .memory
            .run(|writing| writing.writer().append(vec![text]).map(|_| ()))
            .expect("the store takes it");
    };
    if ended_before {
        append(ended_run(run, RunOutcome::Stopped));
    }
    hook_after(
        &daemon,
        second,
        3_000,
        &id("went-on"),
        of,
        &source("resume"),
    );
    let start = of_kind(&daemon, "session.started").pop().expect("a start");
    append(resumed(&start, id("by-hand")));
    // The daemon tells a launch the sessions of the run by either name, and those of no other run.
    hook_after(&daemon, third, 4_000, &id("alone"), of, &source("startup"));
    let alone = session("alone");
    for (named, shown) in [
        (run, sessions.to_vec()),
        (later, sessions.to_vec()),
        (RunId::derived(alone), vec![alone]),
    ] {
        assert_eq!(
            sessions_shown(&daemon, named),
            BTreeSet::from_iter(shown),
            "look at sessions_in in crates/hive/src/daemon/launched/commands.rs"
        );
    }
    for launch in open {
        let decided = daemon.memory.run(|writing| launch.record(writing));
        assert!(
            matches!(decided, Ok(Decided::Recorded { .. })),
            "a launch into a run that went on is refused: look at not_joined in crates/hive/src/daemon/launched/commands.rs"
        );
    }
    let decided = daemon.memory.run(|writing| unheld.record(writing));
    assert!(
        matches!(decided, Ok(Decided::Refused(answer)) if answer.status == 422),
        "the start of another run is taken for that of the run that the body names"
    );
    let person = Actor::Person { person: person() };
    let outcome = RunOutcome::Stopped;
    append(of_a_run(
        later,
        9_000,
        Some(person),
        run::Ended { outcome }.into(),
    ));
    for launch in ended {
        let decided = daemon.memory.run(|writing| launch.record(writing));
        assert!(
            matches!(decided, Ok(Decided::Refused(answer)) if answer.status == 422),
            "a launch into a run that ended with the run absorbed into it is taken"
        );
    }
}

/// A launch into a run of which the log holds no start is refused, also where the run around a session that
/// stands in its tree has one, in the project of the launch: that start is not the start of the named run.
#[test]
fn a_launch_into_a_run_without_a_start_is_refused_whatever_runs_stand_around_it() {
    let home = Home::new("launched-part-no-start").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    seams.placement = Some(Arc::new(Placements(Some(parent))));
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let id = ExternalId::from_reported("by-hand").expect("an id");
    let session = SessionId::derived(&harness(), None, &id);
    let into = |run: RunId| {
        let mut body = launch_body("Pick the pears.");
        body["run"] = serde_json::json!(run);
        body["project"] = serde_json::json!(ProjectId::new(at(), [44; RANDOM_BYTES]));
        recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
            .beside([session])
    };
    let absent = into(RunId::new(at(), [77; RANDOM_BYTES]));
    let around = into(RunId::derived(session));
    let versions = launched.versions();
    // The part goes first, so that none of the launches begins.
    drop(launched);
    hook_after(
        &daemon,
        versions,
        0,
        &id,
        "SessionStart",
        r#","source":"startup""#,
    );
    let decided = daemon.memory.run(|writing| absent.record(writing));
    assert!(
        matches!(decided, Ok(Decided::Refused(answer)) if answer.status == 422),
        "the start of a run beside it was taken for that of the run: look at not_joined in crates/hive/src/daemon/launched/commands.rs"
    );
    let decided = daemon.memory.run(|writing| around.record(writing));
    assert!(
        matches!(decided, Ok(Decided::Recorded { .. })),
        "the run around the session has a start, and a launch into it is refused"
    );
}

/// The text of the report of the importer that the session of `start` resumed the conversation `earlier`.
fn resumed(start: &Event, earlier: ExternalId) -> String {
    use hive_core::event::ReportKey;
    use hive_core::event::session::{Derivation, DerivedHow, ReportOn, Reported};

    let source = Source::TranscriptImport;
    let key = ReportKey {
        about: start.id,
        kind: KindName::of::<Reported>(),
        source: source.clone(),
    };
    let on = ReportOn::Started {
        model: None,
        effort: None,
        account: None,
        derived_from: Some(vec![Derivation {
            how: DerivedHow::Resumed,
            session: earlier,
        }]),
    };
    let report = Event::new(EventFields {
        id: EventId::reported(&key),
        source,
        data: Reported {
            about: start.id,
            on,
        }
        .into(),
        actor: None,
        ..(**start).clone()
    });
    serde_json::to_string(&report.expect("a report")).expect("JSON")
}

/// The definitions of a launch, which say that they are asked for, wait until the test lets them go, and
/// then do not read.
struct Waits {
    asked: AtomicBool,
    go: Mutex<mpsc::Receiver<()>>,
}

impl Definitions for Waits {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        self.asked.store(true, Ordering::SeqCst);
        let go = self.go.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = go.recv_timeout(WAIT);
        Err(io::Error::other("the definition of the test does not read"))
    }
}

/// The person stops a session while its launch is under way, and the launch then fails: the session has the
/// one end that the stop wrote, and the run that the launch opened ends too, once, also after a restart. So it
/// does where the person prompted the session after the stop.
#[test]
fn a_launch_that_fails_under_a_stop_ends_its_run() {
    for then_prompted in [false, true] {
        fails_under_a_stop(then_prompted);
    }
}

fn fails_under_a_stop(then_prompted: bool) {
    let home = Home::new("launched-part-stop-under-launch").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let (go, waits) = mpsc::channel();
    let definitions = Arc::new(Waits {
        asked: AtomicBool::new(false),
        go: Mutex::new(waits),
    });
    let mut seams = every_seam(home.folder());
    seams.definitions = Some(Arc::clone(&definitions) as Arc<dyn Definitions>);
    let mut first = part(seams, &kit, &Arc::new(Taken::default()));
    daemon.start(&mut first);
    let launch = launch_body("Pick the apples.");
    let session = daemon
        .ask(&first, "sessions.launch", None, &launch)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within("the launch is under way", || {
        definitions.asked.load(Ordering::SeqCst)
    });
    daemon
        .ask(&first, "sessions.stop", session, &serde_json::json!({}))
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    if then_prompted {
        let prompt = serde_json::json!({ "text": "Go on." });
        daemon
            .ask(&first, "sessions.prompt", session, &prompt)
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    }
    go.send(()).expect("the launch goes on");
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    drop(first);
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    assert_eq!(ends(&daemon), ["stopped"]);
    assert_eq!(
        run_ends(&daemon),
        [RunOutcome::NotStarted],
        "look at passed in crates/hive/src/daemon/launched/part.rs"
    );
}

/// Definitions that wait as [`Waits`] do, and do not read, for a launch whose brief says that it fails, and
/// that are none for any other.
struct WaitsFor(Waits);

impl Definitions for WaitsFor {
    fn definition(&self, launch: &Launch) -> io::Result<Definition> {
        if launch.brief.contains("fails") {
            return self.0.definition(launch);
        }
        Ok(Definition::default())
    }
}

/// The text of the start of the agent of a second launch, which joined the run `run`.
fn joined_run(run: RunId) -> String {
    let started = hive_core::event::agent::Started {
        name: "worker".parse().expect("a name"),
        parent: Some(AgentId::new(at(), [31; RANDOM_BYTES])),
        step: None,
        template: None,
        role: None,
        hosting: hive_core::spine::Hosting::OwnSession,
        brief: None,
        worker: None,
    };
    let event = Event::new(EventFields {
        id: EventId::new(at(), [98; RANDOM_BYTES]),
        at: at(),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        source: Source::Hive,
        run: Some(run),
        agent: Some(AgentId::new(at(), [32; RANDOM_BYTES])),
        session: None,
        turn: None,
        actor: None,
        data: started.into(),
    });
    serde_json::to_string(&event.expect("the start of an agent")).expect("JSON")
}

/// A launch opens a run, a second launch joins that run while the first is under way, and the first fails: its
/// session ends, and the run goes on with the session of the second and takes a third.
#[test]
fn a_launch_that_fails_leaves_its_run_to_a_launch_that_joined_it() {
    let home = Home::new("launched-part-opener-fails").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let (go, waits) = mpsc::channel();
    let definitions = Arc::new(WaitsFor(Waits {
        asked: AtomicBool::new(false),
        go: Mutex::new(waits),
    }));
    let mut seams = every_seam(home.folder());
    seams.definitions = Some(Arc::clone(&definitions) as Arc<dyn Definitions>);
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    seams.placement = Some(Arc::new(Placements(Some(parent))));
    let taken = Arc::new(Taken::default());
    let mut launched = part(seams, &kit, &taken);
    daemon.start(&mut launched);
    daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("It fails."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within("the launch is under way", || {
        definitions.0.asked.load(Ordering::SeqCst)
    });
    let run = of_kind(&daemon, "run.started")[0].run.expect("a run");
    let mut body = launch_body("Pick the pears.");
    body["run"] = serde_json::json!(run);
    let second = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the second launch is refused: {}", answer.status))
        .expect("a session");
    go.send(()).expect("the launch goes on");
    daemon.within("the second session speaks", || taken.count(second) > 0);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert!(
        run_ends(&daemon).is_empty(),
        "the run ends under the second session: look at not_begun in crates/hive/src/daemon/launched/part.rs"
    );
    let third = recording(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the third launch is refused: {}", answer.status));
    let decided = daemon.memory.run(|writing| third.record(writing));
    assert!(matches!(decided, Ok(Decided::Recorded { .. })));
}

/// The same where the end of the first launch was not written before the daemon went: the next start leaves the
/// run to the launch that joined it meanwhile.
#[test]
fn the_next_start_leaves_the_run_of_a_launch_that_never_began_to_one_that_joined_it() {
    let home = Home::new("launched-part-opener-cut").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let run = of_kind(&daemon, "run.started")[0].run.expect("a run");
    daemon.memory.run(|writing| {
        let texts = vec![joined_run(run)];
        writing.writer().append(texts).expect("the store takes it");
    });
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert!(run_ends(&daemon).is_empty(), "the run ends under its agent");
}

/// The writer of the test, which writes `text` before the job number `before` that the part hands it, as a
/// command recorded then does.
struct Meanwhile {
    memory: Arc<Memory>,
    before: usize,
    text: String,
    jobs: AtomicUsize,
}

impl Write for Meanwhile {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if self.jobs.fetch_add(1, Ordering::SeqCst) == self.before {
            let texts = vec![self.text.clone()];
            self.memory
                .run(|writing| writing.writer().append(texts).map(|_| ()))
                .map_err(NotWritten::Store)?;
        }
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// A stop that is recorded as the part says that a launch never began, before any of the jobs by which it does,
/// is the one end of the session.
#[test]
fn a_stop_recorded_as_a_launch_is_told_as_not_begun_is_the_one_end_of_its_session() {
    // Whether the launch was recorded, whether its ends were, and the ends.
    const JOBS: usize = 3;
    for before in 0..JOBS {
        let home = Home::new("launched-part-stop-meanwhile").expect("a folder");
        let kit = installed(home.folder());
        let mut daemon = Daemon::new(home.folder());
        launch_cut(&daemon, &kit, &daemon.memory);
        let record = of_kind(&daemon, "session.launched").remove(0);
        let writer = Arc::new(Meanwhile {
            memory: Arc::clone(&daemon.memory),
            before,
            text: stop_of(&record),
            jobs: AtomicUsize::new(0),
        });
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut next);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        assert_eq!(writer.jobs.load(Ordering::SeqCst), JOBS);
        assert_eq!(ends(&daemon), ["stopped"], "a stop before the job {before}");
        assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
    }
}

/// The text of the end that a stop writes of the session of the launch `record`.
fn stop_of(record: &Event) -> String {
    let stop = Event::new(EventFields {
        id: EventId::new(at(), [99; RANDOM_BYTES]),
        data: Data::SessionEnded(hive_core::event::session::Ended {
            cause: EndCause::Stopped {},
            harness_id: None,
        }),
        ..(**record).clone()
    });
    serde_json::to_string(&stop.expect("the end of the session")).expect("JSON")
}

/// A daemon that was killed after a stop of a session whose launch never began: the next start writes the end
/// of the run that the launch opened, and no second end of the session, also where it is killed as it does so.
#[test]
fn the_run_of_a_stopped_launch_that_never_began_ends_at_the_next_start() {
    let home = Home::new("launched-part-stopped-cut").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let record = of_kind(&daemon, "session.launched").remove(0);
    let stop = vec![stop_of(&record)];
    daemon.memory.run(|writing| {
        writing.writer().append(stop).expect("the store takes it");
    });
    // The next start reads what is committed, which the next job does.
    daemon.memory.run(|_| ());
    let entry = std::fs::read_dir(home.folder().join(LAUNCHING))
        .expect("the folder")
        .flatten()
        .next()
        .expect("the launch is kept");
    let kept = std::fs::read(entry.path()).expect("the file");
    for _ in 0..2 {
        std::fs::write(entry.path(), &kept).expect("the file");
        let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut next);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        assert_eq!(ends(&daemon), ["stopped"]);
        assert_eq!(
            run_ends(&daemon),
            [RunOutcome::NotStarted],
            "look at not_begun in crates/hive/src/daemon/launched/part.rs"
        );
    }
}

/// A launch opens its run under the first eight letters and digits of the id of its session, and where another
/// run of the project holds that name, under one that holds eight of the run's own id too. Its agent, whose
/// role is told, has no parent, whatever the placement says of one.
#[test]
fn a_launch_whose_name_another_run_holds_takes_its_second_name() {
    let home = Home::new("launched-part-second-name").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    seams.placement = Some(Arc::new(Placements(Some(parent))));
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let mut body = launch_body("Pick the apples.");
    body["role"] = serde_json::json!("picker");
    let launch = recording(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    let harness_id = launch.harness_id().expect("an id").as_str().to_owned();
    drop(launched);
    let first: String = harness_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let first = format!("session-{first}");
    let holds = RunId::new(at(), [50; RANDOM_BYTES]);
    daemon.memory.run(|writing| {
        let texts = vec![started_run(holds, &first)];
        writing.writer().append(texts).expect("the store takes it");
        launch.record(writing).expect("the record is written");
    });
    let started = of_kind(&daemon, "run.started").pop().expect("the run");
    let run = started.run.expect("a run");
    let own: String = run
        .to_string()
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let Data::RunStarted(started) = &started.data else {
        panic!("the start of a run: {started:?}");
    };
    assert_eq!(started.name.as_str(), format!("{first}-{own}"));
    let agent = of_kind(&daemon, "agent.started").remove(0);
    let Data::AgentStarted(agent) = &agent.data else {
        panic!("the start of an agent: {agent:?}");
    };
    assert!(agent.parent.is_none(), "the root of a run has a parent");
    assert_eq!(serde_json::json!(agent.role)["role"], "picker");
}

/// A launch into a run that the body names writes no start of a run and joins that one, under what the
/// placement says started its agent. One into a run that Hive does not hold, or of another project, is
/// refused and writes nothing.
#[test]
fn a_launch_into_a_run_that_the_asker_names_joins_it_and_makes_none() {
    let home = Home::new("launched-part-joins").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut seams = every_seam(home.folder());
    let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
    seams.placement = Some(Arc::new(Placements(Some(parent))));
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let named = RunId::new(at(), [30; RANDOM_BYTES]);
    let mut body = launch_body("Pick the pears.");
    body["run"] = serde_json::json!(named);
    let of = |key: &str, value: serde_json::Value| {
        let mut body = body.clone();
        body[key] = value;
        recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
    };
    let joins = of("run", serde_json::json!(named));
    let refused = [
        (
            of(
                "run",
                serde_json::json!(RunId::new(at(), [32; RANDOM_BYTES])),
            ),
            "Hive holds no run",
        ),
        (
            of(
                "project",
                serde_json::json!(ProjectId::new(at(), [33; RANDOM_BYTES])),
            ),
            "is of another project",
        ),
    ];
    // The part goes first, so that what the jobs keep of the launches stays.
    drop(launched);
    let start = started_run(named, "harvest");
    let mut memory = MemoryStore::new(StoreId::new(hive_core::clock::Draw::given(
        at(),
        [13; RANDOM_BYTES],
    )));
    memory.append(vec![start]).expect("the store takes it");
    let reader = memory.reader();
    decided(&mut memory, reader, |deciding| joins.record(deciding)).expect("a record");
    let joined: Vec<serde_json::Value> = events(&memory.reader())[1..]
        .iter()
        .map(|text| serde_json::from_str(text).expect("JSON"))
        .collect();
    let kinds: Vec<&str> = joined
        .iter()
        .filter_map(|event| event["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["agent.started", "session.launched"]);
    for event in &joined {
        assert_eq!(
            event["run"],
            serde_json::json!(named),
            "it is in another run"
        );
    }
    assert_eq!(joined[0]["data"]["parent"], serde_json::json!(parent));
    assert_eq!(joined[0]["data"]["name"], "worker");
    for (launch, words) in refused {
        let reader = memory.reader();
        let decided =
            decided(&mut memory, reader, |deciding| launch.record(deciding)).expect("a decision");
        let Decided::Refused(answer) = decided else {
            panic!("a launch is not refused: {words}");
        };
        assert_eq!(answer.status, 422);
        assert!(String::from_utf8_lossy(&answer.body).contains(words));
    }
    assert_eq!(events(&memory.reader()).len(), 3, "a refused launch wrote");
    // The launch that joined the run is kept until it began, and a refused one is not. It ends no run.
    let kept: Vec<Launching> = std::fs::read_dir(home.folder().join(LAUNCHING))
        .expect("the folder")
        .flatten()
        .map(|entry| {
            let bytes = std::fs::read(entry.path()).expect("the file");
            serde_json::from_slice(&bytes).expect("a launch")
        })
        .collect();
    assert_eq!(kept.len(), 1, "a refused launch is kept");
    assert!(
        kept[0].run_end.is_none(),
        "the run that it joined would end"
    );
}

/// Only a person launches a session into a run of its own, since the start of a run that anybody else
/// starts names what started it.
#[test]
fn a_launch_of_a_rule_names_the_run_that_it_joins() {
    let home = Home::new("launched-part-rule").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let mut launched = part(
        every_seam(home.folder()),
        home.folder(),
        &Arc::new(Taken::default()),
    );
    daemon.start(&mut launched);
    let rule: Actor =
        serde_json::from_str(r#"{"kind":"rule","rule":"until-green","project":null}"#)
            .expect("a rule");
    let body = launch_body("Pick the apples.");
    let refused = asked_by(&launched.commands(), &rule, "sessions.launch", None, &body)
        .err()
        .expect("a launch of a rule into a run of its own is refused");
    assert_eq!(refused.status, 422);
    assert!(String::from_utf8_lossy(&refused.body).contains("Only a person"));
}

/// The outcomes of the ends of runs that the store of `daemon` holds.
fn run_ends(daemon: &Daemon) -> Vec<RunOutcome> {
    of_kind(daemon, "run.ended")
        .iter()
        .filter_map(|event| match &event.data {
            Data::RunEnded(ended) => Some(ended.outcome),
            _ => None,
        })
        .collect()
}

/// A launch into a run that was there, which never begins, leaves that run as it is.
#[test]
fn a_launch_that_never_began_ends_no_run_that_it_joined() {
    let home = Home::new("launched-part-joined-failed").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let entry = std::fs::read_dir(home.folder().join(LAUNCHING))
        .expect("the folder")
        .flatten()
        .next()
        .expect("the launch is kept");
    let mut left: serde_json::Value =
        serde_json::from_slice(&std::fs::read(entry.path()).expect("the file")).expect("JSON");
    assert!(left["run_end"].is_string(), "the launch opened no run");
    left["run_end"] = serde_json::Value::Null;
    std::fs::write(entry.path(), left.to_string()).expect("the file");
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert!(run_ends(&daemon).is_empty(), "the run that it joined ends");
}

/// The causes of the ends of sessions that the store of `daemon` holds.
fn ends(daemon: &Daemon) -> Vec<String> {
    let reader = daemon
        .memory
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .written
        .reader();
    events(&reader)
        .iter()
        .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .filter(|event| event["kind"] == "session.ended")
        .filter_map(|event| event["data"]["cause"]["kind"].as_str().map(str::to_owned))
        .collect()
}

/// How many launches are kept in `home` as not begun yet.
fn left_launching(home: &Path) -> usize {
    std::fs::read_dir(home.join(LAUNCHING)).map_or(0, Iterator::count)
}

/// A launch checked by a part that then goes, and recorded in `memory` once it is gone, as a daemon
/// killed between the record and the launch leaves it.
fn launch_cut(daemon: &Daemon, kit: &Path, memory: &Memory) {
    let mut before = part(every_seam(&daemon.home), kit, &Arc::new(Taken::default()));
    daemon.start(&mut before);
    let launch = recording(
        &before,
        "sessions.launch",
        None,
        &launch_body("Pick the apples."),
    )
    .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    drop(before);
    memory
        .run(|writing| launch.record(writing))
        .expect("the record is written");
    assert_eq!(left_launching(&daemon.home), 1, "the launch is not kept");
}

/// A launch that a daemon recorded, and that it was killed before it began, is recorded as ended by
/// the next start, once: also where that daemon is killed as it does so. It is not launched again.
#[test]
fn a_launch_recorded_and_not_begun_at_a_kill_is_said_once_by_the_next_start() {
    let home = Home::new("launched-part-never-began").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let kept: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(home.folder().join(LAUNCHING))
        .expect("the folder")
        .flatten()
        .map(|entry| (entry.path(), std::fs::read(entry.path()).expect("the file")))
        .collect();
    // The second start finds the file again, as one does whose daemon was killed once it had
    // recorded the end.
    for _ in 0..2 {
        for (path, bytes) in &kept {
            std::fs::write(path, bytes).expect("the file");
        }
        let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut next);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        assert!(next.held().is_empty());
        assert_eq!(
            ends(&daemon),
            ["lost"],
            "look at not_begun in crates/hive/src/daemon/launched/part.rs"
        );
        assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
    }
    let said = || {
        let log = daemon.diagnosed();
        log.matches("never began; its end is recorded").count()
    };
    daemon.within("the daemon's log says it", || said() > 0);
    assert_eq!(
        said(),
        1,
        "the daemon's log says it once: look at not_begun in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        kept_folders(home.folder()).is_empty(),
        "it is launched again"
    );
}

/// The text of the start of the session of the launch `record`, which its harness names `harness_id`.
fn start_text(record: &Event, harness_id: ExternalId) -> String {
    let start = Event::new(EventFields {
        id: EventId::derived(&EventKey {
            session: record.session.expect("a session"),
            kind: KindName::of::<Started>(),
            harness_id: harness_id.clone(),
        }),
        data: Data::SessionStarted(Started {
            harness: harness(),
            workspace: WorkspaceId::new(at(), [97; RANDOM_BYTES]),
            harness_id: Some(harness_id),
        }),
        actor: None,
        ..(**record).clone()
    });
    serde_json::to_string(&start.expect("the start of the session")).expect("JSON")
}

/// The file of a launch could not be removed as its session began, and is there still at a start after that session ran
/// and ended: it is dropped, and no end is recorded of a session and a run that had theirs.
#[test]
fn a_launch_whose_session_ran_and_ended_is_not_said_as_one_that_did_not_begin() {
    let home = Home::new("launched-part-left").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    let launch = of_kind(&daemon, "session.launched").remove(0);
    let name = folder.file_name().and_then(|name| name.to_str());
    let harness_id = ExternalId::from_reported(name.expect("a name")).expect("an id");
    let start = vec![start_text(&launch, harness_id.clone())];
    daemon.memory.run(|writing| {
        writing.writer().append(start).expect("the store takes it");
    });
    daemon
        .ask(&launched, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the session ends", || !ends(&daemon).is_empty());
    drop(launched);
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the next start lets the session go", || {
        next.held().is_empty() && !folder.join(KEPT).exists()
    });
    drop(next);
    let ended = ends(&daemon);
    let left = Launching {
        event: launch.id,
        end: EventId::new(at(), [78; RANDOM_BYTES]),
        run_end: Some(EventId::new(at(), [79; RANDOM_BYTES])),
        node: launch.node,
        session,
        run: launch.run.expect("a run"),
        agent: launch.agent.expect("an agent"),
        harness_id: Some(harness_id),
    };
    let file = home.folder().join(LAUNCHING).join("left.json");
    std::fs::write(file, serde_json::to_vec(&left).expect("JSON")).expect("the file");
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    let says = "look at ran_and_ended in crates/hive/src/daemon/launched/part.rs";
    assert_eq!(ends(&daemon), ended, "{says}");
    assert_eq!(run_ends(&daemon), [], "{says}");
    let said = daemon.diagnosed();
    assert!(!said.contains("never began"), "{said}");
}

/// A launch that failed after its harness said that it started, and whose end the log did not take, has a start and no
/// end: the next start records that it did not begin.
#[test]
fn a_launch_that_failed_after_the_start_of_its_session_is_recorded_by_the_next_start() {
    let home = Home::new("launched-part-start-alone").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let kept = std::fs::read_dir(home.folder().join(LAUNCHING))
        .expect("the folder")
        .flatten()
        .next()
        .expect("the launch is kept");
    let kept: Launching =
        serde_json::from_slice(&std::fs::read(kept.path()).expect("the file")).expect("a launch");
    let launch = of_kind(&daemon, "session.launched").remove(0);
    let start = vec![start_text(&launch, kept.harness_id.expect("an id"))];
    daemon.memory.run(|writing| {
        writing.writer().append(start).expect("the store takes it");
    });
    // The next start reads what is committed, which the next job does.
    daemon.memory.run(|_| ());
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
}

/// A launch whose record the log does not hold did nothing and says nothing.
#[test]
fn a_launch_that_was_not_recorded_is_not_said() {
    let home = Home::new("launched-part-launch-unrecorded").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &Memory::new());
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert!(ends(&daemon).is_empty());
}

/// A launch that began has no end, whether the daemon was killed before it removed what it kept of
/// the launch or after.
#[test]
fn a_launch_that_began_is_not_said_as_one_that_did_not() {
    let home = Home::new("launched-part-began").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    drop(launched);
    let launch = events(&daemon.memory.0.lock().expect("the store").written.reader())
        .iter()
        .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .find(|event| event["kind"] == "session.launched")
        .expect("the launch is recorded");
    let kept: hive::daemon::launched::part::Kept =
        serde_json::from_slice(&std::fs::read(folder.join(KEPT)).expect("the record"))
            .expect("JSON");
    let reach: serde_json::Value = serde_json::from_str(&kept.reach).expect("JSON");
    let left = Launching {
        event: serde_json::from_value(launch["id"].clone()).expect("an id"),
        end: EventId::new(at(), [78; RANDOM_BYTES]),
        run_end: None,
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        session,
        run: kept.run,
        agent: kept.agent,
        harness_id: Some(
            ExternalId::from_reported(reach["session"].as_str().expect("an id")).expect("an id"),
        ),
    };
    std::fs::write(
        home.folder().join(LAUNCHING).join("left.json"),
        serde_json::to_vec(&left).expect("JSON"),
    )
    .expect("the file");
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within("the keeper said that it began", || {
        left_launching(home.folder()) == 0
    });
    assert!(
        ends(&daemon).is_empty(),
        "a session that runs is said to have ended"
    );
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the session goes on", || replayed(&folder, COUNT));
    // It ends by itself after that prompt, and has that end alone.
    daemon.within("its own end is recorded", || !ends(&daemon).is_empty());
    assert_eq!(ends(&daemon), ["closed"]);
}

/// The variable that makes [`cut_keeper`] play a keeper cut once it wrote a file of its own: the
/// name of that file.
const CUT_ROLE: &str = "HIVE_LAUNCHED_CUT";

/// The variable that gives [`cut_keeper`] what it writes there.
const CUT_TEXT: &str = "HIVE_LAUNCHED_CUT_TEXT";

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
    let spec = handed();
    let folder = PathBuf::from(spec["folder"].as_str().expect("the session's folder"));
    let text = std::env::var(CUT_TEXT).expect("what it writes");
    std::fs::write(folder.join(name), text).expect("the file of the keeper");
    std::process::exit(1);
}

/// A part whose launch failed once its keeper wrote `text` to the file `left` of the session's folder and ended before it
/// told its reach, as a keeper cut there does: the daemon, the part, the session, which is held on, and its folder.
fn launch_of_a_cut_keeper(
    home: &Home,
    kit: &Path,
    left: &str,
    text: &str,
) -> (Daemon, Launched, SessionId, PathBuf) {
    let daemon = Daemon::new(home.folder()).with_kit(kit, turns(1));
    let mut launched = part_kept_by(
        every_seam(home.folder()),
        &Arc::new(Taken::default()),
        Keeper {
            program: std::env::current_exe().expect("the path of the test executable"),
            words: vec![
                CUT.into(),
                "--exact".into(),
                "--ignored".into(),
                ONE_THREAD.into(),
            ],
            // The variables of the fake harness, whose version the launch asks for with them.
            vars: vec![
                (CUT_ROLE.into(), left.into()),
                (CUT_TEXT.into(), text.into()),
                (hive_testkit::fake::args::HOME.into(), kit.into()),
                (hive_testkit::fake::args::DIALECT.into(), HARNESS.into()),
            ],
            again_most: AGAIN_MOST,
            act_most: ACT_MOST,
        },
    );
    daemon.start(&mut launched);
    let brief = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &brief)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    // The part says that the launch failed once it kept or removed what the launch kept.
    daemon.within("the part says that the launch failed", || {
        daemon
            .diagnosed()
            .contains(&format!("the launch of the session {session} failed"))
    });
    let folder = kept_folders(home.folder()).remove(&session).unwrap_or_else(|| {
        panic!(
            "a launch that failed once its keeper wrote {left} is not kept for the next start: look at unkeep in crates/hive/src/daemon/launched/part.rs"
        )
    });
    assert!(
        folder.join(left).exists(),
        "the file that the keeper wrote is gone"
    );
    daemon.within("the part says why it keeps the session", || {
        daemon.diagnosed().contains("whose launch failed is kept")
    });
    assert_eq!(launched.held(), [session], "it is not held: {left}");
    (daemon, launched, session, folder)
}

/// The record of `harness` as its keeper writes it.
fn record_of(harness: &Waiting) -> Record {
    harness.record(Record {
        harness: 0,
        start: None,
        keeper_start: None,
        boot: boot(),
    })
}

/// A launch that fails once its keeper wrote its reach, or the record of its tree, keeps its
/// session for the next start of the daemon: a keeper or a tree of it may be left, which the next
/// start takes up or ends.
#[test]
fn a_launch_that_fails_once_its_keeper_wrote_its_reach_or_its_tree_keeps_its_session_for_the_next_start()
 {
    let home = Home::new("launched-part-cut-reach").expect("a folder");
    let kit = installed(home.folder());
    drop(launch_of_a_cut_keeper(&home, &kit, REACH, "{}"));

    let home = Home::new("launched-part-cut-tree").expect("a folder");
    let kit = installed(home.folder());
    let mut harness = waiting();
    let record = serde_json::to_string(&record_of(&harness)).expect("JSON");
    let (daemon, launched, _, _) = launch_of_a_cut_keeper(&home, &kit, TREE, &record);
    assert!(harness.runs());
    assert!(ends(&daemon).is_empty(), "it runs");
    drop(launched);
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the next start records its end: look at take_up", || {
        ends(&daemon) == ["lost"]
    });
    daemon.within("it ends what is left", || !harness.runs());
    daemon.within("it lets the session go", || next.held().is_empty());
}

/// The part holds the record of the harness of a launch that failed from then on: a record that names another process
/// later has nothing ended by a stop.
#[test]
fn a_record_changed_after_a_launch_that_failed_has_nothing_ended() {
    let home = Home::new("launched-part-cut-changed").expect("a folder");
    let kit = installed(home.folder());
    let (harness, mut other) = (waiting(), waiting());
    let record = serde_json::to_string(&record_of(&harness)).expect("JSON");
    let (daemon, launched, session, folder) = launch_of_a_cut_keeper(&home, &kit, TREE, &record);
    // The record is held once the launch is done, which the answer to a command after it shows.
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    tree_left(&folder, &record_of(&other));
    let nothing = serde_json::json!({});
    daemon
        .ask(&launched, "sessions.stop", Some(session), &nothing)
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the part says that the record is another", || {
        daemon
            .diagnosed()
            .contains("is not the one that its keeper wrote")
    });
    assert!(other.runs(), "a process is ended that another hand named");
    assert_eq!(launched.held(), [session]);
    drop(harness);
    daemon.within("the session is let go", || launched.held().is_empty());
    assert!(other.runs());
}

/// The variable that makes [`misled_keeper`] play its part.
const MISLED_ROLE: &str = "HIVE_LAUNCHED_MISLED";

/// The name of [`misled_keeper`] among the tests of the executable.
const MISLED: &str = "part::misled_keeper";

/// A program of the test below: it starts the keeper of the session, and tells its reach with a port on which
/// nothing answers, as where the word of a keeper that runs does not come through. Without its variable it
/// passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn misled_keeper() {
    use std::process::{Command, Stdio};

    if std::env::var_os(MISLED_ROLE).is_none() {
        return;
    }
    let mut spec = Vec::new();
    io::Read::read_to_end(&mut io::stdin().lock(), &mut spec).expect("the spec of the session");
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    command
        .args([HELPER, "--exact", "--ignored", ONE_THREAD])
        .env_remove(MISLED_ROLE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
    }
    let mut keeper = command.spawn().expect("the keeper starts");
    let mut input = keeper.stdin.take().expect("the input of the keeper");
    io::Write::write_all(&mut input, &spec).expect("the spec is handed");
    drop(input);
    let output = BufReader::new(keeper.stdout.take().expect("the output of the keeper"));
    let mut reach = output
        .lines()
        .map_while(Result::ok)
        .find_map(|line| serde_json::from_str::<Reach>(&line).ok())
        .expect("the keeper tells its reach");
    // The system gives port 1 to nobody, while a port that was let go can be another program's by now.
    reach.port = 1;
    let told = serde_json::to_string(&reach).expect("JSON");
    let mut said = io::stdout().lock();
    io::Write::write_all(&mut said, format!("\n{told}\n").as_bytes()).expect("the reach is told");
    io::Write::flush(&mut said).expect("the reach is told");
    std::process::exit(0);
}

/// A launch fails while its keeper and its harness run on, and the end that is asked of the keeper then does not
/// reach it. The part holds the session on, so that its hooks are those of a session that Hive launched, and a
/// stop ends it.
#[test]
fn a_session_whose_launch_failed_while_its_harness_runs_is_held_until_a_stop_ends_it() {
    let home = Home::new("launched-part-misled").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let taken = Arc::new(Taken::default());
    let mut keeper = helper(&kit, AGAIN_MOST);
    keeper.words[0] = MISLED.into();
    keeper.vars.push((MISLED_ROLE.into(), "yes".into()));
    let mut launched = part_kept_by(every_seam(home.folder()), &taken, keeper);
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    daemon.within("the part says why it keeps the session", || {
        daemon.diagnosed().contains("whose launch failed is kept")
    });
    assert_eq!(
        launched.held(),
        [session],
        "a session that runs is let go: look at launch in crates/hive/src/daemon/launched/part.rs"
    );
    let folder = kept_folders(home.folder()).remove(&session).expect("kept");
    let named = folder.file_name().expect("a name").to_string_lossy();
    assert!(
        launched.versions().of(HARNESS, &named).is_some(),
        "its hooks are asked of no rule"
    );
    // The keeper tells its reach before it starts the harness, and records the tree once that runs.
    let mut record = None::<Record>;
    daemon.within("its keeper records the tree of the harness", || {
        let bytes = std::fs::read(folder.join(TREE)).ok();
        record = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        record.is_some()
    });
    let record = record.expect("the record of its tree");
    let runs = || hive_testkit::fake::orphan::runs(record.harness).expect("the system tells it");
    assert!(runs(), "the harness of the test ended with the launch");
    daemon
        .ask(
            &launched,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop ends the session and lets it go", || {
        launched.held().is_empty() && !runs()
    });
    assert!(!folder.join(KEPT).exists(), "a stopped session is kept");
}

/// A part whose folder of the sessions does not list does not start, and says which folder it is, since a session
/// that runs could be in it. A link whose target is away is such a folder too. One whose folder is not there yet
/// starts and holds nothing.
#[test]
fn a_part_whose_folder_of_sessions_does_not_list_does_not_start() {
    /// What is at the place of the folder.
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        File,
        #[cfg(unix)]
        LinkToNothing,
        Nothing,
    }
    for at in [
        At::File,
        #[cfg(unix)]
        At::LinkToNothing,
        At::Nothing,
    ] {
        let home = Home::new("launched-part-lists").expect("a folder");
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder());
        let sessions = home.folder().join(SESSIONS);
        match at {
            At::File => std::fs::write(sessions, "no folder").expect("a file in its place"),
            #[cfg(unix)]
            At::LinkToNothing => {
                std::os::unix::fs::symlink(home.folder().join("away"), sessions).expect("a link");
            }
            At::Nothing => {}
        }
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        let log = MemoryLog(Arc::clone(&daemon.memory));
        let started = launched.start(&With {
            home: &daemon.home,
            diagnostics: &daemon.diagnostics,
            writer: &daemon.writer,
            clock: &daemon.clock,
            port: 0,
            log: &log,
            grace: daemon.grace,
        });
        let why = started.err().map(|error| error.to_string());
        assert_eq!(why.is_some(), at != At::Nothing, "{why:?}");
        assert!(
            why.is_none_or(|why| why.contains("the folder sessions of the home does not list")),
            "it does not name the folder"
        );
        assert!(launched.held().is_empty());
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

/// A launch that was recorded begins only where the daemon lets it go still. Where the person took that back
/// between the check of the command and its record, no harness starts, nothing of the session is kept, and the
/// log says that the launch did not begin.
#[test]
fn a_launch_begins_only_where_the_daemon_lets_it_go_once_it_is_recorded() {
    for may_go in [true, false] {
        let home = Home::new("launched-part-lets-launch").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder());
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        let lets = Letting::new(Some(true));
        launched.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        daemon.start(&mut launched);
        let recording = recording(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the apples."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        let harness_id = (recording.harness_id())
            .expect("a launch gives the harness an id")
            .clone();
        let folder = hive_claude::launch::folder(&home.folder().join(SESSIONS), &harness_id);
        script(&kit, &harness_id, turns(1));
        lets.says(Some(may_go));
        (daemon.memory.run(|writing| recording.record(writing))).expect("the record is written");
        if may_go {
            daemon.within("the harness starts and takes its brief", || {
                !prompts_taken(&folder).is_empty()
            });
            assert!(ends(&daemon).is_empty(), "{}", daemon.diagnosed());
            continue;
        }
        daemon.within("the launch is recorded as one that never began", || {
            ends(&daemon) == ["lost"] && left_launching(home.folder()) == 0
        });
        assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
        daemon.within("the daemon's log says why", || {
            (daemon.diagnosed()).contains("the daemon lets no launch begin now")
        });
        assert!(launched.held().is_empty(), "nothing is held");
        assert!(!folder.exists(), "and nothing is kept");
    }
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
    assert_eq!(
        answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow
        )
        .err(),
        Some(NotHeld),
        "an answer to a session whose version is not tested, which is never sent, is taken: look at Answers in crates/hive/src/daemon/launched/part.rs"
    );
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

/// A seam that refuses each launch, in words for the person or by an error that names a folder of the node.
/// It is every seam that can.
struct Refuses(bool);

/// The words of [`Refuses`] for the person.
const WORDS: &str = "The budget of this project for today is spent.";

impl Refuses {
    fn error(&self) -> io::Error {
        if self.0 {
            NotLaunched::because(WORDS).into()
        } else {
            io::Error::other("the folder /projects/orchard is missing")
        }
    }
}

impl Placing for Refuses {
    fn place(&self, _: &ToPlace, _: &mut dyn Deciding) -> io::Result<Placed> {
        Err(self.error())
    }
}

impl Workspaces for Refuses {
    fn workspace(&self, _: ProjectId, _: &Placement) -> io::Result<PathBuf> {
        Err(self.error())
    }
}

impl Profiles for Refuses {
    fn profile(&self, _: &Placement) -> io::Result<PathBuf> {
        Err(self.error())
    }
}

impl Runs for Refuses {
    fn defined(&self, _: ProjectId) -> io::Result<run::Defined> {
        Err(self.error())
    }
}

/// It refuses the account of the placement, and lets a launch pass that is not placed yet.
impl Logins for Refuses {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }

    fn stands(&self, account: Option<&AccountRef>) -> io::Result<()> {
        account.map_or(Ok(()), |_| Err(self.error()))
    }
}

/// It has no login for any session, and says so before a launch is placed. Of an account it refuses none.
struct NoLogin(Arc<Refuses>);

impl Logins for NoLogin {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }

    fn stands(&self, account: Option<&AccountRef>) -> io::Result<()> {
        account.map_or_else(|| Err(self.0.error()), |_| Ok(()))
    }
}

/// It knows the role `picker` and no other.
impl Definitions for Refuses {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        Ok(Definition::default())
    }

    fn stands(&self, role: Option<&RoleName>) -> io::Result<()> {
        match role {
            Some(role) if role.as_str() == "picker" => Ok(()),
            _ => Err(self.error()),
        }
    }
}

impl Bodies for Refuses {
    fn keep(&self, _: &mut dyn Blobs, _: &str) -> io::Result<BodyRef> {
        Err(self.error())
    }
}

/// Puts a seam that refuses into one place of the seams.
type RefusesAt = fn(&mut LaunchSeams, Arc<Refuses>);

/// Each seam refuses a launch in words that reach the asker, and with any other error in words that name the
/// seam alone, while the daemon's log says why. Nothing is recorded of either.
#[test]
fn the_words_with_which_a_seam_refuses_a_launch_reach_the_asker_and_no_other_error_does() {
    let seams: [(&str, RefusesAt); 7] = [
        ("placement", |seams, refuses| {
            seams.placement = Some(refuses)
        }),
        ("workspace", |seams, refuses| {
            seams.workspace = Some(refuses)
        }),
        ("profile", |seams, refuses| seams.profile = Some(refuses)),
        ("definitions of a run", |seams, refuses| {
            seams.runs = Some(refuses)
        }),
        ("login", |seams, refuses| seams.logins = Some(refuses)),
        ("login", |seams, refuses| {
            seams.logins = Some(Arc::new(NoLogin(refuses)))
        }),
        ("definition", |seams, refuses| {
            seams.definitions = Some(refuses)
        }),
    ];
    for (named, give) in seams {
        for in_words in [true, false] {
            let home = Home::new("launched-part-words").expect("a folder");
            let daemon = Daemon::new(home.folder());
            let mut seams = every_seam(home.folder());
            give(&mut seams, Arc::new(Refuses(in_words)));
            let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
            daemon.start(&mut launched);
            let body = launch_body("Pick the apples.");
            let refused = daemon
                .ask(&launched, "sessions.launch", None, &body)
                .expect_err("a launch that a seam refuses is refused");
            let words = String::from_utf8_lossy(&refused.body).into_owned();
            assert_eq!(refused.status, 422, "{named}: {words}");
            assert_eq!(words.contains(WORDS), in_words, "{named}: {words}");
            let only_named = words.contains(&format!("The {named} of the launch failed"));
            assert_eq!(only_named, !in_words, "{named}: {words}");
            assert!(!words.contains("/projects/orchard"), "{named}: {words}");
            daemon.within("the daemon's log says why the seam refused", || {
                let said = daemon.diagnosed();
                said.contains(if in_words { WORDS } else { "/projects/orchard" })
            });
            assert_eq!(daemon.memory.kinds(), Vec::<String>::new(), "{named}");
            assert_eq!(launched.held(), [], "{named}");
        }
    }
}

/// The store of the bodies refuses the text of a launch and that of a prompt in words for the asker, and
/// neither is recorded. A role that has a definition is asked no more of.
#[test]
fn a_text_that_is_refused_as_a_body_refuses_its_command_in_words() {
    let home = Home::new("launched-part-no-body").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, _) = one_session(&home, &kit, turns(2));
    drop(launched);
    let mut seams = every_seam(home.folder());
    seams.bodies = Some(Arc::new(Refuses(true)));
    seams.definitions = Some(Arc::new(Refuses(true)));
    let mut launched = part(seams, &kit, &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let before = daemon.memory.kinds();
    let mut launch = launch_body("Pick the apples.");
    launch["role"] = serde_json::json!("picker");
    for (route, session, body) in [
        ("sessions.launch", None, launch),
        ("sessions.prompt", Some(session), text(COUNT)),
    ] {
        let refused = daemon
            .ask(&launched, route, session, &body)
            .expect_err("a command whose text is refused is refused");
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert!(words.contains(WORDS), "{route}: {words}");
    }
    assert_eq!(daemon.memory.kinds(), before);
}

/// A placement that counts how often it is asked.
struct Counted {
    gives: Placements,
    asked: AtomicU8,
}

impl Placing for Counted {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.gives.place(asked, deciding)
    }
}

/// A placement that writes an event of its own, and places the launch or refuses it.
struct Writes {
    places: bool,
    asked: Mutex<Vec<ToPlace>>,
}

impl Placing for Writes {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        let mut read = false;
        deciding.view(&mut |_| read = true);
        assert!(read, "the seam reads what the writer holds");
        (self.asked.lock().expect("no test panicked")).push(asked.clone());
        // An event that stands in no run, as a budget that is reached does.
        let of = |seed, project| {
            let fields = EventFields {
                id: EventId::new(at(), [seed; RANDOM_BYTES]),
                at: at(),
                node: asked.node,
                source: Source::Hive,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: None,
                data: Data::BudgetReached(budget::Reached {
                    budget: budget::BudgetPlace::Project { project },
                    day: Some(budget::BudgetDay {
                        from: at(),
                        until: Timestamp::from_unix_millis(1_790_000_000_001).expect("a time"),
                    }),
                    cap: Money::from_micros(1).expect("an amount"),
                    unit: budget::BudgetUnit::Money,
                    spent: Money::from_micros(1).expect("an amount"),
                    unpriced: Count::ZERO,
                }),
            };
            Event::new(fields).expect("an event")
        };
        let events = vec![of(61, asked.body.project), of(62, asked.body.project)];
        if self.places {
            let placed = Placements(None).place(asked, deciding)?;
            Ok(Placed { events, ..placed })
        } else {
            Err(NotLaunched::because(WORDS).writing(events).into())
        }
    }
}

/// What the placement decided is in the append of the launch, before its record, and what it says of a refusal
/// is in the log alone. The seam is told the ids under which the launch is recorded.
#[test]
fn the_events_of_the_placement_stand_before_the_record_or_alone_where_it_refuses() {
    for places in [true, false] {
        let home = Home::new("launched-part-placed").expect("a folder");
        let daemon = Daemon::new(home.folder());
        let writes = Arc::new(Writes {
            places,
            asked: Mutex::default(),
        });
        let mut seams = every_seam(home.folder());
        seams.placement = Some(Arc::clone(&writes) as Arc<dyn Placing>);
        let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
        daemon.start(&mut launched);
        let body = launch_body("Pick the apples.");
        let launch = recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        // The part goes first, so that the launch does not begin.
        drop(launched);
        let store = StoreId::new(hive_core::clock::Draw::given(at(), [12; RANDOM_BYTES]));
        let mut counting = Counting(MemoryStore::new(store), Vec::new());
        let reader = counting.0.reader();
        let decided =
            decided(&mut counting, reader, |deciding| launch.record(deciding)).expect("a decision");
        let texts: Vec<serde_json::Value> = (events(&counting.0.reader()).iter())
            .map(|text| serde_json::from_str(text).expect("JSON"))
            .collect();
        let kinds: Vec<&str> = (texts.iter())
            .filter_map(|event| event["kind"].as_str())
            .collect();
        let of_the_placement = ["budget.reached", "budget.reached"];
        let asked = writes.asked.lock().expect("no test panicked").clone();
        let [asked] = &asked[..] else {
            panic!("the seam was asked {} times", asked.len());
        };
        assert!(asked.opens, "the launch opens its run");
        if !places {
            let Decided::Refused(answer) = decided else {
                panic!("a launch that the placement refuses is recorded");
            };
            assert!(String::from_utf8_lossy(&answer.body).contains(WORDS));
            assert_eq!(kinds, of_the_placement);
            continue;
        }
        let mut all = vec!["run.started", "run.defined", "agent.started"];
        all.extend(of_the_placement);
        all.push("session.launched");
        assert_eq!(kinds, all);
        assert_eq!(counting.1, [6], "it is one append");
        let record = &texts[5];
        assert_eq!(record["run"], serde_json::json!(asked.run));
        assert_eq!(record["agent"], serde_json::json!(asked.agent));
        assert_eq!(record["session"], serde_json::json!(asked.session));
    }
}

/// A placement by files that changed since the check of the launch, so often, and the definitions of the files by which it went
/// last.
struct ByItsFiles(AtomicUsize);

impl Placing for ByItsFiles {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Placements(None).place(asked, deciding)
    }
}

impl Runs for ByItsFiles {
    fn defined(&self, _: ProjectId) -> io::Result<run::Defined> {
        let version = format!("sha256:{:064x}", self.0.load(Ordering::SeqCst));
        let version = ExternalId::from_reported(&version).expect("a version");
        Ok(run::Defined {
            definitions: vec![run::Definition::Router {
                origin: run::DefinitionOrigin::Shipped {},
                version: DefinitionVersion::new(version),
            }],
        })
    }
}

/// The record of a run names the definitions by which its launch was placed, and not those that stood at the check of the
/// launch, or for the launch before it. A launch that joins a run records none.
#[test]
fn the_definitions_of_a_run_are_those_by_which_its_launch_was_placed() {
    let home = Home::new("launched-part-defined").expect("a folder");
    let daemon = Daemon::new(home.folder());
    let files = Arc::new(ByItsFiles(AtomicUsize::new(0)));
    let mut seams = every_seam(home.folder());
    seams.placement = Some(Arc::clone(&files) as Arc<dyn Placing>);
    seams.runs = Some(Arc::clone(&files) as Arc<dyn Runs>);
    let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let launches = [1, 2].map(|_| {
        recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
    });
    // The part goes first, so that no launch begins.
    drop(launched);
    let store = StoreId::new(hive_core::clock::Draw::given(at(), [12; RANDOM_BYTES]));
    let mut counting = Counting(MemoryStore::new(store), Vec::new());
    for launch in launches {
        let reader = counting.0.reader();
        decided(&mut counting, reader, |deciding| launch.record(deciding)).expect("a decision");
    }
    let named: Vec<serde_json::Value> = (events(&counting.0.reader()).iter())
        .map(|text| serde_json::from_str::<serde_json::Value>(text).expect("JSON"))
        .filter(|event| event["kind"] == "run.defined")
        .map(|event| event["data"]["definitions"][0]["version"].clone())
        .collect();
    let placed = [1, 2].map(|times| serde_json::json!(format!("sha256:{times:064x}")));
    assert_eq!(
        named, placed,
        "look at ToLaunch::placed in crates/hive/src/daemon/launched/commands.rs"
    );
}

/// A placement under budgets that leave the session this.
struct Leaves(Left);

impl Placing for Leaves {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        let placed = Placements(None).place(asked, deciding)?;
        let left = self.0.clone();
        Ok(Placed { left, ..placed })
    }
}

/// Every seam of a launch in `home`, under budgets that leave the session `left`.
fn under_a_budget(home: &Path, left: Left) -> LaunchSeams {
    LaunchSeams {
        placement: Some(Arc::new(Leaves(left))),
        ..every_seam(home)
    }
}

/// A session that a budget holds does not start as one that none holds: where nothing is left, or nobody knows
/// how much, its launch is refused in words that say it, and nothing is recorded.
#[test]
fn a_launch_under_a_budget_that_leaves_nothing_or_nobody_knows_what_is_refused() {
    let unknown = "The model of this launch has no price in the table.";
    for (left, says) in [
        (Left::Within(Money::ZERO), "has nothing left for it"),
        (Left::Unknown(unknown.into()), unknown),
    ] {
        let home = Home::new("launched-part-no-cap").expect("a folder");
        let daemon = Daemon::new(home.folder());
        let seams = under_a_budget(home.folder(), left);
        let mut launched = part(seams, home.folder(), &Arc::new(Taken::default()));
        daemon.start(&mut launched);
        let refused = daemon
            .ask(
                &launched,
                "sessions.launch",
                None,
                &launch_body("Pick the apples."),
            )
            .expect_err("a launch whose harness could not be told where to stop is refused");
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert_eq!(refused.status, 422, "{words}");
        assert!(words.contains(says), "{words}");
        assert_eq!(daemon.memory.kinds(), Vec::<String>::new());
        assert_eq!(launched.held(), []);
    }
}

/// The harness of a session that a budget holds stops it at what the budget had left. The session takes no
/// prompt from then on, and none after a restart of the daemon either, no failure is recorded of it, and a stop
/// ends it.
#[test]
fn a_session_that_has_spent_what_its_budget_left_it_takes_no_prompt_until_it_is_stopped() {
    let home = Home::new("launched-part-spent").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let request = |output| {
        Step::Request(Usage {
            input: 100,
            cache_read: 0,
            cache_write: 0,
            output,
            takes_ms: 1,
            model: None,
        })
    };
    // Two hundred micro-dollars in each turn, at the price of the fake harness.
    let mut steps = vec![Step::Start { resumed_from: None }];
    for _ in 0..3 {
        steps.extend([Step::Await(Awaited::FollowUp), request(20), Step::Stop]);
    }
    steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let left = Left::Within(Money::from_micros(300).expect("an amount"));
    let taken = Arc::new(Taken::default());
    let mut launched = part(under_a_budget(home.folder(), left), &kit, &taken);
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
    // How each turn ended, by the stream of the session.
    let ends = || {
        stream_lines(&folder)
            .iter()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter(|line| line["type"] == "result")
            .filter_map(|line| line["subtype"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let prompts = |part: &Launched| {
        let body = serde_json::json!({ "text": "Go on." });
        daemon.ask(part, "sessions.prompt", Some(session), &body)
    };
    daemon.within("the first turn ends", || ends() == ["success"]);
    // One that was asked for in time, and is recorded once the session has spent it all.
    let body = serde_json::json!({ "text": "Go on later." });
    let late = recording(&launched, "sessions.prompt", Some(session), &body)
        .unwrap_or_else(|answer| panic!("a prompt within the cap is refused: {}", answer.status));
    prompts(&launched)
        .unwrap_or_else(|answer| panic!("a prompt within the cap is refused: {}", answer.status));
    daemon.within("the second turn reaches the cap", || {
        ends() == ["success", "error_max_budget_usd"]
    });
    let said = format!("the session {session} has spent what its budget left it");
    daemon.within("the daemon's log says it", || {
        daemon.diagnosed().contains(&said)
    });
    daemon.within("it is kept", || folder.join(SPENT).exists());
    let refused = |part: &Launched, recorded_before: usize| {
        let refused = prompts(part).expect_err("a prompt to a session that does nothing more");
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert_eq!(refused.status, 422, "{words}");
        assert!(
            words.contains("has spent what its budget left it"),
            "{words}"
        );
        let recorded = recorded(&daemon, "session.prompted");
        assert_eq!(recorded, recorded_before, "{words}");
    };
    refused(&launched, 1);
    let decided = daemon.memory.run(|writing| late.record(writing));
    assert!(matches!(decided, Ok(Decided::Recorded { .. })));
    daemon.within("the late prompt is said as not sent", || {
        daemon.diagnosed().contains(&format!(
            "the prompt of the session {session} is not sent: the session has spent what its budget left it"
        ))
    });
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("it runs on", || again.held() == [session]);
    refused(&again, 2);
    assert_eq!(recorded(&daemon, "session.ended"), 0, "it has not failed");
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the part holds the stopped session no more", || {
        again.held().is_empty()
    });
    assert_eq!(recorded(&daemon, "session.ended"), 1);
    assert_eq!(
        ends(),
        ["success", "error_max_budget_usd"],
        "no prompt went in"
    );
    assert!(!replayed(&folder, "Go on later."));
    assert_eq!(
        daemon.diagnosed().matches(&said).count(),
        1,
        "it is said once"
    );
}

/// A port of the loopback address that refuses connections. The system gives it to nobody who asks for a free one, so it
/// is never that of another test, as one would be that a test bound and closed.
const CLOSED_PORT: u16 = 1;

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
    reach_left_at(folder, keeper, CLOSED_PORT);
}

/// Writes in `folder` the reach of a keeper of the id `keeper` at `port`.
fn reach_left_at(folder: &Path, keeper: u32, port: u16) {
    let reach = Reach {
        port,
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
        "a session whose keeper runs by its start is not held: look at keeper_is_gone in crates/hive/src/daemon/launched/part.rs"
    );
    assert!(
        folder.join(KEPT).exists() && folder.join(REACH).exists() && folder.join(TREE).exists(),
        "the session of a keeper that runs by its start is taken for gone: look at keeper_is_gone in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(
        taken.count(session),
        0,
        "the lines of a session whose keeper runs are given from its file"
    );
}

/// A process of the test that waits on its input, killed and reaped as this is dropped, whatever
/// the test asserts.
struct Waiting(std::process::Child);

impl Waiting {
    /// Its record, as the keeper of a harness writes it that has the times of `of`.
    fn record(&self, of: Record) -> Record {
        Record {
            harness: self.0.id(),
            start: start_of(self.0.id()),
            ..of
        }
    }

    fn runs(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A process of the test that waits on its input, as a harness that waits for its next prompt. On Linux and macOS it leads
/// a group, as a harness does.
fn waiting() -> Waiting {
    use std::process::{Command, Stdio};
    let mut command =
        Command::new(std::env::current_exe().expect("the path of the test executable"));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
        .args([HELPER, "--exact", "--ignored", ONE_THREAD])
        .env(ROLE, "keep")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Waiting(command.spawn().expect("a process of the test"))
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
    daemon.within("the part says why it ends nothing", || {
        daemon
            .diagnosed()
            .contains("created at another time than the harness")
    });
}

/// A clock of the daemon that moves an hour on at each reading, so that each pause of the part
/// ends after one slice of its wait, and that counts its readings: each pause of the part's thread
/// that takes the kept sessions up reads it twice, and so does each of the thread that hands their
/// keepers what they search by.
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
    /// Waits until the threads of the part paused eighteen more times, one as often as the other, and so
    /// the sessions were asked again at least five times.
    fn asked_again(&self, daemon: &Daemon) {
        let read = self.0.load(Ordering::SeqCst);
        daemon.within("the part asks again five times", || {
            self.0.load(Ordering::SeqCst) >= read + 36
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
    // What changes is said once: at a later start, a record of an earlier build while a process holds the id.
    drop(launched);
    let later = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &later);
    let mut holder = waiting();
    tree_left(
        &folder,
        &Record {
            harness: holder.0.id(),
            ..untold
        },
    );
    daemon.start(&mut launched);
    let earlier = "the record of an earlier build names by no start";
    daemon.within("the part says what changed", || {
        daemon.diagnosed().contains(earlier)
    });
    assert!(
        holder.runs(),
        "a process was ended by the id of a harness alone: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    clock.asked_again(&daemon);
    assert_eq!(
        daemon.diagnosed().matches(earlier).count(),
        1,
        "the part says the same of a session that it keeps at each ask"
    );
    assert!(
        holder.runs(),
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
        [taken.count(session), later.count(session)],
        [1, 1],
        "the lines of a session whose tree is not yet ended are given again: look at Attacher in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The variable that makes [`stalled_daemon`] run: the home of the daemon.
const STALLED_ROLE: &str = "HIVE_LAUNCHED_STALLED";

/// The variable that names the installed fake harness to [`stalled_daemon`].
const STALLED_KIT: &str = "HIVE_LAUNCHED_STALLED_KIT";

/// The name of [`stalled_daemon`] among the tests of the executable.
const STALLED: &str = "part::stalled_daemon";

/// The file of the home in which [`stalled_daemon`] writes the records of its commands, one text of
/// an event a line, once each is written.
const RECORDED: &str = "recorded.jsonl";

/// The texts of the prompts of [`stalled_daemon`] and of the turn after the restart.
const COUNT: &str = "Count the baskets.";
const CARRY: &str = "Carry them in.";

/// A writer of the daemon whose jobs never return: the part's thread, which waits for the writer
/// to keep what came before a command, waits there, and does no command.
struct Stalled;

impl Write for Stalled {
    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        loop {
            std::thread::park();
        }
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::new(Flight::default())
    }
}

/// A program of the test below: a daemon that takes up the four sessions of its home, records a
/// prompt for the first three, an interrupt for the first and a stop for the fourth, and does none
/// of them, as its writer never keeps what came before a command ([`Stalled`]); it writes the
/// records in [`RECORDED`] and waits to be killed. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn stalled_daemon() {
    let (Some(home), Some(kit)) = (
        std::env::var_os(STALLED_ROLE),
        std::env::var_os(STALLED_KIT),
    ) else {
        return;
    };
    let (home, kit) = (PathBuf::from(home), PathBuf::from(kit));
    SEED.store(SEED_APART, Ordering::SeqCst);
    let mut daemon = Daemon::new(&home);
    daemon.writer = Arc::new(Stalled);
    let taken = Arc::new(Taken::default());
    let mut part = part(every_seam(&home), &kit, &taken);
    daemon.start(&mut part);
    let sessions = part.held();
    assert_eq!(sessions.len(), 4, "the daemon holds the four sessions");
    for session in &sessions[..3] {
        daemon
            .ask(
                &part,
                "sessions.prompt",
                Some(*session),
                &serde_json::json!({ "text": COUNT }),
            )
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    }
    for (route, session) in [
        ("sessions.interrupt", sessions[0]),
        ("sessions.stop", sessions[3]),
    ] {
        daemon
            .ask(&part, route, Some(session), &serde_json::json!({}))
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    }
    let texts = events(
        &daemon
            .memory
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .written
            .reader(),
    );
    let mut lines = texts.join("\n");
    lines.push('\n');
    std::fs::write(home.join("recorded.part"), lines).expect("the records");
    std::fs::rename(home.join("recorded.part"), home.join(RECORDED)).expect("the records");
    loop {
        std::thread::park();
    }
}

/// How many times the stream of the session in `folder` replayed the prompt `text`: once for each
/// time it reached the harness.
fn replays(folder: &Path, text: &str) -> usize {
    stream_lines(folder)
        .iter()
        .filter(|line| {
            serde_json::from_str::<serde_json::Value>(line).is_ok_and(|value| {
                value["type"].as_str() == Some("user")
                    && value["message"]["content"].as_str() == Some(text)
            })
        })
        .count()
}

/// The script line of B32 in the window that a drop of the part cannot reach: the daemon, a
/// process of its own, is killed after it recorded a prompt for each of three launched sessions,
/// an interrupt for the first and a stop for a fourth, and before it did any of them. After its
/// restart each prompt reaches its session once and its turn goes on, the stop ends the fourth,
/// and the interrupt, which would cut a later turn, is not sent. The keeper of a session refuses a
/// prompt whose id it wrote, so that a prompt sent again after a restart reaches the harness once.
#[test]
fn the_commands_that_a_killed_daemon_recorded_and_did_not_do_are_done_once_after_its_restart_but_an_interrupt()
 {
    let home = Home::new("launched-part-taken-up").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(2));
    let first_taken = Arc::new(Taken::default());
    let mut first = part(every_seam(home.folder()), &kit, &first_taken);
    daemon.start(&mut first);
    for brief in [
        "Pick the apples.",
        "Pick the pears.",
        "Pick the plums.",
        "Pick the quinces.",
    ] {
        daemon
            .ask(&first, "sessions.launch", None, &launch_body(brief))
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    }
    daemon.within("the four sessions are launched", || first.held().len() == 4);
    let sessions = first.held();
    let folders = kept_folders(home.folder());
    for (session, folder) in &folders {
        daemon.within("each session takes its brief", || {
            first_taken.count(*session) > 0 && !prompts_taken(folder).is_empty()
        });
    }
    drop(first);
    let folder = |at: usize| folders[&sessions[at]].clone();

    // The daemon that records the commands, killed as a process before it did any.
    let mut stalled = std::process::Command::new(
        std::env::current_exe().expect("the path of the test executable"),
    )
    .args([STALLED, "--exact", "--ignored", "--nocapture"])
    .env(STALLED_ROLE, home.folder())
    .env(STALLED_KIT, &kit)
    .stdin(std::process::Stdio::null())
    .spawn()
    .expect("the daemon starts");
    daemon.within("the daemon records its commands", || {
        let ended = stalled.try_wait().ok().flatten();
        assert!(ended.is_none(), "the daemon ended by itself: {ended:?}");
        home.folder().join(RECORDED).exists()
    });
    stalled.kill().expect("the daemon is killed");
    let _ = stalled.wait();
    let recorded: Vec<String> = std::fs::read_to_string(home.folder().join(RECORDED))
        .expect("the records")
        .lines()
        .map(str::to_owned)
        .collect();
    for at in 0..3 {
        assert_eq!(
            replays(&folder(at), COUNT),
            0,
            "a prompt reached its session before the kill, so the test holds nothing of the window between the record and the send"
        );
        let kept = std::fs::read_dir(folder(at).join(PENDING))
            .map(Iterator::count)
            .unwrap_or(0);
        assert_eq!(
            kept, 1,
            "the prompt is not kept for the next start before its record is written: look at record in crates/hive/src/daemon/launched/commands.rs"
        );
    }
    assert!(
        folder(3).join(REACH).exists(),
        "the fourth session ended before the restart"
    );

    // A command kept whose record the log does not hold, as one whose daemon was killed before
    // its record was written: it does nothing at the restart.
    let unrecorded = Pending::Prompt {
        event: EventId::new(at(), [3; RANDOM_BYTES]),
        text: "Drop the ladder.".into(),
        prompt: ExternalId::from_reported("0d6b4ff2-7c1e-4b3a-9f0e-5a2c8d7e1b64").expect("an id"),
        person: true,
    };
    let unrecorded_file = folder(1)
        .join(PENDING)
        .join("00000000000000000000-unrecorded.json");
    std::fs::write(
        &unrecorded_file,
        serde_json::to_vec(&unrecorded).expect("a command kept"),
    )
    .expect("the command kept");

    // The restart, over the log that holds what the killed daemon recorded.
    daemon
        .memory
        .run(|writing| writing.writer().append(recorded.clone()))
        .expect("the records are kept");
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    for at in 0..3 {
        daemon.within(
            "each prompt that the killed daemon recorded reaches its session",
            || replays(&folder(at), COUNT) == 1,
        );
    }
    daemon.within(
        "the stop that the killed daemon recorded ends its session",
        || !folder(3).join(REACH).exists() && !again.held().contains(&sessions[3]),
    );
    for at in 0..4 {
        daemon.within(
            "a command done, or whose record the log does not hold, is no longer kept",
            || {
                std::fs::read_dir(folder(at).join(PENDING))
                    .map_or(true, |mut read| read.next().is_none())
            },
        );
    }

    // The keeper refuses the prompt of an id that it wrote.
    let prompted: serde_json::Value = recorded
        .iter()
        .filter_map(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .find(|value| {
            value["kind"].as_str() == Some("session.prompted")
                && value["session"].as_str() == Some(&sessions[0].to_string())
        })
        .expect("the record of the first session's prompt");
    let id = ExternalId::from_reported(prompted["data"]["prompt"].as_str().expect("its id"))
        .expect("an id");
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        vec![
            HELPER.into(),
            "--exact".into(),
            "--ignored".into(),
            ONE_THREAD.into(),
        ],
        Arc::new(SystemClock),
        Diagnostics::new().0,
    );
    let again_sent = spawn.send(
        folder(0).to_str().expect("a folder of text"),
        &hive_claude::steer::prompt(COUNT, Some(&id)),
    );
    assert!(
        again_sent.is_err(),
        "the keeper wrote a prompt whose id it wrote before: look at send in crates/hive/src/daemon/launched/keeper.rs"
    );

    for session in &sessions[..3] {
        daemon
            .ask(
                &again,
                "sessions.prompt",
                Some(*session),
                &serde_json::json!({ "text": CARRY }),
            )
            .unwrap_or_else(|answer| {
                panic!("the prompt after the restart is refused: {}", answer.status)
            });
    }
    for at in 0..3 {
        let folder = folder(at);
        daemon.within("each session goes on to its end", || {
            !folder.join(REACH).exists()
        });
        assert_eq!(
            (replays(&folder, COUNT), replays(&folder, CARRY)),
            (1, 1),
            "a session did not take each prompt once"
        );
    }
    assert_eq!(
        replays(&folder(1), "Drop the ladder."),
        0,
        "a command kept whose record the log does not hold was done"
    );
    assert!(
        !answered_interrupt(&folder(0)),
        "the interrupt that the killed daemon recorded was sent after the restart, where it would cut a later turn"
    );
}

/// A daemon that stops in order stops the part first and lets the writer end its jobs, so the
/// record of a prompt may be written once the part is stopped: the prompt is done after the
/// restart, as one that a killed daemon recorded.
#[test]
fn a_prompt_recorded_once_the_part_stopped_reaches_its_session_after_the_restart() {
    let home = Home::new("launched-part-stopped").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    let prompt = recording(
        &launched,
        "sessions.prompt",
        Some(session),
        &serde_json::json!({ "text": COUNT }),
    )
    .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    drop(launched);
    daemon
        .memory
        .run(|writing| prompt.record(writing))
        .expect("the record is written");
    assert_eq!(
        replays(&folder, COUNT),
        0,
        "a part that stopped sent a prompt"
    );
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the session takes the prompt and ends", || {
        !folder.join(REACH).exists()
    });
    assert_eq!(
        replays(&folder, COUNT),
        1,
        "the session did not take the prompt once: look at record in crates/hive/src/daemon/launched/commands.rs"
    );
}

/// The intake, which takes nothing of the session `closed` until the test opens it: a store that is
/// slow to keep what the session wrote.
struct Gated {
    taken: Arc<Taken>,
    closed: SessionId,
    open: AtomicBool,
    /// How many lines were handed so far, those that wait among them.
    handed: AtomicUsize,
}

impl Intake for Gated {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        self.handed.fetch_add(1, Ordering::SeqCst);
        let (_open, pause) = mpsc::channel::<()>();
        while session == self.closed && !self.open.load(Ordering::SeqCst) {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        self.taken.take(session, observed)
    }
}

/// The part over the seams of the home, whose intake is `intake`, and which tries a command of a
/// keeper that does not answer for `act_most` milliseconds.
fn part_into(home: &Path, kit: &Path, intake: Arc<dyn Intake>, act_most: u64) -> Launched {
    part_with(
        every_seam(home),
        intake,
        Keeper {
            act_most,
            ..helper(kit, 600)
        },
    )
}

/// The daemon's spawn as the tests ask a keeper past the part.
fn past_the_part() -> KeeperSpawn {
    KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        vec![
            HELPER.into(),
            "--exact".into(),
            "--ignored".into(),
            ONE_THREAD.into(),
        ],
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
}

/// Keeps a command of `route` for the session `session` as a daemon does that is killed between its
/// record and its act: checked while the part `before` ran, and recorded once it is gone.
fn left_kept(daemon: &Daemon, before: Launched, asked: &[(&str, SessionId, serde_json::Value)]) {
    let recordings: Vec<Recording> = asked
        .iter()
        .map(|(route, session, body)| {
            recording(&before, route, Some(*session), body)
                .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status))
        })
        .collect();
    drop(before);
    for recording in recordings {
        daemon
            .memory
            .run(|writing| recording.record(writing))
            .expect("the record is written");
    }
}

/// How many commands are kept in `folder`.
fn left_pending(folder: &Path) -> usize {
    std::fs::read_dir(folder.join(PENDING)).map_or(0, Iterator::count)
}

/// The prompts that the session in `folder` took, in the order in which it took them.
fn prompts_taken(folder: &Path) -> Vec<String> {
    stream_lines(folder)
        .iter()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|value| value["type"].as_str() == Some("user"))
        .filter_map(|value| value["message"]["content"].as_str().map(str::to_owned))
        .collect()
}

fn text(text: &str) -> serde_json::Value {
    serde_json::json!({ "text": text })
}

/// A session that is stopped is held, and kept for the next start, until the intake took each line
/// of its stream: that of a stop kept before a kill, whose session ended or took a turn while no
/// daemon ran, and that of a stop of the running part.
#[test]
fn a_stopped_session_is_let_go_only_once_each_line_of_its_stream_is_taken() {
    for (ends, kept_before) in [(true, true), (false, true), (false, false)] {
        let home = Home::new("launched-part-stop-whole").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) =
            one_session(&home, &kit, turns(if ends { 1 } else { 3 }));
        let stop = ("sessions.stop", session, serde_json::json!({}));
        if kept_before {
            left_kept(&daemon, launched, std::slice::from_ref(&stop));
        } else {
            drop(launched);
        }
        // The turn that no daemon takes.
        past_the_part()
            .send(
                folder.to_str().expect("a folder of text"),
                &hive_claude::steer::prompt(CARRY, None),
            )
            .expect("the session takes a turn");
        daemon.within("the session takes the turn", || replayed(&folder, CARRY));
        if ends {
            daemon.within("the session ends", || !folder.join(REACH).exists());
        }
        let taken = Arc::new(Taken::default());
        let intake = Arc::new(Gated {
            taken: Arc::clone(&taken),
            closed: session,
            open: AtomicBool::new(false),
            handed: AtomicUsize::new(0),
        });
        let mut again = part_into(
            home.folder(),
            &kit,
            Arc::clone(&intake) as Arc<dyn Intake>,
            60_000,
        );
        daemon.start(&mut again);
        if !kept_before {
            daemon
                .ask(&again, stop.0, Some(session), &stop.2)
                .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
        }
        daemon.within("the session is stopped", || !folder.join(REACH).exists());
        // Longer than a stop that waits for nothing takes to let the session go.
        let (_open, pause) = mpsc::channel::<()>();
        let _ = pause.recv_timeout(Duration::from_millis(1_500));
        assert!(
            again.held() == [session] && folder.join(KEPT).exists() && left_pending(&folder) == 1,
            "the session is let go with lines of its stream untaken: look at stop in crates/hive/src/daemon/launched/part.rs"
        );
        // It is held for its lines alone, and no word of them is one of a process that rests.
        assert_eq!(again.rests().busy(session), Some(Busy::Unheld));
        intake.open.store(true, Ordering::SeqCst);
        daemon.within("the session is let go", || again.held().is_empty());
        // A line may be taken twice: the stop reads the stream itself where the part has not taken
        // the session up again yet, and the take-up then reads it too. The store takes each once.
        assert_eq!(
            taken.by_one(session),
            stream_lines(&folder).len(),
            "no reader gave each line of the stream: look at stop in crates/hive/src/daemon/launched/part.rs"
        );
        daemon.within("the stop is kept no more", || {
            left_pending(&folder) == 0 && !folder.join(KEPT).exists()
        });
    }
}

/// Two prompts kept for one session reach it in the order in which they were recorded, and so do as
/// many as take more than one digit to count.
#[test]
fn the_commands_kept_for_one_session_are_done_in_their_order() {
    let home = Home::new("launched-part-order").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(12));
    let rows: Vec<String> = (0..11).map(|row| format!("Row {row}.")).collect();
    let asked: Vec<_> = rows
        .iter()
        .map(|row| ("sessions.prompt", session, text(row)))
        .collect();
    left_kept(&daemon, launched, &asked);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("each prompt reaches the session", || {
        prompts_taken(&folder).len() > rows.len()
    });
    assert_eq!(
        prompts_taken(&folder)[1..],
        rows,
        "the prompts reached the session in another order: look at Worker::step and pending_in in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The writer of the store, which tells nothing while its queue is full.
struct Full {
    memory: Arc<Memory>,
    full: AtomicBool,
}

impl Write for Full {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if self.full.load(Ordering::SeqCst) {
            return Err(NotWritten::Busy(hive::daemon::keep::Busy::Full));
        }
        self.memory.write(job)
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::new(Flight::default())
    }
}

/// While the writer does not tell whether a record is kept, its command and those after it wait, and
/// stay kept for the next start; then they are done in their order.
#[test]
fn the_commands_of_a_session_wait_in_their_order_while_the_writer_is_full() {
    let home = Home::new("launched-part-full").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
    drop(launched);
    let full = Arc::new(Full {
        memory: Arc::clone(&daemon.memory),
        full: AtomicBool::new(true),
    });
    daemon.writer = Arc::clone(&full) as Arc<dyn Write>;
    let taken = Arc::new(Taken::default());
    let start = || {
        let mut part = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut part);
        part
    };
    let again = start();
    for row in ["First.", "Second.", "Third."] {
        daemon
            .ask(&again, "sessions.prompt", Some(session), &text(row))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    }
    daemon.within("the part says that it waits", || {
        daemon.diagnosed().contains("is not known yet")
    });
    drop(again);
    assert_eq!(
        (left_pending(&folder), prompts_taken(&folder).len()),
        (3, 1),
        "a command whose record is not known to be kept was sent or dropped: look at Worker::step in crates/hive/src/daemon/launched/part.rs"
    );
    let _again = start();
    daemon.within("the part asks again", || {
        daemon.diagnosed().matches("is not known yet").count() >= 2
    });
    full.full.store(false, Ordering::SeqCst);
    daemon.within("each prompt reaches the session", || {
        prompts_taken(&folder).len() == 4
    });
    assert_eq!(prompts_taken(&folder)[1..], ["First.", "Second.", "Third."]);
    daemon.within("no command is kept any more", || left_pending(&folder) == 0);
}

/// A stop goes ahead of the prompts of its session that are not sent, which are said and kept no
/// more, and reaches the session that it was given for: the other session runs on and takes its
/// prompt.
#[test]
fn a_stop_goes_ahead_of_the_prompts_not_yet_sent_and_ends_its_own_session_alone() {
    let home = Home::new("launched-part-stop-ahead").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    let other = daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the pears."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    daemon.within("the other session is launched", || {
        launched.held().len() == 2
    });
    let other_folder = kept_folders(home.folder())
        .remove(&other)
        .expect("the other session is kept");
    daemon.within("the other session takes its brief", || {
        !prompts_taken(&other_folder).is_empty()
    });
    left_kept(
        &daemon,
        launched,
        &[
            ("sessions.prompt", session, text(COUNT)),
            ("sessions.prompt", other, text(COUNT)),
            ("sessions.stop", session, serde_json::json!({})),
        ],
    );
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the session is stopped", || again.held() == [other]);
    daemon.within("the other session takes its prompt", || {
        replayed(&other_folder, COUNT)
    });
    assert!(
        other_folder.join(REACH).exists(),
        "the stop ended another session"
    );
    assert!(
        !replayed(&folder, COUNT),
        "a prompt was sent ahead of the stop: look at Worker::step in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the prompt is said as not sent, and kept no more", || {
        daemon.diagnosed().contains("the session is stopped first") && left_pending(&folder) == 0
    });
}

/// A prompt kept for a session that ended while no daemon ran is said as not sent and kept no more,
/// whether the part forgot the session first or an earlier daemon let it go.
#[test]
fn a_prompt_kept_for_a_session_that_ended_is_said_as_not_sent() {
    for let_go in [false, true] {
        let home = Home::new("launched-part-prompt-ended").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        left_kept(
            &daemon,
            launched,
            &[("sessions.prompt", session, text(COUNT))],
        );
        past_the_part()
            .send(
                folder.to_str().expect("a folder of text"),
                &hive_claude::steer::prompt(CARRY, None),
            )
            .expect("the session takes its last turn");
        daemon.within("the session ends", || !folder.join(REACH).exists());
        if let_go {
            std::fs::remove_file(folder.join(KEPT)).expect("an earlier daemon let it go");
        }
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut again);
        daemon.within("the prompt is kept no more", || left_pending(&folder) == 0);
        daemon.within("the prompt is said as not sent", || {
            daemon.diagnosed().contains("is not sent: ")
        });
    }
}

/// Puts a port that closes each connection unanswered, as a keeper whose places are all taken, in
/// the place of the keeper of the session in `folder`, and gives the bytes of the keeper's own
/// reach.
fn busy_keeper(folder: &Path) -> Vec<u8> {
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let mut reach: serde_json::Value = serde_json::from_slice(&own).expect("the reach reads");
    reach["port"] = serde_json::json!(listener.local_addr().expect("the port's address").port());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(WAIT));
            let _ = BufReader::new(&stream).read_line(&mut String::new());
        }
    });
    std::fs::write(folder.join(REACH), reach.to_string()).expect("the reach");
    own
}

/// Has the record of the tree in `folder` name another start of the harness, as where the harness ended and the system
/// gave its id again, and no start of the keeper: a part that starts after it takes the harness for gone, and gives a stop
/// that no keeper takes up at its bound, since it ends no keeper by an id alone.
fn harness_seems_gone(folder: &Path) {
    let bytes = std::fs::read(folder.join(TREE)).expect("the record of its tree");
    let record: Record = serde_json::from_slice(&bytes).expect("the record reads");
    let start = record.start.map(|start| start.wrapping_add(1));
    let record = Record {
        start,
        keeper_start: None,
        ..record
    };
    tree_left(folder, &record);
}

/// The daemon asks the keeper of a session what a command left behind in it, and where the keeper is not there or
/// does not answer it says why, never that there is nothing.
#[test]
fn the_keeper_of_a_session_says_what_was_left_behind_in_it() {
    let home = Home::new("launched-part-left").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let orphans = Orphans::of(&kit);
    let mut steps = turns(3);
    steps.insert(1, Step::Orphan { new_session: false });
    let (daemon, part, session, folder) = one_session(&home, &kit, steps);
    the_orphan(&orphans);
    assert_eq!(part.commands().left_behind(session), Ok(1));
    let other = SessionId::new(at(), [9; RANDOM_BYTES]);
    let of_nobody = part.commands().left_behind(other);
    assert!(of_nobody.is_err_and(|why| why.contains("does not hold")));
    let own = busy_keeper(&folder);
    assert!(part.commands().left_behind(session).is_err());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    assert_eq!(part.commands().left_behind(session), Ok(1));
    drop((daemon, part));
}

/// A command of a session whose keeper does not answer is tried again until it does: the prompt
/// reaches the session, and the stop ends it. The commands of another session do not wait for it.
#[test]
fn a_command_that_the_keeper_does_not_answer_is_tried_again_until_it_does() {
    for route in ["sessions.prompt", "sessions.stop"] {
        let home = Home::new("launched-part-busy").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        let body = if route == "sessions.prompt" {
            text(COUNT)
        } else {
            serde_json::json!({})
        };
        left_kept(&daemon, launched, &[(route, session, body)]);
        let own = busy_keeper(&folder);
        let taken = Arc::new(Taken::default());
        let mut again = part_into(home.folder(), &kit, taken, 60_000);
        daemon.start(&mut again);
        daemon.within("the part says that the command is not done yet", || {
            daemon.diagnosed().contains("; it is tried again")
        });
        assert_eq!(
            left_pending(&folder),
            1,
            "a command that nothing answered is dropped: look at Worker::step in crates/hive/src/daemon/launched/part.rs"
        );
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        daemon.within("the command is done", || {
            if route == "sessions.prompt" {
                replays(&folder, COUNT) == 1
            } else {
                again.held().is_empty() && !folder.join(REACH).exists()
            }
        });
        daemon.within("the command is kept no more", || left_pending(&folder) == 0);
    }
}

/// A keeper that never answers is asked up to the bound: the prompt is then given up with words and
/// kept no more, and the stop of a session whose harness is gone is said and left to the next start.
#[test]
fn a_command_that_no_keeper_answers_within_the_bound_is_given_up_with_words() {
    for (route, words, left) in [
        ("sessions.prompt", "is given up", 0),
        ("sessions.stop", "is left to the next start", 1),
    ] {
        let home = Home::new("launched-part-bound").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        let body = if left == 0 {
            text(COUNT)
        } else {
            serde_json::json!({})
        };
        left_kept(&daemon, launched, &[(route, session, body)]);
        let own = busy_keeper(&folder);
        harness_seems_gone(&folder);
        let taken = Arc::new(Taken::default());
        let mut again = part_into(home.folder(), &kit, taken, 1_500);
        daemon.start(&mut again);
        daemon.within("the command is given up with words", || {
            daemon.diagnosed().contains(words)
        });
        daemon.within("a prompt given up is kept no more", || {
            left_pending(&folder) == left
        });
        assert_eq!(again.held(), [session], "a session that runs is let go");
        // The keeper's own reach, by which the end of the test ends its session.
        std::fs::write(folder.join(REACH), own).expect("the reach");
    }
}

/// A command kept that does not read, as one that another build wrote, is said, and its file is left.
#[test]
fn a_kept_command_that_does_not_read_is_said_and_left() {
    let home = Home::new("launched-part-unread").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    left_kept(
        &daemon,
        launched,
        &[("sessions.prompt", session, text(COUNT))],
    );
    let unread = folder
        .join(PENDING)
        .join("00000000000000000000-another-build.json");
    std::fs::write(&unread, b"{\"act\":\"dance\"}").expect("the file");
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the prompt after it reaches the session", || {
        replayed(&folder, COUNT) && left_pending(&folder) == 1
    });
    assert!(
        unread.exists(),
        "a command that does not read is removed: look at pending_in in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the part says that the command does not read", || {
        daemon.diagnosed().contains("does not read")
    });
    assert!(
        !daemon.diagnosed().contains("dance"),
        "the log quotes a value of a file that does not read: look at unread in crates/hive/src/daemon/launched/mod.rs"
    );
}

/// A kept launch and the record of a session that do not read are said with no word of them, and
/// both are left.
#[test]
fn a_kept_launch_and_a_record_that_do_not_read_are_said_with_no_word_of_them() {
    let home = Home::new("launched-part-odd").expect("a folder");
    let session = home.folder().join(SESSIONS).join("one");
    let (record, launch) = (session.join(KEPT), home.folder().join(LAUNCHING));
    std::fs::create_dir_all(&session).expect("the folder of a session");
    std::fs::create_dir_all(&launch).expect("the folder of the launches");
    let launch = launch.join("odd.json");
    for file in [&record, &launch] {
        std::fs::write(file, r#"{"damson":1}"#).expect("a file that does not read");
    }
    let daemon = Daemon::new(home.folder());
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the part says that both do not read", || {
        daemon.diagnosed().matches("does not read").count() == 2
    });
    assert!(
        !daemon.diagnosed().contains("damson"),
        "the log quotes a word of a file that does not read: look at unread in crates/hive/src/daemon/launched/mod.rs"
    );
    assert!(record.exists() && launch.exists());
}

/// The writer of a store that keeps nothing.
struct Refusing(MemoryStore);

impl Writer for Refusing {
    fn store(&self) -> StoreId {
        self.0.store()
    }

    fn append(
        &mut self,
        _: Vec<String>,
    ) -> Result<Vec<hive_store::contract::Appended>, hive_store::contract::StoreError> {
        Err(hive_store::contract::StoreError::new("the disk is full"))
    }

    fn claim(
        &mut self,
        _: ProjectId,
        _: &hive_core::name::RunName,
        _: RunId,
    ) -> Result<hive_store::contract::Claim, hive_store::contract::StoreError> {
        Err(hive_store::contract::StoreError::new("the disk is full"))
    }
}

/// A command whose record the store did not write is kept no more, so that no start does it.
#[test]
fn a_command_whose_record_is_not_written_is_not_kept() {
    let home = Home::new("launched-part-unwritten").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (_daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    let prompt = recording(&launched, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    let mut refusing = Refusing(MemoryStore::new(StoreId::new(
        hive_core::clock::Draw::given(at(), [21; RANDOM_BYTES]),
    )));
    let reader = refusing.0.reader();
    assert!(decided(&mut refusing, reader, |deciding| prompt.record(deciding)).is_err());
    assert_eq!(
        left_pending(&folder),
        0,
        "a command whose record is not written is kept: look at record in crates/hive/src/daemon/launched/commands.rs"
    );
}

/// Starts a part over a home whose session was stopped and ended with a turn that no daemon took,
/// and shuts it while its readers wait in the intake: what they were not given since is taken at the
/// next start, since the part that shut lets nothing go.
#[test]
fn a_part_shut_while_a_stop_takes_the_stream_leaves_the_session_to_the_next_start() {
    let home = Home::new("launched-part-stop-shut").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    left_kept(
        &daemon,
        launched,
        &[("sessions.stop", session, serde_json::json!({}))],
    );
    last_turn(&daemon, &folder);
    let intake = Arc::new(Gated {
        taken: Arc::new(Taken::default()),
        closed: session,
        open: AtomicBool::new(false),
        handed: AtomicUsize::new(0),
    });
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stop and the take-up both read the stream", || {
        intake.handed.load(Ordering::SeqCst) == 2
    });
    let commands = again.commands();
    let stopping = std::thread::spawn(move || drop(again));
    daemon.within("the part is shut", || {
        asked_of(
            &commands,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .is_err()
    });
    intake.open.store(true, Ordering::SeqCst);
    stopping.join().expect("the part stops");
    assert!(
        folder.join(KEPT).exists() && left_pending(&folder) == 1,
        "a part that shut let the session go with lines untaken: look at stop in crates/hive/src/daemon/launched/part.rs"
    );
    let taken = Arc::new(Taken::default());
    let mut last = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut last);
    daemon.within("the session is let go", || {
        last.held().is_empty() && left_pending(&folder) == 0
    });
    assert_eq!(taken.by_one(session), stream_lines(&folder).len());
}

/// Gives the session in `folder` its last turn while no daemon runs, and waits until it ended.
fn last_turn(daemon: &Daemon, folder: &Path) {
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(CARRY, None),
        )
        .expect("the session takes its last turn");
    daemon.within("the session ends", || !folder.join(REACH).exists());
}

/// A port in the place of a keeper's, which passes each connection on to the keeper until the test
/// cuts it, and then closes those that it holds and each new one unanswered.
struct Relay {
    /// The keeper's own reach.
    own: Vec<u8>,
    cut: Arc<AtomicBool>,
    held: Arc<Mutex<Vec<Arc<TcpStream>>>>,
}

impl Relay {
    fn before(folder: &Path) -> Self {
        let (listener, own) = in_the_place_of(folder);
        let reach: Reach = serde_json::from_slice(&own).expect("the reach reads");
        let cut = Arc::new(AtomicBool::new(false));
        let held = Arc::new(Mutex::new(Vec::new()));
        let (cuts, holds) = (Arc::clone(&cut), Arc::clone(&held));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(WAIT));
                if cuts.load(Ordering::SeqCst) {
                    let _ = BufReader::new(&stream).read_line(&mut String::new());
                    continue;
                }
                let _ = stream.set_read_timeout(None);
                let stream = Arc::new(stream);
                let keeper = Arc::new(
                    TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port))
                        .expect("the keeper's port"),
                );
                for (from, to) in [(&stream, &keeper), (&keeper, &stream)] {
                    let (from, to) = (Arc::clone(from), Arc::clone(to));
                    std::thread::spawn(move || {
                        let _ = io::copy(&mut &*from, &mut &*to);
                        let _ = to.shutdown(Shutdown::Both);
                    });
                }
                holds
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend([stream, keeper]);
            }
        });
        Self { own, cut, held }
    }

    fn cut(&self) {
        self.cut.store(true, Ordering::SeqCst);
        for stream in &*self.held.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

/// Puts a port of the test in the place of the keeper's of the session in `folder`, and gives it
/// with the bytes of the keeper's own reach.
fn in_the_place_of(folder: &Path) -> (TcpListener, Vec<u8>) {
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let mut reach: serde_json::Value = serde_json::from_slice(&own).expect("the reach reads");
    reach["port"] = serde_json::json!(listener.local_addr().expect("the port's address").port());
    std::fs::write(folder.join(REACH), reach.to_string()).expect("the reach");
    (listener, own)
}

/// A follower that gave a stream up before its end did not give it whole: a stop reads the stream
/// itself before it lets the session go, with the turn that the follower missed.
#[test]
fn a_stop_reads_the_stream_that_its_follower_gave_up() {
    let home = Home::new("launched-part-given-up").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let relay = Relay::before(&folder);
    let taken = Arc::new(Taken::default());
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&taken) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stream is followed", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    relay.cut();
    daemon.within("the follower gives up", || {
        daemon.diagnosed().contains("follows the launched session")
    });
    std::fs::write(folder.join(REACH), &relay.own).expect("the reach");
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(CARRY, None),
        )
        .expect("the session takes a turn");
    daemon.within("the session takes the turn", || replayed(&folder, CARRY));
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the session is let go", || again.held().is_empty());
    assert_eq!(
        taken.by_one(session),
        stream_lines(&folder).len(),
        "the turn that the follower missed is lost: look at stop in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The prompt whose file `path` holds it: its id.
fn prompt_in(path: &Path) -> ExternalId {
    match serde_json::from_slice(&std::fs::read(path).expect("the file")).expect("it reads") {
        Pending::Prompt { prompt, .. } => prompt,
        Pending::Stop { .. } | Pending::TakenBack { .. } | Pending::GivenUp { .. } => {
            panic!("a stop in the place of a prompt")
        }
    }
}

/// The files of the commands kept in `folder`, in their order.
fn pending_files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder.join(PENDING))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    files.sort();
    files
}

/// A prompt that a killed daemon sent and still kept counts as sent once the keeper says that it
/// wrote its id: it reaches the harness once, and the prompt after it does not wait.
#[test]
fn a_prompt_sent_before_the_kill_is_done_and_holds_back_none_after_it() {
    let home = Home::new("launched-part-sent").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    left_kept(
        &daemon,
        launched,
        &[
            ("sessions.prompt", session, text(COUNT)),
            ("sessions.prompt", session, text(CARRY)),
        ],
    );
    let first = prompt_in(&pending_files(&folder)[0]);
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(COUNT, Some(&first)),
        )
        .expect("the prompt is sent before the kill");
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the prompt after it reaches the session", || {
        replays(&folder, CARRY) == 1 && left_pending(&folder) == 0
    });
    assert_eq!(replays(&folder, COUNT), 1);
}

/// The part says with which version it launched a session and in which tree it stands, by the
/// harness's own id of it, while it holds the session and again after a restart, and says nothing of
/// any other.
#[test]
fn the_part_says_the_version_and_the_tree_of_the_sessions_that_it_holds_alone() {
    let home = Home::new("launched-part-version").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    let kept: hive::daemon::launched::part::Kept =
        serde_json::from_slice(&std::fs::read(folder.join(KEPT)).expect("what is kept"))
            .expect("it reads");
    let reach: serde_json::Value = serde_json::from_str(&kept.reach).expect("the reach reads");
    let named = reach["session"].as_str().expect("the harness's id");
    let version = HarnessVersion::from_reported(VERSION).ok();
    let tree = Some(hive_adapter::Tree::new(kept.run, kept.agent, session));
    let versions = launched.versions();
    assert_eq!(versions.of(HARNESS, named), version);
    assert_eq!(versions.tree(HARNESS, named), tree);
    assert_eq!(versions.of("orchard", named), None, "another harness");
    assert_eq!(versions.tree("orchard", named), None, "another harness");
    let another = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
    assert_eq!(versions.of(HARNESS, another), None, "another session");
    assert_eq!(versions.tree(HARNESS, another), None, "another session");

    left_kept(&daemon, launched, &[]);
    assert_eq!(versions.of(HARNESS, named), None, "the part does not run");
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    assert_eq!(again.versions().of(HARNESS, named), version);
    assert_eq!(again.versions().tree(HARNESS, named), tree);

    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the part holds the stopped session no more", || {
        again.held().is_empty()
    });
    assert_eq!(again.versions().of(HARNESS, named), None, "it ended");
}

/// The clock of the system, ahead of it by these milliseconds.
#[derive(Default)]
struct Ahead(AtomicU64);

impl Clock for Ahead {
    fn now(&self) -> Timestamp {
        let ahead = hive_core::time::Duration::from_millis(self.0.load(Ordering::SeqCst));
        let now = SystemClock.now().checked_add(ahead.expect("a duration"));
        now.expect("a time")
    }
}

/// A session of the part rests by the word of its harness, and so after a restart of the daemon, once its stream was read
/// again. The stand-in plays what the harness does: a hook that runs on behind the end of a turn and wakes the agent, an
/// `idle` before the `result` of its turn and one that comes twice, a worker in the background, beside which no `idle`
/// comes, and a command, beside which one does and whose end may wake the agent. Where nothing follows such an end the
/// session rests after a while by the clock of the daemon. One of a version that nobody saw say it never rests, and
/// neither does one that the part does not hold.
#[test]
fn a_session_rests_by_the_word_of_its_harness() {
    let home = Home::new("launched-part-rests").expect("a folder");
    for (name, version) in [("said", SAYS[0]), ("unsaid", VERSION)] {
        let home = home.folder().join(name);
        let _ends = Ends(home.clone());
        let kit = installed(&home);
        Installed::at(kit.clone())
            .install(Some(version))
            .expect("the harness of this version");
        let call = |id: &str, tool: &str, input: &str| Step::Tool {
            id: id.into(),
            name: tool.into(),
            input: input.into(),
            takes_ms: 0,
            ends: ToolEnd::Result {
                text: "Done.".into(),
            },
        };
        let hook = |id: &str, exit| Step::Hook {
            id: id.into(),
            point: "Stop".into(),
            exit,
        };
        let on = r#"{"run_in_background":true}"#;
        let steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            // Hive's own hook before a call, by which the stream shows that it tells of hooks.
            call("call-1", "Bash", r#"{"command":"ls"}"#),
            Step::State(State::Idle),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            hook("hook-1", None),
            Step::Stop,
            // The hook for which the turn did not wait wakes the session, which goes on by itself.
            hook("hook-1", Some(2)),
            Step::Prompt {
                text: "Look at it once more.".into(),
                nobody: true,
            },
            hook("hook-2", None),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            hook("hook-2", Some(0)),
            Step::Stop,
            Step::State(State::Idle),
            Step::Await(Awaited::FollowUp),
            call("call-2", "Agent", on),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::Over {
                id: "call-2".into(),
            },
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            call("call-3", "Bash", on),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::Stop,
            Step::Over {
                id: "call-3".into(),
            },
            Step::Await(Awaited::FollowUp),
            hook("hook-3", None),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ];
        let clock = Arc::new(Ahead::default());
        let mut daemon = Daemon::new(&home).with_kit(&kit, steps);
        daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let (daemon, launched, session, folder) = one_session_of(daemon, &home, &kit);
        // Whatever ended by now wakes nobody any more.
        let long_after = || clock.0.fetch_add(WAKES_WITHIN, Ordering::SeqCst);
        let never = HarnessVersion::from_reported(version)
            .ok()
            .filter(|_| version == VERSION);
        let never = never.map(|version| Busy::Version(Some(version)));
        let rests = launched.rests();
        let becomes = |rests: &Rests, expected: Option<Busy>| {
            let expected = never.clone().or(expected);
            daemon.within(&format!("{name}: {expected:?}"), || {
                rests.busy(session) == expected
            });
        };
        becomes(&rests, None);
        assert_eq!(
            rests.busy(SessionId::new(at(), [9; RANDOM_BYTES])),
            Some(Busy::Unheld)
        );
        let over_by_now = || {
            let lines = stream_lines(&folder);
            let over = |line: &&String| line.contains(r#""type":"result""#);
            lines.iter().filter(over).count()
        };
        let prompts = |part: &Launched, words: &str| {
            let asked = daemon.ask(part, "sessions.prompt", Some(session), &text(words));
            asked.unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
        };
        prompts(&launched, "Look at it.");
        becomes(&rests, Some(Busy::Hook("Stop".into())));
        prompts(&launched, "What did the hook say?");
        daemon.within("the turn behind the hook ends", || over_by_now() == 4);
        long_after();
        becomes(&rests, None);
        // It works by its last word, though its turn is over: no `idle` comes beside a worker.
        prompts(&launched, "Send a worker.");
        daemon.within("the turn beside the worker ends", || over_by_now() == 5);
        becomes(&rests, Some(Busy::Works));
        prompts(&launched, "What did it find?");
        daemon.within("the turn behind the worker ends", || over_by_now() == 6);
        long_after();
        becomes(&rests, None);
        prompts(&launched, "Build it.");
        becomes(&rests, Some(Busy::Background(1)));

        left_kept(&daemon, launched, &[]);
        assert_eq!(
            rests.busy(session),
            Some(Busy::Unheld),
            "the part does not run"
        );
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(&home), &kit, &taken);
        daemon.start(&mut again);
        becomes(&again.rests(), Some(Busy::Background(1)));
        // The command is over behind the `idle`, and nobody can say yet whether the agent goes on with that. It does not.
        prompts(&again, "Is it built?");
        becomes(&again.rests(), Some(Busy::Woken));
        long_after();
        becomes(&again.rests(), None);
        prompts(&again, "Go on.");
        becomes(&again.rests(), Some(Busy::Hook("Stop".into())));
        let stored = std::fs::read_to_string(folder.join(STREAM)).expect("the stream");
        assert!(stored.contains("\"hook_started\""), "{stored}");
        assert!(!stored.contains(HOOK_WROTE), "{stored}");
        // A line that stands in the stream and that the part has not read says nothing yet, and may say anything.
        let mut stream = std::fs::OpenOptions::new()
            .append(true)
            .open(folder.join(STREAM))
            .expect("the stream");
        io::Write::write_all(&mut stream, b"{}\n").expect("a line more");
        assert_eq!(again.rests().busy(session), Some(Busy::Behind));
        let stopped = daemon.ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        );
        stopped.unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
        // Its last hook never ended, and no process is left that it could hold.
        daemon.within("the session is over", || {
            again.rests().busy(session) == Some(Busy::Unheld)
        });
    }
}

/// A session at rest is held by a prompt that Hive keeps for it, from before its record until the keeper took it, also
/// where the keeper does not answer meanwhile. One that the keeper refuses is given up and holds it no more. A stop that
/// is not done yet holds it as well, so that nobody goes on in the place of a session that the person stopped. Once its process ended by itself the session is at rest no more, though the part still holds it.
#[test]
fn a_session_rests_neither_before_a_prompt_that_waits_nor_after_its_process() {
    let home = Home::new("launched-part-kept-rest").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    Installed::at(kit.clone())
        .install(Some(SAYS[0]))
        .expect("the harness of this version");
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        // Hive's own hook before a call, by which the stream shows that it tells of hooks.
        Step::Tool {
            id: "call-1".into(),
            name: "Bash".into(),
            input: r#"{"command":"ls"}"#.into(),
            takes_ms: 0,
            ends: ToolEnd::Result {
                text: "Done.".into(),
            },
        },
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::Stop,
        Step::End { exit: 0 },
    ];
    let (daemon, launched, session, folder) = one_session(&home, &kit, steps);
    let rests = launched.rests();
    let becomes = |expected: Option<Busy>| {
        daemon.within(&format!("{expected:?}"), || rests.busy(session) == expected);
    };
    let prompts = |words: &str| {
        let asked = daemon.ask(&launched, "sessions.prompt", Some(session), &text(words));
        asked.unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    };
    becomes(None);

    let own = busy_keeper(&folder);
    prompts(COUNT);
    daemon.within("the prompt waits", || {
        daemon.diagnosed().contains("is not sent yet")
    });
    assert_eq!(rests.busy(session), Some(Busy::Prompted));
    std::fs::write(folder.join(REACH), &own).expect("the keeper answers again");
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1 && left_pending(&folder) == 0
    });
    becomes(None);

    let _ = lossy_keeper(&folder, Loses::Ask);
    prompts(CARRY);
    daemon.within("the prompt is given up", || {
        daemon.diagnosed().contains("failed: ") && left_pending(&folder) == 0
    });
    becomes(None);
    std::fs::write(folder.join(REACH), &own).expect("the keeper answers again");

    let kept = folder
        .join(PENDING)
        .join("00000000000000000009-by-hand.json");
    let stop = Pending::Stop {
        event: EventId::new(at(), [3; RANDOM_BYTES]),
    };
    let stop = serde_json::to_vec(&stop).expect("a command kept");
    // One that a prompt took back which is gone, as an older build leaves it, is neither a stop nor a prompt.
    let back = Pending::TakenBack {
        event: EventId::new(at(), [3; RANDOM_BYTES]),
        by: Some(EventId::new(at(), [4; RANDOM_BYTES])),
    };
    let back = serde_json::to_vec(&back).expect("a command kept");
    for (bytes, expected) in [
        (&stop[..], Some(Busy::Stopped)),
        (b"{", Some(Busy::Prompted)),
        (&back, None),
    ] {
        std::fs::write(&kept, bytes).expect("the command kept");
        assert_eq!(rests.busy(session), expected);
    }
    std::fs::remove_file(&kept).expect("it was there");
    becomes(None);
    // Of a folder that nobody can list nobody knows that it keeps no prompt.
    let pending = folder.join(PENDING);
    std::fs::remove_dir(&pending).expect("the folder keeps nothing");
    std::fs::write(&pending, "no folder").expect("a file in its place");
    assert_eq!(rests.busy(session), Some(Busy::Prompted));
    std::fs::remove_file(&pending).expect("it was there");

    prompts("Go on.");
    becomes(Some(Busy::Unheld));
    assert_eq!(launched.held(), [session], "the part holds it still");
}

/// A prompt that no keeper takes is given up at the bound of the tries, and holds its session no more.
#[test]
fn a_prompt_that_is_given_up_at_the_bound_does_not_keep_its_session_from_rest() {
    let home = Home::new("launched-part-rests-bound").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    Installed::at(kit.clone())
        .install(Some(SAYS[0]))
        .expect("the harness of this version");
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        // Hive's own hook before a call, by which the stream shows that it tells of hooks.
        Step::Tool {
            id: "call-1".into(),
            name: "Bash".into(),
            input: r#"{"command":"ls"}"#.into(),
            takes_ms: 0,
            ends: ToolEnd::Result {
                text: "Done.".into(),
            },
        },
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ];
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let keeper = Keeper {
        act_most: 1_500,
        ..helper(&kit, AGAIN_MOST)
    };
    let (daemon, launched, session, folder) = one_session_kept_by(daemon, home.folder(), keeper);
    let rests = launched.rests();
    daemon.within("the session rests", || rests.busy(session).is_none());
    let own = busy_keeper(&folder);
    daemon
        .ask(&launched, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    assert_eq!(rests.busy(session), Some(Busy::Prompted));
    daemon.within("the prompt is given up", || {
        daemon.diagnosed().contains("is given up") && left_pending(&folder) == 0
    });
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the session rests again", || rests.busy(session).is_none());
}

/// An intake that asks the part at each line whether it may hold a session, as the daemon asks at each
/// hook.
#[derive(Default)]
struct Asks {
    versions: std::sync::OnceLock<Versions>,
    told: Mutex<Vec<bool>>,
}

impl Intake for Asks {
    fn take(&self, _: SessionId, _: Observed) -> io::Result<()> {
        let any = self.versions.get().is_some_and(Versions::any);
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(any);
        Ok(())
    }
}

/// The part says without a lock that it holds no session, before the first is launched and once the
/// last has ended, and never while one runs: from its first line on it says that it may hold one.
#[test]
fn the_part_says_that_it_holds_no_session_only_while_it_holds_none() {
    let home = Home::new("launched-part-any").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(1));
    let asks = Arc::new(Asks::default());
    let mut launched = part_observing(
        HeldLater::default(),
        every_seam(home.folder()),
        Arc::clone(&asks) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[],
    );
    let versions = launched.versions();
    assert!(asks.versions.set(versions.clone()).is_ok());
    daemon.start(&mut launched);
    assert!(!versions.any(), "no session was launched");
    let body = launch_body("Pick the apples.");
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    let told = || {
        asks.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    };
    daemon.within("the session writes its first lines", || !told().is_empty());
    assert!(versions.any());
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
    assert!(!versions.any(), "the last session ended");
    assert!(!told().contains(&false), "{:?}", told());
}

/// A limit in the stream of a launched session is of the account under which Hive placed it, also
/// for the part that takes the session up after a restart. That part reads the stream from its
/// first byte, and gives no limit a second time: only one that no part took, with the time at which
/// its line came, however long before that was.
#[test]
fn a_limit_in_the_stream_is_taken_once_for_the_account_that_the_session_was_placed_under() {
    let home = Home::new("launched-part-limit").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let mut steps = turns(1);
    steps.insert(
        1,
        Step::Limit {
            window: "five_hour".into(),
            used_percent: 87,
            // Ten years, whichever clock the scenario starts by.
            resets_at_ms: 315_360_000_000,
        },
    );
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    // The clock of the keepers, by which the lines come.
    let part = |taken: &Arc<Taken>| {
        part_observing(
            Standing(None, Arc::new(SystemClock)),
            every_seam(home.folder()),
            Arc::clone(taken) as Arc<dyn Intake>,
            helper(&kit, AGAIN_MOST),
            &[],
        )
    };
    let taken = Arc::new(Taken::default());
    let mut launched = part(&taken);
    let began = SystemClock.now();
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
    daemon.within("the limit is taken", || !taken.limited(session).is_empty());
    let folder = kept_folders(home.folder())
        .remove(&session)
        .expect("the launched session is kept for the next start");
    // The part keeps that it took a limit a moment after the intake has it.
    daemon.within("that the limit was taken is kept", || {
        std::fs::read(folder.join(LIMITS))
            .ok()
            .and_then(|kept| serde_json::from_slice::<serde_json::Value>(&kept).ok())
            .is_some_and(|kept| kept["taken"].as_u64() > Some(0))
    });
    drop(launched);
    let limits = taken.limited(session);
    assert!(
        limits
            .iter()
            .all(|(account, came)| *account == placed_account()
                && (began..=SystemClock.now()).contains(came)),
        "a limit is of another account, or later than now: {limits:?}"
    );
    let told = stream_lines(&folder).len();

    // Every line is given again, and no limit.
    let whole = |taken: &Arc<Taken>| {
        let mut again = part(taken);
        daemon.start(&mut again);
        daemon.within("the stream is given again", || taken.count(session) >= told);
        drop(again);
        taken.limited(session)
    };
    assert_eq!(
        whole(&Arc::default()),
        [],
        "a limit was given a second time: look at came in crates/hive/src/daemon/launched/part.rs"
    );

    // A part that went before it took a limit leaves it to the next, which gives it with the time
    // at which its line came, an hour before.
    let untaken = || {
        let file = folder.join(LIMITS);
        let mut kept: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).expect("the place")).expect("it reads");
        kept["taken"] = 0.into();
        std::fs::write(&file, kept.to_string()).expect("the place before the limits");
    };
    let times = || std::fs::read_to_string(folder.join(ARRIVED)).expect("the times");
    daemon.within("each line has its time", || {
        times().lines().count() == stream_lines(&folder).len()
    });
    let before = began.unix_millis() - 3_600_000;
    let earlier: String = times()
        .lines()
        .map(|line| line.split_once(' ').expect("a byte and a time").0)
        .map(|begins| format!("{begins} {before}\n"))
        .collect();
    std::fs::write(folder.join(ARRIVED), earlier).expect("the times of an hour before");
    untaken();
    let came = Timestamp::from_unix_millis(before).expect("a time");
    assert_eq!(
        whole(&Arc::default()),
        vec![(placed_account(), came); limits.len()],
        "a limit does not have the time at which its line came"
    );
}

/// When the sessions that a test leaves for the part were launched: a day before the time of the
/// tests.
fn launched_at() -> i64 {
    at().unix_millis() - 86_400_000
}

/// Leaves in `home` the session `n` of the account of the tests, whose keeper is gone, with these
/// lines of its stream, each with the time at which it came where one was kept.
fn gone_with(home: &Home, n: u8, lines: &[(serde_json::Value, Option<i64>)]) -> SessionId {
    let declared = hive_claude::adapter::declaration();
    let named = format!("1b4e28ba-2fa1-41d2-883f-0016d3cca42{n}");
    let external = ExternalId::from_reported(&named).expect("an id");
    let scope = match declared.session_ids {
        hive_adapter::IdScope::Node => Some(NodeId::new(at(), [7; RANDOM_BYTES])),
        hive_adapter::IdScope::Everywhere => None,
    };
    let session = SessionId::derived(&declared.harness, scope, &external);
    let folder = home.folder().join(SESSIONS).join(format!("session-{n}"));
    kept_with_a_line(&folder, session);
    let mut kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.join(KEPT)).expect("the record"))
            .expect("it reads");
    kept["reach"] = serde_json::json!({
        "session": named,
        "version": VERSION,
        "process": folder.to_str().expect("a folder of UTF-8"),
    })
    .to_string()
    .into();
    let launched = Timestamp::from_unix_millis(launched_at()).expect("a time");
    kept["agent"] = AgentId::new(launched, [2; RANDOM_BYTES]).to_string().into();
    std::fs::write(folder.join(KEPT), kept.to_string()).expect("the record");
    let (mut stream, mut times) = (String::new(), String::new());
    for (line, came) in lines {
        if let Some(came) = came {
            times.push_str(&format!("{} {came}\n", stream.len()));
        }
        stream.push_str(&format!("{line}\n"));
    }
    std::fs::write(folder.join(STREAM), stream).expect("the stream");
    std::fs::write(folder.join(ARRIVED), times).expect("the times");
    let limits = serde_json::json!({ "account": placed_account(), "taken": 0 });
    std::fs::write(folder.join(LIMITS), limits.to_string()).expect("the account");
    reach_left(&folder, NO_PROCESS);
    tree_left(
        &folder,
        &Record {
            harness: NO_PROCESS,
            start: None,
            keeper_start: None,
            boot: None,
        },
    );
    session
}

/// A line that tells a limit of the window of five hours, with its reset this many seconds after
/// the time of the tests.
fn limit_line(status: &str, share: f64, reset: i64) -> serde_json::Value {
    serde_json::json!({
        "type": "rate_limit_event",
        "rate_limit_info": {
            "status": status,
            "rateLimitType": "five_hour",
            "resetsAt": at().unix_millis() / 1_000 + reset,
            "utilization": share,
        },
    })
}

/// An intake that keeps the share and the time of each limit in the order in which they come, and
/// refuses once: the observation before which it took this many.
struct RefusesOnce {
    limits: Mutex<Vec<(u32, i64)>>,
    left: Mutex<Option<usize>>,
}

impl Intake for RefusesOnce {
    fn take(&self, _session: SessionId, observed: Observed) -> io::Result<()> {
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        *left = match *left {
            Some(0) => {
                *left = None;
                return Err(io::Error::other("no room for a moment"));
            }
            left => left.map(|left| left - 1),
        };
        for event in &observed.events {
            if let Data::AccountLimitObserved(limit) = &event.data {
                self.limits
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((limit.used.parts(), event.at.unix_millis()));
            }
        }
        Ok(())
    }
}

/// What the intake takes of the limits of the sessions left in `home`, which refuses once after
/// `left` observations.
fn limits_left(home: &Home, left: Option<usize>) -> Vec<(u32, i64)> {
    let daemon = Daemon::new(home.folder());
    let intake = Arc::new(RefusesOnce {
        limits: Mutex::default(),
        left: Mutex::new(left),
    });
    let mut launched = part_with(
        LaunchSeams::default(),
        Arc::clone(&intake) as Arc<dyn Intake>,
        helper(home.folder(), AGAIN_MOST),
    );
    daemon.start(&mut launched);
    daemon.within("each stream is given", || launched.held().is_empty());
    drop(launched);
    intake
        .limits
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Two sessions of one account told their limits while no daemon ran. Whichever the part takes up
/// first, each limit has the time at which its line came, so that the later one counts.
#[test]
fn a_limit_that_came_while_no_daemon_ran_has_its_own_time() {
    let now = at().unix_millis();
    let (early, late) = (now - 7_200_000, now - 60_000);
    let share = |share| limit_line("allowed_warning", share, 3_600);
    for (first, second) in [((0.4, early), (0.9, late)), ((0.9, late), (0.4, early))] {
        let home = Home::new("launched-part-limit-times").expect("a folder");
        gone_with(&home, 1, &[(share(first.0), Some(first.1))]);
        gone_with(&home, 2, &[(share(second.0), Some(second.1))]);
        let mut limits = limits_left(&home, None);
        limits.sort_by_key(|(_, came)| *came);
        assert_eq!(limits, [(400_000, early), (900_000, late)]);
    }
}

/// The intake refuses one line for a moment. What it did not take is given again, each limit once:
/// none before that line a second time, and none after it lost.
#[test]
fn a_line_that_the_intake_refuses_loses_no_limit_and_repeats_none() {
    let now = at().unix_millis();
    let line = |share| {
        (
            limit_line("allowed_warning", share, 3_600),
            Some(now - 1_000),
        )
    };
    for refused in 0..4 {
        let home = Home::new("launched-part-limit-refused").expect("a folder");
        let first = (serde_json::json!({ "type": "system" }), Some(now - 1_000));
        gone_with(&home, 1, &[first, line(0.4), line(0.5), line(0.6)]);
        assert_eq!(
            limits_left(&home, Some(refused)),
            [400_000, 500_000, 600_000].map(|share| (share, now - 1_000)),
            "the intake refused the line {refused}: look at took in crates/hive/src/daemon/launched/part.rs"
        );
    }
}

/// A refusal whose reset is ahead has the time of now where nobody kept its own. So one that was
/// given before is given no second time at a restart: it would stand as a new one each time.
#[test]
fn a_refusal_that_was_given_is_not_given_again() {
    let refusal = (limit_line("rejected", 1.0, 3_600), None);
    let line = format!("{}\n", refusal.0).len();
    for (taken, expected) in [(0, vec![(1_000_000, at().unix_millis())]), (line, vec![])] {
        let home = Home::new("launched-part-limit-refusal").expect("a folder");
        gone_with(&home, 1, std::slice::from_ref(&refusal));
        let kept = home.folder().join(SESSIONS).join("session-1").join(LIMITS);
        let limits = serde_json::json!({ "account": placed_account(), "taken": taken });
        std::fs::write(&kept, limits.to_string()).expect("the place");
        assert_eq!(
            limits_left(&home, None),
            expected,
            "the limits before the byte {taken} were taken: look at limit in crates/hive-claude/src/launch/control.rs"
        );
    }
}

/// Another account than that of the tests.
fn another_account() -> AccountRef {
    AccountRef::Fingerprint {
        fingerprint: AccountFingerprint::try_from("a".repeat(16)).expect("a fingerprint"),
    }
}

/// The limits of the sessions left in `home` that a daemon takes which knows `account` of each
/// session.
fn limits_knowing(home: &Home, account: Option<AccountRef>) -> Arc<Taken> {
    let daemon = Daemon::new(home.folder());
    let taken = Arc::new(Taken::default());
    let mut launched = part_knowing(
        account,
        LaunchSeams::default(),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(home.folder(), AGAIN_MOST),
        &[],
    );
    daemon.start(&mut launched);
    daemon.within("each stream is given", || launched.held().is_empty());
    taken
}

/// The ids and the shares of the limits that the intake took, as the store orders them: by their
/// times, and those of one time by their ids.
fn in_order(taken: &Taken) -> Vec<(EventId, u32)> {
    let all = taken.0.lock().unwrap_or_else(PoisonError::into_inner);
    let mut limits: Vec<_> = all
        .values()
        .flatten()
        .flat_map(|(_, observed)| &observed.events)
        .filter_map(|event| match &event.data {
            Data::AccountLimitObserved(limit) => Some((event.at, event.id, limit.used.parts())),
            _ => None,
        })
        .collect();
    limits.sort_unstable();
    limits.into_iter().map(|(_, id, used)| (id, used)).collect()
}

/// A limit whose taking was not kept is given again, and the store takes it for the first.
#[test]
fn a_limit_that_is_given_a_second_time_has_the_id_of_the_first() {
    let given = |name| {
        let home = Home::new(name).expect("a folder");
        let came = Some(at().unix_millis() - 1_000);
        let lines = [0.4, 0.9].map(|share| (limit_line("allowed", share, 3_600), came));
        gone_with(&home, 1, &lines);
        in_order(&limits_knowing(&home, None))
    };
    let first = given("launched-part-limit-first");
    assert_eq!(first.len(), 2);
    assert_eq!(
        first,
        given("launched-part-limit-second"),
        "one reading has two ids: look at limit in crates/hive-claude/src/launch/control.rs"
    );
}

/// An intake that took a limit and does not return until it is let go: what a daemon that is killed
/// between the taking of a limit and the keeping of its place leaves.
#[derive(Default)]
struct Hangs {
    taken: Taken,
    go: AtomicBool,
}

impl Intake for Hangs {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        self.taken.take(session, observed)?;
        let (_open, pause) = mpsc::channel::<()>();
        while !self.taken.limited(session).is_empty() && !self.go.load(Ordering::SeqCst) {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        Ok(())
    }
}

/// The next part starts after the intake took a limit and before its place is kept. It gives the
/// limit again, and the store holds one reading.
#[test]
fn a_part_that_starts_before_a_limit_is_kept_as_taken_gives_the_store_one_reading() {
    let home = Home::new("launched-part-limit-gap").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let mut steps = turns(1);
    steps.insert(
        1,
        Step::Limit {
            window: "five_hour".into(),
            used_percent: 87,
            // Ten years, whichever clock the scenario starts by.
            resets_at_ms: 315_360_000_000,
        },
    );
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let hangs = Arc::new(Hangs::default());
    // The clock of the keepers, by which the lines come.
    let part = |intake: Arc<dyn Intake>| {
        part_observing(
            Standing(None, Arc::new(SystemClock)),
            every_seam(home.folder()),
            intake,
            helper(&kit, AGAIN_MOST),
            &[],
        )
    };
    let mut launched = part(Arc::clone(&hangs) as Arc<dyn Intake>);
    let began = SystemClock.now();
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
    daemon.within("the limit is taken", || {
        !hangs.taken.limited(session).is_empty()
    });
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut next = part(Arc::clone(&taken) as Arc<dyn Intake>);
    daemon.start(&mut next);
    daemon.within(
        "the limit is given again: this test no longer starts a part in the gap",
        || !taken.limited(session).is_empty(),
    );
    drop(next);
    hangs.go.store(true, Ordering::SeqCst);

    let first = hangs.taken.limited(session);
    assert!(
        matches!(&first[..], [(account, came)] if *account == placed_account() && *came >= began),
        "the limit is not one of the account with the time at which it came: {first:?}"
    );
    assert_eq!(
        taken.limited(session),
        first,
        "the second is another reading"
    );
    let mut store = MemoryStore::new(StoreId::new(hive_core::clock::Draw::given(
        at(),
        [11; RANDOM_BYTES],
    )));
    for taken in [&hangs.taken, &*taken] {
        store
            .append(limits_as_text(taken))
            .expect("the store takes them");
    }
    assert_eq!(
        events(&store.reader()).len(),
        1,
        "one reading is held twice: look at limit in crates/hive-claude/src/launch/control.rs"
    );
}

/// The events of the limits that the intake took, as the store takes them.
fn limits_as_text(taken: &Taken) -> Vec<String> {
    let all = taken.0.lock().unwrap_or_else(PoisonError::into_inner);
    all.values()
        .flatten()
        .flat_map(|(_, observed)| &observed.events)
        .filter(|event| matches!(event.data, Data::AccountLimitObserved(_)))
        .map(|event| serde_json::to_string(event).expect("an event as JSON"))
        .collect()
}

/// Of two limits of one window that came at one time, the one of the later line of a stream is the
/// later one, whatever its share, and of two sessions the one with the larger share.
#[test]
fn two_limits_of_one_time_are_ordered_by_their_place_or_by_their_share() {
    let line = |share| {
        (
            limit_line("allowed", share, 3_600),
            Some(at().unix_millis() - 1_000),
        )
    };
    let home = Home::new("launched-part-limit-one-time").expect("a folder");
    gone_with(&home, 1, &[line(0.9), line(0.4), line(0.4), line(0.6)]);
    let limits = in_order(&limits_knowing(&home, None));
    let shares: Vec<u32> = limits.iter().map(|(_, used)| *used).collect();
    assert_eq!(
        shares,
        [900_000, 400_000, 400_000, 600_000],
        "look at limit in crates/hive-claude/src/launch/control.rs"
    );
    assert!(
        limits.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "two limits of one time have no order: {limits:?}"
    );
    for (first, second) in [(0.4, 0.9), (0.9, 0.4)] {
        let home = Home::new("launched-part-limit-larger").expect("a folder");
        // The line of the smaller share stands later in its stream.
        let earlier = || (serde_json::json!({ "type": "system" }), None);
        for (n, share) in [(1, first), (2, second)] {
            let lines = [earlier(), line(share)];
            gone_with(&home, n, &lines[usize::from(share > 0.5)..]);
        }
        let limits = in_order(&limits_knowing(&home, None));
        let shares: Vec<u32> = limits.iter().map(|(_, used)| *used).collect();
        assert_eq!(
            shares,
            [400_000, 900_000],
            "the larger share does not stand: look at id in crates/hive-claude/src/launch/stream/limits.rs"
        );
    }
}

/// Of three sessions that the part holds at once, each limit is of the account of its own session,
/// and that of a session whose account nobody knows is of none, whichever of the three that is: the
/// part reads them one after another, and lets each go at its end. What the part keeps for the
/// limits of a session goes with it.
#[test]
fn a_limit_is_never_of_the_account_of_another_session() {
    let came = at().unix_millis() - 1_000;
    let time = Timestamp::from_unix_millis(came).expect("a time");
    let lines = [(limit_line("allowed", 0.5, 3_600), Some(came))];
    let accounts = [placed_account(), another_account()];
    for unknown in 1..=3 {
        let home = Home::new("launched-part-limit-accounts").expect("a folder");
        let mut known = accounts.iter().cycle();
        let sessions = [1, 2, 3].map(|n| {
            let session = gone_with(&home, n, &lines);
            let folder = home.folder().join(SESSIONS).join(format!("session-{n}"));
            let kept = folder.join(LIMITS);
            if n == unknown {
                std::fs::remove_file(&kept).expect("no account");
                return (session, kept, vec![]);
            }
            let account = known.next().expect("an account");
            let limits = serde_json::json!({ "account": account, "taken": 0 });
            std::fs::write(&kept, limits.to_string()).expect("the account");
            (session, kept, vec![(account.clone(), time)])
        });
        let taken = limits_knowing(&home, None);
        for (session, kept, expected) in sessions {
            assert_eq!(
                taken.limited(session),
                expected,
                "the account of the session {unknown} is not known: look at Answered::account in crates/hive/src/daemon/launched/part.rs"
            );
            assert!(
                expected.is_empty() || !kept.exists(),
                "the limits of a session that is forgotten are kept: look at forget in crates/hive/src/daemon/launched/part.rs"
            );
        }
    }
}

/// Where what is kept for the limits of a session does not read, none of its limits is given, also
/// where the daemon knows an account: what was given of them before is not known. Where nothing is
/// kept, as of a session of an earlier build, the account is the daemon's, and an old limit whose
/// time nobody kept is still none of now.
#[test]
fn a_limit_of_a_session_whose_limits_do_not_read_or_have_no_time_is_not_given() {
    let came = at().unix_millis() - 1_000;
    let time = Timestamp::from_unix_millis(came).expect("a time");
    let cut = r#"{"account":{"fingerpr"#;
    for (kept, came, expected) in [
        (Some(""), Some(came), vec![]),
        (Some(cut), Some(came), vec![]),
        (None, Some(came), vec![(another_account(), time)]),
        (None, None, vec![]),
    ] {
        let home = Home::new("launched-part-limit-unread").expect("a folder");
        let session = gone_with(&home, 1, &[(limit_line("allowed", 0.5, 3_600), came)]);
        let folder = home.folder().join(SESSIONS).join("session-1");
        std::fs::remove_file(folder.join(LIMITS)).expect("what was kept");
        if let Some(kept) = kept {
            std::fs::write(folder.join(LIMITS), kept).expect("a file that does not read");
        }
        if came.is_none() {
            std::fs::remove_file(folder.join(ARRIVED)).expect("the times");
        }
        let taken = limits_knowing(&home, Some(another_account()));
        assert_eq!(
            taken.limited(session),
            expected,
            "{kept:?} is kept and the line came at {came:?}: look at came in crates/hive/src/daemon/launched/part.rs"
        );
    }
}

/// A limit whose time nobody kept gives no reading, and says so; but for a refusal whose reset is
/// ahead, which holds until then. One of a window that was reset since gives none, whatever its
/// time and its status.
#[test]
fn a_limit_without_its_time_or_of_a_window_that_was_reset_gives_no_reading() {
    let now = at().unix_millis();
    let mut endless = limit_line("rejected", 1.0, 0);
    endless["rate_limit_info"]["resetsAt"] = serde_json::Value::Null;
    let no_time = hive_claude::launch::stream::limits::NO_TIME;
    let was_reset = hive_claude::launch::stream::limits::WAS_RESET;
    for (line, came, expected) in [
        (limit_line("allowed", 1.0, 3_600), None, Err(&no_time)),
        (
            limit_line("rejected", 0.5, 3_600),
            None,
            Ok((1_000_000, now)),
        ),
        (limit_line("rejected", 0.5, 0), None, Err(&was_reset)),
        (endless.clone(), None, Err(&no_time)),
        (endless, Some(now - 5), Ok((1_000_000, now - 5))),
        (
            limit_line("rejected", 0.5, -1),
            Some(now - 5_000),
            Err(&was_reset),
        ),
        (
            limit_line("allowed", 0.5, -1),
            Some(now - 5_000),
            Err(&was_reset),
        ),
        (
            limit_line("allowed", 0.5, 1),
            Some(now - 5_000),
            Ok((500_000, now - 5_000)),
        ),
        (limit_line("allowed", 0.5, 1), Some(now + 1), Err(&no_time)),
        (limit_line("allowed", 0.5, 1), Some(now), Ok((500_000, now))),
        (
            limit_line("allowed", 0.5, 1),
            Some(launched_at() - 1),
            Err(&no_time),
        ),
        (
            limit_line("allowed", 0.5, 1),
            Some(launched_at()),
            Ok((500_000, launched_at())),
        ),
    ] {
        let home = Home::new("launched-part-limit-untimed").expect("a folder");
        let session = gone_with(&home, 1, &[(line.clone(), came)]);
        let daemon = Daemon::new(home.folder());
        let taken = Arc::new(Taken::default());
        let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
        daemon.start(&mut launched);
        daemon.within("the stream is given", || launched.held().is_empty());
        drop(launched);
        let all = taken.0.lock().unwrap_or_else(PoisonError::into_inner);
        let told = all.get(&session).into_iter().flatten();
        let (mut limits, mut skipped) = (Vec::new(), Vec::new());
        for (_, observed) in told {
            skipped.extend(&observed.skipped);
            for event in &observed.events {
                if let Data::AccountLimitObserved(limit) = &event.data {
                    limits.push((limit.used.parts(), event.at.unix_millis()));
                }
            }
        }
        let what = format!("{line} that came at {came:?}");
        match expected {
            Ok(limit) => assert_eq!((limits, skipped), (vec![limit], vec![]), "{what}"),
            Err(why) => assert_eq!((limits, skipped), (vec![], vec![why]), "{what}"),
        }
    }
}

/// A file of the times that does not read for a moment moves no limit and takes none away: the part
/// reads the stream again. One that never reads is read again once, and its limits have no time.
#[test]
fn a_time_that_does_not_read_for_a_moment_is_looked_at_again() {
    let came = at().unix_millis() - 1_000;
    let line = |share| (limit_line("allowed", share, 3_600), Some(came));
    for mends in [true, false] {
        let home = Home::new("launched-part-limit-moment").expect("a folder");
        let session = gone_with(&home, 1, &[line(0.4), line(0.5)]);
        let times = home.folder().join(SESSIONS).join("session-1").join(ARRIVED);
        let aside = times.with_extension("aside");
        std::fs::rename(&times, &aside).expect("the times");
        // A folder in its place does not read on any system.
        std::fs::create_dir(&times).expect("a folder");
        let mut daemon = Daemon::new(home.folder());
        // The clock stands until the times are in their place again, so that no look comes between: one
        // that finds no file at all takes the line for one of which no time was kept.
        let clock = Arc::new(SimulatedClock::new(at()));
        daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let taken = Arc::new(Taken::default());
        let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
        daemon.start(&mut launched);
        daemon.within("the part looks again", || {
            daemon.diagnosed().contains("it is looked at again")
        });
        if mends {
            std::fs::remove_dir(&times).expect("the folder");
            std::fs::rename(&aside, &times).expect("the times");
        }
        daemon.within("the stream is given", || {
            clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a duration"));
            launched.held().is_empty()
        });
        drop(launched);
        let time = Timestamp::from_unix_millis(came).expect("a time");
        let expected = vec![(placed_account(), time); if mends { 2 } else { 0 }];
        assert_eq!(
            taken.limited(session),
            expected,
            "the times read again: {mends}: look at looked in crates/hive/src/daemon/launched/part.rs"
        );
        daemon.within("the daemon's log says it", || {
            daemon.diagnosed().contains("it is looked at again")
        });
        let said = daemon.diagnosed();
        assert_eq!(
            said.matches("it is looked at again").count(),
            1,
            "a session whose times never read is read again once: {said}"
        );
    }
}

/// A session whose times do not read holds back no other that the part takes up after it, whose
/// thread reads the streams of both: the clock stands, so a wait on that thread would never end.
#[test]
fn a_session_whose_times_do_not_read_holds_back_no_other() {
    let came = at().unix_millis() - 1_000;
    let line = |share| (limit_line("allowed", share, 3_600), Some(came));
    let home = Home::new("launched-part-limit-others").expect("a folder");
    let mut sessions = [1, 2].map(|n| (gone_with(&home, n, &[line(0.4)]), n));
    // The part takes them up in the order of their ids.
    sessions.sort();
    let [(first, n), (second, _)] = sessions;
    let folder = home.folder().join(SESSIONS).join(format!("session-{n}"));
    std::fs::remove_file(folder.join(ARRIVED)).expect("the times");
    std::fs::create_dir(folder.join(ARRIVED)).expect("a folder");
    let mut daemon = Daemon::new(home.folder());
    daemon.clock = Arc::new(SimulatedClock::new(at()));
    let taken = Arc::new(Taken::default());
    let mut launched = part(LaunchSeams::default(), home.folder(), &taken);
    daemon.start(&mut launched);
    daemon.within("the other session is given", || {
        taken.limited(second).len() == 1
    });
    assert_eq!(taken.limited(first), [], "{}", daemon.diagnosed());
    assert!(
        launched.held().contains(&first),
        "the session whose times do not read is let go: {}",
        daemon.diagnosed()
    );
}

/// An interrupt goes ahead of a prompt that waits for its keeper, is tried once and is said, and is
/// not sent once the keeper answers again.
#[test]
fn an_interrupt_goes_ahead_of_a_prompt_that_waits_and_is_tried_once() {
    let home = Home::new("launched-part-interrupt-ahead").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    left_kept(
        &daemon,
        launched,
        &[("sessions.prompt", session, text(COUNT))],
    );
    let own = busy_keeper(&folder);
    let mut again = part_into(home.folder(), &kit, Arc::new(Taken::default()), 60_000);
    daemon.start(&mut again);
    daemon.within("the prompt waits", || {
        daemon.diagnosed().contains("; it is tried again")
    });
    daemon
        .ask(
            &again,
            "sessions.interrupt",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the interrupt is refused: {}", answer.status));
    daemon.within("the interrupt is tried and said", || {
        daemon.diagnosed().contains("it is not tried again")
    });
    assert_eq!(left_pending(&folder), 1, "the prompt waits no more");
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("so does the one after it", || replays(&folder, CARRY) == 1);
    assert!(
        !answered_interrupt(&folder),
        "a late interrupt reached the session"
    );
}

/// An interrupt that went to a keeper which then says nothing is not tried again, and the daemon's
/// log says that it may still arrive. Of one that no keeper took it says no such thing.
#[test]
fn an_interrupt_of_which_the_keeper_says_nothing_is_said_to_arrive_perhaps() {
    for taken in [true, false] {
        let home = Home::new("launched-part-interrupt-untold").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        let own = if taken {
            lossy_keeper(&folder, Loses::Tell).0
        } else {
            busy_keeper(&folder)
        };
        let nothing = serde_json::json!({});
        daemon
            .ask(&launched, "sessions.interrupt", Some(session), &nothing)
            .unwrap_or_else(|answer| panic!("the interrupt is refused: {}", answer.status));
        daemon.within("the interrupt is given up", || {
            daemon.diagnosed().contains("it is not tried again")
        });
        let said = daemon.diagnosed();
        let line = said
            .lines()
            .find(|line| line.contains("it is not tried again"))
            .expect("the line of the interrupt");
        assert_eq!(
            line.contains("it may still arrive"),
            taken,
            "a keeper took it: {taken}: look at steer in crates/hive/src/daemon/launched/part.rs: {line}"
        );
        std::fs::write(folder.join(REACH), own).expect("the reach");
    }
}

/// While the keeper of one session is slow to answer, the commands of the other sessions go on: the
/// pause before the next try is counted from the end of the last one, by the daemon's clock, and
/// grows with each try, and what is said of the command is said once.
#[test]
fn a_slow_keeper_is_asked_after_a_growing_pause_in_which_another_session_goes_on() {
    let home = Home::new("launched-part-slow").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, _, _) = one_session(&home, &kit, turns(6));
    daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the pears."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within("the other session is launched", || {
        launched.held().len() == 2
    });
    // The slow one is the first in the order of the ids, in which nothing else would decide.
    let folders: Vec<(SessionId, PathBuf)> = kept_folders(home.folder()).into_iter().collect();
    for (_, folder) in &folders {
        daemon.within("each session takes its brief", || {
            !prompts_taken(folder).is_empty()
        });
    }
    drop(launched);
    let clock = SimulatedClock::new(at());
    daemon.clock = Arc::new(clock.clone());
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    for (session, folder) in &folders {
        daemon.within("each stream is followed", || {
            taken.count(*session) == stream_lines(folder).len()
        });
    }
    // What the keepers are handed at the start comes to the port of the test no more.
    daemon.within("each keeper took what the vault holds", || {
        again.handed().len() == 2
    });
    let [(slow, slow_folder), (other, other_folder)] = &folders[..] else {
        panic!("two sessions are kept");
    };
    let (listener, own) = in_the_place_of(slow_folder);
    listener.set_nonblocking(true).expect("the port");
    let asks = |session: SessionId, row: &str| {
        daemon
            .ask(&again, "sessions.prompt", Some(session), &text(row))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    };
    // The next ask of the slow keeper, which the test holds open once it read its first line.
    let asked = || {
        let mut held = None;
        daemon.within("the slow keeper is asked", || {
            held = listener.accept().ok().map(|(stream, _)| stream);
            held.is_some()
        });
        let stream = held.expect("a connection");
        stream.set_nonblocking(false).expect("the connection");
        stream.set_read_timeout(Some(WAIT)).expect("its wait");
        BufReader::new(&stream)
            .read_line(&mut String::new())
            .expect("the ask begins");
        stream
    };
    // The part's thread does the prompt of the other session once the try of the slow one ended.
    let goes_on = |row: &str| {
        daemon.within("the other session takes its prompt", || {
            replays(other_folder, row) == 1
        });
        assert!(
            listener.accept().is_err(),
            "the slow keeper is asked again before its pause is over: look at step in crates/hive/src/daemon/launched/part.rs"
        );
    };
    let second = |count: u64| {
        clock.advance(hive_core::time::Duration::from_millis(count * 1_000).expect("a time"));
    };
    asks(*slow, COUNT);
    let first = asked();
    asks(*other, "One.");
    second(5);
    drop(first);
    goes_on("One.");
    second(1);
    drop(asked());
    asks(*other, "Two.");
    goes_on("Two.");
    // The second pause is of two seconds.
    second(1);
    asks(*other, "Three.");
    goes_on("Three.");
    second(1);
    drop(asked());
    asks(*other, "Four.");
    goes_on("Four.");
    assert_eq!(
        daemon.diagnosed().matches("; it is tried again").count(),
        1,
        "the same words are said again"
    );
    std::fs::write(slow_folder.join(REACH), own).expect("the reach");
    second(4);
    daemon.within("the slow session takes its prompt", || {
        replays(slow_folder, COUNT) == 1
    });
}

/// A prompt or a stop that cannot be kept for the next start is refused, and leaves no record.
#[test]
fn a_command_that_cannot_be_kept_is_refused_and_not_recorded() {
    let home = Home::new("launched-part-unkept").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
    // A file in the place of the folder that would hold it.
    let _ = std::fs::remove_dir_all(folder.join(PENDING));
    std::fs::write(folder.join(PENDING), b"").expect("the file");
    let before = daemon.memory.kinds();
    let keeper: Reach =
        serde_json::from_slice(&std::fs::read(folder.join(REACH)).expect("the reach"))
            .expect("JSON");
    for (route, body) in [
        ("sessions.prompt", text(COUNT)),
        ("sessions.stop", serde_json::json!({})),
    ] {
        let asked = recording(&launched, route, Some(session), &body)
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
        let decided = daemon.memory.run(|writing| asked.record(writing));
        let Ok(Decided::Refused(answer)) = decided else {
            panic!(
                "{route} is recorded and not kept: look at record in crates/hive/src/daemon/launched/commands.rs"
            );
        };
        let words = String::from_utf8_lossy(&answer.body).into_owned();
        assert_eq!(answer.status, 422);
        assert!(words.contains("The disk that holds Hive's home"), "{words}");
        let by_hand = format!("end the process {} on this node", keeper.keeper);
        assert_eq!(
            words.contains(&by_hand),
            route == "sessions.stop",
            "{words}"
        );
    }
    assert_eq!(daemon.memory.kinds(), before);
    assert!(folder.join(REACH).exists() && !replayed(&folder, COUNT));
}

/// The stop of a session that is let go already is kept no more.
#[test]
fn a_stop_kept_for_a_session_let_go_is_removed() {
    let home = Home::new("launched-part-stop-old").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    left_kept(
        &daemon,
        launched,
        &[("sessions.stop", session, serde_json::json!({}))],
    );
    last_turn(&daemon, &folder);
    std::fs::remove_file(folder.join(KEPT)).expect("an earlier daemon let it go");
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    assert_eq!(left_pending(&folder), 0);
}

/// The intake of a store that keeps no line while it is full, and says so.
struct Short {
    taken: Arc<Taken>,
    full: AtomicBool,
    refused: AtomicUsize,
}

impl Intake for Short {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        if self.full.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            return Err(io::Error::other("the queue of the store is full"));
        }
        self.taken.take(session, observed)
    }
}

/// A line that the intake does not keep is given again within the run, with those after it, by the
/// follower of a session that runs and by the reading of one that ended; and until each is kept, a
/// session that ended is held and kept, and so is its stop.
#[test]
fn a_line_that_the_intake_does_not_keep_is_given_again_before_anything_is_let_go() {
    for (stop, ends) in [(true, true), (false, true), (true, false), (false, false)] {
        let home = Home::new("launched-part-short").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) =
            one_session(&home, &kit, turns(if ends { 1 } else { 3 }));
        if stop {
            left_kept(
                &daemon,
                launched,
                &[("sessions.stop", session, serde_json::json!({}))],
            );
        } else {
            drop(launched);
        }
        if ends {
            last_turn(&daemon, &folder);
        }
        let intake = Arc::new(Short {
            taken: Arc::new(Taken::default()),
            full: AtomicBool::new(true),
            refused: AtomicUsize::new(0),
        });
        let mut again = part_into(
            home.folder(),
            &kit,
            Arc::clone(&intake) as Arc<dyn Intake>,
            60_000,
        );
        daemon.start(&mut again);
        daemon.within("the line is given again, and that is said", || {
            intake.refused.load(Ordering::SeqCst) >= 3
                && daemon
                    .diagnosed()
                    .contains("the queue of the store is full")
        });
        assert!(
            again.held() == [session]
                && folder.join(KEPT).exists()
                && left_pending(&folder) == usize::from(stop),
            "a session is let go with a line not kept: look at SessionSink in crates/hive/src/daemon/launched/part.rs"
        );
        intake.full.store(false, Ordering::SeqCst);
        if stop || ends {
            daemon.within("the session is let go", || {
                again.held().is_empty() && left_pending(&folder) == 0
            });
        }
        daemon.within("each line is kept", || {
            intake.taken.by_one(session) == stream_lines(&folder).len()
        });
    }
}

/// Where the person prompts a session after a stop that was left at its bound, the prompt wins: the
/// stop is taken away before the prompt is sent, and no later start ends the session.
#[test]
fn a_prompt_after_a_stop_left_at_its_bound_wins_over_it() {
    let home = Home::new("launched-part-later-will").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
    left_kept(
        &daemon,
        launched,
        &[("sessions.stop", session, serde_json::json!({}))],
    );
    let own = busy_keeper(&folder);
    harness_seems_gone(&folder);
    let mut again = part_into(home.folder(), &kit, Arc::new(Taken::default()), 1_500);
    daemon.start(&mut again);
    daemon.within("the stop is left", || {
        daemon.diagnosed().contains("is left to the next start")
    });
    assert_eq!(left_pending(&folder), 1);
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt reaches the session, and the stop goes", || {
        replays(&folder, COUNT) == 1
            && left_pending(&folder) == 0
            && daemon
                .diagnosed()
                .contains("is given up: the person prompted the session after it")
    });
    drop(again);
    let mut last = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut last);
    daemon
        .ask(&last, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the session goes on after the next start", || {
        replays(&folder, CARRY) == 1
    });
    assert_eq!(last.held(), [session]);
}

/// Of the commands that a killed daemon left, the last will of the person counts: a prompt after
/// every stop takes them away, and the prompt before them is not sent; a stop after the prompt ends
/// the session, and each file goes.
#[test]
fn the_last_of_a_stop_and_a_prompt_kept_for_the_next_start_wins() {
    for prompt_last in [true, false] {
        let home = Home::new("launched-part-last-will").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
        let stop = ("sessions.stop", session, serde_json::json!({}));
        let prompt = |row| ("sessions.prompt", session, text(row));
        let asked = if prompt_last {
            [prompt(COUNT), stop.clone(), stop, prompt(CARRY)]
        } else {
            [prompt(COUNT), stop.clone(), prompt(CARRY), stop]
        };
        left_kept(&daemon, launched, &asked);
        let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut again);
        daemon.within("each command is seen to", || left_pending(&folder) == 0);
        daemon.within("the last will is done", || {
            if prompt_last {
                replays(&folder, CARRY) == 1
            } else {
                again.held().is_empty() && !folder.join(REACH).exists()
            }
        });
        assert_eq!(replays(&folder, COUNT), 0, "a prompt before a stop is sent");
        assert_eq!(
            replays(&folder, CARRY),
            usize::from(prompt_last),
            "look at prompted_since in crates/hive/src/daemon/launched/part.rs"
        );
        assert_eq!(folder.join(REACH).exists(), prompt_last);
        if prompt_last {
            daemon.within("the prompt before the stops is said as not sent", || {
                daemon
                    .diagnosed()
                    .contains("is not sent: the person stopped the session after it")
            });
        }
    }
}

/// What a daemon killed as it wrote a command left of the write holds the text of a prompt: the next
/// start removes it, in the folder of a session that is held and of one that is let go.
#[test]
fn what_a_cut_write_of_a_command_left_is_removed_at_the_start() {
    let home = Home::new("launched-part-cut-write").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, _, folder) = one_session(&home, &kit, turns(2));
    drop(launched);
    let let_go = home.folder().join(SESSIONS).join("let-go");
    let left = [&folder, &let_go].map(|folder| {
        let pending = folder.join(PENDING);
        std::fs::create_dir_all(&pending).expect("the folder");
        let left = pending.join("00000000000000000003-cut.json.new");
        std::fs::write(&left, b"{\"act\":\"prompt\",\"text\":\"Pi").expect("the file");
        left
    });
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    assert_eq!(left.map(|left| left.exists()), [false, false]);
}

/// A prompt that the session took before the kill, as its stream says, is not said as not sent, and
/// one that it did not take is.
#[test]
fn a_prompt_that_the_session_took_before_the_kill_is_not_said_as_not_sent() {
    for (stop, let_go) in [(false, false), (false, true), (true, false)] {
        let home = Home::new("launched-part-took").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        let mut asked = vec![
            ("sessions.prompt", session, text(COUNT)),
            ("sessions.prompt", session, text(COUNT)),
        ];
        if stop {
            asked.push(("sessions.stop", session, serde_json::json!({})));
        }
        left_kept(&daemon, launched, &asked);
        let files = pending_files(&folder);
        let (took, not) = (prompt_in(&files[0]), prompt_in(&files[1]));
        last_turn(&daemon, &folder);
        // The harness gives a prompt back under its id; the fake one draws another.
        let line = serde_json::json!({
            "type": "user",
            "uuid": took.reported(),
            "message": { "role": "user", "content": COUNT },
        });
        let mut stream = std::fs::read_to_string(folder.join(STREAM)).expect("the stream");
        stream.push_str(&format!("{line}\n"));
        std::fs::write(folder.join(STREAM), stream).expect("the stream");
        if let_go {
            std::fs::remove_file(folder.join(KEPT)).expect("an earlier daemon let it go");
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut again);
        daemon.within("the prompts are kept no more", || {
            left_pending(&folder) == 0
        });
        let said = |prompt: &ExternalId| daemon.diagnosed().contains(&*prompt.reported());
        if stop || let_go {
            daemon.within("the prompt that the session did not take is said", || {
                said(&not)
            });
        } else {
            daemon.within("the prompt that the session did not take is said", || {
                daemon.diagnosed().contains("is not sent: ")
            });
            assert_eq!(daemon.diagnosed().matches("is not sent: ").count(), 1);
        }
        assert!(
            !said(&took),
            "a prompt that the session took is said as not sent: look at took in crates/hive/src/daemon/launched/part.rs"
        );
    }
}

/// Whether the session `session` in `folder` asked on its stream for the permission of the call
/// `call`, and `taken` took what was made of that line, by when the control holds the request.
fn asked_for(taken: &Taken, session: SessionId, folder: &Path, call: &str) -> bool {
    stream_lines(folder)
        .iter()
        .position(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .is_ok_and(|value| value["request"]["tool_use_id"].as_str() == Some(call))
        })
        .is_some_and(|at| taken.count(session) > at)
}

/// The `behavior` of each verdict on a permission that reached the harness installed in `kit`, in
/// the order in which they reached it.
fn verdicts(kit: &Path) -> Vec<String> {
    Installed::at(kit.to_owned())
        .reached()
        .iter()
        .filter_map(|line| serde_json::from_str::<Reached>(line).ok())
        .filter_map(|reached| serde_json::from_str::<serde_json::Value>(&reached.what).ok())
        .filter(|sent| sent["type"].as_str() == Some("control_response"))
        .map(|sent| {
            sent["response"]["response"]["behavior"]
                .as_str()
                .unwrap_or("none")
                .to_owned()
        })
        .collect()
}

/// An event in the log of `daemon` that stands for the record of an answer: the last event of the log
/// again, under an id of its own, but no end of a session, which would then have two.
fn a_record(daemon: &Daemon) -> EventId {
    let mut stores = daemon
        .memory
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let texts = events(&stores.written.reader());
    let mut event: serde_json::Value = (texts
        .iter()
        .rev()
        .map(|text| serde_json::from_str(text).expect("JSON")))
    .find(|event: &serde_json::Value| event["kind"] != "session.ended")
    .expect("an event");
    let count = u8::try_from(texts.len()).expect("a short log");
    let id = EventId::new(at(), [count; RANDOM_BYTES]);
    event["id"] = serde_json::json!(id.to_string());
    stores
        .written
        .append(vec![event.to_string()])
        .expect("the record is written");
    id
}

/// Hands `answers` the person's verdict on the call `call` of `session`, recorded in the log of
/// `daemon` by an event of its own, and gives where the part tells what became of it.
fn answer(
    daemon: &Daemon,
    answers: &Answers,
    session: SessionId,
    call: &str,
    verdict: PermissionVerdict,
) -> Result<mpsc::Receiver<Outcome>, NotHeld> {
    answer_of(a_record(daemon), answers, session, call, verdict)
}

/// [`answer`], recorded by the event `record`.
fn answer_of(
    record: EventId,
    answers: &Answers,
    session: SessionId,
    call: &str,
    verdict: PermissionVerdict,
) -> Result<mpsc::Receiver<Outcome>, NotHeld> {
    let judged = match verdict {
        PermissionVerdict::Allow => Judged::Yes {
            shown: SHOWN.into(),
        },
        PermissionVerdict::Deny => Judged::No,
    };
    judged_of(record, answers, session, call, judged)
}

/// [`answer_of`], with what the person was shown of the call.
fn judged_of(
    record: EventId,
    answers: &Answers,
    session: SessionId,
    call: &str,
    judged: Judged,
) -> Result<mpsc::Receiver<Outcome>, NotHeld> {
    let (told, became) = mpsc::channel();
    answers.answer(
        record,
        session,
        ExternalId::from_reported(call).expect("an id of a call"),
        judged,
        move |answered| {
            let _ = told.send(answered);
        },
    )?;
    Ok(became)
}

/// What became of an answer that the part took.
fn became(handed: Result<mpsc::Receiver<Outcome>, NotHeld>) -> Outcome {
    handed
        .expect("the session is held")
        .recv_timeout(WAIT)
        .expect("the part tells what became of each answer: look at Answer in crates/hive/src/daemon/launched/part.rs")
}

/// The input of the call of [`asks`], as the fake harness writes it on its stream.
const SHOWN: &str = r#"{"input":"git push"}"#;

/// The step in which a session asks for the permission of the call `id` of `tool`.
fn asks(id: &str, tool: &str) -> Step {
    Step::Permission {
        id: id.into(),
        tool: tool.into(),
        input: "git push".into(),
    }
}

/// A session, launched by a part of its own, that plays `steps` after its brief, the first of
/// which asks for the permission of the call `call-1`: it has asked.
fn asking(
    home: &Home,
    kit: &Path,
    steps: Vec<Step>,
) -> (Daemon, Launched, SessionId, PathBuf, Arc<Taken>) {
    let mut all = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
    ];
    all.extend(steps);
    let daemon = Daemon::new(home.folder()).with_kit(kit, all);
    let taken = Arc::new(Taken::default());
    let launched = part(every_seam(home.folder()), kit, &taken);
    asking_of(home, daemon, launched, taken)
}

/// [`asking`], of `launched` in `daemon`, which has the script.
fn asking_of(
    home: &Home,
    daemon: Daemon,
    mut launched: Launched,
    taken: Arc<Taken>,
) -> (Daemon, Launched, SessionId, PathBuf, Arc<Taken>) {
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
    daemon.within("the session asks for its first permission", || {
        asked_for(&taken, session, &folder, "call-1")
    });
    (daemon, launched, session, folder, taken)
}

/// Writes `data`, which `source` told of the turn `turn` of `session`, into the log of `daemon`: of the
/// `worker`, or else of the own agent of the session.
fn written(
    daemon: &Daemon,
    session: SessionId,
    worker: Option<AgentId>,
    turn: TurnId,
    source: Source,
    data: Data,
) {
    let mut stores = daemon
        .memory
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let texts = events(&stores.written.reader());
    let of_the_session = texts
        .iter()
        .filter_map(|text| text.parse::<ReadEvent>().ok())
        .find_map(|event| match event {
            ReadEvent::Read(event) if event.session == Some(session) => Some(event),
            _ => None,
        })
        .expect("an event of the session");
    let count = u8::try_from(texts.len()).expect("a short log");
    let event = Event::new(EventFields {
        id: match &data {
            Data::PermissionRequested(Requested {
                harness_id: Some(call),
                ..
            }) => EventId::derived(&EventKey {
                session,
                kind: KindName::of::<Requested>(),
                harness_id: call.clone(),
            }),
            _ => EventId::new(at(), [count; RANDOM_BYTES]),
        },
        at: Timestamp::from_unix_millis(at().unix_millis() + i64::from(count)).expect("a time"),
        node: of_the_session.node,
        source,
        run: of_the_session.run,
        agent: worker.or(of_the_session.agent),
        session: Some(session),
        turn: Some(turn),
        actor: None,
        data,
    })
    .expect("an event of a turn");
    stores
        .written
        .append(vec![serde_json::to_string(&event).expect("JSON")])
        .expect("the event is written");
    // The log of the part reads what is committed.
    stores.commit();
}

/// A launched session asks for the permission of a call before the daemon holds that call, as where the
/// hook that tells of it still waits in the spool. The part looks at the request again until the
/// daemon holds the call, and gives it to the intake then, though the session writes nothing more. One
/// whose call does not come within half a minute reaches the intake without it, in the last turn that the log
/// names, and the daemon's log says so: a turn goes on after an end where a hook of the person keeps the
/// agent going, and the hooks of its start or of all of it can be lost. Each reaches the intake once, and
/// the person's yes reaches the session.
#[test]
fn a_request_that_a_session_wrote_before_its_call_is_held_reaches_the_intake_later() {
    let starts = |prompt| {
        (
            prompt,
            Data::TurnStarted(turn::Started { harness_id: None }),
        )
    };
    let ends = |prompt| {
        let cause = TurnEndCause::Finished {};
        (prompt, Data::TurnEnded(turn::Ended::of(cause)))
    };
    let another = Data::PermissionRequested(Requested {
        harness_id: None,
        class: None,
        tool: ExternalId::from_reported("Bash").expect("a word"),
    });
    asked_early(None, vec![]);
    for (expected, told) in [
        ("prompt-1", vec![starts("prompt-1")]),
        ("prompt-1", vec![starts("prompt-1"), ends("prompt-1")]),
        (
            "prompt-2",
            vec![starts("prompt-1"), ends("prompt-1"), ("prompt-2", another)],
        ),
        (
            "prompt-2",
            vec![starts("prompt-1"), starts("prompt-2"), ends("prompt-1")],
        ),
        (
            "prompt-1",
            vec![starts("prompt-1"), starts("worker-prompt")],
        ),
        ("hive-untold", vec![]),
        ("prompt-1", vec![ends("prompt-1")]),
    ] {
        asked_early(Some(expected), told);
    }
}

/// The request of the test above. Where its call is `lost`, it is raised in the turn of that name, after
/// the log took `told` of the turns so named, one of a worker where its name says so, and where it is not,
/// the daemon holds the call later.
fn asked_early(lost: Option<&str>, told: Vec<(&str, Data)>) {
    let comes = lost.is_none();
    let home = Home::new("launched-part-early").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        Step::Await(Awaited::Answer),
        Step::End { exit: 0 },
    ];
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let held = HeldLater(Arc::default(), home.folder().to_owned());
    let taken = Arc::new(Taken::default());
    let launched = part_observing(
        held.clone(),
        every_seam(home.folder()),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[Capability::AnswerPermission],
    );
    let (daemon, launched, session, _, taken) = asking_of(&home, daemon, launched, taken);
    let pass = |millis| {
        clock.advance(hive_core::time::Duration::from_millis(millis).expect("a duration"));
    };
    let says = || {
        daemon
            .diagnosed()
            .matches("which the daemon does not hold")
            .count()
    };
    assert_eq!((taken.requested(session), says()), (vec![], 0));
    held.0.store(comes, Ordering::SeqCst);
    let turn = |prompt: &str| {
        let id = ExternalId::from_reported(prompt).expect("an id of a prompt");
        TurnId::derived(session, &id)
    };
    for (prompt, data) in told {
        let worker = ExternalId::from_reported("a worker").expect("an id of an agent");
        let worker = prompt
            .starts_with("worker")
            .then(|| AgentId::worker(session, &worker));
        written(&daemon, session, worker, turn(prompt), Source::Hook, data);
    }
    daemon.within(
        "the request reaches the intake: look at Listener in crates/hive/src/daemon/launched/part.rs",
        || {
            pass(1_000);
            !taken.requested(session).is_empty()
        },
    );
    let yes = PermissionVerdict::Allow;
    let answers = launched.answers();
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-1", yes)),
        Outcome::Reached
    );
    assert_eq!(taken.requested(session), ["call-1"], "once");
    daemon.within("the daemon's log says so", || says() == usize::from(!comes));
    let said = daemon.diagnosed();
    assert_eq!(says(), usize::from(!comes), "{said}");
    if let Some(expected) = lost {
        assert_eq!(
            taken.asked_in(session),
            [Some(turn(expected))],
            "{expected}: look at last_turn in crates/hive/src/daemon/launched/part.rs"
        );
    }
    assert_eq!(
        said.contains("the person is asked by what"),
        !comes,
        "{said}"
    );
}

/// A launched session whose process ends while it waits for a permission of a call that the daemon does
/// not hold: nobody is asked on its behalf half a minute later, and the daemon's log says so. It names the call
/// as the daemon's context lets the log name it.
#[test]
fn a_request_of_a_session_that_ended_is_not_raised() {
    let home = Home::new("launched-part-over").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        Step::End { exit: 1 },
    ];
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let taken = Arc::new(Taken::default());
    let masks = Masks::default();
    let launched = part_observing(
        masks.clone(),
        every_seam(home.folder()),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[Capability::AnswerPermission],
    );
    let (daemon, _launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
    daemon.within("the keeper of the session goes", || {
        !folder.join(REACH).exists()
    });
    let pass = || clock.advance(hive_core::time::Duration::from_millis(100).expect("a duration"));
    daemon.within(
        "the daemon's log says that nobody was asked: look at runs in crates/hive/src/daemon/launched/part.rs",
        || {
            pass();
            daemon
                .diagnosed()
                .contains("the permission of its call call-of-a-secret and waits no longer")
        },
    );
    assert_eq!(taken.requested(session), Vec::<String>::new());
    assert!(!daemon.diagnosed().contains("call-1"));
    let read = masks.read.load(Ordering::SeqCst);
    assert!(read > 0, "the part has the daemon's context read its lines");
}

/// A part that starts again and whose keeper gives the stream on no further than to a request says of that one
/// that whether it waits is not known. It does not say that nobody was asked, since the part before it may
/// have asked the person.
#[test]
fn a_request_whose_stream_is_not_read_to_where_it_stood_is_said_in_the_daemons_log() {
    let home = Home::new("launched-part-rest").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        asks("call-2", "Bash"),
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ];
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let taken = Arc::new(Taken::default());
    let first = part_into(
        home.folder(),
        &kit,
        Arc::clone(&taken) as Arc<dyn Intake>,
        AGAIN_MOST,
    );
    let (daemon, launched, session, folder, _) = asking_of(&home, daemon, first, taken);
    daemon.within("the session asks twice", || {
        let lines = stream_lines(&folder);
        lines
            .iter()
            .filter(|line| line.contains("can_use_tool"))
            .count()
            == 2
    });
    drop(launched);
    let (own, _) = lossy_keeper(&folder, Loses::Rest);
    let taken = Arc::new(Taken::default());
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&taken) as Arc<dyn Intake>,
        AGAIN_MOST,
    );
    daemon.start(&mut again);
    daemon.within(
        "the daemon's log says so: look at left in crates/hive/src/daemon/launched/part.rs",
        || {
            daemon
                .diagnosed()
                .contains("its call call-1, and whether it still waits is not known")
        },
    );
    let said = daemon.diagnosed();
    assert!(!said.contains("call-2, and whether"), "{said}");
    assert!(!said.contains("nobody was asked"), "{said}");
    assert_eq!(taken.requested(session), Vec::<String>::new());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
}

/// A request that closes before the person is asked, while the log does not read: the daemon's log says so,
/// and that whether anybody was asked is not known.
#[test]
fn a_request_that_closes_while_the_log_does_not_read_is_said_as_not_known() {
    let home = Home::new("launched-part-unread-log").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ];
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let taken = Arc::new(Taken::default());
    let launched = part_observing(
        HeldLater::default(),
        every_seam(home.folder()),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[Capability::AnswerPermission],
    );
    let (daemon, _launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
    daemon.within("the turn of the session ends", || {
        std::fs::read_to_string(folder.join(STREAM))
            .is_ok_and(|stream| stream.contains(r#""type":"result""#))
    });
    {
        let stores = daemon.memory.0.lock();
        let stores = stores.unwrap_or_else(PoisonError::into_inner);
        stores.unread.store(true, Ordering::SeqCst);
    }
    daemon.within(
        "the daemon's log says so: look at say_unasked in crates/hive/src/daemon/launched/part.rs",
        || {
            clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a duration"));
            daemon.diagnosed().contains(
                "closed requests of a permission, and whether anybody was asked is not known",
            )
        },
    );
    let said = daemon.diagnosed();
    assert!(!said.contains("nobody was asked"), "{said}");
    assert_eq!(taken.requested(session), Vec::<String>::new());
}

/// A launched session asks for permissions of calls that the daemon does not hold, and its turn ends before
/// the part looks for them. Nobody is asked any more, and the daemon's log says so of each once. It says
/// nothing of one that the log of the session holds, as of each that was asked before a restart, after
/// which the stream is read again: neither of one that names its call nor of one that cannot. An id of
/// two lines stays in the one line of the log, and one that is too long is cut there.
#[test]
fn a_request_that_closes_before_the_person_is_asked_is_said_in_the_daemons_log() {
    // Only a request that the stream told can be one that names no call.
    for (source, unread) in [(Source::LaunchStream, 0), (Source::Hook, 1)] {
        closed_unasked(source, unread);
    }
}

/// The log of the test above holds a request without its call that `source` told, and the daemon's log says
/// `unread` times that nobody was asked of the one that names no call.
fn closed_unasked(source: Source, unread: usize) {
    let home = Home::new("launched-part-unasked").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        asks("call-2", &"B".repeat(300)),
        asks("call-3", "Bash"),
        asks(&"z".repeat(300), "Bash"),
        asks("call-4\nof two lines", "Bash"),
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ];
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let taken = Arc::new(Taken::default());
    let launched = part_observing(
        HeldLater::default(),
        every_seam(home.folder()),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[Capability::AnswerPermission],
    );
    let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
    daemon.within("the turn of the session ends", || {
        std::fs::read_to_string(folder.join(STREAM))
            .is_ok_and(|stream| stream.contains(r#""type":"result""#))
    });
    let word = |word: &str| ExternalId::from_reported(word).expect("a word");
    let turn = TurnId::derived(session, &word("prompt-1"));
    let told = [
        (Some(word("call-1")), "Bash", Source::LaunchStream),
        (None, "unread", source),
    ];
    for (harness_id, tool, source) in told {
        let requested = Requested {
            harness_id,
            class: None,
            tool: word(tool),
        };
        let data = Data::PermissionRequested(requested);
        written(&daemon, session, None, turn, source, data);
    }
    let pass = || clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a duration"));
    let says = |call: &str| {
        let line = format!("the permission of its call {call} and waits no longer");
        daemon.diagnosed().matches(&line).count()
    };
    daemon.within(
        "the daemon's log says that nobody was asked: look at say_unasked in crates/hive/src/daemon/launched/part.rs",
        || {
            pass();
            // They are said in the order of their ids, so the one that is too long comes last, where it is said.
            says(r"call-4\nof two lines") > 0 && says(&"z".repeat(ExternalId::MAX_LEN)) == unread
        },
    );
    pass();
    assert_eq!(
        ["call-1", "call-2", "call-3", r"call-4\nof two lines"].map(says),
        [0, unread, 1, 1],
        "{}",
        daemon.diagnosed()
    );
    assert_eq!(
        says(&"z".repeat(300)),
        0,
        "an id that is too long is not cut"
    );
    assert_eq!(says(&"z".repeat(ExternalId::MAX_LEN)), unread);
    assert_eq!(taken.requested(session), Vec::<String>::new());
    // Every request is of the past to the next part, and nothing but its end wakes the look at it.
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part_observing(
        HeldLater::default(),
        every_seam(home.folder()),
        Arc::clone(&taken) as Arc<dyn Intake>,
        helper(&kit, AGAIN_MOST),
        &[Capability::AnswerPermission],
    );
    daemon.start(&mut again);
    daemon.within(
        "the next part says it again: look at unasked in crates/hive/src/daemon/launched/part.rs",
        || {
            pass();
            says("call-3") == 2
        },
    );
}

/// The values that a vault of a test guards, the second once the person put it there, each with the name
/// of its handle.
const PLANTED: [(&str, &str); 2] = [
    ("vault:shop/first", "planted-first-value"),
    ("vault:shop/second", "planted-second-value"),
];

/// A vault of a test that guards the first of [`PLANTED`], and both once it is set.
struct Growing {
    home: PathBuf,
    grown: Arc<AtomicBool>,
}

impl Guarded for Growing {
    /// The files of a home without a vault are another mark than none.
    fn mark(&self) -> Mark {
        if self.grown.load(Ordering::SeqCst) {
            VaultOf(self.home.clone()).mark()
        } else {
            Mark::default()
        }
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let guarded = 1 + usize::from(self.grown.load(Ordering::SeqCst));
        Ok(guarding(&PLANTED[..guarded]))
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// The matcher of a vault that guards `values`.
fn guarding(values: &[(&str, &str)]) -> Matcher {
    let key = MatchKey::from_bytes([7; 32]);
    let mut known = hive_vault::matcher::Known::under(key.id());
    for (handle, value) in values {
        let handle = Handle::try_from((*handle).to_owned()).expect("a handle");
        let prints = hive_vault::matcher::Known::prints_of(&key, &handle, value.as_bytes());
        known.put(&handle, prints.expect("a long value"));
    }
    Matcher::of(key, known)
}

/// A vault of a test that cannot be read until it is opened. As with a store of the system that was locked,
/// no file of it changes as it opens.
struct Locked(Arc<AtomicBool>);

impl Guarded for Locked {
    /// The files of a home without a vault are another mark than none.
    fn mark(&self) -> Mark {
        VaultOf("no-home".into()).mark()
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        if self.0.load(Ordering::SeqCst) {
            Ok(guarding(&PLANTED))
        } else {
            Err(Closed("locked".into()))
        }
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// A step in which the harness asks whether it may run a command that holds `value`.
fn holding(call: &str, value: &str) -> Step {
    Step::Permission {
        id: call.into(),
        tool: "Bash".into(),
        input: format!("deploy --with {value}"),
    }
}

/// The line of the stream of `folder` by which the session asked for the permission of `call`.
fn line_of(folder: &Path, call: &str) -> String {
    let named = format!("{call:?}");
    (stream_lines(folder).into_iter())
        .find(|line| line.contains("can_use_tool") && line.contains(&named))
        .expect("the line of the request")
}

/// The keeper of a session that the part takes up again is handed what the vault holds then. Where the
/// vault cannot be read the session is taken up all the same, the log says by what it is searched, and it
/// is handed over once the vault opens.
#[test]
fn a_session_that_the_part_takes_up_again_is_searched_by_what_the_vault_holds_then() {
    let home = Home::new("launched-part-seeks").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(
        &kit,
        vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            holding("call-1", PLANTED[0].1),
            Step::Await(Awaited::Answer),
            holding("call-2", PLANTED[0].1),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    let taken = Arc::new(Taken::default());
    let first = part(every_seam(home.folder()), &kit, &taken);
    let (mut daemon, first, session, folder, _) = asking_of(&home, daemon, first, taken);
    assert!(
        line_of(&folder, "call-1").contains(PLANTED[0].1),
        "no vault guards it yet"
    );
    let said = |what: &str| {
        format!("what the session {session} writes is searched for secrets by what {what}")
    };
    let before = said("its keeper was given before");
    let now = said("the vault and sanitizer.toml hold now");
    assert!(!daemon.diagnosed().contains(&before));
    drop(first);
    let clock = SimulatedClock::new(SystemClock.now());
    daemon.clock = Arc::new(clock.clone());
    let opens = Arc::new(AtomicBool::new(false));
    let vault = Box::new(Locked(Arc::clone(&opens)));
    let mut seams = every_seam(home.folder());
    seams.sanitizer = Some(HomeSanitizer::over(vault, Arc::new(clock.clone())));
    let taken = Arc::new(Taken::default());
    let mut again = part(seams, &kit, &taken);
    daemon.start(&mut again);
    let second = || {
        let second = hive_core::time::Duration::from_millis(1_000);
        clock.advance(second.expect("a duration"));
    };
    daemon.within("the log says by what the session is searched", || {
        second();
        daemon.diagnosed().contains(&before)
    });
    assert_eq!(again.held(), [session]);
    assert!(!daemon.diagnosed().contains(&now));
    opens.store(true, Ordering::SeqCst);
    daemon.within("the keeper is asked again until it took it", || {
        second();
        daemon.diagnosed().contains(&now)
    });
    assert_eq!(
        daemon.diagnosed().matches(&before).count(),
        1,
        "the log says the same at each ask: look at HandedOver::told in crates/hive/src/daemon/launched/seeking.rs"
    );
    let judged = became(judged_of(
        a_record(&daemon),
        &again.answers(),
        session,
        "call-1",
        Judged::No,
    ));
    assert_eq!(judged, Outcome::Reached);
    daemon.within("the session goes on after the no", || {
        asked_for(&taken, session, &folder, "call-2")
    });
    let line = line_of(&folder, "call-2");
    assert!(
        line.contains(PLANTED[0].0) && !line.contains(PLANTED[0].1),
        "{line}"
    );
    drop(again);
    // A daemon that is given no sanitizer launches nothing, and says what it does not look for in a session
    // that it holds from before.
    let without = "not for what sanitizer.toml adds";
    assert!(!daemon.diagnosed().contains(without));
    let mut seams = every_seam(home.folder());
    seams.sanitizer = None;
    let mut again = part(seams, &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within("the log says what is not looked for", || {
        daemon.diagnosed().contains(without)
    });
    assert_eq!(again.held(), [session]);
}

/// A value that the person puts into the vault while a session runs is masked in what the session writes
/// from the next look on: a second later by the clock of the daemon, and for no longer than a keeper takes to
/// be told of it. What was written before stays as it is.
#[test]
fn a_value_that_comes_into_the_vault_while_a_session_runs_is_masked_from_the_next_look_on() {
    /// How often the session asks, a twentieth of a second apart, for a keeper that is told late.
    const ASKS: usize = 200;
    let home = Home::new("launched-part-grows").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let grown = Arc::new(AtomicBool::new(false));
    let vault = Growing {
        home: home.folder().to_owned(),
        grown: Arc::clone(&grown),
    };
    let mut steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
    ];
    for n in 1..=ASKS {
        steps.push(holding(&format!("call-{n}"), PLANTED[1].1));
        steps.push(Step::Await(Awaited::Answer));
    }
    steps.push(Step::End { exit: 0 });
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let clock = SimulatedClock::new(SystemClock.now());
    daemon.clock = Arc::new(clock.clone());
    let taken = Arc::new(Taken::default());
    let mut seams = every_seam(home.folder());
    seams.sanitizer = Some(HomeSanitizer::over(
        Box::new(vault),
        Arc::new(clock.clone()),
    ));
    let launched = part(seams, &kit, &taken);
    let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
    let answers = launched.answers();
    // The line of the request behind that of `n`.
    let next = |n: usize| {
        let call = format!("call-{n}");
        let judged = judged_of(a_record(&daemon), &answers, session, &call, Judged::No);
        assert_eq!(became(judged), Outcome::Reached);
        let call = format!("call-{}", n + 1);
        daemon.within("the session asks again", || {
            asked_for(&taken, session, &folder, &call)
        });
        line_of(&folder, &call)
    };
    let is_masked = |line: &str| {
        assert_ne!(
            line.contains(PLANTED[1].0),
            line.contains(PLANTED[1].1),
            "{line}"
        );
        line.contains(PLANTED[1].0)
    };
    grown.store(true, Ordering::SeqCst);
    assert!((1..4).all(|n| !is_masked(&next(n))), "the clock stands");
    let look = hive_core::time::Duration::from_millis(LOOK).expect("a duration");
    clock.advance(look);
    let (_open, pause) = mpsc::channel::<()>();
    let first = (4..ASKS - 1).find(|&n| {
        let _ = pause.recv_timeout(Duration::from_millis(50));
        is_masked(&next(n))
    });
    let first = first.expect(
        "one look is enough: look at Seeker::run in crates/hive/src/daemon/launched/seeking.rs",
    );
    assert!(is_masked(&next(first + 1)));
    let in_the_clear = |line: &String| line.contains(PLANTED[1].1);
    assert!(
        stream_lines(&folder).iter().any(in_the_clear),
        "what was written stays"
    );
    assert!(!daemon.diagnosed().contains(PLANTED[1].1));
}

/// A keeper that takes the connection and says nothing holds up no other: the one of another session is handed
/// what changed at the same look.
#[test]
fn a_keeper_that_says_nothing_holds_up_no_other_that_is_handed_a_value() {
    let home = Home::new("launched-part-two-grow").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, _, _) = one_session(&home, &kit, turns(1));
    daemon
        .ask(
            &launched,
            "sessions.launch",
            None,
            &launch_body("Pick the pears."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    daemon.within("the other session is launched", || {
        launched.held().len() == 2
    });
    let folders: Vec<(SessionId, PathBuf)> = kept_folders(home.folder()).into_iter().collect();
    for (_, folder) in &folders {
        daemon.within("each session takes its brief", || {
            !prompts_taken(folder).is_empty()
        });
    }
    drop(launched);
    let clock = SimulatedClock::new(at());
    daemon.clock = Arc::new(clock.clone());
    let grown = Arc::new(AtomicBool::new(false));
    let vault = Growing {
        home: home.folder().to_owned(),
        grown: Arc::clone(&grown),
    };
    let mut seams = every_seam(home.folder());
    seams.sanitizer = Some(HomeSanitizer::over(
        Box::new(vault),
        Arc::new(clock.clone()),
    ));
    let mut again = part(seams, &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within("each keeper took what the vault holds", || {
        again.handed().len() == 2
    });
    // The silent one is the first in the order of the ids, in which they are asked.
    let [(_, silent), (other, _)] = &folders[..] else {
        panic!("two sessions are kept");
    };
    let (listener, own) = in_the_place_of(silent);
    listener.set_nonblocking(true).expect("the port");
    grown.store(true, Ordering::SeqCst);
    clock.advance(hive_core::time::Duration::from_millis(LOOK).expect("a duration"));
    let mut held = None;
    daemon.within("the silent keeper is asked", || {
        held = listener.accept().ok().map(|(stream, _)| stream);
        held.is_some()
    });
    let mut held = held.expect("a connection");
    daemon.within("the other keeper took what the vault holds now", || {
        again.handed() == [*other]
    });
    // The silent one was not given up before that: its connection still stands.
    held.set_nonblocking(true)
        .expect("a look that waits for nothing");
    let mut asked = [0; 4096];
    let ends = loop {
        match held.read(&mut asked) {
            Ok(0) => break None,
            Ok(_) => {}
            Err(why) => break Some(why.kind()),
        }
    };
    assert_eq!(ends, Some(io::ErrorKind::WouldBlock));
    std::fs::write(silent.join(REACH), own).expect("the reach");
    drop(held);
    drop(listener);
    let second = hive_core::time::Duration::from_millis(LOOK).expect("a duration");
    daemon.within("the first one is asked again until it took it", || {
        clock.advance(second);
        again.handed().len() == 2
    });
}

/// What a launched session writes is stored with the handle in the place of a value. A yes to a call that
/// holds one is refused with its reason and the call waits on, since the session would run another call than
/// it asked for.
#[test]
fn a_session_that_the_part_holds_stores_no_value_of_the_vault() {
    let home = Home::new("launched-part-masked").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let vault = Growing {
        home: home.folder().to_owned(),
        grown: Arc::new(AtomicBool::new(true)),
    };
    let daemon = Daemon::new(home.folder()).with_kit(
        &kit,
        vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            holding("call-1", PLANTED[0].1),
            Step::Await(Awaited::Answer),
            holding("call-2", PLANTED[1].1),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    let taken = Arc::new(Taken::default());
    let mut seams = every_seam(home.folder());
    seams.sanitizer = Some(HomeSanitizer::over(Box::new(vault), Arc::new(SystemClock)));
    let launched = part(seams, &kit, &taken);
    let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
    let answers = launched.answers();
    let given = |call: &str, judged| {
        became(judged_of(
            a_record(&daemon),
            &answers,
            session,
            call,
            judged,
        ))
    };
    let first = line_of(&folder, "call-1");
    assert!(
        first.contains(PLANTED[0].0) && first.ends_with(r#""hive_masked":true}"#),
        "{first}"
    );
    let shown = serde_json::from_str::<serde_json::Value>(&first).expect("a line of JSON")["request"]
        ["input"]
        .to_string();
    for shown in [shown, SHOWN.to_owned()] {
        assert_eq!(
            given("call-1", Judged::Yes { shown }),
            Outcome::HoldsASecret,
            "a yes to a call with a handle in the place of its value: look at answer in crates/hive/src/daemon/launched/part.rs"
        );
    }
    assert_eq!(verdicts(&kit), [""; 0], "a yes to another call is sent");
    daemon.within("the daemon's log says why", || {
        daemon.diagnosed().contains("the call holds a secret")
    });
    assert_eq!(given("call-1", Judged::No), Outcome::Reached);
    daemon.within("the session goes on after the no", || {
        asked_for(&taken, session, &folder, "call-2")
    });
    assert!(line_of(&folder, "call-2").contains(PLANTED[1].0));
    assert_eq!(given("call-2", Judged::No), Outcome::Reached);
    daemon.within("the session ends", || !folder.join(REACH).exists());
    let stored = stream_lines(&folder).join("\n");
    for (_, value) in PLANTED {
        assert!(
            !stored.contains(value),
            "the stream holds a value: {stored}"
        );
        assert!(!daemon.diagnosed().contains(value));
    }
}

/// A launched session asks for two permissions and then a question. The person's yes and no, each
/// handed under the harness's id of its call, reach the session once each and in no event of the
/// part's own, and the caller is told so. An answer to a call that does not wait, one whose event
/// the log does not hold, a second answer to a call and a yes to a question send nothing, and each
/// is told as what it is. One to a session that the part does not hold is refused.
#[test]
fn the_persons_answers_reach_the_launched_session_that_asked_and_no_other() {
    let home = Home::new("launched-part-answer").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, taken) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            asks("call-2", "Bash"),
            Step::Await(Awaited::Answer),
            asks("call-3", hive_claude::steer::QUESTION_TOOL),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    let answers = launched.answers();
    let (yes, no) = (PermissionVerdict::Allow, PermissionVerdict::Deny);
    // Each record of an answer repeats the last event, so the log holds one kind of the part's own.
    let kinds_before = daemon.memory.kinds();

    let other = SessionId::new(at(), [9; RANDOM_BYTES]);
    assert_eq!(
        answer(&daemon, &answers, other, "call-1", yes).err(),
        Some(NotHeld),
        "an answer to a session that the part does not hold is taken: look at Answers in crates/hive/src/daemon/launched/part.rs"
    );
    let unwritten = EventId::new(at(), [7; RANDOM_BYTES]);
    for (handed, expected) in [
        (
            answer(&daemon, &answers, session, "call-9", yes),
            Outcome::Gone,
        ),
        (
            answer_of(unwritten, &answers, session, "call-1", yes),
            Outcome::NotReached,
        ),
    ] {
        assert_eq!(became(handed), expected, "{}", daemon.said());
    }
    daemon.within(
        "the daemon's log names the call of an answer not sent",
        || {
            daemon.diagnosed().contains("call-9")
                && daemon.diagnosed().lines().any(|line| {
                    line.contains("the answer to the call call-1")
                        && line.contains(&session.to_string())
                        && line.contains(&unwritten.to_string())
                })
        },
    );
    assert_eq!(
        verdicts(&kit),
        [""; 0],
        "an answer that nothing waits for is sent"
    );

    // The person was shown another call than the one that waits. The daemon's log quotes neither.
    let shown = SHOWN.replace("git push", "git pull");
    let another = Judged::Yes { shown };
    assert_eq!(
        became(judged_of(
            a_record(&daemon),
            &answers,
            session,
            "call-1",
            another
        )),
        Outcome::ShownAnother,
        "a yes to another call than the one that was shown is not told as that: look at answer in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the daemon's log says why", || {
        daemon
            .diagnosed()
            .contains("the person was shown another input")
    });
    assert!(
        !daemon.diagnosed().contains("git pu"),
        "{}",
        daemon.diagnosed()
    );
    assert_eq!(verdicts(&kit), [""; 0], "a yes to another call is sent");

    let first = a_record(&daemon);
    assert_eq!(
        became(answer_of(first, &answers, session, "call-1", yes)),
        Outcome::Reached
    );
    daemon.within("the session goes on after the yes", || {
        asked_for(&taken, session, &folder, "call-2")
    });
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-1", no)),
        Outcome::AlreadyAnswered(first)
    );
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-2", no)),
        Outcome::Reached
    );
    daemon.within("the session goes on after the no", || {
        asked_for(&taken, session, &folder, "call-3")
    });
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-3", yes)),
        Outcome::AsksAQuestion
    );
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-3", no)),
        Outcome::Reached
    );
    daemon.within("the session ends", || !folder.join(REACH).exists());
    assert_eq!(launched.held(), [session], "the session is not held");
    assert_eq!(
        became(answer(&daemon, &answers, session, "call-4", yes)),
        Outcome::Gone,
        "an answer to a session that ended by itself is not told as gone"
    );
    // Its own end is the one event that the part adds.
    daemon.within("its end is recorded", || !ends(&daemon).is_empty());
    let mut kinds = daemon.memory.kinds();
    kinds.retain(|kind| kind != "session.ended");
    assert_eq!(ends(&daemon), ["closed"]);
    assert!(
        kinds.starts_with(&kinds_before)
            && kinds[kinds_before.len()..]
                .iter()
                .all(|kind| Some(kind) == kinds_before.last())
            && kinds.len() == kinds_before.len() + 9,
        "the part wrote an event of an answer, which the caller records"
    );
    assert_eq!(
        verdicts(&kit),
        ["allow", "deny", "deny"],
        "the session was not given each verdict once, in the order handed"
    );
    drop(launched);
    assert_eq!(
        answer(&daemon, &answers, session, "call-2", yes).err(),
        Some(NotHeld),
        "a part that does not run takes an answer"
    );
}

/// An answer handed as the part started again, before it read the session's stream up to the call,
/// is held until it did, and then reaches the session. Another start later, while the tool that the
/// yes allowed still runs, the reading opens the call again, and a second answer does not reach the
/// session.
#[test]
fn an_answer_waits_for_the_stream_after_a_restart_and_a_second_never_reaches_the_session() {
    let home = Home::new("launched-part-answer-again").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let intake = Arc::new(Gated {
        taken: Arc::default(),
        closed: session,
        open: AtomicBool::new(false),
        handed: AtomicUsize::new(0),
    });
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    let first = a_record(&daemon);
    let handed = answer_of(
        first,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    )
    .expect("the session is held");
    daemon.within("the part says that the answer waits", || {
        daemon.said().contains("is not read again yet")
    });
    assert!(
        handed.try_recv().is_err() && verdicts(&kit).is_empty(),
        "an answer is given up before the stream was read: look at Worker::answer in crates/hive/src/daemon/launched/part.rs"
    );
    intake.open.store(true, Ordering::SeqCst);
    assert_eq!(became(Ok(handed)), Outcome::Reached, "{}", daemon.said());
    daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
    drop(again);

    let mut later = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut later);
    // Another answer is told so whatever it says, the same yes again too.
    for verdict in [PermissionVerdict::Deny, PermissionVerdict::Allow] {
        assert_eq!(
            became(answer(
                &daemon,
                &later.answers(),
                session,
                "call-1",
                verdict
            )),
            Outcome::AlreadyAnswered(first),
            "look at once in crates/hive/src/daemon/launched/keeper.rs: {}",
            daemon.said()
        );
    }
    daemon
        .ask(&later, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the session takes its prompt and ends", || {
        !folder.join(REACH).exists()
    });
    assert_eq!(
        verdicts(&kit),
        ["allow"],
        "a call that was answered took a second verdict"
    );
}

/// An answer that still waits as the session is stopped, or as the part stops, is told as not given,
/// and the daemon's log names its call.
#[test]
fn an_answer_that_waits_as_its_session_or_the_part_stops_is_told_as_not_given() {
    for stops_the_session in [true, false] {
        let home = Home::new("launched-part-answer-stop").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, _, _) = asking(
            &home,
            &kit,
            vec![
                asks("call-1", "Bash"),
                Step::Await(Awaited::Answer),
                Step::End { exit: 0 },
            ],
        );
        drop(launched);
        let intake = Arc::new(Gated {
            taken: Arc::default(),
            closed: session,
            open: AtomicBool::new(false),
            handed: AtomicUsize::new(0),
        });
        let mut again = part_into(
            home.folder(),
            &kit,
            Arc::clone(&intake) as Arc<dyn Intake>,
            60_000,
        );
        daemon.start(&mut again);
        let handed = answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within("the part says that the answer waits", || {
            daemon.said().contains("is not read again yet")
        });
        let kept = if stops_the_session {
            daemon
                .ask(
                    &again,
                    "sessions.stop",
                    Some(session),
                    &serde_json::json!({}),
                )
                .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
            Some(again)
        } else {
            drop(again);
            None
        };
        assert_eq!(
            became(handed),
            Outcome::NotReached,
            "stops the session: {stops_the_session}"
        );
        daemon.within("the daemon's log says that the answer is not sent", || {
            daemon.said().lines().any(|line| {
                line.contains("the answer to the call call-1") && line.contains("is not sent:")
            })
        });
        assert_eq!(verdicts(&kit), [""; 0]);
        intake.open.store(true, Ordering::SeqCst);
        drop(kept);
    }
}

/// An answer handed after a stop that has not ended the session, and before a prompt that wins over
/// that stop, was not stopped by it: it reaches the session, and then the prompt does.
#[test]
fn an_answer_after_a_stop_that_a_later_prompt_took_away_reaches_the_session() {
    let home = Home::new("launched-part-answer-later").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::FollowUp),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    // The clock stands, so that the stop is not tried again before the prompt is there.
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let taken = Arc::new(Taken::default());
    let mut launched = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut launched);
    daemon.within("the stream is read again", || {
        asked_for(&taken, session, &folder, "call-1")
    });
    let own = busy_keeper(&folder);
    daemon
        .ask(
            &launched,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop waits for the keeper", || {
        daemon.diagnosed().contains("; it is tried again")
    });
    let handed = answer(
        &daemon,
        &launched.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    );
    daemon
        .ask(&launched, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the answer is tried in the place of the stop", || {
        daemon.diagnosed().matches("; it is tried again").count() == 2
    });
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    let handed = handed.expect("the session is held");
    let mut told = None;
    daemon.within("the answer is tried again as the clock goes on", || {
        clock.advance(hive_core::time::Duration::from_millis(10_000).expect("a duration"));
        told = handed.try_recv().ok();
        told.is_some()
    });
    assert_eq!(
        told,
        Some(Outcome::Reached),
        "an answer after the stop went with it: look at prompted_since in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    assert_eq!(verdicts(&kit), ["allow"]);
    assert_eq!(launched.held(), [session]);
}

/// A harness whose declaration names no answer to a permission from outside takes none through the
/// part, so the caller is told that at once and not only the daemon's log.
#[test]
fn an_answer_that_the_harness_does_not_take_from_outside_is_refused_at_once() {
    let home = Home::new("launched-part-no-answer").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, _) = one_session(&home, &kit, turns(1));
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part_able(
        every_seam(home.folder()),
        taken,
        helper(&kit, AGAIN_MOST),
        &[Capability::FollowUp],
    );
    daemon.start(&mut again);
    assert_eq!(again.held(), [session], "the session is not held again");
    assert_eq!(
        answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow
        )
        .err(),
        Some(NotHeld),
        "an answer that the declaration does not name is taken: look at Answers in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The actor of a rule.
fn a_rule() -> Actor {
    Actor::Rule {
        rule: "tidy".parse().expect("a name"),
        project: None,
    }
}

/// A prompt that no person asked for takes no stop away: not one that waits, not one that an earlier
/// daemon kept, and not one that was left at its bound. It is said as not sent.
#[test]
fn a_prompt_of_a_rule_takes_no_stop_of_the_person_away() {
    let home = Home::new("launched-part-rule").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    let of_the_person = recording(
        &launched,
        "sessions.stop",
        Some(session),
        &serde_json::json!({}),
    )
    .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    let of_the_rule = asked_by(
        &launched.commands(),
        &a_rule(),
        "sessions.prompt",
        Some(session),
        &text(COUNT),
    )
    .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    drop(launched);
    for recording in [of_the_person, of_the_rule] {
        daemon
            .memory
            .run(|writing| recording.record(writing))
            .expect("the record is written");
    }
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within(
        "the stop ends the session: look at prompted_since in crates/hive/src/daemon/launched/part.rs",
        || again.held().is_empty() && left_pending(&folder) == 0,
    );
    assert_eq!(replays(&folder, COUNT), 0);
    daemon.within("the prompt is said as not sent", || {
        daemon
            .diagnosed()
            .contains("is not sent: the session is stopped first")
    });
}

/// A stop left at its bound stays kept behind a prompt of a rule, which is not sent, and goes for a
/// prompt of the person.
#[test]
fn a_prompt_of_a_rule_after_a_stop_left_at_its_bound_is_not_sent() {
    let home = Home::new("launched-part-rule-bound").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let mut keeper = helper(&kit, 60_000);
    keeper.act_most = 1;
    let mut again = part_kept_by(
        every_seam(home.folder()),
        &Arc::new(Taken::default()),
        keeper,
    );
    harness_seems_gone(&folder);
    daemon.start(&mut again);
    let own = busy_keeper(&folder);
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop is left to the next start", || {
        daemon.diagnosed().contains("is left to the next start")
    });
    std::fs::write(folder.join(REACH), own).expect("the reach");
    let prompt = asked_by(
        &again.commands(),
        &a_rule(),
        "sessions.prompt",
        Some(session),
        &text(CARRY),
    )
    .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon
        .memory
        .run(|writing| prompt.record(writing))
        .expect("the record is written");
    daemon.within("the prompt of the rule is said as not sent", || {
        daemon
            .diagnosed()
            .contains("which only a prompt of the person takes away")
    });
    assert_eq!(left_pending(&folder), 1, "the stop is kept no longer");
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt of the person is sent", || {
        replays(&folder, COUNT) == 1 && left_pending(&folder) == 0
    });
    assert_eq!(replays(&folder, CARRY), 0);
}

/// A session of three turns that a stop of the running part ended, while its intake takes no line of
/// it, so that it is still held: the intake, the part, a prompt that was checked before the stop, the
/// session and its folder.
fn stopped_and_held(
    home: &Home,
    kit: &Path,
) -> (Daemon, Arc<Gated>, Launched, Recording, SessionId, PathBuf) {
    let (daemon, launched, session, folder) = one_session(home, kit, turns(3));
    drop(launched);
    let intake = Arc::new(Gated {
        taken: Arc::new(Taken::default()),
        closed: session,
        open: AtomicBool::new(false),
        handed: AtomicUsize::new(0),
    });
    let mut again = part_into(
        home.folder(),
        kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stream is followed", || {
        intake.handed.load(Ordering::SeqCst) > 0
    });
    let prompt = recording(&again, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop ends the session", || !folder.join(REACH).exists());
    (daemon, intake, again, prompt, session, folder)
}

/// Whether `part` refuses a prompt for the session `session`, as one that a stop ended.
fn refused_as_ended(part: &Launched, session: SessionId) -> bool {
    recording(part, "sessions.prompt", Some(session), &text(CARRY)).is_err_and(|answer| {
        answer.status == 422
            && String::from_utf8_lossy(&answer.body).contains("was stopped and has ended")
    })
}

/// A prompt asked once a stop ended its session, while the session is still held for the lines of its
/// stream, is refused. So is one that was checked before the end and is recorded after it: it takes nothing away
/// of the stop, and the session is let go.
#[test]
fn a_prompt_after_a_stop_that_ended_the_session_does_not_take_the_stop_away() {
    let home = Home::new("launched-part-after-end").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, intake, again, prompt, session, folder) = stopped_and_held(&home, &kit);
    daemon.within(
        "a prompt is refused: look at stopped in crates/hive/src/daemon/launched/part.rs",
        || refused_as_ended(&again, session),
    );
    let refused = daemon.memory.run(|writing| prompt.record(writing));
    let Ok(Decided::Refused(refused)) = refused else {
        panic!(
            "a prompt is recorded that its session never takes: look at ends in crates/hive/src/daemon/launched/commands.rs"
        );
    };
    assert!(String::from_utf8_lossy(&refused.body).contains("was stopped and has ended"));
    intake.open.store(true, Ordering::SeqCst);
    daemon.within("the session is let go", || {
        again.held().is_empty() && left_pending(&folder) == 0
    });
    assert_eq!(recorded(&daemon, "session.prompted"), 0);
    assert_eq!(
        intake.taken.by_one(session),
        stream_lines(&folder).len(),
        "a line of the stopped session is lost: look at prompted_since in crates/hive/src/daemon/launched/part.rs"
    );
}

/// The next start of the part refuses such a prompt too, from the moment it runs: it knows the end by
/// the files of the session.
#[test]
fn a_prompt_for_a_session_that_a_stop_ended_before_a_kill_is_refused_by_the_next_start() {
    let home = Home::new("launched-part-ended-before").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, intake, again, _, session, folder) = stopped_and_held(&home, &kit);
    drop(again);
    let mut next = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut next);
    assert!(
        refused_as_ended(&next, session),
        "look at ended_by_a_stop in crates/hive/src/daemon/launched/part.rs"
    );
    intake.open.store(true, Ordering::SeqCst);
    daemon.within("the session is let go", || {
        next.held().is_empty() && left_pending(&folder) == 0
    });
}

/// A prompt kept behind a stop, whose record the log does not hold since its daemon was killed before
/// it wrote it, takes nothing away of the stop, which ends the session at the next start.
#[test]
fn a_prompt_that_was_not_recorded_does_not_take_a_stop_away() {
    let home = Home::new("launched-part-unrecorded").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    left_kept(
        &daemon,
        launched,
        &[("sessions.stop", session, serde_json::json!({}))],
    );
    let prompt = Pending::Prompt {
        event: EventId::new(at(), [77; RANDOM_BYTES]),
        text: COUNT.into(),
        prompt: ExternalId::from_reported("0d6b4ff2-7c1e-4b3a-9f0e-5a2c8d7e1b64").expect("an id"),
        person: true,
    };
    std::fs::write(
        folder
            .join(PENDING)
            .join("00000000000000000009-unrecorded.json"),
        serde_json::to_vec(&prompt).expect("JSON"),
    )
    .expect("the file");
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within(
        "the stop ends the session: look at step in crates/hive/src/daemon/launched/part.rs",
        || again.held().is_empty() && left_pending(&folder) == 0 && !folder.join(REACH).exists(),
    );
    assert_eq!(replays(&folder, COUNT), 0, "an unrecorded prompt is sent");
}

/// A command is kept behind the last one kept, and not at the place that their number gives: the
/// first of them may be done and gone by then.
#[test]
fn a_command_kept_after_an_earlier_one_was_done_stands_last() {
    let home = Home::new("launched-part-place").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(5));
    let mut asked: Vec<Recording> = ["One.", "Two.", "Three.", "Four."]
        .iter()
        .map(|row| {
            recording(&launched, "sessions.prompt", Some(session), &text(row))
                .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status))
        })
        .collect();
    let last = asked.pop().expect("four prompts");
    drop(launched);
    let record = |recording: Recording| {
        daemon
            .memory
            .run(|writing| recording.record(writing))
            .expect("the record is written");
    };
    asked.into_iter().for_each(record);
    std::fs::remove_file(&pending_files(&folder)[0]).expect("the first is done");
    record(last);
    let places: Vec<u64> = pending_files(&folder)
        .iter()
        .filter_map(|file| file.file_name()?.to_str()?.split('-').next()?.parse().ok())
        .collect();
    assert_eq!(
        places,
        [2, 3, 4],
        "two commands share a place: look at keep_pending in crates/hive/src/daemon/launched/part.rs"
    );
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    daemon.within("each prompt reaches the session", || {
        prompts_taken(&folder).len() == 4
    });
    assert_eq!(prompts_taken(&folder)[1..], ["Two.", "Three.", "Four."]);
}

/// An interrupt asked while a prompt waits in its pause is tried at once, and not at the end of the
/// pause: the clock of the daemon stands.
#[test]
fn an_interrupt_does_not_wait_for_the_pause_of_a_prompt() {
    let home = Home::new("launched-part-wake").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
    drop(launched);
    daemon.clock = Arc::new(SimulatedClock::new(at()));
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the stream is followed", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    let own = busy_keeper(&folder);
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt waits", || {
        daemon.diagnosed().contains("; it is tried again")
    });
    daemon
        .ask(
            &again,
            "sessions.interrupt",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the interrupt is refused: {}", answer.status));
    daemon.within(
        "the interrupt is tried while the clock stands: look at join in crates/hive/src/daemon/launched/part.rs",
        || daemon.diagnosed().contains("it is not tried again"),
    );
    std::fs::write(folder.join(REACH), own).expect("the reach");
}

/// An interrupt whose record is not known to be kept is not sent, and is said: a later try would cut
/// a later turn.
#[test]
fn an_interrupt_whose_record_is_not_known_to_be_kept_is_said_and_not_sent() {
    let home = Home::new("launched-part-interrupt-unknown").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let full = Arc::new(Full {
        memory: Arc::clone(&daemon.memory),
        full: AtomicBool::new(true),
    });
    daemon.writer = Arc::clone(&full) as Arc<dyn Write>;
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut again);
    for (route, body) in [
        ("sessions.prompt", text(COUNT)),
        ("sessions.interrupt", serde_json::json!({})),
    ] {
        daemon
            .ask(&again, route, Some(session), &body)
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    }
    daemon.within("the interrupt is said as not sent", || {
        daemon
            .diagnosed()
            .contains("is not sent: its record is not known to be kept")
    });
    full.full.store(false, Ordering::SeqCst);
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("so does the one after it", || replays(&folder, CARRY) == 1);
    assert!(
        !answered_interrupt(&folder),
        "an interrupt whose record was not known to be kept is sent: look at interrupt_ahead in crates/hive/src/daemon/launched/part.rs"
    );
}

/// An intake that takes the first `to` lines of the session `closed`, and holds the next one until
/// the test lets it take more.
struct Halted {
    taken: Arc<Taken>,
    closed: SessionId,
    to: AtomicUsize,
    handed: AtomicUsize,
}

impl Halted {
    fn new(closed: SessionId, to: usize) -> Arc<Self> {
        Arc::new(Self {
            taken: Arc::default(),
            closed,
            to: AtomicUsize::new(to),
            handed: AtomicUsize::new(0),
        })
    }
}

impl Intake for Halted {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        let handed = self.handed.fetch_add(1, Ordering::SeqCst);
        let (_open, pause) = mpsc::channel::<()>();
        while session == self.closed && handed >= self.to.load(Ordering::SeqCst) {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        self.taken.take(session, observed)
    }
}

/// The ids of the requests of the harness on the stream of the session in `folder`, each with its
/// line.
fn requests(folder: &Path) -> Vec<(usize, String)> {
    stream_lines(folder)
        .iter()
        .enumerate()
        .filter_map(|(at, line)| {
            let value = serde_json::from_str::<serde_json::Value>(line).ok()?;
            (value["type"].as_str() == Some("control_request"))
                .then(|| Some((at, value["request_id"].as_str()?.to_owned())))?
        })
        .collect()
}

/// The ids of the requests that the harness installed in `kit` was given an answer to.
fn answered_requests(kit: &Path) -> Vec<String> {
    Installed::at(kit.to_owned())
        .reached()
        .iter()
        .filter_map(|line| serde_json::from_str::<Reached>(line).ok())
        .filter_map(|reached| serde_json::from_str::<serde_json::Value>(&reached.what).ok())
        .filter(|sent| sent["type"].as_str() == Some("control_response"))
        .filter_map(|sent| sent["response"]["request_id"].as_str().map(str::to_owned))
        .collect()
}

/// An answer handed while the stream is read again waits until it was read to its end, though the
/// reading has opened the call: one whose turn ended takes nothing and is told as gone, and one that
/// was asked again takes the answer under the request that waits. The line at which the reading
/// halts is the request, or the last of the stream, which closes or opens the call and is not taken
/// yet.
#[test]
fn an_answer_in_the_reading_after_a_restart_goes_to_no_request_that_the_session_closed() {
    for (asks_again, at_the_last) in [(false, false), (false, true), (true, false), (true, true)] {
        let home = Home::new("launched-part-halted").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let mut steps = vec![asks("call-1", "Bash"), Step::Stop];
        if asks_again {
            steps.extend([asks("call-1", "Bash"), Step::Await(Awaited::Answer)]);
        }
        steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
        let (daemon, launched, session, folder, _) = asking(&home, &kit, steps);
        daemon.within("the turn ended", || {
            requests(&folder).len() == if asks_again { 2 } else { 1 }
                && stream_lines(&folder)
                    .iter()
                    .any(|line| line.contains("\"type\":\"result\""))
        });
        let asked = requests(&folder);
        drop(launched);
        let halts = if at_the_last {
            stream_lines(&folder).len() - 1
        } else {
            asked[0].0
        };
        let intake = Halted::new(session, halts);
        let mut again = part_into(
            home.folder(),
            &kit,
            Arc::clone(&intake) as Arc<dyn Intake>,
            60_000,
        );
        daemon.start(&mut again);
        daemon.within("the reading halts", || {
            intake.handed.load(Ordering::SeqCst) == halts + 1
        });
        let handed = answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within(
            "the answer waits for the reading: look at Worker::answer in crates/hive/src/daemon/launched/part.rs, and at took in spawn.rs",
            || daemon.diagnosed().contains("is not read again yet"),
        );
        intake.to.store(usize::MAX, Ordering::SeqCst);
        let expected = if asks_again {
            (Outcome::Reached, vec![asked[1].1.clone()])
        } else {
            (Outcome::Gone, Vec::new())
        };
        let told = became(handed);
        // The keeper wrote the yes, and the harness takes it a moment later.
        daemon.within("the harness takes what it is given", || {
            answered_requests(&kit).len() >= expected.1.len()
        });
        assert_eq!(
            (told, answered_requests(&kit)),
            expected,
            "asks again: {asks_again}, at the last line: {at_the_last}"
        );
    }
}

/// A part that starts again reads the stream of its session from the start. A request that the session
/// closed before is given to nobody a second time, though the daemon still holds its call, and one that
/// still waits is given once. Where the session ended while no part ran, none is given.
#[test]
fn a_part_that_starts_again_tells_only_the_requests_that_still_wait() {
    for (asks_again, ends) in [(false, false), (true, false), (true, true)] {
        let home = Home::new("launched-part-past").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let mut steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            asks("call-1", "Bash"),
            Step::Stop,
        ];
        if asks_again {
            steps.extend([asks("call-1", "Bash"), Step::Await(Awaited::Answer)]);
        }
        steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
        let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
        let held = HeldLater(Arc::default(), home.folder().to_owned());
        held.0.store(true, Ordering::SeqCst);
        let part = |taken: &Arc<Taken>| {
            part_observing(
                held.clone(),
                every_seam(home.folder()),
                Arc::clone(taken) as Arc<dyn Intake>,
                helper(&kit, AGAIN_MOST),
                &[Capability::AnswerPermission],
            )
        };
        let taken = Arc::new(Taken::default());
        let first = part(&taken);
        let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, first, taken);
        let expected = if asks_again { 2 } else { 1 };
        daemon.within("the session has asked, and its turn ended", || {
            taken.requested(session).len() == expected
                && stream_lines(&folder)
                    .iter()
                    .any(|line| line.contains("\"type\":\"result\""))
        });
        drop(launched);
        if ends {
            drop(Ends(home.folder().to_owned()));
            // The keeper answers an end a moment before it tells its followers of it. Until it is gone, the next
            // part takes the session up as one that runs.
            daemon.within("its keeper goes", || !folder.join(REACH).exists());
        }
        let expected = if ends { 1 } else { expected };
        let past = stream_lines(&folder).len();
        let taken = Arc::new(Taken::default());
        let mut again = part(&taken);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || taken.count(session) >= past);
        let waits = || taken.requested(session).len() == expected - 1;
        daemon.within(
            "what still waits is told: look at caught_up in crates/hive-claude/src/launch/control.rs, and at written in spawn.rs",
            waits,
        );
        if ends {
            daemon.within("the part lets the session go", || {
                !folder.join(REACH).exists()
            });
        }
        assert_eq!(
            taken.requested(session),
            vec!["call-1"; expected - 1],
            "asks again: {asks_again}, ends: {ends}"
        );
    }
}

/// A launched session that ends by itself, with no hook that tells of it, has one end in the log, by the exit
/// code of its harness, and none more after a restart of the daemon.
#[test]
fn a_session_that_ends_by_itself_has_one_end_by_its_exit_code() {
    for (exit, cause) in [(0, "closed"), (1, "crashed")] {
        let home = Home::new("launched-part-own-end").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            Step::Await(Awaited::FollowUp),
            Step::End { exit },
        ];
        let (daemon, launched, session, folder) = one_session(&home, &kit, steps);
        assert!(ends(&daemon).is_empty(), "it has an end while it runs");
        daemon
            .ask(&launched, "sessions.prompt", Some(session), &text(CARRY))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
        daemon.within(
            "the end is recorded: look at Ender in crates/hive/src/daemon/launched/part.rs",
            || !ends(&daemon).is_empty(),
        );
        daemon.within("its keeper goes", || !folder.join(REACH).exists());
        drop(launched);
        let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut again);
        daemon.within("the part lets the session go", || again.held().is_empty());
        assert_eq!(ends(&daemon), [cause], "exit {exit}");
        let end = of_kind(&daemon, "session.ended").remove(0);
        let launch = of_kind(&daemon, "session.launched").remove(0);
        assert_eq!(
            (end.run, end.agent, end.session, end.node),
            (launch.run, launch.agent, launch.session, launch.node)
        );
    }
}

/// A launched session that ended while no daemon ran is recorded as lost by the next start, before the part lets
/// it go, unless the log holds an end of it, as one that a hook told. The loss is at the last time that the
/// session showed life, and at that of its launch where the log holds no start of it, but never later than the
/// clock, as where that was set back.
#[test]
fn a_session_that_ended_while_no_daemon_ran_is_recorded_as_lost_before_it_is_let_go() {
    for (told, hooked, set_back) in [
        (false, true, false),
        (false, true, true),
        (false, false, false),
        (true, false, false),
    ] {
        let home = Home::new("launched-part-end-unseen").expect("a folder");
        let kit = installed(home.folder());
        let (mut daemon, launched, _, folder) = one_session(&home, &kit, turns(1));
        let mut lives = of_kind(&daemon, "session.launched").remove(0).at;
        if hooked {
            let named = folder.file_name().and_then(|name| name.to_str());
            let id = ExternalId::from_reported(named.expect("the harness's id")).expect("an id");
            let source = r#","source":"startup""#;
            hook(&daemon, &launched, &id, "SessionStart", source);
            let prompt = r#","prompt":"Pick the apples.""#;
            let versions = launched.versions();
            hook_after(&daemon, versions, 60_000, &id, "UserPromptSubmit", prompt);
            lives = (at()
                .checked_add(hive_core::time::Duration::from_millis(60_000).expect("a minute")))
            .expect("a time");
        }
        drop(launched);
        drop(Ends(home.folder().to_owned()));
        daemon.within("its keeper goes", || !folder.join(REACH).exists());
        let clock = after_the_start(30_000);
        if set_back {
            lives = clock.now();
            daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        }
        if told {
            let stop = vec![stop_of(&of_kind(&daemon, "session.launched").remove(0))];
            daemon.memory.run(|writing| {
                writing.writer().append(stop).expect("the store takes it");
            });
        } else {
            // A log that takes nothing: the session stays kept for the next start.
            daemon.writer = Arc::new(TakesNothing) as Arc<dyn Write>;
            let mut refused = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
            daemon.start(&mut refused);
            daemon.within("the daemon says that the end is not recorded", || {
                daemon.diagnosed().contains("is not recorded yet")
            });
            assert_eq!(refused.held().len(), 1, "it is let go without an end");
            drop(refused);
            daemon.writer = Arc::clone(&daemon.memory) as Arc<dyn Write>;
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        daemon.start(&mut again);
        daemon.within("its end stands", || !ends(&daemon).is_empty());
        daemon.within("the part lets the session go", || {
            clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
            again.held().is_empty()
        });
        assert_eq!(ends(&daemon), [if told { "stopped" } else { "lost" }]);
        if !told {
            let lost = of_kind(&daemon, "session.ended").remove(0);
            assert_eq!(lost.at, lives, "hooked: {hooked}, set back: {set_back}");
        }
    }
}

/// An end that stands no more counts for nothing: a session that went on after it, and then ends by itself, has
/// a second one. Where the first was a stop that no person prompted the session after, as where a line of its
/// stream came after the record of the stop, the second is that stop again, by who stopped it. A prompt of a rule
/// changes nothing of that.
#[test]
fn a_session_that_went_on_after_its_end_has_an_end_that_stands() {
    let person = Actor::Person {
        person: PersonId::new(at(), [5; RANDOM_BYTES]),
    };
    for (stopped, prompted, cause) in [
        (true, None, "stopped"),
        (true, Some(&person), "closed"),
        (true, Some(&a_rule()), "stopped"),
        (false, None, "closed"),
    ] {
        let case = format!("stopped: {stopped}, prompted: {prompted:?}");
        let home = Home::new("launched-part-end-again").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        let named = folder.file_name().and_then(|name| name.to_str());
        let id = ExternalId::from_reported(named.expect("the harness's id")).expect("an id");
        hook(
            &daemon,
            &launched,
            &id,
            "SessionStart",
            r#","source":"startup""#,
        );
        let launch = of_kind(&daemon, "session.launched").remove(0);
        if stopped {
            let stop = vec![stop_of(&launch)];
            daemon.memory.run(|writing| {
                writing.writer().append(stop).expect("the store takes it");
            });
        } else {
            hook(
                &daemon,
                &launched,
                &id,
                "SessionEnd",
                r#","reason":"other""#,
            );
        }
        assert_eq!(ends(&daemon).len(), 1, "{case}");
        let versions = launched.versions();
        let prompt = r#","prompt":"Pick the apples.""#;
        hook_after(&daemon, versions, 60_000, &id, "UserPromptSubmit", prompt);
        let record = prompted.map(|by| {
            let commands = launched.commands();
            asked_by(
                &commands,
                by,
                "sessions.prompt",
                Some(session),
                &text(CARRY),
            )
        });
        if let Some(record) = record {
            let record = record.unwrap_or_else(|answer| panic!("{case}: {}", answer.status));
            let kept = daemon.memory.run(|writing| record.record(writing));
            assert!(matches!(kept, Ok(Decided::Recorded { .. })), "{case}");
        } else {
            let line = hive_claude::steer::prompt(CARRY, None);
            let reach: Reach = serde_json::from_slice(
                &std::fs::read(folder.join(REACH)).expect("the reach of the keeper"),
            )
            .expect("the reach reads");
            let sent = hive::daemon::launched::keeper::ask(&reach, &Ask::Send { line, by: None });
            sent.expect("the keeper")
                .read_line(&mut String::new())
                .expect("its answer");
        }
        daemon.within(
            "the second end is recorded: look at Ender::end in crates/hive/src/daemon/launched/part.rs",
            || ends(&daemon).len() == 2,
        );
        assert_eq!(ends(&daemon)[1], cause, "{case}");
        let last = of_kind(&daemon, "session.ended").remove(1);
        assert_eq!(last.actor.is_some(), cause == "stopped", "{case}");
    }
}

/// A harness that a signal ended is recorded as killed, where the part follows its stream.
#[cfg(unix)]
#[test]
fn a_session_whose_harness_is_killed_ends_as_killed() {
    let home = Home::new("launched-part-end-killed").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, _, folder) = one_session(&home, &kit, turns(1));
    let record: Record =
        serde_json::from_slice(&std::fs::read(folder.join(TREE)).expect("the record of its tree"))
            .expect("the record reads");
    let killed = std::process::Command::new("kill")
        .args(["-KILL", &record.harness.to_string()])
        .status();
    assert!(killed.is_ok_and(|status| status.success()), "no kill");
    daemon.within("the end is recorded", || !ends(&daemon).is_empty());
    assert_eq!(ends(&daemon), ["killed"], "look at signalled in keeper.rs");
    drop(launched);
}

/// The writer of the test that takes no job.
struct TakesNothing;

/// The writer of a store that takes no event while the test says so, and does every other job.
struct TakesNoEvent {
    memory: Arc<Memory>,
    refuses: AtomicBool,
}

impl TakesNoEvent {
    fn before(memory: &Arc<Memory>) -> Arc<Self> {
        Arc::new(Self {
            memory: Arc::clone(memory),
            refuses: AtomicBool::new(false),
        })
    }
}

impl Write for TakesNoEvent {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if !self.refuses.load(Ordering::SeqCst) {
            return self.memory.write(job);
        }
        let reader = {
            let mut stores = (self.memory.0.lock()).unwrap_or_else(PoisonError::into_inner);
            stores.commit();
            stores.written.reader()
        };
        let empty = StoreId::new(hive_core::clock::Draw::given(at(), [22; RANDOM_BYTES]));
        let mut refusing = Refusing(MemoryStore::new(empty));
        job(&mut OverStore::new(&mut refusing, reader)).map_err(NotWritten::Store)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// A clock that stands `millis` milliseconds after the time of the tests.
fn after_the_start(millis: u64) -> Arc<SimulatedClock> {
    let clock = Arc::new(SimulatedClock::new(at()));
    clock.advance(hive_core::time::Duration::from_millis(millis).expect("a duration"));
    clock
}

/// The harness's id of the session that `folder` holds.
fn id_in(folder: &Path) -> ExternalId {
    let named = folder.file_name().and_then(|name| name.to_str());
    ExternalId::from_reported(named.expect("the harness's id")).expect("an id")
}

/// A stop whose recorded end was taken back, since the session went on before the stop was done, lets the
/// session go once an end of it stands again, and not while the log takes none. That end is by who asked for the
/// stop that the part did, whoever else stopped the session meanwhile.
#[test]
fn a_stop_lets_its_session_go_once_an_end_of_it_stands() {
    let home = Home::new("launched-part-stop-stands").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    let id = id_in(&folder);
    let source = r#","source":"startup""#;
    hook(&daemon, &launched, &id, "SessionStart", source);
    drop(launched);
    let refusing = TakesNoEvent::before(&daemon.memory);
    let writer = Holding::before(&(Arc::clone(&refusing) as Arc<dyn Write>));
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut again);
    writer.holds.store(true, Ordering::SeqCst);
    let asked = writer.waits.load(Ordering::SeqCst);
    let nothing = serde_json::json!({});
    (daemon.ask(&again, "sessions.stop", Some(session), &nothing))
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the thread of the stop asks for its record", || {
        writer.waits.load(Ordering::SeqCst) > asked
    });
    // A rule stops the session too, before the stop of the person is done.
    let by_rule = Event::new(EventFields {
        actor: Some(a_rule()),
        ..(*of_kind(&daemon, "session.launched").remove(0)).clone()
    });
    let stop = vec![stop_of(&by_rule.expect("an event of a rule"))];
    daemon.memory.run(|writing| {
        writing.writer().append(stop).expect("the store takes it");
    });
    let prompt = r#","prompt":"Pick the apples.""#;
    hook_after(
        &daemon,
        again.versions(),
        60_000,
        &id,
        "UserPromptSubmit",
        prompt,
    );
    refusing.refuses.store(true, Ordering::SeqCst);
    writer.holds.store(false, Ordering::SeqCst);
    daemon.within("the end is refused", || {
        let said = daemon.diagnosed();
        said.contains("is stopped, and its end is not recorded yet") || again.held().is_empty()
    });
    assert_eq!(
        again.held(),
        [session],
        "it is let go with no end that stands: look at Worker::stop in crates/hive/src/daemon/launched/part.rs"
    );
    refusing.refuses.store(false, Ordering::SeqCst);
    daemon.within("the part lets the session go", || again.held().is_empty());
    assert_eq!(ends(&daemon), ["stopped", "stopped", "stopped"]);
    let last = of_kind(&daemon, "session.ended").remove(2);
    assert!(
        matches!(last.actor, Some(Actor::Person { .. })),
        "the end is not of who asked for the stop that was done: {:?}: look at Ender::end_of in crates/hive/src/daemon/launched/part.rs",
        last.actor
    );
}

/// A session that the person stopped ends `stopped`, by the person, whatever the hooks of its harness told after
/// the record of the stop: the first one of a session that was stopped as it started, which is taken as a resume,
/// and the one of its end, which tells that it closed. So it is where the part stops the harness, and where the
/// harness ended before the next start of the part does the stop.
#[test]
fn a_session_that_was_stopped_ends_so_whatever_its_hooks_tell() {
    for (alive, starts_after, end_told) in [
        (true, true, false),
        (true, true, true),
        (true, false, true),
        (false, true, false),
        (false, true, true),
        (false, false, true),
    ] {
        let case = format!("alive: {alive}, starts after: {starts_after}, end told: {end_told}");
        let home = Home::new("launched-part-stop-hooks").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        drop(launched);
        let own = Arc::clone(&daemon.writer);
        let writer = Holding::before(&own);
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let taken = Arc::new(Taken::default());
        let mut next = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut next);
        daemon.within("the stream is read again", || {
            taken.count(session) == stream_lines(&folder).len()
        });
        let versions = next.versions();
        let id = id_in(&folder);
        if !starts_after {
            let start = r#","source":"startup""#;
            hook(&daemon, &next, &id, "SessionStart", start);
        }
        writer.holds.store(true, Ordering::SeqCst);
        let asked = writer.waits.load(Ordering::SeqCst);
        let nothing = serde_json::json!({});
        (daemon.ask(&next, "sessions.stop", Some(session), &nothing))
            .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
        daemon.within("the thread of the stop asks for its record", || {
            writer.waits.load(Ordering::SeqCst) > asked
        });
        if starts_after {
            // The daemon takes a start behind an end for a resume, whatever the harness calls it.
            let (versions, start) = (versions.clone(), r#","source":"resume""#);
            hook_after(&daemon, versions, 2_000, &id, "SessionStart", start);
            assert_eq!(recorded(&daemon, "session.resumed"), 1, "{case}");
        }
        if end_told {
            let reason = r#","reason":"other""#;
            hook_after(&daemon, versions, 3_000, &id, "SessionEnd", reason);
            assert_eq!(standing_end(&daemon, session), Some(EndCause::Closed {}));
        }
        if alive {
            writer.holds.store(false, Ordering::SeqCst);
        } else {
            let commands = next.commands();
            std::thread::scope(|scope| {
                scope.spawn(|| next.stop());
                daemon.within("the part takes no command", || {
                    asked_of(&commands, "sessions.interrupt", Some(session), &nothing).is_err()
                });
                writer.holds.store(false, Ordering::SeqCst);
            });
            assert_eq!(left_pending(&folder), 1, "the stop is not kept: {case}");
            last_turn(&daemon, &folder);
            daemon.writer = own;
            next = part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut next);
        }
        daemon.within("the part lets the session go", || next.held().is_empty());
        assert_eq!(
            standing_end(&daemon, session),
            Some(EndCause::Stopped {}),
            "{case}: {:?}: look at Ender::end_of in crates/hive/src/daemon/launched/part.rs",
            ends(&daemon)
        );
        let last = of_kind(&daemon, "session.ended").pop().expect("an end");
        assert!(last.actor.is_some(), "the stop names nobody: {case}");
    }
}

/// How the session ended, by the end that stands in the tree of what the store of `daemon` holds.
fn standing_end(daemon: &Daemon, session: SessionId) -> Option<EndCause> {
    let mut stores = daemon.memory.0.lock().expect("the store");
    stores.commit();
    let tree = tree_of(&stores);
    let (_, agent) = tree.run_and_agent(session)?;
    let sessions = tree.sessions(agent);
    let record = sessions.iter().find(|record| record.id == session)?;
    record.end.as_ref().map(|end| end.cause)
}

/// A prompt of the person that was checked before the harness is stopped, and comes to its record after that, is refused,
/// and a hook that comes late takes the stop back no more: the session ends `stopped`.
#[test]
fn a_prompt_that_comes_while_the_session_is_stopped_takes_no_stop_back() {
    let home = Home::new("launched-part-stop-late-prompt").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let lines = stream_lines(&folder).len();
    let halted = Halted::new(session, lines - 1);
    let intake = Arc::clone(&halted) as Arc<dyn Intake>;
    let mut next = part_into(home.folder(), &kit, intake, 60_000);
    daemon.start(&mut next);
    daemon.within("the last line of the stream waits", || {
        halted.handed.load(Ordering::SeqCst) == lines
    });
    let prompt = recording(&next, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    let nothing = serde_json::json!({});
    (daemon.ask(&next, "sessions.stop", Some(session), &nothing))
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the harness is stopped", || !folder.join(REACH).exists());
    let start = r#","source":"resume""#;
    let id = id_in(&folder);
    hook_after(&daemon, next.versions(), 2_000, &id, "SessionStart", start);
    let kept = daemon.memory.run(|writing| prompt.record(writing));
    assert!(matches!(kept, Ok(Decided::Refused(_))));
    halted.to.store(usize::MAX, Ordering::SeqCst);
    daemon.within("the part lets the session go", || next.held().is_empty());
    assert_eq!(
        standing_end(&daemon, session),
        Some(EndCause::Stopped {}),
        "{:?}: look at Worker::stop in crates/hive/src/daemon/launched/part.rs",
        ends(&daemon)
    );
    assert!(!replayed(&folder, CARRY), "the prompt is sent");
}

/// A launched session that the person resumed by hand in a terminal, after its harness ended, runs in a process that
/// no keeper holds: the next start of the part lets it go and writes no loss of it. Where the log does not hold the
/// end of the harness that Hive started, the loss of that one stands before the resume, so that the log says whose
/// process runs the session now, and the session goes on. Where no hook told of the resume, it is lost.
#[test]
fn a_session_resumed_by_hand_is_not_lost_at_the_next_start() {
    for (seen, told, resumed, expected) in [
        (true, false, true, &["closed"][..]),
        (false, true, true, &["closed"]),
        (false, false, true, &["lost"]),
        (false, false, false, &["lost"]),
    ] {
        let case = format!("its end seen: {seen}, told by its hook: {told}, resumed: {resumed}");
        let home = Home::new("launched-part-by-hand").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        let id = id_in(&folder);
        let source = r#","source":"startup""#;
        hook(&daemon, &launched, &id, "SessionStart", source);
        let versions = launched.versions();
        if seen {
            (daemon.ask(&launched, "sessions.prompt", Some(session), &text(CARRY)))
                .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
            daemon.within("its end is recorded", || !ends(&daemon).is_empty());
            daemon.within("its keeper goes", || !folder.join(REACH).exists());
            drop(launched);
        } else {
            drop(launched);
            last_turn(&daemon, &folder);
        }
        if told {
            let reason = r#","reason":"other""#;
            hook_after(
                &daemon,
                versions.clone(),
                300_000,
                &id,
                "SessionEnd",
                reason,
            );
        }
        if resumed {
            let source = r#","source":"resume""#;
            hook_after(&daemon, versions, 600_000, &id, "SessionStart", source);
            assert_eq!(recorded(&daemon, "session.resumed"), 1, "{case}");
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut again);
        daemon.within("the part lets the session go", || again.held().is_empty());
        assert_eq!(
            ends(&daemon),
            expected,
            "{case}: look at Ender::end in crates/hive/src/daemon/launched/part.rs"
        );
        // The end that the keeper saw is by the clock of this machine, which is later than the hook of the test.
        if !seen {
            let stands = standing_end(&daemon, session);
            assert_eq!(stands.is_none(), resumed, "{case}: {stands:?}");
        }
        let stores = daemon.memory.0.lock().expect("the store");
        let tree = tree_of(&stores);
        let last = tree.processes(session).expect("it was launched");
        assert_eq!(last.is_hives(), !resumed, "{case}: whose process it is");
    }
}

/// The process of Hive goes while the daemon runs, beside a terminal of the person: it is killed with its keeper, or
/// alone, so that the keeper tells how it ended. Its end stands before the start of that terminal. So the session goes on
/// there, also after the next start of a part that holds it still.
#[test]
fn an_end_beside_a_terminal_is_that_of_hives_process_alone() {
    let killed = if cfg!(unix) { "killed" } else { "crashed" };
    for (with_its_keeper, cause) in [(true, "lost"), (false, killed)] {
        let home = Home::new("launched-part-beside").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(2));
        let (id, versions) = (id_in(&folder), launched.versions());
        let source = r#","source":"startup""#;
        hook(&daemon, &launched, &id, "SessionStart", source);
        let source = r#","source":"resume""#;
        hook_after(
            &daemon,
            versions.clone(),
            1_000,
            &id,
            "SessionStart",
            source,
        );
        let prompt = r#","prompt":"On in the terminal.""#;
        hook_after(&daemon, versions, 2_000, &id, "UserPromptSubmit", prompt);
        let read = |name| std::fs::read(folder.join(name)).expect("what the keeper left");
        let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach");
        let record: Record = serde_json::from_slice(&read(TREE)).expect("the record");
        if with_its_keeper {
            hive_testkit::fake::orphan::kill(reach.keeper);
            assert!(gone_within(reach.keeper), "the keeper goes");
        }
        if start_of(record.harness).is_some() {
            hive_testkit::fake::orphan::kill(record.harness);
        }
        assert!(gone_within(record.harness), "the harness goes");
        daemon.within("its end is recorded", || !ends(&daemon).is_empty());
        drop(launched);
        for start in ["before the next start", "after it"] {
            assert_eq!(
                ends(&daemon),
                [cause],
                "{start}: look at launched/ending.rs"
            );
            assert_eq!(standing_end(&daemon, session), None, "{cause}, {start}");
            let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut again);
            daemon.within("the part lets the session go", || again.held().is_empty());
        }
        let stores = daemon.memory.0.lock().expect("the store");
        let tree = tree_of(&stores);
        let last = tree.processes(session).expect("it was launched");
        assert!(!last.is_hives(), "{cause}: the terminal runs it");
    }
}

/// The person opens a session of Hive in a terminal, closes it there, and goes on in Hive's own field. Then the process
/// of Hive is killed with its keeper, or alone. Its end is recorded and stands, as nobody is in the session any more,
/// and the next start of the part writes no second one.
#[test]
fn hives_process_has_its_end_after_a_terminal_beside_it_closed() {
    let killed = if cfg!(unix) { "killed" } else { "crashed" };
    for (with_its_keeper, cause) in [(true, "lost"), (false, killed)] {
        let home = Home::new("launched-part-beside-closed").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        let (id, versions) = (id_in(&folder), launched.versions());
        let tells = |millis, point: &str, more: &str| {
            hook_after(&daemon, versions.clone(), millis, &id, point, more);
        };
        tells(0, "SessionStart", r#","source":"startup""#);
        tells(1_000, "SessionStart", r#","source":"resume""#);
        tells(2_000, "SessionEnd", r#","reason":"prompt_input_exit""#);
        assert_eq!(ends(&daemon), ["closed"], "the terminal is closed");
        let lines = stream_lines(&folder).len();
        (daemon.ask(
            &launched,
            "sessions.prompt",
            Some(session),
            &text("On in Hive."),
        ))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
        daemon.within("the prompt gets its turn", || {
            stream_lines(&folder).len() > lines
        });
        // The kit dates each command at the start of the session, and a daemon as it comes: behind the end.
        let prompt = of_kind(&daemon, "session.prompted").pop();
        let prompt = Event::new(EventFields {
            id: EventId::new(at(), [97; RANDOM_BYTES]),
            at: after_the_start(2_500).now(),
            ..(*prompt.expect("the prompt")).clone()
        });
        let prompt = serde_json::to_string(&prompt.expect("an event")).expect("JSON");
        daemon.memory.run(|writing| {
            (writing.writer().append(vec![prompt])).expect("the store takes it");
        });
        tells(3_000, "UserPromptSubmit", r#","prompt":"On in Hive.""#);
        assert!(
            standing_end(&daemon, session).is_none(),
            "{cause}: the turn takes the end of the terminal back"
        );
        let read = |name| std::fs::read(folder.join(name)).expect("what the keeper left");
        let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach");
        let record: Record = serde_json::from_slice(&read(TREE)).expect("the record");
        if with_its_keeper {
            hive_testkit::fake::orphan::kill(reach.keeper);
            assert!(gone_within(reach.keeper), "the keeper goes");
        }
        if start_of(record.harness).is_some() {
            hive_testkit::fake::orphan::kill(record.harness);
        }
        assert!(gone_within(record.harness), "the harness goes");
        let is_recorded = || ends(&daemon).len() > 1;
        if !with_its_keeper {
            daemon.within(
                "its end is recorded: look at launched/ending.rs",
                is_recorded,
            );
        }
        drop(launched);
        // That of a process whose keeper is gone as well is written at the next start, and nothing is at the one after it.
        for start in ["the next start", "the one after it"] {
            let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut again);
            daemon.within(
                "the part lets the session go: look at launched/ending.rs",
                || is_recorded() && again.held().is_empty(),
            );
            assert_eq!(ends(&daemon), ["closed", cause], "{start}");
            assert!(standing_end(&daemon, session).is_some(), "{cause}, {start}");
        }
    }
}

/// An end that the log refuses is tried again while the part runs, and is then at the time at which the part saw
/// the harness end.
#[test]
fn an_end_that_the_log_refused_is_tried_again_and_keeps_its_time() {
    let home = Home::new("launched-part-end-refused").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    drop(launched);
    let refusing = TakesNoEvent::before(&daemon.memory);
    daemon.writer = Arc::clone(&refusing) as Arc<dyn Write>;
    let clock = after_the_start(5_000);
    let seen = clock.now();
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    (daemon.ask(&again, "sessions.prompt", Some(session), &text(CARRY)))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    refusing.refuses.store(true, Ordering::SeqCst);
    daemon.within("the end is refused", || {
        daemon.diagnosed().contains("it is tried again")
    });
    assert!(ends(&daemon).is_empty(), "the log took the end");
    refusing.refuses.store(false, Ordering::SeqCst);
    daemon.within(
        "the end is tried again: look at Ender::run in crates/hive/src/daemon/launched/part.rs",
        || {
            clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
            !ends(&daemon).is_empty()
        },
    );
    let end = of_kind(&daemon, "session.ended").remove(0);
    assert_eq!(end.at, seen, "the end is at the time of a later try");
}

impl Write for TakesNothing {
    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        Err(NotWritten::Lost)
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }
}

/// An answer that no keeper takes is given up at the bound of the tries. It never went out, so it is
/// told as not reached. Another answer that then waits for the keeper is told by which record the
/// harness was answered, though a try of it came to nothing before.
#[test]
fn an_answer_is_told_as_reached_only_where_the_harness_holds_that_one() {
    let home = Home::new("launched-part-second").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let reads = |act_most| {
        let taken = Arc::new(Taken::default());
        let mut next = part_into(
            home.folder(),
            &kit,
            Arc::clone(&taken) as Arc<dyn Intake>,
            act_most,
        );
        daemon.start(&mut next);
        daemon.within("the stream is read again", || {
            asked_for(&taken, session, &folder, "call-1")
        });
        next
    };
    let bounded = reads(1);
    let own = busy_keeper(&folder);
    let unsent = answer(
        &daemon,
        &bounded.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    );
    assert_eq!(became(unsent), Outcome::NotReached, "{}", daemon.said());
    std::fs::write(folder.join(REACH), &own).expect("the keeper answers again");
    let first = a_record(&daemon);
    assert_eq!(
        became(answer_of(
            first,
            &bounded.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow
        )),
        Outcome::Reached
    );
    // The keeper wrote the yes, and the harness takes it a moment later.
    daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
    drop(bounded);

    let again = reads(60_000);
    let own = busy_keeper(&folder);
    let tried = daemon.diagnosed().matches("; it is tried again").count();
    let handed = answer(
        &daemon,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Deny,
    );
    daemon.within("the no waits for the keeper", || {
        daemon.diagnosed().matches("; it is tried again").count() > tried
    });
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    assert_eq!(
        (became(handed), verdicts(&kit)),
        (Outcome::AlreadyAnswered(first), vec!["allow".to_owned()]),
        "look at given in Worker::answer in crates/hive/src/daemon/launched/part.rs"
    );
}

/// What a way to the keeper does with what the keeper tells of an ask.
#[derive(Clone, Copy)]
enum Loses {
    /// The keeper does what it is asked, and its tell is lost.
    Tell,
    /// The keeper does what it is asked, and its tell is cut short.
    Half,
    /// The keeper does what it is asked, and tells it in a word that this build does not know.
    Word,
    /// The keeper is not asked, and refuses.
    Ask,
    /// The keeper gives the stream on up to the first request of a permission, and then refuses.
    Rest,
}

/// Puts a way to the keeper of the session in `folder` in its place, which proves itself and then
/// loses what `loses` says, and gives the bytes of the keeper's own reach and the count of the asks. What the
/// part hands the keeper by itself, as the vault changes, goes through and is no ask of these tests.
fn lossy_keeper(folder: &Path, loses: Loses) -> (Vec<u8>, Arc<AtomicUsize>) {
    use std::io::Write as _;
    let (listener, own) = in_the_place_of(folder);
    let reach: Reach = serde_json::from_slice(&own).expect("the reach reads");
    let asks = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asks);
    std::thread::spawn(move || {
        for near in listener.incoming().flatten() {
            let Ok(far) = TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)) else {
                return;
            };
            let (mut from_near, mut from_far) = (BufReader::new(&near), BufReader::new(&far));
            let pass = |from: &mut dyn io::BufRead, mut to: Option<&TcpStream>| {
                let mut line = String::new();
                let _ = from.read_line(&mut line);
                if let Some(to) = &mut to {
                    let _ = to.write_all(line.as_bytes());
                }
                line
            };
            // The nonce, the proof, the token and the ask.
            pass(&mut from_near, Some(&far));
            pass(&mut from_far, Some(&near));
            pass(&mut from_near, Some(&far));
            let ask = pass(&mut from_near, None);
            let hands_over = ask.contains(r#""ask":"seek""#);
            if hands_over || !matches!(loses, Loses::Ask) {
                let _ = (&far).write_all(ask.as_bytes());
            }
            if hands_over {
                pass(&mut from_far, Some(&near));
                continue;
            }
            // Counted before the part is told anything.
            count.fetch_add(1, Ordering::SeqCst);
            match loses {
                Loses::Tell => {
                    pass(&mut from_far, None);
                }
                Loses::Half => {
                    let told = pass(&mut from_far, None);
                    let _ = (&near).write_all(&told.as_bytes()[..told.len() / 2]);
                }
                Loses::Word => {
                    pass(&mut from_far, None);
                    let _ = (&near).write_all(b"{\"tell\":\"later\"}\n");
                }
                Loses::Rest => {
                    while !pass(&mut from_far, Some(&near)).contains("can_use_tool") {}
                    let refused = Tell::Refused { why: "no".into() };
                    let _ = hive::daemon::launched::keeper::write_tell(&mut &near, &refused, &[]);
                }
                Loses::Ask => {
                    let refused = Tell::Refused { why: "no".into() };
                    let _ = hive::daemon::launched::keeper::write_tell(&mut &near, &refused, &[]);
                }
            }
        }
    });
    (own, asks)
}

/// What follows an answer that went out and of which nothing was told.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    /// The keeper is asked again, and says which record it wrote.
    AsksAgain,
    /// The call runs and closes before the keeper is asked again.
    Closes,
    /// The bound of the tries passes, and another answer comes.
    GivesUp,
    /// The part stops.
    Stops,
}

/// An answer that the keeper wrote, and whose tell was lost, is told as reached once the keeper names
/// its record, and as not known where nothing tells: never as gone and never as not reached. An
/// answer after it is told by which record the harness was answered.
#[test]
fn an_answer_that_went_out_and_of_which_nothing_is_told_is_not_known() {
    for then in [Then::AsksAgain, Then::Closes, Then::GivesUp, Then::Stops] {
        let home = Home::new("launched-part-lost").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let mut steps = vec![asks("call-1", "Bash"), Step::Await(Awaited::Answer)];
        if then == Then::Closes {
            steps.push(Step::Tool {
                id: "call-1".into(),
                name: "Bash".into(),
                input: "git push".into(),
                takes_ms: 1,
                ends: hive_testkit::fake::script::ToolEnd::Result {
                    text: "pushed".into(),
                },
            });
        }
        steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
        let (daemon, launched, session, folder, _) = asking(&home, &kit, steps);
        drop(launched);
        let taken = Arc::new(Taken::default());
        let act_most = if then == Then::GivesUp { 1 } else { 60_000 };
        let mut again = part_into(
            home.folder(),
            &kit,
            Arc::clone(&taken) as Arc<dyn Intake>,
            act_most,
        );
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            asked_for(&taken, session, &folder, "call-1")
        });
        let (own, _) = lossy_keeper(&folder, Loses::Tell);
        let first = a_record(&daemon);
        let handed = answer_of(
            first,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
        if then == Then::Closes {
            daemon.within("the call ran", || {
                stream_lines(&folder)
                    .iter()
                    .any(|line| line.contains("pushed"))
            });
        }
        if then == Then::Stops {
            daemon.within("nothing is told", || {
                daemon.diagnosed().contains("is not known yet")
            });
            again.stop();
        }
        let told = if then == Then::GivesUp {
            let told = became(handed);
            std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
            told
        } else {
            std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
            became(handed)
        };
        let expected = if then == Then::AsksAgain {
            Outcome::Reached
        } else {
            Outcome::Unknown
        };
        assert_eq!(told, expected, "{then:?}: {}", daemon.said());
        if then == Then::GivesUp {
            assert_eq!(
                became(answer(
                    &daemon,
                    &again.answers(),
                    session,
                    "call-1",
                    PermissionVerdict::Deny
                )),
                Outcome::AlreadyAnswered(first)
            );
        }
        if then != Then::AsksAgain {
            daemon.within("the daemon's log says to look at the session", || {
                daemon.diagnosed().lines().any(|line| {
                    line.contains("the answer to the call call-1") && line.contains("is not known")
                })
            });
        }
        assert_eq!(verdicts(&kit), ["allow"], "{then:?}");
    }
}

/// A tell of the keeper that does not read says nothing of what was sent: an answer and a prompt that
/// the session took are not told as not sent. The keeper is asked again, and says that it wrote them.
#[test]
fn what_the_keeper_wrote_and_told_in_no_word_that_reads_is_not_said_as_not_sent() {
    for loses in [Loses::Half, Loses::Word] {
        let home = Home::new("launched-part-cut").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder, _) = asking(
            &home,
            &kit,
            vec![
                asks("call-1", "Bash"),
                Step::Await(Awaited::Answer),
                Step::Await(Awaited::FollowUp),
                Step::Await(Awaited::FollowUp),
                Step::End { exit: 0 },
            ],
        );
        let (own, _) = lossy_keeper(&folder, loses);
        let handed = answer(
            &daemon,
            &launched.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        assert_eq!(
            became(handed),
            Outcome::Reached,
            "look at Untold in Worker::answer in crates/hive/src/daemon/launched/part.rs"
        );
        let (own, _) = lossy_keeper(&folder, loses);
        daemon
            .ask(&launched, "sessions.prompt", Some(session), &text(CARRY))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
        daemon.within("the prompt reaches the session", || {
            replayed(&folder, CARRY)
        });
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        daemon.within("the prompt is done", || left_pending(&folder) == 0);
        assert!(
            !daemon
                .diagnosed()
                .contains(&format!("the prompt of the session {session} failed")),
            "look at Untold in Worker::steer in crates/hive/src/daemon/launched/part.rs: {}",
            daemon.diagnosed()
        );
    }
}

/// An answer that the keeper refuses is told as not reached at once, and not tried again.
#[test]
fn an_answer_that_the_keeper_refuses_is_not_tried_again() {
    let home = Home::new("launched-part-refused").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    let (own, asks) = lossy_keeper(&folder, Loses::Ask);
    assert_eq!(
        became(answer(
            &daemon,
            &launched.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow
        )),
        Outcome::NotReached
    );
    assert_eq!(asks.load(Ordering::SeqCst), 1, "{}", daemon.said());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
}

/// Where the follower of the stream gave it up, nothing tells whether a call still waits: an answer
/// is told as not reached, and not as gone, and is not sent.
#[test]
fn an_answer_to_a_session_whose_stream_is_read_no_more_is_not_sent() {
    let home = Home::new("launched-part-unread-answer").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let relay = Relay::before(&folder);
    let taken = Arc::new(Taken::default());
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&taken) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stream is followed", || {
        asked_for(&taken, session, &folder, "call-1")
    });
    relay.cut();
    daemon.within("the follower gives up", || {
        daemon.diagnosed().contains("follows the launched session")
    });
    std::fs::write(folder.join(REACH), &relay.own).expect("the reach");
    for call in ["call-1", "call-9"] {
        assert_eq!(
            became(answer(
                &daemon,
                &again.answers(),
                session,
                call,
                PermissionVerdict::Allow
            )),
            Outcome::NotReached,
            "{call}: look at read in crates/hive/src/daemon/launched/part.rs"
        );
    }
    assert_eq!(verdicts(&kit), [""; 0]);
}

/// The writer of the test, which panics at as many of the next jobs of the part as it is told to, as a
/// fault in the code of the thread that asks it does.
struct Faulty {
    memory: Arc<Memory>,
    faults: AtomicUsize,
}

/// Every job from now on, for [`Faulty`].
const EACH: usize = usize::MAX;

impl Write for Faulty {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let left = self
            .faults
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(usize::from(left != EACH))
            });
        assert!(left.is_err(), "the fault of the test");
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// How often the log of the daemon says that a fault ended the thread of a session.
fn faults_said(daemon: &Daemon) -> usize {
    let words = "a fault ended the thread that does the commands of the session";
    daemon.diagnosed().matches(words).count()
}

/// Where a fault ends the thread of a session, the log says so, and the next command of the session
/// takes with it the prompts that the thread left, before it and in their order. One at which a second
/// thread ends too holds up no other from then on, and the next start of the part sends it.
#[test]
fn what_a_faulted_thread_of_a_session_left_is_taken_with_its_next_command() {
    let home = Home::new("launched-part-faulted").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(7));
    drop(launched);
    let writer = Arc::new(Faulty {
        memory: Arc::clone(&daemon.memory),
        faults: AtomicUsize::new(0),
    });
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    let prompt = |words: &str| {
        daemon
            .ask(&again, "sessions.prompt", Some(session), &text(words))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    };
    let faulted = |words: &str, times: usize| {
        writer.faults.store(EACH, Ordering::SeqCst);
        prompt(words);
        daemon.within("the log says that the thread ended", || {
            faults_said(&daemon) == times
        });
    };
    faulted(CARRY, 1);
    assert_eq!(left_pending(&folder), 1, "{}", daemon.diagnosed());
    writer.faults.store(0, Ordering::SeqCst);
    prompt("Go on.");
    daemon.within("both prompts are done", || {
        left_pending(&folder) == 0 && replayed(&folder, "Go on.")
    });

    faulted("Stack them.", 2);
    faulted("Count them.", 3);
    writer.faults.store(0, Ordering::SeqCst);
    prompt("Weigh them.");
    daemon.within("the prompts but the first are done", || {
        left_pending(&folder) == 1 && replayed(&folder, "Weigh them.")
    });
    let sent = |all: &[&str]| {
        let taken = prompts_taken(&folder);
        assert!(
            taken.ends_with(&all.iter().map(ToString::to_string).collect::<Vec<_>>()),
            "Hands::left_in in crates/hive/src/daemon/launched/part.rs: {taken:?}"
        );
    };
    sent(&[CARRY, "Go on.", "Count them.", "Weigh them."]);
    drop(again);
    let mut next = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut next);
    daemon.within("the next start sends the one left", || {
        left_pending(&folder) == 0 && replayed(&folder, "Stack them.")
    });
    sent(&["Count them.", "Weigh them.", "Stack them."]);
}

/// Where the next command after a fault stops the session or interrupts its turn, no prompt that the
/// ended thread left is sent, and each is said as not sent.
#[test]
fn a_stop_and_an_interrupt_let_go_of_what_a_faulted_thread_left() {
    for (route, why) in [
        ("sessions.interrupt", "its turn is interrupted first"),
        ("sessions.stop", "the session is stopped first"),
    ] {
        let home = Home::new("launched-part-fault-stop").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        drop(launched);
        let writer = Arc::new(Faulty {
            memory: Arc::clone(&daemon.memory),
            faults: AtomicUsize::new(0),
        });
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            taken.count(session) == stream_lines(&folder).len()
        });
        let ask = |route: &str, body: serde_json::Value| {
            daemon
                .ask(&again, route, Some(session), &body)
                .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
        };
        writer.faults.store(EACH, Ordering::SeqCst);
        ask("sessions.prompt", text(CARRY));
        daemon.within("the log says that the thread ended", || {
            faults_said(&daemon) == 1
        });
        writer.faults.store(0, Ordering::SeqCst);
        ask(route, serde_json::json!({}));
        daemon.within("the prompt is said as not sent", || {
            daemon.diagnosed().contains(&format!("is not sent: {why}"))
        });
        if route == "sessions.interrupt" {
            ask("sessions.prompt", text("Go on."));
            daemon.within("the next prompt is sent", || replayed(&folder, "Go on."));
        }
        daemon.within("nothing is kept", || left_pending(&folder) == 0);
        assert!(!replayed(&folder, CARRY), "{route}: the prompt was sent");
    }
}

/// A session whose thread a fault ends once it was given two commands: the first waits for its record as
/// the second is given, and both are left. A launch is given to a thread of its own after them, so that its
/// ask of the writer shows that they were, and that thread ends by the fault too.
struct Faulted {
    daemon: Daemon,
    part: Launched,
    session: SessionId,
    folder: PathBuf,
}

impl Faulted {
    /// `unheard` is a prompt that is recorded behind the commands and that the part is not told of, as where
    /// the word of it still waits: the part that checked it is gone.
    fn by(
        home: &Home,
        kit: &Path,
        commands: &[(&str, serde_json::Value)],
        unheard: Option<&str>,
    ) -> Self {
        let (mut daemon, launched, session, folder) = one_session(home, kit, turns(6));
        let unheard = unheard.map(|words| {
            recording(&launched, "sessions.prompt", Some(session), &text(words))
                .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status))
        });
        drop(launched);
        let writer = Holding::before(&daemon.writer);
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let taken = Arc::new(Taken::default());
        let mut part = part(every_seam(home.folder()), kit, &taken);
        daemon.start(&mut part);
        daemon.within("the stream is read again", || {
            taken.count(session) == stream_lines(&folder).len()
        });
        writer.faults.store(true, Ordering::SeqCst);
        writer.holds.store(true, Ordering::SeqCst);
        let faulted = Self {
            daemon,
            part,
            session,
            folder,
        };
        let asks = |route: &str, session, body: &serde_json::Value| {
            let asked = writer.waits.load(Ordering::SeqCst);
            (faulted.daemon.ask(&faulted.part, route, session, body))
                .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
            asked
        };
        let waits = |asked: usize| {
            faulted.daemon.within("the thread asks the writer", || {
                writer.waits.load(Ordering::SeqCst) > asked
            });
        };
        for (place, (route, body)) in commands.iter().enumerate() {
            let asked = asks(route, Some(session), body);
            if place == 0 {
                waits(asked);
            }
        }
        if let Some(prompt) = unheard {
            let recorded = faulted.daemon.memory.run(|writing| prompt.record(writing));
            assert!(matches!(recorded, Ok(Decided::Recorded { .. })));
        }
        waits(asks("sessions.launch", None, &launch_body("Sort them.")));
        writer.holds.store(false, Ordering::SeqCst);
        faulted
            .daemon
            .within("both threads ended", || faults_said(&faulted.daemon) == 2);
        faulted
    }

    fn ask(&self, route: &str, body: &serde_json::Value) {
        (self.daemon.ask(&self.part, route, Some(self.session), body))
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    }
}

/// Where an ended thread left a stop and a later prompt of the person, the prompt took the stop back. An
/// interrupt after them reaches the session, lets go of the prompt, and takes the stop away with it, so that
/// no later start ends the session.
#[test]
fn an_interrupt_lets_go_of_a_prompt_that_was_left_and_of_the_stop_that_it_took_back() {
    let home = Home::new("launched-part-fault-both").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let nothing = serde_json::json!({});
    let left = [
        ("sessions.stop", nothing.clone()),
        ("sessions.prompt", text(CARRY)),
    ];
    let faulted = Faulted::by(&home, &kit, &left, None);
    let folder = &faulted.folder;
    assert_eq!(left_pending(folder), 2, "{}", faulted.daemon.diagnosed());
    faulted.ask("sessions.interrupt", &nothing);
    faulted.daemon.within(
        "the interrupt reaches the session and nothing is kept: look at Hands::start and Worker::interrupted in crates/hive/src/daemon/launched/part.rs",
        || answered_interrupt(folder) && left_pending(folder) == 0,
    );
    faulted.ask("sessions.prompt", &text("Go on."));
    faulted.daemon.within("the next prompt is sent", || {
        replayed(folder, "Go on.") && left_pending(folder) == 0
    });
    assert!(!replayed(folder, CARRY), "the prompt left was sent");
    let said = || faulted.daemon.diagnosed();
    faulted.daemon.within("the daemon's log says it", || {
        said().contains("is given up: the person prompted")
    });
    let said = said();
    assert!(!said.contains("the interrupt of the session"), "{said}");
    assert!(
        faulted.part.held().contains(&faulted.session),
        "the session is stopped"
    );
}

/// A stop that waits behind a prompt as a fault ends the thread is done at once, with no other command of the
/// session, and the prompt is not sent.
#[test]
fn a_stop_that_a_faulted_thread_left_is_done_at_once() {
    let home = Home::new("launched-part-fault-behind").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let left = [
        ("sessions.prompt", text(CARRY)),
        ("sessions.stop", serde_json::json!({})),
    ];
    let faulted = Faulted::by(&home, &kit, &left, None);
    faulted.daemon.within(
        "the stop is done: look at Hands::stop_left in crates/hive/src/daemon/launched/part.rs",
        || !faulted.folder.join(REACH).exists() && faulted.part.held().is_empty(),
    );
    assert!(!replayed(&faulted.folder, CARRY), "the prompt was sent");
    faulted.daemon.within("the daemon's log says why", || {
        (faulted.daemon.diagnosed()).contains("the session is stopped first")
    });
}

/// A stop that a later prompt of the person took back is not done at once, also where the part was not told of
/// that prompt yet as it looks at what an ended thread left.
#[test]
fn a_stop_that_was_left_waits_where_a_prompt_behind_it_is_not_heard_of_yet() {
    let home = Home::new("launched-part-fault-unheard").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let stop = [("sessions.stop", serde_json::json!({}))];
    let faulted = Faulted::by(&home, &kit, &stop, Some(CARRY));
    (faulted.daemon)
        .ask(
            &faulted.part,
            "sessions.launch",
            None,
            &launch_body("Weigh them."),
        )
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
    faulted.daemon.within("another session is launched", || {
        let held = faulted.part.held();
        held.iter().any(|session| *session != faulted.session)
    });
    assert!(
        faulted.part.held().contains(&faulted.session) && faulted.folder.join(REACH).exists(),
        "the session is stopped: look at Hands::stop_left in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(left_pending(&faulted.folder), 2);
}

/// An interrupt that goes ahead of a prompt which waits for its keeper, and which an ended thread left, lets go
/// of that prompt, and the prompt behind it is sent once the keeper answers again.
#[test]
fn an_interrupt_ahead_of_a_prompt_that_was_left_lets_go_of_it() {
    let home = Home::new("launched-part-fault-ahead").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
    drop(launched);
    let writer = Arc::new(Faulty {
        memory: Arc::clone(&daemon.memory),
        faults: AtomicUsize::new(0),
    });
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    let taken = Arc::new(Taken::default());
    let intake = Arc::clone(&taken) as Arc<dyn Intake>;
    let mut again = part_into(home.folder(), &kit, intake, 60_000);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    let ask = |route: &str, body: &serde_json::Value| {
        (daemon.ask(&again, route, Some(session), body))
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    };
    writer.faults.store(1, Ordering::SeqCst);
    ask("sessions.prompt", &text(CARRY));
    daemon.within("the thread ended", || faults_said(&daemon) == 1);
    let own = busy_keeper(&folder);
    ask("sessions.prompt", &text("Go on."));
    daemon.within("the prompt that was left waits", || {
        daemon.diagnosed().contains("; it is tried again")
    });
    ask("sessions.interrupt", &serde_json::json!({}));
    daemon.within("the interrupt is tried and said", || {
        daemon.diagnosed().contains("it is not tried again")
    });
    assert_eq!(
        left_pending(&folder),
        1,
        "look at Worker::interrupt_ahead in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the next prompt waits, and is said once of its own", || {
        daemon.diagnosed().matches("; it is tried again").count() == 2
    });
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the next prompt is sent", || {
        replayed(&folder, "Go on.") && left_pending(&folder) == 0
    });
    assert!(!replayed(&folder, CARRY), "the prompt left was sent");
}

/// A stop at which a second thread ends too waits for the next start of the part, and holds up no other
/// session. A prompt at which two ended goes out by no later command and by no later start once the person
/// interrupted the session.
#[test]
fn what_two_faulted_threads_left_waits_for_the_next_start_and_a_prompt_goes_with_an_interrupt() {
    for route in ["sessions.stop", "sessions.prompt"] {
        let home = Home::new("launched-part-fault-twice").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(6));
        drop(launched);
        let writer = Arc::new(Faulty {
            memory: Arc::clone(&daemon.memory),
            faults: AtomicUsize::new(0),
        });
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            taken.count(session) == stream_lines(&folder).len()
        });
        let ask = |route: &str, body: &serde_json::Value| {
            (daemon.ask(&again, route, Some(session), body))
                .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
        };
        let nothing = serde_json::json!({});
        writer.faults.store(2, Ordering::SeqCst);
        if route == "sessions.stop" {
            ask(route, &nothing);
        } else {
            ask(route, &text(CARRY));
            daemon.within("the first thread ended", || faults_said(&daemon) == 1);
            ask(route, &text("Stack them."));
        }
        daemon.within("the second thread ended", || faults_said(&daemon) == 2);
        let kept = if route == "sessions.stop" { 1 } else { 2 };
        assert_eq!(left_pending(&folder), kept, "{}", daemon.diagnosed());
        if route == "sessions.prompt" {
            ask("sessions.interrupt", &nothing);
            daemon.within(
                "nothing is kept: look at Worker::interrupted in crates/hive/src/daemon/launched/part.rs",
                || left_pending(&folder) == 0,
            );
            ask(route, &text("Go on."));
            daemon.within("the next prompt is sent", || replayed(&folder, "Go on."));
        }
        drop(again);
        let mut next = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut next);
        if route == "sessions.stop" {
            daemon.within("the next start stops the session", || {
                !folder.join(REACH).exists() && next.held().is_empty()
            });
        }
        daemon.within("nothing is kept", || left_pending(&folder) == 0);
        for words in [CARRY, "Stack them."] {
            assert!(!replayed(&folder, words), "{route}: {words} was sent");
        }
    }
}

/// Where the thread of a session is gone, another takes its place for the next answer.
#[test]
fn an_answer_after_the_thread_of_its_session_ended_is_told_too() {
    let home = Home::new("launched-part-untaken").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, _, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    // What is told of it ends the thread of the session, as a fault of the daemon would.
    launched
        .answers()
        .answer(
            a_record(&daemon),
            session,
            ExternalId::from_reported("call-9").expect("an id"),
            Judged::No,
            |_| panic!("the thread of the session ends here, as the test means it to"),
        )
        .expect("the session is held");
    // One that was given to the thread as it ended is told as not reached, and handed again.
    daemon.within("another thread does the next answer", || {
        became(answer(
            &daemon,
            &launched.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        )) == Outcome::Reached
    });
}

/// An answer that no keeper took waits for what the session wrote since, before it is tried again: a
/// request that the end of the turn closed meanwhile takes nothing.
#[test]
fn an_answer_tried_again_waits_for_what_the_session_wrote_since() {
    let home = Home::new("launched-part-since").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::FollowUp),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let halts = stream_lines(&folder).len();
    let intake = Halted::new(session, halts);
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stream is read so far", || {
        intake.taken.count(session) == halts
    });
    let own = busy_keeper(&folder);
    let handed = answer(
        &daemon,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    );
    daemon.within("the answer waits for the keeper", || {
        daemon.diagnosed().contains("; it is tried again")
    });
    let reach: Reach = serde_json::from_slice(&own).expect("the reach reads");
    let prompt = Ask::Send {
        line: hive_claude::steer::prompt(CARRY, None),
        by: None,
    };
    let mut sent = hive::daemon::launched::keeper::ask(&reach, &prompt).expect("the keeper");
    let _ = sent.read_line(&mut String::new());
    daemon.within("the turn ends", || {
        stream_lines(&folder)
            .iter()
            .any(|line| line.contains("\"type\":\"result\""))
    });
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within(
        "the answer waits for the reading: look at asked in Worker::answer in crates/hive/src/daemon/launched/part.rs",
        || daemon.diagnosed().contains("is not read again yet"),
    );
    intake.to.store(usize::MAX, Ordering::SeqCst);
    assert_eq!(
        (became(handed), verdicts(&kit)),
        (Outcome::Gone, Vec::<String>::new())
    );
}

/// What the daemon lets the part give to a session, as a test says it, and how often the part asked.
struct Letting {
    says: Mutex<Option<bool>>,
    asked: AtomicUsize,
}

impl Letting {
    fn new(says: Option<bool>) -> Arc<Self> {
        Arc::new(Self {
            says: Mutex::new(says),
            asked: AtomicUsize::new(0),
        })
    }

    fn says(&self, says: Option<bool>) {
        *self.says.lock().expect("what it says") = says;
    }

    fn asked(&self) -> Option<bool> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        *self.says.lock().expect("what it says")
    }
}

impl Lets for Letting {
    fn answer(&self, _record: EventId) -> Option<bool> {
        self.asked()
    }

    fn command(&self) -> bool {
        self.asked() == Some(true)
    }
}

/// The part over `kit` that asks `lets`, once an earlier daemon let its session go on.
fn asking_first(
    home: &Home,
    kit: &Path,
    taken: &Arc<Taken>,
    act_most: u64,
    lets: &Arc<Letting>,
) -> Launched {
    let part = part_into(
        home.folder(),
        kit,
        Arc::clone(taken) as Arc<dyn Intake>,
        act_most,
    );
    part.asks(Arc::clone(lets) as Arc<dyn Lets>);
    part
}

/// What the daemon says between two tries of an answer to which the keeper gave nothing, and what the
/// answer is told as.
#[test]
fn an_answer_goes_out_only_where_the_daemon_lets_it_go_at_that_try() {
    // First what the daemon says at the first try, then what it says after it.
    for (first, then, told) in [
        (Some(true), Some(false), Outcome::Withheld),
        (None, Some(true), Outcome::Reached),
        (None, Some(false), Outcome::Withheld),
    ] {
        let case = format!("{first:?}, then {then:?}");
        let home = Home::new("launched-part-lets").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder, _) = asking(
            &home,
            &kit,
            vec![
                asks("call-1", "Bash"),
                Step::Await(Awaited::Answer),
                Step::End { exit: 0 },
            ],
        );
        drop(launched);
        let taken = Arc::new(Taken::default());
        let lets = Letting::new(first);
        let mut again = asking_first(&home, &kit, &taken, 60_000, &lets);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            asked_for(&taken, session, &folder, "call-1")
        });
        // A keeper that gives nothing, so that a first try that may go is followed by a second.
        let own = busy_keeper(&folder);
        let handed = answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within("the answer waits", || {
            daemon.diagnosed().contains("; it is tried again")
        });
        assert_eq!(
            daemon
                .diagnosed()
                .contains("whether the daemon lets it go is not known yet"),
            first.is_none(),
            "{case}"
        );
        lets.says(then);
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        assert_eq!(became(handed), told, "{case}: {}", daemon.said());
        let given: &[&str] = if told == Outcome::Reached {
            // The keeper wrote the yes, and the harness takes it a moment later.
            daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
            &["allow"]
        } else {
            &[]
        };
        assert_eq!(verdicts(&kit), given, "{case}");
        assert!(lets.asked.load(Ordering::SeqCst) >= 2, "{case}");
    }
}

/// The daemon hands an answer that did not arrive again while its request waits. What the part says of it is
/// said once for each reason, and anew of another answer.
#[test]
fn what_is_said_of_an_answer_that_is_handed_again_is_said_once() {
    let home = Home::new("launched-part-said-once").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let taken = Arc::new(Taken::default());
    let lets = Letting::new(Some(false));
    let mut again = asking_first(&home, &kit, &taken, 1_500, &lets);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        asked_for(&taken, session, &folder, "call-1")
    });
    let [first, second] = [a_record(&daemon), a_record(&daemon)];
    let hand = |record| {
        let allow = PermissionVerdict::Allow;
        let handed = answer_of(record, &again.answers(), session, "call-1", allow);
        assert_eq!(became(handed), Outcome::Withheld, "{}", daemon.said());
    };
    let said = |words: &str| daemon.diagnosed().matches(words).count();
    let withheld = "the daemon does not let it go now";
    for record in [first, first] {
        hand(record);
    }
    // Whether it may go is not known, up to the bound of the tries.
    lets.says(None);
    for record in [first, first, second] {
        hand(record);
    }
    lets.says(Some(false));
    hand(second);
    daemon.within("the last line", || said(withheld) == 2);
    for words in ["is not known yet; it is tried again", "and is given up"] {
        assert_eq!(said(words), 2, "{words}: {}", daemon.said());
    }
}

/// An answer of which the daemon cannot tell whether it may go is held within the bound of the tries, and
/// told as withheld after it, as where the part stops first. One that went out before is told as not known.
#[test]
fn an_answer_that_the_daemon_never_let_go_is_told_as_withheld() {
    for (act_most, is_out, told) in [
        (1_500, false, Outcome::Withheld),
        (60_000, false, Outcome::Withheld),
        (60_000, true, Outcome::Unknown),
    ] {
        let case = format!("within {act_most} ms, out before: {is_out}");
        let home = Home::new("launched-part-withheld").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder, _) = asking(
            &home,
            &kit,
            vec![
                asks("call-1", "Bash"),
                Step::Await(Awaited::Answer),
                Step::Await(Awaited::FollowUp),
                Step::End { exit: 0 },
            ],
        );
        drop(launched);
        let taken = Arc::new(Taken::default());
        let lets = Letting::new(is_out.then_some(true));
        let mut again = asking_first(&home, &kit, &taken, act_most, &lets);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            asked_for(&taken, session, &folder, "call-1")
        });
        let lost = is_out.then(|| lossy_keeper(&folder, Loses::Tell).0);
        let handed = answer(
            &daemon,
            &again.answers(),
            session,
            "call-1",
            PermissionVerdict::Allow,
        );
        daemon.within("the answer waits", || {
            daemon.diagnosed().contains("; it is tried again")
        });
        if is_out {
            lets.says(Some(false));
        } else if act_most == 60_000 {
            again.stop();
        }
        assert_eq!(became(handed), told, "{case}: {}", daemon.said());
        if is_out {
            daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
        }
        assert_eq!(verdicts(&kit).len(), usize::from(is_out), "{case}");
        if let Some(own) = lost {
            std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        }
    }
}

/// A prompt that waits for its keeper, and one that an earlier daemon kept, is given up once the daemon
/// lets no prompt go: the session never takes it, and a stop ends the session all the same.
#[test]
fn a_prompt_goes_out_only_where_the_daemon_lets_it_go_at_that_try() {
    for is_kept in [true, false] {
        let home = Home::new("launched-part-lets-prompt").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        left_kept(
            &daemon,
            launched,
            &[("sessions.prompt", session, text(COUNT))],
        );
        let own = busy_keeper(&folder);
        let taken = Arc::new(Taken::default());
        let lets = Letting::new(Some(!is_kept));
        let mut again = asking_first(&home, &kit, &taken, 60_000, &lets);
        daemon.start(&mut again);
        if !is_kept {
            daemon.within("the prompt waits for the keeper", || {
                daemon.diagnosed().contains("; it is tried again")
            });
            lets.says(Some(false));
        }
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        daemon.within("the prompt is kept no more", || left_pending(&folder) == 0);
        daemon.within("the prompt is said as not sent", || {
            daemon
                .diagnosed()
                .contains("the daemon lets no prompt into a session now")
        });
        daemon
            .ask(
                &again,
                "sessions.stop",
                Some(session),
                &serde_json::json!({}),
            )
            .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
        daemon.within("the stop ends the session", || {
            again.held().is_empty() && !folder.join(REACH).exists()
        });
        assert_eq!(replays(&folder, COUNT), 0, "kept: {is_kept}");
    }
}

/// A stop that an earlier daemon kept ends its session where the person prompted the session after it and
/// the daemon lets no prompt go.
#[test]
fn a_prompt_that_may_not_go_does_not_go_before_a_stop() {
    let home = Home::new("launched-part-lets-stop").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    left_kept(
        &daemon,
        launched,
        &[
            ("sessions.stop", session, serde_json::json!({})),
            ("sessions.prompt", session, text(COUNT)),
        ],
    );
    let taken = Arc::new(Taken::default());
    let lets = Letting::new(Some(false));
    let mut again = asking_first(&home, &kit, &taken, 60_000, &lets);
    daemon.start(&mut again);
    daemon.within("the stop ends the session", || {
        again.held().is_empty() && !folder.join(REACH).exists()
    });
    assert_eq!(replays(&folder, COUNT), 0, "{}", daemon.diagnosed());
}

/// What the session wrote while an answer waited is waited for too: a turn that ended in that time
/// closed the request, which takes nothing.
#[test]
fn a_request_that_closes_while_its_answer_waits_for_the_reading_takes_nothing() {
    let home = Home::new("launched-part-closes").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::FollowUp),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let before = stream_lines(&folder).len();
    let intake = Halted::new(session, before - 1);
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    let handed = answer(
        &daemon,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    )
    .expect("the session is held");
    daemon.within("the answer waits for the reading", || {
        intake.handed.load(Ordering::SeqCst) == before
            && daemon.diagnosed().contains("is not read again yet")
    });
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(CARRY, None),
        )
        .expect("the session takes a line");
    daemon.within("the turn ends", || {
        stream_lines(&folder)
            .iter()
            .any(|line| line.contains("\"type\":\"result\""))
    });
    intake.to.store(before, Ordering::SeqCst);
    daemon.within("the stream is read as far as it went at first", || {
        intake.handed.load(Ordering::SeqCst) == before + 1
    });
    // An interrupt goes ahead of the answer once the answer was looked at again.
    daemon
        .ask(
            &again,
            "sessions.interrupt",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the interrupt is refused: {}", answer.status));
    daemon.within("the interrupt reaches the session", || {
        Installed::at(kit.clone())
            .reached()
            .iter()
            .any(|line| line.contains("interrupt"))
    });
    intake.to.store(usize::MAX, Ordering::SeqCst);
    assert_eq!(
        (became(Ok(handed)), answered_requests(&kit)),
        (Outcome::Gone, Vec::<String>::new()),
        "look at read in crates/hive/src/daemon/launched/part.rs"
    );
}

/// Each answer of a session waits for the reading, and not the first of them alone: the second is
/// handed after the turn that closed its request ended, and before that was read.
#[test]
fn a_later_answer_waits_for_the_reading_as_the_first_did() {
    let home = Home::new("launched-part-later").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::FollowUp),
            Step::Stop,
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let before = stream_lines(&folder).len();
    let intake = Halted::new(session, before);
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    let first = answer(
        &daemon,
        &again.answers(),
        session,
        "call-9",
        PermissionVerdict::Allow,
    );
    assert_eq!(became(first), Outcome::Gone);
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(CARRY, None),
        )
        .expect("the session takes a line");
    daemon.within("the turn ends", || {
        stream_lines(&folder)
            .iter()
            .any(|line| line.contains("\"type\":\"result\""))
    });
    let second = answer(
        &daemon,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    );
    daemon.within("the second waits for the reading", || {
        daemon.diagnosed().contains("is not read again yet")
    });
    intake.to.store(usize::MAX, Ordering::SeqCst);
    assert_eq!(
        (became(second), answered_requests(&kit)),
        (Outcome::Gone, Vec::<String>::new())
    );
}

/// An intake that keeps no decision of a permission while it `refuses`.
struct Undecided {
    taken: Arc<Taken>,
    refuses: AtomicBool,
}

impl Intake for Undecided {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        let decides = |event: &Event| matches!(event.data, Data::PermissionDecided(_));
        if self.refuses.load(Ordering::SeqCst) && observed.events.iter().any(decides) {
            return Err(io::Error::other("no room for a moment"));
        }
        self.taken.take(session, observed)
    }
}

/// The part over `intake` in a daemon that holds the call `call-1` of each session open, as the hook before
/// the call opens it.
fn part_holding(home: &Path, kit: &Path, intake: Arc<dyn Intake>) -> Launched {
    let held = HeldLater(Arc::default(), home.to_owned());
    held.0.store(true, Ordering::SeqCst);
    part_observing(
        held,
        every_seam(home),
        intake,
        helper(kit, 600),
        &[Capability::FollowUp, Capability::AnswerPermission],
    )
}

/// The yes that a session was given is kept as the decision of its call, since the harness says it only as the
/// call ends. Where it is not kept, or the daemon stopped before it heard from the keeper, the next daemon hears of
/// the same yes from the keeper and keeps it under the same id. An answer that comes second keeps nothing.
#[test]
fn a_yes_that_the_session_was_given_is_kept_as_the_decision_of_its_call() {
    let home = Home::new("launched-part-allowed").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let steps = vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        asks("call-1", "Bash"),
        Step::Await(Awaited::Answer),
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ];
    let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let taken = Arc::new(Taken::default());
    let intake = Arc::new(Undecided {
        taken: Arc::clone(&taken),
        refuses: AtomicBool::new(true),
    });
    let launched = part_holding(home.folder(), &kit, Arc::clone(&intake) as Arc<dyn Intake>);
    let (daemon, launched, session, folder, _) =
        asking_of(&home, daemon, launched, Arc::clone(&taken));
    let (yes, first) = (PermissionVerdict::Allow, a_record(&daemon));
    let handed = answer_of(first, &launched.answers(), session, "call-1", yes);
    assert_eq!(became(handed), Outcome::Reached);
    daemon.within("the daemon's log says that it is not kept", || {
        daemon
            .diagnosed()
            .contains("shows as waiting until the call ends")
    });
    assert_eq!(taken.decided(session), []);
    daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
    drop(launched);
    intake.refuses.store(false, Ordering::SeqCst);

    let mut kept = Vec::new();
    for start in 1..=2 {
        let next = Arc::new(Taken::default());
        let mut again = part_holding(home.folder(), &kit, Arc::clone(&next) as Arc<dyn Intake>);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            asked_for(&next, session, &folder, "call-1")
        });
        // Whoever is told that the answer arrived is told so before its call is kept as one that may run.
        let (told, became_of) = mpsc::channel();
        let so_far = Arc::clone(&next);
        let call = ExternalId::from_reported("call-1").expect("an id of a call");
        let shown = SHOWN.into();
        let told = move |answered| {
            let _ = told.send((answered, so_far.decided(session).len()));
        };
        let answers = again.answers();
        (answers.answer(first, session, call, Judged::Yes { shown }, told))
            .expect("the session is held");
        let told = became_of.recv_timeout(WAIT).expect("something is told");
        assert_eq!(told, (Outcome::Reached, 0), "{}", daemon.said());
        daemon.within("the yes is kept", || !next.decided(session).is_empty());
        let second = answer(&daemon, &again.answers(), session, "call-1", yes);
        assert_eq!(became(second), Outcome::AlreadyAnswered(first));
        // Dropped first, so that its threads gave the intake all that they had.
        drop(again);
        let decided = next.decided(session);
        assert_eq!(decided.len(), 1, "the start {start}: {decided:?}");
        kept.extend(decided);
    }
    let key = EventKey {
        session,
        kind: KindName::of::<hive_core::event::permission::Decided>(),
        harness_id: ExternalId::from_reported("call-1").expect("an id of a call"),
    };
    let expected = (EventId::derived(&key), "call-1".to_owned(), yes);
    assert_eq!(kept, [expected.clone(), expected]);
    assert_eq!(verdicts(&kit), ["allow"], "the session was given one yes");
}

/// Only a yes that the session was given is kept as a decision: none that nobody knows to have arrived, none to a
/// call that waits no longer or that was shown as another one, and no refusal, which the harness says itself.
#[test]
fn an_answer_that_is_no_yes_in_the_session_keeps_no_decision() {
    let asked = |word: &str, between: Vec<Step>| {
        let home = Home::new(word).expect("a folder");
        let kit = installed(home.folder());
        let mut steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            asks("call-1", "Bash"),
        ];
        steps.extend(between);
        steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
        let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
        let taken = Arc::new(Taken::default());
        let launched = part_holding(home.folder(), &kit, Arc::clone(&taken) as Arc<dyn Intake>);
        let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
        (home, kit, daemon, launched, session, folder, taken)
    };
    let yes = PermissionVerdict::Allow;

    // Shown as another call, and then refused.
    let (home, _, daemon, launched, session, _, taken) =
        asked("launched-part-refused", vec![Step::Await(Awaited::Answer)]);
    let _ends = Ends(home.folder().to_owned());
    let another = Judged::Yes {
        shown: SHOWN.replace("git push", "git pull"),
    };
    let handed = judged_of(
        a_record(&daemon),
        &launched.answers(),
        session,
        "call-1",
        another,
    );
    assert_eq!(became(handed), Outcome::ShownAnother);
    let no = PermissionVerdict::Deny;
    let handed = answer(&daemon, &launched.answers(), session, "call-1", no);
    assert_eq!(became(handed), Outcome::Reached);
    drop(launched);
    assert_eq!(taken.decided(session), []);

    // Answered by no record, so nobody knows by which answer.
    let (home, kit, daemon, launched, session, folder, taken) =
        asked("launched-part-unsure", vec![Step::Await(Awaited::Answer)]);
    let _ends = Ends(home.folder().to_owned());
    let [(_, request)] = requests(&folder).try_into().expect("one request");
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::allow(&request, &serde_json::json!({ "command": "git push" })),
        )
        .expect("the session takes a line");
    daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
    let handed = answer(&daemon, &launched.answers(), session, "call-1", yes);
    assert_eq!(became(handed), Outcome::Unknown);
    drop(launched);
    assert_eq!(taken.decided(session), []);

    // The turn ended, and its request with it.
    let (home, _, daemon, launched, session, folder, taken) = asked(
        "launched-part-over",
        vec![Step::Await(Awaited::FollowUp), Step::Stop],
    );
    let _ends = Ends(home.folder().to_owned());
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt(CARRY, None),
        )
        .expect("the session takes a line");
    daemon.within("the turn ends", || {
        let lines = stream_lines(&folder);
        (lines.iter()).any(|line| line.contains("\"type\":\"result\""))
    });
    let handed = answer(&daemon, &launched.answers(), session, "call-1", yes);
    assert_eq!(became(handed), Outcome::Gone);
    drop(launched);
    assert_eq!(taken.decided(session), []);
}

/// The session writes each answer back that it was given, so a part that starts again knows from the stream what was
/// answered. It asks for that call no more, and for the one that still waits once, which takes its answer. The yes of
/// the first part is told as arrived by the record of the keeper, and never as given to nobody. One that came past
/// the part has no record, and is told as not known.
#[test]
fn a_part_that_starts_again_asks_no_more_for_what_the_session_has_an_answer_to() {
    for by_the_part in [true, false] {
        let home = Home::new("launched-part-behind").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
            asks("call-1", "Bash"),
            asks("call-2", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ];
        let daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
        let taken = Arc::new(Taken::default());
        let launched = part_holding(home.folder(), &kit, Arc::clone(&taken) as Arc<dyn Intake>);
        let (daemon, launched, session, folder, taken) = asking_of(&home, daemon, launched, taken);
        daemon.within("both calls are asked for", || {
            taken.requested(session) == ["call-1", "call-2"]
        });
        let (yes, first) = (PermissionVerdict::Allow, a_record(&daemon));
        if by_the_part {
            let handed = answer_of(first, &launched.answers(), session, "call-1", yes);
            assert_eq!(became(handed), Outcome::Reached);
        } else {
            let asked = requests(&folder);
            let (_, request) = &asked[0];
            let input = serde_json::json!({ "command": "git push" });
            past_the_part()
                .send(
                    folder.to_str().expect("a folder of text"),
                    &hive_claude::steer::allow(request, &input),
                )
                .expect("the session takes a line");
        }
        daemon.within("the session writes the yes back", || {
            let lines = stream_lines(&folder);
            lines.iter().any(|line| line.contains("control_response"))
        });
        drop(launched);

        let past = stream_lines(&folder).len();
        let next = Arc::new(Taken::default());
        let mut again = part_holding(home.folder(), &kit, Arc::clone(&next) as Arc<dyn Intake>);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || next.count(session) >= past);
        daemon.within("what still waits is told", || {
            !next.requested(session).is_empty()
        });
        // The first daemon stopped before it heard what became of the yes, so the next one gives it again.
        let handed = answer_of(first, &again.answers(), session, "call-1", yes);
        let expected = if by_the_part {
            Outcome::Reached
        } else {
            Outcome::Unknown
        };
        assert_eq!(became(handed), expected, "{}", daemon.said());
        let handed = answer(&daemon, &again.answers(), session, "call-2", yes);
        assert_eq!(became(handed), Outcome::Reached, "{}", daemon.said());
        daemon.within("the second yes reaches the session", || {
            verdicts(&kit).len() == 2
        });
        drop(again);
        assert_eq!(
            next.requested(session),
            ["call-2"],
            "by the part: {by_the_part}: look at Waits::Answered in crates/hive-claude/src/launch/control.rs"
        );
        assert_eq!(verdicts(&kit), ["allow", "allow"]);
    }
}

/// A request that was answered by no record, as a daemon of another build may have sent it, is told
/// as not known: the harness holds an answer, and nothing tells whose.
#[test]
fn an_answer_to_a_request_that_was_answered_by_no_record_is_not_known() {
    let home = Home::new("launched-part-nobody").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ],
    );
    let [(_, request)] = requests(&folder).try_into().expect("one request");
    past_the_part()
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::allow(&request, &serde_json::json!({ "command": "git push" })),
        )
        .expect("the session takes a line");
    // The keeper wrote the yes, and the harness takes it a moment later.
    daemon.within("the yes reaches the session", || verdicts(&kit).len() == 1);
    assert_eq!(
        (
            became(answer(
                &daemon,
                &launched.answers(),
                session,
                "call-1",
                PermissionVerdict::Deny
            )),
            verdicts(&kit)
        ),
        (Outcome::Unknown, vec!["allow".to_owned()])
    );
}

/// A writer that holds each job while the test says so, and panics at each that it held where the test asks
/// for a fault.
struct Holding {
    inner: Arc<dyn Write>,
    holds: AtomicBool,
    faults: AtomicBool,
    waits: AtomicUsize,
}

impl Holding {
    fn before(inner: &Arc<dyn Write>) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::clone(inner),
            holds: AtomicBool::new(false),
            faults: AtomicBool::new(false),
            waits: AtomicUsize::new(0),
        })
    }
}

impl Write for Holding {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.waits.fetch_add(1, Ordering::SeqCst);
        let held = self.holds.load(Ordering::SeqCst);
        let (_open, pause) = mpsc::channel::<()>();
        while self.holds.load(Ordering::SeqCst) {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        assert!(
            !(held && self.faults.load(Ordering::SeqCst)),
            "the fault of the test"
        );
        self.inner.write(job)
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::new(Flight::default())
    }
}

/// A part that stops, as at a stop of the daemon, while its thread asks the writer for the record of
/// a command does not take the session for ended: a prompt and a stop stay kept, and the next start
/// does them.
#[test]
fn a_command_whose_record_is_asked_for_as_the_part_stops_is_done_by_the_next_start() {
    for route in ["sessions.prompt", "sessions.stop"] {
        let home = Home::new("launched-part-shut").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        drop(launched);
        let own = Arc::clone(&daemon.writer);
        let writer = Holding::before(&own);
        daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            taken.count(session) == stream_lines(&folder).len()
        });
        writer.holds.store(true, Ordering::SeqCst);
        let asked = writer.waits.load(Ordering::SeqCst);
        let body = if route == "sessions.prompt" {
            text(CARRY)
        } else {
            serde_json::json!({})
        };
        daemon
            .ask(&again, route, Some(session), &body)
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
        daemon.within("the thread of the part asks for the record", || {
            writer.waits.load(Ordering::SeqCst) > asked
        });
        let commands = again.commands();
        std::thread::scope(|scope| {
            scope.spawn(|| again.stop());
            daemon.within("the part takes no command", || {
                asked_of(
                    &commands,
                    "sessions.interrupt",
                    Some(session),
                    &serde_json::json!({}),
                )
                .is_err()
            });
            writer.holds.store(false, Ordering::SeqCst);
        });
        assert_eq!(
            left_pending(&folder),
            1,
            "{route} is lost to the next start: look at held in crates/hive/src/daemon/launched/part.rs: {}",
            daemon.diagnosed()
        );
        assert!(
            !daemon.diagnosed().contains("the session ended"),
            "{route}: {}",
            daemon.diagnosed()
        );
        daemon.writer = own;
        let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut next);
        if route == "sessions.prompt" {
            daemon.within("the next start sends the prompt", || {
                replayed(&folder, CARRY)
            });
        } else {
            daemon.within("the next start stops the session", || {
                !folder.join(REACH).exists() && next.held().is_empty()
            });
        }
        daemon.within("nothing of it is kept", || left_pending(&folder) == 0);
    }
}

/// A part whose thread waits for the writer, as for a hub that a long call holds, stops once the
/// grace of the daemon has passed, and says that it did not wait. The command stays kept, and the
/// thread sends nothing once its wait is over.
#[test]
fn a_part_whose_thread_waits_for_the_writer_stops_within_the_grace() {
    let home = Home::new("launched-part-grace").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let writer = Holding::before(&daemon.writer);
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    daemon.grace = Duration::from_millis(50);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        taken.count(session) == stream_lines(&folder).len()
    });
    writer.holds.store(true, Ordering::SeqCst);
    let asked = writer.waits.load(Ordering::SeqCst);
    daemon
        .ask(&again, "sessions.prompt", Some(session), &text(CARRY))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the thread of the part asks for the record", || {
        writer.waits.load(Ordering::SeqCst) > asked
    });
    let (stopped, stops) = mpsc::channel();
    let stopping = std::thread::spawn(move || {
        again.stop();
        let _ = stopped.send(());
        again
    });
    let ended = stops.recv_timeout(WAIT);
    writer.holds.store(false, Ordering::SeqCst);
    assert_eq!(
        ended,
        Ok(()),
        "the stop waits for a thread that the writer holds"
    );
    drop(stopping.join().expect("the thread of the stop"));
    daemon.within("the stop is said", || {
        daemon.diagnosed().contains("did not end within the grace")
    });
    // The thread holds the writer until it ends.
    let own = Arc::downgrade(&writer);
    drop(writer);
    daemon.writer = Arc::clone(&daemon.memory) as Arc<dyn Write>;
    daemon.within("the thread of the part ends", || own.strong_count() == 0);
    assert!(
        !replayed(&folder, CARRY),
        "the prompt went out after the stop"
    );
    assert_eq!(left_pending(&folder), 1, "{}", daemon.diagnosed());
}

/// A part that stops while its thread asks the writer for the record of an answer does not take the
/// session for ended: the answer is told as not reached and not as gone.
#[test]
fn an_answer_whose_record_is_asked_for_as_the_part_stops_is_not_told_as_gone() {
    let home = Home::new("launched-part-shut-answer").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder, _) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ],
    );
    drop(launched);
    let writer = Holding::before(&daemon.writer);
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut again);
    daemon.within("the stream is read again", || {
        asked_for(&taken, session, &folder, "call-1")
    });
    writer.holds.store(true, Ordering::SeqCst);
    let asked = writer.waits.load(Ordering::SeqCst);
    let answers = again.answers();
    let yes = |call| answer(&daemon, &answers, session, call, PermissionVerdict::Allow);
    let handed = yes("call-1");
    daemon.within("the thread of the part asks for the record", || {
        writer.waits.load(Ordering::SeqCst) > asked
    });
    std::thread::scope(|scope| {
        scope.spawn(|| again.stop());
        daemon.within("the part stops", || yes("call-9").is_err());
        writer.holds.store(false, Ordering::SeqCst);
    });
    assert!(folder.join(REACH).exists(), "the session runs");
    assert_eq!(
        (became(handed), verdicts(&kit)),
        (Outcome::NotReached, Vec::<String>::new()),
        "look at held in crates/hive/src/daemon/launched/part.rs: {}",
        daemon.diagnosed()
    );
}

/// An answer that comes while a stop takes the last lines of its session is told as gone: the
/// session ended, and the part holds it no more.
#[test]
fn an_answer_to_a_session_that_a_stop_lets_go_is_told_as_gone() {
    let home = Home::new("launched-part-let-go").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
    drop(launched);
    let relay = Relay::before(&folder);
    let intake = Halted::new(session, usize::MAX);
    let mut again = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut again);
    daemon.within("the stream is followed", || {
        intake.taken.count(session) == stream_lines(&folder).len()
    });
    // The follower gives the stream up and the keeper is gone, so the stop reads the stream on the
    // thread of the part.
    relay.cut();
    daemon.within("the follower gives up", || {
        daemon.diagnosed().contains("follows the launched session")
    });
    std::fs::write(folder.join(REACH), &relay.own).expect("the reach");
    last_turn(&daemon, &folder);
    let handed = intake.handed.load(Ordering::SeqCst);
    intake.to.store(handed, Ordering::SeqCst);
    daemon
        .ask(
            &again,
            "sessions.stop",
            Some(session),
            &serde_json::json!({}),
        )
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop reads the stream", || {
        intake.handed.load(Ordering::SeqCst) > handed
    });
    let told = answer(
        &daemon,
        &again.answers(),
        session,
        "call-1",
        PermissionVerdict::Allow,
    );
    intake.to.store(usize::MAX, Ordering::SeqCst);
    assert_eq!(
        became(told),
        Outcome::Gone,
        "look at answer in crates/hive/src/daemon/launched/part.rs: {}",
        daemon.diagnosed()
    );
}

/// The reach that the keeper of the session in a folder wrote, put back as the test ends, whatever it asserts: [`Ends`]
/// ends the keeper by it.
struct OwnReach(PathBuf, Vec<u8>);

impl OwnReach {
    /// Puts it back, where the keeper did not remove it since.
    fn is_back(&self) -> io::Result<()> {
        let reach = self.0.join(REACH);
        if reach.exists() {
            std::fs::write(reach, &self.1)?;
        }
        Ok(())
    }
}

impl Drop for OwnReach {
    fn drop(&mut self) {
        let _ = self.is_back();
    }
}

/// After a start of the daemon, a keeper that takes a connection and says nothing holds back the take-up of no other
/// session: the last of three is read from its first line while the two before it still wait for a word of theirs. Each
/// of them is taken up once its keeper answers.
///
/// The part asks a keeper on two threads: one takes the session up, and the other hands the keeper what its session is
/// searched for. The first connection to a silent port may be of either. So each session keeps the reach of the silent
/// port until the part said that the keeper did not answer the take-up.
#[test]
fn a_keeper_that_says_nothing_holds_back_no_other_session_after_a_start() {
    let home = Home::new("launched-part-silent-start").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, _, _) = one_session(&home, &kit, turns(2));
    for fruit in ["pears", "plums"] {
        let body = launch_body(&format!("Pick the {fruit}."));
        let session = daemon
            .ask(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
            .expect("a launch names its session");
        daemon.within("the session takes its brief", || {
            let folder = kept_folders(home.folder()).remove(&session);
            folder.is_some_and(|folder| !prompts_taken(&folder).is_empty())
        });
    }
    drop(launched);
    // The part takes them up in the order of their ids.
    let mut folders: Vec<_> = kept_folders(home.folder()).into_iter().collect();
    let (last, folder) = folders.pop().expect("a session");
    assert_eq!(folders.len(), 2);
    let silent: Vec<_> = (folders.iter())
        .map(|(_, folder)| {
            let own = std::fs::read(folder.join(REACH)).expect("the reach");
            let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
            let mut reach: serde_json::Value =
                serde_json::from_slice(&own).expect("the reach reads");
            let port = silent.local_addr().expect("the port's address").port();
            reach["port"] = serde_json::json!(port);
            let own = OwnReach(folder.clone(), own);
            std::fs::write(folder.join(REACH), reach.to_string()).expect("the reach");
            (silent, own)
        })
        .collect();
    let taken = Arc::new(Taken::default());
    // A follower whose ask is closed asks again at the port that it knows for this long, and then reads the reach anew.
    let mut again = part_asking(every_seam(home.folder()), &kit, &taken, 600);
    daemon.start(&mut again);
    let asked: Vec<_> = (silent.iter())
        .map(|(silent, _)| silent.accept().expect("the part asks each silent keeper"))
        .collect();
    daemon.within("the last session is read", || {
        taken.count(last) == stream_lines(&folder).len()
    });
    assert!(
        !daemon.diagnosed().contains("did not answer"),
        "a silent keeper was waited for first: look at Attacher::run in crates/hive/src/daemon/launched/part.rs"
    );
    for (session, _) in &folders {
        assert_eq!(taken.count(*session), 0, "a silent keeper gives no line");
    }
    // The silent ports close each connection from now on, and stay open to the end of the test: a port that refuses says
    // that the keeper is gone.
    drop(asked);
    let (silent, own): (Vec<_>, Vec<_>) = silent.into_iter().unzip();
    let silent = silent.into_iter().map(|silent| {
        let (open, over) = mpsc::channel::<()>();
        silent.set_nonblocking(true).expect("a port that waits not");
        std::thread::spawn(move || {
            let pause = Duration::from_millis(10);
            while over.recv_timeout(pause) == Err(mpsc::RecvTimeoutError::Timeout) {
                while silent.accept().is_ok() {}
            }
        });
        open
    });
    let _open: Vec<_> = silent.collect();
    for ((session, _), own) in folders.iter().zip(&own) {
        let unanswered = format!("the keeper of the session {session} did not answer");
        daemon.within("the take-up of each other session is not answered", || {
            daemon.diagnosed().contains(&unanswered)
        });
        own.is_back().expect("the reach");
    }
    for (session, folder) in &folders {
        daemon.within("each other session is taken up again", || {
            taken.count(*session) == stream_lines(folder).len()
        });
    }
    daemon.within("each is said to be taken up again", || {
        let said = daemon.diagnosed();
        said.matches("is taken up again, after").count() == folders.len()
    });
    let said = daemon.diagnosed();
    assert!(!said.contains("no longer runs"), "{said}");
}

/// An intake in which a fault ends the thread that gives it the first line.
struct FallsOnce {
    fell: AtomicBool,
    taken: Taken,
}

impl Intake for FallsOnce {
    fn take(&self, session: SessionId, observed: Observed) -> io::Result<()> {
        assert!(
            self.fell.swap(true, Ordering::SeqCst),
            "the fault of the test"
        );
        self.taken.take(session, observed)
    }
}

/// A fault that ends the take-up of a session loses no session: it is taken up again after a pause. That second ask waits
/// for no other session either: one beside it, whose keeper takes the connection and says nothing, still waits for its first.
#[test]
fn a_session_whose_take_up_a_fault_ended_is_taken_up_again() {
    let home = Home::new("launched-part-fault").expect("a folder");
    let mut daemon = Daemon::new(home.folder());
    let clock = Arc::new(SimulatedClock::new(at()));
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let folder = home.folder().join(SESSIONS).join("fault");
    let session = SessionId::new(at(), [17; RANDOM_BYTES]);
    // Its keeper took its reach away. A port that the test closed could be that of another test by the time of the ask.
    kept_with_a_line(&folder, session);
    let beside = home.folder().join(SESSIONS).join("silent");
    let silent = SessionId::new(at(), [18; RANDOM_BYTES]);
    kept_with_a_line(&beside, silent);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    reach_left_at(&beside, NO_PROCESS, port);
    let faulty = Arc::new(FallsOnce {
        fell: AtomicBool::new(false),
        taken: Taken::default(),
    });
    let intake = Arc::clone(&faulty) as Arc<dyn Intake>;
    let mut launched = part_into(home.folder(), home.folder(), intake, 1);
    daemon.start(&mut launched);
    let asked = listener.accept().expect("the part asks the silent keeper");
    daemon.within("the session is read and let go", || {
        clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
        !launched.held().contains(&session)
    });
    assert!(faulty.fell.load(Ordering::SeqCst));
    assert_eq!(faulty.taken.count(session), 1, "its line is not read");
    let unanswered = format!("the keeper of the session {silent} did not answer");
    assert!(
        !daemon.diagnosed().contains(&unanswered),
        "the second ask waited for the first of another session: look at Attacher::run in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(launched.held(), [silent]);
    drop((asked, listener));
}

/// A session whose keeper takes a connection and says nothing holds up no other: while a prompt to
/// it waits for an answer, an answer to a permission of another session, a prompt to a third and a
/// stop of a fourth are done.
#[test]
fn a_session_whose_keeper_says_nothing_holds_up_no_other() {
    let home = Home::new("launched-part-silent").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, asked, _, taken) = asking(
        &home,
        &kit,
        vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::Await(Awaited::Stop),
        ],
    );
    let daemon = daemon.with_kit(&kit, turns(3));
    let more: Vec<SessionId> = ["pears", "plums", "figs"]
        .iter()
        .map(|fruit| {
            let session = daemon
                .ask(
                    &launched,
                    "sessions.launch",
                    None,
                    &launch_body(&format!("Pick the {fruit}.")),
                )
                .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
                .expect("a launch names its session");
            daemon.within("the session is launched", || {
                launched.held().contains(&session) && !taken.trees(session).is_empty()
            });
            session
        })
        .collect();
    let folders = kept_folders(home.folder());
    let own = std::fs::read(folders[&more[0]].join(REACH)).expect("the reach");
    // A port that takes a connection and never answers it.
    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let mut reach: serde_json::Value = serde_json::from_slice(&own).expect("the reach reads");
    reach["port"] = serde_json::json!(silent.local_addr().expect("the port's address").port());
    std::fs::write(folders[&more[0]].join(REACH), reach.to_string()).expect("the reach");
    let ask = |route: &str, session: SessionId, body: serde_json::Value| {
        daemon
            .ask(&launched, route, Some(session), &body)
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    };
    ask("sessions.prompt", more[0], text(COUNT));
    let (held_up, _) = silent.accept().expect("the part asks the silent keeper");
    let told = answer(
        &daemon,
        &launched.answers(),
        asked,
        "call-1",
        PermissionVerdict::Allow,
    );
    ask("sessions.prompt", more[1], text(CARRY));
    ask("sessions.stop", more[2], serde_json::json!({}));
    assert_eq!(
        became(told),
        Outcome::Reached,
        "look at Hands in crates/hive/src/daemon/launched/part.rs"
    );
    daemon.within("the prompt reaches the third session", || {
        replayed(&folders[&more[1]], CARRY)
    });
    daemon.within("the fourth session is stopped", || {
        !launched.held().contains(&more[2])
    });
    assert!(
        !daemon.diagnosed().contains("; it is tried again"),
        "the silent keeper gave an answer, so nothing was held up"
    );
    // The keeper's own reach, by which the end of the test ends its session.
    std::fs::write(folders[&more[0]].join(REACH), own).expect("the reach");
    drop(held_up);
    drop(silent);
}

mod acts;
mod begun;
mod gone_on;
mod keys;
mod unbriefed;
mod unstarted;
mod unstopped;
