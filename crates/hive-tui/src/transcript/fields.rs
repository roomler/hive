//! What a tool was given, as its fields: the API gives the JSON as the harness wrote it, in which a
//! command of twenty lines is one line with `\n` in it. A surface shows each field with its name, and a
//! text as its lines, by the same rules as the page of the web UI.
//!
//! The JSON is an agent's, and nothing is added to it or left out in silence:
//!
//! - The fields stand in the order of the text, and a name that comes twice stands twice. The field
//!   [`PURPOSE`] alone goes first, since it says what the call is for.
//! - A name stands as it is written, with its escapes, so it is one line. A text stands as what it
//!   says.
//! - A value of several lines stands below its name and further in, as the fields of a value do. So
//!   no line of a value passes for the next field, and a row that goes on with a line has a mark of
//!   its own.
//! - Below the level [`DEEPEST`] a value stands as its JSON.
//! - A text that the daemon cut is read up to its end.
//!
//! A text that does not read as JSON, that names no field, or that has more than [`MOST`] of them,
//! has no fields, and stands as it is.

use serde::de::IgnoredAny;

use super::words::{FOLDED_CHARACTERS, FOLDED_LINES};

/// The most fields that are shown as such.
const MOST: usize = 400;

/// The name of the field that says what a call is for.
const PURPOSE: &str = "description";

/// The level at which a list or an object stands as its JSON.
const DEEPEST: usize = 4;

/// The most lines, that of its name among them, and characters that the start takes of what a call
/// is for.
const PURPOSE_TAKES: Left = Left {
    lines: 3,
    characters: 200,
};

/// The characters that a field leaves for each one after it that has a line, and the most of a name.
const KEPT: usize = 60;

/// One field, or a value within one.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Field {
    /// Its name as the JSON writes it, the number of a value in a list, from 1, or `None` where the
    /// whole input is one text.
    name: Option<String>,
    /// What it says, or its JSON where it is a list or an object.
    text: String,
    /// The fields of a list or an object.
    fields: Vec<Field>,
}

/// What a tool was given, read as its fields.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fields {
    fields: Vec<Field>,
    /// Whether the text ended before the value of its last field began.
    unsaid: bool,
}

/// The start of what a tool was given.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Start {
    /// Its lines.
    pub text: String,
    /// How many of its fields show their start alone.
    pub go_on: u64,
    /// How many fields are left out.
    pub left_out: u64,
}

impl Fields {
    /// The fields of `text`, or `None` where it stands as it is. `cut`: whether it is the start of a
    /// longer one. `laid` lays a text out for a terminal.
    pub fn of(text: &str, cut: bool, laid: fn(&str) -> String) -> Option<Self> {
        if !cut {
            serde_json::from_str::<IgnoredAny>(text).ok()?;
        }
        let mut reader = Reader {
            text,
            at: 0,
            count: 0,
            unsaid: false,
            laid,
        };
        let mut fields = reader.all().ok()?;
        let purpose = fields
            .iter()
            .position(|field| field.name.as_deref() == Some(PURPOSE) && field.fields.is_empty());
        if let Some(at) = purpose {
            fields[..=at].rotate_right(1);
        }
        (!fields.is_empty()).then_some(Self {
            fields,
            unsaid: reader.unsaid,
        })
    }

    /// Whether the text ended before the value of its last field began, which then stands as an empty
    /// one.
    pub fn unsaid(&self) -> bool {
        self.unsaid
    }

    /// All of them, as lines.
    pub fn whole(&self) -> String {
        let mut lines = Vec::new();
        for field in &self.fields {
            field.set(0, &mut lines);
        }
        lines.join("\n")
    }

