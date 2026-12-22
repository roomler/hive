//! The answer to an item and putting it aside: which call each key makes, what the panels say, and
//! that neither the words of an item nor those that the person types move a terminal. What the person
//! had in sight before an answer goes is held by drawn sequences ([`model`]).

mod model;

use hive_api::contract::query::ProjectSet;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};

use super::*;
use crate::actions::Steer;
use crate::cockpit::{Cockpit, Effect, Input, SETTLE_MS};
use crate::draw::layout::{most_width_of, width_of};
use crate::draw::{self, Screen as _, Shown, TextScreen};
use crate::extend::Extension;
use crate::load::{self, Stale};
use crate::page::Number;
use crate::page::needs::MISSING;
use crate::page::sample::{AT, Table};
use crate::term;
use crate::view::tests::{agent, block, cards, needs, page, run, session};
use crate::view::{Overlay, Step, View};

const STEER: [&dyn Extension; 1] = [&Steer];

/// The id of the item of the tests.
const ITEM: &str = "019af463-8f9b-7961-8203-040506070809";

/// The event of the answer in force of an item that has one.
const SEEN: &str = "019af463-8f9b-7970-8203-040506070809";

/// An open question with two options and its words, with the members of `more` in the place of its
/// own.
fn item(more: Value) -> InboxItemView {
    let words = |text: &str| json!({"text": text, "cut": false});
    let body = format!("sha256:{}", "b".repeat(64));
    let option = json!({"text": body, "then": body});
    let mut item = json!({
        "item": ITEM, "number": 7, "kind": {"kind": "question"},
        "question": format!("sha256:{}", "a".repeat(64)), "options": [option, option],
        "recommended": 0, "deadline": null, "raised_at": "2030-01-04T09:56:00.000Z",
        "project": null, "run": null, "agent": null, "session": null, "state": "open",
        "answer": null, "aside_until": null, "blocked": 0, "cold_at": null, "late_costs": null,
        "unpriced": false, "way": {"kind": "session"}, "rule_takes": null,
        "said": {
            "question": words("Keep the retry?"),
            "options": [
                {"text": words("Keep it"), "then": words("Nothing moves.")},
                {"text": words("Drop it"), "then": null},
            ],
            "answer": null,
        },
    });
    for (name, value) in more.as_object().expect("the members are an object") {
        item[name] = value.clone();
    }
    serde_json::from_value(item).expect("an item of the test reads")
}

/// A page whose first row is `item`, raised by the agent of the card 2 of its one run, and whose
/// second is a session that no item names.
fn asked(item: InboxItemView) -> Page {
    let mut row = needs(1, 1, Some(2));
    row.need = Need::Item(item.item);
    row.number = Number(Some(item.number));
    row.item = Some(Box::new(item));
    page(
        vec![row, needs(2, 1, None)],
        vec![block(1, true, cards(1, &[0, 1, 1]))],
    )
}

/// A view with the first row of `page` selected, after these keys, and the step of the last. A
/// frame is drawn after each key, as in the cockpit. No words were sent before.
fn pressed(page: &Page, keys: &[Key]) -> (View, Step) {
    SENT.set(None);
    pressed_next(page, keys)
}

/// [`pressed`], after the words that were sent before.
fn pressed_next(page: &Page, keys: &[Key]) -> (View, Step) {
    let mut view = View::new();
    view.selected = Some(Selected::NeedsYou(page.needs_you[0].need));
    let step = press(&mut view, page, keys, 40);
    (view, step)
}

/// Presses keys, each before a frame of 80 columns and `height` rows. Gives the step of the last.
fn press(view: &mut View, page: &Page, keys: &[Key], height: u16) -> Step {
    let mut step = Step::Nothing;
    for key in keys {
        step = view.on_key(*key, page, &[], &STEER);
        frame(view, page, height);
    }
    step
}

/// The screen of 80 columns and `height` rows.
fn frame(view: &View, page: &Page, height: u16) -> String {
    let shown = Shown {
        page: Some(page),
        view,
        trouble: None,
        outcome: None,
        extensions: &STEER,
    };
    draw::text(&shown, 80, height)
}

/// The path and the body of the call of a step.
fn call(step: Step) -> (String, Value) {
    let Step::Ask(ask) = step else {
        panic!("a call was asked for: {step:?}");
    };
    assert_eq!(ask.method, "POST");
    (
        ask.target,
        serde_json::from_slice(&ask.body).expect("the body is JSON"),
    )
}

/// The keys of a text, and Enter.
fn typed(text: &str) -> Vec<Key> {
    text.chars()
        .map(|letter| match letter {
            ' ' => Key::Space,
            letter => Key::Char(letter),
        })
        .chain([Key::Enter])
        .collect()
}

#[test]
fn the_number_of_an_option_chooses_it_and_enter_answers_with_it_and_with_the_answer_that_was_seen()
{
    let page = asked(item(json!({})));
    let path = format!("/v1/inbox/{ITEM}/answer");
    let (view, step) = pressed(&page, &[Key::Char('a')]);
    assert_eq!(step, Step::Redraw);
    assert!(matches!(view.overlay, Some(Overlay::Panel(_))));
    let (view, step) = pressed(&page, &[Key::Char('a'), Key::Char('2')]);
    assert_eq!(step, Step::Settle, "one key sends nothing");
    assert!(lines(&view, 78).contains("enter answers with option 2"));
    let (view, step) = pressed(&page, &[Key::Char('a'), Key::Char('2'), Key::Enter]);
    assert_eq!(
        call(step),
        (
            path.clone(),
            json!({"choice": 1, "text": null, "seen": null})
        )
    );
    assert!(view.overlay.is_none(), "the panel closes with its call");
    // An option that the item does not have answers nothing, and the panel stays.
    for key in ['0', '3', '9'] {
        let (view, step) = pressed(&page, &[Key::Char('a'), Key::Char(key), Key::Enter]);
        assert_eq!(step, Step::Redraw, "{key}");
        assert!(view.overlay.is_some());
    }
    // Enter alone chooses nothing.
    let (_, step) = pressed(&page, &[Key::Char('a'), Key::Enter]);
    assert_eq!(step, Step::Redraw);
    // An answer of a rule that the person overturns is named as seen.
    let taken = item(json!({
        "state": "taken",
        "answer": {"event": SEEN, "by": {"kind": "rule", "rule": "late-yes"},
            "at": "2030-01-04T09:58:00.000Z", "choice": 0},
    }));
    let keys = [Key::Char('a'), Key::Char('2'), Key::Enter];
    let (_, step) = pressed(&asked(taken), &keys);
    assert_eq!(
        call(step),
        (path, json!({"choice": 1, "text": null, "seen": SEEN}))
    );
}

#[test]
fn a_key_that_the_panel_does_not_name_closes_it_and_a_typed_word_sends_nothing() {
    let page = asked(item(json!({})));
    for opens in ['a', 'd'] {
        for key in ['x', 'n', 'y', 's', 'z', 'q'] {
            let keys = [Key::Char(opens), Key::Char(key)];
            let (view, step) = pressed(&page, &keys);
            assert_eq!(step, Step::Redraw, "{opens} {key}");
            assert!(view.overlay.is_none(), "{opens} {key}");
        }
    }
    for word in ["answer", "aware", "add 2", "stand by"] {
        let mut view = View::new();
        view.selected = Some(Selected::NeedsYou(page.needs_you[0].need));
        for key in typed(word) {
            let step = view.on_key(key, &page, &[], &STEER);
            assert!(!matches!(step, Step::Ask(_)), "{word} at {key:?}");
        }
    }
}

#[test]
fn a_paste_goes_into_the_words_and_nowhere_else() {
    let page = asked(item(json!({})));
    let (mut view, _) = pressed(&page, &[Key::Char('a')]);
    view.on_paste("2\r");
    assert!(
        !lines(&view, 78).contains("option 2"),
        "a paste chooses nothing"
    );
    let mut press = |key: Key| view.on_key(key, &page, &[], &STEER);
    press(Key::Char('w'));
    view.on_paste("keep\r\nit all\n");
    assert!(lines(&view, 78).contains("> keep it all_"));
    let mut press = |key: Key| view.on_key(key, &page, &[], &STEER);
    assert_eq!(press(Key::Enter), Step::Settle);
    // Where the words are asked about once more, a paste is another key: they go back to their field.
    assert_eq!(view.on_paste("and more"), Step::Settle);
    let shown = lines(&view, 78);
    assert!(shown.contains("> keep it all_") && shown.contains(WORDS_BACK));
    let mut press = |key: Key| view.on_key(key, &page, &[], &STEER);
    assert_eq!(press(Key::Enter), Step::Settle);
    assert_eq!(call(press(Key::Enter)).1["text"], json!("keep it all"));
}

