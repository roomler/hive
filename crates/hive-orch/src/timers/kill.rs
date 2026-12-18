//! The kill test of the timers: a child sets, fires and cancels timers through the driver over a
//! store on disk, and is ended by the system at a point of [`super::points`]; the test opens the
//! store again, as the next start of the daemon would, rebuilds the book from it and drives on
//! until every timer that the jobs want has come due and fired. Then every timer that a committed
//! batch set fired once or was cancelled, none ended twice, no job fired twice for one due time,
//! and none fired that a committed batch cancelled.
//!
//! A round:
//!
//! 1. starts the child, this test executable with the test [`child`], in a home of the kit and in
//!    a group of the kit's process layer, with the home in [`ROUND`], the point and its visit in
//!    [`PARK_AT`], and its standard output in a pipe. The child opens the store of the home and
//!    runs [`LOOKS`] turns of a daemon ([`super::port::turn`]), one every [`STEP`] milliseconds of
//!    a simulated time, over three jobs ([`Jobs`]): one that is done at once every minute, one
//!    that asks outside every two minutes, and one that wants timers at sessions, of which one
//!    goes away and is cancelled as unwanted, one changes its due time and is replaced, one stays
//!    and fires, and one is wanted from the third minute on and fires after the restart;
//! 2. waits for `parked <point>` within [`ROUND_WAIT`], a timeout of a channel, and has the system
//!    end the child with what it started (`Group::end` with no wait). The child's input closes
//!    first, and a child that parked holds on past it for [`ROUND_WAIT`], so that the system's
//!    kill ends it and not its own leash; the round fails where the leash ended it;
//! 3. opens the store, rebuilds the book, and keeps it as the book at the kill;
//! 4. drives on with a new driver of a daemon that opened at [`RESTART`], over the same jobs and
//!    another source of randomness, one turn every [`STEP`] until [`END`], past every due time
//!    that the jobs want.
//!
//! One round for each point runs on the three systems in every change: at the second visit for
//! the timers that were set, and for those that were cancelled at the first visit after the
//! store committed the first cancel, so that the book at every kill holds a cancel. The nightly
//! lane runs a thousand rounds, at every point and every visit of it that a child makes, and holds
//! the same rules in each.

use core::time::Duration;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, MemoryStore, Reader as _, Store as _, StoreId};
use hive_store::log::follow::Followers;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Group;

use super::book::Book;
use super::drive::{Answer, Ask, Done, Driver, Run, Runner};
use super::plan::{Firing, Want, Wish};
use super::points::{PARK_AT, Point, parked as parked_here, passed};
use super::port::{Over, Port, Sources, turn};
use super::record::{JobName, Place, TimerId, TimerOutcome};
use super::when::When;

/// How long a round waits for a line of its child, a timeout of a channel: far past what it
/// takes.
const ROUND_WAIT: Duration = Duration::from_secs(60);

/// The variable that gives the child its home.
const ROUND: &str = "HIVE_TIMER_ROUND";

/// The name of [`child`] among the tests of the executable.
const CHILD: &str = "timers::kill::child";

/// The code with which a child ends where its input ended before the round ended it.
const LEASHED: i32 = 3;

/// The file that a child writes in its home before its leash ends it.
const LEASH_FIRED: &str = "leashed.txt";

/// One minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// The simulated time between two turns, in milliseconds.
const STEP: i64 = 30_000;

/// The turns of the child.
const LOOKS: i64 = 12;

/// When the daemon opens again after the kill, past every turn of the child.
const RESTART: i64 = 10 * MINUTE;

/// The last turn after the restart, past every due time that the jobs want.
const END: i64 = 20 * MINUTE;

/// The instant `millis` after the start of every round.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).expect("an instant of Hive")
}

/// The node of the daemon.
fn node() -> NodeId {
    NodeId::new(at(0), [9; RANDOM_BYTES])
}

/// A job of a name.
fn job(name: &str) -> JobName {
    name.parse().expect("a name of a job")
}

/// The place of the session of the number `n`, of the agent and the run of that number.
fn session(n: u8) -> Place {
    Place {
        run: Some(RunId::new(at(0), [n; RANDOM_BYTES])),
        agent: Some(AgentId::new(at(0), [n; RANDOM_BYTES])),
        session: Some(SessionId::new(at(0), [n; RANDOM_BYTES])),
    }
}

/// The place of the wish that goes away before its due time, and is cancelled as unwanted.
const GOES: u8 = 1;
/// The place of the wish that stays, and fires.
const STAYS: u8 = 2;
/// The place of the wish whose due time changes, and is replaced.
const MOVES: u8 = 3;
/// The place of the wish that comes after the first cancel, and fires after the restart.
const LATE: u8 = 4;

