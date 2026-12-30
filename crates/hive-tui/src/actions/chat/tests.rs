//! The field under a conversation: what each key does while the person types and while they read, that nothing
//! is sent twice and no word is lost, and the same through the whole cockpit.

use hive_api::contract::query::ProjectSet;
use serde_json::{Value, json};

use super::*;
use crate::actions::tests::of_the_api;
use crate::cockpit::{Cockpit, Effect, Input};
use crate::draw::layout::width_of;
use crate::draw::{Drawn, Screen as _, TextScreen};
use crate::load::{Stale, load};
use crate::page::sample::Table;
use crate::transcript::hand::{Number, Places, Talk};
use crate::transcript::pages::Piece as Lines;
use crate::transcript::view::Came;

/// The time of the tests, and `ms` after it.
fn at(ms: u64) -> Timestamp {
    let start: Timestamp = "2026-12-06T10:00:00.000Z".parse().expect("a time");
    let after = hive_core::time::Duration::from_millis(ms).expect("a duration");
    start.checked_add(after).expect("a time")
}

fn session() -> SessionId {
    "019af463-8f9b-7001-8203-040506070809"
        .parse()
        .expect("an id")
}

fn state(state: SessionState, by_hand: bool) -> State {
    State {
        session: Some((state, at(0))),
        tool: None,
        by_hand: Some(by_hand),
    }
}

/// The field of a session that Hive launched, in this state, whose keys come a second apart.
struct Person {
    chat: Chat,
    now: u64,
}

impl Person {
    fn at(session_state: SessionState) -> Self {
        let mut chat = Chat::new(Whose {
            session: session(),
            agent: None,
        });
        chat.held = Some(Held {
            session: session(),
            who: "reviewer".to_owned(),
            run_path: "media/clips/payments".to_owned(),
            node: None,
        });
        chat.state(&state(session_state, false));
        Self { chat, now: 0 }
    }

    fn press(&mut self, key: Key) -> Does {
        self.after(1_000, key)
    }

    /// A key that is read `ms` after the one before.
    fn after(&mut self, ms: u64, key: Key) -> Does {
        self.now += ms;
        self.chat.on_key(key, at(self.now))
    }

    fn types(&mut self, words: &str) {
        for letter in words.chars() {
            self.press(match letter {
                ' ' => Key::Space,
                letter => Key::Char(letter),
            });
        }
    }

    /// Writes these words from the reading on, and sends them.
    fn sends(&mut self, words: &str) -> Ask {
        if !self.chat.typing() {
            self.press(Key::Char('w'));
        }
        self.types(words);
        asked(self.press(Key::Enter))
    }

    fn rows(&self) -> Vec<String> {
        rows(&self.chat, 100, 40)
    }

    fn shows(&self, words: &str) -> bool {
        self.rows().join(" ").contains(words)
    }
}

fn rows(chat: &Chat, width: u16, most: u16) -> Vec<String> {
    let rows = chat.rows(width, most);
    let text = |row: Vec<Piece>| row.into_iter().map(|(text, _)| text).collect::<String>();
    rows.into_iter().map(text).collect()
}

fn asked(does: Does) -> Ask {
    match does {
        Does::Send(ask) => of_the_api(ask),
        _ => panic!("nothing is sent"),
    }
}

fn is_nothing_sent(does: &Does) -> bool {
    !matches!(does, Does::Send(_))
}

/// An item of the conversation by the person.
fn said(id: u32, ms: u64, words: &str) -> TranscriptItem {
    serde_json::from_value(json!({
        "id": format!("{id}.0"), "at": at(ms), "by": "person", "request": null,
        "content": { "kind": "words", "text": {
            "text": words, "bytes": words.len(), "cut": false, "masked": 0,
        } },
    }))
    .expect("an item")
}

#[test]
fn a_prompt_goes_once_and_stands_until_the_conversation_holds_it() {
    let mut person = Person::at(SessionState::Idle);
    let ask = person.sends("Go on, please.");
    assert_eq!(ask.method, "POST");
    assert_eq!(ask.target, format!("/v1/sessions/{}/prompt", session()));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body, json!({ "text": "Go on, please." }));
    assert!(person.shows(says::SENDING) && person.shows("| Go on, please."));
    assert!(person.chat.typing(), "the person goes on writing");
    // Another Enter sends nothing: the field is empty, and with words it waits for the first.
    assert!(is_nothing_sent(&person.press(Key::Enter)));
    person.types("Next.");
    assert!(is_nothing_sent(&person.press(Key::Enter)));
    assert!(person.shows(says::ONE_AT_A_TIME) && person.shows("> Next."));
    person.chat.answered(&ask.what, &Ok(()));
    assert!(person.shows(says::SENT) && !person.shows(says::SENDING));
    person
        .chat
        .items(&[said(1, 60_000, "Go on, please.")], false);
    assert!(!person.shows("Go on, please.") && !person.shows(says::SENT));
    assert!(person.shows("> Next."));
}

