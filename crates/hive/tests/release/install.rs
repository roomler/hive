//! The install of the archive of a release on a clean runner, and its undo, as a person makes them.
//!
//! The check lists the user's folder and what the system holds for the user (on Windows the
//! variables of `HKCU\Environment` and the scheduled tasks of Hive, on Linux the units of Hive of
//! the user's systemd, on macOS the agents of Hive that launchd holds), unpacks the archive, and
//! runs `hive setup` from it with the defaults, by the commands of the page `docs/install.md`
//! ([`super::page`]) but for `--json`: the binary in the user's folder of programs, the
//! path, the start at logon, and a profile of Claude Code in a folder of the user's that the check
//! makes and names with `CLAUDE_CONFIG_DIR`, with the fake harness of the test kit on the path as
//! `claude`. Then `hive doctor --json` must be green, the daemon must serve the web UI at `GET /`,
//! the fake harness must play a case of Claude Code through the hooks and the status line that
//! setup wrote into the profile, into the daemon that setup started, which must come to hold its
//! session and its call of a tool ([`super::scenario`]), and setup again from the installed binary
//! must find each step done. Then the lines of the page run as a person types them: setup from the
//! archive, which is what an upgrade does, and the first look. `hive setup --undo
//! --remove-home` from the installed binary takes it all out, the check removes the profile that
//! it made, and the lists must be as before.
//!
//! The lists leave out what the runner and the build of the check write while it runs, which is no
//! part of the user's state that setup touches: the folders of the runner's work, its temporary
//! folder, its tools, the folder `actions-runner` of the user, and each other install of the runner
//! at most three levels below the user's folder, which its program or its log of diagnostics shows
//! under any name (`extracted`); the folder of temporary files, `.cargo` and `.rustup` of the user;
//! on Windows the files of the user's part of the registry in the user's folder, whose state the
//! list of `HKCU\Environment` holds, and the store of the notifications of the shell and the cache
//! of the web views of the system; on macOS each folder of `~/Library` but `LaunchAgents`, and the
//! library of Photos, which the services of the system write while the check runs.
//! `HIVE_RELEASE_SKIP` names more, as a list of paths.
//!
//! Three things are held apart from the lists. The profile, empty before setup, is listed on its
//! own before setup and after undo, and each line of what differs is a failure, so the undo of
//! `setup claude` is held. The start files of the shells (`~/.profile` and the others that
//! setup may write) are held by their bytes, since undo writes a file again and its time changes.
//! And an entry of the two top levels of `~/Library` whose name holds `hive` and that was not
//! there before is a failure, since the lists leave the rest of `~/Library` out.
//!
//! The path of the programs that the check runs is the user's, less the folders of the build,
//! which cargo puts on the path of a test on Windows, and less the folder into which setup puts
//! the binary, which the hosted runners of Linux and macOS hold on their path: so the check runs
//! as for a person whose path lacks the folder.
//!
//! What each step found is written into `release-check.json` beside the archive, which the job
//! keeps (`{"release_check":1, runner, target, version, checks:[{id,state,says}]}`).

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use hive::setup::steps::{Outcome, State};
use hive_core::place::System;
use hive_testkit::fake::args;
use hive_testkit::fake::install::Folder;
use serde_json::{Value, json};

use super::CHECK_VAR;
use super::files::{Listing, differ, list};
use super::page;
use super::scenario;

/// The variable that names more folders for the lists to leave out.
const SKIP_VAR: &str = "HIVE_RELEASE_SKIP";

/// The most that the check waits for an answer of the web UI.
const ANSWER_WAIT: Duration = Duration::from_secs(30);

/// The folders of one check.
struct Check {
    archive: PathBuf,
    user: PathBuf,
    work: PathBuf,
    profile: PathBuf,
    path: OsString,
    dropped: Vec<PathBuf>,
    fake: PathBuf,
}

