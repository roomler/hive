//! `hive setup claude` on the bytes of a settings file: the corpus of invented files of
//! `fixtures/setup/`, each in every layout that a person's file may have, and files drawn at random
//! with a change of the person's after setup.
//!
//! Each file of the corpus is held in its own layout and in the layouts made from it: with the line
//! ends of Windows, without a line end at its end, indented by tabs, with a byte order mark, and
//! the three together. The files of the repository keep one layout (`.gitattributes`,
//! `.editorconfig`), so the others are made here.

use std::fs;
use std::path::{Path, PathBuf};

use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::json::{self, Shape, Spanned};
use hive_claude::setup::{
    Entries, Form, Planned, Record, STATUS_WORDS, SetupError, group, hook_url, is_hive_handler,
    plan, undo,
};
use proptest::prelude::*;
use serde_json::Value;

const BINARY: &str = "/opt/hive/bin/hive";
const KEY: &str = "fedcba9876543210";

fn entries() -> Entries {
    Entries {
        binary: BINARY.into(),
        status_line: format!("{BINARY}{STATUS_WORDS}{KEY}"),
        home: None,
        form: Form::Command,
    }
}

/// The entries of the form `http`, with an invented key.
fn http() -> Entries {
    Entries {
        form: Form::Http {
            url: hook_url(4317),
            key: "an-invented-key-of-forty-three-characters-1".to_owned(),
        },
        ..entries()
    }
}

