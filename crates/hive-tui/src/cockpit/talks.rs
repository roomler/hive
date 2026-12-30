//! The door to a conversation: the key that opens one, on every row that has one, and what goes
//! between the cockpit and the threads that read it.

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::views::SessionState;
use hive_core::id::{AgentId, SessionId};
use serde_json::json;

use super::*;
use crate::draw::TextScreen;
use crate::draw::colour::Ink;
use crate::draw::paint::Piece as Row;
use crate::extend::{Panel, PanelStep, Reply};
use crate::load::load;
use crate::page::sample::{AT, Table, id, id_of};
use crate::transcript::field::{Does, Field};
use crate::transcript::hand::Places;
use crate::transcript::pages::{Piece, Whose};
use crate::transcript::view::{Came, State};
use crate::view::keys::Binding;
use crate::view::{Marked, NO_CONVERSATION, Selected};

/// The cockpit over the page of the sample, whose installation gives conversations where `serves`
/// says so, and the time of the page.
fn cockpit(serves: bool) -> (Cockpit, Timestamp) {
    let mut table = Table::new();
    let served = if serves {
        json!(["transcripts"])
    } else {
        json!([])
    };
    table
        .answers
        .get_mut("/v1/installation")
        .expect("the installation")["serves"] = served;
    let loaded =
        load(&mut table, &ProjectSet::default(), &Stale::all(), None).expect("the sample loads");
    let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
    cockpit.extensions = &[];
    let at = loaded.at;
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), at);
    (cockpit, at)
}

/// Marks the row that `is` holds of.
fn mark(cockpit: &mut Cockpit, is: impl Fn(&Selected, &Page) -> bool) {
    let page = cockpit.page.clone().expect("a page");
    let rows = cockpit.view.rows(&page);
    let row = rows.into_iter().find(|row| is(row, &page));
    cockpit.view.selected = Some(row.expect("the sample has the row"));
}

/// Marks the card of the agent named `name`.
fn mark_card(cockpit: &mut Cockpit, name: &str) {
    mark(cockpit, |row, page| {
        let Selected::Card(run, agent) = row else {
            return false;
        };
        page.runs
            .iter()
            .filter(|block| block.run == *run)
            .flat_map(|block| &block.cards)
            .any(|card| card.branch.agent == *agent && card.name == name)
    });
}

fn press(cockpit: &mut Cockpit, key: char, at: Timestamp) -> Vec<Effect> {
    cockpit.on(Input::Key(Key::Char(key), at), at)
}

/// What `effects` ask for a conversation.
fn talks(effects: Vec<Effect>) -> Vec<Talk> {
    let talk = |effect| match effect {
        Effect::Talk(talk) => Some(talk),
        _ => None,
    };
    effects.into_iter().filter_map(talk).collect()
}

/// Whose conversation the key opens, and the number of the view.
fn opened(cockpit: &mut Cockpit, at: Timestamp) -> Option<(Number, Whose)> {
    let talks = talks(press(cockpit, 'c', at));
    let Some(Talk::Open(number, whose)) = talks.first() else {
        assert_eq!(talks, []);
        return None;
    };
    assert_eq!(talks[1..], [Talk::State], "what the log knows is asked too");
    Some((*number, *whose))
}

fn screen(cockpit: &Cockpit) -> String {
    let mut screen = TextScreen::new(120, 40);
    let _ = screen.draw(&cockpit.shown(&[]));
    screen.last().to_owned()
}

fn came(number: Number, came: Came) -> Input {
    Input::Conversation(number, Places::default().hand(came))
}

/// The end of a conversation with one item of these words.
fn end(words: &str) -> Came {
    let item = json!({
        "id": "9.0", "at": null, "by": "agent", "request": null,
        "content": { "kind": "words", "text": {
            "text": words, "bytes": words.len(), "cut": false, "masked": 0,
        } },
    });
    Came::End(Piece {
        items: vec![serde_json::from_value(item).expect("an item")],
        older: Some("8.a".parse().expect("a cursor")),
        ..Piece::default()
    })
}

#[test]
fn no_key_and_no_word_of_a_conversation_stands_where_the_installation_gives_none() {
    let (mut cockpit, at) = cockpit(false);
    mark_card(&mut cockpit, "reviewer");
    let before = screen(&cockpit);
    assert!(!before.contains("conversation"), "{before}");
    assert_eq!(press(&mut cockpit, 'c', at), []);
    press(&mut cockpit, '?', at);
    assert!(!screen(&cockpit).contains("the conversation of the row"));
}

