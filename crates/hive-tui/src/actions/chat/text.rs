//! The words in the field while they are typed: a text of several lines with a cursor in it.
//!
//! The cursor stands before a whole letter as the terminal draws it (a grapheme), so a key never goes into
//! the middle of a wide letter or of one with a mark on it, and Backspace takes such a letter whole. What is
//! held is what is sent: nothing is left out and nothing is changed but the ends of lines, which are LF.
//! What is drawn is text alone ([`plain`]): a character that would move the terminal, or that it does not
//! show, stands as its escape.

use core::ops::ControlFlow;

use crate::draw::layout::{graphemes, most_width_of};
use crate::page::needs::plain;
use crate::view::keys::Key;

/// The most bytes that the field holds. A paste that would go past it is not taken.
pub const HOLDS_MOST: usize = 256 * 1024;

/// The blanks in which a tab is drawn.
const TAB: &str = "    ";

/// A text with a cursor.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Text {
    text: String,
    /// The byte before which the cursor stands: the start of a letter, or the end of the text.
    at: usize,
    /// The column to which the arrows up and down go back after a short row.
    column: Option<u16>,
}

/// A row of the text as it is drawn at a width.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// What stands before the cursor, or the whole row where the cursor is on another.
    pub before: String,
    /// The letter on which the cursor stands, a blank at the end of the row. `None` on every other row.
    pub cursor: Option<String>,
    /// What stands after it.
    pub after: String,
}

/// Where a row stands in the text: its first byte and the one after its last, without the end of its line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Span {
    start: usize,
    end: usize,
}

/// The letters of a text, each with the byte at which it starts.
fn letters(text: &str) -> Vec<(usize, &str)> {
    let mut letters = Vec::new();
    graphemes(text, |at, letter, _| {
        letters.push((at, &text[at..at + letter.len()]));
        ControlFlow::Continue(())
    });
    letters
}

/// A letter as it is drawn.
fn drawn(letter: &str) -> String {
    if letter == "\t" {
        TAB.to_owned()
    } else {
        plain(letter)
    }
}

impl Text {
    /// The words.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether nothing stands in it but blanks and ends of lines.
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Whether nothing at all stands in it.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Takes the words out and leaves nothing.
    pub fn take(&mut self) -> String {
        (self.at, self.column) = (0, None);
        core::mem::take(&mut self.text)
    }

    /// Puts `words` where the cursor stands, with the cursor after them, or gives `false` where the text would
    /// hold too much, and takes none of them.
    pub fn insert(&mut self, words: &str) -> bool {
        let words = words.replace("\r\n", "\n").replace('\r', "\n");
        if self.text.len() + words.len() > HOLDS_MOST {
            return false;
        }
        self.text.insert_str(self.at, &words);
        self.goes(self.at + words.len());
        true
    }

    /// Puts `words` before all that stands there, on lines of their own, with the cursor at the end of all.
    pub fn put_before(&mut self, words: &str) {
        let gap = if self.text.is_empty() { "" } else { "\n" };
        self.text = format!("{words}{gap}{}", self.text);
        self.goes(self.text.len());
    }

    /// Puts the cursor at the byte `at`, or at the start of the letter that this byte is in, as where a mark
    /// joined the letter before it.
    fn goes(&mut self, at: usize) {
        self.column = None;
        self.at = if at >= self.text.len() {
            self.text.len()
        } else {
            // Only the line is read, since no letter goes over the end of one.
            let line = self.text[..at].rfind('\n').map_or(0, |end| end + 1);
            let next = letters(&self.text[line..])
                .into_iter()
                .map(|(start, _)| line + start)
                .find(|start| *start >= at);
            next.unwrap_or(self.text.len())
        };
    }

    /// The start of the letter before the cursor.
    fn letter_before(&self) -> Option<usize> {
        let line = self.text[..self.at].rfind('\n').map_or(0, |end| end + 1);
        if line == self.at {
            return self.at.checked_sub(1);
        }
        letters(&self.text[line..self.at])
            .last()
            .map(|(start, _)| line + start)
    }

