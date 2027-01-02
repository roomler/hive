//! The field under a conversation, in which the person writes to the session (B38, `docs/concepts/cockpit.md`).
//!
//! The view of the conversation holds it ([`crate::transcript::field`]). It has two states. While the person
//! reads, the keys move the conversation, and the field takes these: `w` or tab writes, `z` interrupts the
//! turn, `s` asks whether to stop the session, `a` opens the item with which the session waits, `d` puts away
//! what stands of a prompt. While the person types, every key is a letter or moves the cursor, a tab too, Esc
//! alone goes back to the reading, and Enter sends.
//!
//! **What is sent.** A prompt is `POST /v1/sessions/<session>/prompt` with the words as they stand, and an
//! interrupt the same call as from the page ([`super::ask`]). One of them is on its way at a time. What becomes
//! of a prompt stands above the field until the conversation holds it ([`prompts`]). Words that were not sent go
//! back to the field, or wait beside it where the person wrote something new meanwhile.
//!
//! **A paste sends nothing.** A terminal that marks a paste hands it as text. A console of Windows gives it as
//! keys, its ends of lines as Enter, so an Enter that came with other keys at once, or within a moment after
//! such keys, begins a new line and sends nothing ([`Pace`]).
//! While the person reads, such keys are no commands. The first key of a paste cannot be told from one of the
//! person: where it was an Enter that sent, the field says so once the next key shows it.
//!
//! **Who takes a prompt.** A session that Hive launched and that lives. For every other one the field says why
//! ([`Chat::closed`]). What only the daemon knows, as that its setting is off, its refusal says.
//!
//! What an agent or the daemon says is drawn as text ([`plain`]), and so is what the person types.

pub mod prompts;
pub mod question;
pub mod text;

use core::cell::Cell;

use hive_api::contract::command::Accepted;
use hive_api::contract::door::BODY_MOST;
use hive_api::contract::launch::PromptBody;
use hive_api::contract::transcripts::TranscriptItem;
use hive_api::contract::views::SessionState;
use hive_core::id::SessionId;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;

use super::{Action, Confirm, ask, end_of, inbox, on};
use crate::cockpit::{SETTLE_MS, Undone};
use crate::draw::colour::Ink;
use crate::draw::layout::{cut, wrap};
use crate::draw::paint::Piece;
use crate::extend::{Ask, Reply};
use crate::load::Asked;
use crate::page::needs::{MARK, NeedsRow, plain};
use crate::page::{Held, Page};
use crate::transcript::field::{Does, Field};
use crate::transcript::pages::Whose;
use crate::transcript::view::State;
use crate::view::keys::Key;
use prompts::{Prompt, Prompts, Stands};
use text::Text;

/// The most bytes of a prompt, as the text of JSON in which it travels: what the daemon takes in one request
/// ([`BODY_MOST`]), less 1 KiB for the rest of the body.
pub const PROMPT_MOST: usize = BODY_MOST - 1024;

/// Two keys that were read closer to each other than this, in milliseconds, came at once: no person types so,
/// and a key that is held down comes more slowly.
pub const AT_ONCE_MS: u64 = 20;

/// How long `z` has to rest, in milliseconds, before it interrupts again. A keyboard waits for up to a second
/// before it repeats a key that is held down.
pub(super) const HELD_MS: u64 = 1_100;

/// How many keys at once are a paste.
const PASTED_KEYS: u32 = 3;

