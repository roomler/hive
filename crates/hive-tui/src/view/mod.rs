//! What the person looks at on the page: the selected row, which subtrees are open, and what is
//! open over the page.
//!
//! The view holds no figures: it names rows by their ids, so a new page keeps the mark on the same
//! item, on the page and in the inbox. Where the item left, nothing is marked until the person moves
//! the mark, which goes on from the place where the item stood ([`View::keep`]): a mark that moved
//! to another item by itself would have a key act on what the person did not look at. The view
//! keeps where each scrolled list starts on the screen ([`Scroll`]), so that moving the mark inside
//! a list moves the mark, and the list scrolls only where the mark would leave it. A live
//! run's subtree is open and an ended run's is closed until the person opens it. The inbox is a
//! list in phase 1: it shows every item that needs the person, and Enter goes to the item's card.
//! Answering is B38's.
//!
//! The keys ([`keys`]) act on what is open over the page first: a panel of an extension takes every
//! key but Esc and Ctrl+C, the picker of projects takes the keys that move and choose, and the
//! inbox the keys that move and Enter. A key that neither the view nor what is open over the page
//! binds goes to the extensions ([`crate::extend`]), with the selected row, or with the item of
//! the inbox where the inbox is open.

pub mod keys;

use core::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::command::Accepted;
use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::ProjectView;
use hive_core::id::{AgentId, ProjectId, RunId};
use hive_core::time::Timestamp;

use crate::cockpit::Undone;
use crate::draw::layout::NEEDS_MOST;
use crate::extend::{Ask, Extension, Panel, PanelStep, Reply};
use crate::load::{Asked, Stale};
use crate::page::zone::Zone;
use crate::page::{Need, NeedsRow, Page, RunBlock};
use crate::transcript::field::Field;
use crate::transcript::pages::Whose;
use crate::transcript::view::{Conversation, Pressed, Turn};
use keys::{Command, Key};

/// How many rows a key of a page moves the selection.
pub const PAGE_ROWS: usize = 10;

/// A row that the person can select.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Selected {
    /// A row of the needs-you panel.
    NeedsYou(Need),
    /// The row of a run.
    Run(RunId),
    /// A card of a run's tree.
    Card(RunId, AgentId),
}

impl Selected {
    /// The run of the row, where it is a run or a card.
    pub fn run(&self) -> Option<RunId> {
        match self {
            Self::NeedsYou(_) => None,
            Self::Run(run) | Self::Card(run, _) => Some(*run),
        }
    }

    /// Whether it is a run of which the page holds no agent, as one that ended and is closed.
    fn is_an_unread_run(self, page: &Page) -> bool {
        matches!(self, Self::Run(run) if block(page, run).is_some_and(|block| block.cards.is_empty()))
    }
}

/// The mark of the inbox.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Marked {
    /// The item under it, or `None` where the item left, or where the inbox was empty.
    pub item: Option<Selected>,
    /// The place of the item in the list, or the place where it stood when it left.
    pub at: usize,
}

/// What is open over the page.
pub enum Overlay {
    /// The details of a card: its time split into model, tools and waiting, its requests, its
    /// tokens by class, and what it used (`agents.uses`).
    Details(RunId, AgentId),
    /// The inbox, with its mark.
    Inbox(Marked),
    /// The picker of projects.
    Projects(Picker),
    /// The conversation of a session ([`crate::transcript::view`]), and the mark of the inbox where
    /// it was opened from an item, to which it closes.
    Conversation(Box<Conversation>, Option<Marked>),
    /// Every key and what it does.
    Keys,
    /// A panel of another block ([`crate::extend`]).
    Panel(Box<dyn Panel>),
}

/// The picker of projects: the project tree, each with whether it is chosen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picker {
    /// The projects in the order of their paths, each with its path.
    pub rows: Vec<(ProjectId, String)>,
    /// The chosen ones. None chosen stands for all.
    pub chosen: BTreeSet<ProjectId>,
    /// The selected row.
    pub at: usize,
}

impl Picker {
    /// The picker of these projects, with these chosen, on its first row.
    pub fn of(projects: &[ProjectView], chosen: &ProjectSet) -> Self {
        let mut rows: Vec<(ProjectId, String)> = projects
            .iter()
            .map(|view| (view.project.id, view.path.clone()))
            .collect();
        rows.sort_by(|one, other| one.1.cmp(&other.1).then(one.0.cmp(&other.0)));
        Self {
            rows,
            chosen: chosen.0.clone(),
            at: 0,
        }
    }
}

