use hive_core::name::RuleName;
use serde_json::value::RawValue;

use super::*;
use crate::adapter::declaration;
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
                r#"{"stdout":"the result, cut","stderr":"","interrupted":false}"#,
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
            assert!(
                !(stops && has("additionalContext")),
                "{point:?}: a refusal or a hold is the whole reply: {value}"
            );
        }
    }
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
