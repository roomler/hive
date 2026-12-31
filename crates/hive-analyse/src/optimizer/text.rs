//! The text of an instruction file: its lines, the items that they make, and what the person
//! pinned.
//!
//! The lines are ranges of the bytes of the file, so that a change of some of them leaves every
//! other byte as it was: the ends of the lines, one missing at the end of the file, a byte order
//! mark. A line ends at LF, and a CR before the LF belongs to its end.
//!
//! An **item** is what a reader takes as one rule: a paragraph, an item of a list without the items
//! below it, a row of a table. A heading, a block of code, the front matter and a comment are no
//! items.
//!
//! Which lines the person pinned is read apart from this, and more strictly ([`super::pins`]).

use std::ops::Range;

use super::pins::{Doubt, Pins, is_plain};

/// What a line is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    /// Nothing but blanks.
    Blank,
    /// A line of the front matter, its two marks included.
    Front,
    /// A heading of a level from 1 to 6, or the line below its text that makes it one.
    Heading(u8),
    /// A line of a fenced block of code, its fences included.
    Code,
    /// A line that is a comment and nothing else.
    Comment,
    /// A row of a table.
    Row,
    /// The first line of an item of a list, whose mark stands behind so many blanks.
    Listed(usize),
    /// Any other text.
    Plain,
}

/// One line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// Its bytes without its end.
    pub text: Range<usize>,
    /// The first byte of the next line.
    pub next: usize,
    /// What it is.
    pub sort: Sort,
    /// Whether the person pinned it.
    pub pinned: bool,
}

/// One item: a paragraph, an item of a list, a row of a table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    /// Its lines.
    pub lines: Range<usize>,
    /// Whether something hangs on it: lines indented below it, or what follows its colon. It is not
    /// taken away alone.
    pub leads: bool,
    /// Whether the person pinned a line of it.
    pub pinned: bool,
}

/// The text of a file, read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Text {
    whole: String,
    lines: Vec<Line>,
    items: Vec<Item>,
    doubt: Option<Doubt>,
}

impl Text {
    /// Reads a text.
    pub fn new(whole: String) -> Self {
        let pins = Pins::of(&whole);
        Self::with(whole, pins)
    }

    /// Reads a text that the sanitizer passed, with the pins that it had as it came.
    pub fn through(came: &str, passed: String) -> Self {
        let pins = Pins::through(came, &passed);
        Self::with(passed, pins)
    }

    fn with(whole: String, pins: Pins) -> Self {
        let mut lines = lines_of(&whole);
        for (line, pinned) in lines.iter_mut().zip(pins.lines) {
            line.pinned = pinned;
        }
        let items = items_of(&whole, &lines);
        Self {
            whole,
            lines,
            items,
            doubt: pins.doubt,
        }
    }

    /// The whole text, as it came.
    pub fn whole(&self) -> &str {
        &self.whole
    }

    /// Its lines.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// Its items, in their order.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// One line without its end.
    pub fn line(&self, at: usize) -> &str {
        &self.whole[self.lines[at].text.clone()]
    }

    /// Lines with their ends, as the file holds them.
    pub fn slice(&self, lines: Range<usize>) -> &str {
        if lines.is_empty() {
            return "";
        }
        &self.whole[self.lines[lines.start].text.start..self.lines[lines.end - 1].next]
    }

    /// Whether the person pinned one of the lines.
    pub fn pinned(&self, lines: Range<usize>) -> bool {
        self.lines[lines].iter().any(|line| line.pinned)
    }

    /// Why the whole file is pinned, where a mark in it could not be read safely.
    pub fn doubt(&self) -> Option<Doubt> {
        self.doubt
    }

    /// Whether it can be told for sure what each of its lines is, as [`super::pins`] reads them, whether
    /// one is pinned or not.
    pub fn is_plain(&self) -> bool {
        is_plain(&self.whole)
    }

    /// The words of an item in one line: its lines without their indents and its mark, with one
    /// blank between them, and without comments.
    pub fn words(&self, item: &Item) -> String {
        let mut words = String::new();
        for at in item.lines.clone() {
            let line = unlisted(self.line(at).trim());
            for word in uncommented(line).split_whitespace() {
                if !words.is_empty() {
                    words.push(' ');
                }
                words.push_str(word);
            }
        }
        words
    }
}

/// A line without the mark of an item of a list.
fn unlisted(line: &str) -> &str {
    listed(line).map_or(line, |mark| line[mark..].trim_start())
}