/// What a key did, for the cockpit to act on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// Nothing changed.
    Nothing,
    /// The view changed: draw again.
    Redraw,
    /// The view changed and needs answers that are not loaded: an ended run's tree, or a card's
    /// uses. Draw again, and load.
    Load(Stale),
    /// The person chose these projects, all where the set is empty: load everything again,
    /// connect the stream again, and remember the choice.
    Narrow(ProjectSet),
    /// Open this conversation, with this name, over the page or over the inbox with this mark.
    Converse(Whose, String, Option<Marked>),
    /// The open conversation asks for lines that it does not hold. Draw again.
    Older(TranscriptCursor),
    /// An extension asks the API ([`crate::extend::Ask`]).
    Ask(Ask),
    /// The open panel asks the API and stays until the call ends.
    Send(Ask),
    /// The field of this conversation asks the API, and says itself what becomes of the call.
    Tell(Whose, Ask),
    /// Draw the screen again, and pass the keys over until they rest: the open panel asks another
    /// question.
    Settle,
    /// A key does nothing, and says why.
    Say(String),
    /// Leave.
    Quit,
}

/// Where each scrolled list starts on the screen: the first of its rows that the drawing showed
/// last. The drawing keeps it, as the size of the screen decides how many rows a list shows.
#[derive(Default, Debug)]
pub struct Scroll {
    /// NEEDS YOU.
    pub needs: Cell<usize>,
    /// RUNS.
    pub runs: Cell<usize>,
    /// The list that is open over the page, from its first row where it opens.
    pub overlay: Cell<usize>,
}

impl Scroll {
    /// The first row on the screen of a list of `count` rows in `room` rows, with the mark on the
    /// row `selected`, from `kept`, where it started before: there where the mark stands inside
    /// it, else just so far up or down that the mark stands at its edge, and never so far that rows
    /// are left empty under the end of the list. It is kept in `kept` for the next frame.
    pub fn start(kept: &Cell<usize>, selected: Option<usize>, count: usize, room: usize) -> usize {
        let mut start = kept.get();
        if let Some(at) = selected {
            if at < start {
                start = at;
            } else if at >= start + room {
                start = at + 1 - room;
            }
        }
        let start = start.min(count.saturating_sub(room));
        kept.set(start);
        start
    }
}

/// The view of the page.
#[derive(Default)]
pub struct View {
    /// The selected row.
    pub selected: Option<Selected>,
    /// Where the selected row stood among the rows when its item left the page, from which the mark
    /// goes on.
    place: usize,
    /// The subtrees that the person opened or closed, where that differs from the rule: live runs
    /// open, ended runs closed, cards open.
    pub folds: BTreeMap<Selected, bool>,
    /// What is open over the page.
    pub overlay: Option<Overlay>,
    /// The mark of the inbox from which the open panel of an extension was opened, to which it closes.
    from: Option<Marked>,
    /// The conversation from whose field the open panel was opened, to which it closes, and the mark of the
    /// inbox under it.
    beneath: Option<(Box<Conversation>, Option<Marked>)>,
    /// The fields of the conversations that were closed while the person had written something there, or
    /// while a call of theirs had no end.
    fields: Vec<(Whose, Box<dyn Field>)>,
    /// Where each scrolled list starts on the screen.
    pub scroll: Scroll,
    /// The projects that the person chose, none for all, from which the picker opens. The cockpit
    /// sets them at its start ([`View::narrowed`]), and the picker changes them.
    pub chosen: ProjectSet,
}

impl View {
    /// The view of a new cockpit: nothing selected, every subtree as the rule says.
    pub fn new() -> Self {
        Self::default()
    }

    /// The view of a new cockpit narrowed to these projects.
    pub fn narrowed(chosen: ProjectSet) -> Self {
        Self {
            chosen,
            ..Self::default()
        }
    }

