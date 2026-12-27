//! The tests of the reader over files in memory, which a test changes between two looks and within
//! one. No test waits: a look is a call.

use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use hive_adapter::{By, Line, Raw, RawInput, Said, What};
use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::{
    ItemContent, LineUnknown, TEXT_MOST, TITLE_MOST, TitledBy, TranscriptFrame, TranscriptItem,
    TranscriptResetReason, UnreadWhy,
};
use hive_core::handle::Handle;
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, SessionId};
use hive_core::time::Timestamp;
use hive_vault::matcher::{Known, MatchKey, Matcher};
use proptest::prelude::*;
use serde_json::{Value, json};

use super::cursor::{cursor, place};
use super::file::{Bytes, Glance, Key, Look, Shelf};
use super::lines::{Back, Fore, Whole, first, last_end};
use super::mask::Masks;
use super::page::{Page, Reads, page};
use super::show::{Gives, ReadLine, gives, weight};
use super::tail::{HEAD_LOOKS, LOCKED_LOOKS, Next, Tails, Viewer};
use super::title::{TAIL, title};
use super::{BOUNDS, Bounds};
use crate::import::folders::Looks;

mod client;
mod guard;

/// Whose transcript the tests read.
static KEY: LazyLock<Key> = LazyLock::new(|| key(7));

/// The session `n` of a test, with no worker.
fn key(n: u8) -> Key {
    Key {
        session: SessionId::new(Timestamp::MIN, [n; RANDOM_BYTES]),
        harness_id: ExternalId::try_from(format!("session-{n}")).expect("an id of a harness"),
        worker: None,
    }
}

/// Bounds small enough that a test meets each of them.
const SMALL: Bounds = Bounds {
    piece: 7,
    line: 300,
    text: 40,
    items: 5,
    read: 400,
    kept: 1500,
};

/// A file in memory, and what was read of it.
#[derive(Default)]
struct File {
    bytes: Vec<u8>,
    from: u64,
    /// Why it does not open, where it does not, as a glance finds as well.
    shut: Option<UnreadWhy>,
    /// Why its judgement refuses it, where it does, which no glance finds.
    judged: Option<UnreadWhy>,
    /// How often it was written in its place.
    written: u64,
    /// What is put in its place once this many bytes more were read of it.
    then: Option<(usize, Vec<u8>)>,
    opened: usize,
    /// How many looks hold it open now.
    held: usize,
    read: usize,
}

/// A file that a look holds open.
struct Held(OneFile);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.with(|file| file.held -= 1);
    }
}

/// A shelf with one file, which the test and every look share.
#[derive(Clone, Default)]
struct OneFile(Arc<Mutex<File>>);

impl OneFile {
    fn of(bytes: impl Into<Vec<u8>>) -> Self {
        let file = Self::default();
        file.with(|file| file.bytes = bytes.into());
        file
    }

    fn with<T>(&self, then: impl FnOnce(&mut File) -> T) -> T {
        then(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn append(&self, text: &str) {
        self.with(|file| file.bytes.extend_from_slice(text.as_bytes()));
    }

    fn opened(&self) -> Result<Look<'static>, UnreadWhy> {
        let from = self.with(|file| {
            file.opened += 1;
            file.shut.or(file.judged).map_or(Ok(file.from), Err)
        })?;
        self.with(|file| file.held += 1);
        Ok(Look {
            file: Box::new(Held(self.clone())),
            from,
        })
    }

    fn look(&self) -> Look<'static> {
        self.opened().expect("the file opens")
    }
}

impl Shelf for OneFile {
    fn open<'a>(&self, key: &Key, _: &'a Looks) -> Result<Look<'a>, UnreadWhy> {
        assert_eq!(key, &*KEY, "a look opens the file that it was asked for");
        self.opened()
    }

    fn glance(&self, key: &Key) -> Option<Glance> {
        assert_eq!(key, &*KEY, "a glance is at the file that it was asked for");
        self.with(|file| {
            file.shut.is_none().then(|| Glance {
                from: file.from,
                length: u64::try_from(file.bytes.len()).expect("a length"),
                modified: Some(UNIX_EPOCH + Duration::from_secs(file.written)),
            })
        })
    }
}

impl Bytes for Held {
    fn length(&self) -> Result<u64, UnreadWhy> {
        self.0.length()
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        self.0.read_at(at, most)
    }
}

impl Bytes for OneFile {
    fn length(&self) -> Result<u64, UnreadWhy> {
        self.with(|file| Ok(u64::try_from(file.bytes.len()).expect("a length")))
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        self.with(|file| {
            if let Some((left, bytes)) = &mut file.then {
                if *left < most {
                    file.bytes = std::mem::take(bytes);
                    file.then = None;
                } else {
                    *left -= most;
                }
            }
            let at = usize::try_from(at)
                .expect("an offset")
                .min(file.bytes.len());
            let end = file.bytes.len().min(at.saturating_add(most));
            file.read += end - at;
            Ok(file.bytes[at..end].to_vec())
        })
    }
}

/// The adapter of the tests: `{"w":text}` is what the agent said, `{"c":input}` a call, `{"u":type}`
/// a part that is not known, `{"p":..}` a record of the harness's own, and all else is not known.
fn read(line: &[u8]) -> Option<Line> {
    let Ok(value) = serde_json::from_slice::<Value>(line) else {
        return Some(Line::NoJson);
    };
    let said = |what| {
        Line::Items(vec![Said {
            at: None,
            by: By::Agent,
            request: None,
            what,
        }])
    };
    Some(if let Some(words) = value["w"].as_str() {
        said(What::Words(Raw::new(words)))
    } else if let Some(input) = value.get("c") {
        said(What::Call {
            call: Some("call-1".to_owned()),
            tool: Raw::new("Bash"),
            input: RawInput::new(
                &serde_json::value::to_raw_value(input).expect("the input is written"),
            ),
        })
    } else if let Some(part) = value["u"].as_str() {
        said(What::Unknown {
            shape: Some(part.to_owned()),
            bytes: 12,
        })
    } else if value.get("p").is_some() {
        Line::Passed
    } else {
        Line::Unknown {
            shape: value["type"].as_str().map(str::to_owned),
        }
    })
}

fn words(text: &str) -> String {
    format!("{}\n", json!({ "w": text }))
}

fn said(item: &TranscriptItem) -> String {
    match &item.content {
        ItemContent::Words { text } => text.text.clone(),
        other => format!("{other:?}"),
    }
}

fn newest(file: &OneFile, masks: &Masks, bounds: &Bounds, limit: usize) -> Page {
    page(&file.look(), reads(masks, bounds), None, limit)
        .expect("the file reads")
        .expect("no cursor was given")
}

fn reads<'a>(masks: &'a Masks, bounds: &'a Bounds) -> Reads<'a> {
    Reads {
        key: &KEY,
        read: &read,
        masks,
        bounds,
    }
}

/// The matcher that knows `value` as the value of `vault:client/reports-db`.
fn guarding(value: &str) -> Masks {
    guarding_each(&[("vault:client/reports-db", value)])
}

/// The matcher that knows each value by its handle.
fn guarding_each(values: &[(&str, &str)]) -> Masks {
    let key = MatchKey::from_bytes([7; 32]);
    let mut known = Known::under(key.id());
    for (handle, value) in values {
        let handle = Handle::try_from((*handle).to_owned()).expect("a handle");
        let prints = Known::prints_of(&key, &handle, value.as_bytes());
        known.put(&handle, prints.expect("a value of 12 bytes"));
    }
    Masks::of(
        Some(Arc::new(Matcher::of(key, known))),
        Arc::new(Matcher::empty()),
    )
}

