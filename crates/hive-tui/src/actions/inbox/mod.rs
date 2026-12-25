//! The answer to an item of the inbox, and putting it aside, on the marked row.
//!
//! - `a` opens the item with its words ([`Answer`]): the number of an option chooses it, and `w`
//!   takes the person's own words instead. Enter then sends what was chosen, and asks once more
//!   before it sends words. The answer names the answer in force that the page showed (`seen`), so
//!   one that was written since is refused, and never overwritten unread.
//! - `d` puts the item aside for a time ([`Aside`]), which its number chooses and Enter confirms:
//!   it stays open, and stands at the end of the list until then.
//!
//! No single key sends anything, and a key that a panel does not name closes it, so a word typed
//! into the wrong window answers nothing. After a choice by one digit, and after the person's own
//! words, the panel takes no key until the keys rest ([`PanelStep::Settle`]), so the rest of a
//! paste does not confirm them. A paste goes into the field of the person's words and nowhere else.
//!
//! Nobody allows a call that they were not shown. What of the words is not shown is said before the
//! keys, and a permission of which any part is missing, or cut by the API, what follows an option
//! included, offers its refusal alone: its yes is given in the session itself ([`Offer`]). A
//! permission takes no words of the person, since words alone grant nothing there. The panel shows
//! every line that the API gives. Where the window does not hold all of the words, no answer is
//! taken but the refusal of a permission until every line was in sight, which begins again as the
//! window changes its size ([`Answer::is_read`]), and the keys then rest from the frame of the last line
//! on, so none that was typed ahead of it answers. Another item, and other words of the same, open a
//! panel of their own.
//!
//! A panel that is open follows its item ([`Stands`]). Where the item was answered meanwhile, or is
//! in the inbox no more, the panel says so and takes no answer. A read of the inbox that failed
//! says nothing of the item, so it closes nothing and loses no word that was typed. An item that no
//! longer waits as the panel opens says so too, and offers nothing ([`over`]).
//!
//! An item that only its own terminal answers, one that this build does not read, a permission with
//! an option that Hive does not know, and a session that waits and that no item names, say so, with
//! the exact command that attaches where the API knows one ([`Elsewhere`]).
//!
//! The words of an item are drawn as the row writes them, each line behind a mark that only Hive
//! writes ([`crate::page::needs`]). What the person types is shown the same way.

use core::ops::ControlFlow;
use std::cell::{Cell, RefCell};

use hive_api::contract::inbox::{
    AnswerRequest, DeferRequest, InboxItemView, ItemState, WayView, Words,
};
use hive_core::event::EventId;
use hive_core::needs::NeedsYouKind;
use hive_core::time::{Duration, Timestamp};

use super::chat::question;
use crate::draw::layout::{graphemes, most_end_of, most_width_of, wrap};
use crate::extend::{Ask, Panel, PanelStep, Reply, Sight};
use crate::page::needs::{ELSEWHERE, NeedsRow, attach, noted, plain};
use crate::page::{Need, Page};
use crate::view::Selected;
use crate::view::keys::Key;

/// The times for which an item is put aside, each with its key, its words and its minutes.
const TIMES: [(char, &str, u64); 4] = [
    ('1', "30 minutes", 30),
    ('2', "2 hours", 2 * 60),
    ('3', "8 hours", 8 * 60),
    ('4', "a day", 24 * 60),
];

/// What a key says on a row that nothing asks of the person.
pub const NOTHING_ASKED: &str = "The marked row has no item of the inbox.";

/// The words of the two options of a permission, as Hive raises it (`PERMISSION_OPTIONS` of
/// `hive-orch`). An option is told by them: a permission whose call Hive does not hold is raised with
/// the refusal alone, which then stands first. A place says one thing alone, and never a yes: where
/// its words are missing, the last option refuses ([`refuses`]).
const ALLOW: &str = "allow";
const DENY: &str = "deny";

/// What stands before the keys of a permission that cannot be given here.
pub const REFUSAL_ALONE: &str = "Not all of what this permission asks is shown here, so it cannot be allowed here. It is allowed in the session itself.";

/// What follows it where the words of the refusal are missing.
pub const BY_PLACE: &str =
    "The words of its refusal are missing too: it is the last option, where Hive puts it.";

/// What stands there where no option is known to refuse.
pub const NO_REFUSAL: &str = "Not all of what this permission asks is shown here, and no option is known to refuse it. It is allowed or refused in the terminal of its session.";

