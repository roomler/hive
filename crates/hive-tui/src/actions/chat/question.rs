//! A question of the session, which its agent asked with a tool of the harness, and the panel that answers it.
//!
//! Hive raises it as a permission whose first option is the word `answer` ([`is_one`]), and takes the words of
//! the person for it. So the panel offers no plain yes: it shows each question with its choices, and what goes
//! to the session is one text for the whole call. A choice puts its label into that text, and the person may
//! write it instead. The other option leaves the question unanswered.
//!
//! The questions stand in the last line of the item's words, as the JSON of the call ([`read`]). They are words
//! of the agent: each line of them stands behind the mark that only Hive writes. Where that line does not read,
//! the words are shown as they are, and the person writes the answer.
//!
//! The answer is written as a prompt is: a paste that comes as keys is letters, its line feeds and tabs too, and
//! chooses nothing. What the person wrote stands there again where the panel was closed over it.
//!
//! As in every panel that moves its lines, no answer goes out before each line was in sight.

use std::cell::Cell;
use std::collections::BTreeSet;

use hive_api::contract::inbox::{AnswerRequest, InboxItemView};
use hive_core::event::EventId;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;
use serde_json::{Map, Value};

use super::Pace;
use super::text::Text;
use crate::actions::inbox;
use crate::draw::layout::wrap;
use crate::extend::{Panel, PanelStep, Sight};
use crate::page::Page;
use crate::page::needs::{NeedsRow, set_in};
use crate::view::keys::Key;

/// The word of the first option of a question, by which it is told from a permission.
const ANSWER: &str = "answer";

/// The keys of the choices, in their order over all questions. A choice after them is written.
const KEYS: &str = "123456789ABCDEFGHIJKLMOPQRSTUVWXYZ";

/// The rows of the answer that are in sight.
const ROWS: usize = 4;

/// The sentences of the panel, which the web UI says alike.
pub mod says {
    /// Its first line.
    pub const ASKS: &str = "The session asks you.";
    /// The call holds more than its questions.
    pub const MORE: &str =
        "The call holds more than its questions and their choices. This is all of it:";
    /// There is nothing to send.
    pub const EMPTY: &str = "The answer is empty: choose, or press w and write it.";
    /// The keys had not rested after a key that may have been a correction.
    pub const ANOTHER_KEY: &str =
        "Another key came, so nothing was sent. Enter sends the answer as it stands now.";
    /// An Enter came with a paste.
    pub const PASTED: &str = "That enter came with a paste, so it began a new line. Enter ends the writing once the keys rest.";
    /// An Enter came before what it confirms was in sight for a moment.
    pub const TOO_SOON: &str = "That enter came too soon and did nothing. Press it once more.";
    /// What the question leaves where it is not answered.
    pub const UNANSWERED: &str = "The question then goes unanswered, and the session is told so.";

    /// A call with several questions.
    pub fn several(count: usize) -> String {
        format!("It asks {count} questions in one call, and one text answers all of them.")
    }

    /// The daemon refused the answer.
    pub fn not_answered(why: &str) -> String {
        format!("Not answered. {why}")
    }
}

/// A choice of a question.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Choice {
    /// Its words, which are the answer where it is chosen.
    pub label: String,
    /// What the agent says of it.
    pub about: Option<String>,
}

/// A question.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    /// Its name in a word or two.
    pub header: Option<String>,
    /// The question.
    pub text: String,
    /// Its choices.
    pub choices: Vec<Choice>,
    /// Whether more than one may be chosen.
    pub several: bool,
}

/// The questions of a call.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asks {
    /// The questions, at least one.
    pub questions: Vec<Question>,
    /// Whether the call holds more than they say. Then its text is shown too.
    pub more: bool,
}

/// Whether `item` is a question that the person answers in words, and no permission.
pub fn is_one(item: &InboxItemView) -> bool {
    let first = item.said.as_ref().and_then(|said| said.options.first());
    let word = first.and_then(|option| option.text.as_ref());
    matches!(item.kind, NeedsYouKind::Permission { .. })
        && word.is_some_and(|word| !word.cut && word.text == ANSWER)
}

