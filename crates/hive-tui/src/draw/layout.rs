//! Where each panel stands, and which columns of a row fit the width.
//!
//! The panels stand one under the other at every width: the head, NEEDS YOU, RUNS, then LIMITS and
//! TODAY side by side, then the key line. NEEDS YOU takes a row for each item up to
//! [`NEEDS_MOST`], LIMITS and TODAY a row for each line of LIMITS and at least three, and RUNS the
//! rest, scrolled to keep the selected row on the screen.
//!
//! A figure is never cut for a name. In every row the figures take their room first, each as wide
//! as its widest cell on the page, and a name (an account, a path of a project, an agent, a run)
//! takes what is left and is cut with the mark, keeping every letter it has room for: a path from
//! its middle, so that its last name stands ([`cut_path`]), the name of a node, an agent, a run, an
//! account or a model around the mark, with letters of its start and of its end, so that two names
//! that differ only at their end read apart ([`cut_name`]), and the names of one column on one page
//! together, each at the place of the mark nearest that rule's where it reads apart from every
//! other name of the column ([`Cuts`]), kept with the page for its names and their widths
//! ([`Kept`]), and the branches of a deep tree from their left, so that
//! the name of the card stands ([`cut_left`]). A name that would get fewer than
//! [`NAME_LEAST`] columns is left out, but for the tree, which keeps [`TREE_LEAST`]: a card keeps
//! its indent of two columns inside them, so that it never stands flush with its run. Where the
//! figures alone do not fit, they give way in the fixed order of [`GIVE_WAY`], the least needed
//! first, and a percent, a wait and a countdown go last. The agent time and the tasks of a run
//! stand after its figures on its own row, and where they do not fit there, they give way on that
//! row alone, the tasks first ([`TAIL_GIVE_WAY`]): they push no column out of every row. At 80
//! columns every figure of the first screen stands, but the tail of a run whose own figures are
//! wide, and the generation of the cards where the cost of a run is so wide, as
//! `$123.45 +12 unpriced`, that the figures give way: the cost of a run shares its column.
//!
//! The columns of a card ([`Column`]) are of three kinds ([`Kind`]): the figures of the first
//! screen, the names, and what stands only where room is left after the names, as the number of a
//! card and its requests. So 80 columns show the sketch of the page, and 120 and 200 show more.

use core::ops::ControlFlow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use ratatui::buffer::CellWidth;
use ratatui::style::Style;
use ratatui::text::Span;

/// The most rows of the NEEDS YOU panel: its items, and above them what the installation says of
/// itself. The inbox shows all items.
pub const NEEDS_MOST: u16 = 5;

/// The blank columns between two columns of a card.
pub const GAP: u16 = 2;

/// The fewest columns that a name is cut to: a name that would get fewer is left out.
pub const NAME_LEAST: u16 = 4;

/// A column of a card's row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Column {
    /// The branch and the name.
    Tree,
    /// Where it stands: `running`, `WAITING 12m`, `done`.
    State,
    /// Its duration.
    Duration,
    /// Its cost.
    Cost,
    /// Its tier, or its model.
    Tier,
    /// Its account.
    Account,
    /// Its generation, `g2`.
    Generation,
    /// Its cache, `warm 38m`.
    Cache,
    /// Its share of the context window, `ctx 41%`.
    Context,
    /// Its number in the tree, `#3`.
    Number,
    /// Its node.
    Node,
    /// Its harness, or `in-session`.
    Harness,
    /// Its requests, `212 req`.
    Requests,
}

/// How a column is given room.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A figure of the first screen: it takes its room first, as wide as its widest cell, and is
    /// never cut.
    Figure,
    /// A name: it takes what is left after the figures, in the order of [`PRIORITY`], and is cut.
    Name,
    /// What stands only where room is left after the names, whole.
    Extra,
}

impl Column {
    /// How the column is given room.
    pub fn kind(self) -> Kind {
        match self {
            Self::State
            | Self::Duration
            | Self::Cost
            | Self::Generation
            | Self::Cache
            | Self::Context => Kind::Figure,
            Self::Tree | Self::Tier | Self::Account => Kind::Name,
            Self::Number | Self::Node | Self::Harness | Self::Requests => Kind::Extra,
        }
    }
}

/// The columns of a card in the order they stand on the row.
pub const PRIORITY: &[Column] = &[
    Column::Tree,
    Column::State,
    Column::Duration,
    Column::Cost,
    Column::Tier,
    Column::Account,
    Column::Generation,
    Column::Cache,
    Column::Context,
    Column::Number,
    Column::Node,
    Column::Harness,
    Column::Requests,
];

/// The figures of a card in the order they give way where the figures alone do not fit, the least
/// needed first: the generation, the cost and the duration, then the share of the context (a
/// percent), the cache (a countdown) and the state (a wait) last.
pub const GIVE_WAY: &[Column] = &[
    Column::Generation,
    Column::Cost,
    Column::Duration,
    Column::Context,
    Column::Cache,
    Column::State,
];

/// The figures that the row of a run shares with its cards: it holds its own after them.
const RUN_FIGURES: [Column; 3] = [Column::State, Column::Duration, Column::Cost];

/// A figure that the row of a run holds after those it shares with its cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tail {
    /// The time of its agents, `agents 7h00m`.
    AgentTime,
    /// Its tasks, `tasks 4/6`.
    Tasks,
}

/// The figures of the tail of a run in the order they give way on its row where they do not fit
/// after its figures: the tasks first, then the agent time. The tail gives way on its own row and
/// never pushes a column out of every row.
pub const TAIL_GIVE_WAY: [Tail; 2] = [Tail::Tasks, Tail::AgentTime];

/// The columns that fit `width`, each with its width, in the order of [`PRIORITY`], with [`GAP`]
/// between two. A column with no cell on the page is left out. `tail` is the widest of what the
/// row of a run holds after its own figures: its agent time and its tasks.
///
/// The figures come first, each as wide as its widest cell, beside the tree at [`TREE_LEAST`]
/// columns, and where they do not fit, they give way in the order of [`GIVE_WAY`]. The tree then
/// takes what is left up to its widest, where the tail of every run still fits after its figures;
/// then the tier and the account, each whole where it fits, or cut to what is left where that is
/// [`NAME_LEAST`] columns or more; and then the number, the node, the harness and the requests,
/// each where it fits whole. The tail takes room from the tree down to [`TREE_LEAST`] and from no
/// figure: where it does not fit after the figures of its run, it gives way on that row alone, its
/// tasks first and then its agent time ([`TAIL_GIVE_WAY`]).
pub fn columns(width: u16, widest: &BTreeMap<Column, u16>, tail: u16) -> Vec<(Column, u16)> {
    let wide = |column: &Column| u32::from(widest.get(column).copied().unwrap_or(0));
    let present = |column: &&Column| widest.contains_key(*column);
    let tree_widest = widest.get(&Column::Tree).copied().unwrap_or(0);
    let tree_least = u32::from(tree_widest.min(TREE_LEAST));
    let width = u32::from(width);
    let tail = u32::from(tail);
    // The room that the figures take, each with the gap before it.
    let room = |figures: &[Column], only: &dyn Fn(&Column) -> bool| -> u32 {
        figures
            .iter()
            .filter(|column| only(column))
            .map(|column| wide(column) + u32::from(GAP))
            .sum()
    };
    let run_room = |figures: &[Column]| -> u32 {
        if tail == 0 {
            0
        } else {
            room(figures, &|column| RUN_FIGURES.contains(column)) + u32::from(GAP) + tail
        }
    };
    let mut figures: Vec<Column> = PRIORITY
        .iter()
        .filter(present)
        .filter(|column| column.kind() == Kind::Figure)
        .copied()
        .collect();
    for gone in GIVE_WAY {
        let need = tree_least + room(&figures, &|_| true);
        if need <= width {
            break;
        }
        figures.retain(|column| column != gone);
    }
    let figure_room = room(&figures, &|_| true);
    let tree = u32::from(tree_widest)
        .min(width.saturating_sub(figure_room))
        .min(width.saturating_sub(run_room(&figures)))
        .max(tree_least);
    let mut left = width.saturating_sub(tree + figure_room);
    let mut taken: BTreeMap<Column, u32> = figures
        .iter()
        .map(|column| (*column, wide(column)))
        .collect();
    if widest.contains_key(&Column::Tree) {
        taken.insert(Column::Tree, tree);
    }
    for kind in [Kind::Name, Kind::Extra] {
        for column in PRIORITY
            .iter()
            .filter(present)
            .filter(|column| column.kind() == kind && **column != Column::Tree)
        {
            let whole = wide(column) + u32::from(GAP);
            let given = if whole <= left {
                wide(column)
            } else if kind == Kind::Name && left >= u32::from(GAP + NAME_LEAST) {
                left - u32::from(GAP)
            } else {
                continue;
            };
            taken.insert(*column, given);
            left -= given + u32::from(GAP);
        }
    }
    PRIORITY
        .iter()
        .filter_map(|column| {
            taken
                .get(column)
                .map(|wide| (*column, u16::try_from(*wide).unwrap_or(u16::MAX)))
        })
        .collect()
}

