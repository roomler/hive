//! Events of which the content is lost with their rows, after the end of their session: the session
//! is taken to have gone on, where nothing that is still known of the event says otherwise.

use hive_core::strategy::{ONLY_HIVE, examples};
use serde_json::Value;

use super::*;

/// Where such an event is taken.
const LOST: &str = "Tree::take_lost in crates/hive-store/src/projections/tree/mod.rs";

/// When the run that Hive opened around the session closes, in the second of its end.
const CLOSED: u64 = 10 + CLOSE_AFTER_MS / 1000;

/// The text that stands for the row of an event of which these fields of the envelope are known.
pub(super) fn lost(text: &str, known: &[&str]) -> String {
    let event: Value = serde_json::from_str(text).expect("an event is JSON");
    let mut stands = format!(
        r#"{{"row_damaged":{{"change":1,"why":"its text is no JSON"}},"id":{}"#,
        event["id"]
    );
    for name in known {
        stands.push_str(&format!(r#","{name}":{}"#, event[*name]));
    }
    stands.push('}');
    stands
}

/// What puts an event of a session into the log.
type Says = fn(&mut Log, Ids);

/// A session that ended, in a run that closed after it.
fn closed(name: &str) -> (Log, Ids) {
    let mut log = Log::new();
    let ids = log.by_hand(0, name);
    log.turn(1, ids);
    log.end(10, ids, EndCause::Closed {}, Source::Hook);
    log.run_ended(CLOSED, ids.0, RunOutcome::Closed);
    (log, ids)
}

fn session(tree: &Tree, ids: Ids) -> &Session {
    tree.sessions.get(&ids.2).expect("the session")
}

/// Whether a session shows no end. Its agent and its run then show none either.
fn is_open(texts: &[String], ids: Ids) -> bool {
    let (tree, activity) = both(texts);
    let last = tree.states(ids.2, &activity).pop().expect("a state");
    let ends = [
        tree.run(ids.0).expect("the run").end.is_some(),
        tree.agent(ids.1).expect("the agent").agent.end.is_some(),
        last.state == State::Ended,
    ];
    let ended = session(&tree, ids).end.is_some();
    assert_eq!(last.state == State::Ended, ended, "{LOST}");
    assert!(ended || ends == [false; 3], "{ends:?}: {LOST}");
    !ended
}

/// The tree that takes the events one after the other is the one that is built of all of them.
fn is_kept_up(texts: &[String]) {
    let mut follower = Follower::new();
    for text in texts {
        follower.take(core::slice::from_ref(text));
    }
    assert!(follower.tree == both(texts).0, "{LOST}");
}

/// The last event of a session is lost. The more of it is known the more it says: by a turn the
/// session went on, and by an end, a reading or a report it did not. Where its kind is lost, it may
/// have been a turn.
#[test]
fn a_session_with_a_lost_event_after_its_end_went_on() {
    let whole: [(&str, Says); 5] = [
        ("a turn", |log, ids| log.turn(CLOSED + 20, ids)),
        ("a resume", |log, ids| log.resumed(CLOSED + 20, ids, None)),
        ("a reading", |log, ids| log.read(CLOSED + 20, ids)),
        ("an end", |log, ids| {
            log.end(CLOSED + 20, ids, EndCause::Closed {}, Source::Hook);
        }),
        ("a report", |log, ids| {
            log.report(
                CLOSED + 20,
                ids,
                Source::Hook,
                on(Some("model-one"), None, None),
            );
        }),
    ];
    let envelope = ["at", "source", "run", "agent", "session"];
    for (what, write) in whole {
        let goes_on = ["a turn", "a resume"].contains(&what);
        let (mut log, ids) = closed("lost");
        write(&mut log, ids);
        let whole = log.texts.pop().expect("a text");
        let after =
            |text: String| -> Vec<String> { log.texts.iter().cloned().chain([text]).collect() };
        assert_eq!(
            is_open(&after(whole.clone()), ids),
            goes_on,
            "{what} that reads"
        );
        for (known, opens) in [
            (
                &["at", "source", "kind", "run", "agent", "session"][..],
                goes_on,
            ),
            (&["at", "kind", "session"][..], goes_on),
            (&["kind", "session"][..], goes_on),
            (&["kind", "run", "session"][..], goes_on),
            (&envelope[..], true),
            (&["session"][..], true),
            (&["source", "session"][..], true),
            // Of no session, it says nothing of one.
            (&["at", "source", "kind", "run", "agent"][..], false),
        ] {
            let stands = lost(&whole, known);
            assert_eq!(
                is_open(&after(stands), ids),
                opens,
                "{what}, {known:?}: {LOST}"
            );
        }
        let texts = after(lost(&whole, &envelope));
        check_order_of_arrival(store, Tree::default, Tree::clone, &texts);
        // An event of a later build says something, which nobody here can read.
        let kind = serde_json::from_str::<Value>(&whole).expect("JSON")["kind"].to_string();
        let later = whole.replacen(&kind, r#""later.mark""#, 1);
        assert!(
            !is_open(&after(later.clone()), ids),
            "{what} of a later build"
        );
        let texts = after(lost(&later, &["at", "kind", "session"]));
        assert!(
            !is_open(&texts, ids),
            "{what} of a later build, lost: {LOST}"
        );
    }
}

/// Without its time an event stands after the ends that the log holds before it, and before those
/// that the log holds after it. So the session is open where it comes after the end, which takes the
/// close of the run back, and the end of a session that comes after it stands.
#[test]
fn a_lost_event_without_a_time_stands_at_its_place_in_the_log() {
    let (mut log, ids) = closed("lost-place");
    log.turn(5, ids);
    let stands = lost(&log.texts.pop().expect("a text"), &["kind", "session"]);
    let end = (log.texts.iter())
        .position(|text| text.contains(session::Ended::NAME))
        .expect("the end of the session");
    for place in 0..=log.texts.len() {
        let mut texts = log.texts.clone();
        texts.insert(place, stands.clone());
        assert_eq!(
            is_open(&texts, ids),
            place > end,
            "{place} and {end}: {LOST}"
        );
    }
    // The end that comes after it stands.
    log.texts.push(stands);
    log.end(CLOSED + 30, ids, EndCause::Closed {}, Source::Hook);
    let (tree, _) = both(&log.texts);
    let end = session(&tree, ids).end.clone();
    assert_eq!(end.map(|end| end.at), Some(time(CLOSED + 30)), "{LOST}");
}

/// Of several lost events of a session without a time the last one counts, whatever the end is that stands before it: one
/// before the end and one behind it leave the session open.
#[test]
fn the_last_of_the_lost_events_of_a_session_says_whether_it_went_on() {
    for (what, cause) in [("whole", EndCause::Closed {}), ("lost", EndCause::Lost {})] {
        let mut log = Log::new();
        let ids = log.by_hand(0, "lost-twice");
        let stands = |log: &mut Log| {
            log.turn(5, ids);
            lost(&log.texts.pop().expect("a text"), &["kind", "session"])
        };
        let (before, behind) = (stands(&mut log), stands(&mut log));
        assert_ne!(before, behind);
        log.turn(1, ids);
        log.end(10, ids, cause, Source::Hook);
        let end = log.texts.len() - 1;
        for (first, last, open) in [
            (true, false, false),
            (false, true, true),
            (true, true, true),
        ] {
            let mut texts = log.texts.clone();
            if last {
                texts.push(behind.clone());
            }
            if first {
                texts.insert(end, before.clone());
            }
            assert_eq!(
                is_open(&texts, ids),
                open,
                "an end that is {what}, a lost event before it {first} and behind it {last}: {LOST}"
            );
            is_kept_up(&texts);
        }
    }
}

/// An end that says how the session ended and that the log holds behind the lost event stands, also where a presumed loss
/// of a later time stands before the event: the places in the log count and not the times.
#[test]
fn an_end_behind_a_lost_event_stands_whatever_the_time_of_a_loss_before_it() {
    let mut log = Log::new();
    let ids = log.by_hand(0, "lost-between");
    log.turn(1, ids);
    log.end(20, ids, EndCause::Lost {}, Source::Hive);
    log.turn(5, ids);
    let stands = lost(&log.texts.pop().expect("a text"), &["kind", "session"]);
    log.texts.push(stands);
    assert!(is_open(&log.texts, ids), "{LOST}");
    log.end(10, ids, EndCause::Closed {}, Source::Hook);
    assert!(!is_open(&log.texts, ids), "{LOST}");
    let (tree, _) = both(&log.texts);
    let end = session(&tree, ids).end.clone().expect("an end");
    assert_eq!(
        (end.at, end.cause),
        (time(10), EndCause::Closed {}),
        "{LOST}"
    );
    is_kept_up(&log.texts);
}

/// An event of each kind, of which the kind and the source alone are known, says of its session what
/// the whole event says. Where one of the two is lost as well, it says that the session went on
/// wherever the whole event does, and of a kind that Hive alone writes it never says so.
#[test]
fn what_is_known_of_a_lost_event_says_what_the_event_says() {
    assert_eq!(BTreeSet::from(OF_HIVE_ALONE), BTreeSet::from(ONLY_HIVE));
    let (mut told, mut of_hive) = ([0, 0], 0);
    for event in examples() {
        let text = serde_json::to_string(&event).expect("an event is written as JSON");
        let unread = |known: &[&str]| {
            let text = serde_json::value::RawValue::from_string(lost(&text, known)).expect("JSON");
            assert!(stands_for_a_row(&text), "{text}");
            match ReadEvent::from_text(text).expect("an event with an id") {
                ReadEvent::Unread(unread) => unread,
                ReadEvent::Read(_) => panic!("it reads without its data"),
            }
        };
        let whole = goes_on(&event);
        let name = event.data.name();
        assert_eq!(
            may_go_on(&unread(&["kind", "source"])),
            whole,
            "{name}: {LOST}"
        );
        assert!(may_go_on(&unread(&["source"])), "{name}: {LOST}");
        if whole {
            assert!(may_go_on(&unread(&["kind"])), "{name}: {LOST}");
        }
        if ONLY_HIVE.contains(&name) {
            assert!(!may_go_on(&unread(&["kind"])), "{name}: {LOST}");
            of_hive += 1;
        }
        told[usize::from(whole)] += 1;
    }
    assert!(told.iter().all(|told| *told > 10), "{told:?}");
    assert!(of_hive >= ONLY_HIVE.len(), "{of_hive}");
}