/// An Esc and an Enter that arrive in one read are one key of the terminal, Enter with Alt.
#[test]
fn an_esc_and_an_enter_that_the_terminal_gives_as_one_key_do_not_answer() {
    let choice = permission(Some("ls build"), &[Some("allow"), Some("deny")]);
    let read = |held| term::key(&KeyEvent::new(KeyCode::Enter, held)).expect("a key");
    let (one, enter) = (read(KeyModifiers::ALT), read(KeyModifiers::NONE));
    let mut screen = TextScreen::new(80, 40);
    for opens in ['a', 'd'] {
        for after in [1, SETTLE_MS] {
            let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
            let mut cockpit = opened(&choice, &mut screen, &start);
            for (key, ms) in [(one, after), (enter, 5_000), (enter, 9_000)] {
                let now = 1_000 + ms;
                assert!(
                    !hand(&mut cockpit, &mut screen, key, now, now),
                    "{opens} {ms}"
                );
            }
        }
        // Alone it does.
        let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
        let mut cockpit = opened(&choice, &mut screen, &start);
        assert!(hand(&mut cockpit, &mut screen, enter, 5_000, 5_000));
    }
}

/// A terminal may draw a letter past ASCII in two columns, and a panel with a line that such a terminal
/// cuts takes no key. So the field leaves room for that, wherever such a letter stands in the words.
#[test]
fn every_letter_of_the_words_is_taken_and_sent_in_every_alphabet() {
    let question = item(json!({}));
    let text = "the quick brown fox jumps over the lazy dog and then it does so once more today and tomorrow";
    let mut screen = TextScreen::new(80, 40);
    let mut round = |words: &str, pasted: bool| {
        SENT.set(None);
        let mut now = 2_000;
        let start = [(Key::Char('a'), 0), (Key::Char('w'), 1_000)];
        let mut cockpit = opened(&question, &mut screen, &start);
        if pasted {
            cockpit.on(Input::Paste(words.to_owned()), at(now));
            let drawn = screen.draw(&cockpit.shown(&STEER)).expect("a frame");
            assert!(drawn.open, "after a paste of {words}:\n{}", screen.last());
            cockpit.drawn(at(now), drawn);
        }
        let typed = if pasted { "" } else { words };
        let keys = typed.chars().chain(['!']).map(|letter| match letter {
            ' ' => Key::Space,
            letter => Key::Char(letter),
        });
        for key in keys.chain([Key::Ctrl('w'), Key::Char('x')]) {
            now += 1_000;
            let before = screen.last().to_owned();
            assert!(!hand(&mut cockpit, &mut screen, key, now, now));
            assert_ne!(before, screen.last(), "{key:?} is not taken in {words}");
        }
        assert!(!hand(
            &mut cockpit,
            &mut screen,
            Key::Enter,
            now + 1_000,
            now + 1_000
        ));
        let call = sent(
            &mut cockpit,
            &mut screen,
            Key::Enter,
            now + 2_000,
            now + 2_000,
        );
        let (kept, _) = words.rsplit_once(' ').expect("more than a word");
        let call =
            call.unwrap_or_else(|| panic!("{words} is sent, pasted {pasted}:\n{}", screen.last()));
        assert_eq!(call["text"], json!(format!("{kept} x")));
    };
    let cyrillic = "\u{43d}\u{435} \u{433}\u{43e} \u{431}\u{440}\u{438}\u{448}\u{438} ".repeat(8);
    let accent = text.replace("more", "\u{e9}");
    for words in [text, &accent, cyrillic.trim_end()] {
        round(words, false);
        round(words, true);
    }
    // One such letter at each place, so also just before the part that the field shows.
    for (place, _) in text.char_indices().filter(|(_, letter)| *letter != ' ') {
        let mut words = text.to_owned();
        words.replace_range(place..=place, "\u{e9}");
        round(&words, true);
    }
}

#[test]
fn a_title_that_a_terminal_may_cut_stands_whole_in_the_lines() {
    let mut page = asked(item(json!({})));
    page.needs_you[0].who = "reviewer".to_owned();
    page.needs_you[0].on = None;
    page.needs_you[0].run_path = "\u{436}".repeat(40);
    for opens in [answer as fn(&Selected, &Page) -> Reply, aside] {
        let panel = panel_of(&page, opens);
        let title = panel.title();
        assert!(title.contains(&page.needs_you[0].run_path), "{title}");
        let (least, most) = (width_of(&title), most_width_of(&title));
        assert!(least <= 68 && most > 70, "{title}: {least} to {most}");
        let whole = panel.lines(70).concat();
        assert!(whole.contains(&page.needs_you[0].run_path), "{whole}");
    }
}

#[test]
fn a_paste_after_a_choice_takes_it_back_and_answers_nothing() {
    let choice = permission(Some("ls build"), &[Some("allow"), Some("deny")]);
    let mut screen = TextScreen::new(80, 40);
    for opens in ['a', 'd'] {
        // Each Enter has a cockpit of its own, since an Enter that came too soon could take the choice
        // back in the place of the paste.
        for (after, enter) in [
            (1, 1),
            (1, 1 + SETTLE_MS),
            (SETTLE_MS, 1),
            (SETTLE_MS, 1 + SETTLE_MS),
        ] {
            let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
            let mut cockpit = opened(&choice, &mut screen, &start);
            let now = 1_000 + after;
            let effects = cockpit.on(Input::Paste("2\r".to_owned()), at(now));
            assert_eq!(effects, [Effect::Draw]);
            let drawn = screen.draw(&cockpit.shown(&STEER)).expect("a frame");
            cockpit.drawn(at(now), drawn);
            assert!(screen.last().contains(TAKEN_BACK), "{}", screen.last());
            let later = now + enter;
            assert!(!hand(&mut cockpit, &mut screen, Key::Enter, later, later));
        }
    }
}

/// A permission with this question and these options, each `None` where the server does not hold it.
fn permission(question: Option<&str>, options: &[Option<&str>]) -> InboxItemView {
    let words = |text: &str| json!({"text": text, "cut": false});
    let body = format!("sha256:{}", "b".repeat(64));
    let said: Vec<Value> = options
        .iter()
        .map(|text| json!({"text": text.map(words), "then": words("What follows.")}))
        .collect();
    item(json!({
        "kind": {"kind": "permission", "request": SEEN}, "recommended": null,
        "options": vec![json!({"text": body, "then": body}); options.len()],
        "said": {"question": question.map(words), "options": said, "answer": null},
    }))
}

