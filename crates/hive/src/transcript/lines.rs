//! The lines of a transcript, from a place on and from a place back, without the whole file in
//! memory.
//!
//! Only whole lines are given: what stands after the last end of a line is a line that the harness
//! is writing. A line longer than [`Bounds::line`] is found and measured and never held: it comes
//! with no bytes.

use hive_api::contract::transcripts::UnreadWhy;

use super::Bounds;
use super::file::{Bytes, between, count};

/// One whole line of a transcript.
#[derive(Clone, PartialEq, Eq)]
pub struct Whole {
    /// Where it starts.
    pub start: u64,
    /// Where the next one starts: after its end.
    pub end: u64,
    /// Its bytes without its end, or `None` where it is longer than [`Bounds::line`].
    pub bytes: Option<Vec<u8>>,
}

/// Where the first line starts that lies whole at or after `from`: `from` itself where a line
/// starts there. The rest of a line that began before `from` is passed over. A file that was cut
/// before `from` is taken from its end.
///
/// # Errors
///
/// The line that began before `from` has no end yet, so another account may have written all that
/// stands in the file: [`UnreadWhy::Refused`]. Once it has its end, the next line may be shown.
pub fn first(file: &dyn Bytes, from: u64, length: u64, bounds: &Bounds) -> Result<u64, UnreadWhy> {
    let mut at = from.min(length);
    if at == 0 || between(file, at - 1, at)?.is_none_or(|before| before == b"\n") {
        return Ok(at);
    }
    while at < length {
        let bytes = file.read_at(at, bounds.piece)?;
        if bytes.is_empty() {
            // It was cut meanwhile, which its reader finds.
            return Ok(length);
        }
        if let Some(found) = bytes.iter().position(|byte| *byte == b'\n') {
            return Ok(at + count(found) + 1);
        }
        at += count(bytes.len());
    }
    Err(UnreadWhy::Refused)
}

/// Where the last whole line ends that lies between `from` and `length`: `from` where there is
/// none. `from` is the start of a line, or a place after which no line has ended yet.
pub fn last_end(
    file: &dyn Bytes,
    from: u64,
    length: u64,
    bounds: &Bounds,
) -> Result<Option<u64>, UnreadWhy> {
    let mut end = length;
    while end > from {
        let start = from.max(end.saturating_sub(count(bounds.piece)));
        let Some(bytes) = between(file, start, end)? else {
            return Ok(None);
        };
        if let Some(found) = bytes.iter().rposition(|byte| *byte == b'\n') {
            return Ok(Some(start + count(found) + 1));
        }
        end = start;
    }
    Ok(None)
}

/// The lines before a place, the nearest first.
pub struct Back<'a> {
    file: &'a dyn Bytes,
    /// Where the lines begin.
    from: u64,
    /// The start of the line given last, where the next one ends.
    at: u64,
    /// The bytes right before `at`.
    held: Vec<u8>,
    bounds: Bounds,
}

impl<'a> Back<'a> {
    /// The lines of `file` between `from`, where a line starts, and `at`, where one starts too.
    pub fn new(file: &'a dyn Bytes, from: u64, at: u64, bounds: Bounds) -> Self {
        Self {
            file,
            from,
            at,
            held: Vec::new(),
            bounds,
        }
    }

    /// The line that ends where the one given last starts, or `None` before the first. Where the
    /// file ends before a place that it has, as one that was cut meanwhile, there is no line either.
    pub fn line(&mut self) -> Result<Option<Whole>, UnreadWhy> {
        if self.at <= self.from {
            return Ok(None);
        }
        // The end of the line is the last byte held, so the start of the line is sought before it.
        let mut sought = 0;
        loop {
            let base = self.at - count(self.held.len());
            let unsought = self.held.len().saturating_sub(1 + sought);
            if let Some(found) = self.held[..unsought]
                .iter()
                .rposition(|byte| *byte == b'\n')
            {
                return Ok(Some(self.give(found + 1)));
            }
            if base == self.from {
                return Ok(Some(self.give(0)));
            }
            sought = self.held.len().saturating_sub(1);
            if sought > self.bounds.line {
                return self.too_long(base).map(Some);
            }
            // Twice as much each time, so that a long line is moved in memory a few times only.
            let piece = count(self.bounds.piece.max(self.held.len()));
            let start = self.from.max(base.saturating_sub(piece));
            let Some(mut bytes) = between(self.file, start, base)? else {
                return Ok(None);
            };
            bytes.append(&mut self.held);
            self.held = bytes;
        }
    }

