//! The conversation of a session, read from the transcript that its harness keeps: a page of its
//! items, and the live stream of what the harness appends.
//!
//! `GET /v1/transcripts/{session}` gives the newest items of the transcript, or those before a
//! cursor. `GET /v1/transcripts/{session}/live` gives what comes after a cursor, and then each
//! line as the harness writes it. With `agent`, the id of an in-session worker of that session,
//! both read the worker's own transcript and not the session's.
//!
//! The server reads the harness's own file when somebody looks and keeps no copy of it. The text
//! enters no event, no store, no log file and no trace. A session of another node, and one whose
//! file is gone, has no conversation to give, which is an answer in words and no error
//! ([`TranscriptUnread`]). `404 not_found` is the answer for a session that the server does not
//! hold, and for an `agent` that is no in-session worker of the session, its own agent among them.
//!
//! `GET /v1/titles` gives the titles of sessions, each read from the end of the same file
//! ([`TitlePage`]).
//!
//! # Who may read
//!
//! The person. A server refuses with `403 origin_refused` a request of which it can tell that a
//! process of a session of a harness sent it, whatever its credential. Where the system does
//! not name the sender, the server answers unless it has a reason to take it for such a process.
//!
//! # The items
//!
//! A line of the file gives no item, one or several: a text, a thought, a call of a tool, its
//! result. They come in the order of the file, oldest first, in one form for every harness
//! ([`ItemContent`]). A line that the server's build does not know, or a part of one beside others
//! that it knows, is an item too, which says so and never shows its text
//! ([`ItemContent::Unknown`]). A line of the harness's own records, such as a change of its mode,
//! gives none and is counted (`passed`), so that a client can say that something was left out.
//!
//! Who said an item is said only as far as the file says it ([`SaidBy`]): a prompt is the person's
//! where its line says so, and `unstated` where the line does not.
//!
//! Every text is given as the harness wrote it, but for the values of the vault, which stand as
//! their handles, and for its end where it is long ([`Shown`]). It may hold markup, escapes of a
//! terminal and marks of direction. A client draws it as text and acts on none of them.
//!
//! # A page
//!
//! The first request names no cursor and gets the newest items. `older` is handed back as `before`
//! for the page of the lines before it, and is `null` where the server gives no line before the page:
//! it starts at the first line of the file, or `held_back` says why the lines before it are not
//! given. `newer` is handed to the live stream as `after`: the stream goes on where the page
//! ends, and nothing falls between them.
//!
//! A page ends about where `limit` items or [`TEXT_OF_PAGE_MOST`] bytes of text are reached. A server
//! may end it at the end of a line, and so give some items more, or within a line that gives many. A
//! client relies on neither: it goes by the items and the cursors, and by no line. A server reads no
//! more of the file for one page than it sets itself, so a page of long records of the harness's own
//! may give no item and still name an `older`: the client goes on with that.
//!
//! # The stream
//!
//! It is read as the stream of events is ([`super::live`]): with `fetch`, the same credential, the
//! header [`LAST_EVENT_ID`] on a reconnect, and the same times. The frames on one connection:
//!
//! ```text
//! retry: 2000
//!
//! id: <cursor>
//! event: transcript_appended
//! data: {"cursor":"<cursor>","items":[...],"passed":0}
//!
//! id: <cursor>
//! event: transcript_caught_up
//! data: {"cursor":"<cursor>"}
//!
//! : alive
//! ```
//!
//! Each name of a frame is of this stream alone, so that a client which makes its types from the
//! document tells the frames of the two streams apart by their names.
//!
//! First one `retry`, then what the file holds after the cursor, or a `transcript_reset` in its
//! place where the cursor no longer fits the file, then one `transcript_caught_up`, and then a
//! `transcript_appended` for what the harness wrote. Without a cursor the stream starts at the end
//! of the file. A line is given once it is whole. A frame ends as a page does, and a client relies
//! on no line of it.
//!
//! Where there is no conversation to read, `transcript_unread` comes in place of all of it, and at
//! any later time where the file goes or cannot be read. The stream stays open, and the client keeps
//! what it holds: nothing of that is said to be wrong. Once the file can be read, the stream goes on
//! as it starts: with what the file holds after the place to which the stream had come, or with a
//! `transcript_reset` where that no longer fits, and then with one `transcript_caught_up`. A stream
//! that had no place yet, as that of a session which has just started, gives a `transcript_reset`
//! with the reason `found`.
//!
//! # What a client holds
//!
//! - A `transcript_reset` says that what the client holds no longer stands: it drops all of it and
//!   loads the newest page. The stream goes on after the cursor of that frame, so an item may come on
//!   it that the page gave already. After a reset an id may name another item than before it, so a
//!   page that was asked for before the reset and comes after it is dropped as well.
//! - A client that holds no page at a `transcript_caught_up` loads the newest one, as at a reset. It
//!   is so where a page said that there was nothing to read, and the file was found before the stream
//!   began. Items that the stream gave before that are no page: they stay, after those of the page.
//! - A client keeps items by their id, as it does those of the stream of events: an item takes the
//!   place of the one of the same id that it holds, where that one stands. The items of a page stand
//!   before those that the stream gave, whichever of the two came first.
//! - A server may give items again in a later state, such as words that grew, a line that it can read
//!   by now, or a text in which it knows a value of the vault by now. It gives them in a frame
//!   `transcript_appended` of their own, whose cursor is the one at which the stream stands already.
//!   An item of such a frame that the client does not hold is none that follows on what it holds. It
//!   stands after the one before it in the frame, where the client holds that one, as where a line
//!   gives more than it did. Else it is passed over: the page of its line gives it.
//! - What the stream gave stays over a page that was asked for before it and comes after it, whose
//!   items may be in an older state. So it does for an item that the client passed over because that
//!   page had not come: a client puts what the stream gave meanwhile once more after such a page.
//!
//! [`TranscriptPage::read`] and [`TranscriptFrame::read`] read what a server answers. What they say
//! of a text that does not read names its place and no word of it, so a client may print it.
//!
//! A server serves at most [`VIEWERS_MOST`] of these streams at once, beside those of events, and
//! one more is `503 busy`.
//!
//! A page is read from a file, which a slow disk or one that went can hold up. So a server bounds how
//! many pages it reads at once and how long one waits for its turn. A page past a bound is
//! `503 busy` as well: the client keeps what it shows and asks again after a short while, as it does
//! for a stream.
//!
//! # The cursor
//!
//! A cursor names a place in one transcript ([`TranscriptCursor`]). It is made
//! of the file and of nothing that the server keeps, so it holds across a restart of the server.
//! Where the file was cut, written again or replaced by another, a cursor of before fits it no
//! longer: `410 cursor_unknown` on a page and a `transcript_reset` on the stream, never a silent
//! gap.

