//! The start in the background: `hive daemon start` starts the program again as
//! `hive daemon --detached`, in the same home, as a process that outlives the command line, its
//! terminal and its console, and waits until it answers.
//!
//! The process is started with no standard input, output or error of its parent, so that no pipe
//! of a terminal or of a program that ran the command stays open in it (the note of B06 on #14),
//! and it holds no handle of its parent. It works in its home, so that it holds no folder of the
//! command line that started it. A process cannot be started in a folder that is not there, so the
//! home is made first where it is missing, as the daemon makes it at its start (`listen.rs`, The
//! start): the first start on a new node is a start in a home that is not there yet.
//!
//! - **macOS and Linux:** the child begins a session of its own (`setsid` between fork and exec),
//!   so no terminal is its controlling terminal and no signal of a terminal reaches it. The
//!   standard library opens every file and socket of its own so that no child inherits it.
//! - **Windows:** the child is started detached from every console and in a group of its own
//!   (`DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP`), and breaks away from the job of its parent
//!   where the job allows it (`CREATE_BREAKAWAY_FROM_JOB`), so that a terminal whose job ends its
//!   processes does not end the daemon. Where the job refuses a breakaway, the start is made again
//!   without it, and the command says that the daemon lives as long as that job. Windows hands a
//!   new process every handle of its parent that may be inherited, and a command line started with
//!   pipes holds them as such handles, also those that its own parent let it inherit: a daemon
//!   would hold the pipes of a program that waits for their end for as long as it runs. So the
//!   child is started with a list of the handles that it inherits, which holds the null device
//!   alone (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), and is given its home as an argument (`--home`).
//!
//! On Windows the starter of a home (`again.rs`) is started in the same way, as `hive daemon --again`.
//!
//! The child gets the environment of the command without two things that hold for the command alone
//! ([`environment`]): the variable in which a harness names its process, and the one that lets a start
//! through in the shell of a session (`command.rs`). The daemon hands its environment on to every
//! session that it launches, and those would pass for processes of the session of the command.
//!
//! The command then waits for `api.json` of the home and for an answer with the proof of its nonce
//! to `GET /v1/installation`, for as long as the daemon says that it starts (`starting.rs`), and at
//! most [`super::command::WAIT_MOST`] where it says nothing. A child that ends first ends the wait
//! with its code and the last lines of the log of the home, and so does the end of a daemon of the
//! entry of the home that said that it starts.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};

use super::command::{START_IN_SESSION, let_through_below};
use super::harness::variables;
use super::home::make_own_folder;

/// A daemon that was started in the background.
#[derive(Debug)]
pub struct Spawned {
    /// The id of its process.
    pub process: u32,
    /// Whether it lives outside the job of its parent, on Windows. Always true elsewhere.
    pub broke_away: bool,
    /// The process, by which the command that started it sees it end before it answers. Its drop
    /// leaves the process running.
    watched: Watched,
}

impl Spawned {
    /// Whether the daemon ended, and with which code where it ended with one: `None` while it runs.
    pub fn ended(&mut self) -> io::Result<Option<Option<i32>>> {
        self.watched.ended()
    }

    /// The handle of its process, for a wait on several.
    #[cfg(windows)]
    pub(super) fn handle(&self) -> std::os::windows::io::BorrowedHandle<'_> {
        use std::os::windows::io::AsHandle as _;

        self.watched.0.as_handle()
    }
}

/// The program that runs now, which `start` and `install` start again.
pub fn program() -> io::Result<PathBuf> {
    std::env::current_exe()
}

/// Starts `program` as `hive daemon --detached` in `home`, detached as the module doc says, once the
/// home is there: it makes the home where it is missing, for its user alone. It does not wait for
/// the daemon.
pub fn spawn_detached(program: &Path, home: &Path) -> io::Result<Spawned> {
    make_own_folder(home)?;
    spawned(
        program,
        home,
        "--detached",
        &environment(let_through_below()),
    )
}