#[test]
fn a_permission_whose_words_are_missing_or_cut_offers_its_refusal_alone_wherever_it_stands() {
    let of = |item: &InboxItemView| {
        let offer = Offer::of(item);
        (offer.numbers, offer.words)
    };
    let (allow, deny) = (Some("allow"), Some("deny"));
    let held = Some("rm -r build");
    // Words alone grant nothing, so a permission takes none.
    assert_eq!(of(&permission(held, &[allow, deny])), (vec![1, 2], false));
    assert_eq!(of(&permission(None, &[allow, deny])), (vec![2], false));
    assert_eq!(of(&permission(held, &[None, deny])), (vec![2], false));
    // Where its words are missing the refusal is the last option, as Hive raises it, and no place is
    // a yes.
    for (options, numbers, said) in [
        (&[allow, None][..], vec![2], BY_PLACE),
        (&[None, None], vec![2], BY_PLACE),
        (&[None], vec![1], BY_PLACE),
        (&[deny, None], vec![1], REFUSAL_ALONE),
        (&[allow, deny, None], vec![2], REFUSAL_ALONE),
        (&[allow, None, None], vec![], NO_REFUSAL),
        (&[None, allow], vec![], NO_REFUSAL),
        (&[Some("allow always"), None], vec![], NO_REFUSAL),
    ] {
        let offer = Offer::of(&permission(held, options));
        assert_eq!(offer.numbers, numbers, "{options:?}");
        let why = offer.withheld.expect("it says why");
        assert!(why.ends_with(said), "{options:?}: {why}");
    }
    assert_eq!(of(&permission(held, &[deny])), (vec![1], false));
    let mut unsaid = permission(held, &[allow, deny]);
    unsaid.said = None;
    assert_eq!(of(&unsaid), (vec![2], false));
    assert_eq!(of(&item(json!({"said": null}))), (vec![1, 2], true));

    // What follows an option belongs to what is allowed.
    for place in 0..2 {
        let mut shown = serde_json::to_value(permission(held, &[allow, deny])).expect("an item");
        shown["said"]["options"][place]["then"] = Value::Null;
        let shown = serde_json::from_value(shown).expect("an item");
        assert_eq!(of(&shown), (vec![2], false), "{place}");
    }

    // A cut of the question, of an option or of what follows it is as good as missing.
    for path in [
        "/question",
        "/options/0/text",
        "/options/0/then",
        "/options/1/then",
    ] {
        let mut shown = serde_json::to_value(permission(held, &[allow, deny])).expect("an item");
        shown["said"].pointer_mut(path).expect("a text")["cut"] = json!(true);
        let shown = serde_json::from_value(shown).expect("an item");
        assert_eq!(of(&shown), (vec![2], false), "{path}");
        assert_eq!(Offer::of(&shown).refusal, Some(2), "{path}");
    }
    // The start of a text is no whole word: of a refusal nobody knows that it refuses, and an option
    // that is cut is not known to be another one.
    for (options, cut, numbers) in [
        (["allow", "deny"], 1, vec![]),
        (["allow and", "deny"], 0, vec![2]),
    ] {
        let mut shown = permission(held, &options.map(Some));
        let said = shown.said.as_mut().expect("the words");
        said.options[cut].text.as_mut().expect("a text").cut = true;
        assert!(!is_odd(&shown), "{options:?}");
        assert_eq!(of(&shown), (numbers, false), "{options:?}");
    }
    // One that Hive raised with its refusal alone says why it has no yes.
    let alone = Offer::of(&permission(held, &[deny]));
    assert_eq!(alone.withheld.as_deref(), Some(REFUSAL_ALONE));
    assert_eq!(Offer::of(&permission(held, &[allow, deny])).withheld, None);
    // A question of another kind is answered all the same, with the cut said.
    let cut = json!({"question": {"text": "Keep", "cut": true}, "options": [], "answer": null});
    assert_eq!(of(&item(json!({"said": cut}))), (vec![1, 2], true));

    let page = asked(permission(None, &[allow, deny]));
    let (view, _) = pressed(&page, &[Key::Char('a')]);
    let said = lines(&view, 200);
    let at = |part: &str| said.find(part).unwrap_or_else(|| panic!("{part}: {said}"));
    assert!(at(MISSING) < at(REFUSAL_ALONE) && at(REFUSAL_ALONE) < at("2 chooses  j k"));
    // The yes is not offered, in no way: neither by its number nor in words.
    let (_, step) = pressed(&page, &[Key::Char('a'), Key::Char('1'), Key::Enter]);
    assert_eq!(step, Step::Redraw);
    let (view, step) = pressed(&page, &[Key::Char('a'), Key::Char('w')]);
    assert_eq!(step, Step::Redraw);
    assert!(view.overlay.is_none(), "w is no key of this panel");
    let (_, step) = pressed(&page, &[Key::Char('a'), Key::Char('2'), Key::Enter]);
    assert_eq!(call(step).1["choice"], json!(1));
}

#[test]
fn a_number_alone_is_not_sent_as_words_where_the_item_offers_options() {
    let page = asked(item(json!({})));
    let keys = |text: &str| {
        let mut keys = vec![Key::Char('a'), Key::Char('w')];
        keys.extend(text.chars().map(|letter| match letter {
            ' ' => Key::Space,
            letter => Key::Char(letter),
        }));
        keys.extend([Key::Enter, Key::Enter]);
        keys
    };
    for text in ["2", " 14 "] {
        let (view, step) = pressed(&page, &keys(text));
        assert_eq!(step, Step::Redraw, "{text:?} is sent");
        assert!(lines(&view, 200).contains(A_NUMBER), "{text:?}");
    }
    let (_, step) = pressed(&page, &keys("2 days"));
    assert_eq!(call(step).1["text"], json!("2 days"));
    // An item with no options may ask for a number.
    let said =
        json!({"question": {"text": "How many?", "cut": false}, "options": [], "answer": null});
    let page = asked(item(
        json!({"options": [], "recommended": null, "said": said}),
    ));
    let (_, step) = pressed(&page, &keys("2"));
    assert_eq!(call(step).1["text"], json!("2"));
}

/// A question or a command whose words fill more rows than a window has.
fn long() -> String {
    let lines: Vec<String> = (1..=30).map(|line| format!("echo {line}")).collect();
    format!("{}\nrm -r build", lines.join("\n"))
}

#[test]
fn no_answer_but_a_refusal_is_taken_before_every_line_of_the_words_was_in_sight() {
    let (allow, deny) = (Some("allow"), Some("deny"));
    let page = asked(permission(Some(&long()), &[allow, deny]));
    let open = || {
        let mut view = View::new();
        view.selected = Some(Selected::NeedsYou(page.needs_you[0].need));
        press(&mut view, &page, &[Key::Char('a')], 30);
        view
    };
    let (one, two, down) = (Key::Char('1'), Key::Char('2'), Key::Char('j'));
    let mut view = open();
    let screen = frame(&view, &page, 30);
    assert!(!screen.contains("rm -r build") && screen.contains(" more"));
    let step = press(&mut view, &page, &[one, Key::Enter], 30);
    assert_eq!(step, Step::Redraw, "its end was not in sight");
    assert!(frame(&view, &page, 30).contains(READ_ON));
    // The refusal is taken at once.
    let step = press(&mut open(), &page, &[two, Key::Enter], 30);
    assert_eq!(call(step).1["choice"], json!(1));
    // The choice stays while the words move, and is sent once their last line was in sight.
    let mut at = 0;
    while !frame(&view, &page, 30).contains("What follows.") || at < 40 {
        press(&mut view, &page, &[down], 30);
        at += 1;
        assert!(at < 100, "the last line comes into sight");
    }
    let up = [Key::Char('k'); 60];
    press(&mut view, &page, &up, 30);
    // Another size begins again.
    let mut other = open();
    press(&mut other, &page, &[down; 40], 30);
    press(&mut other, &page, &up, 30);
    frame(&other, &page, 29);
    let step = press(&mut other, &page, &[one, Key::Enter], 29);
    assert_eq!(
        step,
        Step::Redraw,
        "the lines stand elsewhere at another size"
    );
    assert_eq!(
        call(press(&mut view, &page, &[Key::Enter], 30)).1["choice"],
        json!(0)
    );

    // The person's own words wait as well, and the arrows move the item under them.
    let words = json!({"text": long(), "cut": false});
    let said = json!({"question": words, "options": [], "answer": null});
    let page = asked(item(
        json!({"options": [], "recommended": null, "said": said}),
    ));
    let mut view = View::new();
    view.selected = Some(Selected::NeedsYou(page.needs_you[0].need));
    press(&mut view, &page, &[Key::Char('a')], 30);
    let words = [Key::Char('w'), Key::Char('y'), Key::Enter, Key::Enter];
    let step = press(&mut view, &page, &words, 30);
    assert_eq!(step, Step::Redraw);
    assert!(frame(&view, &page, 30).contains("the arrow down goes on"));
    assert!(
        !frame(&view, &page, 30).contains("j or down"),
        "j is a letter here"
    );
    press(&mut view, &page, &[Key::Down; 40], 30);
    let step = press(&mut view, &page, &[Key::Enter, Key::Enter], 30);
    assert_eq!(call(step).1["text"], json!("y"));
}

/// A cockpit over the sample with this item alone in its inbox, whose panel is open with its first
/// option chosen.
fn answering(item: &InboxItemView, screen: &mut TextScreen) -> Cockpit {
    let cockpit = opened(
        item,
        screen,
        &[(Key::Char('a'), 0), (Key::Char('1'), 1_000)],
    );
    assert!(screen.last().contains("option 1"), "{}", screen.last());
    cockpit
}