/// What a step found: its id, and what it says.
type Found = (&'static str, Result<String, String>);

/// A step of the check, which says what it found or why it failed.
type Step = fn(&Check) -> Result<String, String>;

/// The path of the check holds no folder of the build, where cargo puts the build's own `hive`
/// on Windows, and not the folder of the binary that setup installs; it runs on every machine.
/// The test of this build lies in a folder of its own under the build (`build/hive/<hash>/out`
/// on Windows), so the folder of the build's `hive` is named by cargo, not found from the test.
#[test]
fn the_path_of_the_check_holds_no_folder_of_the_build_and_not_that_of_the_binary() {
    let user = PathBuf::from(if cfg!(windows) {
        r"C:\Users\dev"
    } else {
        "/home/dev"
    });
    let built = Path::new(env!("CARGO_BIN_EXE_hive"))
        .parent()
        .expect("the folder of the build's hive")
        .to_owned();
    let (path, dropped) = path_of_the_check(&user);
    for folder in &path {
        assert!(
            !below(folder, &built),
            "{} is a folder of the build",
            folder.display()
        );
    }
    if cfg!(windows) {
        assert!(
            dropped
                .iter()
                .any(|folder| below(folder, &built) && below(&built, folder)),
            "cargo puts the folder of the build's hive on the path of the test on Windows, and the check leaves it out: {dropped:?}"
        );
        let upper = PathBuf::from(built.to_string_lossy().to_uppercase());
        assert!(
            below(&upper.join("deps"), &built),
            "a folder in any case of its letters"
        );
    }
    let bin = hive::setup::layout::bin_folder(this_system(), &|name| std::env::var_os(name), &user);
    assert!(!path.iter().any(|folder| below(folder, &bin)));
}

#[test]
fn the_version_of_the_check_is_the_one_that_the_archive_names() {
    let check = |name: &str| Check {
        archive: PathBuf::from(name),
        user: PathBuf::new(),
        work: PathBuf::new(),
        profile: PathBuf::new(),
        path: OsString::new(),
        dropped: Vec::new(),
        fake: PathBuf::new(),
    };
    for (name, version) in [
        ("hive-0.1.0-rc.1-x86_64-pc-windows-msvc.zip", "0.1.0-rc.1"),
        ("hive-0.1.0-aarch64-apple-darwin.tar.gz", "0.1.0"),
    ] {
        assert_eq!(check(name).version(), version);
    }
}

#[test]
fn setup_doctor_web_again_and_undo_leave_the_user_as_before() {
    let Some(archive) = std::env::var_os(CHECK_VAR).map(PathBuf::from) else {
        return;
    };
    let mut found: Vec<Found> = Vec::new();
    let ended = run_all(&archive, &mut found);
    let report = report(&archive, &found);
    let written = archive.with_file_name("release-check.json");
    fs::write(&written, format!("{report:#}\n")).expect("the report is written");
    let failed: Vec<String> = found
        .iter()
        .filter_map(|(id, result)| result.as_ref().err().map(|says| format!("{id}: {says}")))
        .collect();
    assert!(ended && failed.is_empty(), "{}", failed.join("\n"));
}

/// Runs each step in turn, and stops at the first that fails: whether every step ran.
fn run_all(archive: &Path, found: &mut Vec<Found>) -> bool {
    let check = match Check::new(archive) {
        Ok(check) => check,
        Err(says) => {
            found.push(("folders", Err(says)));
            return false;
        }
    };
    let skip = check.skipped();
    let before = list(&check.user, &skip);
    let system_before = system_lines();
    let Ok(before) = before else {
        found.push(("list", Err(format!("{before:?}"))));
        return false;
    };
    found.push(("list", Ok(format!("{} paths", before.0.len()))));
    found.push((
        "path",
        Ok(format!(
            "the path of the check leaves out {:?}",
            check.dropped
        )),
    ));
    // The profile that setup claude writes into, empty before setup, listed apart from the user's
    // folder, whose lists leave it out; the start files, by their bytes, which undo writes again;
    // and what of `~/Library` names Hive.
    let held_before = Held {
        profile: list(&check.profile, &[]),
        starts: check.start_bytes(),
        library: library_of_hive(&check.user),
    };
    let steps: [(&'static str, Step); 7] = [
        ("unpack", Check::unpack),
        ("setup", Check::setup),
        ("doctor", Check::doctor),
        ("web", Check::web),
        ("scenario", Check::scenario),
        ("again", Check::again),
        ("page", Check::page),
    ];
    let mut every = true;
    for (id, step) in steps {
        let result = step(&check);
        let failed = result.is_err();
        found.push((id, result));
        if failed {
            every = false;
            break;
        }
    }
    // Undo runs whatever came before, so that a failed check leaves no install on the runner.
    found.push(("undo", check.undo()));
    let held_after = Held {
        profile: list(&check.profile, &[]),
        starts: check.start_bytes(),
        library: library_of_hive(&check.user),
    };
    found.push((
        "profile",
        Ok(format!(
            "{} paths before setup, {} after undo",
            held_before
                .profile
                .as_ref()
                .map_or(0, |listing| listing.0.len()),
            held_after
                .profile
                .as_ref()
                .map_or(0, |listing| listing.0.len())
        )),
    ));
    let _ = fs::remove_dir_all(&check.profile);
    // A folder of `~/Library` that a service of macOS made while the check ran is left out too.
    let mut skip_after = check.skipped();
    skip_after.extend(skip);
    let after = list(&check.user, &skip_after).map_err(|error| error.to_string());
    let lines = match after {
        Ok(after) => differ(&before, &after),
        Err(error) => vec![error],
    };
    let system_after = system_lines();
    let mut left = lines;
    left.extend(left_by(&held_before, &held_after));
    if system_after != system_before {
        left.push(format!(
            "the system's entries differ: before {system_before:?}, after {system_after:?}"
        ));
    }
    found.push((
        "as_before",
        if left.is_empty() {
            Ok("the user's folder and the system's entries are as before".to_owned())
        } else {
            Err(left.join("\n"))
        },
    ));
    every
}

impl Check {
    /// The folders of the check, its profile made, and the fake harness on the path as `claude`.
    fn new(archive: &Path) -> Result<Self, String> {
        let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(PathBuf::from)
            .ok_or("the user's folder is not named")?;
        let temporary =
            std::env::var_os("RUNNER_TEMP").map_or_else(std::env::temp_dir, PathBuf::from);
        let work = temporary.join("hive-release-check");
        let _ = fs::remove_dir_all(&work);
        let harness = work.join("harness");
        fs::create_dir_all(&harness).map_err(|error| format!("{}: {error}", harness.display()))?;
        let built = args::program().map_err(|error| format!("the fake harness: {error:?}"))?;
        let claude = harness.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        fs::copy(&built, &claude).map_err(|error| format!("{}: {error}", claude.display()))?;
        let fake = Folder::new(work.join("fake"), claude)
            .map_err(|error| format!("the folder of the fake harness: {error:?}"))?
            .installed();
        let version = hive::doctor::checks::harness::tested_versions()
            .first()
            .map_or_else(|| "1.0.0".to_owned(), |(first, _)| first.clone());
        fake.install(Some(&version))
            .map_err(|error| format!("the version of the fake harness: {error:?}"))?;
        // The path of the user, less the folders of the build and the folder of the binary that
        // setup installs. On Windows cargo puts the folders of the build on the path of a test, and
        // the build's own `hive` there would be the first on the path, which the doctor fails,
        // where a person's path holds none. The folder of the binary is on the path of the hosted
        // runners of Linux and macOS, and a person's path lacks it before setup.
        let mut path = vec![harness];
        let (kept, dropped) = path_of_the_check(&user);
        path.extend(kept);
        let path = std::env::join_paths(path).map_err(|error| error.to_string())?;
        let profile = user.join(".hive-release-check-profile");
        fs::create_dir_all(&profile).map_err(|error| format!("{}: {error}", profile.display()))?;
        Ok(Self {
            archive: archive.to_owned(),
            user,
            work,
            profile,
            path,
            dropped,
            fake: fake.folder().to_owned(),
        })
    }

    /// What the lists leave out.
    fn skipped(&self) -> Vec<PathBuf> {
        let mut skip: Vec<PathBuf> = ["RUNNER_TEMP", "RUNNER_TOOL_CACHE"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect();
        if let Some(workspace) = std::env::var_os("RUNNER_WORKSPACE").map(PathBuf::from) {
            skip.extend(workspace.parent().map(Path::to_owned));
            skip.push(workspace);
        }
        skip.push(std::env::temp_dir());
        skip.push(self.work.clone());
        skip.push(self.profile.clone());
        skip.extend([self.user.join(".cargo"), self.user.join(".rustup")]);
        // The runner's own install, where a hosted runner keeps it in the user's folder: it writes
        // the logs of the job into `_diag` while the check runs. Each image names it as it will.
        skip.extend(runner_installs(&self.user));
        // Windows: the store of the notifications of the shell, which the system writes at any
        // time.
        if cfg!(windows) {
            skip.push(
                self.user
                    .join("AppData")
                    .join("Local")
                    .join("Microsoft")
                    .join("Windows")
                    .join("Notifications"),
            );
            // The cache of the system's web views, which its services write at any time.
            skip.push(
                self.user
                    .join("AppData")
                    .join("Local")
                    .join("Microsoft")
                    .join("Windows")
                    .join("WebCache"),
            );
            // The caches of Windows PowerShell, which it writes as it starts: the check of the
            // page runs its commands in one beside this check.
            skip.push(
                self.user
                    .join("AppData")
                    .join("Local")
                    .join("Microsoft")
                    .join("Windows")
                    .join("PowerShell"),
            );
        }
        // macOS: the library of Photos, whose analysis service writes its caches at any time.
        if cfg!(target_os = "macos") {
            skip.push(
                self.user
                    .join("Pictures")
                    .join("Photos Library.photoslibrary")
                    .join("private")
                    .join("com.apple.photoanalysisd"),
            );
        }
        // macOS: each folder of `~/Library` but `LaunchAgents`, where the start at logon writes
        // its agent, the one file of setup under `~/Library`. The services of the system write
        // the others while the check runs (`AppleMediaServices`, `Biome`, `Caches`, `Containers`,
        // `IntelligencePlatform`, `Preferences`, `Weather` and more on the hosted runners).
        if cfg!(target_os = "macos")
            && let Ok(entries) = fs::read_dir(self.user.join("Library"))
        {
            skip.extend(
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.file_name().is_none_or(|name| name != "LaunchAgents")),
            );
        }
        // The start files of the shells, which undo writes again: they are held by their bytes.
        skip.extend(self.start_bytes().into_iter().map(|(file, _)| file));
        if let Some(more) = std::env::var_os(SKIP_VAR) {
            skip.extend(std::env::split_paths(&more));
        }
        if cfg!(windows)
            && let Ok(entries) = fs::read_dir(&self.user)
        {
            skip.extend(entries.flatten().map(|entry| entry.path()).filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.to_ascii_lowercase().starts_with("ntuser."))
            }));
            skip.push(
                self.user
                    .join("AppData")
                    .join("Local")
                    .join("Microsoft")
                    .join("Windows")
                    .join("UsrClass.dat"),
            );
        }
        // A folder is named as the system names it, so that `list` meets it by the same path.
        skip.into_iter()
            .map(|path| fs::canonicalize(&path).map_or(path, plain))
            .flat_map(|path| [path.clone(), plain(path)])
            .collect()
    }

    /// Each start file of the shells that setup may write, whether or not it is there, with its
    /// bytes, or `None` where it is not there.
    fn start_bytes(&self) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        if cfg!(windows) {
            return Vec::new();
        }
        hive::setup::path::start_files(&|name| std::env::var_os(name), &self.user, &|_| true)
            .into_iter()
            .map(|start| {
                let bytes = fs::read(&start.file).ok();
                (start.file, bytes)
            })
            .collect()
    }

    /// Runs `program` with `words`, in the user's own environment but for the path, the profile
    /// and the fake harness, and with no home named, so that the defaults are the user's.
    fn run(&self, program: &Path, words: &[&str]) -> Result<Output, String> {
        Command::new(program)
            .args(words)
            .env_remove("HIVE_HOME")
            .env("PATH", &self.path)
            .env("CLAUDE_CONFIG_DIR", &self.profile)
            .env(args::HOME, &self.fake)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("{} {words:?} does not run: {error}", program.display()))
    }

    /// The name of the archive.
    fn name(&self) -> String {
        self.archive
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The version that the archive names: what stands between `hive-` and the first word of its
    /// target.
    fn version(&self) -> String {
        let name = self.name();
        let after = name.strip_prefix("hive-").unwrap_or(&name);
        ["-x86_64-", "-aarch64-"]
            .iter()
            .find_map(|machine| after.split_once(machine))
            .map_or(after, |(version, _)| version)
            .to_owned()
    }

    /// The program that the archive holds, unpacked where the page unpacks it.
    fn unpacked(&self) -> PathBuf {
        self.work
            .join(format!("hive-{}", self.version()))
            .join(format!("hive{}", std::env::consts::EXE_SUFFIX))
    }

    /// Runs lines of the page in the shell of this system, in `folder`, with the installed program
    /// on the path as a new terminal has it.
    fn typed(&self, lines: &[String], folder: &Path) -> Result<Output, String> {
        let mut path = vec![hive::setup::layout::bin_folder(
            this_system(),
            &|name| std::env::var_os(name),
            &self.user,
        )];
        path.extend(std::env::split_paths(&self.path));
        let path = std::env::join_paths(path).map_err(|error| error.to_string())?;
        let output = page::shell(lines)
            .current_dir(folder)
            .env_remove("HIVE_HOME")
            .env("PATH", path)
            .env("CLAUDE_CONFIG_DIR", &self.profile)
            .env(args::HOME, &self.fake)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("{lines:?} do not run: {error}"))?;
        if output.status.success() {
            Ok(output)
        } else {
            Err(format!("{lines:?}: {}", said(&output)))
        }
    }

    /// Unpacks the archive as the page says, in the folder of the check.
    fn unpack(&self) -> Result<String, String> {
        fs::copy(&self.archive, self.work.join(self.name()))
            .map_err(|error| format!("{}: {error}", self.archive.display()))?;
        let mut lines = page::variables(&self.version());
        lines.extend(page::lines(&format!("{} unpack", page::system())));
        let output = self.typed(&lines, &self.work)?;
        if !self.unpacked().is_file() {
            return Err(format!(
                "the page leaves no {}: {}",
                self.unpacked().display(),
                said(&output)
            ));
        }
        Ok(format!("{} unpacked", self.archive.display()))
    }

    /// The commands of the page as a person types them: setup from the unpacked archive, over the
    /// install that is there, and then those of the first look, which are alike on every system.
    fn page(&self) -> Result<String, String> {
        let unpacked = self.unpacked();
        let folder = unpacked.parent().unwrap_or(&self.work);
        self.typed(&page::lines(&format!("{} setup", page::system())), folder)?;
        let every = page::lines("every");
        self.typed(&every, &self.user)?;
        Ok(format!("setup, and then {}", every.join(", ")))
    }

    /// `hive setup --json` from the unpacked program, which must end with 0 and every step done.
    fn setup(&self) -> Result<String, String> {
        let outcome = outcome(&self.run(&self.unpacked(), &["setup", "--json"])?)?;
        Ok(steps_of(&outcome))
    }

    /// The installed program, as the record of setup names it.
    fn installed(&self) -> Result<PathBuf, String> {
        let home = self.home()?;
        let record = hive::setup::record::read(&home)
            .map_err(|error| format!("the record of setup in {}: {error:?}", home.display()))?
            .ok_or_else(|| format!("no record of setup in {}", home.display()))?;
        Ok(record.program)
    }

    /// The default home of the user.
    fn home(&self) -> Result<PathBuf, String> {
        hive::daemon::home::home(None, Some(self.user.clone()))
            .ok_or_else(|| "the user has no default home".to_owned())
    }

    /// `hive doctor --json` from the installed program: green.
    fn doctor(&self) -> Result<String, String> {
        let output = self.run(&self.installed()?, &["doctor", "--json"])?;
        let text = String::from_utf8_lossy(&output.stdout);
        let report: Value =
            serde_json::from_str(&text).map_err(|error| format!("{error}: {}", said(&output)))?;
        let not_passed: Vec<String> = report["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|check| check["state"] != "pass")
            .map(|check| format!("{} {}: {}", check["id"], check["state"], check["says"]))
            .collect();
        if report["green"] != true || !output.status.success() {
            return Err(format!("not green: {}", not_passed.join("; ")));
        }
        Ok(format!("green; {}", not_passed.join("; ")))
    }

    /// `GET /` of the daemon that setup started: the web UI.
    fn web(&self) -> Result<String, String> {
        let home = self.home()?;
        let client = hive::cli::client::Client::find(&home)
            .map_err(|error| format!("api.json of {}: {error}", home.display()))?;
        let (status, page) = page_at(client.port())?;
        if !status.contains(" 200 ") || !page {
            return Err(format!("GET / answered {status}"));
        }
        Ok(format!("GET / answered {status} with a page"))
    }

    /// The scenario: the case of [`scenario::play`], which the fake harness on the path plays in a
    /// folder of the check with the user's own environment but for the path and the profile, and
    /// what the daemon of the default home holds of it.
    fn scenario(&self) -> Result<String, String> {
        let claude = self
            .work
            .join("harness")
            .join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(&claude);
        command.env_remove("HIVE_HOME").env("PATH", &self.path);
        scenario::play(
            command,
            &self.profile,
            &self.work.join("session"),
            &self.home()?,
        )
    }

    /// `hive setup --json` again, from the installed program: each step finds its work done.
    fn again(&self) -> Result<String, String> {
        let outcome = outcome(&self.run(&self.installed()?, &["setup", "--json"])?)?;
        let skipped: Vec<&str> = outcome
            .steps
            .iter()
            .filter(|ran| ran.state == State::Skipped)
            .map(|ran| ran.step.as_str())
            .collect();
        if skipped != ["place_binary", "add_path", "harness"] {
            return Err(format!("setup again did work: {}", steps_of(&outcome)));
        }
        Ok(steps_of(&outcome))
    }

    /// `hive setup --undo --remove-home --json` from the installed program, or from the unpacked
    /// one where setup left no record.
    fn undo(&self) -> Result<String, String> {
        let program = self.installed().unwrap_or_else(|_| self.unpacked());
        let outcome =
            outcome(&self.run(&program, &["setup", "--undo", "--remove-home", "--json"])?)?;
        Ok(steps_of(&outcome))
    }
}

