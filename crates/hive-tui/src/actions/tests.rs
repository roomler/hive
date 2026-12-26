//! The keys of steering in the view of the cockpit: which call each makes on which row, the question
//! before it, and the frames that show them.

use std::path::Path;

use hive_api::contract::query::ProjectSet;
use hive_core::time::{Duration, Timestamp};

use super::*;
use crate::cockpit::{Cockpit, Effect, Input, Outcome, SETTLE_MS};
use crate::draw::layout::width_of;
use crate::draw::{self, Screen as _, Shown, TextScreen};
use crate::extend::Extension;
use crate::load::{self, Stale};
use crate::page::sample::{AT, Table};
use crate::view::tests::{agent, block, cards, item, needs, page, run, session};
use crate::view::{Overlay, Step, View};

/// The extensions of the tests: steering alone.
const STEER: [&dyn Extension; 1] = [&Steer];

/// A page with one live run of three cards, and two items of NEEDS YOU: the session 1 on the
/// card 2 of the run, and the session 2, whose tree names no card.
fn steered() -> Page {
    page(
        vec![needs(1, 1, Some(2)), needs(2, 1, None)],
        vec![block(1, true, cards(1, &[0, 1, 1]))],
    )
}

/// The session that the item `n` of NEEDS YOU names, as the page names it.
fn held(page: &Page, n: u8) -> Held {
    page.session_of(&item(n)).expect("the item has a session")
}

/// Presses the keys one after the other, and gives the step of the last.
fn press(view: &mut View, page: &Page, keys: &[Key]) -> Step {
    keys.iter().fold(Step::Nothing, |_, key| {
        view.on_key(*key, page, &[], crate::EXTENSIONS)
    })
}

/// Holds a request against the document of the API: its path is one of a route with this method, it has no
/// parameter that the route does not take, and none that the route needs is missing. The answers of a test come
/// from a table, which gives them to a request that the daemon refuses too.
///
/// # Errors
///
/// What the document does not hold.
pub(crate) fn held_by_the_api(method: &str, target: &str) -> Result<(), String> {
    let document = hive_api::contract::document::document();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let is_param = |part: &str| part.starts_with('{');
    let fits = |route: &str| {
        let (route, path): (Vec<_>, Vec<_>) =
            (route.split('/').collect(), path.split('/').collect());
        route.len() == path.len()
            && (route.iter().zip(&path))
                .all(|(of, is)| of == is || (is_param(of) && !is.is_empty()))
    };
    let routes = document["paths"].as_object().expect("the paths");
    // A path that is written out goes before one with a place for an id.
    let route = (routes.iter())
        .filter(|(route, _)| fits(route))
        .min_by_key(|(route, _)| route.split('/').filter(|part| is_param(part)).count());
    let (name, route) = route.ok_or_else(|| format!("no route has the path {path}"))?;
    let operation = &route[method.to_lowercase()];
    if operation.is_null() {
        return Err(format!("{name} takes no {method}"));
    }
    let listed = [&route["parameters"], &operation["parameters"]];
    let params: Vec<(&str, bool)> = (listed.iter())
        .filter_map(|list| list.as_array())
        .flatten()
        .map(|param| match param["$ref"].as_str() {
            Some(place) => document
                .pointer(place.trim_start_matches('#'))
                .expect("a parameter of the document"),
            None => param,
        })
        .filter(|param| param["in"] == "query")
        .map(|param| {
            let name = param["name"].as_str().expect("a name");
            (name, param["required"] == true)
        })
        .collect();
    let given: Vec<&str> = (query.split('&'))
        .filter(|pair| !pair.is_empty())
        .map(|pair| pair.split('=').next().unwrap_or(pair))
        .collect();
    if let Some(other) = given
        .iter()
        .find(|name| !params.iter().any(|(of, _)| of == *name))
    {
        return Err(format!("{name} does not take {other}"));
    }
    match params
        .iter()
        .find(|(of, needs)| *needs && !given.contains(of))
    {
        Some((of, _)) => Err(format!("{name} needs {of}")),
        None => Ok(()),
    }
}

