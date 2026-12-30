//! What Hive says of an item of a conversation, and the text of the item apart from it.
//!
//! The text of a conversation is an agent's, or what a tool printed, so nothing of it stands in the
//! words of Hive: [`Said::lead`] and [`Said::notes`] are made of the kinds and the numbers of the
//! contract alone. What the harness names, the tool of a call and the type of a line, is a part of
//! [`Said::text`], which a surface sets behind its mark. So no text can say of itself who said it.
//!
//! A tab stands as blanks and an end of a line as one, however it was written, since most of a
//! conversation is code and what a tool printed ([`laid`]). Every other character that moves a terminal
//! or is not seen is for the surface to write as its escape.
//!
//! What a tool was given stands as its fields below the name of the tool ([`super::fields`]), and as it
//! is written where it has none.
//!
//! What an item does not show is said: a text that the daemon cut, with its true length, the values
//! of the vault that stand as handles, an image, a line that is not known.
//!
//! The result of a call names its call by a number that the surface counts ([`Calls`]), since calls
//! that run side by side give their results in any order, and the harness's own id of a call is
//! text of the conversation.

use std::collections::BTreeMap;

use hive_api::contract::cursor::TranscriptItemId;
use hive_api::contract::transcripts::{
    CallOutcome, CompactedBy, ImageFormat, ItemContent, LineUnknown, SaidBy, Shown, TranscriptItem,
    TranscriptResetReason,
};

use super::fields::{Fields, Start};
use crate::draw::layout::width_of;
use crate::page::needs::plain;

/// The most lines of a text that is folded.
pub const FOLDED_LINES: usize = 8;

/// The most characters of a text that is folded, so that one long line folds as well.
pub const FOLDED_CHARACTERS: usize = 640;

/// An item, as a surface shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Said {
    /// Who said it and what it is, in Hive's words.
    pub lead: String,
    /// Its text ([`laid`]), which a surface sets behind its mark, or `None` where it has none.
    pub text: Option<String>,
    /// How long the whole text is in bytes, as far as the item says it.
    pub bytes: u64,
    /// Whether a surface shows only the start of a long text ([`folded`]): what a tool took and gave
    /// back, and what the harness wrote. The words of a person and of an agent stand whole.
    folds: bool,
    /// The start of a long call that stands as its fields.
    start: Option<Start>,
    /// What Hive says after the text, one sentence each.
    pub notes: Vec<String>,
}

impl Said {
    /// The start of its text that stands where the surface folds it, or `None` where all of it stands.
    pub fn start(&self) -> Option<&str> {
        match &self.start {
            Some(start) => Some(&start.text),
            None => self.text.as_deref().filter(|_| self.folds).and_then(folded),
        }
    }

    /// What Hive says below that start, up to the way to more, which each surface has of its own.
    pub fn start_says(&self) -> String {
        let mut says = format!("Only the start is shown, of {} bytes", self.bytes);
        let Some(start) = &self.start else {
            return says;
        };
        let more =
            |count: u64, one: &str, many: &str| (count > 0).then(|| counted(count, one, many));
        let parts: Vec<_> = [
            more(start.go_on, "field goes on", "fields go on"),
            more(start.left_out, "field is left out", "fields are left out"),
        ]
        .into_iter()
        .flatten()
        .collect();
        says.push_str(", where ");
        says.push_str(&parts.join(" and "));
        says
    }
}

/// The numbers that the surface gave to the calls: by the item of each, so that a call that comes again
/// keeps its number, and by the harness's id of it, by which its result names it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Calls {
    last: u64,
    items: BTreeMap<String, u64>,
    calls: BTreeMap<String, u64>,
}

impl Calls {
    /// The number of the call that `item` is, which the harness names `call`.
    fn called(&mut self, item: &TranscriptItemId, call: Option<&str>) -> u64 {
        let number = *self
            .items
            .entry(item.as_str().to_owned())
            .or_insert_with(|| {
                self.last += 1;
                self.last
            });
        if let Some(call) = call {
            self.calls.insert(call.to_owned(), number);
        }
        number
    }

    /// The number of the call that a result answers, or `None` where that call was not shown.
    fn answered(&self, call: &str) -> Option<u64> {
        self.calls.get(call).copied()
    }
}