/// What stands in the place of the keys where the person's words are a number alone, which reads as an
/// option.
pub const A_NUMBER: &str =
    "a number alone reads as an option: esc closes, then press it, or say it in more words";

/// What stands in the place of the keys where an answer came before all of the words were in sight.
pub const READ_ON: &str = "read the words first: j or down goes on to the last line, k or up back";

/// The same where the person types words, into which j and k go.
pub const READ_ON_TYPING: &str =
    "read the words first: the arrow down goes on to the last line, up goes back";

/// What a panel says of an item that was answered since it was opened.
pub const ANSWERED: &str = "This item was answered while it was open here. Close it, and open it again to see how it stands.";

/// What the panel says where another key came before the keys had rested, so that the choice may be one
/// that the person was about to correct.
pub const TAKEN_BACK: &str = "another key came, so nothing is chosen now: choose again";

/// The same of the person's own words, which stand in their field again.
pub const WORDS_BACK: &str = "another key came, so nothing is sent: enter is done with the words";

/// What a panel says of an item whose answer in force went since it was opened.
pub const CHANGED: &str =
    "This item changed while it was open here. Close it, and open it again to see how it stands.";

/// What a panel says of an item that this build does not read any more.
pub const UNREAD: &str = "This item changed while it was open here, and this build does not read it now, so it takes no answer here.";

/// What a panel says of an item that left the inbox since it was opened.
pub const GONE: &str =
    "This item is in the inbox no more: it was answered, was withdrawn or has expired.";

/// What stands in the place of the keys of a panel whose item takes no answer any more.
const CLOSES: &str = "esc closes";

thread_local! {
    /// The words of the person that were sent last, with the path that they went to. The panel closes
    /// with its call, so words of a call that failed or was refused stand here for the next panel of
    /// their item. The cockpit hands every key on one thread.
    static SENT: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// The words that the person last sent to the command at `path`.
pub(super) fn sent_to(path: &str) -> Option<String> {
    SENT.with_borrow(|sent| {
        let (to, words) = sent.as_ref()?;
        (to == path).then(|| words.clone())
    })
}

/// Keeps the words that go to the command at `path`, for the next panel of its item.
pub(super) fn keeps(path: &str, words: &str) {
    SENT.set(Some((path.to_owned(), words.to_owned())));
}

/// What an item offers to the person here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offer {
    /// The numbers of the options, from 1.
    pub numbers: Vec<usize>,
    /// Whether the person may answer in words, which a permission does not take.
    pub words: bool,
    /// What is said before the keys where the yes of a permission was taken away, since a part of it is
    /// not shown.
    pub withheld: Option<String>,
    /// Whether a number alone reads as one of its options.
    pub numbered: bool,
    /// The number of the refusal of a permission, which may be given before the words were read.
    pub refusal: Option<usize>,
}

impl Offer {
    /// What `item` offers. A permission of which any part is missing, or cut by the API, offers its
    /// refusal alone, and so does one that has no yes.
    pub fn of(item: &InboxItemView) -> Self {
        let count = item.options.len();
        if !matches!(item.kind, NeedsYouKind::Permission { .. }) {
            return Self {
                numbers: (1..=count).collect(),
                words: true,
                withheld: None,
                numbered: count > 0,
                refusal: None,
            };
        }
        let whole = |words: &Option<Words>| words.as_ref().is_some_and(|words| !words.cut);
        let grants = |number| option_of(item, number).is_some_and(|words| says(words, ALLOW));
        let shown = (1..=count).any(grants)
            && item.said.as_ref().is_some_and(|said| {
                whole(&said.question)
                    && said.options.len() == count
                    && said
                        .options
                        .iter()
                        .all(|option| whole(&option.text) && whole(&option.then))
            });
        let refusal = (1..=count).find(|number| refuses(item, *number));
        let withheld = match refusal {
            _ if shown => None,
            None => Some(NO_REFUSAL.to_owned()),
            Some(number) if option_of(item, number).is_none() => {
                Some(format!("{REFUSAL_ALONE} {BY_PLACE}"))
            }
            Some(_) => Some(REFUSAL_ALONE.to_owned()),
        };
        Self {
            numbers: (1..=count)
                .filter(|number| shown || refuses(item, *number))
                .collect(),
            words: false,
            withheld,
            numbered: count > 0,
            refusal,
        }
    }
}

