use core::slice;

use hive_core::cost::{Billing, TokenCountFields, TokenCounts};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::{Carry, Ended as Over, HandedOff, Launched, PromptReached};
use hive_core::event::tool::ToolOutcome;
use hive_core::event::turn::{Ended, ReportOn, Reported, Started};
use hive_core::event::{
    EventFields, EventId, KindName, ReportKey, Source, model_request, permission, skill, tool,
};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::spine::{EndCause, RotationCause};

use super::*;

/// The time `second` seconds into the tests.
fn at(second: u32) -> Timestamp {
    format!("2030-01-09T10:00:{second:02}.000Z")
        .parse()
        .expect("a time")
}

fn body(of: u8) -> BodyRef {
    BodyRef::try_from(format!("sha256:{of:064x}")).expect("a body")
}

fn session() -> SessionId {
    let text = "019b0000-0000-7000-8000-000000000001";
    text.parse().expect("the id of a session")
}

fn agent(of: u8) -> AgentId {
    AgentId::new(at(0), [of; RANDOM_BYTES])
}

/// The id that Hive gave the harness with the prompt `of`.
fn named(of: u8) -> ExternalId {
    let id = format!("{of:08}-1111-4111-8111-111111111111");
    ExternalId::from_reported(&id).expect("the id of a prompt")
}

/// The id that the harness gave the turn `of`, which is that of no prompt.
fn turn_named(of: u8) -> ExternalId {
    let id = format!("{of:08}-2222-4222-8222-222222222222");
    ExternalId::from_reported(&id).expect("the harness's id of a turn")
}

/// The event of `data` at `second`, in the turn `of` where it names one. Its id says when it was made.
/// A hook tells of a turn, and Hive writes the rest itself.
fn event_of(second: u32, of: Option<u8>, data: Data) -> Event {
    let draw = |byte| [byte; RANDOM_BYTES];
    let mut fields = EventFields {
        id: EventId::new(at(second), draw(9)),
        at: at(second),
        node: NodeId::new(at(0), draw(1)),
        source: of.map_or(Source::Hive, |_| Source::Hook),
        run: Some(RunId::new(at(0), draw(2))),
        agent: Some(agent(3)),
        session: Some(session()),
        turn: of.map(|of| TurnId::derived(session(), &turn_named(of))),
        // Somebody asks for each launch, and somebody typed what a source saw typed.
        actor: match data {
            Data::SessionLaunched(_) => Some(Actor::Rule {
                rule: "rotation".parse().expect("a rule"),
                project: None,
            }),
            Data::TurnReported(_) => Some(person()),
            _ => None,
        },
        data,
    };
    // The word that a prompt was taken up has the id that is derived from that of the prompt.
    if let Some(key) = fields.key() {
        fields.id = EventId::derived(&key);
    }
    // A report has one that is derived from that of the event it is about.
    if let Some(about) = fields.data.about() {
        fields.id = EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<Reported>(),
            source: fields.source.clone(),
        });
    }
    Event::new(fields).expect("an event")
}

fn event(second: u32, data: Data) -> Event {
    event_of(second, None, data)
}

/// The start of the turn `of`.
fn begins(second: u32, of: u8) -> Event {
    event_of(second, Some(of), Started { harness_id: None }.into())
}

const DONE: TurnEndCause = TurnEndCause::Finished {};
const CUT: TurnEndCause = TurnEndCause::Interrupted {};

/// An end of the turn `of`.
fn ends(second: u32, of: u8, cause: TurnEndCause) -> Event {
    event_of(second, Some(of), Ended::of(cause).into())
}

/// A request of the turn `of` that failed, as the hook of its end tells of it.
fn fails(second: u32, of: u8) -> Event {
    let data = model_request::Failed {
        harness_id: None,
        error: ExternalId::from_reported("rate_limit").expect("the name of an error"),
    };
    event_of(second, Some(of), data.into())
}

/// The end of a call of a tool in the turn `of`, so.
fn called_out(second: u32, of: u8, outcome: ToolOutcome) -> Event {
    let data = tool::Finished {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("the name of a tool"),
        outcome,
    };
    event_of(second, Some(of), data.into())
}

/// A call of a tool in the turn `of`, a permission that was asked for it, a yes to that and its end.
fn calls(second: u32, of: u8) -> [Event; 4] {
    let tool = || ExternalId::from_reported("Bash").expect("the name of a tool");
    let data: [Data; 4] = [
        tool::Called {
            harness_id: None,
            tool: tool(),
            class: None,
        }
        .into(),
        permission::Requested {
            harness_id: None,
            tool: tool(),
            class: None,
        }
        .into(),
        permission::Decided {
            harness_id: None,
            tool: tool(),
            verdict: PermissionVerdict::Allow,
        }
        .into(),
        tool::Finished {
            harness_id: None,
            tool: tool(),
            outcome: ToolOutcome::Ok,
        }
        .into(),
    ];
    data.map(|data| event_of(second, Some(of), data))
}

