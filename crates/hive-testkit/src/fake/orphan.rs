//! The orphan of a session: a process that a session starts through a process between, which
//! ends at once, so that the orphan has left its parent and runs on after the session, as a
//! process that a tool call puts in the background does. A step [`Step::Orphan`] starts one.
//!
//! The session starts the program as `orphan start <file>`, the process between, with none of
//! its handles, and waits for it. That process starts the program as `orphan stay <file>`, the
//! orphan, reads the one line with which the orphan says that it stays, and ends without waiting
//! for it. The orphan writes its id in `<file>` before it says so, and then waits for nothing that
//! comes: it runs until it is killed. So the id is in the file once the step is said, and the test
//! that reads it ([`of`]) waits for nothing. The orphan reads nothing, and writes on nothing that
//! the session or its harness reads.
//!
//! With `new_session`, on Linux, the process between starts the orphan through `setsid`, so that
//! it leaves the session and the process group of its harness as well. On another system the step
//! fails, and the session ends with it.
//!
//! The file is `orphans/<session>.<count>` in the folder of the installed harness, by the count of
//! the step. It holds the id on its first line, and on its second the mark of the orphan: when it
//! started and its program, as the system gives them ([`mark`]). A test kills each orphan of its
//! harness ([`Orphans`]), whatever it asserts, and only a process that still bears the mark: an
//! orphan that ended before gives its id back to the system, which may give it to another process
//! at once, as Windows does.

use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(doc)]
use crate::fake::script::Step;

/// The word of the program before the role of an orphan: `orphan start <file>` and `orphan stay
/// <file>`.
pub const WORD: &str = "orphan";

/// The flag of `orphan start` that starts the orphan through `setsid`.
pub const NEW_SESSION: &str = "--setsid";

/// The line with which an orphan says that it stays.
const STAYS: &str = "stays";

/// The folder of the files of the orphans, in the folder of an installed harness.
const FOLDER: &str = "orphans";

/// The file of the orphan that the step at `count` of `session` starts.
pub fn file(installed: &Path, session: &str, count: u64) -> PathBuf {
    installed.join(FOLDER).join(format!("{session}.{count}"))
}

/// Starts the orphan of a step, through the process between, and gives where it could not. It
/// runs in the session.
pub fn start(file: &Path, new_session: bool) -> Result<(), String> {
    if new_session && !cfg!(target_os = "linux") {
        return Err(
            "an orphan in a session of its own is a step of Linux, which calls `setsid`".into(),
        );
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(|error| {
            format!("the folder {} could not be made: {error}", folder.display())
        })?;
    }
    let program = std::env::current_exe()
        .map_err(|error| format!("the program could not find itself: {error}"))?;
    let mut command = Command::new(program);
    command.args([WORD, "start"]).arg(file);
    if new_session {
        command.arg(NEW_SESSION);
    }
    // The process between, and the orphan after it, would hold the standard input, output and
    // error of the session open on Windows, where a child inherits every handle that may be
    // inherited, and a reader of that output would wait for the orphan: no handle of the session
    // may be inherited while it starts. Its own errors go nowhere, and its exit code says them.
    #[cfg(windows)]
    let (handles, before) = {
        use std::os::windows::io::AsRawHandle as _;
        let handles = [
            io::stdin().as_raw_handle(),
            io::stdout().as_raw_handle(),
            io::stderr().as_raw_handle(),
        ];
        let before = withhold(&handles);
        (handles, before)
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    restore(&handles, &before);
    let status =
        status.map_err(|error| format!("the process between could not be started: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("the process between ended with {status}"))
    }
}

/// Makes these handles of this process inheritable by no process that it starts, and gives
/// whether each was inheritable before, for [`restore`]. A handle whose flags cannot be read is
/// left as it is, and given as not inheritable.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read and set whether a handle is inherited, which the standard library does not give"
)]
fn withhold(handles: &[std::os::windows::io::RawHandle]) -> Vec<bool> {
    use windows_sys::Win32::Foundation::{
        GetHandleInformation, HANDLE_FLAG_INHERIT, SetHandleInformation,
    };

    handles
        .iter()
        .map(|&handle| {
            let mut flags = 0_u32;
            // SAFETY: the handle is open in this process while it runs (the standard handles of
            // the process, or a handle of a test that it holds), and the call only reads its
            // flags into `flags`, which lives through the call. A handle that is no handle, as
            // where a standard handle is not given, makes the call fail, which reads nothing.
            let read = unsafe { GetHandleInformation(handle, &raw mut flags) } != 0;
            let inherited = read && flags & HANDLE_FLAG_INHERIT != 0;
            if inherited {
                // SAFETY: as above; the call changes only whether a child inherits the handle.
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
            }
            inherited
        })
        .collect()
}

