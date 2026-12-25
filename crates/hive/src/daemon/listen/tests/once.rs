//! A command that acts, sent again after the daemon started again (`once.rs`), over a whole daemon with
//! its store and its home. No build of phase 1 serves the commands of a session, so [`Acts`] answers them.

use std::io::{BufRead as _, BufReader};
use std::process::{Command as Program, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize};

use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_core::actor::Actor;
use hive_core::clock::draw;
use hive_core::event::session::{Ended, Interrupted, Launched};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, PersonId};
use hive_core::spine::EndCause;
use hive_store::contract::{Appended, StoreError};
use hive_testkit::mock_api::golden::GoldenLog;

use super::*;
use crate::daemon::hub::testing::{COMMITS, Cutting, DROPPED, NOT_COMMITTED, hub_with};
use crate::daemon::once::{
    Acted, FILE, MADE_AHEAD, NOT_WHOLE, NOT_WRITTEN, NOT_YET, Once, STOP_BY_HAND, UNREAD, UNSAID,
};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Reply, Sent, Serving};

/// The time of the clock of a test, at which the ids of its commands are made.
const AT: i64 = 1_893_456_000_000;

/// The path of a launch, and that of a prompt.
const PATHS: [&str; 2] = [
    "/v1/sessions",
    "/v1/sessions/019af463-8f9b-7001-8203-040506070809/prompt",
];

const BODY: &[u8] = br#"{"brief":"Bake two trays of plum tarts"}"#;

/// How long a test waits for the helper to start its daemon: far past what a system takes for it.
const WAIT: Duration = Duration::from_secs(120);

/// What the job of a command does.
#[derive(Clone)]
enum Does {
    /// Appends the text and records the command with it.
    Records(String),
    /// Takes the file of the commands away, and then appends the text and records the command with it.
    TakesAndRecords(PathBuf, String),
    /// Writes nothing.
    Refuses,
    /// Is refused before there is a job as long as that is said, and then does as `Records`.
    RefusesAtOnce(Arc<AtomicBool>, String),
    /// Fails, as where the store does not take what it writes.
    Fails,
    /// Says so on the standard output, and never ends.
    Waits,
}

/// The sessions of a test: each command of theirs does the same.
struct Acts {
    does: Does,
    ran: Arc<AtomicUsize>,
}

impl Serve for Acts {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    fn answer(&self, _asking: Asking<'_>, _serving: &Serving<'_>) -> Reply {
        let (does, ran) = (self.does.clone(), Arc::clone(&self.ran));
        let refused = |code| server::problem(&Problem::new(code, "The test says so."), &[]);
        if let Does::RefusesAtOnce(refuses, _) = &does
            && refuses.load(Ordering::SeqCst)
        {
            return Reply::Whole(refused(ErrorCode::NotFound));
        }
        Reply::Command(Command::new(
            move |writing| {
                ran.fetch_add(1, Ordering::SeqCst);
                if let Does::TakesAndRecords(place, _) = &does {
                    fs::remove_file(place).expect("the file goes");
                }
                match does {
                    Does::Records(text)
                    | Does::TakesAndRecords(_, text)
                    | Does::RefusesAtOnce(_, text) => {
                        let value: serde_json::Value =
                            serde_json::from_str(&text).expect("an event is JSON");
                        let event = serde_json::from_value(value["id"].clone())
                            .expect("an event has an id");
                        match writing.writer().append(vec![text])?.first() {
                            Some(Appended::New(at)) => Ok(Decided::Recorded { event, at: *at }),
                            other => panic!("the text was not new: {other:?}"),
                        }
                    }
                    Does::Refuses => Ok(Decided::Refused(refused(ErrorCode::CommandRefused))),
                    Does::Fails => Err(StoreError::new("the test fails the job")),
                    Does::Waits => {
                        println!("{BEGAN}");
                        loop {
                            thread::park();
                        }
                    }
                }
            },
            refused(ErrorCode::CommandConflict),
        ))
    }
}

/// The text of an event that a command of a test records.
fn text() -> String {
    let log = GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
        .unwrap_or_else(|why| panic!("{why}"));
    log.texts.into_iter().next().expect("the log has an event")
}

/// The text of the event that says that Hive launched a session.
fn launched() -> String {
    let data = Data::SessionLaunched(Launched {
        rotation: None,
        carry: None,
        continues: None,
    });
    of_the_session(AT, Source::Hive, None, data)
}

