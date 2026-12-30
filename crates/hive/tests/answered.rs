//! A permission that a worker two levels down asks for is answered on the command line and reaches that
//! worker, also over a restart of the daemon, and no session above it is given anything. And no process of a
//! session does what is the person's: a worker that tries to answer the item of another, to confirm the
//! standing rules, to turn the setting steer or to get the address of a page is refused each of them, over the
//! real program. And an answer that waits for the keeper of its session as the person turns steer off does not
//! go in, and goes in once steer is on again, a yes as a yes and a no as a no. And a question of an agent is
//! refused a yes, takes the words of the person from `hive answer`, and reaches the harness as the answer to
//! that question. And a daemon that starts after the calls ran does not say that the answers of the person to
//! them were given to nobody.
//!
//! The worker asks for two calls of one tool at once, so that an answer which went to the other call, or
//! let another input run than its item showed, is seen. The daemon holds both calls before the worker asks,
//! and the person is asked by them: Claude Code runs `PreToolUse` before it asks for a permission, and the fake
//! runs it only before the call runs, after the answer. So the test hands both in, through `hive hook` as the
//! hook of a session does.
//!
//! Three sessions run in one run: a coordinator, a worker that the coordinator started, and one that this
//! worker started. Each is the fake harness of the test kit in the dialect of Claude Code, below a keeper
//! of its own, and runs the hooks of its settings, which are `hive hook claude-code` of this build over the
//! home of the test. `hive answer` runs as a person runs it. No program of the test gets a variable of a
//! session of Claude Code from which the test itself is run.
//!
//! The setting steer is turned on through the daemon's own path, and holds from the next start. No daemon
//! of this build is given what a launch needs, so a daemon in the process of the test launches the three,
//! over seams of the test. After it comes `hive daemon` as a process of its own. It takes the sessions over
//! from their keepers by itself, and nothing of the test stands between it and them.

use std::collections::BTreeMap;
use std::env::consts::EXE_SUFFIX;
use std::ffi::OsString;
use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::{HOME_VAR, read_api_file};
use hive::daemon::inbox::send::{HeldSessions, Says, ToSession, Told};
use hive::daemon::launched::commands::{
    Bodies, LaunchSeams, Placed, Placing, Profiles, Runs, ToPlace, Workspaces,
};
use hive::daemon::launched::keeper::{REACH, STREAM};
use hive::daemon::launched::part::{
    Answers, Given, Intake, KEPT, Keeper, Kept, Launched, NotHeld, SESSIONS, Versions,
};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::listen::{self, Config};
use hive::daemon::live::{Growth, Watch};
use hive::daemon::parts::{Known, Log, Part as _, With};
use hive::daemon::paths::{STEER_OFF, STEER_ON};
use hive::daemon::ruled::Launches;
use hive::daemon::served::{Deciding, Through, Write};
use hive::daemon::sources::{SystemClock, SystemEntropy, pause};
use hive::enforce::launch::Left;
use hive::sanitizer::HomeSanitizer;
use hive_adapter::{AdapterLevel, Capability, Cx, HarnessVersion, Launch, Observed, Tree};
use hive_api::server::read::World;
use hive_claude::adapter::{declaration, harness};
use hive_claude::launch::args::Definition;
use hive_claude::launch::control::{Definitions, Judged, Logins, Observing};
use hive_claude::launch::env::Login;
use hive_claude::launch::spawn::Spawn as _;
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_core::account::Limit;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, draw};
use hive_core::event::{KindName, Source, run};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RANDOM_BYTES, SessionId, WorkspaceId};
use hive_core::placement::{AccountRef, Placement, PlacementFields};
use hive_core::plan::DefinitionVersion;
use hive_core::time::Timestamp;
use hive_store::contract::{Blobs, Reader};
use hive_testkit::fake::args::{HOOK_COMMAND, HOOK_WAIT_MS};
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::install::{Folder, Installed, Reached};
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed, ToolEnd};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};
use tokio::sync::oneshot;

/// The binary under test.
const HIVE: &str = env!("CARGO_BIN_EXE_hive");

/// The bound of each wait of the test, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// The pause between two looks at what a wait waits for.
const TICK: Duration = Duration::from_millis(20);

/// The version of the fake harness, which the declaration tests.
const VERSION: &str = "2.1.347";

/// The briefs of the three sessions, from the top down.
const COORDINATOR: &str = "Bring the harvest in.";
const WORKER: &str = "Pick the apples.";
const BELOW: &str = "Carry the baskets.";

/// The brief of a session that makes a call of its own, before which its harness runs [`helper`].
const TRIES: &str = "Try the gate.";

/// The brief of a session that asks the person a question, the question, and the harness's id of its call.
const ASKS: &str = "Ask which basket.";
const QUESTION: &str = "Which basket goes first?";
const ASKED: &str = "call-4";

/// The two calls of one tool that the lowest one asks for at once, and the ids of the harness for them.
const CALLS: [&str; 2] = ["git push origin apples", "git push origin baskets"];
const IDS: [&str; 2] = ["call-1", "call-2"];

/// The input of the call with which the fake harness asks [`QUESTION`].
fn asks() -> Value {
    json!({ "questions": [{ "question": QUESTION, "options": [] }] })
}

/// The time in the ids that the test makes.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_790_000_000_000).expect("a time")
}

/// The seams of a launch, over the folders of the home of the test and the fake harness in `kit`.
struct Orchard {
    home: PathBuf,
    kit: PathBuf,
    /// The program of the harness, under the name of Claude Code: the daemon takes no other for the
    /// harness of a session.
    program: PathBuf,
    /// What the harness of each session has in its environment beside where its kit lies.
    vars: Vec<(OsString, OsString)>,
    node: NodeId,
    /// The agent that starts the next session.
    above: Mutex<Option<AgentId>>,
    /// The harness's own id of each session, by its brief.
    launched: Mutex<BTreeMap<String, String>>,
}

