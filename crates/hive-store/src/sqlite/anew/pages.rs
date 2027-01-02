//! The latest change that any page of a damaged file names.
//!
//! SQLite gives a row only where its trees lead to it. A page between two that it refuses, or one below a page that it refuses,
//! is given by no walk and by no search, and whatever asks SQLite for what a file names behind its last change leaves such a
//! page out. So nothing asks it. Each page is read here by itself, of the database and of its journal, wherever it lies and
//! whatever SQLite says of it, and this is the one place that says which change is the latest one.
//!
//! No page has to be left out for that. The numbers of the changes only grow, so a page of before names no change behind the
//! last one: not one that a disk brought back, not a free one, and not one of which the journal holds a later form. What names
//! a later change is a page of a write that reached the disk only in part, or a number that a disk garbled. A number for which the
//! file has no room is none that a store gave.
//!
//! # How a cell is known to name a change
//!
//! A page does not say of which tree it is.
//!
//! - **A row or an entry that reads as one of the log** names its change, on any page: its columns are those of a table or an index
//!   that holds one, by their number and by the kind of some ([`RECORDS`]). Nothing else proves a change. Five other trees of the
//!   schema have such entries: two indexes of what folded and that of their marks, the differences and the bodies. What stands in
//!   that place there is the number of a mark, that of a difference, of which there is one at the most for an event, and the size of
//!   a body of no more than one byte, so none of them is that of a later change.
//! - **Every other number that may be one** proves none and is proven by none ([`Latest::doubt`]). Behind the last change it ends the
//!   making, and never does it raise that change or count as a loss.
//!   - The number of a row whose columns do not read counts on any page, but on one that reads as one of another table.
//!   - On a page of a tree that names changes ([`TREES`]) every cell counts where SQLite finds the change in it, whatever became of the
//!     rest. So no walk of SQLite gives a later change than this does, but one without room, and the number of a garbled row
//!     before one that reads.
//!   - A page over rows has nothing but numbers, each that of the last row of a page below it. Behind the last one stands one page more,
//!     so the change after it was given. It counts where a tree of the log leads to it, and elsewhere where a page below it ends with its
//!     number as a row of the log.
//!
//! The rows of the other tables have numbers as well, and those of the folded groups pass the last change in time: each build writes
//! them under a mark of its own, and so does a group that comes back. Their free pages keep them.
//!
//! # Which commits of the journal count
//!
//! A commit writes its pages behind each other, and the last one has the mark that it ended. A process that ends in the middle of one, a
//! loss of power, or a journal that was cut short leaves pages without that mark, and SQLite gives nothing of them ([`Commits`]). Whoever
//! wrote their events may have been told all the same that they were taken: the commit of a hook is answered before it is on the disk
//! (`crate::sqlite::syncer`).
//!
//! - **Where the journal simply stops behind them,** at its end or at what an older round of it left there, they name no change, and the next
//!   events get their numbers. How far those pages go is said apart, since their events stand nowhere else ([`Said::unended`]). Each commit
//!   of an older round is in the database, and names its changes.
//! - **Where a part behind them does not hold,** the mark may have stood there, and nobody can tell. The numbers of new events begin behind
//!   those, so none is given twice, and none of them counts as a lost event ([`Said::cut`]).
//! - **Where a commit ended behind a part that does not hold,** and the journal goes on, the events of it were taken. They name changes as the
//!   pages of the database do.
//!
//! What lies there may name nothing, as where one page of a commit got to the disk, or where the sectors that name its changes did not. Events
//! may have been in it all the same, so that there is such an end is said for itself ([`Said::ends_open`]). A stop between two commits leaves
//! none: behind the last commit lie those of older rounds to their ends. The writer alone cuts them anywhere, and always to one length of the
//! file ([`LIMIT`]).
//!
//! # No connection of this process may be open
//!
//! On Linux and on macOS the locks of SQLite go with the first handle on the file that the process closes, whoever opened it,
//! and another process could be let in then that checks the journal into the damaged file. The SQLite of this build asks for the
//! lock on the index of the journal too, and an older one in another program does not. So nothing opens the file here while a
//! connection of this process has it open, and the caller has closed the one that gave [`Trees`]. What reads the
//! file beside one all the same is open before it and closed after it ([`ByPage`]). On Windows SQLite keeps others from the bytes that it
//! locks ([`LOCKS`]), which hold nothing, so no part that is read has them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek as _, SeekFrom};
use std::path::Path;

use rusqlite::Connection;
use uuid::Uuid;

use super::{JOURNAL, Stop, beside, check_of};
use crate::sqlite::checkpoint::LIMIT;

/// The latest change that a file names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Latest {
    pub(super) change: i64,
    /// A page that names it.
    pub(super) page: u32,
    /// Whether another page names it as well.
    pub(super) is_proven: bool,
}