/// The conversation asks for an answer to an open item of its session, and never for one to an item that was
/// answered, whatever its answer asks of the person.
#[test]
fn the_conversation_asks_for_no_answer_to_an_item_that_was_answered() {
    let asks = |more: serde_json::Value| {
        let mut table = Table::new();
        let installation = table.answers.get_mut("/v1/installation");
        installation.expect("the installation")["serves"] = json!(["transcripts", "inbox"]);
        let mut item = json!({
            "item": id(961), "number": 1, "kind": {"kind": "permission", "request": id(962)},
            "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null, "deadline": null,
            "raised_at": "2030-01-04T09:56:00.000Z", "project": id(910), "run": id(930),
            "agent": id(944), "session": id(953), "state": "open", "answer": null,
            "aside_until": null, "blocked": 0, "cold_at": null, "late_costs": null,
            "unpriced": false, "way": {"kind": "session"}, "rule_takes": null,
        });
        for (name, value) in more.as_object().expect("the members") {
            item[name] = value.clone();
        }
        let page =
            json!({"cursor": "m1.ab.7", "at": AT, "narrowed": null, "items": [item], "next": null});
        table.answers.insert("/v1/inbox".to_owned(), page);
        let (narrowing, stale) = (ProjectSet::default(), Stale::all());
        let loaded = load(&mut table, &narrowing, &stale, None).expect("the sample loads");
        let inbox = crate::load::inbox(&mut table, &narrowing, &stale, &loaded);
        let inbox = inbox.expect("the lists were asked");
        let (mut cockpit, _) = Cockpit::new(narrowing);
        let at = loaded.at;
        cockpit.on(Input::Inbox(Box::new(inbox)), at);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded))), at);
        mark(&mut cockpit, |row, _| matches!(row, Selected::NeedsYou(_)));
        let (number, whose) = opened(&mut cockpit, at).expect("a conversation opens");
        assert_eq!(whose.session, id_of(953));
        let state = State {
            session: Some((SessionState::Waiting, at)),
            tool: None,
            by_hand: Some(false),
        };
        cockpit.on(came(number, Came::State(state)), at);
        cockpit.on(came(number, end("The words of the session.")), at);
        screen(&cockpit).contains("The session asks for your permission.")
    };
    assert!(asks(json!({})), "an open one is asked for");
    for went in [
        "on_its_way",
        "not_reached",
        "needs_words",
        "another_call",
        "rule_over",
        "unknown",
        "later",
    ] {
        let answer = json!({
            "event": id(970), "by": {"kind": "person", "person": id(900)},
            "at": "2030-01-04T09:57:00.000Z", "choice": 0, "went": {"kind": went},
        });
        assert!(
            !asks(json!({"state": "answered", "answer": answer})),
            "{went}"
        );
    }
}

#[test]
fn the_key_opens_the_conversation_of_every_row_that_has_one() {
    let (mut cockpit, at) = cockpit(true);
    assert!(screen(&cockpit).contains(" c conversation "));
    let of = |cockpit: &Cockpit, name: &str| {
        let page = cockpit.page.as_ref().expect("a page");
        let mut cards = page.runs.iter().flat_map(|block| &block.cards);
        let card = cards.find(|card| card.name == name).expect("the card");
        (card.session, card.branch.agent)
    };
    let own = |session: Option<SessionId>| {
        session.map(|session| Whose {
            session,
            agent: None,
        })
    };
    let whose = |cockpit: &mut Cockpit| {
        let opened = opened(cockpit, at).map(|(_, whose)| whose);
        assert_eq!(talks(press(cockpit, 'x', at)), [Talk::Close]);
        opened
    };
    // An agent with a live session.
    let (reviewer, _) = of(&cockpit, "reviewer");
    mark_card(&mut cockpit, "reviewer");
    assert_eq!(whose(&mut cockpit), own(reviewer));
    // Its item of NEEDS YOU.
    mark(&mut cockpit, |row, page| {
        matches!(row, Selected::NeedsYou(_))
            && page.session_of(row).map(|held| held.session) == reviewer
    });
    assert_eq!(whose(&mut cockpit), own(reviewer));
    // An agent whose session ended.
    let (live, _) = of(&cockpit, "developer-1");
    assert_eq!(live, None);
    mark_card(&mut cockpit, "developer-1");
    assert!(whose(&mut cockpit).is_some_and(|whose| whose.agent.is_none()));
    // A worker inside the session of another agent, below its host.
    let (host, _) = of(&cockpit, "developer-2");
    let (_, reader): (_, AgentId) = of(&cockpit, "reader");
    mark_card(&mut cockpit, "reader");
    let expected = Whose {
        session: host.expect("a live session"),
        agent: Some(reader),
    };
    assert_eq!(whose(&mut cockpit), Some(expected));
    // A run: its first agent.
    let (coordinator, _) = of(&cockpit, "coordinator");
    mark(&mut cockpit, |row, _| matches!(row, Selected::Run(_)));
    assert_eq!(whose(&mut cockpit), own(coordinator));
}

