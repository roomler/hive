//! The items about a secret that reached a model: one for a secret and a session, however often it was
//! found.

use hive_core::handle::{Handle, PatternName, SecretRef};
use hive_core::id::ProjectId;

use super::super::exposed::{Reached, item as about};
use super::super::source::{SECRET_OPTIONS, secrets};
use super::*;

pub(super) const HANDLE: &str = "vault:shop/db";

pub(super) fn handle(name: &str) -> SecretRef {
    SecretRef::Handle {
        handle: Handle::try_from(name.to_owned()).unwrap(),
    }
}

fn pattern(name: &str, project: Option<ProjectId>) -> SecretRef {
    SecretRef::Pattern {
        pattern: name.parse::<PatternName>().unwrap(),
        project,
    }
}

/// The result of a call of `Read` in the session `s`, in which `secret` was found.
pub(super) fn in_a_result(minute: i64, n: u8, s: u8, secret: &SecretRef) -> String {
    text(
        event_id(minute, n),
        minute,
        At::Turn(s, 1),
        Value::Null,
        "secret.exposed",
        json!({"secret": secret, "harness_id": format!("toolu_{n}"), "tool": "Read"}),
    )
}

/// What passed the door `door` at `place`, in which `secret` was found, or for which nothing was looked.
pub(super) fn passed(
    minute: i64,
    n: u8,
    place: At,
    door: &str,
    secret: Option<&SecretRef>,
) -> String {
    text(
        event_id(minute, n),
        minute,
        place,
        Value::Null,
        "secret.passed",
        json!({"door": {"kind": door}, "secret": secret, "event": null}),
    )
}

/// What the sanitizer caught at the door `door` in a turn, on which it did `action`.
pub(super) fn caught(
    (minute, n): (i64, u8),
    (s, t): (u8, u8),
    door: &Value,
    action: &str,
    secret: &SecretRef,
) -> String {
    text(
        event_id(minute, n),
        minute,
        At::Turn(s, t),
        Value::Null,
        "secret.caught",
        json!({"secret": secret, "door": door, "action": action}),
    )
}

/// The raise of the item about `secret` in the session `s`, as the daemon writes it.
pub(super) fn raised_for(minute: i64, n: u8, s: u8, secret: &SecretRef) -> String {
    let option = json!({"text": BODY, "then": BODY});
    text(
        event_id(minute, n),
        minute,
        At::Session(s),
        Value::Null,
        "needs_you.raised",
        json!({"id": about(session(s), secret), "kind": {"kind": "secret", "secret": secret},
            "question": BODY, "options": [option.clone(), option], "recommended": null, "deadline": null}),
    )
}

/// The ids of the items to raise.
fn to_raise(inbox: &Inbox) -> Vec<NeedsYouId> {
    secrets(inbox).into_iter().map(|(id, _)| id).collect()
}

#[test]
fn a_secret_that_is_found_twenty_times_in_a_session_raises_one_item_that_counts() {
    let db = handle(HANDLE);
    let id = about(session(1), &db).unwrap();
    let mut log: Vec<String> = (1..=19).map(|n| in_a_result(n.into(), n, 1, &db)).collect();
    log.push(passed(20, 20, At::Session(1), "typed_prompt", Some(&db)));
    let inbox = inbox_of(&log);
    let raises = secrets(&inbox);
    assert_eq!(to_raise(&inbox), [id]);
    let first = &raises[0].1;
    assert_eq!(first.secret, db);
    assert_eq!(first.reached, Reached::Result(external("Read")));
    assert_eq!((first.session, first.turn), (session(1), Some(turn(1))));
    // Once an event raised it nothing is raised again, and the item counts on.
    log.push(raised_for(21, 21, 1, &db));
    assert_eq!(to_raise(&inbox_of(&log)), []);
    assert_eq!(inbox_of(&log).entry(id).unwrap().found, 20);
    log.push(in_a_result(22, 22, 1, &db));
    let inbox = inbox_of(&log);
    assert_eq!(to_raise(&inbox), []);
    let entry = inbox.entry(id).unwrap();
    assert_eq!((entry.found, entry.state()), (21, State::Open));
    assert_eq!(inbox.waiting(), [entry]);
    // The item of another kind counts nothing.
    let other = inbox_of(&[raised(1, 1, At::Session(1), question(), None)]);
    assert_eq!(other.entry(item(1)).unwrap().found, 0);
}

#[test]
fn each_secret_and_each_session_has_an_item_of_its_own_in_the_order_they_were_found() {
    let project = |n| Some(ProjectId::new(at(0), random(8, n)));
    let (db, token) = (handle(HANDLE), pattern("token", None));
    let of_one = pattern("token", project(1));
    let of_two = pattern("token", project(2));
    let log = [
        in_a_result(5, 1, 1, &token),
        in_a_result(4, 2, 2, &db),
        passed(3, 3, At::Turn(1, 1), "typed_prompt", Some(&db)),
        in_a_result(6, 4, 1, &of_one),
        in_a_result(7, 5, 1, &of_two),
        passed(8, 6, At::Session(3), "stored", Some(&db)),
    ];
    let inbox = inbox_of(&log);
    let is: Vec<_> = [
        (1, &db),
        (2, &db),
        (1, &token),
        (1, &of_one),
        (1, &of_two),
        (3, &db),
    ]
    .map(|(s, secret)| about(session(s), secret).unwrap())
    .into();
    assert_eq!(to_raise(&inbox), is);
    let reached: Vec<Reached> = (secrets(&inbox).into_iter())
        .map(|(_, exposure)| exposure.reached)
        .collect();
    assert_eq!(
        (&reached[0], &reached[5]),
        (&Reached::Prompt, &Reached::Stored)
    );
}

