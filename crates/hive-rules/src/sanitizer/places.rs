//! The places of a JSON text that can be written over: the inside of each string, and each scalar
//! that is no string.

use std::ops::Range;

/// A string of a JSON text without its quotation marks, or a number, `true`, `false` or `null`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Token {
    pub(super) at: Range<usize>,
    /// Whether it is no string.
    pub(super) scalar: bool,
}

/// The strings, the names of members among them, and the scalars of a JSON text in their order, or
/// `None` where `text` is none.
///
/// A text is read as JSON where it begins as an object or an array does and holds nothing but the
/// marks, the strings and the scalars of JSON, or where the whole of it is one string that is closed,
/// or one scalar. The mark of the order of bytes that a file can begin with is no part of it. That
/// takes in more than JSON does: a text that was cut within, and several objects one after the other.
/// The grammar is not asked, since a text that breaks it is written over no worse for it.
pub(super) fn tokens(text: &[u8]) -> Option<Vec<Token>> {
    let mark = if text.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    let first = text[mark..]
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())?;
    let first = mark + first;
    let many = matches!(text[first], b'{' | b'[');
    let mut tokens = Vec::new();
    let mut at = first;
    while let Some(&byte) = text.get(at) {
        match byte {
            b'{' | b'}' | b'[' | b']' | b':' | b',' | b' ' | b'\n' | b'\r' | b'\t' => at += 1,
            b'"' => {
                let start = at + 1;
                let end = closed(text, start);
                tokens.push(Token {
                    at: start..end,
                    scalar: false,
                });
                at = end + 1;
            }
            _ => {
                let end = text[at..]
                    .iter()
                    .position(|byte| !byte.is_ascii_alphanumeric() && !b"+-.".contains(byte))
                    .map_or(text.len(), |length| at + length);
                if !scalar(&text[at..end]) {
                    return None;
                }
                tokens.push(Token {
                    at: at..end,
                    scalar: true,
                });
                at = end;
            }
        }
        if !many {
            // One string or one scalar is the whole of a text, or the text is no JSON. A text that
            // begins with a quotation mark which nothing closes is none.
            let rest = text.get(at..)?;
            #[cfg(test)]
            super::steps::count(rest.len());
            return rest.iter().all(u8::is_ascii_whitespace).then_some(tokens);
        }
    }
    Some(tokens)
}

/// Where the string that begins at `start` ends: at its closing quotation mark, or with the text.
fn closed(text: &[u8], start: usize) -> usize {
    let mut at = start;
    while let Some(&byte) = text.get(at) {
        match byte {
            b'"' => return at,
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
    text.len()
}

/// Whether `word` is a scalar: a word of JSON, or what begins as a number and holds nothing else.
fn scalar(word: &[u8]) -> bool {
    matches!(word, b"true" | b"false" | b"null")
        || matches!(word.first(), Some(b'-' | b'0'..=b'9'))
            && word
                .iter()
                .all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(byte))
}