    /// The end of the letter after the cursor.
    fn letter_after(&self) -> Option<usize> {
        let rest = &self.text[self.at..];
        let line = rest.find('\n').map_or(rest.len(), |end| end + 1);
        letters(&rest[..line])
            .first()
            .map(|(_, letter)| self.at + letter.len())
    }

    /// Takes away what stands from `from` to `to`.
    fn cuts(&mut self, from: usize, to: usize) -> bool {
        if from >= to {
            return false;
        }
        self.text.replace_range(from..to, "");
        self.goes(from);
        true
    }

    /// Takes away the letter before the cursor. Whether there was one.
    pub fn backspace(&mut self) -> bool {
        self.letter_before()
            .is_some_and(|from| self.cuts(from, self.at))
    }

    /// Takes away the letter on which the cursor stands. Whether there was one.
    pub fn delete(&mut self) -> bool {
        self.letter_after().is_some_and(|to| self.cuts(self.at, to))
    }

    /// Takes away the word before the cursor, with the blanks after it. Whether there was anything.
    pub fn cut_word(&mut self) -> bool {
        let before = &self.text[..self.at];
        let kept = before.trim_end();
        let from = match kept.rfind(char::is_whitespace) {
            Some(at) => at + kept[at..].chars().next().map_or(1, char::len_utf8),
            None => 0,
        };
        self.cuts(from, self.at)
    }

    /// Takes away what stands before the cursor on its line, or the end of the line before it where nothing
    /// does. Whether there was anything.
    pub fn cut_line(&mut self) -> bool {
        let line = self.text[..self.at].rfind('\n').map_or(0, |end| end + 1);
        let from = if line == self.at {
            line.saturating_sub(1)
        } else {
            line
        };
        self.cuts(from, self.at)
    }

    /// Puts the cursor at the end of the text.
    pub fn go_to_end(&mut self) {
        self.goes(self.text.len());
    }

    /// What a key of an editor does: a letter goes in, and the others take away or move the cursor within
    /// its line. `None` for a key that is none of an editor or that goes from row to row, else whether
    /// anything changed.
    pub fn edits(&mut self, key: Key) -> Option<bool> {
        Some(match key {
            Key::Char(letter) => self.insert(letter.encode_utf8(&mut [0; 4])),
            Key::Space => self.insert(" "),
            // A terminal gives Enter with a key held in one of these ways, or not at all.
            Key::Line | Key::Ctrl('j') => self.insert("\n"),
            Key::Backspace | Key::Ctrl('h') => self.backspace(),
            Key::Delete => self.delete(),
            Key::Ctrl('w') => self.cut_word(),
            Key::Ctrl('u') => self.cut_line(),
            Key::Left => self.step(false),
            Key::Right => self.step(true),
            Key::Home | Key::Ctrl('a') => self.to_line(false),
            Key::End | Key::Ctrl('e') => self.to_line(true),
            _ => return None,
        })
    }

    /// Moves the cursor by a letter. Whether it moved.
    pub fn step(&mut self, on: bool) -> bool {
        let to = if on {
            self.letter_after()
        } else {
            self.letter_before()
        };
        to.is_some_and(|to| self.moved(to))
    }

    fn moved(&mut self, to: usize) -> bool {
        let moved = to != self.at;
        (self.at, self.column) = (to, None);
        moved
    }

    /// Moves the cursor to the start or to the end of its line. Whether it moved.
    pub fn to_line(&mut self, end: bool) -> bool {
        let to = if end {
            let rest = &self.text[self.at..];
            self.at + rest.find('\n').unwrap_or(rest.len())
        } else {
            self.text[..self.at].rfind('\n').map_or(0, |end| end + 1)
        };
        self.moved(to)
    }