/// The program of the runner of the forge, below the folder of its install.
const RUNNER_PROGRAM: [&str; 2] = ["bin", "Runner.Worker.dll"];

/// The folder of the runner's logs of diagnostics, in the folder of its install.
const RUNNER_LOGS: &str = "_diag";

/// The folder of the user's in which most images keep the runner, left out whole.
const RUNNER_FOLDER: &str = "actions-runner";

/// How many levels below the user's folder an install of the runner is looked for: an image keeps
/// one in `<folder>/cached/<version>`.
const RUNNER_DEPTH: usize = 3;

/// The folders of the runner's installs in the user's folder `user`: [`RUNNER_FOLDER`], whatever it
/// holds, and each other folder at most [`RUNNER_DEPTH`] levels below `user` that holds the program
/// of the runner (`bin/Runner.Worker.dll`), or its log of diagnostics, a folder `_diag` that holds
/// a log of its worker or its listener (`Worker_*`, `Runner_*`). The runner writes there while the
/// check runs, and setup never does.
fn runner_installs(user: &Path) -> Vec<PathBuf> {
    let is_install = |folder: &Path| {
        let program = RUNNER_PROGRAM
            .iter()
            .fold(folder.to_owned(), |path, part| path.join(part));
        program.is_file()
            || fs::read_dir(folder.join(RUNNER_LOGS))
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    name.starts_with("Worker_") || name.starts_with("Runner_")
                })
    };
    let folders = |of: &Path| -> Vec<PathBuf> {
        fs::read_dir(of)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect()
    };
    let named = user.join(RUNNER_FOLDER);
    let mut level = folders(user);
    level.retain(|folder| *folder != named);
    let mut found = vec![named];
    for depth in 1..=RUNNER_DEPTH {
        let (installs, others): (Vec<_>, Vec<_>) =
            level.into_iter().partition(|folder| is_install(folder));
        found.extend(installs);
        if depth == RUNNER_DEPTH {
            break;
        }
        level = others.iter().flat_map(|folder| folders(folder)).collect();
    }
    found
}

