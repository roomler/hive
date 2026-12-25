//! The tests of the turns of retention as they fold with their group, and of the job that reads
//! them from memory and from the rows of the store.

use std::sync::{Arc, Mutex};

use hive_core::clock::Draw;
use hive_core::event::{Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, RANDOM_BYTES};
use hive_core::spine::TurnEndCause;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::log::fold::{FoldedAt, FoldedWrite as _, MemoryFolds};

use super::*;
use crate::timers::plan::Firing;
use crate::timers::record::{Place as TimerPlace, TimerId};

/// The instant `millis` after the start of every test.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + millis).unwrap()
}

/// A day, in milliseconds.
const DAY: i64 = 86_400_000;

/// A minute, in milliseconds.
const MINUTE: i64 = 60_000;

/// The random part of an id: the group `g`, then `n` and `of`, then zeros.
fn random(g: u16, n: u16, of: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[..2].copy_from_slice(&g.to_be_bytes());
    random[2..4].copy_from_slice(&n.to_be_bytes());
    random[4] = of;
    random
}

/// The run of the group `g`.
fn run(g: u16) -> RunId {
    RunId::new(at(0), random(g, 0, 1))
}

/// The session of the group `g`.
fn session(g: u16) -> SessionId {
    SessionId::new(at(0), random(g, 0, 2))
}

/// The turn `n` of the group `g`.
fn turn(g: u16, n: u16) -> TurnId {
    TurnId::new(at(0), random(g, n, 3))
}

/// The group `g`: its run and its session.
fn group(g: u16) -> Group {
    let mut group = Group::of(run(g));
    group.sessions.insert(session(g));
    group
}

/// The text of the start of the turn `n` of the group `g` at `millis`, or of its end where
/// `ended`, in the session of the group `s`.
fn text(g: u16, n: u16, millis: i64, ended: bool, s: u16) -> String {
    let (data, of) = if ended {
        let cause = TurnEndCause::Finished {};
        (Data::TurnEnded(turn::Ended::of(cause)), 5)
    } else {
        (Data::TurnStarted(turn::Started { harness_id: None }), 4)
    };
    let event = Event::new(EventFields {
        id: Draw::given(at(millis), random(g, n, of)).id(EventId::new),
        at: at(millis),
        node: NodeId::new(at(0), random(0, 0, 9)),
        source: Source::Hive,
        run: Some(run(g)),
        agent: Some(AgentId::new(at(0), random(g, 0, 6))),
        session: Some(session(s)),
        turn: Some(turn(g, n)),
        actor: None,
        data,
    })
    .expect("an event of a turn");
    serde_json::to_string(&event).expect("an event is JSON")
}

/// The texts of a turn that starts at `millis` and ends a minute later.
fn ended(g: u16, n: u16, millis: i64) -> [String; 2] {
    [
        text(g, n, millis, false, g),
        text(g, n, millis + MINUTE, true, g),
    ]
}

/// The mark of the rows in the tests.
fn mark() -> Mark {
    Mark::from_bytes([7; 32])
}

/// The rows of folded groups in memory, which a test writes while the job reads them.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<MemoryFolds>>);

impl Shared {
    /// The rows as they stand.
    fn now(&self) -> MemoryFolds {
        self.0.lock().expect("the rows are not poisoned").clone()
    }
}

impl FoldedRead for Shared {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.now().page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.now().row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.now().found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.now().group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.now().group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.now().folded()
    }
}

/// A daemon in a test: its log, what it follows, and the rows of the groups that folded.
struct Daemon {
    store: MemoryStore,
    seen: Followers,
    rows: Shared,
}

