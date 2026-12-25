//! The words of an item: what reaches the store with a sanitizer and without one.

use std::collections::BTreeMap;
use std::slice::from_ref;

use hive_adapter::Asked;
use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReportKey, Source, permission, tool,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId, TurnId, WorkspaceId,
};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::source::{Id, Raise};
use hive_rules::contract::Go;
use hive_store::blobs::clean::{Clean, Says};
use hive_store::contract::{
    BlobError, Blobs, Checked, MemoryStore, NoSanitizer, Passed, Sanitizer, Store as _, StoreId,
    Writer as _, catch_up,
};

use super::called::{self, Called};
use super::held::{Hold, Holds, MOST};
use super::refused::Settled;
use super::{
    Around, QUESTION_TOOL, Question, START_MOST, WHOLE_MOST, WITHHELD, Words, asked, raises,
    reports, shown, withheld,
};

/// Bodies in memory, which keep every byte that they were given, as a store does.
#[derive(Default)]
struct Kept(BTreeMap<String, Vec<u8>>);

impl Blobs for Kept {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        let at = format!("sha256:{:064x}", self.0.len());
        self.0.insert(at.clone(), body.into_body());
        Ok(BodyRef::try_from(at).expect("a reference"))
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        self.0.get(body.as_str()).cloned().ok_or(BlobError::Unknown)
    }
}

const WORDS: &str = "A session asks for the permission to use the tool Bash.";

/// The time `ms` after the start of a case.
fn at(ms: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_484_800_000 + ms).expect("a time")
}

/// An event of the one session of a case.
fn event(id: EventId, ms: i64, data: Data) -> Event {
    Event::new(EventFields {
        id,
        at: at(ms),
        node: NodeId::new(at(0), [3; RANDOM_BYTES]),
        source: Source::Hook,
        run: Some(RunId::new(at(0), [4; RANDOM_BYTES])),
        agent: Some(AgentId::new(at(0), [5; RANDOM_BYTES])),
        session: Some(SessionId::new(at(0), [1; RANDOM_BYTES])),
        turn: Some(TurnId::new(at(0), [6; RANDOM_BYTES])),
        actor: None,
        data,
    })
    .expect("an event")
}

/// A request for the tool `tool`.
fn asks_for_tool(tool: &str, id: EventId, ms: i64) -> Event {
    let requested = permission::Requested {
        harness_id: None,
        tool: ExternalId::try_from(tool.to_owned()).expect("a tool"),
        class: None,
    };
    event(id, ms, Data::PermissionRequested(requested))
}

/// A request for the tool `Bash`.
fn asks_for_bash(id: EventId, ms: i64) -> Event {
    asks_for_tool("Bash", id, ms)
}

/// An inbox with one request for the tool `tool` that waits, and a report of what it asks where
/// `asked` is given.
fn requested(tool: &str, asked: Option<&BodyRef>) -> Inbox {
    let request = EventId::new(at(10), [2; RANDOM_BYTES]);
    let mut events = vec![asks_for_tool(tool, request, 10)];
    events.extend(asked.map(|asked| {
        event(
            EventId::reported(&ReportKey {
                about: request,
                kind: KindName::of::<permission::Reported>(),
                source: Source::Hook,
            }),
            11,
            Data::PermissionReported(permission::Reported {
                about: request,
                on: permission::ReportOn::Requested {
                    asked: Some(asked.clone()),
                },
            }),
        )
    }));
    let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [8; RANDOM_BYTES])));
    let texts = events
        .iter()
        .map(|event| serde_json::to_string(event).expect("an event writes"))
        .collect();
    store.append(texts).expect("the store takes the events");
    let mut inbox = Inbox::default();
    catch_up(&mut inbox, &store.reader(), None).expect("the inbox reads the log");
    inbox
}

