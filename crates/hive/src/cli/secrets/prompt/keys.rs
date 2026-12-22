//! The keys of a terminal as the one line of the prompt ([`Line`]): the keys that edit the line, the
//! line end, and what came after it. And the reading of them ([`read_line`]), which is the same on
//! each system: a terminal ([`Terminal`]) gives its keys as they come, as UTF-8.
//!
//! A line end is a carriage return or a line feed, as a terminal gives for Enter and as a paste
//! holds between its lines.
//!
//! A terminal that has the bracketed paste puts [`PASTED`] before the text of a paste and
//! [`PASTE_ENDS`] after it, where the program asked for it. So the line knows that a paste goes on
//! after its first line end, however long the rest of it is on its way, and the two marks are no
//! part of a value. What carries the keys can lose a part of a mark that comes in pieces, as the
//! pseudo-console of Windows does, and the rest of that mark then stands in the line as a text. So
//! a mark that ends a paste where none is open, or begins one where one is, says that a mark was
//! lost, and the line is refused. Where both marks of a paste are cut nothing says it.
//!
//! What is told of the line is its length and what came beside it, never a byte of it.

use std::io;
use std::time::Duration;

use super::{Came, LOOK, PASTE, QUIET};

/// What a terminal writes before the text of a paste.
pub(super) const PASTED: [u8; 6] = *b"\x1b[200~";

/// What it writes after it.
pub(super) const PASTE_ENDS: [u8; 6] = *b"\x1b[201~";

/// The bytes that edit the line, as the settings of the terminal name them, and `None` where they
/// name none. A pasted byte is text, whatever its key does. Every other control character that is
/// typed, but the tab, is a key that types no text, and the line is then no value: nobody sees what
/// the key gave, and where the terminal marks no paste nothing tells it from a pasted character.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Edits {
    /// Takes the last character away.
    pub(super) erase: Option<u8>,
    /// Take the last word away, and the blanks after it.
    pub(super) erase_word: [Option<u8>; 2],
    /// Takes the whole line away.
    pub(super) kill: Option<u8>,
    /// Ends an empty line. After a text it is a key that types no text.
    pub(super) end: Option<u8>,
    /// Whether a character is one of UTF-8, of one to four bytes, and not one byte.
    pub(super) utf8: bool,
}

/// How long the prompt waits for the next key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Wait {
    /// Until it comes: the line has not ended.
    Key,
    /// Not at all: the prompt shall end, and what came until now is still to be looked at, since a
    /// paste may have begun in it.
    Now,
    /// A look that a person who pressed Enter does not notice, for what waits after the line end.
    Look,
    /// Until nothing comes for a while: more came after the line end, and all of it is taken away.
    Quiet,
    /// Until the end of the paste, however late a piece of it is within a bound.
    Paste,
}

impl Wait {
    /// The most that the next key takes to come, and `None` where nothing bounds it.
    fn most(self) -> Option<Duration> {
        match self {
            Self::Key => None,
            Self::Now => Some(Duration::ZERO),
            Self::Look => Some(LOOK),
            Self::Quiet => Some(QUIET),
            Self::Paste => Some(PASTE),
        }
    }
}

/// What a terminal gave within a wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Given {
    /// Keys, which it handed on.
    Keys,
    /// Nothing.
    Nothing,
    /// The end of what it gives: the terminal is gone.
    End,
    /// The word that the prompt shall end: a signal, or an event of the console.
    Stop,
}

/// A terminal that gives each key as it comes and echoes none.
pub(super) trait Terminal {
    /// Waits for keys, at most `most`, and hands those that came on to `keys`.
    fn give(&mut self, most: Option<Duration>, keys: &mut dyn FnMut(&[u8])) -> io::Result<Given>;

    /// The line ended: moves to a line of its own what comes after the prompt.
    fn line_ended(&mut self);
}

/// Reads one line and what comes after it, as the module doc of the prompt says. A prompt that shall
/// end takes the rest of an open paste away first, and what comes after a line that ended, and then
/// fails as interrupted.
pub(super) fn read_line(terminal: &mut impl Terminal, line: &mut Line<'_>) -> io::Result<()> {
    let mut stopped = false;
    loop {
        let wait = match line.wait() {
            Wait::Key if stopped && line.pasting => Wait::Paste,
            Wait::Key if stopped => Wait::Now,
            wait => wait,
        };
        let mut ended = false;
        let given = terminal.give(wait.most(), &mut |keys| ended |= line.take(keys))?;
        if ended {
            terminal.line_ended();
        }
        match given {
            Given::Keys => {}
            Given::Stop => stopped = true,
            Given::Nothing | Given::End if stopped => {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Given::Nothing | Given::End => return Ok(()),
        }
    }
}

/// The line as its bytes come.
pub(super) struct Line<'b> {
    buffer: &'b mut [u8],
    edits: Edits,
    came: Came,
    pasting: bool,
    /// The beginning of a mark of a paste that may still become one, and its length.
    held: ([u8; PASTED.len()], usize),
}