/// What the adapter closes of a call that stands open as the turn `of` ends, which has the time of that end:
/// a no and the end of a call that was refused, and the end of one that was cut off.
fn closes(second: u32, of: u8) -> [Event; 3] {
    let denied = permission::Decided {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("the name of a tool"),
        verdict: PermissionVerdict::Deny,
    };
    [
        event_of(second, Some(of), denied.into()),
        called_out(second, of, ToolOutcome::Refused),
        called_out(second, of, ToolOutcome::Interrupted),
    ]
}

/// A request that the model answered, as this source tells of it: in the session, and in no turn of it.
fn request(second: u32, source: Source) -> Event {
    let data = model_request::Completed {
        harness_id: None,
        model: DialSetting::from_reported("model-a").expect("a model"),
        tokens: TokenCounts::new(TokenCountFields::default()).expect("no tokens"),
        billing: Billing::NONE,
    };
    let mut fields = event(second, data.into()).into_fields();
    fields.source = source;
    Event::new(fields).expect("an event")
}

/// A skill that the person named in the prompt of the turn `of`, which a hook of its own tells of. It is no work by itself.
fn names_a_skill(second: u32, of: u8) -> Event {
    let data = skill::Loaded {
        harness_id: None,
        skill: ExternalId::from_reported("review").expect("the name of a skill"),
    };
    event_of(second, Some(of), data.into())
}

/// The same event as a worker in the session has it.
fn by_a_worker(event: Event) -> Event {
    let mut fields = event.into_fields();
    fields.agent = Some(agent(4));
    Event::new(fields).expect("an event")
}

fn handed_off(second: u32, document: u8) -> Event {
    let data = HandedOff {
        body: body(document),
        complete: true,
    };
    event(second, data.into())
}

fn prompted(second: u32) -> Event {
    let data = Prompted::new(None, body(99));
    event(second, data.into())
}

/// The prompt `of` that Hive sent.
fn prompts(second: u32, of: u8) -> Event {
    let data = Prompted::new(Some(named(of)), body(99));
    event(second, data.into())
}

/// Hive asks for the handoff with the prompt `of`.
fn asks(second: u32, of: u8) -> Event {
    let data = Prompted::new(Some(named(of)), questions().remove(0));
    event(second, data.into())
}

/// The harness says that the agent takes up the prompt `of`.
fn reached(second: u32, of: u8) -> Event {
    let harness_id = named(of);
    let mut fields = event(second, PromptReached { harness_id }.into()).into_fields();
    fields.source = Source::LaunchStream;
    Event::new(fields).expect("an event")
}

fn launched(second: u32, from: Option<(CarryHow, u8)>) -> Event {
    let before = "019b0000-0000-7000-8000-000000000002";
    let data = Launched {
        rotation: from.map(|_| RotationCause::Loss),
        carry: from.map(|(how, document)| Carry {
            how,
            body: body(document),
        }),
        continues: from.map(|_| before.parse().expect("the id of a session")),
    };
    event(second, data.into())
}

fn read(events: &[Event]) -> Documents {
    let mut documents = Documents::new(agent(3));
    events.iter().for_each(|event| documents.take(event));
    documents
}

fn kept(events: &[Event]) -> (Kept, Option<Document>) {
    let documents = read(events);
    let (kept, document) = documents.kept();
    (kept, document.cloned())
}

fn handoff(of: u8) -> Option<Document> {
    Some(Document {
        body: body(of),
        how: CarryHow::Handoff,
    })
}

/// The prompt that the work began with, the question for the handoff, and a prompt of after it, and as a turn the one
/// that each began.
const WORK: u8 = 1;
const QUESTION: u8 = 2;
const NEXT: u8 = 3;