/// A cockpit over the sample with this item alone in its inbox, after these keys on it at their times.
fn opened(item: &InboxItemView, screen: &mut TextScreen, keys: &[(Key, u64)]) -> Cockpit {
    let mut table = Table::new();
    let answers = &mut table.answers;
    let installation = answers.get_mut("/v1/installation").expect("its answer");
    installation["serves"] = json!(["inbox"]);
    let page =
        json!({"cursor": "m1.ab.7", "at": AT, "narrowed": null, "items": [item], "next": null});
    answers.insert("/v1/inbox".to_owned(), page);
    let (narrowing, stale) = (ProjectSet::default(), Stale::all());
    let loaded = load::load(&mut table, &narrowing, &stale, None).expect("the sample loads");
    let inbox = load::inbox(&mut table, &narrowing, &stale, &loaded).expect("it is asked");
    let (mut cockpit, _) = Cockpit::new(narrowing);
    cockpit.on(Input::Inbox(Box::new(inbox)), at(0));
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), at(0));
    for (key, ms) in [(Key::Down, 0)].iter().chain(keys) {
        hand(&mut cockpit, screen, *key, *ms, *ms);
    }
    cockpit
}

/// The time `ms` after that of the sample.
fn at(ms: u64) -> Timestamp {
    let start: Timestamp = AT.parse().expect("a time");
    (start.checked_add(Duration::from_millis(ms).expect("a span"))).expect("a time")
}

/// Gives the cockpit a key that was read at `read`, at `now`, and draws the frame that it asks for.
/// Gives whether the key called the API.
fn hand(cockpit: &mut Cockpit, screen: &mut TextScreen, key: Key, read: u64, now: u64) -> bool {
    sent(cockpit, screen, key, read, now).is_some()
}

/// [`hand`], with the body of the call.
fn sent(
    cockpit: &mut Cockpit,
    screen: &mut TextScreen,
    key: Key,
    read: u64,
    now: u64,
) -> Option<Value> {
    let effects = cockpit.on(Input::Key(key, at(read)), at(now));
    if effects.contains(&Effect::Draw) {
        let drawn = screen.draw(&cockpit.shown(&STEER)).expect("a frame");
        cockpit.drawn(at(now), drawn);
    }
    effects.iter().find_map(|effect| match effect {
        Effect::Ask(ask) => Some(serde_json::from_slice(&ask.body).expect("the body is JSON")),
        _ => None,
    })
}

#[test]
fn what_is_sent_is_what_the_last_key_chose_however_soon_it_came() {
    let item = permission(Some("ls build"), &[Some("allow"), Some("deny")]);
    let keys = ['1', '2', 'j'].map(Key::Char).into_iter();
    let keys: Vec<(Key, u64)> = keys
        .chain([Key::Other, Key::Enter])
        .flat_map(|key| [(key, 1), (key, SETTLE_MS)])
        .collect();
    let mut screen = TextScreen::new(80, 40);
    // Of putting aside, `j` moves nothing: it leaves the item as every other key does.
    for (opens, moves, all) in [
        ('a', Some(Key::Char('j')), vec![json!(0), json!(1)]),
        ('d', None, vec![json!(30), json!(120)]),
    ] {
        let mut came = Vec::new();
        for at_first in 0..keys.len().pow(3) {
            let given =
                [1, keys.len(), keys.len().pow(2)].map(|by| keys[at_first / by % keys.len()]);
            let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
            let mut cockpit = opened(&item, &mut screen, &start);
            let (mut now, mut last) = (1_000, Key::Char('1'));
            for (key, gap) in given {
                now += gap;
                if key != Key::Enter && Some(key) != moves {
                    last = key;
                }
                if let Some(body) = sent(&mut cockpit, &mut screen, key, now, now) {
                    let place = [Key::Char('1'), Key::Char('2')]
                        .iter()
                        .position(|key| *key == last);
                    let place = place.unwrap_or_else(|| panic!("{opens} {given:?} sent {body}"));
                    let is = if opens == 'a' {
                        body["choice"].clone()
                    } else {
                        let until: Timestamp = body["until"]
                            .as_str()
                            .and_then(|at| at.parse().ok())
                            .expect("a time");
                        json!(until.since(at(0)).expect("a span").as_millis() / 60_000)
                    };
                    assert_eq!(is, all[place], "{opens} {given:?}");
                    came.push(is);
                    break;
                }
            }
        }
        for one in &all {
            assert!(
                came.contains(one),
                "{opens}: {one} was sent by some of them"
            );
        }
    }
}

#[test]
fn a_correction_that_came_too_soon_takes_the_choice_back_and_the_panel_says_so() {
    let mut screen = TextScreen::new(80, 40);
    let settled = 1_000 + 2 * SETTLE_MS;
    let choice = permission(Some("ls build"), &[Some("allow"), Some("deny")]);
    for (opens, key, takes) in [
        ('a', Key::Char('2'), true),
        ('a', Key::Char('w'), true),
        ('a', Key::Other, true),
        ('a', Key::Char('j'), false),
        ('a', Key::Down, false),
        ('a', Key::Enter, false),
        ('d', Key::Char('2'), true),
        ('d', Key::Char('j'), true),
        ('d', Key::Other, true),
        ('d', Key::Enter, false),
    ] {
        let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
        let mut cockpit = opened(&choice, &mut screen, &start);
        let soon = 1_000 + SETTLE_MS - 1;
        assert!(!hand(&mut cockpit, &mut screen, key, soon, soon));
        assert_eq!(
            screen.last().contains(TAKEN_BACK),
            takes,
            "{opens} {key:?}: {}",
            screen.last()
        );
        // The keys rest anew from there, and Enter then sends what stands still.
        assert!(!hand(
            &mut cockpit,
            &mut screen,
            Key::Enter,
            settled - 2,
            settled - 2
        ));
        let later = settled - 2 + SETTLE_MS;
        assert_eq!(
            hand(&mut cockpit, &mut screen, Key::Enter, later, later),
            !takes,
            "{opens} {key:?}"
        );
    }

    // The person's own words stand in their field again, and go once they are confirmed anew. A letter
    // that is typed while the keys rest is one of the words.
    let words = [
        (Key::Char('a'), 0),
        (Key::Char('w'), 1_000),
        (Key::Char('n'), 1_001),
        (Key::Char('o'), 1_002),
        (Key::Enter, 1_003),
    ];
    let mut cockpit = opened(&item(json!({})), &mut screen, &words);
    assert!(
        screen.last().contains("enter sends these words"),
        "{}",
        screen.last()
    );
    hand(&mut cockpit, &mut screen, Key::Char('t'), 1_004, 1_004);
    assert!(screen.last().contains("> no_") && screen.last().contains(WORDS_BACK));
    hand(&mut cockpit, &mut screen, Key::Char('t'), 1_005, 1_005);
    assert!(screen.last().contains("> not_"), "{}", screen.last());
    assert!(!hand(&mut cockpit, &mut screen, Key::Enter, 5_000, 5_000));
    let body = sent(&mut cockpit, &mut screen, Key::Enter, 9_000, 9_000);
    assert_eq!(body.expect("it is sent")["text"], json!("not"));

    // `j` and `k` move nothing there, so each takes the question back as every other key does, and a key
    // that has no name too. The words stand as they were.
    for key in [Key::Char('j'), Key::Char('k'), Key::Other] {
        // The words that were sent above would stand in the field again.
        SENT.set(None);
        let mut cockpit = opened(&item(json!({})), &mut screen, &words);
        assert!(!hand(&mut cockpit, &mut screen, key, 1_004, 1_004));
        assert!(screen.last().contains("> no_") && screen.last().contains(WORDS_BACK));
        assert!(
            !hand(&mut cockpit, &mut screen, Key::Enter, 5_000, 5_000),
            "{key:?}"
        );
    }
}

#[test]
fn an_answer_that_was_typed_ahead_of_the_last_line_of_the_words_is_not_sent() {
    let item = permission(Some(&long()), &[Some("allow"), Some("deny")]);
    // Enter is read with the keys before it, or so long after the frame of the last line.
    for (rests, answers) in [
        (None, false),
        (Some(0), false),
        (Some(SETTLE_MS - 1), false),
        (Some(SETTLE_MS), true),
    ] {
        let mut screen = TextScreen::new(80, 30);
        let mut cockpit = answering(&item, &mut screen);
        let last = |screen: &TextScreen| screen.last().matches("What follows.").count() == 2;
        assert!(!last(&screen), "{}", screen.last());
        // Fifty keys were read at once, and each has its frame.
        let mut came = None;
        for n in 1..=50 {
            let now = 2_000 + n * 10;
            assert!(!hand(&mut cockpit, &mut screen, Key::Char('j'), 2_000, now));
            if came.is_none() && last(&screen) {
                came = Some(now);
            }
        }
        let came = came.expect("the last line came into sight");
        assert!(came > 2_010, "the first key showed it");
        let read = rests.map_or(2_000, |rest| came + rest);
        let sent = hand(&mut cockpit, &mut screen, Key::Enter, read, read.max(2_600));
        assert_eq!(sent, answers, "{rests:?}: {}", screen.last());
    }
}

