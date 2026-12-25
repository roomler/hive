//! The start at logon, without rights of an administrator: `hive daemon install` and `uninstall`.
//!
//! - **Windows:** a scheduled task of the user, started at the user's logon, in the root folder of
//!   the Task Scheduler, registered with `schtasks.exe /Create /XML`.
//! - **macOS:** a LaunchAgent at `~/Library/LaunchAgents/<label>.plist`, registered with
//!   `launchctl bootstrap gui/<uid>`.
//! - **Linux:** a systemd user unit at `$XDG_CONFIG_HOME/systemd/user/<unit>`, or under
//!   `~/.config/systemd/user/`, registered with `systemctl --user enable --now`.
//!
//! Every entry runs the program that ran `install`, by its full path, as
//! `hive daemon --detached`, with `HIVE_HOME` set where the home is not the default one, and on Windows
//! as `hive daemon --again` with the home in its arguments. The name
//! of an entry holds the name of its home ([`Entry::name`]): `hive-daemon` for `~/.hive`, and
//! `hive-daemon-<eight hexadecimal digits>` of a hash of the path of any other home, so two homes
//! of one user have two entries and the tests of three systems run side by side. On Windows, where
//! the tasks of all users share one folder, the default home is named by its path as well, so that
//! each user has an entry of their own.
//!
//! The rules that keep it working on the machines people have:
//!
//! - **No elevation.** The task runs as the user, with the least rights, on the user's own logon
//!   trigger. The agent lives in the user's session. The unit is a user unit. Nothing is written
//!   outside the user's own folders and the user's own tasks.
//! - **Its user may change it.** On Windows an elevated process of the user, as a session of OpenSSH
//!   of an administrator is, registers a task that the user's own terminal may change and remove
//!   too. An entry that is right is left as it is. One that this user may not change is said, with
//!   the command that takes it away ([`Locked`]).
//! - **It starts, and keeps running.** The task starts on battery and stays on battery, has no
//!   limit of time (the default limit of a task ends it after three days) and starts no second
//!   instance. The agent and the unit start again after each failure and not after a clean stop:
//!   launchd starts a job at most once in ten seconds, and the unit waits five seconds, so that it
//!   stays below the five starts in ten seconds at which systemd gives a unit up. The Task Scheduler
//!   starts no program again, so on Windows the process of the task does it (`again.rs`).
//! - **Install starts it now.** `install` starts the daemon at once where none runs, as the next
//!   logon would, and is done when it answers. Run twice, it writes the same entry and is done.
//! - **Uninstall leaves no entry.** It stops the daemon, unregisters and removes every file that
//!   `install` wrote, and is done where nothing was installed. The data and the logs of the home
//!   stay.
//! - **Linux, lingering.** A user unit ends at logout unless lingering is on (`loginctl`).
//!   `install` says so where it is off, and `hive doctor` (block B22) says it again with
//!   [`linux::lingering`]. A system without a manager of the user, as a container or WSL without
//!   systemd, is said and left: `install` ends with 1 and writes nothing.
//!
//! The text of each entry is a pure function of the program, the home and the user, so each is
//! held to its snapshot on every system ([`windows::task_xml`], [`macos::plist`],
//! [`linux::unit()`]), and the registration runs on its own system alone.
//!
//! - **One home, one name.** The entry of a home is made from the full paths of the program and of
//!   the home as the system names them ([`Entry::of`]), so a home written in other capitals on
//!   Windows, or through `.`, has the one entry.
//! - **A home that is served already.** An entry that starts while another daemon serves its home
//!   ends with 0 (`command.rs`), so no entry starts again and again after what is no failure.
//!
//! The snapshots lie in `snapshots/` beside this module. The tests that register an entry with the
//! system, `tests/daemon/logon.rs`, run only where the variable `HIVE_LOGON_TESTS` is `1`, as the
//! job of the merge queue sets it.

pub mod linux;
pub mod macos;
pub mod windows;

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::home::make_own_folder;

/// The name of the entries of the default home on macOS and Linux, whose folders are the user's own,
/// and the start of the name of every other entry. On Windows an older Hive gave it to the task of
/// the default home (`windows.rs`).
pub const NAME: &str = "hive-daemon";

/// The entry of one home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The program that the entry runs, by its full path.
    pub program: PathBuf,
    /// The home.
    pub home: PathBuf,
    /// Whether the home is the default one, `~/.hive`, so that the entry sets no `HIVE_HOME`.
    pub default_home: bool,
}

