use core::slice;

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::cost::{Billing, TokenCountFields, TokenCounts};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::{Ended, HandedOff, PromptReached, Prompted, Resumed};
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{EventFields, EventId};
use hive_core::event::{model_request, permission, skill, tool, turn};
use hive_core::id::SessionId;
use hive_core::id::{NodeId, RANDOM_BYTES, RunId};
use hive_core::placement::DialSetting;
use hive_core::spine::TurnEndCause;

use super::*;

/// The time `second` seconds into the tests.
fn at(second: u32) -> Timestamp {
    format!("2030-01-09T10:00:{second:02}.000Z")
        .parse()
        .expect("a time")
}

/// The ids that Hive gave the harness with the question, and with another prompt.
const QUESTION: &str = "11111111-1111-4111-8111-111111111111";
const PROMPT: &str = "11111111-2222-4222-8222-222222222222";

/// The ids that the harness gave its turns, none of which is that of a prompt: the one that the question began, one of
/// before it, and one more.
const TURN: &str = "22222222-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const THIRD: &str = "22222222-3333-4333-8333-333333333333";

fn named(id: &str) -> ExternalId {
    ExternalId::from_reported(id).expect("the harness's id of a prompt")
}

fn session() -> SessionId {
    let text = "019b0000-0000-7000-8000-000000000001";
    text.parse().expect("the id of a session")
}

fn agent(of: u8) -> AgentId {
    AgentId::new(at(0), [of; RANDOM_BYTES])
}

/// The event of `data` at `second`, in the turn that the harness names `turn` where it is in one. A hook tells of a turn, and
/// Hive writes the rest itself.
fn event(second: u32, turn: Option<&str>, data: Data) -> Event {
    let draw = |byte| [byte; RANDOM_BYTES];
    let mut fields = EventFields {
        id: EventId::new(at(second), draw(9)),
        at: at(second),
        node: NodeId::new(at(0), draw(1)),
        source: turn.map_or(Source::Hive, |_| Source::Hook),
        run: Some(RunId::new(at(0), draw(2))),
        agent: Some(agent(3)),
        session: Some(session()),
        turn: turn.map(|turn| TurnId::derived(session(), &named(turn))),
        actor: None,
        data,
    };
    // A start that names the harness's id of its prompt has the id that is derived from it.
    if let Some(key) = fields.key() {
        fields.id = EventId::derived(&key);
    }
    Event::new(fields).expect("an event")
}

fn body() -> BodyRef {
    BodyRef::try_from(format!("sha256:{:064x}", 7)).expect("a body")
}

fn prompted(second: u32, prompt: &str) -> Event {
    let data = Prompted::new(Some(named(prompt)), body());
    event(second, None, data.into())
}

/// The harness says that the agent takes up the prompt that Hive gave it under this id.
fn reached(second: u32, prompt: &str) -> Event {
    let harness_id = named(prompt);
    let data = PromptReached { harness_id }.into();
    let mut fields = event(second, None, data).into_fields();
    fields.source = Source::LaunchStream;
    Event::new(fields).expect("an event")
}

fn started(second: u32, turn: &str) -> Event {
    let harness_id = Some(named(turn));
    event(second, Some(turn), turn::Started { harness_id }.into())
}

fn ended(second: u32, turn: &str, cause: TurnEndCause) -> Event {
    event(second, Some(turn), turn::Ended::of(cause).into())
}

/// A request of the turn that failed, as the hook of its end tells of it.
fn fails(second: u32, turn: &str) -> Event {
    let data = model_request::Failed {
        harness_id: None,
        error: named("rate_limit"),
    };
    event(second, Some(turn), data.into())
}

/// A call of a tool, a permission that was asked for it, a yes to that and its end.
fn calls(second: u32, turn: &str) -> [Event; 4] {
    let tool = || named("Bash");
    let of = |data| event(second, Some(turn), data);
    [
        of(tool::Called {
            harness_id: None,
            tool: tool(),
            class: None,
        }
        .into()),
        of(permission::Requested {
            harness_id: None,
            tool: tool(),
            class: None,
        }
        .into()),
        of(permission::Decided {
            harness_id: None,
            tool: tool(),
            verdict: PermissionVerdict::Allow,
        }
        .into()),
        of(tool::Finished {
            harness_id: None,
            tool: tool(),
            outcome: ToolOutcome::Ok,
        }
        .into()),
    ]
}