#[test]
fn a_row_without_a_conversation_says_so() {
    let (mut cockpit, at) = cockpit(true);
    cockpit.view.selected = None;
    assert_eq!(talks(press(&mut cockpit, 'c', at)), []);
    assert!(screen(&cockpit).contains(NO_CONVERSATION));
}

#[test]
fn a_conversation_that_was_opened_from_the_inbox_closes_to_it() {
    let (mut cockpit, at) = cockpit(true);
    press(&mut cockpit, 'i', at);
    press(&mut cockpit, 'j', at);
    let marked = |cockpit: &Cockpit| match &cockpit.view.overlay {
        Some(Overlay::Inbox(mark)) => Some(*mark),
        _ => None,
    };
    let before: Option<Marked> = marked(&cockpit);
    assert!(before.is_some());
    assert!(opened(&mut cockpit, at).is_some());
    assert_eq!(marked(&cockpit), None);
    assert_eq!(talks(press(&mut cockpit, 'x', at)), [Talk::Close]);
    assert_eq!(marked(&cockpit), before);
}

#[test]
fn only_what_comes_for_the_open_conversation_is_shown_and_its_stream_ends_with_it() {
    let (mut cockpit, at) = cockpit(true);
    mark_card(&mut cockpit, "reviewer");
    let (first, _) = opened(&mut cockpit, at).expect("it opens");
    assert_eq!(
        cockpit.on(came(first, end("the first")), at),
        [Effect::Draw]
    );
    let shown = screen(&cockpit);
    assert!(shown.contains("| the first"), "{shown}");
    assert!(shown.contains("CONVERSATION  reviewer of "), "{shown}");
    // Older lines are asked for by the view.
    let place: TranscriptCursor = "8.a".parse().expect("a cursor");
    assert_eq!(talks(press(&mut cockpit, 'g', at)), [Talk::Older(place)]);
    assert_eq!(talks(press(&mut cockpit, 'x', at)), [Talk::Close]);
    mark_card(&mut cockpit, "coordinator");
    let (second, _) = opened(&mut cockpit, at).expect("it opens");
    assert_ne!(first, second);
    // What was on its way for the first is not shown in the second.
    assert_eq!(cockpit.on(came(first, end("the first")), at), []);
    assert!(!screen(&cockpit).contains("| the first"));
    cockpit.on(came(second, end("the second")), at);
    assert!(screen(&cockpit).contains("| the second"));
}

#[test]
fn what_the_log_knows_is_asked_again_after_each_load() {
    let (mut cockpit, at) = cockpit(true);
    let loaded = cockpit.loaded.clone().expect("the answers");
    let again =
        |cockpit: &mut Cockpit| talks(cockpit.on(Input::Loaded(Box::new(Ok(loaded.clone()))), at));
    assert_eq!(again(&mut cockpit), [], "no conversation is open");
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at);
    assert_eq!(again(&mut cockpit), [Talk::State]);
    // A read of the inbox alone says of no event.
    cockpit.asking.inbox = true;
    assert_eq!(again(&mut cockpit), []);
}

/// A part of another block that gives each conversation a field.
struct Fields;

impl Extension for Fields {
    fn bindings(&self) -> &'static [Binding] {
        &[]
    }

    fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
        None
    }

    fn field(&self, _: Whose) -> Option<Box<dyn Field>> {
        Some(Box::new(Written::default()))
    }
}

/// A field that writes after `w`, sends on Enter, and opens a question on `s`. It shows its words, how its
/// last call ended, which event recorded it, and what it read. It reads once for each event.
#[derive(Default)]
struct Written {
    typing: bool,
    words: String,
    ended: String,
    event: String,
    wants: bool,
    read: String,
    heard: usize,
}

impl Field for Written {
    fn rows(&self, _: u16, _: u16) -> Vec<Vec<Row>> {
        let said = format!(
            "words [{}] ended [{}] event [{}] read [{}] heard {}",
            self.words, self.ended, self.event, self.read, self.heard
        );
        vec![vec![(said, Ink::Text)]]
    }

    fn typing(&self) -> bool {
        self.typing
    }

    fn on_key(&mut self, key: Key, _: Timestamp) -> Does {
        match key {
            Key::Char('w') if !self.typing => self.typing = true,
            Key::Char('s') if !self.typing => return Does::Open(Box::new(Sure::default())),
            Key::Esc => self.typing = false,
            Key::Enter => return Does::Send(call("a prompt")),
            Key::Ctrl('c') => return Does::Quit,
            Key::Backspace => {
                self.words.pop();
            }
            Key::Char(letter) => self.words.push(letter),
            _ => return Does::Say("no such key".to_owned()),
        }
        Does::Redraw
    }

