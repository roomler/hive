//! The masking of a text, against a finder that finds planted values as the matcher of the vault
//! does: in plain, in base64 at each offset with its margin, in hexadecimal digits and as an address
//! holds them. Every value is invented.

use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::handle::{Handle, SecretRef};
use hive_core::strategy::config;
use proptest::prelude::*;
use proptest::sample::{Index, select};
use serde_json::{Value, json};

use super::mask::{BARE, LAYERS, Share, WORK, WORK_LEAST, search};
use super::places::{Token, tokens};
use super::steps;
use super::views::{Escapes, LONGEST, View, around};
use super::{Finder, Hit, Masked, Place, Rewritten, Why, mask};

/// A value with a quotation mark, a backslash before a letter that is an escape, and a letter past
/// ASCII.
const ODD: &str = "pl\"nt\\ed-välue-07";

/// A value of letters and digits.
const EVEN: &str = "planted0value0one";

const HANDLE: &str = "vault:acme/reports-db";

pub(super) fn handle(text: &str) -> SecretRef {
    let handle =
        Handle::try_from(text.to_owned()).unwrap_or_else(|why| panic!("{text} is a handle: {why}"));
    SecretRef::Handle { handle }
}

pub(super) fn pattern(name: &str) -> SecretRef {
    SecretRef::Pattern {
        pattern: name
            .parse()
            .unwrap_or_else(|why| panic!("{name} is a name: {why}")),
        project: None,
    }
}

fn base64(bytes: &[u8]) -> Vec<u8> {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    for group in bytes.chunks(3) {
        let bits = group
            .iter()
            .chain(&[0, 0])
            .take(3)
            .fold(0_usize, |bits, &byte| bits << 8 | usize::from(byte));
        for (at, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if at <= group.len() {
                DIGITS[bits >> shift & 63]
            } else {
                b'='
            });
        }
    }
    out
}

fn hex(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .flat_map(|byte| format!("{byte:02x}").into_bytes())
        .collect()
}

/// The bytes as the strictest encoder of an address writes them.
fn address(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .flat_map(|&byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => vec![byte],
            _ => format!("%{byte:02X}").into_bytes(),
        })
        .collect()
}

/// The characters of base64 that a value alone decides where it stands `offset` bytes into a group
/// of three.
fn decided(value: &[u8], offset: usize) -> Vec<u8> {
    let mut group = vec![0; offset];
    group.extend_from_slice(value);
    let whole = group.len() * 8 / 6;
    base64(&group)[(offset * 8).div_ceil(6)..whole].to_vec()
}

/// Finds planted values, and counts the bytes that it was asked about.
#[derive(Default)]
pub(super) struct Planted {
    /// The bytes that are found, how far a hit reaches beside them, and the secret.
    forms: Vec<(Vec<u8>, usize, SecretRef)>,
    asked: AtomicUsize,
}

impl Planted {
    /// How many bytes it was asked about until now.
    pub(super) fn asked(&self) -> usize {
        self.asked.load(Ordering::Relaxed)
    }

    pub(super) fn new(values: &[(&str, &str)]) -> Self {
        values
            .iter()
            .fold(Self::default(), |planted, (value, name)| {
                let value = value.as_bytes();
                let secret = handle(name);
                let mut forms = planted.forms;
                forms.push((value.to_vec(), 0, secret.clone()));
                forms.push((hex(value), 0, secret.clone()));
                let address = address(value);
                if address != value {
                    forms.push((address, 0, secret.clone()));
                }
                for offset in 0..3 {
                    forms.push((decided(value, offset), 3, secret.clone()));
                }
                Self { forms, ..planted }
            })
    }

    pub(super) fn one(value: &str) -> Self {
        Self::new(&[(value, HANDLE)])
    }

    /// Finds `text` as the pattern `name` does.
    pub(super) fn and_pattern(mut self, text: &str, name: &str) -> Self {
        self.forms
            .push((text.as_bytes().to_vec(), 0, pattern(name)));
        self
    }
}

impl Finder for Planted {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        self.asked.fetch_add(text.len(), Ordering::Relaxed);
        let mut hits = Vec::new();
        for (form, beside, secret) in &self.forms {
            for start in places_of(text, form) {
                hits.push(Hit {
                    start: start.saturating_sub(*beside),
                    end: (start + form.len() + beside).min(text.len()),
                    secret: secret.clone(),
                });
            }
        }
        // One hit for each run of those of a handle that overlap, as the matcher gives them.
        hits.sort_by_key(|hit| (hit.start, hit.end));
        let mut joined: Vec<Hit> = Vec::new();
        for hit in hits {
            let before = joined
                .iter_mut()
                .rev()
                .find(|last| last.secret == hit.secret);
            match before {
                Some(last)
                    if matches!(hit.secret, SecretRef::Handle { .. }) && hit.start < last.end =>
                {
                    last.end = last.end.max(hit.end);
                }
                _ => joined.push(hit),
            }
        }
        joined
    }

    fn longest(&self) -> usize {
        self.forms
            .iter()
            .map(|(form, beside, _)| form.len() + 2 * beside)
            .max()
            .unwrap_or(0)
    }
}

/// Where `form` stands in `text`.
fn places_of(text: &[u8], form: &[u8]) -> Vec<usize> {
    text.windows(form.len())
        .enumerate()
        .filter(|(_, window)| *window == form)
        .map(|(at, _)| at)
        .collect()
}

fn rewritten(text: &[u8], finder: &dyn Finder) -> Rewritten {
    match mask(text, finder) {
        Masked::Rewritten(rewritten) => rewritten,
        other => panic!("{:?} is {other:?}", String::from_utf8_lossy(text)),
    }
}

/// Why `text` is held, and what was found in it.
fn held(text: &[u8], finder: &dyn Finder) -> (Why, Vec<SecretRef>) {
    match mask(text, finder) {
        Masked::Held(held) => (held.why(), held.found().to_vec()),
        other => panic!("{:?} is {other:?}", String::from_utf8_lossy(text)),
    }
}

fn masked(text: &str, finder: &dyn Finder) -> String {
    String::from_utf8(rewritten(text.as_bytes(), finder).text)
        .unwrap_or_else(|why| panic!("{text} stays UTF-8: {why}"))
}

/// `inner` as the text of a string of JSON, `depth` strings deep.
fn nested(inner: &str, depth: usize) -> String {
    (0..depth).fold(inner.to_owned(), |inner, _| Value::from(inner).to_string())
}

#[test]
fn a_text_without_a_value_is_clean() {
    let finder = Planted::one(EVEN);
    for text in [
        "",
        "a line",
        "{\"a\":\"b\\n\"}",
        "\\",
        "%",
        "%2",
        "\\u12",
        "\\ud800",
    ] {
        assert_eq!(mask(text.as_bytes(), &finder), Masked::Clean, "{text}");
    }
}

#[test]
fn a_finder_that_finds_nothing_in_any_text_is_not_asked() {
    let finder = Planted::default();
    assert_eq!(mask(b"{\"a\":\"\\n\"}", &finder), Masked::Clean);
    assert_eq!(finder.asked.load(Ordering::Relaxed), 0);
}

#[test]
fn a_value_gives_way_to_its_handle_and_the_place_is_named() {
    let finder = Planted::one(EVEN);
    let text = format!("a {EVEN} b {EVEN}");
    let rewritten = rewritten(text.as_bytes(), &finder);
    assert_eq!(
        rewritten.text,
        format!("a {HANDLE} b {HANDLE}").into_bytes()
    );
    let place = |was, at| Place {
        was,
        at,
        secrets: vec![handle(HANDLE)],
    };
    assert_eq!(
        rewritten.places,
        [place(2..19, 2..23), place(22..39, 26..47)]
    );
}