/// The words of the option `number` of an item, from 1, where the API gives them.
fn option_of(item: &InboxItemView, number: usize) -> Option<&Words> {
    let option = item.said.as_ref()?.options.get(number.checked_sub(1)?)?;
    option.text.as_ref()
}

/// Whether `words` are this one word. The start of a text that the API cut is no word.
fn says(words: &Words, word: &str) -> bool {
    !words.cut && words.text == word
}

/// Whether the option `number` of a permission, from 1, refuses the call: by its words, or by its place
/// where they are missing, as `hive answer` takes it. Hive raises a permission with at most two options
/// and its refusal last, and none before it says otherwise.
fn refuses(item: &InboxItemView, number: usize) -> bool {
    match option_of(item, number) {
        Some(words) => says(words, DENY),
        None => {
            number == item.options.len()
                && number <= 2
                && (1..number)
                    .all(|before| option_of(item, before).is_none_or(|words| words.text == ALLOW))
        }
    }
}

/// What Enter does with the option `number` of an item, from 1: whether it lets the call of a
/// permission run or refuses it, beside the number.
fn does(item: &InboxItemView, number: usize) -> String {
    let permission = matches!(item.kind, NeedsYouKind::Permission { .. });
    if permission && refuses(item, number) {
        format!("enter refuses the call, with option {number}")
    } else if permission && option_of(item, number).is_some_and(|words| says(words, ALLOW)) {
        format!("enter lets the call run, with option {number}")
    } else {
        format!("enter answers with option {number}")
    }
}

/// Whether `item` is a permission with an option that is neither its yes nor its refusal, so that
/// nobody can say here what an answer with it grants. A question that is answered in words is none. An option whose words the API cut is not known
/// to be one, and the refusal alone is offered beside it.
fn is_odd(item: &InboxItemView) -> bool {
    matches!(item.kind, NeedsYouKind::Permission { .. })
        && !question::is_one(item)
        && (1..=item.options.len())
            .filter_map(|number| option_of(item, number))
            .any(|words| !words.cut && words.text != ALLOW && words.text != DENY)
}

/// How the item of an open panel stands on a page that changed under it.
enum Stands<'p> {
    /// It still waits for the answer, as this row.
    Open(&'p NeedsRow),
    /// It takes none any more, for this reason.
    Over(&'static str),
    /// The page does not say: the inbox was not read, or has more items than the page holds.
    Unknown,
}

impl<'p> Stands<'p> {
    /// How the item of `before` stands on `page`.
    fn of(before: &NeedsRow, page: &'p Page) -> Self {
        let force = |row: &NeedsRow| {
            let item = row.item.as_ref()?;
            Some((item.state, item.answer.as_ref().map(|answer| answer.event)))
        };
        match page.needs_you.iter().find(|row| row.need == before.need) {
            _ if page.inbox_unread => Self::Unknown,
            Some(row) if force(row) == force(before) => Self::Open(row),
            Some(row) => Self::Over(row.item.as_deref().map_or(UNREAD, |item| {
                over(item).unwrap_or(if item.answer.is_some() {
                    ANSWERED
                } else {
                    CHANGED
                })
            })),
            None if page.more.needs_you => Self::Unknown,
            None => Self::Over(GONE),
        }
    }
}

/// The row of the item of `before` as `page` has it, `None` where the page does not say how it stands, or why
/// it takes no answer any more.
pub(super) fn stands<'p>(
    before: &NeedsRow,
    page: &'p Page,
) -> Result<Option<&'p NeedsRow>, &'static str> {
    match Stands::of(before, page) {
        Stands::Open(row) => match Elsewhere::of(row, page.inbox_unread) {
            Some(elsewhere) => Err(elsewhere.why),
            None => Ok(Some(row)),
        },
        Stands::Over(why) => Err(why),
        Stands::Unknown => Ok(None),
    }
}

/// Why an item takes no command as it stands on the page, or `None` where it waits, or where a rule took
/// it and the person may still overturn that.
fn over(item: &InboxItemView) -> Option<&'static str> {
    match item.state {
        ItemState::Open | ItemState::Taken => None,
        ItemState::Answered => Some("This item was answered, and takes no other answer."),
        ItemState::Expired => Some("This item has expired. It takes no answer."),
        ItemState::Withdrawn => {
            Some("This item was withdrawn, as what it asked about went away. It takes no answer.")
        }
        ItemState::Other => Some(
            "This item is in a state that this build does not know, so it takes no answer here.",
        ),
    }
}

