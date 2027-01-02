//! Files that SQLite calls damaged, each opened as the daemon opens its store: what the new file holds, what the
//! old one is kept as, and what is no damage and changes nothing.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_testkit::runner::home::Home;

use super::*;
use crate::blobs::clean;
use crate::contract::{Appended, Blobs, Reader as _, Scope, StoreError, Writer as _};
use crate::sqlite::damaged::bytes::{change_of_row, leaves};
use crate::sqlite::damaged::tests::{Harm, again, limit, read_on, rolled, texts};
use crate::sqlite::local::Roots;
use crate::sqlite::points::{self, Point};
use crate::sqlite::{
    Care, FILE, NextStart, OpenError, Opened, SqliteStore, checkpoint, next_start,
};

/// How many texts a store of a test holds before its events come again.
const TEXTS: usize = 64;

/// Whether a stop closed the store, for each after which a start looks at the whole file.
const STOPS: &[bool] = &[false, true];

/// The body of each store of a test.
const BODY: &[u8] = b"what a tool gave back";

/// Opens the store of a home with a list of migrations as the daemon does, but for the place and the sync.
fn start_with(
    home: &Home,
    migrations: &'static [Migration],
    pause: Pause,
) -> Result<Opened, OpenError> {
    opens_with(home, migrations, pause, true)
}

/// The same, where it makes a new file of a damaged one (`renews`) or does without.
fn opens_with(
    home: &Home,
    migrations: &'static [Migration],
    pause: Pause,
    renews: bool,
) -> Result<Opened, OpenError> {
    let clock = SimulatedClock::new("2026-05-04T03:02:01.000Z".parse().expect("a time"));
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    let care = Care {
        judged: false,
        synced: false,
        renews,
    };
    SqliteStore::open_with(
        home.folder(),
        made,
        &Roots::default(),
        pause,
        migrations,
        care,
    )
}

fn start(home: &Home) -> Result<Opened, OpenError> {
    start_with(home, schema::MIGRATIONS, Pause::none())
}

/// What a store gives: each event with its change and its text, and the changes that are damaged, with the ids that are
/// known of them.
#[derive(Clone, PartialEq, Debug)]
struct Gives {
    events: BTreeMap<u64, String>,
    lost: BTreeMap<u64, Uuid>,
    /// How many events it misses that nothing names.
    missing: u64,
    held: u64,
    last: u64,
}

impl Gives {
    fn of(store: &SqliteStore) -> Self {
        let reader = store.log_ahead();
        let read = read_on(|at| reader.read(&Scope::All, at, limit(50))).expect("the log reads");
        let rows = store.damaged_rows();
        let lost: BTreeMap<u64, Uuid> = (rows.rows().into_iter())
            .filter(|row| !row.why.is_known())
            .map(|row| (row.change.get(), row.stated.id))
            .collect();
        let counts = store.counts().expect("the counts read");
        let events = read.iter().map(|stored| {
            let change = stored.position.change().get();
            (change, stored.text.get().to_owned())
        });
        Self {
            events: events
                .filter(|(change, _)| !lost.contains_key(change))
                .collect(),
            lost,
            missing: rows.missing(),
            held: counts.held,
            last: number(store, "SELECT last FROM store"),
        }
    }

    /// Holds a store against the one before the damage: an event is as it was at the same change, or it is lost and the
    /// store says so, and no number went back.
    fn holds_to(&self, before: &Self, what: &str) {
        for (change, text) in &self.events {
            assert_eq!(before.events.get(change), Some(text), "{what}: {change}");
        }
        let lost = before.events.len() - self.events.len();
        assert_eq!(
            lost as u64,
            self.lost.len() as u64 + self.missing,
            "{what}: each lost event counts, {:?}",
            self.lost
        );
        assert!(self.last >= before.last, "{what}: {} changes", self.last);
    }
}

fn number(store: &SqliteStore, sql: &str) -> u64 {
    let number = (store.connection).query_row(sql, [], |row| row.get::<_, i64>(0));
    u64::try_from(number.unwrap_or_else(|error| panic!("{sql}: {error}"))).expect("no less than 0")
}

/// A closed store in a home, its bytes and what it gives.
struct Old {
    home: Home,
    bytes: Vec<u8>,
    gives: Gives,
    body: BodyRef,
    /// The pages of each table and index, the first one before the others.
    pages: BTreeMap<String, Vec<usize>>,
}

impl Old {
    /// A store with the texts, of which three came again, with a body and with the names of its runs.
    fn new(word: &str) -> Self {
        Self::with(word, schema::MIGRATIONS)
    }

    /// A store of so many texts, whose indexes have many pages.
    fn many(word: &str, many: usize) -> Self {
        let home = Home::new(word).expect("a home of the kit");
        let mut store = start(&home).expect("a new store opens").store;
        let mut texts = texts();
        texts.truncate(many);
        store.append(texts).expect("the texts are taken");
        let body = store.put(clean::passed(BODY)).expect("the body is put");
        let gives = Gives::of(&store);
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        stopped(&file, false);
        let (bytes, pages) = (std::fs::read(&file).expect("it reads"), pages_of(&file));
        Self {
            home,
            bytes,
            gives,
            body,
            pages,
        }
    }

    /// The same with the schema of an earlier build, of which a store of this one says what it gives.
    fn with(word: &str, migrations: &'static [Migration]) -> Self {
        let home = Home::new(word).expect("a home of the kit");
        let opened = start_with(&home, migrations, Pause::none());
        let mut store = opened.expect("a new store opens").store;
        let mut texts = texts();
        texts.truncate(TEXTS);
        store.append(texts.clone()).expect("the texts are taken");
        for at in [9, 19, 29] {
            store
                .append(again(&texts[at]).to_vec())
                .expect("it comes again");
        }
        let body = store.put(clean::passed(BODY)).expect("the body is put");
        let gives = match migrations.len() == schema::MIGRATIONS.len() {
            true => Gives::of(&store),
            false => Self::new(word).gives,
        };
        assert_eq!((gives.lost.len(), gives.missing), (0, 0));
        store.close().expect("the store closes");
        stopped(&home.folder().join(FILE), false);
        let bytes = std::fs::read(home.folder().join(FILE)).expect("the file reads");
        let pages = pages_of(&home.folder().join(FILE));
        Self {
            home,
            bytes,
            gives,
            body,
            pages,
        }
    }

    /// The first page of a table or an index.
    fn root(&self, name: &str) -> usize {
        self.pages[name][0]
    }

    fn file(&self) -> PathBuf {
        self.home.folder().join(FILE)
    }

    fn page_size(&self) -> usize {
        usize::from(u16::from_be_bytes([self.bytes[16], self.bytes[17]]))
    }

    /// Writes the bytes of the store with one page in place of another one, and gives them.
    fn with_page(&self, page: usize, other: &[u8]) -> Vec<u8> {
        let (mut bytes, size) = (self.bytes.clone(), self.page_size());
        bytes[(page - 1) * size..page * size].copy_from_slice(other);
        std::fs::write(self.file(), &bytes).expect("the file is written");
        bytes
    }

    /// The store lost a page, which holds zeros now.
    fn without(&self, page: usize) -> Vec<u8> {
        self.with_page(page, &vec![0; self.page_size()])
    }

    /// SQLite calls the file damaged, and nothing of it is lost: its head names a page free that a table uses.
    fn calls_a_used_page_free(&self, bytes: &mut [u8]) {
        let free = u32::try_from(self.root("differences")).expect("a page");
        bytes[32..36].copy_from_slice(&free.to_be_bytes());
        bytes[36..40].copy_from_slice(&1_u32.to_be_bytes());
    }

    /// The names in the home that are those of a database.
    fn names(&self) -> BTreeSet<String> {
        let names = std::fs::read_dir(self.home.folder()).expect("the home reads");
        let names = names.map(|entry| entry.expect("an entry").file_name());
        (names.map(|name| name.to_string_lossy().into_owned()))
            .filter(|name| name.starts_with(FILE))
            .collect()
    }
}

/// The two files of a store whose process ended at work, and what the store gave then. The journal alone has the last events.
struct Pair {
    file: Vec<u8>,
    journal: Vec<u8>,
    gives: Gives,
}

impl Pair {
    /// The store takes more events, and its process ends. The file loses a page then, or none.
    fn of(old: &Old, lost: Option<usize>) -> Self {
        let mut store = start(&old.home).expect("it opens").store;
        for text in texts().split_off(TEXTS).into_iter().take(9) {
            store.append(vec![text]).expect("the text is taken");
        }
        let gives = Gives::of(&store);
        let read = |file| std::fs::read(file).expect("it reads");
        let (mut file, journal) = (read(old.file()), read(beside(&old.file(), JOURNAL)));
        store.close().expect("the store closes");
        std::fs::write(old.file(), &file).expect("the file is written");
        let alone = start(&old.home)
            .expect("the file opens without its journal")
            .store;
        assert!(
            Gives::of(&alone).last < gives.last,
            "the journal has events of its own"
        );
        alone.close().expect("the store closes");
        if let Some(page) = lost {
            let size = old.page_size();
            file[(page - 1) * size..page * size].fill(0);
        }
        let pair = Self {
            file,
            journal,
            gives,
        };
        pair.lies_in(old);
        pair
    }

    /// Puts the two where the stop left them.
    fn lies_in(&self, old: &Old) {
        let _ = std::fs::remove_file(beside(&old.file(), INDEX));
        std::fs::write(old.file(), &self.file).expect("the file is written");
        std::fs::write(beside(&old.file(), JOURNAL), &self.journal).expect("it is written");
    }

    /// Whether the two lie under a name, byte for byte as they were.
    fn is_at(&self, file: &Path) -> bool {
        let is = |file: &Path, bytes: &[u8]| std::fs::read(file).is_ok_and(|there| there == bytes);
        is(file, &self.file) && is(&beside(file, JOURNAL), &self.journal)
    }
}

/// Marks a closed file as that of a store that stopped cleanly or not. The store of a test was not closed, so that each opening
/// looks at the whole of it.
fn stopped(file: &Path, cleanly: bool) {
    let connection = Connection::open(file).expect("it opens");
    let marked = connection.execute("UPDATE store SET clean = ?1", [cleanly]);
    assert_eq!(marked.expect("the row takes it"), 1);
    connection.close().expect("it closes");
}

/// Writes a file with the mark of a stop of either kind. Its indexes may be damaged, and the mark touches none.
fn stopped_as(old: &Old, bytes: &mut Vec<u8>, cleanly: bool) {
    std::fs::write(old.file(), &bytes).expect("the file is written");
    stopped(&old.file(), cleanly);
    *bytes = std::fs::read(old.file()).expect("the file reads");
}

/// The pages of each table and index of a closed file, the first one before the others.
fn pages_of(file: &Path) -> BTreeMap<String, Vec<usize>> {
    let connection = Connection::open(file).expect("it opens");
    let sql = "SELECT name, pageno FROM dbstat ORDER BY name, path";
    let mut pages = connection.prepare(sql).expect("it reads");
    let mut rows = pages.query([]).expect("it reads");
    let mut pages: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    while let Some(row) = rows.next().expect("the pages read") {
        let page: i64 = row.get(1).expect("a number");
        let page = usize::try_from(page).expect("a page");
        pages
            .entry(row.get(0).expect("a name"))
            .or_default()
            .push(page);
    }
    pages
}

/// A store in which a roll-up took the steps of a turn out, and its bytes before that. It was not closed.
fn rolled_up(word: &str) -> (Old, Vec<u8>) {
    let home = Home::new(word).expect("a home of the kit");
    let (texts, roll, _) = rolled();
    let mut store = start(&home).expect("a new store opens").store;
    store.append(texts).expect("the texts are taken");
    let body = store.put(clean::passed(BODY)).expect("the body is put");
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let before = std::fs::read(&file).expect("the file reads");
    let mut store = start(&home).expect("it opens").store;
    store.roll_up(roll()).expect("the turn is rolled up");
    let gives = Gives::of(&store);
    store.close().expect("the store closes");
    stopped(&file, false);
    let (bytes, pages) = (
        std::fs::read(&file).expect("the file reads"),
        pages_of(&file),
    );
    let old = Old {
        home,
        bytes,
        gives,
        body,
        pages,
    };
    (old, before)
}

/// What an opening that made a new file says of it, held against the old one.
fn renewed(old: &Old, bytes: &[u8], opened: &Opened, what: &str) -> Renewed {
    let renewed = opened.renewed.clone();
    let renewed = renewed.unwrap_or_else(|| panic!("{what}: a new file is made"));
    assert!(!renewed.problems.is_empty(), "{what}");
    let is_kept = std::fs::read(&renewed.kept.file).expect("the old file reads") == bytes;
    assert!(is_kept, "{what}: the old file is kept as it was");
    let kept = kept(old.home.folder()).expect("the home reads");
    assert_eq!(kept, std::slice::from_ref(&renewed.kept), "{what}");
    assert!(!old.home.folder().join(PART).exists(), "{what}");
    renewed
}

/// Each page of a small store is lost, one at a time, with a stop of each kind before. The start gives a store with every
/// event, or with the lost ones counted, and it goes on behind the last number. It makes a new file wherever SQLite
/// calls the old one damaged, and refuses it without the pages of the schema, which say where everything stands, and without the one of the
/// row of the store.
#[test]
fn a_store_that_lost_any_of_its_pages_starts_with_every_event_or_says_which_are_lost() {
    for is_clean in STOPS {
        each_page_is_lost(*is_clean);
    }
}

fn each_page_is_lost(is_clean: bool) {
    let mut old = Old::new("anew-pages");
    stopped(&old.file(), is_clean);
    old.bytes = std::fs::read(old.file()).expect("the file reads");
    let needed = [&old.pages["sqlite_schema"][..], &old.pages["store"]].concat();
    let (mut made, mut lost) = (0, 0);
    for page in 1..=old.bytes.len() / old.page_size() {
        let of = old.pages.iter().find(|(_, pages)| pages.contains(&page));
        let of = of.map_or("none", |(name, _)| name);
        let what = format!("without the page {page} of {of}, a clean stop: {is_clean}");
        let bytes = old.without(page);
        let says = next_start(&old.file(), false);
        let opened = match start(&old.home) {
            Ok(opened) => opened,
            Err(error) => {
                let NextStart::Refuses { problems, why, .. } = says else {
                    panic!("{what}: whoever asks is told so: {says:?}");
                };
                let said = error.to_string();
                assert!(said.contains(&why), "{what}: {why}");
                assert!(problems.iter().all(|line| said.contains(line)), "{what}");
                assert!(needed.contains(&page), "{what}: {error}");
                assert!(old.names().iter().all(|name| !name.contains(".damaged-")));
                assert!(
                    std::fs::read(old.file()).expect("it reads") == bytes,
                    "{what}"
                );
                continue;
            }
        };
        assert!(!needed.contains(&page), "{what}: it opens");
        let does = match &opened.renewed {
            Some(renewed) => NextStart::MakesAnew(renewed.problems.clone()),
            None => NextStart::Takes,
        };
        assert_eq!(says, does, "{what}: whoever asks is told so");
        assert_eq!(opened.left, None, "{what}");
        let gives = Gives::of(&opened.store);
        gives.holds_to(&old.gives, &what);
        if opened.renewed.is_some() {
            let renewed = renewed(&old, &bytes, &opened, &what);
            assert_eq!(renewed.kept.lost, gives.lost.len() as u64 + gives.missing);
            assert_eq!(renewed.held, old.gives.held, "{what}");
            std::fs::remove_file(&renewed.kept.file).expect("it goes");
            made += 1;
            lost += gives.lost.len();
            assert_eq!(gives.missing, 0, "{what}: an index names each lost event");
        } else {
            assert_eq!(gives, old.gives, "{what}");
        }
        let mut store = opened.store;
        assert_eq!(
            Blobs::get(&store, &old.body).expect("the body is there"),
            BODY,
            "{what}"
        );
        let new = texts().swap_remove(TEXTS);
        let appended = store.append(vec![new]).expect("the store takes an event");
        let [Appended::New(position)] = &appended[..] else {
            panic!("{what}: {appended:?}");
        };
        assert_eq!(position.change().get(), old.gives.last + 1, "{what}");
        store.close().expect("the store closes");
        // The new file is a whole one.
        let again = start(&old.home).expect("it opens again");
        assert!(again.renewed.is_none(), "{what}");
        again.store.close().expect("the store closes");
    }
    assert!(
        made > 20 && lost > 20,
        "{made} new files, {lost} lost events"
    );
}

/// The rows of a page that SQLite gives to two trees lose nothing: each is where its table has it. `VACUUM INTO` and a write
/// into the old file would lose them.
#[test]
fn a_store_whose_list_of_free_pages_names_a_page_in_use_loses_nothing() {
    let old = Old::new("anew-free");
    let mut bytes = old.bytes.clone();
    // The first page of the list of the free pages, and how many there are.
    let page = u32::try_from(old.root("differences")).expect("a page");
    bytes[32..36].copy_from_slice(&page.to_be_bytes());
    bytes[36..40].copy_from_slice(&1_u32.to_be_bytes());
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "a page in use is free");
    assert_eq!((said.kept.lost, said.changed, said.tables.len()), (0, 0, 0));
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// The newest row has another key, one bit up. No search finds it under its number, and the next event would get its place. Its
/// check says which change it is. So it is with a row in the middle, whose new key stands out of the order, and beside a page
/// that does not read, where the row is met more than once. A key behind the last change is one that nothing else names, so no
/// new file is made.
#[test]
fn a_row_under_another_key_stands_at_its_change_again() {
    let old = Old::new("anew-key");
    let leaves = leaves(&old.bytes, old.root("events"));
    for (change, bit) in [
        (old.gives.last, 2),
        (old.gives.last, 5),
        (34, 0),
        (34, 3),
        (34, 6),
    ] {
        for is_beside_a_lost_page in [false, true] {
            let what = format!("{change} with the bit {bit}, a lost page: {is_beside_a_lost_page}");
            let mut bytes = old.bytes.clone();
            bytes[change_of_row(&old.bytes, &leaves, change)] ^= 1 << bit;
            if is_beside_a_lost_page {
                let at = (old.pages["events"][1] - 1) * old.page_size();
                bytes[at..at + old.page_size()].fill(0);
            }
            std::fs::write(old.file(), &bytes).expect("the file is written");
            let (key, last) = (change ^ 1 << bit, old.gives.last);
            if key > last {
                let error = start(&old.home).expect_err("no new file is made");
                let why = format!("nothing proves the change {key}, ");
                assert!(error.to_string().contains(&why), "{what}: {error}");
                continue;
            }
            let opened = start(&old.home).expect("a new file is made");
            let said = renewed(&old, &bytes, &opened, &what);
            assert_eq!(said.changed, 0, "{what}");
            let gives = Gives::of(&opened.store);
            gives.holds_to(&old.gives, &what);
            assert_eq!(gives.last, old.gives.last, "{what}");
            assert!(gives.events.contains_key(&change), "{what}");
            assert_eq!(gives.lost.is_empty(), !is_beside_a_lost_page, "{what}");
            opened.store.close().expect("the store closes");
            std::fs::remove_file(&said.kept.file).expect("it goes");
        }
    }
}

/// A page of the events does not read, and the first row on the next one has the key of an earlier event. Only a walk from the end
/// of the table meets that row, and its check proves it. So it stands at its change again, and the other event stays where it is.
#[test]
fn a_row_that_only_a_walk_from_the_end_meets_is_not_lost() {
    let old = Old::new("anew-from-the-end");
    let size = old.page_size();
    let pages: Vec<(usize, usize)> = {
        let connection = Connection::open(old.file()).expect("it opens");
        let sql = "SELECT pageno, ncell FROM dbstat WHERE name = 'events' AND pagetype = 'leaf' ORDER BY path";
        let mut pages = connection.prepare(sql).expect("it reads");
        let pages = pages.query_map([], |row| Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?)));
        let pages = pages.expect("it reads").map(|page| page.expect("a page"));
        let number = |number| usize::try_from(number).expect("a small number");
        pages
            .map(|(page, cells)| (number(page), number(cells)))
            .collect()
    };
    let all: Vec<u64> = old.gives.events.keys().copied().collect();
    let (mut before, mut many) = (0, 0);
    for (page, cells) in &pages[..pages.len() - 1] {
        before += cells;
        let change = all[before];
        let lower = (0..7)
            .map(|bit| change ^ 1 << bit)
            .filter(|other| *other < change);
        let Some(other) = lower.filter(|other| all.contains(other)).min() else {
            continue;
        };
        let what = format!("{change} under the key {other}");
        let mut bytes = old.bytes.clone();
        bytes[change_of_row(&old.bytes, &leaves(&old.bytes, old.root("events")), change)] =
            u8::try_from(other).expect("a small one");
        bytes[(page - 1) * size..page * size].fill(0);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        let gives = Gives::of(&opened.store);
        gives.holds_to(&old.gives, &what);
        assert!(gives.events.contains_key(&change), "{what}");
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
        many += 1;
    }
    assert!(many > 2, "{many}");
}

/// The text of a row is lost, and its key is that of the event behind it. The event whose text proves the number has it, and the row
/// goes to the change that the index of the ids names, where it counts as lost.
#[test]
fn a_row_without_its_text_takes_the_number_of_no_other() {
    for (word, text) in [
        ("anew-torn", "''"),
        ("anew-torn-bytes", "CAST(x'ff' AS TEXT)"),
    ] {
        let old = Old::new(word);
        let all = &old.gives.events;
        let mut even = all.keys().copied().filter(|change| change % 2 == 0);
        let change = even.find(|change| *change > 20 && all.contains_key(&(change + 1)));
        let change = change.expect("two events, one behind the other");
        let connection = Connection::open(old.file()).expect("it opens");
        let sql = format!("UPDATE events SET text = {text} WHERE change = {change}");
        connection.execute_batch(&sql).expect("the text is lost");
        connection.close().expect("it closes");
        let mut bytes = std::fs::read(old.file()).expect("the file reads");
        let at = change_of_row(&bytes, &leaves(&bytes, old.root("events")), change);
        bytes[at] += 1;
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, text);
        assert_eq!(said.kept.lost, 1, "{text}");
        let gives = Gives::of(&opened.store);
        assert_eq!(gives.events.get(&(change + 1)), all.get(&(change + 1)));
        assert_eq!(gives.events.len() + 1, all.len(), "{text}");
    }
}