impl Daemon {
    /// A daemon that follows the turns of retention and has seen nothing.
    fn new() -> Self {
        let mut seen = Followers::new();
        seen.add_parted(Turns::default())
            .expect("one projection of turns");
        Self {
            store: MemoryStore::new(StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES]))),
            seen,
            rows: Shared::default(),
        }
    }

    /// Appends texts to the log and follows it.
    fn take(&mut self, texts: Vec<String>) {
        self.store
            .append(texts)
            .expect("the store in memory appends");
        self.seen
            .catch_up(&self.store.reader())
            .expect("the store in memory reads");
    }

    /// Folds a group as `Followers::fold` does: the rows of its turns are written, and only then
    /// is the group forgotten.
    fn fold(&mut self, g: u16) {
        let group = group(g);
        let rows = self.turns().rows(&group);
        let at = *self.seen.at().expect("the daemon read the log");
        let folded = hive_store::log::fold::Folded {
            group: group.clone(),
            mark: mark(),
            at,
            rows,
        };
        self.rows
            .0
            .lock()
            .expect("the rows are not poisoned")
            .fold(&[folded])
            .expect("the rows are written");
        self.seen.forget_group(&group);
    }

    /// Brings a group back from the log, its rows staying.
    fn bring_back(&mut self, g: u16) {
        self.seen
            .bring_back(&self.store.reader(), &group(g))
            .expect("the store in memory reads");
    }

    /// The turns that it follows.
    fn turns(&self) -> &Turns {
        self.seen.get::<Turns>().expect("the turns are followed")
    }

    /// Retention, kept `days`, reading the rows of this daemon.
    fn retention(&self, days: u32) -> Retention {
        let (settings, unread) = Settings::of_home(Some(&format!(
            "[retention]\non = true\nkeep_days = {days}\n"
        )));
        assert_eq!(unread, None);
        Retention::of(&settings)
            .expect("the settings read")
            .reading(Box::new(Rows::new(self.rows.clone(), mark())))
    }

    /// What retention, kept `days`, takes at `now`.
    fn due(&self, days: u32, now: Timestamp) -> Vec<TurnId> {
        self.retention(days)
            .due_turns(&self.seen, now)
            .expect("the rows read")
    }
}

/// A firing of retention.
fn firing() -> Firing {
    Firing {
        timer: TimerId::new(at(0), [1; RANDOM_BYTES]),
        job: NAME.parse().unwrap(),
        place: TimerPlace::default(),
        key: None,
        due: at(0),
        late: None,
    }
}

/// The turns of a group go with it, those of its session, and a turn of another group stays. Its
/// ended turns are its rows, one for each at the place of its end, and a turn still open has none.
/// The projection then holds none of the group, and a group brought back from the log leaves it as
/// it was.
#[test]
fn the_turns_of_a_group_go_with_it_and_its_ended_turns_are_its_rows() {
    let mut daemon = Daemon::new();
    let mut texts = Vec::new();
    texts.extend(ended(1, 1, 0));
    texts.extend(ended(1, 2, 2 * MINUTE));
    texts.push(text(1, 3, 4 * MINUTE, false, 1));
    texts.extend(ended(1, 4, 5 * MINUTE));
    texts.extend(ended(2, 1, MINUTE));
    daemon.take(texts);
    let whole = daemon.turns().clone();
    assert_eq!(whole.len(), 5);
    assert!(whole.holds(&Key::Run(run(1))));
    assert!(whole.holds(&Key::Session(session(1))));
    assert!(!whole.holds(&Key::Agent(AgentId::new(at(0), random(1, 0, 6)))));
    let rows = whole.rows(&group(1));
    let named: Vec<(String, Option<Timestamp>)> = rows
        .iter()
        .map(|row| (row.key.clone(), row.place.at))
        .collect();
    let mut want = vec![
        (turn(1, 1).to_string(), Some(at(MINUTE))),
        (turn(1, 2).to_string(), Some(at(3 * MINUTE))),
        (turn(1, 4).to_string(), Some(at(6 * MINUTE))),
    ];
    want.sort();
    let mut named = named;
    named.sort();
    assert_eq!(named, want);
    for row in &rows {
        assert_eq!(row.family, FAMILY);
        assert_eq!(row.ended, row.place.at);
        assert_eq!(row.run, Some(run(1)));
        assert_eq!(row.session, Some(session(1)));
        assert_eq!(
            row.place.id.as_bytes(),
            row.key.parse::<TurnId>().unwrap().as_bytes()
        );
    }
    daemon.fold(1);
    let folded = daemon.turns();
    assert_eq!(folded.len(), 1);
    assert!(!folded.holds(&Key::Run(run(1))));
    assert!(!folded.holds(&Key::Session(session(1))));
    assert!(folded.holds(&Key::Session(session(2))));
    assert_eq!(folded.ended_past(at(DAY), Duration::ZERO, 10), [turn(2, 1)]);
    daemon.bring_back(1);
    assert_eq!(daemon.turns(), &whole);
}