/// [`spawn_detached`] by the starter (`again.rs`), whose environment a command made already.
#[cfg(windows)]
pub fn spawn_next(program: &Path, home: &Path) -> io::Result<Spawned> {
    make_own_folder(home)?;
    spawned(program, home, "--detached", &environment(started_below()))
}

/// The variable in which a daemon is told the process of the harness of the session in whose shell it
/// was started, where that was let through ([`let_through_below`]): it says so in its log.
const STARTED_BELOW: &str = "HIVE_DAEMON_STARTED_BELOW";

/// The harness that [`STARTED_BELOW`] names to this process.
pub fn started_below() -> Option<u32> {
    std::env::var(STARTED_BELOW).ok()?.parse().ok()
}

/// The environment of a daemon and of its starter: that of this process without what holds for a
/// command alone (the module doc), and with `below` in [`STARTED_BELOW`].
fn environment(below: Option<u32>) -> Vec<(OsString, OsString)> {
    environment_of(std::env::vars_os(), below)
}

/// [`environment`] of the variables `given`.
fn environment_of(
    given: impl Iterator<Item = (OsString, OsString)>,
    below: Option<u32>,
) -> Vec<(OsString, OsString)> {
    let mut without = variables();
    without.extend([START_IN_SESSION.to_owned(), STARTED_BELOW.to_owned()]);
    let is = |name: &OsStr, other: &String| {
        if cfg!(windows) {
            name.eq_ignore_ascii_case(other)
        } else {
            name == OsStr::new(other)
        }
    };
    let mut kept: Vec<(OsString, OsString)> = given
        .filter(|(name, _)| !without.iter().any(|other| is(name, other)))
        .collect();
    kept.extend(below.map(|id| (STARTED_BELOW.into(), id.to_string().into())));
    // Windows asks for a block in the order of the names, whatever their case.
    kept.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    kept
}

/// Starts `program` as `hive daemon --again` in `home`, detached in the same way: the starter
/// (`again.rs`), which starts the daemon of the home, and starts it again after a failure.
#[cfg(windows)]
pub fn spawn_starter(program: &Path, home: &Path) -> io::Result<Spawned> {
    make_own_folder(home)?;
    spawned(program, home, "--again", &environment(let_through_below()))
}

/// Starts `program` as `hive daemon` with `word` in `home`, which is there.
#[cfg(windows)]
fn spawned(
    program: &Path,
    home: &Path,
    word: &str,
    environment: &[(OsString, OsString)],
) -> io::Result<Spawned> {
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS,
    };

    let flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    let (process, watched, broke_away) = match create::detached(
        program,
        home,
        word,
        environment,
        flags | CREATE_BREAKAWAY_FROM_JOB,
    ) {
        Ok((process, watched)) => (process, watched, true),
        // A job that lets no process break away refuses the start as a whole: the daemon is
        // started in the job, and lives as long as it does.
        Err(error) if error.raw_os_error() == i32::try_from(ERROR_ACCESS_DENIED).ok() => {
            let (process, watched) = create::detached(program, home, word, environment, flags)?;
            (process, watched, false)
        }
        Err(error) => return Err(error),
    };
    Ok(Spawned {
        process,
        broke_away,
        watched,
    })
}

/// The process of a daemon on Windows, by its handle.
#[cfg(windows)]
#[derive(Debug)]
struct Watched(std::os::windows::io::OwnedHandle);