use core::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use hive_core::cost::Count;
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::time::Timestamp;

use super::cursor::{TranscriptCursor, TranscriptItemId};
use super::live::{BadFrame, Fields, FrameKind, RETRY_MS, json, whole};

#[cfg(doc)]
use super::live::LAST_EVENT_ID;

/// The most bytes of UTF-8 of one text, [`Shown::text`].
pub const TEXT_MOST: usize = 64 * 1024;

/// The bytes of text at which a page, or a frame `transcript_appended`, ends: at the item that reaches
/// it, or at the end of the line of that item.
pub const TEXT_OF_PAGE_MOST: usize = 1024 * 1024;

/// The streams of conversations that a server serves at once, beside the streams of events.
pub const VIEWERS_MOST: usize = 16;

/// One text of a conversation, as words to read: at most [`TEXT_MOST`] bytes of it.
///
/// Its `Debug` says how long it is and never what it says, so that no log and no failure of a test
/// shows the words of a conversation by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Shown {
    /// The text as the harness wrote it, with each value of the vault replaced by its handle. A
    /// client draws it as text and acts on no markup, no escape and no mark of direction in it.
    pub text: String,
    /// How long the whole text is, in bytes of UTF-8, with the handles in place of the values.
    pub bytes: Count,
    /// Whether the text goes on past what is given here.
    pub cut: bool,
    /// How many values of the vault were replaced by their handles in the whole text.
    pub masked: u32,
}

impl Shown {
    /// What is given of `text`, in which `masked` values were replaced before: all of it, or what
    /// stands before the last whole character within [`TEXT_MOST`] bytes.
    pub fn of(text: &str, masked: u32) -> Self {
        Self::within(text, masked, TEXT_MOST)
    }

    /// [`Shown::of`] with the bound `most` in the place of [`TEXT_MOST`], as for a title.
    pub fn within(text: &str, masked: u32, most: usize) -> Self {
        let within = text.floor_char_boundary(most.min(TEXT_MOST));
        Self {
            text: text[..within].to_owned(),
            bytes: count(text.len()),
            cut: within < text.len(),
            masked,
        }
    }
}

/// The most of a title that is given, in bytes of UTF-8. The rest of a longer one is cut.
pub const TITLE_MOST: usize = 1024;