#[test]
fn words_that_were_not_sent_stand_in_the_field_with_the_reason() {
    for end in [
        Undone::Refused(
            422,
            "Steering is off: turn it on with hive steer on".to_owned(),
        ),
        Undone::Refused(
            501,
            "Steering is off: turn it on with hive steer on".to_owned(),
        ),
        Undone::Conflict("Steering is off: turn it on with hive steer on".to_owned()),
        Undone::NotSent("Steering is off: turn it on with hive steer on".to_owned()),
    ] {
        let mut person = Person::at(SessionState::Idle);
        let ask = person.sends("Go on.");
        person.chat.answered(&ask.what, &Err(end));
        assert!(person.shows("Not sent. Steering is off: turn it on with hive steer on."));
        assert!(person.shows("> Go on."));
        assert!(!person.shows("| Go on."), "they stand once");
        // They can be sent as they stand.
        assert_eq!(asked(person.press(Key::Enter)).body, ask.body);
    }
}

#[test]
fn words_that_were_not_sent_wait_beside_what_was_written_meanwhile() {
    let mut person = Person::at(SessionState::Idle);
    let ask = person.sends("First.");
    person.types("Second.");
    let refused = Undone::Refused(422, "no".to_owned());
    person.chat.answered(&ask.what, &Err(refused));
    assert!(person.shows("| First.") && person.shows("> Second."));
    assert!(person.chat.holds_words());
    person.press(Key::Ctrl('t'));
    assert_eq!(person.chat.text.as_str(), "First.\nSecond.");
    assert!(!person.shows("| First."));
}

#[test]
fn a_prompt_whose_end_is_not_known_is_never_sent_again_by_itself() {
    let mut person = Person::at(SessionState::Idle);
    let ask = person.sends("Go on.");
    let unknown = Undone::NotKnown("The daemon answered 503".to_owned());
    person.chat.answered(&ask.what, &Err(unknown));
    assert!(person.shows(
        "It is not known whether the prompt was sent. The daemon answered 503. Look whether"
    ));
    assert_eq!(
        person.chat.text.as_str(),
        "",
        "nothing stands ready to go twice"
    );
    person.press(Key::Ctrl('t'));
    assert_eq!(person.chat.text.as_str(), "Go on.");
}

#[test]
fn a_paste_sends_nothing_whether_it_comes_as_text_or_as_keys() {
    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    assert!(matches!(
        person.chat.on_paste("one\r\ntwo\r\n"),
        Does::Redraw
    ));
    assert_eq!(person.chat.text.as_str(), "one\ntwo\n");
    // A console of Windows gives it as keys, all at once.
    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    for key in [
        Key::Char('a'),
        Key::Char('b'),
        Key::Enter,
        Key::Char('c'),
        Key::Enter,
    ] {
        assert!(is_nothing_sent(&person.after(1, key)));
    }
    // An Enter a moment after it is one of it as well, which came late.
    assert!(is_nothing_sent(&person.after(SETTLE_MS - 1, Key::Enter)));
    assert!(person.shows(says::PASTED));
    assert_eq!(person.chat.text.as_str(), "ab\nc\n\n");
    assert_eq!(
        serde_json::from_slice::<Value>(&asked(person.after(SETTLE_MS, Key::Enter)).body)
            .expect("JSON"),
        json!({ "text": "ab\nc\n\n" })
    );
}

#[test]
fn a_tab_of_a_paste_that_comes_as_keys_makes_no_command_of_the_letters_after_it() {
    let mut person = Person::at(SessionState::Running);
    person.press(Key::Char('w'));
    let pasted = [Key::Tab, Key::Char('i'), Key::Char('f')].into_iter();
    let pasted = pasted.chain([Key::Enter, Key::Tab, Key::Esc]);
    for key in pasted.chain("szq".chars().map(Key::Char)) {
        assert!(matches!(person.after(1, key), Does::Redraw | Does::Nothing));
    }
    assert!(person.chat.typing());
    assert_eq!(person.chat.text.as_str(), "\tif\n\tszq");
    // Once the keys rest, a tab is a letter still, and esc alone goes back to the reading.
    person.press(Key::Tab);
    assert!(person.chat.typing());
    person.press(Key::Esc);
    assert!(!person.chat.typing());
    // There a paste stops nothing and interrupts nothing.
    person.press(Key::Char('v'));
    for key in ['s', 'z', 'a', 'd', 'w'] {
        assert!(
            matches!(person.after(1, Key::Char(key)), Does::Redraw) && !person.chat.typing(),
            "{key}"
        );
    }
}

#[test]
fn a_person_who_types_fast_still_sends() {
    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    for key in "quick".chars().map(Key::Char) {
        person.after(AT_ONCE_MS, key);
    }
    asked(person.after(AT_ONCE_MS, Key::Enter));
}

#[test]
fn a_letter_is_a_letter_while_the_person_types_and_the_way_out_stands_in_sight() {
    let mut person = Person::at(SessionState::Running);
    person.press(Key::Tab);
    person.types("szadqwx?");
    person.press(Key::Ctrl('j'));
    person.press(Key::Line);
    assert_eq!(person.chat.text.as_str(), "szadqwx?\n\n");
    assert!(person.shows("esc reads the conversation"));
    assert!(matches!(
        person.press(Key::PageUp),
        Does::Reads(Key::PageUp)
    ));
    assert!(matches!(person.press(Key::Ctrl('c')), Does::Quit));
    person.press(Key::Esc);
    assert!(!person.chat.typing());
    assert!(person.shows("> szadqwx?"), "the words stand");
}

