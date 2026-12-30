//! An item of the inbox as `hive answer` shows it before it sends anything: what Hive says of it,
//! and its words.
//!
//! **The words of an agent never look like Hive's own.** A line of the words stands behind
//! [`MARK`], and where it goes on in the next row of the terminal, that row stands behind [`ON`].
//! A line that begins with neither is Hive's: the number of an option, the recommended one, the
//! answer in force and where the item stands. A new line in the words begins a row behind
//! [`MARK`], and any other character that would move the terminal or hide text shows as its escape
//! ([`printable`]), so nothing in the words can begin a line of Hive's. Their white space stands as
//! it was asked.
//!
//! **A row fits the terminal.** A terminal goes on with a longer line at its first column, with no
//! mark, so the rows are laid out for the width that the terminal has, less one column, since a row
//! that fills it takes the next one as well on some ([`Fit`]). Terminals do not
//! agree on the width of a character past ASCII, so each counts as the two columns that it takes at
//! most ([`columns_of`]).
//!
//! Where words are missing, where the daemon gave only the start of them, and where they take more
//! rows than [`ROWS_MOST`], the item says so in full at the place, and once more in the lines right
//! before the question ([`Shown::unseen`]).

use std::fmt::Write as _;

use hive_api::contract::inbox::{InboxItemView, ItemState, WayView, Words};
use hive_core::decider::Decider;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;
use hive_tui::actions::chat::question;
use hive_tui::draw::layout::cut_path;
use hive_tui::page::needs;

use crate::cli::out::figure;
use crate::cli::out::text::{CUT, WIDTH, printable};
use crate::cli::sessions::Names;

/// Before each line of the words of an agent, and of the person's own.
pub const MARK: &str = "| ";

/// Before a row that goes on with the line of the row above it.
pub const ON: &str = ": ";

/// The most rows of one text where the item is shown before an answer that grants nothing. Before
/// any other answer, and with `hive answer <item>` alone, every row is shown.
pub const ROWS_MOST: usize = 40;

/// How much of each text is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rows {
    /// Every row.
    All,
    /// At most [`ROWS_MOST`].
    Most,
}

/// How an item is laid out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fit {
    /// How much of each text is shown.
    pub rows: Rows,
    /// The columns of a row: one fewer than the terminal has, and [`WIDTH`] at most.
    pub width: usize,
}

impl Fit {
    /// The fit of a terminal of `columns`, or of one that does not say how wide it is.
    pub fn of(rows: Rows, columns: Option<usize>) -> Self {
        let least = MARK.len() + 2;
        Self {
            rows,
            width: columns
                .map_or(WIDTH, |columns| columns.saturating_sub(1))
                .clamp(least, WIDTH),
        }
    }
}

/// The most columns that `text` takes on any terminal: one for a character of ASCII, two for any
/// other. A terminal may draw an emoji or a letter of East Asia wider than the tables of widths
/// say.
pub fn columns_of(text: &str) -> usize {
    text.chars()
        .map(|character| if character.is_ascii() { 1 } else { 2 })
        .sum()
}

/// The start of `text` that takes at most `room` columns, by [`columns_of`].
fn row_of(text: &str, room: usize) -> &str {
    let mut used = 0;
    for (at, character) in text.char_indices() {
        used += if character.is_ascii() { 1 } else { 2 };
        if used > room {
            return &text[..at];
        }
    }
    text
}

/// `name` within `room` columns: whole, or cut with [`CUT`] at its end.
fn cut_to(name: &str, room: usize) -> String {
    if columns_of(name) <= room {
        return name.to_owned();
    }
    let mut cut = row_of(name, room.saturating_sub(1)).to_owned();
    cut.push(CUT);
    cut
}

/// An item as it was shown, and what of its words was not.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Shown {
    /// The item, in lines.
    pub text: String,
    /// The daemon does not hold some of the words that an answer rests on.
    pub missing: bool,
    /// The daemon gave only the start of some.
    pub cut: bool,
    /// Some take more rows than are shown.
    pub folded: bool,
}

impl Shown {
    /// What of the words that an answer rests on was not shown, in the sentences that stand right
    /// before the question; empty where all of them were.
    pub fn unseen(&self, item: &InboxItemView) -> String {
        let mut text = String::new();
        if self.missing {
            text.push_str("Words of this item are missing: the daemon does not hold them.\n");
        }
        if self.cut {
            text.push_str("Words of this item are cut: only their start is shown.\n");
        }
        if (self.missing || self.cut) && item.session.is_some() {
            text.push_str("The whole is read in the session that asks.\n");
        }
        if self.folded {
            let _ = writeln!(
                text,
                "Words of this item go on past {ROWS_MOST} rows: hive answer {} shows them all.",
                item.item
            );
        }
        text
    }

