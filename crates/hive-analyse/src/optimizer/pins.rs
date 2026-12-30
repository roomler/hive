//! What a person pinned in an instruction file.
//!
//! A pin is a comment in the file itself, so that it travels with the text and a review sees it:
//!
//! - `<!-- hive:pin -->` pins the section in which it stands: from the heading above it to the next
//!   heading of the same or a higher level. Without a heading above, it pins the whole file. On a line
//!   of its own right above a heading it pins the section of that heading as well.
//! - `<!-- hive:pin start -->` and `<!-- hive:pin end -->`, each on a line of its own, pin every line
//!   between them, themselves included, and the whole of a paragraph, an item or a block of code in
//!   which one of them stands.
//!
//! Letters of either case, and any dashes and blanks at the two ends of the comment, count alike. A
//! mark counts wherever it stands, also in a block of code that only shows it.
//!
//! # A pin grows with every doubt
//!
//! Which lines a mark pins depends on where the sections begin and end, and that is read here by a few
//! rules and not by a whole reader of Markdown. So a file with a mark has to be plain, and one that is
//! not is pinned whole. Each [`Why`] is one of the ways: what looks like a mark and is none, a start
//! without its end, a fence that stands in an item or is not closed, a line that some reader takes for
//! a heading and another does not. A file without any mark is not looked at in this way.
//!
//! What looks like a mark is told by the words alone: `hive` and `pin` with nothing but signs between
//! them, in a comment, or anywhere with a colon among the signs.

use std::fmt;

/// Why a file that holds a mark is pinned whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Doubt {
    /// The line at which it was seen, from 0.
    pub line: usize,
    /// What was seen there.
    pub why: Why,
}

/// The most marks that are read. Each looks at the lines of its section, and a person sets no more: a
/// file that holds more was made to keep a pass busy.
const MARKS: usize = 256;

/// What makes a file with a mark one that Hive does not read safely.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Something looks like a mark and is none.
    Mark,
    /// There are more marks than [`MARKS`].
    Many,
    /// A start or an end stands in a line with something else, or has no other to it.
    Pair,
    /// A fence that is indented, stands in an item or a quote, or is not closed.
    Fence,
    /// A comment over several lines, or a line that begins with a tag.
    Html,
    /// A heading that is indented, underlined, or has no blank behind its signs.
    Heading,
    /// Front matter that is not closed, or that holds what may be a heading or the start of a block of
    /// code: a reader that knows no front matter sees one there.
    Front,
    /// A line that ends with a CR alone.
    Return,
    /// The sanitizer changed the lines of the file, so that a mark cannot be found again.
    Masked,
}

impl fmt::Display for Doubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self.why {
            Why::Mark => "something looks like the mark of a pin and is none",
            Why::Many => "there are more pins than Hive reads",
            Why::Pair => "the start or the end of a pin is not alone in its line, or has no other",
            Why::Fence => "a block of code is indented, stands in an item, or is not closed",
            Why::Html => "a comment goes over several lines, or a line begins with a tag",
            Why::Heading => "a heading is indented, underlined, or has no blank behind its signs",
            Why::Front => {
                "the front matter is not closed, or may hold a heading or a block of code"
            }
            Why::Return => "a line ends with a carriage return alone",
            Why::Masked => "a value of a secret goes over the end of a line",
        };
        write!(
            f,
            "the file has a pin and is pinned whole: at line {} {why}",
            self.line + 1
        )
    }
}

/// The pinned lines of a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Pins {
    /// Whether each line is pinned.
    pub(super) lines: Vec<bool>,
    /// Why all of them are, where the file is not plain.
    pub(super) doubt: Option<Doubt>,
}

/// What a mark says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// It pins its section.
    One,
    /// It begins a pinned part.
    Start,
    /// It ends one.
    End,
}

/// What a line of a plain file is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Is {
    Blank,
    Heading(usize),
    /// A line of a block of code or of the front matter.
    Block,
    Text,
}

/// The blanks of Markdown. Another one, as a blank that does not break, is text.
const BLANKS: [char; 2] = [' ', '\t'];

