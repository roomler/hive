//! The served inbox in the hub (`inbox/serve.rs`): its routes stand while the setting steer is on,
//! the reads show the items as the projections hold them, and an answer and a deferral of the
//! person are judged and written in one job.

use hive_api::contract::door::OpenRequest;
use hive_api::contract::inbox::{
    InboxItemView, InboxPage, ItemState, ItemWords, RulePage, WORDS_MOST, WayView,
    Words as SaidWords,
};
use hive_api::contract::views::One;
use hive_core::id::{AgentId, TurnId};
use serde_json::json;

use super::*;

/// The id of the `n`th command of a case.
pub(super) fn command(n: u8) -> String {
    format!("019af463-8f9b-7000-8000-0000000000{n:02x}")
}

/// The status and the body of `GET target`.
pub(super) fn get(hubbed: &mut Hubbed, target: &str) -> (u16, Value) {
    let token = hubbed.token.clone();
    let answer = hubbed.ask("GET", target, &token, &[], b"");
    let body = serde_json::from_slice(&answer.body).expect("a body of JSON");
    (answer.status, body)
}

/// The status and the body of the `n`th command of the case: `body` posted to `target`.
pub(super) fn send(hubbed: &mut Hubbed, n: u8, target: &str, body: &Value) -> (u16, Value) {
    let token = hubbed.token.clone();
    send_by(hubbed, &token, n, target, body)
}

/// As [`send`], under the credential `bearer`.
pub(super) fn send_by(
    hubbed: &mut Hubbed,
    bearer: &str,
    n: u8,
    target: &str,
    body: &Value,
) -> (u16, Value) {
    let id = command(n);
    let headers = [("Hive-Command", id.as_str())];
    let body = serde_json::to_vec(body).expect("a body");
    let answer = hubbed.ask("POST", target, bearer, &headers, &body);
    let body = serde_json::from_slice(&answer.body).expect("a body of JSON");
    (answer.status, body)
}

/// The items of the inbox, on one page.
fn items(hubbed: &mut Hubbed) -> Vec<InboxItemView> {
    let (status, body) = get(hubbed, "/v1/inbox");
    assert_eq!(status, 200, "{body}");
    let page: InboxPage = serde_json::from_value(body).expect("a page of the inbox");
    assert!(page.next.is_none(), "the case fits on one page");
    page.items
}