/// The text of the event `data` of that session, which `source` gave at `millis`.
fn of_the_session(millis: i64, source: Source, actor: Option<Actor>, data: Data) -> String {
    let at = Timestamp::from_unix_millis(AT).expect("a time");
    let gave = Timestamp::from_unix_millis(millis).expect("a time");
    let event = Event::new(EventFields {
        id: EventId::new(gave, [1; RANDOM_BYTES]),
        at: gave,
        node: NodeId::new(at, [2; RANDOM_BYTES]),
        source,
        run: Some(RunId::new(at, [3; RANDOM_BYTES])),
        agent: Some(AgentId::new(at, [4; RANDOM_BYTES])),
        session: Some(SessionId::new(at, [5; RANDOM_BYTES])),
        turn: None,
        actor,
        data,
    });
    serde_json::to_string(&event.expect("an event")).expect("its text")
}

/// The id of the command `n`.
fn id(n: u64) -> String {
    made_at(AT, n)
}

/// The id of the command `n` that a client made at `millis`.
fn made_at(millis: i64, n: u64) -> String {
    let at = Timestamp::from_unix_millis(millis).expect("a time");
    let drawn = draw(&SimulatedClock::new(at), &SeededEntropy::new(n)).expect("a draw");
    drawn.uuid().to_string()
}

/// The hub of `started` takes the commands of a session, each of which does `does`: how many ran.
fn acts(started: &Started, does: Does) -> Arc<AtomicUsize> {
    let ran = Arc::default();
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.steered();
    hub.serving_in_place_of_the_server(Box::new(Acts {
        does,
        ran: Arc::clone(&ran),
    }));
    ran
}

/// The status and the body of the answer to the command `id`, sent to `path` with `body`.
fn sent(started: &Started, path: &str, id: &str, body: &[u8]) -> (u16, String) {
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = hub.handle(&Request {
        method: "POST",
        path,
        query: "",
        headers: &[
            ("Host", &host),
            ("Authorization", &bearer),
            ("Hive-Command", id),
        ],
        body,
    });
    let body = String::from_utf8_lossy(&answer.body).into_owned();
    (answer.status, body)
}

fn ran(count: &AtomicUsize) -> usize {
    count.load(Ordering::SeqCst)
}

/// A client that lost the answer sends the command again to a daemon that started again: it is answered
/// as before and not done again, and its id with another body is a conflict. One of which nothing was
/// done runs.
#[test]
fn a_command_that_acts_is_answered_as_before_after_a_start_again() {
    for path in PATHS {
        let home = TestHome::new("acts").expect("a home of the test");
        let first = started_by(&home, Diagnostics::new().0, 7);
        let count = acts(&first, Does::Records(text()));
        let answer = sent(&first, path, &id(1), BODY);
        assert_eq!(answer.0, 202, "{path}: {}", answer.1);
        assert_eq!(sent(&first, path, &id(1), BODY), answer);
        assert_eq!(ran(&count), 1);
        stop(first).expect("the daemon stops");

        let second = started_by(&home, Diagnostics::new().0, 8);
        let count = acts(&second, Does::Refuses);
        assert_eq!(sent(&second, path, &id(1), BODY), answer);
        assert_eq!(sent(&second, path, &id(1), b"{}").0, 409);
        assert_eq!(ran(&count), 0, "{path}: nothing is done again");
        let refused = sent(&second, path, &id(2), BODY);
        assert_eq!((refused.0, ran(&count)), (422, 1));
        assert_eq!(sent(&second, path, &id(2), BODY), refused);
        assert_eq!(ran(&count), 1);
        stop(second).expect("the daemon stops");

        let third = started_by(&home, Diagnostics::new().0, 9);
        let count = acts(&third, Does::Refuses);
        assert_eq!(sent(&third, path, &id(2), BODY).0, 422);
        assert_eq!(ran(&count), 1, "{path}: what was refused is asked again");
        assert_eq!(sent(&third, path, &id(1), BODY), answer);
        assert_eq!(ran(&count), 1);
        stop(third).expect("the daemon stops");
    }
}