    fn on_paste(&mut self, text: &str) -> Does {
        self.words.push_str(text);
        Does::Redraw
    }

    fn hears(&mut self, _: &Page) -> bool {
        self.heard += 1;
        true
    }

    fn recorded(&mut self, what: &str, accepted: &Accepted) {
        self.event = format!("{what} {}", accepted.cursor.as_str());
        self.wants = true;
    }

    fn answered(&mut self, what: &str, answer: &Result<(), Undone>) {
        self.ended = format!("{what} {}", answer.is_ok());
    }

    fn reads(&mut self) -> Option<String> {
        core::mem::take(&mut self.wants).then(|| "/v1/x".to_owned())
    }

    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        self.read =
            answer.map_or_else(|asked| why(&asked), |body| String::from_utf8(body).unwrap());
        self.read != "nothing"
    }

    fn holds_words(&self) -> bool {
        !self.words.is_empty()
    }
}

fn call(what: &str) -> Ask {
    Ask {
        what: what.to_owned(),
        method: "POST",
        target: "/v1/x".to_owned(),
        body: Vec::new(),
    }
}

/// A question that a yes answers. It says when its last key was read.
#[derive(Default)]
struct Sure(Option<Timestamp>);

impl Panel for Sure {
    fn title(&self) -> String {
        "sure?".to_owned()
    }

    fn lines(&self, _: u16) -> Vec<String> {
        vec![format!("y, read at {:?}", self.0)]
    }

    fn read_at(&mut self, read: Timestamp) {
        self.0 = Some(read);
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        match key {
            Key::Char('y') => PanelStep::Ask(call("a stop")),
            Key::Char('s') => PanelStep::Send(call("a stop")),
            _ => PanelStep::Close,
        }
    }
}

/// The cockpit with the conversation of the agent `reviewer` open, which has a field.
fn written() -> (Cockpit, Timestamp, Number) {
    let (mut cockpit, at) = cockpit(true);
    cockpit.extensions = &[&Fields];
    mark_card(&mut cockpit, "reviewer");
    let (number, _) = opened(&mut cockpit, at).expect("it opens");
    (cockpit, at, number)
}

/// Presses keys, a second apart, each before a frame. Gives what the last one did.
fn keys(cockpit: &mut Cockpit, now: &mut Timestamp, keys: &[Key]) -> Vec<Effect> {
    let mut effects = Vec::new();
    for key in keys {
        let second = hive_core::time::Duration::from_millis(1_000).expect("a second");
        *now = now.checked_add(second).expect("a time");
        effects = cockpit.on(Input::Key(*key, *now), *now);
        let drawn = Drawn {
            page: true,
            open: true,
            completes: false,
        };
        cockpit.drawn(*now, drawn);
    }
    effects
}

fn ended(cockpit: &mut Cockpit, at: Timestamp, what: &str, answer: Result<(), Undone>) {
    let what = what.to_owned();
    cockpit.on(Input::Answered { what, answer }, at);
}

fn refused() -> Result<(), Undone> {
    Err(Undone::Refused(422, "it is off".to_owned()))
}

#[test]
fn a_field_takes_keys_and_pastes_and_says_itself_how_its_calls_ended() {
    let (mut cockpit, mut at, _) = written();
    let write = [
        Key::Char('w'),
        Key::Char('q'),
        Key::Char('x'),
        Key::Backspace,
    ];
    keys(&mut cockpit, &mut at, &write);
    cockpit.on(Input::Paste("z".to_owned()), at);
    let shown = screen(&cockpit);
    assert!(shown.contains("words [qz]"), "{shown}");
    // The key line names no key of the page, since each is a letter now.
    assert!(
        !shown.contains("q quit") && shown.contains("each key is a letter"),
        "{shown}"
    );
    let effects = keys(&mut cockpit, &mut at, &[Key::Enter]);
    assert_eq!(effects, [Effect::Draw, Effect::Ask(call("a prompt"))]);
    assert_eq!(cockpit.unanswered(), ["a prompt"]);
    assert_eq!(cockpit.outcome, None, "the field says it");
    // Another of the same name gets a name of its own, and the field hears its own name of both.
    let effects = keys(&mut cockpit, &mut at, &[Key::Enter]);
    assert_eq!(effects, [Effect::Draw, Effect::Ask(call("a prompt (2)"))]);
    ended(&mut cockpit, at, "a prompt (2)", refused());
    assert!(screen(&cockpit).contains("ended [a prompt false]"));
    ended(&mut cockpit, at, "a prompt", Ok(()));
    assert!(screen(&cockpit).contains("ended [a prompt true]"));
    assert_eq!(cockpit.outcome, None);
    assert_eq!(cockpit.unanswered(), [""; 0]);
}

