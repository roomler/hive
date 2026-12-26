//! The answer to a question of the session: how it is told from a permission, that a choice and free words go
//! as one text, that there is no plain yes, and that no key sends what the person did not see.

use serde_json::json;

use super::*;
use crate::actions::chat::tests::{self as talks, Whole};
use crate::actions::tests::of_the_api;
use crate::cockpit::Effect;
use crate::extend::{Ask, Reply};
use crate::page::Need;
use crate::page::needs::Number;
use crate::view::tests::{block, cards, needs, page};

const ITEM: &str = "019af463-8f9b-7961-8203-040506070809";

/// The words with which Hive raises a question over this call.
fn over(call: &Value) -> String {
    format!(
        "A session asks the person a question with the tool AskUserQuestion, for this call:\n{call}"
    )
}

/// An item of a permission with these words and these two options.
fn item(question: &str, options: [&str; 2]) -> InboxItemView {
    let words = |text: &str| json!({ "text": text, "cut": false });
    let body = format!("sha256:{}", "b".repeat(64));
    let option = json!({ "text": body, "then": body });
    serde_json::from_value(json!({
        "item": ITEM, "number": 7,
        "kind": { "kind": "permission", "request": "019af463-8f9b-7a01-8203-040506070809" },
        "question": format!("sha256:{}", "a".repeat(64)), "options": [option, option],
        "recommended": null, "deadline": null, "raised_at": "2030-01-04T09:56:00.000Z",
        "project": null, "run": null, "agent": null, "session": null, "state": "open",
        "answer": null, "aside_until": null, "blocked": 0, "cold_at": null, "late_costs": null,
        "unpriced": false, "way": { "kind": "session" }, "rule_takes": null,
        "said": {
            "question": words(question),
            "options": [
                { "text": words(options[0]), "then": words("one") },
                { "text": words(options[1]), "then": words("two") },
            ],
            "answer": null,
        },
    }))
    .expect("an item reads")
}

fn basket() -> Value {
    json!({ "question": "Which basket?", "header": "Basket", "multiSelect": false, "options": [
        { "label": "Red", "description": "The large one" },
        { "label": "Green", "description": "The small one" },
    ] })
}

fn fruit() -> Value {
    json!({ "question": "Which fruit?", "header": "Fruit", "multiSelect": true, "options": [
        { "label": "Apples" }, { "label": "Pears" },
    ] })
}

fn row(item: InboxItemView) -> NeedsRow {
    let mut row = needs(1, 1, Some(2));
    row.need = Need::Item(item.item);
    row.number = Number(Some(item.number));
    row.item = Some(Box::new(item));
    row
}

fn panel(questions: &[Value]) -> Box<dyn Panel> {
    inbox::keeps("", "");
    let call = json!({ "questions": questions });
    opened(item(&over(&call), ["answer", "deny"]))
}

fn opened(item: InboxItemView) -> Box<dyn Panel> {
    match inbox::answer_row(&row(item), false) {
        Reply::Open(panel) => panel,
        _ => panic!("a panel opens"),
    }
}

/// Draws the panel in this many rows, and gives its lines.
fn seen(panel: &dyn Panel, rows: usize) -> Vec<String> {
    let lines = panel.lines(70);
    panel.drawn(Sight {
        width: 70,
        rows,
        shown: lines.len().min(rows),
    });
    lines
}

/// Presses keys, each after a frame. Gives the step of the last.
fn press(panel: &mut dyn Panel, keys: &str) -> PanelStep {
    let mut step = PanelStep::Stay;
    for key in keys.chars() {
        seen(panel, 60);
        step = panel.on_key(match key {
            '\n' => Key::Enter,
            ' ' => Key::Space,
            key => Key::Char(key),
        });
    }
    step
}

fn call(step: PanelStep) -> (Ask, Value) {
    let PanelStep::Send(ask) = step else {
        panic!("nothing is sent");
    };
    let body = serde_json::from_slice(&ask.body).expect("JSON");
    (of_the_api(ask), body)
}

