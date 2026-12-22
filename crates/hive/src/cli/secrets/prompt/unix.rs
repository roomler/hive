//! The terminal of Linux and macOS for the prompt: `/dev/tty` with its echo off and each key given
//! as it comes, its settings given back at the end, and the signals that end or stop the process
//! while the prompt reads (the module doc of the prompt, A prompt that is ended).
//!
//! A handler of a signal writes the number of the signal into a pipe and does nothing else. The
//! prompt waits for the terminal and for the pipe at once, with `select`, since `poll` of macOS does
//! not know `/dev/tty`. So a signal wakes the prompt on whichever thread it comes, and none is lost
//! between a look and a wait. The terminal is read without waiting, as another reader of it may have
//! taken what waited.

use std::fs::{File, OpenOptions};
use std::io::{self, PipeReader, PipeWriter, Read as _, Write as _};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::ptr;
use std::sync::OnceLock;
use std::time::Duration;

use super::keys::{Edits, Given, Line, Terminal, read_line};
use super::{Came, Secret, wipe};

/// The signals that end the process, that stop it, and that say that it goes on: Ctrl-C, Ctrl-\, an
/// end that another process asks for, the end of the terminal, and a stop that another process asks
/// for.
const SIGNALS: [libc::c_int; 6] = [
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGHUP,
    libc::SIGTSTP,
    libc::SIGCONT,
];

/// The pipe that [`tell`] writes to, made by the first prompt of the process. It is never closed,
/// so that a handler that still runs on another thread as the prompt ends writes to nothing else.
static TOLD: OnceLock<(PipeReader, PipeWriter)> = OnceLock::new();

/// Asks the terminal to mark where a paste begins and ends.
const MARK_PASTES: &[u8] = b"\x1b[?2004h";

/// Asks it to mark them no more, which is how a program finds a terminal.
const MARK_NO_PASTES: &[u8] = b"\x1b[?2004l";

/// The most bytes that the prompt reads of the terminal at once.
pub(super) const PIECE: usize = 256;

/// The handler of a signal while the prompt reads: tells the prompt of it.
extern "C" fn tell(signal: libc::c_int) {
    if let (Some((_, tells)), Ok(number)) = (TOLD.get(), u8::try_from(signal)) {
        // SAFETY: a write is among the calls that a handler may make, as is the look at the cell,
        // which is a load. The pipe is open, and has room for thousands of signals.
        unsafe {
            libc::write(tells.as_raw_fd(), (&raw const number).cast(), 1);
        }
    }
}

/// How a signal stands to another that came as well: an end is before a stop, and both are before
/// the word that the process goes on, which some systems send with the end of a terminal.
fn weight(signal: libc::c_int) -> u8 {
    match signal {
        libc::SIGCONT => 0,
        libc::SIGTSTP => 1,
        _ => 2,
    }
}

/// Whether the standard input is a terminal whose echo the prompt can turn off: every one is.
pub(super) fn quiets_input() -> bool {
    true
}

/// The keys that edit a line in a terminal of these settings. A key that the settings switch off
/// stands there as a byte that a person may type, so it is no key.
pub(super) fn edits_of(settings: &libc::termios) -> Edits {
    let key = |name: usize| {
        let key = settings.c_cc[name];
        (key != libc::_POSIX_VDISABLE).then_some(key)
    };
    Edits {
        erase: key(libc::VERASE),
        erase_word: [key(libc::VWERASE), None],
        kill: key(libc::VKILL),
        end: key(libc::VEOF),
        utf8: settings.c_iflag & libc::IUTF8 != 0,
    }
}

