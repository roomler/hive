//! The tests of the file of the commands that act. The hub over it, and a daemon that is killed between
//! the two lines of a command, are in `listen/tests/once.rs`.

use std::fs;

use hive_api::contract::routes::{Method, ROUTES};
use hive_core::clock::{Clock as _, Entropy as _, SeededEntropy, SimulatedClock, draw};
use hive_core::event::{Data, Event, EventFields};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, MemoryReader, MemoryStore, Page, Position, ReadError, Scope, Store as _,
    StoreError, StoreId, Stored, Writer as _,
};
use hive_testkit::runner::home::Home;

use super::*;
use crate::daemon::home::testing::is_owners_alone;

/// The time at which the commands of a test come.
const AT: i64 = 1_893_456_000_000;
const HOUR: i64 = 3_600_000;
const PATH: &str = "/v1/sessions";
/// The body of a launch, whose brief holds what looks like a secret.
const BRIEF: &[u8] = br#"{"brief":"Log in with the word plum-tart-seven"}"#;

fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).expect("a time")
}

/// The id of the command `n` that a client made at `millis`.
fn id(millis: i64, n: u64) -> AnyUuid {
    let clock = SimulatedClock::new(at(millis));
    AnyUuid(draw(&clock, &SeededEntropy::new(n)).expect("a draw").uuid())
}

fn random(n: u64) -> [u8; RANDOM_BYTES] {
    SeededEntropy::new(n).draw().expect("random bytes")
}

fn event(n: u64) -> EventId {
    let clock = SimulatedClock::new(at(AT));
    EventId::new(clock.now(), random(1000 + n))
}

/// The time at which a command is asked about, by which no id of a test is ahead.
fn long_after() -> Timestamp {
    at(AT + 72 * HOUR)
}

fn brief() -> Sent {
    Sent::of(PATH, BRIEF)
}

/// The commands of `home` at a start at `millis`, and whether the daemon says something of the file.
fn opened(home: &Home, millis: i64) -> (Once, bool) {
    let (once, said) = Once::open(home.folder(), at(millis), || Acted::Never);
    (once, said.is_some())
}

/// The commands of `home` at a start at `millis`, whose file is whole.
fn whole(home: &Home, millis: i64) -> Once {
    let (once, said) = opened(home, millis);
    assert!(!said, "a whole file is not spoken of");
    once
}

fn began(once: &Once, id: AnyUuid, millis: i64, n: u64) {
    once.begins(id, &brief(), at(millis), random(n))
        .unwrap_or_else(|why| panic!("the file takes the command {n}: {why}"));
}

fn home(word: &str) -> Home {
    Home::new(word).expect("a home of the test")
}

/// Each command of the contract is one that acts each time that it runs, or one of which a second run
/// does no harm: it sets what stands already, or is refused for what the first one wrote. A command that
/// is added to the contract is judged here, and one that acts may be before the contract has it.
#[test]
fn each_command_of_the_contract_is_known_as_one_that_acts_or_one_that_does_not() {
    const SAFE: [&str; 20] = [
        "secrets.store",
        "secrets.rotated",
        "secrets.scope",
        "secrets.remove",
        "secrets.use",
        "inbox.rules.confirm",
        "inbox.answer",
        "inbox.defer",
        "budgets.set",
        "project-moves.confirm",
        "templates.confirm",
        "unknown-events.accept",
        "account-order.set",
        "account-order.skip",
        "kept-tasks.change",
        "kept-tasks.tick",
        "kept-tasks.untick",
        "codes.make",
        "open.redeem",
        "proposals.decide",
    ];
    let commands: Vec<&str> = (ROUTES.iter())
        .filter(|route| route.method != Method::Get)
        .map(|route| route.id)
        .collect();
    for id in &commands {
        assert!(
            ACTS.contains(id) != SAFE.contains(id),
            "{id}: name it in ACTS where a second run does its act again, and here where it does not"
        );
    }
    let to_come = ["agents.rotate", "sessions.continue"];
    for id in to_come {
        assert!(ACTS.contains(&id), "{id} acts each time that it runs");
    }
    for id in ACTS.iter().chain(&SAFE) {
        assert!(
            commands.contains(id) || to_come.contains(id),
            "{id} is no command of the contract"
        );
    }
}

