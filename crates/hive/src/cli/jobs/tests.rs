use std::io;
use std::process::ExitCode;

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::timer::{Late, LateCause, TimerOutcome};
use hive_core::id::{NodeId, RANDOM_BYTES};
use hive_core::time::{Duration, Timestamp};
use hive_orch::timers::book::Book;
use hive_orch::timers::plan::{Firing, Wish};
use hive_orch::timers::record::{JobName, Place};
use hive_orch::timers::write::{self, Writing};
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::{Last, NO_JOB, NO_PROJECT, Row, read, render, table};
use crate::cli::client::{Answered, Api};
use crate::cli::code::Code;
use crate::cli::look::Look;
use crate::cli::look::fake::{Fake, page, project, ran};

/// The time of the start of a case, in milliseconds since the epoch: the fake's `AT` less an hour.
const T0: i64 = 1_894_003_200_000 - 3_600_000;

/// The time `millis` after [`T0`].
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(T0 + millis).expect("a time")
}

/// The length of `millis` milliseconds.
fn length(millis: u64) -> Duration {
    Duration::from_millis(millis).expect("a length")
}

/// The name of a job.
fn job(name: &str) -> JobName {
    name.parse().expect("the name of a job")
}

/// The stored texts of the timers of a log: `limits` fired three times a minute apart, once idle,
/// once late `away` and failed, once ran, and is set again; `analysis` has two live timers.
fn texts() -> Vec<String> {
    let node = NodeId::new(at(0), [8; RANDOM_BYTES]);
    let place = Place::default();
    let limits = job("limits");
    let mut texts = Vec::new();
    let set = |name: &JobName, due: Timestamp, written: Timestamp, seed: u64| {
        let wish = Wish {
            place,
            key: None,
            due,
        };
        let writing = Writing { node, at: written };
        let (clock, entropy) = (SimulatedClock::new(written), SeededEntropy::new(seed));
        write::set(writing, name, &wish, &clock, &entropy).expect("a set")
    };
    let firings = [
        (60_000, 60_000, TimerOutcome::Idle),
        (120_000, 125_000, TimerOutcome::Failed),
        (180_000, 180_000, TimerOutcome::Ran),
    ];
    let (mut timer, first) = set(&limits, at(60_000), at(0), 1);
    texts.push(first);
    for (due, began, outcome) in firings {
        let late = (began > due).then(|| Late {
            by: length(u64::try_from(began - due).expect("a length")),
            cause: LateCause::Away,
        });
        let firing = Firing {
            timer,
            job: limits.clone(),
            place,
            key: None,
            due: at(due),
            late,
        };
        // The work takes two seconds.
        let writing = Writing {
            node,
            at: at(began + 2_000),
        };
        let next = at(due + 60_000);
        let batch = write::firing(
            writing,
            &firing,
            at(began),
            (outcome, Vec::new()),
            Some(next),
        )
        .expect("a firing");
        texts.extend(batch.texts);
        timer = batch.sets.first().expect("the next set").0;
    }
    // Two runs wait for their pass: the next of the job is the sooner.
    let (_, later) = set(&job("analysis"), at(3_300_000), at(5), 3);
    texts.push(later);
    let (_, analysis) = set(&job("analysis"), at(3_000_000), at(10), 2);
    texts.push(analysis);
    texts
}

/// The rows of the log of [`texts`].
fn rows() -> Vec<Row> {
    vec![
        Row {
            job: job("analysis"),
            next: Some(at(3_000_000)),
            last: None,
            runs: 0,
            failed: 0,
        },
        Row {
            job: job("limits"),
            next: Some(at(240_000)),
            last: Some(Last {
                at: at(182_000),
                took: length(2_000),
                late: None,
                outcome: TimerOutcome::Ran,
            }),
            runs: 3,
            failed: 1,
        },
    ]
}

/// The most requests that a [`Bounded`] daemon answers.
const BOUND: usize = 16;

/// A daemon of a test that answers as its [`Fake`] does, and refuses every request after the
/// [`BOUND`]th: a reading that does not end fails at once, and does not read for ever.
struct Bounded(Fake);

impl Api for Bounded {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if self.0.asked().len() >= BOUND {
            return Err(io::Error::other(format!(
                "the reading did not end within the bound of {BOUND} requests"
            )));
        }
        self.0.get(target)
    }
}

/// The number of pages that `daemon` gives the reading of the command, which ends within the
/// [`BOUND`].
fn pages_read(daemon: Fake) -> usize {
    let bounded = Bounded(daemon);
    let look = Look::open(&bounded, None).unwrap_or_else(|fault| panic!("{fault:?}"));
    match read(&look) {
        Ok((pages, ..)) => pages.len(),
        Err(fault) => panic!("{fault:?}: {:?}", bounded.0.asked()),
    }
}

/// The items of a page of `GET /v1/events` that hold `texts`, from the cursor `first` on.
fn items(texts: &[String], first: usize) -> Value {
    Value::Array(
        texts
            .iter()
            .enumerate()
            .map(|(n, text)| {
                let event: Value = serde_json::from_str(text).expect("a stored text is JSON");
                json!({"state": "read", "cursor": format!("store.{}", first + n), "again": false,
                       "event": event, "stored_version": 1})
            })
            .collect(),
    )
}

