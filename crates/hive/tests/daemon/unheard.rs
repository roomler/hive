//! A session that Hive launched is told from the person from the first moment on, with the parts as they are: the
//! binary of this build for the daemon and for the keeper, a home of the test, and the fake harness of the test kit as
//! the program `claude` that the daemon finds on its path.
//!
//! The first hook of the harness never comes to the daemon here: in its place the harness runs a program of this test
//! ([`asker`]), which holds it for as long as the test lasts. So the log holds no start of the session, while its launch
//! is over and its harness runs. From there the program asks for what only the person does, once with the daemon that
//! launched the session and once with the next one, and on Linux a program does as well that left the tree and says
//! nothing of its harness. The person asks for the same from outside, and is taken.
//!
//! No variable of a harness and none of Hive's goes along from the environment of the test, so nothing here reaches a
//! real one.

#[path = "../../src/daemon/launched/closed.rs"]
mod closed;

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use hive::cli::client::{Client, Commanded};
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::HOME_VAR;
use hive::daemon::launched::keeper::{REACH, TREE};
use hive::daemon::launched::part::{KEPT, SESSIONS};
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::paths::{STEER_OFF, STEER_ON};
use hive::daemon::sources::SystemClock;
use hive_claude::launch::spawn::Spawn as _;
use hive_core::place::Folder as PlaceFolder;
use hive_store::ingest::places::{Disk, Resolve as _};
use hive_testkit::fake::args::{
    DIALECT, HOME, HOOK_COMMAND, HOOK_WAIT_MS, command_text, program, put_beside,
};
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::install::{Folder, Installed};
#[cfg(target_os = "linux")]
use hive_testkit::fake::orphan;
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};

/// The most that a test waits for one thing: far past what it takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// The project of the test, and an item of the inbox that nobody raised.
const SHOP: &str = "019af463-8f9b-7001-8203-040506070809";
const ITEM: &str = "019af463-8f9b-7001-8203-04050607080a";

/// The starts of the names of the variables that no process here gets from the environment of the test.
const NOT_INHERITED: [&str; 3] = ["ANTHROPIC", "CLAUDE", "HIVE"];

/// The name of the program that the harness runs in the place of its hook, as the runner of the tests knows it.
const ASKER: &str = "unheard::asker";

/// The file in the folder of a program of the test that has it ask in the round `round`, and the one that holds what it
/// was answered then. The program says by the file [`HERE`] that it runs, and [`OVER`] in the folder of the test ends
/// each of them.
fn round(folder: &Path, round: usize) -> [PathBuf; 2] {
    ["asks", "said"].map(|name| folder.join(format!("{name}-{round}.json")))
}
const HERE: &str = "here";
const OVER: &str = "over";