    /// Adds the words that `lead`, a line of Hive's, names. Where the daemon does not hold them, the
    /// line says so.
    fn words(&mut self, lead: &str, words: Option<&Words>, fit: Fit) {
        let Some(words) = words else {
            self.missing = true;
            let _ = writeln!(
                self.text,
                "{lead}: its words are missing, as the daemon does not hold them."
            );
            return;
        };
        let _ = writeln!(self.text, "{lead}:");
        if !set_in(&mut self.text, &words.text, fit) {
            self.folded = true;
            let _ = writeln!(self.text, "(More rows follow, which are not shown here.)");
        }
        if words.cut {
            self.cut = true;
            let _ = writeln!(self.text, "(The text goes on, and the daemon cut it here.)");
        }
    }
}

/// Writes `words` into `text`, each line of them behind [`MARK`] and within the width of `fit`.
/// Whether all of them were written.
pub fn set_in(text: &mut String, words: &str, fit: Fit) -> bool {
    let room = fit.width.saturating_sub(MARK.len());
    let mut left = match fit.rows {
        Rows::All => usize::MAX,
        Rows::Most => ROWS_MOST,
    };
    for line in words.split('\n') {
        let line = printable(line);
        let (mut rest, mut mark) = (line.as_ref(), MARK);
        loop {
            if left == 0 {
                return false;
            }
            left -= 1;
            let row = row_of(rest, room);
            let _ = writeln!(text, "{mark}{row}");
            rest = &rest[row.len()..];
            mark = ON;
            // A row holds every single character, so one that holds none has nothing left to hold.
            if rest.is_empty() || row.is_empty() {
                break;
            }
        }
    }
    true
}

/// The kind of an item in words, as the page of the inbox names it
/// (`docs/concepts/needs-you.md`).
fn kind(kind: &NeedsYouKind) -> &'static str {
    match kind {
        NeedsYouKind::Permission { .. } => "permission",
        NeedsYouKind::Question {} => "question",
        NeedsYouKind::Plan {} => "plan",
        NeedsYouKind::Gate { .. } => "gate",
        NeedsYouKind::Done {} => "done, awaiting you",
        NeedsYouKind::Limit { .. } => "limit",
        NeedsYouKind::Budget { .. } => "budget",
        NeedsYouKind::Failure { .. } => "failure",
        NeedsYouKind::Review { .. } => "review",
        NeedsYouKind::Secret { .. } => "secret",
        NeedsYouKind::Firing { .. } => "firing",
        NeedsYouKind::Handle { .. } => "handle",
    }
}

/// Who gave the answer in force of `item`, and what it chose, or `None` where none is in force.
pub fn in_force(item: &InboxItemView) -> Option<String> {
    let answer = item.answer.as_ref()?;
    let by = match &answer.by {
        Decider::Person { .. } => "the person".to_owned(),
        Decider::Rule { rule, .. } => format!("the rule {rule}"),
    };
    let chose = answer.choice.map_or_else(
        || "in words".to_owned(),
        |at| format!("with option {}", at + 1),
    );
    Some(format!("{by} {chose}"))
}

/// Where an item stands at `at`, each sentence a line of its own.
fn stands(text: &mut String, item: &InboxItemView, at: Timestamp, fit: Fit) {
    let state = match item.state {
        ItemState::Open => "open, nobody answered it",
        ItemState::Taken => "answered by a rule, and open to be overturned",
        ItemState::Answered if item.answerable() => {
            "answered, and open to another answer while its session may wait"
        }
        ItemState::Answered if item.listed() => "answered, and its session may wait still",
        ItemState::Answered => "answered",
        ItemState::Expired => "expired",
        ItemState::Withdrawn => "withdrawn, as what it asked about went away",
        ItemState::Other => "in a state that this build does not know",
    };
    let _ = writeln!(text, "State: {state}");
    if let Some(given) = in_force(item) {
        let _ = writeln!(text, "Answer in force: by {given}");
    }
    if let Some(went) = item.answer.as_ref().and_then(needs::went) {
        let _ = writeln!(text, "What became of it: {went}");
    }
    if let Some(until) = item.aside_until {
        let _ = writeln!(text, "Put aside until: {until}");
    }
    if let Some(takes) = &item.rule_takes {
        let when = figure::countdown(at, takes.at)
            .map_or_else(|| "now".to_owned(), |left| format!("in {left}"));
        let _ = writeln!(
            text,
            "The rule {} takes the recommended option {when}, unless you answer first.",
            takes.rule
        );
    }
    if let Some(deadline) = item.deadline {
        let left = figure::countdown(at, deadline)
            .map_or_else(|| "has passed".to_owned(), |left| format!("in {left}"));
        let _ = writeln!(text, "Deadline: {left}");
    }
    match &item.way {
        WayView::Attach { command, .. } => {
            text.push_str("Its terminal alone takes the answer, as Hive did not launch the session. One given here is refused.\n");
            if let Some(command) = command {
                text.push_str("To attach to it:\n");
                let whole = Fit {
                    rows: Rows::All,
                    ..fit
                };
                let _ = set_in(text, command, whole);
            }
        }
        WayView::Other => {
            text.push_str("How an answer goes back to it, this build does not know.\n");
        }
        WayView::Session | WayView::Hook | WayView::Hive => {}
    }
}