/// Who gave a session its title. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TitledBy {
    /// It is a name that the session was given: by the person, or by who started it.
    Given,
    /// The harness made it of the words of the session.
    Harness,
    /// A source that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The title of a session, as its harness keeps it in the transcript.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SessionTitle {
    /// The session.
    pub session: SessionId,
    /// The title, of [`TITLE_MOST`] bytes at most. It is words of the session: a client draws it as
    /// text, on one line, and marks it as such beside what Hive says.
    pub title: Shown,
    /// Who gave it.
    pub by: TitledBy,
}

/// The titles of sessions: `GET /v1/titles`.
///
/// The server reads each from the end of the transcript when it is asked, and keeps none. Of several
/// the last of the names that the session was given counts, and without one the last title that the
/// harness made. A session has no entry where it has no title, where the end of its file holds none,
/// where its file cannot be read, and where the server does not hold the session: a client names it
/// then as it does without this route, by its run and its agent.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TitlePage {
    /// The time of the answer.
    pub at: Timestamp,
    /// The titles, in the order in which their sessions were asked for.
    pub items: Vec<SessionTitle>,
}

impl fmt::Debug for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Shown")
            .field("bytes", &self.bytes.get())
            .field("cut", &self.cut)
            .field("masked", &self.masked)
            .finish_non_exhaustive()
    }
}

/// A length as a count. No length of a text in memory lies past what a count holds.
fn count(len: usize) -> Count {
    u64::try_from(len)
        .ok()
        .and_then(|len| Count::new(len).ok())
        .unwrap_or(Count::ZERO)
}

/// Who said an item, as far as the transcript says it. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SaidBy {
    /// The person: the line says that a human wrote it.
    Person,
    /// The agent of the transcript.
    Agent,
    /// A tool that the agent called.
    Tool,
    /// The harness itself, such as a reminder that it adds or the note of a compaction.
    Harness,
    /// The agent that started this worker, in the transcript of an in-session worker.
    Caller,
    /// Nobody that the line names, as of a prompt whose line does not say who gave it.
    Unstated,
    /// One that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The format of an image. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// GIF.
    Gif,
    /// WebP.
    Webp,
    /// Another format, or one that the line does not say.
    #[serde(other)]
    Other,
}

/// What started a compaction. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompactedBy {
    /// The harness, as the context filled.
    Auto,
    /// The person or the agent, who asked for it.
    Manual,
    /// Something else, or something that the line does not say.
    #[serde(other)]
    Other,
}

/// How a call of a tool ended, as far as the line of its result says it. Serialised as its name, as
/// the events write it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    /// The tool gave its result.
    Ok,
    /// It failed, or the line says that it gave no result and not why.
    Failed,
    /// The call never ran: somebody or a rule refused it.
    Refused,
    /// It was cut off, as when its turn was interrupted.
    Interrupted,
    /// Another end, from a later revision.
    #[serde(other)]
    Other,
}

/// Why a line, or a part of one, is not shown. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineUnknown {
    /// It has a form that the server's build does not know, as from a later version of the harness.
    Form,
    /// The line is no JSON.
    NoJson,
    /// The line is longer than the server reads.
    TooLong,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What an item is, by its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ItemContent {
    /// Words: a prompt, or what the agent says.
    Words {
        /// The words.
        text: Shown,
    },
    /// A thought of the agent.
    Thinking {
        /// The thought, or `null` where the harness keeps that there was one and not what it said.
        text: Option<Shown>,
    },
    /// A call of a tool.
    Call {
        /// The harness's id of the call, which its result names, or `null`. It is written as the
        /// events write the id of a tool's use, so a client finds the call of an event by it.
        call: Option<ExternalId>,
        /// The name of the tool.
        tool: Shown,
        /// The input as the text of its JSON.
        input: Shown,
    },
    /// The result of a call.
    Result {
        /// The harness's id of the call that it answers, or `null`.
        call: Option<ExternalId>,
        /// How the call ended.
        outcome: CallOutcome,
        /// What the tool gave back, or what the harness says in its place.
        text: Shown,
    },
    /// An image, which is said and never sent.
    Image {
        /// Its format.
        format: ImageFormat,
        /// How long it is in the file, in bytes of its encoding there.
        bytes: Count,
    },
    /// The harness made the context of the session shorter here. What stands before it is still in
    /// the file, and is given like every line.
    Compaction {
        /// What started it.
        trigger: CompactedBy,
        /// The summary that the session goes on with, where the line holds it.
        text: Option<Shown>,
    },
    /// A line, or a part of one, that the server's build does not show. Its text is never given.
    Unknown {
        /// Why.
        why: LineUnknown,
        /// The type that the line or the part names, or `null` where it names none.
        shape: Option<ExternalId>,
        /// How long the line or the part is in the file, in bytes.
        bytes: Count,
    },
    /// A kind that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// One item of a conversation.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptItem {
    /// Its id, the same in every read of the same file. A client keeps items by it.
    pub id: TranscriptItemId,
    /// When the harness says that it was, or `null` where the line has no time.
    pub at: Option<Timestamp>,
    /// Who said it.
    pub by: SaidBy,
    /// The harness's id of the model request that it came from, or `null`. The items of one request
    /// share it.
    pub request: Option<ExternalId>,
    /// What it is.
    pub content: ItemContent,
}