/// What came of a command stands over a start, as long as the ledger keeps one, and the file belongs to
/// the user alone.
#[test]
fn what_came_of_a_command_stands_over_a_start() {
    let home = home("once");
    let [done, nothing, cut, new] = [1, 2, 3, 4].map(|n| id(AT, n));
    let once = whole(&home, AT);
    for (n, id) in [(1, done), (2, nothing), (3, cut)] {
        assert_eq!(once.before(id, &brief(), long_after()), Before::New);
        began(&once, id, AT, n);
    }
    once.ends(done, Some(event(1))).expect("the end is written");
    once.ends(nothing, None).expect("the end is written");
    drop(once);
    is_owners_alone(&home.folder().join(FILE));
    for start in [AT, AT + 23 * HOUR, AT + 24 * HOUR] {
        let once = whole(&home, start);
        assert_eq!(
            once.before(done, &brief(), long_after()),
            Before::Took(event(1))
        );
        assert_eq!(once.before(nothing, &brief(), long_after()), Before::New);
        assert_eq!(once.before(cut, &brief(), long_after()), Before::Unsaid);
        assert_eq!(once.before(new, &brief(), long_after()), Before::New);
        for other in [Sent::of(PATH, b"{}"), Sent::of("/v1/other", BRIEF)] {
            for id in [done, nothing, cut] {
                assert_eq!(once.before(id, &other, long_after()), Before::Conflict);
            }
        }
    }
    // One of which nothing was done runs, and is then as any other.
    let once = whole(&home, AT);
    began(&once, nothing, AT, 5);
    once.ends(nothing, Some(event(2)))
        .expect("the end is written");
    let once = whole(&home, AT);
    assert_eq!(
        once.before(nothing, &brief(), long_after()),
        Before::Took(event(2))
    );
}

/// The file holds no word of a brief, and no digest of it that two commands share or that another could
/// have made before.
#[test]
fn a_line_says_nothing_of_the_brief() {
    let home = home("once-digest");
    let once = whole(&home, AT);
    began(&once, id(AT, 1), AT, 1);
    began(&once, id(AT, 2), AT, 2);
    let text = fs::read_to_string(home.folder().join(FILE)).expect("the file");
    assert!(
        !text.contains("plum") && !text.contains("sessions"),
        "{text}"
    );
    let digests: Vec<[u8; 32]> = text
        .lines()
        .map(|line| match serde_json::from_str(line) {
            Ok(Line::Began { sent, .. }) => sent,
            other => panic!("a line that says that a command began: {other:?}"),
        })
        .collect();
    assert_eq!(digests.len(), 2);
    assert_ne!(digests[0], digests[1]);
    let plain: [u8; 32] = Sha256::digest(brief().bytes()).into();
    for digest in digests {
        assert_ne!(digest, plain);
        assert_ne!(&digest, brief().bytes());
    }
}

/// A file that was cut anywhere within a line, or in which one line does not read, runs no command that
/// it may have named, at this start and at each after it, also where the clock was set back meanwhile.
/// It says so once. A command that is made later runs.
#[test]
fn a_line_that_does_not_read_lets_no_command_run_twice() {
    let ids = [1, 2, 3].map(|n| id(AT + 1000 * i64::try_from(n).expect("small"), n));
    let written = {
        let home = home("once-lines");
        let once = whole(&home, AT);
        for (n, id) in ids.into_iter().enumerate() {
            let n = u64::try_from(n).expect("small");
            began(&once, id, AT + 5000, n);
            once.ends(id, Some(event(n))).expect("the end is written");
        }
        fs::read(home.folder().join(FILE)).expect("the file")
    };
    let mut broken: Vec<Vec<u8>> = (1..written.len())
        .filter(|end| written[end - 1] != b'\n')
        .map(|end| written[..end].to_vec())
        .collect();
    let lines: Vec<&[u8]> = written.split_inclusive(|byte| *byte == b'\n').collect();
    assert_eq!(lines.len(), 6);
    for bad in 0..lines.len() {
        let mut all = lines.clone();
        all[bad] = b"{\"began\":\n";
        broken.push(all.concat());
        all[bad] = b"\xff\n";
        broken.push(all.concat());
    }
    let home = home("once-broken");
    let place = home.folder().join(FILE);
    for (case, bytes) in broken.iter().enumerate() {
        // The last start is a day before the lines were written.
        for (start, says) in [
            (AT + 6000, true),
            (AT + 6000, false),
            (AT - 24 * HOUR, false),
        ] {
            if says {
                write_own_file(home.folder(), FILE, bytes).expect("the file of the case");
            }
            let (once, said) = opened(&home, start);
            assert_eq!(said, says, "the case {case}");
            for id in ids {
                let before = once.before(id, &brief(), long_after());
                assert_ne!(before, Before::New, "the case {case}");
            }
            let new = id(AT + 6001, 9);
            assert_eq!(
                once.before(new, &brief(), long_after()),
                Before::New,
                "the case {case}"
            );
        }
    }
    // Set back before the first start after the cut, the daemon goes by the latest time of the file.
    write_own_file(home.folder(), FILE, &written[..written.len() - 1]).expect("the file is cut");
    let (once, said) = opened(&home, AT - 24 * HOUR);
    assert!(said);
    let cut = fs::read(&place).expect("the file");
    assert!(cut.ends_with(b"\n"), "the file is made anew");
    for id in [ids[0], ids[1], ids[2], id(AT + 4999, 8)] {
        assert_ne!(once.before(id, &brief(), long_after()), Before::New);
    }
}

