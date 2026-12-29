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

/// A time of the tests: a millisecond after their start.
fn milli(millis: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    start
        .checked_add(Duration::from_millis(millis).expect("a duration"))
        .expect("a time")
}

/// A look of the importer of the tests from `began` to a minute after it, that found the sessions
/// `grown` grown, whole or not.
fn look(began: u64, grown: &[&str], whole: bool) -> Look {
    Look {
        harness: HARNESS.to_owned(),
        grown: grown.iter().map(|session| (*session).to_owned()).collect(),
        found: BTreeSet::new(),
        left: BTreeSet::new(),
        began: minute(began),
        ended: minute(began + 1),
        whole,
        is_cut: false,
        records: Read::default(),
    }
}

/// A look like [`look`] that found the sessions `found` for the first time and read on in none.
fn found(began: u64, found: &[&str], whole: bool) -> Look {
    Look {
        found: found.iter().map(|session| (*session).to_owned()).collect(),
        ..look(began, &[], whole)
    }
}

/// The harness's ids of the sessions that `quiet` finds due at `now` where the last event of
/// each is `last`, each with what its hour ran from.
fn due_at(quiet: &Quiet, now: Timestamp, last: Option<Timestamp>) -> Vec<(String, Since)> {
    quiet
        .due(now, |harness, _| {
            assert_eq!(harness, HARNESS);
            last
        })
        .into_iter()
        .map(|due| {
            assert_eq!(due.harness, HARNESS);
            (due.session, due.since)
        })
        .collect()
}

/// The harness's ids of the sessions that `quiet` finds due by the looks alone: where the last
/// event of no session is known.
fn due(quiet: &Quiet) -> Vec<String> {
    due_at(quiet, minute(10_000), None)
        .into_iter()
        .map(|(session, since)| {
            assert_eq!(since, Since::Looks);
            session
        })
        .collect()
}

/// A session is due by the looks once a whole look begins an hour after the end of the last look
/// that found it grown, and not a minute before.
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