/// The number of the one read among `effects`, or `None` for none.
fn read_of(effects: &[Effect]) -> Option<Reading> {
    let mut reads = effects.iter().filter_map(|effect| match effect {
        Effect::Read(number, target) => {
            assert_eq!(target, "/v1/x");
            Some(*number)
        }
        _ => None,
    });
    let first = reads.next();
    assert_eq!(reads.next(), None, "one at a time");
    first
}

/// The daemon took the call `what`, which the event numbered `n` records. Gives what the cockpit does then.
fn took(cockpit: &mut Cockpit, at: Timestamp, what: &str, n: u32) -> Vec<Effect> {
    let accepted = tests::recorded(n);
    let of = what.to_owned();
    assert_eq!(cockpit.on(Input::Recorded { what: of, accepted }, at), []);
    let what = what.to_owned();
    let answer = Ok(());
    cockpit.on(Input::Answered { what, answer }, at)
}

#[test]
fn a_field_hears_which_event_records_its_call_and_reads_after_it() {
    let (mut cockpit, mut at, number) = written();
    let write = [Key::Char('w'), Key::Enter, Key::Enter];
    keys(&mut cockpit, &mut at, &write);
    // Each by the name that the field gave it, also where the cockpit gave it another.
    let effects = took(&mut cockpit, at, "a prompt (2)", 3);
    let event = format!("event [a prompt {}]", tests::recorded(3).cursor.as_str());
    assert!(screen(&cockpit).contains(&event), "{}", screen(&cockpit));
    let first = read_of(&effects).expect("it reads");
    // It waits for the answer before it asks again, and what comes then asks at once.
    assert_eq!(read_of(&took(&mut cockpit, at, "a prompt", 4)), None);
    let effects = cockpit.on(Input::Read(first, Ok(b"one".to_vec())), at);
    assert_eq!(effects.first(), Some(&Effect::Draw));
    assert!(screen(&cockpit).contains("read [one]"));
    let second = read_of(&effects).expect("it reads again");
    let effects = cockpit.on(Input::Read(second, Ok(b"nothing".to_vec())), at);
    assert_eq!(effects, [], "a field that did not change is not drawn");

    // Items that come are a time to read as well.
    let field = cockpit.view.conversation().and_then(|view| view.field());
    let accepted = tests::recorded(5);
    field.expect("a field").recorded("a prompt", &accepted);
    let effects = cockpit.on(came(number, end("more")), at);
    assert!(read_of(&effects).is_some());
}

#[test]
fn two_conversations_hear_each_of_its_own_call_alone() {
    let (mut cockpit, mut at, _) = written();
    let send = [Key::Char('w'), Key::Char('a'), Key::Enter];
    keys(&mut cockpit, &mut at, &send);
    keys(&mut cockpit, &mut at, &[Key::Esc, Key::Char('x')]);
    mark_card(&mut cockpit, "developer-2");
    opened(&mut cockpit, at).expect("it opens");
    keys(&mut cockpit, &mut at, &send);
    // The call of the first was numbered first, and the second is in sight.
    let effects = took(&mut cockpit, at, "a prompt (2)", 5);
    assert!(screen(&cockpit).contains(&format!(
        "event [a prompt {}]",
        tests::recorded(5).cursor.as_str()
    )));
    let own = read_of(&effects).expect("it reads");
    took(&mut cockpit, at, "a prompt", 4);
    assert!(
        screen(&cockpit).contains(&format!(
            "event [a prompt {}]",
            tests::recorded(5).cursor.as_str()
        )),
        "{}",
        screen(&cockpit)
    );
    cockpit.on(Input::Read(own, Ok(b"five".to_vec())), at);
    assert!(screen(&cockpit).contains("read [five]"));
}

/// A field that holds nothing goes as its conversation closes. The one that comes in its place asked for nothing.
#[test]
fn a_field_that_is_new_is_not_handed_the_answer_to_the_read_of_the_one_before() {
    let (mut cockpit, mut at, _) = written();
    keys(&mut cockpit, &mut at, &[Key::Char('w'), Key::Enter]);
    let first = read_of(&took(&mut cockpit, at, "a prompt", 3)).expect("it reads");
    keys(&mut cockpit, &mut at, &[Key::Esc, Key::Char('x')]);
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at).expect("it opens again");
    keys(&mut cockpit, &mut at, &[Key::Char('w'), Key::Enter]);
    assert_eq!(read_of(&took(&mut cockpit, at, "a prompt", 4)), None);
    let effects = cockpit.on(Input::Read(first, Ok(b"of the one before".to_vec())), at);
    let shown = screen(&cockpit);
    assert!(shown.contains("read []"), "{shown}");
    let own = read_of(&effects).expect("its own read goes now");
    cockpit.on(Input::Read(own, Ok(b"its own".to_vec())), at);
    assert!(screen(&cockpit).contains("read [its own]"));
}