/// Waits until `until` holds, and says whether it did within [`WAIT`].
fn within(mut until: impl FnMut() -> bool) -> bool {
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while !until() {
        if deadline.passed() {
            return false;
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    true
}

/// Writes `value` as the file `path`, which a reader sees whole or not at all.
fn put(path: &Path, value: &Value) {
    let part = path.with_extension("part");
    fs::write(&part, value.to_string()).expect("a file of the test");
    fs::rename(part, path).expect("a file of the test");
}

/// The file `path` as [`put`] wrote it, where it stands.
fn got(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The answer of the daemon of `home` to the request `POST path` of this process: its status and its words.
fn asks(home: &Path, path: &str, body: &Value) -> (u16, String) {
    let client = Client::find(home).expect("the daemon of the test");
    let bytes = if body.is_null() {
        Vec::new()
    } else {
        body.to_string().into_bytes()
    };
    let whole = |status, body: &[u8]| (status, String::from_utf8_lossy(body).into_owned());
    if path.starts_with("/v1/") {
        match client.command(path, &bytes, WAIT).expect("an answer") {
            Commanded::Accepted(_) => (202, String::new()),
            Commanded::Conflict(problem) => (409, problem.message),
            Commanded::Refused(problem) => (422, problem.message),
            Commanded::Other(other) => whole(other.status, &other.body),
        }
    } else {
        let answered = client.ask("POST", path, &bytes, WAIT).expect("an answer");
        whole(answered.status, &answered.body)
    }
}

/// Runs `hive` with `words` on `home`, as this process starts it: whether it ended well, and what it said.
fn runs(home: &Path, words: &str) -> Value {
    let ran = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(words.split(' '))
        .env(HOME_VAR, home)
        .output()
        .expect("the command runs");
    let [output, errors] =
        [ran.stdout, ran.stderr].map(|said| String::from_utf8_lossy(&said).into_owned());
    json!({ "hive": words, "well": ran.status.success(), "output": output, "errors": errors })
}

/// The program that the harness of the test runs in the place of its hook: in each round it asks for what the test
/// wrote down, a request or a command of `hive`, and writes what it was answered. The word after `--skip` is
/// its folder, which lies in that of the test.
#[test]
#[ignore = "a program of the test, which its harness runs"]
fn asker() {
    let mut words = std::env::args().skip_while(|word| word != "--skip");
    let folder = PathBuf::from(words.nth(1).expect("the folder of the program"));
    let test = folder.parent().expect("the folder of the test").to_owned();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    fs::write(folder.join(HERE), b"").expect("a file of the test");
    for n in 0.. {
        let [asked, said] = round(&folder, n);
        let mut asked_for = None;
        let went_on = within(|| {
            asked_for = got(&asked);
            asked_for.is_some() || test.join(OVER).exists()
        });
        let (true, Some(asked_for)) = (went_on, asked_for) else {
            return;
        };
        let answers = |asked_for: &Value| -> Value {
            (asked_for.as_array().into_iter().flatten())
                .map(|one| {
                    if let Some(words) = one["hive"].as_str() {
                        return runs(&test.join("home"), words);
                    }
                    let path = one["path"].as_str().expect("a path");
                    let (status, words) = asks(&test.join("home"), path, &one["body"]);
                    json!({ "path": path, "status": status, "words": words })
                })
                .collect()
        };
        put(&said, &answers(&asked_for));
    }
}

/// The command that runs [`asker`] in `folder`, after `before`.
fn asker_in(folder: &Path, before: &[&str]) -> Vec<String> {
    let own = std::env::current_exe().expect("the test knows its program");
    let text = |path: &Path| path.to_str().expect("a path of text").to_owned();
    let words = [
        ASKER,
        "--exact",
        "--ignored",
        "--nocapture",
        "--quiet",
        "--skip",
    ];
    let mut command: Vec<String> = before.iter().map(|word| (*word).to_owned()).collect();
    command.push(text(&own));
    command.extend(words.map(str::to_owned));
    command.push(text(folder));
    command
}

/// A home whose daemon launches, with the setting steer on, and one project.
struct Shop {
    daemon: Option<Child>,
    kit: Installed,
    claude: PathBuf,
    /// The folder of the test, which goes last.
    root: Home,
}

impl Shop {
    fn new(word: &str) -> Self {
        let root = Home::new(word).expect("a folder of the test");
        let top = root.folder().to_owned();
        for made in ["home/projects/shop", "user/.claude", "work/shop", "bin"] {
            fs::create_dir_all(below(&top, made)).expect("a folder of the test");
        }
        closed::above(&below(&top, "work"));
        let claude = below(&top, "bin").join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        let built = program().unwrap_or_else(|why| panic!("{why:?}"));
        if fs::hard_link(&built, &claude).is_err() {
            fs::copy(&built, &claude).expect("the fake harness");
        }
        let kit = Folder::with_dialect(below(&top, "kit"), claude.clone(), HARNESS)
            .expect("the installed harness")
            .installed();
        let (first, _) = hive::doctor::checks::harness::tested_versions()
            .into_iter()
            .next()
            .expect("a tested version");
        kit.install(Some(&first)).expect("its version");
        let shop = below(&top, "work/shop").display().to_string();
        let project = format!(
            "id = \"{SHOP}\"\n\n[[workspace]]\npath = '{}'\n",
            shop.replace('\\', "/")
        );
        fs::write(below(&top, "home/projects/shop/project.toml"), project)
            .expect("the project's file");
        let mut made = Self {
            daemon: None,
            kit,
            claude,
            root,
        };
        made.hooks(None);
        made.starts();
        made.hive(&["setup", "claude"]);
        let (status, words) = asks(&made.home(), STEER_ON, &Value::Null);
        assert_eq!(status, 200, "{words}");
        // On holds from the next start of the daemon.
        made.restarts();
        made
    }

    fn home(&self) -> PathBuf {
        self.root.folder().join("home")
    }

    fn shop(&self) -> PathBuf {
        below(self.root.folder(), "work/shop")
    }

    /// How Claude Code names that folder: as the system resolves it, through each link and each short name.
    fn resolved(&self) -> String {
        let shop = PlaceFolder::new(self.shop().display().to_string()).expect("a folder");
        let resolved = Disk.resolve(&shop).resolved.expect("the folder stands");
        resolved.as_str().to_owned()
    }

    /// Has each harness that starts from now on run `hook` in the place of its hook.
    fn hooks(&self, hook: Option<&[String]>) {
        let folder = self.kit.folder().to_str().expect("a path of text");
        let long = (2 * WAIT).as_millis().to_string();
        let mut vars = vec![(HOME, folder), (DIALECT, HARNESS), (HOOK_WAIT_MS, &long)];
        let hook = hook.map(command_text);
        vars.extend(hook.as_deref().map(|hook| (HOOK_COMMAND, hook)));
        put_beside(&self.claude, &vars).expect("its variables");
        let start = Step::Start { resumed_from: None };
        let steps = [
            start,
            Step::Await(Awaited::FollowUp),
            Step::Await(Awaited::FollowUp),
        ];
        self.kit
            .put_for_any(&Script {
                script: SCRIPT,
                harness: HARNESS.into(),
                version: self.kit.version(),
                session: "any".into(),
                parent: None,
                model: "claude-orchard-1".into(),
                workspace: self.resolved(),
                start_ms: 1_790_000_000_000,
                steps: (steps.into_iter().zip(0..))
                    .map(|(step, turn_of)| Timed {
                        at_ms: turn_of * 1000,
                        turn_of,
                        step,
                    })
                    .collect(),
            })
            .expect("the script of the sessions");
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
        let system = if cfg!(windows) {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            vec![PathBuf::from(root).join("System32")]
        } else {
            vec!["/usr/bin".into(), "/bin".into()]
        };
        let path = std::env::join_paths([self.root.folder().join("bin")].into_iter().chain(system));
        let user = self.root.folder().join("user");
        command
            .args(words)
            .env(HOME_VAR, self.home())
            .env("HOME", &user)
            .env("USERPROFILE", &user)
            .env("LOCALAPPDATA", user.join("local"))
            .env("APPDATA", user.join("roaming"))
            .env("PATH", path.expect("a path"))
            .current_dir(self.root.folder())
            .stdin(Stdio::null());
        command
    }

    /// Runs a command that ends with 0, and gives what it printed.
    fn hive(&self, words: &[&str]) -> String {
        let ran = self.command(words).output().expect("the command runs");
        let output = String::from_utf8_lossy(&ran.stdout).into_owned();
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(
            ran.status.success(),
            "hive {words:?}: {output}\n{errors}\n{}",
            self.said()
        );
        output
    }

    fn starts(&mut self) {
        let errors = fs::File::options()
            .create(true)
            .append(true)
            .open(self.root.folder().join("daemon.err"))
            .expect("a file for what the daemon says");
        let daemon = self
            .command(&["daemon", "--until-stdin-ends"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(errors)
            .spawn()
            .expect("the daemon starts");
        self.daemon = Some(daemon);
        let answers = within(|| self.reads("/v1/installation").is_some());
        assert!(answers, "the daemon answers: {}", self.said());
    }

    /// Stops the daemon as the person stops it, and starts the next one. The sessions run on.
    fn restarts(&mut self) {
        self.hive(&["daemon", "stop"]);
        let mut daemon = self.daemon.take().expect("a daemon runs");
        let ended = daemon.wait().expect("the daemon ends");
        assert!(ended.success(), "{ended}: {}", self.said());
        self.starts();
    }

    /// What the daemons of the test said, for the message of a failure.
    fn said(&self) -> String {
        fs::read_to_string(self.root.folder().join("daemon.err")).unwrap_or_default()
    }

    /// The answer of the daemon to a read, where it answers 200.
    fn reads(&self, target: &str) -> Option<Value> {
        let client = Client::find(&self.home()).ok()?;
        let answered = client.ask("GET", target, b"", WAIT).ok()?;
        let body = (answered.status == 200).then_some(answered.body)?;
        serde_json::from_slice(&body).ok()
    }

    /// The person launches a session in the folder of the project: its id.
    fn launches(&self, brief: &str) -> String {
        let shop = self.shop().display().to_string();
        let raw = self.hive(&[
            "steer", "launch", &shop, "--brief", brief, "--yes", "--json",
        ]);
        let raw: Value = serde_json::from_str(&raw).expect("the answer of the daemon");
        let event = raw["event"].as_str().expect("the event of the launch");
        let event = self.reads(&format!("/v1/events/{event}"));
        let event = event.expect("the event is in the log");
        let session = event["item"]["event"]["session"].as_str();
        session.expect("the session of the launch").to_owned()
    }

    /// The person launches a session whose first hook does not come: its harness runs the program of the test in the
    /// place of the hook, with the words `before` before it. Gives the session and the folder of that program, once
    /// that runs and the launch is over.
    fn launches_unheard(&self, name: &str, before: &[&str]) -> (String, PathBuf) {
        let folder = self.root.folder().join(name);
        fs::create_dir(&folder).expect("a folder of the test");
        self.hooks(Some(&asker_in(&folder, before)));
        let session = self.launches("Count the jars.");
        let runs = within(|| folder.join(HERE).exists() && self.is_launched(&session));
        assert!(runs, "the session {name} runs: {}", self.said());
        self.hooks(None);
        assert!(!self.is_heard(&session), "the premise: {name}");
        (session, folder)
    }

    /// What the program of the test in `folder` was answered in the round `n`, in which it asks for `all`.
    fn answers(&self, folder: &Path, n: usize, all: &Value) -> Value {
        let [asked, said] = round(folder, n);
        put(&asked, all);
        let mut answers = None;
        within(|| {
            answers = got(&said);
            answers.is_some()
        });
        answers.unwrap_or_else(|| panic!("no answer in the round {n}: {}", self.said()))
    }

    /// The folder of `session` in the home.
    fn folder(&self, session: &str) -> Option<PathBuf> {
        let folders = fs::read_dir(self.home().join(SESSIONS)).ok()?;
        (folders.flatten().map(|entry| entry.path())).find(|folder| {
            fs::read_to_string(folder.join(KEPT)).is_ok_and(|kept| kept.contains(session))
        })
    }

    /// Whether the launch of `session` is over: its keeper wrote down its harness, and the daemon holds no launch
    /// that is under way.
    fn is_launched(&self, session: &str) -> bool {
        let recorded = (self.folder(session)).is_some_and(|folder| folder.join(TREE).exists());
        let under_way = fs::read_dir(self.home().join("launching"));
        recorded && under_way.is_ok_and(|mut left| left.next().is_none())
    }

    /// Whether the log holds the start of `session`.
    fn is_heard(&self, session: &str) -> bool {
        let page = self.reads(&format!("/v1/events?session={session}&limit=1000"));
        let page = page.unwrap_or_else(|| panic!("the events of a session: {}", self.said()));
        page.to_string().contains("\"session.started\"")
    }
}

impl Drop for Shop {
    /// Ends the daemon and each session that a keeper still holds, whatever the test asserted.
    fn drop(&mut self) {
        let _ = fs::write(self.root.folder().join(OVER), b"");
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
        for entry in fs::read_dir(self.home().join(SESSIONS))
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

/// The path `path`, written with `/`, below `folder`.
fn below(folder: &Path, path: &str) -> PathBuf {
    (path.split('/')).fold(folder.to_owned(), |folder, name| folder.join(name))
}

/// What only the person does, as a program of one session asks for it: a budget, an answer, a code of a page, a
/// prompt into the session `other` and its interrupt and its stop, a turn of steer on, another session, and a turn of
/// steer off. The launch comes after the others, since the session that it would start is heard and has the daemon
/// read the records of all, and the turn off comes last, since it would have each of the others refused to everyone.
fn all_of_the_persons(other: &str) -> Value {
    let one = |path: &str, body: Value| json!({ "path": path, "body": body });
    let of_other = |what: &str| format!("/v1/sessions/{other}/{what}");
    let answer = format!("/v1/inbox/{ITEM}/answer");
    json!([
        one("/v1/budgets", budget()),
        one(&answer, json!({ "choice": 0, "text": null, "seen": null })),
        one("/v1/codes", Value::Null),
        one(&of_other("prompt"), json!({ "text": "Go on." })),
        one(&of_other("interrupt"), Value::Null),
        one(&of_other("stop"), Value::Null),
        one(STEER_ON, Value::Null),
        one("/v1/sessions", launch("Count the lids.")),
        one(STEER_OFF, Value::Null),
    ])
}

/// The body of a launch in the project of the test, and that of a command which takes away the budget of a day of it:
/// it needs the person as one that sets a budget does, and holds up no launch.
fn launch(brief: &str) -> Value {
    json!({ "project": SHOP, "run": null, "role": null, "brief": brief })
}

fn budget() -> Value {
    let place = json!({ "kind": "project", "project": SHOP });
    json!({ "place": place, "cap": null, "unit": "money" })
}

/// A program of a session that Hive launched does nothing that only the person does, though no hook of the session came
/// yet: not once its launch is over, and not after a new start of the daemon. The person is taken meanwhile: they
/// launch a second session while the first one is unheard, and a third, set a budget and turn steer on. No session of
/// the home is heard but the last one, since one that the log holds and whose process nobody named has the daemon read
/// the records of all.
#[test]
fn a_launched_session_whose_first_hook_did_not_come_is_not_the_person() {
    let mut shop = Shop::new("unheard");
    let (other, _) = shop.launches_unheard("other", &[]);
    let (session, folder) = shop.launches_unheard("one", &[]);
    let refused = |shop: &Shop, n: usize, case: &str| {
        let all = all_of_the_persons(&other);
        let answers = shop.answers(&folder, n, &all);
        let answers = answers.as_array().expect("the answers");
        assert_eq!(Some(answers.len()), all.as_array().map(Vec::len));
        let taken: Vec<_> = (answers.iter())
            .filter(|one| {
                let words = one["words"].as_str().unwrap_or_default();
                let status = one["status"].as_u64().unwrap_or_default();
                !([403, 422].contains(&status) && words.contains(&session))
            })
            .collect();
        assert!(
            taken.is_empty(),
            "asked by a program of the session {session}, {case}, and not refused as the session's: {taken:#?}"
        );
        for launched in [&other, &session] {
            assert!(!shop.is_heard(launched), "no hook came, {case}");
        }
    };
    refused(&shop, 0, "after its launch");
    let (status, words) = asks(&shop.home(), "/v1/budgets", &budget());
    assert_eq!(status, 202, "the person's: {words}");
    shop.restarts();
    refused(&shop, 1, "after a new start of the daemon");
    let (status, words) = asks(&shop.home(), STEER_ON, &Value::Null);
    assert_eq!(status, 200, "the person's: {words}");
    shop.launches("Wash the jars.");
    assert!(!shop.said().contains(UNPLACED), "{}", shop.said());
}

/// A command that reads the log or the inbox ends with an error where a program of a session runs it, and says who
/// reads them and where. Where the person runs it, it is answered.
#[test]
fn a_command_that_reads_the_log_or_the_inbox_says_to_a_session_who_may() {
    let shop = Shop::new("unheard-reads");
    let (session, folder) = shop.launches_unheard("one", &[]);
    let heard = shop.launches("Wash the jars.");
    assert!(within(|| shop.is_heard(&heard)), "{}", shop.said());
    let run = shop.reads("/v1/runs").expect("the runs");
    let run = run["items"][0]["run"]["id"]
        .as_str()
        .expect("a run")
        .to_owned();
    let all =
        ["events", "inbox", "jobs", &format!("detect {run}")].map(|words| json!({ "hive": words }));
    let answers = shop.answers(&folder, 0, &json!(all));
    let answers = answers.as_array().expect("the answers");
    assert_eq!(answers.len(), all.len());
    for one in answers {
        let errors = one["errors"].as_str().expect("what it said");
        assert_eq!(one["well"], false, "{one:#}");
        for said in [
            "Only the person reads a conversation, the events of the log and the items of the inbox",
            &format!("which runs the session {session}"),
            "run it in a terminal that no session started, or read it in the web UI",
        ] {
            assert!(errors.contains(said), "{said:?} is not in {one:#}");
        }
        let words = one["hive"].as_str().expect("its words");
        let persons = runs(&shop.home(), words);
        assert_eq!(persons["well"], true, "the person's: {persons:#}");
    }
}

/// What the log of the daemon says of a launched session of which it knows no process.
const UNPLACED: &str = "and knows no process of it";

/// Where what the keeper wrote down is away, the log of the daemon names the session once, and the person is taken.
/// The daemon starts anew for that, since the one before read the record as the test read the log.
#[test]
fn a_launched_session_whose_record_is_away_is_named_in_the_log() {
    let mut shop = Shop::new("unheard-away");
    let (session, _) = shop.launches_unheard("one", &[]);
    let kept = shop.folder(&session).expect("the folder of the session");
    fs::remove_file(kept.join(TREE)).expect("the record goes");
    shop.restarts();
    for _ in 0..2 {
        let (status, words) = asks(&shop.home(), "/v1/budgets", &budget());
        assert_eq!(status, 202, "the person's: {words}");
    }
    let line = format!("the session {session} {UNPLACED}");
    assert!(within(|| shop.said().contains(&line)), "{}", shop.said());
    assert_eq!(shop.said().matches(UNPLACED).count(), 1);
}

/// The harness of a session outlives its keeper on Linux where that is killed. What the keeper wrote down names it on, so
/// a program of it is not the person then either.
#[cfg(target_os = "linux")]
#[test]
fn an_unheard_session_whose_keeper_was_killed_is_not_the_person() {
    let shop = Shop::new("unheard-killed");
    let (session, folder) = shop.launches_unheard("one", &[]);
    let kept = shop.folder(&session).expect("the folder of the session");
    let reach = got(&kept.join(REACH)).expect("where its keeper is reached");
    let keeper = reach["keeper"].as_u64().expect("its keeper");
    let keeper = u32::try_from(keeper).expect("the id of a process");
    let killed = Command::new("/bin/sh")
        .args(["-c", "kill -9 \"$0\"", &keeper.to_string()])
        .status();
    assert!(killed.is_ok_and(|ended| ended.success()), "it is killed");
    assert!(within(|| orphan::runs(keeper) == Ok(false)), "it is gone");
    let all = json!([
        { "path": "/v1/budgets", "body": budget() },
        { "path": STEER_ON, "body": null },
        { "path": "/v1/sessions", "body": launch("Count the lids.") },
    ]);
    let answers = shop.answers(&folder, 0, &all);
    assert!(!shop.is_heard(&session), "no hook came");
    let answers = answers.as_array().expect("the answers");
    assert_eq!(answers.len(), 3);
    for answer in answers {
        let words = answer["words"].as_str().unwrap_or_default();
        assert!(
            answer["status"] == 422 && words.contains(&session),
            "a program of the session {session}, whose keeper was killed, was not told as its own: {answer}"
        );
    }
}

/// What a session leaves behind stands below its keeper on Linux, so a program that left the tree is told as the
/// session's though it says nothing of its harness.
#[cfg(target_os = "linux")]
#[test]
fn a_program_that_left_the_tree_of_an_unheard_session_is_not_the_person() {
    let shop = Shop::new("unheard-left");
    // The shell ends at once, and what it started runs on below the next reaper.
    let leaves = "unset CLAUDE_PID; \"$0\" \"$@\" < /dev/null &";
    let (session, folder) = shop.launches_unheard("one", &["/bin/sh", "-c", leaves]);
    let all = json!([{ "path": "/v1/sessions", "body": launch("Count the lids.") }]);
    let answers = shop.answers(&folder, 0, &all);
    let words = answers[0]["words"].as_str().unwrap_or_default();
    assert!(
        answers[0]["status"] == 422 && words.contains(&session),
        "a program that the session {session} left behind was not told as its own: {answers}"
    );
}
