//! The start of a session's harness with an environment that the keeper builds itself.
//!
//! The environment of a session may hold a value of the vault. A start through the standard library
//! copies each variable several times and lets the copies go as they are. So the keeper builds the
//! block of the environment in one piece of memory ([`Block`]), hands the system that piece, and
//! overwrites it once the harness was started or was not.
//!
//! - **Linux and macOS:** the standard library forks and sets the child up, and the last step before
//!   its own `exec` is this module's `execve` with the block. The child's copy goes with its memory.
//! - **Windows:** `CreateProcessW` takes the block. The system makes a copy of its own on the way,
//!   which can lie in the memory of this process, as one was found there after a start that failed.
//!   This module does not know where it lies, and does not overwrite it. The pipes have the room
//!   that the standard library gives them, and the working folder is given as
//!   the standard library gives it. The harness inherits its three standard
//!   streams and no other handle: the standard library hands a child every handle of this process
//!   that may be inherited, and a harness that held one of those would keep open what the keeper,
//!   or the process that started the keeper, has let go.
//!
//! The harness itself holds the value for as long as it runs, as it must.
//!
//! No program of a session runs before its keeper has written down which process that is: a keeper can be ended at any
//! moment, and what it started and nobody knows of could be ended by nobody. So the process of the harness is made
//! first and waits, its id is given to who writes it down ([`Known`]), and only then does it run the program. On Linux and
//! macOS it waits between the fork and the `execve` for a word of the keeper, and ends where the keeper is gone before
//! it gave one. On Windows its first thread is made suspended, and the job of a keeper that is gone ends it.
//!
//! The calls of the system that the standard library does not give are the module's one use of
//! unsafe code, each allowed by name with its reason.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::Path;

/// What the harness is started with. Its `Debug` names the variables set and shows none of their
/// values, which may be secrets.
pub struct Start<'a> {
    /// Its program, a program of the system and no script that needs a shell, by an absolute path.
    pub program: &'a Path,
    /// Its flags.
    pub args: &'a [String],
    /// Its working folder.
    pub dir: &'a Path,
    /// The variables that it does not get from this process.
    pub remove: &'a [String],
    /// The variables that it gets besides, or in the place of this process's own.
    pub set: &'a [(String, String)],
    /// Where its standard error goes.
    pub errors: File,
}

impl std::fmt::Debug for Start<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Start")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("dir", &self.dir)
            .field("remove", &self.remove)
            .field(
                "set",
                &self.set.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            )
            .field("errors", &self.errors)
            .finish()
    }
}

/// What writes down which process the harness is, by its id, before that process runs the program of the harness. Where it
/// gives an error the harness is not started.
pub type Known<'a> = &'a (dyn Fn(u32) -> io::Result<()> + Sync);

/// The process of the harness, with its standard input and output.
#[cfg(unix)]
pub type Harness = std::process::Child;

/// The standard input of the harness.
#[cfg(unix)]
pub type Input = std::process::ChildStdin;

#[cfg(windows)]
pub use windows::{Harness, Input};

/// One unit of a block: a byte, and on Windows one of UTF-16.
#[cfg(unix)]
type Unit = u8;
#[cfg(windows)]
type Unit = u16;

/// The environment of a process as the system takes it: each variable as its name, `=` and its
/// value, ended by a zero, and on Windows the whole ended by one more. It is made in one piece of
/// memory that never moves, and is overwritten before it is let go.
struct Block(Vec<Unit>);