#[test]
fn a_choice_goes_as_its_label_with_the_place_of_the_answer() {
    let mut panel = panel(&[basket()]);
    let lines = seen(&*panel, 60).join("\n");
    for words in [
        "The session asks you.",
        "| Which basket?",
        "1 | Red",
        "| The large one",
        "2 | Green",
    ] {
        assert!(lines.contains(words), "{words}: {lines}");
    }
    assert!(
        !lines.contains("allow") && !lines.contains("lets the call run"),
        "{lines}"
    );
    let (ask, body) = call(press(&mut *panel, "12\n"));
    assert_eq!(ask.target, format!("/v1/inbox/{ITEM}/answer"));
    // The second choice takes the place of the first.
    assert_eq!(body, json!({ "choice": 0, "text": "Green", "seen": null }));
}

#[test]
fn several_questions_are_shown_whole_and_one_text_answers_them() {
    let mut panel = panel(&[basket(), fruit()]);
    let lines = seen(&*panel, 60).join("\n");
    assert!(lines.contains("It asks 2 questions in one call, and one text answers all of them."));
    assert!(lines.contains("Which basket?") && lines.contains("Which fruit?"));
    let (_, body) = call(press(&mut *panel, "143\n"));
    assert_eq!(body["text"], "Basket: Red; Fruit: Apples, Pears");
}

#[test]
fn free_words_go_as_they_were_written_and_a_choice_takes_none_of_them_away() {
    let mut panel = panel(&[basket()]);
    assert!(matches!(
        press(&mut *panel, "wNone, 1 of each\n"),
        PanelStep::Settle
    ));
    press(&mut *panel, "2");
    let (_, body) = call(press(&mut *panel, "\n"));
    assert_eq!(
        body,
        json!({ "choice": 0, "text": "None, 1 of each, Green", "seen": null })
    );
}

#[test]
fn a_question_that_is_left_goes_as_the_refusal_without_words_and_only_after_a_second_key() {
    let mut panel = panel(&[basket()]);
    assert!(matches!(press(&mut *panel, "N"), PanelStep::Settle));
    assert!(matches!(press(&mut *panel, "j"), PanelStep::Stay));
    let (_, body) = call(press(&mut *panel, "N\n"));
    assert_eq!(body, json!({ "choice": 1, "text": null, "seen": null }));
}

#[test]
fn nothing_is_sent_before_all_was_in_sight_or_without_words() {
    let mut panel = panel(&[basket(), fruit()]);
    assert!(matches!(press(&mut *panel, "\n"), PanelStep::Stay));
    assert!(seen(&*panel, 60).join("\n").contains(says::EMPTY));
    // A window of ten rows shows the start alone.
    let mut panel = self::panel(&[basket(), fruit()]);
    seen(&*panel, 10);
    panel.on_key(Key::Char('1'));
    seen(&*panel, 10);
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Stay));
    assert!(panel.lines(70).join(" ").contains(inbox::READ_ON));
    let mut moved = 0;
    while !matches!(panel.on_key(Key::Enter), PanelStep::Send(_)) {
        panel.on_key(Key::Char('j'));
        seen(&*panel, 10);
        moved += 1;
        assert!(moved < 100, "the last line comes into sight");
    }
    assert!(moved > 1);
}

#[test]
fn a_key_that_came_too_soon_after_a_choice_sends_nothing_that_the_person_took_back() {
    let mut panel = panel(&[basket()]);
    press(&mut *panel, "1");
    // Another choice counts, and is seen before Enter sends it.
    assert!(panel.passed(Key::Char('2')));
    seen(&*panel, 60);
    assert!(panel.passed(Key::Backspace));
    assert!(matches!(press(&mut *panel, "\n"), PanelStep::Settle));
    let (_, body) = call(press(&mut *panel, "\n"));
    assert_eq!(body["text"], "Green");
}

#[test]
fn a_refusal_is_said_in_the_panel_and_the_words_stay() {
    let mut panel = panel(&[basket()]);
    press(&mut *panel, "wBlue\n\n");
    assert!(panel.refused(422, "The question waits no longer\u{1b}[2J."));
    let lines = seen(&*panel, 60).join("\n");
    assert!(
        lines.contains("Not answered. The question waits no longer\\u{1b}[2J."),
        "{lines}"
    );
    assert!(lines.contains("> Blue"), "{lines}");
    // They stand there again in a panel that is opened later.
    let words = item(
        &over(&json!({ "questions": [basket()] })),
        ["answer", "deny"],
    );
    assert!(opened(words).lines(70).contains(&"> Blue".to_owned()));
}

