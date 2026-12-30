//! `hive open [--print]`: the web UI in the browser, opened with a code that is used once, so that
//! the token is never in an address.
//!
//! The command finds the daemon of the home, and waits for one that starts ([`look::started`]). It asks it
//! for a one-time code with the token of `api.json` (`POST /v1/codes`), and writes the address of the page with
//! the code in its fragment, `http://127.0.0.1:<port>/ui/cockpit#code=<code>`. The fragment never reaches a
//! server, and the page takes it out of its address before its first request.
//!
//! The address is no argument of any program. A program's arguments are open to every user of the
//! machine (on Linux, `/proc/<pid>/cmdline`), and the code is worth a credential for the minute it
//! lives. So the command writes the address into [`PAGE_FILE`] in the home, readable by its user
//! alone, as a page that sends the browser on to it, and starts the browser of the system on that
//! file: `explorer.exe` on Windows, `open` on macOS, `xdg-open` elsewhere. The program is given
//! the path of the file as a path of the system, never as a `file:` address, so that no separator
//! of one system is written into it, and on Windows within double quotes, whatever it holds
//! ([`quoted`]). With `--print` it starts nothing, writes no file and prints the address, for a
//! browser that the system does not start, such as the browser inside an editor: the code then
//! lives its minute in the person's terminal.
//!
//! The command never ends in silence. Where the program did not start, or ended with a failure, it
//! says so, names `--print` and ends with a failure. Otherwise it says whether the page opened (see
//! below), and never the code.
//!
//! A browser of a snap on Linux reads no hidden folder of the user's, so it is given a page in the
//! folder of its own ([`snap`]), which goes once its code is dead.
//!
//! # Whether the page opened
//!
//! A program that takes a file and ends well says nothing of the browser: the browser may refuse
//! the file, or show a refusal in the place of the page. The daemon knows, since a page hands its
//! code in before anything else. So the command asks it whether the code was used
//! (`daemon/opened.rs`), up to [`LOOKS`] times and [`LOOK_PAUSE`] apart, some ten seconds. Once a
//! page used it, the command says that Hive is open and ends. Where none did, it says so, names
//! `--print` and ends with a failure. The question uses no code, so a browser that takes longer to
//! start still opens the page within the minute of its code. A daemon of an older version does not
//! know the question: the command then prints which file the browser was given, as it cannot say
//! more, and ends well.
//!
//! A snap that starts for the first time cannot read its page ([`snap`]). Its folder is there once
//! it started, so the command waits no longer then: it takes the page away, says to run it again,
//! and ends with a failure.
//!
//! # What it starts
//!
//! The command holds no socket while it starts the browser: the connection that made the code is
//! closed before. It reads the status of the program that starts the browser where that status says
//! something ([`READS_STATUS`]): `open` and `xdg-open` hand the file on and end, with a failure
//! where they could not, as `xdg-open` with no desktop. The command waits for that status at most
//! [`OPENER_WAIT`], by the timeout of a channel, as the client of the command line bounds its waits
//! by the timeout of its socket, and reads no clock. Where `xdg-open` runs the browser itself and
//! waits for it, the wait passes, the status is not read, and the command asks for its page.
//! `explorer.exe` ends with the status 1 also where it opened the file, so on Windows the status is
//! not read.
//!
//! # The file of the page
//!
//! [`PAGE_FILE`] is written beside its place and moved onto it, as the daemon writes `api.json`
//! (the module doc of `daemon/home.rs`, The file): on the systems that have file modes with the
//! mode `0600`, and on Windows with a protected DACL that names its owner, the user of the command,
//! and SYSTEM alone. A file of that name that was there gives up its place, and its rights with it.
//! The daemon (block B14) brings the general form, `home::write_own_file`, and at the join
//! [`write_page`] becomes one call of it.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive_api::contract::door::{Code, CodeView, OpenRequest};
use hive_api::contract::error::Problem;
use hive_api::contract::routes::route;
use hive_core::id::ProjectId;

use super::client::{Client, NotTheDaemon};
use super::look::{self, Fault};
use crate::daemon::opened::CodeUsed;
use crate::daemon::paths::CODE;
use crate::daemon::sources::pause;

pub mod snap;

use snap::Snap;

/// The file in the home that sends the browser on to the address of the page.
pub const PAGE_FILE: &str = "open.html";

/// The tab that the command opens.
pub const FIRST_TAB: &str = "cockpit";

/// The path of the route that makes a code.
pub const CODES_PATH: &str = "/v1/codes";

/// The id of the route that makes a code in the contract, `POST` [`CODES_PATH`].
pub const CODES_ROUTE: &str = "codes.make";

/// The status with which the daemon answers a code that it made: the one that the contract names
/// for [`CODES_ROUTE`], `201`, and none where the contract holds no such route.
pub fn made_status() -> Option<u16> {
    route(CODES_ROUTE).map(|made| made.answer.status())
}

/// What the command opens: a tab, and the chosen projects, or every project. The parser of the
/// command line (B15) gives `--project`, resolved to ids as `hive tui` resolves it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Target {
    /// The tab, by its name in the address.
    pub tab: String,
    /// The chosen projects, or `None` for every project.
    pub projects: Option<Vec<ProjectId>>,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            tab: FIRST_TAB.to_owned(),
            projects: None,
        }
    }
}

/// The words of the command.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Words {
    /// Whether it prints the address and starts nothing.
    pub print: bool,
    /// What it opens.
    pub target: Target,
}

/// The words after `open`, or what is wrong with them.
pub fn words(rest: &[&str]) -> Result<Words, String> {
    let mut words = Words::default();
    for word in rest {
        match *word {
            "--print" => words.print = true,
            other => return Err(format!("{other:?} is no word of hive open.")),
        }
    }
    Ok(words)
}

/// The text of a code as the fragment of an address carries it: each byte that is no letter, no
/// digit and none of `-._~` written as `%XX`. The page reads it back to the code that the server
/// made (`codeOf` of `ui/src/shell/door/open.ts`).
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The address of the page with a code: `http://127.0.0.1:<port>/ui/<tab>[?project=<ids>]#code=<code>`.
pub fn address(port: u16, target: &Target, code: &str) -> String {
    let query = target.projects.as_ref().map_or_else(String::new, |ids| {
        let ids: Vec<String> = ids.iter().map(|id| escaped(&id.to_string())).collect();
        format!("?project={}", ids.join(","))
    });
    format!(
        "http://127.0.0.1:{port}/ui/{}{query}#code={}",
        escaped(&target.tab),
        escaped(code)
    )
}

/// The text of [`PAGE_FILE`]: a page that sends the browser on to `address` at once, by the
/// refresh of its head, with no script, and that names no page that it came from.
pub fn page(address: &str) -> String {
    let attribute = address
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <meta http-equiv=\"refresh\" content=\"0;url={attribute}\">\
         <title>Opening Hive</title></head><body>Opening Hive.</body></html>\n"
    )
}

/// How often the command asks the daemon whether a page used the code.
pub const LOOKS: u32 = 40;

/// How long it waits between two of these questions.
pub const LOOK_PAUSE: Duration = Duration::from_millis(250);

/// The line that the command prints once a page used the code.
pub const OPENED: &str = "Hive is open in the browser.";

/// What starts the browser on a file.
pub trait Opener {
    /// Starts the browser of the system on `file`, and does not wait for the browser. It fails
    /// where the program that starts the browser did not start, or where it ended with a failure
    /// ([`Failed`]).
    fn open(&mut self, file: &Path) -> io::Result<()>;

    /// The snap that the default browser is, where it is one, and the user's folder.
    fn snap(&mut self) -> Option<(Snap, PathBuf)> {
        None
    }

