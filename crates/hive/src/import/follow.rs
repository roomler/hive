//! The follower of one file that another process appends to: what was appended since the last
//! look, in whole lines, and whether the file was cut or replaced.
//!
//! The follower keeps, for each file, how far it read and the head of the file, a digest of its
//! first line ([`Head`]). At a look:
//!
//! - a file shorter than what was read was cut: it is read again from its start;
//! - a file whose first line is not the head that was kept was replaced: it is read again from its
//!   start, and so is a file of the length that was read whose first line changed, which a look
//!   reads the head of to know ([`SameLength`]);
//! - a file whose byte before what was read no longer ends a line was changed below what was read:
//!   it is read again from its start;
//! - otherwise what lies after what was read is read in whole lines, at most [`PART_MOST`] bytes
//!   and [`PART_LINES_MOST`] lines, and a line that is not whole is left for the next look.
//!
//! # The size of a part
//!
//! A part is one batch of the store, which the daemon's writer, and the hub that brings its views
//! up to the batch, each hold whole while the hooks wait. So a part ends before the line that would
//! take it past either cap: the cap of bytes bounds the reading of the adapter, and the cap of
//! lines bounds the events of the part, as a line gives a few events at most (two for a request,
//! and two for a prompt that starts a turn, with what waited for a line that states a time). The
//! next part starts at the line after the last of the part, which its progress names, and a line
//! longer than the cap of bytes is a part of its own. The caps are chosen so that one part of the
//! densest history, a request on each line, holds the writer and the hub well under the bar of
//! 100 ms on a hold of the hub ([`PART_LINES_MOST`]).
//!
//! A line longer than a part is handed on alone, as a part of its own, up to [`LINE_MOST`] bytes,
//! and a longer line is passed over and counted ([`Look::Appended::passed`]), so that no line of
//! any length stops the import of a file. A look scans at most [`LINE_MOST`] bytes of such a line
//! for its end, and a line whose end is not written yet is scanned on from where the last look
//! stopped ([`Followed::scanned`]), so that a line with no end, however long, costs each look a
//! bounded read and is read once.
//!
//! A file read again from its start is read with a resume that tells the adapter how many lines it
//! read before, so that a line it read before writes no event with a made id again, and the keyed
//! events of those lines come again under the ids they had. The follower reads the file system
//! through [`Files`], so that a test gives it files that change between two looks.
//!
//! The follower compares the length and the head of a file, never the time of its last change,
//! which a mount of another system can leave wrong. It reads the part first and the head after it,
//! so that a part that was read from a file which was replaced meanwhile is never taken. A file
//! that is cut and grows past what was read between two looks, with its first line and the end of
//! a line where the follower stopped, cannot be told from a file that was appended to: the harness
//! appends to its transcripts and cuts none, and the daemon looks at them on each tick.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use sha2::{Digest, Sha256};

/// The most bytes of one part of several lines: a long history is read in parts of at most this
/// size, each its own batch (the module doc, The size of a part).
pub const PART_MOST: usize = 1024 * 1024;

/// The most lines of one part, which bound its events (the module doc, The size of a part). A part
/// of 48 lines of a request each, 96 events, held the writer about 9 ms and the hub about 3 ms at
/// the median beside a load of hooks, against about 135 ms and 35 ms for a part of a mebibyte of
/// such lines, 1,170 events, in a build for tests on a Windows machine that other work shared.
pub const PART_LINES_MOST: usize = 48;

/// The most bytes of the first line that the head digests.
pub const HEAD_MOST: usize = 4096;

/// The most bytes of one line that the follower hands on, its `\n` counted. A longer line is passed
/// over and counted: a transcript holds no such line, and a file that does is not one.
pub const LINE_MOST: usize = 64 * 1024 * 1024;