/// The sentences of the field, which the web UI says alike.
pub mod says {
    /// The prompt is on its way.
    pub const SENDING: &str = "Sending the prompt.";
    /// The daemon took it.
    pub const SENT: &str = "Sent. It stands here until the conversation holds it.";
    /// The same of a session that is in a turn.
    pub const SENT_IN_A_TURN: &str = "Sent. The session is in a turn, and takes it up when it gets to it. It stands here until the conversation holds it.";
    /// The harness said that it takes it up. It says so too of a prompt that a hook of the person refuses then, so this
    /// does not say that the agent has it.
    pub const TAKEN_UP: &str =
        "Taken up by the session. It stands here until the conversation holds it.";
    /// The same of a session that ended since.
    pub const TAKEN_UP_AND_ENDED: &str =
        "Taken up, and the session ended before the conversation showed it.";
    /// The session ended first.
    pub const NEVER_SEEN: &str = "Sent, and the session ended before the conversation showed it.";
    /// The session ended.
    pub const ENDED: &str = "The session ended, so it takes no prompt.";
    /// The session is lost.
    pub const LOST: &str = "Its node no longer reports this session, so it takes no prompt.";
    /// The person started it.
    pub const BY_HAND: &str = "You started this session yourself, so Hive only reads it. Write to it in its own terminal.";
    /// It is a worker inside a session.
    pub const WORKER: &str = "This is a worker inside another session, and takes no prompt of its own. Write to its session.";
    /// Nothing is known of the session yet.
    pub const NOT_KNOWN_YET: &str = "Hive does not know yet where this session stands.";
    /// Nothing but blanks was to be sent.
    pub const EMPTY: &str = "The prompt is empty.";
    /// One is on its way already.
    pub const ONE_AT_A_TIME: &str =
        "What you sent before is on its way still, so nothing was sent now. Your words stand here.";
    /// The interrupt is on its way.
    pub const INTERRUPTS: &str = "Sending the interrupt.";
    /// The daemon took the interrupt.
    pub const INTERRUPTED: &str = "The interrupt is recorded, and the daemon now interrupts the turn. The session then waits for its next prompt.";
    /// `z` came again before the keys had rested, as while it is held down.
    pub const INTERRUPT_ONCE: &str =
        "One interrupt was sent. z interrupts again once the keys rest.";
    /// There is nothing to interrupt.
    pub const NO_TURN: &str = "No turn runs now.";
    /// Nothing waits for the person.
    pub const NOTHING_ASKED: &str = "The session asks you nothing now.";
    /// A permission waits.
    pub const PERMISSION: &str = "The session asks for your permission.";
    /// A question waits.
    pub const ASKS: &str = "The session asks you.";
    /// Something else waits, as a failure or a budget.
    pub const NEEDS: &str = "The session needs you.";
    /// A prompt is written while the session waits for an answer.
    pub const AFTER_THE_ANSWER: &str =
        "The session waits for your answer above. A prompt goes to it after that.";
    /// An Enter came with a paste.
    pub const PASTED: &str =
        "That enter came with a paste, so it began a new line. Enter sends once the keys rest.";
    /// The Enter that sent was the first key of a paste.
    pub const PASTE_BEGAN: &str = "The paste began with an enter, so what stood here before it was sent alone. The rest of the paste stands here.";
    /// A paste came as keys while the person read.
    pub const PASTE_READ: &str =
        "A paste came while you read, and did nothing. Press w first, and paste it again.";
    /// A paste was too long to be taken.
    pub const PASTE_TOO_LONG: &str =
        "The paste is too long for the field, so none of it was taken.";

    /// The prompt is too long to be sent.
    pub fn too_long() -> String {
        format!(
            "The prompt is longer than {} KiB, the most that is sent at once. Put it into a file of the folder of the session, and name that file in the prompt.",
            super::PROMPT_MOST / 1024
        )
    }

    /// It was not sent.
    pub fn not_sent(why: &str) -> String {
        format!("Not sent. {}", stopped(why))
    }

    /// Nobody knows whether it was sent.
    pub fn not_known(why: &str) -> String {
        format!(
            "It is not known whether the prompt was sent. {} Look whether the conversation shows it before you send it again.",
            stopped(why)
        )
    }

    /// The interrupt was not taken.
    pub fn not_interrupted(why: &str) -> String {
        format!("Not interrupted. {}", stopped(why))
    }

    /// Nobody knows whether the interrupt was taken.
    pub fn interrupt_not_known(why: &str) -> String {
        format!(
            "It is not known whether the turn was interrupted. {}",
            stopped(why)
        )
    }

    /// The words of a reason with a stop at their end.
    fn stopped(why: &str) -> String {
        let why = why.trim_end();
        let stop = if why.ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        };
        format!("{why}{stop}")
    }
}

