//! The daemon and the shim of the hooks have no console on Windows where they are started without
//! one, and so no window of one: the console allocation policy of the manifest at work, which
//! `manifest.rs` reads.

use std::io::Write as _;
use std::os::windows::process::CommandExt as _;
use std::process::{Child, Command, Stdio};

use hive::daemon::home::HOME_VAR;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};

use super::commands::{Started, answering, hive, run, until};

/// The variable under which the test runs again as a process without a console, which starts the
/// programs as the Task Scheduler does. Unset, the test starts itself so.
const WITHOUT: &str = "HIVE_TEST_WITHOUT_A_CONSOLE";

/// The build of Windows 11 24H2 and Windows Server 2025, the first that reads the policy.
const READS_THE_POLICY: u32 = 26_100;

/// How many bytes the test hands a hook: more than a pipe of the standard library holds, so that
/// the shim has read some of them once they are written, and fewer than it reads at most.
const MORE_THAN_A_PIPE: usize = 1024 * 1024;

/// What a process has for a console.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Console {
    /// None.
    None,
    /// One without a window.
    Hidden,
    /// One with a window.
    Window,
}

/// The console of `child`, which runs. The process of the test has none of its own: it joins that
/// of the child for a moment.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that join the console of another process, which the standard library does not give"
)]
fn console_of(child: &mut Child) -> Console {
    use windows_sys::Win32::Foundation::ERROR_INVALID_HANDLE;
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};

    // SAFETY: the calls take an id and nothing else, and change the console of this process alone.
    let console = unsafe {
        if AttachConsole(child.id()) == 0 {
            // Windows gives this error for a process that has no console, and another one for a
            // process that is not there.
            let error = std::io::Error::last_os_error();
            assert_eq!(
                error.raw_os_error(),
                i32::try_from(ERROR_INVALID_HANDLE).ok(),
                "the console of the process {}: {error}",
                child.id()
            );
            Console::None
        } else {
            let window = GetConsoleWindow();
            FreeConsole();
            if window.is_null() {
                Console::Hidden
            } else {
                Console::Window
            }
        }
    };
    assert!(
        matches!(child.try_wait(), Ok(None)),
        "the process ran while its console was read"
    );
    console
}

/// The build of this Windows, as `ver` of the command shell names it: `10.0.<build>.<revision>`.
fn build() -> u32 {
    let said = Command::new("cmd.exe")
        .args(["/d", "/c", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("the command shell says its version");
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    said.split_once("10.0.")
        .and_then(|(_, rest)| rest.split(|sign: char| !sign.is_ascii_digit()).next())
        .and_then(|build| build.parse().ok())
        .unwrap_or_else(|| panic!("the version of Windows names no build: {said:?}"))
}

/// A shim of a hook of Claude Code in the home, started with `flags`, that waits for the end of its
/// input.
fn hook(home: &Started, flags: u32) -> Child {
    let mut shim = Command::new(hive())
        .args(["hook", "claude-code"])
        .env(HOME_VAR, &home.folder)
        .creation_flags(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the shim starts");
    shim.stdin
        .as_mut()
        .expect("the pipe of the input")
        .write_all(&vec![b' '; MORE_THAN_A_PIPE])
        .expect("the shim reads its input");
    shim
}

/// The console of a hook started with `flags`, read while the shim waits for the end of its input.
fn console_of_a_hook(home: &Started, flags: u32) -> Console {
    let mut shim = hook(home, flags);
    let console = console_of(&mut shim);
    // The end of the input ends the shim.
    drop(shim.stdin.take());
    let ended = shim.wait().expect("the shim ends");
    assert!(ended.success(), "the shim never fails the harness: {ended}");
    console
}

/// Started from a process without a console and with no flag, as the Task Scheduler starts the
/// starter of the daemon at logon and as a program with windows alone may start a hook, none has a
/// console, so none opens a window. A hook started with `CREATE_NO_WINDOW` has a console that is hidden, by
/// which the test knows that it sees one. The daemon and its starter have none on any Windows, since each lets go
/// of the one that an older Windows gives it; a hook has none where Windows reads the policy.
#[test]
fn neither_the_daemon_nor_a_hook_opens_a_console() {
    if std::env::var_os(WITHOUT).is_none() {
        let again = Command::new(std::env::current_exe().expect("the program of the test"))
            .args([
                "--exact",
                "console::neither_the_daemon_nor_a_hook_opens_a_console",
                "--nocapture",
            ])
            .env(WITHOUT, "1")
            .creation_flags(DETACHED_PROCESS)
            .stdin(Stdio::null())
            .output()
            .expect("the test starts itself without a console");
        assert!(
            again.status.success(),
            "without a console: {}{}",
            String::from_utf8_lossy(&again.stdout),
            String::from_utf8_lossy(&again.stderr)
        );
        return;
    }

    let home = Started::new("console");
    assert_eq!(console_of_a_hook(&home, CREATE_NO_WINDOW), Console::Hidden);
    if build() >= READS_THE_POLICY {
        assert_eq!(
            console_of_a_hook(&home, 0),
            Console::None,
            "a hook opened a console: look at the manifest in crates/hive/build.rs"
        );
    }

    // Started with a console that is hidden, each has none, since it let go of it.
    for (word, flags) in [
        ("--detached", 0),
        ("--again", 0),
        ("--again", CREATE_NO_WINDOW),
    ] {
        let mut daemon = Command::new(hive())
            .args(["daemon", word, "--home"])
            .arg(&home.folder)
            .creation_flags(flags)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the daemon starts");
        assert!(
            until(|| answering(&home.folder).is_some()),
            "the daemon answers"
        );
        assert_eq!(console_of(&mut daemon), Console::None, "{word}");
        let stopped = run(&home.folder, &["daemon", "stop"]);
        assert_eq!(stopped.code(), Some(0), "{stopped:?}");
        let ended = daemon.wait().expect("it ends");
        assert!(ended.success(), "{word}: {ended}");
    }
}