/// Retention takes the same turns whether their groups folded or not: the oldest of memory and of
/// the rows together, read page by page, at most a slice; it stops at the first row that ended
/// within the kept days; and where a group came back while its rows stay, memory decides.
#[test]
fn retention_reads_the_same_turns_before_and_after_a_fold() {
    let mut daemon = Daemon::new();
    // Four groups of sixty turns, whose ends interleave: the turn `n` of the group `g` ends at the
    // minute `4n + g + 1`.
    let mut texts = Vec::new();
    for g in 0..4 {
        for n in 0..60 {
            let start = i64::from(4 * n + g) * MINUTE;
            texts.extend(ended(g, n, start));
        }
    }
    // An open turn of the group 0, which has no row.
    texts.push(text(0, 99, 0, false, 0));
    daemon.take(texts);
    let whole = daemon.turns().clone();
    let now = at(DAY + 300 * MINUTE);
    let cut = at(DAY + 100 * MINUTE);
    let before = daemon.due(1, now);
    assert_eq!(before.len(), SLICE);
    let mut oldest: Vec<(i64, TurnId)> = (0..4)
        .flat_map(|g| (0..60).map(move |n| (i64::from(4 * n + g + 1), turn(g, n))))
        .collect();
    oldest.sort_unstable();
    let oldest: Vec<TurnId> = oldest.into_iter().map(|(_, turn)| turn).collect();
    assert_eq!(before, oldest[..SLICE]);
    let before_cut = daemon.due(1, cut);
    assert_eq!(before_cut, oldest[..99]);
    // The groups 0 and 2 fold: 120 rows, more than a page.
    daemon.fold(0);
    daemon.fold(2);
    assert_eq!(daemon.turns().len(), 120);
    assert!(daemon.rows.now().folded().unwrap().len() == 2);
    assert_eq!(daemon.due(1, now), before);
    assert_eq!(daemon.due(1, cut), before_cut);
    assert_eq!(daemon.due(1, at(MINUTE)), []);
    // Every group folds.
    daemon.fold(1);
    daemon.fold(3);
    assert!(daemon.turns().is_empty());
    assert_eq!(daemon.due(1, now), before);
    assert_eq!(daemon.due(1, cut), before_cut);
    // The group 2 comes back while its rows stay: its turns are read once.
    daemon.bring_back(2);
    assert_eq!(daemon.turns().len(), 60);
    assert_eq!(daemon.due(1, now), before);
    // Every group comes back.
    for g in [0, 1, 3] {
        daemon.bring_back(g);
    }
    assert_eq!(daemon.turns(), &whole);
    assert_eq!(daemon.due(1, now), before);
    // The firing asks for the same turns.
    let mut retention = daemon.retention(1);
    assert_eq!(
        retention.run(&firing(), &daemon.seen, now),
        Run::Outside(Ask::RollUp(before))
    );
}