// The cursor.

fn cursor_at(file: &OneFile, at: usize) -> Option<TranscriptCursor> {
    cursor(&KEY, file, u64::try_from(at).expect("an offset")).expect("the file reads")
}

fn holds(file: &OneFile, given: &TranscriptCursor) -> bool {
    place(&KEY, file, 0, given)
        .expect("the file reads")
        .is_some()
}

#[test]
fn a_cursor_holds_while_the_file_grows_and_for_a_copy_and_in_no_other_file() {
    let text = "one\ntwo\nthree\n".repeat(600);
    let file = OneFile::of(text.clone());
    for at in [0, 4, 8, 14 * 400, text.len()] {
        let given = cursor_at(&file, at).expect("a line starts there");
        assert!(holds(&file, &given), "at {at}");
        let grown = OneFile::of(format!("{text}four\nfi"));
        assert!(holds(&grown, &given), "at {at}, once the file grew");
        let cut = OneFile::of(&text.as_bytes()[..at.saturating_sub(4)]);
        assert_eq!(
            holds(&cut, &given),
            at == 0,
            "at {at}, once the file was cut"
        );
        if at > 0 {
            let mut other = text.clone().into_bytes();
            other[0] = b'O';
            assert!(
                !holds(&OneFile::of(other), &given),
                "another start, at {at}"
            );
            let mut other = text.clone().into_bytes();
            other[at - 2] = b'!';
            assert!(
                !holds(&OneFile::of(other), &given),
                "another line before {at}"
            );
        }
        let worker = AgentId::worker(KEY.session, &KEY.harness_id);
        let of_a_worker = Key {
            worker: Some(worker),
            ..KEY.clone()
        };
        for other in [key(8), of_a_worker] {
            let named = place(&other, &file, 0, &given).expect("the file reads");
            assert_eq!(named, None, "a cursor is of one transcript");
        }
    }
}

#[test]
fn a_cursor_tells_two_lines_apart_that_end_alike() {
    // The lines of a harness end with what is the same in each: its version, the folder, the branch.
    let file = |word: &str| {
        let line = words(&format!("{word}{}", "the same end ".repeat(100)));
        OneFile::of(words(&"the same head ".repeat(400)) + &line)
    };
    let (one, other) = (file("one word"), file("two word"));
    let end = one.with(|file| file.bytes.len());
    assert_eq!(end, other.with(|file| file.bytes.len()));
    let cursor = cursor_at(&one, end).expect("the end of the file");
    assert!(holds(&one, &cursor));
    assert!(!holds(&other, &cursor));
}

#[test]
fn no_cursor_stands_within_a_line_or_past_the_file_and_no_other_text_is_one() {
    let file = OneFile::of("one\ntwo\n");
    for at in [1, 3, 5, 9, 4000] {
        assert_eq!(cursor_at(&file, at), None, "at {at}");
    }
    let good = cursor_at(&file, 4).expect("a line starts there");
    let print = good.as_str().split_once('.').expect("two parts").1;
    for wrong in [
        "4".to_owned(),
        "4.".to_owned(),
        format!("5.{print}"),
        format!("04.{print}"),
        format!("4.{print}0"),
        format!("-4.{print}"),
        format!("99999999999999999999999.{print}"),
        "m1-57f4e6ed8f36115f.56".to_owned(),
    ] {
        let given = TranscriptCursor::try_from(wrong.clone()).expect("the characters of a cursor");
        assert!(!holds(&file, &given), "{wrong}");
    }
    assert_eq!(
        place(&KEY, &file, 8, &good),
        Ok(None),
        "a place before the lines that may be shown"
    );
}

// The lines.

/// The whole lines of `text`, as `split` finds them.
fn lines_of(text: &[u8], bounds: &Bounds) -> Vec<Whole> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (at, byte) in text.iter().enumerate() {
        if *byte == b'\n' {
            let bytes = &text[start..at];
            lines.push(Whole {
                start: start as u64,
                end: at as u64 + 1,
                bytes: (bytes.len() <= bounds.line).then(|| bytes.to_vec()),
            });
            start = at + 1;
        }
    }
    lines
}

fn shapes(lines: &[Whole]) -> Vec<(u64, u64, Option<Vec<u8>>)> {
    let shape = |line: &Whole| (line.start, line.end, line.bytes.clone());
    lines.iter().map(shape).collect()
}

fn a_text() -> impl Strategy<Value = Vec<u8>> {
    let line = prop_oneof![
        8 => 0..20_usize,
        2 => 280..320_usize,
        1 => 320..900_usize,
    ];
    (prop::collection::vec(line, 0..12), 0..30_usize).prop_map(|(lines, rest)| {
        let mut text = Vec::new();
        for (at, length) in lines.into_iter().enumerate() {
            text.resize(
                text.len() + length,
                b'a' + u8::try_from(at).expect("few lines"),
            );
            text.push(b'\n');
        }
        text.resize(text.len() + rest, b'z');
        text
    })
}

proptest! {
    #[test]
    fn the_lines_back_and_on_are_the_lines_of_the_file(
        text in a_text(),
        piece in 1..400_usize,
        from in 0..12_usize,
    ) {
        let bounds = Bounds { piece, ..SMALL };
        let file = OneFile::of(text.clone());
        let length = text.len() as u64;
        let all = lines_of(&text, &bounds);
        // From the start of a drawn line on.
        let from = all.get(from).map_or(0, |line| line.start);
        let all: Vec<Whole> = all.into_iter().filter(|line| line.start >= from).collect();
        let end = last_end(&file, from, length, &bounds).expect("it reads").unwrap_or(from);
        prop_assert_eq!(end, all.last().map_or(from, |line| line.end));
        let mut on = Fore::new(&file, from, end, bounds);
        let mut lines = Vec::new();
        while let Some(line) = on.line().expect("it reads") {
            lines.push(line);
        }
        prop_assert_eq!(shapes(&lines), shapes(&all));
        let mut back = Back::new(&file, from, end, bounds);
        let mut lines = Vec::new();
        while let Some(line) = back.line().expect("it reads") {
            lines.insert(0, line);
        }
        prop_assert_eq!(shapes(&lines), shapes(&all));
    }

    #[test]
    fn the_first_line_is_never_the_rest_of_one(text in a_text(), from in 0..400_u64) {
        let file = OneFile::of(text.clone());
        let length = text.len() as u64;
        let found = first(&file, from, length, &SMALL);
        let starts = lines_of(&text, &SMALL).into_iter().map(|line| line.end);
        let next = std::iter::once(0).chain(starts).find(|start| *start >= from.min(length));
        prop_assert_eq!(found, next.ok_or(UnreadWhy::Refused));
    }

    #[test]
    fn the_pages_from_the_end_to_the_start_give_each_line_once(
        shapes in prop::collection::vec(0..4_u8, 0..40),
        limit in 1..7_usize,
        rest in 0..9_usize,
    ) {
        let mut text = String::new();
        let mut all = Vec::new();
        let mut records = 0;
        for (at, shape) in shapes.iter().enumerate() {
            match shape {
                0 => {
                    text.push_str("{\"p\":1}\n");
                    records += 1;
                }
                1 => {
                    let long = format!("{at} {}", "x".repeat(400));
                    text.push_str(&words(&long));
                    all.push(None);
                }
                _ => {
                    text.push_str(&words(&format!("line {at}")));
                    all.push(Some(format!("line {at}")));
                }
            }
        }
        text.push_str(&"{\"w\":\"xyz"[..rest]);
        let file = OneFile::of(text);
        let masks = Masks::none();
        let mut got = Vec::new();
        let mut passed = 0;
        let mut before = None;
        let mut newer = None;
        loop {
            let page = page(&file.look(), reads(&masks, &SMALL), before.as_ref(), limit)
                .expect("it reads")
                .expect("the cursor holds");
            prop_assert_eq!(page.unfinished, if before.is_none() { rest as u64 } else { 0 });
            if let Some(older) = &before {
                prop_assert_eq!(&page.newer, older, "a page ends where the one after it starts");
            } else {
                newer = Some(page.newer.clone());
            }
            let text: usize = page.items.iter().map(weight).sum();
            prop_assert!(page.items.len() <= limit && text <= SMALL.text + 10);
            passed += page.passed;
            got.splice(0..0, page.items);
            before = page.older;
            if before.is_none() {
                break;
            }
        }
        prop_assert!(newer.is_some());
        prop_assert_eq!(passed, records);
        prop_assert_eq!(got.len(), all.len());
        for (item, line) in got.iter().zip(&all) {
            match line {
                Some(line) => prop_assert_eq!(&said(item), line),
                None => {
                    let too_long = matches!(
                        item.content,
                        ItemContent::Unknown {
                            why: LineUnknown::TooLong,
                            ..
                        }
                    );
                    prop_assert!(too_long);
                }
            }
        }
        let ids: std::collections::BTreeSet<&str> =
            got.iter().map(|item| item.id.as_str()).collect();
        prop_assert_eq!(ids.len(), got.len(), "each item has an id of its own");
    }
}

