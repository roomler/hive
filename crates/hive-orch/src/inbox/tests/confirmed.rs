//! What the log says of the confirmations of the standing rules.

use std::collections::BTreeMap;

use hive_core::name::RuleName;
use hive_core::needs::LapseCause;

use super::super::confirm::given::{Confirmation, Counts};
use super::*;

/// The hash of the rules that the tests confirm, one for each `n`.
fn spelled(n: u8) -> String {
    format!("sha256:{}", format!("{n:02x}").repeat(32))
}

pub(super) fn confirmed(minute: i64, n: u8) -> String {
    text(
        event_id(minute, n),
        minute,
        At::Installation,
        person(),
        "needs_you.rules_confirmed",
        json!({ "rules": spelled(n) }),
    )
}

/// The rules `rules` of the confirmation `of` lapse.
pub(super) fn lapsed(minute: i64, n: u8, of: EventId, rules: &[&str], because: Value) -> String {
    text(
        event_id(minute, n),
        minute,
        At::Installation,
        Value::Null,
        "needs_you.rules_lapsed",
        json!({"confirmation": of, "project": null, "rules": rules, "because": because}),
    )
}

pub(super) fn taken_out() -> Value {
    json!({"kind": "taken_out"})
}

/// The node on which every event of these tests happened.
pub(super) fn own() -> NodeId {
    NodeId::new(at(0), random(1, 1))
}

/// The same event on another node.
pub(super) fn elsewhere(text: &str) -> String {
    let other = NodeId::new(at(0), random(1, 2));
    let text = text.replace(&own().to_string(), &other.to_string());
    assert!(text.contains(&other.to_string()), "{text}");
    text
}

/// The inbox of a log, whether this build reads each text or not.
fn read(log: &[String]) -> Inbox {
    let mut store = store();
    store.append(log.to_vec()).expect("the store takes the log");
    let mut inbox = Inbox::new();
    rebuild(&mut inbox, &store.reader()).expect("the inbox is built");
    inbox
}

fn last(log: &[String]) -> Option<Confirmation> {
    inbox_of(log).confirmed(own())
}

fn name(text: &str) -> RuleName {
    text.parse().expect("a name")
}

#[test]
fn the_last_confirmation_counts_with_what_lapsed_from_it() {
    assert_eq!(last(&[]), None, "nobody confirmed any rules");
    let (first, second) = (event_id(1, 1), event_id(5, 2));
    let went = json!({"kind": "asking_rule_went", "rule": "never", "project": null});
    let log = [
        confirmed(1, 1),
        lapsed(2, 3, first, &["tests"], taken_out()),
        // The first cause of a rule is the one that the person is told.
        lapsed(3, 4, first, &["tests", "later"], went.clone()),
    ];
    let given = last(&log).expect("a confirmation");
    let went = LapseCause::AskingRuleWent {
        rule: name("never"),
        project: None,
    };
    assert_eq!((given.event, given.at), (first, at(1)));
    assert_eq!(given.rules.as_str(), spelled(1));
    assert_eq!(
        given.lapsed,
        BTreeMap::from([
            (name("tests"), LapseCause::TakenOut {}),
            (name("later"), went)
        ])
    );

    let mut log = log.to_vec();
    log.push(confirmed(5, 2));
    // A lapse names its confirmation, so one of the first says nothing of the second.
    log.push(lapsed(6, 5, first, &["later"], taken_out()));
    let given = last(&log).expect("a confirmation");
    assert_eq!((given.event, given.lapsed), (second, BTreeMap::new()));
}