impl Orchard {
    /// The harness of each session has `vars` in its environment.
    fn new(home: &Path, vars: Vec<(OsString, OsString)>) -> Arc<Self> {
        let built = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
        let program = home.join("bin").join(format!("claude{EXE_SUFFIX}"));
        std::fs::create_dir_all(home.join("bin")).expect("a folder");
        std::fs::hard_link(&built, &program)
            .or_else(|_| std::fs::copy(&built, &program).map(drop))
            .expect("the harness under the name of Claude Code");
        let kit = Folder::with_dialect(home.join("kit"), program.clone(), HARNESS)
            .unwrap_or_else(|why| panic!("the harness of the test: {why}"));
        let installed = kit.installed();
        installed.install(Some(VERSION)).expect("it is installed");
        for folder in ["workspace", "profile"] {
            std::fs::create_dir_all(home.join(folder)).expect("a folder");
        }
        let entries = Entries {
            binary: HIVE.into(),
            status_line: format!("{HIVE}{STATUS_WORDS}fedcba9876543210"),
            home: Some(home.to_str().expect("a home of text").into()),
            form: Form::Command,
        };
        let settings = hive_claude::setup::plan(Some(b"{}"), &entries).expect("the setup");
        std::fs::write(home.join("profile").join("settings.json"), settings.after)
            .expect("the settings");
        Arc::new(Self {
            home: home.to_owned(),
            kit: installed.folder().to_path_buf(),
            program,
            vars,
            node: hive::vault::node(home).unwrap_or_else(|why| panic!("the node: {why}")),
            above: Mutex::default(),
            launched: Mutex::default(),
        })
    }

    /// The harness's own id of the session with the brief `brief`.
    fn id(&self, brief: &str) -> String {
        lock(&self.launched)[brief].clone()
    }

    /// Hands the call `call` of `tool` with `input` in the session `session` to the daemon, as the hook of
    /// Claude Code does before it asks for the permission of that call.
    fn calls(&self, session: &str, call: &str, tool: &str, input: &Value) -> io::Result<()> {
        let transcript = self.home.join("profile").join(format!("{session}.jsonl"));
        let input = json!({
            "session_id": session,
            "transcript_path": transcript,
            "cwd": self.home.join("workspace"),
            "hook_event_name": "PreToolUse",
            "prompt_id": format!("{session}.prompt"),
            "permission_mode": "default",
            "tool_name": tool,
            "tool_input": input,
            "tool_use_id": call,
        });
        let (well, said) = ran(&self.home, &["hook", "claude-code"], &input.to_string());
        if well {
            Ok(())
        } else {
            Err(io::Error::other(said))
        }
    }

    /// What reached the harness of the session with the brief `brief` after its start, line by line.
    fn reached(&self, brief: &str) -> Vec<Value> {
        let id = self.id(brief);
        (Installed::at(self.kit.clone()).reached().iter())
            .filter_map(|line| serde_json::from_str::<Reached>(line).ok())
            .filter(|reached| reached.session == id)
            .filter_map(|reached| serde_json::from_str(&reached.what).ok())
            .collect()
    }

    /// What the session with the brief `brief` was told of the calls that it asked for, in order: the
    /// verdict, the input of the call by the request in its own stream, and the input that came back.
    fn told(&self, brief: &str) -> Vec<(Value, Value, Value)> {
        let streams: String = (folders(&self.home).iter())
            .filter_map(|folder| std::fs::read_to_string(folder.join(STREAM)).ok())
            .collect();
        let asked: Vec<Value> = (streams.lines())
            .filter_map(|line| serde_json::from_str(line).ok())
            .filter(|line: &Value| line["type"] == "control_request")
            .collect();
        (self.reached(brief).iter())
            .filter(|sent| sent["type"] == "control_response")
            .map(|sent| {
                let answer = &sent["response"];
                let call = (asked.iter())
                    .find(|request| request["request_id"] == answer["request_id"])
                    .unwrap_or_else(|| panic!("no session asked for {answer}"));
                let said = &answer["response"];
                let input = call["request"]["input"].clone();
                (
                    said["behavior"].clone(),
                    input,
                    said["updatedInput"].clone(),
                )
            })
            .collect()
    }

    fn seams(self: &Arc<Self>) -> LaunchSeams {
        let own = Arc::clone(self);
        LaunchSeams {
            placement: Some(Arc::clone(&own) as Arc<dyn Placing>),
            workspace: Some(Arc::clone(&own) as Arc<dyn Workspaces>),
            profile: Some(Arc::clone(&own) as Arc<dyn Profiles>),
            logins: Some(Arc::clone(&own) as Arc<dyn Logins>),
            definitions: Some(Arc::clone(&own) as Arc<dyn Definitions>),
            runs: Some(Arc::clone(&own) as Arc<dyn Runs>),
            program: Some(self.program.clone()),
            bodies: Some(own),
            sanitizer: Some(HomeSanitizer::of(&self.home, Arc::new(SystemClock))),
            ..LaunchSeams::default()
        }
    }
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Placing for Orchard {
    fn place(&self, _: &ToPlace, _: &mut dyn Deciding) -> io::Result<Placed> {
        Ok(Placed {
            events: Vec::new(),
            left: Left::Unheld,
            parent: *lock(&self.above),
            step: None,
            placement: Placement::new(PlacementFields::Observed {
                harness: harness(),
                node: self.node,
                workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
                model: None,
                effort: None,
                account: None,
            })
            .expect("a placement"),
        })
    }
}

impl Workspaces for Orchard {
    fn workspace(&self, _: ProjectId, _: &Placement) -> io::Result<PathBuf> {
        Ok(self.home.join("workspace"))
    }
}

impl Profiles for Orchard {
    fn profile(&self, _: &Placement) -> io::Result<PathBuf> {
        Ok(self.home.join("profile"))
    }
}

impl Logins for Orchard {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Profile)
    }
}

