//! The panels of the first screen, and what opens over them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_api::contract::views::SecretsToRotate;
use hive_core::account::Share;
use hive_core::spine::{AgentOutcome, RunOutcome};
use ratatui::buffer::Buffer;

use crate::cockpit::Outcome;
use crate::extend::Sight;
use crate::page::needs;
use crate::page::words::{self, LimitMark};
use crate::page::{
    CardRow, CardState, LimitRow, NeedsRow, Page, RunBlock, RunRow, RunState, TodayRow, WindowCell,
};
use crate::view::keys::{BINDINGS, Binding, CONVERSATION, EVERY, GIVE_WAY, LAST};
use crate::view::{Overlay, Picker, Scroll, Selected, View};

use super::colour::{Depth, Ink};
use super::layout::{self, Area, Column, GAP, TAIL_GIVE_WAY, Tail};
use super::paint::{Pen, Piece};
use super::{Drawn, LOWEST, NARROWEST, Shown};

/// The cells of a bar of a limit.
pub const BAR: u16 = 8;

/// A count as the 16 bits of a size, held at the largest.
fn rows(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// Draws what is shown on the whole buffer, and says what stands on it.
pub fn draw(buffer: &mut Buffer, shown: &Shown<'_>, depth: Depth) -> Drawn {
    let (width, height) = (buffer.area.width, buffer.area.height);
    let mut pen = Pen::new(buffer, depth);
    // What the installation says of itself takes rows of its own above the items, or above the words that
    // nothing needs the person.
    let needs = shown.page.map_or(0, |page| {
        page.needs_you.len().max(1) + of_installation(page, width).len()
    });
    // LIMITS stands in the left half, within its borders and a blank on each side.
    let limits_room = (width / 2).saturating_sub(3);
    let limits = shown
        .page
        .map(|page| limit_lines(&page.limits, limits_room, &page.cuts))
        .unwrap_or_default();
    let unread = shown.page.is_some_and(|page| page.more.accounts);
    let limit_rows = rows(limits.len() + usize::from(unread));
    let Some(areas) = layout::areas(width, height, rows(needs), limit_rows) else {
        too_small(&mut pen, width, height, shown);
        return Drawn::default();
    };
    head(&mut pen, areas.head, shown);
    match shown.page {
        Some(page) => {
            needs_panel(&mut pen, areas.needs, page, shown.view);
            runs_panel(&mut pen, areas.runs, page, shown.view);
            bottom(&mut pen, areas.limits, areas.today, page, &limits);
        }
        None => {
            pen.border(0, areas.needs.y, width, Some("NEEDS YOU"));
            for y in areas.needs.y + 1..areas.needs.y + areas.needs.height {
                pen.sides(y, &[0, width - 1]);
            }
            pen.border(0, areas.runs.y, width, Some("RUNS"));
            for y in areas.runs.y + 1..areas.runs.y + areas.runs.height {
                pen.sides(y, &[0, width - 1]);
            }
            let said = if shown.trouble.is_some() {
                "No page yet: the head says why."
            } else {
                "Loading the first page."
            };
            pen.text(2, areas.runs.y + 1, width - 4, said, Ink::Dim);
            bottom_borders(&mut pen, areas.limits, areas.today);
        }
    }
    keys_line(&mut pen, areas.keys, shown);
    let (mut open, mut completes) = (true, false);
    if let Some(overlay) = &shown.view.overlay {
        // The keys are a list that no key scrolls, and a panel of an extension may end with what a
        // person has to read before the key that answers it, so both take every row between the head
        // and the key line.
        // A conversation takes them too, since it is read.
        let below = if matches!(
            overlay,
            Overlay::Keys | Overlay::Panel(_) | Overlay::Conversation(..)
        ) {
            areas.keys.y
        } else {
            areas.runs.y + areas.runs.height
        };
        let over = Area {
            x: 2,
            y: areas.needs.y,
            width: width - 4,
            height: below - areas.needs.y,
        };
        (open, completes) = match overlay {
            Overlay::Conversation(view, _) => {
                view.draw(&mut pen, over);
                (true, false)
            }
            overlay => draw_overlay(&mut pen, over, overlay, shown),
        };
    }
    if let Some(outcome) = shown.outcome {
        draw_outcome(&mut pen, areas.keys.y, width, outcome);
        open = false;
    }
    Drawn {
        page: true,
        open,
        completes,
    }
}

/// Says in a window too small for the page what the page needs, and what waits for the person until then: a
/// question that is open, or what is said of a call. Neither can be read here, so neither is drawn.
fn too_small(pen: &mut Pen<'_>, width: u16, height: u16, shown: &Shown<'_>) {
    let mut lines = layout::wrap(
        &format!(
            "The cockpit needs {NARROWEST} columns and {LOWEST} rows: this terminal has {width} and {height}."
        ),
        width,
    );
    let waits = match (&shown.view.overlay, shown.outcome) {
        (Some(Overlay::Panel(_)), _) => {
            Some("A question is open, and waits for your answer until then.")
        }
        (_, Some(outcome)) if outcome.bad => {
            Some("What is said of a call waits for you until then.")
        }
        (Some(Overlay::Conversation(..)), _) => {
            Some("Until then no key does anything but esc and ctrl+c, which quits.")
        }
        _ => None,
    };
    lines.extend(
        waits
            .into_iter()
            .flat_map(|waits| layout::wrap(waits, width)),
    );
    for (offset, line) in lines.iter().take(usize::from(height)).enumerate() {
        pen.text(0, rows(offset), width, line, Ink::Alarm);
    }
}

/// The most rows that the words of an outcome take. A daemon that says more is cut, with the mark
/// of a cut at the end.
const OUTCOME_MOST: usize = 6;

/// Draws what became of a call in a frame of its own above the row `below`, over the panels: its
/// words whole, in as many rows as they need.
fn draw_outcome(pen: &mut Pen<'_>, below: u16, width: u16, outcome: &Outcome) {
    let room = width.saturating_sub(4);
    let mut lines = layout::wrap(&outcome.said, room);
    if lines.len() > OUTCOME_MOST {
        lines.truncate(OUTCOME_MOST);
        if let Some(last) = lines.last_mut() {
            *last = format!("{}~", layout::start_of(last, room - 1).trim_end());
        }
    }
    let height = rows(lines.len()) + 2;
    let y = below.saturating_sub(height);
    pen.clear(0, y, width, height);
    let title = layout::cut_name(&outcome.what, room.saturating_sub(4));
    pen.border(0, y, width, (!title.is_empty()).then_some(title.as_str()));
    let ink = if outcome.bad { Ink::Alarm } else { Ink::Text };
    for (offset, line) in lines.iter().enumerate() {
        let at = y + 1 + rows(offset);
        pen.sides(at, &[0, width - 1]);
        pen.text(2, at, room, line, ink);
    }
    let more = (outcome.more > 0).then(|| format!("{} more after a key", outcome.more));
    pen.border(0, below - 1, width, more.as_deref());
}

/// The word of the projects in the head, before the projects chosen.
const PROJECTS: &str = ", projects: ";

/// What stands after the name of the node in the head, before the nodes online.
const NODE_COMMA: &str = ", ";

/// The note of the head where the installation names a zone that the build does not know, with
/// the name of the zone where it has room.
fn zone_note(zone: Option<&str>) -> String {
    match zone {
        Some(zone) => format!(", no zone {zone}: times in UTC"),
        None => ", no zone: times in UTC".to_owned(),
    }
}

/// The head: the node, the nodes online, the note of a zone that is not known, the projects, and
/// the time; or what is wrong. The projects keep their least columns where the figures and the
/// words of the note leave them: the node gives way before them, and then the name of the zone,
/// and the words of the note stand whole.
fn head(pen: &mut Pen<'_>, area: Area, shown: &Shown<'_>) {
    let mut left: Vec<Piece> = vec![(" HIVE  ".to_owned(), Ink::Strong)];
    let right = shown.page.map(|page| page.head.time.clone());
    match (shown.page, shown.trouble) {
        (Some(page), None) => {
            let head = &page.head;
            let nodes = if head.online == 1 { "node" } else { "nodes" };
            // The time and the count of the nodes online are figures and take their room first.
            // The projects keep their least columns, cut with the mark, where the figures and the
            // words of the note leave them. The note of a zone that is not known stands before
            // them, and its words "times in UTC" are never cut: its zone takes what the projects'
            // least leaves, cut from its middle, and where that is fewer than its least columns,
            // the zone gives way and the note reads "no zone: times in UTC". The name of the node
            // before the nodes online takes what is left beside them, with its comma: where that
            // is fewer than its least columns, the node gives way, and its comma with it. The
            // projects after the note take what is left.
            let (more, nodes) = if page.more.nodes {
                ("+", "nodes")
            } else {
                ("", nodes)
            };
            let online = format!("{}{more} {nodes} online", head.online);
            let time_wide = layout::width_of(&head.time);
            let free = area
                .width
                .saturating_sub(time_wide + 3)
                .saturating_sub(layout::width_of(" HIVE  ") + layout::width_of(&online));
            let projects_least = layout::width_of(PROJECTS)
                + layout::width_of(&head.projects).min(layout::NAME_LEAST);
            let note = head.zone.as_ref().map(|zone| {
                let words = layout::width_of(&zone_note(Some("")));
                let room = free.saturating_sub(words + projects_least);
                if layout::width_of(zone) <= room || room >= layout::NAME_LEAST {
                    zone_note(Some(&layout::cut_path(zone, room)))
                } else {
                    zone_note(None)
                }
            });
            let note_wide = note.as_deref().map_or(0, layout::width_of);
            let room =
                free.saturating_sub(note_wide + projects_least + layout::width_of(NODE_COMMA));
            let node_wide = layout::width_of(&head.node);
            if node_wide > 0 && (node_wide <= room || room >= layout::NAME_LEAST) {
                left.push((layout::cut_name(&head.node, room), Ink::Text));
                left.push((NODE_COMMA.to_owned(), Ink::Text));
            }
            left.push((online, Ink::Text));
            if let Some(note) = note {
                left.push((note, Ink::Warn));
            }
            left.push((PROJECTS.to_owned(), Ink::Text));
            left.push((head.projects.clone(), Ink::Text));
        }
        (Some(page), Some(trouble)) => {
            left.push((format!("projects: {}  ", page.head.projects), Ink::Text));
            left.push((trouble.to_owned(), Ink::Alarm));
        }
        (None, Some(trouble)) => left.push((trouble.to_owned(), Ink::Alarm)),
        (None, None) => left.push(("loading".to_owned(), Ink::Dim)),
    }
    let time_wide = right.as_deref().map_or(0, layout::width_of);
    let room = area.width.saturating_sub(time_wide + 3);
    pen.line(area.x, area.y, room, &left);
    if let Some(time) = right {
        let x = area.width.saturating_sub(time_wide + 1);
        pen.text(x, area.y, time_wide, &time, Ink::Text);
    }
}

/// How a cell of a table is given room.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fit {
    /// A figure: its room first, whole.
    Figure,
    /// A name, of an agent, a run, an account, a model or a node: what is left, cut around the mark
    /// with letters of its start and of its end ([`layout::cut_name`]). A name of a column of
    /// names comes cut with the other names of its column ([`layout::Cuts`]) and fits as it is.
    Name,
    /// The path of a project: what is left, cut from its middle.
    Path,
}

/// A cell of a row of a table: its text, its ink, its width and how it fits.
type Cell = (String, Ink, u16, Fit);

/// The cells of a row of a table, each but the last padded to its width, with the gap between. A
/// cell of no width is left out with its gap, and a name wider than its width is cut.
fn table(cells: Vec<Cell>) -> Vec<Piece> {
    let cells: Vec<Cell> = cells
        .into_iter()
        .filter(|(_, _, width, _)| *width > 0)
        .collect();
    let count = cells.len();
    let mut pieces = Vec::with_capacity(count * 2);
    for (at, (text, ink, width, fit)) in cells.into_iter().enumerate() {
        let cell = match fit {
            Fit::Path => layout::cut_path(&text, width),
            Fit::Name => layout::cut_name(&text, width),
            Fit::Figure => layout::cut(&text, width),
        };
        let wide = layout::width_of(&cell);
        pieces.push((cell, ink));
        if at + 1 < count {
            let pad = width.saturating_sub(wide.min(width)) + GAP;
            pieces.push((" ".repeat(usize::from(pad)), Ink::Text));
        }
    }
    pieces
}

/// The widths of the columns of a table of these rows in `room` columns. The figures are as wide
/// as their widest cells, and where they alone do not fit they give way in the order `give_way`,
/// by the places of their columns. The names then take what is left in their order, each whole
/// where it fits, or cut to what is left where that is [`layout::NAME_LEAST`] columns or more,
/// else left out. A column with no text in any row has no width.
fn fit(rows: &[Vec<(String, Ink, Fit)>], room: u16, give_way: &[usize]) -> Vec<u16> {
    let count = rows.first().map_or(0, Vec::len);
    let mut widest = vec![0u16; count];
    for row in rows {
        for (width, (text, _, _)) in widest.iter_mut().zip(row) {
            *width = (*width).max(layout::width_of(text));
        }
    }
    let kinds: Vec<Fit> = rows
        .first()
        .map(|row| row.iter().map(|(_, _, fit)| *fit).collect())
        .unwrap_or_default();
    let mut widths: Vec<u16> = widest
        .iter()
        .zip(&kinds)
        .map(|(wide, fit)| if *fit == Fit::Figure { *wide } else { 0 })
        .collect();
    let used = |widths: &[u16]| -> u16 {
        let shown: Vec<u16> = widths.iter().copied().filter(|wide| *wide > 0).collect();
        let gaps = u16::try_from(shown.len().saturating_sub(1)).unwrap_or(u16::MAX);
        shown
            .iter()
            .fold(0u16, |sum, wide| sum.saturating_add(*wide))
            .saturating_add(GAP.saturating_mul(gaps))
    };
    for gone in give_way {
        if used(&widths) <= room {
            break;
        }
        if let Some(width) = widths.get_mut(*gone) {
            *width = 0;
        }
    }
    for (at, fit) in kinds.iter().enumerate() {
        if *fit == Fit::Figure || widest[at] == 0 {
            continue;
        }
        let gap = if used(&widths) == 0 { 0 } else { GAP };
        let left = room.saturating_sub(used(&widths));
        if widest[at].saturating_add(gap) <= left {
            widths[at] = widest[at];
        } else if left >= gap + layout::NAME_LEAST {
            widths[at] = left - gap;
        }
    }
    widths
}

/// The cells of a needs-you item: its number, who, where, what since when, and its cache.
fn needs_cells(row: &NeedsRow) -> Vec<(String, Ink, Fit)> {
    let cold = row
        .cold_in
        .as_ref()
        .map(|left| format!("cold in {left}"))
        .unwrap_or_default();
    let mark = row.mark.map_or(String::new(), |mark| format!(", {mark}"));
    let wait = if row.alarm { Ink::Alarm } else { Ink::Dim };
    vec![
        (row.number.to_string(), Ink::Dim, Fit::Figure),
        (row.who.clone(), Ink::Strong, Fit::Name),
        (row.run_path.clone(), Ink::Text, Fit::Path),
        (
            format!("{} {}{mark}", row.what, row.since),
            wait,
            Fit::Figure,
        ),
        (cold, Ink::Warn, Fit::Figure),
    ]
}

/// The figures of a needs-you item in the order they give way, the least needed first: its
/// number, then the countdown of its cache, and its wait last.
const NEEDS_GIVE_WAY: [usize; 3] = [0, 4, 3];

/// The place of the agent among the cells of a needs-you item.
const NEEDS_WHO: usize = 1;

/// The needs-you items as lines of a table in `room` columns, each with its session. The columns
/// are those of every item of the page, `all`, shown or not, and the agents of every item are cut
/// together ([`layout::Cuts`]), as `kept` keeps them, so that a cell reads the same as the panel
/// scrolls.
fn needs_lines<'a>(
    items: impl Iterator<Item = &'a NeedsRow>,
    all: &[NeedsRow],
    room: u16,
    kept: &layout::Kept,
) -> Vec<(&'a NeedsRow, Vec<Piece>)> {
    let items: Vec<&NeedsRow> = items.collect();
    let cells: Vec<Vec<(String, Ink, Fit)>> = items.iter().map(|row| needs_cells(row)).collect();
    let every: Vec<Vec<(String, Ink, Fit)>> = all.iter().map(needs_cells).collect();
    let widths = fit(&every, room, &NEEDS_GIVE_WAY);
    let who = widths.get(NEEDS_WHO).copied().unwrap_or(0);
    let agents = kept.cuts(all.iter().map(|row| (row.who.as_str(), who)));
    items
        .into_iter()
        .zip(cells)
        .map(|(row, mut cells)| {
            if let Some((text, _, _)) = cells.get_mut(NEEDS_WHO) {
                *text = agents.cut(text, who);
            }
            let cells = cells
                .into_iter()
                .zip(&widths)
                .map(|((text, ink, fit), width)| (text, ink, *width, fit))
                .collect();
            (row, table(cells))
        })
        .collect()
}