/// The fewest columns of the tree: the name of a run is cut to them, and a card keeps two of them
/// for its indent and cuts its name to the rest.
pub const TREE_LEAST: u16 = 8;

/// Gives each grapheme of `text` in turn to `each`: where it starts, its letters, and the columns that
/// ratatui draws it in. This is the one measure of width of every list and panel, since the pen
/// draws with it: a sum over single characters is another one where a character changes the width
/// of the one before it, as U+FE0F does, and what stands at the end of a row was then left out of
/// the frame with no word. A control character is not drawn, and takes no column.
pub fn graphemes(text: &str, mut each: impl FnMut(usize, &str, u16) -> ControlFlow<()>) {
    let mut at = 0;
    // The graphemes of ratatui leave out those with a control character, which always ends one.
    for part in text.split_inclusive(char::is_control) {
        let drawn = part.trim_end_matches(char::is_control);
        for grapheme in Span::raw(drawn).styled_graphemes(Style::default()) {
            let letters = grapheme.symbol;
            if each(at, letters, letters.cell_width()).is_break() {
                return;
            }
            at += letters.len();
        }
        let control = &part[drawn.len()..];
        if !control.is_empty() && each(at, control, 0).is_break() {
            return;
        }
        at += control.len();
    }
}

/// Whether each of these bytes is a letter of one column, as most text of a page is.
fn is_ascii_drawn(text: &[u8]) -> bool {
    text.iter().all(|byte| matches!(byte, b' '..=b'~'))
}

/// The width of a text in columns of the terminal ([`graphemes`]): a wide character takes two, a
/// combining mark none.
pub fn width_of(text: &str) -> u16 {
    if is_ascii_drawn(text.as_bytes()) {
        return u16::try_from(text.len()).unwrap_or(u16::MAX);
    }
    let mut sum: u16 = 0;
    graphemes(text, |_, _, wide| {
        sum = sum.saturating_add(wide);
        ControlFlow::Continue(())
    });
    sum
}

/// The most columns that a terminal may draw a grapheme in, which ratatui draws in `wide`. Terminals do
/// not agree on a character past ASCII, as on a Greek or a Cyrillic letter, so each counts as two, as
/// in `hive answer`. One that knows no graphemes draws each character by itself.
fn most_of(letters: &str, wide: u16) -> u16 {
    let most = |letter: char| match width_of(letter.encode_utf8(&mut [0; 4])) {
        1 if !letter.is_ascii() => 2,
        columns => columns,
    };
    letters.chars().map(most).sum::<u16>().max(wide)
}

/// The most columns that a terminal may draw a text in. Whether words are in sight is decided by this
/// width and not by [`width_of`], so that a row can only seem longer than it is and never shorter.
pub fn most_width_of(text: &str) -> u16 {
    if text.is_ascii() {
        return width_of(text);
    }
    let mut sum: u16 = 0;
    graphemes(text, |_, letters, wide| {
        sum = sum.saturating_add(most_of(letters, wide));
        ControlFlow::Continue(())
    });
    sum
}

/// The longest start of `text` that no terminal draws in more than `room` columns
/// ([`most_width_of`]), never inside a grapheme.
pub fn most_start_of(text: &str, room: u16) -> &str {
    if text.is_ascii() {
        return start_of(text, room);
    }
    let mut end = 0;
    let mut used: u16 = 0;
    graphemes(text, |at, letters, wide| {
        used = used.saturating_add(most_of(letters, wide));
        if used > room {
            return ControlFlow::Break(());
        }
        end = at + letters.len();
        ControlFlow::Continue(())
    });
    &text[..end]
}

/// The longest start of `text` within `room` columns, never inside a grapheme. It keeps every
/// letter it has room for, so that two names that differ early read apart as far as they can.
pub fn start_of(text: &str, room: u16) -> &str {
    // The letter after the end is read as well, since one that is not of ASCII may join the last.
    let most = text.len().min(usize::from(room));
    if is_ascii_drawn(&text.as_bytes()[..text.len().min(most + 1)]) {
        return &text[..most];
    }
    let mut end = 0;
    let mut used: u16 = 0;
    graphemes(text, |at, letters, wide| {
        used = used.saturating_add(wide);
        if used > room {
            return ControlFlow::Break(());
        }
        end = at + letters.len();
        ControlFlow::Continue(())
    });
    &text[..end]
}

/// The first grapheme of `text`, which is empty where the text is.
pub fn first_of(text: &str) -> &str {
    let mut end = 0;
    graphemes(text, |_, letters, _| {
        end = letters.len();
        ControlFlow::Break(())
    });
    &text[..end]
}

