//! The view of a conversation over the page of the cockpit.
//!
//! [`Conversation`] holds what the binary handed it ([`Came`]), and a test drives it with no socket
//! and no terminal. It draws itself with the pen of the cockpit ([`Conversation::draw`]).
//!
//! - **It opens at the end** and follows: a new line comes into sight by itself while the mark
//!   stands on the last row. Where the person moved the mark up, everything stays where it stands,
//!   whatever comes below or above, and the border below says how many items are new.
//! - **Older lines** are asked for where the mark goes up at the first row. They come above, and the
//!   mark stays on its item.
//! - **A long result** is folded to its first rows, with its true length. Enter opens it and closes
//!   it.
//! - **Nothing is left out in silence**: each of what is not shown has a row that says so
//!   ([`words`]), and where the daemon went, the view says that nothing new comes.
//! - **While nothing is written**, the row above the lower border says what the event log knows of the
//!   session: that it is in a turn, and which tool runs since when. It stands apart from the
//!   conversation and never scrolls with it.
//! - **A field of another block** stands under the text where the cockpit gave the view one
//!   ([`super::field`]). It takes half of the rows at most, so that the conversation stays in sight.
//! - **An item that comes again** takes the place of the one of its id, where that one stands.
//!
//! The text of a conversation is an agent's. It stands behind the mark of the inbox, a character
//! that hides or moves stands as its escape, and every row is as wide as the pen draws it
//! ([`crate::page::needs::set_in`]), so that no end of a line is out of sight.

use core::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::{SaidBy, TranscriptItem, TranscriptResetReason};
use hive_api::contract::views::SessionState;
use hive_core::time::Timestamp;

use super::field::{Does, Field};
use super::pages::{Piece as Read, Whose};
use super::words::{self, Calls, Said};
use crate::draw::colour::Ink;
use crate::draw::layout::{Area, cut_name, width_of, wrap};
use crate::draw::paint::{Pen, Piece};
use crate::extend::{Ask, Panel};
use crate::page::Page;
use crate::page::needs::{MARK, plain, set_in};
use crate::page::zone::Zone;
use crate::view::keys::{self, Command, Key};

/// The most items that the view keeps while it follows. The oldest leave it first, and are loaded
/// again as older lines are.
pub const ITEMS_HELD: usize = 2_000;

/// The items of a piece of the conversation that is loaded, or let go, at once.
pub const PIECE: usize = 50;

/// What comes to the view of a conversation.
pub enum Came {
    /// The end of the conversation, which takes the place of what the view held.
    End(Read),
    /// The lines before the cursor `before`, which the view asked for.
    Older {
        /// The cursor that was asked for.
        before: TranscriptCursor,
        /// The lines, or why there are none.
        read: Result<Read, String>,
    },
    /// Lines that the harness wrote.
    More {
        /// Their items.
        items: Vec<TranscriptItem>,
        /// How many are records of the harness's own.
        passed: u32,
        /// The cursor after the last of them.
        newer: Option<TranscriptCursor>,
        /// Whether they are items that are given again, which stand before that place: they came in
        /// a frame that leads no further.
        again: bool,
    },
    /// The conversation cannot be read now, as the daemon says it. What the view holds stands.
    Unread(String),
    /// It can be read again, and what the view holds still stands.
    Readable,
    /// What the view holds no longer stands. An [`Came::End`] follows.
    Changed(TranscriptResetReason),
    /// Nothing new comes, for this reason, until [`Came::Back`].
    Gone(String),
    /// The stream goes on.
    Back,
    /// What the event log knows of the session.
    State(State),
}

/// What the event log knows of the session of a conversation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    /// Its state, and since when it is in it. `None` for a worker inside the session, whose own
    /// state no event says.
    pub session: Option<(SessionState, Timestamp)>,
    /// The tool that runs, by the name that the harness gives it, and since when: the last one
    /// called of those that did not finish.
    pub tool: Option<(String, Timestamp)>,
    /// Whether the person started the session, and not Hive: nothing that Hive gives reaches it. `None` for
    /// a worker inside the session, and where the log does not say.
    pub by_hand: Option<bool>,
}

/// What a key asks of the cockpit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Turn {
    /// Nothing changed.
    Nothing,
    /// The view changed.
    Redraw,
    /// The lines before this cursor are to be loaded, and the view changed.
    Older(TranscriptCursor),
    /// The view closes.
    Close,
    /// The cockpit is left.
    Quit,
}