impl Entry {
    /// The name of the entry: `hive-daemon-<hash>` by the path of the home, and [`NAME`] for the
    /// default home where the entries lie in a folder of the user, which is on every system but
    /// Windows.
    pub fn name(&self) -> String {
        if self.default_home && !cfg!(windows) {
            NAME.to_owned()
        } else {
            self.name_by_path()
        }
    }

    /// The name of the entry by the path of its home, whichever home it is.
    fn name_by_path(&self) -> String {
        format!("{NAME}-{:08x}", fnv(self.home.to_string_lossy().as_bytes()))
    }
}

/// What `install` or `uninstall` found and did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Done {
    /// The entry was written and registered.
    Installed,
    /// The entry was there already, as it would be written.
    AlreadyInstalled,
    /// The entry was unregistered and its files removed.
    Uninstalled,
    /// There was no entry.
    NothingInstalled,
}

/// A warning that `install` says beside its result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Warning {
    /// Linux: lingering is off, so the daemon ends at logout.
    NoLingering,
    /// Windows: the entry starts the daemon as it should, and this user may not change it.
    Locked(Locked),
    /// Windows: the entry stands, and beside it one that an older Hive registered for the home,
    /// which this user may not remove.
    Older {
        /// The entry.
        locked: Locked,
        /// The program that it runs, where that is not the one of the entry that stands.
        other: Option<PathBuf>,
    },
    /// Windows: the system did not start the daemon by the entry, and the job of the command, in which
    /// it runs now, lets no process leave it.
    InJob,
}

/// A start of the daemon by the entry of its home, which starts it again after a failure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ByEntry {
    /// Whether what starts the daemon lives outside the job of the command line.
    pub broke_away: bool,
}

/// An entry that stands and that this user may not change or remove: on Windows, a task that a
/// process that ran as administrator registered. `install` and `uninstall` give it as what an
/// [`io::Error`] holds ([`Locked::of`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Locked {
    /// The entry of this user, which the system did not let this process change.
    Own {
        /// The name of the entry.
        name: String,
        /// What the system said.
        why: String,
        /// The command that takes the entry away, in a terminal that runs as administrator.
        remove: String,
    },
    /// The entry of another user, which Hive neither changes nor removes.
    Another {
        /// The name of the entry.
        name: String,
        /// The user, by the SID, where this user may read whose it is.
        user: Option<String>,
    },
}

impl Locked {
    /// The entry that `error` says is locked, where it says so.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }

    /// The name of the entry, which may be one that an earlier Hive registered.
    pub fn name(&self) -> &str {
        match self {
            Self::Own { name, .. } | Self::Another { name, .. } => name,
        }
    }
}

impl std::fmt::Display for Locked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Own { name, why, remove } => write!(
                f,
                "this user may not change the entry {name}, as where a terminal that ran as administrator registered it ({why}). In a terminal run as administrator, this takes it away: {remove}"
            ),
            Self::Another { name, user } => {
                write!(f, "the entry {name} is that of another user")?;
                if let Some(user) = user {
                    write!(f, ", {user},")?;
                }
                f.write_str(" and stays as it is")
            }
        }
    }
}

impl std::error::Error for Locked {}

/// What the system has of the entry of a home now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Installed {
    /// No entry.
    No,
    /// An entry that runs `program`.
    Yes {
        /// The program that it runs.
        program: PathBuf,
    },
}
impl Entry {
    /// The entry of `home` for the program at `program`: both by their full paths as the system
    /// names them, so that one home has one name however it is written, and the home made where it
    /// is missing. The home is the default one where it is `.hive` in the folder of the user.
    pub fn of(program: &Path, home: &Path) -> io::Result<Self> {
        make_own_folder(home)?;
        let home = plain(fs::canonicalize(home)?);
        let program = plain(fs::canonicalize(program)?);
        let default_home = std::env::home_dir()
            .and_then(|user| fs::canonicalize(user.join(".hive")).ok())
            .is_some_and(|default| plain(default) == home);
        Ok(Self {
            program,
            home,
            default_home,
        })
    }
}

/// A full path as a person writes it: on Windows without the prefix `\\?\` that the system gives a
/// path that it made full, where the path is one of a drive or a share without it.
fn plain(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(drive) if drive.as_bytes().get(1) == Some(&b':') => PathBuf::from(drive),
        _ => path,
    }
}

