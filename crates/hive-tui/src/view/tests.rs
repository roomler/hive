//! The tests of the view, and the pages that they and the tests of [`crate::extend`] are made of.

use std::collections::BTreeSet;

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::ProjectView;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::spine::{Project, ProjectFields, RunOutcome};
use hive_core::time::Timestamp;
use proptest::prelude::*;

use super::keys::{Binding, Key};
use super::{Marked, Overlay, Selected, Step, View};
use crate::extend::{Ask, Extension, Panel, PanelStep, Reply};
use crate::load::Stale;
use crate::page::zone::Zone;
use crate::page::{CardRow, Need, NeedsRow, Number, Page, RunBlock, RunState};
use crate::transcript::pages::Whose;
use crate::transcript::view::Conversation;

/// The time that every id of these tests is made at.
fn made() -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000).unwrap()
}

/// The run numbered `n`.
pub(crate) fn run(n: u8) -> RunId {
    RunId::new(made(), [1, n, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// The agent numbered `n` of the run numbered `of`.
pub(crate) fn agent(of: u8, n: u8) -> AgentId {
    AgentId::new(made(), [2, of, n, 0, 0, 0, 0, 0, 0, 0])
}

/// The session numbered `n`.
pub(crate) fn session(n: u8) -> SessionId {
    SessionId::new(made(), [3, n, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// The project numbered `n`.
fn project_id(n: u8) -> ProjectId {
    ProjectId::new(made(), [4, n, 0, 0, 0, 0, 0, 0, 0, 0])
}

/// A project with its path, under its parent.
fn project(n: u8, name: &str, parent: Option<u8>, path: &str) -> ProjectView {
    ProjectView {
        project: Project::new(ProjectFields {
            id: project_id(n),
            name: name.parse().unwrap(),
            parent: parent.map(project_id),
            sealed: false,
        })
        .unwrap(),
        path: path.to_owned(),
    }
}

/// The row of the item that [`needs`] makes of the session numbered `n`, as it is marked.
pub(crate) fn item(n: u8) -> Selected {
    Selected::NeedsYou(Need::Session(session(n)))
}

/// The page of lane A's sample, from which every page of these tests is made: a test changes only
/// what the view reads (the ids, the states, the depths and the children), so a field that the page
/// gains later breaks none of them.
fn sample() -> Page {
    crate::draw::tests::sample_page()
}

/// A card of the sample, as every card of these tests starts.
fn sample_card() -> CardRow {
    sample()
        .runs
        .into_iter()
        .flat_map(|block| block.cards)
        .next()
        .expect("the sample has a card")
}

/// The cards of the run numbered `of`, from the depth of each in the order of the tree, where
/// each is at most one deeper than the one before it: the order of a tree, a parent before its
/// children.
pub(crate) fn cards(of: u8, depths: &[u32]) -> Vec<CardRow> {
    let like = sample_card();
    depths
        .iter()
        .enumerate()
        .map(|(at, depth)| {
            let children = depths[at + 1..]
                .iter()
                .take_while(|later| **later > *depth)
                .filter(|later| **later == depth + 1)
                .count();
            let mut card = like.clone();
            card.branch.agent = agent(of, u8::try_from(at).unwrap());
            card.branch.number = u32::try_from(at + 1).unwrap();
            card.branch.depth = *depth;
            card.branch.children = u32::try_from(children).unwrap();
            card.name = format!("agent-{at}");
            card
        })
        .collect()
}

/// The block of the run numbered `n`, live or ended, with these cards.
pub(crate) fn block(n: u8, live: bool, cards: Vec<CardRow>) -> RunBlock {
    let mut block = sample()
        .runs
        .into_iter()
        .next()
        .expect("the sample has a run");
    block.run = run(n);
    block.row.name = format!("run-{n}");
    block.row.state = if live {
        RunState::Running
    } else {
        RunState::Ended(RunOutcome::Met)
    };
    block.cards = cards;
    block
}

/// The needs-you item of the session numbered `n`, of the run numbered `of`, on the card of this
/// agent where its tree names one.
pub(crate) fn needs(n: u8, of: u8, card: Option<u8>) -> NeedsRow {
    let mut item = sample()
        .needs_you
        .into_iter()
        .next()
        .expect("the sample has an item that needs you");
    item.number = Number(Some(u32::from(n)));
    item.need = Need::Session(session(n));
    item.session = Some(session(n));
    item.run = Some(run(of));
    item.agent = card.map(|card| agent(of, card));
    item
}

/// A page of the sample with these items and runs in place of its own.
pub(crate) fn page(needs_you: Vec<NeedsRow>, runs: Vec<RunBlock>) -> Page {
    let live = runs
        .iter()
        .filter(|block| !matches!(block.row.state, RunState::Ended(_)))
        .count();
    let mut page = sample();
    page.needs_you = needs_you;
    page.runs = runs;
    page.live = u32::try_from(live).unwrap();
    page
}

/// Presses the keys in turn on the page, with no project and no extension, and gives the step of
/// the last.
fn press(view: &mut View, page: &Page, keys: &[Key]) -> Step {
    let mut step = Step::Nothing;
    for key in keys {
        step = view.on_key(*key, page, &[], &[]);
    }
    step
}

/// A live run 1 with a coordinator over two developers, the first with a researcher under it, and
/// an ended run 2 whose tree is not loaded.
fn two_runs() -> Page {
    page(
        Vec::new(),
        vec![
            block(1, true, cards(1, &[0, 1, 2, 1])),
            block(2, false, Vec::new()),
        ],
    )
}

#[test]
fn live_runs_start_open_and_ended_runs_closed() {
    let page = two_runs();
    let view = View::new();
    assert_eq!(
        view.rows(&page),
        vec![
            Selected::Run(run(1)),
            Selected::Card(run(1), agent(1, 0)),
            Selected::Card(run(1), agent(1, 1)),
            Selected::Card(run(1), agent(1, 2)),
            Selected::Card(run(1), agent(1, 3)),
            Selected::Run(run(2)),
        ]
    );
}

#[test]
fn closing_a_run_hides_its_cards_and_opening_an_ended_run_loads_its_tree() {
    let page = two_runs();
    let mut view = View::new();

    // The first key that moves selects the first row.
    assert_eq!(press(&mut view, &page, &[Key::Char('j')]), Step::Redraw);
    assert_eq!(view.selected, Some(Selected::Run(run(1))));
    assert_eq!(press(&mut view, &page, &[Key::Char('h')]), Step::Redraw);
    assert_eq!(
        view.rows(&page),
        vec![Selected::Run(run(1)), Selected::Run(run(2))]
    );
    // A closed run has no parent to go to.
    assert_eq!(press(&mut view, &page, &[Key::Left]), Step::Nothing);

    // The ended run opens, and asks for its tree, which is not loaded.
    press(&mut view, &page, &[Key::Down]);
    assert_eq!(view.selected, Some(Selected::Run(run(2))));
    assert_eq!(
        press(&mut view, &page, &[Key::Char('l')]),
        Step::Load(Stale {
            runs: BTreeSet::from([run(2)]),
            ..Stale::default()
        })
    );
    // Its tree comes with the next page, and it stays open.
    let loaded = page_with_run_2_loaded();
    view.keep(&page, &loaded);
    assert_eq!(
        view.rows(&loaded)[1..],
        [
            Selected::Run(run(2)),
            Selected::Card(run(2), agent(2, 0)),
            Selected::Card(run(2), agent(2, 1)),
        ]
    );
    // Opening an open run goes to its first card, and closing a card without children goes to
    // its parent.
    assert_eq!(press(&mut view, &loaded, &[Key::Right]), Step::Redraw);
    assert_eq!(view.selected, Some(Selected::Card(run(2), agent(2, 0))));
    press(&mut view, &loaded, &[Key::Char('j')]);
    assert_eq!(press(&mut view, &loaded, &[Key::Char('h')]), Step::Redraw);
    assert_eq!(view.selected, Some(Selected::Card(run(2), agent(2, 0))));
    // Closing the card with children hides them, and a second close goes to the run.
    assert_eq!(press(&mut view, &loaded, &[Key::Char('h')]), Step::Redraw);
    assert_eq!(
        view.rows(&loaded)[1..],
        [Selected::Run(run(2)), Selected::Card(run(2), agent(2, 0))]
    );
    press(&mut view, &loaded, &[Key::Char('h')]);
    assert_eq!(view.selected, Some(Selected::Run(run(2))));
    // Opening an ended run whose tree is loaded asks nothing.
    press(&mut view, &loaded, &[Key::Char('h')]);
    assert_eq!(press(&mut view, &loaded, &[Key::Char('l')]), Step::Redraw);
}

/// [`two_runs`] after the tree of run 2 was loaded: a root with one child.
fn page_with_run_2_loaded() -> Page {
    page(
        Vec::new(),
        vec![
            block(1, true, cards(1, &[0, 1, 2, 1])),
            block(2, false, cards(2, &[0, 1])),
        ],
    )
}

#[test]
fn a_closed_card_hides_its_subtree_and_not_its_siblings() {
    let page = two_runs();
    let mut view = View::new();
    // The first developer, with the researcher under it.
    press(
        &mut view,
        &page,
        &[Key::Char('j'), Key::Char('j'), Key::Char('j')],
    );
    assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 1))));
    assert_eq!(press(&mut view, &page, &[Key::Char('h')]), Step::Redraw);
    assert_eq!(
        view.rows(&page),
        vec![
            Selected::Run(run(1)),
            Selected::Card(run(1), agent(1, 0)),
            Selected::Card(run(1), agent(1, 1)),
            Selected::Card(run(1), agent(1, 3)),
            Selected::Run(run(2)),
        ]
    );
}

#[test]
fn the_keys_of_a_page_and_of_the_ends_move_the_selection() {
    let page = two_runs();
    let mut view = View::new();
    press(&mut view, &page, &[Key::Char('G')]);
    assert_eq!(view.selected, Some(Selected::Run(run(2))));
    press(&mut view, &page, &[Key::Home]);
    assert_eq!(view.selected, Some(Selected::Run(run(1))));
    press(&mut view, &page, &[Key::Ctrl('d')]);
    assert_eq!(view.selected, Some(Selected::Run(run(2))));
    press(&mut view, &page, &[Key::PageUp]);
    assert_eq!(view.selected, Some(Selected::Run(run(1))));
    // At the top, the row above is the same row.
    assert_eq!(press(&mut view, &page, &[Key::Up]), Step::Nothing);
}

#[test]
fn enter_on_a_card_opens_its_details_and_loads_its_uses() {
    let page = two_runs();
    let mut view = View::new();
    press(&mut view, &page, &[Key::Char('j'), Key::Char('j')]);
    assert_eq!(
        press(&mut view, &page, &[Key::Enter]),
        Step::Load(Stale {
            uses: Some(agent(1, 0)),
            ..Stale::default()
        })
    );
    assert!(matches!(view.overlay, Some(Overlay::Details(..))));
    // The keys that move do nothing while the details are open, and Esc closes them.
    assert_eq!(press(&mut view, &page, &[Key::Char('j')]), Step::Nothing);
    assert_eq!(press(&mut view, &page, &[Key::Esc]), Step::Redraw);
    assert!(view.overlay.is_none());
    assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 0))));
}