    /// Their start where they are folded, or `None` where the whole of them is that short. A long
    /// value leaves a line for each field after it, as far as there are lines, so the command of a
    /// call is in sight however long its description is.
    pub fn start(&self) -> Option<Start> {
        // The name of the tool has the first line.
        let mut left = Left {
            lines: FOLDED_LINES - 1,
            characters: FOLDED_CHARACTERS,
        };
        let whole = self.whole();
        if whole.split('\n').count() <= left.lines && whole.chars().count() <= left.characters {
            return None;
        }
        let mut made = Made::default();
        made.start(&self.fields, 0, &mut left);
        (made.go_on > 0 || made.left_out > 0).then(|| Start {
            text: made.lines.join("\n"),
            go_on: made.go_on,
            left_out: made.left_out,
        })
    }
}

impl Field {
    fn set(&self, level: usize, lines: &mut Vec<String>) {
        if self.fields.is_empty() {
            set(level, self.name.as_deref(), &self.text, lines);
            return;
        }
        lines.push(format!(
            "{}{}:",
            blanks(level),
            self.name.as_deref().unwrap_or_default()
        ));
        for field in &self.fields {
            field.set(level + 1, lines);
        }
    }
}

fn blanks(level: usize) -> String {
    "  ".repeat(level)
}

/// Sets a value beside its name, or below it and further in where it has several lines.
fn set(level: usize, name: Option<&str>, text: &str, lines: &mut Vec<String>) {
    let before = blanks(level);
    match name {
        None => lines.extend(text.split('\n').map(|line| format!("{before}{line}"))),
        Some(name) if text.is_empty() => lines.push(format!("{before}{name}:")),
        Some(name) if !text.contains('\n') => lines.push(format!("{before}{name}: {text}")),
        Some(name) => {
            lines.push(format!("{before}{name}:"));
            lines.extend(text.split('\n').map(|line| format!("{before}  {line}")));
        }
    }
}

/// The lines and the characters that are left for the start.
#[derive(Clone, Copy)]
struct Left {
    lines: usize,
    characters: usize,
}

#[derive(Default)]
struct Made {
    lines: Vec<String>,
    go_on: u64,
    left_out: u64,
}

impl Made {
    /// Sets the start of `fields`, and takes from `left` what it needs.
    fn start(&mut self, fields: &[Field], level: usize, left: &mut Left) {
        for (at, field) in fields.iter().enumerate() {
            let after = fields.len() - at - 1;
            if left.lines == 0 || left.characters == 0 {
                self.left_out += u64::try_from(after + 1).unwrap_or(u64::MAX);
                return;
            }
            let kept = after.min(left.lines - 1);
            let mut own = Left {
                lines: left.lines - kept,
                characters: left
                    .characters
                    .saturating_sub(kept * KEPT)
                    .max(KEPT.min(left.characters)),
            };
            if level == 0
                && at == 0
                && field.name.as_deref() == Some(PURPOSE)
                && field.fields.is_empty()
            {
                own.lines = own.lines.min(PURPOSE_TAKES.lines);
                own.characters = own.characters.min(PURPOSE_TAKES.characters);
            }
            let given = own;
            self.field(field, level, &mut own);
            left.lines -= given.lines - own.lines;
            left.characters -= given.characters - own.characters;
        }
    }

    /// Sets the start of one field in `left`, which has a line at least.
    fn field(&mut self, field: &Field, level: usize, left: &mut Left) {
        let whole = field.name.as_deref();
        let name = whole.map(|name| start_of(name, 1, KEPT.min(left.characters)));
        let cut = name != whole;
        left.characters -= name.map_or(0, |name| name.chars().count());
        if !field.fields.is_empty() && left.lines > 1 && left.characters > 0 {
            self.go_on += u64::from(cut);
            set(level, Some(name.unwrap_or_default()), "", &mut self.lines);
            left.lines -= 1;
            self.start(&field.fields, level + 1, left);
            return;
        }
        // A text of several lines stands below its name, which takes a line.
        let below = usize::from(name.is_some() && left.lines > 1 && field.text.contains('\n'));
        let text = start_of(&field.text, left.lines - below, left.characters);
        self.go_on += u64::from(cut || text.len() < field.text.len());
        let before = self.lines.len();
        set(level, name, text, &mut self.lines);
        left.lines = left.lines.saturating_sub(self.lines.len() - before);
        left.characters -= text.chars().count();
    }
}

