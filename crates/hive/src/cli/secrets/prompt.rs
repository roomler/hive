//! The prompt of `hive secrets add` and `hive secrets rotated`, which does not echo what the
//! person types.
//!
//! The prompt talks to the terminal of the process itself, not to its standard streams: `/dev/tty`
//! on Linux and macOS, `CONIN$` and `CONOUT$` on Windows. It turns the echo of the terminal off,
//! writes its words, reads one line, and turns the echo on again as it found it, also where the
//! read fails. On Linux and macOS the line end is still shown, so that what comes after starts on
//! a line of its own, and what was typed before the prompt is dropped, since the terminal showed
//! it. On Windows the prompt writes the line end itself.
//!
//! The line is read into a buffer of the largest size it may have, which never grows, and becomes
//! the [`Secret`], which wipes all of it at its drop, as the value from the standard input does
//! (`value.rs`). On Windows the characters of the console are read into a buffer of their own,
//! which is wiped before the prompt returns. A line that a terminal of Linux or macOS takes at
//! once is at most a few thousand bytes; a longer value is given on the standard input.
//!
//! # Where it prompts
//!
//! The prompt reads only where the standard input is a terminal whose echo it can turn off
//! ([`input`]): on Linux and macOS a terminal, and on Windows a console. On Windows the standard
//! library takes the pipe of a pseudo-terminal of msys or cygwin for a terminal as well, as the
//! mintty of Git Bash gives one where it runs without ConPTY; that pipe is no console, so the
//! prompt would read the hidden console of the process, where nobody types, while what the person
//! types goes to the pseudo-terminal, which shows it. There the command reads no value and says to
//! run it in a console window or through winpty, or to give the value on the standard input.
//!
//! # A prompt that is ended
//!
//! A signal that ends the process while the prompt reads, as Ctrl-C does, would leave the echo off
//! for the shell that comes after. So while the prompt reads, a handler of its own stands in for
//! the end that the system gives: on Linux and macOS for `SIGINT`, `SIGQUIT` and `SIGTERM`, where
//! the process left them to the system, it turns the echo on again and ends the process by the
//! same signal; on Windows a handler of the console's events turns the echo on again and leaves
//! the end to the system's handler. A pseudo-console of Windows (ConPTY) gives the input its mode
//! back itself when the process that set it ends, but a console window keeps the mode that the
//! process left, so there the handler is what turns the echo on again.

use hive_vault::backends::{MOST, Secret};

use super::value::NoValue;

/// What the standard input of the process is, for the value of a change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    /// A terminal whose echo the prompt turns off: on Windows a console.
    Terminal,
    /// A terminal whose echo the prompt cannot turn off: on Windows the pipe of a pseudo-terminal
    /// of msys or cygwin, which is no console (the module doc, Where it prompts).
    NoConsole,
    /// No terminal: the value is read from the standard input.
    Stream,
}

/// What the standard input of this process is.
pub fn input() -> Input {
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        Input::Stream
    } else if terminal::quiets_input() {
        Input::Terminal
    } else {
        Input::NoConsole
    }
}

/// The bytes read at most: the largest value, a line end of two bytes, and one byte more, which
/// tells a value that is too long.
const ROOM: usize = MOST + 3;