#[test]
fn enter_on_an_item_that_needs_you_goes_to_its_card_and_opens_what_is_above_it() {
    let page = page(
        vec![needs(1, 1, Some(2)), needs(2, 2, None)],
        vec![
            block(1, true, cards(1, &[0, 1, 2, 1])),
            block(2, true, Vec::new()),
        ],
    );
    let mut view = View::new();
    // The person closed the run and the card above the researcher.
    view.folds.insert(Selected::Run(run(1)), false);
    view.folds
        .insert(Selected::Card(run(1), agent(1, 1)), false);
    press(&mut view, &page, &[Key::Char('j')]);
    assert_eq!(view.selected, Some(item(1)));
    assert_eq!(press(&mut view, &page, &[Key::Enter]), Step::Redraw);
    assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 2))));
    assert!(
        view.rows(&page)
            .contains(&Selected::Card(run(1), agent(1, 2)))
    );

    // An item whose agent the tree does not name goes to its run, whose tree is loaded.
    view.selected = Some(item(2));
    assert_eq!(
        press(&mut view, &page, &[Key::Enter]),
        Step::Load(Stale {
            runs: BTreeSet::from([run(2)]),
            ..Stale::default()
        })
    );
    assert_eq!(view.selected, Some(Selected::Run(run(2))));

    // An item of no run goes nowhere, and the selection stays.
    let mut of_no_run = page.clone();
    of_no_run.needs_you[0].run = None;
    let item = Selected::NeedsYou(Need::Session(session(1)));
    view.selected = Some(item);
    assert_eq!(press(&mut view, &of_no_run, &[Key::Enter]), Step::Nothing);
    assert_eq!(view.selected, Some(item));
}

