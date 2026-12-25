//! What a hit of base64 takes beside its value.
//!
//! The matcher does not say where in a group of four characters a value begins. So a hit of base64
//! reaches [`REACH`] bytes past the characters that the value alone decides, on each side. Of these
//! bytes a character of the same groups can hold bits of the value, and what stands beside the
//! encoded text, as the quotation mark of a string, holds none. [`tightened`] gives back what
//! holds none:
//!
//! - **What no encoded text goes on behind**, as a quotation mark, a colon, a space, the padding at
//!   the end, or an escape of any of these.
//! - **A line break, or a character of base64 that is written as an escape**, can stand inside an
//!   encoded text. What is behind it is given back where the characters between the ends of the
//!   line are whole groups, or where nothing goes on behind it. Else the hit keeps it, the line
//!   break too.
//!
//! No escape is cut: the hit takes it whole or not at all, so that a text of JSON inside a string of
//! JSON stays one.

use std::cell::Cell;

use super::mask::{Finder, Hit, known};
#[cfg(test)]
use super::steps;
use super::views::{backslash, percent};

/// How many bytes a hit of base64 may reach past the characters that its value alone decides, on
/// each side.
const REACH: usize = 3;

/// One end of the run of characters of base64 in which a value stands.
struct Edge {
    /// Where the run ends on this side: its first byte, or the one after its last.
    run: usize,
    /// How far what ends it goes, away from the run: an escape or a line break to its other end.
    beyond: usize,
    /// Whether the encoded text can go on behind that.
    open: bool,
}

/// The hit without what it took beyond the groups of the value on either side.
///
/// A hit can hold a value more than once, plain and in base64 behind it, say. So a side gives back
/// only what stands before the value that ends first, or behind the one that begins last: no byte
/// of a value that was found stands beside what takes its place. What is searched for that is taken
/// off `left`, and the answer is `None` where it is more.
pub(super) fn tightened(
    text: &[u8],
    mut hit: Hit,
    finder: &dyn Finder,
    left: &mut usize,
) -> Option<Hit> {
    if !known(&hit.secret) {
        return Some(hit);
    }
    let finder = finder.known().unwrap_or(finder);
    let rest = Cell::new(Some(*left));
    let found = |start: usize, end: usize| {
        let bytes = end.saturating_sub(start);
        rest.set(rest.get().and_then(|rest| rest.checked_sub(bytes)));
        if rest.get().is_none() {
            return false;
        }
        let hits = text.get(start..end).map(|part| finder.find(part));
        hits.is_some_and(|hits| hits.iter().any(|again| again.secret == hit.secret))
    };
    let most = finder.longest();
    let (from, to) = (hit.start, hit.end);
    let before = before(text, to.min(from + REACH), most);
    let after = after(text, from.max(to.saturating_sub(REACH)), most);
    let whole = match (&before, &after) {
        (Some(before), Some(after)) => after.run.saturating_sub(before.run).is_multiple_of(4),
        _ => false,
    };
    // The first value of the hit and the last lie as near its ends as this.
    let near = most.saturating_add(REACH);
    if let Some(edge) = before.filter(|edge| edge.run > from) {
        let end = least(from, to.min(from.saturating_add(near)), |end| {
            found(from, end)
        });
        if edge.open && !whole {
            if found(edge.run, end) {
                hit.start = from.min(edge.beyond);
            }
        } else {
            // What reads as the letter of an escape can be the first character of the value.
            let sign = text[from..edge.run].iter().rposition(|&byte| !digit(byte));
            let sign = sign.map_or(edge.run, |sign| from + sign + 1);
            if let Some(start) = [edge.run, sign]
                .into_iter()
                .find(|&start| found(start, end))
            {
                hit.start = start;
            }
        }
    }
    if let Some(edge) = after.filter(|edge| edge.run < to) {
        // How far the last value begins before the end of the hit.
        let within = least(0, near.min(to - from), |within| found(to - within, to));
        if found(to - within, edge.run) {
            hit.end = if edge.open && !whole {
                to.max(edge.beyond)
            } else {
                edge.run
            };
        }
    }
    *left = rest.get().unwrap_or_default();
    rest.get().map(|_| hit)
}

