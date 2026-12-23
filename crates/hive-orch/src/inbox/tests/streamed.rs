//! What asks for a permission in a session that Hive launched: the stream of the session alone, whose
//! request is the one that an answer goes to. The hook of the same session names no call, so its
//! request may stand under the id of another call, with the words of its own.

use hive_core::body::BodyRef;
use hive_store::log::fold::{Group, Parted as _};
use serde_json::{Value, json};

use super::*;

/// The call that is made first, which the stream asks for last.
const FIRST: &str = "toolu-1";
/// The call that is made beside it.
const SECOND: &str = "toolu-2";

/// A body that differs by `n`.
pub(super) fn body(n: u8) -> BodyRef {
    serde_json::from_value(json!(format!("sha256:{n:064x}"))).expect("a reference")
}

/// The event as the stream of a launched session gives it.
pub(super) fn by_stream(text: &str) -> String {
    let given = text.replace(r#""source":"hook""#, r#""source":"launch_stream""#);
    assert_ne!(given, text, "a hook gave it before");
    given
}

/// The report of `source` on a request, which says that it asks what `asked` holds.
pub(super) fn says(
    minute: i64,
    about: EventId,
    (s, t): (u8, u8),
    source: Source,
    asked: &BodyRef,
) -> String {
    let id = EventId::reported(&ReportKey {
        about,
        kind: KindName::of::<Reported>(),
        source: source.clone(),
    });
    let said = text(
        id,
        minute,
        At::Turn(s, t),
        Value::Null,
        "permission.reported",
        json!({"about": about, "on": {"kind": "requested", "asked": asked}}),
    );
    if source == Source::Hook {
        said
    } else {
        by_stream(&said)
    }
}

/// `log` with `more` after it.
pub(super) fn with(log: &[String], more: &[String]) -> Vec<String> {
    [log, more].concat()
}

/// The requests that ask for an item after `log`, each with the body that the item shows of its call,
/// in the order of the requests.
fn asked(log: &[String]) -> Vec<(EventId, Option<BodyRef>)> {
    let raises = permissions(&inbox_of(log));
    raises
        .into_iter()
        .map(|raise| {
            let NeedsYouKind::Permission { request } = raise.kind else {
                panic!("a permission: {raise:?}");
            };
            let Question::Permission { asked, .. } = raise.question else {
                panic!("the question of a permission: {raise:?}");
            };
            (request, asked)
        })
        .collect()
}

/// In a session that the person started no stream asks, and the hook's word is all there is.
#[test]
fn the_hook_asks_in_a_session_of_the_person_and_in_none_that_hive_launched() {
    let request = request_id(1, 1, 1, Some(FIRST));
    let by_hook = [
        requested(1, 1, (1, 1), Some(FIRST), "Bash"),
        requested(2, 2, (1, 1), None, "Bash"),
        says(1, request, (1, 1), Source::Hook, &body(1)),
    ];
    let bare = request_id(2, 2, 1, None);
    assert_eq!(asked(&by_hook), [(request, Some(body(1))), (bare, None)]);
    assert_eq!(asked(&with(&[launched(0, 1)], &by_hook)), []);
}

/// Where the hook told the call, its request and that of the stream are one event, whichever came first.
/// The item is raised once, and it shows what the stream says.
#[test]
fn the_request_of_the_stream_stands_in_place_of_that_of_the_hook() {
    let request = request_id(1, 1, 1, Some(FIRST));
    let hook = [
        requested(1, 1, (1, 1), Some(FIRST), "Bash"),
        says(1, request, (1, 1), Source::Hook, &body(1)),
    ];
    let stream = [by_stream(&requested(2, 1, (1, 1), Some(FIRST), "Bash"))];
    let started = [launched(0, 1)];
    for log in [
        [started.as_slice(), &hook, &stream].concat(),
        [started.as_slice(), &stream, &hook].concat(),
    ] {
        assert_eq!(asked(&log), [(request, None)], "not the words of the hook");
        let said = says(2, request, (1, 1), Source::LaunchStream, &body(2));
        let log = with(&log, &[said]);
        assert_eq!(asked(&log), [(request, Some(body(2)))]);
        check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
    }
}

/// Two calls of one tool, of which the first is asked for later. While it alone stands, the hook gives
/// the words of the second under its id. No item shows them as the first call's, neither before the
/// stream asks for that nor after.
#[test]
fn of_two_calls_side_by_side_each_item_shows_its_own() {
    let first = request_id(1, 1, 1, Some(FIRST));
    let second = request_id(1, 1, 1, Some(SECOND));
    let ask = |minute, call, about, shown| {
        [
            by_stream(&requested(minute, 1, (1, 1), Some(call), "Bash")),
            says(minute, about, (1, 1), Source::LaunchStream, &body(shown)),
        ]
    };
    let log = [
        launched(0, 1),
        called(0, 1, (1, 1), Some(FIRST), "Bash"),
        requested(1, 1, (1, 1), Some(FIRST), "Bash"),
        says(1, first, (1, 1), Source::Hook, &body(2)),
        called(1, 2, (1, 1), Some(SECOND), "Bash"),
    ];
    assert_eq!(asked(&log), []);
    let log = with(&log, &ask(2, SECOND, second, 2));
    assert_eq!(asked(&log), [(second, Some(body(2)))]);
    let log = with(&log, &ask(3, FIRST, first, 1));
    assert_eq!(
        asked(&log),
        [(second, Some(body(2))), (first, Some(body(1)))]
    );
    check_order_of_arrival(store, Inbox::new, Clone::clone, &log);
}

/// The fold forgets a session whose items no longer wait, and nothing of its stream outlives it: the
/// daemon runs for months, and each session that it launched would leave its marks.
#[test]
fn a_session_that_the_fold_forgets_leaves_no_mark_of_its_stream() {
    let request = request_id(1, 1, 1, Some(FIRST));
    let mut inbox = inbox_of(&[
        launched(0, 1),
        by_stream(&requested(1, 1, (1, 1), Some(FIRST), "Bash")),
        says(1, request, (1, 1), Source::LaunchStream, &body(1)),
        session_ended(2, 1),
    ]);
    assert_ne!(inbox, Inbox::new());
    let mut group = Group::of(RunId::new(at(0), random(9, 1)));
    group.sessions.insert(session(1));
    inbox.forget(&group);
    assert_eq!(inbox, Inbox::new());
}
