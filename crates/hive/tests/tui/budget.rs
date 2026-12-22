//! The budgets of the cockpit: the first frame within [`START_BUDGET_MS`] of the start, and a frame
//! of forty cards within [`FRAME_BUDGET_MS`]. On each change they are held at [`TIMES`] their size;
//! the nightly lane holds them at their size. A frame of a page of a thousand cards with long names
//! that share their start and their end, after a key, the tick of a minute or a live frame that
//! brings the same names, is held within [`RELOAD_GAP_MS`], the least time between two live
//! frames, on each change: its first frame cuts the names, and the frames after it keep the cuts.
//! Each is held by the timeout of a channel, and no test reads the clock: a thread does the work
//! and sends when it is done, and the test waits for that within the bound.
//!
//! The answers are those of `hive daemon` of this build over a home whose store holds the golden
//! log `export-214` ([`crate::served::daemon`]). The first frame is measured from the start of the
//! cockpit, wired as the binary wires it, to its first frame on the daemon's answers. The frames of
//! forty and of a thousand cards are drawn from the answers that the daemon gave, with the cards
//! made after its last worker, and no server takes part in a frame that is measured: those two
//! budgets hold the drawing, and the daemon gives what they draw.

use std::sync::mpsc;
use std::time::Duration as Wait;

use hive::cli::tui::api::Asker;
use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::AgentView;
use hive_core::id::AgentId;
use hive_core::time::Duration;
use hive_testkit::golden::samples::Sample;
use hive_tui::cockpit::{Cockpit, FRAME_BUDGET_MS, Input, RELOAD_GAP_MS, START_BUDGET_MS};
use hive_tui::draw::{Screen, Shown, TextScreen};
use hive_tui::load::{self, Loaded, Stale};
use hive_tui::page::Page;
use hive_tui::page::zone::Zone;
use hive_tui::view::keys::Key;
use hive_tui::view::{Selected, View};

use hive_testkit::runner::server::Server as _;

use crate::ends::{Open, start};
use crate::served;

/// How many times its size a budget is held on each change.
const TIMES: u64 = 5;

/// How many cards the frame of the budget holds.
const CARDS: usize = 40;

/// The bound of the work that is not measured, as the load of the answers.
const UNMEASURED: Wait = Wait::from_secs(30);

/// The most that a test waits for the daemon to serve: a bound for a debug build on a loaded
/// machine, which only a failure reaches, and which is not measured.
const SERVES_WITHIN: Wait = Wait::from_secs(90);

#[test]
fn the_first_frame_is_drawn_within_200_ms_of_the_start() {
    let server = served::daemon(&Sample::Export214.folder(), SERVES_WITHIN);
    let bound = Wait::from_millis(START_BUDGET_MS * TIMES);
    let open = Open::start(server.home(), start());
    let first = open.frames.recv_timeout(bound).unwrap_or_else(|_| {
        panic!(
            "no frame within {bound:?} of the start of the cockpit, {TIMES} times its budget of {START_BUDGET_MS} ms"
        )
    });
    assert!(
        first.contains("HIVE"),
        "the first frame is the page:\n{first}"
    );
    open.quit();
}

/// The answers of the daemon over `export-214`, a coordinator and four workers, with workers made
/// after the last until the tree holds [`CARDS`] cards.
fn forty_cards() -> Loaded {
    made_cards(CARDS, |n| format!("worker-{n}"))
}

/// The answers of the daemon over `export-214`, with workers made after the last until the tree
/// holds `count` cards, the worker made `n`th named `name(n)`.
fn made_cards(count: usize, name: impl Fn(usize) -> String) -> Loaded {
    let server = served::daemon(&Sample::Export214.folder(), SERVES_WITHIN);
    let mut loaded = load::load(
        &mut Asker::new(server.home()),
        &Default::default(),
        &Stale::all(),
        None,
    )
    .expect("the daemon answers");
    let tree = loaded
        .trees
        .values_mut()
        .map(|tree| &mut tree.item)
        .next()
        .expect("the tree of the run of export-214");
    let last = serde_json::to_value(tree.agents.last().expect("a worker")).expect("a view");
    for n in tree.agents.len()..count {
        let mut made = last.clone();
        let [high, low] = u16::try_from(n).expect("a count of cards").to_be_bytes();
        let mut random = [low; 10];
        random[0] = high;
        made["agent"]["id"] = serde_json::to_value(AgentId::new(start(), random)).expect("an id");
        made["agent"]["name"] = serde_json::Value::from(name(n));
        let view: AgentView = serde_json::from_value(made).expect("a made worker reads");
        tree.agents.push(view);
    }
    loaded
}

