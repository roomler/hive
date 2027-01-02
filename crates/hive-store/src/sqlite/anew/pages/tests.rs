//! Pages laid into a file by hand: which of them say a change, and which are passed over.

use std::io::Write as _;
use std::path::PathBuf;

use hive_testkit::runner::home::Home;

use super::super::tests::{NAMING, greatest_given};
use super::*;
use crate::sqlite::schema;

/// The bytes of a page here.
const SIZE: usize = 4_096;

/// The first page of a tree.
fn begin(trees: &Trees, name: &str) -> u32 {
    let of = TREES.iter().position(|(tree, _)| *tree == name);
    let mut begin = trees.begin.iter().filter(|(_, tree)| *tree == of);
    begin.next().expect("the tree is there").0
}

/// A database with the tables of a store, in which the pages of `changes` name these, and its bytes.
fn store(home: &Home, name: &str, changes: &[i64]) -> (PathBuf, Vec<u8>, Trees) {
    filled(home, name, |connection| {
        for change in changes {
            let put = "INSERT INTO changes VALUES (?1, 4000000000)";
            connection.execute(put, [change]).expect("it is written");
        }
    })
}

/// The same with whatever is written into it.
fn filled(home: &Home, name: &str, fills: impl FnOnce(&Connection)) -> (PathBuf, Vec<u8>, Trees) {
    let file = home.folder().join(name);
    let _ = std::fs::remove_file(&file);
    let connection = Connection::open(&file).expect("it opens");
    for migration in schema::MIGRATIONS {
        connection
            .execute_batch(migration.sql)
            .expect("the schema is made");
    }
    fills(&connection);
    let trees = Trees::of(&connection).expect("the schema reads");
    connection.close().expect("it closes");
    let bytes = std::fs::read(&file).expect("it reads");
    assert_eq!(trees.size, SIZE);
    (file, bytes, trees)
}

/// The only page of `changes` of such a database.
fn page(home: &Home, change: i64) -> Vec<u8> {
    let (_, bytes, trees) = store(home, &format!("of-{change}.db"), &[change]);
    page_of(&bytes, begin(&trees, "changes"))
}

fn page_of(bytes: &[u8], page: u32) -> Vec<u8> {
    let end = page as usize * SIZE;
    bytes[end - SIZE..end].to_vec()
}

fn named(change: i64, page: u32, is_proven: bool) -> Option<Latest> {
    Some(Latest {
        change,
        page,
        is_proven,
    })
}

/// What the pages say that count.
fn latest(file: &Path, trees: &Trees) -> Result<Option<Latest>, Stop> {
    super::latest(file, trees).map(|said| said.latest)
}

/// A journal as SQLite writes one.
struct Journal {
    bytes: Vec<u8>,
    sum: [u32; 2],
    round: [u32; 2],
}

impl Journal {
    fn new() -> Self {
        let round = [0x5eed_7000, 0xabcd_ef01];
        let mut bytes = Vec::new();
        let size = u32::try_from(SIZE).expect("a short page");
        for word in [MAGIC, 3_007_000, size, 0, round[0], round[1]] {
            bytes.extend(word.to_be_bytes());
        }
        let sum = summed(false, [0; 2], &bytes);
        bytes.extend(sum.iter().flat_map(|word| word.to_be_bytes()));
        Self { bytes, sum, round }
    }

    /// Takes a page, with the mark of an end or without.
    fn takes(&mut self, number: u32, page: &[u8], ends: bool) -> &mut Self {
        let begin = self.bytes.len();
        for word in [number, u32::from(ends), self.round[0], self.round[1]] {
            self.bytes.extend(word.to_be_bytes());
        }
        self.sum = summed(false, self.sum, &self.bytes[begin..begin + 8]);
        self.sum = summed(false, self.sum, page);
        let sum = self.sum;
        (self.bytes).extend(sum.iter().flat_map(|word| word.to_be_bytes()));
        self.bytes.extend(page);
        self
    }
}

/// A page names its changes wherever it lies: behind the last page of the database, or in the journal. Two pages prove a change, and two
/// forms of one page do not.
#[test]
fn a_page_names_its_changes_wherever_it_lies() {
    let home = Home::new("pages-anywhere").expect("a home of the kit");
    let (file, mut bytes, trees) = store(&home, "store.db", &[3, 5]);
    let own = begin(&trees, "changes");
    let of = |bytes: &[u8]| {
        std::fs::write(&file, bytes).expect("it is written");
        latest(&file, &trees).expect("it reads")
    };
    assert_eq!(of(&bytes), named(5, own, false));
    let behind = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    bytes.extend(page(&home, 4));
    assert_eq!(of(&bytes), named(5, own, false), "one of before");
    bytes.extend(page(&home, 5));
    assert_eq!(of(&bytes), named(5, own, true), "another page");
    bytes.extend(page(&home, 7));
    assert_eq!(of(&bytes), named(7, behind + 2, false), "a later one");
    let (mut journal, journals) = (Journal::new(), beside(&file, JOURNAL));
    journal.takes(behind + 2, &page(&home, 7), true);
    std::fs::write(&journals, &journal.bytes).expect("it is written");
    assert_eq!(of(&bytes), named(7, behind + 2, false), "the same page");
    journal.takes(own, &page(&home, 7), true);
    std::fs::write(&journals, &journal.bytes).expect("it is written");
    assert_eq!(of(&bytes), named(7, behind + 2, true), "another one");
    journal.takes(own, &page(&home, 9), true);
    std::fs::write(&journals, &journal.bytes).expect("it is written");
    assert_eq!(of(&bytes), named(9, own, false), "a later one");
    // No system gives the bytes of a folder. That is an error of the disk, and not one of the file.
    std::fs::remove_file(&journals).expect("it goes");
    std::fs::create_dir(&journals).expect("a folder in its place");
    let refusal = (latest(&file, &trees).expect_err("no answer")).refusal(&file);
    let why = "the disk does not give the whole file";
    assert!(refusal.why.contains(why), "{}", refusal.why);
    assert!(!refusal.is_of_the_file, "the next start tries again");
}