#[test]
fn the_inbox_lists_every_item_and_enter_goes_to_the_card() {
    let items: Vec<_> = (0..7).map(|n| needs(n, 1, Some(0))).collect();
    let page = page(items, vec![block(1, true, cards(1, &[0]))]);
    let mut view = View::new();
    // The panel shows five items, so five rows of the page are items.
    let shown = view
        .rows(&page)
        .iter()
        .filter(|row| matches!(row, Selected::NeedsYou(_)))
        .count();
    assert_eq!(shown, 5);
    assert_eq!(press(&mut view, &page, &[Key::Char('i')]), Step::Redraw);
    // The inbox goes past the five, to the last item, and no further.
    press(&mut view, &page, &[Key::Char('G')]);
    assert!(matches!(
        view.overlay,
        Some(Overlay::Inbox(Marked { item: Some(on), at: 6 })) if on == item(6)
    ));
    assert_eq!(press(&mut view, &page, &[Key::Char('j')]), Step::Nothing);
    assert_eq!(press(&mut view, &page, &[Key::Enter]), Step::Redraw);
    assert!(view.overlay.is_none());
    assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 0))));
    // `i` closes the inbox as Esc does.
    press(&mut view, &page, &[Key::Char('i')]);
    assert_eq!(press(&mut view, &page, &[Key::Char('i')]), Step::Redraw);
    assert!(view.overlay.is_none());
}

