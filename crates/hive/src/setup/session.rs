//! The user of this process and the session that it runs in, as setup needs to know them before
//! its first step.
//!
//! - **Elevated** ([`elevated`]). Setup and undo refuse a process that runs as root, as SYSTEM, or
//!   on Windows with the full token that an administrator asks User Account Control for (Run as
//!   administrator), before any step: the binary, the path, the entry of the start at logon and
//!   the profiles would be another user's, or made with rights that the user cannot change. The
//!   person runs `hive setup` as themselves. An administrator whose session holds one token, as
//!   where User Account Control is off, as on the hosted runners of CI, runs as themselves. A token
//!   that does not read is refused as well ([`judged`]): the refusal fails closed.
//! - **The start at logon** ([`logon`]). `hive daemon install` (block B14) registers an entry with
//!   the system's start at logon, which some sessions cannot reach: Linux without a manager of the
//!   user (a container, WSL without systemd), where `systemctl --user` finds no
//!   `$XDG_RUNTIME_DIR/systemd/private`, and macOS without a graphical session of the user, as over
//!   SSH, where the domain `gui/<uid>` of launchd is missing. Setup starts the daemon once with
//!   `hive daemon start` there, and says so. The look reads files and starts no program: on Linux
//!   it looks for that socket, and on macOS it asks whether the console is the user's.
//!
//! - **A session at the desktop** ([`at_the_desktop`]). On Windows the entry starts the daemon in a
//!   session at the desktop alone, so over SSH with none there setup says when the daemon starts.
//!
//! The calls of the system that name the user of the process and read the token of Windows are
//! not in the standard library: the unsafe code is allowed by name in the two inner modules.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hive_core::place::System;

/// The console of macOS, whose owner is the user logged in to the graphical session.
pub const CONSOLE: &str = "/dev/console";

/// What the token of a Windows process says: whether it is the full token of a split pair, and
/// whether its user is SYSTEM. `None` where that part of the token does not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    /// Whether the token is the full one of a split pair (Run as administrator).
    pub full: Option<bool>,
    /// Whether the user of the token is SYSTEM.
    pub system: Option<bool>,
}