/// A commit whose end is not in the journal names nothing where the journal simply stops. Where a part does not hold in which the end may
/// have stood, its changes are said apart. What ended before the writer went on names its changes, also behind such a part.
#[test]
fn only_a_commit_that_ended_names_a_change() {
    let home = Home::new("pages-commits").expect("a home of the kit");
    let (file, _, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let says = |journal: &[u8]| {
        std::fs::write(beside(&file, JOURNAL), journal).expect("it is written");
        let said = super::latest(&file, &trees).expect("it reads");
        (said.latest.map_or(0, |latest| latest.change), said.cut)
    };
    let pages = [6, 7, 8, 9, 10].map(|change| page(&home, change));
    let [six, seven, eight, nine, ten] = &pages;
    let frame = BEFORE + SIZE;
    // A commit of two pages that ended, and one that did not.
    let mut ended = Journal::new();
    ended.takes(own, six, false).takes(own, six, true);
    let two = ended.bytes.len();
    ended.takes(own, seven, false).takes(own, eight, false);
    let unended = ended.bytes.clone();
    assert_eq!(says(&unended), (6, None), "the journal ends");
    assert_eq!(says(&unended[..unended.len() - 1]), (6, None), "in a page");
    let older = |rounds: u32, other: u32, ends: &[bool]| {
        let mut of_before = Journal::new();
        of_before.round = [of_before.round[0].wrapping_sub(rounds), other];
        for (page, ends) in [nine, ten].into_iter().zip(ends) {
            of_before.takes(own, page, *ends);
        }
        [&unended[..], &of_before.bytes[HEAD..]].concat()
    };
    assert_eq!(says(&older(1, 3, &[false; 2])), (6, None), "an older round");
    let took = older(ROUNDS, 3, &[true, false]);
    assert_eq!(says(&took), (9, None), "a commit of it is in the database");
    let took = older(1, 3, &[false, true]);
    assert_eq!(says(&took), (10, None), "one of two pages");
    // Three rounds: the commit of the oldest one takes none of the pages before it with it.
    let mut three = Journal::new();
    three.takes(own, six, true).takes(own, ten, false);
    for (round, change, ends) in [(1, nine, false), (2, eight, true)] {
        let mut of_before = Journal::new();
        of_before.round = [of_before.round[0] - round, 3];
        of_before.takes(own, change, ends);
        three.bytes.extend(&of_before.bytes[HEAD..]);
    }
    assert_eq!(says(&three.bytes), (8, None), "of three rounds");
    // How far the pages without an end go is said apart, and not where a part is damaged.
    let goes_to = |journal: &[u8]| {
        std::fs::write(beside(&file, JOURNAL), journal).expect("it is written");
        (super::latest(&file, &trees).expect("it reads")).unended
    };
    assert_eq!(goes_to(&unended[..two]), None, "each commit ended");
    assert_eq!(goes_to(&unended), Some(8), "the journal ends");
    assert_eq!(goes_to(&unended[..two + BEFORE]), None, "no byte of a page");
    let in_it = &unended[..unended.len() - 1];
    assert_eq!(goes_to(in_it), Some(8), "in its last page");
    let in_it = &unended[..two + BEFORE + SIZE - 1];
    assert_eq!(goes_to(in_it), Some(7), "in its first page");
    assert_eq!(goes_to(&older(1, 3, &[true])), Some(9), "an older round");
    let zeros = [&unended[..], &vec![0; frame]].concat();
    assert_eq!(goes_to(&zeros), None, "a damaged part");
    let other = 0xabcd_ef01;
    for (rounds, other) in [(3, other), (ROUNDS + 1, 3), (0, 3)] {
        let none = says(&older(rounds, other, &[false]));
        assert_eq!(none, (6, Some(9)), "{rounds} {other}: no older round");
    }
    let zeros = [&unended[..], &vec![0; frame]].concat();
    assert_eq!(says(&zeros), (6, Some(8)), "nobody knows what stood there");
    // They are no page of an older round, also where the round of this one has a low number.
    let mut low = Journal::new();
    for (at, word) in [5, 3].into_iter().enumerate() {
        low.bytes[16 + 4 * at..][..4].copy_from_slice(&u32::to_be_bytes(word));
    }
    low.sum = summed(false, [0; 2], &low.bytes[..24]);
    let sum = low.sum.map(u32::to_be_bytes);
    low.bytes[24..HEAD].copy_from_slice(sum.as_flattened());
    low.round = [5, 3];
    low.takes(own, six, true).takes(own, seven, false);
    assert_eq!(says(&low.bytes), (6, None), "a low number");
    low.bytes.extend(vec![0; frame]);
    assert_eq!(says(&low.bytes), (6, Some(7)), "zeros behind it");
    // The end is there, and one page of its commit does not hold.
    ended.takes(own, eight, true);
    assert_eq!(says(&ended.bytes), (8, None), "a whole commit");
    let hurt = |journal: &[u8], at: usize| {
        let mut journal = journal.to_vec();
        journal[at + BEFORE + SIZE / 2] ^= 1;
        journal
    };
    assert_eq!(says(&hurt(&ended.bytes, two)), (6, Some(8)), "the last one");
    let mut goes_on = Journal {
        bytes: ended.bytes.clone(),
        ..ended
    };
    goes_on.takes(own, nine, false);
    assert_eq!(says(&hurt(&goes_on.bytes, two)), (8, None), "one before");
    goes_on.takes(own, nine, true);
    assert_eq!(says(&hurt(&goes_on.bytes, two)), (9, None), "both ended");
    // The pages say of which round they are where the head does not.
    for at in [0, 9, 17, 22, 26] {
        let mut journal = goes_on.bytes.clone();
        journal[at] ^= 1;
        assert_eq!(says(&journal), (9, None), "the head, at {at}");
    }
    goes_on.bytes[..HEAD + BEFORE].fill(0);
    assert_eq!(says(&goes_on.bytes), (9, None), "the first page as well");
    let mut alone = Journal::new();
    alone.takes(own, six, true).bytes[17] ^= 1;
    assert_eq!(says(&alone.bytes), (5, Some(6)), "no page says it");
}

/// A stop between two commits leaves no open end, whatever older rounds left behind the last one: each commit of theirs to its end, and where the
/// writer cut the file to its length, the begin of one and a part of a page. Every other end is an open one, whatever its pages name.
#[test]
fn a_journal_that_ends_between_two_commits_has_no_open_end() {
    let home = Home::new("pages-open").expect("a home of the kit");
    let (file, _, trees) = store(&home, "store.db", &[5]);
    let (own, five) = (begin(&trees, "changes"), page(&home, 5));
    let is_open = |journal: &[u8]| {
        std::fs::write(beside(&file, JOURNAL), journal).expect("it is written");
        let said = super::latest(&file, &trees).expect("it reads");
        assert_eq!((said.cut.unwrap_or(5), said.unended.unwrap_or(5)), (5, 5));
        said.ends_open
    };
    // Each page names the change that the file has, so the numbers say nothing.
    let of = |before: u32, ends: &[bool]| {
        let mut journal = Journal::new();
        journal.round = [journal.round[0] - before, 3 + before];
        for ends in ends {
            journal.takes(own, &five, *ends);
        }
        journal.bytes.split_off(HEAD)
    };
    let head = Journal::new().bytes;
    let mut this = Journal::new();
    this.takes(own, &five, false).takes(own, &five, true);
    let frame = BEFORE + SIZE;
    let behind = |parts: &[&[u8]]| [&this.bytes, &parts.concat()[..]].concat();
    for (what, journal) in [
        ("no journal", Vec::new()),
        ("its head", head.clone()),
        ("this round", this.bytes.clone()),
        ("an older one", behind(&[&of(1, &[false, true, true])])),
        (
            "two of them",
            behind(&[&of(1, &[true]), &of(2, &[false, true])]),
        ),
    ] {
        assert!(!is_open(&journal), "{what}");
    }
    let mut open = Journal::new();
    open.takes(own, &five, true).takes(own, &five, false);
    let mut hurt = of(1, &[false, true, true]);
    hurt[2 * frame - 1] ^= 1;
    let mut garbled = this.bytes.clone();
    garbled[20] ^= 1;
    for (what, journal) in [
        ("a part of its head", head[..HEAD - 1].to_vec()),
        ("its head does not hold", garbled),
        ("a commit without its end", open.bytes.clone()),
        (
            "a part of its first page",
            open.bytes[..HEAD + frame + 1].to_vec(),
        ),
        ("zeros", behind(&[&vec![0; frame]])),
        ("less than a page of them", behind(&[&[0; 9]])),
        (
            "an older round without its end",
            behind(&[&of(1, &[true, false])]),
        ),
        (
            "the same before another",
            behind(&[&of(1, &[false]), &of(2, &[true])]),
        ),
        ("a part of it does not hold", behind(&[&hurt])),
        ("a part before the last commit", {
            let mut journal = this.bytes.clone();
            journal[HEAD + frame - 1] ^= 1;
            let mut goes_on = Journal {
                bytes: journal,
                ..this
            };
            goes_on.takes(own, &five, true).takes(own, &five, true);
            goes_on.bytes
        }),
    ] {
        assert!(is_open(&journal), "{what}");
    }
    // The writer cuts a long journal to one length. A file of any other length was cut by something else.
    let limit = usize::try_from(LIMIT).expect("a length");
    let many = limit / frame + 1;
    let cut = of(1, &vec![false; many]);
    let older = [&open.bytes[..HEAD + frame], &cut].concat();
    let unended = [&open.bytes[..], &cut].concat();
    let mut same = Journal::new();
    same.takes(own, &five, true);
    for _ in 0..many {
        same.takes(own, &five, false);
    }
    for (what, journal, goes_to, opens) in [
        ("cut by the writer", &older, limit, false),
        ("shorter", &older, limit - 1, true),
        ("longer", &older, limit + 1, true),
        ("this round", &same.bytes, limit, true),
        ("this round before an older one", &unended, limit, true),
    ] {
        assert_eq!(is_open(&journal[..goes_to]), opens, "{what}");
    }
}

/// The pages of a file say which events it has, without SQLite and without its journal: each that SQLite gives, with the same text, also one that
/// continues on other pages, and also where nothing leads to its page. One whose text or whose check changed is none.
#[test]
fn the_pages_of_a_file_give_its_events_by_their_checks() {
    let home = Home::new("pages-events").expect("a home of the kit");
    let store = Uuid::from_u128(7);
    let long = |event: u32| {
        format!(
            "{{\"event\":{event},\"text\":\"{}\"}}",
            "a".repeat(3 * SIZE)
        )
    };
    let texts: Vec<String> = (1..=60)
        .map(|event| match event {
            9 | 18 => long(event),
            // The lengths about the one at which a text continues on another page.
            20..50 => "b".repeat(SIZE - 100 + event as usize),
            _ => format!("{{\"event\":{event}}}"),
        })
        .collect();
    let (file, bytes, trees) = filled(&home, "events.db", |connection| {
        let row = "INSERT INTO store (one, id, last, held, unread) VALUES (1, ?1, 60, 60, 0)";
        let store = [store.as_bytes().as_slice()];
        connection.execute(row, store).expect("it is written");
        let mut before = store[0].to_vec();
        for (change, text) in (1_i64..).zip(&texts) {
            let check = check_of(&before, text);
            before = check.to_be_bytes().to_vec();
            let put = "INSERT INTO changes VALUES (?1, ?2)";
            connection
                .execute(put, [change, i64::from(check)])
                .expect("it is written");
            let id = Uuid::from_u128(100 + change.unsigned_abs() as u128);
            let put =
                "INSERT INTO events (change, id, first, unread, text) VALUES (?1, ?2, ?1, 1, ?3)";
            let of = rusqlite::params![change, id.as_bytes(), text];
            connection.execute(put, of).expect("it is written");
        }
    });
    let gives = |bytes: &[u8]| {
        std::fs::write(&file, bytes).expect("it is written");
        let by_page = ByPage::of(&file, trees.page_size()).expect("it opens");
        let mut events = BTreeMap::new();
        let each = |change, text: &str| {
            events.insert(change, text.to_owned());
            Ok(())
        };
        by_page.each_event(store, each).expect("it reads");
        (by_page.stores().expect("it reads"), events)
    };
    let all: BTreeMap<i64, String> = (1..).zip(texts.iter().cloned()).collect();
    let (stores, events) = gives(&bytes);
    assert_eq!(stores, [store]);
    let differs = |change: &&i64| events.get(change) != all.get(change);
    let differ: Vec<_> = all.keys().filter(differs).collect();
    assert!(differ.is_empty() && events.len() == all.len(), "{differ:?}");
    // Neither the head of the file is asked for nor the page that leads to the others.
    let mut hurt = bytes.clone();
    let above = begin(&trees, "events") as usize * SIZE;
    for page in [0..SIZE, above - SIZE..above] {
        hurt[page].fill(0);
    }
    assert!(gives(&hurt) == (vec![store], events.clone()));
    // A letter of a text, on its own page and on one behind it, wherever a page of before still has it, and the check of an event, which is
    // that before the next one as well.
    let further = bytes
        .chunks(SIZE)
        .position(|page| page[4..].iter().all(|there| *there == b'a'));
    let further = further.expect("a page of one text") * SIZE;
    for part in [
        &b"{\"event\":9,"[..],
        b"{\"event\":12}",
        &bytes[further..further + SIZE],
    ] {
        let mut hurt = bytes.clone();
        for (at, there) in bytes.windows(part.len()).enumerate() {
            hurt[at + 5] ^= u8::from(there == part);
        }
        let (_, gives) = gives(&hurt);
        let lacks: Vec<_> = events
            .keys()
            .filter(|change| !gives.contains_key(change))
            .collect();
        assert_eq!(lacks.len(), 1, "{}: {lacks:?}", part.len());
    }
    let (_, none) = {
        std::fs::write(&file, &bytes).expect("it is written");
        let connection = Connection::open(&file).expect("it opens");
        let goes = "UPDATE changes SET \"check\" = \"check\" + 1 WHERE change = 3";
        connection.execute(goes, []).expect("it is changed");
        connection.close().expect("it closes");
        gives(&std::fs::read(&file).expect("it reads"))
    };
    assert!(!none.contains_key(&3) && !none.contains_key(&4));
    assert_eq!(none.len(), all.len() - 2);
}

/// The sums are those of SQLite, in either order of the bytes.
#[test]
fn a_journal_of_sqlite_holds_to_its_end() {
    let home = Home::new("pages-sums").expect("a home of the kit");
    let (file, _, trees) = store(&home, "store.db", &[5]);
    let writes = Connection::open(&file).expect("it opens");
    let goes = "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = OFF;
        INSERT INTO changes VALUES (6, 1); INSERT INTO removed VALUES (zeroblob(16), 6);";
    writes.execute_batch(goes).expect("they are written");
    let commits = Commits::of(&file, trees.size).expect("it reads");
    assert!(!commits.may_be_cut && !commits.ended.contains(&false));
    let frames = std::fs::metadata(beside(&file, JOURNAL)).expect("it is there");
    let all = (frames.len() - HEAD as u64) / (BEFORE + SIZE) as u64;
    assert_eq!(commits.ended.len() as u64, all);
    assert!(all >= 2, "{all}");
    drop(writes);
    let bytes: Vec<u8> = (1..=16).collect();
    assert_eq!(
        summed(true, [0; 2], &bytes),
        [0x1014_181c, 0x232a_3138],
        "the other order"
    );
}

/// No tree leads to a page of a write of which the page above it did not reach the disk. The rows of `latest` name the later change of
/// their two there, where nothing says so but the numbers.
#[test]
fn a_page_to_which_no_tree_leads_names_what_stands_in_it() {
    let home = Home::new("pages-alone").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let alone = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    let of = |page: &[u8]| {
        std::fs::write(&file, [&bytes[..], page].concat()).expect("it is written");
        latest(&file, &trees).expect("it reads")
    };
    let rows = |table: &str, rows: &str| {
        let (_, bytes, trees) = filled(&home, &format!("{table}.db"), |connection| {
            let put = format!("PRAGMA foreign_keys = OFF; INSERT INTO {table} VALUES {rows}");
            connection.execute_batch(&put).expect("they are written");
        });
        page_of(&bytes, begin(&trees, table))
    };
    assert_eq!(
        of(&rows("latest", "(2, 7), (4, 9)")),
        named(9, alone, false)
    );
    // A check is drawn from all the numbers of its size, so one may be that of a change, and not each of a page is.
    for checks in ["(3, 9), (4, 4000000000)", "(3, 9), (4, 2)"] {
        assert_eq!(of(&rows("changes", checks)), named(5, own, false));
    }
    // Where a tree leads to it, the tree says what the second number is.
    let mut bytes = bytes.clone();
    let checks = rows("changes", "(3, 9)");
    bytes[(own as usize - 1) * SIZE..][..SIZE].copy_from_slice(&checks);
    std::fs::write(&file, &bytes).expect("it is written");
    assert_eq!(
        latest(&file, &trees).expect("it reads"),
        named(3, own, false)
    );
}

/// The number of a row, where it has one, and the kind of each column with what it holds.
type Of<'a> = (Option<u32>, &'a [(u8, u16)]);