/// The members of an object of the call, and whether something of them is not shown.
struct Members<'a> {
    of: &'a Map<String, Value>,
    more: &'a Cell<bool>,
}

impl<'a> Members<'a> {
    /// The members of `value`, where it is an object. One with another name than `known` is more.
    fn of(value: &'a Value, known: &[&str], more: &'a Cell<bool>) -> Option<Self> {
        let of = value.as_object()?;
        let beside = of.keys().any(|name| !known.contains(&name.as_str()));
        more.set(more.get() || beside);
        Some(Self { of, more })
    }

    /// A member that is there. One of another type than `as_type` takes is more.
    fn get<T>(&self, name: &str, as_type: impl Fn(&'a Value) -> Option<T>) -> Option<T> {
        let value = self.of.get(name).filter(|value| !value.is_null())?;
        let read = as_type(value);
        self.more.set(self.more.get() || read.is_none());
        read
    }

    /// A text with words in it.
    fn text(&self, name: &str) -> Option<String> {
        let text = self.get(name, Value::as_str)?;
        (!text.trim().is_empty()).then(|| text.to_owned())
    }
}

/// The questions of an item, or `None` where its words do not read as such, as where the API cut them. Then
/// they are shown as they stand.
pub fn read(item: &InboxItemView) -> Option<Asks> {
    let words = item.said.as_ref()?.question.as_ref()?;
    let call: Value = serde_json::from_str(words.text.trim_end().lines().last()?).ok()?;
    let more = Cell::new(words.cut);
    let choice = |value| {
        let choice = Members::of(value, &["label", "description"], &more)?;
        Some(Choice {
            label: choice.text("label")?,
            about: choice.text("description"),
        })
    };
    let question = |value| {
        let known = ["question", "header", "options", "multiSelect"];
        let question = Members::of(value, &known, &more)?;
        let choices = match question.of.get("options") {
            None | Some(Value::Null) => Vec::new(),
            Some(choices) => (choices.as_array()?.iter())
                .map(choice)
                .collect::<Option<_>>()?,
        };
        Some(Question {
            header: question.text("header"),
            text: question.text("question")?,
            choices,
            several: question.get("multiSelect", Value::as_bool) == Some(true),
        })
    };
    let call = Members::of(&call, &["questions"], &more)?;
    let questions = call.of.get("questions")?.as_array()?;
    let questions = questions.iter().map(question).collect::<Option<Vec<_>>>()?;
    (!questions.is_empty()).then(|| Asks {
        questions,
        more: more.get(),
    })
}

/// What the keys do now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// They move the lines, choose, and send.
    Reads,
    /// They write the answer.
    Writes,
    /// Enter leaves the question unanswered.
    Leaves,
}

/// The panel that answers a question.
pub struct Asked {
    row: NeedsRow,
    named: String,
    asks: Option<Asks>,
    seen: Option<EventId>,
    /// Why the item takes no answer any more.
    over: Option<&'static str>,
    mode: Mode,
    text: Text,
    /// Whether the person wrote in the text, so that no choice may take its place.
    own: bool,
    /// The chosen choices, by the places of the question and of the choice.
    chosen: BTreeSet<(usize, usize)>,
    /// What the panel says of the last key or of the last call.
    held: Option<String>,
    /// Whether a key came before the keys had rested, which may have been a correction.
    doubted: bool,
    pace: Pace,
    /// When the key that comes now was read.
    read_at: Option<Timestamp>,
    /// Whether the last key was the Enter that ended the writing. It may be the first key of a paste.
    ended: bool,
    /// How many lines of the questions stand above the first one shown.
    above: usize,
    seen_to: Cell<(u16, usize, usize)>,
}