/// Writes and registers the entry of the home on this system, and starts the daemon where none
/// runs: the command that calls it waits until the daemon answers.
pub fn install(entry: &Entry) -> io::Result<(Done, Vec<Warning>)> {
    #[cfg(windows)]
    return windows::register(entry);
    #[cfg(target_os = "macos")]
    return macos::register(entry);
    #[cfg(target_os = "linux")]
    return linux::register(entry);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    return Err(no_entry(entry));
}

/// Unregisters the entry of the home and removes every file of it. The command that calls it stops
/// the daemon of the home then.
pub fn uninstall(entry: &Entry) -> io::Result<Done> {
    #[cfg(windows)]
    return windows::unregister(entry);
    #[cfg(target_os = "macos")]
    return macos::unregister(entry);
    #[cfg(target_os = "linux")]
    return linux::unregister(entry);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    return Err(no_entry(entry));
}

/// Whether the home of `entry` has an entry by which the system starts the daemon of its program. The
/// error says why the system starts none by one that stands, as far as it says so without a start.
pub fn starts_alone(entry: &Entry) -> io::Result<bool> {
    #[cfg(windows)]
    return windows::starts_alone(entry);
    #[cfg(not(windows))]
    {
        let ours =
            matches!(installed(entry)?, Installed::Yes { program } if program == entry.program);
        if ours {
            answers()?;
        }
        Ok(ours)
    }
}

/// Whether what starts the daemon at logon on this system answers now: the manager of the user on Linux,
/// and launchd on macOS for the user's graphical session. The error says why it does not. Windows is not
/// asked: its Task Scheduler always runs.
pub fn answers() -> io::Result<()> {
    #[cfg(target_os = "macos")]
    macos::reached()?;
    #[cfg(target_os = "linux")]
    linux::managed()?;
    Ok(())
}

/// Has the system start the daemon by the entry of its home ([`starts_alone`]), so that it stands
/// below no process of this command. It does not wait until the daemon answers.
pub fn start_alone(entry: &Entry) -> io::Result<()> {
    #[cfg(windows)]
    return windows::start_alone(entry);
    #[cfg(target_os = "macos")]
    return macos::start_alone(entry);
    #[cfg(target_os = "linux")]
    return linux::start_alone(entry);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    return Err(no_entry(entry));
}

/// What this system has of the entry of a home.
pub fn installed(entry: &Entry) -> io::Result<Installed> {
    #[cfg(windows)]
    return windows::installed(entry);
    #[cfg(target_os = "macos")]
    return macos::installed(entry);
    #[cfg(target_os = "linux")]
    return linux::installed(entry);
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    return Err(no_entry(entry));
}

/// The error of a system on which Hive starts no daemon at logon.
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn no_entry(entry: &Entry) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "this system has no start at logon that Hive knows: start the daemon of {} with hive daemon start",
            entry.home.display()
        ),
    )
}

/// The folder of the user, where the entries of macOS and Linux lie.
pub fn user_folder() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Whether `home` is the default home of the user.
pub fn is_default_home(home: &Path, user: &Path) -> bool {
    home == user.join(".hive")
}