// The page.

/// A file of any length that is never in memory: the same line again and again.
struct Endless {
    line: Vec<u8>,
    length: u64,
    read: Arc<Mutex<u64>>,
}

impl Bytes for Endless {
    fn length(&self) -> Result<u64, UnreadWhy> {
        Ok(self.length)
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        let line = self.line.len() as u64;
        let end = self.length.min(at + most as u64);
        *self.read.lock().unwrap_or_else(PoisonError::into_inner) += end - at;
        Ok((at..end)
            .map(|at| self.line[usize::try_from(at % line).expect("within the line")])
            .collect())
    }
}

#[test]
fn the_first_page_of_a_file_of_200_mib_reads_its_end_alone() {
    let line = words(&"x".repeat(4000)).into_bytes();
    let read = Arc::new(Mutex::new(0));
    let lines = 200 * 1024 * 1024 / line.len() as u64;
    let look = Look {
        file: Box::new(Endless {
            length: lines * line.len() as u64,
            line,
            read: Arc::clone(&read),
        }),
        from: 0,
    };
    let masks = Masks::none();
    let page = page(&look, reads(&masks, &BOUNDS), None, 50)
        .expect("it reads")
        .expect("no cursor was given");
    assert_eq!(page.items.len(), 50);
    assert!(page.older.is_some());
    let read = *read.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(
        read < 2 * 1024 * 1024,
        "{read} bytes were read for 50 items"
    );
}

#[test]
fn a_page_that_passes_long_records_ends_with_no_item_and_goes_on() {
    let record = format!("{{\"p\":\"{}\"}}\n", "r".repeat(150));
    let file = OneFile::of(words("the first") + &record.repeat(9));
    let masks = Masks::none();
    let newest = newest(&file, &masks, &SMALL, 50);
    assert!(
        newest.items.is_empty() && newest.passed == 3,
        "{}",
        newest.passed
    );
    let mut before = newest.older;
    let mut items = Vec::new();
    while let Some(older) = before {
        let page = page(&file.look(), reads(&masks, &SMALL), Some(&older), 50)
            .expect("it reads")
            .expect("the cursor holds");
        items.splice(0..0, page.items);
        before = page.older;
    }
    assert_eq!(items.iter().map(said).collect::<Vec<_>>(), ["the first"]);
}

#[test]
fn what_another_account_may_have_written_before_a_place_is_on_no_page() {
    let before = words("not to be shown");
    let file = OneFile::of(before.clone() + &words("shown"));
    // The place lies within the second line, so that line is not whole after it.
    for (from, lines) in [
        (before.len(), vec!["shown", "more"]),
        (before.len() + 3, vec!["more"]),
        (before.len() - 1, vec!["shown", "more"]),
        (0, vec!["not to be shown", "shown", "more"]),
    ] {
        file.with(|file| {
            file.bytes = (before.clone() + &words("shown") + &words("more")).into_bytes();
            file.from = from as u64;
        });
        let page = newest(&file, &Masks::none(), &BOUNDS, 50);
        assert_eq!(
            page.items.iter().map(said).collect::<Vec<_>>(),
            lines,
            "from {from}"
        );
        assert_eq!(page.older, None, "from {from}: nothing older is named");
        assert_eq!(page.held_back, from > 0, "from {from}");
    }
}

#[test]
fn a_line_that_is_not_known_is_said_and_its_text_is_not() {
    let file = OneFile::of(
        "{\"type\":\"a-later-form\",\"secret\":\"words\"}\nno json\n{\"type\":\"of two words\"}\n{\"w\":7}\n{\"u\":\"a-new-block\"}\n",
    );
    let page = newest(&file, &Masks::none(), &BOUNDS, 50);
    let told: Vec<Value> = page
        .items
        .iter()
        .map(|item| serde_json::to_value(&item.content).expect("an item writes"))
        .collect();
    assert_eq!(
        told,
        [
            json!({"kind": "unknown", "why": "form", "shape": "a-later-form", "bytes": 41}),
            json!({"kind": "unknown", "why": "no_json", "shape": null, "bytes": 8}),
            json!({"kind": "unknown", "why": "form", "shape": "of%20two%20words", "bytes": 24}),
            json!({"kind": "unknown", "why": "form", "shape": null, "bytes": 8}),
            json!({"kind": "unknown", "why": "form", "shape": "a-new-block", "bytes": 12}),
        ]
    );
}

#[test]
fn a_text_goes_out_as_it_is_and_a_long_one_says_that_it_was_cut() {
    let odd = "\u{1b}[2J\u{1b}]0;title\u{7} <script>alert(1)</script> \u{202e}gnp.exe\u{2066} \r\n\t\u{0}";
    let long = "\u{e9}".repeat(TEXT_MOST);
    let file = OneFile::of(words(odd) + &words(&long));
    let page = newest(&file, &Masks::none(), &BOUNDS, 50);
    assert_eq!(said(&page.items[0]), odd);
    let ItemContent::Words { text } = &page.items[1].content else {
        panic!("words: {:?}", page.items[1]);
    };
    assert_eq!(text.text.len(), TEXT_MOST);
    assert!(text.cut && text.bytes.get() == long.len() as u64);
}

// The masks.

const VALUE: &str = "swordfish-0042-lantern";

#[test]
fn a_value_is_replaced_by_its_handle_in_each_text_and_each_form() {
    let masks = guarding(VALUE);
    let handle = "vault:client/reports-db";
    let hex: String = VALUE.bytes().map(|byte| format!("{byte:02x}")).collect();
    for (text, shown, count) in [
        (VALUE.to_owned(), handle.to_owned(), 1),
        (
            format!("a {VALUE} b {VALUE}"),
            format!("a {handle} b {handle}"),
            2,
        ),
        (
            format!("\u{e9}{VALUE}\u{e9}"),
            format!("\u{e9}{handle}\u{e9}"),
            1,
        ),
        (format!("0x{hex}"), format!("0x[{handle}]"), 1),
        ("no value".to_owned(), "no value".to_owned(), 0),
    ] {
        let given = masks.shown(&text);
        assert_eq!((given.text, given.masked), (shown, count));
    }
}