/// Where the file does not take the command, it is refused and nothing is done. Where it did not read at
/// the start, the refusal does not say that nothing was done before. That of a stop says how the session is
/// ended by hand. The log of the daemon says why.
#[test]
fn a_command_that_the_file_does_not_take_does_nothing() {
    let stop_of = "/v1/sessions/019af463-8f9b-7001-8203-040506070809/stop";
    for (at_the_start, code, words, path) in [
        (true, 500, UNREAD, PATHS[0]),
        (false, 422, NOT_WRITTEN, PATHS[0]),
        (false, 422, NOT_WRITTEN, stop_of),
    ] {
        let home = TestHome::new("acts-unwritten").expect("a home of the test");
        let blocks = || fs::create_dir(home.folder().join(FILE)).expect("a folder at its place");
        if at_the_start {
            blocks();
        }
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_by(&home, diagnostics, 7);
        let count = acts(&started, Does::Records(text()));
        if !at_the_start {
            blocks();
        }
        let (status, body) = sent(&started, path, &id(1), BODY);
        assert_eq!(status, code, "{body}");
        assert!(body.contains(words), "{body}");
        assert_eq!(body.contains(STOP_BY_HAND), path == stop_of, "{body}");
        assert_eq!(ran(&count), 0);
        stop(started).expect("the daemon stops");
        let said = queue.taken();
        let of_file = said.lines().filter(|line| line.contains(FILE)).count();
        assert_eq!(of_file, 1, "at the start: {at_the_start}: {said:?}");
    }
}

/// A start that finds no file, though the log holds a session that Hive launched, does no command of before
/// it again, and says so. One that is made after the start runs.
#[test]
fn a_command_of_before_a_start_that_finds_no_file_is_not_done_again() {
    let home = TestHome::new("acts-lost").expect("a home of the test");
    let first = started_by(&home, Diagnostics::new().0, 7);
    acts(&first, Does::Records(launched()));
    let answer = sent(&first, PATHS[0], &id(1), BODY);
    assert_eq!(answer.0, 202, "{}", answer.1);
    stop(first).expect("the daemon stops");
    fs::remove_file(home.folder().join(FILE)).expect("the file goes");

    let after = Timestamp::from_unix_millis(AT + 1000).expect("a time");
    let clock = Arc::new(SimulatedClock::new(after));
    let (diagnostics, queue) = Diagnostics::new();
    let second = started_at(&home, diagnostics, 8, clock);
    let count = acts(&second, Does::Records(text()));
    let (status, body) = sent(&second, PATHS[0], &id(1), BODY);
    assert_eq!(status, 500, "{body}");
    assert!(body.contains(NOT_WHOLE), "{body}");
    assert_eq!(ran(&count), 0);
    let new = draw(&SimulatedClock::new(after), &SeededEntropy::new(2)).expect("a draw");
    let answer = sent(&second, PATHS[0], &new.uuid().to_string(), BODY);
    assert_eq!((answer.0, ran(&count)), (202, 1), "{}", answer.1);
    stop(second).expect("the daemon stops");
    let said = queue.taken();
    let of_file = said.lines().filter(|line| line.contains(FILE)).count();
    assert_eq!(of_file, 1, "{said:?}");
}

/// Where the clock was set back before such a start, a command of before is not done again though its id was
/// made after that start, and no new one is done, up to the newest event by which Hive recorded one. The answer
/// says until when. A time that a harness stated counts for nothing.
#[test]
fn no_command_runs_after_a_lost_file_until_the_clock_is_past_the_newest_one() {
    let home = TestHome::new("acts-set-back").expect("a home of the test");
    let drawn = |n| draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(n));
    let person = drawn(3).expect("a draw").id(PersonId::new);
    let interrupted = Data::SessionInterrupted(Interrupted {});
    let ended = Data::SessionEnded(Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    });
    let by = Some(Actor::Person { person });
    for (n, text) in [
        (1, launched()),
        (
            2,
            of_the_session(AT + 60_000, Source::Hive, by, interrupted),
        ),
        (3, of_the_session(AT + 3_600_000, Source::Hook, None, ended)),
    ] {
        // A daemon of its own for each: the part that a test puts in first answers every command.
        let before = started_by(&home, Diagnostics::new().0, 10 + n);
        acts(&before, Does::Records(text));
        let answer = sent(&before, PATHS[0], &id(n), BODY);
        assert_eq!(answer.0, 202, "{n}: {}", answer.1);
        stop(before).expect("the daemon stops");
    }
    fs::remove_file(home.folder().join(FILE)).expect("the file goes");

    let back = Timestamp::from_unix_millis(AT - 120_000).expect("a time");
    let clock = Arc::new(SimulatedClock::new(back));
    let second = started_at(&home, Diagnostics::new().0, 8, Arc::clone(&clock));
    let count = acts(&second, Does::Records(text()));
    let until = Timestamp::from_unix_millis(AT + 60_000).expect("a time");
    for id in [id(1), made_at(AT - 120_000, 9)] {
        let (status, body) = sent(&second, PATHS[0], &id, BODY);
        assert_eq!(status, 500, "{body}");
        assert!(body.contains(NOT_YET), "{body}");
        assert!(body.contains(&until.to_string()), "{body}");
    }
    assert_eq!(ran(&count), 0);
    clock.advance(hive_core::time::Duration::from_millis(180_001).expect("a span"));
    let (status, body) = sent(&second, PATHS[0], &id(1), BODY);
    assert_eq!(status, 500, "{body}");
    assert!(body.contains(NOT_WHOLE), "{body}");
    let new = sent(&second, PATHS[0], &made_at(AT + 60_001, 9), BODY);
    assert_eq!((new.0, ran(&count)), (202, 1), "{}", new.1);
    stop(second).expect("the daemon stops");
}