/// The text cut to `width` columns: as much of its start as fits before the mark `~`
/// ([`start_of`]), and the mark right after it. A wide character that would stand across the end
/// is left out.
pub fn cut(text: &str, width: u16) -> String {
    if width_of(text) <= width {
        return text.to_owned();
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    format!("{}~", start_of(text, room))
}

/// The words of `text` in lines of at most `room` columns on every terminal ([`most_width_of`]). A line breaks at a blank, and a word that
/// is wider than the room breaks inside itself. Every control character and every end of a line
/// reads as a blank, so a text that came over the wire moves nothing on the screen.
pub fn wrap(text: &str, room: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        let mut rest = word;
        while !rest.is_empty() {
            let gap = u16::from(!line.is_empty());
            let wide = most_width_of(&line).saturating_add(gap);
            if wide.saturating_add(most_width_of(rest)) <= room {
                if gap == 1 {
                    line.push(' ');
                }
                line.push_str(rest);
                break;
            }
            if !line.is_empty() {
                lines.push(core::mem::take(&mut line));
                continue;
            }
            // A word wider than a line, of which at least one grapheme goes on each.
            let first = first_of(rest).len();
            let (start, end) = rest.split_at(most_start_of(rest, room).len().max(first));
            lines.push(start.to_owned());
            rest = end;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A path cut to `width` columns from its middle, so that its last name stands: as much of its
/// start as fits ([`start_of`]), the mark, and the last name with the `/` before it, as
/// `client-projects~/payments-service`. A text with no `/`, and a last name that does not fit
/// beside the mark, are cut at their end ([`cut`]).
pub fn cut_path(path: &str, width: u16) -> String {
    if width_of(path) <= width {
        return path.to_owned();
    }
    let Some((head, last)) = path.rsplit_once('/') else {
        return cut(path, width);
    };
    let tail = format!("/{last}");
    let Some(room) = width.checked_sub(width_of(&tail).saturating_add(1)) else {
        return cut(last, width);
    };
    format!("{}~{tail}", start_of(head, room))
}

/// The longest end of `text` within `room` columns, never inside a grapheme: a mark that combines
/// with a character that did not fit goes with it.
pub fn end_of(text: &str, room: u16) -> &str {
    end_by(text, room, |_, wide| wide)
}

/// The longest end of `text` that no terminal draws in more than `room` columns ([`most_width_of`]),
/// never inside a grapheme. A line of a question that ends with what is typed keeps this much of it:
/// one that may be cut takes no key.
pub fn most_end_of(text: &str, room: u16) -> &str {
    end_by(text, room, most_of)
}

/// The longest end of `text` within `room` columns, where `measure` gives those of a grapheme from its
/// letters and the columns that ratatui draws it in.
fn end_by(text: &str, room: u16, measure: impl Fn(&str, u16) -> u16) -> &str {
    let mut all = Vec::new();
    graphemes(text, |at, letters, wide| {
        all.push((at, measure(letters, wide)));
        ControlFlow::Continue(())
    });
    let mut start = text.len();
    let mut used: u16 = 0;
    for (at, wide) in all.into_iter().rev() {
        used = used.saturating_add(wide);
        if used > room {
            break;
        }
        // What takes no column shows nothing at the start of what is kept.
        if wide > 0 || at == 0 {
            start = at;
        }
    }
    &text[start..]
}

/// A name, of an agent, a run, an account, a model or a node, cut to `width` columns around the
/// mark `~`, so that two names that differ only at their end read apart: letters of its start
/// before the mark and of its end after it. The end is given at least half of the columns beside
/// the mark, and more where its last word fits whole with a letter of the start before the mark,
/// and the start keeps every letter that it has room for in the rest. The last word is what
/// follows the last `-` or `_` of the name, with that mark, or else the run of digits that it ends
/// in. So `reviewer-payments` and `reviewer-refunds` read `re~nts` and `re~nds` in six columns,
/// `developer1` and `developer2` read `de~er1` and `de~er2`, and `agent-1999` reads `ag~-1999` in
/// eight.
pub fn cut_name(name: &str, width: u16) -> String {
    if width_of(name) <= width {
        return name.to_owned();
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    let (start, end) = cut_at(name, room, end_room(name, room));
    format!("{start}~{end}")
}

/// The columns that the rule of a name gives the end of `name` in the `room` columns beside the
/// mark: half of them, and more where its last word fits whole with a letter of the start.
fn end_room(name: &str, room: u16) -> u16 {
    let digits = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let words = [
        name.rfind(['-', '_']).map(|at| &name[at..]),
        Some(&name[digits..]),
    ];
    let last = words
        .into_iter()
        .flatten()
        .map(width_of)
        .filter(|wide| *wide < room)
        .max()
        .unwrap_or(0);
    room.div_ceil(2).max(last)
}

/// The start and the end of `name` around a mark in `room` columns, its end given `end` of them:
/// the longest end within them, and the longest start within what the end leaves.
fn cut_at(name: &str, room: u16, end: u16) -> (&str, &str) {
    let end = end_of(name, end);
    (start_of(name, room - width_of(end)), end)
}

/// Whether a cut of a name to `start`, the mark and `end` could stand for `other`: `other` starts
/// with that start and ends with that end, and the mark stands for at least one of its letters.
fn reads_as(start: &str, end: &str, other: &str) -> bool {
    other.len() > start.len() + end.len() && other.starts_with(start) && other.ends_with(end)
}

/// The names of a column in the order of their letters, and in the order of their letters read
/// from their end, so that the names that a cut could stand for are found among those that start
/// with its start or those that end with its end, whichever are fewer, and a page of many cards
/// never reads every name for every place of every mark.
struct Index<'a> {
    /// The names in the order of their letters.
    starts: Vec<&'a str>,
    /// The names in the order of their letters read from their end, each with its letters so read.
    ends: Vec<(String, &'a str)>,
}

impl<'a> Index<'a> {
    /// The index of these names.
    fn new(names: &BTreeSet<&'a str>) -> Self {
        let starts: Vec<&str> = names.iter().copied().collect();
        let mut ends: Vec<(String, &str)> = names
            .iter()
            .map(|name| (name.chars().rev().collect(), *name))
            .collect();
        ends.sort_unstable();
        Self { starts, ends }
    }

    /// How many names but `name` a cut to `start`, the mark and `end` could stand for.
    fn reads(&self, name: &str, start: &str, end: &str) -> usize {
        let from = self.starts.partition_point(|other| *other < start);
        let starting = &self.starts[from..];
        let starting = &starting[..starting.partition_point(|other| other.starts_with(start))];
        let back: String = end.chars().rev().collect();
        let from = self
            .ends
            .partition_point(|(other, _)| other.as_str() < back.as_str());
        let ending = &self.ends[from..];
        let ending = &ending[..ending.partition_point(|(other, _)| other.starts_with(&back))];
        let counts = |other: &str| other != name && reads_as(start, end, other);
        if starting.len() <= ending.len() {
            starting.iter().filter(|other| counts(other)).count()
        } else {
            ending
                .iter()
                .map(|(_, other)| other)
                .filter(|other| counts(other))
                .count()
        }
    }
}

/// The names of one column on one page, cut together, each to the columns of its own cell.
///
/// No rule for one cell tells every pair of names apart, so a name that does not fit is cut where
/// it reads apart from every other name of the column: by the rule of a name ([`cut_name`]) where
/// that cut reads apart, else at the place of the mark within its room that reads apart, the place
/// nearest that of the rule of a name first, and of two as near the one with more of the start. A
/// cut reads as another name where that name starts with the letters before the mark and ends with
/// those after it. Only where no place reads apart from every other name does a name read as
/// another, and it then reads as the fewest others that it can. The cut of each name depends on the
/// names of the column alone, and not on their order or on how the others are cut.
#[derive(Clone, Debug, Default)]
pub struct Cuts {
    /// The cell of each name that does not fit, by its name and the columns of its cell.
    cells: BTreeMap<(String, u16), String>,
}

impl Cuts {
    /// The names of one column, each with the columns of its cell, cut together. A name that
    /// stands whole in its cell is given with its own width, so that the others read apart from it.
    pub fn new<'a>(names: impl IntoIterator<Item = (&'a str, u16)>) -> Self {
        let names: BTreeSet<(&str, u16)> = names.into_iter().collect();
        let distinct: BTreeSet<&str> = names.iter().map(|(name, _)| *name).collect();
        let index = Index::new(&distinct);
        let mut cells = BTreeMap::new();
        for (name, width) in names {
            if width_of(name) <= width {
                continue;
            }
            let Some(room) = width.checked_sub(1) else {
                continue;
            };
            // The cut of the rule of a name, and the place of its mark.
            let first = cut_at(name, room, end_room(name, room));
            let first_place = width_of(first.0);
            let chosen = (0..=room)
                .map(|end| cut_at(name, room, end))
                .min_by_key(|cut| {
                    let (start, end) = *cut;
                    let place = width_of(start);
                    (
                        index.reads(name, start, end),
                        place.abs_diff(first_place),
                        *cut != first,
                        core::cmp::Reverse(place),
                        core::cmp::Reverse(width_of(end)),
                    )
                });
            if let Some((start, end)) = chosen {
                cells.insert((name.to_owned(), width), format!("{start}~{end}"));
            }
        }
        Self { cells }
    }

    /// The cell of `name` in `width` columns: as its column cut it, or by the rule of a name alone
    /// where the column does not hold it.
    pub fn cut(&self, name: &str, width: u16) -> String {
        self.cells
            .get(&(name.to_owned(), width))
            .cloned()
            .unwrap_or_else(|| cut_name(name, width))
    }
}

/// The most columns of names whose cuts [`Kept`] keeps: the columns of a frame and of its inbox,
/// and those of a few frames before it whose folds or size were other.
pub const KEPT_MOST: usize = 16;

/// The cuts of the columns of names of a page, kept with the page (`crate::page::Page::cuts`).
///
/// To cut a column of many names that share their start and their end costs more than a frame
/// may: a thousand cards cost a few hundred milliseconds. So the cuts of a column are made once
/// for its names and the widths of their cells, and made again only where one of them changes: a
/// new name, a fold that moves the room of a column, or a new size. A key, the tick of a minute
/// and a live frame that brings the same names cost no new cuts: a page made from new answers
/// takes the cuts kept by the page before it. A column is known by its names and their widths
/// alone, so a cut that is kept is the one that [`Cuts::new`] would make, whatever page asks it.
/// The last [`KEPT_MOST`] columns asked are kept.
#[derive(Clone, Default)]
pub struct Kept {
    kept: Arc<Mutex<Columns>>,
}

/// The names of a column with the widths of their cells, in their order.
type Names = Vec<(String, u16)>;

/// The columns that [`Kept`] keeps.
#[derive(Default)]
struct Columns {
    /// Each column by its names with the widths of their cells, the one asked last at the end.
    columns: Vec<(Names, Arc<Cuts>)>,
    /// How many columns were cut, since the first page that kept them.
    made: u64,
}

impl Kept {
    /// The cuts of the column of these names, each with the columns of its cell: those kept where
    /// the same names were cut in the same widths, or else made now ([`Cuts::new`]) and kept.
    pub fn cuts<'a>(&self, names: impl IntoIterator<Item = (&'a str, u16)>) -> Arc<Cuts> {
        let names: BTreeSet<(&str, u16)> = names.into_iter().collect();
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let same = |held: &[(String, u16)]| {
            held.len() == names.len()
                && held
                    .iter()
                    .zip(&names)
                    .all(|((name, width), (other, wide))| name == other && width == wide)
        };
        if let Some(at) = kept.columns.iter().position(|(held, _)| same(held)) {
            let column = kept.columns.remove(at);
            let cuts = Arc::clone(&column.1);
            kept.columns.push(column);
            return cuts;
        }
        let cuts = Arc::new(Cuts::new(names.iter().copied()));
        let held = names
            .iter()
            .map(|(name, width)| ((*name).to_owned(), *width))
            .collect();
        kept.columns.push((held, Arc::clone(&cuts)));
        if kept.columns.len() > KEPT_MOST {
            kept.columns.remove(0);
        }
        kept.made += 1;
        cuts
    }

    /// How many columns were cut, since the first page that kept them: a frame that costs no new
    /// cuts leaves it as it was.
    pub fn made(&self) -> u64 {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .made
    }
}

