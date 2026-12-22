//! How `hive answer` asks: the item is read to its end, screen by screen, and then one line says yes.
//!
//! **No yes before the whole was in sight.** What stands before the question is shown at most one
//! screen at a time. Where more follows, the command waits for an empty line, and any other line
//! ends it. A line that a terminal goes on with in the next row counts as the rows that it takes at
//! most ([`rows_of`]).
//!
//! **No yes that was typed before.** What was typed and not read yet is dropped before each of the
//! two is asked, so a line that a person, or a program that types for them, sent ahead answers
//! nothing.

use std::io::{self, BufRead as _, BufReader, Read, Write};

use super::show::columns_of;
use super::terminal::{Size, Terminal};

/// The most bytes of a line of the person that are read.
const LINE_MOST: u64 = 256;

/// The smallest terminal on which something is granted: the words of the command and a few rows of
/// the item fit it.
pub const LEAST: Size = Size {
    columns: 40,
    rows: 8,
};

/// What a screen ends with where more follows.
pub const MORE: &str = "More follows. Press Enter to read on: ";

/// Why an answer that was asked for is not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Not {
    /// The terminal did not take what was to be shown.
    Shown,
    /// What was typed before could not be dropped.
    Dropped,
    /// A line between two screens said something, or none came.
    ReadOn,
    /// No line said yes.
    Yes,
}

impl Not {
    /// The sentence of the command.
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Shown => "Nothing was sent: the item could not be shown.",
            Self::Dropped => {
                "Nothing was sent: this terminal does not drop what was typed before the question. Answer the item in a console window, or in a terminal of your own."
            }
            Self::ReadOn => "Nothing was sent: the item was not read to its end.",
            Self::Yes => "Nothing was sent: no line said yes.",
        }
    }
}

/// The most rows that `line` takes on a terminal of `columns`, by the most columns that its
/// characters can have ([`columns_of`]). A row that is as wide as the terminal counts as two: a
/// console of Windows that is not in its mode of a terminal goes on to the next row at once.
fn rows_of(line: &str, columns: usize) -> usize {
    columns_of(line) / columns.max(1) + 1
}

/// The streams of the command and its terminal.
pub struct Asking<'a> {
    /// The standard error, on which it shows and asks.
    pub errors: &'a mut dyn Write,
    /// The standard input.
    pub input: &'a mut dyn Read,
    /// The terminal of both.
    pub terminal: &'a dyn Terminal,
}

impl Asking<'_> {
    /// Shows `text`, whole lines, and asks `question` after it. `screen` bounds what is shown at
    /// once where the whole has to be read; without it `text` is shown in one piece, and what was
    /// typed before need not be dropped, as an answer that grants nothing asks it.
    ///
    /// # Errors
    ///
    /// Why no yes was read.
    pub fn yes(&mut self, text: &str, question: &str, screen: Option<Size>) -> Result<(), Not> {
        if let Some(size) = screen {
            self.screens(text, question, size)?;
        } else {
            write!(self.errors, "{text}").map_err(|_| Not::Shown)?;
        }
        let answer = self.line(question, screen.is_some())?.ok_or(Not::Yes)?;
        let answer = answer.trim();
        if answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes") {
            Ok(())
        } else {
            Err(Not::Yes)
        }
    }

    /// Shows `text` in screens of `size`, the last with room for `question`.
    fn screens(&mut self, text: &str, question: &str, size: Size) -> Result<(), Not> {
        let rows = |line: &str| rows_of(line, size.columns);
        // The last row of a screen is that of the question between two of them.
        let room = size.rows.saturating_sub(1).max(1);
        let mut lines = text.lines().peekable();
        let mut used = 0;
        while let Some(line) = lines.next() {
            let last = lines.peek().is_none();
            let needs = rows(line) + if last { rows(question) } else { 0 };
            if used > 0 && used + needs > room {
                if !self
                    .line(MORE, true)?
                    .is_some_and(|line| line.trim().is_empty())
                {
                    return Err(Not::ReadOn);
                }
                used = 0;
            }
            writeln!(self.errors, "{line}").map_err(|_| Not::Shown)?;
            used += rows(line);
        }
        Ok(())
    }

    /// Asks `question` and reads one line, or `None` where the line does not end or is longer than
    /// [`LINE_MOST`]. What was typed before is dropped, which has to succeed where `drop` says so.
    fn line(&mut self, question: &str, drop: bool) -> Result<Option<String>, Not> {
        self.errors.flush().map_err(|_| Not::Shown)?;
        if self.terminal.drop_typed().is_err() && drop {
            return Err(Not::Dropped);
        }
        write!(self.errors, "{question}")
            .and_then(|()| self.errors.flush())
            .map_err(|_| Not::Shown)?;
        let mut line = String::new();
        let read: io::Result<usize> =
            BufReader::new((&mut *self.input).take(LINE_MOST)).read_line(&mut line);
        let _ = writeln!(self.errors);
        Ok((read.is_ok() && line.ends_with('\n')).then_some(line))
    }
}