/// How fast the keys come, by which a paste that comes as keys is told from a person who types.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Pace {
    /// When the last key was read.
    last: Option<Timestamp>,
    /// How many keys before it came at once with the one after them.
    fast: u32,
    /// When the last key of a paste was read.
    pasted: Option<Timestamp>,
    /// Whether the last key came at once with the one before it.
    at_once: bool,
    /// Whether it is one of a paste, or came within a moment after one.
    of_paste: bool,
}

impl Pace {
    /// Takes a key that was read at `read`. Whether it belongs to a paste, or comes too soon after one. A key
    /// that moves is in no paste and counts for none: a terminal gives the wheel of a mouse as arrows, several
    /// at once.
    pub(super) fn takes(&mut self, key: Key, read: Timestamp) -> bool {
        if matches!(
            key,
            Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
        ) {
            (self.at_once, self.of_paste) = (false, false);
            return false;
        }
        let within = |since: Option<Timestamp>, ms: u64| {
            since
                .and_then(|since| read.since(since))
                .is_some_and(|gap| gap.as_millis() < ms)
        };
        let at_once = within(self.last, AT_ONCE_MS);
        self.fast = if at_once { self.fast + 1 } else { 0 };
        if self.fast + 1 >= PASTED_KEYS {
            self.pasted = Some(read);
        }
        self.last = Some(read);
        self.at_once = at_once;
        self.of_paste = within(self.pasted, SETTLE_MS);
        at_once || self.of_paste
    }
}

/// What the field says of itself, in the row over the keys.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Note {
    said: String,
    ink: Ink,
    /// Whether it stands until the next prompt goes out, and not until the next key alone.
    stands: bool,
}

/// What is on its way to the daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Doing {
    Prompt,
    Interrupt,
}

/// The field.
pub struct Chat {
    whose: Whose,
    typing: bool,
    text: Text,
    prompts: Prompts,
    doing: Option<(String, Doing)>,
    state: Option<State>,
    /// The session with the names that the page gave it last while it lived.
    held: Option<Held>,
    /// The row of the item with which the session waits for the person.
    asks: Option<NeedsRow>,
    inbox_unread: bool,
    note: Option<Note>,
    pace: Pace,
    /// When `z` was read last, once it sent an interrupt.
    interrupted: Option<Timestamp>,
    /// Whether the last key was an Enter that sent. It may be the first key of a paste.
    began: bool,
    /// The columns that the text had on the last frame, by which the arrows up and down go.
    width: Cell<u16>,
}

/// The live session of the page with the names that a question gives it.
fn held_of(page: &Page, session: SessionId) -> Option<Held> {
    page.runs.iter().find_map(|block| {
        let card = block
            .cards
            .iter()
            .find(|card| card.session == Some(session))?;
        Some(Held {
            session,
            who: card.name.clone(),
            run_path: format!("{}/{}", block.row.project, block.row.name),
            node: card.on.clone(),
        })
    })
}

/// The call that sends `text` to a session.
fn prompt(held: &Held, text: &str) -> Ask {
    let id = held.session.to_string();
    let node = held.node.as_ref().map(|node| on(node));
    let body = PromptBody {
        text: text.to_owned(),
    };
    Ask {
        what: format!(
            "prompt to {}, {}, session {}{}",
            held.who,
            held.run_path,
            end_of(&id),
            node.unwrap_or_default()
        ),
        method: "POST",
        target: format!("/v1/sessions/{id}/prompt"),
        // A text always writes as JSON.
        body: serde_json::to_vec(&body).unwrap_or_default(),
    }
}

/// Whether a prompt is longer than what goes to the daemon at once.
pub(super) fn is_too_long(text: &str) -> bool {
    serde_json::to_string(text).map_or(true, |sent| sent.len() > PROMPT_MOST)
}

/// Whether the turn of a session waits for the answer to an item of this kind.
fn holds_the_turn(kind: &NeedsYouKind) -> bool {
    matches!(
        kind,
        NeedsYouKind::Permission { .. } | NeedsYouKind::Question {}
    )
}