    /// Has the page of a snap taken away once its code is dead, and does not wait for that.
    fn take_away(&mut self, _snap: &Snap) {}

    /// Waits between two questions whether the page opened.
    fn wait(&mut self, wait: Duration) {
        pause(wait);
    }
}

/// The browser of the system, started by the program that each system starts a file with.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemOpener;

/// The program that starts a file with the program that the system holds for it.
pub const OPENER_PROGRAM: &str = if cfg!(windows) {
    "explorer.exe"
} else if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

/// The command that starts the browser of the system on `file`: [`OPENER_PROGRAM`] with the path
/// alone as its one argument, and no stream of this process. On Windows the path stands in the
/// command line within double quotes, whatever it holds ([`quoted`]).
pub fn command(file: &Path) -> Command {
    let mut command = Command::new(OPENER_PROGRAM);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.raw_arg(quoted(file));
    }
    #[cfg(not(windows))]
    command.arg(file);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The path `file` as it stands in the command line of `explorer.exe`: within double quotes,
/// whatever it holds. `explorer.exe` reads its command line itself and splits it at a comma that
/// no quotes hold, as `/select,<path>` has it, while the standard library quotes an argument only
/// where it holds a space or a tab: a home such as `C:\hive,x` would send it to another place. A
/// name of Windows holds no `"`, and the path of a file ends in its name and not in a backslash,
/// so the quotes hold the whole path and no character in it ends them.
#[cfg(windows)]
pub fn quoted(file: &Path) -> std::ffi::OsString {
    let mut text = std::ffi::OsString::from("\"");
    text.push(file.as_os_str());
    text.push("\"");
    text
}

/// Whether the command reads the status of [`OPENER_PROGRAM`]: not on Windows, where
/// `explorer.exe` ends with the status 1 also where it opened the file.
pub const READS_STATUS: bool = !cfg!(windows);

/// The most that the command waits for [`OPENER_PROGRAM`] to end where it reads its status
/// ([`READS_STATUS`]), by the timeout of a channel. `open` and `xdg-open` hand the file on and end
/// well within it. Where `xdg-open` runs the browser itself and waits for it, the command goes on
/// after this wait.
pub const OPENER_WAIT: Duration = Duration::from_secs(5);

impl Opener for SystemOpener {
    fn open(&mut self, file: &Path) -> io::Result<()> {
        let child = command(file).spawn()?;
        if READS_STATUS {
            ended_within(child, OPENER_WAIT)
        } else {
            // The child is not waited for: its status says nothing.
            drop(child);
            Ok(())
        }
    }

    fn snap(&mut self) -> Option<(Snap, PathBuf)> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let snap = snap::default_browser(snap::settings(), snap::ASK_MOST)?;
        Some((snap, std::env::home_dir()?))
    }

    fn take_away(&mut self, snap: &Snap) {
        // Where it does not start, the page holds a dead code until the next one takes its place.
        let _ = snap::start_take_away(snap);
    }
}

/// The error of a program that starts the browser and ended with a failure: its status.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Failed(pub ExitStatus);

impl core::fmt::Display for Failed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{OPENER_PROGRAM} ended with {}", self.0)
    }
}

impl std::error::Error for Failed {}

impl Failed {
    /// The one that `error` carries, where it is one.
    pub fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref::<Self>().copied()
    }
}

/// Waits for `child` to end within `wait`, and fails with [`Failed`] where it ended with a
/// failure. A thread of its own waits for the child and sends its status on a channel, and the wait
/// is the timeout of that channel, so nothing reads a clock. A child that has not ended within
/// `wait`, or whose status was not read, runs on: nothing is known against it, and this gives
/// `Ok`. The thread ends with the child, or with the process.
pub fn ended_within(mut child: Child, wait: Duration) -> io::Result<()> {
    let (sends, ended) = mpsc::channel();
    let waits = thread::Builder::new()
        .name("hive-open-opener".to_owned())
        .spawn(move || {
            let _ = sends.send(child.wait());
        });
    if waits.is_err() {
        return Ok(());
    }
    match ended.recv_timeout(wait) {
        Ok(Ok(status)) if !status.success() => Err(io::Error::other(Failed(status))),
        _ => Ok(()),
    }
}

/// Why the command did not open the page.
#[derive(Debug)]
pub enum NotOpened {
    /// No daemon of the user's own runs for the home, or it still starts.
    NoDaemon(Fault),
    /// The daemon did not answer.
    NoAnswer(io::Error),
    /// The daemon did not make a code: its status and its body.
    Refused(u16, Vec<u8>),
    /// The file of the page was not written, or the address was not printed.
    File(io::Error),
    /// The program that starts the browser did not start, or it ended with a failure ([`Failed`]).
    Browser(io::Error),
    /// No page used the code within the wait: the line that names the file that the browser was
    /// given.
    NoPage(String),
    /// The browser is a snap that started for the first time, and could not read its page.
    FirstStart(Snap),
}

/// What the daemon says of the page that the browser was given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    /// It used the code.
    Yes,
    /// It did not within the wait.
    No,
    /// It did not, and the browser is known by now to read no page from where this one lies.
    Never,
    /// The daemon did not say: it does not know the question, or it answers no more.
    Unknown,
}

/// Asks the daemon whether a page used `code`, until one did, `never` says that none will, or the
/// wait is over (the module doc, Whether the page opened).
fn shown(client: &Client, code: &Code, never: &dyn Fn() -> bool, opener: &mut dyn Opener) -> Shown {
    let Ok(asked) = serde_json::to_vec(&OpenRequest { code: code.clone() }) else {
        return Shown::Unknown;
    };
    for look in 0..LOOKS {
        if look > 0 {
            opener.wait(LOOK_PAUSE);
        }
        let said = client
            .ask("POST", CODE, &asked, super::tree::WAIT)
            .ok()
            .filter(|answered| answered.status == 200)
            .and_then(|answered| serde_json::from_slice::<CodeUsed>(&answered.body).ok());
        match said {
            Some(CodeUsed { used: true }) => return Shown::Yes,
            Some(CodeUsed { used: false }) if never() => return Shown::Never,
            Some(CodeUsed { used: false }) => {}
            None => return Shown::Unknown,
        }
    }
    Shown::No
}