#[test]
fn a_session_that_takes_no_prompt_says_why() {
    let closed = |state: &State| {
        let mut person = Person::at(SessionState::Idle);
        person.chat.state(state);
        person.press(Key::Char('w'));
        let does = person.press(Key::Enter);
        assert!(is_nothing_sent(&does));
        person
    };
    for (stands, why) in [
        (state(SessionState::Ended, false), says::ENDED),
        (state(SessionState::Lost, false), says::LOST),
        (state(SessionState::Idle, true), says::BY_HAND),
    ] {
        let mut person = closed(&stands);
        assert!(person.shows(why), "{why}");
        assert!(!person.chat.typing());
        for key in ['z', 's'] {
            assert!(matches!(person.press(Key::Char(key)), Does::Redraw));
        }
    }
    let worker = Chat::new(Whose {
        session: session(),
        agent: Some(
            "019af463-8f9b-7002-8203-040506070809"
                .parse()
                .expect("an id"),
        ),
    });
    assert_eq!(worker.closed(), Some(says::WORKER));
    // Of a session that ended while the person wrote, the words stand and nothing is sent.
    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    person.types("Go on.");
    person.chat.state(&state(SessionState::Ended, false));
    assert!(is_nothing_sent(&person.press(Key::Enter)));
    assert!(person.shows(says::ENDED) && person.shows("> Go on."));
}

#[test]
fn what_is_too_long_or_empty_is_not_sent_and_stays() {
    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    person.press(Key::Space);
    assert!(is_nothing_sent(&person.press(Key::Enter)));
    assert!(person.shows(says::EMPTY));
    // Each quote takes two bytes in the JSON of the body.
    person.chat.on_paste(&"\"".repeat(PROMPT_MOST / 2));
    assert!(is_nothing_sent(&person.press(Key::Enter)));
    assert!(person.shows("longer than 15 KiB"));
    assert!(person.chat.holds_words());
}

#[test]
fn an_interrupt_goes_without_a_question_in_a_turn_alone_and_a_stop_asks() {
    let mut person = Person::at(SessionState::Idle);
    assert!(is_nothing_sent(&person.press(Key::Char('z'))));
    assert!(person.shows(says::NO_TURN));
    person.chat.state(&state(SessionState::Running, false));
    assert!(
        is_nothing_sent(&person.after(1, Key::Char('z'))),
        "a key of a paste"
    );
    let ask = asked(person.press(Key::Char('z')));
    assert_eq!(ask.target, format!("/v1/sessions/{}/interrupt", session()));
    assert!(person.shows(says::INTERRUPTS));
    assert!(
        is_nothing_sent(&person.press(Key::Char('z'))),
        "one at a time"
    );
    person
        .chat
        .answered(&ask.what, &Err(Undone::Refused(409, "gone".to_owned())));
    assert!(person.shows("Not interrupted. gone."));
    let Does::Open(panel) = person.press(Key::Char('s')) else {
        panic!("a stop asks first");
    };
    assert!(panel.title().starts_with("stop reviewer"));
}

#[test]
fn a_session_that_the_page_does_not_show_takes_a_prompt_too() {
    let mut person = Person::at(SessionState::Idle);
    person.chat.held = None;
    let ask = person.sends("Go on.");
    assert_eq!(ask.target, format!("/v1/sessions/{}/prompt", session()));
    assert!(
        ask.what
            .starts_with("prompt to the session, a run that the page does not show")
    );
}

#[test]
fn nothing_that_is_written_or_said_moves_the_terminal() {
    let hostile = "\u{1b}[2J\u{9b}1m\u{202e}\r\u{7}";
    let mut person = Person::at(SessionState::Idle);
    let ask = person.sends("Go");
    person.chat.on_paste(hostile);
    person
        .chat
        .answered(&ask.what, &Err(Undone::Refused(422, hostile.to_owned())));
    let question = json!({ "kind": "question" });
    let question = waiting(1, &question, hostile);
    person
        .chat
        .hears(&crate::view::tests::page(vec![question], Vec::new()));
    assert!(person.shows(says::ASKS));
    for row in person.rows() {
        let moves = |letter: char| letter.is_control() || letter == '\u{202e}';
        assert!(!row.chars().any(moves), "{row:?}");
    }
}

#[test]
fn a_small_window_keeps_the_line_that_is_written_and_no_row_is_wider_than_it() {
    let mut person = Person::at(SessionState::Running);
    let ask = person.sends("The first prompt, which is long enough to be cut in a narrow window.");
    person.chat.answered(&ask.what, &Ok(()));
    person.types("one two three four five six seven eight nine ten eleven twelve");
    for width in [20, 40, 72, 200] {
        for most in 1..20 {
            let rows = rows(&person.chat, width, most);
            assert!(rows.len() <= usize::from(most), "{width} {most}: {rows:#?}");
            assert!(
                rows.iter().any(|row| row.contains("twelve")),
                "{width} {most}: {rows:#?}"
            );
            for row in rows {
                assert!(width_of(&row) <= width, "{width} {most}: {row}");
            }
        }
    }
}

