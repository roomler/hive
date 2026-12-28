//! The tests of the status line command, against the daemon of a test of the shim
//! (`cli/hook/tests.rs`).

use std::io::Write as _;
use std::process::Stdio;
use std::sync::mpsc;

use hive_testkit::runner::process::Deadline;

use hive_claude::setup::{Made, Record};
use hive_testkit::runner::home::Home;

use super::*;
use crate::cli::hook::tests::{Daemon, ENDS_WITHIN, GO_ON, answer};
use crate::daemon::sources::process;
use crate::daemon::stamp::SEED_BYTES;
use crate::setup::claude::record::write;
use crate::setup::claude::record_folder;

/// The key of the profile of a test.
const KEY: &str = "0123456789abcdef";

/// The input of the status line of a test: of the session `one`, with a cost.
fn input(cost: &str, duration: u64) -> Vec<u8> {
    format!(
        r#"{{"session_id":"one","version":"2.1.346","model":{{"id":"claude-opus-5-5"}},"cost":{{"total_cost_usd":{cost},"total_duration_ms":{duration}}}}}"#
    )
    .into_bytes()
}

/// What the status line of a test takes from around it: `shell`, a stamp, a wait long enough
/// that a loaded machine does not miss an answer that its daemon gave at once, and the hold of a
/// child made, which puts the process of the tests in no job.
fn around(shell: Shell) -> Around {
    Around {
        shell,
        stamp: Some(Stamp {
            at: hive_core::time::Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
            seed: [3; SEED_BYTES],
        }),
        wait: crate::cli::hook::tests::HEARD_WITHIN,
        hold: Hold::OnceMade,
        within: false,
    }
}

/// The shell of the status line on this machine, as the harness finds it.
fn shell_here() -> Shell {
    shell(git_bash(&|name| std::env::var_os(name), &Path::is_file))
}

/// The shells of the tests: the one that the harness finds here, and on Windows PowerShell as well.
fn shells() -> Vec<Shell> {
    let mut shells = vec![shell_here()];
    if cfg!(windows) && shells[0] != Shell::PowerShell {
        shells.push(Shell::PowerShell);
    }
    shells
}

/// A person's status line command in `shell` that prints its input, a row in bold and a byte that
/// is no UTF-8, with no line end after it.
fn persons(shell: &Shell) -> &'static str {
    match shell {
        Shell::Sh | Shell::GitBash(_) => r"cat; printf '\n\033[1m%s\033[0m \377' row",
        Shell::PowerShell => {
            "$o = [Console]::OpenStandardOutput(); [Console]::OpenStandardInput().CopyTo($o); \
             $o.Write([byte[]](10, 27, 91, 49, 109, 114, 111, 119, 27, 91, 48, 109, 32, 255), 0, 14)"
        }
    }
}

/// What that command prints for `input`.
fn printed(input: &[u8]) -> Vec<u8> {
    let mut printed = input.to_vec();
    printed.extend_from_slice(b"\n\x1b[1mrow\x1b[0m \xff");
    printed
}

/// Records `command` as the person's status line of the profile of the tests in `home`, as setup
/// records it.
fn record(home: &Path, command: &str) {
    let key = ProfileKey::try_from(KEY.to_owned()).expect("a key");
    write(
        &OsFiles,
        &record_folder(home, &key),
        &Record {
            before: Some(b"{}".to_vec()),
            after: b"{}".to_vec(),
            chained: Some(serde_json::to_vec(command).expect("a JSON string")),
            made: Made::default(),
        },
    )
    .expect("the record is written");
}

/// The status line of the profile of the tests in `home`, on `input`: what it did, and what it
/// printed.
fn show_in(home: Option<&Path>, input: &[u8], around: &Around) -> (Shown, Vec<u8>) {
    let mut output = Vec::new();
    let shown = show(KEY, home, &mut &input[..], &mut output, around);
    (shown, output)
}

#[test]
fn the_persons_status_line_prints_as_before() {
    let line = input("0.25", 1);
    for shell in shells() {
        let home = Home::new("status").expect("a home of the test");
        record(home.folder(), persons(&shell));
        // As the harness ran it before setup: the same command in the same shell.
        let mut before = command(&shell, persons(&shell))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("{shell:?} does not start: {why}"));
        before
            .stdin
            .take()
            .expect("an input")
            .write_all(&line)
            .expect("the input is written");
        let before = before.wait_with_output().expect("the command ends").stdout;
        assert_eq!(before, printed(&line), "{shell:?}: the command of the test");
        assert_eq!(
            show_in(Some(home.folder()), &line, &around(shell.clone())),
            (
                Shown {
                    posted: Posted::NotTaken,
                    ran: true
                },
                before
            ),
            "{shell:?}: the person's line, byte for byte, where no daemon runs"
        );
    }
}