/// The call, once the document of the API holds it.
pub(crate) fn of_the_api(ask: Ask) -> Ask {
    assert_eq!(
        held_by_the_api(ask.method, &ask.target),
        Ok(()),
        "{}",
        ask.target
    );
    ask
}

#[test]
fn every_request_of_the_terminal_ui_is_one_that_the_api_takes() {
    // The check itself: what the form asked once, a path and a method that are none, and one of each kind that is.
    let refused = "/v1/projects does not take limit";
    assert_eq!(
        held_by_the_api("GET", "/v1/projects?limit=1000"),
        Err(refused.to_owned())
    );
    assert!(
        held_by_the_api("GET", "/v1/none").is_err()
            && held_by_the_api("POST", "/v1/projects").is_err()
    );
    // What the cockpit loads, of all projects and of one.
    let mut targets = Vec::new();
    let one = ProjectSet([crate::page::sample::id_of(911)].into());
    for narrowing in [ProjectSet::default(), one] {
        let mut table = Table::new();
        load::load(&mut table, &narrowing, &Stale::all(), None).expect("the sample loads");
        assert!(table.asked.len() > 5);
        targets.extend(table.asked);
        let after = "a.1".parse().expect("a cursor");
        targets.push(crate::live::target(&narrowing, Some(&after)));
    }
    // A conversation and its stream.
    let (session, agent) = (session(1), agent(1, 1));
    let before = "120.a".parse().expect("a cursor");
    let whose = Whose {
        session,
        agent: Some(agent),
    };
    let params = crate::transcript::pages::params(whose, 100, Some(&before));
    let params: Vec<(&str, &str)> = params
        .iter()
        .map(|(name, of)| (*name, of.as_str()))
        .collect();
    let path = crate::transcript::stream::path(session);
    targets.push(load::target(&path, &params, &ProjectSet::default()));
    targets.push(crate::transcript::stream::target(
        session,
        Some(agent),
        Some(&before),
    ));
    targets.push(rules::panel::DECLARED.to_owned());
    for target in targets {
        assert_eq!(held_by_the_api("GET", &target), Ok(()), "{target}");
    }
    // What the keys of the page send.
    let page = steered();
    for action in [Action::Stop, Action::Pause] {
        of_the_api(ask(action, &self::held(&page, 1)));
    }
    assert_eq!(held_by_the_api("POST", rules::panel::CONFIRM), Ok(()));
    for command in ["answer", "defer"] {
        assert_eq!(
            held_by_the_api("POST", &format!("/v1/inbox/{}/{command}", session)),
            Ok(())
        );
    }
}

#[test]
fn the_cockpit_is_wired_to_steering() {
    // Through the extensions of the cockpit itself, not through a list of this test.
    let page = steered();
    for (key, action) in [('s', Action::Stop), ('z', Action::Pause)] {
        let mut view = View::new();
        assert_eq!(
            press(&mut view, &page, &[Key::Char('i'), Key::Char(key)]),
            Step::Redraw
        );
        assert!(
            matches!(view.overlay, Some(Overlay::Panel(_))),
            "{key} opens its question"
        );
        assert_eq!(
            press(&mut view, &page, &[Key::Enter]),
            Step::Ask(ask(action, &held(&page, 1)))
        );
        assert!(
            !matches!(view.overlay, Some(Overlay::Panel(_))),
            "the question closes as it asks"
        );
    }
}

#[test]
fn every_key_but_enter_closes_the_question_and_does_nothing_else() {
    let page = steered();
    let others = ('!'..='~')
        .map(Key::Char)
        .chain([
            Key::Space,
            Key::Esc,
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Ctrl('u'),
            Key::Ctrl('d'),
        ])
        .collect::<Vec<_>>();
    for asked in ['s', 'z'] {
        for key in &others {
            let mut view = View::new();
            press(&mut view, &page, &[Key::Char('i'), Key::Char(asked)]);
            assert_eq!(
                press(&mut view, &page, &[*key]),
                Step::Redraw,
                "{key:?} sends nothing"
            );
            assert!(
                !matches!(view.overlay, Some(Overlay::Panel(_))),
                "{key:?} closes the question"
            );
        }
    }
}