/// A row of the inbox with an item of this kind, of the session of the tests.
fn waiting(number: u8, kind: &Value, question: &str) -> NeedsRow {
    let body = format!("sha256:{}", "a".repeat(64));
    let words = json!({ "text": question, "cut": false });
    let item: hive_api::contract::inbox::InboxItemView = serde_json::from_value(json!({
        "item": format!("019af463-8f9b-7961-8203-0405060708{number:02}"), "number": number,
        "kind": kind, "question": body, "options": [], "recommended": null, "deadline": null,
        "raised_at": "2030-01-04T09:56:00.000Z", "project": null, "run": null, "agent": null,
        "session": session(), "state": "open", "answer": null, "aside_until": null, "blocked": 0,
        "cold_at": null, "late_costs": null, "unpriced": false, "way": { "kind": "session" },
        "rule_takes": null, "said": { "question": words, "options": [], "answer": null },
    }))
    .expect("an item reads");
    let mut row = crate::view::tests::needs(number, 1, None);
    row.session = Some(session());
    row.open = true;
    row.item = Some(Box::new(item));
    row
}

#[test]
fn a_turn_that_ended_asks_nothing_and_hides_nothing_that_does() {
    let page = |rows: &[&NeedsRow]| {
        let rows = rows.iter().map(|row| (*row).clone()).collect();
        crate::view::tests::page(rows, Vec::new())
    };
    let done = waiting(1, &json!({ "kind": "done" }), "The turn is over.");
    let failure = json!({ "kind": "failure", "cause": { "kind": "crashed" } });
    let failure = waiting(2, &failure, "The session broke.");
    let request = "019af463-8f9b-7a01-8203-040506070809";
    let permission = json!({ "kind": "permission", "request": request });
    let permission = waiting(3, &permission, "May it write the file?");
    let question = waiting(4, &json!({ "kind": "question" }), "Which basket?");
    let warns = |person: &Person| person.shows("The session waits for your answer above.");

    let mut person = Person::at(SessionState::Idle);
    person.press(Key::Char('w'));
    person.chat.hears(&page(&[&done]));
    for said in ["asks you", "needs you", "The turn is over."] {
        assert!(!person.shows(said), "{said}: {:?}", person.rows());
    }
    assert!(!warns(&person));
    person.press(Key::Esc);
    assert!(matches!(person.press(Key::Char('a')), Does::Redraw));
    assert!(person.shows(says::NOTHING_ASKED));
    person.press(Key::Char('w'));

    // What the session waits for stands there, whatever stands before it in the inbox.
    assert!(person.chat.hears(&page(&[&done, &failure, &permission])));
    assert!(person.shows(says::PERMISSION) && person.shows("May it write the file?"));
    assert!(warns(&person));
    person.chat.hears(&page(&[&done, &question, &permission]));
    assert!(person.shows(says::ASKS) && person.shows("Which basket?") && warns(&person));

    // A failure is told, and a prompt waits for no answer to it.
    person.chat.hears(&page(&[&done, &failure]));
    assert!(person.shows(says::NEEDS) && person.shows("The session broke."));
    assert!(!warns(&person));
}

/// The cockpit over the sample, whose installation gives conversations.
pub(super) struct Whole {
    pub(super) cockpit: Cockpit,
    now: Timestamp,
    number: Number,
}

impl Whole {
    /// With the conversation of the first item of the inbox that has a session open.
    pub(super) fn open(session_state: SessionState) -> Self {
        let loaded = Self::loaded();
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        let now = loaded.at;
        cockpit.on(Input::Loaded(Box::new(Ok(loaded))), now);
        let mut whole = Self {
            cockpit,
            now,
            number: Number::default(),
        };
        whole.key(Key::Char('i'));
        whole.opens();
        let state = Came::State(state(session_state, false));
        whole.came(state);
        whole.came(Came::End(Lines::default()));
        whole
    }

    fn loaded() -> crate::load::Loaded {
        let mut table = Table::new();
        let installation = table.answers.get_mut("/v1/installation");
        installation.expect("the installation")["serves"] = json!(["transcripts"]);
        load(&mut table, &ProjectSet::default(), &Stale::all(), None).expect("it loads")
    }

    /// Brings a page whose inbox holds this item alone, of the session whose conversation is open.
    pub(super) fn waits_with(&mut self, mut item: hive_api::contract::inbox::InboxItemView) {
        let page = self.cockpit.page().expect("a page");
        item.session = page.needs_you.iter().find_map(|row| row.session);
        let inbox = crate::load::Inbox::Read {
            items: vec![crate::load::Listed::Item(Box::new(item))],
            more: false,
        };
        self.cockpit.on(Input::Inbox(Box::new(inbox)), self.now);
        let loaded = Input::Loaded(Box::new(Ok(Self::loaded())));
        self.cockpit.on(loaded, self.now);
    }