/// The jobs of a round, which want by the time of the look alone, so that the child and the
/// daemon after the restart want alike.
struct Jobs;

impl Runner for Jobs {
    fn wants(&self, _: &Book, _: &Followers, now: Timestamp) -> Vec<(JobName, Want)> {
        let minutes = |n: u64| {
            When::Every(hive_core::time::Duration::from_millis(n * 60_000).expect("a length"))
        };
        let mut wishes = Vec::new();
        if now < at(3 * MINUTE) {
            wishes.push(wish(GOES, 100 * MINUTE));
        }
        wishes.push(wish(STAYS, 4 * MINUTE));
        let moved = if now < at(2 * MINUTE) { 10 } else { 5 };
        wishes.push(wish(MOVES, moved * MINUTE));
        if now >= at(3 * MINUTE) {
            wishes.push(wish(LATE, 8 * MINUTE));
        }
        vec![
            (job("every"), Want::Again(minutes(1))),
            (job("asks"), Want::Again(minutes(2))),
            (job("these"), Want::These(wishes)),
        ]
    }

    fn run(&mut self, firing: &Firing, _: &Followers, _: Timestamp) -> Run {
        if firing.job == job("asks") {
            Run::Outside(Ask::Limits)
        } else {
            Run::Done(Done {
                outcome: TimerOutcome::Ran,
                texts: Vec::new(),
            })
        }
    }

    fn finish(&mut self, _: &Firing, answer: Answer, _: &Followers, _: Timestamp) -> Done {
        Done {
            outcome: answer.outcome(),
            texts: Vec::new(),
        }
    }
}

/// A wish of the job `these` at the session `n`, due at `due`.
fn wish(n: u8, due: i64) -> Wish {
    Wish {
        place: session(n),
        key: None,
        due: at(due),
    }
}

/// Opens the store of a home, as the daemon does.
fn open(home: &Path) -> Result<SqliteStore, String> {
    SqliteStore::open(
        home,
        Draw::given(at(0), [5; RANDOM_BYTES]),
        &Roots::default(),
        Pause::none(),
    )
    .map(|opened| opened.store)
    .map_err(|error| format!("the store of {} does not open: {error}", home.display()))
}

/// One turn at `millis`, with the source of randomness of a daemon: `seed` names the daemon.
fn turn_at(
    driver: &mut Driver,
    port: &mut dyn Port,
    book: &mut Book,
    millis: i64,
    seed: u64,
) -> Result<(), String> {
    let clock = SimulatedClock::new(at(millis));
    let entropy = SeededEntropy::new(seed.wrapping_mul(1_000_003) ^ millis.unsigned_abs());
    let sources = Sources {
        clock: &clock,
        entropy: &entropy,
        answer: &|_| Answer::Done(1),
    };
    turn(driver, port, book, &mut Jobs, at(millis), &sources)
        .map_err(|stopped| format!("the turn at {millis} stopped: {stopped:?}"))
}

/// The book at the kill and the book after the restart, of one round.
struct Round {
    killed: Book,
    last: Book,
}

/// Plays one round, ended at the visit of a point, and gives the two books.
fn round(point: Point, visit: u64) -> Result<Round, String> {
    let home = Home::new("timers-kill").map_err(|error| format!("a home of the kit: {error}"))?;
    ended(home.folder(), point, visit)?;
    let mut port = Over::new(open(home.folder())?);
    let mut book = Book::new();
    port.catch_up(&mut book)
        .map_err(|error| format!("the book is not read: {error}"))?;
    let killed = book.clone();
    let mut driver = Driver::new(at(RESTART), node());
    let mut now = RESTART;
    while now <= END {
        turn_at(&mut driver, &mut port, &mut book, now, 2)?;
        now += STEP;
    }
    Ok(Round { killed, last: book })
}