/// Why there is no conversation to read. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnreadWhy {
    /// No transcript of it lies under a folder that the person listed.
    NoneListed,
    /// The server has not looked through the listed folders yet.
    NotLooked,
    /// The harness removed the file.
    Gone,
    /// Another account could write the file or a folder above it, so the server reads none of it.
    Refused,
    /// The system does not open the file at the moment.
    Locked,
    /// The session is of another node, and its transcript stays there.
    OtherNode,
    /// No adapter of this build reads the transcripts of its harness.
    NoReader,
    /// The vault guards values and the server cannot tell them in a text, so it gives none.
    Unmasked,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// There is no conversation to read, or no more of one: why, in a name and in words. It is the data
/// of a frame `transcript_unread` as well.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptUnread {
    /// Why.
    pub why: UnreadWhy,
    /// The same as a sentence for the person, with what they can do about it.
    pub says: String,
}

/// A page of a conversation: `GET /v1/transcripts/{session}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptPage {
    /// The time of the answer.
    pub at: Timestamp,
    /// The session.
    pub session: SessionId,
    /// The in-session worker whose own transcript this is, or `null` for the session's.
    pub agent: Option<AgentId>,
    /// Why there is no conversation to read, or `null` where there is. Where it is not `null`,
    /// `items` is empty, and both cursors and `held_back` are `null`.
    pub unread: Option<TranscriptUnread>,
    /// The items, in the order of the file, oldest first. They may be none where `older` is not
    /// `null`: the page then holds lines that give no item, and the client goes on with `older`.
    pub items: Vec<TranscriptItem>,
    /// The cursor to hand back as `before` for the lines before this page, or `null` where the server
    /// gives no line before it.
    pub older: Option<TranscriptCursor>,
    /// Why the lines of the file before this page are not given, on the page where `older` is
    /// `null` for that. It is `null` on every other page: with `older` `null` too, the page starts at
    /// the first line of the file.
    pub held_back: Option<TranscriptUnread>,
    /// The cursor of the end of this page, to hand to the live stream as `after`.
    pub newer: Option<TranscriptCursor>,
    /// How many lines of this page are records of the harness's own, which give no item.
    pub passed: u32,
    /// How many bytes of a last line without an end stand after the newest page: the harness is
    /// writing it. 0 where there is none, and on every page before the newest.
    pub unfinished: Count,
}

/// A text that is no page of a conversation, with where it stops being one. No word of it is told: it
/// may be the words of the conversation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BadPage(String);

impl fmt::Display for BadPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "no page of a conversation: {}", self.0)
    }
}

impl std::error::Error for BadPage {}

impl TranscriptPage {
    /// Reads the page that a server answered as `body`.
    ///
    /// # Errors
    ///
    /// It is no page of a conversation. The error of `serde_json` names the value that it found, which
    /// may be the words of the conversation. This one names its kind and its place alone.
    pub fn read(body: &[u8]) -> Result<Self, BadPage> {
        serde_json::from_slice(body).map_err(|why| BadPage(found(&why)))
    }
}

/// The data of a `transcript_appended` frame: what follows on what the stream gave before, or, where
/// the cursor is the one at which the stream stands already, items that it gives again.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptAppended {
    /// The cursor after these items, which is the `id` of the frame.
    pub cursor: TranscriptCursor,
    /// The items, in the order of the file. Empty where every line is a record of the harness's own.
    pub items: Vec<TranscriptItem>,
    /// How many lines beside them are records of the harness's own, which give no item.
    pub passed: u32,
}