/// The start of a process on Windows with the list of the handles that it inherits, which the
/// standard library does not give.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that start a process with the list of the handles it inherits, and read its end, which the standard library does not give"
)]
mod create {
    use std::ffi::{OsStr, OsString, c_void};
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
        EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES,
        STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
    };

    use super::Watched;
    use crate::daemon::install::windows::argument;

    /// A text as Windows takes it: in UTF-16, ended by a zero.
    fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    /// The null device, open to read or to write, as a handle that a child may inherit.
    fn null(write: bool) -> io::Result<File> {
        let file = OpenOptions::new().read(!write).write(write).open("NUL")?;
        // SAFETY: the handle is of the file, which lives as long as the start; the call sets one
        // flag of it.
        if unsafe {
            SetHandleInformation(
                file.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(file)
    }

    /// The list of the attributes of a start, which holds one: the handles that the child inherits.
    struct Attributes {
        /// The memory of the list, in words so that it is aligned for the system.
        memory: Vec<usize>,
        /// The handles that it names, which live as long as it.
        handles: [HANDLE; 2],
    }

    impl Attributes {
        /// The list that names `handles` as all that the child inherits.
        fn of(handles: [HANDLE; 2]) -> io::Result<Box<Self>> {
            let mut size = 0;
            // SAFETY: a first call with no list asks the size of a list of one attribute; its
            // failure with that size is what the call gives.
            unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &raw mut size) };
            let words = size.div_ceil(size_of::<usize>());
            let mut attributes = Box::new(Self {
                memory: vec![0; words],
                handles,
            });
            let list = attributes.memory.as_mut_ptr().cast::<c_void>();
            // SAFETY: the memory holds `size` bytes, as the system asked.
            if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &raw mut size) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the list was made above; the handles live in the same box, whose address
            // does not change, for as long as the list.
            let updated = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    attributes.handles.as_ptr().cast::<c_void>(),
                    size_of::<[HANDLE; 2]>(),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            if updated == 0 {
                let error = io::Error::last_os_error();
                // SAFETY: the list was made above, and is not used after.
                unsafe { DeleteProcThreadAttributeList(list) };
                return Err(error);
            }
            Ok(attributes)
        }

        /// The list, as the system takes it.
        fn list(&mut self) -> *mut c_void {
            self.memory.as_mut_ptr().cast()
        }
    }

    impl Drop for Attributes {
        fn drop(&mut self) {
            // SAFETY: the list was made by `of`, and is not used after.
            unsafe { DeleteProcThreadAttributeList(self.list()) };
        }
    }

    /// Starts `program daemon <word> --home <home>` in `home` with `flags` and the variables
    /// `environment`, its standard streams the null device and nothing else of this process inherited. It gives the id of the
    /// process and its handle.
    pub(super) fn detached(
        program: &Path,
        home: &Path,
        word: &str,
        environment: &[(OsString, OsString)],
        flags: u32,
    ) -> io::Result<(u32, Watched)> {
        // Each variable ends with a zero, and the block with one more.
        let mut block: Vec<u16> = Vec::new();
        for (name, value) in environment {
            block.extend(name.encode_wide().chain([u16::from(b'=')]));
            block.extend(wide(value));
        }
        block.extend(if block.is_empty() { &[0, 0][..] } else { &[0] });
        let input = null(false)?;
        let output = null(true)?;
        let mut attributes = Attributes::of([input.as_raw_handle(), output.as_raw_handle()])?;
        let line = format!(
            "{} daemon {word} --home {}",
            argument(&program.to_string_lossy()),
            argument(&home.to_string_lossy())
        );
        let mut line = wide(OsStr::new(&line));
        let application = wide(program.as_os_str());
        let folder = wide(home.as_os_str());
        // SAFETY: a structure of plain values, for which all zeros is no start info and no handle.
        let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>())
            .unwrap_or_else(|_| unreachable!("the start info is a few dozen bytes"));
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = input.as_raw_handle();
        startup.StartupInfo.hStdOutput = output.as_raw_handle();
        startup.StartupInfo.hStdError = output.as_raw_handle();
        startup.lpAttributeList = attributes.list();
        // SAFETY: as for the start info.
        let mut started: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: every text is ended by a zero and lives through the call, and so does the block of
        // the environment, in the units that the flag names; the command line is writable as the call asks, the list names two handles that are open and inheritable,
        // and `started` takes the handles of the new process.
        let made = unsafe {
            CreateProcessW(
                application.as_ptr(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                flags | EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                block.as_ptr().cast(),
                folder.as_ptr(),
                (&raw const startup).cast(),
                &raw mut started,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call gave a handle of the thread, which nothing uses, and one of the process,
        // which the watch owns from now on.
        unsafe { CloseHandle(started.hThread) };
        let process = unsafe { OwnedHandle::from_raw_handle(started.hProcess) };
        Ok((started.dwProcessId, Watched(process)))
    }

    impl Watched {
        /// Whether the process ended, with its code.
        pub(super) fn ended(&mut self) -> io::Result<Option<Option<i32>>> {
            // SAFETY: the handle is the process's own, open as long as the watch.
            if unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) } != WAIT_OBJECT_0 {
                return Ok(None);
            }
            let mut code = 0_u32;
            // SAFETY: as above; the call writes the code.
            if unsafe { GetExitCodeProcess(self.0.as_raw_handle(), &raw mut code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(Some(i32::from_ne_bytes(code.to_ne_bytes()))))
        }
    }
}

