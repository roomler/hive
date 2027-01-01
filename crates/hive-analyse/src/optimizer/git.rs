//! How Hive runs git on a repository that others may write.
//!
//! A session can write the settings of the repository in which it works, and git runs what some
//! settings name: the programs of a diff, of a filter, of a check of signatures, and those that the
//! settings of a submodule name in its turn. No list of settings that are switched off would be
//! whole. So Hive runs only the commands of [`COMMANDS`], which read and write objects, names and the
//! index and look at none of that, and what differs between two of them it works out itself
//! ([`super::objects`]).
//!
//! What these commands do run is switched off: the hooks, the monitor of the file system, and a git
//! in a submodule. The working copy is the folder that Hive names and not one that a setting names.
//! Git fetches nothing and asks nothing: no object that a partial clone lacks, no name, no password.
//!
//! Each run has an end in time, and so has a whole pass over a repository ([`Git::within`]): git waits
//! for ever at a settings file that is a pipe, and a long history is read for hours. What did not end
//! is [`GitError::Late`], and [`Git::was_late`] says afterwards that something was left out. A program that
//! stops ends git before its time ([`Git::until`]), which would go on without it otherwise.
//!
//! The variables of git's own are taken out of the environment, since those that a hook of git sets
//! would send the command to another repository or another index.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::Builder;
use std::time::Duration;

use hive_core::id::ExternalId;

use super::objects::MOST;

/// The longest that one run takes, and one answer of a run that gives several.
const RUN: Duration = Duration::from_secs(10);

/// After how long a wait asks again whether its answer is still wanted.
const SLICE: Duration = Duration::from_millis(100);

/// The commands that Hive runs, and no other.
const COMMANDS: &[&str] = &[
    "cat-file",
    "check-attr",
    "check-ignore",
    "commit-tree",
    "config",
    "hash-object",
    "ls-files",
    "ls-tree",
    "mktree",
    "rev-list",
    "rev-parse",
    "symbolic-ref",
    "update-index",
    "update-ref",
    "var",
];

/// The settings that hold over those of the repository.
const SETTINGS: &[&str] = &[
    // Git warns of the file of grafts that VARIABLES name.
    "advice.graftFileDeprecated=false",
    "core.fsmonitor=false",
    "core.quotePath=false",
    // Hive writes its messages so, whatever the repository says of those of others.
    "i18n.commitEncoding=UTF-8",
    "submodule.recurse=false",
];

/// The setting that names the folder of hooks as a file, in which none can lie. On Windows it is this
/// program: `/dev/null` is there a folder at the root of the current drive, which any user can make.
fn no_hooks() -> std::io::Result<OsString> {
    let file = if cfg!(windows) {
        std::env::current_exe()?
    } else {
        PathBuf::from("/dev/null")
    };
    let mut setting = OsString::from("core.hooksPath=");
    setting.push(file);
    Ok(setting)
}

/// The variables that hold for every run.
const VARIABLES: &[(&str, &str)] = &[
    // A file in the folder of git gives commits other parents, and so another first commit.
    ("GIT_GRAFT_FILE", "/dev/null"),
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_NO_REPLACE_OBJECTS", "1"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("LC_ALL", "C"),
];

/// Why git gave no answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GitError {
    /// It could not be started.
    NotStarted(ErrorKind),
    /// The folder is not the root of a working copy, or cannot be read. Git would find a repository
    /// above it, and take the folder for the whole of its working copy.
    NoRoot,
    /// It ended with an error.
    Failed {
        /// The command of git, as `rev-parse`.
        command: String,
        /// What it said.
        said: String,
    },
    /// It did not end in its time or while its answer was wanted, by the command.
    Late(String),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStarted(ErrorKind::NotFound) => f.write_str("git was not found"),
            Self::NotStarted(kind) => write!(f, "git could not be started: {kind}"),
            Self::NoRoot => f.write_str("the folder is not the root of a working copy of git"),
            Self::Failed { command, said } => write!(f, "git {command} failed: {said}"),
            Self::Late(command) => write!(f, "git {command} did not end in time"),
        }
    }
}