#[test]
fn a_line_that_the_words_moved_past_out_of_sight_was_not_read() {
    let page = asked(item(json!({})));
    let Reply::Open(panel) = answer(&Selected::NeedsYou(page.needs_you[0].need), &page) else {
        panic!("the panel opens");
    };
    let mut panel = panel;
    // A frame with no room for a line of the words, while they move to their end.
    let sight = |shown| Sight {
        width: 76,
        rows: 20,
        shown,
    };
    assert!(!panel.drawn(sight(2)));
    for _ in 0..20 {
        panel.on_key(Key::Down);
        assert!(!panel.drawn(sight(2)));
    }
    assert!(!panel.drawn(sight(20)));
    panel.on_key(Key::Char('1'));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Stay));
    for _ in 0..20 {
        panel.on_key(Key::Up);
    }
    assert!(panel.drawn(sight(20)), "it completes the words");
    assert!(!panel.drawn(sight(20)), "they were read before");
    // Another size begins the reading again.
    let wider = Sight {
        width: 77,
        ..sight(20)
    };
    assert!(panel.drawn(wider));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)));
}

#[test]
fn a_correction_in_a_window_that_does_not_show_the_question_takes_the_choice_back() {
    let choice = permission(Some("ls build"), &[Some("allow"), Some("deny")]);
    for opens in ['a', 'd'] {
        for (key, takes) in [
            (Some(Key::Char('2')), true),
            (Some(Key::Enter), false),
            (None, false),
        ] {
            let mut screen = TextScreen::new(80, 40);
            let start = [(Key::Char(opens), 0), (Key::Char('1'), 1_000)];
            let mut cockpit = opened(&choice, &mut screen, &start);
            // The window becomes too small for the page, the key comes, and the window is large again.
            // Nothing of the question is in sight between, however long it takes.
            let mut sized = |cockpit: &mut Cockpit, rows: u16, now: u64| {
                cockpit.on(
                    Input::Resize {
                        width: 80,
                        height: rows,
                    },
                    at(now),
                );
                screen = TextScreen::new(80, rows);
                let drawn = screen.draw(&cockpit.shown(&STEER)).expect("a frame");
                cockpit.drawn(at(now), drawn);
                screen.last().to_owned()
            };
            let small = sized(&mut cockpit, 8, 10_000);
            assert!(!small.contains("option 1"), "{small}");
            let mut low = TextScreen::new(80, 8);
            if let Some(key) = key {
                assert!(!hand(&mut cockpit, &mut low, key, 20_000, 20_000));
            }
            let large = sized(&mut cockpit, 40, 30_000);
            assert_eq!(
                large.contains(TAKEN_BACK),
                takes,
                "{opens} {key:?}: {large}"
            );
            let sent = hand(&mut cockpit, &mut screen, Key::Enter, 40_000, 40_000);
            assert_eq!(sent, !takes, "{opens} {key:?}");
        }
    }
}

#[test]
fn an_enter_that_the_panel_did_not_ask_for_asks_first_though_the_words_came_whole_since() {
    let page = asked(item(json!({})));
    let mut panel = panel_of(&page, answer);
    panel.drawn(Sight { shown: 3, ..ALL });
    panel.on_key(Key::Char('1'));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Stay));
    assert!(panel.lines(200).join("\n").contains(READ_ON));
    // The window had grown, which the frame after that key found.
    assert!(panel.drawn(ALL));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Settle));
    assert!(
        panel
            .lines(200)
            .join("\n")
            .contains("enter answers with option 1  ")
    );
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)));
}

/// The panel that the key opens on the item of `page`.
fn panel_of(page: &Page, opens: fn(&Selected, &Page) -> Reply) -> Box<dyn Panel> {
    match opens(&Selected::NeedsYou(page.needs_you[0].need), page) {
        Reply::Open(panel) => panel,
        _ => panic!("the panel opens"),
    }
}

/// A frame that shows every line of a panel.
const ALL: Sight = Sight {
    width: 70,
    rows: 200,
    shown: 200,
};

#[test]
fn an_item_that_no_longer_waits_as_its_panel_opens_says_so_and_offers_nothing() {
    let answer = json!({"event": SEEN, "by": {"kind": "person", "person": SEEN},
        "at": "2030-01-04T09:58:00.000Z", "choice": 0});
    let opens: [fn(&Selected, &Page) -> Reply; 2] = [super::answer, aside];
    for opens in opens {
        for (state, says) in [
            ("answered", "This item was answered"),
            ("expired", "This item has expired"),
            ("withdrawn", "This item was withdrawn"),
            ("on_hold", "in a state that this build does not know"),
        ] {
            let page = asked(item(json!({"state": state, "answer": answer})));
            let mut panel = panel_of(&page, opens);
            panel.drawn(ALL);
            for key in [Key::Char('1'), Key::Char('w'), Key::Enter, Key::Enter] {
                assert!(matches!(panel.on_key(key), PanelStep::Stay), "{state}");
            }
            let said = panel.lines(200).join("\n");
            assert!(said.contains(says) && said.contains(CLOSES), "{said}");
            assert!(!said.contains("chooses"), "{said}");
        }
    }
}

#[test]
fn an_item_that_was_answered_or_left_while_it_is_open_says_so_and_takes_no_answer() {
    let page = asked(item(json!({})));
    let mut left = page.clone();
    left.needs_you.remove(0);
    let by_rule = json!({"event": SEEN, "by": {"kind": "rule", "rule": "late-yes"},
        "at": "2030-01-04T09:58:00.000Z", "choice": 0});
    let taken = asked(item(json!({"state": "taken", "answer": by_rule})));
    let mut unread = left.clone();
    unread.inbox_unread = true;
    let mut more = left.clone();
    more.more.needs_you = true;
    let opens: [fn(&Selected, &Page) -> Reply; 2] = [answer, aside];
    for opens in opens {
        for (now, says) in [
            (&left, Some(GONE)),
            (&taken, Some(ANSWERED)),
            (&unread, None),
            (&more, None),
            (&page, None),
        ] {
            let mut panel = panel_of(&page, opens);
            panel.on_key(Key::Char('1'));
            panel.drawn(ALL);
            assert!(!panel.hears(now), "it asks nothing else");
            panel.drawn(ALL);
            let said = panel.lines(200).join("\n");
            assert_eq!(
                says.is_some_and(|says| said.contains(says)),
                says.is_some(),
                "{said}"
            );
            let asks = matches!(panel.on_key(Key::Enter), PanelStep::Ask(_));
            assert_eq!(asks, says.is_none(), "{said}");
        }
    }

    // What became of it is said by its state.
    let by_person = json!({"event": SEEN, "by": {"kind": "person", "person": SEEN},
        "at": "2030-01-04T09:58:00.000Z", "choice": 0});
    let mut unread_item = page.clone();
    unread_item.needs_you[0].item = None;
    for opens in opens {
        for (before, now, says) in [
            (
                &page,
                asked(item(json!({"state": "answered", "answer": by_person}))),
                "This item was answered, and",
            ),
            (
                &page,
                asked(item(json!({"state": "expired"}))),
                "This item has expired",
            ),
            (
                &page,
                asked(item(json!({"state": "withdrawn"}))),
                "This item was withdrawn",
            ),
            (
                &page,
                asked(item(json!({"state": "on_hold"}))),
                "in a state that this build does not know",
            ),
            (&page, unread_item.clone(), UNREAD),
            (&taken, page.clone(), CHANGED),
        ] {
            let mut panel = panel_of(before, opens);
            panel.on_key(Key::Char('1'));
            panel.drawn(ALL);
            panel.hears(&now);
            let said = panel.lines(200).join("\n");
            assert!(said.contains(says), "{says}: {said}");
            assert!(
                matches!(panel.on_key(Key::Enter), PanelStep::Stay),
                "{says}"
            );
        }
    }

    // The words that the person typed stand there still, and no key loses them.
    let mut panel = panel_of(&page, answer);
    for key in [Key::Char('w'), Key::Char('n'), Key::Char('o')] {
        panel.on_key(key);
    }
    panel.hears(&unread);
    panel.on_key(Key::Char('t'));
    assert!(
        panel.lines(70).contains(&"> not_".to_owned()),
        "a failed read loses no word"
    );
    panel.hears(&left);
    assert!(matches!(panel.on_key(Key::Char('e')), PanelStep::Stay));
    assert!(panel.lines(70).contains(&"> not_".to_owned()));
}