/// What the pages of a file and of its journal say of the last change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Said {
    /// The latest change that they name, without those that may be of no commit.
    pub(super) latest: Option<Latest>,
    /// The latest one that the end of the journal names, where a commit may have been cut there.
    pub(super) cut: Option<i64>,
    /// The latest one with the pages of each commit without its end, where nothing of the journal is damaged.
    pub(super) unended: Option<i64>,
    /// Whether the journal has pages of no commit that ended, or a part that does not hold, whatever they name.
    pub(super) ends_open: bool,
}

impl Latest {
    /// Takes a change that a page names.
    fn take(latest: &mut Option<Self>, change: Option<i64>, page: u32) {
        let Some(change) = change else {
            return;
        };
        match latest {
            Some(latest) if latest.change > change => {}
            Some(latest) if latest.change == change => latest.is_proven |= latest.page != page,
            _ => {
                *latest = Some(Self {
                    change,
                    page,
                    is_proven: false,
                });
            }
        }
    }

    /// Takes a change that a page may name. It proves no other and is proven by none, so it only ends a making.
    fn doubt(latest: &mut Option<Self>, change: Option<i64>, page: u32) {
        if change > latest.map(|latest| latest.change) {
            *latest = None;
            Self::take(latest, change, page);
        }
    }
}

/// The trees that name changes, each with where one stands in its cells, also in those that do not read ([`Numbers`]).
pub(super) const TREES: [(&str, &[usize]); 12] = [
    ("changes", &[NUMBER]),
    ("events", &[NUMBER]),
    ("pruned", &[NUMBER]),
    ("latest", &[NUMBER, SECOND]),
    ("moved", &[SECOND]),
    ("removed", &[SECOND]),
    ("folded_groups", &[THIRD]),
    ("sqlite_autoindex_events_1", &[LAST]),
    ("events_of_kind", &[LAST]),
    ("events_of_run", &[SECOND, LAST]),
    ("events_of_session", &[SECOND, LAST]),
    ("events_again", &[LAST]),
];

/// The places of a number in a cell: that of the row, two columns, and the end of an entry, where an index has the number of the row.
const NUMBER: usize = 0;
const SECOND: usize = 1;
const THIRD: usize = 2;
const LAST: usize = 3;

/// The rows and the entries that hold a change, by whether they are rows with a number, with a letter for the kind of each
/// column, and with the column that holds the change, or none where it is the number of the row. The letters are those of
/// [`fits`]. An entry of which a disk changed the kind of another column still names its change, so a letter says no more than
/// it has to.
const RECORDS: [(bool, &str, Option<usize>); 8] = [
    // The events, the checks with the roll-ups, and the store.
    (true, EVENT, None),
    (true, CHECK, None),
    (true, STORE, Some(2)),
    // The indexes of the ids, of the kinds and of the events that came again, and what a roll-up took out.
    (false, "?i", Some(1)),
    // Those of the runs and of the sessions.
    (false, "?i=", Some(1)),
    // The changes that an event left.
    (false, "?i??", Some(1)),
    // The groups that folded, by this schema and by the first one.
    (false, "??ii?", Some(2)),
    (false, "??ii", Some(2)),
];

/// The letters of an event, of a check and of the store.
const EVENT: &str = "nBi?????????it";
const CHECK: &str = "ni";
const STORE: &str = "nBiii?iiiii";

/// Whether a column has the kind of a letter: nothing, a whole number, a text, the 16 bytes of an id, or any.
fn fits(letter: u8, kind: u64) -> bool {
    match letter {
        b'n' => kind == 0,
        b'i' | b'=' => matches!(kind, 1..=6 | 8 | 9),
        b't' => kind >= 13 && !kind.is_multiple_of(2),
        b'B' => kind == ID,
        _ => true,
    }
}

/// The kind of a column that holds the 16 bytes of an id.
const ID: u64 = 44;

/// What the schema says of the pages: how long they are, and with which one each tree begins.
pub(super) struct Trees {
    size: usize,
    /// The first page of each tree with its place in [`TREES`], or none for one that names no change.
    begin: Vec<(u32, Option<usize>)>,
    /// How many pages the database has.
    many: u64,
}

impl Trees {
    /// How long the pages are.
    pub(super) fn page_size(&self) -> usize {
        self.size
    }

    pub(super) fn of(old: &Connection) -> Result<Self, Stop> {
        let pragma = |sql: &str| old.query_row(sql, [], |row| row.get::<_, i64>(0));
        let size = pragma("PRAGMA page_size").map_err(Stop::Old)?;
        let many = pragma("PRAGMA page_count").map_err(Stop::Old)?;
        let begins = "SELECT name, rootpage FROM sqlite_schema WHERE rootpage > 0";
        let begin: rusqlite::Result<_> = (|| {
            let mut begins = old.prepare(begins)?;
            let begins = begins.query_map([], |row| {
                let name: String = row.get(0)?;
                let names = TREES.iter().position(|(tree, _)| *tree == name);
                Ok((row.get(1)?, names))
            })?;
            begins.collect()
        })();
        Ok(Self {
            size: super::at(size),
            begin: begin.map_err(Stop::Old)?,
            many: u64::try_from(many).unwrap_or(0),
        })
    }
}