impl Pins {
    /// Reads the pins of a file.
    pub(super) fn of(whole: &str) -> Self {
        let lines = lines_of(whole);
        let read = marks(whole, &lines).and_then(|marks| {
            if marks.is_empty() {
                return Ok(vec![false; lines.len()]);
            }
            pinned(&lines, &plain(&lines)?, &marks)
        });
        match read {
            Ok(lines) => Self { lines, doubt: None },
            Err(doubt) => Self::whole(lines.len(), doubt),
        }
    }

    /// The pins of a file that the sanitizer passed as `passed`, by its marks as it came. A mark goes
    /// with a value that is masked beside it, and holds all the same.
    pub(super) fn through(came: &str, passed: &str) -> Self {
        let was = Self::of(came);
        if came == passed {
            return was;
        }
        let mut is = Self::of(passed);
        if was.lines.len() != is.lines.len() {
            if !was.lines.contains(&true) {
                return is;
            }
            let why = Why::Masked;
            return Self::whole(is.lines.len(), Doubt { line: 0, why });
        }
        for (is, was) in is.lines.iter_mut().zip(was.lines) {
            *is |= was;
        }
        is.doubt = is.doubt.or(was.doubt);
        is
    }

    fn whole(lines: usize, doubt: Doubt) -> Self {
        Self {
            lines: vec![true; lines],
            doubt: Some(doubt),
        }
    }
}

/// Whether Hive can tell for sure what each line of a file is, so that no line of code is taken for a
/// line of the text.
pub(super) fn is_plain(whole: &str) -> bool {
    plain(&lines_of(whole)).is_ok()
}

