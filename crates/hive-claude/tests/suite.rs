//! The two conformance suites, run on the adapter of Claude Code that controls: the suite of
//! `hive-adapter` over a stand-in of the harness in memory ([`Desk`]), and the suite of the test
//! kit over the fake harness, which runs as a program and speaks the stream of Claude Code
//! ([`Installation`]).
//!
//! The adapter that only observes runs the suite of `hive-adapter` beside its declaration
//! (`src/adapter/suite.rs`). The one that controls declares more, so every rule is held for it too.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_adapter::suite::{Asking, Controls, Recording, StandIn, Take};
use hive_adapter::{Adapter, Cx, HarnessVersion, Known, Launch, Tree};
use hive_claude::adapter::{ClaudeCode, harness};
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Logins, Observing, Seams};
use hive_claude::launch::env::{EnvPlan, Login};
use hive_claude::launch::spawn::{Lines, Plan, Spawn};
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_claude::steer::QUESTION_TOOL;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::claude::stream::{KeySource, Stream};
use hive_testkit::fake::dialect::Started;
use hive_testkit::fake::install::{Install, Installed};
use hive_testkit::runner::home::Home;
use hive_testkit::suite::{Brief, Fixture};
use serde_json::{Value, json};

/// The time of the clock of the tests.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_766_000_000_000).expect("a time")
}

/// The person's own login of the profile, for every launch.
struct OwnLogin;

impl Logins for OwnLogin {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }
}

/// A definition that asks for nothing.
struct NoDefinition;

impl Definitions for NoDefinition {
    fn definition(&self, _: &Launch) -> io::Result<Definition> {
        Ok(Definition::default())
    }
}

/// What the daemon knows of its sessions in these tests: the start of each session whose stream
/// was observed before, as the store holds it from the first line of the stream on, also for a
/// control that takes the session up again.
#[derive(Default)]
struct Store(Mutex<BTreeSet<SessionId>>);

impl Known for Store {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        !lock(&self.0).insert(session)
    }
}

impl Observing for Store {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let clock = SimulatedClock::new(at());
        let entropy = SeededEntropy::new(7);
        observe(&Cx::new(
            NodeId::new(at(), [7; RANDOM_BYTES]),
            &clock,
            &entropy,
            self,
        ));
    }
}

/// The lock of `held`, also after a test that held it failed.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes the folder of a workspace and that of a profile that Hive's setup set up, in `home`, and
/// gives both.
fn folders_in(home: &Path) -> (PathBuf, PathBuf) {
    let (workspace, profile) = (home.join("workspace"), home.join("profile"));
    for folder in [&workspace, &profile] {
        std::fs::create_dir_all(folder).expect("a folder of a launch");
    }
    let entries = Entries {
        binary: "/opt/hive/bin/hive".into(),
        status_line: format!("/opt/hive/bin/hive{STATUS_WORDS}fedcba9876543210"),
        home: None,
        form: Form::Command,
    };
    let settings = hive_claude::setup::plan(Some(b"{}"), &entries)
        .expect("the setup of the profile")
        .after;
    std::fs::write(profile.join("settings.json"), settings).expect("the settings");
    (workspace, profile)
}

/// The adapter that controls the harness that `spawn` starts, whose sessions have their folders in
/// `home`.
fn controlling(home: &Path, spawn: Arc<dyn Spawn>, store: Arc<Store>) -> ClaudeCode {
    ClaudeCode::controlling(Seams {
        spawn,
        logins: Arc::new(OwnLogin),
        definitions: Arc::new(NoDefinition),
        // Windows starts a program by its whole name alone, and a launch refuses any other.
        program: home.join(format!("claude{}", std::env::consts::EXE_SUFFIX)),
        sessions: home.join("sessions"),
        observing: store,
    })
}

/// A line `can_use_tool` of the call `call` of the tool `tool`.
fn can_use(request: &str, tool: &str, call: &str) -> Vec<u8> {
    json!({
        "type": "control_request",
        "request_id": request,
        "request": {
            "subtype": "can_use_tool",
            "tool_name": tool,
            "input": {},
            "permission_suggestions": [],
            "tool_use_id": call,
        },
    })
    .to_string()
    .into_bytes()
}

/// The suite of `hive-adapter`, over a stand-in of the harness in memory.
mod in_memory {
    use super::*;

    /// The harness's id of the prompt of the one turn, invented.
    const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

    /// The harness's id of the one call, invented.
    const CALL: &str = "toolu_01Hc7Qm2Vx9Lr4Tz8Np3Ks6W";

    /// The folder of the session, invented.
    const FOLDER: &str = "/work/shop";