#[test]
fn a_down_daemon_leaves_the_status_line_as_before() {
    let line = input("0.25", 1);
    let shell = shell_here();
    // A daemon that holds the post and never answers, so the status line waits its bound. The person
    // has no command yet, so that no shell starts, which takes seconds on a loaded machine: the wait
    // is that of the post alone.
    let holding = Daemon::start(None);
    let waits = Around {
        wait: POST_MOST,
        ..around(shell.clone())
    };
    let (home, held, bound) = (
        holding.home.folder().to_owned(),
        line.clone(),
        waits.clone(),
    );
    let (said, came) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = said.send(show_in(Some(&home), &held, &bound));
    });
    // A channel timeout: far past the bound of the post on a loaded machine, and below the hold of the
    // daemon.
    let shown = came.recv_timeout(ENDS_WITHIN).unwrap_or_else(|_| {
        panic!(
            "the status line still waits for a daemon that holds its post: it waits {POST_MOST:?}"
        )
    });
    assert_eq!(
        shown,
        (
            Shown {
                posted: Posted::NotTaken,
                ran: false
            },
            Vec::new()
        )
    );
    assert!(
        holding
            .heard()
            .contains(&format!("POST {STATUSLINE}{HARNESS} ")),
        "the daemon heard the post"
    );
    assert!(
        !reading_file(holding.home.folder(), "one").exists(),
        "a reading that no daemon took is not kept"
    );
    // The person's command prints its line beside such a daemon, however long its shell takes.
    let beside = Daemon::start(None);
    record(beside.home.folder(), persons(&shell));
    assert_eq!(
        show_in(Some(beside.home.folder()), &line, &waits),
        (
            Shown {
                posted: Posted::NotTaken,
                ran: true
            },
            printed(&line)
        )
    );
    // A daemon that refuses.
    let refusing = Daemon::start(Some(answer("503 Service Unavailable", GO_ON)));
    assert_eq!(
        show_in(Some(refusing.home.folder()), &line, &waits).0,
        Shown {
            posted: Posted::NotTaken,
            ran: false
        }
    );
    assert!(!reading_file(refusing.home.folder(), "one").exists());
}

#[test]
fn the_status_line_posts_its_input_in_an_envelope_that_names_the_profile() {
    let line = input("0.25", 1);
    let daemon = Daemon::start(Some(answer("200 OK", GO_ON)));
    assert_eq!(
        show_in(Some(daemon.home.folder()), &line, &around(shell_here())),
        (
            Shown {
                posted: Posted::Taken,
                ran: false
            },
            Vec::new()
        ),
        "with no record, the status line prints nothing, as the harness shows no line"
    );
    let heard = daemon.heard();
    let stamp = around(Shell::Sh).stamp.expect("a stamp").text();
    for line in [
        format!("POST {STATUSLINE}{HARNESS} HTTP/1.1\r\n"),
        format!("{STAMP}: {stamp}\r\n"),
    ] {
        assert!(heard.contains(&line), "the post has {line:?}: {heard}");
    }
    let body = heard.split("\r\n\r\n").nth(1).expect("a body");
    assert_eq!(
        body,
        format!(
            "{{\"profile\":\"{KEY}\",\"status\":{}}}",
            String::from_utf8_lossy(&line)
        ),
        "the input stands in the envelope as it came"
    );
}

#[test]
fn a_reading_is_posted_once_until_it_changes_or_its_session_ends() {
    let daemon = Daemon::start(Some(answer("200 OK", GO_ON)));
    let home = daemon.home.folder();
    let around = around(shell_here());
    let posted = |line: &[u8]| show_in(Some(home), line, &around).0.posted;
    assert_eq!(posted(&input("0.25", 1)), Posted::Taken);
    assert!(reading_file(home, "one").exists());
    // The daemon of the test took its one connection: a post now would find none.
    assert_eq!(
        posted(&input("0.25", 1)),
        Posted::Same,
        "the same reading is not posted again"
    );
    assert_eq!(
        posted(&input("0.25", 2)),
        Posted::Same,
        "a change of a key that the reading does not take is the same reading"
    );
    assert_eq!(
        posted(&input("0.50", 2)),
        Posted::NotTaken,
        "a change of a key that the reading takes is posted"
    );
    // The hook of the end of the session removes its file.
    let end =
        br#"{"hook_event_name":"SessionEnd","session_id":"one","reason":"prompt_input_exit"}"#;
    let mut output = Vec::new();
    let _ = crate::cli::hook::deliver(
        HARNESS,
        home,
        &mut &end[..],
        &mut output,
        &crate::cli::hook::Around {
            stamp: around.stamp,
            harness: None,
            wait: POST_MOST,
            waited: POST_MOST,
            made: None,
            bound: crate::daemon::spool::BOUND,
            launched: None,
            stated: None,
            closed: crate::rules::fallback::CLOSED_WAIT,
        },
    );
    assert!(
        !reading_file(home, "one").exists(),
        "the end of the session removes the file of its reading"
    );
    assert_eq!(
        posted(&input("0.25", 1)),
        Posted::NotTaken,
        "a session whose file is gone is posted again"
    );
}