/// The row of NEEDS YOU that a key acts on: the marked one, or the first of the marked card.
fn row_of<'p>(selected: &Selected, page: &'p Page) -> Option<&'p NeedsRow> {
    page.needs_you.iter().find(|row| match selected {
        Selected::NeedsYou(need) => row.need == *need,
        Selected::Card(run, agent) => row.run == Some(*run) && row.agent == Some(*agent),
        Selected::Run(_) => false,
    })
}

/// The panel that answers the item of the marked row, or what is said of a row of no item.
pub fn answer(selected: &Selected, page: &Page) -> Reply {
    match row_of(selected, page) {
        Some(row) => answer_row(row, page.inbox_unread),
        None => Reply::Say(NOTHING_ASKED.to_owned()),
    }
}

/// The panel that answers the item of `row`, or what is said of a row of no item. `unread` is whether the
/// inbox was not read.
pub fn answer_row(row: &NeedsRow, unread: bool) -> Reply {
    // What became of an item that waits no more goes before where it was to be answered, as for the
    // key that puts it aside.
    let waits = row.item.as_deref().is_none_or(|item| over(item).is_none());
    if waits && let Some(elsewhere) = Elsewhere::of(row, unread) {
        return Reply::Open(Box::new(elsewhere));
    }
    let Some(item) = row.item.as_ref() else {
        return Reply::Say(NOTHING_ASKED.to_owned());
    };
    if question::is_one(item) {
        let asked = question::Asked::of(row, item, named(row), over(item));
        return Reply::Open(Box::new(asked));
    }
    Reply::Open(Box::new(Answer {
        path: path(item, "answer"),
        named: named(row),
        offer: Offer::of(item),
        seen: item.answer.as_ref().map(|answer| answer.event),
        row: row.clone(),
        over: over(item),
        above: 0,
        seen_to: Cell::new((0, 0, 0)),
        held: None,
        chosen: String::new(),
        asked: false,
        words: None,
        sending: false,
    }))
}

/// The panel that puts the item of the marked row aside, or what is said of a row of no item.
pub fn aside(selected: &Selected, page: &Page) -> Reply {
    let Some(row) = row_of(selected, page) else {
        return Reply::Say(NOTHING_ASKED.to_owned());
    };
    let Some(item) = row.item.as_ref() else {
        return match Elsewhere::of(row, page.inbox_unread) {
            Some(elsewhere) => Reply::Open(Box::new(elsewhere)),
            None => Reply::Say(NOTHING_ASKED.to_owned()),
        };
    };
    Reply::Open(Box::new(Aside {
        path: path(item, "defer"),
        named: named(row),
        now: page.now,
        row: row.clone(),
        over: over(item),
        chosen: None,
        taken_back: false,
    }))
}

/// The item as a title and the words of its command name it: `#2 reviewer, media/clips/payments`.
/// The number is that of the item alone. The node of its session follows where the installation has
/// more than one.
fn named(row: &NeedsRow) -> String {
    let run = if row.run_path.is_empty() {
        String::new()
    } else {
        format!(", {}", row.run_path)
    };
    let node = row.on.as_ref().map(|node| super::on(node));
    format!(
        "#{} {}{run}{}",
        row.number,
        row.who,
        node.unwrap_or_default()
    )
}

/// What the keys do, as lines of a width. Two blanks stand between one key and the next, and a line
/// breaks there first, so that a key stays with what it does.
pub(super) fn hints(says: &str, width: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for hint in says.split("  ") {
        let wide = most_width_of(hint).saturating_add(2);
        match lines.last_mut() {
            Some(line) if most_width_of(line).saturating_add(wide) <= width => {
                line.push_str("  ");
                line.push_str(hint);
            }
            _ => lines.extend(wrap(hint, width)),
        }
    }
    lines
}

/// The lines that name the item in a panel at a width: none where its title, `title`, stands whole in
/// the frame of every terminal, else all of it.
fn whole_title(title: &str, width: u16) -> Vec<String> {
    if most_width_of(title) <= width {
        return Vec::new();
    }
    let mut lines = wrap(title, width);
    lines.push(String::new());
    lines
}

/// The path of a command of `item`.
pub(super) fn path(item: &InboxItemView, command: &str) -> String {
    format!("/v1/inbox/{}/{command}", item.item)
}