/// The cuts kept with a page are no figure of the page: two pages of the same figures are equal,
/// whatever cuts each keeps.
impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Kept {}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_struct("Kept")
            .field("columns", &kept.columns.len())
            .field("made", &kept.made)
            .finish()
    }
}

/// The text cut to `width` columns from its left, never inside a character, with `~` as its first
/// column where it was cut: the end stands.
pub fn cut_left(text: &str, width: u16) -> String {
    if width_of(text) <= width {
        return text.to_owned();
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    let end = end_of(text, room);
    let blanks = " ".repeat(usize::from(room.saturating_sub(width_of(end))));
    format!("~{blanks}{end}")
}

/// A rectangle of cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Area {
    /// The first column.
    pub x: u16,
    /// The first row.
    pub y: u16,
    /// The columns.
    pub width: u16,
    /// The rows.
    pub height: u16,
}

/// Where each panel stands. Each panel but the head and the key line starts with its title on
/// the border above it; LIMITS and TODAY share the column of the border between them, and end with
/// the border below them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Areas {
    /// The head.
    pub head: Area,
    /// NEEDS YOU.
    pub needs: Area,
    /// RUNS.
    pub runs: Area,
    /// LIMITS.
    pub limits: Area,
    /// TODAY.
    pub today: Area,
    /// The key line.
    pub keys: Area,
}

/// The panels on a screen of this size, for this many needs-you items and lines of LIMITS, or
/// `None` under [`super::NARROWEST`] columns or [`super::LOWEST`] rows.
pub fn areas(width: u16, height: u16, needs: u16, accounts: u16) -> Option<Areas> {
    if width < super::NARROWEST || height < super::LOWEST {
        return None;
    }
    // The head, the title of NEEDS YOU, the title of RUNS, the title of LIMITS and TODAY, their
    // bottom border, and the key line.
    let fixed: u16 = 6;
    let needs = needs.clamp(1, NEEDS_MOST);
    let accounts = accounts
        .max(BOTTOM_LEAST)
        .min(height.saturating_sub(fixed + needs + RUNS_LEAST));
    let runs = height - fixed - needs - accounts;
    let half = width / 2;
    let below = 1 + 1 + needs + 1 + runs;
    Some(Areas {
        head: Area {
            x: 0,
            y: 0,
            width,
            height: 1,
        },
        needs: Area {
            x: 0,
            y: 1,
            width,
            height: 1 + needs,
        },
        runs: Area {
            x: 0,
            y: 2 + needs,
            width,
            height: 1 + runs,
        },
        limits: Area {
            x: 0,
            y: below,
            width: half + 1,
            height: accounts + 2,
        },
        today: Area {
            x: half,
            y: below,
            width: width - half,
            height: accounts + 2,
        },
        keys: Area {
            x: 0,
            y: height - 1,
            width,
            height: 1,
        },
    })
}

/// The fewest rows of LIMITS and TODAY.
pub const BOTTOM_LEAST: u16 = 3;

