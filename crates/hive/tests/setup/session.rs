//! Setup in the shell of a session: what would start the daemon there is refused before anything is made
//! or stopped, and what goes on has the system start it. On Linux a stand-in of `systemctl` is the manager
//! of the user, so that no test asks the real one.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use hive::daemon::command::START_IN_SESSION;
use hive::setup::serving::{Serving, serving};
use hive_testkit::runner::server::Daemon;

use crate::prefix::{Folders, older_build, outcome, this_build};
use crate::{said, starts};

/// How long the harness of the test has to start and to end.
const HARNESS_MOST: Duration = Duration::from_secs(60);

/// The folders of a test, and a process that runs the program `claude`, as the harness of a session does:
/// the program of the test under that name, as a daemon of another home.
struct Session {
    folders: Folders,
    harness: Daemon,
}

impl Session {
    fn new(word: &str) -> Self {
        let folders = Folders::new(word);
        let claude = folders.test.folder().join("claude");
        fs::create_dir_all(&claude).expect("a folder");
        let file = claude.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        let held = starts();
        fs::copy(this_build(), &file).expect("the program under another name");
        drop(held);
        let harness = Daemon::start_with(HARNESS_MOST, |home| {
            let mut command = Command::new(&file);
            command
                .args(["daemon", "--until-stdin-ends"])
                .env("HIVE_HOME", home);
            command
        })
        .expect("the harness runs");
        Self { folders, harness }
    }

    /// Runs `hive setup` of `program` with `words` in the shell of the session. With `reached`, the start
    /// at logon is the stand-in ([`stand_in`]), and without it there is none on Linux.
    fn setup(&self, program: &Path, words: &[&str], reached: bool) -> Output {
        let at = |name: &str| self.folders.test.folder().join(name);
        let mut command = Command::new(program);
        command
            .args(["setup", "--prefix"])
            .arg(&self.folders.prefix)
            .args(["--no-path", "--no-harness"])
            .args(words)
            .env("HIVE_HOME", &self.folders.home)
            .env("HOME", self.folders.test.folder())
            .env("USERPROFILE", self.folders.test.folder())
            .env("CLAUDE_PID", self.harness.pid().to_string())
            .env_remove(START_IN_SESSION)
            .env_remove("XDG_RUNTIME_DIR");
        if reached {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let path = std::iter::once(at("sbin")).chain(std::env::split_paths(&path));
            command
                .env("PATH", std::env::join_paths(path).expect("a path"))
                .env("XDG_CONFIG_HOME", at("config"))
                .env("XDG_RUNTIME_DIR", at("runtime"));
        }
        let starts = starts();
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("setup starts");
        drop(starts);
        child.wait_with_output().expect("setup ends")
    }

    /// Runs `hive setup` of this build as [`Session::setup`] does. It is refused, for the harness.
    fn refused(&self, words: &[&str], reached: bool) -> String {
        let ran = self.setup(this_build(), words, reached);
        let said = said(&ran);
        assert_eq!(ran.status.code(), Some(1), "{words:?}: {said}");
        let harness = format!("the process {}", self.harness.pid());
        assert!(said.contains(&harness), "{words:?}: {said}");
        assert!(said.contains("setup changes nothing"), "{words:?}: {said}");
        said
    }

    /// What serves the home, what its daemon says of itself, and the installed program.
    fn state(&self) -> (Serving, Vec<u8>, Vec<u8>) {
        let (home, program) = (self.folders.prefix_home(), self.folders.program());
        (
            serving(&home, &program),
            fs::read(home.join("daemon.json")).expect("the daemon names itself"),
            fs::read(program).expect("the program reads"),
        )
    }

    /// Takes all back in the shell of the session, where undo is refused nothing, and ends the harness.
    fn end(mut self, reached: bool) {
        let mut words = vec!["--undo", "--remove-home"];
        if !reached {
            words.push("--no-logon");
        }
        let ran = self.setup(this_build(), &words, reached);
        assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
        assert!(!self.folders.prefix_home().exists(), "{}", said(&ran));
        let _ = self.harness.stop(HARNESS_MOST);
    }
}

/// Setup that would start the daemon in the shell of a session makes nothing, and says so, as its dry run
/// does: with no home yet, and as an update beside a daemon that runs, which goes on. On Linux it is so
/// without `--no-logon` too, where the session reaches no start at logon.
#[test]
fn setup_in_the_shell_of_a_session_makes_nothing() {
    let session = Session::new("setup-session");
    let folders = &session.folders;
    let mut ways = vec![&["--no-logon"][..], &["--no-logon", "--dry-run"]];
    if cfg!(target_os = "linux") {
        ways.push(&[]);
    }
    for words in &ways {
        let said = session.refused(words, false);
        assert!(!folders.prefix.exists(), "{words:?}: {said}");
    }

    let older = older_build(folders);
    outcome(&folders.setup(&older, &["--no-logon", "--no-harness"]), 0);
    let before = session.state();
    assert!(matches!(before.0, Serving::Ours), "{:?}", before.0);
    assert!(before.2 == fs::read(&older).expect("the older binary reads"));
    for words in &ways {
        let said = session.refused(words, false);
        assert!(session.state() == before, "the same daemon goes on: {said}");
    }
    session.end(false);
}