/// The call of the command at `path` with `body`, as it was written, which does `what`.
pub(super) fn post(what: String, path: &str, body: serde_json::Result<Vec<u8>>) -> Ask {
    Ask {
        what,
        method: "POST",
        target: path.to_owned(),
        // The bodies are records of numbers, texts and times, which always write as JSON.
        body: body.unwrap_or_default(),
    }
}

/// Whether `words` are a number and nothing else.
fn is_number(words: &str) -> bool {
    !words.is_empty() && words.bytes().all(|byte| byte.is_ascii_digit())
}

/// The panel of an answer.
pub struct Answer {
    /// The path of the command.
    path: String,
    /// The item, by its number, its agent and its run.
    named: String,
    /// What the item offers.
    offer: Offer,
    /// The answer in force that the page showed.
    seen: Option<EventId>,
    /// The row, for the words of the item.
    row: NeedsRow,
    /// Why the item takes no answer any more.
    over: Option<&'static str>,
    /// How many lines of the item stand above the first one shown.
    above: usize,
    /// The width and the rows of the last frame, and how many lines of the item were in sight at
    /// that size, from the first one without a gap.
    seen_to: Cell<(u16, usize, usize)>,
    /// Why the last key, which was an answer, sent nothing.
    held: Option<&'static str>,
    /// The digits of the option typed so far.
    chosen: String,
    /// Whether the number of an item of more than nine options is asked about once more.
    asked: bool,
    /// The person's own words, while they are typed and until they are sent.
    words: Option<String>,
    /// Whether the words are asked about once more.
    sending: bool,
}

impl Answer {
    /// The lines before the words of the item but for those of the keys, and the words, at a width.
    fn parts(&self, width: u16) -> (Vec<String>, Vec<String>) {
        // The keys stand before the words, so that a long question never pushes them off the screen,
        // and what of the words is not shown stands before the keys.
        let room = width.saturating_sub(2);
        let (unseen, words) = self.row.whole(room);
        let mut lines = whole_title(&self.title(), room);
        if self.over.is_some() {
            // Both say what to read before an answer, and the item takes none.
            return (lines, words);
        }
        lines.extend(unseen);
        if let Some(why) = &self.offer.withheld {
            lines.extend(noted(std::slice::from_ref(why), room));
        }
        (lines, words)
    }

    /// Whether every line of the item was in sight at the size that the window has.
    fn is_read(&self) -> bool {
        let (width, _, seen) = self.seen_to.get();
        width > 0 && seen >= self.parts(width).1.len()
    }

    /// Moves the words by a line, down or up. The last line stays in sight.
    fn move_words(&mut self, down: bool) {
        let width = self.seen_to.get().0;
        let last = self.parts(width).1.len().saturating_sub(1);
        self.above = if down {
            (self.above + 1).min(last)
        } else {
            self.above.saturating_sub(1)
        };
    }

    /// The call that answers with an option, by its place from 0, or with words.
    fn ask(&self, choice: Option<u32>, text: Option<String>) -> PanelStep {
        let what = match choice {
            Some(place) => format!("answer {} to {}", u64::from(place) + 1, self.named),
            None => format!("answer in words to {}", self.named),
        };
        let body = AnswerRequest {
            choice,
            text,
            seen: self.seen,
        };
        PanelStep::Ask(post(what, &self.path, serde_json::to_vec(&body)))
    }

    /// Whether the item has more than nine options, so that a digit may be the start of a number.
    fn is_long(&self) -> bool {
        self.offer.numbers.last().is_some_and(|last| *last > 9)
    }

    /// The words that the person last sent to this item, which it still waits for.
    fn sent(&self) -> Option<String> {
        sent_to(&self.path)
    }

    /// The place from 0 of the option that is chosen, where the item has it.
    fn place(&self) -> Option<u32> {
        let number: usize = self.chosen.parse().ok()?;
        let offered = self.offer.numbers.contains(&number);
        u32::try_from(number.checked_sub(1).filter(|_| offered)?).ok()
    }

    /// A key while the panel asks once more about the words.
    fn send(&mut self, words: String, key: Key) -> PanelStep {
        self.sending = false;
        self.held = (key == Key::Enter && !self.is_read()).then_some(READ_ON_TYPING);
        if key == Key::Enter && self.held.is_none() {
            let words = words.trim().to_owned();
            keeps(&self.path, &words);
            return self.ask(None, Some(words));
        }
        // Any other key goes back to the words, and does nothing else.
        self.words = Some(words);
        PanelStep::Stay
    }

