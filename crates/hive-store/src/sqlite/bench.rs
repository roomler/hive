//! Measures of the journal, run by hand: what a commit waits for beside a sync of the journal, what
//! the copy of the journal costs the writer, and what a start after a crash costs.
//!
//! A measure of time holds a time on the real clock by its nature, as the load test of the daemon
//! does, and reads it as that test does, through the one reader of the real clock that the test
//! kit gives the tests of other crates (`hive_testkit::runner::process::Deadline`): a span is what
//! is left of a deadline set at its start, so a deadline serves here as a stopwatch. That is for
//! these measures alone, which are ignored, run by hand, print what they measured, and hold
//! nothing. The spans that the code of the store notes for them start only while a measure
//! records ([`span`]), so no test that runs by default reads the real clock through them.

use core::time::Duration;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;

/// The bound of a span: far past what one takes.
const BOUND: Duration = Duration::from_secs(3_600);

/// A span of real time, read through the kit's deadline.
#[derive(Clone, Copy)]
pub(super) struct Span(Deadline);

impl Span {
    /// A span from now.
    pub(super) fn start() -> Self {
        Self(Deadline::after(BOUND))
    }

    /// The real time since the start.
    pub(super) fn took(&self) -> Duration {
        BOUND.saturating_sub(self.0.left())
    }
}

/// The median, the 90th and the 99th percentile and the largest of a set of times, in ms.
pub(super) fn spread(times: &mut [Duration]) -> String {
    if times.is_empty() {
        return "none".to_owned();
    }
    times.sort_unstable();
    let at = |share: usize| times[(times.len() * share / 100).min(times.len() - 1)];
    let ms = |time: Duration| time.as_secs_f64() * 1_000.0;
    format!(
        "n {} p50 {:.2} p90 {:.2} p99 {:.2} max {:.2} ms",
        times.len(),
        ms(at(50)),
        ms(at(90)),
        ms(at(99)),
        ms(times[times.len() - 1])
    )
}

/// The bytes of the head of a frame of the journal, and of a page.
const FRAME: (usize, usize) = (24, 4_096);

/// Writes `bytes` at `offset` of `file`, as SQLite writes a frame.
fn put(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileExt as _;
        let mut done = 0;
        while done < bytes.len() {
            done += file.seek_write(&bytes[done..], offset + done as u64)?;
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt as _;
        file.write_all_at(bytes, offset)
    }
}

/// Opens a file to read and write, making it where it is missing.
fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// How a stream of commits meets the syncs of its file. Rounds of 200 commits of 4 frames, as a
/// hook's group writes, and one of 700, as a fold's group writes, from the start of a file: past
/// its end where `grow`, and over what an earlier pass wrote and synced otherwise. After every 64
/// commits, and after each large one, the writer asks a thread of its own to sync the file through
/// a handle of its own, where `beside`, as the syncer of the store does, and goes on without a
/// wait. Gives the time of the small commits that met a sync and of those that did not, and of
/// the syncs.
fn commits(path: &Path, rounds: usize, large: usize, grow: bool, beside: bool) -> String {
    use std::sync::mpsc::channel;
    let head = vec![1_u8; FRAME.0];
    let page = vec![2_u8; FRAME.1];
    let file = open(path).expect("the file opens");
    let size = ((FRAME.0 + FRAME.1) * (200 * 4 + large) * rounds) as u64;
    file.set_len(0).expect("the file is cut");
    if !grow {
        let mut offset = 0;
        while offset < size {
            put(&file, &page, offset).expect("the file is written");
            offset += page.len() as u64;
        }
    }
    file.sync_all().expect("the file syncs");
    let syncing = Arc::new(AtomicU64::new(0));
    let (ask, asked) = channel::<()>();
    let syncer = beside.then(|| {
        let (syncing, path) = (Arc::clone(&syncing), path.to_owned());
        std::thread::spawn(move || {
            let own = open(&path).expect("the syncer's handle opens");
            let mut times = Vec::new();
            while asked.recv().is_ok() {
                while asked.try_recv().is_ok() {}
                syncing.fetch_add(1, Ordering::SeqCst);
                let span = Span::start();
                own.sync_data().expect("the file syncs");
                times.push(span.took());
                syncing.fetch_add(1, Ordering::SeqCst);
            }
            times
        })
    });
    let (mut met, mut alone) = (Vec::new(), Vec::new());
    let mut offset = 0_u64;
    let mut since = 0;
    for _ in 0..rounds {
        for commit in 0..=200 {
            let frames = if commit == 200 { large } else { 4 };
            let before = syncing.load(Ordering::SeqCst);
            let span = Span::start();
            for _ in 0..frames {
                put(&file, &head, offset).expect("a head is written");
                put(&file, &page, offset + head.len() as u64).expect("a page is written");
                offset += (head.len() + page.len()) as u64;
            }
            let took = span.took();
            let after = syncing.load(Ordering::SeqCst);
            if frames == 4 {
                if before % 2 == 1 || after != before {
                    met.push(took);
                } else {
                    alone.push(took);
                }
            }
            since += 1;
            if since == 64 || frames == large {
                since = 0;
                let _ = ask.send(());
            }
        }
    }
    drop(ask);
    let mut synced = syncer.map(|thread| thread.join().expect("the syncer ends"));
    format!(
        "large commits of {large} frames, {}, {}: small commits that met a sync {}; the \
         others {}{}",
        if grow {
            "growing the file"
        } else {
            "over a written file"
        },
        if beside {
            "a sync beside"
        } else {
            "no sync beside"
        },
        spread(&mut met),
        spread(&mut alone),
        synced
            .as_mut()
            .map_or_else(String::new, |synced| format!("; syncs {}", spread(synced))),
    )
}

