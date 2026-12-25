//! The last of what a script printed.

use std::collections::VecDeque;
use std::fmt;
use std::io::Read;
use std::sync::{Mutex, PoisonError};

/// The last bytes of a text, and how many there were.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Tail {
    /// The last bytes.
    pub bytes: Vec<u8>,
    /// How many bytes there were in all.
    pub of: u64,
}

/// The counts alone: what a script printed is raw, and a line of a log is no place for it.
impl fmt::Debug for Tail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tail")
            .field("bytes", &self.bytes.len())
            .field("of", &self.of)
            .finish()
    }
}

impl Tail {
    /// Whether bytes before these were dropped.
    pub fn cut(&self) -> bool {
        self.of > self.bytes.len() as u64
    }

    /// The whole lines of the text, or all of it where nothing was dropped.
    ///
    /// A text that was cut begins in the middle of a line, and a value whose beginning was dropped
    /// is found by no sanitizer. So the first line of such a text is left out, and a text of one
    /// line that was cut gives nothing. The same holds of a key whose first line was dropped: the lines
    /// up to its last one are left out with it. Any other value of several lines may still stand there
    /// without its beginning, which [`Tail::cut`] says.
    pub fn whole_lines(&self) -> &[u8] {
        if !self.cut() {
            return &self.bytes;
        }
        let after = |from: usize| {
            let end = self.bytes[from..].iter().position(|byte| *byte == b'\n');
            end.map_or(self.bytes.len(), |end| from + end + 1)
        };
        let first = after(0);
        let mut at = first;
        while at < self.bytes.len() {
            let next = after(at);
            let line = &self.bytes[at..next];
            let holds = |mark: &[u8]| line.windows(mark.len()).any(|part| part == mark);
            if holds(b"-----BEGIN ") {
                break;
            }
            if holds(b"-----END ") {
                return &self.bytes[next..];
            }
            at = next;
        }
        &self.bytes[first..]
    }

    /// The whole lines as text, for the sanitizer. A byte that is no UTF-8 is written as `U+FFFD`.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(self.whole_lines()).into_owned()
    }
}

/// The last `most` lines of a text that passed the sanitizer.
///
/// The cut comes after the sanitizer and never before it: a private key of which only the last lines
/// are left has no first line any more by which it is known for one.
pub fn last_lines(clean: &str, most: usize) -> String {
    let lines: Vec<&str> = clean.lines().collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

/// The last bytes while they come.
struct Kept {
    last: VecDeque<u8>,
    of: u64,
    most: usize,
}

impl Kept {
    fn new(most: usize) -> Self {
        Self {
            last: VecDeque::new(),
            of: 0,
            most,
        }
    }

    /// Takes bytes in, and drops the first ones past the most.
    fn take(&mut self, bytes: &[u8]) {
        self.of += bytes.len() as u64;
        let bytes = &bytes[bytes.len().saturating_sub(self.most)..];
        let over = (self.last.len() + bytes.len()).saturating_sub(self.most);
        self.last.drain(..over);
        self.last.extend(bytes);
    }

    /// Takes in what another kept, which has the same most: where that dropped its beginning, it
    /// fills this one, so that nothing stands before the gap.
    fn join(&mut self, mut other: Self) {
        let dropped = other.of - other.last.len() as u64;
        self.of += dropped;
        self.take(other.last.make_contiguous());
    }

    fn tail(&self) -> Tail {
        Tail {
            bytes: self.last.iter().copied().collect(),
            of: self.of,
        }
    }
}

/// Which of the two a script printed to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Of {
    /// Its output.
    Output,
    /// Its errors.
    Errors,
}

/// What a script printed so far, on its output and its errors together and on its output alone.
///
/// A program writes to a pipe by blocks and not by lines, so a line of the output may come in two
/// pieces with a line of the errors between them. Put together as they came, a value in that line
/// would be torn, and no sanitizer finds the halves of a value. So a line is held back until its end
/// came, and joins the others whole.
pub(super) struct Printed(Mutex<Lines>);

struct Lines {
    /// The lines of both, in the order in which their ends came.
    both: Kept,
    /// The line of the output and that of the errors whose end did not come yet.
    open: [Kept; 2],
    /// What the output printed alone.
    output: Kept,
}

impl Printed {
    /// Nothing yet, and at the most `most` bytes of each.
    pub(super) fn new(most: usize) -> Self {
        Self(Mutex::new(Lines {
            both: Kept::new(most),
            open: [Kept::new(most), Kept::new(most)],
            output: Kept::new(most),
        }))
    }