/// A handoff is current while the session did nothing that it does not tell of. What Hive wrote goes by its place in the
/// log, and a turn that the log did not know before the question is none that the handoff tells of, whatever its time:
/// the clock can have been set back. A hook of an earlier turn that comes late outdoes nothing.
#[test]
fn a_handoff_is_current_until_the_session_does_something_else() {
    let (current, behind) = (Kept::Current, Kept::Behind);
    let written = [
        launched(0, None),
        prompts(1, WORK),
        begins(1, WORK),
        ends(2, WORK, DONE),
        asks(3, QUESTION),
        reached(4, QUESTION),
        begins(4, QUESTION),
        ends(9, QUESTION, DONE),
        handed_off(20, 21),
    ];
    let all = written.len();
    assert_eq!(kept(&written[..all - 1]), (Kept::None, None));
    assert_eq!(kept(&written), (current, handoff(21)));
    let closed = Over {
        cause: EndCause::Closed {},
        harness_id: None,
    };
    for (name, place, event, expected) in [
        // Behind the handoff, by its time and after the clock was set back.
        ("a prompt", all, prompts(30, NEXT), behind),
        ("a prompt, set back", all, prompts(2, NEXT), behind),
        ("the question again", all, asks(2, NEXT), behind),
        ("a typed prompt", all, begins(30, NEXT), behind),
        ("a typed prompt, set back", all, begins(2, NEXT), behind),
        ("an end alone", all, ends(30, NEXT, DONE), behind),
        ("an end alone, set back", all, ends(2, NEXT, DONE), behind),
        // The agent was sent on in the turn of its answer.
        ("its turn went on", all, ends(30, QUESTION, DONE), behind),
        (
            "its turn went on, set back",
            all,
            ends(2, QUESTION, DONE),
            behind,
        ),
        // What came late, or got a new place as a better source told it.
        ("the start before", all, begins(1, WORK), current),
        ("the end before", all, ends(2, WORK, DONE), current),
        ("its own start", all, begins(4, QUESTION), current),
        ("a start of then", all, begins(20, WORK), behind),
        ("an end of then", all, ends(20, WORK, DONE), behind),
        // Between the answer and the record of the handoff, which Hive makes once it has read the answer.
        (
            "a prompt before the record",
            all - 1,
            prompts(10, NEXT),
            behind,
        ),
        ("a typed one before it", all - 1, begins(10, NEXT), behind),
        ("one while it answers", all - 2, prompts(5, NEXT), behind),
        // A worker works for the turn that began it until the agent answers, and what it does after that is in no
        // answer, also where the handoff is written down later. The end of the session is no work.
        (
            "a worker before the answer",
            all - 1,
            by_a_worker(begins(8, NEXT)),
            current,
        ),
        (
            "a worker behind the answer",
            all - 1,
            by_a_worker(begins(10, NEXT)),
            behind,
        ),
        ("a worker", all, by_a_worker(begins(30, NEXT)), behind),
        (
            "a worker, set back",
            all,
            by_a_worker(begins(2, NEXT)),
            behind,
        ),
        (
            "an end of the session",
            all,
            event(30, closed.clone().into()),
            current,
        ),
        (
            "what is no work of a worker",
            all,
            by_a_worker(event(30, closed.into())),
            current,
        ),
    ] {
        let mut events = written.to_vec();
        events.insert(place, event);
        assert_eq!(kept(&events), (expected, handoff(21)), "{name}");
        // The next handoff tells of all of it, also where the clock says that it is the older one.
        events.extend([asks(12, 9), reached(12, 9)]);
        events.extend([ends(13, 9, DONE), handed_off(14, 23)]);
        assert_eq!(
            kept(&events),
            (current, handoff(23)),
            "{name}, and once more"
        );
    }
    // A turn that began between the question and the answer: the agent knew of it as it answered. Where the log has it
    // only behind the end, nobody knows whether its hooks came late or the clock was set back.
    for (place, second, expected) in [
        (5, 3, current),
        (7, 8, current),
        (7, 9, behind),
        (all - 1, 10, behind),
        (all - 1, 5, behind),
        (all, 5, behind),
        (all, 20, behind),
    ] {
        let mut events = written.to_vec();
        events.insert(place, begins(second, NEXT));
        let note = format!("one at {second} in the place {place}");
        assert_eq!(kept(&events), (expected, handoff(21)), "{note}");
    }
    // The agent was sent on in the turn of its answer, and the session ended before that turn did again. A hook that
    // came late is of before, and one in a turn that the handoff cannot tell of is not, whatever its time.
    for (second, of, expected) in [
        (30, QUESTION, behind),
        (20, QUESTION, behind),
        (8, QUESTION, current),
        (30, WORK, behind),
        (1, WORK, current),
        (30, NEXT, behind),
        (2, NEXT, behind),
    ] {
        for work in calls(second, of) {
            let events = [&written[..], slice::from_ref(&work)].concat();
            assert_eq!(kept(&events), (expected, handoff(21)), "{work:#?}");
        }
    }
    // The log knew of a turn before the question by a call alone, or by another word on it, and its start comes late.
    for known in [&calls(2, NEXT)[..], &[names_a_skill(2, NEXT)]].concat() {
        let mut events = written.to_vec();
        events.insert(4, known);
        events.push(begins(1, NEXT));
        assert_eq!(kept(&events), (current, handoff(21)));
    }
    // Any word on a turn that the log did not know says that this turn was, and is no work in one that it knew.
    for (place, second, of, expected) in [
        (all, 30, NEXT, behind),
        (all, 2, NEXT, behind),
        (all - 1, 10, NEXT, behind),
        (all, 30, WORK, current),
        (all, 30, QUESTION, current),
        (all - 1, 10, QUESTION, current),
    ] {
        let mut events = written.to_vec();
        events.insert(place, names_a_skill(second, of));
        let note = format!("a skill at {second} in the turn of {of}");
        assert_eq!(kept(&events), (expected, handoff(21)), "{note}");
    }
    // A worker that was there before the handoff: what it does goes by its time.
    for (second, expected) in [(8, current), (12, behind), (20, behind), (30, behind)] {
        for work in calls(second, WORK) {
            let mut events = written.to_vec();
            events.insert(3, by_a_worker(begins(1, WORK)));
            events.push(by_a_worker(work));
            assert_eq!(
                kept(&events),
                (expected, handoff(21)),
                "a worker at {second}"
            );
        }
    }
    // A request names no turn. The transcript and the stream tell of those of the work, and telemetry of those that
    // the harness makes beside it, as for a title.
    let (transcript, stream) = (Source::TranscriptImport, Source::LaunchStream);
    for (place, second, source, expected) in [
        (all, 30, &transcript, behind),
        (all, 30, &stream, behind),
        (all, 20, &transcript, behind),
        // It came late, and the agent made it behind the end that the handoff was read at.
        (all, 12, &transcript, behind),
        (all, 8, &transcript, current),
        (all, 30, &Source::Telemetry, current),
        (all - 1, 10, &transcript, behind),
        (all - 1, 8, &transcript, current),
        (all - 1, 10, &Source::Telemetry, current),
    ] {
        for of_a_worker in [false, true] {
            let mut event = request(second, source.clone());
            if of_a_worker {
                event = by_a_worker(event);
            }
            let mut events = written.to_vec();
            events.insert(place, event);
            let note = format!("{source:?} at {second}, of a worker: {of_a_worker}");
            assert_eq!(kept(&events), (expected, handoff(21)), "{note}");
        }
    }
    // Without its question a handoff tells of what stands before it.
    let alone = [begins(1, WORK), ends(2, WORK, DONE), handed_off(3, 21)];
    assert_eq!(kept(&alone), (current, handoff(21)));
    let and_then = [&alone[..], &[begins(2, NEXT)]].concat();
    assert_eq!(kept(&and_then), (behind, handoff(21)));
    // Work goes by the time of the handoff where no end of an answer is there, and where the clock was set back since
    // that end.
    let set_back = [&written[..all - 1], &[handed_off(3, 21)]].concat();
    for events in [&alone[..], &set_back] {
        let mut events = events.to_vec();
        events.insert(1, by_a_worker(begins(1, WORK)));
        for (second, expected) in [(2, current), (3, behind), (4, behind)] {
            for work in calls(second, WORK) {
                for work in [by_a_worker(work.clone()), work] {
                    let events = [&events[..], &[work]].concat();
                    assert_eq!(kept(&events), (expected, handoff(21)), "{events:#?}");
                }
            }
        }
    }
}

