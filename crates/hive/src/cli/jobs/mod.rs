//! `hive jobs`: Hive's own jobs, what is due and what ran (`docs/concepts/scheduler.md`).
//!
//! ```text
//!  job       next    last     took  late      outcome  runs  failed
//!  analysis  in 10m  -        -     -         -           0       0
//!  limits    in 4m   36m ago  <1m   12m away  idle      288       2
//! ```
//!
//! It pages through the events of the family `timer` (`GET /v1/events?kind=timer`) from the oldest
//! and folds them as the daemon folds them, into the book of the timers (`Book::take_text`). A row
//! is a job that the log holds a timer of: when its next live timer is due, as a countdown from the
//! time of the last page; when its last firing was written, how long its work took and how late it
//! began and why; its outcome; how many times it fired, and how many of those failed. The command
//! reads no clock: every span is counted from the time of the answer. With `--json` it prints the
//! pages of `GET /v1/events` as the daemon gave them, in their order, as one array. The timers of
//! Hive's own jobs belong to no project, so it refuses `--project` with code 2 ([`NO_PROJECT`]).

use std::collections::BTreeSet;

use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::query::Paging;
use hive_core::event::timer::{LateCause, TimerOutcome};
use hive_core::time::{Duration, Timestamp};
use hive_orch::timers::book::Book;
use hive_orch::timers::record::JobName;

use super::code::Code;
pub mod start;

use super::look::{Fault, Look};
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::words::{Call, Command, Kind, Run};

/// The command.
pub const COMMAND: Command = Command {
    name: "jobs",
    phase: 2,
    block: "B34",
    kind: Kind::Look,
    about: "Hive's own jobs: what is due and what ran.",
    words: &[],
    clashes: &[],
    subcommands: &[start::COMMAND],
    run: Run::Parsed(run),
};

/// The routes that it asks.
pub const ASKS: &[&str] = &["events.list"];

/// The words where the log holds no timer.
pub const NO_JOB: &str =
    "No job has a timer. A job runs once jobs.toml in the home switches it on.";

/// The words where `--project` is given: the timers of Hive's own jobs belong to no project.
pub const NO_PROJECT: &str =
    "Hive's own jobs belong to no project, so this look takes no --project.";

/// The columns.
const COLUMNS: [Column; 8] = [
    Column {
        head: "job",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "next",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "last",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "took",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "late",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "outcome",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "runs",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "failed",
        align: Align::Right,
        shrinks: false,
    },
];

/// One job.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// The job.
    pub job: JobName,
    /// When its next live timer is due, where it has one.
    pub next: Option<Timestamp>,
    /// Its last firing, where it fired.
    pub last: Option<Last>,
    /// How many times it fired.
    pub runs: u64,
    /// How many of those failed.
    pub failed: u64,
}

/// The last firing of a job.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Last {
    /// When it was written.
    pub at: Timestamp,
    /// How long its work took: from when it began to when it was written.
    pub took: Duration,
    /// How late it began, and why, where it was late.
    pub late: Option<(Duration, LateCause)>,
    /// What came of it.
    pub outcome: TimerOutcome,
}

/// The rows of the jobs that the book holds a timer of, in the order of their names.
pub fn table(book: &Book) -> Vec<Row> {
    let jobs: BTreeSet<JobName> = book
        .timers()
        .into_iter()
        .filter_map(|timer| {
            book.entry(timer)
                .map(|entry| entry.job.clone())
                .or_else(|| {
                    book.end(timer)
                        .and_then(|end| end.fired.as_ref().map(|fired| fired.job.clone()))
                })
        })
        .collect();
    jobs.into_iter()
        .map(|job| {
            let fired = book.fired(&job);
            let next = book
                .live()
                .into_iter()
                .filter(|(_, entry)| entry.job == job)
                .map(|(_, entry)| entry.due)
                .min();
            let last = fired.first().map(|(at, fired)| Last {
                at: *at,
                took: at.since(fired.began).unwrap_or(Duration::ZERO),
                late: fired.late.map(|late| (late.by, late.cause)),
                outcome: fired.outcome,
            });
            let failed = fired
                .iter()
                .filter(|(_, fired)| fired.outcome == TimerOutcome::Failed)
                .count();
            Row {
                job,
                next,
                last,
                runs: u64::try_from(fired.len()).unwrap_or(u64::MAX),
                failed: u64::try_from(failed).unwrap_or(u64::MAX),
            }
        })
        .collect()
}

/// The word of an outcome.
fn outcome(outcome: TimerOutcome) -> &'static str {
    match outcome {
        TimerOutcome::Ran => "ran",
        TimerOutcome::Idle => "idle",
        TimerOutcome::Failed => "failed",
    }
}

/// The word of the cause of a late firing.
fn cause(cause: LateCause) -> &'static str {
    match cause {
        LateCause::Down => "down",
        LateCause::Away => "away",
    }
}

/// The text of the rows within 80 columns, every span counted from `at`, the time of the answer.
pub fn render(rows: &[Row], at: Timestamp) -> String {
    if rows.is_empty() {
        return format!(" {NO_JOB}\n");
    }
    let dash = || "-".to_owned();
    let mut table = Table::new(&COLUMNS);
    for row in rows {
        let next = row.next.map_or_else(dash, |due| {
            figure::countdown(at, due).map_or_else(|| "due".to_owned(), |left| format!("in {left}"))
        });
        let last = row.last.as_ref();
        table.row(vec![
            printable(row.job.as_str()).into_owned(),
            next,
            last.map_or_else(dash, |last| format!("{} ago", figure::since(last.at, at))),
            last.map_or_else(dash, |last| figure::span(last.took)),
            last.and_then(|last| last.late)
                .map_or_else(dash, |(by, why)| {
                    format!("{} {}", figure::span(by), cause(why))
                }),
            last.map_or_else(dash, |last| outcome(last.outcome).to_owned()),
            row.runs.to_string(),
            row.failed.to_string(),
        ]);
    }
    table.render(WIDTH)
}

/// The pages of the events of the family `timer`, from the oldest, and the book that they fold
/// into.
fn read(look: &Look<'_>) -> Result<(Vec<serde_json::Value>, Book, Timestamp), Fault> {
    let most = Paging::MOST.to_string();
    let (mut pages, mut book) = (Vec::new(), Book::new());
    let mut after: Option<String> = None;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    loop {
        let mut params = vec![("kind", "timer".to_owned()), ("limit", most.clone())];
        if let Some(cursor) = &after {
            params.push(("after", cursor.clone()));
        }
        let page = look.get::<EventPage>("events.list", "/v1/events", &params)?;
        for item in &page.typed.items {
            if let EventItem::Read { event, .. } = item {
                book.take_text(event.as_str());
            }
        }
        let at = page.typed.at;
        let next = page
            .typed
            .next
            .as_ref()
            .map(|next| next.as_str().to_owned());
        pages.push(page.raw);
        // A page that names as its next a cursor read after already would be read for ever: one
        // that names its own, or two that name each other.
        match next {
            Some(next) if seen.insert(next.clone()) => after = Some(next),
            _ => return Ok((pages, book, at)),
        }
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    if call.parsed.one("--project").is_some() {
        let _ = writeln!(call.errors, "{}: {NO_PROJECT}", call.command());
        return Code::Words;
    }
    match read(look) {
        Ok((pages, book, at)) => call.show(&serde_json::Value::Array(pages), |_| {
            render(&table(&book), at)
        }),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests;
