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
            Self::Unprompted(kind) => write!(f, "the prompt did not read: {kind}"),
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