#[test]
fn an_input_that_is_no_json_is_not_posted_and_the_persons_line_still_prints() {
    let shell = shell_here();
    let daemon = Daemon::start(Some(answer("200 OK", GO_ON)));
    record(daemon.home.folder(), persons(&shell));
    let line = b"not json".to_vec();
    assert_eq!(
        show_in(Some(daemon.home.folder()), &line, &around(shell)),
        (
            Shown {
                posted: Posted::NotRead,
                ran: true
            },
            printed(&line)
        )
    );
    assert!(daemon.heard.try_recv().is_err(), "nothing was posted");
}

#[test]
fn with_no_home_nothing_is_posted_and_nothing_printed() {
    assert_eq!(
        show_in(None, &input("0.25", 1), &around(shell_here())),
        (
            Shown {
                posted: Posted::NoHome,
                ran: false
            },
            Vec::new()
        )
    );
    let mut output = Vec::new();
    assert_eq!(
        run(KEY, None, &mut &b"{}"[..], &mut output),
        ExitCode::SUCCESS
    );
    assert_eq!(output, Vec::<u8>::new());
}

/// A status line that runs inside another one leaves the person's command, the reading and the
/// print to that one.
#[test]
fn a_status_line_inside_another_runs_posts_and_prints_nothing() {
    let home = Home::new("status").expect("a home of the test");
    record(home.folder(), "echo the-persons-line");
    let within = Around {
        within: true,
        ..around(shell_here())
    };
    assert_eq!(
        show_in(Some(home.folder()), &input("0.25", 1), &within),
        (
            Shown {
                posted: Posted::Within,
                ran: false
            },
            Vec::new()
        )
    );
}

#[test]
fn git_bash_is_found_where_the_harness_finds_it() {
    let found = |env: &[(&str, &str)], files: &[&str]| {
        let env: Vec<(String, OsString)> = env
            .iter()
            .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
            .collect();
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        git_bash(
            &|name| {
                env.iter()
                    .find(|(named, _)| named == name)
                    .map(|(_, value)| value.clone())
            },
            &|path| files.iter().any(|file| file == path),
        )
    };
    let bash = |root: &str| Path::new(root).join("bin").join("bash.exe");
    let separator = if cfg!(windows) { ";" } else { ":" };
    let named = "/opt/tools/bash.exe";
    assert_eq!(
        found(&[("CLAUDE_CODE_GIT_BASH_PATH", named)], &[named]),
        Some(PathBuf::from(named)),
        "the path that the variable names"
    );
    let cmd = Path::new("/tools/git").join("cmd");
    let path = format!("/elsewhere{separator}{}", cmd.display());
    let git = cmd.join("git.exe");
    let in_bin = bash("/tools/git");
    assert_eq!(
        found(
            &[
                ("CLAUDE_CODE_GIT_BASH_PATH", "/nothing/bash.exe"),
                ("PATH", &path)
            ],
            &[
                git.to_str().expect("a path"),
                in_bin.to_str().expect("a path")
            ]
        ),
        Some(in_bin),
        "beside the git.exe of the PATH, where the variable names no file"
    );
    let installed = Path::new("/apps").join("Programs").join("Git");
    let installed_bash = installed.join("bin").join("bash.exe");
    assert_eq!(
        found(
            &[("LOCALAPPDATA", "/apps")],
            &[installed_bash.to_str().expect("a path")]
        ),
        Some(installed_bash),
        "where Git for Windows installs itself for one user"
    );
    assert_eq!(found(&[("PATH", "/elsewhere")], &[]), None, "none");
    assert_eq!(
        shell(None),
        if cfg!(windows) {
            Shell::PowerShell
        } else {
            Shell::Sh
        }
    );
}