#[test]
fn a_frame_of_forty_cards_is_drawn_within_its_budget() {
    let loaded = forty_cards();
    let (go, gone) = mpsc::channel::<()>();
    let (done, drawn) = mpsc::channel();
    let drawer = std::thread::spawn(move || {
        let mut screen = TextScreen::new(200, 50);
        let zone = Zone::utc();
        for () in gone {
            let page = Page::of(&loaded, loaded.at, &zone);
            // Every run open, whether it is live or ended, so that every card is drawn.
            let mut view = View::new();
            for run in &page.runs {
                view.folds.insert(Selected::Run(run.run), true);
            }
            let cards: usize = page.runs.iter().map(|run| run.cards.len()).sum();
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            let frame = screen.draw(&shown).map(|_| screen.last().to_owned());
            if done.send((cards, frame)).is_err() {
                return;
            }
        }
    });
    // The first frame warms what a frame touches the first time, and is not measured.
    go.send(()).expect("the drawer waits");
    let (cards, first) = drawn
        .recv_timeout(UNMEASURED)
        .expect("the first frame is drawn");
    assert_eq!(cards, CARDS, "the page holds forty cards");
    let first = first.expect("a frame of text");
    assert!(
        first.contains("worker-5"),
        "the made cards are drawn:\n{first}"
    );
    let bound = Wait::from_millis(FRAME_BUDGET_MS * TIMES);
    for frame in 1..=3 {
        go.send(()).expect("the drawer waits");
        let (_, drawn_frame) = drawn.recv_timeout(bound).unwrap_or_else(|_| {
            panic!(
                "frame {frame} of {CARDS} cards at 200 x 50 was not drawn within {bound:?}, {TIMES} times its budget of {FRAME_BUDGET_MS} ms"
            )
        });
        drawn_frame.unwrap_or_else(|why| panic!("frame {frame} was not drawn: {why}"));
    }
    drop(go);
    let _ = drawer.join();
}

/// How many cards the page of the live frame holds.
const MANY: usize = 1_000;

/// The columns of the screen of the live frame: there the tree gives the names of [`shared`] the
/// room in which they are the dearest to cut, some thirty columns, as much as they share at
/// their start and at their end.
const MANY_WIDTH: u16 = 95;

/// The name of the worker made `n`th on the page of [`MANY`] cards: 62 characters, of which the
/// first 30 and the last 28 are those of every other, so that no place of the mark within the room
/// of the tree reads apart and every place is weighed against every name.
fn shared(n: usize) -> String {
    format!("reviewer-of-the-payments-team-{n:04}-of-the-refunds-of-the-shops")
}

/// What the drawer of the page of [`MANY`] cards gives the cockpit before a frame.
enum Step {
    /// The first answers, at their time.
    First,
    /// A key that moves the selection.
    Key,
    /// Answers of the same names, this many minutes after the first, as a live frame brings them.
    Live(u64),
}

#[test]
fn a_frame_of_a_thousand_cards_with_long_shared_names_is_drawn_within_the_live_frame() {
    let loaded = made_cards(MANY, shared);
    let (go, gone) = mpsc::channel::<Step>();
    let (done, drawn) = mpsc::channel();
    let drawer = std::thread::spawn(move || {
        let mut screen = TextScreen::new(MANY_WIDTH, 50);
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        let at = loaded.at;
        let later = |minutes: u64| {
            Duration::from_millis(minutes * 60_000)
                .ok()
                .and_then(|step| at.checked_add(step))
                .expect("a time minutes later")
        };
        for step in gone {
            match step {
                Step::First => cockpit.on(Input::Loaded(Box::new(Ok(loaded.clone()))), at),
                Step::Key => cockpit.on(Input::Key(Key::Char('j'), at), at),
                Step::Live(minutes) => {
                    let mut answers = loaded.clone();
                    answers.at = later(minutes);
                    answers.lists.at = later(minutes);
                    cockpit.on(Input::Loaded(Box::new(Ok(answers))), later(minutes))
                }
            };
            let frame = screen
                .draw(&cockpit.shown(&[]))
                .map(|_| screen.last().to_owned());
            let page = cockpit.page().map(|page| {
                let cards: usize = page.runs.iter().map(|run| run.cards.len()).sum();
                (cards, page.cuts.made())
            });
            if done.send((page, frame)).is_err() {
                return;
            }
        }
    });
    // The first frame cuts every column of the page, and is not measured.
    go.send(Step::First).expect("the drawer waits");
    let (page, first) = drawn
        .recv_timeout(UNMEASURED)
        .expect("the first frame is drawn");
    let (cards, made) = page.expect("a page");
    assert_eq!(cards, MANY, "the page holds a thousand cards");
    let first = first.expect("a frame of text");
    assert!(
        first.contains("shops") && !first.contains(&shared(5)),
        "the names of the made cards are cut:\n{first}"
    );
    let bound = Wait::from_millis(RELOAD_GAP_MS);
    for (step, what) in [
        (Step::Key, "a key"),
        (Step::Live(2), "a live frame"),
        (Step::Key, "a second key"),
        (Step::Live(3), "a second live frame"),
    ] {
        go.send(step).expect("the drawer waits");
        let (page, frame) = drawn.recv_timeout(bound).unwrap_or_else(|_| {
            panic!(
                "the frame of {what} on a page of {MANY} cards at {MANY_WIDTH} x 50 was not drawn within {bound:?}, the least time between two live frames"
            )
        });
        frame.unwrap_or_else(|why| panic!("the frame of {what} was not drawn: {why}"));
        assert_eq!(
            page.map(|(_, made)| made),
            Some(made),
            "the frame of {what} costs no new cuts"
        );
    }
    drop(go);
    let _ = drawer.join();
}