#[test]
fn the_picker_narrows_to_a_set_and_a_to_all() {
    let page = two_runs();
    let projects = [
        project(2, "media", None, "media"),
        project(3, "clips", Some(2), "media/clips"),
        project(1, "books", None, "books"),
    ];
    let mut view = View::new();
    let key = |view: &mut View, key: Key| view.on_key(key, &page, &projects, &[]);

    assert_eq!(key(&mut view, Key::Char('p')), Step::Redraw);
    assert!(view.picking());
    let Some(Overlay::Projects(picker)) = &view.overlay else {
        panic!("the picker is open");
    };
    let paths: Vec<&str> = picker.rows.iter().map(|(_, path)| path.as_str()).collect();
    assert_eq!(paths, ["books", "media", "media/clips"]);

    // Space chooses the project of the row, and a second time takes it out.
    key(&mut view, Key::Char('j'));
    assert_eq!(key(&mut view, Key::Space), Step::Redraw);
    key(&mut view, Key::Char('j'));
    key(&mut view, Key::Space);
    key(&mut view, Key::Space);
    key(&mut view, Key::Space);
    // Enter narrows to the set, and closes the picker.
    let both = ProjectSet(BTreeSet::from([project_id(2), project_id(3)]));
    assert_eq!(key(&mut view, Key::Enter), Step::Narrow(both.clone()));
    assert!(!view.picking());
    assert_eq!(view.chosen, both);

    // The picker opens again with the set chosen; Enter with nothing changed narrows nothing.
    key(&mut view, Key::Char('p'));
    let Some(Overlay::Projects(picker)) = &view.overlay else {
        panic!("the picker is open");
    };
    assert_eq!(picker.chosen, both.0);
    assert_eq!(key(&mut view, Key::Enter), Step::Redraw);

    // `a` takes every project, which narrows to the empty set: all.
    key(&mut view, Key::Char('p'));
    assert_eq!(key(&mut view, Key::Char('a')), Step::Redraw);
    assert_eq!(key(&mut view, Key::Char('a')), Step::Nothing);
    assert_eq!(
        key(&mut view, Key::Enter),
        Step::Narrow(ProjectSet::default())
    );
    assert_eq!(view.chosen, ProjectSet::default());

    // Esc closes the picker and narrows nothing.
    key(&mut view, Key::Char('p'));
    key(&mut view, Key::Space);
    assert_eq!(key(&mut view, Key::Esc), Step::Redraw);
    assert!(!view.picking());
    assert_eq!(view.chosen, ProjectSet::default());
}