/// Makes each of these handles inheritable again where [`withhold`] found it so, and leaves the
/// others as they are.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that sets whether a handle is inherited, which the standard library does not give"
)]
fn restore(handles: &[std::os::windows::io::RawHandle], before: &[bool]) {
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};

    for (&handle, _) in handles
        .iter()
        .zip(before)
        .filter(|(_, inherited)| **inherited)
    {
        // SAFETY: the handle is open in this process while it runs, as for withhold, and the
        // call changes only whether a child inherits it.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    }
}

/// The process between: starts the orphan, reads that it stays, and gives where it could not. The
/// orphan is not waited for: it stays as this process ends.
#[allow(
    clippy::zombie_processes,
    reason = "the orphan is started to run on after this process, which never waits for it"
)]
pub fn between(file: &Path, new_session: bool) -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| format!("the program could not find itself: {error}"))?;
    let mut command = if new_session {
        let mut command = Command::new("setsid");
        command.arg(program);
        command
    } else {
        Command::new(program)
    };
    let mut orphan = command
        .args([WORD, "stay"])
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("the orphan could not be started: {error}"))?;
    let said = orphan
        .stdout
        .take()
        .ok_or_else(|| "the orphan has no standard output".to_owned())?;
    let mut line = String::new();
    BufReader::new(said)
        .read_line(&mut line)
        .map_err(|error| format!("the orphan could not be heard: {error}"))?;
    if line.trim_end() == STAYS {
        Ok(())
    } else {
        Err(format!("the orphan said {line:?} and not that it stays"))
    }
}

/// The orphan: writes its id and its mark in `file`, says that it stays, and runs until it is
/// killed. It gives only where it could not.
pub fn stay(file: &Path) -> String {
    let id = std::process::id();
    let Some(mark) = mark(id) else {
        return "the orphan could not read its own mark".into();
    };
    let written = file.with_extension("written");
    if let Err(error) =
        fs::write(&written, format!("{id}\n{mark}\n")).and_then(|()| fs::rename(&written, file))
    {
        return format!(
            "the orphan could not write its id in {}: {error}",
            file.display()
        );
    }
    let mut out = io::stdout().lock();
    if let Err(error) = writeln!(out, "{STAYS}").and_then(|()| out.flush()) {
        return format!("the orphan could not say that it stays: {error}");
    }
    drop(out);
    loop {
        std::thread::park();
    }
}

/// The ids of the orphans that the sessions of the installed harness in `installed` started, in
/// the order of their files.
pub fn of(installed: &Path) -> Result<Vec<u32>, String> {
    Ok(marked(installed)?.into_iter().map(|(id, _)| id).collect())
}

/// The ids of the orphans that the sessions of the installed harness in `installed` started, each
/// with its mark, in the order of their files.
fn marked(installed: &Path) -> Result<Vec<(u32, String)>, String> {
    let folder = installed.join(FOLDER);
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{} could not be read: {error}", folder.display())),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|error| format!("{} could not be read: {error}", folder.display()))?
            .path();
        if path
            .extension()
            .is_none_or(|extension| extension != "written")
        {
            files.push(path);
        }
    }
    files.sort();
    files
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path)
                .map_err(|error| format!("{} could not be read: {error}", path.display()))?;
            let mut lines = text.lines();
            let id = lines
                .next()
                .and_then(|id| id.trim().parse().ok())
                .ok_or_else(|| format!("{} holds no id of a process: {text:?}", path.display()))?;
            let mark = lines
                .next()
                .filter(|mark| !mark.is_empty())
                .ok_or_else(|| {
                    format!("{} holds no mark of a process: {text:?}", path.display())
                })?;
            Ok((id, mark.to_owned()))
        })
        .collect()
}