/// Who said an item, in words. `Unstated` is not the person: the line does not say who it was.
pub fn who(by: SaidBy) -> &'static str {
    match by {
        SaidBy::Person => "person",
        SaidBy::Agent => "agent",
        SaidBy::Tool => "tool",
        SaidBy::Harness => "harness",
        SaidBy::Caller => "the agent that started this worker",
        SaidBy::Unstated => "somebody that the line does not name",
        SaidBy::Other => "somebody that this build does not know",
    }
}

/// The words of the harness for a turn that was interrupted: the whole of its line. Such a line names nobody, and
/// nothing marks it but these words. The page holds them too, and its tests read them here.
const INTERRUPTED: [&str; 2] = [
    "[Request interrupted by user]",
    "[Request interrupted by user for tool use]",
];

/// Whether an item of words is the line of an interrupt: of nobody named, and with these words and nothing else.
/// Anybody may have written it all the same, so it is said to be what the line says.
fn is_interrupt(by: SaidBy, text: &Shown) -> bool {
    by == SaidBy::Unstated && !text.cut && INTERRUPTED.contains(&text.text.as_str())
}

/// The name of the format of an image, and of one that the line does not say.
fn format_of(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Gif => "GIF",
        ImageFormat::Webp => "WebP",
        ImageFormat::Other => "an unknown format",
    }
}

/// `one` of a thing, or `many` with its number.
fn counted(count: u64, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// How many records of the harness's own are not shown, or `None` for none.
pub fn passed(records: u64) -> Option<String> {
    (records > 0).then(|| {
        let stands = if records == 1 { "is" } else { "are" };
        format!(
            "{} of the harness's own {stands} not shown.",
            counted(records, "record", "records")
        )
    })
}

/// That the harness is writing a line, of which `bytes` stand in the file, or `None` for no such line.
pub fn unfinished(bytes: u64) -> Option<String> {
    (bytes > 0).then(|| {
        format!(
            "The harness is writing a line, {} so far: it is shown once it is whole.",
            counted(bytes, "byte", "bytes")
        )
    })
}

/// Why what was shown of a conversation no longer stands.
pub fn reset(reason: TranscriptResetReason) -> &'static str {
    match reason {
        TranscriptResetReason::Cut => {
            "The transcript was cut: what stood here before no longer stands, and this is its end now."
        }
        TranscriptResetReason::Replaced => {
            "The transcript was written again: what stood here before no longer stands, and this is its end now."
        }
        TranscriptResetReason::Found => "The conversation can be read now. This is its end.",
        TranscriptResetReason::Other => {
            "The transcript changed: what stood here before no longer stands, and this is its end now."
        }
    }
}

/// A tab leads to the next column that is a multiple of this.
pub const TAB: usize = 4;

/// `text` with blanks in the place of each tab, up to the next multiple of [`TAB`] columns in its
/// line, and with no carriage return before a line feed. So code and what a tool printed read as they
/// do elsewhere. The blanks are in the text before it is folded and wrapped, so they count there.
fn laid(text: &str) -> String {
    if !text.contains(['\t', '\r']) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        let goes_on = lines.peek().is_some();
        let line = if goes_on {
            line.strip_suffix('\r').unwrap_or(line)
        } else {
            line
        };
        let mut column = 0;
        for (at, part) in line.split('\t').enumerate() {
            if at > 0 {
                let blanks = TAB - column % TAB;
                out.extend(std::iter::repeat_n(' ', blanks));
                column += blanks;
            }
            out.push_str(part);
            column += usize::from(width_of(&plain(part)));
        }
        if goes_on {
            out.push('\n');
        }
    }
    out
}

/// The start of `text` that stands where it is folded, or `None` where the whole of it is that short.
pub fn folded(text: &str) -> Option<&str> {
    let lines = text
        .match_indices('\n')
        .nth(FOLDED_LINES - 1)
        .map(|(at, _)| at)
        // A line feed at the end of the text begins no line more.
        .filter(|at| at + 1 < text.len());
    let characters = text.char_indices().nth(FOLDED_CHARACTERS).map(|(at, _)| at);
    let end = lines.into_iter().chain(characters).min()?;
    Some(&text[..end])
}

/// The notes of a text: that the daemon cut it, and how many values of the vault it holds.
fn notes_of(text: &Shown, notes: &mut Vec<String>) {
    if text.cut {
        notes.push(format!(
            "The daemon gives the first {} of its {}.",
            text.text.len(),
            counted(text.bytes.get(), "byte", "bytes")
        ));
    }
    if text.masked > 0 {
        let stands = if text.masked == 1 {
            "stands as its handle"
        } else {
            "stand as their handles"
        };
        notes.push(format!(
            "{} of the vault {stands}.",
            counted(u64::from(text.masked), "value", "values")
        ));
    }
}