/// The text of an event that came again is lost, its row has the key of another one, and the index of the ids is of before. It names
/// the change that the event left. The row does not go there: the log holds no event at that change any more.
#[test]
fn a_row_without_its_text_goes_to_no_change_that_its_event_left() {
    let old = Old::new("anew-torn-again");
    let all = &old.gives.events;
    let connection = Connection::open(old.file()).expect("it opens");
    let sql = "SELECT m.change, e.change FROM moved m JOIN events e ON e.id = m.id WHERE m.change > 1 ORDER BY m.change LIMIT 1";
    let row = connection.query_row(sql, [], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
    });
    let (left, change) = row.expect("an event that came again");
    let (left, change) = (left.unsigned_abs(), change.unsigned_abs());
    let sql = format!("UPDATE events SET text = '' WHERE change = {change}");
    connection.execute_batch(&sql).expect("the text is lost");
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(old.file()).expect("the file reads");
    change_an_entry(&old, &mut bytes, change, left);
    let mut others = (0..7).map(|bit| change ^ 1 << bit);
    let other = others.find(|other| all.contains_key(other));
    let at = change_of_row(&bytes, &leaves(&bytes, old.root("events")), change);
    bytes[at] = u8::try_from(other.expect("another event")).expect("a small one");
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "a row at no change of its own");
    assert_eq!(said.kept.lost, 1);
    let gives = Gives::of(&opened.store);
    gives.holds_to(&old.gives, "a row at no change of its own");
    assert!(!gives.lost.contains_key(&left), "{:?}", gives.lost);
}