/// What a key does in the view and in its field ([`Conversation::press`]).
pub enum Pressed {
    /// What the view asks.
    Turn(Turn),
    /// The field asks for this call.
    Send(Ask),
    /// The field opens this panel over the conversation.
    Open(Box<dyn Panel>),
    /// The field does nothing, and says why.
    Say(String),
}

/// An item, and its rows as they were laid out last.
struct Entry {
    item: TranscriptItem,
    said: Said,
    when: String,
    /// The rows at a width, until the item is opened, closed or changed.
    laid: RefCell<Option<(u16, Rows)>>,
}

/// The rows of a block, which a frame shares with the item.
type Rows = Arc<Vec<Vec<Piece>>>;

impl Entry {
    /// The entry of an item among others: what stands on its rows is made as the calls are counted
    /// ([`Conversation::count_anew`]).
    fn uncounted(item: TranscriptItem) -> Self {
        Self {
            said: words::said(&item, &mut Calls::default()),
            when: String::new(),
            laid: RefCell::new(None),
            item,
        }
    }

    /// The start of its text that stands while it is folded, or `None` where it stands whole.
    fn folds(&self) -> Option<&str> {
        self.said.start()
    }

    /// Its rows at `width` columns: a line of Hive's that says when and who, the text behind the
    /// mark, and what is not shown.
    fn rows(&self, width: u16, open: bool) -> Rows {
        if let Some((at, rows)) = &*self.laid.borrow()
            && *at == width
        {
            return Arc::clone(rows);
        }
        let ink = match self.item.by {
            SaidBy::Person | SaidBy::Agent | SaidBy::Caller => Ink::Text,
            _ => Ink::Dim,
        };
        let lead = if self.item.by == SaidBy::Person {
            Ink::Good
        } else {
            Ink::Strong
        };
        // The time and who said it stand apart, on every row that they need.
        let time = format!("{}  ", self.when);
        let blanks = " ".repeat(usize::from(width_of(&time)));
        let mut rows = hive(&self.said.lead, lead, width.saturating_sub(width_of(&time)));
        for (at, row) in rows.iter_mut().enumerate() {
            let before = if at == 0 { &time } else { &blanks };
            row.insert(0, (before.clone(), Ink::Dim));
        }
        let start = self.folds().filter(|_| !open);
        if let Some(text) = start.or(self.said.text.as_deref()) {
            let mut lines = Vec::new();
            set_in(&mut lines, "", text, width, usize::MAX);
            rows.extend(lines.into_iter().map(|line| vec![(line, ink)]));
        }
        if start.is_some() {
            let said = format!("({}: enter opens it.)", self.said.start_says());
            rows.extend(hive(&said, Ink::Dim, width));
        }
        for note in &self.said.notes {
            rows.extend(hive(&format!("({note})"), Ink::Dim, width));
        }
        let rows = Arc::new(rows);
        self.laid.replace(Some((width, Arc::clone(&rows))));
        rows
    }
}

/// A sentence of Hive's as rows of `width` columns.
fn hive(said: &str, ink: Ink, width: u16) -> Vec<Vec<Piece>> {
    let rows = wrap(&plain(said), width);
    rows.into_iter().map(|row| vec![(row, ink)]).collect()
}

/// A piece of the conversation between two cursors.
struct Chunk {
    /// The cursor before its first line, or `None` where that is the first of the file.
    start: Option<TranscriptCursor>,
    /// The records of the harness's own among its lines.
    passed: u64,
    entries: Vec<Entry>,
}

/// A row that stays where it is while others come above and below: the row `row` of the item `id`,
/// or of the first row of all where `id` is `None`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Place {
    id: Option<String>,
    row: usize,
}

