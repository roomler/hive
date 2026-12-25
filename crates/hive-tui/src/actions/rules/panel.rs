//! The declared standing rules as a panel of the cockpit: read to their end, and then confirmed as a
//! whole.
//!
//! The panel moves its lines itself ([`Panel::moves`]), so it holds back its question until each row of
//! them rested in sight at the width of now ([`Row`]). The question stands alone in the panel, which then
//! moves nothing: it is drawn whole or takes no key, and another width takes it back. Two keys confirm, `y` and then Enter, with a rest between
//! them, and a paste is neither. Any other key at the question goes back to the rules.
//!
//! What the person reads stands: where the daemon gives something else since, the panel says so and takes
//! no yes until they opened what stands now. A conflict opens that by itself, and sends nothing. So does a
//! refusal: the daemon gives a 422 for a sender that is not the person and for rules that nobody can confirm
//! by now, and the rules as they stand now tell the two apart.

use std::cell::{Cell, RefCell};

use serde_json::Value;

use super::{Line, Shown, Unsent, answered};
use crate::draw::layout::{first_of, most_start_of, wrap};
use crate::extend::{Ask, Panel, PanelStep, Sight};
use crate::load::Asked;
use crate::page::Page;
use crate::page::needs::plain;
use crate::view::keys::Key;

/// The route that gives the rules, `inbox.rules.declared`.
pub const DECLARED: &str = "/v1/inbox/rules/declared";

/// The route that confirms them, `inbox.rules.confirm`.
pub const CONFIRM: &str = "/v1/inbox/rules/confirm";

/// What the confirmation is called where its end is said.
pub const WHAT: &str = "the confirmation of the standing rules";

/// What is said once the daemon took it, in the words of the web UI.
pub const TAKEN: &str = "The standing rules are confirmed.";

/// The question. What a yes does is said by the rules, in their last lines. The question counts of it only the
/// folders that it takes out of what was confirmed ([`Shown::falls`]).
pub const QUESTION: &str = "Confirm the standing rules as a whole, as you read them? A yes does what you read at their end, under WHAT A YES DOES.";

/// What is said of a daemon that has no such route yet.
pub const NOT_YET: &str = "This daemon does not serve the confirmation of the standing rules yet, so no rule answers for you.";

/// What is said where the rules changed under the person.
pub const CHANGED: &str =
    "The rules, what was confirmed, or where a folder goes, changed since you opened this.";

/// What is said after a conflict.
pub const CONFLICT: &str = "Nothing was confirmed: the rules, what was confirmed, or where a folder goes, changed since you read them.";

/// What is said beside it where the rules that are open are those of now.
const NOW: &str = "This is how they stand now.";

/// What is said after a refusal where nobody can confirm the rules by now.
pub const NO_MORE: &str = "Nothing was confirmed: the rules cannot be confirmed any more as they stand now. They stand below, with the reason.";

/// What is said after a refusal where they can be, beside the words of the daemon.
pub const PERSON: &str =
    "Only you confirm the standing rules, from a terminal of your own that no agent runs in.";

/// The key that leaves the panel, and what it does.
const LEAVE: &str = "esc  leave";

/// The mark before a text of a file, and the one before each row that goes on with it, as the command line
/// writes them. So one long text is told from two that stand under each other.
const BAR: &str = "| ";
const ON: &str = ": ";

/// How far a row of the list was read. A row counts once it rested on the screen, which is where the cockpit
/// passed over every key for as long as the keys rest (`crate::cockpit::SETTLE_MS`). So no key that is
/// held down reads anything to its end, neither one that moves by a page nor one that moves by a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    /// It was not in sight, or left it before it rested.
    Unseen,
    /// It is in sight, and no rest began since it came.
    Shown,
    /// It is in sight, and the keys rest. The next key that the panel takes comes after that.
    Resting,
    /// It rested in sight.
    Read,
}

/// Which rows of the list were in sight, at one width.
#[derive(Default)]
struct Read {
    width: u16,
    /// How many rows of the list the last frame had room for.
    room: usize,
    /// How far each row was read.
    seen: Vec<Row>,
}

impl Read {
    /// How many rows a page goes on. It keeps one row of the page before it.
    fn page(&self) -> usize {
        self.room.saturating_sub(1).max(1)
    }
}