impl Asked {
    /// The panel of the question of `row`, which is `item`, under the name that the inbox gives it.
    pub fn of(
        row: &NeedsRow,
        item: &InboxItemView,
        named: String,
        over: Option<&'static str>,
    ) -> Self {
        let mut text = Text::default();
        // Words of an answer that failed, or that the person closed, are not written a second time.
        let sent = inbox::sent_to(&inbox::path(item, "answer"));
        let sent = sent.filter(|sent| !sent.trim().is_empty());
        let own = sent.is_some_and(|sent| text.insert(&sent));
        Self {
            row: row.clone(),
            named,
            asks: read(item),
            seen: item.answer.as_ref().map(|answer| answer.event),
            over,
            mode: Mode::Reads,
            text,
            own,
            chosen: BTreeSet::new(),
            held: None,
            doubted: false,
            pace: Pace::default(),
            read_at: None,
            ended: false,
            above: 0,
            seen_to: Cell::new((0, 0, 0)),
        }
    }

    /// The questions, or none where the words do not read as such.
    fn questions(&self) -> &[Question] {
        self.asks.as_ref().map_or(&[], |asks| &asks.questions)
    }

    /// The choices of all questions in their order, each with its places.
    fn choices(&self) -> impl Iterator<Item = ((usize, usize), &Choice)> {
        let questions = self.questions().iter().enumerate();
        questions.flat_map(|(at, question)| {
            let choices = question.choices.iter().enumerate();
            choices.map(move |(place, choice)| ((at, place), choice))
        })
    }

    /// The words of the item as they stand.
    fn words_as_they_stand(&self, lines: &mut Vec<String>, width: u16) {
        let said = self.row.item.as_ref().and_then(|item| item.said.as_ref());
        let Some(words) = said.and_then(|said| said.question.as_ref()) else {
            lines.extend(wrap(
                "Hive does not hold the words of this question. The session shows them.",
                width,
            ));
            return;
        };
        set_in(lines, "", &words.text, width, usize::MAX);
        if words.cut {
            lines.extend(wrap("The question goes on, and Hive does not hold the rest. The session shows it whole.", width));
        }
    }

    /// The questions and their choices, each line behind the mark of an agent's words. Where the call holds
    /// more than them, its words as they stand follow, so that nothing is left out unsaid.
    fn words(&self, width: u16) -> Vec<String> {
        let mut lines = Vec::new();
        let all = usize::MAX;
        let Some(Asks { questions, more }) = &self.asks else {
            self.words_as_they_stand(&mut lines, width);
            return lines;
        };
        let mut keys = KEYS.chars();
        for (at, question) in questions.iter().enumerate() {
            if at > 0 {
                lines.push(String::new());
            }
            let number = if questions.len() > 1 {
                format!("Question {}. ", at + 1)
            } else {
                String::new()
            };
            let kind = match (question.choices.is_empty(), question.several) {
                (true, _) => "It has no choices.",
                (false, true) => "More than one may be chosen.",
                (false, false) => "One may be chosen.",
            };
            lines.extend(wrap(&format!("{number}{kind}"), width));
            if let Some(header) = &question.header {
                set_in(&mut lines, "", header, width, all);
            }
            set_in(&mut lines, "", &question.text, width, all);
            for (place, choice) in question.choices.iter().enumerate() {
                let key = keys.next().unwrap_or(' ');
                let on = if self.chosen.contains(&(at, place)) {
                    "*"
                } else {
                    " "
                };
                set_in(
                    &mut lines,
                    &format!("{on}{key} "),
                    &choice.label,
                    width,
                    all,
                );
                if let Some(about) = &choice.about {
                    set_in(&mut lines, "     ", about, width, all);
                }
            }
        }
        if *more {
            lines.push(String::new());
            lines.extend(wrap(says::MORE, width));
            self.words_as_they_stand(&mut lines, width);
        }
        lines
    }