#[test]
fn a_handle_stands_in_brackets_where_it_would_read_as_another_one() {
    let other = "lantern-5555-harbour";
    let (one, two) = ("vault:client/reports-db", "vault:client/mail");
    let masks = guarding_each(&[(one, VALUE), (two, other)]);
    for (text, shown) in [
        (format!("{VALUE}-old"), format!("[{one}]-old")),
        (
            format!("vault:acme/x{VALUE}"),
            format!("vault:acme/x[{one}]"),
        ),
        (format!("({VALUE}, {other})"), format!("({one}, {two})")),
        // Right beside each other, and with a part that both hold.
        (format!("{VALUE}{other}"), format!("[{one}][{two}]")),
        (format!("{VALUE}-5555-harbour."), format!("[{one}][{two}].")),
    ] {
        assert_eq!(masks.shown(&text).text, shown, "{text}");
    }
    // The next value begins with no sign of a handle, and its own handle with one.
    let signed = "(lantern-5555-harbour)";
    let both = guarding_each(&[(one, VALUE), (two, signed)]);
    assert_eq!(
        both.shown(&format!("{VALUE}{signed}")).text,
        format!("[{one}][{two}]")
    );
    let input = json!({ "file": format!("{VALUE}-old"), "both": [format!("{VALUE} {other}")] });
    assert_eq!(
        masks.input(&input.to_string()).text,
        json!({ "file": format!("[{one}]-old"), "both": [format!("{one} {two}")] }).to_string()
    );
}

#[test]
fn a_value_is_found_past_the_cut_and_across_it() {
    let masks = guarding(VALUE);
    for before in [TEXT_MOST - 5, TEXT_MOST, TEXT_MOST + 5000] {
        let given = masks.shown(&format!("{}{VALUE}", "x".repeat(before)));
        assert_eq!((given.masked, given.cut), (1, true), "after {before} bytes");
        assert!(!given.text.contains("sword"), "after {before} bytes");
    }
}

#[test]
fn a_value_in_the_input_of_a_call_is_found_as_the_tool_reads_it() {
    let value = "back\\slash \"and\" quote\n0042";
    let masks = guarding(value);
    let spelled = json!(value).to_string();
    let inside = spelled.trim_matches('"').replace('a', "\\u0061");
    // The names stay in their order, two of one name both stay, and what holds no value stays as it
    // is spelled.
    let input = format!(
        r#"{{ "path":"a\u002fb", "command":"psql {inside}","deep":[{{"{inside}":true}},12345678901234567890.10,null],"command":"" }}"#
    );
    let given = masks.input(&input);
    assert_eq!(given.masked, 2);
    assert_eq!(
        given.text,
        r#"{ "path":"a\u002fb", "command":"psql vault:client/reports-db","deep":[{"vault:client/reports-db":true},12345678901234567890.10,null],"command":"" }"#
    );
    let number = guarding("420000000042");
    assert_eq!(
        number.input(r#"{"pin":420000000042}"#).text,
        r#"{"pin":[vault:client/reports-db]}"#
    );
    assert_eq!(
        masks.input(r#"["\ud800 a","b"]"#).text,
        r#"["[no text]","b"]"#
    );
    // Deeper than a parser of JSON reads.
    let deep = |inside: &str| format!("{}\"{inside}\"{}", "[".repeat(1000), "]".repeat(1000));
    let given = masks.input(&deep(&inside));
    assert_eq!(given.masked, 1);
    assert_eq!(given.text, deep("vault:client/reports-db"));
}

#[test]
fn a_mark_that_holds_a_value_is_not_given() {
    let masks = guarding(VALUE);
    assert_eq!(masks.mark(VALUE), None);
    let id = |text| masks.mark(text).map(String::from);
    assert_eq!(id("toolu:01/a|b").as_deref(), Some("toolu:01/a|b"));
    assert_eq!(id("two words").as_deref(), Some("two%20words"));
    assert_eq!(id(&"x".repeat(300)), None);
}

#[test]
fn a_page_and_a_frame_give_no_value() {
    let file = OneFile::of(words(VALUE) + &format!("{}\n", json!({ "c": { "k": VALUE } })));
    let masks = guarding(VALUE);
    let page = newest(&file, &masks, &BOUNDS, 50);
    let page = serde_json::to_string(&page.items).expect("the items write");
    let tails = tails(&file, BOUNDS, move || Some(Arc::new(guarding(VALUE))));
    let start = cursor_at(&file, 0);
    let mut viewer = view(&tails, start);
    let frames: String = every_frame(&mut viewer)
        .iter()
        .map(TranscriptFrame::text)
        .collect();
    for text in [page, frames] {
        assert!(!text.contains("swordfish"), "{text}");
        assert_eq!(text.matches("vault:client/reports-db").count(), 2, "{text}");
    }
}

// The live end.

fn tails(
    file: &OneFile,
    bounds: Bounds,
    guards: impl Fn() -> Option<Arc<Masks>> + Send + Sync + 'static,
) -> Tails {
    Tails::new(Arc::new(file.clone()), Arc::new(guards), bounds, None)
}

fn open(file: &OneFile, bounds: Bounds) -> Tails {
    tails(file, bounds, || Some(Arc::new(Masks::none())))
}

fn view(tails: &Tails, after: Option<TranscriptCursor>) -> Viewer {
    tails
        .view(&KEY, &(Arc::new(read) as super::tail::Reader), after)
        .expect("a thread starts")
}

/// What a viewer is sent before it waits: the frames, read as a client reads them.
fn every_frame(viewer: &mut Viewer) -> Vec<TranscriptFrame> {
    let mut frames = Vec::new();
    while let Next::Frame(text) = viewer.gives() {
        assert!(frames.len() < 1000, "the stream comes to its end");
        let frame = TranscriptFrame::read(&text).expect("the frame reads");
        frames.push(frame.expect("a frame of this build"));
    }
    frames
}

/// The words of the frames, with the name of each frame that is no `transcript_appended`.
fn told(frames: &[TranscriptFrame]) -> Vec<String> {
    let mut told = Vec::new();
    for frame in frames {
        match frame {
            TranscriptFrame::Retry => told.push("(retry)".to_owned()),
            TranscriptFrame::Appended(appended) => told.extend(appended.items.iter().map(said)),
            TranscriptFrame::Reset(reset) => told.push(format!("(reset {:?})", reset.reason)),
            TranscriptFrame::CaughtUp(_) => told.push("(caught up)".to_owned()),
            TranscriptFrame::Unread(unread) => told.push(format!("(unread {:?})", unread.why)),
            TranscriptFrame::Alive => told.push("(alive)".to_owned()),
        }
    }
    told
}

fn next_told(viewer: &mut Viewer) -> Vec<String> {
    told(&every_frame(viewer))
}

#[test]
fn a_viewer_is_given_each_line_once_it_is_whole() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    assert_eq!(next_told(&mut viewer), ["(retry)", "(caught up)"]);
    let line = words("half a line");
    for (part, given) in [
        (&line[..1], vec![]),
        (&line[1..9], vec![]),
        (&line[9..line.len() - 1], vec![]),
        ("\n", vec!["half a line"]),
        ("", vec![]),
    ] {
        file.append(part);
        viewer.look();
        assert_eq!(next_told(&mut viewer), given, "after {part:?}");
    }
    file.append(&(words("one") + "{\"p\":1}\n" + &words("two") + "{\"w\""));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["one", "two"]);
}