/// Whether the process runs as root, as SYSTEM, or with an elevated token of Windows.
pub fn elevated() -> bool {
    #[cfg(unix)]
    {
        root(user::effective())
    }
    #[cfg(windows)]
    {
        judged(token::read())
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

/// Whether the effective user `uid` of a process is root.
pub fn root(uid: u32) -> bool {
    uid == 0
}

/// Whether a token of Windows is refused: the full token of a split pair, the token of SYSTEM, and
/// a token that cannot be opened (`None`) or of which a part does not read. A token that the
/// system does not let this process read is no proof that it is not elevated, so it is refused.
pub fn judged(token: Option<Token>) -> bool {
    token.is_none_or(|token| token.full != Some(false) || token.system != Some(false))
}

/// Whether a session of the user is at a desktop, on Windows, where an entry of the start at logon
/// starts its program in such a session alone: the one of this process, or one in which a program of
/// the user runs. A session of OpenSSH is none. What the system does not say counts as one, so that
/// nothing is passed over for it. Every other system has no such rule.
pub fn at_the_desktop() -> bool {
    #[cfg(windows)]
    {
        token::at_the_desktop().unwrap_or(true)
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// The effective user of this process, on the systems that have one.
pub fn user() -> Option<u32> {
    #[cfg(unix)]
    {
        Some(user::effective())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The owner of the file at `path`, on the systems that have file modes. A file that is not there
/// has none.
pub fn owner(path: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::metadata(path).ok().map(|metadata| metadata.uid())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Whether the system's start at logon can be reached from this session (the module doc). `env`
/// reads a variable of the environment, `exists` says whether a path is there, `owner` gives
/// the owner of a file ([`owner`]) and `user` is the effective user of this process
/// ([`user()`]). On macOS the session reaches it where the owner of [`CONSOLE`] is the user,
/// which is so where the user is logged in to the graphical session.
pub fn logon(
    system: System,
    env: &dyn Fn(&str) -> Option<OsString>,
    exists: &dyn Fn(&Path) -> bool,
    owner: &dyn Fn(&Path) -> Option<u32>,
    user: Option<u32>,
) -> bool {
    match system {
        System::Windows => true,
        System::Linux => env("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .is_some_and(|folder| exists(&folder.join("systemd").join("private"))),
        System::MacOs => user.is_some_and(|user| owner(Path::new(CONSOLE)) == Some(user)),
    }
}

/// The folder in which `hive daemon install` (block B14, `daemon/install`) writes the entry of
/// the start at logon for the user's folder `user`, with `env` a variable of the environment:
/// `$XDG_CONFIG_HOME/systemd/user` on Linux where that variable is a full path, and else
/// `~/.config/systemd/user`; `~/Library/LaunchAgents` on macOS. Windows keeps its entry in the
/// registry, in no folder, and a user whose folder is not known has none either. Setup names the
/// folders of it that are not there among those that it makes, so that undo removes each that is
/// then empty, as it removes those of the binary and of the home.
pub fn logon_folder(
    system: System,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: Option<&Path>,
) -> Option<PathBuf> {
    match system {
        System::Windows => None,
        System::Linux => env("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|named| named.is_absolute())
            .or_else(|| user.map(|user| user.join(".config")))
            .map(|config| config.join("systemd").join("user")),
        System::MacOs => user.map(|user| user.join("Library").join("LaunchAgents")),
    }
}

/// The user of this process on the systems that have file modes.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the call of the system that names the effective user of this process, which the standard library does not give"
)]
mod user {
    /// The effective user of this process.
    pub(super) fn effective() -> u32 {
        // SAFETY: the call takes nothing, reads the user of the process and cannot fail.
        unsafe { libc::geteuid() }
    }
}

/// The token of this process on Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that open the token of this process and read its type of elevation and its user, which the standard library does not give"
)]
mod token {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, IsWellKnownSid, TOKEN_ELEVATION_TYPE, TOKEN_QUERY,
        TOKEN_USER, TokenElevationType, TokenElevationTypeFull, TokenSessionId, TokenUser,
        WinLocalSystemSid,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// The most bytes of the user of a token: a `TOKEN_USER` and a SID of at most 68 bytes.
    const USER_MOST: usize = 128;

    use super::Token;

    /// What the token of this process says ([`super::judged`] judges it): whether it is the full
    /// token of an administrator that the user asked for (Run as administrator, where User Account
    /// Control splits the token), and whether it is the token of SYSTEM. An administrator whose
    /// session has no split token, as where User Account Control is off, runs setup as themselves,
    /// in their own folders and keys. `None` where the token does not open.
    pub(super) fn read() -> Option<Token> {
        // SAFETY: the handle of the current process is a pseudo handle that needs no closing.
        let token = of_process(unsafe { GetCurrentProcess() })?;
        Some(Token {
            full: full(&token),
            system: system(&token),
        })
    }

    /// Whether this process, or another of its user, runs in a session other than 0, which is that of
    /// the services: `None` where the system does not say.
    pub(super) fn at_the_desktop() -> Option<bool> {
        // SAFETY: the handle of the current process is a pseudo handle that needs no closing.
        let own = of_process(unsafe { GetCurrentProcess() })?;
        if session(&own)? != 0 {
            return Some(true);
        }
        let own = user(&own)?;
        // SAFETY: the call takes two numbers and gives a handle or INVALID_HANDLE_VALUE.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: the call gave a handle of a snapshot, which this value owns and closes.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
            ..Default::default()
        };
        // SAFETY: the snapshot is open, and the entry holds its own size, as the call asks.
        let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &raw mut entry) };
        while more != 0 {
            if runs_at_a_desktop(entry.th32ProcessID, &own) {
                return Some(true);
            }
            // SAFETY: as above.
            more = unsafe { Process32NextW(snapshot.as_raw_handle(), &raw mut entry) };
        }
        Some(false)
    }

    /// Whether the process `process` is of the user `own` and runs in a session other than 0. One
    /// that does not open is another user's, or has ended.
    fn runs_at_a_desktop(process: u32, own: &User) -> bool {
        // SAFETY: the call takes numbers and gives a handle or none.
        let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
        if raw.is_null() {
            return false;
        }
        // SAFETY: the call gave a handle of a process, which this value owns and closes.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let Some(token) = of_process(handle.as_raw_handle()) else {
            return false;
        };
        session(&token).is_some_and(|session| session != 0)
            && user(&token).is_some_and(|user| {
                // SAFETY: each buffer holds a whole TOKEN_USER, whose SID lies in the same buffer.
                unsafe {
                    let (one, other) = (
                        &*user.as_ptr().cast::<TOKEN_USER>(),
                        &*own.as_ptr().cast::<TOKEN_USER>(),
                    );
                    EqualSid(one.User.Sid, other.User.Sid) != 0
                }
            })
    }

    /// The token of a process, open to be read.
    fn of_process(process: HANDLE) -> Option<OwnedHandle> {
        let mut raw: HANDLE = std::ptr::null_mut();
        // SAFETY: the handle of the process is open, and the call writes one handle into `raw`.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut raw) } == 0 {
            return None;
        }
        // SAFETY: the call gave a handle of a token, which this value owns and closes.
        Some(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    /// The session of a token.
    fn session(token: &OwnedHandle) -> Option<u32> {
        let (mut session, mut size) = (0_u32, 0_u32);
        // SAFETY: the buffer is a number of 32 bits, as the class asks, and the token is open.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenSessionId,
                (&raw mut session).cast(),
                4,
                &raw mut size,
            )
        };
        (read != 0).then_some(session)
    }

    /// A `TOKEN_USER` with its SID, in a buffer of pointers' alignment, on the heap, so that the SID
    /// to which it points stays where it is.
    type User = Box<[usize; USER_MOST / size_of::<usize>()]>;

    /// The user of a token.
    fn user(token: &OwnedHandle) -> Option<User> {
        let mut buffer: User = Box::new([0; USER_MOST / size_of::<usize>()]);
        let mut size = 0_u32;
        let length = u32::try_from(USER_MOST).unwrap_or(u32::MAX);
        // SAFETY: the buffer is aligned for a TOKEN_USER and of the length given, and the token is
        // open. The call writes the TOKEN_USER and the SID that it points to into the buffer.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                length,
                &raw mut size,
            )
        };
        (read != 0).then_some(buffer)
    }

    /// Whether the token is the full one of a split pair: `None` where it does not read.
    fn full(token: &OwnedHandle) -> Option<bool> {
        let mut kind: TOKEN_ELEVATION_TYPE = 0;
        let mut size = 0_u32;
        let length = u32::try_from(size_of::<TOKEN_ELEVATION_TYPE>()).unwrap_or(u32::MAX);
        // SAFETY: the buffer is a TOKEN_ELEVATION_TYPE of the length given, and the token is open.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenElevationType,
                (&raw mut kind).cast(),
                length,
                &raw mut size,
            )
        };
        (read != 0).then_some(kind == TokenElevationTypeFull)
    }

    /// Whether the user of the token is SYSTEM: `None` where it does not read.
    fn system(token: &OwnedHandle) -> Option<bool> {
        let buffer = user(token)?;
        // SAFETY: the buffer holds a whole TOKEN_USER at its start, whose SID lies in the buffer,
        // which lives until the end of this function.
        Some(unsafe {
            let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            IsWellKnownSid(user.User.Sid, WinLocalSystemSid) != 0
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A full path of the system that runs the test, for an invented folder.
    fn full(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        parts
            .iter()
            .fold(PathBuf::from(root), |path, part| path.join(part))
    }

    #[test]
    fn linux_reaches_the_start_at_logon_where_the_manager_of_the_user_has_its_socket() {
        let runtime = |named: Option<PathBuf>| {
            move |name: &str| {
                (name == "XDG_RUNTIME_DIR").then(|| named.clone().map(OsString::from))?
            }
        };
        let runs = full(&["run", "user", "1000"]);
        let socket = runs.join("systemd").join("private");
        let there = |path: &Path| path == socket;
        let nobody = |_: &Path| None;
        assert!(logon(
            System::Linux,
            &runtime(Some(runs)),
            &there,
            &nobody,
            None
        ));
        assert!(
            !logon(System::Linux, &runtime(None), &there, &nobody, None),
            "a session without XDG_RUNTIME_DIR, as in a container, reaches no manager"
        );
        assert!(
            !logon(
                System::Linux,
                &runtime(Some(full(&["run", "user", "1001"]))),
                &there,
                &nobody,
                None
            ),
            "a runtime folder without the socket of systemd is no manager"
        );
        assert!(
            !logon(
                System::Linux,
                &runtime(Some(PathBuf::from("run/user/1000"))),
                &|_| true,
                &nobody,
                None
            ),
            "a runtime folder that is no full path counts for none"
        );
        assert!(logon(
            System::Windows,
            &runtime(None),
            &|_| false,
            &nobody,
            None
        ));
    }

    #[test]
    fn macos_reaches_the_start_at_logon_where_the_console_is_the_users() {
        let none = |_: &str| None;
        let no_file = |_: &Path| false;
        let console_of = |uid: u32| move |path: &Path| (path == Path::new(CONSOLE)).then_some(uid);
        assert!(logon(
            System::MacOs,
            &none,
            &no_file,
            &console_of(501),
            Some(501)
        ));
        assert!(
            !logon(System::MacOs, &none, &no_file, &console_of(502), Some(501)),
            "a console of another user, as over SSH while another user is logged in"
        );
        assert!(
            !logon(System::MacOs, &none, &no_file, &|_| None, Some(501)),
            "a console that does not read"
        );
        assert!(
            !logon(System::MacOs, &none, &no_file, &console_of(501), None),
            "a process whose user is not known"
        );
    }

    #[test]
    fn root_and_an_elevated_or_unread_token_are_refused() {
        assert!(root(0), "root");
        assert!(!root(1000), "a user");
        let token = |full, system| Some(Token { full, system });
        assert!(!judged(token(Some(false), Some(false))), "a user's token");
        assert!(judged(token(Some(true), Some(false))), "the full token");
        assert!(judged(token(Some(false), Some(true))), "SYSTEM");
        assert!(
            judged(token(None, Some(false))),
            "an elevation that does not read"
        );
        assert!(
            judged(token(Some(false), None)),
            "a user that does not read"
        );
        assert!(judged(None), "a token that does not open");
    }

    #[test]
    #[cfg(unix)]
    fn the_owner_of_a_file_is_its_users_and_a_missing_file_has_none() {
        let home = hive_testkit::runner::home::Home::new("setup-session-owner")
            .expect("a folder of the test");
        let file = home.folder().join("console");
        std::fs::write(&file, b"").expect("a file is written");
        assert_eq!(owner(&file), user());
        assert_eq!(owner(&home.folder().join("missing")), None);
    }

    #[test]
    fn the_folder_of_the_start_at_logon_is_that_of_daemon_install() {
        use crate::daemon::install::{Entry, linux, macos};
        let user = full(&["home", "dev"]);
        let config = full(&["configuration"]);
        let entry = Entry {
            program: user.join(".local").join("bin").join("hive"),
            home: user.join(".hive"),
            default_home: true,
        };
        // The folder of the file that daemon install writes, by its own functions.
        let of_linux = |config: &Path| linux::file(&entry, config).parent().map(Path::to_owned);
        let of_macos = macos::file(&entry, &user).parent().map(Path::to_owned);
        let none = |_: &str| None;
        let named = |name: &str| (name == "XDG_CONFIG_HOME").then(|| config.clone().into());
        let relative = |name: &str| (name == "XDG_CONFIG_HOME").then(|| "configuration".into());
        assert_eq!(
            logon_folder(System::Linux, &none, Some(&user)),
            of_linux(&user.join(".config"))
        );
        assert_eq!(
            logon_folder(System::Linux, &named, Some(&user)),
            of_linux(&config)
        );
        assert_eq!(
            logon_folder(System::Linux, &relative, Some(&user)),
            of_linux(&user.join(".config")),
            "a variable that is no full path is passed over, as daemon install passes it over"
        );
        assert_eq!(logon_folder(System::MacOs, &none, Some(&user)), of_macos);
        assert_eq!(logon_folder(System::Windows, &named, Some(&user)), None);
        assert_eq!(logon_folder(System::Linux, &none, None), None);
    }
}