const NONE: (u8, u16) = (0, 0);
const ID_OF_16: (u8, u16) = (44, 0);
const TEXT: (u8, u16) = (19, 0);

/// A leaf with these rows or entries. A whole number has two bytes here, and all the rest holds zeros.
fn leaf(rows: &[Of<'_>]) -> Vec<u8> {
    let short = |many: usize| u8::try_from(many).expect("a short row");
    let mut page = vec![0; SIZE];
    page[0] = if rows[0].0.is_some() { 13 } else { 10 };
    page[4] = short(rows.len());
    let mut at = SIZE;
    for (place, (row, columns)) in rows.iter().enumerate() {
        let mut record = vec![short(columns.len() + 1)];
        record.extend(columns.iter().map(|(kind, _)| *kind));
        for (kind, number) in *columns {
            let long = length(u64::from(*kind)).expect("a kind");
            match kind {
                2 => record.extend(number.to_be_bytes()),
                _ => record.resize(record.len() + long, 0),
            }
        }
        let mut cell = vec![short(record.len())];
        if let Some(row) = row {
            let bits = |from: u32| u8::try_from(row >> from & 0x7f).expect("seven bits");
            cell.extend([0x80 | bits(14), 0x80 | bits(7), bits(0)]);
        }
        cell.extend(record);
        at -= cell.len();
        page[at..][..cell.len()].copy_from_slice(&cell);
        let begins = u16::try_from(at).expect("a short page");
        page[8 + 2 * place..][..2].copy_from_slice(&begins.to_be_bytes());
    }
    page
}

/// Each form of a row or an entry with a change names it on a page to which no tree leads, also where a disk changed the kind of
/// another column. The other numbers in them are none.
#[test]
fn each_form_of_a_row_names_its_change_on_any_page() {
    let home = Home::new("pages-forms").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let alone = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    let of = |row: Of<'_>| {
        std::fs::write(&file, [&bytes[..], &leaf(&[row])].concat()).expect("it is written");
        latest(&file, &trees).expect("it reads")
    };
    let (change, other) = ((2, 700), (2, 900));
    let event = [&[NONE, ID_OF_16, other][..], &[TEXT; 9], &[other, TEXT]].concat();
    let before = [NONE, ID_OF_16, change, other, other, TEXT];
    let of_the_store = [&before[..], &[other; 5]].concat();
    for (what, row, columns) in [
        ("an event", Some(700), &event[..]),
        ("a check or a roll-up", Some(700), &[NONE, (2, 2)]),
        ("the row of the store", Some(1), &of_the_store),
        ("an id or a kind", None, &[TEXT, change]),
        ("a run that is garbled", None, &[TEXT, change, change]),
        ("a change that was left", None, &[TEXT, change, TEXT, TEXT]),
        ("a group", None, &[TEXT, TEXT, change, other, TEXT]),
        (
            "one of the first schema",
            None,
            &[TEXT, TEXT, change, other],
        ),
    ] {
        assert_eq!(of((row, columns)), named(700, alone, false), "{what}");
    }
    for (what, row, columns) in [
        ("a body", None, &[TEXT, change, other][..]),
        ("a difference", Some(6), &[ID_OF_16, change, other, TEXT]),
        ("a run with another row", None, &[ID_OF_16, change, other]),
    ] {
        assert_eq!(of((row, columns)), named(5, own, false), "{what}");
    }
}

