//! The conversations of the mock: what it answers on the two routes of `transcripts` and on the one
//! of `titles` where it was started with them ([`Options::transcripts`](super::Options::transcripts)).
//!
//! No golden log holds a conversation, since the text of one enters no event. So the mock makes
//! its own, of invented words: every session of its log, and every in-session worker of one, has
//! a transcript of its own ([`Whose::line`]). Seventeen lines hold every kind of item once and more:
//! words of the person, of the agent, of the harness and of nobody that the line names, a thought
//! with its words and one without, a call and its result, one that failed, a value of the vault that
//! stands as its handle, an image, a compaction, which is two lines as Claude Code writes it, a line
//! and a part of a line that the build does not know, one that is no JSON and one that is too long,
//! both with no time, a text that is cut, and words that hold HTML, escapes of a terminal and marks
//! of direction, which a client draws as text. The eighteenth line starts again.
//!
//! It holds what a client must stand, and what it gets wrong without a word where a mock is kinder
//! than a daemon:
//!
//! - The words name the file that they are of. Those of another session, of another file under the
//!   same name, and of the lines that were written after a cut are other words **under the same
//!   ids**, so a client that keeps an item over a `transcript_reset` shows the wrong one.
//! - A page reads [`LINES_OF_PAGE`] lines at most, so it is shorter than its `limit`, and lines
//!   [`RECORDS`] of each hundred are records of the harness's own, so a page may give no item at
//!   all and name an `older`. Only `older` says where the conversation starts.
//! - Lines [`LONG`] of each thousand are texts at the bound of one, so a page and a frame end by
//!   their text there.
//! - Where the transcripts are taken away and come back, an open stream goes on where it stood.
//! - Line 31 of each hundred is said by a voice and in a kind that no revision has yet
//!   ([`later`]).
//!
//! All transcripts of a mock have the same number of lines, and a client drives them together:
//! [`MockApi::append`] writes lines to them, [`MockApi::begin`] writes the start of one,
//! [`MockApi::again`] gives a line again that reads otherwise by now, [`MockApi::replace`] puts other
//! files in their place, [`MockApi::cut`] cuts them, [`MockApi::hold_back`] holds the lines before a
//! place back, and [`MockApi::unread`] takes them away with a reason. [`MockApi::busy`] refuses the
//! next pages, as a server does whose disk is slow. The program `hive-mock-api` takes the same as lines of its standard input.

use std::collections::BTreeSet;
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use hive_api::contract::cursor::{TranscriptCursor, TranscriptItemId};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::live::CONTENT_TYPE;
use hive_api::contract::query::{TitlesQuery, TranscriptLiveQuery, TranscriptQuery};
use hive_api::contract::transcripts::{
    CallOutcome, CompactedBy, ImageFormat, ItemContent, LineUnknown, SaidBy, SessionTitle, Shown,
    TEXT_MOST, TEXT_OF_PAGE_MOST, TITLE_MOST, TitlePage, TitledBy, TranscriptAppended,
    TranscriptCaughtUp, TranscriptFrame, TranscriptItem, TranscriptPage, TranscriptReset,
    TranscriptResetReason, TranscriptUnread, UnreadWhy, VIEWERS_MOST,
};
use hive_core::cost::Count;
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::spine::Hosting;
use hive_core::time::{Duration, Timestamp};

use super::super::golden::Views;
use super::super::http::{self, Then};
use super::{MockApi, Reply, Shared, StreamGuard, fnv, headers, lock_flag, not_found};

/// The transcripts of a mock, as they stand now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Talk {
    /// How many whole lines each file holds.
    lines: u32,
    /// Which file it is, from 0: each replacement is another.
    file: u32,
    /// After which lines the file was cut, in the order of the cuts.
    cuts: Vec<u32>,
    /// How many bytes of a line stand after the last whole one.
    begun: u32,
    /// How many of the first lines are held back.
    held_back: u32,
    /// The lines that were given again and read otherwise since, in the order in which they were, and
    /// [`CUT_AWAY`] in the place of one that was cut away: a stream counts how many it gave.
    again: Vec<u32>,
    /// Why none can be read, or `None` where they can.
    unread: Option<UnreadWhy>,
    /// How many of the next pages are refused.
    busy: u32,
}

impl Talk {
    pub(super) fn of(lines: u32) -> Self {
        Self {
            lines: lines.min(LINES_MOST),
            file: 0,
            cuts: Vec::new(),
            begun: 0,
            held_back: 0,
            again: Vec::new(),
            unread: None,
            busy: 0,
        }
    }

    /// After how many cuts the line `n` was written: a line that was cut away and one that came in
    /// its place are two.
    fn written(&self, n: u32) -> usize {
        self.cuts.iter().filter(|cut| **cut < n).count()
    }
}

/// The titles that a session has here, by its number in the log: a name that it was given, a title
/// that the harness made, with what a client must draw as text, one with a value of the vault, one
/// that is cut, and for the fifth none. The log of the seed holds five sessions.
const TITLES: [Option<(&str, TitledBy)>; 5] = [
    Some(("The barn", TitledBy::Given)),
    Some((
        "<b>Mend</b> the gate\n\u{1b}[31m\u{202e}now",
        TitledBy::Harness,
    )),
    Some(("Turn vault:mill/gate-key", TitledBy::Harness)),
    Some(("LONG", TitledBy::Harness)),
    None,
];

/// The titles that `query` asks for, of the sessions that the log holds.
pub(super) fn titles(views: &Views, query: &TitlesQuery, talk: &Talk, at: Timestamp) -> TitlePage {
    let titled = |session: &SessionId| {
        let number = views
            .sessions
            .iter()
            .position(|view| view.session.id == *session)?;
        let (text, by) = TITLES[number % TITLES.len()]?;
        let title = match text {
            "LONG" => Shown::within(&"plank ".repeat(TITLE_MOST), 0, TITLE_MOST),
            text => Shown::within(text, u32::from(text.contains("vault:")), TITLE_MOST),
        };
        Some(SessionTitle {
            session: *session,
            title,
            by,
        })
    };
    let read = talk.unread.is_none();
    let asked = query.sessions.iter().filter(|_| read);
    TitlePage {
        at,
        items: asked.filter_map(titled).collect(),
    }
}

/// The number of a line that is no longer there. No line has it.
const CUT_AWAY: u32 = 0;

/// The most lines that a page reads.
const LINES_OF_PAGE: u32 = 32;

/// The lines of each hundred that are records of the harness's own.
const RECORDS: core::ops::RangeInclusive<u32> = 41..=80;

/// The lines of each thousand that are texts of [`TEXT_MOST`] bytes.
const LONG: core::ops::RangeInclusive<u32> = 181..=200;

/// Whose transcript: the session's, or that of its in-session worker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Whose {
    session: SessionId,
    agent: Option<AgentId>,
}

/// A stream of a conversation before it is served: whose, and after which cursor.
pub(super) struct Viewer {
    pub(super) whose: Whose,
    pub(super) after: Option<TranscriptCursor>,
}

impl Whose {
    /// The transcript that a request names, or the `404` of a session, or of a worker, that is not
    /// there. An agent counts where it is hosted in the session: its line of parents goes over
    /// in-session workers to the agent of the session.
    pub(super) fn named(
        views: &Views,
        session: SessionId,
        agent: Option<AgentId>,
    ) -> Result<Self, Problem> {
        let host = views
            .sessions
            .iter()
            .find(|view| view.session.id == session)
            .ok_or_else(|| not_found("session"))?
            .session
            .agent;
        let Some(worker) = agent else {
            return Ok(Self {
                session,
                agent: None,
            });
        };
        let mut seen = BTreeSet::new();
        let mut at = worker;
        while seen.insert(at) {
            let found = views.agents.iter().find(|view| view.agent.id == at);
            let Some(parent) = found
                .filter(|view| view.agent.hosting == Hosting::InSession)
                .and_then(|view| view.agent.parent)
            else {
                break;
            };
            if parent == host {
                return Ok(Self {
                    session,
                    agent: Some(worker),
                });
            }
            at = parent;
        }
        Err(not_found("in-session worker of this session"))
    }