/// The entries of the command and of the form `http`, which each property holds.
fn each_form() -> [(&'static str, Entries); 2] {
    [("command", entries()), ("http", http())]
}

fn corpus() -> Vec<(PathBuf, Vec<u8>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("setup");
    let mut files: Vec<(PathBuf, Vec<u8>)> = fs::read_dir(&folder)
        .unwrap_or_else(|why| panic!("{} reads: {why}", folder.display()))
        .map(|entry| {
            let path = entry.expect("an entry of the corpus").path();
            let bytes = fs::read(&path).expect("a file of the corpus reads");
            (path, bytes)
        })
        .collect();
    files.sort();
    assert!(files.len() >= 9, "the corpus holds its files");
    files
}

/// The file with each line end written as Windows writes it.
fn crlf(text: &[u8]) -> Vec<u8> {
    String::from_utf8(text.to_vec())
        .unwrap()
        .replace('\n', "\r\n")
        .into_bytes()
}

/// The file without the line end at its end.
fn unended(text: &[u8]) -> Vec<u8> {
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    text.strip_suffix(b"\r").unwrap_or(text).to_vec()
}

/// The file indented by tabs, one for each step of its own indentation.
fn tabbed(text: &[u8]) -> Vec<u8> {
    let step = json::style(text).indent.len();
    let text = String::from_utf8(text.to_vec()).unwrap();
    text.split('\n')
        .map(|line| {
            let lead = line.len() - line.trim_start_matches(' ').len();
            if step > 0 && lead % step == 0 {
                format!("{}{}", "\t".repeat(lead / step), &line[lead..])
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .into_bytes()
}

/// The file after a byte order mark.
fn marked(text: &[u8]) -> Vec<u8> {
    [&b"\xEF\xBB\xBF"[..], text].concat()
}

/// Each layout of a file of the corpus, by name.
fn layouts(text: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("as it is", text.to_vec()),
        ("CRLF", crlf(text)),
        ("no line end at the end", unended(text)),
        ("tabs", tabbed(text)),
        ("byte order mark", marked(text)),
        ("CRLF, tabs, no line end", unended(&crlf(&tabbed(text)))),
    ]
}

/// The value of a file, without a byte order mark.
fn value(text: &[u8]) -> Value {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    serde_json::from_slice(text)
        .unwrap_or_else(|why| panic!("{:?} reads as JSON: {why}", String::from_utf8_lossy(text)))
}

/// The record with a file as setup left it that differs from the file in a space at its end, so
/// that undo of the file as setup left it takes Hive's entries out one by one.
fn by_the_spans(record: &Record) -> Record {
    let mut record = record.clone();
    record.after.push(b' ');
    record
}

#[test]
fn the_corpus_round_trips_byte_for_byte() {
    for (form, entries) in each_form() {
        round_trips(form, &entries);
    }
}

fn round_trips(form: &str, entries: &Entries) {
    for (path, text) in corpus() {
        for (layout, before) in layouts(&text) {
            let named = format!("{} ({layout}, the form {form})", path.display());
            let Planned { after, record } = plan(Some(&before), entries)
                .unwrap_or_else(|why| panic!("{named}: setup plans: {why}"));
            json::read(&after)
                .unwrap_or_else(|why| panic!("{named}: the file after reads: {why:?}"));
            let set = value(&after);
            for point in HookPoint::READ {
                let ours: Vec<&Value> = set["hooks"][point.name()]
                    .as_array()
                    .unwrap_or_else(|| panic!("{named}: a list at {}", point.name()))
                    .iter()
                    .filter(|group| {
                        group["hooks"]
                            .as_array()
                            .is_some_and(|handlers| handlers.iter().any(is_hive_handler))
                    })
                    .collect();
                assert_eq!(
                    ours,
                    [&group(*point, entries).value()],
                    "{named}: one group of Hive's at {}",
                    point.name()
                );
            }
            assert_eq!(
                set["statusLine"]["command"],
                entries.status_line.as_str(),
                "{named}"
            );
            assert_eq!(
                plan(Some(&after), entries),
                Err(SetupError::AlreadySet),
                "{named}: setup does not set up twice"
            );
            assert_eq!(
                undo(&after, &record).unwrap().as_deref(),
                Some(before.as_slice()),
                "{named}: undo of the file as setup left it"
            );
            assert_eq!(
                undo(&after, &by_the_spans(&record)).unwrap().as_deref(),
                Some(before.as_slice()),
                "{named}: undo by the spans of Hive's entries"
            );
            let windows = before.windows(2).any(|pair| pair == b"\r\n");
            if windows {
                let bare = after
                    .iter()
                    .enumerate()
                    .any(|(at, &byte)| byte == b'\n' && (at == 0 || after[at - 1] != b'\r'));
                assert!(
                    !bare,
                    "{named}: every line end that setup writes is the file's own"
                );
            }
            if layout.contains("tabs") && json::style(&before).indent == "\t" {
                let spaced = String::from_utf8_lossy(&after)
                    .lines()
                    .any(|line| line.starts_with(' '));
                assert!(
                    !spaced,
                    "{named}: every line that setup writes is indented by tabs"
                );
            }
            let rewritten = serde_json::to_vec_pretty(&set).unwrap();
            let undone = undo(&rewritten, &record)
                .unwrap_or_else(|why| {
                    panic!("{named}: undo after the harness wrote the file: {why}")
                })
                .expect("a file");
            assert_eq!(
                value(&undone),
                value(&before),
                "{named}: undo after the harness wrote the file again gives the settings before"
            );
        }
    }
}

#[test]
fn an_edit_of_hives_entries_makes_undo_change_nothing() {
    let before = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join("setup")
            .join("own-hooks.json"),
    )
    .unwrap();
    let planned = plan(Some(&before), &entries()).unwrap();
    let after = String::from_utf8(planned.after.clone()).unwrap();
    let edits: [(&str, String, &str); 4] = [
        (
            "a timeout of Hive's hook",
            after.replacen("\"timeout\": 5", "\"timeout\": 9", 1),
            "hooks.PreToolUse",
        ),
        (
            "a handler of the person's in a group of Hive's",
            after.replacen(
                "\"timeout\": 5\n",
                "\"timeout\": 5\n          },\n          {\n            \"type\": \"command\",\n            \"command\": \"mine\"\n",
                1,
            ),
            "hooks.PreToolUse",
        ),
        (
            "a group of Hive's at a point of the person's",
            after.replacen(
                "\"Notification\": [",
                "\"Notification\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"/opt/hive/hive\", \"args\": [\"hook\", \"claude-code\"]}]}, ",
                1,
            ),
            "hooks.Notification",
        ),
        (
            "the key of Hive's status line",
            after.replacen(KEY, "0000000000000000", 1),
            "statusLine",
        ),
    ];
    for (what, now, key) in edits {
        assert_ne!(now, after, "{what}: the edit changed the file");
        assert_eq!(
            undo(now.as_bytes(), &planned.record)
                .map(|undone| undone.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())),
            Err(SetupError::Changed { key: key.into() }),
            "{what}"
        );
    }
}

/// A value of the person's settings, drawn.
#[derive(Clone, Debug)]
enum Doc {
    Object(Vec<(String, Doc)>),
    Array(Vec<Doc>),
    Text(String),
    Plain(&'static str),
}

/// How a drawn file is laid out.
#[derive(Clone, Debug)]
struct Layout {
    step: &'static str,
    newline: &'static str,
    ended: bool,
    marked: bool,
    lines: bool,
    /// For each container in the order of the rendering: on one line, or one item to a line.
    inline: Vec<bool>,
    /// The white space inside an empty container, by the same count.
    empty: Vec<&'static str>,
}

struct Renderer<'a> {
    layout: &'a Layout,
    count: usize,
}

impl Renderer<'_> {
    fn next(&mut self) -> (bool, &'static str) {
        let at = self.count;
        self.count += 1;
        let inline = self.layout.inline[at % self.layout.inline.len()];
        let empty = self.layout.empty[at % self.layout.empty.len()];
        (inline || !self.layout.lines, empty)
    }

    fn render(&mut self, doc: &Doc, base: &str, out: &mut String) {
        let (open, close, items): (char, char, Vec<(Option<&String>, &Doc)>) = match doc {
            Doc::Text(text) => return out.push_str(&json::quote(text)),
            Doc::Plain(text) => return out.push_str(text),
            Doc::Object(members) => (
                '{',
                '}',
                members
                    .iter()
                    .map(|(key, value)| (Some(key), value))
                    .collect(),
            ),
            Doc::Array(items) => ('[', ']', items.iter().map(|item| (None, item)).collect()),
        };
        let (inline, empty) = self.next();
        out.push(open);
        if items.is_empty() {
            if self.layout.lines {
                out.push_str(&empty.replace('\n', self.layout.newline));
            }
            out.push(close);
            return;
        }
        let inner = format!("{base}{}", self.layout.step);
        for (index, (key, value)) in items.into_iter().enumerate() {
            if index > 0 {
                out.push(',');
                if inline && self.layout.lines {
                    out.push(' ');
                }
            }
            if !inline {
                out.push_str(self.layout.newline);
                out.push_str(&inner);
            }
            if let Some(key) = key {
                out.push_str(&json::quote(key));
                out.push_str(if self.layout.lines { ": " } else { ":" });
            }
            self.render(value, &inner, out);
        }
        if !inline {
            out.push_str(self.layout.newline);
            out.push_str(base);
        }
        out.push(close);
    }
}