/// The bodies of a long list are read in steps, each a job of its own, so a hook has its turn between
/// two of them. The list is the one of the time at which it was asked for.
#[test]
fn a_hook_has_its_turn_between_two_steps_of_a_read() {
    let (mut hubbed, _) = hubbed(true, Some(Arc::new(Clean)));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let ask = |hubbed: &mut Hubbed, n: u8| {
        let call = format!(r#","tool_name":"Bash","tool_input":{{"command":"make {n}"}}"#);
        post(hubbed, 10 + u64::from(n), n, "PermissionRequest", &call);
    };
    (2..22).for_each(|n| ask(&mut hubbed, n));
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let served = hubbed.hub.serve(&Request {
        method: "GET",
        path: "/v1/inbox",
        query: "",
        headers: &[("Host", &host), ("Authorization", &token)],
        body: b"",
    });
    let Served::Reading(reading, _) = served else {
        panic!("a list is read in steps");
    };
    let first = hubbed.hub.read_on(reading).expect("the writer takes it");
    let (reading, more) = first.kept_now().read().expect("a step");
    assert!(more, "20 items name more bodies than a step reads");
    ask(&mut hubbed, 22);
    let second = hubbed.hub.read_on(reading).expect("the writer takes it");
    let (reading, more) = second.kept_now().read().expect("a step");
    assert!(!more);
    let answer = reading.answer();
    let page: InboxPage = serde_json::from_slice(&answer.body).expect("a page of the inbox");
    let calls = page.items.iter().map(|item| {
        let said = item.said.as_ref().expect("its words");
        let question = said.question.as_ref().expect("its question");
        assert_eq!(said.options.len(), 2);
        let words = said
            .options
            .iter()
            .flat_map(|option| [&option.text, &option.then]);
        assert!(words.into_iter().all(Option::is_some));
        question.text.lines().last().expect("the call").to_owned()
    });
    let mut calls: Vec<String> = calls.collect();
    calls.sort_unstable();
    let mut asked: Vec<String> = (2..22)
        .map(|n| format!(r#"{{"command":"make {n}"}}"#))
        .collect();
    asked.sort_unstable();
    assert_eq!(calls, asked);
    assert_eq!(items(&mut hubbed).len(), 21, "the hook was taken");
}

/// The item `item`.
fn one(hubbed: &mut Hubbed, item: NeedsYouId) -> InboxItemView {
    let (status, body) = get(hubbed, &format!("/v1/inbox/{item}"));
    assert_eq!(status, 200, "{body}");
    let one: One<InboxItemView> = serde_json::from_value(body).expect("an item");
    one.item
}

/// The hub of a case with a question of Hive that waits, its clock and the item.
fn with_a_question(
    sanitizer: Option<Arc<dyn Sanitizer>>,
) -> (Hubbed, Arc<SimulatedClock>, NeedsYouId) {
    let (mut hubbed, clock) = hubbed(true, sanitizer);
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    (hubbed, clock, item)
}

#[test]
fn the_routes_stand_and_the_installation_names_them_while_steer_is_on() {
    for on in [true, false] {
        let (mut hubbed, _) = hubbed(on, None);
        let expected = if on { 200 } else { 501 };
        for target in ["/v1/inbox", "/v1/inbox/rules", "/v1/inbox/rules/declared"] {
            let (status, body) = get(&mut hubbed, target);
            assert_eq!(status, expected, "steer {on}, {target}: {body}");
        }
        // Without a body it is refused for that where it is served.
        let expected = if on { 400 } else { 501 };
        let (status, body) = send(&mut hubbed, 9, "/v1/inbox/rules/confirm", &json!({}));
        assert_eq!(status, expected, "steer {on}: {body}");
        let (_, installation) = get(&mut hubbed, "/v1/installation");
        let text = installation.to_string();
        assert_eq!(text.contains("\"inbox\""), on, "steer {on}: {text}");
    }
}

#[test]
fn a_request_of_a_session_is_an_item_of_the_list_and_stands_alone_by_its_id() {
    let (mut hubbed, _) = hubbed(true, None);
    asks(&mut hubbed);
    let listed = items(&mut hubbed);
    assert_eq!(listed.len(), 1);
    let item = &listed[0];
    assert_eq!((item.number, item.state), (1, ItemState::Open));
    assert_eq!(item.options.len(), 1, "a refusal, as the call is not held");
    assert_eq!(item.blocked, 1, "the agent that asked");
    assert!(item.run.is_some() && item.session.is_some() && item.project.is_some());
    assert_eq!(
        item.way,
        WayView::Attach {
            harness_session: Some("s1".to_owned()),
            command: None
        },
        "Hive did not launch the session"
    );
    assert_eq!(&one(&mut hubbed, item.item), item);
    let project = item.project.expect("a project");
    let (status, body) = get(&mut hubbed, &format!("/v1/inbox?project={project}"));
    assert_eq!(
        (status, body["items"].as_array().map(Vec::len)),
        (200, Some(1))
    );
    let run = RunId::new(Timestamp::MIN, [3; RANDOM_BYTES]);
    let (status, body) = get(&mut hubbed, &format!("/v1/inbox?run={run}"));
    assert_eq!(
        (status, body["items"].as_array().map(Vec::len)),
        (200, Some(0))
    );
    let unknown = NeedsYouId::new(Timestamp::MIN, [3; RANDOM_BYTES]);
    assert_eq!(get(&mut hubbed, &format!("/v1/inbox/{unknown}")).0, 404);
    assert_eq!(get(&mut hubbed, "/v1/inbox/first").0, 400);
    assert_eq!(get(&mut hubbed, "/v1/inbox?next=p.1").0, 400);
}

#[test]
fn an_answer_of_the_person_is_written_where_the_item_was_raised_and_closes_it() {
    let (mut hubbed, clock) = hubbed(true, None);
    let (raised, item) = recommending(&hubbed, &clock, None, None);
    let mut raised: Value = serde_json::from_str(&raised).expect("an event");
    raised["turn"] = json!(TurnId::new(Timestamp::MIN, [0x7a; RANDOM_BYTES]));
    let texts = launched(raised.to_string());
    hubbed.hub.grow(texts).expect("the log grows");
    let target = format!("/v1/inbox/{item}/answer");
    let (status, accepted) = send(&mut hubbed, 1, &target, &json!({"choice": 0}));
    assert_eq!(status, 202, "{accepted}");
    let answered = of_kind(&hubbed, "needs_you.answered");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(answered.len(), 1);
    assert_eq!(
        answered[0]["data"],
        json!({"item": item, "choice": 0, "text": null})
    );
    assert_eq!(answered[0]["actor"]["kind"], "person");
    for place in ["run", "agent", "session", "turn"] {
        assert_eq!(answered[0][place], raised[0][place], "{place}");
        assert!(!raised[0][place].is_null(), "{place}");
    }
    assert!(items(&mut hubbed).is_empty(), "it waits no longer");
    let closed = one(&mut hubbed, item);
    assert_eq!(closed.state, ItemState::Answered);
    let given = closed.answer.expect("the answer in force");
    assert_eq!(json!(given.event), answered[0]["id"]);
    // The same command again is answered alike, and its id with another body is a conflict.
    let again = send(&mut hubbed, 1, &target, &json!({"choice": 0}));
    assert_eq!(again, (202, accepted));
    let other = send(&mut hubbed, 1, &target, &json!({"choice": 1}));
    assert_eq!(
        (other.0, &other.1["error"]),
        (409, &json!("command_conflict"))
    );
    // A new command on an item that closed is refused.
    let late = send(
        &mut hubbed,
        2,
        &target,
        &json!({"choice": 1, "seen": given.event}),
    );
    assert_eq!((late.0, &late.1["error"]), (422, &json!("command_refused")));
    assert_eq!(of_kind(&hubbed, "needs_you.answered").len(), 1);
}

#[test]
fn an_answer_that_did_not_see_the_rule_s_conflicts_and_one_that_did_overturns_it() {
    let (mut hubbed, clock, item) = with_a_question(Some(Arc::new(Clean)));
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let waits = one(&mut hubbed, item)
        .rule_takes
        .expect("the rule will take it");
    assert_eq!(waits.rule.as_str(), "questions-after-half-an-hour");
    assert_eq!(Some(waits.at), clock.now().checked_add(ms(30 * 60_000)));
    let (_, body) = get(&mut hubbed, "/v1/inbox/rules");
    let rules: RulePage = serde_json::from_value(body).expect("the rules");
    assert_eq!(rules.items[0].answered, [item], "the rule will take it");
    clock.advance(ms(30 * 60_000));
    ticks(&mut hubbed);
    let taken = items(&mut hubbed);
    assert_eq!(taken.len(), 1, "a taken item stays in the list");
    assert_eq!(
        (taken[0].state, &taken[0].rule_takes),
        (ItemState::Taken, &None)
    );
    let seen = taken[0].answer.as_ref().expect("the rule's answer").event;
    let target = format!("/v1/inbox/{item}/answer");
    let blind = send(&mut hubbed, 1, &target, &json!({"choice": 0}));
    assert_eq!(
        (blind.0, &blind.1["error"]),
        (409, &json!("command_conflict"))
    );
    assert_eq!(
        of_kind(&hubbed, "needs_you.answered").len(),
        1,
        "the rule's alone"
    );
    let (status, body) = send(&mut hubbed, 2, &target, &json!({"choice": 0, "seen": seen}));
    assert_eq!(status, 202, "{body}");
    let overturned = one(&mut hubbed, item);
    assert_eq!(overturned.state, ItemState::Answered);
    assert_eq!(overturned.answer.and_then(|given| given.choice), Some(0));
    let (status, body) = get(&mut hubbed, "/v1/inbox/rules");
    let rules: RulePage = serde_json::from_value(body).expect("the rules");
    assert_eq!((status, rules.items.len()), (200, 1));
    let rule = &rules.items[0];
    assert_eq!((rule.file.as_str(), rule.line), ("inbox.toml", 1));
    assert_eq!(
        rule.says,
        r#"recommended = { kinds = ["question"], after = "30m" }"#
    );
    assert_eq!(rule.answered, [item], "also once the person overturned it");
}

/// A pattern of a standing rule may hold a secret. The rule is told with its name, its file and its line
/// as any other, and its words only where the sanitizer passes them as they are.
#[test]
fn a_rule_in_force_is_told_without_the_words_that_the_sanitizer_does_not_pass() {
    let masks = Says(|body| {
        let words = String::from_utf8_lossy(body);
        Checked::Rewritten(words.replace("30m", "[masked]").into_bytes())
    });
    let sanitizers: [Option<Arc<dyn Sanitizer>>; 2] = [None, Some(Arc::new(masks))];
    for sanitizer in sanitizers {
        let (mut hubbed, _, item) = with_a_question(sanitizer);
        let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
        hubbed.hub.put_in_force(Arc::new(rules));
        let (status, body) = get(&mut hubbed, "/v1/inbox/rules");
        assert!(!body.to_string().contains("30m"), "{body}");
        let rules: RulePage = serde_json::from_value(body).expect("the rules");
        assert_eq!((status, rules.items.len()), (200, 1));
        let rule = &rules.items[0];
        assert_eq!((rule.file.as_str(), rule.line), ("inbox.toml", 1));
        assert_eq!(rule.answered, [item]);
        assert!(rule.says.contains("its file"), "{}", rule.says);
    }
}

#[test]
fn words_are_kept_as_the_person_wrote_them_and_refused_where_the_sanitizer_would_change_them() {
    const SAID: &str = "Take the blue one.";
    let (mut passed, _, item) = with_a_question(Some(Arc::new(Clean)));
    let target = format!("/v1/inbox/{item}/answer");
    let (status, body) = send(&mut passed, 1, &target, &json!({"text": SAID}));
    assert_eq!(status, 202, "{body}");
    let answered = of_kind(&passed, "needs_you.answered");
    let kept: BodyRef =
        serde_json::from_value(answered[0]["data"]["text"].clone()).expect("a reference");
    let store = passed.hub.into_store().expect("the store");
    assert_eq!(store.get(&kept).expect("a body"), SAID.as_bytes());

    // One that masks a part of the words, and passes all that holds nothing of it.
    let masks = Says(|body| {
        let words = String::from_utf8_lossy(body);
        if words.contains("blue") {
            Checked::Rewritten(words.replace("blue", "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    });
    let (mut masked, _, item) = with_a_question(Some(Arc::new(masks)));
    let (mut held, _, other) = with_a_question(None);
    for (hubbed, item) in [(&mut masked, item), (&mut held, other)] {
        let target = format!("/v1/inbox/{item}/answer");
        for (n, body) in [
            (1, json!({"text": SAID})),
            (2, json!({"text": SAID, "choice": 0})),
        ] {
            let (status, answer) = send(hubbed, n, &target, &body);
            assert_eq!((status, &answer["error"]), (422, &json!("command_refused")));
            let answer = answer.to_string();
            assert!(
                !answer.contains("blue") && !answer.contains("masked"),
                "{answer}"
            );
        }
        assert!(of_kind(hubbed, "needs_you.answered").is_empty());
        assert_eq!(one(hubbed, item).state, ItemState::Open);
    }
    let words = json!({"text": "Take the red one."});
    let (status, body) = send(&mut masked, 3, &format!("/v1/inbox/{item}/answer"), &words);
    assert_eq!(status, 202, "nothing in them is masked: {body}");
    let target = format!("/v1/inbox/{other}/answer");
    // A body that does not read is refused without its text.
    let (status, answer) = send(&mut held, 3, &target, &json!({"text": SAID, "actor": "me"}));
    assert_eq!((status, &answer["error"]), (400, &json!("bad_body")));
    assert!(!answer.to_string().contains("blue"), "{answer}");
}

#[test]
fn an_item_put_aside_comes_last_until_its_time() {
    let (mut hubbed, clock, item) = with_a_question(None);
    clock.advance(ms(1_000));
    asks(&mut hubbed);
    let first = |hubbed: &mut Hubbed| {
        items(hubbed)
            .iter()
            .map(|view| view.item)
            .collect::<Vec<_>>()
    };
    let target = format!("/v1/inbox/{item}/defer");
    let passed = send(&mut hubbed, 1, &target, &json!({"until": clock.now()}));
    assert_eq!(
        (passed.0, &passed.1["error"]),
        (422, &json!("command_refused"))
    );
    let until = clock.now().checked_add(ms(60_000)).expect("a time");
    let (status, body) = send(&mut hubbed, 2, &target, &json!({"until": until}));
    assert_eq!(status, 202, "{body}");
    assert_eq!(of_kind(&hubbed, "needs_you.deferred").len(), 1);
    assert_eq!(first(&mut hubbed).last(), Some(&item));
    assert_eq!(one(&mut hubbed, item).aside_until, Some(until));
    clock.advance(ms(60_000));
    assert_eq!(one(&mut hubbed, item).aside_until, None, "it waits again");
}

/// A deferral is written where its item was raised, as an answer is.
#[test]
fn a_deferral_is_written_where_the_item_was_raised() {
    let (mut hubbed, clock) = hubbed(true, None);
    asks(&mut hubbed);
    let item = items(&mut hubbed)[0].item;
    let until = clock.now().checked_add(ms(60_000)).expect("a time");
    let target = format!("/v1/inbox/{item}/defer");
    let (status, body) = send(&mut hubbed, 1, &target, &json!({"until": until}));
    assert_eq!(status, 202, "{body}");
    let deferred = of_kind(&hubbed, "needs_you.deferred");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(deferred.len(), 1);
    assert_eq!(deferred[0]["data"], json!({"item": item, "until": until}));
    assert_eq!(deferred[0]["actor"]["kind"], "person");
    for place in ["run", "agent", "session", "turn"] {
        assert_eq!(deferred[0][place], raised[0][place], "{place}");
        assert!(!raised[0][place].is_null(), "{place}");
    }
}

/// The job of a command asks the writer's own copy of the inbox, and not the projections: an answer that
/// the writer holds and the projections do not yet closes the item for the next command.
#[test]
fn a_command_is_judged_by_what_the_writer_holds() {
    use hive_store::contract::Writer as _;
    let (mut hubbed, clock, item) = with_a_question(None);
    let answer = Event::new(EventFields {
        id: EventId::new(clock.now(), [40; RANDOM_BYTES]),
        at: clock.now(),
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person {
            person: hubbed.hub.installation.person,
        }),
        data: Data::NeedsYouAnswered(Answered::new(item, Some(0), None)),
    })
    .expect("an event");
    let answer = serde_json::to_string(&answer).expect("a text");
    let appended = (hubbed.hub).on_the_writer(move |writer| writer.append(vec![answer]));
    appended.expect("the writer takes the answer");
    assert_eq!(stands(&hubbed, item), State::Open, "the premise");
    let target = format!("/v1/inbox/{item}/answer");
    let (status, body) = send(&mut hubbed, 1, &target, &json!({"choice": 1}));
    assert_eq!((status, &body["error"]), (422, &json!("command_refused")));
    assert_eq!(of_kind(&hubbed, "needs_you.answered").len(), 1);
}

/// Of two commands sent at once the second is judged against the first, whose job the writer kept while
/// the projections of the hub still show the item as it was.
#[test]
fn of_two_commands_sent_at_once_the_second_is_judged_against_the_first() {
    let until = |clock: &SimulatedClock| clock.now().checked_add(ms(60_000));
    for second in ["answer", "defer"] {
        let (mut hubbed, clock, item) = with_a_question(None);
        let (host, token) = (format!("127.0.0.1:{PORT}"), hubbed.token.clone());
        let mut hands = |n: u8, asks: &str, body: Value| {
            let served = hubbed.hub.serve(&Request {
                method: "POST",
                path: &format!("/v1/inbox/{item}/{asks}"),
                query: "",
                headers: &[
                    ("Host", &host),
                    ("Authorization", &token),
                    ("Hive-Command", &command(n)),
                ],
                body: body.to_string().as_bytes(),
            });
            assert_eq!(stands(&hubbed, item), State::Open, "no command is kept yet");
            let Served::Waits(waiting) = served else {
                panic!("a command is a job of the writer");
            };
            waiting
        };
        let one = hands(1, "answer", json!({"choice": 0}));
        let body = match second {
            "answer" => json!({"choice": 1}),
            _ => json!({"until": until(&clock)}),
        };
        let other = hands(2, second, body);
        let answers = [one, other].map(|waiting| hubbed.hub.answer_kept(waiting.kept_now()));
        assert_eq!(answers.map(|answer| answer.status), [202, 422], "{second}");
        let answered = of_kind(&hubbed, "needs_you.answered");
        assert_eq!(answered.len(), 1, "{second}");
        assert_eq!(answered[0]["data"]["choice"], 0, "{second}");
        assert!(of_kind(&hubbed, "needs_you.deferred").is_empty());
    }
}

/// An item whose deadline passed takes no answer, also before the tick that writes that it expired. No
/// rule is named for an item that expires before the rule would take it.
#[test]
fn an_item_past_its_deadline_takes_no_answer_and_names_no_rule_after_it() {
    let (mut hubbed, clock) = hubbed(true, None);
    let (text, item) = recommending(&hubbed, &clock, None, Some(ms(20 * 60_000)));
    hubbed.hub.grow(launched(text)).expect("the log grows");
    for (wait, takes) in [(20, false), (30, false), (10, true)] {
        hubbed.hub.put_in_force(Arc::new(after_minutes(wait)));
        let named = one(&mut hubbed, item).rule_takes;
        assert_eq!(named.is_some(), takes, "a wait of {wait} minutes");
    }
    // Rules that come into force later leave the person time first, and the item expires before that.
    clock.advance(ms(12 * 60_000));
    hubbed.hub.put_in_force(Arc::new(after_minutes(9)));
    let named = one(&mut hubbed, item).rule_takes;
    assert_eq!(
        named, None,
        "a rule is named for an item that expires first"
    );
    clock.advance(ms(8 * 60_000));
    let target = format!("/v1/inbox/{item}/answer");
    let (status, body) = send(&mut hubbed, 1, &target, &json!({"choice": 0}));
    assert_eq!((status, &body["error"]), (422, &json!("command_refused")));
    assert!(of_kind(&hubbed, "needs_you.answered").is_empty());
}

#[test]
fn only_the_person_answers_an_item() {
    let (mut hubbed, clock, item) = with_a_question(None);
    let agent = Actor::Agent {
        agent: AgentId::new(clock.now(), [4; RANDOM_BYTES]),
    };
    let door = &mut hubbed.hub.door;
    let code = door.codes.make(agent, [5; 32], clock.now()).code;
    let page = door
        .open(&OpenRequest { code }, [6; 32], clock.now())
        .expect("the code opens a page");
    let bearer = format!("Bearer {}", page.token.as_str());
    let until = clock.now().checked_add(ms(60_000)).expect("a time");
    for (n, command, body) in [
        (1, "answer", json!({"choice": 0})),
        (2, "defer", json!({"until": until})),
    ] {
        let target = format!("/v1/inbox/{item}/{command}");
        let (status, answer) = send_by(&mut hubbed, &bearer, n, &target, &body);
        assert_eq!((status, &answer["error"]), (422, &json!("command_refused")));
    }
    assert_eq!(stands(&hubbed, item), State::Open);
}

#[test]
fn the_pages_of_the_list_give_each_item_once_in_its_order() {
    let (mut hubbed, clock, first) = with_a_question(None);
    for seed in 1..4 {
        clock.advance(ms(1_000));
        let question = NeedsYouKind::Question {};
        let (text, _) = recommending_as(question, &hubbed, &clock, None, None, seed);
        hubbed.hub.grow(launched(text)).expect("the log grows");
    }
    let until = clock.now().checked_add(ms(60_000)).expect("a time");
    let target = format!("/v1/inbox/{first}/defer");
    assert_eq!(
        send(&mut hubbed, 1, &target, &json!({"until": until})).0,
        202
    );
    // Two that are due soon, of which the one raised last is due first.
    let mut due = Vec::new();
    for (seed, minutes) in [(4, 10), (5, 5)] {
        clock.advance(ms(1_000));
        let (question, deadline) = (NeedsYouKind::Question {}, Some(ms(minutes * 60_000)));
        let (text, item) = recommending_as(question, &hubbed, &clock, None, deadline, seed);
        hubbed.hub.grow(vec![text]).expect("the log grows");
        due.insert(0, item);
    }
    let whole: Vec<NeedsYouId> = items(&mut hubbed).iter().map(|view| view.item).collect();
    assert_eq!((whole.len(), whole.last()), (6, Some(&first)));
    assert_eq!(whole[..2], due);
    let (mut paged, mut next) = (Vec::new(), String::new());
    loop {
        let (status, body) = get(&mut hubbed, &format!("/v1/inbox?limit=1{next}"));
        assert_eq!(status, 200, "{body}");
        let page: InboxPage = serde_json::from_value(body).expect("a page of the inbox");
        assert_eq!(page.items.len(), 1);
        paged.push(page.items[0].item);
        match page.next {
            Some(token) => next = format!("&next={}", token.as_str()),
            None => break,
        }
        assert!(paged.len() < 12, "the pages end");
    }
    assert_eq!(paged, whole);
}

/// An item gives the words of its question, of its options and of the answer in force, on the list and
/// alone, and an item whose words no sanitizer passed gives none.
#[test]
fn an_item_gives_its_words_where_the_store_holds_them() {
    const SAID: &str = "Take the blue one.";
    let text = |words: &str| Some(SaidWords::of(words));
    let (mut passed, _) = hubbed(true, Some(Arc::new(Clean)));
    asks(&mut passed);
    let listed = items(&mut passed);
    let said = listed[0].said.clone().expect("the words of the item");
    let words = words();
    assert_eq!(said.question, text(&words[0]));
    assert_eq!(said.options.len(), 1);
    assert_eq!(said.options[0].text, text("deny"));
    assert_eq!(said.options[0].then, text(&words[2]));
    assert_eq!(said.answer, None);
    let same = one(&mut passed, listed[0].item);
    assert_eq!(same, listed[0], "the same words alone");
    // An answer in words is one to a question: the harness takes a yes or a no to a permission.
    let (mut asked, _, item) = with_a_question(Some(Arc::new(Clean)));
    let target = format!("/v1/inbox/{item}/answer");
    let body = json!({"choice": 0, "text": SAID});
    assert_eq!(send(&mut asked, 1, &target, &body).0, 202);
    let said = one(&mut asked, item).said.expect("the words of the item");
    assert_eq!(said.answer, text(SAID), "the words of the answer in force");

    let (mut held, _) = hubbed(true, None);
    asks(&mut held);
    let listed = items(&mut held);
    assert_eq!(listed[0].said, None);
}

/// The words of an item are read to their end by its id: a call that the item cuts is whole there,
/// at the places at which the item gives its words. The route is one of the inbox, so it gives the
/// words of no other thing, and none where the sanitizer passed none.
#[test]
fn the_words_of_an_item_are_read_whole_by_its_id() {
    let whole = |hubbed: &mut Hubbed, item: NeedsYouId| -> ItemWords {
        let (status, body) = get(hubbed, &format!("/v1/inbox/{item}/words"));
        assert_eq!(status, 200, "{body}");
        let one: One<ItemWords> = serde_json::from_value(body).expect("the words of an item");
        assert_eq!(one.item.item, item);
        one.item
    };
    let last = "&& rm -r out";
    let long = format!("{}{last}", "echo ready ".repeat(WORDS_MOST / 8));
    let (mut passed, _) = hubbed(true, Some(Arc::new(Clean)));
    asks_for(
        &mut passed,
        &format!(r#","tool_input":{{"command":"{long}"}}"#),
    );
    let item = items(&mut passed).remove(0);
    let (short, said) = (
        item.said.expect("the start of the words"),
        whole(&mut passed, item.item).said.expect("the words"),
    );
    let (start, question) = (
        short.question.expect("the start of the question"),
        said.question.expect("the question"),
    );
    assert!(start.cut && !start.text.contains(last), "the item cuts it");
    assert!(
        !question.cut && question.text.contains(last),
        "and this not"
    );
    assert!(question.text.starts_with(&start.text));
    assert_eq!(said.options, short.options);
    let unknown = NeedsYouId::new(Timestamp::MIN, [3; RANDOM_BYTES]);
    let (status, _) = get(&mut passed, &format!("/v1/inbox/{unknown}/words"));
    assert_eq!(status, 404);

    let (mut held, _) = hubbed(true, None);
    asks(&mut held);
    let item = items(&mut held).remove(0).item;
    assert_eq!(whole(&mut held, item).said, None);
}

/// The time that an item names for a rule is the first at which the tick takes it: after a start of
/// the daemon the person has time to see what waits, whatever the time of the raise says.
#[test]
fn the_time_that_an_item_names_for_a_rule_is_the_first_at_which_the_tick_takes_it() {
    let (before, clock) = hubbed(true, None);
    let (text, item) = recommending(&before, &clock, None, None);
    let ten_days = ms(10 * 24 * 60 * 60_000);
    for wait in [5, 30] {
        let (mut hubbed, clock) =
            hubbed_later(ten_days, launched(text.clone()), after_minutes(wait));
        let named = one(&mut hubbed, item)
            .rule_takes
            .expect("a rule takes it")
            .at;
        assert_eq!(
            Some(named),
            clock.now().checked_add(ms(wait.min(15) * 60_000)),
            "a wait of {wait}"
        );
        clock.advance(ms(wait.min(15) * 60_000 - 1));
        assert!(hubbed.hub.fall_due().is_none(), "a wait of {wait}");
        clock.advance(ms(1));
        ticks(&mut hubbed);
        assert_eq!(one(&mut hubbed, item).state, ItemState::Taken);
    }
}

/// `hive inbox` over the answers of this hub gives an item the number that the inbox gave it, which is
/// not its place in the list once another one closed, and shows its call.
#[test]
fn hive_inbox_lists_an_item_of_this_hub_by_its_own_number() {
    use crate::cli::code::Code;
    use crate::cli::look::fake::{Fake, ran};
    let (mut hubbed, _, first) = with_a_question(Some(Arc::new(Clean)));
    let target = format!("/v1/inbox/{first}/answer");
    assert_eq!(send(&mut hubbed, 1, &target, &json!({"choice": 0})).0, 202);
    asks_for(&mut hubbed, r#","tool_input":{"command":"echo ready"}"#);
    let listed = items(&mut hubbed);
    assert_eq!((listed.len(), listed[0].number), (1, 2));
    // The command is asked again until this hub gave each of its answers.
    let mut hive = Fake::new();
    let mut given: Vec<String> = Vec::new();
    let (code, output, errors) = loop {
        let ran = ran(&hive, &["inbox"]);
        let next = hive.asked().into_iter().find(|one| !given.contains(one));
        let Some(target) = next else {
            break ran;
        };
        let (status, body) = get(&mut hubbed, &target);
        assert_eq!(status, 200, "{target}: {body}");
        hive = hive.with(&target, body);
        given.push(target);
    };
    assert_eq!(code, Code::Done, "{errors}");
    let row = output.lines().next().unwrap_or_default();
    assert!(row.trim_start().starts_with("2 "), "{output}");
    assert!(output.contains("echo ready"), "{output}");
}

/// A rule that moved in its file is named where it stands now, and as it says what it said, it begins
/// no new time.
#[test]
fn a_rule_that_moved_in_its_file_is_named_there_and_begins_no_new_time() {
    let (mut hubbed, clock, item) = with_a_question(None);
    let at_line = |line| {
        let declared = DeclaredRule {
            rule: after_half_an_hour(Scope::Everywhere),
            file: "inbox.toml".to_owned(),
            line,
        };
        Arc::new(InForce::new(vec![declared], &[]))
    };
    clock.advance(ms(5 * 60 * 60_000));
    hubbed.hub.put_in_force(at_line(1));
    let named = |hubbed: &mut Hubbed| one(hubbed, item).rule_takes.expect("a rule takes it").at;
    let first = named(&mut hubbed);
    clock.advance(ms(60_000));
    hubbed.hub.put_in_force(at_line(7));
    assert_eq!(named(&mut hubbed), first);
    let (_, body) = get(&mut hubbed, "/v1/inbox/rules");
    let rules: RulePage = serde_json::from_value(body).expect("the rules");
    assert_eq!(rules.items[0].line, 7);
}

/// The ledger of the commands is in the memory of the daemon, so a daemon that starts again knows
/// no id of a command from before. An answer whose reply was lost, sent again with its id, is then
/// refused and written once, and the refusal names the answer in force.
#[test]
fn an_answer_sent_again_after_a_start_again_is_written_once_and_names_the_one_in_force() {
    let (mut before, _, item) = with_a_question(None);
    let target = format!("/v1/inbox/{item}/answer");
    let body = json!({"choice": 0});
    assert_eq!(send(&mut before, 1, &target, &body).0, 202);
    let texts = before.texts();
    let (mut again, _) = hubbed_over(texts);
    let (status, answer) = send(&mut again, 1, &target, &body);
    assert_eq!((status, &answer["error"]), (422, &json!("command_refused")));
    let answered = of_kind(&again, "needs_you.answered");
    assert_eq!(answered.len(), 1, "written once");
    let in_force = answered[0]["id"].as_str().expect("an id");
    let said = answer["message"].as_str().expect("words");
    assert!(said.contains(in_force), "{said}");
}

/// A deferral sent again to a daemon that started again leaves the item aside until the same time.
#[test]
fn a_deferral_sent_again_after_a_start_again_leaves_the_same_time() {
    let (mut before, clock, item) = with_a_question(None);
    let until = clock.now().checked_add(ms(60_000)).expect("a time");
    let target = format!("/v1/inbox/{item}/defer");
    let body = json!({"until": until});
    assert_eq!(send(&mut before, 1, &target, &body).0, 202);
    let texts = before.texts();
    let (mut again, later) = hubbed_over(texts);
    // The seed of the hub is that of the first, so at the same time it would draw the same ids.
    later.advance(ms(1_000));
    assert_eq!(one(&mut again, item).aside_until, Some(until));
    let (status, answer) = send(&mut again, 1, &target, &body);
    assert_eq!(status, 202, "{answer}");
    assert_eq!(one(&mut again, item).aside_until, Some(until));
}

/// The same rules over another project tree may reach another item, so they begin a new time: a rule of
/// a project takes nothing at once from a project that was put below it.
#[test]
fn a_rule_that_reaches_a_project_put_below_its_own_leaves_the_person_time() {
    let (mut hubbed, clock) = hubbed(true, None);
    asks(&mut hubbed);
    let asked = items(&mut hubbed).remove(0);
    let (shop, run) = (asked.project.expect("a project"), asked.run);
    let above = ProjectId::new(clock.now(), [8; RANDOM_BYTES]);
    let tree = |parent| {
        [(above, "clients", None), (shop, "shop", parent)].map(|(id, name, parent)| {
            Project::new(ProjectFields {
                id,
                name: name.parse().expect("a name"),
                parent,
                sealed: false,
            })
            .expect("a project")
        })
    };
    let over = |parent| {
        let rule = after_half_an_hour(Scope::Projects(vec![above]));
        Arc::new(in_force(vec![rule], &tree(parent)))
    };
    hubbed.hub.put_in_force(over(None));
    let (text, item) = recommending(&hubbed, &clock, run, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(5 * 60 * 60_000));
    assert!(one(&mut hubbed, item).rule_takes.is_none(), "the premise");
    hubbed.hub.put_in_force(over(Some(above)));
    let named = one(&mut hubbed, item).rule_takes.map(|takes| takes.at);
    assert_eq!(named, clock.now().checked_add(ms(15 * 60_000)));
}

/// A project narrows the list to the items of its runs and of the runs of the projects below it,
/// and the rules to those that hold in one of them: one that holds in a project alone, as a confirmed one
/// does, holds in none below it. An item of no run is in no project.
#[test]
fn a_project_narrows_the_items_and_the_rules_to_it_and_those_below_it() {
    let (mut hubbed, clock) = hubbed(true, None);
    asks(&mut hubbed);
    let shop = items(&mut hubbed)[0].project.expect("a project");
    let (above, beside) = (
        ProjectId::new(clock.now(), [8; RANDOM_BYTES]),
        ProjectId::new(clock.now(), [9; RANDOM_BYTES]),
    );
    let named = |id, name: &str, parent| {
        Project::new(ProjectFields {
            id,
            name: name.parse().expect("a name"),
            parent,
            sealed: false,
        })
        .expect("a project")
    };
    let tree = [
        named(above, "clients", None),
        named(beside, "media", None),
        named(shop, "shop", Some(above)),
    ];
    let mut world = (*hubbed.hub.world).clone();
    world.projects = vec![(None, tree.to_vec())];
    hubbed.hub.define(world, None);
    let (text, _) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    for (scope, in_shop) in [
        (Scope::Projects(vec![above]), 1),
        (Scope::Only(vec![above]), 0),
    ] {
        let rules = in_force(vec![after_half_an_hour(scope.clone())], &tree);
        hubbed.hub.put_in_force(Arc::new(rules));
        let mut held = |target: &str| {
            let (status, body) = get(&mut hubbed, target);
            assert_eq!(status, 200, "{target}: {body}");
            body["items"].as_array().map(Vec::len)
        };
        assert_eq!(held("/v1/inbox"), Some(2));
        assert_eq!(held("/v1/inbox/rules"), Some(1));
        for (project, inside, holds) in [(shop, 1, in_shop), (above, 1, 1), (beside, 0, 0)] {
            let items = held(&format!("/v1/inbox?project={project}"));
            assert_eq!(items, Some(inside), "the items of {project}");
            let rules = held(&format!("/v1/inbox/rules?project={project}"));
            assert_eq!(rules, Some(holds), "the rules of {project}, {scope:?}");
        }
    }
}