/// How the last confirmation ended, where nothing was confirmed and the panel says so.
enum Ended {
    /// The rules, or what was confirmed, changed.
    Conflict,
    /// The daemon refused it with this status, and says this.
    Refused(u16, String),
}

/// What the panel holds of the rules.
enum Held {
    /// No answer came yet.
    Nothing,
    /// There are none to show, as this says.
    Not(String),
    /// The person reads these.
    Open(Shown),
}

/// The panel.
pub struct Rules {
    held: Held,
    /// What the daemon gave since, where it is something else than what is open.
    newer: Option<Shown>,
    /// Whether the route is to be read.
    wants: bool,
    /// Whether an answer of it is under way. Another read would drop that answer, so a page that changes
    /// faster than the answers come would show none.
    waits: bool,
    /// Whether the page changed meanwhile, so that the route is read again once that answer came.
    again: bool,
    /// How the last confirmation ended where it did nothing. The next answer is opened by itself then.
    ended: Option<Ended>,
    /// The first row of the list that is drawn.
    top: usize,
    read: RefCell<Read>,
    /// Whether the question stands. The drawing takes it back at another width.
    asks: Cell<bool>,
    /// Whether the confirmation is under way.
    sent: bool,
}

impl Rules {
    /// The panel before it read anything.
    pub fn new() -> Self {
        Self {
            held: Held::Nothing,
            newer: None,
            wants: true,
            waits: false,
            again: false,
            ended: None,
            top: 0,
            read: RefCell::default(),
            asks: Cell::new(false),
            sent: false,
        }
    }

    /// Opens `shown` at its first row, of which nothing was read.
    fn opens(&mut self, shown: Shown) {
        self.held = Held::Open(shown);
        self.newer = None;
        self.top = 0;
        // The room of the last frame stays known, so a list that fits on one names the key that asks at once.
        self.read.get_mut().seen.clear();
        self.asks.set(false);
    }

    /// Every row of the list at `width`.
    fn rows(&self, width: u16) -> Vec<String> {
        let Held::Open(shown) = &self.held else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for line in &shown.lines {
            match line {
                Line::Gap => rows.push(String::new()),
                Line::Says(words) => rows.extend(wrap(words, width)),
                Line::Words(words) => rows.extend(marked(words, width)),
            }
        }
        rows
    }

    /// Whether each row rested in sight, or rests there now.
    fn whole(&self) -> bool {
        let read = self.read.borrow();
        !read.seen.is_empty()
            && (read.seen.iter()).all(|row| matches!(row, Row::Resting | Row::Read))
    }

    /// Whether each row will have rested once those do that the frame of now has room for, by the one before
    /// it. So the last page names the key that asks as it stands there, and not at the next frame alone.
    fn completes(&self) -> bool {
        let read = self.read.borrow();
        let sight = self.top..self.top + read.room;
        let mut rows = read.seen.iter().enumerate();
        !read.seen.is_empty()
            && rows.all(|(at, row)| matches!(row, Row::Resting | Row::Read) || sight.contains(&at))
    }

    /// The yes did nothing. What was read before counts no more, also where the next look fails, and what
    /// came while the yes was under way is no longer what stands.
    fn ends(&mut self, ended: Ended) {
        self.sent = false;
        self.ended = Some(ended);
        self.held = Held::Nothing;
        self.newer = None;
        self.wants = true;
    }

    /// What became of the last yes, over the rules of now where they were read.
    fn became(&self) -> Option<String> {
        let now = match &self.held {
            Held::Open(shown) if self.newer.is_none() => Some(shown),
            _ => None,
        };
        Some(match (self.ended.as_ref()?, now) {
            (Ended::Conflict, None) => CONFLICT.to_owned(),
            (Ended::Conflict, Some(_)) => format!("{CONFLICT} {NOW}"),
            (Ended::Refused(..), Some(shown)) if shown.command == Err(Unsent::Refused) => {
                NO_MORE.to_owned()
            }
            // Every other refusal says nothing of who sends.
            (Ended::Refused(422, why), Some(_)) => {
                format!("Nothing was confirmed. {why}. {PERSON}")
            }
            (Ended::Refused(_, why), _) => format!("Nothing was confirmed. {why}."),
        })
    }

    /// Whether `y` asks the question now.
    fn takes(&self) -> bool {
        matches!(&self.held, Held::Open(shown) if shown.command.is_ok())
            && self.newer.is_none()
            && self.whole()
    }