    /// The mark of the line `n` of this transcript: of its session, its worker, its file and the
    /// cuts before it.
    fn mark(&self, talk: &Talk, n: u32) -> u64 {
        let named = format!(
            "{} {:?} {} {}",
            self.session,
            self.agent,
            talk.file,
            talk.written(n)
        );
        fnv(named.as_bytes())
    }

    /// The cursor after the line `line`.
    fn cursor(&self, talk: &Talk, line: u32) -> TranscriptCursor {
        format!("{line}.{:016x}", self.mark(talk, line))
            .parse()
            .expect("a number and a hash make a cursor")
    }

    /// The line that a cursor stands after, where it fits the file as it stands, or why it does not:
    /// the file ends before its place, or is another one there.
    fn line_of(
        &self,
        cursor: &TranscriptCursor,
        talk: &Talk,
    ) -> Result<u32, TranscriptResetReason> {
        let line = cursor.as_str().split_once('.');
        match line.and_then(|(line, _)| line.parse().ok()) {
            Some(line) if line > talk.lines => Err(TranscriptResetReason::Cut),
            Some(line) if self.cursor(talk, line) == *cursor => Ok(line),
            _ => Err(TranscriptResetReason::Replaced),
        }
    }

    /// The page that `query` asks for.
    pub(super) fn page(
        &self,
        query: &TranscriptQuery,
        talk: &Talk,
        at: Timestamp,
    ) -> Result<TranscriptPage, Problem> {
        let mut page = TranscriptPage {
            at,
            session: self.session,
            agent: self.agent,
            unread: talk.unread.map(unread),
            items: Vec::new(),
            older: None,
            held_back: None,
            newer: None,
            passed: 0,
            unfinished: Count::ZERO,
        };
        if page.unread.is_some() {
            return Ok(page);
        }
        let first = talk.held_back;
        let end = match &query.before {
            None => {
                page.unfinished = Count::new(u64::from(talk.begun)).unwrap_or(Count::ZERO);
                talk.lines
            }
            Some(before) => self
                .line_of(before, talk)
                .ok()
                .filter(|line| *line >= first)
                .ok_or_else(|| {
                    Problem::new(
                        ErrorCode::CursorUnknown,
                        "The transcript no longer holds the place of this cursor: load its newest page again.",
                    )
                })?,
        };
        let limit = usize::try_from(query.limit).unwrap_or(usize::MAX);
        let mut start = end;
        let mut text = 0;
        let mut lines = Vec::new();
        let mut items = 0;
        while start > first
            && end - start < LINES_OF_PAGE
            && items < limit
            && text < TEXT_OF_PAGE_MOST
        {
            let line = self.line(talk, start);
            items += line.len();
            text += line.iter().map(text_of).sum::<usize>();
            page.passed += u32::from(line.is_empty());
            lines.push(line);
            start -= 1;
        }
        page.items = lines.into_iter().rev().flatten().collect();
        page.older = (start > first).then(|| self.cursor(talk, start));
        page.held_back = (start == first && first > 0).then(|| TranscriptUnread {
            why: UnreadWhy::Refused,
            says:
                "Another account could write the lines before this one, so Hive shows none of them."
                    .to_owned(),
        });
        page.newer = Some(self.cursor(talk, end));
        Ok(page)
    }
}

/// Where a stream of a conversation stands.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Place {
    /// The cursor to which it came, or `None` where there was nothing to read since it began without
    /// one.
    cursor: Option<TranscriptCursor>,
    /// How many of the lines that were given again it gave.
    again: usize,
    /// Why there is nothing to read, where it said so last.
    unread: Option<UnreadWhy>,
}

impl Whose {
    /// The first frames of a stream, and where it then stands: one `retry`, then what follows the
    /// cursor or a `reset`, then `caught_up`, or `unread` in place of all of it.
    fn opens(
        &self,
        after: Option<&TranscriptCursor>,
        talk: &Talk,
    ) -> (Vec<TranscriptFrame>, Place) {
        let mut frames = vec![TranscriptFrame::Retry];
        let mut place = Place {
            cursor: after.cloned(),
            again: talk.again.len(),
            unread: talk.unread,
        };
        if let Some(why) = talk.unread {
            frames.push(TranscriptFrame::Unread(unread(why)));
            return (frames, place);
        }
        let cursor = self.cursor(talk, talk.lines);
        if after.is_some() {
            frames.extend(self.since(&place, talk));
        }
        frames.push(TranscriptFrame::CaughtUp(TranscriptCaughtUp {
            cursor: cursor.clone(),
        }));
        place.cursor = Some(cursor);
        (frames, place)
    }

    /// What a stream at `place` gives now, and where it then stands. Nothing changed for it where
    /// there is no frame.
    fn goes_on(&self, place: &Place, talk: &Talk) -> (Vec<TranscriptFrame>, Place) {
        if let Some(why) = talk.unread {
            let said = place.unread == Some(why);
            let frames = (!said).then(|| TranscriptFrame::Unread(unread(why)));
            let place = Place {
                unread: Some(why),
                ..place.clone()
            };
            return (frames.into_iter().collect(), place);
        }
        let cursor = self.cursor(talk, talk.lines);
        let mut frames = self.since(place, talk);
        if place.unread.is_some() {
            frames.push(TranscriptFrame::CaughtUp(TranscriptCaughtUp {
                cursor: cursor.clone(),
            }));
        }
        let end = Place {
            cursor: Some(cursor),
            again: talk.again.len(),
            unread: None,
        };
        (frames, end)
    }

    /// What came since `place`: the lines that were given again and those after it, or the reset
    /// where it fits no longer or there was none.
    fn since(&self, place: &Place, talk: &Talk) -> Vec<TranscriptFrame> {
        let stood = place
            .cursor
            .as_ref()
            .ok_or(TranscriptResetReason::Found)
            .and_then(|cursor| Ok((cursor, self.line_of(cursor, talk)?)));
        let (cursor, line) = match stood {
            Ok(stood) => stood,
            Err(reason) => {
                return vec![TranscriptFrame::Reset(TranscriptReset {
                    reason,
                    cursor: self.cursor(talk, talk.lines),
                })];
            }
        };
        let mut frames: Vec<TranscriptFrame> = talk
            .again
            .iter()
            .skip(place.again)
            .filter(|n| **n != CUT_AWAY)
            .map(|n| {
                TranscriptFrame::Appended(TranscriptAppended {
                    cursor: cursor.clone(),
                    items: self.line(talk, *n),
                    passed: 0,
                })
            })
            .collect();
        frames.extend(self.appended(talk, line));
        frames
    }

    /// The lines after `line` as frames, each ended at the line that reaches the bound of its text.
    fn appended(&self, talk: &Talk, line_before: u32) -> Vec<TranscriptFrame> {
        let mut frames = Vec::new();
        let mut items = Vec::new();
        let (mut text, mut passed) = (0, 0);
        for n in line_before + 1..=talk.lines {
            let line = self.line(talk, n);
            text += line.iter().map(text_of).sum::<usize>();
            passed += u32::from(line.is_empty());
            items.extend(line);
            if text >= TEXT_OF_PAGE_MOST || n == talk.lines {
                frames.push(TranscriptFrame::Appended(TranscriptAppended {
                    cursor: self.cursor(talk, n),
                    items: std::mem::take(&mut items),
                    passed,
                }));
                (text, passed) = (0, 0);
            }
        }
        frames
    }
}

/// How many bytes of text an item gives.
fn text_of(item: &TranscriptItem) -> usize {
    match &item.content {
        ItemContent::Words { text } | ItemContent::Result { text, .. } => text.text.len(),
        ItemContent::Thinking { text } | ItemContent::Compaction { text, .. } => {
            text.as_ref().map_or(0, |text| text.text.len())
        }
        ItemContent::Call { tool, input, .. } => tool.text.len() + input.text.len(),
        ItemContent::Image { .. } | ItemContent::Unknown { .. } | ItemContent::Other => 0,
    }
}