/// After a line that does not read the daemon goes by the latest time that it knows of, also where that is
/// the one at which the system last saw the file written, or the one of a client whose clock is ahead.
#[test]
fn the_latest_time_that_is_known_counts_after_a_line_that_does_not_read() {
    for (made, written) in [(AT, AT + 2 * HOUR), (AT + 2 * HOUR, AT - HOUR)] {
        let home = home("once-latest");
        began(&whole(&home, AT), id(made, 1), AT, 1);
        let place = home.folder().join(FILE);
        let file = fs::OpenOptions::new().append(true).open(&place);
        let mut file = file.expect("the file");
        io::Write::write_all(&mut file, b"plum\n").expect("a line that does not read");
        let written = UNIX_EPOCH + std::time::Duration::from_millis(written.unsigned_abs());
        file.set_modified(written).expect("the time of the file");
        drop(file);
        let (once, said) = opened(&home, AT);
        assert!(said);
        let latest = AT + 2 * HOUR;
        for (made, before) in [
            (latest, Before::NotWhole(at(latest))),
            (latest + 1, Before::New),
        ] {
            assert_eq!(once.before(id(made, 9), &brief(), long_after()), before);
        }
    }
}

/// A command does not begin where its line may not be on the disk, and does once the disk takes it. The
/// line of its end waits for no disk.
#[test]
fn a_command_does_not_begin_where_its_line_may_not_be_on_the_disk() {
    let home = home("once-sync");
    let once = whole(&home, AT);
    let [first, second] = [id(AT, 1), id(AT, 2)];
    began(&once, first, AT, 1);
    let syncs = once.held().disk.syncs;
    once.held().disk.syncs = |_| Err(io::Error::other("the disk of the test is full"));
    once.ends(first, Some(event(1)))
        .expect("the end is written");
    let begins = once.begins(second, &brief(), at(AT), random(2));
    let why = begins.expect_err("it does not begin").to_string();
    assert!(why.contains("the disk of the test is full"), "{why}");
    assert_eq!(once.before(second, &brief(), long_after()), Before::New);
    // What the failed write left in the file is the daemon's own.
    once.held().disk.syncs = syncs;
    began(&once, second, AT, 2);
    let after = whole(&home, AT);
    for (id, before) in [(first, Before::Took(event(1))), (second, Before::Unsaid)] {
        assert_eq!(after.before(id, &brief(), long_after()), before);
    }
}

/// A command of which nothing was done, and whose second beginning the file does not take, is still one of
/// which nothing was done.
#[test]
fn a_second_beginning_that_the_file_does_not_take_leaves_what_was_known() {
    let home = home("once-second");
    let once = whole(&home, AT);
    let [ahead, nothing] = [id(AT + HOUR, 1), id(AT, 2)];
    began(&once, ahead, AT, 1);
    began(&once, nothing, AT + 2 * HOUR, 2);
    once.ends(nothing, None).expect("the end is written");
    // The first one is dropped, and the file is not whole up to its time, which is after that of the second.
    let later = at(AT + 25 * HOUR + 1);
    assert_eq!(once.tidies(later), None);
    let before = once.before(ahead, &brief(), long_after());
    assert_eq!(before, Before::NotWhole(at(AT + HOUR)));
    once.held().disk.opens = |_| Err(io::ErrorKind::WouldBlock.into());
    assert!(once.begins(nothing, &brief(), later, random(3)).is_err());
    assert_eq!(once.before(nothing, &brief(), long_after()), Before::New);
}

/// A write that failed may have left more in the file than the daemon knows, and never less.
#[test]
fn a_file_that_is_shorter_after_a_failed_write_was_changed() {
    let home = home("once-shorter");
    let once = whole(&home, AT);
    let [first, second] = [id(AT, 1), id(AT, 2)];
    began(&once, first, AT, 1);
    let syncs = once.held().disk.syncs;
    once.held().disk.syncs = |_| Err(io::Error::other("the disk of the test is full"));
    assert!(once.begins(second, &brief(), at(AT), random(2)).is_err());
    once.held().disk.syncs = syncs;
    let file = fs::OpenOptions::new()
        .write(true)
        .open(home.folder().join(FILE));
    (file.expect("the file").set_len(9)).expect("the file is cut");
    let begins = once.begins(second, &brief(), at(AT), random(2));
    let why = begins.expect_err("it does not begin").to_string();
    assert!(why.contains("went or changed"), "{why}");
}

