//! Windows: the removal of the installed binary by undo that runs from it.
//!
//! Windows lets a running program be renamed and not removed, so undo that runs from the installed
//! binary cannot remove it. It ends this way instead:
//!
//! 1. It copies its own bytes to `%TEMP%\hive-remove-<process>.exe`.
//! 2. It opens the copy with `DELETE`, the sharing `FILE_SHARE_READ | FILE_SHARE_DELETE`,
//!    `FILE_FLAG_DELETE_ON_CLOSE`, and a handle that a child inherits.
//! 3. It starts the copy, detached and without a window, with the words
//!    `setup --remove-after <process> <program> [<folder>]...`, and lets its own handle go; the
//!    copy holds the one that it inherited.
//! 4. The copy waits for the process of undo to end, at most [`WAIT_MOST`], through a handle of
//!    that process (`WaitForSingleObject`), so no clock is read; then removes the program, every
//!    file `.old` and `.new` beside it, and the folders of the record that are empty.
//! 5. The copy starts the system's `net.exe` without words, with no window, no input and no
//!    output, which inherits the handle of the copy's file, prints its use to nothing and ends; and
//!    the copy ends. A file that a running program was started from is not removed while that
//!    program runs, so the last handle of the copy's file must outlive the copy: it is the one of
//!    `net.exe`, which the system closes as that program ends, and the system then removes the
//!    copy. Where `net.exe` does not start, the copy is left in the folder of temporary files,
//!    for the system's cleaning of that folder.
//!
//! The words `--remove-after` are no command of the help: a person never types them, and
//! `hive setup` refuses them unless the program that runs is a file in the folder of the system's
//! temporary files whose name starts with `hive-remove-` ([`may_remove_after`]).
//!
//! Where any step of the hand over fails, undo says so and names the program that is left, and
//! ends with 1. The copy says nothing: no one waits for it.

use std::fs;
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ,
};
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
};

use super::binary;
use super::joins::pause;

/// The word of the hidden step.
pub const WORD: &str = "--remove-after";

/// The start of the name of the copy.
pub const COPY: &str = "hive-remove-";

/// How long the copy waits for the process of undo to end.
pub const WAIT_MOST: Duration = Duration::from_secs(60);

/// How long setup waits, after `hive daemon stop` has ended, for the process of the daemon to end.
pub const STOPPED_MOST: Duration = Duration::from_secs(10);

/// The system's program that holds the handle of the copy's file after the copy has ended, in
/// the folder of the system (step 5).
pub const HOLDER: &str = "net.exe";

/// Steps 1 to 3: hands the removal of `program` and of the folders `made` that are empty to a
/// copy of this binary, which this process does not wait for, and gives the copy's path. `home`
/// is the home of the copy's command line.
pub fn hand_over(program: &Path, made: &[PathBuf], home: &Path) -> io::Result<PathBuf> {
    let this = std::env::current_exe()?;
    let copy = std::env::temp_dir().join(format!("{COPY}{}.exe", std::process::id()));
    match fs::remove_file(&copy) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::copy(&this, &copy)?;
    // The handle is inherited by the copy, so that the system removes the file as the copy ends.
    let held = fs::OpenOptions::new()
        .access_mode(DELETE | GENERIC_READ)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(&copy)
        .and_then(|held| calls::inherited(&held).map(|()| held));
    let held = match held {
        Ok(held) => held,
        Err(error) => {
            let _ = fs::remove_file(&copy);
            return Err(error);
        }
    };
    let mut command = Command::new(&copy);
    command
        .args(["setup", WORD])
        .arg(std::process::id().to_string())
        .arg(program)
        .args(made)
        .env(crate::daemon::home::HOME_VAR, home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    // A job that lets no process leave it would end the copy with this process, so the copy
    // leaves the job where the job allows it, and stays in it where it does not.
    let spawned = command
        .creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
        .or_else(|_| command.creation_flags(flags).spawn());
    drop(held);
    match spawned {
        Ok(_) => Ok(copy),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!(
                "the copy {} that removes {} did not start: {error}",
                copy.display(),
                program.display()
            ),
        )),
    }
}

/// Whether `this`, the program that runs, may take the words `--remove-after`: a file in the
/// folder `temporary` whose name starts with [`COPY`].
pub fn may_remove_after(this: &Path, temporary: &Path) -> bool {
    let named = this
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(COPY));
    let folder = this
        .parent()
        .and_then(|folder| fs::canonicalize(folder).ok());
    named && folder.is_some() && folder == fs::canonicalize(temporary).ok()
}

