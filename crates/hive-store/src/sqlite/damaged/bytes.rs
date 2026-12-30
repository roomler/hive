//! Damage that a disk does, made in the bytes of the file: each sector of a small store lost, one at a
//! time, and zeros over the start of each row of a page. Whatever is lost, each way to read gives every
//! event at its place, those that the damage hit as damaged rows, or it says what it cannot read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hive_core::event::KindName;
use hive_core::id::{RunId, SessionId};
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::tests::{Hurt, id_at, limit, opened, read_on, texts};
use super::*;
use crate::contract::{
    Appended, Entry, KindOrFamily, Part, Reader, Scope, Store as _, Writer as _,
};
use crate::sqlite::backup::{self, Depth};
use crate::sqlite::read::EVENT_AT;
use crate::sqlite::seek::steps;
use crate::sqlite::{FILE, SqliteStore, reread};

/// The bytes of a sector.
const SECTOR: usize = 512;

/// A store whose file is damaged and put back, and what each way to read gives of it whole.
struct Small {
    home: Home,
    bytes: Vec<u8>,
    texts: Vec<String>,
    asked: Asked,
    whole: Vec<Way>,
    whole_ids: Vec<Ids>,
    /// The first page of the table of the events, and the one of the index of their ids.
    root: usize,
    of_ids: usize,
    /// The leaves of the table of the events, by the number of the page.
    leaves: BTreeSet<usize>,
}

/// What the reads of a store ask for.
struct Asked {
    ids: Vec<Uuid>,
    kinds: BTreeSet<KindName>,
    runs: BTreeSet<RunId>,
    sessions: BTreeSet<SessionId>,
}

/// The ids of the events of a scope with their sessions, or why they do not read.
type Ids = Result<Vec<(Uuid, Option<SessionId>)>, String>;

/// A way to read, and what it gave.
struct Way {
    name: String,
    /// Whether it goes by an index of the events.
    by_index: bool,
    given: Result<Vec<Stored>, String>,
    /// The ids that it says left what it reads, each with the change.
    left: Vec<(Uuid, NonZeroU64)>,
}

impl Asked {
    /// The ids of the whole log, of each run and of each session.
    fn ids_of(&self, store: &SqliteStore) -> Vec<Ids> {
        let runs = self.runs.iter().map(|run| Scope::Run(*run));
        let sessions = self.sessions.iter().map(|session| Scope::Session(*session));
        let scopes = [Scope::All].into_iter().chain(runs).chain(sessions);
        let reader = store.reader();
        let ids = scopes.map(|scope| reader.ids_of(&scope, u64::MAX, limit(1_000)));
        ids.map(|ids| ids.map_err(|error| error.to_string()))
            .collect()
    }

    /// What each way to read gives.
    fn ways(&self, store: &SqliteStore) -> Vec<Way> {
        let (reader, ahead) = (store.reader(), store.log_ahead());
        let way = |name: &str, by_index, given: Result<_, _>| Way {
            name: name.to_owned(),
            by_index,
            given,
            left: Vec::new(),
        };
        let pages = |reader: &dyn Reader, scope: Scope, size| {
            read_on(|at| reader.read(&scope, at, limit(size)))
        };
        let mut ways = vec![
            way("in pages of 3", false, pages(&reader, Scope::All, 3)),
            way("in one page", false, pages(&reader, Scope::All, 1_000)),
            way("ahead", false, pages(&ahead, Scope::All, 5)),
        ];
        for kind in &self.kinds {
            let kinds = [KindOrFamily::Kind(kind.clone())];
            let of_kind = read_on(|at| reader.of_kind(kind, at, limit(2)));
            let of_kinds = read_on(|at| reader.of_kinds(&kinds, at, limit(3)));
            ways.push(way("a kind", true, of_kind));
            ways.push(way("some kinds", true, of_kinds));
        }
        for run in &self.runs {
            ways.push(way("a run", true, pages(&reader, Scope::Run(*run), 4)));
        }
        for session in &self.sessions {
            let given = pages(&reader, Scope::Session(*session), 4);
            ways.push(way("a session", true, given));
        }
        // From a place in the middle on, a read says what left its scope.
        let runs = self.runs.iter().map(|run| Scope::Run(*run));
        let sessions = self.sessions.iter().map(|session| Scope::Session(*session));
        for scope in runs.chain(sessions) {
            let mut left = Vec::new();
            let given = read_on(|at| {
                let first = reader.read(&Scope::All, None, limit(60))?.until;
                let page = reader.read(&scope, at.or(first.as_ref()), limit(4))?;
                left.extend(page.entries.iter().filter_map(|entry| match entry {
                    Entry::Left { id, position } => Some((*id, position.change())),
                    Entry::Event(_) => None,
                }));
                Ok(page)
            });
            ways.push(Way {
                left,
                ..way("a scope from the middle on", true, given)
            });
        }
        let ids = self.ids.iter().filter_map(|id| reader.get(*id).transpose());
        let ids: Result<_, _> = ids.collect();
        let ids = ids.map_err(|error: StoreError| error.to_string());
        ways.push(way("the ids", true, ids));
        ways
    }
}

