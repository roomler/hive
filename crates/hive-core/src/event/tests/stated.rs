//! What the text of an event states of its envelope ([`Stated`]): the envelope of the event that
//! is read from it, what an unread event says, the version that an older text was written in, and
//! each part alone where another part does not read.

use uuid::Uuid;

use super::*;
use crate::event::golden::folder;

/// Where a part of what a text states is read, and the way to mend it, which every message of
/// these tests names.
const MEND: &str = "Stated::from_fields in crates/hive-core/src/event/read.rs reads every part of the envelope, from the first field of its name and as its type, and Unread and ReadEvent::from_text_stated give that reading and no other. Read the part there";

/// The parts of what a text states, by their names in the envelope, each as its debug text.
fn parts(stated: &Stated) -> [(&'static str, String); 10] {
    [
        ("id", format!("{:?}", stated.id)),
        ("at", format!("{:?}", stated.at)),
        ("node", format!("{:?}", stated.node)),
        ("source", format!("{:?}", stated.source)),
        ("run", format!("{:?}", stated.run)),
        ("agent", format!("{:?}", stated.agent)),
        ("session", format!("{:?}", stated.session)),
        ("turn", format!("{:?}", stated.turn)),
        ("kind", format!("{:?}", stated.kind)),
        ("version", format!("{:?}", stated.version)),
    ]
}

/// The parts on which two readings differ, by name: what the first says, and what the second.
fn differences(said: &Stated, expected: &Stated) -> Vec<String> {
    parts(said)
        .into_iter()
        .zip(parts(expected))
        .filter(|((_, said), (_, expected))| said != expected)
        .map(|((name, said), (_, expected))| format!("{name}: {said} where {expected} was due"))
        .collect()
}

/// Asserts that a text states what is expected of it, naming each part that differs, the text and
/// the way to mend it.
fn assert_states(said: &Stated, expected: &Stated, of: &str, text: &str) {
    let differences = differences(said, expected);
    assert!(
        differences.is_empty(),
        "what the text states differs from {of}, at {differences:?}. {MEND}. The text: {text}"
    );
}

/// The envelope of an event that was read, as what its text would state of it in the version that
/// this build writes.
fn envelope(event: &Event) -> Stated {
    Stated {
        id: Uuid::from_bytes(*event.id.as_bytes()),
        at: Some(event.at),
        node: Some(event.node),
        source: Some(event.source.clone()),
        run: event.run,
        agent: event.agent,
        session: event.session,
        turn: event.turn,
        kind: Some(KindName::known(event.data.name())),
        version: Some(event.data.version()),
    }
}

/// Reads a text in full in one pass with what it states, and holds what it states against
/// [`Stated::of`] and against the envelope of the event, in the version given.
fn holds_read(text: &str, version: Version) {
    let raw = RawValue::from_string(text.to_owned()).unwrap();
    let alone = Stated::of(&raw).expect("a text that ReadEvent::from_text takes");
    let (read, stated) = ReadEvent::from_text_stated(raw).expect("the text of an event");
    let ReadEvent::Read(event) = read else {
        panic!("a text that is read in full is kept unread: {text}");
    };
    assert_states(&stated, &alone, "what Stated::of reads of it", text);
    let expected = Stated {
        version: Some(version),
        ..envelope(&event)
    };
    assert_states(
        &stated,
        &expected,
        "the envelope of the event read from it",
        text,
    );
}

/// Every golden event of every kind states the envelope of the event that is read from it, part
/// for part, and the version of the file it is filed under, which for a version that this build
/// writes is the version that the event is written in.
#[test]
fn what_a_golden_text_states_is_the_envelope_of_its_event() {
    let folder = folder::open();
    let (files, _) = folder.files();
    let mut events = 0;
    for (kind, versions) in &files {
        for version in versions {
            let file = folder.text(kind, *version).unwrap();
            for text in file.lines() {
                holds_read(text, Version::new(*version).unwrap());
                events += 1;
            }
        }
        let current = Data::current(kind).unwrap();
        assert!(versions.contains(&current.get()), "{kind}");
    }
    assert!(events >= Data::KINDS.len(), "{events} golden events");
}

/// Every generated event of every kind states the envelope of the event that is read from it, part
/// for part, with the version that the event is written in, the lowest of its kind that holds it.
#[test]
fn what_a_generated_text_states_is_the_envelope_of_its_event() {
    for generator in generators() {
        let name = generator.name;
        let events = event_of(generator.data);
        let mut runner = runner_of(name);
        for _ in 0..64 {
            let event = events.new_tree(&mut runner).unwrap().current();
            let text = serde_json::to_string(&event).unwrap();
            holds_read(&text, event.data.version());
        }
    }
}

/// The texts that are kept unread: those that a later build or another node may write, and texts
/// whose parts a reading of its own would read otherwise, such as a node written twice with two
/// values, a source of another grammar, and every id of the tree of a kind this build does not
/// know.
fn unread_texts() -> Vec<String> {
    let ended = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    let deep = text(EVENT, "project.created", "{}", PERSON, Depth::Turn);
    let mut texts: Vec<String> = written_elsewhere()
        .into_iter()
        .filter(|(_, why)| why.is_some())
        .map(|(text, _)| text)
        .collect();
    texts.extend([
        ended.replace(
            &format!(r#""node":"{NODE}""#),
            &format!(r#""node":"{NODE}","node":"{OTHER}""#),
        ),
        ended.replace(r#""source":"hook""#, r#""source":"API""#),
        ended.replace(r#""source":"hook""#, r#""source":"api","source":"hook""#),
        deep.clone(),
        deep.replace(&format!(r#""run":"{RUN}""#), r#""run":null"#),
        deep.replace(r#""version":1"#, r#""version":"1""#),
        with_fields(&deep, r#""\ud800":1"#),
    ]);
    texts
}

/// For every text that is kept unread, what the unread event says of each part is what the text
/// states, as [`Stated::of`] reads it and as [`ReadEvent::from_text_stated`] gives it.
#[test]
fn what_an_unread_text_states_is_what_the_unread_event_says() {
    for text in unread_texts() {
        let raw = RawValue::from_string(text.clone()).unwrap();
        let alone = Stated::of(&raw).expect("a text that ReadEvent::from_text takes");
        let (read, stated) = ReadEvent::from_text_stated(raw).expect("the text of an event");
        let ReadEvent::Unread(unread) = read else {
            panic!("a text of the list is read in full: {text}");
        };
        assert_states(&stated, &alone, "what Stated::of reads of it", &text);
        let says = Stated {
            id: unread.id(),
            at: unread.at(),
            node: unread.node(),
            source: unread.source().cloned(),
            run: unread.run(),
            agent: unread.agent(),
            session: unread.session(),
            turn: unread.turn(),
            kind: unread.kind().cloned(),
            version: unread.version(),
        };
        assert_states(&says, &alone, "what the unread event says of it", &text);
        assert_states(unread.stated(), &alone, "Unread::stated", &text);
    }
}

/// Every text of [`unread_text`](crate::strategy::unread_text), which the tests of other crates draw
/// their unread events from, is kept unread for the part it names, is written back byte for byte,
/// and states what the event it was made from states, but the part that was changed.
#[test]
fn every_generated_unread_text_is_kept_unread_for_its_part() {
    let mut runner = TestRunner::new(config());
    let texts = crate::strategy::unread_text();
    let mut seen = BTreeSet::new();
    for _ in 0..512 {
        let (text, why) = texts.new_tree(&mut runner).unwrap().current();
        let read: ReadEvent = text.parse().unwrap();
        let ReadEvent::Unread(unread) = &read else {
            panic!(
                "a text of unread_text is read in full, so crate::strategy::unread_text makes no unread text for {why:?}: {text}"
            );
        };
        assert_eq!(
            unread.why(),
            why,
            "unread_text names another part than the one that keeps the text unread: {text}"
        );
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
        let alone = Stated::of(&RawValue::from_string(text.clone()).unwrap()).unwrap();
        assert_states(unread.stated(), &alone, "Unread::stated", &text);
        assert_eq!(
            [alone.kind.is_some(), alone.version.is_some()],
            [true, true],
            "{text}"
        );
        seen.insert(format!("{why:?}"));
    }
    assert_eq!(seen.len(), 3, "{seen:?}");
}

/// Every golden event of every version of every kind, its version raised by one as
/// [`unread_text`](crate::strategy::unread_text) raises it, is kept unread for its version. A
/// kind may write an event in a version older than its latest, as `model_request.completed`
/// writes its first where the uses are reported, so a raise that counts from the version of the
/// event can reach a version that this build reads, and the text is then kept unread for its data
/// or read.
#[test]
fn a_text_raised_past_the_latest_version_of_its_kind_is_kept_unread_for_its_version() {
    let folder = folder::open();
    let (files, _) = folder.files();
    let mut raised = BTreeSet::new();
    for (kind, versions) in &files {
        for version in versions {
            for line in folder.text(kind, *version).unwrap().lines() {
                let mut text: Value = serde_json::from_str(line).unwrap();
                crate::strategy::raise_version(&mut text, 1);
                let text = text.to_string();
                let read: ReadEvent = text.parse().unwrap();
                let ReadEvent::Unread(unread) = &read else {
                    panic!(
                        "a text raised past the latest version of its kind is read, so crate::strategy::raise_version does not raise past it: {text}"
                    );
                };
                assert_eq!(
                    unread.why(),
                    Why::Version,
                    "a text raised past the latest version of its kind is kept unread for another part, so crate::strategy::raise_version raises to a version that this build reads: {text}"
                );
                raised.insert((kind.clone(), *version));
            }
        }
    }
    assert!(
        raised.contains(&("model_request.completed".to_owned(), 1)),
        "{raised:?}"
    );
    assert!(raised.len() > Data::KINDS.len(), "{raised:?}");
}

/// A text of an older version, which the kind's upcast brings up, states the version it was
/// written in, and the event read from it is of the version that this build writes. The probe of
/// the tests is in its second version, and its first is read through the upcast.
#[test]
fn an_older_text_states_its_own_version_and_is_read_as_the_current_one() {
    let (v1, v2) = (Version::FIRST, Version::new(2).unwrap());
    let old = text(
        EVENT,
        "probe.made",
        r#"{"size":7}"#,
        "null",
        Depth::Installation,
    );
    let raw = RawValue::from_string(old.clone()).unwrap();
    let alone = Stated::of(&raw).unwrap();
    let (read, stated) = ReadEvent::from_text_stated(raw).unwrap();
    let ReadEvent::Read(event) = read else {
        panic!("the first version of the probe is read through its upcast: {read:?}");
    };
    assert_eq!(
        event.data,
        Data::Probe(Probe {
            read: 7,
            written: None
        })
    );
    assert_eq!(event.data.version(), v2);
    assert_eq!(
        stated.version,
        Some(v1),
        "an older text states the version it was written in, which the event read from it does not say. {MEND}"
    );
    assert_states(&stated, &alone, "what Stated::of reads of it", &old);
    let expected = Stated {
        version: Some(v1),
        ..envelope(&event)
    };
    assert_states(
        &stated,
        &expected,
        "the envelope of the event read from it",
        &old,
    );
    let written = serde_json::to_string(&event).unwrap();
    assert!(
        written.contains(r#""version":2,"data":{"read":7,"written":null}"#),
        "{written}"
    );
    holds_read(&written, v2);
}

/// A part of the envelope by its name, its field as a text writes it, the same field with a value
/// that does not read as the part's type, and how that leaves the part absent.
type Case = (&'static str, String, String, fn(&mut Stated));

/// A part that is there and does not read as its type is absent from what the text states, and the
/// other parts are read all the same. A text whose id is no UUID is no event, here as for the
/// reader.
#[test]
fn a_part_that_does_not_read_as_its_type_is_absent_and_the_others_are_read() {
    let deep = text(EVENT, "project.created", "{}", PERSON, Depth::Turn);
    let all = Stated::of(&RawValue::from_string(deep.clone()).unwrap()).unwrap();
    let missing: Vec<&str> = parts(&all)
        .into_iter()
        .filter(|(_, part)| part == "None")
        .map(|(name, _)| name)
        .collect();
    assert!(
        missing.is_empty(),
        "a text that gives every part of the envelope does not state {missing:?}. {MEND}. The text: {deep}"
    );
    let at = r#""at":"2026-12-06T15:25:00.000Z""#;
    let quoted = |id: &str| format!(r#""{id}""#);
    let cases: [Case; 9] = [
        ("at", at.to_owned(), r#""at":"yesterday""#.to_owned(), |s| {
            s.at = None
        }),
        (
            "node",
            format!(r#""node":{}"#, quoted(NODE)),
            r#""node":"x""#.to_owned(),
            |s| s.node = None,
        ),
        (
            "source",
            r#""source":"hook""#.to_owned(),
            r#""source":"API""#.to_owned(),
            |s| s.source = None,
        ),
        (
            "run",
            format!(r#""run":{}"#, quoted(RUN)),
            r#""run":7"#.to_owned(),
            |s| s.run = None,
        ),
        (
            "agent",
            format!(r#""agent":{}"#, quoted(AGENT)),
            r#""agent":"a""#.to_owned(),
            |s| s.agent = None,
        ),
        (
            "session",
            format!(r#""session":{}"#, quoted(SESSION)),
            r#""session":true"#.to_owned(),
            |s| s.session = None,
        ),
        (
            "turn",
            format!(r#""turn":{}"#, quoted(TURN)),
            r#""turn":{}"#.to_owned(),
            |s| s.turn = None,
        ),
        (
            "kind",
            r#""kind":"project.created""#.to_owned(),
            r#""kind":"Project.Created""#.to_owned(),
            |s| s.kind = None,
        ),
        (
            "version",
            r#""version":1"#.to_owned(),
            r#""version":0"#.to_owned(),
            |s| s.version = None,
        ),
    ];
    for (part, field, other, absent) in cases {
        assert!(deep.contains(&field), "{part}: {deep}");
        let broken = deep.replace(&field, &other);
        let raw = RawValue::from_string(broken.clone()).unwrap();
        let mut expected = all.clone();
        absent(&mut expected);
        assert_states(
            &Stated::of(&raw).unwrap(),
            &expected,
            "the parts that read",
            &broken,
        );
        let (read, stated) = ReadEvent::from_text_stated(raw).unwrap();
        assert!(matches!(read, ReadEvent::Unread(_)), "{broken}");
        assert_states(&stated, &expected, "the parts that read", &broken);
    }
    for id in [r#""id":"event-1""#, r#""id":7"#] {
        let broken = deep.replace(&format!(r#""id":{}"#, quoted(EVENT)), id);
        let raw = RawValue::from_string(broken.clone()).unwrap();
        assert_eq!(Stated::of(&raw), Err(NotAnEvent), "{broken}");
        assert_eq!(ReadEvent::from_text(raw), Err(NotAnEvent), "{broken}");
    }
    let raw = RawValue::from_string("[]".to_owned()).unwrap();
    assert_eq!(Stated::of(&raw), Err(NotAnEvent));
}