/// Steps 4 and 5, in the copy: waits for `process` to end, then removes `program`, its leftovers
/// and the folders `made` that are empty, and starts the program that removes the copy.
pub fn remove_after(process: u32, program: &Path, made: &[PathBuf]) -> io::Result<()> {
    // A process of undo that outlives the wait still holds the program, and the removal below
    // then fails and says so.
    let _ = calls::ended(process, WAIT_MOST);
    let removed = binary::remove(program, &pause);
    if removed.is_ok() {
        binary::remove_folders(made);
    }
    hand_on();
    removed
}

/// The process of the daemon of `home`, which the file that the daemon keeps in its home names,
/// where it runs and runs `program`. Windows holds the file of a program until its process has
/// ended, a moment after the daemon has let go of the lock of its home, which is all that
/// `hive daemon stop` waits for. So setup takes this before the stop, which keeps the number of the
/// process from being given to another, and waits for it after, before it moves the binary aside.
/// A process that runs another program, as one that took the number of a daemon that ended long
/// ago, is none.
pub fn daemon_of(home: &Path, program: &Path) -> Option<Running> {
    let kept = crate::daemon::kept::read_kept(home).ok().flatten()?;
    calls::running(kept.process, program).map(|handle| Running {
        handle,
        process: kept.process,
    })
}

/// The file that the process `process` runs, by the path that it has now and that opens it:
/// `crate::daemon::sources` gives the one that the system keeps by its device, which opens nothing.
pub fn file_of(process: u32) -> Option<PathBuf> {
    calls::file_of(process)
}

/// A process that runs, held open so that its number stays its own.
#[derive(Debug)]
pub struct Running {
    /// The handle of the process.
    handle: std::os::windows::io::OwnedHandle,
    /// Its number.
    process: u32,
}

impl Running {
    /// The number of the process.
    pub fn process(&self) -> u32 {
        self.process
    }

    /// Waits for the process to end, at most `most`: `true` where it ended, and `false` where it
    /// still runs once `most` has passed, or the wait failed.
    #[must_use]
    pub fn ended(self, most: Duration) -> bool {
        calls::wait(&self.handle, most)
    }
}