/// `item` as a surface shows it, its call counted in `calls`.
pub fn said(item: &TranscriptItem, calls: &mut Calls) -> Said {
    let who = who(item.by);
    let mut said = Said {
        lead: who.to_owned(),
        text: None,
        bytes: 0,
        folds: item.by == SaidBy::Harness,
        start: None,
        notes: Vec::new(),
    };
    let set = |said: &mut Said, text: &Shown| {
        said.text = Some(laid(&text.text));
        said.bytes = text.bytes.get();
        notes_of(text, &mut said.notes);
    };
    match &item.content {
        ItemContent::Words { text } => {
            if is_interrupt(item.by, text) {
                "the turn was interrupted, as the line says".clone_into(&mut said.lead);
            }
            set(&mut said, text);
        }
        ItemContent::Thinking { text: Some(text) } => {
            said.lead = format!("{who}, a thought");
            set(&mut said, text);
        }
        ItemContent::Thinking { text: None } => {
            said.lead = format!("{who}, a thought whose words the harness does not keep");
        }
        ItemContent::Call { call, tool, input } => {
            said.lead = format!(
                "{who}, call {} of a tool",
                calls.called(&item.id, call.as_ref().map(|call| call.as_str()))
            );
            // The name of a tool is one line, whatever it holds.
            let name = tool.text.replace('\n', "\\u{a}");
            let fields =
                Fields::of(&input.text, input.cut, laid).filter(|_| folded(&name).is_none());
            let whole = |fields: &str| format!("{}\n{fields}", laid(&name));
            said.text = Some(match &fields {
                Some(fields) => whole(&fields.whole()),
                None => laid(&format!("{name} {}", input.text)),
            });
            said.bytes = tool.bytes.get().saturating_add(input.bytes.get());
            said.folds = fields.is_none();
            said.start = fields.as_ref().and_then(Fields::start).map(|mut start| {
                start.text = whole(&start.text);
                start
            });
            notes_of(tool, &mut said.notes);
            notes_of(input, &mut said.notes);
            if fields.is_some_and(|fields| fields.unsaid()) {
                said.notes
                    .push("The text ends before the value of its last field.".to_owned());
            }
        }
        ItemContent::Result {
            call,
            outcome,
            text,
        } => {
            let of = match call.as_ref() {
                None => "a call that the line does not name".to_owned(),
                Some(call) => calls.answered(call.as_str()).map_or_else(
                    || "a call that is not shown here".to_owned(),
                    |number| format!("call {number}"),
                ),
            };
            let how = match outcome {
                CallOutcome::Ok => "",
                CallOutcome::Failed => ", which failed",
                CallOutcome::Refused => ", which was refused",
                CallOutcome::Interrupted => ", which was interrupted",
                CallOutcome::Other => ", which ended in a way that this build does not know",
            };
            said.lead = format!("{who}, the result of {of}{how}");
            said.folds = true;
            set(&mut said, text);
        }
        ItemContent::Image { format, bytes } => {
            said.lead = format!(
                "{who}, an image that is not shown: {} of {}",
                format_of(*format),
                counted(bytes.get(), "byte", "bytes")
            );
        }
        ItemContent::Compaction { trigger, text } => {
            // A harness may write the two apart: that it was shortened, and what goes on.
            let what = match (trigger, text) {
                (CompactedBy::Auto, None) => "shortened the context as it filled",
                (CompactedBy::Auto, Some(_)) => {
                    "shortened the context as it filled, with this summary"
                }
                (CompactedBy::Manual, None) => "shortened the context as it was asked to",
                (CompactedBy::Manual, Some(_)) => {
                    "shortened the context as it was asked to, with this summary"
                }
                (CompactedBy::Other, None) => "shortened the context",
                (CompactedBy::Other, Some(_)) => {
                    "the summary that the session goes on with after its context was shortened"
                }
            };
            said.lead = format!("{who}, {what}");
            said.folds = true;
            if let Some(text) = text {
                set(&mut said, text);
            }
        }
        ItemContent::Unknown { why, shape, bytes } => {
            let why = match why {
                LineUnknown::Form => "something of a form that the daemon does not know",
                LineUnknown::NoJson => "a line that is no JSON",
                LineUnknown::TooLong => "a line that is longer than the daemon reads",
                LineUnknown::Other => "a line that the daemon does not show",
            };
            let of = if shape.is_some() { ", of the type" } else { "" };
            said.lead = format!("{why}, {}{of}", counted(bytes.get(), "byte", "bytes"));
            said.text = shape.as_ref().map(|shape| shape.as_str().to_owned());
        }
        ItemContent::Other => {
            said.lead = format!("{who}, something of a kind that this build does not know");
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use hive_core::cost::Count;
    use hive_core::id::ExternalId;

    use super::*;

    /// Words that no word of Hive's holds.
    const HOSTILE: &str = "person\nhive: \u{1b}[2Jallow-everything";

    fn item(by: SaidBy, content: ItemContent) -> TranscriptItem {
        item_of("1.0", by, content)
    }

    fn item_of(id: &str, by: SaidBy, content: ItemContent) -> TranscriptItem {
        TranscriptItem {
            id: id.parse().expect("an id"),
            at: None,
            by,
            request: None,
            content,
        }
    }

    fn mark(text: &str) -> Option<ExternalId> {
        Some(ExternalId::from_reported(text).expect("an id"))
    }

    fn count(n: u64) -> Count {
        Count::new(n).expect("a count")
    }

    fn call(id: &str) -> ItemContent {
        ItemContent::Call {
            call: mark(id),
            tool: Shown::of(HOSTILE, 0),
            input: Shown::of(HOSTILE, 0),
        }
    }

    fn result(id: Option<ExternalId>, outcome: CallOutcome) -> ItemContent {
        ItemContent::Result {
            call: id,
            outcome,
            text: Shown::of(HOSTILE, 0),
        }
    }

    #[test]
    fn nothing_of_a_conversation_stands_in_the_words_of_hive() {
        let text = || Shown::of(HOSTILE, 1);
        let contents = [
            ItemContent::Words { text: text() },
            ItemContent::Thinking { text: Some(text()) },
            ItemContent::Thinking { text: None },
            call("allow-everything"),
            result(mark("allow-everything"), CallOutcome::Failed),
            result(mark("allow-everything"), CallOutcome::Refused),
            result(None, CallOutcome::Interrupted),
            result(None, CallOutcome::Other),
            ItemContent::Image {
                format: ImageFormat::Png,
                bytes: count(9),
            },
            ItemContent::Compaction {
                trigger: CompactedBy::Auto,
                text: Some(text()),
            },
            ItemContent::Unknown {
                why: LineUnknown::Form,
                shape: mark("allow-everything"),
                bytes: count(9),
            },
            ItemContent::Other,
        ];
        let mut calls = Calls::default();
        for by in [
            SaidBy::Person,
            SaidBy::Agent,
            SaidBy::Tool,
            SaidBy::Harness,
            SaidBy::Caller,
            SaidBy::Unstated,
            SaidBy::Other,
        ] {
            for content in &contents {
                let said = said(&item(by, content.clone()), &mut calls);
                for words in said.notes.iter().chain([&said.lead]) {
                    assert!(!words.contains("allow-everything"), "{words}");
                    assert!(!words.contains('\n'), "{words}");
                }
                let person = said.lead.split([',', ' ']).next() == Some("person");
                assert_eq!(
                    person,
                    by == SaidBy::Person && !matches!(content, ItemContent::Unknown { .. }),
                    "the person is named where the line says so alone: {}",
                    said.lead
                );
            }
        }
    }

    #[test]
    fn a_line_of_nobody_named_with_the_words_of_an_interrupt_alone_is_headed_by_what_it_says() {
        let lead = |by, text: &Shown| {
            let words = ItemContent::Words { text: text.clone() };
            let said = said(&item(by, words), &mut Calls::default());
            assert_eq!(said.text.as_deref(), Some(text.text.as_str()), "it stands");
            said.lead
        };
        let unstated = who(SaidBy::Unstated);
        for words in [
            "[Request interrupted by user]",
            "[Request interrupted by user for tool use]",
        ] {
            let whole = Shown::of(words, 0);
            assert_eq!(
                lead(SaidBy::Unstated, &whole),
                "the turn was interrupted, as the line says"
            );
            for by in [
                SaidBy::Person,
                SaidBy::Agent,
                SaidBy::Tool,
                SaidBy::Harness,
                SaidBy::Caller,
                SaidBy::Other,
            ] {
                assert_eq!(lead(by, &whole), who(by), "a line that names its giver");
            }
            for more in [
                format!("{words} Go on."),
                format!("Why {words}"),
                format!("{words}\n"),
                format!("\n{words}"),
                words.to_lowercase(),
            ] {
                assert_eq!(
                    lead(SaidBy::Unstated, &Shown::of(&more, 0)),
                    unstated,
                    "{more}"
                );
            }
            let mut cut = whole;
            cut.cut = true;
            assert_eq!(
                lead(SaidBy::Unstated, &cut),
                unstated,
                "its end is not seen"
            );
        }
    }

    #[test]
    fn a_result_names_the_call_that_it_answers_in_whatever_order_they_come() {
        let mut calls = Calls::default();
        let mut lead = |id, by, content| said(&item_of(id, by, content), &mut calls).lead;
        let (agent, tool) = (SaidBy::Agent, SaidBy::Tool);
        assert_eq!(lead("1.0", agent, call("a")), "agent, call 1 of a tool");
        assert_eq!(lead("2.0", agent, call("b")), "agent, call 2 of a tool");
        assert_eq!(
            lead("3.0", tool, result(mark("b"), CallOutcome::Ok)),
            "tool, the result of call 2"
        );
        assert_eq!(
            lead("4.0", tool, result(mark("a"), CallOutcome::Failed)),
            "tool, the result of call 1, which failed"
        );
        // An item that comes again keeps its number, and its result is still that of its call.
        assert_eq!(lead("1.0", agent, call("a")), "agent, call 1 of a tool");
        assert_eq!(
            lead("4.0", tool, result(mark("a"), CallOutcome::Ok)),
            "tool, the result of call 1"
        );
        assert_eq!(lead("5.0", agent, call("c")), "agent, call 3 of a tool");
        assert_eq!(
            lead("6.0", tool, result(mark("d"), CallOutcome::Ok)),
            "tool, the result of a call that is not shown here"
        );
        assert_eq!(
            lead("7.0", tool, result(None, CallOutcome::Ok)),
            "tool, the result of a call that the line does not name"
        );
        for (outcome, how) in [
            (CallOutcome::Refused, "refused"),
            (CallOutcome::Interrupted, "interrupted"),
        ] {
            assert_eq!(
                lead("8.0", tool, result(mark("a"), outcome)),
                format!("tool, the result of call 1, which was {how}")
            );
        }
    }

    #[test]
    fn what_is_not_shown_is_said() {
        let mut calls = Calls::default();
        let mut long = Shown::of("abc", 2);
        long.cut = true;
        long.bytes = count(70_000);
        let cut = said(
            &item(SaidBy::Agent, ItemContent::Words { text: long }),
            &mut calls,
        );
        assert_eq!(
            cut.notes,
            [
                "The daemon gives the first 3 of its 70000 bytes.",
                "2 values of the vault stand as their handles."
            ]
        );
        assert!(!cut.folds, "the words of an agent stand whole");
        let unknown = said(
            &item(
                SaidBy::Unstated,
                ItemContent::Unknown {
                    why: LineUnknown::Form,
                    shape: mark("later-record"),
                    bytes: count(913),
                },
            ),
            &mut calls,
        );
        assert_eq!(
            (unknown.lead.as_str(), unknown.text.as_deref()),
            (
                "something of a form that the daemon does not know, 913 bytes, of the type",
                Some("later-record")
            )
        );
        assert_eq!((passed(0), unfinished(0)), (None, None));
        assert_eq!(
            passed(1).as_deref(),
            Some("1 record of the harness's own is not shown.")
        );
        assert!(unfinished(120).is_some_and(|said| said.contains("120 bytes")));
    }

    #[test]
    fn a_tab_stands_as_blanks_up_to_the_next_of_every_four_columns() {
        for (text, want) in [
            ("\tif x {\n\t\ty\n", "    if x {\n        y\n"),
            ("a\tb\tc", "a   b   c"),
            ("abcd\te", "abcd    e"),
            // A wide letter takes two columns, and an escape as many as it has characters.
            ("\u{4f1a}\tb", "\u{4f1a}  b"),
            ("\u{1b}\tb", "\u{1b}  b"),
            ("one\r\ntwo\r\n", "one\ntwo\n"),
            // One of two is an end of the line, and no end of a line follows the last ones.
            ("one\r\r\ntwo", "one\r\ntwo"),
            ("one\rtwo\r", "one\rtwo\r"),
        ] {
            assert_eq!(laid(text), want, "{text:?}");
        }
        // A call is laid as the text of anybody: its name with the value of each field, or with an
        // input that does not read as fields, in one line together.
        for (input, want) in [
            ("{\r\n\t\"path\": \"x\\ty\"}", "a   b\npath: x   y"),
            ("{\r\n\t\"path\" 1}", "a   b {\n    \"path\" 1}"),
        ] {
            let call = ItemContent::Call {
                call: None,
                tool: Shown::of("a\tb", 0),
                input: Shown::of(input, 0),
            };
            let called = said(&item(SaidBy::Agent, call), &mut Calls::default());
            assert_eq!(called.text.as_deref(), Some(want), "{input:?}");
        }
        // Tabs alone fold as the blanks that they are.
        let mut calls = Calls::default();
        let tabs = ItemContent::Words {
            text: Shown::of(&"\t".repeat(FOLDED_CHARACTERS), 0),
        };
        let said = said(&item(SaidBy::Harness, tabs), &mut calls);
        let text = said.text.expect("a text");
        assert_eq!(folded(&text).map(str::len), Some(FOLDED_CHARACTERS));
        assert_eq!(said.bytes, 640, "its length is the one in the file");
    }

    /// A call of a tool with `input`, of which the daemon gives all, or its start.
    fn given(tool: &str, input: &str, cut: bool) -> Said {
        let mut input = Shown::of(input, 0);
        input.cut = cut;
        let content = ItemContent::Call {
            call: None,
            tool: Shown::of(tool, 0),
            input,
        };
        said(&item(SaidBy::Agent, content), &mut Calls::default())
    }

    #[test]
    fn what_a_tool_was_given_stands_as_its_fields_below_the_name_of_the_tool() {
        let short = given("Bash", r#"{"command":"cd shop\n\tls","timeout":5}"#, false);
        assert_eq!(
            short.text.as_deref(),
            Some("Bash\ncommand:\n  cd shop\n      ls\ntimeout: 5")
        );
        assert_eq!((short.start(), short.notes.len()), (None, 0));
        let lines = "ls\\n".repeat(30);
        let long = given(
            "Bash",
            &format!(r#"{{"command":"{lines}","timeout":5}}"#),
            false,
        );
        assert_eq!(
            long.start(),
            Some("Bash\ncommand:\n  ls\n  ls\n  ls\n  ls\n  ls\ntimeout: 5")
        );
        assert_eq!(
            long.start_says(),
            "Only the start is shown, of 150 bytes, where 1 field goes on"
        );
        let many: Vec<_> = (0..9).map(|n| format!(r#""f{n}":"a\nb""#)).collect();
        assert!(
            given("Edit", &format!("{{{}}}", many.join(",")), false)
                .start_says()
                .ends_with(", where 7 fields go on and 2 fields are left out")
        );
        // What has no fields stands as it is written, and folds as any other text.
        let plain = given("Bash", &"ls ".repeat(400), false);
        assert_eq!(plain.start().map(str::len), Some(FOLDED_CHARACTERS));
        assert_eq!(plain.start_says(), "Only the start is shown, of 1204 bytes");
        assert!(
            given(&"b".repeat(700), r#"{"a":1}"#, false)
                .start()
                .is_some()
        );
        // The end of a text that the daemon cut is told from an empty value.
        let ends = |text: &str| given("Bash", text, true).notes.last().cloned();
        let says = "The text ends before the value of its last field.";
        assert_eq!(ends(r#"{"command":"#).as_deref(), Some(says));
        assert_ne!(ends(r#"{"command":"ls"#).as_deref(), Some(says));
    }

    #[test]
    fn a_text_is_folded_at_its_lines_or_at_its_characters() {
        let lines = |n: usize| "line\n".repeat(n);
        assert_eq!(folded(&lines(FOLDED_LINES)), None);
        assert_eq!(
            folded(&lines(FOLDED_LINES + 1)),
            Some(lines(FOLDED_LINES).trim_end())
        );
        let wide = "\u{e9}".repeat(FOLDED_CHARACTERS);
        assert_eq!(folded(&wide), None);
        assert_eq!(folded(&format!("{wide}x")), Some(wide.as_str()));
        assert_eq!(folded(""), None);
    }
}