/// The mark of the process `id` while it runs: when it started and its program, as the system
/// gives them, which no other process that runs bears. `None` where the system knows no process
/// `id`, or does not say. On Windows the time of its start and the path of its program, from the
/// process itself, and `None` where it ended; elsewhere `lstart` and `comm` of `ps`, which may
/// still give them for a process that ended and waits to be reaped ([`runs`] tells).
pub fn mark(id: u32) -> Option<String> {
    #[cfg(windows)]
    {
        windows_mark(id)
    }
    #[cfg(not(windows))]
    {
        let output = Command::new("ps")
            .args(["-o", "lstart=,comm=", "-p", &id.to_string()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let mark = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (output.status.success() && !mark.is_empty()).then_some(mark)
    }
}

/// The mark of the process `id` on Windows, where it runs: the time of its start, in the units of
/// Windows, and the path of its program.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read the start, the end and the program of a process, which the standard library does not give"
)]
fn windows_mark(id: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    // SAFETY: the call opens a handle to read the process, or gives null where there is none.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        return None;
    }
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut started, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
    let mut code = 0_u32;
    let mut path = [0_u16; 1024];
    let mut length = u32::try_from(path.len()).unwrap_or(u32::MAX);
    // SAFETY: `process` is the open handle of the call above, and each pointer is to a local that
    // lives through the call, `path` with its length in `length`, as the calls ask.
    let read = unsafe {
        GetProcessTimes(
            process,
            &raw mut started,
            &raw mut ended,
            &raw mut kernel,
            &raw mut user,
        ) != 0
            && GetExitCodeProcess(process, &raw mut code) != 0
            && QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &raw mut length,
            ) != 0
    };
    // SAFETY: `process` is open, and closed here once.
    unsafe { CloseHandle(process) };
    let runs = u32::try_from(STILL_ACTIVE).is_ok_and(|active| code == active);
    let program = path.get(..usize::try_from(length).ok()?)?;
    (read && runs).then(|| {
        let start = (u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime);
        format!("{start} {}", String::from_utf16_lossy(program))
    })
}

/// Whether the process `id` runs: on Windows by `tasklist`, elsewhere by `kill -s 0`, which sends
/// nothing, and by `ps`, whose state `Z` is a process that ended and waits to be reaped.
pub fn runs(id: u32) -> Result<bool, String> {
    let output = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|error| format!("`{program}` could not be started: {error}"))
    };
    let id = id.to_string();
    if cfg!(windows) {
        let filter = format!("PID eq {id}");
        let listed = output("tasklist", &["/FI", &filter, "/NH", "/FO", "CSV"])?;
        let quoted = format!("\"{id}\"");
        return Ok(String::from_utf8_lossy(&listed.stdout)
            .lines()
            .any(|line| line.split(',').nth(1) == Some(quoted.as_str())));
    }
    if !output("kill", &["-s", "0", "--", &id])?.status.success() {
        return Ok(false);
    }
    let state = output("ps", &["-o", "stat=", "-p", &id])?;
    Ok(state.status.success()
        && !String::from_utf8_lossy(&state.stdout)
            .trim_start()
            .starts_with('Z'))
}

/// Kills the process `id`, and lets it go where it ended before.
pub fn kill(id: u32) {
    let id = id.to_string();
    let (program, args): (&str, Vec<&str>) = if cfg!(windows) {
        ("taskkill", vec!["/F", "/PID", &id])
    } else {
        ("kill", vec!["-s", "KILL", "--", &id])
    };
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The orphans of the sessions of an installed harness, each killed as this is dropped, so that
/// no test leaves one behind, whatever it asserts or wherever it fails. A test makes it before it
/// starts a session.
#[derive(Debug)]
pub struct Orphans {
    installed: PathBuf,
}

impl Orphans {
    /// The orphans of the sessions of the installed harness in this folder.
    pub fn of(installed: &Path) -> Self {
        Self {
            installed: installed.to_owned(),
        }
    }

    /// Their ids so far, as [`of`] gives them.
    pub fn ids(&self) -> Result<Vec<u32>, String> {
        of(&self.installed)
    }
}

impl Drop for Orphans {
    /// Kills each orphan that still runs as the process that wrote its file: a process that runs
    /// and bears its mark. An id that no process runs under now, or that another process bears,
    /// is let be.
    fn drop(&mut self) {
        for (id, written) in marked(&self.installed).unwrap_or_default() {
            if runs(id) == Ok(true) && mark(id).is_some_and(|now| now == written) {
                kill(id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