    /// Whether the picker of projects is open.
    pub fn picking(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Projects(_)))
    }

    /// Whether the subtree of a run or a card is open: as the person left it, else open for a
    /// live run and a card, and closed for an ended run.
    pub fn is_open(&self, row: &Selected, page: &Page) -> bool {
        if let Some(open) = self.folds.get(row) {
            return *open;
        }
        match row {
            Selected::Run(run) => block(page, *run).is_some_and(|block| !block.row.state.ended()),
            Selected::Card(..) => true,
            Selected::NeedsYou(_) => false,
        }
    }

    /// The rows that can be selected, from the top, after the folds: the items of the needs-you
    /// panel that it shows, then each run with the cards of its open subtrees.
    pub fn rows(&self, page: &Page) -> Vec<Selected> {
        let mut rows: Vec<Selected> = page
            .needs_you
            .iter()
            .take(usize::from(NEEDS_MOST))
            .map(|item| Selected::NeedsYou(item.need))
            .collect();
        // The rows of the runs panel, in the order that the drawing draws them, by the same rule.
        rows.extend(crate::draw::run_rows(page, self));
        rows
    }

    /// Keeps the mark on the same item after a new page, on the page and in the inbox, also in the one
    /// that stands behind a panel. Where the
    /// item left, nothing is marked, and the place where it stood is kept for the next move.
    pub fn keep(&mut self, before: &Page, page: &Page) {
        if let Some(selected) = self.selected
            && !self.rows(page).contains(&selected)
        {
            let then = self.rows(before);
            self.place = then.iter().position(|row| *row == selected).unwrap_or(0);
            self.selected = None;
        }
        // A fold of a run that left the page is of no more use.
        let runs: BTreeSet<RunId> = page.runs.iter().map(|block| block.run).collect();
        self.folds
            .retain(|row, _| row.run().is_none_or(|run| runs.contains(&run)));
        let shown = match &mut self.overlay {
            Some(Overlay::Inbox(mark) | Overlay::Conversation(_, Some(mark))) => Some(mark),
            _ => match &mut self.beneath {
                Some((_, mark)) => mark.as_mut(),
                None => self.from.as_mut(),
            },
        };
        if let Some(mark) = shown {
            let at = inbox(page).position(|item| Some(item) == mark.item);
            if at.is_none() {
                mark.item = None;
            }
            mark.at = at.unwrap_or(mark.at.min(page.needs_you.len()));
        }
    }

    /// A pasted text. It is no key: a panel of an extension takes it as text where it has a field
    /// for it. Where it has none, the panel hears of it as of another key that came too soon, so that no
    /// choice outlives it, and the keys rest anew. The field of a conversation takes it as text too. Nothing
    /// else does anything with it.
    pub fn on_paste(&mut self, text: &str) -> Step {
        match &mut self.overlay {
            Some(Overlay::Panel(panel)) => {
                if panel.on_paste(text) {
                    return Step::Redraw;
                }
                panel.passed(Key::Other);
                Step::Settle
            }
            Some(Overlay::Conversation(view, _)) => match view.paste(text) {
                Pressed::Turn(Turn::Redraw) => Step::Redraw,
                Pressed::Say(why) => Step::Say(why),
                // A paste is no key, so it neither sends nor leaves anything.
                _ => Step::Nothing,
            },
            _ => Step::Nothing,
        }
    }

    /// The open conversation, also where a panel stands over it.
    pub fn conversation(&mut self) -> Option<&mut Conversation> {
        match &mut self.overlay {
            Some(Overlay::Conversation(view, _)) => Some(view),
            _ => self.beneath.as_mut().map(|(view, _)| &mut **view),
        }
    }

    /// Whether a conversation is open, also where a panel stands over it.
    pub fn converses(&self) -> bool {
        self.beneath.is_some() || matches!(self.overlay, Some(Overlay::Conversation(..)))
    }

    /// Whether the person types into the field of the conversation.
    pub fn is_typing(&self) -> bool {
        matches!(&self.overlay, Some(Overlay::Conversation(view, _)) if view.is_typing())
    }

    /// Opens the conversation of `whose` under this name, over the inbox with the mark `under`, with the
    /// field that it had when it was closed, else the one that an extension gives it. Gives whether it has a new one.
    pub fn converse(
        &mut self,
        (whose, name, under): (Whose, &str, Option<Marked>),
        zone: Zone,
        page: &Page,
        extensions: &[&dyn Extension],
    ) -> bool {
        let kept = self.fields.iter().position(|(of, _)| *of == whose);
        let field = match kept {
            Some(at) => Some(self.fields.remove(at).1),
            None => extensions.iter().find_map(|one| one.field(whose)),
        };
        let mut view = Conversation::new(whose, name, zone).with_field(field);
        view.hears(page);
        self.overlay = Some(Overlay::Conversation(Box::new(view), under));
        kept.is_none()
    }

    /// The field of the conversation of `whose`, open or kept.
    fn field_of(&mut self, whose: Whose) -> Option<&mut Box<dyn Field>> {
        let is_open = (self.conversation()).is_some_and(|view| view.whose() == whose);
        if is_open {
            return self.conversation().and_then(Conversation::field);
        }
        let kept = self.fields.iter_mut().find(|(of, _)| *of == whose);
        kept.map(|(_, field)| field)
    }

    /// Tells the field of the conversation of `whose` what the daemon recorded of its call.
    pub fn recorded(&mut self, whose: Whose, what: &str, accepted: &Accepted) {
        if let Some(field) = self.field_of(whose) {
            field.recorded(what, accepted);
        }
    }

    /// The route that the field of the open conversation wants to read.
    pub fn field_reads(&mut self) -> Option<String> {
        self.conversation()?.field()?.reads()
    }

    /// Hands the field of the conversation of `whose` the answer to its read. Gives whether what is in sight
    /// changed.
    pub fn field_read(&mut self, whose: Whose, answer: Result<Vec<u8>, Asked>) -> bool {
        let changed = self.field_of(whose).is_some_and(|field| field.read(answer));
        changed && (self.conversation()).is_some_and(|view| view.whose() == whose)
    }

    /// Tells the field of the conversation of `whose` how its call ended. Whether it is in sight, so that it
    /// says so itself.
    pub fn answered(&mut self, whose: Whose, what: &str, answer: &Result<(), Undone>) -> bool {
        if let Some(view) = self.conversation()
            && view.whose() == whose
        {
            if let Some(field) = view.field() {
                field.answered(what, answer);
            }
            return true;
        }
        if let Some(at) = self.fields.iter().position(|(of, _)| *of == whose) {
            self.fields[at].1.answered(what, answer);
            if self.fields[at].1.is_idle() {
                self.fields.remove(at);
            }
        }
        false
    }

    /// Whether a field holds words that the person wrote and that were not sent.
    pub fn holds_words(&mut self) -> bool {
        let open = self.conversation().and_then(Conversation::field);
        open.is_some_and(|field| field.holds_words())
            || self.fields.iter().any(|(_, field)| field.holds_words())
    }

    /// Closes the open panel, whose call ended: to the conversation from whose field it was opened, else to
    /// the page.
    pub fn close_panel(&mut self) {
        self.overlay = self.uncovers();
    }

    /// What stands under a panel that was opened from the field of a conversation.
    fn uncovers(&mut self) -> Option<Overlay> {
        let (view, under) = self.beneath.take()?;
        Some(Overlay::Conversation(view, under))
    }

    /// What a key does that was read at the time of the page.
    pub fn on_key(
        &mut self,
        key: Key,
        page: &Page,
        projects: &[ProjectView],
        extensions: &[&dyn Extension],
    ) -> Step {
        self.on_key_read((key, page.now), page, projects, extensions)
    }

    /// What a key does, with the time at which it was read from the terminal. A key that the view does not
    /// bind goes to each extension in turn, and the first that takes it decides.
    pub fn on_key_read(
        &mut self,
        key: (Key, Timestamp),
        page: &Page,
        projects: &[ProjectView],
        extensions: &[&dyn Extension],
    ) -> Step {
        let before = self.overlay.as_ref().map(core::mem::discriminant);
        let step = self.on_key_now(key, page, projects, extensions);
        // A list that opens over the page starts at its first row.
        if self.overlay.as_ref().map(core::mem::discriminant) != before {
            self.scroll.overlay.set(0);
        }
        step
    }

    /// What a key does, with what is open over the page.
    fn on_key_now(
        &mut self,
        (key, read): (Key, Timestamp),
        page: &Page,
        projects: &[ProjectView],
        extensions: &[&dyn Extension],
    ) -> Step {
        match self.overlay.take() {
            Some(Overlay::Panel(panel)) => self.on_panel(panel, key),
            Some(Overlay::Projects(picker)) => self.on_picker(picker, key),
            Some(Overlay::Inbox(mark)) => self.on_inbox(mark, key, page, extensions),
            Some(Overlay::Conversation(view, under)) => {
                self.on_conversation(view, under, key, read)
            }
            Some(Overlay::Keys) => match keys::command(key, false) {
                Some(Command::Quit) => Step::Quit,
                Some(Command::Back | Command::Keys) => Step::Redraw,
                _ => {
                    self.overlay = Some(Overlay::Keys);
                    Step::Nothing
                }
            },
            Some(Overlay::Details(run, agent)) => match keys::command(key, false) {
                Some(Command::Quit) => Step::Quit,
                Some(Command::Back | Command::Details) => Step::Redraw,
                Some(Command::Conversation) => {
                    self.overlay = Some(Overlay::Details(run, agent));
                    converse(page, Some(Selected::Card(run, agent)), None)
                }
                Some(_) => {
                    self.overlay = Some(Overlay::Details(run, agent));
                    Step::Nothing
                }
                None => {
                    self.overlay = Some(Overlay::Details(run, agent));
                    self.extend(key, Some(Selected::Card(run, agent)), page, extensions)
                }
            },
            None => match keys::command(key, false) {
                Some(command) => self.on_page(command, page, projects),
                None => self.extend(key, self.selected, page, extensions),
            },
        }
    }

    /// A key on the page, with nothing open over it.
    fn on_page(&mut self, command: Command, page: &Page, projects: &[ProjectView]) -> Step {
        let rows = self.rows(page);
        let at = self
            .selected
            .and_then(|selected| rows.iter().position(|row| *row == selected));
        // Where no row is marked, the mark goes on from the place where its item stood, the first
        // at the start: down to the row that stands there now, and up to the one before it.
        let (up, down) = (at.unwrap_or(self.place), at.map_or(self.place, |at| at + 1));
        match command {
            Command::Quit => Step::Quit,
            Command::Up => self.select(&rows, up.saturating_sub(1)),
            Command::Down => self.select(&rows, down),
            Command::Top => self.select(&rows, 0),
            Command::Bottom => self.select(&rows, rows.len().saturating_sub(1)),
            Command::PageUp => self.select(&rows, up.saturating_sub(PAGE_ROWS)),
            Command::PageDown => self.select(&rows, down + PAGE_ROWS - 1),
            Command::Open => match self.selected {
                Some(Selected::NeedsYou(need)) => self.go_to_card(need, page),
                Some(row) => self.open(row, &rows, at, page),
                None => Step::Nothing,
            },
            Command::Close => match self.selected {
                Some(row @ (Selected::Run(_) | Selected::Card(..))) => self.close(row, page),
                _ => Step::Nothing,
            },
            Command::Details => match self.selected {
                Some(Selected::NeedsYou(need)) => self.go_to_card(need, page),
                Some(Selected::Card(run, agent)) => {
                    self.overlay = Some(Overlay::Details(run, agent));
                    Step::Load(Stale {
                        uses: Some(agent),
                        ..Stale::default()
                    })
                }
                Some(row @ Selected::Run(_)) => self.open(row, &rows, at, page),
                None => Step::Nothing,
            },
            Command::Conversation => converse(page, self.selected, None),
            Command::Inbox => {
                self.overlay = Some(Overlay::Inbox(Marked {
                    item: inbox(page).next(),
                    at: 0,
                }));
                Step::Redraw
            }
            Command::Projects => {
                self.overlay = Some(Overlay::Projects(Picker::of(projects, &self.chosen)));
                Step::Redraw
            }
            Command::Keys => {
                self.overlay = Some(Overlay::Keys);
                Step::Redraw
            }
            Command::Back | Command::Toggle | Command::All => Step::Nothing,
        }
    }

    /// Selects the row at `at` of `rows`, or the last where `at` lies past them.
    fn select(&mut self, rows: &[Selected], at: usize) -> Step {
        let Some(row) = rows.get(at).or_else(|| rows.last()).copied() else {
            return Step::Nothing;
        };
        if self.selected == Some(row) {
            return Step::Nothing;
        }
        self.selected = Some(row);
        Step::Redraw
    }

    /// Opens the subtree of a run or a card, or goes to its first child where it is open. An ended
    /// run whose tree is not loaded asks for it.
    fn open(&mut self, row: Selected, rows: &[Selected], at: Option<usize>, page: &Page) -> Step {
        let children = children(page, row);
        if !self.is_open(&row, page) {
            self.folds.insert(row, true);
            if let (Selected::Run(run), 0) = (row, children) {
                return Step::Load(Stale {
                    runs: BTreeSet::from([run]),
                    ..Stale::default()
                });
            }
            return Step::Redraw;
        }
        match (children, at) {
            (0, _) | (_, None) => Step::Nothing,
            (_, Some(at)) => self.select(rows, at + 1),
        }
    }

    /// Closes the subtree of a run or a card, or goes to its parent where it is closed or has
    /// none.
    fn close(&mut self, row: Selected, page: &Page) -> Step {
        let children = children(page, row);
        if children > 0 && self.is_open(&row, page) {
            self.folds.insert(row, false);
            return Step::Redraw;
        }
        match row {
            Selected::Card(run, agent) => {
                self.selected = Some(
                    parent_card(page, run, agent)
                        .map_or(Selected::Run(run), |parent| Selected::Card(run, parent)),
                );
                Step::Redraw
            }
            _ => Step::Nothing,
        }
    }

    /// Goes to the card of a needs-you item, opening its run and every card above it, or to the
    /// run where its tree does not name the agent. A run whose tree is not loaded asks for it. An
    /// item of no run goes nowhere.
    fn go_to_card(&mut self, need: Need, page: &Page) -> Step {
        let Some(item) = page.needs_you.iter().find(|item| item.need == need) else {
            return Step::Nothing;
        };
        let Some(run) = item.run else {
            return Step::Nothing;
        };
        let Some(found) = block(page, run) else {
            return Step::Nothing;
        };
        self.folds.insert(Selected::Run(run), true);
        let card = item
            .agent
            .filter(|agent| found.cards.iter().any(|card| card.branch.agent == *agent));
        match card {
            Some(agent) => {
                let mut above = parent_card(page, run, agent);
                while let Some(parent) = above {
                    self.folds.insert(Selected::Card(run, parent), true);
                    above = parent_card(page, run, parent);
                }
                self.selected = Some(Selected::Card(run, agent));
                Step::Redraw
            }
            None => {
                self.selected = Some(Selected::Run(run));
                if found.cards.is_empty() {
                    Step::Load(Stale {
                        runs: BTreeSet::from([run]),
                        ..Stale::default()
                    })
                } else {
                    Step::Redraw
                }
            }
        }
    }

    /// A key in the inbox: it moves over every item, and Enter goes to the item's card.
    fn on_inbox(
        &mut self,
        mark: Marked,
        key: Key,
        page: &Page,
        extensions: &[&dyn Extension],
    ) -> Step {
        let last = page.needs_you.len().saturating_sub(1);
        let go = |to: usize, view: &mut Self| {
            let to = Marked {
                item: inbox(page).nth(to.min(last)),
                at: to.min(last),
            };
            view.overlay = Some(Overlay::Inbox(to));
            if to == mark {
                Step::Nothing
            } else {
                Step::Redraw
            }
        };
        // As on the page: where nothing is marked, the mark goes on from the place it had.
        let up = mark.at;
        let down = mark.at + usize::from(mark.item.is_some());
        match keys::command(key, false) {
            Some(Command::Quit) => Step::Quit,
            Some(Command::Back | Command::Inbox) => Step::Redraw,
            Some(Command::Up) => go(up.saturating_sub(1), self),
            Some(Command::Down) => go(down, self),
            Some(Command::Top) => go(0, self),
            Some(Command::Bottom) => go(last, self),
            Some(Command::PageUp) => go(up.saturating_sub(PAGE_ROWS), self),
            Some(Command::PageDown) => go(down + PAGE_ROWS - 1, self),
            Some(Command::Details | Command::Open) => match marked(page, mark) {
                Some(item) => match self.go_to_card(item.need, page) {
                    Step::Nothing => Step::Redraw,
                    step => step,
                },
                // An empty inbox closes; in one whose mark lost its item Enter goes nowhere.
                None if page.needs_you.is_empty() => Step::Redraw,
                None => {
                    self.overlay = Some(Overlay::Inbox(mark));
                    Step::Nothing
                }
            },
            Some(Command::Conversation) => {
                self.overlay = Some(Overlay::Inbox(mark));
                converse(page, mark.item, Some(mark))
            }
            Some(_) => {
                self.overlay = Some(Overlay::Inbox(mark));
                Step::Nothing
            }
            None => {
                self.overlay = Some(Overlay::Inbox(mark));
                let step = self.extend(key, mark.item, page, extensions);
                if matches!(self.overlay, Some(Overlay::Panel(_))) {
                    self.from = Some(mark);
                }
                step
            }
        }
    }

    /// A key in a conversation. Closed, it gives way to the inbox where it was opened from there.
    fn on_conversation(
        &mut self,
        mut view: Box<Conversation>,
        under: Option<Marked>,
        key: Key,
        read: Timestamp,
    ) -> Step {
        let turn = match view.press(key, read) {
            Pressed::Turn(turn) => turn,
            Pressed::Open(panel) => {
                self.beneath = Some((view, under));
                self.overlay = Some(Overlay::Panel(panel));
                return Step::Redraw;
            }
            Pressed::Send(ask) => {
                let whose = view.whose();
                self.overlay = Some(Overlay::Conversation(view, under));
                return Step::Tell(whose, ask);
            }
            Pressed::Say(why) => {
                self.overlay = Some(Overlay::Conversation(view, under));
                return Step::Say(why);
            }
        };
        if turn == Turn::Close {
            self.overlay = under.map(Overlay::Inbox);
            let whose = view.whose();
            if let Some(field) = view.into_field().filter(|field| !field.is_idle()) {
                self.fields.push((whose, field));
            }
            return Step::Redraw;
        }
        self.overlay = Some(Overlay::Conversation(view, under));
        match turn {
            Turn::Nothing | Turn::Close => Step::Nothing,
            Turn::Redraw => Step::Redraw,
            Turn::Older(before) => Step::Older(before),
            Turn::Quit => Step::Quit,
        }
    }

    /// A key in the picker: it moves, chooses, takes all, and Enter narrows to what is chosen.
    fn on_picker(&mut self, mut picker: Picker, key: Key) -> Step {
        let last = picker.rows.len().saturating_sub(1);
        let at = picker.at;
        let step = match keys::command(key, true) {
            Some(Command::Quit) => return Step::Quit,
            Some(Command::Back | Command::Projects) => return Step::Redraw,
            Some(Command::Details) => {
                let chosen = ProjectSet(picker.chosen);
                if chosen == self.chosen {
                    return Step::Redraw;
                }
                self.chosen = chosen.clone();
                return Step::Narrow(chosen);
            }
            Some(Command::Up) => moved(&mut picker.at, at.saturating_sub(1)),
            Some(Command::Down) => moved(&mut picker.at, (at + 1).min(last)),
            Some(Command::Top) => moved(&mut picker.at, 0),
            Some(Command::Bottom) => moved(&mut picker.at, last),
            Some(Command::PageUp) => moved(&mut picker.at, at.saturating_sub(PAGE_ROWS)),
            Some(Command::PageDown) => moved(&mut picker.at, (at + PAGE_ROWS).min(last)),
            Some(Command::Toggle) => match picker.rows.get(picker.at) {
                Some((id, _)) => {
                    if !picker.chosen.remove(id) {
                        picker.chosen.insert(*id);
                    }
                    Step::Redraw
                }
                None => Step::Nothing,
            },
            Some(Command::All) => {
                if picker.chosen.is_empty() {
                    Step::Nothing
                } else {
                    picker.chosen.clear();
                    Step::Redraw
                }
            }
            _ => Step::Nothing,
        };
        self.overlay = Some(Overlay::Projects(picker));
        step
    }

    /// A key in a panel of an extension: Esc closes it, Ctrl+C quits, and the panel takes the
    /// rest. A panel that was opened from the inbox closes to it, with its item marked, so that the
    /// next key acts on no other one, and one that was opened from a conversation to that.
    fn on_panel(&mut self, mut panel: Box<dyn Panel>, key: Key) -> Step {
        let step = match key {
            Key::Esc => Step::Redraw,
            Key::Ctrl('c') => Step::Quit,
            _ => match panel.on_key(key) {
                PanelStep::Stay => {
                    self.overlay = Some(Overlay::Panel(panel));
                    Step::Redraw
                }
                PanelStep::Settle => {
                    self.overlay = Some(Overlay::Panel(panel));
                    Step::Settle
                }
                PanelStep::Close => Step::Redraw,
                PanelStep::Ask(ask) => Step::Ask(ask),
                PanelStep::Send(ask) => {
                    self.overlay = Some(Overlay::Panel(panel));
                    Step::Send(ask)
                }
            },
        };
        if self.overlay.is_none() {
            self.overlay = self.uncovers();
        }
        if self.overlay.is_none() {
            self.overlay = self.from.take().map(Overlay::Inbox);
        }
        step
    }

    /// A key that the view does not bind: the first extension that takes it decides.
    fn extend(
        &mut self,
        key: Key,
        selected: Option<Selected>,
        page: &Page,
        extensions: &[&dyn Extension],
    ) -> Step {
        for extension in extensions {
            match extension.on_key(key, selected.as_ref(), page) {
                Some(Reply::Ask(ask)) => return Step::Ask(ask),
                Some(Reply::Open(panel)) => {
                    self.overlay = Some(Overlay::Panel(panel));
                    return Step::Redraw;
                }
                Some(Reply::Say(why)) => return Step::Say(why),
                None => {}
            }
        }
        Step::Nothing
    }
}