/// The columns of a row may be garbled, and its number is left. It proves no change, and it counts where no row stands behind it,
/// but on a page that reads as one of another table. Two forms of one page count both. A number without room hides none that has it.
#[test]
fn the_number_of_a_garbled_row_counts_on_any_page() {
    let home = Home::new("pages-numbers").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let alone = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    let of = |pages: &[&[Of<'_>]], journal: &[Of<'_>]| {
        let pages: Vec<u8> = pages.iter().flat_map(|rows| leaf(rows)).collect();
        std::fs::write(&file, [&bytes[..], &pages].concat()).expect("it is written");
        let frame = Journal::new()
            .takes(alone, &leaf(journal), true)
            .bytes
            .clone();
        std::fs::write(beside(&file, JOURNAL), frame).expect("it is written");
        latest(&file, &trees).expect("it reads")
    };
    let check = [NONE, (2, 2)];
    let (reads, of_before): (Of<'_>, Of<'_>) = ((Some(700), &check), (Some(3), &check));
    let garbled = |row: u32| -> Of<'_> { (Some(row), &[NONE, TEXT]) };
    let data = [(2, 1), ID_OF_16, (2, 1), (2, 1), TEXT];
    let of_another: Of<'_> = (Some(900), &data);
    let none = &[of_before][..];
    assert_eq!(of(&[&[garbled(700)]], none), named(700, alone, false));
    assert_eq!(
        of(&[&[reads], &[garbled(700)]], none),
        named(700, alone, false)
    );
    assert_eq!(
        of(
            &[&[of_before, garbled(700)], &[of_before, garbled(700)]],
            none
        ),
        named(700, alone, false)
    );
    assert_eq!(
        of(&[&[garbled(700)]], &[garbled(600)]),
        named(700, alone, false)
    );
    assert_eq!(of(&[&[reads, of_another]], none), named(900, alone, false));
    assert_eq!(of(&[&[of_another]], none), named(5, own, false));
    let without_room = garbled(2_000_000);
    assert_eq!(
        of(&[&[garbled(700), without_room]], none),
        named(700, alone, false)
    );
}

/// A number for which a file has no room is none that its store gave. The room is that of the longer one, where the head of a file
/// says another length than it has.
#[test]
fn a_number_without_room_is_no_change() {
    let home = Home::new("pages-room").expect("a home of the kit");
    let (_, bytes, _) = store(&home, "store.db", &[]);
    let room = i64::try_from(bytes.len() / 4).expect("a small file");
    for (most, journal) in [(room, 0), (room + 1_024, SIZE)] {
        let (file, bytes, trees) = store(&home, "store.db", &[5, most, most + 1]);
        let own = begin(&trees, "changes");
        std::fs::write(beside(&file, JOURNAL), vec![0; journal]).expect("it is written");
        let latest = |file| latest(file, &trees).expect("it reads");
        assert_eq!(latest(&file), named(most, own, false));
        // The last pages of the file are lost, which are empty here.
        let end = own as usize * SIZE;
        std::fs::write(&file, &bytes[..end]).expect("it is written");
        let left = if most == room { most } else { 5 };
        assert_eq!(latest(&file), named(left, own, false));
    }
}

/// Of a row that a disk garbled the number may be left alone. The last row of a page may be that of a later change, and one before a
/// row that reads is not.
#[test]
fn a_row_without_its_columns_names_a_change_where_no_row_stands_behind_it() {
    let home = Home::new("pages-garbled").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[3, 200, 300]);
    let own = begin(&trees, "changes");
    // The number of the row in two bytes, the length of the head of its columns, and the first of them, which is none.
    for (of, latest_one) in [([0x81, 0x48, 3, 0], 300), ([0x82, 0x2c, 3, 0], 16_383)] {
        let mut bytes = bytes.clone();
        let row = bytes.windows(4).position(|part| part == of);
        bytes[row.expect("the row")..][..4].copy_from_slice(&[0xff, 0x7f, 3, 11]);
        std::fs::write(&file, &bytes).expect("it is written");
        let found = latest(&file, &trees).expect("it reads");
        assert_eq!(found, named(latest_one, own, false));
    }
}

