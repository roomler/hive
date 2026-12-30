//! The budgets of the conversations: the delay of a line, the answers to hooks beside open viewers,
//! the first page of a long transcript, a look at one that did not grow, and the time until a new one
//! stands in the list.
//!
//! Each waits for real time, so the lane `measure` of the night runs them, on one build for release
//! and each alone, on the three systems (`docs/testing.md`, The lanes of the night). It keeps what
//! they print as the trend of the budgets `transcript.delay`, `transcript.hooks`,
//! `transcript.page`, `transcript.look` and `transcript.import`. By hand, on a machine at rest:
//!
//! `cargo test --release -p hive --test transcript load:: -- --ignored --test-threads 1 --nocapture`
//!
//! The delay of a line is held on every machine. The other four are held everywhere but on a
//! runner that GitHub hosts, whose processors and disk other workloads share, as the load test of
//! the daemon does it (`crates/hive/tests/daemon/load.rs`): there they are printed alone, for the
//! trend. A span is what is left of one deadline of the kit ([`Deadline`]), the reader of the real
//! clock that the tests of time share.

use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::net::Shutdown;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive::daemon::sources::pause;
use hive::import::folders::Looks;
use hive::transcript::file::{Key, Shelf as _};
use hive::transcript::shelf::Imported;
use hive_core::clock::{Entropy as _, SeededEntropy};
use hive_core::id::ExternalId;
use hive_testkit::nightly::budget::{Measure, Spread, Unit};
use hive_testkit::runner::process::Deadline;

use super::kit::{SESSION, Serving, Transcripts, home, line, words};

/// The lines whose delay is measured.
const LINES: u32 = 1_000;

/// The most that the 95th percentile of their delays may be.
const DELAY: Duration = Duration::from_secs(1);

/// The longest drawn time from one line to the next.
const APART_MS: u64 = 200;

/// The viewers beside the hooks.
const VIEWERS: usize = 5;

/// The hooks of one round, and the rounds without and with the viewers, in turn.
const HOOKS: u32 = 2_000;
const ROUNDS: usize = 5;

/// The length of the long transcript, and the most that its first page may take.
const LONG: usize = 200 << 20;
const PAGE: Duration = Duration::from_millis(500);

/// The looks whose cost is measured, and the most that the middle glance may take: one is made four
/// times a second at each file that somebody views.
const LOOKS: usize = 200;
/// The time before each, in which the processor turns to other work, as between two looks of the
/// daemon.
const BETWEEN: Duration = Duration::from_millis(25);
const LOOK: Duration = Duration::from_millis(1);

/// The daemons that find a new transcript, and the most that the middle one may take until its session
/// is in the list: well under the five seconds from one look of the importer to the next.
const FINDS: u64 = 3;
const SEEN: Duration = Duration::from_secs(1);

/// The clock of a measurement: how long ago it started.
#[derive(Clone, Copy)]
struct Since(Deadline);

const A_DAY: Duration = Duration::from_secs(86_400);

impl Since {
    fn now() -> Self {
        Self(Deadline::after(A_DAY))
    }

    fn passed(self) -> Duration {
        A_DAY.saturating_sub(self.0.left())
    }
}

/// Whether a budget is held here: everywhere but on a runner that GitHub hosts.
fn held() -> bool {
    std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
}

/// Prints the time `value` as the measure `measure` of the budget `budget`.
fn measured(budget: &str, measure: &str, value: Duration) {
    Measure::new(budget, measure, Unit::Ms, value.as_secs_f64() * 1e3).print();
}

/// The time of nearest rank at `percent` of `times`.
fn at(times: &mut [Duration], percent: usize) -> Duration {
    times.sort_unstable();
    times[(times.len() * percent).div_ceil(100).max(1) - 1]
}