/// What is said where a row has no conversation.
pub const NO_CONVERSATION: &str = "The marked row has no session whose conversation can be read.";

/// What is said of a run whose agents are not loaded.
pub const OPEN_FIRST: &str = "The agents of this run are not loaded yet: open the run first.";

/// Opens the conversation of the row `selected`, or says that it has none. Where the installation gives
/// no conversations the key does nothing, as it is named nowhere.
fn converse(page: &Page, selected: Option<Selected>, under: Option<Marked>) -> Step {
    if !page.conversations {
        return Step::Nothing;
    }
    match selected.and_then(|selected| page.conversation_of(&selected)) {
        Some((whose, name)) => Step::Converse(whose, name, under),
        None if selected.is_some_and(|row| row.is_an_unread_run(page)) => {
            Step::Say(OPEN_FIRST.to_owned())
        }
        None => Step::Say(NO_CONVERSATION.to_owned()),
    }
}

/// The items of the inbox, as rows that can be marked, in its order.
fn inbox(page: &Page) -> impl Iterator<Item = Selected> {
    page.needs_you
        .iter()
        .map(|item| Selected::NeedsYou(item.need))
}

/// The item of the inbox under its mark.
fn marked(page: &Page, mark: Marked) -> Option<&NeedsRow> {
    let at = inbox(page).position(|item| Some(item) == mark.item)?;
    page.needs_you.get(at)
}