#[test]
fn powershell_takes_its_command_in_base64_of_utf16() {
    assert_eq!(encoded("dir"), "ZABpAHIA");
    assert_eq!(encoded("ab"), "YQBiAA==");
    assert_eq!(encoded(""), "");
}

/// The variable of the environment that makes a run of this test binary a process of
/// [`a_status_line_ended_as_its_child_starts_leaves_no_child`]: it names the folder of that test.
const HELD_VAR: &str = "HIVE_TEST_HELD_CHILD";

/// The file of that folder into which the person's command writes the id of its process.
const CHILD_ID: &str = "child";

/// The most that the test of the hold waits for a process to start or to end.
const HELD_WAIT: Duration = Duration::from_secs(60);

/// Looks at `ready` until it gives a value, with a pause of a few milliseconds between two looks,
/// a channel timeout, within [`HELD_WAIT`].
fn until<T>(mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Deadline::after(HELD_WAIT);
    let (_ticking, ticks) = mpsc::channel::<()>();
    loop {
        if let Some(value) = ready() {
            return Some(value);
        }
        if deadline.passed() {
            return None;
        }
        let _ = ticks.recv_timeout(Duration::from_millis(10));
    }
}

/// The id of the process that the person's command of the test of the hold wrote into `folder`.
fn child_id(folder: &Path) -> Option<u32> {
    std::fs::read_to_string(folder.join(CHILD_ID))
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The words that run the test `name` of this binary alone, ignored as it is.
fn alone(name: &str) -> [String; 5] {
    [
        "--exact".to_owned(),
        format!("cli::statusline::tests::{name}"),
        "--ignored".to_owned(),
        "--nocapture".to_owned(),
        "--test-threads=1".to_owned(),
    ]
}

/// The person's command of [`a_status_line_ended_as_its_child_starts_leaves_no_child`], where this
/// binary runs as it: it writes the id of its process, and waits for its end, which nothing but
/// the end of the status line that started it brings. In any other run it does nothing.
#[test]
#[ignore = "a process of a test: the test of the hold of the child runs it"]
fn a_persons_command_that_waits() {
    let Some(folder) = std::env::var_os(HELD_VAR) else {
        return;
    };
    std::fs::write(
        Path::new(&folder).join(CHILD_ID),
        std::process::id().to_string(),
    )
    .expect("the id is written");
    let (_held, never) = mpsc::channel::<()>();
    let _ = never.recv();
}

/// The status line of [`a_status_line_ended_as_its_child_starts_leaves_no_child`], where this
/// binary runs as it: it holds the person's command as the binary's own command does, and once the
/// person's command runs, and before the status line knows it, it ends as the harness ends it: on
/// Windows its process ends, and elsewhere a `SIGTERM` asks it to end. In any other run it does
/// nothing.
#[test]
#[ignore = "a process of a test: the test of the hold of the child runs it"]
#[allow(
    unsafe_code,
    reason = "the call of the system that sends a signal to this process, which the standard library does not give"
)]
fn a_status_line_that_ends_as_its_child_starts() {
    let Some(folder) = std::env::var_os(HELD_VAR) else {
        return;
    };
    let folder = PathBuf::from(folder);
    child::end_with_this_process();
    let shell = shell_here();
    let this = std::env::current_exe().expect("the path of this test");
    let this = this.to_string_lossy().replace('\\', "/");
    let words = alone("a_persons_command_that_waits").join(" ");
    let persons = match shell {
        Shell::Sh | Shell::GitBash(_) => format!("'{this}' {words}"),
        Shell::PowerShell => format!("& '{this}' {words}"),
    };
    let _running = child::Running::start_with(&shell, &persons, b"{}", Hold::FromTheStart, |_| {
        let _ = until(|| child_id(&folder));
        #[cfg(windows)]
        std::process::exit(0);
        #[cfg(unix)]
        {
            // SAFETY: `raise` sends a signal to this process, whose handler is set.
            unsafe {
                libc::raise(libc::SIGTERM);
            }
        }
    });
    panic!("the status line runs on after its end");
}