fn render(doc: &Doc, layout: &Layout) -> Vec<u8> {
    let mut out = String::new();
    if layout.marked {
        out.push('\u{feff}');
    }
    Renderer { layout, count: 0 }.render(doc, "", &mut out);
    if layout.ended {
        out.push_str(layout.newline);
    }
    out.into_bytes()
}

fn leaf() -> impl Strategy<Value = Doc> {
    prop_oneof![
        "[a-z \u{e9}\"\\\\/]{0,8}".prop_map(Doc::Text),
        prop::sample::select(vec!["0", "-1.5e+3", "42", "2E-2", "true", "false", "null"])
            .prop_map(Doc::Plain),
    ]
}

fn object_of(value: impl Strategy<Value = Doc>, most: usize) -> impl Strategy<Value = Doc> {
    prop::collection::btree_map("[a-z]{1,6}", value, 0..most)
        .prop_map(|members| Doc::Object(members.into_iter().collect()))
}

fn person_value() -> impl Strategy<Value = Doc> {
    leaf().prop_recursive(3, 16, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Doc::Array),
            object_of(inner, 4),
        ]
    })
}

/// A group of the person's at a point: a matcher where it has one, and handlers of the person's.
fn person_group() -> impl Strategy<Value = Doc> {
    (
        prop::option::of("[A-Za-z|]{1,8}"),
        prop::collection::vec("[a-z ./~-]{1,12}", 0..3),
    )
        .prop_map(|(matcher, commands)| {
            let mut members = Vec::new();
            if let Some(matcher) = matcher {
                members.push(("matcher".to_owned(), Doc::Text(matcher)));
            }
            let handlers = commands
                .into_iter()
                .map(|command| {
                    Doc::Object(vec![
                        ("type".to_owned(), Doc::Text("command".to_owned())),
                        ("command".to_owned(), Doc::Text(command)),
                    ])
                })
                .collect();
            members.push(("hooks".to_owned(), Doc::Array(handlers)));
            Doc::Object(members)
        })
}