/// The marker before a row: `> ` where it is selected.
fn marker(selected: bool) -> Piece {
    if selected {
        ("> ".to_owned(), Ink::Strong)
    } else {
        ("  ".to_owned(), Ink::Text)
    }
}

/// What the title of a list says after its count where the read of the inbox failed.
const UNREAD_TITLE: &str = " INBOX NOT READ";

/// What the inbox says where its window does not hold all the words of the marked item.
const TALLER: &str = "a taller window shows them";

/// What a list with no row says: that nothing needs the person, or nothing else where something of the
/// installation is `said` above it, or that the inbox was not read.
fn nothing(unread: bool, said: bool) -> (&'static str, Ink) {
    if unread {
        (needs::UNREAD, Ink::Alarm)
    } else if said {
        ("Nothing else needs you.", Ink::Dim)
    } else {
        ("Nothing needs you.", Ink::Dim)
    }
}

/// What the installation says of itself: what its sanitizer cannot do, then the secrets to rotate, then the events of
/// its log that are not known. Each text takes one row, or two where `width` does not hold it: the second holds the rest
/// of the words, which its drawing cuts. The secrets and the events have one row where something stands before them,
/// so that the panel has room for an item.
fn of_installation(page: &Page, width: u16) -> Vec<String> {
    let room = width.saturating_sub(4);
    let mut rows: Vec<String> = Vec::new();
    for said in &page.sanitizer {
        rows.extend(in_rows(said, room, 2));
    }
    let secrets = (page.rotate.as_ref()).and_then(|secrets| rotate(secrets, room));
    for said in secrets.iter().chain(&page.lost) {
        let most = if rows.is_empty() { 2 } else { 1 };
        rows.extend(in_rows(said, room, most));
    }
    rows
}

/// `said` in `most` rows of `room` columns at the most, whose last one holds the rest of the words.
fn in_rows(said: &str, room: u16, most: usize) -> Vec<String> {
    let mut lines = layout::wrap(said, room);
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(rest);
    }
    lines
}

/// The columns that the row of the secrets to rotate keeps for what the person runs, behind the handles.
const RUNS: u16 = 32;

/// What is said of the secrets to rotate in rows of `room` columns ([`words::rotate`]): as many handles as leave the
/// first row the room for what the person runs, and one at the least, which is cut around its middle where it is longer.
fn rotate(secrets: &SecretsToRotate, room: u16) -> Option<String> {
    let of = |named: usize| {
        let named = secrets.first.iter().take(named);
        let names: Vec<String> = named.map(|one| one.handle.as_str().to_owned()).collect();
        let said = words::rotate(secrets, &names)?;
        let which = said
            .split_once(": hive")
            .map_or(0, |(which, _)| layout::width_of(which));
        Some((names, said, which))
    };
    let most = room.saturating_sub(RUNS);
    let whole = (1..=secrets.first.len())
        .rev()
        .find_map(|named| of(named).filter(|(.., which)| *which <= most));
    if let Some((_, said, _)) = whole {
        return Some(said);
    }
    let (names, said, which) = of(1)?;
    let Some(name) = names.first() else {
        return Some(said);
    };
    let beside = which.saturating_sub(layout::width_of(name));
    words::rotate(
        secrets,
        &[layout::cut_name(name, most.saturating_sub(beside))],
    )
}

/// NEEDS YOU: what the installation says of itself ([`of_installation`]), where it is anything, then the items in the
/// order of the API, as many as the panel holds, the selected one among them.
fn needs_panel(pen: &mut Pen<'_>, area: Area, page: &Page, view: &View) {
    let width = area.width;
    let count = page.needs_you.len();
    let more = if page.more.needs_you { "+" } else { "" };
    let unread = if page.inbox_unread { UNREAD_TITLE } else { "" };
    pen.border(
        0,
        area.y,
        width,
        Some(&format!("NEEDS YOU ({count}{more}){unread}")),
    );
    for y in area.y + 1..area.y + area.height {
        pen.sides(y, &[0, width - 1]);
    }
    let mut top = area.y + 1;
    for said in of_installation(page, width) {
        pen.text(2, top, width - 4, &said, Ink::Alarm);
        top += 1;
    }
    let room = area.y + area.height - top;
    if count == 0 {
        let (said, ink) = nothing(page.inbox_unread, top > area.y + 1);
        pen.text(2, top, width - 4, said, ink);
        return;
    }
    let selected = page
        .needs_you
        .iter()
        .position(|row| view.selected == Some(Selected::NeedsYou(row.need)));
    let fits = usize::from(room);
    let (start, shown_count) = if count <= fits {
        (0, count)
    } else {
        let shown_count = fits - 1;
        let start = Scroll::start(&view.scroll.needs, selected, count, shown_count);
        (start, shown_count)
    };
    let lines = needs_lines(
        page.needs_you[start..start + shown_count].iter(),
        &page.needs_you,
        width - 6,
        &page.cuts,
    );
    for (offset, (row, pieces)) in lines.into_iter().enumerate() {
        let y = top + rows(offset);
        let chosen = view.selected == Some(Selected::NeedsYou(row.need));
        let mut all = vec![marker(chosen)];
        all.extend(pieces);
        pen.line(2, y, width - 4, &all);
        if chosen {
            pen.ink(2, y, width - 4, Ink::Selected);
        }
    }
    if shown_count < count {
        let more = count - shown_count;
        let y = area.y + area.height - 1;
        pen.text(
            4,
            y,
            width - 6,
            &format!("+{more} more: i opens the inbox"),
            Ink::Dim,
        );
    }
}

/// A line of the runs panel.
enum Line<'a> {
    Run(&'a RunBlock),
    Card(&'a CardRow),
}

/// Whether the subtree of a row is open: as the person set it, else by the rule.
fn open(view: &View, row: Selected, by_rule: bool) -> bool {
    view.folds.get(&row).copied().unwrap_or(by_rule)
}

/// The lines of the runs panel after the folds: each run, and under a run that is open the cards
/// of its subtrees that are open. A live run is open by the rule and an ended one closed, and a
/// card is open.
fn lines<'a>(page: &'a Page, view: &View) -> Vec<(Selected, Line<'a>)> {
    let mut lines = Vec::new();
    for block in &page.runs {
        let row = Selected::Run(block.run);
        lines.push((row, Line::Run(block)));
        let live = !block.row.state.ended();
        if !open(view, row, live) {
            continue;
        }
        let mut closed_at: Option<u32> = None;
        for card in &block.cards {
            if let Some(depth) = closed_at {
                if card.branch.depth > depth {
                    continue;
                }
                closed_at = None;
            }
            let key = Selected::Card(block.run, card.branch.agent);
            lines.push((key, Line::Card(card)));
            if card.branch.children > 0 && !open(view, key, true) {
                closed_at = Some(card.branch.depth);
            }
        }
    }
    lines
}

/// The rows of the runs panel that the person can select, from the top, after the folds: the
/// order in which the panel draws them.
pub fn run_rows(page: &Page, view: &View) -> Vec<Selected> {
    lines(page, view).into_iter().map(|(row, _)| row).collect()
}

/// What a run's state reads as, with its times in the zone of the page ([`RunRow::words`]), in
/// its ink: a quiet run and a closed one are dim.
fn run_state(row: &RunRow) -> (String, Ink) {
    let ink = match row.state {
        RunState::Running => Ink::Text,
        RunState::NeedsYou(_) => Ink::Alarm,
        RunState::Ended(RunOutcome::Met) => Ink::Good,
        RunState::Ended(RunOutcome::Failed) => Ink::Warn,
        RunState::Quiet { .. } | RunState::Closed(_) | RunState::Ended(_) => Ink::Dim,
    };
    (row.words.clone(), ink)
}

/// What a card's state reads as ([`words::card_state`]), in its ink.
fn card_state(state: &CardState) -> (String, Ink) {
    let ink = match state {
        CardState::Starting | CardState::Running | CardState::Idle | CardState::Compacting => {
            Ink::Text
        }
        CardState::Waiting(_) => Ink::Alarm,
        CardState::Lost => Ink::Warn,
        CardState::Ended(AgentOutcome::Done) => Ink::Good,
        CardState::NoSession
        | CardState::Ended(AgentOutcome::Stopped | AgentOutcome::Closed)
        | CardState::Other => Ink::Dim,
    };
    (words::card_state(state), ink)
}

/// The cell of a card in a column.
fn card_cell(card: &CardRow, column: Column) -> (String, Ink) {
    match column {
        Column::Tree => (format!("  {}{}", card.branch.prefix, card.name), Ink::Text),
        Column::State => card_state(&card.state),
        Column::Duration => (card.duration.clone(), Ink::Text),
        Column::Cost => (card.cost.clone(), Ink::Text),
        Column::Tier => (card.tier.clone(), Ink::Text),
        Column::Account => (card.account.clone(), Ink::Text),
        Column::Generation => (card.generation.clone(), Ink::Dim),
        Column::Cache => {
            let ink = if card.cache.starts_with("warm") {
                Ink::Good
            } else {
                Ink::Dim
            };
            (card.cache.clone(), ink)
        }
        Column::Context => (card.context.clone(), Ink::Text),
        Column::Number => (format!("#{}", card.branch.number), Ink::Dim),
        Column::Node => (card.node.clone(), Ink::Text),
        Column::Harness => (card.harness.clone(), Ink::Dim),
        Column::Requests => (card.requests.clone(), Ink::Dim),
    }
}

/// The columns to which the name of a card is cut in a tree of `width` columns, or `None` where it
/// is not cut: where the whole cell fits, and where a worker's name fits beside the mark of its
/// branch. A card at the root cuts its name to the room after its indent, and a worker whose name
/// does not fit beside the mark to the room after the mark.
fn name_room(card: &CardRow, width: u16) -> Option<u16> {
    let whole = format!("  {}{}", card.branch.prefix, card.name);
    if layout::width_of(&whole) <= width {
        return None;
    }
    let room = width.saturating_sub(2);
    if card.branch.prefix.is_empty() {
        Some(room)
    } else if layout::width_of(&card.name) < room {
        None
    } else {
        room.checked_sub(1)
    }
}

/// The tree cell of a card in `width` columns: its indent of two columns, its branch and its name.
/// The indent stands inside the width, so that a card never stands flush with its run. Where the
/// branch and the name do not fit after it, the branch is cut from its left, so that the name
/// stands. A branch that is cut keeps its mark `~` first, whatever the room, so that a worker never
/// reads as a card at the root of its run: where the name does not fit beside the mark, the branch
/// is cut whole and the name is cut beside its mark ([`name_room`]). A card at the root has no
/// branch, and its name is cut to the room after the indent. A name is cut as `names` cut it, the
/// cards of the tree on the page together ([`layout::Cuts`]).
fn card_tree(card: &CardRow, width: u16, names: &layout::Cuts) -> String {
    let whole = format!("  {}{}", card.branch.prefix, card.name);
    if layout::width_of(&whole) <= width {
        return whole;
    }
    let room = width.saturating_sub(2);
    let rest = match name_room(card, width) {
        None => layout::cut_left(&format!("{}{}", card.branch.prefix, card.name), room),
        Some(room) if card.branch.prefix.is_empty() => names.cut(&card.name, room),
        Some(room) => format!("~{}", names.cut(&card.name, room)),
    };
    format!("  {rest}")
}

/// The names of the columns of RUNS on the page, each column cut together ([`layout::Cuts`]), as
/// the page keeps them ([`layout::Kept`]).
struct RunNames {
    /// The names of the runs, in the column of the tree.
    runs: Arc<layout::Cuts>,
    /// The names of the cards, each in the room that its branch leaves ([`name_room`]).
    cards: Arc<layout::Cuts>,
    /// The tiers of the cards.
    tiers: Arc<layout::Cuts>,
    /// The accounts of the cards.
    accounts: Arc<layout::Cuts>,
}

impl RunNames {
    /// The names of every run and every card of the page in these columns, whether a fold hides
    /// them or not, so that a name reads the same as the folds open and close.
    fn of(page: &Page, columns: &[(Column, u16)]) -> Self {
        let wide = |column: Column| {
            columns
                .iter()
                .find(|(taken, _)| *taken == column)
                .map(|(_, wide)| *wide)
        };
        let cards = || page.runs.iter().flat_map(|block| &block.cards);
        let column = |column: Column, text: fn(&CardRow) -> &str| {
            wide(column).map_or_else(Arc::default, |width| {
                page.cuts.cuts(cards().map(|card| (text(card), width)))
            })
        };
        let tree = wide(Column::Tree).unwrap_or(0);
        Self {
            runs: page.cuts.cuts(
                page.runs
                    .iter()
                    .map(|block| (block.row.name.as_str(), tree)),
            ),
            cards: page.cuts.cuts(cards().map(|card| {
                let room = name_room(card, tree).unwrap_or(layout::width_of(&card.name));
                (card.name.as_str(), room)
            })),
            tiers: column(Column::Tier, |card| &card.tier),
            accounts: column(Column::Account, |card| &card.account),
        }
    }
}

/// The cell of a run's row in one of the first four columns.
fn run_cell(block: &RunBlock, column: Column) -> Option<(String, Ink)> {
    let row = &block.row;
    let live = !row.state.ended();
    match column {
        Column::Tree => Some((row.name.clone(), if live { Ink::Strong } else { Ink::Dim })),
        Column::State => Some(run_state(row)),
        Column::Duration => Some((row.duration.clone(), Ink::Text)),
        Column::Cost => Some((row.cost.clone(), Ink::Text)),
        _ => None,
    }
}

/// The figures of a run's row after its first four columns, each whole, without those that gave
/// way: its agents' time and its tasks.
fn run_tail(block: &RunBlock, gone: &[Tail]) -> String {
    let row = &block.row;
    let agents = format!("agents {}", row.agent_time);
    let tasks = row.tasks.as_ref().map(|tasks| format!("tasks {tasks}"));
    [(Tail::AgentTime, Some(agents)), (Tail::Tasks, tasks)]
        .into_iter()
        .filter(|(tail, _)| !gone.contains(tail))
        .filter_map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("  ")
}

/// What a run's row shows after its first four columns in `room` columns: the path of its
/// project, cut from its middle to what its figures leave, then its figures. Where its figures do
/// not fit, they give way on this row in the order of [`TAIL_GIVE_WAY`].
fn run_rest(block: &RunBlock, room: u16) -> Vec<Piece> {
    let mut tail = run_tail(block, &[]);
    for (at, _) in TAIL_GIVE_WAY.iter().enumerate() {
        if layout::width_of(&tail) <= room {
            break;
        }
        tail = run_tail(block, &TAIL_GIVE_WAY[..=at]);
    }
    let left = if tail.is_empty() {
        room
    } else {
        room.saturating_sub(layout::width_of(&tail) + GAP)
    };
    let mut pieces = Vec::new();
    if left >= layout::NAME_LEAST {
        let path = layout::cut_path(&block.row.project, left);
        let gap = if tail.is_empty() { "" } else { "  " };
        pieces.push((format!("{path}{gap}"), Ink::Dim));
    }
    if !tail.is_empty() {
        pieces.push((tail, Ink::Dim));
    }
    pieces
}

/// How a column of a card is given room in a cell.
fn column_fit(column: Column) -> Fit {
    match column {
        Column::Tree | Column::Tier | Column::Account | Column::Node | Column::Harness => Fit::Name,
        _ => Fit::Figure,
    }
}