#[test]
fn a_key_held_down_and_words_typed_into_the_page_send_nothing() {
    let page = steered();
    let typed = |text: &str| text.chars().map(Key::Char).collect::<Vec<_>>();
    for keys in [
        vec![Key::Char('z'); 40],
        vec![Key::Char('s'); 41],
        typed("system"),
        typed("story"),
        typed("sizzles"),
    ] {
        let mut view = View::new();
        view.selected = Some(item(1));
        for key in &keys {
            let step = press(&mut view, &page, &[*key]);
            assert!(!matches!(step, Step::Ask(_)), "{keys:?} at {key:?}");
        }
    }
}

#[test]
fn a_key_acts_on_the_item_that_was_marked_and_on_none_where_that_left() {
    let before = steered();
    let mut view = View::new();
    press(&mut view, &before, &[Key::Char('i')]);
    // A newer item comes in above the marked one.
    let newer = page(
        vec![needs(3, 1, None), needs(1, 1, Some(2)), needs(2, 1, None)],
        vec![block(1, true, cards(1, &[0, 1, 1]))],
    );
    view.keep(&before, &newer);
    assert_eq!(
        press(&mut view, &newer, &[Key::Char('s'), Key::Enter]),
        Step::Ask(ask(Action::Stop, &held(&newer, 1)))
    );
    // The marked one leaves: nothing is marked, in the inbox and on the page.
    let left = page(
        vec![needs(3, 1, None), needs(2, 1, None)],
        vec![block(1, true, cards(1, &[0, 1, 1]))],
    );
    let mut inbox = View::new();
    press(&mut inbox, &before, &[Key::Char('i')]);
    let mut on_page = View::new();
    on_page.selected = Some(item(1));
    for view in [&mut inbox, &mut on_page] {
        view.keep(&before, &left);
        for key in ['s', 'z'] {
            assert_eq!(
                press(view, &left, &[Key::Char(key)]),
                Step::Say(CHOOSE.to_owned())
            );
            assert!(!matches!(view.overlay, Some(Overlay::Panel(_))));
        }
    }
}

#[test]
fn a_card_acts_on_its_live_session_whether_it_waits_or_not() {
    let mut page = steered();
    page.runs[0].cards[2].session = Some(session(1));
    page.runs[0].cards[0].session = Some(session(3));
    page.runs[0].cards[1].session = None;
    for (card, of) in [(2, 1), (0, 3)] {
        let mut view = View::new();
        view.selected = Some(Selected::Card(run(1), agent(1, card)));
        let step = press(&mut view, &page, &[Key::Char('z'), Key::Enter]);
        let Step::Ask(ask) = step else {
            panic!("the card {card} is paused: {step:?}");
        };
        assert_eq!(
            ask.target,
            format!("/v1/sessions/{}/interrupt", session(of)),
            "the card {card}"
        );
    }
    // A card with no live session, and the row of a run, have none, and the key says so.
    for selected in [Selected::Card(run(1), agent(1, 1)), Selected::Run(run(1))] {
        for key in ['s', 'z'] {
            let mut view = View::new();
            view.selected = Some(selected);
            assert_eq!(
                press(&mut view, &page, &[Key::Char(key)]),
                Step::Say(NO_SESSION.to_owned()),
                "{key} on {selected:?}"
            );
            assert!(!matches!(view.overlay, Some(Overlay::Panel(_))));
        }
    }
}