/// The bounds of a look: [`BOUNDS`] on the node, and smaller ones in a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// The most bytes of a part of several lines.
    pub part: usize,
    /// The most lines of a part.
    pub lines: usize,
    /// The most bytes of one line.
    pub line: usize,
    /// The most bytes of the first line that the head digests.
    pub head: usize,
}

/// The bounds of a look on the node.
pub const BOUNDS: Bounds = Bounds {
    part: PART_MOST,
    lines: PART_LINES_MOST,
    line: LINE_MOST,
    head: HEAD_MOST,
};

impl Bounds {
    /// The bounds as a look takes them: the head at least one byte, a part at least the head and
    /// at least one line, and a line at least a part.
    pub fn held(self) -> Self {
        let head = self.head.max(1);
        let part = self.part.max(head);
        Self {
            part,
            lines: self.lines.max(1),
            line: self.line.max(part),
            head,
        }
    }
}

/// The head of a file: the first 16 hexadecimal digits of the SHA-256 of its first line, its `\n`
/// counted, or of its first [`HEAD_MOST`] bytes where that line is longer. It names no place of a
/// machine.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Head(pub String);

impl Head {
    /// The head of a file whose first bytes are `start`, digesting at most `most` bytes. `None`
    /// where the first line is not whole and shorter than `most`.
    pub fn of(start: &[u8], most: usize) -> Option<Self> {
        let window = start.get(..most).unwrap_or(start);
        let line = match window.iter().position(|&byte| byte == b'\n') {
            Some(end) => window.get(..=end).unwrap_or(window),
            None if window.len() >= most => window,
            None => return None,
        };
        let digest: [u8; 32] = Sha256::digest(line).into();
        let hex = digest
            .iter()
            .take(8)
            .fold(String::with_capacity(16), |mut hex, byte| {
                hex.push(char::from(HEX[usize::from(byte >> 4)]));
                hex.push(char::from(HEX[usize::from(byte & 0x0f)]));
                hex
            });
        Some(Self(hex))
    }
}

/// The digits of a head.
const HEX: [u8; 16] = *b"0123456789abcdef";

/// How a file stands, as the follower kept it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Followed {
    /// The bytes read so far, every one of them part of a whole line.
    pub read: u64,
    /// The head of the file, once its first line was whole.
    pub head: Option<Head>,
    /// How far a line longer than a part, which starts at `read`, was scanned with no end found:
    /// the next look scans on from there. It is held in memory alone and never written to the
    /// log, so a start of the daemon scans the line once more.
    pub scanned: Option<Scan>,
}

/// How far a look scanned a line longer than a part with no end found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Scan {
    /// The byte after the last that was scanned.
    pub to: u64,
    /// The digest of the first bytes of the line, [`Bounds::head`] of them, as [`Head::of`] makes
    /// it: a look scans on only where the line still starts so, and lets the scan go where the
    /// file was replaced under it.
    pub first: Head,
}

/// What a look does with a file whose length is what was read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SameLength {
    /// It reads the head of the file, so that a file replaced by another of the same length whose
    /// first line differs is read again.
    ReadHead,
    /// It takes the file as it was, with no read: what the importer does on the ticks between two
    /// that read the head, so that a tick costs no read of each file that did not grow.
    Trust,
}

/// What a look found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Look {
    /// Nothing new, or no whole line.
    Same,
    /// No whole line: a line longer than a part has no end yet, and the follower scanned it as far
    /// as `then` says ([`Followed::scanned`]), from where the next look scans on; or the file no
    /// longer holds what a look before scanned, and `then` lets that scan go.
    Scanned {
        /// How the file stands after the scan.
        then: Followed,
    },
    /// Whole lines appended after what was read.
    Appended {
        /// The lines: at most a part of whole lines, [`Bounds::part`] bytes and [`Bounds::lines`]
        /// lines, or one line longer than a part. Empty where the one line that was appended was
        /// passed over.
        bytes: Vec<u8>,
        /// How the file stands once they are taken.
        then: Followed,
        /// The lines longer than [`LINE_MOST`] that were passed over, 0 or 1.
        passed: u64,
    },
    /// The file was cut or replaced: it is read again from its start.
    Again,
    /// The file is gone.
    Gone,
}