#[test]
fn other_words_of_an_item_are_another_question() {
    let (allow, deny) = (Some("allow"), Some("deny"));
    let page = asked(permission(Some("ls build"), &[allow, deny]));
    let mut panel = panel_of(&page, answer);
    panel.drawn(ALL);
    panel.on_key(Key::Char('1'));
    // A page that says the same of the item leaves the choice.
    assert!(!panel.hears(&page));
    let other = asked(permission(Some("rm -r build"), &[allow, deny]));
    assert!(panel.hears(&other), "the keys rest again");
    assert!(panel.lines(70).join("\n").contains("rm -r build"));
    panel.drawn(ALL);
    assert!(
        !matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)),
        "nothing is chosen of it"
    );
    let third = asked(permission(Some("rm -r dist"), &[allow, deny]));
    assert!(panel.hears(&third));
    panel.on_key(Key::Char('1'));
    assert!(
        !matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)),
        "nor was it read"
    );
    panel.drawn(ALL);
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Settle));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)));
    // What cannot be shown whole any more is allowed no more.
    let cut = asked(permission(None, &[allow, deny]));
    assert!(panel.hears(&cut));
    panel.drawn(ALL);
    panel.on_key(Key::Char('1'));
    assert!(!matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)));
}

#[test]
fn other_words_of_an_item_take_back_the_question_about_the_words_of_the_person() {
    let page = asked(item(json!({})));
    let mut panel = panel_of(&page, answer);
    panel.drawn(ALL);
    for key in [Key::Char('w'), Key::Char('n'), Key::Char('o')] {
        panel.on_key(key);
    }
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Settle));
    let mut other = page.clone();
    if let Some(item) = other.needs_you[0].item.as_mut() {
        item.said = item.said.take().map(|mut said| {
            said.question = Some(Words::of("Shall it all go?"));
            said
        });
    }
    assert!(panel.hears(&other), "it asks something else");
    panel.drawn(ALL);
    let said = panel.lines(200).join("\n");
    assert!(
        said.contains("> no_") && said.contains("enter is done"),
        "{said}"
    );
    // The words answer the new question once the person confirmed them for it.
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Settle));
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Ask(_)));
}

#[test]
fn another_answer_in_force_ends_the_panel_though_the_state_of_the_item_is_the_same() {
    let by_rule = |event: &str| {
        let answer = json!({"event": event, "by": {"kind": "rule", "rule": "late-yes"},
            "at": "2030-01-04T09:58:00.000Z", "choice": 0});
        asked(item(json!({"state": "taken", "answer": answer})))
    };
    let opens: [fn(&Selected, &Page) -> Reply; 2] = [answer, aside];
    for opens in opens {
        for (event, ends) in [(SEEN, false), (ITEM, true)] {
            let mut panel = panel_of(&by_rule(SEEN), opens);
            panel.drawn(ALL);
            panel.on_key(Key::Char('1'));
            panel.hears(&by_rule(event));
            panel.drawn(ALL);
            assert_eq!(panel.lines(200).join("\n").contains(ANSWERED), ends);
            let asks = matches!(panel.on_key(Key::Enter), PanelStep::Ask(_));
            assert_eq!(asks, !ends, "{event}");
        }
    }
}

#[test]
fn an_open_item_that_is_answered_here_no_more_says_why_and_offers_nothing() {
    let (allow, deny) = (Some("allow"), Some("deny"));
    let page = asked(permission(Some("ls build"), &[allow, deny]));
    let odd = asked(permission(
        Some("ls build"),
        &[allow, Some("allow always"), deny],
    ));
    let mut there = page.clone();
    if let Some(item) = there.needs_you[0].item.as_mut() {
        item.way = serde_json::from_value(
            json!({"kind": "attach", "harness_session": null, "command": "hive attach 7"}),
        )
        .expect("a way");
    }
    for (now, why) in [
        (&odd, "neither a yes nor a no"),
        (&there, "in its own terminal alone"),
    ] {
        let mut panel = panel_of(&page, answer);
        panel.drawn(ALL);
        panel.on_key(Key::Char('1'));
        panel.hears(now);
        panel.drawn(ALL);
        let said = panel.lines(200).join("\n");
        assert!(said.contains(why) && !said.contains("enter "), "{said}");
        for key in [
            Key::Enter,
            Key::Char('2'),
            Key::Enter,
            Key::Char('3'),
            Key::Enter,
        ] {
            assert!(matches!(panel.on_key(key), PanelStep::Stay), "{why}");
        }
    }
}

#[test]
fn what_became_of_an_item_goes_before_where_it_was_to_be_answered_for_both_keys() {
    let way = json!({"kind": "attach", "harness_session": null, "command": "hive attach 7"});
    let mut there = item(json!({"way": way, "state": "expired"}));
    let mut odd = permission(Some("ls"), &[Some("allow"), Some("allow always")]);
    odd.state = there.state;
    let mut missing = permission(None, &[Some("allow"), Some("deny")]);
    missing.state = there.state;
    there.session = None;
    for item in [there, odd, missing] {
        let page = asked(item);
        let opens: [fn(&Selected, &Page) -> Reply; 2] = [answer, aside];
        for opens in opens {
            let said = panel_of(&page, opens).lines(200).join("\n");
            assert!(
                said.contains("This item has expired. It takes no answer."),
                "{said}"
            );
            for other in [MISSING, REFUSAL_ALONE, "its own terminal", "Do not answer"] {
                assert!(!said.contains(other), "{other}: {said}");
            }
        }
    }
}

#[test]
fn the_last_line_before_enter_says_what_the_option_does_with_the_call() {
    let page = asked(permission(Some("ls"), &[Some("allow"), Some("deny")]));
    for (key, says) in [
        (
            '1',
            "enter lets the call run, with option 1  another key does not",
        ),
        (
            '2',
            "enter refuses the call, with option 2  another key does not",
        ),
    ] {
        let (view, _) = pressed(&page, &[Key::Char('a'), Key::Char(key)]);
        assert!(lines(&view, 78).contains(says), "{}", lines(&view, 78));
    }
    // The refusal by its place, and an item of another kind, whose options may read as those words.
    let page = asked(permission(Some("ls"), &[Some("allow"), None]));
    let (view, _) = pressed(&page, &[Key::Char('a'), Key::Char('2')]);
    assert!(lines(&view, 78).contains("enter refuses the call, with option 2"));
    let mut asks = permission(Some("ls"), &[Some("allow"), Some("deny")]);
    asks.kind = item(json!({})).kind;
    let (view, _) = pressed(&asked(asks), &[Key::Char('a'), Key::Char('1')]);
    assert!(lines(&view, 78).contains("enter answers with option 1"));
}

#[test]
fn the_words_of_the_person_stand_for_the_next_panel_of_their_item_after_they_were_sent() {
    let page = asked(item(json!({})));
    let mut keys = vec![Key::Char('a'), Key::Char('w')];
    keys.extend(typed("keep it all"));
    keys.push(Key::Enter);
    assert_eq!(
        call(pressed(&page, &keys).1).1["text"],
        json!("keep it all")
    );
    // The call failed or was refused, as the item still waits.
    let (view, _) = pressed_next(&page, &[Key::Char('a')]);
    assert!(lines(&view, 78).contains("w your own words, as you last sent them"));
    let (view, _) = pressed_next(&page, &[Key::Char('a'), Key::Char('w')]);
    assert!(lines(&view, 78).contains("> keep it all_"));
    let keys = [
        Key::Char('a'),
        Key::Char('w'),
        Key::Char('!'),
        Key::Enter,
        Key::Enter,
    ];
    assert_eq!(
        call(pressed_next(&page, &keys).1).1["text"],
        json!("keep it all!")
    );
    // No other item gets them.
    let mut other = page.clone();
    if let Some(item) = other.needs_you[0].item.as_mut() {
        item.item = SEEN.parse().expect("an id");
        other.needs_you[0].need = Need::Item(item.item);
    }
    let (view, _) = pressed_next(&other, &[Key::Char('a')]);
    assert!(lines(&view, 78).contains("w your own words  "));
    let (view, _) = pressed_next(&other, &[Key::Char('a'), Key::Char('w')]);
    assert!(lines(&view, 78).contains("> _"));
}

