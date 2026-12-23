//! The prompt of `hive secrets add` and `hive secrets rotated`, which does not echo what the
//! person types.
//!
//! The prompt talks to the terminal of the process itself, not to its standard streams: `/dev/tty`
//! on Linux and macOS (`prompt/unix.rs`), `CONIN$` and `CONOUT$` on Windows (`prompt/windows.rs`).
//! It turns the echo of the terminal off, writes its words, reads one line, and turns the echo on
//! again as it found it, also where the read fails. It writes the line end itself, so that what
//! comes after starts on a line of its own. What was typed before the prompt is dropped, since it
//! was meant for something else, and Linux and macOS showed it.
//!
//! On every system the terminal gives each key as it comes, and the prompt edits the line itself
//! (`prompt/keys.rs`). A terminal that reads by lines cuts a long one and says nothing on Linux and
//! macOS, and on Windows it takes a line feed of a paste out and joins the lines. The keys that edit
//! the line are those that the settings of the terminal name, and on Windows Backspace and Ctrl-U.
//!
//! The line is read into a buffer of the largest size it may have, which never grows, and becomes
//! the [`Secret`], which wipes all of it at its drop, as the value from the standard input does
//! (`value.rs`). What the terminal gives is read into a buffer of its own, which is wiped before
//! the prompt returns.
//!
//! # What is a value
//!
//! A line is a value only where its line end was read, it fits, each of its keys was known, and
//! nothing came after it ([`value_of`]). In every other case there is no value, and an error says
//! why:
//!
//! - **The terminal is gone before the line end** ([`NoValue::Unended`]), as where its window was
//!   closed. A read then fails on Linux, and gives nothing on macOS.
//! - **A key that types no text came**, as an arrow, or a key with Ctrl that edits nothing here
//!   ([`NoValue::UnknownKey`]). The prompt has no cursor to move, and the person sees neither the
//!   cursor nor what the key gave, so the line would not be what they mean. In a paste that the
//!   terminal marks such a character is text. A terminal that marks none gives it as it gives the
//!   key, so the line is refused, and a value that holds one goes in by the standard input. The tab
//!   is text, typed or pasted.
//! - **What came is no text** ([`NoValue::NoText`]): on Windows, half of a character.
//! - **The prompt was stopped** ([`NoValue::Stopped`]). The key that suspends a program stops
//!   nothing here. A stop that another process asks for drops the line, gives the terminal back
//!   where the system lets the prompt know of the stop, and ends the prompt once the process goes
//!   on: the shell set the terminal anew meanwhile, and it may echo.
//!
//! # A value of several lines
//!
//! The prompt reads one line, and a value of several lines, as a private key, goes in by the
//! standard input. Pasted at the prompt, it gives its first line and a line end, and the rest would
//! wait in the terminal for the shell, which shows it, runs it and keeps it in its history. So
//! after the line end the prompt looks whether more waits, with the echo still off. Where a text
//! does, it takes away what comes, until nothing comes for a while ([`QUIET`]), wipes it, and gives
//! no value, whatever the first line was ([`NoValue::SeveralLines`]).
//!
//! - It asks the terminal for the bracketed paste, which marks where a paste begins and ends: on
//!   Linux and macOS unless `TERM` is `dumb` or not set, and on Windows where the console gives its
//!   input as a terminal does. A paste that is open at the line end is read up to its end, and each
//!   piece of it may take five seconds to come ([`PASTE`]). A paste of which one mark did not come
//!   whole gives no value, as the line may hold a part of the mark ([`NoValue::CutPaste`]).
//! - Everywhere it looks for [`LOOK`] at what waits, which is what tells it on a terminal that marks
//!   no paste. A person who types one line and presses Enter does not notice the look.
//!
//! What a terminal without the marks gives later than the look, or later than [`QUIET`] after the
//! piece before it, as over a slow line, is told from nothing that a person types: the prompt has
//! ended, and the shell reads it. So the page of the vault says to give a value of several lines on
//! the standard input, and the prompt is no way for one.
//!
//! Line ends alone after the line are no line of a value, and are taken away.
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
//! for the shell that comes after. So while the prompt reads, handlers of its own stand in for the
//! end that the system gives. What waits in the terminal then, which was typed or pasted at the
//! prompt and may be of a value, is dropped, the echo is turned on again, and the process ends as it
//! would have. A paste that is open is taken away up to its end first.
//!
//! - On Linux and macOS a handler tells the prompt of `SIGINT`, `SIGQUIT`, `SIGTERM`, `SIGHUP`,
//!   `SIGTSTP` and `SIGCONT`, where the process left them to the system, and the prompt sends itself
//!   the same signal once the terminal is as it was. `SIGSTOP` tells nobody: the terminal stays as
//!   the prompt had it until the shell sets it or the process goes on.
//! - On Windows a handler of the console's events tells the prompt, waits until it gave the console
//!   its modes back, and leaves the end to the system's handler. A pseudo-console of Windows
//!   (ConPTY) gives the input its mode back itself when the process that set it ends, but a console
//!   window keeps the mode that the process left, so there the prompt itself turns the echo on
//!   again.

