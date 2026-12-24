//! Where a handle ends in a text. A handle that is put in the place of a value can stand right beside
//! a sign that belongs to one, as in `<value>-old`, and would then read as the handle of another
//! secret. There it stands in square brackets, `[vault:acme/reports-db]-old`: no name of a secret holds
//! one, and JSON writes none with an escape.
//!
//! What stood beside the value can begin like a handle itself, as in `vault:acme/x<value>`, and becomes
//! `vault:acme/x[vault:acme/reports-db]`. So whoever reads handles takes one that stands in brackets, and
//! one by itself only where neither a sign of a handle nor the bracket of another stands beside it: no
//! `]` before it and no `[` behind it. A handle that is written beside one of these takes its own.
//!
//! The signs are those of a handle, in capitals too: a letter or a digit of ASCII, `-`, `_`, `/` and
//! `:`. One that is written with an escape counts, since whoever takes the escapes out of the text
//! reads it, and one that only ends an escape, as the `4` of `\u00e4`, does not: a folder is known by
//! its text, which has to come out the same in whatever way JSON wrote it. Behind the value brackets
//! stand also where the answer hangs on how the text is read, as at the backslash of `\src`. A line end
//! and a tab end a handle.

use std::borrow::Cow;

use super::views::{Escapes, View};

/// How many bytes on each side of a handle are looked at.
const NEAR: usize = 64;

/// `handle` as it stands in a text between `before`, all that stands before it, and `behind`, all that
/// comes after it: by itself, or in square brackets where it would read as another one with what stands
/// right beside it.
pub fn handle_between<'h>(before: &[u8], handle: &'h str, behind: &[u8]) -> Cow<'h, str> {
    if ends_in_a_sign(before) || begins_with_a_sign(behind) {
        Cow::Owned(format!("[{handle}]"))
    } else {
        Cow::Borrowed(handle)
    }
}

/// Whether a sign of a handle, or the end of one in brackets, is the last of a text, once its escapes
/// with a backslash are taken out. One of an address stays, and brackets stand for its last digit.
fn ends_in_a_sign(before: &[u8]) -> bool {
    let near = taken_out(&before[before.len().saturating_sub(NEAR)..]);
    near.last()
        .is_some_and(|&last| is_sign(last) || last == b']')
}

/// Whether a sign of a handle, or the beginning of one in brackets, is the first of a text, once its
/// escapes are taken out, or whether it begins with an escape that does not read.
fn begins_with_a_sign(behind: &[u8]) -> bool {
    let mut near = taken_out(&behind[..behind.len().min(NEAR)]);
    // Each step takes at least one byte away.
    while near.first() == Some(&b'%')
        && let Some(view) = View::of(&near, Escapes::Percent)
    {
        near = taken_out(&view.text);
    }
    near.first()
        .is_some_and(|&first| is_sign(first) || matches!(first, b'[' | b'\\' | b'%'))
}

/// `text` with its escapes with a backslash taken out, layer by layer as whoever reads it does, until
/// none is left. So a string comes out the same in whatever way JSON wrote it.
fn taken_out(text: &[u8]) -> Vec<u8> {
    let mut text = text.to_vec();
    while let Some(view) = View::of(&text, Escapes::Backslash) {
        text = view.text;
    }
    text
}