/// The stand-in of `systemctl` in the folder `sbin` of the test: the manager of the user answers but where
/// the file `away` is there, and starts the unit of a home below itself but where the file `masked` is.
#[cfg(target_os = "linux")]
fn stand_in(folder: &Path) {
    use std::os::unix::fs::PermissionsExt as _;

    const TOOL: &str = r#"#!/bin/sh
cd "$(dirname "$0")/.." || exit 1
shift
case "$1" in
show-environment) test ! -e away || { echo 'no medium found' >&2; exit 1; } ;;
daemon-reload|disable) ;;
enable|start)
    test ! -e masked || { echo 'the unit is masked' >&2; exit 1; }
    for unit; do :; done
    unit="config/systemd/user/$unit"
    program=$(sed -n 's/^ExecStart="\([^"]*\)".*/\1/p' "$unit")
    home=$(sed -n 's/^Environment="HIVE_HOME=\(.*\)"$/\1/p' "$unit")
    env -u CLAUDE_PID HIVE_HOME="$home" setsid "$program" daemon --detached </dev/null >/dev/null 2>&1 & ;;
*) echo "not asked for: $*" >&2; exit 1 ;;
esac
"#;
    for made in ["sbin", "config", "runtime/systemd"] {
        fs::create_dir_all(folder.join(made)).expect("a folder");
    }
    fs::write(folder.join("runtime/systemd/private"), "").expect("the socket of the manager");
    let file = folder.join("sbin/systemctl");
    let held = starts();
    fs::write(&file, TOOL).expect("the stand-in");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("it runs");
    drop(held);
}

/// The socket of the manager of the user is there, and the manager does not answer: an update is refused
/// before the daemon is stopped, and neither way sends the person to the other.
#[cfg(target_os = "linux")]
#[test]
fn an_update_in_a_session_asks_the_manager_of_the_user_before_it_stops_anything() {
    let session = Session::new("setup-session-manager");
    let (folders, folder) = (&session.folders, session.folders.test.folder());
    stand_in(folder);
    let older = older_build(folders);
    outcome(&folders.setup(&older, &["--no-logon", "--no-harness"]), 0);
    let before = session.state();
    fs::write(folder.join("away"), "").expect("the manager does not answer");
    for words in [&[][..], &["--dry-run"], &["--no-logon"]] {
        let said = session.refused(words, true);
        assert!(
            said.contains("Nothing starts the daemon at logon"),
            "{said}"
        );
        assert!(!said.contains("Leave --no-logon out"), "{said}");
        assert!(session.state() == before, "the same daemon goes on: {said}");
    }
    fs::remove_file(folder.join("away")).expect("it answers again");
    let said = session.refused(&["--no-logon"], true);
    assert!(said.contains("Leave --no-logon out"), "{said}");
    session.end(true);
}

/// A step that fails between the stop of the daemon and its start leaves one all the same: the system
/// starts it by the start at logon, which the record names. Once that entry stands, setup with
/// `--no-logon` goes on in a session. Where the system starts none, no line names a command that is
/// refused there.
#[cfg(target_os = "linux")]
#[test]
fn a_setup_that_fails_in_a_session_leaves_a_daemon_that_the_system_started() {
    use hive::daemon::kept::read_kept;
    use hive::daemon::sources::{Variable, process, variable};
    use hive::setup::record::{self, LogonDone};

    let session = Session::new("setup-session-again");
    let (folders, folder) = (&session.folders, session.folders.test.folder());
    let home = folders.prefix_home();
    stand_in(folder);
    let older = older_build(folders);
    outcome(&folders.setup(&older, &["--no-logon", "--no-harness"]), 0);
    let before = session.state();
    let process_of_home = || {
        let kept = read_kept(&home).expect("daemon.json reads");
        kept.expect("a daemon wrote it").process
    };
    let first = process_of_home();

    // A folder where the new program goes first, so that it is not placed.
    let way = folders.prefix.join("bin").join("hive.new");
    fs::create_dir_all(way.join("in-the-way")).expect("a folder in the way");
    let ran = session.setup(this_build(), &[], true);
    let text = said(&ran);
    assert_eq!(ran.status.code(), Some(1), "{text}");
    assert!(text.contains("the step place_binary failed"), "{text}");
    assert!(text.contains("started by the start at logon"), "{text}");
    let after = session.state();
    assert!(matches!(after.0, Serving::Ours), "{:?}: {text}", after.0);
    assert!(after.2 == before.2, "the program of before: {text}");
    let second = process_of_home();
    assert_ne!(second, first, "{text}");
    let its = process(second).expect("the daemon runs");
    assert_eq!(variable(its, "CLAUDE_PID"), Variable::Unset, "{text}");
    let record = record::read(&home).expect("the record reads");
    let logon = record.expect("a record").logon;
    assert_eq!(logon, Some(LogonDone::Installed), "{text}");
    fs::remove_dir_all(&way).expect("it goes");

    let ran = session.setup(this_build(), &["--no-logon"], true);
    let text = said(&ran);
    assert_eq!(ran.status.code(), Some(0), "by the entry: {text}");
    let after = session.state();
    assert!(matches!(after.0, Serving::Ours), "{:?}: {text}", after.0);
    assert!(after.2 != before.2, "the new program: {text}");

    fs::write(folder.join("masked"), "").expect("the unit starts no more");
    let ran = session.setup(&older, &[], true);
    let text = said(&ran);
    assert_eq!(ran.status.code(), Some(1), "{text}");
    assert!(text.contains("the unit is masked"), "{text}");
    let by_hand = "starts one in a terminal that no session started: ";
    assert!(text.contains(by_hand), "{text}");
    assert!(!text.contains("--no-logon"), "{text}");
    fs::remove_file(folder.join("masked")).expect("it starts again");
    session.end(true);
}
