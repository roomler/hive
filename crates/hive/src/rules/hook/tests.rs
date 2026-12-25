use std::sync::Arc;

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_rules::contract::{
    Answered, Can, Rule, Runner, SanitizerRules, Subject, Through, Unreachable, Verdict,
};
use hive_rules::list::Ordered;
use hive_rules::list::defined::{Act, Defined, Definition, When};
use serde_json::value::RawValue;

use super::*;
use crate::daemon::stamp::{SEED_BYTES, StampClock};
use crate::rules::ids::RuleEntropy;
use crate::rules::making::tests::name;

/// The bound of an ask in the tests: long enough for a cold thread of the asker on a loaded
/// machine. A rule of the tests that panics answers at once, and none hangs.
const WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{error:?}"))
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// The ids of the envelope of the tests, the same in each.
struct Envelope {
    node: NodeId,
    run: RunId,
    agent: AgentId,
    session: SessionId,
    turn: TurnId,
}

fn envelope() -> Envelope {
    let clock = SimulatedClock::new(at(1_000));
    let entropy = SeededEntropy::new(28);
    let made = || draw(&clock, &entropy).unwrap_or_else(|_| panic!("seeded entropy draws"));
    Envelope {
        node: made().id(NodeId::new),
        run: made().id(RunId::new),
        agent: made().id(AgentId::new),
        session: made().id(SessionId::new),
        turn: made().id(TurnId::new),
    }
}

/// The ask of the call of `Bash` in the session of the tests, under its run and its agent, where the harness lets an answer
/// refuse, hold, rewrite and add context.
fn ask_of_a_call(envelope: &Envelope) -> Ask {
    let input = RawValue::from_string(r#"{"command":"git push --force"}"#.to_owned())
        .unwrap_or_else(|error| panic!("{error}"));
    let mut ask = Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at(2_000),
        envelope.node,
        Subject::ToolCall {
            tool: external("Bash"),
            class: None,
            input,
        },
    );
    ask.run = Some(envelope.run);
    ask.agent = Some(envelope.agent);
    ask.session = Some(envelope.session);
    ask.turn = Some(envelope.turn);
    ask.can = Can::new(true, true, true, true);
    ask
}

/// A rule of the file on the call of a tool.
fn defined(rule: &str, act: Act, unreachable: Unreachable) -> Arc<dyn Rule> {
    Arc::new(
        Defined::new(Definition {
            name: name(rule),
            at: vec![Point::ToolAboutToRun],
            when: When::default(),
            act,
            unreachable,
            reports: false,
        })
        .unwrap_or_else(|error| panic!("{rule}: {error:?}")),
    )
}

/// A rule built in that panics when it is asked.
struct Panics(RuleName, Vec<Point>);

impl Rule for Panics {
    fn name(&self) -> &RuleName {
        &self.0
    }
    fn points(&self) -> &[Point] {
        &self.1
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        panic!("a rule of the test panics");
    }
}

fn asker_of(built_in: Vec<Arc<dyn Rule>>, file: Vec<Arc<dyn Rule>>) -> Asker {
    let list = Ordered::of(SanitizerRules::of_this_build(), built_in, file)
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    Asker::start(list).unwrap_or_else(|error| panic!("the asker starts: {error}"))
}

/// The events of the tests' input: the call of `Bash` that the adapter observed, with the id
/// derived from its key, as the adapter gives it.
fn observed(envelope: &Envelope) -> Vec<Event> {
    observed_of(
        envelope,
        Data::ToolCalled(hive_core::event::tool::Called {
            harness_id: Some(external("toolu_01")),
            tool: external("Bash"),
            class: None,
        }),
    )
}

/// The event `data` that the adapter observed in the session of the tests, with the id derived
/// from its key.
fn observed_of(envelope: &Envelope, data: Data) -> Vec<Event> {
    let clock = SimulatedClock::new(at(2_000));
    let entropy = SeededEntropy::new(9);
    let mut fields = EventFields {
        id: draw(&clock, &entropy)
            .unwrap_or_else(|_| panic!("seeded entropy draws"))
            .id(EventId::new),
        at: at(2_000),
        node: envelope.node,
        source: Source::Hook,
        run: Some(envelope.run),
        agent: Some(envelope.agent),
        session: Some(envelope.session),
        turn: Some(envelope.turn),
        actor: None,
        data,
    };
    let key = fields
        .key()
        .unwrap_or_else(|| panic!("a call of a tool is keyed by the harness's id of it"));
    fields.id = EventId::derived(&key);
    vec![Event::new(fields).unwrap_or_else(|error| panic!("{error}"))]
}