/// What the adapter closes of a call that stands open as its turn ends, which has the time of that end: a no and the
/// end of a call that was refused, and the end of one that was cut off.
fn closes(second: u32, turn: &str) -> [Event; 3] {
    let of = |data| event(second, Some(turn), data);
    let ends = |outcome| {
        of(tool::Finished {
            harness_id: None,
            tool: named("Bash"),
            outcome,
        }
        .into())
    };
    let denied = permission::Decided {
        harness_id: None,
        tool: named("Bash"),
        verdict: PermissionVerdict::Deny,
    };
    [
        of(denied.into()),
        ends(ToolOutcome::Refused),
        ends(ToolOutcome::Interrupted),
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
    let mut fields = event(second, None, data.into()).into_fields();
    fields.source = source;
    Event::new(fields).expect("an event")
}

/// A skill that the person named in a prompt, which a hook of its own tells of. It is no work by itself.
fn names_a_skill(second: u32, turn: &str) -> Event {
    let data = skill::Loaded {
        harness_id: None,
        skill: named("review"),
    };
    event(second, Some(turn), data.into())
}

fn handed_off(second: u32) -> Event {
    let data = HandedOff {
        body: body(),
        complete: true,
    };
    event(second, None, data.into())
}

/// The turn of the question finished at `second`.
fn answered(second: u32) -> SoFar {
    SoFar::Answered(Answer(at(second)))
}

/// An end of the session. Hive writes it itself where it caused it or presumes it, and a hook tells of any other.
fn over_by(second: u32, cause: EndCause) -> Event {
    let data = Ended {
        cause,
        harness_id: None,
    };
    let mut fields = prompted(second, PROMPT).into_fields();
    fields.data = data.into();
    match cause {
        EndCause::Rotated {} | EndCause::Stopped {} => {
            fields.actor = Some(Actor::Rule {
                rule: "rotation".parse().expect("a rule"),
                project: None,
            });
        }
        EndCause::Lost {} => {}
        _ => fields.source = Source::Hook,
    }
    Event::new(fields).expect("an event")
}

fn over(second: u32) -> Event {
    over_by(second, EndCause::Closed {})
}

/// The session goes on, as Hive says it or as a hook does.
fn resumed(second: u32, source: Source) -> Event {
    let data = Resumed {
        rotation: None,
        placement: None,
    };
    let mut fields = event(second, None, data.into()).into_fields();
    fields.source = source;
    Event::new(fields).expect("an event")
}

fn listened(events: &[Event]) -> Listening {
    let mut listening = Listening::new(agent(3), named(QUESTION));
    events.iter().for_each(|event| listening.take(event));
    listening
}

fn so_far(events: &[Event]) -> SoFar {
    listened(events).so_far()
}

/// What the session did before the question says nothing, and neither does the turn of the question while it
/// runs.
#[test]
fn the_answer_is_the_end_of_the_turn_of_the_question() {
    let finished = TurnEndCause::Finished {};
    let mut events = vec![
        prompted(1, PROMPT),
        started(1, OTHER),
        ended(2, OTHER, finished),
    ];
    assert_eq!(so_far(&events), SoFar::NotAsked);
    events.push(prompted(3, QUESTION));
    assert_eq!(so_far(&events), SoFar::Waits);
    events.extend([reached(4, QUESTION), started(4, TURN)]);
    assert_eq!(so_far(&events), SoFar::Waits);
    // The end of an earlier turn, which comes late.
    events.push(ended(2, OTHER, finished));
    assert_eq!(so_far(&events), SoFar::Waits);
    events.push(ended(9, TURN, finished));
    assert_eq!(so_far(&events), answered(9));
    // It stands where the session ends after it, and where the two ends come in the other order.
    events.push(over(10));
    assert_eq!(so_far(&events), answered(9));
    assert_eq!(listened(&events).ended(), Some(EndCause::Closed {}));
    let count = events.len();
    events.swap(count - 1, count - 2);
    assert_eq!(so_far(&events), answered(9));
    events.push(handed_off(11));
    assert_eq!(so_far(&events), SoFar::HandedOff);
    // The handoff that is kept does not stand once the session works again.
    for again in [
        prompted(12, PROMPT),
        started(12, THIRD),
        resumed(12, Source::Hive),
    ] {
        assert_eq!(so_far(&[&events[..], &[again]].concat()), SoFar::Prompted);
    }
}

/// A session is asked more than once. The handoff that it wrote before this question, and an end of it that somebody
/// took back, say nothing of the answer.
#[test]
fn what_became_of_an_earlier_question_is_not_the_answer() {
    let finished = TurnEndCause::Finished {};
    let before = [
        prompted(1, PROMPT),
        ended(2, OTHER, finished),
        handed_off(3),
        over(4),
        resumed(5, Source::Hive),
        prompted(6, QUESTION),
    ];
    assert_eq!(so_far(&before), SoFar::Waits);
    assert_eq!(listened(&before).ended(), None);
    let after = [reached(7, QUESTION), ended(9, TURN, finished)];
    let after = [&before[..], &after].concat();
    assert_eq!(so_far(&after), answered(9));
}

/// A hook of the person's sends the agent on behind the end that was heard: no answer is there before the turn ends
/// again, and none at all where the session ends before that.
#[test]
fn an_answer_does_not_stand_once_its_turn_goes_on() {
    let finished = TurnEndCause::Finished {};
    let heard = [
        prompted(3, QUESTION),
        reached(4, QUESTION),
        started(4, TURN),
        ended(5, TURN, finished),
    ];
    let of_work = |second| {
        let request = request(second, Source::TranscriptImport);
        [&calls(second, TURN)[..], &[request]].concat()
    };
    for work in of_work(6) {
        for place in [3, 4] {
            let mut events = heard.to_vec();
            events.insert(place, work.clone());
            assert_eq!(so_far(&events), SoFar::Waits, "{work:#?}");
            let lost = [&events[..], &[over_by(7, EndCause::Lost {})]].concat();
            assert_eq!(so_far(&lost), SoFar::Ended);
            events.push(ended(8, TURN, finished));
            assert_eq!(so_far(&events), answered(8));
        }
    }
    // At the time of the end nobody knows which was first.
    for work in calls(5, TURN) {
        assert_eq!(so_far(&[&heard[..], &[work]].concat()), SoFar::Waits);
    }
    for closed in closes(6, TURN) {
        assert_eq!(so_far(&[&heard[..], &[closed]].concat()), SoFar::Waits);
    }
    // Of two that are behind the question the later counts, whichever came first.
    for work in of_work(6) {
        for other in of_work(4) {
            assert_eq!(
                so_far(&[&heard[..], &[work.clone(), other]].concat()),
                SoFar::Waits
            );
        }
    }
    // What the adapter closes with the turn is of before the end, and so are the request that the end came of, a hook
    // that came late and the start of the turn. A title is no work.
    let title = request(6, Source::Telemetry);
    let asked = request(5, Source::TranscriptImport);
    let before = [of_work(4), closes(5, TURN).to_vec(), vec![asked]].concat();
    let others = [started(6, TURN), names_a_skill(6, TURN), title.clone()];
    for event in [&before[..], &others].concat() {
        let events = [&heard[..], slice::from_ref(&event)].concat();
        assert_eq!(so_far(&events), answered(5), "{event:#?}");
    }
    // The hook of the end says its time by the tick of the system, and the transcript that of the request to the
    // millisecond.
    for (behind, counts) in [(1, false), (16, false), (20, false), (21, true)] {
        let mut fields = request(5, Source::TranscriptImport).into_fields();
        fields.at = Timestamp::from_unix_millis(at(5).unix_millis() + behind).expect("a time");
        let event = Event::new(fields).expect("an event");
        let told = so_far(&[&heard[..], &[event]].concat());
        let expected = if counts { SoFar::Waits } else { answered(5) };
        assert_eq!(told, expected, "{behind} ms behind the end");
    }
    // A call whose hook was late comes with its own time, and its closing with that of the end.
    let [called, ..] = calls(4, TURN);
    let late = [&heard[..], &[called], &closes(5, TURN)].concat();
    assert_eq!(so_far(&late), answered(5));
    assert_eq!(so_far(&[&heard[..1], &[title]].concat()), SoFar::Waits);
}

/// The words of an answer are read behind an end that was heard, and with a word that the session stands still behind
/// it. What the harness says as the turn ends has the time of that end, and is no such word.
#[test]
fn words_are_read_behind_the_end_that_was_heard() {
    let finished = TurnEndCause::Finished {};
    let mut events = vec![
        prompted(3, QUESTION),
        reached(4, QUESTION),
        ended(5, TURN, finished),
    ];
    let SoFar::Answered(answer) = so_far(&events) else {
        panic!("the turn finished");
    };
    assert_eq!(answer.at(), at(5));
    for (still, is_read) in [
        (Still::Rests(at(4)), false),
        (Still::Rests(at(5)), false),
        (Still::Rests(at(6)), true),
        (Still::Gone, true),
    ] {
        let words = answer.words(still, || Some("## Goal".to_owned()));
        let text = words.as_ref().map(Words::as_str);
        assert_eq!(text, is_read.then_some("## Goal"), "{still:?}");
    }
    assert!(answer.words(Still::Gone, || None).is_none());
    let words = answer.words(Still::Gone, || Some(String::new()));
    let words = words.expect("what the agent said");
    assert!(words.stand(so_far(&events)));
    // The turn ended again before the handoff was written down.
    events.push(ended(8, TURN, finished));
    assert!(!words.stand(so_far(&events)));
    events.push(prompted(9, PROMPT));
    assert!(!words.stand(so_far(&events)));
}

#[test]
fn a_question_that_is_cut_off_and_a_session_that_ends_give_no_answer() {
    let asked = [
        prompted(3, QUESTION),
        reached(4, QUESTION),
        started(4, TURN),
    ];
    let with = |last: &[Event]| so_far(&[&asked[..], last].concat());
    let interrupted = ended(5, TURN, TurnEndCause::Interrupted {});
    assert_eq!(with(slice::from_ref(&interrupted)), SoFar::CutOff);
    assert_eq!(with(&[interrupted.clone(), over(6)]), SoFar::Ended);
    assert_eq!(with(&[interrupted, prompted(6, PROMPT)]), SoFar::Prompted);
    // A turn that ran until the session ended gave no answer, also where it had finished before.
    let finished = ended(5, TURN, TurnEndCause::Finished {});
    for second in [5, 6] {
        let under = ended(second, TURN, TurnEndCause::SessionEnded {});
        assert_eq!(with(&[finished.clone(), under]), SoFar::Waits);
    }
    let under = ended(5, TURN, TurnEndCause::SessionEnded {});
    assert_eq!(with(slice::from_ref(&under)), SoFar::Waits);
    assert_eq!(with(&[under, over(6)]), SoFar::Ended);
}

/// The harness ends a turn with a request that failed, and says both at one time. No words come of it. A request that
/// failed before the end was sent once more, and the agent answered.
#[test]
fn a_turn_that_ends_with_a_request_that_failed_gives_no_answer() {
    let (finished, cut) = (TurnEndCause::Finished {}, TurnEndCause::Interrupted {});
    let asked = [
        prompted(1, PROMPT),
        started(1, OTHER),
        ended(2, OTHER, finished),
        prompted(3, QUESTION),
        reached(4, QUESTION),
        started(4, TURN),
    ];
    let end = || ended(6, TURN, finished);
    for (name, events, expected) in [
        ("at its end", vec![end(), fails(6, TURN)], SoFar::Failed),
        (
            "at its end, the other way round",
            vec![fails(6, TURN), end()],
            SoFar::Failed,
        ),
        ("before its end", vec![fails(5, TURN), end()], answered(6)),
        (
            "more than one",
            vec![fails(6, TURN), fails(5, TURN), end()],
            SoFar::Failed,
        ),
        ("one of before", vec![end(), fails(6, OTHER)], answered(6)),
        (
            "and the session ended",
            vec![end(), fails(6, TURN), over(7)],
            SoFar::Ended,
        ),
        (
            "and somebody stopped it",
            vec![end(), fails(6, TURN), ended(6, TURN, cut)],
            SoFar::CutOff,
        ),
        (
            "and it went on",
            vec![end(), fails(6, TURN), calls(7, TURN)[0].clone()],
            SoFar::Waits,
        ),
        (
            "and it went on to its end",
            vec![end(), fails(6, TURN), ended(9, TURN, finished)],
            answered(9),
        ),
        (
            "and somebody prompted it",
            vec![end(), fails(6, TURN), prompted(7, PROMPT)],
            SoFar::Prompted,
        ),
    ] {
        let events = [&asked[..], &events[..]].concat();
        assert_eq!(so_far(&events), expected, "{name}");
    }
}

/// A prompt that the agent took up at rest begins a turn, and the hook that names it comes later. So that turn is one of
/// before the question, though the log names it behind that, and its end leaves no doubt.
#[test]
fn a_turn_that_began_before_the_question_is_of_before_it_also_where_its_hook_comes_later() {
    const FOURTH: &str = "22222222-4444-4444-8444-444444444444";
    let (finished, cut) = (TurnEndCause::Finished {}, TurnEndCause::Interrupted {});
    let asks = || prompted(3, QUESTION);
    let whole = |second, turn| [started(second, turn), ended(second, turn, finished)];
    let begins_its_own = || {
        vec![
            reached(5, QUESTION),
            started(5, TURN),
            ended(9, TURN, finished),
        ]
    };
    let prompt = || vec![prompted(1, PROMPT), reached(1, PROMPT)];
    for (name, before, behind, expected) in [
        (
            "it ends, and the question begins the next one",
            prompt(),
            [whole(4, OTHER).to_vec(), begins_its_own()].concat(),
            answered(9),
        ),
        (
            "one more turn ran before it",
            [whole(0, FOURTH).to_vec(), prompt()].concat(),
            [whole(4, OTHER).to_vec(), begins_its_own()].concat(),
            answered(9),
        ),
        (
            "it takes the question in",
            prompt(),
            vec![
                started(4, OTHER),
                reached(5, QUESTION),
                ended(9, OTHER, finished),
            ],
            answered(9),
        ),
        (
            "its prompt is taken up behind the question",
            vec![prompted(1, PROMPT)],
            [
                vec![reached(4, PROMPT)],
                whole(4, OTHER).to_vec(),
                begins_its_own(),
            ]
            .concat(),
            answered(9),
        ),
        // One prompt begins one turn. Nothing says what began the second, so the line can have been read late.
        (
            "two of them",
            prompt(),
            [
                whole(4, OTHER).to_vec(),
                whole(4, THIRD).to_vec(),
                begins_its_own(),
            ]
            .concat(),
            SoFar::Waits,
        ),
        (
            "the log named it before, and then one more",
            [prompt(), vec![started(1, OTHER)]].concat(),
            [
                vec![ended(3, OTHER, finished)],
                whole(4, THIRD).to_vec(),
                begins_its_own(),
            ]
            .concat(),
            SoFar::Waits,
        ),
        (
            "no prompt began it",
            [prompt(), whole(1, OTHER).to_vec()].concat(),
            [whole(4, THIRD).to_vec(), begins_its_own()].concat(),
            SoFar::Waits,
        ),
        // A prompt that a turn takes in begins none.
        (
            "a prompt that the turn before took in",
            vec![prompted(1, PROMPT), started(1, OTHER), reached(2, PROMPT)],
            [
                vec![ended(3, OTHER, finished)],
                whole(4, THIRD).to_vec(),
                begins_its_own(),
            ]
            .concat(),
            SoFar::Waits,
        ),
        (
            "the same, as the end of an older turn comes late",
            vec![
                started(0, FOURTH),
                started(1, OTHER),
                ended(0, FOURTH, finished),
                reached(2, PROMPT),
            ],
            [
                vec![ended(3, OTHER, finished)],
                whole(4, THIRD).to_vec(),
                begins_its_own(),
            ]
            .concat(),
            SoFar::Waits,
        ),
        // The turn that is named behind the sign took the question in, whichever prompt began it.
        (
            "somebody cuts off the turn that took both in",
            prompt(),
            vec![
                reached(5, QUESTION),
                started(5, TURN),
                started(8, THIRD),
                ended(9, TURN, cut),
            ],
            SoFar::Prompted,
        ),
    ] {
        let events = [&before[..], &[asks()], &behind[..]].concat();
        assert_eq!(so_far(&events), expected, "{name}");
    }
}

/// Another prompt, another turn and a return to the session each say that it is at work again, also after
/// the answer. A worker within the session says nothing of it.
#[test]
fn a_session_that_is_prompted_again_is_at_work() {
    let asked = [
        prompted(3, QUESTION),
        reached(4, QUESTION),
        started(4, TURN),
        ended(5, TURN, TurnEndCause::Finished {}),
    ];
    let with = |last: Event| so_far(&[&asked[..], &[last]].concat());
    assert_eq!(with(prompted(6, PROMPT)), SoFar::Prompted);
    assert_eq!(with(started(6, OTHER)), SoFar::Prompted);
    assert_eq!(with(resumed(6, Source::Hook)), SoFar::Prompted);
    // The start of its turn was lost. What came late says nothing.
    let finished = TurnEndCause::Finished {};
    assert_eq!(with(ended(6, OTHER, finished)), SoFar::Prompted);
    assert_eq!(with(ended(2, OTHER, finished)), answered(5));
    for (second, turn, expected) in [
        (6, OTHER, SoFar::Prompted),
        (2, OTHER, answered(5)),
        // The agent was sent on behind the end of its answer, so that answer is none.
        (6, TURN, SoFar::Waits),
    ] {
        for work in calls(second, turn) {
            assert_eq!(with(work.clone()), expected, "{work:#?}");
        }
    }
    // Any word on another turn says that this turn was.
    assert_eq!(with(names_a_skill(6, OTHER)), SoFar::Prompted);
    assert_eq!(with(names_a_skill(2, OTHER)), answered(5));
    let worker = Event::new(EventFields {
        agent: Some(agent(4)),
        ..(*started(6, OTHER)).clone()
    });
    assert_eq!(with(worker.expect("an event")), answered(5));
}

/// A turn that was over before the answer takes nothing back, wherever its hooks stand: one comes late, and a better
/// source of an event gives it a new place. What Hive writes itself goes by its place, also where the clock was set back.
#[test]
fn what_comes_late_from_before_the_question_does_not_take_the_answer_back() {
    let finished = TurnEndCause::Finished {};
    let answered = answered(9);
    let log = [
        prompted(1, PROMPT),
        started(1, OTHER),
        ended(2, OTHER, finished),
        prompted(5, QUESTION),
        reached(6, QUESTION),
        started(6, TURN),
        ended(9, TURN, finished),
    ];
    assert_eq!(so_far(&log), answered);
    let lost = EndCause::Lost {};
    for (name, event, expected) in [
        ("the start before", started(1, OTHER), answered),
        // By a source whose clock is another one.
        ("the same, and later", started(7, OTHER), answered),
        ("one that the log never had", started(4, THIRD), answered),
        ("one behind the question", started(8, THIRD), answered),
        ("one at the end", started(9, THIRD), SoFar::Prompted),
        ("one of after it", started(10, THIRD), SoFar::Prompted),
        ("a prompt", prompted(10, PROMPT), SoFar::Prompted),
        ("a prompt, set back", prompted(4, PROMPT), SoFar::Prompted),
        ("a return before", resumed(4, Source::Hook), answered),
        ("a return", resumed(5, Source::Hook), SoFar::Prompted),
        (
            "a return by Hive, set back",
            resumed(4, Source::Hive),
            SoFar::Prompted,
        ),
    ] {
        assert_eq!(so_far(&[&log[..], &[event]].concat()), expected, "{name}");
    }
    // A turn that the person typed is known by its events alone, whatever time a better source gives its start.
    let typed = [ended(2, THIRD, finished)];
    let events = [&typed[..], &log[..], &[started(7, THIRD)]].concat();
    assert_eq!(so_far(&events), answered);
    // An end of the session before, which came late, and one that Hive wrote.
    let asked = &log[..4];
    let with = |event: Event| so_far(&[asked, &[event]].concat());
    assert_eq!(with(over(4)), SoFar::Waits);
    assert_eq!(with(over(5)), SoFar::Ended);
    assert_eq!(with(over_by(4, lost)), SoFar::Ended);
}

/// The turn of the question can end twice, where a hook of the person's sends the agent on, and so can the session. The
/// later one counts, whichever the log has first, but for an interrupt, which is the last word on its turn, and for an
/// end to rotate: the work goes on in another session.
#[test]
fn of_two_ends_the_later_by_its_time_counts() {
    let asked = [prompted(3, QUESTION), reached(4, QUESTION)];
    let (finished, cut) = (TurnEndCause::Finished {}, TurnEndCause::Interrupted {});
    let (closed, crashed) = (EndCause::Closed {}, EndCause::Crashed {});
    let rotated = EndCause::Rotated {};
    for back in [false, true] {
        let heard = |mut ends: [Event; 2]| {
            if back {
                ends.reverse();
            }
            listened(&[&asked[..], &ends[..]].concat())
        };
        for (one, other, expected) in [
            ((9, finished), (12, finished), answered(12)),
            ((9, finished), (12, cut), SoFar::CutOff),
            // The clock was set back in between.
            ((9, cut), (12, finished), SoFar::CutOff),
            ((9, cut), (9, finished), SoFar::CutOff),
        ] {
            let ends = [one, other].map(|(second, cause)| ended(second, TURN, cause));
            assert_eq!(heard(ends).so_far(), expected, "{back}");
        }
        for (one, other, expected) in [
            ((9, closed), (12, crashed), crashed),
            ((9, crashed), (12, closed), closed),
            ((9, rotated), (12, closed), rotated),
            ((9, closed), (12, rotated), rotated),
        ] {
            let ends = [one, other].map(|(second, cause)| over_by(second, cause));
            assert_eq!(heard(ends).ended(), Some(expected), "{back}");
        }
    }
}

/// A question to a session at rest begins a turn, which the harness names itself. The hook of that turn and the sign of the
/// stream are told beside each other, so the log can have either first.
#[test]
fn the_turn_of_the_question_can_be_told_before_the_sign_that_it_arrived() {
    let finished = TurnEndCause::Finished {};
    let signs = [reached(4, QUESTION), started(4, TURN)];
    for (first, second) in [(0, 1), (1, 0)] {
        let mut log = vec![
            prompted(1, PROMPT),
            reached(1, PROMPT),
            started(1, OTHER),
            ended(2, OTHER, finished),
            prompted(3, QUESTION),
            signs[first].clone(),
            signs[second].clone(),
        ];
        assert_eq!(so_far(&log), SoFar::Waits, "the agent writes");
        log.extend([
            request(8, Source::TranscriptImport),
            ended(9, TURN, finished),
        ]);
        assert_eq!(so_far(&log), answered(9));
        log.push(started(12, THIRD));
        assert_eq!(so_far(&log), SoFar::Prompted);
    }
}

/// A question that comes while a turn runs begins none: that turn takes it in, and its end is the end of the answer.
#[test]
fn a_turn_that_runs_takes_the_question_in_and_answers_it() {
    let finished = TurnEndCause::Finished {};
    let mut log = vec![
        prompted(1, PROMPT),
        reached(1, PROMPT),
        started(1, OTHER),
        prompted(3, QUESTION),
    ];
    log.extend(calls(4, OTHER));
    assert_eq!(so_far(&log), SoFar::Waits, "it waits in the harness");
    // The turn ended before the question reached the agent, so the question has a turn of its own.
    let mut own = log.clone();
    own.push(ended(5, OTHER, finished));
    assert_eq!(so_far(&own), SoFar::Waits, "the end of the turn before");
    own.extend([
        reached(6, QUESTION),
        started(6, TURN),
        ended(9, TURN, finished),
    ]);
    assert_eq!(so_far(&own), answered(9));
    // It reached the agent within the turn.
    log.push(reached(5, QUESTION));
    assert_eq!(so_far(&log), SoFar::Waits, "the agent writes");
    log.push(ended(9, OTHER, finished));
    assert_eq!(so_far(&log), answered(9));
}

/// No id says which turn answers the question: the harness names each turn itself. It is the one that took the question
/// in, also where that ran before it, and where the log has the word of it behind the end.
#[test]
fn the_turn_that_takes_the_question_in_answers_it() {
    let (finished, cut) = (TurnEndCause::Finished {}, TurnEndCause::Interrupted {});
    let before = [prompted(1, PROMPT), started(1, OTHER)];
    let of_a_worker = |event: Event| {
        let mut fields = event.into_fields();
        fields.agent = Some(agent(4));
        Event::new(fields).expect("an event")
    };
    let asks = prompted(3, QUESTION);
    let takes = reached(5, QUESTION);
    for (name, events, expected) in [
        (
            "the turn that runs",
            vec![asks.clone(), takes.clone(), ended(9, OTHER, finished)],
            answered(9),
        ),
        (
            "somebody stops it",
            vec![asks.clone(), takes.clone(), ended(9, OTHER, cut)],
            SoFar::CutOff,
        ),
        (
            "one more behind it",
            vec![
                asks.clone(),
                takes.clone(),
                ended(9, OTHER, finished),
                started(10, TURN),
            ],
            SoFar::Prompted,
        ),
        (
            "one more behind it, of which the log has the end first",
            vec![
                asks.clone(),
                takes.clone(),
                started(7, TURN),
                ended(9, TURN, finished),
                ended(6, OTHER, finished),
            ],
            SoFar::Prompted,
        ),
        (
            "one more that began before its end",
            vec![
                asks.clone(),
                takes.clone(),
                started(5, TURN),
                started(6, THIRD),
                ended(9, TURN, finished),
                names_a_skill(10, THIRD),
            ],
            SoFar::Prompted,
        ),
        (
            "one more that cut it off",
            vec![
                asks.clone(),
                takes.clone(),
                started(5, TURN),
                started(8, THIRD),
                ended(9, TURN, cut),
            ],
            SoFar::Prompted,
        ),
        (
            "one that was stopped as another that ran before it came late",
            vec![
                asks.clone(),
                takes.clone(),
                started(6, TURN),
                started(5, THIRD),
                ended(9, TURN, cut),
            ],
            SoFar::CutOff,
        ),
        // It did more than one thing in that turn, and the last one behind the end.
        (
            "work before and behind its end",
            vec![
                asks.clone(),
                takes.clone(),
                request(6, Source::TranscriptImport),
                calls(6, OTHER)[0].clone(),
                ended(9, OTHER, finished),
                calls(11, OTHER)[0].clone(),
            ],
            SoFar::Waits,
        ),
        // The harness tells of the turn that cut another one off first, and only then of that stop.
        (
            "the stop of the turn that it cut off",
            vec![
                asks.clone(),
                started(5, TURN),
                takes.clone(),
                ended(6, OTHER, cut),
                ended(9, TURN, finished),
            ],
            answered(9),
        ),
        // A prompt of the person's began a turn between the question and the sign that it was taken up.
        (
            "a turn of the person that takes it in",
            vec![
                asks.clone(),
                started(4, TURN),
                takes.clone(),
                ended(9, TURN, finished),
            ],
            answered(9),
        ),
        (
            "a turn of the person that was over before",
            vec![
                asks.clone(),
                started(4, THIRD),
                ended(4, THIRD, finished),
                takes.clone(),
                started(5, TURN),
                ended(9, TURN, finished),
            ],
            SoFar::Waits,
        ),
        // No agent answers within the millisecond, so it ran before, or the sign was read late.
        (
            "a turn that was over at the very time of the sign",
            vec![
                asks.clone(),
                started(4, THIRD),
                ended(5, THIRD, finished),
                takes.clone(),
                started(5, TURN),
                ended(9, TURN, finished),
            ],
            SoFar::Waits,
        ),
        // Of two ends at one time the log has that of the turn that ran first, and the other turn is one behind it.
        (
            "the end of one more at the very time of its end",
            vec![
                asks.clone(),
                takes.clone(),
                ended(9, OTHER, finished),
                started(9, TURN),
                ended(9, TURN, finished),
            ],
            SoFar::Prompted,
        ),
        (
            "a turn of the person, and no sign",
            vec![asks.clone(), started(4, TURN), ended(9, TURN, finished)],
            SoFar::Waits,
        ),
        // The clock was set back between the question and that sign.
        (
            "a clock that was set back before it was taken up",
            vec![
                asks.clone(),
                reached(1, QUESTION),
                started(1, TURN),
                ended(2, TURN, finished),
            ],
            answered(2),
        ),
        (
            "such a clock, and an end of the turn before that comes late",
            vec![
                asks.clone(),
                reached(1, QUESTION),
                started(1, TURN),
                ended(2, OTHER, finished),
                ended(4, TURN, finished),
            ],
            answered(4),
        ),
        // That turn ended as the question was taken up, so another one answers it.
        (
            "a turn that is over",
            vec![asks.clone(), ended(5, OTHER, finished), takes.clone()],
            SoFar::Waits,
        ),
        (
            "the one behind it",
            vec![
                asks.clone(),
                ended(5, OTHER, finished),
                takes.clone(),
                started(5, TURN),
                ended(9, TURN, finished),
            ],
            answered(9),
        ),
        (
            "a turn that was stopped, and the one behind it",
            vec![
                asks.clone(),
                ended(4, OTHER, cut),
                takes.clone(),
                started(5, TURN),
                ended(9, TURN, finished),
            ],
            answered(9),
        ),
        (
            "a worker ends first",
            vec![
                asks.clone(),
                takes.clone(),
                of_a_worker(ended(7, OTHER, finished)),
            ],
            SoFar::Waits,
        ),
        // Nothing says that the agent took it up, whatever turns end.
        (
            "never taken up",
            vec![
                asks.clone(),
                ended(5, OTHER, finished),
                started(6, TURN),
                ended(9, TURN, finished),
            ],
            SoFar::Waits,
        ),
        (
            "another prompt was",
            vec![asks.clone(), reached(5, PROMPT), ended(9, OTHER, finished)],
            SoFar::Waits,
        ),
        // The log has that word behind the end, with the time that it was true at.
        (
            "the word comes late",
            vec![
                asks.clone(),
                started(5, TURN),
                ended(9, TURN, finished),
                takes.clone(),
            ],
            answered(9),
        ),
        // Hive read the line only after the turn, as where the daemon did not run: which turn answered is not plain.
        (
            "the word was read late",
            vec![
                asks.clone(),
                ended(5, TURN, finished),
                reached(7, QUESTION),
                ended(9, THIRD, finished),
            ],
            SoFar::Waits,
        ),
        (
            "an end of before the question comes late",
            vec![
                asks.clone(),
                takes.clone(),
                ended(2, THIRD, finished),
                ended(9, OTHER, finished),
            ],
            answered(9),
        ),
        (
            "the clock was set back as the turn ran",
            vec![
                asks,
                takes,
                ended(4, OTHER, finished),
                ended(9, TURN, finished),
            ],
            SoFar::Waits,
        ),
    ] {
        let events = [&before[..], &events].concat();
        assert_eq!(so_far(&events), expected, "{name}");
        // Where nothing answers it the end of the session is what is left.
        if expected == SoFar::Waits {
            let over = [&events[..], &[over(12)]].concat();
            assert_eq!(so_far(&over), SoFar::Ended, "{name}");
        }
    }
}
