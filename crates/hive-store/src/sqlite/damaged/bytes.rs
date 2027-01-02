//! Damage that a disk does, made in the bytes of the file: each sector of a small store lost, one at a
//! time, and zeros over the start of each row of a page. Whatever is lost, each way to read gives every
//! event at its place, those that the damage hit as damaged rows, or it says what it cannot read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hive_core::event::KindName;
use hive_core::id::{RunId, SessionId};
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::tests::{Hurt, again, by_a_word, id_at, index_loses, limit, opened, read_on, texts};
use super::*;
use crate::contract::{
    Appended, Entry, KindOrFamily, Page, Part, ReadError, Reader, Scope, Store as _, Writer as _,
};
use crate::sqlite::append;
use crate::sqlite::backup::{self, Depth};
use crate::sqlite::indexes::{Accepted, Index};
use crate::sqlite::read::EVENT_AT;
use crate::sqlite::seek::steps;
use crate::sqlite::{FILE, OpenError, SqliteStore, reread};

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
    /// The first page of the table of the events.
    root: usize,
    /// The leaves of the table of the events, by the number of the page.
    leaves: BTreeSet<usize>,
    /// The page of each index of the events that is held against the log. Each has one alone.
    indexes: BTreeMap<Index, usize>,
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
    /// Where it finds its events.
    by: By,
    given: Result<Vec<Stored>, String>,
    /// The ids that it says left what it reads, each with the change.
    left: Vec<(Uuid, NonZeroU64)>,
}

/// Where a way to read finds the events that it gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum By {
    /// In the table, where each stands at its change.
    Table,
    /// By the index of the kinds, once a reader held it against the log.
    Kinds,
    /// By the index of the runs or of the sessions, once a reader held it against the log.
    Scopes,
    /// By another index.
    Index,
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
        let way = |name: &str, by, given: Result<_, _>| Way {
            name: name.to_owned(),
            by,
            given,
            left: Vec::new(),
        };
        let pages = |reader: &dyn Reader, scope: Scope, size| {
            read_on(|at| reader.read(&scope, at, limit(size)))
        };
        let mut ways = vec![
            way("in pages of 3", By::Table, pages(&reader, Scope::All, 3)),
            way("in one page", By::Table, pages(&reader, Scope::All, 1_000)),
            way("ahead", By::Table, pages(&ahead, Scope::All, 5)),
        ];
        for kind in &self.kinds {
            let kinds = [KindOrFamily::Kind(kind.clone())];
            let of_kind = read_on(|at| reader.of_kind(kind, at, limit(2)));
            let of_kinds = read_on(|at| reader.of_kinds(&kinds, at, limit(3)));
            // Beside those of the kind it gives the ids that came again under another one, by an index of its own.
            let alone = of_kinds.clone().map(|events| {
                let of = events.into_iter();
                of.filter(|event| event.stated.kind.as_ref() == Some(kind))
                    .collect()
            });
            ways.push(way("a kind", By::Kinds, of_kind));
            ways.push(way("those of some kinds", By::Kinds, alone));
            ways.push(way("some kinds", By::Index, of_kinds));
        }
        for run in &self.runs {
            ways.push(way(
                "a run",
                By::Scopes,
                pages(&reader, Scope::Run(*run), 4),
            ));
        }
        for session in &self.sessions {
            let given = pages(&reader, Scope::Session(*session), 4);
            ways.push(way("a session", By::Scopes, given));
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
                ..way("a scope from the middle on", By::Scopes, given)
            });
        }
        let ids = self.ids.iter().filter_map(|id| reader.get(*id).transpose());
        let ids: Result<_, _> = ids.collect();
        let ids = ids.map_err(|error: StoreError| error.to_string());
        ways.push(way("the ids", By::Index, ids));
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
        let root = |name: &str| root_of(&hurt.store, name);
        let indexes = [
            (Index::Kinds, root("events_of_kind")),
            (Index::Ids, root("sqlite_autoindex_events_1")),
            (Index::Runs, root("events_of_run")),
            (Index::Sessions, root("events_of_session")),
        ];
        let root = root("events");
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let bytes = std::fs::read(home.folder().join(FILE)).expect("the file reads");
        let leaves = leaves(&bytes, root);
        assert!(leaves.len() > 8, "{leaves:?}");
        assert!(
            indexes
                .iter()
                .all(|(_, page)| page_of(&bytes, *page)[0] == 10)
        );
        Self {
            home,
            bytes,
            texts,
            asked,
            whole,
            whole_ids,
            root,
            leaves,
            indexes: indexes.into_iter().collect(),
        }
    }

    /// The same store, whose index of the kinds lost the entries of some changes.
    fn without_entries(self, changes: &[usize]) -> Self {
        std::fs::write(self.file(), &self.bytes).expect("the file is written");
        let store = opened(&self.home).expect("the store opens");
        index_loses(&store.connection, changes);
        store.close().expect("the store closes");
        let bytes = std::fs::read(self.file()).expect("the file reads");
        Self { bytes, ..self }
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
                    wrong.push(Wrong::Said(now.by, said));
                    continue;
                }
            };
            let changes = |events: &[Stored]| -> Vec<NonZeroU64> {
                events.iter().map(|event| event.position.change()).collect()
            };
            if changes(events) != changes(&given) {
                wrong.push(Wrong::Others(now.by));
                continue;
            }
            if now.left != whole.left {
                // The index of the events that came again says so, which nothing holds against the log.
                wrong.push(Wrong::Others(By::Index));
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
            if now.by == By::Table {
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
            let by = if n > 0 { By::Scopes } else { By::Table };
            match now {
                Err(said) => {
                    let names = said.contains(FILE) || said.contains("no store makes");
                    assert!(names, "{what}, the ids {n}: {said}");
                    wrong.push(Wrong::Said(by, said));
                }
                Ok(now) if whole.as_ref() != Ok(&now) => wrong.push(Wrong::Others(by)),
                Ok(_) => {}
            }
        }
        wrong
    }
}

/// What is wrong with a way to read, and where it finds its events.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Wrong {
    /// It says that it cannot read, and why.
    Said(By, String),
    /// It gives other events, and says nothing.
    Others(By),
}