/// The file system as the follower reads it.
pub trait Files {
    /// The length of a file, `None` where there is no file.
    fn length(&self, path: &Path) -> io::Result<Option<u64>>;

    /// At most `most` bytes of a file from `from`, read with every sharing flag and closed at once.
    /// Fewer where the file ends before.
    fn read_at(&self, path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>>;
}

/// The file system of the node.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

impl Files for System {
    fn length(&self, path: &Path) -> io::Result<Option<u64>> {
        match std::fs::metadata(path) {
            Ok(metadata) => Ok(Some(metadata.len())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Opens the file for reading alone. The standard library opens it on Windows with the sharing
    /// flags of reading, writing and removing, so the harness writes, renames and removes the file
    /// while it is open; elsewhere no open file holds another process back. The file is closed
    /// before the call returns.
    fn read_at(&self, path: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.take(u64::try_from(most).unwrap_or(u64::MAX))
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

/// Looks at one file as it stood after the last look, within the bounds of the node.
pub fn look(files: &dyn Files, path: &Path, followed: &Followed) -> io::Result<Look> {
    look_within(files, path, followed, BOUNDS)
}

/// Looks at one file as it stood after the last look, within `bounds`, reading the head of a file
/// whose length is what was read.
pub fn look_within(
    files: &dyn Files,
    path: &Path,
    followed: &Followed,
    bounds: Bounds,
) -> io::Result<Look> {
    look_as(files, path, followed, bounds, SameLength::ReadHead)
}

/// Looks at one file as it stood after the last look, within `bounds`, doing `same` with a file
/// whose length is what was read.
pub fn look_as(
    files: &dyn Files,
    path: &Path,
    followed: &Followed,
    bounds: Bounds,
    same: SameLength,
) -> io::Result<Look> {
    let bounds = bounds.held();
    let Some(Some(length)) = gone_as_none(files.length(path))? else {
        return Ok(Look::Gone);
    };
    if length < followed.read {
        return Ok(Look::Again);
    }
    // A scan that the file no longer holds, as after a cut, is let go: the next look reads on from
    // what was read.
    if followed
        .scanned
        .as_ref()
        .is_some_and(|scan| scan.to <= followed.read || scan.to > length)
    {
        return Ok(Look::Scanned {
            then: Followed {
                scanned: None,
                ..followed.clone()
            },
        });
    }
    if length == followed.read {
        return match (same, &followed.head) {
            (SameLength::ReadHead, Some(kept)) if followed.read > 0 => {
                match head_of(files, path, bounds, kept)? {
                    Headed::Same(_) => Ok(Look::Same),
                    Headed::Changed => Ok(Look::Again),
                    Headed::Gone => Ok(Look::Gone),
                }
            }
            _ => Ok(Look::Same),
        };
    }
    let start = followed.read;
    // A scan of a long line that a look before left, which the file still holds.
    let (long, chunk) = match &followed.scanned {
        Some(scan) => {
            // The line, read with the byte before it where there is one: a file whose byte there
            // is no longer the end of a line was changed below what was read, and a line that no
            // longer starts as the scan found it was replaced under it.
            let before = usize::from(start > 0);
            let Some(read) =
                gone_as_none(files.read_at(path, start - before as u64, bounds.head + before))?
            else {
                return Ok(Look::Gone);
            };
            if before == 1 && read.first() != Some(&b'\n') {
                return Ok(Look::Again);
            }
            let first = read.get(before..).unwrap_or_default();
            if Head::of(first, bounds.head).as_ref() != Some(&scan.first) {
                return Ok(Look::Scanned {
                    then: Followed {
                        scanned: None,
                        ..followed.clone()
                    },
                });
            }
            if let Some(kept) = &followed.head {
                match head_of(files, path, bounds, kept)? {
                    Headed::Same(_) => {}
                    Headed::Changed => return Ok(Look::Again),
                    Headed::Gone => return Ok(Look::Gone),
                }
            }
            if scan.to == length {
                return Ok(Look::Scanned {
                    then: followed.clone(),
                });
            }
            (
                long_line(files, path, start, scan.to, None, bounds)?,
                Vec::new(),
            )
        }
        None => {
            // The part, read with the byte before it where there is one: a file whose byte there
            // is no longer the end of a line was changed below what was read.
            let before = usize::from(start > 0);
            let Some(mut read) =
                gone_as_none(files.read_at(path, start - before as u64, bounds.part + before))?
            else {
                return Ok(Look::Gone);
            };
            if before == 1 && read.first() != Some(&b'\n') {
                return Ok(Look::Again);
            }
            let chunk = read.split_off(before);
            match part_end(&chunk, bounds.lines) {
                Some(end) => {
                    let bytes = chunk.get(..=end).unwrap_or_default().to_vec();
                    (Long::Kept(bytes), chunk)
                }
                None if chunk.len() < bounds.part => return Ok(Look::Same),
                None => {
                    let from = start.saturating_add(chunk.len() as u64);
                    let long = long_line(files, path, start, from, Some(chunk.clone()), bounds)?;
                    (long, chunk)
                }
            }
        }
    };
    let (bytes, taken, passed) = match long {
        Long::NotWhole(to) => {
            let first = match &followed.scanned {
                Some(scan) => Some(scan.first.clone()),
                None => Head::of(&chunk, bounds.head),
            };
            return Ok(Look::Scanned {
                then: Followed {
                    scanned: first.map(|first| Scan { to, first }),
                    ..followed.clone()
                },
            });
        }
        Long::Gone => return Ok(Look::Gone),
        Long::Kept(bytes) => {
            let taken = bytes.len();
            (bytes, taken, 0)
        }
        Long::Passed(taken) => (Vec::new(), taken, 1),
    };
    // The head: from the part where it starts the file, and read again after the part otherwise,
    // so that a part of a file that was replaced while it was read is not taken.
    let head = if start == 0 && !chunk.is_empty() {
        Head::of(&chunk, bounds.head)
    } else {
        match &followed.head {
            Some(kept) => match head_of(files, path, bounds, kept)? {
                Headed::Same(now) => Some(now),
                Headed::Changed => return Ok(Look::Again),
                Headed::Gone => return Ok(Look::Gone),
            },
            None => {
                let Some(first) = gone_as_none(files.read_at(path, 0, bounds.head))? else {
                    return Ok(Look::Gone);
                };
                Head::of(&first, bounds.head)
            }
        }
    };
    let taken = u64::try_from(taken).unwrap_or(u64::MAX);
    Ok(Look::Appended {
        bytes,
        then: Followed {
            read: start.saturating_add(taken),
            head,
            scanned: None,
        },
        passed,
    })
}

/// Where the part of the lines of `chunk` ends: at the `\n` of its line `lines`, or of its last
/// whole line where it holds fewer. `None` where it holds no whole line.
fn part_end(chunk: &[u8], lines: usize) -> Option<usize> {
    chunk
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'\n')
        .take(lines)
        .last()
        .map(|(end, _)| end)
}

/// What the head of a file is now, against the head that was kept.
enum Headed {
    /// The same head.
    Same(Head),
    /// Another head, or none: the file was replaced.
    Changed,
    /// The file went.
    Gone,
}

/// Reads the head of the file at `path` and holds it to `kept`.
fn head_of(files: &dyn Files, path: &Path, bounds: Bounds, kept: &Head) -> io::Result<Headed> {
    let Some(first) = gone_as_none(files.read_at(path, 0, bounds.head))? else {
        return Ok(Headed::Gone);
    };
    Ok(match Head::of(&first, bounds.head) {
        Some(now) if now == *kept => Headed::Same(now),
        _ => Headed::Changed,
    })
}

/// A line longer than a part, or the lines of a part.
enum Long {
    /// Its end is not written yet, or a look scanned as far as it may: how far it was scanned.
    NotWhole(u64),
    /// The file went while it was read.
    Gone,
    /// The line, its `\n` with it, or the whole lines of a part.
    Kept(Vec<u8>),
    /// The line was longer than a line may be: its length, its `\n` counted.
    Passed(usize),
}

/// Scans on a line that starts at `start` and holds no `\n` before `from`, for its end. `kept` is
/// the line as far as `from` where this look read it, and `None` where a look before scanned it.
/// A look scans at most [`Bounds::line`] bytes, what it read of the line counted, and says how far
/// it got where the line goes on. A line found whole that this look did not read from its start
/// is read from there, once.
fn long_line(
    files: &dyn Files,
    path: &Path,
    start: u64,
    from: u64,
    mut kept: Option<Vec<u8>>,
    bounds: Bounds,
) -> io::Result<Long> {
    let mut scanned = from;
    let mut read = kept.as_ref().map_or(0, Vec::len);
    loop {
        if read >= bounds.line {
            return Ok(Long::NotWhole(scanned));
        }
        let Some(chunk) = gone_as_none(files.read_at(path, scanned, bounds.part))? else {
            return Ok(Long::Gone);
        };
        read = read.saturating_add(chunk.len());
        let end = chunk.iter().position(|&byte| byte == b'\n');
        let piece = match end {
            Some(end) => chunk.get(..=end).unwrap_or_default(),
            None => &chunk,
        };
        scanned = scanned.saturating_add(piece.len() as u64);
        let length = usize::try_from(scanned.saturating_sub(start)).unwrap_or(usize::MAX);
        if length > bounds.line {
            kept = None;
        } else if let Some(bytes) = kept.as_mut() {
            bytes.extend_from_slice(piece);
        }
        match end {
            Some(_) if length > bounds.line => return Ok(Long::Passed(length)),
            Some(_) => {
                return match kept {
                    Some(bytes) => Ok(Long::Kept(bytes)),
                    None => {
                        let Some(bytes) = gone_as_none(files.read_at(path, start, length))? else {
                            return Ok(Long::Gone);
                        };
                        // A file that changed under the scan is read again at the next look.
                        if bytes.len() == length && bytes.ends_with(b"\n") {
                            Ok(Long::Kept(bytes))
                        } else {
                            Ok(Long::NotWhole(start))
                        }
                    }
                };
            }
            None if chunk.len() < bounds.part => return Ok(Long::NotWhole(scanned)),
            None => {}
        }
    }
}

/// A file that is not found as `None`: it went between two calls of one look.
fn gone_as_none<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_digests_the_first_line_or_its_first_bytes() {
        let short = Head::of(b"{\"a\":1}\n{\"b\":2}\n", 8).unwrap();
        assert_eq!(short.0.len(), 16);
        assert!(short.0.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(Head::of(b"{\"a\":1}\nother\n", 8), Some(short.clone()));
        assert_ne!(Head::of(b"{\"a\":2}\n", 8), Some(short));
        assert_eq!(Head::of(b"{\"a\":1", 8), None);
        assert_eq!(
            Head::of(b"0123456789", 8),
            Head::of(b"01234567xx\n", 8),
            "a first line longer than the bound gives the digest of its first bytes"
        );
    }

    #[test]
    fn the_bounds_hold_a_part_at_least_the_head_and_a_line_at_least_a_part() {
        let held = Bounds {
            part: 2,
            lines: 0,
            line: 1,
            head: 0,
        }
        .held();
        assert_eq!(
            held,
            Bounds {
                part: 2,
                lines: 1,
                line: 2,
                head: 1
            }
        );
    }
}