/// The view of the conversation of a session, or of an in-session worker of one.
pub struct Conversation {
    whose: Whose,
    title: String,
    zone: Zone,
    chunks: VecDeque<Chunk>,
    calls: Calls,
    /// The cursor after the last line held.
    newer: Option<TranscriptCursor>,
    unfinished: u64,
    /// Why there is nothing to read.
    unread: Option<String>,
    /// Why lines before the first are held back.
    held_back: Option<String>,
    /// Why what stood here before no longer does.
    changed: Option<TranscriptResetReason>,
    gone: Option<String>,
    /// Why older lines did not come.
    refused: Option<String>,
    /// Whether nothing came yet.
    waits: bool,
    /// The cursor before which older lines are asked for, until the answer comes.
    asks: Option<TranscriptCursor>,
    /// The items that were given again since, a frame each.
    late: Vec<Vec<TranscriptItem>>,
    state: Option<State>,
    /// The items that the person opened.
    opened: BTreeSet<String>,
    /// The ids of the items held.
    held: BTreeSet<String>,
    /// The marked row and the first row on the screen, or `None` where the view follows the end.
    at: Option<(Place, Place)>,
    /// The items that came below while the view did not follow.
    below: usize,
    /// The columns and the rows that the text had on the last frame.
    room: Cell<(u16, u16)>,
    /// The field of another block under the text.
    field: Option<Box<dyn Field>>,
}

/// The rows of the view at a width: each block with the item that it is of and its rows.
struct Laid {
    blocks: Vec<(Option<String>, Rows)>,
}

impl Laid {
    fn count(&self) -> usize {
        self.blocks.iter().map(|(_, rows)| rows.len()).sum()
    }

    /// The number of the row of `place`, the last of its item where the item has fewer rows now.
    fn row_of(&self, place: &Place) -> usize {
        let mut before = 0;
        for (id, rows) in &self.blocks {
            if place.id.is_some() && *id == place.id {
                return before + place.row.min(rows.len().saturating_sub(1));
            }
            before += rows.len();
        }
        place.row.min(before.saturating_sub(1))
    }

    /// The place of the row numbered `row`: of its item, or of the first rows of all where it is one of
    /// Hive's own before any item, or else of the item before it.
    fn place_of(&self, row: usize) -> Place {
        let mut before = 0;
        let mut item: Option<Place> = None;
        for (id, rows) in &self.blocks {
            if row < before + rows.len() {
                return match (id, item) {
                    (Some(id), _) => Place {
                        id: Some(id.clone()),
                        row: row - before,
                    },
                    (None, Some(item)) => item,
                    (None, None) => Place { id: None, row },
                };
            }
            if let Some(id) = id {
                item = Some(Place {
                    id: Some(id.clone()),
                    row: rows.len().saturating_sub(1),
                });
            }
            before += rows.len();
        }
        item.unwrap_or(Place { id: None, row })
    }

    /// The place of the row numbered `row`, and of the first item where the row stands before every
    /// item, so that it stays where it is when lines come above.
    fn item_of(&self, row: usize) -> Place {
        let place = self.place_of(row);
        if place.id.is_some() {
            return place;
        }
        let first = self.blocks.iter().find_map(|(id, _)| id.clone());
        Place { id: first, row: 0 }
    }
}

impl Conversation {
    /// The view of the conversation of `whose` under the name `title`, with its times in `zone`,
    /// before anything of it came.
    pub fn new(whose: Whose, title: &str, zone: Zone) -> Self {
        Self {
            whose,
            title: plain(title),
            zone,
            chunks: VecDeque::new(),
            calls: Calls::default(),
            newer: None,
            unfinished: 0,
            unread: None,
            held_back: None,
            changed: None,
            gone: None,
            refused: None,
            waits: true,
            asks: None,
            late: Vec::new(),
            state: None,
            opened: BTreeSet::new(),
            held: BTreeSet::new(),
            at: None,
            below: 0,
            room: Cell::new((76, 10)),
            field: None,
        }
    }

    /// The view with this field under its text.
    pub fn with_field(mut self, field: Option<Box<dyn Field>>) -> Self {
        self.field = field;
        self
    }

    /// Its field, for what the cockpit tells it.
    pub fn field(&mut self) -> Option<&mut Box<dyn Field>> {
        self.field.as_mut()
    }

    /// Whether the person types into its field, so that every key is a letter there.
    pub fn is_typing(&self) -> bool {
        self.field.as_ref().is_some_and(|field| field.typing())
    }

    /// Its field, which outlives it.
    pub fn into_field(self) -> Option<Box<dyn Field>> {
        self.field
    }

