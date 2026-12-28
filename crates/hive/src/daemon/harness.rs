//! What a harness is as a process: the program that it runs, and how it names its process to what it
//! starts.
//!
//! An agent runs as the person's user, and whose a request is hangs on which processes are the
//! harness of a session (`holder.rs`, `watch.rs`). Two things tell them.
//!
//! # The program
//!
//! A hook names the process of its harness, and any program of the user can send a hook. One that
//! named the terminal of the person, or the first process of the system, would make everything below
//! it a session's, and keep the person from answering there. So a process counts as the harness of a
//! session only where it can be one ([`Role::Harness`]): it runs the program of a harness, by its name
//! or by its file, and it is neither the first process of the system nor the daemon. A process whose
//! program the system does not say is not taken for one ([`Role::Untold`]).
//!
//! A process that the daemon descends from is no exception. A session that starts the daemon in its
//! own tree, as in a shell that it puts into the background, is still a session, and what comes from
//! it is no more the person's than before.
//!
//! Claude Code runs as `claude`, or on Windows `claude.exe`. Its own installer keeps the file of
//! each version under the name of the version, in `claude/versions`, and `claude` is a link to one,
//! so on Linux and macOS the file is told by the two folders. It replaces its file while it runs, and
//! on Windows gives the old one another name, so the name that counts is the one that the process was
//! started by (`sources::Program`). An installation that has `node` run it names its process
//! `claude` on Linux. Elsewhere such a one is not told from any other program of `node`, so its
//! process is not known, as if no hook had named it.
//!
//! The keeper of a session that Hive launched is told by its program as well ([`can_keep`]): the one of Hive, by the
//! name that it was started by, and it is the parent of the harness. So no record of a keeper names the terminal of
//! the person, nor another `hive` of theirs.
//!
//! # The variable
//!
//! A harness names its process to what it starts in a variable of the environment, which the shim of
//! the hooks reads (`cli::hook::harness_process`), and what is started below hands it on. So a
//! process whose parents the system no longer tells still says below which harness it was started
//! ([`named_in`]). It may say so of its own accord, and a process that takes the variable out of its
//! environment says nothing. Neither does a program of Git Bash's own on Windows, which holds the variable
//! and does not show it (`sources::Variable::Bare`), and that is told apart. Hive believes it only to refuse: a process that it names has to count as
//! a session's by what the watch holds.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::Path;

use super::holder;
use super::sources::{self, Process, Program, Variable};
use crate::cli::hook::harness_process;

/// A harness that names its process.
struct Harness {
    /// Its name, as its adapter declares it, by which the shim knows its variable.
    name: &'static str,
    /// Whether a program is its own.
    runs: fn(&Program) -> bool,
}

/// Every harness that names its process. One that its adapter's hooks name and that is not here
/// counts for no session, so an adapter whose hooks name a process brings its program here.
const HARNESSES: [Harness; 1] = [Harness {
    name: "claude-code",
    runs: claude_code,
}];

/// The ids of the first processes of the system: that of the kernel and the one that stands for no
/// process on Windows, and the one that starts every other elsewhere.
const FIRST: &[u32] = if cfg!(windows) { &[0, 4] } else { &[1] };

/// Whether the program is Claude Code (the module doc, The program).
fn claude_code(program: &Program) -> bool {
    const NAME: &str = "claude";
    let named = |name: &str| {
        let name = name.strip_suffix(".exe").unwrap_or(name);
        name.eq_ignore_ascii_case(NAME)
    };
    let version = |file: &Path| {
        let mut above = file.ancestors().skip(1).filter_map(Path::file_name);
        above.next().is_some_and(|folder| folder == "versions")
            && above.next().is_some_and(|folder| folder == NAME)
    };
    named(&program.name)
        || program.file.as_deref().is_some_and(|file| {
            file.file_name()
                .is_some_and(|name| named(&name.to_string_lossy()))
                || version(file)
        })
}