    /// A process of the stand-in: the session that it runs, the version that it started with, what
    /// it was sent, and where its lines go.
    struct Process {
        session: String,
        version: Option<HarnessVersion>,
        sent: Vec<String>,
        lines: Arc<dyn Lines>,
    }

    /// What the stand-in holds.
    #[derive(Default)]
    struct Holds {
        version: Option<HarnessVersion>,
        count: u64,
        processes: BTreeMap<String, Process>,
        reached: Vec<String>,
    }

    /// Claude Code installed on the desk of a test: it starts processes in memory, writes the
    /// request of a session on its stream where the suite has the session ask, and takes every
    /// line.
    struct Desk {
        holds: Mutex<Holds>,
        folders: (PathBuf, PathBuf),
        home: Home,
    }

    impl Desk {
        fn new() -> Self {
            let home = Home::new("claude-suite").expect("a folder of a test");
            Self {
                holds: Mutex::default(),
                folders: folders_in(home.folder()),
                home,
            }
        }
    }

    impl StandIn for Desk {
        fn install(&self, version: Option<HarnessVersion>) {
            lock(&self.holds).version = version;
        }

        fn reached(&self) -> Vec<String> {
            lock(&self.holds).reached.clone()
        }

        fn running(&self) -> Vec<String> {
            lock(&self.holds)
                .processes
                .values()
                .map(|process| {
                    format!(
                        "{} {:?} {:?}",
                        process.session, process.version, process.sent
                    )
                })
                .collect()
        }

        fn asks(&self) -> bool {
            true
        }

        fn ask(&self, session: &ExternalId, asking: &Asking) {
            let (call, tool) = match asking {
                Asking::Permission(call) => (call, "Bash"),
                Asking::Question(call) => (call, QUESTION_TOOL),
                _ => return,
            };
            let (request, lines) = {
                let mut holds = lock(&self.holds);
                holds.count += 1;
                let request = format!("req-{}", holds.count);
                let lines = holds
                    .processes
                    .values()
                    .find(|process| process.session == session.reported())
                    .map(|process| Arc::clone(&process.lines));
                (request, lines)
            };
            if let Some(lines) = lines {
                lines.line(0, &can_use(&request, tool, &call.reported()));
            }
        }

        fn folders(&self) -> (PathBuf, PathBuf) {
            self.folders.clone()
        }

        /// Every id that Claude Code gives a session is a UUID.
        fn harness_id(&self, drawn: &ExternalId) -> ExternalId {
            let id = SessionId::derived(&harness(), None, drawn);
            ExternalId::from_reported(&id.to_string()).expect("a UUID is an id")
        }

        /// Claude Code takes no setting that begins with a dash, and a drawn one may be as long as
        /// a setting can be: the name of a model that holds the id made of it.
        fn dial(&self, drawn: &DialSetting) -> DialSetting {
            let drawn = ExternalId::from_reported(&drawn.reported()).expect("a setting is an id");
            let id = SessionId::derived(&harness(), None, &drawn);
            DialSetting::from_reported(&format!("model-{id}")).expect("a setting")
        }
    }

    impl Spawn for Desk {
        fn version(&self, _: &Path, _: &EnvPlan) -> io::Result<Option<String>> {
            Ok(lock(&self.holds)
                .version
                .as_ref()
                .map(|version| version.as_str().to_owned()))
        }

        fn start(&self, plan: &Plan, lines: Arc<dyn Lines>) -> io::Result<String> {
            let mut holds = lock(&self.holds);
            holds.count += 1;
            let id = format!("process-{}", holds.count);
            holds.reached.push(format!("start {id} {:?}", plan.args));
            let process = Process {
                session: plan.session.reported().into_owned(),
                version: holds.version.clone(),
                sent: Vec::new(),
                lines,
            };
            holds.processes.insert(id.clone(), process);
            Ok(id)
        }

        fn send(&self, process: &str, line: &str) -> io::Result<()> {
            let mut holds = lock(&self.holds);
            holds
                .processes
                .get_mut(process)
                .ok_or(io::ErrorKind::NotFound)?
                .sent
                .push(line.to_owned());
            holds.reached.push(format!("send {process} {line}"));
            Ok(())
        }

        fn end(&self, process: &str) -> io::Result<()> {
            let mut holds = lock(&self.holds);
            if holds.processes.remove(process).is_some() {
                holds.reached.push(format!("end {process}"));
            }
            Ok(())
        }