impl Chat {
    /// The field of the conversation of `whose`, with nothing in it.
    pub fn new(whose: Whose) -> Self {
        Self {
            whose,
            typing: false,
            text: Text::default(),
            prompts: Prompts::default(),
            doing: None,
            state: None,
            held: None,
            asks: None,
            inbox_unread: false,
            note: None,
            pace: Pace::default(),
            interrupted: None,
            began: false,
            width: Cell::new(70),
        }
    }

    /// The session with its names. The page may not show it, as where it is narrowed to other projects.
    fn held(&self) -> Held {
        self.held.clone().unwrap_or_else(|| Held {
            session: self.whose.session,
            who: "the session".to_owned(),
            run_path: "a run that the page does not show".to_owned(),
            node: None,
        })
    }

    /// The state of the session, where it is known.
    fn session(&self) -> Option<SessionState> {
        let (state, _) = self.state.as_ref()?.session?;
        Some(state)
    }

    /// Whether the session ended, or is lost.
    fn is_over(&self) -> bool {
        matches!(
            self.session(),
            Some(SessionState::Ended | SessionState::Lost)
        )
    }

    /// Why the session takes no prompt from here, or `None` where it may.
    pub fn closed(&self) -> Option<&'static str> {
        if self.whose.agent.is_some() {
            return Some(says::WORKER);
        }
        match (self.session(), &self.state) {
            (Some(SessionState::Ended), _) => Some(says::ENDED),
            (Some(SessionState::Lost), _) => Some(says::LOST),
            (Some(_), Some(state)) if state.by_hand == Some(true) => Some(says::BY_HAND),
            (Some(_), _) => None,
            (None, _) => Some(says::NOT_KNOWN_YET),
        }
    }

    /// Whether the session is in a turn.
    fn in_a_turn(&self) -> bool {
        matches!(
            self.session(),
            Some(SessionState::Running | SessionState::Waiting | SessionState::Compacting)
        )
    }

    fn says(&mut self, said: impl Into<String>, ink: Ink, stands: bool) -> Does {
        self.note = Some(Note {
            said: said.into(),
            ink,
            stands,
        });
        Does::Redraw
    }

    /// Sends the words of the field, or says why it does not. Words that are not sent stay.
    fn send(&mut self, read: Timestamp) -> Does {
        if let Some(why) = self.closed() {
            return self.says(why, Ink::Warn, false);
        }
        if self.text.is_blank() {
            return self.says(says::EMPTY, Ink::Warn, false);
        }
        if is_too_long(self.text.as_str()) {
            return self.says(says::too_long(), Ink::Warn, false);
        }
        if self.doing.is_some() {
            return self.says(says::ONE_AT_A_TIME, Ink::Warn, false);
        }
        let text = self.text.take();
        let ask = prompt(&self.held(), &text);
        self.prompts.send(text, read);
        self.doing = Some((ask.what.clone(), Doing::Prompt));
        self.note = None;
        Does::Send(ask)
    }

    /// Interrupts the turn, or says why there is nothing to interrupt. A key that is held down interrupts
    /// once: a prompt that waits begins the next turn, which it would end as well.
    fn interrupts(&mut self, read: Timestamp) -> Does {
        let last = self.interrupted;
        self.interrupted = last.map(|_| read);
        let rested = |last| {
            let gap = read.since(last);
            gap.is_some_and(|gap| gap.as_millis() >= HELD_MS)
        };
        if !last.is_none_or(rested) {
            // What the daemon said of the first one stays in sight.
            return match self.note {
                Some(_) => Does::Nothing,
                None => self.says(says::INTERRUPT_ONCE, Ink::Dim, false),
            };
        }
        if let Some(why) = self.closed() {
            return self.says(why, Ink::Warn, false);
        }
        if !self.in_a_turn() {
            return self.says(says::NO_TURN, Ink::Warn, false);
        }
        if self.doing.is_some() {
            return self.says(says::ONE_AT_A_TIME, Ink::Warn, false);
        }
        self.interrupted = Some(read);
        let ask = ask(Action::Pause, &self.held());
        self.doing = Some((ask.what.clone(), Doing::Interrupt));
        self.says(says::INTERRUPTS, Ink::Dim, true);
        Does::Send(ask)
    }

    /// Asks whether the session is to be stopped, in the question of the page.
    fn stops(&mut self) -> Does {
        if let Some(why) = self.closed() {
            return self.says(why, Ink::Warn, false);
        }
        Does::Open(Box::new(Confirm::of(Action::Stop, self.held())))
    }

    /// Opens the item with which the session waits, in the panel of the inbox.
    fn answers(&mut self) -> Does {
        let Some(row) = &self.asks else {
            return self.says(says::NOTHING_ASKED, Ink::Warn, false);
        };
        match inbox::answer_row(row, self.inbox_unread) {
            Reply::Open(panel) => Does::Open(panel),
            Reply::Say(why) => self.says(why, Ink::Warn, false),
            // The panel of an item asks, and never the key that opens it.
            Reply::Ask(_) => Does::Nothing,
        }
    }

    /// Takes the words of a prompt with no good end back, before what the field holds.
    fn takes_back(&mut self) -> Does {
        match self.prompts.take_back() {
            Some(words) => {
                self.text.put_before(&words);
                self.typing = true;
                Does::Redraw
            }
            None => Does::Nothing,
        }
    }

    /// A key while the person reads.
    fn reading(&mut self, key: Key, read: Timestamp, at_once: bool) -> Does {
        match key {
            // A key that came with others at once is one of a paste, and does nothing here.
            _ if at_once => {
                self.passes_over();
                Does::Redraw
            }
            Key::Char('w') | Key::Tab => match self.closed() {
                // Words that stand there can be read and taken out, also of a session that ended since.
                Some(why) if self.text.is_empty() && why != says::NOT_KNOWN_YET => {
                    self.says(why, Ink::Warn, false)
                }
                _ => {
                    self.typing = true;
                    Does::Redraw
                }
            },
            Key::Char('z') => self.interrupts(read),
            Key::Char('s') => self.stops(),
            Key::Char('a') => self.answers(),
            Key::Char('d') if self.prompts.put_away() => Does::Redraw,
            Key::Ctrl('t') => self.takes_back(),
            _ => Does::Nothing,
        }
    }

    /// Says of keys that did nothing that they were a paste.
    fn passes_over(&mut self) {
        // The reason of a refusal stays in sight.
        let refused = |note: &Note| note.stands && note.ink == Ink::Alarm;
        if self.pace.of_paste && !self.note.as_ref().is_some_and(refused) {
            self.says(says::PASTE_READ, Ink::Warn, false);
        }
    }

    /// A key while the person types.
    fn types(&mut self, key: Key, read: Timestamp, pasted: bool) -> Does {
        let width = self.width.get();
        let changed = match key {
            Key::Enter if pasted => {
                self.text.insert("\n");
                // What was said of the sending is not taken away by the rest of the paste.
                let Some(note) = &mut self.note else {
                    return self.says(says::PASTED, Ink::Dim, false);
                };
                if !self.pace.at_once && !note.said.ends_with(says::PASTED) {
                    note.said = format!("{} {}", note.said, says::PASTED);
                }
                return Does::Redraw;
            }
            // A paste may begin with a tab, and the letters after it would be commands of the conversation if
            // it left the field.
            Key::Tab => self.inserts("\t"),
            // The way out holds as soon as the paste is over.
            Key::Esc if self.pace.at_once => false,
            Key::Enter => {
                let does = self.send(read);
                self.began = matches!(does, Does::Send(_));
                return does;
            }
            Key::Esc => {
                self.typing = false;
                true
            }
            Key::Ctrl('c') => return Does::Quit,
            Key::PageUp | Key::PageDown => return Does::Reads(key),
            Key::Ctrl('t') => return self.takes_back(),
            Key::Up => self.text.go(false, width),
            Key::Down => self.text.go(true, width),
            key => self.text.edits(key).unwrap_or(false),
        };
        if changed { Does::Redraw } else { Does::Nothing }
    }

    /// Puts words where the cursor stands. Where they find no room, the field says so and takes none.
    fn inserts(&mut self, words: &str) -> bool {
        if !self.text.insert(words) {
            self.says(says::PASTE_TOO_LONG, Ink::Warn, false);
        }
        true
    }

    /// The rows of what became of a prompt.
    fn rows_of(&self, one: &Prompt, width: u16) -> Vec<Vec<Piece>> {
        let (said, ink) = match &one.stands {
            Stands::Sending => (says::SENDING.to_owned(), Ink::Dim),
            Stands::Sent if self.in_a_turn() => (says::SENT_IN_A_TURN.to_owned(), Ink::Dim),
            Stands::Sent => (says::SENT.to_owned(), Ink::Dim),
            Stands::TakenUp if self.is_over() => (says::TAKEN_UP_AND_ENDED.to_owned(), Ink::Warn),
            Stands::TakenUp => (says::TAKEN_UP.to_owned(), Ink::Dim),
            Stands::NotSent(why) => (says::not_sent(why), Ink::Alarm),
            Stands::NotKnown(why) => (says::not_known(why), Ink::Alarm),
            Stands::NeverSeen => (says::NEVER_SEEN.to_owned(), Ink::Warn),
        };
        let mut rows = sentence(&said, ink, width);
        rows.push(first_line(&one.text, width));
        rows
    }

    /// The rows of the item with which the session waits.
    fn rows_of_item(&self, width: u16) -> Vec<Vec<Piece>> {
        let Some(item) = self.asks.as_ref().and_then(|row| row.item.as_ref()) else {
            return Vec::new();
        };
        let is_question = question::is_one(item);
        let said = match item.kind {
            NeedsYouKind::Permission { .. } if !is_question => says::PERMISSION,
            NeedsYouKind::Permission { .. } | NeedsYouKind::Question {} => says::ASKS,
            _ => says::NEEDS,
        };
        let mut rows = sentence(said, Ink::Alarm, width);
        let asks = is_question.then(|| question::read(item)).flatten();
        match asks.as_ref().map(|asks| asks.questions.as_slice()) {
            Some([one, more @ ..]) => {
                if !more.is_empty() {
                    let said = question::says::several(more.len() + 1);
                    rows.extend(sentence(&said, Ink::Alarm, width));
                }
                rows.push(first_line(&one.text, width));
            }
            _ => {
                let question = item.said.as_ref().and_then(|said| said.question.as_ref());
                rows.extend(question.map(|question| first_line(&question.text, width)));
            }
        }
        if self.typing && holds_the_turn(&item.kind) {
            // A prompt answers nothing, so nobody writes the answer here.
            rows.extend(sentence(says::AFTER_THE_ANSWER, Ink::Warn, width));
        }
        rows
    }

    /// The rows of the text, at most `most`, or of why there is no field.
    fn rows_of_text(&self, width: u16, most: usize) -> Vec<Vec<Piece>> {
        if self.text.is_empty() && !self.typing {
            let (said, ink) = match self.closed() {
                Some(why) => (why, Ink::Dim),
                None => ("w writes to the session.", Ink::Dim),
            };
            let mut rows = sentence(said, ink, width);
            rows.truncate(most);
            return rows;
        }
        let within = width.saturating_sub(2);
        self.width.set(within);
        let (rows, above, below) = self.text.rows(within, most);
        let last = rows.len().saturating_sub(1);
        let lead = |at: usize| match at {
            0 if above > 0 => "^ ",
            at if at == last && below > 0 => "v ",
            0 => "> ",
            _ => "  ",
        };
        let row = |(at, row): (usize, text::Row)| {
            let mut pieces = vec![(lead(at).to_owned(), Ink::Strong), (row.before, Ink::Text)];
            if let Some(cursor) = row.cursor {
                let ink = if self.typing {
                    Ink::Selected
                } else {
                    Ink::Text
                };
                pieces.extend([(cursor, ink), (row.after, Ink::Text)]);
            }
            pieces
        };
        rows.into_iter().enumerate().map(row).collect()
    }

    /// What the keys do now.
    fn keys(&self) -> String {
        let mut keys: Vec<&str> = Vec::new();
        let back = self.prompts.gives_back();
        if self.typing {
            keys.extend([
                "enter sends",
                "ctrl+j a new line",
                "esc reads the conversation",
            ]);
        } else {
            if self.closed().is_none() {
                keys.push("w writes");
                if self.in_a_turn() {
                    keys.push("z interrupts the turn");
                }
                keys.push("s stops the session");
            }
            if self.asks.is_some() {
                keys.push("a answers");
            }
            if self.prompts.list().iter().any(Prompt::may_be_put_away) {
                keys.push("d puts the prompt away");
            }
        }
        if back {
            keys.push("ctrl+t takes the words back");
        }
        keys.join("  ")
    }
}