#[test]
fn a_field_of_a_closed_conversation_is_handed_its_answer_and_asks_for_nothing() {
    let (mut cockpit, mut at, _) = written();
    let write = [Key::Char('w'), Key::Char('a'), Key::Enter, Key::Enter];
    keys(&mut cockpit, &mut at, &write);
    let effects = took(&mut cockpit, at, "a prompt", 3);
    let first = read_of(&effects).expect("it reads");
    keys(&mut cockpit, &mut at, &[Key::Esc, Key::Char('x')]);
    assert!(!cockpit.talks_now());
    let effects = took(&mut cockpit, at, "a prompt (2)", 4);
    assert_eq!(read_of(&effects), None);
    let effects = cockpit.on(Input::Read(first, Ok(b"one".to_vec())), at);
    assert_eq!(
        effects,
        [],
        "nothing of it is in sight, and it asks no more"
    );

    mark_card(&mut cockpit, "developer-2");
    opened(&mut cockpit, at).expect("it opens");
    let shown = screen(&cockpit);
    assert!(shown.contains("event [] read []"), "{shown}");
    keys(&mut cockpit, &mut at, &[Key::Char('x')]);
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at);
    let shown = screen(&cockpit);
    let event = format!(
        "event [a prompt {}] read [one]",
        tests::recorded(4).cursor.as_str()
    );
    assert!(shown.contains(&event), "{shown}");
}

#[test]
fn keys_of_a_text_do_nothing_where_nobody_types() {
    let (mut cockpit, mut at, _) = written();
    for key in [Key::Backspace, Key::Delete, Key::Line, Key::Other] {
        assert_eq!(keys(&mut cockpit, &mut at, &[key]), [], "{key:?}");
    }
    keys(&mut cockpit, &mut at, &[Key::Char('x')]);
    for key in [Key::Backspace, Key::Delete, Key::Line, Key::Other] {
        assert_eq!(keys(&mut cockpit, &mut at, &[key]), [], "{key:?}");
    }
}

#[test]
fn a_field_of_a_closed_conversation_is_kept_and_an_end_that_is_bad_is_said_for_it() {
    let (mut cockpit, mut at, _) = written();
    let write = [
        Key::Char('w'),
        Key::Char('a'),
        Key::Enter,
        Key::Esc,
        Key::Char('x'),
    ];
    let effects = keys(&mut cockpit, &mut at, &write);
    assert_eq!(talks(effects), [Talk::Close]);
    ended(&mut cockpit, at, "a prompt", refused());
    assert!(screen(&cockpit).contains("Refused. it is off"));
    keys(&mut cockpit, &mut at, &[Key::Char('j'), Key::Char('k')]);
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at);
    let shown = screen(&cockpit);
    assert!(
        shown.contains("words [a] ended [a prompt false]"),
        "{shown}"
    );
    // One without words is not kept.
    let empties = [Key::Char('w'), Key::Backspace, Key::Esc, Key::Char('x')];
    keys(&mut cockpit, &mut at, &empties);
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at);
    assert!(screen(&cockpit).contains("words [] ended []"));
}

#[test]
fn a_panel_of_a_field_closes_to_the_conversation_which_goes_on_beneath_it() {
    let (mut cockpit, mut at, number) = written();
    let effects = keys(&mut cockpit, &mut at, &[Key::Char('s')]);
    assert_eq!(talks(effects), [], "the conversation goes on");
    assert!(cockpit.asks() && cockpit.talks_now());
    cockpit.on(came(number, end("beneath")), at);
    // Each way to leave it leads back: Esc, a key that closes it, its answer, and the end of its call.
    for leaves in [Key::Esc, Key::Char('n'), Key::Char('y')] {
        assert_eq!(talks(keys(&mut cockpit, &mut at, &[leaves])), []);
        assert!(!cockpit.asks());
        assert!(screen(&cockpit).contains("beneath"), "{leaves:?}");
        keys(&mut cockpit, &mut at, &[Key::Char('s')]);
    }
    keys(&mut cockpit, &mut at, &[Key::Char('s')]);
    let sent = cockpit.unanswered().last().cloned().expect("a call");
    ended(&mut cockpit, at, &sent, Ok(()));
    assert!(!cockpit.asks() && cockpit.talks_now());
    assert_eq!(cockpit.rest, Rest::NotAsked);
}