/// The data of a `transcript_caught_up` frame: the stream has given every whole line that the file
/// held after the cursor when the client connected, or when the file could be read again, and goes
/// on with each one that comes.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptCaughtUp {
    /// The cursor after the last whole line, which is the `id` of the frame.
    pub cursor: TranscriptCursor,
}

/// Why what a client holds of a conversation no longer stands. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptResetReason {
    /// The file ends before the place that the client had read to.
    Cut,
    /// The file is another one, or its lines before that place are no longer the same.
    Replaced,
    /// There was no conversation to read since the stream began without a place, and now there is.
    Found,
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The data of a `transcript_reset` frame: the client drops what it holds and loads the newest page
/// again.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TranscriptReset {
    /// Why.
    pub reason: TranscriptResetReason,
    /// The cursor after which the stream goes on, which is the `id` of the frame.
    pub cursor: TranscriptCursor,
}

const APPENDED: &str = "transcript_appended";
const RESET: &str = "transcript_reset";
const CAUGHT_UP: &str = "transcript_caught_up";
const UNREAD: &str = "transcript_unread";

/// The data of a frame `event` as its type, or why it does not read as that.
fn data_of<T: serde::de::DeserializeOwned>(event: &str, data: &str) -> Result<T, BadFrame> {
    serde_json::from_str(data).map_err(|why| {
        BadFrame(format!(
            "its data does not read as that of a {event}: {}",
            found(&why)
        ))
    })
}

/// What the reader found that it did not expect, and where.
fn found(why: &serde_json::Error) -> String {
    let (kind, at, line) = (unexpected(why), why.column(), why.line());
    format!("{kind} at byte {at} of line {line}")
}

/// What the reader found that it did not expect, by its kind alone. The words of the reader name the
/// value too, which may be the words of a conversation, so none of them is handed on.
fn unexpected(why: &serde_json::Error) -> &'static str {
    const KINDS: &[&str] = &[
        "invalid type: string",
        "invalid type: map",
        "invalid type: sequence",
        "invalid type: integer",
        "invalid type: floating point",
        "invalid type: boolean",
        "invalid type: null",
        "invalid type",
        "invalid value",
        "missing field",
        "duplicate field",
    ];
    let said = why.to_string();
    match why.classify() {
        serde_json::error::Category::Data => KINDS
            .iter()
            .find(|kind| said.starts_with(**kind))
            .copied()
            .unwrap_or("another form"),
        serde_json::error::Category::Eof => "an early end",
        serde_json::error::Category::Syntax | serde_json::error::Category::Io => "no JSON",
    }
}

fn schema<T: JsonSchema>(generator: &mut SchemaGenerator) -> Schema {
    generator.subschema_for::<T>()
}

/// The frames of the stream of a conversation that carry data.
pub const TRANSCRIPT_FRAMES: &[FrameKind] = &[
    FrameKind {
        event: APPENDED,
        id: Some("the cursor after the last of its items"),
        data: schema::<TranscriptAppended>,
        what: "What the transcript holds after the cursor, as items, each in the place of the one of the same id that the client holds. A frame whose cursor is the one at which the stream stands already gives items again: one that the client does not hold stands after the one before it in the frame where the client holds that one, and is passed over elsewhere.",
    },
    FrameKind {
        event: RESET,
        id: Some("the cursor after which the stream goes on"),
        data: schema::<TranscriptReset>,
        what: "What the client holds no longer stands: it loads the newest page again.",
    },
    FrameKind {
        event: CAUGHT_UP,
        id: Some("the cursor after the last whole line"),
        data: schema::<TranscriptCaughtUp>,
        what: "Every whole line that the file held when the client connected, or when it could be read again, has been given. A client that holds no page loads the newest one.",
    },
    FrameKind {
        event: UNREAD,
        id: None,
        data: schema::<TranscriptUnread>,
        what: "There is no conversation to read, or not at the moment. The client keeps what it holds, the stream stays open, and once there is one it goes on where it stood, or with a transcript_reset.",
    },
];

/// A frame of the stream of a conversation, in the order of the module.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TranscriptFrame {
    /// The delay before a reconnect, [`RETRY_MS`].
    Retry,
    /// What follows on what was given before, with its cursor as the `id` of the frame.
    Appended(TranscriptAppended),
    /// What the client holds no longer stands, with the cursor of the start as the `id`.
    Reset(TranscriptReset),
    /// The backlog has been given, with the cursor of the end as the `id`.
    CaughtUp(TranscriptCaughtUp),
    /// There is no conversation to read. The frame has no `id`: it moves no position.
    Unread(TranscriptUnread),
    /// A comment that shows the connection to live.
    Alive,
}