/// Each place of a tree in which SQLite finds a change counts by itself on a page that the tree leads to, though the page reads as one of
/// another table and nothing else in it names one, or as none since no row of it has the size that its columns make. On a page to which
/// no tree leads it does not, but for those of such garbled rows of a table.
#[test]
fn each_place_of_each_tree_names_a_change_by_itself() {
    let home = Home::new("pages-places").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let alone = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    let data = [(2, 1), ID_OF_16, (2, 1), (2, 1), TEXT];
    for (tree, places) in TREES {
        for place in places {
            let page = match (places.contains(&NUMBER), *place) {
                (true, NUMBER) => leaf(&[(Some(3), &data), (Some(900), &data)]),
                (true, _) => leaf(&[(Some(3), &data), (Some(4), &[TEXT, (2, 900), TEXT])]),
                (_, SECOND) => leaf(&[(None, &[TEXT, (2, 900), TEXT])]),
                (_, THIRD) => leaf(&[(None, &[TEXT, TEXT, (2, 900), TEXT])]),
                _ => leaf(&[(None, &[TEXT, TEXT, TEXT, (2, 900)])]),
            };
            // The kind of another column changes: of one behind the number, or before it where that is read from the end.
            let mut of_no_size = page.clone();
            for row in 0..usize::from(page[4]) {
                let cell = two(&page[8 + 2 * row..]);
                let kinds = cell + if page[0] == 13 { 5 } else { 2 };
                let many = usize::from(page[kinds - 1]) - 1;
                of_no_size[kinds + if *place == LAST { 0 } else { many - 1 }] += 2;
            }
            for (page, what) in [(page, "another"), (of_no_size, "no size")] {
                let mut led_to = bytes.clone();
                let begin = begin(&trees, tree);
                led_to[(begin as usize - 1) * SIZE..][..SIZE].copy_from_slice(&page);
                std::fs::write(&file, &led_to).expect("it is written");
                let found = latest(&file, &trees).expect("it reads");
                assert_eq!(found, named(900, begin, false), "{tree} {place} {what}");
                std::fs::write(&file, [&bytes[..], &page].concat()).expect("it is written");
                let found = latest(&file, &trees).expect("it reads");
                let counts = what == "no size" && places.contains(&NUMBER);
                let expected = match counts {
                    true => named(900, alone, false),
                    false => named(5, own, false),
                };
                assert_eq!(found, expected, "{tree} {place} {what}: no tree");
            }
        }
    }
}