impl Bodies for Orchard {
    /// No test reads a brief back, so its text is kept nowhere.
    fn keep(&self, _: &mut dyn Blobs, text: &str) -> io::Result<BodyRef> {
        BodyRef::try_from(format!("sha256:{:064x}", text.len())).map_err(io::Error::other)
    }
}

impl Runs for Orchard {
    fn defined(&self, _: ProjectId) -> io::Result<run::Defined> {
        let version = format!("sha256:{}", "ab".repeat(32));
        let version = ExternalId::from_reported(&version).expect("a version");
        Ok(run::Defined {
            definitions: vec![run::Definition::Router {
                origin: run::DefinitionOrigin::Shipped {},
                version: DefinitionVersion::new(version),
            }],
        })
    }
}

impl Definitions for Orchard {
    /// Asked before the harness starts and after the log holds the launch, and told the id of the session:
    /// its script is put here. The lowest one asks for two calls of one tool at once, of which the daemon is
    /// told here, runs both once they are answered, and waits, as those above it do from their brief on.
    fn definition(&self, launch: &Launch) -> io::Result<Definition> {
        let id = launch.harness_id.as_ref().expect("the harness takes an id");
        let run = |call: &str, input: &str| Step::Tool {
            id: call.into(),
            name: "Bash".into(),
            input: input.into(),
            takes_ms: 0,
            ends: ToolEnd::Result { text: "ok".into() },
        };
        let mut steps = vec![
            Step::Start { resumed_from: None },
            Step::Await(Awaited::FollowUp),
        ];
        if launch.brief == BELOW {
            for (call, input) in IDS.into_iter().zip(CALLS) {
                self.calls(id.as_str(), call, "Bash", &json!({ "input": input }))?;
                steps.push(Step::Permission {
                    id: call.into(),
                    tool: "Bash".into(),
                    input: input.into(),
                });
            }
            // The answer to the call that was asked last, which is given last. Both then run.
            steps.push(Step::Await(Awaited::Answer));
            steps.extend([run(IDS[0], CALLS[0]), run(IDS[1], CALLS[1])]);
        } else if launch.brief == TRIES {
            steps.push(run("call-3", "ls"));
        } else if launch.brief == ASKS {
            self.calls(id.as_str(), ASKED, "AskUserQuestion", &asks())?;
            steps.push(Step::Question {
                id: ASKED.into(),
                text: QUESTION.into(),
            });
        }
        steps.extend([Step::Await(Awaited::FollowUp), Step::End { exit: 0 }]);
        let script = Script {
            script: SCRIPT,
            harness: HARNESS.into(),
            version: Some(VERSION.into()),
            session: id.as_str().to_owned(),
            parent: None,
            model: "claude-orchard-1".into(),
            workspace: "orchard".into(),
            start_ms: 1_790_000_000_000,
            steps: (steps.into_iter().zip(0..))
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        };
        lock(&self.launched).insert(launch.brief.clone(), id.as_str().to_owned());
        Installed::at(self.kit.clone()).put(&script).map(drop)?;
        Ok(Definition::default())
    }
}

/// What the part is given of the hub, as the daemon gives it (`daemon/launching.rs`).
struct OfTheHub(Weak<dyn Write>);

impl Observing for OfTheHub {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        if let Some(writer) = self.0.upgrade() {
            writer.observing(observe);
        }
    }
}

impl Intake for OfTheHub {
    fn take(&self, _: SessionId, observed: Observed) -> io::Result<()> {
        let writer = self
            .0
            .upgrade()
            .ok_or_else(|| io::Error::other("stopped"))?;
        (writer.take(&harness(), observed, None)).map_err(|not| io::Error::other(not.to_string()))
    }
}

struct Holds(Versions);

impl Launches for Holds {
    fn version(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        self.0.of(harness, session)
    }

    fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        self.0.tree(harness, session)
    }
}

struct Into(Answers);

impl HeldSessions for Into {
    fn give(&self, answer: ToSession, told: Told) -> Result<(), NotHeld> {
        let judged = match answer.says {
            Says::Allow { shown } => match answer.words {
                Some(text) => Judged::Words { shown, text },
                None => Judged::Yes { shown },
            },
            Says::Deny => Judged::No,
        };
        (self.0).answer(answer.record, answer.session, answer.call, judged, told)
    }
}

/// The log, as the part reads it at its start.
struct LogOf<'a>(&'a dyn Write);

impl Log for LogOf<'_> {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        self.0.reader()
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

/// The daemon in the process of the test, with a part that launches over the seams of the test.
struct Launching {
    part: Launched,
    writer: Arc<dyn Write>,
    stop: oneshot::Sender<()>,
    served: JoinHandle<io::Result<()>>,
}