    /// What stands over the list: what became of a yes, what the keys do, or why none confirms.
    fn head(&self, width: u16) -> Vec<String> {
        let mut head = Vec::new();
        if let Some(became) = self.became() {
            head.extend(wrap(&became, width));
        }
        let (says, keys): (String, &[&str]) = match &self.held {
            Held::Nothing => ("The rules are being read.".to_owned(), &[LEAVE]),
            Held::Not(why) => (why.clone(), &[LEAVE]),
            Held::Open(_) if self.newer.is_some() => {
                (CHANGED.to_owned(), &["r  read them as they are now", LEAVE])
            }
            Held::Open(shown) => match &shown.command {
                Err(why) => (why.sentence(), &["j k  move", LEAVE]),
                Ok(_) if self.whole() || self.completes() => {
                    (String::new(), &["y  confirm them all", LEAVE])
                }
                Ok(_) => (
                    "A yes waits until you have seen all of it.".to_owned(),
                    &["j k  read on", LEAVE],
                ),
            },
        };
        head.extend(wrap(&says, width));
        head.extend(hints(keys, width));
        head.push(String::new());
        head
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::new()
    }
}

/// The rows of a text of a file, each behind its mark. A row ends where the width does on every terminal,
/// since the cockpit takes no key for a row that one of them may cut ([`most_start_of`]). Nothing of the
/// text is left out between two, so the rows give the text back.
fn marked(words: &str, width: u16) -> Vec<String> {
    let room = width.saturating_sub(2).max(1);
    let (mut rows, mut rest, mut mark) = (Vec::new(), words, BAR);
    loop {
        let row = most_start_of(rest, room).len().max(first_of(rest).len());
        rows.push(format!("{mark}{}", &rest[..row]));
        rest = &rest[row..];
        mark = ON;
        if rest.is_empty() {
            return rows;
        }
    }
}

/// The keys and what each does, beside each other where they fit and else one under the other.
fn hints(keys: &[&str], width: u16) -> Vec<String> {
    let beside = keys.join("    ");
    if beside.len() <= usize::from(width) {
        return vec![beside];
    }
    keys.iter().flat_map(|key| wrap(key, width)).collect()
}

/// What an answer of the route holds, or why there is nothing to show.
fn held_by(answer: Result<Vec<u8>, Asked>) -> Result<Shown, String> {
    let body = answer.map_err(|asked| match asked {
        // A daemon of a revision before the route knows no such path.
        Asked::Refused {
            status: 501 | 404, ..
        } => NOT_YET.to_owned(),
        asked => format!("The rules were not read: {}.", crate::cockpit::why(&asked)),
    })?;
    let body: Option<Value> = serde_json::from_slice(&body).ok();
    (body.and_then(|body| answered(&body)))
        .ok_or_else(|| "The answer of the daemon does not read.".to_owned())
}

impl Panel for Rules {
    fn title(&self) -> String {
        "the standing rules that your files declare".to_owned()
    }

    fn lines(&self, width: u16) -> Vec<String> {
        if self.sent {
            let mut lines = wrap("The confirmation is on its way.", width);
            lines.extend(hints(&["esc  leave it to end by itself"], width));
            return lines;
        }
        if self.read.borrow().width != width {
            self.asks.set(false);
        }
        if self.asks.get() {
            let mut lines = wrap(QUESTION, width);
            if let Held::Open(Shown {
                falls: Some(falls), ..
            }) = &self.held
            {
                lines.extend(wrap(falls, width));
            }
            lines.push(String::new());
            lines.extend(hints(
                &["enter  confirm them", "any other key  back"],
                width,
            ));
            return lines;
        }
        let rows = self.rows(width);
        let mut read = self.read.borrow_mut();
        if read.width != width || read.seen.len() != rows.len() {
            // Another width breaks the texts at other places, so they are read anew.
            read.width = width;
            read.seen = vec![Row::Unseen; rows.len()];
        }
        drop(read);
        let mut lines = self.head(width);
        lines.extend(rows.into_iter().skip(self.top));
        lines
    }

    fn moves(&self) -> bool {
        !self.asks.get() && !self.sent
    }