/// A settings file of the person's: members of its own, and where it has them, hooks at some
/// points that setup reads and at some that it does not, and a status line.
fn settings() -> impl Strategy<Value = Doc> {
    let points: Vec<&'static str> = HookPoint::READ
        .iter()
        .map(|point| point.name())
        .chain(["Notification", "PreCompact"])
        .collect();
    let hooks = prop::collection::btree_map(
        prop::sample::select(points),
        prop::collection::vec(person_group(), 0..3),
        0..5,
    )
    .prop_map(|points| {
        Doc::Object(
            points
                .into_iter()
                .map(|(point, groups)| (point.to_owned(), Doc::Array(groups)))
                .collect(),
        )
    });
    let status =
        ("[a-z ./~'\"\\\\-]{1,16}", prop::option::of(0..4u8)).prop_map(|(command, padding)| {
            let mut members = vec![
                ("type".to_owned(), Doc::Text("command".to_owned())),
                ("command".to_owned(), Doc::Text(command)),
            ];
            if let Some(padding) = padding {
                members.push((
                    "padding".to_owned(),
                    Doc::Plain(["0", "1", "2", "3"][usize::from(padding)]),
                ));
            }
            Doc::Object(members)
        });
    (
        prop::collection::btree_map("[a-z]{1,6}", person_value(), 0..5),
        prop::option::of(hooks),
        prop::option::of(status),
        any::<prop::sample::Index>(),
    )
        .prop_map(|(own, hooks, status, at)| {
            let mut members: Vec<(String, Doc)> = own.into_iter().collect();
            for (key, value) in [("hooks", hooks), ("statusLine", status)] {
                if let Some(value) = value {
                    let place = at.index(members.len() + 1);
                    members.insert(place, (key.to_owned(), value));
                }
            }
            Doc::Object(members)
        })
}

fn layout() -> impl Strategy<Value = Layout> {
    (
        prop::sample::select(vec!["  ", "    ", "\t"]),
        prop::sample::select(vec!["\n", "\r\n"]),
        any::<bool>(),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.85),
        prop::collection::vec(prop::bool::weighted(0.2), 1..12),
        prop::collection::vec(prop::sample::select(vec!["", " ", "\n", "\n  "]), 1..6),
    )
        .prop_map(
            |(step, newline, ended, marked, lines, inline, empty)| Layout {
                step,
                newline,
                ended,
                marked,
                lines,
                inline,
                empty,
            },
        )
}

/// One step of a path into a value.
#[derive(Clone, PartialEq, Debug)]
enum Step {
    Key(String),
    Index(usize),
}

fn at<'a>(root: &'a Spanned, path: &[Step]) -> &'a Spanned {
    path.iter()
        .fold(root, |value, step| match (step, &value.value) {
            (Step::Key(key), Shape::Object(members)) => {
                &members
                    .iter()
                    .find(|member| &member.key == key)
                    .expect("the key")
                    .value
            }
            (Step::Index(index), Shape::Array(items)) => &items[*index],
            _ => panic!("no value at {path:?}"),
        })
}