        fn attach(&self, process: &str, _: u64, lines: Arc<dyn Lines>) -> io::Result<()> {
            lock(&self.holds)
                .processes
                .get_mut(process)
                .ok_or(io::ErrorKind::NotConnected)?
                .lines = lines;
            Ok(())
        }
    }

    fn controls() -> Controls<ClaudeCode> {
        let desk = Arc::new(Desk::new());
        Controls::Yes {
            adapter: controlling(
                desk.home.folder(),
                Arc::clone(&desk) as Arc<dyn Spawn>,
                Arc::default(),
            ),
            harness: desk,
        }
    }

    /// The adapter that controls, for the tests that only observe through it: it starts nothing.
    fn make() -> ClaudeCode {
        controlling(Path::new("home"), Arc::new(Nothing), Arc::default())
    }

    /// A harness that nothing reaches.
    struct Nothing;

    impl Spawn for Nothing {
        fn version(&self, _: &Path, _: &EnvPlan) -> io::Result<Option<String>> {
            Ok(None)
        }

        fn start(&self, _: &Plan, _: Arc<dyn Lines>) -> io::Result<String> {
            Err(io::ErrorKind::Unsupported.into())
        }

        fn send(&self, _: &str, _: &str) -> io::Result<()> {
            Err(io::ErrorKind::NotFound.into())
        }

        fn end(&self, _: &str) -> io::Result<()> {
            Ok(())
        }

        fn attach(&self, _: &str, _: u64, _: Arc<dyn Lines>) -> io::Result<()> {
            Err(io::ErrorKind::NotConnected.into())
        }
    }

    /// One session that the person started, made by hand in the forms of the hooks and of the
    /// status line: a start, one turn with one call of a tool that asks and one worker, and an end.
    /// The status line states the version in its body, and each hook has it stated beside it, as
    /// the launch of Hive does. The inputs of the worker name no id of it, so they give no event
    /// and still ask the rule list at their points.
    fn recording(take: &Take) -> Recording {
        let bytes = |value: &Value| serde_json::to_vec(value).expect("JSON");
        let hook = |point: &str, more: Value| {
            let mut input = json!({
                "hook_event_name": point,
                "session_id": take.session,
                "cwd": FOLDER,
            });
            for (name, value) in more.as_object().into_iter().flatten() {
                input[name] = value.clone();
            }
            (Source::Hook, bytes(&input))
        };
        let call = json!({
            "prompt_id": PROMPT,
            "tool_name": "Bash",
            "tool_use_id": CALL,
            "tool_input": {"command": "ls"},
        });
        let mut asked = call.clone();
        asked["tool_use_id"].take();
        if let Some(asked) = asked.as_object_mut() {
            asked.remove("tool_use_id");
        }
        let mut ran = call.clone();
        ran["duration_ms"] = json!(12);
        let worker = json!({"prompt_id": PROMPT, "agent_type": "looker"});
        let mut status = json!({
            "session_id": take.session,
            "cwd": FOLDER,
            "model": {"id": "a-model"},
            "effort": {"level": "medium"},
            "cost": {"total_cost_usd": 0},
            "context_window": {"context_window_size": 200_000, "current_usage": null},
        });
        if let Some(version) = &take.version {
            status["version"] = json!(version.as_str());
        }
        Recording::new(
            vec![
                hook(
                    "SessionStart",
                    json!({"source": "startup", "model": "a-model"}),
                ),
                (Source::StatusLine, bytes(&status)),
                hook(
                    "UserPromptSubmit",
                    json!({"prompt_id": PROMPT, "prompt": "Deliver the ticket."}),
                ),
                hook("PreToolUse", call),
                hook("PermissionRequest", asked),
                hook("PostToolUse", ran),
                hook("SubagentStart", worker.clone()),
                hook("SubagentStop", worker),
                hook("Stop", json!({"prompt_id": PROMPT})),
                hook(
                    "SessionEnd",
                    json!({"prompt_id": PROMPT, "reason": "prompt_input_exit"}),
                ),
            ],
            None,
        )
        .with_stated(take.version.clone(), vec![Source::Hook])
    }

    hive_adapter::adapter_suite!(make, recording, controls);
}

/// The suite of the test kit, over the fake harness, which runs as a program.
mod as_a_program {
    use super::*;

    /// The pause between two looks at a stream that wrote nothing new.
    const LOOKED_AGAIN: Duration = Duration::from_millis(5);

    /// How often a follower that was let go looks again for the first line of a process that runs:
    /// ten seconds and more.
    const LOOKS_FOR_THE_FIRST: u32 = 2_000;