/// How the question of a session is answered here, each sentence a line of its own; empty for any other item,
/// and for one that takes no answer here. The terminal UI and the web UI lay the choices of the question out
/// and take them by a key or a press, which a line of a command cannot.
fn how(item: &InboxItemView) -> String {
    if !question::is_one(item) || !item.answerable() || matches!(item.way, WayView::Attach { .. }) {
        return String::new();
    }
    let mut text = "Your words answer it: write them after the item.\n".to_owned();
    let questions = question::read(item).map_or_else(Vec::new, |asks| asks.questions);
    if questions.len() > 1 {
        let _ = writeln!(text, "{}", question::says::several(questions.len()));
    }
    if questions.iter().any(|asked| !asked.choices.is_empty()) {
        text.push_str("Its choices are picked in the terminal UI or the web UI. Here, write the words of your choice: --option takes the options below alone.\n");
    }
    text
}

/// The item as it stands at `at`, with the names of its run in `names`.
pub fn shown(item: &InboxItemView, names: &Names, at: Timestamp, fit: Fit) -> Shown {
    let mut shown = Shown::default();
    let text = &mut shown.text;
    let _ = writeln!(
        text,
        "Item {}: {}, waits for {}",
        item.number,
        kind(&item.kind),
        figure::since(item.raised_at, at)
    );
    let _ = writeln!(text, "Id: {}", item.item);
    match (item.run, item.project) {
        (Some(run), _) => {
            // What of a path went on in the next row would begin a line, so it is cut within its own.
            let room = fit.width.saturating_sub("Run: ".len());
            let path = names.run_path(run);
            let path = cut_path(&path, u16::try_from(room).unwrap_or(u16::MAX));
            let _ = writeln!(text, "Run: {}", cut_to(&path, room));
        }
        (None, Some(project)) => {
            let _ = writeln!(text, "Project: {project}");
        }
        (None, None) => {}
    }
    let agent = match (item.run, item.agent) {
        (Some(run), Some(agent)) => names.agent(run, agent),
        (_, Some(agent)) => agent.to_string(),
        (_, None) => "none, Hive asks".to_owned(),
    };
    let room = fit.width.saturating_sub("Agent: ".len());
    let _ = writeln!(text, "Agent: {}", cut_to(&agent, room));
    if let Some(session) = item.session {
        let _ = writeln!(text, "Session: {session}");
    }
    stands(text, item, at, fit);
    let said = item.said.as_ref();
    shown.words(
        "The question",
        said.and_then(|said| said.question.as_ref()),
        fit,
    );
    shown.text.push_str(&how(item));
    for place in 0..item.options.len() {
        let option = said.and_then(|said| said.options.get(place));
        let recommended = item
            .recommended
            .is_some_and(|at| usize::try_from(at) == Ok(place));
        let number = place + 1;
        let lead = if recommended {
            format!("Option {number}, recommended")
        } else {
            format!("Option {number}")
        };
        shown.words(&lead, option.and_then(|option| option.text.as_ref()), fit);
        shown.words(
            &format!("What follows option {number}"),
            option.and_then(|option| option.then.as_ref()),
            fit,
        );
    }
    if let Some(answer) = &item.answer {
        // The answer in force rests on nothing any more, so what is not shown of it is no reason to
        // wait, and is said at its place alone.
        let words = said.and_then(|said| said.answer.as_ref());
        if words.is_some() || answer.choice.is_none() {
            let before = (shown.missing, shown.cut, shown.folded);
            shown.words("The words of the answer in force", words, fit);
            (shown.missing, shown.cut, shown.folded) = before;
        }
    }
    shown
}