/// The end of a command that does not reach the file, since the file does not open, stands there after the
/// next command, and after the next tick where none comes.
#[test]
fn an_end_that_the_file_did_not_take_comes_with_the_next_line_or_the_tick() {
    for ticks in [false, true] {
        let home = home("once-behind");
        let once = whole(&home, AT);
        let [first, second] = [id(AT, 1), id(AT, 2)];
        began(&once, first, AT, 1);
        let opens = once.held().disk.opens;
        once.held().disk.opens = |_| Err(io::ErrorKind::WouldBlock.into());
        let ends = once.ends(first, Some(event(1)));
        assert_eq!(
            ends.map_err(|why| why.kind()),
            Err(io::ErrorKind::WouldBlock)
        );
        let before = whole(&home, AT).before(first, &brief(), long_after());
        assert_eq!(before, Before::Unsaid, "the file does not have it yet");
        assert!(once.writes_again());
        once.held().disk.opens = opens;
        if ticks {
            assert_eq!(once.tidies(at(AT)), None);
        } else {
            began(&once, second, AT, 2);
        }
        let before = whole(&home, AT).before(first, &brief(), long_after());
        assert_eq!(before, Before::Took(event(1)), "by the tick: {ticks}");
    }
}

/// A file that was made anew, and of which the write says that it failed, is the daemon's own all the same.
#[test]
fn a_file_that_a_failed_write_put_there_is_no_change_from_outside() {
    let home = home("once-replaced");
    let once = whole(&home, AT);
    let [first, second] = [id(AT, 1), id(AT, 2)];
    for (n, id) in [(1, first), (2, second)] {
        let writes = once.held().disk.writes;
        once.held().behind = true;
        once.held().disk.writes = |home, name, bytes| {
            write_own_file(home, name, bytes)?;
            Err(io::Error::other("the folder is not on the disk"))
        };
        assert!(once.begins(id, &brief(), at(AT), random(n)).is_err());
        assert_eq!(once.before(id, &brief(), long_after()), Before::New);
        assert_eq!(once.tidies(at(AT)), None, "nobody else wrote it");
        once.held().disk.writes = writes;
        began(&once, id, AT, n);
        assert_eq!(
            whole(&home, AT).before(id, &brief(), long_after()),
            Before::Unsaid
        );
    }
}

/// Where a start finds no file, or an empty one, though Hive launched sessions, each command of before that
/// start may have been done, at this start and at the next. It is said once. A new command runs.
#[test]
fn a_file_that_is_gone_at_a_start_lets_no_command_of_before_run() {
    for empty in [false, true] {
        let home = home("once-lost");
        let place = home.folder().join(FILE);
        if empty {
            write_own_file(home.folder(), FILE, b"").expect("an empty file");
        }
        assert!(
            Once::open(home.folder(), at(AT), || Acted::Never)
                .1
                .is_none()
        );
        assert_eq!(place.exists(), empty, "there was nothing to lose");
        let mut says = true;
        for start in [AT, AT + HOUR] {
            // The log does not say when the newest command was.
            let (once, said) = Once::open(home.folder(), at(start), || Acted::Last(None));
            assert_eq!(said.is_some_and(|said| said.contains(FILE)), says);
            says = false;
            for (made, before) in [(AT - 1, Before::NotWhole(at(AT - 1))), (AT, Before::New)] {
                assert_eq!(once.before(id(made, 1), &brief(), at(start)), before);
            }
        }
    }
}

/// A reader of a log that fails each read of one kind, or each but that of its first page.
struct Fails {
    of: MemoryReader,
    kind: KindName,
    /// Whether the first page reads.
    begins: bool,
}

impl Reader for Fails {
    fn store(&self) -> StoreId {
        self.of.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.of.read(scope, after, limit)
    }

    fn of_kind(
        &self,
        kind: &KindName,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        if *kind == self.kind && !(self.begins && after.is_none()) {
            return Err(ReadError::Store(StoreError::new("the test fails the read")));
        }
        self.of.of_kind(kind, after, limit)
    }

    fn get(&self, id: uuid::Uuid) -> Result<Option<Stored>, StoreError> {
        self.of.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.of.counts()
    }