/// The words of the question and of the options of the one item that is raised of a request whose
/// call is the body `call` where given, under the sanitizer `sanitizer`, each `None` where the store
/// does not hold it.
fn raised_of(
    call: Option<&str>,
    sanitizer: &dyn Sanitizer,
) -> (Option<String>, Vec<Option<String>>) {
    raised_by("Bash", call, sanitizer)
}

/// The same of a request for the tool `tool`.
fn raised_by(
    tool: &str,
    call: Option<&str>,
    sanitizer: &dyn Sanitizer,
) -> (Option<String>, Vec<Option<String>>) {
    let mut kept = Kept::default();
    let asked = call.map(|call| {
        let passed = Passed::through(&Clean, call.as_bytes().to_vec()).expect("it passes");
        kept.put(passed).expect("a reference")
    });
    let around = Around {
        node: NodeId::new(Timestamp::MIN, [3; RANDOM_BYTES]),
        clock: &SimulatedClock::new(Timestamp::MIN),
        entropy: &SeededEntropy::new(3),
        sanitizer,
    };
    let inbox = requested(tool, asked.as_ref());
    let events = raises(
        &inbox,
        &Settled::default(),
        &Holds::default(),
        &mut kept,
        &around,
    )
    .expect("the item is raised");
    let [event] = events.as_slice() else {
        panic!("one request raises one item: {events:?}");
    };
    let Data::NeedsYouRaised(item) = &event.data else {
        panic!("the event raises an item: {event:?}");
    };
    let text = |body: &BodyRef| {
        let bytes = kept.get(body).ok()?;
        Some(String::from_utf8(bytes).expect("words"))
    };
    let options = item.options.iter().map(|option| text(&option.text));
    (text(&item.question), options.collect())
}

/// One input may hold several requests, in one order and their words in another.
#[test]
fn the_words_of_a_request_are_reported_on_that_request() {
    let request = |ms: i64, seed| EventId::new(at(ms), [seed; RANDOM_BYTES]);
    let (one, two, none) = (request(10, 2), request(11, 7), request(12, 9));
    let events = [asks_for_bash(one, 10), asks_for_bash(two, 11)];
    let asked = vec![
        Asked::new(two, "just two".to_owned()),
        Asked::new(none, "just none".to_owned()),
        Asked::new(one, "just one".to_owned()),
    ];
    let mut kept = Kept::default();
    let reports = reports(&events, asked, &mut kept, &Clean).expect("the reports");
    let said: Vec<_> = (reports.iter())
        .map(|report| {
            let Data::PermissionReported(reported) = &report.data else {
                panic!("a report: {report:?}");
            };
            let permission::ReportOn::Requested { asked: Some(asked) } = &reported.on else {
                panic!("a report of what was asked: {report:?}");
            };
            let words = kept.get(asked).expect("a body");
            (reported.about, String::from_utf8(words).expect("words"))
        })
        .collect();
    assert_eq!(
        said,
        [(two, "just two".to_owned()), (one, "just one".to_owned())],
        "the words of a request that is not there are dropped"
    );
}

#[test]
fn the_question_of_a_permission_shows_the_call_as_it_was_asked() {
    let call = "git push \\\n  origin  export";
    let (question, options) = raised_of(Some(call), &Clean);
    assert_eq!(
        question,
        Some(format!(
            "A session asks for the permission to use the tool Bash, for this call:\n{call}"
        ))
    );
    let both = ["allow", "deny"].map(|text| Some(text.to_owned()));
    assert_eq!(options, both);
}