/// The newest events are lost with their checks, and the row of the store knows nothing of them: a disk kept the pages of the
/// indexes alone. The next event stands behind every number that an index names, so that no number is given twice.
#[test]
fn no_number_is_given_twice_where_the_newest_events_are_lost() {
    let old = Old::new("anew-number");
    // The store goes on for three events.
    let opened = start(&old.home).expect("it opens");
    assert!(opened.renewed.is_none());
    let mut store = opened.store;
    let mut new = texts().split_off(TEXTS);
    new.truncate(3);
    assert_eq!(new.len(), 3);
    store.append(new.clone()).expect("the texts are taken");
    let (then, last) = (Gives::of(&store), number(&store, "SELECT last FROM store"));
    assert_eq!(last, old.gives.last + 3);
    store.close().expect("the store closes");
    let written = std::fs::read(old.file()).expect("the file reads");
    let (size, now) = (old.page_size(), pages_of(&old.file()));
    let (ids, kinds) = ("sqlite_autoindex_events_1", "events_of_kind");
    for named in [&[ids, kinds][..], &[ids], &[kinds]] {
        // Every page but those of one index or two is the one of before, and a page of another table is lost.
        let mut bytes = old.bytes.clone();
        for page in named.iter().flat_map(|index| &now[*index]).copied() {
            let at = (page - 1) * size;
            if bytes.len() < at + size {
                bytes.resize(at + size, 0);
            }
            bytes[at..at + size].copy_from_slice(&written[at..at + size]);
        }
        let at = (old.root("differences") - 1) * size;
        bytes[at..at + size].fill(0);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let index = named[0];
        if named.len() == 1 {
            // What an index alone names is not believed and not given again: no new file is made, and the store of a test was not closed.
            let error = start(&old.home).expect_err("the start does as before");
            let says = error.to_string();
            assert!(
                says.contains("nothing proves the change"),
                "{index}: {says}"
            );
            assert!(std::fs::read(old.file()).expect("it reads") == bytes);
            continue;
        }
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, index);
        let gives = Gives::of(&opened.store);
        assert_eq!(gives.events, old.gives.events, "{index}");
        assert_eq!((gives.last, gives.missing), (last, 0), "{index}");
        let lost: Vec<u64> = gives.lost.keys().copied().collect();
        assert_eq!(lost, [last - 2, last - 1, last], "{index}: each counts");
        assert_eq!(said.kept.lost, 3, "{index}");
        let mut store = opened.store;
        let made = store
            .append(new.clone())
            .expect("the texts are taken again");
        for made in &made {
            let (Appended::New(position) | Appended::Replaced { position, .. }) = made else {
                // An id that the index names is the one of a lost event, whose place nothing takes.
                assert!(index.starts_with("sqlite"), "{index}: {made:?}");
                continue;
            };
            assert!(position.change().get() > then.last, "{index}: {made:?}");
        }
        store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// Of a commit of one event the table of the events alone reached the disk, and SQLite refuses its row. No read gives it, and the table names its
/// change, so no new file is made.
#[test]
fn a_last_row_that_is_refused_ends_the_making() {
    let old = Old::new("anew-last-row");
    let text = texts().split_off(TEXTS).swap_remove(0);
    let mut store = start(&old.home).expect("it opens").store;
    store.append(vec![text]).expect("the text is taken");
    store.close().expect("the store closes");
    let next = old.gives.last + 1;
    let (mut bytes, size) = (old.bytes.clone(), old.page_size());
    let written = std::fs::read(old.file()).expect("it reads");
    let leaves = leaves(&written, old.root("events"));
    let key = change_of_row(&written, &leaves, next);
    bytes.resize(written.len(), 0);
    // The first page says how long the file is.
    let now = pages_of(&old.file());
    for page in now["events"].iter().chain(&now["sqlite_schema"]) {
        let of_page = (page - 1) * size..page * size;
        bytes[of_page.clone()].copy_from_slice(&written[of_page]);
    }
    // The length of its head, which stands behind its key.
    bytes[key + 1] = 0x7f;
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let error = start(&old.home)
        .expect_err("no new file is made")
        .to_string();
    let why = format!("nothing proves the change {next}, which the page ");
    assert!(error.contains(&why), "{error}");
}

/// Each tree of the schema that names changes, with the change of each of its rows or entries in their order.
pub(super) const NAMING: [(&str, &str); 12] = [
    (
        "changes",
        "SELECT change FROM changes NOT INDEXED ORDER BY change",
    ),
    (
        "events",
        "SELECT change FROM events NOT INDEXED ORDER BY change",
    ),
    (
        "sqlite_autoindex_events_1",
        "SELECT change FROM events INDEXED BY sqlite_autoindex_events_1 ORDER BY id",
    ),
    (
        "events_of_kind",
        "SELECT change FROM events INDEXED BY events_of_kind ORDER BY kind, change",
    ),
    (
        "events_of_run",
        "SELECT change FROM events INDEXED BY events_of_run WHERE run IS NOT NULL ORDER BY run, change",
    ),
    (
        "events_of_session",
        "SELECT change FROM events INDEXED BY events_of_session WHERE session IS NOT NULL ORDER BY session, change",
    ),
    (
        "events_again",
        "SELECT change FROM events INDEXED BY events_again WHERE first < change ORDER BY change",
    ),
    ("moved", "SELECT change FROM moved ORDER BY id, change"),
    ("pruned", "SELECT at FROM pruned ORDER BY at"),
    ("latest", "SELECT at FROM latest ORDER BY least"),
    ("removed", "SELECT at FROM removed ORDER BY id"),
    (
        "folded_groups",
        "SELECT change FROM folded_groups ORDER BY mark, \"group\"",
    ),
];

/// The bytes of a store after one commit of many rows into every tree that names changes.
fn filled_up(old: &Old) -> Vec<u8> {
    let last = old.gives.last;
    let connection = Connection::open(old.file()).expect("it opens");
    // The ids, the runs and the sessions come in no order, as their indexes are walked by them. A leaf holds no row of before
    // and the new ones are many, so each tree has leaves between others.
    let fills = format!(
        "PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON; PRAGMA wal_autocheckpoint = 0; BEGIN;
        CREATE TEMP TABLE new AS WITH RECURSIVE n(change) AS (SELECT {last} + 1 UNION ALL SELECT change + 1 FROM n WHERE change < {last} + 1500)
            SELECT change, CAST(substr('0123456789abcdef' || change, -16) AS BLOB) AS id, CAST(substr('0123456789abcdef' || (change * 7919 % 1500), -16) AS BLOB) AS mixed FROM n;
        INSERT INTO changes SELECT change, change * 65537 % 4294967296 FROM new;
        INSERT INTO events (change, id, first, kind, run, session, unread, text) SELECT change, mixed, change - 1, 'kind.' || (change * 7919 % 1500), mixed, mixed, 1, 'a text of an event' FROM new;
        INSERT INTO moved (id, change) SELECT mixed, change FROM new;
        INSERT INTO pruned SELECT change, change - 1 FROM new;
        INSERT INTO latest SELECT change - 1, change FROM new;
        INSERT INTO removed SELECT mixed, change FROM new;
        INSERT INTO folded_groups SELECT 1, mixed, change, 1, '[]' FROM new;
        COMMIT;"
    );
    connection
        .execute_batch(&fills)
        .expect("the rows are written");
    connection.close().expect("it closes");
    std::fs::read(old.file()).expect("it reads")
}

/// Of one commit into every tree the head of the file and a part of ONE tree reached the disk: the pages over its leaves and
/// one leaf, that leaf alone, or the pages over them alone. SQLite gives of that what it finds a way to, and mostly not the
/// leaf. Each leaf of each tree in turn names changes behind the last one, so no start gives one of them again without a word.
#[test]
fn no_leaf_of_any_tree_names_a_change_unseen() {
    let old = Old::new("anew-each-leaf");
    let (last, size) = (old.gives.last.cast_signed(), old.page_size());
    let written = filled_up(&old);
    let whole = old.home.folder().join("whole.db");
    std::fs::write(&whole, &written).expect("the file is written");
    let connection = Connection::open(&whole).expect("it opens");
    let mut trees = connection
        .prepare(
            "SELECT pageno, pagetype = 'leaf', ncell FROM dbstat WHERE name = ?1 ORDER BY path",
        )
        .expect("it reads");
    let is_told = |pages: &[usize], names: i64, what: &str| {
        let mut bytes = old.bytes.clone();
        bytes.resize(written.len(), 0);
        for page in pages.iter().chain(&[1]) {
            let of_page = (page - 1) * size..page * size;
            bytes[of_page.clone()].copy_from_slice(&written[of_page]);
        }
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        // The store of a test was not closed, so a start that makes no new file ends.
        let Ok(opened) = start(&old.home) else {
            return;
        };
        let said = renewed(&old, &bytes, &opened, what);
        let gives = Gives::of(&opened.store);
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
        assert!(gives.last.cast_signed() >= names, "{what}: {}", gives.last);
        assert!(said.kept.lost > 0, "{what}: the lost events are told");
    };
    for (tree, sql) in NAMING {
        let pages = trees.query_map([tree], |row| {
            let number = |at| row.get::<_, i64>(at).map(super::at);
            Ok((number(0)?, row.get::<_, bool>(1)?, number(2)?))
        });
        let pages: Vec<(usize, bool, usize)> =
            (pages.and_then(Iterator::collect)).expect("the pages read");
        let mut changes = connection.prepare(sql).expect("it reads");
        let changes = changes.query_map([], |row| row.get::<_, i64>(0));
        let changes: Vec<i64> = (changes.and_then(Iterator::collect)).expect("the tree reads");
        type Pages<'a> = Vec<&'a (usize, bool, usize)>;
        let (leaves, over): (Pages<'_>, Pages<'_>) =
            pages.iter().partition(|(_, is_leaf, _)| *is_leaf);
        let over: Vec<usize> = over.iter().map(|(page, ..)| *page).collect();
        let (mut from, mut name_one) = (0, 0);
        for (page, _, many) in leaves {
            let names = changes[from..from + many].iter().copied().max();
            // An index has an entry of its own between two leaves.
            from += many + usize::from(written[(page - 1) * size] == 10);
            let Some(names) = names.filter(|names| *names > last) else {
                continue;
            };
            name_one += 1;
            is_told(
                &[&over[..], &[*page]].concat(),
                names,
                &format!("{tree}: the page {page} and those over it"),
            );
            is_told(&[*page], names, &format!("{tree}: the page {page} alone"));
        }
        assert!(name_one > 2, "{tree}: {name_one} leaves");
        is_told(
            &over,
            last + 1,
            &format!("{tree}: the pages over the leaves"),
        );
    }
}

/// The trees of [`NAMING`] whose rows stand in the order of their numbers.
const IN_ORDER: [&str; 4] = ["changes", "events", "pruned", "latest"];

/// The greatest change among some that SQLite gives of a tree of [`NAMING`]. Of one whose rows stand in the order of their numbers it is
/// the last one: a greater one before it is known to be garbled.
pub(super) fn greatest_given(
    connection: &Connection,
    (tree, sql): (&str, &str),
    among: std::ops::Range<u64>,
) -> Option<u64> {
    let walk = |sql: &str| {
        let mut changes = connection.prepare(sql).expect("it reads");
        let mut changes = changes.query([]).expect("the walk begins");
        let mut given = Vec::new();
        while let Ok(Some(row)) = changes.next() {
            let change = damaged::number_of(row, 0).ok().flatten();
            given.extend(change.and_then(|change| u64::try_from(change).ok()));
        }
        given
    };
    let mut changes = walk(sql);
    if let Some(last) = (changes.last().copied()).filter(|_| IN_ORDER.contains(&tree)) {
        let behind = walk(&format!("{sql} DESC"));
        let mut behind = behind.into_iter().take_while(|change| *change != last);
        let is_last = behind.all(|change| change > last);
        changes = Vec::from_iter(is_last.then_some(last));
    }
    (changes.into_iter())
        .filter(|change| among.contains(change))
        .max()
}

/// A disk garbles some bytes at the head of a cell of a tree that names changes, in a page over others or in a leaf, or a sector of an
/// index. What SQLite gives of it then may have any number of columns, and it takes the change from where one stands in a row that is whole. It
/// gives none that the pages do not name, but for the number of a garbled row of a table before one that reads: the rows stand in the
/// order of their numbers, so that one is known to be wrong.
#[test]
fn sqlite_gives_no_later_change_than_the_pages_name() {
    const SECTOR: usize = 512;
    let old = Old::new("anew-garbled-trees");
    let (written, size) = (filled_up(&old), old.page_size());
    let (pages, file) = (pages_of(&old.file()), old.file());
    let puts = |at: usize, bytes: &[u8]| {
        use std::io::Seek as _;
        let mut file = (std::fs::OpenOptions::new().write(true).open(&file)).expect("it opens");
        let at = u64::try_from(at).expect("a place");
        file.seek(std::io::SeekFrom::Start(at))
            .expect("it is as long");
        file.write_all(bytes).expect("it is written");
    };
    // The rows of the filled store are behind this one, and no store had more changes than a file has room for.
    let last = old.gives.last + 1_500;
    let later = last + 1..written.len() as u64 / 4;
    let two = |at: usize| usize::from(written[at]) << 8 | usize::from(written[at + 1]);
    let mut drawn = DefaultHasher::new();
    let mut draw = || {
        1.hash(&mut drawn);
        drawn.finish()
    };
    for (tree, sql) in NAMING {
        let is_in_order = IN_ORDER.contains(&tree);
        let mut given = 0;
        for round in 0..120 {
            let mut one_of = |many: usize| usize::try_from(draw() >> 32).expect("32 bits") % many;
            let of_tree = &pages[tree];
            // A row of a table is not believed where one behind it reads, so mostly the last one changes there.
            let is_last = is_in_order && round % 3 > 0;
            let which = if is_last {
                of_tree.len() - 1
            } else {
                one_of(of_tree.len())
            };
            let page = (of_tree[which] - 1) * size;
            let (at, many, most) = match round % 3 {
                0 if !is_in_order => (page + one_of(size / SECTOR) * SECTOR, SECTOR, u8::MAX),
                _ => {
                    let places = page + if written[page] < 8 { 12 } else { 8 };
                    let cells = two(page + 3);
                    let cell = if is_last { cells - 1 } else { one_of(cells) };
                    let cell = page + two(places + 2 * cell);
                    // A number that is longer than a byte has the highest bit, and the kinds of a whole number are small ones.
                    let at = (cell + one_of(8)).min(page + size - 1);
                    (at, 1 + one_of(3), if is_last { u8::MAX } else { 0x0f })
                }
            };
            let garbage = (0..many).map(|_| draw().to_le_bytes()[0] & most);
            let garbage = garbage.take(page + size - at).collect::<Vec<_>>();
            puts(at, &garbage);
            let connection = Connection::open(&file).expect("it opens");
            let greatest = greatest_given(&connection, (tree, sql), later.clone());
            let trees = pages::Trees::of(&connection).expect("the schema reads");
            connection.close().expect("it closes");
            let named = pages::latest(&file, &trees).expect("it reads").latest;
            let named = named.and_then(|named| u64::try_from(named.change).ok());
            assert!(
                named >= greatest,
                "{tree}, {at}, {many}: {named:?}, {greatest:?}"
            );
            given += usize::from(greatest.is_some());
            puts(at, &written[at..at + garbage.len()]);
        }
        assert!(given > 0, "{tree}: SQLite gives a later change");
    }
}

/// Every column of the schema that holds a whole number, or has the name of one that holds a change, is asked for a change
/// behind the last one, or stands here with the reason why it is not. Where one that is asked names such a change alone, no new
/// file is made, so the change is not given again. Each index that holds a change is asked as well. What a later migration adds
/// is held to the same.
#[test]
fn each_column_that_names_a_change_is_asked() {
    // The rows of the events go into their indexes too: `the_newest_events_stay_where_their_checks_and_the_last_change_are_lost`.
    let asked = [
        ("events", "change", None),
        ("changes", "change", Some("INTO changes VALUES (?1, 1)")),
        (
            "moved",
            "change",
            Some("INTO moved (id, change) VALUES (zeroblob(16), ?1)"),
        ),
        ("pruned", "at", Some("INTO pruned VALUES (?1, 1)")),
        ("latest", "at", Some("INTO latest VALUES (1, ?1)")),
        (
            "removed",
            "at",
            Some("INTO removed VALUES (zeroblob(16), ?1)"),
        ),
        (
            "folded_groups",
            "change",
            Some("INTO folded_groups VALUES (1, zeroblob(16), ?1, 1, '[]')"),
        ),
    ];
    let others: [(&str, &[&str], &str); 16] = [
        ("store", &["last"], "what the others are held against"),
        (
            "events",
            &["first"],
            "no later one than the change of its row",
        ),
        ("pruned", &["least"], "one before the change of its row"),
        ("latest", &["least"], "one before the change of its row"),
        ("changes", &["check"], "a check"),
        (
            "folded_groups",
            &["check", "mark"],
            "a check, and a number of a mark",
        ),
        ("folded_marks", &["number"], "a number of a mark"),
        ("folded_keys", &["mark"], "a number of a mark"),
        (
            "folded_data",
            &["mark", "form", "size"],
            "a mark, and the form of a stream",
        ),
        ("folded_rows", &["mark", "at", "ended"], "a mark, and times"),
        (
            "folded_rows",
            &["data_start", "data_length"],
            "a place in a stream",
        ),
        (
            "events",
            &["at", "version", "unread"],
            "a time, a version and a yes or no",
        ),
        (
            "store",
            &["one", "held", "unread", "clean"],
            "a count, or a yes or no",
        ),
        (
            "store",
            &["replaced", "kept_out", "refused", "contested"],
            "a count",
        ),
        ("differences", &["count", "parts"], "a count"),
        ("bodies", &["size", "removed"], "a size, and a yes or no"),
    ];
    let old = Old::new("anew-names-a-change");
    let connection = Connection::open(old.file()).expect("it opens");
    let given = |sql: &str, of: [&str; 2]| -> BTreeSet<(String, String)> {
        let mut given = connection.prepare(sql).expect("it reads");
        let given = given.query_map(of, |row| Ok((row.get(0)?, row.get(1)?)));
        (given.and_then(Iterator::collect)).expect("the schema reads")
    };
    let named = (asked.iter().map(|(table, column, _)| (*table, *column))).chain(
        (others.iter()).flat_map(|(table, columns, _)| columns.iter().map(|of| (*table, *of))),
    );
    let named: BTreeSet<_> = named
        .map(|(table, column)| (table.to_owned(), column.to_owned()))
        .collect();
    let numbers = "SELECT m.name, c.name FROM sqlite_schema m JOIN pragma_table_info(m.name) c WHERE m.type = 'table' AND (c.type NOT IN (?1, ?2) OR c.name IN ('change', 'at'))";
    assert_eq!(given(numbers, ["TEXT", "BLOB"]), named);
    // An index holds its own columns and the key of the table, which for a table without one of its own is the number of the row.
    let holds = "SELECT l.name, '' FROM pragma_index_list(?1) l JOIN pragma_index_xinfo(l.name) x JOIN pragma_table_list(?1) t WHERE (l.origin <> 'pk' OR NOT t.wr) AND (x.name = ?2 OR x.cid = -1 AND EXISTS (SELECT 1 FROM pragma_table_info(?1) c WHERE c.name = ?2 AND c.pk))";
    let mut trees = BTreeSet::new();
    for (table, column, _) in asked {
        trees.insert(table.to_owned());
        trees.extend(
            given(holds, [table, column])
                .into_iter()
                .map(|(index, _)| index),
        );
    }
    assert_eq!(trees, NAMING.map(|(tree, _)| tree.to_owned()).into());
    assert_eq!(trees, pages::TREES.map(|(tree, _)| tree.to_owned()).into());
    connection.close().expect("it closes");
    let (last, next) = (old.gives.last, old.gives.last + 1);
    let puts = |sql: &str, change: i64| {
        std::fs::write(old.file(), &old.bytes).expect("the file is written");
        let connection = Connection::open(old.file()).expect("it opens");
        connection
            .execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON")
            .expect("the settings");
        let put = connection.execute(&format!("INSERT {sql}"), [change]);
        assert_eq!(put.expect("the row is written"), 1);
        connection.close().expect("it closes");
        let mut bytes = std::fs::read(old.file()).expect("it reads");
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
    };
    for (table, _, sql) in asked {
        let Some(sql) = sql else { continue };
        puts(sql, next.cast_signed());
        let error = start(&old.home)
            .expect_err("no new file is made")
            .to_string();
        let page = old.root(table);
        let why = format!(
            "nothing proves the change {next}, which the page {page} of the file names behind the last one, {last}"
        );
        assert!(error.contains(&why), "{table}: {error}");
    }
    // No store gave a number for which the file has no room, so it stops no making.
    puts("INTO folded_groups VALUES (1, x'07', ?1, 1, '[]')", 1 << 40);
    let opened = start(&old.home).expect("a new file is made");
    assert!(opened.renewed.is_some());
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// The disk kept the pages of the newest events and lost those of their checks and of the row of the store, for one write and
/// for many. The events read, so the new file gives them, and the list of its changes has no gap.
#[test]
fn the_newest_events_stay_where_their_checks_and_the_last_change_are_lost() {
    for writes in [1, 12] {
        let old = Old::new("anew-newest");
        let mut store = start(&old.home).expect("it opens").store;
        let more = texts().split_off(TEXTS);
        let (new, next) = more.split_at(3 * writes);
        for of_a_write in new.chunks(3) {
            (store.append(of_a_write.to_vec())).expect("the texts are taken");
        }
        store.close().expect("the store closes");
        let (mut bytes, size) = (
            std::fs::read(old.file()).expect("the file reads"),
            old.page_size(),
        );
        for page in old.pages["changes"].iter().chain(&old.pages["store"]) {
            let at = (page - 1) * size;
            bytes[at..at + size].copy_from_slice(&old.bytes[at..at + size]);
        }
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        let what = format!("{writes} writes");
        let said = renewed(&old, &bytes, &opened, &what);
        assert_eq!(said.kept.lost, 0, "{what}");
        let gives = Gives::of(&opened.store);
        let newest: Vec<(u64, String)> = (old.gives.last + 1..).zip(new.iter().cloned()).collect();
        let given = gives
            .events
            .iter()
            .filter(|(change, _)| **change > old.gives.last);
        let given: Vec<(u64, String)> = given
            .map(|(change, text)| (*change, text.clone()))
            .collect();
        assert_eq!(given, newest, "{what}");
        assert_eq!(
            gives.events.len(),
            old.gives.events.len() + new.len(),
            "{what}"
        );
        assert_eq!(
            said.tables,
            ["changes", "store"],
            "nothing proves the texts, and the store knew no such change"
        );
        // The next one comes behind them, and every later start gives all of them.
        let mut store = opened.store;
        let appended = store
            .append(vec![next[0].clone()])
            .expect("the text is taken");
        let behind = old.gives.last + 1 + new.len() as u64;
        assert!(
            matches!(&appended[..], [Appended::New(position)] if position.change().get() == behind),
            "{what}: {appended:?}"
        );
        store.close().expect("the store closes");
        let found = backup::check(&old.file(), Depth::Full).expect("it is checked");
        assert_eq!(found.problems, [""; 0], "{what}");
        assert!(found.damaged.is_empty(), "{what}");
        let again = start(&old.home).expect("it opens");
        assert!(again.renewed.is_none(), "{what}");
        let gives = Gives::of(&again.store);
        assert_eq!(gives.events.get(&behind), Some(&next[0]), "{what}");
        assert_eq!(
            gives.events.len(),
            old.gives.events.len() + new.len() + 1,
            "{what}"
        );
    }
}

/// The table of the bodies is lost. The next opening removes a file that no row names, so each file gets its row again, after
/// a stop of each kind.
#[test]
fn no_body_is_removed_where_the_table_of_the_bodies_is_lost() {
    for table in ["bodies", "bodies_owed"] {
        let old = Old::new("anew-bodies");
        let bytes = old.without(old.root(table));
        // The sync of the body is owed in the new file, so the opening holds the body to its hash.
        let (file, owed) = (old.file(), std::sync::Arc::new(std::sync::Mutex::new(None)));
        let seen = std::sync::Arc::clone(&owed);
        points::once_at(Point::AnewMoved, move || {
            let connection = Connection::open(&file).expect("it opens");
            let many =
                connection.query_row("SELECT count(*) FROM bodies_owed", [], |row| row.get(0));
            *seen.lock().expect("the count") = Some(many.expect("it reads"));
        });
        let opened = start(&old.home).expect("a new file is made");
        assert_eq!(*owed.lock().expect("the count"), Some(1_i64), "{table}");
        let said = renewed(&old, &bytes, &opened, table);
        assert_eq!((said.kept.lost, said.tables), (0, vec![table]));
        assert_eq!(Gives::of(&opened.store), old.gives);
        for _ in 0..2 {
            let held = Blobs::get(&opened.store, &old.body);
            assert_eq!(held.expect("the body is there"), BODY, "{table}");
        }
        opened.store.close().expect("the store closes");
        let again = start(&old.home).expect("it opens").store;
        let held = Blobs::get(&again, &old.body);
        assert_eq!(held.expect("the body is there"), BODY, "{table}");
    }
}

/// One bit of a reference in the table of the bodies changed. Its file has no row any more then, and gets one, so the sweep after a
/// crash leaves it.
#[test]
fn a_body_whose_reference_changed_keeps_its_file() {
    let old = Old::new("anew-reference");
    let mut bytes = old.bytes.clone();
    let (size, reference) = (old.page_size(), old.body.as_str().as_bytes());
    for page in &old.pages["bodies"] {
        let page = &mut bytes[(page - 1) * size..page * size];
        let at = (page.windows(reference.len())).position(|part| part == reference);
        page[at.expect("the row of the body") + reference.len() - 1] ^= 1;
    }
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "the reference");
    opened.store.close().expect("the store closes");
    let again = start(&old.home).expect("it opens").store;
    let held = Blobs::get(&again, &old.body);
    assert_eq!(held.expect("the body is there"), BODY);
}

/// More events are lost than a person can look through: a page above the leaves does not read. Nothing is written for them, at
/// the first start or a later one, and the start does with the file what it did before.
#[test]
fn no_new_file_is_written_where_too_many_events_are_lost() {
    let home = Home::new("anew-too-many").expect("a home of the kit");
    let mut store = start(&home).expect("a new store opens").store;
    store.append(texts()).expect("the texts are taken");
    let before = Gives::of(&store);
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let connection = Connection::open(&file).expect("it opens");
    let above = "SELECT i.pageno FROM dbstat i WHERE i.name = 'events' AND i.pagetype = 'internal' AND i.path <> '/' AND (SELECT sum(l.ncell) FROM dbstat l WHERE l.name = 'events' AND l.pagetype = 'leaf' AND l.path GLOB i.path || '*') BETWEEN 1001 AND ?1 LIMIT 1";
    let most = i64::try_from(before.events.len()).expect("a small number") - 1;
    let page = connection.query_row(above, [most], |row| row.get::<_, i64>(0));
    let page = usize::try_from(page.expect("a page above many events")).expect("a page");
    let size = connection.query_row("PRAGMA page_size", [], |row| row.get::<_, i64>(0));
    let size = usize::try_from(size.expect("the size")).expect("a small number");
    connection.close().expect("it closes");
    for is_clean in STOPS.iter().copied() {
        let mut bytes = std::fs::read(&file).expect("the file reads");
        bytes[(page - 1) * size..page * size].fill(0);
        std::fs::write(&file, &bytes).expect("the file is written");
        stopped(&file, is_clean);
        let bytes = std::fs::read(&file).expect("the file reads");
        let begun = points::visits(Point::AnewBegun);
        let why = "events do not read, more than a person can look through";
        for _ in 0..2 {
            match start(&home) {
                Ok(opened) => {
                    assert!(is_clean);
                    let left = opened.left.expect("it says so");
                    assert!(left.why.contains(why), "{}", left.why);
                    opened.store.close().expect("the store closes");
                }
                Err(error) => {
                    assert!(!is_clean && error.to_string().contains(why), "{error}");
                    assert!(std::fs::read(&file).expect("it reads") == bytes);
                }
            }
            let part = std::fs::metadata(home.folder().join(PART)).expect("the reason is kept");
            assert!(part.len() < 20_000, "{} bytes", part.len());
        }
        assert_eq!(
            points::visits(Point::AnewBegun),
            begun,
            "nothing is written"
        );
    }
}

/// The names of the runs are claimed by the starts in the log, and so they are again where their table is lost.
#[test]
fn the_names_of_the_runs_are_claimed_again_where_their_table_is_lost() {
    let old = Old::new("anew-names");
    let names = |store: &SqliteStore| -> Vec<(Vec<u8>, String, Vec<u8>)> {
        let sql = "SELECT project, name, run FROM names ORDER BY project, name";
        let mut names = store.connection.prepare(sql).expect("it reads");
        let names = names.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        names.and_then(Iterator::collect).expect("the names read")
    };
    let opened = start(&old.home).expect("it opens");
    let before = names(&opened.store);
    assert!(!before.is_empty());
    opened.store.close().expect("the store closes");
    for name in old
        .pages
        .keys()
        .filter(|name| *name == "names" || name.contains("_names_"))
    {
        let bytes = old.without(old.root(name));
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, name);
        assert_eq!(names(&opened.store), before, "{name}");
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// An event that was lost before keeps the mark of what is left of it, so the yes of a person to it holds in the new file.
#[test]
fn an_event_that_was_lost_before_keeps_its_mark_in_the_new_file() {
    let marks = |store: &SqliteStore| {
        Gives::of(store);
        let lost = store.damaged_rows().lost().into_iter();
        lost.map(|(row, mark)| (row.change.get(), mark))
            .collect::<BTreeMap<_, _>>()
    };
    for harm in [
        Harm::Cut,
        Harm::NoUtf8,
        Harm::Empty,
        Harm::OtherId,
        Harm::Letter,
    ] {
        let old = Old::new("anew-marks");
        let connection = Connection::open(old.file()).expect("it opens");
        harm.done(&connection, 17);
        connection.close().expect("it closes");
        let opened = start(&old.home).expect("it opens");
        assert!(
            opened.renewed.is_none(),
            "{harm:?}: SQLite calls nothing damaged"
        );
        let before = marks(&opened.store);
        assert!(before.contains_key(&17), "{harm:?}");
        opened.store.close().expect("the store closes");
        stopped(&old.file(), false);
        let mut bytes = std::fs::read(old.file()).expect("the file reads");
        let size = old.page_size();
        bytes[(old.root("differences") - 1) * size..][..size].fill(0);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        renewed(&old, &bytes, &opened, &format!("{harm:?}"));
        assert_eq!(marks(&opened.store), before, "{harm:?}");
    }
}

/// A file of an older build is looked at first: the new one is made with the schema that the old one has, and then it is
/// raised as any other, with the copy before the migration.
#[test]
fn a_damaged_file_of_an_older_schema_is_made_anew_and_then_raised() {
    for known in 1..schema::MIGRATIONS.len() {
        let old = Old::with("anew-older", &schema::MIGRATIONS[..known]);
        let what = format!("the schema {known}");
        let bytes = old.without(old.root("differences"));
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        assert_eq!(said.kept.lost, 0, "{what}");
        let raised = opened.migrated.as_ref();
        let raised = raised.unwrap_or_else(|| panic!("{what}: it is raised"));
        assert_eq!(raised.from as usize, known, "{what}");
        assert_eq!(Gives::of(&opened.store), old.gives, "{what}");
    }
}

/// A file of a newer build is refused before anybody looks at it, damaged or not, and stays as it was.
#[test]
fn a_damaged_file_of_a_newer_schema_is_refused_and_left_as_it_was() {
    let old = Old::new("anew-newer");
    let bytes = old.without(old.root("differences"));
    let refused = start_with(&old.home, &schema::MIGRATIONS[..1], Pause::none());
    assert!(matches!(refused, Err(OpenError::Schema(_))), "{refused:?}");
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
}

/// What holds the file is no damage of it: the start refuses it as busy, and touches nothing.
#[test]
fn a_damaged_file_that_another_program_holds_is_left_as_it_was() {
    let old = Old::new("anew-busy");
    old.without(old.root("differences"));
    let other = Connection::open(old.file()).expect("it opens");
    other
        .execute_batch(
            "PRAGMA locking_mode = EXCLUSIVE; BEGIN IMMEDIATE; UPDATE store SET last = last;",
        )
        .expect("the other program writes");
    let refused = start(&old.home);
    assert!(matches!(refused, Err(OpenError::Busy(_))), "{refused:?}");
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    assert!(!old.home.folder().join(PART).exists());
    other.execute_batch("ROLLBACK").expect("it ends");
    drop(other);
    let opened = start(&old.home).expect("a new file is made then");
    assert!(opened.renewed.is_some());
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// Where the new file does not come about, the start refuses the old one as damaged with the reason, and it stays what it was.
#[test]
fn a_damaged_file_is_refused_with_the_reason_where_no_new_one_is_made() {
    let old = Old::new("anew-reason");
    let bytes = old.without(old.root("differences"));
    let refused = |word: &str| {
        let error = start(&old.home).expect_err("the store is refused");
        let OpenError::Damaged { file, problems } = &error else {
            panic!("the file is damaged: {error:?}");
        };
        assert_eq!(file, &old.file());
        assert!(
            problems.len() > 1,
            "what SQLite found, and the reason: {problems:?}"
        );
        let said = error.to_string();
        // What to do hangs on the reason, and the command that says it is named alone.
        assert!(said.contains(word), "{said}");
        assert!(
            said.ends_with(". `hive db check` says what to do") && !said.contains("backup"),
            "{said}"
        );
        assert!(
            std::fs::read(old.file()).expect("it reads") == bytes,
            "{word}"
        );
    };
    // The name of the new file is taken by a folder.
    let part = old.home.folder().join(PART);
    std::fs::create_dir(&part).expect("a folder");
    refused("is not removed");
    std::fs::remove_dir(&part).expect("it goes");
    // Two old files lie there already.
    let others: Vec<PathBuf> = (["2026-05-01T00-00-00Z-lost-0", "2026-05-02T00-00-00Z-lost-3"]
        .into_iter())
    .map(|name| old.home.folder().join(format!("{KEPT}{name}")))
    .collect();
    for other in &others {
        std::fs::write(other, b"an old file").expect("a file");
    }
    refused("2 files of damaged stores are kept");
    // The store of a test was not closed, and after a clean stop the start goes on with the file.
    for runs in STOPS.iter().copied() {
        let (problems, why, for_now) = match next_start(&old.file(), runs) {
            NextStart::Refuses {
                problems,
                why,
                for_now,
            } if !runs => (problems, why, for_now),
            NextStart::GoesOn(left) if runs => (left.problems, left.why, left.for_now),
            other => panic!("whoever asks is told so: {other:?}"),
        };
        assert!(
            for_now,
            "once one of them is away, a start makes a new file"
        );
        assert!(!problems.is_empty());
        assert!(
            why.starts_with("2 files of damaged stores are kept"),
            "{why}"
        );
    }
    let there = kept(old.home.folder()).expect("the home reads");
    assert_eq!(
        there.iter().map(|kept| kept.lost).collect::<Vec<_>>(),
        [0, 3]
    );
    std::fs::remove_file(&others[0]).expect("it goes");
    // What a start left that stopped is no more than a part.
    std::fs::write(&part, b"the half of a file").expect("a part");
    let opened = start(&old.home).expect("a new file is made");
    assert_eq!(kept(old.home.folder()).expect("the home reads").len(), 2);
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// A program that holds the database so that no other file takes its name: on Windows a scanner or a copy. Each try waits for the
/// pause, and after the last one the old file has its one name, as before.
#[cfg(windows)]
#[test]
fn a_file_that_a_program_holds_keeps_its_name_after_the_last_try() {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    let old = Old::new("anew-held");
    let bytes = old.without(old.root("differences"));
    // It lets others read and write, and nobody move it: FILE_SHARE_READ and FILE_SHARE_WRITE.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(old.file())
        .expect("the file opens");
    let tries = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&tries);
    let pause = Pause::new(move |_| {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    let error = start_with(&old.home, schema::MIGRATIONS, pause).expect_err("it is refused");
    assert!(
        error.to_string().contains("does not take the name"),
        "{error}"
    );
    assert_eq!(tries.load(Ordering::Relaxed), moving::MOVE_TRIES - 1);
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    drop(held);
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "after it let go");
}

/// The new file is gone as it is to take the name. The start refuses the store, the old file has its one name as before, and
/// the next start makes a new one.
#[test]
fn a_move_that_fails_leaves_the_old_file_no_second_name() {
    let old = Old::new("anew-not-moved");
    let bytes = old.without(old.root("differences"));
    let part = old.home.folder().join(PART);
    points::once_at(Point::AnewKept, move || {
        std::fs::remove_file(&part).expect("the new file goes");
    });
    let error = start(&old.home).expect_err("it is refused");
    let said = error.to_string();
    assert!(said.contains("does not take the name"), "{said}");
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "the next start");
}

/// A program lets the file go between two tries, and the start goes on.
#[cfg(windows)]
#[test]
fn a_file_that_a_program_lets_go_between_two_tries_is_made_anew() {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::sync::{Arc, Mutex};
    let old = Old::new("anew-let-go");
    let bytes = old.without(old.root("differences"));
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(old.file());
    let held = Arc::new(Mutex::new((0, Some(held.expect("the file opens")))));
    let pause = Pause::new(move |_| {
        let mut held = held.lock().expect("no test ends with it");
        held.0 += 1;
        if held.0 == 3 {
            held.1 = None;
        }
    });
    let opened = start_with(&old.home, schema::MIGRATIONS, pause).expect("a new file is made");
    renewed(&old, &bytes, &opened, "after the third try");
}

/// After a stop at work the last events lie in the journal alone. The new file holds them, and the old one is kept with its
/// journal, both as they were found.
#[test]
fn a_store_whose_process_ended_is_made_anew_with_what_its_journal_holds() {
    for (table, at) in [("differences", 0), ("events", 2)] {
        let old = Old::new("anew-journal");
        let pair = Pair::of(&old, Some(old.pages[table][at]));
        let says = next_start(&old.file(), false);
        assert!(matches!(says, NextStart::MakesAnew(_)), "{table}: {says:?}");
        assert!(
            pair.is_at(&old.file()),
            "{table}: a look leaves both as they were"
        );
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &pair.file, &opened, table);
        assert!(
            pair.is_at(&said.kept.file),
            "{table}: both are kept as they were"
        );
        assert_eq!(said.kept.journal(), Some(beside(&said.kept.file, JOURNAL)));
        let gives = Gives::of(&opened.store);
        gives.holds_to(&pair.gives, table);
        assert_eq!(gives.last, pair.gives.last, "{table}");
        assert_eq!(said.kept.lost, gives.lost.len() as u64, "{table}");
        if table == "differences" {
            assert_eq!(gives, pair.gives);
        }
        opened.store.close().expect("the store closes");
        assert!(!beside(&old.file(), JOURNAL).exists(), "{table}");
        let again = start(&old.home).expect("it opens");
        assert!(again.renewed.is_none(), "{table}");
        assert_eq!(Gives::of(&again.store), gives, "{table}");
    }
}

/// SQLite reads a journal up to the first part that does not hold, and says nothing of what stands behind it. The pages there
/// name changes all the same, so the events of them count as lost.
#[test]
fn the_events_behind_a_damaged_part_of_the_journal_count_as_lost() {
    let old = Old::new("anew-journal-part");
    let mut pair = Pair::of(&old, Some(old.root("differences")));
    // One bit of the first page that the journal holds.
    pair.journal[100] ^= 1;
    pair.lies_in(&old);
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &pair.file, &opened, "the journal");
    assert!(pair.is_at(&said.kept.file));
    let (gives, lost) = (Gives::of(&opened.store), pair.gives.last - old.gives.last);
    assert!(lost > 0);
    assert_eq!((said.kept.lost, gives.last), (lost, pair.gives.last));
    assert_eq!(gives.events, old.gives.events);
}

/// The bytes of a journal before each of its pages.
const BEFORE: usize = 24;

/// The power goes while a commit writes its pages, so the journal ends before the one that ends it. SQLite gives the log of before, and
/// nothing is damaged by that. A page that holds no event is lost beside it, and a
/// new file is made: none of those events is lost, and the next ones get their numbers.
#[test]
fn the_events_of_a_commit_that_never_ended_are_not_lost() {
    let old = Old::new("anew-unended");
    let pair = Pair::of(&old, Some(old.root("differences")));
    let page = old.page_size();
    for (pages, ends_in_one) in [(1, false), (2, true)] {
        let mut journal = pair.journal.clone();
        journal.truncate(journal.len() - pages * (BEFORE + page) + usize::from(ends_in_one) * page);
        std::fs::write(old.file(), &old.bytes).expect("the file is written");
        std::fs::write(beside(&old.file(), JOURNAL), &journal).expect("it is written");
        let opened = start(&old.home).expect("it opens");
        assert!(opened.renewed.is_none(), "nothing of it is damaged");
        let before = Gives::of(&opened.store);
        opened.store.close().expect("the store closes");
        assert_eq!(before.last, pair.gives.last - 1);
        let torn = Pair {
            file: pair.file.clone(),
            journal,
            gives: before,
        };
        torn.lies_in(&old);
        let mut opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &torn.file, &opened, "the journal ends");
        assert_eq!((said.kept.lost, said.cut, said.unended), (0, 0, 1));
        assert_eq!(said.tables, ["differences"]);
        assert_eq!(Gives::of(&opened.store), torn.gives);
        let text = texts().split_off(TEXTS).swap_remove(8);
        let taken = opened.store.append(vec![text]).expect("it is taken");
        let Appended::New(position) = &taken[0] else {
            panic!("{taken:?}");
        };
        assert_eq!(position.change().get(), pair.gives.last);
        opened.store.close().expect("the store closes");
        std::fs::remove_file(said.kept.journal().expect("its journal")).expect("it goes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// A page of the last commit does not hold in the journal. Whether that one ended before the store stopped, nobody can tell. Its number is given
/// to no other event, no loss counts of which nothing could ever be said, and the opening says that a commit may have been cut. No later
/// start and no check finds anything.
#[test]
fn a_commit_that_may_have_been_cut_keeps_its_number_and_counts_as_no_loss() {
    let old = Old::new("anew-cut");
    let mut pair = Pair::of(&old, Some(old.root("differences")));
    let page = old.page_size();
    let last = pair.journal.len() - page;
    for (at, bytes) in [
        (last, 1),
        (last - 8, BEFORE),
        (last - BEFORE, BEFORE + page),
    ] {
        let whole = pair.journal.clone();
        let hurt = pair.journal.len().min(at + bytes);
        pair.journal[at..hurt]
            .iter_mut()
            .for_each(|byte| *byte ^= 0x55);
        pair.lies_in(&old);
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &pair.file, &opened, "the last commit");
        let gives = Gives::of(&opened.store);
        assert_eq!((said.kept.lost, said.cut, said.has_all()), (0, 1, false));
        let names = |table| said.tables.contains(&table);
        assert!(!names("changes") && !names("store"), "{:?}", said.tables);
        assert_eq!(
            (gives.last, gives.held),
            (pair.gives.last, pair.gives.held - 1)
        );
        assert_eq!((gives.lost.len(), gives.missing), (0, 0));
        opened.store.close().expect("the store closes");
        let found = backup::check(&old.file(), Depth::Full).expect("the check runs");
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        let mut again = start(&old.home).expect("it opens");
        assert!(again.renewed.is_none());
        assert_eq!(Gives::of(&again.store), gives);
        let text = texts().split_off(TEXTS).swap_remove(8);
        let taken = again.store.append(vec![text]).expect("it is taken");
        let Appended::New(position) = &taken[0] else {
            panic!("{taken:?}");
        };
        assert_eq!(position.change().get(), pair.gives.last + 1);
        let gives = Gives::of(&again.store);
        assert_eq!((gives.lost.len(), gives.missing), (0, 0));
        again.store.close().expect("the store closes");
        std::fs::remove_file(said.kept.journal().expect("its journal")).expect("it goes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
        pair.journal = whole;
    }
}

/// The old file may go where the new one has all of it, and each thing that it lacks or may lack keeps it.
#[test]
fn a_new_file_has_all_only_where_nothing_is_missing() {
    let whole = Renewed {
        problems: vec!["a page is lost".to_owned()],
        kept: Kept {
            at: Timestamp::MIN,
            lost: 0,
            file: PathBuf::from("hive.db"),
        },
        was_closed: false,
        held: 5,
        changed: 0,
        tables: Vec::new(),
        cut: 0,
        unended: 0,
        ends_open: false,
    };
    assert!(whole.has_all());
    let lacks = |lack: fn(&mut Renewed)| {
        let mut said = whole.clone();
        lack(&mut said);
        !said.has_all()
    };
    assert!(lacks(|said| said.kept.lost = 1), "an event");
    assert!(lacks(|said| said.cut = 1), "a commit");
    assert!(lacks(|said| said.unended = 1), "one without its end");
    assert!(
        lacks(|said| said.ends_open = true),
        "one that names nothing"
    );
    assert!(lacks(|said| said.changed = 1), "a text");
    assert!(lacks(|said| said.tables.push("accepted")), "a table");
}

/// As many changes as a person can look through may have been cut, and no more: a garbled number in such a part would leave out millions.
#[test]
fn no_more_changes_are_left_out_than_a_person_can_look_through() {
    let old = Old::new("anew-cut-far");
    let mut pair = Pair::of(&old, Some(old.root("differences")));
    let (page, whole) = (old.page_size(), pair.journal.clone());
    for (beyond, is_made) in [(1_000, true), (1_001, false)] {
        // A page of the checks with one far behind them, and nothing says that it is of a commit that ended.
        let other = old.home.folder().join("other.db");
        let connection = Connection::open(&other).expect("it opens");
        let far = pair.gives.last + beyond;
        let puts = format!(
            "PRAGMA page_size = {page}; CREATE TABLE changes (change INTEGER PRIMARY KEY, c INTEGER); INSERT INTO changes VALUES ({far}, 1);"
        );
        connection.execute_batch(&puts).expect("it is written");
        connection.close().expect("it closes");
        let bytes = std::fs::read(&other).expect("it reads");
        std::fs::remove_file(&other).expect("it goes");
        pair.journal.clone_from(&whole);
        // SQLite draws the number of a round, and this page is of no older one, whatever that is.
        let round = [16, 17, 18, 19].map(|at| whole[at]);
        let later = u32::from_be_bytes(round).wrapping_add(1).to_be_bytes();
        let before = [&[0xff; 8][..], &later, &[0xff; 12]].concat();
        pair.journal.extend(&before);
        pair.journal.extend(&bytes[page..2 * page]);
        pair.lies_in(&old);
        match start(&old.home) {
            Ok(opened) => {
                assert!(is_made, "{beyond}");
                let said = renewed(&old, &pair.file, &opened, "the end of the journal");
                let gives = Gives::of(&opened.store);
                assert_eq!((said.cut, said.kept.lost), (beyond, 0));
                assert_eq!((&gives.events, gives.last), (&pair.gives.events, far));
                opened.store.close().expect("the store closes");
                std::fs::remove_file(said.kept.journal().expect("its journal")).expect("it goes");
                std::fs::remove_file(&said.kept.file).expect("it goes");
            }
            Err(error) => {
                assert!(!is_made, "{beyond}: {error}");
                let why = format!("name the change {far}, {beyond} behind the last one");
                assert!(error.to_string().contains(&why), "{error}");
            }
        }
    }
}

/// The journal beside a file may be another one: that of another store, an older one, or the one that a daemon left whose process ended,
/// before a backup was put back. Or it is its own, which was put into the file already and was damaged since. The two are no store, and the
/// file gives its events by itself. A new file that lacks one of them, or that is of the other store, is not made. The start says why and how
/// the file is opened without that journal, and it is whole then.
#[test]
fn a_journal_that_is_not_that_of_the_file_takes_no_event_from_it() {
    let old = Old::new("anew-journals");
    let read = |file: &Path| std::fs::read(file).expect("it reads");
    let journal = beside(&old.file(), JOURNAL);
    // The store goes on, one commit after the other, and its journal begins anew between two of them.
    let mut store = start(&old.home).expect("it opens").store;
    let mut more = texts().split_off(TEXTS).into_iter();
    let mut takes = |store: &mut SqliteStore, many: usize| {
        for text in more.by_ref().take(many) {
            store.append(vec![text]).expect("the text is taken");
        }
    };
    takes(&mut store, 20);
    let older = read(&journal);
    let begins = "PRAGMA wal_checkpoint(TRUNCATE)";
    (store.connection.query_row(begins, [], |_| Ok(()))).expect("it begins anew");
    takes(&mut store, 40);
    let later = read(&journal);
    store.close().expect("the store closes");
    let now = read(&old.file());
    let other = {
        let home = Home::new("anew-journals-other").expect("a home of the kit");
        let clock = SimulatedClock::new("2026-05-04T03:02:01.000Z".parse().expect("a time"));
        let made = draw(&clock, &SeededEntropy::new(99)).expect("a seeded source never fails");
        let mut store = SqliteStore::open_for_a_test(home.folder(), made)
            .expect("another store opens")
            .store;
        for (at, text) in texts().into_iter().take(TEXTS + 30).enumerate() {
            if at == TEXTS {
                (store.connection.query_row(begins, [], |_| Ok(()))).expect("it begins anew");
            }
            store.append(vec![text]).expect("the text is taken");
        }
        let journal = read(&beside(&home.folder().join(FILE), JOURNAL));
        store.close().expect("the store closes");
        journal
    };
    let (mut refused, mut by_their_pages) = (0, 0);
    let page = (old.root("differences") - 1) * old.page_size();
    // Every page of this one is in the file. SQLite lays the older pages before its end, or before the damaged part, over those.
    let cut = later[..later.len() / 2].to_vec();
    let mut damaged = later.clone();
    (damaged[later.len() / 2..][..512].iter_mut()).for_each(|byte| *byte ^= 0x55);
    for (what, file, wrong) in [
        ("another store", &old.bytes, &other),
        ("another store, later", &now, &other),
        ("an older one", &now, &older),
        ("a backup that was put back", &old.bytes, &later),
        ("its own, cut short", &now, &cut),
        ("its own, with a damaged part", &now, &damaged),
    ] {
        let _ = std::fs::remove_file(&journal);
        std::fs::write(old.file(), file).expect("the file is written");
        let whole = start(&old.home).expect("it opens");
        assert!(whole.renewed.is_none());
        let alone = Gives::of(&whole.store);
        whole.store.close().expect("the store closes");
        // Damaged beside that, and whole by itself: SQLite finds the two damaged then, or it takes them for one store. Where the head is damaged
        // as well, or says more pages than the file has, SQLite does not take the file by itself, and its pages say what it has.
        for hurt in [Hurt::Page, Hurt::Nothing, Hurt::Head, Hurt::Short] {
            let is_hurt = hurt != Hurt::Nothing;
            let mut pair = Pair {
                file: file.clone(),
                journal: wrong.clone(),
                gives: alone.clone(),
            };
            if is_hurt {
                pair.file[page..page + old.page_size()].fill(0);
            }
            match hurt {
                Hurt::Nothing | Hurt::Page => {}
                Hurt::Head => pair.file[..16].fill(0),
                Hurt::Short => says_more_pages(&mut pair.file),
            }
            pair.lies_in(&old);
            let error = match start(&old.home) {
                Ok(opened) if opened.renewed.is_none() => {
                    assert!(!is_hurt, "{what}");
                    drop(opened);
                    continue;
                }
                Ok(opened) => {
                    let gives = Gives::of(&opened.store);
                    for (change, text) in &pair.gives.events {
                        assert_eq!(gives.events.get(change), Some(text), "{what}: {change}");
                    }
                    opened.store.close().expect("the store closes");
                    remove_the_old_ones(&old);
                    continue;
                }
                Err(error) => error.to_string(),
            };
            if matches!(hurt, Hurt::Head | Hurt::Short) {
                let is_told = error.contains("does not seem to be the journal of");
                by_their_pages += usize::from(is_told);
                let goes = error.contains("The file does not open without a journal");
                assert!(
                    goes == is_told && !error.contains("out of the home"),
                    "{what}: {error}"
                );
                assert!(pair.is_at(&old.file()), "{what}: both stay as they were");
                continue;
            }
            let words = "does not seem to be the journal of";
            assert!(error.contains(words), "{what}: {error}");
            let is_another = error.contains("it is the file of another store");
            if is_hurt {
                refused += 1;
                assert_eq!(is_another, what.starts_with("another"), "{what}: {error}");
            }
            assert!(pair.is_at(&old.file()), "{what}: both stay as they were");
            // As the words say: the journal goes to another folder.
            std::fs::remove_file(&journal).expect("it goes");
            let opened = start(&old.home).expect("it opens without it");
            assert_eq!(opened.renewed.is_some(), is_hurt, "{what}");
            assert_eq!(Gives::of(&opened.store).events, pair.gives.events, "{what}");
            opened.store.close().expect("the store closes");
            remove_the_old_ones(&old);
        }
    }
    assert!(refused >= 5, "{refused} of the six take events away");
    assert!(
        by_their_pages >= 8,
        "{by_their_pages} of twelve are told by their pages"
    );
}

/// What is damaged of a file beside the journal of another one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hurt {
    Nothing,
    Page,
    Head,
    Short,
}

/// The head of a file says one page more than it has, as where a checkpoint did not end. SQLite does not take it without its journal.
fn says_more_pages(file: &mut [u8]) {
    let pages = u32::from_be_bytes([file[28], file[29], file[30], file[31]]);
    file[28..32].copy_from_slice(&(pages + 1).to_be_bytes());
}

/// The journal has the first page of the file, since each commit by which the file grows writes it, so a damaged head costs nothing beside
/// it. SQLite does not take the file by itself then, nor one that is shorter than its head says. That is no reason against a new file, which
/// has every event.
#[test]
fn a_file_that_sqlite_takes_with_its_journal_alone_is_made_anew() {
    let old = Old::new("anew-head");
    let pair = Pair::of(&old, Some(old.root("differences")));
    let size = old.page_size();
    for which in [None, Some(0..16), Some(0..512), Some(0..size), Some(16..18)] {
        let mut hurt_too = Pair {
            file: pair.file.clone(),
            journal: pair.journal.clone(),
            gives: pair.gives.clone(),
        };
        match &which {
            None => says_more_pages(&mut hurt_too.file),
            Some(head) => hurt_too.file[head.clone()].fill(0),
        }
        hurt_too.lies_in(&old);
        let none = alone(&old.file()).and_then(|alone| {
            let alone = alone.expect("a journal is there");
            unless_absent(alone.prepare(TEXT_AT)).map(|text| text.is_none())
        });
        assert!(
            none.expect("it is asked"),
            "{which:?}: SQLite does not take it"
        );
        let says = next_start(&old.file(), false);
        assert!(
            matches!(says, NextStart::MakesAnew(_)),
            "{which:?}: {says:?}"
        );
        let opened = start(&old.home).unwrap_or_else(|error| panic!("{which:?}: {error}"));
        let said = renewed(&old, &hurt_too.file, &opened, "the head");
        assert_eq!(
            (said.kept.lost, said.cut, said.unended),
            (0, 0, 0),
            "{which:?}"
        );
        assert_eq!(Gives::of(&opened.store), pair.gives, "{which:?}");
        opened.store.close().expect("the store closes");
        remove_the_old_ones(&old);
    }
}

/// A commit of hooks is answered before it is on the disk. After a loss of power the journal ends in the pages of it that got there, or what an
/// older round left stands behind them. Their events stand nowhere else, so nobody is told that the old file and its journal may go, also where
/// no page of it says that there was an event.
#[test]
fn a_commit_without_its_end_keeps_the_old_file() {
    let old = Old::many("anew-power", 1_500);
    let (size, journal) = (old.page_size(), beside(&old.file(), JOURNAL));
    let mut more = texts().split_off(1_500).into_iter();
    let mut store = start(&old.home).expect("it opens").store;
    for text in more.by_ref().take(12) {
        store.append(vec![text]).expect("the text is taken");
    }
    let begins = "PRAGMA wal_checkpoint(RESTART)";
    (store.connection.query_row(begins, [], |_| Ok(()))).expect("it begins anew");
    (store.append(more.by_ref().take(1).collect())).expect("the text is taken");
    let before = (
        Gives::of(&store),
        std::fs::read(&journal).expect("it reads"),
    );
    (store.append(more.take(6).collect())).expect("the texts are taken");
    let gives = Gives::of(&store);
    let whole = std::fs::read(&journal).expect("it reads");
    let mut file = std::fs::read(old.file()).expect("it reads");
    store.close().expect("the store closes");
    let pages = |journal: &[u8]| -> Vec<Vec<u8>> {
        let (pages, _) = journal[32..].split_at(journal.len() - 32);
        pages.chunks(BEFORE + size).map(<[u8]>::to_vec).collect()
    };
    let (earlier, later) = (pages(&before.1), pages(&whole));
    assert_eq!(
        earlier.len(),
        later.len(),
        "pages of an older round stand behind it"
    );
    let last = (later.iter().zip(&earlier)).rposition(|(one, other)| one != other);
    let last = last.expect("the commit has pages");
    let first = (later.iter().zip(&earlier)).position(|(one, other)| one != other);
    let first = 32 + first.expect("the commit has pages") * (BEFORE + size);
    let in_journal: BTreeSet<_> = (later.iter())
        .map(|page| u32::from_be_bytes([page[0], page[1], page[2], page[3]]) as usize)
        .collect();
    let lost = (old.pages["events_of_kind"].iter()).find(|page| !in_journal.contains(page));
    let lost = (lost.expect("a page of the index") - 1) * size;
    file[lost..lost + size].fill(0);
    let end = 32 + last * (BEFORE + size);
    let mut older = whole.clone();
    older[end..end + BEFORE + size].copy_from_slice(&earlier[last]);
    let mut one_page = before.1.clone();
    one_page[first..first + BEFORE + size].copy_from_slice(&whole[first..first + BEFORE + size]);
    let mut garbled = before.1.clone();
    garbled[first..end].fill(0x55);
    let (before, journal) = before;
    for (what, journal, gives, unended, ends_open) in [
        ("whole", whole.clone(), &gives, 0, false),
        ("the stop is before it", journal, &before, 0, false),
        ("an older round behind it", older, &before, 6, true),
        ("the journal stops", whole[..end].to_vec(), &before, 6, true),
        (
            "in its last page",
            whole[..end + size].to_vec(),
            &before,
            6,
            true,
        ),
        ("its first page alone", one_page, &before, 0, true),
        ("no page of it holds", garbled, &before, 0, true),
    ] {
        let pair = Pair {
            file: file.clone(),
            journal,
            gives: gives.clone(),
        };
        pair.lies_in(&old);
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &pair.file, &opened, what);
        assert_eq!(
            (said.kept.lost, said.cut, said.unended),
            (0, 0, unended),
            "{what}"
        );
        assert!(said.tables.is_empty(), "{what}: {:?}", said.tables);
        assert_eq!(
            (said.ends_open, said.has_all()),
            (ends_open, !ends_open),
            "{what}"
        );
        assert_eq!(Gives::of(&opened.store), pair.gives, "{what}");
        opened.store.close().expect("the store closes");
        remove_the_old_ones(&old);
    }
}

/// The process is killed between two commits, and older rounds of the journal lie behind the last one. One of them was longer than the writer
/// keeps the file, which it cut in the middle of a commit and of a page. Nothing is missing, so the old file and its journal may go.
#[test]
fn a_stop_between_two_commits_lets_the_old_file_go() {
    let old = Old::many("anew-between", 1_500);
    let (size, journal) = (old.page_size(), beside(&old.file(), JOURNAL));
    let limit = checkpoint::LIMIT.unsigned_abs();
    let length = || std::fs::metadata(&journal).expect("it is there").len();
    let mut more = texts().split_off(1_500).into_iter();
    let mut store = start(&old.home).expect("it opens").store;
    let again = |store: &SqliteStore| {
        let begins = "PRAGMA wal_checkpoint(RESTART)";
        (store.connection.query_row(begins, [], |_| Ok(()))).expect("it begins anew");
    };
    let fills = format!(
        "CREATE TABLE fills (bytes BLOB); INSERT INTO fills VALUES (zeroblob({limit} + 65536))"
    );
    (store
        .connection
        .execute_batch(&format!("BEGIN; {fills}; COMMIT")))
    .expect("it is long");
    assert!(length() > limit);
    again(&store);
    (store.connection.execute_batch("DROP TABLE fills")).expect("it goes");
    assert_eq!(length(), limit, "the writer cut it");
    assert_ne!((limit - 32) % (BEFORE + size) as u64, 0, "in a page");
    for text in more.by_ref().take(3) {
        store.append(vec![text]).expect("the text is taken");
    }
    again(&store);
    (store.append(more.take(2).collect())).expect("the texts are taken");
    let gives = Gives::of(&store);
    let read = |file: &Path| std::fs::read(file).expect("it reads");
    let (mut file, journal) = (read(&old.file()), read(&journal));
    store.close().expect("the store closes");
    let in_journal: BTreeSet<_> = (journal[32..].chunks_exact(BEFORE + size))
        .map(|page| u32::from_be_bytes([page[0], page[1], page[2], page[3]]) as usize)
        .collect();
    let lost = (old.pages["events_of_kind"].iter()).find(|page| !in_journal.contains(page));
    let lost = (lost.expect("a page of the index") - 1) * size;
    file[lost..lost + size].fill(0);
    let pair = Pair {
        file,
        journal,
        gives,
    };
    pair.lies_in(&old);
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &pair.file, &opened, "between two commits");
    assert_eq!((said.kept.lost, said.cut, said.unended), (0, 0, 0));
    assert!(said.has_all() && !said.was_closed, "{said:?}");
    assert_eq!(Gives::of(&opened.store), pair.gives);
}