fn decided_data(event: &Event) -> &rule::Decided {
    match &event.data {
        Data::RuleDecided(decided) => decided,
        other => panic!("not a decision: {other:?}"),
    }
}

#[test]
fn an_answered_ask_gives_one_decision_for_each_rule_that_matched_in_order() {
    let envelope = envelope();
    let asker = asker_of(
        Vec::new(),
        vec![
            defined(
                "see-the-page",
                Act::AddContext {
                    text: "see the page".to_owned(),
                },
                Unreachable::Open,
            ),
            defined(
                "no-force-push",
                Act::Deny {
                    reason: "not here".to_owned(),
                },
                Unreachable::Closed,
            ),
        ],
    );
    let clock = SimulatedClock::new(at(5_000));
    let decided = decide(&asker, ask_of_a_call(&envelope), WITHIN, &clock);
    let Asked::Answered(answer) = &decided.asked else {
        panic!("the list answers: {:?}", decided.asked);
    };
    assert_eq!(
        decided.decisions,
        record::decisions(Point::ToolAboutToRun, answer)
    );
    assert_eq!(
        decided
            .decisions
            .iter()
            .map(|decision| decision.rule.as_str())
            .collect::<Vec<_>>(),
        answer
            .matched
            .iter()
            .map(|matched| matched.rule.as_str())
            .collect::<Vec<_>>(),
        "one decision for each rule that matched, in the order of the list"
    );
    assert!(
        decided
            .decisions
            .iter()
            .any(|decision| decision.rule == name("no-force-push")
                && decision.asked == record::Asked::Deny
                && decision.outcome == Outcome::Applied),
        "the refusal is decided: {:?}",
        decided.decisions
    );
    assert_eq!((decided.started, decided.ended), (at(5_000), at(5_000)));
    assert_eq!(decided.took(), Duration::ZERO);
}

#[test]
fn an_unreached_ask_records_the_rule_that_closed_its_point_and_an_open_point_records_nothing() {
    let envelope = envelope();
    let closed = asker_of(
        vec![Arc::new(Panics(
            name("panics"),
            vec![Point::ToolAboutToRun],
        ))],
        vec![defined(
            "no-force-push",
            Act::Deny {
                reason: "not here".to_owned(),
            },
            Unreachable::Closed,
        )],
    );
    let clock = SimulatedClock::new(at(5_000));
    let decided = decide(&closed, ask_of_a_call(&envelope), WITHIN, &clock);
    assert!(
        matches!(
            decided.asked,
            Asked::Unreached {
                why: Unreached::Panicked,
                ..
            }
        ),
        "{:?}",
        decided.asked
    );
    assert_eq!(
        decided.decisions,
        vec![record::unreached(
            Point::ToolAboutToRun,
            name("no-force-push")
        )],
        "the rule that closed the point is recorded as unreached, though no rule matched"
    );

    let open = asker_of(
        vec![Arc::new(Panics(
            name("panics"),
            vec![Point::ToolAboutToRun],
        ))],
        vec![defined(
            "see-the-page",
            Act::AddContext {
                text: "see the page".to_owned(),
            },
            Unreachable::Open,
        )],
    );
    let decided = decide(&open, ask_of_a_call(&envelope), WITHIN, &clock);
    assert!(matches!(decided.asked, Asked::Unreached { .. }));
    assert_eq!(
        decided.decisions,
        Vec::new(),
        "a point that goes on records nothing"
    );
}