    /// A key while the person types words.
    fn typed(&mut self, mut words: String, key: Key) -> PanelStep {
        match key {
            Key::Down | Key::Up => self.move_words(key == Key::Down),
            Key::Enter if self.offer.numbered && is_number(words.trim()) => {
                self.held = Some(A_NUMBER);
            }
            Key::Enter if !words.trim().is_empty() && !self.is_read() => {
                self.held = Some(READ_ON_TYPING);
            }
            Key::Enter if !words.trim().is_empty() => {
                self.sending = true;
                self.words = Some(words);
                return PanelStep::Settle;
            }
            Key::Char(letter) => words.push(letter),
            Key::Space => words.push(' '),
            Key::Backspace | Key::Ctrl('h') => {
                let mut last = 0;
                graphemes(&words, |at, _, _| {
                    last = at;
                    ControlFlow::Continue(())
                });
                words.truncate(last);
            }
            Key::Ctrl('u') => words.clear(),
            Key::Ctrl('w') => {
                let kept = words.trim_end();
                let at = kept.rfind(' ').map_or(0, |at| at + 1);
                words.truncate(at);
            }
            _ => {}
        }
        self.words = Some(words);
        PanelStep::Stay
    }

    /// The lines between what is said before the words and the words: what the person types, and what
    /// the keys do.
    fn way(&self, width: u16) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(words) = &self.words {
            // The end of what is typed stays in sight, and no terminal cuts the line: a panel with
            // a line that one may cut takes no key.
            let shown = plain(words);
            lines.push(format!(
                "> {}_",
                most_end_of(&shown, width.saturating_sub(3))
            ));
        }
        let says = if let Some(over) = self.over {
            lines.extend(wrap(over, width));
            CLOSES.to_owned()
        } else if let Some(held) = self.held {
            held.to_owned()
        } else if self.sending {
            "enter sends these words  any other key goes back to them".to_owned()
        } else if self.words.is_some() {
            "enter is done  ctrl+w a word less  ctrl+u none  esc closes".to_owned()
        } else if self.chosen.is_empty() {
            self.keys()
        } else if self.place().is_some() && self.is_long() && !self.asked {
            format!(
                "enter chooses option {}  another digit goes on",
                self.chosen
            )
        } else if let (Some(place), Some(item)) = (self.place(), &self.row.item) {
            let number = usize::try_from(place).map_or(0, |place| place + 1);
            format!("{}  another key does not", does(item, number))
        } else {
            format!("the item offers no option {}", self.chosen)
        };
        lines.extend(hints(&says, width));
        lines
    }

    /// The keys, where nothing is chosen.
    fn keys(&self) -> String {
        let choose = match self.offer.numbers.as_slice() {
            [] => String::new(),
            [one] => format!("{one} chooses  "),
            [first, .., last] => format!("{first}-{last} chooses  "),
        };
        let words = match self.sent() {
            _ if !self.offer.words => "",
            Some(_) => "w your own words, as you last sent them  ",
            None => "w your own words  ",
        };
        format!("{choose}{words}j k moves  esc closes")
    }
}

impl Panel for Answer {
    fn title(&self) -> String {
        format!("answer {}?", self.named)
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let (mut lines, words) = self.parts(width);
        lines.extend(self.way(width));
        lines.push(String::new());
        lines.extend(words.into_iter().skip(self.above));
        lines
    }

    fn moves(&self) -> bool {
        true
    }

    fn hears(&mut self, page: &Page) -> bool {
        let row = match Stands::of(&self.row, page) {
            Stands::Open(row) => row,
            Stands::Over(why) => {
                self.over = Some(why);
                return false;
            }
            Stands::Unknown => return false,
        };
        if let Some(elsewhere) = Elsewhere::of(row, page.inbox_unread) {
            // What it became is no longer answered here, whatever was chosen of it before.
            self.over = Some(elsewhere.why);
            self.row = row.clone();
            return false;
        }
        let said = |row: &NeedsRow| {
            let item = row.item.as_ref()?;
            Some((item.said.clone(), item.options.clone(), item.kind.clone()))
        };
        let same = said(row) == said(&self.row);
        self.row = row.clone();
        if !same {
            // Other words are another question: nothing is chosen of it, and nothing was read.
            self.offer = row
                .item
                .as_deref()
                .map_or_else(|| self.offer.clone(), Offer::of);
            self.seen_to.set((0, 0, 0));
            self.above = 0;
            self.chosen.clear();
            self.asked = false;
            self.sending = false;
            self.held = None;
        }
        !same
    }

