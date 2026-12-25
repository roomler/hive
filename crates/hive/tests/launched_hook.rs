//! The hook of setup in a session that Hive launched, through the program itself: `hive hook
//! claude-code` as a child of a harness that a keeper started, with and without `--launched`.
//!
//! The keeper is the daemon's own ([`keeper::run`]), and the daemon's spawn starts it
//! ([`KeeperSpawn`]), so the record that the hook reads is the one that a keeper writes, on each system. The harness is a helper of this file, which runs its hooks
//! as Claude Code does: each as a process of its own, with the process of the harness in
//! `CLAUDE_PID`. It runs them directly, as it does with the hooks that setup writes, and through a
//! shell, and it goes on under another id of its session, as after a `/clear`.
//!
//! It then starts a second harness with the same session, as an agent does that types `claude
//! --resume` into a shell. The process that starts it ends before the second harness runs a hook, so
//! on Linux the keeper takes the second harness up, and it is a child of the keeper as the first is.
//!
//! The user has two homes more, whose hooks of setup run in the same session: one that its hook names,
//! and the default one of a hook that names none, in an environment without `HIVE_HOME`, as a daemon
//! that starts at logon on Windows leaves it. The daemon of neither launched the session.
//!
//! No home has a daemon, so the spool of each keeps the inputs that a hook hands over to it, and the
//! test reads there which ones came.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::HOME_VAR;
use hive::daemon::launched::keeper::{self, ERRORS, REACH, Reach, Record, TREE};
use hive::daemon::launched::part::SESSIONS;
use hive::daemon::launched::spawn::KeeperSpawn;
use hive::daemon::sources::SystemClock;
use hive::daemon::spool;
use hive_claude::hooks::point::HookPoint;
use hive_claude::launch::env::{EnvPlan, EnvValue};
use hive_claude::launch::spawn::{Lines, Plan, Spawn as _};
use hive_claude::setup::launched::Launched;
use hive_claude::setup::{HOME_WORD, LAUNCHED_SESSION, LAUNCHED_WORD};
use hive_core::id::ExternalId;
use hive_testkit::fake::orphan::runs;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;

/// The binary under test.
const HIVE: &str = env!("CARGO_BIN_EXE_hive");

/// The variable that says which program of the test [`helper`] plays.
const ROLE: &str = "HIVE_LAUNCHED_HOOK_ROLE";

/// The variable that names the folder of the launched session to the programs of the test.
const FOLDER: &str = "HIVE_LAUNCHED_HOOK_FOLDER";

/// The variable that names the second home of the user to the programs of the test.
const OTHER: &str = "HIVE_LAUNCHED_HOOK_OTHER";

/// The variables that name the folder of the user, of which each system reads one. The test names a
/// folder of its own in both, so that no hook reaches the home of who runs it.
const USER: [&str; 2] = ["HOME", "USERPROFILE"];

/// The variable that names the process that started the second harness.
const STARTER: &str = "HIVE_LAUNCHED_HOOK_STARTER";

/// The file in the folder of the session in which the second harness says who its parent is, once
/// its hooks ran.
const SECOND: &str = "second.txt";

/// The most that the test waits for a process to end or a file to appear.
const WAIT: Duration = Duration::from_secs(120);

/// The pause between two looks for what nothing signals, a channel timeout.
const TICK: Duration = Duration::from_millis(20);

/// The points at which the launch of the test gives its session a hook.
const GIVEN: [HookPoint; 2] = [HookPoint::PermissionRequest, HookPoint::Stop];

/// The programs of the test: the keeper, the harness, the process that starts a second harness, and
/// the second harness. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the test of this file starts; it does nothing without its variable"]
fn helper() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    match role.as_str() {
        "keeper" => {
            // The harness of the tests began a line with the name of this helper, and what the keeper
            // tells the spawn is a line of its own.
            let mut output = std::io::stdout().lock();
            let ended = output.write_all(b"\n").and_then(|()| output.flush());
            ended.expect("the output of the keeper");
            drop(output);
            let code = keeper::run(
                std::io::stdin().lock(),
                Arc::new(SystemClock),
                keeper::bounds(),
                keeper::HELLO_WAIT,
            );
            std::process::exit(i32::from(code != ExitCode::SUCCESS));
        }
        "harness" => harness(),
        "starter" => {
            let me = std::process::id().to_string();
            let second = played("second").env(STARTER, me).spawn();
            drop(second.expect("the second harness starts"));
        }
        "second" => second(),
        other => panic!("no program of the test is named {other}"),
    }
}