/// The process of a daemon elsewhere than on Windows, as the standard library started it.
#[cfg(not(windows))]
#[derive(Debug)]
struct Watched(std::process::Child);

#[cfg(not(windows))]
impl Watched {
    /// Whether the process ended, with its code where it ended with one.
    fn ended(&mut self) -> io::Result<Option<Option<i32>>> {
        Ok(self.0.try_wait()?.map(|status| status.code()))
    }
}

/// The command of a daemon of `home` that runs detached: `program daemon <word> --home <home>`,
/// with no standard stream of its parent, in its home.
#[cfg(not(windows))]
fn detached(
    program: &Path,
    home: &Path,
    word: &str,
    environment: &[(OsString, OsString)],
) -> std::process::Command {
    use std::process::Stdio;

    let mut command = std::process::Command::new(program);
    command
        .args([
            "daemon".as_ref(),
            word.as_ref(),
            "--home".as_ref(),
            home.as_os_str(),
        ])
        .env_clear()
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Starts `program` as `hive daemon` with `word` in `home`, which is there.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "setsid between fork and exec, which the standard library does not give: the one way that a child begins a session of its own"
)]
fn spawned(
    program: &Path,
    home: &Path,
    word: &str,
    environment: &[(OsString, OsString)],
) -> io::Result<Spawned> {
    use std::os::unix::process::CommandExt as _;

    let mut command = detached(program, home, word, environment);
    // SAFETY: the closure runs in the child between fork and exec, and calls setsid alone, which
    // is safe to call there: it allocates nothing and takes no lock.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn()?;
    Ok(Spawned {
        process: child.id(),
        broke_away: true,
        watched: Watched(child),
    })
}

/// A system with neither sessions nor the flags of Windows starts the daemon as a plain child.
#[cfg(not(any(unix, windows)))]
fn spawned(
    program: &Path,
    home: &Path,
    word: &str,
    environment: &[(OsString, OsString)],
) -> io::Result<Spawned> {
    let child = detached(program, home, word, environment).spawn()?;
    Ok(Spawned {
        process: child.id(),
        broke_away: true,
        watched: Watched(child),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A daemon gets neither the variable of the harness of the command that started it, nor the one
    /// that let the start through, nor what an earlier daemon was told, and all else as it was.
    #[test]
    fn a_daemon_gets_no_variable_that_holds_for_the_command_alone() {
        let given = |names: &[(&str, &str)]| -> Vec<(OsString, OsString)> {
            names
                .iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect()
        };
        let command = given(&[
            ("PATH", "p"),
            ("CLAUDE_PID", "41"),
            (START_IN_SESSION, "1"),
            (STARTED_BELOW, "40"),
            ("HIVE_HOME", "h"),
        ]);
        let of = |below| environment_of(command.clone().into_iter(), below);
        assert_eq!(of(None), given(&[("HIVE_HOME", "h"), ("PATH", "p")]));
        let told = [(STARTED_BELOW, "41"), ("HIVE_HOME", "h"), ("PATH", "p")];
        assert_eq!(of(Some(41)), given(&told));
    }
}