/// A value of the vault in the input of a call is known to the model that wrote it, whether the call was
/// refused or ran. What was caught before a model read it raises nothing, nor does a pattern in an input.
#[test]
fn a_value_that_a_model_wrote_into_a_call_raises_an_item() {
    let (db, token) = (handle(HANDLE), pattern("token", None));
    let call = |kind| json!({"kind": kind, "harness_id": "toolu_1", "tool": "Bash"});
    let (refused, ran) = (call("tool_call"), json!({"kind": "stored"}));
    for (door, action) in [(&refused, "refused"), (&ran, "replaced")] {
        let inbox = inbox_of(&[caught((1, 1), (1, 1), door, action, &db)]);
        assert_eq!(
            to_raise(&inbox),
            [about(session(1), &db).unwrap()],
            "{door}"
        );
        let first = &secrets(&inbox)[0].1;
        assert_eq!((&first.reached, &first.secret), (&Reached::Input, &db));
    }
    let (prompt, composed) = (json!({"kind": "typed_prompt"}), json!({"kind": "composed"}));
    let nothing = [
        caught((1, 1), (1, 1), &refused, "refused", &token),
        caught((2, 1), (1, 1), &ran, "masked", &token),
        caught((3, 1), (1, 1), &prompt, "held", &db),
        caught((4, 1), (1, 1), &composed, "replaced", &db),
        caught((5, 1), (1, 1), &call("harness_result"), "replaced", &db),
        caught((6, 1), (1, 1), &call("connector_result"), "replaced", &db),
    ];
    assert_eq!(to_raise(&inbox_of(&nothing)), []);
}

#[test]
fn what_nobody_looked_for_and_what_names_no_session_raises_nothing() {
    let log = [
        passed(1, 1, At::Turn(1, 1), "typed_prompt", None),
        passed(2, 2, At::Installation, "stored", Some(&handle(HANDLE))),
    ];
    assert_eq!(to_raise(&inbox_of(&log)), []);
}

/// An item that the person closed is not raised again by what is found later in the same session.
#[test]
fn an_item_that_was_answered_is_not_raised_again() {
    let db = handle(HANDLE);
    let id = about(session(1), &db).unwrap();
    let answered = text(
        event_id(3, 3),
        3,
        At::Session(1),
        person(),
        "needs_you.answered",
        json!({"item": id, "choice": 0, "text": null}),
    );
    // The answer alone is no raise.
    let without = [in_a_result(1, 1, 1, &db), answered.clone()];
    assert_eq!(to_raise(&inbox_of(&without)), [id]);
    let log = [
        in_a_result(1, 1, 1, &db),
        raised_for(2, 2, 1, &db),
        answered,
        in_a_result(4, 4, 1, &db),
    ];
    let inbox = inbox_of(&log);
    assert_eq!(to_raise(&inbox), []);
    let entry = inbox.entry(id).unwrap();
    assert!(matches!(entry.state(), State::Answered(_)));
    assert_eq!(entry.found, 2);
}

/// Every name that the contract takes makes an id, the longest too, and none is that of a call.
#[test]
fn every_secret_has_an_id_and_none_is_that_of_a_call() {
    // Three characters a name, so that the handle is as long as one may be.
    let longest = format!("vault:s{}", "/ab".repeat((Handle::MAX_LEN - 7) / 3));
    assert_eq!(longest.len(), Handle::MAX_LEN);
    let project = Some(ProjectId::new(at(0), random(8, 1)));
    let secrets = [
        handle(HANDLE),
        handle(&longest),
        pattern(&"p".repeat(64), project),
        pattern("token", None),
        pattern("taken", None),
    ];
    let mut ids: Vec<_> = (secrets.iter())
        .map(|secret| about(session(1), secret).expect("an id"))
        .collect();
    ids.push(NeedsYouId::derived(session(1), &external("token")));
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), secrets.len() + 1);
}

#[test]
fn an_item_about_a_secret_offers_what_the_person_does() {
    let words = SECRET_OPTIONS.map(|(text, _)| text);
    assert_eq!(words, ["rotated", "leave it"]);
}

#[test]
fn what_was_found_keeps_the_order_of_arrival_rule() {
    let (db, token) = (handle(HANDLE), pattern("token", None));
    let log = [
        in_a_result(1, 1, 1, &db),
        in_a_result(2, 2, 1, &db),
        raised_for(2, 3, 1, &db),
        in_a_result(3, 4, 2, &db),
        in_a_result(4, 5, 1, &token),
        passed(5, 6, At::Turn(2, 1), "typed_prompt", Some(&token)),
        raised_for(6, 7, 2, &token),
    ];
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}