impl TranscriptFrame {
    /// The frame as it goes on the wire, with the empty line that ends it, as
    /// [`Frame::text`](super::live::Frame::text) writes one.
    pub fn text(&self) -> String {
        let named = |cursor: &TranscriptCursor, event: &str, data: String| {
            format!("id: {}\nevent: {event}\ndata: {data}\n\n", cursor.as_str())
        };
        match self {
            Self::Retry => format!("retry: {RETRY_MS}\n\n"),
            Self::Appended(appended) => named(&appended.cursor, APPENDED, json(appended)),
            Self::Reset(reset) => named(&reset.cursor, RESET, json(reset)),
            Self::CaughtUp(caught_up) => named(&caught_up.cursor, CAUGHT_UP, json(caught_up)),
            Self::Unread(unread) => format!("event: {UNREAD}\ndata: {}\n\n", json(unread)),
            Self::Alive => ": alive\n\n".to_owned(),
        }
    }

    /// Reads one frame, the text up to the empty line that ends it, by the rules of
    /// [`Frame::read`](super::live::Frame::read): a frame of a name that this build does not know is
    /// `Ok(None)`, which a client passes over, and one whose `data` does not read as its kind, or
    /// whose `id` is not the cursor that its data names, is a [`BadFrame`].
    pub fn read(text: &str) -> Result<Option<Self>, BadFrame> {
        let bad = |why: &str| BadFrame(why.to_owned());
        let fields = Fields::of(text);
        let data = fields.data.join("\n");
        let id_is = |cursor: &TranscriptCursor| match &fields.id {
            Some(id) if id == cursor.as_str() => Ok(()),
            _ => Err(bad("its id is not the cursor of its data")),
        };
        match fields.event.as_deref() {
            None if fields.data.is_empty() => match (&fields.retry, fields.comment) {
                (Some(retry), _) if whole(retry) => Ok(Some(Self::Retry)),
                (Some(_), _) => Err(bad("its retry is no whole number")),
                (None, true) => Ok(Some(Self::Alive)),
                (None, false) => Err(bad("it is empty")),
            },
            Some(APPENDED) => {
                let appended: TranscriptAppended = data_of(APPENDED, &data)?;
                id_is(&appended.cursor)?;
                Ok(Some(Self::Appended(appended)))
            }
            Some(RESET) => {
                let reset: TranscriptReset = data_of(RESET, &data)?;
                id_is(&reset.cursor)?;
                Ok(Some(Self::Reset(reset)))
            }
            Some(CAUGHT_UP) => {
                let caught_up: TranscriptCaughtUp = data_of(CAUGHT_UP, &data)?;
                id_is(&caught_up.cursor)?;
                Ok(Some(Self::CaughtUp(caught_up)))
            }
            Some(UNREAD) => match fields.id {
                None => Ok(Some(Self::Unread(data_of(UNREAD, &data)?))),
                Some(_) => Err(bad("an unread has an id, where it moves no position")),
            },
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::routes::{Answer, ROUTES};
    use super::*;

    fn cursor(text: &str) -> TranscriptCursor {
        text.parse().expect("a cursor")
    }

    fn item(content: ItemContent) -> TranscriptItem {
        TranscriptItem {
            id: "120.0".parse().expect("the id of an item"),
            at: Some("2026-12-06T09:00:00.000Z".parse().expect("a time")),
            by: SaidBy::Agent,
            request: ExternalId::from_reported("req_1").ok(),
            content,
        }
    }

    #[test]
    fn a_text_is_cut_at_a_whole_character_and_keeps_its_true_length() {
        let short = Shown::of("a b", 0);
        assert_eq!((short.text.as_str(), short.cut), ("a b", false));
        assert_eq!(short.bytes.get(), 3);
        let exact = Shown::of(&"a".repeat(TEXT_MOST), 0);
        assert_eq!((exact.cut, exact.text.len()), (false, TEXT_MOST));
        // Two bytes for each character, from an odd place: the character on the bound is left out.
        let long = Shown::of(&format!("a{}", "\u{e9}".repeat(TEXT_MOST)), 2);
        assert_eq!(long.text.len(), TEXT_MOST - 1);
        assert_eq!((long.cut, long.text.chars().last()), (true, Some('\u{e9}')));
        assert_eq!(long.bytes.get(), 2 * TEXT_MOST as u64 + 1);
        assert_eq!(long.masked, 2);
    }

    #[test]
    fn no_debug_of_an_item_or_a_frame_says_the_words() {
        let words = Shown::of("invented words", 0);
        let appended = TranscriptFrame::Appended(TranscriptAppended {
            cursor: cursor("120.a"),
            items: vec![
                item(ItemContent::Words {
                    text: words.clone(),
                }),
                item(ItemContent::Call {
                    call: None,
                    tool: words.clone(),
                    input: words.clone(),
                }),
                item(ItemContent::Compaction {
                    trigger: CompactedBy::Auto,
                    text: Some(words),
                }),
            ],
            passed: 0,
        });
        let printed = format!("{appended:?}");
        assert!(!printed.contains("invented"), "{printed}");
        assert!(printed.contains("bytes: 14"), "{printed}");
    }

    #[test]
    fn the_frames_are_written_as_the_module_shows_them_and_read_back() {
        let unread = TranscriptUnread {
            why: UnreadWhy::Gone,
            says: "The harness removed it.".to_owned(),
        };
        let frames = [
            (TranscriptFrame::Retry, "retry: 2000\n\n".to_owned()),
            (
                TranscriptFrame::Appended(TranscriptAppended {
                    cursor: cursor("120.a"),
                    items: Vec::new(),
                    passed: 2,
                }),
                "id: 120.a\nevent: transcript_appended\ndata: {\"cursor\":\"120.a\",\"items\":[],\"passed\":2}\n\n"
                    .to_owned(),
            ),
            (
                TranscriptFrame::Reset(TranscriptReset {
                    reason: TranscriptResetReason::Replaced,
                    cursor: cursor("7.b"),
                }),
                "id: 7.b\nevent: transcript_reset\ndata: {\"reason\":\"replaced\",\"cursor\":\"7.b\"}\n\n"
                    .to_owned(),
            ),
            (
                TranscriptFrame::CaughtUp(TranscriptCaughtUp {
                    cursor: cursor("120.a"),
                }),
                "id: 120.a\nevent: transcript_caught_up\ndata: {\"cursor\":\"120.a\"}\n\n".to_owned(),
            ),
            (
                TranscriptFrame::Unread(unread),
                "event: transcript_unread\ndata: {\"why\":\"gone\",\"says\":\"The harness removed it.\"}\n\n"
                    .to_owned(),
            ),
            (TranscriptFrame::Alive, ": alive\n\n".to_owned()),
        ];
        for (frame, text) in frames {
            assert_eq!(frame.text(), text);
            assert_eq!(TranscriptFrame::read(&text), Ok(Some(frame)));
        }
        // A line break in a text stands inside a string of JSON, so the data stays one line.
        let broken = TranscriptFrame::Appended(TranscriptAppended {
            cursor: cursor("9.c"),
            items: vec![item(ItemContent::Words {
                text: Shown::of("one\ntwo\r\n\u{2028}data: three\n\nid: 1", 0),
            })],
            passed: 0,
        });
        let text = broken.text();
        assert_eq!(super::super::live::lines(&text).len(), 4, "{text:?}");
        assert_eq!(TranscriptFrame::read(&text), Ok(Some(broken)));
    }

    #[test]
    fn no_two_streams_of_the_table_share_the_name_of_a_frame() {
        let mut names = std::collections::BTreeSet::new();
        for route in ROUTES {
            let Answer::Stream(frames) = route.answer else {
                continue;
            };
            for frame in frames {
                assert!(
                    names.insert(frame.event),
                    "the stream {} names the frame {}, which another stream names too: a client that makes its types from the document has one type for each name of a frame",
                    route.id,
                    frame.event
                );
            }
        }
        assert_eq!(names.len(), 7, "the frames of both streams: {names:?}");
    }

    #[test]
    fn a_frame_that_is_not_right_is_refused_and_one_of_a_later_revision_is_passed_over() {
        assert_eq!(
            TranscriptFrame::read("event: later\ndata: {}\n\n"),
            Ok(None)
        );
        for wrong in [
            "id: 1.a\nevent: transcript_caught_up\ndata: {\"cursor\":\"2.a\"}\n\n",
            "event: transcript_caught_up\ndata: {\"cursor\":\"2.a\"}\n\n",
            "id: 1.a\nevent: transcript_unread\ndata: {\"why\":\"gone\",\"says\":\"\"}\n\n",
            "id: 1.a\nevent: transcript_appended\ndata: {}\n\n",
            "retry: soon\n\n",
            "\n",
        ] {
            assert!(TranscriptFrame::read(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_frame_that_does_not_read_names_what_it_holds_by_its_kind_and_never_by_its_words() {
        let frame = |by: &str, content: &str| {
            format!(
                r#"id: 1.a
event: transcript_appended
data: {{"cursor":"1.a","items":[{{"id":"1.0","at":null,"by":{by},"request":null,"content":{content}}}],"passed":0}}

"#
            )
        };
        for (text, kind) in [
            (
                frame(r#""agent""#, r#"{"kind":"words","text":"invented words"}"#),
                "invalid type: string",
            ),
            (
                frame(r#"{"name":"invented words"}"#, r#"{"kind":"words"}"#),
                "",
            ),
            (
                frame(
                    r#""agent""#,
                    r#"{"kind":"words","text":{"text":"invented words"}}"#,
                ),
                "missing field",
            ),
            (
                frame(r#""agent""#, r#"{"kind":"words","text":invented words}"#),
                "no JSON",
            ),
        ] {
            let refused = TranscriptFrame::read(&text).expect_err("the frame does not read");
            for said in [refused.to_string(), format!("{refused:?}")] {
                assert!(!said.contains("invented"), "{said}");
                assert!(said.contains(kind), "{said}");
            }
        }
    }

    /// Puts the place of `value` and of each value in it into `places`, as JSON pointers.
    fn places(value: &serde_json::Value, here: &str, places_of: &mut Vec<String>) {
        places_of.push(here.to_owned());
        match value {
            serde_json::Value::Object(map) => map
                .iter()
                .for_each(|(name, value)| places(value, &format!("{here}/{name}"), places_of)),
            serde_json::Value::Array(list) => list
                .iter()
                .enumerate()
                .for_each(|(at, value)| places(value, &format!("{here}/{at}"), places_of)),
            _ => {}
        }
    }

    #[test]
    fn a_page_that_does_not_read_says_where_and_no_word_of_it() {
        let page = serde_json::json!({
            "at": "2030-01-07T08:00:00.000Z",
            "session": "019af463-8f9b-7007-8203-040506070809",
            "agent": null,
            "unread": null,
            "items": [item(ItemContent::Words { text: Shown::of("invented words", 0) })],
            "older": "1.a",
            "held_back": { "why": "refused", "says": "invented words" },
            "newer": "1.b",
            "passed": 0,
            "unfinished": 0,
        });
        let read = |page: &serde_json::Value| TranscriptPage::read(page.to_string().as_bytes());
        assert_eq!(read(&page).map(|page| page.items.len()), Ok(1));
        let mut all = Vec::new();
        places(&page, "", &mut all);
        let mut refused = 0;
        for place in &all {
            for wrong in [
                serde_json::json!("invented words"),
                serde_json::json!(["invented words"]),
                serde_json::json!({ "invented words": "invented words" }),
                serde_json::json!({ "kind": "words", "text": "invented words" }),
                serde_json::json!(-1.5),
                serde_json::json!(null),
            ] {
                let mut page = page.clone();
                *page.pointer_mut(place).expect("a place of the page") = wrong;
                let Err(why) = read(&page) else { continue };
                refused += 1;
                for said in [why.to_string(), format!("{why:?}")] {
                    assert!(!said.contains("invented"), "{place}: {said}");
                    assert!(said.contains(" at byte "), "{place}: {said}");
                }
            }
        }
        assert!(refused > all.len(), "{refused} of {} places", all.len());
        let half = TranscriptPage::read(br#"{"at":"invented"#).expect_err("half a page");
        assert_eq!(
            half.to_string(),
            "no page of a conversation: an early end at byte 15 of line 1"
        );
    }

    #[test]
    fn what_a_later_revision_adds_is_read_as_other() {
        let read: TranscriptItem = serde_json::from_str(
            r#"{"id":"1.0","at":null,"by":"a_guest","request":null,"content":{"kind":"video","length":3},"more":1}"#,
        )
        .expect("an item of a later revision reads");
        assert_eq!((read.by, read.content), (SaidBy::Other, ItemContent::Other));
        let ended: ItemContent = serde_json::from_str(
            r#"{"kind":"result","call":null,"outcome":"timed_out","text":{"text":"","bytes":0,"cut":false,"masked":0}}"#,
        )
        .expect("a result with a later end reads");
        assert!(
            matches!(
                ended,
                ItemContent::Result {
                    outcome: CallOutcome::Other,
                    ..
                }
            ),
            "{ended:?}"
        );
        let unread: TranscriptUnread =
            serde_json::from_str(r#"{"why":"asleep","says":"x"}"#).expect("a later reason reads");
        assert_eq!(unread.why, UnreadWhy::Other);
    }
}