#[test]
fn a_view_narrowed_at_the_start_opens_the_picker_with_its_choice() {
    let page = two_runs();
    let projects = [project(1, "books", None, "books")];
    let chosen = ProjectSet(BTreeSet::from([project_id(1)]));
    let mut view = View::narrowed(chosen.clone());
    view.on_key(Key::Char('p'), &page, &projects, &[]);
    let Some(Overlay::Projects(picker)) = &view.overlay else {
        panic!("the picker is open");
    };
    assert_eq!(picker.chosen, chosen.0);
}

#[test]
fn q_and_ctrl_c_quit_and_esc_does_not() {
    let page = two_runs();
    for key in [Key::Char('q'), Key::Ctrl('c')] {
        assert_eq!(press(&mut View::new(), &page, &[key]), Step::Quit);
        assert_eq!(
            press(&mut View::new(), &page, &[Key::Char('?'), key]),
            Step::Quit
        );
        assert_eq!(
            press(&mut View::new(), &page, &[Key::Char('i'), key]),
            Step::Quit
        );
    }
    assert_eq!(press(&mut View::new(), &page, &[Key::Esc]), Step::Nothing);
    let mut view = View::new();
    assert_eq!(press(&mut view, &page, &[Key::Char('?')]), Step::Redraw);
    assert!(matches!(view.overlay, Some(Overlay::Keys)));
    assert_eq!(press(&mut view, &page, &[Key::Char('x')]), Step::Redraw);
    assert!(view.overlay.is_none());
}

#[test]
fn a_mark_whose_item_left_marks_nothing_until_the_person_moves_it_on_from_there() {
    let before = two_runs();
    // The researcher, and the developers around it, are gone: the coordinator stays above.
    let after = page(
        Vec::new(),
        vec![block(1, true, cards(1, &[0])), block(2, false, Vec::new())],
    );
    let lost = || {
        let mut view = View::new();
        view.selected = Some(Selected::Card(run(1), agent(1, 1)));
        view.keep(&before, &after);
        assert_eq!(view.selected, None, "no other row is marked by itself");
        view
    };
    // A key of an extension is given no row, and another page changes nothing.
    let mut view = lost();
    view.keep(&after, &after);
    assert_eq!(view.selected, None);
    assert_eq!(press(&mut view, &after, &[Key::Enter]), Step::Nothing);
    // Down goes to the row that stands in its place, and up to the row before it.
    press(&mut view, &after, &[Key::Char('j')]);
    assert_eq!(view.selected, Some(Selected::Run(run(2))));
    let mut view = lost();
    press(&mut view, &after, &[Key::Char('k')]);
    assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 0))));
    // A page with nothing on it marks nothing.
    view.keep(&after, &page(Vec::new(), Vec::new()));
    assert_eq!(view.selected, None);
}

/// An extension that says which row it was given.
struct Given;

impl Extension for Given {
    fn bindings(&self) -> &'static [Binding] {
        &[]
    }

    fn on_key(&self, key: Key, selected: Option<&Selected>, _: &Page) -> Option<Reply> {
        (key == Key::Char('z')).then(|| Reply::Say(format!("{selected:?}")))
    }
}

#[test]
fn a_key_in_the_inbox_acts_on_the_marked_item_however_the_list_moves() {
    let runs = || vec![block(1, true, cards(1, &[0]))];
    let of = |items: &[u8]| {
        let items = items.iter().map(|n| needs(*n, 1, Some(0))).collect();
        page(items, runs())
    };
    let given =
        |view: &mut View, page: &Page| match view.on_key(Key::Char('z'), page, &[], &[&Given]) {
            Step::Say(row) => row,
            other => panic!("the extension answers the key: {other:?}"),
        };
    let named = |n: u8| format!("{:?}", Some(&item(n)));

    let first = of(&[2, 1]);
    let mut view = View::new();
    press(&mut view, &first, &[Key::Char('i')]);
    assert_eq!(given(&mut view, &first), named(2));

    // A newer item comes in above: the mark goes down with its item.
    let newer = of(&[3, 2, 1]);
    view.keep(&first, &newer);
    assert_eq!(given(&mut view, &newer), named(2));

    // The item leaves: nothing is marked, whatever stands in its place, and Enter goes nowhere.
    let left = of(&[3, 1]);
    view.keep(&newer, &left);
    assert_eq!(given(&mut view, &left), "None");
    assert_eq!(press(&mut view, &left, &[Key::Enter]), Step::Nothing);
    assert!(matches!(view.overlay, Some(Overlay::Inbox(_))));

    // The person moves the mark, down to the item that stands in the place, or up to the one before.
    press(&mut view, &left, &[Key::Char('j')]);
    assert_eq!(given(&mut view, &left), named(1));
    view.overlay = Some(Overlay::Inbox(Marked { item: None, at: 1 }));
    press(&mut view, &left, &[Key::Char('k')]);
    assert_eq!(given(&mut view, &left), named(3));

    // An inbox that empties and fills again marks nothing by itself either.
    let empty = of(&[]);
    view.keep(&left, &empty);
    view.keep(&empty, &first);
    assert_eq!(given(&mut view, &first), "None");
}