/// The start of `text` in so many lines and characters.
fn start_of(text: &str, lines: usize, characters: usize) -> &str {
    let line = text.match_indices('\n').nth(lines - 1).map(|(at, _)| at);
    let character = text.char_indices().nth(characters).map(|(at, _)| at);
    let end = line.into_iter().chain(character).min();
    &text[..end.unwrap_or(text.len())]
}

/// The text does not read, and did not only end too early.
struct Wrong;

/// Reads the fields of a JSON that may end anywhere. Each step says whether the value was whole.
struct Reader<'t> {
    text: &'t str,
    at: usize,
    count: usize,
    unsaid: bool,
    laid: fn(&str) -> String,
}

impl Reader<'_> {
    /// Reads the whole text.
    fn all(&mut self) -> Result<Vec<Field>, Wrong> {
        self.space();
        let mut fields = Vec::new();
        match self.peek() {
            Some(b'"') => self.string_of(None, &mut fields)?,
            Some(opens @ (b'{' | b'[')) => self.within(opens, 0, &mut fields)?,
            _ => return Err(Wrong),
        };
        Ok(fields)
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    /// The next byte that is no white space, or `None` at the end of the text.
    fn next(&mut self) -> Option<u8> {
        self.space();
        let next = self.peek();
        self.at += usize::from(next.is_some());
        next
    }

    fn add(&mut self, name: Option<String>, text: &str, to: &mut Vec<Field>) -> Result<(), Wrong> {
        if self.count == MOST {
            return Err(Wrong);
        }
        self.count += 1;
        to.push(Field {
            name,
            text: (self.laid)(text),
            fields: Vec::new(),
        });
        Ok(())
    }

    /// Reads a string as the value of a field.
    fn string_of(&mut self, name: Option<String>, to: &mut Vec<Field>) -> Result<bool, Wrong> {
        let (text, whole) = self.string()?;
        self.unsaid |= !whole && text.is_empty();
        self.add(name, &text, to)?;
        Ok(whole)
    }

    /// Reads an object or a list, whose values at `level` are added to `to`.
    fn within(&mut self, opens: u8, level: usize, to: &mut Vec<Field>) -> Result<bool, Wrong> {
        let closes = if opens == b'{' { b'}' } else { b']' };
        self.at += 1;
        self.space();
        if self.peek() == Some(closes) {
            self.at += 1;
            return Ok(true);
        }
        for place in 1_u64.. {
            self.space();
            if self.peek().is_none() {
                return Ok(false);
            }
            let mut name = place.to_string();
            if opens == b'{' {
                if self.peek() != Some(b'"') {
                    return Err(Wrong);
                }
                let from = self.at + 1;
                let (_, whole) = self.string()?;
                self.text[from..self.at - usize::from(whole)].clone_into(&mut name);
                let colon = if whole { self.next() } else { None };
                if colon.is_some_and(|colon| colon != b':') {
                    return Err(Wrong);
                }
                self.space();
                if self.peek().is_none() {
                    self.unsaid = true;
                    self.add(Some(name), "", to)?;
                    return Ok(false);
                }
            }
            if !self.value(name, level, to)? {
                return Ok(false);
            }
            match self.next() {
                None => return Ok(false),
                Some(after) if after == closes => return Ok(true),
                Some(b',') => {}
                Some(_) => return Err(Wrong),
            }
        }
        Ok(false)
    }

    /// Reads the value of the field `name`.
    fn value(&mut self, name: String, level: usize, to: &mut Vec<Field>) -> Result<bool, Wrong> {
        let from = self.at;
        match self.peek() {
            Some(b'"') => return self.string_of(Some(name), to),
            Some(opens @ (b'{' | b'[')) => {
                // It counts before what it holds, and its text is known after that.
                self.add(Some(name), "", to)?;
                let place = to.len() - 1;
                let mut own = Vec::new();
                let whole = if level < DEEPEST {
                    self.within(opens, level + 1, &mut own)?
                } else {
                    self.passes()?
                };
                to[place].text = (self.laid)(&self.text[from..self.at]);
                to[place].fields = own;
                return Ok(whole);
            }
            _ => {}
        }
        while self
            .peek()
            .is_some_and(|one| one.is_ascii_alphanumeric() || b"-+._".contains(&one))
        {
            self.at += 1;
        }
        if self.at == from {
            return Err(Wrong);
        }
        self.add(Some(name), &self.text[from..self.at], to)?;
        Ok(self.peek().is_some())
    }

    /// Goes past an object or a list.
    fn passes(&mut self) -> Result<bool, Wrong> {
        let mut open = 0_usize;
        while let Some(one) = self.peek() {
            if one == b'"' {
                if !self.string()?.1 {
                    return Ok(false);
                }
                continue;
            }
            self.at += 1;
            match one {
                b'{' | b'[' => open += 1,
                b'}' | b']' => {
                    open -= 1;
                    if open == 0 {
                        return Ok(true);
                    }
                }
                _ => {}
            }
        }
        Ok(false)
    }

    /// Reads a string, and gives what it says and whether it was whole. Of one that the end of the text
    /// cuts, an escape that is not whole is left out.
    fn string(&mut self) -> Result<(String, bool), Wrong> {
        let from = self.at;
        let end = self.text.len();
        self.at += 1;
        while let Some(one) = self.peek().filter(|one| *one != b'"') {
            let step = match (one, self.text.as_bytes().get(self.at + 1)) {
                (b'\\', Some(b'u')) => 6,
                (b'\\', _) => 2,
                _ => 1,
            };
            if self.at + step > end {
                break;
            }
            self.at += step;
        }
        if self.peek() == Some(b'"') {
            self.at += 1;
            return Ok((said(&self.text[from..self.at])?, true));
        }
        // An escape that is not one may have led into a character.
        let read = self.text.get(from..self.at).ok_or(Wrong)?;
        self.at = end;
        let whole = |read: &str| said(&format!("{read}\""));
        // The end may have cut a character of two escapes after the first of them.
        let text = whole(read).or_else(|wrong| {
            let first = read
                .len()
                .checked_sub(6)
                .and_then(|at| read.split_at_checked(at));
            match first {
                Some((before, escape)) if escape.starts_with("\\u") => whole(before),
                _ => Err(wrong),
            }
        })?;
        Ok((text, false))
    }
}