#[test]
fn a_permission_with_an_option_that_hive_does_not_know_is_answered_in_its_own_terminal() {
    for odd in ["Allow", "allow always", " deny"] {
        let page = asked(permission(
            Some("ls"),
            &[Some("allow"), Some(odd), Some("deny")],
        ));
        let mut panel = panel_of(&page, answer);
        let said = panel.lines(200).join("\n");
        assert!(said.contains("neither a yes nor a no"), "{odd}: {said}");
        assert!(
            matches!(panel.on_key(Key::Char('3')), PanelStep::Close),
            "{odd}"
        );
    }
}

#[test]
fn no_line_of_a_panel_is_wider_than_its_window_so_none_is_cut() {
    let mut page = asked(permission(
        Some(&"rm -r build ".repeat(40)),
        &[Some("allow"), None],
    ));
    page.needs_you[0].who = "reviewer-of-the-payments".repeat(4);
    let way = json!({"way": {"kind": "attach", "harness_session": null, "command": "hive attach ".repeat(20)}});
    let mut attach = page.clone();
    attach.needs_you[0].item = Some(Box::new(item(way)));
    let mut gone = page.clone();
    gone.needs_you.clear();
    let title = format!("answer #7 {}", page.needs_you[0].who);
    for (page, opens) in [
        (&page, answer as fn(&Selected, &Page) -> Reply),
        (&page, aside),
        (&attach, answer),
    ] {
        let mut panel = panel_of(page, opens);
        let mut lines = panel.lines(70);
        let whole: String = lines.concat();
        assert!(
            whole.contains(&page.needs_you[0].who),
            "the name stands whole: {lines:?}"
        );
        // The reason why nothing is taken yet, words in wide letters, and an item that left.
        for key in [Key::Char('2'), Key::Enter] {
            panel.on_key(key);
            lines.extend(panel.lines(70));
        }
        panel.hears(&gone);
        lines.extend(panel.lines(70));
        for line in lines {
            let wide = most_width_of(&line);
            assert!(wide <= 70, "{wide} columns: {line}");
        }
    }
    assert!(title.len() > 70);
    let page = asked(item(json!({})));
    for letter in ['\u{6f22}', '\u{436}', '\u{e9}'] {
        let mut panel = panel_of(&page, answer);
        panel.on_key(Key::Char('w'));
        for _ in 0..80 {
            panel.on_key(Key::Char(letter));
        }
        panel.on_key(Key::Enter);
        assert!(panel.lines(70).iter().all(|line| most_width_of(line) <= 70));
        assert!(panel.lines(70).concat().contains("read the words first"));
    }
}

#[test]
fn a_key_stays_on_one_line_with_what_it_does() {
    let says = "1-2 chooses  w your own words  j k moves  esc closes";
    assert_eq!(hints(says, 60), [says]);
    assert_eq!(
        hints(says, 39),
        ["1-2 chooses  w your own words", "j k moves  esc closes"]
    );
    assert_eq!(
        hints(says, 10),
        [
            "1-2",
            "chooses",
            "w your own",
            "words",
            "j k moves",
            "esc closes"
        ]
    );
}

#[test]
fn a_command_is_named_by_its_item() {
    let page = asked(item(json!({})));
    let row = &page.needs_you[0];
    // The installation has two nodes, and this one has no name: the end of its id stands for it.
    let on = row.on.as_deref().expect("the node is said");
    let on = &on[on.len() - 8..];
    let named = format!("#7 {}, {}, node {on}", row.who, row.run_path);
    let what = |keys: &[Key]| match pressed(&page, keys).1 {
        Step::Ask(ask) => ask.what,
        step => panic!("a call was asked for: {step:?}"),
    };
    let (a, d, two) = (Key::Char('a'), Key::Char('d'), Key::Char('2'));
    assert_eq!(what(&[a, two, Key::Enter]), format!("answer 2 to {named}"));
    assert_eq!(
        what(&[d, two, Key::Enter]),
        format!("putting aside for 2 hours of {named}")
    );
    let words = [a, Key::Char('w'), Key::Char('y'), Key::Enter, Key::Enter];
    assert_eq!(what(&words), format!("answer in words to {named}"));
}

#[test]
fn an_answer_names_the_node_where_there_is_more_than_one() {
    let mut page = asked(item(json!({})));
    page.needs_you[0].on = Some("w9".to_owned());
    let (view, _) = pressed(&page, &[Key::Char('a')]);
    let Some(Overlay::Panel(panel)) = &view.overlay else {
        panic!("the panel is open");
    };
    assert!(panel.title().ends_with(", node w9?"), "{}", panel.title());
    let (_, step) = pressed(&page, &[Key::Char('a'), Key::Char('2'), Key::Enter]);
    assert!(matches!(step, Step::Ask(ask) if ask.what.ends_with(", node w9")));
}

#[test]
fn an_item_of_more_than_nine_options_takes_its_number_with_enter() {
    let body = format!("sha256:{}", "b".repeat(64));
    let option = json!({"text": body, "then": body});
    let page = asked(item(json!({"options": vec![option; 12]})));
    let (view, step) = pressed(&page, &[Key::Char('a'), Key::Char('1')]);
    assert_eq!(step, Step::Redraw, "1 may be the start of 12");
    assert!(view.overlay.is_some());
    // No digit of such a number begins a rest of the keys, so Enter asks once more and begins one: the
    // rest of a paste answers nothing.
    for (digits, choice) in [("3", 2), ("12", 11)] {
        let mut keys = vec![Key::Char('a')];
        keys.extend(digits.chars().map(Key::Char));
        let (view, _) = pressed(&page, &keys);
        assert!(lines(&view, 78).contains(&format!("enter chooses option {digits}  ")));
        keys.push(Key::Enter);
        let (view, step) = pressed(&page, &keys);
        assert_eq!(step, Step::Settle, "{digits}");
        assert!(lines(&view, 78).contains(&format!("enter answers with option {digits}  ")));
        keys.push(Key::Enter);
        assert_eq!(call(pressed(&page, &keys).1).1["choice"], json!(choice));
    }
    // A key between the two takes the first Enter back.
    let keys = ['a', '1'].map(Key::Char).into_iter();
    let keys: Vec<Key> = keys
        .chain([Key::Enter, Key::Char('2'), Key::Enter])
        .collect();
    assert_eq!(
        pressed(&page, &keys).1,
        Step::Settle,
        "12 is another number"
    );
    let keys = [Key::Char('a'), Key::Char('1'), Key::Char('3'), Key::Enter];
    assert_eq!(pressed(&page, &keys).1, Step::Redraw, "there is no 13");

    // Ten options are the fewest of which one has two digits.
    let body = json!({"text": body, "then": body});
    let page = asked(item(json!({"options": vec![body; 10]})));
    let mut keys = vec![Key::Char('a'), Key::Char('1'), Key::Char('0'), Key::Enter];
    assert_eq!(pressed(&page, &keys).1, Step::Settle);
    keys.push(Key::Enter);
    assert_eq!(call(pressed(&page, &keys).1).1["choice"], json!(9));
}

#[test]
fn words_are_typed_and_sent_with_a_second_enter_and_no_key_of_the_panel_acts_in_them() {
    let page = asked(item(json!({})));
    let mut keys = vec![Key::Char('a'), Key::Char('w')];
    keys.extend(typed(" keep 2 of jw "));
    let (view, step) = pressed(&page, &keys);
    assert_eq!(step, Step::Settle, "the first enter asks once more");
    assert!(lines(&view, 78).contains("enter sends these words"));
    // Any other key goes back to the words, and is no letter of them.
    let mut back = keys.clone();
    back.extend([Key::Char('x'), Key::Enter, Key::Enter]);
    assert_eq!(
        call(pressed(&page, &back).1).1["text"],
        json!("keep 2 of jw")
    );
    keys.push(Key::Enter);
    assert_eq!(
        call(pressed(&page, &keys).1).1,
        json!({"choice": null, "text": "keep 2 of jw", "seen": null})
    );
    // Nothing but blanks is no answer.
    let blank = [
        Key::Char('a'),
        Key::Char('w'),
        Key::Space,
        Key::Enter,
        Key::Enter,
    ];
    assert_eq!(pressed(&page, &blank).1, Step::Redraw);
    // A word is taken back, and everything.
    let mut keys = vec![Key::Char('a'), Key::Char('w')];
    keys.extend(typed("keep it all"));
    keys.pop();
    keys.push(Key::Ctrl('w'));
    keys.extend([Key::Enter; 2]);
    assert_eq!(call(pressed(&page, &keys).1).1["text"], json!("keep it"));
    keys.truncate(keys.len() - 2);
    keys.push(Key::Ctrl('u'));
    keys.extend(typed("no"));
    keys.push(Key::Enter);
    assert_eq!(call(pressed(&page, &keys).1).1["text"], json!("no"));
    // Esc closes, and sends nothing.
    let closed = [Key::Char('a'), Key::Char('w'), Key::Char('y'), Key::Esc];
    let (view, step) = pressed(&page, &closed);
    assert_eq!(step, Step::Redraw);
    assert!(view.overlay.is_none());
}

