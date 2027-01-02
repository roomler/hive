//! A session that Hive launches, from the command of the person to its end, with every part as it is: the
//! binary of this build for the daemon, for each command and for the keepers, a home of the test, and the
//! fake harness of the test kit as the program `claude` that the daemon finds on its path.
//!
//! No part stands in for another here, so what these tests hold is that the parts meet: a launch by
//! `hive steer launch` runs in the folder that the person names, on the default profile, and its brief
//! reaches it; it asks for a permission, and the answer of the person goes in; a prompt goes in; a stop
//! ends it and leaves no process of its tree. The daemon is killed while three of them run, and none loses
//! a turn (the second line of the person in the block B32). A launch that is sent again after a kill starts
//! no second session. A budget that is used up refuses the worker of a session that runs, and a session stops
//! at what its budget left it. While the router only watches, nothing is launched under a budget that it would
//! not hold. With the setting steer off nothing is launched. Where the word of the person that capped the project is
//! lost with its row of the log, no worker starts without their yes, one yes is enough for the session, and nothing is
//! launched. A row that only told of the work of an agent holds nothing up. Where the person lists two subscriptions
//! of one provider and the first is used up, no session starts on the second one before their yes. A session on an
//! account that pays by an API key gets that key out of a vault of the test, and it is found in nothing that Hive keeps
//! or says.
//!
//! The person also talks with such a session: prompts and replies, a permission allowed and refused, a question
//! answered in words, an interrupt and the stop. They do it with the command line, with the credential of a page
//! of the web UI over the API, and with the keys of `hive tui` in a pseudo-terminal ([`Terminal`]), whose form
//! launches one as well. No browser runs here.
//!
//! Claude Code says the start and the end of each turn, and each call of a tool, through the hooks of the
//! profile. The fake harness that plays a script fires no hook there, so the test runs the hook that
//! `hive setup claude` wrote in its place, with the input that Claude Code gives it ([`Whole::fires`],
//! [`Whole::calls`]), and writes the lines of the transcript ([`Whole::writes`]). The rest the fake harness says
//! itself. What becomes of a call Claude Code reads of the hook of the launch alone, so a test that asks for that runs
//! that one ([`Whole::judged`]).
//!
//! The daemon runs with a folder of the test as the home folder of its user, and with a path that holds
//! the fake harness first. No variable of a harness and none of Hive's goes along from the environment of
//! the test, so nothing here reaches a real one. What a launch brings is looked for in the folders above its
//! workspace too, so the folder of the workspaces is closed above ([`closed::above`]).

#[path = "../src/daemon/launched/closed.rs"]
mod closed;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use hive::cli::client::{Client, Commanded};
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::{HOME_VAR, read_api_file};
#[cfg(unix)]
use hive::daemon::launched::keeper::Reach;
use hive::daemon::launched::keeper::{ERRORS, REACH, Record, STREAM, TREE};
use hive::daemon::launched::part::{KEPT, LAUNCHING, SESSIONS};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::paths::STEER_ON;
use hive::daemon::sources::{SystemClock, SystemEntropy};
use hive_api::contract::routes::{Answer, Method, ROUTES};
use hive_claude::launch::rules;
use hive_claude::launch::spawn::Spawn as _;
use hive_claude::setup::LAUNCHED_VERSION;
use hive_core::clock::{Clock as _, draw};
use hive_core::place::Folder as PlaceFolder;
use hive_store::ingest::places::{Disk, Resolve as _};
use hive_testkit::canary::forms_of;
use hive_testkit::fake::args::{DIALECT, HOME, HOOK_COMMAND, command_text, program, put_beside};
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::install::{Folder, Installed};
use hive_testkit::fake::orphan::{self, Orphans};
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed, ToolEnd, Usage};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};

/// The most that a test waits for one thing: far past what it takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// When the scripts of the sessions start, in milliseconds of Unix time.
const STARTS_MS: i64 = 1_790_000_000_000;

/// The project of the tests.
const SHOP: &str = "019af463-8f9b-7001-8203-040506070809";

/// The points at which Claude Code says that a turn starts, that it ends and that the person cut it.
const SUBMITTED: &str = "UserPromptSubmit";
const STOPPED: &str = "Stop";
const INTERRUPTED: &str = "Interrupt";

/// The point at which Claude Code says that it is about to run a tool, before it asks for the permission.
const CALLED: &str = "PreToolUse";

/// How each refusal begins of a call about which no rule was asked in time.
const UNASKED: &str = "Hive could not ask ";

/// The point at which Claude Code says that a tool ran.
const RAN: &str = "PostToolUse";

/// The starts of the names of the variables that no process of these tests gets from the environment of the
/// test: those of a harness and those of Hive.
const NOT_INHERITED: [&str; 3] = ["ANTHROPIC", "CLAUDE", "HIVE"];

/// The first hook at `point` in the settings `settings`: its program and its words.
fn command_of(settings: &Value, point: &str) -> Vec<String> {
    let hook = &settings["hooks"][point][0]["hooks"][0];
    let words = hook["args"].as_array().into_iter().flatten();
    let hook: Vec<String> = [&hook["command"]]
        .into_iter()
        .chain(words)
        .filter_map(|word| word.as_str().map(str::to_owned))
        .collect();
    assert!(hook.len() > 1, "a hook at {point}: {settings}");
    hook
}

/// What Claude Code reads of the hook of a launch before a call.
#[derive(Debug)]
enum Before {
    /// Nothing that holds the call back, so it runs: what was read.
    GoesOn(String),
    /// A refusal since no rule was asked in time, by the hook itself or by the daemon. This call is over, and the agent
    /// may make another like it.
    Unasked,
    /// A rule refuses the call or has the person asked: what it says for this point.
    HeldBack(Value),
}

impl Before {
    /// What Claude Code reads of `said`, which the hook printed.
    fn of(said: &str) -> Self {
        let read = serde_json::from_str::<Value>(said).unwrap_or_default();
        let read = &read["hookSpecificOutput"];
        match read["permissionDecision"].as_str() {
            Some("deny") if reason_of(read).starts_with(UNASKED) => Self::Unasked,
            Some("deny" | "ask") => Self::HeldBack(read.clone()),
            _ => Self::GoesOn(said.to_owned()),
        }
    }
}