#[test]
fn a_question_tells_two_agents_of_one_name_apart() {
    // Two runs of one name in two projects, each with a card of the same name.
    let mut page = steered();
    page.runs.push(block(2, true, cards(2, &[0])));
    page.runs[0].cards[0].session = Some(session(1));
    page.runs[1].cards[0].session = Some(session(4));
    page.runs[1].row.name = page.runs[0].row.name.clone();
    page.runs[0].row.project = "books".to_owned();
    page.runs[1].row.project = "media/clips".to_owned();
    let of = |n: u8| {
        page.session_of(&Selected::Card(run(n), agent(n, 0)))
            .expect("the card has a session")
    };
    let (one, other) = (of(1), of(2));
    assert_eq!(one.who, other.who, "one name");
    for (target, project) in [(&one, "books"), (&other, "media/clips")] {
        let confirm = Confirm::of(Action::Pause, target.clone());
        let lines = confirm.lines(74).join("\n");
        for part in [
            target.who.as_str(),
            project,
            "run-1",
            &target.session.to_string(),
            "enter  pause it",
        ] {
            assert!(
                lines.contains(part),
                "{part} stands in the question:\n{lines}"
            );
        }
    }
    let named = |held: &Held| ask(Action::Pause, held).what;
    assert_ne!(named(&one), named(&other));
}

#[test]
fn a_question_and_what_became_of_it_name_the_node_where_there_is_more_than_one() {
    let mut held = held(&steered(), 1);
    for (node, said) in [(Some("w2".to_owned()), true), (None, false)] {
        held.node = node;
        let what = ask(Action::Stop, &held).what;
        assert_eq!(what.ends_with(", node w2"), said, "{what}");
        let confirm = Confirm::of(Action::Stop, held.clone());
        let lines = confirm.lines(74);
        assert_eq!(lines.contains(&"node     w2".to_owned()), said, "{lines:?}");
    }
    // A node with no name is named by the end of its id in the command, whose words stand on one line,
    // and by the whole of it in the question.
    held.node = Some("019af463-8f9b-7387-8203-040506070809".to_owned());
    let what = ask(Action::Stop, &held).what;
    assert!(what.ends_with(", node 06070809"), "{what}");
}

#[test]
fn a_question_stands_whole_at_the_least_size_whatever_the_page_holds_below() {
    let mut page = steered();
    let account = page.limits[0].clone();
    page.limits = vec![account; 12];
    let mut view = View::new();
    press(&mut view, &page, &[Key::Char('i'), Key::Char('s')]);
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: &STEER,
    };
    let drawn = draw::text(&shown, 80, 20);
    let held = held(&page, 1);
    for part in [
        held.who.as_str(),
        &held.run_path,
        &held.session.to_string(),
        "node     ",
        "This cannot be undone.",
        "enter  stop it",
    ] {
        assert!(drawn.contains(part), "{part} is in sight:\n{drawn}");
    }
}

#[test]
fn a_key_that_came_too_soon_leaves_the_question_as_one_that_came_later_does() {
    for action in [Action::Stop, Action::Pause] {
        // Enter alone, as often as it came too soon, changes nothing of the question.
        let mut confirm = Confirm::of(action, held(&steered(), 1));
        assert!(!confirm.passed(Key::Enter));
        assert!(matches!(confirm.on_key(Key::Enter), PanelStep::Ask(_)));
        for key in [Key::Char('n'), Key::Char('s'), Key::Down, Key::Other] {
            let mut confirm = Confirm::of(action, held(&steered(), 1));
            assert!(confirm.passed(key), "{key:?} changes what it asks");
            assert!(!confirm.passed(key), "once");
            let lines = confirm.lines(74);
            assert_eq!(lines.last().map(String::as_str), Some(LEFT));
            assert!(!lines.join("\n").contains("enter "), "{lines:?}");
            assert!(matches!(confirm.on_key(Key::Enter), PanelStep::Close));
        }
    }
}

