//! A reading of a JSON text that keeps where each value stands, so that setup adds and undo takes
//! out a span and leaves every other byte as it was.
//!
//! `serde_json` reads a value and forgets its bytes, and writing it back changes the spacing, the
//! order of the keys and the spelling of numbers and escapes. This reading keeps them: each value
//! is its span in the text, and each member of an object is the span of its key, its colon and its
//! value. It reads strict JSON, as the harness writes its settings files, and refuses the rest: a
//! comment, a comma before a closing bracket, a text that is not UTF-8, a control character in a
//! string, and a value nested deeper than [`DEPTH_MOST`]. A byte order mark before the value is
//! passed over and kept, as an editor of Windows may write one.
//!
//! The values that setup writes are rendered here as well ([`Write`]), in the way that the harness
//! writes its own settings: an object or an array with one item on each line, indented by the
//! file's own step, and a string escaped as JavaScript's `JSON.stringify` escapes it. A file that
//! the harness writes again therefore keeps Hive's entries byte for byte where its step and its
//! line ends are those of the harness.

use std::ops::Range;

/// The deepest nesting that the reading follows. A settings file nests five deep; the bound keeps a
/// text built to be deep from taking the stack.
pub const DEPTH_MOST: usize = 256;

/// A value of the text, by its span and what it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spanned {
    /// Where the value stands, from its first byte to the byte after its last.
    pub span: Range<usize>,
    /// What the value is.
    pub value: Shape,
}

/// What a value is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shape {
    /// An object, with its members in their order.
    Object(Vec<Member>),
    /// An array, with its items in their order.
    Array(Vec<Spanned>),
    /// A string, as it reads after its escapes. A lone surrogate of an escape reads as U+FFFD.
    String(String),
    /// A number, a boolean or `null`, which setup never needs to read.
    Other,
}

/// One member of an object.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// The key, as it reads after its escapes.
    pub key: String,
    /// Where the member stands, from the first byte of its key to the byte after its value.
    pub span: Range<usize>,
    /// The value.
    pub value: Spanned,
}

impl Spanned {
    /// The members of an object, or `None` for any other value.
    pub fn members(&self) -> Option<&[Member]> {
        match &self.value {
            Shape::Object(members) => Some(members),
            _ => None,
        }
    }

    /// The items of an array, or `None` for any other value.
    pub fn items(&self) -> Option<&[Spanned]> {
        match &self.value {
            Shape::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The text of a string, or `None` for any other value.
    pub fn text(&self) -> Option<&str> {
        match &self.value {
            Shape::String(text) => Some(text),
            _ => None,
        }
    }

    /// The members of an object that have this key, in their order.
    pub fn named<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Member> + 'a {
        self.members()
            .unwrap_or_default()
            .iter()
            .filter(move |member| member.key == key)
    }
}

/// How a file writes itself, so that Hive's entries are written alike.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Style {
    /// The indentation of one level, such as two spaces or a tab.
    pub indent: String,
    /// `\n` or `\r\n`.
    pub newline: &'static str,
    /// Whether the file breaks its lines at all. A file of one line gets its entries on that line.
    pub lines: bool,
}

/// Why a text is not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotJson {
    /// The byte where the reading stopped.
    pub at: usize,
}

/// The byte order mark of UTF-8.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Reads a text into its spans.
pub fn read(text: &[u8]) -> Result<Spanned, NotJson> {
    if let Err(error) = std::str::from_utf8(text) {
        return Err(NotJson {
            at: error.valid_up_to(),
        });
    }
    let mut reader = Reader {
        text,
        at: if text.starts_with(BOM) { BOM.len() } else { 0 },
        depth: 0,
    };
    reader.white();
    let value = reader.value()?;
    reader.white();
    if reader.at == text.len() {
        Ok(value)
    } else {
        Err(NotJson { at: reader.at })
    }
}

/// The style of a text: the white space before the first line that holds more than white space,
/// where it is spaces alone or tabs alone, or two spaces; and the line end of its first line, or
/// `\n` where it has none.
pub fn style(text: &[u8]) -> Style {
    let newline = match text.iter().position(|&byte| byte == b'\n') {
        Some(at) if at > 0 && text[at - 1] == b'\r' => "\r\n",
        _ => "\n",
    };
    let indent = text
        .split(|&byte| byte == b'\n')
        .skip(1)
        .find_map(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let lead = line
                .iter()
                .take_while(|&&byte| byte == b' ' || byte == b'\t')
                .count();
            let (white, rest) = line.split_at(lead);
            if rest.is_empty() {
                return None;
            }
            let plain = !white.is_empty()
                && (white.iter().all(|&byte| byte == b' ')
                    || white.iter().all(|&byte| byte == b'\t'));
            Some(plain.then(|| String::from_utf8_lossy(white).into_owned()))
        })
        .flatten()
        .unwrap_or_else(|| "  ".to_owned());
    Style {
        indent,
        newline,
        lines: text.contains(&b'\n'),
    }
}