impl<'b> Line<'b> {
    /// An empty line in `buffer`.
    pub(super) fn new(buffer: &'b mut [u8], edits: Edits) -> Self {
        Self {
            buffer,
            edits,
            came: Came::default(),
            pasting: false,
            held: ([0; PASTED.len()], 0),
        }
    }

    /// How long to wait for the next piece.
    pub(super) fn wait(&self) -> Wait {
        match (self.came.ended, self.pasting, self.came.more) {
            (false, _, _) => Wait::Key,
            (true, true, _) => Wait::Paste,
            (true, false, true) => Wait::Quiet,
            (true, false, false) => Wait::Look,
        }
    }

    /// Takes the next `piece`, and says whether the line ended in it.
    pub(super) fn take(&mut self, piece: &[u8]) -> bool {
        let before = self.came.ended;
        for &byte in piece {
            self.take_one(byte);
        }
        self.came.ended && !before
    }

    /// What came, once nothing more does.
    pub(super) fn came(mut self) -> Came {
        self.let_go();
        self.came.cut |= self.pasting;
        self.came
    }

    /// Takes one byte, which is held back while it may be of a mark of a paste.
    fn take_one(&mut self, byte: u8) {
        let (held, count) = &mut self.held;
        let goes_on =
            |mark: &[u8; PASTED.len()]| mark[..*count] == held[..*count] && mark[*count] == byte;
        if goes_on(&PASTED) || goes_on(&PASTE_ENDS) {
            held[*count] = byte;
            *count += 1;
            if *count == PASTED.len() {
                let begins = *held == PASTED;
                // The mark before this one was lost, and what is left of it stands in the line.
                self.came.cut |= begins == self.pasting;
                self.pasting = begins;
                *count = 0;
            }
            return;
        }
        if *count == 0 {
            self.key(byte);
        } else {
            // What was held back is no mark, and this byte may begin one.
            self.let_go();
            self.take_one(byte);
        }
    }

    /// Takes the bytes that were held back as keys.
    fn let_go(&mut self) {
        let (held, count) = self.held;
        self.held = ([0; PASTED.len()], 0);
        for &byte in &held[..count] {
            self.key(byte);
        }
    }

    /// Takes one key.
    fn key(&mut self, byte: u8) {
        let line_end = byte == b'\n' || byte == b'\r';
        if self.came.ended {
            // A line end after the line is no line of a value: a copy of a whole line can end
            // with two, and Enter can be pressed twice.
            self.came.more |= !line_end;
            return;
        }
        if line_end {
            self.came.ended = true;
            return;
        }
        if self.pasting {
            return self.text(byte);
        }
        let key = Some(byte);
        if key == self.edits.erase {
            self.erase();
        } else if self.edits.erase_word.contains(&key) {
            self.erase_word();
        } else if key == self.edits.kill {
            self.came.filled = 0;
            self.came.long = false;
            self.came.unknown = false;
            self.came.cut = false;
        } else if key == self.edits.end && self.came.filled == 0 {
            self.came.ended = true;
        } else if byte.is_ascii_control() && byte != b'\t' {
            // A key with Ctrl that edits nothing, an arrow, or another key that types no text. The
            // bytes after an escape say which, and the line is refused whatever they are.
            self.came.unknown = true;
        } else {
            self.text(byte);
        }
    }

    /// Adds one byte to the line, or says that the line is too long.
    fn text(&mut self, byte: u8) {
        match self.buffer.get_mut(self.came.filled) {
            Some(place) => {
                *place = byte;
                self.came.filled += 1;
            }
            None => self.came.long = true,
        }
    }

    /// Takes the last character away. A line that is too long stays so until it is taken away
    /// whole, as the buffer does not hold its end.
    fn erase(&mut self) {
        while self.came.filled > 0 {
            self.came.filled -= 1;
            // The bytes of a character of UTF-8 after its first begin with the bits 10.
            if !self.edits.utf8 || self.buffer[self.came.filled] & 0xc0 != 0x80 {
                return;
            }
        }
    }

