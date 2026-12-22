//! The scenario of the check of an install: a case of Claude Code that the fake harness of the
//! test kit plays through the hooks and the status line that setup wrote into a profile, into the
//! daemon that setup started, and what that daemon holds of it afterwards.
//!
//! The fake harness plays a case through the settings file of its configuration folder, as Claude
//! Code runs its hooks and its status line (`hive_testkit::fake::claude::play`), with no network
//! and no model. The case is [`CASE`], a turn with a call of a tool that the person allows, under
//! the session id [`SESSION`], in a folder of the check. Every hook runs the installed binary,
//! which hands its input to the installed daemon, and the status line runs it too.
//!
//! The scenario passes where the harness ended with 0, most runs of a hook that its debug file names
//! ended with 0 and the others at their bound, every run of the status line ended with 0, and the
//! daemon's API comes to hold, within [`HELD_WITHIN`], a session whose harness id is [`SESSION`], in
//! a run whose tree holds it, and an agent of that session with a call of a tool. A loaded machine
//! may bring a hook to its bound, so a few may end there, and the scenario names them: the daemon
//! takes what such a hook had kept in the spool, and not what it was ended before it kept. The debug
//! file is the harness's own, which no part of setup writes or takes out: the
//! scenario removes it, and the folder `debug` where it is then empty, so that the profile after
//! undo is as it was before setup.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use hive::cli::client::Client;
use hive_api::contract::views::{One, RunTree, SessionPage, Uses};
use hive_testkit::fake::args;
use hive_testkit::fake::claude::case::Case;
use hive_testkit::runner::process::Deadline;
use serde::de::DeserializeOwned;

/// The case that the scenario plays: a call of a tool that the person allows.
pub(super) const CASE: Case = Case::Allowed;

/// The harness's id of the session that the scenario plays: invented.
pub(super) const SESSION: &str = "019af463-8f9b-7007-8203-0a0b0c0d0e0f";

/// The most that the scenario waits for the daemon to hold the session played.
pub(super) const HELD_WITHIN: Duration = Duration::from_secs(60);

/// The most that one request to the daemon waits.
const ASK_WAIT: Duration = Duration::from_secs(10);

/// The pause between two reads of the daemon while it folds what the hooks gave it.
const TICK: Duration = Duration::from_millis(250);