/// A sentence of Hive's as rows.
fn sentence(said: &str, ink: Ink, width: u16) -> Vec<Vec<Piece>> {
    let rows = wrap(&plain(said), width);
    rows.into_iter().map(|row| vec![(row, ink)]).collect()
}

/// The first line of a text behind the mark, on one row, with how many lines more it has.
fn first_line(text: &str, width: u16) -> Vec<Piece> {
    let mut lines = text.trim_end().split('\n');
    let first = plain(lines.next().unwrap_or_default());
    let more = lines.count();
    let more = match more {
        0 => String::new(),
        1 => " (1 line more)".to_owned(),
        more => format!(" ({more} lines more)"),
    };
    let taken = u16::try_from(MARK.len() + more.len()).unwrap_or(u16::MAX);
    let first = cut(&first, width.saturating_sub(taken));
    vec![(format!("{MARK}{first}"), Ink::Text), (more, Ink::Dim)]
}

impl Field for Chat {
    fn rows(&self, width: u16, most: u16) -> Vec<Vec<Piece>> {
        let most = usize::from(most);
        let mut keys: Vec<Vec<Piece>> = inbox::hints(&self.keys(), width)
            .into_iter()
            .map(|row| vec![(row, Ink::Dim)])
            .collect();
        // At least one row is the text's, and then the keys go before all others: they say how to leave.
        keys.truncate(most.saturating_sub(1));
        let left = most - keys.len();
        let mut note = self
            .note
            .as_ref()
            .map_or_else(Vec::new, |note| sentence(&note.said, note.ink, width));
        note.truncate(left.saturating_sub(1));
        let left = left - note.len();
        let mut item = self.rows_of_item(width);
        item.truncate(left.saturating_sub(1));
        let text = self.rows_of_text(width, left - item.len());
        let left = left - item.len() - text.len();
        // The prompts from the last sent up, as many as there is room for, whole.
        let mut before: Vec<Vec<Piece>> = Vec::new();
        for (at, one) in self.prompts.list().iter().enumerate().rev() {
            let rows = self.rows_of(one, width);
            // One row is kept for the word that there are more.
            let more = usize::from(at > 0);
            if before.len() + rows.len() + more > left {
                if before.len() < left {
                    let said = match at + 1 {
                        1 => "(1 prompt more stands here)".to_owned(),
                        more => format!("({more} prompts more stand here)"),
                    };
                    before.insert(0, vec![(cut(&said, width), Ink::Warn)]);
                }
                break;
            }
            before.splice(0..0, rows);
        }
        before
            .into_iter()
            .chain(item)
            .chain(text)
            .chain(note)
            .chain(keys)
            .collect()
    }