/// The value typed at the terminal of the process after `words`, which the terminal does not echo:
/// one line, less its line end.
pub fn typed(words: &str) -> Result<Secret, NoValue> {
    let mut buffer = vec![0_u8; ROOM];
    let read = terminal::line(words, &mut buffer);
    let filled = *read.as_ref().unwrap_or(&0);
    let mut end = filled;
    if buffer[..end].ends_with(b"\n") {
        end -= 1;
    }
    if buffer[..end].ends_with(b"\r") {
        end -= 1;
    }
    // The bytes past `end` stay in the capacity of the buffer, which the secret wipes whole.
    buffer.truncate(end);
    let value = Secret::new(buffer);
    read.map_err(|error| NoValue::Unprompted(error.kind()))?;
    if value.is_empty() {
        return Err(NoValue::Blank);
    }
    if value.len() > MOST {
        return Err(NoValue::TooLong);
    }
    Ok(value)
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the calls of the terminal that turn its echo off and on again, which the standard library does not give"
)]
mod terminal {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read as _, Write as _};
    use std::mem::MaybeUninit;
    use std::os::fd::AsRawFd as _;
    use std::ptr;
    use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};

    /// The signals that end the process while the prompt reads, where the process left them to
    /// the system: Ctrl-C, Ctrl-\ and an end that another process asks for.
    const ENDS: [libc::c_int; 3] = [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM];

    /// The settings that the terminal had before the prompt, while the prompt reads, for
    /// [`ended`]; null where no prompt reads.
    static BEFORE: AtomicPtr<libc::termios> = AtomicPtr::new(ptr::null_mut());

    /// The descriptor of the terminal while the prompt reads, for [`ended`].
    static TERMINAL: AtomicI32 = AtomicI32::new(-1);

    /// The handler of a signal of [`ENDS`] while the prompt reads: it gives the terminal its
    /// settings back, and ends the process by the same signal, as the system would have.
    extern "C" fn ended(signal: libc::c_int) {
        let before = BEFORE.load(Ordering::Acquire);
        let terminal = TERMINAL.load(Ordering::Acquire);
        // SAFETY: each call is one that a handler of a signal may make. `before` points at the
        // settings that the prompt keeps until it clears it, and the descriptor is open until
        // then; the action of the system is set back before the signal is raised again, which
        // ends the process once this handler returns, as the signal is held until then.
        unsafe {
            if !before.is_null() && terminal >= 0 {
                libc::tcsetattr(terminal, libc::TCSANOW, before);
            }
            let mut system = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
            system.sa_sigaction = libc::SIG_DFL;
            libc::sigaction(signal, &system, ptr::null_mut());
            libc::raise(signal);
        }
    }

    /// Whether the prompt can turn off the echo of a standard input that is a terminal: on Linux
    /// and macOS it always can.
    pub(super) fn quiets_input() -> bool {
        true
    }

    /// The terminal of the process with its echo off, which it turns on again as it was at its
    /// drop, and the signals of [`ENDS`] that its handler stands for meanwhile.
    struct Quiet {
        file: File,
        before: Box<libc::termios>,
        handled: Vec<libc::c_int>,
    }

    impl Quiet {
        /// Turns the echo of the terminal of the process off.
        fn open() -> io::Result<Self> {
            let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
            let mut before = MaybeUninit::<libc::termios>::uninit();
            // SAFETY: the descriptor is open, and the call writes the settings into `before`.
            if unsafe { libc::tcgetattr(file.as_raw_fd(), before.as_mut_ptr()) } != 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the call above succeeded, so it wrote every field.
            let before = Box::new(unsafe { before.assume_init() });
            let mut quiet = *before;
            quiet.c_lflag &= !libc::ECHO;
            quiet.c_lflag |= libc::ECHONL | libc::ICANON;
            let mut opened = Self {
                file,
                before,
                handled: Vec::new(),
            };
            opened.handle_ends();
            // TCSAFLUSH drops what was typed before the prompt, which the terminal showed.
            // SAFETY: the descriptor is open, and `quiet` is a whole set of settings.
            if unsafe { libc::tcsetattr(opened.file.as_raw_fd(), libc::TCSAFLUSH, &quiet) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(opened)
        }

        /// Makes [`ended`] the handler of each signal of [`ENDS`] that the process left to the
        /// system, before the echo goes off. A signal that the process ignores or handles itself
        /// is left to it.
        fn handle_ends(&mut self) {
            TERMINAL.store(self.file.as_raw_fd(), Ordering::Release);
            BEFORE.store(ptr::from_mut(self.before.as_mut()), Ordering::Release);
            for signal in ENDS {
                // SAFETY: the structures are whole, zeroed where they are not written; the calls
                // read and set the action of a signal and touch nothing else.
                unsafe {
                    let mut had = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                    if libc::sigaction(signal, ptr::null(), &mut had) != 0
                        || had.sa_sigaction != libc::SIG_DFL
                    {
                        continue;
                    }
                    let mut handler = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                    handler.sa_sigaction = ended as extern "C" fn(libc::c_int) as usize;
                    libc::sigemptyset(&mut handler.sa_mask);
                    if libc::sigaction(signal, &handler, ptr::null_mut()) == 0 {
                        self.handled.push(signal);
                    }
                }
            }
        }
    }

    impl Drop for Quiet {
        fn drop(&mut self) {
            // The settings go back first, and the handlers after: a signal between the two finds
            // the settings given back already.
            // SAFETY: the descriptor is open, and `before` is the set that the terminal had.
            unsafe {
                libc::tcsetattr(self.file.as_raw_fd(), libc::TCSANOW, self.before.as_ref());
            }
            for signal in self.handled.drain(..) {
                // SAFETY: the structure is whole, and the call sets the action of the system
                // back, which the signal had before the prompt.
                unsafe {
                    let mut system = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                    system.sa_sigaction = libc::SIG_DFL;
                    libc::sigaction(signal, &system, ptr::null_mut());
                }
            }
            BEFORE.store(ptr::null_mut(), Ordering::Release);
            TERMINAL.store(-1, Ordering::Release);
        }
    }

    /// Writes `words`, and reads one line into `buffer` with the echo off: how many bytes it
    /// filled, up to and with the line end.
    pub(super) fn line(words: &str, buffer: &mut [u8]) -> io::Result<usize> {
        let quiet = Quiet::open()?;
        // The words come once the echo is off, so that nothing typed after them is shown.
        (&quiet.file).write_all(words.as_bytes())?;
        (&quiet.file).flush()?;
        let mut filled = 0;
        while filled < buffer.len() {
            match (&quiet.file).read(&mut buffer[filled..]) {
                Ok(0) => break,
                Ok(count) => {
                    filled += count;
                    if buffer[..filled].ends_with(b"\n") {
                        break;
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        drop(quiet);
        Ok(filled)
    }

    /// Turns the echo off as the prompt does, writes `words`, and waits until a signal ends the
    /// process, for the tests.
    #[cfg(test)]
    pub(super) fn quiet_until_ended(words: &str) -> io::Result<()> {
        let quiet = Quiet::open()?;
        (&quiet.file).write_all(words.as_bytes())?;
        (&quiet.file).flush()?;
        loop {
            std::thread::park();
        }
    }

    /// Whether the terminal of the process echoes what is typed, for the tests.
    #[cfg(test)]
    pub(super) fn echoes() -> io::Result<bool> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        echoes_at(file.as_raw_fd())
    }

    /// Whether the terminal of the open descriptor `descriptor` echoes what is typed, for the
    /// tests: the master of a pseudo-terminal reads the settings of its terminal.
    #[cfg(test)]
    pub(super) fn echoes_at(descriptor: std::os::fd::RawFd) -> io::Result<bool> {
        let mut now = MaybeUninit::<libc::termios>::uninit();
        // SAFETY: the caller holds the descriptor open, and the call writes the settings into
        // `now`.
        if unsafe { libc::tcgetattr(descriptor, now.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above succeeded, so it wrote every field.
        let now = unsafe { now.assume_init() };
        Ok(now.c_lflag & libc::ECHO != 0)
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of the console that turn its echo off and on again, which the standard library does not give"
)]
mod terminal {
    use std::io;
    use std::os::windows::io::AsRawHandle as _;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

    use windows_sys::Win32::Foundation::{
        CloseHandle, FALSE, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, TRUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, GetConsoleMode,
        ReadConsoleW, SetConsoleCtrlHandler, SetConsoleMode, WriteConsoleW,
    };
    use windows_sys::core::BOOL;
    use zeroize::Zeroize as _;

    /// Whether the prompt reads now, for [`ended`].
    static READING: AtomicBool = AtomicBool::new(false);

    /// The input of the console while the prompt reads, for [`ended`].
    static INPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

    /// The mode that the input of the console had before the prompt, for [`ended`].
    static MODE: AtomicU32 = AtomicU32::new(0);

    /// The handler of the events of the console while the prompt reads, as Ctrl-C and the close
    /// of the window: it gives the input its mode back, and leaves the event to the next handler,
    /// the system's, which ends the process as it would have.
    unsafe extern "system" fn ended(_event: u32) -> BOOL {
        if READING.load(Ordering::Acquire) {
            // SAFETY: the handle is the input of the console, which the prompt holds open while
            // it reads, and the mode is the one that the input had.
            unsafe {
                SetConsoleMode(INPUT.load(Ordering::Acquire), MODE.load(Ordering::Acquire));
            }
        }
        FALSE
    }

    /// Whether the standard input is a console, whose echo the prompt can turn off: the pipe of
    /// a pseudo-terminal of msys or cygwin is none.
    pub(super) fn quiets_input() -> bool {
        let mut mode: CONSOLE_MODE = 0;
        // SAFETY: the handle is the standard input of the process, and the call writes its mode
        // into `mode` where it is a console and fails elsewhere.
        unsafe { GetConsoleMode(std::io::stdin().as_raw_handle(), &mut mode) != 0 }
    }

    /// A handle of the console, closed at its drop.
    struct Console(HANDLE);

    impl Console {
        /// Opens `name`, `CONIN$` or `CONOUT$`.
        fn open(name: &str) -> io::Result<Self> {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: the name ends with a NUL, and the other arguments are plain values.
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(handle))
        }

        /// Writes `text`.
        fn write(&self, text: &str) -> io::Result<()> {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut written = 0_u32;
            let count = u32::try_from(wide.len()).map_err(io::Error::other)?;
            // SAFETY: the buffer holds `count` characters, and `written` takes how many went.
            let wrote = unsafe {
                WriteConsoleW(self.0, wide.as_ptr(), count, &mut written, std::ptr::null())
            };
            if wrote == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Console {
        fn drop(&mut self) {
            // SAFETY: the handle is open, and nothing uses it after this.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// The input of the console with its echo off, which it turns on again as it was at its drop.
    struct Quiet {
        input: Console,
        before: CONSOLE_MODE,
        handled: bool,
    }

    impl Quiet {
        fn open() -> io::Result<Self> {
            let input = Console::open("CONIN$")?;
            let mut before: CONSOLE_MODE = 0;
            // SAFETY: the handle is open, and `before` takes the mode.
            if unsafe { GetConsoleMode(input.0, &mut before) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let quiet = (before & !ENABLE_ECHO_INPUT) | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT;
            INPUT.store(input.0, Ordering::Release);
            MODE.store(before, Ordering::Release);
            READING.store(true, Ordering::Release);
            // SAFETY: the handler is a function of the right kind that lives as long as the
            // process.
            let handled = unsafe { SetConsoleCtrlHandler(Some(ended), TRUE) } != 0;
            let opened = Self {
                input,
                before,
                handled,
            };
            // SAFETY: the handle is open, and the mode is a set of flags of the console's input.
            if unsafe { SetConsoleMode(opened.input.0, quiet) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(opened)
        }
    }

    impl Drop for Quiet {
        fn drop(&mut self) {
            // The mode goes back first, and the handler after: an event between the two finds
            // the mode given back already.
            // SAFETY: the handle is open, and `before` is the mode that the console had.
            unsafe {
                SetConsoleMode(self.input.0, self.before);
            }
            if self.handled {
                // SAFETY: the handler is the one that `open` added.
                unsafe {
                    SetConsoleCtrlHandler(Some(ended), FALSE);
                }
            }
            READING.store(false, Ordering::Release);
            INPUT.store(std::ptr::null_mut(), Ordering::Release);
        }
    }

    /// Writes `words`, and reads one line into `buffer` with the echo off, as UTF-8: how many
    /// bytes it filled, up to and with the line end.
    pub(super) fn line(words: &str, buffer: &mut [u8]) -> io::Result<usize> {
        let output = Console::open("CONOUT$")?;
        let quiet = Quiet::open()?;
        // The words come once the echo is off, so that nothing typed after them is shown.
        output.write(words)?;
        let mut wide = vec![0_u16; buffer.len()];
        let mut taken = 0_usize;
        let read = loop {
            if taken == wide.len() || wide[..taken].ends_with(&[u16::from(b'\n')]) {
                break Ok(());
            }
            let rest = &mut wide[taken..];
            let count = u32::try_from(rest.len()).unwrap_or(u32::MAX);
            let mut got = 0_u32;
            // SAFETY: the buffer holds `count` characters, and `got` takes how many came.
            let done = unsafe {
                ReadConsoleW(
                    quiet.input.0,
                    rest.as_mut_ptr().cast(),
                    count,
                    &mut got,
                    std::ptr::null(),
                )
            };
            if done == 0 {
                break Err(io::Error::last_os_error());
            }
            if got == 0 {
                break Ok(());
            }
            taken += got as usize;
        };
        drop(quiet);
        let _ = output.write("\r\n");
        let filled = read.and_then(|()| utf8(&wide[..taken], buffer));
        wide.zeroize();
        filled
    }

    /// Lets Ctrl-C pass this process by, as the host of a console of its own in the tests does.
    #[cfg(test)]
    pub(super) fn let_ctrl_c_pass() -> io::Result<()> {
        // SAFETY: the call takes plain values: no handler, and TRUE, to let Ctrl-C pass.
        if unsafe { SetConsoleCtrlHandler(None, TRUE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Turns the echo off as the prompt does, writes `words`, and raises the Ctrl-C of the console,
    /// which ends the process, for the tests. A pseudo-console raises no Ctrl-C for a process that
    /// does not read, so the process raises it itself, as a console window does when the person
    /// presses Ctrl-C.
    #[cfg(test)]
    pub(super) fn quiet_until_ended(words: &str) -> io::Result<()> {
        use windows_sys::Win32::System::Console::{CTRL_C_EVENT, GenerateConsoleCtrlEvent};
        let output = Console::open("CONOUT$")?;
        let quiet = Quiet::open()?;
        output.write(words)?;
        // SAFETY: the calls take plain values: the first lets Ctrl-C reach the handlers of the
        // process where its parent had it ignored, and the second raises it on the console.
        unsafe {
            SetConsoleCtrlHandler(None, FALSE);
            if GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let _quiet = quiet;
        loop {
            std::thread::park();
        }
    }

    /// Whether the input of the console of the process echoes what is typed, for the tests.
    #[cfg(test)]
    pub(super) fn echoes() -> io::Result<bool> {
        let input = Console::open("CONIN$")?;
        let mut mode: CONSOLE_MODE = 0;
        // SAFETY: the handle is open, and `mode` takes its mode.
        if unsafe { GetConsoleMode(input.0, &mut mode) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(mode & ENABLE_ECHO_INPUT != 0)
    }

    /// The characters `wide` as UTF-8 in `buffer`: how many bytes they fill. A character that is
    /// no character of Unicode fails the read, and so does a line longer than the buffer, which
    /// then holds as much as fits, to be wiped with it.
    fn utf8(wide: &[u16], buffer: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0;
        for unit in char::decode_utf16(wide.iter().copied()) {
            let character = unit
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the line is no text"))?;
            let mut bytes = [0_u8; 4];
            let encoded = character.encode_utf8(&mut bytes).len();
            let place = buffer.get_mut(filled..filled + encoded);
            let Some(place) = place else {
                bytes.zeroize();
                return Ok(buffer.len());
            };
            place.copy_from_slice(&bytes[..encoded]);
            bytes.zeroize();
            filled += encoded;
        }
        Ok(filled)
    }
}

#[cfg(not(any(unix, windows)))]
mod terminal {
    use std::io;

    pub(super) fn quiets_input() -> bool {
        false
    }

    pub(super) fn line(_words: &str, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this system has no terminal that Hive knows",
        ))
    }
}

#[cfg(test)]
mod tests;