/// Step 5: starts [`HOLDER`] from the folder of the system, which inherits the handle of the
/// copy's file.
fn hand_on() {
    let Some(root) = std::env::var_os("SystemRoot") else {
        return;
    };
    let holder = PathBuf::from(root).join("System32").join(HOLDER);
    let _ = Command::new(holder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// The calls of the system for the hand over.
#[allow(
    unsafe_code,
    reason = "the calls of Windows that let a child inherit a handle of a file, open a process and wait for it to end, which the standard library does not give"
)]
mod calls {
    use std::ffi::OsString;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        INFINITE, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
    };

    use super::super::binary;

    /// The most UTF-16 units of the path of a program.
    const PATH_MOST: usize = 32 * 1024;

    /// Lets every child that this process starts from now on inherit the handle of `file`.
    pub(super) fn inherited(file: &File) -> io::Result<()> {
        // SAFETY: the handle is open for as long as `file` lives, and the call changes a flag of it.
        let set = unsafe {
            SetHandleInformation(
                file.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        if set == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Waits for the process `process` to end, at most `most`, and says whether it ended. A
    /// process that does not open has ended already.
    pub(super) fn ended(process: u32, most: Duration) -> bool {
        // SAFETY: the call takes a number and gives a handle or none.
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, process) };
        if raw.is_null() {
            return true;
        }
        // SAFETY: the call gave a handle of a process, which this value owns and closes.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        wait(&handle, most)
    }

    /// The path of the file that the process `process` runs, where it runs and the system says it.
    pub(super) fn file_of(process: u32) -> Option<PathBuf> {
        image(&opened(process, PROCESS_QUERY_LIMITED_INFORMATION)?)
    }

    /// A handle of the process `process`, with the right to wait for it, where it runs and runs
    /// the file `program`.
    pub(super) fn running(process: u32, program: &Path) -> Option<OwnedHandle> {
        let rights = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        let handle = opened(process, rights)?;
        binary::same_file(&image(&handle)?, program).then_some(handle)
    }

    /// A handle of the process `process` with `rights`, where it runs.
    fn opened(process: u32, rights: u32) -> Option<OwnedHandle> {
        // SAFETY: the call takes a number and gives a handle or none.
        let raw = unsafe { OpenProcess(rights, 0, process) };
        if raw.is_null() {
            return None;
        }
        // SAFETY: the call gave a handle of a process, which this value owns and closes.
        Some(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    /// The path of the file that the process of `handle` runs, which has the right to query it.
    fn image(handle: &OwnedHandle) -> Option<PathBuf> {
        let mut name = vec![0_u16; PATH_MOST];
        let mut size = u32::try_from(name.len()).unwrap_or(u32::MAX);
        // SAFETY: the handle is open with the right to query it, and the call writes at most
        // `size` units into `name`, then the count that it wrote into `size`.
        let named = unsafe {
            QueryFullProcessImageNameW(
                handle.as_raw_handle(),
                PROCESS_NAME_WIN32,
                name.as_mut_ptr(),
                &raw mut size,
            )
        };
        if named == 0 {
            return None;
        }
        name.truncate(usize::try_from(size).unwrap_or(0));
        Some(PathBuf::from(OsString::from_wide(&name)))
    }

    /// Waits for the process of `handle` to end, at most `most`, and says whether it ended. A
    /// bound too long for the call is cut to the longest that is not `INFINITE`, so the wait
    /// always ends.
    pub(super) fn wait(handle: &OwnedHandle, most: Duration) -> bool {
        let most = u32::try_from(most.as_millis())
            .unwrap_or(u32::MAX)
            .min(INFINITE - 1);
        // SAFETY: the handle is open with the right to wait for it.
        let waited = unsafe { WaitForSingleObject(handle.as_raw_handle(), most) };
        waited == WAIT_OBJECT_0
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    #[test]
    fn the_hidden_step_runs_only_from_a_copy_in_the_temporary_folder() {
        let temporary = Home::new("setup-remove-after").expect("a folder of the test");
        let copy = temporary.folder().join(format!("{COPY}7.exe"));
        fs::write(&copy, b"a copy").expect("a copy is written");
        assert!(may_remove_after(&copy, temporary.folder()));
        let other = temporary.folder().join("hive.exe");
        assert!(
            !may_remove_after(&other, temporary.folder()),
            "another name"
        );
        let elsewhere = temporary.folder().join("elsewhere");
        fs::create_dir(&elsewhere).expect("a folder is made");
        let named_elsewhere = elsewhere.join(format!("{COPY}7.exe"));
        fs::write(&named_elsewhere, b"a copy").expect("a copy is written");
        assert!(
            !may_remove_after(&named_elsewhere, temporary.folder()),
            "a copy of the name outside the temporary folder"
        );
        let this = std::env::current_exe().expect("the test names its program");
        assert!(
            !may_remove_after(&this, temporary.folder()),
            "a program outside the folder"
        );
    }

    #[test]
    fn the_daemon_is_the_process_that_the_home_names_where_it_runs_the_program() {
        let home = Home::new("setup-remove-daemon").expect("a folder of the test");
        let shell =
            PathBuf::from(std::env::var_os("SystemRoot").expect("Windows names its folder"))
                .join("System32")
                .join("cmd.exe");
        let this = std::env::current_exe().expect("the test names its program");
        assert!(
            daemon_of(home.folder(), &shell).is_none(),
            "a home that names no process"
        );
        // The shell reads its input until it ends.
        let mut child = Command::new(&shell)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the shell starts");
        let kept = crate::daemon::kept::Kept {
            port: 1,
            process: child.id(),
            started_at: hive_core::time::Timestamp::from_unix_millis(1_893_456_000_000)
                .expect("a time"),
        };
        crate::daemon::kept::write_kept(home.folder(), &kept).expect("the file is written");
        assert!(
            daemon_of(home.folder(), &this).is_none(),
            "a process that runs another program"
        );
        let running = daemon_of(home.folder(), &shell).expect("the process of the program");
        // A process that runs is not ended by a wait of no time, which reads no clock and waits
        // for nothing.
        let held = daemon_of(home.folder(), &shell).expect("the process of the program");
        assert_eq!(
            held.process(),
            child.id(),
            "it is the process that the file names"
        );
        assert!(
            !held.ended(Duration::ZERO),
            "a process that still runs is said, not passed over"
        );
        drop(child.stdin.take());
        assert!(running.ended(WAIT_MOST), "the wait says that it ended");
        assert!(
            child.try_wait().expect("the shell is asked").is_some(),
            "the wait ends when the process has ended"
        );
        drop(child);
        assert!(
            daemon_of(home.folder(), &shell).is_none(),
            "a process that has ended"
        );
    }
}