/// Two parts of a journal do not hold. Commits ended behind the first, so their events are lost ones, and behind the second nobody can tell.
#[test]
fn a_damaged_part_before_the_last_commit_and_one_in_it_are_told_apart() {
    let old = Old::new("anew-two-parts");
    let mut pair = Pair::of(&old, Some(old.root("differences")));
    let last = pair.journal.len() - old.page_size();
    for at in [100, last] {
        pair.journal[at] ^= 1;
    }
    pair.lies_in(&old);
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &pair.file, &opened, "two parts");
    let (gives, behind) = (Gives::of(&opened.store), pair.gives.last - old.gives.last);
    assert!(behind > 1);
    assert_eq!((said.kept.lost, said.cut, said.unended), (behind - 1, 1, 0));
    assert_eq!(said.held, pair.gives.held - 1);
    assert_eq!((gives.held, gives.last), (said.held, pair.gives.last));
    assert_eq!(gives.events, old.gives.events);
}

/// A change that no event took, as its commit may have been cut, stays one where the store is damaged once more: it is no lost event, and it
/// hides none.
#[test]
fn a_change_of_a_cut_commit_stays_one_in_the_next_new_file() {
    let old = Old::new("anew-cut-again");
    let mut pair = Pair::of(&old, Some(old.root("differences")));
    let last = pair.journal.len() - old.page_size();
    pair.journal[last] ^= 1;
    pair.lies_in(&old);
    let opened = start(&old.home).expect("a new file is made");
    assert_eq!(opened.renewed.expect("a new file").cut, 1);
    opened.store.close().expect("the store closes");
    remove_the_old_ones(&old);
    for goes_on in [false, true] {
        if goes_on {
            let mut store = start(&old.home).expect("it opens").store;
            let text = texts().split_off(TEXTS + 20).swap_remove(0);
            store.append(vec![text]).expect("the text is taken");
            store.close().expect("the store closes");
        }
        let whole = std::fs::read(old.file()).expect("it reads");
        for lost in [0, 1] {
            std::fs::write(old.file(), &whole).expect("the file is written");
            let page = pages_of(&old.file())["differences"][0];
            let connection = Connection::open(old.file()).expect("it opens");
            // The row goes with what every index says of it, and the number of the events stays.
            let goes = format!("DELETE FROM events WHERE change = 12 AND {lost}");
            connection.execute(&goes, []).expect("the row goes");
            connection.close().expect("it closes");
            stopped(&old.file(), false);
            let mut bytes = std::fs::read(old.file()).expect("it reads");
            bytes[(page - 1) * old.page_size()..page * old.page_size()].fill(0);
            std::fs::write(old.file(), &bytes).expect("the file is written");
            let opened = start(&old.home).expect("a new file is made");
            let said = renewed(&old, &bytes, &opened, "once more");
            assert_eq!(said.kept.lost, lost, "{goes_on}");
            opened.store.close().expect("the store closes");
            remove_the_old_ones(&old);
        }
        std::fs::write(old.file(), &whole).expect("the file is written");
    }
}

/// No new file is made for any reason that lies in the file. Where the file is whole without the journal beside it, the reason says that as
/// well, and how the file is opened then.
#[test]
fn a_reason_says_that_the_file_is_whole_without_its_journal() {
    let old = Old::new("anew-whole-alone");
    let pair = Pair::of(&old, None);
    let why = |stop: Stop| stop.refusal(&old.file()).why;
    let reason = || Stop::Why("a reason".to_owned());
    let said = why(reason());
    for words in [
        "a reason, and the file is whole without the journal beside it. So ",
        "hive.db-wal does not seem to be the journal of ",
        "stop Hive, copy the two to another folder, take ",
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    assert!(pair.is_at(&old.file()), "both stay as they were");
    assert_eq!(why(Stop::Now("the moment".to_owned())), "the moment");
    let said = why(Stop::Journal("the same".to_owned()));
    assert!(said.starts_with("the same. So "), "{said}");
    std::fs::remove_file(beside(&old.file(), JOURNAL)).expect("it goes");
    assert_eq!(why(reason()), "a reason", "no journal is there");
    let pair = Pair::of(&old, Some(old.root("differences")));
    assert_eq!(why(reason()), "a reason", "the file is damaged too");
    // A file in which nothing stands yet is whole for SQLite, and without its journal everything would be gone.
    std::fs::remove_file(old.file()).expect("it goes");
    let none = Connection::open(old.file()).expect("it opens");
    none.execute_batch("VACUUM").expect("it is written");
    none.close().expect("it closes");
    let file = std::fs::read(old.file()).expect("it reads");
    Pair { file, ..pair }.lies_in(&old);
    assert_eq!(why(reason()), "a reason", "the file holds no store");
}

/// The files of damaged stores that lie in the home go, with their journals.
fn remove_the_old_ones(old: &Old) {
    for kept in kept(old.home.folder()).expect("the home reads") {
        if let Some(journal) = kept.journal() {
            std::fs::remove_file(journal).expect("it goes");
        }
        std::fs::remove_file(&kept.file).expect("it goes");
    }
}

/// The file is asked without its journal by a name in which any letter may stand, and without one where none is there.
#[test]
fn a_file_is_asked_without_its_journal_whatever_its_name_is() {
    let home = Home::new("anew-alone").expect("a home of the kit");
    let folder = home.folder().join("a %41 #1 \u{e9}");
    std::fs::create_dir(&folder).expect("the folder is made");
    let file = folder.join("a %2e file;x=1&y.db");
    let writes = Connection::open(&file).expect("it opens");
    let goes =
        "PRAGMA journal_mode = WAL; CREATE TABLE events (change INTEGER PRIMARY KEY, text TEXT);
        INSERT INTO events VALUES (1, 'one'); PRAGMA wal_checkpoint(TRUNCATE);";
    writes.execute_batch(goes).expect("it is written");
    assert!(alone(&file).expect("it is asked").is_none());
    (writes.execute("INSERT INTO events VALUES (2, 'two')", [])).expect("it is written");
    let alone = alone(&file).expect("it opens").expect("a journal is there");
    let many = alone.query_row("SELECT count(*) FROM events", [], |row| {
        row.get::<_, i64>(0)
    });
    assert_eq!(many, Ok(1), "the second stands in the journal");
    assert_eq!(
        id_of(&alone).expect("it is asked"),
        None,
        "it has no such table"
    );
    assert!(alone.execute("DELETE FROM events", []).is_err());
}

/// What an opening says of a new file says whether the old one was closed. The mark of a close counts for nothing where its row
/// is older than the log.
#[test]
fn a_new_file_says_whether_the_old_one_was_closed() {
    let old = Old::new("anew-was-closed");
    let size = old.page_size();
    for is_clean in STOPS.iter().copied() {
        let mut bytes = old.without(old.root("differences"));
        stopped_as(&old, &mut bytes, is_clean);
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, "the mark");
        assert_eq!(said.was_closed, is_clean);
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
    let mut closed = old.bytes.clone();
    stopped_as(&old, &mut closed, true);
    let mut store = start(&old.home).expect("it opens").store;
    let text = texts().split_off(TEXTS).swap_remove(0);
    store.append(vec![text]).expect("the text is taken");
    store.close().expect("the store closes");
    let mut bytes = std::fs::read(old.file()).expect("it reads");
    let row = (old.root("store") - 1) * size..old.root("store") * size;
    bytes[row.clone()].copy_from_slice(&closed[row]);
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home);
    // Without a new file the start refuses it, as its row is older than the log.
    let opened = opened.expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "an older row");
    assert_eq!((said.was_closed, said.kept.lost), (false, 0));
    assert_eq!(Gives::of(&opened.store).last, old.gives.last + 1);
}