/// Runs a tool of the system with `args`, and gives its standard output where it ended with 0.
/// Where it did not, the error names the tool, its code and what it wrote on its standard error.
#[cfg_attr(
    not(any(windows, target_os = "macos", target_os = "linux")),
    allow(
        dead_code,
        reason = "no system tool runs where Hive registers no entry"
    )
)]
fn system<I, S>(tool: &str, args: I) -> io::Result<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = Command::new(tool);
    command.args(args).stdin(Stdio::null());
    // A command that has no console, as one that a program with windows runs, would show one of its tool.
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut command,
        windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
    );
    let ran = command
        .output()
        .map_err(|error| io::Error::new(error.kind(), format!("{tool} did not run: {error}")))?;
    if ran.status.success() {
        return Ok(String::from_utf8_lossy(&ran.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&ran.stderr);
    let said = if said.trim().is_empty() {
        String::from_utf8_lossy(&ran.stdout).into_owned()
    } else {
        said.into_owned()
    };
    Err(io::Error::other(format!(
        "{tool} ended with {}: {}",
        ran.status,
        said.trim()
    )))
}

/// FNV-1a of 32 bits, for the name of the entry of a home that is not the default one.
fn fnv(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

/// The entries of the snapshots, beside the files that hold their texts: a home that is not the
/// default one, in a folder with a space and a sign that each format escapes.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};

    use super::Entry;

    /// The folder of the snapshots of the entries.
    pub(crate) fn snapshots() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("daemon")
            .join("install")
            .join("snapshots")
    }

    /// An entry of an invented home and program, with the paths of one system.
    pub(crate) fn entry(program: &str, home: &str) -> Entry {
        Entry {
            program: PathBuf::from(program),
            home: PathBuf::from(home),
            default_home: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    #[test]
    fn two_homes_have_two_names_and_the_default_home_the_plain_one_but_on_windows() {
        let entry = |home: &str, default_home| Entry {
            program: PathBuf::from("hive"),
            home: PathBuf::from(home),
            default_home,
        };
        if cfg!(windows) {
            assert_eq!(
                entry("a", true).name(),
                entry("a", false).name(),
                "the tasks of all users share a folder, so each default home has a name of its own"
            );
        } else {
            assert_eq!(entry("a", true).name(), NAME);
        }
        assert_ne!(entry("a", false).name(), entry("b", false).name());
        let named = entry("a", false).name();
        assert!(
            named.len() == NAME.len() + 9
                && named
                    .bytes()
                    .skip(NAME.len() + 1)
                    .all(|byte| byte.is_ascii_hexdigit()),
            "another home is named hive-daemon and eight hexadecimal digits: {named}"
        );
    }

    #[test]
    fn one_home_written_two_ways_has_one_entry() {
        let home = Home::new("entry-of").expect("a home of the test");
        let program = std::env::current_exe().expect("a program");
        let inner = home.folder().join("inner");
        let first = Entry::of(&program, &inner).expect("the entry of a home that is made");
        let again =
            Entry::of(&program, &home.folder().join(".").join("inner")).expect("the same home");
        assert_eq!(first, again, "one home has one entry however it is written");
        assert!(inner.is_dir(), "the home is made");
        assert!(
            !first.default_home,
            "a home of a test is not the default one"
        );
        assert!(
            first.home.is_absolute() && !first.home.to_string_lossy().starts_with(r"\\?\"),
            "the home is full, as a person writes it: {}",
            first.home.display()
        );
        #[cfg(windows)]
        {
            let upper = PathBuf::from(inner.to_string_lossy().to_uppercase());
            let shouted = Entry::of(&program, &upper).expect("the same home in capitals");
            assert_eq!(
                shouted.name(),
                first.name(),
                "a home written in other capitals on Windows has the one name"
            );
        }
    }
}

#[cfg(all(test, windows))]
mod tool {
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::DETACHED_PROCESS;

    use super::*;

    /// The variable by which the test starts itself as a command without a console.
    const HOST: &str = "HIVE_TEST_NO_CONSOLE";

    /// Runs the test `name` of this module, with what it prints.
    fn words(name: &str) -> [String; 3] {
        let name = format!("daemon::install::tool::{name}");
        [name, "--exact".to_owned(), "--nocapture".to_owned()]
    }

    /// The tool of the test below: it says whether it has a console, and a window of it.
    #[test]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that name the console of a process and its window"
    )]
    fn a_tool_says_whether_it_has_a_window() {
        use windows_sys::Win32::System::Console::{GetConsoleCP, GetConsoleWindow};

        // SAFETY: both calls take nothing.
        let (page, window) = unsafe { (GetConsoleCP(), GetConsoleWindow()) };
        println!("console {}, window {}", page != 0, !window.is_null());
    }

    /// A tool of the system that a command without a console runs, as one that a program with windows
    /// started, has a console that shows no window.
    #[test]
    fn a_tool_of_the_system_shows_no_window() {
        let this = std::env::current_exe().expect("this test");
        if std::env::var_os(HOST).is_some() {
            let tool = this.to_str().expect("a path that is text");
            let said = system(tool, words("a_tool_says_whether_it_has_a_window"));
            println!("the tool says: {}", said.expect("it runs"));
            return;
        }
        let host = Command::new(&this)
            .args(words("a_tool_of_the_system_shows_no_window"))
            .env(HOST, "1")
            .creation_flags(DETACHED_PROCESS)
            .stdin(Stdio::null())
            .output()
            .expect("the command without a console runs");
        let said = String::from_utf8_lossy(&host.stdout).into_owned();
        assert!(said.contains("console true, window false"), "{host:?}");
    }
}