/// The agent was sent on behind the end that it answered with, and the handoff was written down after that, as where
/// the session was lost in between and Hive came back later. It does not tell of that work, until its turn ends once
/// more.
#[test]
fn a_handoff_does_not_tell_of_work_behind_the_end_that_it_was_read_at() {
    let answered = [
        launched(0, None),
        prompts(1, WORK),
        begins(1, WORK),
        ends(2, WORK, DONE),
        asks(3, QUESTION),
        reached(4, QUESTION),
        begins(4, QUESTION),
        ends(9, QUESTION, DONE),
    ];
    let lost = event(
        13,
        Over {
            cause: EndCause::Lost {},
            harness_id: None,
        }
        .into(),
    );
    for (second, of, expected) in [
        (12, QUESTION, Kept::Behind),
        (12, WORK, Kept::Behind),
        // At the time of the end nobody knows which was first, and a hook that came late has a time of before it.
        (9, QUESTION, Kept::Behind),
        (8, QUESTION, Kept::Current),
        (1, WORK, Kept::Current),
    ] {
        for work in calls(second, of) {
            let worked = [&answered[..], slice::from_ref(&work)].concat();
            let gone = [&worked[..], &[lost.clone(), handed_off(20, 21)]].concat();
            assert_eq!(kept(&gone), (expected, handoff(21)), "{work:#?}");
            // The order in which they came says nothing.
            for place in [7, 9] {
                let mut other = [&answered[..], &[handed_off(20, 21)]].concat();
                other.insert(place, work.clone());
                assert_eq!(kept(&other), (expected, handoff(21)), "{other:#?}");
            }
            let once_more = [&worked[..], &[ends(15, QUESTION, DONE), handed_off(20, 21)]];
            assert_eq!(kept(&once_more.concat()), (Kept::Current, handoff(21)));
        }
    }
    // Of two ends of the answer, and of two that worked behind it, the later counts, whichever came first.
    let [late, ..] = calls(8, QUESTION);
    let [worked, ..] = calls(12, QUESTION);
    for (more, expected) in [
        ([ends(7, QUESTION, DONE), late.clone()], Kept::Current),
        ([worked, late], Kept::Behind),
    ] {
        let events = [&answered[..], &more, &[handed_off(20, 21)]].concat();
        assert_eq!(kept(&events), (expected, handoff(21)), "{more:#?}");
    }
    // What the adapter closes with the turn is no work behind its end, and neither is the request that the end came
    // of. A call whose hook was late comes with its own time, and its closing with that of the end.
    let late = [
        calls(8, QUESTION)[..1].to_vec(),
        closes(9, QUESTION).to_vec(),
    ]
    .concat();
    let asked = request(9, Source::TranscriptImport);
    for more in [closes(9, QUESTION).to_vec(), late, vec![asked]] {
        let before = [&answered[..], &more, &[handed_off(20, 21)]].concat();
        assert_eq!(kept(&before), (Kept::Current, handoff(21)), "{more:#?}");
        let behind = [&answered[..], &[handed_off(20, 21)], &more].concat();
        assert_eq!(kept(&behind), (Kept::Current, handoff(21)), "{more:#?}");
    }
    for more in closes(10, QUESTION) {
        let events = [&answered[..], &[more, handed_off(20, 21)]].concat();
        assert_eq!(kept(&events), (Kept::Behind, handoff(21)));
    }
    // A turn that somebody stopped behind its answer had gone on.
    let cut = [
        &answered[..],
        &[ends(12, QUESTION, CUT), handed_off(20, 21)],
    ]
    .concat();
    assert_eq!(kept(&cut), (Kept::Behind, handoff(21)));
    // The start of the turn is no work behind its end, also where another source gives it a later time.
    let started = [&answered[..], &[begins(12, QUESTION), handed_off(20, 21)]].concat();
    assert_eq!(kept(&started), (Kept::Current, handoff(21)));
}