    /// The lines before the questions: what asks, the answer, and what the keys do.
    fn way(&self, width: u16) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(over) = self.over {
            lines.extend(wrap(over, width));
            lines.push("esc closes".to_owned());
            return lines;
        }
        lines.extend(wrap(says::ASKS, width));
        let count = self.questions().len();
        if count > 1 {
            lines.extend(wrap(&says::several(count), width));
        }
        let writes = self.mode == Mode::Writes;
        if writes || !self.text.is_empty() {
            lines.push("Your answer:".to_owned());
            // The cursor is a mark of a column of its own.
            let (rows, above, below) = self.text.rows(width.saturating_sub(3), ROWS);
            for row in rows {
                let cursor = row.cursor.filter(|_| writes);
                let cursor = cursor.map_or_else(
                    || row.after.clone(),
                    |on| format!("_{}{}", on.trim_end(), row.after),
                );
                lines.push(format!("> {}{cursor}", row.before));
            }
            if above + below > 0 {
                lines.push(format!("({} rows more of the answer)", above + below));
            }
        }
        if let Some(held) = &self.held {
            lines.extend(wrap(held, width));
        }
        let keys = match self.mode {
            Mode::Writes => "enter is done  ctrl+j a new line  the arrow up at the first row reads the question  esc closes and keeps your words".to_owned(),
            Mode::Leaves => {
                lines.extend(wrap(says::UNANSWERED, width));
                "enter leaves it unanswered  another key does not".to_owned()
            }
            Mode::Reads => {
                let last = KEYS.chars().zip(self.choices()).last();
                let choose = match last {
                    None => String::new(),
                    Some(('1', _)) => "1 chooses  ".to_owned(),
                    Some((last, _)) if last.is_ascii_digit() => format!("1-{last} chooses  "),
                    Some((last, _)) => format!("1-9 A-{last} chooses  "),
                };
                let sends = if self.text.is_blank() { "" } else { "enter sends the answer  " };
                format!("{sends}{choose}w writes  j k moves  N leaves it unanswered  esc closes")
            }
        };
        lines.extend(inbox::hints(&keys, width));
        lines
    }

    /// Whether each line of the questions was in sight at the size that the window has.
    fn is_read(&self) -> bool {
        let (width, _, seen) = self.seen_to.get();
        width > 0 && seen >= self.words(width).len()
    }

    fn moves_words(&mut self, down: bool) {
        let last = self.words(self.seen_to.get().0).len().saturating_sub(1);
        self.above = if down {
            (self.above + 1).min(last)
        } else {
            self.above.saturating_sub(1)
        };
    }

    /// Takes the choice of a key, or takes it back. Whether the key is one of a choice.
    fn chooses(&mut self, key: Key) -> bool {
        let Key::Char(letter) = key else {
            return false;
        };
        let found = KEYS
            .chars()
            .zip(self.choices())
            .find(|(key, _)| *key == letter);
        let Some((_, ((at, place), choice))) = found else {
            return false;
        };
        let label = choice.label.clone();
        let questions = self.questions();
        let several = questions.get(at).is_some_and(|one| one.several);
        if self.own {
            // The person wrote the text, so the words of the choice follow it and take nothing away.
            let gap = if self.text.is_blank() { "" } else { ", " };
            self.text.go_to_end();
            self.text.insert(&format!("{gap}{label}"));
            self.keeps();
            return true;
        }
        if !self.chosen.remove(&(at, place)) {
            if !several {
                self.chosen.retain(|(of, _)| *of != at);
            }
            self.chosen.insert((at, place));
        }
        let words = self.composed();
        self.text.take();
        self.text.insert(&words);
        true
    }

    /// The text of what is chosen: the labels, and before those of each question its name where the call has
    /// several.
    fn composed(&self) -> String {
        let questions = self.questions();
        let of = |(at, question): (usize, &Question)| {
            let labels: Vec<&str> = (question.choices.iter().enumerate())
                .filter(|(place, _)| self.chosen.contains(&(at, *place)))
                .map(|(_, choice)| choice.label.as_str())
                .collect();
            let labels = (!labels.is_empty()).then(|| labels.join(", "))?;
            let name = question.header.clone();
            let name = name.unwrap_or_else(|| format!("Question {}", at + 1));
            Some(if questions.len() > 1 {
                format!("{name}: {labels}")
            } else {
                labels
            })
        };
        let parts: Vec<String> = questions.iter().enumerate().filter_map(of).collect();
        parts.join("; ")
    }

    /// The call that answers, with these words or with the option that leaves the question.
    fn sends(&mut self, words: Option<String>) -> PanelStep {
        let Some(item) = &self.row.item else {
            return PanelStep::Stay;
        };
        let last = item.options.len().saturating_sub(1);
        let (what, choice) = match &words {
            Some(_) => (format!("answer to {}", self.named), 0),
            None => (format!("no answer to {}", self.named), last),
        };
        let path = inbox::path(item, "answer");
        if let Some(words) = &words {
            inbox::keeps(&path, words);
        }
        let body = AnswerRequest {
            choice: u32::try_from(choice).ok(),
            text: words,
            seen: self.seen,
        };
        PanelStep::Send(inbox::post(what, &path, serde_json::to_vec(&body)))
    }

    /// The person wrote in the text. A blank one is nobody's, and nothing of what was chosen before is in it.
    fn is_written(&mut self) {
        self.own = !self.text.is_blank();
        if !self.own {
            self.chosen.clear();
        }
        self.keeps();
    }

    /// Keeps the words of the person for the next panel of the item, since Esc closes this one unheard.
    fn keeps(&self) {
        if let Some(item) = &self.row.item {
            inbox::keeps(&inbox::path(item, "answer"), self.text.as_str());
        }
    }

    /// Whether this key came at once with the one before it, or soon after a paste.
    fn is_pasted(&mut self, key: Key) -> bool {
        let read = self.read_at.take();
        read.is_some_and(|read| self.pace.takes(key, read))
    }

    /// A key while the person writes the answer.
    fn writes(&mut self, key: Key, at_once: bool) -> PanelStep {
        let width = self.seen_to.get().0.saturating_sub(3);
        let before = self.text.as_str().len();
        match key {
            Key::Enter if at_once => {
                self.text.insert("\n");
                self.held = Some(says::PASTED.to_owned());
            }
            Key::Enter => {
                self.mode = Mode::Reads;
                self.ended = true;
                return PanelStep::Settle;
            }
            Key::Tab => {
                self.text.insert("\t");
            }
            Key::Up if !self.text.go(false, width) => self.moves_words(false),
            Key::Down if !self.text.go(true, width) => self.moves_words(true),
            Key::Up | Key::Down => {}
            _ => {
                self.text.edits(key);
            }
        }
        if self.text.as_str().len() != before {
            self.is_written();
        }
        PanelStep::Stay
    }
}