/// The calls of a cockpit over the sample that is handed these keys on its first row, each so long after
/// the one before it, and the last frame.
fn handed(keys: &[(Key, u64)]) -> (Vec<Ask>, String) {
    let mut table = Table::new();
    let (narrowing, stale) = (ProjectSet::default(), Stale::all());
    let loaded = load::load(&mut table, &narrowing, &stale, None).expect("the sample loads");
    let (mut cockpit, _) = Cockpit::new(narrowing);
    let start: Timestamp = AT.parse().expect("a time");
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), start);
    let mut screen = TextScreen::new(80, 40);
    let (mut now, mut calls) = (start, Vec::new());
    for (key, after) in [(Key::Down, 0)].iter().chain(keys) {
        let after = Duration::from_millis(*after).expect("a span");
        now = now.checked_add(after).expect("a time");
        let effects = cockpit.on(Input::Key(*key, now), now);
        if effects.contains(&Effect::Draw) {
            let drawn = screen.draw(&cockpit.shown(&STEER)).expect("a frame");
            cockpit.drawn(now, drawn);
        }
        calls.extend(effects.into_iter().filter_map(|effect| match effect {
            Effect::Ask(ask) => Some(ask),
            _ => None,
        }));
    }
    (calls, screen.last().to_owned())
}

#[test]
fn a_quick_other_key_before_enter_stops_and_pauses_nothing() {
    for (asks, path) in [('s', "/stop"), ('z', "/interrupt")] {
        let asks = (Key::Char(asks), 0);
        let (calls, _) = handed(&[asks, (Key::Enter, SETTLE_MS)]);
        assert!(calls[0].target.ends_with(path), "{calls:?}");
        for other in [
            (Key::Char('n'), 1),
            (Key::Char('n'), SETTLE_MS - 1),
            (Key::Other, 1),
        ] {
            let (calls, last) = handed(&[asks, other]);
            assert!(calls.is_empty() && last.contains(LEFT), "{last}");
            for more in [vec![], vec![(Key::Enter, 1)], vec![(Key::Char('n'), 1)]] {
                let mut keys = vec![asks, other];
                keys.extend(more);
                keys.extend([(Key::Enter, SETTLE_MS), (Key::Enter, SETTLE_MS)]);
                let (calls, last) = handed(&keys);
                assert!(calls.is_empty(), "{keys:?}: {calls:?}");
                assert!(!last.contains(LEFT), "the question closed: {last}");
            }
        }
    }
}

#[test]
fn a_path_wider_than_the_question_keeps_its_run() {
    let mut held = held(&steered(), 1);
    held.run_path = format!("{}/payments", ["a-long-project"; 9].join("/"));
    let confirm = Confirm::of(Action::Stop, held);
    let lines = confirm.lines(74);
    assert!(lines[1].ends_with("/payments"), "{lines:?}");
}

#[test]
fn a_name_wider_than_the_question_goes_on_in_the_next_line() {
    let mut held = held(&steered(), 1);
    held.who = format!("{}-{}", "reviewer".repeat(12), "x".repeat(40));
    let confirm = Confirm::of(Action::Stop, held.clone());
    let lines = confirm.lines(72);
    assert!(
        lines.iter().all(|line| width_of(line) <= 72),
        "nothing is left for the frame to cut: {lines:?}"
    );
    let run = lines
        .iter()
        .position(|line| line.starts_with("run "))
        .expect("the run");
    let name: String = lines[..run].iter().map(|line| &line[9..]).collect();
    assert_eq!(name, held.who, "all of the name stands there");
}

#[test]
fn the_calls_are_commands_of_a_session_with_no_body() {
    let held = held(&steered(), 1);
    let id = held.session;
    for (action, path) in [(Action::Stop, "stop"), (Action::Pause, "interrupt")] {
        let ask = ask(action, &held);
        assert_eq!(ask.method, "POST");
        assert_eq!(ask.target, format!("/v1/sessions/{id}/{path}"));
        assert_eq!(ask.body, Vec::<u8>::new());
        let route = hive_api::contract::routes::ROUTES
            .iter()
            .find(|route| route.method.name() == ask.method && matches(route.path, &ask.target))
            .unwrap_or_else(|| panic!("{} {} is a route of the API", ask.method, ask.target));
        assert!(
            hive_api::contract::launch::COMMANDS.contains(&route.id),
            "{} is a command of a session",
            route.id
        );
        assert!(route.request.is_none(), "{} takes no body", route.id);
        // It is named by its action and the end of the id.
        let what = &ask.what;
        assert!(what.starts_with(action.word()), "{what}");
        let id = id.to_string();
        let end = format!("session {}", &id[id.len() - SHORT..]);
        assert!(what.contains(&end), "{what}");
    }
}