    fn drawn(&self, sight: Sight) -> bool {
        let (width, rows, seen) = self.seen_to.get();
        if (width, rows) != (sight.width, sight.rows) {
            // The lines stand elsewhere at another size, so the reading begins again.
            self.seen_to.set((sight.width, sight.rows, 0));
            return self.drawn(sight);
        }
        let was_read = self.is_read();
        // Before the words of the item stand the way to answer and an empty line.
        let before = self.parts(sight.width).0.len() + self.way(sight.width).len() + 1;
        let shown = sight.shown.saturating_sub(before);
        // A line that the words moved past before it was in sight was not read.
        let seen = if self.above <= seen {
            seen.max(self.above + shown)
        } else {
            seen
        };
        self.seen_to.set((sight.width, sight.rows, seen));
        // The keys rest from the frame of the last line on, so that none that was typed ahead of it
        // answers.
        !was_read && self.is_read()
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        if self.over.is_some() {
            return PanelStep::Stay;
        }
        let held = self.held.take().is_some();
        if let Some(words) = self.words.take() {
            return if self.sending {
                self.send(words, key)
            } else {
                self.typed(words, key)
            };
        }
        let asked = core::mem::take(&mut self.asked);
        match key {
            Key::Char('w') if self.offer.words => {
                self.chosen.clear();
                self.words = Some(self.sent().unwrap_or_default());
            }
            Key::Char('j') | Key::Down => self.move_words(true),
            Key::Char('k') | Key::Up => self.move_words(false),
            Key::Char(digit) if digit.is_ascii_digit() => {
                // Of nine options or fewer a digit is a whole choice. Of more, the next digit may
                // come at once, and one after a number that no option has begins a new number.
                let whole = !self.is_long();
                if whole || self.place().is_none() {
                    self.chosen.clear();
                }
                self.chosen.push(digit);
                if whole {
                    return PanelStep::Settle;
                }
            }
            Key::Enter => match self.place() {
                Some(place) => {
                    let refuses = self.offer.refusal == usize::try_from(place + 1).ok();
                    if !refuses && !self.is_read() {
                        self.held = Some(READ_ON);
                    } else if held || (self.is_long() && !asked) {
                        // It is asked about once more where the last frame did not say what Enter does: no
                        // digit of a long item began a rest of the keys, so the rest of a paste would answer,
                        // and a window that grew may show the words whole under the line that says to read
                        // them.
                        self.asked = true;
                        return PanelStep::Settle;
                    } else {
                        return self.ask(Some(place), None);
                    }
                }
                None => self.chosen.clear(),
            },
            _ => return PanelStep::Close,
        }
        PanelStep::Stay
    }

    fn passed(&mut self, key: Key) -> bool {
        let moves = match key {
            Key::Enter | Key::Up | Key::Down => true,
            Key::Char('j' | 'k') => self.words.is_none(),
            _ => false,
        };
        if self.over.is_some() || moves {
            return false;
        }
        if self.sending {
            self.sending = false;
            self.held = Some(WORDS_BACK);
        } else if let Some(words) = self.words.take() {
            // A letter of the words answers nothing, and none of them may be lost without a word.
            self.held = None;
            self.typed(words, key);
        } else if self.chosen.is_empty() {
            return false;
        } else {
            self.chosen.clear();
            self.asked = false;
            self.held = Some(TAKEN_BACK);
        }
        true
    }

    fn on_paste(&mut self, text: &str) -> bool {
        // One line of words: the end of a line is a blank.
        let Some(words) = self.words.as_mut().filter(|_| !self.sending) else {
            return false;
        };
        let line = text.split(['\r', '\n']).filter(|part| !part.is_empty());
        words.push_str(&line.collect::<Vec<_>>().join(" "));
        true
    }
}

/// The panel that puts an item aside.
pub struct Aside {
    /// The path of the command.
    path: String,
    /// The item, by its number, its agent and its run.
    named: String,
    /// The time of the page, by the clock of the daemon: that of the last page, which is never a minute
    /// old, and not of the one that the panel was opened on.
    now: Timestamp,
    /// The row, by which the panel follows its item.
    row: NeedsRow,
    /// Why the item takes no command any more.
    over: Option<&'static str>,
    /// The place in [`TIMES`] of the time that was chosen.
    chosen: Option<usize>,
    /// Whether another key took the chosen time back before the keys had rested.
    taken_back: bool,
}