/// This file's [`helper`] as the program `role`, with nothing on its input and no output, so that no
/// program that it starts holds the output of the harness.
fn played(role: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("the path of the test"));
    command
        .args(["helper", "--exact", "--ignored"])
        .env(ROLE, role)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The folder of the launched session, as the test named it to its programs.
fn folder() -> PathBuf {
    std::env::var_os(FOLDER)
        .expect("the folder of the session")
        .into()
}

/// The harness that the keeper started.
fn harness() {
    let folder = folder();
    // A harness runs a hook of these points only once it got a prompt, which the daemon sends
    // through the keeper after the keeper wrote its record.
    until("the keeper records its harness", || {
        std::fs::read(folder.join(TREE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
            .filter(|record| record.harness == std::process::id())
    });
    let given = HookPoint::PermissionRequest;
    hook(None, &[], given, "one", "setup");
    hook(None, &[LAUNCHED_WORD], given, "one", "launch");
    for shell in shells() {
        let named = |by: &str| format!("{by} in {}", shell.name);
        hook(Some(&shell), &[], given, "one", &named("setup"));
        hook(
            Some(&shell),
            &[LAUNCHED_WORD],
            given,
            "one",
            &named("launch"),
        );
    }
    hook(None, &[], given, "two", "setup after a clear");
    hook(None, &[LAUNCHED_WORD], given, "two", "launch after a clear");
    hook(None, &[], HookPoint::SessionStart, "one", "setup elsewhere");
    of_other_homes(&folder);

    let started = played("starter").status().expect("the starter runs");
    assert!(started.success(), "the starter ended with {started}");
    until("the second harness ran its hooks", || {
        std::fs::read(folder.join(SECOND)).ok()
    });
}

/// Runs the hooks of the two homes whose daemons did not launch the session, whose folder is
/// `folder`, and beside them that of the launch, which names its home as the other does.
fn of_other_homes(folder: &Path) {
    let user = std::env::home_dir().expect("the folder of the user");
    let named = USER.map(std::env::var_os);
    assert!(
        named.iter().flatten().any(|named| *named == user) && user.join(".hive").is_dir(),
        "the default home is one of the test: {}",
        user.display()
    );
    let own = folder.ancestors().nth(2).expect("the home of the launch");
    let own = own.to_str().expect("a home of text");
    let other = std::env::var(OTHER).expect("the second home");
    for point in GIVEN {
        for (words, tag) in [
            (vec![HOME_WORD, &other], "setup of a second home"),
            (vec![], "setup of the default home"),
            (vec![HOME_WORD, own], "setup by its word"),
            (vec![HOME_WORD, own, LAUNCHED_WORD], "launch by its word"),
        ] {
            let mut command = command(None, &hook_words(&words));
            command.env_remove(HOME_VAR);
            run(command, point, "one", &format!("{tag} at {}", point.name()));
        }
    }
}

/// The second harness, which resumes the session of the first and inherits its variable. It has no
/// hook of the launch. It waits until the process that started it is gone.
fn second() {
    let starter = std::env::var(STARTER).expect("the process that started it");
    let parent = until("the system names another parent", || {
        parent().filter(|parent| *parent != starter)
    });
    for point in GIVEN {
        hook(
            None,
            &[],
            point,
            "one",
            &format!("second at {}", point.name()),
        );
    }
    for shell in shells() {
        let tag = format!("second in {}", shell.name);
        hook(Some(&shell), &[], GIVEN[0], "one", &tag);
    }
    let file = folder().join(SECOND);
    let beside = file.with_extension("new");
    std::fs::write(&beside, parent).expect("the parent is written");
    std::fs::rename(&beside, &file).expect("the file is in its place");
}

/// The parent of this process. Windows names no other parent once the first is gone, so there is
/// nothing to wait for there.
fn parent() -> Option<String> {
    #[cfg(unix)]
    {
        Some(std::os::unix::process::parent_id().to_string())
    }
    #[cfg(not(unix))]
    {
        Some("not asked".to_owned())
    }
}

/// A shell that runs a hook and stays its parent until the hook ended.
struct Shell {
    name: &'static str,
    program: PathBuf,
}

/// The shells of the node in which a harness may run a command: `sh` on Linux and macOS, and on
/// Windows `cmd`, and Git Bash where it is installed.
fn shells() -> Vec<Shell> {
    #[cfg(windows)]
    {
        let cmd = Shell {
            name: "cmd",
            program: "cmd.exe".into(),
        };
        let bash =
            hive::cli::statusline::git_bash(&|name| std::env::var_os(name), &|file| file.is_file());
        std::iter::once(cmd)
            .chain(bash.map(|program| Shell {
                name: "bash",
                program,
            }))
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![Shell {
            name: "sh",
            program: "/bin/sh".into(),
        }]
    }
}

/// The command that runs the hook with the words `words`, through `shell` where one is named.
fn command(shell: Option<&Shell>, words: &[&str]) -> Command {
    let Some(shell) = shell else {
        let mut command = Command::new(HIVE);
        command.args(words);
        return command;
    };
    let mut command = Command::new(&shell.program);
    #[cfg(windows)]
    if shell.name == "cmd" {
        use std::os::windows::process::CommandExt as _;
        command.raw_arg(format!("/d /s /c \"\"{HIVE}\" {}\"", words.join(" ")));
        return command;
    }
    // The hook is not the last command of its line, so the shell cannot give it its own process.
    command
        .args(["-c", "\"$0\" \"$@\"; exit $?", HIVE])
        .args(words);
    command
}

/// The words of a hook, with `more` after those that every hook has.
fn hook_words<'a>(more: &[&'a str]) -> Vec<&'a str> {
    ["hook", "claude-code"]
        .into_iter()
        .chain(more.iter().copied())
        .collect()
}