/// The request of a browser at the address of the web UI, `http://127.0.0.1:<port>/`: its `Host`
/// names the port, as the door of the daemon asks of every request.
fn page_request(port: u16) -> String {
    format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
}

/// `GET /` of the daemon at `port` of loopback, as a browser asks it ([`page_request`]): the
/// status line of the answer, and whether its body holds a page of HTML.
fn page_at(port: u16) -> Result<(String, bool), String> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .map_err(|error| format!("the port {port}: {error}"))?;
    stream
        .set_read_timeout(Some(ANSWER_WAIT))
        .map_err(|error| error.to_string())?;
    stream
        .write_all(page_request(port).as_bytes())
        .map_err(|error| error.to_string())?;
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .map_err(|error| error.to_string())?;
    let answer = String::from_utf8_lossy(&answer);
    let status = answer.lines().next().unwrap_or_default().to_owned();
    Ok((status, answer.to_ascii_lowercase().contains("<html")))
}

/// A path without the `\\?\` that Windows puts before a path that it made canonical.
fn plain(path: PathBuf) -> PathBuf {
    path.to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .map_or(path.clone(), PathBuf::from)
}

/// The folders of the user's path, less those of the build of the check and the folder into
/// which setup puts the binary for the user `user`, and the folders that it left out. A folder
/// of the build is one under the folder of the build of this test, or one that holds the
/// build's own `hive`, which cargo names to the test.
fn path_of_the_check(user: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let build = std::env::current_exe()
        .ok()
        .and_then(|test| Some(test.parent()?.parent()?.to_owned()));
    let built = Path::new(env!("CARGO_BIN_EXE_hive"));
    let bin = hive::setup::layout::bin_folder(this_system(), &|name| std::env::var_os(name), user);
    let hive = format!("hive{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).partition(|folder| {
        let of_the_build = build.as_ref().is_some_and(|build| below(folder, build))
            || built.parent().is_some_and(|built| below(folder, built))
            || same(&folder.join(&hive), built);
        !of_the_build && !below(folder, &bin)
    })
}