/// Waits until the process is in front of the terminal `file`: the system stops one that a shell
/// started in the background at the first call that changes the terminal, as this one, which drops
/// what was typed before the prompt. No handler of the prompt stands yet, so a signal that is to end
/// the process ends it there, and that the process goes on is no word that the prompt was stopped.
fn in_front_of(file: &File) -> io::Result<()> {
    loop {
        // SAFETY: the file is open.
        if unsafe { libc::tcflush(file.as_raw_fd(), libc::TCIFLUSH) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// The terminal of the process with its echo off, which it turns on again as it was at its drop.
struct Quiet {
    /// The terminal, to set and to write to.
    file: File,
    /// The same terminal, whose read does not wait.
    keys: File,
    before: libc::termios,
    /// Whether the terminal was asked to mark a paste.
    marks: bool,
    /// The signals whose handler stands, and the end of the pipe that says of them.
    handled: Vec<libc::c_int>,
    told: &'static PipeReader,
    /// The signal that the prompt was told of, and of several the first by its [`weight`].
    signal: Option<libc::c_int>,
    /// What the terminal gave last, which is wiped at the drop.
    piece: Vec<u8>,
}

impl Quiet {
    fn open() -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        let keys = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open("/dev/tty")?;
        in_front_of(&file)?;
        let mut before = MaybeUninit::<libc::termios>::uninit();
        // SAFETY: the file is open, and the call writes the settings into `before`.
        if unsafe { libc::tcgetattr(file.as_raw_fd(), before.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above succeeded, so it wrote every field.
        let before = unsafe { before.assume_init() };
        let mut quiet = before;
        // No echo, each key as it comes, and no key that quotes, suspends, or holds the output of a
        // program: they come to the prompt as the others do. What waits stays at Ctrl-C until the
        // prompt looked at it, since a paste may begin in it.
        quiet.c_lflag &= !(libc::ECHO | libc::ECHONL | libc::ICANON | libc::IEXTEN);
        quiet.c_lflag |= libc::NOFLSH;
        quiet.c_iflag &= !libc::IXON;
        quiet.c_cc[libc::VSUSP] = libc::_POSIX_VDISABLE;
        quiet.c_cc[libc::VMIN] = 1;
        quiet.c_cc[libc::VTIME] = 0;
        if TOLD.get().is_none() {
            let _ = TOLD.set(io::pipe()?);
        }
        let (told, _) = TOLD.get().ok_or(io::ErrorKind::NotFound)?;
        let mut opened = Self {
            file,
            keys,
            before,
            marks: false,
            handled: Vec::new(),
            told,
            signal: None,
            piece: vec![0; PIECE],
        };
        // The handlers stand before the echo goes off, so that no signal finds it off without
        // them.
        opened.handle_signals();
        opened.set(&quiet)?;
        Ok(opened)
    }

    /// Sets the terminal, once what was written to it is out, and drops what was typed and not
    /// read: before the prompt it was shown, and after it, it may be of a value.
    fn set(&self, settings: &libc::termios) -> io::Result<()> {
        loop {
            // SAFETY: the file is open, and `settings` lives through the call.
            if unsafe { libc::tcsetattr(self.file.as_raw_fd(), libc::TCSAFLUSH, settings) } == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    /// Writes `words`, and asks the terminal to mark a paste where it may know how.
    fn ask(&mut self, words: &str) -> io::Result<()> {
        if std::env::var_os("TERM").is_some_and(|term| !term.is_empty() && term != "dumb") {
            self.marks = true;
            self.file.write_all(MARK_PASTES)?;
        }
        // The words come once the echo is off, so that nothing typed after them is shown.
        self.file.write_all(words.as_bytes())?;
        self.file.flush()
    }

    /// Puts [`tell`] in the place of the system's end for each of [`SIGNALS`] that the process left
    /// to the system. A signal that the process ignores or handles is left as it is.
    fn handle_signals(&mut self) {
        for signal in SIGNALS {
            // SAFETY: the calls read and write settings of the signal in memory of their own, and
            // the handler is one that makes calls that a handler may make alone.
            unsafe {
                let mut had = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                if libc::sigaction(signal, ptr::null(), &mut had) != 0
                    || had.sa_sigaction != libc::SIG_DFL
                {
                    continue;
                }
                let mut handler = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                handler.sa_sigaction = tell as extern "C" fn(libc::c_int) as usize;
                libc::sigemptyset(&mut handler.sa_mask);
                if libc::sigaction(signal, &handler, ptr::null_mut()) == 0 {
                    self.handled.push(signal);
                }
            }
        }
    }

    /// Waits for the terminal, where `terminal` says so, and for a signal, at most `most`: whether
    /// the terminal has something to read, and whether the pipe of the signals has.
    fn wait(&self, terminal: bool, most: Option<Duration>) -> io::Result<(bool, bool)> {
        let (keys, told) = (self.keys.as_raw_fd(), self.told.as_raw_fd());
        let last = keys.max(told);
        if usize::try_from(last).map_or(true, |last| last >= libc::FD_SETSIZE) {
            return Err(io::Error::other(
                "the process holds too many files open to wait for a key",
            ));
        }
        loop {
            let mut most = most.map(|most| libc::timeval {
                tv_sec: most.as_secs() as libc::time_t,
                tv_usec: most.subsec_micros() as libc::suseconds_t,
            });
            let within = most.as_mut().map_or(ptr::null_mut(), ptr::from_mut);
            // SAFETY: a set of descriptors is a plain field of bits, which zero makes an empty one,
            // each descriptor is open and below the size of the set, and the set and the time live
            // through the call.
            let (count, keys_wait, told_waits) = unsafe {
                let mut set = MaybeUninit::<libc::fd_set>::zeroed().assume_init();
                if terminal {
                    libc::FD_SET(keys, &mut set);
                }
                libc::FD_SET(told, &mut set);
                let count =
                    libc::select(last + 1, &mut set, ptr::null_mut(), ptr::null_mut(), within);
                (
                    count,
                    libc::FD_ISSET(keys, &set),
                    libc::FD_ISSET(told, &set),
                )
            };
            if count >= 0 {
                return Ok((count > 0 && keys_wait, count > 0 && told_waits));
            }
            let error = io::Error::last_os_error();
            // The handler ran, and the pipe says of which signal.
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }

    /// Reads the signals that the pipe holds, and waits for none.
    fn hear(&mut self) -> io::Result<()> {
        while self.wait(false, Some(Duration::ZERO))?.1 {
            let mut number = [0_u8];
            self.told.read_exact(&mut number)?;
            let signal = libc::c_int::from(number[0]);
            if self.signal.is_none_or(|had| weight(had) < weight(signal)) {
                self.signal = Some(signal);
            }
        }
        Ok(())
    }
}

impl Terminal for Quiet {
    fn give(&mut self, most: Option<Duration>, keys: &mut dyn FnMut(&[u8])) -> io::Result<Given> {
        loop {
            let (typed, told) = self.wait(true, most)?;
            if told {
                self.hear()?;
                return Ok(Given::Stop);
            }
            if !typed {
                return Ok(Given::Nothing);
            }
            match self.keys.read(&mut self.piece) {
                Ok(0) => return Ok(Given::End),
                Ok(count) => {
                    keys(&self.piece[..count]);
                    return Ok(Given::Keys);
                }
                // Another reader took what waited.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn line_ended(&mut self) {
        let _ = self.file.write_all(b"\n");
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        // The terminal is as it was before the handlers go, so that a signal between the two finds
        // the echo on.
        let _ = self.set(&self.before);
        if self.marks {
            let _ = self.file.write_all(MARK_NO_PASTES);
        }
        for signal in self.handled.drain(..) {
            // SAFETY: the call gives the signal the system's end back, which it had before.
            unsafe {
                let mut system = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
                system.sa_sigaction = libc::SIG_DFL;
                libc::sigaction(signal, &system, ptr::null_mut());
            }
        }
        // The secret wipes what it held.
        drop(Secret::new(std::mem::take(&mut self.piece)));
        let _ = self.hear();
        // The process ends or stops now as the signal would have had it. After a stop it goes on
        // here. One that goes on already is asked nothing.
        if let Some(signal) = self.signal
            && signal != libc::SIGCONT
        {
            // SAFETY: the call takes a plain value, and the system's handler stands again.
            unsafe {
                libc::raise(signal);
            }
        }
    }
}

/// Writes `words`, and reads one line into `buffer` with the echo off, and all that comes after it,
/// which is kept nowhere.
pub(super) fn line(words: &str, buffer: &mut Vec<u8>) -> io::Result<Came> {
    let mut quiet = Quiet::open()?;
    quiet.ask(words)?;
    let mut line = Line::new(buffer, edits_of(&quiet.before));
    let read = read_line(&mut quiet, &mut line);
    let came = line.came();
    if read.is_err() {
        // A signal is raised again as `quiet` drops, and for some the system writes the memory of
        // the process into a file.
        wipe(buffer);
    }
    read.map(|()| came)
}

/// Turns the echo off as the prompt does, writes `words`, and waits for a signal that ends the
/// process, and reads nothing, for the tests.
#[cfg(test)]
pub(super) fn quiet_until_ended(words: &str) -> io::Result<()> {
    let mut quiet = Quiet::open()?;
    quiet.ask(words)?;
    quiet.wait(false, None)?;
    Ok(())
}

/// What a shell does with a job, for the tests, once the child `id` stands still. Where `ends` says
/// so it asks the child to end and lets it go on, and else it puts the group of the child in front of
/// the terminal and lets it go on. Where the child ended by itself, it fails.
#[cfg(test)]
pub(super) fn take_the_job(id: u32, ends: bool) -> io::Result<()> {
    let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    let id = libc::pid_t::try_from(id).map_err(io::Error::other)?;
    let mut status = 0;
    // SAFETY: the file is open, the first call writes one number, and the others take plain values.
    unsafe {
        if libc::waitpid(id, &raw mut status, libc::WUNTRACED) != id {
            return Err(io::Error::last_os_error());
        }
        if !libc::WIFSTOPPED(status) {
            return Err(io::Error::other("the child did not stand still"));
        }
        let done = if ends {
            libc::kill(id, libc::SIGTERM)
        } else {
            libc::tcsetpgrp(file.as_raw_fd(), id)
        };
        if done != 0 || libc::kill(id, libc::SIGCONT) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The settings of the open terminal `descriptor`, for the tests: the master of a pseudo-terminal
/// reads those of its terminal.
#[cfg(test)]
pub(super) fn settings_at(descriptor: std::os::fd::RawFd) -> io::Result<libc::termios> {
    let mut now = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: the caller holds the descriptor open, and the call writes the settings into `now`.
    if unsafe { libc::tcgetattr(descriptor, now.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call above succeeded, so it wrote every field.
    Ok(unsafe { now.assume_init() })
}

/// How many bytes wait in the terminal of the open descriptor `descriptor`, for the tests.
#[cfg(all(test, target_os = "linux"))]
pub(super) fn waits_at(descriptor: std::os::fd::RawFd) -> io::Result<libc::c_int> {
    let mut bytes: libc::c_int = 0;
    // SAFETY: the caller holds the descriptor open, and the call writes one number.
    if unsafe { libc::ioctl(descriptor, libc::FIONREAD, &raw mut bytes) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(bytes)
}

/// Whether the terminal of the process echoes what is typed, for the tests.
#[cfg(test)]
pub(super) fn echoes() -> io::Result<bool> {
    let file = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
    echoes_at(file.as_raw_fd())
}

/// Whether the terminal of the open descriptor `descriptor` echoes what is typed, for the tests.
#[cfg(test)]
pub(super) fn echoes_at(descriptor: std::os::fd::RawFd) -> io::Result<bool> {
    Ok(settings_at(descriptor)?.c_lflag & libc::ECHO != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings of a terminal in which `keys` names the byte of each key, and in which every
    /// other key is switched off.
    fn settings(keys: &[(usize, u8)]) -> libc::termios {
        // SAFETY: settings are plain numbers, and zero is one of each.
        let mut settings = unsafe { MaybeUninit::<libc::termios>::zeroed().assume_init() };
        settings.c_cc.fill(libc::_POSIX_VDISABLE);
        for &(key, byte) in keys {
            settings.c_cc[key] = byte;
        }
        settings
    }

    /// Of several signals that came at once the end counts, before a stop and before the word that
    /// the process goes on.
    #[test]
    fn an_end_counts_before_a_stop_and_both_before_the_word_to_go_on() {
        for end in [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGHUP] {
            assert!(weight(end) > weight(libc::SIGTSTP));
        }
        assert!(weight(libc::SIGTSTP) > weight(libc::SIGCONT));
    }

    /// A key that the settings switch off edits nothing: the byte that stands for that is no key.
    #[test]
    fn a_key_that_the_settings_switch_off_edits_nothing() {
        assert_eq!(edits_of(&settings(&[])), Edits::default());
        let some = edits_of(&settings(&[(libc::VERASE, 8), (libc::VEOF, 4)]));
        let named = Edits {
            erase: Some(8),
            end: Some(4),
            ..Edits::default()
        };
        assert_eq!(some, named);
    }
}