    /// What a key that was read at `read` does in the view and in its field.
    pub fn press(&mut self, key: Key, read: Timestamp) -> Pressed {
        // While the person reads, the keys of the view go before those of the field.
        let does = match &mut self.field {
            Some(field) if field.typing() || keys::command(key, false).is_none() => {
                field.on_key(key, read)
            }
            // The letters of a paste are no commands. Ctrl+C is no letter, and leaves whatever it came with.
            Some(field) => {
                let pasted = key != Key::Ctrl('c') && field.is_pasted(key, read);
                if pasted {
                    Does::Redraw
                } else {
                    Does::Reads(key)
                }
            }
            None => Does::Reads(key),
        };
        self.does(does)
    }

    /// What a paste does: the field takes it, and the view has nothing to do with it.
    pub fn paste(&mut self, text: &str) -> Pressed {
        let does = self.field.as_mut().map(|field| field.on_paste(text));
        self.does(does.unwrap_or(Does::Nothing))
    }

    /// What the field gave, for the cockpit.
    fn does(&mut self, does: Does) -> Pressed {
        match does {
            Does::Nothing => Pressed::Turn(Turn::Nothing),
            Does::Redraw => Pressed::Turn(Turn::Redraw),
            Does::Reads(key) => Pressed::Turn(self.on_key(key)),
            Does::Send(ask) => Pressed::Send(ask),
            Does::Open(panel) => Pressed::Open(panel),
            Does::Say(said) => Pressed::Say(said),
            Does::Quit => Pressed::Turn(Turn::Quit),
        }
    }

    /// Tells the field of the page under the view. Whether the field changed.
    pub fn hears(&mut self, page: &Page) -> bool {
        self.field.as_mut().is_some_and(|field| field.hears(page))
    }

    /// Tells the field of items.
    fn tells(&mut self, items: &[TranscriptItem], page: bool) {
        if let Some(field) = &mut self.field {
            field.items(items, page);
        }
    }

    /// Whose conversation it is.
    pub fn whose(&self) -> Whose {
        self.whose
    }

    /// Takes what came. Whether the view changed.
    pub fn take(&mut self, came: Came) -> bool {
        match came {
            Came::End(end) => self.end(end),
            Came::Older { before, read } => return self.older(&before, read),
            Came::More {
                items,
                passed,
                newer,
                again,
            } => {
                if again {
                    // The page that is asked for may be older than what comes here.
                    if self.asks.is_some() {
                        self.late.push(items.clone());
                    }
                    self.again(items);
                } else {
                    self.more(items, passed, newer);
                }
            }
            Came::Unread(says) => (self.unread, self.waits) = (Some(says), false),
            Came::Readable => self.unread = None,
            Came::Changed(reason) => {
                self.empty();
                self.changed = Some(reason);
                self.waits = true;
            }
            Came::Gone(why) => self.gone = Some(why),
            Came::Back => self.gone = None,
            Came::State(state) => {
                if self.state.as_ref() == Some(&state) {
                    return false;
                }
                if let Some(field) = &mut self.field {
                    field.state(&state);
                }
                self.state = Some(state);
            }
        }
        true
    }

    /// Lets go of every line.
    fn empty(&mut self) {
        self.chunks.clear();
        self.calls = Calls::default();
        self.held.clear();
        self.opened.clear();
        self.late.clear();
        (self.newer, self.unread, self.held_back) = (None, None, None);
        (self.changed, self.refused, self.gone) = (None, None, None);
        (self.unfinished, self.below, self.at) = (0, 0, None);
        (self.waits, self.asks) = (false, None);
    }

    /// The end of the conversation in the place of what was held.
    fn end(&mut self, end: Read) {
        let changed = self.changed;
        self.empty();
        self.changed = changed;
        self.unread = end.unread;
        self.refused = end.stopped;
        self.held_back = end.held_back;
        self.unfinished = end.unfinished;
        self.newer = end.newer;
        self.chunks.push_back(Chunk {
            start: end.older,
            passed: end.passed,
            entries: Vec::new(),
        });
        self.tells(&end.items, true);
        self.push(end.items);
    }