    fn difference(&self, id: uuid::Uuid) -> Result<Option<Difference>, StoreError> {
        self.of.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.of.run_named(project, name)
    }
}

/// A log that does not read may hold a session that Hive launched or went on with, so a file that is lost beside it
/// is taken for one that named commands, also where only a later page does not read. A log that reads and holds none
/// had none to lose.
#[test]
fn a_log_that_does_not_read_is_not_taken_for_one_without_a_command() {
    let page = u64::try_from(PAGE.get()).expect("a page");
    for (kind, resumes, begins, acted) in [
        (KindName::of::<Ended>(), 0, false, Acted::Never),
        (KindName::of::<Launched>(), 0, false, Acted::Last(None)),
        (KindName::of::<Resumed>(), 0, false, Acted::Last(None)),
        (KindName::of::<Resumed>(), page, true, Acted::Never),
        (KindName::of::<Resumed>(), page + 1, true, Acted::Last(None)),
    ] {
        let mut store = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil()));
        let of_a_harness = (0..resumes).map(|n| recorded(n, Source::Hook, AT, resumed()));
        store.append(of_a_harness.collect()).expect("the log grows");
        let reader = Fails {
            of: store.reader(),
            kind,
            begins,
        };
        let read = last_act(&reader);
        assert_eq!(read, acted, "{}, {resumes} resumes", reader.kind);
    }
}

/// That a session goes on, as no rotation and no placement brought it about.
fn resumed() -> Data {
    Resumed {
        rotation: None,
        placement: None,
    }
    .into()
}

/// The text of an event by which Hive records that it launched a session or went on with one, or of the same kind
/// from another `source`, at `millis`.
fn recorded(n: u64, source: Source, millis: i64, data: Data) -> String {
    let event = Event::new(EventFields {
        id: event(n),
        at: at(millis),
        node: NodeId::new(at(AT), random(1)),
        source,
        run: Some(RunId::new(at(AT), random(2))),
        agent: Some(AgentId::new(at(AT), random(3))),
        session: Some(SessionId::new(at(AT), random(4))),
        turn: None,
        actor: None,
        data,
    });
    serde_json::to_string(&event.expect("an event")).expect("its text")
}

/// A session of the person that Hive went on with by a command has no launch in the log, and that Hive wrote of
/// it that it goes on is the sign of the command. What a harness says of a resume is none, and one that does not
/// say who wrote it may be one. Beside a launch the newest of the two counts, whichever it is, but never the time
/// that a harness states: one far ahead would hold every new command back.
#[test]
fn a_session_that_hive_went_on_with_is_the_sign_of_a_command() {
    let resumed = |source, millis| recorded(1, source, millis, resumed());
    let launched = |millis| {
        let launched = Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        recorded(2, Source::Hive, millis, launched.into())
    };
    let by_nobody = resumed(Source::Hive, AT).replace("\"source\":\"hive\"", "\"source\":7");
    let later = AT + HOUR;
    for (case, texts, acted) in [
        (
            "of a harness",
            vec![resumed(Source::Hook, AT)],
            Acted::Never,
        ),
        (
            "of Hive",
            vec![resumed(Source::Hive, AT)],
            Acted::Last(Some(at(AT))),
        ),
        ("of nobody", vec![by_nobody], Acted::Last(None)),
        (
            "after a launch",
            vec![launched(AT), resumed(Source::Hive, later)],
            Acted::Last(Some(at(later))),
        ),
        (
            "before a launch",
            vec![resumed(Source::Hive, AT), launched(later)],
            Acted::Last(Some(at(later))),
        ),
        (
            "of a harness after a launch",
            vec![launched(AT), resumed(Source::Hook, later)],
            Acted::Last(Some(at(AT))),
        ),
    ] {
        let mut store = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil()));
        store.append(texts).expect("the log grows");
        assert_eq!(last_act(&store.reader()), acted, "a resume {case}");
    }
}

/// The end of a command whose beginning is gone says that a line is missing, so neither that command nor one
/// that was made before the start is taken for a new one.
#[test]
fn an_end_without_its_beginning_lets_no_command_of_before_run() {
    for event in [Some(event(1)), None] {
        let home = home("once-no-beginning");
        let once = whole(&home, AT);
        for n in [1, 2] {
            began(&once, id(AT, n), AT, n);
            once.ends(id(AT, n), event).expect("the end is written");
        }
        let place = home.folder().join(FILE);
        let lines = fs::read_to_string(&place).expect("the file");
        let (_, rest) = lines.split_once('\n').expect("more than a line");
        write_own_file(home.folder(), FILE, rest.as_bytes()).expect("the first line goes");
        let start = AT + 1000;
        let (once, said) = opened(&home, start);
        assert!(said, "the daemon says that the file is not whole");
        let before = |made, n| once.before(id(made, n), &brief(), at(start));
        assert!(matches!(before(AT, 1), Before::NotWhole(_)), "{event:?}");
        assert!(matches!(before(AT, 3), Before::NotWhole(_)), "{event:?}");
        assert!(!matches!(before(AT, 2), Before::New), "{event:?}");
    }
}