impl Panel for Asked {
    fn title(&self) -> String {
        format!("answer {}?", self.named)
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let mut lines = self.way(width);
        lines.push(String::new());
        lines.extend(self.words(width).into_iter().skip(self.above));
        lines
    }

    fn moves(&self) -> bool {
        true
    }

    fn drawn(&self, sight: Sight) -> bool {
        let (width, rows, seen) = self.seen_to.get();
        let seen = if (width, rows) == (sight.width, sight.rows) {
            seen
        } else {
            // The lines stand elsewhere at another size, so the reading begins again.
            0
        };
        let all = self.words(sight.width).len();
        let shown = sight.shown.saturating_sub(self.way(sight.width).len() + 1);
        let now = if self.above <= seen {
            seen.max(self.above + shown)
        } else {
            seen
        };
        self.seen_to.set((sight.width, sight.rows, now));
        seen < all && now >= all
    }

    fn hears(&mut self, page: &Page) -> bool {
        match inbox::stands(&self.row, page) {
            Ok(None) => false,
            Ok(Some(row)) => {
                let words = |row: &NeedsRow| row.item.as_ref().and_then(|item| item.said.clone());
                let same = words(row) == words(&self.row);
                self.row = row.clone();
                if !same {
                    // Other words are another question: what was chosen is not of it, and what the person
                    // wrote stays.
                    self.asks = row.item.as_deref().and_then(read);
                    self.chosen.clear();
                    if !self.own {
                        self.text.take();
                    }
                    self.above = 0;
                    self.seen_to.set((0, 0, 0));
                    self.mode = Mode::Reads;
                }
                !same
            }
            Err(why) => {
                self.over = Some(why);
                false
            }
        }
    }