/// A change of the person's that leaves Hive's entries whole, made by path, so that it can be made
/// in the file before setup and in the file after it alike.
#[derive(Clone, Debug)]
enum Change {
    /// A value of no object and no array is written as another.
    Value(Vec<Step>, &'static str),
    /// A new item goes first in a container that has items.
    First(Vec<Step>),
    /// An item that is not first in its container goes, with the comma and the white space before
    /// it.
    Gone(Vec<Step>, usize),
}

fn item_spans(container: &Spanned) -> Vec<std::ops::Range<usize>> {
    match &container.value {
        Shape::Object(members) => members.iter().map(|member| member.span.clone()).collect(),
        Shape::Array(items) => items.iter().map(|item| item.span.clone()).collect(),
        _ => Vec::new(),
    }
}

/// Every change of the person's that a file allows.
fn changes(root: &Spanned) -> Vec<Change> {
    fn walk(value: &Spanned, path: &mut Vec<Step>, out: &mut Vec<Change>) {
        let hive_touches = |path: &[Step], step: &Step| {
            matches!((path, step), ([], Step::Key(key)) if key == "hooks" || key == "statusLine")
                || matches!((path, step), ([Step::Key(status)], Step::Key(key)) if status == "statusLine" && key == "command")
        };
        let children: Vec<(Step, &Spanned)> = match &value.value {
            Shape::Object(members) => members
                .iter()
                .map(|member| (Step::Key(member.key.clone()), &member.value))
                .collect(),
            Shape::Array(items) => items
                .iter()
                .enumerate()
                .map(|(index, item)| (Step::Index(index), item))
                .collect(),
            Shape::String(_) | Shape::Other => {
                out.push(Change::Value(path.clone(), "\"changed\""));
                out.push(Change::Value(path.clone(), "7"));
                return;
            }
        };
        if !children.is_empty() {
            out.push(Change::First(path.clone()));
        }
        for (index, (step, child)) in children.into_iter().enumerate() {
            if index > 0 && !hive_touches(path, &step) {
                out.push(Change::Gone(path.clone(), index));
            }
            let skip = matches!((path.as_slice(), &step), ([Step::Key(status)], Step::Key(key)) if status == "statusLine" && key == "command");
            if !skip {
                path.push(step);
                walk(child, path, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut Vec::new(), &mut out);
    out
}

fn changed(text: &[u8], change: &Change) -> Vec<u8> {
    let root = json::read(text).expect("the file reads");
    let (span, with): (std::ops::Range<usize>, Vec<u8>) = match change {
        Change::Value(path, with) => (at(&root, path).span.clone(), with.as_bytes().to_vec()),
        Change::First(path) => {
            let container = at(&root, path);
            let open = container.span.start + 1;
            let with = match container.value {
                Shape::Object(_) => "\"zz_new\": 1,",
                _ => "0,",
            };
            (open..open, with.as_bytes().to_vec())
        }
        Change::Gone(path, index) => {
            let spans = item_spans(at(&root, path));
            (spans[index - 1].end..spans[*index].end, Vec::new())
        }
    };
    [&text[..span.start], &with, &text[span.end..]].concat()
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// Setup, any change of the person's that leaves Hive's entries whole, and undo give the file
    /// before setup with that change in it, byte for byte.
    #[test]
    fn setup_any_edit_outside_hives_entries_and_undo_give_before_with_the_edit(
        doc in settings(),
        layout in layout(),
        pick in any::<prop::sample::Index>(),
        form in any::<prop::sample::Index>(),
    ) {
        let before = render(&doc, &layout);
        let (_, entries) = &each_form()[form.index(2)];
        let Planned { after, record } = plan(Some(&before), entries)
            .unwrap_or_else(|why| panic!("{:?}: {why}", String::from_utf8_lossy(&before)));
        prop_assert_eq!(undo(&after, &by_the_spans(&record)).unwrap(), Some(before.clone()));
        let all = changes(&json::read(&before).unwrap());
        if all.is_empty() {
            // An empty object of the person's has nothing to change but by adding to it.
            return Ok(());
        }
        let change = &all[pick.index(all.len())];
        let before_changed = changed(&before, change);
        let after_changed = changed(&after, change);
        prop_assert!(json::read(&after_changed).is_ok());
        prop_assert_eq!(
            undo(&after_changed, &record).map(|undone| undone.map(String::from_utf8)),
            Ok(Some(String::from_utf8(before_changed))),
            "{:?} on {:?}", change, String::from_utf8_lossy(&before)
        );
    }
}