/// Where the clock was set back before a start that finds no file, the id of a command of before may have
/// been made after that start. Up to the newest command of the log none runs, a new one neither, at that start
/// and at the next, for a day at most. Where that one is further ahead new commands run, and one that was
/// made by then is not said to be undone.
#[test]
fn a_command_of_a_lost_file_runs_no_second_time_where_the_clock_was_set_back() {
    let day = 24 * HOUR;
    for (last, holds) in [
        (AT - 1, false),
        (AT + 120_000, true),
        (AT + day, true),
        (AT + day + 1, false),
    ] {
        let home = home("once-set-back");
        let mut says = true;
        for start in [AT, AT + 1000] {
            let acted = || Acted::Last(Some(at(last)));
            let (once, said) = Once::open(home.folder(), at(start), acted);
            let until = said.as_ref().map(|said| said.contains("before 20"));
            assert_eq!(until, says.then_some(holds), "{last}: {said:?}");
            says = false;
            let before = |made, now| once.before(id(made, 1), &brief(), at(now));
            let to = if holds { last } else { AT - 1 };
            assert_eq!(before(AT - 1, start), Before::NotWhole(at(to)));
            if holds {
                assert_eq!(before(AT + 500, start), Before::NotWhole(at(last)));
                assert_eq!(before(last, last), Before::NotWhole(at(last)));
                assert_eq!(before(last + 1, last + 1), Before::New);
            } else {
                assert_eq!(before(AT + 500, start), Before::New);
            }
            if last > AT + day {
                assert_eq!(before(last, start), Before::Lost(at(last)));
                assert_eq!(before(last + 1, start), Before::Ahead);
            }
        }
    }
}

/// A file that a start could not read, as where another program held it for a moment, is read on the tick, and
/// what it says counts from then on. One that is gone by then waits for the next start.
#[test]
fn a_file_that_did_not_read_at_the_start_is_read_on_the_tick() {
    let home = home("once-later");
    let place = home.folder().join(FILE);
    let [done, new] = [id(AT, 1), id(AT, 2)];
    let once = whole(&home, AT);
    began(&once, done, AT, 1);
    once.ends(done, Some(event(1))).expect("the end is written");
    let bytes = fs::read(&place).expect("the file");
    fs::remove_file(&place).expect("the file goes");
    fs::create_dir(&place).expect("a folder at its place");
    let (once, said) = opened(&home, AT);
    assert!(said, "the daemon says that the file does not read");
    assert_eq!(once.tidies(at(AT)), None, "it does not read yet");
    fs::remove_dir(&place).expect("the folder goes");
    assert_eq!(once.tidies(at(AT)), None, "there is no file");
    assert_eq!(once.before(done, &brief(), long_after()), Before::Unread);
    assert!(once.begins(new, &brief(), at(AT), random(2)).is_err());
    write_own_file(home.folder(), FILE, &bytes).expect("the file is back");
    let said = once.tidies(at(AT)).expect("the log says that it reads");
    assert!(said.contains("reads now"), "{said}");
    assert_eq!(once.tidies(at(AT)), None, "it is said once");
    let took = Before::Took(event(1));
    assert_eq!(once.before(done, &brief(), long_after()), took);
    assert_eq!(once.before(new, &brief(), long_after()), Before::New);
    began(&once, new, AT, 2);
    let after = whole(&home, AT);
    assert_eq!(after.before(done, &brief(), long_after()), took);
    assert_eq!(after.before(new, &brief(), long_after()), Before::Unsaid);
}