/// Asks the daemon of `home` for a code and opens the page, or prints its address.
pub fn open(
    home: &Path,
    words: &Words,
    opener: &mut dyn Opener,
    output: &mut dyn Write,
) -> Result<(), NotOpened> {
    let client = look::started(home).map_err(NotOpened::NoDaemon)?;
    let port = client.port();
    // The client asks on one connection, which it closes before it gives the answer, so no socket
    // is held while the browser starts.
    let answered = client
        .ask("POST", CODES_PATH, b"", super::tree::WAIT)
        .map_err(NotOpened::NoAnswer)?;
    if made_status() != Some(answered.status) {
        return Err(NotOpened::Refused(answered.status, answered.body));
    }
    let made: CodeView = serde_json::from_slice(&answered.body)
        .map_err(|_| NotOpened::Refused(answered.status, answered.body.clone()))?;
    let address = address(port, &words.target, made.code.as_str());
    if words.print {
        return writeln!(output, "{address}").map_err(NotOpened::File);
    }
    let page = page(&address);
    let snap = opener.snap();
    let new = snap
        .as_ref()
        .is_some_and(|(snap, user)| !snap::is_folder(&snap.folder(user)));
    // A folder that is not there, or takes no file, leaves the page in the home.
    let beside = snap.as_ref().and_then(|(snap, user)| {
        let folder = snap.folder(user);
        let file = snap::is_folder(&folder)
            .then(|| write_file(&folder, snap::PAGE_FILE, &page).ok())
            .flatten()?;
        Some((file, snap))
    });
    let (file, says) = match (&beside, &snap) {
        (Some((file, _)), _) => (file.clone(), given(file)),
        (None, Some((snap, user))) => {
            let file = write_page(home, &page).map_err(NotOpened::File)?;
            let says = given_to_a_snap(&file, snap, user);
            (file, says)
        }
        (None, None) => {
            let file = write_page(home, &page).map_err(NotOpened::File)?;
            let says = given(&file);
            (file, says)
        }
    };
    let opened = opener.open(&file);
    if let Some((_, snap)) = beside {
        opener.take_away(snap);
    }
    opened.map_err(NotOpened::Browser)?;
    // A snap that had no folder makes it as it starts, before it reads the page.
    let folder = snap
        .as_ref()
        .map(|(snap, user)| snap.folder(user))
        .filter(|_| new);
    let started = || folder.as_deref().is_some_and(snap::is_folder);
    // The browser has the file: a line that cannot be written does not take that back.
    match shown(&client, &made.code, &started, opener) {
        Shown::Yes => {
            let _ = writeln!(output, "{OPENED}");
            Ok(())
        }
        Shown::Unknown => {
            let _ = writeln!(output, "{says}");
            Ok(())
        }
        Shown::No => Err(NotOpened::NoPage(says)),
        Shown::Never => {
            // Where it stays, it holds a code that is dead within its minute.
            let _ = fs::remove_file(&file);
            Err(snap.map_or(NotOpened::NoPage(says), |(snap, _)| {
                NotOpened::FirstStart(snap)
            }))
        }
    }
}

/// The line that the command prints where the browser is a snap that has no folder yet, or whose
/// folder took no page: why it may show none, and what to run. It holds no code.
fn given_to_a_snap(file: &Path, snap: &Snap, user: &Path) -> String {
    format!(
        "The browser was given {}. The default browser is the snap {}, which reads no hidden folder, and no page can be written into {} yet: where it shows no page, run `hive open` again now that it has started, or `hive open --print` prints the address.",
        file.display(),
        snap.name(),
        snap.folder(user).display()
    )
}

/// The line that the command prints where it gave the browser `file`: the file, and `--print`,
/// for a browser that shows no page. It holds no code.
pub fn given(file: &Path) -> String {
    format!(
        "The browser was given {}; where it shows no page, `hive open --print` prints the address.",
        file.display()
    )
}

/// Writes [`PAGE_FILE`] into the home, readable by its user alone, in the place of the one before
/// (the module doc, The file), and gives its path. At the join with the daemon (B14) this is
/// `home::write_own_file(home, PAGE_FILE, text.as_bytes())`.
pub fn write_page(home: &Path, text: &str) -> io::Result<PathBuf> {
    write_file(home, PAGE_FILE, text)
}

/// Writes the page `name` into `folder`, as [`write_page`] says.
fn write_file(folder: &Path, name: &str, text: &str) -> io::Result<PathBuf> {
    let beside = folder.join(format!("{name}.new"));
    let place = folder.join(name);
    // A file that an earlier write left beside keeps the rights it has, so it goes first, and the
    // file is created where none is.
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    {
        let mut file = own::created(&beside)?;
        file.write_all(text.as_bytes())?;
    }
    fs::rename(&beside, &place)?;
    Ok(place)
}

/// The words that the command says where it did not open the page.
fn says(home: &Path, why: &NotOpened) -> String {
    match why {
        NotOpened::NoDaemon(fault) => fault.sentence(),
        NotOpened::NoAnswer(error) => match NotTheDaemon::of(error) {
            Some(NotTheDaemon { port }) => format!(
                "The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json."
            ),
            None => format!("The daemon did not answer: {error}."),
        },
        NotOpened::Refused(status, body) => match serde_json::from_slice::<Problem>(body) {
            Ok(problem) => format!(
                "The daemon made no code: {}: {}",
                problem.error, problem.message
            ),
            Err(_) => format!("The daemon answered {status} and made no code."),
        },
        NotOpened::File(error) => format!(
            "The page that opens Hive was not written into {}: {error}.",
            home.display()
        ),
        NotOpened::NoPage(given) => format!(
            "No page of Hive opened within {} seconds. {given}",
            (LOOK_PAUSE * (LOOKS - 1)).as_secs_f32().round()
        ),
        NotOpened::FirstStart(snap) => format!(
            "No page of Hive opened: the default browser is the snap {}, which started for the first time and could not read it. Run `hive open` again, or `hive open --print` prints the address.",
            snap.name()
        ),
        NotOpened::Browser(error) => match Failed::of(error) {
            Some(failed) => format!(
                "The browser did not start: {failed}. `hive open --print` prints the address, to open by hand within a minute."
            ),
            None => format!(
                "The browser did not start ({OPENER_PROGRAM}: {error}). `hive open --print` prints the address, to open by hand within a minute."
            ),
        },
    }
}

/// Runs `hive open` with the words after `open`.
pub fn run(home: &Path, rest: &[&str], output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    run_with(home, rest, &mut SystemOpener, output, errors)
}

/// Runs `hive open` with the opener given ([`run`]).
fn run_with(
    home: &Path,
    rest: &[&str],
    opener: &mut dyn Opener,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if let [snap::TAKE_AWAY, name] = rest {
        // The step of the process that the command starts (the module doc of `snap`).
        return match (Snap::named(name), std::env::home_dir()) {
            (Some(snap), Some(user)) if snap::take_away(&user, &snap, &pause).is_ok() => {
                ExitCode::SUCCESS
            }
            _ => ExitCode::FAILURE,
        };
    }
    let words = match words(rest) {
        Ok(words) => words,
        Err(why) => {
            let _ = writeln!(errors, "hive open: {why}");
            return ExitCode::from(2);
        }
    };
    match open(home, &words, opener, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(errors, "hive open: {}", says(home, &why));
            ExitCode::FAILURE
        }
    }
}