    /// Opens the conversation of the marked row.
    fn opens(&mut self) {
        let effects = self.key(Key::Char('c'));
        let number = effects.iter().find_map(|effect| match effect {
            Effect::Talk(Talk::Open(number, _)) => Some(*number),
            _ => None,
        });
        self.number = number.expect("a conversation opens");
    }

    fn came(&mut self, came: Came) -> Vec<Effect> {
        let handed = Places::default().hand(came);
        let number = self.number;
        self.cockpit
            .on(Input::Conversation(number, handed), self.now)
    }

    pub(super) fn key(&mut self, key: Key) -> Vec<Effect> {
        self.after(1_000, key)
    }

    /// A key that is read this long after the last, before the next frame.
    pub(super) fn after(&mut self, ms: u64, key: Key) -> Vec<Effect> {
        let ms = hive_core::time::Duration::from_millis(ms).expect("a duration");
        self.now = self.now.checked_add(ms).expect("a time");
        let effects = self.cockpit.on(Input::Key(key, self.now), self.now);
        let drawn = Drawn {
            page: true,
            open: true,
            completes: false,
        };
        self.cockpit.drawn(self.now, drawn);
        effects
    }

    /// A paste as the console of Windows gives it: as keys, all at once. Gives all that they did.
    pub(super) fn pastes(&mut self, text: &str) -> Vec<Effect> {
        let key = |letter| match letter {
            '\n' => Key::Enter,
            '\t' => Key::Tab,
            ' ' => Key::Space,
            letter => Key::Char(letter),
        };
        let keys = text.chars().map(key).enumerate();
        keys.flat_map(|(at, key)| self.after(if at == 0 { 1_000 } else { 1 }, key))
            .collect()
    }

    pub(super) fn writes(&mut self, words: &str) {
        for letter in words.chars() {
            self.key(Key::Char(letter));
        }
    }

    pub(super) fn screen(&self) -> String {
        let mut screen = TextScreen::new(120, 40);
        let _ = screen.draw(&self.cockpit.shown(crate::EXTENSIONS));
        screen.last().to_owned()
    }

    pub(super) fn ends(&mut self, what: &str, answer: Result<(), Undone>) -> Vec<Effect> {
        let what = what.to_owned();
        self.cockpit.on(Input::Answered { what, answer }, self.now)
    }
}

/// The one call of these effects.
pub(super) fn call(effects: Vec<Effect>) -> Ask {
    let mut calls = effects.into_iter().filter_map(|effect| match effect {
        Effect::Ask(ask) => Some(ask),
        _ => None,
    });
    let call = calls.next().expect("a call");
    assert!(calls.next().is_none(), "one call alone");
    call
}

#[test]
fn a_person_writes_to_a_session_from_its_conversation() {
    let mut whole = Whole::open(SessionState::Idle);
    assert!(whole.screen().contains("w writes to the session."));
    whole.key(Key::Char('w'));
    whole.writes("quit");
    // `q` and `x` are letters now, and Backspace takes one away.
    whole.key(Key::Backspace);
    whole
        .cockpit
        .on(Input::Paste("te it\nnow".to_owned()), whole.now);
    let screen = whole.screen();
    assert!(
        screen.contains("> quite it") && screen.contains("now"),
        "{screen}"
    );
    let ask = call(whole.key(Key::Enter));
    assert!(ask.target.ends_with("/prompt"));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body, json!({ "text": "quite it\nnow" }));
    whole.cockpit.on(
        Input::Going {
            what: ask.what.clone(),
        },
        whole.now,
    );
    let screen = whole.screen();
    assert!(screen.contains(says::SENDING), "{screen}");
    assert!(
        !screen.contains(crate::cockpit::WAITING),
        "it is said once: {screen}"
    );
    whole.ends(&ask.what, Ok(()));
    let screen = whole.screen();
    assert!(screen.contains(says::SENT), "{screen}");
    assert!(!screen.contains(crate::cockpit::TAKEN), "{screen}");
    // The transcript brings it, and it stands once.
    let later = whole.now;
    let mut item = json!(said(1, 0, "quite it\nnow"));
    item["at"] = json!(later);
    whole.came(Came::More {
        items: vec![serde_json::from_value(item).expect("an item")],
        passed: 0,
        newer: None,
        again: false,
    });
    let screen = whole.screen();
    assert_eq!(screen.matches("quite it").count(), 1, "{screen}");
    assert!(!screen.contains(says::SENT), "{screen}");
}

#[test]
fn a_paste_as_keys_that_begins_with_a_tab_stays_in_the_field_and_leaves_nothing() {
    let mut whole = Whole::open(SessionState::Running);
    whole.key(Key::Char('w'));
    whole.writes("see ");
    let text = "\tx qq\n\n\tzsad?\n";
    let effects = whole.pastes(text);
    assert!(
        effects.iter().all(|effect| *effect == Effect::Draw),
        "{effects:?}"
    );
    let ask = call(whole.key(Key::Enter));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body, json!({ "text": format!("see {text}") }));
}

