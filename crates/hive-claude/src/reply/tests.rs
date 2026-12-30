use std::sync::Arc;

use hive_adapter::{Adapter as _, Cx, Input, Known, Tree};
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::name::RuleName;
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_rules::contract::{
    Action, Answered, Ask, Done, Rule, RuleList as _, Runner, SanitizerRules, Subject, Unreachable,
    Verdict,
};
use hive_rules::guard::unread;
use hive_rules::list::Ordered;
use serde_json::value::{RawValue, to_raw_value};

use super::*;
use crate::adapter::{ClaudeCode, declaration};
use crate::hooks::point::HookPoint;

/// The token of a tested version of Claude Code.
fn token() -> Tested {
    let version = crate::versions::reported(Some(crate::versions::TESTED[0].0)).expect("a version");
    declaration().tested(&version).expect("a tested version")
}

fn rule() -> RuleName {
    "an-invented-rule".parse().expect("a name of a rule")
}

fn refused(reason: &str) -> Answer {
    Answer {
        go: Go::Refused {
            by: rule(),
            reason: reason.to_owned(),
        },
        ..Answer::go_on()
    }
}

fn held(reason: &str) -> Answer {
    Answer {
        go: Go::Held {
            by: rule(),
            reason: reason.to_owned(),
            item: None,
        },
        ..Answer::go_on()
    }
}

fn context(texts: &[&str]) -> Answer {
    Answer {
        context: texts.iter().map(|text| (*text).to_owned()).collect(),
        ..Answer::go_on()
    }
}

fn rewritten(raw: &str, texts: &[&str]) -> Answer {
    Answer {
        rewritten: Some(RawValue::from_string(raw.to_owned()).expect("raw JSON")),
        ..context(texts)
    }
}