/// Runs a hook of the home of the environment, through `shell` where one is named, with the words
/// `more`, as [`run`] runs it.
fn hook(shell: Option<&Shell>, more: &[&str], point: HookPoint, session: &str, tag: &str) {
    run(command(shell, &hook_words(more)), point, session, tag);
}

/// Runs `command` as a hook of this process, a harness: with an input of the session `session` at
/// `point`, whose folder `tag` says which one it is. The hook ends with 0 and says nothing.
fn run(mut command: Command, point: HookPoint, session: &str, tag: &str) {
    let input = serde_json::json!({
        "session_id": session,
        "cwd": tag,
        "hook_event_name": point.name(),
    });
    let mut child = command
        .env("CLAUDE_PID", std::process::id().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{tag}: the hook starts: {error}"));
    child
        .stdin
        .take()
        .expect("the input of the hook")
        .write_all(input.to_string().as_bytes())
        .expect("the hook takes its input");
    let ran = child.wait_with_output().expect("the hook ends");
    assert!(
        ran.status.success() && ran.stdout.is_empty(),
        "{tag}: {ran:?}"
    );
}

/// What `look` finds, within [`WAIT`].
fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(!deadline.passed(), "not within {WAIT:?}: {what}");
        let _ = pause.recv_timeout(TICK);
    }
}

/// What the session writes, which nobody reads here.
struct Unread;

impl Lines for Unread {
    fn line(&self, _: u64, _: &[u8]) {}
}

/// The session of the test in the folder `process`, ended with the test.
struct Session {
    spawn: KeeperSpawn,
    process: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.spawn.end(&self.process);
    }
}