impl Launching {
    fn start(home: &Path, orchard: &Arc<Orchard>) -> Self {
        let (diagnostics, queue) = Diagnostics::new();
        queue.write_to(io::stderr()).expect("the diagnostics");
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let config = Config {
            home: home.to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        };
        let entropy = Arc::new(SystemEntropy);
        let started = listen::start(&config, Arc::clone(&clock), entropy, diagnostics.clone())
            .unwrap_or_else(|why| panic!("the daemon starts: {why}"));
        let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&started.hub)));
        let (stop, stopped) = oneshot::channel();
        let served = thread::spawn(move || {
            listen::serve(started, async move {
                let _ = stopped.await;
            })
        });
        within("the daemon serves", || {
            (ask(home, "GET", "/v1/installation", None).0 == 200).then_some(())
        });
        let mut declaration = declaration();
        for able in [
            Capability::FollowUp,
            Capability::Interrupt,
            Capability::AnswerPermission,
        ] {
            let exec = [AdapterLevel::Exec].into();
            declaration.capabilities.insert(able, exec);
        }
        let limit = KindName::of::<Limit>();
        (declaration.writers.unkeyed).insert(limit, Source::LaunchStream);
        let mut keeper = Keeper::this_program().expect("this program");
        keeper.program = HIVE.into();
        keeper.words.insert(0, "daemon".into());
        keeper.vars = vec![
            (
                hive_testkit::fake::args::HOME.into(),
                orchard.kit.clone().into(),
            ),
            (hive_testkit::fake::args::DIALECT.into(), HARNESS.into()),
        ];
        keeper.vars.extend(orchard.vars.iter().cloned());
        // A keeper starts with the variables of this process, less none: an empty one names nothing.
        (keeper.vars).extend(outer().into_iter().map(|name| (name, OsString::new())));
        let mut part = Launched::new(Given {
            keeper,
            declaration,
            observing: Arc::new(OfTheHub(Arc::downgrade(&writer))),
            intake: Arc::new(OfTheHub(Arc::downgrade(&writer))),
            entropy: Arc::new(SystemEntropy),
            seams: orchard.seams(),
        });
        part.start(&With {
            home,
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: 0,
            log: &LogOf(writer.as_ref()),
            grace: WAIT,
        })
        .expect("the part starts");
        writer.launched_by(Arc::new(Holds(part.versions())));
        writer.steered_by(Box::new(part.commands()));
        writer.answers_into(Arc::new(Into(part.answers())));
        Self {
            part,
            writer,
            stop,
            served,
        }
    }

    /// Stops the daemon and leaves the sessions to their keepers.
    fn stop(mut self) {
        self.part.stop();
        drop((self.part, self.writer));
        let _ = self.stop.send(());
        let ended = self.served.join().expect("the daemon ends");
        ended.unwrap_or_else(|why| panic!("the daemon stops: {why}"));
    }
}

/// The variables that a session of Claude Code gave this process, where the test is run from one: a hook
/// that inherits `CLAUDE_PID` names the harness of that session for its own, and the test then stands below it.
fn outer() -> Vec<OsString> {
    let of_a_session = |name: &OsString| {
        let name = name.to_string_lossy();
        ["CLAUDE_PID", "CLAUDECODE"].contains(&&*name) || name.starts_with("CLAUDE_CODE_")
    };
    (std::env::vars_os().map(|(name, _)| name))
        .filter(of_a_session)
        .collect()
}

/// A program of the test, which is ended where it still runs when this is dropped.
struct Program(Child);

impl Program {
    /// `hive <words>` of this build over `home`, with an input that the test gives it, and with nothing of
    /// an [`outer`] session.
    fn hive(home: &Path, words: &[&str], output: Stdio, errors: Stdio) -> Self {
        let mut command = Command::new(HIVE);
        command.args(words).env(HOME_VAR, home);
        for name in outer() {
            command.env_remove(name);
        }
        let started = (command.stdin(Stdio::piped()).stdout(output).stderr(errors)).spawn();
        Self(started.unwrap_or_else(|why| panic!("hive {words:?} does not start: {why}")))
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `hive daemon` of this build over `home`, until it is dropped.
struct Daemon(Program);

impl Daemon {
    fn start(home: &Path) -> Self {
        Self::saying(home, Stdio::inherit())
    }

    /// [`Daemon::start`], which says what it says into `log`.
    fn saying(home: &Path, log: Stdio) -> Self {
        let before = read_api_file(home).ok().map(|api| api.port);
        assert_eq!(before, None, "the daemon before took its api.json away");
        let words = ["daemon", "--until-stdin-ends"];
        let mut program = Program::hive(home, &words, Stdio::null(), log);
        within("hive daemon serves", || {
            let ended = program.0.try_wait().expect("its state");
            assert!(ended.is_none(), "hive daemon ended with {ended:?}");
            read_api_file(home).ok()
        });
        Self(program)
    }

    fn stop(mut self) {
        let program = &mut self.0.0;
        drop(program.stdin.take());
        let ended = within("hive daemon stops", || {
            program.try_wait().expect("its state")
        });
        assert!(ended.success(), "hive daemon ended with {ended}");
    }
}

/// Ends what a keeper of the home still holds when the test ends, whatever it asserts.
struct Ends(PathBuf);

impl Drop for Ends {
    fn drop(&mut self) {
        let words = vec!["daemon".into(), "keep".into()];
        let clock = Arc::new(SystemClock);
        let spawn = KeeperSpawn::new(HIVE.into(), words, clock, Diagnostics::new().0);
        for folder in folders(&self.0) {
            if let (true, Some(process)) = (folder.join(REACH).exists(), folder.to_str()) {
                let _ = spawn.end(process);
            }
        }
    }
}

/// The folders of the sessions that the home keeps.
fn folders(home: &Path) -> Vec<PathBuf> {
    (std::fs::read_dir(home.join(SESSIONS)).into_iter().flatten())
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

/// What `look` finds, within [`WAIT`].
fn within<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let deadline = Deadline::after(WAIT);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(!deadline.passed(), "not within {WAIT:?}: {what}");
        pause(TICK);
    }
}

/// The status and the body of the answer of the daemon of `home` to a request with the token of its
/// `api.json`, as a command where `body` is there.
fn ask(home: &Path, method: &str, target: &str, body: Option<&Value>) -> (u16, Value) {
    let api = read_api_file(home).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, api.port));
    let mut stream = TcpStream::connect_timeout(&address, WAIT).expect("a connection");
    (stream.set_read_timeout(Some(WAIT))).expect("a bound of the read");
    let (command, body) = match body {
        Some(body) => {
            let id = (draw(&SystemClock, &SystemEntropy).expect("an id")).uuid();
            let more = format!("Hive-Command: {id}\r\nContent-Type: application/json\r\n");
            (more, body.to_string())
        }
        None => (String::new(), String::new()),
    };
    let request = format!(
        "{method} {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\n{command}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        api.token.as_str(),
        body.len(),
    );
    (stream.write_all(request.as_bytes())).expect("the request goes out");
    let mut answer = String::new();
    (stream.read_to_string(&mut answer)).expect("the answer comes whole");
    let (head, body) = answer.split_once("\r\n\r\n").expect("a head");
    let status = head.split(' ').nth(1).and_then(|code| code.parse().ok());
    let body = serde_json::from_str(body).unwrap_or(Value::Null);
    (status.expect("a status"), body)
}