/// Plays [`CASE`] with `claude`, the fake harness, whose variables the caller has set but for
/// those of the kit, in the folder `folder`, through the settings file of `profile`, and reads
/// what the daemon of `home` holds of it: what it found, or why it failed.
pub(super) fn play(
    mut claude: Command,
    profile: &Path,
    folder: &Path,
    home: &Path,
) -> Result<String, String> {
    fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for name in args::VARIABLES {
        claude.env_remove(name);
    }
    let output = claude
        .args(["--session-id", SESSION])
        .current_dir(folder)
        .env(args::CASE, CASE.name())
        .env(args::DIALECT, "claude-code")
        .env("CLAUDE_CONFIG_DIR", profile)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("the fake harness does not run: {error}"))?;
    let debug = profile.join("debug");
    let file = debug.join(format!("{SESSION}.txt"));
    let written = fs::read_to_string(&file).unwrap_or_default();
    let _ = fs::remove_file(&file);
    let _ = fs::remove_dir(&debug);
    if output.status.code() != Some(0) {
        return Err(format!(
            "the case `{}` ended with {}: {}; {written}",
            CASE.name(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let ran = runs(&written)?;
    let held = held(home)?;
    Ok(format!(
        "the case `{}` played: {} runs of a hook, of which {}, and {} of the status line, which ended with 0; {held}",
        CASE.name(),
        ran.hooks,
        ran.ended(),
        ran.status_lines
    ))
}

/// What the debug file of the harness says of the runs of the hooks and of the status line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Runs {
    /// The runs of a hook that ended.
    pub hooks: usize,
    /// Of them, those that the harness ended at their bound, as its debug file names each.
    pub bounded: Vec<String>,
    /// The runs of the status line that ended.
    pub status_lines: usize,
}

impl Runs {
    /// How the runs of the hooks ended, in words that name each that did not end with 0.
    fn ended(&self) -> String {
        let good = self.hooks - self.bounded.len();
        if self.bounded.is_empty() {
            format!("{good} ended with 0")
        } else {
            format!(
                "{good} ended with 0 and {} at their bound ({})",
                self.bounded.len(),
                self.bounded.join(", ")
            )
        }
    }
}

/// The runs that the debug file `written` names, or the first that did not end with 0, nor at the
/// bound of a hook, nor as a run of the status line that a later update cancelled. A file that
/// names no hook, or no run of the status line that ended, fails: the settings ran nothing. So does
/// one where not most of the hooks ended with 0: a hook that hangs is no load of the machine.
pub(super) fn runs(written: &str) -> Result<Runs, String> {
    let mut ran = Runs {
        hooks: 0,
        bounded: Vec::new(),
        status_lines: 0,
    };
    for line in written.lines() {
        if let Some(said) = line.strip_prefix("Hooks: ") {
            if said.ends_with(" moved to the background") {
                continue;
            }
            if said.contains("] finished with status 0;") {
                ran.hooks += 1;
            } else if let Some((hook, _)) = said.split_once("] timed out after ") {
                ran.hooks += 1;
                ran.bounded.push(format!("{hook}]"));
            } else {
                return Err(format!("a hook of setup ended otherwise: {said}"));
            }
        } else if let Some(said) = line.strip_prefix("Status line: ") {
            if said.ends_with("] finished with status 0") {
                ran.status_lines += 1;
            } else if !said.ends_with("] cancelled") {
                return Err(format!("the status line of setup ended otherwise: {said}"));
            }
        }
    }
    if ran.hooks == 0 || ran.status_lines == 0 {
        return Err(format!(
            "the harness ran {} hooks and {} status lines of setup: {written}",
            ran.hooks, ran.status_lines
        ));
    }
    if ran.bounded.len() * 2 >= ran.hooks {
        return Err(format!(
            "not most of the {} runs of a hook of setup ended with 0: {}",
            ran.hooks,
            ran.ended()
        ));
    }
    Ok(ran)
}

/// What the daemon of `home` holds of the session played, once it holds the session in the tree of
/// its run and a call of a tool of its agent, within [`HELD_WITHIN`].
fn held(home: &Path) -> Result<String, String> {
    let client = Client::find(home).map_err(|error| format!("api.json of the home: {error}"))?;
    let deadline = Deadline::after(HELD_WITHIN);
    let (_ticking, ticks) = mpsc::channel::<()>();
    loop {
        let read = read_held(&client, deadline);
        match read {
            Ok(Some(said)) => return Ok(said),
            Ok(None) | Err(_) if !deadline.passed() => {
                let _ = ticks.recv_timeout(TICK);
            }
            Ok(None) => {
                return Err(format!(
                    "within {HELD_WITHIN:?} the daemon holds no session {SESSION} with a call of a tool"
                ));
            }
            Err(error) => {
                return Err(format!(
                    "within {HELD_WITHIN:?} the daemon did not answer: {error}"
                ));
            }
        }
    }
}

/// One read of what the daemon holds of the session played: what it holds, or `None` while the
/// session, its run's tree or a call of a tool is not there yet.
fn read_held(client: &Client, deadline: Deadline) -> Result<Option<String>, String> {
    let page: SessionPage = asked(client, "/v1/sessions?limit=1000", deadline)?;
    let Some(view) = page.items.iter().find(|view| {
        view.session
            .harness_id
            .as_ref()
            .is_some_and(|id| id.as_str() == SESSION)
    }) else {
        return Ok(None);
    };
    let tree: One<RunTree> = asked(client, &format!("/v1/runs/{}/tree", view.run), deadline)?;
    if !tree
        .item
        .sessions
        .iter()
        .any(|listed| listed.session.id == view.session.id)
    {
        return Ok(None);
    }
    let uses: One<Uses> = asked(
        client,
        &format!("/v1/agents/{}/uses", view.session.agent),
        deadline,
    )?;
    let calls: u64 = uses.item.tools.iter().map(|tool| tool.calls.get()).sum();
    if calls == 0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "the daemon holds the session in a run of {} agents and {} sessions, its agent with {calls} calls of a tool",
        tree.item.agents.len(),
        tree.item.sessions.len()
    )))
}