#[test]
#[ignore = "a measure, run by hand: a commit's writes beside a sync of their file"]
fn a_write_beside_a_sync_of_its_file() {
    let home = Home::new("bench").expect("a home of the kit");
    let path = home.folder().join("journal");
    for grow in [true, false] {
        for beside in [false, true] {
            println!("{}", commits(&path, 40, 700, grow, beside));
            println!("{}", commits(&path, 8, 10_000, grow, beside));
        }
    }
}

/// What the store notes while a measure records it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Noted {
    /// The commit of a group: whether it synced, whether it met a sync of the syncer, and whether
    /// it met a pass of the checkpointer.
    Commit {
        restart: bool,
        full: bool,
        sync: bool,
        pass: bool,
    },
    /// The writer's own copy of the journal after a group, where no checkpointer runs, and whether
    /// it copied it whole.
    Copy { whole: bool },
    /// The writer's wait for a pass of the checkpointer.
    CapWait,
    /// A sync of the syncer.
    Sync,
    /// A pass of the checkpointer.
    Pass,
    /// A sync of the database file by the checkpointer, after a pass that copied a part.
    FileSync,
}

/// A span from now where a measure records, and none otherwise: the code of the store notes its
/// spans through it, so that it reads the real clock in a measure alone.
pub(super) fn span() -> Option<Span> {
    recording().then(Span::start)
}

/// Notes a span of the store that [`span`] started, where a measure records.
pub(super) fn noted(noted: Noted, span: Option<Span>, frames: u32) {
    if let Some(span) = span {
        note(noted, span.took(), frames);
    }
}

/// What a measure recorded, while it records.
static RECORD: std::sync::Mutex<Option<Vec<(Noted, Duration, u32)>>> = std::sync::Mutex::new(None);

/// Notes a span of the store, with the frames of the journal where it says them, while a measure
/// records.
pub(super) fn note(noted: Noted, took: Duration, frames: u32) {
    if let Some(record) = RECORD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        record.push((noted, took, frames));
    }
}

/// Whether a measure records.
pub(super) fn recording() -> bool {
    RECORD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some()
}

/// Starts to record, and gives what was recorded before.
fn record(on: bool) -> Vec<(Noted, Duration, u32)> {
    let mut record = RECORD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let was = record.take().unwrap_or_default();
    if on {
        *record = Some(Vec::new());
    }
    was
}