impl std::error::Error for GitError {}

/// The time of a pass: past where it is over. Whoever counts it waits for the other end of `_held`, and
/// so for no longer than the pass goes on.
#[derive(Debug, Default)]
struct Pass {
    past: Arc<AtomicBool>,
    _held: Option<Sender<()>>,
}

/// Says whether no answer is wanted any more.
#[derive(Clone)]
struct Over(Arc<dyn Fn() -> bool + Send + Sync>);

impl fmt::Debug for Over {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Over")
    }
}

/// Whether something has no answer of git.
#[derive(Default, Debug)]
struct Silence {
    /// It did not end in its time.
    late: AtomicBool,
    /// Git could not be started for it.
    unstarted: AtomicBool,
}

/// Git in one folder.
#[derive(Clone, Debug)]
pub struct Git {
    folder: PathBuf,
    variables: Vec<(OsString, OsString)>,
    pass: Arc<Pass>,
    over: Over,
    silence: Arc<Silence>,
    /// The most bytes that one reader of objects gives.
    pub(super) reads: u64,
}

impl Git {
    /// Git in the root of a working copy.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            variables: Vec::new(),
            pass: Arc::default(),
            over: Over(Arc::new(|| false)),
            silence: Arc::default(),
            reads: MOST,
        }
    }

    /// The same for one pass that begins now and takes no longer than `time` as a whole.
    pub fn within(&self, time: Duration) -> Result<Self, GitError> {
        let past = Arc::new(AtomicBool::new(time.is_zero()));
        let (held, ended) = channel::<()>();
        let over = Arc::clone(&past);
        beside(move || {
            if ended.recv_timeout(time) == Err(RecvTimeoutError::Timeout) {
                over.store(true, Ordering::Relaxed);
            }
        })?;
        Ok(Self {
            pass: Arc::new(Pass {
                past,
                _held: Some(held),
            }),
            silence: Arc::default(),
            ..self.clone()
        })
    }

    /// The same until no answer is wanted any more. A git that somebody waits for then is ended at once, and none
    /// is started after that: what was asked is [`GitError::Late`].
    #[must_use]
    pub fn until(mut self, is_over: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        self.over = Over(Arc::new(is_over));
        self
    }

    /// Whether something was left out since it did not end in its time.
    pub fn was_late(&self) -> bool {
        self.silence.late.load(Ordering::Relaxed)
    }

    /// Whether something has no answer of git: it did not end in its time, or did not start.
    pub fn was_silent(&self) -> bool {
        self.was_late() || self.silence.unstarted.load(Ordering::Relaxed)
    }

    /// Something was left out.
    fn late(&self, command: &str) -> GitError {
        self.silence.late.store(true, Ordering::Relaxed);
        GitError::Late(command.to_owned())
    }

    /// Waits for what a command gives, as long as one may take.
    pub(super) fn wait<T>(&self, command: &str, from: &Receiver<T>) -> Result<T, GitError> {
        if self.pass.past.load(Ordering::Relaxed) {
            return Err(self.late(command));
        }
        came(from, RUN, &*self.over.0).map_err(|error| match error {
            RecvTimeoutError::Timeout => self.late(command),
            RecvTimeoutError::Disconnected => GitError::NotStarted(ErrorKind::BrokenPipe),
        })
    }

    /// The same with one more variable, which holds over what is taken out of the environment.
    #[must_use]
    pub fn with(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.variables.push((name.into(), value.into()));
        self
    }

    /// The same where one reader of objects gives so many bytes at the most.
    #[must_use]
    pub fn reads_at_most(mut self, bytes: u64) -> Self {
        self.reads = bytes;
        self
    }

    /// The folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Starts a command of [`COMMANDS`], with a pipe to its input and its output and `errors` for what it
    /// says of an error.
    pub(super) fn start<A: AsRef<OsStr>>(
        &self,
        args: &[A],
        errors: Stdio,
    ) -> Result<Child, GitError> {
        let name = args.first().map(AsRef::as_ref).unwrap_or_default();
        if !COMMANDS.iter().any(|known| name == *known) {
            return Err(GitError::Failed {
                command: name.to_string_lossy().into_owned(),
                said: "Hive does not run this command".to_owned(),
            });
        }
        if (self.over.0)() {
            return Err(self.late(&name.to_string_lossy()));
        }
        if self.folder.join(".git").symlink_metadata().is_err() {
            return Err(GitError::NoRoot);
        }
        let failed = |error: std::io::Error| GitError::NotStarted(error.kind());
        let around = std::env::vars_os().map(|(name, _)| name);
        let command = self.command(args, around);
        let started = command.and_then(|mut it| it.stderr(errors).spawn().map_err(failed));
        if matches!(started, Err(GitError::NotStarted(_))) {
            self.silence.unstarted.store(true, Ordering::Relaxed);
        }
        started
    }

    /// The command, where the environment holds the variables `around`. Those of git are not handed on:
    /// they would name another repository than that of the folder, as in a daemon that a hook started.
    fn command<A: AsRef<OsStr>>(
        &self,
        args: &[A],
        around: impl Iterator<Item = OsString>,
    ) -> Result<Command, GitError> {
        let failed = |error: std::io::Error| GitError::NotStarted(error.kind());
        let mut command = Command::new("git");
        for name in around {
            if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command.envs(VARIABLES.iter().copied());
        command.env("GIT_WORK_TREE", &self.folder);
        // A `.git` that is there and is no repository has git look further up, and take the folder for
        // the whole of the working copy of what it finds there.
        let folder = std::path::absolute(&self.folder).map_err(failed)?;
        if let Some(above) = folder.parent() {
            let above = std::env::join_paths([above]);
            let above = above.map_err(|_| GitError::NoRoot)?;
            command.env("GIT_CEILING_DIRECTORIES", above);
        }
        command.envs(self.variables.iter().map(|(name, value)| (name, value)));
        command.arg("--no-pager");
        for setting in SETTINGS {
            command.args(["-c", setting]);
        }
        command.arg("-c").arg(no_hooks().map_err(failed)?);
        command.args(args).current_dir(&self.folder);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            /// `CREATE_NO_WINDOW`: a daemon has no console, and git would open one.
            const NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(NO_WINDOW);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }

    /// Runs a command of git, given `input`, and gives how it ended with what it printed.
    pub fn run<A: AsRef<OsStr>>(&self, args: &[A], input: &[u8]) -> Result<Output, GitError> {
        let mut child = self.start(args, Stdio::piped())?;
        let command = args.first().map(AsRef::as_ref).unwrap_or_default();
        let command = command.to_string_lossy();
        let printed = (|| {
            if let Some(mut stdin) = child.stdin.take() {
                let input = input.to_vec();
                // Where git does not read it to its end, how it ends says why.
                beside(move || drop(stdin.write_all(&input)))?;
            }
            let (stdout, stderr) = (all_of(child.stdout.take())?, all_of(child.stderr.take())?);
            Ok((self.wait(&command, &stdout)?, self.wait(&command, &stderr)?))
        })();
        if printed.is_err() {
            // What reads its pipes ends with it, or with a program that it started itself.
            let _ = child.kill();
        }
        // Both of its pipes are closed, so it ends.
        let status = child.wait();
        let (stdout, stderr) = printed?;
        let status = status.map_err(|error| GitError::NotStarted(error.kind()))?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }

    /// What a command prints, where it ends well.
    pub fn bytes<A: AsRef<OsStr>>(&self, args: &[A], input: &[u8]) -> Result<Vec<u8>, GitError> {
        let output = self.run(args, input)?;
        if output.status.success() {
            return Ok(output.stdout);
        }
        let said = String::from_utf8_lossy(&output.stderr);
        Err(GitError::Failed {
            command: args
                .first()
                .map(|name| name.as_ref().to_string_lossy().into_owned())
                .unwrap_or_default(),
            said: said.trim().to_owned(),
        })
    }

    /// What a command prints as text, without the end of its last line.
    pub fn line<A: AsRef<OsStr>>(&self, args: &[A]) -> Result<String, GitError> {
        let text = String::from_utf8_lossy(&self.bytes(args, b"")?).into_owned();
        Ok(text.trim_end_matches(['\r', '\n']).to_owned())
    }

    /// The first commit of the repository, by its full id: the one at which the first parents of the commit
    /// that is checked out end. Every clone and every worktree gives the same one, and a history that was
    /// merged in does not change it. `None` where there is no commit yet, and in a shallow clone, whose
    /// oldest commit only looks like a first one. A history that does not read is an error.
    pub fn first_commit(&self) -> Result<Option<ExternalId>, GitError> {
        // The name alone, which is there also where its commit does not read.
        let head = self.run(&["rev-parse", "-q", "--verify", "HEAD"], b"")?;
        if !head.status.success() {
            return Ok(None);
        }
        self.first_commit_of(String::from_utf8_lossy(&head.stdout).trim())
    }

    /// The first commit of the history of a commit, by the id of that.
    pub fn first_commit_of(&self, commit: &str) -> Result<Option<ExternalId>, GitError> {
        if self.line(&["rev-parse", "--is-shallow-repository"])? != "false" {
            return Ok(None);
        }
        let args = [
            "rev-list",
            "--first-parent",
            "--max-parents=0",
            commit,
            "--",
        ];
        Ok(ExternalId::try_from(self.line(&args)?).ok())
    }

    /// What a command prints with a zero byte between its parts. A part that is no UTF-8 is left out:
    /// no instruction file could name it.
    pub fn parts<A: AsRef<OsStr>>(&self, args: &[A]) -> Result<Vec<String>, GitError> {
        let bytes = self.bytes(args, b"")?;
        let parts = bytes.split(|byte| *byte == 0);
        Ok(parts
            .filter(|part| !part.is_empty())
            .filter_map(|part| String::from_utf8(part.to_vec()).ok())
            .collect())
    }
}