#[test]
fn the_table_folds_the_events_as_the_daemon_does() {
    let texts = texts();
    // The daemon folds each stored text into its book (`Book` as a projection), and so does the
    // command, page by page: the book is the same whatever the order of the events.
    let fold = |texts: &mut dyn Iterator<Item = &String>| {
        let mut book = Book::new();
        for text in texts {
            book.take_text(text);
        }
        book
    };
    let book = fold(&mut texts.iter());
    assert_eq!(book, fold(&mut texts.iter().rev()));
    assert_eq!(table(&book), rows());
    assert!(table(&Book::new()).is_empty());
}

#[test]
fn a_row_shows_next_last_took_late_outcome_runs_failed() {
    let mut rows = rows();
    // The answer comes 40 minutes after the start: limits is due, analysis in 10m.
    let text = render(&rows, at(2_400_000));
    assert_eq!(
        text,
        " job       next    last     took  late  outcome  runs  failed\n\
         \x20analysis  in 10m  -        -     -     -           0       0\n\
         \x20limits    due     36m ago  <1m   -     ran         3       1\n"
    );
    // A firing that began late says by how much and why.
    rows[1].last = Some(Last {
        late: Some((length(720_000), LateCause::Away)),
        ..rows[1].last.clone().expect("limits fired")
    });
    assert!(
        render(&rows, at(0)).contains("12m away"),
        "{}",
        render(&rows, at(0))
    );
    assert_eq!(render(&[], at(0)), format!(" {NO_JOB}\n"));
}

#[test]
fn hive_jobs_shows_what_is_due_and_what_ran() {
    let texts = texts();
    // Two pages: the first names the cursor after which the second follows.
    let first = json!({"cursor": "store.9", "at": "2030-01-07T08:00:00.000Z", "narrowed": null,
                           "items": items(&texts[..4], 1), "next": "store.4"});
    let second = json!({"cursor": "store.9", "at": "2030-01-07T08:00:00.000Z", "narrowed": null,
                        "items": items(&texts[4..], 5), "next": null});
    let daemon = Fake::new()
        .with("/v1/events?kind=timer&limit=1000", first.clone())
        .with(
            "/v1/events?kind=timer&limit=1000&after=store.4",
            second.clone(),
        );
    let (code, output, errors) = ran(&daemon, &["jobs"]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    assert_eq!(output, render(&rows(), at(3_600_000)));
    assert!(
        output.contains("limits") && output.contains("analysis"),
        "{output}"
    );
    assert_eq!(
        daemon.asked()[1..],
        [
            "/v1/events?kind=timer&limit=1000",
            "/v1/events?kind=timer&limit=1000&after=store.4"
        ],
        "it pages from the oldest event"
    );
    // With --json, the pages as the daemon gave them.
    let (code, output, _) = ran(&daemon, &["jobs", "--json"]);
    assert_eq!(code, Code::Done);
    let printed: Value = serde_json::from_str(&output).expect("one line of JSON");
    assert_eq!(printed, json!([first, second.clone()]));
    // A page that names as its next the cursor that it read after ends the reading. The daemon
    // of these cases answers the same request the same each time, so a reading that does not end
    // reads for ever: the bound of the daemon ends it, and the case fails.
    let mut again = second.clone();
    again["next"] = json!("store.4");
    let daemon = Fake::new()
        .with("/v1/events?kind=timer&limit=1000", first.clone())
        .with("/v1/events?kind=timer&limit=1000&after=store.4", again);
    assert_eq!(pages_read(daemon), 2);
    // So does a page that names a cursor read after before it: two pages that name each other.
    let (mut to_third, mut back) = (second.clone(), second);
    to_third["next"] = json!("store.9");
    back["next"] = json!("store.4");
    let daemon = Fake::new()
        .with("/v1/events?kind=timer&limit=1000", first)
        .with("/v1/events?kind=timer&limit=1000&after=store.4", to_third)
        .with("/v1/events?kind=timer&limit=1000&after=store.9", back);
    assert_eq!(pages_read(daemon), 3);
}

#[test]
fn hive_jobs_refuses_a_project_since_its_jobs_belong_to_none() {
    let daemon = Fake::new().with("/v1/projects", page(json!([project(901, "media")])));
    let (code, output, errors) = ran(&daemon, &["jobs", "--project", "media"]);
    assert_eq!(code, Code::Words);
    assert!(output.is_empty(), "{output}");
    assert_eq!(errors, format!("hive jobs: {NO_PROJECT}\n"));
    assert!(
        !daemon
            .asked()
            .iter()
            .any(|asked| asked.starts_with("/v1/events")),
        "{:?}",
        daemon.asked()
    );
}

#[test]
fn hive_jobs_without_a_daemon_ends_with_3() {
    let home = Home::new("jobs-none").unwrap_or_else(|error| panic!("{error}"));
    let (code, output, errors) = crate::cli::events::testing::ran(&["jobs"], home.folder());
    assert_eq!(code, ExitCode::from(Code::NoDaemon.number()), "{errors}");
    assert!(output.is_empty(), "{output}");
    assert!(
        errors.starts_with("hive jobs: No daemon ")
            && errors.ends_with(": hive daemon starts it.\n"),
        "{errors}"
    );
    assert_eq!(errors.lines().count(), 1, "{errors}");
}