    fn typing(&self) -> bool {
        self.typing
    }

    fn on_key(&mut self, key: Key, read: Timestamp) -> Does {
        let pasted = self.pace.takes(key, read);
        if core::mem::take(&mut self.began) && self.pace.at_once {
            self.says(says::PASTE_BEGAN, Ink::Warn, true);
        }
        let noted = self.note.take_if(|note| !note.stands).is_some();
        let does = if self.typing {
            self.types(key, read, pasted)
        } else {
            self.reading(key, read, pasted)
        };
        match does {
            Does::Nothing if noted => Does::Redraw,
            does => does,
        }
    }

    fn is_pasted(&mut self, key: Key, read: Timestamp) -> bool {
        let pasted = self.pace.takes(key, read);
        let pasted = if key == Key::Esc {
            self.pace.at_once
        } else {
            pasted
        };
        if pasted {
            self.passes_over();
        }
        pasted
    }

    fn on_paste(&mut self, text: &str) -> Does {
        if self.closed().is_some_and(|why| why != says::NOT_KNOWN_YET) && self.text.is_empty() {
            return Does::Nothing;
        }
        // Whoever pastes over a conversation writes to it. Nothing is sent by that.
        self.typing = true;
        self.note = None;
        self.inserts(text);
        Does::Redraw
    }