/// Whether `path` fits the path of a route, each `{name}` standing for one segment.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, path): (Vec<&str>, Vec<&str>) =
        (pattern.split('/').collect(), path.split('/').collect());
    pattern.len() == path.len()
        && pattern
            .iter()
            .zip(&path)
            .all(|(want, got)| want.starts_with('{') || want == got)
}

/// The snapshots of this module, from the folder of the crate.
const SNAPSHOTS: &str = "src/actions/snapshots";

/// Holds `drawn` against the snapshot `name`, or writes it where `HIVE_SNAPSHOT=write`.
pub(super) fn snapshot(name: &str, drawn: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(SNAPSHOTS)
        .join(name);
    if std::env::var("HIVE_SNAPSHOT").as_deref() == Ok("write") {
        std::fs::write(&path, drawn).expect("the snapshot is written");
        return;
    }
    let held = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{name}: no snapshot; HIVE_SNAPSHOT=write writes it"))
        .replace("\r\n", "\n");
    assert_eq!(drawn, held, "{name}: HIVE_SNAPSHOT=write writes it again");
}

/// The frame of `view` on `page` with steering, at 80 columns and 30 rows.
fn frame(page: &Page, view: &View) -> String {
    let shown = Shown {
        page: Some(page),
        view,
        trouble: None,
        outcome: None,
        extensions: &STEER,
    };
    draw::text(&shown, 80, 30)
}

#[test]
fn the_frames_of_steering() {
    let page = steered();
    let mut view = View::new();
    view.on_key(Key::Char('i'), &page, &[], &STEER);
    snapshot("inbox.80.txt", &frame(&page, &view));
    view.on_key(Key::Char('s'), &page, &[], &STEER);
    snapshot("stop.80.txt", &frame(&page, &view));
    // The question closes, and the list of the inbox where it still stands.
    view.on_key(Key::Esc, &page, &[], &STEER);
    view.on_key(Key::Esc, &page, &[], &STEER);
    view.on_key(Key::Char('j'), &page, &[], &STEER);
    view.on_key(Key::Char('z'), &page, &[], &STEER);
    snapshot("pause.80.txt", &frame(&page, &view));
}

#[test]
fn a_refusal_stands_whole_at_80_columns() {
    let page = steered();
    let view = View::new();
    let outcome = Outcome {
        what: ask(Action::Pause, &held(&page, 1)).what,
        said: "Refused. Hive may not steer sessions yet: the setting steer is off".to_owned(),
        bad: true,
        more: 0,
    };
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: Some(&outcome),
        extensions: &STEER,
    };
    let drawn = draw::text(&shown, 80, 30);
    assert!(drawn.contains(&outcome.said), "{drawn}");
    snapshot("refused.80.txt", &drawn);
}

#[test]
fn the_key_line_names_the_keys_of_steering() {
    let page = steered();
    let view = View::new();
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: &STEER,
    };
    let wide = draw::text(&shown, 160, 30);
    let line = wide.lines().last().unwrap_or_default();
    assert!(
        line.contains("s stop") && line.contains("z pause") && line.contains("r rules"),
        "the key line: {line}"
    );
    let narrow = frame(&page, &view);
    let line = narrow.lines().last().unwrap_or_default();
    assert!(
        line.contains(" s") && line.contains(" z"),
        "at 80 columns the keys stand: {line}"
    );
}