/// The white space at the start of the line that holds the byte `at`.
pub fn line_indent(text: &[u8], at: usize) -> &[u8] {
    let start = text[..at]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |newline| newline + 1);
    let lead = text[start..]
        .iter()
        .take_while(|&&byte| byte == b' ' || byte == b'\t')
        .count();
    &text[start..start + lead]
}

/// A string as JSON writes it: in quotes, with `"`, `\` and the control characters escaped as
/// JavaScript's `JSON.stringify` escapes them, and every other character as it is.
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            c if u32::from(c) < 0x20 => quoted.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// A value that setup writes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Write {
    /// An object, with its members in this order.
    Object(Vec<(String, Write)>),
    /// An array.
    Array(Vec<Write>),
    /// A string.
    String(String),
    /// A number or a boolean, as its text.
    Plain(String),
}

impl Write {
    /// The value as JSON, laid out in `style`, where its first line stands at the indentation
    /// `base`: one item on each line, each a step deeper than its brackets, as the harness writes
    /// its settings. In a style of one line, every item stands on that line.
    pub fn render(&self, style: &Style, base: &str) -> String {
        let mut out = String::new();
        self.render_into(&mut out, style, base);
        out
    }

    fn render_into(&self, out: &mut String, style: &Style, base: &str) {
        let (open, close, items): (char, char, Vec<(Option<&str>, &Self)>) = match self {
            Self::String(text) => return out.push_str(&quote(text)),
            Self::Plain(text) => return out.push_str(text),
            Self::Object(members) => (
                '{',
                '}',
                members
                    .iter()
                    .map(|(key, value)| (Some(key.as_str()), value))
                    .collect(),
            ),
            Self::Array(items) => ('[', ']', items.iter().map(|item| (None, item)).collect()),
        };
        out.push(open);
        if items.is_empty() {
            out.push(close);
            return;
        }
        let inner = format!("{base}{}", style.indent);
        for (index, (key, value)) in items.into_iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            if style.lines {
                out.push_str(style.newline);
                out.push_str(&inner);
            }
            if let Some(key) = key {
                out.push_str(&quote(key));
                out.push_str(if style.lines { ": " } else { ":" });
            }
            value.render_into(out, style, &inner);
        }
        if style.lines {
            out.push_str(style.newline);
            out.push_str(base);
        }
        out.push(close);
    }

    /// The value as `serde_json` reads it, to compare it with a value of a file whatever its
    /// layout.
    pub fn value(&self) -> serde_json::Value {
        match self {
            Self::Object(members) => serde_json::Value::Object(
                members
                    .iter()
                    .map(|(key, value)| (key.clone(), value.value()))
                    .collect(),
            ),
            Self::Array(items) => serde_json::Value::Array(items.iter().map(Self::value).collect()),
            Self::String(text) => serde_json::Value::String(text.clone()),
            Self::Plain(text) => serde_json::from_str(text).unwrap_or(serde_json::Value::Null),
        }
    }
}

/// The value of a span as `serde_json` reads it, or `None` where it does not read.
pub fn value_at(text: &[u8], span: &Range<usize>) -> Option<serde_json::Value> {
    serde_json::from_slice(text.get(span.clone())?).ok()
}