/// The handoff tells of the turn that took the question in, whichever that was. Of one that came of a question to which
/// the log has no answer nobody knows what it tells of.
#[test]
fn a_handoff_is_that_of_the_turn_that_took_the_question_in() {
    let (current, behind) = (Kept::Current, Kept::Behind);
    let begun = [launched(0, None), prompts(1, WORK), begins(1, WORK)];
    for (name, events, expected) in [
        (
            "the turn that ran",
            vec![reached(5, QUESTION), ends(9, WORK, DONE)],
            current,
        ),
        (
            "the turn that ran, until the session ended",
            vec![
                reached(5, QUESTION),
                ends(9, WORK, DONE),
                ends(10, WORK, TurnEndCause::SessionEnded {}),
            ],
            behind,
        ),
        (
            "it was stopped",
            vec![reached(5, QUESTION), ends(9, WORK, CUT)],
            behind,
        ),
        (
            "one that it began",
            vec![
                ends(5, WORK, DONE),
                reached(5, QUESTION),
                begins(5, QUESTION),
                ends(9, QUESTION, DONE),
            ],
            current,
        ),
        (
            "one behind it",
            vec![
                reached(5, QUESTION),
                ends(8, WORK, DONE),
                begins(8, NEXT),
                ends(9, NEXT, DONE),
            ],
            behind,
        ),
        (
            "the earlier one ended once more",
            vec![
                ends(4, WORK, DONE),
                reached(5, QUESTION),
                ends(8, QUESTION, DONE),
                ends(9, WORK, DONE),
            ],
            behind,
        ),
        ("never taken up", vec![ends(9, WORK, DONE)], behind),
        ("no end", vec![reached(5, QUESTION)], behind),
        (
            "it ended with a request that failed",
            vec![reached(5, QUESTION), ends(9, WORK, DONE), fails(9, WORK)],
            behind,
        ),
        (
            "one that it began, and the turn before ended at the very time of its end",
            vec![
                reached(5, QUESTION),
                begins(5, QUESTION),
                ends(9, WORK, DONE),
                ends(9, QUESTION, DONE),
            ],
            behind,
        ),
        (
            "taken up too late",
            vec![ends(8, QUESTION, DONE), reached(9, QUESTION)],
            behind,
        ),
    ] {
        let events = [&begun[..], &[asks(3, QUESTION)], &events[..]].concat();
        let written = [&events[..], &[handed_off(12, 21)]].concat();
        assert_eq!(kept(&written), (expected, handoff(21)), "{name}");
        // The turn that wrote it goes on.
        for event in [
            ends(14, WORK, DONE),
            ends(14, WORK, CUT),
            calls(14, WORK)[0].clone(),
        ] {
            let events = [&written[..], &[event]].concat();
            assert_eq!(kept(&events), (behind, handoff(21)), "{name}");
        }
    }
    // One more end of the turn that wrote it says so as well, whatever its time: the clock was set back.
    for cause in [DONE, CUT] {
        let events = [
            asks(3, QUESTION),
            reached(5, QUESTION),
            ends(9, WORK, DONE),
            handed_off(12, 21),
            ends(8, WORK, cause),
        ];
        let events = [&begun[..], &events[..]].concat();
        assert_eq!(kept(&events), (behind, handoff(21)));
    }
}

/// A question to a session at rest begins a turn, which the harness names itself. The hook of that turn and the sign of the
/// stream are told beside each other, so the log can have either first.
#[test]
fn a_handoff_of_a_turn_that_the_harness_named_itself_is_current() {
    let signs = [reached(4, QUESTION), begins(4, QUESTION)];
    for (first, second) in [(0, 1), (1, 0)] {
        let mut log = vec![
            launched(0, None),
            prompts(1, WORK),
            reached(1, WORK),
            begins(1, WORK),
            ends(2, WORK, DONE),
            asks(3, QUESTION),
            signs[first].clone(),
            signs[second].clone(),
            request(8, Source::TranscriptImport),
            ends(9, QUESTION, DONE),
            handed_off(20, 21),
        ];
        assert_eq!(kept(&log), (Kept::Current, handoff(21)));
        log.push(begins(30, NEXT));
        assert_eq!(kept(&log), (Kept::Behind, handoff(21)));
    }
}