/// The greatest number in each place of the cells of a page that do not read as those of the log. That of a row counts where it stands
/// before a row that does not read, and behind each that does.
type Numbers = [Option<i64>; 4];

/// What a page says beside its rows and entries that read as those of the log, in all its forms, of the database and of the journal.
#[derive(Default)]
struct Page {
    /// The pages below it.
    below: Vec<u32>,
    numbers: Numbers,
    /// The same of a form that has none of the log, and some that read whole.
    of_another: Numbers,
    /// Whether each row of two numbers says of itself that it is one of `latest`: the second is the later one, and the file has
    /// room for it. That of a check is drawn from all numbers of four bytes.
    is_latest: Option<bool>,
    /// Each form that lies over rows, as the pages below it with the number of the last row that each has.
    over_rows: Vec<Below>,
}

impl Page {
    /// Leaves out each number that is not behind a change that is known, and gives whether it says anything then.
    fn says_behind(&mut self, known: Option<i64>) -> bool {
        for number in self.numbers.iter_mut().chain(&mut self.of_another) {
            *number = number.filter(|number| Some(*number) > known);
        }
        self.over_rows.retain(|below| behind(below) > known);
        let mut numbers = self.numbers.iter().chain(&self.of_another);
        !self.below.is_empty() || numbers.any(Option::is_some)
    }

    /// Takes another form of the page.
    fn join(&mut self, other: Self) {
        self.below.extend(other.below);
        self.over_rows.extend(other.over_rows);
        for place in [NUMBER, SECOND, THIRD, LAST] {
            self.numbers[place] = self.numbers[place].max(other.numbers[place]);
            self.of_another[place] = self.of_another[place].max(other.of_another[place]);
        }
        self.is_latest = match (self.is_latest, other.is_latest) {
            (Some(one), Some(other)) => Some(one || other),
            (one, other) => one.or(other),
        };
    }
}

/// Says what the pages of a database and of its journal name. The journal is read to its end, also behind the part at which SQLite stops.
pub(super) fn latest(file: &Path, trees: &Trees) -> Result<Said, Stop> {
    let mut commits = Commits::of(file, trees.size).map_err(not_given)?;
    let latest = latest_of(file, trees, &commits)?;
    commits.takes_all = true;
    let with_all = match commits.may_be_cut || commits.leaves_out {
        true => latest_of(file, trees, &commits)?.map(|latest| latest.change),
        false => None,
    };
    Ok(Said {
        latest,
        cut: with_all.filter(|_| commits.may_be_cut),
        unended: with_all.filter(|_| !commits.may_be_cut),
        ends_open: commits.ends_open,
    })
}