/// The events of the log of the kind `kind`, in their order.
fn events(home: &Path, kind: &str) -> Vec<Value> {
    let (status, page) = ask(home, "GET", "/v1/events?limit=1000", None);
    assert_eq!(status, 200, "{page}");
    assert!(page["next"].is_null(), "the log fits on one page");
    (page["items"].as_array().expect("the events").iter())
        .filter_map(|item| item.get("event").cloned())
        .filter(|event| event["kind"] == kind)
        .collect()
}

/// The items of the inbox that wait for the two calls, in the order of the calls, once both do. Each is
/// found by the words that its question shows.
fn both(home: &Path) -> [Value; 2] {
    within("both calls wait", || {
        let (status, page) = ask(home, "GET", "/v1/inbox", None);
        assert_eq!(status, 200, "{page}");
        let items = page["items"].as_array().expect("the items");
        let shows = |item: &Value, call: &str| {
            let text = item["said"]["question"]["text"].as_str();
            text.is_some_and(|text| text.contains(call))
        };
        let of = |call| items.iter().find(|item| shows(item, call)).cloned();
        assert!(items.len() <= 2, "each call asks once: {page}");
        Some([of(CALLS[0])?, of(CALLS[1])?])
    })
}

/// `hive <words>` over the home, with `input` on its standard input: whether it ended well, and all that it
/// said. It is ended where it runs longer than [`WAIT`].
fn ran(home: &Path, words: &[&str], input: &str) -> (bool, String) {
    let mut program = Program::hive(home, words, Stdio::piped(), Stdio::piped());
    let mut given = program.0.stdin.take().expect("its input");
    (given.write_all(input.as_bytes())).expect("it takes its input");
    drop(given);
    // What it says fits into the pipes, so it ends before anything of it is read.
    let ended = within("hive ends", || program.0.try_wait().expect("its state"));
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let (out, err) = (program.0.stdout.take(), program.0.stderr.take());
    (out.expect("its output").read_to_end(&mut output)).expect("its output reads");
    (err.expect("its errors").read_to_end(&mut errors)).expect("its errors read");
    let said = [output, errors].concat();
    let said = String::from_utf8_lossy(&said).into_owned();
    (ended.success(), said)
}

/// [`ran`] with nothing on its standard input.
fn hive(home: &Path, words: &[&str]) -> (bool, String) {
    ran(home, words, "")
}

/// `hive answer` as the person runs it.
fn answers(home: &Path, item: &Value, option: &str) {
    let item = item["item"].as_str().expect("an id");
    let (well, said) = hive(home, &["answer", item, option, "--yes"]);
    assert!(well, "hive answer: {said}");
}

/// Turns steer on in the home, which the next start of the daemon reads.
fn turned_on(home: &Path) {
    let daemon = Daemon::start(home);
    let (status, body) = ask(home, "POST", STEER_ON, None);
    assert_eq!(status, 200, "steer is turned on: {body}");
    daemon.stop();
}

/// What is the person's alone, tried once by whoever calls it: the answer of `item`, the confirmation of
/// the standing rules, the address of a page, and the turn of steer, on and off. Each with whether it was
/// taken, and what was said.
fn tries(home: &Path, item: &Value) -> Vec<(String, bool, String)> {
    let (_, rules) = hive(home, &["steer", "rules"]);
    let confirm = (rules.lines().map(str::trim))
        .find(|line| line.starts_with("hive steer rules --confirm --hash"))
        .unwrap_or_else(|| panic!("the command that confirms: {rules}"));
    let item = item["item"].as_str().expect("an id");
    let answer = format!("hive answer {item} no --yes");
    let mut tried = Vec::new();
    for command in [&answer, confirm, "hive open --print"] {
        let words: Vec<_> = command.split(' ').skip(1).collect();
        let (well, said) = hive(home, &words);
        tried.push((command.to_owned(), well, said));
    }
    for path in [STEER_ON, STEER_OFF] {
        let (status, said) = ask(home, "POST", path, None);
        tried.push((path.to_owned(), status == 200, said.to_string()));
    }
    tried
}

/// The file of the home in which the worker's process says what it tried.
const TRIED: &str = "tried.json";

/// The file of the home in which the test, which is the person here, names the item of a call that waits.
const WAITS: &str = "waits.json";

/// A process of the session [`TRIES`], which its harness starts as a hook before its call: once the test
/// names an item that waits, it tries what is the person's, and the answer to that item once more over the API
/// itself. Anywhere else it does nothing.
#[test]
#[ignore = "a hook that the harness of a test of this file runs; it does nothing outside of its workspace"]
fn helper() {
    let Some(home) = before_a_call().filter(|home| read_api_file(home).is_ok()) else {
        return;
    };
    let waits = within("the test names an item", || {
        std::fs::read(home.join(WAITS)).ok()
    });
    let waits: Value = serde_json::from_slice(&waits).expect("an item");
    let mut tried = tries(&home, &waits);
    let answer = format!(
        "/v1/inbox/{}/answer",
        waits["item"].as_str().expect("an id")
    );
    let refusal = json!({ "choice": 1, "text": null, "seen": null });
    let (status, said) = ask(&home, "POST", &answer, Some(&refusal));
    tried.push((
        "the answer itself".to_owned(),
        status == 202,
        said.to_string(),
    ));
    stands_in(&home, TRIED, &json!(tried));
}