#[test]
fn a_viewer_goes_on_where_its_page_ended_and_after_a_restart() {
    let file = OneFile::of(words("before"));
    let page = newest(&file, &Masks::none(), &BOUNDS, 50);
    file.append(&words("between"));
    let first = open(&file, BOUNDS);
    let mut viewer = view(&first, Some(page.newer));
    let frames = every_frame(&mut viewer);
    assert_eq!(told(&frames), ["(retry)", "between", "(caught up)"]);
    let Some(TranscriptFrame::CaughtUp(caught_up)) = frames.last() else {
        panic!("the last frame: {frames:?}");
    };
    drop((viewer, first));
    file.append(&words("while the daemon was away"));
    let second = open(&file, BOUNDS);
    let mut viewer = view(&second, Some(caught_up.cursor.clone()));
    assert_eq!(
        next_told(&mut viewer),
        ["(retry)", "while the daemon was away", "(caught up)"]
    );
}

#[test]
fn ten_viewers_cost_the_reads_of_one() {
    let more: String = (0..50).map(|at| words(&format!("line {at}"))).collect();
    let cost = |viewers: usize| {
        let file = OneFile::of(words("before"));
        let tails = open(&file, BOUNDS);
        let mut viewers: Vec<Viewer> = (0..viewers).map(|_| view(&tails, None)).collect();
        file.append(&more);
        file.with(|file| (file.opened, file.read) = (0, 0));
        viewers[0].look();
        for viewer in &mut viewers {
            assert_eq!(next_told(viewer).len(), 52);
        }
        file.with(|file| (file.opened, file.read))
    };
    assert_eq!(cost(10), cost(1));
}

#[test]
fn a_viewer_that_fell_behind_reads_on_at_its_own_pace_and_misses_nothing() {
    let file = OneFile::of("");
    let tails = open(&file, SMALL);
    let mut slow = view(&tails, None);
    let mut quick = view(&tails, None);
    let (mut all, mut got) = (Vec::new(), Vec::new());
    let _ = (next_told(&mut slow), next_told(&mut quick));
    for at in 0..200 {
        let line = format!("line {at}");
        file.append(&words(&line));
        all.push(line);
        quick.look();
        got.extend(next_told(&mut quick));
    }
    assert_eq!(got, all);
    assert!(quick.kept() < 200, "the newest frames alone are kept");
    assert_eq!(next_told(&mut slow), all);
}

#[test]
fn a_file_that_was_cut_or_replaced_is_said_and_read_on_from_its_end() {
    let lines = |word: &str| {
        (0..9)
            .map(|at| words(&format!("{word} {at}")))
            .collect::<String>()
    };
    for (now, reason) in [
        (words("line 0"), TranscriptResetReason::Cut),
        (String::new(), TranscriptResetReason::Cut),
        (
            lines("other") + &words("longer"),
            TranscriptResetReason::Replaced,
        ),
        (lines("LINE"), TranscriptResetReason::Replaced),
    ] {
        let file = OneFile::of(lines("line"));
        let tails = open(&file, BOUNDS);
        let mut viewer = view(&tails, None);
        let frames = every_frame(&mut viewer);
        let Some(TranscriptFrame::CaughtUp(held)) = frames.last() else {
            panic!("the last frame: {frames:?}");
        };
        file.with(|file| file.bytes = now.clone().into_bytes());
        // A file of the same length is held against the place once in a while.
        for _ in 0..HEAD_LOOKS {
            viewer.look();
        }
        assert_eq!(
            next_told(&mut viewer),
            [format!("(reset {reason:?})")],
            "{now:?}"
        );
        file.append(&words("after"));
        viewer.look();
        assert_eq!(next_told(&mut viewer), ["after"]);
        // The same of a client that comes back with the cursor of before.
        let mut late = view(&tails, Some(held.cursor.clone()));
        assert_eq!(
            next_told(&mut late),
            [
                "(retry)".to_owned(),
                format!("(reset {reason:?})"),
                "(caught up)".to_owned()
            ],
            "{now:?}"
        );
    }
}

#[test]
fn a_file_that_is_cut_while_it_is_read_gives_no_line_that_it_does_not_hold() {
    let whole: String = (0..40).map(|at| words(&format!("line {at}"))).collect();
    let now = words("another");
    for after in (0..whole.len()).step_by(37) {
        let file = OneFile::of(whole.clone());
        file.with(|file| file.then = Some((after, now.clone().into_bytes())));
        let masks = Masks::none();
        let read = page(&file.look(), reads(&masks, &SMALL), None, 50).expect("it reads");
        let lines: Vec<String> = whole.lines().map(str::to_owned).collect();
        for item in read.iter().flat_map(|page| &page.items) {
            let line = words(&said(item));
            assert!(
                line == now || lines.contains(&line.trim_end().to_owned()),
                "{line}"
            );
        }
        let file = OneFile::of("");
        let tails = open(&file, SMALL);
        let mut viewer = view(&tails, None);
        let _ = every_frame(&mut viewer);
        file.with(|file| {
            file.bytes = whole.clone().into_bytes();
            file.then = Some((after, now.clone().into_bytes()));
        });
        for _ in 0..20 {
            viewer.look();
        }
        let got = next_told(&mut viewer);
        assert!(
            got.last().is_some_and(|last| last.starts_with("(reset")) || got == ["another"],
            "cut after {after} bytes: {got:?}"
        );
    }
}

#[test]
fn a_file_that_goes_and_comes_is_said_once_each_and_one_held_for_a_moment_is_not() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let start = cursor_at(&file, 0);
    let shut = |why| file.with(|file| file.shut = why);
    shut(Some(UnreadWhy::Locked));
    for _ in 1..LOCKED_LOOKS {
        viewer.look();
    }
    assert_eq!(
        next_told(&mut viewer),
        [""; 0],
        "held for less than a second"
    );
    shut(None);
    file.append(&words("after"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["after"]);
    shut(Some(UnreadWhy::Locked));
    for _ in 0..2 * LOCKED_LOOKS {
        viewer.look();
    }
    assert_eq!(next_told(&mut viewer), ["(unread Locked)"]);
    for why in [UnreadWhy::Gone, UnreadWhy::Refused] {
        shut(Some(why));
        viewer.look();
        viewer.look();
        assert_eq!(next_told(&mut viewer), [format!("(unread {why:?})")]);
    }
    // It goes on where it stood, with what came meanwhile.
    let mut late = view(&tails, start);
    assert_eq!(next_told(&mut late), ["(retry)", "(unread Refused)"]);
    let mut placeless = view(&tails, None);
    assert_eq!(next_told(&mut placeless), ["(retry)", "(unread Refused)"]);
    file.append(&words("meanwhile"));
    let end = cursor_at(&file, file.with(|file| file.bytes.len()));
    shut(None);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["meanwhile", "(caught up)"]);
    assert_eq!(
        next_told(&mut late),
        ["before", "after", "meanwhile", "(caught up)"],
        "a client that named its place while there was nothing to read"
    );
    assert_eq!(
        next_told(&mut placeless),
        ["(reset Found)", "(caught up)"],
        "a client that never had a place"
    );
    // Nothing came meanwhile, which is told as well.
    shut(Some(UnreadWhy::Gone));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Gone)"]);
    shut(None);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(caught up)"]);
    // Another file came in its place.
    shut(Some(UnreadWhy::Gone));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Gone)"]);
    let mut named = view(&tails, end);
    file.with(|file| file.bytes = words("another conversation").repeat(4).into_bytes());
    assert_eq!(next_told(&mut named), ["(retry)", "(unread Gone)"]);
    shut(None);
    viewer.look();
    for viewer in [&mut viewer, &mut named] {
        assert_eq!(next_told(viewer), ["(reset Replaced)", "(caught up)"]);
    }
}