/// Gives the latest change that any page names which counts. Each page is read once, and those below some a second time. What is kept of
/// them are the pages over others and a few numbers of some.
fn latest_of(file: &Path, trees: &Trees, commits: &Commits) -> Result<Option<Latest>, Stop> {
    let length = |file: &Path| std::fs::metadata(file).map_or(0, |there| there.len());
    let has = length(file) + length(&beside(file, JOURNAL));
    // A change has a row of more than 4 bytes.
    let room = has.max(trees.many.saturating_mul(trees.size as u64)) / 4;
    let room = i64::try_from(room).unwrap_or(i64::MAX);
    // Taken before anything else, so no number without room hides one that has it.
    let with_room = |number: Option<i64>| number.filter(|number| *number <= room);
    let mut latest = None;
    let mut pages: BTreeMap<u32, Page> = BTreeMap::new();
    // The pages of which a form has a row or an entry that reads as one of the log.
    let mut of_the_log = HashSet::new();
    each_page(file, trees.size, commits, |number, bytes| {
        let mut page = Page::default();
        let (mut over_rows, mut is_of_another, mut is_of_the_log) = (Vec::new(), false, false);
        cells(bytes, |cell| {
            page.below.extend(cell.child);
            if let Some(below) = cell.child.zip(with_room(cell.number)) {
                over_rows.push(below);
                return;
            }
            let (columns, is_whole) = cell.columns().unwrap_or_default();
            is_of_another |= is_whole && !(cell.number.is_some() && is_as_long(columns.len()));
            let column = |at: usize| cell.whole_number(*columns.get(at)?);
            let change = with_room(cell.change(&columns));
            Latest::take(&mut latest, change, number);
            is_of_the_log |= change.is_some();
            let mut take = |place: usize, number: Option<i64>| {
                page.numbers[place] = page.numbers[place].max(with_room(number));
            };
            take(SECOND, column(1));
            let Some(row) = cell.number else {
                take(THIRD, column(2));
                take(LAST, cell.last());
                return;
            };
            take(NUMBER, Some(row));
            if change.is_some() {
                // Rows stand in the order of their numbers: a greater one of a row before this is garbled, and any other is no later one.
                page.numbers[NUMBER] = None;
            }
            if let Some(second) = column(1) {
                let is_it = row < second && with_room(Some(second)).is_some();
                page.is_latest = Some(is_it && page.is_latest != Some(false));
            }
        });
        if is_of_the_log {
            of_the_log.insert(number);
        } else if is_of_another {
            page.of_another = std::mem::take(&mut page.numbers);
        }
        if !over_rows.is_empty() {
            page.over_rows.push(over_rows);
        }
        if page.says_behind(latest.map(|latest| latest.change)) {
            pages.entry(number).or_default().join(page);
        }
    })
    .map_err(not_given)?;
    // What follows proves nothing, and nothing proves it.
    let mut led_to = HashMap::<u32, bool>::new();
    for (begin, tree) in &trees.begin {
        let Some(places) = tree.map(|tree| TREES[tree].1) else {
            continue;
        };
        let (mut met, mut left) = (HashSet::new(), vec![*begin]);
        while let Some(number) = left.pop() {
            if let Some(page) = pages.get(&number).filter(|_| met.insert(number)) {
                left.extend(&page.below);
                // Where another form of the page has rows of the log, one that has none is of before.
                let is_it = !of_the_log.contains(&number);
                for at in places {
                    Latest::doubt(&mut latest, page.numbers[*at], number);
                    Latest::doubt(&mut latest, page.of_another[*at].filter(|_| is_it), number);
                }
                *led_to.entry(number).or_default() |= is_it && places.contains(&NUMBER);
            }
        }
    }
    let mut over = Vec::new();
    for (number, page) in &pages {
        Latest::doubt(&mut latest, page.numbers[NUMBER], *number);
        let led_to = led_to.get(number);
        if led_to.is_none() && page.is_latest == Some(true) {
            Latest::doubt(&mut latest, page.numbers[SECOND], *number);
        }
        for below in &page.over_rows {
            match led_to {
                Some(true) => Latest::doubt(&mut latest, behind(below), *number),
                _ => over.push((*number, below)),
            }
        }
    }
    // What a page names is behind what is known, or it is not asked.
    let known = latest.map(|latest| latest.change);
    over.retain(|(_, below)| behind(below) > known);
    for (number, below) in over_the_log(file, trees.size, commits, over)? {
        Latest::doubt(&mut latest, behind(below), number);
    }
    Ok(latest)
}

/// Whether a table whose rows name changes has so many columns.
fn is_as_long(many: usize) -> bool {
    (RECORDS.iter()).any(|(is_row, letters, _)| *is_row && letters.len() == many)
}

/// The pages below one over rows, each with its last number as that one names it.
type Below = Vec<(u32, i64)>;

/// The change after the last one that a page names over rows: behind that one stands a page more, and it has a row.
fn behind(below: &Below) -> Option<i64> {
    (below.iter().map(|(_, number)| *number).max())?.checked_add(1)
}

/// An error of the disk is no damage of the file: the next read may give what this one did not.
pub(super) fn not_given(error: io::Error) -> Stop {
    Stop::Now(format!("the disk does not give the whole file: {error}"))
}

/// Which of some pages over rows lie over those of the log, each with the pages below it and their last numbers.
///
/// Such a page has nothing but numbers, and those of the other tables pass the last change in time. So a page below it has to say
/// it: its last row reads as one of the log, and has the number that stands over it.
fn over_the_log<'b>(
    file: &Path,
    size: usize,
    commits: &Commits,
    over: Vec<(u32, &'b Below)>,
) -> Result<Vec<(u32, &'b Below)>, Stop> {
    let mut asked: HashMap<(u32, i64), Vec<usize>> = HashMap::new();
    for (which, (_, below)) in over.iter().enumerate() {
        for of_a_page in *below {
            asked.entry(*of_a_page).or_default().push(which);
        }
    }
    let mut is_told = vec![false; over.len()];
    if !over.is_empty() {
        each_page(file, size, commits, |number, bytes| {
            let (mut last, mut of_the_log) = (None, None);
            cells(bytes, |cell| {
                last = last.max(cell.number);
                let reads = cell
                    .columns()
                    .and_then(|(columns, _)| cell.change(&columns));
                of_the_log = of_the_log.max(cell.number.filter(|_| reads.is_some()));
            });
            let last = last.filter(|_| last == of_the_log);
            for which in last
                .and_then(|last| asked.get(&(number, last)))
                .into_iter()
                .flatten()
            {
                is_told[*which] = true;
            }
        })
        .map_err(not_given)?;
    }
    let told = over.into_iter().zip(is_told);
    Ok(told
        .filter_map(|(over, is_told)| is_told.then_some(over))
        .collect())
}

/// Where the bytes of a database begin that SQLite locks. The page that has them holds nothing.
const LOCKS: u64 = 1 << 30;

/// The bytes before the first page of a journal, and those before each.
const HEAD: usize = 32;
const BEFORE: usize = 24;