    /// Reads a pipe to its end.
    pub(super) fn read(&self, mut pipe: impl Read, of: Of) {
        let mut bytes = vec![0_u8; 16 * 1024];
        loop {
            match pipe.read(&mut bytes) {
                Ok(0) => break,
                Ok(count) => self.lock().take(of, &bytes[..count]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }

    /// What both printed and what the output printed alone, with the lines that have no end yet.
    pub(super) fn taken(&self) -> (Tail, Tail) {
        let mut lines = self.lock();
        for of in [Of::Output, Of::Errors] {
            lines.join(of, &[]);
        }
        (lines.both.tail(), lines.output.tail())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Lines> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Lines {
    /// Takes in a piece of one of the two.
    fn take(&mut self, of: Of, bytes: &[u8]) {
        if of == Of::Output {
            self.output.take(bytes);
        }
        let ends = bytes.iter().rposition(|byte| *byte == b'\n');
        let (whole, open) = bytes.split_at(ends.map_or(0, |end| end + 1));
        if !whole.is_empty() {
            self.join(of, whole);
        }
        self.open[of as usize].take(open);
    }

    /// Joins the open line of one of the two and `rest`, which goes on with it, to the lines of both.
    fn join(&mut self, of: Of, rest: &[u8]) {
        let most = self.both.most;
        let open = std::mem::replace(&mut self.open[of as usize], Kept::new(most));
        if open.of == 0 && rest.is_empty() {
            return;
        }
        // A last line without an end gets one before another follows it.
        if self.both.last.back().is_some_and(|last| *last != b'\n') {
            self.both.take(b"\n");
        }
        self.both.join(open);
        self.both.take(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_bytes_are_kept_and_all_are_counted() {
        for piece in [1, 3, 7, 100] {
            let mut kept = Kept::new(10);
            let text = b"one\ntwo\na six\nfour\n";
            for bytes in text.chunks(piece) {
                kept.take(bytes);
            }
            let tail = kept.tail();
            assert_eq!(tail.bytes, b" six\nfour\n"[..].to_vec(), "{piece}");
            assert_eq!(tail.of, 19);
            assert!(tail.cut());
            // The line whose beginning is gone is left out.
            assert_eq!(tail.whole_lines(), b"four\n");
            assert_eq!(last_lines(&tail.text(), 5), "four");
        }
        let mut whole = Kept::new(100);
        whole.take(b"a\r\nb\nc");
        assert!(!whole.tail().cut());
        assert_eq!(last_lines(&whole.tail().text(), 2), "b\nc");
        let mut line = Kept::new(4);
        line.take(b"a long line");
        assert_eq!(line.tail().whole_lines(), b"");
        let mut nothing = Kept::new(0);
        nothing.take(b"abc");
        assert_eq!((nothing.tail().bytes.len(), nothing.tail().of), (0, 3));
    }

    /// Of a key whose first line was dropped nothing is given, and of one that is whole all.
    #[test]
    fn the_end_of_a_key_without_its_beginning_is_left_out() {
        let block = |name: &str| {
            format!(
                "-----BEGIN A {name}-----\nsecret {name}\nsecret {name}\n-----END A {name}-----\n"
            )
        };
        let text = format!("before\n{}between\n{}after\n", block("KEY"), block("CERT"));
        let whole = text.len();
        for most in 0..=whole {
            let mut kept = Kept::new(most);
            kept.take(text.as_bytes());
            let said = kept.tail().text();
            for name in ["KEY", "CERT"] {
                let has = |mark: &str| said.contains(&format!("{mark} {name}"));
                assert!(!has("secret") || has("-----BEGIN A"), "{most}: {said}");
                assert_eq!(has("-----BEGIN A"), has("-----END A"), "{most}: {said}");
                // One that is there whole is given, once a line before it was seen to end.
                let from = text.find(&block(name)).expect("the block");
                assert_eq!(has("secret"), most > whole - from, "{most}: {said}");
            }
            assert_eq!(most > 6, said.ends_with("after\n"), "{most}: {said}");
        }
    }

    /// What both printed, by the pieces in which it came.
    fn printed(most: usize, pieces: &[(Of, &str)]) -> (Tail, Tail) {
        let printed = Printed::new(most);
        for (of, piece) in pieces {
            printed.read(piece.as_bytes(), *of);
        }
        printed.taken()
    }

    #[test]
    fn a_line_is_not_torn_by_a_line_of_the_other_pipe() {
        let (both, output) = printed(
            1000,
            &[
                (Of::Output, "before\nkey first-half"),
                (Of::Errors, "a warning\n"),
                (Of::Output, "-second-half\nafter\n"),
            ],
        );
        assert_eq!(
            both.text(),
            "before\na warning\nkey first-half-second-half\nafter\n"
        );
        assert_eq!(output.text(), "before\nkey first-half-second-half\nafter\n");
        assert!(!both.cut() && !output.cut());
    }

    #[test]
    fn a_last_line_without_an_end_is_there_and_joins_no_other() {
        let (both, _) = printed(
            1000,
            &[(Of::Output, "a value"), (Of::Errors, "one\nwhy it failed")],
        );
        assert_eq!(both.text(), "one\na value\nwhy it failed");
        assert!(!both.cut(), "the end that was put in is counted");
    }

    /// A line longer than what is kept is held by its last bytes alone, and gives nothing: neither its
    /// end by itself, nor a line before the gap as if it stood beside what follows.
    #[test]
    fn a_line_longer_than_what_is_kept_gives_nothing_of_itself() {
        let long = "x".repeat(50);
        let (both, output) = printed(
            20,
            &[
                (Of::Output, "before\n"),
                (Of::Output, &long),
                (Of::Errors, "warned\n"),
                (Of::Output, "end\nafter\n"),
            ],
        );
        for tail in [&both, &output] {
            assert_eq!(tail.text(), "after\n");
            assert!(tail.cut());
        }
        assert_eq!(both.of, 7 + 50 + 7 + 10);
        assert_eq!(output.of, 7 + 50 + 10);
    }

    #[test]
    fn a_log_gets_no_word_of_what_was_printed() {
        let tail = Tail {
            bytes: b"a value".to_vec(),
            of: 9,
        };
        assert_eq!(format!("{tail:?}"), "Tail { bytes: 7, of: 9 }");
    }
}