/// A line without the comments that stand whole in it.
fn uncommented(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("<!--") {
        let Some(end) = rest[start..].find("-->") else {
            break;
        };
        out.push_str(&rest[..start]);
        rest = &rest[start + end + 3..];
    }
    out.push_str(rest);
    out
}

/// The length of the mark of an item of a list with which a trimmed line begins.
fn listed(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match line.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let behind = line.as_bytes().get(mark);
    behind
        .is_none_or(|byte| matches!(byte, b' ' | b'\t'))
        .then_some(mark)
}

/// How far a line is indented, a tab as four blanks.
fn indent(line: &str) -> usize {
    line.bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .map(|byte| if byte == b'\t' { 4 } else { 1 })
        .sum()
}

/// The fence with which a trimmed line begins: its sign and how often it stands there.
fn fence(line: &str) -> Option<(u8, usize)> {
    let sign = *line.as_bytes().first()?;
    let long = line.bytes().take_while(|byte| *byte == sign).count();
    (matches!(sign, b'`' | b'~') && long >= 3).then_some((sign, long))
}

/// The level of a heading written with `#`.
fn level(line: &str) -> Option<u8> {
    let long = line.bytes().take_while(|byte| *byte == b'#').count();
    let behind = line.as_bytes().get(long);
    let is_one = (1..=6).contains(&long) && behind.is_none_or(|byte| matches!(byte, b' ' | b'\t'));
    is_one.then_some(long as u8)
}

/// The level of the heading that a trimmed line makes of the plain text above it.
fn underline(line: &str) -> Option<u8> {
    let all = |sign: u8| !line.is_empty() && line.bytes().all(|byte| byte == sign);
    if all(b'=') {
        Some(1)
    } else if all(b'-') && line.len() >= 2 {
        Some(2)
    } else {
        None
    }
}

/// The lines of a text with what each is, none of them pinned.
fn lines_of(whole: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut open: Option<(u8, usize)> = None;
    let mut front = false;
    let mut comment = false;
    let mut start = 0;
    while start < whole.len() {
        let next = whole[start..]
            .find('\n')
            .map_or(whole.len(), |at| start + at + 1);
        let line = &whole[start..next];
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let shown = if start == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let trimmed = shown.trim();
        let sort = if front {
            front = trimmed != "---";
            Sort::Front
        } else if let Some((sign, long)) = open {
            let closes = fence(trimmed).is_some_and(|(with, times)| {
                with == sign && times >= long && times == trimmed.len()
            });
            if closes {
                open = None;
            }
            Sort::Code
        } else if comment {
            comment = !trimmed.contains("-->");
            Sort::Comment
        } else if trimmed.is_empty() {
            Sort::Blank
        } else if start == 0 && trimmed == "---" {
            front = true;
            Sort::Front
        } else if let Some(found) = fence(trimmed) {
            open = Some(found);
            Sort::Code
        } else if trimmed.starts_with("<!--") && uncommented(trimmed).trim().is_empty() {
            Sort::Comment
        } else if trimmed.starts_with("<!--") && !trimmed.contains("-->") {
            comment = true;
            Sort::Comment
        } else if let Some(level) = level(trimmed) {
            Sort::Heading(level)
        } else if let Some(level) = underline(trimmed)
            && lines.last().is_some_and(|above| above.sort == Sort::Plain)
        {
            let mut above = lines.iter_mut().rev();
            while let Some(line) = above.next()
                && line.sort == Sort::Plain
            {
                line.sort = Sort::Heading(level);
            }
            Sort::Heading(level)
        } else if trimmed.starts_with('|') {
            Sort::Row
        } else if listed(trimmed).is_some() {
            Sort::Listed(indent(shown))
        } else {
            Sort::Plain
        };
        lines.push(Line {
            text: start..start + line.len(),
            next,
            sort,
            pinned: false,
        });
        start = next;
    }
    lines
}

/// The line after all that is indented below the item of a list that begins at `first`, behind
/// `deep` blanks.
fn below(whole: &str, lines: &[Line], first: usize, deep: usize) -> usize {
    let mut end = first + 1;
    for at in first + 1..lines.len() {
        match lines[at].sort {
            Sort::Blank => {}
            Sort::Heading(_) => break,
            Sort::Plain if at == end && lines[at - 1].sort != Sort::Blank => end = at + 1,
            // A block of code stays whole, however its lines are indented.
            Sort::Code if at == end && lines[at - 1].sort == Sort::Code => end = at + 1,
            _ if indent(&whole[lines[at].text.clone()]) > deep => end = at + 1,
            _ => break,
        }
    }
    end
}

