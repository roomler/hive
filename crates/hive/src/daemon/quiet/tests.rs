//! The looks of the importer and the sessions that they find quiet, on times that the tests give.

use hive_core::time::Duration;

use super::*;

/// The harness of the importer of the tests.
const HARNESS: &str = "claude-code";

/// A time of the tests: a minute after their start.
fn minute(minutes: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(minutes * 60 * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

/// A look of the importer of the tests from `began` to a minute after it, that found the sessions
/// `grown` grown, whole or not.
fn look(began: u64, grown: &[&str], whole: bool) -> Look {
    Look {
        harness: HARNESS.to_owned(),
        grown: grown.iter().map(|session| (*session).to_owned()).collect(),
        began: minute(began),
        ended: minute(began + 1),
        whole,
        records: Read::default(),
    }
}

/// The harness's ids of the sessions that `quiet` finds due.
fn due(quiet: &Quiet) -> Vec<String> {
    quiet
        .due()
        .into_iter()
        .map(|(harness, session)| {
            assert_eq!(harness, HARNESS);
            session
        })
        .collect()
}

/// A session is due once a whole look begins an hour after the end of the last look that found
/// it grown, and not a minute before.
#[test]
fn a_session_is_due_once_its_transcripts_are_quiet_for_an_hour() {
    let mut quiet = Quiet::default();
    quiet.take(look(0, &["one"], true));
    // The look that found it grown ended at minute 1.
    quiet.take(look(60, &[], true));
    assert_eq!(due(&quiet), Vec::<String>::new(), "quiet for 59 minutes");
    quiet.take(look(61, &[], true));
    assert_eq!(due(&quiet), ["one"], "quiet for an hour");
}

/// A look that finds the session grown again starts its hour again.
#[test]
fn a_look_that_reads_on_starts_the_hour_again() {
    let mut quiet = Quiet::default();
    quiet.take(look(0, &["one"], true));
    quiet.take(look(40, &["one"], true));
    quiet.take(look(61, &[], true));
    assert_eq!(due(&quiet), Vec::<String>::new());
    quiet.take(look(101, &[], true));
    assert_eq!(due(&quiet), ["one"]);
}

/// A look that is not whole says nothing of the transcripts that it did not reach: it moves no
/// session towards its end, and neither does a whole look of another harness.
#[test]
fn only_a_whole_look_of_its_harness_counts() {
    let mut quiet = Quiet::default();
    quiet.take(look(0, &["one"], true));
    quiet.take(look(90, &[], false));
    assert_eq!(
        due(&quiet),
        Vec::<String>::new(),
        "a look that is not whole"
    );
    quiet.take(Look {
        harness: "another".to_owned(),
        ..look(90, &[], true)
    });
    assert_eq!(
        due(&quiet),
        Vec::<String>::new(),
        "a whole look of another harness"
    );
    quiet.take(look(91, &[], true));
    assert_eq!(due(&quiet), ["one"]);
}

/// A session forgotten is due no more, and a look that finds it grown takes it up again.
#[test]
fn a_forgotten_session_is_taken_up_again_where_it_grows() {
    let mut quiet = Quiet::default();
    quiet.take(look(0, &["one", "two"], true));
    quiet.take(look(61, &[], true));
    assert_eq!(due(&quiet), ["one", "two"]);
    quiet.forget(HARNESS, "one");
    assert_eq!(due(&quiet), ["two"]);
    assert_eq!(quiet.len(), 1);
    quiet.take(look(70, &["one"], true));
    quiet.take(look(131, &[], true));
    assert_eq!(due(&quiet), ["one", "two"]);
}

/// A clock set back, so that the last whole look began before the growth, finds nothing quiet.
#[test]
fn a_clock_set_back_finds_nothing_quiet() {
    let mut quiet = Quiet::default();
    quiet.take(look(120, &["one"], true));
    quiet.take(look(0, &[], true));
    assert_eq!(
        due(&quiet),
        Vec::<String>::new(),
        "the look of minute 120 stands"
    );
    assert!(!quiet.is_empty());
}