/// The variable that names the file which [`another_process`] asks for.
const ASKS_FOR: &str = "HIVE_ANEW_ASKS_FOR";

/// The other process of the test below. Run without the variable, it does nothing.
#[test]
#[ignore = "the other process of the test of the locks, which that test starts"]
fn another_process() {
    let Some(file) = std::env::var_os(ASKS_FOR) else {
        return;
    };
    let other = Connection::open(file).expect("it opens");
    other
        .busy_timeout(std::time::Duration::ZERO)
        .expect("no wait");
    // This checks the journal into the file and removes it, for which nobody else may have the file open.
    let took = other.pragma_update_and_check(None, "journal_mode", "DELETE", |row| {
        row.get::<_, String>(0)
    });
    let refused = took.expect_err("the file is held");
    assert_eq!(refused.sqlite_error_code(), Some(ErrorCode::DatabaseBusy));
}

/// Whether this process has a lock of SQLite on a file, by what the system says.
#[cfg(target_os = "linux")]
fn has_a_lock(file: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;

    let inode = std::fs::metadata(file).expect("it is there").ino();
    let (process, inode) = (std::process::id().to_string(), format!(":{inode}"));
    // The system gives the list in parts, and one of them lacks a lock where others are taken and go between two parts. So a list without
    // this one says nothing, and many of them do.
    (0..100).any(|_| {
        let locks = std::fs::read_to_string("/proc/locks").expect("the system lists its locks");
        locks.lines().any(|lock| {
            let of: Vec<&str> = lock.split_whitespace().collect();
            of.len() > 5 && of[1] == "POSIX" && of[4] == process && of[5].ends_with(&inode)
        })
    })
}

/// Where the disk does not give a part of the file, the look does not say that the file is damaged: a store that was closed opens, and what
/// is read next says so where it needs that part.
#[test]
fn a_read_that_fails_calls_no_file_damaged() {
    let old = Old::new("anew-not-given");
    stopped(&old.file(), true);
    let bytes = std::fs::read(old.file()).expect("it reads");
    let old = Old { bytes, ..old };
    let damaged = old.without(old.root("differences"));
    std::fs::write(old.file(), damaged).expect("the file is written");
    for (through, is_damaged) in [
        (Ok(()), true),
        (Err(io::Error::other("an error of the disk")), false),
    ] {
        let connection = looking(&old.file()).expect("it opens");
        let look = Look::on(
            &connection,
            &old.file(),
            schema::MIGRATIONS,
            Some(through),
            false,
        );
        let says = matches!(look, Err(OpenError::Damaged { .. }));
        assert_eq!(says, is_damaged);
        assert!(says || look.is_ok(), "the opening goes on");
    }
}

/// Two pages name a change far behind the last one, and none of those between has a row. Nobody can look through so many lost events, so no
/// new file is made, though the store counts none of them.
#[test]
fn a_proven_change_lifts_the_last_one_by_no_more_than_a_person_can_look_through() {
    let old = Old::new("anew-far-behind");
    for (beyond, is_made) in [(1_000, true), (1_001, false)] {
        std::fs::write(old.file(), &old.bytes).expect("the file is written");
        let connection = Connection::open(old.file()).expect("it opens");
        let far = old.gives.last + beyond;
        let puts = format!(
            "PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON; INSERT INTO changes VALUES ({far}, 1); INSERT INTO removed VALUES (zeroblob(16), {far});"
        );
        connection.execute_batch(&puts).expect("they are written");
        connection.close().expect("it closes");
        let mut bytes = std::fs::read(old.file()).expect("it reads");
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        match start(&old.home) {
            Ok(opened) => {
                assert!(is_made, "{beyond}");
                assert_eq!(Gives::of(&opened.store).last, far);
                opened.store.close().expect("the store closes");
                let said = opened.renewed.expect("a new file");
                std::fs::remove_file(&said.kept.file).expect("it goes");
            }
            Err(error) => {
                assert!(!is_made, "{beyond}: {error}");
                let why =
                    format!("{beyond} events do not read, more than a person can look through");
                assert!(error.to_string().contains(&why), "{error}");
            }
        }
    }
}

/// The look at a file that may be damaged reads it beside SQLite too, and does so before SQLite has it. So its lock on the file is there
/// until the look ends.
#[cfg(target_os = "linux")]
#[test]
fn a_look_at_the_file_keeps_its_lock() {
    let old = Old::new("anew-look");
    Pair::of(&old, Some(old.root("differences"))).lies_in(&old);
    let (file, looks) = (old.file(), points::visits(Point::AnewLooked));
    points::once_at(Point::AnewLooked, move || {
        assert!(has_a_lock(&file), "the lock on the file is there");
    });
    start(&old.home).expect("a new file is made");
    assert!(points::visits(Point::AnewLooked) > looks);
}

/// While a new file is made, no other process gets the old one for itself. On Linux and on macOS the locks of SQLite go with
/// the first handle on the file that this process closes, so everything that reads it beside SQLite does so before. The SQLite of
/// the other process here sees a lock on the index of the journal as well, and an older one would not, so Linux is asked for the
/// lock on the file itself.
#[test]
fn no_other_process_gets_the_old_file_while_a_new_one_is_made() {
    use std::process::{Command, Stdio};

    use hive_testkit::runner::process::{Ended, Group};

    let old = Old::new("anew-locks");
    let pair = Pair::of(&old, Some(old.root("differences")));
    for point in [Point::AnewBegun, Point::AnewWritten] {
        pair.lies_in(&old);
        let (file, asked) = (old.file(), Rc::new(RefCell::new(None)));
        let ended = Rc::clone(&asked);
        points::once_at(point, move || {
            #[cfg(target_os = "linux")]
            assert!(
                has_a_lock(&file),
                "{point:?}: the lock on the file is there"
            );
            let executable = std::env::current_exe().expect("the path of the test executable");
            let mut command = Command::new(executable);
            command
                .args([
                    "sqlite::anew::tests::another_process",
                    "--exact",
                    "--ignored",
                ])
                .env(ASKS_FOR, file);
            let mut group = Group::new();
            let place = group
                .start_with("other", command, Stdio::null(), Stdio::null())
                .expect("the process starts");
            let minute = std::time::Duration::from_secs(60);
            *ended.borrow_mut() = Some(group.end(place, minute).expect("the process ends"));
        });
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &pair.file, &opened, "beside another process");
        assert_eq!(
            asked.take(),
            Some(Ended::Exit(0)),
            "{point:?}: the lock holds"
        );
        assert!(pair.is_at(&said.kept.file), "{point:?}: as it was");
        opened.store.close().expect("the store closes");
        for file in [said.kept.journal(), Some(said.kept.file)] {
            let _ = file.map(std::fs::remove_file);
        }
    }
}

/// A file that is refused stays as it was, and its journal with it.
#[test]
fn a_store_that_is_refused_keeps_its_journal() {
    let old = Old::new("anew-journal-refused");
    let pair = Pair::of(&old, Some(old.root("differences")));
    for name in ["2026-05-01T00-00-00Z-lost-0", "2026-05-02T00-00-00Z-lost-3"] {
        let other = old.home.folder().join(format!("{KEPT}{name}"));
        std::fs::write(other, b"an old file").expect("a file");
    }
    let error = start(&old.home).expect_err("two are kept already");
    assert!(
        error
            .to_string()
            .contains("2 files of damaged stores are kept"),
        "{error}"
    );
    assert!(pair.is_at(&old.file()));
}

/// The process ends at each step of the change of the names, with a journal beside the old file and without one. The next start
/// gives every event, and the old file lies under one second name with its journal, both as they were found. So it does where somebody
/// removed the new file since.
#[test]
fn a_stop_at_any_step_of_the_names_loses_neither_the_store_nor_the_old_file() {
    let old = Old::new("anew-steps");
    let pair = Pair::of(&old, Some(old.root("differences")));
    let alone = old.without(old.root("differences"));
    for point in [
        Point::AnewSeen,
        Point::AnewAgain,
        Point::AnewWritten,
        Point::AnewNamed,
        Point::AnewKept,
        Point::AnewMoved,
    ] {
        for (has_journal, has_part) in [(true, true), (true, false), (false, true)] {
            let what = format!("{point:?}, with a journal: {has_journal}, a part: {has_part}");
            match has_journal {
                true => pair.lies_in(&old),
                false => std::fs::write(old.file(), &alone).expect("the file is written"),
            }
            points::once_at(point, || panic!("the process ends here"));
            let stopped =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(&old.home)));
            assert!(stopped.is_err(), "{what}");
            let is_moved = point == Point::AnewMoved;
            let journal = beside(&old.file(), JOURNAL);
            let has_its_own = has_journal && !is_moved && point != Point::AnewKept;
            assert_eq!(journal.exists(), has_its_own, "{what}");
            if is_moved || point == Point::AnewKept {
                let index = beside(&old.file(), INDEX);
                assert!(!index.exists(), "{what}: the index of the old journal");
            }
            if !has_part {
                let _ = std::fs::remove_file(old.home.folder().join(PART));
            }
            let opened = start(&old.home).expect("the store opens");
            assert_eq!(opened.renewed.is_some(), !is_moved, "{what}");
            let gives = if has_journal { &pair.gives } else { &old.gives };
            assert_eq!(&Gives::of(&opened.store), gives, "{what}");
            opened.store.close().expect("the store closes");
            let there = kept(old.home.folder()).expect("the home reads");
            let [kept] = &there[..] else {
                panic!("{what}: one old file is kept: {there:?}");
            };
            assert_eq!(kept.journal().is_some(), has_journal, "{what}");
            match has_journal {
                true => assert!(pair.is_at(&kept.file), "{what}"),
                false => assert!(
                    std::fs::read(&kept.file).expect("it reads") == alone,
                    "{what}"
                ),
            }
            for file in [Some(kept.file.clone()), kept.journal()]
                .into_iter()
                .flatten()
            {
                std::fs::remove_file(file).expect("it goes");
            }
            let left = old
                .names()
                .into_iter()
                .filter(|name| name.contains(".anew"));
            assert_eq!(left.collect::<Vec<_>>(), Vec::<String>::new(), "{what}");
        }
    }
}

/// One bit of an entry in the index of the ids names another change for an event, or the one of an event that is lost. The index
/// alone takes no event from its place, and no change is counted that the store did not make. Where the change is one behind the
/// last, nobody knows whether the store gave it, and where it is a later one that no event has, whether the event came again. No new file is
/// made then.
#[test]
fn a_changed_bit_in_the_index_of_the_ids_takes_no_event_away() {
    let old = Old::new("anew-entry");
    // Of another event only the check of its change is left.
    let without = |change: u64| {
        let without = Old::new("anew-entry-lost");
        let connection = Connection::open(without.file()).expect("it opens");
        let gone = connection.execute(
            "DELETE FROM events WHERE change = ?1",
            [change.cast_signed()],
        );
        assert_eq!(gone.expect("it is written"), 1);
        connection.close().expect("it closes");
        std::fs::read(without.file()).expect("it reads")
    };
    let size = old.page_size();
    let text = &old.gives.events[&13];
    let id: Uuid = field_of(text, "id").parse().expect("an id");
    let whole = (0..7).map(|bit| (bit, None));
    for (bit, lost) in whole.chain([(0, Some(12)), (1, Some(15))]) {
        let mut bytes = lost.map_or_else(|| old.bytes.clone(), without);
        // An entry holds the id and the number of the change behind it. A page of the lowest ones of an index begins with 10.
        let entry = [&id.as_bytes()[..], &[13]].concat();
        let mut pages = bytes.chunks_mut(size).filter(|page| page[0] == 10);
        let place = pages.find_map(|page| {
            let at = page.windows(entry.len()).position(|part| part == entry)?;
            Some(&mut page[at + entry.len() - 1])
        });
        *place.expect("an entry of the id") ^= 1 << bit;
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let what = format!("bit {bit}, a lost event: {lost:?}");
        let to = 13 ^ (1 << bit);
        if to > old.gives.last || lost == Some(15) {
            let error = start(&old.home).expect_err("no new file is made");
            let why = match lost {
                None => format!("nothing proves the change {to}"),
                Some(_) => "names the change 15 for an event that stands at 13".to_owned(),
            };
            assert!(error.to_string().contains(&why), "{what}: {error}");
            continue;
        }
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        let many = u64::from(lost.is_some());
        assert_eq!(
            (said.kept.lost, &said.tables[..]),
            (many, &[][..]),
            "{what}"
        );
        let mut whole = old.gives.events.clone();
        whole.retain(|change, _| Some(*change) != lost);
        assert_eq!(Gives::of(&opened.store).events, whole, "{what}");
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// A row whose text no longer is the one that came says the id of another event. That event keeps its place, and the one of the
/// row is lost.
#[test]
fn a_damaged_row_with_the_id_of_another_event_takes_no_place_of_it() {
    let old = Old::new("anew-id-of-another");
    let mut bytes = old.bytes.clone();
    let [text, other] = [13, 12].map(|change| old.gives.events[&change].clone());
    let [id, of_other] = [&text, &other].map(|text| {
        let id: Uuid = field_of(text, "id").parse().expect("an id");
        id.into_bytes()
    });
    let (size, mut rows) = (old.page_size(), 0);
    for page in bytes.chunks_mut(size).filter(|page| page[0] == 13) {
        let Some(at) = page
            .windows(text.len())
            .position(|part| part == text.as_bytes())
        else {
            continue;
        };
        page[at + text.len() / 2] ^= 0xFF;
        let before = page[..at].windows(16).rposition(|part| part == id);
        page[before.expect("the row names its id")..][..16].copy_from_slice(&of_other);
        rows += 1;
    }
    assert_eq!(rows, 1);
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "the id of another event");
    assert_eq!(said.kept.lost, 1);
    let gives = Gives::of(&opened.store);
    assert_eq!(gives.events.get(&12), Some(&other));
    let mut whole = old.gives.events.clone();
    whole.remove(&13);
    assert_eq!(gives.events, whole);
    let lost: Vec<u64> = gives.lost.keys().copied().collect();
    assert_eq!(lost, [13]);
}

/// The text of an event that came again is hurt, and the table of the notes is lost. The row says which change the event left
/// first, so one event is lost and not two.
#[test]
fn an_event_that_came_again_is_lost_once_where_the_notes_are_lost() {
    let old = Old::new("anew-once");
    let came = |(change, text): &(&u64, &String)| {
        let before = texts()
            .into_iter()
            .zip(1..)
            .find(|(before, _)| field_of(before, "id") == field_of(text, "id"));
        before.is_some_and(|(_, first)| first < **change)
    };
    let (change, text) = old
        .gives
        .events
        .iter()
        .find(came)
        .expect("one that came again");
    let mut bytes = old.without(old.root("moved"));
    let place = |bytes: &[u8]| {
        let mut parts = bytes.windows(text.len());
        parts.position(|part| part == text.as_bytes())
    };
    while let Some(at) = place(&bytes) {
        bytes[at + text.len() / 2] ^= 0xFF;
    }
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "no note is left");
    assert_eq!((said.kept.lost, &said.tables[..]), (1, &["moved"][..]));
    let gives = Gives::of(&opened.store);
    let lost: Vec<u64> = gives.lost.keys().copied().collect();
    assert_eq!(lost, [*change]);
}

/// An event came again twice, and a disk changed the note of the second of its changes into a number before the first, or the id
/// in the note of the first. The row says which was the first.
#[test]
fn a_changed_note_gives_an_event_no_other_first_change() {
    for is_of_the_id in [false, true] {
        a_note_changed(is_of_the_id);
    }
}

fn a_note_changed(is_of_the_id: bool) {
    let old = Old::new("anew-note");
    let text = texts().swap_remove(12);
    let mut store = start(&old.home).expect("it opens").store;
    // The lesser of two texts is kept.
    for with in ["Z", "Y"] {
        let text = text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}":1,"#), 1);
        store.append(vec![text]).expect("it comes again");
    }
    store.close().expect("the store closes");
    stopped(&old.file(), false);
    let firsts = |connection: &Connection| -> Vec<(i64, i64)> {
        let sql = "SELECT change, first FROM events ORDER BY change";
        let mut firsts = connection.prepare(sql).expect("it reads");
        let firsts = firsts.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        (firsts.and_then(Iterator::collect)).expect("the rows read")
    };
    let connection = Connection::open(old.file()).expect("it opens");
    let whole = firsts(&connection);
    let id: Uuid = field_of(&text, "id").parse().expect("an id");
    let sql = match is_of_the_id {
        false => {
            "UPDATE moved SET change = 2 WHERE id = ?1 AND change = (SELECT max(change) FROM moved WHERE id = ?1) AND change > 13"
        }
        true => "UPDATE moved SET id = zeroblob(16) WHERE id = ?1 AND change = 13",
    };
    let changed = connection.execute(sql, [&id.as_bytes()[..]]);
    assert_eq!(changed.expect("it is written"), 1);
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(old.file()).expect("it reads");
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    assert!(opened.renewed.is_some());
    assert_eq!(firsts(&opened.store.connection), whole);
}

/// The check of one change is lost, and the page of the store is older by one write. The checks that are left are as many as
/// the store says stand behind the gap, and each of them keeps its own number all the same.
#[test]
fn a_lost_check_shifts_no_other_where_the_last_change_is_an_older_one() {
    let old = Old::new("anew-shift");
    let mut store = start(&old.home).expect("it opens").store;
    store
        .append(vec![texts().swap_remove(TEXTS)])
        .expect("the text is taken");
    let whole = Gives::of(&store);
    store.close().expect("the store closes");
    let connection = Connection::open(old.file()).expect("it opens");
    (connection.pragma_update(None, "foreign_keys", false)).expect("a setting");
    let gone = connection.execute("DELETE FROM changes WHERE change = 40", []);
    assert_eq!(gone.expect("it is written"), 1);
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(old.file()).expect("it reads");
    let size = old.page_size();
    for page in &old.pages["store"] {
        let at = (page - 1) * size;
        bytes[at..at + size].copy_from_slice(&old.bytes[at..at + size]);
    }
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "a lost check");
    assert_eq!((said.kept.lost, said.changed), (0, 0));
    assert_eq!(Gives::of(&opened.store), whole);
    opened.store.close().expect("the store closes");
    let found = backup::check(&old.file(), Depth::Full).expect("it is checked");
    assert_eq!(found.problems, [""; 0]);
}

/// Appends one event after the other until the table of the events has another page of rows, and gives the bytes of the file with that
/// page, and those before.
fn with_another_leaf(
    old: &Old,
    more: &mut impl Iterator<Item = String>,
) -> (Vec<u8>, usize, Vec<u8>) {
    let root = old.root("events");
    let mut before = std::fs::read(old.file()).expect("it reads");
    loop {
        let mut store = start(&old.home).expect("it opens").store;
        let text = more.next().expect("a text");
        store.append(vec![text]).expect("the text is taken");
        store.close().expect("the store closes");
        let bytes = std::fs::read(old.file()).expect("it reads");
        let known = leaves(&before, root);
        let new = (leaves(&bytes, root).into_iter()).find(|page| !known.contains(page));
        if let Some(new) = new {
            return (bytes, new, before);
        }
        before = bytes;
    }
}

/// The page of some of the newest events does not read, and the pages of the checks and of the indexes are older ones, which name none of
/// them. Where no event stands behind them, the page over the leaves says that one did, as it names the last event of each page
/// but the last one, so no new file is made. Where others do, and the row of the store counts as many less, no event is known to be
/// missing, and the new file says of the table that a part of it is lost.
#[test]
fn a_page_of_the_events_that_does_not_read_is_told_where_no_event_is_missed() {
    let old = Old::new("anew-unknown");
    let size = old.page_size();
    let mut more = texts().split_off(TEXTS).into_iter();
    let (bytes, page, before) = with_another_leaf(&old, &mut more);
    let store = start(&old.home).expect("it opens").store;
    let next = Gives::of(&store).last;
    store.close().expect("the store closes");
    let of_page = |page: usize| (page - 1) * size..page * size;
    let damaged = |bytes: &[u8], current: &[&str]| {
        let mut bytes = bytes.to_vec();
        for (name, pages) in pages_of(&old.file()) {
            // The first page says how long the file is.
            let is_older = |of: &&usize| **of > 1 && *of * size <= before.len();
            for of in (pages.iter().filter(is_older)).filter(|_| !current.contains(&&name[..])) {
                bytes[of_page(*of)].copy_from_slice(&before[of_page(*of)]);
            }
        }
        bytes[of_page(page)].fill(0);
        bytes
    };
    std::fs::write(old.file(), damaged(&bytes, &["events"])).expect("the file is written");
    let error = (start(&old.home).expect_err("no new file is made")).to_string();
    let why = format!("nothing proves the change {next}, which the page ");
    assert!(error.contains(&why), "{error}");

    std::fs::write(old.file(), &bytes).expect("the file is written");
    let (whole, _, _) = with_another_leaf(&old, &mut more);
    let rows = &whole[of_page(page)][3..5];
    let rows = u16::from_be_bytes([rows[0], rows[1]]);
    let connection = Connection::open(old.file()).expect("it opens");
    let counts = connection.execute("UPDATE store SET held = held - ?1", [rows]);
    assert_eq!(counts, Ok(1));
    connection.close().expect("it closes");
    let whole = std::fs::read(old.file()).expect("it reads");
    let bytes = damaged(&whole, &["events", "store"]);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "a page beyond");
    assert_eq!(said.kept.lost, 0);
    assert!(said.may_lack_more(), "{said:?}");
    assert!(Gives::of(&opened.store).events.len() >= old.gives.events.len());
}