/// A status line that the harness ends once the person's command runs, and before the status line
/// knows it, leaves no process of the person's command: on Windows the command is in the job from
/// its start, and elsewhere the end waits until the status line knows the group of the command,
/// and then ends it (`child.rs`).
#[test]
fn a_status_line_ended_as_its_child_starts_leaves_no_child() {
    let home = Home::new("held").expect("a home of the test");
    let folder = home.folder();
    let mut status = Command::new(std::env::current_exe().expect("the path of this test"))
        .args(alone("a_status_line_that_ends_as_its_child_starts"))
        .env(HELD_VAR, folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the status line of the test does not start: {why}"));
    let ended = until(|| status.try_wait().ok().flatten());
    let id = child_id(folder);
    let first = id.and_then(process);
    let gone = until(|| {
        first
            .is_none_or(|first| process(first.id) != Some(first))
            .then_some(())
    });
    if ended.is_none() || gone.is_none() {
        let _ = status.kill();
        if let Some(id) = id {
            let id = id.to_string();
            let _ = if cfg!(windows) {
                Command::new("taskkill").args(["/F", "/PID", &id]).status()
            } else {
                Command::new("kill").args(["-KILL", &id]).status()
            };
        }
    }
    assert!(
        ended.is_some(),
        "the status line did not end within {HELD_WAIT:?}"
    );
    assert!(id.is_some(), "the person's command did not start");
    assert!(
        gone.is_some(),
        "the person's command still runs {HELD_WAIT:?} after the status line ended"
    );
}

/// The variable of the environment that makes a run of this test binary the status line of
/// [`a_status_line_whose_shell_cannot_start_still_posts`]: it names the home of that test.
const NO_SHELL_VAR: &str = "HIVE_TEST_NO_SHELL";

/// The file of that home into which that status line writes what it did.
const SHOWN: &str = "shown";

/// The status line of [`a_status_line_whose_shell_cannot_start_still_posts`], where this binary
/// runs as it: it holds the person's command from its start, as the binary's own command does, in
/// a shell that is not there, and writes what it did into the home of the test. In any other run
/// it does nothing.
#[test]
#[ignore = "a process of a test: the test of a shell that cannot start runs it"]
fn a_status_line_whose_shell_is_not_there() {
    let Some(home) = std::env::var_os(NO_SHELL_VAR) else {
        return;
    };
    let home = PathBuf::from(home);
    let around = Around {
        shell: Shell::GitBash(home.join("no-shell").join("bash.exe")),
        hold: Hold::FromTheStart,
        ..around(shell_here())
    };
    let (shown, printed) = show_in(Some(&home), &input("0.25", 1), &around);
    std::fs::write(
        home.join(SHOWN),
        format!("{shown:?}, {} bytes printed", printed.len()),
    )
    .expect("what the status line did is written");
}

/// A status line whose person's command cannot start, as where its shell is not there, still
/// posts its reading and ends by itself, having printed nothing: on Windows the status line lets
/// go of the job that holds it from before the start of the command, whose close would end it
/// (`child.rs`).
#[test]
fn a_status_line_whose_shell_cannot_start_still_posts() {
    let daemon = Daemon::start(Some(answer("200 OK", GO_ON)));
    let home = daemon.home.folder();
    record(home, "echo mine");
    let mut status = Command::new(std::env::current_exe().expect("the path of this test"))
        .args(alone("a_status_line_whose_shell_is_not_there"))
        .env(NO_SHELL_VAR, home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the status line of the test does not start: {why}"));
    let ended = until(|| status.try_wait().ok().flatten());
    if ended.is_none() {
        let _ = status.kill();
    }
    assert!(
        ended.is_some_and(|code| code.success()),
        "the status line ends by itself and well within {HELD_WAIT:?}: {ended:?}"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(SHOWN)).ok().as_deref(),
        Some("Shown { posted: Taken, ran: false }, 0 bytes printed"),
        "the status line went on past the command that did not start"
    );
    assert!(
        daemon
            .heard()
            .contains(&format!("POST {STATUSLINE}{HARNESS} ")),
        "the daemon heard the post"
    );
}

/// A status line whose words name no profile in the form that setup writes ends with the code 0
/// and writes nothing, in a home or in none, and builds no parser: the shim never fails its
/// harness, whatever words follow `statusline`.
#[test]
fn a_status_line_in_another_form_ends_with_0_and_writes_nothing() {
    let nobody = Home::new("statusline").expect("a home of the test");
    let before = crate::cli::words::engine::BUILT.with(std::cell::Cell::get);
    for words in [
        &["statusline"][..],
        &["statusline", "--profile"],
        &["statusline", "--home", "elsewhere"],
        &["statusline", "--profile", KEY, "extra"],
        &["statusline", "--home", "elsewhere", "--profile", KEY],
    ] {
        for home in [Some(nobody.folder()), None] {
            assert_eq!(
                crate::cli::tests::ran(words, home),
                (ExitCode::SUCCESS, String::new(), String::new()),
                "hive {} ({home:?})",
                words.join(" ")
            );
        }
    }
    assert_eq!(
        crate::cli::words::engine::BUILT.with(std::cell::Cell::get),
        before,
        "the status line built a parser"
    );
}