#[test]
fn words_that_do_not_read_as_questions_are_shown_as_they_are_and_answered_in_words() {
    inbox::keeps("", "");
    for words in [
        "no call at all".to_owned(),
        over(&json!({ "questions": [] })),
        over(&json!({ "questions": [{ "header": "Basket" }] })),
        over(&json!({ "questions": "\u{1b}[2J" })),
        over(&json!({ "questions": [{ "question": "Which?", "options": [{ "label": 7 }] }] })),
        String::new(),
    ] {
        let item = item(&words, ["answer", "deny"]);
        assert_eq!(read(&item), None, "{words}");
        let mut panel = opened(item);
        let lines = seen(&*panel, 60);
        assert!(!lines.iter().any(|line| line.chars().any(char::is_control)));
        let (_, body) = call(press(&mut *panel, "wBlue\n\n"));
        assert_eq!(body["text"], "Blue");
        inbox::keeps("", "");
    }
}

#[test]
fn what_a_call_holds_beside_its_questions_is_shown_and_read_before_the_answer() {
    let with = |place: &str, name: &str, value: Value| {
        let mut call = json!({ "questions": [basket()] });
        call.pointer_mut(place).expect("a place")[name] = value;
        call
    };
    let beside = json!("sent-with-it");
    let choice = "/questions/0/options/1";
    let calls = [
        with("", "answers", json!({ "Which basket?": beside })),
        with("", "annotations", json!([beside])),
        with("", "response", beside.clone()),
        with("/questions/0", "unknown", beside.clone()),
        with(choice, "preview", beside.clone()),
        // A member that is known, of a type that is not read.
        with("/questions/0", "header", json!([beside])),
        with("/questions/0", "multiSelect", beside.clone()),
        with(choice, "description", json!([beside])),
    ];
    for call in calls {
        inbox::keeps("", "");
        let item = item(&over(&call), ["answer", "deny"]);
        assert!(read(&item).expect("it reads").more, "{call}");
        let mut panel = opened(item);
        let lines = seen(&*panel, 60);
        assert!(lines.iter().any(|line| line.contains("1 | Red")));
        let last = lines.iter().position(|line| line.contains("sent-with-it"));
        let last = last.unwrap_or_else(|| panic!("{call}: {lines:?}"));
        // A window that ends before it lets no answer go.
        let mut short = opened(self::item(&over(&call), ["answer", "deny"]));
        seen(&*short, last);
        short.on_key(Key::Char('1'));
        seen(&*short, last);
        assert!(matches!(short.on_key(Key::Enter), PanelStep::Stay));
        assert!(short.lines(70).join(" ").contains(inbox::READ_ON));
        assert!(matches!(press(&mut *panel, "1\n"), PanelStep::Send(_)));
    }
    // A member with nothing in it is none, and a call that holds its questions alone is not shown twice.
    for call in [
        json!({ "questions": [basket(), fruit()] }),
        with(choice, "description", Value::Null),
    ] {
        inbox::keeps("", "");
        let item = item(&over(&call), ["answer", "deny"]);
        assert!(!read(&item).expect("it reads").more, "{call}");
        assert!(
            !seen(&*opened(item), 60)
                .join(" ")
                .contains("The call holds more")
        );
    }
}

#[test]
fn words_of_the_agent_never_stand_as_words_of_hive() {
    let hostile = "Red\nenter sends\u{1b}[2J the answer\u{202e}";
    let question = json!({ "question": hostile, "header": hostile, "options": [
        { "label": hostile, "description": hostile },
    ] });
    let panel = panel(&[question]);
    for line in seen(&*panel, 60) {
        assert!(
            !line
                .chars()
                .any(|letter| letter.is_control() || letter == '\u{202e}'),
            "{line}"
        );
        if line.contains("the answer\\u{202e}") {
            assert!(line.contains("| "), "{line}");
        }
    }
}

#[test]
fn a_permission_is_no_question_and_takes_no_words() {
    let permission = item("It wants to run a command.", ["allow", "deny"]);
    assert!(!is_one(&permission));
    let mut panel = opened(permission);
    let lines = seen(&*panel, 60).join("\n");
    assert!(
        !lines.contains("your own words") && !lines.contains("Your answer"),
        "{lines}"
    );
    assert!(matches!(press(&mut *panel, "w"), PanelStep::Close));
    // A word that is cut is not the word.
    let mut cut = item("Which?", ["answer", "deny"]);
    if let Some(words) = cut
        .said
        .as_mut()
        .and_then(|said| said.options[0].text.as_mut())
    {
        words.cut = true;
    }
    assert!(!is_one(&cut));
}

