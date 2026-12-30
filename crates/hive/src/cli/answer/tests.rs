//! The tests of `hive answer`: how its words read against an item ([`words`]), how the item is
//! shown, with words that try to pass for Hive's own ([`shows`]), and the command itself, against
//! a daemon of a unit test and against the mock server of the kit ([`command`]). The calls of the
//! system are tried in a pseudo-terminal ([`own`]).

use hive_api::contract::inbox::{AnswerInForce, OptionSaid, Said, WayView};
use hive_core::body::BodyRef;
use hive_core::decider::Decider;
use hive_core::event::EventId;
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::needs::{NeedsYouKind, NeedsYouOption};

use super::*;
use crate::cli::look::fake;

mod command;
#[cfg(any(unix, windows))]
mod own;
mod shows;
mod words;

/// The id of the item of the tests, which is that of the first item of the mock's seed, a
/// permission numbered 1.
const ITEM: &str = "01a24ac8-2380-700a-8001-000000000000";

const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const REQUEST: &str = "019af463-8f9b-7007-8203-040506070809";
const EVENT: &str = "019af463-8f9b-7007-8203-0a0b0c0d0e0f";

/// The words of a text that the daemon gave whole.
fn given(text: &str) -> Option<hive_api::contract::inbox::Words> {
    Some(hive_api::contract::inbox::Words::of(text))
}

/// An item numbered 3 of `kind`, raised four minutes before the reading of the fake, by the agent 12
/// of the run 1, whose question and options have the words given.
fn item(kind: &str, question: &str, options: &[(&str, &str)]) -> InboxItemView {
    let body: BodyRef = serde_json::from_value(serde_json::json!(BODY)).expect("a body");
    let kind: NeedsYouKind = serde_json::from_str(kind).expect("a kind");
    InboxItemView {
        item: ITEM.parse().expect("an id"),
        number: 3,
        kind,
        question: body.clone(),
        options: vec![
            NeedsYouOption {
                text: body.clone(),
                then: body,
            };
            options.len()
        ],
        recommended: None,
        deadline: None,
        raised_at: fake::after(-4).parse().expect("a time"),
        project: None,
        run: Some(fake::id::<RunId>(1)),
        agent: Some(fake::id::<AgentId>(12)),
        session: Some(fake::id::<SessionId>(21)),
        state: ItemState::Open,
        answer: None,
        aside_until: None,
        blocked: 0,
        cold_at: None,
        late_costs: None,
        unpriced: false,
        way: WayView::Session,
        rule_takes: None,
        said: Some(Said {
            question: given(question),
            options: options
                .iter()
                .map(|(text, then)| OptionSaid {
                    text: given(text),
                    then: given(then),
                })
                .collect(),
            answer: None,
        }),
    }
}

/// A permission with the options `options`, in their places.
fn permission_of(options: &[(&str, &str)]) -> InboxItemView {
    let kind = format!(r#"{{"kind":"permission","request":"{REQUEST}"}}"#);
    item(&kind, "May the tool Bash run?", options)
}

/// A permission as the daemon raises it.
fn permission() -> InboxItemView {
    permission_of(&hive_orch::inbox::source::PERMISSION_OPTIONS)
}

/// The call of a question of a session, with one question that has two choices.
const CALL: &str =
    r#"{"questions":[{"question":"Which basket?","options":[{"label":"Red"},{"label":"Blue"}]}]}"#;

/// A question of a session as the daemon raises it, for the call `call`: a permission whose first option
/// takes an answer.
fn asks(call: &str) -> InboxItemView {
    let mut item = permission_of(&hive_orch::inbox::source::QUESTION_OPTIONS);
    item.said.as_mut().expect("the item has words").question = given(&format!(
        "A session asks the person a question with the tool Ask, for this call:\n{call}"
    ));
    item
}

/// `item` of a session that Hive did not launch.
fn attached(mut item: InboxItemView) -> InboxItemView {
    item.way = WayView::Attach {
        harness_session: None,
        command: None,
    };
    item
}

/// A question with three options, whose second is recommended.
fn question() -> InboxItemView {
    let mut item = item(
        r#"{"kind":"question"}"#,
        "Which way shall I go?",
        &[
            ("Keep it", "Nothing changes."),
            ("Cut it", "I cut the scene."),
            ("Ask me later", "I go on with the next one."),
        ],
    );
    item.recommended = Some(1);
    item
}

/// `item`, answered with the option at the place `choice` by a standing rule, and open to be
/// overturned.
fn taken(mut item: InboxItemView, choice: u32) -> InboxItemView {
    item.state = ItemState::Taken;
    item.answer = Some(AnswerInForce::new(
        EVENT.parse().expect("an event"),
        serde_json::from_value::<Decider>(
            serde_json::json!({"kind": "rule", "rule": "take-recommendation", "project": null}),
        )
        .expect("a decider"),
        fake::AT.parse().expect("a time"),
        Some(choice),
    ));
    item
}

/// `item`, answered by the person with the option at the place `choice`, where the answer came as far as
/// `went` on its way to the session.
fn sent(mut item: InboxItemView, choice: u32, went: Went) -> InboxItemView {
    item.state = ItemState::Answered;
    let mut answer = AnswerInForce::new(
        EVENT.parse().expect("an event"),
        serde_json::from_value::<Decider>(serde_json::json!({
            "kind": "person", "person": "019af463-8f9b-7004-8203-040506070809",
        }))
        .expect("a decider"),
        fake::AT.parse().expect("a time"),
        Some(choice),
    );
    answer.went = Some(went);
    item.answer = Some(answer);
    item
}

/// `item` with no word of it held by the daemon.
fn wordless(mut item: InboxItemView) -> InboxItemView {
    item.said = None;
    item
}

fn event() -> EventId {
    EVENT.parse().expect("an event")
}