/// The pages of the checks and of the indexes are older than an event that came again. Its later row names the change at which the
/// event was first, and the old index of the ids names that change too, while that of the kinds names the later one. The later text is given
/// at its own change, and nothing counts as lost, with an older page of the notes as well. Where the page of the earlier row is there, both texts
/// read, and only the note of the change says which one the event left: without it no new file is made.
#[test]
fn a_later_row_says_itself_that_its_event_came_again() {
    for (is_there, has_note) in [(true, true), (true, false), (false, true), (false, false)] {
        let old = Old::new("anew-says-itself");
        let text = texts().swap_remove(12);
        let mut store = start(&old.home).expect("it opens").store;
        store.append(again(&text).to_vec()).expect("it comes again");
        let whole = Gives::of(&store);
        store.close().expect("the store closes");
        let mut bytes = std::fs::read(old.file()).expect("it reads");
        let size = old.page_size();
        let is_same = |(_, given): &(&u64, &String)| field_of(given, "id") == field_of(&text, "id");
        let (now, _) = whole.events.iter().find(is_same).expect("the event");
        let mut brings_back = |page: usize| {
            bytes[page * size..][..size].copy_from_slice(&old.bytes[page * size..][..size]);
        };
        // The first page says how long the file is.
        for (name, pages) in &old.pages {
            let stays = ["events", "events_of_kind", "sqlite_schema"].contains(&&name[..]);
            if !stays && (name != "moved" || !has_note) {
                pages.iter().for_each(|page| brings_back(page - 1));
            }
        }
        if is_there {
            let leaves = leaves(&old.bytes, old.root("events"));
            brings_back(change_of_row(&old.bytes, &leaves, 13) / size);
        }
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let what = format!("the earlier row: {is_there}, its note: {has_note}");
        let opened = start(&old.home);
        if is_there && !has_note {
            let error = opened.expect_err("both texts read").to_string();
            let why = "the new file lacks events that the old one gives: 1";
            assert!(error.contains(why), "{what}: {error}");
            assert!(std::fs::read(old.file()).expect("it reads") == bytes);
            continue;
        }
        let opened = opened.expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        let gives = Gives::of(&opened.store);
        assert_eq!(gives.events.get(now), whole.events.get(now), "{what}");
        assert!(
            gives.events.values().all(|given| *given != text),
            "{what}: the earlier text"
        );
        assert_eq!((said.kept.lost, gives.lost.len()), (0, 0), "{what}");
    }
}

/// Of a commit in which an event came again the page of the notes alone reached the disk. The note says that the event left its change, and
/// nothing says at which one it stands, whether its row is there or its page is lost. So no new file is made, and its later change is
/// given to no other event.
#[test]
fn a_note_of_an_event_that_stands_nowhere_else_ends_the_making() {
    for is_there in [true, false] {
        let old = Old::new("anew-note-alone");
        let text = texts().swap_remove(12);
        let mut store = start(&old.home).expect("it opens").store;
        store.append(again(&text).to_vec()).expect("it comes again");
        store.close().expect("the store closes");
        let after = std::fs::read(old.file()).expect("it reads");
        let (mut bytes, size) = (old.bytes.clone(), old.page_size());
        let pages = (old.pages.iter()).filter(|(name, _)| name.contains("moved"));
        for page in pages.flat_map(|(_, pages)| pages) {
            bytes[(page - 1) * size..page * size]
                .copy_from_slice(&after[(page - 1) * size..page * size]);
        }
        if !is_there {
            let leaves = leaves(&bytes, old.root("events"));
            let page = change_of_row(&bytes, &leaves, 13) / size;
            bytes[page * size..(page + 1) * size].fill(0);
        }
        old.calls_a_used_page_free(&mut bytes);
        stopped_as(&old, &mut bytes, false);
        let error = start(&old.home).expect_err("no new file is made");
        let why =
            "a note says that an event left the change 13, and nothing says at which one it stands";
        assert!(error.to_string().contains(why), "{is_there}: {error}");
        assert!(std::fs::read(old.file()).expect("it reads") == bytes);
        assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    }
}

/// Of a commit in which an event came again the row did not reach the disk, and one bit of the note that it left its earlier change is
/// another one, or the note names the last change. The store counts as many events as there are rows, since the earlier row stands, and the
/// last change has none. So an event is lost, and the start says so.
#[test]
fn a_last_change_without_a_row_is_a_lost_event_beside_a_changed_note() {
    let old = Old::new("anew-note-bit");
    let text = texts().swap_remove(12);
    let mut store = start(&old.home).expect("it opens").store;
    store.append(again(&text).to_vec()).expect("it comes again");
    let after = Gives::of(&store);
    assert!(after.last > old.gives.last);
    store.close().expect("the store closes");
    let written = std::fs::read(old.file()).expect("it reads");
    let (mut bytes, size) = (old.bytes.clone(), old.page_size());
    for page in ["changes", "moved", "store"].map(|table| old.root(table)) {
        let of_page = (page - 1) * size..page * size;
        bytes[of_page.clone()].copy_from_slice(&written[of_page]);
    }
    let id: Uuid = field_of(&text, "id").parse().expect("an id");
    let note = [&id.as_bytes()[..], &[13]].concat();
    let notes = (old.root("moved") - 1) * size;
    let there = (bytes[notes..notes + size].windows(note.len())).position(|part| part == note);
    let there = notes + there.expect("the note");
    old.calls_a_used_page_free(&mut bytes);
    let last = u8::try_from(after.last).expect("it has one byte");
    // The note of an event that stands elsewhere says of the last change that it has none, and the number of the events says more.
    for (at, is, names) in [
        (there + 15, id.as_bytes()[15] ^ 1, vec![after.last]),
        (there + 16, last, Vec::new()),
    ] {
        let mut bytes = bytes.clone();
        bytes[at] = is;
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, "the changed note");
        let gives = Gives::of(&opened.store);
        assert_eq!(gives.events, old.gives.events);
        let lost: Vec<u64> = gives.lost.keys().copied().collect();
        assert_eq!((gives.last, said.kept.lost), (after.last, 1));
        assert_eq!(lost, names, "no row stands there");
        opened.store.close().expect("the store closes");
        remove_the_old_ones(&old);
    }
}

/// An event came again, and the disk brought back the page of the row that it had before. Where a note says that the event left that change,
/// the newer text is given, and where that one is lost, the event counts as lost, and no read gives the older text for it. Where the page of
/// the notes is an older one too, nothing says which of the two the event left, and no new file is made.
#[test]
fn an_older_text_takes_the_place_of_no_newer_one() {
    let old = Old::new("anew-older");
    let (at, text) = (12, texts().swap_remove(12));
    let before = at as u64 + 1;
    assert_eq!(old.gives.events[&before], text);
    let mut store = start(&old.home).expect("it opens").store;
    let id = field_of(&text, "id");
    store.append(again(&text).to_vec()).expect("it comes again");
    let whole = Gives::of(&store);
    store.close().expect("the store closes");
    stopped(&old.file(), false);
    let now = whole
        .events
        .iter()
        .find(|(_, text)| field_of(text, "id") == id);
    let (now, newer) = now.expect("the event is held");
    let (now, newer) = (*now, newer.clone());
    assert!(now > before);
    let (last, size) = (
        std::fs::read(old.file()).expect("it reads"),
        old.page_size(),
    );
    let page_of = |bytes: &[u8], change: u64| {
        change_of_row(bytes, &leaves(bytes, old.root("events")), change) / size
    };
    let of_before = page_of(&old.bytes, before);
    for (what, has_note, is_hurt, is_lost) in [
        ("the page alone", true, false, false),
        ("with its note", false, false, false),
        ("the newer text is hurt", false, true, false),
        (
            "the newer text is hurt, and the change is noted",
            true,
            true,
            false,
        ),
        ("the newer row is gone", false, false, true),
        (
            "the newer row is gone, and the change is noted",
            true,
            false,
            true,
        ),
    ] {
        let mut bytes = last.clone();
        let mut brings_back = |page: usize| {
            bytes[page * size..(page + 1) * size]
                .copy_from_slice(&old.bytes[page * size..(page + 1) * size]);
        };
        brings_back(of_before);
        if !has_note {
            old.pages["moved"]
                .iter()
                .for_each(|page| brings_back(page - 1));
        }
        if is_hurt {
            let of_text = |bytes: &[u8]| {
                bytes
                    .windows(newer.len())
                    .position(|one| one == newer.as_bytes())
            };
            while let Some(at) = of_text(&bytes) {
                bytes[at + newer.len() / 2] ^= 0xFF;
            }
        }
        if is_lost {
            let page = page_of(&bytes, now);
            bytes[page * size..(page + 1) * size].fill(0);
        }
        old.calls_a_used_page_free(&mut bytes);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home);
        if !has_note {
            let error = opened
                .expect_err("nothing says which one is the newer")
                .to_string();
            let why = "for an event that stands at 13, and no note says that it came again";
            assert!(error.contains(why), "{what}: {error}");
            continue;
        }
        let opened = opened.expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, what);
        let gives = Gives::of(&opened.store);
        assert!(
            gives.events.values().all(|given| *given != text),
            "{what}: the older text"
        );
        if is_hurt || is_lost {
            assert_eq!(
                gives.lost.get(&now).map(ToString::to_string),
                Some(id.clone()),
                "{what}"
            );
            assert_eq!(said.kept.lost, gives.lost.len() as u64, "{what}");
            gives.holds_to(&whole, what);
        } else {
            assert_eq!(gives, whole, "{what}");
            assert_eq!(said.kept.lost, 0, "{what}");
        }
        opened.store.close().expect("the store closes");
        let again = start(&old.home).expect("it opens").store;
        assert_eq!(Gives::of(&again), gives, "{what}");
        again.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// A field of the text of an event.
fn field_of(text: &str, name: &str) -> String {
    let event: serde_json::Value = serde_json::from_str(text).expect("JSON");
    event[name].as_str().expect("a text").to_owned()
}

/// A page in the middle of a table is lost. Every row of its other pages is in the new file, whatever its key is, and the table is
/// named as one of which a part is lost.
#[test]
fn a_table_loses_no_more_than_the_rows_of_its_lost_page() {
    const ROWS: i64 = 4_000;
    let old = Old::new("anew-gaps");
    let store = start(&old.home).expect("it opens").store;
    // Ids in no order, and texts that begin with the same letters.
    let fills = [
        (
            "names",
            "INSERT INTO names SELECT unhex('00112233445566778899aabbccddeeff'), printf('run-%06d', n), randomblob(16) FROM n",
        ),
        (
            "bodies",
            "INSERT INTO bodies (reference, size) SELECT 'body-' || lower(hex(substr(h, 1, 20))), n FROM (SELECT n, unhex(printf('%08x%032x%08x', n * 2654435761 % 4294967296, n, n)) AS h FROM n)",
        ),
        (
            "differences",
            // No store has more of them than changes, so none has the number of a later one.
            "INSERT INTO differences (rowid, id, count, parts, first) SELECT n - 5000, unhex(printf('%08x%024x', n * 2654435761 % 4294967296, n)), 1, 1, printf('%040d', n) FROM n",
        ),
        (
            "moved",
            "INSERT INTO moved (id, change) SELECT unhex(printf('%08x%024x', n * 2654435761 % 4294967296, n)), 1 FROM n",
        ),
    ];
    for (_, sql) in fills {
        let all = format!(
            "WITH RECURSIVE n(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < {ROWS}) {sql}"
        );
        store
            .connection
            .execute(&all, [])
            .expect("the rows are written");
    }
    store.close().expect("the store closes");
    let (file, size) = (old.file(), old.page_size());
    let whole = std::fs::read(&file).expect("the file reads");
    for (table, _) in fills {
        let rows = |sql: &str| -> Vec<(i64, i64)> {
            let connection = Connection::open(&file).expect("it opens");
            let mut rows = connection.prepare(sql).expect("it reads");
            let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
            rows.and_then(Iterator::collect).expect("the rows read")
        };
        let count = format!("SELECT count(*), 0 FROM {table}");
        let before = rows(&count)[0].0;
        let leaves = rows(&format!(
            "SELECT pageno, ncell FROM dbstat WHERE name = '{table}' AND pagetype = 'leaf' ORDER BY path"
        ));
        assert!(leaves.len() > 12, "{table}: {} pages", leaves.len());
        let many = leaves.len();
        let mut bytes = whole.clone();
        let (page, lost) = leaves[many / 3];
        let page = usize::try_from(page).expect("a page");
        bytes[(page - 1) * size..page * size].fill(0);
        std::fs::write(&file, &bytes).expect("the file is written");
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, table);
        assert_eq!(
            (said.kept.lost, &said.tables[..]),
            (0, &[table][..]),
            "{table}"
        );
        opened.store.close().expect("the store closes");
        assert_eq!(
            rows(&count)[0].0,
            before - lost,
            "{table}: {lost} of {before} rows are lost"
        );
        std::fs::remove_file(&said.kept.file).expect("it goes");
        std::fs::write(&file, &whole).expect("the file is written");
    }
}

/// The comparison with the old file finds an event that the new one lacks or has at another change, and a row of another table.
#[test]
fn a_new_file_that_lacks_a_row_is_told_from_a_whole_one() {
    let old = Old::new("anew-lacks");
    let other = old.home.folder().join("other.db");
    let first = Connection::open(old.file()).expect("it opens");
    let given = *old.gives.events.keys().nth(20).expect("an event");
    for (sql, events, names) in [
        ("SELECT 1".to_owned(), 0, 0),
        (format!("DELETE FROM events WHERE change = {given}"), 1, 0),
        (
            format!(
                "DELETE FROM events WHERE change = {given} + 1; UPDATE events SET change = {given} + 1 WHERE change = {given}"
            ),
            2,
            0,
        ),
        (
            format!(
                "UPDATE events SET (change, first) = (1000000, 1000000) WHERE change = {given}; UPDATE events SET (change, first) = ({given}, {given}) WHERE change = {given} + 1; UPDATE events SET (change, first) = ({given} + 1, {given} + 1) WHERE change = 1000000"
            ),
            2,
            0,
        ),
        (
            format!("UPDATE events SET text = '' WHERE change = {given}"),
            1,
            0,
        ),
        (
            format!("UPDATE events SET text = 'another' WHERE change = {given}"),
            1,
            0,
        ),
        (
            "DELETE FROM names WHERE run = (SELECT min(run) FROM names)".to_owned(),
            0,
            1,
        ),
        (
            "UPDATE names SET run = zeroblob(16) WHERE run = (SELECT min(run) FROM names)"
                .to_owned(),
            0,
            1,
        ),
    ] {
        std::fs::write(&other, &old.bytes).expect("the file is written");
        let new = Connection::open(&other).expect("it opens");
        new.pragma_update(None, "foreign_keys", false)
            .expect("a setting");
        new.execute_batch(&sql).expect("the other file is changed");
        assert_eq!(lacking(&first, &new).expect("both read"), events, "{sql}");
        let lacks = lacks_rows(&first, &new, "names", &["project", "name"]);
        assert_eq!(lacks.expect("both read"), names, "{sql}");
        new.close().expect("it closes");
        // So it does not take the name, though a part of the old file was lost and it says so.
        let made = Filled {
            was_closed: true,
            held: old.gives.events.len() as u64,
            missing: 0,
            refused: 1,
            changed: 0,
            tables: vec!["changes"],
            cut: 0,
            unended: 0,
            ends_open: false,
        };
        let by_page = pages::ByPage::of(&old.file(), old.page_size()).expect("it opens");
        let file = (old.file(), by_page);
        let says = match is_as_good((&file.0, &file.1), &first, &other, made, schema::MIGRATIONS) {
            Ok(_) => String::new(),
            Err(stop) => stop.said(&other),
        };
        let lacks = match (events, names) {
            (0, 0) => String::new(),
            (0, _) => {
                "the new file lacks 1 rows of the table names that the old one gives".to_owned()
            }
            _ => format!("the new file lacks events that the old one gives: {events}"),
        };
        assert_eq!(says, lacks, "{sql}");
    }
}

/// Only what the old file says excuses the new one: its own note that an event left the change, or its check of the change at which the
/// new one has the event. Behind the last change of the new file a row without a text counts as well, also where the row of the old
/// store does not know its change.
#[test]
fn nothing_that_the_new_file_says_excuses_what_it_lacks() {
    let old = Old::new("anew-excuses");
    let [one, other] = ["one.db", "other.db"].map(|name| old.home.folder().join(name));
    let given = *old.gives.events.keys().nth(20).expect("an event");
    let last = *old.gives.events.keys().last().expect("an event");
    let notes = format!(
        "INSERT INTO moved (id, change, run, session) SELECT id, change, run, session FROM events WHERE change = {given};"
    );
    let goes = format!("DELETE FROM events WHERE change = {given};");
    let goes_on = format!(
        "DELETE FROM events WHERE change = {given} + 1; UPDATE events SET (change, first) = ({given} + 1, {given} + 1) WHERE change = {given};"
    );
    let no_check = format!("DELETE FROM changes WHERE change = {given} + 1;");
    let no_text = format!("UPDATE events SET text = '' WHERE change = {last};");
    let is_before = format!("UPDATE store SET last = {last} - 1;");
    let is_behind = format!(
        "INSERT INTO events (change, id, first, unread, text) VALUES ({last} + 1, zeroblob(16), {last} + 1, 1, '');"
    );
    let rolled = format!(
        "INSERT INTO pruned (at, least) VALUES ({last}, {given}); INSERT INTO removed (id, at) SELECT id, {last} FROM events WHERE change = {given};"
    );
    // The id of the event stands at the change of the last one, whose text reads or does not.
    let there = format!(
        "UPDATE events SET id = zeroblob(16) WHERE change = {given}; UPDATE events SET id = (SELECT id FROM moved WHERE change = {given}) WHERE change = {last};"
    );
    let there = format!("{notes}{there}");
    let lost_there = format!("{there}{no_text}");
    // The last number is that of what came instead and is not in the new file.
    for (of_old, of_new, lacks, instead) in [
        (&notes, &goes, 0, 1),
        (&notes, &format!("{lost_there}{goes}"), 1, 1),
        (&notes, &format!("{there}{goes}"), 0, 0),
        (&String::new(), &format!("{notes}{goes}"), 1, 0),
        (&no_check, &goes_on, 2, 0),
        (&no_text, &String::new(), 0, 0),
        (&no_text, &is_before, 1, 0),
        (&is_behind, &String::new(), 1, 0),
        (&rolled, &goes, 0, 0),
        (
            &format!("{rolled}{no_text}"),
            &format!("{goes}{no_text}"),
            0,
            1,
        ),
    ] {
        let [first, second] = [(&one, of_old), (&other, of_new)].map(|(file, sql)| {
            std::fs::write(file, &old.bytes).expect("the file is written");
            let file = Connection::open(file).expect("it opens");
            file.pragma_update(None, "foreign_keys", false)
                .expect("a setting");
            file.execute_batch(sql).expect("the file is changed");
            file
        });
        let found = lacking(&first, &second).expect("both read");
        assert_eq!(found, lacks, "{of_old} {of_new}");
        // What the old file gives without its journal is held against the new one by the same rule, but that what came instead of an event
        // has to stand in it.
        let by_page = pages::ByPage::of(&one, old.page_size()).expect("it opens");
        let beside = lacking_beside(&first, &second, (&first, &by_page)).expect("both read");
        assert_eq!(beside, lacks + instead, "{of_old} {of_new}");
        for file in [first, second] {
            file.close().expect("it closes");
        }
    }
    // Two rows of the old file have one key, and the new one has the text of the first alone.
    let mut bytes = old.bytes.clone();
    let key = change_of_row(&bytes, &leaves(&bytes, old.root("events")), given + 1);
    bytes[key] = u8::try_from(given).expect("a small change");
    std::fs::write(&one, &bytes).expect("the file is written");
    std::fs::write(&other, &old.bytes).expect("the file is written");
    let [first, second] = [one, other].map(|file| Connection::open(file).expect("it opens"));
    let sql = "DELETE FROM events WHERE change = ?1";
    second
        .execute(sql, [given.cast_signed() + 1])
        .expect("the row of the second goes");
    assert_eq!(lacking(&first, &second).expect("both read"), 1);
}

/// What the new file is asked beside what it lacks: SQLite finds nothing wrong with it, the check of the store finds no more than
/// the making knows, no event is there that a roll-up took out, and a person can look through what is lost.
#[test]
fn a_new_file_takes_the_name_only_where_it_is_whole() {
    let old = Old::new("anew-whole");
    let other = old.home.folder().join("other.db");
    let first = Connection::open(old.file()).expect("it opens");
    let is_whole = (0, 0);
    for (sql, (missing, refused), why) in [
        ("SELECT 1", is_whole, ""),
        (
            "UPDATE store SET held = held + 1",
            is_whole,
            "the new file is not whole",
        ),
        // A part of the old file was lost, and the making says so.
        ("UPDATE store SET held = held + 1", (1, 1), ""),
        (
            "PRAGMA ignore_check_constraints = ON; UPDATE events SET first = change + 1 WHERE change = 5",
            (1, 1),
            "the new file is not whole",
        ),
        (
            "INSERT INTO pruned (at, least) VALUES (2, 1); INSERT INTO removed (id, at) SELECT id, 2 FROM events WHERE change = 5",
            (0, 1),
            "the new file has events that a roll-up took out: 1",
        ),
        ("SELECT 1", (MOST_LOST, 1), ""),
        (
            "SELECT 1",
            (MOST_LOST + 1, 1),
            "1001 events do not read, more than a person can look through",
        ),
    ] {
        std::fs::write(&other, &old.bytes).expect("the file is written");
        let new = Connection::open(&other).expect("it opens");
        new.execute_batch(sql).expect("the other file is changed");
        new.close().expect("it closes");
        let made = Filled {
            was_closed: true,
            held: old.gives.events.len() as u64,
            missing,
            refused,
            changed: 0,
            tables: Vec::new(),
            cut: 0,
            unended: 0,
            ends_open: false,
        };
        let by_page = pages::ByPage::of(&old.file(), old.page_size()).expect("it opens");
        let file = (old.file(), by_page);
        let says = match is_as_good((&file.0, &file.1), &first, &other, made, schema::MIGRATIONS) {
            Ok(_) => String::new(),
            Err(stop) => stop.said(&other),
        };
        assert!(
            says.starts_with(why) && says.is_empty() == why.is_empty(),
            "{sql}: {says}"
        );
    }
}