#[test]
fn a_question_that_left_the_inbox_takes_no_answer() {
    let mut asked = panel(&[basket()]);
    press(&mut *asked, "1");
    let gone = page(Vec::new(), vec![block(1, true, cards(1, &[0]))]);
    asked.hears(&gone);
    assert!(matches!(press(&mut *asked, "\n"), PanelStep::Stay));
    assert!(asked.lines(70).join(" ").contains("in the inbox no more"));
}

/// The cockpit with the conversation of a session that asks this.
fn asking(questions: &[Value]) -> Whole {
    inbox::keeps("", "");
    let mut whole = Whole::open(hive_api::contract::views::SessionState::Waiting);
    let call = json!({ "questions": questions });
    whole.waits_with(item(&over(&call), ["answer", "deny"]));
    assert!(whole.screen().contains("| Which basket?"));
    whole
}

/// The same with the panel of the answer open, in which the person writes.
fn writing(questions: &[Value]) -> Whole {
    let mut whole = asking(questions);
    whole.key(Key::Char('a'));
    whole.key(Key::Char('w'));
    assert!(
        whole.screen().contains("Your answer:"),
        "{}",
        whole.screen()
    );
    whole
}

/// Ends the writing and sends, and gives the text that goes out.
fn sent(whole: &mut Whole) -> Value {
    whole.key(Key::Enter);
    whole.screen();
    let ask = talks::call(whole.key(Key::Enter));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    body["text"].clone()
}

#[test]
fn a_paste_as_keys_is_one_text_of_the_answer_and_chooses_nothing() {
    for (paste, text) in [
        ("take 1\nor 2 of them", "take 1\nor 2 of them"),
        ("\t1 x\n\n\tqN2\n", "1 x\n\n\tqN2"),
        // Its first key looks like the Enter of the person, until the next one comes.
        ("\n2 and\n1", "2 and\n1"),
    ] {
        let mut whole = writing(&[basket()]);
        let effects = whole.pastes(paste);
        assert!(
            effects.iter().all(|effect| *effect == Effect::Draw),
            "{effects:?}"
        );
        assert_eq!(sent(&mut whole), text, "{paste:?}");
    }
    // Where the person does not write, only its first key can choose, and Enter sends nothing by itself.
    let mut whole = writing(&[basket()]);
    whole.key(Key::Enter);
    whole.pastes("12N");
    let screen = whole.screen();
    assert!(
        screen.contains("> Red") && !screen.contains("Green,"),
        "{screen}"
    );
    assert!(!screen.contains(says::UNANSWERED), "{screen}");
    let effects = whole.key(Key::Enter);
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(_)))
    );
}

#[test]
fn an_answer_that_is_closed_half_written_stands_there_again() {
    let mut whole = writing(&[basket()]);
    whole.writes("the blue one");
    whole.key(Key::Esc);
    assert!(!whole.screen().contains("the blue one"));
    whole.key(Key::Char('a'));
    let screen = whole.screen();
    assert!(screen.contains("> the blue one"), "{screen}");
    // What was taken away again is not.
    whole.key(Key::Char('w'));
    for _ in 0.."the blue one".len() {
        whole.key(Key::Backspace);
    }
    whole.key(Key::Esc);
    whole.key(Key::Char('a'));
    assert!(!whole.screen().contains("Your answer:"));
}

/// Presses these keys at this pace, each before a frame.
fn at_pace(whole: &mut Whole, gap: u64, keys: &str) {
    for key in keys.chars() {
        let key = match key {
            '\n' => Key::Enter,
            ' ' => Key::Space,
            key => Key::Char(key),
        };
        let effects = whole.after(gap, key);
        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, Effect::Ask(_)))
        );
    }
}