impl Drop for Block {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

impl Block {
    /// The block of a process that gets the variables `own` but those of `remove`, and those of
    /// `set`, of which the last of a name counts. An error where a name is empty or holds `=`, or
    /// a name or a value holds a zero.
    fn of(
        own: impl Iterator<Item = (OsString, OsString)>,
        remove: &[String],
        set: &[(String, String)],
    ) -> io::Result<Self> {
        for (name, value) in set {
            if name.is_empty() || name.contains(['=', '\0']) || value.contains('\0') {
                // The value may be a secret, so the words name the variable alone.
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("the variable {name:?} of the session does not fit an environment"),
                ));
            }
        }
        let own: Vec<(OsString, OsString)> = own
            .filter(|(name, _)| {
                let named = |other: &String| same(name, other.as_ref());
                !remove.iter().any(named) && !set.iter().any(|(other, _)| named(other))
            })
            .collect();
        let last = set.iter().enumerate().filter(|(at, (name, _))| {
            !set.iter()
                .skip(at + 1)
                .any(|(later, _)| same(name.as_ref(), later.as_ref()))
        });
        let mut vars: Vec<(&OsStr, &OsStr)> = own
            .iter()
            .map(|(name, value)| (name.as_os_str(), value.as_os_str()))
            .chain(last.map(|(_, (name, value))| (name.as_ref(), value.as_ref())))
            .collect();
        // Windows asks for the names in the order of their letters, whatever their case.
        if cfg!(windows) {
            vars.sort_by_key(|(name, _)| name.to_string_lossy().to_uppercase());
        }
        let room = vars
            .iter()
            .map(|(name, value)| units(name).count() + units(value).count() + 2)
            .sum::<usize>();
        let mut block = Vec::with_capacity(room + 2);
        let place = block.as_ptr();
        for (name, value) in vars {
            block.extend(units(name));
            block.push(Unit::from(b'='));
            block.extend(units(value));
            block.push(0);
        }
        if cfg!(windows) {
            // An empty environment is two zeros.
            block.resize((block.len() + 1).max(2), 0);
        }
        // A piece that it moved from would be let go as it is.
        debug_assert_eq!(block.as_ptr(), place, "the block moved as it grew");
        Ok(Self(block))
    }
}

/// Whether two names are of one variable: on Windows whatever their case.
fn same(one: &OsStr, other: &OsStr) -> bool {
    if cfg!(windows) {
        one.to_string_lossy().to_uppercase() == other.to_string_lossy().to_uppercase()
    } else {
        one == other
    }
}

/// The units of a text.
#[cfg(unix)]
fn units(text: &OsStr) -> impl Iterator<Item = Unit> + '_ {
    use std::os::unix::ffi::OsStrExt as _;
    text.as_bytes().iter().copied()
}

/// The units of a text.
#[cfg(windows)]
fn units(text: &OsStr) -> impl Iterator<Item = Unit> + '_ {
    use std::os::windows::ffi::OsStrExt as _;
    text.encode_wide()
}

/// Starts the harness, its standard input and output piped to this process: on Windows with
/// `flags`, and on Linux and macOS as the leader of a process group of its own. It runs its program
/// once `known` wrote its id down (the module doc). The environment that was built for it is overwritten
/// once this returns.
pub fn start(
    start: Start<'_>,
    known: Known<'_>,
    #[cfg(windows)] flags: u32,
) -> io::Result<Harness> {
    let block = Block::of(std::env::vars_os(), start.remove, start.set)?;
    #[cfg(unix)]
    return unix::start(start, block, known);
    #[cfg(windows)]
    windows::start(start, &block, known, flags)
}

/// The start on Linux and macOS.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "execve between fork and exec with a block of the environment that this module holds, since the standard library copies the environment and overwrites no copy, and the wait of the new process before it"
)]
mod unix {
    use std::ffi::{CString, OsStr, c_char};
    use std::io::{self, Read as _, Write as _};
    use std::os::fd::{AsRawFd as _, RawFd};
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use std::ptr;

    use super::{Block, Harness, Known, Start};

    /// The wait of the new process before it runs its program, by the ends of two pipes.
    pub(super) struct Wait {
        /// Where it says its id.
        pub(super) says: RawFd,
        /// Where the word comes that it is written down.
        pub(super) word: RawFd,
        /// The end from which that word comes, of which the new process has a copy.
        pub(super) gives: RawFd,
    }