/// A command is dropped once it came more than a day ago and its id was made more than a day ago, never
/// before, and its id is refused from then on.
#[test]
fn a_command_is_dropped_after_a_day_and_refused_from_then_on() {
    let home = home("once-old");
    let [old, young, ahead] = [
        id(AT, 1),
        id(AT + 2 * HOUR, 2),
        // The clock of its client is a day ahead.
        id(AT + 24 * HOUR, 3),
    ];
    let once = whole(&home, AT);
    for (n, id, came) in [(1, old, AT), (2, young, AT + 2 * HOUR), (3, ahead, AT)] {
        began(&once, id, came, n);
        once.ends(id, Some(event(n))).expect("the end is written");
    }
    let day = AT + 24 * HOUR;
    assert_eq!(
        whole(&home, day).before(old, &brief(), long_after()),
        Before::Took(event(1))
    );
    for _ in 0..2 {
        let once = whole(&home, day + 1);
        assert_eq!(
            once.before(old, &brief(), long_after()),
            Before::NotWhole(at(AT))
        );
        assert_eq!(
            once.before(young, &brief(), long_after()),
            Before::Took(event(2))
        );
        assert_eq!(
            once.before(ahead, &brief(), long_after()),
            Before::Took(event(3))
        );
        assert_eq!(
            once.before(id(AT + 1, 9), &brief(), long_after()),
            Before::New
        );
    }
}

/// Where the file does not take a line, the command did not begin, and the file is made whole with the
/// next line that it takes. Where the file is there and cannot be read, nothing begins, and it stays.
#[test]
fn a_command_does_not_begin_where_the_file_does_not_take_it() {
    let home = home("once-refused");
    let once = whole(&home, AT);
    let [first, second] = [id(AT, 1), id(AT, 2)];
    let place = home.folder().join(FILE);
    fs::create_dir(&place).expect("a folder at the place of the file");
    assert!(once.begins(first, &brief(), at(AT), random(1)).is_err());
    assert_eq!(once.before(first, &brief(), long_after()), Before::New);
    let (unread, said) = opened(&home, AT);
    assert!(said, "the daemon says that the file does not read");
    fs::remove_dir(&place).expect("the folder goes");
    assert_eq!(unread.before(first, &brief(), long_after()), Before::Unread);
    assert!(unread.begins(first, &brief(), at(AT), random(1)).is_err());
    assert!(!place.exists(), "a file that was not read is not written");
    began(&once, second, AT, 2);
    let after = whole(&home, AT);
    assert_eq!(after.before(first, &brief(), long_after()), Before::New);
    assert_eq!(after.before(second, &brief(), long_after()), Before::Unsaid);
    // A line that was cut as it was written: the next one makes the file whole.
    let mut file = fs::OpenOptions::new().append(true).open(&place);
    io::Write::write_all(file.as_mut().expect("the file"), b"{\"began\":").expect("half a line");
    drop(file);
    once.held().torn = true;
    let fourth = id(AT, 4);
    began(&once, fourth, AT, 4);
    let after = whole(&home, AT);
    assert_eq!(after.before(second, &brief(), long_after()), Before::Unsaid);
    assert_eq!(after.before(fourth, &brief(), long_after()), Before::Unsaid);
}

/// A line that does not read may say that a command of which nothing was done began again, so nobody
/// knows that any more.
#[test]
fn a_line_that_does_not_read_leaves_nothing_said_to_be_undone() {
    let home = home("once-again");
    let [done, nothing] = [id(AT, 1), id(AT, 2)];
    let once = whole(&home, AT);
    for (n, id, event) in [(1, done, Some(event(1))), (2, nothing, None)] {
        began(&once, id, AT, n);
        once.ends(id, event).expect("the end is written");
    }
    let place = home.folder().join(FILE);
    let mut bytes = fs::read(&place).expect("the file");
    began(&once, nothing, AT, 3);
    let again = fs::read(&place).expect("the file");
    bytes.extend(&again[bytes.len()..again.len() - 9]);
    write_own_file(home.folder(), FILE, &bytes).expect("the second beginning is cut");
    for says in [true, false] {
        let (once, said) = opened(&home, AT);
        assert_eq!(said, says);
        assert_eq!(once.before(nothing, &brief(), long_after()), Before::Unsaid);
        assert_eq!(
            once.before(done, &brief(), long_after()),
            Before::Took(event(1))
        );
    }
}