/// A question that Hive asks right behind a prompt, before the hook of the turn that began with that one is there. The turn
/// calls nothing, so it ends before the harness takes the question up.
#[test]
fn a_handoff_that_was_asked_for_before_the_running_turn_had_a_name_is_current() {
    let log = |is_taken_up: bool| {
        let sign = is_taken_up.then(|| reached(1, WORK));
        let behind = [
            asks(1, QUESTION),
            begins(1, WORK),
            ends(3, WORK, DONE),
            reached(4, QUESTION),
            begins(4, QUESTION),
            ends(9, QUESTION, DONE),
            handed_off(20, 21),
        ];
        let before = [launched(0, None), prompts(1, WORK)];
        (before.into_iter().chain(sign).chain(behind)).collect::<Vec<_>>()
    };
    assert_eq!(kept(&log(true)), (Kept::Current, handoff(21)));
    // Without the sign of that prompt nothing says that the turn began with it.
    assert_eq!(kept(&log(false)), (Kept::Behind, handoff(21)));
}

/// Which turn began with a prompt goes by the first name that the log has of each turn, and by the end of the one before,
/// however that ended.
#[test]
fn the_turn_that_a_prompt_began_is_the_next_that_the_log_names_first() {
    let begun = [
        launched(0, None),
        prompts(1, WORK),
        reached(1, WORK),
        begins(1, WORK),
    ];
    let asked_as_the_next_begins = [
        asks(4, QUESTION),
        begins(4, NEXT),
        ends(6, NEXT, DONE),
        reached(7, QUESTION),
        begins(7, QUESTION),
        ends(9, QUESTION, DONE),
        handed_off(20, 21),
    ];
    let next = [prompts(3, NEXT), reached(3, NEXT)];
    let kept_after = |before: &[Event]| {
        let log = [&begun[..], before, &asked_as_the_next_begins[..]].concat();
        kept(&log).0
    };
    // The turn of the first prompt has its name, so nobody prompted the one that comes behind the question.
    assert_eq!(kept_after(&[ends(2, WORK, DONE)]), Kept::Behind);
    for end in [DONE, CUT] {
        let before = [&[ends(2, WORK, end)][..], &next].concat();
        assert_eq!(kept_after(&before), Kept::Current);
    }
    // A hook of the turn before that comes late names none for the first time.
    let late = [
        &[ends(2, WORK, DONE)][..],
        &next,
        &[called_out(2, WORK, ToolOutcome::Ok)],
    ];
    assert_eq!(kept_after(&late.concat()), Kept::Current);
}

/// A question that reaches the agent while a turn runs begins none: that turn takes it in and writes the handoff.
#[test]
fn a_handoff_that_a_running_turn_wrote_is_current() {
    let mut log = vec![
        launched(0, None),
        prompts(1, WORK),
        reached(1, WORK),
        begins(1, WORK),
        asks(3, QUESTION),
        called_out(4, WORK, ToolOutcome::Ok),
        reached(5, QUESTION),
        request(8, Source::TranscriptImport),
        ends(9, WORK, DONE),
        handed_off(20, 21),
    ];
    assert_eq!(kept(&log), (Kept::Current, handoff(21)));
    log.push(ends(30, WORK, DONE));
    assert_eq!(kept(&log), (Kept::Behind, handoff(21)));
}

/// A worker in the session can be the first of which the log hears, as where the hooks were set up while it ran.
#[test]
fn the_handoff_is_that_of_the_agent_of_the_session() {
    let log = [
        by_a_worker(calls(1, WORK)[0].clone()),
        asks(3, QUESTION),
        reached(4, QUESTION),
        begins(4, QUESTION),
        ends(9, QUESTION, DONE),
        handed_off(20, 21),
    ];
    assert_eq!(kept(&log), (Kept::Current, handoff(21)));
}

/// A later generation has the document that it started from: current as long as it did nothing, as where
/// its launch never began, and behind once it works, whatever the clock says.
#[test]
fn a_later_generation_has_the_document_that_it_started_from() {
    let first = launched(9, Some((CarryHow::Pack, 31)));
    let pack = Some(Document {
        body: body(31),
        how: CarryHow::Pack,
    });
    assert_eq!(kept(slice::from_ref(&first)), (Kept::Current, pack.clone()));
    let from_a_handoff = launched(9, Some((CarryHow::Handoff, 31)));
    assert_eq!(kept(&[from_a_handoff]), (Kept::Current, handoff(31)));
    let title = request(12, Source::Telemetry);
    assert_eq!(kept(&[first.clone(), title]), (Kept::Current, pack.clone()));
    for second in [1, 9, 12] {
        for event in [
            prompts(second, WORK),
            begins(second, WORK),
            ends(second, WORK, DONE),
            names_a_skill(second, WORK),
            request(second, Source::TranscriptImport),
        ] {
            let mut events = vec![first.clone(), event];
            assert_eq!(kept(&events), (Kept::Behind, pack.clone()), "{events:#?}");
            events.extend([asks(13, QUESTION), reached(13, QUESTION)]);
            events.extend([ends(14, QUESTION, DONE), handed_off(15, 32)]);
            assert_eq!(kept(&events), (Kept::Current, handoff(32)), "{events:#?}");
        }
    }
}