/// Whether two paths name one file, as the system names them.
fn same(one: &Path, other: &Path) -> bool {
    one.is_file() && other.is_file() && below(one, other) && below(other, one)
}

/// Whether `folder` is `above` or lies under it, as the system names the two: on Windows a path
/// names a folder in any case of its letters and in any form of the drive, as cargo and the system
/// write them on the path of a test.
fn below(folder: &Path, above: &Path) -> bool {
    let named = |path: &Path| {
        let path = plain(fs::canonicalize(path).unwrap_or_else(|_| path.to_owned()));
        if cfg!(windows) {
            PathBuf::from(path.to_string_lossy().to_lowercase())
        } else {
            path
        }
    };
    named(folder).starts_with(named(above))
}

/// What the check holds apart from the lists of the user's folder, before setup or after undo:
/// the list of the profile, each start file of the shells with its bytes, and the entries of
/// `~/Library` whose name holds `hive`.
struct Held {
    profile: std::io::Result<Listing>,
    starts: Vec<(PathBuf, Option<Vec<u8>>)>,
    library: BTreeSet<PathBuf>,
}

/// A line for each thing that undo left otherwise than it was before setup: a path of the profile
/// (`profile: `), a start file whose bytes differ (`start file: `), and a new entry of
/// `~/Library` that names Hive (`library: `).
fn left_by(before: &Held, after: &Held) -> Vec<String> {
    let mut left = Vec::new();
    match (&before.profile, &after.profile) {
        (Ok(was), Ok(is)) => left.extend(
            differ(was, is)
                .into_iter()
                .map(|line| format!("profile: {line}")),
        ),
        (was, is) => left.push(format!(
            "profile: the profile does not list: before {was:?}, after {is:?}"
        )),
    }
    for ((file, was), (_, is)) in before.starts.iter().zip(&after.starts) {
        if was != is {
            left.push(format!(
                "start file: {} differs: before {}, after {}",
                file.display(),
                shown(was.as_deref()),
                shown(is.as_deref())
            ));
        }
    }
    for path in after.library.difference(&before.library) {
        left.push(format!("library: new {}", path.display()));
    }
    left
}