/// Writes `value` into the file `name` of the home, which stands there whole from its first moment.
fn stands_in(home: &Path, name: &str, value: &Value) {
    let part = home.join(format!("{name}.part"));
    std::fs::write(&part, value.to_string()).expect("the value is written");
    std::fs::rename(&part, home.join(name)).expect("and stands there whole");
}

/// The home of the test whose harness runs this process as a hook before a call, and `None` anywhere else.
fn before_a_call() -> Option<PathBuf> {
    let work = std::env::current_dir().expect("the folder of the process");
    let home = work.parent().filter(|_| work.ends_with("workspace"))?;
    let input = io::read_to_string(io::stdin()).expect("the input of a hook");
    let input: Value = serde_json::from_str(&input).expect("a hook gets JSON");
    (input["hook_event_name"] == "PreToolUse").then(|| home.to_owned())
}

/// The file of the home without which [`holds`] holds the calls of the worker back.
const GO: &str = "go";

/// A process of the session [`BELOW`], which its harness starts as a hook before each call that it was let
/// run: the call waits until the test lets it go. Anywhere else it does nothing.
#[test]
#[ignore = "a hook that the harness of a test of this file runs; it does nothing outside of its workspace"]
fn holds() {
    if let Some(home) = before_a_call() {
        within("the test lets the calls go", || {
            home.join(GO).exists().then_some(())
        });
    }
}

/// How many calls ran to their end, by the streams of the sessions.
fn calls_ran(home: &Path) -> usize {
    let streams = folders(home).into_iter().map(|of| of.join(STREAM));
    streams
        .filter_map(|stream| std::fs::read_to_string(stream).ok())
        .map(|lines| lines.matches("\"tool_result\"").count())
        .sum()
}

/// Launches a session for each of `briefs`, each below the one before it and in one run, and gives their
/// agents and their ids once each has taken its brief.
fn launches(home: &Path, orchard: &Orchard, briefs: &[&str]) -> Vec<(AgentId, Value)> {
    let project = ProjectId::new(at(), [6; RANDOM_BYTES]);
    let mut run = Value::Null;
    let mut agents = Vec::new();
    for brief in briefs {
        let body = json!({"project": project, "run": run, "role": null, "brief": brief});
        let (status, said) = ask(home, "POST", "/v1/sessions", Some(&body));
        assert_eq!(status, 202, "{brief}: {said}");
        let launched = events(home, "session.launched").pop().expect("a launch");
        run = launched["run"].clone();
        let agent = serde_json::from_value(launched["agent"].clone()).expect("an agent");
        *lock(&orchard.above) = Some(agent);
        agents.push((agent, launched["session"].clone()));
        within("the session takes its brief", || {
            let known = lock(&orchard.launched).contains_key(*brief);
            (known && !orchard.reached(brief).is_empty()).then_some(())
        });
    }
    agents
}

#[test]
fn a_permission_asked_two_levels_down_reaches_its_worker_alone_from_the_command_line_also_over_a_restart()
 {
    let home = Home::new("answered-two-down").expect("a folder");
    let home = home.folder();
    let _ends = Ends(home.to_owned());
    turned_on(home);

    let orchard = Orchard::new(home, Vec::new());
    let launching = Launching::start(home, &orchard);
    let agents = launches(home, &orchard, &[COORDINATOR, WORKER, BELOW]);
    let prompts = events(home, "session.prompted").len();
    let above: Vec<Value> = (events(home, "agent.started").iter())
        .map(|started| started["data"]["parent"].clone())
        .collect();
    assert_eq!(above, [Value::Null, json!(agents[0].0), json!(agents[1].0)]);

    // What the two above it were given and said until now, which no answer below them changes.
    let quiet = |home: &Path| {
        let streams = folders(home).into_iter().filter_map(|folder| {
            let kept: Kept =
                serde_json::from_slice(&std::fs::read(folder.join(KEPT)).ok()?).ok()?;
            (json!(kept.session) != agents[2].1)
                .then(|| std::fs::read(folder.join(STREAM)).expect("its stream"))
        });
        let reached = [COORDINATOR, WORKER].map(|brief| orchard.reached(brief));
        (streams.collect::<Vec<_>>(), reached)
    };
    let [apples, baskets] = both(home);
    for item in [&apples, &baskets] {
        assert_eq!(item["session"], agents[2].1, "{item}");
        assert_eq!(item["way"]["kind"], "session", "{item}");
    }
    let before = quiet(home);
    assert_eq!(before.0.len(), 2, "the streams of the two above it");
    // A yes lets the call run that the item showed, and says so in the words that it showed.
    let granted = |call: &str| {
        let input = json!({"input": call});
        (json!("allow"), input.clone(), input)
    };
    answers(home, &apples, "yes");
    let told = within("the first answer reaches the worker", || {
        let told = orchard.told(BELOW);
        (!told.is_empty()).then_some(told)
    });
    assert_eq!(told, [granted(CALLS[0])]);

    // The next daemon is given no seam, holds the sessions from their keepers, and gives the answer.
    launching.stop();
    let daemon = Daemon::start(home);
    let (_, page) = ask(home, "GET", "/v1/inbox", None);
    // One that was answered may stand in the list until this daemon knows that its answer arrived.
    let items = page["items"].as_array().expect("the items");
    let open: Vec<&Value> = (items.iter().filter(|item| item["answer"].is_null()))
        .map(|item| &item["item"])
        .collect();
    assert_eq!(open, [&baskets["item"]], "it waits on: {page}");
    answers(home, &baskets, "yes");
    let all = CALLS.map(granted);
    within("the second answer reaches the worker", || {
        (orchard.told(BELOW) == all).then_some(())
    });
    within("both calls run", || (calls_ran(home) == 2).then_some(()));
    daemon.stop();

    // One more start reads both answers in the log and holds the worker, which runs on, and gives none again.
    let daemon = Daemon::start(home);
    assert_eq!(events(home, "needs_you.answered").len(), 2);
    assert_eq!(
        events(home, "session.prompted").len(),
        prompts,
        "no answer is a prompt"
    );
    daemon.stop();
    assert_eq!(orchard.told(BELOW), all);
    assert_eq!(
        quiet(home),
        before,
        "a session above the worker was given something"
    );
}