/// A turn that somebody stopped stays the last word on the session until the next prompt or turn. One that ended by
/// itself says nothing of the kind, and neither does a worker that somebody stopped.
#[test]
fn a_turn_that_somebody_stopped_is_remembered_until_the_next_prompt() {
    let (first, next) = (WORK, NEXT);
    // What the hooks say goes by its time: whichever came first, it says the same.
    for (events, stopped) in [
        (vec![begins(1, first)], false),
        (vec![begins(1, first), ends(4, first, DONE)], false),
        (vec![begins(1, first), ends(4, first, CUT)], true),
        (vec![ends(4, first, CUT)], true),
        (
            vec![begins(1, first), ends(4, first, CUT), begins(5, next)],
            false,
        ),
        (
            vec![ends(4, first, CUT), begins(5, next), ends(6, next, DONE)],
            false,
        ),
        (
            vec![ends(4, first, CUT), begins(5, next), ends(6, next, CUT)],
            true,
        ),
        // Another end stands behind it, and no start.
        (vec![ends(4, first, CUT), ends(6, next, DONE)], false),
        (vec![ends(4, first, DONE), ends(6, next, CUT)], true),
        // At one and the same time the stop is the last word.
        (vec![ends(4, first, CUT), begins(4, next)], true),
        (vec![ends(4, first, CUT), ends(4, first, DONE)], true),
        // The turn that was stopped is no other one, whatever the clock says of its start.
        (vec![ends(4, first, CUT), begins(5, first)], true),
    ] {
        for back in [false, true] {
            let mut events = events.clone();
            if back {
                events.reverse();
            }
            // Any event of its own agent says which one that is.
            events.insert(0, launched(0, None));
            assert_eq!(read(&events).stopped(), stopped, "{events:#?}");
        }
    }
    // What Hive writes goes by its place.
    for (events, stopped) in [
        (vec![ends(4, first, CUT), prompts(5, next)], false),
        (vec![ends(4, first, CUT), prompts(2, next)], false),
        (
            vec![ends(4, first, CUT), prompts(2, next), ends(3, next, CUT)],
            true,
        ),
        // The stop of the turn of this prompt comes after it, whatever the clock says.
        (
            vec![begins(9, first), prompts(2, next), ends(3, next, CUT)],
            true,
        ),
        // The end of an earlier turn comes late. Nobody knows that from one of its own turn once the clock was set back.
        (vec![prompts(5, next), ends(3, first, CUT)], false),
        // What is kept of a session is no word on the turn that was stopped.
        (vec![ends(4, first, CUT), handed_off(5, 1)], true),
        (
            vec![
                ends(4, first, CUT),
                by_a_worker(ends(6, first, DONE)),
                by_a_worker(begins(7, next)),
            ],
            true,
        ),
        (
            vec![by_a_worker(ends(2, first, CUT)), ends(1, first, DONE)],
            false,
        ),
    ] {
        let events = [vec![launched(0, None)], events].concat();
        assert_eq!(read(&events).stopped(), stopped, "{events:#?}");
    }
}

fn person() -> Actor {
    Actor::Person {
        person: "01b9061d-e500-7b92-93f0-106bc147196e"
            .parse()
            .expect("a person"),
    }
}

fn schedule() -> Actor {
    Actor::Schedule {
        schedule: "handoff".parse().expect("a schedule"),
        project: None,
    }
}

/// The same event as `actor` had it.
fn by(event: Event, actor: &Actor) -> Event {
    let mut fields = event.into_fields();
    fields.actor = Some(actor.clone());
    Event::new(fields).expect("an event")
}

