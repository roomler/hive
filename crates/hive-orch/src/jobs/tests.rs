//! The tests of the jobs and their settings.

use hive_core::id::RANDOM_BYTES;
use hive_core::time::Duration;

use super::settings::length;
use super::*;
use crate::timers::plan::{Look, Step, look};
use crate::timers::record::{Place, Record, Set, TimerId, TimerOutcome};
use crate::timers::when::When;

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// The length of `millis` milliseconds.
fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).unwrap()
}

/// The job `limits`.
fn limits() -> JobName {
    "limits".parse().unwrap()
}

/// A firing of a timer of `limits`, due at 0.
fn firing() -> Firing {
    Firing {
        timer: TimerId::new(at(0), [1; RANDOM_BYTES]),
        job: limits(),
        place: Place::default(),
        key: None,
        due: at(0),
        late: None,
    }
}

/// A home without `jobs.toml` runs no job: every job is off, and a timer of one that a home held
/// before is cancelled and never fires.
#[test]
fn a_home_without_jobs_toml_runs_no_job() {
    let (settings, unread) = Settings::of_home(None);
    assert_eq!((&settings, unread), (&Settings::default(), None));
    let jobs = Jobs::of(&settings);
    assert_eq!(jobs.names(), []);
    let seen = Followers::new();
    let mut book = Book::new();
    let wants = jobs.wants(&book, &seen, at(0));
    assert_eq!(wants, [(limits(), Want::Off)]);
    let set = Record::Set(Set {
        timer: firing().timer,
        job: limits(),
        key: None,
        due: at(0),
    });
    book.take(at(0), Place::default(), [1; 16], set);
    let look_now = Look {
        now: at(1_000),
        opened: at(0),
    };
    let steps = look(&book, &jobs.wants(&book, &seen, at(1_000)), look_now);
    assert!(matches!(&steps[..], [Step::Cancel { .. }]), "{steps:?}");
}

/// A file that does not read keeps every job off, the settings that read in it too, and says why
/// in words that name the file.
#[test]
fn a_file_that_does_not_read_keeps_every_job_off_and_says_why() {
    let on = "[limits]\non = true\n";
    let texts = [
        format!("{on}limits = 3\n"),
        format!("{on}fast = true\n"),
        format!("zone = \"Nowhere/Land\"\n{on}"),
        format!("{on}every = \"5x\"\n"),
        format!("{on}[retention]\nat = \"25:00\"\n"),
        format!("{on}[handoff]\nidle = \"0m\"\n"),
    ];
    for text in &texts {
        let (settings, unread) = Settings::of_home(Some(text));
        assert_eq!(settings, Settings::default(), "{text}");
        let why = unread.unwrap_or_else(|| panic!("{text} reads"));
        assert!(why.to_string().starts_with("jobs.toml "), "{why}");
        assert_eq!(Jobs::of(&settings).names(), []);
    }
    let (settings, unread) = Settings::of_home(Some(on));
    assert_eq!(unread, None);
    assert_eq!(Jobs::of(&settings).names(), [limits()]);
}

/// A length of time is a whole number above 0 with its unit, so that a test may ask for a second.
#[test]
fn a_length_of_time_reads_with_its_unit() {
    assert_eq!(length("1s"), Ok(millis(1_000)));
    assert_eq!(length("30s"), Ok(millis(30_000)));
    assert_eq!(length("5m"), Ok(millis(300_000)));
    assert_eq!(length("1h"), Ok(millis(3_600_000)));
    for wrong in ["", "s", "5", "0m", "5 m", "-1s", "+1s", "1d", "1.5h", "５m"] {
        assert!(length(wrong).is_err(), "{wrong:?}");
    }
}

/// `limits` wants a timer at its interval, asks the daemon to read the limits when it fires, and
/// is idle while the seam of the limits has not joined.
#[test]
fn limits_asks_at_its_interval_and_is_idle_until_its_seam_joins() {
    let seen = Followers::new();
    let book = Book::new();
    let (settings, _) = Settings::of_home(Some("[limits]\non = true\nevery = \"30s\"\n"));
    let mut jobs = Jobs::of(&settings);
    assert_eq!(
        jobs.wants(&book, &seen, at(0)),
        [(limits(), Want::Again(When::Every(millis(30_000))))]
    );
    let (settings, _) = Settings::of_home(Some("[limits]\non = true\n"));
    assert_eq!(
        Jobs::of(&settings).wants(&book, &seen, at(0)),
        [(limits(), Want::Again(When::Every(millis(300_000))))]
    );
    assert_eq!(jobs.run(&firing(), &seen, at(0)), Run::Outside(Ask::Limits));
    let outcome = |jobs: &mut Jobs, answer| jobs.finish(&firing(), answer, &seen, at(0)).outcome;
    assert_eq!(outcome(&mut jobs, Answer::NotBuilt), TimerOutcome::Idle);
    assert_eq!(outcome(&mut jobs, Answer::Done(0)), TimerOutcome::Idle);
    assert_eq!(outcome(&mut jobs, Answer::Done(2)), TimerOutcome::Ran);
    let failed = Answer::Failed("the account did not answer".to_owned());
    assert_eq!(outcome(&mut jobs, failed), TimerOutcome::Failed);
    // A firing of a job that is not on does nothing.
    let mut none = Jobs::of(&Settings::default());
    assert_eq!(none.run(&firing(), &seen, at(0)), Run::Done(Done::idle()));
}