/// A session of which a transcript stands unread is due for no look, however long that lasts and whatever is known of its last
/// event, and nobody knows that it did not move. The looks of another harness say nothing of it, and the first look that leaves
/// nothing of it ends that.
#[test]
fn a_session_with_a_transcript_that_is_left_is_not_read_whole() {
    let left = |began: u64, left: &[&str]| Look {
        left: left.iter().map(|session| (*session).to_owned()).collect(),
        ..look(began, &[], true)
    };
    let moved = |quiet: &Quiet| quiet.moved_since(HARNESS, "one", minute(5_000));
    let mut quiet = Quiet::default();
    quiet.take(look(0, &["one", "two"], true));
    quiet.take(left(90, &["one"]));
    quiet.take(left(6_000, &["one"]));
    assert_eq!(due(&quiet), ["two"]);
    let last = due_at(&quiet, minute(10_000), Some(minute(1)));
    assert_eq!(last.len(), 1, "by the last event: {last:?}");
    assert!(moved(&quiet), "nobody read what stands there");
    quiet.take(Look {
        harness: "another".to_owned(),
        ..left(6_001, &[])
    });
    assert_eq!(due(&quiet), ["two"], "a look of another harness");
    quiet.take(left(6_002, &[]));
    assert_eq!(due(&quiet), ["one", "two"]);
    assert!(!moved(&quiet), "it did not grow");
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

/// A clock set back, so that the last whole look began before the growth, finds nothing quiet by
/// the looks.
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

/// A session that a whole look found for the first time, and read no line of, is read whole at
/// once: where its last event lies an hour or more before the clock, it is due at that look, as
/// at the first look after a restart, and not an hour after it. Where its last event lies within
/// the hour, it is due once the clock is an hour past that event.
#[test]
fn a_session_found_read_whole_is_due_at_once_where_its_last_event_is_an_hour_old() {
    let mut quiet = Quiet::default();
    quiet.take(found(600, &["old", "recent"], true));
    let old = minute(10);
    assert_eq!(
        due_at(&quiet, minute(601), Some(old)),
        [
            ("old".to_owned(), Since::LastEvent),
            ("recent".to_owned(), Since::LastEvent)
        ],
        "at the first look: Quiet::due in crates/hive/src/daemon/quiet.rs"
    );
    let recent = minute(580);
    assert_eq!(
        due_at(&quiet, minute(601), Some(recent)),
        Vec::new(),
        "an event 21 minutes old"
    );
    assert_eq!(
        due_at(&quiet, minute(639), Some(recent)),
        Vec::new(),
        "59 minutes"
    );
    assert_eq!(
        due_at(&quiet, minute(640), Some(recent)).len(),
        2,
        "an hour"
    );
    assert_eq!(
        due_at(&quiet, minute(601), None),
        Vec::new(),
        "no last event that the tree holds"
    );
}

/// A session is read whole only once a whole look came after the last look that read on in it: a
/// look that found it for the first time but was not whole, or that read on in it, as an import
/// that stands in the middle of a long transcript reads on at each tick, leaves it never quiet,
/// however old its last event. Each look after the first that read on in it saw it grow, so once
/// read whole it is quiet an hour after the last of them, and not a minute before.
#[test]
fn a_transcript_still_read_is_never_quiet() {
    let old = Some(minute(0));
    let mut quiet = Quiet::default();
    quiet.take(found(600, &["one"], false));
    assert_eq!(
        due_at(&quiet, minute(601), old),
        Vec::new(),
        "found by a look that is not whole"
    );
    for at in 601..800 {
        quiet.take(look(at, &["one"], true));
        assert_eq!(
            due_at(&quiet, minute(at + 1), old),
            Vec::new(),
            "read on at each whole look, up to minute {at}: Quiet::due in crates/hive/src/daemon/quiet.rs"
        );
    }
    quiet.take(look(800, &[], false));
    assert_eq!(
        due_at(&quiet, minute(801), old),
        Vec::new(),
        "a look that is not whole after the last that read on"
    );
    quiet.take(look(801, &[], true));
    assert_eq!(
        due_at(&quiet, minute(859), old),
        Vec::new(),
        "read to its end, 59 minutes after the look of minute 799 saw it grow: Quiet::due in crates/hive/src/daemon/quiet.rs"
    );
    assert_eq!(
        due_at(&quiet, minute(860), old),
        [("one".to_owned(), Since::LastEvent)],
        "an hour after it"
    );
}

/// What the first look that reads a session since the daemon started reads grew while no daemon
/// followed it, as after a restart over transcripts that grew while it stood, or in a folder put on
/// the list while it runs: it holds no session back, which is quiet at the next whole look where
/// its last event lies an hour or more before the clock, at whatever look it was first read. A
/// look that reads on in a session that an earlier look read or found saw it grow, after its end
/// too.
#[test]
fn growth_that_the_first_look_reads_holds_no_session_back() {
    let old = Some(minute(0));
    let mut quiet = Quiet::default();
    quiet.take(look(600, &["one"], true));
    quiet.take(look(601, &[], true));
    assert_eq!(
        due_at(&quiet, minute(602), old),
        [("one".to_owned(), Since::LastEvent)],
        "read by the first look, and read whole: Quiet::take in crates/hive/src/daemon/quiet.rs"
    );
    // A session first read by a later look, as in a folder put on the list.
    quiet.take(look(602, &["two"], true));
    quiet.take(look(603, &[], true));
    assert_eq!(
        due_at(&quiet, minute(604), old).len(),
        2,
        "two first read by a later look: Quiet::take in crates/hive/src/daemon/quiet.rs"
    );
    quiet.take(look(604, &["two"], true));
    quiet.take(look(605, &[], true));
    assert_eq!(
        due_at(&quiet, minute(606), old),
        [("one".to_owned(), Since::LastEvent)],
        "the look of minute 604 saw two grow"
    );
    // A session forgotten at its end, and read on in again.
    quiet.forget(HARNESS, "one");
    quiet.take(look(606, &["one"], true));
    quiet.take(look(607, &[], true));
    assert_eq!(
        due_at(&quiet, minute(608), old),
        Vec::new(),
        "the look of minute 606 saw one grow"
    );
    assert_eq!(
        due_at(&quiet, minute(667), old).len(),
        2,
        "an hour after it"
    );
}

/// A transcript that grows with lines from which the adapter writes no event, as attachments and
/// lines of the system and of the queue, is read whole between the looks that read on in it, and
/// its last event lies days back: it is never quiet while it grows, for longer than an hour, and
/// is quiet an hour after the end of the last look that saw it grow, and not a minute before.
#[test]
fn a_transcript_that_grows_with_no_event_is_never_quiet_while_it_grows() {
    let old = Some(minute(0));
    let mut quiet = Quiet::default();
    quiet.take(found(600, &["one"], true));
    for at in (601..700).step_by(2) {
        quiet.take(look(at, &["one"], true));
        quiet.take(look(at + 1, &[], true));
        assert_eq!(
            due_at(&quiet, minute(at + 2), old),
            Vec::new(),
            "read whole at minute {}, a minute after a look saw it grow: Quiet::due in crates/hive/src/daemon/quiet.rs",
            at + 1
        );
    }
    // The last look that saw it grow, of minute 699, ended at minute 700.
    quiet.take(look(759, &[], true));
    assert_eq!(due_at(&quiet, minute(759), old), Vec::new(), "59 minutes");
    assert_eq!(
        due_at(&quiet, minute(760), old),
        [("one".to_owned(), Since::LastEvent)],
        "an hour"
    );
}

/// The budget of a job of the ends: the first end always, another while the time spent with the
/// longest end so far stays within the budget, and none once the clock went back or the cap is
/// reached.
#[test]
fn a_job_ends_sessions_within_its_budget_of_time() {
    let mut spent = Spent::began(milli(0));
    assert!(
        spent.more(milli(QUIET_ENDS_BUDGET_MS * 10)),
        "the first end"
    );
    spent.ended(milli(0), milli(3));
    assert!(
        spent.more(milli(QUIET_ENDS_BUDGET_MS - 3)),
        "within the budget"
    );
    assert!(
        !spent.more(milli(QUIET_ENDS_BUDGET_MS - 2)),
        "an end as long as the longest would pass the budget"
    );
    spent.ended(milli(3), milli(4));
    assert!(
        !spent.more(milli(QUIET_ENDS_BUDGET_MS - 2)),
        "the longest end counts, not the last"
    );
    let set_back = Timestamp::from_unix_millis(1_893_484_700_000).expect("a time");
    assert!(!spent.more(set_back), "a clock set back");
    let mut capped = Spent::began(milli(0));
    for _ in 0..QUIET_ENDS_MOST {
        assert!(capped.more(milli(0)));
        capped.ended(milli(0), milli(0));
    }
    assert!(!capped.more(milli(0)), "the cap");
    assert_eq!(capped.ends(), QUIET_ENDS_MOST);
}