/// In a session that Hive launched, each input comes once at a point at which the launch gave a hook:
/// from the hook of the launch, whether the harness runs its hooks directly or through a shell, and
/// also after a `/clear`. The hook of setup hands over what no hook of the launch does: an input at
/// another point, every input of a second harness that resumed the same session, also where the
/// keeper took that harness up as its own child, and each input for a home whose daemon did not launch
/// the session.
#[test]
fn an_input_comes_once_and_that_of_a_second_harness_comes_too() {
    let home = Home::new("launched-hook").expect("a home of the test");
    let folder = home.folder().join(SESSIONS).join("one");
    std::fs::create_dir_all(home.folder().join(SESSIONS)).expect("the folder of the sessions");
    let other = Home::new("launched-hook-other").expect("a second home of the test");
    let user = Home::new("launched-hook-user").expect("a folder of the user");
    let default = user.folder().join(".hive");
    std::fs::create_dir(&default).expect("the default home");
    let text = |value: OsString| value.into_string().expect("a value of text");
    let said = Launched::new("one", &text(folder.clone().into()), GIVEN);
    let user = text(user.folder().into());
    // It adds to an empty plan, so a field that a plan gets later leaves this test as it is.
    let mut env = EnvPlan::default();
    env.set.extend(
        [
            (ROLE, "harness".to_owned()),
            (FOLDER, text(folder.clone().into())),
            (HOME_VAR, text(home.folder().into())),
            (LAUNCHED_SESSION, said.text()),
            (OTHER, text(other.folder().into())),
            (USER[0], user.clone()),
            (USER[1], user),
        ]
        .map(|(name, value)| (name, EnvValue::Text(value))),
    );
    let program = std::env::current_exe().expect("the path of the test");
    let plan = Plan {
        program: program.clone(),
        args: ["helper", "--exact", "--ignored"].map(str::to_owned).into(),
        env,
        dir: home.folder().to_owned(),
        folder: folder.clone(),
        session: ExternalId::from_reported("one").expect("an id"),
    };
    let (tells, ends) = mpsc::channel();
    let words = ["helper", "--exact", "--ignored", "--test-threads=1"];
    let spawn = KeeperSpawn::new(
        program,
        words.map(OsString::from).into(),
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
    .with_var(ROLE, "keeper")
    .with_ends(Arc::new(move |_, code| {
        let _ = tells.send(code);
    }));
    let process = spawn.start(&plan, Arc::new(Unread));
    let process = process.expect("the session starts under its keeper");
    let session = Session { spawn, process };
    let reach = std::fs::read(folder.join(REACH)).expect("the reach of the keeper");
    let keeper = serde_json::from_slice::<Reach>(&reach)
        .expect("it reads")
        .keeper;
    let ended = ends.recv_timeout(WAIT);
    assert_eq!(ended, Ok(Some(0)), "{}", told(&folder));
    until("the keeper ends", || {
        (runs(keeper) == Ok(false)).then_some(())
    });
    drop(session);

    let mut expected = vec![
        "launch".to_owned(),
        "launch after a clear".to_owned(),
        "setup elsewhere".to_owned(),
        "second at PermissionRequest".to_owned(),
        "second at Stop".to_owned(),
        "launch by its word at PermissionRequest".to_owned(),
        "launch by its word at Stop".to_owned(),
    ];
    for shell in shells() {
        expected.push(format!("launch in {}", shell.name));
        expected.push(format!("second in {}", shell.name));
    }
    expected.sort();
    assert_eq!(came(home.folder()), expected, "{}", told(&folder));
    for (home, of) in [(other.folder(), "a second"), (&default, "the default")] {
        assert_eq!(
            came(home),
            GIVEN.map(|point| format!("setup of {of} home at {}", point.name())),
            "each input of the session comes to {of} home too"
        );
    }

    if cfg!(target_os = "linux") {
        assert_eq!(
            std::fs::read_to_string(folder.join(SECOND)).expect("the parent of the second harness"),
            keeper.to_string(),
            "the keeper takes up the second harness, whose starter is gone"
        );
    }
}

/// The names of the inputs that the spool of `home` holds, sorted.
fn came(home: &Path) -> Vec<String> {
    let mut came: Vec<String> = spool::waiting(home)
        .expect("the spool reads")
        .iter()
        .map(|hook| {
            let body = spool::read(hook).expect("an input of the spool");
            let input: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
            input["cwd"]
                .as_str()
                .expect("the name of the input")
                .to_owned()
        })
        .collect();
    came.sort();
    came
}

/// What the harness wrote, for the message of a failure.
fn told(folder: &Path) -> String {
    [keeper::STREAM, ERRORS]
        .map(|name| std::fs::read_to_string(folder.join(name)).unwrap_or_default())
        .join("\n")
}