impl Panel for Aside {
    fn title(&self) -> String {
        format!("put {} aside?", self.named)
    }

    fn hears(&mut self, page: &Page) -> bool {
        self.now = page.now;
        match Stands::of(&self.row, page) {
            Stands::Open(row) => self.row = row.clone(),
            Stands::Over(why) => self.over = Some(why),
            Stands::Unknown => {}
        }
        false
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let mut lines = whole_title(&self.title(), width);
        if let Some(over) = self.over {
            lines.extend(wrap(over, width));
            lines.push(CLOSES.to_owned());
            return lines;
        }
        lines.push("It stays open, and stands at the end of the list until then.".to_owned());
        lines.push(String::new());
        lines.extend(TIMES.map(|(key, words, _)| format!("{key}  for {words}")));
        lines.push(String::new());
        let says = match self.chosen.and_then(|at| TIMES.get(at)) {
            Some((_, words, _)) => {
                format!("enter puts it aside for {words}  any other key leaves it")
            }
            None if self.taken_back => TAKEN_BACK.to_owned(),
            None => "1-4 chooses  any other key leaves it".to_owned(),
        };
        lines.extend(hints(&says, width));
        lines
    }

    fn passed(&mut self, key: Key) -> bool {
        // Here no key moves anything, so each but Enter would have left the item as it is.
        let takes_back = key != Key::Enter && self.chosen.take().is_some();
        self.taken_back |= takes_back;
        takes_back
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        if self.over.is_some() {
            return PanelStep::Stay;
        }
        let chosen = TIMES
            .iter()
            .position(|(digit, _, _)| key == Key::Char(*digit));
        if chosen.is_some() {
            self.chosen = chosen;
            return PanelStep::Settle;
        }
        let until = self
            .chosen
            .filter(|_| key == Key::Enter)
            .and_then(|at| TIMES.get(at))
            .and_then(|(_, words, minutes)| {
                let time = Duration::from_millis(minutes * 60_000).ok()?;
                Some((words, self.now.checked_add(time)?))
            });
        match until {
            Some((words, until)) => {
                let what = format!("putting aside for {words} of {}", self.named);
                let body = serde_json::to_vec(&DeferRequest { until });
                PanelStep::Ask(post(what, &self.path, body))
            }
            None => PanelStep::Close,
        }
    }
}

/// What is said of a row that is answered in its own terminal.
pub struct Elsewhere {
    /// The title.
    title: String,
    /// Why it is not answered here.
    why: &'static str,
    /// The item whose terminal alone answers it, for the command that attaches.
    item: Option<Box<InboxItemView>>,
}

impl Elsewhere {
    /// The panel of `row` where the page cannot answer it, or `None` for an item that it answers.
    /// `unread` is whether the inbox was not read.
    fn of(row: &NeedsRow, unread: bool) -> Option<Self> {
        let title = format!("{} {ELSEWHERE}", row.who);
        match (row.need, row.item.as_ref().map(|item| &item.way)) {
            (Need::Session(_), _) => Some(Self {
                title,
                why: if unread {
                    "The inbox was not read, so the item is not known. It is asked again."
                } else {
                    "No item of the inbox names this session. Answer it in its own terminal."
                },
                item: None,
            }),
            (Need::Item(_), _) if row.item.as_deref().is_some_and(is_odd) => Some(Self {
                title,
                why: "This permission has an option that is neither a yes nor a no. It is answered in its own terminal.",
                item: None,
            }),
            (Need::Item(_), None) => Some(Self {
                title,
                why: "This build does not read the item, so it does not know what an answer means. A newer hive answers it.",
                item: None,
            }),
            (Need::Item(_), Some(WayView::Attach { .. })) => Some(Self {
                title,
                why: "Its harness takes an answer in its own terminal alone.",
                item: row.item.clone(),
            }),
            _ => None,
        }
    }
}

impl Panel for Elsewhere {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let mut lines = whole_title(&self.title, width);
        lines.extend(wrap(self.why, width));
        lines.extend(self.item.iter().flat_map(|item| attach(item, width)));
        lines
    }

    fn on_key(&mut self, _: Key) -> PanelStep {
        PanelStep::Close
    }
}

#[cfg(test)]
mod tests;
