//! A line of a transcript as the items of the contract.
//!
//! The adapter of the harness says what a line is ([`hive_adapter::Line`]), in raw text. This is the
//! one place where a raw text becomes one that leaves the daemon ([`Shown`]), and each goes through
//! the masks ([`Masks`]) on the way. A line that the adapter does not know is an item that says so,
//! with its type and its length, and never its text.
//!
//! [`Shown`]: hive_api::contract::transcripts::Shown

use hive_adapter::{By, Line, Said, What};
use hive_api::contract::cursor::TranscriptItemId;
use hive_api::contract::transcripts::{
    CallOutcome, CompactedBy, ImageFormat, ItemContent, LineUnknown, SaidBy, TranscriptItem,
};
use hive_core::cost::Count;
use hive_core::event::tool::ToolOutcome;

use super::lines::Whole;
use super::mask::Masks;

/// What reads a line of the transcripts of one harness, or gives `None` where its adapter reads no
/// conversations.
pub type ReadLine<'a> = &'a dyn Fn(&[u8]) -> Option<Line>;

/// What one line gives.
pub enum Gives {
    /// Its items, one at least.
    Items(Vec<TranscriptItem>),
    /// A record of the harness's own, which gives none.
    Passed,
    /// The adapter reads no conversations.
    NoReader,
}

/// What the line `whole` gives, read by `read` and masked by `masks`.
pub fn gives(whole: &Whole, read: ReadLine<'_>, masks: &Masks) -> Gives {
    let unknown = |why, shape: Option<&str>| {
        Gives::Items(vec![TranscriptItem {
            id: id(whole.start, 0),
            at: None,
            by: SaidBy::Harness,
            request: None,
            content: ItemContent::Unknown {
                why,
                shape: shape.and_then(|shape| masks.mark(shape)),
                bytes: counted(whole.end - whole.start),
            },
        }])
    };
    let Some(bytes) = &whole.bytes else {
        return unknown(LineUnknown::TooLong, None);
    };
    match read(bytes) {
        None => Gives::NoReader,
        Some(Line::Passed) => Gives::Passed,
        Some(Line::NoJson) => unknown(LineUnknown::NoJson, None),
        Some(Line::Unknown { shape }) => unknown(LineUnknown::Form, shape.as_deref()),
        // An adapter that knows a line and says nothing of it broke its contract, and the line is
        // said all the same.
        Some(Line::Items(said)) if said.is_empty() => unknown(LineUnknown::Form, None),
        Some(Line::Items(said)) => Gives::Items(
            said.into_iter()
                .enumerate()
                .map(|(at, said)| item(id(whole.start, at), said, masks))
                .collect(),
        ),
    }
}

/// The bytes of text of an item, against the bound of a page.
pub fn weight(item: &TranscriptItem) -> usize {
    match &item.content {
        ItemContent::Words { text } | ItemContent::Result { text, .. } => text.text.len(),
        ItemContent::Thinking { text } | ItemContent::Compaction { text, .. } => {
            text.as_ref().map_or(0, |text| text.text.len())
        }
        ItemContent::Call { tool, input, .. } => tool.text.len() + input.text.len(),
        ItemContent::Image { .. } | ItemContent::Unknown { .. } | ItemContent::Other => 0,
    }
}

/// The id of the item `at` of the line that starts at `start`: the same in every read of the file.
fn id(start: u64, at: usize) -> TranscriptItemId {
    TranscriptItemId::try_from(format!("{start}-{at}"))
        .unwrap_or_else(|_| unreachable!("two numbers and a dash are such a text"))
}

/// One thing that was said as an item.
fn item(id: TranscriptItemId, said: Said, masks: &Masks) -> TranscriptItem {
    let mark = |text: &Option<String>| text.as_deref().and_then(|text| masks.mark(text));
    TranscriptItem {
        id,
        at: said.at,
        by: match said.by {
            By::Person => SaidBy::Person,
            By::Agent => SaidBy::Agent,
            By::Tool => SaidBy::Tool,
            By::Harness => SaidBy::Harness,
            By::Caller => SaidBy::Caller,
            By::Unstated => SaidBy::Unstated,
        },
        request: mark(&said.request),
        content: match &said.what {
            What::Words(text) => ItemContent::Words {
                text: masks.shown(text.as_str()),
            },
            What::Thinking(text) => ItemContent::Thinking {
                text: text.as_ref().map(|text| masks.shown(text.as_str())),
            },
            What::Call { call, tool, input } => ItemContent::Call {
                call: mark(call),
                tool: masks.shown(tool.as_str()),
                input: masks.input(input.json()),
            },
            What::Result {
                call,
                outcome,
                text,
            } => ItemContent::Result {
                call: mark(call),
                outcome: match outcome {
                    ToolOutcome::Ok => CallOutcome::Ok,
                    ToolOutcome::Failed => CallOutcome::Failed,
                    ToolOutcome::Refused => CallOutcome::Refused,
                    ToolOutcome::Interrupted => CallOutcome::Interrupted,
                },
                text: masks.shown(text.as_str()),
            },
            What::Image { media, bytes } => ItemContent::Image {
                format: match media.as_deref() {
                    Some("image/png") => ImageFormat::Png,
                    Some("image/jpeg") => ImageFormat::Jpeg,
                    Some("image/gif") => ImageFormat::Gif,
                    Some("image/webp") => ImageFormat::Webp,
                    _ => ImageFormat::Other,
                },
                bytes: counted(*bytes),
            },
            What::Compaction { trigger, text } => ItemContent::Compaction {
                trigger: match trigger.as_deref() {
                    Some("auto") => CompactedBy::Auto,
                    Some("manual") => CompactedBy::Manual,
                    _ => CompactedBy::Other,
                },
                text: text.as_ref().map(|text| masks.shown(text.as_str())),
            },
            What::Unknown { shape, bytes } => ItemContent::Unknown {
                why: LineUnknown::Form,
                shape: mark(shape),
                bytes: counted(*bytes),
            },
            _ => ItemContent::Other,
        },
    }
}

/// A length as a count of the contract. No length of a file lies past what a count holds.
pub fn counted(length: u64) -> Count {
    Count::new(length).unwrap_or(Count::ZERO)
}