    /// Moves the cursor by a row of this width, up or down. Whether it moved: it does not from the first row
    /// up, and from the last one down.
    pub fn go(&mut self, down: bool, width: u16) -> bool {
        let spans = self.spans(width);
        let row = self.row_of(&spans);
        let to = if down {
            row.checked_add(1).filter(|to| *to < spans.len())
        } else {
            row.checked_sub(1)
        };
        let (Some(span), Some(to)) = (spans.get(row), to.and_then(|to| spans.get(to))) else {
            return false;
        };
        let column = self
            .column
            .unwrap_or_else(|| wide(&self.text[span.start..self.at]));
        // The last letter that starts within the column. A row that goes on in the next one has no place after
        // its last letter: that is the start of the next.
        let goes_on = spans.iter().any(|next| next.start == to.end && next != to);
        let mut at = to.start;
        let mut used: u16 = 0;
        for (start, letter) in letters(&self.text[to.start..to.end]) {
            let after = to.start + start + letter.len();
            used = used.saturating_add(most_width_of(&drawn(letter)));
            if used > column || (goes_on && after == to.end) {
                break;
            }
            at = after;
        }
        (self.at, self.column) = (at, Some(column));
        true
    }

    /// The rows at `width` columns, of which the last is kept for a cursor at the end of a row. A row breaks
    /// after the last blank that has room, and a word that is wider than the row breaks inside itself.
    fn spans(&self, width: u16) -> Vec<Span> {
        let room = width.saturating_sub(1).max(1);
        let mut spans = Vec::new();
        let mut line = 0;
        for part in self.text.split('\n') {
            let mut start = line;
            let mut used: u16 = 0;
            // The byte after the last blank of the row, and the columns up to it.
            let mut blank: Option<(usize, u16)> = None;
            for (at, letter) in letters(part) {
                let at = line + at;
                let takes = most_width_of(&drawn(letter));
                // What stands after the blank may leave no room for the letter either.
                while used.saturating_add(takes) > room && at > start {
                    let (end, before) = blank.take().unwrap_or((at, used));
                    spans.push(Span { start, end });
                    start = end;
                    used -= before;
                }
                used = used.saturating_add(takes);
                if letter == " " || letter == "\t" {
                    blank = Some((at + letter.len(), used));
                }
            }
            let end = line + part.len();
            spans.push(Span { start, end });
            line = end + 1;
        }
        spans
    }

    /// The row on which the cursor stands.
    fn row_of(&self, spans: &[Span]) -> usize {
        // Where a row ends and the next starts at one byte, the cursor stands on the next.
        spans
            .iter()
            .rposition(|span| span.start <= self.at)
            .unwrap_or(0)
    }

    /// The rows at a width that are in sight in a window of `most` rows, with the one of the cursor among them,
    /// and how many stand above and below it.
    pub fn rows(&self, width: u16, most: usize) -> (Vec<Row>, usize, usize) {
        let spans = self.spans(width);
        let on = self.row_of(&spans);
        let most = most.max(1);
        // The end of the text is what the person looks at, so the window ends with it where it can.
        let last_top = spans.len().saturating_sub(most);
        let top = last_top.min(on);
        let shown = &spans[top..spans.len().min(top + most)];
        let rows = shown.iter().enumerate().map(|(row, span)| {
            let words = &self.text[span.start..span.end];
            if top + row != on {
                return Row {
                    before: all_drawn(words),
                    cursor: None,
                    after: String::new(),
                };
            }
            let (before, rest) = words.split_at(self.at - span.start);
            let letter = letters(rest).first().map_or("", |(_, letter)| *letter);
            Row {
                before: all_drawn(before),
                cursor: Some(if letter.is_empty() {
                    " ".to_owned()
                } else {
                    drawn(letter)
                }),
                after: all_drawn(&rest[letter.len()..]),
            }
        });
        (rows.collect(), top, spans.len() - top - shown.len())
    }
}

/// The columns that a text takes as it is drawn.
fn wide(text: &str) -> u16 {
    letters(text)
        .iter()
        .map(|(_, letter)| most_width_of(&drawn(letter)))
        .fold(0, u16::saturating_add)
}