/// The columns of the runs panel at this width, each as wide as its widest cell among the lines.
fn run_columns(lines: &[(Selected, Line<'_>)], width: u16) -> Vec<(Column, u16)> {
    let mut widest: BTreeMap<Column, u16> = BTreeMap::new();
    let mut take = |column: Column, text: &str| {
        let wide = layout::width_of(text);
        if wide > 0 {
            let entry = widest.entry(column).or_insert(0);
            *entry = (*entry).max(wide);
        }
    };
    let mut tail: u16 = 0;
    for (_, line) in lines {
        match line {
            Line::Run(block) => {
                for column in &layout::PRIORITY[..4] {
                    if let Some((text, _)) = run_cell(block, *column) {
                        take(*column, &text);
                    }
                }
                tail = tail.max(layout::width_of(&run_tail(block, &[])));
            }
            Line::Card(card) => {
                for column in layout::PRIORITY {
                    take(*column, &card_cell(card, *column).0);
                }
            }
        }
    }
    layout::columns(width, &widest, tail)
}

/// The rows of a list of `count` rows that `room` rows show, and how many it leaves out: all of
/// them where they fit, else all but the last row, which says how many are left out.
fn left_out(count: usize, room: usize) -> (usize, usize) {
    if count <= room {
        (count, 0)
    } else {
        let shown = room.saturating_sub(1);
        (shown, count - shown)
    }
}

/// The title of RUNS: how many runs are active, how many are quiet where any is, and how many
/// empty runs were left out where any was.
fn runs_title(page: &Page) -> String {
    let more = if page.more.live { "+" } else { "" };
    let mut title = if page.quiet == 0 {
        format!("RUNS ({}{more} active)", page.live)
    } else {
        format!("RUNS ({}{more} active, {} quiet)", page.live, page.quiet)
    };
    if page.more.empty > 0 {
        title.push_str(&format!(", {} {}", page.more.empty, words::EMPTY_LEFT_OUT));
    }
    title
}

/// RUNS: each run and its open subtrees, scrolled so that the selected row stands on the screen.
/// Where its rows do not all fit, the last row says how many are left out.
fn runs_panel(pen: &mut Pen<'_>, area: Area, page: &Page, view: &View) {
    let width = area.width;
    pen.border(0, area.y, width, Some(&runs_title(page)));
    // Where the page of the runs that ended today was cut, its last row says that more runs ended
    // today than it shows.
    let rows_inside = area.height - 1;
    let room = if page.more.ended {
        pen.text(
            2,
            area.y + rows_inside,
            width - 4,
            words::MORE_ENDED,
            Ink::Dim,
        );
        rows_inside - 1
    } else {
        rows_inside
    };
    for y in area.y + 1..area.y + area.height {
        pen.sides(y, &[0, width - 1]);
    }
    let lines = lines(page, view);
    if lines.is_empty() {
        // Where the page of the runs that ended today was cut, runs that ended today stand behind
        // it, which an API that keeps its contract never answers with no run on the page.
        // Where empty runs were left out, one of them may live or have ended today, and the title
        // counts them.
        let none = if page.more.empty > 0 {
            words::NO_RUN_SHOWN
        } else if page.more.ended {
            words::NO_RUN_LIVE
        } else {
            words::NO_RUN
        };
        pen.text(2, area.y + 1, width - 4, none, Ink::Dim);
        return;
    }
    // Where the rows do not all fit, the last row says how many are left out.
    let (room, more) = left_out(lines.len(), usize::from(room));
    let table_width = width - 6;
    let columns = run_columns(&lines, table_width);
    let names = RunNames::of(page, &columns);
    let selected = lines
        .iter()
        .position(|(row, _)| view.selected == Some(*row));
    let start = Scroll::start(&view.scroll.runs, selected, lines.len(), room);
    if more > 0 {
        pen.text(
            4,
            area.y + 1 + rows(room),
            width - 6,
            &format!("+{more} more"),
            Ink::Dim,
        );
    }
    for (offset, (row, line)) in lines.iter().skip(start).take(room).enumerate() {
        let y = area.y + 1 + rows(offset);
        let chosen = view.selected == Some(*row);
        let mut pieces = vec![marker(chosen)];
        match line {
            Line::Run(block) => {
                let mut cells: Vec<Cell> = columns
                    .iter()
                    .filter_map(|(column, wide)| {
                        run_cell(block, *column).map(|(mut text, ink)| {
                            if *column == Column::Tree {
                                text = names.runs.cut(&text, *wide);
                            }
                            (text, ink, *wide, column_fit(*column))
                        })
                    })
                    .collect();
                let used = cells
                    .iter()
                    .fold(0u16, |sum, (_, _, wide, _)| sum.saturating_add(*wide + GAP));
                cells.push((String::new(), Ink::Dim, 1, Fit::Figure));
                let mut row = table(cells);
                row.pop();
                row.extend(run_rest(block, table_width.saturating_sub(used)));
                pieces.extend(row);
            }
            Line::Card(card) => {
                let cells = columns
                    .iter()
                    .map(|(column, wide)| {
                        let (mut text, ink) = card_cell(card, *column);
                        text = match column {
                            Column::Tree => card_tree(card, *wide, &names.cards),
                            Column::Tier => names.tiers.cut(&text, *wide),
                            Column::Account => names.accounts.cut(&text, *wide),
                            _ => text,
                        };
                        (text, ink, *wide, column_fit(*column))
                    })
                    .collect();
                pieces.extend(table(cells));
            }
        }
        pen.line(2, y, width - 4, &pieces);
        if chosen {
            pen.ink(2, y, width - 4, Ink::Selected);
        }
    }
}

/// The ink of a share of a limit.
fn limit_ink(used: Share) -> Ink {
    match words::limit_mark(used) {
        Some(LimitMark::Alarm) => Ink::Alarm,
        Some(LimitMark::Warn) => Ink::Warn,
        None => Ink::Text,
    }
}

/// The bar of a share: a `#` for each eighth used, cut, and `-` for the rest.
pub fn bar(used: Share) -> String {
    let full = u64::from(used.parts()) * u64::from(BAR) / u64::from(Share::WHOLE.parts());
    let full = usize::try_from(full).unwrap_or(0).min(usize::from(BAR));
    format!(
        "[{}{}]",
        "#".repeat(full),
        "-".repeat(usize::from(BAR) - full)
    )
}

/// The pieces of a window of a limit, with its bar or without: `5h [####----] 46% out in 2h10m`.
fn window_pieces(window: &WindowCell, barred: bool) -> Vec<Piece> {
    let ink = limit_ink(window.used);
    let mut pieces = vec![(format!("{} ", window.label), Ink::Text)];
    if barred {
        pieces.push((bar(window.used), ink));
        pieces.push((" ".to_owned(), Ink::Text));
    }
    pieces.push((words::percent(window.used), ink));
    if let Some(out) = &window.runs_out {
        pieces.push((format!(" {out}"), Ink::Warn));
    }
    if let Some(reset) = &window.reset {
        pieces.push((format!(" {reset}"), Ink::Dim));
    }
    pieces
}

/// The items of an account in LIMITS, each a figure that stands whole: its windows, or that no
/// limit was read, and the share of the chosen projects.
fn limit_items(row: &LimitRow, barred: bool) -> Vec<Vec<Piece>> {
    let mut items: Vec<Vec<Piece>> = row
        .windows
        .iter()
        .map(|window| window_pieces(window, barred))
        .collect();
    if row.windows.is_empty() {
        items.push(vec![("no limit read yet".to_owned(), Ink::Dim)]);
    }
    if let Some(money) = &row.narrowed_today {
        items.push(vec![(format!("chosen {money}"), Ink::Dim)]);
    }
    items
}

/// The columns that pieces take.
fn pieces_width(pieces: &[Piece]) -> u16 {
    pieces.iter().fold(0u16, |sum, (text, _)| {
        sum.saturating_add(layout::width_of(text))
    })
}

/// Items packed on lines of `room` columns, with `gap` blanks between two on a line: an item that
/// does not fit beside those before it starts a line.
fn pack(items: Vec<Vec<Piece>>, room: u16, gap: u16) -> Vec<Vec<Piece>> {
    let mut lines = Vec::new();
    let mut line: Vec<Piece> = Vec::new();
    let mut used: u16 = 0;
    for item in items {
        let wide = pieces_width(&item);
        if !line.is_empty() && used.saturating_add(gap).saturating_add(wide) > room {
            lines.push(core::mem::take(&mut line));
            used = 0;
        }
        if !line.is_empty() {
            line.push((" ".repeat(usize::from(gap)), Ink::Text));
            used = used.saturating_add(gap);
        }
        used = used.saturating_add(wide);
        line.extend(item);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The lines of LIMITS in `room` columns, each with the place of its account in `limits`, its
/// accounts cut as `kept` keeps them.
///
/// The windows are figures and stand whole: the name of an account takes what the widest of them
/// leaves, and is cut around the mark with letters of its start and of its end, the accounts
/// together, so that each reads apart from the others where a place of the mark tells it apart
/// ([`layout::Cuts`]). An account's windows that do not fit on its line go
/// on the lines below it, under the first, and its windows have their bars where that takes no
/// line more.
fn limit_lines(limits: &[LimitRow], room: u16, kept: &layout::Kept) -> Vec<(usize, Vec<Piece>)> {
    let widest_item = limits
        .iter()
        .flat_map(|row| limit_items(row, false))
        .map(|item| pieces_width(&item))
        .max()
        .unwrap_or(0);
    let widest_name = limits
        .iter()
        .map(|row| layout::width_of(&row.account))
        .max()
        .unwrap_or(0);
    let name_width = widest_name
        .min(room.saturating_sub(GAP + widest_item))
        .max(widest_name.min(1));
    let items_room = room.saturating_sub(name_width + GAP);
    let names = kept.cuts(limits.iter().map(|row| (row.account.as_str(), name_width)));
    let mut lines = Vec::new();
    for (at, row) in limits.iter().enumerate() {
        let plain = pack(limit_items(row, false), items_room, GAP);
        let barred = pack(limit_items(row, true), items_room, GAP);
        let packed = if barred.len() <= plain.len()
            && barred.iter().all(|line| pieces_width(line) <= items_room)
        {
            barred
        } else {
            plain
        };
        for (number, line) in packed.into_iter().enumerate() {
            let name = if number == 0 {
                names.cut(&row.account, name_width)
            } else {
                String::new()
            };
            let pad = name_width.saturating_sub(layout::width_of(&name)) + GAP;
            let mut pieces = vec![
                (name, Ink::Strong),
                (" ".repeat(usize::from(pad)), Ink::Text),
            ];
            pieces.extend(line);
            lines.push((at, pieces));
        }
    }
    lines
}

/// The rows of TODAY in `count` rows of `width` columns: the total with the shares of the tiers
/// after it, wrapped, those that the rows do not hold folded into `+n tiers` with their share, and
/// the cache on the last rows, on two where one does not hold it.
fn today_lines(today: &TodayRow, width: u16, count: u16) -> Vec<Vec<Piece>> {
    let mut cache: Vec<Vec<Piece>> = Vec::new();
    if let Some(hit) = &today.cache_hit {
        cache.push(vec![(format!("cache hit {hit}"), Ink::Text)]);
    }
    cache.push(vec![(
        format!(
            "cold starts {}  {}",
            today.cold_starts, today.cold_start_cost
        ),
        Ink::Text,
    )]);
    let cache = pack(cache, width, GAP);
    let top_rows = usize::from(count).saturating_sub(cache.len()).max(1);
    let items = |kept: usize| -> Vec<Vec<Piece>> {
        let mut items = vec![vec![(today.money.clone(), Ink::Strong)]];
        items.extend(
            today.tiers[..kept]
                .iter()
                .map(|(tier, share)| vec![(format!("{tier} {share}%"), Ink::Text)]),
        );
        let folded = &today.tiers[kept..];
        if !folded.is_empty() {
            let share: u32 = folded.iter().map(|(_, share)| share).sum();
            let tiers = if folded.len() == 1 { "tier" } else { "tiers" };
            items.push(vec![(
                format!("+{} {tiers} {share}%", folded.len()),
                Ink::Text,
            )]);
        }
        items
    };
    // The tiers that the rows do not hold are folded into one item with the share that they
    // hold, the smallest first, so that the shares on the screen add up to the whole.
    let all = today.tiers.len();
    let mut lines = (0..=all)
        .rev()
        .map(|kept| pack(items(kept), width, 3))
        .find(|lines| lines.len() <= top_rows)
        .unwrap_or_else(|| pack(items(0), width, 3));
    if lines.len() > top_rows {
        // What the rows do not hold goes on the last of them, which the pen cuts.
        let rest: Vec<Piece> = lines.drain(top_rows..).flatten().collect();
        if let Some(last) = lines.last_mut() {
            last.push(("   ".to_owned(), Ink::Text));
            last.extend(rest);
        }
    }
    while lines.len() < top_rows {
        lines.push(Vec::new());
    }
    lines.extend(cache);
    lines
}

/// The borders of LIMITS and TODAY, with no rows.
fn bottom_borders(pen: &mut Pen<'_>, limits: Area, today: Area) {
    pen.border(limits.x, limits.y, limits.width, Some("LIMITS"));
    pen.border(today.x, today.y, today.width, Some("TODAY"));
    let right = today.x + today.width - 1;
    for y in limits.y + 1..limits.y + limits.height - 1 {
        pen.sides(y, &[0, today.x, right]);
    }
    let last = limits.y + limits.height - 1;
    pen.border(limits.x, last, limits.width, None);
    pen.border(today.x, last, today.width, None);
}

/// Whether an account has a window that warns or alarms.
fn warns(row: &LimitRow) -> bool {
    row.windows
        .iter()
        .any(|window| limit_ink(window.used) != Ink::Text)
}

/// The lines of LIMITS that `count` rows show. Where every line fits and the list was read whole,
/// all of them. Else the last row says how many accounts are left out and whether the list has
/// more, and the rows above it take the accounts that warn or alarm first and then the others, each
/// in the order of the list, while all the lines of each fit: so an account that warns or alarms
/// is never left out while one that does neither is shown.
fn limits_shown(page: &Page, lines: &[(usize, Vec<Piece>)], count: u16) -> Vec<Vec<Piece>> {
    let count = usize::from(count);
    if lines.len() <= count && !page.more.accounts {
        return lines.iter().map(|(_, line)| line.clone()).collect();
    }
    let room = count.saturating_sub(1);
    let first = (0..page.limits.len()).filter(|at| warns(&page.limits[*at]));
    let then = (0..page.limits.len()).filter(|at| !warns(&page.limits[*at]));
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    let mut used = 0;
    for at in first.chain(then) {
        let wanted = lines.iter().filter(|(account, _)| *account == at).count();
        if used + wanted > room {
            break;
        }
        used += wanted;
        taken.insert(at);
    }
    let mut shown: Vec<Vec<Piece>> = lines
        .iter()
        .filter(|(account, _)| taken.contains(account))
        .map(|(_, line)| line.clone())
        .collect();
    let left_out = page.limits.len() - taken.len();
    let more = match (left_out, page.more.accounts) {
        (0, _) => words::MORE_NOT_READ.to_owned(),
        (left_out, false) => format!("+{left_out} more"),
        (left_out, true) => format!("+{left_out} more, {}", words::MORE_NOT_READ),
    };
    if count > 0 {
        shown.push(vec![(more, Ink::Dim)]);
    }
    shown
}

/// LIMITS and TODAY, side by side, with the lines of LIMITS.
fn bottom(
    pen: &mut Pen<'_>,
    limits: Area,
    today: Area,
    page: &Page,
    lines: &[(usize, Vec<Piece>)],
) {
    bottom_borders(pen, limits, today);
    let count = limits.height - 2;
    let left_room = limits.width.saturating_sub(4);
    if page.limits.is_empty() {
        pen.text(
            2,
            limits.y + 1,
            left_room,
            "No account is known yet.",
            Ink::Dim,
        );
    }
    for (offset, line) in limits_shown(page, lines, count).iter().enumerate() {
        let y = limits.y + 1 + rows(offset);
        pen.line(2, y, left_room, line);
    }
    let right_room = today.width.saturating_sub(4);
    for (offset, line) in today_lines(&page.today, right_room, count)
        .iter()
        .take(usize::from(count))
        .enumerate()
    {
        let y = today.y + 1 + rows(offset);
        pen.line(today.x + 2, y, right_room, line);
    }
}

/// The key line while the person types into the field of a conversation.
const TYPING: &str = "You are writing, so each key is a letter.  ctrl+c quits";

/// The key line: the keys of the view, then those of the extensions, each with its words. Where
/// the line does not fit, the words give way in the order of [`GIVE_WAY`], and those of the
/// extensions, the last first, before the ones of [`LAST`]. The keys stand.
fn keys_line(pen: &mut Pen<'_>, area: Area, shown: &Shown<'_>) {
    let room = area.width.saturating_sub(1);
    if shown.view.is_typing() {
        // Each key of the page is a letter now, and the field says its own.
        pen.text(1, area.y, room, TYPING, Ink::Dim);
        return;
    }
    // The keys of the view stand in one list with those of the extensions, but for one that does
    // nothing here.
    let own = named(BINDINGS, shown);
    let bindings: Vec<&Binding> = own
        .iter()
        .copied()
        .chain(
            shown
                .extensions
                .iter()
                .flat_map(|extension| extension.bindings().iter()),
        )
        .collect();
    let line = |said: &[bool]| -> Vec<Piece> {
        let mut pieces: Vec<Piece> = vec![(" ".to_owned(), Ink::Text)];
        for (at, binding) in bindings.iter().enumerate() {
            if at > 0 {
                pieces.push(("  ".to_owned(), Ink::Text));
            }
            pieces.push((binding.keys.to_owned(), Ink::Strong));
            if said[at] {
                pieces.push((format!(" {}", binding.does), Ink::Dim));
            }
        }
        pieces
    };
    let at = |keys: &&str| own.iter().position(|binding| binding.keys == *keys);
    let order = (GIVE_WAY.iter().filter_map(at))
        .chain((own.len()..bindings.len()).rev())
        .chain(LAST.iter().filter_map(at));
    let mut said = vec![true; bindings.len()];
    let mut pieces = line(&said);
    for at in order {
        if pieces_width(&pieces) <= room {
            break;
        }
        said[at] = false;
        pieces = line(&said);
    }
    pen.line(area.x, area.y, room, &pieces);
}

/// The keys of `bindings` that do something on this page: the one of a conversation only where the
/// installation gives conversations.
fn named(bindings: &'static [Binding], shown: &Shown<'_>) -> Vec<&'static Binding> {
    let conversations = shown.page.is_some_and(|page| page.conversations);
    let does = |binding: &&Binding| conversations || binding.keys != CONVERSATION.keys;
    bindings.iter().filter(does).collect()
}

/// The lines of what is open over the page, its title, and the line that is selected.
fn overlay_lines(
    overlay: &Overlay,
    shown: &Shown<'_>,
    width: u16,
) -> (String, Vec<Vec<Piece>>, Option<usize>) {
    let page = shown.page;
    match overlay {
        Overlay::Keys => {
            let every: Vec<(&str, &str)> = named(EVERY, shown)
                .into_iter()
                .chain(
                    shown
                        .extensions
                        .iter()
                        .flat_map(|extension| extension.bindings().iter()),
                )
                .map(|binding| (binding.keys, binding.does))
                .collect();
            let wide = every
                .iter()
                .map(|(keys, _)| layout::width_of(keys))
                .max()
                .unwrap_or(0);
            let lines = every
                .into_iter()
                .map(|(keys, does)| {
                    vec![
                        (
                            format!("{keys:<width$}  ", width = usize::from(wide)),
                            Ink::Strong,
                        ),
                        (does.to_owned(), Ink::Text),
                    ]
                })
                .collect();
            ("KEYS".to_owned(), lines, None)
        }
        // It draws itself.
        Overlay::Conversation(..) => (String::new(), Vec::new(), None),
        Overlay::Inbox(mark) => {
            let items = page.map_or(&[][..], |page| page.needs_you.as_slice());
            let none = layout::Kept::default();
            let kept = page.map_or(&none, |page| &page.cuts);
            let unread = page.is_some_and(|page| page.inbox_unread);
            let mut lines = needs_lines(items.iter(), items, width.saturating_sub(2), kept)
                .into_iter()
                .map(|(_, pieces)| pieces)
                .collect::<Vec<_>>();
            if lines.is_empty() {
                // The list stands over the panel that says it, so it says that something else needs the person.
                let above = page.is_some_and(|page| !of_installation(page, width).is_empty());
                let (said, ink) = nothing(unread, above);
                lines.push(vec![(said.to_owned(), ink)]);
            }
            // The words of the marked item stand under its row, so every row before it keeps its
            // place.
            let on = |row: &&NeedsRow| mark.item == Some(Selected::NeedsYou(row.need));
            if let Some(row) = items.get(mark.at).filter(on) {
                let room = width.saturating_sub(2 + 4);
                let under = row
                    .lines(room)
                    .into_iter()
                    .map(|line| vec![(format!("    {line}"), Ink::Text)]);
                lines.splice(mark.at + 1..mark.at + 1, under);
            }
            let more = if page.is_some_and(|page| page.more.needs_you) {
                "+"
            } else {
                ""
            };
            let unread = if unread { UNREAD_TITLE } else { "" };
            (
                format!("INBOX ({}{more}){unread}", items.len()),
                lines,
                Some(mark.at),
            )
        }
        Overlay::Projects(picker) => {
            picker_lines(picker, page.is_some_and(|page| page.more.projects))
        }
        Overlay::Details(run, agent) => {
            let card = page.and_then(|page| {
                page.runs
                    .iter()
                    .filter(|block| block.run == *run)
                    .flat_map(|block| &block.cards)
                    .find(|card| card.branch.agent == *agent)
            });
            let Some(card) = card else {
                return (
                    "DETAILS".to_owned(),
                    vec![vec![(
                        "The card is no longer on the page.".to_owned(),
                        Ink::Dim,
                    )]],
                    None,
                );
            };
            let uses = page.and_then(|page| page.uses.as_ref());
            (
                format!("#{} {}", card.branch.number, card.name),
                details(card, uses, *agent),
                None,
            )
        }
        Overlay::Panel(panel) => {
            // The mark of a row takes two columns of each line.
            let lines = panel
                .lines(width.saturating_sub(2))
                .into_iter()
                .map(|line| vec![(line, Ink::Text)])
                .collect();
            (panel.title(), lines, None)
        }
    }
}

/// The lines of the picker of projects, which say where the list of projects has more.
fn picker_lines(picker: &Picker, unread: bool) -> (String, Vec<Vec<Piece>>, Option<usize>) {
    let title = if picker.chosen.is_empty() {
        "PROJECTS: all".to_owned()
    } else {
        format!("PROJECTS: {} chosen", picker.chosen.len())
    };
    let mut lines: Vec<Vec<Piece>> = picker
        .rows
        .iter()
        .map(|(id, path)| {
            let mark = if picker.chosen.contains(id) {
                "[x] "
            } else {
                "[ ] "
            };
            vec![(mark.to_owned(), Ink::Strong), (path.clone(), Ink::Text)]
        })
        .collect();
    if unread {
        lines.push(vec![(words::MORE_PROJECTS.to_owned(), Ink::Dim)]);
    }
    lines.push(vec![(
        "space chooses  a takes all  enter narrows  x closes".to_owned(),
        Ink::Dim,
    )]);
    (title, lines, Some(picker.at))
}

/// The lines of a card's details.
fn details(
    card: &CardRow,
    uses: Option<&(hive_core::id::AgentId, Vec<String>)>,
    agent: hive_core::id::AgentId,
) -> Vec<Vec<Piece>> {
    let label = |text: &str| (format!("{text:<10}"), Ink::Dim);
    let (state, ink) = card_state(&card.state);
    let mut lines = vec![
        vec![label("state"), (state, ink)],
        vec![label("role"), (card.role.clone(), Ink::Text)],
        vec![
            label("placed"),
            (
                [
                    &card.harness,
                    &card.tier,
                    &card.account,
                    &card.node,
                    &card.generation,
                ]
                .iter()
                .filter(|part| !part.is_empty())
                .map(|part| part.as_str())
                .collect::<Vec<_>>()
                .join("  "),
                Ink::Text,
            ),
        ],
        vec![label("time"), (card.duration.clone(), Ink::Text)],
        vec![label(""), (card.split.clone(), Ink::Text)],
        vec![label("requests"), (card.requests.clone(), Ink::Text)],
        vec![label("tokens"), (card.tokens.clone(), Ink::Text)],
        vec![label("cost"), (card.cost.clone(), Ink::Text)],
        vec![
            label("session"),
            (
                format!("{}  {}", card.cache, card.context)
                    .trim()
                    .to_owned(),
                Ink::Text,
            ),
        ],
    ];
    match uses {
        Some((of, tools)) if *of == agent => {
            if tools.is_empty() {
                let none = if card.tools_unknown {
                    "not known, the log holds no call"
                } else {
                    "no tool called"
                };
                lines.push(vec![label("uses"), (none.to_owned(), Ink::Dim)]);
            }
            for (at, tool) in tools.iter().enumerate() {
                let head = if at == 0 { "uses" } else { "" };
                lines.push(vec![label(head), (tool.clone(), Ink::Text)]);
            }
        }
        _ => lines.push(vec![label("uses"), ("loading".to_owned(), Ink::Dim)]),
    }
    lines
}

/// Draws what is open over the page in a frame of its own. A list that no mark moves says on its
/// last row how many rows it leaves out. Gives what the frame then holds of it: [`Drawn::open`] and
/// [`Drawn::completes`].
fn draw_overlay(
    pen: &mut Pen<'_>,
    area: Area,
    overlay: &Overlay,
    shown: &Shown<'_>,
) -> (bool, bool) {
    let inner = area.width.saturating_sub(4);
    let (title, lines, selected) = overlay_lines(overlay, shown, inner);
    pen.clear(area.x, area.y, area.width, area.height);
    pen.border(area.x, area.y, area.width, Some(&title));
    let last = area.y + area.height - 1;
    for y in area.y + 1..last {
        pen.sides(y, &[area.x, area.x + area.width - 1]);
    }
    pen.border(area.x, last, area.width, None);
    let room = usize::from(area.height.saturating_sub(2));
    // A list that no mark moves, as the details of a card, says on its last row how many rows it
    // leaves out. One with a mark, the inbox and the picker, scrolls to every row.
    let (room, more) = match selected {
        None => left_out(lines.len(), room),
        Some(_) => (room, 0),
    };
    // A panel may ask, so a line of it is in sight where every terminal has the room for it.
    let measure = match overlay {
        Overlay::Panel(_) => layout::most_width_of,
        _ => layout::width_of,
    };
    let wide = |line: &Vec<Piece>| {
        let width: u16 = line.iter().map(|(text, _)| measure(text)).sum();
        width > inner.saturating_sub(2)
    };
    // What became of a call stands over the last lines until the next key, so that frame says
    // nothing of what was in sight.
    let completes = match (overlay, shown.outcome) {
        (Overlay::Panel(panel), None) => panel.drawn(Sight {
            width: inner.saturating_sub(2),
            rows: usize::from(area.height.saturating_sub(2)),
            shown: (lines.iter().take(room))
                .take_while(|line| !wide(line))
                .count(),
        }),
        _ => false,
    };
    let moves = matches!(overlay, Overlay::Panel(panel) if panel.moves());
    let kept = &shown.view.scroll.overlay;
    let mut words_end = 0;
    if let (Overlay::Inbox(mark), Some(page)) = (overlay, shown.page) {
        // The words under the marked item come into sight with it, as many as there is room for.
        let under = lines.len().saturating_sub(page.needs_you.len().max(1));
        words_end = mark.at + under + 1;
        Scroll::start(kept, Some(mark.at + under), lines.len(), room);
    }
    let start = Scroll::start(kept, selected, lines.len(), room);
    // Where the window does not hold all the words of the marked item, its last row says so, as
    // they are read before the item is answered.
    let hidden = words_end.saturating_sub(start + room);
    let room = if hidden > 0 && room > 1 {
        let said = format!("+{} lines of this item more: {TALLER}", hidden + 1);
        pen.text(
            area.x + 4,
            last - 1,
            inner.saturating_sub(2),
            &said,
            Ink::Alarm,
        );
        room - 1
    } else {
        room
    };
    // The inbox scrolls to the place of its mark, and draws none where the item left.
    let bare = matches!(overlay, Overlay::Inbox(mark) if mark.item.is_none());
    let selected = selected.filter(|_| !bare);
    if more > 0 {
        pen.text(
            area.x + 4,
            area.y + 1 + rows(room),
            inner.saturating_sub(2),
            &if matches!(overlay, Overlay::Panel(_)) && !moves {
                format!("+{more} more: it takes no answer before the window shows them all")
            } else {
                format!("+{more} more")
            },
            Ink::Dim,
        );
    }
    for (offset, line) in lines.iter().skip(start).take(room).enumerate() {
        let y = area.y + 1 + rows(offset);
        let chosen = selected == Some(start + offset);
        let mut pieces = vec![marker(chosen)];
        pieces.extend(line.iter().cloned());
        pen.line(area.x + 2, y, inner, &pieces);
        if chosen {
            pen.ink(area.x + 2, y, inner, Ink::Selected);
        }
    }
    let open = (moves || lines.len() <= room) && !lines.iter().any(wide);
    (open, completes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::tests::sample_page;
    use crate::draw::{Shown, text};
    use crate::extend::{Panel, PanelStep};
    use crate::page::needs::Number;
    use crate::view::Marked;
    use crate::view::keys::Key;
    use proptest::prelude::*;

    /// A name of 1 to 64 characters, some of them wide.
    fn name() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            proptest::sample::select(vec!['a', 'k', 'z', '-', '_', '\u{e9}', '\u{6f22}']),
            1..=64,
        )
        .prop_map(|chars| chars.into_iter().collect())
    }

    /// A path of one to five names.
    fn path() -> impl Strategy<Value = String> {
        proptest::collection::vec(name(), 1..=5).prop_map(|names| names.join("/"))
    }

    /// The lines of the screen between the line that starts with `from` and the next border.
    fn panel<'a>(screen: &'a str, from: &str) -> Vec<&'a str> {
        screen
            .lines()
            .skip_while(|line| !line.starts_with(from))
            .skip(1)
            .take_while(|line| !line.starts_with('+'))
            .collect()
    }

    /// The sample with these answers changed by `change`, loaded whole, as a page.
    fn page_with(change: impl FnOnce(&mut crate::page::sample::Table)) -> Page {
        use crate::load::{Stale, load};
        use crate::page::zone::Zone;
        use hive_api::contract::query::ProjectSet;
        let mut table = crate::page::sample::Table::new();
        change(&mut table);
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .unwrap_or_else(|why| panic!("the sample loads: {why:?}"));
        Page::of(&loaded, loaded.at, &Zone::utc())
    }

    /// The page drawn with this overlay, as text.
    fn drawn(
        page: &Page,
        overlay: Option<crate::view::Overlay>,
        width: u16,
        height: u16,
    ) -> String {
        let mut view = View::new();
        view.overlay = overlay;
        text(
            &Shown {
                page: Some(page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            },
            width,
            height,
        )
    }

    /// A panel of twenty lines, which it moves, that keeps what each frame showed of them.
    struct Twenty(std::sync::Arc<std::sync::Mutex<Vec<Sight>>>);

    impl Panel for Twenty {
        fn title(&self) -> String {
            "twenty".to_owned()
        }

        fn lines(&self, width: u16) -> Vec<String> {
            (0..20)
                .map(|line| format!("line {line} of {width}"))
                .collect()
        }

        fn moves(&self) -> bool {
            true
        }

        fn drawn(&self, sight: Sight) -> bool {
            self.0.lock().unwrap().push(sight);
            sight.shown == 20
        }

        fn on_key(&mut self, _: Key) -> PanelStep {
            PanelStep::Close
        }
    }

    /// A panel that moves its three lines, the second of which is this one, and keeps what each frame
    /// showed of them.
    struct Moved(String, std::sync::Arc<std::sync::Mutex<Vec<Sight>>>);

    impl Panel for Moved {
        fn title(&self) -> String {
            "moved".to_owned()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            vec!["a line".to_owned(), self.0.clone(), "a line".to_owned()]
        }

        fn moves(&self) -> bool {
            true
        }

        fn drawn(&self, sight: Sight) -> bool {
            self.1.lock().unwrap().push(sight);
            false
        }

        fn on_key(&mut self, _: Key) -> PanelStep {
            PanelStep::Close
        }
    }

    #[test]
    fn a_panel_that_moves_its_lines_takes_no_key_while_one_of_them_is_cut() {
        let page = sample_page();
        // A terminal may draw a letter past ASCII in two columns, so a line of them has the room for that.
        let rows = |letter: &str, wide: usize| {
            [70, 71].map(|columns| {
                let line = "x".repeat(columns - 3 * wide) + &letter.repeat(3);
                (line, columns == 70)
            })
        };
        let lines = [
            ("x", 1),
            ("\u{3b1}", 2),
            ("\u{416}", 2),
            ("\u{b0}", 2),
            ("\u{6f22}", 2),
        ]
        .map(|(letter, wide)| rows(letter, wide));
        for (columns, open) in lines.into_iter().flatten() {
            let heard = std::sync::Arc::default();
            let mut view = View::new();
            let panel = Moved(columns.clone(), std::sync::Arc::clone(&heard));
            view.overlay = Some(Overlay::Panel(Box::new(panel)));
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            let mut screen = crate::draw::TextScreen::new(80, 24);
            let drawn = crate::draw::Screen::draw(&mut screen, &shown).unwrap();
            assert_eq!(drawn.open, open, "{columns}");
            // A line that is cut was not in sight, and what stands under it does not count.
            let shown = heard.lock().unwrap().pop().unwrap().shown;
            assert_eq!(shown, if open { 3 } else { 1 }, "{columns}");
        }
    }

    #[test]
    fn a_panel_hears_from_each_frame_how_many_of_its_lines_were_in_sight() {
        let page = sample_page();
        for (height, whole) in [(40, true), (22, false)] {
            let heard = std::sync::Arc::default();
            let panel = Twenty(std::sync::Arc::clone(&heard));
            let screen = drawn(&page, Some(Overlay::Panel(Box::new(panel))), 80, height);
            let lines = screen.lines().filter(|row| row.contains("line ")).count();
            let sight = heard.lock().unwrap().pop().unwrap();
            assert_eq!(sight.shown, lines, "at {height} rows:\n{screen}");
            assert_eq!(sight.shown == 20, whole, "at {height} rows:\n{screen}");
            assert_eq!(sight.rows >= 20, whole, "at {height} rows: {sight:?}");
            // The row that says how many are left out is one that the window has for them.
            let said = usize::from(screen.contains("more"));
            assert_eq!(said == 0, whole, "at {height} rows:\n{screen}");
            if !whole {
                assert_eq!(sight.rows, sight.shown + 1, "at {height} rows:\n{screen}");
            }
            let of = format!("line 0 of {} ", sight.width);
            assert!(screen.contains(&of), "the width of its lines:\n{screen}");
            assert!(!screen.contains("it takes no answer"), "{screen}");
        }
        // It holds an answer back itself, so a frame that shows a part of it lets the keys rest.
        let mut view = View::new();
        view.overlay = Some(Overlay::Panel(Box::new(Twenty(std::sync::Arc::default()))));
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        for (height, completes) in [(22, false), (40, true)] {
            let mut screen = crate::draw::TextScreen::new(80, height);
            let drawn = crate::draw::Screen::draw(&mut screen, &shown).unwrap();
            assert_eq!((drawn.open, drawn.completes), (true, completes), "{height}");
        }
        // A frame in which the outcome of a call stands over the panel tells it nothing.
        let heard = std::sync::Arc::default();
        let mut view = View::new();
        view.overlay = Some(Overlay::Panel(Box::new(Twenty(std::sync::Arc::clone(
            &heard,
        )))));
        let outcome = Outcome {
            what: "stop of reviewer".to_owned(),
            said: "Taken.".to_owned(),
            bad: false,
            more: 0,
        };
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: Some(&outcome),
            extensions: &[],
        };
        text(&shown, 80, 40);
        assert!(heard.lock().unwrap().is_empty());
    }

    #[test]
    fn a_row_that_asks_something_of_the_person_is_an_alarm_and_no_other_is() {
        let mut row = sample_page().needs_you[0].clone();
        for (alarm, want) in [(true, Ink::Alarm), (false, Ink::Dim)] {
            row.alarm = alarm;
            let (wait, ink, _) = needs_cells(&row).swap_remove(3);
            assert!(wait.starts_with(row.what), "{wait}");
            assert!(ink == want, "alarm {alarm}");
        }
    }

    #[test]
    fn a_list_of_the_api_that_was_not_all_read_says_that_it_has_more() {
        use crate::page::sample::LISTS;
        use crate::view::{Overlay, Picker};
        use hive_api::contract::query::ProjectSet;
        let page = page_with(|table| {
            for list in LISTS.iter().filter(|list| !list.starts_with("/v1/cost")) {
                table.answers.get_mut(*list).expect("a list of the sample")["next"] =
                    serde_json::json!("p2");
            }
        });
        let whole = page_with(|_| {});
        for width in [80u16, 120, 200] {
            let screen = drawn(&page, None, width, 40);
            for said in [
                "+ nodes online",
                &format!("NEEDS YOU ({}+)", page.needs_you.len()),
                &format!("RUNS ({}+ active)", page.live),
                words::MORE_ENDED,
                words::MORE_NOT_READ,
            ] {
                assert!(
                    screen.contains(said),
                    "{width} columns say {said:?}:\n{screen}"
                );
            }
            let runs = panel(&screen, "+- RUNS");
            assert!(
                runs.last()
                    .is_some_and(|line| line.contains(words::MORE_ENDED)),
                "{width} columns: the last row of RUNS says that more runs ended today:\n{screen}"
            );
            let limits: Vec<&str> = panel(&screen, "+- LIMITS")
                .into_iter()
                .map(|line| line.split('|').nth(1).unwrap_or_default().trim())
                .filter(|line| !line.is_empty())
                .collect();
            for (at, row) in whole.limits.iter().enumerate() {
                assert!(
                    limits
                        .iter()
                        .any(|line| line.starts_with(&format!("{} ", row.account))),
                    "{width} columns: the account of limit {at} stands:\n{screen}"
                );
            }
            assert_eq!(
                limits.last().copied(),
                Some(words::MORE_NOT_READ),
                "{width} columns: the row after the accounts says that more are not read:\n{screen}"
            );
            let inbox = drawn(&page, Some(Overlay::Inbox(Marked::default())), width, 40);
            assert!(
                inbox.contains(&format!("INBOX ({}+)", page.needs_you.len())),
                "{inbox}"
            );
            let picker = Overlay::Projects(Picker::of(&[], &ProjectSet::default()));
            let picker = drawn(&page, Some(picker), width, 40);
            assert!(picker.contains(words::MORE_PROJECTS), "{picker}");
            let screen = drawn(&whole, None, width, 40);
            for unsaid in [
                "+ nodes",
                "+)",
                "+ active",
                words::MORE_ENDED,
                words::MORE_NOT_READ,
            ] {
                assert!(
                    !screen.contains(unsaid),
                    "{width} columns: a list read whole says nothing of more:\n{screen}"
                );
            }
        }
    }

    #[test]
    fn limits_say_how_many_accounts_are_left_out_and_leave_out_none_that_warns_for_one_that_does_not()
     {
        use crate::page::sample::id;
        for (plain, warning, height) in [
            (9u16, 9u16, 24u16),
            (3, 12, 24),
            (12, 2, 24),
            (12, 2, 40),
            (1, 1, 24),
        ] {
            let page = page_with(|table| {
                let accounts = table.answers.get_mut("/v1/accounts").expect("the accounts");
                let template = |at: usize| accounts["items"][at].clone();
                let (quiet, loud) = (template(0), template(1));
                let mut items = Vec::new();
                for (n, (name, from)) in (0..plain)
                    .map(|n| (format!("p{n}"), &quiet))
                    .chain((0..warning).map(|n| (format!("w{n}"), &loud)))
                    .enumerate()
                {
                    let n = 960 + u16::try_from(n).expect("a few accounts");
                    let mut more = from.clone();
                    more["reference"]["account"] = serde_json::json!(id(n));
                    more["account"]["id"] = serde_json::json!(id(n));
                    more["account"]["name"] = serde_json::json!(name);
                    for limit in more["limits"].as_array_mut().expect("limits") {
                        limit["limit"]["account"]["account"] = serde_json::json!(id(n));
                    }
                    items.push(more);
                }
                accounts["items"] = serde_json::json!(items);
            });
            for width in [80u16, 200] {
                let screen = drawn(&page, None, width, height);
                let limits: Vec<&str> = panel(&screen, "+- LIMITS")
                    .into_iter()
                    .map(|line| line.split('|').nth(1).unwrap_or_default().trim())
                    .collect();
                let shown: Vec<&str> = limits
                    .iter()
                    .filter_map(|line| line.split_whitespace().next())
                    .filter(|name| {
                        (name.starts_with('p') || name.starts_with('w'))
                            && name[1..].chars().all(|c| c.is_ascii_digit())
                    })
                    .collect();
                let total = usize::from(plain + warning);
                let said = limits.last().copied().unwrap_or_default();
                if shown.len() < total {
                    assert_eq!(
                        said,
                        format!("+{} more", total - shown.len()),
                        "{width}x{height}:\n{screen}"
                    );
                } else {
                    assert!(
                        !said.contains("more"),
                        "{width}x{height}: nothing is left out:\n{screen}"
                    );
                }
                let warned = shown.iter().filter(|name| name.starts_with('w')).count();
                if shown.iter().any(|name| name.starts_with('p')) {
                    assert_eq!(
                        warned,
                        usize::from(warning),
                        "{width}x{height}: every account that warns stands before one that does not:\n{screen}"
                    );
                }
                assert!(
                    !shown.is_empty() || total == 0,
                    "{width}x{height}: some account stands:\n{screen}"
                );
            }
        }
    }

    /// The rows of a scrolled list at each step: the first of them, and where the mark stands.
    fn first_and_mark(rows: &[&str]) -> (String, usize) {
        let mark = rows
            .iter()
            .position(|line| line.contains("| > "))
            .unwrap_or_else(|| panic!("the mark stands in the list: {rows:#?}"));
        // The first row, without the mark.
        (rows[0].replacen("| > ", "|   ", 1), mark)
    }

    /// Moves the mark up from the last row of a scrolled list to its first and one further, and
    /// down again, and holds that the list stands still while the mark moves inside it.
    fn moves_inside_and_scrolls_at_the_edge(
        view: &mut View,
        page: &Page,
        rows: impl Fn(&View) -> Vec<String>,
    ) {
        let step = |view: &mut View, key: Key| {
            view.on_key(key, page, &[], &[]);
            let rows = rows(view);
            first_and_mark(&rows.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let (first, mark) = step(view, Key::Char('G'));
        assert!(mark > 2, "the mark stands low in a scrolled list: {mark}");
        for up in 1..=mark {
            let (now, at) = step(view, Key::Char('k'));
            assert_eq!(
                now, first,
                "the list stands still while the mark moves up inside it"
            );
            assert_eq!(at, mark - up, "the mark moves up one row");
        }
        let (scrolled, at) = step(view, Key::Char('k'));
        assert_ne!(scrolled, first, "at its edge the list scrolls");
        assert_eq!(at, 0, "the mark stays at the edge");
        let (now, at) = step(view, Key::Char('j'));
        assert_eq!(
            now, scrolled,
            "the list stands still while the mark moves down inside it"
        );
        assert_eq!(at, 1);
    }

    #[test]
    fn moving_up_in_a_scrolled_panel_moves_the_mark_and_the_panel_scrolls_only_at_its_edge() {
        use crate::page::sample::{agent_view, id};
        let page = page_with(|table| {
            let agents: Vec<_> = (1000..1040u16).map(|n| agent_view(n, None)).collect();
            table
                .answers
                .get_mut(&format!("/v1/runs/{}/tree", id(930)))
                .expect("the tree of export")["item"]["agents"] =
                serde_json::to_value(&agents).expect("the agents write");
        });
        let mut view = View::new();
        moves_inside_and_scrolls_at_the_edge(&mut view, &page, |view| {
            let screen = text(
                &Shown {
                    page: Some(&page),
                    view,
                    trouble: None,
                    outcome: None,
                    extensions: &[],
                },
                120,
                30,
            );
            panel(&screen, "+- RUNS")
                .into_iter()
                .map(str::to_owned)
                .collect()
        });
    }

    #[test]
    fn moving_up_in_the_inbox_moves_the_mark_and_the_inbox_scrolls_only_at_its_edge() {
        let page = page_with(|table| {
            let sessions = table
                .answers
                .get_mut("/v1/sessions?needs_you=true")
                .expect("the sessions that need you");
            let item = sessions["items"][0].clone();
            sessions["items"] = serde_json::json!(vec![item; 40]);
            // Many accounts leave the lists over the page few rows.
            let accounts = table.answers.get_mut("/v1/accounts").expect("the accounts");
            let account = accounts["items"][0].clone();
            accounts["items"] = serde_json::json!(vec![account; 12]);
        });
        let mut view = View::new();
        view.on_key(Key::Char('i'), &page, &[], &[]);
        moves_inside_and_scrolls_at_the_edge(&mut view, &page, |view| {
            let screen = text(
                &Shown {
                    page: Some(&page),
                    view,
                    trouble: None,
                    outcome: None,
                    extensions: &[],
                },
                120,
                30,
            );
            screen
                .lines()
                .skip_while(|line| !line.contains("+- INBOX"))
                .skip(1)
                .take_while(|line| !line.contains("+---"))
                .map(str::to_owned)
                .collect()
        });
        // A list that opens over the page starts at its first row.
        view.on_key(Key::Esc, &page, &[], &[]);
        view.on_key(Key::Char('?'), &page, &[], &[]);
        let screen = text(
            &Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            },
            120,
            20,
        );
        let first = screen
            .lines()
            .skip_while(|line| !line.contains("+- KEYS"))
            .nth(1)
            .unwrap_or_default();
        assert!(
            first.contains(EVERY[0].keys),
            "the list of the keys starts at its first row:\n{screen}"
        );
    }

    #[test]
    fn a_mark_whose_item_left_is_drawn_on_no_row_of_the_inbox() {
        use crate::view::Overlay;
        let page = sample_page();
        let marks = |mark: Marked| {
            let mut view = View::new();
            view.overlay = Some(Overlay::Inbox(mark));
            let area = ratatui::layout::Rect::new(0, 0, 80, 30);
            let mut buffer = Buffer::empty(area);
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            draw(&mut buffer, &shown, Depth::Plain);
            // The mark is a style of its cells, so the cells of the marked row differ in it.
            buffer
                .content()
                .iter()
                .filter(|cell| cell.modifier.contains(ratatui::style::Modifier::REVERSED))
                .count()
        };
        let item = Some(Selected::NeedsYou(page.needs_you[0].need));
        let on = marks(Marked { item, at: 0 });
        let off = marks(Marked { item: None, at: 0 });
        assert!(on > off, "the mark is drawn: {on} cells and {off} without");
        assert_eq!(off, 0, "no row is marked");
    }

    #[test]
    fn what_became_of_a_call_stands_whole_above_the_key_line_over_every_panel() {
        use crate::view::Overlay;
        let page = sample_page();
        let outcome = Outcome {
            what: "pause of reviewer, run payments, project media/clips, 01b8eec3".to_owned(),
            said: "Refused. Hive may not steer sessions yet: the setting steer of the installation is off, and a person sets it."
                .to_owned(),
            bad: true,
            more: 2,
        };
        for overlay in [None, Some(Overlay::Keys)] {
            let mut view = View::new();
            view.overlay = overlay;
            let screen = text(
                &Shown {
                    page: Some(&page),
                    view: &view,
                    trouble: None,
                    outcome: Some(&outcome),
                    extensions: &[],
                },
                80,
                20,
            );
            let lines: Vec<&str> = screen.lines().collect();
            let from = lines
                .iter()
                .position(|line| line.contains("pause of reviewer"))
                .unwrap_or_else(|| panic!("it is named:\n{screen}"));
            let inside: Vec<&str> = lines[from + 1..lines.len() - 2]
                .iter()
                .map(|line| line.trim_matches(['|', ' ']))
                .collect();
            assert_eq!(inside.join(" "), outcome.said, "whole:\n{screen}");
            assert!(
                lines[lines.len() - 2].starts_with("+- 2 more after a key ---"),
                "{screen}"
            );
            assert!(lines[lines.len() - 1].contains("q quit"), "{screen}");
        }
    }

    #[test]
    fn a_window_too_small_for_the_page_says_what_waits_for_the_person() {
        let page = sample_page();
        let outcome = |bad| Outcome {
            what: "stop of reviewer".to_owned(),
            said: "Refused. No.".to_owned(),
            bad,
            more: 0,
        };
        let said = |panel: bool, outcome: Option<&Outcome>, width, height| {
            let mut view = View::new();
            if panel {
                view.overlay = Some(Overlay::Panel(Box::new(Lines(vec!["stop?".to_owned()]))));
            }
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome,
                extensions: &[],
            };
            let screen = text(&shown, width, height);
            screen
                .lines()
                .collect::<Vec<_>>()
                .join(" ")
                .trim_end()
                .to_owned()
        };
        // At 40 columns every word of it stands, on as many rows as it needs.
        let size = |width, height| {
            format!(
                "The cockpit needs 80 columns and 20 rows: this terminal has {width} and {height}."
            )
        };
        assert_eq!(said(false, None, 40, 10), size(40, 10));
        assert_eq!(said(false, None, 80, 19), size(80, 19));
        let question = "A question is open, and waits for your answer until then.";
        assert_eq!(
            said(true, None, 40, 10),
            format!("{} {question}", size(40, 10))
        );
        let call = "What is said of a call waits for you until then.";
        let (bad, good) = (outcome(true), outcome(false));
        assert_eq!(
            said(false, Some(&bad), 60, 12),
            format!("{} {call}", size(60, 12))
        );
        assert_eq!(said(false, Some(&good), 60, 12), size(60, 12));
        assert_eq!(
            said(true, None, 40, 1),
            "The cockpit needs 80 columns and 20",
            "one row"
        );
    }

    #[test]
    fn the_words_of_a_call_take_six_rows_and_no_more() {
        let page = sample_page();
        let view = View::new();
        let rows = |words: usize| {
            let outcome = Outcome {
                what: "stop of reviewer".to_owned(),
                said: vec!["w".repeat(70); words].join(" "),
                bad: true,
                more: 0,
            };
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: Some(&outcome),
                extensions: &[],
            };
            let screen = text(&shown, 80, 20);
            (
                screen.matches(&"w".repeat(70)).count(),
                screen.contains("w~"),
            )
        };
        assert_eq!(rows(6), (6, false));
        assert_eq!(rows(7), (6, true));
    }

    #[test]
    fn more_words_than_the_place_holds_end_with_the_mark_of_a_cut() {
        let page = sample_page();
        let outcome = Outcome {
            what: "stop".to_owned(),
            said: "word\n\u{1b}[31m ".repeat(200),
            bad: true,
            more: 0,
        };
        let view = View::new();
        let screen = text(
            &Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: Some(&outcome),
                extensions: &[],
            },
            80,
            20,
        );
        let last = screen.lines().rev().nth(2).unwrap_or_default();
        assert!(last.trim_end_matches(['|', ' ']).ends_with('~'), "{screen}");
        assert!(!screen.contains('\u{1b}'), "{screen}");
    }

    #[test]
    fn the_list_of_the_keys_shows_every_key_at_the_least_size() {
        use crate::view::Overlay;
        /// An extension of three keys.
        struct Three;
        impl crate::extend::Extension for Three {
            fn bindings(&self) -> &'static [Binding] {
                &[
                    Binding {
                        keys: "s",
                        does: "stop the session",
                    },
                    Binding {
                        keys: "z",
                        does: "pause the session",
                    },
                    Binding {
                        keys: "e",
                        does: "answer the question",
                    },
                ]
            }

            fn on_key(
                &self,
                _: Key,
                _: Option<&Selected>,
                _: &Page,
            ) -> Option<crate::extend::Reply> {
                None
            }
        }
        let page = sample_page();
        let mut view = View::new();
        view.overlay = Some(Overlay::Keys);
        let extensions: &[&dyn crate::extend::Extension] = &[&Three];
        let screen = text(
            &Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions,
            },
            80,
            20,
        );
        for binding in EVERY
            .iter()
            .chain(crate::extend::Extension::bindings(&Three))
        {
            assert!(
                screen
                    .lines()
                    .any(|line| line.contains(binding.keys) && line.contains(&binding.does[..4])),
                "{:?} is listed:\n{screen}",
                binding.keys
            );
        }
        assert!(!screen.contains(" more"), "none is left out:\n{screen}");
    }

    /// A question of eighteen lines, of which the last says what the key does.
    struct Long;

    impl crate::extend::Panel for Long {
        fn title(&self) -> String {
            "LONG".to_owned()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            (1..=17)
                .map(|n| format!("account {n:02}"))
                .chain(["enter stops it, and it cannot be undone".to_owned()])
                .collect()
        }

        fn on_key(&mut self, _: Key) -> crate::extend::PanelStep {
            crate::extend::PanelStep::Stay
        }
    }

    #[test]
    fn a_question_keeps_its_last_line_in_a_low_terminal() {
        let page = sample_page();
        let mut view = View::new();
        view.overlay = Some(Overlay::Panel(Box::new(Long)));
        let screen = text(
            &Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            },
            80,
            24,
        );
        assert!(screen.contains("account 01"), "{screen}");
        assert!(screen.contains("it cannot be undone"), "{screen}");
        assert!(!screen.contains(" more"), "none is left out:\n{screen}");
    }

    /// A question of these lines.
    struct Lines(Vec<String>);

    impl crate::extend::Panel for Lines {
        fn title(&self) -> String {
            "LINES".to_owned()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            self.0.clone()
        }

        fn on_key(&mut self, _: Key) -> crate::extend::PanelStep {
            crate::extend::PanelStep::Stay
        }
    }

    #[test]
    fn a_frame_says_whether_the_whole_of_a_question_stands_on_it() {
        use crate::draw::{Screen as _, TextScreen};
        let page = sample_page();
        let frame = |lines: Vec<String>, height, outcome: Option<&Outcome>| {
            let mut view = View::new();
            view.overlay = Some(Overlay::Panel(Box::new(Lines(lines))));
            let mut screen = TextScreen::new(80, height);
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome,
                extensions: &[],
            };
            let drawn = screen.draw(&shown).expect("a screen of text draws");
            (drawn, screen.last().to_owned())
        };
        let of = |count: usize| vec!["a line".to_owned(); count];
        let (whole, part) = (
            Drawn {
                page: true,
                open: true,
                completes: false,
            },
            Drawn {
                page: true,
                ..Drawn::default()
            },
        );
        // Sixteen lines are the most of the smallest window.
        assert_eq!(frame(of(16), LOWEST, None).0, whole);
        let (drawn, screen) = frame(of(17), LOWEST, None);
        assert_eq!(drawn, part);
        assert!(screen.contains("+2 more: it takes no answer"), "{screen}");
        assert_eq!(frame(of(17), LOWEST + 1, None).0, whole);
        // A line that is cut is not shown whole either.
        assert_eq!(frame(vec!["x".repeat(70)], LOWEST, None).0, whole);
        assert_eq!(frame(vec!["x".repeat(71)], LOWEST, None).0, part);
        // It is as wide as it is drawn: a digit with U+FE0F takes two columns, and what stands behind
        // them is then out of sight.
        let keys = |count: usize| vec!["1\u{fe0f}".repeat(count) + "end"];
        let (drawn, screen) = frame(keys(33), LOWEST, None);
        assert_eq!((drawn, screen.contains("end")), (whole, true), "{screen}");
        let (drawn, screen) = frame(keys(34), LOWEST, None);
        assert_eq!((drawn, screen.contains("end")), (part, false), "{screen}");
        // Nor is what the words of a call stand over, and a window too small for the page has none.
        let outcome = Outcome {
            what: "stop of reviewer".to_owned(),
            said: "The daemon took it.".to_owned(),
            bad: false,
            more: 0,
        };
        assert_eq!(frame(of(1), LOWEST, Some(&outcome)).0, part);
        assert_eq!(frame(of(1), LOWEST - 1, None).0, Drawn::default());
    }

    /// An extension that binds `z`.
    struct Stop;

    impl crate::extend::Extension for Stop {
        fn bindings(&self) -> &'static [Binding] {
            &[Binding {
                keys: "z",
                does: "stop",
            }]
        }

        fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<crate::extend::Reply> {
            None
        }
    }

    /// An extension that binds three keys, whose words do not all fit at 80 columns.
    struct Three;

    impl crate::extend::Extension for Three {
        fn bindings(&self) -> &'static [Binding] {
            &[
                Binding {
                    keys: "z",
                    does: "pause",
                },
                Binding {
                    keys: "v",
                    does: "stop",
                },
                Binding {
                    keys: "w",
                    does: "rules",
                },
            ]
        }

        fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<crate::extend::Reply> {
            None
        }
    }

    #[test]
    fn the_key_line_holds_every_key_at_80_columns_and_every_word_where_there_is_room() {
        let mut page = sample_page();
        page.conversations = true;
        let view = View::new();
        for (width, extensions) in [
            (80u16, &[][..]),
            (80, &[&Stop as &dyn crate::extend::Extension][..]),
            (80, &[&Three as &dyn crate::extend::Extension][..]),
            (120, &[][..]),
            (200, &[&Stop as &dyn crate::extend::Extension][..]),
        ] {
            let screen = text(
                &Shown {
                    page: Some(&page),
                    view: &view,
                    trouble: None,
                    outcome: None,
                    extensions,
                },
                width,
                40,
            );
            let line = screen.lines().last().unwrap_or_default();
            let bindings: Vec<&Binding> = BINDINGS
                .iter()
                .chain(extensions.iter().flat_map(|extension| extension.bindings()))
                .collect();
            let mut rest = line;
            for binding in &bindings {
                let at = rest.find(binding.keys).unwrap_or_else(|| {
                    panic!(
                        "{width} columns: the key line holds {:?}: {line:?}",
                        binding.keys
                    )
                });
                rest = &rest[at + binding.keys.len()..];
            }
            if width == 200 {
                for binding in &bindings {
                    assert!(
                        line.contains(&format!("{} {}", binding.keys, binding.does)),
                        "{width} columns: the key line holds {:?} with its words: {line:?}",
                        binding.keys
                    );
                }
            }
            if width == 80 {
                assert!(
                    line.contains("i inbox") && line.contains("q quit"),
                    "{width} columns: the words of i and q give way last: {line:?}"
                );
            }
        }
    }

    /// An extension that binds these keys.
    struct Keys(&'static [Binding]);

    impl crate::extend::Extension for Keys {
        fn bindings(&self) -> &'static [Binding] {
            self.0
        }

        fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<crate::extend::Reply> {
            None
        }
    }

    #[test]
    fn the_words_of_the_inbox_give_way_before_those_of_leaving() {
        const fn key(keys: &'static str) -> Binding {
            Binding { keys, does: "do" }
        }
        const MANY: &[Binding] = &[
            key("a"),
            key("b"),
            key("d"),
            key("e"),
            key("f"),
            key("m"),
            key("s"),
            key("t"),
            key("u"),
            key("v"),
            key("w"),
            key("y"),
        ];
        let page = sample_page();
        let view = View::new();
        let mut met = Vec::new();
        for count in 0..=MANY.len() {
            let keys = Keys(&MANY[..count]);
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[&keys as &dyn crate::extend::Extension],
            };
            let screen = text(&shown, 80, 40);
            let line = screen.lines().last().unwrap_or_default();
            met.push((line.contains("i inbox"), line.contains("q quit")));
        }
        assert_eq!(met.first(), Some(&(true, true)));
        assert!(met.contains(&(false, true)), "i gives way alone: {met:?}");
        assert!(!met.contains(&(true, false)), "q outlives i: {met:?}");
    }

    #[test]
    fn the_tail_of_a_run_gives_way_on_its_own_row_and_every_shared_figure_stands_at_80_columns() {
        use crate::page::sample::id;
        // The run `export` holds an item of unknown cost, and needs the person twice.
        let page = page_with(|table| {
            table
                .answers
                .get_mut("/v1/runs?ended=false")
                .expect("the live runs")["items"][0]["cost"]["unpriced"] = serde_json::json!(1);
            table
                .answers
                .get_mut(&format!("/v1/runs/{}/tree", id(930)))
                .expect("the tree of export")["item"]["run"]["cost"]["unpriced"] =
                serde_json::json!(1);
        });
        let screen = drawn(&page, None, 80, 40);
        let runs = panel(&screen, "+- RUNS");
        let export = runs
            .iter()
            .find(|line| line.contains("$18.40 +1 unpriced"))
            .unwrap_or_else(|| panic!("the cost of export stands:\n{screen}"));
        assert!(
            export.contains("agents 7h00m") && !export.contains("tasks"),
            "the tasks of export give way on its row, and its agent time stands: {export:?}"
        );
        assert!(
            runs.iter()
                .any(|line| line.contains("$0.51 +1 unpriced") && line.contains("agents 30m")),
            "the tail of ep-9 stands on its row:\n{screen}"
        );
        for figure in ["g2", "warm 38m", "ctx 41%", "WAITING 12m", "$4.00"] {
            assert!(
                runs.iter().any(|line| line.contains(figure)),
                "{figure} stands in its card:\n{screen}"
            );
        }
    }

    /// The cases of the kind `runs` of the table of the words of the web shell (B17's
    /// `ui/tests/shell/words.cases.json`): how many runs the panel shows, whether the page of the
    /// runs that ended was cut, how many empty runs were left out, and what the panel says beside
    /// its rows.
    const RUNS_WORDS: [(usize, bool, u64, &[&str]); 7] = [
        (0, false, 0, &["No run is live, and none ended today."]),
        (
            0,
            true,
            0,
            &[
                "No run is live.",
                "More runs ended today than are shown here.",
            ],
        ),
        (2, false, 0, &[]),
        (2, true, 0, &["More runs ended today than are shown here."]),
        (0, false, 3, &["No run to show."]),
        (
            0,
            true,
            3,
            &[
                "No run to show.",
                "More runs ended today than are shown here.",
            ],
        ),
        (2, false, 3, &[]),
    ];

    /// The title of RUNS says how many empty runs were left out and how they are seen, on the
    /// narrowest screen too, and nothing where none was.
    #[test]
    fn the_title_of_runs_says_how_many_empty_runs_were_left_out() {
        for (left_out, want) in [(0, false), (281, true)] {
            let page = page_with(|table| {
                let live = table
                    .answers
                    .get_mut("/v1/runs?ended=false")
                    .expect("the live runs");
                live["left_out"] = serde_json::json!(left_out);
            });
            let screen = drawn(&page, None, 80, 24);
            let said = format!("{left_out} {}", words::EMPTY_LEFT_OUT);
            assert_eq!(screen.contains(&said), want, "{screen}");
        }
        // Beside a quiet run the title counts both.
        let page = page_with(|table| {
            let live = table
                .answers
                .get_mut("/v1/runs?ended=false")
                .expect("the live runs");
            live["left_out"] = serde_json::json!(281);
            live["items"][0]["needs_you"] = serde_json::json!(0);
            live["items"][0]["quiet_since"] = serde_json::json!("2030-01-04T13:30:00.000Z");
            live["items"][0]["closes_at"] = serde_json::json!("2030-01-04T14:30:00.000Z");
        });
        let screen = drawn(&page, None, 80, 24);
        let title = format!("RUNS (1 active, 1 quiet), 281 {}", words::EMPTY_LEFT_OUT);
        assert!(screen.contains(&title), "{screen}");
        // With nothing but empty runs, the panel says neither that none is live nor that none ended.
        let page = page_with(|table| {
            for (list, left_out) in [("/v1/runs?ended=false", 1), ("/v1/runs?ended=true", 2)] {
                let list = table.answers.get_mut(list).expect("a list of the runs");
                list["items"] = serde_json::json!([]);
                list["left_out"] = serde_json::json!(left_out);
            }
        });
        let screen = drawn(&page, None, 80, 24);
        assert!(screen.contains(words::NO_RUN_SHOWN), "{screen}");
        assert!(!screen.contains(words::NO_RUN_LIVE), "{screen}");
        assert!(
            screen.contains(&format!("3 {}", words::EMPTY_LEFT_OUT)),
            "{screen}"
        );
    }

    #[test]
    fn the_words_of_the_panel_of_runs_are_those_of_the_web_shell() {
        for (shown, cut, left_out, want) in RUNS_WORDS {
            let page = page_with(|table| {
                let ended = table
                    .answers
                    .get_mut("/v1/runs?ended=true")
                    .expect("the runs that ended");
                ended["items"] = serde_json::json!([]);
                ended["left_out"] = serde_json::json!(left_out);
                if cut {
                    ended["next"] = serde_json::json!("p2");
                }
                if shown == 0 {
                    table
                        .answers
                        .get_mut("/v1/runs?ended=false")
                        .expect("the live runs")["items"] = serde_json::json!([]);
                }
            });
            assert_eq!(page.runs.len(), shown);
            assert_eq!(page.more.ended, cut);
            assert_eq!(page.more.empty, left_out);
            for width in [80u16, 120, 200] {
                let screen = drawn(&page, None, width, 40);
                let said: Vec<&str> = panel(&screen, "+- RUNS")
                    .into_iter()
                    .map(|row| row[1..row.len() - 1].trim())
                    .filter(|row| !row.is_empty())
                    .skip(lines(&page, &View::new()).len())
                    .collect();
                assert_eq!(
                    said, want,
                    "{width} columns, {shown} runs shown, the list of ended runs cut: {cut}, {left_out} left out:\n{screen}"
                );
            }
        }
    }

    #[test]
    fn the_note_of_a_zone_that_is_not_known_stands_before_the_projects_and_is_never_cut() {
        for zone in [
            "Mars/Olympus_Mons",
            "Mars/Valles_Marineris/Coprates_Chasma_Station",
        ] {
            let page = page_with(|table| {
                table
                    .answers
                    .get_mut("/v1/installation")
                    .expect("the installation")["zone"] = serde_json::json!(zone);
            });
            assert_eq!(page.head.zone.as_deref(), Some(zone));
            let mut long = page.clone();
            long.head.node = "workstation-of-the-studio-in-the-basement".to_owned();
            long.head.projects = "shop-backend, media-library, books".to_owned();
            for (page, width) in [(&page, 80u16), (&page, 120), (&long, 80), (&long, 200)] {
                let screen = drawn(page, None, width, 40);
                let head = screen.lines().next().unwrap_or_default();
                let note = head.find(", no zone").unwrap_or_else(|| {
                    panic!("{width} columns: the head says that its zone is not known: {head:?}")
                });
                assert!(
                    head[note..].contains(": times in UTC"),
                    "{width} columns: the note says that times are in UTC: {head:?}"
                );
                assert!(
                    head.find(", projects:")
                        .is_none_or(|projects| projects > note),
                    "{width} columns: the note stands before the projects: {head:?}"
                );
                assert!(
                    head.contains("2 nodes online") && head.ends_with(&page.head.time),
                    "{width} columns: the figures stand: {head:?}"
                );
                // The figures and the least of the projects leave the note this room: it stands
                // whole where it fits there.
                let free = usize::from(width)
                    - page.head.time.len()
                    - 3
                    - " HIVE  ".len()
                    - "2 nodes online".len()
                    - PROJECTS.len()
                    - page
                        .head
                        .projects
                        .len()
                        .min(usize::from(layout::NAME_LEAST));
                let whole = format!(", no zone {zone}: times in UTC");
                assert_eq!(
                    head.contains(&whole),
                    whole.len() <= free,
                    "{width} columns: the note stands whole where it fits in what the figures and the projects leave: {head:?}"
                );
            }
        }
    }

    #[test]
    fn in_the_head_the_zone_gives_way_before_the_projects_and_reads_no_zone_where_it_has_no_room() {
        let projects = "shop-backend, media-library, books";
        for zone in [
            "Mars/Olympus_Mons",
            "Mars/Valles_Marineris/Coprates_Chasma_Station",
        ] {
            let mut page = page_with(|table| {
                table
                    .answers
                    .get_mut("/v1/installation")
                    .expect("the installation")["zone"] = serde_json::json!(zone);
            });
            page.head.node = "workstation-of-the-studio-in-the-basement".to_owned();
            page.head.projects = projects.to_owned();
            // Every width from 80 to 100 gives the zone every room from none to twenty columns,
            // those of one to three among them, at which it gives way.
            for width in (80u16..=100).chain([120, 200]) {
                let screen = drawn(&page, None, width, 40);
                let head = screen.lines().next().unwrap_or_default();
                let note = head
                    .find(", no zone")
                    .unwrap_or_else(|| panic!("{width} columns: the note stands: {head:?}"));
                let at = head.find(PROJECTS).unwrap_or_else(|| {
                    panic!("{width} columns: the projects stand after the note: {head:?}")
                });
                assert!(
                    at > note && head[note..at].ends_with(": times in UTC"),
                    "{width} columns: the words of the note stand whole before the projects: {head:?}"
                );
                let shown = head[at + PROJECTS.len()..]
                    .split("  ")
                    .next()
                    .unwrap_or_default();
                assert!(
                    layout::width_of(shown) >= layout::NAME_LEAST
                        && (shown == projects
                            || shown.ends_with('~')
                                && projects.starts_with(&shown[..shown.len() - 1])),
                    "{width} columns: the projects keep their least columns with the mark: {head:?}"
                );
                // The zone stands, whole or cut from its middle, where it has its least columns,
                // and else the note says no zone at all.
                let named = &head[note + ", no zone".len()..at - ": times in UTC".len()];
                assert!(
                    named.is_empty()
                        || named.starts_with(' ')
                            && layout::width_of(&named[1..]) >= layout::NAME_LEAST,
                    "{width} columns: {named:?} is the zone with its least columns, or nothing: {head:?}"
                );
            }
        }
        let mut page = page_with(|table| {
            table
                .answers
                .get_mut("/v1/installation")
                .expect("the installation")["zone"] =
                serde_json::json!("Mars/Valles_Marineris/Coprates_Chasma_Station");
        });
        page.head.node = "workstation-of-the-studio-in-the-basement".to_owned();
        page.head.projects = projects.to_owned();
        let head = |width: u16| {
            drawn(&page, None, width, 40)
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        assert_eq!(
            head(80),
            " HIVE  2 nodes online, no zone: times in UTC, projects: shop~  Fri 4 Jan  10:00"
        );
        assert_eq!(
            head(90),
            " HIVE  2 nodes online, no zone Coprates_~: times in UTC, projects: sho~  Fri 4 Jan  10:00"
        );
    }

    #[test]
    fn in_the_head_the_node_gives_way_before_the_projects_and_its_comma_with_it() {
        // The projects that the head shows after `, projects: `, up to the blanks before the time.
        let projects_of = |head: &str| -> String {
            let at = head
                .find(PROJECTS)
                .unwrap_or_else(|| panic!("the head names the projects: {head:?}"));
            head[at + PROJECTS.len()..]
                .split("  ")
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        let projects = "shop-backend, media-library, books";
        let mut page = sample_page();
        page.head.node = "workstation-of-the-studio-in-the-basement".to_owned();
        page.head.projects = projects.to_owned();
        for width in [80u16, 100, 120, 200] {
            let screen = drawn(&page, None, width, 40);
            let head = screen.lines().next().unwrap_or_default();
            let shown = projects_of(head);
            assert!(
                layout::width_of(&shown) >= layout::NAME_LEAST
                    && (shown == projects
                        || shown.ends_with('~') && projects.starts_with(&shown[..shown.len() - 1])),
                "{width} columns: the projects keep their least columns with the mark: {head:?}"
            );
            assert!(
                head.starts_with(" HIVE  workstatio") && head.contains("basement, 2 nodes online"),
                "{width} columns: the node stands, cut around the mark, with its comma: {head:?}"
            );
        }
        assert_eq!(
            drawn(&page, None, 80, 40)
                .lines()
                .next()
                .unwrap_or_default(),
            " HIVE  workstatio~he-basement, 2 nodes online, projects: sho~  Fri 4 Jan  10:00"
        );
        // Where a zone that is not known leaves the node fewer than its least columns beside the
        // projects, the node gives way, and its comma with it, and the projects keep theirs.
        let mut zoned = page_with(|table| {
            table
                .answers
                .get_mut("/v1/installation")
                .expect("the installation")["zone"] = serde_json::json!("Mars/Olympus_Mons");
        });
        zoned.head.node = page.head.node.clone();
        zoned.head.projects = projects.to_owned();
        let screen = drawn(&zoned, None, 100, 40);
        let head = screen.lines().next().unwrap_or_default();
        assert_eq!(
            head,
            " HIVE  2 nodes online, no zone Mars/Olympus_Mons: times in UTC, projects: shop-b~  Fri 4 Jan  10:00"
        );
        assert_eq!(projects_of(head), "shop-b~");
    }

    #[test]
    fn runs_says_on_its_last_row_how_many_rows_it_leaves_out() {
        use crate::page::sample::LISTS;
        let whole = sample_page();
        let view = View::new();
        let count = lines(&whole, &view).len();
        let cut = page_with(|table| {
            for list in LISTS.iter().filter(|list| !list.starts_with("/v1/cost")) {
                table.answers.get_mut(*list).expect("a list of the sample")["next"] =
                    serde_json::json!("p2");
            }
        });
        for (page, height) in [(&whole, 20u16), (&whole, 40), (&cut, 20), (&cut, 40)] {
            let screen = drawn(page, None, 80, height);
            let mut rows = panel(&screen, "+- RUNS");
            if page.more.ended {
                assert!(
                    rows.pop()
                        .is_some_and(|row| row.contains(words::MORE_ENDED)),
                    "80x{height}: the foot says that more runs ended today:\n{screen}"
                );
            }
            let drawn: Vec<&str> = rows
                .iter()
                .copied()
                .filter(|row| !row[1..row.len() - 1].trim().is_empty())
                .collect();
            if drawn.len() < rows.len() {
                // Room is left: every row stands and nothing is said.
                assert_eq!(drawn.len(), count, "80x{height}:\n{screen}");
                assert!(!screen.contains(" more\n"), "80x{height}:\n{screen}");
            } else {
                let last = rows.last().copied().unwrap_or_default();
                let shown = rows.len() - 1;
                assert_eq!(
                    last[1..last.len() - 1].trim(),
                    format!("+{} more", count - shown),
                    "80x{height}: the last row says how many rows are left out:\n{screen}"
                );
            }
        }
        assert!(
            !drawn(&whole, None, 80, 20).contains("nightly"),
            "at 80x20 the ended run is left out"
        );
    }

    #[test]
    fn the_details_say_that_an_agent_called_no_tool_only_where_that_is_known() {
        use crate::page::sample::id_of;
        use crate::page::zone::Zone;
        let loaded = crate::page::sample::loaded();
        let page = Page::of(&loaded, loaded.at, &Zone::utc());
        let mut card = page.runs[0].cards[0].clone();
        let none = (id_of(930), Vec::new());
        for (unknown, words) in [
            (false, "no tool called"),
            (true, "not known, the log holds no call"),
        ] {
            card.tools_unknown = unknown;
            let lines = details(&card, Some(&none), id_of(930));
            let last: String = (lines.last().expect("the uses").iter())
                .map(|(text, _)| text.as_str())
                .collect();
            assert_eq!(
                last,
                format!("uses      {words}"),
                "details in crates/hive-tui/src/draw/panels.rs"
            );
        }
    }

    #[test]
    fn the_details_of_a_card_say_on_their_last_row_how_many_rows_they_leave_out() {
        use crate::load::{Stale, load};
        use crate::page::sample::{Table, id, id_of};
        use crate::page::zone::Zone;
        use crate::view::Overlay;
        use hive_api::contract::query::ProjectSet;
        // The reviewer used ten tools, and the person opened its card.
        let mut table = Table::new();
        let tools: Vec<serde_json::Value> = (0..10)
            .map(|n| {
                serde_json::json!({"tool": format!("Tool{n}"), "class": "read", "calls": 3, "failures": 0, "time": 60_000})
            })
            .collect();
        table
            .answers
            .get_mut(&format!("/v1/agents/{}/uses", id(944)))
            .expect("the uses")["item"]["tools"] = serde_json::json!(tools);
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .unwrap_or_else(|why| panic!("the sample loads: {why:?}"));
        let used = Stale {
            uses: Some(id_of(944)),
            ..Stale::default()
        };
        let used = load(&mut table, &ProjectSet::default(), &used, Some(&first))
            .unwrap_or_else(|why| panic!("the uses load: {why:?}"));
        let page = Page::of(&used, used.at, &Zone::utc());
        let card = page.runs[0]
            .cards
            .iter()
            .find(|card| card.branch.agent == id_of(944))
            .expect("the card of the uses");
        let count = details(card, page.uses.as_ref(), id_of(944)).len();
        assert!(count > 10, "the details hold every tool: {count}");
        for height in [24u16, 40] {
            let screen = drawn(
                &page,
                Some(Overlay::Details(id_of(930), id_of(944))),
                80,
                height,
            );
            let rows: Vec<&str> = screen
                .lines()
                .skip_while(|line| !line.contains(&format!("+- #{}", card.branch.number)))
                .skip(1)
                .take_while(|line| !line.contains("+---"))
                .map(|line| line[3..line.len() - 3].trim())
                .collect();
            let filled = rows.iter().filter(|row| !row.is_empty()).count();
            if filled < rows.len() {
                assert_eq!(filled, count, "80x{height}: every row stands:\n{screen}");
                assert!(rows.iter().all(|row| !row.contains(" more")), "{screen}");
            } else {
                assert_eq!(
                    rows.last().copied(),
                    Some(format!("+{} more", count - (rows.len() - 1)).as_str()),
                    "80x{height}: the last row says how many rows are left out:\n{screen}"
                );
            }
        }
        assert!(
            !drawn(
                &page,
                Some(Overlay::Details(id_of(930), id_of(944))),
                80,
                24
            )
            .contains("Tool9"),
            "at 80x24 the last tool is left out"
        );
    }

    #[test]
    fn needs_you_cuts_a_path_and_an_agent_from_their_middle_at_80_columns() {
        let page = page_with(|table| {
            table
                .answers
                .get_mut("/v1/runs?ended=false")
                .expect("the live runs")["items"][0]["project_path"] =
                serde_json::json!("client-projects/storefront-platform/payments-service");
        });
        let screen = drawn(&page, None, 80, 40);
        let needs = panel(&screen, "+- NEEDS YOU");
        assert_eq!(needs.len(), 2, "{screen}");
        for (line, wait) in needs.iter().zip(["waiting 12m", "idle for you 2h00m"]) {
            assert!(
                line.contains("~/export") && line.contains(wait),
                "the path is cut from its middle, so that the name of its run stands, and the wait stands: {line:?}"
            );
        }
        let mut page = sample_page();
        page.needs_you[0].who =
            "reviewer-of-the-payments-and-the-refunds-of-the-shop-12".to_owned();
        let screen = drawn(&page, None, 80, 40);
        let first = panel(&screen, "+- NEEDS YOU")[0];
        assert!(
            first.contains("  reviewer-of-the-")
                && first.contains("~unds-of-the-shop-12  ")
                && first.contains("waiting 12m"),
            "the name of the agent keeps its start and its end around the mark: {first:?}"
        );
    }

    #[test]
    fn at_the_least_width_of_the_tree_a_card_keeps_its_indent_and_names_that_differ_at_their_end_read_apart()
     {
        // The sample at 80 columns: the item of unknown cost of ep-9 leaves the tree its least.
        let page = sample_page();
        let view = View::new();
        let screen = drawn(&page, None, 80, 40);
        let columns = run_columns(&lines(&page, &view), 74);
        assert_eq!(
            columns.first(),
            Some(&(Column::Tree, layout::TREE_LEAST)),
            "the tree stands at its least:\n{screen}"
        );
        let rows = panel(&screen, "+- RUNS");
        for ((_, line), row) in lines(&page, &view).iter().zip(&rows) {
            let cell = &row[4..4 + usize::from(layout::TREE_LEAST)];
            match line {
                Line::Run(_) => assert!(
                    !cell.starts_with(' '),
                    "a run stands at the left of the tree: {row:?}"
                ),
                Line::Card(_) => assert!(
                    cell.starts_with("  ") && !cell[2..].starts_with(' '),
                    "a card stands two columns in from its run: {row:?}"
                ),
            }
        }
        let tree_of = |name: &str| -> String {
            let card = page.runs[0]
                .cards
                .iter()
                .find(|card| card.name == name)
                .unwrap_or_else(|| panic!("{name} is a card of export"));
            card_tree(card, layout::TREE_LEAST, &layout::Cuts::default())
        };
        let (one, two) = (tree_of("developer-1"), tree_of("developer-2"));
        assert_ne!(one, two, "two cards that differ at their end read apart");
        assert_eq!(
            (one.as_str(), two.as_str()),
            ("  ~de~-1", "  ~de~-2"),
            "each branch keeps its mark, and each name its start and its end around its own"
        );
        for tree in [&one, &two] {
            assert!(
                rows.iter().any(|row| row.contains(tree.as_str())),
                "{tree:?} is drawn:\n{screen}"
            );
        }
        // The name of a run is cut from its middle too.
        let mut long = sample_page();
        long.runs[0].row.name = "export-214".to_owned();
        long.runs[1].row.name = "export-215".to_owned();
        let screen = drawn(&long, None, 80, 40);
        for end in ["~-214", "~-215"] {
            assert!(
                panel(&screen, "+- RUNS")
                    .iter()
                    .any(|row| row.contains(end)),
                "the end {end:?} of the name of a run stands:\n{screen}"
            );
        }
    }

    #[test]
    fn accounts_in_limits_and_models_in_the_column_of_tiers_that_differ_at_their_end_read_apart() {
        // The models of the column of tiers and the accounts of a card are cut by the rule of a
        // name.
        for column in [Column::Tier, Column::Account] {
            let cut = |text: &str| {
                table(vec![(text.to_owned(), Ink::Text, 13, column_fit(column))])[0]
                    .0
                    .clone()
            };
            assert_eq!(
                (cut("claude-sonnet-4-5"), cut("claude-sonnet-4-6")),
                ("claude~et-4-5".to_owned(), "claude~et-4-6".to_owned()),
                "{column:?}"
            );
        }
        // Three accounts of LIMITS that differ only at their end read apart at 80 columns.
        let mut page = sample_page();
        for (n, limit) in page.limits.iter_mut().enumerate() {
            limit.account = format!("studio-subscription-of-the-team-{n}");
        }
        assert_eq!(page.limits.len(), 3);
        let screen = drawn(&page, None, 80, 40);
        let names: Vec<&str> = panel(&screen, "+- LIMITS")
            .iter()
            .filter_map(|line| line[2..].split("  ").next())
            .filter(|name| !name.trim().is_empty())
            .collect();
        assert_eq!(
            names,
            ["studio-~-team-0", "studio-~-team-1", "studio-~-team-2"],
            "{screen}"
        );
    }

    #[test]
    fn the_names_of_each_column_are_cut_together_so_that_they_read_apart() {
        // The sample at 80 columns, the tree at its least: by the rule of a name alone, the three
        // workers of export would all read `~re~er`.
        let page = sample_page();
        let alone = layout::Cuts::default();
        let workers = ["reader", "researcher", "reviewer"];
        for name in workers {
            let card = page.runs[0]
                .cards
                .iter()
                .find(|card| card.name == name)
                .unwrap_or_else(|| panic!("{name} is a card of export"));
            assert_eq!(card_tree(card, layout::TREE_LEAST, &alone), "  ~re~er");
        }
        let screen = drawn(&page, None, 80, 40);
        let rows = panel(&screen, "+- RUNS");
        let view = View::new();
        let mut trees: BTreeMap<&str, &str> = BTreeMap::new();
        for ((_, line), row) in lines(&page, &view).iter().zip(&rows) {
            if let Line::Card(card) = line {
                let cell = &row[4..4 + usize::from(layout::TREE_LEAST)];
                if let Some(other) = trees.insert(card.name.as_str(), cell) {
                    assert_eq!(other, cell, "a name reads the same on every row");
                }
            }
        }
        for (name, want) in workers.iter().zip(["  ~rea~r", "  ~res~r", "  ~rev~r"]) {
            assert_eq!(trees.get(name), Some(&want), "{name}:\n{screen}");
        }
        let cells: BTreeSet<&str> = trees.values().copied().collect();
        assert_eq!(
            cells.len(),
            trees.len(),
            "every two cards of the tree read apart:\n{screen}"
        );
        // The details of a card name it whole.
        let reader = page.runs[0]
            .cards
            .iter()
            .find(|card| card.name == "reader")
            .expect("reader is a card of export");
        let details = crate::view::Overlay::Details(page.runs[0].run, reader.branch.agent);
        assert!(
            drawn(&page, Some(details), 80, 40)
                .contains(&format!("#{} reader", reader.branch.number)),
            "the details name the card whole"
        );
        // Each other column of names on a page where the rule of a name alone would cut two of its
        // names alike: the runs of RUNS, the agents of NEEDS YOU and the accounts of LIMITS at 80
        // columns, the tiers of the cards at 98 and their accounts at 120.
        let mut page = sample_page();
        page.runs[0].row.name = "shop-backend-api".to_owned();
        page.runs[1].row.name = "shop-frontend-api".to_owned();
        page.needs_you[0].who =
            "reviewer-of-the-payments-and-the-refunds-of-the-shop-12".to_owned();
        page.needs_you[1].who =
            "reviewer-of-the-payments-but-not-the-refunds-of-the-shop-12".to_owned();
        let accounts = [
            "studio-payments-subscription-of-the-team",
            "studio-refunds-subscription-of-the-team",
            "studio-subscription-of-the-team",
        ];
        for (limit, account) in page.limits.iter_mut().zip(accounts) {
            limit.account = account.to_owned();
        }
        let models = ["claude-opus-4-5", "claude-sonnet-4-5"];
        let card_accounts = ["studio-payments-of-the-team", "studio-refunds-of-the-team"];
        for (n, card) in page
            .runs
            .iter_mut()
            .flat_map(|block| &mut block.cards)
            .enumerate()
        {
            card.tier = models[n % 2].to_owned();
            card.account = card_accounts[n % 2].to_owned();
        }
        // The width of the screen, the panel, the names of the column, the columns of their cells
        // and the cells that stand.
        type Case<'a> = (u16, &'a str, &'a [&'a str], u16, &'a [&'a str]);
        let cases: [Case<'_>; 5] = [
            (
                80,
                "+- RUNS",
                &["shop-backend-api", "shop-frontend-api"],
                layout::TREE_LEAST,
                &["shop-b~i", "shop-f~i"],
            ),
            (
                80,
                "+- NEEDS YOU",
                &[
                    page.needs_you[0].who.as_str(),
                    page.needs_you[1].who.as_str(),
                ],
                38,
                &[
                    "reviewer-of-the-payments-a~the-shop-12",
                    "reviewer-of-the-payments-b~the-shop-12",
                ],
            ),
            (
                80,
                "+- LIMITS",
                &accounts,
                15,
                &["studio-p~e-team", "studio-r~e-team", "studio-s~e-team"],
            ),
            (98, "+- RUNS", &models, 9, &["cla~s-4-5", "cla~t-4-5"]),
            (
                120,
                "+- RUNS",
                &card_accounts,
                12,
                &["studio-p~eam", "studio-r~eam"],
            ),
        ];
        for (width, from, names, room, want) in cases {
            assert_eq!(
                names
                    .iter()
                    .map(|name| layout::cut_name(name, room))
                    .collect::<BTreeSet<_>>()
                    .len(),
                1,
                "{width} columns: the {} names of the case read alike by the rule of a name alone in {room} columns",
                names.len()
            );
            let screen = drawn(&page, None, width, 40);
            let shown = panel(&screen, from);
            for cell in want {
                assert!(
                    shown.iter().any(|row| row.contains(cell)),
                    "{width} columns: {cell:?} stands:\n{screen}"
                );
            }
        }
    }

    #[test]
    fn a_name_is_cut_with_every_name_of_its_column_on_the_page_shown_or_not() {
        // A card that a fold hides still counts among the cards of the tree, so that a name reads
        // the same as the folds open and close. Beside `resonator`, `res~r` could stand for both
        // workers: `researcher` reads `r~her`, folded or not.
        let mut page = sample_page();
        let export = page.runs[0].run;
        let mut developer = None;
        for card in &mut page.runs[0].cards {
            if card.name == "reader" {
                card.name = "resonator".to_owned();
            }
            if card.name == "developer-2" {
                developer = Some(card.branch.agent);
            }
        }
        let developer = developer.expect("developer-2 is a card of export");
        let mut folded = View::new();
        folded
            .folds
            .insert(Selected::Card(export, developer), false);
        for view in [View::new(), folded] {
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            let screen = text(&shown, 80, 40);
            let rows = panel(&screen, "+- RUNS");
            assert_eq!(
                rows.iter().any(|row| row.contains("~re~or")),
                view.folds.is_empty(),
                "resonator stands where its branch is open:\n{screen}"
            );
            assert!(
                rows.iter().any(|row| row.contains("  ~r~her  done")),
                "researcher reads apart from resonator, shown or not:\n{screen}"
            );
        }
        // An item that the panel of NEEDS YOU leaves out still counts among its agents: the first
        // agent reads apart from the seventh, which only the inbox shows.
        let mut page = sample_page();
        let first = page.needs_you[0].clone();
        page.needs_you.truncate(1);
        page.needs_you[0].who =
            "reviewer-of-the-payments-and-the-refunds-of-the-shop-12".to_owned();
        for number in 2..=7 {
            let mut more = first.clone();
            more.number = Number(Some(number));
            more.who = format!("agent-{number}");
            page.needs_you.push(more);
        }
        page.needs_you[6].who =
            "reviewer-of-the-payments-but-not-the-refunds-of-the-shop-12".to_owned();
        let screen = drawn(&page, None, 80, 40);
        let needs = panel(&screen, "+- NEEDS YOU");
        assert!(
            needs.last().is_some_and(|row| row.contains("+3 more")),
            "the seventh item is left out:\n{screen}"
        );
        assert!(
            needs[0].contains("  reviewer-of-the-payments-a~unds-of-the-shop-12  "),
            "the first agent reads apart from the seventh: {:?}",
            needs[0]
        );
    }

    #[test]
    fn needs_you_gives_its_columns_the_room_of_every_item_so_that_a_cut_stays_as_the_panel_scrolls()
    {
        // Eight agents with long names, and one item that waits longer than the others, whose
        // figure is the widest: wherever the panel stands, an item reads the same.
        let sample = sample_page();
        let (item, idle) = (sample.needs_you[0].clone(), sample.needs_you[1].clone());
        assert_eq!(
            idle.what, "idle for you",
            "the second item of the sample is idle"
        );
        let mut page = sample;
        page.needs_you.clear();
        for n in 0..8u32 {
            let mut more = if n == 5 { idle.clone() } else { item.clone() };
            more.number = Number(Some(10 + n));
            more.who = format!("reviewer-of-the-payments-and-the-refunds-of-the-shop-{n}");
            if n == 5 {
                more.since = "2h00m".to_owned();
            }
            page.needs_you.push(more);
        }
        let text = |pieces: &[Piece]| {
            pieces
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<String>()
        };
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for start in 0..=4 {
            let window = &page.needs_you[start..start + 4];
            for (row, pieces) in needs_lines(window.iter(), &page.needs_you, 74, &page.cuts) {
                let line = text(&pieces);
                let first = seen
                    .entry(row.number.to_string())
                    .or_insert_with(|| line.clone());
                assert_eq!(
                    *first, line,
                    "item {} reads the same in the window from {start}",
                    row.number
                );
            }
        }
        assert_eq!(seen.len(), 8, "every item was shown");
        assert!(
            seen["12"].contains("reviewer-of-the-pa~unds-of-the-shop-2"),
            "the agent has the room that the widest figure of every item leaves: {:?}",
            seen["12"]
        );
    }

    #[test]
    fn a_worker_that_fills_the_room_of_its_name_keeps_the_mark_of_its_branch() {
        let page = sample_page();
        let reader = page.runs[0]
            .cards
            .iter()
            .find(|card| card.name == "reader")
            .expect("reader is a card of export");
        assert!(!reader.branch.prefix.is_empty(), "reader is a worker");
        // At the least tree its name fills the six columns after the indent: the branch is cut
        // whole and its mark stands. A column more, and the name stands beside the mark. The card
        // stands here alone in its column, so its name is cut by the rule of a name.
        let alone = layout::Cuts::default();
        assert_eq!(card_tree(reader, layout::TREE_LEAST, &alone), "  ~re~er");
        assert_eq!(
            card_tree(reader, layout::TREE_LEAST + 1, &alone),
            "  ~reader"
        );
        let root = &page.runs[0].cards[0];
        assert!(
            root.branch.prefix.is_empty(),
            "the first card is at the root"
        );
        assert_eq!(
            card_tree(root, layout::TREE_LEAST, &alone),
            "  co~tor",
            "no branch, no mark of one"
        );
    }

    #[test]
    fn in_a_deep_tree_the_branches_are_cut_from_their_left_so_that_the_name_stands() {
        use crate::load::{Stale, load};
        use crate::page::Page;
        use crate::page::sample::{Table, agent_view, id, id_of};
        use crate::page::zone::Zone;
        use crate::view::Selected;
        use hive_api::contract::query::ProjectSet;
        let mut agents = vec![agent_view(1000, None)];
        for number in 1001..2000u16 {
            agents.push(agent_view(number, Some(number - 1)));
        }
        let mut table = Table::new();
        let tree = format!("/v1/runs/{}/tree", id(930));
        table.answers.get_mut(&tree).expect("the tree of export")["item"]["agents"] =
            serde_json::to_value(&agents).expect("the agents write");
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .unwrap_or_else(|why| panic!("the sample loads: {why:?}"));
        let page = Page::of(&loaded, loaded.at, &Zone::utc());
        let mut view = View::new();
        view.selected = Some(Selected::Card(id_of(930), id_of(1999)));
        for width in [80u16, 120, 200] {
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            let screen = text(&shown, width, 40);
            let line = screen
                .lines()
                .find(|line| line.starts_with("| >"))
                .unwrap_or_else(|| panic!("{width} columns: the deepest card is drawn:\n{screen}"));
            let cell = &line[4..];
            if width == 80 {
                // By the rule of a name alone, `ag~99` would read as nine other agents of the
                // tree, from agent-1099 to agent-1899: cut with the cards of the page, the name
                // reads apart from every other.
                assert!(
                    cell.starts_with("  ~a~999  running"),
                    "{width} columns: the card keeps its indent and the mark of its branch, and its name keeps its start and its end where they read apart: {line:?}"
                );
            } else {
                assert!(
                    cell.starts_with("  ~") && cell.contains("`- agent-1999  running"),
                    "{width} columns: the card keeps its indent, the branches are cut from their left and the name stands: {line:?}"
                );
            }
        }
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_worker_whose_branch_is_cut_keeps_its_mark_whatever_the_room(name in name()) {
            let page = sample_page();
            for card in page.runs.iter().flat_map(|block| &block.cards) {
                let mut card = card.clone();
                card.name = name.clone();
                let whole = layout::width_of(&format!("  {}{}", card.branch.prefix, card.name));
                for width in layout::TREE_LEAST..whole {
                    let tree = card_tree(&card, width, &layout::Cuts::default());
                    prop_assert!(layout::width_of(&tree) <= width, "{tree:?} in {width}");
                    prop_assert!(tree.starts_with("  "), "{tree:?} keeps its indent");
                    if card.branch.prefix.is_empty() {
                        prop_assert_eq!(&tree[2..], layout::cut_name(&name, width - 2), "a card at the root");
                    } else {
                        prop_assert!(tree.starts_with("  ~"), "{:?} in {} keeps the mark of its branch", tree, width);
                        if layout::width_of(&name) < width - 2 {
                            prop_assert!(tree.ends_with(&name), "{:?}: the name stands beside the mark", tree);
                        } else {
                            prop_assert_eq!(&tree[3..], layout::cut_name(&name, width - 3), "the name is cut beside the mark");
                        }
                    }
                }
            }
        }

        #[test]
        fn the_shares_of_today_on_the_screen_add_up_to_the_whole(
            parts in proptest::collection::vec(1u64..1_000, 1..9),
            width in 36u16..100,
            count in 3u16..7,
        ) {
            let names = ["deep", "standard", "fast", "bulk", "max", "no tier", "other", "mini", "nano"];
            let shares = crate::page::shares(&parts);
            let mut tiers: Vec<(String, u32)> = names.iter().map(|name| (*name).to_owned()).zip(shares).collect();
            tiers.sort_by_key(|(_, share)| core::cmp::Reverse(*share));
            let today = TodayRow {
                money: "$18.92 +1 unpriced".to_owned(),
                tiers,
                cache_hit: Some("97%".to_owned()),
                cold_starts: 4,
                cold_start_cost: "$11.00".to_owned(),
            };
            let lines = today_lines(&today, width, count);
            let mut sum = 0;
            let mut named = 0;
            for line in &lines {
                prop_assert!(pieces_width(line) <= width, "a line of TODAY is wider than {width}: {line:?}");
                for (text, _) in line {
                    if let Some(folded) = text.strip_prefix('+').filter(|text| text.contains(" tier")) {
                        let (n, rest) = folded.split_once(' ').expect("+n tiers");
                        named += n.parse::<usize>().expect("a count");
                        sum += rest.rsplit_once(' ').and_then(|(_, share)| share.trim_end_matches('%').parse::<u32>().ok()).expect("a share");
                    } else if let Some((tier, share)) = text.rsplit_once(' ').filter(|(tier, _)| names.contains(tier)) {
                        prop_assert!(today.tiers.iter().any(|(name, _)| name == tier));
                        named += 1;
                        sum += share.trim_end_matches('%').parse::<u32>().expect("a share");
                    }
                }
            }
            prop_assert_eq!(named, today.tiers.len(), "every tier is named or counted: {:?}", lines);
            prop_assert_eq!(sum, 100, "the shares on the screen add up to the whole: {:?}", lines);
            prop_assert!(lines.len() <= usize::from(count), "TODAY keeps to its rows: {:?}", lines);
        }

        #[test]
        fn a_figure_is_never_cut_for_a_name_at_80_columns_or_more(
            screen in 80u16..=200,
            node in name(),
            agents in proptest::collection::vec(name(), 2),
            paths in proptest::collection::vec(path(), 2),
            accounts in proptest::collection::vec(name(), 3),
            runs in proptest::collection::vec((name(), path(), 0u64..100_000_000, 0u64..100, proptest::option::of((0u32..200, 1u32..200))), 3),
            cards in proptest::collection::vec((name(), name(), name(), name()), 16),
        ) {
            use hive_core::cost::{Count, Money};
            let mut page = sample_page();
            page.head.node = node;
            for (row, (who, path)) in page.needs_you.iter_mut().zip(agents.into_iter().zip(paths)) {
                row.who = who;
                row.run_path = path;
            }
            for (row, account) in page.limits.iter_mut().zip(accounts) {
                row.account = account;
            }
            let mut names = cards.into_iter();
            for (block, (name, project, micros, unpriced, tasks)) in page.runs.iter_mut().zip(runs) {
                block.row.name = name;
                block.row.project = project;
                // A cost of up to $99.99 with up to 99 items of unknown cost, and tasks or none.
                block.row.cost = words::money(&hive_api::contract::views::CostSum {
                    money: Money::from_micros(micros).expect("an amount of money"),
                    unpriced: Count::new(unpriced).expect("a count"),
                });
                block.row.tasks = tasks.map(|(done, of)| format!("{done}/{of}"));
                for card in &mut block.cards {
                    if let Some((name, tier, account, node)) = names.next() {
                        card.name = name;
                        card.tier = tier;
                        card.account = account;
                        card.node = node;
                    }
                }
            }
            let view = View::new();
            let shown = Shown { page: Some(&page), view: &view, trouble: None, outcome: None, extensions: &[] };
            let drawn = text(&shown, screen, 40);
            for line in drawn.lines() {
                prop_assert!(layout::width_of(line) <= screen, "a row of {} columns on {screen}: {line:?}", layout::width_of(line));
            }
            let head = drawn.lines().next().unwrap_or_default();
            prop_assert!(head.contains(&format!("{} nodes online", page.head.online)), "the nodes online stand: {head:?}");
            // The projects keep their least columns, whatever the node.
            let projects = head.find(", projects: ").map(|at| &head[at + ", projects: ".len()..]);
            prop_assert!(projects.is_some_and(|projects| projects.starts_with(&page.head.projects)), "the projects stand: {head:?}");
            prop_assert!(head.contains(&page.head.time), "the time stands: {head:?}");
            for (row, line) in page.needs_you.iter().zip(panel(&drawn, "+- NEEDS YOU")) {
                let (wait, _, _) = needs_cells(row).swap_remove(3);
                prop_assert!(line.contains(&wait), "{screen} columns: the wait {wait:?} stands: {line:?}");
                if let Some(cold) = &row.cold_in {
                    prop_assert!(line.contains(&format!("cold in {cold}")), "{screen} columns: the countdown stands: {line:?}");
                }
            }
            let runs = panel(&drawn, "+- RUNS");
            let shown_lines = lines(&page, &view);
            prop_assert!(runs.len() >= shown_lines.len(), "every row of RUNS is drawn");
            for ((_, row), line) in shown_lines.iter().zip(&runs) {
                let figures: Vec<String> = match row {
                    Line::Run(block) => {
                        // The tail stands whole at 120 columns, and gives way on its own row in
                        // its order: the tasks first, then the agents' time.
                        let agents = format!("agents {}", block.row.agent_time);
                        let tasks = block.row.tasks.as_ref().map(|tasks| format!("tasks {tasks}"));
                        if screen >= 120 {
                            prop_assert!(line.contains(&run_tail(block, &[])), "{screen} columns: the tail stands whole: {line:?}");
                        }
                        for (word, whole) in [("agents ", Some(&agents)), ("tasks ", tasks.as_ref())] {
                            if line.contains(word) {
                                prop_assert!(whole.is_some_and(|whole| line.contains(whole.as_str())), "{screen} columns: a figure of the tail is never cut: {line:?}");
                            }
                        }
                        if !line.contains(&agents) {
                            prop_assert!(tasks.as_ref().is_none_or(|tasks| !line.contains(tasks)), "{screen} columns: the tasks give way before the agents' time: {line:?}");
                        }
                        vec![
                            run_state(&block.row).0,
                            block.row.duration.clone(),
                            block.row.cost.clone(),
                        ]
                    }
                    Line::Card(card) => vec![
                        card_state(&card.state).0,
                        card.duration.clone(),
                        card.cost.clone(),
                        card.generation.clone(),
                        card.cache.clone(),
                        card.context.clone(),
                    ],
                };
                for figure in figures {
                    prop_assert!(line.contains(&figure), "{screen} columns: {figure:?} stands: {line:?}");
                }
            }
            let limits: String = panel(&drawn, "+- LIMITS")
                .iter()
                .map(|line| line.split('|').nth(1).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n");
            let mut figures: Vec<String> = Vec::new();
            for row in &page.limits {
                for window in &row.windows {
                    figures.push(words::percent(window.used));
                    figures.extend(window.runs_out.iter().chain(&window.reset).cloned());
                }
            }
            for figure in &figures {
                let wanted = figures.iter().filter(|other| *other == figure).count();
                prop_assert!(limits.matches(figure.as_str()).count() >= wanted, "{screen} columns: {figure:?} stands {wanted} times in LIMITS:\n{limits}");
            }
        }
    }
}