#[test]
fn a_paste_as_keys_while_the_person_reads_is_no_command_and_says_so() {
    for text in ["please fix the quotes", "zebra x q", "jz", "jxq", "ks\n"] {
        let mut whole = Whole::open(SessionState::Running);
        // The first key of a paste cannot be told from one of the person.
        let effects = whole.pastes(text);
        let asked = effects
            .iter()
            .filter(|effect| matches!(effect, Effect::Ask(_)));
        assert_eq!(asked.count(), usize::from(text.starts_with('z')), "{text}");
        assert!(!effects.contains(&Effect::Quit), "{text}");
        assert!(!effects.contains(&Effect::Talk(Talk::Close)), "{text}");
        if text.len() > 2 {
            let screen = whole.screen();
            assert!(
                screen.contains("Press w first, and paste it again."),
                "{screen}"
            );
        }
        // No question opened, and once the keys rest each is a command again.
        let effects = whole.key(Key::Char('x'));
        assert!(effects.contains(&Effect::Talk(Talk::Close)), "{text}");
    }
}

#[test]
fn esc_leaves_the_field_as_soon_as_a_paste_is_over() {
    let mut whole = Whole::open(SessionState::Running);
    whole.key(Key::Char('w'));
    whole.pastes("one two");
    whole.after(1, Key::Esc);
    assert!(whole.screen().contains("esc reads the conversation"));
    whole.after(AT_ONCE_MS, Key::Esc);
    let screen = whole.screen();
    assert!(
        screen.contains("w writes") && screen.contains("> one two"),
        "{screen}"
    );
}

#[test]
fn a_paste_that_begins_with_an_enter_says_what_it_sent() {
    let mut whole = Whole::open(SessionState::Idle);
    whole.key(Key::Char('w'));
    whole.writes("see:");
    let ask = call(whole.pastes("\none\ntwo\n"));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body, json!({ "text": "see:" }));
    whole.ends(&ask.what, Ok(()));
    let screen = whole.screen();
    assert!(screen.contains("The paste began with an enter"), "{screen}");
    assert!(
        screen.contains("> one") && screen.contains("two"),
        "{screen}"
    );
    // An Enter soon after it says too why it begins a line, once.
    for _ in 0..2 {
        whole.after(300, Key::Enter);
    }
    let screen = whole.screen();
    assert!(screen.contains("The paste began with an enter"), "{screen}");
    assert_eq!(
        screen.matches("That enter came with a paste").count(),
        1,
        "{screen}"
    );
    // It is said until the next prompt goes out, and of an Enter of the person nothing is.
    let ask = call(whole.key(Key::Enter));
    whole.ends(&ask.what, Ok(()));
    whole.key(Key::Char('a'));
    assert!(!whole.screen().contains("The paste began with an enter"));
}

#[test]
fn a_key_that_is_held_down_interrupts_once() {
    let calls = |effects: Vec<Effect>| {
        let calls = effects.into_iter().filter_map(|effect| match effect {
            Effect::Ask(ask) => Some(ask),
            _ => None,
        });
        calls.collect::<Vec<_>>()
    };
    let mut whole = Whole::open(SessionState::Running);
    let first = call(whole.key(Key::Char('z')));
    whole.ends(&first.what, Ok(()));
    for at in 0..90 {
        // The turn ends, and a prompt that waited begins the next one.
        let now = if (30..60).contains(&at) {
            SessionState::Idle
        } else {
            SessionState::Running
        };
        whole.came(Came::State(state(now, false)));
        assert_eq!(calls(whole.after(33, Key::Char('z'))), [], "{at}");
    }
    assert!(whole.screen().contains("One interrupt was sent."));
    assert_eq!(calls(whole.after(HELD_MS - 1, Key::Char('z'))), []);
    // Once the keys rested, another one is meant.
    let again = call(whole.after(HELD_MS, Key::Char('z')));
    assert!(again.target.ends_with("/interrupt"), "{}", again.target);
    // What the daemon says of it is not taken away by the key that is still held.
    whole.ends(
        &again.what,
        Err(Undone::Refused(422, "It is off.".to_owned())),
    );
    whole.after(33, Key::Char('z'));
    assert!(whole.screen().contains("It is off."));
}

#[test]
fn words_outlive_the_view_and_a_person_who_quits_is_told_of_them() {
    let mut whole = Whole::open(SessionState::Idle);
    whole.key(Key::Char('w'));
    whole.writes("draft");
    whole.key(Key::Esc);
    whole.key(Key::Char('x'));
    assert!(!whole.screen().contains("> draft"));
    whole.opens();
    assert!(whole.screen().contains("> draft"));
    whole.key(Key::Char('x'));
    let quits = |effects: &[Effect]| effects.contains(&Effect::Quit);
    assert!(!quits(&whole.key(Key::Char('q'))));
    assert!(
        whole
            .screen()
            .contains("What you wrote in a conversation was not sent")
    );
    assert!(quits(&whole.key(Key::Char('q'))));
}