/// The system of this build.
fn this_system() -> System {
    if cfg!(windows) {
        System::Windows
    } else if cfg!(target_os = "macos") {
        System::MacOs
    } else {
        System::Linux
    }
}

/// The entries of the two top levels of `~/Library` whose name holds `hive`: the lists leave
/// `~/Library` out but for `LaunchAgents`, and a folder that a later Hive left there is found
/// by its name.
fn library_of_hive(user: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let names_hive = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().contains("hive"))
    };
    for top in fs::read_dir(user.join("Library"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let top = top.path();
        if names_hive(&top) {
            found.insert(top.clone());
        }
        for inner in fs::read_dir(&top).into_iter().flatten().flatten() {
            if names_hive(&inner.path()) {
                found.insert(inner.path());
            }
        }
    }
    found
}

/// Bytes as a line of a failure: their length and their text.
fn shown(bytes: Option<&[u8]>) -> String {
    bytes.map_or_else(
        || "not there".to_owned(),
        |bytes| format!("{} bytes {:?}", bytes.len(), String::from_utf8_lossy(bytes)),
    )
}

/// The outcome of a run of setup, where it ended with 0 and every step was done.
pub(super) fn outcome(output: &Output) -> Result<Outcome, String> {
    let outcome: Outcome = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("the outcome does not read ({error}): {}", said(output)))?;
    if !output.status.success() || !outcome.done() {
        return Err(said(output));
    }
    Ok(outcome)
}