/// Moves the selected row of a list to `to`.
fn moved(at: &mut usize, to: usize) -> Step {
    if *at == to {
        Step::Nothing
    } else {
        *at = to;
        Step::Redraw
    }
}

/// The block of a run on the page.
fn block(page: &Page, run: RunId) -> Option<&RunBlock> {
    page.runs.iter().find(|block| block.run == run)
}

/// How many rows a row has under it: the cards of a run, or the children of a card.
fn children(page: &Page, row: Selected) -> usize {
    match row {
        Selected::Run(run) => block(page, run).map_or(0, |block| block.cards.len()),
        Selected::Card(run, agent) => block(page, run)
            .and_then(|block| block.cards.iter().find(|card| card.branch.agent == agent))
            .map_or(0, |card| {
                usize::try_from(card.branch.children).unwrap_or(usize::MAX)
            }),
        Selected::NeedsYou(_) => 0,
    }
}

/// The parent of a card: the nearest card above it that stands one level higher, or `None` for a
/// root.
fn parent_card(page: &Page, run: RunId, agent: AgentId) -> Option<AgentId> {
    let cards = &block(page, run)?.cards;
    let at = cards.iter().position(|card| card.branch.agent == agent)?;
    let depth = cards[at].branch.depth.checked_sub(1)?;
    cards[..at]
        .iter()
        .rev()
        .find(|card| card.branch.depth == depth)
        .map(|card| card.branch.agent)
}

#[cfg(test)]
pub(crate) mod tests;