#[test]
fn words_that_are_typed_on_after_the_key_that_opens_are_the_answer() {
    for gap in [150, 300, 700] {
        for (keys, text) in [
            ("awtake 2", "take 2"),
            ("awneither, the blue one", "neither, the blue one"),
            ("aw2 of the green", "2 of the green"),
        ] {
            let mut whole = asking(&[basket()]);
            at_pace(&mut whole, gap, keys);
            let screen = whole.screen();
            assert!(!screen.contains("Green,"), "{gap}: {screen}");
            assert_eq!(sent(&mut whole), text, "{gap}");
        }
        // Words that follow a choice go on from it.
        let mut whole = asking(&[basket()]);
        whole.key(Key::Char('a'));
        whole.key(Key::Char('1'));
        at_pace(&mut whole, gap, "w, but 2 small");
        assert_eq!(sent(&mut whole), "Red, but 2 small", "{gap}");
    }
}

#[test]
fn a_paste_over_a_panel_in_which_nobody_writes_does_nothing() {
    let asks = |effects: &[Effect]| {
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(_)))
    };
    // Its first key does nothing, and none of the later ones chooses.
    let mut whole = asking(&[basket()]);
    whole.key(Key::Char('a'));
    whole.pastes("take 2 of them");
    assert!(
        !whole.screen().contains("Your answer:"),
        "{}",
        whole.screen()
    );
    // The line feed of a paste does not send the answer that stands there.
    whole.key(Key::Char('1'));
    whole.screen();
    assert!(!asks(&whole.pastes("j\n")));
    assert!(whole.screen().contains(says::ANOTHER_KEY));
    // Nor does one leave the question.
    let mut panel = panel(&[basket()]);
    press(&mut *panel, "N");
    let read = "2030-01-04T10:00:00.000Z"
        .parse::<Timestamp>()
        .expect("a time");
    panel.read_at(read);
    panel.passed(Key::Other);
    press(&mut *panel, "N");
    panel.read_at(read);
    assert!(matches!(panel.on_key(Key::Enter), PanelStep::Stay));
}

#[test]
fn a_text_that_was_taken_away_again_is_nobodys_own() {
    let mut panel = panel(&[basket()]);
    press(&mut *panel, "wab");
    for _ in 0..2 {
        panel.on_key(Key::Backspace);
    }
    let (_, body) = call(press(&mut *panel, "\n12\n"));
    assert_eq!(body["text"], "Green");
    // Nor is what was chosen before it in a question of several.
    let mut panel = self::panel(&[fruit()]);
    press(&mut *panel, "1w");
    for _ in 0.."Apples".len() {
        panel.on_key(Key::Backspace);
    }
    let (_, body) = call(press(&mut *panel, "\n2\n"));
    assert_eq!(body["text"], "Pears");
}

#[test]
fn an_enter_soon_after_a_paste_says_why_it_began_a_line() {
    let mut whole = writing(&[basket()]);
    whole.pastes("one two");
    whole.after(400, Key::Enter);
    let screen = whole.screen();
    assert!(screen.contains("That enter came with a paste"), "{screen}");
    whole.key(Key::Char('3'));
    assert!(!whole.screen().contains("That enter came with a paste"));
    assert_eq!(sent(&mut whole), "one two\n3");
}

#[test]
fn the_enter_after_words_that_were_typed_without_a_rest_ends_them_and_a_second_says_that_it_waits()
{
    let calls = |effects: &[Effect]| {
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(_)))
    };
    let mut whole = asking(&[basket()]);
    at_pace(&mut whole, 150, "awtake 2\n");
    let screen = whole.screen();
    assert!(screen.contains("enter sends the answer"), "{screen}");
    assert!(!screen.contains(says::TOO_SOON), "{screen}");
    // It is held down, or pressed again before the answer was in sight.
    assert!(!calls(&whole.after(150, Key::Enter)));
    assert!(whole.screen().contains(says::TOO_SOON));
    let ask = talks::call(whole.key(Key::Enter));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body["text"], "take 2");
}

#[test]
fn a_wheel_over_the_panel_is_no_paste() {
    let mut whole = asking(&[basket()]);
    whole.key(Key::Char('a'));
    whole.key(Key::Char('1'));
    whole.screen();
    whole.key(Key::Down);
    for key in [Key::Down, Key::Down, Key::Up, Key::Up, Key::Up] {
        whole.after(2, key);
        whole.screen();
    }
    let ask = talks::call(whole.after(100, Key::Enter));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body["text"], "Red");
}