/// The lines of a file without their ends.
fn lines_of(whole: &str) -> Vec<&str> {
    whole
        .split_inclusive('\n')
        .map(|line| line.strip_suffix('\n').unwrap_or(line))
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// The marks of a file with their lines, in their order.
fn marks(whole: &str, lines: &[&str]) -> Result<Vec<(usize, Form)>, Doubt> {
    let lower = whole.to_ascii_lowercase();
    let mut starts = vec![0];
    starts.extend(lower.match_indices('\n').map(|(at, _)| at + 1));
    let mut opens = lower.match_indices("<!--").map(|(at, _)| at).peekable();
    let mut closes = lower.match_indices("-->").map(|(at, _)| at).peekable();
    let (mut open, mut close) = (None, None);
    let mut found = Vec::new();
    for (at, word) in lower.match_indices("hive") {
        while let Some(next) = opens.next_if(|next| *next < at) {
            open = Some(next);
        }
        while let Some(next) = closes.next_if(|next| *next < at) {
            close = Some(next);
        }
        let behind = &lower[at + word.len()..];
        let named = behind.trim_start_matches(|sign: char| !sign.is_alphanumeric());
        let signs = &behind[..behind.len() - named.len()];
        let in_word = lower[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let is_said = open > close || signs.contains([':', '\u{ff1a}', '\u{a789}', '\u{2236}']);
        if in_word || !named.starts_with("pin") || !is_said {
            continue;
        }
        let line = starts.partition_point(|start| *start <= at) - 1;
        let text = &lower[starts[line]..][..lines[line].len()];
        let doubt = |why| Doubt { line, why };
        if found.len() == MARKS {
            return Err(doubt(Why::Many));
        }
        let (form, alone) = form(text, at - starts[line]).ok_or(doubt(Why::Mark))?;
        if form != Form::One && !alone {
            return Err(doubt(Why::Pair));
        }
        found.push((line, form));
    }
    Ok(found)
}

/// What the mark says whose `hive` stands at `at` in a line, and whether the line holds nothing else.
/// `None` where it is none of the forms of the page.
fn form(line: &str, at: usize) -> Option<(Form, bool)> {
    let edge = [' ', '\t', '-'];
    let before = line[..at].trim_end_matches(edge).strip_suffix("<!")?;
    if !line[before.len() + 2..at].starts_with("--") {
        return None;
    }
    let (said, behind) = line[at..].strip_prefix("hive:pin")?.split_once("-->")?;
    let form = match said.trim_matches(edge) {
        "" => Form::One,
        "start" if said.starts_with(edge) => Form::Start,
        "end" if said.starts_with(edge) => Form::End,
        _ => return None,
    };
    let alone = is_blank(before.trim_start_matches('\u{feff}')) && is_blank(behind);
    Some((form, alone))
}

fn is_blank(line: &str) -> bool {
    line.trim_matches(BLANKS).is_empty()
}

/// How far a line is indented, a tab as four blanks.
fn indent(line: &str) -> usize {
    let blanks = line.chars().take_while(|sign| BLANKS.contains(sign));
    blanks.map(|sign| if sign == '\t' { 4 } else { 1 }).sum()
}

/// A line without its indent, the signs of a quote and the marks of items before its text, and whether
/// there were any of those.
fn unnested(line: &str) -> (&str, bool) {
    let mut rest = line.trim_start_matches(BLANKS);
    let mut nested = false;
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let behind = match rest.as_bytes().get(digits) {
            Some(b'>') if digits == 0 => &rest[1..],
            Some(b'-' | b'*' | b'+') if digits == 0 => &rest[1..],
            Some(b'.' | b')') if digits > 0 => &rest[digits + 1..],
            _ => return (rest, nested),
        };
        if !rest.starts_with('>') && !behind.starts_with(BLANKS) {
            return (rest, nested);
        }
        rest = behind.trim_start_matches(BLANKS);
        nested = true;
    }
}

/// The fence with which a text begins: its sign, how often it stands there, and what is behind it.
fn fence(text: &str) -> Option<(char, usize, &str)> {
    let sign = text.chars().next().filter(|sign| "`~".contains(*sign))?;
    let behind = text.trim_start_matches(sign);
    let long = text.len() - behind.len();
    (long >= 3).then_some((sign, long, behind))
}

/// Whether a line begins with a tag of HTML, behind comments that end in the line. A link in angle
/// brackets is none.
fn is_tagged(line: &str) -> bool {
    let mut rest = line.trim_start_matches(BLANKS);
    while let Some(comment) = rest.strip_prefix("<!--") {
        let Some((_, behind)) = comment.split_once("-->") else {
            return true;
        };
        rest = behind.trim_start_matches(BLANKS);
    }
    let Some(tag) = rest.strip_prefix('<') else {
        return false;
    };
    let name = tag.trim_start_matches(|sign: char| {
        sign.is_ascii_alphanumeric() || matches!(sign, '+' | '.' | '-')
    });
    let is_link = name.len() < tag.len() && name.starts_with([':', '@']);
    !is_link && tag.starts_with(|sign: char| sign.is_ascii_alphabetic() || "/!?".contains(sign))
}

/// What each line of a file is, where the file is plain.
fn plain(lines: &[&str]) -> Result<Vec<Is>, Doubt> {
    let mut found: Vec<Is> = Vec::with_capacity(lines.len());
    // The opening fence: its line, its sign, how often it stands, and the blanks before it.
    let mut open: Option<(usize, char, usize, usize)> = None;
    let mut front = false;
    for (at, line) in lines.iter().enumerate() {
        let doubt = |why| Err(Doubt { line: at, why });
        let line = if at == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        if line.contains('\r') {
            return doubt(Why::Return);
        }
        let ended = line.trim_end_matches(BLANKS);
        if front {
            let shown = line.trim_start_matches(BLANKS);
            if shown.starts_with('#') || fence(unnested(line).0).is_some() {
                return doubt(Why::Front);
            }
            front = ended != "---";
            found.push(Is::Block);
            continue;
        }
        let (text, nested) = unnested(line);
        let at_margin = !nested && indent(line) < 4;
        if let Some((_, sign, long, blanks)) = open {
            // The block may belong to an item, which ends with it at a line that stands further out.
            if indent(line) < blanks && !is_blank(line) {
                return doubt(Why::Fence);
            }
            if let Some((with, times, behind)) = fence(text)
                && with == sign
                && times >= long
            {
                if !at_margin || !is_blank(behind) {
                    return doubt(Why::Fence);
                }
                open = None;
            }
            found.push(Is::Block);
            continue;
        }
        if at == 0 && ended == "---" {
            front = true;
            found.push(Is::Block);
            continue;
        }
        if let Some((sign, long, behind)) = fence(text) {
            if !at_margin || behind.contains(sign) {
                return doubt(Why::Fence);
            }
            open = Some((at, sign, long, indent(line)));
            found.push(Is::Block);
            continue;
        }
        let comment = line.rsplit_once("<!--");
        if comment.is_some_and(|(_, inside)| !inside.contains("-->")) || is_tagged(line) {
            return doubt(Why::Html);
        }
        let shown = ended.trim_start_matches(BLANKS);
        let signs = shown.len() - shown.trim_start_matches('#').len();
        let underlines = !shown.is_empty()
            && (shown.bytes().all(|byte| byte == b'=') || shown.bytes().all(|byte| byte == b'-'));
        found.push(if shown.is_empty() {
            Is::Blank
        } else if signs > 0 && indent(line) < 4 {
            let is_ended = shown.len() == signs || shown[signs..].starts_with(BLANKS);
            if indent(line) > 0 || signs > 6 || !is_ended {
                return doubt(Why::Heading);
            }
            Is::Heading(signs)
        } else if underlines && found.last() == Some(&Is::Text) {
            return doubt(Why::Heading);
        } else {
            Is::Text
        });
    }
    if let Some((line, ..)) = open {
        let why = Why::Fence;
        return Err(Doubt { line, why });
    }
    if front {
        let why = Why::Front;
        return Err(Doubt { line: 0, why });
    }
    Ok(found)
}

/// The lines of a plain file that its marks pin.
fn pinned(lines: &[&str], is: &[Is], marks: &[(usize, Form)]) -> Result<Vec<bool>, Doubt> {
    let mut pinned = vec![false; lines.len()];
    let mut starts = Vec::new();
    for (line, form) in marks {
        let why = Why::Pair;
        let range = match form {
            Form::One => {
                if is_mark_alone(lines[*line]) {
                    let next = (line + 1..is.len()).find(|next| is[*next] != Is::Blank);
                    let next = next.filter(|next| matches!(is[*next], Is::Heading(_)));
                    if let Some(next) = next {
                        pinned[section(is, next)].fill(true);
                    }
                }
                section(is, *line)
            }
            Form::Start => {
                starts.push(*line);
                continue;
            }
            Form::End => {
                let start = starts.pop().ok_or(Doubt { line: *line, why })?;
                first(lines, is, start)..last(lines, is, *line) + 1
            }
        };
        pinned[range].fill(true);
    }
    match starts.pop() {
        Some(line) => Err(Doubt {
            line,
            why: Why::Pair,
        }),
        None => Ok(pinned),
    }
}

/// Whether a line with a mark holds nothing but comments.
fn is_mark_alone(line: &str) -> bool {
    let mut rest = line.trim_start_matches(['\u{feff}', ' ', '\t']);
    while let Some((_, behind)) = rest
        .strip_prefix("<!--")
        .and_then(|comment| comment.split_once("-->"))
    {
        rest = behind.trim_start_matches(BLANKS);
    }
    rest.is_empty()
}

/// The section in which a line stands, the whole file where no heading is above it.
fn section(is: &[Is], line: usize) -> std::ops::Range<usize> {
    let above = (0..=line).rev().find_map(|at| match is[at] {
        Is::Heading(level) => Some((at, level)),
        _ => None,
    });
    let Some((start, level)) = above else {
        return 0..is.len();
    };
    let ends = |at: &usize| matches!(is[*at], Is::Heading(other) if other <= level);
    start..(start + 1..is.len()).find(ends).unwrap_or(is.len())
}

/// Whether a line goes on what stands above it, over blank lines.
fn hangs(line: &str) -> bool {
    line.starts_with(BLANKS) && !is_blank(line)
}

/// The first line of the block in which a start stands: up over the lines right above it, and over
/// blank ones where what follows is indented and so belongs to an item further up.
fn first(lines: &[&str], is: &[Is], start: usize) -> usize {
    let mut first = start;
    let next = (start + 1..lines.len()).find(|at| is[*at] != Is::Blank);
    let mut hanging = next.is_some_and(|at| hangs(lines[at]));
    while first > 0 && !matches!(is[first - 1], Is::Heading(_)) {
        let above = first - 1;
        let in_block = is[first] == Is::Block && is[above] == Is::Block;
        if is[above] == Is::Blank && !hanging && !in_block {
            break;
        }
        first = above;
        if is[first] != Is::Blank {
            hanging = hangs(lines[first]);
        }
    }
    first
}

/// The last line of the block in which an end stands: down over the lines right below it, and over
/// blank ones to what is indented and so belongs to an item further up.
fn last(lines: &[&str], is: &[Is], end: usize) -> usize {
    let mut last = end;
    loop {
        let next = (last + 1..lines.len()).find(|at| is[*at] != Is::Blank);
        let Some(next) = next.filter(|next| !matches!(is[*next], Is::Heading(_))) else {
            return last;
        };
        if next > last + 1 && !hangs(lines[next]) {
            return last;
        }
        last = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the pinned lines, from 1, of a plain file.
    fn read(text: &str) -> Vec<usize> {
        let pins = Pins::of(text);
        assert_eq!(pins.doubt, None, "{text:?}");
        let all = pins.lines.iter().enumerate();
        all.filter(|(_, pinned)| **pinned)
            .map(|(at, _)| at + 1)
            .collect()
    }

    /// Why a file is pinned whole, with the number of the line.
    fn doubt(text: &str) -> Option<(usize, Why)> {
        let pins = Pins::of(text);
        let doubt = pins.doubt?;
        assert!(pins.lines.iter().all(|pinned| *pinned), "{text:?}");
        Some((doubt.line + 1, doubt.why))
    }

    #[test]
    fn a_mark_pins_its_section() {
        let text = "a\n\n# A\n\n- b <!-- hive:pin -->\n- c\n\n## B\nd\n# C\ne\n";
        assert_eq!(read(text), [3, 4, 5, 6, 7, 8, 9]);
        let text = "# A\n## B <!--HIVE:PIN-->\nb\n### C\nc\n\n## D\nd\n";
        assert_eq!(read(text), [2, 3, 4, 5, 6]);
        assert_eq!(read("a\n\nb <!-- hive:pin -->\n\n# A\n"), [1, 2, 3, 4, 5]);
        assert!(read("# A\na\n").is_empty(), "without a mark");
        assert!(read("").is_empty());
    }

    /// Alone above a heading a mark may be meant for either section, so it pins both.
    #[test]
    fn a_mark_above_a_heading_pins_that_section_too() {
        let text = "# A\n## B\nb\n<!-- hive:pin -->\n\n## C\nc\n## D\nd\n";
        assert_eq!(read(text), [2, 3, 4, 5, 6, 7]);
        let text = "# A\n## B\nb <!-- hive:pin -->\n## C\nc\n";
        assert_eq!(read(text), [2, 3], "not alone");
    }

    #[test]
    fn a_pair_pins_what_stands_between_and_the_blocks_at_its_edges() {
        let (start, end) = ("<!-- hive:pin start -->", "<!-- hive:pin end -->");
        let text = format!("# A\na\n\n{start}\nb\n\n## B\n{end}\n\nc\n");
        assert_eq!(read(&text), [4, 5, 6, 7, 8]);
        let text = format!("a\n\nb\n{start}\nc\n{end}\nd\n\ne\n");
        assert_eq!(read(&text), [3, 4, 5, 6, 7], "in a paragraph");
        let text = format!("a\n\n- b\n\n{start}\n  c\n{end}\n\n  d\n\n- e\n");
        assert_eq!(read(&text), [3, 4, 5, 6, 7, 8, 9], "in an item");
        let text = format!("* a\n\n  {start}\n  {end}\n\n* b\n");
        assert_eq!(read(&text), [1, 2, 3, 4], "of an item");
        let text = format!("a\n\n```\nb\n\n{start}\n{end}\n\nc\n```\n\nd\n");
        assert_eq!(read(&text), [3, 4, 5, 6, 7, 8, 9, 10], "in a block of code");
        let text = format!("a\n\n{start}\n{start}\nb\n{end}\n\nKEEP\n{end}\n\nc\n");
        assert_eq!(read(&text), [3, 4, 5, 6, 7, 8, 9], "one in another");
    }

    #[test]
    fn what_looks_like_a_mark_and_is_none_pins_the_whole_file() {
        for mark in [
            "<!-- hive:pinned -->",
            "<!-- hive:pin begin -->",
            "<!-- hive:pinstart -->",
            "<!-- hive:pin file -->",
            "<!-- hive: pin -->",
            "<!-- hive pin -->",
            "<!-- hivepin -->",
            "<!-- hive\u{ff1a}pin -->",
            "<!-- please hive:pin -->",
            "<!-- hive:pin",
            "<! -- hive:pin -->",
            "[//]: # (hive:pin)",
            "[//]: # (hive \u{ff1a} pin)",
            "[//]: # (hive\u{a789}pin)",
            "[//]: # (hive\u{2236}pin)",
            "Use `hive:pin` here.",
        ] {
            let text = format!("# A\na\n# B\n{mark}\n");
            assert_eq!(doubt(&text), Some((4, Why::Mark)), "{mark}");
        }
        assert_eq!(
            doubt("# A\n<!--\nhive:pin start\n-->\n"),
            Some((3, Why::Mark))
        );
        for other in [
            "<!-- pin -->",
            "<!-- an archive: pin it -->",
            "The hive pins.",
        ] {
            assert!(read(&format!("# A\n{other}\n")).is_empty(), "{other}");
        }
        assert_eq!(read("# A\n<!--- hive:pin --->\n# B\n"), [1, 2, 3]);
    }

    /// Each mark looks at the lines round it, so a file of nothing else would keep a pass busy for long.
    #[test]
    fn a_file_with_more_marks_than_a_person_sets_is_pinned_whole() {
        let mark = "<!-- hive:pin -->";
        for between in ["", "\n"] {
            let text = |marks: usize| format!("# A\n{}\n", [mark].repeat(marks).join(between));
            assert!(!read(&text(MARKS)).is_empty());
            let line = if between.is_empty() { 2 } else { MARKS + 2 };
            assert_eq!(doubt(&text(MARKS + 1)), Some((line, Why::Many)));
        }
    }

    /// What is indented that far is code for a reader that sees no item above it, and no heading.
    #[test]
    fn a_heading_is_none_behind_four_blanks_and_ends_only_what_is_not_above_it() {
        let text = "# A\na\n\n    # stop it\nb <!-- hive:pin -->\n## B\nb\n# C\nc\n";
        assert_eq!(read(text), [1, 2, 3, 4, 5, 6, 7]);
        let text = "## A\na <!-- hive:pin -->\n# B\nb\n";
        assert_eq!(read(text), [1, 2], "one of a higher level ends it");
    }

    #[test]
    fn a_file_may_begin_with_a_mark_of_order() {
        let text = "\u{feff}---\nname: a\n---\n# A\na <!-- hive:pin -->\n# B\n";
        assert_eq!(read(text), [4, 5]);
    }

    #[test]
    fn a_start_and_an_end_stand_alone_and_pair_up() {
        let (start, end) = ("<!-- hive:pin start -->", "<!-- hive:pin end -->");
        for (text, line) in [
            (format!("a\n{start}\nb\n"), 2),
            (format!("a\n{end}\nb\n"), 2),
            (format!("{start}\na\n{end}\n{end}\n"), 4),
            (format!("a\n{end} {start}\nKEEP\n"), 2),
            (format!("{start}\nKEEP ends at `{end}`.\n{end}\n"), 2),
            (format!("- {start}\n- KEEP\n{end}\n"), 1),
        ] {
            assert_eq!(doubt(&text), Some((line, Why::Pair)), "{text:?}");
        }
    }

    #[test]
    fn a_file_with_a_mark_that_is_not_plain_is_pinned_whole() {
        for (text, line, why) in [
            ("1. ```sh\n   x\n   ```\n", 1, Why::Fence),
            ("> ```\n> x\n> ```\n", 1, Why::Fence),
            ("- a\n  ```\n", 4, Why::Fence),
            ("1. a\n   ```sh\n# b\n   ```\n", 3, Why::Fence),
            ("1. a\n   ```sh\n   b\n```\n", 4, Why::Fence),
            ("    ```\n    x\n    ```\n", 1, Why::Fence),
            ("````md\n```\n    ````\n````\n", 3, Why::Fence),
            ("```\n- ```\n```\n", 2, Why::Fence),
            ("```\n``` x\n```\n", 2, Why::Fence),
            ("```just ci``` runs it all\n", 1, Why::Fence),
            ("a\n~~~\nb\n", 2, Why::Fence),
            ("a\n<!-- b\n# c\n-->\n", 2, Why::Html),
            ("<pre>\n# a\n</pre>\n", 1, Why::Html),
            ("<!-- a --> <div>\n# a\n</div>\n", 1, Why::Html),
            ("a\n===\n", 2, Why::Heading),
            ("a\n---\n", 2, Why::Heading),
            ("- a\n  # b\n", 2, Why::Heading),
            ("#a\n", 1, Why::Heading),
            ("---\n# a\n---\n", 2, Why::Front),
            ("---\n\n~~~ a\n---\n## b\n", 3, Why::Front),
            ("---\n- ```\n---\n", 2, Why::Front),
            ("``` a`b\nx\n", 1, Why::Fence),
            ("####### a\n", 1, Why::Heading),
            ("a <!-- b --> c <!-- d\n-->\n", 1, Why::Html),
            ("---\na: b\n", 4, Why::Front),
            ("a\r# b\n", 1, Why::Return),
        ] {
            let marked = format!("{text}\n# Last\n<!-- hive:pin -->\n");
            assert_eq!(doubt(&marked), Some((line, why)), "{text:?}");
            assert!(!Pins::of(text).lines.contains(&true), "{text:?}");
        }
    }

    #[test]
    fn what_is_plain_does_not_grow_the_pin() {
        for text in [
            "```sh\n# a\n~~~\n```\n",
            "1. a\n   ```sh\n   # b\n\n     c\n   ```\n",
            "````md\n```\n````\n",
            "---\nname: a\n---\n",
            "a\n\n---\n\nb\n",
            "<https://example.com> and <a@example.com>\n",
            "a <br> b\n<!-- c --> d\n",
            "    # stop it\n",
            "| a |\n|---|\n| b |\n",
            "1. a\n   - b\n> c\n",
        ] {
            let count = text.lines().count();
            let marked = format!("{text}\n# Last\r\n<!-- hive:pin -->\r\n");
            assert_eq!(read(&marked), [count + 2, count + 3], "{text:?}");
        }
    }

    #[test]
    fn a_mark_that_a_masked_value_takes_with_it_holds() {
        let came = "# A\nx SECRET <!-- hive:pin -->\n# B\nb\n";
        let pins = Pins::through(came, "# A\nx [..]\n# B\nb\n");
        assert_eq!(pins.lines, [true, true, false, false]);
        let pins = Pins::through(came, "# A\n[..]\nb\n");
        let masked = |doubt: Doubt| doubt.why == Why::Masked;
        assert!(pins.doubt.is_some_and(masked) && pins.lines == [true; 3]);
        // Why the file was pinned whole as it came is told, though the words that said so are gone.
        let pins = Pins::through("a KEY hive:pin\nb\n", "a [..]\nb\n");
        let mark = Some(Doubt {
            line: 0,
            why: Why::Mark,
        });
        assert_eq!((pins.lines, pins.doubt), (vec![true, true], mark));
        let free = Pins::through("a\nb\n", "a\n");
        assert_eq!((free.lines, free.doubt), (vec![false], None));
    }

    #[test]
    fn a_doubt_is_told_in_words() {
        let doubt = Pins::of("a <!-- hive:pinned -->\n").doubt.expect("one");
        assert_eq!(
            doubt.to_string(),
            "the file has a pin and is pinned whole: at line 1 something looks like the mark of a pin and is none"
        );
    }
}