    fn drawn(&self, sight: Sight) -> bool {
        if !self.moves() {
            return false;
        }
        let head = self.head(sight.width).len();
        let mut read = self.read.borrow_mut();
        if read.width != sight.width {
            return false;
        }
        read.room = sight.rows.saturating_sub(head);
        let shown = sight.shown.saturating_sub(head);
        let sight = self.top..self.top + shown;
        let page = read.page();
        let mut new = 0;
        for (at, row) in read.seen.iter_mut().enumerate() {
            match *row {
                Row::Read => {}
                Row::Unseen if sight.contains(&at) => {
                    new += 1;
                    *row = Row::Shown;
                }
                _ if sight.contains(&at) => {}
                _ => *row = Row::Unseen,
            }
        }
        // A step brings one row, and the steps go on until those that did not rest are a page. All of them are
        // in sight then still.
        let fresh = read.seen.iter().filter(|row| **row == Row::Shown).count();
        let rests = new > 1 || fresh >= page || (fresh > 0 && !read.seen.contains(&Row::Unseen));
        if rests {
            let shown = read.seen.iter_mut().filter(|row| **row == Row::Shown);
            shown.for_each(|row| *row = Row::Resting);
        }
        rests
    }

    fn hears(&mut self, _: &Page) -> bool {
        self.wants = !self.sent && !self.waits;
        self.again |= self.waits;
        false
    }

    fn reads(&mut self) -> Option<String> {
        let wants = core::mem::take(&mut self.wants);
        self.waits |= wants;
        wants.then(|| DECLARED.to_owned())
    }

    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        self.waits = false;
        self.wants |= core::mem::take(&mut self.again);
        match (held_by(answer), &self.held) {
            // What stands is what the person reads, and nothing is swapped under their eyes.
            (Ok(now), Held::Open(open)) => {
                self.newer = (now != *open).then_some(now);
                self.newer.is_some() && self.asks.replace(false)
            }
            (Ok(now), _) => {
                self.opens(now);
                true
            }
            // What was read stands, since only the look failed.
            (Err(_), Held::Open(_)) => false,
            (Err(why), _) => {
                self.held = Held::Not(why);
                true
            }
        }
    }

    fn conflicts(&mut self, _: &str) {
        self.ends(Ended::Conflict);
    }

    fn refused(&mut self, status: u16, why: &str) -> bool {
        self.ends(Ended::Refused(status, plain(why)));
        true
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        // The keys rested before this one came, and so did what is in sight.
        let resting = |row: &&mut Row| **row == Row::Resting;
        (self.read.get_mut().seen.iter_mut().filter(resting)).for_each(|row| *row = Row::Read);
        if self.asks.replace(false) {
            let body = match &self.held {
                Held::Open(shown) if key == Key::Enter => shown.command.as_ref().ok(),
                _ => None,
            };
            let Some(body) = body.and_then(|command| serde_json::to_vec(command).ok()) else {
                return PanelStep::Settle;
            };
            self.sent = true;
            self.ended = None;
            return PanelStep::Send(Ask {
                what: WHAT.to_owned(),
                method: "POST",
                target: CONFIRM.to_owned(),
                body,
            });
        }
        if key == Key::Char('y') && self.takes() {
            self.asks.set(true);
            return PanelStep::Settle;
        }
        if key == Key::Char('r')
            && let Some(newer) = self.newer.take()
        {
            self.opens(newer);
            return PanelStep::Settle;
        }
        let (last, page) = {
            let read = self.read.borrow();
            // The last page ends with the last row.
            (
                read.seen.len().saturating_sub(read.room.max(1)),
                read.page(),
            )
        };
        self.top = match key {
            Key::Char('j') | Key::Down => self.top.saturating_add(1),
            Key::Char('k') | Key::Up => self.top.saturating_sub(1),
            Key::Space | Key::PageDown => self.top.saturating_add(page),
            Key::PageUp => self.top.saturating_sub(page),
            Key::Home => 0,
            Key::End => last,
            _ => self.top,
        }
        .min(last);
        PanelStep::Stay
    }

    fn taken(&self) -> Option<&'static str> {
        Some(TAKEN)
    }

    fn passed(&mut self, key: Key) -> bool {
        // A key that came too soon to the question takes it back. An Enter alone leaves it.
        key != Key::Enter && self.asks.replace(false)
    }
}

#[cfg(test)]
mod tests;