#[test]
fn a_refused_call_is_recorded_with_its_rule_and_joins_its_end() {
    let envelope = envelope();
    let asker = asker_of(
        Vec::new(),
        vec![defined(
            "no-force-push",
            Act::Deny {
                reason: "a reason that the record never holds".to_owned(),
            },
            Unreachable::Closed,
        )],
    );
    let clock = SimulatedClock::new(at(5_000));
    let mut decided = decide(&asker, ask_of_a_call(&envelope), WITHIN, &clock);
    decided.ended = at(5_003);
    let stamp = StampClock(at(2_000));
    let events = events(
        &decided,
        &observed(&envelope),
        &stamp,
        &RuleEntropy::of([3; SEED_BYTES]),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(
        decided_data(event),
        &rule::Decided::by_the_daemon(
            name("no-force-push"),
            None,
            points::stored(Point::ToolAboutToRun),
            Some(rule::Call {
                harness_id: Some(external("toolu_01")),
                tool: external("Bash"),
            }),
            rule::Asked::Deny,
            rule::Done::Applied,
            Duration::from_millis(3).unwrap_or_else(|error| panic!("{error:?}")),
        )
    );
    assert_eq!(
        (
            event.at,
            event.node,
            event.source.clone(),
            event.run,
            event.agent,
            event.session,
            event.turn,
            event.actor.as_ref()
        ),
        (
            at(2_000),
            envelope.node,
            Source::Hive,
            Some(envelope.run),
            Some(envelope.agent),
            Some(envelope.session),
            Some(envelope.turn),
            None
        ),
        "the decision stands in the envelope of the ask, at the time of the stamp"
    );
    let text = serde_json::to_string(event).unwrap_or_else(|error| panic!("{error}"));
    for said in ["a reason that the record never holds", "git push"] {
        assert!(!text.contains(said), "the record holds no {said:?}: {text}");
    }

    let mut prompt = decided.ask.clone();
    prompt.point = Point::PromptSubmitted;
    let at_the_prompt = Decided {
        ask: prompt,
        decisions: vec![record::unreached(
            Point::PromptSubmitted,
            name("no-force-push"),
        )],
        ..decided.clone()
    };
    let events = events_of(&at_the_prompt, &observed(&envelope));
    assert_eq!(
        decided_data(&events[0]).call,
        None,
        "a point that is no call names no call"
    );

    let mut result = decided.ask.clone();
    result.point = Point::ToolResultBack;
    let at_the_result = Decided {
        ask: result,
        decisions: vec![record::unreached(
            Point::ToolResultBack,
            name("no-force-push"),
        )],
        ..decided.clone()
    };
    let finished = observed_of(
        &envelope,
        Data::ToolFinished(hive_core::event::tool::Finished {
            harness_id: Some(external("toolu_02")),
            tool: external("Read"),
            outcome: hive_core::event::tool::ToolOutcome::Ok,
        }),
    );
    let events = events_of(&at_the_result, &finished);
    assert_eq!(
        decided_data(&events[0]).call,
        Some(rule::Call {
            harness_id: Some(external("toolu_02")),
            tool: external("Read"),
        }),
        "a decision on the result of a call joins the call by its observed end"
    );
}

fn events_of(decided: &Decided, observed: &[Event]) -> Vec<Event> {
    events(
        decided,
        observed,
        &StampClock(at(2_000)),
        &RuleEntropy::of([3; SEED_BYTES]),
    )
    .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn the_decisions_of_an_input_observed_again_keep_their_ids() {
    let envelope = envelope();
    let asker = asker_of(
        Vec::new(),
        vec![
            defined(
                "see-the-page",
                Act::AddContext {
                    text: "see the page".to_owned(),
                },
                Unreachable::Open,
            ),
            defined(
                "no-force-push",
                Act::Deny {
                    reason: "not here".to_owned(),
                },
                Unreachable::Closed,
            ),
        ],
    );
    let clock = SimulatedClock::new(at(5_000));
    let ids = |seed: [u8; SEED_BYTES]| -> Vec<EventId> {
        let decided = decide(&asker, ask_of_a_call(&envelope), WITHIN, &clock);
        events(
            &decided,
            &observed(&envelope),
            &StampClock(at(2_000)),
            &RuleEntropy::of(seed),
        )
        .unwrap_or_else(|error| panic!("{error}"))
        .iter()
        .map(|event| event.id)
        .collect()
    };
    let first = ids([1; SEED_BYTES]);
    assert!(first.len() >= 2, "{first:?}");
    assert_eq!(first, ids([1; SEED_BYTES]), "observed again, the same ids");
    assert_ne!(first, ids([2; SEED_BYTES]), "another hook, other ids");
    let unique: std::collections::BTreeSet<_> = first.iter().collect();
    assert_eq!(unique.len(), first.len(), "no two decisions share an id");
}

#[test]
fn a_rule_that_only_matches_elsewhere_changes_no_decision() {
    let envelope = envelope();
    let refusing = || {
        defined(
            "no-force-push",
            Act::Deny {
                reason: "not here".to_owned(),
            },
            Unreachable::Closed,
        )
    };
    let elsewhere: Arc<dyn Rule> = Arc::new(
        Defined::new(Definition {
            name: name("prompts-only"),
            at: vec![Point::PromptSubmitted],
            when: When::default(),
            act: Act::Deny {
                reason: "no".to_owned(),
            },
            unreachable: Unreachable::Closed,
            reports: false,
        })
        .unwrap_or_else(|error| panic!("{error:?}")),
    );
    let clock = SimulatedClock::new(at(5_000));
    let alone = decide(
        &asker_of(Vec::new(), vec![refusing()]),
        ask_of_a_call(&envelope),
        WITHIN,
        &clock,
    );
    let beside = decide(
        &asker_of(Vec::new(), vec![elsewhere, refusing()]),
        ask_of_a_call(&envelope),
        WITHIN,
        &clock,
    );
    assert_eq!(alone.decisions, beside.decisions);
    assert_eq!(alone.asked, beside.asked);
}

/// A rule built in on the call of a tool that fails closed and answers only when it is let go, or
/// at [`WITHIN`]: then it lets the call go on.
struct Waits {
    name: RuleName,
    go: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Rule for Waits {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Closed
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        let go = self
            .go
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Let go or not, the rule lets the call go on: past the bound, only the fallback refuses.
        let _ = go.recv_timeout(WITHIN);
        None
    }
}

#[test]
fn an_ask_past_its_bound_is_unreached_and_refused_by_the_rule_that_closes_its_point() {
    let envelope = envelope();
    let (release, go) = std::sync::mpsc::channel();
    let asker = asker_of(
        vec![Arc::new(Waits {
            name: name("waits"),
            go: std::sync::Mutex::new(go),
        })],
        Vec::new(),
    );
    let clock = SimulatedClock::new(at(5_000));
    let decided = decide(
        &asker,
        ask_of_a_call(&envelope),
        std::time::Duration::from_millis(1),
        &clock,
    );
    // The rule is let go before any assertion, so a failing one leaves no thread waiting.
    let _ = release.send(());
    let Asked::Unreached {
        why: Unreached::TooLong,
        answer,
    } = &decided.asked
    else {
        panic!("past its bound, the ask is unreached: {:?}", decided.asked);
    };
    assert!(
        matches!(&answer.go, Go::Refused { by, .. } if *by == name("waits")),
        "past its bound, the point is refused by the rule that closes it, never let go on: {:?}",
        answer.go
    );
    assert_eq!(
        decided.decisions,
        vec![record::unreached(Point::ToolAboutToRun, name("waits"))]
    );
}

/// Where the frame names the rule of the sanitizer that searches the text of its point, the shim held the prompt or
/// gave words in the place of the result, and the decision says so. Any other rule at these points says no hold.
#[test]
fn the_shim_that_held_a_text_back_is_recorded_as_the_rule_that_searches_it() {
    let envelope = envelope();
    let waited = Duration::from_millis(1_000).unwrap_or_else(|error| panic!("{error:?}"));
    let held = Some(record::Asked::Hold);
    let rewritten = Some(record::Asked::Rewrite);
    for (point, rule, asked) in [
        (Point::PromptSubmitted, PROMPT, held),
        (Point::ToolResultBack, RESULT, rewritten),
        (Point::PromptSubmitted, RESULT, None),
        (Point::ToolResultBack, PROMPT, None),
        (Point::ToolAboutToRun, PROMPT, None),
        (Point::PromptSubmitted, "no-force-push", None),
    ] {
        let mut ask = ask_of_a_call(&envelope);
        ask.point = point;
        ask.can = Can::new(true, true, true, true);
        let shim = by_the_shim(ask, name(rule), waited);
        assert_eq!((shim.took(), shim.by), (waited, Some(rule::By::Shim)));
        let of_the_rule = |asked: record::Asked| Decision {
            asked,
            ..record::unreached(point, name(rule))
        };
        match asked {
            Some(asked) => assert_eq!(shim.decisions, [of_the_rule(asked)], "{rule}"),
            None => {
                let holds = |decision: &Decision| Some(decision.asked) == held;
                assert!(!shim.decisions.iter().any(holds), "{rule}: {shim:?}");
                let puts_back = |decision: &Decision| Some(decision.asked) == rewritten;
                assert!(!shim.decisions.iter().any(puts_back), "{rule}: {shim:?}");
            }
        }
    }
}

/// What the shim decided where no daemon answered is recorded as the unreached decision of the
/// rule that closed the point, on the call that the input names. Its answer is the refusal that
/// the asker gives for a list that it cannot reach. Its id is drawn apart from those of the
/// decisions of a daemon that answered the same hook too late, and is the same at each drain.
#[test]
fn the_decision_of_the_shim_is_recorded_as_unreached_with_an_id_of_its_own() {
    let envelope = envelope();
    let ask = ask_of_a_call(&envelope);
    let closes = defined(
        "no-force-push",
        Act::Deny {
            reason: "a force push is not made from a session".to_owned(),
        },
        Unreachable::Closed,
    );
    let asker = asker_of(
        vec![Arc::new(Panics(
            name("panics"),
            vec![Point::ToolAboutToRun],
        ))],
        vec![closes],
    );
    let clock = SimulatedClock::new(at(2_000));
    let late = decide(&asker, ask.clone(), WITHIN, &clock);
    let waited = Duration::from_millis(250).unwrap_or_else(|error| panic!("{error:?}"));
    let shim = by_the_shim(ask, name("no-force-push"), waited);
    assert_eq!(shim.asked.answer(), late.asked.answer(), "the same refusal");
    assert_eq!(shim.decisions, late.decisions, "the rule that closed it");
    assert_eq!(shim.took(), waited, "the wait of the shim");
    let seed = [3; SEED_BYTES];
    let drained = || {
        events(
            &shim,
            &observed(&envelope),
            &StampClock(at(2_000)),
            &RuleEntropy::of_the_shim(seed),
        )
        .unwrap_or_else(|error| panic!("the decision makes an event: {error}"))
    };
    let made = drained();
    let [event] = &made[..] else {
        panic!("one decision: {made:?}");
    };
    let data = decided_data(event);
    assert_eq!(data.rule, name("no-force-push"));
    assert_eq!(
        (data.asked, data.done),
        (rule::Asked::Deny, rule::Done::Unreached)
    );
    assert_eq!((data.took, data.by), (waited, Some(rule::By::Shim)));
    assert!(data.call.is_some(), "the call is named");
    assert_eq!(made, drained(), "the same event at each drain");
    let of_the_daemon = events_of(&late, &observed(&envelope));
    assert_eq!(decided_data(&of_the_daemon[0]).by, None);
    assert_ne!(
        event.id, of_the_daemon[0].id,
        "a daemon that answered too late has an id of its own"
    );
}

/// Where the harness lets an answer refuse nothing at the point, the shim lets it go on although a
/// rule closes the point, and its decision is none, as the daemon records none for a list that it
/// cannot reach there: the log says no refusal that the harness never read.
#[test]
fn the_shim_decides_nothing_at_a_point_that_cannot_refuse() {
    let mut ask = ask_of_a_call(&envelope());
    ask.can = Can::new(false, false, true, true);
    let closes = defined(
        "no-force-push",
        Act::Deny {
            reason: "not here".to_owned(),
        },
        Unreachable::Closed,
    );
    let asker = asker_of(
        vec![Arc::new(Panics(
            name("panics"),
            vec![Point::ToolAboutToRun],
        ))],
        vec![closes],
    );
    let clock = SimulatedClock::new(at(2_000));
    let daemon = decide(&asker, ask.clone(), WITHIN, &clock);
    let shim = by_the_shim(ask, name("no-force-push"), Duration::ZERO);
    for (who, decided) in [("daemon", &daemon), ("shim", &shim)] {
        assert_eq!(decided.asked.answer().go, Go::On, "{who}");
        assert_eq!(decided.decisions, [], "{who}");
    }
}