/// Each of the three reads of the old file gives events that the other two miss: the reader of the store where the rows before a
/// lost page have a key between them that is too great, the one from the end where those behind such a page have one that is too
/// small, and the search for each change between two such pages. The rows behind the last change are read upwards too, before such a page.
#[test]
fn what_an_old_file_gives_is_read_in_three_ways() {
    let home = Home::new("anew-three-ways").expect("a home of the kit");
    let mut store = start(&home).expect("a new store opens").store;
    store
        .append(texts().split_off(300).into_iter().take(700).collect())
        .expect("the texts are taken");
    let last = Gives::of(&store).last;
    store.close().expect("the store closes");
    let file = home.folder().join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let size = usize::from(u16::from_be_bytes([whole[16], whole[17]]));
    let all = leaves(&whole, pages_of(&file)["events"][0]);
    let mut pages: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    for change in 1..=last {
        let page = change_of_row(&whole, &all, change) / size;
        pages.entry(page).or_default().push(change);
    }
    let mut pages: Vec<_> = pages.into_iter().collect();
    pages.sort_by_key(|(_, changes)| changes[0]);
    // The numbers from 128 to 16,383 take two bytes.
    let at = pages.iter().position(|(_, changes)| changes[0] > 200);
    let at = at.expect("a page of such changes");
    let mut bytes = whole.clone();
    let lose = |bytes: &mut Vec<u8>, page: usize| {
        let page = pages[page].0;
        bytes[page * size..(page + 1) * size].fill(0);
    };
    let middle = |page: usize| (pages[page].1.len() - 1) / 2;
    let key = |change| change_of_row(&whole, &all, change);
    let holds = |bytes: &[u8], changes: &[u64], (last, at_once): (u64, u64), what: &str| {
        assert!(!changes.is_empty(), "{what}");
        std::fs::write(&file, bytes).expect("the file is written");
        let old = Connection::open(&file).expect("it opens");
        let mut given = BTreeSet::new();
        let until = (last.cast_signed(), at_once.cast_signed());
        each_text(&old, until, |change, text| {
            given.extend(text.map(|_| change.unsigned_abs()));
            Ok(())
        })
        .expect("it reads");
        for change in changes {
            assert!(given.contains(change), "{what}: {change}");
        }
    };
    let changes = &pages[at].1;
    lose(&mut bytes, at + 1);
    bytes[key(changes[middle(at)])] |= 0x40;
    let behind = &changes[middle(at) + 1..];
    // The reader takes so many at once that it ends before the lost page.
    holds(
        &bytes,
        behind,
        (last, changes[changes.len() - 1]),
        "the reader",
    );
    bytes.clone_from(&whole);
    lose(&mut bytes, at - 1);
    bytes[key(changes[middle(at)])] = 0x80;
    let at_once = AT_ONCE.unsigned_abs();
    holds(
        &bytes,
        &changes[..middle(at)],
        (last, at_once),
        "from the end",
    );
    bytes.clone_from(&whole);
    lose(&mut bytes, at - 1);
    lose(&mut bytes, at + 1);
    bytes[key(pages[at + 2].1[0])] = 0x80;
    holds(&bytes, changes, (last, at_once), "the search");
    // A row behind the last change, whose number the next event would get.
    holds(&whole, &[last], (last - 1, 1), "a row behind the last");
}

/// One bit of the first change of a row, and the page of the event that came for that change is lost. That event is named as lost, and
/// the other one did not come again.
#[test]
fn a_changed_first_change_hides_no_lost_event() {
    let old = Old::new("anew-first");
    let (size, leaves) = (old.page_size(), leaves(&old.bytes, old.root("events")));
    let page_of = |change| change_of_row(&old.bytes, &leaves, change) / size;
    let (change, first) = (50, 12);
    assert!(page_of(change) != page_of(first) && old.gives.events.contains_key(&first));
    let connection = Connection::open(old.file()).expect("it opens");
    connection
        .execute(
            "UPDATE events SET first = ?1 WHERE change = ?2",
            [first.cast_signed(), change.cast_signed()],
        )
        .expect("the row takes it");
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(old.file()).expect("the file reads");
    bytes[page_of(first) * size..(page_of(first) + 1) * size].fill(0);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "the first change");
    let gives = Gives::of(&opened.store);
    gives.holds_to(&old.gives, "the first change");
    assert!(gives.lost.contains_key(&first), "{:?}", gives.lost);
    let is_first = format!("SELECT first FROM events WHERE change = {change}");
    assert_eq!(number(&opened.store, &is_first), change);
}

/// The new file is asked for each thing that an opening asks of a store, and not only for what the look at a file finds. Each of these
/// files is whole for SQLite and lacks one of them.
#[test]
fn the_new_file_is_asked_for_all_that_an_opening_asks() {
    let old = Old::new("anew-asked");
    assert!(would_open(&old.file(), schema::MIGRATIONS).is_ok());
    for (lacks, says) in [
        (
            "DELETE FROM events; DELETE FROM changes; UPDATE store SET last = -7",
            "too small",
        ),
        (
            "UPDATE store SET kinds = zeroblob(32); ALTER TABLE events RENAME COLUMN unread TO other",
            "unread",
        ),
        ("DROP TABLE bodies_owed", "bodies_owed"),
        ("DROP TABLE moved", "moved"),
    ] {
        std::fs::write(old.file(), &old.bytes).expect("the file is written");
        let connection = Connection::open(old.file()).expect("it opens");
        let lacks = format!("PRAGMA foreign_keys = OFF; {lacks}");
        connection.execute_batch(&lacks).expect("it is written");
        connection.close().expect("it closes");
        let refusal = would_open(&old.file(), schema::MIGRATIONS);
        let refusal = refusal.err().map(|error| error.to_string());
        let is_named = (refusal.as_ref()).is_some_and(|refusal| refusal.contains(says));
        assert!(is_named, "{lacks}: {refusal:?}");
    }
}

/// A reason of the moment: the folder of the bodies cannot be listed. The start goes on or ends as it did before, and whoever asks
/// beside the daemon that went on hears why. The next start tries again, and makes the new file once the folder is there.
#[test]
fn a_reason_of_the_moment_keeps_no_later_start_from_a_new_file() {
    for is_clean in STOPS.iter().copied() {
        let old = Old::new("anew-moment");
        let mut bytes = old.without(old.root("differences"));
        stopped_as(&old, &mut bytes, is_clean);
        let folder = old.home.folder().join(FOLDER).join("sha256");
        let away = old.home.folder().join("away");
        std::fs::rename(&folder, &away).expect("the folder moves");
        std::fs::write(&folder, b"in the way").expect("a file");
        for _ in 0..2 {
            let why = match start(&old.home) {
                Ok(opened) if is_clean => {
                    let left = opened.left.expect("it says so");
                    let says = next_start(&old.file(), true);
                    assert_eq!(says, NextStart::GoesOn(left.clone()));
                    assert!(left.for_now, "the next start tries again");
                    opened.store.close().expect("the store closes");
                    left.why
                }
                Err(error) if !is_clean => error.to_string(),
                other => panic!("{is_clean}: {:?}", other.map(|opened| opened.left)),
            };
            assert!(why.contains("its bodies cannot be listed"), "{why}");
            let says = next_start(&old.file(), false);
            assert!(matches!(says, NextStart::MakesAnew(_)), "{says:?}");
        }
        std::fs::remove_file(&folder).expect("it goes");
        std::fs::rename(&away, &folder).expect("the folder is back");
        let opened = start(&old.home).expect("a new file is made");
        assert!(opened.renewed.is_some(), "{is_clean}: {:?}", opened.left);
        assert_eq!(Gives::of(&opened.store), old.gives, "{is_clean}");
    }
    // A disk that is full, an error of the disk and a table that refuses a row.
    let old = Old::new("anew-moment-errors");
    for (code, is_of_the_file) in [
        (rusqlite::ffi::SQLITE_FULL, false),
        (rusqlite::ffi::SQLITE_IOERR, false),
        (rusqlite::ffi::SQLITE_CONSTRAINT, true),
    ] {
        let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
        let refusal = Stop::New(error).refusal(&old.file());
        assert_eq!(refusal.is_of_the_file, is_of_the_file, "{}", refusal.why);
    }
    // What the opening says of the new file.
    let of = |error: rusqlite::Error| OpenError::Store(StoreError::new(error));
    let full = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_FULL);
    for (error, is_of_the_file) in [
        (OpenError::Busy(old.file()), false),
        (of(rusqlite::Error::SqliteFailure(full, None)), false),
        (of(rusqlite::Error::InvalidQuery), true),
        (OpenError::NotHive(old.file()), true),
    ] {
        let refusal = of_the_opening(error).refusal(&old.file());
        assert_eq!(refusal.is_of_the_file, is_of_the_file, "{}", refusal.why);
    }
    // A part of the old file that the disk does not give, and one that it gives garbled.
    for (code, is_of_the_file) in [
        (rusqlite::ffi::SQLITE_CANTOPEN, false),
        (rusqlite::ffi::SQLITE_IOERR, false),
        (rusqlite::ffi::SQLITE_CORRUPT, true),
    ] {
        let error = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None);
        let refusal = Stop::Old(error).refusal(&old.file());
        assert_eq!(refusal.is_of_the_file, is_of_the_file, "{}", refusal.why);
    }
}

/// A start ended between the second name of the old file and the move, and the next one makes no new file, as something lies in the
/// way. The old file goes on under its one name, so nothing else changes with it. The reason stands under the other name then.
#[test]
fn a_start_that_goes_on_after_a_stop_takes_the_second_name_back() {
    let old = Old::new("anew-second-name");
    let mut bytes = old.without(old.root("differences"));
    stopped_as(&old, &mut bytes, true);
    points::once_at(Point::AnewNamed, || panic!("the process ends here"));
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(&old.home)));
    assert!(stopped.is_err());
    assert_eq!(kept(old.home.folder()).expect("the home reads").len(), 1);
    let part = old.home.folder().join(PART);
    std::fs::remove_file(&part).expect("the new file goes");
    std::fs::create_dir(&part).expect("a folder");
    let opened = start(&old.home).expect("the start goes on");
    let left = opened.left.expect("it says so");
    assert!(left.why.contains("is not removed"), "{}", left.why);
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    assert_eq!(next_start(&old.file(), true), NextStart::GoesOn(left));
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// A start that refuses the file keeps the reason where the file has no journal too, though the look at it makes one of no bytes:
/// the next one does not look for it once more, and whoever asks hears it.
#[test]
fn the_reason_of_a_refusal_stands_without_a_journal() {
    let old = Old::new("anew-refused-again");
    let mut bytes = old.bytes.clone();
    change_an_entry(&old, &mut bytes, 7, old.gives.last + 9);
    bytes.resize(bytes.len() + old.page_size(), 0);
    let many = u32::try_from(bytes.len() / old.page_size()).expect("a small file");
    bytes[28..32].copy_from_slice(&many.to_be_bytes());
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let part = old.home.folder().join(PART);
    let (found, kept) = ("nothing proves the change", "an earlier start found");
    for reason in [found, kept, kept] {
        let error = start(&old.home).expect_err("the start refuses it");
        let said = error.to_string();
        assert!(said.contains(reason), "{said}");
        let NextStart::Refuses { why, for_now, .. } = next_start(&old.file(), false) else {
            panic!("the next start says the same");
        };
        assert!(!for_now, "the file itself is the reason");
        assert!(why.contains(reason), "{why}");
        let text = std::fs::read_to_string(&part).expect("the reason is kept");
        std::fs::write(&part, text.replace(found, kept)).expect("it is written");
    }
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
}

/// A row breaks a rule of the schema, and that is all that is wrong. A look finds it after a stop that left a journal as well, and
/// leaves the file and the journal as they were.
#[test]
fn a_row_that_breaks_a_rule_is_found_beside_a_journal() {
    let old = Old::new("anew-rule");
    let connection = Connection::open(old.file()).expect("it opens");
    connection
        .execute_batch(
            "PRAGMA wal_autocheckpoint = 0; PRAGMA ignore_check_constraints = ON; UPDATE events SET first = change + 1 WHERE change = 5;",
        )
        .expect("the row takes it");
    let read = |file| std::fs::read(file).expect("it reads");
    let (file, journal) = (read(old.file()), read(beside(&old.file(), JOURNAL)));
    connection.close().expect("it closes");
    let gives = old.gives.clone();
    let pair = Pair {
        file,
        journal,
        gives,
    };
    pair.lies_in(&old);
    let NextStart::MakesAnew(problems) = next_start(&old.file(), false) else {
        panic!("a new file is made of it");
    };
    assert!(problems[0].contains("CHECK"), "{problems:?}");
    assert!(pair.is_at(&old.file()), "a look changes neither");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &pair.file, &opened, "the rule");
    assert!(pair.is_at(&said.kept.file), "both are kept as they were");
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// One bit says of a body whose file is there that it was removed. The start that makes a new file for another damage removes no file.
#[test]
fn a_start_that_makes_a_new_file_removes_no_body() {
    for is_clean in STOPS.iter().copied() {
        let old = Old::new("anew-removed");
        let connection = Connection::open(old.file()).expect("it opens");
        connection
            .execute("UPDATE bodies SET removed = 1", [])
            .expect("the row takes it");
        connection.close().expect("it closes");
        let (mut bytes, size) = (
            std::fs::read(old.file()).expect("the file reads"),
            old.page_size(),
        );
        let root = old.root("differences");
        bytes[(root - 1) * size..root * size].fill(0);
        stopped_as(&old, &mut bytes, is_clean);
        let opened = start(&old.home).expect("a new file is made");
        renewed(&old, &bytes, &opened, "a removed body");
        opened.store.close().expect("the store closes");
        let there = bodies_under(&old.home.folder().join(FOLDER)).expect("they list");
        assert_eq!(there.len(), 1, "{is_clean}");
    }
}

/// The name of the database is a link to another place. No new file takes the place of the link, and the start does what it did
/// before.
#[cfg(unix)]
#[test]
fn no_new_file_takes_the_place_of_a_link() {
    for is_clean in STOPS.iter().copied() {
        let old = Old::new("anew-link");
        let mut bytes = old.without(old.root("differences"));
        stopped_as(&old, &mut bytes, is_clean);
        let place = old.home.folder().join("another place");
        std::fs::create_dir(&place).expect("a folder");
        std::fs::rename(old.file(), place.join(FILE)).expect("the file moves");
        std::os::unix::fs::symlink(place.join(FILE), old.file()).expect("a link");
        let why = match start(&old.home) {
            Ok(opened) if is_clean => opened.left.expect("it says so").why,
            Err(error) if !is_clean => error.to_string(),
            other => panic!("{is_clean}: {:?}", other.map(|opened| opened.left)),
        };
        assert!(why.contains("its name is a link"), "{why}");
        let name = std::fs::symlink_metadata(old.file()).expect("the name is there");
        assert!(name.file_type().is_symlink());
        assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    }
}

/// One bit changed in an entry of the index of the ids. It names the change of another event, whose page is lost. The event of the entry
/// stays at the change that its check proves, and no event of the page is lost without a word. Where the entry names a later change, the
/// event may have come again, so no new file is made.
#[test]
fn an_entry_that_names_the_change_of_a_lost_event_takes_no_other_away() {
    let old = Old::new("anew-entry");
    let (size, leaves) = (old.page_size(), leaves(&old.bytes, old.root("events")));
    let page_of = |change| change_of_row(&old.bytes, &leaves, change) / size;
    let all: Vec<u64> = (old.gives.events.keys().copied())
        .filter(|change| (2..128).contains(change))
        .collect();
    let (mut later, mut earlier) = (0, 0);
    for (of, bit) in all.iter().flat_map(|of| (0..7).map(move |bit| (*of, bit))) {
        let to = of ^ 1 << bit;
        if !all.contains(&to) || page_of(of) == page_of(to) || (of + to) % 5 > 0 {
            continue;
        }
        let what = format!("the entry of {of} names {to}");
        let mut bytes = old.bytes.clone();
        std::fs::write(old.file(), &bytes).expect("the file is written");
        change_an_entry(&old, &mut bytes, of, to);
        bytes[page_of(to) * size..(page_of(to) + 1) * size].fill(0);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let opened = start(&old.home);
        if to > of {
            let error = opened
                .expect_err("the event may have come again")
                .to_string();
            let why = format!("names the change {to} for an event that stands at {of}");
            assert!(error.contains(&why), "{error}");
            later += 1;
            continue;
        }
        let opened = opened.expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        let gives = Gives::of(&opened.store);
        gives.holds_to(&old.gives, &what);
        assert!(gives.events.contains_key(&of), "{what}");
        let on_the_page =
            (old.gives.events.keys()).filter(|change| page_of(**change) == page_of(to));
        let told = gives.lost.len() as u64 + gives.missing;
        assert_eq!(told, on_the_page.count() as u64, "{what}: {:?}", gives.lost);
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
        earlier += 1;
    }
    assert!(later > 3 && earlier > 3, "{later} and {earlier}");
}

/// The power goes in the middle of a commit, and any part of the pages that it wrote reached the disk. Where a start makes a new file of
/// that, it gives the log of before the commit or the one of after it and counts what it lacks of the one that it gives. It says no
/// number that the old file names is free.
#[test]
fn a_commit_of_which_a_part_reached_the_disk_is_told_or_refused() {
    let new = texts().split_off(TEXTS).swap_remove(0);
    // One of the two texts comes before the one that is held, and changes nothing.
    let old = Old::new("anew-power");
    let mut store = start(&old.home).expect("it opens").store;
    let came_again = again(&texts()[4]).into_iter().find(|text| {
        let made = store.append(vec![text.clone()]).expect("it is taken");
        matches!(made[..], [Appended::Replaced { .. }])
    });
    let came_again = came_again.expect("one of the two");
    for (word, text) in [("anew-power-new", new), ("anew-power-again", came_again)] {
        let old = Old::new(word);
        let (size, before) = (old.page_size(), &old.gives);
        let mut store = start(&old.home).expect("it opens").store;
        store.append(vec![text]).expect("the text is taken");
        let after = Gives::of(&store);
        store.close().expect("the store closes");
        stopped(&old.file(), false);
        let bytes = std::fs::read(old.file()).expect("the file reads");
        let of_page = |page: usize| page * size..(page + 1) * size;
        let is_written =
            |page: &usize| old.bytes.get(of_page(*page)) != Some(&bytes[of_page(*page)]);
        let pages: Vec<usize> = (0..bytes.len() / size).filter(is_written).collect();
        assert!((5..16).contains(&pages.len()), "{word}: {pages:?}");
        let (mut made, all) = (0, 1_usize << pages.len());
        for reached in (0..all).step_by((all / 512) | 1) {
            let what = format!("{word}: {reached:b} of {pages:?}");
            let mut torn = bytes.clone();
            for (_, page) in (pages.iter().enumerate()).filter(|(at, _)| reached >> at & 1 == 0) {
                match old.bytes.get(of_page(*page)) {
                    Some(older) => torn[of_page(*page)].copy_from_slice(older),
                    None => torn[of_page(*page)].fill(0),
                }
            }
            std::fs::write(old.file(), &torn).expect("the file is written");
            let Ok(opened) = start(&old.home) else {
                continue;
            };
            let gives = Gives::of(&opened.store);
            opened.store.close().expect("the store closes");
            let Some(renewed) = opened.renewed else {
                continue;
            };
            made += 1;
            std::fs::remove_file(&renewed.kept.file).expect("it goes");
            let truth = if gives.last == after.last {
                &after
            } else {
                before
            };
            assert_eq!(gives.last, truth.last, "{what}");
            for (change, text) in &gives.events {
                let is_one = [&after, before].map(|of| of.events.get(change) == Some(text));
                assert!(is_one.contains(&true), "{what}: {change}");
            }
            let lacks = (truth.events.iter())
                .filter(|(change, text)| gives.events.get(change) != Some(text))
                .count() as u64;
            let told = renewed.kept.lost;
            assert!(lacks <= told, "{what}: {lacks} and {told}");
            let other = old.home.folder().join("other.db");
            std::fs::write(&other, &torn).expect("the file is written");
            let other = Connection::open(&other).expect("it opens");
            for named in [
                "changes",
                "events NOT INDEXED",
                "events INDEXED BY events_again WHERE first < change",
            ] {
                let sql = format!("SELECT max(change) FROM {named}");
                let most = other.query_row(&sql, [], |row| row.get::<_, Option<i64>>(0));
                let most = most.ok().flatten().map_or(0, i64::unsigned_abs);
                assert!(most <= gives.last, "{what}: {named} names {most}");
            }
        }
        assert!(made > 20, "{word}: {made}");
    }
}

/// A start that makes no new file of a damaged one goes on with it after a clean stop, as it did before there was such a making, and
/// says so at each start. It keeps the reason, so the next start writes no new file for nothing, and one of a newer making tries
/// again, and so does one over a file of which SQLite says something else.
#[test]
fn a_start_that_makes_no_new_file_goes_on_with_the_old_one_and_tries_no_more() {
    let old = Old::new("anew-left");
    let mut bytes = old.bytes.clone();
    // A bit of a change in the index of the ids: the index alone names one behind the last.
    change_an_entry(&old, &mut bytes, 7, old.gives.last + 9);
    // A page at the end that nothing uses: SQLite says so, and each write goes well.
    bytes.resize(bytes.len() + old.page_size(), 0);
    let many = u32::try_from(bytes.len() / old.page_size()).expect("a small file");
    bytes[28..32].copy_from_slice(&many.to_be_bytes());
    stopped_as(&old, &mut bytes, true);
    let part = old.home.folder().join(PART);
    let mut gives = old.gives.clone();
    for (at, text) in texts().split_off(TEXTS).into_iter().take(3).enumerate() {
        let opened = start(&old.home).expect("the store opens");
        let left = opened.left.expect("the start says so");
        assert!(
            left.why.contains("nothing proves the change"),
            "{}",
            left.why
        );
        assert!(!left.for_now, "the file itself is the reason");
        assert!(opened.renewed.is_none());
        assert_eq!(kept(old.home.folder()).expect("it lists"), []);
        let mut store = opened.store;
        assert_eq!(Gives::of(&store), gives, "{at}");
        // While the store is open, the mark of a clean stop is missing.
        assert_eq!(
            next_start(&old.file(), true),
            NextStart::GoesOn(left.clone())
        );
        store.append(vec![text]).expect("the text is taken");
        gives = Gives::of(&store);
        store.close().expect("the store closes");
        assert_eq!(next_start(&old.file(), false), NextStart::GoesOn(left));
        let kept = std::fs::read_to_string(&part).expect("the reason is kept");
        assert!(kept.contains("nothing proves the change"), "{kept}");
    }
    // A kept reason is believed, and the file not read for it once more. That of another making is not, nor that of another
    // damage, nor that of another file of which SQLite says the same.
    let text = std::fs::read_to_string(&part).expect("the reason is kept");
    let (found, kept) = ("nothing proves the change", "an earlier start found");
    let text = text.replace(found, kept);
    for (other, why) in [
        (text.clone(), kept),
        (text.replace(&format!("making {MAKING}"), "making 0"), found),
        (format!("{text}, and more"), found),
        (text.replace(WRITTEN, "4096 and a time"), found),
    ] {
        std::fs::write(&part, &other).expect("it is written");
        let NextStart::GoesOn(left) = next_start(&old.file(), false) else {
            panic!("it goes on: {other}");
        };
        assert!(left.why.contains(why), "{other}: {}", left.why);
    }
}