    fn conflicts(&mut self, why: &str) {
        self.held = Some(says::not_answered(&crate::page::needs::plain(why)));
    }

    fn refused(&mut self, _: u16, why: &str) -> bool {
        self.conflicts(why);
        self.mode = Mode::Reads;
        true
    }

    fn read_at(&mut self, read: Timestamp) {
        self.read_at = Some(read);
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        let at_once = self.is_pasted(key);
        self.ended = false;
        if self.over.is_some() {
            return PanelStep::Stay;
        }
        self.held = None;
        let doubted = core::mem::take(&mut self.doubted);
        match self.mode {
            Mode::Writes => return self.writes(key, at_once),
            Mode::Leaves => {
                self.mode = Mode::Reads;
                if key == Key::Enter && !at_once {
                    return self.sends(None);
                }
            }
            Mode::Reads => match key {
                Key::Enter if self.text.is_blank() => self.held = Some(says::EMPTY.to_owned()),
                Key::Enter if !self.is_read() => self.held = Some(inbox::READ_ON.to_owned()),
                Key::Enter if doubted || at_once => {
                    self.held = Some(says::ANOTHER_KEY.to_owned());
                    return PanelStep::Settle;
                }
                Key::Enter => {
                    let words = self.text.as_str().trim().to_owned();
                    return self.sends(Some(words));
                }
                Key::Char('j') | Key::Down => self.moves_words(true),
                Key::Char('k') | Key::Up => self.moves_words(false),
                // A key of a paste chooses nothing, and begins nothing.
                _ if at_once => self.doubted = !self.text.is_blank(),
                Key::Char('w') | Key::Tab => self.mode = Mode::Writes,
                Key::Char('N') => {
                    self.mode = Mode::Leaves;
                    return PanelStep::Settle;
                }
                // Enter sends what stands there now, so the person sees it first.
                key if self.chooses(key) => return PanelStep::Settle,
                _ => {}
            },
        }
        PanelStep::Stay
    }

    fn passed(&mut self, key: Key) -> bool {
        let at_once = self.is_pasted(key);
        let ended = core::mem::take(&mut self.ended);
        if self.over.is_some() || matches!(key, Key::Up | Key::Down) {
            return false;
        }
        if at_once && ended {
            // The Enter that ended the writing was the first key of a paste, so it is a letter as well.
            self.mode = Mode::Writes;
            self.text.insert("\n");
        }
        match self.mode {
            // It answers and leaves nothing before the rest of the keys.
            Mode::Leaves | Mode::Reads if key == Key::Enter => {
                if !at_once {
                    self.held = Some(says::TOO_SOON.to_owned());
                }
                !at_once
            }
            Mode::Leaves => {
                self.mode = Mode::Reads;
                true
            }
            // Nothing that is written is lost without a word. The Enter that ends the writing sends nothing, so it
            // needs no rest either.
            Mode::Writes => {
                self.held = None;
                self.writes(key, at_once);
                true
            }
            Mode::Reads if matches!(key, Key::Char('j' | 'k')) => false,
            // The writing answers nothing, so it needs no rest: the words that a person types on with would be
            // lost, and a digit among them would choose.
            Mode::Reads if !at_once && matches!(key, Key::Char('w') | Key::Tab) => {
                self.mode = Mode::Writes;
                true
            }
            Mode::Reads => {
                if !at_once && self.chooses(key) {
                    return true;
                }
                let asks = !self.doubted && !self.text.is_blank();
                self.doubted |= asks;
                asks
            }
        }
    }

    fn on_paste(&mut self, text: &str) -> bool {
        if self.mode != Mode::Writes || self.over.is_some() {
            return false;
        }
        if !self.text.insert(text) {
            self.held = Some(super::says::PASTE_TOO_LONG.to_owned());
        }
        self.is_written();
        true
    }
}

#[cfg(test)]
mod tests;