/// The items of the lines.
fn items_of(whole: &str, lines: &[Line]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let start = at;
        at += 1;
        let leads = match lines[start].sort {
            Sort::Row => false,
            Sort::Listed(_) | Sort::Plain => {
                while at < lines.len() && lines[at].sort == Sort::Plain {
                    at += 1;
                }
                let hangs = match lines[start].sort {
                    Sort::Listed(deep) => below(whole, lines, start, deep) > at,
                    _ => false,
                };
                let last = whole[lines[at - 1].text.clone()].trim_end();
                hangs || last.ends_with(':')
            }
            _ => continue,
        };
        items.push(Item {
            lines: start..at,
            leads,
            pinned: lines[start..at].iter().any(|line| line.pinned),
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(text: &str) -> Vec<(Range<usize>, bool)> {
        let text = Text::new(text.to_owned());
        text.items()
            .iter()
            .map(|item| (item.lines.clone(), item.leads))
            .collect()
    }

    #[test]
    fn the_lines_give_the_file_back_byte_for_byte() {
        for whole in [
            "",
            "\n",
            "one",
            "one\n",
            "one\r\ntwo\r\n\r\nthree",
            "\u{feff}# Shop\r\n\r\n- a\n- b\r\n",
            "a lone \r stays\nx",
        ] {
            let text = Text::new(whole.to_owned());
            assert_eq!(text.slice(0..text.lines().len()), whole);
            let mut next = 0;
            for line in text.lines() {
                assert_eq!(line.text.start, next, "{whole:?}");
                next = line.next;
            }
            assert_eq!(next, whole.len());
        }
        let text = Text::new("one\r\ntwo".to_owned());
        assert_eq!((text.line(0), text.line(1)), ("one", "two"));
    }

    #[test]
    fn an_item_is_a_paragraph_an_item_of_a_list_or_a_row() {
        assert_eq!(
            items(
                "# Shop\n\nTwo lines\nof one.\n\n- a\n  goes on\n  - below\n- b\n\n| x | y |\n|---|---|\n"
            ),
            [
                (2..4, false),
                (5..7, true),
                (7..8, false),
                (8..9, false),
                (10..11, false),
                (11..12, false),
            ]
        );
        assert_eq!(
            items("Run these:\n\n```sh\n- no item\n# no heading\n```\n"),
            [(0..1, true)]
        );
        assert_eq!(
            items("---\nname: x\n---\n<!-- a\ncomment -->\nText.\n"),
            [(5..6, false)]
        );
        assert_eq!(items("Title\n=====\n\nText.\n"), [(3..4, false)]);
        // A block of code belongs to its item to the end, and words behind a fence do not close it.
        assert_eq!(
            items("- a\n  ```sh\nrun\n  ```\n- b\n"),
            [(0..1, true), (4..5, false)]
        );
        assert_eq!(items("```\n``` x\n- no item\n```\n- b\n"), [(4..5, false)]);
        let text = Text::new("1. **Run**  the\n   tests. <!-- why -->\n".to_owned());
        assert_eq!(text.words(&text.items()[0]), "**Run** the tests.");
    }

    #[test]
    fn a_text_knows_its_pinned_lines_and_why_all_of_them_are() {
        let text = Text::new("# A\na <!-- hive:pin -->\n# B\n- b\n- c\n".to_owned());
        assert!(text.pinned(0..1) && text.pinned(1..3) && !text.pinned(2..5));
        assert!(text.items()[0].pinned && !text.items()[1].pinned);
        assert_eq!(text.doubt(), None);
        let start = "- a\n  <!-- hive:pin start -->\n  b\n  <!-- hive:pin end -->\n";
        assert!(Text::new(start.to_owned()).items()[0].pinned);
        let text = Text::new("a\n<!-- hive:pinned -->\nb\n".to_owned());
        assert!(text.pinned(0..1) && text.pinned(2..3) && text.doubt().is_some());
        let text = Text::through("- KEY <!-- hive:pin -->\n- b\n", "- [..]\n- b\n".to_owned());
        assert!(text.pinned(0..1) && text.pinned(1..2));
    }
}