/// Gives the entry of a change in the index of the ids another change. The two take as many bytes.
fn change_an_entry(old: &Old, bytes: &mut [u8], of: u64, to: u64) {
    let (of, to) = (u8::try_from(of), u8::try_from(to));
    let (of, to) = (of.expect("a small one"), to.expect("a small one"));
    let connection = Connection::open(old.file()).expect("it opens");
    let id = connection.query_row("SELECT id FROM events WHERE change = ?1", [of], |row| {
        row.get::<_, Vec<u8>>(0)
    });
    let entry = [id.expect("the event"), vec![of]].concat();
    let size = old.page_size();
    for page in &old.pages["sqlite_autoindex_events_1"] {
        let page = &mut bytes[(page - 1) * size..page * size];
        if let Some(at) = page.windows(entry.len()).position(|part| part == entry) {
            page[at + 16] = to;
            return;
        }
    }
    panic!("the index names the change {of}");
}

/// The new file does not get the name: a program holds it, or what was written is gone. Where the old file gets its one name and its
/// journal again, the start does with it what it did before. Where the journal stays away, the start ends, as the file without it
/// is an older store.
#[test]
fn no_start_goes_on_with_a_file_whose_journal_is_not_back() {
    for is_back in [true, false] {
        let old = Old::new("anew-not-back");
        let mut bytes = old.without(old.root("differences"));
        stopped_as(&old, &mut bytes, true);
        // What a journal of an older page holds changes nothing of it.
        let journal = beside(&old.file(), JOURNAL);
        std::fs::write(&journal, b"no journal of SQLite").expect("a journal");
        let (part, in_the_way) = (old.home.folder().join(PART), journal.clone());
        points::once_at(Point::AnewKept, move || {
            std::fs::remove_file(part).expect("it goes");
            if !is_back {
                std::fs::create_dir(&in_the_way).expect("a folder");
                std::fs::write(in_the_way.join("one"), b"a file").expect("a file");
            }
        });
        let opened = start(&old.home);
        let there = kept(old.home.folder()).expect("the home reads");
        match is_back {
            true => {
                let opened = opened.expect("the start goes on");
                let why = opened.left.expect("it says so").why;
                assert!(why.contains("does not take the name"), "{why}");
                assert_eq!(there, [], "no second name of a file that is written");
                assert_eq!(Gives::of(&opened.store), old.gives);
            }
            false => {
                let error = opened.expect_err("the start ends").to_string();
                assert!(error.contains("its names cannot be put back"), "{error}");
                let [kept] = &there[..] else {
                    panic!("the old file keeps both names: {there:?}");
                };
                assert!(kept.journal().is_some());
                assert!(std::fs::read(old.file()).expect("it reads") == bytes);
                // Once nothing stands in the way, the next start finds the two together again.
                std::fs::remove_dir_all(&journal).expect("it goes");
                let opened = start(&old.home).expect("a new file is made");
                assert!(opened.renewed.is_some() && opened.left.is_none());
                assert_eq!(Gives::of(&opened.store), old.gives);
            }
        }
    }
}

/// A stop left the parts of a new file, and then a backup took the place of the damaged one. The next start removes them.
#[test]
fn a_start_over_a_whole_store_removes_the_parts_that_a_stop_left() {
    let old = Old::new("anew-parts");
    for part in [PART, COPY] {
        std::fs::write(old.home.folder().join(part), b"a part").expect("a file");
    }
    let opened = start(&old.home).expect("the store opens");
    assert!(opened.renewed.is_none(), "{:?}", opened.renewed);
    assert!(old.names().iter().all(|name| !name.contains(".anew")));
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// What one look calls damaged and the next one does not stays as it is: no new file is made of it.
#[test]
fn no_new_file_is_made_where_the_second_look_finds_nothing_wrong() {
    let old = Old::new("anew-second-look");
    old.without(old.root("differences"));
    let (file, whole) = (old.file(), old.bytes.clone());
    points::once_at(Point::AnewSeen, move || {
        std::fs::write(&file, whole).expect("the file is written");
    });
    let opened = start(&old.home).expect("the store opens");
    assert!(opened.renewed.is_none(), "{:?}", opened.renewed);
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// The disk does not give a part of the store, here the journal. That is no damage, whatever the looks said before: the start
/// refuses the store, says why and changes nothing. Once the disk gives it again, the next start makes the new file.
#[test]
fn no_new_file_is_made_where_the_disk_does_not_give_the_whole_file() {
    let old = Old::new("anew-disk");
    let bytes = old.without(old.root("differences"));
    // No system gives the bytes of a folder.
    let journal = beside(&old.file(), JOURNAL);
    let made = journal.clone();
    points::once_at(Point::AnewAgain, move || {
        std::fs::create_dir(&made).expect("a folder in its place");
    });
    let refused = match start(&old.home) {
        Err(OpenError::Damaged { problems, .. }) => problems,
        other => panic!("{:?}", other.map(|opened| opened.renewed)),
    };
    let why = refused.last().expect("a reason");
    assert!(why.contains("the old file does not read"), "{why}");
    assert_eq!(kept(old.home.folder()).expect("the home reads"), []);
    assert!(old.names().iter().all(|name| !name.contains(".anew")));
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
    std::fs::remove_dir(&journal).expect("it goes");
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "the disk gives it again");
}

/// A stop between the second name of the old file and the move leaves both names to one file. The next start makes the new
/// file again and gives the old one no third name, and it does not count that file as one of those that are too many.
#[test]
fn a_stop_before_the_move_leaves_the_old_file_one_second_name() {
    let old = Old::new("anew-stop");
    let bytes = old.without(old.root("differences"));
    let other = old
        .home
        .folder()
        .join(format!("{KEPT}2026-05-01T00-00-00Z-lost-0"));
    std::fs::write(&other, b"an old file").expect("a file");
    points::once_at(Point::AnewKept, || panic!("the process ends here"));
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(&old.home)));
    assert!(stopped.is_err());
    assert_eq!(kept(old.home.folder()).expect("the home reads").len(), 2);
    assert!(std::fs::read(old.file()).expect("it reads") == bytes);
    let says = next_start(&old.file(), false);
    assert!(matches!(says, NextStart::MakesAnew(_)), "{says:?}");
    std::fs::remove_file(&other).expect("it goes");
    let opened = start(&old.home).expect("a new file is made");
    renewed(&old, &bytes, &opened, "after the stop");
}

/// Whoever asks beside a writer sees one state of the store, and not half of a write.
#[test]
fn whoever_asks_beside_a_writer_is_told_of_no_damage() {
    let old = Old::new("anew-beside");
    let mut store = start(&old.home).expect("it opens").store;
    let more = texts().split_off(TEXTS);
    let is_over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for text in more {
                store.append(vec![text]).expect("the text is taken");
            }
            is_over.store(true, std::sync::atomic::Ordering::Release);
        });
        while !is_over.load(std::sync::atomic::Ordering::Acquire) {
            assert_eq!(next_start(&old.file(), true), NextStart::Takes);
        }
    });
}

/// A disk brings back a page of the events as it was before a roll-up, one page at a time. The steps that the roll-up took out stand in
/// it again and count for nothing, and each event that the page held since is given or counts as lost. Where the page is one
/// above the leaves, its keys are out of their order, and no event that reads is left out.
#[test]
fn a_page_from_before_a_roll_up_brings_nothing_back_and_hides_no_lost_event() {
    let (old, before) = rolled_up("anew-rolled-up");
    let size = old.page_size();
    let (mut lost, mut above) = (0, 0);
    for page in old.pages["events"].iter().copied() {
        let at = (page - 1) * size;
        let Some(older) = before.get(at..at + size) else {
            continue;
        };
        let (is_leaf, was_leaf) = (old.bytes[at] == 0x0d, older[0] == 0x0d);
        if older == &old.bytes[at..at + size] || is_leaf != was_leaf {
            continue;
        }
        let bytes = old.with_page(page, older);
        let what = format!("page {page}");
        let opened = start(&old.home).expect("it opens");
        if opened.renewed.is_none() {
            continue;
        }
        let said = renewed(&old, &bytes, &opened, &what);
        let gives = Gives::of(&opened.store);
        gives.holds_to(&old.gives, &what);
        let missed = old.gives.events.len() - gives.events.len();
        assert_eq!(said.kept.lost, missed as u64, "{what}");
        assert_eq!(said.held, old.gives.held, "{what}");
        lost += usize::from(missed > 0);
        above += usize::from(!is_leaf);
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
    assert!(lost > 0, "a page held events that came after the roll-up");
    assert!(above > 0, "a page above the leaves is an older one");
}

/// A disk brings back a page of an index as it was before a roll-up. Its entries name the steps that the roll-up took out,
/// without their ids, and none of them is a lost event.
#[test]
fn an_index_from_before_a_roll_up_names_no_lost_event() {
    let (old, before) = rolled_up("anew-older-index");
    let (size, mut made) = (old.page_size(), 0);
    for index in ["events_of_kind", "events_of_run", "events_of_session"] {
        for page in old.pages[index].iter().copied() {
            let Some(older) = before.get((page - 1) * size..page * size) else {
                continue;
            };
            let bytes = old.with_page(page, older);
            let what = format!("{index}: page {page}");
            let opened = start(&old.home).expect("it opens");
            if opened.renewed.is_none() {
                continue;
            }
            made += 1;
            let said = renewed(&old, &bytes, &opened, &what);
            assert_eq!((said.kept.lost, said.held), (0, old.gives.held), "{what}");
            assert_eq!(Gives::of(&opened.store), old.gives, "{what}");
            opened.store.close().expect("the store closes");
            std::fs::remove_file(&said.kept.file).expect("it goes");
        }
    }
    assert!(made > 2, "{made}");
}

/// The row of the store is the one of before a roll-up, and the checks are newer. They say how many events there are, so the steps
/// that the roll-up took out do not count as lost.
#[test]
fn a_row_of_the_store_from_before_a_roll_up_counts_no_step_as_lost() {
    let (old, before) = rolled_up("anew-older-row");
    let (size, page) = (old.page_size(), old.root("store"));
    let bytes = old.with_page(page, &before[(page - 1) * size..page * size]);
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "the row of the store");
    assert_eq!((said.kept.lost, said.held), (0, old.gives.held));
    assert_eq!(said.tables, ["store"]);
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// The list of the events that a roll-up took out is the one of before it. Every page of it reads, and it lacks them all the same. The
/// start says so, since the checks name more changes than the events and the lists explain.
#[test]
fn a_list_of_what_a_roll_up_took_out_that_is_too_short_is_told() {
    let (old, before) = rolled_up("anew-short-list");
    let (size, page) = (old.page_size(), old.root("removed"));
    let mut bytes = old.with_page(page, &before[(page - 1) * size..page * size]);
    old.calls_a_used_page_free(&mut bytes);
    std::fs::write(old.file(), &bytes).expect("the file is written");
    let opened = start(&old.home).expect("a new file is made");
    let said = renewed(&old, &bytes, &opened, "the list");
    assert_eq!(said.kept.lost, 0);
    assert_eq!(said.tables, ["removed"]);
    assert_eq!(Gives::of(&opened.store), old.gives);
}

/// A page of the index of the ids lies where the list of what a roll-up took out was. So the list names events that no roll-up took
/// out, and a new file by it would lack them. The start goes on with the old one, which gives them.
#[test]
fn a_list_of_what_a_roll_up_took_out_that_names_other_events_takes_none_away() {
    let (old, _) = rolled_up("anew-other-list");
    let size = old.page_size();
    let index = &old.pages["sqlite_autoindex_events_1"];
    let leaf = index
        .iter()
        .find(|page| old.bytes[(**page - 1) * size] == 0x0a);
    let leaf = leaf.expect("a leaf of the index");
    let other = old.bytes[(leaf - 1) * size..leaf * size].to_vec();
    let mut bytes = old.with_page(old.root("removed"), &other);
    old.calls_a_used_page_free(&mut bytes);
    stopped_as(&old, &mut bytes, true);
    let opened = start(&old.home).expect("the start goes on");
    let why = opened.left.expect("it says so").why;
    assert!(why.contains("lacks events that the old one gives"), "{why}");
    assert_eq!(Gives::of(&opened.store).events, old.gives.events);
}

/// Two pages of the checks change places. Each check says its number all the same, and nothing is lost.
#[test]
fn checks_whose_pages_change_places_keep_their_numbers() {
    let (old, _) = rolled_up("anew-swapped");
    let size = old.page_size();
    let leaves = old.pages["changes"].iter().map(|page| (page - 1) * size);
    let leaves: Vec<usize> = leaves.filter(|at| old.bytes[*at] == 0x0d).collect();
    let of = |at: usize| leaves[at];
    for (one, other) in [(0, 1), (0, 3), (1, 3)] {
        let mut bytes = old.bytes.clone();
        bytes[of(one)..of(one) + size].copy_from_slice(&old.bytes[of(other)..of(other) + size]);
        bytes[of(other)..of(other) + size].copy_from_slice(&old.bytes[of(one)..of(one) + size]);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let what = format!("the pages {one} and {other}");
        let opened = start(&old.home).expect("a new file is made");
        let said = renewed(&old, &bytes, &opened, &what);
        assert_eq!((said.kept.lost, said.changed), (0, 0), "{what}");
        assert_eq!(said.tables, [""; 0], "{what}");
        assert_eq!(Gives::of(&opened.store), old.gives, "{what}");
        opened.store.close().expect("the store closes");
        std::fs::remove_file(&said.kept.file).expect("it goes");
    }
}

/// A disk garbles one sector of an index. SQLite takes garbage for the length of an entry then and says that it has no memory
/// for it. Each event reads, so the new file holds every one and nothing counts as lost. Where an entry names a change behind
/// the last one, which may be one that the store gave, no new file is made, and after a clean stop the start goes on with the
/// old one. So it is too where SQLite does not give the entry.
#[test]
fn a_garbled_sector_of_an_index_costs_no_event_and_gives_no_number_again() {
    const SECTOR: usize = 512;
    let (old, _) = rolled_up("anew-garbled");
    let size = old.page_size();
    let (mut without_memory, mut beyond, mut made) = (0, 0, 0);
    for seed in 0_u64..4_000 {
        if without_memory >= 3 && beyond >= 3 {
            break;
        }
        let (column, index) = INDEXES[usize::try_from(seed % 4).expect("a small number")];
        let name = match column {
            "id" => "sqlite_autoindex_events_1".to_owned(),
            column => format!("events_of_{column}"),
        };
        let mut drawn = DefaultHasher::new();
        seed.hash(&mut drawn);
        let mut draws = std::iter::repeat_with(|| {
            1.hash(&mut drawn);
            drawn.finish().to_le_bytes()
        });
        let [which, sector, ..] = draws.next().expect("a draw").map(usize::from);
        let leaves: Vec<usize> = (old.pages[&name].iter().map(|page| (page - 1) * size))
            .filter(|at| old.bytes[*at] == 0x0a)
            .collect();
        let at = leaves[which % leaves.len()] + sector % (size / SECTOR) * SECTOR;
        let mut bytes = old.bytes.clone();
        let garbage: Vec<u8> = draws.take(SECTOR / 8).flatten().collect();
        bytes[at..at + SECTOR].copy_from_slice(&garbage);
        std::fs::write(old.file(), &bytes).expect("the file is written");
        let connection = Connection::open(old.file()).expect("it opens");
        let (names_one, ended) = {
            let mut entries = connection.prepare(index).expect("the schema reads");
            let mut rows = entries.query([]).expect("the walk begins");
            let last = i64::try_from(old.gives.last).expect("a small number");
            let mut names_one = false;
            let ended = loop {
                match rows.next() {
                    Ok(Some(row)) => {
                        let change = row.get::<_, i64>(1).unwrap_or(0);
                        names_one |= (last + 1..last + 100_000).contains(&change);
                    }
                    Ok(None) => break None,
                    Err(error) => break error.sqlite_error_code(),
                }
            };
            (names_one, ended)
        };
        drop(connection);
        let has_no_memory = ended == Some(ErrorCode::OutOfMemory);
        if !(has_no_memory && without_memory < 3 || names_one && beyond < 3) {
            continue;
        }
        without_memory += usize::from(has_no_memory);
        beyond += usize::from(names_one);
        for is_clean in STOPS.iter().copied() {
            stopped_as(&old, &mut bytes, is_clean);
            let what = format!("{name}, {seed}, {is_clean}: {ended:?}, {names_one}");
            let alone = "nothing proves the change";
            let opened = match start(&old.home) {
                Ok(opened) => opened,
                Err(error) => {
                    let is_it = !is_clean && error.to_string().contains(alone);
                    assert!(is_it, "{what}: {error}");
                    continue;
                }
            };
            if let Some(left) = &opened.left {
                assert!(is_clean && left.why.contains(alone), "{what}");
                assert_eq!(Gives::of(&opened.store), old.gives, "{what}");
                continue;
            }
            assert!(!names_one, "{what}: the change is given again");
            made += 1;
            let said = renewed(&old, &bytes, &opened, &what);
            assert_eq!((said.kept.lost, said.changed), (0, 0), "{what}");
            assert_eq!(said.tables, [""; 0], "{what}");
            assert_eq!(Gives::of(&opened.store), old.gives, "{what}");
            opened.store.close().expect("the store closes");
            std::fs::remove_file(&said.kept.file).expect("it goes");
        }
    }
    assert!(
        without_memory > 0 && beyond > 0 && made > 0,
        "{without_memory}, {beyond}, {made}"
    );
}

/// Whatever a column of any table holds, a start never ends over the new file once the old one is out of its place: it takes the store
/// where a start without a new file did, and so does the next one. What the opening asks of a file is asked of the new one before.
#[test]
fn no_value_of_any_column_keeps_the_later_starts_from_the_store() {
    let old = Old::new("anew-values");
    let file = old.file();
    let connection = Connection::open(&file).expect("it opens");
    // The part that the questions are asked of is no file of the kind that keeps a journal beside it.
    let owes = "PRAGMA journal_mode = DELETE; INSERT OR IGNORE INTO bodies_owed SELECT reference FROM bodies;";
    connection.execute_batch(owes).expect("a body waits");
    let columns = "SELECT m.name, c.name, coalesce((SELECT k.name FROM pragma_table_info(m.name) k WHERE k.pk = 1), 'rowid') FROM sqlite_schema m JOIN pragma_table_info(m.name) c WHERE m.type = 'table'";
    let columns: Vec<[String; 3]> = {
        let mut of = connection.prepare(columns).expect("the schema reads");
        let of = of.query_map([], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]));
        (of.and_then(Iterator::collect)).expect("the schema reads")
    };
    connection.close().expect("it closes");
    let whole = std::fs::read(&file).expect("it reads");
    let opens = |renews: bool| {
        let opened = opens_with(&old.home, schema::MIGRATIONS, Pause::none(), renews)?;
        let (renewed, left) = (opened.renewed, opened.left);
        opened.store.close().expect("the store closes");
        Ok::<_, OpenError>((renewed, left))
    };
    let (mut made, mut left_by_the_opening) = (0, 0);
    for [table, column, key] in &columns {
        for value in [
            "-1",
            "9223372036854775807",
            "CAST(x'ff80' AS TEXT)",
            "x'07'",
        ] {
            let what = format!("{table}.{column} = {value}");
            let changed = |is_clean: bool| {
                std::fs::write(&file, &whole).expect("the file is written");
                let connection = Connection::open(&file).expect("it opens");
                let settings = "PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON";
                connection.execute_batch(settings).expect("the settings");
                let marks = connection.execute("UPDATE store SET clean = ?1", [is_clean]);
                marks.expect("the mark");
                let sql = format!(
                    "UPDATE {table} SET {column} = {value} WHERE {key} = (SELECT max({key}) FROM {table})"
                );
                let changed = connection.execute(&sql, []);
                connection.close().expect("it closes");
                // A column of the schema takes no value of another kind, and some tables are empty here.
                changed.is_ok_and(|many| many > 0)
            };
            if !changed(false) {
                continue;
            }
            let before = std::fs::read(&file).expect("it reads");
            let would = would_open(&file, schema::MIGRATIONS).is_ok();
            assert!(std::fs::read(&file).expect("it reads") == before, "{what}");
            let does = opens(false).is_ok();
            assert!(does || !would, "{what}: the opening asks for more");
            // A mark that is neither of the two counts as that of a close, and this opening looks at no more than the last rows then.
            let is_marked = [&table[..], column] == ["store", "clean"];
            assert!(would || !does || is_marked, "{what}: it takes the file");
            let damaged = || {
                assert!(changed(true));
                let mut bytes = std::fs::read(&file).expect("it reads");
                old.calls_a_used_page_free(&mut bytes);
                std::fs::write(&file, &bytes).expect("the file is written");
            };
            damaged();
            if opens(false).is_err() {
                continue;
            }
            damaged();
            let (renewed, left) = opens(true).unwrap_or_else(|why| panic!("{what}: {why}"));
            let again = opens(true);
            let again = again.unwrap_or_else(|why| panic!("{what}, the next start: {why}"));
            if let Some(twice) = again.0 {
                // The start before went on with the file, and its writes mended what had been in the way.
                assert!(renewed.is_none(), "{what}: the new file is whole");
                std::fs::remove_file(twice.kept.file).expect("it goes");
            }
            made += usize::from(renewed.is_some());
            let counts = ["replaced", "kept_out", "refused", "contested"];
            if table == "store" && counts.contains(&&column[..]) {
                assert!(renewed.is_some(), "{what}: a count ends no making");
            }
            if let Some(left) = left.filter(|left| left.why.starts_with("no start takes the new")) {
                assert!(!left.for_now, "{what}: the file itself is the reason");
                left_by_the_opening += 1;
            }
            if let Some(renewed) = renewed {
                std::fs::remove_file(renewed.kept.file).expect("it goes");
            }
            let _ = std::fs::remove_file(old.home.folder().join(PART));
        }
    }
    assert!(
        made > 20 && left_by_the_opening > 0,
        "{made}, {left_by_the_opening}"
    );
}

/// A name says when the new file was made and how many events were lost, and only such a name is one.
#[test]
fn the_name_of_an_old_file_says_when_it_was_and_what_was_lost() {
    let at: Timestamp = "2026-05-04T03:02:01.987Z".parse().expect("a time");
    let name = Kept::name(at, 12);
    assert_eq!(name, "hive.db.damaged-2026-05-04T03-02-01Z-lost-12");
    let kept = Kept::of(PathBuf::from(&name)).expect("it is one");
    assert_eq!(kept.at, "2026-05-04T03:02:01.000Z".parse().expect("a time"));
    assert_eq!(kept.lost, 12);
    for other in [
        "hive.db",
        "hive.db.damaged-",
        "hive.db.damaged-2026-05-04T03-02-01Z",
        "hive.db.damaged-2026-05-04T03-02-01Z-lost-",
        "hive.db.damaged-2026-05-04-lost-1",
        "hive.db.damaged-2026-05-04T03-02-01Z-lost-1-wal",
    ] {
        assert_eq!(Kept::of(PathBuf::from(other)), None, "{other}");
    }
}