impl Small {
    fn new(word: &str) -> Self {
        let mut texts = texts();
        texts.truncate(120);
        // One text goes on over pages of its own, and two events came again, the second one in another run
        // and another session.
        let mut long: Value = serde_json::from_str(&texts[69]).expect("a text is JSON");
        long["zz_more"] = json!("m".repeat(9_000));
        texts[69] = long.to_string();
        let mut hurt = Hurt::new(word, BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        for with in ["", "zz"] {
            let text = texts[20].replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
            hurt.append(vec![text]).expect("the text is taken");
        }
        let of: Value = serde_json::from_str(&texts[50]).expect("a text is JSON");
        for other in [
            "01b8fbd1-2d00-7000-8000-00000000000",
            "00000000-0000-7000-8000-00000000000",
        ] {
            let mut text = texts[50].clone();
            for (n, name) in ["run", "session"].into_iter().enumerate() {
                let of = of[name]
                    .as_str()
                    .expect("the event is of a run and a session");
                text = text.replace(of, &format!("{other}{n}"));
            }
            hurt.append(vec![text]).expect("the text is taken");
        }
        let events = read_on(|at| hurt.store.reader().read(&Scope::All, at, limit(100)));
        let events = events.expect("the log reads");
        assert_eq!(events.len(), 120);
        assert_eq!(
            events
                .iter()
                .filter(|event| event.position.change().get() > 120)
                .count(),
            2
        );
        let asked = Asked {
            ids: events.iter().map(|event| event.event.id()).collect(),
            kinds: (events.iter())
                .filter_map(|event| event.stated.kind.clone())
                .collect(),
            runs: events.iter().filter_map(|event| event.stated.run).collect(),
            sessions: events
                .iter()
                .filter_map(|event| event.stated.session)
                .collect(),
        };
        let (whole, whole_ids) = (asked.ways(&hurt.store), asked.ids_of(&hurt.store));
        assert!(whole_ids.iter().all(Result::is_ok));
        assert!(whole.iter().all(|way| way.given.is_ok()));
        let left = whole.iter().filter(|way| !way.left.is_empty()).count();
        assert_eq!(left, 2, "an event left a run and a session");
        let root = root_of(&hurt.store, "events");
        let of_ids = root_of(&hurt.store, "sqlite_autoindex_events_1");
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let bytes = std::fs::read(home.folder().join(FILE)).expect("the file reads");
        let leaves = leaves(&bytes, root);
        assert!(leaves.len() > 8, "{leaves:?}");
        Self {
            home,
            bytes,
            texts,
            asked,
            whole,
            whole_ids,
            root,
            of_ids,
            leaves,
        }
    }

    fn file(&self) -> PathBuf {
        self.home.folder().join(FILE)
    }

    /// The page of a place in the file.
    fn page(&self, at: usize) -> usize {
        at / page_size(&self.bytes) + 1
    }

    /// The leaf that holds the row of a change, and where the row begins in it: with the length of the
    /// row, of two bytes as a rule, and the change.
    fn cell(&self, change: u8) -> (usize, usize) {
        let cells = self.leaves.iter().flat_map(|page| {
            let bytes = page_of(&self.bytes, *page);
            cells(bytes, 8)
                .into_iter()
                .map(move |cell| (*page, bytes, cell))
        });
        let mut cells = cells.filter(|(_, bytes, cell)| {
            let length = bytes[*cell..]
                .iter()
                .take_while(|byte| **byte > 127)
                .count()
                + 1;
            bytes[cell + length] == change
        });
        let (page, _, cell) = cells.next().expect("a leaf holds the change");
        (page, cell)
    }

    /// The store with zeros from `at` on, or why it does not open. Where they change nothing, there is
    /// none.
    fn hurt(&self, at: usize, zeros: usize) -> Option<Result<SqliteStore, String>> {
        self.with(at, &vec![0; zeros])
    }

    /// The store with other bytes from `at` on, as [`Small::hurt`] gives it.
    fn with(&self, at: usize, other: &[u8]) -> Option<Result<SqliteStore, String>> {
        let mut bytes = self.bytes.clone();
        bytes[at..at + other.len()].copy_from_slice(other);
        if bytes == self.bytes {
            return None;
        }
        // A store that was not closed keeps what it wrote beside its file.
        for beside in ["-wal", "-shm"] {
            let beside = self.home.folder().join(format!("{FILE}{beside}"));
            assert!(!beside.exists(), "the store before was closed");
        }
        std::fs::write(self.file(), bytes).expect("the file is written");
        Some(opened(&self.home).map_err(|error| error.to_string()))
    }

    /// How many rows that do not read the check of the closed file names, each as a problem of its own.
    fn named(&self, what: &str) -> u64 {
        let found = backup::check(&self.file(), Depth::Full);
        let found = found.unwrap_or_else(|error| panic!("{what}: {error}"));
        let rows = (found.damaged.iter()).filter(|row| row.why != NotRead::NoCheck);
        let rows: Vec<String> = rows.map(ToString::to_string).collect();
        assert!(
            rows.iter().all(|row| found.problems.contains(row)),
            "{what}"
        );
        number(rows.len())
    }

    /// Holds what each way to read gives against what it gives of the whole file: every event at its place,
    /// as it was or as a damaged row that states the same. It gives how many of the log are damaged, and
    /// what was wrong: a way that says that it cannot read, and one that gives other events.
    fn held(&self, store: &SqliteStore, what: &str) -> (usize, Vec<Wrong>) {
        let (mut damaged, mut wrong) = (0, Vec::new());
        for (whole, now) in self.whole.iter().zip(self.asked.ways(store)) {
            let what = format!("{what}, {}", whole.name);
            let events = whole.given.as_ref().expect("the whole file reads");
            let given = match now.given {
                Ok(given) => given,
                Err(said) => {
                    let names = said.contains(FILE) && said.contains("hive db check");
                    assert!(names || said.contains("no store makes"), "{what}: {said}");
                    wrong.push(Wrong::Said(now.by_index, said));
                    continue;
                }
            };
            let changes = |events: &[Stored]| -> Vec<NonZeroU64> {
                events.iter().map(|event| event.position.change()).collect()
            };
            if changes(events) != changes(&given) || now.left != whole.left {
                wrong.push(Wrong::Others(now.by_index));
                continue;
            }
            let mut stand = 0;
            for (now, whole) in given.iter().zip(events) {
                assert_eq!(now.again, whole.again, "{what}");
                if now.text.get() == whole.text.get() {
                    continue;
                }
                stand += 1;
                assert!(now.text.get().starts_with(r#"{"row_damaged":"#), "{what}");
                assert!(matches!(now.event, ReadEvent::Unread(_)), "{what}");
                assert_eq!(now.position, whole.position, "{what}");
                let (now, whole) = (&now.stated, &whole.stated);
                assert_eq!(
                    (now.id, &now.kind, now.run, now.session),
                    (whole.id, &whole.kind, whole.run, whole.session),
                    "{what}"
                );
                // What no index holds is what it was, or not known.
                let same = [
                    now.at.is_none() || now.at == whole.at,
                    now.node.is_none() || now.node == whole.node,
                    now.source.is_none() || now.source == whole.source,
                    now.agent.is_none() || now.agent == whole.agent,
                    now.turn.is_none() || now.turn == whole.turn,
                    now.version.is_none() || now.version == whole.version,
                ];
                assert!(
                    same.iter().all(|same| *same),
                    "{what}: {now:?} for {whole:?}"
                );
            }
            if !now.by_index {
                assert!(damaged == 0 || damaged == stand, "{what}");
                damaged = stand;
            }
        }
        (damaged, wrong)
    }

    /// The same of the ids of the whole log, of each run and of each session, each with its session.
    fn held_ids(&self, store: &SqliteStore, what: &str) -> Vec<Wrong> {
        let mut wrong = Vec::new();
        for (n, (whole, now)) in (self.whole_ids.iter().zip(self.asked.ids_of(store))).enumerate() {
            match now {
                Err(said) => {
                    let names = said.contains(FILE) || said.contains("no store makes");
                    assert!(names, "{what}, the ids {n}: {said}");
                    wrong.push(Wrong::Said(n > 0, said));
                }
                Ok(now) if whole.as_ref() != Ok(&now) => wrong.push(Wrong::Others(n > 0)),
                Ok(_) => {}
            }
        }
        wrong
    }
}

/// What is wrong with a way to read, and whether it goes by an index.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Wrong {
    /// It says that it cannot read, and why.
    Said(bool, String),
    /// It gives other events, and says nothing.
    Others(bool),
}

/// The first page of a table or an index.
fn root_of(store: &SqliteStore, name: &str) -> usize {
    let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
    let root = (store.connection).query_row(sql, [name], |row| row.get::<_, i64>(0));
    usize::try_from(root.expect("it is there")).expect("a page")
}

fn page_size(bytes: &[u8]) -> usize {
    usize::from(u16::from_be_bytes([bytes[16], bytes[17]]))
}

/// A page of the file, from 1 on.
fn page_of(bytes: &[u8], page: usize) -> &[u8] {
    let size = page_size(bytes);
    &bytes[(page - 1) * size..page * size]
}

/// Where each cell of a page of a tree begins, after a header of so many bytes.
fn cells(page: &[u8], header: usize) -> Vec<usize> {
    let count = usize::from(u16::from_be_bytes([page[3], page[4]]));
    let place = |at: usize| usize::from(u16::from_be_bytes([page[at], page[at + 1]]));
    (0..count).map(|cell| place(header + 2 * cell)).collect()
}

/// The leaves of the tree of a table under a page: 13 is the mark of a leaf, and 5 that of a page over
/// others, of which it holds the numbers.
fn leaves(bytes: &[u8], root: usize) -> BTreeSet<usize> {
    let page = page_of(bytes, root);
    if page[0] == 13 {
        return BTreeSet::from([root]);
    }
    assert_eq!(page[0], 5, "the page {root} is of a table");
    let under = |at: usize| {
        let number = [page[at], page[at + 1], page[at + 2], page[at + 3]];
        usize::try_from(u32::from_be_bytes(number)).expect("a page")
    };
    let under = cells(page, 12).into_iter().map(under).chain([under(8)]);
    under.flat_map(|page| leaves(bytes, page)).collect()
}

/// Each sector of the file is lost, one at a time. The file is refused by its name, or each way to read
/// gives every event of the log at its place, the lost ones as damaged rows that are counted, or it says
/// which file is damaged. A lost sector of a leaf of the events, but for the first, which holds what
/// SQLite keeps of the page, or of a page over which a text goes on, is an error of none of them, and the store takes the same texts again and a
/// new one after it.
///
/// A sector of a page of an index is the one that says nothing: the log itself is whole, and the ways that
/// go by the index may give fewer events.
#[test]
fn a_lost_sector_takes_no_event_in_silence() {
    let small = Small::new("damaged-sectors");
    let (mut refused, mut said, mut rows, mut hidden, mut copies) = (0, 0, 0, 0, 0);
    for at in (0..small.bytes.len()).step_by(SECTOR) {
        let what = format!("the sector {}", at / SECTOR);
        let Some(store) = small.hurt(at, SECTOR) else {
            continue;
        };
        let mut store = match store {
            Ok(store) => store,
            Err(error) => {
                let names = error.contains(FILE) && error.contains("backup");
                assert!(names || at < SECTOR, "{what}: {error}");
                refused += 1;
                continue;
            }
        };
        let (damaged, mut wrong) = small.held(&store, &what);
        wrong.extend(small.held_ids(&store, &what));
        let page = small.page(at);
        let of_index = [2, 10].contains(&page_of(&small.bytes, page)[0]);
        let first = at % page_size(&small.bytes) == 0;
        let silent = |wrong: &&Wrong| matches!(wrong, Wrong::Others(_));
        if of_index {
            assert!(!wrong.contains(&Wrong::Others(false)), "{what}");
            hidden += u32::from(wrong.iter().any(|wrong| silent(&wrong)));
        } else {
            assert_eq!(wrong.iter().find(silent), None, "{what}");
        }
        said += u32::from(
            wrong
                .iter()
                .any(|wrong| matches!(wrong, Wrong::Said(false, _))),
        );
        let count = store.damaged_rows();
        assert!(count.unknown() >= number(damaged), "{what}");
        let of_text = page_of(&small.bytes, page);
        let of_text = of_text[0] == 0 && of_text.windows(64).any(|part| part == [b'm'; 64]);
        if !of_text && (!small.leaves.contains(&page) || first) {
            assert!(damaged == 0 || !wrong.is_empty(), "{what}: {damaged}");
            store.close().expect("the store closes");
            continue;
        }
        assert_eq!(wrong, [], "{what}");
        assert_eq!(
            count.unknown(),
            number(damaged),
            "{what}: {:?}",
            count.rows()
        );
        rows += u32::from(damaged > 0);
        // A copy made beside the open store opens and gives the same log, as damaged as it is, and says so.
        let restored = Home::new("damaged-restored").expect("a home of the kit");
        let copied = backup::backup(&small.file(), &restored.folder().join(FILE));
        match copied {
            Ok(copied) => {
                assert_eq!(number(copied.unread), number(damaged), "{what}");
                let copy = opened(&restored).unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(small.held(&copy, &what), (damaged, Vec::new()), "{what}");
                assert_eq!(copy.damaged_rows().unknown(), number(damaged), "{what}");
                copy.close().expect("the copy closes");
                copies += 1;
            }
            // SQLite itself refuses the text that lost the way to its next page, and copies nothing.
            Err(error) => {
                assert!(error.to_string().contains(FILE), "{what}: {error}");
                assert!(
                    count.rows().iter().any(|row| row.why == NotRead::Torn),
                    "{what}"
                );
                assert!(!restored.folder().join(FILE).exists(), "{what}");
            }
        }
        // An import of the same texts changes nothing, and an event of a new id comes after them.
        let held = store.counts().expect("they read").held;
        let made = store.append(small.texts.clone());
        let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
        assert!(
            made.iter()
                .all(|made| matches!(made, Appended::Kept { .. })),
            "{what}: {made:?}"
        );
        let new = small.texts[0].replacen(
            &id_at(&small.texts, 1).to_string(),
            "00000000-0000-7000-8000-0000000000b1",
            1,
        );
        let made = store.append(vec![new]);
        let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
        assert!(matches!(&made[..], [Appended::New(_)]), "{what}: {made:?}");
        assert_eq!(store.counts().expect("they read").held, held + 1, "{what}");
        let ahead = store.log_ahead();
        let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
        assert_eq!(events.expect("it reads").len(), 121, "{what}");
        assert_eq!(count.unknown(), number(damaged), "{what}");
        drop(ahead);
        // Another build reads the log again at its opening, and finds the same.
        (store.connection)
            .execute("UPDATE store SET kinds = NULL", [])
            .expect("the mark of the build is gone");
        store.close().expect("the store closes");
        let store = opened(&small.home).expect("the store opens");
        let ahead = store.log_ahead();
        let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
        assert_eq!(events.expect("it reads").len(), 121, "{what}");
        assert_eq!(store.damaged_rows().unknown(), number(damaged), "{what}");
        drop(ahead);
        store.close().expect("the store closes");
        assert_eq!(small.named(&what), number(damaged), "{what}");
    }
    // Each of these came about, or the test says less than it seems to.
    assert!(rows > 80, "{rows} sectors took a row");
    assert!(copies > 80, "{copies} copies were made");
    assert!(refused > 5 && said > 10, "{refused} refused, {said} said");
    assert!(
        hidden > 5,
        "{hidden} sectors of an index hid events: say so where none does"
    );
}

/// Zeros over the start of a row, for more bytes or fewer: from each byte on of its length, its change and
/// the places of its columns, and from every fifth of the columns. The rows are the first of the log and
/// one that came again.
#[test]
fn zeros_from_any_byte_of_the_start_of_a_row_take_no_event_in_silence() {
    let small = Small::new("damaged-heads");
    let size = page_size(&small.bytes);
    let mut rows = 0;
    for change in [1, 121] {
        let (page, cell) = small.cell(change);
        let head = cell.saturating_sub(3)..cell + 24;
        let columns = (cell + 24..cell + 150).step_by(5);
        for from in head.chain(columns).filter(|from| from + 1 < size) {
            for zeros in [1, 16, 400] {
                let zeros = zeros.min(size - from);
                let what = format!(
                    "{zeros} zeros from {} of the change {change}",
                    from.wrapping_sub(cell).cast_signed()
                );
                let Some(store) = small.hurt((page - 1) * size + from, zeros) else {
                    continue;
                };
                let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
                let (damaged, mut wrong) = small.held(&store, &what);
                // A few bytes of a column leave another id there, which only the text tells.
                if zeros >= 400 {
                    wrong.extend(small.held_ids(&store, &what));
                }
                assert_eq!(wrong, [], "{what}");
                assert_eq!(store.damaged_rows().unknown(), number(damaged), "{what}");
                rows += u32::from(damaged > 0);
                store.close().expect("the store closes");
            }
        }
    }
    assert!(rows > 150, "{rows} of them took a row");
}

/// Other bytes than zeros in the start of a row: a change that is past the last one, a head that is longer
/// than its row, and a column that states more bytes than SQLite takes. SQLite refuses such a row, or finds
/// it out of its order. Each way to read gives every event at its place then, and the check of the file
/// names each that does not read.
#[test]
fn a_changed_start_of_a_row_takes_no_event_in_silence_and_the_check_names_it() {
    let small = Small::new("damaged-other");
    let size = page_size(&small.bytes);
    let (mut rows, mut refused) = (0, 0);
    for change in (2..120).step_by(3) {
        let (page, cell) = small.cell(change);
        // The change stands after the length of the row, of two bytes, and before the head.
        for (at, other) in [
            (2, &[0x7F][..]),
            (3, &[0xFF, 0xFF, 0x7F]),
            (5, &[0x8F, 0xFF, 0xFF, 0xFF, 0x7F]),
            (8, &[0x8F, 0xFF, 0xFF, 0xFF, 0x7F]),
        ] {
            let what = format!("the change {change} with {other:02x?} at {at}");
            if cell + at + other.len() > size {
                continue;
            }
            let store = (small.with((page - 1) * size + cell + at, other)).expect("they change it");
            let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
            let (damaged, wrong) = small.held(&store, &what);
            assert_eq!(wrong, [], "{what}");
            // Where the row lost its change alone, it is the one that is damaged.
            assert!(damaged == 1 || at > 2 && damaged > 0, "{what}: {damaged}");
            assert_eq!(store.damaged_rows().unknown(), number(damaged), "{what}");
            let sum = "SELECT sum(unread) FROM events";
            let sum = (store.connection).query_row(sum, [], |row| row.get::<_, i64>(0));
            refused += u32::from(sum.is_err());
            store.close().expect("the store closes");
            assert_eq!(small.named(&what), number(damaged), "{what}");
            rows += 1;
        }
    }
    assert!(rows > 120, "{rows} of them took a row");
    assert!(refused > 30, "SQLite refused {refused} of them");
}

/// The number that stands at a place of a file as SQLite writes it, seven bits in a byte, and the place behind it.
fn read_number(bytes: &[u8], at: usize) -> (u64, usize) {
    let mut number = 0;
    for (n, byte) in bytes[at..at + 8].iter().enumerate() {
        number = number << 7 | u64::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return (number, at + n + 1);
        }
    }
    panic!("a number of the test is small")
}

/// A number of five bytes as SQLite writes it.
fn five_bytes(number: u64) -> [u8; 5] {
    [4, 3, 2, 1, 0].map(|part| {
        let bits = u8::try_from(number >> (7 * part) & 0x7F).expect("seven bits");
        bits | if part > 0 { 0x80 } else { 0 }
    })
}

/// The start of a row that states a text of more bytes than SQLite takes: SQLite says so and not that the file is
/// damaged. The row does not read all the same, and nothing else is lost with it.
#[test]
fn a_row_that_states_more_bytes_than_sqlite_takes_does_not_read() {
    let small = Small::new("damaged-big");
    let size = page_size(&small.bytes);
    let (page, cell) = small.cell(64);
    let at = (page - 1) * size + cell;
    // The length of the row, its change, the length of its head, and the form of each column, of which that of the
    // text is the last.
    let (whole, change) = read_number(&small.bytes, at);
    let (number, head) = read_number(&small.bytes, change);
    assert_eq!(number, 64);
    let (length, mut form) = read_number(&small.bytes, head);
    let end = head + usize::try_from(length).expect("a short head");
    let mut text = form;
    while form < end {
        text = form;
        form = read_number(&small.bytes, form).1;
    }
    // SQLite holds the length of the row against those of its head and its columns.
    let before = whole - length - (read_number(&small.bytes, text).0 - 13) / 2;
    let big = 1_100_000_000_u64;
    let forms = &small.bytes[head + 1..text];
    let new_head = u8::try_from(1 + forms.len() + 5).expect("a short head");
    let start = [
        &five_bytes(u64::from(new_head) + before + big)[..],
        &small.bytes[change..head],
        &[new_head],
        forms,
        &five_bytes(2 * big + 13),
    ]
    .concat();
    let store = (small.with(at, &start).expect("they change it")).expect("the store opens");
    let sum = "SELECT text FROM events WHERE change = 64";
    let sum = (store.connection).query_row(sum, [], |row| row.get::<_, String>(0));
    let code = sum
        .expect_err("SQLite takes no such text")
        .sqlite_error_code();
    assert_eq!(code, Some(rusqlite::ErrorCode::TooBig));
    let (damaged, wrong) = small.held(&store, "a big text");
    assert_eq!((damaged, wrong), (1, Vec::new()));
    assert_eq!(store.damaged_rows().unknown(), 1);
    store.close().expect("the store closes");
    assert_eq!(small.named("a big text"), 1);
}

/// SQLite refuses a page of the rows, and a text on another page is damaged. A rule that SQLite does not let be read to
/// its end is one problem, the rows of the page are one together, and the row of the other page is named, as is one
/// that lost its change shortly before the page. Where the
/// index of the ids is refused as well, nothing says which rows there are, and that is one problem too.
#[test]
fn the_check_goes_on_past_a_page_that_sqlite_refuses() {
    let small = Small::new("damaged-rules");
    let size = page_size(&small.bytes);
    let (page, _) = small.cell(64);
    let rows = cells(page_of(&small.bytes, page), 8).len();
    let mut changes = (1..=120).filter(|change| ![21, 51].contains(change));
    let first = changes.find(|change| small.cell(*change).0 == page);
    let behind = changes.find(|change| small.cell(*change).0 != page);
    let (first, behind) = (first.expect("a row"), behind.expect("a row behind"));
    let mut bytes = small.bytes.clone();
    bytes[(page - 1) * size..][..SECTOR].fill(0);
    // A row shortly before the page loses its change, and another one stands between them.
    let before = first - 2;
    assert!(
        [before, first - 1]
            .iter()
            .all(|change| small.cell(*change).0 != page)
    );
    bytes[change_of_row(&small.bytes, &small.leaves, u64::from(before))] = 0x7F;
    let text = &small.texts[usize::from(behind) - 1].as_bytes()[..60];
    let text = bytes.windows(60).position(|part| part == text);
    bytes[text.expect("the text is there")..][..20].fill(0);
    let checked = |bytes: &[u8]| {
        std::fs::write(small.file(), bytes).expect("the file is written");
        backup::check(&small.file(), Depth::Full).expect("the file is checked")
    };
    let stops = |found: &backup::Integrity, rule: &str| {
        let says = format!("{rule} of the store cannot be held to the rules of the schema: ");
        let of_it = found.problems.iter().filter(|said| said.starts_with(&says));
        of_it.count()
    };
    let found = checked(&bytes);
    assert_eq!(stops(&found, "the counts"), 1, "{:?}", found.problems);
    assert_eq!(stops(&found, "the events"), 0, "{:?}", found.problems);
    let page_says = format!(
        "SQLite reads no page of the table events that holds {rows} rows of the log, the first of them of the change {first}"
    );
    assert!(found.problems.contains(&page_says), "{:?}", found.problems);
    let named: Vec<u64> = found.damaged.iter().map(|row| row.change.get()).collect();
    assert_eq!(
        named,
        [before, behind].map(u64::from),
        "{:?}",
        found.problems
    );
    bytes[(small.of_ids - 1) * size..][..SECTOR].fill(0);
    let found = checked(&bytes);
    assert_eq!(stops(&found, "the events"), 1, "{:?}", found.problems);
}

/// The id of a row is zeros in the table. The index of the ids still names it, for a read of the events and for the
/// list of the ids alike.
#[test]
fn an_id_of_zeros_is_the_one_that_the_index_names() {
    let small = Small::new("damaged-nil");
    let (page, cell) = small.cell(64);
    let at = (page - 1) * page_size(&small.bytes) + cell;
    let id = id_at(&small.texts, 64);
    let row = &small.bytes[at..at + 200];
    let place = row.windows(16).position(|part| part == id.as_bytes());
    let place = at + place.expect("the row holds the id");
    let store = (small.with(place, &[0; 16]).expect("they change it")).expect("the store opens");
    assert_eq!(small.held(&store, "zeros"), (1, Vec::new()));
    assert_eq!(small.held_ids(&store, "zeros"), []);
    store.close().expect("the store closes");
}

/// The pages over the leaves of the table under a page, and the page itself where it is one.
fn over_the_leaves(bytes: &[u8], root: usize) -> Vec<usize> {
    let page = page_of(bytes, root);
    if page[0] != 5 {
        return Vec::new();
    }
    let mut over = vec![root];
    for at in cells(page, 12).into_iter().chain([8]) {
        let number = [page[at], page[at + 1], page[at + 2], page[at + 3]];
        let under = usize::try_from(u32::from_be_bytes(number)).expect("a page");
        over.extend(over_the_leaves(bytes, under));
    }
    over
}

/// Where the last byte of the number stands that begins at a place of a file.
fn end_of_number(bytes: &[u8], at: usize) -> usize {
    read_number(bytes, at).1 - 1
}

/// Where the change of the row of a change stands in a file, after the length of the row.
fn change_of_row(bytes: &[u8], leaves: &BTreeSet<usize>, change: u64) -> usize {
    let size = page_size(bytes);
    let cells = leaves.iter().flat_map(|page| {
        let cells = cells(page_of(bytes, *page), 8).into_iter();
        cells.map(move |cell| read_number(bytes, (page - 1) * size + cell).1)
    });
    let mut cells = cells.filter(|at| read_number(bytes, *at).0 == change);
    cells.next().expect("a leaf holds the change")
}

/// One bit of a change that a page over the leaves names: the search leads each row of a part of the table astray,
/// before the change that it names now or behind it. No row is damaged, so each is given whole by each way to read,
/// none counts, and an import of the same texts changes nothing.
#[test]
fn a_changed_bit_over_the_leaves_takes_no_event() {
    let small = Small::new("damaged-over");
    let size = page_size(&small.bytes);
    let (mut astray, mut stayed) = (0, 0);
    // The first text of each comes behind the held one by the rule of the log, and the second one
    // before it.
    let others = ["zz", "a"].into_iter().flat_map(|with| {
        let with = format!(r#""data":{{"{with}":1,"#);
        let texts = small.texts.iter();
        texts.map(move |text| text.replacen(r#""data":{"#, &with, 1))
    });
    let others: Vec<String> = others.collect();
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let mut whole = opened(&small.home).expect("the store opens");
    let of_others = whole.append(others.clone());
    let of_others = of_others.expect("the texts are taken");
    whole.close().expect("the store closes");
    for page in over_the_leaves(&small.bytes, small.root) {
        for cell in cells(page_of(&small.bytes, page), 12) {
            // The change stands after the number of the page.
            let at = end_of_number(&small.bytes, (page - 1) * size + cell + 4);
            for bit in 0..7 {
                let what = format!("the page {page}, the cell at {cell}, the bit {bit}");
                let other = [small.bytes[at] ^ (1 << bit)];
                let store = (small.with(at, &other)).expect("they change it");
                let mut store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(small.held(&store, &what), (0, Vec::new()), "{what}");
                assert_eq!(small.held_ids(&store, &what), [], "{what}");
                assert_eq!(store.damaged_rows().unknown(), 0, "{what}");
                let misses = |change: &i64| {
                    let found =
                        (store.connection).query_row(seek::UP_TO, [change], |row| row.get(0));
                    found.ok() != Some(*change)
                };
                // The changes 21 and 51 hold no event any more, as theirs came again.
                astray += (1..=120).filter(misses).count().saturating_sub(2);
                let made = store.append(small.texts.clone());
                let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
                let is_kept = |made: &Appended| matches!(made, Appended::Kept { .. });
                assert!(made.iter().all(is_kept), "{what}: {made:?}");
                // Each comes again with one word more. A row that the search misses reads whole and
                // stays.
                let made = store.append(others.clone());
                let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
                for (made, whole) in made.iter().zip(&of_others) {
                    let stays = matches!(made, Appended::Kept { differs: true });
                    stayed += usize::from(stays && !is_kept(whole));
                    let same = core::mem::discriminant(made) == core::mem::discriminant(whole);
                    assert!(same || stays, "{what}: {made:?} for {whole:?}");
                }
                assert_eq!(store.damaged_rows().unknown(), 0, "{what}");
                let read = read_on(|at| store.reader().read(&Scope::All, at, limit(50)));
                assert_eq!(read.map(|events| events.len()), Ok(120), "{what}");
                store.close().expect("the store closes");
                assert_eq!(small.named(&what), 0, "{what}");
            }
        }
    }
    assert!(astray > 500, "the search missed {astray} rows");
    assert!(stayed > 100, "{stayed} rows stayed");
}

impl Small {
    /// Changes one byte so that a read in order passes rows and what is left stands in order.
    /// Whatever the table does not give any more, the start counts, the check of the file names,
    /// and the command that copies the file says of the copy. It gives how many rows the copy
    /// lacks, and nothing where SQLite refuses the file.
    fn leaves_out(&self, at: usize, other: u8, what: &str) -> Option<u64> {
        let store = self.with(at, &[other]).expect("it changes").ok()?;
        let whole_of = |store: &SqliteStore| {
            let ahead = store.log_ahead();
            let events = read_on(|at| ahead.read(&Scope::All, at, limit(50))).ok()?;
            let is_whole = |event: &&Stored| !event.text.get().starts_with(r#"{"row_damaged":"#);
            let whole = events.iter().filter(is_whole);
            Some(whole.map(|event| event.event.id()).collect::<BTreeSet<_>>())
        };
        let given = whole_of(&store);
        let counted = store.damaged_rows().unknown();
        let restored = Home::new("damaged-out-restored").expect("a home of the kit");
        let copied = backup::backup(&self.file(), &restored.folder().join(FILE));
        store.close().expect("the store closes");
        let given = given?;
        assert!(number(given.len()) + counted >= 120, "{what}: {counted}");
        assert!(number(given.len()) + self.named(what) >= 120, "{what}");
        let copied = copied.ok()?;
        let copy = opened(&restored).unwrap_or_else(|error| panic!("{what}: {error}"));
        let of_copy = whole_of(&copy).expect("the copy reads");
        let unread = number(copied.unread);
        assert_eq!(number(of_copy.len()) + unread, 120, "{what}: {copied:?}");
        assert_eq!(copy.damaged_rows().unknown(), unread, "{what}");
        let lacks = given.difference(&of_copy).count();
        assert!(copied.lacks >= lacks, "{what}: {copied:?}, {lacks}");
        copy.close().expect("the copy closes");
        Some(unread)
    }
}

/// One bit of the number of a page, in a page over the rows: another page stands in the place of
/// one, or none. The rows that are left can stand in order, so no read in order meets the ones that
/// are gone.
#[test]
fn a_page_that_another_one_stands_for_is_not_missing_from_a_copy_in_silence() {
    let small = Small::new("damaged-other-page");
    let size = page_size(&small.bytes);
    let mut lacking = 0;
    for page in over_the_leaves(&small.bytes, small.root) {
        for cell in cells(page_of(&small.bytes, page), 12)
            .into_iter()
            .chain([8])
        {
            let at = (page - 1) * size + cell + 3;
            for bit in 0..8 {
                let what = format!("the page {page}, the cell at {cell}, the bit {bit}");
                let lacks = small.leaves_out(at, small.bytes[at] ^ (1 << bit), &what);
                lacking += usize::from(lacks.is_some_and(|rows| rows > 0));
            }
        }
    }
    assert!(lacking > 0, "each copy was whole");
}

/// One bit of the number of the rows that a leaf states: it states fewer than it has, and those
/// that are left stand in order.
#[test]
fn rows_that_a_page_does_not_state_are_not_missing_from_a_copy_in_silence() {
    let small = Small::new("damaged-fewer");
    let size = page_size(&small.bytes);
    let mut lacking = 0;
    for leaf in &small.leaves {
        let at = (leaf - 1) * size + 4;
        for bit in (0..8).filter(|bit| small.bytes[at] & (1 << bit) != 0) {
            let what = format!("the leaf {leaf}, the bit {bit}");
            let lacks = small.leaves_out(at, small.bytes[at] ^ (1 << bit), &what);
            lacking += usize::from(lacks.is_some_and(|rows| rows > 0));
        }
    }
    assert!(
        lacking > small.leaves.len() / 2,
        "{lacking} copies lacked rows"
    );
}

/// One bit of the change of a row: that row is damaged, and no other one with it, in the store, for the check of its
/// file, and in a copy of it.
#[test]
fn a_changed_bit_of_a_change_takes_that_row_alone() {
    let small = Small::new("damaged-bit");
    let (mut copies, mut beside) = (0, 0);
    for change in (1..120).filter(|change| ![21, 51].contains(change)) {
        let at = change_of_row(&small.bytes, &small.leaves, change);
        for bit in (0..7).filter(|bit| (change + bit) % 4 == 0) {
            let what = format!("the change {change}, the bit {bit}");
            let other = [small.bytes[at] ^ (1 << bit)];
            let store = (small.with(at, &other)).expect("they change it");
            let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
            // An event stood at the next change once, which a later one replaced: the row stands in order there.
            beside += usize::from([21, 51].contains(&other[0]) && other[0] == small.bytes[at] + 1);
            assert_eq!(small.held(&store, &what), (1, Vec::new()), "{what}");
            assert_eq!(small.held_ids(&store, &what), [], "{what}");
            assert_eq!(store.damaged_rows().unknown(), 1, "{what}");
            let held = reread::held(&store.connection, store.id, 0, 1_000);
            let held = held.unwrap_or_else(|error| panic!("{what}: {error}"));
            let whole = small.whole[0].given.as_ref().expect("the whole file reads");
            assert_eq!(held.len(), whole.len(), "{what}");
            for (held, whole) in held.iter().zip(whole) {
                let at = whole.position.change().get();
                assert_eq!(u64::try_from(held.change), Ok(at), "{what}");
                let is_it = held.text.as_deref() == Ok(whole.text.get());
                assert_eq!(is_it, at != change, "{what}: {:?} at {at}", held.text);
            }
            let restored = Home::new("damaged-bit-restored").expect("a home of the kit");
            let copied = backup::backup(&small.file(), &restored.folder().join(FILE));
            let copied = copied.unwrap_or_else(|error| panic!("{what}: {error}"));
            store.close().expect("the store closes");
            assert_eq!(small.named(&what), 1, "{what}");
            assert_eq!((copied.unread, copied.lacks), (1, 0), "{what}");
            let copy = opened(&restored).unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(small.held(&copy, &what), (1, Vec::new()), "{what}");
            assert_eq!(copy.damaged_rows().unknown(), 1, "{what}");
            copy.close().expect("the copy closes");
            copies += 1;
        }
    }
    assert!(copies > 150, "{copies} copies were made");
    assert!(beside > 0, "no row took a change that is free");
}

/// The head of a row states another type for one of its columns than an append writes. The text is held all the same: it
/// is known where it comes again, what comes beside it is taken, and no other text of its id takes the place of the row.
#[test]
fn a_column_of_another_type_fails_no_append() {
    let small = Small::new("damaged-type");
    // The number of the types follows the change, and each type is of one byte. A blob of 16 bytes is of the type 44,
    // and a text of 16 bytes of the type 45. The types 8 and 9 are the numbers 0 and 1, and 0 is nothing.
    let types = change_of_row(&small.bytes, &small.leaves, 40) + 2;
    let text = &small.texts[39];
    let new = "01b8fbd1-2d00-7000-8000-0000000000ff";
    let new = small.texts[0].replace(&id_at(&small.texts, 1).to_string(), new);
    let columns = [
        ("id", 1, 45),
        ("run", 8, 45),
        ("session", 10, 45),
        ("unread", 12, 0),
    ];
    for (column, of, to) in columns {
        let is = small.bytes[types + of];
        assert!(is == 44 || (is == 8 && to == 0), "{column}: {is}");
        let store = small.with(types + of, &[to]).expect("it changes");
        let mut store = store.unwrap_or_else(|error| panic!("{column}: {error}"));
        let mut append = |text: String| {
            let made = store.append(vec![text, new.clone()]);
            made.unwrap_or_else(|error| panic!("{column}: {error}"))
        };
        let made = append(text.clone());
        let is_known = matches!(
            made[..],
            [Appended::Kept { differs: false }, Appended::New(_)]
        );
        assert!(is_known, "{column}: {made:?}");
        for with in ["", "zz"] {
            let other = text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
            assert_ne!(other, *text);
            let made = append(other);
            let stays = matches!(made[..], [Appended::Kept { differs: true }, _]);
            assert!(stays, "{column}: {made:?}");
        }
        assert_eq!(store.counts().expect("they read").held, 121, "{column}");
        store.close().expect("the store closes");
    }
}

/// The same of an event of a later build, which no build before it reads: it is held against the text that comes for its id as the
/// unread event that it is, and its row does not count as one that does not read.
#[test]
fn a_column_of_another_type_makes_no_damaged_row_of_an_event_of_a_later_build() {
    let home = Hurt::new("damaged-later", BTreeMap::new());
    let id = "00000000-0000-7000-8000-0000000000b2";
    let text = |data: &str| {
        format!(
            r#"{{"id":"{id}","kind":"zz.made","version":1,"run":"01b8fbd1-2d00-7000-8000-000000000001","data":{{"{data}":1}}}}"#
        )
    };
    let Hurt {
        mut store, home, ..
    } = home;
    let made = store.append(vec![text("b")]).expect("the text is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    let root = root_of(&store, "events");
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let run = change_of_row(&bytes, &leaves(&bytes, root), 1) + 2 + 8;
    assert_eq!(bytes[run], 44, "a blob of 16 bytes");
    bytes[run] = 45;
    std::fs::write(&file, bytes).expect("the file is written");
    let mut store = opened(&home).expect("the store opens");
    for data in ["a", "c"] {
        let made = store.append(vec![text(data)]).expect("the text is taken");
        assert!(
            matches!(made[..], [Appended::Kept { differs: true }]),
            "{data}: {made:?}"
        );
    }
    let differs = store.reader().difference(id.parse().expect("an id"));
    let differs = differs.expect("it reads").expect("the texts differ");
    assert_eq!(differs.parts, BTreeSet::from([Part::Data]));
    assert_eq!(store.counts().expect("they read").unread, 1);
    store.close().expect("the store closes");
}

/// The key of a row is a later one than the change up to which the ids are asked for: the rows behind it are in the list
/// all the same.
#[test]
fn a_later_key_ends_no_list_of_the_ids_up_to_a_change() {
    let small = Small::new("damaged-until");
    let ids = |store: &SqliteStore| {
        let ids = store.reader().ids_of(&Scope::All, 40, limit(16));
        ids.expect("the ids read")
    };
    let at = change_of_row(&small.bytes, &small.leaves, 20);
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let store = opened(&small.home).expect("the store opens");
    let whole = ids(&store);
    store.close().expect("the store closes");
    assert_eq!(whole.len(), 39, "the change 21 holds no event any more");
    let store = (small.with(at, &[60]).expect("they change it")).expect("the store opens");
    assert_eq!(ids(&store), whole);
    store.close().expect("the store closes");
}

/// The rows of a [`Far`] store.
const FAR_ROWS: u16 = 2_000;

/// A closed store whose table of the events has two levels of pages over its leaves.
struct Far {
    home: Home,
    texts: Vec<String>,
    /// The bytes of its file.
    whole: Vec<u8>,
    leaves: BTreeSet<usize>,
    /// Where the first page of the table names the last change under another page, and that change.
    over: usize,
    named: u64,
}

impl Far {
    fn new(word: &str) -> Self {
        let mut hurt = Hurt::new(word, BTreeMap::new());
        let more = "m".repeat(1_900);
        let text = |n: u16| {
            format!(
                r#"{{"id":"00000000-0000-7000-8000-{n:012x}","kind":"zz.made","version":1,"session":"00000000-0000-7000-9000-000000000001","more":"{more}"}}"#
            )
        };
        let texts: Vec<String> = (1..=FAR_ROWS).map(text).collect();
        hurt.append(texts.clone()).expect("the texts are taken");
        let root = root_of(&hurt.store, "events");
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let whole = std::fs::read(home.folder().join(FILE)).expect("the file reads");
        assert!(over_the_leaves(&whole, root).len() > 2);
        // One bit of that change makes a later one of it, and another bit an earlier one.
        let mut over = cells(page_of(&whole, root), 12)
            .into_iter()
            .map(|cell| (root - 1) * page_size(&whole) + cell + 4)
            .filter(|at| (700..1_000).contains(&read_number(&whole, *at).0));
        let over = over.next().expect("a page is named by such a change");
        let named = read_number(&whole, over).0;
        assert_eq!(
            end_of_number(&whole, over),
            over + 1,
            "a change of two bytes"
        );
        let leaves = leaves(&whole, root);
        Self {
            home,
            texts,
            whole,
            leaves,
            over,
            named,
        }
    }
}

/// Two rows that lost their changes stand far apart: each is looked for beside its place, and the rows between them are
/// not passed.
#[test]
fn two_lost_rows_far_apart_are_looked_for_beside_their_places() {
    let far = Far::new("damaged-apart");
    let mut bytes = far.whole.clone();
    for change in [200, 1_800] {
        bytes[change_of_row(&far.whole, &far.leaves, change)] ^= 8;
    }
    std::fs::write(far.home.folder().join(FILE), &bytes).expect("the file is written");
    let store = opened(&far.home).expect("the store opens");
    let mut rows = seek::At::new(&store.connection, EVENT_AT).expect("it stands");
    steps::taken();
    let found = rows.rows(&[200, 1_800], |row| row.get::<_, i64>(0));
    let found = found.expect("they read");
    assert!(
        found.iter().all(|row| matches!(row, Ok(Found::Lost))),
        "{found:?}"
    );
    let taken = steps::taken();
    assert!(taken < i64::from(FAR_ROWS), "{taken}");
}

/// A read goes on after a change at which no event stands any more, as a later one replaced it. The row before that
/// place lost its change and states a later one, from which on the read would pass every row between the two.
#[test]
fn a_read_from_a_free_change_begins_behind_no_later_one() {
    let mut texts = texts();
    texts.truncate(120);
    let mut hurt = Hurt::new("damaged-free", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let root = root_of(&hurt.store, "events");
    let file = hurt.home.folder().join(FILE);
    hurt.store.close().expect("the store closes");
    // The first change of a page whose event comes again, so that the row before it is the last of another page.
    let bytes = std::fs::read(&file).expect("the file reads");
    let size = page_size(&bytes);
    let firsts = leaves(&bytes, root).into_iter().map(|page| {
        let cell = cells(page_of(&bytes, page), 8)[0];
        let at = read_number(&bytes, (page - 1) * size + cell).1;
        read_number(&bytes, at).0
    });
    let mut seen = 0;
    for free in firsts.filter(|first| (3..56).contains(first)) {
        let free_change = i64::try_from(free).expect("it is small");
        let home = Home::new("damaged-free-one").expect("a home of the kit");
        let file = home.folder().join(FILE);
        std::fs::write(&file, &bytes).expect("the file is written");
        let mut store = opened(&home).expect("the store opens");
        let text = &texts[usize::try_from(free).expect("it is small") - 1];
        for with in ["", "zz"] {
            let text = text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
            store.append(vec![text]).expect("the text is taken");
        }
        let after = |store: &SqliteStore| {
            let mut changes = Vec::new();
            let stood = seek::after(&store.connection, seek::CHANGES, free_change, -1, |row| {
                changes.push(row.get::<_, i64>(0)?);
                Ok(true)
            });
            (stood.expect("they read"), changes)
        };
        let (stood, whole) = after(&store);
        assert!(stood && whole[0] == free_change + 1, "{free}: {whole:?}");
        store.close().expect("the store closes");
        let mut other = std::fs::read(&file).expect("the file reads");
        let at = change_of_row(&other, &leaves(&other, root), free - 1);
        other[at] ^= 64;
        std::fs::write(&file, &other).expect("the file is written");
        let store = opened(&home).expect("the store opens");
        assert!(!after(&store).0, "{free}");
        store.close().expect("the store closes");
        seen += 1;
    }
    assert!(seen > 2, "{seen} pages begin with such a change");
}

/// A row that lost its change stands behind later ones, and is the last of a page of a read. Its text does not read, or
/// nothing in the row says any more where it stood. The row behind it says that this one is astray, so no event is
/// passed.
#[test]
fn a_page_that_ends_with_a_row_astray_passes_no_event() {
    let small = Small::new("damaged-last");
    let whole = small.whole[0].given.as_ref().expect("the whole file reads");
    let changes = |events: &[Stored]| -> Vec<NonZeroU64> {
        events.iter().map(|event| event.position.change()).collect()
    };
    for change in (2..56).filter(|change| ![21, 51].contains(change)) {
        let at = change_of_row(&small.bytes, &small.leaves, change);
        let begin =
            &small.texts[usize::try_from(change).expect("it is small") - 1].as_bytes()[..32];
        let mut text = small.bytes[at..].windows(begin.len());
        let text = at + (text.position(|bytes| bytes == begin)).expect("the row holds its text");
        // The head of the row: its length, and what each column is, with the change, the id and the first change first.
        let head = end_of_number(&small.bytes, at) + 1;
        let last = head + usize::from(small.bytes[head]) - 1;
        assert_eq!(small.bytes[head + 2..head + 4], [44, 1], "{change}");
        // The first letter of the text is none that JSON begins with, or the id is a text now, and the first change and
        // the text are bytes.
        let no_json = vec![(text, b'x')];
        let says_nothing = vec![
            (head + 2, 45),
            (head + 3, 14),
            (last, small.bytes[last] ^ 1),
        ];
        for (other, is_told) in [(no_json, true), (says_nothing, false)] {
            let what = format!("the change {change}, told {is_told}");
            let mut bytes = small.bytes.clone();
            bytes[at] ^= 64;
            for (at, byte) in other {
                bytes[at] = byte;
            }
            std::fs::write(small.file(), bytes).expect("the file is written");
            let store = opened(&small.home).unwrap_or_else(|error| panic!("{what}: {error}"));
            // A search for the later change may find the row that says nothing, and the event there counts too then.
            let most_lost = [change, change + 64];
            let most_lost = &most_lost[..if is_told { 1 } else { 2 }];
            for most in [1, 2, 7] {
                let events = read_on(|at| store.reader().read(&Scope::All, at, limit(most)));
                let events = events.unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!(changes(&events), changes(whole), "{what}");
                let lost = events.iter().zip(whole);
                let lost = lost.filter(|(now, whole)| now.text.get() != whole.text.get());
                let lost: Vec<u64> = lost.map(|(now, _)| now.position.change().get()).collect();
                assert!(
                    lost[0] == change && most_lost.starts_with(&lost),
                    "{what}, in pages of {most}: {lost:?}"
                );
            }
            // The opening by another build takes its pages so too.
            let (mut held, mut after) = (Vec::new(), 0);
            while let Some(last) = {
                let page = reread::held(&store.connection, store.id, after, 1);
                let page = page.unwrap_or_else(|error| panic!("{what}: {error}"));
                page.last().map(|held| held.change)
            } {
                held.extend(u64::try_from(last).ok().and_then(NonZeroU64::new));
                after = last;
            }
            assert_eq!(held, changes(whole), "{what}");
            let counted = store.damaged_rows().unknown();
            assert!(
                (1..=number(most_lost.len())).contains(&counted),
                "{what}: {counted}"
            );
            store.close().expect("the store closes");
            assert!(
                (1..=number(most_lost.len())).contains(&small.named(&what)),
                "{what}"
            );
        }
    }
}

/// An event that came again holds its change once, as its first change is that of the event before it. Where its check or
/// the one before it is another one, the index of the ids says that the row stands at its change: it is read, none
/// counts, and the check of the file names the check alone.
#[test]
fn a_changed_check_takes_no_event_that_came_again() {
    let small = Small::new("damaged-again");
    let mut hurt = 0;
    for before in [0, 1] {
        for nth in [0, 1] {
            std::fs::write(small.file(), &small.bytes).expect("the file is written");
            let store = opened(&small.home).expect("the store opens");
            let sql =
                "SELECT change FROM events WHERE first < change ORDER BY change LIMIT 1 OFFSET ?1";
            let change: i64 = (store.connection)
                .query_row(sql, [nth], |row| row.get(0))
                .expect("two events came again");
            let sql = r#"UPDATE changes SET "check" = ("check" + 1) % 1000 WHERE change = ?1"#;
            let made = store.connection.execute(sql, [change - before]);
            assert_eq!(made.expect("the check is another one"), 1);
            let what = format!("the change {change}, the check {before} before it");
            assert_eq!(small.held(&store, &what), (0, Vec::new()), "{what}");
            assert_eq!(small.held_ids(&store, &what), [], "{what}");
            assert_eq!(store.damaged_rows().unknown(), 0, "{what}");
            store.close().expect("the store closes");
            assert_eq!(small.named(&what), 0, "{what}");
            let found = backup::check(&small.file(), Depth::Full).expect("it is checked");
            let says = format!("the check of the change {change} is not");
            assert!(
                found.problems.iter().any(|said| said.starts_with(&says)),
                "{what}: {:?}",
                found.problems
            );
            hurt += 1;
        }
    }
    assert_eq!(hurt, 4);
}

/// What came again and what left a run is found by the id of a row and the first change of that id. Where SQLite refuses a
/// page of the index of the ids, or a part of the page is lost, the row says the two alone, and where the row holds another first change,
/// `moved` says so: each read by a kind, a run and a session gives what it gives of the whole store, once
/// a read of the whole log looked at the rows and without one.
#[test]
fn what_came_again_is_found_without_the_index_of_the_ids_and_by_no_wrong_first_change() {
    let small = Small::new("damaged-names");
    let changes = |way: &Way| -> Vec<NonZeroU64> {
        let events = way.given.as_ref().unwrap_or_else(|said| panic!("{said}"));
        events.iter().map(|event| event.position.change()).collect()
    };
    let holds = |store: &SqliteStore, what: &str| {
        // The last way asks for each event by its id.
        let (whole, now) = (&small.whole[..], small.asked.ways(store));
        for (whole, now) in whole.iter().zip(&now[..now.len() - 1]) {
            let what = format!("{what}, {}", whole.name);
            assert_eq!(now.left, whole.left, "{what}");
            assert_eq!(changes(now), changes(whole), "{what}");
        }
    };
    let (size, mut pages) = (page_size(&small.bytes), 0);
    for (page, bytes) in (1..).zip(small.bytes.chunks(size)) {
        let is_of_ids = small.asked.ids.iter().filter(|id| {
            let mut parts = bytes.windows(16);
            bytes[0] == 10 && parts.any(|part| part == id.as_bytes())
        });
        // No other index names many of the ids in one page: an event is the only one that states its own.
        if is_of_ids.count() < 10 {
            continue;
        }
        pages += 1;
        for (sector, reads_first) in (0..=size / SECTOR).flat_map(|n| [(n, false), (n, true)]) {
            let (at, zeros) = match sector.checked_sub(1) {
                None => (0, size),
                Some(sector) => (sector * SECTOR, SECTOR),
            };
            let Some(store) = small.hurt((page - 1) * size + at, zeros) else {
                continue;
            };
            let what = format!("the page {page} from {at} on, {zeros} bytes, {reads_first}");
            let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
            if reads_first {
                let ahead = store.log_ahead();
                read_on(|at| ahead.read(&Scope::All, at, limit(50))).expect("the log reads");
            }
            holds(&store, &what);
            store.close().expect("the store closes");
        }
    }
    assert!(pages > 0, "{pages} pages of the index of the ids");
    for reads_first in [false, true] {
        std::fs::write(small.file(), &small.bytes).expect("the file is written");
        let store = opened(&small.home).expect("the store opens");
        let sql = "UPDATE events SET first = first + 60 WHERE first < change";
        let made = store.connection.execute(sql, []);
        assert_eq!(made.expect("the first change is another one"), 2);
        if reads_first {
            let ahead = store.log_ahead();
            read_on(|at| ahead.read(&Scope::All, at, limit(50))).expect("the log reads");
        }
        holds(&store, "another first change");
        store.close().expect("the store closes");
    }
}

/// How many events the two runs of the next test hold.
const TURNS: u64 = 48;

/// Two runs whose events come by turns, without a session. A row that lost its change states that of a row of the other
/// run, and a search for that one may find it: each run still has its own events, the opening by another build holds each
/// row at its own change, and an append finds the event of its id. Where two rows took the change of each other, both
/// are lost, and neither says a thing of the other one.
#[test]
fn a_row_that_states_the_change_of_another_run_is_none_of_it() {
    let run = |n: u64| format!("00000000-0000-7000-8001-{:012x}", n % 2);
    let text = |n: u64| {
        format!(
            r#"{{"id":"00000000-0000-7000-8000-{n:012x}","kind":"zz.made","version":1,"run":"{}"}}"#,
            run(n)
        )
    };
    let texts: Vec<String> = (1..=TURNS).map(text).collect();
    let mut hurt = Hurt::new("damaged-turns", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let root = root_of(&hurt.store, "events");
    let Hurt { store, home, .. } = hurt;
    let file = home.folder().join(FILE);
    store.close().expect("the store closes");
    let bytes = std::fs::read(&file).expect("the file reads");
    let leaves = leaves(&bytes, root);
    let at = |change| change_of_row(&bytes, &leaves, change);
    let runs = [0, 1].map(|n| Scope::Run(run(n).parse().expect("an id of a run")));
    let ids = |store: &SqliteStore| {
        let ids = |scope| store.reader().ids_of(scope, u64::MAX, limit(100));
        [&Scope::All, &runs[0], &runs[1]].map(|scope| ids(scope).expect("the ids read"))
    };
    let events = |store: &SqliteStore| {
        let events = |scope| read_on(|at| store.reader().read(scope, at, limit(7)));
        [&Scope::All, &runs[0], &runs[1]].map(|scope| events(scope).expect("the events read"))
    };
    let store = opened(&home).expect("the store opens");
    let (whole, whole_ids) = (events(&store), ids(&store));
    store.close().expect("the store closes");
    assert_eq!(whole.each_ref().map(Vec::len), [48, 24, 24]);
    let alone = (1..=TURNS).flat_map(|change| {
        let others = (0..6).map(move |bit| change ^ (1 << bit));
        let others = others.filter(|other| (1..=TURNS).contains(other));
        others.map(move |other| vec![(change, other)])
    });
    let both = (2..TURNS).step_by(2);
    let both = both.map(|change| vec![(change, change + 1), (change + 1, change)]);
    let alone = alone.flat_map(|hurt| [(hurt.clone(), false), (hurt, true)]);
    for (hurt, no_json) in alone.chain(both.map(|hurt| (hurt, false))) {
        let what = format!("{hurt:?}, no JSON {no_json}");
        let mut other = bytes.clone();
        if no_json {
            let row = at(hurt[0].0);
            let mut text = bytes[row..].windows(6);
            let text = text.position(|bytes| bytes == br#"{"id":"#);
            other[row + text.expect("the row holds its text")] = b'x';
        }
        for (change, states) in &hurt {
            other[at(*change)] = u8::try_from(*states).expect("a small change");
        }
        std::fs::write(&file, other).expect("the file is written");
        let mut store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
        let is_lost = |change: u64| hurt.iter().any(|(lost, _)| *lost == change);
        for (now, whole) in events(&store).iter().zip(&whole) {
            assert_eq!(now.len(), whole.len(), "{what}");
            for (now, whole) in now.iter().zip(whole) {
                assert_eq!(now.position.change(), whole.position.change(), "{what}");
                let (says, said) = (&now.stated, &whole.stated);
                assert_eq!((says.id, says.run), (said.id, said.run), "{what}");
                let is_other = now.text.get() != whole.text.get();
                assert_eq!(is_other, is_lost(now.position.change().get()), "{what}");
            }
        }
        assert_eq!(ids(&store), whole_ids, "{what}");
        assert_eq!(store.damaged_rows().unknown(), number(hurt.len()), "{what}");
        let held = reread::held(&store.connection, store.id, 0, 100);
        let held = held.unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(held.len(), texts.len(), "{what}");
        for ((held, text), change) in held.iter().zip(&texts).zip(1..) {
            assert_eq!(u64::try_from(held.change), Ok(change), "{what}");
            let is_it = held.text.as_ref() == Ok(text);
            assert_eq!(is_it, !is_lost(change), "{what}: {:?}", held.text);
        }
        let made = store.append(texts.clone()).expect("the texts are taken");
        for (made, change) in made.iter().zip(1..) {
            let is_same = matches!(made, Appended::Kept { differs: false });
            assert!(is_same || is_lost(change), "{what}: {made:?} at {change}");
        }
        store.close().expect("the store closes");
        let found = backup::check(&file, Depth::Full).expect("the file is checked");
        assert_eq!(
            found.damaged.len(),
            hurt.len(),
            "{what}: {:?}",
            found.damaged
        );
    }
}

/// SQLite refuses a page in a part of the table that a search misses. No walk goes past the page, so the rows of that
/// part from the page on are one problem together, and the walk to the page is made once and not for each of them.
#[test]
fn a_refused_page_in_a_part_that_a_search_misses_is_walked_to_once() {
    let far = Far::new("damaged-page-astray");
    let size = page_size(&far.whole);
    // The rows behind the change that the first page names are searched for on the right side again.
    for (bit, change) in [(4, far.named - 200), (8, far.named + 300)] {
        let mut bytes = far.whole.clone();
        bytes[far.over] ^= bit;
        let last = far.named.max(read_number(&bytes, far.over).0);
        let page = (change_of_row(&bytes, &far.leaves, change)) / size;
        let first = (1..=change)
            .rev()
            .take_while(|change| change_of_row(&bytes, &far.leaves, *change) / size == page)
            .last();
        let first = first.expect("the page holds the change");
        bytes[page * size..][..SECTOR].fill(0);
        let file = far.home.folder().join(FILE);
        std::fs::write(&file, &bytes).expect("the file is written");
        steps::taken();
        let found = backup::check(&file, Depth::Full).expect("the file is checked");
        let taken = steps::taken();
        let says = format!(
            "SQLite reads no page of the table events that holds {} rows of the log, the first of them of the change {first}",
            last - first + 1
        );
        assert!(
            found.problems.contains(&says),
            "{says}: {:?}",
            found.problems
        );
        assert_eq!(found.damaged, []);
        assert!(taken < 120 * i64::from(FAR_ROWS), "{taken}");
    }
}

/// A log whose table has two levels of pages over its leaves, of which one bit of the change that the first page names
/// is another one, or of the row that is the last before it. The search misses a large part of the log then. Each read
/// gives every event, also a start in the middle and one of the daemon, and so do the copy and the check, which pass the
/// rows once for them all: they take some steps of SQLite for each row of the log.
#[test]
fn what_a_search_misses_is_passed_once_for_all_of_it() {
    let Far {
        home,
        texts,
        whole,
        leaves,
        over,
        named,
        ..
    } = Far::new("damaged-far");
    let (file, rows) = (home.folder().join(FILE), FAR_ROWS);
    let row = change_of_row(&whole, &leaves, named);
    let bound = 120 * i64::from(rows);
    // Rows on both sides of that change, each of which loses a part of its own: SQLite refuses it.
    let torn: Vec<usize> = [named - 200, named - 90, named - 89, named + 90, named + 200]
        .iter()
        .map(|change| end_of_number(&whole, change_of_row(&whole, &leaves, *change)) + 1)
        .collect();
    // The bits of 512 and of 1,024: the one is a later change than the one that stood there, the other an earlier.
    let mut later = BTreeSet::new();
    for (at, bit, torn, lost) in [
        (over, 4, &torn[..0], 0),
        (over, 8, &torn[..0], 0),
        (over, 4, &torn[..], 5),
        (over, 8, &torn[..], 5),
        (row, 4, &torn[..0], 1),
        (row, 8, &torn[..], 6),
    ] {
        let what = format!(
            "the change {named} at {at} with the bit {bit}, {} torn",
            torn.len()
        );
        let mut bytes = whole.clone();
        assert_eq!(end_of_number(&bytes, at), at + 1, "a change of two bytes");
        bytes[at] ^= bit;
        later.insert(read_number(&bytes, at).0 > named);
        for head in torn {
            bytes[*head] = 0x7F;
        }
        std::fs::write(&file, &bytes).expect("the file is written");
        steps::taken();
        let found = backup::check(&file, Depth::Full).expect("the file is checked");
        let taken = steps::taken();
        assert_eq!(number(found.damaged.len()), lost, "{what}");
        // The first page leads no walk from the first row on astray, and nothing is searched for then.
        assert_eq!(taken > i64::from(rows), lost > 0, "{what}: {taken}");
        assert!(taken < bound, "{what}: {taken}");
        // SQLite makes no copy of a table that holds a row which it refuses.
        if torn.is_empty() {
            let copied = home.folder().join(format!("{at}-{bit}.db"));
            let copied = backup::backup(&file, &copied).expect("the file is copied");
            let taken = steps::taken();
            assert_eq!((number(copied.unread), copied.lacks), (lost, 0), "{what}");
            assert!(taken < 3 * bound, "{what}: {taken}");
        }
        let mut store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
        let (reader, ahead) = (store.reader(), store.log_ahead());
        for reader in [&reader as &dyn Reader, &ahead] {
            let events = read_on(|at| reader.read(&Scope::All, at, limit(300)));
            let events = events.unwrap_or_else(|error| panic!("{what}: {error}"));
            let changes = events.iter().map(|event| event.position.change().get());
            assert!(changes.eq(1..=u64::from(rows)), "{what}");
            let given = events.iter().zip(&texts);
            let given = given.filter(|(event, text)| event.text.get() != text.as_str());
            assert_eq!(number(given.count()), lost, "{what}");
        }
        drop(ahead);
        assert_eq!(store.damaged_rows().unknown(), lost, "{what}");
        // The rows of a session are read by their changes, and those that a search misses in one walk.
        let session = "00000000-0000-7000-9000-000000000001".parse();
        let session = Scope::Session(session.expect("an id of a session"));
        steps::taken();
        let page = reader.read(&session, None, limit(usize::from(rows)));
        let page = page.unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(page.entries.len(), texts.len(), "{what}");
        let taken = steps::taken();
        assert!(taken < 2 * bound, "{what}: {taken}");
        let ids = reader
            .ids_of(&Scope::All, u64::MAX, limit(300))
            .expect("the ids read");
        assert_eq!(ids.len(), texts.len(), "{what}");
        let made = store.append(texts.clone()).expect("the texts are taken");
        let is_kept = |made: &Appended| matches!(made, Appended::Kept { .. });
        assert!(made.iter().all(is_kept), "{what}");
        store.close().expect("the store closes");
    }
    assert_eq!(
        later.len(),
        2,
        "one change is a later one now, and one an earlier"
    );
}

/// The check of the file names each row that a lost sector took, by its change and its id.
#[test]
fn the_check_of_a_file_names_the_row_of_a_lost_head() {
    let small = Small::new("damaged-named");
    let (page, cell) = small.cell(64);
    let store = small.hurt((page - 1) * page_size(&small.bytes) + cell, 100);
    let store = store
        .expect("the zeros change it")
        .expect("the store opens");
    let ahead = store.log_ahead();
    read_on(|at| ahead.read(&Scope::All, at, limit(50))).expect("it reads");
    drop(ahead);
    let rows = store.damaged_rows().rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].why, NotRead::Lost);
    store.close().expect("the store closes");
    let found = backup::check(&small.file(), Depth::Full).expect("the file is checked");
    assert_eq!(found.damaged, rows, "{:?}", found.problems);
    assert!(found.problems.contains(&rows[0].to_string()));
}
