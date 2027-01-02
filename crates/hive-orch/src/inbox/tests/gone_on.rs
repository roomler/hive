//! A session that the person started and that Hive goes on with: its permissions are asked on its stream and answered
//! in it, until the person takes it back into a terminal. Hive starts no second process on it then, and the hook
//! alone asks.

use hive_store::contract::catch_up;
use hive_store::log::fold::{Group, Parted as _};
use hive_store::projections::tree::Tree;

use super::streamed::{body, by_stream, says};
use super::*;

/// The call that asks.
const CALL: &str = "toolu-1";

/// The session 1 is resumed, as a hook says it.
fn taken(minute: i64, n: u8) -> String {
    taken_up(minute, n, 1)
}

/// The same of the session `s`.
pub(super) fn taken_up(minute: i64, n: u8, s: u8) -> String {
    text(
        event_id(minute, n),
        minute,
        At::Session(s),
        Value::Null,
        "session.resumed",
        json!({"rotation": null, "placement": null}),
    )
}

/// The same as Hive records it, by `actor`.
pub(super) fn goes_on(minute: i64, n: u8, actor: &Value) -> String {
    goes_on_in(1, minute, n, actor)
}

/// The same of the session `s`.
pub(super) fn goes_on_in(s: u8, minute: i64, n: u8, actor: &Value) -> String {
    let given = taken_up(minute, n, s);
    let by_hive = given.replace(r#""source":"hook""#, r#""source":"hive""#);
    assert_ne!(by_hive, given, "a hook said it before");
    let asked = by_hive.replace(r#""actor":null"#, &format!(r#""actor":{actor}"#));
    assert_eq!(asked == by_hive, actor.is_null(), "an actor is set");
    asked
}

/// The life of a session that the person started and closed: each step, and whether Hive's process is the last one on
/// it then.
fn life() -> [(&'static str, String, bool); 11] {
    [
        ("the person closed it", session_ended(1, 1), false),
        (
            "a stop was not carried out",
            goes_on(2, 1, &Value::Null),
            false,
        ),
        ("Hive goes on with it", goes_on(3, 2, &person()), true),
        ("its hook says so", taken(4, 3), true),
        ("its process ends", session_ended(5, 1), true),
        ("it is in a terminal again", taken(6, 4), false),
        ("and ends there", session_ended(7, 1), false),
        ("Hive goes on once more", goes_on(8, 5, &person()), true),
        ("the hook of that process", taken(9, 6), true),
        ("a terminal beside it", taken(10, 7), true),
        ("Hive's process ends alone", session_ended(11, 1), false),
    ]
}

/// The tree and the inbox give one answer at each step, whatever the order in which the events came.
#[test]
fn the_tree_and_the_inbox_say_the_same_of_whose_process_was_the_last() {
    let mut log = Vec::new();
    for (what, event, is_hives) in life() {
        log.push(event);
        let mut store = store();
        store.append(log.clone()).expect("the store takes the log");
        let mut tree = Tree::default();
        rebuild(&mut tree, &store.reader()).expect("the tree is built");
        assert_eq!(tree.launched(session(1)), is_hives, "the tree: {what}");
        let inbox = inbox_of(&log);
        assert_eq!(inbox.launched(session(1)), is_hives, "the inbox: {what}");
    }
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}

/// An item about the permission that the event `request` asks, or a question, in the turn or the session `place`.
fn item_of(minute: i64, n: u8, place: At, request: Option<EventId>) -> String {
    let kind = request.map_or_else(
        question,
        |request| json!({"kind": "permission", "request": request}),
    );
    raised(minute, n, place, kind, None)
}

/// The items that go, each with the event that took its cause away, and how many requests ask for an item.
fn goes(log: &[String]) -> (Vec<(NeedsYouId, EventId)>, usize) {
    let inbox = inbox_of(log);
    let goes = due(&inbox, at(20)).into_iter().map(|due| match due {
        Due::Withdraw { item, cause } => (item, cause),
        due => panic!("nothing else falls due: {due:?}"),
    });
    (goes.collect(), inbox.unasked().len())
}

/// A terminal was closed while the harness asked in it, and no end came. Where Hive goes on with the session, whoever
/// asked is gone: what it asked has ended, and the item goes. An answer to it would be given to nobody.
#[test]
fn what_a_terminal_asked_ends_where_hive_goes_on_with_the_session() {
    let request = request_id(2, 1, 1, Some(CALL));
    let asks = requested(2, 1, (1, 1), Some(CALL), "Bash");
    let asked = [
        asks.clone(),
        item_of(3, 1, At::Turn(1, 1), Some(request)),
        item_of(3, 2, At::Session(1), None),
    ];
    let and = |record: String| [asked.as_slice(), &[record]].concat();
    assert_eq!(goes(&asked), (vec![], 0), "both wait for the person");
    let alone = std::slice::from_ref(&asks);
    assert_eq!(goes(alone), (vec![], 1), "the premise");
    for (what, record) in [
        ("the process runs on", goes_on(5, 5, &Value::Null)),
        ("a hook names no process", taken(5, 5)),
    ] {
        assert_eq!(goes(&and(record)), (vec![], 0), "{what}");
    }
    let by_hive = goes_on(5, 5, &person());
    let gone = vec![(item(1), event_id(5, 5)), (item(2), event_id(5, 5))];
    let mut log = and(by_hive.clone());
    assert_eq!(goes(&log), (gone.clone(), 0), "look at Inbox::gone");
    assert_eq!(goes(&[by_hive, asks]), (vec![], 0), "nobody is asked of it");
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);

    // What Hive's own process asks behind the record waits.
    let again = request_id(6, 2, 1, Some("toolu-2"));
    let asks = requested(6, 2, (1, 2), Some("toolu-2"), "Bash");
    log.push(by_stream(&asks));
    log.push(item_of(7, 3, At::Turn(1, 2), Some(again)));
    log.push(item_of(7, 4, At::Session(1), None));
    assert_eq!(goes(&log), (gone, 0), "the later ones wait");
}

/// The process of Hive asks, and the person closes a terminal beside it. Its end is taken for that of the session, so
/// the item goes. Once Hive recorded that its process runs on, which waits for the answer all the while, the same
/// request is asked with another item.
#[test]
fn what_hives_process_asked_is_asked_again_once_its_end_is_taken_back() {
    let request = request_id(4, 1, 1, Some(CALL));
    let mut log = vec![
        session_ended(1, 1),
        goes_on(2, 90, &person()),
        taken(3, 91),
        by_stream(&requested(4, 1, (1, 1), Some(CALL), "Bash")),
        item_of(4, 1, At::Turn(1, 1), Some(request)),
        taken(5, 92),
        session_ended(6, 1),
    ];
    let end = event_id(6, 221);
    assert_eq!(
        goes(&log),
        (vec![(item(1), end)], 0),
        "the end of one of them"
    );
    // That a later process of Hive runs on says nothing of the one that asked.
    let later = [goes_on(9, 94, &person()), goes_on(10, 95, &Value::Null)];
    let later = [log.as_slice(), &later].concat();
    assert_eq!(goes(&later), (vec![(item(1), end)], 0), "it stays gone");
    log.push(withdrawn(6, 1, end));
    assert_eq!(goes(&log), (vec![], 0), "nobody is asked again yet");
    log.push(goes_on(7, 93, &Value::Null));
    let inbox = inbox_of(&log);
    let asked = permissions(&inbox);
    let of: Vec<_> = (asked.iter())
        .map(|raise| (raise.id, &raise.kind))
        .collect();
    let about = NeedsYouKind::Permission { request };
    assert_eq!(of, [(Id::Made, &about)], "look at Inbox::stands and reask");
    log.push(item_of(8, 2, At::Turn(1, 1), Some(request)));
    assert_eq!(goes(&log), (vec![], 0), "one item is enough");
    let inbox = inbox_of(&log);
    let waiting: Vec<_> = (inbox.waiting().iter()).map(|one| one.raised.id).collect();
    assert_eq!(waiting, [item(2)]);
    assert!(inbox.launched(session(1)), "the answer goes into it");
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);

    // Its own end, or a later process of Hive, leaves nobody that waits.
    for (what, record) in [
        ("it ended", session_ended(9, 1)),
        ("Hive started another one", goes_on(9, 94, &person())),
    ] {
        let log = [log.as_slice(), &[record, goes_on(10, 95, &Value::Null)]].concat();
        let ended = inbox_of(&log).ended(inbox.request(request).expect("it is held"));
        let is_back = what == "it ended";
        assert_eq!(ended.is_none(), is_back, "{what}");
    }
}

/// The fold forgets the items of a session that closed while another one of it waits. What became of them nobody knows
/// then, so the request of one is not asked once more by what comes later.
#[test]
fn a_request_whose_item_the_fold_forgot_is_not_asked_again() {
    let request = request_id(2, 1, 1, Some(CALL));
    let log = vec![
        goes_on(1, 90, &person()),
        by_stream(&requested(2, 1, (1, 1), Some(CALL), "Bash")),
        item_of(2, 1, At::Turn(1, 1), Some(request)),
        item_of(3, 2, At::Session(1), None),
        withdrawn(4, 1, event_id(1, 90)),
    ];
    let mut store = store();
    store.append(log).expect("the store takes the log");
    let mut inbox = Inbox::new();
    let read = rebuild(&mut inbox, &store.reader()).expect("the inbox is built");
    let mut group = Group::of(RunId::new(at(0), random(9, 1)));
    group.sessions.insert(session(1));
    inbox.forget(&group);
    assert!(
        inbox.entry(item(1)).is_none(),
        "the premise: it is forgotten"
    );
    assert!(inbox.entry(item(2)).is_some(), "the premise: one waits");
    let more = vec![goes_on(5, 91, &Value::Null)];
    store.append(more).expect("the store takes one more");
    catch_up(&mut inbox, &store.reader(), read.as_ref()).expect("it reads on");
    assert!(inbox.request(request).is_some(), "the premise: it is held");
    assert_eq!(inbox.unasked().len(), 0, "look at Inbox::is_asked_about");
}

/// An answer that was not given yet as the end came is to be given again once that end is taken back. What a hook
/// asked is that of another process, which is gone.
#[test]
fn an_answer_waits_on_where_hives_process_does() {
    for (by_hives, is_back) in [(true, true), (false, false)] {
        let request = request_id(4, 1, 1, Some(CALL));
        let asks = requested(4, 1, (1, 1), Some(CALL), "Bash");
        let asks = if by_hives { by_stream(&asks) } else { asks };
        let mut log = vec![
            goes_on(2, 90, &person()),
            asks,
            item_of(4, 1, At::Turn(1, 1), Some(request)),
            answered(5, 1, person(), 0),
            session_ended(6, 1),
        ];
        assert!(inbox_of(&log).answered().is_empty(), "its session ended");
        log.push(goes_on(7, 93, &Value::Null));
        let inbox = inbox_of(&log);
        assert_eq!(inbox.answered().len(), usize::from(is_back), "{by_hives}");
        assert!(inbox.unasked().is_empty(), "it was answered");
        check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
    }
}

/// One permission is asked by the hook and on the stream. While Hive's process runs the session there is one item, of
/// the stream, and its answer goes into the session. In a terminal the hook's word is all there is, and the person
/// answers there.
#[test]
fn a_permission_is_asked_by_whoever_runs_the_session() {
    let asks = |minute, n| {
        let request = request_id(minute, n, 1, Some(CALL));
        let hook = [
            requested(minute, n, (1, n), Some(CALL), "Bash"),
            says(minute, request, (1, n), Source::Hook, &body(1)),
        ];
        (request, hook)
    };
    let raised = |log: &[String]| -> Vec<EventId> {
        (permissions(&inbox_of(log)).into_iter())
            .filter_map(|raise| match raise.kind {
                NeedsYouKind::Permission { request } => Some(request),
                _ => None,
            })
            .collect()
    };
    let steps = |n: usize| life().into_iter().take(n).map(|(_, event, _)| event);

    let (request, hook) = asks(4, 1);
    let held: Vec<String> = steps(4).chain(hook).collect();
    assert_eq!(raised(&held), [], "nobody answers to the hook alone");
    let stream = by_stream(&requested(4, 1, (1, 1), Some(CALL), "Bash"));
    let held: Vec<String> = held.into_iter().chain([stream]).collect();
    assert_eq!(raised(&held), [request], "one item");

    let (request, hook) = asks(6, 2);
    let taken: Vec<String> = steps(6).chain(hook).collect();
    assert_eq!(raised(&taken), [request], "the hook asks in a terminal");
}