use std::io;
use std::time::Duration;

use hive_vault::backends::{MOST, Secret};

use super::value::NoValue;

mod keys;
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the calls of the terminal that turn its echo off and on again, which the standard library does not give"
)]
mod unix;
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of the console that turn its echo off and on again, which the standard library does not give"
)]
mod windows;

#[cfg(unix)]
use unix as terminal;
#[cfg(windows)]
use windows as terminal;

/// How long the prompt looks for what waits after the line end: longer than the pieces of one paste
/// are apart, and too short for a person to notice.
const LOOK: Duration = Duration::from_millis(200);

/// Once more came after the line end, how long nothing comes before all of it is taken away.
const QUIET: Duration = Duration::from_millis(500);

/// The most that a piece of an open paste takes to come.
const PASTE: Duration = Duration::from_secs(5);

/// What came at the prompt. It holds nothing of the line.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Came {
    /// The bytes of the first line in the buffer, without its line end.
    filled: usize,
    /// The line end of the first line came.
    ended: bool,
    /// The first line is longer than the buffer, which holds its beginning.
    long: bool,
    /// A key that types no character came in the first line.
    unknown: bool,
    /// More than line ends came after the first line.
    more: bool,
    /// A paste came without one of its marks, so the line may hold what is left of the mark, and
    /// may not be whole.
    cut: bool,
}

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

/// The value typed at the terminal of the process after `words`, which the terminal does not echo:
/// one line, less its line end, after which nothing waits.
pub fn typed(words: &str) -> Result<Secret, NoValue> {
    let mut buffer = vec![0_u8; MOST];
    let read = terminal::line(words, &mut buffer);
    value_of(read, buffer)
}

/// Wipes what came of a line that is no value, before the process may end.
#[cfg(any(unix, windows))]
fn wipe(buffer: &mut Vec<u8>) {
    // The secret wipes what it held.
    drop(Secret::new(std::mem::take(buffer)));
}

/// The value of the line in `buffer` that `read` tells of, where it is one (the module doc, What is
/// a value).
fn value_of(read: io::Result<Came>, mut buffer: Vec<u8>) -> Result<Secret, NoValue> {
    // The bytes past the line stay in the capacity of the buffer, which the secret wipes whole.
    buffer.truncate(read.as_ref().map_or(0, |came| came.filled));
    let value = Secret::new(buffer);
    let came = read.map_err(|error| match error.kind() {
        io::ErrorKind::Interrupted => NoValue::Stopped,
        io::ErrorKind::InvalidData => NoValue::NoText,
        kind => NoValue::Unprompted(kind),
    })?;
    match came {
        Came { ended: false, .. } => Err(NoValue::Unended),
        Came { long: true, .. } => Err(NoValue::TooLong),
        Came { more: true, .. } => Err(NoValue::SeveralLines),
        Came { cut: true, .. } => Err(NoValue::CutPaste),
        Came { unknown: true, .. } => Err(NoValue::UnknownKey),
        Came { filled: 0, .. } => Err(NoValue::Blank),
        _ => Ok(value),
    }
}

/// A system with no terminal that Hive knows.
#[cfg(not(any(unix, windows)))]
mod terminal {
    use std::io;

    use super::Came;

    pub(super) fn quiets_input() -> bool {
        false
    }

    pub(super) fn line(_words: &str, _buffer: &mut Vec<u8>) -> io::Result<Came> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this system has no terminal that Hive knows",
        ))
    }
}

#[cfg(test)]
mod tests;