/// How many rounds of a journal before this one are known by the first of the two numbers.
const ROUNDS: u32 = 1 << 20;

/// Which pages of a journal count, by their place in it.
#[derive(Default, Debug)]
struct Commits {
    /// Whether each page is of a commit that ended.
    ended: Vec<bool>,
    /// Whether the mark of another one may have stood behind those of this round, in a part that does not hold.
    may_be_cut: bool,
    /// Whether any page is of no commit that ended, one that is there in part among them.
    leaves_out: bool,
    /// Whether any part does not hold, or any page is of no commit that ended, but for those of an older round that the writer cut.
    ends_open: bool,
    /// Whether the other pages count all the same.
    takes_all: bool,
}

impl Commits {
    /// Looks through a journal. A page holds where it has the sum that goes on from the page before it. The pages of one round of the journal
    /// have the same two numbers, and behind them lie those that older rounds left there.
    ///
    /// A commit of this round ended where each page of it holds to the last one. Where one does not, a loss of power may have left the others
    /// without it, and a commit ended alone where the writer went on behind it. Those of an older round are in the database, each of
    /// which the last page is there.
    fn of(file: &Path, size: usize) -> io::Result<Self> {
        let mut commits = Self::default();
        let Some(mut journal) = opened(file)? else {
            return Ok(commits);
        };
        let mut head = [0; HEAD];
        filled(&mut journal, &mut head)?;
        let two_at = |bytes: &[u8]| [four(bytes), four(&bytes[4..])];
        let is_big = four(&head) & 1 == 1;
        let does_hold =
            four(&head) & !1 == MAGIC && summed(is_big, [0; 2], &head[..24]) == two_at(&head[24..]);
        // Where the head does not hold, two pages that follow each other say which round it is, with the sums of this system.
        let is_big = if does_hold {
            is_big
        } else {
            cfg!(target_endian = "big")
        };
        let mut round = does_hold.then(|| two_at(&head[16..]));
        // What the page before says: its round and its sum.
        let (mut before, mut sum) = (round, two_at(&head[24..]));
        // How many pages this round has to the end of its last commit, and to that of one that waits for what stands behind it.
        let (mut ended, mut waits) = (0, None);
        let (mut bad, mut is_torn, mut begins) = (None, false, 0);
        let mut is_hurt_behind = false;
        let (mut own, mut page) = ([0; BEFORE], vec![0; size]);
        while filled(&mut journal, &mut own)? == BEFORE && filled(&mut journal, &mut page)? == size
        {
            let at = commits.ended.len();
            commits.ended.push(false);
            let (its, ends) = (two_at(&own[8..]), four(&own[4..]) > 0);
            let holds = before == Some(its)
                && summed(is_big, summed(is_big, sum, &own[..8]), &page) == two_at(&own[16..]);
            if holds && round.is_none() {
                round = Some(its);
            }
            if holds && round == Some(its) {
                ended = waits.take().unwrap_or(ended);
                if ends {
                    match std::mem::take(&mut is_torn) {
                        true => waits = Some(at + 1),
                        false => ended = at + 1,
                    }
                }
            } else {
                is_torn = true;
                if four(&own) == 0 || !round.is_some_and(|round| is_older(its, round)) {
                    bad = Some(at);
                } else {
                    // The sum of the first one goes on from a page that this round wrote over.
                    match before == Some(its) {
                        true => is_hurt_behind |= !holds,
                        false => begins = at,
                    }
                    if ends {
                        commits.ended[begins..=at].fill(true);
                        begins = at + 1;
                    }
                }
            }
            (before, sum) = (Some(its), two_at(&own[16..]));
        }
        commits.ended[..ended].fill(true);
        commits.may_be_cut = bad.is_some_and(|bad| bad >= ended);
        let length = journal.get_ref().metadata()?.len();
        let whole = (HEAD + commits.ended.len() * (BEFORE + size)) as u64;
        commits.leaves_out = length > whole + BEFORE as u64 || commits.ended.contains(&false);
        // What the writer cut is of an older round: the rest of a commit, and a part of a page.
        let is_older =
            |its| length == LIMIT.unsigned_abs() && round.is_some_and(|round| is_older(its, round));
        let rest = match before.is_some_and(is_older) {
            true => begins,
            false => commits.ended.len(),
        };
        let is_open = commits.ended[..rest].contains(&false)
            || length > whole && !is_older(two_at(&own[8..]));
        commits.ends_open =
            length > 0 && (!does_hold || is_open || is_hurt_behind || bad.is_some());
        Ok(commits)
    }

    /// Whether the page at a place of the journal counts.
    fn counts(&self, at: usize) -> bool {
        self.takes_all || self.ended.get(at) == Some(&true)
    }
}

/// Whether the two numbers of a page are those of a round before another one: the first grows by one with each, and the second is drawn.
fn is_older(its: [u32; 2], round: [u32; 2]) -> bool {
    (1..=ROUNDS).contains(&round[0].wrapping_sub(its[0])) && its[1] != round[1]
}