/// The answer of the daemon to `GET target`, read as a `T`, within the less of [`ASK_WAIT`] and
/// the time left before `deadline`.
fn asked<T: DeserializeOwned>(
    client: &Client,
    target: &str,
    deadline: Deadline,
) -> Result<T, String> {
    let wait = ASK_WAIT.min(deadline.left()).max(TICK);
    let answer = client
        .ask("GET", target, b"", wait)
        .map_err(|error| format!("GET {target}: {error}"))?;
    if answer.status != 200 {
        return Err(format!(
            "GET {target} answered {}: {}",
            answer.status,
            String::from_utf8_lossy(&answer.body)
        ));
    }
    serde_json::from_slice(&answer.body).map_err(|error| format!("GET {target} reads: {error}"))
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;
    use std::process::Output;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::files::list;
    use crate::install::{outcome, said};

    /// A setup of the binary of this build under a prefix of the test, with neither the path nor
    /// the start at logon, a profile of the test, and a folder of the test in place of the user's.
    /// Each program of the test gets that folder as `HOME` and `USERPROFILE`, so that a hook that
    /// does not name its home reaches no default of the person's.
    struct Prefixed {
        test: Home,
        prefix: PathBuf,
        profile: PathBuf,
        user: PathBuf,
    }

    impl Prefixed {
        fn new(word: &str) -> Self {
            let test = Home::new(word).expect("a folder of the test");
            let prefix = test.folder().join("prefix");
            let profile = test.folder().join("profile");
            let user = test.folder().join("user");
            fs::create_dir_all(&profile).expect("the profile is made");
            fs::create_dir_all(&user).expect("the user's folder is made");
            Self {
                test,
                prefix,
                profile,
                user,
            }
        }

        /// The installed program.
        fn program(&self) -> PathBuf {
            self.prefix
                .join("bin")
                .join(format!("hive{}", std::env::consts::EXE_SUFFIX))
        }

        /// The home under the prefix.
        fn home(&self) -> PathBuf {
            self.prefix.join("home")
        }

        /// A start of `program` with the user's folder of the test and no variable of a home.
        fn command(&self, program: &Path) -> Command {
            let mut command = Command::new(program);
            command
                .env("HOME", &self.user)
                .env("USERPROFILE", &self.user)
                .env_remove("HIVE_HOME");
            command
        }

        /// `hive setup` from `program` under the prefix, with `more` words after those of the
        /// prefix.
        fn setup(&self, program: &Path, more: &[&str]) -> io::Result<Output> {
            self.command(program)
                .args(["setup", "--prefix"])
                .arg(&self.prefix)
                .arg("--config-dir")
                .arg(&self.profile)
                .args(["--no-path", "--no-logon", "--json"])
                .args(more)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
        }
    }

    impl Drop for Prefixed {
        /// A test that fails midway leaves no daemon of its prefix running: undo, through the
        /// installed program, stops it. Nothing here may panic, as a second panic would end the
        /// run, so a program that does not start is passed over.
        fn drop(&mut self) {
            if std::thread::panicking() && self.program().is_file() {
                let _ = self.setup(&self.program(), &["--undo", "--remove-home"]);
            }
        }
    }

    /// The case played by the fake harness through the hooks and the status line that setup of
    /// this build wrote, into the daemon that setup started, comes to that daemon whole: the step
    /// `scenario` of the check of an install, under a prefix of the test on any machine, with no
    /// variable of the hooks naming the home, which the hooks name themselves.
    #[test]
    fn a_case_played_through_what_setup_wrote_comes_to_the_daemon_that_setup_started() {
        let place = Prefixed::new("release-scenario");
        let set = place
            .setup(Path::new(env!("CARGO_BIN_EXE_hive")), &[])
            .expect("setup runs");
        outcome(&set).unwrap_or_else(|why| panic!("setup: {why}"));
        let claude = args::program().unwrap_or_else(|why| panic!("the fake harness: {why:?}"));
        let played = play(
            place.command(claude.as_ref()),
            &place.profile,
            &place.test.folder().join("session"),
            &place.home(),
        );
        let undone = place
            .setup(&place.program(), &["--undo", "--remove-home"])
            .expect("undo runs");
        assert!(
            !place.user.join(".hive").exists(),
            "each hook names the home of the prefix, and none reaches the default home of the user"
        );
        let played = played.unwrap_or_else(|why| panic!("the scenario: {why}"));
        outcome(&undone).unwrap_or_else(|why| panic!("undo: {why}; {}", said(&undone)));
        assert!(
            played.contains("calls of a tool"),
            "the scenario says what it found: {played}"
        );
        // The profile was empty before setup, and the check of an install fails on a line more in it.
        let left = list(&place.profile, &[]).expect("the profile lists");
        assert_eq!(
            left.0.len(),
            0,
            "the scenario and undo leave the profile as it was before setup: {left:?}"
        );
    }

    /// The debug file of a session whose hooks and status line each ended with 0, one hook at its
    /// bound, and one run of the status line cancelled by the next.
    const RAN: &str = "Hooks: SessionStart [hive] finished with status 0; stdout: \"\"; stderr: \"\"\n\
Status line: [hive statusline] cancelled\n\
Status line: [hive statusline] finished with status 0\n\
Hooks: PostToolUse [hive] moved to the background\n\
Hooks: PostToolUse [hive] finished with status 0; stdout: \"\"; stderr: \"\"\n\
Hooks: SessionEnd [hive] timed out after 1500ms\n";

    #[test]
    fn the_runs_of_the_debug_file_are_counted_and_one_that_failed_fails() {
        assert_eq!(
            runs(RAN),
            Ok(Runs {
                hooks: 3,
                bounded: vec!["SessionEnd [hive]".to_owned()],
                status_lines: 1
            })
        );
        for (failed, why) in [
            (
                "Hooks: Stop [hive] finished with status 1; stdout: \"\"; stderr: \"\"",
                "a hook of setup ended otherwise",
            ),
            (
                "Hooks: Stop [hive] failed to start: not found",
                "a hook of setup ended otherwise",
            ),
            (
                "Status line: [hive statusline] finished with status 2",
                "the status line of setup ended otherwise",
            ),
            (
                "Status line: [hive statusline] timed out after 60000ms",
                "the status line of setup ended otherwise",
            ),
        ] {
            let said = runs(&format!("{RAN}{failed}\n")).expect_err(failed);
            assert!(said.starts_with(why), "{failed}: {said}");
        }
        let no_line = "Hooks: SessionStart [hive] finished with status 0; stdout: \"\"\n";
        assert!(runs(no_line).is_err(), "no run of the status line ended");
        assert!(
            runs("Status line: [hive statusline] finished with status 0\n").is_err(),
            "no hook ran"
        );
    }

    #[test]
    fn hooks_that_hang_fail_where_not_most_of_them_ended_with_0() {
        let hung = RAN.replace(
            "PostToolUse [hive] finished with status 0; stdout: \"\"; stderr: \"\"",
            "PostToolUse [hive] timed out after 5000ms",
        );
        assert_eq!(
            runs(&hung).expect_err("two of three hooks hang"),
            "not most of the 3 runs of a hook of setup ended with 0: 1 ended with 0 and 2 at their bound (PostToolUse [hive], SessionEnd [hive])"
        );
        let half = format!("{RAN}Hooks: Stop [hive] timed out after 5000ms\n");
        assert!(runs(&half).is_err(), "half is not most");
        let all = "Status line: [hive statusline] finished with status 0\nHooks: Stop [hive] timed out after 5000ms\n";
        assert!(runs(all).is_err(), "every hook hangs");
    }
}