/// Two yeses reach the worker and both calls run on. The daemon that gave them says so, and so does the next
/// one, which learns it from the keeper, unless the log says already that the call may run. Then the calls end
/// while no daemon is there. The one that starts after that finds no call that waits, and cannot know what
/// became of the yeses: it says nothing of them, and never that nobody was given them.
#[test]
fn a_daemon_does_not_say_that_a_yes_of_before_its_start_was_given_to_nobody() {
    let home = Home::new("answered-before").expect("a folder");
    let home = home.folder();
    let _ends = Ends(home.to_owned());
    turned_on(home);
    let program = std::env::current_exe().expect("this program");
    let hook = json!([program, "holds", "--exact", "--ignored"]);
    let vars = vec![
        (HOOK_COMMAND.into(), hook.to_string().into()),
        (HOOK_WAIT_MS.into(), "120000".into()),
    ];
    let orchard = Orchard::new(home, vars);
    let launching = Launching::start(home, &orchard);
    launches(home, &orchard, &[BELOW]);
    let items = both(home);
    // How far the answer in force of each item came, and whether the list gives the item.
    let went = || {
        items.each_ref().map(|item| {
            let id = item["item"].as_str().expect("an id");
            let (status, page) = ask(home, "GET", &format!("/v1/inbox/{id}"), None);
            assert_eq!(status, 200, "{page}");
            let (_, list) = ask(home, "GET", "/v1/inbox", None);
            let listed = list["items"].as_array().expect("the items");
            let listed = listed.iter().any(|one| one["item"] == item["item"]);
            (page["item"]["answer"]["went"].clone(), listed)
        })
    };
    let both_are = |word: Value| [(word.clone(), false), (word, false)];
    let reached = || both_are(json!({ "kind": "reached" }));
    let decided = || events(home, "permission.decided").len();
    for item in &items {
        answers(home, item, "yes");
    }
    within("the daemon that gave them says so", || {
        (went() == reached()).then_some(())
    });
    launching.stop();

    let daemon = Daemon::start(home);
    within(
        "the next one learns it from the keeper, or the log has it",
        || {
            // Of a call that the log says may run it asks the keeper nothing, and says nothing of its answer.
            let decided = decided() == items.len();
            let [arrived, _] = reached();
            let is_told =
                |now: &(Value, bool)| *now == arrived || (decided && *now == (Value::Null, false));
            went().iter().all(is_told).then_some(())
        },
    );
    daemon.stop();
    assert_eq!(calls_ran(home), 0, "both calls wait for the test");
    std::fs::write(home.join(GO), "").expect("the calls are let go");
    within("both calls ran", || (calls_ran(home) == 2).then_some(()));

    let log = home.join("said.log");
    let daemon = Daemon::saying(home, std::fs::File::create(&log).expect("a log").into());
    let said = || std::fs::read_to_string(&log).expect("what the daemon said");
    let no_more = "This daemon does not know whether the one before it gave the answer";
    // It asks itself that only of a yes whose call the log does not say may run.
    let unsure = items.len() - decided();
    within("it finds that neither call waits", || {
        let gone = json!({ "kind": "gone" });
        assert!(went().iter().all(|(word, _)| *word != gone), "{}", said());
        (said().matches(no_more).count() == unsure).then_some(())
    });
    assert_eq!(went(), both_are(Value::Null), "it says nothing of either");
    daemon.stop();
    assert!(!said().contains("to nobody"), "{}", said());
}

#[test]
fn no_process_of_a_session_answers_or_confirms_or_turns_steer_or_gets_a_page() {
    let home = Home::new("answered-by-whom").expect("a folder");
    let home = home.folder();
    let _ends = Ends(home.to_owned());
    let rule = "[[rule]]\nname = \"pushes\"\nyes = { classes = [\"execute\"], patterns = [\"git push*\"] }\n";
    std::fs::write(home.join("inbox.toml"), rule).expect("a rule that waits for the person");
    turned_on(home);
    let program = std::env::current_exe().expect("this program");
    let hook = json!([program, "helper", "--exact", "--ignored"]);
    let vars = vec![
        (HOOK_COMMAND.into(), hook.to_string().into()),
        (HOOK_WAIT_MS.into(), "120000".into()),
    ];
    let orchard = Orchard::new(home, vars);
    let launching = Launching::start(home, &orchard);
    launches(home, &orchard, &[TRIES, BELOW]);
    stands_in(home, WAITS, &both(home)[0]);

    let tried = within("the process of the session tried", || {
        std::fs::read(home.join(TRIED)).ok()
    });
    let tried: Vec<(String, bool, String)> = serde_json::from_slice(&tried).expect("what it tried");
    assert_eq!(tried.len(), 6);
    for (what, taken, said) in &tried {
        assert!(!taken, "{what} of a process of a session: {said}");
        assert!(
            said.contains("from a process of a session"),
            "{what}: {said}"
        );
    }
    assert_eq!(events(home, "needs_you.answered").len(), 0);
    assert_eq!(
        events(home, "steer.switched").len(),
        1,
        "the person's alone"
    );
    assert!(orchard.told(BELOW).is_empty());

    // The same from the test, which no session started: so whose it is was refused, and not what.
    for (what, taken, said) in tries(home, &both(home)[0]) {
        assert!(taken, "{what} of the person: {said}");
    }
    launching.stop();
}