/// A command that its part refuses at once, as a stop of a session that is gone since, is answered as it
/// was before, in the same daemon and after a start again. One that never came is refused, and the file
/// says nothing of it.
#[test]
fn a_command_that_was_done_is_answered_so_where_it_is_refused_at_once_now() {
    let home = TestHome::new("acts-at-once").expect("a home of the test");
    let first = started_by(&home, Diagnostics::new().0, 7);
    acts(&first, Does::Records(text()));
    let answer = sent(&first, PATHS[1], &id(1), BODY);
    assert_eq!(answer.0, 202, "{}", answer.1);
    stop(first).expect("the daemon stops");
    let second = started_by(&home, Diagnostics::new().0, 8);
    let refuses = Arc::new(AtomicBool::new(true));
    let count = acts(
        &second,
        Does::RefusesAtOnce(Arc::clone(&refuses), launched()),
    );
    let lines = fs::read(home.folder().join(FILE)).expect("the file");
    for _ in 0..2 {
        assert_eq!(sent(&second, PATHS[1], &id(1), BODY), answer);
        assert_eq!(sent(&second, PATHS[1], &id(1), b"{}").0, 409);
        assert_eq!(sent(&second, PATHS[1], &id(2), BODY).0, 404);
    }
    assert_eq!(ran(&count), 0);
    let after = fs::read(home.folder().join(FILE)).expect("the file");
    assert_eq!(after, lines, "nothing began");
    // What was refused at once is asked again, as the part may take it by now.
    refuses.store(false, Ordering::SeqCst);
    let answer = sent(&second, PATHS[1], &id(2), BODY);
    assert_eq!((answer.0, ran(&count)), (202, 1), "{}", answer.1);
    stop(second).expect("the daemon stops");
}

/// Where the file does not take what became of a command, the client is answered all the same, and the log
/// of the daemon says it.
#[test]
fn an_end_that_the_file_does_not_take_is_said() {
    let home = TestHome::new("acts-unended").expect("a home of the test");
    let (diagnostics, queue) = Diagnostics::new();
    let started = started_by(&home, diagnostics, 7);
    let takes = Does::TakesAndRecords(home.folder().join(FILE), text());
    let count = acts(&started, takes);
    let answer = sent(&started, PATHS[0], &id(1), BODY);
    assert_eq!(answer.0, 202, "{}", answer.1);
    let said = queue.taken();
    let of_file = said.lines().filter(|line| line.contains(FILE)).count();
    assert_eq!(of_file, 1, "{said:?}");
    assert!(said.contains(&id(1)), "{said:?}");
    let from = "From the next start on it is not known";
    assert!(said.contains(from) && !said.contains("again"), "{said:?}");
    assert_eq!(sent(&started, PATHS[0], &id(1), BODY), answer);
    assert_eq!(sent(&started, PATHS[0], &id(2), BODY).0, 500);
    assert_eq!(ran(&count), 1);
    stop(started).expect("the daemon stops");
}