/// The least number from `low` to `high` of which `holds` is true, where it is true of `high` and of
/// every one above the least.
fn least(mut low: usize, mut high: usize, holds: impl Fn(usize) -> bool) -> usize {
    while low < high {
        let middle = low.midpoint(high);
        if holds(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    high
}

/// The end of the run before the byte `from`, or `None` where it is further than `most` bytes.
fn before(text: &[u8], from: usize, most: usize) -> Option<Edge> {
    let mut run = from;
    while run > 0 && escape_before(text, run).is_none() && digit(text[run - 1]) {
        run -= 1;
        #[cfg(test)]
        steps::count(1);
        if from - run > most {
            return None;
        }
    }
    let mut beyond = run;
    let mut open = false;
    while let Some((start, byte)) = escape_before(text, beyond)
        && (digit(byte) || line_break(byte))
    {
        beyond = start;
        open = digit(byte);
        if open {
            break;
        }
    }
    open |= beyond < run && beyond > 0 && digit(text[beyond - 1]);
    Some(Edge { run, beyond, open })
}

/// The end of the run after the byte `from`, its padding within, or `None` where it is further than
/// `most` bytes.
fn after(text: &[u8], from: usize, most: usize) -> Option<Edge> {
    let mut run = from;
    while text
        .get(run)
        .is_some_and(|&byte| digit(byte) || byte == b'=')
    {
        run += 1;
        #[cfg(test)]
        steps::count(1);
        if run - from > most {
            return None;
        }
    }
    let mut beyond = run;
    let mut open = false;
    while let Some((end, byte)) = escape_after(text, beyond)
        && (digit(byte) || line_break(byte))
    {
        beyond = end;
        open = digit(byte);
        if open {
            break;
        }
    }
    let next = text.get(beyond);
    open |= beyond > run && next.is_some_and(|&byte| digit(byte) || byte == b'=');
    // The padding ends an encoded text.
    open &= run == 0 || text[run - 1] != b'=';
    Some(Edge { run, beyond, open })
}

/// The line break or the escape that ends right before the byte `at`: its first byte, that of all
/// backslashes before it, and what it stands for, or `u8::MAX` for what is no ASCII.
fn escape_before(text: &[u8], at: usize) -> Option<(usize, u8)> {
    if let Some(&byte) = text[..at].last()
        && line_break(byte)
    {
        return Some((at - 1, byte));
    }
    [2, 3, 4, 6].into_iter().find_map(|length| {
        let from = at.checked_sub(length)?;
        let (bytes, out, len) = escape(&text[from..at])?;
        (usize::from(len) == length).then_some(())?;
        let backslashes = text[..from].iter().rev();
        let backslashes = backslashes.take_while(|&&byte| byte == b'\\').count();
        let start = if text[from] == b'\\' {
            from - backslashes
        } else {
            from
        };
        Some((start, if out == 1 { bytes[0] } else { u8::MAX }))
    })
}

/// The line break or the escape that begins at the byte `at`: the byte after its last, and what it
/// stands for, as [`escape_before`] says it.
fn escape_after(text: &[u8], at: usize) -> Option<(usize, u8)> {
    let byte = *text.get(at)?;
    if line_break(byte) {
        return Some((at + 1, byte));
    }
    let backslashes = text[at..].iter().take_while(|&&byte| byte == b'\\');
    let from = at + backslashes.count().saturating_sub(1);
    let (bytes, out, len) = escape(&text[from..])?;
    let byte = if out == 1 { bytes[0] } else { u8::MAX };
    Some((from + usize::from(len), byte))
}

/// The escape of either kind that `text` begins with.
fn escape(text: &[u8]) -> Option<([u8; 4], u8, u8)> {
    match text.first()? {
        b'\\' => backslash(text),
        b'%' => percent(text),
        _ => None,
    }
}

fn line_break(byte: u8) -> bool {
    matches!(byte, b'\r' | b'\n')
}

/// Whether `byte` is a character of base64 in either alphabet, but for the padding.
fn digit(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"+/-_".contains(&byte)
}