/// A reader at a byte of the text.
struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn fail<T>(&self) -> Result<T, NotJson> {
        Err(NotJson { at: self.at })
    }

    /// Passes over white space as JSON counts it: space, tab, line feed and carriage return.
    fn white(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Result<(), NotJson> {
        if self.peek() == Some(byte) {
            self.at += 1;
            Ok(())
        } else {
            self.fail()
        }
    }

    fn value(&mut self) -> Result<Spanned, NotJson> {
        let start = self.at;
        let value = match self.peek() {
            Some(b'{') => self.nested(Self::object)?,
            Some(b'[') => self.nested(Self::array)?,
            Some(b'"') => Shape::String(self.string()?),
            Some(b't') => self.word(b"true")?,
            Some(b'f') => self.word(b"false")?,
            Some(b'n') => self.word(b"null")?,
            Some(b'-' | b'0'..=b'9') => self.number()?,
            _ => return self.fail(),
        };
        Ok(Spanned {
            span: start..self.at,
            value,
        })
    }

    fn nested(&mut self, read: fn(&mut Self) -> Result<Shape, NotJson>) -> Result<Shape, NotJson> {
        if self.depth >= DEPTH_MOST {
            return self.fail();
        }
        self.depth += 1;
        let shape = read(self);
        self.depth -= 1;
        shape
    }

    fn object(&mut self) -> Result<Shape, NotJson> {
        self.eat(b'{')?;
        self.white();
        let mut members = Vec::new();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Shape::Object(members));
        }
        loop {
            let start = self.at;
            if self.peek() != Some(b'"') {
                return self.fail();
            }
            let key = self.string()?;
            self.white();
            self.eat(b':')?;
            self.white();
            let value = self.value()?;
            members.push(Member {
                key,
                span: start..self.at,
                value,
            });
            self.white();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.white();
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Shape::Object(members));
                }
                _ => return self.fail(),
            }
        }
    }

    fn array(&mut self) -> Result<Shape, NotJson> {
        self.eat(b'[')?;
        self.white();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Shape::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.white();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.white();
                }
                Some(b']') => {
                    self.at += 1;
                    return Ok(Shape::Array(items));
                }
                _ => return self.fail(),
            }
        }
    }

    fn word(&mut self, word: &[u8]) -> Result<Shape, NotJson> {
        if self.text[self.at..].starts_with(word) {
            self.at += word.len();
            Ok(Shape::Other)
        } else {
            self.fail()
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Result<Shape, NotJson> {
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return self.fail(),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return self.fail();
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                return self.fail();
            }
        }
        Ok(Shape::Other)
    }

    fn hex4(&mut self) -> Result<u32, NotJson> {
        let digits = self
            .text
            .get(self.at..self.at + 4)
            .ok_or(NotJson { at: self.at })?;
        let mut value = 0;
        for &digit in digits {
            let nibble = char::from(digit)
                .to_digit(16)
                .ok_or(NotJson { at: self.at })?;
            value = value * 16 + nibble;
        }
        self.at += 4;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, NotJson> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            let Some(byte) = self.peek() else {
                return self.fail();
            };
            match byte {
                b'"' => {
                    self.at += 1;
                    // The text is UTF-8, checked before the reading, and every escape gives UTF-8.
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                b'\\' => {
                    self.at += 1;
                    let escaped = self.peek().ok_or(NotJson { at: self.at })?;
                    self.at += 1;
                    let c = match escaped {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode()?,
                        _ => return Err(NotJson { at: self.at - 1 }),
                    };
                    let mut buffer = [0; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                }
                0..0x20 => return self.fail(),
                _ => {
                    out.push(byte);
                    self.at += 1;
                }
            }
        }
    }

    /// The character of a `\u` escape, after the `u`: a pair of surrogates is one character, and a
    /// lone surrogate, which JavaScript reads and Rust cannot hold, is U+FFFD.
    fn unicode(&mut self) -> Result<char, NotJson> {
        let first = self.hex4()?;
        if (0xD800..0xDC00).contains(&first) && self.text[self.at..].starts_with(b"\\u") {
            let back = self.at;
            self.at += 2;
            let second = self.hex4()?;
            if (0xDC00..0xE000).contains(&second) {
                let joined = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                return Ok(char::from_u32(joined).unwrap_or('\u{FFFD}'));
            }
            self.at = back;
        }
        Ok(char::from_u32(first).unwrap_or('\u{FFFD}'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(text: &str) -> Spanned {
        read(text.as_bytes()).unwrap_or_else(|why| panic!("{text:?} reads: {why:?}"))
    }

    #[test]
    fn each_value_and_member_stands_at_its_span() {
        let text = "{\n  \"a\" : [1, \"two\", {\"b\":null}],\r\n\t\"c\": -0.5e+3\n}";
        let root = spans(text);
        assert_eq!(root.span, 0..text.len());
        let members = root.members().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(
            &text[members[0].span.clone()],
            "\"a\" : [1, \"two\", {\"b\":null}]"
        );
        assert_eq!(&text[members[1].span.clone()], "\"c\": -0.5e+3");
        let items = members[0].value.items().unwrap();
        assert_eq!(&text[items[1].span.clone()], "\"two\"");
        assert_eq!(items[1].text(), Some("two"));
        assert_eq!(&text[items[2].span.clone()], "{\"b\":null}");
        assert_eq!(root.named("c").count(), 1);
    }

    #[test]
    fn escapes_read_as_their_characters() {
        let root = spans(r#"{"\u0068ooks": "a\"b\\c\/d\n\u00e9\ud83d\ude00\ud800x"}"#);
        let member = &root.members().unwrap()[0];
        assert_eq!(member.key, "hooks");
        assert_eq!(
            member.value.text(),
            Some("a\"b\\c/d\n\u{e9}\u{1F600}\u{FFFD}x")
        );
    }

    #[test]
    fn what_is_not_strict_json_is_refused_where_it_stops() {
        for (text, at) in [
            ("", 0),
            ("{", 1),
            ("{\"a\":1,}", 7),
            ("[1,]", 3),
            ("{\"a\":1} // a comment", 8),
            ("{\"a\":01}", 6),
            ("{\"a\":1.}", 7),
            ("{\"a\":\"\t\"}", 6),
            ("{a:1}", 1),
            ("{\"a\":nulL}", 5),
            ("{\"a\":\"\\x\"}", 7),
            ("{\"a\":1}{}", 7),
        ] {
            assert_eq!(read(text.as_bytes()), Err(NotJson { at }), "{text:?}");
        }
        assert_eq!(read(b"{\"a\":\"\xff\"}"), Err(NotJson { at: 6 }));
        let deep = "[".repeat(DEPTH_MOST + 1) + &"]".repeat(DEPTH_MOST + 1);
        assert!(read(deep.as_bytes()).is_err());
        let deepest = "[".repeat(DEPTH_MOST) + &"]".repeat(DEPTH_MOST);
        assert!(read(deepest.as_bytes()).is_ok());
    }

    #[test]
    fn a_byte_order_mark_is_passed_over_and_kept_outside_the_value() {
        let text = b"\xEF\xBB\xBF{\"a\": 1}\n";
        let root = read(text).unwrap();
        assert_eq!(root.span, 3..11);
    }

    #[test]
    fn the_style_is_that_of_the_first_indented_line() {
        let two = style(b"{\n  \"a\": {\n    \"b\": 1\n  }\n}\n");
        assert_eq!(
            (two.indent.as_str(), two.newline, two.lines),
            ("  ", "\n", true)
        );
        let tab = style(b"{\r\n\t\"a\": 1\r\n}");
        assert_eq!((tab.indent.as_str(), tab.newline), ("\t", "\r\n"));
        let four = style(b"{\n\n    \"a\": 1\n}");
        assert_eq!(four.indent, "    ");
        let mixed = style(b"{\n \t\"a\": 1\n}");
        assert_eq!(mixed.indent, "  ");
        let one = style(b"{\"a\": 1}");
        assert_eq!(
            (one.indent.as_str(), one.newline, one.lines),
            ("  ", "\n", false)
        );
    }

    #[test]
    fn a_value_is_rendered_as_the_harness_writes_its_settings() {
        let value = Write::Object(vec![
            ("type".into(), Write::String("command".into())),
            (
                "args".into(),
                Write::Array(vec![Write::String("a\"b".into())]),
            ),
            ("none".into(), Write::Array(vec![])),
            ("async".into(), Write::Plain("true".into())),
        ]);
        let style = Style {
            indent: "  ".into(),
            newline: "\n",
            lines: true,
        };
        assert_eq!(
            value.render(&style, "  "),
            "{\n    \"type\": \"command\",\n    \"args\": [\n      \"a\\\"b\"\n    ],\n    \"none\": [],\n    \"async\": true\n  }"
        );
        let one = Style {
            lines: false,
            ..style
        };
        assert_eq!(
            value.render(&one, ""),
            "{\"type\":\"command\",\"args\":[\"a\\\"b\"],\"none\":[],\"async\":true}"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&value.render(&one, "")).unwrap(),
            value.value()
        );
    }

    #[test]
    fn a_string_is_quoted_as_json_stringify_quotes_it() {
        assert_eq!(
            quote("C:\\Program Files\\h\u{e9}ve\t\"x\"\u{1}"),
            "\"C:\\\\Program Files\\\\h\u{e9}ve\\t\\\"x\\\"\\u0001\""
        );
        assert_eq!(
            read(quote("\u{7f}/\u{2028}").as_bytes()).unwrap().text(),
            Some("\u{7f}/\u{2028}")
        );
    }
}