/// The rows of folded turns that do not read fail the firing, which writes nothing and asks for
/// nothing: the next firing reads them again. A row that names no turn does not read, and nor does
/// one that holds no end.
#[test]
fn rows_that_do_not_read_fail_the_firing() {
    /// Rows that fail, or that give a row naming no turn, or one holding no end.
    #[derive(Clone, Copy)]
    enum Broken {
        Gone,
        NoTurn,
        NoEnd,
    }
    impl FoldedTurns for Broken {
        fn turns(&self, after: Option<Place>, limit: NonZeroUsize) -> Result<Vec<Row>, StoreError> {
            let _ = (after, limit);
            let (key, at) = match self {
                Broken::Gone => return Err(StoreError::new("the store is gone")),
                Broken::NoTurn => ("not a turn".to_owned(), Some(at(0))),
                Broken::NoEnd => (turn(9, 9).to_string(), None),
            };
            let place = Place {
                at,
                id: Uuid::nil(),
            };
            Ok(vec![Row::new(FAMILY, key, place)])
        }
    }
    let mut daemon = Daemon::new();
    daemon.take(ended(1, 1, 0).to_vec());
    let (settings, _) = Settings::of_home(Some("[retention]\non = true\nkeep_days = 1\n"));
    for broken in [Broken::Gone, Broken::NoTurn, Broken::NoEnd] {
        let mut retention = Retention::of(&settings)
            .expect("the settings read")
            .reading(Box::new(broken));
        assert!(retention.due_turns(&daemon.seen, at(2 * DAY)).is_err());
        assert_eq!(
            retention.run(&firing(), &daemon.seen, at(2 * DAY)),
            Run::Done(Done {
                outcome: TimerOutcome::Failed,
                texts: Vec::new(),
            })
        );
    }
    // Without the rows of the store, the job reads memory alone.
    let mut alone = Retention::of(&settings).expect("the settings read");
    assert_eq!(
        alone.run(&firing(), &daemon.seen, at(2 * DAY)),
        Run::Outside(Ask::RollUp(vec![turn(1, 1)]))
    );
}

/// A turn whose events state two sessions stands at the lesser, in any order of arrival, and goes
/// with the group of that session alone.
#[test]
fn a_turn_stands_at_the_lesser_session_that_its_events_state() {
    let texts = vec![text(1, 1, 0, false, 2), text(1, 1, MINUTE, true, 1)];
    let mut forth = Daemon::new();
    forth.take(texts.clone());
    let mut back = Daemon::new();
    back.take(texts.into_iter().rev().collect());
    assert_eq!(forth.turns(), back.turns());
    assert!(session(1) < session(2));
    assert!(!forth.turns().holds(&Key::Session(session(2))));
    assert_eq!(forth.turns().rows(&group(2)), []);
    assert_eq!(forth.turns().rows(&group(1)).len(), 1);
    forth.fold(2);
    assert_eq!(forth.turns().len(), 1);
    forth.fold(1);
    assert!(forth.turns().is_empty());
}

/// Over a simulated year, with six turns a day in a group of the day that folds two days after,
/// memory holds the turns of two days at most while the rows hold every ended turn of the groups
/// that folded once, and retention takes at each day's end the same turns as a twin that never
/// folds.
#[test]
fn over_a_year_memory_holds_a_few_days_and_retention_reads_as_a_twin() {
    const DAYS: u16 = 365;
    const TURNS: u16 = 6;
    let mut daemon = Daemon::new();
    let mut twin = Daemon::new();
    let mut most = 0;
    let mut open = 0;
    for day in 0..DAYS {
        let start = i64::from(day) * DAY;
        let mut texts = Vec::new();
        for n in 0..TURNS {
            let millis = start + i64::from(n) * 3_600_000;
            if day % 50 == 0 && n == 0 {
                // A turn left open, which has no row and goes with its group.
                texts.push(text(day, n, millis, false, day));
                open += 1;
            } else {
                texts.extend(ended(day, n, millis));
            }
        }
        daemon.take(texts.clone());
        twin.take(texts);
        if let Some(old) = day.checked_sub(2) {
            daemon.fold(old);
        }
        most = most.max(daemon.turns().len());
        let now = at(start + DAY - 1);
        assert_eq!(daemon.due(3, now), twin.due(3, now), "day {day}");
    }
    assert!(most <= 2 * usize::from(TURNS), "memory held {most} turns");
    assert_eq!(twin.turns().len(), usize::from(DAYS * TURNS));
    let rows = daemon
        .rows
        .now()
        .page(
            &mark(),
            FAMILY,
            Order::OldestFirst,
            None,
            &Narrow::default(),
            NonZeroUsize::new(100_000).unwrap(),
        )
        .unwrap();
    assert_eq!(rows.len(), usize::from((DAYS - 2) * TURNS) - open);
    // Forty days past the year, the oldest turns of the first days are due, read from the rows
    // alone.
    let later = at(i64::from(DAYS + 40) * DAY);
    let due = daemon.due(3, later);
    assert_eq!(due.len(), SLICE);
    assert_eq!(due, twin.due(3, later));
}