/// The tick of the ends sees that the file went while the daemon runs, and the log of the daemon says so.
#[test]
fn the_tick_says_that_the_file_went() {
    let home = TestHome::new("acts-gone").expect("a home of the test");
    let (diagnostics, queue) = Diagnostics::new();
    let started = started_by(&home, diagnostics, 7);
    let count = acts(&started, Does::Records(text()));
    assert_eq!(sent(&started, PATHS[0], &id(1), BODY).0, 202);
    fs::remove_file(home.folder().join(FILE)).expect("the file goes");
    let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
    runtime.block_on(tick_of_the_ends(&started.hub));
    let said = queue.taken();
    let of_file = said.lines().filter(|line| line.contains(FILE)).count();
    assert_eq!(of_file, 1, "{said:?}");
    let (status, body) = sent(&started, PATHS[0], &id(2), BODY);
    assert_eq!(status, 500, "{body}");
    assert!(body.contains(UNREAD), "{body}");
    assert_eq!(ran(&count), 1);
    stop(started).expect("the daemon stops");
}

/// A command that a client made far ahead of the clock of the daemon is refused with the reason.
#[test]
fn a_command_that_was_made_far_ahead_is_refused_with_its_reason() {
    let home = TestHome::new("acts-ahead").expect("a home of the test");
    let started = started_by(&home, Diagnostics::new().0, 7);
    let count = acts(&started, Does::Records(text()));
    let ahead = Timestamp::from_unix_millis(AT + 365 * 24 * 3_600_000).expect("a time");
    let drawn = draw(&SimulatedClock::new(ahead), &SeededEntropy::new(1)).expect("a draw");
    let (status, body) = sent(&started, PATHS[0], &drawn.uuid().to_string(), BODY);
    assert_eq!(status, 422, "{body}");
    assert!(body.contains(MADE_AHEAD), "{body}");
    assert_eq!(ran(&count), 0);
    assert_eq!(sent(&started, PATHS[0], &id(1), BODY).0, 202);
    stop(started).expect("the daemon stops");
}

/// After a line that does not read the daemon refuses a command that the line may have named, and says so.
/// One that the log does not hold, whatever the file says of it, is not taken for done.
#[test]
fn a_command_that_the_file_may_have_named_is_not_done() {
    let home = TestHome::new("acts-broken").expect("a home of the test");
    let at = Timestamp::from_unix_millis(AT).expect("a time");
    let drawn = |n| draw(&SimulatedClock::new(at), &SeededEntropy::new(n)).expect("a draw");
    let (once, _) = Once::open(home.folder(), at, || Acted::Never);
    let lost = AnyUuid(drawn(2).uuid());
    once.begins(lost, &Sent::of(PATHS[0], BODY), at, [5; RANDOM_BYTES])
        .expect("the file takes it");
    once.ends(lost, Some(drawn(3).id(EventId::new)))
        .expect("the file takes its end");
    let place = home.folder().join(FILE);
    let mut file = fs::OpenOptions::new().append(true).open(place);
    std::io::Write::write_all(file.as_mut().expect("the file"), b"{\"began\":\n")
        .expect("a line that does not read");
    drop(file);
    let started = started_by(&home, Diagnostics::new().0, 7);
    let count = acts(&started, Does::Records(text()));
    for (n, words) in [(1, NOT_WHOLE), (2, UNSAID)] {
        let (status, body) = sent(&started, PATHS[0], &id(n), BODY);
        assert_eq!(status, 500, "{n}: {body}");
        assert!(body.contains(words), "{n}: {body}");
    }
    assert_eq!(ran(&count), 0);
    stop(started).expect("the daemon stops");
}