#[test]
fn a_person_who_quits_with_words_that_were_not_sent_is_asked_once_more() {
    let (mut cockpit, mut at, _) = written();
    let write = [Key::Char('w'), Key::Char('a'), Key::Ctrl('c')];
    let effects = keys(&mut cockpit, &mut at, &write);
    assert!(!effects.contains(&Effect::Quit));
    assert!(screen(&cockpit).contains("What you wrote in a conversation was not sent"));
    let effects = keys(&mut cockpit, &mut at, &[Key::Ctrl('c')]);
    assert!(effects.contains(&Effect::Quit));
}

#[test]
fn a_person_who_quits_with_words_and_a_call_is_told_of_both() {
    let (mut cockpit, mut at, _) = written();
    let write = [Key::Char('w'), Key::Enter, Key::Char('a'), Key::Ctrl('c')];
    let effects = keys(&mut cockpit, &mut at, &write);
    assert!(!effects.contains(&Effect::Quit));
    let said = cockpit.outcome.clone().expect("it is said");
    assert_eq!(
        (said.what.as_str(), said.said),
        ("a prompt", leaving_words(0, "in a conversation"))
    );
    // Once the call has its answer the words are lost all the same, so the cockpit stays with them.
    let what = "a prompt".to_owned();
    let answer = Ok(());
    let effects = cockpit.on(Input::Answered { what, answer }, at);
    assert!(!effects.contains(&Effect::Quit));
    let said = cockpit.outcome.clone().expect("it is said");
    assert_eq!(said.said, unsent("in a conversation"));
    assert!(keys(&mut cockpit, &mut at, &[Key::Ctrl('c')]).contains(&Effect::Quit));
}

#[test]
fn a_panel_hears_when_each_key_was_read_also_of_one_that_is_passed_over() {
    let (mut cockpit, mut at, _) = written();
    keys(&mut cockpit, &mut at, &[Key::Char('s')]);
    let soon = hive_core::time::Duration::from_millis(1).expect("a time");
    let soon = at.checked_add(soon).expect("a time");
    // It answers nothing, since the question was not in sight for long enough.
    cockpit.on(Input::Key(Key::Char('y'), soon), soon);
    assert!(cockpit.asks());
    let read = format!("read at {:?}", Some(soon));
    assert!(screen(&cockpit).contains(&read), "{read}");
}

#[test]
fn no_key_but_the_two_that_leave_counts_while_the_conversation_is_on_no_frame() {
    let (mut cockpit, mut at, _) = written();
    keys(&mut cockpit, &mut at, &[Key::Char('w'), Key::Char('a')]);
    let small = Drawn {
        page: false,
        open: false,
        completes: false,
    };
    let unseen = |cockpit: &mut Cockpit, key| {
        cockpit.drawn(at, small);
        cockpit.on(Input::Key(key, at), at)
    };
    for key in [Key::Enter, Key::Char('b'), Key::Backspace, Key::Char('s')] {
        assert_eq!(unseen(&mut cockpit, key), [], "{key:?}");
    }
    assert!(screen(&cockpit).contains("words [a]"));
    unseen(&mut cockpit, Key::Esc);
    assert_eq!(unseen(&mut cockpit, Key::Char('s')), [], "nothing opens");
    assert!(!cockpit.asks());
    // From the frame on that shows it, the keys count again.
    let shown = Drawn {
        page: true,
        open: true,
        completes: false,
    };
    cockpit.drawn(at, shown);
    keys(&mut cockpit, &mut at, &[Key::Char('w'), Key::Char('b')]);
    assert!(screen(&cockpit).contains("words [ab]"));
}

/// A field that names one route until its answer says "done".
#[derive(Default)]
struct Waits {
    waits: bool,
    done: bool,
}

impl Field for Waits {
    fn rows(&self, _: u16, _: u16) -> Vec<Vec<Row>> {
        vec![vec![(
            format!("waits [{}] done [{}]", self.waits, self.done),
            Ink::Text,
        )]]
    }
    fn typing(&self) -> bool {
        false
    }
    fn on_key(&mut self, key: Key, _: Timestamp) -> Does {
        match key {
            Key::Char('w') => Does::Send(call("a prompt")),
            _ => Does::Nothing,
        }
    }
    fn recorded(&mut self, _: &str, _: &Accepted) {
        self.waits = true;
    }
    fn reads(&mut self) -> Option<String> {
        self.waits.then(|| "/v1/x".to_owned())
    }
    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        if answer.is_ok_and(|body| body == b"done") {
            (self.waits, self.done) = (false, true);
        }
        true
    }
    fn is_idle(&self) -> bool {
        !self.waits
    }
}

/// Gives each conversation such a field.
struct Waiting;

impl Extension for Waiting {
    fn bindings(&self) -> &'static [Binding] {
        &[]
    }
    fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
        None
    }
    fn field(&self, _: Whose) -> Option<Box<dyn Field>> {
        Some(Box::new(Waits::default()))
    }
}