#[test]
fn a_refusal_that_comes_after_the_conversation_was_closed_is_said_and_the_words_are_kept() {
    let mut whole = Whole::open(SessionState::Idle);
    whole.key(Key::Char('w'));
    whole.writes("hello");
    let ask = call(whole.key(Key::Enter));
    whole.key(Key::Esc);
    whole.key(Key::Char('x'));
    whole.ends(
        &ask.what,
        Err(Undone::Refused(422, "Steering is off.".to_owned())),
    );
    let screen = whole.screen();
    assert!(screen.contains("Refused. Steering is off."), "{screen}");
    whole.key(Key::Char('j'));
    whole.key(Key::Char('k'));
    whole.opens();
    assert!(whole.screen().contains("> hello"));
}

#[test]
fn a_question_over_the_conversation_closes_to_it() {
    let mut whole = Whole::open(SessionState::Running);
    whole.key(Key::Char('s'));
    assert!(whole.screen().contains("stop "));
    // What is written meanwhile comes to the conversation beneath.
    whole.came(Came::More {
        items: vec![said(1, 0, "written beneath")],
        passed: 0,
        newer: None,
        again: false,
    });
    let effects = whole.key(Key::Esc);
    assert!(!effects.contains(&Effect::Talk(Talk::Close)));
    let screen = whole.screen();
    assert!(screen.contains("written beneath"), "{screen}");
    whole.key(Key::Char('s'));
    let ask = call(whole.key(Key::Enter));
    assert!(ask.target.ends_with("/stop"));
    assert!(whole.screen().contains("CONVERSATION"));
}

#[test]
fn a_wheel_that_comes_as_arrows_is_no_paste() {
    // Twenty notches of three arrows each.
    let wheel = |whole: &mut Whole, key: Key| {
        for at in 0..60 {
            whole.after(if at % 3 == 0 { 60 } else { 1 }, key);
        }
    };
    let long = || {
        let mut whole = Whole::open(SessionState::Idle);
        let items = (1..=60).map(|n| said(n, 0, &format!("line {n}.")));
        whole.came(Came::More {
            items: items.collect(),
            passed: 0,
            newer: None,
            again: false,
        });
        whole.screen();
        whole
    };
    // It moves the conversation as arrows of a person do.
    let (mut by_wheel, mut by_hand) = (long(), long());
    let end = by_hand.screen();
    wheel(&mut by_wheel, Key::Up);
    for _ in 0..60 {
        by_hand.key(Key::Up);
    }
    let screen = by_wheel.screen();
    assert_ne!(screen, end, "it moved");
    assert_eq!(screen, by_hand.screen());
    // Nor does one make the next Enter a letter of a paste.
    by_wheel.key(Key::Char('w'));
    by_wheel.writes("Go on.");
    wheel(&mut by_wheel, Key::Down);
    let ask = call(by_wheel.after(60, Key::Enter));
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body, json!({ "text": "Go on." }));
}

/// The id of the event that records a prompt, and the id that Hive gave the prompt.
const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";
const PROMPT: &str = "prompt-07";

/// The one route that is read among the effects, held by the document of the API.
fn route(effects: &[Effect]) -> Option<(crate::cockpit::Reading, String)> {
    let mut routes = effects.iter().filter_map(|effect| match effect {
        Effect::Read(number, target) => Some((*number, target.clone())),
        _ => None,
    });
    let first = routes.next()?;
    assert!(routes.next().is_none(), "one at a time");
    let held = crate::actions::tests::held_by_the_api("GET", &first.1);
    assert_eq!(held, Ok(()));
    Some(first)
}

/// A page of the log with the signs of these prompts.
fn reached(prompts: &[&str]) -> Vec<u8> {
    let event = |id| json!({"kind": "session.prompt_reached", "data": {"harness_id": id}});
    let items = prompts
        .iter()
        .map(|id| json!({"state": "read", "event": event(id)}));
    let items: Vec<Value> = items.collect();
    json!({"items": items, "next": null})
        .to_string()
        .into_bytes()
}

#[test]
fn a_prompt_that_the_session_took_up_says_so_until_the_conversation_holds_it() {
    let mut whole = Whole::open(SessionState::Running);
    whole.key(Key::Char('w'));
    whole.writes("quite");
    let what = call(whole.key(Key::Enter)).what;
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "m1.ab.9"});
    let recorded = Input::Recorded {
        what: what.clone(),
        accepted: serde_json::from_value(accepted).expect("an answer"),
    };
    whole.cockpit.on(recorded, whole.now);
    let (number, target) = route(&whole.ends(&what, Ok(()))).expect("its event is read");
    assert_eq!(target, format!("/v1/events/{EVENT}"));
    let event = json!({"item": {"state": "read", "event": {"data": {"prompt": PROMPT}}}});
    let event = Input::Read(number, Ok(event.to_string().into_bytes()));
    let (number, target) = route(&whole.cockpit.on(event, whole.now)).expect("the sign is read");
    assert!(
        target.ends_with("&kind=session.prompt_reached&after=m1.ab.9"),
        "{target}"
    );
    // The prompt of somebody else was taken up, and nothing more is asked until something comes.
    let other = Input::Read(number, Ok(reached(&["prompt-06"])));
    assert_eq!(route(&whole.cockpit.on(other, whole.now)), None);
    assert!(whole.screen().contains("Sent. The session is in a turn"));

    let more = |items| Came::More {
        items,
        passed: 0,
        newer: None,
        again: false,
    };
    let (number, _) = route(&whole.came(more(Vec::new()))).expect("it looks again");
    let sign = Input::Read(number, Ok(reached(&["prompt-06", PROMPT])));
    let effects = whole.cockpit.on(sign, whole.now);
    assert_eq!(effects, [Effect::Draw], "it is drawn, and asked of no more");
    let screen = whole.screen();
    assert!(screen.contains(says::TAKEN_UP), "{screen}");
    assert!(screen.contains("quite"), "{screen}");
    let mut item = json!(said(1, 0, "quite"));
    item["at"] = json!(whole.now);
    whole.came(more(vec![serde_json::from_value(item).expect("an item")]));
    assert!(!whole.screen().contains(says::TAKEN_UP));
}