#[test]
fn a_value_with_escapes_is_found_at_every_depth_of_json() {
    let finder = Planted::one(ODD);
    for depth in 0..5 {
        let text = nested(&format!("it is {ODD}."), depth);
        assert_eq!(
            masked(&text, &finder),
            nested(&format!("it is {HANDLE}."), depth),
            "{depth} strings deep"
        );
    }
}

#[test]
fn a_value_is_found_in_the_escapes_of_a_program_and_of_an_id() {
    let finder = Planted::one(ODD);
    for text in [
        r#"pl\"nt\\ed-välue-07"#,
        r"pl\x22nt\x5ced-v\u00e4lue-07",
        r"\u0070l\u0022nt\u005Ced-v\u00E4lue-07",
        "pl%22nt%5Ced-v%C3%A4lue-07",
        "%70l%22nt%5ced-v%c3%a4lue-07",
        "pl%5C%22nt%5C%5Ced-v%C3%A4lue-07",
        r"pl%22nt%5Ced-v\u0025C3\u0025A4lue-07",
    ] {
        assert_eq!(masked(text, &finder), HANDLE, "{text}");
    }
    let finder = Planted::one("it's $a & planted");
    assert_eq!(masked(r"it\'s\ \$a\ \&\ planted", &finder), HANDLE);
    let finder = Planted::one("smile-\u{1f600}-smile");
    assert_eq!(masked(r"smile-\ud83d\ude00-smile", &finder), HANDLE);
    // The first half of a character stands alone, and takes nothing of the escape after it.
    let finder = Planted::one("\u{ff21}planted-value");
    assert_eq!(
        masked(r"\ud800\uff21planted-value", &finder),
        format!(r"\ud800[{HANDLE}]")
    );
    let finder = Planted::one("tab\tline\nfeed\rback\u{8}form\u{c}");
    assert_eq!(masked(r"tab\tline\nfeed\rback\bform\f", &finder), HANDLE);
}