/// How a journal begins, but for the last bit, which says the order of the bytes in its sums.
const MAGIC: u32 = 0x377f_0682;

/// The sum of SQLite over some bytes, which goes on from another one.
fn summed(is_big: bool, [mut one, mut other]: [u32; 2], bytes: &[u8]) -> [u32; 2] {
    let word = |bytes: &[u8; 4]| match is_big {
        true => u32::from_be_bytes(*bytes),
        false => u32::from_le_bytes(*bytes),
    };
    let (words, _) = bytes.as_chunks::<4>();
    let (pairs, _) = words.as_chunks::<2>();
    for [first, second] in pairs {
        one = one.wrapping_add(word(first)).wrapping_add(other);
        other = other.wrapping_add(word(second)).wrapping_add(one);
    }
    [one, other]
}

/// The journal of a database, where there is one.
fn opened(file: &Path) -> io::Result<Option<BufReader<File>>> {
    match File::open(beside(file, JOURNAL)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        journal => Ok(Some(BufReader::with_capacity(AT_ONCE, journal?))),
    }
}

/// How much is read at once.
const AT_ONCE: usize = 1 << 20;

/// Gives every page of a database to `each`, with its number, and behind them every one of its journal that counts.
fn each_page(
    file: &Path,
    size: usize,
    commits: &Commits,
    mut each: impl FnMut(u32, &[u8]),
) -> io::Result<()> {
    each_page_of(&File::open(file)?, size, &mut each)?;
    let Some(mut journal) = opened(file)? else {
        return Ok(());
    };
    let mut page = vec![0; size];
    let (mut before, mut at) = ([0; BEFORE], 0);
    filled(&mut journal, &mut [0; HEAD])?;
    while filled(&mut journal, &mut before)? == BEFORE && filled(&mut journal, &mut page)? > 0 {
        if commits.counts(at) {
            each(four(&before), &page);
        }
        at += 1;
    }
    Ok(())
}

/// The same of the database alone.
fn each_page_of(
    mut database: &File,
    size: usize,
    mut each: impl FnMut(u32, &[u8]),
) -> io::Result<()> {
    let mut page = vec![0; size];
    let length = size as u64;
    for (from, to) in [(0, LOCKS), (LOCKS + length, u64::MAX)] {
        database.seek(SeekFrom::Start(from))?;
        let mut part = BufReader::with_capacity(AT_ONCE, database.take(to - from));
        let mut number = from / length;
        while filled(&mut part, &mut page)? > 0 {
            number += 1;
            each(u32::try_from(number).unwrap_or(u32::MAX), &page);
        }
    }
    Ok(())
}

/// The pages of a database by itself, for one that SQLite does not take without its journal: its head is damaged, or it is shorter than that
/// says, as where a checkpoint did not end.
///
/// Whoever has one opens it before SQLite has the file, and lets it go after SQLite did, as the head of this module says.
pub(super) struct ByPage {
    database: File,
    /// A second handle, for a text that continues on other pages.
    further: File,
    size: usize,
}

impl ByPage {
    pub(super) fn of(file: &Path, size: usize) -> io::Result<Self> {
        Ok(Self {
            database: File::open(file)?,
            further: File::open(file)?,
            size,
        })
    }

    /// The ids that its rows of the store name.
    pub(super) fn stores(&self) -> io::Result<Vec<Uuid>> {
        let mut stores = Vec::new();
        self.each_row(|_, columns, cell| {
            if columns.len() == STORE.len()
                && let Some(id) = cell
                    .bytes(columns[1])
                    .and_then(|id| Uuid::from_slice(id).ok())
                && !stores.contains(&id)
            {
                stores.push(id);
            }
        })?;
        Ok(stores)
    }

    /// Gives each event whose row stands whole on a page, wherever that lies, by its change and its text. The checks that stand on pages of
    /// the same file prove it, the one of the change before it and its own, so the journal has no say in what the file gives.
    pub(super) fn each_event(
        &self,
        store: Uuid,
        mut each: impl FnMut(i64, &str) -> Result<(), Stop>,
    ) -> Result<(), Stop> {
        let mut checks = vec![(0, None)];
        self.each_row(|change, columns, cell| {
            if columns.len() == CHECK.len()
                && let Some(check) = cell.whole_number(columns[1])
                && let Ok(check) = u32::try_from(check)
            {
                checks.push((change, Some(check)));
            }
        })
        .map_err(not_given)?;
        checks.sort_unstable();
        checks.dedup();
        let of = |change: i64| {
            let from = checks.partition_point(|(of, _)| *of < change);
            (checks[from..].iter()).take_while(move |(of, _)| *of == change)
        };
        let mut done = Ok(());
        self.each_row(|change, columns, cell| {
            if done.is_err() || columns.len() != EVENT.len() {
                return;
            }
            done = (|| {
                // Most rows of a page that no tree leads to are those of before, and the text is read only where there is a check for it.
                if of(change - 1).next().is_none() || of(change).next().is_none() {
                    return Ok(());
                }
                let Some(text) = self
                    .text(&columns[EVENT.len() - 1], cell)
                    .map_err(not_given)?
                else {
                    return Ok(());
                };
                let is_it = of(change - 1).any(|(_, before)| {
                    let check = match before {
                        Some(before) => check_of(&before.to_be_bytes(), &text),
                        None => check_of(store.as_bytes(), &text),
                    };
                    of(change).any(|(_, own)| *own == Some(check))
                });
                if is_it { each(change, &text) } else { Ok(()) }
            })();
        })
        .map_err(not_given)?;
        done
    }