/// What the mock says where there is no conversation to read.
fn unread(why: UnreadWhy) -> TranscriptUnread {
    let says = match why {
        UnreadWhy::NoneListed => {
            "No transcript of this session lies under a folder that you listed. List its folder with hive import transcripts <dir>."
        }
        UnreadWhy::NotLooked => {
            "Hive has not looked through the listed folders yet. It says more within a few seconds."
        }
        UnreadWhy::Gone => "The harness removed the transcript of this session.",
        UnreadWhy::Refused => {
            "Another account could write this transcript or a folder above it, so Hive reads none of it."
        }
        UnreadWhy::Locked => {
            "The system does not open this transcript at the moment. Hive tries again."
        }
        UnreadWhy::OtherNode => "This session is of another node, and its transcript stays there.",
        UnreadWhy::NoReader => "This build of Hive reads no transcripts of this harness.",
        UnreadWhy::Unmasked => {
            "The vault guards values that Hive cannot tell in a text at the moment, so it shows none. hive secrets check says why."
        }
        UnreadWhy::Other => "This conversation cannot be read.",
    };
    TranscriptUnread {
        why,
        says: says.to_owned(),
    }
}

/// The most lines that a transcript of the mock holds: the time of each line stays a time.
const LINES_MOST: u32 = 1_000_000;

/// When the first line of every transcript was written, and how long each line took.
const STARTED: &str = "2026-12-06T09:00:00.000Z";
const LINE_MS: u64 = 7_000;

/// How many lines hold every kind of item before they start again.
const ROUND: u32 = 17;

impl Whose {
    /// The items of the line `n`, from 1, none for a record of the harness's own. Its words name the
    /// file that they are of. In the transcript of a worker the first prompt is the caller's. A line
    /// that was given again reads otherwise from then on.
    fn line(&self, talk: &Talk, n: u32) -> Vec<TranscriptItem> {
        let shop = format!("shop-{:06x}", self.mark(talk, n) & 0xff_ffff);
        let mut items = line(self.agent.is_some(), &shop, n);
        if let Some(item) = items.first_mut().filter(|_| talk.again.contains(&n)) {
            let was = std::mem::replace(
                &mut item.content,
                ItemContent::Words {
                    text: Shown::of(
                        "This line reads otherwise by now: the key is vault:client/reports-db.",
                        1,
                    ),
                },
            );
            if matches!(was, ItemContent::Unknown { .. }) {
                let mut more = item.clone();
                more.id = id(n, items.len());
                more.content = ItemContent::Words {
                    text: Shown::of("It holds a second item, which it did not give before.", 0),
                };
                items.push(more);
            }
        }
        items
    }
}

/// The items of the line `n` of a transcript whose words name `shop`.
fn line(worker: bool, shop: &str, n: u32) -> Vec<TranscriptItem> {
    let hundred = (n - 1) % 100 + 1;
    if RECORDS.contains(&hundred) {
        return Vec::new();
    }
    let round = (n - 1) / ROUND + 1;
    let shown = |text: String| Shown::of(&text, 0);
    let words = |text: String| ItemContent::Words { text: shown(text) };
    let call = |name: &str| named(&format!("call_{round}_{name}"));
    let count = |n: u64| Count::new(n).unwrap_or(Count::ZERO);
    let unknown = |why, shape: Option<&str>, bytes: u64| ItemContent::Unknown {
        why,
        shape: shape.and_then(named),
        bytes: count(bytes),
    };
    let prompt = match (worker, n) {
        (true, 1) => SaidBy::Caller,
        (true, _) => SaidBy::Unstated,
        (false, _) => SaidBy::Person,
    };
    let agent = |content| (SaidBy::Agent, content);
    let items: Vec<(SaidBy, ItemContent)> = match (n - 1) % ROUND {
        _ if hundred == 31 => vec![(SaidBy::Other, ItemContent::Other)],
        _ if LONG.contains(&((n - 1) % 1_000 + 1)) => {
            vec![agent(words("A long answer. ".repeat(TEXT_MOST / 15 + 1)))]
        }
        0 => vec![(
            prompt,
            words(format!(
                "Round {round}: count the invoices of {shop} and say which one is late."
            )),
        )],
        // A record of the harness's own.
        1 => Vec::new(),
        2 => vec![agent(ItemContent::Thinking {
            text: Some(shown(
                "The invoices lie in one folder. I list it first and then read the late one."
                    .to_owned(),
            )),
        })],
        3 => vec![
            agent(words(format!("I look at the folder of the invoices of {shop}."))),
            agent(ItemContent::Call {
                call: call("list"),
                tool: shown("Bash".to_owned()),
                input: shown(
                    r#"{"command":"ls invoices","description":"List the invoices"}"#.to_owned(),
                ),
            }),
        ],
        4 => vec![(
            SaidBy::Tool,
            ItemContent::Result {
                call: call("list"),
                outcome: CallOutcome::Ok,
                text: shown("invoice-001.txt\ninvoice-002.txt\ninvoice-003.txt".to_owned()),
            },
        )],
        5 => vec![agent(ItemContent::Call {
            call: call("report"),
            tool: shown("Bash".to_owned()),
            input: Shown::of(
                r#"{"command":"report --password vault:client/reports-db"}"#,
                1,
            ),
        })],
        6 => vec![(
            SaidBy::Tool,
            ItemContent::Result {
                call: call("report"),
                outcome: CallOutcome::Failed,
                text: shown("report: no such command\n\tat line 1".to_owned()),
            },
        )],
        7 => vec![
            (
                prompt,
                ItemContent::Image {
                    format: ImageFormat::Png,
                    bytes: count(48_213),
                },
            ),
            (
                SaidBy::Unstated,
                words("This is what the shop shows.".to_owned()),
            ),
        ],
        8 => vec![
            agent(ItemContent::Thinking { text: None }),
            agent(words(
                "The page holds <script>alert(\"no\")</script> and <b>bold</b>, and the log \u{1b}[31mred\u{1b}[0m and \u{1b}]0;a title\u{7}.\n\n# No heading\n[no link](https://example.invalid/)".to_owned(),
            )),
        ],
        9 => vec![(
            SaidBy::Harness,
            ItemContent::Compaction {
                trigger: CompactedBy::Auto,
                text: None,
            },
        )],
        10 => vec![(
            SaidBy::Harness,
            ItemContent::Compaction {
                trigger: CompactedBy::Other,
                text: Some(shown(format!(
                    "The invoices of {shop} are counted: three, of which one is late."
                ))),
            },
        )],
        11 => vec![(
            SaidBy::Harness,
            words("A note that the harness adds for the agent.".to_owned()),
        )],
        12 => vec![(
            SaidBy::Harness,
            unknown(LineUnknown::Form, Some("later-record"), 913),
        )],
        13 => vec![(
            SaidBy::Tool,
            ItemContent::Result {
                call: None,
                outcome: CallOutcome::Interrupted,
                text: shown("one line of a long log\n".repeat(TEXT_MOST / 23 + 100)),
            },
        )],
        14 => vec![
            agent(words(format!(
                "Invoice 00{} of {shop} is late. Its name reads \u{202e}txt.eci\u{202c}ovni, with a \u{200b}hidden mark.",
                round % 3 + 1
            ))),
            agent(unknown(LineUnknown::Form, Some("later-block"), 214)),
        ],
        15 => vec![(SaidBy::Harness, unknown(LineUnknown::NoJson, None, 57))],
        _ => vec![(
            SaidBy::Harness,
            unknown(LineUnknown::TooLong, None, 70_000_000),
        )],
    };
    let started: Timestamp = STARTED.parse().expect("the time of the first line reads");
    // A line that is not read has no time that anybody knows.
    let at = Duration::from_millis(u64::from(n) * LINE_MS)
        .ok()
        .filter(|_| (n - 1) % ROUND < 15)
        .and_then(|later| started.checked_add(later));
    items
        .into_iter()
        .enumerate()
        .map(|(place, (by, content))| TranscriptItem {
            id: id(n, place),
            at,
            request: (by == SaidBy::Agent)
                .then(|| named(&format!("request_{round}_{}", n % ROUND)))
                .flatten(),
            by,
            content,
        })
        .collect()
}