/// Starts the child, waits for it to park at the visit of the point, and has the system end it.
fn ended(home: &Path, point: Point, visit: u64) -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("the path of the test executable: {error}"))?;
    let failures = home.join("child-errors.txt");
    let errors = std::fs::File::create(&failures)
        .map_err(|error| format!("{}: {error}", failures.display()))?;
    let mut command = Command::new(executable);
    // A child that the system ends while it writes its profile of line coverage leaves a profile
    // cut short, which fails the merge of the whole run: it writes it into its home instead.
    command
        .args([CHILD, "--exact", "--ignored", "--nocapture"])
        .env(ROUND, home)
        .env("LLVM_PROFILE_FILE", home.join("child-%p.profraw"))
        .env(PARK_AT, format!("{}:{visit}", point.name()));
    let mut group = Group::new();
    let place = group
        .start_with("child", command, Stdio::piped(), Stdio::from(errors))
        .map_err(|error| format!("the child did not start: {error}"))?;
    let output = group
        .at(place)
        .and_then(|child| child.take_output())
        .ok_or("the child has no output")?;
    let (sender, lines) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if line.as_ref().is_err() || sender.send(line.unwrap_or_default()).is_err() {
                break;
            }
        }
    });
    let waited = parked(&lines, point);
    let end = group.end(place, Duration::ZERO);
    drop(lines);
    let _ = reader.join();
    let left = group.left();
    let leashed = home.join(LEASH_FIRED);
    waited.map_err(|why| {
        let said = std::fs::read_to_string(&failures).unwrap_or_default();
        format!("{why}. What the child wrote on its errors: {said}")
    })?;
    end.map_err(|error| format!("the child was not ended: {error}"))?;
    if leashed.exists() {
        return Err("the child's leash ended it, and not the system's kill".to_owned());
    }
    if !left.is_empty() {
        return Err(format!("the round left processes that run: {left:?}"));
    }
    Ok(())
}

/// Waits for the line of the child that says it parked at the point.
fn parked(lines: &Receiver<String>, point: Point) -> Result<(), String> {
    let wanted = format!("parked {}", point.name());
    loop {
        match lines.recv_timeout(ROUND_WAIT) {
            Ok(line) if line == wanted => return Ok(()),
            Ok(line) if line.starts_with("parked ") || line == "done" => {
                return Err(format!(
                    "the child said {line:?}, where it parks at {point:?}"
                ));
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "the child did not park at {point:?} within {ROUND_WAIT:?}"
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!("the child ended before it parked at {point:?}"));
            }
        }
    }
}

/// Holds what is true of every round: no timer ended twice, and no job fired twice for one due
/// time at one place.
fn held_in_every_round(round: &Round) -> Result<(), String> {
    if round.last.twice() != 0 {
        return Err(format!("{} timers ended twice", round.last.twice()));
    }
    for name in ["every", "asks", "these"] {
        let mut dues: Vec<(Timestamp, Option<Place>)> = round
            .last
            .fired(&job(name))
            .into_iter()
            .map(|(_, fired)| {
                let place = round.last.entry(fired.timer).map(|entry| entry.place);
                (fired.due, place)
            })
            .collect();
        let all = dues.len();
        dues.sort_unstable_by_key(|(due, place)| (*due, place.map(|p| p.session)));
        dues.dedup();
        if dues.len() != all {
            return Err(format!("the job {name} fired twice for one due time"));
        }
    }
    let fired_at = |n: u8| {
        round
            .last
            .fired(&job("these"))
            .into_iter()
            .filter(|(_, fired)| {
                round
                    .last
                    .entry(fired.timer)
                    .is_some_and(|entry| entry.place == session(n))
            })
            .count()
    };
    let times = [GOES, STAYS, MOVES, LATE].map(fired_at);
    if times != [0, 1, 1, 1] {
        return Err(format!(
            "the wishes fired {times:?} times, where they fire 0, 1, 1 and 1"
        ));
    }
    Ok(())
}

/// Holds what is true after the kill of every round: each timer live at the kill ended after the
/// restart, fired, or cancelled where its wish went away or moved; and none due before [`END`]
/// is left live. Gives how many timers were live at the kill.
fn held_after_the_kill(round: &Round) -> Result<usize, String> {
    let live = round.killed.live();
    for (timer, entry) in &live {
        let end = round.last.end(*timer);
        let cancels = entry.job == job("these")
            && (entry.place == session(GOES) || entry.place == session(MOVES));
        if !end.is_some_and(|end| end.fired.is_some() || cancels) {
            return Err(format!(
                "the timer {timer} of {}, live at the kill, ended as {end:?}",
                entry.job
            ));
        }
    }
    let left = round.last.timers().into_iter().find(|timer| {
        !round.last.ended(*timer)
            && round
                .last
                .entry(*timer)
                .is_some_and(|entry| entry.due <= at(END))
    });
    if let Some(timer) = left {
        return Err(format!(
            "the timer {timer}, due before the end, is left live"
        ));
    }
    Ok(live.len())
}

/// The timers that a committed batch cancelled in a book.
fn cancelled(book: &Book) -> Vec<TimerId> {
    book.timers()
        .into_iter()
        .filter(|timer| book.end(*timer).is_some_and(|end| end.fired.is_none()))
        .collect()
}

