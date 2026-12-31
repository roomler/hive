//! How `hive steer rules --confirm` asks: the rules are read to their end, screen by screen, and then
//! the digits of the question confirm them.
//!
//! It shows and drops what was typed as `hive answer` does (`crate::cli::answer`): a screen at a
//! time, a line that goes on in the next row counted as the rows that it takes at most. A screen ends between two sentences
//! where the command says which rows are one ([`Asking::confirms_parts`]), and inside one that is higher than a screen. It asks for
//! more than a yes, since a text that says yes may lie in a clipboard and the digits cannot: they are
//! drawn for this question, and stand nowhere before it.
//!
//! The size of the terminal is looked at again before each screen, at each question and after the last
//! one. One that got another width lays out anew what it shows, and a row then goes on where a line of
//! Hive's begins. One that got lower does not show the whole of a screen that was made for its height.
//! Both end the command, and a screen is made for the height that the terminal has as it begins.

use std::collections::VecDeque;
use std::io::{self, BufRead as _, BufReader, Read, Write};

use crate::cli::answer::show::columns_of;
use crate::cli::answer::terminal::{Size, Terminal};

/// The most bytes of a line of the person that are read.
const LINE_MOST: u64 = 256;

/// The smallest terminal on which the rules are confirmed.
pub const LEAST: Size = Size {
    columns: 40,
    rows: 8,
};

/// What a screen ends with where more follows.
pub const MORE: &str = "More follows. Press Enter to read on: ";

/// Why the rules are not confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Not {
    /// The terminal did not take what was to be shown.
    Shown,
    /// What was typed before could not be dropped.
    Dropped,
    /// A line between two screens said something, or none came.
    ReadOn,
    /// The digits of the question were not typed.
    Digits,
    /// The terminal has another width than that of what was laid out, or became too small for it.
    Size,
}

impl Not {
    /// The sentence of the command.
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Shown => "Nothing was confirmed: the rules could not be shown.",
            Self::Dropped => {
                "Nothing was confirmed: this terminal does not drop what was typed before the question. Run the command in a console window, or in a terminal of your own."
            }
            Self::ReadOn => "Nothing was confirmed: the rules were not read to their end.",
            Self::Digits => "Nothing was confirmed: the digits of the question were not typed.",
            Self::Size => {
                "Nothing was confirmed: the terminal changed its size while the rules were read. Run the command again."
            }
        }
    }
}

/// The question that the digits `digits` answer.
pub fn question(digits: &str) -> String {
    format!("Type {digits} to confirm all of this, or press Enter to leave it: ")
}

/// The most rows that `line` takes on a terminal of `columns`. A row that is as wide as the terminal
/// counts as two, since some go on to the next row at once.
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
    /// Shows `text`, whole lines laid out for `columns`, in screens, and asks for `digits` after its last
    /// line. The lines `beside` belong to the question and stand on its screen, whatever its height.
    ///
    /// # Errors
    ///
    /// Why nothing is confirmed.
    pub fn confirms(
        &mut self,
        text: &str,
        beside: &str,
        digits: &str,
        columns: usize,
    ) -> Result<(), Not> {
        let rows: Vec<&str> = text.split_inclusive('\n').collect();
        self.confirms_parts(&rows, beside, digits, columns)
    }

    /// The same of `parts`, each of whole lines that are read as one, as the rows of a sentence are. No screen ends inside a
    /// part that has room on one screen, but in the last one where nothing stands `beside` the question: that one is shown row by row
    /// where it has no room with the question under it.
    ///
    /// # Errors
    ///
    /// Why nothing is confirmed.
    pub fn confirms_parts<P: AsRef<str>>(
        &mut self,
        parts: &[P],
        beside: &str,
        digits: &str,
        columns: usize,
    ) -> Result<(), Not> {
        let question = question(digits);
        let parts = parts.iter().map(AsRef::as_ref).collect();
        let size = self.screens(parts, beside, &question, columns)?;
        match self.line(&question, size)? {
            Some(line) if line.trim() == digits => Ok(()),
            _ => Err(Not::Digits),
        }
    }

    /// The size of the terminal now, which has to be `least` high and as wide as that.
    fn size(&self, least: Size) -> Result<Size, Not> {
        let fits = |now: &Size| now.columns == least.columns && now.rows >= least.rows;
        self.terminal.size().filter(fits).ok_or(Not::Size)
    }

    /// Shows `parts` in screens and then `beside`, which stands whole on the last one with room for `question`
    /// (the last line of them does where that is empty), and gives the size for which the last one was made.
    fn screens(
        &mut self,
        parts: VecDeque<&str>,
        beside: &str,
        question: &str,
        columns: usize,
    ) -> Result<Size, Not> {
        // An empty line is one row.
        let rows =
            |text: &str| -> usize { (text.split('\n').map(|line| rows_of(line, columns))).sum() };
        let least = Size { columns, ..LEAST };
        let mut size = self.size(least)?;
        let beside = Some(beside.trim_end()).filter(|beside| !beside.is_empty());
        let mut parts = parts;
        for part in &mut parts {
            *part = part.strip_suffix('\n').unwrap_or(part);
        }
        parts.extend(beside);
        let mut used = 0;
        while let Some(part) = parts.pop_front() {
            // The last row of a screen is that of the question between two of them.
            let room = size.rows - 1;
            let last = parts.is_empty();
            let takes = rows(part);
            let needs = takes + if last { rows(question) } else { 0 };
            // One that no screen holds is shown row by row, but for what stands beside the question.
            if needs > room && part.contains('\n') && !(last && beside.is_some()) {
                for row in part.rsplit('\n') {
                    parts.push_front(row);
                }
                continue;
            }
            if used > 0 && used + needs > room {
                if !(self.line(MORE, size)?).is_some_and(|line| line.trim().is_empty()) {
                    return Err(Not::ReadOn);
                }
                // The next screen may be a lower one.
                size = self.size(least)?;
                used = 0;
                parts.push_front(part);
                continue;
            }
            writeln!(self.errors, "{part}").map_err(|_| Not::Shown)?;
            used += takes;
        }
        Ok(size)
    }

    /// Drops what was typed, asks `question` and reads one line, or `None` where the line does not end
    /// or is longer than [`LINE_MOST`]. What it asks about was made for a terminal of `size`, which has to
    /// be as large as that still as the question is asked and as it is answered.
    fn line(&mut self, question: &str, size: Size) -> Result<Option<String>, Not> {
        self.errors.flush().map_err(|_| Not::Shown)?;
        self.size(size)?;
        self.terminal.drop_typed().map_err(|_| Not::Dropped)?;
        write!(self.errors, "{question}")
            .and_then(|()| self.errors.flush())
            .map_err(|_| Not::Shown)?;
        let mut line = String::new();
        let read: io::Result<usize> =
            BufReader::new((&mut *self.input).take(LINE_MOST)).read_line(&mut line);
        let _ = writeln!(self.errors);
        self.size(size)?;
        Ok((read.is_ok() && line.ends_with('\n')).then_some(line))
    }
}