/// A text of one line as it is drawn.
pub fn all_drawn(text: &str) -> String {
    letters(text)
        .iter()
        .map(|(_, letter)| drawn(letter))
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn typed(words: &str) -> Text {
        let mut text = Text::default();
        assert!(text.insert(words));
        text
    }

    /// The rows as they are drawn, with the cursor between brackets.
    fn rows(text: &Text, width: u16, most: usize) -> Vec<String> {
        let (rows, _, _) = text.rows(width, most);
        rows.into_iter()
            .map(|row| match row.cursor {
                Some(cursor) => format!("{}[{cursor}]{}", row.before, row.after),
                None => row.before,
            })
            .collect()
    }

    #[test]
    fn backspace_takes_a_whole_letter_a_wide_one_and_one_with_a_mark_too() {
        let mut text = typed("a\u{6f22}e\u{301}\n");
        for left in ["a\u{6f22}e\u{301}", "a\u{6f22}", "a", ""] {
            assert!(text.backspace());
            assert_eq!(text.as_str(), left);
        }
        assert!(!text.backspace());
    }

    #[test]
    fn a_mark_that_is_typed_joins_its_letter_and_the_cursor_stands_after_both() {
        let mut text = typed("e");
        text.insert("x");
        text.step(false);
        // The mark goes between the two and joins the first.
        assert!(text.insert("\u{301}"));
        assert_eq!(rows(&text, 20, 3), ["e\u{301}[x]"]);
        assert!(text.step(false));
        assert_eq!(rows(&text, 20, 3), ["[e\u{301}]x"]);
        assert!(text.delete());
        assert_eq!(text.as_str(), "x");
    }

    #[test]
    fn a_paste_keeps_its_lines_with_lf_as_their_ends() {
        let text = typed("one\r\ntwo\rthree\n");
        assert_eq!(text.as_str(), "one\ntwo\nthree\n");
        assert_eq!(rows(&text, 20, 9), ["one", "two", "three", "[ ]"]);
    }

    #[test]
    fn what_would_move_a_terminal_is_drawn_as_its_escape_and_sent_as_it_is() {
        let hostile = "a\u{1b}[2J\u{202e}\tb";
        let text = typed(hostile);
        assert_eq!(rows(&text, 60, 9), ["a\\u{1b}[2J\\u{202e}    b[ ]"]);
        assert_eq!(text.as_str(), hostile);
    }

    #[test]
    fn a_long_line_breaks_after_a_blank_and_a_long_word_inside_itself() {
        let text = typed("the quick brown fox");
        assert_eq!(rows(&text, 11, 9), ["the quick ", "brown fox[ ]"]);
        let text = typed("abcdefghij");
        assert_eq!(rows(&text, 5, 9), ["abcd", "efgh", "ij[ ]"]);
        // A wide letter is never cut in two.
        let text = typed("\u{6f22}\u{6f22}\u{6f22}");
        assert_eq!(rows(&text, 4, 9), ["\u{6f22}", "\u{6f22}", "\u{6f22}[ ]"]);
    }

    #[test]
    fn the_window_keeps_the_cursor_in_sight_and_says_what_it_leaves_out() {
        let mut text = typed("1\n2\n3\n4\n5");
        assert_eq!(rows(&text, 9, 2), ["4", "5[ ]"]);
        assert_eq!((text.rows(9, 2).1, text.rows(9, 2).2), (3, 0));
        for _ in 0..4 {
            assert!(text.go(false, 9));
        }
        assert_eq!(rows(&text, 9, 2), ["1[ ]", "2"]);
        assert_eq!((text.rows(9, 2).1, text.rows(9, 2).2), (0, 3));
        assert!(!text.go(false, 9), "there is no row above the first");
    }

    #[test]
    fn up_and_down_go_back_to_their_column_after_a_short_row() {
        let mut text = typed("abcdef\nx\nabcdef");
        text.step(false);
        text.go(false, 20);
        assert_eq!(rows(&text, 20, 9)[1], "x[ ]");
        text.go(false, 20);
        assert_eq!(rows(&text, 20, 9)[0], "abcde[f]");
    }

    #[test]
    fn a_word_and_a_line_are_taken_away_before_the_cursor() {
        let mut text = typed("one\ntwo three  ");
        assert!(text.cut_word());
        assert_eq!(text.as_str(), "one\ntwo ");
        assert!(text.cut_line());
        assert_eq!(text.as_str(), "one\n");
        assert!(text.cut_line());
        assert_eq!(text.as_str(), "one");
    }

    #[test]
    fn a_paste_past_the_most_is_not_taken_at_all() {
        let mut text = typed("here");
        assert!(!text.insert(&"x".repeat(HOLDS_MOST)));
        assert_eq!(text.as_str(), "here");
    }

    #[test]
    fn words_that_come_back_stand_before_those_that_are_there() {
        let mut text = typed("new");
        text.put_before("old");
        assert_eq!(text.as_str(), "old\nnew");
        let mut text = Text::default();
        text.put_before("old");
        assert_eq!(text.as_str(), "old");
    }

    /// Letters of each width, marks, joiners, ends of lines and what a terminal acts on.
    fn anything() -> impl Strategy<Value = String> {
        let letters = vec![
            'a',
            ' ',
            '\n',
            '\t',
            '\r',
            '\u{1b}',
            '\u{6f22}',
            '\u{301}',
            '\u{200d}',
            '\u{1f469}',
            '\u{1f3fd}',
            '\u{fe0f}',
            '\u{430}',
            '\u{202e}',
        ];
        proptest::collection::vec(proptest::sample::select(letters), 0..40)
            .prop_map(|letters| letters.into_iter().collect())
    }

    proptest! {
        #[test]
        fn no_key_breaks_a_letter_and_no_row_is_wider_than_its_room(
            words in anything(),
            more in anything(),
            keys in proptest::collection::vec(0..11_u8, 0..40),
            width in 9..30_u16,
        ) {
            let mut text = typed(&words);
            for key in keys {
                match key {
                    0 => { text.step(false); }
                    1 => { text.step(true); }
                    2 => { text.go(false, width); }
                    3 => { text.go(true, width); }
                    4 => { text.backspace(); }
                    5 => { text.delete(); }
                    6 => { text.insert(&more); }
                    7 => { text.cut_word(); }
                    8 => { text.cut_line(); }
                    9 => { text.to_line(false); }
                    _ => { text.to_line(true); }
                }
                prop_assert!(text.text.is_char_boundary(text.at));
                let starts = letters(&text.text);
                prop_assert!(
                    text.at == text.text.len() || starts.iter().any(|(at, _)| *at == text.at),
                    "the cursor stands inside a letter: {:?}", text
                );
            }
            let (rows, above, below) = text.rows(width, 1_000);
            prop_assert_eq!((above, below), (0, 0));
            prop_assert_eq!(rows.iter().filter(|row| row.cursor.is_some()).count(), 1);
            for row in &rows {
                let cursor = row.cursor.clone().unwrap_or_default();
                let all = format!("{}{cursor}{}", row.before, row.after);
                prop_assert!(!all.chars().any(char::is_control), "{all:?}");
            }
            for span in text.spans(width) {
                let row = &text.text[span.start..span.end];
                // One letter alone may be wider than a narrow row, as one that stands as escapes.
                let alone = letters(row).len() == 1;
                prop_assert!(alone || wide(row) < width, "{row:?} at {width}");
            }
        }

        #[test]
        fn the_rows_hold_every_letter_once(words in anything(), width in 12..30_u16) {
            let text = typed(&words);
            let spans = text.spans(width);
            let mut at = 0;
            for span in &spans {
                prop_assert!(span.start == at || (span.start == at + 1 && text.text.as_bytes()[at] == b'\n'));
                at = span.end;
            }
            prop_assert_eq!(at, text.text.len());
        }
    }
}