/// An agent that was asked and wrote no handoff is not asked again before the person prompts it. Time that
/// goes by changes nothing, and neither does a prompt that no person gave. Hive writes all of it, so it goes by its
/// place in the log, also once the clock was set back.
#[test]
fn an_agent_that_wrote_no_handoff_is_remembered() {
    let (person, schedule) = (person(), schedule());
    let other = Actor::Agent { agent: agent(7) };
    let asked = |second| by(asks(second, QUESTION), &schedule);
    // Somebody typed the prompt of the turn into the harness.
    let typed = |second, of, actor: &Actor| {
        let about = EventId::new(at(second), [7; RANDOM_BYTES]);
        let on = ReportOn::Started {};
        by(
            event_of(second, Some(of), Reported { about, on }.into()),
            actor,
        )
    };
    let old = reference("An earlier question.");
    let as_before = |second| {
        let data = Prompted::new(None, old.clone());
        by(event(second, data.into()), &person)
    };
    for (events, refused) in [
        (vec![], false),
        (vec![by(prompted(1), &person)], false),
        (vec![by(prompted(1), &person), asked(2)], true),
        (vec![asked(2), prompted(3)], true),
        (vec![asked(2), by(prompted(3), &schedule)], true),
        // An agent above it is no person, and what it sends is often a prompt a minute.
        (vec![asked(2), by(prompted(3), &other)], true),
        (vec![asked(2), by(prompted(3), &person)], false),
        (
            vec![asked(2), begins(3, WORK), typed(3, WORK, &person)],
            false,
        ),
        (
            vec![asked(2), begins(3, WORK), typed(3, WORK, &other)],
            true,
        ),
        (
            vec![begins(1, WORK), asked(2), typed(1, WORK, &person)],
            true,
        ),
        (vec![asked(2), by(prompted(3), &person), asked(4)], true),
        (vec![asked(2), handed_off(3, 1)], false),
        (vec![handed_off(1, 1), asked(2)], true),
        (vec![asked(2), handed_off(3, 1), asked(4)], true),
        // The person's own question for a handoff is no other prompt, and neither is one of an earlier build.
        (vec![by(asked(2), &person)], true),
        (vec![by(asked(2), &other)], true),
        (vec![asked(2), as_before(3)], true),
        (vec![as_before(3)], true),
        (vec![launched(1, Some((CarryHow::Pack, 1))), asked(2)], true),
        // A session that started from a document was asked nothing yet.
        (vec![launched(1, Some((CarryHow::Pack, 1)))], false),
    ] {
        for set_back in [false, true] {
            let mut documents = Documents::new(agent(3));
            documents.questions.push(old.clone());
            for event in &events {
                let mut fields = (**event).clone();
                if set_back {
                    let second = 50 - (event.at.unix_millis() - at(0).unix_millis()) / 1_000;
                    fields.at = at(u32::try_from(second).expect("a second"));
                }
                documents.take(&Event::new(fields).expect("an event"));
            }
            assert_eq!(documents.refused(), refused, "{set_back}: {events:#?}");
        }
    }
}

/// A build that asks with other words still knows the question of the one before. Where the first line is red the text of
/// the question was changed: the reference that stands here goes into `ask::EARLIER`, and the new one takes its place.
#[test]
fn a_question_that_hive_asked_with_stays_known() {
    assert_eq!(
        questions()[0].as_str(),
        "sha256:a8751c71e0fd9c8d63a77a82e67da92e676adf493a20d09cb1813b3418b1a283"
    );
    assert_eq!(questions().len(), 1 + ask::EARLIER.len(), "each one reads");
}

/// The log knows who gave a prompt that Hive sent, and who gave the brief of a session that Hive launched.
/// The first prompt of a later generation is a document, and of the words of two it does not say whose they are.
#[test]
fn who_gave_a_prompt_is_read_from_the_log() {
    let says = |second, text: &str, actor: Option<&Actor>| {
        let data = Prompted::new(None, reference(text));
        let event = event(second, data.into());
        match actor {
            Some(actor) => by(event, actor),
            None => event,
        }
    };
    let (person, schedule) = (person(), schedule());
    let events = [
        by(launched(1, None), &person),
        says(2, "Go on.", Some(&person)),
        says(3, "Go on.", Some(&person)),
        says(4, "Render it.", Some(&schedule)),
        says(5, "Ship it.", Some(&person)),
        says(6, "Ship it.", Some(&schedule)),
        says(7, "Count them.", None),
        says(8, "Ship it.", Some(&person)),
    ];
    let mut prompts = Prompts::default();
    prompts.with(|givers| assert_eq!((givers.first, (givers.of)("Go on.")), (None, None)));
    events.iter().for_each(|event| prompts.take(event));
    prompts.with(|givers| {
        assert_eq!(givers.first, Some(Giver::Person));
        for (text, giver) in [
            ("Go on.", Some(Giver::Person)),
            ("Render it.", Some(Giver::Hive)),
            ("Ship it.", Some(Giver::Unknown)),
            ("Count them.", Some(Giver::Unknown)),
            ("Push it.", None),
        ] {
            assert_eq!((givers.of)(text), giver, "{text}");
        }
    });
    let mut later = Prompts::default();
    later.take(&launched(1, Some((CarryHow::Pack, 31))));
    later.started_from(&reference("Pick the apples."));
    later.with(|givers| {
        assert_eq!(givers.first, None);
        assert_eq!((givers.of)("Pick the apples."), None);
    });
    // The brief of the launch is a text like another: whoever asked for the launch gave it, and nobody knows it
    // of one that somebody else sent again.
    for brief in ["Pick the apples.", "Render it."] {
        prompts.started_from(&reference(brief));
    }
    prompts.with(|givers| {
        assert_eq!((givers.of)("Pick the apples."), Some(Giver::Person));
        assert_eq!((givers.of)("Render it."), Some(Giver::Unknown));
    });
}

#[test]
fn a_text_is_named_as_the_store_names_it() {
    assert_eq!(
        reference("").as_str(),
        "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