    /// Gives the line that starts at `start` of what is held.
    fn give(&mut self, start: usize) -> Whole {
        let end = self.at;
        let mut bytes = self.held.split_off(start);
        bytes.pop();
        self.at = end - count(bytes.len()) - 1;
        Whole {
            start: self.at,
            end,
            bytes: (bytes.len() <= self.bounds.line).then_some(bytes),
        }
    }

    /// Goes back to the start of a line that is too long to be held, whose bytes from `base` on
    /// were held and hold no start.
    fn too_long(&mut self, base: u64) -> Result<Whole, UnreadWhy> {
        self.held = Vec::new();
        let end = self.at;
        self.at = last_end(self.file, self.from, base, &self.bounds)?.unwrap_or(self.from);
        Ok(Whole {
            start: self.at,
            end,
            bytes: None,
        })
    }
}

/// The lines after a place, in the order of the file.
pub struct Fore<'a> {
    file: &'a dyn Bytes,
    /// The end of the line given last, where the next one starts.
    at: u64,
    /// Where the last whole line ends.
    end: u64,
    /// The bytes from `at` on, of which the first `gone` were given.
    held: Vec<u8>,
    gone: usize,
    bounds: Bounds,
}

impl<'a> Fore<'a> {
    /// The lines of `file` between `at`, where a line starts, and `end`, where one ends.
    pub fn new(file: &'a dyn Bytes, at: u64, end: u64, bounds: Bounds) -> Self {
        Self {
            file,
            at,
            end,
            held: Vec::new(),
            gone: 0,
            bounds,
        }
    }

    /// The line that starts where the one given last ends, or `None` after the last. Where the file
    /// ends before a place that it has, there is no line either.
    pub fn line(&mut self) -> Result<Option<Whole>, UnreadWhy> {
        if self.at >= self.end {
            return Ok(None);
        }
        let mut sought = 0;
        loop {
            let held = &self.held[self.gone..];
            if let Some(found) = held[sought..].iter().position(|byte| *byte == b'\n') {
                let bytes = held[..sought + found].to_vec();
                self.gone += bytes.len() + 1;
                let start = self.at;
                self.at += count(bytes.len()) + 1;
                return Ok(Some(Whole {
                    start,
                    end: self.at,
                    bytes: (bytes.len() <= self.bounds.line).then_some(bytes),
                }));
            }
            sought = held.len();
            if sought > self.bounds.line {
                return self.too_long(sought);
            }
            let read_to = self.at + count(sought);
            let piece = count(self.bounds.piece.max(sought));
            let Some(bytes) = between(self.file, read_to, self.end.min(read_to + piece))? else {
                return Ok(None);
            };
            if bytes.is_empty() {
                return Ok(None);
            }
            self.held.drain(..self.gone);
            self.gone = 0;
            self.held.extend_from_slice(&bytes);
        }
    }

    /// Goes on to the end of a line that is too long to be held, whose first `sought` bytes were
    /// held and hold no end.
    fn too_long(&mut self, sought: usize) -> Result<Option<Whole>, UnreadWhy> {
        self.held = Vec::new();
        self.gone = 0;
        let start = self.at;
        let mut at = start + count(sought);
        while at < self.end {
            let bytes = self.file.read_at(at, self.bounds.piece)?;
            if bytes.is_empty() {
                return Ok(None);
            }
            if let Some(found) = bytes.iter().position(|byte| *byte == b'\n') {
                self.at = at + count(found) + 1;
                return Ok(Some(Whole {
                    start,
                    end: self.at,
                    bytes: None,
                }));
            }
            at += count(bytes.len());
        }
        Ok(None)
    }
}