#[test]
fn an_item_is_put_aside_until_a_time_after_that_of_the_page() {
    let page = asked(item(json!({})));
    let at = |minutes: u64| {
        let time = Duration::from_millis(minutes * 60_000).expect("a span");
        json!({"until": page.now.checked_add(time).expect("a time").to_string()})
    };
    for (key, minutes) in [('1', 30), ('2', 120), ('3', 480), ('4', 1_440)] {
        let (view, step) = pressed(&page, &[Key::Char('d'), Key::Char(key)]);
        assert_eq!(step, Step::Settle, "one key sends nothing");
        assert!(lines(&view, 78).contains("enter puts it aside for"));
        let (_, step) = pressed(&page, &[Key::Char('d'), Key::Char(key), Key::Enter]);
        assert_eq!(call(step), (format!("/v1/inbox/{ITEM}/defer"), at(minutes)));
    }
    // The time counts from the page that stands there as the key is pressed.
    let mut later = page.clone();
    let hour = Duration::from_millis(3_600_000).expect("a span");
    later.now = page.now.checked_add(hour).expect("a time");
    let mut panel = panel_of(&page, aside);
    panel.on_key(Key::Char('1'));
    panel.hears(&later);
    let PanelStep::Ask(ask) = panel.on_key(Key::Enter) else {
        panic!("it is put aside");
    };
    let body: Value = serde_json::from_slice(&ask.body).expect("the body is JSON");
    assert_eq!(body, at(90));

    let (view, step) = pressed(&page, &[Key::Char('d'), Key::Enter]);
    assert_eq!(step, Step::Redraw, "no time was chosen");
    assert!(view.overlay.is_none());
}

/// The lines of the panel that is open, at a width.
fn lines(view: &View, width: u16) -> String {
    match &view.overlay {
        Some(Overlay::Panel(panel)) => {
            format!("{}\n{}", panel.title(), panel.lines(width).join("\n"))
        }
        _ => panic!("a panel is open"),
    }
}

#[test]
fn what_is_answered_in_its_own_terminal_says_so_and_sends_nothing() {
    let way = json!({"way": {"kind": "attach", "harness_session": null, "command": "hive attach 7\u{1b}c"}});
    let page = asked(item(way));
    let (view, step) = pressed(&page, &[Key::Char('a')]);
    assert_eq!(step, Step::Redraw);
    let said = lines(&view, 78);
    assert!(
        said.contains(ELSEWHERE) && said.contains("| hive attach 7\\u{1b}c"),
        "{said}"
    );
    let (view, step) = pressed(&page, &[Key::Char('a'), Key::Enter]);
    assert_eq!(step, Step::Redraw, "nothing is sent");
    assert!(view.overlay.is_none());
    // An item that this build does not read, for both keys.
    let mut newer = page.clone();
    newer.needs_you[0].item = None;
    for key in ['a', 'd'] {
        let (view, _) = pressed(&newer, &[Key::Char(key)]);
        let said = lines(&view, 78);
        assert!(
            said.contains("This build does not read the item"),
            "{key}: {said}"
        );
        let (_, step) = pressed(&newer, &[Key::Char(key), Key::Enter]);
        assert_eq!(step, Step::Redraw, "nothing is sent");
    }
    // A session that no item names, for both keys, and where the inbox was not read.
    let mut unread = page.clone();
    unread.inbox_unread = true;
    for key in ['a', 'd'] {
        for (page, why) in [
            (&page, "No item of the inbox names this session"),
            (&unread, "The inbox was not read"),
        ] {
            let mut view = View::new();
            view.selected = Some(Selected::NeedsYou(Need::Session(session(2))));
            view.on_key(Key::Char(key), page, &[], &STEER);
            assert!(lines(&view, 78).contains(why), "{key}: {why}");
        }
    }
}

#[test]
fn a_card_answers_the_item_of_its_agent_and_a_row_of_none_says_so() {
    let page = asked(item(json!({})));
    let mut view = View::new();
    view.selected = Some(Selected::Card(run(1), agent(1, 2)));
    view.on_key(Key::Char('a'), &page, &[], &STEER);
    assert!(lines(&view, 78).starts_with("answer #7 "));
    for selected in [Selected::Card(run(1), agent(1, 1)), Selected::Run(run(1))] {
        for key in ['a', 'd'] {
            let mut view = View::new();
            view.selected = Some(selected);
            let step = view.on_key(Key::Char(key), &page, &[], &STEER);
            let none = Step::Say(NOTHING_ASKED.to_owned());
            assert_eq!(step, none, "{key} on {selected:?}");
        }
    }
    for key in ['a', 'd'] {
        let step = View::new().on_key(Key::Char(key), &page, &[], &STEER);
        assert_eq!(step, Step::Say(crate::actions::CHOOSE.to_owned()));
    }
}

#[test]
fn a_long_item_moves_under_its_keys_and_its_words_move_no_terminal() {
    let evil = "first\u{1b}[2J\nsecond\nthird\u{202e}";
    let said = json!({
        "question": {"text": evil, "cut": false}, "options": [], "answer": null,
    });
    let page = asked(item(
        json!({"options": [], "recommended": null, "said": said}),
    ));
    let (view, _) = pressed(&page, &[Key::Char('a')]);
    let shown = lines(&view, 78);
    assert!(shown.contains("first\\u{1b}[2J") && shown.contains("third\\u{202e}"));
    let first = shown.lines().nth(1).unwrap_or_default().to_owned();
    assert!(
        first.contains("esc closes"),
        "the keys stand first: {shown}"
    );
    assert!(!first.contains("chooses"), "it has no option: {shown}");
    let (view, _) = pressed(&page, &[Key::Char('a'), Key::Char('j')]);
    let moved = lines(&view, 78);
    assert!(
        moved.contains(&first) && !moved.contains("first\\u{1b}"),
        "{moved}"
    );
    let mut keys = vec![Key::Char('a')];
    keys.extend([Key::Char('j'); 50]);
    assert!(
        lines(&pressed(&page, &keys).0, 78).contains("third"),
        "the last line stays"
    );

    // What the person pastes is drawn the same way, and its end stays in sight.
    let mut keys = vec![Key::Char('a'), Key::Char('w')];
    keys.extend([Key::Char('\u{202e}'); 1]);
    keys.extend([Key::Char('y'); 90]);
    keys.push(Key::Char('!'));
    let shown = lines(&pressed(&page, &keys).0, 78);
    assert!(
        shown.contains("y!_") && !shown.contains('\u{202e}'),
        "{shown}"
    );
}

#[test]
fn the_calls_are_the_commands_of_the_inbox() {
    for (command, path) in [("inbox.answer", "answer"), ("inbox.defer", "defer")] {
        let route = hive_api::contract::routes::route(command).expect("a route of the API");
        assert_eq!(route.method.name(), "POST");
        assert_eq!(route.path, format!("/v1/inbox/{{item}}/{path}"));
    }
}

#[test]
fn the_frames_of_an_answer() {
    let page = asked(item(json!({})));
    let frame = |view: &View| {
        let shown = Shown {
            page: Some(&page),
            view,
            trouble: None,
            outcome: None,
            extensions: &STEER,
        };
        draw::text(&shown, 80, 30)
    };
    let (view, _) = pressed(&page, &[Key::Char('a')]);
    crate::actions::tests::snapshot("answer.80.txt", &frame(&view));
    let (view, _) = pressed(&page, &[Key::Char('a'), Key::Char('2')]);
    crate::actions::tests::snapshot("chosen.80.txt", &frame(&view));
    let (view, _) = pressed(&page, &[Key::Char('d')]);
    crate::actions::tests::snapshot("aside.80.txt", &frame(&view));
}