    fn items(&mut self, items: &[TranscriptItem], page: bool) -> bool {
        self.prompts.looks_again();
        self.prompts.items(items, page)
    }

    fn state(&mut self, state: &State) -> bool {
        self.state = Some(state.clone());
        self.prompts.looks_again();
        self.prompts.over(self.is_over());
        true
    }

    fn hears(&mut self, page: &Page) -> bool {
        if let Some(held) = held_of(page, self.whose.session) {
            self.held = Some(held);
        }
        let own = self.whose.agent.is_none();
        // Hive raises an item after every turn that says that the session is done. The conversation shows
        // that, and the field for the next prompt is its answer.
        let kind = |row: &NeedsRow| {
            let kind = &row.item.as_ref()?.kind;
            let is_here = own && row.open && row.session == Some(self.whose.session);
            (is_here && !matches!(kind, NeedsYouKind::Done {})).then(|| kind.clone())
        };
        let waiting = page.needs_you.iter();
        let waiting = waiting.filter_map(|row| Some((row, kind(row)?)));
        // What the session waits for goes before what it does not, and else the order of the inbox stands.
        let asks = waiting.min_by_key(|(_, kind)| !holds_the_turn(kind));
        let asks = asks.map(|(row, _)| row.clone());
        self.inbox_unread = page.inbox_unread;
        // A read of the inbox that failed says nothing of the item.
        if page.inbox_unread || asks == self.asks {
            return false;
        }
        self.asks = asks;
        true
    }