/// The reason with which what is `said` before a call holds it back.
fn reason_of(said: &Value) -> &str {
    said["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default()
}

/// An installation of a person with one project, whose daemon launches.
struct Whole {
    /// The daemon while it runs.
    daemon: Option<Child>,
    /// The orphans of the sessions, ended with the test.
    orphans: Orphans,
    kit: Installed,
    /// The version of the harness.
    version: String,
    /// The connection over which the test reads from the daemon again and again ([`Whole::exchanges`]).
    kept: RefCell<Option<BufReader<TcpStream>>>,
    /// The folder of the test, which goes last.
    root: Home,
}

impl Whole {
    /// The installation with the hooks set up, its daemon running and the setting steer off.
    fn new(word: &str) -> Self {
        let root = Home::new(word).expect("a folder of the test");
        for made in ["home", "user/.claude", "work/shop", "bin"] {
            std::fs::create_dir_all(below(root.folder(), made)).expect("a folder of the test");
        }
        closed::above(&below(root.folder(), "work"));
        let claude =
            below(root.folder(), "bin").join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        let built = program().unwrap_or_else(|why| panic!("{why:?}"));
        if std::fs::hard_link(&built, &claude).is_err() {
            std::fs::copy(&built, &claude).expect("the fake harness");
        }
        let kit = Folder::with_dialect(below(root.folder(), "kit"), claude.clone(), HARNESS)
            .expect("the installed harness")
            .installed();
        let (first, _) = hive::doctor::checks::harness::tested_versions()
            .into_iter()
            .next()
            .expect("a tested version");
        kit.install(Some(&first)).expect("its version");
        plays(&claude, &kit, &[]);
        let mut whole = Self {
            daemon: None,
            orphans: Orphans::of(kit.folder()),
            kit,
            version: first,
            kept: RefCell::default(),
            root,
        };
        whole.project("");
        whole.starts();
        whole.done(&["setup", "claude"]);
        plays(&claude, &whole.kit, &whole.hook());
        whole
    }

    /// The command that the setup gave the profile as its hook. The fake harness plays a script, and takes
    /// the hooks of a profile as a variable: of the settings files it reads that of the launch alone.
    fn hook(&self) -> Vec<String> {
        let settings = below(self.root.folder(), "user/.claude/settings.json");
        let settings = std::fs::read(settings).expect("the settings of the profile");
        let settings: Value = serde_json::from_slice(&settings).expect("settings");
        command_of(&settings, STOPPED)
    }

    /// Has each hook of the harness note the profile that its process got before it asks Hive: what the harness runs
    /// on, whatever Hive wrote down.
    fn notes_profiles(&self) {
        let noting = below(
            self.root.folder(),
            if cfg!(windows) {
                "bin/noting.cmd"
            } else {
                "bin/noting"
            },
        );
        let (words, first) = if cfg!(windows) {
            (
                "@>>\"%~f0.ran\" echo [%CLAUDE_CONFIG_DIR%]\r\n@%*\r\n",
                None,
            )
        } else {
            let words = "printf '[%s]\\n' \"$CLAUDE_CONFIG_DIR\" >> \"$0.ran\"\nexec \"$@\"\n";
            (words, Some("/bin/sh".to_owned()))
        };
        std::fs::write(&noting, words).expect("the command that notes the profile");
        let noting = noting.to_str().expect("a path").to_owned();
        let hook: Vec<String> = (first.into_iter().chain([noting]).chain(self.hook())).collect();
        let claude = format!("bin/claude{}", std::env::consts::EXE_SUFFIX);
        plays(&below(self.root.folder(), &claude), &self.kit, &hook);
    }

    /// The profiles that the processes of the harness got so far, in the order of their hooks.
    fn profiles(&self) -> Vec<String> {
        let noting = if cfg!(windows) {
            "bin/noting.cmd.ran"
        } else {
            "bin/noting.ran"
        };
        let noted = std::fs::read_to_string(below(self.root.folder(), noting)).unwrap_or_default();
        noted
            .lines()
            .map(|line| line.trim_end().to_owned())
            .collect()
    }

    /// Launches a session as [`Self::launch`] does, which has to run in the profile `folder` of the user.
    fn launch_in(&self, folder: &str, brief: &str, steps: Vec<Step>) -> String {
        let before = self.profiles().len();
        let session = self.launch(brief, steps);
        self.within("a hook notes the profile", || {
            self.profiles().len() > before
        });
        for profile in &self.profiles()[before..] {
            // The harness takes the default profile where the variable names none.
            let default = folder == ".claude" && profile == "[]";
            assert!(
                default || profile.ends_with(&format!("{folder}]")),
                "{folder}: {profile}"
            );
        }
        session
    }

    /// Writes the accounts file, and waits until the daemon knows the account `named`.
    fn lists(&self, text: &str, named: &str) {
        std::fs::write(self.home().join("accounts.toml"), text).expect("the accounts file");
        self.within("the daemon reads the accounts file", || {
            let page = self.asked("/v1/accounts").unwrap_or_default();
            page.to_string().contains(named)
        });
    }

    /// The same with the setting steer turned on by the person.
    fn steered(word: &str) -> Self {
        let mut whole = Self::new(word);
        let client = Client::find(&whole.home()).expect("the daemon of the test");
        let turned = client.ask("POST", STEER_ON, b"", WAIT).expect("an answer");
        let said = String::from_utf8_lossy(&turned.body).into_owned();
        assert_eq!(turned.status, 200, "{said}");
        // On holds from the next start of the daemon.
        whole.stops();
        whole.starts();
        whole
    }

    /// A Hive made as the sheet of the practice makes it: a home and a profile of its own, the hooks of
    /// `hive setup claude` in that profile ([`Whole::new`]), steer on by the person and a new start of the daemon,
    /// and the folder of the transcripts on the list that Hive follows. `hive setup claude` does not put it there,
    /// and without it no conversation is read.
    fn chats(word: &str) -> Self {
        let whole = Self::steered(word);
        let projects = below(whole.root.folder(), "user/.claude/projects");
        std::fs::create_dir_all(&projects).expect("the folder of the transcripts");
        let projects = projects.to_str().expect("a path");
        whole.done(&["import", "transcripts", projects, "--no-wait"]);
        whole
    }

    fn home(&self) -> PathBuf {
        below(self.root.folder(), "home")
    }

    /// The folder of the project, in which the sessions run.
    fn shop(&self) -> PathBuf {
        below(self.root.folder(), "work/shop")
    }

    /// How the file of the project names that folder: with `/` on Windows too, as the pages of Hive do.
    fn named(&self) -> String {
        self.shop().display().to_string().replace('\\', "/")
    }

    /// How Claude Code names that folder: as the system resolves it, through each link and each short name.
    fn resolved(&self) -> String {
        let shop = PlaceFolder::new(self.shop().display().to_string()).expect("a folder");
        let resolved = Disk.resolve(&shop).resolved.expect("the folder stands");
        resolved.as_str().to_owned()
    }

    /// Writes the file of the project, with `more` after what each test has.
    fn project(&self, more: &str) {
        let folder = below(&self.home(), "projects/shop");
        std::fs::create_dir_all(&folder).expect("the folder of the project's file");
        let text = format!(
            "id = \"{SHOP}\"\n\n[[workspace]]\npath = '{}'\n{more}",
            self.named()
        );
        std::fs::write(folder.join("project.toml"), text).expect("the project's file");
    }

    /// Has the home keep the project with its folder in full. The vault goes by that alone, and a folder of the test may
    /// lie behind a link.
    fn keeps_in_full(&self) {
        let shop = self.resolved().replace('\\', "/");
        let text = format!("id = \"{SHOP}\"\n\n[[workspace]]\npath = '{shop}'\n");
        let file = below(&self.home(), "projects/shop/project.toml");
        std::fs::write(file, text).expect("the project's file");
    }

    /// Stores `value` in the vault of the home under `handle`, as the person does it without a terminal. The vault
    /// keeps its key in a file: no test reaches the store of the system.
    fn stores(&self, handle: &str, value: &str) {
        let file = self.home().join("vault.toml");
        std::fs::write(file, "system = \"none\"\n").expect("the settings of the vault");
        let words = [
            "secrets",
            "add",
            handle,
            "--delivery",
            "environment",
            "--project",
            SHOP,
        ];
        let mut adds = self.command(&words);
        adds.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut adds = adds.spawn().expect("the command runs");
        let mut stdin = adds.stdin.take().expect("its input");
        stdin.write_all(value.as_bytes()).expect("the key is read");
        drop(stdin);
        let added = adds.wait_with_output().expect("the command ends");
        let said = String::from_utf8_lossy(&added.stderr);
        assert!(added.status.success(), "{said}\n{}", self.said());
    }

    /// Sets the router to `level`, under a budget of the project of `dollars` a day. The daemon does not run.
    fn routes(&self, level: &str, dollars: u32) {
        self.project(&format!("\n[limits]\nbudget_per_day_usd = {dollars}\n"));
        let rules = self.home().join("rules.toml");
        std::fs::write(rules, format!("[router]\nlevel = \"{level}\"\n"))
            .expect("the file of the rules");
    }

    /// The words of the refusal of a launch by the command of the person, which starts no session.
    fn refused(&self, brief: &str) -> String {
        let before = self.started();
        let shop = self.shop().display().to_string();
        let ran = self.hive(&["steer", "launch", &shop, "--brief", brief, "--yes"]);
        let words = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_ne!(ran.status.code(), Some(0), "{words}\n{}", self.said());
        assert_eq!(self.started(), before, "no session starts: {words}");
        words
    }

    /// The binary of this build with these words, for the user of the test.
    fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        for (name, _) in std::env::vars_os() {
            let said = name.to_string_lossy().to_uppercase();
            if NOT_INHERITED.iter().any(|start| said.starts_with(start)) {
                command.env_remove(&name);
            }
        }
        let user = below(self.root.folder(), "user");
        command
            .args(words)
            .env(HOME_VAR, self.home())
            .env("HOME", &user)
            .env("USERPROFILE", &user)
            .env("LOCALAPPDATA", user.join("local"))
            .env("APPDATA", user.join("roaming"))
            .env("PATH", self.path())
            .current_dir(self.root.folder())
            .stdin(Stdio::null());
        command
    }

    /// The path of every process: the fake harness, and then the programs of the system alone.
    fn path(&self) -> OsString {
        let system = if cfg!(windows) {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            vec![PathBuf::from(root).join("System32")]
        } else {
            vec!["/usr/bin".into(), "/bin".into()]
        };
        std::env::join_paths([below(self.root.folder(), "bin")].into_iter().chain(system))
            .expect("a path")
    }

    /// Runs a command to its end.
    fn hive(&self, words: &[&str]) -> Output {
        self.command(words).output().expect("the command runs")
    }

    /// Runs a command that ends with 0, and gives what it printed.
    fn done(&self, words: &[&str]) -> String {
        let ran = self.hive(words);
        let output = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert_eq!(
            ran.status.code(),
            Some(0),
            "hive {words:?}: {output}\n{}\n{}",
            String::from_utf8_lossy(&ran.stderr),
            self.said()
        );
        output
    }

    /// Starts the daemon, and waits until it answers.
    fn starts(&mut self) {
        let errors = std::fs::File::options()
            .create(true)
            .append(true)
            .open(self.errors())
            .expect("a file for what the daemon says");
        let daemon = self
            .command(&["daemon", "--until-stdin-ends"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(errors)
            .spawn()
            .expect("the daemon starts");
        self.daemon = Some(daemon);
        self.within("the daemon answers", || {
            self.asked("/v1/installation").is_some()
        });
    }

    /// Stops the daemon as the person stops it. The sessions run on.
    fn stops(&mut self) {
        self.kept.take();
        self.done(&["daemon", "stop"]);
        let mut daemon = self.daemon.take().expect("a daemon runs");
        let ended = daemon.wait().expect("the daemon ends");
        assert!(ended.success(), "{ended}: {}", self.said());
    }

    /// Kills the daemon, with no word to it.
    fn kills(&mut self) {
        let mut daemon = self.daemon.take().expect("a daemon runs");
        daemon.kill().expect("the daemon is killed");
        daemon.wait().expect("the daemon ended");
    }

    fn errors(&self) -> PathBuf {
        self.root.folder().join("daemon.err")
    }

    /// What the daemons of the test said, for the message of a failure.
    fn said(&self) -> String {
        std::fs::read_to_string(self.errors()).unwrap_or_default()
    }

    /// How each launched session stands, for the message of a failure: its state, the kinds of its events and
    /// the last lines of its stream and of its errors.
    fn stands(&self) -> String {
        let page = self.asked("/v1/sessions?limit=100").unwrap_or_default();
        let mut said = String::new();
        for view in page["items"].as_array().into_iter().flatten() {
            let id = view["session"]["id"].as_str();
            let events =
                id.and_then(|id| self.asked(&format!("/v1/events?session={id}&limit=1000")));
            let events = events.unwrap_or_default();
            let kinds: Vec<String> = (events["items"].as_array().into_iter().flatten())
                .map(|item| item["event"]["kind"].to_string())
                .collect();
            said += &format!("{view}\n  {}\n", kinds.join(" "));
        }
        let folders = std::fs::read_dir(self.home().join(SESSIONS));
        for folder in folders.into_iter().flatten().flatten() {
            for name in [STREAM, ERRORS] {
                let text = std::fs::read_to_string(folder.path().join(name)).unwrap_or_default();
                let lines: Vec<&str> = text.lines().collect();
                for line in &lines[lines.len().saturating_sub(12)..] {
                    said += &format!("{name}: {}\n", line.chars().take(400).collect::<String>());
                }
            }
        }
        said
    }

    /// Waits until `until` holds.
    fn within(&self, what: &str, mut until: impl FnMut() -> bool) {
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        while !until() {
            assert!(
                !deadline.passed(),
                "{what} within {WAIT:?}; the daemon said:\n{}\n{}",
                self.said(),
                self.stands()
            );
            let _ = pause.recv_timeout(Duration::from_millis(50));
        }
    }

    /// The answer of the daemon to a read, where it answers 200.
    fn asked(&self, target: &str) -> Option<Value> {
        let api = read_api_file(&self.home()).ok()?;
        let answered = self.exchanges(api.token.as_str(), ("GET", target), None, "");
        let (status, body) = answered.ok()?;
        (status == 200).then_some(body)
    }

    /// The events of `session` in the order of the log.
    fn events(&self, session: &str) -> Vec<Value> {
        let page = self.asked(&format!("/v1/events?session={session}&limit=1000"));
        let page = page.unwrap_or_else(|| panic!("the events of a session: {}", self.said()));
        assert!(page["next"].is_null(), "one page holds them all");
        let items = page["items"].as_array().cloned().unwrap_or_default();
        items
            .into_iter()
            .map(|mut item| item["event"].take())
            .collect()
    }

    /// How many events of the kind `kind` the log holds of `session`.
    fn count(&self, session: &str, kind: &str) -> usize {
        let events = self.events(session);
        events.iter().filter(|event| event["kind"] == kind).count()
    }

    /// Has the next session that starts play `steps` once it took its brief.
    fn scripts(&self, steps: Vec<Step>) {
        let mut all = vec![Step::Await(Awaited::FollowUp)];
        all.extend(steps);
        self.plays(all);
    }

    /// Has the next session that starts play `steps` as soon as it started.
    fn plays(&self, steps: Vec<Step>) {
        let mut all = vec![Step::Start { resumed_from: None }];
        all.extend(steps);
        self.kit
            .put_for_any(&Script {
                script: SCRIPT,
                harness: HARNESS.into(),
                version: self.kit.version(),
                session: "any".into(),
                parent: None,
                model: "claude-orchard-1".into(),
                workspace: self.resolved(),
                start_ms: STARTS_MS,
                steps: (all.into_iter().zip(0..))
                    .map(|(step, turn_of)| Timed {
                        at_ms: turn_of * 1000,
                        turn_of,
                        step,
                    })
                    .collect(),
            })
            .expect("the script of the next session");
    }

    /// Launches a session with this brief, which plays `steps` after it, by the command of the person, and
    /// gives its id once it runs.
    fn launch(&self, brief: &str, steps: Vec<Step>) -> String {
        self.scripts(steps);
        let ran = self.kit.reached().len();
        let shop = self.shop().display().to_string();
        let raw = self.done(&[
            "steer", "launch", &shop, "--brief", brief, "--yes", "--json",
        ]);
        let raw: Value = serde_json::from_str(&raw).expect("the answer of the daemon");
        let event = raw["event"].as_str().expect("the event of the launch");
        let event = self.asked(&format!("/v1/events/{event}"));
        let event = event.expect("the event is in the log");
        let session = event["item"]["event"]["session"].as_str();
        let session = session.expect("the session of the launch").to_owned();
        // Its script is read before it takes its brief, so the next launch may bring another.
        self.within("the session starts", || self.kit.reached().len() > ran);
        self.takes(&session, brief, 1);
        session
    }

    /// Sends the command `body` to `target` under this id, as a client that sends one again: the status and
    /// the body of the answer.
    fn sends(&self, id: &str, target: &str, body: &str) -> (u16, Value) {
        self.sends_by(&self.token(), ("POST", target), Some(id), body)
    }

    /// How many sessions the daemons of the test started.
    fn started(&self) -> usize {
        let reached = self.kit.reached();
        (reached.iter().filter(|line| line.contains("--session-id"))).count()
    }

    /// The folder of `session` in the home.
    fn folder(&self, session: &str) -> Option<PathBuf> {
        let folders = std::fs::read_dir(self.home().join(SESSIONS)).ok()?;
        (folders.flatten().map(|entry| entry.path())).find(|folder| {
            std::fs::read_to_string(folder.join(KEPT)).is_ok_and(|kept| kept.contains(session))
        })
    }

    /// Whether the stream of `session` holds a line of the person with this text.
    fn read(&self, session: &str, text: &str) -> bool {
        let lines = self.stream(session);
        lines.iter().any(|line| is_prompt(line, text))
    }

    /// The lines of the stream of `session`.
    fn stream(&self, session: &str) -> Vec<Value> {
        let Some(folder) = self.folder(session) else {
            return Vec::new();
        };
        let text = std::fs::read_to_string(folder.join(STREAM)).unwrap_or_default();
        (text
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok()))
        .collect()
    }

    /// Runs the hook of the profile at `point` of the turn `turn` of `session`, as Claude Code runs it: the
    /// harness goes on whether a daemon runs or not.
    fn fires(&self, session: &str, point: &str, turn: usize, prompt: &str) {
        let more = match point {
            SUBMITTED => json!({ "prompt": prompt }),
            // As a session of 2.1.354 sent it.
            INTERRUPTED => json!({ "source": "user", "reason": "stop" }),
            _ => json!({ "stop_hook_active": false }),
        };
        self.hooks(session, point, turn, more);
    }

    /// The call `id` of the turn `turn` of `session` asks for its permission. Claude Code runs the hook of a call
    /// before it asks, by which the daemon knows the call, so the hook runs here as well: where it does not come,
    /// the daemon tells the person of the request only after half a minute.
    fn calls(&self, session: &str, turn: usize, id: &str) {
        self.calls_by(session, turn, id, &json!({}));
    }

    /// [`Whole::calls`], where `by` is what the hook says of the agent that makes the call.
    fn calls_by(&self, session: &str, turn: usize, id: &str, by: &Value) {
        let mut asked = Value::Null;
        self.within(&format!("the call {id} asks for its permission"), || {
            let lines = self.stream(session);
            let mut requests = lines.into_iter().map(|mut line| line["request"].take());
            let of_it = requests.find(|request| request["tool_use_id"] == id);
            asked = of_it.unwrap_or_default();
            !asked.is_null()
        });
        let mut more = json!({
            "tool_name": asked["tool_name"],
            "tool_input": asked["input"],
            "tool_use_id": id,
        });
        let keys = more.as_object_mut().expect("the input of a hook");
        keys.extend(by.as_object().cloned().into_iter().flatten());
        self.hooks(session, CALLED, turn, more);
    }

    /// Runs the hook of the profile at `point` of the turn `turn` of `session`, with `more` beside the keys that
    /// every hook has. Claude Code does not wait for it at a call and reads nothing of it there, so what it answers
    /// says nothing of what becomes of a call: that says the hook of the launch ([`Whole::judged`]).
    fn hooks(&self, session: &str, point: &str, turn: usize, more: Value) {
        self.runs(&self.hook(), None, &self.input(session, point, turn, more));
    }

    /// The hook that the launch of `session` gave it before a call, which Claude Code waits for: the command of the
    /// settings file that the launch wrote.
    fn hook_of_the_launch(&self, session: &str) -> Vec<String> {
        let folder = self.folder(session).expect("the folder of the session");
        let settings = std::fs::read(rules::file(&folder)).expect("the settings of the launch");
        let settings: Value = serde_json::from_slice(&settings).expect("settings");
        command_of(&settings, CALLED)
    }

    /// What Claude Code reads of the hook of the launch before the call `call` of the turn `turn` of `session`.
    fn read_before(&self, session: &str, turn: usize, call: &Value) -> Before {
        let input = self.input(session, CALLED, turn, call.clone());
        let hook = self.hook_of_the_launch(session);
        Before::of(&self.runs(&hook, Some(&self.version), &input))
    }

    /// What a rule says before a call like `call` of the turn `turn` of `session`, which it does not let go on. A
    /// machine that is busy may bring no answer of the daemon in time, and the hook then refuses the call by itself.
    /// That is no hole, and the agent may make the call anew, so it is made here until the daemon answers, each time
    /// with an id of its own ([`anew`]). A call that goes on fails the test at once, with `when`.
    fn judged(&self, session: &str, turn: usize, call: &Value, when: &str) -> Value {
        let mut judged = None;
        self.within(&format!("{when}, a rule answers"), || {
            match self.read_before(session, turn, &anew(call)) {
                Before::GoesOn(said) => {
                    panic!("{when}, the call is let through: {said:?}; {}", self.said())
                }
                Before::Unasked => {}
                Before::HeldBack(said) => judged = Some(said),
            }
            judged.is_some()
        });
        judged.expect("a rule answered")
    }

    /// The input of the hook at `point` of the turn `turn` of `session`, with `more` beside the keys that every
    /// hook has.
    fn input(&self, session: &str, point: &str, turn: usize, more: Value) -> Value {
        let folder = self.folder(session).expect("the folder of the session");
        let harness_id = folder.file_name().and_then(|name| name.to_str());
        let harness_id = harness_id.expect("the id that the harness gives the session");
        let mut input = json!({
            "session_id": harness_id,
            "transcript_path": self.transcript(session),
            "cwd": self.resolved(),
            "hook_event_name": point,
            "prompt_id": format!("{harness_id}.{turn}"),
            "permission_mode": "default",
        });
        let keys = input.as_object_mut().expect("the input of a hook");
        keys.extend(more.as_object().cloned().into_iter().flatten());
        input
    }

    /// Runs the command `hook` with `input`, as Claude Code runs a hook, and gives what it prints. A launch states the
    /// version of its harness to each process of the session, `stated`.
    fn runs(&self, hook: &[String], stated: Option<&str>, input: &Value) -> String {
        let words: Vec<&str> = hook[1..].iter().map(String::as_str).collect();
        let mut command = self.command(&words);
        if let Some(version) = stated {
            command.env(LAUNCHED_VERSION, version);
        }
        let mut ran = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the hook runs");
        let mut stdin = ran.stdin.take().expect("its input");
        stdin.write_all(input.to_string().as_bytes()).expect("read");
        drop(stdin);
        let ran = ran.wait_with_output().expect("the hook ends");
        let ended = ran.status;
        assert!(ended.success(), "a hook never fails its harness: {ended}");
        String::from_utf8(ran.stdout).expect("what the hook answers")
    }

    /// The transcript that Claude Code keeps of `session` in the profile of the test, which the fake harness
    /// does not write where it plays a script.
    fn transcript(&self, session: &str) -> PathBuf {
        let folder = self.folder(session).expect("the folder of the session");
        let name = folder.file_name().and_then(|name| name.to_str());
        let name = name.expect("the id that the harness gives the session");
        let projects = below(self.root.folder(), "user/.claude/projects/shop");
        std::fs::create_dir_all(&projects).expect("the folder of the transcripts");
        projects.join(format!("{name}.jsonl"))
    }

    /// The id that Hive gave the prompt `text` on the way into the session that the harness calls `harness_id`:
    /// Claude Code writes it as the `uuid` of the line of the prompt, which names no origin beside it.
    fn given(&self, harness_id: &str, text: &str) -> String {
        let reached = self.kit.reached();
        let line = reached.iter().rev().find_map(|one| {
            let one: Value = serde_json::from_str(one).ok()?;
            let line: Value = serde_json::from_str(one["what"].as_str()?).ok()?;
            let of_it = one["session"] == harness_id && line["message"]["content"] == text;
            of_it.then_some(line)
        });
        let line = line.unwrap_or_else(|| panic!("Hive sent {text:?} to {harness_id}"));
        let id = line["uuid"].as_str();
        id.unwrap_or_else(|| panic!("the prompt has an id: {line}"))
            .to_owned()
    }

    /// Writes one whole message into the transcript of `session`, as Claude Code does: of the person where `by`
    /// is `user`, and of the agent where it is `assistant`.
    fn writes(&self, session: &str, by: &str, text: &str) {
        let path = self.transcript(session);
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let n = std::fs::read_to_string(&path).map_or(0, |held| held.lines().count());
        let agent = by == "assistant";
        let content = if agent {
            json!([{ "type": "text", "text": text }])
        } else {
            json!(text)
        };
        let mut message = json!({ "role": by, "content": content });
        if agent {
            message["id"] = json!(format!("msg_{n:020}"));
            message["type"] = json!("message");
            message["model"] = json!("claude-orchard-1");
            message["stop_reason"] = json!("end_turn");
            message["usage"] = json!({ "input_tokens": 2, "output_tokens": 3 });
        }
        let mut line = json!({
            "parentUuid": Value::Null,
            "isSidechain": false,
            "type": by,
            "message": message,
            "uuid": if agent { format!("00000000-0000-4000-8000-{n:012}") } else { self.given(&stem, text) },
            "timestamp": SystemClock.now(),
            "cwd": self.resolved(),
            "sessionId": stem,
            "version": "2.1.354",
            "userType": "external",
            "gitBranch": "main",
        });
        if agent {
            line["requestId"] = json!(format!("req_{n:020}"));
        }
        let mut file = std::fs::File::options()
            .create(true)
            .append(true)
            .open(&path)
            .expect("the transcript");
        writeln!(file, "{line}").expect("a line of it");
    }

    /// The words of the conversation of `session` as a client with the credential `bearer` reads them, each with
    /// whose they are.
    fn conversation(&self, bearer: &str, session: &str) -> Vec<(String, String)> {
        let (status, page) = self.sends_by(
            bearer,
            ("GET", &format!("/v1/transcripts/{session}")),
            None,
            "",
        );
        assert_eq!(status, 200, "the conversation is read: {page}");
        if !page["unread"].is_null() {
            return vec![("unread".to_owned(), page["unread"].to_string())];
        }
        (page["items"].as_array().into_iter().flatten())
            .filter(|item| item["content"]["kind"] == "words")
            .map(|item| {
                let by = item["by"].as_str().unwrap_or_default().to_owned();
                let words = item["content"].to_string();
                (by, words)
            })
            .collect()
    }

    /// Waits until the conversation of `session` holds `words` of `by`, `person` or `agent`.
    fn reads(&self, bearer: &str, session: &str, by: &str, words: &str) {
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        loop {
            let last = self.conversation(bearer, session);
            if last
                .iter()
                .any(|(whose, held)| whose == by && held.contains(words))
            {
                return;
            }
            assert!(
                !deadline.passed(),
                "the conversation holds {words:?} of {by}: {last:?}; {}",
                self.said()
            );
            let _ = pause.recv_timeout(Duration::from_millis(50));
        }
    }

    /// The token of the daemon, with which the command line and the terminal UI ask.
    fn token(&self) -> String {
        let api = read_api_file(&self.home()).expect("the file of the daemon");
        api.token.as_str().to_owned()
    }

    /// The credential of a page of the web UI, by the address that `hive open --print` prints.
    fn page(&self) -> String {
        let printed = self.done(&["open", "--print"]);
        let code = printed
            .rsplit(['#', '=', '/'])
            .next()
            .unwrap_or_default()
            .trim();
        let body = json!({ "code": code }).to_string();
        let (status, opened) = self.sends_by("", ("POST", "/v1/open"), None, &body);
        assert_eq!(status, 200, "the page of {printed:?} opens: {opened}");
        let token = opened["token"].as_str();
        token
            .unwrap_or_else(|| panic!("a credential: {opened}"))
            .to_owned()
    }

    /// Sends one request with the credential `bearer`: the status and the body of the answer.
    fn sends_by(
        &self,
        bearer: &str,
        (method, target): (&str, &str),
        id: Option<&str>,
        body: &str,
    ) -> (u16, Value) {
        let answered = self.exchanges(bearer, (method, target), id, body);
        answered.expect("the daemon answers")
    }

    /// One request to the daemon and its answer. The system keeps the port of a connection for minutes after its end,
    /// and a test reads some things twenty times a second. So a read goes over the one connection that is kept, and
    /// over a new one where the daemon closed that meanwhile. A command has a connection of its own, since one that
    /// broke may have been taken.
    fn exchanges(
        &self,
        bearer: &str,
        (method, target): (&str, &str),
        id: Option<&str>,
        body: &str,
    ) -> io::Result<(u16, Value)> {
        let api = read_api_file(&self.home())?;
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n",
            api.port
        );
        if !bearer.is_empty() {
            head += &format!("Authorization: Bearer {bearer}\r\n");
        }
        if let Some(id) = id {
            head += &format!("Hive-Command: {id}\r\n");
        }
        if method == "POST" {
            head += &format!(
                "Connection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
        }
        let request = format!("{head}\r\n{body}");
        let mut kept = self.kept.borrow_mut();
        if method == "GET"
            && let Some(mut stream) = kept.take()
            && let Ok(answer) = answer(&mut stream, &request)
        {
            *kept = Some(stream);
            return Ok(answer);
        }
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, api.port))?;
        stream.set_read_timeout(Some(WAIT))?;
        let mut stream = BufReader::new(stream);
        let answer = answer(&mut stream, &request)?;
        if method == "GET" {
            *kept = Some(stream);
        }
        Ok(answer)
    }

    /// The lines of the live stream of the events after its head. The stream gives what the log takes once this
    /// returned: the daemon settles where it begins before it sends the head.
    fn live(&self) -> io::Lines<BufReader<TcpStream>> {
        let api = read_api_file(&self.home()).expect("the daemon's address");
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, api.port)).expect("a connection");
        stream.set_read_timeout(Some(WAIT)).expect("a limit");
        let head = format!(
            "GET /v1/events/live HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n\r\n",
            api.port,
            api.token.as_str()
        );
        stream.write_all(head.as_bytes()).expect("the request");
        let mut lines = BufReader::new(stream).lines();
        let status = lines.next().expect("an answer").expect("its status");
        assert!(status.contains(" 200 "), "{status}");
        let mut rest = lines.by_ref().map_while(Result::ok);
        assert!(rest.any(|line| line.is_empty()), "the head ends");
        lines
    }

    /// Sends the command `body` to `target` with the credential `bearer` under an id of its own, which the daemon
    /// records.
    fn commands(&self, bearer: &str, target: &str, body: &Value) {
        let id = draw(&SystemClock, &SystemEntropy)
            .expect("an id")
            .uuid()
            .to_string();
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let (status, said) = self.sends_by(bearer, ("POST", target), Some(&id), &body);
        assert_eq!(status, 202, "{target}: {said}\n{}", self.said());
    }

    /// The open item of the inbox by which the call `id` of the turn `turn` of `session` asks, once it is there and
    /// holds `words`.
    fn asks(&self, session: &str, (turn, id): (usize, &str), words: &str) -> Value {
        self.calls(session, turn, id);
        self.asked_for(session, words)
    }

    /// The open item of the inbox by which `session` asks, once it is there and holds `words`.
    fn asked_for(&self, session: &str, words: &str) -> Value {
        let mut found = Value::Null;
        self.within(&format!("the session asks {words:?}"), || {
            let inbox = self.asked("/v1/inbox").unwrap_or_default();
            let items = inbox["items"].as_array().cloned().unwrap_or_default();
            found = (items.into_iter())
                .find(|item| {
                    let text = item.to_string();
                    text.contains(session) && text.contains(words) && item["state"] == "open"
                })
                .unwrap_or_default();
            !found.is_null()
        });
        found
    }

    /// The person allows what `item` asks for, and the call `id` of `session` runs, whose result says that it is done
    /// ([`asks_for`]).
    fn allows(&self, session: &str, item: &Value, id: &str) {
        let item = item["item"].as_str().expect("the id of the item");
        self.done(&["answer", item, "yes", "--yes"]);
        let done = format!("done {id}");
        self.within(&format!("the call {id} ran"), || {
            let lines = self.stream(session);
            lines.iter().any(|line| line.to_string().contains(&done))
        });
    }

    /// One whole turn of a chat: the prompt of the person came to the session, which answers with `reply` and
    /// waits. `turn` counts the prompts and `ended` the turns that came to their end.
    fn replies(&self, session: &str, prompt: &str, reply: &str, (turn, ended): (usize, usize)) {
        self.takes(session, prompt, turn);
        self.writes(session, "user", prompt);
        self.answers_with(session, reply, (turn, ended));
    }

    /// The end of a turn whose prompt was taken before.
    fn answers_with(&self, session: &str, reply: &str, (turn, ended): (usize, usize)) {
        self.within(&format!("the turn {turn} ends in the session"), || {
            let lines = self.stream(session);
            lines.iter().filter(|line| line["type"] == "result").count() >= ended
        });
        self.writes(session, "assistant", reply);
        self.fires(session, STOPPED, turn, "");
        self.within("the session waits", || self.state(session) == "idle");
    }

    /// The session took `text`, the prompt of its turn `turn`, and says so.
    fn takes(&self, session: &str, text: &str, turn: usize) {
        self.within(&format!("the session takes {text:?}"), || {
            self.read(session, text)
        });
        self.fires(session, SUBMITTED, turn, text);
    }

    /// The turn `turn` of `session` came to its end, and the session says so.
    fn finishes(&self, session: &str, turn: usize) {
        self.within(&format!("the turn {turn} ends in the session"), || {
            let lines = self.stream(session);
            let ended = lines.iter().filter(|line| line["type"] == "result");
            let ended = ended.count();
            assert!(ended <= turn, "{ended} turns ended, of {turn}: {lines:?}");
            ended == turn
        });
        self.fires(session, STOPPED, turn, "");
    }

    /// The state of `session` as the daemon says it.
    fn state(&self, session: &str) -> String {
        let view = self.asked(&format!("/v1/sessions/{session}"));
        view.map_or_else(String::new, |view| {
            view["item"]["state"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
    }

    /// The process of the harness of `session`, as its keeper records it.
    fn harness(&self, session: &str) -> u32 {
        let folder = self.folder(session).expect("the folder of the session");
        let record = std::fs::read(folder.join(TREE)).expect("the record of the keeper");
        let record: Record = serde_json::from_slice(&record).expect("a record");
        record.harness
    }

    /// How many harnesses run of the sessions of this home, by what the system says of its processes: also one that no
    /// record names.
    fn harnesses(&self) -> usize {
        let running = self.running();
        (running
            .iter()
            .filter(|words| words.contains("--session-id")))
        .count()
    }

    /// The words with which each process of this home runs, by what the system says.
    fn running(&self) -> Vec<String> {
        let (program, words) = if cfg!(windows) {
            let list = "Get-CimInstance Win32_Process | ForEach-Object CommandLine";
            (
                "powershell",
                ["-NoProfile", "-NonInteractive", "-Command", list],
            )
        } else {
            ("ps", ["-A", "-ww", "-o", "command="])
        };
        let listed = Command::new(program).args(words).output();
        let listed = listed.expect("the system lists its processes");
        assert!(listed.status.success(), "{listed:?}");
        let home = self.root.folder().file_name();
        let home = home.and_then(|name| name.to_str()).expect("a name");
        let listed = String::from_utf8_lossy(&listed.stdout);
        (listed.lines().filter(|words| words.contains(home)))
            .map(str::to_owned)
            .collect()
    }

    /// Ends `session` by the command of the person, and waits until neither its harness nor its keeper runs.
    fn ends(&self, session: &str) {
        let folder = self.folder(session).expect("the folder of the session");
        let harness = self.harness(session);
        assert_eq!(orphan::runs(harness), Ok(true), "the session runs");
        self.done(&["steer", "stop", session, "--yes"]);
        self.within("the session ended", || self.state(session) == "ended");
        self.within("its harness ended", || orphan::runs(harness) == Ok(false));
        self.within("its keeper ended", || !folder.join(REACH).exists());
    }
}

impl Drop for Whole {
    /// Ends the daemon and each session that a keeper still holds, whatever the test asserted.
    fn drop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
        let spawn = KeeperSpawn::new(
            env!("CARGO_BIN_EXE_hive").into(),
            Vec::new(),
            Arc::new(SystemClock),
            Diagnostics::new().0,
        );
        let folders = std::fs::read_dir(self.home().join(SESSIONS));
        for entry in folders.into_iter().flatten().flatten() {
            let folder = entry.path();
            if let (true, Some(process)) = (folder.join(REACH).exists(), folder.to_str()) {
                let _ = spawn.end(process);
            }
        }
    }
}

/// The path `path`, written with `/`, below `folder`.
fn below(folder: &Path, path: &str) -> PathBuf {
    (path.split('/')).fold(folder.to_owned(), |folder, name| folder.join(name))
}

/// Has the program `claude` play the scripts of `kit`, with `hook` as the hook of its profile.
fn plays(claude: &Path, kit: &Installed, hook: &[String]) {
    let folder = kit.folder().to_str().expect("a path of text");
    let mut vars = vec![(HOME, folder), (DIALECT, HARNESS)];
    let hook = (!hook.is_empty()).then(|| command_text(hook));
    vars.extend(hook.as_deref().map(|hook| (HOOK_COMMAND, hook)));
    put_beside(claude, &vars).expect("its variables");
}

/// Sends `request`, and reads the one answer to it: its status and its body.
fn answer(stream: &mut BufReader<TcpStream>, request: &str) -> io::Result<(u16, Value)> {
    stream.get_mut().write_all(request.as_bytes())?;
    let mut line = String::new();
    stream.read_line(&mut line)?;
    let status = line.split(' ').nth(1).and_then(|code| code.parse().ok());
    let status = status.ok_or(io::ErrorKind::UnexpectedEof)?;
    let mut length = 0;
    loop {
        line.clear();
        stream.read_line(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().map_err(io::Error::other)?;
        }
    }
    let mut body = String::new();
    let came = stream.take(length).read_to_string(&mut body)?;
    if u64::try_from(came) != Ok(length) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let read = serde_json::from_str(&body).unwrap_or_else(|_| json!(body));
    Ok((status, read))
}

/// Whether a line of a stream is one of the person with this text.
fn is_prompt(line: &Value, text: &str) -> bool {
    line["type"] == "user" && line["message"]["content"].to_string().contains(text)
}

/// A harness that ends before its session started, as one that refuses an option: the command says so, the log of the
/// daemon says how it ended and in which file its words stand, and no list shows its run as one that runs, also after a
/// restart of the daemon. A session that starts after it is none of these, however soon it ends.
#[test]
fn a_session_that_ends_before_it_started_leaves_no_run_that_runs() {
    let mut whole = Whole::steered("launched-whole-never");
    let shop = whole.shop().display().to_string();
    let launches = |whole: &Whole, brief: &str| {
        let ran = whole.hive(&["steer", "launch", &shop, "--brief", brief, "--yes"]);
        let text = [ran.stdout, ran.stderr].concat();
        (
            ran.status.code(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    };
    let events = |whole: &Whole, kind: &str| -> Vec<Value> {
        let page = whole.asked(&format!("/v1/events?kind={kind}&limit=100"));
        let page = page.unwrap_or_default();
        let items = page["items"].as_array().into_iter().flatten();
        items.map(|item| item["event"].clone()).collect()
    };
    // The fake harness has no script for it, says so on its standard error, and ends with 3.
    let (code, words) = launches(&whole, "Count the apples.");
    assert_eq!(code, Some(1), "{words}\n{}", whole.said());
    assert!(words.contains("The session did not start."), "{words}");
    let never = events(&whole, "session.launched").remove(0);
    let session = never["session"].as_str().expect("its session").to_owned();
    let run = never["run"].as_str().expect("its run").to_owned();
    whole.scripts(vec![Step::End { exit: 3 }]);
    let (code, words) = launches(&whole, "Count the pears.");
    assert_eq!(code, Some(0), "{words}\n{}", whole.said());

    for restarted in [false, true] {
        if restarted {
            whole.stops();
            whole.starts();
        }
        let of_it = |whole: &Whole| -> Vec<Value> {
            let mut all = events(whole, "run.ended");
            all.retain(|ended| ended["run"] == run.as_str());
            all
        };
        whole.within("its run ends", || !of_it(&whole).is_empty());
        let ended = of_it(&whole);
        assert_eq!(ended.len(), 1, "{ended:?}");
        assert_eq!(ended[0]["data"]["outcome"], "not_started");
        let is_said = |line: &&str| line.contains("ended before it started");
        whole.within("the log says it", || {
            whole.said().lines().any(|line| is_said(&line))
        });
        let said = whole.said();
        let lines: Vec<&str> = said.lines().filter(is_said).collect();
        let [line] = lines[..] else {
            panic!("it is said once, of one session: {said}");
        };
        let how = format!(
            "the session {session} ended before it started: its harness ended with the exit code 3. "
        );
        assert!(line.contains(&how), "{line}");
        assert!(line.contains(ERRORS), "it names the file: {line}");
        // Its folder has the name that the harness was given for it, which no event of the log says.
        let folders = std::fs::read_dir(whole.home().join(SESSIONS)).expect("the sessions");
        let names = |folder: &PathBuf| {
            let name = folder.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| line.contains(name))
        };
        let folder = (folders.flatten().map(|folder| folder.path())).find(names);
        let folder = folder.expect("the line names the folder of the session");
        let words = std::fs::read_to_string(folder.join(ERRORS)).expect("the words of the harness");
        assert!(
            !words.trim().is_empty() && !said.contains(words.trim()),
            "{said}"
        );
        let shown = whole.asked(&format!("/v1/runs/{run}")).expect("the run");
        assert!(shown.to_string().contains("not_started"), "{shown}");
        let listed = whole.asked("/v1/sessions?limit=100").expect("the sessions");
        assert!(!listed.to_string().contains(&session), "{listed}");
        let waits = whole.asked("/v1/inbox?limit=100").expect("the inbox");
        assert!(
            !waits.to_string().contains(&run),
            "nothing of it waits: {waits}"
        );
    }
}

/// How often a launch is cut until one is that has not given the brief yet. The first nearly always is.
const CUTS_MOST: usize = 40;

impl Whole {
    /// Launches a session with this brief, kills the daemon once the keeper of the session stands, and gives the folder of
    /// the session, its id and that of its run.
    fn cuts(&mut self, brief: &str) -> (PathBuf, String, String) {
        let keepers = |whole: &Self| -> BTreeSet<PathBuf> {
            let folders = std::fs::read_dir(whole.home().join(SESSIONS));
            let folders = folders.into_iter().flatten().flatten();
            let folders = folders.map(|folder| folder.path());
            folders
                .filter(|folder| folder.join(REACH).exists())
                .collect()
        };
        let before = keepers(self);
        let shop = self.shop().display().to_string();
        let mut launch = self
            .command(&["steer", "launch", &shop, "--brief", brief, "--yes"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the command starts");
        // The kill has to come within a moment, so nothing is waited for between two looks.
        let deadline = Deadline::after(WAIT);
        let folder = loop {
            if let Some(folder) = keepers(self).difference(&before).next() {
                break folder.clone();
            }
            assert!(!deadline.passed(), "no keeper starts: {}", self.said());
            std::thread::yield_now();
        };
        self.kills();
        launch.wait().expect("the command ends");
        let kept = std::fs::read(folder.join(KEPT)).expect("what the daemon kept of it");
        let kept: Value = serde_json::from_slice(&kept).expect("JSON");
        let named = |what: &str| kept[what].as_str().expect("an id").to_owned();
        (folder, named("session"), named("run"))
    }
}

/// A session may work although Hive gave it no brief: a hook of the profile gives it its first words, or the person writes
/// in the harness itself. No keeper knows it, and while no daemon runs nobody writes it to the log: it stands in the stream
/// of the session alone, or in a hook that waits in the spool. The next daemon does not end such a session.
#[test]
fn a_launch_that_a_kill_cut_goes_on_where_its_session_works_by_itself() {
    let mut whole = Whole::steered("launched-whole-itself");
    let words = "Sort the lids.";
    for by_hook in [false, true] {
        let is_cut = (0..CUTS_MOST).any(|shelf| {
            if by_hook {
                whole.scripts(turn().to_vec());
            } else {
                let mut steps = vec![
                    Step::Prompt {
                        text: words.into(),
                        nobody: false,
                    },
                    request(),
                ];
                steps.extend(asks_for("call-1", "Bash", "make jars"));
                steps.extend(says());
                whole.plays(steps);
            }
            let brief = format!("Count the jars of the shelf {shelf}.");
            let (folder, session, _) = whole.cuts(&brief);
            if by_hook {
                whole.fires(&session, SUBMITTED, 1, words);
            } else {
                whole.within("the session is in its turn", || {
                    let stream = std::fs::read_to_string(folder.join(STREAM));
                    stream.is_ok_and(|stream| stream.contains("can_use_tool"))
                });
            }
            whole.starts();
            whole.within("the launch is settled", || {
                let kept = std::fs::read_dir(whole.home().join(LAUNCHING));
                kept.is_ok_and(|mut kept| kept.next().is_none())
            });
            assert_eq!(
                whole.count(&session, "session.ended"),
                0,
                "{}",
                whole.said()
            );
            assert!(folder.join(REACH).exists(), "its keeper runs on");
            let goes_on = format!("the session {session}, before the session had its brief, and ");
            whole.ends(&session);
            // Nothing is said of a session that had its brief. The log is written in order, so it is read once it holds
            // a later launch.
            let launches = || whole.said().matches("a session is launched").count();
            let before = launches();
            let later = whole.launch("One more.", turn().to_vec());
            whole.within("the log says the later launch", || launches() > before);
            whole.ends(&later);
            whole.said().contains(&goes_on)
        });
        assert!(is_cut, "each of {CUTS_MOST} launches had given its brief");
    }
}

/// The daemon is killed as it launches a session, once the keeper of the session stands. Of every such launch one of two
/// things comes: the session has its brief and goes on, or it never had it. Then the next daemon ends it, its run is one
/// that did not start, and the person finds the command that starts it again in the inbox and in the log, once.
#[test]
fn a_launch_that_a_kill_cut_before_the_brief_is_ended_and_the_person_is_told() {
    let mut whole = Whole::steered("launched-whole-cut");
    let is_cut = (0..CUTS_MOST).any(|shelf| {
        whole.scripts(turn().to_vec());
        let brief = format!("Count the jars of the shelf {shelf}.");
        let (folder, session, run) = whole.cuts(&brief);
        whole.starts();
        let had_it = |_: &Whole| {
            let stream = std::fs::read_to_string(folder.join(STREAM)).unwrap_or_default();
            stream.contains(&brief)
        };
        let mut is_over = false;
        whole.within("the session has its brief, or is ended", || {
            is_over = whole.count(&session, "session.ended") > 0;
            is_over || had_it(&whole)
        });
        if !is_over {
            whole.ends(&session);
            return false;
        }
        for _ in 0..2 {
            whole.within("nothing of it runs", || !folder.join(REACH).exists());
            assert!(!had_it(&whole), "a session that works is ended");
            let shown = whole.asked(&format!("/v1/runs/{run}")).expect("the run");
            assert!(shown.to_string().contains("not_started"), "{shown}");
            let again = "hive steer launch --brief";
            whole.within("the person is told", || whole.said().contains(again));
            assert_eq!(whole.said().matches(again).count(), 1, "{}", whole.said());
            let inbox = whole.asked("/v1/inbox?limit=100").expect("the inbox");
            let items = inbox["items"].as_array().cloned().unwrap_or_default();
            let of_it = |item: &&Value| item.to_string().contains(&session);
            let items: Vec<&Value> = items.iter().filter(of_it).collect();
            assert_eq!(items.len(), 1, "{inbox}");
            for part in [again, &*brief] {
                assert!(items[0].to_string().contains(part), "{part}: {inbox}");
            }
            whole.stops();
            whole.starts();
        }
        true
    });
    assert!(is_cut, "each of {CUTS_MOST} launches had given its brief");
}

/// A turn that ends, after which the session waits for a prompt.
fn turn() -> [Step; 2] {
    [Step::Stop, Step::Await(Awaited::FollowUp)]
}

/// The person launches a session, reads what it asks, lets the call run, gives it a prompt and ends it. Each
/// goes in once, and the end leaves neither the harness nor what a call of it left behind.
#[test]
fn a_session_is_launched_asks_is_answered_is_prompted_and_ends_with_its_whole_tree() {
    let whole = Whole::steered("launched-whole");
    let mut steps = vec![
        Step::Orphan { new_session: false },
        Step::Permission {
            id: "call-1".into(),
            tool: "Bash".into(),
            input: "git push".into(),
        },
        Step::Await(Awaited::Answer),
        Step::Tool {
            id: "call-1".into(),
            name: "Bash".into(),
            input: "git push".into(),
            takes_ms: 10,
            ends: ToolEnd::Result {
                text: "pushed".into(),
            },
        },
    ];
    steps.extend(turn());
    steps.extend(turn());
    let session = whole.launch("Mend the total of the till.", steps);

    // It asks, and the item names the call. The answer of the person goes into the session.
    let item = whole.asks(&session, (1, "call-1"), "git push");
    let id = item["item"].as_str().expect("the id of the item");
    whole.done(&["answer", id, "yes", "--yes"]);
    whole.within("the call ran", || {
        whole
            .stream(&session)
            .iter()
            .any(|line| line.to_string().contains("pushed"))
    });

    // A prompt goes in once the turn ended.
    whole.finishes(&session, 1);
    whole.within("the session waits", || whole.state(&session) == "idle");
    whole.done(&["steer", "prompt", &session, "Now the tests."]);
    whole.takes(&session, "Now the tests.", 2);
    whole.finishes(&session, 2);
    whole.within("its turn ended", || {
        whole.count(&session, "turn.ended") == 2 && whole.state(&session) == "idle"
    });

    let orphans = whole.orphans.ids().expect("the orphans");
    assert_eq!(orphans.len(), 1, "the session left one process behind");
    assert_eq!(orphan::runs(orphans[0]), Ok(true), "which still runs");
    whole.ends(&session);
    whole.within("what a call of it left behind ended with it", || {
        orphan::runs(orphans[0]) == Ok(false)
    });
    for (kind, count) in [
        ("session.launched", 1),
        ("session.prompted", 1),
        ("permission.requested", 1),
        ("session.ended", 1),
    ] {
        assert_eq!(whole.count(&session, kind), count, "{kind}");
    }
}

/// The daemon is killed while three launched sessions run, each in the middle of a turn. They run on. The turn of
/// two ends while no daemon runs, and the third waits for a permission that the person was not asked for yet, which
/// its stream alone tells. The next daemon holds all three again: it asks the person for that permission, a prompt
/// reaches each, each asks for a permission then and gets the answer, and the log has each turn once.
#[test]
fn the_daemon_is_killed_while_three_launched_sessions_run_and_none_loses_a_turn() {
    let mut whole = Whole::steered("launched-whole-killed");
    let briefs = ["Pick the apples.", "Pick the pears.", "Pick the plums."];
    let (early, late) = (("call-1", "git push"), ("call-2", "git status"));
    let asks = |(id, call): (&str, &str)| [asks_for(id, "Bash", call), turn().to_vec()].concat();
    let sessions = briefs.map(|brief| {
        let second = if brief == briefs[2] {
            asks(early)
        } else {
            turn().to_vec()
        };
        let steps = [turn().to_vec(), second, asks(late)].concat();
        let session = whole.launch(brief, steps);
        whole.finishes(&session, 1);
        session
    });
    let [apples, pears, plums] = &sessions;
    for session in &sessions {
        whole.done(&["steer", "prompt", session, "Count the baskets."]);
        whole.takes(session, "Count the baskets.", 2);
    }
    whole.kills();
    for session in &sessions {
        let runs = orphan::runs(whole.harness(session));
        assert_eq!(runs, Ok(true), "the session runs on without a daemon");
    }
    whole.finishes(apples, 2);
    whole.finishes(pears, 2);
    whole.calls(plums, 2, early.0);
    whole.starts();
    let item = whole.asked_for(plums, early.1);
    whole.allows(plums, &item, early.0);
    whole.finishes(plums, 2);
    for session in &sessions {
        whole.done(&["steer", "prompt", session, "Carry them in."]);
        whole.takes(session, "Carry them in.", 3);
        let item = whole.asks(session, (3, late.0), late.1);
        whole.allows(session, &item, late.0);
        whole.finishes(session, 3);
    }
    for session in &sessions {
        whole.within("each turn is in the log", || {
            whole.count(session, "turn.ended") == 3 && whole.state(session) == "idle"
        });
        let read = whole.stream(session);
        let prompts = ["Count the baskets.", "Carry them in."];
        let brief = briefs.iter().filter(|brief| whole.read(session, brief));
        assert_eq!(brief.count(), 1, "each session has a brief of its own");
        for prompt in prompts {
            let of_it = read.iter().filter(|line| is_prompt(line, prompt)).count();
            assert_eq!(of_it, 1, "the session read {prompt:?} once");
        }
        let asked = 1 + usize::from(session == plums);
        let events = whole.events(session);
        for (kind, count) in [
            ("session.launched", 1),
            ("session.prompted", 2),
            ("turn.started", 3),
            ("permission.requested", asked),
        ] {
            let of_it = events.iter().filter(|event| event["kind"] == kind);
            assert_eq!(of_it.count(), count, "{kind}");
        }
    }
    for session in &sessions {
        whole.ends(session);
    }
}

/// A process that is halted, as one that hangs. It is killed with the test.
#[cfg(unix)]
struct Halted(u32);

#[cfg(unix)]
impl Halted {
    fn new(process: u32) -> Self {
        let sent = Command::new("kill")
            .args(["-s", "STOP", "--", &process.to_string()])
            .status();
        assert!(sent.is_ok_and(|status| status.success()), "it is halted");
        Self(process)
    }

    /// It goes on.
    fn goes_on(self) {
        let sent = Command::new("kill")
            .args(["-s", "CONT", "--", &self.0.to_string()])
            .status();
        assert!(sent.is_ok_and(|status| status.success()), "it goes on");
        std::mem::forget(self);
    }
}

#[cfg(unix)]
impl Drop for Halted {
    fn drop(&mut self) {
        orphan::kill(self.0);
    }
}

/// The keeper of a session hangs, so the stop of the person cannot be carried out. The session is shown as one that
/// runs and waits for nobody, and the inbox names its process and the command that ends it. The other session takes its
/// prompt meanwhile. A daemon that is killed and starts again says the same, once. The command of the inbox ends the
/// harness, and the end of the session stands again, as the stop of the person, with no act of theirs: the point leaves
/// the inbox.
#[cfg(unix)]
#[test]
fn a_stop_that_cannot_be_carried_out_is_told_and_goes_once_the_person_ended_the_session_by_hand() {
    let mut whole = Whole::steered("launched-whole-hung");
    let stopped = whole.launch("Pick the apples.", [turn(), turn()].concat());
    whole.finishes(&stopped, 1);
    let other = whole.launch("Pick the pears.", [turn(), turn()].concat());
    whole.finishes(&other, 1);
    let folder = whole.folder(&stopped).expect("the folder of the session");
    let reach = std::fs::read(folder.join(REACH)).expect("the reach of the keeper");
    let reach: Reach = serde_json::from_slice(&reach).expect("a reach");
    let harness = whole.harness(&stopped);
    let halted = Halted::new(reach.keeper);

    whole.done(&["steer", "stop", &stopped, "--yes"]);
    whole.done(&["steer", "prompt", &other, "Count the baskets."]);
    whole.takes(&other, "Count the baskets.", 2);
    let words = format!("its harness still runs, as the process {harness}");
    let item = whole.asked_for(&stopped, &words);
    assert_eq!(item["kind"]["kind"], "question", "{item}");
    assert_eq!(whole.state(&stopped), "idle");
    assert_eq!(orphan::runs(harness), Ok(true));
    let kinds = |whole: &Whole| {
        ["session.ended", "session.resumed"].map(|kind| whole.count(&stopped, kind))
    };
    let points = |whole: &Whole| {
        let inbox = whole.asked("/v1/inbox").unwrap_or_default();
        let items = inbox["items"].as_array().cloned().unwrap_or_default();
        let of_it = items.iter().filter(|item| {
            let item = item.to_string();
            item.contains("Hive could not carry that out") && item.contains(&stopped)
        });
        of_it.count()
    };
    assert_eq!((kinds(&whole), points(&whole)), ([1, 1], 1));

    whole.kills();
    whole.starts();
    assert_eq!(whole.state(&stopped), "idle");
    let again = whole.asked_for(&stopped, &words);
    assert_eq!(again["item"], item["item"], "the stop has one point");
    assert_eq!((kinds(&whole), points(&whole)), ([1, 1], 1));
    let folder = whole.folder(&stopped).expect("the session is still held");
    assert!(folder.join(KEPT).exists());

    // What the person reads in the inbox, whole on a row of its own, and runs.
    let command = format!("kill -s KILL -- -{harness}");
    let id = item["item"].as_str().expect("the id of the item");
    for words in [&["inbox"][..], &["answer", id]] {
        let shown = whole.done(words);
        let mut rows = shown.lines().filter_map(|row| row.split_once("| "));
        assert!(rows.any(|(_, row)| row == command), "{words:?}: {shown}");
    }
    let sessions = whole.done(&["sessions"]);
    assert!(sessions.contains("idle"), "{sessions}");
    let ran = Command::new("sh").args(["-c", &command]).status();
    assert!(ran.is_ok_and(|status| status.success()), "{command}");
    whole.within("the session ended", || whole.state(&stopped) == "ended");
    whole.within("the point leaves the inbox", || points(&whole) == 0);
    assert_eq!(kinds(&whole), [2, 1], "{}", whole.said());
    let events = whole.events(&stopped);
    let ends = (events.iter()).filter(|event| event["kind"] == "session.ended");
    let ends: Vec<_> = ends
        .map(|event| (&event["data"]["cause"]["kind"], &event["actor"]["kind"]))
        .collect();
    assert_eq!(ends[1], ends[0], "the end is the stop of the person");
    assert_eq!(ends[0].0, "stopped");
    drop(halted);
    whole.ends(&other);
}

/// The keeper of a session hangs as the person pauses the session, so its turn goes on, and the inbox says so. The daemon
/// is killed right after they paused it again, and the next one says that of this pause, in the place of the first.
/// Neither reaches the session once its keeper goes on. The command of the inbox does, and the point leaves the inbox.
#[cfg(unix)]
#[test]
fn a_pause_that_did_not_reach_its_session_is_told_and_never_comes_late() {
    let mut whole = Whole::steered("launched-whole-paused");
    let steps = vec![
        Step::Await(Awaited::Interrupt),
        Step::Await(Awaited::FollowUp),
    ];
    let session = whole.launch("Count slowly to two hundred.", [steps, says()].concat());
    let folder = whole.folder(&session).expect("the folder of the session");
    let reach = std::fs::read(folder.join(REACH)).expect("the reach of the keeper");
    let reach: Reach = serde_json::from_slice(&reach).expect("a reach");
    let halted = Halted::new(reach.keeper);
    let points = |whole: &Whole| {
        let inbox = whole.asked("/v1/inbox").unwrap_or_default();
        let items = inbox["items"].as_array().cloned().unwrap_or_default();
        let items = items.iter().map(Value::to_string);
        let of_it = items.filter(|item| item.contains("You paused the session"));
        of_it.collect::<Vec<_>>()
    };
    let answered = |whole: &Whole| {
        let lines = whole.stream(&session);
        let answers = lines
            .iter()
            .filter(|line| line["type"] == "control_response");
        answers.count()
    };

    whole.done(&["steer", "pause", &session]);
    let item = whole.asked_for(&session, "did not reach the session");
    assert_eq!(item["kind"]["kind"], "question", "{item}");
    assert_eq!(
        (points(&whole).len(), whole.state(&session)),
        (1, "running".into())
    );

    whole.done(&["steer", "pause", &session]);
    whole.kills();
    whole.starts();
    let item = whole.asked_for(&session, "the daemon ended first");
    assert_eq!(
        (points(&whole).len(), whole.state(&session)),
        (1, "running".into())
    );

    halted.goes_on();
    let id = item["item"].as_str().expect("the id of the item");
    let shown = whole.done(&["answer", id]);
    let command = format!("hive steer pause {session}");
    let mut rows = shown.lines().filter_map(|row| row.split_once("| "));
    assert!(rows.any(|(_, row)| row == command), "{shown}");
    assert_eq!(answered(&whole), 0, "a pause came late: {}", whole.said());
    whole.done(&["steer", "pause", &session]);
    whole.within("the pause reaches the session", || answered(&whole) == 1);
    whole.within("the point leaves the inbox", || points(&whole).is_empty());
    assert_eq!(whole.count(&session, "session.interrupted"), 3);
    whole.ends(&session);
}

/// How the refusal of a call begins that would launch a session: that is the person's alone.
const PERSONS: &str = "Hive asks the person alone";

/// The call of a session that would launch another.
fn launches() -> Value {
    json!({
        "tool_name": "Bash",
        "tool_input": { "command": "hive steer launch shop --brief Pick" },
    })
}

/// The call `call` as the agent makes it anew: with an id that no call before it had.
fn anew(call: &Value) -> Value {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let mut call = call.clone();
    let id = MADE.fetch_add(1, Ordering::Relaxed);
    call["tool_use_id"] = json!(format!("toolu_{id}"));
    call
}

/// A session makes a call while its daemon hangs, and while none runs. No answer comes, however long the hook of the
/// launch waits, so it refuses the call by itself, also one that no rule would hold back. The hook of the profile says
/// nothing then: in a session by hand it stands alone, and the person's work goes on. Once the daemon goes on, or the
/// next one runs, the rules judge the calls as before.
#[test]
fn no_call_of_a_launched_session_goes_on_while_its_daemon_gives_no_answer() {
    let mut whole = Whole::steered("launched-whole-no-answer");
    let session = whole.launch("Pick the apples.", [turn(), turn()].concat());
    whole.finishes(&session, 1);
    let harmless = json!({
        "tool_name": "Bash",
        "tool_input": { "command": "just test" },
    });
    let unasked = |whole: &Whole, when: &str| {
        for call in [&harmless, &launches()] {
            let read = whole.read_before(&session, 1, &anew(call));
            assert!(matches!(read, Before::Unasked), "{when}: {read:?}");
            let input = whole.input(&session, CALLED, 1, anew(call));
            let of_the_profile = whole.runs(&whole.hook(), None, &input);
            assert_eq!(of_the_profile, "", "{when}, by hand");
        }
    };
    let judges = |whole: &Whole, when: &str| {
        let said = whole.judged(&session, 1, &launches(), when);
        assert!(reason_of(&said).starts_with(PERSONS), "{when}: {said}");
        // A busy machine may bring no answer in time, and nothing else holds this call back.
        whole.within("the call that no rule holds back goes on", || {
            match whole.read_before(&session, 1, &anew(&harmless)) {
                Before::GoesOn(_) => true,
                Before::Unasked => false,
                Before::HeldBack(said) => panic!("{when}: {said}"),
            }
        });
    };
    judges(&whole, "while the daemon answers");
    #[cfg(unix)]
    {
        let daemon = whole.daemon.as_ref().expect("a daemon runs").id();
        let halted = Halted::new(daemon);
        unasked(&whole, "while the daemon hangs");
        halted.goes_on();
        judges(&whole, "once the daemon goes on");
    }
    whole.stops();
    unasked(&whole, "while no daemon runs");
    whole.starts();
    judges(&whole, "once the next daemon runs");
    whole.ends(&session);
}

/// The keeper of a session was killed, and what it kept of its harness, which runs on, does not read. The daemon that
/// starts then cannot tell whether that harness runs, and holds the session as its own: a call that a rule closes is
/// refused as before, at that start, after a stop of the person and at the start after it. The stop ends nothing by a
/// guess, and the inbox says that Hive does not know.
#[cfg(target_os = "linux")]
#[test]
fn a_session_whose_harness_nobody_can_name_keeps_the_rules_that_close_its_calls() {
    let mut whole = Whole::steered("launched-whole-unnamed");
    let session = whole.launch("Pick the apples.", [turn(), turn()].concat());
    whole.finishes(&session, 1);
    let folder = whole.folder(&session).expect("the folder of the session");
    let reach = std::fs::read(folder.join(REACH)).expect("the reach of the keeper");
    let reach: Reach = serde_json::from_slice(&reach).expect("a reach");
    let harness = whole.harness(&session);
    let is_closed = |whole: &Whole, when: &str| {
        let said = whole.judged(&session, 1, &launches(), when);
        assert!(
            said["permissionDecision"] == "deny" && reason_of(&said).starts_with(PERSONS),
            "{when}, another rule holds the call back: {said}"
        );
    };
    is_closed(&whole, "while the keeper runs");
    whole.kills();
    // The input of the harness is held open, so that the harness does not end with its keeper.
    let input = std::fs::File::options()
        .write(true)
        .open(format!("/proc/{harness}/fd/0"))
        .expect("the input of the harness");
    orphan::kill(reach.keeper);
    whole.within("the keeper is gone", || {
        orphan::runs(reach.keeper) == Ok(false)
    });
    std::fs::write(folder.join(TREE), "{").expect("the record");

    whole.starts();
    is_closed(&whole, "at the start of the daemon");
    whole.done(&["steer", "stop", &session, "--yes"]);
    whole.asked_for(&session, "Hive does not know whether it still runs");
    is_closed(&whole, "after the stop");
    whole.kills();
    whole.starts();
    is_closed(&whole, "at the start after the stop");
    whole.asked_for(&session, "Hive does not know whether it still runs");
    assert_eq!(
        orphan::runs(harness),
        Ok(true),
        "a process is ended by a guess"
    );
    assert!(folder.join(KEPT).exists(), "{}", whole.said());
    drop(input);
    whole.within("the harness ended", || orphan::runs(harness) == Ok(false));
}

/// A client that lost the answer to its launch sends it again by the same id, and meanwhile the daemon was
/// killed. It gets the event of the first one, and no second session starts on the brief. So does a prompt, which goes
/// into its session once. What would come of the second sending comes before the launch and the prompt that follow it,
/// so the test looks once those came.
#[test]
fn a_launch_that_is_sent_again_after_a_kill_starts_no_second_session() {
    let mut whole = Whole::steered("launched-whole-again");
    let session = whole.launch("Count the jars.", [turn(), turn(), turn(), turn()].concat());
    whole.finishes(&session, 1);
    let view = whole.asked(&format!("/v1/sessions/{session}"));
    let view = view.expect("the session of the launch");
    let workspace = &view["item"]["session"]["placement"]["workspace"];
    let launch = |brief: &str| {
        json!({
            "project": SHOP,
            "run": null,
            "role": null,
            "brief": brief,
            "workspace": workspace,
        })
        .to_string()
    };
    let id = || draw(&SystemClock, &SystemEntropy).expect("an id").uuid();
    let (launched, prompted) = (id().to_string(), id().to_string());
    let prompt = format!("/v1/sessions/{session}/prompt");
    let text = json!({ "text": "Now the lids." }).to_string();

    whole.scripts(turn().to_vec());
    let (status, first) = whole.sends(&launched, "/v1/sessions", &launch("Wash the jars."));
    assert_eq!(status, 202, "{first}");
    whole.within("the second session starts", || whole.started() == 2);
    let (status, gave) = whole.sends(&prompted, &prompt, &text);
    assert_eq!(status, 202, "{gave}");
    whole.takes(&session, "Now the lids.", 2);
    whole.kills();
    whole.starts();

    let (status, again) = whole.sends(&launched, "/v1/sessions", &launch("Wash the jars."));
    assert_eq!((status, &again["event"]), (202, &first["event"]), "{again}");
    let (status, other) = whole.sends(&launched, "/v1/sessions", &launch("Fill the jars."));
    assert_eq!(status, 409, "another launch under the id: {other}");
    let (status, again) = whole.sends(&prompted, &prompt, &text);
    assert_eq!((status, &again["event"]), (202, &gave["event"]), "{again}");

    whole.launch("Stack the jars.", turn().to_vec());
    assert_eq!(whole.started(), 3, "no second session on the brief");
    let page = whole.asked("/v1/sessions?limit=100").unwrap_or_default();
    let sessions = page["items"].as_array().map_or(0, Vec::len);
    assert_eq!(sessions, 3, "{page}");
    whole.finishes(&session, 2);
    whole.within("the session waits", || whole.state(&session) == "idle");
    whole.done(&["steer", "prompt", &session, "And the rims."]);
    whole.takes(&session, "And the rims.", 3);
    let lines = whole.stream(&session);
    let lids = (lines.iter()).filter(|line| is_prompt(line, "Now the lids."));
    assert_eq!(lids.count(), 1, "the prompt went in once: {lines:?}");
    assert_eq!(whole.count(&session, "session.prompted"), 2);
}

/// The input of a call that starts a worker on `model`.
fn worker(model: &str) -> Value {
    json!({
        "subagent_type": "reviewer",
        "model": model,
        "description": "a review",
        "prompt": "Read the change.",
    })
}

/// The same worker as the router of these tests places it.
fn placed_worker() -> Value {
    let mut placed = worker("sonnet");
    placed["effort"] = json!("medium");
    placed
}

/// The call `id` of a worker, which ran where nothing holds it.
fn calls_a_worker(id: &str) -> Step {
    Step::Tool {
        id: id.into(),
        name: "Agent".into(),
        input: worker("opus").to_string(),
        takes_ms: 10,
        ends: ToolEnd::Result {
            text: format!("the worker of {id} ran"),
        },
    }
}

/// A turn of a session, and then one in which it calls a worker.
fn then_a_worker() -> Vec<Step> {
    let mut steps = turn().to_vec();
    steps.push(calls_a_worker("call-1"));
    steps.extend(turn());
    steps
}

/// What changes the bytes of a word in the file of the store.
type Damage = fn(&mut [u8]);

impl Whole {
    /// Has `damage` change each text of the log that holds `word`, while no daemon runs.
    fn damages(&self, word: &str, damage: Damage) {
        let file = self.home().join("hive.db");
        let mut bytes = std::fs::read(&file).expect("the file of the store");
        let places: Vec<usize> = (bytes.windows(word.len()).enumerate())
            .filter(|(_, window)| *window == word.as_bytes())
            .map(|(at, _)| at)
            .collect();
        assert!(!places.is_empty(), "the log holds {word}");
        for at in places {
            damage(&mut bytes[at..at + word.len()]);
        }
        std::fs::write(&file, &bytes).expect("the file of the store is written");
    }

    /// Whether the stream of `session` holds a line with each of `words`.
    fn streams(&self, session: &str, words: &[&str]) -> bool {
        let lines = self.stream(session).into_iter();
        let mut lines = lines.map(|line| line.to_string());
        lines.any(|line| words.iter().all(|word| line.contains(word)))
    }

    /// The person gives `session` the prompt `text` of its turn `turn`, in which it calls workers alone.
    fn has_it(&self, session: &str, text: &str, turn: usize) {
        self.done(&["steer", "prompt", session, text]);
        self.takes(session, text, turn);
        self.finishes(session, turn);
    }
}

/// The person caps the project at nothing while a session runs, and the row of that word is damaged while no daemon
/// runs, once by zeros over its kind and once by one letter of it, which leaves a text that a later build may have
/// written. The next daemon starts over it. The budget of the project's file alone would let the next worker start and
/// another session as well. The first call waits for a yes that nobody gives, and no worker of it runs. The person says
/// yes to the second, and the third then runs without a question. The launch is refused all the while. Whatever is held
/// reads why, and so does the log of the daemon. Then the person says that they know of what is lost, and another
/// session starts, and so does its worker, with no question.
#[test]
fn past_a_cap_that_the_log_lost_no_worker_starts_without_a_yes_of_the_person() {
    let zeros = |word: &mut [u8]| word.fill(0);
    let one_letter = |word: &mut [u8]| word[word.len() - 3] = b'o';
    let damages: [(&str, Damage); 2] = [("zeros", zeros), ("letter", one_letter)];
    for (name, damage) in damages {
        let mut whole = Whole::steered(&format!("launched-whole-lost-cap-{name}"));
        whole.stops();
        whole.routes("enforce", 200);
        whole.starts();
        let mut steps = then_a_worker();
        steps.extend([
            Step::Permission {
                id: "call-2".into(),
                tool: "Agent".into(),
                // As the router leaves it, which is the call that the harness asks about.
                input: placed_worker().to_string(),
            },
            Step::Await(Awaited::Answer),
        ]);
        steps.extend(turn());
        steps.push(calls_a_worker("call-3"));
        steps.extend(turn());
        let session = whole.launch("Prepare the review.", steps);
        whole.finishes(&session, 1);
        whole.within("the session waits", || whole.state(&session) == "idle");
        let cap = json!({
            "place": { "kind": "project", "project": SHOP },
            "cap": 0,
            "unit": "money",
        });
        let id = "019af463-8f9b-7000-8000-000000000001";
        let (status, said) = whole.sends(id, "/v1/budgets", &cap.to_string());
        assert_eq!(status, 202, "{said}");
        whole.stops();
        assert!(!whole.said().contains("is lost"), "{}", whole.said());
        whole.damages(r#""kind":"budget.set""#, damage);

        whole.starts();
        whole.within(&format!("{name}: the log says it"), || {
            (whole.said()).contains("what 1 event of the log said is lost")
        });
        whole.has_it(&session, "Have it reviewed.", 2);
        let lost = "What one event of Hive's log said is lost";
        assert!(
            whole.streams(&session, &["call-1", lost]),
            "{name}: the call reads why: {}",
            whole.stands()
        );
        let ran = |id: &str| whole.streams(&session, &[&format!("the worker of {id} ran")]);
        assert!(!ran("call-1"), "{name}: {}", whole.stands());
        let words = whole.refused("One more.");
        assert!(words.contains(lost), "{name}: {words}");

        whole.done(&["steer", "prompt", &session, "Have it reviewed by one more."]);
        whole.takes(&session, "Have it reviewed by one more.", 3);
        whole.within("the call asks for its permission", || {
            whole.streams(&session, &["can_use_tool", "call-2"])
        });
        let call = json!({
            "tool_name": "Agent",
            "tool_input": worker("opus"),
            "tool_use_id": "call-2",
        });
        // The harness asks the person about this very call, so its hook runs once: a call that was refused is over.
        let told = match whole.read_before(&session, 3, &call) {
            Before::HeldBack(told) => told,
            read => panic!("{name}: no rule holds the call back: {read:?}"),
        };
        assert_eq!(told["permissionDecision"], "ask", "{name}: {told}");
        assert_eq!(told["updatedInput"], placed_worker(), "{name}: {told}");
        // The person reads the call as it runs after their yes, and why it waits.
        let item = whole.asked_for(&session, lost);
        let item = item["item"].as_str().expect("the id of the item");
        let shown = whole.done(&["answer", item]).replace("\n: ", "");
        assert!(
            shown.contains(lost) && shown.contains("sonnet") && !shown.contains("opus"),
            "{name}: {shown}"
        );
        whole.done(&["answer", item, "yes", "--yes"]);
        whole.within("the log holds the yes", || {
            let events = whole.events(&session);
            let mut decided = events
                .iter()
                .filter(|event| event["kind"] == "permission.decided");
            decided.any(|event| {
                event["data"]["harness_id"] == "call-2" && event["data"]["verdict"] == "allow"
            })
        });
        whole.finishes(&session, 3);
        whole.has_it(&session, "Have it reviewed by a third one.", 4);
        assert!(ran("call-3"), "{name}: {}", whole.stands());
        let words = whole.refused("One more.");
        assert!(words.contains(lost), "{name}: {words}");

        // The word of the person that they know of it ends all of that, over a start too.
        let list = whole.asked("/v1/unknown-events").expect("what is lost");
        assert_eq!(list["item"]["held"], 1, "{name}: {list}");
        let yes = json!({ "shown": list["item"]["shown"] }).to_string();
        let id = "019af463-8f9b-7000-8000-000000000002";
        let (status, said) = whole.sends(id, "/v1/unknown-events/accept", &yes);
        assert_eq!(status, 202, "{name}: {said}");
        whole.ends(&session);
        whole.stops();
        whole.starts();
        whole.within(&format!("{name}: the log says it"), || {
            whole.said().contains("the person accepted that")
        });
        let other = whole.launch("One more.", then_a_worker());
        whole.finishes(&other, 1);
        whole.within("the session waits", || whole.state(&other) == "idle");
        whole.has_it(&other, "Have it reviewed.", 2);
        assert!(
            whole.streams(&other, &["the worker of call-1 ran"]),
            "{name}: {}",
            whole.stands()
        );
        whole.ends(&other);
    }
}

/// What the log lost only told that a turn of an agent began, which is no word of the person and no money. So the
/// next worker starts, and so does another session. The daemon says at its start that it is lost.
#[test]
fn what_the_log_lost_of_the_work_of_an_agent_holds_nothing_up() {
    let mut whole = Whole::steered("launched-whole-lost-work");
    whole.stops();
    whole.routes("enforce", 200);
    whole.starts();
    let session = whole.launch("Prepare the review.", then_a_worker());
    whole.finishes(&session, 1);
    whole.within("the session waits", || whole.state(&session) == "idle");
    whole.stops();
    whole.damages(r#""kind":"turn.started""#, |word| word.fill(0));
    whole.starts();
    whole.within("the log says it", || {
        (whole.said()).contains("what 1 event of the log said of the work of an agent is lost")
    });
    whole.has_it(&session, "Have it reviewed.", 2);
    assert!(
        whole.streams(&session, &["the worker of call-1 ran"]),
        "{}",
        whole.stands()
    );
    let other = whole.launch("One more.", turn().to_vec());
    whole.ends(&other);
    whole.ends(&session);
}

/// The router enforces, and the project has a budget of two dollars a day, which lets a session start. The
/// person then caps it at nothing while the session runs. The session goes on, and its next worker is refused,
/// in words that name the budget. So is the next launch.
#[test]
fn a_budget_that_is_used_up_refuses_the_worker_of_a_session_that_runs() {
    let mut whole = Whole::steered("launched-whole-budget");
    whole.stops();
    whole.routes("enforce", 2);
    whole.starts();
    let session = whole.launch("Prepare the review.", then_a_worker());
    whole.finishes(&session, 1);
    whole.within("the session waits", || whole.state(&session) == "idle");
    whole.stops();
    whole.routes("enforce", 0);
    whole.starts();
    whole.done(&["steer", "prompt", &session, "Have it reviewed."]);
    whole.takes(&session, "Have it reviewed.", 2);
    whole.finishes(&session, 2);
    let stream = whole.stream(&session);
    let said: Vec<String> = stream.iter().map(Value::to_string).collect();
    let refused = said
        .iter()
        .any(|line| line.contains("call-1") && line.contains("budget"));
    assert!(refused, "the call reads why: {}", whole.stands());
    assert!(
        !said
            .iter()
            .any(|line| line.contains("the worker of call-1 ran")),
        "{said:#?}"
    );
    let words = whole.refused("One more.");
    assert!(words.contains("budget"), "{words}");
    whole.ends(&session);
}

/// The budget of the project leaves two dollars, and the harness of the session is told so. The turn that
/// spends more is its last one: a prompt is refused in words that say why, after a restart of the daemon as
/// well. The session has not failed, and it runs until the person ends it.
#[test]
fn a_session_stops_at_what_its_budget_left_it() {
    let mut whole = Whole::steered("launched-whole-cap");
    whole.stops();
    whole.routes("enforce", 2);
    whole.starts();
    let request = |output| {
        Step::Request(Usage {
            input: 100,
            cache_read: 0,
            cache_write: 0,
            output,
            takes_ms: 10,
            model: None,
        })
    };
    // The fake harness takes ten micro-dollars for a token, so the second request costs two and a half dollars.
    let mut steps = vec![request(100)];
    steps.extend(turn());
    steps.push(request(250_000));
    steps.extend(turn());
    steps.extend(turn());
    let session = whole.launch("Write the story.", steps);
    let told = whole.kit.reached().join("\n");
    assert!(
        told.contains("--max-budget-usd") && told.contains("2.000000"),
        "{told}"
    );
    whole.finishes(&session, 1);
    whole.within("the session waits", || whole.state(&session) == "idle");
    whole.done(&["steer", "prompt", &session, "Write it to its end."]);
    whole.takes(&session, "Write it to its end.", 2);
    whole.finishes(&session, 2);
    let stream = whole.stream(&session);
    let result = stream.iter().rfind(|line| line["type"] == "result");
    let result = result.expect("the turn has ended");
    assert_eq!(result["subtype"], "error_max_budget_usd", "{result}");
    whole.within("the daemon says it", || {
        whole.said().contains("has spent what its budget left it")
    });
    for again in [false, true] {
        if again {
            whole.stops();
            whole.starts();
        }
        let ran = whole.hive(&["steer", "prompt", &session, "Go on."]);
        let words = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_ne!(ran.status.code(), Some(0), "{words}");
        assert!(
            words.contains("has spent what its budget left it"),
            "{words}"
        );
        assert!(
            !whole.read(&session, "Go on."),
            "it is not given to the harness"
        );
    }
    assert_eq!(whole.count(&session, "session.prompted"), 1);
    assert_eq!(
        whole.count(&session, "session.ended"),
        0,
        "it has not failed"
    );
    whole.ends(&session);
}

/// While the router only advises, a launch under a budget goes, its harness is told where to stop, and Hive
/// says in one sentence what the budget does not hold there. Under one that is used up nothing is launched.
#[test]
fn while_the_router_only_advises_a_launch_says_what_its_budget_does_not_hold() {
    let mut whole = Whole::steered("launched-whole-advise");
    whole.stops();
    whole.routes("advise", 2);
    whole.starts();
    let session = whole.launch("Count the jars.", turn().to_vec());
    whole.within("the daemon says what the budget does not hold", || {
        let said = whole.said();
        said.contains("The router only advises") && !said.contains("No budget holds this session")
    });
    let told = whole.kit.reached().join("\n");
    assert!(told.contains("2.000000"), "{told}");
    whole.ends(&session);
    whole.stops();
    whole.routes("advise", 0);
    whole.starts();
    let words = whole.refused("One more.");
    assert!(words.contains("budget"), "{words}");
}

/// While the router only watches, no budget is asked. A launch under one is refused then, in words that name
/// the budget and what makes it hold, and one without a budget goes, and Hive says that nothing holds it.
#[test]
fn while_the_router_only_watches_nothing_is_launched_under_a_budget() {
    let mut whole = Whole::steered("launched-whole-shadow");
    whole.stops();
    whole.project("\n[limits]\nbudget_per_day_usd = 2\n");
    whole.starts();
    let words = whole.refused("Count the jars.");
    for part in ["budget", "[router]", "level = \""] {
        assert!(words.contains(part), "{part}: {words}");
    }
    whole.stops();
    whole.project("");
    whole.starts();
    let session = whole.launch("Count the jars.", turn().to_vec());
    whole.within("the daemon says that nothing holds it", || {
        whole.said().contains("No budget holds this session")
    });
    let told = whole.kit.reached().join("\n");
    assert!(!told.contains("--max-budget-usd"), "{told}");
    whole.ends(&session);
}

/// The project of a repository, which no file of the home names.
const TILL: &str = "019af463-8f9b-7001-8203-04050607080c";

/// The project file of a repository alone declares the folder, and no session was in it before. The command launches
/// there all the same, under the limits of that file, and the daemon knows the repository from then on. A launch that
/// is refused leaves nothing of it, neither with the daemon nor in the home.
#[test]
fn a_launch_is_the_first_session_in_a_repository() {
    let mut whole = Whole::steered("launched-whole-first");
    whole.stops();
    std::fs::remove_file(below(&whole.home(), "projects/shop/project.toml")).expect("the file");
    for folder in [".git", ".hive"] {
        std::fs::create_dir_all(whole.shop().join(folder)).expect("a folder of the repository");
    }
    let head = below(&whole.shop(), ".git/HEAD");
    std::fs::write(head, "ref: refs/heads/main\n").expect("the head of the repository");
    let limits = "[limits]\nbudget_per_day_usd = 2\n";
    let text = format!("id = \"{TILL}\"\nname = \"till\"\n\n{limits}");
    std::fs::write(below(&whole.shop(), ".hive/project.toml"), text).expect("the project's file");
    whole.starts();
    let is_known = |whole: &Whole| {
        let page = whole.asked("/v1/projects").expect("the projects");
        page.to_string().contains(TILL)
    };
    let left = |whole: &Whole| {
        let left = std::fs::read_dir(whole.home().join("launch-folders"));
        left.map_or(0, Iterator::count)
    };
    // The router only watches, so a launch under a budget is refused, and that budget stands in the repository alone.
    let words = whole.refused("Count the jars.");
    for part in ["budget", "[router]", "level = \""] {
        assert!(words.contains(part), "{part}: {words}");
    }
    assert!(!is_known(&whole), "what is refused leaves nothing");
    assert_eq!(left(&whole), 0);
    whole.stops();
    let rules = whole.home().join("rules.toml");
    std::fs::write(rules, "[router]\nlevel = \"enforce\"\n").expect("the file of the rules");
    whole.starts();
    assert!(!is_known(&whole), "no session was there");
    let session = whole.launch("Count the jars.", turn().to_vec());
    let told = whole.kit.reached().join("\n");
    assert!(
        told.contains("2.000000"),
        "the budget of the repository: {told}"
    );
    // The list of the projects is made anew by the next scan of the files.
    whole.within("the project is listed", || is_known(&whole));
    assert_eq!(left(&whole), 0);
    // The record of the run names the file by which its launch was placed, of the first launch there as of the next one.
    let version = |session: &str| {
        let events = whole.events(session);
        let run = events[0]["run"].as_str().expect("the run").to_owned();
        let page = whole.asked(&format!("/v1/events?run={run}&limit=1000"));
        let page = page.expect("the events of the run");
        let items = page["items"].as_array().expect("events").iter();
        let defined = items.map(|item| &item["event"]);
        let mut defined = defined.filter(|event| event["kind"] == "run.defined");
        let defined = defined.next().expect("the definitions of the run");
        let of_the_file = defined["data"]["definitions"]
            .as_array()
            .expect("definitions")
            .iter()
            .find(|one| one["kind"] == "project" && one["origin"]["project"] == TILL);
        let of_the_file = of_the_file.unwrap_or_else(|| panic!("the file is not named: {defined}"));
        of_the_file["version"]
            .as_str()
            .expect("a version")
            .to_owned()
    };
    let first = version(&session);
    whole.ends(&session);
    let text = format!("id = \"{TILL}\"\nname = \"jars\"\n\n{limits}");
    std::fs::write(below(&whole.shop(), ".hive/project.toml"), text).expect("the project's file");
    whole.within("the changed file is read", || {
        let page = whole.asked("/v1/projects").expect("the projects");
        page.to_string().contains("\"jars\"")
    });
    let session = whole.launch("Count the lids.", turn().to_vec());
    assert_ne!(version(&session), first, "the file changed in between");
    whole.ends(&session);
}

/// Two invented subscriptions of one provider, in the order of the person.
const FIRST: &str = "019af463-8f9b-7003-8203-040506070811";
const SECOND: &str = "019af463-8f9b-7003-8203-040506070812";

/// One account of the accounts file, with its one profile.
fn listed(id: &str, name: &str, kind: &str, folder: &str) -> String {
    format!(
        "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"{kind}\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"{folder}\"\n\n"
    )
}

/// The person lists two subscriptions, each with a profile of its own, and the harness says that the first one is used
/// up. No session starts on the second one before the person said yes: the command is refused each time, with words
/// that say why, and the inbox asks once. After the yes the next launch runs there, and so does one of the next daemon.
#[test]
fn no_session_starts_on_another_subscription_before_the_person_said_yes() {
    let mut whole = Whole::steered("launched-order");
    let second = below(whole.root.folder(), "user/.claude-second");
    std::fs::create_dir_all(&second).expect("the folder of the second profile");
    let second = second.to_str().expect("a path").to_owned();
    whole.done(&["setup", "claude", "--config-dir", &second]);
    whole.notes_profiles();
    let orchard = listed(FIRST, "orchard", "subscription", "~/.claude");
    let meadow = listed(SECOND, "meadow", "subscription", "~/.claude-second");
    whole.lists(&(orchard + &meadow), "meadow");

    let in_an_hour = SystemClock.now().unix_millis() + 3_600_000 - STARTS_MS;
    let used_up = Step::Limit {
        window: "five_hour".into(),
        used_percent: 98,
        resets_at_ms: u64::try_from(in_an_hour).expect("the scripts start in the past"),
    };
    let mut steps = vec![used_up];
    steps.extend(turn());
    let first = whole.launch_in(".claude", "Count the pears.", steps);
    whole.within("the daemon knows that the first account is used up", || {
        let page = whole.asked("/v1/accounts").unwrap_or_default();
        page.to_string().contains("980000")
    });

    let asks = || {
        let inbox = whole.asked("/v1/inbox").unwrap_or_default();
        let items = inbox["items"].as_array().cloned().unwrap_or_default();
        let of_the_order = |item: &Value| item.to_string().contains(SECOND);
        (items.into_iter().filter(of_the_order)).collect::<Vec<Value>>()
    };
    for brief in ["Count the plums.", "Count the figs."] {
        let words = whole.refused(brief);
        for says in [
            "the account orchard is used up",
            "without your yes",
            "hive inbox",
        ] {
            assert!(words.contains(says), "{says}: {words}");
        }
        assert!(
            !words.contains("accounts.toml"),
            "the list names it: {words}"
        );
        whole.within("the inbox asks", || !asks().is_empty());
        assert_eq!(asks().len(), 1, "it asks once: {:?}", asks());
    }

    let item = asks()[0]["item"]
        .as_str()
        .expect("the id of the item")
        .to_owned();
    let target = format!("/v1/inbox/{item}/answer");
    whole.commands(&whole.token(), &target, &json!({ "choice": 0 }));
    let next = whole.launch_in(".claude-second", "Count the quinces.", turn().to_vec());

    // The next daemon goes by the order from its start, and the yes holds.
    whole.stops();
    whole.starts();
    let last = whole.launch_in(".claude-second", "Count the apples.", turn().to_vec());
    for session in [first, next, last] {
        whole.ends(&session);
    }
}

/// An account on which no session can start here is passed over, whatever stands in its way, and the session runs in
/// the profile of the next one. Where the accounts file does not read as the daemon starts, Hive knows no order of the
/// person, so it launches nothing and names the file, and no session runs on a profile that the list may leave out.
#[test]
fn a_launch_passes_over_an_account_that_cannot_start_and_refuses_under_a_list_that_does_not_read() {
    let mut whole = Whole::steered("launched-passes");
    std::fs::create_dir_all(below(whole.root.folder(), "user/.claude-second")).expect("a folder");
    whole.notes_profiles();
    let orchard = listed(FIRST, "orchard", "subscription", "~/.claude");
    for (name, kind, folder) in [
        ("paid", "api", "~/.claude-second"),
        ("bare", "subscription", "~/.claude-second"),
        ("gone", "subscription", "~/.claude-gone"),
    ] {
        whole.lists(&(listed(SECOND, name, kind, folder) + &orchard), name);
        let session = whole.launch_in(".claude", &format!("Count the {name}."), turn().to_vec());
        whole.ends(&session);
    }

    whole.stops();
    let file = whole.home().join("accounts.toml");
    std::fs::write(file, format!("{orchard}\nnonsense = = 1\n")).expect("the accounts file");
    whole.starts();
    let words = whole.refused("Count the figs.");
    assert!(words.contains("accounts.toml"), "{words}");
}

/// Of each account on which no session can start, whatever the project is, `hive accounts` says why, `hive steer launch` says
/// the same and launches nothing, and the daemon refuses the launch that is sent to it past the command. Of an account
/// that takes a launch the list says nothing. So whoever adds a reason to one of the three adds its row here.
#[test]
fn hive_accounts_says_of_each_account_what_its_launch_says_and_the_daemon_does() {
    let whole = Whole::steered("launched-beside");
    whole.keeps_in_full();
    let profile = |name: &str| below(whole.root.folder(), &format!("user/.claude-{name}"));
    for name in ["off", "stripped", "keyless", "elsewhere", "unheld"] {
        std::fs::create_dir_all(profile(name)).expect("a folder");
        let profile = profile(name).display().to_string();
        whole.done(&["setup", "claude", "--config-dir", &profile]);
    }
    std::fs::create_dir_all(profile("bare")).expect("a folder that nobody set up");
    let writes = |name: &str, file: &str, text: &str| {
        std::fs::write(profile(name).join(file), text).expect("a file of the profile");
    };
    writes(
        "off",
        "remote-settings.json",
        "{ \"disableAllHooks\": true }",
    );
    writes("stripped", "settings.json", "{}");

    let says = || {
        let page = whole.done(&["accounts", "--json"]);
        let page: Value = serde_json::from_str(&page).expect("the page");
        page["no_session_on"].clone()
    };
    let orchard = listed(FIRST, "orchard", "subscription", "~/.claude");
    whole.lists(&orchard, "orchard");
    assert_eq!(says(), Value::Null);
    let session = whole.launch("Count the pears.", turn().to_vec());
    let view = whole.asked(&format!("/v1/sessions/{session}"));
    let view = view.expect("the session of the launch");
    let workspace = &view["item"]["session"]["placement"]["workspace"];
    whole.ends(&session);

    let own = |name: &str, kind: &str| listed(SECOND, name, kind, &format!("~/.claude-{name}"));
    let with_key = |text: String| {
        let key = format!("kind = \"api\"\nkey = \"{HANDLE}\"\n");
        text.replace("kind = \"api\"\n", &key)
    };
    let codex = own("codex", "subscription").replace("claude-code", "codex");
    let elsewhere = own("elsewhere", "api").replace("\"anthropic\"", "\"openai\"");
    for (name, text) in [
        ("codex", codex),
        ("gone", own("gone", "subscription")),
        ("bare", own("bare", "subscription")),
        ("off", own("off", "subscription")),
        ("stripped", own("stripped", "subscription")),
        ("keyless", own("keyless", "api")),
        ("elsewhere", with_key(elsewhere)),
        ("unheld", with_key(own("unheld", "api"))),
    ] {
        whole.lists(&text, name);
        let listed = says();
        assert_eq!(listed[0]["account"], name, "{listed}");
        let why = listed[0]["why"].as_str().expect("a reason");
        let words = whole.refused(&format!("Count the {name}."));
        assert!(words.contains(why), "{name}: {why}: {words}");

        let before = whole.started();
        let id = draw(&SystemClock, &SystemEntropy).expect("an id").uuid();
        let launch = json!({
            "project": SHOP,
            "run": null,
            "role": null,
            "brief": "Count the plums.",
            "workspace": workspace,
        });
        let (status, said) = whole.sends(&id.to_string(), "/v1/sessions", &launch.to_string());
        assert_ne!(status, 202, "{name}: {said}");
        assert_eq!(said["error"], "command_refused", "{name}: {said}");
        assert_eq!(whole.started(), before, "{name}");
    }
}

/// The account of the test that pays by an API key, and the handle under which the person stored the key.
const PAID: &str = "019af463-8f9b-7003-8203-040506070813";
const HANDLE: &str = "vault:shop/orchard";

/// Every file below `folder` with its bytes, without the folders `but`. What is neither a file nor a folder, as the
/// socket of a keeper, holds nothing.
fn files(folder: &Path, but: &[PathBuf]) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder of the test") {
            let entry = entry.expect("an entry");
            let (path, kind) = (entry.path(), entry.file_type().expect("its kind"));
            if kind.is_dir() && !but.contains(&path) {
                folders.push(path);
            } else if kind.is_file() {
                let bytes = std::fs::read(&path).expect("a file of the test");
                files.push((path, bytes));
            }
        }
    }
    files
}

/// Whether `bytes` hold `text`. A page without the first byte of it is passed over at once, as most of a memory is.
fn holds(bytes: &[u8], text: &[u8]) -> bool {
    const PAGE: usize = 4096;
    let first = text.first().expect("a text");
    let pages = bytes.chunks(PAGE).enumerate();
    let mut pages = pages.filter(|(_, page)| page.contains(first));
    pages.any(|(n, page)| {
        let from = &bytes[n * PAGE..];
        (0..page.len()).any(|at| page[at] == *first && from[at..].starts_with(text))
    })
}

/// What of `forms` the bytes hold, by the name of each form.
fn held(bytes: &[u8], forms: &[(&'static str, Vec<u8>)]) -> Vec<&'static str> {
    let held = forms.iter().filter(|(_, form)| holds(bytes, form));
    held.map(|(name, _)| *name).collect()
}

/// The memory of the process `id` that it may write, which a core file of it would hold.
#[cfg(target_os = "linux")]
fn memory(id: u32) -> Vec<u8> {
    use std::io::{Seek as _, SeekFrom};

    let maps = std::fs::read_to_string(format!("/proc/{id}/maps")).expect("the ranges");
    let mut memory = std::fs::File::open(format!("/proc/{id}/mem")).expect("the memory");
    let mut all = Vec::new();
    for range in maps.lines().filter(|range| range.contains(" rw")) {
        let (from, rest) = range.split_once('-').expect("a range");
        let to = rest.split(' ').next().expect("its end");
        let at = |text| u64::from_str_radix(text, 16).expect("an address");
        let mut bytes = vec![0; usize::try_from(at(to) - at(from)).expect("a length")];
        memory.seek(SeekFrom::Start(at(from))).expect("a place");
        // A range may go while it is read.
        if memory.read_exact(&mut bytes).is_ok() {
            all.extend(bytes);
        }
    }
    all
}

/// The person lists one account, which pays by an API key, and stored that key in the vault. Without a budget of that
/// account nothing starts, and the vault is not asked. With one the session starts, the harness says that it pays by the
/// key of its variable, and the use is in the log before the start. A tool of the session then prints the key. It is
/// found in no file of the home or of the profile, in no answer of the API, in no words of a process and, on Linux, not
/// in the memory of the daemon: in place of it stands the handle.
///
/// The log has the harness's own id of the session, by which the harness names the file of the conversation: where Hive
/// cannot count, the refusal of the next launch sends the person to that file.
#[test]
fn a_session_on_an_api_account_gets_the_key_of_the_vault_and_nothing_keeps_it() {
    let invented: String = (0..12_u32)
        .map(|at| format!("{:04x}", at * 2_749 + 7_919))
        .collect();
    let value = format!("sk-ant-{invented}");
    let mut forms = forms_of(value.as_bytes());
    forms.push((
        "its last signs",
        value.as_bytes()[value.len() - 12..].to_vec(),
    ));
    let mut whole = Whole::steered("launched-key");
    let home = whole.home();
    whole.keeps_in_full();
    whole.stores(HANDLE, &value);
    let lists = |budget: &str| {
        let text = format!(
            "[[account]]\nid = \"{PAID}\"\nname = \"orchard\"\nprovider = \"anthropic\"\nkind = \"api\"\nkey = \"{HANDLE}\"\n{budget}\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n"
        );
        std::fs::write(home.join("accounts.toml"), text).expect("the accounts file");
    };
    let used = |whole: &Whole| {
        let page = whole.asked("/v1/events?kind=secret.used&limit=100");
        let page = page.expect("the uses of the vault");
        page["items"].as_array().cloned().expect("a page")
    };
    std::fs::write(home.join("rules.toml"), "[router]\nlevel = \"enforce\"\n").expect("the rules");
    lists("");
    whole.stops();
    whole.starts();
    let words = whole.refused("Count the pears.");
    for says in ["orchard", "pays by an API key", "budget_per_day_usd"] {
        assert!(words.contains(says), "{says}: {words}");
    }
    assert!(used(&whole).is_empty(), "the vault is not asked");

    lists("budget_per_day_usd = 5\n");
    whole.stops();
    whole.starts();
    let mut steps = vec![Step::Tool {
        id: "prints".into(),
        name: "Bash".into(),
        input: "{\"command\":\"print the variables\"}".into(),
        takes_ms: 10,
        ends: ToolEnd::Result {
            text: format!("the key is {value}"),
        },
    }];
    steps.extend(turn());
    let session = whole.launch("Count the plums.", steps);
    whole.finishes(&session, 1);
    let stream = whole.stream(&session);
    let source = |line: &Value| line["apiKeySource"].as_str().map(str::to_owned);
    let source = stream.iter().find_map(source);
    assert_eq!(source.as_deref(), Some("ANTHROPIC_API_KEY"), "{stream:?}");
    let told = whole.kit.reached().join("\n");
    assert!(told.contains("--max-budget-usd"), "{told}");
    let uses = used(&whole);
    assert_eq!(uses.len(), 1, "{uses:?}");
    assert_eq!(uses[0]["event"]["session"], session.as_str());
    let data = json!({"handle": HANDLE, "delivery": "environment", "answered": null});
    assert_eq!(uses[0]["event"]["data"], data);
    let events = whole.events(&session);
    let kind = |kind: &str| events.iter().position(|event| event["kind"] == kind);
    let (use_of_it, start) = (kind("secret.used"), kind("session.started"));
    assert!(use_of_it.is_some() && use_of_it < start, "{events:?}");

    // What the tool printed is kept with the handle in place of the key.
    let printed = |line: &Value| line.to_string().contains(&format!("the key is {HANDLE}"));
    assert!(stream.iter().any(printed), "{stream:?}");
    let run = events[0]["run"].as_str().expect("the run");
    let agent = events[0]["agent"].as_str().expect("the agent");
    let mut answers = 0;
    for route in ROUTES {
        if !matches!((route.method, route.answer), (Method::Get, Answer::Json(_))) {
            continue;
        }
        let of_it = (route.path.replace("{session}", &session))
            .replace("{run}", run)
            .replace("{agent}", agent)
            .replace("{handle}", &HANDLE.replace('/', "%2F"));
        let Some(said) = whole.asked(&of_it) else {
            continue;
        };
        let held = held(said.to_string().as_bytes(), &forms);
        assert!(held.is_empty(), "{of_it} gives the key: {held:?}");
        answers += 1;
    }
    assert!(answers > 15, "{answers} routes answered");
    let running = whole.running();
    let own = start.and_then(|at| events[at]["data"]["harness_id"].as_str());
    let own = own.expect("the log has the id that the harness gives the session");
    let runs_by_it = |words: &String| words.contains("--session-id") && words.contains(own);
    assert!(running.iter().any(runs_by_it), "{own}: {running:?}");
    let file = whole.transcript(&session);
    let file = file.file_name().and_then(|name| name.to_str());
    assert_eq!(file, Some(format!("{own}.jsonl").as_str()));
    for words in running.iter().chain(&whole.kit.reached()) {
        assert_eq!(held(words.as_bytes(), &forms), [""; 0], "{words}");
    }
    // A core file of the daemon would hold this memory. The end of the key is looked for, since what is let go may have
    // its first bytes written over.
    #[cfg(target_os = "linux")]
    {
        let daemon = whole.daemon.as_ref().expect("the daemon runs").id();
        let memory = memory(daemon);
        assert!(holds(&memory, HANDLE.as_bytes()), "its memory is read");
        let end = &value.as_bytes()[value.len() - 24..];
        assert!(!holds(&memory, end), "the daemon holds the key");
    }

    whole.ends(&session);
    whole.stops();
    // The kit holds the script with what the tool prints, and the folder of the programs holds the harness alone.
    let but = [
        whole.kit.folder().to_owned(),
        whole.root.folder().join("bin"),
    ];
    let kept = files(whole.root.folder(), &but);
    assert!(kept.iter().any(|(path, _)| path.ends_with(STREAM)));
    for (path, bytes) in &kept {
        assert_eq!(held(bytes, &forms), [""; 0], "{}", path.display());
    }
    let script = files(&but[0], &[]);
    let is_seen = script
        .iter()
        .any(|(_, bytes)| holds(bytes, value.as_bytes()));
    assert!(is_seen, "the search finds the key where it stands");
}

/// What the person still has to do in a home that lists one API account and nothing more, by the words in which a
/// refusal asks for it.
#[derive(Clone, Copy, Debug)]
enum Missing {
    Profile,
    OneHome,
    Key,
    Budget,
    Level,
}

/// A home as the nightly canary makes its own (`tools/canary`): the repository and the home both declare the project,
/// one API account is listed with the handle of its key and nothing else, and nobody sits at a terminal. Each refusal
/// asks for one thing more: a profile of the account, the project in the home alone, its key in the vault, its budget of
/// a day and a level of the router. Once these five stand, the session is placed on the account of the list and pays by
/// its key.
#[test]
fn a_home_with_one_api_account_is_told_what_is_missing_until_a_session_stands_on_it() {
    let mut whole = Whole::steered("launched-alone");
    whole.keeps_in_full();
    std::fs::create_dir_all(whole.shop().join(".hive")).expect("a folder of the repository");
    let text = format!("id = \"{SHOP}\"\nname = \"shop\"\n");
    std::fs::write(below(&whole.shop(), ".hive/project.toml"), text).expect("the project's file");
    let home = whole.home();
    let (mut budget, mut profile) = (String::new(), String::new());
    let lists = |budget: &str, profile: &str| {
        let text = format!(
            "[[account]]\nid = \"{PAID}\"\nname = \"orchard\"\nprovider = \"anthropic\"\nkind = \"api\"\nkey = \"{HANDLE}\"\n{budget}\n{profile}"
        );
        std::fs::write(home.join("accounts.toml"), text).expect("the accounts file");
    };
    lists("", "");
    let mut missing = vec![
        (
            "No account of your list has a profile of Claude Code here",
            Missing::Profile,
        ),
        ("never in both", Missing::OneHome),
        ("holds no handle", Missing::Key),
        ("Write budget_per_day_usd =", Missing::Budget),
        ("write a line [router]", Missing::Level),
    ];
    loop {
        whole.stops();
        whole.starts();
        if missing.is_empty() {
            break;
        }
        let words = whole.refused("Count the pears.");
        let at = missing.iter().position(|(says, _)| words.contains(says));
        let at = at.unwrap_or_else(|| panic!("{words} asks for none of {missing:?}"));
        match missing.remove(at).1 {
            Missing::Profile => {
                let folder = below(whole.root.folder(), "user/.claude");
                let folder = folder.display().to_string().replace('\\', "/");
                profile = format!(
                    "  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = '{folder}'\n"
                );
            }
            Missing::OneHome => {
                let declared = below(&whole.shop(), ".hive/project.toml");
                std::fs::remove_file(declared).expect("the project's file goes");
            }
            Missing::Key => whole.stores(HANDLE, "sk-ant-invented-plum-5b1a90d2"),
            Missing::Budget => budget = "budget_per_day_usd = 1\n".to_owned(),
            Missing::Level => {
                std::fs::write(home.join("rules.toml"), "[router]\nlevel = \"advise\"\n")
                    .expect("the file of the rules");
            }
        }
        lists(&budget, &profile);
    }
    let session = whole.launch("Count the plums.", turn().to_vec());
    let events = whole.events(&session);
    let placed = events.iter().find(|one| one["kind"] == "placement.decided");
    let placed = placed.unwrap_or_else(|| panic!("the decision of the launch: {events:?}"));
    let on = json!({"kind": "listed", "account": PAID});
    assert_eq!(placed["data"]["placement"]["account"], on);
    let stream = whole.stream(&session);
    let pays = |line: &Value| line["apiKeySource"] == "ANTHROPIC_API_KEY";
    assert!(stream.iter().any(pays), "{stream:?}");
    whole.ends(&session);
}

/// With the setting steer off the daemon launches nothing, and the words name the setting. So a home is
/// never one step from a launch that the person did not turn on.
#[test]
fn nothing_is_launched_while_steer_is_off() {
    let whole = Whole::new("launched-whole-off");
    let shop = whole.shop().display().to_string();
    let ran = whole.hive(&["steer", "launch", &shop, "--brief", "Go on.", "--yes"]);
    let errors = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_ne!(ran.status.code(), Some(0), "{errors}");
    assert!(errors.contains("steer"), "{errors}");
    assert_eq!(whole.started(), 0, "{:#?}", whole.kit.reached());
    let client = Client::find(&whole.home()).expect("the daemon");
    let body = json!({ "project": SHOP, "run": null, "role": null, "brief": "Go on." });
    let commanded = client.command("/v1/sessions", body.to_string().as_bytes(), WAIT);
    let refused = matches!(commanded, Ok(Commanded::Refused(_)));
    assert!(refused, "the door refuses it as well");
}

/// One model request of the fake harness.
fn request() -> Step {
    Step::Request(Usage {
        input: 100,
        cache_read: 0,
        cache_write: 0,
        output: 10,
        takes_ms: 10,
        model: None,
    })
}

/// A turn of a chat: an answer, its end, and the wait for the next prompt.
fn says() -> Vec<Step> {
    vec![request(), Step::Stop, Step::Await(Awaited::FollowUp)]
}

/// A call that waits for the word of the person and then runs.
fn asks_for(id: &str, tool: &str, input: &str) -> Vec<Step> {
    vec![
        Step::Permission {
            id: id.into(),
            tool: tool.into(),
            input: input.into(),
        },
        Step::Await(Awaited::Answer),
        Step::Tool {
            id: id.into(),
            name: tool.into(),
            input: input.into(),
            takes_ms: 10,
            ends: ToolEnd::Result {
                text: format!("done {id}"),
            },
        },
    ]
}

/// The input of a question of the session, with two choices.
const ASKED: &str = r#"{"questions":[{"question":"Which basket?","header":"Basket","options":[{"label":"Red","description":"The large one"},{"label":"Green","description":"The small one"}],"multiSelect":false}]}"#;

/// Whose credential the person chats with: the token, as the command line and the terminal UI, or that of a page
/// of the web UI.
fn credentials(whole: &Whole) -> [(&'static str, String); 2] {
    [("the token", whole.token()), ("a page", whole.page())]
}

/// The words with which a prompt is refused that would begin the conversation anew.
const ANEW: &str =
    "Hive does not follow a session through /clear yet. Start a new session instead.";

/// The person starts a session, reads its reply as a whole message, writes to it and reads the next, on the
/// command line, with the token and with the credential of a page, and ends it.
#[test]
fn a_chat_goes_on_from_prompt_to_reply() {
    let whole = Whole::chats("chat-replies");
    let session = whole.launch(
        "Count the apples.",
        [says(), says(), says(), says()].concat(),
    );
    whole.writes(&session, "user", "Count the apples.");
    whole.answers_with(
        &session,
        "Twelve apples lie in the **first** basket.",
        (1, 1),
    );
    let credentials = credentials(&whole);
    for (_, bearer) in &credentials {
        whole.reads(
            bearer,
            &session,
            "agent",
            "Twelve apples lie in the **first** basket.",
        );
    }
    let printed = whole.done(&["transcript", &session]);
    assert!(
        printed.contains("Twelve apples lie"),
        "hive transcript: {printed}"
    );

    whole.done(&["steer", "prompt", &session, "Now the pears."]);
    whole.replies(&session, "Now the pears.", "Seven pears.", (2, 2));
    // `/clear` would take the session to an id that nobody here follows: it is refused in words, and the session
    // goes on as if it had not been sent.
    let folder = whole.folder(&session);
    let ran = whole.hive(&["steer", "prompt", &session, "/clear"]);
    let words = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(!ran.status.success(), "hive steer prompt /clear is refused");
    assert!(words.contains(ANEW), "hive steer prompt /clear: {words}");
    for (which, bearer) in &credentials {
        let id = draw(&SystemClock, &SystemEntropy)
            .expect("an id")
            .uuid()
            .to_string();
        let target = format!("/v1/sessions/{session}/prompt");
        let body = json!({ "text": "/clear" }).to_string();
        let (status, said) = whole.sends_by(bearer, ("POST", &target), Some(&id), &body);
        assert_eq!(status, 422, "/clear by {which}: {said}");
        assert!(said.to_string().contains(ANEW), "/clear by {which}: {said}");
    }
    assert_eq!(whole.state(&session), "idle", "the session waits as before");
    for (n, (which, bearer)) in (3..).zip(&credentials) {
        let (asked, said) = (
            format!("Count again, by {which}."),
            format!("Again, for {which}."),
        );
        whole.commands(
            bearer,
            &format!("/v1/sessions/{session}/prompt"),
            &json!({ "text": asked }),
        );
        whole.replies(&session, &asked, &said, (n, n));
        for (_, bearer) in &credentials {
            whole.reads(bearer, &session, "agent", &said);
            whole.reads(bearer, &session, "person", &asked);
        }
    }
    let sent = whole
        .stream(&session)
        .iter()
        .any(|line| line.to_string().contains("/clear"));
    assert!(!sent, "no /clear went into the session");
    assert_eq!(
        whole.folder(&session),
        folder,
        "it is the session of before"
    );
    whole.ends(&session);
}

/// The person allows one call and refuses another, on the command line and with either credential.
#[test]
fn a_permission_in_a_chat_is_answered_from_each_surface() {
    let whole = Whole::chats("chat-permission");
    let calls = ["git status", "git add one", "git add two", "git add three"];
    let ids = ["call-1", "call-2", "call-3", "call-4"];
    let mut steps: Vec<Step> = (ids.iter().zip(calls))
        .flat_map(|(id, call)| asks_for(id, "Bash", call))
        .collect();
    steps.extend(says());
    let session = whole.launch("Show me the state.", steps);
    let ran = |id: &str| {
        let done = format!("done {id}");
        whole.within(&format!("the call {id} ran"), || {
            whole
                .stream(&session)
                .iter()
                .any(|line| line.to_string().contains(&done))
        });
    };
    let item = whole.asks(&session, (1, ids[0]), calls[0]);
    let id = item["item"]
        .as_str()
        .expect("the id of the item")
        .to_owned();
    whole.done(&["answer", &id, "yes", "--yes"]);
    ran(ids[0]);
    let mut n = 1;
    for (which, bearer) in credentials(&whole) {
        let item = whole.asks(&session, (1, ids[n]), calls[n]);
        assert_eq!(
            item["said"]["options"][0]["text"]["text"], "allow",
            "{which}: {item}"
        );
        let id = item["item"]
            .as_str()
            .expect("the id of the item")
            .to_owned();
        let yes = json!({ "choice": 0, "text": null, "seen": null });
        whole.commands(&bearer, &format!("/v1/inbox/{id}/answer"), &yes);
        ran(ids[n]);
        n += 1;
    }
    // A no is said to the session, and the call does not run.
    let item = whole.asks(&session, (1, ids[n]), calls[n]);
    let id = item["item"]
        .as_str()
        .expect("the id of the item")
        .to_owned();
    let no = json!({ "choice": 1, "text": null, "seen": null });
    whole.commands(&whole.token(), &format!("/v1/inbox/{id}/answer"), &no);
    whole.within("the turn ends", || {
        whole
            .stream(&session)
            .iter()
            .any(|line| line["type"] == "result")
    });
    let (refused, done) = (ids[n], format!("done {}", ids[n]));
    let lines = whole.stream(&session);
    let of_it = |words: &str| lines.iter().any(|line| line.to_string().contains(words));
    assert!(!of_it(&done), "the refused call {refused} ran: {lines:?}");
    let told = lines.iter().map(Value::to_string);
    let told = told.filter(|line| line.contains(refused) && line.contains("tool_result"));
    let told: Vec<String> = told.collect();
    assert!(
        told.iter()
            .any(|line| line.contains("the permission was denied")),
        "the session is told of the refusal: {told:?}"
    );
    whole.answers_with(&session, "It is clean.", (1, 1));
    whole.reads(&whole.token(), &session, "agent", "It is clean.");
    whole.ends(&session);
}

/// A session whose call the person allowed is at work from then on, and not only once the call ended: in the list
/// of the sessions, in the live stream, and with a daemon that was killed after the yes. The hook at the end of the call
/// writes no second decision. A question that is answered in words is a call that may run as well, and the session reads
/// the words.
#[test]
fn a_session_is_at_work_once_it_was_given_the_yes() {
    let mut whole = Whole::chats("chat-allowed");
    let (push, tag) = ("git push orchard", "git tag basket");
    let calls = [
        ("call-1", "Bash", push, push),
        ("call-2", "AskUserQuestion", ASKED, "Which basket?"),
        ("call-3", "Bash", tag, tag),
    ];
    let mut steps = Vec::new();
    for (id, tool, input, _) in calls {
        steps.extend(asks_for(id, tool, input));
    }
    steps.extend(says());
    let session = whole.launch("Pack the baskets.", steps);
    let decided = |whole: &Whole| -> Vec<Value> {
        let events = whole.events(&session).into_iter();
        events
            .filter(|event| event["kind"] == "permission.decided")
            .collect()
    };
    let listed = |whole: &Whole| {
        let page = whole.asked("/v1/sessions?limit=100").unwrap_or_default();
        let mut items = page["items"].as_array().cloned().unwrap_or_default();
        items.retain(|view| view["session"]["id"] == session.as_str());
        items.pop().unwrap_or_default()["state"].clone()
    };
    for (n, (id, tool, _, words)) in calls.into_iter().enumerate() {
        let item = whole.asks(&session, (1, id), words);
        whole.within("the session waits for the person", || {
            listed(&whole) == "waiting"
        });
        assert_eq!(decided(&whole).len(), n, "{id}");
        let live = whole.live();
        let said = (tool == "AskUserQuestion").then_some("Red, and by hand");
        let given = json!({ "choice": 0, "text": said, "seen": null });
        let item = item["item"].as_str().expect("the id of the item");
        whole.commands(&whole.token(), &format!("/v1/inbox/{item}/answer"), &given);

        // No hook of the call ran, so nothing but the keeper's word says that it was allowed.
        whole.within("the session is at work", || {
            listed(&whole) == "running" && whole.state(&session) == "running"
        });
        let of_it = |line: &String| line.contains("permission.decided") && line.contains(id);
        let line = live.map_while(Result::ok).find(of_it);
        assert!(line.is_some(), "the live stream says it: {id}");
        let after = decided(&whole);
        assert_eq!(after.len(), n + 1, "{id}: {after:?}");
        let event = after.last().expect("the decision");
        assert_eq!(event["source"], "launch_stream", "{event}");
        assert_eq!(
            (&event["data"]["tool"], &event["data"]["verdict"]),
            (&json!(tool), &json!("allow")),
            "{event}"
        );
        assert!(!event.to_string().contains("by hand"), "{event}");

        if let Some(said) = said {
            whole.within("the session reads the words", || {
                (whole.kit.reached().iter()).any(|line| line.contains(said))
            });
        }
        if id == "call-3" {
            whole.kills();
            whole.starts();
            whole.within("the session is at work still", || {
                listed(&whole) == "running"
            });
            assert_eq!(decided(&whole), after, "a daemon that starts again");
        }
        let more = json!({
            "tool_name": tool,
            "tool_input": {},
            "tool_use_id": id,
            "tool_response": {},
            "duration_ms": 10,
        });
        whole.hooks(&session, RAN, 1, more);
        whole.within("the call ended", || {
            whole.count(&session, "tool.finished") == n + 1
        });
        assert_eq!(decided(&whole), after, "the end of the call {id}");
        assert_eq!(listed(&whole), "running", "after the call {id}");
    }
    whole.answers_with(&session, "Packed.", (1, 1));
    whole.ends(&session);
}

/// A worker in the background asks for a permission, and the turn of the main thread ends before the person answers,
/// once and twice. The item stays in the inbox, and the yes reaches the call, which runs. Claude Code names the
/// worker on its stream too, and the fake harness does not, so the hook of the call alone says here that a worker
/// makes it.
#[test]
fn what_a_worker_in_the_background_asks_is_answered_after_the_turn_ended() {
    let whole = Whole::steered("launched-worker");
    let worker = json!({ "agent_id": "a1b2c3d4", "agent_type": "Explore" });
    let calls = [("call-1", "git push orchard"), ("call-2", "git tag basket")];
    let prompted = Step::Await(Awaited::FollowUp);
    let mut steps = Vec::new();
    for ((id, input), turns) in calls.into_iter().zip([1, 2]) {
        let mut asks = asks_for(id, "Bash", input);
        // Each turn ends once it took a prompt, so that the item is there before.
        let ends = [prompted.clone(), Step::Stop];
        asks.splice(1..1, ends.iter().cycle().take(2 * turns).cloned());
        steps.extend(asks);
        steps.push(prompted.clone());
    }
    let session = whole.launch("Pack the baskets.", steps);
    whole.hooks(&session, "SubagentStart", 1, worker.clone());
    let asks = |turn: usize| {
        let (id, input) = calls[turn - 1];
        whole.calls_by(&session, turn, id, &worker);
        let item = whole.asked_for(&session, input);
        whole.done(&["steer", "prompt", &session, "Mind the wet grass."]);
        whole.finishes(&session, turn);
        whole.within("its turn ended", || {
            whole.count(&session, "turn.ended") == turn && whole.state(&session) == "idle"
        });
        assert_eq!(whole.asked_for(&session, input)["item"], item["item"]);
        item
    };
    let item = asks(1);
    whole.allows(&session, &item, "call-1");

    whole.done(&["steer", "prompt", &session, "Now the tags."]);
    whole.takes(&session, "Now the tags.", 2);
    let item = asks(2);
    whole.done(&["steer", "prompt", &session, "And the labels."]);
    whole.takes(&session, "And the labels.", 3);
    whole.finishes(&session, 3);
    whole.within("its turn ended", || {
        whole.count(&session, "turn.ended") == 3 && whole.state(&session) == "idle"
    });
    whole.allows(&session, &item, "call-2");

    let events = whole.events(&session);
    let of = |kind: &str| -> Vec<&Value> {
        let of_it = events.iter().filter(|event| event["kind"] == kind);
        of_it.collect()
    };
    let asked = of("permission.requested");
    assert_eq!(asked.len(), 2, "{asked:?}");
    let main = &of("turn.started")[0]["agent"];
    for event in asked {
        assert_ne!(&event["agent"], main, "the worker asks: {event}");
    }
    whole.ends(&session);
}

/// Two calls of a session wait for the person at once. The yes to one leaves the session waiting for the other, and
/// it is at work once that one is answered too, by a yes or by a no. A no is kept as the refusal that the harness
/// tells, and never as a yes.
#[test]
fn a_session_with_two_calls_that_wait_is_at_work_once_both_are_answered() {
    let whole = Whole::chats("chat-two-calls");
    let calls = [("call-1", "git push one"), ("call-2", "git push two")];
    for (brief, last) in [("Push the baskets.", 0), ("Push the crates.", 1)] {
        let mut steps: Vec<Step> = (calls.iter())
            .map(|(id, input)| asks_for(id, "Bash", input).swap_remove(0))
            .collect();
        steps.extend([Awaited::Answer, Awaited::Answer, Awaited::FollowUp].map(Step::Await));
        let session = whole.launch(brief, steps);
        let items = calls.map(|(id, input)| whole.asks(&session, (1, id), input));
        let answers = |item: &Value, choice: u8| {
            let item = item["item"].as_str().expect("the id of the item");
            let given = json!({ "choice": choice, "text": null, "seen": null });
            whole.commands(&whole.token(), &format!("/v1/inbox/{item}/answer"), &given);
        };
        assert_eq!(whole.state(&session), "waiting", "it waits for both");
        answers(&items[0], 0);
        whole.within("the first may run", || {
            whole.count(&session, "permission.decided") == 1
        });
        assert_eq!(whole.state(&session), "waiting", "the other waits still");
        answers(&items[1], last);
        whole.within("the session is at work", || {
            whole.state(&session) == "running"
        });
        // It is at work from the answer on, and the decision of the second call comes behind that: as Hive keeps the
        // yes that arrived, or as the harness tells the refusal on the stream of the session.
        whole.within("both calls are decided", || {
            whole.count(&session, "permission.decided") == 2
        });
        let events = whole.events(&session);
        let decided: Vec<(&Value, &Value)> = (events.iter())
            .filter(|event| event["kind"] == "permission.decided")
            .map(|event| (&event["data"]["harness_id"], &event["data"]["verdict"]))
            .collect();
        let verdict = if last == 0 { "allow" } else { "deny" };
        let says = [("call-1", "allow"), ("call-2", verdict)];
        let says = says.map(|(call, verdict)| (Value::from(call), Value::from(verdict)));
        let says: Vec<(&Value, &Value)> = says.iter().map(|(call, said)| (call, said)).collect();
        assert_eq!(decided, says);
        assert_eq!(whole.state(&session), "running", "it is at work still");
        whole.ends(&session);
    }
}

/// The person answers a question of the session in words, which reach it as the answer, with either credential.
#[test]
fn a_question_in_a_chat_is_answered_in_words() {
    let whole = Whole::chats("chat-question");
    let mut steps = Vec::new();
    for id in ["ask-1", "ask-2"] {
        steps.extend(asks_for(id, "AskUserQuestion", ASKED));
    }
    steps.extend(says());
    let session = whole.launch("Pack the baskets.", steps);
    let ran = |id: &str| {
        let done = format!("done {id}");
        whole.within(&format!("the question {id} was answered"), || {
            whole
                .stream(&session)
                .iter()
                .any(|line| line.to_string().contains(&done))
        });
    };
    for ((which, bearer), id) in credentials(&whole).into_iter().zip(["ask-1", "ask-2"]) {
        let item = whole.asks(&session, (1, id), "Which basket?");
        assert_eq!(item["kind"]["kind"], "permission", "{which}: {item}");
        assert_eq!(
            item["said"]["options"][0]["text"]["text"], "answer",
            "{which}: {item}"
        );
        let answer = format!("/v1/inbox/{}/answer", item["item"].as_str().expect("an id"));
        let bare = json!({ "choice": 0, "text": null, "seen": null }).to_string();
        let sent = draw(&SystemClock, &SystemEntropy)
            .expect("an id")
            .uuid()
            .to_string();
        let (status, said) = whole.sends_by(&bearer, ("POST", &answer), Some(&sent), &bare);
        assert_eq!(status, 422, "{which}: an answer without words: {said}");
        whole.commands(
            &bearer,
            &answer,
            &json!({ "choice": 0, "text": "Red, and by hand", "seen": null }),
        );
        ran(id);
    }
    whole.answers_with(&session, "Packed.", (1, 1));
    whole.ends(&session);
}

/// The person interrupts a turn, on the command line and with either credential, and the session takes the next
/// prompt each time. Then they stop it with the credential of a page.
#[test]
fn a_chat_goes_on_after_an_interrupt_and_is_stopped() {
    let whole = Whole::chats("chat-interrupt");
    let broken = || {
        vec![
            Step::Await(Awaited::Interrupt),
            Step::Await(Awaited::FollowUp),
        ]
    };
    let steps = [broken(), says(), broken(), says(), broken(), says()].concat();
    let session = whole.launch("Count slowly to two hundred.", steps);
    whole.writes(&session, "user", "Count slowly to two hundred.");
    let interrupt = format!("/v1/sessions/{session}/interrupt");
    let credentials = credentials(&whole);
    let mut turn = 1;
    for by in 0..3 {
        whole.within("a turn runs", || whole.state(&session) == "running");
        let which = match by {
            0 => {
                whole.done(&["steer", "pause", &session]);
                "hive steer pause"
            }
            _ => {
                let (which, bearer) = &credentials[by - 1];
                whole.commands(bearer, &interrupt, &Value::Null);
                which
            }
        };
        // The session answers the interrupt on its stream, and Claude Code then says by its hook that the turn ended.
        whole.within(
            &format!("the interrupt by {which} reaches the session"),
            || {
                let lines = whole.stream(&session);
                lines
                    .iter()
                    .filter(|line| line["type"] == "control_response")
                    .count()
                    > by
            },
        );
        whole.fires(&session, INTERRUPTED, turn, "");
        whole.within(&format!("the interrupt by {which} ends the turn"), || {
            whole.state(&session) == "idle"
        });
        turn += 1;
        let asked = format!("Stop at {turn}, after {which}.");
        whole.done(&["steer", "prompt", &session, &asked]);
        whole.replies(&session, &asked, "Stopped.", (turn, by + 1));
        turn += 1;
        if by < 2 {
            whole.done(&["steer", "prompt", &session, "Count on."]);
            whole.takes(&session, "Count on.", turn);
        }
    }
    let harness = whole.harness(&session);
    let (_, page) = &credentials[1];
    whole.commands(page, &format!("/v1/sessions/{session}/stop"), &Value::Null);
    whole.within("the session ended", || whole.state(&session) == "ended");
    whole.within("its harness ended", || orphan::runs(harness) == Ok(false));
}

/// The cells that a terminal shows, as far as the terminal UI and the pseudo console of Windows draw them.
struct Cells {
    rows: Vec<Vec<char>>,
    at: (usize, usize),
    rest: Vec<u8>,
}

impl Cells {
    fn new(columns: u16, rows: u16) -> Self {
        Self {
            rows: vec![vec![' '; columns.into()]; rows.into()],
            at: (0, 0),
            rest: Vec::new(),
        }
    }

    /// Takes what the program wrote. What ends within a sequence or a letter waits for the rest of it.
    fn takes(&mut self, bytes: &[u8]) {
        self.rest.extend_from_slice(bytes);
        let whole = match std::str::from_utf8(&self.rest) {
            Ok(_) => self.rest.len(),
            Err(why) => why.valid_up_to(),
        };
        let text = String::from_utf8_lossy(&self.rest[..whole]).into_owned();
        let mut left = text.as_str();
        while let Some(first) = left.chars().next() {
            let after = &left[first.len_utf8()..];
            left = match first {
                '\u{1b}' => match self.sequence(after) {
                    Some(after) => after,
                    None => break,
                },
                _ => {
                    self.draws(first);
                    after
                }
            };
        }
        self.rest.drain(..whole - left.len());
    }

    fn draws(&mut self, one: char) {
        let (rows, columns) = (self.rows.len(), self.rows[0].len());
        let (row, column) = &mut self.at;
        match one {
            '\r' => *column = 0,
            '\n' => *row = (*row + 1).min(self.rows.len() - 1),
            '\u{8}' => *column = column.saturating_sub(1),
            one if one.is_control() => {}
            one => {
                // A row that is full goes on in the next one with the next letter, and not before.
                if *column >= columns {
                    (*row, *column) = ((*row + 1).min(rows - 1), 0);
                }
                self.rows[*row][*column] = one;
                *column += 1;
            }
        }
    }

    /// One sequence after its ESC: what stands after it, or nothing where it is not whole yet.
    fn sequence<'a>(&mut self, text: &'a str) -> Option<&'a str> {
        let kind = text.chars().next()?;
        let body = &text[kind.len_utf8()..];
        match kind {
            '[' => {
                let end = body.find(|one: char| ('@'..='~').contains(&one))?;
                let last = body[end..].chars().next()?;
                self.control(&body[..end], last);
                Some(&body[end + last.len_utf8()..])
            }
            // A title or a link: it ends with BEL or with ESC and a backslash.
            ']' | 'P' => match (body.find('\u{7}'), body.find("\u{1b}\\")) {
                (Some(bell), other) if other.is_none_or(|other| bell < other) => {
                    Some(&body[bell + 1..])
                }
                (_, Some(ends)) => Some(&body[ends + 2..]),
                _ => None,
            },
            '(' | ')' => body.chars().next().map(|one| &body[one.len_utf8()..]),
            _ => Some(body),
        }
    }

    fn control(&mut self, given: &str, last: char) {
        let of = |n: usize, other: usize| {
            let one = given.split(';').nth(n).and_then(|one| one.parse().ok());
            one.unwrap_or(other)
        };
        let (rows, columns) = (self.rows.len(), self.rows[0].len());
        let (row, column) = self.at;
        let wipe = |cells: &mut [char]| cells.fill(' ');
        match last {
            'H' | 'f' => self.at = (of(0, 1).max(1) - 1, of(1, 1).max(1) - 1),
            'A' => self.at.0 = row.saturating_sub(of(0, 1).max(1)),
            'B' => self.at.0 = row + of(0, 1).max(1),
            'C' => self.at.1 = column + of(0, 1).max(1),
            'D' => self.at.1 = column.min(columns - 1).saturating_sub(of(0, 1).max(1)),
            'G' => self.at.1 = of(0, 1).max(1) - 1,
            'd' => self.at.0 = of(0, 1).max(1) - 1,
            'X' => {
                let from = column.min(columns);
                let to = (from + of(0, 1).max(1)).min(columns);
                wipe(&mut self.rows[row][from..to]);
            }
            'K' => {
                let at = column.min(columns);
                match of(0, 0) {
                    0 => wipe(&mut self.rows[row][at..]),
                    1 => wipe(&mut self.rows[row][..at]),
                    _ => wipe(&mut self.rows[row]),
                }
            }
            'J' => {
                let from = if of(0, 0) == 0 { row } else { 0 };
                for one in &mut self.rows[from..] {
                    wipe(one);
                }
            }
            _ => {}
        }
        self.at.0 = self.at.0.min(rows - 1);
        if matches!(last, 'A'..='D' | 'G' | 'H' | 'd' | 'f') {
            self.at.1 = self.at.1.min(columns - 1);
        }
    }

    /// The rows as text.
    fn text(&self) -> String {
        let rows = self.rows.iter().map(|row| row.iter().collect::<String>());
        rows.map(|row| row.trim_end().to_owned() + "\n").collect()
    }

    /// The words in sight with one blank between two, so that a sentence is found over the end of a row.
    fn words(&self) -> String {
        let text = self.text();
        let words = text
            .split_whitespace()
            .filter(|word| !matches!(*word, "|" | ":" | "│"));
        words.collect::<Vec<_>>().join(" ")
    }
}

/// The pseudo console of Windows writes a full row and the next one with no line break between them.
#[test]
fn a_full_row_of_the_small_screen_goes_on_in_the_next() {
    let mut cells = Cells::new(4, 3);
    cells.takes(b"\x1b[H+--+|\x1b[2C||ab|");
    assert_eq!(cells.text(), "+--+\n|  |\n|ab|\n");
    cells.takes(b"\x1b[1;4H+\x1b[m\r\nx");
    assert_eq!(cells.text(), "+--+\nx  |\n|ab|\n");
}

/// `hive tui` in a pseudo-terminal, ended with the test.
struct Terminal {
    _master: Box<dyn portable_pty::MasterPty + Send>,
    writer: Box<dyn std::io::Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    output: mpsc::Receiver<Vec<u8>>,
    cells: Cells,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        eprintln!("the terminal showed last:\n{}", self.cells.text());
    }
}

impl Terminal {
    /// Longer than a panel rests before it takes a key, and than an Enter waits after a paste.
    const RESTS: Duration = Duration::from_millis(1100);

    fn starts(whole: &Whole) -> Self {
        Self::runs(whole, &["tui"])
    }

    /// The binary of this build with these words, as the person types them.
    fn runs(whole: &Whole, words: &[&str]) -> Self {
        let (columns, rows) = (140, 50);
        let size = portable_pty::PtySize {
            rows,
            cols: columns,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = portable_pty::native_pty_system()
            .openpty(size)
            .expect("a pseudo-terminal");
        let asked = whole.command(words);
        let mut command = hive_testkit::pty::command(asked.get_program());
        command.args(asked.get_args());
        command.cwd(whole.root.folder());
        for (name, value) in asked.get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            }
        }
        command.env("TERM", "xterm-256color");
        let child = pair.slave.spawn_command(command).expect("hive starts");
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().expect("its output");
        let writer = pair.master.take_writer().expect("its input");
        let (piece, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(n @ 1..) = reader.read(&mut buffer) {
                if piece.send(buffer[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            _master: pair.master,
            writer,
            child,
            output,
            cells: Cells::new(columns, rows),
        }
    }

    /// `hive tui` with the conversation open that holds `words`, by the key that a person presses for it.
    fn opens(whole: &Whole, words: &str) -> Self {
        let mut terminal = Self::starts(whole);
        terminal.reads("shop");
        terminal.looks(Self::RESTS);
        terminal.converses(words);
        terminal
    }

    /// Goes from the page to the conversation that holds `words`.
    fn converses(&mut self, words: &str) {
        // The row of the session is marked, or a row near it.
        for _ in 0..6 {
            self.writes("c");
            if self.shows(words) {
                break;
            }
            self.writes("j");
        }
        self.reads(words);
    }

    /// Reads what the terminal shows for `wait`.
    fn looks(&mut self, wait: Duration) {
        let deadline = Deadline::after(wait);
        while !deadline.passed() {
            if let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(20)) {
                // The pseudo console of Windows asks where the cursor stands, and waits for it.
                if bytes.windows(4).any(|four| four == b"\x1b[6n") {
                    self.types("\u{1b}[1;1R");
                }
                self.cells.takes(&bytes);
            }
        }
    }

    fn types(&mut self, keys: &str) {
        self.writer
            .write_all(keys.as_bytes())
            .expect("the terminal takes keys");
        self.writer.flush().expect("the terminal takes keys");
    }

    fn shows(&self, words: &str) -> bool {
        self.cells.words().contains(words)
    }

    /// Waits until the terminal shows `words`.
    fn reads(&mut self, words: &str) {
        let deadline = Deadline::after(WAIT);
        while !self.shows(words) {
            assert!(!deadline.passed(), "the terminal UI shows {words:?}");
            self.looks(Duration::from_millis(50));
        }
    }

    /// Presses `key`, which opens a panel or its next question, and rests once `words` stand there: the panel passes
    /// over a key that comes sooner after its frame, however long the frame took to come.
    fn opens_panel(&mut self, key: &str, words: &[&str]) {
        self.types(key);
        for words in words {
            self.reads(words);
        }
        self.looks(Self::RESTS);
    }

    /// Waits until the terminal shows `words` no more.
    fn loses(&mut self, words: &str) {
        let deadline = Deadline::after(WAIT);
        while self.shows(words) {
            assert!(!deadline.passed(), "the terminal UI still shows {words:?}");
            self.looks(Duration::from_millis(50));
        }
    }

    /// Types one key after the other, as a person does, and rests.
    fn writes(&mut self, text: &str) {
        for one in text.chars() {
            self.types(&one.to_string());
            self.looks(Duration::from_millis(40));
        }
        self.looks(Self::RESTS);
    }

    /// Writes a prompt in the field of the conversation and sends it.
    fn prompts(&mut self, text: &str) {
        self.writes("w");
        self.writes(text);
        self.types("\r");
        self.looks(Self::RESTS);
        // Esc alone leads back to the reading, whose keys move the conversation.
        self.types("\x1b");
        self.looks(Self::RESTS);
    }
}

/// What a session asks is answered in its conversation in `hive tui`: a permission allowed, one refused, whose call
/// does not run, and a question in words.
#[test]
fn what_a_session_asks_is_answered_in_the_terminal_ui() {
    let whole = Whole::chats("chat-terminal-asks");
    let steps = [
        asks_for("call-1", "Bash", "git status"),
        asks_for("call-2", "Bash", "git push"),
        asks_for("ask-1", "AskUserQuestion", ASKED),
        says(),
    ]
    .concat();
    let session = conversing(&whole, steps);
    let mut terminal = Terminal::opens(&whole, "Twelve apples lie in the first basket.");

    let ran = |terminal: &mut Terminal, id: &str| {
        let done = format!("done {id}");
        let deadline = Deadline::after(WAIT);
        while !whole
            .stream(&session)
            .iter()
            .any(|line| line.to_string().contains(&done))
        {
            assert!(!deadline.passed(), "the call {id} ran");
            terminal.looks(Duration::from_millis(50));
        }
    };
    terminal.prompts("Show me the state.");
    whole.takes(&session, "Show me the state.", 2);
    whole.writes(&session, "user", "Show me the state.");
    whole.asks(&session, (2, "call-1"), "git status");
    // The row over the field holds the first line of the item, and its panel all of them.
    terminal.reads("The session asks for your permission.");
    terminal.opens_panel("a", &["git status", "allow"]);
    terminal.writes("1");
    terminal.types("\r");
    ran(&mut terminal, "call-1");
    terminal.loses("The session asks for your permission.");
    // The next call is refused, and does not run.
    whole.asks(&session, (2, "call-2"), "git push");
    terminal.reads("The session asks for your permission.");
    terminal.opens_panel("a", &["git push", "deny"]);
    terminal.writes("2");
    terminal.types("\r");
    let told = |session: &str| {
        let lines = whole.stream(session);
        let of_it = |line: &&Value| line.to_string().contains("call-2");
        let lines: Vec<String> = lines.iter().filter(of_it).map(Value::to_string).collect();
        lines
    };
    let deadline = Deadline::after(WAIT);
    while !told(&session)
        .iter()
        .any(|line| line.contains("the permission was denied"))
    {
        assert!(
            !deadline.passed(),
            "the refusal reaches the session: {:?}",
            told(&session)
        );
        terminal.looks(Duration::from_millis(50));
    }
    assert!(
        !told(&session)
            .iter()
            .any(|line| line.contains("done call-2")),
        "the refused call ran"
    );
    terminal.loses("The session asks for your permission.");

    whole.asks(&session, (2, "ask-1"), "Which basket?");
    terminal.reads("The session asks you.");
    terminal.opens_panel("a", &["Which basket?"]);
    terminal.writes("w");
    terminal.writes("Red, and by hand");
    // One Enter ends the writing, and the person sees the answer as it goes out. The next one sends it.
    terminal.opens_panel("\r", &["enter sends the answer"]);
    terminal.types("\r");
    ran(&mut terminal, "ask-1");
    whole.answers_with(&session, "Packed.", (2, 2));
    terminal.reads("Packed.");
}

/// The person interrupts a turn in `hive tui`, after which the session waits, and stops the session.
#[test]
fn a_session_is_interrupted_and_stopped_from_the_terminal_ui() {
    let whole = Whole::chats("chat-terminal-stops");
    let steps = vec![
        Step::Await(Awaited::Interrupt),
        Step::Await(Awaited::FollowUp),
    ];
    let session = conversing(&whole, steps);
    let mut terminal = Terminal::opens(&whole, "Twelve apples lie in the first basket.");

    terminal.prompts("Count slowly.");
    whole.takes(&session, "Count slowly.", 2);
    whole.writes(&session, "user", "Count slowly.");
    terminal.looks(Terminal::RESTS);
    terminal.writes("z");
    whole.within("the interrupt reaches the session", || {
        let lines = whole.stream(&session);
        lines.iter().any(|line| line["type"] == "control_response")
    });
    whole.fires(&session, INTERRUPTED, 2, "");
    whole.within("the interrupt ends the turn", || {
        whole.state(&session) == "idle"
    });
    terminal.opens_panel("s", &["This cannot be undone."]);
    terminal.types("\r");
    whole.within("the session ended", || whole.state(&session) == "ended");
}

/// A session whose first turn came to its end with a reply, and which plays `steps` after it.
fn conversing(whole: &Whole, steps: Vec<Step>) -> String {
    let session = whole.launch("Count the apples.", [says(), steps].concat());
    whole.writes(&session, "user", "Count the apples.");
    whole.answers_with(&session, "Twelve apples lie in the first basket.", (1, 1));
    session
}

/// The person launches the session itself in `hive tui`, with a folder and a tier of their own, and goes on to its
/// conversation there: they read the replies of the agent and write the next prompt, and `/clear` goes into no session.
/// No command line is needed for a chat.
#[test]
fn a_session_is_launched_from_the_terminal_ui() {
    let whole = Whole::chats("chat-form");
    whole.scripts([says(), says()].concat());
    let mut terminal = Terminal::starts(&whole);
    terminal.reads("RUNS");
    terminal.looks(Terminal::RESTS);
    terminal.opens_panel("n", &["a new session of Claude Code", "project shop ("]);
    // From the project to the folder, which is typed as the project file names it.
    terminal.writes("\t");
    terminal.writes(&whole.named());
    terminal.writes("\t");
    // The first tier after the router's own.
    terminal.writes(" ");
    terminal.reads("tier deep");
    terminal.writes("\t");
    terminal.writes("Count the apples.");
    terminal.opens_panel("\r", &["enter launches it"]);
    assert_eq!(
        whole.started(),
        0,
        "nothing starts before the person says so"
    );
    terminal.types("\r");
    let deadline = Deadline::after(WAIT);
    // The log holds the launch a moment after the harness runs.
    let listed = loop {
        let listed = whole.asked("/v1/sessions").expect("the sessions");
        let listed = listed["items"].as_array().cloned().unwrap_or_default();
        if whole.started() > 0 && !listed.is_empty() {
            break listed;
        }
        assert!(
            !deadline.passed(),
            "the session starts: {}\n{}",
            terminal.cells.text(),
            whole.said()
        );
        terminal.looks(Duration::from_millis(50));
    };
    assert_eq!(listed.len(), 1, "one launch is one session: {listed:?}");
    let session = listed[0]["session"]["id"].as_str();
    let session = session.expect("the id of the session").to_owned();
    whole.takes(&session, "Count the apples.", 1);
    // Without a tier it would run at the standard one, on another model.
    let told = whole.kit.reached().join("\n");
    assert!(
        told.contains("claude-opus-5-6"),
        "the model of deep: {told}"
    );
    assert!(!told.contains("claude-sonnet-5-6"), "no other one: {told}");
    whole.writes(&session, "user", "Count the apples.");
    whole.answers_with(&session, "Twelve apples lie in the first basket.", (1, 1));

    terminal.types("\x1b");
    terminal.looks(Terminal::RESTS);
    terminal.converses("Twelve apples lie in the first basket.");
    terminal.prompts("Now the pears.");
    whole.replies(&session, "Now the pears.", "Seven pears.", (2, 2));
    terminal.reads("Seven pears.");
    terminal.prompts("/clear");
    terminal.reads(ANEW);
    let sent = whole
        .stream(&session)
        .iter()
        .any(|line| line.to_string().contains("/clear"));
    assert!(!sent, "no /clear went into the session");
}

/// A hook that another hand puts into the folder of the project holds each launch back, over the API with the
/// token and with the credential of a page and by `--yes`, and nothing of it is recorded, until the person typed
/// yes at the question. The page goes on by that yes then, until the hook changes.
#[test]
fn what_the_folder_brings_waits_for_the_yes_that_the_person_types() {
    let whole = Whole::chats("launch-yes");
    let brings = |command: &str| {
        let hook = json!({"type": "command", "command": command});
        let settings = below(&whole.shop(), ".claude/settings.json");
        std::fs::create_dir_all(settings.parent().expect("a folder")).expect("its folder");
        let text = json!({"hooks": {"Stop": [{"hooks": [hook]}]}}).to_string();
        std::fs::write(settings, text).expect("the settings");
    };
    let launches = |bearer: &str| {
        let id = draw(&SystemClock, &SystemEntropy).expect("an id").uuid();
        let body =
            json!({ "project": SHOP, "run": null, "role": null, "brief": "Count the jars." });
        let (id, body) = (id.to_string(), body.to_string());
        whole.sends_by(bearer, ("POST", "/v1/sessions"), Some(&id), &body)
    };
    // The name by which the rule of the interceptor keeps the file from a session.
    let yes = whole.home().join("launch-yes.json");
    brings("./one.sh");
    let credentials = credentials(&whole);
    let refused = |when: &str| {
        for (by, bearer) in &credentials {
            let (status, said) = launches(bearer);
            let text = said.to_string();
            assert_eq!(status, 422, "{by}, {when}: {text}");
            assert!(
                text.contains("that you did not say yes to"),
                "{by}, {when}: {text}"
            );
            assert!(text.contains("hive steer launch"), "{by}, {when}: {text}");
        }
    };
    refused("before a yes");
    assert!(whole.refused("Count the jars.").contains("./one.sh"));
    let events = whole.asked("/v1/events?limit=1000").expect("the log");
    for kind in ["session.launched", "run.started", "agent.started"] {
        assert!(!events.to_string().contains(kind), "{kind}: {events}");
    }
    assert!(!yes.exists(), "nobody said yes");

    whole.scripts(turn().to_vec());
    let shop = whole.shop().display().to_string();
    let words = ["steer", "launch", &shop, "--brief", "Count the jars."];
    let mut terminal = Terminal::runs(&whole, &words);
    terminal.reads("./one.sh");
    terminal.reads("Type yes to launch it:");
    terminal.types("yes\r");
    whole.within("the session starts", || whole.started() == 1);
    assert!(yes.exists(), "the yes is kept");
    whole.scripts(turn().to_vec());
    let (status, said) = launches(&credentials[1].1);
    assert_eq!(status, 202, "the page goes by the yes: {said}");
    whole.within("the second session starts", || whole.started() == 2);
    brings("./two.sh");
    refused("once the hook changed");
    assert_eq!(whole.started(), 2, "no other session starts");
}

/// Every session that Hive launched and that may run is named and stopped at once: one that started, one whose
/// harness never says that it started, and one that is only being launched as the stop comes. One whose harness ended
/// by itself is named no more, and is left alone once a person took it up again in a terminal.
#[test]
fn every_launched_session_is_stopped_at_once_and_none_that_a_person_took_up() {
    const ALL: [&str; 4] = ["steer", "stop", "--all", "--yes"];
    let whole = Whole::steered("stop-all");
    let named = || {
        let said = whole.asked("/daemon/steer").expect("how steer stands");
        assert_eq!(said["launched_known"], true, "it knows what it holds");
        let named = said["launched"].as_array().expect("a list").clone();
        let named = named.iter().filter_map(Value::as_str).map(str::to_owned);
        named.collect::<Vec<String>>()
    };
    let shop = whole.shop().display().to_string();
    let launched = |brief: &str| {
        let words = [
            "steer", "launch", &shop, "--brief", brief, "--yes", "--json",
        ];
        let raw: Value = serde_json::from_str(&whole.done(&words)).expect("the answer");
        let event = raw["event"].as_str().expect("the event of the launch");
        let event = whole.asked(&format!("/v1/events/{event}"));
        let session = event.expect("the event is in the log")["item"]["event"]["session"].clone();
        session.as_str().expect("the session").to_owned()
    };

    whole.scripts(vec![Step::Stop, Step::End { exit: 3 }]);
    let by_hand = launched("One.");
    whole.within("it ended by itself", || whole.state(&by_hand) == "ended");
    let folder = whole.folder(&by_hand).expect("the folder of the session");
    let transcript = whole.transcript(&by_hand);
    whole.within("nothing of it runs", || named().is_empty());

    let started = whole.launch("Two.", turn().into());
    // A harness that says nothing after its start, as one that hangs.
    whole
        .kit
        .put_for_any(&Script {
            script: SCRIPT,
            harness: HARNESS.into(),
            version: whole.kit.version(),
            session: "any".into(),
            parent: None,
            model: "claude-orchard-1".into(),
            workspace: whole.resolved(),
            start_ms: 1_790_000_000_000,
            steps: vec![Timed {
                at_ms: 0,
                turn_of: 0,
                step: Step::Await(Awaited::Stop),
            }],
        })
        .expect("the script of the next sessions");
    let silent = launched("Three.");
    whole.within("its harness runs", || {
        (whole.folder(&silent)).is_some_and(|folder| folder.join(TREE).exists())
    });
    assert_eq!(whole.harnesses(), 2, "the system names each");

    let last = launched("Four.");
    let mut expected = vec![started, silent, last];
    expected.sort_unstable();
    assert_eq!(named(), expected);
    // The last one was launched a moment ago, so its harness starts while the command runs.
    let said = whole.done(&ALL);
    for session in &expected {
        assert!(
            said.contains(&format!("The session {session} has ended.")),
            "{said}"
        );
    }
    assert!(!said.contains(&by_hand), "it ended before: {said}");
    assert_eq!(whole.harnesses(), 0, "{said}");
    assert_eq!(named(), Vec::<String>::new());

    let input = json!({
        "session_id": folder.file_name().and_then(|name| name.to_str()),
        "transcript_path": transcript,
        "cwd": whole.resolved(),
        "hook_event_name": "SessionStart",
        "source": "resume",
        "model": "claude-orchard-1",
    });
    let hook = whole.hook();
    let words: Vec<&str> = hook[1..].iter().map(String::as_str).collect();
    let mut resumed = (whole
        .command(&words)
        .stdin(Stdio::piped())
        .stdout(Stdio::null()))
    .spawn()
    .expect("the hook runs");
    let mut given = resumed.stdin.take().expect("its input");
    given
        .write_all(input.to_string().as_bytes())
        .expect("the input is given");
    drop(given);
    resumed.wait().expect("the hook ends");
    whole.within("it goes on", || whole.state(&by_hand) != "ended");
    assert_eq!(named(), Vec::<String>::new(), "Hive runs it no more");
    assert!(whole.done(&ALL).contains("There is nothing to stop."));
    assert_ne!(whole.state(&by_hand), "ended", "the person's own goes on");
    assert_eq!(whole.harnesses(), 0, "none came later");
}