/// What a process that runs can be to a session (the module doc, The program).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// It runs the program of a harness, so it can be the harness of a session.
    Harness,
    /// It is no harness.
    Other,
    /// The system does not say its program.
    Untold,
}

/// The role of the process of the id `id` that runs `program`, where `daemon` is the id of the
/// daemon's own process.
fn role(id: u32, program: Option<&Program>, daemon: u32) -> Role {
    if FIRST.contains(&id) || id == daemon {
        return Role::Other;
    }
    match program {
        None => Role::Untold,
        Some(program) if HARNESSES.iter().any(|harness| (harness.runs)(program)) => Role::Harness,
        Some(_) => Role::Other,
    }
}

/// The role of `process`, a process that runs, as the system names its program, where this process
/// is the daemon.
pub fn of_the_system(process: Process) -> Role {
    role(
        process.id,
        sources::program(process).as_ref(),
        std::process::id(),
    )
}

/// Whether `process`, which runs, can be the keeper of the session of `harness` (the module doc, The program): it runs
/// the program of Hive, or the one that the daemon runs where that has another name, it is not the daemon, and it
/// started the harness.
pub fn can_keep(process: Process, harness: Process) -> bool {
    let daemon = std::process::id();
    let own = sources::process(daemon).and_then(sources::program);
    keeps(process.id, sources::program(process), own, daemon) && holder::is_child(harness, process)
}

/// Whether the process `id`, which runs `program`, can be a keeper of the daemon, which is the process `daemon` and
/// runs `own`.
fn keeps(id: u32, program: Option<Program>, own: Option<Program>, daemon: u32) -> bool {
    let named = |program: Program| {
        let name = program.name.to_ascii_lowercase();
        name.strip_suffix(".exe").map(str::to_owned).unwrap_or(name)
    };
    let own = own.map(named);
    id != daemon
        && program
            .map(named)
            .is_some_and(|name| name == "hive" || own == Some(name))
}

/// What the environment of a process says of the harness below which it was started.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Around {
    /// It names the process of this id as that harness.
    Names(u32),
    /// It names none.
    Silent,
    /// It names none that Windows shows, and its program goes by more than that
    /// (`sources::Variable::Bare`).
    Bare,
    /// The process runs no more.
    Ended,
    /// It is empty, as that of a process whose program the system still puts in place (Linux,
    /// `sources::Variable::Empty`): once the program is there, the same question may name one.
    Empty,
    /// It does not read.
    Unread,
}

/// What an environment says of the harness below which its process was started, where `variable`
/// says what it holds of a variable (the module doc, The variable).
pub fn named_in(variable: impl Fn(&str) -> Variable) -> Around {
    let untold = Cell::new(Around::Silent);
    let value = |name: &str| {
        untold.set(match variable(name) {
            Variable::Set(value) => return Some(OsString::from(value)),
            Variable::Unset => return None,
            Variable::Bare => Around::Bare,
            Variable::Ended => Around::Ended,
            Variable::Empty => Around::Empty,
            Variable::Unread => Around::Unread,
        });
        None
    };
    let named = HARNESSES
        .iter()
        .find_map(|harness| harness_process(harness.name, &value));
    named.map_or(untold.get(), Around::Names)
}

/// The variables in which a harness names its process to what it starts.
pub fn variables() -> Vec<String> {
    let names = RefCell::new(Vec::new());
    named_in(|name| {
        names.borrow_mut().push(name.to_owned());
        Variable::Unset
    });
    names.into_inner()
}