    /// Takes the last word away, and the blanks after it.
    fn erase_word(&mut self) {
        let line = &self.buffer[..self.came.filled];
        let word = line.trim_ascii_end();
        self.came.filled = word
            .iter()
            .rposition(u8::is_ascii_whitespace)
            .map_or(0, |blank| blank + 1);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The keys of a terminal as Linux and macOS set them.
    const EDITS: Edits = Edits {
        erase: Some(0x7f),
        erase_word: [Some(0x17), None],
        kill: Some(0x15),
        end: Some(0x04),
        utf8: true,
    };

    /// The line of `pieces` in a buffer of `room` bytes: its text, what came, and how long the
    /// prompt waits after each piece.
    fn read(room: usize, pieces: &[&[u8]]) -> (Vec<u8>, Came, Vec<Wait>) {
        let mut buffer = vec![0; room];
        let mut line = Line::new(&mut buffer, EDITS);
        let mut waits = Vec::new();
        for piece in pieces {
            line.take(piece);
            waits.push(line.wait());
        }
        let came = line.came();
        buffer.truncate(came.filled);
        (buffer, came, waits)
    }

    /// The text of the line of `bytes`, which nothing came after.
    fn alone(bytes: &[u8]) -> Vec<u8> {
        let (text, came, _) = read(64, &[bytes]);
        let whole = Came {
            filled: text.len(),
            ended: true,
            ..Came::default()
        };
        assert_eq!(came, whole);
        text
    }

    /// A terminal of a test, which gives what it was told to, in its order.
    struct Script<'s> {
        gives: std::slice::Iter<'s, (Given, &'s [u8])>,
        /// The most that each wait was bounded by.
        waits: Vec<Option<Duration>>,
        /// How often the line ended.
        ended: usize,
    }

    impl Terminal for Script<'_> {
        fn give(
            &mut self,
            most: Option<Duration>,
            keys: &mut dyn FnMut(&[u8]),
        ) -> io::Result<Given> {
            self.waits.push(most);
            let (given, piece) = self.gives.next().expect("the prompt asks for no more");
            keys(piece);
            Ok(*given)
        }

        fn line_ended(&mut self) {
            self.ended += 1;
        }
    }

    /// The prompt over a terminal that gives `gives`: whether it read, what came, and the terminal
    /// after it, which gave all of it.
    fn prompted<'s>(gives: &'s [(Given, &'s [u8])]) -> (io::Result<()>, Came, Script<'s>) {
        let mut buffer = [0; 64];
        let mut line = Line::new(&mut buffer, EDITS);
        let mut script = Script {
            gives: gives.iter(),
            waits: Vec::new(),
            ended: 0,
        };
        let read = read_line(&mut script, &mut line);
        assert_eq!(script.gives.len(), 0, "the prompt took all of it away");
        (read, line.came(), script)
    }

    /// A terminal that is gone before the line end gives no line, whatever was typed: on macOS its
    /// read gives nothing and no error.
    #[test]
    fn the_end_of_the_terminal_before_the_line_end_is_no_line() {
        for gives in [
            &[(Given::Keys, &b"half"[..]), (Given::End, b"")][..],
            &[(Given::Keys, b"\x1b[200~half"), (Given::End, b"")],
            &[(Given::End, b"")],
        ] {
            let (read, came, script) = prompted(gives);
            read.expect("the end is no error of the terminal");
            assert!(!came.ended, "{gives:?} gave {came:?}");
            assert_eq!(script.ended, 0);
        }
        let (read, came, script) = prompted(&[(Given::Keys, b"whole\r"), (Given::Nothing, b"")]);
        read.expect("the line reads");
        assert!(came.ended && !came.more, "{came:?}");
        assert_eq!((came.filled, script.ended), (5, 1));
        assert_eq!(script.waits, [None, Some(LOOK)]);
    }

    /// A prompt that shall end takes what waits already, and fails. Where a paste is open, also one
    /// that began in what waited, it takes the rest of the paste away first, as far as its mark or
    /// as long as a piece of it takes at most.
    #[test]
    fn a_prompt_that_shall_end_takes_the_rest_of_an_open_paste_away_first() {
        let stop = (Given::Stop, &b""[..]);
        let nothing = (Given::Nothing, &b""[..]);
        let begins = (Given::Keys, &b"\x1b[200~half"[..]);
        let ends = (Given::Keys, &b" of it\x1b[201~"[..]);
        let (now, paste) = (Some(Duration::ZERO), Some(PASTE));
        for (gives, waits) in [
            (
                &[(Given::Keys, &b"half"[..]), stop, nothing][..],
                &[None, None, now][..],
            ),
            (&[begins, stop, nothing], &[None, None, paste]),
            (&[begins, stop, ends, nothing], &[None, None, paste, now]),
            (
                &[stop, begins, stop, ends, nothing],
                &[None, now, paste, paste, now],
            ),
            (
                &[
                    begins,
                    stop,
                    (Given::Keys, b" of it\nand"),
                    (Given::Keys, b" more\x1b[201~"),
                    nothing,
                ],
                &[None, None, paste, paste, Some(QUIET)],
            ),
        ] {
            let (read, _, script) = prompted(gives);
            let error = read.expect_err("a prompt that shall end gives no line");
            assert_eq!(error.kind(), io::ErrorKind::Interrupted);
            assert_eq!(script.waits, waits, "{gives:?}");
        }
    }

    #[test]
    fn a_line_and_its_end_are_the_line_with_nothing_after_it() {
        let (text, came, waits) = read(64, &[b"plum", b" jam", b"\n"]);
        assert_eq!(text, b"plum jam");
        assert!(came.ended && !came.long && !came.more, "{came:?}");
        assert_eq!(waits, [Wait::Key, Wait::Key, Wait::Look]);
        assert_eq!(alone(b"plum\r"), b"plum");
        assert_eq!(alone(b"\n"), b"");
        // Line ends alone after the line are no line of a value.
        assert_eq!(alone(b"plum\r\n\n"), b"plum");
    }

    #[test]
    fn a_text_after_the_line_end_is_more() {
        for (piece, wait) in [
            (&b"plum\npear"[..], Wait::Quiet),
            (b"plum\n\npear\n", Wait::Quiet),
            (b"\npear", Wait::Quiet),
            // The key Escape is held back, as it may begin a mark, and is more all the same.
            (b"plum\n\x1b", Wait::Look),
        ] {
            let (_, came, waits) = read(64, &[piece]);
            assert!(came.more, "{piece:?} gave {came:?}");
            assert_eq!(waits, [wait], "{piece:?}");
        }
    }

    #[test]
    fn a_paste_of_one_line_is_its_text_without_the_marks() {
        assert_eq!(alone(b"\x1b[200~plum\x1b[201~\n"), b"plum");
        assert_eq!(alone(b"\x1b[200~plum\n\x1b[201~"), b"plum");
        assert_eq!(
            alone(b"a\x1b[200~b\x1b[201~c\x1b[200~d\x1b[201~\n"),
            b"abcd"
        );
        // A key after the paste edits the text, and not the mark.
        assert_eq!(alone(b"\x1b[200~plums\x1b[201~\x7f\n"), b"plum");
        // In the paste it is text.
        assert_eq!(alone(b"\x1b[200~pl\x15um\x1b[201~\n"), b"pl\x15um");
    }

    #[test]
    fn a_paste_that_goes_on_after_the_line_end_is_more_and_is_waited_for() {
        let (text, came, waits) =
            read(64, &[b"\x1b[20", b"0~plum\n", b"", b"pear\n", b"\x1b[201~"]);
        assert_eq!(text, b"plum");
        assert!(came.more, "{came:?}");
        assert_eq!(
            waits,
            [
                Wait::Key,
                Wait::Paste,
                Wait::Paste,
                Wait::Paste,
                Wait::Quiet
            ]
        );
        // A paste whose end never came may have had more.
        let (_, came, _) = read(64, &[b"\x1b[200~plum\n"]);
        assert!(came.cut && !came.more, "{came:?}");
    }

    /// A mark of which a part was lost leaves the rest in the line, which is then no value, until
    /// it is taken away whole.
    #[test]
    fn a_paste_that_lost_a_part_of_a_mark_is_cut_until_the_line_is_taken_away() {
        for keys in [
            // The first mark, before and after the line end.
            &b"0~plum\x1b[201~\n"[..],
            b"0~plum\n\x1b[201~",
            // The second mark, at the end and before another paste.
            b"\x1b[200~plum1~\n",
            b"\x1b[200~plum1~\x1b[200~jam\x1b[201~\n",
        ] {
            let (_, came, _) = read(64, &[keys]);
            assert!(came.cut && came.ended, "{keys:?} gave {came:?}");
        }
        assert_eq!(alone(b"0~plum\x1b[201~\x15pear\n"), b"pear");
    }

    #[test]
    fn the_keys_of_the_terminal_edit_the_line() {
        assert_eq!(alone(b"plums\x7f\n"), b"plum");
        assert_eq!(alone("plum\u{e9}\u{1f351}\x7f\x7f\n".as_bytes()), b"plum");
        assert_eq!(alone(b"\x7fplum\n"), b"plum");
        assert_eq!(alone(b"plum jam  \x17\n"), b"plum ");
        assert_eq!(alone(b"plum\x17jam\n"), b"jam");
        assert_eq!(alone(b"pear\x15plum\n"), b"plum");
        assert_eq!(alone(b"\x04"), b"");
        // A tab stands for a blank, and shows what the person meant.
        assert_eq!(alone(b"plum\tjam\n"), b"plum\tjam");
        // In a marked paste every character is text.
        assert_eq!(
            alone(b"\x1b[200~pl\x1b[A\x1au\x11\x13m\x01\x16\x04\x7f\t\x1b[201~\n"),
            b"pl\x1b[A\x1au\x11\x13m\x01\x16\x04\x7f\t"
        );
    }

    /// An arrow, a key with Ctrl that edits nothing, and any other key that types no character make
    /// the line one that the prompt does not know, until the line is taken away whole.
    #[test]
    fn a_key_that_types_no_character_is_unknown_until_the_line_is_taken_away() {
        for keys in [
            &b"pl\x1b[Aum\n"[..],
            b"plum\x1bOH\n",
            b"\x1b\n",
            b"pl\x1b\x1b[200~um\x1b[201~\n",
        ] {
            let (_, came, _) = read(64, &[keys]);
            assert!(came.unknown && came.ended, "{keys:?} gave {came:?}");
        }
        // Every control character that edits nothing, whatever its key does elsewhere: Ctrl-V, which
        // pastes, the keys that hold the output of a program, and the one that suspends it.
        let known = b"\t\n\r\x15\x17\x7f";
        for byte in (0..0x80).filter(|byte: &u8| byte.is_ascii_control() && !known.contains(byte)) {
            let (_, came, _) = read(64, &[&[b'a', byte, b'\n']]);
            assert!(came.unknown && came.ended, "{byte:#x} gave {came:?}");
        }
        // A line end after such a key ends the line, and is no text of it.
        let (text, came, _) = read(64, &[b"\x16\n\n"]);
        assert!(came.unknown && came.ended, "{came:?}");
        assert_eq!(text, b"");
        assert_eq!(alone(b"pl\x1b[Aum\x15pear\n"), b"pear");
    }

    #[test]
    fn a_line_longer_than_the_buffer_is_long_until_it_is_taken_away() {
        let (text, came, _) = read(4, &[b"plum\n"]);
        assert_eq!((text, came.long), (b"plum".to_vec(), false));
        let (_, came, waits) = read(4, &[b"plums", b"\n"]);
        assert!(came.long && !came.more, "{came:?}");
        assert_eq!(waits, [Wait::Key, Wait::Look]);
        let (_, came, _) = read(4, &[b"plums\x7f\n"]);
        assert!(came.long, "{came:?}");
        let (text, came, _) = read(4, &[b"plums\x15pear\n"]);
        assert_eq!((text, came.long), (b"pear".to_vec(), false));
    }

    proptest! {
        /// A pasted text whose first mark lost its beginning, at each place of the mark, is never a
        /// line with nothing beside it, whatever the text is and in whatever pieces it comes.
        #[test]
        fn a_paste_without_the_beginning_of_its_first_mark_is_cut(
            lost in 1..=PASTED.len(),
            text in "[ -~\t\u{e9}\u{1f351}]{0,24}",
            size in 1_usize..8,
        ) {
            let bytes = [&PASTED[lost..], text.as_bytes(), &PASTE_ENDS, b"\n"].concat();
            let pieces: Vec<&[u8]> = bytes.chunks(size).collect();
            let (_, came, _) = read(64, &pieces);
            prop_assert!(came.cut && came.ended, "{:?}", came);
        }

        /// The pieces in which the bytes come change nothing.
        #[test]
        fn the_pieces_change_nothing(
            parts in proptest::collection::vec(
                prop_oneof![
                    Just(&PASTED[..]),
                    Just(&PASTE_ENDS[..]),
                    Just(&b"\x1b[20"[..]),
                    Just(&b"\n"[..]),
                    Just(&b"\x7f"[..]),
                    Just(&b"plum "[..]),
                ],
                0..12,
            ),
            size in 1_usize..8,
        ) {
            let bytes = parts.concat();
            let pieces: Vec<&[u8]> = bytes.chunks(size).collect();
            let (text, came, _) = read(16, &[&bytes]);
            let (in_pieces, came_in_pieces, _) = read(16, &pieces);
            prop_assert_eq!(text, in_pieces);
            prop_assert_eq!(came, came_in_pieces);
        }
    }
}