/// Hive alone writes a confirmation. An adapter that said one would let a harness confirm.
#[test]
fn what_another_source_says_confirms_nothing() {
    let hook = confirmed(1, 1).replace(r#""source":"hive""#, r#""source":"hook""#);
    assert!(hook.contains("hook"), "{hook}");
    assert_eq!(read(&[hook]).confirmed(own()), None);
}

/// The person confirms the rules that the files of one node declare. Another node has files of its
/// own, and its confirmations reach this one with the log.
#[test]
fn a_confirmation_counts_on_its_own_node_alone() {
    let log = [confirmed(1, 1), elsewhere(&confirmed(5, 2))];
    let inbox = inbox_of(&log);
    let given = inbox.confirmed(own()).expect("a confirmation");
    assert_eq!(
        given.event,
        event_id(1, 1),
        "the person confirmed rules on another node, and they count on this one"
    );
    let other = NodeId::new(at(0), random(1, 2));
    let given = inbox.confirmed(other).expect("a confirmation");
    assert_eq!(given.event, event_id(5, 2));
    let none = NodeId::new(at(0), random(1, 3));
    assert_eq!(inbox.confirmed(none), None);
    let counts = [own(), other, none].map(|node| inbox.confirmation_counts(node));
    let after = |minute| Counts::After(at(minute));
    assert_eq!(counts, [after(1), after(5), Counts::Always]);

    let later = |text: &str| text.replace(r#""version":1"#, r#""version":2"#);
    let unread = later(&elsewhere(&confirmed(3, 2)));
    assert!(
        read(&[confirmed(1, 1), unread]).confirmed(own()).is_some(),
        "what another node wrote in a later version says nothing of this one"
    );
    let of_nobody = later(&confirmed(3, 2)).replace(&own().to_string(), "none");
    assert_eq!(
        read(&[confirmed(1, 1), of_nobody]).confirmed(own()),
        None,
        "an event that does not say its node may be of this one"
    );
}

/// A later build may have written an event that this one does not read. It may say that the rules
/// were confirmed anew or that some lapsed, so this build takes none of them as confirmed.
#[test]
fn an_event_that_this_build_does_not_read_holds_back_every_confirmation_before_it() {
    let later = |text: String| text.replace(r#""version":1"#, r#""version":2"#);
    let read = |log: &[String]| read(log).confirmed(own()).map(|given| given.event);
    let first = event_id(1, 1);
    let unread = [
        later(confirmed(3, 2)),
        later(lapsed(3, 2, first, &["tests"], taken_out())),
    ];
    for unread in unread {
        let log = [confirmed(1, 1), unread.clone()];
        assert_eq!(
            read(&log),
            None,
            "an event of a later build may take a confirmation back, and it still counts: {unread}"
        );
        assert_eq!(
            super::confirmed::read(&log).confirmation_counts(own()),
            Counts::After(at(3)),
            "a new confirmation is written before the event that holds back what comes before it, so it would not count"
        );
        let again = [log[0].clone(), unread, confirmed(4, 3)];
        assert_eq!(read(&again), Some(event_id(4, 3)), "one after it counts");
    }
    // The time alone does not say which of two events of one moment came first.
    let at_once = [confirmed(3, 9), later(confirmed(3, 2))];
    assert_eq!(
        read(&at_once),
        None,
        "it happened in the same moment and may be the later one"
    );
}

/// An event of a later build may not say in words of this one when it happened. Then no time is one
/// after it, and a confirmation that this build wrote would count for nothing without a word.
#[test]
fn a_confirmation_never_counts_beside_an_event_that_does_not_say_its_time() {
    let later = |text: String| text.replace(r#""version":1"#, r#""version":2"#);
    let when = |text: &str| -> String {
        let read: Value = serde_json::from_str(text).expect("an event");
        read["at"].as_str().expect("a time").to_owned()
    };
    let unread = later(confirmed(3, 2));
    let unread = unread.replace(&when(&unread), "at some time");
    let counts = |log: &[String]| {
        let inbox = super::confirmed::read(log);
        let nodes = [own(), NodeId::new(at(0), random(1, 2))];
        nodes.map(|node| inbox.confirmation_counts(node))
    };
    let log = [confirmed(1, 1), unread.clone(), confirmed(9, 3)];
    assert_eq!(
        read(&log).confirmed(own()),
        None,
        "an event that may be later takes the confirmation back, and it still counts"
    );
    assert_eq!(
        counts(&log),
        [Counts::Never, Counts::Always],
        "no time is said to be late enough, and the person confirms in vain"
    );
    let log = [confirmed(1, 1), elsewhere(&unread)];
    assert_eq!(
        counts(&log),
        [Counts::After(at(1)), Counts::Never],
        "it is an event of the other node"
    );
}

#[test]
fn the_confirmations_keep_the_order_of_arrival_rule() {
    let first = event_id(1, 1);
    let log = [
        lapsed(3, 4, first, &["later", "tests"], json!({"kind": "changed"})),
        confirmed(1, 1),
        lapsed(2, 3, first, &["tests"], taken_out()),
        confirmed(5, 2),
    ];
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}