/// The fewest rows that RUNS keeps where the accounts are many.
pub const RUNS_LEAST: u16 = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    /// Texts that a sum over single characters counts otherwise than they are drawn, among others: a
    /// letter that some terminals draw in two columns, a
    /// digit and a heart with U+FE0F, a joined family, a skin tone, a flag, a mark that combines,
    /// the parts of a syllable, a sound mark of half a width, and a control character.
    const DRAWN: [&str; 18] = [
        "a",
        "\u{e9}",
        "\u{416}",
        " ",
        "-",
        "\u{301}",
        "\u{6f22}",
        "\u{ff21}",
        "1\u{fe0f}",
        "\u{2764}\u{fe0f}",
        "\u{1f468}\u{200d}\u{1f469}",
        "\u{1f44d}\u{1f3fd}",
        "\u{1f1e7}\u{1f1ec}",
        "\u{1100}\u{1161}",
        "\u{1161}",
        "\u{ff76}\u{ff9e}",
        "\u{7}",
        "\u{915}\u{94d}\u{937}",
    ];

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_figure_is_never_cut_for_a_name_and_the_figures_give_way_in_their_order(
            screen in super::super::NARROWEST..=320u16,
            tree in 1u16..120,
            state in 3u16..24,
            duration in 3u16..7,
            cost in 5u16..28,
            others in proptest::collection::vec(proptest::option::of(1u16..40), 9),
            tail in proptest::option::of(10u16..30),
        ) {
            let mut widest = BTreeMap::from([
                (Column::Tree, tree),
                (Column::State, state),
                (Column::Duration, duration),
                (Column::Cost, cost),
            ]);
            for (column, wide) in PRIORITY[4..].iter().zip(&others) {
                if let Some(wide) = wide {
                    widest.insert(*column, *wide);
                }
            }
            let tail = tail.unwrap_or(0);
            // The table of the runs panel: the screen less its borders, its blanks and the marker.
            let width = screen - 6;
            let taken = columns(width, &widest, tail);
            let wide_of = |column: Column| taken.iter().find(|(taken, _)| *taken == column).map(|(_, wide)| *wide);
            let order: Vec<Column> = taken.iter().map(|(column, _)| *column).collect();
            let mut sorted = order.clone();
            sorted.sort_by_key(|column| PRIORITY.iter().position(|place| place == column));
            prop_assert_eq!(&order, &sorted, "the columns stand in the order of the row");
            let used: u16 = taken.iter().map(|(_, wide)| *wide).sum::<u16>()
                + GAP * u16::try_from(taken.len().saturating_sub(1)).expect("a few columns");
            prop_assert!(used <= width, "{used} columns on a table of {width}");
            let figure_room = |figures: &[Column]| -> u16 {
                figures.iter().map(|column| widest[column] + GAP).sum()
            };
            let run_room = |figures: &[Column]| -> u16 {
                let shared: Vec<Column> = figures.iter().copied().filter(|column| RUN_FIGURES.contains(column)).collect();
                if tail == 0 { 0 } else { figure_room(&shared) + GAP + tail }
            };
            let kept: Vec<Column> = PRIORITY.iter().copied().filter(|column| column.kind() == Kind::Figure && wide_of(*column).is_some()).collect();
            for (column, wide) in &taken {
                prop_assert!(*wide <= widest[column], "{column:?} is wider than its cells");
                if column.kind() != Kind::Name {
                    prop_assert_eq!(*wide, widest[column], "{:?} stands whole", column);
                }
            }
            let tree_wide = wide_of(Column::Tree).expect("the tree stands");
            prop_assert!(tree_wide >= tree.min(TREE_LEAST), "the tree keeps {} columns", TREE_LEAST);
            if run_room(&kept) + tree.min(TREE_LEAST) <= width {
                prop_assert!(run_room(&kept) + tree_wide <= width, "the tree leaves the tail of a run its room");
            }
            // The figures left out are the first of the order in which they give way, and the
            // last of them left out would not have fitted beside the tree at its least, whatever
            // the tail of a run: the tail gives way on its own row.
            let gone: Vec<Column> = PRIORITY.iter().copied().filter(|column| column.kind() == Kind::Figure && widest.contains_key(column) && wide_of(*column).is_none()).collect();
            let first: Vec<Column> = GIVE_WAY.iter().copied().filter(|column| widest.contains_key(column)).take(gone.len()).collect();
            let mut gone_sorted = gone.clone();
            gone_sorted.sort_by_key(|column| GIVE_WAY.iter().position(|place| place == column));
            prop_assert_eq!(&gone_sorted, &first, "the figures give way in their order");
            if let Some(last) = first.last() {
                let mut back = kept.clone();
                back.push(*last);
                prop_assert!(tree.min(TREE_LEAST) + figure_room(&back) > width, "{:?} would have fitted", last);
            }
            // A name and what stands only where room is left are left out only where they would
            // not have fitted, and a name is cut only to what is left.
            for (column, wide) in &widest {
                match (column.kind(), wide_of(*column)) {
                    (Kind::Name, None) => prop_assert!(used + GAP + (*wide).min(NAME_LEAST) > width, "{:?} would have fitted", column),
                    (Kind::Extra, None) => prop_assert!(used + GAP + *wide > width, "{:?} would have fitted", column),
                    (Kind::Name, Some(given)) if given < *wide && *column != Column::Tree => {
                        prop_assert!(given >= NAME_LEAST, "{:?} is cut to {} columns or more", column, NAME_LEAST);
                    }
                    _ => {}
                }
            }
            if tree_wide < tree && gone.is_empty() {
                let room_left = width - used;
                prop_assert!(room_left < GAP || run_room(&kept) + tree_wide + 1 > width, "the tree is cut only for the figures and the tail");
            }
            let drawn = crate::draw::tests::sample_text(screen, 40);
            for line in drawn.lines() {
                prop_assert!(width_of(line) <= screen, "a row of {} columns on {screen}: {line:?}", width_of(line));
            }
            for figure in ["3h00m", "$18.40", "needs you", "WAITING 12m", "$4.00"] {
                prop_assert!(drawn.contains(figure), "{figure} stands at {screen} columns:\n{drawn}");
            }
        }

        #[test]
        fn a_text_is_as_wide_as_it_is_drawn_and_no_end_of_it_is_left_out(
            parts in proptest::collection::vec(proptest::sample::select(DRAWN.to_vec()), 0..12),
            room in 1u16..24,
        ) {
            let text = parts.concat();
            let drawn = |text: &str, room: u16| {
                let mut buffer = Buffer::empty(Rect::new(0, 0, 64, 1));
                let (end, _) = buffer.set_stringn(0, 0, text, usize::from(room), Style::default());
                (end, (0..end).map(|x| buffer[(x, 0)].symbol().to_owned()).collect::<Vec<_>>())
            };
            prop_assert_eq!(width_of(&text), drawn(&text, 64).0, "{:?}", &text);
            // What fits by this measure is drawn to its end in that room, and one grapheme more
            // is not.
            let start = start_of(&text, room);
            prop_assert_eq!(drawn(start, room), drawn(start, 64), "{:?} in {}", start, room);
            let more = start.len() + first_of(&text[start.len()..]).len();
            prop_assert!(more == start.len() || width_of(&text[..more]) > room);
            let end = end_of(&text, room);
            prop_assert!(width_of(end) <= room && text.ends_with(end));
            prop_assert!(most_width_of(&text) >= width_of(&text), "{:?}", &text);
            let start = most_start_of(&text, room);
            prop_assert!(most_width_of(start) <= room && text.starts_with(start));
            let more = start.len() + first_of(&text[start.len()..]).len();
            prop_assert!(more == start.len() || most_width_of(&text[..more]) > room);
            let end = most_end_of(&text, room);
            prop_assert!(most_width_of(end) <= room && text.ends_with(end));
            // One grapheme more, with what takes no column before it, has no room.
            let before = &text[..text.len() - end.len()];
            let mut last = None;
            graphemes(before, |at, letters, wide| {
                if most_of(letters, wide) > 0 {
                    last = Some(at);
                }
                ControlFlow::Continue(())
            });
            prop_assert!(last.is_none_or(|at| most_width_of(&text[at..]) > room), "{:?} in {}", &text, room);
            for line in wrap(&text, room.max(3)) {
                // One grapheme alone may take more than so narrow a room.
                let alone = first_of(&line).len() == line.len();
                prop_assert!(alone || most_width_of(&line) <= room.max(3), "{:?} in {}", line, room);
                prop_assert_eq!(drawn(&line, room.max(3)), drawn(&line, 64), "{:?} in {}", line, room);
            }
        }

        #[test]
        fn a_name_of_wide_characters_is_cut_at_a_column_and_never_inside_a_character(
            chars in proptest::collection::vec(
                proptest::sample::select(vec!['a', 'Z', '7', '-', '\u{e9}', '\u{6f22}', '\u{5b57}', '\u{ff21}', '\u{301}']),
                0..30,
            ),
            width in 0u16..40,
        ) {
            let name: String = chars.iter().collect();
            let cut_name = cut(&name, width);
            prop_assert!(width_of(&cut_name) <= width, "{cut_name:?} is wider than {width}");
            if width_of(&name) <= width {
                prop_assert_eq!(&cut_name, &name, "a name that fits is not cut");
            } else if width > 0 {
                prop_assert!(cut_name.ends_with('~'), "{cut_name:?} is marked as cut");
                let kept = &cut_name[..cut_name.len() - 1];
                prop_assert!(name.starts_with(kept), "{kept:?} is the start of {name:?}, whole characters");
                // It keeps the longest start that fits, every letter that it has room for.
                let longest = (0..=name.len())
                    .filter(|end| name.is_char_boundary(*end))
                    .map(|end| &name[..end])
                    .rfind(|start| width_of(start) < width);
                prop_assert_eq!(Some(kept), longest, "{:?} keeps every letter it has room for", cut_name);
            } else {
                prop_assert_eq!(&cut_name, "");
            }
        }

        #[test]
        fn a_path_is_cut_from_its_middle_so_that_its_last_name_stands(
            names in proptest::collection::vec(
                proptest::collection::vec(proptest::sample::select(vec!['a', 'q', '-', '\u{e9}', '\u{6f22}']), 1..20),
                1..6,
            ),
            width in 0u16..60,
        ) {
            let names: Vec<String> = names.into_iter().map(|name| name.into_iter().collect()).collect();
            let path = names.join("/");
            let last = format!("/{}", names[names.len() - 1]);
            let cut_path = cut_path(&path, width);
            prop_assert!(width_of(&cut_path) <= width, "{cut_path:?} is wider than {width}");
            if width_of(&path) <= width {
                prop_assert_eq!(&cut_path, &path, "a path that fits is not cut");
            } else if names.len() > 1 && width_of(&last) < width {
                prop_assert!(cut_path.ends_with(&format!("~{last}")), "{cut_path:?} keeps {last:?} after the mark");
                let kept = &cut_path[..cut_path.len() - last.len() - 1];
                prop_assert!(path.starts_with(kept), "{kept:?} is the start of {path:?}");
                prop_assert!(width_of(kept) + 1 + width_of(&last) <= width);
            } else {
                let name = &names[names.len() - 1];
                prop_assert_eq!(&cut_path, &cut(name, width), "a last name that does not fit is cut at its end");
            }
        }

        #[test]
        fn a_name_is_cut_around_the_mark_with_its_start_and_its_end(
            words in proptest::collection::vec(
                proptest::collection::vec(proptest::sample::select(vec!['a', 'q', '7', '\u{e9}', '\u{6f22}', '\u{301}']), 1..20),
                1..5,
            ),
            joins in proptest::collection::vec(proptest::sample::select(vec!['-', '_']), 4),
            digits in proptest::option::of(1u32..100_000),
            width in 0u16..50,
        ) {
            let mut name = words[0].iter().collect::<String>();
            for (word, join) in words[1..].iter().zip(&joins) {
                name.push(*join);
                name.extend(word);
            }
            if let Some(digits) = digits {
                name.push_str(&digits.to_string());
            }
            let cut = cut_name(&name, width);
            prop_assert!(width_of(&cut) <= width, "{cut:?} is wider than {width}");
            if width_of(&name) <= width {
                prop_assert_eq!(&cut, &name, "a name that fits is not cut");
            } else if width == 0 {
                prop_assert_eq!(&cut, "");
            } else {
                let room = width - 1;
                let (start, end) = cut.split_once('~').expect("the mark");
                prop_assert!(name.starts_with(start) && name.ends_with(end), "{cut:?} holds a start and an end of {name:?}");
                // The end takes at least half the columns beside the mark, but for a column that a
                // wide character would stand across.
                prop_assert!(width_of(end) + 1 >= room.div_ceil(2), "{cut:?}: the end is given half of {room}");
                // A last word that fits with a letter of the start stands whole.
                let mark = name.rfind(['-', '_']).map(|at| &name[at..]);
                let run = &name[name.trim_end_matches(|c: char| c.is_ascii_digit()).len()..];
                for last in mark.into_iter().chain([run]) {
                    if !last.is_empty() && width_of(last) < room {
                        prop_assert!(end.ends_with(last), "{cut:?} keeps {last:?} whole");
                    }
                }
                prop_assert_eq!(start, start_of(&name, room - width_of(end)), "{:?} keeps every letter of the start it has room for", cut);
            }
        }

        #[test]
        fn two_names_that_differ_only_at_their_end_read_apart(
            start in proptest::collection::vec(proptest::sample::select(vec!['a', 'q', '-', '_', '7', '\u{e9}', '\u{6f22}']), 0..30),
            ends in (1usize..=2).prop_flat_map(|length| {
                let end = proptest::collection::vec(proptest::sample::select(vec!['a', 'b', 's', '1', '2', '-']), length);
                (end.clone(), end)
            }),
            width in 5u16..50,
        ) {
            let start: String = start.into_iter().collect();
            let (one, other) = ends;
            prop_assume!(one != other);
            let one = format!("{start}{}", one.into_iter().collect::<String>());
            let other = format!("{start}{}", other.into_iter().collect::<String>());
            let (cut_one, cut_other) = (cut_name(&one, width), cut_name(&other, width));
            prop_assert!(width_of(&cut_one) <= width && width_of(&cut_other) <= width);
            prop_assert_ne!(&cut_one, &cut_other, "{:?} and {:?} read alike in {} columns", one, other, width);
        }

        #[test]
        fn names_of_one_column_read_apart_wherever_a_place_of_the_mark_tells_them_apart(
            start in proptest::collection::vec(proptest::sample::select(vec!['r', 'e', '-', '\u{6f22}']), 0..6),
            middle in proptest::collection::vec(proptest::sample::select(vec!['p', 'a', '-', '_']), 0..6),
            end in proptest::collection::vec(proptest::sample::select(vec!['e', 'r', 's', '1', '-']), 0..6),
            parts in proptest::collection::vec(
                (
                    proptest::collection::vec(proptest::sample::select(vec!['a', 'b', 'w', '1', '-', '\u{e9}']), 0..4),
                    proptest::collection::vec(proptest::sample::select(vec!['a', 'b', 'w', '2', '_', '\u{5b57}']), 0..4),
                ),
                2..7,
            ),
            width in 1u16..24,
            wider in proptest::collection::vec(0u16..=2, 7),
        ) {
            // Names that share a start, a middle and an end, and differ around them, each with the
            // columns of its cell: one width for the column, and a column or two more for some, as
            // a card at the root has beside a worker.
            let (start, middle, end): (String, String, String) = (
                start.into_iter().collect(),
                middle.into_iter().collect(),
                end.into_iter().collect(),
            );
            let set: Vec<(String, u16)> = parts
                .iter()
                .zip(&wider)
                .map(|((one, two), more)| {
                    let one: String = one.iter().collect();
                    let two: String = two.iter().collect();
                    (format!("{start}{one}{middle}{two}{end}"), width + more)
                })
                .collect();
            let cuts = Cuts::new(set.iter().map(|(name, width)| (name.as_str(), *width)));
            let names: BTreeSet<&str> = set.iter().map(|(name, _)| name.as_str()).collect();
            // The other names that a start and an end around the mark could stand for.
            let reads = |name: &str, start: &str, end: &str| -> Vec<&str> {
                names
                    .iter()
                    .copied()
                    .filter(|other| *other != name && other.len() > start.len() + end.len() && other.starts_with(start) && other.ends_with(end))
                    .collect()
            };
            // Every cut of a name within its room: a start and an end of it, around the mark.
            let every_cut = |name: &str, room: u16| -> Vec<(String, String)> {
                let bounds: Vec<usize> = name.char_indices().map(|(at, _)| at).chain([name.len()]).collect();
                let mut all = Vec::new();
                for &one in &bounds {
                    for &two in &bounds {
                        if one < two && width_of(&name[..one]) + width_of(&name[two..]) <= room {
                            all.push((name[..one].to_owned(), name[two..].to_owned()));
                        }
                    }
                }
                all
            };
            let mut cells = BTreeMap::new();
            for (name, width) in &set {
                let cell = cuts.cut(name, *width);
                prop_assert!(width_of(&cell) <= *width, "{cell:?} is wider than {width}");
                if width_of(name) <= *width {
                    prop_assert_eq!(&cell, name, "a name that fits stands whole");
                    continue;
                }
                let room = width - 1;
                let (kept, ended) = cell.split_once('~').expect("the mark");
                prop_assert!(name.starts_with(kept) && name.ends_with(ended), "{:?} holds a start and an end of {:?}", cell, name);
                prop_assert_eq!(kept, start_of(name, room - width_of(ended)), "{:?} keeps every letter of its start that it has room for", cell);
                // It reads as the fewest other names that any cut within its room reads as: as
                // none where one cut reads apart from every other name of the column.
                let fewest = every_cut(name, room).iter().map(|(one, two)| reads(name, one, two).len()).min().unwrap_or(0);
                prop_assert_eq!(reads(name, kept, ended).len(), fewest, "{:?} of {:?} reads as {:?} in the column {:?}", cell, name, reads(name, kept, ended), set);
                // The rule of a name stands where it reads as no more, and else the place of the
                // mark nearest its place.
                let first = cut_name(name, *width);
                let (first_start, first_end) = first.split_once('~').expect("the mark");
                let place = |start: &str| width_of(start).abs_diff(width_of(first_start));
                if reads(name, first_start, first_end).len() == fewest {
                    prop_assert_eq!(&cell, &first, "the rule of a name stands where it reads apart");
                }
                for other in 0..=room {
                    let other_end = end_of(name, other);
                    let other_start = start_of(name, room - width_of(other_end));
                    if reads(name, other_start, other_end).len() == fewest {
                        prop_assert!(place(kept) <= place(other_start), "{:?} is no nearer the place of {:?} than {:?}~{:?}", cell, first, other_start, other_end);
                    }
                }
                cells.insert(name.as_str(), (cell.clone(), fewest));
            }
            // So two names read apart wherever a cut within the room tells one of them apart from
            // every other name of the column.
            for (one, (cell, fewest)) in &cells {
                if *fewest == 0 {
                    for (other, (other_cell, _)) in &cells {
                        if one != other {
                            prop_assert_ne!(cell, other_cell, "{:?} and {:?} read alike", one, other);
                        }
                    }
                }
            }
        }

        #[test]
        fn a_text_cut_from_its_left_keeps_its_end(
            chars in proptest::collection::vec(
                proptest::sample::select(vec!['a', '|', '-', '`', ' ', '\u{6f22}', '\u{301}']),
                0..40,
            ),
            width in 0u16..30,
        ) {
            let text: String = chars.iter().collect();
            let cut_text = cut_left(&text, width);
            prop_assert!(width_of(&cut_text) <= width, "{cut_text:?} is wider than {width}");
            if width_of(&text) <= width {
                prop_assert_eq!(&cut_text, &text, "a text that fits is not cut");
            } else if width > 0 {
                prop_assert_eq!(width_of(&cut_text), width, "a cut text fills its columns");
                prop_assert!(cut_text.starts_with('~'), "{cut_text:?} is marked as cut");
                let kept = cut_text[1..].trim_start_matches(' ');
                prop_assert!(text.ends_with(kept), "{kept:?} is the end of {text:?}");
            } else {
                prop_assert_eq!(&cut_text, "");
            }
        }
    }

    #[test]
    fn words_wrap_at_blanks_and_a_long_word_inside_itself() {
        assert_eq!(
            wrap("the setting steer is off", 11),
            ["the setting", "steer is", "off"]
        );
        assert_eq!(wrap("a\tb\r\n  c\u{7}d", 20), ["a b c d"]);
        assert_eq!(wrap("to abcdefgh", 4), ["to", "abcd", "efgh"]);
        // A wide character takes two columns, and none is lost where not even one fits.
        assert_eq!(
            wrap("\u{4e2d}\u{4e2d}\u{4e2d}", 5),
            ["\u{4e2d}\u{4e2d}", "\u{4e2d}"]
        );
        assert_eq!(wrap("\u{4e2d}a", 1), ["\u{4e2d}", "a"]);
        assert_eq!(wrap(" \n ", 10), Vec::<String>::new());
    }

    #[test]
    fn a_cut_keeps_every_letter_it_has_room_for_and_a_name_keeps_its_start_and_its_end() {
        for (name, width, want) in [
            ("shop-backend", 10, "shop-back~"),
            ("shop-api", 7, "shop-a~"),
            ("shop-web", 7, "shop-w~"),
            ("export-214", 9, "export-2~"),
            ("export-215", 9, "export-2~"),
            ("coordinator", 8, "coordin~"),
            ("claude-sonnet-4-5", 13, "claude-sonne~"),
            ("ab", 1, "~"),
            ("abcdef", 3, "ab~"),
        ] {
            assert_eq!(cut(name, width), want, "{name:?} in {width} columns");
        }
        // A name keeps letters of its start and of its end around the mark, the end at least half
        // of the columns beside it and its last word whole where that fits: two names that differ
        // only at their end read apart.
        for (name, width, want) in [
            ("developer-1", 8, "dev~er-1"),
            ("developer-2", 8, "dev~er-2"),
            ("agent-1999", 8, "ag~-1999"),
            ("export-214", 9, "expo~-214"),
            ("export-215", 9, "expo~-215"),
            ("developer-1", 6, "de~r-1"),
            ("agent-1999", 6, "a~1999"),
            ("nightly-import", 6, "ni~ort"),
            ("coordinator", 6, "co~tor"),
            ("editor-1", 8, "editor-1"),
            ("reviewer-payments", 6, "re~nts"),
            ("reviewer-refunds", 6, "re~nds"),
            ("developer1", 6, "de~er1"),
            ("developer2", 6, "de~er2"),
            ("nightly-import-payments", 8, "nig~ents"),
            ("nightly-import-refunds", 8, "nig~unds"),
            ("reviewer-payments", 5, "re~ts"),
            ("ab", 1, "~"),
            ("abc", 2, "~c"),
        ] {
            assert_eq!(cut_name(name, width), want, "{name:?} in {width} columns");
        }
        assert_eq!(
            cut_path("client-projects/storefront-platform/payments-service", 33),
            "client-projects~/payments-service"
        );
        assert_eq!(
            cut_path("client-projects/storefront-platform/payments-service", 27),
            "client-pr~/payments-service"
        );
    }

    #[test]
    fn names_of_one_column_are_cut_together_so_that_each_reads_apart_from_the_others() {
        let cut_all = |names: &[(&str, u16)]| -> Vec<String> {
            let cuts = Cuts::new(names.iter().copied());
            names
                .iter()
                .map(|(name, width)| cuts.cut(name, *width))
                .collect()
        };
        // The sample's three workers beside the mark of their branch at the least tree: the rule
        // of a name alone cuts each of them to `re~er`. Cut together, each moves its mark to the
        // nearest place that reads apart, and of two as near, the one with more of its start.
        for name in ["reader", "researcher", "reviewer"] {
            assert_eq!(cut_name(name, 5), "re~er");
        }
        assert_eq!(
            cut_all(&[("reader", 5), ("researcher", 5), ("reviewer", 5)]),
            ["rea~r", "res~r", "rev~r"]
        );
        // Where the rule of a name reads apart from every other name of the column, it stands.
        assert_eq!(
            cut_all(&[("developer-1", 5), ("developer-2", 5), ("coordinator", 6)]),
            ["de~-1", "de~-2", "co~tor"]
        );
        // Models and names that differ in their middle.
        assert_eq!(
            cut_all(&[("claude-opus-4-5", 8), ("claude-sonnet-4-5", 8)]),
            ["cl~s-4-5", "cl~t-4-5"]
        );
        assert_eq!(
            cut_all(&[("shop-backend-api", 8), ("shop-frontend-api", 8)]),
            ["shop-b~i", "shop-f~i"]
        );
        // Two names that share the first and the last letters of their room read alike, since no
        // place of the mark tells them apart, and each still reads apart from a third name. Alone,
        // each of the three would read `wee~n-12`, and so as the others.
        assert_eq!(
            cut_all(&[
                ("weekly-payments-run-12", 8),
                ("weekly-refunds-run-12", 8),
                ("weekly-sun-12", 8),
            ]),
            ["w~run-12", "w~run-12", "w~sun-12"]
        );
        // The cut of a name depends on the names of its column, not on their order.
        let names = [
            ("reviewer-payments", 7),
            ("reviewer-documents", 7),
            ("reviewer", 7),
            ("researcher", 6),
        ];
        let mut backwards = names;
        backwards.reverse();
        let mut cut_backwards = cut_all(&backwards);
        cut_backwards.reverse();
        assert_eq!(cut_all(&names), cut_backwards);
        // A name that the column does not hold is cut by the rule of a name alone.
        assert_eq!(
            Cuts::new([("reader", 5)]).cut("reviewer", 5),
            cut_name("reviewer", 5)
        );
    }

    #[test]
    fn kept_cuts_are_those_of_their_names_and_widths_made_once_for_each() {
        let names = ["reader", "researcher", "reviewer"];
        let at = |width: u16| names.map(|name| (name, width));
        let kept = Kept::default();
        let six = kept.cuts(at(6));
        let five = kept.cuts(at(5));
        assert_eq!(kept.made(), 2, "two widths make two columns");
        // A kept column cuts as a column made anew in its widths: at five columns the three read
        // apart, where the rule of a name alone cuts each to `re~er`.
        for (cuts, width) in [(&six, 6u16), (&five, 5)] {
            let anew = Cuts::new(at(width));
            for name in names {
                assert_eq!(
                    cuts.cut(name, width),
                    anew.cut(name, width),
                    "{name} at {width}"
                );
            }
        }
        assert_eq!(
            names.map(|name| five.cut(name, 5)),
            ["rea~r", "res~r", "rev~r"]
        );
        // The same names in the same widths, in any order, find the column kept.
        let again = kept.cuts([("reviewer", 5), ("reader", 5), ("researcher", 5)]);
        assert!(Arc::ptr_eq(&again, &five), "the column is the one kept");
        assert_eq!(kept.made(), 2, "and is not cut again");
        // Another name, or another width of one name, is another column.
        kept.cuts([
            ("reader", 5),
            ("researcher", 5),
            ("reviewer", 5),
            ("resonator", 5),
        ]);
        kept.cuts([("reader", 5), ("researcher", 6), ("reviewer", 5)]);
        assert_eq!(kept.made(), 4, "a new name and a new width are cut");
        // The last columns asked are kept: after as many others, the first is cut again.
        let widths = 10u16..10 + u16::try_from(KEPT_MOST).expect("a small count");
        for width in widths {
            kept.cuts(at(width));
        }
        let made = kept.made();
        kept.cuts(at(6));
        assert_eq!(
            kept.made(),
            made + 1,
            "a column asked longest ago is not kept"
        );
        kept.cuts(at(6));
        assert_eq!(kept.made(), made + 1, "the column asked last is kept");
        // A column asked again is asked last: the next new column puts out another.
        kept.cuts(at(99));
        kept.cuts(at(6));
        assert_eq!(
            kept.made(),
            made + 2,
            "a column asked again stays while older ones go"
        );
        // Two pages are equal whatever cuts each keeps.
        assert_eq!(kept, Kept::default());
    }

    #[test]
    fn the_figures_give_way_in_the_order_that_the_page_names() {
        assert_eq!(
            GIVE_WAY,
            [
                Column::Generation,
                Column::Cost,
                Column::Duration,
                Column::Context,
                Column::Cache,
                Column::State,
            ],
            "the generation, the cost and the duration give way first, and a percent, a countdown and a wait last"
        );
        let widest = |cost: u16, state: u16| {
            BTreeMap::from([
                (Column::Tree, 12),
                (Column::State, state),
                (Column::Duration, 5),
                (Column::Cost, cost),
                (Column::Tier, 8),
                (Column::Generation, 2),
                (Column::Cache, 8),
                (Column::Context, 7),
                (Column::Number, 3),
            ])
        };
        let shown = |cost: u16, state: u16| -> Vec<Column> {
            columns(74, &widest(cost, state), 0)
                .into_iter()
                .map(|(column, _)| column)
                .collect()
        };
        // Every figure, the tree and the tier fit in 74 columns, and the number does not.
        assert_eq!(
            columns(74, &widest(5, 13), 0),
            [
                (Column::Tree, 12),
                (Column::State, 13),
                (Column::Duration, 5),
                (Column::Cost, 5),
                (Column::Tier, 8),
                (Column::Generation, 2),
                (Column::Cache, 8),
                (Column::Context, 7),
            ]
        );
        assert_eq!(
            shown(22, 13),
            [
                Column::Tree,
                Column::State,
                Column::Duration,
                Column::Cost,
                Column::Cache,
                Column::Context,
            ],
            "the generation gives way first, and the tree is cut"
        );
        assert_eq!(
            shown(40, 13),
            [
                Column::Tree,
                Column::State,
                Column::Duration,
                Column::Tier,
                Column::Cache,
                Column::Context,
                Column::Number,
            ],
            "then the cost, and what it leaves goes to the names and the rest"
        );
        assert_eq!(
            shown(40, 45),
            [Column::Tree, Column::State, Column::Cache, Column::Context],
            "then the duration, and the percent, the countdown and the wait stand"
        );
    }

    #[test]
    fn the_tail_of_a_run_pushes_no_figure_out_of_every_row() {
        // At 80 columns, a run that needs the person twice and holds an item of unknown cost: its
        // row with its whole tail needs more than the 74 columns of the table.
        let widest = BTreeMap::from([
            (Column::Tree, 13),
            (Column::State, 13),
            (Column::Duration, 5),
            (Column::Cost, 18),
            (Column::Tier, 8),
            (Column::Generation, 2),
            (Column::Cache, 8),
            (Column::Context, 7),
        ]);
        let tail = width_of("agents 7h00m  tasks 4/6");
        assert_eq!(
            columns(74, &widest, tail),
            [
                (Column::Tree, TREE_LEAST),
                (Column::State, 13),
                (Column::Duration, 5),
                (Column::Cost, 18),
                (Column::Generation, 2),
                (Column::Cache, 8),
                (Column::Context, 7),
            ],
            "every figure stands, and the tree leaves the tail what it can"
        );
        assert_eq!(TAIL_GIVE_WAY, [Tail::Tasks, Tail::AgentTime]);
    }

    #[test]
    fn under_the_least_size_there_are_no_panels() {
        assert_eq!(areas(79, 40, 1, 1), None);
        assert_eq!(areas(80, 19, 1, 1), None);
        let areas = areas(80, 20, 9, 9).expect("80 by 20 holds the panels");
        assert_eq!(areas.needs.height, 1 + NEEDS_MOST);
        assert!(
            areas.runs.height > RUNS_LEAST,
            "RUNS keeps its rows: {areas:?}"
        );
        assert_eq!(areas.keys.y, 19);
        assert_eq!(areas.limits.y + areas.limits.height, 19);
    }
}