/// A line that the harness writes is with the client within a second at the 95th percentile, over
/// a thousand lines at drawn times.
#[test]
#[ignore = "every night: the delay of a thousand lines at drawn times"]
fn a_line_is_with_the_client_within_a_second() {
    let transcripts = Transcripts::of("delay-projects", &line(1, "user", "begin"));
    let home = home("delay", &transcripts);
    let daemon = Serving::start(home.folder(), 21);
    let session = daemon.session();
    daemon.read(&session);
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    let since = Since::now();
    let (seen, sees) = mpsc::channel();
    let reading = thread::spawn(move || {
        for n in 0..LINES {
            // Each line comes once and in its order, one or more in a frame.
            let _ = seen.send((n, live.word(), since.passed()));
        }
    });
    let entropy = SeededEntropy::new(69);
    let mut wrote = Vec::new();
    for n in 0..LINES {
        let drawn = entropy.draw().expect("a seeded source draws");
        let apart = u64::from(u16::from_le_bytes([drawn[0], drawn[1]])) % APART_MS;
        pause(Duration::from_millis(apart));
        let text = line(n + 2, "assistant", &format!("line {n}"));
        wrote.push(since.passed());
        transcripts.append(&text);
    }
    let mut times: Vec<Duration> = sees
        .iter()
        .map(|(n, word, at)| {
            assert_eq!(word, format!("line {n}"));
            at.saturating_sub(wrote[usize::try_from(n).expect("a line")])
        })
        .collect();
    reading.join().expect("every line came");
    let (median, p95, largest) = (at(&mut times, 50), at(&mut times, 95), at(&mut times, 100));
    println!("the delay of {LINES} lines: p50 {median:?}, p95 {p95:?}, largest {largest:?}");
    measured("transcript.delay", "lines.p95", p95);
    daemon.stop();
    assert!(p95 < DELAY, "p95 {p95:?}");
}

/// The answers to hooks at the 99th percentile do not change with five open viewers of a
/// conversation that grows: the rounds with them differ from those without by no more than two
/// rounds without them do.
#[test]
#[ignore = "every night: the answers to 20,000 hooks beside open viewers and without them"]
fn the_answers_to_hooks_do_not_change_beside_five_viewers() {
    let transcripts = Transcripts::of("beside-projects", &line(1, "user", "begin"));
    let home = home("beside", &transcripts);
    let daemon = Serving::start(home.folder(), 22);
    let session = daemon.session();
    daemon.read(&session);
    let target = format!("/v1/transcripts/{session}/live");
    let (mut without, mut with) = (Vec::new(), Vec::new());
    let mut n = 2;
    for round in 0..ROUNDS * 2 {
        let viewed = round % 2 == 1;
        let viewers: Vec<_> = (0..if viewed { VIEWERS } else { 0 })
            .map(|_| {
                let (status, mut live) = daemon.live(&target, None);
                assert_eq!(status, 200);
                live.one("transcript_caught_up");
                let socket = live.socket();
                (socket, thread::spawn(move || live.drain()))
            })
            .collect();
        let mut times = Vec::new();
        let mut kept = daemon.kept();
        for hook in 0..HOOKS {
            if hook % 20 == 0 {
                transcripts.append(&line(n, "assistant", &"words ".repeat(200)));
                n += 1;
            }
            let since = Since::now();
            kept.hook(&format!(
                r#"{{"hook_event_name":"UserPromptSubmit","session_id":"beside-{round}-{hook}","cwd":"/work/shop","prompt":"p"}}"#
            ));
            times.push(since.passed());
        }
        let p99 = Spread::of(times).p99;
        println!("round {round}, {} viewers: p99 {p99:?}", viewers.len());
        if viewed { &mut with } else { &mut without }.push(p99);
        // The viewers of a round go before the next: the daemon closes nothing by itself.
        for (socket, reads) in viewers {
            let _ = socket.shutdown(Shutdown::Both);
            reads.join().expect("the viewer ends");
        }
    }
    daemon.stop();
    let apart = at(&mut without, 100).saturating_sub(at(&mut without, 1));
    let (beside, alone) = (at(&mut with, 50), at(&mut without, 50));
    println!("p99 without {alone:?}, with {beside:?}; two rounds without differ by {apart:?}");
    measured("transcript.hooks", "beside_viewers.p99", beside);
    if held() {
        assert!(
            beside <= alone + apart,
            "with {beside:?}, without {alone:?}, apart {apart:?}"
        );
    }
}