    /// The thread that gives the lines of a stream, told to end once the process of the session
    /// ended, or once the test let it go.
    struct Follower {
        ended: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Follower {
        fn drop(&mut self) {
            self.ended.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// The fake harness that the suite installed, as the seam of the control: it starts, reaches
    /// and ends each process through the kit, and gives the lines of its stream as the kit keeps
    /// them in the folder.
    struct Installation {
        install: Arc<dyn Install>,
        followers: Mutex<BTreeMap<String, Follower>>,
    }

    impl Installation {
        /// The folder of the installed harness.
        fn folder(&self) -> io::Result<Installed> {
            self.install
                .folder()
                .map(|folder| Installed::at(folder.to_owned()))
                .ok_or_else(|| io::Error::other("the installed harness has no folder"))
        }

        /// Gives `lines` each line of the stream of `session` from the byte `from` on.
        fn follow(&self, session: &str, from: usize, lines: Arc<dyn Lines>) -> io::Result<()> {
            let folder = self.folder()?;
            let ended = Arc::new(AtomicBool::new(false));
            let (told, id) = (Arc::clone(&ended), session.to_owned());
            let install = Arc::clone(&self.install);
            let thread = thread::spawn(move || {
                let (_open, pause) = mpsc::channel::<()>();
                let (mut from, mut read, mut looks) = (from, false, 0);
                loop {
                    // Read before the stream is, so that nothing written before the end is lost.
                    let last = told.load(Ordering::SeqCst);
                    let stream = folder.stream(&id);
                    let mut new = stream.get(from..).unwrap_or_default();
                    while let Some(end) = new.iter().position(|byte| *byte == b'\n') {
                        lines.line(
                            from as u64,
                            new.get(..end).unwrap_or_default().trim_ascii_end(),
                        );
                        from += end + 1;
                        read = true;
                        new = stream.get(from..).unwrap_or_default();
                    }
                    // The kit keeps what a process says a moment after the process said it. A
                    // follower that is let go while its process runs waits for the first line, the
                    // start of the session: the control that takes the session up next would find
                    // it new.
                    if last && (read || looks == LOOKS_FOR_THE_FIRST || !install.runs(&id)) {
                        return;
                    }
                    looks += u32::from(last);
                    let _ = pause.recv_timeout(LOOKED_AGAIN);
                }
            });
            lock(&self.followers).insert(
                session.to_owned(),
                Follower {
                    ended,
                    thread: Some(thread),
                },
            );
            Ok(())
        }
    }

    impl Spawn for Installation {
        fn version(&self, _: &Path, _: &EnvPlan) -> io::Result<Option<String>> {
            self.install.version()
        }

        fn start(&self, plan: &Plan, lines: Arc<dyn Lines>) -> io::Result<String> {
            // What an earlier process of the session wrote went to the lines of its own launch.
            let session = plan.session.reported().into_owned();
            let before = self.folder()?.stream(&session).len();
            self.install.start(&plan.args)?;
            self.follow(&session, before, lines)?;
            Ok(session)
        }

        fn send(&self, process: &str, line: &str) -> io::Result<()> {
            self.install.send(process, line)
        }

        fn end(&self, process: &str) -> io::Result<()> {
            self.install.end(process)?;
            let follower = lock(&self.followers).remove(process);
            drop(follower);
            Ok(())
        }

        fn attach(&self, process: &str, from: u64, lines: Arc<dyn Lines>) -> io::Result<()> {
            if !self.install.runs(process) {
                return Err(io::ErrorKind::NotConnected.into());
            }
            self.follow(process, usize::try_from(from).unwrap_or(usize::MAX), lines)
        }
    }

    /// The fixture of the adapter that controls: the fake harness speaks the stream of Claude
    /// Code, and its session takes the brief of a launch as its first prompt.
    fn fixture() -> Fixture {
        let store = Arc::new(Store::default());
        Fixture::new(
            Box::new(Stream::new(Started::default(), KeySource::None)),
            Box::new(move |install: Arc<dyn Install>| -> Arc<dyn Adapter> {
                // The home of the test, in which the suite names the folders of each launch, holds
                // the folder of the harness. The tests that only observe have none.
                let home = install
                    .folder()
                    .and_then(Path::parent)
                    .map(Path::to_owned)
                    .unwrap_or_default();
                if home.is_absolute() {
                    folders_in(&home);
                }
                Arc::new(controlling(
                    &home,
                    Arc::new(Installation {
                        install,
                        followers: Mutex::default(),
                    }),
                    Arc::clone(&store),
                ))
            }),
            true,
        )
        .speaking(HARNESS, Brief::FirstPrompt)
    }

    hive_testkit::harness_suite!(fixture);
}