/// A process that a test starts as the harness of a session.
#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
pub(crate) mod testing {
    use std::io::{self, BufRead as _, BufReader, Read as _};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};

    use hive_testkit::runner::home::Home;

    /// The variable that tells [`helper`] what to do: `waits`, or `runs`.
    const ASKED: &str = "HIVE_HARNESS_HELPER";

    /// The variables that name the shell of a helper that runs a line, and the line.
    const SHELL: &str = "HIVE_HARNESS_SHELL";
    const LINE: &str = "HIVE_HARNESS_LINE";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "daemon::harness::testing::helper";

    /// What a helper writes before the id of the process that it started.
    const BELOW: &str = "started the process ";

    /// What a helper that waits writes once it runs. The system may still name the program of the one
    /// that started it for a moment after the start gave its id.
    const RUNS: &str = "the helper runs";

    /// This test executable, running as the program `claude` until the test lets go of it, so that
    /// the daemon takes it for a harness as it takes any (`harness.rs`). Its file is a second name of
    /// the executable, or a copy of it, in a folder of its own, which goes with it.
    pub(crate) struct Claude {
        child: Child,
        _folder: Home,
    }

    impl Claude {
        /// One that does nothing, and runs as the program that it is.
        pub(crate) fn start() -> Self {
            let mut started = Self::asked("waits", &[]);
            let said = started.said(|line| line.contains(RUNS).then_some(()));
            said.expect("the helper says that it runs");
            started
        }

        /// What `finds` finds in the first of the lines that the helper writes in which it finds
        /// anything.
        fn said<T>(&mut self, finds: impl FnMut(String) -> Option<T>) -> Option<T> {
            let said = self.child.stdout.take().expect("its output");
            let mut lines = BufReader::new(said).lines().map_while(Result::ok);
            lines.find_map(finds)
        }

        /// One that runs `line` in the shell `shell`, as an agent runs a command: with its id in the
        /// variable `CLAUDE_PID`, and with `given` in the environment.
        pub(crate) fn runs(shell: &Path, line: &str, given: &[(&str, &str)]) -> Self {
            let shell = shell.to_str().expect("a path in plain text");
            let own = [(SHELL, shell), (LINE, line)];
            Self::asked("runs", &[&own, given].concat())
        }

        /// One that started a process below it, which does nothing, and the id of that one.
        pub(crate) fn with_a_child() -> (Self, u32) {
            Self::asked("starts", &[]).with_its_child()
        }

        fn with_its_child(mut self) -> (Self, u32) {
            let id = self.said(|line| line.split(BELOW).nth(1)?.trim().parse().ok());
            (self, id.expect("the helper says which process it started"))
        }

        /// The same, running as the program `hive`.
        pub(crate) fn of_hive_with_a_child() -> (Self, u32) {
            Self::named("hive", "starts", &[]).with_its_child()
        }

        fn asked(what: &str, given: &[(&str, &str)]) -> Self {
            Self::named("claude", what, given)
        }

        fn named(name: &str, what: &str, given: &[(&str, &str)]) -> Self {
            let folder = Home::new("claude").expect("a folder of the test");
            let own = std::env::current_exe().expect("the test knows its program");
            let file = folder
                .folder()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            // A link where the system makes one, since the executable is large. macOS may name any
            // process of a file with two names by either of them, so there it is a copy.
            let linked = !cfg!(target_os = "macos") && std::fs::hard_link(&own, &file).is_ok();
            if !linked {
                std::fs::copy(&own, &file).expect("the program of the test under another name");
            }
            let mut command = command(&file);
            command.env(ASKED, what).envs(given.iter().copied());
            if what != "runs" {
                command.stdout(Stdio::piped());
            }
            Self {
                child: (command.spawn()).unwrap_or_else(|why| panic!("no harness starts: {why}")),
                _folder: folder,
            }
        }

        /// The id of its process.
        pub(crate) fn id(&self) -> u32 {
            self.child.id()
        }

        /// Has it show the daemon no memory of its own, as one with more rights
        /// ([`shows_no_memory`]).
        #[cfg(windows)]
        pub(crate) fn has_more_rights(&self) {
            use std::os::windows::io::AsRawHandle as _;

            shows_no_memory(self.child.as_raw_handle());
        }
    }

    impl Drop for Claude {
        /// Ends its input, at which it ends what it started and itself.
        fn drop(&mut self) {
            drop(self.child.stdin.take());
            let _ = self.child.wait();
        }
    }

    /// Leaves everyone the right to ask when the process of `handle` was made and which program it
    /// runs, and no other, as Windows leaves a process of the person of a process of an administrator.
    /// The handle is open with every right.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that set the access list of a process, which the standard library does not give"
    )]
    pub(crate) fn shows_no_memory(handle: std::os::windows::io::RawHandle) {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows_sys::Win32::Security::{
            DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SetKernelObjectSecurity,
        };
        use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;

        let list: Vec<u16> = format!("D:P(A;;{PROCESS_QUERY_LIMITED_INFORMATION:#x};;;WD)")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut described: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the list is a text that ends in a zero, the place of the description is one of
        // its own, and the length is not asked for.
        let read = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                list.as_ptr(),
                SDDL_REVISION_1,
                &raw mut described,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: the handle is open with every right, and the description is the one
        // that the call above made.
        let set = unsafe { SetKernelObjectSecurity(handle, DACL_SECURITY_INFORMATION, described) };
        let error = std::io::Error::last_os_error();
        // SAFETY: Windows made the description for this call to free, once.
        unsafe { LocalFree(described) };
        assert_ne!(set, 0, "{error}");
    }

    /// Takes from this process the right to debug, where it holds it: with that right, which a process
    /// of an administrator may have switched on, Windows opens every process and asks no access list,
    /// so a test of one that shows no memory ([`shows_no_memory`]) needs a process without it.
    #[cfg(windows)]
    pub(crate) fn without_the_right_to_debug() {
        without_the_right(windows_sys::Win32::Security::SE_DEBUG_NAME);
    }

    /// Takes from this process the rights to back up and to restore, where it holds them: with the first
    /// one, which a process of an administrator may have switched on, Windows lists a folder whatever its
    /// access list denies, and with the second it changes what lies in one. So a test of a folder that lets
    /// nobody in needs a process without them.
    #[cfg(windows)]
    pub(crate) fn without_the_rights_past_a_folder() {
        use windows_sys::Win32::Security::{SE_BACKUP_NAME, SE_RESTORE_NAME};

        without_the_right(SE_BACKUP_NAME);
        without_the_right(SE_RESTORE_NAME);
    }

    /// Takes from this process the right that Windows calls `name`, where it holds it. The right is
    /// switched off for as long as the process of the test runs, and never on. Where that fails, the test
    /// fails here, as it would say nothing of the daemon.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that switch a right of this process off, which the standard library does not give"
    )]
    fn without_the_right(name: windows_sys::core::PCWSTR) {
        use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
        use windows_sys::Win32::Foundation::{ERROR_NOT_ALL_ASSIGNED, ERROR_SUCCESS, HANDLE, LUID};
        use windows_sys::Win32::Security::{
            AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
            TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
        };
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        const KEPT: &str = "this test needs a process without a right that passes over access lists, and the right was not taken away: ";

        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: the handle of this process needs no close, and the place of the token is one of
        // its own.
        let opened = unsafe {
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &raw mut token)
        };
        assert_ne!(opened, 0, "{KEPT}{}", io::Error::last_os_error());
        // SAFETY: Windows opened the handle for this call to close, once.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut right = LUID::default();
        // SAFETY: the name is a text of the library that ends in a zero, and the place of the
        // answer is one of its own.
        let found = unsafe { LookupPrivilegeValueW(std::ptr::null(), name, &raw mut right) };
        assert_ne!(found, 0, "{KEPT}{}", io::Error::last_os_error());
        let off = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: right,
                Attributes: 0,
            }],
        };
        // SAFETY: the token is open for this, the state holds the one right that it counts, and
        // what stood before is not asked for. A token without the right keeps what it has.
        let set = unsafe {
            AdjustTokenPrivileges(
                token.as_raw_handle(),
                0,
                &raw const off,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        // The call says by its error too whether the token had the right: without it, nothing is left
        // to take.
        let said = io::Error::last_os_error();
        let of = |code: u32| said.raw_os_error() == i32::try_from(code).ok();
        assert!(
            set != 0 && (of(ERROR_SUCCESS) || of(ERROR_NOT_ALL_ASSIGNED)),
            "{KEPT}{said}"
        );
    }

    /// Has this process show no memory of its own ([`shows_no_memory`]).
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that names this process by a handle, which the standard library does not give"
    )]
    pub(crate) fn this_shows_no_memory() {
        // SAFETY: the call takes nothing and gives a handle that needs no close.
        shows_no_memory(unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() });
    }

    /// The program `file`, a name of this test executable, which runs [`helper`] alone.
    fn command(file: &Path) -> Command {
        let mut command = Command::new(file);
        command
            .args([HELPER, "--exact", "--ignored", "--nocapture"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// The program of the tests that ask for a harness, in a process of its own: it does nothing
    /// without its variable. It does what it is asked, and then waits until its input ends.
    #[test]
    #[ignore = "a helper program of block B14 that tests of the daemon start; it does nothing without its variable"]
    fn helper() {
        let Some(asked) = std::env::var_os(ASKED) else {
            return;
        };
        let mut below = match asked.to_str() {
            Some("waits") => {
                println!("{RUNS}");
                None
            }
            Some("starts") => {
                let own = std::env::current_exe().expect("the helper knows its program");
                let below = (command(&own).env(ASKED, "waits").spawn()).expect("a process below");
                println!("{BELOW}{}", below.id());
                Some(below)
            }
            Some("runs") => {
                let shell = std::env::var_os(SHELL).expect("a shell");
                let mut line = Command::new(shell);
                line.arg("-c")
                    .arg(std::env::var_os(LINE).expect("a line"))
                    .env_remove(ASKED)
                    .env("CLAUDE_PID", std::process::id().to_string())
                    .stdin(Stdio::null());
                Some(line.spawn().expect("the shell starts"))
            }
            other => panic!("the helper is asked to {other:?}"),
        };
        let _ = io::stdin().read_to_end(&mut Vec::new());
        if let Some(below) = &mut below {
            drop(below.stdin.take());
            let _ = below.wait();
        }
    }

    /// A process that the tests start as a harness is one by the rule of the daemon, and this
    /// test's own is none.
    #[test]
    fn a_harness_of_a_test_is_one() {
        use super::{Role, of_the_system};
        use crate::daemon::sources;

        let role = |id: u32| of_the_system(sources::process(id).expect("it runs"));
        let claude = Claude::start();
        assert_eq!(role(claude.id()), Role::Harness);
        assert_eq!(role(std::process::id()), Role::Other);
        let (claude, below) = Claude::with_a_child();
        assert_eq!(role(claude.id()), Role::Harness);
        assert_ne!(below, claude.id());
        assert!(sources::process(below).is_some(), "the one below it runs");
    }

    /// The keeper of a harness is the `hive` that started it. Another `hive` of the person is none, whatever a file
    /// says, and neither is another program that started the harness, as a terminal.
    #[test]
    fn only_the_hive_that_started_the_harness_is_its_keeper() {
        use super::can_keep;
        use crate::daemon::sources;

        let process = |id: u32| sources::process(id).expect("it runs");
        let (hive, harness) = Claude::of_hive_with_a_child();
        let (another, _below) = Claude::of_hive_with_a_child();
        let (terminal, in_it) = Claude::with_a_child();
        let [hive, another, terminal] = [&hive, &another, &terminal].map(|of| process(of.id()));
        assert!(can_keep(hive, process(harness)));
        assert!(!can_keep(another, process(harness)), "another hive");
        assert!(!can_keep(terminal, process(in_it)), "another program");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn program(name: &str, file: Option<&str>) -> Program {
        Program {
            name: name.to_owned(),
            file: file.map(PathBuf::from),
        }
    }

    /// The programs that Claude Code runs as count, and nothing that a person works in does, nor a
    /// program that only bears a part of the name.
    #[test]
    fn only_the_program_of_a_harness_can_be_one() {
        for (name, file) in [
            ("claude", None),
            ("claude.exe", Some("/tools/bin/claude.exe")),
            ("Claude.exe", None),
            ("claude", Some("/tools/node/bin/node")),
            (
                "2.1.354",
                Some("/home/x/.local/share/claude/versions/2.1.354"),
            ),
            ("main", Some("/tools/bin/claude")),
        ] {
            let program = program(name, file);
            assert_eq!(role(41, Some(&program), 7), Role::Harness, "{program:?}");
        }
        for (name, file) in [
            ("systemd", None),
            ("bash", Some("/usr/bin/bash")),
            ("WindowsTerminal.exe", None),
            ("explorer.exe", None),
            ("node", Some("/tools/node/bin/node")),
            ("hive", Some("/tools/bin/hive")),
            ("claude-notes", Some("/tools/bin/claude-notes")),
            ("2.1.354", Some("/home/x/other/versions/2.1.354")),
            ("bash", Some("/home/x/claude/versions/bin/bash")),
        ] {
            let program = program(name, file);
            assert_eq!(role(41, Some(&program), 7), Role::Other, "{program:?}");
        }
        assert_eq!(role(41, None, 7), Role::Untold);
    }

    /// The first process of the system and the daemon are no harness, whatever program they run.
    #[test]
    fn the_first_process_and_the_daemon_are_no_harness() {
        let claude = program("claude", None);
        for first in FIRST {
            assert_eq!(role(*first, Some(&claude), 7), Role::Other, "{first}");
        }
        assert_eq!(role(41, Some(&claude), 41), Role::Other, "the daemon");
        assert_eq!(role(41, Some(&claude), 7), Role::Harness);
    }

    /// A keeper runs the program of Hive, also an earlier or a later one than the daemon, or the one that the daemon
    /// runs. Nothing that a person works in is one, nor the harness, nor the daemon.
    #[test]
    fn only_the_program_of_hive_can_keep() {
        let own = |name: &str| Some(program(name, None));
        for (name, daemon) in [
            ("hive", "hive"),
            ("hive.exe", "hive.exe"),
            ("Hive.exe", "hive-new.exe"),
            ("hive-new.exe", "hive-new.exe"),
        ] {
            assert!(keeps(41, own(name), own(daemon), 7), "{name}, {daemon}");
            assert!(!keeps(7, own(name), own(daemon), 7), "the daemon, {name}");
        }
        for name in ["bash", "WindowsTerminal.exe", "claude", "hive-notes"] {
            assert!(!keeps(41, own(name), own("hive"), 7), "{name}");
        }
        assert!(keeps(41, own("hive"), None, 7), "its own is not told");
        assert!(!keeps(41, None, None, 7), "the system does not say");
    }

    /// The environment names the harness in the variable that the shim of its hooks reads, by the
    /// same rule, and one that does not read, one that shows a part and that of a process that ended are
    /// told from one that names none.
    #[test]
    fn an_environment_names_the_harness_as_the_shim_reads_it() {
        let says = |value: Variable| {
            named_in(|name| {
                if name == "CLAUDE_PID" {
                    value.clone()
                } else {
                    Variable::Unset
                }
            })
        };
        assert_eq!(says(Variable::Set("4711".to_owned())), Around::Names(4711));
        for none in ["", "0", "04", "+4", "4 ", "x", "4294967296"] {
            assert_eq!(
                says(Variable::Set(none.to_owned())),
                Around::Silent,
                "{none:?}"
            );
        }
        assert_eq!(says(Variable::Unset), Around::Silent);
        assert_eq!(says(Variable::Unread), Around::Unread);
        assert_eq!(says(Variable::Bare), Around::Bare);
        assert_eq!(says(Variable::Ended), Around::Ended);
        assert_eq!(says(Variable::Empty), Around::Empty);
    }
}