/// What a stream turns off.
#[derive(Clone, Copy, Debug)]
struct Knobs {
    /// Whether the syncer syncs the journal.
    syncer: bool,
    /// Whether a pass of the checkpointer syncs.
    pass_syncs: bool,
    /// Whether the journal is copied at all.
    checkpoints: bool,
    /// Whether the checkpointer syncs the file after a pass that a commit overtook.
    file_sync: bool,
    /// Whether the syncer's sync and the checkpointer's sync of the file never run at once.
    serial: bool,
    /// The length to which the file of the journal is cut back once the journal starts again,
    /// where it is not the store's.
    limit: Option<i64>,
    /// The frames from which the writer waits for a pass after every group, where they are not the
    /// store's.
    cap: Option<u32>,
}

/// The times of the jobs of one kind: from the hand-over to the start of the job, and to the
/// answer.
#[derive(Default)]
struct Jobs {
    waited: Vec<Duration>,
    answered: Vec<Duration>,
}

impl Jobs {
    fn said(&mut self, what: &str) -> String {
        format!(
            "{what}: waited in the queue {}; answered {}",
            spread(&mut self.waited),
            spread(&mut self.answered)
        )
    }
}

/// Hands a batch to the writer thread as a job that asks only that it be written, and waits for
/// its answer: gives the time from the hand-over to the start of the job, and to the answer.
fn handed(log: &crate::log::writer::Log, batch: Vec<String>) -> (Duration, Duration) {
    use crate::contract::Writer as _;
    let span = Span::start();
    let (answer, answers) = std::sync::mpsc::channel();
    log.run_as(
        super::Durability::Written,
        move |store: &mut super::SqliteStore| {
            let waited = span.took();
            store.append(batch).map(|_| waited)
        },
        move |done| {
            let _ = answer.send(done.map(|waited| (waited, span.took())));
        },
    )
    .expect("the writer thread runs");
    answers
        .recv_timeout(Duration::from_secs(120))
        .expect("the writer thread answers")
        .expect("the store appends")
}

/// Hands a batch to the writer thread as a job that asks only that it be written, and sends the
/// time from the hand-over to the start of the job and to the answer, without a wait.
fn given(
    log: &crate::log::writer::Log,
    batch: Vec<String>,
    answer: std::sync::mpsc::Sender<(Duration, Duration)>,
) {
    use crate::contract::Writer as _;
    let span = Span::start();
    log.run_as(
        super::Durability::Written,
        move |store: &mut super::SqliteStore| {
            let waited = span.took();
            store.append(batch).map(|_| waited)
        },
        move |done| {
            let waited = done.expect("the store appends");
            let _ = answer.send((waited, span.took()));
        },
    )
    .expect("the writer thread runs");
}