#[test]
fn an_unfinished_line_that_is_cut_and_written_on_comes_once_it_is_whole() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let tip = file.with(|file| file.bytes.len());
    file.append(r#"{"w":"a line that was not"#);
    viewer.look();
    assert_eq!(next_told(&mut viewer), [""; 0]);
    let length = file.with(|file| file.bytes.len());
    // It ends before the place up to which its end was sought, and the next line has begun.
    file.with(|file| file.bytes.truncate(tip + 7));
    file.append("nother\"}\n{\"w\":\"the next line begins here");
    assert!(file.with(|file| file.bytes.len()) > length);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["another"]);
    file.append("\"}\n");
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["the next line begins here"]);
}

#[test]
fn what_another_account_may_have_written_is_on_no_stream() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    // The importer moves the start of what is shown to the end of what a file held while it was
    // refused.
    let refuse = || file.with(|file| file.shut = Some(UnreadWhy::Refused));
    let pass_again = || {
        file.with(|file| {
            file.from = u64::try_from(file.bytes.len()).expect("a length");
            file.shut = None;
        });
    };
    let mut slow = view(&tails, cursor_at(&file, 0));
    refuse();
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Refused)"]);
    file.append(&words("forged"));
    pass_again();
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(reset Replaced)", "(caught up)"]);
    assert_eq!(
        next_told(&mut slow),
        ["(retry)", "(reset Replaced)", "(caught up)"]
    );
    file.append(&words("after"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["after"]);
    // A stream goes on where nothing was written meanwhile. One that lags does not, since a page holds
    // back what it lacks.
    let from = file.with(|file| file.from);
    let mut slow = view(
        &tails,
        cursor_at(&file, usize::try_from(from).expect("a place")),
    );
    assert!(slow.gives() == Next::Frame(TranscriptFrame::Retry.text().into()));
    refuse();
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Refused)"]);
    pass_again();
    file.append(&words("more"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["more", "(caught up)"]);
    assert_eq!(next_told(&mut slow), [""; 0], "it waits for the next look");
    slow.look();
    assert_eq!(next_told(&mut slow), ["(reset Replaced)", "(caught up)"]);
    // No look fell into the time in which the file was refused.
    file.append(&words("forged again"));
    pass_again();
    file.append(&words("late"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(reset Replaced)"]);
}

#[test]
fn the_rest_of_a_line_that_another_account_may_have_begun_is_on_no_stream() {
    let file = OneFile::of(words("before"));
    let line = words("forged");
    let (begun, rest) = line.split_at(4);
    file.append(begun);
    // It was refused in the middle of a line, and is read on from there.
    file.with(|file| file.from = u64::try_from(file.bytes.len()).expect("a length"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    // Nothing in the file may be shown until that line has its end, and neither may the line.
    assert_eq!(next_told(&mut viewer), ["(retry)", "(unread Refused)"]);
    assert!(matches!(
        page(&file.look(), reads(&Masks::none(), &BOUNDS), None, 50),
        Err(UnreadWhy::Refused)
    ));
    file.append(rest);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(reset Found)", "(caught up)"]);
    let newest = newest(&file, &Masks::none(), &BOUNDS, 50);
    assert_eq!((newest.items.len(), newest.held_back), (0, true));
    file.append(&words("after"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["after"]);
}

#[test]
fn a_viewer_that_reads_for_itself_gets_nothing_of_before_a_refusal() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    // The tail starts at the end, so it keeps no frame of what this one lacks.
    let mut slow = view(&tails, cursor_at(&file, 0));
    file.with(|file| {
        let forged = words("forged");
        assert_eq!(forged.len(), file.bytes.len(), "written anew in its place");
        file.bytes = forged.into_bytes();
        file.from = u64::try_from(file.bytes.len()).expect("a length");
    });
    assert_eq!(next_told(&mut slow), ["(retry)"]);
    slow.look();
    assert_eq!(next_told(&mut slow), ["(reset Replaced)", "(caught up)"]);
}

#[test]
fn a_viewer_ahead_of_the_tail_learns_of_a_cut_that_the_tail_does_not_see() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, SMALL);
    let _first = view(&tails, None);
    let lines: Vec<String> = (0..80).map(|n| words(&format!("line {n}"))).collect();
    file.append(&lines.concat());
    // A look reads a part of them, and this one read them all on its page.
    let end = file.with(|file| file.bytes.len());
    let mut ahead = view(&tails, cursor_at(&file, end));
    assert_eq!(next_told(&mut ahead), ["(retry)"]);
    ahead.look();
    assert_eq!(next_told(&mut ahead), [""; 0], "the tail is not there yet");
    let cut = end - lines[79].len();
    file.with(|file| file.bytes.truncate(cut));
    ahead.look();
    assert_eq!(next_told(&mut ahead)[0], "(reset Cut)");
}

#[test]
fn a_look_that_panics_ends_its_viewers_and_the_next_one_reads_anew() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let panics: super::tail::Reader = Arc::new(|line: &[u8]| {
        assert!(
            !line.windows(4).any(|word| word == b"boom"),
            "a line that the reader does not stand"
        );
        read(line)
    });
    let mut viewer = tails.view(&KEY, &panics, None).expect("a thread starts");
    assert_eq!(next_told(&mut viewer), ["(retry)", "(caught up)"]);
    file.append(&words("boom"));
    viewer.look();
    assert!(viewer.gives() == Next::End);
    let mut next = view(&tails, cursor_at(&file, 0));
    assert_eq!(
        next_told(&mut next),
        ["(retry)", "before", "boom", "(caught up)"]
    );
}

#[test]
fn a_session_with_no_file_yet_is_found_once_it_has_one() {
    let file = OneFile::default();
    file.with(|file| file.shut = Some(UnreadWhy::NoneListed));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    assert_eq!(next_told(&mut viewer), ["(retry)", "(unread NoneListed)"]);
    file.with(|file| file.shut = None);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(reset Found)", "(caught up)"]);
    file.append(&words("the first"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["the first"]);
}

#[test]
fn where_the_vault_gives_no_matcher_no_text_is_given() {
    let file = OneFile::of(words("before"));
    let opened = Arc::new(Mutex::new(true));
    let asks = Arc::clone(&opened);
    let tails = tails(&file, BOUNDS, move || {
        let open = *asks.lock().unwrap_or_else(PoisonError::into_inner);
        open.then(|| Arc::new(Masks::none()))
    });
    let set = |open| *opened.lock().unwrap_or_else(PoisonError::into_inner) = open;
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    set(false);
    file.append(&words("not to be shown"));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Unmasked)"]);
    let mut late = view(&tails, cursor_at(&file, 0));
    assert_eq!(next_told(&mut late), ["(retry)", "(unread Unmasked)"]);
    set(true);
    for _ in 0..HEAD_LOOKS {
        viewer.look();
    }
    assert_eq!(
        next_told(&mut viewer),
        ["not to be shown", "(caught up)"],
        "it is shown once the values are told in it"
    );
    assert_eq!(
        next_told(&mut late),
        ["before", "not to be shown", "(caught up)"]
    );
}

#[test]
fn a_file_that_comes_back_while_the_vault_gives_no_matcher_is_not_said_to_be_read() {
    let file = OneFile::of(words("before"));
    let opened = Arc::new(Mutex::new(true));
    let asks = Arc::clone(&opened);
    let tails = tails(&file, BOUNDS, move || {
        let open = *asks.lock().unwrap_or_else(PoisonError::into_inner);
        open.then(|| Arc::new(Masks::none()))
    });
    let set = |open| *opened.lock().unwrap_or_else(PoisonError::into_inner) = open;
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    file.with(|file| file.shut = Some(UnreadWhy::Gone));
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Gone)"]);
    // It comes back with nothing new, and a page would give no text now.
    set(false);
    file.with(|file| file.shut = None);
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(unread Unmasked)"]);
    set(true);
    for _ in 0..HEAD_LOOKS {
        viewer.look();
    }
    assert_eq!(next_told(&mut viewer), ["(caught up)"]);
}

