//! The views of a text: the text with the escapes of a string taken out, with the place in the
//! text of each byte of it.
//!
//! A value that stands in a text with escapes, as one inside a string of JSON, in a string of a
//! program, or in what a shell prints of a quoted word, is not the bytes of the value. A view
//! writes each escape as the bytes that a reader makes of it, so that the value stands there as it
//! is, and a span of the view is given back as the span of the text whose escapes it covers whole.

/// The most bytes that an escape takes: two halves of a character past the first plane.
pub(super) const LONGEST: usize = 12;

/// The escapes of one kind that a view takes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Escapes {
    /// A backslash and what follows it.
    Backslash,
    /// A percent sign and two hexadecimal digits.
    Percent,
    /// A quotation mark of a shell inside two of its kind: the text is ended, the mark is written with
    /// a backslash or in marks of the other kind, and the text begins again.
    Quotes,
}

/// One escape: its bytes in the text, and what they are in the view.
#[derive(Clone, Copy, Debug)]
struct Unit {
    /// The first byte of it in the view.
    out: u32,
    /// The first byte of it in the text.
    at: u32,
    /// Its bytes in the view.
    out_len: u8,
    /// Its bytes in the text.
    len: u8,
}

impl Unit {
    fn out_end(self) -> usize {
        self.out as usize + usize::from(self.out_len)
    }

    fn end(self) -> usize {
        self.at as usize + usize::from(self.len)
    }
}

/// A text with its escapes taken out, and where each byte of it stands in the text. It can hold a
/// value, so nothing prints it.
pub(super) struct View {
    pub(super) text: Vec<u8>,
    units: Vec<Unit>,
}

impl View {
    /// The view of `text`, or `None` where it holds no escape of the kind.
    pub(super) fn of(text: &[u8], escapes: Escapes) -> Option<Self> {
        let mark = match escapes {
            Escapes::Backslash => b'\\',
            Escapes::Percent => b'%',
            Escapes::Quotes => b'\'',
        };
        let mut at = text.iter().position(|&byte| byte == mark)?;
        let mut view = Self {
            text: Vec::with_capacity(text.len()),
            units: Vec::new(),
        };
        let mut copied = 0;
        while at < text.len() {
            let read = match escapes {
                Escapes::Backslash => backslash(&text[at..]),
                Escapes::Percent => percent(&text[at..]),
                Escapes::Quotes => quotes(&text[at..]),
            };
            let Some((bytes, out_len, len)) = read else {
                // No escape: the bytes stand as they are.
                at = next(text, at + 1, mark);
                continue;
            };
            view.text.extend_from_slice(&text[copied..at]);
            view.units.push(Unit {
                out: place(view.text.len()),
                at: place(at),
                out_len,
                len,
            });
            view.text.extend_from_slice(&bytes[..usize::from(out_len)]);
            copied = at + usize::from(len);
            at = next(text, copied, mark);
        }
        if view.units.is_empty() {
            return None;
        }
        view.text.extend_from_slice(&text[copied..]);
        Some(view)
    }

    /// The span of the view that the span `start..end` of the text covers, each escape that it cuts
    /// whole.
    pub(super) fn over(&self, start: usize, end: usize) -> (usize, usize) {
        let before = |at: usize| {
            let after = self.units.partition_point(|unit| unit.at as usize <= at);
            after.checked_sub(1).map(|before| self.units[before])
        };
        let last = end.saturating_sub(1);
        (
            match before(start) {
                None => start,
                Some(unit) if start < unit.end() => unit.out as usize,
                Some(unit) => unit.out_end() + (start - unit.end()),
            },
            match before(last) {
                None => end,
                Some(unit) if last < unit.end() => unit.out_end(),
                Some(unit) => unit.out_end() + (end - unit.end()),
            },
        )
    }

    /// The span of the text that the span `start..end` of the view covers, each escape that it
    /// touches whole.
    pub(super) fn back(&self, start: usize, end: usize) -> (usize, usize) {
        let before = |at: usize| {
            let after = self.units.partition_point(|unit| unit.out as usize <= at);
            after.checked_sub(1).map(|before| self.units[before])
        };
        let last = end.saturating_sub(1);
        (
            match before(start) {
                None => start,
                Some(unit) if start < unit.out_end() => unit.at as usize,
                Some(unit) => unit.end() + (start - unit.out_end()),
            },
            match before(last) {
                None => end,
                Some(unit) if last < unit.out_end() => unit.end(),
                Some(unit) => unit.end() + (end - unit.out_end()),
            },
        )
    }

