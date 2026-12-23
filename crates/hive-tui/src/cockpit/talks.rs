//! The door to a conversation: the key that opens one, on every row that has one, and what goes
//! between the cockpit and the threads that read it.

use hive_api::contract::cursor::TranscriptCursor;
use hive_core::id::{AgentId, SessionId};
use serde_json::json;

use super::*;
use crate::draw::TextScreen;
use crate::load::load;
use crate::page::sample::Table;
use crate::transcript::hand::Places;
use crate::transcript::pages::{Piece, Whose};
use crate::transcript::view::Came;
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
}