    /// Adds `items` to the last piece, but those that are held already ([`Self::fresh`]), and gives
    /// how many it added.
    fn push(&mut self, items: Vec<TranscriptItem>) -> usize {
        let mut before = self.last_at();
        let fresh = self.fresh(items);
        let count = fresh.len();
        for item in fresh {
            let entry = Entry {
                said: words::said(&item, &mut self.calls),
                when: when(&self.zone, before, item.at),
                laid: RefCell::new(None),
                item,
            };
            before = entry.item.at.or(before);
            if let Some(chunk) = self.chunks.back_mut() {
                chunk.entries.push(entry);
            }
        }
        count
    }

    /// The items of `items` that the view does not hold. One that it holds takes the place of the one
    /// of its id, where that one stands.
    fn fresh(&mut self, items: Vec<TranscriptItem>) -> Vec<TranscriptItem> {
        let mut fresh = Vec::new();
        let mut changed = false;
        for item in items {
            if self.held.insert(item.id.as_str().to_owned()) {
                fresh.push(item);
            } else {
                changed |= self.replace(item);
            }
        }
        if changed {
            self.count_anew();
        }
        fresh
    }

    /// Puts `item`, which is held, in the place of the one of its id. Whether that changed it.
    fn replace(&mut self, item: TranscriptItem) -> bool {
        let entries = self.chunks.iter_mut().flat_map(|chunk| &mut chunk.entries);
        match entries.rev().find(|entry| entry.item.id == item.id) {
            Some(entry) if entry.item != item => {
                entry.item = item;
                entry.laid.replace(None);
                true
            }
            _ => false,
        }
    }

    /// Items that are given again. One that is not held stands right after the one before it in the
    /// frame, where that one is held. Else it is among the lines that the view does not hold, and
    /// their page gives it.
    fn again(&mut self, items: Vec<TranscriptItem>) {
        let mut before: Option<String> = None;
        let mut changed = false;
        for item in items {
            let id = item.id.as_str().to_owned();
            if self.held.contains(&id) {
                changed |= self.replace(item);
            } else if before.is_some_and(|before| self.insert_after(&before, item)) {
                changed = true;
            } else {
                before = None;
                continue;
            }
            before = Some(id);
        }
        if changed {
            self.count_anew();
        }
    }

    /// Adds `item` right after the held item `before`. Whether that one is held.
    fn insert_after(&mut self, before: &str, item: TranscriptItem) -> bool {
        for chunk in self.chunks.iter_mut().rev() {
            let mut entries = chunk.entries.iter();
            if let Some(at) = entries.position(|entry| entry.item.id.as_str() == before) {
                self.held.insert(item.id.as_str().to_owned());
                chunk.entries.insert(at + 1, Entry::uncounted(item));
                return true;
            }
        }
        false
    }

    /// When the last item was that has a time.
    fn last_at(&self) -> Option<Timestamp> {
        let entries = self
            .chunks
            .iter()
            .rev()
            .flat_map(|chunk| chunk.entries.iter().rev());
        entries.filter_map(|entry| entry.item.at).next()
    }

    /// Lines that the harness wrote.
    fn more(&mut self, items: Vec<TranscriptItem>, passed: u32, newer: Option<TranscriptCursor>) {
        self.tells(&items, false);
        let full = self
            .chunks
            .back()
            .is_none_or(|chunk| chunk.entries.len() >= PIECE);
        if full {
            self.chunks.push_back(Chunk {
                start: self.newer.clone(),
                passed: 0,
                entries: Vec::new(),
            });
        }
        if let Some(chunk) = self.chunks.back_mut() {
            chunk.passed += u64::from(passed);
        }
        let count = self.push(items);
        (self.newer, self.unfinished, self.gone) = (newer.or(self.newer.take()), 0, None);
        if self.at.is_some() {
            self.below += count;
            return;
        }
        // Only a view that follows lets go of lines: none that the person looks at leaves.
        while self.held.len() > ITEMS_HELD && self.chunks.len() > 1 {
            for entry in self
                .chunks
                .pop_front()
                .into_iter()
                .flat_map(|chunk| chunk.entries)
            {
                self.held.remove(entry.item.id.as_str());
            }
        }
    }