/// The first page of a table or an index.
pub(in crate::sqlite) fn root_of(store: &SqliteStore, name: &str) -> usize {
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
pub(in crate::sqlite) fn leaves(bytes: &[u8], root: usize) -> BTreeSet<usize> {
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
/// go by the index may give fewer events. The index of the kinds is held against the log by the reader that
/// took all of it, so a read by a kind gives every event of it from then on.
#[test]
fn a_lost_sector_takes_no_event_in_silence() {
    let small = Small::new("damaged-sectors");
    let (mut refused, mut said, mut rows, mut hidden) = (0, 0, 0, 0);
    let (mut copies, mut of_kinds) = (0, 0);
    for at in (0..small.bytes.len()).step_by(SECTOR) {
        let what = format!("the sector {}", at / SECTOR);
        let Some(store) = small.hurt(at, SECTOR) else {
            continue;
        };
        let mut store = match store {
            Ok(store) => store,
            Err(error) => {
                let names = error.contains(FILE) && error.contains("hive db check");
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
            for whole in [By::Table, By::Kinds, By::Scopes] {
                assert!(!wrong.contains(&Wrong::Others(whole)), "{what}: {whole:?}");
            }
            of_kinds += u32::from(!store.damaged_rows().stands(Index::Kinds));
            hidden += u32::from(wrong.iter().any(|wrong| silent(&wrong)));
            let is_held = small.indexes.values().any(|held| *held == page);
            let counted = store.damaged_rows().unknown() > 0;
            assert!(!is_held || wrong.is_empty() || counted, "{what}: {wrong:?}");
        } else {
            assert_eq!(wrong.iter().find(silent), None, "{what}");
            // A page of the table that SQLite refuses is said of no index.
            assert_eq!(store.damaged_rows().indexes(), [], "{what}");
        }
        said += u32::from(
            wrong
                .iter()
                .any(|wrong| matches!(wrong, Wrong::Said(By::Table, _))),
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
    // Those of the index of what came again, which nothing holds against the log.
    assert!(
        hidden > 0,
        "{hidden} sectors of an index hid events: say so where none does"
    );
    assert!(of_kinds > 3, "{of_kinds} sectors of the index of the kinds");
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
    bytes[(small.indexes[&Index::Ids] - 1) * size..][..SECTOR].fill(0);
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
pub(in crate::sqlite) fn change_of_row(
    bytes: &[u8],
    leaves: &BTreeSet<usize>,
    change: u64,
) -> usize {
    let size = page_size(bytes);
    let cells = leaves.iter().flat_map(|page| {
        let cells = cells(page_of(bytes, *page), 8).into_iter();
        cells.map(move |cell| read_number(bytes, (page - 1) * size + cell).1)
    });
    let mut cells = cells.filter(|at| read_number(bytes, *at).0 == change);
    cells.next().expect("a leaf holds the change")
}

/// SQLite refuses the page that holds the last change, in the table of the events or in that of the checks. Nobody knows at
/// which change the next event can stand, so the store does not open, after a clean stop either. A page before it takes
/// nothing from that: the store opens, and a new event is there after the next opening.
#[test]
fn a_store_in_which_the_last_change_does_not_read_is_refused() {
    let small = Small::new("damaged-last");
    let size = page_size(&small.bytes);
    let page_of_change = |change| change_of_row(&small.bytes, &small.leaves, change) / size;
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let connection = Connection::open(small.file()).expect("the file opens");
    let root = "SELECT rootpage FROM sqlite_schema WHERE name = 'changes'";
    let checks: usize = connection
        .query_row(root, [], |row| row.get::<_, i64>(0))
        .map(|page| usize::try_from(page).expect("a page"))
        .expect("the table stands");
    connection.close().expect("it closes");
    assert_eq!(
        page_of(&small.bytes, checks)[0],
        13,
        "all checks are on one page"
    );
    let zeros = |at: usize| {
        let mut bytes = small.bytes.clone();
        bytes[at * size..][..size].fill(0);
        std::fs::write(small.file(), bytes).expect("the file is written");
        opened(&small.home)
    };
    for (table, at) in [("events", page_of_change(120)), ("changes", checks - 1)] {
        let Err(error) = zeros(at) else {
            panic!("{table}: the store opens");
        };
        assert!(
            matches!(error, OpenError::Damaged { .. }),
            "{table}: {error}"
        );
    }
    let middle = page_of_change(60);
    assert_ne!(middle, page_of_change(120));
    let mut store = zeros(middle).expect("the last change reads");
    let new = "01b8fbd1-2d00-7000-8000-0000000000ff";
    let text = small.texts[0].replace(&id_at(&small.texts, 1).to_string(), new);
    let made = store.append(vec![text]).expect("the event is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
    let store = opened(&small.home).expect("the store opens again");
    let id = new.parse().expect("an id");
    assert!(store.reader().get(id).expect("it reads").is_some());
    store.close().expect("the store closes");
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

/// The index of the kinds lost an entry of each kind, and a row of the table lost its change as well. A read by a
/// kind walks through the table then, which stands in no order, and it gives every event all the same.
#[test]
fn a_lost_change_beside_lost_entries_of_the_index_hides_no_event_of_a_kind() {
    let small = Small::new("damaged-both");
    let of = |way: &Way| -> Vec<usize> {
        let events = way.given.as_ref().expect("the whole file reads").iter();
        let changes = events.map(|event| event.position.change().get());
        changes
            .map(|change| usize::try_from(change).expect("a change"))
            .collect()
    };
    let last = (small.whole.iter())
        .filter(|way| way.by == By::Kinds)
        .filter_map(|way| of(way).last().copied());
    let last: BTreeSet<usize> = last.collect();
    // The row that loses its change keeps its entry, which says its kind.
    assert!([3, 40, 100].iter().all(|change| !last.contains(change)));
    let small = small.without_entries(&last.into_iter().collect::<Vec<_>>());
    for change in [3, 40, 100] {
        let what = format!("the change {change}");
        let (page, cell) = small.cell(change);
        let row = &page_of(&small.bytes, page)[cell..];
        let length = row.iter().take_while(|byte| **byte > 127).count() + 1;
        let at = (page - 1) * page_size(&small.bytes) + cell + length;
        assert_eq!(small.bytes[at], change, "{what}");
        let store = small.hurt(at, 1).expect("a byte changes");
        let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
        let (_, wrong) = small.held(&store, &what);
        for whole in [By::Table, By::Kinds] {
            let says = |wrong: &Wrong| match wrong {
                Wrong::Said(by, _) | Wrong::Others(by) => *by == whole,
            };
            assert!(!wrong.iter().any(says), "{what}: {wrong:?}");
        }
        assert!(!store.damaged_rows().stands(Index::Kinds), "{what}");
        store.close().expect("the store closes");
    }
}

/// An index of the events loses a sector, or one byte of an entry becomes another one, also one that makes no text of
/// a kind. The start says so once it read the log, each read by a kind gives every event, and the writer makes the
/// index anew: then nothing is lost for any way to read, for the import of the same texts and for the check of
/// the file. Where SQLite refuses the page, the index stays as it is, and no text is taken a second time.
#[test]
fn an_index_that_a_disk_hurt_is_made_anew_and_no_text_is_taken_twice() {
    let small = Small::new("damaged-indexes");
    let size = page_size(&small.bytes);
    let mut hurt = Vec::new();
    for (index, page) in &small.indexes {
        let from = (page - 1) * size;
        let sectors = (0..size).step_by(SECTOR);
        hurt.extend(sectors.map(|at| (*index, from + at, vec![0; SECTOR])));
        // Before the name of an entry stand its length and those of its head, of the name and of the change.
        let names = cells(page_of(&small.bytes, *page), 8)
            .into_iter()
            .step_by(7);
        hurt.extend(
            names
                .clone()
                .map(|cell| (*index, from + cell + 7, vec![0xFF])),
        );
        // The change is the last of an entry, whose length is its first byte. It names the row beside its own then.
        hurt.extend(names.map(|cell| {
            let end = from + cell + usize::from(small.bytes[from + cell]);
            (*index, end, vec![small.bytes[end] ^ 1])
        }));
    }
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let store = opened(&small.home).expect("the store opens");
    let unread = store.counts().expect("they read").unread;
    store.close().expect("the store closes");
    let (mut anew, mut stay) = (BTreeMap::<Index, u32>::new(), BTreeMap::<Index, u32>::new());
    let mut by_words = 0;
    for (index, at, bytes) in hurt {
        let what = format!("{index}, {} bytes at {at}", bytes.len());
        let Some(store) = small.with(at, &bytes) else {
            continue;
        };
        let mut store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
        let (damaged, wrong) = small.held(&store, &what);
        assert_eq!(damaged, 0, "{what}");
        let count = store.damaged_rows();
        if count.indexes().is_empty() {
            // Nothing of an entry stood there.
            assert_eq!((wrong, count.unknown()), (Vec::new(), 0), "{what}");
            store.close().expect("the store closes");
            continue;
        }
        assert_eq!(count.indexes(), [index], "{what}");
        assert!(count.unknown() > 0, "{what}");
        // A read of some kinds asks the index of the ids of what came again, and says so where SQLite refuses it.
        let is_of_a_kind = |wrong: &Wrong| match wrong {
            Wrong::Said(By::Kinds, _) => index != Index::Ids || bytes.len() == 1,
            Wrong::Said(by, _) => *by == By::Table && at % size != 0,
            Wrong::Others(by) => *by != By::Index,
        };
        assert!(!wrong.iter().any(is_of_a_kind), "{what}: {wrong:?}");
        // The other three have the table to go by, for the lists of the ids as well.
        let of_ids = small.held_ids(&store, &what);
        let is_whole = wrong.is_empty() && of_ids.is_empty();
        assert!(
            index == Index::Ids || is_whole,
            "{what}: {wrong:?}, {of_ids:?}"
        );
        // A start makes it anew where every entry reads and is one of a row, or was one before the byte changed. A person's
        // word does the rest.
        let is_shut = !count.disagree().is_empty() || !count.rows().is_empty();
        let made = store.makes_indexes_anew(|| {});
        assert_eq!(made.is_err(), is_shut, "{what}: {made:?}");
        by_words += u32::from(is_shut);
        let made = by_a_word(&mut store);
        let refused = made.is_err();
        assert!(!refused || at % size == 0, "{what}: {made:?}");
        *(if refused { &mut stay } else { &mut anew })
            .entry(index)
            .or_default() += 1;
        assert_eq!(count.unknown() > 0, refused, "{what}");
        let marked = store.counts().expect("they read").unread;
        assert!(refused || marked == unread, "{what}: {marked}");
        let (_, wrong) = small.held(&store, &what);
        assert!(refused || wrong.is_empty(), "{what}: {wrong:?}");
        // One text at a time, as SQLite may refuse the page to one and not to the next.
        for text in &small.texts {
            let made = store.append(vec![text.clone()]);
            let is_new = matches!(made.as_deref(), Ok([Appended::New(_)]));
            assert!(!is_new && (refused || made.is_ok()), "{what}: {made:?}");
        }
        assert_eq!(store.counts().expect("they read").held, 120, "{what}");
        store.close().expect("the store closes");
        let found = backup::check(&small.file(), Depth::Full).expect("the file is checked");
        assert_eq!(
            found.problems.is_empty(),
            !refused,
            "{what}: {:?}",
            found.problems
        );
    }
    assert!(by_words > 4, "{by_words} by a word");
    for index in Index::ALL {
        assert!(anew.get(&index) > Some(&10), "{index}: {anew:?}");
        assert_eq!(stay.get(&index), Some(&1), "{index}: {stay:?}");
    }
}

/// One bit of the number of a page changed in the upper page of an index: it leads to a page of the table now, or to one
/// of another tree. The log reads whole all the same. SQLite would free that page with the old index and write the new
/// one over it, so nothing is written: the start after that reads every event as well, and no text is new to it.
#[test]
fn an_index_that_names_a_page_of_another_tree_is_not_made_anew() {
    let mut texts = texts();
    texts.truncate(1_000);
    let mut hurt = Hurt::new("damaged-leads", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let indexes = [
        (Index::Kinds, "events_of_kind"),
        (Index::Ids, "sqlite_autoindex_events_1"),
        (Index::Runs, "events_of_run"),
        (Index::Sessions, "events_of_session"),
    ]
    .map(|(index, name)| (index, root_of(&hurt.store, name)));
    let table = root_of(&hurt.store, "events");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let (size, leaves) = (page_size(&whole), leaves(&whole, table));
    for (index, root) in indexes {
        let page = page_of(&whole, root);
        assert_eq!(page[0], 2, "{index} has a page over others");
        let numbers = cells(page, 12).into_iter().chain([8]);
        let numbers = numbers.map(|cell| (root - 1) * size + cell);
        let bits = numbers.flat_map(|at| (0..12).map(move |bit| (at, at + 3 - bit / 8, bit % 8)));
        let (mut to_the_table, mut elsewhere) = (0, 0);
        for (at, byte, bit) in bits {
            let mut bytes = whole.clone();
            bytes[byte] ^= 1 << bit;
            let number = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
            let leads = usize::try_from(u32::from_be_bytes(number)).expect("a page");
            if leads == 0 || leads > whole.len() / size {
                continue;
            }
            let of_the_table = leaves.contains(&leads);
            let tried = if of_the_table {
                &mut to_the_table
            } else {
                &mut elsewhere
            };
            if *tried == 4 {
                continue;
            }
            *tried += 1;
            let what = format!("{index}, the bit {bit} at {byte} leads to the page {leads}");
            std::fs::write(&file, &bytes).expect("the file is written");
            for start in 0..2 {
                let what = format!("{what}, the start {start}");
                let mut store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
                let ahead = store.log_ahead();
                let events = read_on(|at| ahead.read(&Scope::All, at, limit(200)));
                assert_eq!(events.map(|events| events.len()), Ok(1_000), "{what}");
                drop(ahead);
                let count = store.damaged_rows();
                assert_eq!(count.indexes(), [index], "{what}");
                store.makes_indexes_anew(|| {}).expect_err(&what);
                assert_eq!(count.indexes(), [index], "{what}");
                let why = by_a_word(&mut store).expect_err(&what).to_string();
                assert!(
                    why.contains("would not be whole with it") || !of_the_table,
                    "{what}: {why}"
                );
                assert_eq!(count.indexes(), [index], "{what}");
                if start == 1 {
                    let made = store.append(texts.clone());
                    let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
                    let is_new = |made: &Appended| matches!(made, Appended::New(_));
                    assert!(!made.iter().any(is_new), "{what}");
                }
                store.close().expect("the store closes");
            }
        }
        assert_eq!((to_the_table, elsewhere), (4, 4), "{index}");
    }
}

/// An entry of the index of the ids names another change: the row of another id, or none. An event is read from its own
/// row then, and nobody takes the row that the entry names for damaged, nor for one that the log lost. The entry looks like
/// one of a lost event all the same, so the index is made anew with a person's word alone, and nothing counts after that.
#[test]
fn an_id_whose_entry_names_another_place_is_read_from_its_own_row() {
    let small = Small::new("damaged-elsewhere");
    let from = (small.indexes[&Index::Ids] - 1) * page_size(&small.bytes);
    let entries = cells(page_of(&small.bytes, small.indexes[&Index::Ids]), 8);
    // The change is the last of an entry, whose length is its first byte. That of the change 1 is in its head.
    let ends: Vec<usize> = entries
        .into_iter()
        .filter(|cell| small.bytes[from + cell + 3] == 1)
        .map(|cell| from + cell + usize::from(small.bytes[from + cell]))
        .collect();
    // What an append of the same texts says of the whole file: two of them came before another text of their ids.
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let mut whole = opened(&small.home).expect("the store opens");
    let same = whole
        .append(small.texts.clone())
        .expect("the texts are known");
    whole.close().expect("the store closes");
    let (mut of_a_row, mut of_none) = (0, 0);
    for &at in &ends {
        let what = format!("the change {} at {at}", small.bytes[at]);
        let store = small.with(at, &[small.bytes[at] ^ 1]).expect("it changes");
        let mut store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
        let reader = store.reader();
        for id in &small.asked.ids {
            let event = reader.get(*id).expect("the ids read").expect("it is held");
            assert_eq!(event.event.id(), *id, "{what}");
            assert!(
                !event.text.get().starts_with(r#"{"row_damaged":"#),
                "{what}"
            );
        }
        drop(reader);
        let count = store.damaged_rows();
        assert_eq!(
            (count.rows(), count.indexes()),
            (vec![], vec![Index::Ids]),
            "{what}"
        );
        // The row at which the entry points is none that anybody takes for damaged, once the log was read as well.
        let ahead = store.log_ahead();
        let whole = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
        assert_eq!(whole.map(|events| events.len()), Ok(120), "{what}");
        drop(ahead);
        let next = NonZeroU64::new(u64::from(small.bytes[at] ^ 1)).expect("no change 0");
        let is_held = small.whole[0].given.as_ref().expect("it reads").iter();
        match is_held
            .map(|event| event.position.change())
            .any(|change| change == next)
        {
            true => of_a_row += 1,
            false => of_none += 1,
        }
        let made = store
            .append(small.texts.clone())
            .expect("the texts are known");
        assert_eq!(made, same, "{what}");
        let why = store.makes_indexes_anew(|| {}).expect_err(&what);
        let says = "the index of the ids holds an entry that no event of the log has";
        assert!(why.to_string().contains(says), "{what}: {why}");
        assert_eq!(count.rows(), vec![], "{what}");
        let accepted = Accepted {
            events: BTreeSet::new(),
            indexes: count.disagree().into_iter().collect(),
        };
        store
            .makes_accepted_anew(&accepted, || {})
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!((count.unknown(), count.rows()), (0, vec![]), "{what}");
        store.close().expect("the store closes");
    }
    assert!(of_a_row > 50 && of_none > 0, "{of_a_row}, {of_none}");
    // An append that comes before every read keeps the text out of that row, and writes none a second time.
    for at in ends {
        let store = small.with(at, &[small.bytes[at] ^ 1]).expect("it changes");
        let mut store = store.expect("the store opens");
        let made = store.append(small.texts.clone());
        let made = made.expect("the texts are known");
        let is_kept = |made: &Appended| matches!(made, Appended::Kept { .. });
        assert!(made.iter().all(is_kept), "at {at}: {made:?}");
        assert_eq!(store.counts().expect("they read").held, 120, "at {at}");
        store.close().expect("the store closes");
    }
}

/// No index is made anew while a row does not read, as it may be all that still names the event of the row. The ids that
/// the index of the ids does not give are found then: an event of one is read by it, no text of one is taken a second
/// time, and one that differs is kept in the record of the difference.
#[test]
fn an_id_that_its_index_lost_is_known_also_where_the_index_is_not_made_anew() {
    let small = Small::new("damaged-hidden");
    let page = (small.indexes[&Index::Ids] - 1) * page_size(&small.bytes);
    let lost = page + page_size(&small.bytes) - SECTOR;
    let mut store = (small.hurt(lost, SECTOR).expect("they change it")).expect("the store opens");
    let id = |id: &Uuid| store.reader().get(*id).expect("the ids read").is_none();
    let hidden: Vec<Uuid> = small.asked.ids.iter().copied().filter(id).collect();
    assert!(hidden.len() > 10, "{hidden:?}");
    let not_hidden = small.asked.ids.iter().position(|id| !hidden.contains(id));
    let not_hidden = i64::try_from(not_hidden.expect("one is there") + 1).expect("a small change");
    (store.connection)
        .execute(
            "UPDATE events SET text = 'no event' WHERE change = ?1",
            [not_hidden],
        )
        .expect("a row is damaged");
    let read = |store: &SqliteStore| {
        let ahead = store.log_ahead();
        read_on(|at| ahead.read(&Scope::All, at, limit(50)))
            .expect("it reads")
            .len()
    };
    assert_eq!(read(&store), 120);
    let count = store.damaged_rows();
    assert_eq!(count.indexes(), [Index::Ids]);
    let lacks = count.unknown() - 1;
    let why = store
        .makes_indexes_anew(|| {})
        .expect_err("a row does not read");
    assert!(why.to_string().contains("is damaged"), "{why}");
    assert_eq!(
        (count.indexes(), count.unknown()),
        (vec![Index::Ids], lacks + 1)
    );
    for id in &small.asked.ids {
        let event = store.reader().get(*id).expect("the ids read");
        assert_eq!(event.map(|event| event.event.id()), Some(*id));
    }
    let made = store
        .append(small.texts.clone())
        .expect("the texts are known");
    assert!(
        made.iter()
            .all(|made| matches!(made, Appended::Kept { .. })),
        "{made:?}"
    );
    // Another text of such an id: SQLite would find no entry to remove, so nothing takes the place of the row.
    let known = |text: &&String| {
        let text: Value = serde_json::from_str(text).expect("a text is JSON");
        hidden.contains(&serde_json::from_value(text["id"].clone()).expect("an id"))
    };
    let text = small.texts.iter().find(known).expect("one of them");
    for with in ["", "zz"] {
        let other = text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
        let made = store.append(vec![other]).expect("the text is kept out");
        assert!(
            matches!(made[..], [Appended::Kept { differs: true }]),
            "{made:?}"
        );
    }
    assert_eq!(read(&store), 120);
    store.close().expect("the store closes");
}

/// The last letter of a kind in the index of the kinds is none of UTF-8 any more. A read of its
/// family meets the entry before anybody held the index against the log: it is that of no event,
/// and the read does not fail. Where the entry was the last one of its kind, the others stand in their order all the same, and the
/// read gives each other event of the family, those of the kinds behind it among them. Once the whole log was read, it gives
/// each event of the family.
#[test]
fn an_entry_of_a_kind_that_is_no_text_ends_no_read_of_its_family() {
    let small = Small::new("damaged-letter");
    let page = small.indexes[&Index::Kinds];
    let from = (page - 1) * page_size(&small.bytes);
    let (mut hurt, mut goes_on) = (0, 0);
    // Before the name stand the length of the entry and those of its head, of the name and of
    // the change.
    let length = |cell: usize| usize::from(small.bytes[from + cell + 2] - 13) / 2;
    let name = |cell: usize| &small.bytes[from + cell + 4..][..length(cell)];
    let family_of = |cell: usize| name(cell).split(|byte| *byte == b'.').next();
    let cells = cells(page_of(&small.bytes, page), 8);
    for (n, cell) in cells.iter().copied().enumerate() {
        let next = cells.get(n + 1).copied();
        let is_last = next.is_none_or(|next| name(next) != name(cell));
        if !is_last && n % 9 != 0 {
            continue;
        }
        goes_on +=
            u32::from(is_last && next.is_some_and(|next| family_of(next) == family_of(cell)));
        let last = from + cell + 3 + length(cell);
        let what = format!("the entry at {cell}");
        let store = small.with(last, &[0xFF]).expect("it changes");
        let store = store.unwrap_or_else(|error| panic!("{what}: {error}"));
        let reader = store.reader();
        let whole = small.whole[0].given.as_ref().expect("the whole file reads");
        for is_held in [false, true] {
            if is_held {
                let ahead = store.log_ahead();
                let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
                assert_eq!(events.map(|events| events.len()), Ok(120), "{what}");
            }
            for kind in &small.asked.kinds {
                let family = kind.as_str().split('.').next().expect("a family");
                let is_of_it = |event: &&Stored| {
                    let kind = event.stated.kind.as_ref();
                    kind.is_some_and(|kind| kind.as_str().split('.').next() == Some(family))
                };
                let kinds = [KindOrFamily::Family(family.to_owned())];
                let events = read_on(|at| reader.of_kinds(&kinds, at, limit(50)));
                let events = events.unwrap_or_else(|error| panic!("{what}, {family}: {error}"));
                let given = events.iter().filter(is_of_it).count();
                let all = whole.iter().filter(is_of_it).count();
                let least = match (is_held, is_last) {
                    (true, _) => all,
                    (false, true) => all - 1,
                    (false, false) => 0,
                };
                assert!(given >= least, "{what}, {family}: {given} of {all}");
            }
        }
        drop(reader);
        store.close().expect("the store closes");
        hurt += 1;
    }
    assert!(
        hurt > 10 && goes_on > 2,
        "{hurt} entries, {goes_on} before another kind of their family"
    );
}

/// The row of an id is lost, and the table is walked through for it once: whoever asks for it again
/// is told the same from what is known.
#[test]
fn an_id_whose_row_is_lost_is_looked_for_once() {
    let small = Small::new("damaged-once");
    let at = change_of_row(&small.bytes, &small.leaves, 40);
    let store = (small.with(at, &[41]).expect("it changes")).expect("the store opens");
    let id = id_at(&small.texts, 40);
    let reader = store.reader();
    let asked = [(); 3].map(|()| {
        steps::taken();
        let event = reader.get(id).expect("it reads").expect("it is held");
        assert!(event.text.get().starts_with(r#"{"row_damaged":"#));
        steps::taken()
    });
    // The walk ends at the row, which states another change now.
    assert!(asked[0] >= asked[1] + 39, "{asked:?}");
    assert_eq!(asked[1], asked[2]);
    drop(reader);
    store.close().expect("the store closes");
}

/// Events of another run and session came again. The first read looks at the row of each once. After that each costs a read
/// of the run or of the session a few steps of SQLite, and none is asked for in the index of the ids once more.
#[test]
fn an_event_that_came_again_elsewhere_costs_a_read_a_few_steps() {
    let run = "01b8fbd1-2d00-7000-8000-0000000000aa";
    let session = "01b8fbd1-2d00-7000-8000-0000000000bb";
    let mut texts = texts();
    texts.truncate(600);
    for text in texts.iter_mut().step_by(10) {
        let of: Value = serde_json::from_str(text).expect("JSON");
        for (name, new) in [("run", run), ("session", session)] {
            if let Some(old) = of[name].as_str() {
                *text = text.replace(old, new);
            }
        }
    }
    let others: Vec<String> = (texts.iter().enumerate())
        .filter(|(at, _)| at % 10 != 0)
        .flat_map(|(_, text)| again(text))
        .collect();
    let came = i64::try_from(others.len() / 2).expect("a small number");
    let scopes = [
        Scope::Run(serde_json::from_value(json!(run)).expect("the id of a run")),
        Scope::Session(serde_json::from_value(json!(session)).expect("the id of a session")),
    ];
    let [none, again] = [false, true].map(|again| {
        let mut hurt = Hurt::new("damaged-elsewhere", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        if again {
            hurt.append(others.clone()).expect("the texts are taken");
            let connection = &hurt.store.connection;
            let sql = "SELECT count(*) FROM events WHERE first < change";
            let rows = connection.query_row(sql, [], |row| row.get::<_, i64>(0));
            assert_eq!(rows.expect("it reads"), came);
        }
        let reader = hurt.store.reader();
        scopes.each_ref().map(|scope| {
            let events = || read_on(|at| reader.read(scope, at, limit(20)));
            let first = events().expect("it reads").len();
            assert!((50..=60).contains(&first), "{first}");
            steps::taken();
            assert_eq!(events().expect("it reads").len(), first);
            steps::taken()
        })
    });
    println!("{came} came again, {none:?}, {again:?}");
    for (none, again) in none.into_iter().zip(again) {
        assert!(again - none < 22 * came, "{came}, {none}, {again}");
    }
}

/// The index of the ids is not made anew, as a row does not read, and an append goes by what the
/// store found of the ids itself: of one whose entry names the row of another id, of one whose row
/// a search in the table misses, and of one whose row SQLite refuses. Each text is known, and the
/// store writes on.
#[test]
fn an_append_finds_each_id_that_its_index_lost_where_the_table_is_hurt_as_well() {
    let small = Small::new("damaged-both-ways");
    let size = page_size(&small.bytes);
    let from = (small.indexes[&Index::Ids] - 1) * size;
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let mut whole = opened(&small.home).expect("the store opens");
    let same = whole.append(small.texts.clone());
    let same = same.expect("the texts are known");
    whole.close().expect("the store closes");
    let new = "01b8fbd1-2d00-7000-8000-0000000000ff";
    let new = small.texts[0].replace(&id_at(&small.texts, 1).to_string(), new);
    let reads_and_appends = |bytes: Vec<u8>, lost: usize, what: &str| {
        std::fs::write(small.file(), bytes).expect("the file is written");
        let mut store = opened(&small.home).unwrap_or_else(|error| panic!("{what}: {error}"));
        let ahead = store.log_ahead();
        let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
        assert_eq!(events.map(|events| events.len()), Ok(120), "{what}");
        drop(ahead);
        let why = store
            .makes_indexes_anew(|| {})
            .expect_err("a row does not read");
        assert!(why.to_string().contains("is damaged"), "{what}: {why}");
        for ((text, same), change) in small.texts.iter().zip(&same).zip(1..) {
            let made = store.append(vec![text.clone()]);
            let made = made.unwrap_or_else(|error| panic!("{what}, the change {change}: {error}"));
            let is_kept = matches!(made[..], [Appended::Kept { .. }]);
            assert!(is_kept, "{what}, the change {change}: {made:?}");
            assert!(
                made[..] == [same.clone()] || change == lost,
                "{what}, the change {change}"
            );
        }
        assert_eq!(store.counts().expect("they read").held, 120, "{what}");
        store
    };
    let begins = |change: usize| {
        let begin = &small.texts[change - 1].as_bytes()[..32];
        let at = change_of_row(&small.bytes, &small.leaves, number(change));
        let mut text = small.bytes[at..].windows(32);
        at + text
            .position(|bytes| bytes == begin)
            .expect("the row holds its text")
    };
    // An entry names the change beside its own.
    let entries = cells(page_of(&small.bytes, small.indexes[&Index::Ids]), 8).into_iter();
    let entries = entries
        .filter(|cell| small.bytes[from + cell + 3] == 1)
        .step_by(9);
    let mut named = 0;
    for cell in entries {
        let end = from + cell + usize::from(small.bytes[from + cell]);
        let mut bytes = small.bytes.clone();
        bytes[end] ^= 1;
        let lost = if small.bytes[end] == 5 || small.bytes[end] == 4 {
            9
        } else {
            5
        };
        bytes[begins(lost)] = b'x';
        let what = format!("an entry of the change {}", small.bytes[end]);
        reads_and_appends(bytes, lost, &what)
            .close()
            .expect("the store closes");
        named += 1;
    }
    assert!(named > 10, "{named}");
    // The entries of a sector are gone, and a page over the rows leads a search for some of them
    // astray.
    let sectors: Vec<usize> = (from + SECTOR..from + size).step_by(SECTOR).collect();
    let mut missed = 0;
    for page in over_the_leaves(&small.bytes, small.root) {
        for cell in cells(page_of(&small.bytes, page), 12) {
            let over = end_of_number(&small.bytes, (page - 1) * size + cell + 4);
            let mut bytes = small.bytes.clone();
            bytes[over] ^= 16;
            bytes[begins(5)] = b'x';
            let sector = *sectors.last().expect("a page has more than one");
            bytes[sector..sector + SECTOR].fill(0);
            let what = format!("the page {page}, the cell at {cell}");
            let store = reads_and_appends(bytes, 5, &what);
            let count = store.damaged_rows();
            missed += (small.asked.ids.iter())
                .filter_map(|id| count.hidden(*id))
                .filter(|change| {
                    let row = store.connection.query_row(
                        EVENT_AT,
                        [i64::try_from(change.get()).expect("a small change")],
                        |_| Ok(()),
                    );
                    row.is_err()
                })
                .count();
            store.close().expect("the store closes");
        }
    }
    assert!(missed > 10, "{missed}");
    // A page of the long text is gone with the entry of its id.
    let mut bytes = small.bytes.clone();
    let page = (bytes.chunks_mut(size))
        .find(|page| page[4..].iter().all(|byte| *byte == b'm'))
        .expect("the text fills a page");
    page.fill(0);
    let id = id_at(&small.texts, 70);
    let sector = sectors.into_iter().find(|sector| {
        let mut bytes = small.bytes.clone();
        bytes[*sector..sector + SECTOR].fill(0);
        std::fs::write(small.file(), bytes).expect("the file is written");
        let store = opened(&small.home).expect("the store opens");
        let named = append::is_named(&store.connection, 70, Some(id));
        store.close().expect("the store closes");
        !named.expect("it is searched for")
    });
    let sector = sector.expect("the entry stands in one of them");
    bytes[sector..sector + SECTOR].fill(0);
    let mut store = reads_and_appends(bytes, 70, "the long text");
    assert!(store.damaged_rows().hidden(id).is_some());
    let made = store.append(vec![new]).expect("the store writes on");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
}

/// A row loses its change, an entry of the index of the ids names another id, and in some of the cases SQLite refuses
/// another row whole. No read in the order of the changes gets behind such a row, and each id that the index does not give
/// any more is known all the same: no text is taken a second time.
#[test]
fn an_append_finds_each_id_that_its_index_lost_behind_a_row_without_its_change() {
    let small = Small::new("damaged-behind");
    let size = page_size(&small.bytes);
    let ids = (small.indexes[&Index::Ids] - 1) * size;
    std::fs::write(small.file(), &small.bytes).expect("the file is written");
    let mut whole = opened(&small.home).expect("the store opens");
    let same = whole.append(small.texts.clone());
    let same = same.expect("the texts are known");
    whole.close().expect("the store closes");
    let entries = cells(page_of(&small.bytes, small.indexes[&Index::Ids]), 8);
    // The place of the entry of a change, whose id stands behind the length and the head of the entry.
    let of_change = |change: u64| {
        let id = id_at(&small.texts, change);
        let mut of = entries.iter().copied();
        of.find(|cell| small.bytes[ids + cell + 4..][..16] == *id.as_bytes())
            .expect("the index holds the id")
    };
    // The change that an entry names is its last byte, but for the first two numbers, which stand in the head alone.
    let named = |bytes: &[u8], cell: usize| match bytes[ids + cell + 3] {
        of @ (8 | 9) => u64::from(of - 8),
        _ => u64::from(bytes[ids + cell + usize::from(bytes[ids + cell])]),
    };
    let mut behind = 0;
    let (every, names_another) = (entries.iter().copied().step_by(9), [false, true]);
    let every = every.chain([1, 3, 40, 100].map(of_change));
    let every = every.flat_map(|cell| names_another.map(|change| (cell, change)));
    for (cell, of_another_row) in every {
        // The row states no change any more, or that of another row, or one at which none stands.
        for (lost, states, refused) in [
            (1, 0, None),
            (3, 41, Some(9)),
            (40, 51, None),
            (40, 0, Some(41)),
            (100, 0, Some(2)),
        ] {
            let what = format!(
                "the entry at {cell}, of another row: {of_another_row}, the change {lost} is {states}, {refused:?} refused"
            );
            let mut bytes = small.bytes.clone();
            let own = named(&small.bytes, cell);
            match (of_another_row, own) {
                (true, 1) => bytes[ids + cell + 3] ^= 1,
                (true, _) => bytes[ids + cell + usize::from(small.bytes[ids + cell])] ^= 1,
                (false, _) => bytes[ids + cell + 7] ^= 0xFF,
            }
            // Nothing holds an entry against a row that does not read.
            let unread = [Some(lost), refused];
            if unread.contains(&Some(own)) && unread.contains(&Some(named(&bytes, cell))) {
                continue;
            }
            let key = |change| change_of_row(&small.bytes, &small.leaves, change);
            bytes[key(lost)] = states;
            if let Some(refused) = refused {
                // Its head states more bytes than the row has.
                let head = read_number(&small.bytes, key(refused)).1;
                bytes[head..head + 2].copy_from_slice(&[0xFF, 0x7F]);
            }
            std::fs::write(small.file(), &bytes).expect("the file is written");
            let mut store = opened(&small.home).unwrap_or_else(|error| panic!("{what}: {error}"));
            let ahead = store.log_ahead();
            let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
            // A table that lost a change is read by the changes that the index names. An event that is not among them counts.
            let changes = entries.iter().map(|cell| named(&bytes, *cell));
            let changes = BTreeSet::from_iter(changes.filter(|change| *change > 0));
            assert_eq!(
                events.map(|events| events.len()),
                Ok(changes.len()),
                "{what}"
            );
            assert!(store.damaged_rows().unknown() > 0, "{what}");
            drop(ahead);
            // Each id is read at its own change, also by one that the index says wrongly, and is not known by none.
            let places = |store: &SqliteStore| {
                let reader = store.reader();
                let wrong = (1..=120).filter(|change| {
                    let id = id_at(&small.texts, *change);
                    let event = reader
                        .get(id)
                        .unwrap_or_else(|error| panic!("{what}: {error}"));
                    let at = event.map(|event| event.position.change().get());
                    let own = [21, 51].contains(change) || at == Some(*change);
                    !own && Some(*change) != refused
                });
                wrong.collect::<Vec<u64>>()
            };
            let wrong = places(&store);
            assert!(
                wrong.is_empty() || !of_another_row && wrong.len() == 1,
                "{what}: {wrong:?}"
            );
            let why = store.makes_indexes_anew(|| {});
            let why = why.map_or_else(|why| why.to_string(), |()| "made".to_owned());
            let says = "an index may be all that still";
            assert!(why.contains(says), "{what}: {why}");
            let count = store.damaged_rows();
            assert!(count.indexes().contains(&Index::Ids), "{what}");
            assert_eq!(places(&store), [0; 0], "{what}");
            // Nothing names the event of a row that SQLite refuses, once its entry is lost with it.
            let known = (small.texts.iter().zip(&same).zip(1..))
                .filter(|(_, change)| Some(*change) != refused);
            let known: Vec<_> = known.collect();
            behind += (known.iter())
                .filter(|(_, change)| *change > lost)
                .filter(|(_, change)| count.hidden(id_at(&small.texts, *change)).is_some())
                .count();
            let texts = known.iter().map(|((text, _), _)| (*text).clone());
            let made = store.append(texts.collect());
            let made = made.unwrap_or_else(|error| panic!("{what}: {error}"));
            for (made, ((_, same), change)) in made.iter().zip(&known) {
                let is_kept = matches!(made, Appended::Kept { .. });
                assert!(is_kept, "{what}, {change}: {made:?}");
                assert!(
                    made == *same || *change == lost,
                    "{what}, {change}: {made:?}"
                );
            }
            assert_eq!(store.counts().expect("they read").held, 120, "{what}");
            store.close().expect("the store closes");
        }
    }
    assert!(behind > 20, "{behind} ids behind such a row");
}

/// A row loses more than its change, or an event came again whose text no longer says for which change, and the entry of its
/// id is lost or wrong as well. The id is known all the same, and it is never read as the event of another one.
#[test]
fn an_id_is_known_whose_row_does_not_say_its_change() {
    const CUT: &str = "UPDATE events SET text = substr(text, 1, length(text) - 1) WHERE change = ";
    #[derive(Debug)]
    enum Entry {
        IsRight,
        IsLost,
        NamesAnother,
    }
    let mut texts = texts();
    texts.truncate(20);
    let other = texts[4].replacen(r#""data":{"#, r#""data":{"a":1,"#, 1);
    // The change of the row, what else it loses, the key that it states, its entry, the change at which the store finds the
    // id then, and the one at which it is read.
    for (change, loses, key, entry, hidden, read) in [
        (
            21,
            "PRAGMA foreign_keys = OFF; DELETE FROM changes WHERE change = 21".to_owned(),
            21,
            Entry::IsLost,
            Some(21),
            Some(21),
        ),
        (
            21,
            format!("{CUT}21"),
            21,
            Entry::IsLost,
            Some(21),
            Some(21),
        ),
        (
            21,
            format!("{CUT}21"),
            21,
            Entry::NamesAnother,
            None,
            Some(21),
        ),
        (21, String::new(), 7, Entry::IsLost, Some(7), None),
        // The store took more changes since, so that the key is not behind its last one.
        (
            21,
            "UPDATE store SET last = 200".to_owned(),
            0x7F,
            Entry::IsRight,
            None,
            Some(21),
        ),
        (10, format!("{CUT}10"), 0, Entry::IsLost, Some(10), Some(10)),
    ] {
        let what = format!("the change {change} as {key}, {loses:?}, {entry:?}");
        let mut hurt = Hurt::new("damaged-less", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let made = hurt.append(vec![other.clone()]).expect("the text is taken");
        let came_again = !matches!(made[..], [Appended::Kept { .. }]);
        assert!(came_again, "{made:?}");
        let connection = &hurt.store.connection;
        connection.execute_batch(&loses).expect("the row loses it");
        let ids = root_of(&hurt.store, "sqlite_autoindex_events_1");
        let table = root_of(&hurt.store, "events");
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        let mut bytes = std::fs::read(&file).expect("the file reads");
        let leaves = leaves(&bytes, table);
        let of_row = change_of_row(&bytes, &leaves, change);
        // Another row lost its change, so the index is not made anew.
        let of_a_row = change_of_row(&bytes, &leaves, 12);
        (bytes[of_row], bytes[of_a_row]) = (key, 0);
        let of = if change == 21 { 5 } else { 10 };
        let id = id_at(&texts, of);
        let page = (ids - 1) * page_size(&bytes);
        let of_id = |id: Uuid| {
            let mut cells = cells(page_of(&bytes, ids), 8).into_iter();
            let cell = cells.find(|cell| bytes[page + cell + 4..][..16] == *id.as_bytes());
            page + cell.expect("the index holds the id")
        };
        let (own, of_another) = (of_id(id), of_id(id_at(&texts, 15)));
        bytes[of_another + 7] ^= 0xFF;
        match entry {
            Entry::IsRight => {}
            Entry::IsLost => bytes[own + 7] ^= 0xFF,
            Entry::NamesAnother => {
                let last = own + usize::from(bytes[own]);
                bytes[last] ^= 1;
            }
        }
        std::fs::write(&file, bytes).expect("the file is written");
        let mut store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
        let ahead = store.log_ahead();
        read_on(|at| ahead.read(&Scope::All, at, limit(50))).expect("the log reads");
        drop(ahead);
        assert!(store.makes_indexes_anew(|| {}).is_err(), "{what}");
        let found = store.damaged_rows().hidden(id);
        assert_eq!(found.map(NonZeroU64::get), hidden, "{what}");
        let event = store.reader().get(id).expect("the id reads");
        let at = event.map(|event| event.position.change().get());
        assert_eq!(at, read, "{what}");
        let text = &texts[usize::try_from(of).expect("a place") - 1];
        for text in [text.clone(), other.clone()] {
            let made = store.append(vec![text]).expect("the store writes on");
            let is_kept = matches!(made[..], [Appended::Kept { .. }]);
            assert!(is_kept, "{what}: {made:?}");
        }
        assert_eq!(store.counts().expect("they read").held, 20, "{what}");
        store.close().expect("the store closes");
    }
}

/// The key of a damaged row can be any number, and nothing says that a text came for a change that no store makes.
#[test]
fn no_text_came_for_a_change_that_no_store_makes() {
    let mut hurt = Hurt::new("damaged-no-change", BTreeMap::new());
    let texts = texts();
    hurt.append(texts.clone()).expect("the texts are taken");
    let store = &hurt.store;
    let mut came = append::Came::new(&store.connection, store.id);
    for (change, said) in [
        (i64::MIN, None),
        (-1, None),
        (0, None),
        (1, Some(true)),
        (2, Some(false)),
        (i64::MAX, None),
    ] {
        let came = came.is_it(change, &texts[0]).expect("they are read");
        assert_eq!(came, said, "the change {change}");
    }
}

/// The index of the ids names another id for an event that came again, and a page of its long text is lost. SQLite refuses
/// the text then, by which alone the change of such a row could be held, and the id is known by the rest of the row.
#[test]
fn an_append_finds_the_id_of_an_event_that_came_again_and_whose_text_is_torn() {
    let mut texts = texts();
    texts.truncate(20);
    let mut long: Value = serde_json::from_str(&texts[4]).expect("a text is JSON");
    long["zz_more"] = json!("m".repeat(9_000));
    texts[4] = long.to_string();
    let id = id_at(&texts, 5);
    let mut hurt = Hurt::new("damaged-again-torn", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let other = texts[4].replace("mmm", "aaa");
    let made = hurt.append(vec![other.clone()]);
    let made = made.expect("the text is taken");
    assert!(!matches!(made[..], [Appended::Kept { .. }]), "{made:?}");
    let ids = root_of(&hurt.store, "sqlite_autoindex_events_1");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let size = page_size(&bytes);
    // The entry of another id shows that the index differs, since nothing holds that of a row that does not read.
    for id in [id, id_at(&texts, 15)] {
        let cell = cells(page_of(&bytes, ids), 8).into_iter().find(|cell| {
            let entry = &page_of(&bytes, ids)[cell + 4..];
            entry[..16] == *id.as_bytes()
        });
        bytes[(ids - 1) * size + cell.expect("the index holds the id") + 7] ^= 0xFF;
    }
    let of_the_text = |page: &&mut [u8]| page[4..].iter().all(|byte| *byte == b'a');
    let page = bytes.chunks_mut(size).find(of_the_text);
    page.expect("the text fills a page").fill(0);
    std::fs::write(&file, bytes).expect("the file is written");
    let mut store = opened(&home).expect("the store opens");
    let ahead = store.log_ahead();
    let events = read_on(|at| ahead.read(&Scope::All, at, limit(50)));
    assert_eq!(events.map(|events| events.len()), Ok(20));
    drop(ahead);
    let why = store.makes_indexes_anew(|| {});
    assert!(why.is_err());
    let hidden = store.damaged_rows().hidden(id);
    assert_eq!(hidden.map(NonZeroU64::get), Some(21));
    let made = store.append(vec![other]).expect("the text is known");
    assert!(matches!(made[..], [Appended::Kept { .. }]), "{made:?}");
    store.close().expect("the store closes");
}

/// The index of the runs lost an entry, so a read of a run goes through the table. A row there whose head says nothing of
/// its run, or says that it is a text, is given all the same: another part of the row does not read then, or its
/// text says the run.
#[test]
fn a_run_read_by_the_table_holds_the_rows_whose_column_does_not_say_it() {
    let small = Small::new("damaged-column");
    let size = page_size(&small.bytes);
    let entries = cells(page_of(&small.bytes, small.indexes[&Index::Runs]), 8);
    let entry = (small.indexes[&Index::Runs] - 1) * size + entries[0];
    for change in [30, 64, 99] {
        let at = change_of_row(&small.bytes, &small.leaves, change);
        // Behind the length of the head stand the forms of the change, the id, the first change, the time, the kind,
        // the version, the source, the node and the run.
        let head = read_number(&small.bytes, at).1;
        let form = (0..9).fold(head, |at, _| read_number(&small.bytes, at).1);
        assert_eq!(small.bytes[form], 44, "the form of an id");
        for (other, unread) in [(0, 1), (45, 0)] {
            let what = format!("the change {change}, the form {other}");
            let mut bytes = small.bytes.clone();
            bytes[form] = other;
            // The entry of another event names another run.
            assert_ne!(u64::from(bytes[entry + usize::from(bytes[entry])]), change);
            bytes[entry + 7] ^= 0xFF;
            std::fs::write(small.file(), bytes).expect("the file is written");
            let store = opened(&small.home).unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(small.held(&store, &what), (unread, Vec::new()), "{what}");
            assert_eq!(small.held_ids(&store, &what), [], "{what}");
            assert_eq!(store.damaged_rows().indexes(), [Index::Runs], "{what}");
            store.close().expect("the store closes");
        }
    }
}

/// Events that are alike but for their ids: `of` of them, of one kind, one run and one session.
fn alike(of: usize) -> Vec<String> {
    let texts = texts();
    let id = id_at(&texts, 20).to_string();
    let text = |n: usize| texts[19].replace(&id, &format!("01b8fbd1-2d00-7000-8000-{n:012x}"));
    (1..=of).map(text).collect()
}

/// The file of a store with one page of a tree in the place of another one under its first page, for each two of them,
/// so that a page stands in the tree twice, each with what was done to it.
pub(in crate::sqlite) fn with_a_page_twice(bytes: &[u8], root: usize) -> Vec<(String, Vec<u8>)> {
    let page = page_of(bytes, root);
    assert_eq!(page[0], 2, "the index has a page over others");
    let from = (root - 1) * page_size(bytes);
    let places: Vec<usize> = (cells(page, 12).into_iter().chain([8]))
        .map(|cell| from + cell)
        .collect();
    assert!(places.len() > 2, "{places:?}");
    let two = (places.iter()).flat_map(|to| places.iter().map(move |of| (*to, *of)));
    two.filter(|(to, of)| to != of)
        .map(|(to, of)| {
            let mut twice = bytes.to_vec();
            twice[to..to + 4].copy_from_slice(&bytes[of..of + 4]);
            (format!("the page of {of} at {to}"), twice)
        })
        .collect()
}

/// The entries of a read, page after page to its end: the change of each, and whether it is an event. Each page goes on
/// behind the one before it, and each entry comes after the one before it.
fn in_order(
    what: &str,
    mut at: Option<Position>,
    mut page: impl FnMut(Option<&Position>) -> Result<Page, ReadError>,
) -> Vec<(u64, bool)> {
    let change = |at: &Option<Position>| at.as_ref().map_or(0, |at| at.change().get());
    let (mut entries, mut last) = (Vec::new(), change(&at));
    loop {
        let read = page(at.as_ref()).unwrap_or_else(|error| panic!("{what}: {error}"));
        for entry in &read.entries {
            let here = entry.position().change().get();
            assert!(here > last, "{what}: {here} comes after {last}");
            entries.push((here, entry.event().is_some()));
            last = here;
        }
        assert!(
            !read.more || change(&read.until) > change(&at),
            "{what}: a page ends at {:?}",
            read.until
        );
        // Between two pages stands no change that the first one gave.
        assert!(change(&read.until) >= last, "{what}");
        at = read.until;
        if !read.more {
            return entries;
        }
    }
}

/// A page of an index stands in it twice, and in the place of another one. A read by the index is not led back to what
/// it gave: it notes the index and goes through the table, or it does not meet the place where the entries go
/// back. Once the whole log was read, each read gives every event.
#[test]
fn a_page_that_stands_in_an_index_twice_leads_no_read_back() {
    const EVENTS: usize = 700;
    let mut hurt = Hurt::new("damaged-twice", BTreeMap::new());
    const OF_ONE_KIND: usize = 300;
    let mut texts = alike(EVENTS);
    let of: Value = serde_json::from_str(&texts[0]).expect("a text is JSON");
    let kind = of["kind"].as_str().expect("a kind").to_owned();
    let family = kind.split('.').next().expect("a family").to_owned();
    // Two kinds of a later build in the same family, one before it and one behind it.
    for (n, text) in texts.iter_mut().enumerate().skip(OF_ONE_KIND) {
        let other = ["aa_mark", "zz_mark"][n % 2];
        *text = text.replace(&kind, &format!("{family}.{other}"));
    }
    hurt.append(texts).expect("the texts are taken");
    let first = hurt.store.reader().read(&Scope::All, None, limit(1));
    let first = first.expect("it reads").entries.remove(0);
    let of = first.event().expect("an event").stated.clone();
    let (run, session) = (of.run.expect("a run"), of.session.expect("a session"));
    let kind = of.kind.expect("a kind");
    let family = [KindOrFamily::Family(family)];
    let indexes = [
        (Index::Kinds, "events_of_kind"),
        (Index::Ids, "sqlite_autoindex_events_1"),
        (Index::Runs, "events_of_run"),
        (Index::Sessions, "events_of_session"),
    ]
    .map(|(index, name)| (index, root_of(&hurt.store, name)));
    let table = root_of(&hurt.store, "events");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let key = change_of_row(&whole, &leaves(&whole, table), 100);
    let mut noted = BTreeMap::<Index, u32>::new();
    for (index, root) in indexes {
        for (twice, mut bytes) in with_a_page_twice(&whole, root) {
            let what = format!("{index}, {twice}");
            if index == Index::Ids {
                // The changes come from this index where a row lost its own.
                bytes[key] = 0;
            }
            std::fs::write(&file, &bytes).expect("the file is written");
            let store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            let (reader, count) = (store.reader(), store.damaged_rows());
            let read = |what: &str| {
                let of_a_kind = |at: Option<&Position>| reader.of_kind(&kind, at, limit(50));
                let of_a_family =
                    |at: Option<&Position>| reader.of_kinds(&family, at, limit(1_000));
                let given = match index {
                    Index::Kinds => [
                        in_order(what, None, of_a_kind),
                        in_order(what, None, of_a_family),
                    ],
                    Index::Ids => [50, 1_000].map(|size| {
                        in_order(what, None, |at| reader.read(&Scope::All, at, limit(size)))
                    }),
                    Index::Runs | Index::Sessions => {
                        let scope = match index {
                            Index::Runs => Scope::Run(run),
                            _ => Scope::Session(session),
                        };
                        let ids = reader.ids_of(&scope, u64::MAX, limit(1_000));
                        let ids = ids.unwrap_or_else(|error| panic!("{what}: {error}"));
                        let each: BTreeSet<Uuid> = ids.iter().map(|(id, _)| *id).collect();
                        assert_eq!(each.len(), ids.len(), "{what}: an id comes twice");
                        assert!(count.stands(index) || ids.len() == EVENTS, "{what}");
                        [50, 1_000].map(|size| {
                            in_order(what, None, |at| reader.read(&scope, at, limit(size)))
                        })
                    }
                };
                given.map(|entries| entries.len())
            };
            let given = read(&what);
            let is_noted = !count.stands(index);
            *noted.entry(index).or_default() += u32::from(is_noted);
            let all = match index {
                Index::Kinds => [OF_ONE_KIND, EVENTS],
                _ => [EVENTS; 2],
            };
            assert!(given[1] == EVENTS || !is_noted, "{what}: {given:?}");
            if index != Index::Ids {
                let ahead = store.log_ahead();
                let events = read_on(|at| ahead.read(&Scope::All, at, limit(200)));
                assert_eq!(events.map(|events| events.len()), Ok(EVENTS), "{what}");
                assert_eq!(count.indexes(), [index], "{what}");
                assert_eq!(read(&what), all, "{what}");
            }
            drop(reader);
            store.close().expect("the store closes");
        }
    }
    for index in [Index::Kinds, Index::Runs, Index::Sessions] {
        assert!(noted.get(&index) > Some(&5), "{noted:?}");
    }
}

/// The same of the index of the events that came again, which nothing holds against the log. A follower of some
/// kinds and one of the run that the events left goes on behind what it took. So does one of the run while SQLite
/// refuses the index of the runs, and one that lost a row there: the id of the row did not leave.
#[test]
fn a_page_that_stands_twice_leads_no_follower_back() {
    const EVENTS: usize = 1_500;
    const OTHER: &str = "00000000-0000-7000-8000-00000000000f";
    let mut hurt = Hurt::new("damaged-again", BTreeMap::new());
    let texts = alike(EVENTS);
    hurt.append(texts.clone()).expect("the texts are taken");
    let first = hurt.store.reader().read(&Scope::All, None, limit(1));
    let first = first.expect("it reads").entries.remove(0);
    let run = first.event().and_then(|event| event.stated.run);
    let run = run.expect("a run");
    let kind = KindName::try_from("agent.other".to_owned()).expect("a kind");
    assert_ne!(
        first.event().and_then(|event| event.stated.kind.as_ref()),
        Some(&kind)
    );
    let end = hurt.store.reader().read(&Scope::All, None, limit(5_000));
    let end = end.expect("it reads").until;
    // One of them comes again and stays in the run.
    let again = texts.iter().enumerate().map(|(n, text)| {
        let text = text.replacen(r#""data":{"#, r#""data":{"a":1,"#, 1);
        if n == 1_000 {
            text
        } else {
            text.replace(&run.to_string(), OTHER)
        }
    });
    let made = hurt.append(again.collect()).expect("the texts are taken");
    assert!(
        made.iter()
            .all(|made| !matches!(made, Appended::Kept { .. })),
        "{:?}",
        made[0]
    );
    let root = |name: &str| root_of(&hurt.store, name);
    let (again, runs, table) = (root("events_again"), root("events_of_run"), root("events"));
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let read = |bytes: &[u8], what: &str| {
        std::fs::write(&file, bytes).expect("the file is written");
        let store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
        let ahead = store.log_ahead();
        let events = read_on(|at| ahead.read(&Scope::All, at, limit(500)));
        assert_eq!(events.map(|events| events.len()), Ok(EVENTS), "{what}");
        drop(ahead);
        let reader = store.reader();
        let kinds = [KindOrFamily::Kind(kind.clone())];
        let scope = Scope::Run(run);
        let given = [100, 5_000].map(|size| {
            [
                in_order(what, end, |at| reader.of_kinds(&kinds, at, limit(size))),
                in_order(what, end, |at| reader.read(&scope, at, limit(size))),
            ]
        });
        let stands = store.damaged_rows().stands(Index::Runs);
        drop(reader);
        store.close().expect("the store closes");
        (given, stands)
    };
    let ([small, all], stands) = read(&whole, "the whole file");
    assert!(stands);
    assert_eq!(small, all);
    let events = |entries: &[(u64, bool)]| entries.iter().filter(|(_, event)| *event).count();
    assert_eq!(all.each_ref().map(Vec::len), [EVENTS; 2]);
    assert_eq!(all.each_ref().map(|entries| events(entries)), [EVENTS, 1]);
    // A small page may pass what the place of the other page held, and one over both of them meets that they go back.
    for (what, bytes) in with_a_page_twice(&whole, again) {
        assert_eq!(read(&bytes, &what).0[1], all, "{what}");
    }
    let mut refused = whole.clone();
    refused[(again - 1) * page_size(&whole)..][..SECTOR].fill(0);
    let (given, stands) = read(&refused, "the index of what came again is refused");
    assert!(stands);
    assert_eq!(given, [all.clone(), all.clone()]);
    let mut refused = whole.clone();
    refused[(runs - 1) * page_size(&whole)..][..SECTOR].fill(0);
    let (given, stands) = read(&refused, "the index of the runs is refused");
    assert!(!stands);
    assert_eq!(given, [all.clone(), all.clone()]);
    let key = change_of_row(&whole, &leaves(&whole, table), number(EVENTS + 1_001));
    let mut stays = 0;
    for (what, mut bytes) in with_a_page_twice(&whole, runs) {
        bytes[key] = 0;
        let (given, stands) = read(&bytes, &what);
        assert!(!stands, "{what}");
        for [_, of_the_run] in given {
            assert_eq!(of_the_run.len(), EVENTS, "{what}");
            // The index alone still names the run of the row that lost its change, if its page is there.
            stays += events(&of_the_run);
        }
    }
    assert!(stays > 4, "{stays}");
}

/// SQLite refuses the index of the ids, and the changes are the keys of the table. Where a row lost its own, they are
/// none, also for the check of a file, which asks for each entry from before the first change on.
#[test]
fn the_keys_of_the_table_stand_for_a_refused_index_only_in_their_order() {
    let small = Small::new("damaged-keys");
    let ids = (small.indexes[&Index::Ids] - 1) * page_size(&small.bytes);
    let mut bytes = small.bytes.clone();
    bytes[ids..ids + SECTOR].fill(0);
    for (lost, gives) in [(None, Some(120)), (Some(1), None), (Some(40), None)] {
        let mut bytes = bytes.clone();
        if let Some(change) = lost {
            bytes[change_of_row(&small.bytes, &small.leaves, change)] = 0;
        }
        std::fs::write(small.file(), bytes).expect("the file is written");
        let store = opened(&small.home).expect("the store opens");
        for from in [i64::MIN, 0] {
            let changes = seek::changes_after(&store.connection, from, -1);
            let changes = changes.ok().map(|changes| changes.len());
            assert_eq!(changes, gives, "{lost:?}, from {from}");
        }
        store.close().expect("the store closes");
    }
}