#[test]
fn the_mark_of_the_inbox_under_a_conversation_stays_with_its_item() {
    let of = |items: &[u8]| {
        let items = items.iter().map(|n| needs(*n, 1, Some(0))).collect();
        page(items, vec![block(1, true, cards(1, &[0]))])
    };
    let whose = Whose {
        session: session(2),
        agent: None,
    };
    let closed = |after: &Page| {
        let first = of(&[2, 1]);
        let mut view = View::new();
        let mark = Marked {
            item: Some(item(2)),
            at: 0,
        };
        let conversation = Conversation::new(whose, "reviewer", Zone::utc());
        view.overlay = Some(Overlay::Conversation(Box::new(conversation), Some(mark)));
        view.keep(&first, after);
        press(&mut view, after, &[Key::Char('x')]);
        match view.overlay {
            Some(Overlay::Inbox(mark)) => mark,
            _ => panic!("the conversation closes to the inbox"),
        }
    };
    // A newer item came in above it.
    let moved = Marked {
        item: Some(item(2)),
        at: 1,
    };
    assert_eq!(closed(&of(&[3, 2, 1])), moved);
    // The item left: nothing is marked by itself.
    assert_eq!(closed(&of(&[3, 1])), Marked { item: None, at: 0 });
}

/// An extension that opens a panel at `y`, which closes at `n`, asks at Enter and takes every other
/// key.
struct Opens;

struct Opened;

impl Panel for Opened {
    fn title(&self) -> String {
        "a question".to_owned()
    }

    fn lines(&self, _: u16) -> Vec<String> {
        Vec::new()
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        match key {
            Key::Char('n') => PanelStep::Close,
            Key::Enter => PanelStep::Ask(Ask {
                what: "a call".to_owned(),
                method: "POST",
                target: "/v1/inbox".to_owned(),
                body: Vec::new(),
            }),
            _ => PanelStep::Stay,
        }
    }
}

impl Extension for Opens {
    fn bindings(&self) -> &'static [Binding] {
        &[]
    }

    fn on_key(&self, key: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
        (key == Key::Char('y')).then(|| Reply::Open(Box::new(Opened)))
    }
}

#[test]
fn a_panel_that_was_opened_from_the_inbox_closes_to_it_with_its_item_marked() {
    let of = |items: &[u8]| {
        let items = items.iter().map(|n| needs(*n, 1, Some(0))).collect();
        page(items, vec![block(1, true, cards(1, &[0]))])
    };
    let key = |view: &mut View, page: &Page, key| view.on_key(key, page, &[], &[&Opens]);
    let marked = |view: &View| match &view.overlay {
        Some(Overlay::Inbox(mark)) => Some(mark.item),
        _ => None,
    };
    let first = of(&[3, 2, 1]);
    for closes in [Key::Esc, Key::Char('n'), Key::Enter] {
        let mut view = View::new();
        press(&mut view, &first, &[Key::Char('i'), Key::Char('j')]);
        key(&mut view, &first, Key::Char('y'));
        key(&mut view, &first, Key::Char('x'));
        assert!(
            matches!(view.overlay, Some(Overlay::Panel(_))),
            "{closes:?}"
        );
        // The list changes behind the panel, and the mark stays with its item.
        let newer = of(&[4, 3, 2, 1]);
        view.keep(&first, &newer);
        key(&mut view, &newer, closes);
        assert_eq!(marked(&view), Some(Some(item(2))), "{closes:?}");
        // The next panel closes to where the list stands then, and Esc leaves the list.
        press(&mut view, &newer, &[Key::Char('j')]);
        key(&mut view, &newer, Key::Char('y'));
        // Its item leaves: nothing is marked, so no key acts on another one.
        let left = of(&[4, 3, 2]);
        view.keep(&newer, &left);
        key(&mut view, &left, closes);
        assert_eq!(marked(&view), Some(None), "{closes:?}");
        key(&mut view, &left, Key::Esc);
        assert!(view.overlay.is_none(), "{closes:?}");
        // One that was opened on the page closes to the page.
        key(&mut view, &left, Key::Char('y'));
        key(&mut view, &left, closes);
        assert!(view.overlay.is_none(), "{closes:?}");
    }
}