/// Waits for what comes, no longer than `most` and no longer than it is wanted.
fn came<T>(
    from: &Receiver<T>,
    most: Duration,
    is_over: &dyn Fn() -> bool,
) -> Result<T, RecvTimeoutError> {
    let mut left = most;
    while !left.is_zero() && !is_over() {
        let slice = left.min(SLICE);
        match from.recv_timeout(slice) {
            Err(RecvTimeoutError::Timeout) => left -= slice,
            came => return came,
        }
    }
    Err(RecvTimeoutError::Timeout)
}

/// Does something in a thread of its own.
pub(super) fn beside(what: impl FnOnce() + Send + 'static) -> Result<(), GitError> {
    let started = Builder::new().name("git".to_owned()).spawn(what);
    let failed = |error: std::io::Error| GitError::NotStarted(error.kind());
    started.map(drop).map_err(failed)
}

/// Everything that comes out of a pipe, once it is closed.
fn all_of(pipe: Option<impl Read + Send + 'static>) -> Result<Receiver<Vec<u8>>, GitError> {
    let (give, get) = channel();
    if let Some(mut pipe) = pipe {
        beside(move || {
            let mut bytes = Vec::new();
            // What cannot be read to its end is not given, and whoever waits for it is told so.
            if pipe.read_to_end(&mut bytes).is_ok() {
                let _ = give.send(bytes);
            }
        })?;
    }
    Ok(get)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn nothing_is_waited_for_when_the_pass_is_over() {
        let git = Git::new(".").within(Duration::ZERO).expect("a pass");
        let (give, get) = channel();
        give.send(1).expect("sent");
        assert!(!git.was_late());
        assert_eq!(
            git.wait("ls-files", &get),
            Err(GitError::Late("ls-files".into()))
        );
        assert!(git.was_late());
        let git = git.within(RUN).expect("a pass");
        assert_eq!((git.wait("ls-files", &get), git.was_late()), (Ok(1), false));
    }

    #[test]
    fn a_wait_is_over_once_no_answer_is_wanted_or_its_time_is_up() {
        let (give, get) = channel();
        let asked = Arc::new(AtomicUsize::new(0));
        let counts = Arc::clone(&asked);
        let git = Git::new(".").until(move || counts.fetch_add(1, Ordering::Relaxed) == 2);
        assert_eq!(
            git.wait("rev-list", &get),
            Err(GitError::Late("rev-list".into()))
        );
        assert_eq!((asked.load(Ordering::Relaxed), git.was_late()), (3, true));
        // It holds for a pass of the same git as well, which starts none any more: here is no repository.
        let git = Git::new("no such folder").until(|| true).within(RUN);
        let git = git.expect("a pass");
        let ran = git.run(&["rev-list"], b"");
        assert_eq!(ran, Err(GitError::Late("rev-list".into())));
        assert!(git.was_late());
        // Where an answer is wanted still, the wait has its end all the same.
        let most = SLICE * 2 + Duration::from_millis(1);
        assert_eq!(came(&get, most, &|| false), Err(RecvTimeoutError::Timeout));
        give.send(1).expect("sent");
        assert_eq!(came(&get, most, &|| false), Ok(1));
    }

    #[test]
    fn no_variable_of_git_is_handed_on_and_those_of_hive_are_set() {
        let folder = std::env::temp_dir();
        let git = Git::new(&folder).with("GIT_CONFIG_NOSYSTEM", "1");
        let around = ["GIT_DIR", "Git_Index_File", "GIT_CONFIG_NOSYSTEM", "PATH"];
        let command = git.command(&["ls-files"], around.map(OsString::from).into_iter());
        let command = command.expect("a command");
        let set = |name: &str| {
            let mut all = command.get_envs();
            let found = all.find(|(known, _)| known.eq_ignore_ascii_case(name));
            found.map(|(_, value)| value.map(OsStr::to_owned))
        };
        let holds = |value: &str| Some(Some(OsString::from(value)));
        for name in ["GIT_DIR", "GIT_INDEX_FILE"] {
            assert_eq!(set(name), Some(None), "{name} goes");
        }
        assert_eq!(set("PATH"), None, "it stays");
        for (name, value) in [
            ("GIT_NO_LAZY_FETCH", "1"),
            ("GIT_NO_REPLACE_OBJECTS", "1"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
        ] {
            assert_eq!(set(name), holds(value), "{name}");
        }
        assert_eq!(set("GIT_WORK_TREE"), Some(Some(folder.into_os_string())));
    }

    #[test]
    fn a_command_that_looks_at_more_than_objects_is_not_run() {
        for name in ["diff", "diff-tree", "grep", "log", "show", "status", "-c"] {
            let ran = Git::new(".").run(&[name], b"");
            let Err(GitError::Failed { command, .. }) = ran else {
                panic!("git {name} was run");
            };
            assert_eq!(command, name);
        }
    }

    #[test]
    fn the_folder_of_hooks_is_a_file_that_is_there() {
        let setting = no_hooks().expect("the setting");
        let setting = setting.to_str().expect("text");
        let file = setting.strip_prefix("core.hooksPath=").expect("its name");
        let file = Path::new(file);
        assert!(
            file.is_absolute(),
            "a path with no drive is taken from the current one"
        );
        assert!(file.exists() && !file.is_dir(), "{}", file.display());
    }
}