    /// The parts of the view as far as `reach` bytes from an escape that was taken out, in their
    /// order, none overlapping.
    pub(super) fn beside(&self, reach: usize) -> Vec<(usize, usize)> {
        let units = self.units.iter();
        joined(
            units.map(|unit| (unit.out as usize, unit.out_end())),
            reach,
            self.text.len(),
        )
    }
}

/// The parts of `text` as far as `reach` bytes from a sign of an escape, in their order, none
/// overlapping: a backslash, a percent sign, or the quotation marks of a shell that hold neither. Whatever is read through layers of escapes stands in one of them, where `reach`
/// is the bytes that are read and [`LONGEST`] for each layer: an escape of a layer that was none
/// before touches one that was taken out, so of the bytes between two such signs each belongs to
/// what is read or to an escape, of which each layer has one at most that reaches in from the sign.
pub(super) fn around(text: &[u8], reach: usize) -> Vec<(usize, usize)> {
    let signs = text.iter().enumerate();
    let signs = signs.filter(|&(at, &byte)| match byte {
        b'\\' | b'%' => true,
        b'\'' => quotes(&text[at..]).is_some(),
        _ => false,
    });
    joined(signs.map(|(at, _)| (at, at + 1)), reach, text.len())
}

/// Each of `spans`, which come in their order, with `reach` bytes on each side within `len`, and
/// those that touch as one.
fn joined(
    spans: impl Iterator<Item = (usize, usize)>,
    reach: usize,
    len: usize,
) -> Vec<(usize, usize)> {
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        let start = start.saturating_sub(reach);
        let end = end.saturating_add(reach).min(len);
        match parts.last_mut() {
            Some(last) if start <= last.1 => last.1 = end,
            _ => parts.push((start, end)),
        }
    }
    parts
}

/// A place as a [`Unit`] keeps it. [`super::mask()`] holds a text that is larger than these count.
fn place(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

/// The place of the next `mark` in `text` from `from` on, or its end.
fn next(text: &[u8], from: usize, mark: u8) -> usize {
    text.get(from..)
        .and_then(|rest| rest.iter().position(|&byte| byte == mark))
        .map_or(text.len(), |at| from + at)
}

/// What a backslash and the bytes after it are: their bytes, how many those are, and how many
/// bytes of the text they take. `None` where no reader makes other bytes of them.
pub(super) fn backslash(text: &[u8]) -> Option<([u8; 4], u8, u8)> {
    let one = |byte| Some(([byte, 0, 0, 0], 1, 2));
    match *text.get(1)? {
        b'n' => one(b'\n'),
        b't' => one(b'\t'),
        b'r' => one(b'\r'),
        b'b' => one(8),
        b'f' => one(12),
        b'u' => {
            let high = hex4(text.get(2..6)?)?;
            let (code, len) = if (0xd800..0xdc00).contains(&high)
                && text.get(6..8) == Some(b"\\u")
                && let Some(low) = text.get(8..12).and_then(hex4)
                && (0xdc00..0xe000).contains(&low)
            {
                (0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00), 12)
            } else {
                (high, 6)
            };
            let mut bytes = [0; 4];
            let out = char::from_u32(code)?.encode_utf8(&mut bytes).len();
            Some((bytes, u8::try_from(out).ok()?, len))
        }
        b'x' => {
            let byte = hex2(text.get(2..4)?)?;
            Some(([byte, 0, 0, 0], 1, 4))
        }
        byte if byte.is_ascii_punctuation() || byte == b' ' => one(byte),
        _ => None,
    }
}

/// What a percent sign and two hexadecimal digits are.
pub(super) fn percent(text: &[u8]) -> Option<([u8; 4], u8, u8)> {
    let byte = hex2(text.get(1..3)?)?;
    Some(([byte, 0, 0, 0], 1, 3))
}

fn hex2(digits: &[u8]) -> Option<u8> {
    let [high, low] = digits else { return None };
    Some(digit(*high)? << 4 | digit(*low)?)
}

fn hex4(digits: &[u8]) -> Option<u32> {
    digits
        .iter()
        .try_fold(0, |code, &byte| Some(code << 4 | u32::from(digit(byte)?)))
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The same of the marks with which a shell writes a quotation mark inside two of its kind.
fn quotes(text: &[u8]) -> Option<([u8; 4], u8, u8)> {
    let marks = [br"'\''".as_slice(), br#"'"'"'"#];
    let marks = marks.into_iter().find(|marks| text.starts_with(marks))?;
    Some(([b'\'', 0, 0, 0], 1, u8::try_from(marks.len()).ok()?))
}
