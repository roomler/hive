//! The value of `hive secrets add` and `hive secrets rotated`, from the standard input where it is
//! no terminal: its bytes up to the end, less one line end, `\n` or `\r\n`, which `echo` or an
//! editor puts after a line.
//!
//! The value is read into one buffer of the largest size it may have, which never grows, so no
//! copy of it stays in memory that a growing buffer left behind. That buffer becomes the
//! [`Secret`], which wipes all of it at its drop, the bytes past the value as well. An input that
//! does not read, or reads to no value, is wiped in the same way before the error is given.

use core::fmt;
use std::io::{self, Read};

use hive_vault::backends::{MOST, Secret};

/// The bytes read at most: the largest value, a line end of two bytes, and one byte more, which
/// tells a value that is too long.
const ROOM: usize = MOST + 3;

/// Why no value was read. It holds nothing of the input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoValue {
    /// The input is empty, or one line end alone.
    Empty,
    /// The input holds more than any store keeps.
    TooLong,
    /// The input did not read, by the kind of the error alone.
    Failed(io::ErrorKind),
    /// The line typed at the prompt is empty.
    Blank,
    /// More than one line came to the prompt, as a pasted value of several lines does.
    SeveralLines,
    /// A paste came to the prompt without one of its marks, of which a part was lost on the way.
    CutPaste,
    /// A key that types no text came in the line typed at the prompt, as an arrow, or a key with
    /// Ctrl that edits nothing.
    UnknownKey,
    /// What came at the prompt is no text, as half of a character.
    NoText,
    /// The terminal ended before the line typed at the prompt did.
    Unended,
    /// The prompt was stopped, or is to end, before the line typed at it was taken.
    Stopped,
    /// The prompt did not read, by the kind of the error alone.
    Unprompted(io::ErrorKind),
    /// The standard input is a terminal whose echo the prompt cannot turn off: on Windows the
    /// pseudo-terminal of msys or cygwin, which is no console, as the mintty of Git Bash gives.
    NoConsole,
}

impl fmt::Display for NoValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the standard input gave no value"),
            Self::TooLong => write!(
                f,
                "the value is longer than any store keeps, which is {MOST} bytes"
            ),
            Self::Failed(kind) => write!(f, "the standard input did not read: {kind}"),
            Self::Blank => write!(
                f,
                "the line typed at the prompt is empty, which is no value"
            ),
            Self::SeveralLines => write!(
                f,
                "more than one line came to the prompt, which reads one, so nothing was stored. \
                 What came with the first line was taken away from the terminal, and what comes \
                 later goes to the shell. A value of several lines goes in by the standard input"
            ),
            Self::CutPaste => write!(
                f,
                "a paste came to the prompt in pieces and not whole, as over a slow remote line, \
                 so nothing was stored: paste the value again, or give it on the standard input"
            ),
            Self::UnknownKey => write!(
                f,
                "a key that types no text came in the line, as an arrow or a key with Ctrl, so \
                 nothing was stored: type the value again and take a mistake away with Backspace, \
                 paste it by the menu of the terminal where Ctrl-V does not paste, or give it on \
                 the standard input where it holds such a character"
            ),
            Self::NoText => write!(
                f,
                "what came at the prompt is no text, as half of a character is none, so nothing was \
                 stored: type or paste the value again, or give it on the standard input"
            ),
            Self::Unended => write!(
                f,
                "the terminal ended before the line typed at the prompt did, so nothing was stored"
            ),
            Self::Stopped => write!(
                f,
                "the prompt was stopped before its line was taken, so nothing was stored: run the \
                 command again"
            ),
            Self::Unprompted(kind) => {
                write!(f, "the prompt did not read, so nothing was stored: {kind}")
            }
            Self::NoConsole => write!(
                f,
                "the standard input is a terminal that is no console, as the mintty of Git Bash, \
                 so the prompt could not hide what is typed: run the command in a console window \
                 or through winpty, or give the value on the standard input"
            ),
        }
    }
}

impl std::error::Error for NoValue {}

/// The value on `input`, up to its end, less one line end.
pub fn from_input(input: &mut dyn Read) -> Result<Secret, NoValue> {
    let mut buffer = vec![0_u8; ROOM];
    let mut filled = 0;
    let read = loop {
        if filled == ROOM {
            break Ok(());
        }
        match input.read(&mut buffer[filled..]) {
            Ok(0) => break Ok(()),
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => break Err(NoValue::Failed(error.kind())),
        }
    };
    let mut end = filled;
    if buffer[..end].ends_with(b"\n") {
        end -= 1;
        if buffer[..end].ends_with(b"\r") {
            end -= 1;
        }
    }
    // The bytes past `end` stay in the capacity of the buffer, which the secret wipes whole.
    buffer.truncate(end);
    let value = Secret::new(buffer);
    read?;
    if value.is_empty() {
        return Err(NoValue::Empty);
    }
    if value.len() > MOST {
        return Err(NoValue::TooLong);
    }
    Ok(value)
}