/// A run of a world: whether it is live, and the depths of its cards.
type WorldRun = (bool, Vec<u32>);

/// The depths of the cards of a tree: each at most one deeper than the one before it.
fn depths() -> impl Strategy<Value = Vec<u32>> {
    proptest::collection::vec(0_u32..3, 0..6).prop_map(|steps| {
        let mut depths: Vec<u32> = Vec::with_capacity(steps.len());
        for step in steps {
            let depth = depths.last().map_or(0, |last| step.min(last + 1));
            depths.push(depth);
        }
        depths
    })
}

/// The page of the runs and items of a world that `shown` keeps, each run with the cards that
/// `grown` keeps of it, a tree that grows by its end.
fn of_world(
    runs: &[WorldRun],
    items: &[(u8, Option<u8>)],
    shown: &[bool],
    grown: &[usize],
) -> Page {
    let blocks = runs
        .iter()
        .enumerate()
        .filter(|(at, _)| shown[*at])
        .map(|(at, (live, depths))| {
            let n = u8::try_from(at).unwrap();
            let kept = grown[at].min(depths.len());
            block(n, *live, cards(n, &depths[..kept]))
        })
        .collect();
    let needs_you = items
        .iter()
        .enumerate()
        .filter(|(at, _)| shown[runs.len() + *at])
        .map(|(at, (of, card))| needs(u8::try_from(at).unwrap(), *of, *card))
        .collect();
    page(needs_you, blocks)
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    #[test]
    fn a_new_page_keeps_the_selection_on_the_same_item(
        runs in proptest::collection::vec((any::<bool>(), depths()), 0..4),
        items in proptest::collection::vec((0_u8..4, proptest::option::of(0_u8..6)), 0..7),
        before_shown in proptest::collection::vec(any::<bool>(), 11),
        after_shown in proptest::collection::vec(any::<bool>(), 11),
        before_grown in proptest::collection::vec(0_usize..7, 4),
        after_grown in proptest::collection::vec(0_usize..7, 4),
        flips in proptest::collection::vec(any::<bool>(), 32),
        pick in any::<usize>(),
    ) {
        let before = of_world(&runs, &items, &before_shown, &before_grown);
        let after = of_world(&runs, &items, &after_shown, &after_grown);
        let mut view = View::new();
        // The person opened or closed some of the subtrees.
        let all_rows = {
            let mut open = View::new();
            for block in &before.runs {
                open.folds.insert(Selected::Run(block.run), true);
            }
            open.rows(&before)
        };
        for (row, flip) in all_rows.iter().zip(&flips) {
            if *flip && !matches!(row, Selected::NeedsYou(_)) {
                let open = view.is_open(row, &before);
                view.folds.insert(*row, !open);
            }
        }
        let rows_before = view.rows(&before);
        prop_assume!(!rows_before.is_empty());
        let selected = rows_before[pick % rows_before.len()];
        view.selected = Some(selected);

        view.keep(&before, &after);

        let rows_after = view.rows(&after);
        if rows_after.contains(&selected) {
            // The same item stays selected, wherever it moved to.
            prop_assert_eq!(view.selected, Some(selected));
        } else {
            // Nothing is marked, and the mark goes on from the place where the item stood.
            prop_assert_eq!(view.selected, None);
            let at = rows_before.iter().position(|row| *row == selected).unwrap();
            view.on_key(Key::Down, &after, &[], &[]);
            prop_assert_eq!(view.selected, rows_after.get(at).or(rows_after.last()).copied());
        }
    }
}