    /// The lines before `before`, above those that are held. An answer to a question that no longer
    /// stands, as one asked before the transcript changed, is passed over.
    fn older(&mut self, before: &TranscriptCursor, read: Result<Read, String>) -> bool {
        if self.asks.as_ref() != Some(before) {
            return false;
        }
        self.asks = None;
        let late = std::mem::take(&mut self.late);
        if self.start() != Some(before) {
            // The view let go of lines since, so these would leave a gap.
            return true;
        }
        let read = match read {
            Ok(Read {
                unread: Some(why), ..
            }) => {
                self.refused = Some(why);
                return true;
            }
            Ok(read) => read,
            Err(why) => {
                self.refused = Some(why);
                return true;
            }
        };
        // A mark on the first row of all stays with the item under it, so that what comes above is
        // above.
        let (width, _) = self.room.get();
        let laid = self.laid(width);
        if let Some((mark, top)) = &mut self.at {
            for place in [mark, top] {
                if place.id.is_none() {
                    *place = laid.item_of(place.row);
                }
            }
        }
        // What is held came with this page or on the stream since, so it is no older.
        let mut fresh = read.items;
        fresh.retain(|item| self.held.insert(item.id.as_str().to_owned()));
        self.held_back = read.held_back;
        self.refused = read.stopped;
        self.chunks.push_front(Chunk {
            start: read.older,
            passed: read.passed,
            entries: fresh.into_iter().map(Entry::uncounted).collect(),
        });
        self.count_anew();
        for items in late {
            self.again(items);
        }
        true
    }

    /// Counts the calls from the first item held, and says the days anew, after items came above.
    fn count_anew(&mut self) {
        self.calls = Calls::default();
        let mut before = None;
        for entry in self.chunks.iter_mut().flat_map(|chunk| &mut chunk.entries) {
            let said = words::said(&entry.item, &mut self.calls);
            let when = when(&self.zone, before, entry.item.at);
            if said != entry.said || when != entry.when {
                entry.laid.replace(None);
            }
            (entry.said, entry.when) = (said, when);
            before = entry.item.at.or(before);
        }
    }

    /// The cursor before the first line held, or `None` where the daemon gives no line before it.
    fn start(&self) -> Option<&TranscriptCursor> {
        self.chunks.front()?.start.as_ref()
    }

    /// What a key does.
    pub fn on_key(&mut self, key: Key) -> Turn {
        let (width, height) = self.room.get();
        let laid = self.laid(width);
        let last = laid.count().saturating_sub(1);
        let (mark, _) = self.rows(&laid);
        let screen = usize::from(height).saturating_sub(1).max(1);
        match keys::command(key, false) {
            Some(Command::Quit) => Turn::Quit,
            Some(Command::Back) => Turn::Close,
            Some(Command::Up) => self.up(&laid, mark, 1),
            Some(Command::PageUp) => self.up(&laid, mark, screen),
            Some(Command::Top) => self.up(&laid, mark, usize::MAX),
            Some(Command::Down) => self.go(&laid, (mark + 1).min(last)),
            Some(Command::PageDown) => self.go(&laid, mark.saturating_add(screen).min(last)),
            Some(Command::Bottom) => self.go(&laid, last),
            Some(Command::Details) => self.fold(&laid, mark, None),
            Some(Command::Open) => self.fold(&laid, mark, Some(true)),
            Some(Command::Close) => self.fold(&laid, mark, Some(false)),
            _ => Turn::Nothing,
        }
    }

    /// Moves the mark up by `by` rows, and asks for older lines where it stands on the first row.
    fn up(&mut self, laid: &Laid, mark: usize, by: usize) -> Turn {
        let turn = self.go(laid, mark.saturating_sub(by));
        if mark > by || self.asks.is_some() {
            return turn;
        }
        let Some(start) = self.start().cloned() else {
            return turn;
        };
        (self.asks, self.refused) = (Some(start.clone()), None);
        Turn::Older(start)
    }

    /// Moves the mark to the row `to`. On the last row the view follows.
    fn go(&mut self, laid: &Laid, to: usize) -> Turn {
        let (mark, top) = self.rows(laid);
        if to + 1 >= laid.count() {
            let moved = self.at.take().is_some() || self.below > 0;
            self.below = 0;
            return if moved { Turn::Redraw } else { Turn::Nothing };
        }
        if to == mark && self.at.is_some() {
            return Turn::Nothing;
        }
        let height = usize::from(self.room.get().1).max(1);
        let top = top.min(to).max((to + 1).saturating_sub(height));
        self.at = Some((laid.place_of(to), laid.place_of(top)));
        Turn::Redraw
    }