    impl Wait {
        /// Says the id of this process, and waits for the word. It is an error where the word cannot come any more.
        pub(super) fn over(&self) -> io::Result<()> {
            // SAFETY: the calls take numbers and places of this function with their lengths, and each of them is safe
            // between fork and exec.
            unsafe {
                // With its own copy open it would wait for ever for a keeper that is gone.
                libc::close(self.gives);
                let id = libc::getpid().to_ne_bytes();
                if libc::write(self.says, id.as_ptr().cast(), id.len()) == -1 {
                    return Err(io::Error::last_os_error());
                }
                let mut word = [0_u8; 1];
                match libc::read(self.word, word.as_mut_ptr().cast(), 1) {
                    1 => Ok(()),
                    0 => Err(io::Error::from_raw_os_error(libc::ECANCELED)),
                    _ => Err(io::Error::last_os_error()),
                }
            }
        }
    }

    /// What `execve` takes: the program, its arguments and its environment, each list of pointers
    /// ended by a null.
    struct Exec {
        program: CString,
        /// The arguments, to which `argv` points.
        _args: Vec<CString>,
        argv: Vec<*const c_char>,
        /// The environment, into which `envp` points.
        _block: Block,
        envp: Vec<*const c_char>,
    }

    // SAFETY: the pointers are into memory that the same value owns and nothing writes, so they
    // hold on whatever thread it is.
    unsafe impl Send for Exec {}
    // SAFETY: as above.
    unsafe impl Sync for Exec {}

    impl Exec {
        fn of(start: &Start<'_>, block: Block) -> io::Result<Self> {
            let text = |text: &OsStr| CString::new(text.as_bytes()).map_err(io::Error::other);
            let program = text(start.program.as_os_str())?;
            let args = [Ok(program.clone())]
                .into_iter()
                .chain(start.args.iter().map(|arg| text(arg.as_ref())))
                .collect::<io::Result<Vec<_>>>()?;
            let argv = args
                .iter()
                .map(|arg| arg.as_ptr())
                .chain([ptr::null()])
                .collect();
            let envp = block
                .0
                .split_inclusive(|byte| *byte == 0)
                .map(|variable| variable.as_ptr().cast())
                .chain([ptr::null()])
                .collect();
            Ok(Self {
                program,
                _args: args,
                argv,
                _block: block,
                envp,
            })
        }

        /// Takes the place of this process, or gives why it did not.
        fn now(&self) -> io::Error {
            // SAFETY: the texts are each ended by a zero and the lists by a null, and all of them
            // live as long as `self`.
            unsafe {
                libc::execve(
                    self.program.as_ptr(),
                    self.argv.as_ptr(),
                    self.envp.as_ptr(),
                )
            };
            io::Error::last_os_error()
        }
    }

    pub(super) fn start(start: Start<'_>, block: Block, known: Known<'_>) -> io::Result<Harness> {
        let exec = Exec::of(&start, block)?;
        let (mut said, says) = io::pipe()?;
        let (word, mut gives) = io::pipe()?;
        let wait = Wait {
            says: says.as_raw_fd(),
            word: word.as_raw_fd(),
            gives: gives.as_raw_fd(),
        };
        let mut command = Command::new(start.program);
        command
            .current_dir(start.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(start.errors))
            .process_group(0);
        // SAFETY: the closure runs in the child after the standard library set it up, and calls
        // what is safe between fork and exec alone: it takes no lock and no memory.
        unsafe {
            command.pre_exec(move || {
                wait.over()?;
                Err(exec.now())
            })
        };
        std::thread::scope(|beside| {
            // On a thread of its own, since the standard library gives the child back once it runs its program.
            let writes = std::thread::Builder::new().spawn_scoped(beside, move || {
                let mut id = [0; size_of::<u32>()];
                // The pipe ends without an id where no process came as far, of which the start tells.
                if said.read_exact(&mut id).is_err() {
                    return Ok(());
                }
                known(u32::from_ne_bytes(id))?;
                gives.write_all(&[1])
            })?;
            // The command owns the closure and with it the block, which goes with the command here.
            let started = command.spawn();
            drop(says);
            let written = writes.join().unwrap_or_else(|_| {
                Err(io::Error::other(
                    "what writes down which process the harness is did not finish",
                ))
            });
            // A harness that was not written down did not start for that.
            started.map_err(|error| written.err().unwrap_or(error))
        })
    }
}