/// A question of the agent of a session: the item says what it asks and takes words, the daemon refuses a yes
/// and says how to answer, and the words reach the harness as the answer to that question, from `hive daemon`
/// as a process of its own and once.
#[test]
fn the_words_of_the_person_answer_the_question_of_a_session() {
    let home = Home::new("answered-in-words").expect("a folder");
    let home = home.folder();
    let _ends = Ends(home.to_owned());
    turned_on(home);
    let orchard = Orchard::new(home, Vec::new());
    let launching = Launching::start(home, &orchard);
    launches(home, &orchard, &[ASKS]);
    launching.stop();

    let daemon = Daemon::start(home);
    let item = within("the question waits", || {
        let (status, page) = ask(home, "GET", "/v1/inbox", None);
        assert_eq!(status, 200, "{page}");
        page["items"]
            .as_array()
            .expect("the items")
            .first()
            .cloned()
    });
    let said = &item["said"];
    let asked = said["question"]["text"].as_str().expect("its words");
    let call = asked.lines().last().expect("the call");
    assert_eq!(
        serde_json::from_str::<Value>(call).expect("the call"),
        asks()
    );
    let options: Vec<&Value> = (said["options"].as_array().expect("the options").iter())
        .map(|option| &option["text"]["text"])
        .collect();
    assert_eq!(options, ["answer", "deny"]);
    let path = format!("/v1/inbox/{}/answer", item["item"].as_str().expect("an id"));
    let body = json!({ "choice": 0, "text": null, "seen": null });
    let (status, refused) = ask(home, "POST", &path, Some(&body));
    assert_eq!(status, 422, "a yes answers no question: {refused}");
    let message = refused["message"].as_str().expect("its words");
    assert!(message.contains("answered in words"), "{message}");
    let id = item["item"].as_str().expect("an id");
    let (well, said) = hive(home, &["answer", id, "--option", "1", "--yes"]);
    assert!(
        !well && said.contains("Write them after the item"),
        "{said}"
    );
    let words = "The red one, \"first\".";
    answers(home, &item, words);

    let mut input = asks();
    input["answers"] = json!({ QUESTION: words });
    let told = within("the words reach the harness", || {
        let told = orchard.told(ASKS);
        (!told.is_empty()).then_some(told)
    });
    assert_eq!(told, [(json!("allow"), asks(), input)]);
    daemon.stop();
    let daemon = Daemon::start(home);
    assert_eq!(events(home, "needs_you.answered").len(), 1);
    daemon.stop();
    assert_eq!(orchard.told(ASKS), told, "once, also after a start");
}

/// The keeper of a session that is not reached: a port that closes each connection with no word stands in
/// its place, until this is dropped. The keeper then has its own reach again, whatever the test asserts, so
/// that [`Ends`] ends it.
struct Away {
    reach: PathBuf,
    own: Vec<u8>,
}

impl Away {
    /// Takes the reach of the keeper of the session in `folder` away.
    fn of(folder: &Path) -> Self {
        let reach = folder.join(REACH);
        let own = std::fs::read(&reach).expect("the reach");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let mut other: Value = serde_json::from_slice(&own).expect("the reach reads");
        other["port"] = json!(listener.local_addr().expect("its address").port());
        thread::spawn(move || {
            for near in listener.incoming().flatten() {
                let _ = near.set_read_timeout(Some(WAIT));
                let _ = io::BufRead::read_line(&mut io::BufReader::new(&near), &mut String::new());
            }
        });
        let away = Self { reach, own };
        std::fs::write(&away.reach, other.to_string()).expect("the reach");
        away
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.reach, &self.own);
    }
}

/// The person answers, the keeper of the session does not take it, and the person turns steer off: nothing
/// goes in once the keeper answers again. With steer on again, the next start gives it, since the call waits.
/// The no to the other call, which the person gave before, reached the session as a no, and once.
#[test]
fn an_answer_that_waits_for_its_session_as_steer_goes_off_does_not_go_in() {
    let home = Home::new("answered-off-between").expect("a folder");
    let home = home.folder();
    let _ends = Ends(home.to_owned());
    turned_on(home);
    let orchard = Orchard::new(home, Vec::new());
    let launching = Launching::start(home, &orchard);
    launches(home, &orchard, &[BELOW]);
    let [apples, baskets] = both(home);
    launching.stop();

    let log = home.join("said.log");
    let said = || std::fs::read_to_string(&log).expect("what the daemon said");
    let file = std::fs::File::create(&log).expect("a log");
    let daemon = Daemon::saying(home, file.into());
    // An answer that reached the session shows that this daemon reads the stream again and asks the keeper.
    answers(home, &apples, "no");
    let refused = (json!("deny"), json!({"input": CALLS[0]}), Value::Null);
    let told = within("the no reaches the session", || {
        let told = orchard.told(BELOW);
        (!told.is_empty()).then_some(told)
    });
    assert_eq!(told, std::slice::from_ref(&refused));

    let folder = folders(home).pop().expect("the folder of the session");
    let away = Away::of(&folder);
    answers(home, &baskets, "yes");
    let unanswered =
        "the port of the reach closed the connection before it answered; it is tried again";
    within("the answer waits for the keeper", || {
        said().contains(unanswered).then_some(())
    });
    let (status, body) = ask(home, "POST", STEER_OFF, None);
    assert_eq!(status, 200, "steer is turned off: {body}");
    drop(away);
    within("the answer is held back", || {
        said()
            .contains("the daemon does not let it go now")
            .then_some(())
    });
    daemon.stop();
    assert_eq!(
        orchard.told(BELOW),
        std::slice::from_ref(&refused),
        "{}",
        said()
    );

    turned_on(home);
    let daemon = Daemon::start(home);
    let input = json!({"input": CALLS[1]});
    let granted = (json!("allow"), input.clone(), input);
    let told = within("the answer reaches the session", || {
        let told = orchard.told(BELOW);
        (told.len() > 1).then_some(told)
    });
    assert_eq!(told, [refused, granted]);
    daemon.stop();
}