    /// Opens or closes the item of the marked row, or does what it is not where `open` is not given.
    fn fold(&mut self, laid: &Laid, mark: usize, open: Option<bool>) -> Turn {
        let Some(id) = laid.place_of(mark).id else {
            return Turn::Nothing;
        };
        let entries = self.chunks.iter().flat_map(|chunk| &chunk.entries);
        let Some(entry) = entries
            .filter(|entry| entry.item.id.as_str() == id)
            .find(|entry| entry.folds().is_some())
        else {
            return Turn::Nothing;
        };
        let is = self.opened.contains(&id);
        let open = open.unwrap_or(!is);
        if open == is {
            return Turn::Nothing;
        }
        entry.laid.replace(None);
        if open {
            self.opened.insert(id.clone());
        } else {
            self.opened.remove(&id);
        }
        // The first row of the item comes under the mark, and the view stays there: a long text is
        // read from its start.
        let place = Place {
            id: Some(id),
            row: 0,
        };
        let top = self.at.take().map_or_else(|| place.clone(), |(_, top)| top);
        self.at = Some((place, top));
        Turn::Redraw
    }

    /// The marked row and the first row on the screen, by the room of the last frame.
    fn rows(&self, laid: &Laid) -> (usize, usize) {
        let count = laid.count();
        let height = usize::from(self.room.get().1).max(1);
        let most = count.saturating_sub(height);
        match &self.at {
            None => (count.saturating_sub(1), most),
            Some((mark, top)) => {
                let mark = laid.row_of(mark);
                let top = laid.row_of(top).min(most);
                (mark, top.min(mark).max((mark + 1).saturating_sub(height)))
            }
        }
    }

    /// The rows at `width` columns.
    fn laid(&self, width: u16) -> Laid {
        let mut blocks: Vec<(Option<String>, Rows)> = Vec::new();
        let hive = |said: &str, ink: Ink| (None, Arc::new(hive(said, ink, width)));
        if let Some(changed) = self.changed {
            blocks.push(hive(words::reset(changed), Ink::Warn));
        }
        if self.waits {
            // Where the daemon refuses it, nothing is on its way.
            blocks.push(match &self.gone {
                Some(gone) => hive(gone, Ink::Alarm),
                None => hive("The conversation is being loaded.", Ink::Dim),
            });
            return Laid { blocks };
        }
        if let Some(unread) = &self.unread {
            // It stands first where there is nothing else, and else at the end, where the eye is.
            if self.held.is_empty() {
                blocks.push(hive(unread, Ink::Warn));
                return Laid { blocks };
            }
        }
        match (self.start(), self.asks.is_some(), &self.refused) {
            (None, ..) => blocks.push(match &self.held_back {
                Some(held_back) => hive(held_back, Ink::Warn),
                None => hive("The transcript starts here.", Ink::Dim),
            }),
            (Some(_), true, _) => {
                blocks.push(hive("Older lines are being loaded.", Ink::Dim));
            }
            (Some(_), false, Some(why)) => {
                blocks.push(hive(&format!("Older lines did not come: {why}"), Ink::Warn));
            }
            (Some(_), false, None) => {
                blocks.push(hive(
                    "Older lines stand before these: go up from here to load them.",
                    Ink::Dim,
                ));
            }
        }
        if self.held.is_empty() {
            blocks.push(hive(
                "No line of the conversation stands here yet.",
                Ink::Dim,
            ));
        }
        for chunk in &self.chunks {
            if let Some(passed) = words::passed(chunk.passed) {
                blocks.push(hive(&passed, Ink::Dim));
            }
            for entry in &chunk.entries {
                let id = entry.item.id.as_str().to_owned();
                let rows = entry.rows(width, self.opened.contains(&id));
                blocks.push((Some(id), rows));
            }
        }
        if let Some(unfinished) = words::unfinished(self.unfinished) {
            blocks.push(hive(&unfinished, Ink::Dim));
        }
        if let Some(unread) = &self.unread {
            blocks.push(hive(unread, Ink::Warn));
        }
        Laid { blocks }
    }