/// A stream through the writer thread, as a busy daemon hands it: `clients` threads that each
/// hand a hook's batch of three events and wait for its answer, a fold's batch of `fold` events
/// after every `every` hooks, and, where `follow`, a reader that reads what was appended in pages
/// of 512 without a pause. Every job asks only that it be written.
fn stream(
    clients: usize,
    rate: u32,
    hook_days: u8,
    fold: usize,
    every: u64,
    follow: bool,
    knobs: Knobs,
) -> String {
    use std::sync::{Condvar, Mutex};

    use crate::contract::{Reader as _, Scope, Store as _};

    let texts = super::soak::ep_7();
    let hooks: Vec<String> = (0..hook_days)
        .flat_map(|n| super::soak::day(&texts, n))
        .collect();
    let folds: Vec<String> = (hook_days..hook_days + 2)
        .flat_map(|n| super::soak::day(&texts, n))
        .collect();
    let (_home, mut store) = super::soak::opened("bench-stream");
    if !knobs.syncer {
        store.syncer.sync_off();
    }
    if !knobs.pass_syncs {
        store.checkpoints.sync_off();
    }
    if !knobs.file_sync {
        store.checkpoints.no_file_sync();
    }
    if !knobs.serial {
        store.checkpoints.apart();
    }
    if let Some(cap) = knobs.cap {
        store.checkpoints.cap(cap, super::checkpoint::LAST);
    }
    if let Some(limit) = knobs.limit {
        store
            .connection
            .execute_batch(&format!("PRAGMA journal_size_limit = {limit}"))
            .expect("the limit of the journal is set");
    }
    if !knobs.checkpoints {
        store.checkpoints.bound(super::checkpoint::Bounds {
            after: u32::MAX,
            most: u32::MAX,
        });
    }
    let reader = store.reader();
    let (log, running) = crate::log::writer::Log::start(
        store,
        core::num::NonZeroUsize::new(1_024).expect("1024 is not zero"),
    )
    .expect("the writer thread starts");
    let _ = record(true);
    let run = Span::start();
    let answered = Arc::new((Mutex::new(0_u64), Condvar::new()));
    let done = Arc::new(AtomicU64::new(0));
    let follower = follow.then(|| {
        let done = Arc::clone(&done);
        std::thread::spawn(move || {
            let (mut at, mut reads) = (None, 0_u64);
            let page = core::num::NonZeroUsize::new(512).expect("512 is not zero");
            while done.load(Ordering::Relaxed) == 0 {
                let read = reader
                    .read(&Scope::All, at.as_ref(), page)
                    .expect("the store reads");
                if read.until.is_some() {
                    at = read.until;
                }
                reads += 1;
            }
            reads
        })
    });
    let folder = {
        let (log, answered, done) = (log.clone(), Arc::clone(&answered), Arc::clone(&done));
        std::thread::spawn(move || {
            let mut jobs = Jobs::default();
            for (n, batch) in folds.chunks(fold).enumerate() {
                let (count, changed) = &*answered;
                let (count, _) = changed
                    .wait_timeout_while(
                        count.lock().expect("the count"),
                        Duration::from_secs(120),
                        |count| {
                            *count < (n as u64 + 1) * every && done.load(Ordering::Relaxed) == 0
                        },
                    )
                    .expect("the count");
                drop(count);
                if done.load(Ordering::Relaxed) != 0 {
                    break;
                }
                let (waited, took) = handed(&log, batch.to_vec());
                jobs.waited.push(waited);
                jobs.answered.push(took);
            }
            jobs
        })
    };
    let batches: Vec<Vec<String>> = hooks.chunks(3).map(<[String]>::to_vec).collect();
    let share = batches.len().div_ceil(clients.max(1));
    let mut threads = Vec::new();
    if rate > 0 {
        let (log, part, answered) = (log.clone(), batches.clone(), Arc::clone(&answered));
        threads.push(std::thread::spawn(move || {
            let (answer, answers) = std::sync::mpsc::channel();
            let start = Span::start();
            let count = part.len();
            for (n, batch) in part.into_iter().enumerate() {
                let due = Duration::from_secs_f64(n as f64 / f64::from(rate));
                while start.took() < due {
                    std::thread::yield_now();
                }
                given(&log, batch, answer.clone());
                let (count, changed) = &*answered;
                *count.lock().expect("the count") += 1;
                changed.notify_all();
            }
            let mut jobs = Jobs::default();
            for _ in 0..count {
                let (waited, took) = answers
                    .recv_timeout(Duration::from_secs(120))
                    .expect("the writer thread answers");
                jobs.waited.push(waited);
                jobs.answered.push(took);
            }
            jobs
        }));
    }
    for part in batches.chunks(share).filter(|_| rate == 0) {
        let (log, part, answered) = (log.clone(), part.to_vec(), Arc::clone(&answered));
        threads.push(std::thread::spawn(move || {
            let mut jobs = Jobs::default();
            for batch in part {
                let (waited, took) = handed(&log, batch);
                jobs.waited.push(waited);
                jobs.answered.push(took);
                let (count, changed) = &*answered;
                *count.lock().expect("the count") += 1;
                changed.notify_all();
            }
            jobs
        }));
    }
    let mut hooked = Jobs::default();
    for thread in threads {
        let mut jobs = thread.join().expect("a client ends");
        hooked.waited.append(&mut jobs.waited);
        hooked.answered.append(&mut jobs.answered);
    }
    let took = run.took();
    done.store(1, Ordering::Relaxed);
    answered.1.notify_all();
    let mut folded = folder.join().expect("the folder ends");
    let reads = follower.map(|thread| thread.join().expect("the follower ends"));
    let store = running.stop().expect("the writer thread stops");
    let noted = record(false);
    store.close().expect("the store closes");
    let of = |pick: &dyn Fn(Noted) -> bool| -> Vec<Duration> {
        noted
            .iter()
            .filter(|(noted, ..)| pick(*noted))
            .map(|(_, took, _)| *took)
            .collect()
    };
    let copies: Vec<(Duration, u32, bool)> = noted
        .iter()
        .filter_map(|(noted, took, frames)| match noted {
            Noted::Copy { whole } => Some((*took, *frames, *whole)),
            _ => None,
        })
        .collect();
    let mut lines = vec![
        format!(
            "{knobs:?}: {}, {} hooks, a fold of {fold} after every {every} hooks, {}",
            if rate > 0 {
                format!("{rate} hooks a second, handed without a wait")
            } else {
                format!("{clients} clients")
            },
            batches.len(),
            reads.map_or_else(
                || "no follower".to_owned(),
                |reads| format!("a follower ({reads} reads)")
            )
        ),
        hooked.said("hooks"),
        folded.said("folds"),
        format!(
            "commits without a sync that started the journal again: {}",
            spread(&mut of(&|noted| matches!(
                noted,
                Noted::Commit {
                    full: false,
                    restart: true,
                    ..
                }
            )))
        ),
        format!(
            "commits without a sync that met a sync of the syncer: {}",
            spread(&mut of(&|noted| matches!(
                noted,
                Noted::Commit {
                    full: false,
                    sync: true,
                    ..
                }
            )))
        ),
        format!(
            "commits without a sync that met none: {}",
            spread(&mut of(&|noted| matches!(
                noted,
                Noted::Commit {
                    full: false,
                    sync: false,
                    ..
                }
            )))
        ),
        format!(
            "commits without a sync that met a pass of the checkpointer: {}",
            spread(&mut of(&|noted| matches!(
                noted,
                Noted::Commit {
                    full: false,
                    pass: true,
                    ..
                }
            )))
        ),
        format!(
            "commits without a sync that met neither: {}",
            spread(&mut of(&|noted| matches!(
                noted,
                Noted::Commit {
                    full: false,
                    sync: false,
                    pass: false,
                    restart: false
                }
            )))
        ),
        format!(
            "the writer's own copies: {} whole of them; {}; frames before {:?}",
            copies.iter().filter(|copy| copy.2).count(),
            spread(&mut copies.iter().map(|copy| copy.0).collect::<Vec<_>>()),
            copies.iter().map(|copy| copy.1).max(),
        ),
        format!(
            "syncs of the syncer: {}",
            spread(&mut of(&|noted| noted == Noted::Sync))
        ),
        format!(
            "passes of the checkpointer: {}",
            spread(&mut of(&|noted| noted == Noted::Pass))
        ),
        format!(
            "syncs of the file by the checkpointer: {}",
            spread(&mut of(&|noted| noted == Noted::FileSync))
        ),
        format!(
            "the writer's waits for a pass: {}",
            spread(&mut of(&|noted| noted == Noted::CapWait))
        ),
        written(&noted, took),
    ];
    let over = |ms: u64| {
        hooked
            .answered
            .iter()
            .filter(|took| **took > Duration::from_millis(ms))
            .count()
    };
    lines.push(format!(
        "hooks answered after more than 50 ms: {}, 100 ms: {}, 250 ms: {}",
        over(50),
        over(100),
        over(250)
    ));
    for (noted, took, frames) in &noted {
        if matches!(noted, Noted::Commit { full: false, .. }) && *took > Duration::from_millis(30) {
            lines.push(format!(
                "  a slow commit: {:.1} ms, {frames} frames after it, {noted:?}",
                took.as_secs_f64() * 1_000.0
            ));
        }
    }
    lines.retain(|line| !line.is_empty());
    lines.join("\n")
}