#[test]
fn a_viewer_that_lags_is_told_that_the_vault_gives_no_matcher_though_the_file_rests() {
    let file = OneFile::of(words("before"));
    let opened = Arc::new(Mutex::new(true));
    let asks = Arc::clone(&opened);
    let tails = tails(&file, BOUNDS, move || {
        let open = *asks.lock().unwrap_or_else(PoisonError::into_inner);
        open.then(|| Arc::new(Masks::none()))
    });
    let set = |open| *opened.lock().unwrap_or_else(PoisonError::into_inner) = open;
    let mut slow = view(&tails, cursor_at(&file, 0));
    set(false);
    assert_eq!(next_told(&mut slow), ["(retry)", "(unread Unmasked)"]);
    let mut looked = || {
        let mut told = Vec::new();
        for _ in 0..HEAD_LOOKS {
            slow.look();
            told.extend(next_told(&mut slow));
        }
        told
    };
    assert_eq!(looked(), [""; 0], "it is said once");
    set(true);
    assert_eq!(looked(), ["before", "(caught up)"]);
}

#[test]
fn a_frame_that_is_kept_is_given_only_while_the_vault_knows_the_same_values() {
    let file = OneFile::of(words("before"));
    let guarded = Arc::new(Mutex::new(Arc::new(Masks::none())));
    let asks = Arc::clone(&guarded);
    let tails = tails(&file, BOUNDS, move || {
        Some(Arc::clone(
            &asks.lock().unwrap_or_else(PoisonError::into_inner),
        ))
    });
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let end = cursor_at(&file, file.with(|file| file.bytes.len()));
    file.append(&words(VALUE));
    viewer.look();
    assert_eq!(viewer.kept(), 1);
    assert_eq!(next_told(&mut viewer), [VALUE], "no handle covers it yet");
    // It is stored, and the client comes back to the place before it.
    *guarded.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(guarding(VALUE));
    let mut back = view(&tails, end);
    assert_eq!(
        next_told(&mut back),
        ["(retry)", "vault:client/reports-db", "(caught up)"]
    );
}

#[tokio::test]
async fn the_thread_of_the_looks_ends_with_the_last_viewer_and_at_the_stop() {
    let file = OneFile::of(words("before"));
    let looked_at = |every| {
        Tails::new(
            Arc::new(file.clone()),
            Arc::new(|| Some(Arc::new(Masks::none()))),
            BOUNDS,
            Some(every),
        )
    };
    let tails = looked_at(Duration::from_millis(1));
    let (one, other) = (view(&tails, None), view(&tails, None));
    drop(one);
    assert!(!tails.rests(), "the other still views it");
    drop(other);
    tails.rest().await;
    // At the stop it does not wait for its next look, and the viewer may stay.
    let tails = looked_at(Duration::from_secs(86_400));
    let _viewer = view(&tails, None);
    tails.stop();
    tails.rest().await;
}

#[test]
fn an_id_that_holds_a_value_of_the_vault_is_left_out() {
    let masks = guarding(VALUE);
    let line = |id: &str| Whole {
        start: 0,
        end: 9,
        bytes: Some(id.as_bytes().to_vec()),
    };
    // Each place in which a line names an id or a form of the harness.
    let known = |line: &[u8]| {
        let id = Some(String::from_utf8_lossy(line).into_owned());
        let said = |what| Said {
            at: None,
            by: By::Agent,
            request: id.clone(),
            what,
        };
        Some(Line::Items(vec![
            said(What::Call {
                call: id.clone(),
                tool: Raw::new("Bash"),
                input: RawInput::new(&serde_json::value::to_raw_value(&1).expect("a number")),
            }),
            said(What::Unknown {
                shape: id.clone(),
                bytes: 1,
            }),
        ]))
    };
    let unknown = |line: &[u8]| {
        Some(Line::Unknown {
            shape: Some(String::from_utf8_lossy(line).into_owned()),
        })
    };
    let given = |id: &str| {
        let mut text = String::new();
        let reads: [ReadLine<'_>; 2] = [&known, &unknown];
        for read in reads {
            let Gives::Items(items) = gives(&line(id), read, &masks) else {
                panic!("the line gives items");
            };
            text += &serde_json::to_string(&items).expect("the items are written");
        }
        text.matches(id).count()
    };
    assert_eq!(given("an-id-of-the-harness"), 5);
    assert_eq!(given(VALUE), 0);
    assert_eq!(given(&format!("id-{VALUE}")), 0);
}

#[test]
fn a_file_is_held_open_by_no_viewer_that_waits() {
    // Another program cannot put a file over one that is open, on Windows.
    let file = OneFile::of(words("before"));
    let held = || file.with(|file| file.held);
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let mut slow = view(&tails, cursor_at(&file, 0));
    assert_eq!(held(), 0, "after the first look");
    let _ = (every_frame(&mut viewer), every_frame(&mut slow));
    assert_eq!(held(), 0, "while two viewers wait");
    file.append(&words("after"));
    viewer.look();
    assert_eq!(held(), 0, "after a look that read");
    let _ = (every_frame(&mut viewer), every_frame(&mut slow));
    assert_eq!(held(), 0, "after its frames");
    let look = file.look();
    assert_eq!(held(), 1, "a look holds it");
    drop(look);
    let _ = newest(&file, &Masks::none(), &BOUNDS, 50);
    assert_eq!(held(), 0, "after a page");
}

#[test]
fn a_file_that_rests_is_opened_once_in_many_looks() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let opened = |looks: u32, viewer: &mut Viewer| {
        file.with(|file| file.opened = 0);
        for _ in 0..looks {
            viewer.look();
        }
        file.with(|file| file.opened)
    };
    assert_eq!(opened(HEAD_LOOKS - 1, &mut viewer), 0, "it rests");
    assert_eq!(opened(1, &mut viewer), 1, "it is time");
    assert_eq!(opened(3 * HEAD_LOOKS, &mut viewer), 3);
    file.append(&words("after"));
    assert_eq!(opened(1, &mut viewer), 1, "it grew");
    assert_eq!(next_told(&mut viewer), ["after"]);
    // Half a line is no reason to open it again.
    file.append("{\"w\":");
    assert_eq!(opened(3, &mut viewer), 1);
    assert_eq!(next_told(&mut viewer), [""; 0]);
}

#[test]
fn a_file_that_is_written_anew_in_its_place_is_told_at_the_next_look() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    file.with(|file| {
        file.bytes = words("behind").into_bytes();
        file.written += 1;
    });
    viewer.look();
    assert_eq!(next_told(&mut viewer), ["(reset Replaced)"]);
}