/// Where the file goes while the daemon runs, or something else writes to it, nobody knows what the next
/// start finds: nothing begins any more, and nothing is said to be undone. What the daemon knows it says.
#[test]
fn a_file_that_goes_or_changes_while_the_daemon_runs_takes_nothing_more() {
    for (goes, ticks) in [(true, true), (true, false), (false, true), (false, false)] {
        let home = home("once-gone");
        let place = home.folder().join(FILE);
        let once = whole(&home, AT);
        let [first, second, done] = [id(AT, 1), id(AT, 2), id(AT, 3)];
        began(&once, done, AT, 3);
        once.ends(done, Some(event(3))).expect("the end is written");
        let once = whole(&home, AT);
        began(&once, first, AT, 1);
        if goes {
            fs::remove_file(&place).expect("the file goes");
        } else {
            write_own_file(home.folder(), FILE, b"plum\n").expect("another file comes");
        }
        // The tick sees it, and says it once.
        for says in [true, false].into_iter().filter(|_| ticks) {
            let said = once.tidies(at(AT));
            assert_eq!(said.is_some_and(|said| said.contains(FILE)), says);
        }
        let begins = once.begins(second, &brief(), at(AT), random(2));
        let why = begins.expect_err("nothing begins").to_string();
        assert!(why.contains("went or changed"), "{why}");
        for (id, before) in [
            (first, Before::Unsaid),
            (second, Before::Unread),
            (done, Before::Took(event(3))),
        ] {
            assert_eq!(once.before(id, &brief(), long_after()), before);
        }
        assert!(once.ends(first, None).is_err());
        assert!(!once.writes_again(), "nothing before the next start");
        assert_eq!(place.exists(), !goes, "it is left as it is");
    }
}

/// A command that was made more than five minutes after the time of the daemon does not run, whatever the
/// file holds, so that no clock of a client moves the time up to which the file is not whole far ahead.
#[test]
fn a_command_that_was_made_far_ahead_does_not_run() {
    let home = home("once-ahead");
    let once = whole(&home, AT);
    let five = 5 * 60_000;
    for (made, before) in [(five, Before::New), (five + 1, Before::Ahead)] {
        assert_eq!(once.before(id(AT + made, 1), &brief(), at(AT)), before);
    }
    // What came of one that stands there is said also where the clock of the daemon was set back.
    let taken = id(AT + five, 2);
    began(&once, taken, AT, 2);
    once.ends(taken, Some(event(1)))
        .expect("the end is written");
    let back = at(AT - 24 * HOUR);
    assert_eq!(once.before(taken, &brief(), back), Before::Took(event(1)));
}

/// The tick of the ends drops what is over a day old, also where no command comes any more, and a file
/// at half of its length is said once.
#[test]
fn the_tick_drops_what_is_old_and_a_long_file_is_said_once() {
    let home = home("once-tick");
    let once = whole(&home, AT);
    let [old, young] = [id(AT, 1), id(AT + HOUR, 2)];
    began(&once, old, AT, 1);
    began(&once, young, AT + HOUR, 2);
    for (tick, before) in [
        (AT + 24 * HOUR, Before::Unsaid),
        (AT + 24 * HOUR + 1, Before::NotWhole(at(AT))),
    ] {
        assert_eq!(once.tidies(at(tick)), None);
        for once in [&once, &whole(&home, AT)] {
            assert_eq!(once.before(old, &brief(), long_after()), before);
            assert_eq!(once.before(young, &brief(), long_after()), Before::Unsaid);
        }
    }
    let length = once.held().length;
    for (length, says) in [
        (HALF - 1, false),
        (HALF, true),
        (HALF, false),
        (length, false),
        (HALF, true),
    ] {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(home.folder().join(FILE));
        (file.expect("the file").set_len(length)).expect("its length");
        once.held().length = length;
        let said = once.tidies(at(AT));
        assert_eq!(
            said.is_some_and(|said| said.contains("half")),
            says,
            "{length}"
        );
    }
}

/// A file as long as a start reads takes no command more, so that the next start reads it. The end of one
/// that began is written, and once old ones can be dropped it takes commands again, also where the first
/// write without them fails.
#[test]
fn a_file_that_is_full_takes_no_command_until_old_ones_go() {
    let home = home("once-full");
    let once = whole(&home, AT);
    let [first, second] = [id(AT, 1), id(AT, 2)];
    began(&once, first, AT, 1);
    let day = AT + 24 * HOUR;
    let writes = once.held().disk.writes;
    for (came, fails, takes) in [
        (AT, false, false),
        (day, false, false),
        (day + 1, true, false),
        (day + 1, false, true),
    ] {
        once.held().disk.writes = if fails {
            |_, _, _| Err(io::ErrorKind::WouldBlock.into())
        } else {
            writes
        };
        let file = fs::OpenOptions::new()
            .write(true)
            .open(home.folder().join(FILE));
        (file.expect("the file").set_len(FULL)).expect("the file is long");
        once.held().length = FULL;
        let begins = once.begins(second, &brief(), at(came), random(2));
        assert_eq!(begins.is_ok(), takes, "{begins:?}");
        let before = once.before(second, &brief(), long_after());
        assert_eq!(before == Before::Unsaid, takes, "{before:?}");
        if came <= day {
            once.ends(first, Some(event(1)))
                .expect("the end is written");
        }
    }
    const { assert!(FULL < READ_MOST as u64) };
}