#[test]
fn an_escape_that_a_hit_cuts_goes_whole() {
    let finder = Planted::one("0041planted-value");
    assert_eq!(
        masked(r#"{"a":"\u0041planted-value"}"#, &finder),
        format!(r#"{{"a":"{HANDLE}"}}"#)
    );
    let finder = Planted::one("nplanted-value\\");
    assert_eq!(
        masked(r#"{"a":"\nplanted-value\\"}"#, &finder),
        format!(r#"{{"a":"{HANDLE}"}}"#)
    );
}

#[test]
fn a_separator_before_a_value_stays_where_it_reads_as_an_escape() {
    // `\f` is an escape of the path once the escapes of JSON are taken out, and none of it.
    let finder = Planted::one("fern-planted-value");
    assert_eq!(
        masked(r#"{"a":"C:\\dev\\fern-planted-value\\b"}"#, &finder),
        format!(r#"{{"a":"C:\\dev\\{HANDLE}\\b"}}"#)
    );
    assert_eq!(
        masked(r"C:\dev\fern-planted-value\b", &finder),
        format!(r"C:\dev\{HANDLE}\b")
    );
}

#[test]
fn a_value_whose_backslash_stands_bare_beside_an_escape_of_an_id_is_found() {
    // An id of a harness keeps a backslash and writes the space and the letter as `%XX`.
    let finder = Planted::one("pl\\nted välue");
    assert_eq!(masked("pl\\nted%20v%C3%A4lue", &finder), HANDLE);
    assert_eq!(
        masked(r#"{"id":"pl\\nted%20v%C3%A4lue"}"#, &finder),
        format!(r#"{{"id":"{HANDLE}"}}"#)
    );
}

#[test]
fn a_value_whose_every_character_is_written_through_many_layers_is_found() {
    // Each character stands behind a backslash that fourteen layers give, in more bytes than a hit
    // takes, and the text around it holds escapes far from it.
    let finder = Planted::one(EVEN);
    let written = |byte: u8| format!("\\{}x{byte:02x}", "u005c".repeat(LAYERS - 2));
    assert!(written(b'a').len() > finder.longest() + 12);
    let value: String = EVEN.bytes().map(written).collect();
    let far = "far ".repeat(100);
    let text = format!("\\n{far}{value}{far}\\n");
    assert_eq!(
        masked(&text, &finder),
        format!("\\n{far}[{HANDLE}]{far}\\n")
    );
}

#[test]
fn a_value_beside_a_long_run_of_backslashes_is_found() {
    // The value begins with a line end, whose backslash an escape of a percent sign gives, after a
    // run of pairs of backslashes that is longer than a part of the layer reaches.
    for value in ["\nplanted-value", "\nplanted-valued"] {
        let finder = Planted::default().and_pattern(value, "line");
        for run in [0, 1, 50, 400] {
            let text = format!("{}%5Cn{}", r"\\".repeat(run), &value[1..]);
            let whole = masked(&text, &finder);
            assert!(
                whole.ends_with("[masked: looks like line]"),
                "{run}: {whole}"
            );
        }
    }
}

#[test]
fn the_parts_around_escapes_are_as_wide_as_they_are_asked_for() {
    assert_eq!(around(b"no sign", 9), []);
    assert_eq!(around(br"0123\n6789%ab", 2), [(2, 7), (8, 13)]);
    assert_eq!(around(br"0123\n6789%ab", 3), [(1, 13)]);
    assert_eq!(around(br"\\", 0), [(0, 2)]);
    let view = View::of(br"0123\x416789\n", Escapes::Backslash).expect("an escape");
    assert_eq!(view.beside(1), [(3, 6), (8, 10)]);
    assert_eq!(view.beside(2), [(2, 10)]);
}

/// An address that holds an address writes each sign of the inner one again, so a value in it is
/// written twice, and an encoder leaves the signs that it holds for safe.
#[test]
fn a_value_in_an_address_inside_an_address_is_found() {
    let finder = Planted::one("Key+With/Slash 99*é");
    let once = "Key%2BWith/Slash%2099*%C3%A9";
    let mut text = once.to_owned();
    for depth in 1..=LAYERS {
        let (line, json) = (format!("?to={text}&n=1"), nested(&text, 1));
        assert_eq!(
            masked(&line, &finder),
            format!("?to={HANDLE}&n=1"),
            "{depth}"
        );
        assert_eq!(masked(&json, &finder), nested(HANDLE, 1), "{depth}");
        text = text.replace('%', "%25");
    }
    // One layer more is not read to its end, and is not said to hold nothing.
    assert_eq!(held(text.as_bytes(), &finder).0, Why::Layers);
    // The address in a string of JSON in a part of an address, and that in a string of JSON.
    let deep = nested(once, 2)
        .replace('%', "%25")
        .replace('"', "%22")
        .replace('\\', "%5C");
    // The last digit of what stands before the handle is a sign that a handle can hold.
    let shown = nested(&format!("[{HANDLE}]"), 2);
    let shown = shown.replace('"', "%22").replace('\\', "%5C");
    assert_eq!(masked(&nested(&deep, 1), &finder), nested(&shown, 1));
}

#[test]
fn a_member_name_is_masked_and_a_number_becomes_a_string() {
    let finder = Planted::one("123456789012");
    assert_eq!(
        masked(
            r#"{"123456789012": [1, -123456789012.5e1, true], "b": null}"#,
            &finder
        ),
        format!(r#"{{"{HANDLE}": [1, "{HANDLE}", true], "b": null}}"#)
    );
    assert_eq!(masked("no 123456789012", &finder), format!("no {HANDLE}"));
}

#[test]
fn a_value_across_the_marks_of_json_goes_from_each_string() {
    let finder = Planted::one("left\",\"right");
    assert_eq!(
        masked(r#"["my left","right now","x"]"#, &finder),
        format!(r#"["my {HANDLE}","{HANDLE} now","x"]"#)
    );
    let finder = Planted::one("left\",\"\",\"right");
    assert_eq!(
        masked(r#"["left","","right"]"#, &finder),
        format!(r#"["{HANDLE}","","{HANDLE}"]"#)
    );
    let finder = Planted::one("},{},{},{},{");
    assert_eq!(held(b"[{},{},{},{},{},{}]", &finder).0, Why::Stays);
}

#[test]
fn the_margin_of_base64_ends_with_its_run() {
    let finder = Planted::one(EVEN);
    let encoded = String::from_utf8(base64(EVEN.as_bytes())).unwrap_or_default();
    assert!(encoded.ends_with('='));
    for (text, stays) in [
        (
            json!({"a": encoded, "b": 1}).to_string(),
            json!({"a": HANDLE, "b": 1}).to_string(),
        ),
        (
            nested(&json!([encoded, 5]).to_string(), 1),
            nested(&json!([HANDLE, 5]).to_string(), 1),
        ),
        (format!("KEY={encoded}\nä"), format!("KEY={HANDLE}\nä")),
        (format!("ä{encoded}ä"), format!("ä{HANDLE}ä")),
    ] {
        assert_eq!(masked(&text, &finder), stays);
    }
    // Where the value itself ends in such characters, they are of the value.
    let finder = Planted::one("::planted-value::");
    assert_eq!(
        masked("a::planted-value::b", &finder),
        format!("a[{HANDLE}]b")
    );
}

#[test]
fn a_hit_that_cuts_a_character_takes_it_whole() {
    struct Cutting;
    impl Finder for Cutting {
        fn find(&self, text: &[u8]) -> Vec<Hit> {
            places_of(text, b"\xa4bc\xe2\x82")
                .into_iter()
                .map(|start| Hit {
                    start,
                    end: start + 5,
                    secret: pattern("cutting"),
                })
                .collect()
        }
        fn longest(&self) -> usize {
            5
        }
    }
    assert_eq!(masked("xäbc€y", &Cutting), "x[masked: looks like cutting]y");
    // Of a character that was cut before the text began nothing more can be taken.
    let written = rewritten(b"\xa4bc\xe2\x82\xac y", &Cutting);
    assert_eq!(written.text(), b"[masked: looks like cutting] y");
}

/// A value that only the words of a handle and the text beside them make covers what it takes of the text
/// that came: of a place that it touches the whole, and beside one to the byte. No other place is taken
/// in, and each secret of those that become one is told.
#[test]
fn a_value_that_the_handles_make_covers_what_it_touches_and_no_more() {
    const OTHER: &str = "another-planted-1";
    const B: &str = "vault:acme/b";
    const MADE: &str = "vault:made/c";
    let came = format!("{EVEN} mid {OTHER}");
    // The first value takes the bytes 0 to 17, and the second 22 to 39.
    for (made, text, places) in [
        // It begins between the two, two bytes behind the first, and right behind the first.
        (
            "id vault:acme/b",
            format!("{HANDLE} m[{B}]"),
            vec![(0..17, vec![HANDLE]), (19..39, vec![B, MADE])],
        ),
        (
            " mid vault:acme/b",
            format!("[{HANDLE}][{B}]"),
            vec![(0..17, vec![HANDLE]), (17..39, vec![B, MADE])],
        ),
        // It ends inside the words of the second.
        (
            "id vault:acme",
            format!("{HANDLE} m[{B}]"),
            vec![(0..17, vec![HANDLE]), (19..39, vec![B, MADE])],
        ),
        // It ends between the two, and right before the second.
        (
            "db mi",
            format!("[{HANDLE}]d {B}"),
            vec![(0..20, vec![HANDLE, MADE]), (22..39, vec![B])],
        ),
        (
            "db mid ",
            format!("[{HANDLE}][{B}]"),
            vec![(0..22, vec![HANDLE, MADE]), (22..39, vec![B])],
        ),
        // It goes from the one into the other.
        (
            "db mid vault",
            HANDLE.to_owned(),
            vec![(0..39, vec![HANDLE, B, MADE])],
        ),
    ] {
        let finder = Planted::new(&[(EVEN, HANDLE), (OTHER, B), (made, MADE)]);
        let written = rewritten(came.as_bytes(), &finder);
        assert_eq!(String::from_utf8_lossy(written.text()), text, "{made}");
        let told = written
            .places()
            .iter()
            .map(|place| (place.was.clone(), place.secrets.clone()));
        let places = places.into_iter();
        let places = places.map(|(was, names)| (was, names.into_iter().map(handle).collect()));
        assert_eq!(
            told.collect::<Vec<_>>(),
            places.collect::<Vec<_>>(),
            "{made}"
        );
    }
}

/// A value that ends with the marks before a number takes nothing of the number.
#[test]
fn a_number_right_behind_a_value_stays() {
    let finder = Planted::one("planted0value0one\":");
    let came = br#"{"planted0value0one":123}"#;
    assert_eq!(
        rewritten(came, &finder).text(),
        br#"{"vault:acme/reports-db":123}"#
    );
}

/// A short text counts as one of [`WORK_LEAST`] bytes, so that one with many layers is read to its end.
#[test]
fn a_short_text_with_many_layers_is_read_to_its_end() {
    let many = format!(
        "{}\\{} %{}",
        "\\n a line ".repeat(90),
        "x5c".repeat(6),
        "25".repeat(6)
    );
    assert!(many.len() < 1088, "{}", many.len());
    assert_eq!(mask(many.as_bytes(), &Planted::one(EVEN)), Masked::Clean);
}

/// Of a long text the layers under an escape hold as much on each side of it as what is searched for can
/// take, with room for an escape of each layer, and no more.
#[test]
fn an_escape_in_a_long_text_costs_what_stands_beside_it() {
    let finder = Planted::one(EVEN);
    let plain = "a line of a text. ".repeat(500);
    let text = format!("{plain}\\n{plain}");
    let mut left = usize::MAX;
    let mut share = Share {
        least: WORK_LEAST,
        layers: usize::MAX,
        left: &mut left,
    };
    let mut hits = Vec::new();
    assert_eq!(
        search(text.as_bytes(), &finder, &mut hits, &mut share),
        Ok(())
    );
    let side = 2 * finder.longest() + LONGEST * (LAYERS + 1);
    assert_eq!((hits, usize::MAX - left), (Vec::new(), 2 * side));
}

#[test]
fn of_two_values_that_overlap_the_longer_one_names_the_place() {
    let finder = Planted::new(&[
        ("planted-value", "vault:acme/short"),
        ("a-planted-value-b", "vault:acme/long"),
        ("value-b-and-more", "vault:acme/right"),
    ]);
    let rewritten = rewritten(b"x a-planted-value-b-and-more", &finder);
    assert_eq!(rewritten.text, b"x vault:acme/long");
    let [place] = &rewritten.places[..] else {
        panic!("one place: {:?}", rewritten.places);
    };
    assert_eq!(place.was, 2..28);
    assert_eq!(
        place.secrets,
        [
            handle("vault:acme/long"),
            handle("vault:acme/right"),
            handle("vault:acme/short"),
        ]
    );
}

#[test]
fn a_known_value_takes_no_cover_from_a_pattern() {
    const LOOKS: &str = "[masked: looks like connection-string]";
    // The user is known and the password is not, and then the other way round.
    let line = format!("db://{EVEN}:an-unknown-password@node/x");
    let part = line.trim_end_matches("node/x");
    for value in [EVEN, "an-unknown-password"] {
        let finder = Planted::one(value).and_pattern(part, "connection-string");
        assert_eq!(
            masked(&line, &finder),
            format!("{LOOKS}[{HANDLE}]{LOOKS}node/x")
        );
        let json = json!({ "url": line }).to_string();
        let shown = json!({ "url": format!("{LOOKS}[{HANDLE}]{LOOKS}node/x") });
        assert_eq!(masked(&json, &finder), shown.to_string());
    }
    // One that holds the whole of the hit covers it alone.
    let finder = Planted::one(EVEN).and_pattern(&EVEN[2..], "inner");
    assert_eq!(masked(EVEN, &finder), HANDLE);
    // A pattern that finds what was written names all of it.
    let written = format!("db://user:[{HANDLE}]@node");
    let finder = Planted::one(EVEN).and_pattern(&written, "connection-string");
    assert_eq!(masked(&format!("db://user:{EVEN}@node"), &finder), LOOKS);
}

#[test]
fn a_handle_that_holds_a_value_is_not_written() {
    // The value is the last words of its own handle.
    let finder = Planted::new(&[("reports-db-one", "vault:acme/reports-db-one")]);
    let rewritten = rewritten(b"it is reports-db-one.", &finder);
    assert_eq!(rewritten.text, format!("it is {BARE}.").into_bytes());
    // What stands in its place and the text beside it are found by a pattern, which has a name.
    let finder = Planted::new(&[("reports-db-one", "vault:acme/reports-db-one")])
        .and_pattern(&format!("{BARE}-and-2030"), "dated");
    assert_eq!(
        masked("reports-db-one-and-2030", &finder),
        "[masked: looks like dated]"
    );
    // The handle of one value and the text beside it make another value.
    let finder = Planted::new(&[
        (EVEN, "vault:acme/reports"),
        ("acme/reports, 2030", "vault:acme/other"),
    ]);
    assert_eq!(
        masked(&format!("{EVEN}, 2030, {EVEN}"), &finder),
        "vault:acme/reports, vault:acme/reports"
    );
}

#[test]
fn a_text_that_stays_found_is_held() {
    let finder = Planted::one(EVEN)
        .and_pattern("masked: looks", "greedy")
        .and_pattern("[masked]", "greedier")
        .and_pattern("a text", "text");
    assert_eq!(held(b"a text", &finder).0, Why::Stays);
}

#[test]
fn a_text_with_too_many_layers_of_escapes_is_held() {
    let finder = Planted::one(EVEN);
    // Each layer makes `\x5c` a backslash, which begins the next one.
    let deep = |layers: usize| format!("\\{}", "x5c".repeat(layers));
    assert_eq!(mask(deep(LAYERS).as_bytes(), &finder), Masked::Clean);
    assert_eq!(held(deep(LAYERS + 1).as_bytes(), &finder).0, Why::Layers);
}

#[test]
fn a_text_whose_layers_are_too_much_to_read_is_held() {
    let finder = Planted::one(EVEN);
    // Each of the few layers of a backslash has those of a percent sign beside it.
    let dense = format!("\\{}n%{}41", "x5c".repeat(7), "25".repeat(6)).repeat(4096);
    assert_eq!(held(dense.as_bytes(), &finder), (Why::Layers, Vec::new()));
    let asked = finder.asked.load(Ordering::Relaxed);
    assert!(asked <= WORK * dense.len(), "{asked} of {}", dense.len());
    // A line of backslashes as wide as a page, in a string of JSON, is no such text.
    let line = nested(&format!("%41{}", "\\".repeat(400)), 2);
    assert_eq!(mask(line.as_bytes(), &finder), Masked::Clean);
}

/// Who held a text says what is to be rotated, so what was found until then is named, each secret
/// once, and never its value.
#[test]
fn a_held_text_names_what_was_found_in_it() {
    let deep = format!("\\{}", "x5c".repeat(LAYERS + 1));
    let finder = Planted::new(&[(EVEN, HANDLE), ("another-planted-1", "vault:acme/b")])
        .and_pattern("sk-", "key");
    assert_eq!(held(deep.as_bytes(), &finder), (Why::Layers, Vec::new()));
    let text = format!("{EVEN} and {EVEN}, another-planted-1 and sk- {deep}");
    let (why, mut found) = held(text.as_bytes(), &finder);
    found.sort_by_key(|secret| format!("{secret:?}"));
    assert_eq!(why, Why::Layers);
    assert_eq!(
        found,
        [handle("vault:acme/b"), handle(HANDLE), pattern("key")]
    );
    // One in a layer that was read before the bound.
    let text = format!(r"\u{:04x}{} {deep}", EVEN.as_bytes()[0], &EVEN[1..]);
    assert_eq!(
        held(text.as_bytes(), &finder),
        (Why::Layers, vec![handle(HANDLE)])
    );
    // One that stands in the marks of JSON, which stay.
    let finder = Planted::one("},{},{},{},{");
    assert_eq!(
        held(b"[{},{},{},{},{},{}]", &finder),
        (Why::Stays, vec![handle(HANDLE)])
    );
}

/// Source whose lines hold line ends of their own and addresses, as text in a body of JSON, which is
/// text in another one: a hook carries a line of a transcript that carries a body. The layers of
/// either kind of escape stand beside those of the other, and each different one is read once.
#[test]
fn harmless_source_in_strings_of_json_is_read_to_its_end() {
    let finder = Planted::one(EVEN);
    let source = "    print(f\"{url}%20and%2F{name}\\n\")  # as the page says, a line of plain words\n    \
                  total = sum(item.amount for item in items)\n";
    let source = source.repeat(64 * 1024 / source.len());
    for depth in [3, 6] {
        let body = nested(&source, depth);
        assert!(body.len() > WORK_LEAST);
        finder.asked.store(0, Ordering::Relaxed);
        assert_eq!(mask(body.as_bytes(), &finder), Masked::Clean, "{depth}");
        let asked = finder.asked.load(Ordering::Relaxed);
        let layers = 2 * (depth + 2);
        assert!(
            asked <= layers * body.len(),
            "{asked} of {} at {depth}",
            body.len()
        );
    }
}

/// A value that takes several bytes for each of its own in one layer, behind a sign of an escape of
/// the other kind, is as long there as the reach is not.
#[test]
fn a_value_written_in_both_kinds_of_escape_is_found_whatever_stands_before_it() {
    for length in [12, 34, 35, 60, 119, 300] {
        let word = "planted0value1of2many3letters4".chars().cycle();
        let value = format!("a\\t{}", word.take(length - 3).collect::<String>());
        let finder = Planted::one(&value);
        let written = Writer::Address("-._~").write(&Writer::Unicode.write(&value));
        // The second half of the value in the escapes of JSON alone.
        let (first, second) = value.split_at(length / 2);
        let half = Writer::Address("-._~").write(&Writer::Unicode.write(first));
        let half = half + &Writer::Unicode.write(second);
        for written in [written, half] {
            for before in ["", "\\", "\\-", "%-", "\\n", "%5C-"] {
                let text = format!("{before}{written}");
                let rewritten = rewritten(text.as_bytes(), &finder);
                let place = &rewritten.places[0].was;
                assert!(
                    place.start <= before.len() && place.end == text.len(),
                    "{text}"
                );
            }
        }
    }
}

/// A shell has no escape inside its quotation marks, so a text with a mark in it is written in two.
#[test]
fn a_value_with_a_quotation_mark_is_found_as_a_shell_writes_it() {
    let finder = Planted::one("it's-a-planted-value");
    for written in [r"it'\''s-a-planted-value", r#"it'"'"'s-a-planted-value"#] {
        let line = format!("export KEY='{written}'; run");
        for depth in 0..4 {
            let shown = nested(&format!("export KEY='{HANDLE}'; run"), depth);
            assert_eq!(masked(&nested(&line, depth), &finder), shown, "{depth}");
        }
    }
}

/// The margin of a hit of base64 takes no letter of an escape, so JSON in a string of JSON stays
/// JSON.
#[test]
fn the_margin_of_base64_cuts_no_escape() {
    let finder = Planted::one(EVEN);
    let written = String::from_utf8(base64(EVEN.as_bytes())).expect("base64 is ASCII");
    assert!(written.ends_with('='));
    for before in [
        "token:\n", "a word\n", "\t", "a\t", "\r\n", "ä", "aä", "\"", "a/", "_", "\u{8}",
    ] {
        for after in ["", "\n", "\nand", "\tand", "ä", "\"", "\\", "\r\nand"] {
            let text = format!("{before}{written}{after}");
            for write in [Writer::Json, Writer::Unicode] {
                let within = |text: &str| write.write(text);
                let inner = |text: &str| format!("{{\"out\":\"{}\"}}", within(text));
                let outer = json!({ "tool_response": inner(&text) }).to_string();
                let shown: Value = serde_json::from_str(&masked(&outer, &finder)).expect("JSON");
                let shown = shown["tool_response"].as_str().expect("a string");
                let shown: Value = serde_json::from_str(shown)
                    .unwrap_or_else(|why| panic!("{shown} of {text:?} is no JSON: {why}"));
                let shown = shown["out"].as_str().expect("a string");
                assert!(shown.contains(HANDLE), "{shown}");
                assert!(
                    !shown.contains(&written[..8]) && !shown.contains(&written[18..]),
                    "{shown}"
                );
            }
        }
    }
}

/// A value and its base64 so close that they are one hit: the margin beside the one is no reason to
/// give back signs of the other.
#[test]
fn no_sign_of_a_value_stays_beside_its_own_base64() {
    for (value, other) in [
        ("pa:secretvalue0", "secretvalue0:pa"),
        ("-=-=-=-=-=-=", "=-=-=-=-=-=-"),
    ] {
        for value in [value, other] {
            let finder = Planted::one(value);
            let written = String::from_utf8(base64(value.as_bytes())).expect("base64 is ASCII");
            for between in ["", "\n", " ", ", "] {
                for text in [
                    format!("{value}{between}{written}"),
                    format!("{written}{between}{value}"),
                ] {
                    let shown = masked(&format!("<{text}>"), &finder);
                    let shown = shown.replace(HANDLE, "");
                    assert!(
                        !shown.contains(
                            |sign: char| sign.is_ascii_alphanumeric() || "-:=".contains(sign)
                        ),
                        "{shown:?} of {text:?}"
                    );
                }
            }
        }
    }
    // The value again two signs further on, so that it stands there twice.
    let finder = Planted::one("-=-=-=-=-=-=");
    assert_eq!(
        masked("a -=-=-=-=-=-=-= b", &finder),
        format!("a {HANDLE} b")
    );
    let finder = Planted::one("=-=-=-=-=-=-");
    assert_eq!(
        masked("a =-=-=-=-=-=-=- b", &finder),
        format!("a {HANDLE} b")
    );
}

/// A text of one string, or of one number, is looked at to its end once, however many blanks
/// stand there, and a long run of base64 no further from a value in it than a hit reaches.
#[test]
fn the_work_beside_a_hit_does_not_grow_with_the_text() {
    const SIZE: usize = 1 << 20;
    let finder = Planted::new(&[(EVEN, HANDLE), ("123456789012", "vault:acme/b")]);
    let blanks = " \n".repeat(SIZE / 2);
    let line = String::from_utf8(decided(EVEN.as_bytes(), 0)).expect("base64 is ASCII");
    let close = format!("{line}U=\n");
    let line = format!("{line}{}", "A".repeat(26));
    for (text, shown) in [
        (
            format!("\"{EVEN}\"{blanks}"),
            format!("\"{HANDLE}\"{blanks}"),
        ),
        (
            format!("123456789012{blanks}"),
            format!("\"vault:acme/b\"{blanks}"),
        ),
        (
            format!("\"{EVEN}\"{blanks}."),
            format!("\"{HANDLE}\"{blanks}."),
        ),
        (line.repeat(SIZE / line.len()), String::new()),
        // So close that the finder gives them as one hit.
        (
            format!("x:{}", close.repeat(SIZE / close.len())),
            String::new(),
        ),
    ] {
        finder.asked.store(0, Ordering::Relaxed);
        let now = steps::within(3 * text.len(), || masked(&text, &finder));
        assert!(shown.is_empty() || now == shown);
        let asked = finder.asked.load(Ordering::Relaxed);
        assert!(asked <= 4 * text.len(), "{asked} of {}", text.len());
    }
}

/// What is searched again beside a hit counts as work. So a text with very many values in base64, each
/// between chains of escapes of both kinds, is held, and one with as many values and no such chain is
/// read.
#[test]
fn what_is_searched_beside_a_hit_counts_as_work() {
    const SIZE: usize = 1 << 20;
    let finder = Planted::one(EVEN);
    let encoded = String::from_utf8(base64(EVEN.as_bytes())).expect("base64 is ASCII");
    let line = format!(
        "\\{}n %{}41 {encoded}        ",
        "x5c".repeat(4),
        "25".repeat(4)
    );
    let text = line.repeat(SIZE / line.len());
    assert_eq!(
        held(text.as_bytes(), &finder),
        (Why::Layers, vec![handle(HANDLE)])
    );
    let asked = finder.asked.load(Ordering::Relaxed);
    assert!(asked <= WORK * text.len(), "{asked} of {}", text.len());
    // In three strings of JSON.
    let mut text = format!("{encoded}        ").repeat(SIZE / 32);
    for _ in 0..3 {
        text = Value::from(text).to_string();
    }
    let now = masked(&text, &finder);
    assert!(!now.contains(&encoded) && now.contains(HANDLE));
}

/// Where a part of a layer that is searched ends depends on how far from a value an escape stands. The
/// margin of a hit beside such an end sees the escape that the end cuts, and takes no half of it.
#[test]
fn the_margin_sees_an_escape_that_the_end_of_a_part_cuts() {
    let finder = Planted::one(EVEN);
    let encoded = String::from_utf8(base64(EVEN.as_bytes())).expect("base64 is ASCII");
    for far in 0..4 * finder.longest() {
        let line = |value: &str| format!("\n{value}{}%20", " ".repeat(far));
        let came = json!({ "a": line(&encoded) }).to_string();
        let now: Value = serde_json::from_str(&masked(&came, &finder))
            .unwrap_or_else(|why| panic!("{far} blanks: {why}"));
        assert_eq!(now["a"], line(HANDLE), "{far} blanks");
    }
}

/// Characters of base64 behind a line break can belong to the group before it, and hold bits of the
/// value. Where the line is of whole groups they do not.
#[test]
fn the_margin_of_base64_keeps_a_group_that_a_line_break_cuts() {
    // Of 18 bytes, so that the encoded text has no padding.
    let value = "planted0value0one!";
    let finder = Planted::one(value);
    let written = String::from_utf8(base64(value.as_bytes())).expect("base64 is ASCII");
    assert_eq!((written.len(), written.contains('=')), (24, false));
    assert_eq!(
        masked(&format!("A={written}\nB=1"), &finder),
        format!("A={HANDLE}\nB=1")
    );
    assert_eq!(
        masked(&format!("one\n{written}\ntwo"), &finder),
        format!("one\n{HANDLE}\ntwo")
    );
    let padded = String::from_utf8(base64(EVEN.as_bytes())).expect("base64 is ASCII");
    for (text, shown) in [
        // One character with bits of the value stands behind the line break, and the padding, which
        // has none.
        (
            format!("A={}\n{} B", &padded[..22], &padded[22..]),
            format!("A={HANDLE} B"),
        ),
        (
            format!("A={}\r\n{} B", &padded[..22], &padded[22..]),
            format!("A={HANDLE}= B"),
        ),
        (
            format!("A={}%2B B", &written[..23]),
            format!("A={HANDLE} B"),
        ),
    ] {
        assert_eq!(masked(&text, &Planted::one(EVEN)), shown, "{text}");
    }
    // One byte into a stream the first character of the value's groups is not its alone.
    let stream = String::from_utf8(base64(format!("x{EVEN}").as_bytes())).expect("base64 is ASCII");
    let text = format!("A={}\n{} B", &stream[..2], &stream[2..]);
    assert_eq!(masked(&text, &Planted::one(EVEN)), format!("A={HANDLE} B"));
}

/// A file can begin with the mark of the order of its bytes, and a text of JSON can be one string or
/// one number.
#[test]
fn json_with_a_mark_before_it_or_of_one_scalar_stays_json() {
    let finder = Planted::new(&[
        ("123456789012", HANDLE),
        ("0041bcdefghijklmnop", "vault:acme/b"),
    ]);
    for (text, shown) in [
        (
            "\u{feff}{\"id\":123456789012}",
            format!("\u{feff}{{\"id\":\"{HANDLE}\"}}"),
        ),
        (" 123456789012\n", format!(" \"{HANDLE}\"\n")),
        ("\"\\u0041bcdefghijklmnop\"", "\"vault:acme/b\"".to_owned()),
        // These are texts and no JSON.
        ("\"0041bcdefghijklmnop", "\"vault:acme/b".to_owned()),
        ("\"a\" is 123456789012", format!("\"a\" is {HANDLE}")),
        ("1 123456789012", format!("1 {HANDLE}")),
    ] {
        assert_eq!(masked(text, &finder), shown);
    }
}

#[test]
fn the_tokens_of_json_are_its_strings_and_its_scalars() {
    let string = |at| Token { at, scalar: false };
    let scalar = |at| Token { at, scalar: true };
    assert_eq!(
        tokens(br#" {"a\"": [-1.5e+3, true,""]}"#),
        Some(vec![
            string(3..6),
            scalar(10..17),
            scalar(19..23),
            string(25..25)
        ])
    );
    // One string or one scalar alone, and what a file can begin with.
    assert_eq!(tokens(b" \"a\"\n"), Some(vec![string(2..3)]));
    assert_eq!(tokens(b" 12\n"), Some(vec![scalar(1..3)]));
    assert_eq!(tokens(b"\xef\xbb\xbf[1]"), Some(vec![scalar(4..5)]));
    // Cut within a string, and within an escape.
    assert_eq!(tokens(br#"["ab"#), Some(vec![string(2..4)]));
    assert_eq!(tokens(br#"["ab\"#), Some(vec![string(2..5)]));
    for text in [
        "",
        "  ",
        "\"a\" b",
        "\"a",
        "\"a\\",
        "\"a\\\"",
        "\"a\", 1",
        "12 13",
        "12,",
        "\u{feff}",
        "[12:30] a line",
        "{a}",
        "[-x]",
        "[truer]",
        "[+1]",
    ] {
        assert_eq!(tokens(text.as_bytes()), None, "{text}");
    }
}

/// The bytes that the finder is asked about grow with the text and not faster: about twice the
/// bytes of a body whose lines all end in an escape. A budget by counted work, so that no clock is
/// read; what a byte costs is the matcher's own budget.
#[test]
fn the_work_for_a_clean_body_is_within_its_budget() {
    let source = "    let total = invoices.iter().map(|invoice| invoice.amount).sum();\n";
    for size in [4 << 10, 64 << 10, 1 << 20] {
        let body = json!({
            "hook_event_name": "PostToolUse",
            "tool_name": "Read",
            "tool_response": source.repeat(size / source.len()),
        })
        .to_string();
        let finder = Planted::one(EVEN);
        assert_eq!(mask(body.as_bytes(), &finder), Masked::Clean);
        let asked = finder.asked.load(Ordering::Relaxed);
        assert!(
            asked >= body.len() && asked <= 2 * body.len(),
            "{asked} bytes asked for a body of {}",
            body.len()
        );
    }
}

/// Characters that JSON, a shell and an address write with escapes, and that are escapes after a
/// backslash or a percent sign.
fn odd_text(length: std::ops::Range<usize>) -> impl Strategy<Value = String> {
    const ODDS: &[char] = &[
        'a',
        'b',
        'n',
        'u',
        'x',
        '0',
        '2',
        '5',
        'c',
        '"',
        '\\',
        '\\',
        '/',
        '%',
        '+',
        '=',
        ' ',
        '\n',
        '\t',
        ',',
        ':',
        '{',
        '}',
        '[',
        ']',
        'ä',
        '€',
        '\u{1f600}',
        '\u{1}',
        '\'',
        '$',
    ];
    proptest::collection::vec(select(ODDS), length).prop_map(|odd| odd.into_iter().collect())
}

/// A value as short as the vault guards one, or longer. Its middle is drawn from letters that no
/// other text of these tests holds, so that no value stands in a text by chance.
fn value() -> impl Strategy<Value = String> {
    (odd_text(0..8), "[QXZJ]{12}", odd_text(0..8))
        .prop_map(|(before, middle, after)| format!("{before}{middle}{after}"))
}

/// How a planted value is written into a text.
#[derive(Clone, Copy, Debug)]
enum Written {
    Plain,
    Hex,
    Base64(usize),
    Percent,
    Address,
    Escaped,
}

impl Written {
    fn write(self, value: &str) -> String {
        let bytes = value.as_bytes();
        let written = match self {
            Self::Plain => return value.to_owned(),
            Self::Hex => hex(bytes),
            Self::Address => address(bytes),
            Self::Base64(offset) => {
                let mut group = b"##"[..offset].to_vec();
                group.extend_from_slice(bytes);
                base64(&group)
            }
            // As an id of a harness is kept: what does not print, and the percent sign.
            Self::Percent => bytes
                .iter()
                .flat_map(|&byte| match byte {
                    b'!'..=b'~' if byte != b'%' => vec![byte],
                    _ => format!("%{byte:02X}").into_bytes(),
                })
                .collect(),
            Self::Escaped => value
                .encode_utf16()
                .flat_map(|unit| format!("\\u{unit:04x}").into_bytes())
                .collect(),
        };
        String::from_utf8(written).unwrap_or_default()
    }
}

/// The forms that the matcher finds in a text as it is.
fn form() -> impl Strategy<Value = Written> {
    prop_oneof![
        Just(Written::Plain),
        Just(Written::Hex),
        Just(Written::Address),
        (0..3_usize).prop_map(Written::Base64),
    ]
}

fn written() -> impl Strategy<Value = Written> {
    prop_oneof![
        Just(Written::Plain),
        Just(Written::Hex),
        (0..3_usize).prop_map(Written::Base64),
        Just(Written::Percent),
        Just(Written::Escaped),
    ]
}

/// How a program writes a text into another one: each writes a sign with others, and its reader
/// takes them out.
#[derive(Clone, Copy, Debug)]
enum Writer {
    /// A string of JSON, without its quotation marks.
    Json,
    /// The same with every character as an escape.
    Unicode,
    /// A string of a program, with its bytes past ASCII as escapes.
    Program,
    /// A part of an address, but for letters, digits and these signs.
    Address(&'static str),
}

impl Writer {
    fn write(self, text: &str) -> String {
        match self {
            Self::Json => {
                let text = nested(text, 1);
                text[1..text.len() - 1].to_owned()
            }
            Self::Unicode => Written::Escaped.write(text),
            Self::Program => text
                .bytes()
                .map(|byte| match byte {
                    b'"' | b'\\' => format!("\\{}", char::from(byte)),
                    b' '..=b'~' => char::from(byte).to_string(),
                    _ => format!("\\x{byte:02x}"),
                })
                .collect(),
            Self::Address(kept) => text
                .bytes()
                .map(|byte| match char::from(byte) {
                    sign if sign.is_ascii_alphanumeric() || kept.contains(sign) => sign.to_string(),
                    _ => format!("%{byte:02X}"),
                })
                .collect(),
        }
    }
}

fn writer() -> impl Strategy<Value = Writer> {
    prop_oneof![
        Just(Writer::Json),
        Just(Writer::Unicode),
        Just(Writer::Program),
        Just(Writer::Address("-_.~")),
        Just(Writer::Address("-_.~/")),
        Just(Writer::Address("-_.!~*'()")),
    ]
}

/// A body of JSON with `texts` in it: as the value of a member, as the name of one, in an array,
/// and in a string of JSON inside a string.
fn body(texts: &[(String, Index)]) -> Value {
    let mut body = json!({"hook_event_name": "PostToolUse", "duration": 12, "ok": true});
    for (at, (text, place)) in texts.iter().enumerate() {
        let inner = match place.index(5) {
            0 => json!(text),
            1 => json!({ text.as_str(): at }),
            2 => json!([1, text, null]),
            3 => json!(json!({"deep": text, "n": 5}).to_string()),
            _ => json!(json!([json!({ text.as_str(): text }).to_string()]).to_string()),
        };
        body[format!("m{at}")] = inner;
    }
    body
}

/// Every string of a value of JSON, and of the JSON that a string holds, by `serde_json` and by no
/// code of the sanitizer.
fn strings(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            found.push(text.clone());
            if let Ok(inner @ (Value::Array(_) | Value::Object(_))) = serde_json::from_str(text) {
                strings(&inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
        Value::Object(members) => {
            for (name, member) in members {
                strings(&Value::from(name.as_str()), found);
                strings(member, found);
            }
        }
        _ => {}
    }
}

/// The shape of a value of JSON: its strings and the names of its members left out.
fn shape(value: &Value) -> Value {
    match value {
        Value::String(_) => Value::from(""),
        Value::Array(items) => items.iter().map(shape).collect(),
        Value::Object(members) => members.values().map(shape).collect(),
        other => other.clone(),
    }
}

/// The text with each place put back from the text that came.
fn put_back(rewritten: &Rewritten, came: &[u8]) -> Vec<u8> {
    let mut text = Vec::new();
    let mut copied = 0;
    for place in &rewritten.places {
        text.extend_from_slice(&rewritten.text[copied..place.at.start]);
        text.extend_from_slice(&came[place.was.clone()]);
        copied = place.at.end;
    }
    text.extend_from_slice(&rewritten.text[copied..]);
    text
}

proptest! {
    #![proptest_config(config())]

    /// A value stands in no string of the body that comes out, read as its reader reads it, nor in
    /// its bytes. The body is JSON of the same shape, every byte beside the places is the one that
    /// came, and masking it again changes nothing.
    #[test]
    fn no_value_is_left_in_a_body_of_json(
        value in value(),
        plants in proptest::collection::vec((odd_text(0..6), written(), odd_text(0..6), any::<Index>()), 1..4),
        pretty in any::<bool>(),
    ) {
        let texts: Vec<(String, Index)> = plants
            .iter()
            .map(|(before, written, after, place)| {
                (format!("{before} {} {after}", written.write(&value)), *place)
            })
            .collect();
        let whole = body(&texts);
        let came = if pretty { format!("{whole:#}") } else { whole.to_string() };
        let finder = Planted::one(&value);
        let rewritten = rewritten(came.as_bytes(), &finder);

        let out: Value = serde_json::from_slice(&rewritten.text)
            .map_err(|why| TestCaseError::fail(format!("no JSON came out: {why}")))?;
        prop_assert_eq!(shape(&out), shape(&whole));
        let mut read = vec![String::from_utf8_lossy(&rewritten.text).into_owned()];
        strings(&out, &mut read);
        for text in read {
            for (form, _, _) in &finder.forms {
                prop_assert!(places_of(text.as_bytes(), form).is_empty(), "a value is left in {text}");
            }
            for written in [Written::Percent, Written::Escaped] {
                prop_assert!(!text.contains(&written.write(&value)), "a value is left in {text}");
            }
        }
        prop_assert_eq!(put_back(&rewritten, came.as_bytes()), came.as_bytes());
        prop_assert_eq!(mask(&rewritten.text, &finder), Masked::Clean);
    }

    /// The same of a text that is no JSON, with several values in it, which may overlap.
    #[test]
    fn no_value_is_left_in_a_text(
        values in proptest::collection::vec(value(), 1..4),
        plants in proptest::collection::vec((odd_text(0..6), written(), any::<Index>()), 1..5),
        cut in any::<Index>(),
    ) {
        let part: String = values[0].chars().skip(cut.index(4)).collect();
        let names = ["vault:acme/a", "vault:acme/b", "vault:acme/c"];
        let mut known: Vec<(&str, &str)> =
            values.iter().map(String::as_str).zip(names).collect();
        if part.len() >= 12 {
            known.push((&part, "vault:acme/part"));
        }
        let finder = Planted::new(&known);
        let mut came = String::from("line ");
        for (before, written, which) in &plants {
            came.push_str(before);
            came.push(' ');
            came.push_str(&written.write(known[which.index(known.len())].0));
        }
        let rewritten = rewritten(came.as_bytes(), &finder);
        for (form, _, _) in &finder.forms {
            prop_assert!(places_of(&rewritten.text, form).is_empty());
        }
        prop_assert_eq!(put_back(&rewritten, came.as_bytes()), came.as_bytes());
        prop_assert!(core::str::from_utf8(&rewritten.text).is_ok());
        prop_assert_eq!(mask(&rewritten.text, &finder), Masked::Clean);
    }

    /// A value is found through whatever wrote the text around it, one in the other in any order and
    /// beside any signs, and what is masked is all that was written of it.
    #[test]
    fn a_value_is_found_through_any_writers(
        before in odd_text(0..8),
        value in value(),
        after in odd_text(0..8),
        around in (odd_text(0..8), odd_text(0..8)),
        writers in proptest::collection::vec(writer(), 0..5),
    ) {
        let write = |text: String| writers.iter().fold(text, |text, writer| writer.write(&text));
        // What stands around the text that was written is no text of the same writers.
        let raw = format!("{}-", around.0);
        let start = raw.len() + write(before.clone()).len();
        let end = raw.len() + write(format!("{before}{value}")).len();
        let came = format!("{raw}{}-{}", write(format!("{before}{value}{after}")), around.1);
        // Writers of six bytes for one make more of a value than any program does.
        prop_assume!(came.len() < 1 << 14);
        let rewritten = rewritten(came.as_bytes(), &Planted::one(&value));
        prop_assert!(
            rewritten.places.iter().any(|place| place.was.start <= start && end <= place.was.end),
            "{start}..{end} of {came} stays: {:?}", rewritten.places
        );
    }

    /// A value that stands twice, in any two forms and as close as can be: no byte that holds a sign
    /// or a bit of it is left beside what takes its place.
    #[test]
    fn no_byte_of_a_value_in_two_forms_is_left(
        (first, core, last) in ("[:=%/a' \"-]{0,3}", "[a-z0-9]{12,20}", "[:=%/a' \"-]{0,3}"),
        forms in (form(), form()),
        beside in ("[:=,a \"\n]{0,4}", "[:=,a \"\n]{0,4}", "[:=,a \"\n]{0,4}"),
    ) {
        let value = format!("{first}{core}{last}");
        // No text of JSON, whose marks stay.
        let mut text = format!("x{}", beside.0);
        let mut held = Vec::new();
        for (form, after) in [(forms.0, &beside.1), (forms.1, &beside.2)] {
            let written = form.write(&value);
            let from = text.len();
            held.extend(match form {
                // The characters that hold bits of the value.
                Written::Base64(offset) => from + offset * 8 / 6..from + ((offset + value.len()) * 8).div_ceil(6),
                _ => from..from + written.len(),
            });
            text.push_str(&written);
            text.push_str(after);
        }
        let rewritten = rewritten(text.as_bytes(), &Planted::one(&value));
        for at in held {
            prop_assert!(
                rewritten.places.iter().any(|place| place.was.contains(&at)),
                "byte {at} of {text:?} stays: {:?}", String::from_utf8_lossy(&rewritten.text)
            );
        }
    }

    /// Known values and patterns that overlap in every way, one in the other, across an edge and
    /// side by side: every byte that anything found gives way, a handle stands for what a known
    /// value took, and the name of a pattern for the rest.
    #[test]
    fn every_byte_of_every_hit_gives_way(
        text in "[QXZJ]{30,60}",
        spans in proptest::collection::vec((any::<Index>(), 12..24_usize, any::<bool>()), 1..6),
        edges in proptest::collection::vec((any::<Index>(), 1..24_usize), 0..4),
        json in any::<bool>(),
    ) {
        let cut = |start: usize, length: usize| &text[start..text.len().min(start + length)];
        let names = ["vault:acme/a", "vault:acme/b", "vault:acme/c", "vault:acme/d", "vault:acme/e"];
        let mut finder = Planted::default();
        let mut ends = vec![0];
        for ((at, length, is_known), name) in spans.iter().zip(names) {
            let value = cut(at.index(text.len() - 11), *length);
            if *is_known {
                finder.forms.push((value.as_bytes().to_vec(), 0, handle(name)));
            } else {
                finder = finder.and_pattern(value, "drawn");
            }
            ends.extend(places_of(text.as_bytes(), value.as_bytes()).iter().flat_map(|at| [*at, at + value.len()]));
        }
        // Patterns that begin or end where another hit does.
        for (which, length) in &edges {
            let at = ends[which.index(ends.len())];
            finder = finder.and_pattern(cut(at.min(text.len() - 1), *length), "beside");
            finder = finder.and_pattern(cut(at.saturating_sub(*length), (*length).min(at).max(1)), "before");
        }
        let came = if json { json!({ "a": [text, 1] }).to_string() } else { text.clone() };
        let hits = finder.find(came.as_bytes());
        let is_known = |secret: &SecretRef| matches!(secret, SecretRef::Handle { .. });
        let rewritten = rewritten(came.as_bytes(), &finder);
        for hit in &hits {
            for at in hit.start..hit.end {
                let place = rewritten.places.iter().find(|place| place.was.contains(&at));
                let Some(place) = place else {
                    return Err(TestCaseError::fail(format!("byte {at} of {hit:?} stays")));
                };
                let known = hits.iter().any(|hit| {
                    is_known(&hit.secret) && (hit.start..hit.end).contains(&at)
                });
                prop_assert_eq!(place.secrets.iter().any(is_known), known, "byte {} of {:?}", at, hit);
                let words = String::from_utf8_lossy(&rewritten.text[place.at.clone()]);
                prop_assert_eq!(words.trim_start_matches('[').starts_with("vault:"), known, "{}", words);
            }
        }
        prop_assert_eq!(put_back(&rewritten, came.as_bytes()), came.as_bytes());
        prop_assert_eq!(mask(&rewritten.text, &finder), Masked::Clean);
    }

    /// A text without a value is clean, whatever escapes it holds, and one that comes back is
    /// never the text that came: whoever sees `Clean` keeps the very bytes.
    #[test]
    fn a_text_is_clean_exactly_where_nothing_was_planted(
        value in value(),
        around in odd_text(0..60),
        planted in any::<bool>(),
        json in any::<bool>(),
    ) {
        let text = if planted { format!("{around} {value}") } else { around };
        let text = if json { json!({"a": text}).to_string() } else { text };
        match mask(text.as_bytes(), &Planted::one(&value)) {
            Masked::Clean => prop_assert!(!planted),
            Masked::Rewritten(rewritten) => {
                prop_assert!(planted);
                prop_assert_ne!(rewritten.text, text.into_bytes());
            }
            Masked::Held(why) => prop_assert!(false, "held: {why:?}"),
        }
    }

    /// Any bytes give an answer, and what is rewritten is clean.
    #[test]
    fn any_bytes_give_an_answer(
        bytes in proptest::collection::vec(select(b"\\\"x5cu%2n{[]},:1-\xc3\xa4\xffab".to_vec()), 0..200),
        at in any::<Index>(),
        length in 12..20_usize,
    ) {
        let start = at.index(bytes.len() + 1);
        let taken = String::from_utf8(bytes[start..bytes.len().min(start + length)].to_vec());
        if let Ok(value) = taken && value.len() >= 12 {
            let finder = Planted::one(&value);
            match mask(&bytes, &finder) {
                Masked::Clean => prop_assert!(false, "the value was not found"),
                Masked::Rewritten(rewritten) => {
                    prop_assert_eq!(put_back(&rewritten, &bytes), bytes);
                    prop_assert_eq!(mask(&rewritten.text, &finder), Masked::Clean);
                }
                Masked::Held(_) => {}
            }
        }
    }

    /// A span goes into a view and back without losing a byte, and what a view shows of a span
    /// that cuts no escape is what the text shows with the escapes taken out.
    #[test]
    fn a_span_goes_through_a_view_whole(text in odd_text(1..80), a in any::<Index>(), b in any::<Index>()) {
        for escapes in [Escapes::Backslash, Escapes::Percent] {
            let bytes = text.as_bytes();
            let Some(view) = View::of(bytes, escapes) else { continue };
            prop_assert!(view.text.len() < bytes.len());
            let (a, b) = (a.index(bytes.len()), b.index(bytes.len()));
            let (start, end) = (a.min(b), a.max(b) + 1);
            let over = view.over(start, end);
            let back = view.back(over.0, over.1);
            prop_assert!(back.0 <= start && end <= back.1);
            prop_assert_eq!(view.over(back.0, back.1), over);
            let part = &bytes[back.0..back.1];
            let read = View::of(part, escapes).map_or(part.to_vec(), |part| part.text);
            prop_assert_eq!(read, view.text[over.0..over.1].to_vec());
        }
    }
}