/// A timer that a committed batch set fires once after the restart, unless a look cancels it:
/// none is left live, and none of a job that never cancels is cancelled.
#[test]
fn a_timer_set_before_a_kill_fires_once_after_the_restart_at_every_point() {
    let mut live_at_a_kill = 0;
    for point in Point::ALL {
        let round = round(*point, 2).unwrap_or_else(|why| panic!("{point:?}: {why}"));
        held_in_every_round(&round).unwrap_or_else(|why| panic!("{point:?}: {why}"));
        live_at_a_kill +=
            held_after_the_kill(&round).unwrap_or_else(|why| panic!("{point:?}: {why}"));
    }
    assert!(live_at_a_kill > 0, "no round was ended with a live timer");
}

/// A timer whose cancel a committed batch holds never fires after the restart: each round parks
/// at the first visit of its point after the store committed the first cancel, and the book at
/// the kill holds that cancel.
#[test]
fn a_timer_cancelled_before_a_kill_never_fires_at_every_point() {
    let visits = visits_after_the_first_cancel(&passed_by_a_child());
    for (point, visit) in Point::ALL.iter().zip(visits) {
        let visit = visit.unwrap_or_else(|| {
            panic!("{point:?}: the turns of a child do not reach it after the first cancel")
        });
        let round = round(*point, visit).unwrap_or_else(|why| panic!("{point:?}:{visit}: {why}"));
        held_in_every_round(&round).unwrap_or_else(|why| panic!("{point:?}:{visit}: {why}"));
        let cancels = cancelled(&round.killed);
        assert!(
            !cancels.is_empty(),
            "{point:?}:{visit}: the book at the kill holds no cancel"
        );
        for timer in cancels {
            assert!(
                round.last.end(timer).is_some_and(|end| end.fired.is_none()),
                "{point:?}:{visit}: the timer {timer}, cancelled before the kill, fired after it"
            );
        }
    }
}

/// A firing made again, by a daemon that opened again over a book that does not hold it, draws the
/// ids of the first, and the store keeps the first alone.
#[test]
fn a_firing_written_twice_holds_one_id_and_the_store_keeps_it_once() {
    let home = Home::new("timers-twice").expect("a home of the kit");
    let mut port = Over::new(open(home.folder()).expect("the store opens"));
    let mut book = Book::new();
    let mut driver = Driver::new(at(0), node());
    turn_at(&mut driver, &mut port, &mut book, 0, 1).expect("the turn of the sets");
    let before = book.clone();
    let firing_of = |driver: &mut Driver, book: &Book, millis: i64| {
        let clock = SimulatedClock::new(at(millis));
        let entropy = SeededEntropy::new(1);
        let looked = driver
            .look(
                book,
                &Followers::new(),
                &mut Jobs,
                at(millis),
                (&clock, &entropy),
            )
            .expect("a look");
        looked
            .batches
            .into_iter()
            .map(|pending| pending.batch)
            .find(|batch| {
                batch.ends.len() == 1
                    && before
                        .entry(batch.ends[0])
                        .is_some_and(|entry| entry.job == job("every"))
            })
            .expect("the firing of the job every")
    };
    let first = firing_of(&mut driver, &book, MINUTE);
    let answers = port.append(first.texts.clone()).expect("the store answers");
    assert!(
        answers
            .iter()
            .all(|answer| matches!(answer, Appended::New(_))),
        "{answers:?}"
    );
    // The answer was lost: the store opens again, and a daemon over the book before the commit
    // makes the firing again, a minute later.
    let Over { store, .. } = port;
    store.close().expect("the store closes");
    let mut port = Over::new(open(home.folder()).expect("the store opens again"));
    let second = firing_of(
        &mut Driver::new(at(2 * MINUTE), node()),
        &before,
        2 * MINUTE,
    );
    assert_eq!(first.ends, second.ends);
    assert_eq!(ids(&first.texts), ids(&second.texts));
    assert_ne!(first.texts, second.texts, "the second firing began later");
    let answers = port.append(second.texts).expect("the store answers");
    assert!(
        answers
            .iter()
            .all(|answer| matches!(answer, Appended::Kept { .. })),
        "{answers:?}"
    );
    let mut last = Book::new();
    port.catch_up(&mut last).expect("the book is read");
    assert_eq!(last.twice(), 0);
    let end = last.end(first.ends[0]).expect("the timer ended");
    assert_eq!(
        end.fired.as_ref().map(|fired| fired.began),
        Some(at(MINUTE))
    );
    let held = port.store.reader().counts().expect("the store counts");
    assert!(held.kept_out >= 2, "{held:?}");
}