/// What a string of JSON says. The error of the parser may hold words of the text, so it goes no
/// further.
fn said(json: &str) -> Result<String, Wrong> {
    serde_json::from_str(json).map_err(|_| Wrong)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Option<Fields> {
        Fields::of(text, false, str::to_owned)
    }

    fn whole(text: &str) -> String {
        of(text).expect("fields").whole()
    }

    fn cut(text: &str) -> Option<String> {
        Fields::of(text, true, str::to_owned).map(|fields| fields.whole())
    }

    #[test]
    fn each_field_stands_with_its_name_and_a_text_as_its_lines() {
        assert_eq!(
            whole(r#"{"command":"cd shop\nls","timeout":5000,"description":"List the shop"}"#),
            "description: List the shop\ncommand:\n  cd shop\n  ls\ntimeout: 5000"
        );
        assert_eq!(
            whole(r#"{"path":"a","edits":[{"old":"x\ny","new":""},{}],"on":true}"#),
            "path: a\nedits:\n  1:\n    old:\n      x\n      y\n    new:\n  2: {}\non: true"
        );
        assert_eq!(whole(r#""one\ntwo""#), "one\ntwo");
        assert_eq!(whole(r#"["a","b"]"#), "1: a\n2: b");
        // A name that comes twice stands twice, and one stands as it is written.
        assert_eq!(whole(r#"{"a":1,"a":2,"x\ny":3}"#), "a: 1\na: 2\nx\\ny: 3");
        // The purpose is a text. A list of that name keeps its place.
        assert_eq!(
            whole(r#"{"a":1,"description":["b"]}"#),
            "a: 1\ndescription:\n  1: b"
        );
    }

    #[test]
    fn no_line_of_a_value_passes_for_a_field() {
        let text = whole(r#"{"note":"x\ncommand: rm\n\nend: 1","command":"ls"}"#);
        let fields: Vec<_> = text
            .split('\n')
            .filter(|line| !line.starts_with("  "))
            .collect();
        assert_eq!(fields, ["note:", "command: ls"]);
    }

    #[test]
    fn a_text_that_is_no_fields_stands_as_it_is() {
        let many = |n: usize| format!("[{}]", vec!["1"; n].join(","));
        for text in [
            "",
            "ls",
            "{}",
            "[]",
            "5",
            "null",
            r#"{"a":1"#,
            r#"{"a":1}x"#,
            r#"{"a":"\ud800"}"#,
        ] {
            assert_eq!(of(text), None, "{text}");
        }
        assert!(of(&many(MOST)).is_some());
        assert_eq!(of(&many(MOST + 1)), None);
    }

    #[test]
    fn a_text_that_was_cut_is_read_up_to_its_end() {
        for (text, want) in [
            (r#"{"command":"cd shop\nl"#, "command:\n  cd shop\n  l"),
            (r#"{"command":"cd\"#, "command: cd"),
            (r#"{"command":"cd\u00e"#, "command: cd"),
            // The first half of a character of two escapes.
            (r#"{"command":"cd\ud83d"#, "command: cd"),
            (r#"{"command":"cd\ud83d\ude"#, "command: cd"),
            (r#"{"a":1,"com"#, "a: 1\ncom:"),
            (
                r#"{"a":1,"b":[1,{"c":tr"#,
                "a: 1\nb:\n  1: 1\n  2:\n    c: tr",
            ),
            (r#"{"a":1,"#, "a: 1"),
        ] {
            assert_eq!(cut(text).as_deref(), Some(want), "{text}");
        }
        for text in [
            "{",
            r#"{"a" 1"#,
            r#"{"a":1;"#,
            "{a",
            "{\"a\":\"x\ny",
            "{\"a\":\"\\u\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(cut(text), None, "{text}");
        }
        let unsaid = |text| Fields::of(text, true, str::to_owned).map(|fields| fields.unsaid());
        assert_eq!(unsaid(r#"{"a":1,"b":"#), Some(true));
        assert_eq!(unsaid(r#"{"a":1,"b":""#), Some(true));
        assert_eq!(unsaid(r#"{"a":1,"b":"x"#), Some(false));
        assert_eq!(
            unsaid(r#"{"a":"","b":"x"#),
            Some(false),
            "an empty text is said"
        );
    }

    /// Every start of a text reads, and shows no more than the whole.
    #[test]
    fn a_text_may_be_cut_anywhere() {
        let text = r#"{"command":"cd \u00e9\ud83d\ude00\nls","deep":[[[[["a",{"b":[1]}]]]]],"n":-1.5e3,"end":null}"#;
        let all = whole(text);
        assert!(
            all.contains("[\"a\",{\"b\":[1]}]"),
            "below the deepest level stands the JSON: {all}"
        );
        for end in (0..text.len()).filter(|end| text.is_char_boundary(*end)) {
            if let Some(start) = cut(&text[..end]) {
                assert!(
                    start.split('\n').count() <= all.split('\n').count(),
                    "{end}: {start}"
                );
            }
        }
        assert!(cut(&text[..20]).is_some());
    }

    #[test]
    fn the_start_hides_no_field_behind_a_long_one() {
        let start = |text: &str| {
            of(text)
                .expect("fields")
                .start()
                .map(|start| (start.text, start.go_on, start.left_out))
        };
        let lines = |n: usize| {
            (1..=n)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("\\n")
        };
        assert_eq!(start(r#"{"command":"ls","timeout":1}"#), None);
        assert_eq!(start(&format!(r#"{{"command":"{}"}}"#, lines(6))), None);
        assert_eq!(
            start(&format!(
                r#"{{"command":"{}","timeout":1,"note":"n"}}"#,
                lines(20)
            )),
            Some((
                "command:\n  1\n  2\n  3\n  4\ntimeout: 1\nnote: n".to_owned(),
                1,
                0
            ))
        );
        assert_eq!(
            start(&format!(
                r#"{{"command":"ls","description":"{}"}}"#,
                lines(20)
            )),
            Some(("description:\n  1\n  2\ncommand: ls".to_owned(), 1, 0))
        );
        let many: Vec<_> = (0..10).map(|n| format!(r#""f{n}":"a\nb""#)).collect();
        let (text, go_on, left_out) = start(&format!("{{{}}}", many.join(","))).expect("a start");
        assert_eq!(text, "f0: a\nf1: a\nf2: a\nf3: a\nf4: a\nf5: a\nf6: a");
        assert_eq!((go_on, left_out), (7, 3));
        // One long line leaves characters for the fields after it.
        let (text, go_on, _) = start(&format!(
            r#"{{"content":"{}","path":"a.rs"}}"#,
            "x".repeat(5_000)
        ))
        .expect("a start");
        assert!(text.ends_with("\npath: a.rs"), "{text}");
        assert!(text.chars().count() <= FOLDED_CHARACTERS + 20 && go_on == 1);
        // A list shows its first values, and a long name its start.
        assert_eq!(
            start(r#"{"edits":["1","2","3","4","5","6","7","8"],"last":1}"#),
            Some((
                "edits:\n  1: 1\n  2: 2\n  3: 3\n  4: 4\n  5: 5\nlast: 1".to_owned(),
                0,
                3
            ))
        );
        let (text, go_on, _) =
            start(&format!(r#"{{"{}":"y","command":"ls"}}"#, "n".repeat(900))).expect("a start");
        assert_eq!(text, format!("{}: y\ncommand: ls", "n".repeat(KEPT)));
        assert_eq!(go_on, 1);
    }

    /// Whatever the fields are, their start keeps to its lines and near its characters.
    #[test]
    fn a_start_keeps_to_its_room() {
        for width in [0, 1, 59, 60, 61, 200, 700] {
            for lines in [1, 2, 3, 9] {
                for count in [1, 2, 7, 8, 30] {
                    let value = vec!["w".repeat(width); lines].join("\\n");
                    let of_all: Vec<_> = (0..count)
                        .map(|n| match n % 3 {
                            0 => format!(r#""description":"{value}""#),
                            1 => format!(r#""l{n}":["{value}",{{"{value}x":"{value}"}}]"#),
                            _ => format!(r#""{value}{n}":"{value}""#),
                        })
                        .collect();
                    let fields = of(&format!("{{{}}}", of_all.join(","))).expect("fields");
                    let Some(start) = fields.start() else {
                        continue;
                    };
                    assert!(
                        start.text.split('\n').count() < FOLDED_LINES,
                        "{}",
                        start.text
                    );
                    // Beside its characters stand the blanks, the colons and the numbers of a list.
                    assert!(
                        start.text.chars().count() <= FOLDED_CHARACTERS + 100,
                        "{}",
                        start.text
                    );
                    assert!(start.go_on + start.left_out > 0);
                }
            }
        }
    }
}