/// Every answer of the tests at every point: each way to go, with a rewrite and context and
/// without.
fn answers() -> Vec<Answer> {
    let mut answers = Vec::new();
    for go in [refused("a reason"), held("a reason"), Answer::go_on()] {
        for (rewrite, texts) in [
            (None, Vec::new()),
            (Some(r#"{"command":"ls"}"#), vec!["one"]),
            (Some(r#""a text""#), vec!["one", "two"]),
        ] {
            answers.push(Answer {
                rewritten: rewrite
                    .map(|raw| RawValue::from_string(raw.to_owned()).expect("raw JSON")),
                context: texts.iter().map(|text| (*text).to_owned()).collect(),
                ..go.clone()
            });
        }
    }
    answers
}

/// Every point of a rule.
fn every_point() -> Vec<Point> {
    vec![
        Point::PromptSubmitted,
        Point::ToolAboutToRun,
        Point::ToolResultBack,
        Point::PermissionRequested,
        Point::WorkerAboutToStart,
        Point::WorkerStopped,
        Point::Idle,
        Point::Compacting,
        Point::SessionAboutToRotate,
        Point::SessionAboutToClose,
        Point::AgentSaysDone,
        Point::RunAboutToStart,
        Point::RunEnded,
    ]
}

/// The golden reply of `name`, under `crates/hive-claude/fixtures/replies/`, without its last line
/// end.
fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/replies")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|why| panic!("the golden reply {} reads: {why}", path.display()))
        .trim_end_matches('\n')
        .to_owned()
}

#[test]
fn each_point_replies_in_the_form_of_its_hook() {
    let cases = [
        (
            "prompt-refused",
            Point::PromptSubmitted,
            refused("no prompt now"),
        ),
        (
            "prompt-held",
            Point::PromptSubmitted,
            held("the cache is cold"),
        ),
        (
            "prompt-context",
            Point::PromptSubmitted,
            context(&["one", "two"]),
        ),
        (
            "tool-refused",
            Point::ToolAboutToRun,
            refused("not this command"),
        ),
        (
            "tool-held",
            Point::ToolAboutToRun,
            held("the person decides"),
        ),
        (
            "tool-rewritten",
            Point::ToolAboutToRun,
            rewritten(r#"{"command":"ls -l"}"#, &["rewritten by a rule"]),
        ),
        (
            "permission-refused",
            Point::PermissionRequested,
            refused("not this permission"),
        ),
        (
            "result-rewritten",
            Point::ToolResultBack,
            rewritten(
                r#"{"interrupted":false,"stderr":"","stdout":"the result, cut"}"#,
                &["one"],
            ),
        ),
        (
            "worker-start-context",
            Point::WorkerAboutToStart,
            context(&["one"]),
        ),
        (
            "worker-stopped-refused",
            Point::WorkerStopped,
            refused("not done yet"),
        ),
        (
            "done-refused",
            Point::AgentSaysDone,
            refused("the tests fail"),
        ),
        ("done-context", Point::AgentSaysDone, context(&["one"])),
    ];
    for (name, point, answer) in cases {
        let reply = reply(point, &answer, Some(&token()));
        let text = String::from_utf8(reply).expect("UTF-8");
        assert_eq!(
            text,
            golden(name),
            "{name}: the reply at {point:?} is not its golden text: look at reply in crates/hive-claude/src/reply/mod.rs"
        );
        let value: Value = serde_json::from_str(&text).expect("the reply is JSON");
        if let Some(specific) = value.get("hookSpecificOutput") {
            assert_eq!(
                specific["hookEventName"].as_str(),
                hook_name(point),
                "{name}: hookSpecificOutput names its point"
            );
        }
    }
}

/// What the fake harness reads, in the dialect of Claude Code, of each action at each point: the
/// refusal and the hold with their reason, the rewrite as it was given, and the context. A hold is a
/// refusal where Claude Code has no other form of it, and at the permission nothing, since Claude
/// Code asks the person there. An action that a point cannot take reaches nobody: it goes on.
#[test]
fn each_action_at_each_point_reaches_the_fake_harness_as_it_expects() {
    use hive_testkit::fake::claude::Claude;
    use hive_testkit::fake::dialect::{Dialect as _, Verdict as Reads};
    use hive_testkit::fake::engine::Surface;

    const WHY: &str = "the reason of the rule";
    const INPUT: &str = r#"{"command":"ls"}"#;
    let token = token();
    let refuses = || Reads::Refused(WHY.to_owned());
    let asks = || Reads::Held(WHY.to_owned());
    let rewrites = || Reads::Rewritten(INPUT.to_owned());
    let adds = || Reads::Context(vec!["one".to_owned()]);
    let on = || Reads::GoOn;
    // The point, and what a refusal, a hold, a rewrite and context read as there.
    let expected = [
        (Point::PromptSubmitted, [refuses(), refuses(), on(), adds()]),
        (
            Point::ToolAboutToRun,
            [refuses(), asks(), rewrites(), adds()],
        ),
        (Point::PermissionRequested, [refuses(), on(), on(), on()]),
        (Point::ToolResultBack, [on(), on(), rewrites(), adds()]),
        (Point::WorkerAboutToStart, [on(), on(), on(), adds()]),
        (Point::WorkerStopped, [refuses(), on(), on(), adds()]),
        (Point::AgentSaysDone, [refuses(), on(), on(), adds()]),
    ];
    for point in every_point() {
        let row = (expected.iter()).find_map(|(at, row)| (*at == point).then(|| row.clone()));
        assert_eq!(
            row.is_some(),
            points().contains_key(&point),
            "{point:?} is declared where the test names it"
        );
        let [refused_as, held_as, rewritten_as, context_as] =
            row.unwrap_or_else(|| [on(), on(), on(), on()]);
        for (what, answer, expected) in [
            ("nothing", Answer::go_on(), on()),
            ("a refusal", refused(WHY), refused_as),
            ("a hold", held(WHY), held_as),
            ("a rewrite", rewritten(INPUT, &[]), rewritten_as),
            ("context", context(&["one"]), context_as),
        ] {
            let bytes = reply(point, &answer, Some(&token));
            for surface in [Surface::HookHttp, Surface::HookCommand] {
                assert_eq!(
                    Claude.reads(surface, &bytes),
                    expected,
                    "{what} at {point:?}, on {surface:?}"
                );
            }
        }
    }
}

#[test]
fn a_hold_at_the_permission_and_an_answer_with_nothing_to_add_reply_nothing() {
    let token = token();
    assert!(reply(Point::PermissionRequested, &held("asked"), Some(&token)).is_empty());
    for point in every_point() {
        assert!(
            reply(point, &Answer::go_on(), Some(&token)).is_empty(),
            "{point:?}: an answer that goes on with nothing to add replies nothing"
        );
    }
}

#[test]
fn no_reply_grants_a_permission() {
    let token = token();
    for point in every_point() {
        for answer in answers() {
            let reply = reply(point, &answer, Some(&token));
            let text = String::from_utf8(reply).expect("UTF-8");
            for granting in ["\"allow\"", "\"approve\"", "\"defer\""] {
                assert!(
                    !text.contains(granting),
                    "{point:?}: the reply {text} says {granting}: the list never grants a permission"
                );
            }
        }
    }
}

#[test]
fn without_a_token_the_reply_is_empty() {
    for point in every_point() {
        for answer in answers() {
            assert!(
                reply(point, &answer, None).is_empty(),
                "{point:?}: an input that stated no tested version is never steered"
            );
        }
    }
}

/// A reply holds no more than its point can take: a point that cannot refuse or hold replies no
/// block and no decision, one that cannot rewrite no rewrite, one that cannot add context none, and
/// a point that is not declared nothing at all.
#[test]
fn a_reply_holds_no_more_than_its_point_can_take() {
    let token = token();
    let points = points();
    for point in every_point() {
        for answer in answers() {
            let reply = reply(point, &answer, Some(&token));
            let Some(can) = points.get(&point) else {
                assert!(
                    reply.is_empty(),
                    "{point:?} is not declared, and replies nothing"
                );
                continue;
            };
            if reply.is_empty() {
                continue;
            }
            let value: Value = serde_json::from_slice(&reply).expect("JSON");
            let specific = value.get("hookSpecificOutput");
            let has = |key: &str| specific.is_some_and(|specific| specific.get(key).is_some());
            let stops =
                value.get("decision").is_some() || has("permissionDecision") || has("decision");
            assert!(!stops || can.refuse || can.hold, "{point:?}: {value}");
            assert!(
                can.rewrite || !(has("updatedInput") || has("updatedToolOutput")),
                "{point:?}: {value}"
            );
            assert!(
                can.add_context || !has("additionalContext"),
                "{point:?}: {value}"
            );
            let asks = specific.is_some_and(|specific| specific["permissionDecision"] == "ask");
            assert!(
                asks || !(stops && (has("additionalContext") || has("updatedInput"))),
                "{point:?}: a refusal is the whole reply: {value}"
            );
        }
    }
}

/// A call that is held runs once the person says yes. So the harness is given what the rules made of it
/// beside the question, byte for byte as for a call that goes on. A rewrite that is no object would leave the
/// person with another call than the rules meant, so that one is refused.
#[test]
fn a_call_that_waits_for_the_person_keeps_what_the_rules_made_of_it() {
    let token = token();
    let of = |answer: Answer| {
        let bytes = reply(Point::ToolAboutToRun, &answer, Some(&token));
        String::from_utf8(bytes).expect("UTF-8")
    };
    let waits = |given: Answer| Answer {
        go: held("read it first").go,
        ..given
    };
    let raw = r#"{"n":1.50,"model":"orchard"}"#;
    assert_eq!(
        of(waits(rewritten(raw, &["one", "two"]))),
        format!(
            r#"{{"hookSpecificOutput":{{"additionalContext":"one\n\ntwo","hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"read it first","updatedInput":{raw}}}}}"#
        )
    );
    assert_eq!(
        of(held("read it first")),
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"read it first"}}"#
    );
    let refused = of(waits(rewritten("[]", &[])));
    assert!(
        refused.contains(r#""deny""#) && refused.contains(NOT_AN_INPUT),
        "{refused}"
    );
}

/// A refusal or a hold that its point cannot take is left out, and the rest of the answer is
/// replied: the rewrite and the context reach the harness as they do with no refusal beside them.
#[test]
fn a_refusal_that_a_point_cannot_take_costs_nothing_else_of_the_answer() {
    let token = token();
    let mut given = 0;
    for (point, can) in points() {
        for answer in answers() {
            let stops = match answer.go {
                Go::Refused { .. } => can.refuse,
                Go::Held { .. } => can.hold,
                _ => true,
            };
            if stops {
                continue;
            }
            let rest = Answer {
                go: Go::On,
                ..answer.clone()
            };
            let reply_of_all = reply(point, &answer, Some(&token));
            assert_eq!(
                String::from_utf8_lossy(&reply_of_all),
                String::from_utf8_lossy(&reply(point, &rest, Some(&token))),
                "{point:?}: {answer:?}"
            );
            given += usize::from(!reply_of_all.is_empty());
        }
    }
    assert!(given > 0, "some of them hold a rewrite or context");
}

/// The points that the reply declares are those that the hooks of setup reach, each within the
/// most that an answer may do at its point, and the capabilities are those that the points need.
#[test]
fn the_points_lie_within_the_most_of_each_and_the_hooks_that_setup_writes() {
    let points = points();
    for (point, can) in &points {
        let most = point.most();
        assert_eq!(
            can.and(most),
            *can,
            "{point:?}: {can:?} goes past the most of its point, {most:?}"
        );
        assert!(
            HookPoint::READ
                .iter()
                .any(|hook| hook.rule_point() == Some(*point)),
            "{point:?}: a declared point is a point of a hook that setup writes"
        );
    }
    assert!(!points.contains_key(&Point::SessionAboutToClose));
    assert!(points.values().any(|can| can.rewrite));
    assert_eq!(
        capabilities(),
        [Capability::BlockingHooks, Capability::RewriteOwnToolResult]
    );
}

/// A rewrite of the input of a call that is no object would leave the call without the input that
/// the rule meant, since `updatedInput` replaces it whole: the call is refused. The result of a
/// call takes a rewrite of any shape.
#[test]
fn a_rewrite_of_the_input_of_a_call_that_is_no_object_is_refused() {
    let token = token();
    for raw in [r#""a text""#, "[1,2]", "7", "null"] {
        let reply = reply(
            Point::ToolAboutToRun,
            &rewritten(raw, &["one"]),
            Some(&token),
        );
        let value: Value = serde_json::from_slice(&reply).expect("JSON");
        assert_eq!(
            value,
            specific(
                "PreToolUse",
                Map::from_iter([
                    ("permissionDecision".to_owned(), Value::from("deny")),
                    (
                        "permissionDecisionReason".to_owned(),
                        Value::from(NOT_AN_INPUT)
                    ),
                ]),
            ),
            "the rewrite {raw}"
        );
    }
    let reply = reply(
        Point::ToolResultBack,
        &rewritten(r#""a text""#, &[]),
        Some(&token),
    );
    let value: Value = serde_json::from_slice(&reply).expect("JSON");
    assert_eq!(
        value["hookSpecificOutput"]["updatedToolOutput"],
        Value::from("a text")
    );
}

/// What Hive knows where the log holds nothing.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }
    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }
    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// A rule that sets the model of a call and leaves the rest of its input as the harness gave it.
struct SetsTheModel(RuleName);

impl Rule for SetsTheModel {
    fn name(&self) -> &RuleName {
        &self.0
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
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::ToolCall { input, .. } = &ask.subject else {
            return None;
        };
        let mut keys: BTreeMap<String, Box<RawValue>> =
            serde_json::from_str(input.get()).expect("an object");
        let model = RawValue::from_string(r#""haiku""#.to_owned()).expect("a text");
        keys.insert("model".to_owned(), model);
        Some(Verdict::Act(Action::Rewrite {
            with: to_raw_value(&keys).expect("an object"),
        }))
    }
}

/// What the hook `hook` of a tested version asks.
fn asked_by(hook: &str) -> Ask {
    let (clock, entropy) = (SimulatedClock::new(Timestamp::MIN), SeededEntropy::new(7));
    let node = NodeId::new(Timestamp::MIN, [3; RANDOM_BYTES]);
    let cx = Cx::new(node, &clock, &entropy, &Nothing);
    let version = crate::versions::reported(Some(crate::versions::TESTED[0].0));
    ClaudeCode::observing()
        .observe(
            Input::new(&Source::Hook, hook.as_bytes()).with_stated(version.as_ref()),
            &cx,
        )
        .expect("the adapter reads a hook")
        .ask
        .unwrap_or_else(|| panic!("the call asks: {hook}"))
}

/// A call with half of a character in its input or in the name of its tool has the harness ask the
/// person, from the bytes of the hook over the list to the bytes of the reply. One whose folder holds
/// the half goes on, since a rule judges the call and not its folder.
#[test]
fn a_call_with_half_a_character_is_asked_of_the_person() {
    let last = unread::UnreadPart::at(|_| true).expect("a rule");
    let (sanitizer, last) = (SanitizerRules::of_this_build(), Arc::new(last));
    let list = Ordered::ending(sanitizer, Vec::new(), Vec::new(), Some(last)).expect("a list");
    for (tool, folder, command, held) in [
        ("Bash", "/work", "ls", false),
        ("Bash", "/work", r"ls \ud83d", true),
        (r"mcp__one__\ud83d", "/work", "ls", true),
        ("Bash", r"/work/\ud83d", "ls", false),
    ] {
        let hook = format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","cwd":"{folder}","tool_name":"{tool}","tool_use_id":"toolu_01","tool_input":{{"command":"{command}"}}}}"#
        );
        let ask = asked_by(&hook);
        let reply = reply(ask.point, &list.answer(&ask), Some(&token()));
        let reply = String::from_utf8(reply).expect("UTF-8");
        let asks = reply.contains(r#""permissionDecision":"ask""#);
        assert_eq!(
            (asks, reply.contains(unread::REASON)),
            (held, held),
            "{hook}: {reply}"
        );
    }
}

/// What a rule rewrites reaches the harness as the rule gave it, from the bytes of the hook over the
/// list to the bytes of the reply, also where this build could not read it into a value: half of a
/// surrogate pair, a number past any double, a number of more digits than a double holds, and a
/// deep nesting. A rewrite that the list says was applied is never left out.
#[test]
fn a_rewrite_reaches_the_harness_byte_for_byte() {
    let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
    for value in [
        r#""whole""#,
        r#""cut \ud83d""#,
        "1e400",
        "123456789012345678901234567890",
        "1.10",
        &deep,
    ] {
        let hook = format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","cwd":"/work/shop","tool_name":"Agent","tool_use_id":"toolu_01","tool_input":{{"model":"opus","prompt":{value}}}}}"#
        );
        let ask = asked_by(&hook);
        let rules: Vec<Arc<dyn Rule>> = vec![Arc::new(SetsTheModel(rule()))];
        let list = Ordered::new(SanitizerRules::of_this_build(), rules).expect("a list");
        let answer = list.answer(&ask);
        let done: Vec<_> = answer.matched.iter().map(|matched| matched.done).collect();
        assert_eq!(done, [Done::Applied], "{value}");
        let reply = reply(ask.point, &answer, Some(&token()));
        assert_eq!(
            String::from_utf8(reply).expect("UTF-8"),
            format!(
                r#"{{"hookSpecificOutput":{{"hookEventName":"PreToolUse","updatedInput":{{"model":"haiku","prompt":{value}}}}}}}"#
            )
        );
        // The result of a call is carried in the same way.
        let result = super::reply(
            Point::ToolResultBack,
            &rewritten(value, &[]),
            Some(&token()),
        );
        assert_eq!(
            String::from_utf8(result).expect("UTF-8"),
            format!(
                r#"{{"hookSpecificOutput":{{"hookEventName":"PostToolUse","updatedToolOutput":{value}}}}}"#
            )
        );
    }
}

/// An answer whose way to go this build cannot give refuses where its point can refuse, and goes
/// on where it cannot.
#[test]
fn an_answer_that_this_build_cannot_give_refuses_where_its_point_can() {
    for (point, can) in points() {
        let name = hook_name(point).expect("a declared point names its hook");
        let reply = unread(point, name, can);
        if can.refuse {
            assert_eq!(reply, super::refused(point, name, UNREAD), "{point:?}");
            assert!(reply.is_some(), "{point:?}");
        } else {
            assert_eq!(reply, None, "{point:?}");
        }
    }
}