fn named(text: &str) -> Option<ExternalId> {
    ExternalId::from_reported(text).ok()
}

/// The JSON of an answer or of a frame with a voice and a kind that no revision of the contract has
/// yet, in the place of those that the types call `other`. A quote within a text is escaped in JSON,
/// so no text is changed.
pub(super) fn later(json: &str) -> String {
    json.replace(r#""by":"other""#, r#""by":"a_guest""#)
        .replace(
            r#""content":{"kind":"other"}"#,
            r#""content":{"kind":"a_film","seconds":3}"#,
        )
}

fn id(line: u32, place: usize) -> TranscriptItemId {
    format!("{line}.{place}")
        .parse()
        .expect("two numbers and a dot make the id of an item")
}

impl MockApi {
    /// Writes `n` lines more to every transcript, as a harness does. Every open stream of a
    /// conversation wakes and gives them.
    pub fn append(&self, n: u32) {
        self.talk(|talk| {
            talk.lines = talk.lines.saturating_add(n).min(LINES_MOST);
            talk.begun = 0;
        });
    }

    /// Writes the first `bytes` bytes of a line, which has no end until the next lines are written:
    /// the newest page says so (`unfinished`), and no stream gives it.
    pub fn begin(&self, bytes: u32) {
        self.talk(|talk| talk.begun = bytes);
    }

    /// Gives the line `line` again on every open stream, in a frame of its own at the cursor where
    /// the stream stands, with other words under the same id, as a server may that reads it by now or
    /// knows a value of the vault in it. Every page holds it so from then on. A line that the build
    /// did not know gives one item more. A line that is not there, and a record of the harness's own,
    /// is as it was.
    pub fn again(&self, line: u32) {
        self.talk(|talk| {
            if (1..=talk.lines).contains(&line) {
                talk.again.push(line);
            }
        });
    }

    /// Holds the first `lines` lines of every transcript back, as a server does with what another
    /// account could write: the page of the first line after them says so (`held_back`).
    pub fn hold_back(&self, lines: u32) {
        self.talk(|talk| talk.held_back = lines.min(talk.lines));
    }

    /// Puts another file of `lines` lines in the place of every transcript: no cursor of before
    /// fits it.
    pub fn replace(&self, lines: u32) {
        self.talk(|talk| {
            *talk = Talk {
                file: talk.file + 1,
                unread: talk.unread,
                busy: talk.busy,
                ..Talk::of(lines)
            };
        });
    }

    /// Cuts every transcript after its line `lines`. A shorter one is as it was. The lines that are
    /// written after it are other lines than those that stood there.
    pub fn cut(&self, lines: u32) {
        self.talk(|talk| {
            if lines < talk.lines {
                talk.cuts.push(lines);
                talk.lines = lines;
                talk.begun = 0;
                talk.held_back = talk.held_back.min(lines);
                for line in talk.again.iter_mut().filter(|line| **line > lines) {
                    *line = CUT_AWAY;
                }
            }
        });
    }

    /// Takes every transcript away with this reason, or with `None` gives them back.
    pub fn unread(&self, why: Option<UnreadWhy>) {
        self.talk(|talk| talk.unread = why);
    }

    /// Refuses the next `pages` pages with `503 busy`, as a server does whose disk is slow: the
    /// client asks again after a short while. No stream is refused by it.
    pub fn busy(&self, pages: u32) {
        self.talk(|talk| talk.busy = pages);
    }

    /// Changes the transcripts, where the mock was started with them, and wakes the streams.
    fn talk(&self, change: impl FnOnce(&mut Talk)) {
        if let Some(talk) = self.shared.lock().talk.as_mut() {
            change(talk);
        }
        self.shared.changed.notify_all();
    }
}

impl Shared {
    /// The transcripts as they stand. A route of `transcripts` reaches this only where the mock
    /// serves them ([`Shared::serves`]).
    pub(super) fn talk(&self) -> Talk {
        self.lock().talk.clone().unwrap_or(Talk::of(0))
    }

    /// The transcripts as they stand, for a page, or the refusal of one that [`MockApi::busy`] asked
    /// for.
    pub(super) fn talk_for_a_page(&self) -> Result<Talk, Problem> {
        if let Some(talk) = self.lock().talk.as_mut()
            && talk.busy > 0
        {
            talk.busy -= 1;
            return Err(Problem::new(
                ErrorCode::Busy,
                "The server reads as many conversations as it can at once: ask again in a moment.",
            ));
        }
        Ok(self.talk())
    }

    /// Serves the stream of a conversation on a connection, as [`Shared::stream`] serves that of
    /// events, with a bound of its own on how many are served at once.
    pub(super) fn view(
        self: &Arc<Self>,
        socket: &Arc<TcpStream>,
        number: u64,
        viewer: &Viewer,
        proof: Option<(&'static str, String)>,
    ) {
        let mut out: &TcpStream = socket;
        let mut state = self.lock();
        if state.viewers >= VIEWERS_MOST {
            drop(state);
            let busy = Problem::new(
                ErrorCode::Busy,
                format!(
                    "The server serves {VIEWERS_MOST} conversations already: close one, or connect again later."
                ),
            );
            let _ = self.write_reply(&mut out, Reply::from(busy), false, proof, Then::Close);
            return;
        }
        state.viewers += 1;
        for held in &mut state.connections {
            if held.number == number {
                held.ticks = None;
            }
        }
        // It gives nothing of the log, so whoever waits for the streams to settle never waits for
        // it.
        state.given.insert(number, u32::MAX);
        let talk = state.talk.clone().unwrap_or(Talk::of(0));
        drop(state);
        let _guard = StreamGuard::of_conversation(self.as_ref(), number);
        let closed = Arc::new(Mutex::new(false));
        self.watch(socket, number, Arc::clone(&closed));
        let mut head = headers(200, &[]);
        head.extend(proof);
        head.push(("Content-Type", self.media(CONTENT_TYPE)));
        if self.chunks.is_some() {
            head.push(("Transfer-Encoding", "chunked".to_owned()));
        }
        if http::write_head(&mut out, 200, &head).is_err() {
            return;
        }
        let (mut frames, mut place) = viewer.whose.opens(viewer.after.as_ref(), &talk);
        loop {
            if self
                .write_text(
                    &mut out,
                    frames.iter().map(|frame| later(&frame.text())).collect(),
                )
                .is_err()
            {
                return;
            }
            frames = Vec::new();
            // The silence is one wait with the timeout of `alive`, as on the stream of events.
            let state = self.lock();
            let (state, _) = self
                .changed
                .wait_timeout_while(state, self.alive, |state| {
                    if state.stopping || *lock_flag(&closed) {
                        return false;
                    }
                    if let Some(talk) = &state.talk {
                        (frames, place) = viewer.whose.goes_on(&place, talk);
                    }
                    frames.is_empty()
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.stopping || *lock_flag(&closed) {
                return;
            }
            drop(state);
            if frames.is_empty() {
                frames.push(TranscriptFrame::Alive);
            }
        }
    }
}

/// What the live route of a conversation takes, read: the cursor of the header before that of the
/// query.
pub(super) fn after(
    headers: &[(&str, &str)],
    query: &TranscriptLiveQuery,
) -> Result<Option<TranscriptCursor>, Problem> {
    super::start_after(headers, query.after.as_ref()).map_err(|why| why.problem())
}

#[cfg(test)]
mod tests {
    use std::io::BufRead;

    use hive_api::contract::live::{LAST_EVENT_ID, STREAMS_MOST};
    use hive_api::contract::views::{AgentPage, SessionPage};

    use super::super::super::client;
    use super::super::tests::{Running, body, get, open, start_with};
    use super::*;

    fn talking(lines: u32) -> Running {
        start_with(|options| options.transcripts = Some(lines))
    }

    fn whose() -> Whose {
        Whose {
            session: "019af463-8f9b-7004-8203-040506070809"
                .parse()
                .expect("the id of a session"),
            agent: None,
        }
    }

    fn session(api: &MockApi) -> SessionId {
        let page: SessionPage = body(&get(api, "/v1/sessions"));
        page.items
            .first()
            .expect("the seed log holds a session")
            .session
            .id
    }

    fn frames_until(
        reader: &mut impl BufRead,
        until: impl Fn(&TranscriptFrame) -> bool,
    ) -> Vec<TranscriptFrame> {
        let mut frames = Vec::new();
        loop {
            let text = client::next_frame(reader)
                .expect("the stream reads")
                .expect("the stream goes on");
            let frame = TranscriptFrame::read(&text)
                .unwrap_or_else(|why| panic!("{text:?} is a frame: {why}"))
                .expect("a frame of this build");
            let done = until(&frame);
            if frame != TranscriptFrame::Alive {
                frames.push(frame);
            }
            if done {
                return frames;
            }
        }
    }

    fn caught_up(frame: &TranscriptFrame) -> bool {
        matches!(frame, TranscriptFrame::CaughtUp(_))
    }

    fn ids(items: &[TranscriptItem]) -> Vec<&str> {
        items.iter().map(|item| item.id.as_str()).collect()
    }

    /// The items of the lines from `from` to `to` of a session's transcript that names `a shop`.
    fn lines(from: u32, to: u32) -> Vec<TranscriptItem> {
        (from..=to).flat_map(|n| line(false, "a shop", n)).collect()
    }

    /// The words of the items, by their ids.
    fn texts(items: &[TranscriptItem]) -> std::collections::BTreeMap<String, String> {
        items
            .iter()
            .filter_map(|item| match &item.content {
                ItemContent::Words { text } => {
                    Some((item.id.as_str().to_owned(), text.text.clone()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_walk_from_the_newest_page_to_the_first_gives_every_item_once() {
        let api = talking(130);
        let at = format!("/v1/transcripts/{}", session(&api));
        let whole = lines(1, 130);
        let mut empty = 0;
        for limit in ["", "limit=1", "limit=7", "limit=200"] {
            let mut pages: Vec<TranscriptPage> = Vec::new();
            loop {
                let before = pages.last().map(|page| page.older.clone());
                let before = match &before {
                    None => String::new(),
                    Some(Some(older)) => format!("&before={}", older.as_str()),
                    Some(None) => break,
                };
                let answer = get(&api, &format!("{at}?{limit}{before}").replace("?&", "?"));
                assert_eq!(answer.status, 200, "{limit}{before}");
                let page: TranscriptPage = body(&answer);
                assert!(
                    page.passed > 0 || !page.items.is_empty(),
                    "a page holds one line at least"
                );
                if let Some(newer) = pages.last() {
                    assert_eq!(
                        page.newer, newer.older,
                        "a page ends where the page after it starts"
                    );
                }
                pages.push(page);
            }
            let walked: Vec<TranscriptItem> = pages
                .iter()
                .rev()
                .flat_map(|page| page.items.iter().cloned())
                .collect();
            assert_eq!(ids(&walked), ids(&whole), "{limit}");
            let passed: u32 = pages.iter().map(|page| page.passed).sum();
            let records = (1..=130).filter(|n| line(false, "", *n).is_empty()).count();
            assert_eq!(
                usize::try_from(passed).ok(),
                Some(records),
                "every record of the harness is counted once"
            );
            empty += pages
                .iter()
                .filter(|page| page.items.is_empty() && page.older.is_some())
                .count();
        }
        assert!(
            empty > 0,
            "a page of records alone gives no item and still names what is before it"
        );
    }

    #[test]
    fn a_page_is_shorter_than_its_limit_before_the_conversation_starts() {
        let api = talking(130);
        let at = format!("/v1/transcripts/{}", session(&api));
        let page: TranscriptPage = body(&get(&api, &format!("{at}?limit=200")));
        assert!(
            page.items.len() < 200 && page.older.is_some(),
            "a page reads {LINES_OF_PAGE} lines at most and names what is before it: {} items",
            page.items.len()
        );
    }

    #[test]
    fn a_page_ends_at_the_item_whose_text_reaches_its_bound() {
        let api = talking(200);
        let at = format!("/v1/transcripts/{}", session(&api));
        let page: TranscriptPage = body(&get(&api, &format!("{at}?limit=200")));
        let texts: Vec<usize> = page.items.iter().map(text_of).collect();
        assert_eq!(
            texts,
            [TEXT_MOST; TEXT_OF_PAGE_MOST / TEXT_MOST],
            "as many long texts as the bound takes, and no line before them"
        );
        assert_eq!(page.items[0].id.as_str(), "185.0");
    }

    #[test]
    fn a_page_is_refused_as_often_as_asked_and_then_given_and_no_stream_is() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let whole = get(&api, &at);
        api.busy(2);
        for _ in 0..2 {
            let refused = get(&api, &at);
            let problem: Problem = body(&refused);
            assert_eq!((refused.status, problem.error), (503, ErrorCode::Busy));
        }
        let page: TranscriptPage = body(&get(&api, &at));
        assert_eq!(page.items, body::<TranscriptPage>(&whole).items);
        // What names no conversation is told so first, and a stream does not wait for a page.
        api.busy(1);
        let unknown = "/v1/transcripts/019af463-8f9b-7abc-8abc-0123456789ab";
        assert_eq!(get(&api, unknown).status, 404);
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        frames_until(&mut reader, caught_up);
        assert_eq!(get(&api, &at).status, 503);
        assert_eq!(get(&api, &at).status, 200);
    }

    #[test]
    fn the_header_of_a_reconnect_comes_before_the_query() {
        let mark = whose().cursor(&Talk::of(20), 7);
        let query = TranscriptLiveQuery {
            agent: None,
            after: Some(whose().cursor(&Talk::of(20), 3)),
        };
        let read = |headers: &[(&str, &str)]| after(headers, &query);
        assert_eq!(read(&[]), Ok(query.after.clone()));
        assert_eq!(read(&[(LAST_EVENT_ID, mark.as_str())]), Ok(Some(mark)));
        let refused = read(&[(LAST_EVENT_ID, "no cursor")]).expect_err("it does not read");
        assert_eq!(refused.error, ErrorCode::CursorMalformed);
    }

    #[test]
    fn a_stream_goes_on_where_it_stood_once_its_file_can_be_read_again() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        frames_until(&mut reader, caught_up);
        let page: TranscriptPage = body(&get(&api, &at));
        let newer = page.newer.expect("the end of the page");
        let is_unread = |frame: &TranscriptFrame| matches!(frame, TranscriptFrame::Unread(_));
        let came_back = |reader: &mut _| {
            let frames = frames_until(reader, caught_up);
            let [
                TranscriptFrame::Appended(appended),
                TranscriptFrame::CaughtUp(end),
            ] = frames.as_slice()
            else {
                panic!("the lines that came meanwhile, and caught_up: {frames:?}");
            };
            assert_eq!(ids(&appended.items), ids(&lines(21, 22)));
            assert_eq!(appended.cursor, end.cursor);
        };
        api.unread(Some(UnreadWhy::Locked));
        frames_until(&mut reader, is_unread);
        // One that connects with a place while there is nothing to read keeps that place.
        let (_, mut later) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
        frames_until(&mut later, is_unread);
        api.append(2);
        api.unread(None);
        came_back(&mut reader);
        came_back(&mut later);
        // Nothing came meanwhile, and the client still hears that there is a conversation.
        api.unread(Some(UnreadWhy::Locked));
        frames_until(&mut reader, is_unread);
        api.unread(None);
        let frames = frames_until(&mut reader, caught_up);
        assert_eq!(frames.len(), 1, "caught_up alone: {frames:?}");
        // Another file came in its place meanwhile.
        api.unread(Some(UnreadWhy::Gone));
        frames_until(&mut reader, is_unread);
        api.replace(30);
        api.unread(None);
        let frames = frames_until(&mut reader, caught_up);
        assert!(
            matches!(
                frames.as_slice(),
                [TranscriptFrame::Reset(reset), TranscriptFrame::CaughtUp(_)]
                    if reset.reason == TranscriptResetReason::Replaced
            ),
            "{frames:?}"
        );
    }

    #[test]
    fn the_same_ids_name_other_words_in_another_session_file_and_line_after_a_cut() {
        let api = talking(20);
        let sessions: SessionPage = body(&get(&api, "/v1/sessions"));
        let page = |session: SessionId| -> TranscriptPage {
            body(&get(&api, &format!("/v1/transcripts/{session}")))
        };
        let [one, two] = [0, 1].map(|at| sessions.items[at].session.id);
        let whole = page(one);
        let first = texts(&whole.items);
        let differ = |other: &std::collections::BTreeMap<String, String>, from: &str| {
            assert_eq!(
                first.keys().collect::<Vec<_>>(),
                other.keys().collect::<Vec<_>>()
            );
            first.contains_key(from) && first.get(from) != other.get(from)
        };
        assert!(differ(&texts(&page(two).items), "1.0"), "another session");
        api.cut(10);
        api.append(10);
        let cut = page(one);
        assert!(differ(&texts(&cut.items), "18.0"), "a line after the cut");
        assert_eq!(first.get("1.0"), texts(&cut.items).get("1.0"));
        assert_ne!(cut.newer, whole.newer, "the place is another one");
        api.replace(20);
        assert!(differ(&texts(&page(one).items), "1.0"), "another file");
    }

    #[test]
    fn a_line_that_is_given_again_reads_otherwise_under_its_id() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        frames_until(&mut reader, caught_up);
        let before: TranscriptPage = body(&get(&api, &at));
        api.again(18);
        let came = frames_until(&mut reader, |frame| {
            matches!(frame, TranscriptFrame::Appended(_))
        });
        let [TranscriptFrame::Appended(came)] = came.as_slice() else {
            panic!("one frame of the line: {came:?}");
        };
        let old = before
            .items
            .iter()
            .find(|item| item.id == came.items[0].id)
            .expect("the id of the line that the page held");
        assert_ne!(old.content, came.items[0].content);
        assert_eq!(Some(&came.cursor), before.newer.as_ref(), "no place moved");
        let after: TranscriptPage = body(&get(&api, &at));
        assert!(
            after.items.contains(&came.items[0]),
            "a page gives the same"
        );
    }

    /// A client that keeps to the rules of the contract (its module doc, What a client holds).
    #[derive(Default)]
    struct Client {
        /// The items that it holds, of its pages and of the stream.
        held: Vec<TranscriptItem>,
        /// Whether it holds a page. What the stream gave is none.
        paged: bool,
        /// What each frame gave since the last reset, and whether it gave items again.
        given: Vec<(bool, Vec<TranscriptItem>)>,
        /// Where its stream stands, or is to start.
        cursor: Option<TranscriptCursor>,
    }

    impl Client {
        /// Takes the newest page, and once more after it what the stream gave.
        fn load(&mut self, page: TranscriptPage) {
            if page.unread.is_some() {
                return;
            }
            self.held = page.items;
            for (again, items) in self.given.clone() {
                self.put(again, items);
            }
            self.paged = true;
            self.cursor = self.cursor.take().or(page.newer);
        }

        /// Puts the items of a frame, which gives them `again` or anew, to what it holds.
        fn put(&mut self, again: bool, items: Vec<TranscriptItem>) {
            let mut before: Option<usize> = None;
            for item in items {
                let at = self.held.iter().position(|one| one.id == item.id);
                let to = match (at, again, before) {
                    (Some(at), ..) => {
                        self.held[at] = item;
                        at
                    }
                    (None, true, None) => continue,
                    (None, true, Some(before)) => {
                        self.held.insert(before + 1, item);
                        before + 1
                    }
                    (None, false, _) => {
                        self.held.push(item);
                        self.held.len() - 1
                    }
                };
                before = Some(to);
            }
        }

        /// Takes one frame: whether it then asks for the newest page.
        fn take(&mut self, frame: TranscriptFrame) -> bool {
            match frame {
                TranscriptFrame::Appended(appended) => {
                    let again = self.cursor.as_ref() == Some(&appended.cursor);
                    self.cursor = Some(appended.cursor);
                    self.given.push((again, appended.items.clone()));
                    self.put(again, appended.items);
                    false
                }
                TranscriptFrame::Reset(reset) => {
                    *self = Self {
                        cursor: Some(reset.cursor),
                        ..Self::default()
                    };
                    true
                }
                TranscriptFrame::CaughtUp(end) => {
                    self.cursor = Some(end.cursor);
                    !self.paged
                }
                TranscriptFrame::Retry | TranscriptFrame::Unread(_) | TranscriptFrame::Alive => {
                    false
                }
            }
        }
    }

    #[test]
    fn a_line_given_again_that_no_page_gave_is_passed_over_and_one_that_was_given_is_changed() {
        let api = talking(130);
        let at = format!("/v1/transcripts/{}", session(&api));
        let newest = || -> TranscriptPage { body(&get(&api, &at)) };
        let mut client = Client::default();
        client.load(newest());
        let first = client.held.clone();
        assert!(
            first.iter().all(|item| item.id.as_str() != "1.0"),
            "the page is not the whole conversation"
        );
        let newer = client.cursor.clone().expect("the end of the page");
        let (_, mut reader) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
        let mut take = |client: &mut Client, until: fn(&TranscriptFrame) -> bool| {
            for frame in frames_until(&mut reader, until) {
                assert!(!client.take(frame), "it holds the newest page");
            }
        };
        let appended = |frame: &TranscriptFrame| matches!(frame, TranscriptFrame::Appended(_));
        take(&mut client, caught_up);
        assert_eq!(client.held, first, "nothing came");
        api.again(1);
        take(&mut client, appended);
        assert_eq!(
            client.held, first,
            "the first line stands on a page that the client did not load"
        );
        api.again(120);
        take(&mut client, appended);
        let held = client.held.clone();
        assert_ne!(held, first, "the line reads otherwise");
        assert_eq!(ids(&held), ids(&first), "each stands where it stood");
        assert_eq!(held, newest().items, "the page gives the same");
        // A line that was not known is read by now, and gives one item more.
        api.again(115);
        take(&mut client, appended);
        let held = client.held.clone();
        assert_eq!(held.len(), first.len() + 1);
        assert_eq!(held, newest().items, "the new one stands in its line");
        api.append(2);
        take(&mut client, appended);
        let held = client.held.clone();
        assert_eq!(ids(&held[first.len() + 1..]), ids(&lines(131, 132)));
    }

    #[test]
    fn a_client_that_holds_no_page_loads_one_once_the_stream_has_caught_up() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let newest = || -> TranscriptPage { body(&get(&api, &at)) };
        api.unread(Some(UnreadWhy::NotLooked));
        let mut client = Client::default();
        client.load(newest());
        assert!(
            !client.paged && client.cursor.is_none(),
            "a conversation that is not read gives no page and no cursor"
        );
        // The file is found before the stream is opened, which can name no cursor and gives no reset.
        api.unread(None);
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        let frames = frames_until(&mut reader, caught_up);
        assert_eq!(frames.len(), 2, "retry and caught_up alone: {frames:?}");
        let asks = |client: &mut Client, frames: Vec<TranscriptFrame>| {
            frames
                .into_iter()
                .filter(|frame| client.take(frame.clone()))
                .count()
        };
        assert_eq!(asks(&mut client, frames.clone()), 1);
        client.load(newest());
        assert_eq!(client.held, newest().items);
        // A line that came on the stream before it had caught up is no page.
        let mut client = Client::default();
        let page = newest();
        client.take(TranscriptFrame::Appended(TranscriptAppended {
            cursor: page.newer.clone().expect("the end of the page"),
            items: page.items.last().cloned().into_iter().collect(),
            passed: 0,
        }));
        assert_eq!((client.held.len(), client.paged), (1, false));
        assert_eq!(asks(&mut client, frames), 1);
        client.load(page.clone());
        assert_eq!(client.held, page.items, "each once and in its place");
    }

    #[test]
    fn what_the_stream_gave_stays_over_a_page_that_was_asked_for_before_it() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let newest = || -> TranscriptPage { body(&get(&api, &at)) };
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        let mut client = Client::default();
        for frame in frames_until(&mut reader, caught_up) {
            client.take(frame);
        }
        // The page is on its way, and its answer was made before the lines came again.
        let asked = newest();
        let appended = |frame: &TranscriptFrame| matches!(frame, TranscriptFrame::Appended(_));
        api.append(1);
        for frame in frames_until(&mut reader, appended) {
            client.take(frame);
        }
        // The 13th was not known, and gives one item more by now.
        for line in [13, 21] {
            api.again(line);
            for frame in frames_until(&mut reader, appended) {
                client.take(frame);
            }
        }
        assert_eq!(
            ids(&client.held),
            ids(&lines(21, 21)),
            "the 13th is passed over"
        );
        let now = newest();
        assert_eq!(now.items.len(), asked.items.len() + 1 + client.held.len());
        client.load(asked);
        assert_eq!(client.held, now.items);
    }

    #[test]
    fn a_line_given_again_after_a_cut_reaches_a_stream_that_kept_its_place() {
        let api = talking(5);
        let at = format!("/v1/transcripts/{}", session(&api));
        let page: TranscriptPage = body(&get(&api, &at));
        let newer = page.newer.expect("the end of the page");
        api.append(15);
        api.again(12);
        api.unread(Some(UnreadWhy::Locked));
        let (_, mut reader) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
        frames_until(&mut reader, |frame| {
            matches!(frame, TranscriptFrame::Unread(_))
        });
        // The line that it gave last is cut away, and another is given again.
        api.cut(10);
        api.again(3);
        api.unread(None);
        let frames = frames_until(&mut reader, caught_up);
        let [
            TranscriptFrame::Appended(again),
            TranscriptFrame::Appended(new),
            TranscriptFrame::CaughtUp(_),
        ] = frames.as_slice()
        else {
            panic!("the third line, those after the fifth, and caught_up: {frames:?}");
        };
        assert_eq!(ids(&again.items), ids(&lines(3, 3)));
        assert_eq!(again.cursor, newer);
        assert_eq!(ids(&new.items), ids(&lines(6, 10)));
    }

    #[test]
    fn a_line_without_an_end_and_lines_that_are_held_back_are_said_on_their_page() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        api.begin(117);
        let page: TranscriptPage = body(&get(&api, &format!("{at}?limit=1")));
        assert_eq!(page.unfinished.get(), 117);
        let older = page.older.expect("there are older lines");
        let older_page = |cursor: &TranscriptCursor| {
            get(&api, &format!("{at}?limit=200&before={}", cursor.as_str()))
        };
        let page: TranscriptPage = body(&older_page(&older));
        assert_eq!(page.unfinished.get(), 0, "an older page ends at a line");
        assert_eq!((page.older, page.held_back), (None, None));
        api.append(1);
        api.hold_back(17);
        let page: TranscriptPage = body(&get(&api, &at));
        assert_eq!(page.unfinished.get(), 0, "the line has its end");
        assert_eq!(page.older, None);
        assert_eq!(
            page.held_back.map(|held_back| held_back.why),
            Some(UnreadWhy::Refused)
        );
        assert_eq!(page.items[0].id.as_str(), "18.0");
        let newest: TranscriptPage = body(&get(&api, &format!("{at}?limit=1")));
        assert_eq!(newest.held_back, None, "a page before it says nothing yet");
    }

    #[test]
    fn a_session_has_its_title_and_one_without_has_no_entry() {
        let api = talking(1);
        let sessions: SessionPage = body(&get(&api, "/v1/sessions?limit=1000"));
        let ids: Vec<SessionId> = sessions.items.iter().map(|view| view.session.id).collect();
        let titles = |ids: &[SessionId]| {
            let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
            let page: TitlePage =
                body(&get(&api, &format!("/v1/titles?session={}", ids.join(","))));
            page.items
        };
        let all = titles(&ids);
        let named: Vec<SessionId> = all.iter().map(|title| title.session).collect();
        let without = ids.iter().position(|id| !named.contains(id));
        let without = without.expect("a session of the seed has no title");
        let mut left = ids.clone();
        left.remove(without);
        assert_eq!(named, left, "in the order in which they were asked for");
        assert_eq!(titles(&ids[without..=without]), []);
        for title in &all {
            let (text, whole) = (&title.title.text, title.title.bytes.get());
            assert!(text.len() <= TITLE_MOST, "a title is cut: {text}");
            assert_eq!(title.title.cut, whole > TITLE_MOST as u64, "{text}");
        }
        let any = |is: fn(&SessionTitle) -> bool| all.iter().any(is);
        assert!(any(|title| title.title.cut), "none is cut: {all:?}");
        assert!(any(|title| title.title.masked == 1), "no mask: {all:?}");
        assert!(
            any(|title| title.by == TitledBy::Given),
            "none given: {all:?}"
        );
        // A session that the server does not know is no error, and no file that is away is one.
        assert_eq!(titles(&[whose().session]), []);
        api.unread(Some(UnreadWhy::Gone));
        assert_eq!(titles(&ids), []);
    }

    #[test]
    fn a_voice_and_a_kind_of_a_later_revision_come_by_their_names() {
        let api = talking(31);
        let at = format!("/v1/transcripts/{}", session(&api));
        let text = String::from_utf8(get(&api, &format!("{at}?limit=1")).body).expect("JSON");
        assert!(
            text.contains(r#""by":"a_guest""#) && text.contains(r#""kind":"a_film""#),
            "{text}"
        );
        let page: TranscriptPage = serde_json::from_str(&text).expect("this build reads it");
        assert_eq!(
            (page.items[0].by, &page.items[0].content),
            (SaidBy::Other, &ItemContent::Other)
        );
    }

    #[test]
    fn a_transcript_holds_every_kind_of_item_and_words_that_only_a_text_shows() {
        let items = lines(1, ROUND);
        let kinds: BTreeSet<String> = items
            .iter()
            .filter_map(|item| {
                let content = serde_json::to_value(&item.content).ok()?;
                content["kind"].as_str().map(str::to_owned)
            })
            .collect();
        let want = [
            "call",
            "compaction",
            "image",
            "result",
            "thinking",
            "unknown",
            "words",
        ];
        assert_eq!(kinds.iter().map(String::as_str).collect::<Vec<_>>(), want);
        let text = serde_json::to_string(&items).expect("the items are written as JSON");
        for held in ["<script>", "\\u001b", "\u{202e}", "\u{200b}", "vault:"] {
            assert!(text.contains(held), "no item holds {held:?}");
        }
        assert!(
            text.contains(r#""cut":true"#) && text.contains(r#""masked":1"#),
            "one text is cut and one holds the handle of a value"
        );
        for why in ["form", "no_json", "too_long"] {
            assert!(text.contains(&format!(r#""why":"{why}""#)), "{why}");
        }
        assert!(
            items.iter().any(|item| item.at.is_none()),
            "a line that is not read has no time"
        );
        assert_eq!(items[0].by, SaidBy::Person);
        assert_eq!(line(true, "", 1)[0].by, SaidBy::Caller);
    }

    #[test]
    fn the_stream_goes_on_where_the_page_ends_and_gives_each_line_that_comes() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let page: TranscriptPage = body(&get(&api, &at));
        let newer = page.newer.expect("the end of the page");
        api.append(3);
        let (status, mut reader) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
        assert_eq!(status, 200);
        let frames = frames_until(&mut reader, caught_up);
        let [
            TranscriptFrame::Retry,
            TranscriptFrame::Appended(backlog),
            TranscriptFrame::CaughtUp(end),
        ] = frames.as_slice()
        else {
            panic!("retry, what came after the page, and caught_up: {frames:?}");
        };
        assert_eq!(ids(&backlog.items), ids(&lines(21, 23)));
        assert_eq!(backlog.cursor, end.cursor);
        api.append(2);
        let came = frames_until(&mut reader, |frame| {
            matches!(frame, TranscriptFrame::Appended(_))
        });
        let [TranscriptFrame::Appended(came)] = came.as_slice() else {
            panic!("one frame of the two lines: {came:?}");
        };
        assert_eq!(ids(&came.items), ids(&lines(24, 25)));
        // Without a cursor it starts at the end.
        let (_, mut reader) = open(&api, &format!("{at}/live"));
        let frames = frames_until(&mut reader, caught_up);
        assert_eq!(frames.len(), 2, "retry and caught_up alone: {frames:?}");
    }

    #[test]
    fn a_long_backlog_comes_in_frames_that_keep_to_the_bound_of_their_text() {
        let frames = whose().appended(&Talk::of(400), 0);
        assert!(frames.len() > 1, "400 lines hold more than one frame takes");
        let mut items = Vec::new();
        for frame in frames {
            let TranscriptFrame::Appended(appended) = frame else {
                panic!("only lines: {frame:?}");
            };
            let last = appended.items.last().map_or(0, text_of);
            let text: usize = appended.items.iter().map(text_of).sum();
            assert!(
                text - last < TEXT_OF_PAGE_MOST,
                "a frame ends at the line that reaches the bound, and not after it: {text}"
            );
            items.extend(appended.items);
        }
        assert_eq!(ids(&items), ids(&lines(1, 400)));
    }

    #[test]
    fn a_cursor_that_fits_no_longer_is_said_on_a_page_and_on_the_stream() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        let page: TranscriptPage = body(&get(&api, &at));
        let newer = page.newer.expect("the end of the page");
        let (_, mut reader) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
        frames_until(&mut reader, caught_up);
        let reason = |frames: &[TranscriptFrame]| {
            frames.iter().find_map(|frame| match frame {
                TranscriptFrame::Reset(reset) => Some(reset.reason),
                _ => None,
            })
        };
        let is_reset = |frame: &TranscriptFrame| matches!(frame, TranscriptFrame::Reset(_));
        for (change, want) in [
            (
                (|api: &MockApi| api.cut(12)) as fn(&MockApi),
                TranscriptResetReason::Cut,
            ),
            (|api| api.replace(40), TranscriptResetReason::Replaced),
        ] {
            change(&api);
            let came = frames_until(&mut reader, is_reset);
            assert_eq!(reason(&came), Some(want), "on the open stream: {came:?}");
            let before = format!("{at}?before={}", newer.as_str());
            let problem: Problem = body(&get(&api, &before));
            assert_eq!(problem.error, ErrorCode::CursorUnknown, "{want:?}");
            let (_, mut again) = open(&api, &format!("{at}/live?after={}", newer.as_str()));
            let came = frames_until(&mut again, caught_up);
            assert_eq!(reason(&came), Some(want), "on a reconnect: {came:?}");
        }
    }

    #[test]
    fn a_file_that_was_cut_and_written_on_is_another_one_from_there() {
        let mut talk = Talk::of(20);
        let (_, place) = whose().opens(None, &talk);
        let (before, after) = (whose().cursor(&talk, 12), whose().cursor(&talk, 13));
        // As long as it was, with other lines after the twelfth.
        talk.cuts.push(12);
        assert_eq!(whose().line_of(&before, &talk), Ok(12));
        assert_eq!(
            whose().line_of(&after, &talk),
            Err(TranscriptResetReason::Replaced)
        );
        let (frames, _) = whose().goes_on(&place, &talk);
        assert!(
            matches!(
                frames.as_slice(),
                [TranscriptFrame::Reset(TranscriptReset {
                    reason: TranscriptResetReason::Replaced,
                    ..
                })]
            ),
            "{frames:?}"
        );
    }

    #[test]
    fn a_conversation_that_cannot_be_read_says_why_and_comes_back_on_the_open_stream() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}", session(&api));
        api.unread(Some(UnreadWhy::NoneListed));
        let page: TranscriptPage = body(&get(&api, &at));
        let said = page.unread.expect("a reason");
        assert_eq!(said.why, UnreadWhy::NoneListed);
        assert!(
            said.says.contains("hive import transcripts"),
            "it names the command that lists a folder: {}",
            said.says
        );
        assert!(
            page.items.is_empty() && page.older.is_none() && page.newer.is_none(),
            "nothing beside the reason"
        );
        let (status, mut reader) = open(&api, &format!("{at}/live"));
        assert_eq!(status, 200);
        let is_unread = |frame: &TranscriptFrame| matches!(frame, TranscriptFrame::Unread(_));
        let frames = frames_until(&mut reader, is_unread);
        assert_eq!(frames.len(), 2, "retry and unread alone: {frames:?}");
        api.unread(None);
        let came = frames_until(&mut reader, caught_up);
        assert!(
            matches!(came.as_slice(), [TranscriptFrame::Reset(reset), TranscriptFrame::CaughtUp(_)] if reset.reason == TranscriptResetReason::Found),
            "the stream says that it was found: {came:?}"
        );
        api.unread(Some(UnreadWhy::Gone));
        let came = frames_until(&mut reader, is_unread);
        assert_eq!(came.len(), 1, "{came:?}");
    }

    #[test]
    fn a_worker_is_read_in_the_session_that_hosts_it_and_in_no_other() {
        let api = start_with(|options| {
            options.log = crate::golden::logs().join("permission");
            options.transcripts = Some(20);
        });
        let agents: AgentPage = body(&get(&api, "/v1/agents?limit=1000"));
        let sessions: SessionPage = body(&get(&api, "/v1/sessions?limit=1000"));
        let worker = agents
            .items
            .iter()
            .find(|view| view.agent.hosting == Hosting::InSession)
            .expect("the golden log holds an in-session worker");
        let hosts = |id: AgentId| {
            sessions
                .items
                .iter()
                .filter(move |view| Some(view.session.agent) == worker.agent.parent)
                .map(move |view| format!("/v1/transcripts/{}?agent={id}", view.session.id))
        };
        let at = hosts(worker.agent.id).next().expect("the host's session");
        let page: TranscriptPage = body(&get(&api, &at));
        assert_eq!(page.agent, Some(worker.agent.id));
        assert_eq!(page.items.first().map(|item| item.by), Some(SaidBy::Caller));
        let elsewhere = sessions
            .items
            .iter()
            .find(|view| Some(view.session.agent) != worker.agent.parent)
            .expect("a session of another agent");
        let host = worker.agent.parent.expect("a worker has a parent");
        for wrong in [
            format!(
                "/v1/transcripts/{}?agent={}",
                elsewhere.session.id, worker.agent.id
            ),
            hosts(host).next().expect("the host's session"),
        ] {
            assert_eq!(get(&api, &wrong).status, 404, "{wrong}");
        }
        // A cursor of the one is none of the other.
        let newer = page.newer.expect("the end of the page");
        let own = at.split('?').next().unwrap_or(&at);
        let answer = get(&api, &format!("{own}?before={}", newer.as_str()));
        assert_eq!(answer.status, 410);
    }

    #[test]
    fn one_conversation_more_than_the_most_is_busy_and_takes_no_place_of_the_events() {
        let api = talking(20);
        let at = format!("/v1/transcripts/{}/live", session(&api));
        let mut held = Vec::new();
        for _ in 0..VIEWERS_MOST {
            let (status, mut reader) = open(&api, &at);
            assert_eq!(status, 200);
            frames_until(&mut reader, caught_up);
            held.push(reader);
        }
        assert_eq!(open(&api, &at).0, 503);
        let mut events = Vec::new();
        for _ in 0..STREAMS_MOST {
            let (status, reader) = open(&api, "/v1/events/live");
            assert_eq!(status, 200, "a stream of events has a place of its own");
            events.push(reader);
        }
        drop((held, events));
        assert!(api.drain(), "every place is given back");
        assert_eq!(open(&api, &at).0, 200);
    }

    #[test]
    fn a_mock_that_is_started_without_conversations_does_not_serve_them() {
        let api = start_with(|_| {});
        let answer = get(&api, &format!("/v1/transcripts/{}", session(&api)));
        assert_eq!(answer.status, 501);
        api.append(3);
        let answer = get(&api, &format!("/v1/transcripts/{}", session(&api)));
        assert_eq!(answer.status, 501, "lines of nothing make no conversation");
    }
}