/// Where the store does not say that it kept what a command wrote, nobody knows whether it was done, and it
/// is not done again. One whose job failed did nothing, and runs.
#[test]
fn a_command_whose_event_may_not_be_kept_is_not_done_again() {
    for (does, cut, runs) in [
        (Does::Records(text()), NOT_COMMITTED, 1),
        (Does::Records(text()), DROPPED, 1),
        (Does::Fails, COMMITS, 2),
    ] {
        let home = TestHome::new("acts-cut").expect("a home of the test");
        let folder = home.folder().to_owned();
        let mut hubbed = hub_with(7, |parts, token| {
            let given = Given {
                token: Some(token),
                home: Some(folder),
                ..Given::default()
            };
            Hub::with(parts, given)
        });
        let count = Arc::<AtomicUsize>::default();
        hubbed.hub.steered();
        (hubbed.hub).serving_in_place_of_the_server(Box::new(Acts {
            does,
            ran: Arc::clone(&count),
        }));
        (hubbed.hub)
            .hand_over(|store| {
                let store = Arc::new(Mutex::new(store));
                let cut = Arc::new(AtomicU8::new(cut));
                Ok((Cutting { store, cut }, ()))
            })
            .expect("the keeper of the test takes the store");
        let token = hubbed.token.clone();
        let mut sends = || {
            let headers = [("Hive-Command", id(1))];
            let headers = headers.each_ref().map(|(name, id)| (*name, id.as_str()));
            let answer = hubbed.ask("POST", PATHS[0], &token, &headers, BODY);
            let body = String::from_utf8_lossy(&answer.body).into_owned();
            (answer.status, body)
        };
        assert_eq!(sends().0, 500);
        let (status, body) = sends();
        assert_eq!(ran(&count), runs, "{cut}: {status}: {body}");
        assert_eq!(body.contains(UNSAID), runs == 1, "{cut}: {body}");
        // The start after it may find the event in the log all the same.
        let file = fs::read_to_string(home.folder().join(FILE)).expect("the file");
        assert_eq!(file.contains("\"kept\""), runs == 1, "{cut}: {file}");
    }
}

/// The variable that tells [`helper`] the path of its command and its home, with a `|` between them.
const ASKED: &str = "HIVE_TEST_ACTS";

/// What [`helper`] writes once the job of its command runs.
const BEGAN: &str = "the job of the command runs";

/// A daemon in a process of its own, whose command never ends: it does nothing without its variable.
#[test]
#[ignore = "a helper program of block B14 that the test of a killed daemon starts; it does nothing without its variable"]
fn helper() {
    let Some(asked) = std::env::var_os(ASKED) else {
        return;
    };
    let asked = asked.into_string().expect("the variable in plain text");
    let (path, home) = asked.split_once('|').expect("a path and a home");
    let at = Timestamp::from_unix_millis(AT).expect("a time");
    kept::keep_a_port_of_the_system(home.as_ref(), at).expect("a port is kept");
    let config = Config {
        home: home.into(),
        until_stdin_ends: false,
        detached: false,
        dev: None,
    };
    let clock = Arc::new(SimulatedClock::new(at));
    let entropy = Arc::new(SeededEntropy::new(7));
    let started = start(&config, clock, entropy, Diagnostics::new().0).expect("the daemon starts");
    acts(&started, Does::Waits);
    let answer = sent(&started, path, &id(1), BODY);
    panic!("the command ended: {answer:?}");
}

/// A daemon that is killed while the job of a launch or of a prompt runs leaves the first line of the
/// command and no second one. The next daemon does not do it again and says that it does not know, and
/// takes every other command.
#[test]
fn a_command_whose_daemon_was_killed_is_not_done_again() {
    for path in PATHS {
        let home = TestHome::new("acts-killed").expect("a home of the test");
        let mut child = Program::new(std::env::current_exe().expect("the test knows its program"))
            .args(["daemon::listen::tests::once::helper", "--exact"])
            .args(["--ignored", "--nocapture", "--quiet"])
            .env(ASKED, format!("{path}|{}", home.folder().display()))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("the helper does not start: {why}"));
        let output = child.stdout.take().expect("the output of the helper");
        let (says, said) = mpsc::channel();
        let reads = thread::spawn(move || {
            let mut lines = BufReader::new(output).lines().map_while(Result::ok);
            let _ = says.send(lines.any(|line| line.contains(BEGAN)));
        });
        let began = said.recv_timeout(WAIT);
        child.kill().expect("the helper is killed");
        child.wait().expect("the helper is waited for");
        reads.join().expect("the reader ends");
        assert_eq!(began, Ok(true), "{path}: the job of the command ran");

        let started = started_by(&home, Diagnostics::new().0, 8);
        let count = acts(&started, Does::Records(text()));
        for _ in 0..2 {
            let (status, body) = sent(&started, path, &id(1), BODY);
            assert_eq!(status, 500, "{path}: {body}");
            assert!(body.contains(UNSAID), "{path}: {body}");
        }
        assert_eq!(sent(&started, path, &id(1), b"{}").0, 409);
        assert_eq!(ran(&count), 0, "{path}: nothing is done again");
        assert_eq!(sent(&started, path, &id(2), BODY).0, 202);
        assert_eq!(ran(&count), 1);
        stop(started).expect("the daemon stops");
    }
}