/// The first page of a transcript of 200 MiB is answered within half a second, whatever stands in
/// front of its last lines.
#[test]
#[ignore = "every night: the first page of a transcript of 200 MiB"]
fn the_first_page_of_a_long_transcript_comes_at_once() {
    let transcripts = Transcripts::of("long-projects", &line(1, "user", "begin"));
    let mut file = BufWriter::new(
        File::options()
            .append(true)
            .open(transcripts.path())
            .expect("the transcript opens"),
    );
    let text = "words of a long session ".repeat(400);
    let (mut n, mut length) = (2, 0);
    while length < LONG {
        let line = line(n, "assistant", &text);
        file.write_all(line.as_bytes()).expect("a line is written");
        length += line.len();
        n += 1;
    }
    file.write_all(line(n, "assistant", "the end").as_bytes())
        .and_then(|()| file.flush())
        .expect("the last line is written");
    drop(file);
    let home = home("long", &transcripts);
    let daemon = Serving::start(home.folder(), 23);
    let session = daemon.session();
    let first = daemon.read(&session);
    assert_eq!(
        words(&first.items).last().map(String::as_str),
        Some("the end")
    );
    let mut times: Vec<Duration> = (0..20)
        .map(|_| {
            let since = Since::now();
            let page = daemon.page(&format!("/v1/transcripts/{session}"));
            assert!(page.older.is_some(), "there is more before it");
            since.passed()
        })
        .collect();
    let (median, largest) = (at(&mut times, 50), at(&mut times, 100));
    println!(
        "the newest page of {} MiB: p50 {median:?}, largest {largest:?}",
        length >> 20
    );
    daemon.stop();
    measured("transcript.page", "newest_of_200_mib.p50", median);
    if held() {
        assert!(largest < PAGE, "the largest took {largest:?}");
    }
}

/// What a look costs while a file rests: the glance of each look, which is under a millisecond, and
/// the whole look of every twentieth, which opens the file by the rule of the importer and asks its
/// length.
#[test]
#[ignore = "every night: the cost of a look, which is made four times a second"]
fn a_look_at_a_file_that_did_not_grow_costs_less_than_a_millisecond() {
    let transcripts = Transcripts::of("look-projects", &line(1, "user", "begin"));
    let home = home("look", &transcripts);
    let daemon = Serving::start(home.folder(), 24);
    let session = daemon.session();
    daemon.read(&session);
    let shelf = Imported::new(home.folder());
    let key = Key {
        session: session.parse().expect("the id of the session"),
        harness_id: ExternalId::from_reported(SESSION).expect("the id of the harness"),
        worker: None,
    };
    let accounts = Looks::default();
    let (mut glances, mut looks) = (Vec::new(), Vec::new());
    for _ in 0..LOOKS {
        pause(BETWEEN);
        let since = Since::now();
        let glance = shelf.glance(&key);
        glances.push(since.passed());
        pause(BETWEEN);
        let since = Since::now();
        let look = shelf
            .open(&key, &accounts)
            .unwrap_or_else(|why| panic!("{why:?}"));
        let length = look.file.length().unwrap_or_else(|why| panic!("{why:?}"));
        looks.push(since.passed());
        assert_eq!(glance.map(|glance| glance.length), Some(length));
    }
    println!(
        "the folder lies {} deep",
        transcripts.folder().ancestors().count() - 1
    );
    let glance = at(&mut glances, 50);
    println!("a glance: p50 {glance:?}, p95 {:?}", at(&mut glances, 95));
    let look = at(&mut looks, 50);
    println!("a whole look: p50 {look:?}, p95 {:?}", at(&mut looks, 95));
    daemon.stop();
    measured("transcript.look", "glance.p50", glance);
    measured("transcript.look", "whole.p50", look);
    if held() {
        assert!(glance < LOOK, "p50 {glance:?}");
    }
}

/// A transcript that no daemon read before stands in the list of the sessions as soon as the first look
/// of the importer after a start came to it, and not a look later.
#[test]
#[ignore = "every night: the time until a new transcript stands in the list"]
fn a_new_transcript_is_in_the_list_after_one_look() {
    let mut times: Vec<Duration> = (0..FINDS)
        .map(|n| {
            let transcripts = Transcripts::of("seen-projects", &line(1, "user", "begin"));
            let home = home("seen", &transcripts);
            let daemon = Serving::start(home.folder(), 25 + n);
            let since = Since::now();
            daemon.session_at_once();
            let passed = since.passed();
            daemon.stop();
            passed
        })
        .collect();
    let (median, largest) = (at(&mut times, 50), at(&mut times, 100));
    println!("a new transcript is in the list: p50 {median:?}, largest {largest:?}");
    measured("transcript.import", "first_seen", median);
    if held() {
        assert!(median < SEEN, "p50 {median:?}");
    }
}