/// The start on Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that start a process with a block of the environment that this module holds, and wait for its end: the standard library copies the environment and overwrites no copy"
)]
mod windows {
    use std::ffi::{OsStr, OsString};
    use std::io::{self, PipeReader, PipeWriter};
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
    use std::os::windows::io::{AsRawHandle, FromRawHandle as _, OwnedHandle};
    use std::os::windows::process::ExitStatusExt as _;
    use std::path::{Path, PathBuf};
    use std::process::ExitStatus;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
        InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES,
        STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
    };

    use super::{Block, Known, Start};
    use crate::daemon::install::windows::argument;

    /// The room of each pipe of the harness in bytes, which is what the standard library gives the
    /// pipes of a child, and what Linux gives a pipe. A line that fits waits in the pipe for a
    /// harness that does not read yet, and its writer goes on.
    pub(super) const ROOM: u32 = 64 * 1024;

    /// The standard input of the harness.
    pub type Input = PipeWriter;

    /// The process of the harness, with its standard input and output.
    #[derive(Debug)]
    pub struct Harness {
        id: u32,
        process: OwnedHandle,
        /// Its standard input, until it is taken.
        pub stdin: Option<Input>,
        /// Its standard output, until it is taken.
        pub stdout: Option<PipeReader>,
    }

    impl Harness {
        /// Its id, which Windows gives to no other process while this is held.
        pub fn id(&self) -> u32 {
            self.id
        }

        /// Waits for its end, and gives how it ended. It closes the input first where it still
        /// holds it, as the standard library does.
        pub fn wait(&mut self) -> io::Result<ExitStatus> {
            drop(self.stdin.take());
            let process = self.process.as_raw_handle();
            // SAFETY: the handle is the process's own, open as long as `self`.
            if unsafe { WaitForSingleObject(process, INFINITE) } != WAIT_OBJECT_0 {
                return Err(io::Error::last_os_error());
            }
            let mut code = 0_u32;
            // SAFETY: as above; the call writes the code.
            if unsafe { GetExitCodeProcess(process, &raw mut code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(ExitStatus::from_raw(code))
        }
    }

    /// A pipe with [`ROOM`], whose ends no child inherits until [`inherited`] says so.
    fn pipe() -> io::Result<(PipeReader, PipeWriter)> {
        let (mut reader, mut writer) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: the call writes the two handles, and takes no attributes.
        if unsafe { CreatePipe(&raw mut reader, &raw mut writer, ptr::null(), ROOM) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call gave both handles, which nothing else owns.
        let (reader, writer) = unsafe {
            (
                OwnedHandle::from_raw_handle(reader),
                OwnedHandle::from_raw_handle(writer),
            )
        };
        Ok((reader.into(), writer.into()))
    }

    /// The working folder as a process takes it. A process that starts in a folder whose path
    /// begins with `\\?\` does not work in it, so the path goes without that where it names the same
    /// folder then, and as it is where it does not, as the standard library decides it.
    pub(super) fn folder(dir: &Path) -> PathBuf {
        let units: Vec<u16> = dir.as_os_str().encode_wide().collect();
        let after = |prefix: &str| {
            let prefix: Vec<u16> = prefix.encode_utf16().collect();
            units.strip_prefix(prefix.as_slice()).map(<[u16]>::to_vec)
        };
        let plain = if let Some(share) = after(r"\\?\UNC\") {
            let mut whole: Vec<u16> = r"\\".encode_utf16().collect();
            whole.extend(share);
            whole
        } else if let Some(rest) = after(r"\\?\") {
            rest
        } else {
            return dir.to_owned();
        };
        let plain = PathBuf::from(OsString::from_wide(&plain));
        // The system writes a path in full without a look at the disk: one that it leaves as it is
        // names the same folder.
        let same =
            std::path::absolute(&plain).is_ok_and(|whole| whole.as_os_str() == plain.as_os_str());
        if same { plain } else { dir.to_owned() }
    }

    /// A text as Windows takes it: in UTF-16, ended by a zero. An error where it holds one.
    fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
        let mut wide: Vec<u16> = text.encode_wide().collect();
        if wide.contains(&0) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        wide.push(0);
        Ok(wide)
    }

    /// The list of the attributes of a start, which holds one: the handles that the child inherits.
    struct Attributes<'a> {
        /// The memory of the list, in words so that it is aligned for the system.
        memory: Vec<usize>,
        /// The handles that it names, which live as long as it.
        _handles: &'a [HANDLE; 3],
    }

    impl<'a> Attributes<'a> {
        /// The list that names `handles` as all that the child inherits.
        fn of(handles: &'a [HANDLE; 3]) -> io::Result<Self> {
            let mut size = 0;
            // SAFETY: a first call with no list asks the size of a list of one attribute; its
            // failure with that size is what the call gives.
            unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &raw mut size) };
            let mut memory = vec![0_usize; size.div_ceil(size_of::<usize>())];
            let list = memory.as_mut_ptr().cast();
            // SAFETY: the memory holds `size` bytes, as the system asked.
            if unsafe { InitializeProcThreadAttributeList(list, 1, 0, &raw mut size) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // From here on the drop lets the list go. Moving it moves no byte of its memory.
            let attributes = Self {
                memory,
                _handles: handles,
            };
            // SAFETY: the list was made above, and the handles are borrowed for as long as it.
            let updated = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    handles.as_ptr().cast(),
                    size_of_val(handles),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            if updated == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(attributes)
        }

        /// The list, as the system takes it.
        fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
            self.memory.as_mut_ptr().cast()
        }
    }

    impl Drop for Attributes<'_> {
        fn drop(&mut self) {
            // SAFETY: the list was made by `of`, and is not used after.
            unsafe { DeleteProcThreadAttributeList(self.list()) };
        }
    }

    /// Lets a child inherit the handle, where its start names it.
    pub(super) fn inherited(handle: &impl AsRawHandle) -> io::Result<()> {
        // SAFETY: the handle is open as long as what holds it; the call sets one flag of it.
        let set = unsafe {
            SetHandleInformation(
                handle.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn start(
        start: Start<'_>,
        block: &Block,
        known: Known<'_>,
        flags: u32,
    ) -> io::Result<Harness> {
        let (its_input, stdin) = pipe()?;
        let (stdout, its_output) = pipe()?;
        let errors = start.errors;
        inherited(&its_input)?;
        inherited(&its_output)?;
        inherited(&errors)?;
        let mut line = argument(&start.program.to_string_lossy());
        for arg in start.args {
            line.push(' ');
            line.push_str(&argument(arg));
        }
        let mut line = wide(OsStr::new(&line))?;
        let program = wide(start.program.as_os_str())?;
        let dir = wide(folder(start.dir).as_os_str())?;
        let handles = [
            its_input.as_raw_handle(),
            its_output.as_raw_handle(),
            errors.as_raw_handle(),
        ];
        let mut attributes = Attributes::of(&handles)?;
        // SAFETY: a structure of plain values, for which all zeros is no start info and no handle.
        let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>()).unwrap_or(u32::MAX);
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        [
            startup.StartupInfo.hStdInput,
            startup.StartupInfo.hStdOutput,
            startup.StartupInfo.hStdError,
        ] = handles;
        startup.lpAttributeList = attributes.list();
        // SAFETY: as for the start info.
        let mut started: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: every text and the block are ended as the call asks and live through it, the
        // command line is writable, the list names three handles that are open and inheritable, and
        // `started` takes the handles of the new process.
        let made = unsafe {
            CreateProcessW(
                program.as_ptr(),
                line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                flags
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_SUSPENDED,
                block.0.as_ptr().cast(),
                dir.as_ptr(),
                (&raw const startup).cast(),
                &raw mut started,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call gave a handle of the thread and one of the process, which nothing else owns.
        let (thread, process) = unsafe {
            (
                OwnedHandle::from_raw_handle(started.hThread),
                OwnedHandle::from_raw_handle(started.hProcess),
            )
        };
        let runs = known(started.dwProcessId).and_then(|()| {
            // SAFETY: the handle is the thread's own, and open.
            match unsafe { ResumeThread(thread.as_raw_handle()) } {
                u32::MAX => Err(io::Error::last_os_error()),
                _ => Ok(()),
            }
        });
        if let Err(error) = runs {
            // SAFETY: the handle is the process's own, and open. It ran nothing yet.
            unsafe { TerminateProcess(process.as_raw_handle(), 1) };
            return Err(error);
        }
        Ok(Harness {
            id: started.dwProcessId,
            process,
            stdin: Some(stdin),
            stdout: Some(stdout),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(own: &[(&str, &str)], remove: &[&str], set: &[(&str, &str)]) -> io::Result<String> {
        let own = own.iter().map(|(name, value)| (name.into(), value.into()));
        let remove: Vec<String> = remove.iter().map(|name| (*name).to_owned()).collect();
        let set: Vec<(String, String)> = set
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let block = Block::of(own, &remove, &set)?;
        #[cfg(unix)]
        let text = String::from_utf8(block.0.clone()).map_err(io::Error::other)?;
        #[cfg(windows)]
        let text = String::from_utf16(&block.0).map_err(io::Error::other)?;
        Ok(text.replace('\0', "|"))
    }

    /// A process that cannot say its id, or cannot hear the word that this is written down, does not run its program.
    #[cfg(unix)]
    #[test]
    fn a_wait_whose_pipes_fail_is_an_error() {
        use std::io::Write as _;
        use std::os::fd::AsRawFd as _;

        let (word, mut gives) = io::pipe().expect("a pipe");
        gives.write_all(&[1]).expect("the word");
        let word = word.as_raw_fd();
        let closed = -1;
        for (says, word) in [(closed, word), (gives.as_raw_fd(), closed)] {
            let wait = unix::Wait {
                says,
                word,
                gives: closed,
            };
            let error = wait.over().expect_err("its pipe is closed").raw_os_error();
            assert_eq!(error, Some(libc::EBADF), "{says} {word}");
        }
    }

    /// The block holds the variables of this process but those removed, and those set in the place
    /// of its own, each once.
    #[test]
    fn a_block_holds_the_variables_kept_and_those_set() {
        let end = if cfg!(windows) { "|" } else { "" };
        let own = [("APPLE", "1"), ("PEAR", "2"), ("PLUM", "")];
        let given = block(
            &own,
            &["PEAR"],
            &[("PLUM", "3"), ("QUINCE", "a=b"), ("PLUM", "4")],
        );
        let expected = if cfg!(windows) {
            "APPLE=1|PLUM=4|QUINCE=a=b||"
        } else {
            "APPLE=1|QUINCE=a=b|PLUM=4|"
        };
        assert_eq!(given.expect("a block"), expected);
        assert_eq!(
            block(&[], &[], &[("PEAR", "ü")]).expect("a block"),
            format!("PEAR=ü|{end}")
        );
    }

    /// A name of Windows is one whatever its case, and an empty environment is ended as one.
    #[cfg(windows)]
    #[test]
    fn a_name_is_one_whatever_its_case() {
        let own = [("Path", "1"), ("apple", "2")];
        assert_eq!(
            block(&own, &["APPLE"], &[("PATH", "3")]).expect("a block"),
            "PATH=3||"
        );
        assert_eq!(block(&[], &[], &[]).expect("a block"), "||");
    }

    /// A handle of this process that a child may inherit is not the harness's: what this process
    /// lets go is let go, though the harness runs.
    #[cfg(windows)]
    #[test]
    fn the_harness_inherits_its_own_streams_and_no_other_handle() {
        use std::io::Read as _;

        let (mut held, other) = io::pipe().expect("a pipe");
        windows::inherited(&other).expect("a handle that a child may inherit");
        let system = std::env::var_os("SystemRoot").expect("the folder of Windows");
        // A program that runs until its input ends.
        let program = Path::new(&system).join("System32").join("sort.exe");
        let mut harness = start(
            Start {
                program: &program,
                args: &[],
                dir: Path::new(&system),
                remove: &[],
                set: &[],
                errors: File::options()
                    .write(true)
                    .open("NUL")
                    .expect("the null device"),
            },
            &|_| Ok(()),
            windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
        )
        .expect("the program starts");
        drop(other);
        let (told, tells) = std::sync::mpsc::channel();
        std::thread::spawn(move || told.send(held.read(&mut [0; 1]).ok()));
        assert_eq!(
            tells.recv_timeout(std::time::Duration::from_secs(60)),
            Ok(Some(0)),
            "the harness holds a handle of this process that is none of its streams"
        );
        assert!(harness.wait().expect("its end").success());
    }

    /// What a start is, as a diagnostic shows it, names the variables set and none of their values.
    #[test]
    fn the_debug_of_a_start_shows_no_value_of_a_variable() {
        let set = [("ORCHARD_KEY".to_owned(), "damson".to_owned())];
        let shown = format!(
            "{:?}",
            Start {
                program: Path::new("pear"),
                args: &["--plum".to_owned()],
                dir: Path::new("orchard"),
                remove: &["QUINCE".to_owned()],
                set: &set,
                errors: File::open(std::env::current_exe().expect("the path of the tests"))
                    .expect("a file"),
            }
        );
        for named in ["pear", "--plum", "orchard", "QUINCE", "ORCHARD_KEY"] {
            assert!(shown.contains(named), "{named} is not in {shown}");
        }
        assert!(!shown.contains("damson"), "{shown}");
    }

    /// A folder whose path begins with `\\?\` is given without it where that names the same folder,
    /// and a program that starts in it works there.
    #[cfg(windows)]
    #[test]
    fn a_working_folder_is_given_as_the_standard_library_gives_it() {
        use std::io::Read as _;

        for (dir, given) in [
            (r"C:\orchard\pears", r"C:\orchard\pears"),
            (r"\\?\C:\orchard\pears", r"C:\orchard\pears"),
            (r"\\?\UNC\barn\orchard\pears", r"\\barn\orchard\pears"),
            // Each would name another folder without its beginning.
            (r"\\?\C:\orchard\pears.", r"\\?\C:\orchard\pears."),
            (r"\\?\C:\orchard\..\pears", r"\\?\C:\orchard\..\pears"),
        ] {
            assert_eq!(windows::folder(Path::new(dir)), Path::new(given), "{dir}");
        }
        let system = std::env::var_os("SystemRoot").expect("the folder of Windows");
        let folder = Path::new(&system).join("System32");
        let verbatim = std::fs::canonicalize(&folder).expect("the folder in full");
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"));
        let mut harness = start(
            Start {
                program: &folder.join("cmd.exe"),
                args: &["/d".to_owned(), "/c".to_owned(), "cd".to_owned()],
                dir: &verbatim,
                remove: &[],
                set: &[],
                errors: File::options()
                    .write(true)
                    .open("NUL")
                    .expect("the null device"),
            },
            &|_| Ok(()),
            windows_sys::Win32::System::Threading::CREATE_NO_WINDOW,
        )
        .expect("the program starts");
        let mut told = String::new();
        let mut output = harness.stdout.take().expect("its output");
        output.read_to_string(&mut told).expect("a text");
        assert!(harness.wait().expect("its end").success());
        assert!(
            told.trim().eq_ignore_ascii_case(&folder.to_string_lossy()),
            "the program works in {told:?} and not in the folder that it was given"
        );
    }

    /// What does not fit an environment is refused, with words that hold no value.
    #[test]
    fn a_variable_that_does_not_fit_is_refused_without_its_value() {
        for (name, value) in [
            ("", "damson"),
            ("A=B", "damson"),
            ("A\0", "damson"),
            ("A", "dam\0son"),
        ] {
            let error = block(&[], &[], &[(name, value)]).expect_err("no block");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert!(!error.to_string().contains("dam"), "{error}");
        }
    }
}