#[test]
fn a_call_that_the_item_does_not_show_can_be_refused_alone() {
    let refusal = [Some("deny".to_owned())];
    for call in [None, Some(""), Some(" \n")] {
        let (question, options) = raised_of(call, &Clean);
        let question = question.expect("the words passed");
        assert!(
            question.contains("Hive does not hold what it would do with the tool"),
            "{call:?}: {question}"
        );
        assert_eq!(options, refusal, "{call:?}");
    }
    // The sanitizer holds the question back, so the person would not see the call.
    let holds = Says(|body| {
        if String::from_utf8_lossy(body).contains("SEALED") {
            Checked::Held
        } else {
            Checked::Clean
        }
    });
    let (question, options) = raised_of(Some("echo SEALED"), &holds);
    assert_eq!((question, options.as_slice()), (None, &refusal[..]));
    let (_, options) = raised_of(Some("echo open"), &holds);
    assert_eq!(options.len(), 2);
    // The sanitizer masks a part of it, so the person would not see what stands there.
    let masks = Says(|body| {
        let words = String::from_utf8_lossy(body);
        if words.contains("SEALED") {
            Checked::Rewritten(words.replace("SEALED", "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    });
    let (question, options) = raised_of(Some("echo SEALED"), &masks);
    let question = question.expect("the words passed masked");
    assert!(question.ends_with("echo [masked]"), "{question}");
    assert_eq!(options, refusal);
}

/// The call with which an agent asks the person is raised as its question, with its choices as they came and
/// an option for the person's words. No yes is offered, and where the person cannot read the question to its
/// end, neither is that option.
#[test]
fn a_question_of_an_agent_takes_words_and_no_yes_and_is_shown_whole_or_refused() {
    let call = r#"{"questions":[{"question":"Which basket?","options":[{"label":"Red"}]}]}"#;
    let (question, options) = raised_by(QUESTION_TOOL, Some(call), &Clean);
    let begins = "A session asks the person a question with the tool AskUserQuestion";
    assert_eq!(question, Some(format!("{begins}, for this call:\n{call}")));
    let both = ["answer", "deny"].map(|text| Some(text.to_owned()));
    assert_eq!(options, both);

    let refusal = [Some("deny".to_owned())];
    let masks = Says(|body| {
        let words = String::from_utf8_lossy(body);
        if words.contains("basket") {
            Checked::Rewritten(words.replace("basket", "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    });
    let long = "a".repeat(WHOLE_MOST);
    for (call, sanitizer) in [
        (None, &Clean as &dyn Sanitizer),
        (Some(long.as_str()), &Clean),
        (Some(call), &masks),
    ] {
        let (question, options) = raised_by(QUESTION_TOOL, call, sanitizer);
        assert!(question.expect("words").starts_with(begins));
        assert_eq!(options, refusal);
    }
    let (question, _) = raised_by(QUESTION_TOOL, None, &Clean);
    let question = question.expect("words");
    assert!(
        question.contains("as the next prompt of the session"),
        "{question}"
    );
}

/// The API gives a text up to a bound, and a surface offers no yes to words that end there. So the
/// question of a call is stored whole up to that bound, and a longer one is no such text: it is
/// raised with the refusal alone and says how long the call is, and never as a cut text beside a yes,
/// which a surface would show as whole.
#[test]
fn a_call_too_long_to_be_shown_to_its_end_can_be_refused_alone() {
    let head = "A session asks for the permission to use the tool Bash, for this call:\n";
    let fits = "a".repeat(WHOLE_MOST - head.len());
    let (question, options) = raised_of(Some(&fits), &Clean);
    let question = question.expect("the words passed");
    assert_eq!((question.len(), options.len()), (WHOLE_MOST, 2), "whole");
    assert!(question.ends_with(&fits), "to its end");

    // One byte more.
    let (question, options) = raised_of(Some(&format!("{fits}a")), &Clean);
    let question = question.expect("the words passed");
    assert!(question.contains("It begins:"), "{}", &question[..200]);
    assert_eq!(options, [Some("deny".to_owned())]);

    // A longer call, which ends in what the person must not miss.
    let long = format!(
        "{}\u{20ac}{} && rm -r /",
        "a".repeat(START_MOST - 1),
        &fits[START_MOST..]
    );
    assert!(head.len() + long.len() > WHOLE_MOST);
    let (question, options) = raised_of(Some(&long), &Clean);
    let question = question.expect("the words passed");
    assert_eq!(options, [Some("deny".to_owned())]);
    assert!(
        question.contains(&format!("for a call of {} bytes", long.len())),
        "{}",
        &question[..200]
    );
    let start = "a".repeat(START_MOST - 1);
    assert!(
        question.ends_with(&format!("It begins:\n{start}")),
        "after a whole character"
    );
}

/// A yes is given with the words of the call that the question showed, so they read back from it as they
/// were put in, whether a rule holds the call or not and whatever the rule gives as its reason. A question
/// that shows no call, or the start of one alone, reads back as none, and so does one for another tool.
#[test]
fn the_call_that_a_question_shows_reads_back_from_it() {
    let tool = |name| ExternalId::from_reported(name).expect("a name of a tool");
    let hold = |reason: &str| {
        Some(Hold {
            rule: "ask-first".parse().expect("a name of a rule"),
            reason: reason.to_owned(),
        })
    };
    let long = "a".repeat(WHOLE_MOST);
    for (name, hold) in [
        ("Bash", None),
        ("Bash", hold("the person says")),
        ("Bash", hold("ask.\nThis is the call:\nnone")),
        (QUESTION_TOOL, None),
        (QUESTION_TOOL, hold("the person says")),
    ] {
        let question = Question::Permission {
            tool: tool(name),
            asked: None,
        };
        let text = |call| asked(&question, call, hold.as_ref()).text;
        for call in [r#"{"command":  "ls"}"#, "{\n  \"command\": \"ls\"\n}\n"] {
            let text = text(Some(call));
            assert_eq!(shown(&text, &tool(name)), Some(call), "{text}");
            assert_eq!(shown(&text, &tool("Bas")), None, "another tool");
        }
        for call in [None, Some(long.as_str())] {
            assert_eq!(shown(&text(call), &tool(name)), None, "not shown whole");
        }
    }
}

/// The question of a call that a rule holds names the rule and its reason before the call, whether it
/// shows the call or not, and the reason counts among what the API gives of one text.
#[test]
fn the_question_of_a_held_call_says_why_before_the_call() {
    let question = Question::Permission {
        tool: ExternalId::from_reported("Bash").expect("a name of a tool"),
        asked: None,
    };
    let hold = Hold {
        rule: "ask-first".parse().expect("a name of a rule"),
        reason: "the person says".to_owned(),
    };
    let held = "The rule ask-first leaves the call to you, for this reason: the person says";
    let asks = |call: Option<&str>| asked(&question, call, Some(&hold));
    let tool = "A session asks for the permission to use the tool Bash";
    let whole = asks(Some("ls"));
    let expected = format!("{tool}.\n{held}\nThis is the call:\nls");
    assert_eq!((whole.text, whole.shown), (expected.clone(), true));
    let none = asks(None);
    assert!(none.text.ends_with(&format!("\n{held}")), "{}", none.text);
    assert!(!none.shown);

    let room = WHOLE_MOST - (expected.len() - "ls".len());
    assert!(asks(Some(&"a".repeat(room))).shown, "it fits");
    let long = asks(Some(&"a".repeat(room + 1)));
    let start = format!("\n{held}\nThe call begins:\n{}", "a".repeat(START_MOST));
    assert!(!long.shown && long.text.ends_with(&start));
}

#[test]
fn words_that_no_sanitizer_passed_reach_no_store() {
    let mut kept = Kept::default();
    let entropy = SeededEntropy::new(3);
    let words = Words::of(&NoSanitizer, WORDS);
    assert!(matches!(words, Words::Withheld), "nothing passed them");
    let body = words.body(&mut kept, &entropy).expect("a reference");
    assert!(kept.0.is_empty(), "no body was stored: {:?}", kept.0);
    let digest = body
        .as_str()
        .strip_prefix(&format!("{WITHHELD}:"))
        .expect("the reference names no content");
    assert_eq!(digest.len(), 40, "{body:?}");
    assert!(matches!(kept.get(&body), Err(BlobError::Unknown)));
}

#[test]
fn words_that_the_sanitizer_passed_are_stored_under_the_stores_reference() {
    let mut kept = Kept::default();
    let entropy = SeededEntropy::new(3);
    let body = Words::of(&Clean, WORDS)
        .body(&mut kept, &entropy)
        .expect("a reference");
    assert_eq!(kept.get(&body).expect("the body"), WORDS.as_bytes());
}

#[test]
fn two_withheld_references_differ_and_follow_the_entropy() {
    let first = withheld(&SeededEntropy::new(5)).expect("a reference");
    let again = withheld(&SeededEntropy::new(5)).expect("a reference");
    assert_eq!(first, again, "a job that is taken again draws the same");
    let entropy = SeededEntropy::new(5);
    let (one, two) = (
        withheld(&entropy).expect("a reference"),
        withheld(&entropy).expect("a reference"),
    );
    assert_ne!(one, two);
}

/// The harness's id of the call `n`.
fn call(n: usize) -> ExternalId {
    ExternalId::from_reported(&format!("toolu_{n}")).expect("an id")
}

/// The call `n` of the tool `Bash`.
fn calls_bash(n: usize) -> Event {
    let id = EventId::derived(&EventKey {
        session: SessionId::new(at(0), [1; RANDOM_BYTES]),
        kind: KindName::of::<tool::Called>(),
        harness_id: call(n),
    });
    let called = tool::Called {
        harness_id: Some(call(n)),
        tool: ExternalId::from_reported("Bash").expect("a tool"),
        class: None,
    };
    event(id, 0, Data::ToolCalled(called))
}

/// The holds of late are the last [`MOST`]: one more, and the oldest is gone, and no other.
#[test]
fn of_the_holds_the_oldest_goes_first() {
    let mut holds = Holds::default();
    let session = SessionId::new(at(0), [1; RANDOM_BYTES]);
    for n in 0..=MOST {
        let called = calls_bash(n);
        assert_eq!(called.session, Some(session));
        let go = Go::Held {
            by: "ask-first".parse().expect("a name of a rule"),
            reason: format!("the reason {n}"),
            item: None,
        };
        holds.take(&[called], &go);
    }
    let reason = |n: usize| {
        let raise = Raise {
            id: Id::Derived(NeedsYouId::derived(session, &call(n))),
            kind: NeedsYouKind::Permission {
                request: EventId::new(at(1), [8; RANDOM_BYTES]),
            },
            question: Question::Done,
            options: Vec::new(),
            recommended: None,
            deadline: None,
            run: None,
            agent: None,
            session: Some(session),
            turn: None,
        };
        holds.of(&raise).map(|hold| hold.reason.clone())
    };
    let said = [0, 1, MOST].map(reason);
    let of = |n: usize| Some(format!("the reason {n}"));
    assert_eq!(said, [None, of(1), of(MOST)]);
}

/// The calls of late are the last [`called::MOST`]. One that comes again takes no place of its own.
#[test]
fn of_the_calls_the_oldest_goes_first() {
    let node = NodeId::new(at(0), [3; RANDOM_BYTES]);
    let folder = std::path::PathBuf::from("/work/shop");
    let named = (WorkspaceId::derived(node, "/work/shop"), folder.clone());
    let mut calls = Called::default();
    let mut knows = |n: usize| {
        let called = calls_bash(n);
        calls.take(from_ref(&called), |_| Some(named.clone()));
        let (session, agent) = called.session.zip(called.agent).expect("its place");
        [0, 1, n].map(|n| {
            let made = calls.by(agent, NeedsYouId::derived(session, &call(n)));
            made == Some((named.0, folder.as_path()))
        })
    };
    for n in 0..called::MOST {
        knows(n);
    }
    assert_eq!(knows(1), [true; 3], "it came again");
    assert_eq!(knows(called::MOST), [false, true, true]);
}