    /// Gives each row that reads whole as one of the log, by its number and with its columns.
    fn each_row(&self, mut each: impl FnMut(i64, &[Column], &Cell<'_>)) -> io::Result<()> {
        each_page_of(&self.database, self.size, |_, bytes| {
            cells(bytes, |cell| {
                if let Some(number) = cell.number
                    && let Some((columns, true)) = cell.columns()
                    && cell.change(&columns).is_some()
                {
                    each(number, &columns, &cell);
                }
            });
        })
    }

    /// The text of a column, also where it continues on other pages, and none where one of those is not there or it is no text.
    fn text(&self, column: &Column, cell: &Cell<'_>) -> io::Result<Option<String>> {
        let (kind, from) = *column;
        let text = (self.whole(cell)?).and_then(|mut whole| {
            whole.truncate(from.checked_add(length(kind)?)?);
            (whole.len() > from).then(|| whole.split_off(from))
        });
        Ok(text.and_then(|text| String::from_utf8(text).ok()))
    }

    /// All bytes of a row. What a page has no room for continues on others, each of which names the next one. How much stands on the first is
    /// the rule of SQLite, for pages that keep nothing back, as those of Hive.
    fn whole(&self, cell: &Cell<'_>) -> io::Result<Option<Vec<u8>>> {
        let Some((there, many)) = cell.record else {
            return Ok(None);
        };
        // No row is longer than its file.
        if many > self.further.metadata()?.len() {
            return Ok(None);
        }
        let (many, most) = (super::at(many.cast_signed()), self.size - 35);
        let own = if many <= most {
            many
        } else {
            let least = (self.size - 12) * 32 / 255 - 23;
            let own = least + (many - least) % (self.size - 4);
            if own <= most { own } else { least }
        };
        let Some(mut whole) = there.get(..own).map(<[u8]>::to_vec) else {
            return Ok(None);
        };
        let mut next = there.get(own..own + 4).map_or(0, four);
        let (mut page, mut further) = (Vec::new(), &self.further);
        while whole.len() < many {
            let Some(before) = next.checked_sub(1) else {
                return Ok(None);
            };
            page.resize(self.size, 0);
            further.seek(SeekFrom::Start(u64::from(before) * self.size as u64))?;
            if filled(&mut further, &mut page)? < self.size {
                return Ok(None);
            }
            let left = many - whole.len();
            whole.extend(&page[4..][..left.min(self.size - 4)]);
            next = four(&page);
        }
        Ok(Some(whole))
    }
}

/// Reads a database and its journal from their start to their end, and gives an error where the disk does not give a part of
/// them.
pub(in crate::sqlite) fn read_through(file: &Path) -> io::Result<()> {
    each_page(file, 1 << 12, &Commits::default(), |_, _| ())
}

/// Fills a part from a file, with zeros behind the end of it, and gives how much the file had.
fn filled(from: &mut impl Read, part: &mut [u8]) -> io::Result<usize> {
    let mut had = 0;
    while had < part.len() {
        match from.read(&mut part[had..]) {
            Ok(0) => break,
            Ok(more) => had += more,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    part[had..].fill(0);
    Ok(had)
}

/// A row, an entry, or a place of a page over others.
struct Cell<'p> {
    /// The page below it.
    child: Option<u32>,
    /// The number of its row.
    number: Option<i64>,
    /// What the page holds of its columns, and how many bytes they have in all.
    record: Option<(&'p [u8], u64)>,
}

/// Gives each cell of a page that lies in it to `each`. A page of no tree has none, and the last page below one that lies over
/// others has a cell of its own.
fn cells<'p>(page: &'p [u8], mut each: impl FnMut(Cell<'p>)) {
    let (is_over, is_table) = match page.first() {
        Some(5) => (true, true),
        Some(13) => (false, true),
        Some(2) => (true, false),
        Some(10) => (false, false),
        _ => return,
    };
    if is_over {
        each(Cell {
            child: Some(four(&page[8..])),
            number: None,
            record: None,
        });
    }
    let (places, _) = page[if is_over { 12 } else { 8 }..].as_chunks::<2>();
    for place in places.iter().take(two(&page[3..])) {
        let cell = (|| {
            // SQLite cuts the place by the length of the page.
            let mut left = page.get(two(place) & (page.len() - 1)..)?;
            let child = match is_over {
                true => Some(four(left.split_off(..4)?)),
                false => None,
            };
            let size = match is_over && is_table {
                true => None,
                false => Some(size_of(&mut left)?),
            };
            let number = match is_table {
                true => Some(varint(&mut left)?.cast_signed()),
                false => None,
            };
            Some(Cell {
                child,
                number,
                record: size.map(|size| (left, size)),
            })
        })();
        if let Some(cell) = cell {
            each(cell);
        }
    }
}

/// The kind of a column, and where its bytes begin.
type Column = (u64, usize);

impl Cell<'_> {
    /// The columns, and whether their sizes make that of the whole. Those before one that does not read are given, as SQLite gives
    /// them.
    fn columns(&self) -> Option<(Vec<Column>, bool)> {
        let (record, size) = self.record?;
        let mut left = record;
        let head = usize::try_from(varint(&mut left)?).ok()?;
        let mut left = record.get(record.len() - left.len()..head)?;
        let (mut columns, mut at) = (Vec::with_capacity(16), head);
        while !left.is_empty() {
            let behind = varint(&mut left).and_then(|kind| {
                columns.push((kind, at));
                at.checked_add(length(kind)?)
            });
            let Some(behind) = behind else {
                return Some((columns, false));
            };
            at = behind;
        }
        Some((columns, at as u64 == size))
    }

    /// The number at the end of an entry, as SQLite takes that of the row from it: the last byte of the head has its kind, and it
    /// stands in the last bytes of the whole.
    fn last(&self) -> Option<i64> {
        let (record, size) = self.record?;
        let head = usize::try_from(varint(&mut &record[..])?).ok()?;
        let kind = varint(&mut record.get(head.checked_sub(1)?..)?)?;
        let at = usize::try_from(size).ok()?.checked_sub(length(kind)?)?;
        self.whole_number((kind, at))
    }

    /// The bytes of a column, where the page holds them.
    fn bytes(&self, (kind, at): Column) -> Option<&[u8]> {
        self.record?.0.get(at..at.checked_add(length(kind)?)?)
    }

    /// What a column holds that is a whole number.
    fn whole_number(&self, (kind, at): Column) -> Option<i64> {
        let bytes = self.bytes((kind, at))?;
        match kind {
            8 => Some(0),
            9 => Some(1),
            1..=6 => {
                let sign = if bytes[0] & 0x80 == 0 { 0 } else { -1 };
                Some((bytes.iter()).fold(sign, |number, byte| number << 8 | i64::from(*byte)))
            }
            _ => None,
        }
    }

    /// The change that it holds, where its columns are those of one of [`RECORDS`].
    fn change(&self, columns: &[Column]) -> Option<i64> {
        let (_, letters, column) = RECORDS.into_iter().find(|(is_row, letters, _)| {
            *is_row == self.number.is_some()
                && letters.len() == columns.len()
                && (letters.bytes().zip(columns)).all(|(letter, (kind, _))| fits(letter, *kind))
        })?;
        let Some(column) = column else {
            return self.number;
        };
        let change = self.whole_number(columns[column])?;
        // An entry of the runs or of the sessions has the number of its row behind the change, which is the same. Nothing else tells
        // it from a row of the bodies, or from an entry of the folded rows.
        let is_it =
            !letters.ends_with('=') || self.whole_number(columns[column + 1]) == Some(change);
        is_it.then_some(change)
    }
}

/// How many bytes a column of a kind takes. The kinds 10 and 11 stand in no file, and SQLite gives them none.
fn length(kind: u64) -> Option<usize> {
    match kind {
        0 | 8..=11 => Some(0),
        1..=4 => usize::try_from(kind).ok(),
        5 => Some(6),
        6 | 7 => Some(8),
        _ => usize::try_from((kind - 12) / 2).ok(),
    }
}

/// Takes the size of a row or an entry from the start of some bytes, as SQLite does: seven bits of each byte, of nine at the most, and
/// of them the last 32.
fn size_of(left: &mut &[u8]) -> Option<u64> {
    let mut size = 0_u32;
    for _ in 0..9 {
        let byte = *left.split_off_first()?;
        size = size << 7 | u32::from(byte & 0x7f);
        if byte < 0x80 {
            break;
        }
    }
    Some(u64::from(size))
}

/// Takes a number of SQLite from the start of some bytes: seven bits of each byte, and all of the ninth.
fn varint(left: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for at in 0..9 {
        let byte = u64::from(*left.split_off_first()?);
        if at == 8 {
            return Some(number << 8 | byte);
        }
        number = number << 7 | byte & 0x7f;
        if byte < 0x80 {
            break;
        }
    }
    Some(number)
}

fn two(bytes: &[u8]) -> usize {
    usize::from(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn four(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[cfg(test)]
mod tests;