/// Whether a handle can hold the byte.
fn is_sign(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'/' | b':')
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_core::handle::Handle;

    use super::super::mask::{Masked, mask};
    use super::super::tests::Planted;
    use super::super::views::{Escapes, View};
    use super::is_sign;

    const HANDLE: &str = "vault:acme/reports-db";
    const VALUE: &str = "Planted value 01";

    /// `text` with the value in the place of `<>`, masked.
    fn masked(text: &str) -> String {
        let came = text.replace("<>", VALUE);
        match mask(came.as_bytes(), &Planted::one(VALUE)) {
            Masked::Rewritten(rewritten) => {
                String::from_utf8(rewritten.into_text()).expect("a text")
            }
            other => panic!("{came}: {other:?}"),
        }
    }

    /// The text, and each text that is read where escapes are taken out of it.
    fn read(text: &str) -> BTreeSet<Vec<u8>> {
        let mut read = BTreeSet::new();
        let mut left = vec![text.as_bytes().to_vec()];
        while let Some(text) = left.pop() {
            let kinds = [Escapes::Backslash, Escapes::Percent, Escapes::Quotes];
            left.extend(
                kinds
                    .iter()
                    .filter_map(|&kind| Some(View::of(&text, kind)?.text)),
            );
            read.insert(text);
        }
        read
    }

    /// The handles that a reader takes of a text, as the page says it, in whatever way the escapes of the
    /// text are taken out: each word of signs that is one, unless the bracket of another stands beside it.
    fn handles(text: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for text in read(text) {
            let mut from = 0;
            for word in text.split(|&byte| !is_sign(byte)) {
                let (before, behind) = (&text[..from], &text[from + word.len()..]);
                from += word.len() + 1;
                let beside = before.ends_with(b"]") || behind.starts_with(b"[");
                let handle = String::from_utf8(word.to_vec()).map(Handle::try_from);
                found.extend(handle.ok().and_then(Result::ok).filter(|_| !beside));
            }
        }
        found.into_iter().map(String::from).collect()
    }

    #[test]
    fn a_handle_beside_a_sign_of_one_stands_in_brackets() {
        for (text, now) in [
            ("<>-old", "[H]-old"),
            ("<>_2 <>", "[H]_2 H"),
            ("<>OLD", "[H]OLD"),
            ("a<>", "a[H]"),
            ("vault:<>", "vault:[H]"),
            ("vault:acme/<>", "vault:acme/[H]"),
            ("https://host/<>/hook", "https://host/[H]/hook"),
            ("https://ann:<>@host", "https://ann:[H]@host"),
            (r"C:\srv\<>\src", r"C:\srv\[H]\src"),
            ("<><>", "[H][H]"),
            ("vault:acme/x<>", "vault:acme/x[H]"),
            ("<>[0]", "[H][0]"),
            ("[1]<>", "[1][H]"),
            ("?a=<>%5B0]", "?a=[H]%5B0]"),
            (r#"{"a":"\u005d<>\u005b"}"#, r#"{"a":"\u005d[H]\u005b"}"#),
            (r#"{"a":"<>-old"}"#, r#"{"a":"[H]-old"}"#),
            (r#"{"a":"<>\/src"}"#, r#"{"a":"[H]\/src"}"#),
            (r#"{"a":"<>\u002dold"}"#, r#"{"a":"[H]\u002dold"}"#),
            (r#"{"a":"<>\\u002dold"}"#, r#"{"a":"[H]\\u002dold"}"#),
            ("?a=<>%2Dold", "?a=[H]%2Dold"),
            ("?a=<>%252Dold", "?a=[H]%252Dold"),
            ("?a=<>%5Cu002dold", "?a=[H]%5Cu002dold"),
            ("<>% of it", "[H]% of it"),
            ("?a=b%2D<>", "?a=b%2D[H]"),
            (r#"{"a":"b\u002d<>"}"#, r#"{"a":"b\u002d[H]"}"#),
            (r#"{"a":"\nold<>"}"#, r#"{"a":"\nold[H]"}"#),
            (r#"{"a":"b\\u002d<>"}"#, r#"{"a":"b\\u002d[H]"}"#),
        ] {
            assert_eq!(masked(text), now.replace('H', HANDLE), "{text}");
        }
    }

    /// Of two values side by side each stands in brackets, also where the second begins with no sign of
    /// a handle, or the first ends in none.
    #[test]
    fn two_handles_side_by_side_are_told_apart() {
        for (first, second) in [
            (VALUE, "(planted value 02"),
            ("planted value 03)", "Planted value 02"),
        ] {
            let finder = Planted::new(&[(first, HANDLE), (second, "vault:b/c")]);
            let Masked::Rewritten(now) = mask(format!("{first}{second}.").as_bytes(), &finder)
            else {
                panic!("both are found");
            };
            let now = String::from_utf8(now.into_text()).expect("a text");
            assert_eq!(now, format!("[{HANDLE}][vault:b/c]."));
        }
    }

    #[test]
    fn a_handle_that_ends_by_itself_stands_as_it_is() {
        for text in [
            "<>",
            "login --key=<> <>, (<>) <>. '<>' \"<>\"\n<>\t<>",
            "?a=<>&b=<>",
            "?a=<>%20b",
            r#"{"<>":["<>","one\n<>\r\n\t<>\n"]}"#,
            r#""{\"a\":\"one\\n<>\\n\",\"b\":\"<>\"}""#,
            "ä<>ä",
            r#"{"a":"\u00e4<>\u00e4","b":"\ud83d\ude00<>","c":"\b<>\f","d":"\u003c<>\u003e"}"#,
            r"C:\srv\<>",
            // Through more layers than one.
            r#"{"a":"\\\\u00e4<>"}"#,
            r"<>\\\\\\\\\\\\\\\\n",
            "?a=<>%25252520b",
            "?a=<>%5Cu0020b",
        ] {
            assert_eq!(masked(text), text.replace("<>", HANDLE), "{text}");
        }
    }

    /// A folder and an id are known by their text, so the text of a string comes out the same in
    /// whatever way JSON wrote what stands beside the value.
    #[test]
    fn one_text_takes_one_form_however_json_writes_it() {
        let ways = |sign: char| {
            let plain = serde_json::to_string(&sign).expect("JSON");
            let mut units = [0; 2];
            let units = sign.encode_utf16(&mut units);
            let lower: String = units.iter().map(|unit| format!("\\u{unit:04x}")).collect();
            let upper: String = units.iter().map(|unit| format!("\\u{unit:04X}")).collect();
            [plain[1..plain.len() - 1].to_owned(), lower, upper]
        };
        for sign in ('\0'..='\u{7f}').chain(['\u{e4}', '\u{1f600}']) {
            // By itself, beside a letter, and beside backslashes of the text.
            for more in ["", "a", r"\\", r"\\\\\\"] {
                for text in ["<more><sign><>", "<><sign><more>", "<><more><sign>"] {
                    let read = ways(sign).map(|written| {
                        let text = text.replace("<more>", more).replace("<sign>", &written);
                        let now = masked(&format!("[\"{text}\"]"));
                        serde_json::from_str::<[String; 1]>(&now).expect("JSON")
                    });
                    assert_eq!(BTreeSet::from(read.clone()).len(), 1, "{read:?}");
                }
            }
        }
        assert_eq!(masked(r#"["b\/<>"]"#), r#"["b\/[H]"]"#.replace('H', HANDLE));
    }

    /// Whatever stands beside a value, whoever reads handles out of the masked text finds the one that
    /// was put there, and no other.
    #[test]
    fn no_sign_beside_a_handle_makes_another_one_of_it() {
        let signs = ('\0'..='\u{7f}').map(String::from);
        let signs: Vec<String> = signs.chain(["ä".to_owned(), String::new()]).collect();
        let written = |byte: u8| {
            [
                format!("\\u{byte:04x}"),
                format!("\\u{byte:04X}"),
                format!("\\x{byte:02x}"),
                format!("%{byte:02X}"),
                format!("\\{}", char::from(byte)),
                format!("\\\\u{byte:04x}"),
                format!("%25{byte:02x}"),
                format!("\\u%30%30{byte:02x}"),
                format!("%{:02X}{:02x}", b'%', byte),
                format!("%{}%{:02X}", byte >> 4, b'0' + (byte & 7)),
            ]
        };
        let mut fronts = signs.clone();
        fronts.extend((b' '..0x7f).flat_map(written));
        // Each backslash takes the next one out, layer by layer.
        let run = |many: usize| ["u0062", "u00e4", "b"].map(|end| r"\".repeat(many) + end);
        fronts.extend((0..=12).flat_map(run));
        fronts.extend(["vault:", "vault:acme/", "vault:acme/x", "vault"].map(str::to_owned));
        let backs = signs.into_iter().chain((b' '..0x7f).flat_map(written));
        let backs: Vec<String> = backs.chain((0..=12).flat_map(run)).collect();
        let holds = |before: &str, behind: &str| {
            let now = masked(&format!("{before}<>{behind}old"));
            let found = handles(&now);
            assert_eq!(found, BTreeSet::from([HANDLE.to_owned()]), "{now}");
        };
        for before in &fronts {
            for behind in ["", " ", "-", "/", "[", "vault:b/"] {
                holds(before, behind);
            }
        }
        for behind in &backs {
            for before in ["", " ", "/", "]", "vault:acme/", "vault:acme/x"] {
                holds(before, behind);
            }
        }
    }
}