/// A file created for its owner alone (the module doc, The file).
mod own {
    /// Creates the file at `path`, which is not there, for writing, readable by its owner alone:
    /// with the mode `0600` on the systems that have file modes.
    #[cfg(not(windows))]
    pub(super) fn created(path: &std::path::Path) -> std::io::Result<std::fs::File> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options.open(path)
    }

    #[cfg(windows)]
    pub(super) use rights::created;

    /// The rights of the file on Windows: a protected DACL that names its owner, the user of this
    /// process, and SYSTEM alone. The standard library makes a file with the rights that its folder
    /// hands down, so this is done through the calls of Windows.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that read the user of this process and create a file with a DACL of its own, which the standard library does not give"
    )]
    mod rights {
        use std::fs::File;
        use std::io;
        use std::os::windows::ffi::OsStrExt as _;
        use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
        use std::path::Path;
        use std::ptr;

        use windows_sys::Win32::Foundation::{
            GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
        };
        use windows_sys::Win32::Security::Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        };
        use windows_sys::Win32::Security::{
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        /// The SID of the user of this process, as text, such as `S-1-5-21-...`.
        fn user() -> io::Result<String> {
            let mut token: HANDLE = ptr::null_mut();
            // SAFETY: the handle of the current process needs no closing, and the call writes the
            // handle of its token into `token`, which the `OwnedHandle` below closes.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
            let token = unsafe { OwnedHandle::from_raw_handle(token) };
            let mut length = 0_u32;
            // SAFETY: a call with no buffer writes only the length that the information needs.
            unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    ptr::null_mut(),
                    0,
                    &raw mut length,
                )
            };
            // Words of eight bytes, so that the pointer in `TOKEN_USER` is aligned.
            let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
            // SAFETY: the buffer holds `length` bytes or more.
            let read = unsafe {
                GetTokenInformation(
                    token.as_raw_handle(),
                    TokenUser,
                    buffer.as_mut_ptr().cast(),
                    length,
                    &raw mut length,
                )
            };
            if read == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut text = ptr::null_mut();
            // SAFETY: the call wrote a `TOKEN_USER` at the start of the buffer, whose SID lies in
            // the buffer while it lives; the text that the call allocates is read up to its zero
            // and freed here.
            unsafe {
                let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
                if ConvertSidToStringSidW(sid, &raw mut text) == 0 {
                    return Err(io::Error::last_os_error());
                }
                let length = (0..).take_while(|at| *text.add(*at) != 0).count();
                let read = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
                LocalFree(text.cast());
                Ok(read)
            }
        }

        /// Creates the file at `path`, which is not there, for writing, owned by the user of this
        /// process, with a protected DACL that gives that user and SYSTEM every right and names
        /// no other principal.
        pub(in super::super) fn created(path: &Path) -> io::Result<File> {
            let user = user()?;
            let rights: Vec<u16> = format!("O:{user}D:P(A;;FA;;;{user})(A;;FA;;;SY)")
                .encode_utf16()
                .chain([0])
                .collect();
            let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the text ends with a zero, and the call writes a descriptor that it
            // allocated, which is freed below once the file is created.
            let read = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    rights.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                )
            };
            if read == 0 {
                return Err(io::Error::last_os_error());
            }
            let attributes = SECURITY_ATTRIBUTES {
                nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>())
                    .map_err(io::Error::other)?,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            // SAFETY: the name ends with a zero, and the attributes and the descriptor that they
            // point to live through the call.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    &raw const attributes,
                    CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL,
                    ptr::null_mut(),
                )
            };
            let error = io::Error::last_os_error();
            // SAFETY: the descriptor was allocated by the call above, which hands it to its caller
            // to free with `LocalFree`, and nothing reads it after this.
            unsafe { LocalFree(descriptor) };
            if handle == INVALID_HANDLE_VALUE {
                return Err(error);
            }
            // SAFETY: the handle is a file that the call above opened and that nothing else owns.
            Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::time::Duration;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{ApiFile, Code, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::cli;
    use crate::cli::look::fake::Fake;
    use crate::cli::look::starts;
    use crate::daemon::home::write_api_file;

    /// The most that a test waits for its daemon, a channel timeout: far past what it takes.
    const HEARD_WITHIN: Duration = Duration::from_secs(30);

    /// The codes of the tests, and the text of each in the fragment of an address. The same cases
    /// stand in `ui/tests/shell/door.test.ts`, which reads each fragment back to its code.
    const CODES: [(&str, &str); 4] = [
        ("abc_DEF-123", "abc_DEF-123"),
        ("a+b/c=", "a%2Bb%2Fc%3D"),
        ("x&y#z%", "x%26y%23z%25"),
        ("é ~.", "%C3%A9%20~."),
    ];

    /// The proof key of the daemons of the tests.
    fn key() -> ProofKey {
        ProofKey::from_bytes([8; 32])
    }

    /// What the daemon of a test heard: the head of the one request, and then whether the client
    /// closed the connection.
    enum Heard {
        Head(String),
        Closed,
    }

    /// A daemon of a test in `home`: it answers one request with `status` and `body`, with the
    /// proof of its nonce, closes its side, and tells what it heard and when the client closed.
    fn daemon(home: &Path, status: u16, body: String) -> (u16, mpsc::Receiver<Heard>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = listener.local_addr().expect("a bound port").port();
        write_api_file(
            home,
            &ApiFile {
                api: MAJOR,
                port,
                token: Token::from_bytes([7; 32]),
                proof: key(),
            },
        )
        .expect("api.json is written");
        let (says, heard) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(HEARD_WITHIN));
            let mut head = Vec::new();
            let mut byte = [0; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let nonce = head
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{NONCE}: ")))
                .and_then(Nonce::read)
                .expect("the request carries a nonce");
            let _ = says.send(Heard::Head(head.clone()));
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{PROOF}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                key().prove(&nonce),
                body.len()
            );
            let _ = stream.shutdown(Shutdown::Write);
            let mut rest = Vec::new();
            if stream.read_to_end(&mut rest).is_ok() {
                let _ = says.send(Heard::Closed);
            }
        });
        (port, heard)
    }

    /// A daemon of a test in `home` that answers one request after another, as `answers` says in
    /// turn, each with the proof of its nonce, and tells the first line, the token and the body of
    /// each. Past the last of them nothing listens at its port.
    fn answering(home: &Path, answers: Vec<(u16, String)>) -> mpsc::Receiver<Asked> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        write_api_file(
            home,
            &ApiFile {
                api: MAJOR,
                port: listener.local_addr().expect("a bound port").port(),
                token: Token::from_bytes([7; 32]),
                proof: key(),
            },
        )
        .expect("api.json is written");
        let (says, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let _ = stream.set_read_timeout(Some(HEARD_WITHIN));
                let mut head = Vec::new();
                let mut byte = [0; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let field = |name: &str| {
                    head.lines()
                        .find_map(|line| line.strip_prefix(&format!("{name}: ")))
                        .unwrap_or_default()
                        .to_owned()
                };
                let mut asked = vec![0; field("Content-Length").parse().unwrap_or(0)];
                let _ = stream.read_exact(&mut asked);
                let nonce = Nonce::read(&field(NONCE)).expect("the request carries a nonce");
                let _ = says.send(Asked {
                    line: head.lines().next().unwrap_or_default().to_owned(),
                    token: field("Authorization"),
                    body: String::from_utf8_lossy(&asked).into_owned(),
                });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{PROOF}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    key().prove(&nonce),
                    body.len()
                );
                let _ = stream.shutdown(Shutdown::Write);
                let _ = stream.read_to_end(&mut Vec::new());
            }
        });
        heard
    }

    /// One request that the daemon of a test heard ([`answering`]).
    #[derive(PartialEq, Eq, Debug)]
    struct Asked {
        line: String,
        token: String,
        body: String,
    }

    /// What the daemon says of a code: whether a page used it.
    fn said(used: bool) -> (u16, String) {
        let said = serde_json::to_string(&CodeUsed { used }).expect("the answer writes");
        (200, said)
    }

    /// An opener of a test that takes the file, and records each wait between two questions, for
    /// which it does not wait.
    #[derive(Default)]
    struct Patient {
        opened: usize,
        waited: Vec<Duration>,
    }

    impl Opener for Patient {
        fn open(&mut self, _file: &Path) -> io::Result<()> {
            self.opened += 1;
            Ok(())
        }

        fn wait(&mut self, wait: Duration) {
            self.waited.push(wait);
        }
    }

    /// The status of a code that the daemon made, as the contract names it and the daemon answers.
    fn created() -> u16 {
        made_status().expect("the contract holds the route that makes a code")
    }

    /// The answer of `POST /v1/codes` with `code`.
    fn made(code: &str) -> String {
        serde_json::to_string(&CodeView {
            code: Code::from(code.to_owned()),
            expires_at: Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
        })
        .expect("a code view writes")
    }

    /// The head of the request that the daemon of a test heard.
    fn head(heard: &mpsc::Receiver<Heard>) -> String {
        match heard.recv_timeout(HEARD_WITHIN) {
            Ok(Heard::Head(head)) => head,
            Ok(Heard::Closed) => panic!("the daemon of the test heard no head"),
            Err(why) => panic!("the daemon of the test heard no request: {why}"),
        }
    }

    /// An opener of a test: it records each file that it was given and what the file held then,
    /// and whether the connection that made the code was closed by then, and fails with `fails`
    /// where it holds an error.
    struct FakeOpener {
        heard: mpsc::Receiver<Heard>,
        opened: Vec<(PathBuf, String, bool)>,
        fails: Option<io::Error>,
    }

    impl Opener for FakeOpener {
        fn open(&mut self, file: &Path) -> io::Result<()> {
            let closed = loop {
                match self.heard.recv_timeout(HEARD_WITHIN) {
                    Ok(Heard::Head(_)) => {}
                    Ok(Heard::Closed) => break true,
                    Err(_) => break false,
                }
            };
            let text = fs::read_to_string(file).unwrap_or_default();
            self.opened.push((file.to_owned(), text, closed));
            self.fails.take().map_or(Ok(()), Err)
        }
    }

    /// An opener of a test whose browser is a snap, under the user's folder `user`.
    struct SnapOpener {
        user: PathBuf,
        opened: Vec<(PathBuf, String)>,
        taken_away: Vec<String>,
    }

    impl Opener for SnapOpener {
        fn open(&mut self, file: &Path) -> io::Result<()> {
            let text = fs::read_to_string(file).unwrap_or_default();
            self.opened.push((file.to_owned(), text));
            Ok(())
        }

        fn snap(&mut self) -> Option<(Snap, PathBuf)> {
            Some((Snap::named("firefox")?, self.user.clone()))
        }

        fn take_away(&mut self, snap: &Snap) {
            assert!(!self.opened.is_empty(), "the browser has the page first");
            self.taken_away.push(snap.name().to_owned());
        }
    }

    /// A browser that is a snap reads no hidden folder, so it is given a page in the folder of its
    /// own, for the user alone, which is taken away later. The home gets no page.
    #[test]
    fn a_browser_that_is_a_snap_is_given_a_page_in_its_own_folder() {
        let test = Home::new("open-snap").expect("a folder of the test");
        let home = test.folder().join(".hive");
        let folder = test.folder().join("snap").join("firefox").join("common");
        fs::create_dir(&home).expect("the home of the test");
        fs::create_dir_all(&folder).expect("the folder of the snap");
        let (port, _heard) = daemon(&home, created(), made("a+b"));
        let mut opener = SnapOpener {
            user: test.folder().to_owned(),
            opened: Vec::new(),
            taken_away: Vec::new(),
        };
        let (code, output, errors) = ran(&home, &[], &mut opener);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let file = folder.join(snap::PAGE_FILE);
        assert_eq!(output, format!("{}\n", given(&file)));
        assert_eq!(
            opener.opened,
            [(
                file.clone(),
                page(&format!("http://127.0.0.1:{port}/ui/cockpit#code=a%2Bb"))
            )],
            "the browser is given the page where a snap reads it"
        );
        assert_eq!(opener.taken_away, ["firefox"], "the page goes later");
        assert!(
            !home.join(PAGE_FILE).exists(),
            "no page lies where the snap cannot read it"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&file).expect("the page").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "the user alone reads the page");
        }
    }

    /// A snap that never ran has no folder: none is made, the page lies in the home, and the line
    /// says what to run.
    #[test]
    fn a_snap_without_a_folder_is_given_the_page_of_the_home_and_the_line_says_why() {
        let test = Home::new("open-snap-new").expect("a folder of the test");
        let home = test.folder().join(".hive");
        fs::create_dir(&home).expect("the home of the test");
        let (_, _heard) = daemon(&home, created(), made("secret"));
        let mut opener = SnapOpener {
            user: test.folder().to_owned(),
            opened: Vec::new(),
            taken_away: Vec::new(),
        };
        let (code, output, errors) = ran(&home, &[], &mut opener);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert_eq!(opener.opened.len(), 1);
        assert_eq!(opener.opened[0].0, home.join(PAGE_FILE));
        assert!(
            opener.taken_away.is_empty(),
            "the page of the home is Hive's"
        );
        assert!(
            output.contains("the snap firefox")
                && output.contains("run `hive open` again")
                && output.contains("hive open --print")
                && !output.contains("secret"),
            "{output}"
        );
        assert!(
            !test.folder().join("snap").exists(),
            "Hive makes no folder of a snap"
        );
    }

    /// A program of the system that ends at once with `status`: the shell of each system.
    fn ends_with(status: u8) -> Command {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/d", "/c", &format!("exit {status}")]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", &format!("exit {status}")]);
            command
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// A program of the system that ends only once its input ends: the shell of each system, which
    /// reads its commands from the input that the test holds.
    fn ends_with_its_input() -> Command {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/d", "/q"]);
            command
        } else {
            Command::new("sh")
        };
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// An opener that no test may reach: no test starts a browser.
    struct Never;

    impl Opener for Never {
        fn open(&mut self, file: &Path) -> io::Result<()> {
            panic!("a test reached the browser with {}", file.display())
        }
    }

    /// `hive open` in `home` with `words`, through `opener`: its code, its output and its errors.
    fn ran(home: &Path, words: &[&str], opener: &mut dyn Opener) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run_with(home, words, opener, &mut output, &mut errors);
        (
            code,
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&errors).into_owned(),
        )
    }

    #[test]
    fn the_address_carries_the_code_in_its_fragment_alone() {
        let address = address(47123, &Target::default(), "a+b/c");
        assert_eq!(address, "http://127.0.0.1:47123/ui/cockpit#code=a%2Bb%2Fc");
        for (code, fragment) in CODES {
            assert_eq!(
                super::address(1, &Target::default(), code),
                format!("http://127.0.0.1:1/ui/cockpit#code={fragment}"),
                "the code {code:?} is written in the fragment so that the page reads it back as it came"
            );
        }
        let project: ProjectId = "019af463-8f9b-7001-8203-040506070809"
            .parse()
            .expect("an id of a project");
        let narrowed = Target {
            tab: FIRST_TAB.to_owned(),
            projects: Some(vec![project, project]),
        };
        let address = super::address(1, &narrowed, "c");
        assert_eq!(
            address,
            format!("http://127.0.0.1:1/ui/cockpit?project={project},{project}#code=c")
        );
        let (before, after) = address.split_once('#').expect("a fragment");
        assert!(
            !before.contains("code"),
            "the code stands in the fragment alone, which no server is sent: {address}"
        );
        assert_eq!(after, "code=c");
    }

    #[test]
    fn the_page_sends_the_browser_on_with_no_script() {
        let text = page("http://127.0.0.1:1/ui/cockpit#code=x&y");
        assert!(text.contains("content=\"0;url=http://127.0.0.1:1/ui/cockpit#code=x&amp;y\""));
        assert!(text.contains("<meta name=\"referrer\" content=\"no-referrer\">"));
        assert!(!text.contains("<script"));
        let text = page("\"><script>");
        assert!(
            !text.contains("<script") && text.contains("&quot;&gt;&lt;script&gt;"),
            "an address cannot end the attribute that holds it: {text}"
        );
    }

    #[test]
    fn the_words_of_open_are_print_alone() {
        assert_eq!(words(&[]), Ok(Words::default()));
        assert_eq!(
            words(&["--print"]),
            Ok(Words {
                print: true,
                target: Target::default()
            })
        );
        let home = Home::new("open").expect("a home of the test");
        let mut opener = Never;
        assert_eq!(
            ran(home.folder(), &["--code", "x"], &mut opener),
            (
                ExitCode::from(2),
                String::new(),
                "hive open: \"--code\" is no word of hive open.\n".to_owned()
            ),
            "a word that is not known starts nothing"
        );
    }

    #[test]
    fn the_program_that_opens_a_file_is_that_of_the_system_with_the_path_alone() {
        let expected = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        // A plain home, one with a comma, which `explorer.exe` splits at, and one with a comma and
        // a space, which the standard library alone would quote.
        for home in ["home", "hive,x", "a hive, x"] {
            let file = Path::new(home).join(PAGE_FILE);
            let command = command(&file);
            assert_eq!(command.get_program(), expected);
            let arguments: Vec<&std::ffi::OsStr> = command.get_args().collect();
            if cfg!(windows) {
                // The text that the command line holds after the program: the path within quotes.
                let line = format!("\"{}\"", file.display());
                assert_eq!(
                    arguments,
                    [std::ffi::OsStr::new(&line)],
                    "explorer.exe is given the path of the file within double quotes, whatever it holds, so that a comma in it does not split it"
                );
            } else {
                assert_eq!(
                    arguments,
                    [file.as_os_str()],
                    "the program is given the path of the file as a path of the system, and nothing else: no address, no code"
                );
            }
        }
    }

    #[test]
    fn the_page_file_is_for_its_owner_alone_and_takes_the_place_of_the_one_before() {
        let test = Home::new("open-file").expect("a home of the test");
        let home = test.folder();
        // A file of that name that every user may read, and one left beside it.
        fs::write(home.join(PAGE_FILE), "before").expect("a page is there before");
        fs::write(home.join(format!("{PAGE_FILE}.new")), "left").expect("a page is left beside");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            for name in [PAGE_FILE.to_owned(), format!("{PAGE_FILE}.new")] {
                fs::set_permissions(home.join(name), fs::Permissions::from_mode(0o644))
                    .expect("every user reads the file");
            }
        }
        let written = write_page(home, "<p>page</p>").expect("the page is written");
        assert_eq!(written, home.join(PAGE_FILE));
        assert_eq!(
            fs::read_to_string(&written).expect("it reads"),
            "<p>page</p>"
        );
        assert!(
            !home.join(format!("{PAGE_FILE}.new")).exists(),
            "the file written beside its place is moved onto it"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&written)
                .expect("the page is there")
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o600,
                "only its owner reads the page that holds the code (write_page in cli/open)"
            );
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let dacl = acl::dacl_of(&written);
            assert!(
                dacl.protected
                    && dacl.owned_by_the_user
                    && dacl.names_the_owner
                    && dacl.names_system
                    && dacl.others.is_empty(),
                "the page that holds the code is owned by the user, and its protected DACL names that owner and SYSTEM alone (write_page in cli/open): {dacl:?}"
            );
        }
        write_page(home, "<p>again</p>").expect("the page is written again over its own");
        assert_eq!(
            fs::read_to_string(&written).expect("it reads"),
            "<p>again</p>"
        );
    }

    #[test]
    fn open_gives_the_browser_the_page_after_the_close_and_names_its_file() {
        for (code, fragment) in CODES {
            let test = Home::new("open").expect("a home of the test");
            let home = test.folder();
            let (port, heard) = daemon(home, created(), made(code));
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let mut opener = FakeOpener {
                heard,
                opened: Vec::new(),
                fails: None,
            };
            let result = run_with(home, &[], &mut opener, &mut output, &mut errors);
            assert_eq!(
                result,
                ExitCode::SUCCESS,
                "{}",
                String::from_utf8_lossy(&errors)
            );
            let output = String::from_utf8_lossy(&output);
            assert_eq!(
                output,
                format!(
                    "The browser was given {}; where it shows no page, `hive open --print` prints the address.\n",
                    home.join(PAGE_FILE).display()
                ),
                "the command never ends in silence: it names the file that the browser was given, and --print"
            );
            assert!(
                !output.contains(code) && !output.contains(fragment) && !output.contains("code="),
                "the line holds no code: {output}"
            );
            assert!(errors.is_empty(), "{}", String::from_utf8_lossy(&errors));
            let [(file, text, closed)] = &opener.opened[..] else {
                panic!("the browser is started once: {:?}", opener.opened);
            };
            assert_eq!(
                file,
                &home.join(PAGE_FILE),
                "the browser is given the file alone"
            );
            assert!(
                !file.to_string_lossy().contains(code),
                "no code is in the path that the browser is given"
            );
            assert_eq!(
                text,
                &page(&format!(
                    "http://127.0.0.1:{port}/ui/cockpit#code={fragment}"
                )),
                "the page sends the browser on to the address with the code in its fragment"
            );
            assert!(
                closed,
                "the connection that made the code is closed before the browser starts"
            );
        }
    }

    #[test]
    fn the_route_that_open_asks_is_the_one_of_the_contract_that_makes_a_code() {
        let made = route(CODES_ROUTE).expect("the contract holds the route that makes a code");
        assert_eq!(
            (made.method.name(), made.path),
            ("POST", CODES_PATH),
            "hive open asks the route of the contract that makes a code"
        );
        assert_eq!(made_status(), Some(made.answer.status()));
    }

    /// The daemon of this build in the process of the test, on the simulated clock and with the
    /// seeded entropy of the kit, as `tests/cli/daemon.rs` of block B15 starts it: no fake answers
    /// for it.
    struct Served {
        port: u16,
        stop: tokio::sync::oneshot::Sender<()>,
        end: mpsc::Receiver<io::Result<()>>,
    }

    impl Served {
        fn start(home: &Path) -> Self {
            use std::sync::Arc;

            use hive_core::clock::{SeededEntropy, SimulatedClock};

            use crate::daemon::diagnostics::Diagnostics;
            use crate::daemon::hub::Given;
            use crate::daemon::listen::{Config, serve, start_given};

            let started = start_given(
                &Config {
                    home: home.to_owned(),
                    until_stdin_ends: false,
                    detached: false,
                    dev: None,
                },
                Arc::new(SimulatedClock::new(Timestamp::MIN)),
                Arc::new(SeededEntropy::new(7)),
                Diagnostics::new().0,
                Given::default(),
            )
            .unwrap_or_else(|why| panic!("the daemon of the test starts: {why}"));
            let port = started.port;
            let (stop, stops) = tokio::sync::oneshot::channel::<()>();
            let (ended, end) = mpsc::channel();
            std::thread::spawn(move || {
                let served = serve(started, async move {
                    let _ = stops.await;
                });
                let _ = ended.send(served);
            });
            Self { port, stop, end }
        }

        fn stop(self) {
            let _ = self.stop.send(());
            self.end
                .recv_timeout(HEARD_WITHIN)
                .expect("the serving ends once it is stopped")
                .expect("the serving ends well");
        }
    }

    /// The status of the answer to a page of the daemon at `port` that hands `code` in.
    fn handed_in(port: u16, code: &str) -> u16 {
        let mut stream =
            TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the daemon listens");
        stream
            .set_read_timeout(Some(HEARD_WITHIN))
            .expect("the wait of the test");
        let body = format!(r#"{{"code":"{code}"}}"#);
        write!(
            stream,
            "POST /v1/open HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .expect("the page asks");
        let mut answer = String::new();
        stream
            .read_to_string(&mut answer)
            .expect("the daemon answers");
        answer
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .unwrap_or_else(|| panic!("an answer with a status: {answer}"))
    }

    #[test]
    fn open_with_print_takes_a_code_of_the_server_of_the_api() {
        let test = Home::new("open-served").expect("a home of the test");
        let home = test.folder();
        let served = Served::start(home);
        let port = served.port;
        let ran = ran(home, &["--print"], &mut Never);
        served.stop();
        let (code, output, errors) = ran;
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "hive open --print takes the answer of the server of the API as the contract gives it: {errors}"
        );
        let prefix = format!("http://127.0.0.1:{port}/ui/cockpit#code=");
        let fragment = output
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix('\n'))
            .unwrap_or_else(|| panic!("the address of the page with a code: {output}"));
        assert!(
            !fragment.is_empty(),
            "the address carries the code: {output}"
        );
        assert!(errors.is_empty(), "{errors}");
        assert!(!home.join(PAGE_FILE).exists(), "no file is written");
    }

    #[test]
    fn open_asks_for_a_code_with_the_token_of_api_json() {
        let test = Home::new("open").expect("a home of the test");
        let (_, heard) = daemon(test.folder(), created(), made("c"));
        let thread_home = test.folder().to_owned();
        let asked = std::thread::spawn(move || {
            let mut output = Vec::new();
            let words = Words {
                print: true,
                target: Target::default(),
            };
            open(&thread_home, &words, &mut Never, &mut output).map(|()| output)
        });
        let head = head(&heard);
        assert!(head.starts_with("POST /v1/codes HTTP/1.1\r\n"), "{head}");
        assert!(
            head.contains(&format!(
                "Authorization: Bearer {}\r\n",
                Token::from_bytes([7; 32]).as_str()
            )),
            "the token of api.json makes the code: {head}"
        );
        assert!(head.contains("Content-Length: 0\r\n"), "{head}");
        let printed = asked
            .join()
            .expect("the command ends")
            .expect("the address is printed");
        assert!(String::from_utf8_lossy(&printed).ends_with("#code=c\n"));
    }

    #[test]
    fn open_with_print_prints_the_address_and_writes_no_file() {
        let test = Home::new("open").expect("a home of the test");
        let home = test.folder();
        let (port, heard) = daemon(home, created(), made("a+b"));
        let mut opener = FakeOpener {
            heard,
            opened: Vec::new(),
            fails: None,
        };
        assert_eq!(
            ran(home, &["--print"], &mut opener),
            (
                ExitCode::SUCCESS,
                format!("http://127.0.0.1:{port}/ui/cockpit#code=a%2Bb\n"),
                String::new()
            )
        );
        assert!(opener.opened.is_empty(), "no browser starts");
        assert!(!home.join(PAGE_FILE).exists(), "no file is written");
    }

    #[test]
    fn open_says_when_the_daemon_makes_no_code() {
        let test = Home::new("open").expect("a home of the test");
        let home = test.folder();
        let (_, heard) = daemon(
            home,
            403,
            r#"{"error":"token_needed","message":"This route needs the token of api.json."}"#
                .to_owned(),
        );
        let mut opener = FakeOpener {
            heard,
            opened: Vec::new(),
            fails: None,
        };
        assert_eq!(
            ran(home, &[], &mut opener),
            (
                ExitCode::FAILURE,
                String::new(),
                "hive open: The daemon made no code: token_needed: This route needs the token of api.json.\n"
                    .to_owned()
            )
        );
        assert!(opener.opened.is_empty() && !home.join(PAGE_FILE).exists());
    }

    #[test]
    fn open_says_when_the_browser_does_not_start_and_names_print() {
        let test = Home::new("open").expect("a home of the test");
        let home = test.folder();
        let (_, heard) = daemon(home, created(), made("c"));
        let mut opener = FakeOpener {
            heard,
            opened: Vec::new(),
            fails: Some(io::Error::from(io::ErrorKind::NotFound)),
        };
        let (code, output, errors) = ran(home, &[], &mut opener);
        assert_eq!(code, ExitCode::FAILURE);
        assert!(output.is_empty(), "no address is printed unasked");
        assert!(
            errors.starts_with(&format!(
                "hive open: The browser did not start ({OPENER_PROGRAM}: "
            )) && errors.ends_with(
                "`hive open --print` prints the address, to open by hand within a minute.\n"
            ) && !errors.contains("code="),
            "{errors}"
        );
    }

    /// The error of a program of the system that ended at once with the status 3, as `xdg-open`
    /// with no desktop does, read within the wait of a test.
    fn failed_with_3() -> io::Error {
        let child = ends_with(3)
            .spawn()
            .expect("the shell of the system starts");
        ended_within(child, HEARD_WITHIN)
            .expect_err("a program that ends with the status 3 within the wait fails")
    }

    #[test]
    fn the_status_of_the_program_that_starts_the_browser_is_read_within_its_wait() {
        let child = ends_with(0)
            .spawn()
            .expect("the shell of the system starts");
        assert!(
            ended_within(child, HEARD_WITHIN).is_ok(),
            "a program that ends with success opened the file"
        );
        let error = failed_with_3();
        let failed = Failed::of(&error).expect("the error carries the status");
        assert_eq!(failed.0.code(), Some(3));
        assert_eq!(
            error.to_string(),
            format!("{OPENER_PROGRAM} ended with {}", failed.0)
        );
        // A program that has not ended within the wait runs on, and the command goes on: here a
        // shell that reads its input, which the test holds, so it cannot end first.
        let mut child = ends_with_its_input()
            .spawn()
            .expect("the shell of the system starts");
        let input = child.stdin.take().expect("the input of the shell");
        let (says, came) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = says.send(ended_within(child, Duration::ZERO).map_err(|e| e.to_string()));
        });
        assert_eq!(
            came.recv_timeout(HEARD_WITHIN)
                .expect("the wait for a program that has not ended ends with its bound"),
            Ok(()),
            "nothing is known against a program that has not ended"
        );
        drop(input);
    }

    #[test]
    fn open_says_when_the_program_that_starts_the_browser_fails_and_names_print() {
        let test = Home::new("open").expect("a home of the test");
        let home = test.folder();
        let (_, heard) = daemon(home, created(), made("c"));
        let error = failed_with_3();
        let failed = Failed::of(&error).expect("the error carries the status");
        let mut opener = FakeOpener {
            heard,
            opened: Vec::new(),
            fails: Some(error),
        };
        assert_eq!(
            ran(home, &[], &mut opener),
            (
                ExitCode::FAILURE,
                String::new(),
                format!(
                    "hive open: The browser did not start: {OPENER_PROGRAM} ended with {}. `hive open --print` prints the address, to open by hand within a minute.\n",
                    failed.0
                )
            ),
            "a program that ends with a failure is a page that was not opened, and no line says that the browser was given it"
        );
        assert_eq!(opener.opened.len(), 1, "the program was started once");
    }

    /// The command asks with the token of `api.json` whether a page used the code that it was given,
    /// until one did, and only then says that Hive is open.
    #[test]
    fn open_says_that_hive_is_open_once_a_page_used_the_code() {
        let test = Home::new("open-used").expect("a home of the test");
        let home = test.folder();
        let heard = answering(
            home,
            vec![
                (created(), made("a+b")),
                said(false),
                said(false),
                said(true),
            ],
        );
        let mut opener = Patient::default();
        assert_eq!(
            ran(home, &[], &mut opener),
            (ExitCode::SUCCESS, format!("{OPENED}\n"), String::new())
        );
        assert_eq!(opener.opened, 1);
        assert_eq!(
            opener.waited, [LOOK_PAUSE; 2],
            "it waits between two questions alone, and no longer than the page takes"
        );
        let token = format!("Bearer {}", Token::from_bytes([7; 32]).as_str());
        let asked: Vec<Asked> = heard.iter().skip(1).collect();
        assert_eq!(asked.len(), 3);
        for one in asked {
            assert_eq!(
                one,
                Asked {
                    line: "POST /daemon/code HTTP/1.1".to_owned(),
                    token: token.clone(),
                    body: r#"{"code":"a+b"}"#.to_owned(),
                }
            );
        }
    }

    /// The fault that this wait is for: the program that starts the browser took the file, and no
    /// page of Hive came of it.
    #[test]
    fn open_fails_where_no_page_used_the_code_and_names_print() {
        let test = Home::new("open-unused").expect("a home of the test");
        let home = test.folder();
        let looks = usize::try_from(LOOKS).expect("a count");
        let mut answers = vec![(created(), made("secret"))];
        answers.extend(std::iter::repeat_n(said(false), looks));
        let heard = answering(home, answers);
        let mut opener = Patient::default();
        assert_eq!(
            ran(home, &[], &mut opener),
            (
                ExitCode::FAILURE,
                String::new(),
                format!(
                    "hive open: No page of Hive opened within 10 seconds. {}\n",
                    given(&home.join(PAGE_FILE))
                )
            ),
            "it says what it saw, which file the browser has, and what to run, and never the code"
        );
        assert_eq!(opener.waited, vec![LOOK_PAUSE; looks - 1]);
        assert_eq!(heard.iter().count(), looks + 1);
        assert!(
            home.join(PAGE_FILE).exists(),
            "a browser that takes longer still finds its page"
        );
    }

    /// A daemon of an older version answers that it knows no such path, and one that ended answers
    /// nothing. Neither says anything against the page, so the command says what it did.
    #[test]
    fn open_ends_well_where_the_daemon_does_not_say_whether_a_page_opened() {
        let unknown = (
            404,
            r#"{"error":"not_found","message":"No such path."}"#.to_owned(),
        );
        for then in [vec![unknown], vec![(200, "{}".to_owned())], Vec::new()] {
            let test = Home::new("open-older").expect("a home of the test");
            let home = test.folder();
            let mut answers = vec![(created(), made("secret"))];
            answers.extend(then.clone());
            let _heard = answering(home, answers);
            let mut opener = Patient::default();
            assert_eq!(
                ran(home, &[], &mut opener),
                (
                    ExitCode::SUCCESS,
                    format!("{}\n", given(&home.join(PAGE_FILE))),
                    String::new()
                ),
                "{then:?}"
            );
            assert!(opener.waited.is_empty(), "it asks once: {then:?}");
        }
    }

    /// The daemon of this build and the command: the question finds the code that a page handed in,
    /// and leaves one that none did to a browser that takes longer.
    #[test]
    fn open_asks_the_daemon_of_this_build_and_leaves_the_code_to_a_slow_browser() {
        /// A browser of a test: it hands in the code of its page as the page does, or is slow.
        struct Page {
            port: u16,
            slow: bool,
            code: Option<String>,
        }

        impl Opener for Page {
            fn open(&mut self, file: &Path) -> io::Result<()> {
                let text = fs::read_to_string(file)?;
                let (_, code) = text.split_once("#code=").expect("the page holds the code");
                let (code, _) = code.split_once('"').expect("the address ends");
                self.code = Some(code.to_owned());
                if !self.slow {
                    assert_eq!(handed_in(self.port, code), 200);
                }
                Ok(())
            }

            fn wait(&mut self, _wait: Duration) {}
        }

        let test = Home::new("open-asks").expect("a home of the test");
        let home = test.folder();
        let served = Served::start(home);
        let mut quick = Page {
            port: served.port,
            slow: false,
            code: None,
        };
        let opened = ran(home, &[], &mut quick);
        let mut slow = Page {
            slow: true,
            code: None,
            ..quick
        };
        let (code, output, errors) = ran(home, &[], &mut slow);
        let late = slow.code.as_deref().map(|code| handed_in(slow.port, code));
        served.stop();
        assert_eq!(
            opened,
            (ExitCode::SUCCESS, format!("{OPENED}\n"), String::new())
        );
        assert_eq!(code, ExitCode::FAILURE, "{output}");
        assert!(errors.contains("No page of Hive opened"), "{errors}");
        assert_eq!(
            late,
            Some(200),
            "the code still opens the page after the command ended"
        );
    }

    /// The first start of a snap makes the folder that it reads, too late for the page: the command
    /// waits no longer, takes the page away and says to run it again, which then opens Hive.
    #[test]
    fn open_with_a_snap_that_starts_for_the_first_time_says_at_once_to_run_it_again() {
        /// A snap that is there from its first start on, and a page that opens from its folder.
        struct FirstStart {
            user: PathBuf,
            opened: Vec<PathBuf>,
            waited: usize,
        }

        impl Opener for FirstStart {
            fn open(&mut self, file: &Path) -> io::Result<()> {
                self.opened.push(file.to_owned());
                Ok(())
            }

            fn snap(&mut self) -> Option<(Snap, PathBuf)> {
                Some((Snap::named("firefox")?, self.user.clone()))
            }

            fn wait(&mut self, _wait: Duration) {
                self.waited += 1;
                if self.waited == 3 {
                    let folder = self.user.join("snap").join("firefox").join("common");
                    fs::create_dir_all(folder).expect("the snap makes its folder");
                }
            }
        }

        let test = Home::new("open-snap-first").expect("a folder of the test");
        let home = test.folder().join(".hive");
        fs::create_dir(&home).expect("the home of the test");
        let mut opener = FirstStart {
            user: test.folder().to_owned(),
            opened: Vec::new(),
            waited: 0,
        };
        let mut answers = vec![(created(), made("secret"))];
        answers.extend(std::iter::repeat_n(said(false), 4));
        let heard = answering(&home, answers);
        let (code, output, errors) = ran(&home, &[], &mut opener);
        assert_eq!((code, output.as_str()), (ExitCode::FAILURE, ""), "{errors}");
        assert!(
            errors.contains("the snap firefox, which started for the first time")
                && errors.contains("Run `hive open` again")
                && errors.contains("hive open --print")
                && !errors.contains("secret"),
            "{errors}"
        );
        assert_eq!(
            heard.iter().count(),
            5,
            "it asks no more once the snap started"
        );
        assert_eq!(opener.opened, [home.join(PAGE_FILE)]);
        assert!(!home.join(PAGE_FILE).exists(), "nobody can read the page");

        // From then on the page lies in the folder, and a page that takes a moment is waited for.
        let _heard = answering(
            &home,
            vec![(created(), made("secret")), said(false), said(true)],
        );
        let (code, output, errors) = ran(&home, &[], &mut opener);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert_eq!(output, format!("{OPENED}\n"));
        assert_eq!(
            opener.opened[1],
            Snap::named("firefox")
                .expect("a name")
                .folder(test.folder())
                .join(snap::PAGE_FILE)
        );
    }

    /// The command waits for a daemon that starts, and asks it for one code once it serves.
    #[test]
    fn open_waits_for_a_daemon_that_starts() {
        let made: serde_json::Value = serde_json::from_str(&made("secret")).expect("JSON");
        let daemon = || Fake::new().answering(CODES_PATH, created(), made.clone());
        let ran = starts::waits(daemon, &["open", "--print"], cli::code::Code::Failed);
        assert_eq!(ran.code, ExitCode::SUCCESS, "{ran:?}");
        assert!(ran.output.ends_with("/ui/cockpit#code=secret\n"), "{ran:?}");
        let codes = ran.asked.iter().filter(|line| *line == "POST /v1/codes");
        assert_eq!(codes.count(), 1, "{ran:?}");
    }

    #[test]
    fn open_without_a_daemon_says_so() {
        let test = Home::new("open").expect("a home of the test");
        let mut opener = Never;
        assert_eq!(
            ran(test.folder(), &[], &mut opener),
            (
                ExitCode::FAILURE,
                String::new(),
                format!(
                    "hive open: No daemon runs in the home {}: start it with hive daemon start.\n",
                    test.folder().display()
                )
            )
        );
        assert!(!test.folder().join(PAGE_FILE).exists());
    }
}