/// The frames that the commits of a stream wrote into the journal, in the time that it took.
fn written(noted: &[(Noted, Duration, u32)], took: Duration) -> String {
    let (mut written, mut before) = (0_u64, 0_u32);
    for (noted, _, frames) in noted {
        if let Noted::Commit { restart, .. } = noted {
            written += u64::from(if *restart {
                *frames
            } else {
                frames.saturating_sub(before)
            });
            before = *frames;
        }
    }
    format!(
        "the journal: {written} frames written in {:.1} s, {:.0} a second",
        took.as_secs_f64(),
        written as f64 / took.as_secs_f64().max(f64::MIN_POSITIVE)
    )
}

#[test]
#[ignore = "a measure, run by hand: the writer under a stream of hooks and folds"]
fn the_writer_under_a_stream() {
    let days: u8 = std::env::var("HIVE_BENCH_DAYS")
        .ok()
        .and_then(|days| days.parse().ok())
        .unwrap_or(3);
    let limit: Option<i64> = std::env::var("HIVE_BENCH_LIMIT")
        .ok()
        .and_then(|limit| limit.parse().ok());
    // A lower cap than the store's, so that a run shows what the cap costs where it bites.
    let cap: Option<u32> = std::env::var("HIVE_BENCH_CAP")
        .ok()
        .and_then(|cap| cap.parse().ok());
    // A variant names its parts: `sync` (the checkpointer syncs the file after a pass that a
    // commit overtook), `serial` (that sync and the syncer's never at once), and `main` none.
    let knobs = |name: &str, limit| Knobs {
        syncer: true,
        pass_syncs: true,
        checkpoints: true,
        file_sync: name.contains("sync"),
        serial: name.contains("serial"),
        limit,
        cap,
    };
    let rounds: usize = std::env::var("HIVE_BENCH_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(3);
    let clients: usize = std::env::var("HIVE_BENCH_CLIENTS")
        .ok()
        .and_then(|clients| clients.parse().ok())
        .unwrap_or(16);
    let rate: u32 = std::env::var("HIVE_BENCH_RATE")
        .ok()
        .and_then(|rate| rate.parse().ok())
        .unwrap_or(0);
    // With a limit of the file of the journal, the runs compare it with the store's, and
    // otherwise the variants that `HIVE_BENCH_SET` names, in an order that turns by one each
    // round.
    let names =
        std::env::var("HIVE_BENCH_SET").unwrap_or_else(|_| "main sync sync+serial".to_owned());
    let set: Vec<Knobs> = match limit {
        Some(limit) => vec![knobs(&names, None), knobs(&names, Some(limit))],
        None => names.split(' ').map(|name| knobs(name, None)).collect(),
    };
    for round in 0..rounds {
        for at in 0..set.len() {
            let knobs = set[(round + at) % set.len()];
            println!(
                "round {round}: {}\n",
                stream(clients, rate, days, 1_500, 600, false, knobs)
            );
        }
    }
}

/// Hands a batch to the writer thread as a job that asks only that it be written, and gives the
/// frames that the journal held after the group before it.
fn grown(log: &crate::log::writer::Log, batch: Vec<String>) -> u32 {
    use crate::contract::Writer as _;
    let (answer, answers) = std::sync::mpsc::channel();
    log.run_as(
        super::Durability::Written,
        move |store: &mut super::SqliteStore| store.append(batch).map(|_| store.checkpoints.last()),
        move |done| {
            let _ = answer.send(done);
        },
    )
    .expect("the writer thread runs");
    answers
        .recv_timeout(Duration::from_secs(120))
        .expect("the writer thread answers")
        .expect("the store appends")
}

/// What a start after a crash costs where the journal holds `frames` frames. The store takes the
/// hooks of `days` days of `ep-7`, its journal copied as the store copies it, and then hooks with
/// no copy of the journal until it holds `frames` frames. A crash of the daemon leaves the
/// database, its journal and the files of the bodies as they stand, with the mark of an unclean
/// stop, which a copy of them taken while the writer is open stands for. The copy is opened as the
/// daemon opens its store, and two hooks are handed: the writer waits for the copy of the journal after
/// the group of the first, and the second waits behind it.
fn crashed(days: u8, frames: u32) -> String {
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;

    let queue = core::num::NonZeroUsize::new(1_024).expect("1024 is not zero");
    let texts = super::soak::ep_7();
    let (home, store) = super::soak::opened("bench-crash");
    let (log, running) = crate::log::writer::Log::start(store, queue).expect("the writer starts");
    for n in 0..days {
        for batch in super::soak::day(&texts, n).chunks(3) {
            let _ = grown(&log, batch.to_vec());
        }
    }
    let mut store = running.stop().expect("the writer thread stops");
    store.checkpoints.settled(Duration::from_secs(120));
    store.checkpoints.bound(super::checkpoint::Bounds {
        after: u32::MAX,
        most: u32::MAX,
    });
    store.checkpoints.cap(u32::MAX, u32::MAX);
    let (log, running) = crate::log::writer::Log::start(store, queue).expect("the writer starts");
    let (mut day, mut held) = (days, 0);
    while held < frames {
        for batch in super::soak::day(&texts, day).chunks(3) {
            held = grown(&log, batch.to_vec());
            if held >= frames {
                break;
            }
        }
        day = day.wrapping_add(1);
    }
    let store = running.stop().expect("the writer thread stops");
    let crashed = Home::new("bench-crashed").expect("a home of the kit");
    for name in [super::FILE.to_owned(), format!("{}-wal", super::FILE)] {
        std::fs::copy(home.folder().join(&name), crashed.folder().join(&name))
            .unwrap_or_else(|error| panic!("{name} is copied: {error}"));
    }
    copied(
        &home.folder().join(crate::blobs::FOLDER),
        &crashed.folder().join(crate::blobs::FOLDER),
    );
    store.close().expect("the store closes");
    let bytes = |name: &str| {
        std::fs::metadata(crashed.folder().join(name)).map_or(0, |file| file.len()) as f64
            / f64::from(1_u32 << 20)
    };
    let (database, journal) = (bytes(super::FILE), bytes(&format!("{}-wal", super::FILE)));
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(6))
        .expect("a seeded source never fails");
    let _ = record(true);
    let span = Span::start();
    let opened = super::SqliteStore::open(
        crashed.folder(),
        made,
        &super::local::Roots::default(),
        super::moving::Pause::none(),
    )
    .unwrap_or_else(|error| panic!("the store opens after the crash: {error}"));
    let opening = span.took();
    let checked = opened.checked.is_some();
    let (log, running) =
        crate::log::writer::Log::start(opened.store, queue).expect("the writer starts");
    let next = super::soak::day(&texts, day.wrapping_add(1));
    let (_, first) = handed(&log, next[..3].to_vec());
    let (_, second) = handed(&log, next[3..6].to_vec());
    let store = running.stop().expect("the writer thread stops");
    let noted = record(false);
    store.close().expect("the store closes");
    let copies: Vec<String> = noted
        .iter()
        .filter_map(|(noted, took, frames)| match noted {
            Noted::Pass => Some(format!(
                "{:.1} ms of {frames} frames, by a pass",
                took.as_secs_f64() * 1_000.0
            )),
            Noted::Copy { whole } => Some(format!(
                "{:.1} ms of {frames} frames{}",
                took.as_secs_f64() * 1_000.0,
                if *whole { ", whole" } else { "" }
            )),
            _ => None,
        })
        .collect();
    let ms = |time: Duration| time.as_secs_f64() * 1_000.0;
    format!(
        "a journal of {held} frames, {journal:.0} MiB, beside a database of {database:.0} MiB: the \
         opening {:.0} ms (checked: {checked}), the first hook answered after {:.1} ms, the \
         copies {copies:?}, the second hook answered after {:.1} ms",
        ms(opening),
        ms(first),
        ms(second)
    )
}

/// Copies every file under a folder, at any depth, into another.
fn copied(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|error| panic!("{} is made: {error}", to.display()));
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("an entry reads").path();
        let target = to.join(path.file_name().expect("an entry has a name"));
        if path.is_dir() {
            copied(&path, &target);
        } else {
            std::fs::copy(&path, &target)
                .unwrap_or_else(|error| panic!("{} is copied: {error}", path.display()));
        }
    }
}

#[test]
#[ignore = "a measure, run by hand: a start after a crash with a journal at each bound"]
fn a_start_after_a_crash_with_a_journal_at_each_bound() {
    let rounds: usize = std::env::var("HIVE_BENCH_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(1);
    for round in 0..rounds {
        for frames in [
            super::checkpoint::MOST,
            super::checkpoint::CAP,
            super::checkpoint::LAST,
        ] {
            println!("round {round}: {}", crashed(3, frames));
        }
    }
}