/// The size of a row is a number of 32 bits, whatever stands before those in it. SQLite gives such a row.
#[test]
fn the_size_of_a_row_is_cut_as_sqlite_does() {
    let home = Home::new("pages-size").expect("a home of the kit");
    let (file, mut bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let entries = begin(&trees, "events_of_kind");
    // The number at the end of an entry is found by the size.
    let entry = [TEXT, TEXT, TEXT, (2, 900)];
    for (begin, row, change) in [
        (own, (Some(700), &[NONE, (2, 2)][..]), 700),
        (entries, (None, &entry[..]), 900),
    ] {
        let mut page = leaf(&[row]);
        let row = two(&page[8..]);
        page[row - 5..row].copy_from_slice(&[0x90, 0x80, 0x80, 0x80, 0x80]);
        page[8..10].copy_from_slice(&u16::try_from(row - 5).expect("a short page").to_be_bytes());
        bytes[(begin as usize - 1) * SIZE..][..SIZE].copy_from_slice(&page);
        std::fs::write(&file, &bytes).expect("it is written");
        let found = latest(&file, &trees).expect("it reads");
        assert_eq!(found, named(change, begin, false));
    }
    let connection = Connection::open(&file).expect("it opens");
    let gives = connection.query_row("SELECT change FROM changes", [], |row| row.get(0));
    assert_eq!(gives, Ok(700));
}

/// One bit makes one column of two, and the sizes still hold. Such a row looks like one of a table that names no change, and it names
/// its own where the tree leads to it. SQLite gives it then.
#[test]
fn a_row_that_a_bit_made_one_of_another_table_names_its_change() {
    let home = Home::new("pages-bit").expect("a home of the kit");
    let (file, mut bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    // The number of the row, the length of the head of its columns, and the kinds of both.
    let row = bytes.windows(4).position(|part| part == [5, 3, 0, 5]);
    bytes[row.expect("the row") + 2] |= 0x80;
    std::fs::write(&file, &bytes).expect("it is written");
    let connection = Connection::open(&file).expect("it opens");
    let gives = connection.query_row("SELECT change FROM changes", [], |row| row.get(0));
    assert_eq!(gives, Ok(5));
    connection.close().expect("it closes");
    let found = latest(&file, &trees).expect("it reads");
    assert_eq!(found, named(5, own, false));
    let page = page_of(&bytes, own);
    bytes.extend(page);
    bytes[(own as usize - 1) * SIZE..][..SIZE].fill(0);
    std::fs::write(&file, &bytes).expect("it is written");
    let found = latest(&file, &trees).expect("it reads");
    assert_eq!(found, None, "no tree leads to it");
}

/// SQLite locks some bytes of a database and never writes the page that has them. On Windows nobody else reads them while they
/// are locked. So that page is passed over, and the one behind it has the number that it has.
#[test]
fn the_page_that_sqlite_locks_is_passed_over() {
    let home = Home::new("pages-locks").expect("a home of the kit");
    let (file, _, trees) = store(&home, "store.db", &[5]);
    let mut long = std::fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .expect("it opens");
    let locked = LOCKS / SIZE as u64 + 1;
    for (number, change) in [(locked, 900), (locked + 1, 7)] {
        let at = (number - 1) * SIZE as u64;
        long.seek(SeekFrom::Start(at)).expect("it is as long");
        long.write_all(&page(&home, change)).expect("it is written");
    }
    drop(long);
    let holds = Connection::open(&file).expect("it opens");
    holds
        .execute_batch("PRAGMA journal_mode = DELETE; BEGIN EXCLUSIVE;")
        .expect("it locks the file");
    let behind = u32::try_from(locked + 1).expect("a page");
    let found = latest(&file, &trees).expect("no byte that is locked is read");
    assert_eq!(found, named(7, behind, false));
    read_through(&file).expect("no byte that is locked is read");
    drop(holds);
}

/// A page over rows, by the page below each place and the number that it names for it.
fn over(below: &[(u32, u32)]) -> Vec<u8> {
    let mut page = vec![0; SIZE];
    page[0] = 5;
    page[4] = u8::try_from(below.len()).expect("a short page");
    for (place, (child, number)) in below.iter().enumerate() {
        let at = SIZE - 7 * (place + 1);
        let bits = |from: u32| u8::try_from(number >> from & 0x7f).expect("seven bits");
        page[at..][..4].copy_from_slice(&child.to_be_bytes());
        page[at + 4..][..3].copy_from_slice(&[0x80 | bits(14), 0x80 | bits(7), bits(0)]);
        let begins = u16::try_from(at).expect("a short page");
        page[12 + 2 * place..][..2].copy_from_slice(&begins.to_be_bytes());
    }
    page
}

/// A page over rows has numbers and nothing else. Behind the last one stands a page with a later change, where the rows are those
/// of the log. A tree of the log that leads to it says so, or a page below it that ends with its number. It proves no change, however
/// many name the same one.
#[test]
fn a_page_over_rows_names_a_later_change_where_they_are_those_of_the_log() {
    let home = Home::new("pages-over-rows").expect("a home of the kit");
    let (file, bytes, trees) = store(&home, "store.db", &[5]);
    let own = begin(&trees, "changes");
    let first = u32::try_from(bytes.len() / SIZE).expect("a small file") + 1;
    let of = |is_led_to: bool, pages: &[Vec<u8>]| {
        let mut bytes = [&bytes[..], &pages.concat()].concat();
        if is_led_to {
            bytes[(own as usize - 1) * SIZE..][..SIZE].copy_from_slice(&pages[0]);
        }
        std::fs::write(&file, &bytes).expect("it is written");
        latest(&file, &trees).expect("it reads")
    };
    let (check, data) = ([NONE, (2, 2)], [(2, 1), ID_OF_16, (2, 1), (2, 1), TEXT]);
    let of_the_log = |row: u32| leaf(&[(Some(3), &check), (Some(row), &check)]);
    let of_another = |row: u32| leaf(&[(Some(3), &data), (Some(row), &data)]);
    let none = vec![0; SIZE];
    let over = || over(&[(first + 1, 600), (first + 2, 700)]);
    for (what, pages, is_told) in [
        ("nothing is below it", vec![over()], false),
        ("a page of the log", vec![over(), of_the_log(600)], true),
        (
            "two name the same",
            vec![over(), of_the_log(600), none.clone(), over()],
            true,
        ),
        (
            "one of the log that ends with another number",
            vec![over(), of_the_log(599)],
            false,
        ),
        (
            "one of the log whose last row does not read",
            vec![over(), leaf(&[(Some(3), &check), (Some(600), &data)])],
            false,
        ),
        (
            "pages of another table",
            vec![over(), of_another(600), of_another(700)],
            false,
        ),
    ] {
        // What the rows below it name by themselves.
        let below = of(false, &[std::slice::from_ref(&none), &pages[1..]].concat());
        let expected = if is_told {
            named(701, first, false)
        } else {
            below
        };
        assert_eq!(of(false, &pages), expected, "no tree leads to it: {what}");
        let found = of(true, &pages);
        assert_eq!(found, named(701, own, false), "a tree leads to it: {what}");
    }
    // An index leads to no page over rows, and the numbers of this one may be those of any table.
    let mut of_an_index = bytes.clone();
    let begin = begin(&trees, "events_of_kind") as usize;
    of_an_index[(begin - 1) * SIZE..][..SIZE].copy_from_slice(&over());
    std::fs::write(&file, &of_an_index).expect("it is written");
    let found = latest(&file, &trees).expect("it reads");
    assert_eq!(found, named(5, own, false));
    // The journal has the page with rows of the log, so what stood over rows in the database is of before, and of any table.
    let mut of_before = bytes.clone();
    of_before[(own as usize - 1) * SIZE..][..SIZE].copy_from_slice(&over());
    std::fs::write(&file, &of_before).expect("it is written");
    let mut journal = Journal::new();
    journal.takes(own, &of_the_log(600), true);
    let journals = beside(&file, JOURNAL);
    std::fs::write(&journals, &journal.bytes).expect("it is written");
    let found = latest(&file, &trees).expect("it reads");
    assert_eq!(found, named(600, own, false), "another form of the page");
    std::fs::remove_file(&journals).expect("it goes");
    // The page behind the last number reached the disk too, so its rows name their changes themselves.
    let found = of(
        false,
        &[over(), of_the_log(600), of_the_log(700), of_the_log(701)],
    );
    assert_eq!(found, named(701, first + 3, false));
}

/// SQLite reads a page in which a disk changed one bit as far as it gets, and gives what it takes for a change. Of one leaf of each tree
/// that names changes every bit is changed in turn, and the pages name what SQLite gives.
#[test]
fn each_bit_of_a_leaf_leaves_the_change_that_sqlite_gives() {
    /// So short that every bit takes little time.
    const SHORT: usize = 512;
    let home = Home::new("pages-each-bit").expect("a home of the kit");
    let home = &home;
    let of = |(tree, sql): (&str, &str)| {
        let table = match tree.contains("events") {
            true => "events",
            false => tree,
        };
        let whole = Connection::open_in_memory().expect("it opens");
        for migration in schema::MIGRATIONS {
            whole
                .execute_batch(migration.sql)
                .expect("the schema is made");
        }
        let makes = "SELECT group_concat(sql, '; ' ORDER BY type = 'index') FROM sqlite_schema WHERE tbl_name = ?1";
        let makes: String = (whole.query_row(makes, [table], |row| row.get(0))).expect("it reads");
        let file = home.folder().join(format!("{tree}.db"));
        let connection = Connection::open(&file).expect("it opens");
        let rules = "PRAGMA page_size = 512; PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON";
        connection
            .execute_batch(&format!("{rules}; {makes}"))
            .expect("the table is made");
        let put = match table {
            "changes" => "changes SELECT change, 4000000000",
            "events" => {
                "events (change, id, first, kind, run, session, unread, text) SELECT change, id, change - 1, 'a.kind', id, id, 0, 'a text'"
            }
            "moved" => "moved SELECT id, change, id, id",
            "pruned" => "pruned SELECT change, change - 1",
            "latest" => "latest SELECT change - 1, change",
            "removed" => "removed SELECT id, change",
            "folded_groups" => "folded_groups SELECT 1, id, change, 4000000000, '[]'",
            other => panic!("{other} has no row here"),
        };
        for change in [3_u32, 4, 200] {
            let id = uuid::Uuid::from_u128(u128::from(change) << 90 | 0x77);
            connection
                .execute(
                    &format!("INSERT INTO {put} FROM (SELECT ?1 AS change, ?2 AS id)"),
                    rusqlite::params![change, &id.as_bytes()[..]],
                )
                .expect("it is written");
        }
        let trees = Trees::of(&connection).expect("the schema reads");
        connection.close().expect("it closes");
        assert_eq!(trees.size, SHORT);
        let bytes = std::fs::read(&file).expect("it reads");
        let from = (begin(&trees, tree) as usize - 1) * SHORT;
        assert!(matches!(bytes[from], 10 | 13), "{tree}: a leaf");
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .expect("it opens");
        let mut put = |at: usize, byte: u8| {
            out.seek(SeekFrom::Start(at as u64)).expect("it is as long");
            out.write_all(&[byte]).expect("it is written");
        };
        let mut given = 0;
        for bit in 0..SHORT * 8 {
            let at = from + bit / 8;
            put(at, bytes[at] ^ 1 << (bit % 8));
            let connection = Connection::open(&file).expect("it opens");
            let gives = greatest_given(&connection, (tree, sql), 5..bytes.len() as u64 / 4);
            connection.close().expect("it closes");
            let named = latest(&file, &trees).expect("it reads");
            let named = named.and_then(|named| u64::try_from(named.change).ok());
            assert!(
                named >= gives,
                "{tree}, bit {bit} of byte {}: {named:?}, {gives:?}",
                bit / 8
            );
            given += usize::from(gives.is_some());
            put(at, bytes[at]);
        }
        assert!(
            given > SHORT * 6,
            "{tree}: SQLite gives it with most bits changed, {given}"
        );
    };
    std::thread::scope(|all| {
        for tree in NAMING {
            all.spawn(move || of(tree));
        }
    });
}

/// The numbers in the rows of the other tables are no changes, however great they are: none of their pages is taken for one that it is
/// not. Each build of Hive folds the groups anew, so the numbers of their rows pass the last change in time, and the pages of the rows
/// before stay in the file as free ones. The journal may hold such a page from before the log took its place. No daemon takes the rows of
/// an earlier build away yet, and a group that comes back leaves the pages of its rows already.
#[test]
fn no_number_of_another_table_is_a_change() {
    const LAST: i64 = 5_000;
    let home = Home::new("pages-others").expect("a home of the kit");
    let (file, _, trees) = store(&home, "store.db", &[1, LAST]);
    let connection = Connection::open(&file).expect("it opens");
    let fills = "PRAGMA foreign_keys = OFF; BEGIN;
        CREATE TEMP TABLE n AS WITH RECURSIVE n(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < 3000)
            SELECT n, n + 100000 AS far, randomblob(16) AS id FROM n;
        INSERT INTO names SELECT id, 'a name', id FROM n;
        INSERT INTO bodies SELECT hex(id), far, 0 FROM n;
        INSERT INTO bodies_owed SELECT hex(id) FROM n;
        INSERT INTO differences SELECT id, far, far, 'a text' FROM n;
        INSERT INTO folded_marks SELECT n, randomblob(32) FROM n WHERE n < 9;
        INSERT INTO folded_groups SELECT n % 8 + 1, id, n, far, '[]' FROM n;
        INSERT INTO folded_keys SELECT 'a key ' || n, n % 8 + 1, id FROM n;
        INSERT INTO folded_data (rowid, mark, \"group\", form, size, data) SELECT far, n % 8 + 1, id, 1, far, id FROM n;
        INSERT INTO folded_rows (rowid, mark, family, key, \"group\", at, id, project, run, agent, session, node, name, ended, data_start, data_length)
            SELECT far, n % 8 + 1, 'family', 'a key ' || n, id, far, id, id, id, id, id, id, 'a name', far, far, far FROM n;
        COMMIT;";
    connection
        .execute_batch(fills)
        .expect("the rows are written");
    let log = TREES.map(|(tree, _)| format!("'{tree}'")).join(", ");
    let trees_of = format!(
        "SELECT count(*) FROM sqlite_schema WHERE rootpage > 0 AND name NOT IN ('store', {log})"
    );
    let all: i64 = (connection.query_row(&trees_of, [], |row| row.get(0))).expect("it reads");
    // One leaf of each other tree, and one page over others where it has one.
    let pages = format!(
        "SELECT min(pageno), name, pagetype FROM dbstat WHERE ncell > 1 AND name NOT IN ('sqlite_schema', 'store', {log}) GROUP BY name, pagetype"
    );
    let pages: Vec<(u32, String, String)> = {
        let mut pages = connection.prepare(&pages).expect("it reads");
        let pages = pages.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        pages
            .expect("the walk begins")
            .collect::<Result<_, _>>()
            .expect("they read")
    };
    let of_type = |of: &str| pages.iter().filter(|(_, _, is)| is == of).count();
    assert_eq!(
        i64::try_from(of_type("leaf")),
        Ok(all),
        "every other tree has rows"
    );
    for table in ["folded_data", "folded_rows"] {
        let is_over = |(_, name, is): &(u32, String, String)| name == table && is == "internal";
        assert!(
            pages.iter().any(is_over),
            "a page over others, which names the numbers of the rows of {table}"
        );
    }
    let has_room =
        |file: &Path| std::fs::metadata(file).is_ok_and(|there| there.len() / 4 > 103_000);
    let of = |file: &Path| {
        latest(file, &trees)
            .expect("it reads")
            .map(|latest| latest.change)
    };
    connection
        .execute_batch("PRAGMA user_version = 1")
        .expect("it is written");
    connection.close().expect("it closes");
    assert!(has_room(&file), "there is room for the numbers");
    assert_eq!(of(&file), Some(LAST), "their own trees lead to them");
    let connection = Connection::open(&file).expect("it opens");
    for table in [
        "folded_rows",
        "folded_data",
        "folded_groups",
        "folded_keys",
        "folded_marks",
        "differences",
        "bodies",
        "bodies_owed",
        "names",
    ] {
        let goes = format!("PRAGMA foreign_keys = OFF; DELETE FROM {table}");
        connection.execute_batch(&goes).expect("the rows go");
    }
    let free: i64 =
        (connection.query_row("PRAGMA freelist_count", [], |row| row.get(0))).expect("it reads");
    connection.close().expect("it closes");
    let bytes = std::fs::read(&file).expect("it reads");
    assert!(
        free > 500 && has_room(&file),
        "their pages are free: {free}"
    );
    assert_eq!(of(&file), Some(LAST), "no tree leads to them");
    // The first page of a tree is emptied, and the others stand as they were.
    let kind = |page: u32| bytes[(page as usize - 1) * SIZE];
    let stand = pages.iter().filter(|(page, _, is)| {
        matches!(
            (kind(*page), is.as_str()),
            (2 | 5, "internal") | (10 | 13, "leaf")
        )
    });
    let (own, journal) = (begin(&trees, "changes"), beside(&file, JOURNAL));
    let mut stood = 0;
    for (page, name, _) in stand {
        stood += 1;
        let mut frame = Journal::new();
        frame.takes(own, &page_of(&bytes, *page), true);
        std::fs::write(&journal, frame.bytes).expect("it is written");
        assert_eq!(
            of(&file),
            Some(LAST),
            "the page {page} of {name} in the journal"
        );
    }
    assert!(stood > 20, "{stood}");
}

/// What reads as no row and no entry of the log proves no change, whatever leads to it and however many pages name it. A commit may have
/// taken two free pages for two trees of the log and not reached them.
#[test]
fn what_reads_as_none_of_the_log_proves_no_change() {
    let home = Home::new("pages-prove-none").expect("a home of the kit");
    let (file, mut bytes, trees) = store(&home, "store.db", &[5]);
    let text = [(2, 1), TEXT, TEXT, (2, 900)];
    let data = [(2, 1), ID_OF_16, (2, 1), (2, 1), TEXT];
    let (rows, entries) = (leaf(&[(Some(900), &data)]), leaf(&[(None, &text)]));
    for (tree, page) in [
        ("changes", &rows),
        ("events", &rows),
        ("events_of_kind", &entries),
    ] {
        bytes[(begin(&trees, tree) as usize - 1) * SIZE..][..SIZE].copy_from_slice(page);
    }
    std::fs::write(&file, &bytes).expect("it is written");
    let found = latest(&file, &trees)
        .expect("it reads")
        .expect("one is named");
    assert_eq!((found.change, found.is_proven), (900, false));
}