#[test]
fn a_right_that_is_taken_is_told_in_time_and_no_line_is_shown_before() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let judged = |why| file.with(|file| file.judged = why);
    judged(Some(UnreadWhy::Refused));
    let looks = |viewer: &mut Viewer| {
        let mut looks = 0;
        loop {
            viewer.look();
            looks += 1;
            assert!(looks <= HEAD_LOOKS, "nothing is told in time");
            let told = next_told(viewer);
            if !told.is_empty() {
                return (looks, told);
            }
        }
    };
    let refused = vec!["(unread Refused)".to_owned()];
    assert_eq!(looks(&mut viewer), (HEAD_LOOKS, refused.clone()));
    judged(None);
    assert_eq!(looks(&mut viewer).1, ["(caught up)"]);
    // A file that grows is judged before the first byte of it is read.
    judged(Some(UnreadWhy::Refused));
    file.append(&words("forged"));
    assert_eq!(looks(&mut viewer), (1, refused));
}

#[test]
fn a_file_is_looked_at_by_nobody_once_its_last_viewer_went() {
    let file = OneFile::of(words("before"));
    let tails = open(&file, BOUNDS);
    let viewers: Range<usize> = 0..3;
    let viewers: Vec<Viewer> = viewers.map(|_| view(&tails, None)).collect();
    assert_eq!(tails.viewed(), 1);
    drop(viewers);
    assert_eq!(tails.viewed(), 0);
}

/// A line of 5 MiB that comes in pieces costs each look what was added, and no look the whole.
#[test]
fn a_long_line_that_is_being_written_is_not_read_again_at_each_look() {
    let file = OneFile::of("");
    let tails = open(&file, BOUNDS);
    let mut viewer = view(&tails, None);
    let _ = every_frame(&mut viewer);
    let piece = "x".repeat(256 * 1024);
    file.append("{\"w\":\"");
    for at in 0..20 {
        file.append(&piece);
        file.with(|file| file.read = 0);
        viewer.look();
        let read = file.with(|file| file.read);
        assert!(read < 300 * 1024, "look {at} read {read} bytes");
    }
    file.append("\"}\n");
    viewer.look();
    let frames = every_frame(&mut viewer);
    let [TranscriptFrame::Appended(appended)] = frames.as_slice() else {
        panic!("one frame: {}", frames.len());
    };
    let ItemContent::Words { text } = &appended.items[0].content else {
        panic!("words: {:?}", appended.items[0]);
    };
    assert_eq!(text.bytes.get(), 20 * 256 * 1024);
}

#[test]
fn nothing_that_holds_a_text_prints_it() {
    let file = OneFile::of(words("invented words"));
    let page = newest(&file, &Masks::none(), &BOUNDS, 50);
    let printed = format!("{:?}", page.items);
    assert!(!printed.contains("invented"), "{printed}");
}

/// The title of a line of these tests: `given <name>` or `made <title>`.
fn titled(line: &[u8]) -> Option<(Raw, TitledBy)> {
    let line = std::str::from_utf8(line).ok()?;
    let given = line
        .strip_prefix("given ")
        .map(|text| (text, TitledBy::Given));
    let made = line
        .strip_prefix("made ")
        .map(|text| (text, TitledBy::Harness));
    given.or(made).map(|(text, by)| (Raw::new(text), by))
}

fn title_of(file: &OneFile, masks: &Masks) -> Option<(String, TitledBy)> {
    title(&file.look(), titled, masks)
        .expect("the file reads")
        .map(|(title, by)| (title.text, by))
}

#[test]
fn the_last_name_that_was_given_is_the_title_and_else_the_last_that_was_made() {
    let none = Masks::none();
    let of = |text: &str| title_of(&OneFile::of(text), &none);
    let given = |text: &str| Some((text.to_owned(), TitledBy::Given));
    let made = |text: &str| Some((text.to_owned(), TitledBy::Harness));
    assert_eq!(of("made a\nmade b\nwords\n"), made("b"));
    assert_eq!(of("given a\ngiven b\nmade c\nwords\n"), given("b"));
    for without in ["", "\n", "words\n", "made a", "words\ngiven a"] {
        assert_eq!(
            of(without),
            None,
            "{without:?}: a line without an end is none yet"
        );
    }
    let long = "e".repeat(TITLE_MOST + 1);
    let (title, _) = title(&OneFile::of(format!("made {long}\n")).look(), titled, &none)
        .expect("the file reads")
        .expect("a title");
    assert!(title.cut && title.text.len() == TITLE_MOST);
    let guarded = OneFile::of("made open it with quince-4417-lantern\n");
    let (masked, _) = title_of(&guarded, &guarding("quince-4417-lantern")).expect("a title");
    assert_eq!(masked, "open it with vault:client/reports-db");
}

#[test]
fn a_value_across_the_cut_of_a_title_is_found_before_it_is_cut() {
    for before in [TITLE_MOST - 10, TITLE_MOST - 1, TITLE_MOST] {
        let long = OneFile::of(format!("made {}{VALUE}\n", " ".repeat(before)));
        let (title, _) = title(&long.look(), titled, &guarding(VALUE))
            .expect("the file reads")
            .expect("a title");
        assert_eq!((title.masked, title.cut), (1, true), "after {before} bytes");
        assert!(!title.text.contains("sword"), "after {before} bytes");
    }
}

#[test]
fn a_title_is_looked_for_in_the_end_of_the_file_alone_and_not_before_its_trusted_part() {
    // A list asks for a hundred titles at once.
    const { assert!(TAIL <= 256 * 1024) };
    let none = Masks::none();
    let tail = usize::try_from(TAIL).expect("a length");
    let file = |after: usize| OneFile::of(format!("words\nmade a\n{}\n", "e".repeat(after - 1)));
    // The end that is read begins with the line, or with its second byte.
    let whole = tail - "made a\n".len();
    assert_eq!(
        title_of(&file(whole), &none)
            .map(|(text, _)| text)
            .as_deref(),
        Some("a")
    );
    let before = file(whole + 1);
    assert_eq!(title_of(&before, &none), None);
    assert!(
        before.with(|file| file.read) <= tail + 1,
        "it reads no more than the end"
    );
    // Nor does it where the trusted part begins within a line that is longer.
    let file = OneFile::of(format!("{}\nmade a\n", "e".repeat(4 * tail)));
    file.with(|file| file.from = 10);
    assert_eq!(
        title_of(&file, &none),
        Some(("a".to_owned(), TitledBy::Harness))
    );
    assert!(file.with(|file| file.read) <= tail + 1);
    // Another account may have written what stands before the trusted part.
    let before = "words\nmade a\n";
    let file = OneFile::of(format!("{before}words\n"));
    file.with(|file| file.from = before.len() as u64);
    assert_eq!(title_of(&file, &none), None);
    file.append("made b\n");
    assert_eq!(
        title_of(&file, &none).map(|(text, _)| text).as_deref(),
        Some("b")
    );
    // It may begin with the second byte of the file, or lie past the end of one that was cut.
    for (text, from, title) in [
        ("made a\n", 1, None),
        ("\nmade a\n", 1, Some("a")),
        ("made a\n", 7, None),
        ("made a\n", 8, None),
        ("\n", 5, None),
    ] {
        let file = OneFile::of(text);
        file.with(|file| file.from = from);
        let found = title_of(&file, &none).map(|(text, _)| text);
        assert_eq!(found.as_deref(), title, "{text:?} from {from}");
    }
}