/// The steps of an outcome and what became of each, on one line.
fn steps_of(outcome: &Outcome) -> String {
    let steps: Vec<String> = outcome
        .steps
        .iter()
        .map(|ran| format!("{} {:?}", ran.step, ran.state))
        .collect();
    steps.join(", ")
}

/// What a program said, for a failure.
pub(super) fn said(output: &Output) -> String {
    format!(
        "{}; stdout: {}; stderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout).trim(),
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

/// What the system holds for the user that setup may change outside the user's folder: each line
/// of what the system's own program prints of it.
fn system_lines() -> Vec<String> {
    let asked: Vec<(&str, Vec<&str>, Option<&str>)> = if cfg!(windows) {
        vec![
            ("reg", vec!["query", r"HKCU\Environment"], None),
            (
                "schtasks",
                vec!["/Query", "/FO", "CSV", "/NH"],
                Some("hive"),
            ),
        ]
    } else if cfg!(target_os = "macos") {
        vec![("launchctl", vec!["list"], Some("hive"))]
    } else {
        vec![(
            "systemctl",
            vec!["--user", "list-unit-files", "--no-legend", "--no-pager"],
            Some("hive"),
        )]
    };
    let mut lines = Vec::new();
    for (program, words, only) in asked {
        match Command::new(program)
            .args(&words)
            .stdin(Stdio::null())
            .output()
        {
            Ok(output) => lines.extend(
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .filter(|line| only.is_none_or(|only| line.to_ascii_lowercase().contains(only)))
                    .map(|line| format!("{program}: {line}")),
            ),
            Err(error) => lines.push(format!("{program}: {error}")),
        }
    }
    lines
}

/// The report of the check, for the job to keep.
fn report(archive: &Path, found: &[Found]) -> Value {
    // hive-<version>-<target>.<tar.gz or zip>
    let name = archive
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let stem = name
        .strip_suffix(".tar.gz")
        .or_else(|| name.strip_suffix(".zip"))
        .unwrap_or(name);
    // The version may hold a dash (0.1.0-rc.1), and each target starts with its architecture.
    let (version, target) = stem
        .strip_prefix("hive-")
        .and_then(|rest| {
            let at = rest.find("-x86_64-").or_else(|| rest.find("-aarch64-"))?;
            Some((&rest[..at], &rest[at + 1..]))
        })
        .unwrap_or_default();
    let checks: Vec<Value> = found
        .iter()
        .map(|(id, result)| match result {
            Ok(says) => json!({"id": id, "state": "pass", "says": says}),
            Err(says) => json!({"id": id, "state": "fail", "says": says}),
        })
        .collect();
    json!({
        "release_check": 1,
        "runner": std::env::var("ImageOS").unwrap_or_default(),
        "target": target,
        "version": version,
        "checks": checks,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};

    use hive::daemon::diagnostics::Diagnostics;
    use hive::daemon::listen::{Config, serve, start};
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use tokio::sync::oneshot;

    use super::*;

    /// What the check holds of a folder of the test as the user's folder.
    fn held(user: &Path, profile: &Path, start: &Path) -> Held {
        Held {
            profile: list(profile, &[]),
            starts: vec![(start.to_owned(), fs::read(start).ok())],
            library: library_of_hive(user),
        }
    }

    #[test]
    fn what_undo_leaves_in_the_profile_a_start_file_and_the_library_each_gives_a_line() {
        let home = Home::new("release-install-left").expect("a folder of the test");
        let user = home.folder().join("user");
        let profile = user.join("profile");
        let start = user.join(".profile");
        fs::create_dir_all(&profile).expect("the profile");
        fs::create_dir_all(user.join("Library").join("Caches")).expect("a library");
        fs::write(&start, b"export A=1\n").expect("a start file");
        let before = held(&user, &profile, &start);
        assert_eq!(
            left_by(&before, &held(&user, &profile, &start)),
            [] as [String; 0]
        );
        fs::write(profile.join("settings.json"), b"{}").expect("a file of setup claude");
        fs::write(&start, b"export A=2\n").expect("the start file differs");
        fs::create_dir_all(user.join("Library").join("Caches").join("hive"))
            .expect("a folder of Hive");
        let left = left_by(&before, &held(&user, &profile, &start));
        assert_eq!(left.len(), 3, "{left:#?}");
        assert!(
            left[0].starts_with("profile: new: settings.json"),
            "{left:#?}"
        );
        assert!(left[1].starts_with("start file: "), "{left:#?}");
        assert!(
            left[2].starts_with("library: new ") && left[2].ends_with("hive"),
            "{left:#?}"
        );
    }

    /// The request of the step `web` passes the door of a daemon of this build, which refuses a
    /// `Host` that does not name its port with `403`: the answer is the page, or `404` in a build
    /// that holds no web UI, as a plain `cargo build` holds none.
    #[test]
    fn the_page_is_asked_with_the_host_that_the_door_of_the_daemon_admits() {
        let home = Home::new("release-install-web").expect("a folder of the test");
        let at = Timestamp::from_unix_millis(1_797_890_000_000).expect("a time");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
        let port = started.port;
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = ended.send(serve(started, async move {
                let _ = stops.await;
            }));
        });
        let asked = page_at(port);
        let _ = stop.send(());
        end.recv_timeout(ANSWER_WAIT)
            .expect("the daemon of the test stops")
            .expect("the daemon of the test served well");
        let (status, page) = asked.expect("the daemon answers");
        assert!(
            (status.contains(" 200 ") && page) || status.contains(" 404 "),
            "GET / answered {status}"
        );
        assert!(page_request(port).contains(&format!("\r\nHost: 127.0.0.1:{port}\r\n")));
    }

    #[test]
    fn the_installs_of_the_runner_are_found_by_its_program_or_its_logs() {
        let home = Home::new("release-install-runner").expect("a folder of the test");
        let user = home.folder().join("user");
        let made = |path: &Path| {
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, b"x").expect("a file");
        };
        made(&user.join("extracted").join("bin").join("Runner.Worker.dll"));
        made(&user.join("listener").join("_diag").join("Runner_1.log"));
        made(
            &user
                .join("runners")
                .join("2.0")
                .join("_diag")
                .join("Worker_1.log"),
        );
        // The layout of an image, under its own name, which is left out whole, and under another.
        for folder in ["actions-runner", "runner"] {
            let version = user.join(folder).join("cached").join("2.338.2");
            made(&version.join("_diag").join("Worker_1.log"));
        }
        let deeper = user.join("a").join("b").join("c").join("d");
        made(&deeper.join("_diag").join("Worker_1.log"));
        made(&user.join("notes").join("_diag").join("other.log"));
        made(&user.join("work").join("bin").join("Runner.Listener.dll"));
        made(&user.join("Runner.Worker.dll"));
        let mut found = runner_installs(&user);
        found.sort();
        assert_eq!(
            found,
            [
                user.join("actions-runner"),
                user.join("extracted"),
                user.join("listener"),
                user.join("runner").join("cached").join("2.338.2"),
                user.join("runners").join("2.0"),
            ]
        );
        let nobody = home.folder().join("nobody");
        assert_eq!(
            runner_installs(&nobody),
            [nobody.join("actions-runner")],
            "the folder of the runner is left out by its name alone"
        );
    }

    #[test]
    fn the_library_is_searched_for_hive_in_its_two_top_levels() {
        let home = Home::new("release-install-library").expect("a folder of the test");
        let user = home.folder().join("user");
        let library = user.join("Library");
        for folder in [
            library.join("Hive Cache"),
            library.join("Application Support").join("hive"),
            library
                .join("Application Support")
                .join("other")
                .join("hive"),
        ] {
            fs::create_dir_all(folder).expect("a folder");
        }
        let found: Vec<PathBuf> = library_of_hive(&user).into_iter().collect();
        assert_eq!(
            found,
            [
                library.join("Application Support").join("hive"),
                library.join("Hive Cache")
            ]
        );
        assert!(library_of_hive(&home.folder().join("nobody")).is_empty());
    }
}