#[test]
fn a_prompt_that_was_taken_up_before_the_session_ended_says_both() {
    let mut person = Person::at(SessionState::Running);
    let what = person.sends("Go on.").what;
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "m1.ab.9"});
    let accepted: Accepted = serde_json::from_value(accepted).expect("an answer");
    person.chat.recorded(&what, &accepted);
    person.chat.answered(&what, &Ok(()));
    assert!(person.chat.reads().is_some());
    let event = json!({"item": {"event": {"data": {"prompt": PROMPT}}}});
    assert!(!person.chat.read(Ok(event.to_string().into_bytes())));
    assert!(person.chat.reads().is_some());
    assert!(!person.chat.read(Ok(reached(&[]))));
    assert_eq!(person.chat.reads(), None);
    // The session ends before the log is read once more.
    person.chat.state(&state(SessionState::Ended, false));
    assert!(person.shows(says::NEVER_SEEN));
    assert!(person.chat.reads().is_some());
    assert!(person.chat.read(Ok(reached(&[PROMPT]))));
    assert!(person.shows(says::TAKEN_UP_AND_ENDED));
    assert!(!person.shows(says::NEVER_SEEN));
    person.chat.state(&state(SessionState::Ended, false));
    assert!(person.shows(says::TAKEN_UP_AND_ENDED), "it stays so");
    person.press(Key::Ctrl('t'));
    assert!(person.shows("> Go on."), "the words are back in the field");
    assert!(!person.shows(says::TAKEN_UP_AND_ENDED));
}

/// Sends what the field holds, as a prompt that the session takes up.
fn takes_up(person: &mut Person) {
    let what = asked(person.press(Key::Enter)).what;
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "m1.ab.9"});
    let accepted: Accepted = serde_json::from_value(accepted).expect("an answer");
    person.chat.recorded(&what, &accepted);
    person.chat.answered(&what, &Ok(()));
    assert!(person.chat.reads().is_some());
    let event = json!({"item": {"event": {"data": {"prompt": PROMPT}}}});
    assert!(!person.chat.read(Ok(event.to_string().into_bytes())));
    assert!(person.chat.reads().is_some());
    assert!(person.chat.read(Ok(reached(&[PROMPT]))));
}

/// The conversation holds the words of a prompt in the end, but not where the session ended first. The terminal shows
/// the first line of it alone, so the person gets them back.
#[test]
fn the_words_that_a_session_took_up_come_back_only_where_it_is_over() {
    const BACK: &str = "ctrl+t takes the words back";
    let mut person = Person::at(SessionState::Running);
    person.chat.on_paste("Mend it.\nThen test it.");
    takes_up(&mut person);
    assert!(person.shows(says::TAKEN_UP) && !person.shows(BACK));
    person.press(Key::Ctrl('t'));
    assert!(person.shows(says::TAKEN_UP), "it stands as before");
    // A node that is away for a while reports none of its sessions, and then this one again.
    person.chat.state(&state(SessionState::Lost, false));
    assert!(person.shows(says::TAKEN_UP_AND_ENDED) && person.shows(BACK));
    person.chat.state(&state(SessionState::Running, false));
    assert!(person.shows(says::TAKEN_UP) && !person.shows(BACK));
    person.chat.state(&state(SessionState::Ended, false));
    assert!(person.shows(BACK) && !person.shows("Then test it."));
    person.press(Key::Ctrl('t'));
    assert!(person.shows("Mend it.") && person.shows("Then test it."));
    assert!(!person.shows(says::TAKEN_UP_AND_ENDED) && !person.shows(BACK));
}

#[test]
fn the_event_of_another_call_says_nothing_of_a_prompt() {
    let mut person = Person::at(SessionState::Running);
    let what = person.sends("Go on.").what;
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "m1.ab.9"});
    let accepted: Accepted = serde_json::from_value(accepted).expect("an answer");
    person.chat.recorded("another", &accepted);
    person.chat.answered(&what, &Ok(()));
    assert_eq!(person.chat.reads(), None);
}