    fn recorded(&mut self, what: &str, accepted: &Accepted) {
        let is = |(name, doing): &(String, Doing)| name == what && *doing == Doing::Prompt;
        if self.doing.as_ref().is_some_and(is) {
            self.prompts.recorded(accepted);
        }
    }

    fn reads(&mut self) -> Option<String> {
        self.prompts.reads(self.whose.session)
    }

    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        self.prompts.read(answer)
    }

    fn answered(&mut self, what: &str, answer: &Result<(), Undone>) {
        let Some((_, doing)) = self.doing.take_if(|(name, _)| name == what) else {
            return;
        };
        match doing {
            Doing::Prompt => {
                self.prompts.answered(answer);
                if self.text.is_empty()
                    && let Some((words, why)) = self.prompts.take_not_sent()
                {
                    self.text.put_before(&words);
                    self.says(says::not_sent(&why), Ink::Alarm, true);
                }
                self.prompts.over(self.is_over());
            }
            Doing::Interrupt => {
                match answer {
                    Ok(()) => self.says(says::INTERRUPTED, Ink::Dim, false),
                    Err(Undone::NotKnown(why)) => {
                        self.says(says::interrupt_not_known(why), Ink::Alarm, true)
                    }
                    Err(Undone::NotSent(why) | Undone::Refused(_, why) | Undone::Conflict(why)) => {
                        self.says(says::not_interrupted(why), Ink::Alarm, true)
                    }
                };
            }
        }
    }

    fn holds_words(&self) -> bool {
        let not_sent = |one: &Prompt| matches!(one.stands, Stands::NotSent(_));
        !self.text.is_blank() || self.prompts.list().iter().any(not_sent)
    }

    fn is_idle(&self) -> bool {
        self.text.is_blank() && self.prompts.list().is_empty() && self.doing.is_none()
    }
}

#[cfg(test)]
mod tests;