/// Names a route at every time that it is asked.
struct Always;

impl Extension for Always {
    fn bindings(&self) -> &'static [Binding] {
        &[]
    }
    fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
        None
    }
    fn reads(&self) -> Option<String> {
        Some("/v1/always".to_owned())
    }
}

/// The cockpit with these extensions and a conversation open, the time and the number of the conversation.
fn waiting(extensions: &'static [&'static dyn Extension]) -> (Cockpit, Timestamp, Number) {
    let (mut cockpit, at) = cockpit(true);
    cockpit.extensions = extensions;
    mark_card(&mut cockpit, "reviewer");
    let (number, _) = opened(&mut cockpit, at).expect("it opens");
    (cockpit, at, number)
}

#[test]
fn an_outcome_that_comes_seconds_later_is_read_at_the_next_load_or_the_minute() {
    let (mut cockpit, mut at, _) = waiting(&[&Waiting]);
    keys(&mut cockpit, &mut at, &[Key::Char('w')]);
    let first = read_of(&took(&mut cockpit, at, "a prompt", 3)).expect("it reads");
    let effects = cockpit.on(Input::Read(first, Ok(b"not yet".to_vec())), at);
    assert_eq!(read_of(&effects), None);
    // The load after the end of the call changes the page.
    let mut loaded = cockpit.loaded.clone().expect("the answers");
    at = after_ms(at, 5_000);
    loaded.at = after_ms(loaded.at, 5_000);
    let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded.clone()))), at);
    let second = read_of(&effects).expect("the load reads");
    // Something happens while it reads: the answer that is too old is asked for again at once.
    at = after_ms(at, 300);
    loaded.at = after_ms(loaded.at, 300);
    let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded))), at);
    assert_eq!(read_of(&effects), None);
    let third =
        read_of(&cockpit.on(Input::Read(second, Ok(b"not yet".to_vec())), at)).expect("at once");
    assert_eq!(
        read_of(&cockpit.on(Input::Read(third, Err(Asked::NoDaemon)), at)),
        None
    );
    // Nothing comes at all: the tick of the minute.
    let mut waited = 0;
    let fourth = loop {
        at = after_ms(at, 1_000);
        waited += 1;
        if let Some(read) = read_of(&cockpit.due(at)) {
            break read;
        }
        assert!(waited < 120, "it starves");
    };
    // The person closes it meanwhile, and opens it again.
    keys(&mut cockpit, &mut at, &[Key::Char('x')]);
    cockpit.on(Input::Read(fourth, Ok(b"done".to_vec())), at);
    mark_card(&mut cockpit, "reviewer");
    opened(&mut cockpit, at).expect("it opens");
    assert!(
        screen(&cockpit).contains("done [true]"),
        "{}",
        screen(&cockpit)
    );
}

#[test]
fn a_field_gets_its_turn_beside_an_extension_that_always_reads() {
    let (mut cockpit, mut at, number) = waiting(&[&Always, &Waiting]);
    keys(&mut cockpit, &mut at, &[Key::Char('w')]);
    let mut effects = took(&mut cockpit, at, "a prompt", 3);
    let mut field = 0;
    for _ in 0..100 {
        let (read, of) = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::Read(read, of) => Some((*read, of.clone())),
                _ => None,
            })
            .expect("one reads");
        field += usize::from(of == "/v1/x");
        // A hint comes while each read is under way.
        cockpit.on(came(number, end("more")), at);
        effects = cockpit.on(Input::Read(read, Ok(b"no".to_vec())), at);
    }
    assert_eq!(field, 50, "each has its turn");
}

#[test]
fn what_a_field_that_is_gone_named_again_is_not_asked_for_the_new_one() {
    let (mut cockpit, mut at, number) = written();
    keys(&mut cockpit, &mut at, &[Key::Char('w'), Key::Enter]);
    let first = read_of(&took(&mut cockpit, at, "a prompt", 3)).expect("it reads");
    let field = cockpit.view.conversation().and_then(|view| view.field());
    field
        .expect("a field")
        .recorded("a prompt", &tests::recorded(4));
    // It names the route again, which waits for the next time.
    assert_eq!(
        read_of(&cockpit.on(Input::Read(first, Ok(b"one".to_vec())), at)),
        None
    );
    keys(&mut cockpit, &mut at, &[Key::Esc, Key::Char('x')]);
    mark_card(&mut cockpit, "reviewer");
    let (again, _) = opened(&mut cockpit, at).expect("it opens again");
    assert_ne!(again, number);
    let effects = cockpit.on(came(again, end("more")), at);
    assert_eq!(read_of(&effects), None, "the new field asked for nothing");
}