/// The ids of the events of stored texts, in their order.
fn ids(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .map(|text| {
            let value: serde_json::Value = serde_json::from_str(text).expect("a text of JSON");
            value["id"].as_str().unwrap_or_default().to_owned()
        })
        .collect()
}

/// The points that the turns of a child reach, in their order: the turns run on a thread of their
/// own over a store in memory, where nothing parks.
fn passed_by_a_child() -> Vec<Point> {
    std::thread::spawn(|| {
        let store = MemoryStore::new(StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES])));
        let mut port = Over::new(store);
        let mut book = Book::new();
        let mut driver = Driver::new(at(0), node());
        for look in 0..LOOKS {
            turn_at(&mut driver, &mut port, &mut book, look * STEP, 1).expect("a turn");
        }
        passed()
    })
    .join()
    .expect("the turns of a child")
}

/// The visits of each point in the turns of a child, in the order of [`Point::ALL`].
fn visits_of_a_child() -> Vec<u64> {
    let passed = passed_by_a_child();
    Point::ALL
        .iter()
        .map(|point| passed.iter().filter(|each| *each == point).count() as u64)
        .collect()
}

/// For each point, in the order of [`Point::ALL`], its first visit after the first batch that
/// cancels was sent, and so after the store committed it, where the turns reach it again.
fn visits_after_the_first_cancel(passed: &[Point]) -> Vec<Option<u64>> {
    let Some(sent) = passed.iter().position(|each| *each == Point::CancelSent) else {
        return vec![None; Point::ALL.len()];
    };
    Point::ALL
        .iter()
        .map(|point| {
            let after = passed[sent + 1..].iter().position(|each| each == point)?;
            let upto = &passed[..=sent + 1 + after];
            Some(upto.iter().filter(|each| *each == point).count() as u64)
        })
        .collect()
}

/// The turns of a child visit every point twice at the least, so that each round of the tests
/// above parks where it says.
#[test]
fn the_turns_of_a_child_visit_every_point_twice_at_the_least() {
    let visits = visits_of_a_child();
    assert!(
        visits.iter().all(|n| *n >= 2),
        "{:?}",
        Point::ALL.iter().zip(&visits).collect::<Vec<_>>()
    );
}

/// A thousand rounds, at every point and every visit of it that a child makes, in turn.
#[test]
#[ignore = "every night: a thousand rounds of killing the driver"]
fn a_thousand_rounds_of_killing_the_driver() {
    let visits = visits_of_a_child();
    for n in 0..1000_u64 {
        let which = usize::try_from(n).unwrap_or_default() % Point::ALL.len();
        let point = Point::ALL[which];
        let visit = 1 + (n / Point::ALL.len() as u64) % visits[which].max(1);
        let round =
            round(point, visit).unwrap_or_else(|why| panic!("{n}, {point:?}:{visit}: {why}"));
        held_in_every_round(&round).unwrap_or_else(|why| panic!("{n}, {point:?}:{visit}: {why}"));
        held_after_the_kill(&round).unwrap_or_else(|why| panic!("{n}, {point:?}:{visit}: {why}"));
    }
}

/// Writes a line on the standard output at once, for the round that reads it.
fn say(line: &str) {
    let mut output = std::io::stdout().lock();
    let _ = writeln!(output, "{line}");
    let _ = output.flush();
}

/// The child of a round. Run without the variable of a round, it does nothing.
#[test]
#[ignore = "the child of the kill test, which a round starts"]
fn child() {
    let Some(home) = std::env::var_os(ROUND).map(PathBuf::from) else {
        return;
    };
    // The child ends with its input, as a program of the kit does: the round holds the input, so
    // a round that stops without ending its child leaves no child that stands still. A child that
    // parked holds on past the end of its input, within the wait of a round, so that the system's
    // kill that follows ends it, and says in its home where its leash ended it.
    let leash = home.join(LEASH_FIRED);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
        if parked_here() {
            let (_keep, never) = mpsc::channel::<()>();
            let _ = never.recv_timeout(ROUND_WAIT);
        }
        let _ = std::fs::write(&leash, "the leash ended the child\n");
        std::process::exit(LEASHED);
    });
    let mut port = Over::new(open(&home).unwrap_or_else(|why| panic!("{why}")));
    let mut book = Book::new();
    port.catch_up(&mut book).expect("the book is read");
    let mut driver = Driver::new(at(0), node());
    for look in 0..LOOKS {
        turn_at(&mut driver, &mut port, &mut book, look * STEP, 1)
            .unwrap_or_else(|why| panic!("{why}"));
    }
    say("done");
    let (_keep, never) = mpsc::channel::<()>();
    let _ = never.recv();
}