    /// What stands above the lower border, apart from the conversation: that nothing new comes, or
    /// what the event log knows of the session.
    fn foot(&self, width: u16) -> Vec<Vec<Piece>> {
        if let Some(gone) = &self.gone {
            return hive(gone, Ink::Alarm, width);
        }
        let Some(state) = &self.state else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        if let Some((state, since)) = state.session {
            let since = self.zone.clock(since);
            let said = match state {
                SessionState::Starting => format!("The session starts since {since}."),
                SessionState::Running => format!("In a turn since {since}."),
                SessionState::Idle => format!("No turn runs since {since}."),
                SessionState::Waiting => format!("It waits for you since {since}."),
                SessionState::Compacting => format!("It shortens its context since {since}."),
                SessionState::Ended => format!("The session ended at {since}."),
                SessionState::Lost => format!("The session is lost since {since}."),
                SessionState::Other => {
                    "The session is in a state that this build does not know.".to_owned()
                }
            };
            rows.extend(hive(&said, Ink::Dim, width));
        }
        if let Some((tool, since)) = &state.tool {
            let said = format!("A tool runs since {}: ", self.zone.clock(*since));
            // Its name is a word of the harness, so it stands behind the mark.
            let room = width.saturating_sub(width_of(&said) + width_of(MARK));
            let name = cut_name(&plain(tool), room);
            rows.push(vec![(said, Ink::Dim), (format!("{MARK}{name}"), Ink::Text)]);
        }
        rows
    }

    /// Draws the view into `area`.
    pub fn draw(&self, pen: &mut Pen<'_>, area: Area) {
        let inner = area.width.saturating_sub(4);
        let last = area.y + area.height.saturating_sub(1);
        let foot = self.foot(inner);
        // A border above and below, the rows of the state, and those of the field.
        let within = area.height.saturating_sub(2);
        let typing = self.is_typing();
        let most = within / 2;
        let field = self.field.as_ref();
        let mut field = field.map_or_else(Vec::new, |field| field.rows(inner, most));
        field.truncate(usize::from(most));
        let rows_of = |rows: &Vec<Vec<Piece>>| u16::try_from(rows.len()).unwrap_or(u16::MAX);
        let rows_of_text = within
            .saturating_sub(rows_of(&foot))
            .saturating_sub(rows_of(&field));
        // The mark of a row takes two columns.
        let width = inner.saturating_sub(2);
        self.room.set((width, rows_of_text));
        let laid = self.laid(width);
        let (mark, top) = self.rows(&laid);
        pen.clear(area.x, area.y, area.width, area.height);
        let title = cut_name(&self.title, area.width.saturating_sub(24));
        pen.border(
            area.x,
            area.y,
            area.width,
            Some(&format!("CONVERSATION  {title}")),
        );
        for y in area.y + 1..last {
            pen.sides(y, &[area.x, area.x + area.width - 1]);
        }
        let below = match (self.at.is_some(), self.below) {
            (false, _) => "follows the end".to_owned(),
            (true, 0) => "stays here: G goes to the end".to_owned(),
            (true, 1) => "1 new item below: G goes to it".to_owned(),
            (true, new) => format!("{new} new items below: G goes to them"),
        };
        pen.border(area.x, last, area.width, Some(&below));
        let shown = laid
            .blocks
            .iter()
            .flat_map(|(_, rows)| rows.iter())
            .enumerate()
            .skip(top)
            .take(usize::from(rows_of_text));
        for (y, (at, row)) in (area.y + 1..).zip(shown) {
            // While the person types no key acts on a row, so none is marked.
            let chosen = at == mark && !typing;
            let lead = if chosen { "> " } else { "  " };
            let mut pieces = vec![(lead.to_owned(), Ink::Strong)];
            pieces.extend(row.iter().cloned());
            pen.line(area.x + 2, y, inner, &pieces);
            if chosen {
                pen.ink(area.x + 2, y, inner, Ink::Selected);
            }
        }
        for (y, row) in (area.y + 1 + rows_of_text..last).zip(foot.iter().chain(&field)) {
            pen.line(area.x + 2, y, inner, row);
        }
    }
}

/// When an item was, in `zone`: the time of day, with the day before it where that is not the day of the
/// item `before`.
fn when(zone: &Zone, before: Option<Timestamp>, at: Option<Timestamp>) -> String {
    match at {
        None => "at a time not stated".to_owned(),
        Some(at) if before.is_some_and(|before| zone.day(before) == zone.day(at)) => zone.clock(at),
        Some(at) => zone.head(at),
    }
}

#[cfg(test)]
mod tests;
