//! A new database of what still reads of a damaged one.
//!
//! SQLite writes into a damaged file as into any other. A page that the list of the free pages names
//! and a table holds is given to the next events, and a row that lost its key has the next ones put
//! where no search finds them. So the opening writes nothing into a file that SQLite calls damaged.
//! It makes a new one of it, which takes the name `hive.db`, and the old file stays beside it.
//!
//! # Row by row
//!
//! `VACUUM INTO` copies the trees of a file as they are: it ends at the first page that does not
//! read, and it keeps a key that is lost and an index that is not that of its table. So the rows are
//! read here by walks of their tables, and SQLite makes every tree and every index of the new file from
//! them. A walk that meets a page or a row that SQLite refuses goes on behind it ([`walk`]).
//!
//! - **The number of a change** is the one that its check proves. A check that is lost is made again where the next one proves it
//!   ([`Log::mends_the_checks`]).
//! - **An event whose text its check proves** is written as an append writes it: what its columns say
//!   comes from the text. So a column that changed is put right.
//! - **A row of which nothing proves the text** is copied as it is, byte by byte, so what was left of it
//!   has the mark that it had (`damaged`), and a loss that a person accepted stays accepted.
//! - **An event of which no row is left** gets a row with what the old indexes say of it, its id, its kind, its run
//!   and its session, and without a text. It is a lost event that has a name, as before. One that nothing names is
//!   missed by the number of the events that the store holds, which stays.
//! - **The last change** is the one that the row of the store names, or a later one that two pages of the old file name
//!   ([`last_of`]). One page that a disk garbled names any number. Which is the latest that any page names says [`pages`].
//!   Where the end of the journal does not hold, a commit may have been cut. The next events come behind the changes that it names, and none
//!   of those counts as lost, since nothing could ever say what became of them ([`Log::leaves_out_what_may_be_cut`]). Where the journal
//!   simply ends in a commit without its end, the next events get its numbers, and [`Renewed::unended`] says how many they are. Either end may
//!   name no change at all, and [`Renewed::ends_open`] says that there is one.
//! - **An event that came again** stands at its latest change. A disk may bring back the page of the row that it had
//!   before. The later change wins then, where its check proves its text, or where the index of the ids or the note of the
//!   earlier change says that the event went there ([`Log::makes_way`]). No older text takes the place of a newer one.
//! - **An event that a roll-up took out** has no row, whatever page of before a disk brings back ([`Log::writes`]).
//! - **The other tables** are copied row by row, from both ends ([`copied`]). A table that did not read whole is told
//!   ([`Renewed::tables`]). The names of the runs are claimed again by the starts that the log holds. Of the bodies each file that is
//!   there gets its row, since the next opening removes a file that no row names.
//! - **The folded rows** are left out. The start of a daemon makes them from the log.
//!
//! # Before it takes the name
//!
//! The new file takes the place of the old one only where it is proven to be at least as good ([`is_as_good`]):
//!
//! - SQLite and the rules of the schema find it whole.
//! - An opening takes it. It is asked for all that an opening asks of a store (`would_open`), so nothing of it is met for the
//!   first time once it has the name and the old file is out of its place.
//! - Each event that a plain read of the old file gives stands in it with the same text, or with a later one of the same event. The
//!   read begins again behind the last row that it gave, from both ends. Each row of a table that read whole is there as it was.
//! - Where a journal lies beside the old file, the same holds for each event that the file gives without it, and the store is the one of the
//!   file ([`lacking_beside`]). Where SQLite does not take the file without its journal, its pages say both ([`pages::ByPage`]).
//! - No page of the old file names a change behind the last one of the new ([`last_of`]).
//! - Each text stands at the change that it had, or at the one whose check proves it. No event stands there that a roll-up took
//!   out.
//!
//! Where one of these does not hold, or where the making ends with any error, the old file stays in its place as it was, and the
//! opening does with it what it does without this module: it takes the file, or it refuses it. So a mend that is not worth its code
//! is left out here, such as the one of two pages in each other's place. What can be known before a row is written is asked
//! first ([`hinders`]), and a refusal that comes of the file itself is kept in the place of the part ([`Refusal`]), so that no
//! start behind it writes as much again for nothing.
//!
//! # The old file and its journal
//!
//! After a stop that did not close the store a journal lies beside the file, and the two are the damaged store together: what
//! the journal holds is not in the file. They are read on a connection that writes nothing and leaves both as
//! they were found. A journal is taken for that of whatever file has the name before it. So the one that lies there may be another one, as
//! where a backup was put back, and the two are no store then. No new file is made of them, and the start says how the file is
//! opened without that journal ([`not_its_own`]).
//!
//! For the same reason the journal has to be gone before the new file takes the name `hive.db`, and the old file has to be kept
//! with it. The names change in this order ([`takes_the_name`]):
//!
//! 1. The old file gets a second name, [`KEPT`] with the time and the number of the lost events.
//! 2. Its journal moves beside that name.
//! 3. The new file moves onto `hive.db`.
//!
//! So `hive.db` is there at every moment. A stop before the second step leaves everything under its name, and the next
//! opening makes the new file again. A stop behind it leaves the old file under both names and its journal beside the
//! second one. The next opening moves the journal back before it reads anything ([`goes_back`]). A stop behind the third
//! leaves the new store.
//!
//! Nothing here removes the old file or its journal, or writes into one of them.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use hive_core::event::{ReadEvent, Stated};
use hive_core::time::{Duration, Timestamp};
use rusqlite::types::{ToSqlOutput, Value, ValueRef};
use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension as _, Row, Statement, ToSql, params,
    params_from_iter,
};
use serde_json::value::RawValue;
use uuid::Uuid;

use super::append::{CLAIM, EVENT, check_of, start_of, write_event};
use super::backup::{self, Depth};
use super::indexes::REMOVED;
use super::moving::{self, Onto, Pause};
use super::schema::{self, Migration};
use super::{Look, OpenError, damaged, looking, named, read, seek, would_open};
use crate::blobs::{FOLDER, bodies_under};
use crate::contract::StoreId;

pub(super) mod pages;

/// The name of the new file until it takes the one of the old.
pub const PART: &str = "hive.db.anew";

/// The name of a copy of the old file until it has its own, where the system gives no file a second name.
const COPY: &str = "hive.db.anew.kept";

/// How the name begins that an old file is kept under: the time at which the new one was made and the number of the
/// lost events follow, as in `hive.db.damaged-2026-05-04T03-02-01Z-lost-2`.
pub const KEPT: &str = "hive.db.damaged-";

/// What stands between the two.
const LOST: &str = "-lost-";

/// How many old files are kept at the most. A store that is damaged once more after that stands on a disk that goes on
/// losing what it holds, and another file on it helps nobody.
pub const MOST_KEPT: usize = 2;

/// The most lost events with which a new file is made of one whose log no read takes to its end. A person can
/// accept no more of them (`damaged::MOST`).
const MOST_LOST: u64 = damaged::MOST as u64;

/// The most rows whose number is looked for at the end of the walk.
const MOST_ASTRAY: usize = 100_000;

/// Which making this is. It is raised where the making learns something, so that a start tries again with a file of which an
/// earlier one made none.
const MAKING: u32 = 1;

/// The pages that the connections keep in memory, in KiB.
const CACHE_KIB: u32 = 65_536;

/// The old file of a store that was made anew, as its name says it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Kept {
    /// When the new file was made.
    pub at: Timestamp,
    /// How many events were lost with the damage.
    pub lost: u64,
    /// The old file.
    pub file: PathBuf,
}

impl Kept {
    /// The journal of the old file, where it had one. The events of the last writes before a stop may stand there alone, so the
    /// two are one store.
    pub fn journal(&self) -> Option<PathBuf> {
        journal_of(&self.file)
    }

    /// What the name of a file says, where it is the name of an old one.
    fn of(file: PathBuf) -> Option<Self> {
        let name = file.file_name()?.to_str()?.strip_prefix(KEPT)?;
        let (at, lost) = name.split_once(LOST)?;
        let (day, time) = at.strip_suffix('Z')?.split_once('T')?;
        let at = format!("{day}T{}.000Z", time.replace('-', ":"))
            .parse()
            .ok()?;
        let lost = lost.parse().ok()?;
        Some(Self { at, lost, file })
    }

    /// The name of the old file of a store that was made anew at `at` and lost so many events.
    fn name(at: Timestamp, lost: u64) -> String {
        let at = at.to_string().replace(':', "-");
        let at = at.split_once('.').map_or(at.as_str(), |(second, _)| second);
        format!("{KEPT}{at}Z{LOST}{lost}")
    }
}

/// The old files of a home, the earliest first. Hive removes none of them.
pub fn kept(home: &Path) -> io::Result<Vec<Kept>> {
    let mut kept = Vec::new();
    for entry in std::fs::read_dir(home)? {
        kept.extend(Kept::of(entry?.path()));
    }
    kept.sort();
    Ok(kept)
}

/// When an id was made: its first six bytes are the milliseconds since the epoch of Unix (UUID version 7).
pub(super) fn made_at(id: StoreId) -> Timestamp {
    let millis = id.as_uuid().as_bytes()[..6]
        .iter()
        .fold(0, |millis, byte| millis << 8 | i64::from(*byte));
    Timestamp::from_unix_millis(millis).unwrap_or(Timestamp::MIN)
}

/// What an opening did to a damaged store.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Renewed {
    /// What was wrong with the old file, as its check said it.
    pub problems: Vec<String>,
    /// The old file, under its new name.
    pub kept: Kept,
    /// Whether its last writer closed it. After any other stop its last events may be missing, and nothing in it says so.
    pub was_closed: bool,
    /// How many events the new file holds, the lost ones that have a name among them.
    pub held: u64,
    /// How many events have another text than the one that came.
    pub changed: u64,
    /// The tables beside the events of which a part is lost. The events are among them where a page of theirs did not read and no
    /// event is known to be missing with it.
    pub tables: Vec<&'static str>,
    /// How many changes the end of the journal names that are given to no event, where a commit may have been cut there. Nobody can tell
    /// whether it ended, so none of them counts as lost.
    pub cut: u64,
    /// How many changes the journal names at the most in a commit without its end, where no part of it is damaged, as a loss of power or a
    /// killed process leaves one. SQLite gives none of them, and the next events get their numbers. Whoever wrote them may have been told that
    /// they were taken, since the commit of a hook is answered before it is on the disk.
    pub unended: u64,
    /// Whether the journal has pages of no commit that ended, or a part that does not hold, also where no change is named there. Events may have been in it that nothing names, in the new file or in the old one.
    pub ends_open: bool,
}

impl Renewed {
    /// Whether the new file has all that stands in the old one and in its journal, so that nobody misses anything without them. An event of a
    /// commit without its end stands nowhere else, and whether there was one is not known where the journal ends in such a part.
    pub fn has_all(&self) -> bool {
        let none_is_lost = self.kept.lost == 0 && self.changed == 0 && self.tables.is_empty();
        none_is_lost && self.cut == 0 && self.unended == 0 && !self.ends_open
    }

    /// Whether a page of the events did not read, and nothing says that an event was on it.
    pub fn may_lack_more(&self) -> bool {
        self.tables.contains(&"events")
    }
}

/// Why no new file was made.
#[derive(Debug)]
pub(super) struct Refusal {
    pub(super) why: String,
    /// Whether that comes of what the file holds, so that the next start finds the same. A disk without room or a program that holds
    /// the file is no such reason.
    pub(super) is_of_the_file: bool,
}

impl Refusal {
    pub(super) fn now(why: String) -> Self {
        Self {
            why,
            is_of_the_file: false,
        }
    }

    /// What tells a file and its journal from any later state of them: their sizes, their times, and the counter in the head of the
    /// file that SQLite raises where it changes it.
    fn state(file: &Path) -> io::Result<String> {
        let of = |file: &Path| -> io::Result<String> {
            let there = std::fs::metadata(file)?;
            Ok(format!("{} {:?}", there.len(), there.modified()?))
        };
        let mut head = [0; 28];
        File::open(file)?.read_exact(&mut head)?;
        let journal = match journal_of(file) {
            Some(journal) => of(&journal)?,
            None => String::new(),
        };
        Ok(format!("{} {:?} {journal}", of(file)?, &head[24..]))
    }

    /// What stands in the place of the part: that no new file was made, by which making, of which state of the old one, why, and what
    /// SQLite said of it.
    fn text(state: &str, why: &str, problems: &[String]) -> String {
        let (why, of) = (why.replace('\n', " "), problems.join("\n"));
        format!("no new file is made of hive.db, making {MAKING}\n{state}\n{why}\n{of}")
    }

    /// Writes it beside the file. Where another program holds the part, it goes under the name of the other one.
    fn keep(file: &Path, text: &str) {
        for part in [PART, COPY].map(|part| file.with_file_name(part)) {
            if removed(&part).is_ok()
                && let Ok(mut kept) = backup::made_for_its_owner(&part)
                && kept.write_all(text.as_bytes()).is_ok()
            {
                return;
            }
        }
    }

    /// The reason that a start before kept, where SQLite says the same of the file as then and the file is the same. Of one that a
    /// start went on with, what SQLite says is all that there is, since that start wrote into it. A reason of the moment counts
    /// while the daemon of that start `runs`.
    pub(super) fn kept(file: &Path, problems: &[String], runs: bool) -> Option<Self> {
        [PART, COPY].into_iter().find_map(|part| {
            let mut text = String::new();
            let part = File::open(file.with_file_name(part)).ok()?;
            part.take(1 << 20).read_to_string(&mut text).ok()?;
            let mut lines = text.lines().skip(1);
            let (state, why) = (lines.next()?, lines.next()?);
            let is_it = match state {
                WRITTEN => true,
                FOR_NOW => runs,
                _ => Self::state(file).is_ok_and(|now| now == state),
            };
            (is_it && text == Self::text(state, why, problems)).then(|| Self {
                why: why.to_owned(),
                is_of_the_file: state != FOR_NOW,
            })
        })
    }
}

/// What stands for the state of a damaged file that a start went on with, where the next one finds the same reason.
const WRITTEN: &str = "a start went on with it";

/// The same where the reason was one of the moment, so that the next start tries again.
const FOR_NOW: &str = "a start went on with it for now";

/// Keeps the reason why no new file was made, where a start goes on with the damaged one and writes into it.
pub(super) fn goes_on(file: &Path, problems: &[String], refusal: &Refusal) {
    let state = match refusal.is_of_the_file {
        true => WRITTEN,
        false => FOR_NOW,
    };
    Refusal::keep(file, &Refusal::text(state, &refusal.why, problems));
}

/// What an opening makes a new file of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Of<'a> {
    /// The home.
    pub home: &'a Path,
    /// The damaged database in it.
    pub file: &'a Path,
    /// When this is.
    pub at: Timestamp,
    /// The migrations of this build. The new file is made with those that the old one has.
    pub migrations: &'static [Migration],
    /// The pause between two tries of a move.
    pub pause: &'a Pause,
    /// Whether what is written is synced.
    pub synced: bool,
}

/// How the names of the two files end that SQLite keeps beside a database.
const JOURNAL: &str = "-wal";
const INDEX: &str = "-shm";

/// The file beside a database whose name ends so.
fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    PathBuf::from(name)
}

/// The journal of a file, where one lies beside it. One of no bytes is none: SQLite makes such a one for a look at a file without.
fn journal_of(file: &Path) -> Option<PathBuf> {
    let has_bytes = |journal: &PathBuf| std::fs::metadata(journal).is_ok_and(|of| of.len() > 0);
    Some(beside(file, JOURNAL)).filter(has_bytes)
}

/// Makes a new file of what reads of a damaged one and puts it in its place, or says why not. The caller holds the lock of
/// the writer and no connection to the file. It gives what the look of the opening found in the new file.
pub(super) fn made(of: &Of<'_>, problems: Vec<String>) -> Result<(Renewed, Look), Refusal> {
    let part = of.home.join(PART);
    let done = (|| {
        let last = hinders(of.file, &problems, false)?;
        let now = |what: &str| {
            let what = what.to_owned();
            move |error: io::Error| Refusal::now(format!("{what}: {error}"))
        };
        removed(&part).map_err(now("what a start left that stopped is not removed"))?;
        let there = kept(of.home).map_err(now("the home cannot be listed"))?;
        let again = named_before(&there, of.file);
        // Open before SQLite has the file, and let go after it, as its locks go with a handle.
        let by_page = pages::ByPage::of(of.file, last.page_size);
        let by_page = by_page.map_err(now("the old file does not open"))?;
        let old = read_at_once(of.file);
        let old = old.map_err(|error| Refusal::now(Stop::Old(error).said(of.file)))?;
        point!(AnewBegun);
        let made = written(of, (&old, &by_page), &part, last)?;
        point!(AnewWritten);
        // SQLite says at a commit once more what a read met before, and nothing was written.
        let read = |error| Stop::Old(error).refusal(of.file);
        old.execute_batch("ROLLBACK").map_err(read)?;
        old.close().map_err(|(_, error)| read(error))?;
        drop(by_page);
        takes_the_name(of, &part, again.cloned(), made, &problems).map_err(Refusal::now)
    })();
    done.inspect_err(|refusal| {
        if Refusal::kept(of.file, &problems, false).is_none() {
            let _ = removed(&part);
            // Where the state does not read, the next start finds the reason again.
            if refusal.is_of_the_file
                && let Ok(state) = Refusal::state(of.file)
            {
                let text = Refusal::text(&state, &refusal.why, &problems);
                Refusal::keep(of.file, &text);
            }
        }
    })
}

/// Moves the journal of a damaged file back beside it, where a stop came between the move of the journal and that of the new
/// file. The file still has its own name then, and without its journal it is an older store than it was. Whether the part is still
/// there says nothing of it.
pub(super) fn goes_back(home: &Path, file: &Path, pause: &Pause) -> io::Result<()> {
    if journal_of(file).is_some() {
        return Ok(());
    }
    let journal = beside(file, JOURNAL);
    for kept in kept(home)? {
        if let Some(own) = kept.journal()
            && is_the_same(&kept.file, file)
        {
            moving::moved(&own, &journal, Onto::Replaced, pause)?;
            return named(&journal);
        }
    }
    Ok(())
}

/// Gives the old file the one name that it had and its journal, before the opening goes on with it and writes into it. What stands
/// under a second name of the same file would change with it. Where this fails, the opening ends: without its journal the file is an
/// older store.
pub(super) fn gives_back(home: &Path, file: &Path, pause: &Pause) -> io::Result<()> {
    goes_back(home, file, pause)?;
    for kept in kept(home)? {
        if !is_one_with(&kept.file, file)? {
            continue;
        }
        if kept.journal().is_some() {
            let why = format!(
                "two journals of it lie there, one beside {}",
                kept.file.display()
            );
            return Err(io::Error::other(why));
        }
        std::fs::remove_file(&kept.file)?;
    }
    Ok(())
}

/// Whether two names are those of one file. A copy of it is another one.
fn is_one_with(one: &Path, other: &Path) -> io::Result<bool> {
    let (of_one, of_other) = (std::fs::metadata(one)?, std::fs::metadata(other)?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Ok((of_one.dev(), of_one.ino()) == (of_other.dev(), of_other.ino()))
    }
    #[cfg(not(unix))]
    {
        // No stable call of the standard library names the file. A copy of it is made at another time.
        let times =
            |of: &std::fs::Metadata| -> io::Result<_> { Ok((of.created()?, of.modified()?)) };
        Ok(times(&of_one)? == times(&of_other)? && is_the_same(one, other))
    }
}

/// The second name of a file that still has its first: a stop between the second name and the move leaves it both.
fn named_before<'k>(there: &'k [Kept], file: &Path) -> Option<&'k Kept> {
    there.iter().find(|kept| is_the_same(&kept.file, file))
}

/// Why no new file is made of `file` where so many old ones are kept.
fn too_many(there: &[Kept], file: &Path) -> Option<String> {
    (there.len() >= MOST_KEPT && named_before(there, file).is_none()).then(|| {
        format!(
            "{} files of damaged stores are kept beside it already, so the disk seems to go on losing what it holds. Look at it, and move those files away, whose names begin with {KEPT}",
            there.len()
        )
    })
}

/// The old file in one transaction that writes nothing.
///
/// On Linux and on macOS its locks go with the first handle on the file that this process closes, whoever opened it. So
/// whatever reads the file beside SQLite does so before this is there ([`hinders`]), or is open before it and closed after it
/// ([`pages::ByPage`]).
fn read_at_once(file: &Path) -> rusqlite::Result<Connection> {
    let old = looking(file)?;
    old.execute_batch(&format!("PRAGMA cache_size = -{CACHE_KIB}; BEGIN;"))?;
    Ok(old)
}

/// The last change of a damaged file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Last {
    /// The last one that an event took.
    taken: i64,
    /// The one behind which the new file goes on. A commit may have been cut between the two ([`pages::Said::cut`]).
    goes_on: i64,
    /// How many changes behind it a commit without its end names ([`pages::Said::unended`]).
    unended: u64,
    /// Whether it has an end of no commit at all ([`pages::Said::ends_open`]).
    ends_open: bool,
    /// How long the pages of the file are.
    page_size: usize,
}

/// The last change of a damaged file, or why an opening makes no new one of it, as far as it is known before a row is written:
/// what a start before found of a file of which SQLite said the same, a name that is a link, the old files that are kept, a
/// later change that nothing proves ([`last_of`]), the parts without which nothing is known of the others, which are the schema
/// and the row of the store, and the number of the lost events. The caller has no connection to the file.
pub(super) fn hinders(file: &Path, problems: &[String], runs: bool) -> Result<Last, Refusal> {
    if let Some(refusal) = Refusal::kept(file, problems, runs) {
        return Err(refusal);
    }
    if std::fs::symlink_metadata(file).is_ok_and(|name| name.file_type().is_symlink()) {
        let why = "its name is a link to another place, and the new file would take the place of the link";
        return Err(Refusal::now(why.to_owned()));
    }
    let there = (file.parent().map(kept).transpose())
        .map_err(|error| Refusal::now(format!("the home cannot be listed: {error}")))?;
    if let Some(why) = too_many(&there.unwrap_or_default(), file) {
        return Err(Refusal::now(why));
    }
    let many = || {
        let own = alone(file)?.map(|alone| id_of(&alone)).transpose()?;
        let trees = pages::Trees::of(&looking(file).map_err(Stop::Old)?)?;
        let page_size = trees.page_size();
        let own = match own {
            None => Vec::new(),
            Some(Some(own)) => vec![own],
            // SQLite does not say it without the journal, and a page of the file may.
            Some(None) => (pages::ByPage::of(file, page_size))
                .and_then(|by_page| by_page.stores())
                .map_err(pages::not_given)?,
        };
        let said = pages::latest(file, &trees)?;
        let old = read_at_once(file).map_err(Stop::Old)?;
        old.prepare(EVENTS).map_err(Stop::Old)?;
        let store = StoreRow::read(&old)?;
        if !own.is_empty() && !own.contains(&store.id) {
            let what = "it is the file of another store without the journal beside it";
            return Err(Stop::Journal(what.to_owned()));
        }
        let taken = last_of(store.last, said.latest)?;
        let goes_on = said.cut.map_or(taken, |cut| cut.max(taken));
        if at(goes_on - taken) as u64 > MOST_LOST {
            return Err(Stop::Why(format!(
                "a part of its journal does not hold, and the pages behind that part name the change {goes_on}, {} behind the last one that is known, more than a person can look through",
                goes_on - taken
            )));
        }
        let is_there = rows_of(&old, taken)?;
        let rows = is_there.iter().filter(|is_there| **is_there).count();
        // Of the changes that the row of the store does not know, each that has no row is a lost event as well.
        let behind = is_there.iter().skip(at(store.last).saturating_add(1));
        let behind = behind.filter(|is_there| !**is_there).count() as u64;
        let held = u64::try_from(store.held).unwrap_or(0);
        match held.saturating_sub(rows as u64).max(behind) {
            lost if lost > MOST_LOST => Err(Stop::Why(too_many_lost(lost))),
            _ => Ok(Last {
                taken,
                goes_on,
                unended: u64::try_from(said.unended.unwrap_or(0) - goes_on).unwrap_or(0),
                ends_open: said.ends_open,
                page_size,
            }),
        }
    };
    many().map_err(|stop: Stop| stop.refusal(file))
}

/// A damaged file without the journal that lies beside it, or none where none does.
///
/// The journal may be another one: an older one, that of another store, or the one that a daemon left whose process ended, before a backup
/// was put back. SQLite takes it for that of the file, and the two are no store then. So the file is asked by itself as well. This
/// connection takes no lock and reads no journal.
fn alone(file: &Path) -> Result<Option<Connection>, Stop> {
    if journal_of(file).is_none() {
        return Ok(None);
    }
    let path = file.as_os_str().as_encoded_bytes();
    // Two slashes before a path that begins with one, so that no part of it is taken for the name of a machine.
    let mut uri = if path.starts_with(b"/") {
        "file://"
    } else {
        "file:"
    }
    .to_owned();
    for byte in path {
        match byte {
            b'/' | b'\\' | b':' | b'.' => uri.push(char::from(*byte)),
            byte if byte.is_ascii_alphanumeric() => uri.push(char::from(*byte)),
            byte => uri.push_str(&format!("%{byte:02x}")),
        }
    }
    uri.push_str("?immutable=1");
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_URI;
    (Connection::open_with_flags(uri, flags).map(Some)).map_err(Stop::Old)
}

/// The id of the store that a file says by itself, where it says one. Without its journal it may have no table yet, or a page
/// that a copy of the journal did not get to, or SQLite does not take it for a database.
fn id_of(alone: &Connection) -> Result<Option<Uuid>, Stop> {
    let id = alone.query_row("SELECT id FROM store WHERE one = 1", [], |row| {
        damaged::id_of(row, 0)
    });
    Ok(unless_absent(id)?.flatten())
}

/// Whether a journal lies beside a file that holds a store by itself, and SQLite finds nothing wrong with that one.
fn is_whole_alone(file: &Path) -> bool {
    let Ok(Some(alone)) = alone(file) else {
        return false;
    };
    let says = alone.query_row("PRAGMA integrity_check(1)", [], |row| {
        row.get::<_, String>(0)
    });
    matches!(id_of(&alone), Ok(Some(_))) && says.is_ok_and(|says| says == "ok")
}

/// Why no new file is made where the journal does not seem to be that of the file, and what the person does then. Where the file says by
/// itself of no store, as one whose head is damaged, nothing opens it without a journal.
fn not_its_own(file: &Path, what: &str) -> String {
    let own = alone(file).and_then(|alone| alone.map(|alone| id_of(&alone)).transpose());
    let opens = matches!(own, Ok(Some(Some(_))));
    let (file, journal) = (file.display(), beside(file, JOURNAL));
    let journal = journal.display();
    let goes = match opens {
        true => format!(
            "To open the file without that journal, stop Hive, copy the two to another folder, take {journal} out of the home and start Hive again. What stands in the journal alone is missing then, which are the newest events where it is the right one"
        ),
        false => "The file does not open without a journal, so it needs its own one, or a backup takes its place".to_owned(),
    };
    format!(
        "{what}. So {journal} does not seem to be the journal of {file}, or it is damaged, and nobody can say which of the two. Both stay as they are. {goes}"
    )
}

/// Why no new file is made where more events are lost than a person can look through.
fn too_many_lost(lost: u64) -> String {
    format!(
        "{lost} events do not read, more than a person can look through. Some may stand whole in the old file all the same, below a page that is lost"
    )
}

/// Which changes of the store have a row that reads, by walks from both ends and a search for each that they left out. It takes
/// every row whole, so an error that would end the making ends this.
fn rows_of(old: &Connection, last: i64) -> Result<Vec<bool>, Stop> {
    let mut is_there = vec![false; at(last) + 1];
    let mut count = |row: &Row<'_>| {
        let key = damaged::number_of(row, 0).map_err(Stop::Old)?;
        if let Some(key) = key.filter(|key| (1..=last).contains(key)) {
            is_there[at(key)] = true;
        }
        Ok(())
    };
    if walk(old, (EVENTS, Way::Up, true), last, &mut count)? > 0 {
        walk(old, (EVENTS_BACK, Way::Down, true), last, &mut count)?;
        let mut one = old.prepare(EVENT_AT).map_err(Stop::Old)?;
        for change in 1..=last {
            if !is_there[at(change)] {
                let row = one.query_row([change], |row| row.get::<_, i64>(0));
                is_there[at(change)] = unless_refused(row)?.is_some();
            }
        }
    }
    Ok(is_there)
}

/// Removes a part, where one is there.
fn removed(part: &Path) -> io::Result<()> {
    match std::fs::remove_file(part) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Removes what a making left that a stop ended, where the file is whole by now, as after a backup was restored: such a part is as
/// large as the store, and nothing else would remove it. One that stays hinders nothing.
pub(super) fn sweeps(home: &Path) {
    for part in [home.join(PART), home.join(COPY)] {
        let _ = removed(&part);
    }
}

/// Whether two names are those of files that hold the same bytes. A file that does not read is none.
pub fn is_the_same(one: &Path, other: &Path) -> bool {
    let same = || -> io::Result<bool> {
        let (mut one, mut other) = (File::open(one)?, File::open(other)?);
        if one.metadata()?.len() != other.metadata()?.len() {
            return Ok(false);
        }
        let (mut left, mut right) = (vec![0; 1 << 20], vec![0; 1 << 20]);
        loop {
            let read = one.read(&mut left)?;
            if read == 0 {
                return Ok(true);
            }
            other.read_exact(&mut right[..read])?;
            if left[..read] != right[..read] {
                return Ok(false);
            }
        }
    };
    same().unwrap_or(false)
}

/// What the new file holds, before it has the name.
struct Made {
    /// What the look of the opening found in the new file.
    look: Look,
    was_closed: bool,
    held: u64,
    lost: u64,
    changed: u64,
    tables: Vec<&'static str>,
    cut: u64,
    unended: u64,
    ends_open: bool,
}

/// Gives the old file and its journal their second names, and moves the new one onto the first.
fn takes_the_name(
    of: &Of<'_>,
    part: &Path,
    again: Option<Kept>,
    made: Made,
    problems: &[String],
) -> Result<(Renewed, Look), String> {
    let is_new = again.is_none();
    let kept = match again {
        Some(kept) => kept,
        None => second_name(of, made.lost)?,
    };
    let synced = |file: &Path| if of.synced { named(file) } else { Ok(()) };
    let moves = || -> Result<(), String> {
        let failed = |what: &'static str| move |error: io::Error| format!("{what}: {error}");
        synced(&kept.file).map_err(failed("the folder is not synced"))?;
        point!(AnewNamed);
        if let Some(journal) = journal_of(of.file) {
            moving::moved(&journal, &beside(&kept.file, JOURNAL), Onto::Free, of.pause)
                .map_err(failed("its journal cannot be kept beside it"))?;
        }
        // The index of the journal is made anew by whoever reads one. A program that still holds it reads the old file.
        removed(&beside(of.file, INDEX))
            .map_err(failed("a program still reads it. Stop that program"))?;
        synced(&kept.file).map_err(failed("the folder is not synced"))?;
        point!(AnewKept);
        moving::moved(part, of.file, Onto::Replaced, of.pause)
            .map_err(failed("the new file does not take the name"))?;
        Ok(())
    };
    if let Err(why) = moves() {
        // The names that this start gave go again, a copy too, and the two stay under the ones that they had.
        let is_back = goes_back(of.home, of.file, of.pause).is_ok() && kept.journal().is_none();
        if is_back && is_new {
            let _ = std::fs::remove_file(&kept.file);
        }
        return Err(why);
    }
    point!(AnewMoved);
    // The new file has the name, whatever this says. After a loss of power the old one may have it once more, and the
    // next opening makes a new one again.
    let _ = synced(of.file);
    let renewed = Renewed {
        problems: problems.to_vec(),
        kept,
        was_closed: made.was_closed,
        held: made.held,
        changed: made.changed,
        tables: made.tables,
        cut: made.cut,
        unended: made.unended,
        ends_open: made.ends_open,
    };
    Ok((renewed, made.look))
}

/// Gives the old file its second name: a link to it, and a copy where the system makes none.
fn second_name(of: &Of<'_>, lost: u64) -> Result<Kept, String> {
    let mut at = of.at;
    loop {
        let file = of.home.join(Kept::name(at, lost));
        let failed = |error| format!("the old file cannot be kept as {}: {error}", file.display());
        let there = |error: &io::Error| error.kind() == io::ErrorKind::AlreadyExists;
        match std::fs::hard_link(of.file, &file) {
            Ok(()) => return Kept::of(file).ok_or_else(|| "its name does not read".to_owned()),
            // Another one of the same second.
            Err(error) if there(&error) => {
                let second = Duration::from_millis(1_000).ok();
                at = (second.and_then(|second| at.checked_add(second)))
                    .ok_or_else(|| failed(error))?;
            }
            Err(_) => {
                let part = of.home.join(COPY);
                removed(&part).map_err(failed)?;
                let copied = std::fs::copy(of.file, &part).and_then(|_| {
                    let copy = std::fs::OpenOptions::new().write(true).open(&part)?;
                    if of.synced { copy.sync_all() } else { Ok(()) }
                });
                let copied =
                    copied.and_then(|()| moving::moved(&part, &file, Onto::Free, of.pause));
                if let Err(error) = copied {
                    let _ = removed(&part);
                    return Err(failed(error));
                }
                return Kept::of(file).ok_or_else(|| "its name does not read".to_owned());
            }
        }
    }
}

/// Writes the new file, checks it whole and holds it against the old one.
fn written(
    of: &Of<'_>,
    (old, by_page): (&Connection, &pages::ByPage),
    part: &Path,
    last: Last,
) -> Result<Made, Refusal> {
    let of_a_file = |error: io::Error| {
        let why = format!("{} cannot be written: {error}", part.display());
        Refusal::now(why)
    };
    backup::made_for_its_owner(part).map_err(of_a_file)?;
    let made = (|| {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let new = Connection::open_with_flags(part, flags).map_err(Stop::New)?;
        let made = filled(of, old, &new, last)?;
        new.close().map_err(|(_, error)| Stop::New(error))?;
        Ok(made)
    })()
    .map_err(|stop: Stop| stop.refusal(of.file))?;
    if of.synced {
        let file = std::fs::OpenOptions::new().write(true).open(part);
        file.and_then(|file| file.sync_all()).map_err(of_a_file)?;
    }
    let made = is_as_good((of.file, by_page), old, part, made, of.migrations);
    made.map_err(|stop| stop.refusal(of.file))
}

/// The one rule of the end: whether the new file is at least as good as the old one, and what it lacks. Nothing takes the place of
/// the old file without it. Where a journal lies beside the `file`, the two together are the old one, and the file by itself is
/// another: the new one has to give what each of them gives.
fn is_as_good(
    (file, by_page): (&Path, &pages::ByPage),
    old: &Connection,
    part: &Path,
    made: Filled,
    migrations: &'static [Migration],
) -> Result<Made, Stop> {
    let look = would_open(part, migrations).map_err(of_the_opening)?;
    let failed = |error: String| Stop::Now(format!("the new file cannot be checked: {error}"));
    let found = backup::check(part, Depth::Full).map_err(|error| failed(error.to_string()))?;
    let lost = found.damaged.iter().filter(|row| !row.why.is_known());
    let lost = lost.count() as u64 + made.missing;
    let new = looking(part).map_err(|error| failed(error.to_string()))?;
    if let Some(first) = found.problems.first() {
        // Only what the old file had lost already may be wrong with the new one, and nothing that SQLite says.
        let mut says = Vec::new();
        let ran = new.pragma_query(None, "integrity_check", |row| {
            says.push(row.get::<_, String>(0)?);
            Ok(())
        });
        ran.map_err(|error| failed(error.to_string()))?;
        if made.is_whole() && lost == 0 || says != ["ok"] {
            return Err(Stop::Why(format!("the new file is not whole: {first}")));
        }
    }
    if made.refused > 0 && lost > MOST_LOST {
        return Err(Stop::Why(too_many_lost(lost)));
    }
    let sql =
        "SELECT count(*) FROM removed r WHERE EXISTS (SELECT 1 FROM events e WHERE e.id = r.id)";
    let back = new.query_row(sql, [], |row| row.get::<_, i64>(0));
    let lacks = lacking(old, &new)?;
    for (many, what) in [
        (lacks, "lacks events that the old one gives"),
        (
            usize::try_from(back.map_err(Stop::New)?).unwrap_or(0),
            "has events that a roll-up took out",
        ),
    ] {
        if many > 0 {
            return Err(Stop::Why(format!("the new file {what}: {many}")));
        }
    }
    if let Some(alone) = alone(file)? {
        let lacks = lacking_beside(old, &new, (&alone, by_page))?;
        if lacks > 0 {
            let what = format!(
                "the new file lacks events that {} gives without the journal beside it: {lacks}",
                file.display()
            );
            return Err(Stop::Journal(what));
        }
    }
    for (table, key) in TABLES {
        if has(&new, table)? && !made.tables.contains(&table) {
            let lacks = lacks_rows(old, &new, table, key)?;
            if lacks > 0 {
                return Err(Stop::Why(format!(
                    "the new file lacks {lacks} rows of the table {table} that the old one gives"
                )));
            }
        }
    }
    let mut tables = made.tables;
    if made.refused > 0 && lost == 0 {
        tables.push("events");
    }
    Ok(Made {
        look,
        was_closed: made.was_closed,
        held: made.held,
        lost,
        changed: made.changed,
        tables,
        cut: made.cut,
        unended: made.unended,
        ends_open: made.ends_open,
    })
}

/// Why the opening would not take the new file. Once that one had the name, each later start would say the same.
fn of_the_opening(error: OpenError) -> Stop {
    use std::error::Error as _;
    let is_of_the_file = match &error {
        OpenError::Damaged { problems, .. } => {
            let first = problems.first().map_or("", |problem| problem);
            return Stop::Why(format!("the new file is not whole: {first}"));
        }
        OpenError::Busy(_) | OpenError::Io(_) => false,
        // What a migration says has no kind.
        OpenError::Store(error) => error.source().is_some_and(|error| {
            let error = error.downcast_ref::<rusqlite::Error>();
            error.is_some_and(|error| {
                error.sqlite_error_code().is_none() || is_of_the_row(error) || seek::refused(error)
            })
        }),
        _ => true,
    };
    let why = format!("no start takes the new file: {error}");
    match is_of_the_file {
        true => Stop::Why(why),
        false => Stop::Now(why),
    }
}

/// How many events the old file gives that the new one lacks. The old file is read by the reader of the store, by a search for each
/// change, and from its end, begun again behind each page that does not read. It is not read by the walks of the making: what
/// those leave out is what this is to find.
///
/// The new file has the same text at the same change. Nothing but the old file itself excuses it:
///
/// - Its checks say that the row is not the one of its change. They disprove its text there, or they prove it at the
///   change where the new file has it. The new file has the event then, with a text that they prove.
/// - Its notes say that the event left the change, or that a roll-up took it out, where that roll-up is there: a page of another
///   table may lie where the list of those events was.
///
/// An index excuses nothing, and neither does a note or a check that the making wrote. A text that is no event is none that the old
/// file gives, but behind the last change of the new file each row counts: its number would be given again.
fn lacking(old: &Connection, new: &Connection) -> Result<usize, Stop> {
    lacks_of(old, new, false, |last, held| {
        each_text(old, (last, AT_ONCE), held)
    })
}

/// The same of the events that the old file gives without the journal beside it (`alone`). The notes and the checks that excuse one are
/// those of the two together, which are the newer ones where the journal is its own. But the new file has to hold what came instead: an
/// event that left its change stands at another one, and the summary of a roll-up stands where the list of the removed ones says.
///
/// Where SQLite gives no events of the file without its journal, as where its head is damaged or a checkpoint did not end, each event that
/// stands whole on one of its pages counts as one that it gives.
fn lacking_beside(
    old: &Connection,
    new: &Connection,
    (alone, by_page): (&Connection, &pages::ByPage),
) -> Result<usize, Stop> {
    if unless_absent(alone.prepare(TEXT_AT))?.is_none() {
        let store = StoreRow::read(old)?.id;
        return lacks_of(old, new, true, |_, held| {
            by_page.each_event(store, |change, text| held(change, Some(text)))
        });
    }
    lacks_of(old, new, true, |last, held| {
        each_text_by_hand(alone, last, held)
    })
}

/// How many of the events that `each` gives, up to the last change, the new file lacks. What came instead of one `stands` in it, or that
/// is not asked.
fn lacks_of(
    old: &Connection,
    new: &Connection,
    stands: bool,
    each: impl FnOnce(i64, &mut dyn FnMut(i64, Option<&str>) -> Result<(), Stop>) -> Result<(), Stop>,
) -> Result<usize, Stop> {
    let last = new.query_row("SELECT last FROM store", [], |row| row.get::<_, i64>(0));
    let (last, store) = (last.map_err(Stop::New)?, StoreRow::read(old)?.id);
    let check = |change: i64| -> Result<Option<Vec<u8>>, Stop> {
        if change == 0 {
            return Ok(Some(store.as_bytes().to_vec()));
        }
        let check = old.query_row(CHECK_AT, [change], |row| damaged::check_of(row, 0));
        let check = of_an_index(old, check)?.flatten();
        Ok(check.map(|check| check.to_be_bytes().to_vec()))
    };
    let came = |change: i64, text: &str| -> Result<Option<bool>, Stop> {
        let both = check(change - 1)?.zip(check(change)?);
        Ok(both.map(|(before, check)| check_of(&before, text).to_be_bytes() == check[..]))
    };
    let sql = "SELECT max(r.at) FROM removed r JOIN pruned p ON p.at = r.at WHERE r.id = ?1";
    let mut text_at = new.prepare(TEXT_AT).map_err(Stop::New)?;
    let mut of_id =
        (new.prepare("SELECT change, text FROM events WHERE id = ?1")).map_err(Stop::New)?;
    let mut lacks = BTreeSet::new();
    // The three reads give most texts three times. A mark of each that was found says so without one more search.
    let mut found = vec![0; at(last) + 1];
    let mut held = |change: i64, text: Option<&str>| -> Result<(), Stop> {
        if let Some(text) = text {
            let mut mark = DefaultHasher::new();
            text.hash(&mut mark);
            let mark = mark.finish() | 1;
            let mut known = found.get_mut(at(change));
            if known.as_deref() == Some(&mark) {
                return Ok(());
            }
            let there = text_at.query_row([change], |row| {
                Ok(damaged::text_of(row, 0)?.is_ok_and(|there| there == text))
            });
            if there.optional().map_err(Stop::New)? == Some(true) {
                if let Some(known) = &mut known {
                    **known = mark;
                }
                return Ok(());
            }
        }
        let raw = text.and_then(|text| serde_json::from_str::<&RawValue>(text).ok());
        let (Some(text), Some(Ok(stated))) = (text, raw.map(Stated::of)) else {
            if change > last {
                lacks.insert(change);
            }
            return Ok(());
        };
        let id = stated.id.as_bytes();
        let summary = old.query_row(sql, [id], |row| damaged::number_of(row, 0));
        if let Some(summary) = of_an_index(old, summary)?.flatten() {
            let text = text_at.query_row([summary], |row| damaged::text_of(row, 0));
            let text = text.optional().map_err(Stop::New)?.and_then(Result::ok);
            let does_stand = || text.map_or(Ok(None), |text| came(summary, &text));
            if !stands || does_stand()? == Some(true) {
                return Ok(());
            }
        }
        let there = of_id.query_row([id], |row| {
            Ok((row.get::<_, i64>(0)?, damaged::text_of(row, 1)?))
        });
        let there = there.optional().map_err(Stop::New)?;
        let does_read = matches!(&there, Some((_, Ok(text))) if !text.is_empty());
        if (does_read || !stands) && says_left(old, id, change)? {
            return Ok(());
        }
        let is_another = match there {
            Some((there, Ok(other))) if came(there, &other)? == Some(true) => {
                other == text || came(change, text)? == Some(false)
            }
            _ => false,
        };
        if !is_another {
            lacks.insert(change);
        }
        Ok(())
    };
    each(last, &mut held)?;
    Ok(lacks.len())
}

/// Whether a note of the old file says that the event of an id left a change. A note that does not read says nothing.
fn says_left(old: &Connection, id: &[u8; 16], change: i64) -> Result<bool, Stop> {
    let sql = "SELECT EXISTS (SELECT 1 FROM moved WHERE id = ?1 AND change = ?2)";
    let says = old.query_row(sql, params![id, change], |row| row.get(0));
    Ok(of_an_index(old, says)? == Some(true))
}

/// Gives each event that the old file gives to `each`, by its change and its text, and each row whose text does not read at least once.
fn each_text(
    old: &Connection,
    (last, at_once): (i64, i64),
    mut each: impl FnMut(i64, Option<&str>) -> Result<(), Stop>,
) -> Result<(), Stop> {
    // The reader knows the newest schema alone.
    let version: u32 =
        (old.query_row("PRAGMA user_version", [], |row| row.get(0))).map_err(Stop::Old)?;
    if schema::MIGRATIONS
        .last()
        .is_some_and(|newest| newest.version == version)
    {
        let store = StoreId::from_uuid(StoreRow::read(old)?.id);
        let damaged = damaged::DamagedRows::of(store);
        let of = read::Of {
            store,
            damaged: &damaged,
        };
        let mut from = 0;
        while from < last {
            let texts = match read::texts_after(old, of, from, at_once) {
                Ok(texts) => texts,
                // The store gives no event of such a page, and a start that goes on with the file gives none either.
                Err(error) => match std::error::Error::source(&error)
                    .and_then(|why| why.downcast_ref())
                {
                    Some(why) if refused_beside(why) => {
                        begins_again(old)?;
                        from += at_once;
                        continue;
                    }
                    _ => return Err(Stop::Now(format!("the old file cannot be read: {error}"))),
                },
            };
            let Some((behind, _)) = texts.last() else {
                break;
            };
            from = (*behind).max(from + 1);
            for (change, text) in &texts {
                if let Some(text) = text {
                    each(*change, Some(text))?;
                }
            }
        }
    }
    each_text_by_hand(old, last, each)
}

/// The same without the reader of the store: from the end, begun again behind each page that does not read, and by a search for each
/// change.
fn each_text_by_hand(
    old: &Connection,
    last: i64,
    mut each: impl FnMut(i64, Option<&str>) -> Result<(), Stop>,
) -> Result<(), Stop> {
    let mut back = old.prepare(TEXTS_BACK).map_err(Stop::Old)?;
    let mut to = i64::MAX;
    while to > 0 {
        let mut rows = back.query([to]).map_err(Stop::Old)?;
        let (mut behind, mut least) = (to, to);
        let is_over = loop {
            match unless_refused(rows.next())? {
                Some(None) => break true,
                None => break false,
                Some(Some(row)) => {
                    let change = damaged::number_of(row, 0).map_err(Stop::Old)?.unwrap_or(0);
                    (behind, least) = (change, least.min(change));
                    let text = unless_refused(damaged::text_of(row, 1))?.and_then(Result::ok);
                    each(change, text.as_deref())?;
                }
            }
        };
        if is_over {
            break;
        }
        // The last row that read may have a key that is out of the order.
        let behind = if behind < to { behind } else { least };
        to = behind.saturating_sub(1).min(last);
    }
    let mut one = old.prepare(TEXT_AT).map_err(Stop::Old)?;
    for change in 1..=last {
        let text = one.query_row([change], |row| damaged::text_of(row, 0));
        if let Some(Ok(text)) = unless_refused(text)? {
            each(change, Some(&text))?;
        }
    }
    Ok(())
}

/// The texts of the log, the last one first.
const TEXTS_BACK: &str =
    "SELECT change, text FROM events NOT INDEXED WHERE change <= ?1 ORDER BY change DESC";

/// How many events the reader of the store gives at once.
const AT_ONCE: i64 = 1_000;

/// Whether a roll-up took the event of an id out of the log.
const IS_REMOVED: &str = "SELECT EXISTS (SELECT 1 FROM removed WHERE id = ?1)";

/// The check of a change.
const CHECK_AT: &str = r#"SELECT "check" FROM changes WHERE change = ?1"#;

/// Why the making ends.
#[derive(Debug)]
enum Stop {
    /// A read of the old file failed, and not for its damage.
    Old(rusqlite::Error),
    /// A write into the new one failed.
    New(rusqlite::Error),
    /// What reads makes no store.
    Why(String),
    /// The journal does not seem to be that of the file, by what the file gives without it.
    Journal(String),
    /// An error of the system or of the new file, which another try may not meet.
    Now(String),
}

impl Stop {
    /// Why no new file is made, and whether the next start would find the same. What SQLite says of a lack of memory may be a garbled length
    /// or not. Where a journal lies beside the file, and the file is whole without it, the person has to know that as well.
    fn refusal(self, file: &Path) -> Refusal {
        let is_of_the_file = match &self {
            Self::Old(error) => seek::refused(error),
            Self::New(error) => is_of_the_row(error),
            Self::Why(_) | Self::Journal(_) => true,
            Self::Now(_) => false,
        };
        let is_told = !is_of_the_file || matches!(self, Self::Journal(_));
        let why = self.said(file);
        let why = match !is_told && is_whole_alone(file) {
            true => {
                let what = format!("{why}, and the file is whole without the journal beside it");
                Self::Journal(what).said(file)
            }
            false => why,
        };
        Refusal {
            why,
            is_of_the_file,
        }
    }

    fn said(self, file: &Path) -> String {
        match self {
            Self::Old(error) => format!("the old file does not read: {error}"),
            Self::New(error) if error.sqlite_error_code() == Some(ErrorCode::DiskFull) => {
                let bytes = std::fs::metadata(file).map_or(0, |found| found.len());
                format!(
                    "the disk has no room for it: it needs about {} MB beside the old one",
                    bytes.div_ceil(1_000_000)
                )
            }
            Self::New(error) => format!("the new file cannot be written: {error}"),
            Self::Journal(what) => not_its_own(file, &what),
            Self::Why(why) | Self::Now(why) => why,
        }
    }
}

/// A column as the old file holds it. A text keeps its bytes where they are no UTF-8, so what is left of a row
/// stays what it was.
#[derive(Clone, PartialEq, Debug)]
enum Column {
    Text(Vec<u8>),
    Other(Value),
}

impl Column {
    fn of(row: &Row<'_>, at: usize) -> rusqlite::Result<Self> {
        Ok(match row.get_ref(at)? {
            ValueRef::Text(bytes) => Self::Text(bytes.to_vec()),
            ValueRef::Null => Self::Other(Value::Null),
            ValueRef::Integer(number) => Self::Other(Value::Integer(number)),
            ValueRef::Real(number) => Self::Other(Value::Real(number)),
            ValueRef::Blob(bytes) => Self::Other(Value::Blob(bytes.to_vec())),
        })
    }

    /// The columns of a row.
    fn all(row: &Row<'_>, many: usize) -> rusqlite::Result<Vec<Self>> {
        (0..many).map(|at| Self::of(row, at)).collect()
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(bytes) => str::from_utf8(bytes).ok(),
            Self::Other(_) => None,
        }
    }

    fn number(&self) -> Option<i64> {
        match self {
            Self::Other(Value::Integer(number)) => Some(*number),
            _ => None,
        }
    }

    fn id(&self) -> Option<Uuid> {
        match self {
            Self::Other(Value::Blob(bytes)) => Uuid::from_slice(bytes).ok(),
            _ => None,
        }
    }
}

impl ToSql for Column {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(match self {
            Self::Text(bytes) => ValueRef::Text(bytes),
            Self::Other(value) => value.into(),
        }))
    }
}

/// What a search of a row in the old file found, and none where nothing is there or SQLite refuses what is.
fn unless_refused<T>(found: rusqlite::Result<T>) -> Result<Option<T>, Stop> {
    match found {
        Ok(found) => Ok(Some(found)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) if seek::refused(&error) => Ok(None),
        Err(error) => Err(Stop::Old(error)),
    }
}

/// The same for a file without its journal, which may lack a table, or a head by which SQLite takes it for a database. The journal has
/// that page as well where the two are one store.
fn unless_absent<T>(found: rusqlite::Result<T>) -> Result<Option<T>, Stop> {
    let is_none = |error: &rusqlite::Error| {
        is_absent(error) || error.sqlite_error_code() == Some(ErrorCode::NotADatabase)
    };
    match found {
        Err(error) if is_none(&error) => Ok(None),
        found => unless_refused(found),
    }
}

/// What a search in an index of the old file found, and none where nothing is there or the index does not give it. No error
/// of an index ends the making, since each row is read from its table.
fn of_an_index<T>(old: &Connection, found: rusqlite::Result<T>) -> Result<Option<T>, Stop> {
    match found {
        Ok(found) => Ok(Some(found)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(_) => begins_again(old).map(|()| None),
    }
}

/// Whether SQLite refuses what it found of a table beside the events. It takes garbage for the length of a row, and says then
/// that there is no memory for it. Of the events that stays an error: where the memory is short indeed, good rows would count as
/// lost.
fn refused_beside(error: &rusqlite::Error) -> bool {
    seek::refused(error) || error.sqlite_error_code() == Some(ErrorCode::OutOfMemory)
}

/// Begins the transaction over the old file anew where SQLite ended it. It does so where it has no memory.
fn begins_again(old: &Connection) -> Result<(), Stop> {
    match old.is_autocommit() {
        true => old.execute_batch("BEGIN").map_err(Stop::Old),
        false => Ok(()),
    }
}

/// Gives every row of a table that reads to `each`, in the order of their keys from `?1` on, which `sql` selects first, one way or
/// the other. A row that SQLite refuses is left out, and behind a page that it refuses the walk begins again, up to the
/// key `to` or down from it. It gives how often that was so.
fn walk(
    old: &Connection,
    (sql, way, events): (&str, Way, bool),
    to: i64,
    mut each: impl FnMut(&Row<'_>) -> Result<(), Stop>,
) -> Result<u64, Stop> {
    let refuses = match events {
        true => seek::refused,
        false => refused_beside,
    };
    // The keys of a walk down count as the negative ones, so each walk goes up.
    let turned = |key: i64| match way {
        Way::Up => key,
        Way::Down => key.saturating_neg(),
    };
    let (begin, end) = match way {
        Way::Up => (0, to),
        Way::Down => (turned(to.saturating_add(1)), -1),
    };
    let mut statement = old.prepare(sql).map_err(Stop::Old)?;
    let (mut from, mut refused) = (i64::MIN, 0);
    let mut greatest = i64::MIN;
    loop {
        let mut rows = statement.query([turned(from)]).map_err(Stop::Old)?;
        let mut met = None;
        let is_over = loop {
            match rows.next() {
                Ok(None) => break true,
                Err(error) if refuses(&error) => break false,
                Err(error) => return Err(Stop::Old(error)),
                Ok(Some(row)) => {
                    if let Ok(key) = row.get::<_, i64>(0)
                        && key <= to
                    {
                        met = Some(turned(key));
                        greatest = greatest.max(turned(key));
                    }
                    match each(row) {
                        Err(Stop::Old(error)) if refuses(&error) => {
                            begins_again(old)?;
                            refused += 1;
                        }
                        done => done?,
                    }
                }
            }
        };
        if is_over {
            return Ok(refused);
        }
        begins_again(old)?;
        refused += 1;
        let behind = match met {
            Some(met) if events && met >= from => met,
            Some(_) => greatest.max(from),
            // Nothing read from here on.
            None => from.max(begin),
        };
        from = behind.saturating_add(1);
        if from > end {
            return Ok(refused);
        }
    }
}

/// The last change of the store: the one in the row of the store, or a later one that two pages of the old file name.
///
/// What one page alone names behind it may be a change of which a disk lost the rest, as where the power went in the middle of
/// a write, or one of which a bit changed. Its number is neither believed nor given again, as no new file is made.
fn last_of(last: i64, latest: Option<pages::Latest>) -> Result<i64, Stop> {
    match latest.filter(|latest| latest.change > last) {
        None => Ok(last),
        Some(latest) if latest.is_proven => Ok(latest.change),
        Some(latest) => Err(Stop::Why(format!(
            "nothing proves the change {}, which the page {} of the file names behind the last one, {last}",
            latest.change, latest.page
        ))),
    }
}

/// How many changes the file has room for: a row of one takes more than 4 bytes.
fn most_changes(old: &Connection) -> Result<i64, Stop> {
    let most = "SELECT page_count * page_size / 4 FROM pragma_page_count, pragma_page_size";
    (old.query_row(most, [], |row| row.get(0))).map_err(Stop::Old)
}

/// Gives the entries of an old index to `each`, as far as they read, and from its other end as well where a page does not read. An
/// index that this schema does not have has none.
fn entries(
    old: &Connection,
    (column, index): (&str, &str),
    mut each: impl FnMut(Column, i64),
) -> Result<(), Stop> {
    for way in ["ASC", "DESC"] {
        let read = (|| {
            let mut entries = old.prepare(&format!("{index} ORDER BY {column} {way}"))?;
            let mut rows = entries.query([])?;
            while let Some(row) = rows.next()? {
                if let Some(change) = damaged::number_of(row, 1)? {
                    each(Column::of(row, 0)?, change);
                }
            }
            Ok(())
        })();
        if read.is_ok() || read.as_ref().is_err_and(is_absent) {
            return Ok(());
        }
        of_an_index(old, read)?;
    }
    Ok(())
}

/// What the new file was filled with.
struct Filled {
    /// Whether the row of the store has the mark of a close, and is that of the last change.
    was_closed: bool,
    /// The events that the store says it holds.
    held: u64,
    /// How many of them have no row.
    missing: u64,
    /// How often a walk of the events met what SQLite refuses.
    refused: u64,
    changed: u64,
    /// The tables of which a part is lost: a page did not read, a change has no check, or the row of the store is older
    /// than the log.
    tables: Vec<&'static str>,
    /// How many changes are given to no event, as a commit may have been cut.
    cut: u64,
    /// How many a commit without its end names.
    unended: u64,
    /// Whether the journal has an end of no commit at all.
    ends_open: bool,
}

impl Filled {
    /// Whether nothing was found to be lost, so that nothing may be wrong with the new file.
    fn is_whole(&self) -> bool {
        self.missing == 0 && self.changed == 0 && self.tables.is_empty()
    }
}

/// Where an event stands whose row the new file refuses, since it has one of the same event.
enum Stands {
    /// At an earlier change, with its first one. The row there is gone.
    Earlier(i64),
    /// At a later one.
    Later,
    /// Nowhere, or no note of the old file says that it left the earlier one of the two changes.
    Nowhere,
}

/// What came of a row that was to be written.
enum Taken {
    /// It stands at its change, with this one as the first of its event.
    Here(i64),
    /// It has no place in the log: a later row holds its event, or a roll-up took it out.
    Out,
    /// The table does not take it.
    Refused,
}

/// A row whose number its check does not prove.
struct Astray {
    /// The change before it on the walk.
    behind: i64,
    /// The key that it stands under.
    key: i64,
    row: Vec<Column>,
}

/// The columns of an event, as the table has them.
const EVENTS: &str = "SELECT change, id, first, at, kind, version, source, node, run, agent, session, turn, unread, text FROM events NOT INDEXED WHERE change >= ?1 ORDER BY change";

/// [`EVENTS`], the last one first.
const EVENTS_BACK: &str = "SELECT change, id, first, at, kind, version, source, node, run, agent, session, turn, unread, text FROM events NOT INDEXED WHERE change <= ?1 ORDER BY change DESC";

/// The row of a change, as [`EVENTS`] selects it.
const EVENT_AT: &str = "SELECT change, id, first, at, kind, version, source, node, run, agent, session, turn, unread, text FROM events NOT INDEXED WHERE change = ?1";

/// The text of a change.
const TEXT_AT: &str = "SELECT text FROM events NOT INDEXED WHERE change = ?1";

/// A row as it stands.
const AS_IT_IS: &str = "INSERT OR IGNORE INTO events (change, id, first, at, kind, version, source, node, run, agent, session, turn, unread, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";

/// The row of a lost event, with what the old indexes say of it.
const NAMED: &str = "INSERT OR IGNORE INTO events (change, id, first, kind, run, session, unread, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, '')";

/// The text of which the check of a lost change is made ([`Log::checks_the_last`]). No event has it.
const LOST_TEXT: &str = "a lost event";

/// Where the columns of [`EVENTS`] stand.
const ID: usize = 1;
const FIRST: usize = 2;
const UNREAD: usize = 12;
const TEXT: usize = 13;
const COLUMNS: usize = 14;

/// The tables beside the changes and the events, each with the columns of its key. Those of the folded rows are not
/// among them.
const TABLES: [(&str, &[&str]); 8] = [
    ("moved", &["id", "change"]),
    ("differences", &["rowid"]),
    ("names", &["project", "name"]),
    ("bodies", &["reference"]),
    ("bodies_owed", &["reference"]),
    ("pruned", &["at"]),
    ("latest", &["least"]),
    ("removed", &["id"]),
];

/// Fills the new file from the old one.
fn filled(of: &Of<'_>, old: &Connection, new: &Connection, last: Last) -> Result<Filled, Stop> {
    let version: u32 =
        (old.query_row("PRAGMA user_version", [], |row| row.get(0))).map_err(Stop::Old)?;
    new.execute_batch(&format!(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA locking_mode = EXCLUSIVE; PRAGMA foreign_keys = OFF; PRAGMA cache_size = -{CACHE_KIB}; BEGIN;"
    ))
    .and_then(|()| new.pragma_update(None, "application_id", schema::APPLICATION_ID))
    .map_err(Stop::New)?;
    let until = of
        .migrations
        .iter()
        .take_while(|one| one.version <= version);
    let until = until.count();
    super::migrate(new, &of.migrations[..until]).map_err(|error| Stop::Now(error.to_string()))?;
    let store = StoreRow::read(old)?;
    let mut tables = Vec::new();
    for (table, key) in TABLES {
        if has(new, table)? && !copied(old, new, table, key)? {
            tables.push(table);
        }
    }
    // Each change is that of an event, or of one that came again since, or of one that a roll-up took out.
    let gone = || -> Result<i64, Stop> {
        let sql = "SELECT (SELECT count(*) FROM moved) + (SELECT count(*) FROM removed)";
        (new.query_row(sql, [], |row| row.get(0))).map_err(Stop::New)
    };
    let is_told = tables.contains(&"moved") || tables.contains(&"removed");
    let (unended, ends_open) = (last.unended, last.ends_open);
    let mut log = Log::new(old, new, store, last)?;
    log.takes_the_events()?;
    log.finds_the_astray()?;
    let lost = log.what_an_index_names()?;
    log.names_what_moved(&lost)?;
    if log.taken > log.store.last && !is_told {
        // The row of the store is older than the log, and so is its number of the events.
        log.store.held = log.taken - gone()?;
    }
    let without_a_name = log.names_the_lost(lost)?;
    let rows = log.rows;
    let has_each_check = !log.checks[1..=at(log.taken)].contains(&None);
    log.checks_the_last()?;
    log.writes_the_changes()?;
    if !has_each_check {
        tables.push("changes");
    }
    if log.taken != log.store.last {
        tables.push("store");
    }
    // An event whose later text is lost may stand at its earlier change, and the number of the events says nothing then. So the lost
    // ones without a name count beside it, though one of them may be that event, which counts as lost all the same.
    let held = log.store.held.max(rows + without_a_name);
    log.knows_what_came_again(held - rows > without_a_name && !is_told)?;
    let (changed, refused) = (log.changed, log.refused);
    let (last, held) = (log.last, held.min(log.taken).max(rows));
    if has_each_check && !is_told && log.taken > held + gone()? {
        let is_rolled_up =
            new.query_row("SELECT EXISTS (SELECT 1 FROM pruned)", [], |row| row.get(0));
        tables.push(match is_rolled_up.map_err(Stop::New)? {
            true => "removed",
            false => "moved",
        });
    }
    let cut = log.leaves_out_what_may_be_cut()?;
    log.store.write(new, last, held)?;
    if tables.contains(&"names") {
        claims_the_names(new)?;
    }
    takes_the_bodies(of, new, tables.contains(&"bodies_owed"))?;
    new.execute_batch("COMMIT").map_err(Stop::New)?;
    let number = |number: i64| u64::try_from(number).unwrap_or(0);
    Ok(Filled {
        was_closed: log.store.was_closed && last == log.store.last,
        held: number(held),
        missing: number(held - rows),
        refused,
        changed,
        tables,
        cut,
        unended,
        ends_open,
    })
}

/// Whether the new file has a table.
fn has(new: &Connection, table: &str) -> Result<bool, Stop> {
    let sql = "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)";
    (new.query_row(sql, [table], |row| row.get(0))).map_err(Stop::New)
}

/// The one row of the table `store`.
struct StoreRow {
    columns: Vec<Column>,
    id: Uuid,
    last: i64,
    held: i64,
    /// Whether the last writer closed the store.
    was_closed: bool,
}

impl StoreRow {
    fn read(old: &Connection) -> Result<Self, Stop> {
        let lost = || Stop::Why("the row of the store does not read".to_owned());
        let read = (|| {
            let mut store =
                old.prepare("SELECT id, last, held, clean, * FROM store WHERE one = 1")?;
            let many = store.column_count();
            store.query_row([], |row| Column::all(row, many))
        })();
        let mut columns = match read {
            Ok(columns) => columns,
            Err(error) if seek::refused(&error) => return Err(lost()),
            Err(rusqlite::Error::QueryReturnedNoRows) => return Err(lost()),
            Err(error) => return Err(Stop::Old(error)),
        };
        // Each number of the row is a count or a mark. One below 0 is none, and no opening reads it.
        let own = (columns.split_off(4).into_iter())
            .map(|column| match column {
                Column::Other(Value::Integer(..0)) => Column::Other(Value::Integer(0)),
                column => column,
            })
            .collect();
        let id = columns[0].id().ok_or_else(lost)?;
        let number = |at: usize| columns[at].number().filter(|number| *number >= 0);
        let (last, held) = (number(1).ok_or_else(lost)?, number(2).ok_or_else(lost)?);
        if last.max(held) > most_changes(old)? {
            return Err(Stop::Why(format!(
                "its row of the store states {last} changes and {held} events, more than the file has room for"
            )));
        }
        Ok(Self {
            columns: own,
            id,
            last,
            held,
            was_closed: columns[3].number() == Some(1),
        })
    }

    fn write(&self, new: &Connection, last: i64, held: i64) -> Result<(), Stop> {
        let marks = vec!["?"; self.columns.len()].join(", ");
        new.execute(
            &format!("INSERT INTO store VALUES ({marks})"),
            params_from_iter(&self.columns),
        )
        .and_then(|_| {
            new.execute(
                "UPDATE store SET last = ?1, held = ?2, unread = (SELECT coalesce(sum(unread), 0) FROM events) WHERE one = 1",
                [last, held],
            )
        })
        .map_err(Stop::New)?;
        Ok(())
    }
}

/// Which way a table is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Up,
    Down,
}

/// The read of a table by its key.
struct Keyed<'c> {
    connection: &'c Connection,
    table: &'static str,
    key: &'static [&'static str],
}

impl Keyed<'_> {
    /// Gives the rows to `each`, from the last one back as well where a page does not read, and gives whether the table read whole.
    fn read_from_both_ends(
        &self,
        mut each: impl FnMut(&[Column]) -> Result<(), Stop>,
    ) -> Result<bool, Stop> {
        let is_whole = self.read(Way::Up, &mut each)?;
        if !is_whole {
            self.read(Way::Down, &mut each)?;
        }
        Ok(is_whole)
    }

    /// Gives the columns of each row to `each`, up to one of a page that SQLite refuses, and gives whether it read whole.
    fn read(
        &self,
        way: Way,
        mut each: impl FnMut(&[Column]) -> Result<(), Stop>,
    ) -> Result<bool, Stop> {
        let word = match way {
            Way::Up => "ASC",
            Way::Down => "DESC",
        };
        let order: Vec<_> = (self.key.iter().map(|column| format!("{column} {word}"))).collect();
        let sql = format!("SELECT * FROM {} ORDER BY {}", self.table, order.join(", "));
        let mut all = self.connection.prepare(&sql).map_err(Stop::Old)?;
        let many = all.column_count();
        let mut rows = all.query([]).map_err(Stop::Old)?;
        loop {
            let row = match rows.next() {
                Ok(None) => return Ok(true),
                Ok(Some(row)) => Column::all(row, many),
                Err(error) => Err(error),
            };
            match row {
                Ok(row) => each(&row)?,
                Err(error) if refused_beside(&error) => {
                    begins_again(self.connection)?;
                    return Ok(false);
                }
                Err(error) => return Err(Stop::Old(error)),
            }
        }
    }

    /// The names of the columns.
    fn columns(&self) -> rusqlite::Result<Vec<String>> {
        let all = (self.connection).prepare(&format!("SELECT * FROM {}", self.table))?;
        Ok(all.column_names().map(str::to_owned).collect())
    }
}

/// Copies a table row by row, and gives whether it read whole. Where it did not, it is read from its end as well.
fn copied(
    old: &Connection,
    new: &Connection,
    table: &'static str,
    key: &'static [&'static str],
) -> Result<bool, Stop> {
    let of = Keyed {
        connection: old,
        table,
        key,
    };
    let many = of.columns().map_err(Stop::Old)?.len();
    let marks = vec!["?"; many].join(", ");
    let sql = format!("INSERT OR IGNORE INTO {table} VALUES ({marks})");
    let mut into = new.prepare(&sql).map_err(Stop::New)?;
    let mut is_taken = true;
    let put = |row: &[Column]| {
        match into.execute(params_from_iter(row)) {
            Ok(1) => {}
            // The new table has the row already, or its rules refuse it.
            Ok(_) => is_taken = false,
            Err(error) if is_of_the_row(&error) => is_taken = false,
            Err(error) => return Err(Stop::New(error)),
        }
        Ok(())
    };
    let is_whole = of.read_from_both_ends(put)?;
    Ok(is_whole && is_taken)
}

/// How many rows of a table the new file lacks that the old one gives, read from either end.
fn lacks_rows(
    old: &Connection,
    new: &Connection,
    table: &'static str,
    key: &'static [&'static str],
) -> Result<u64, Stop> {
    let of = Keyed {
        connection: old,
        table,
        key,
    };
    let columns = of.columns().map_err(Stop::Old)?;
    let is = columns.iter().map(|column| format!("{column} IS ?"));
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM {table} WHERE {})",
        is.collect::<Vec<_>>().join(" AND ")
    );
    let mut there = new.prepare(&sql).map_err(Stop::New)?;
    let mut lacks = 0;
    let holds = |row: &[Column]| {
        let is_there = there.query_row(params_from_iter(row), |row| row.get::<_, bool>(0));
        lacks += u64::from(!is_there.map_err(Stop::New)?);
        Ok(())
    };
    of.read_from_both_ends(holds)?;
    Ok(lacks)
}

/// Whether the new file refuses a row for what the row says.
fn is_of_the_row(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch)
    )
}

/// The statements that run for each event of the new file.
struct Statements<'c> {
    event: RefCell<Statement<'c>>,
    as_it_is: RefCell<Statement<'c>>,
    is_removed: RefCell<Statement<'c>>,
}

/// What each of [`INDEXES`] names for a change.
type Lost = HashMap<i64, [Option<Column>; 4]>;

/// The log on its way into the new file.
struct Log<'c> {
    old: &'c Connection,
    new: &'c Connection,
    store: StoreRow,
    /// The last change that an event took, and the one behind which the new file goes on.
    taken: i64,
    last: i64,
    /// The check of each change, by its number.
    checks: Vec<Option<u32>>,
    /// Whether the new file has an event at a change, and how many it has.
    held: Vec<bool>,
    rows: i64,
    /// The first change of each event that came again, by its id, and the changes that such events left.
    firsts: HashMap<[u8; 16], i64>,
    left: BTreeSet<i64>,
    /// The changes of the events whose row names an earlier one as the first, of which no note is known.
    came_again: Vec<i64>,
    statements: Rc<Statements<'c>>,
    /// Whether a roll-up took any event out of the log.
    has_removed: bool,
    astray: Vec<Astray>,
    refused: u64,
    changed: u64,
}

/// A place in a list by the number of a change.
fn at(change: i64) -> usize {
    usize::try_from(change).unwrap_or(usize::MAX)
}

impl<'c> Log<'c> {
    /// Reads the changes, and mends those that lost their check.
    fn new(
        old: &'c Connection,
        new: &'c Connection,
        store: StoreRow,
        Last {
            taken,
            goes_on: last,
            ..
        }: Last,
    ) -> Result<Self, Stop> {
        // A key that stands there twice is one that a disk changed, and the check of both is lost.
        let mut checks = vec![None; at(last) + 1];
        let mut is_there = vec![false; checks.len()];
        let sql = r#"SELECT change, "check" FROM changes WHERE change >= ?1 ORDER BY change"#;
        let refused = walk(old, (sql, Way::Up, false), last, |row| {
            let key = damaged::number_of(row, 0).map_err(Stop::Old)?;
            let check = damaged::check_of(row, 1).map_err(Stop::Old)?;
            if let Some(key) = key.filter(|key| (1..=last).contains(key)) {
                let is_first = !std::mem::replace(&mut is_there[at(key)], true);
                checks[at(key)] = check.filter(|_| is_first);
            }
            Ok(())
        })?;
        drop(is_there);
        if refused > 0 {
            // Beside a page that SQLite refuses the walk may have left out some that read.
            let sql = r#"SELECT "check" FROM changes WHERE change = ?1"#;
            let mut one = old.prepare(sql).map_err(Stop::Old)?;
            for change in 1..=last {
                if checks[at(change)].is_none() {
                    let check = one.query_row([change], |row| damaged::check_of(row, 0));
                    let is_refused = check.as_ref().is_err_and(refused_beside);
                    checks[at(change)] = match is_refused {
                        true => begins_again(old).map(|()| None)?,
                        false => unless_refused(check)?.flatten(),
                    };
                }
            }
        }
        let (mut firsts, mut left) = (HashMap::new(), BTreeSet::new());
        {
            let mut moved = new
                .prepare("SELECT id, change FROM moved")
                .map_err(Stop::New)?;
            let mut rows = moved.query([]).map_err(Stop::New)?;
            while let Some(row) = rows.next().map_err(Stop::New)? {
                let change: i64 = row.get(1).map_err(Stop::New)?;
                left.insert(change);
                if let Ok(id) = row.get::<_, [u8; 16]>(0) {
                    let first = firsts.entry(id).or_insert(change);
                    *first = change.min(*first);
                }
            }
        }
        let prepared = |sql| new.prepare(sql).map(RefCell::new).map_err(Stop::New);
        let statements = Statements {
            event: prepared(EVENT)?,
            as_it_is: prepared(AS_IT_IS)?,
            is_removed: prepared(IS_REMOVED)?,
        };
        let has_removed = new.query_row("SELECT EXISTS (SELECT 1 FROM removed)", [], |row| {
            row.get(0)
        });
        let mut log = Self {
            old,
            new,
            taken,
            last,
            held: vec![false; checks.len()],
            rows: 0,
            checks,
            firsts,
            left,
            statements: Rc::new(statements),
            has_removed: has_removed.map_err(Stop::New)?,
            came_again: Vec::new(),
            astray: Vec::new(),
            refused: 0,
            changed: 0,
            store,
        };
        log.mends_the_checks()?;
        Ok(log)
    }

    /// Whether a change is one of the store.
    fn is_one(&self, change: i64) -> bool {
        (1..=self.last).contains(&change)
    }

    fn check(&self, change: i64) -> Option<u32> {
        self.checks.get(at(change)).copied().flatten()
    }

    /// The check that a text has at a change, where the one before it is known.
    fn check_with(&self, change: i64, text: &str) -> Option<u32> {
        Some(match change {
            1 => check_of(self.store.id.as_bytes(), text),
            _ => check_of(&self.check(change - 1)?.to_be_bytes(), text),
        })
    }

    /// Whether a text is the one that came for a change, where the checks say so.
    fn came(&self, change: i64, text: &str) -> Option<bool> {
        Some(self.check_with(change, text)? == self.check(change)?)
    }

    /// The text of a change, as a search in the old table finds it. What it says is held to a check.
    fn text(&self, change: i64) -> Result<Option<String>, Stop> {
        let text = (self.old).query_row(TEXT_AT, [change], |row| damaged::text_of(row, 0));
        Ok(unless_refused(text)?.and_then(Result::ok))
    }

    /// Makes the checks again that are lost: each from the one before it and the text of its event. They are taken where
    /// the next check that is left is the one of its event behind them, which proves every one of them.
    fn mends_the_checks(&mut self) -> Result<(), Stop> {
        let mut change = 1;
        while change <= self.last {
            if self.check(change).is_some() {
                change += 1;
                continue;
            }
            let first = change;
            let mut are_made = true;
            while change <= self.last && self.check(change).is_none() {
                if are_made {
                    let text = self.text(change)?;
                    let check = text.and_then(|text| self.check_with(change, &text));
                    self.checks[at(change)] = check;
                    are_made = check.is_some();
                    if !are_made {
                        continue;
                    }
                }
                change += 1;
            }
            let proven = are_made
                && change <= self.last
                && (self.text(change)?).is_some_and(|text| self.came(change, &text) == Some(true));
            if !proven {
                self.checks[at(first)..at(change)].fill(None);
            }
            change += 1;
        }
        Ok(())
    }

    /// Writes the row of an event at a change with its first one. No row comes into the new file another way, so what else the store
    /// says of an event is asked here, for a row that reads whole, for what is left of one, and for an entry of an index:
    ///
    /// - A roll-up took the event out. A disk may bring back a page of before, with the row, and the row counts for nothing. What the
    ///   page held since is missed by the number of the events then, and by the indexes.
    /// - The event came again. It has one row, at the last of its changes ([`Log::makes_way`]).
    fn writes(
        &mut self,
        id: Option<&[u8; 16]>,
        (change, mut first): (i64, i64),
        mut write: impl FnMut(i64) -> rusqlite::Result<usize>,
    ) -> Result<Taken, Stop> {
        if let Some(id) = id
            && self.is_removed(id)?
        {
            return Ok(Taken::Out);
        }
        loop {
            match write(first) {
                Ok(0) => {}
                Ok(_) => {
                    self.held[at(change)] = true;
                    self.rows += 1;
                    return Ok(Taken::Here(first));
                }
                Err(error) if is_of_the_row(&error) => {}
                Err(error) => return Err(Stop::New(error)),
            }
            let Some(id) = id else {
                return Ok(Taken::Refused);
            };
            match self.makes_way(id, change)? {
                Stands::Earlier(its) => first = first.min(its),
                Stands::Later => return Ok(Taken::Out),
                Stands::Nowhere => return Ok(Taken::Refused),
            }
        }
    }

    /// Whether a roll-up took the event of an id out of the log.
    fn is_removed(&self, id: &[u8; 16]) -> Result<bool, Stop> {
        if !self.has_removed {
            return Ok(false);
        }
        let mut removed = self.statements.is_removed.borrow_mut();
        (removed.query_row([id], |row| row.get(0))).map_err(Stop::New)
    }

    /// Whether a change lies in the span of a roll-up, which may have taken its event out.
    fn is_in_a_roll_up(&self, change: i64) -> Result<bool, Stop> {
        if !self.has_removed {
            return Ok(false);
        }
        (self.new.query_row(REMOVED, [change], |row| row.get(0))).map_err(Stop::New)
    }

    /// Writes an event whose text is the one that came for its change, as the append writes it.
    fn put(&mut self, change: i64, row: &[Column], text: &str) -> Result<bool, Stop> {
        let Ok(raw) = serde_json::from_str::<&RawValue>(text) else {
            return Ok(false);
        };
        let Ok(stated) = Stated::of(raw) else {
            return Ok(false);
        };
        let id = stated.id.as_bytes();
        let noted = self.firsts.get(id).copied().filter(|first| *first < change);
        let mut first = match row[FIRST]
            .number()
            .filter(|own| *own < change && self.is_one(*own))
        {
            // A note says the same, or no other event is known to have had the number.
            Some(own) if !self.held[at(own)] && !self.is_left_by_another(id, own)? => own,
            _ => noted.unwrap_or(change),
        };
        let unread = match row[UNREAD].number() {
            Some(unread @ (0 | 1)) => unread == 1,
            _ => matches!(
                ReadEvent::from_text_stated(raw.to_owned()),
                Ok((ReadEvent::Unread(_), _)) | Err(_)
            ),
        };
        let into = Rc::clone(&self.statements);
        let write = |first| {
            let mut event = into.event.borrow_mut();
            write_event(&mut event, change, first, &stated, unread, text).map(|()| 1)
        };
        first = match self.writes(Some(id), (change, first), write)? {
            Taken::Here(first) => first,
            Taken::Out => return Ok(true),
            Taken::Refused => return Ok(false),
        };
        if first < change && noted.is_none_or(|noted| first < noted) {
            self.came_again.push(change);
        }
        Ok(true)
    }

    /// Whether an event with another id left a change. A note of an id that no event has is one of which the id changed.
    fn is_left_by_another(&self, id: &[u8; 16], change: i64) -> Result<bool, Stop> {
        if !self.has_left(change) || says_left(self.old, id, change)? {
            return Ok(false);
        }
        let sql = "SELECT id FROM moved WHERE change = ?1";
        let mut of = self.new.prepare(sql).map_err(Stop::New)?;
        let mut of = of.query([change]).map_err(Stop::New)?;
        while let Some(row) = of.next().map_err(Stop::New)? {
            let other = Column::of(row, 0).map_err(Stop::New)?;
            let stands = (self.old).query_row(damaged::CHANGE_OF, [&other], |_| Ok(()));
            if of_an_index(self.old, stands)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What the new file has of the event of a row that it refuses. An event that came again has one row, at the last of its
    /// changes, and a disk may bring back the page of an earlier one.
    ///
    /// Where it stands at an earlier change, that row makes way, and where it stands at a later one, the refused row is the
    /// earlier one. In both a note of the old file has to say that the event left the earlier change. Nothing else says it: an index may have
    /// one changed bit, and a row another key. So a row that its check proves stays where nothing says so, and if the old file gives both
    /// texts, no new file is made.
    fn makes_way(&mut self, id: &[u8; 16], change: i64) -> Result<Stands, Stop> {
        let sql = "SELECT change, first FROM events WHERE id = ?1";
        let stands = self.new.query_row(sql, [id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        });
        let Some((there, first)) = stands.optional().map_err(Stop::New)? else {
            return Ok(Stands::Nowhere);
        };
        let earlier = there.min(change);
        if there == change || !says_left(self.old, id, earlier)? {
            return Ok(Stands::Nowhere);
        }
        let sql = "INSERT OR IGNORE INTO moved (id, change, run, session) SELECT id, ?2, run, session FROM events WHERE id = ?1";
        (self.new.execute(sql, params![id, earlier])).map_err(Stop::New)?;
        self.left.insert(earlier);
        if there > change {
            let sql = "UPDATE events SET first = min(first, ?2) WHERE id = ?1";
            (self.new.execute(sql, params![id, change])).map_err(Stop::New)?;
            return Ok(Stands::Later);
        }
        (self.new.execute("DELETE FROM events WHERE id = ?1", [id])).map_err(Stop::New)?;
        self.held[at(there)] = false;
        self.rows -= 1;
        Ok(Stands::Earlier(first))
    }

    /// Writes a row as it is at a change. Where the new table refuses what it says, its event is lost.
    fn put_as_it_is(&mut self, change: i64, mut row: Vec<Column>) -> Result<bool, Stop> {
        let integer = |number| Column::Other(Value::Integer(number));
        row[0] = integer(change);
        // Neither of the two is part of the mark of what is left of a row.
        let first = row[FIRST].number();
        if first.is_none_or(|first| !(1..=change).contains(&first)) {
            row[FIRST] = integer(change);
        }
        if !matches!(row[UNREAD].number(), Some(0 | 1)) {
            row[UNREAD] = integer(1);
        }
        let text = row[TEXT].text().filter(|text| !text.is_empty());
        let changed = text.map(|text| self.came(change, text));
        let (id, first) = (row[ID].id(), row[FIRST].number().unwrap_or(change));
        let into = Rc::clone(&self.statements);
        let write = |first| {
            row[FIRST] = integer(first);
            (into.as_it_is.borrow_mut()).execute(params_from_iter(&row))
        };
        let id = id.as_ref().map(Uuid::as_bytes);
        Ok(match self.writes(id, (change, first), write)? {
            Taken::Here(first) => {
                if first < change {
                    self.came_again.push(change);
                }
                self.changed += u64::from(changed == Some(Some(false)));
                true
            }
            Taken::Out => true,
            Taken::Refused => false,
        })
    }

    /// Takes the row of an event on the walk of their table.
    fn takes(&mut self, behind: &mut i64, key: i64, row: Vec<Column>) -> Result<(), Stop> {
        let is_free = self.is_one(key) && !self.held[at(key)];
        let text = row[TEXT].text();
        let came = match text {
            Some(text) if self.is_one(key) => self.came(key, text),
            Some(_) => Some(false),
            None => None,
        };
        if let Some(text) = text
            && came == Some(true)
        {
            // Where the number is taken, the walk met the row twice.
            if !is_free {
                return Ok(());
            }
            if self.put(key, &row, text)? {
                *behind = key;
                return Ok(());
            }
        } else if came.is_none() && text.is_some() && is_free && key > *behind {
            // Nothing says that the row is not the one of its key. One whose text is lost waits for those that have theirs.
            if self.put_as_it_is(key, row.clone())? {
                *behind = key;
                return Ok(());
            }
        }
        if self.astray.len() >= MOST_ASTRAY {
            return Err(Stop::Why(format!(
                "more than {MOST_ASTRAY} rows of its log do not say which change they are"
            )));
        }
        self.astray.push(Astray {
            behind: *behind,
            key,
            row,
        });
        Ok(())
    }

    /// Writes every row of the log whose number is sure.
    fn takes_the_events(&mut self) -> Result<(), Stop> {
        let old = self.old;
        let mut behind = 0;
        let last = self.last;
        self.refused = walk(old, (EVENTS, Way::Up, true), last, |row| {
            let columns = Column::all(row, COLUMNS).map_err(Stop::Old)?;
            let key = columns[0].number().unwrap_or(0);
            self.takes(&mut behind, key, columns)
        })?;
        if self.refused == 0 {
            return Ok(());
        }
        // Beside a page that SQLite refuses the walk may have left out some that read.
        walk(old, (EVENTS_BACK, Way::Down, true), last, |row| {
            let key = damaged::number_of(row, 0).map_err(Stop::Old)?.unwrap_or(0);
            if self.is_one(key) && (self.held[at(key)] || self.has_left(key)) {
                // The key may be what a disk changed, and the row another one than the one that stands there.
                let Ok(text) = damaged::text_of(row, TEXT).map_err(Stop::Old)? else {
                    return Ok(());
                };
                let is_its = self.came(key, &text) == Some(true);
                if is_its || self.stands_as(key, &text)? {
                    return Ok(());
                }
            }
            let columns = Column::all(row, COLUMNS).map_err(Stop::Old)?;
            self.takes(&mut (key - 1), key, columns)
        })?;
        let mut one = old.prepare(EVENT_AT).map_err(Stop::Old)?;
        for change in 1..=self.last {
            if self.held[at(change)] || self.has_left(change) {
                continue;
            }
            let row = one.query_row([change], |row| Column::all(row, COLUMNS));
            if let Some(row) = unless_refused(row)? {
                self.takes(&mut (change - 1), change, row)?;
            }
        }
        Ok(())
    }

    /// Whether the new file has a text at a change.
    fn stands_as(&self, change: i64, text: &str) -> Result<bool, Stop> {
        let there = (self.new).query_row(TEXT_AT, [change], |row| damaged::text_of(row, 0));
        let there = there.optional().map_err(Stop::New)?;
        Ok(there.is_some_and(|there| there.is_ok_and(|there| there == text)))
    }

    /// Notes the first change of each event that came again, as its row says it: the page of the notes may be lost, or an older one. Where
    /// an index names another event for that change, which is lost, a disk changed the number, and the event came once. The changes
    /// between its first and its last are known by the notes alone.
    fn names_what_moved(&mut self, lost: &Lost) -> Result<(), Stop> {
        let of =
            "SELECT first, kind, run, session FROM events WHERE change = ?1 AND first < change";
        let note = "INSERT OR IGNORE INTO moved (id, change, run, session) SELECT id, first, run, session FROM events WHERE change = ?1";
        let once = "UPDATE events SET first = change WHERE change = ?1";
        for change in core::mem::take(&mut self.came_again) {
            let own = (self.new).query_row(of, [change], |row| {
                Ok((row.get(0)?, [1, 2, 3].map(|at| Column::of(row, at))))
            });
            let Some((first, own)) = own.optional().map_err(Stop::New)? else {
                continue;
            };
            // An entry with its own id names no lost event ([`Log::what_an_index_names`]).
            let is_of_another = lost.get(&first).is_some_and(|named| {
                let differs = |(named, own): (&Option<Column>, &rusqlite::Result<Column>)| {
                    (named.as_ref())
                        .is_some_and(|named| !own.as_ref().is_ok_and(|own| own == named))
                };
                named[0].is_some() || named[1..].iter().zip(&own).any(differs)
            }) || self.held[at(first)];
            let sql = if is_of_another { once } else { note };
            self.new.execute(sql, [change]).map_err(Stop::New)?;
            if !is_of_another {
                self.left.insert(first);
            }
        }
        Ok(())
    }

    /// Whether the event of a change left it, as it came again.
    fn has_left(&self, change: i64) -> bool {
        self.left.contains(&change)
    }

    /// Whether a row that does not prove its text may stand at its key: the number is one of the store and free, and no
    /// other row holds one between it and the row before it.
    fn may_stand(&self, one: &Astray) -> bool {
        self.is_one(one.key)
            && one.key > one.behind
            && !self.held[at(one.behind) + 1..=at(one.key)].contains(&true)
    }

    /// The change whose check proves a text: the one under the key of its row, or the one that the old index of the ids names.
    fn proves(&self, one: &Astray, text: &str) -> Result<Option<i64>, Stop> {
        let fits = |change: &i64| {
            self.is_one(*change)
                && !self.held[at(*change)]
                && self.came(*change, text) == Some(true)
        };
        let named = self.named(one)?;
        Ok([one.key].into_iter().chain(named).find(fits))
    }

    /// The change that the old index of the ids names for the id of a row.
    fn named(&self, one: &Astray) -> Result<Option<i64>, Stop> {
        let Some(id) = one.row[ID].id() else {
            return Ok(None);
        };
        let named = (self.old).query_row(damaged::CHANGE_OF, [id.as_bytes()], |row| row.get(0));
        of_an_index(self.old, named)
    }

    /// Whether the check of the change of a row is what is wrong, and not its text: with the check that the text
    /// makes, the event behind it is the one that came. The check is put right then.
    fn mends_the_check(&mut self, change: i64, text: &str) -> Result<bool, Stop> {
        let Some(check) = self.check_with(change, text) else {
            return Ok(false);
        };
        let Some(next) = self.text(change + 1)? else {
            return Ok(false);
        };
        let before = self.checks[at(change)].replace(check);
        if self.is_one(change + 1) && self.came(change + 1, &next) == Some(true) {
            return Ok(true);
        }
        self.checks[at(change)] = before;
        Ok(false)
    }

    /// Writes the rows whose number the walk did not prove, each where something else proves it, and as it is under its
    /// own key where nothing does.
    fn finds_the_astray(&mut self) -> Result<(), Stop> {
        for one in core::mem::take(&mut self.astray) {
            if let Some(text) = one.row[TEXT].text() {
                let mut own = self.proves(&one, text)?;
                if own.is_none() && self.may_stand(&one) && self.mends_the_check(one.key, text)? {
                    own = Some(one.key);
                }
                if let Some(change) = own
                    && self.put(change, &one.row, text)?
                {
                    continue;
                }
            }
            if self.may_stand(&one) {
                self.put_as_it_is(one.key, one.row)?;
                continue;
            }
            let named = self.named(&one)?;
            // An older page of the index names a change that the event left. Where a row with a text has no place, or one that is
            // not its own, the new file does not take the name.
            let free = named.filter(|named| {
                self.is_one(*named) && !self.held[at(*named)] && !self.has_left(*named)
            });
            if let Some(change) = free {
                self.put_as_it_is(change, one.row)?;
            }
        }
        Ok(())
    }

    /// What the old indexes say of each change that has no row and that no event is known to have left.
    ///
    /// Where the index of the ids names a later one for an event that stands at its change, its text is the older one of two, or a disk
    /// changed the entry, and nobody can tell.
    fn what_an_index_names(&self) -> Result<Lost, Stop> {
        let mut lost = Lost::new();
        for (at_column, index) in INDEXES.into_iter().enumerate() {
            let mut found = Vec::new();
            entries(self.old, index, |value, change| {
                let is_lost =
                    self.is_one(change) && !self.held[at(change)] && !self.has_left(change);
                if is_lost {
                    found.push((change, value));
                }
            })?;
            for (change, value) in found {
                if at_column == 0 {
                    let Some(id) = value.id() else {
                        continue;
                    };
                    match self.stands_elsewhere(&id, change)? {
                        Some(there) if there < change => {
                            return Err(Stop::Why(format!(
                                "the index of the ids names the change {change} for an event that stands at {there}, and no note says that it came again"
                            )));
                        }
                        Some(_) => continue,
                        None => {}
                    }
                }
                lost.entry(change).or_default()[at_column] = Some(value);
            }
        }
        Ok(lost)
    }

    /// Gives each event that has no row one with what the old indexes say of it, and gives of how many lost events the id is not known:
    /// those of which an index names the change alone, and the one of the last change, which no event leaves.
    fn names_the_lost(&mut self, lost: Lost) -> Result<i64, Stop> {
        let mut without = BTreeSet::new();
        let is_alone = |entries: &[Option<Column>; 4]| entries[1..].iter().all(Option::is_none);
        let mut lost: Vec<_> = lost.into_iter().collect();
        lost.sort_unstable_by_key(|(change, entries)| (is_alone(entries), *change));
        let mut named = self.new.prepare(NAMED).map_err(Stop::New)?;
        for (change, entries) in lost {
            // A garbled page of the index of the ids names any event. So one that it names alone is lost where the store held
            // more events than there are rows by now.
            if self.has_left(change) || is_alone(&entries) && self.rows >= self.store.held {
                continue;
            }
            let [id, kind, run, session] = entries;
            let id = id.as_ref().and_then(Column::id);
            let id = id.as_ref().map(Uuid::as_bytes);
            if let Some(id) = id
                && self.is_removed(id)?
            {
                continue;
            }
            // What has no id cannot have a row. The number of the held events still misses it.
            let Some(id) = id else {
                if !self.is_in_a_roll_up(change)? {
                    without.insert(change);
                }
                continue;
            };
            let first = self.firsts.get(id).copied();
            let first = first.filter(|first| *first < change).unwrap_or(change);
            let write = |first| named.execute(params![change, id, first, kind, run, session]);
            // Where the event came again, its later row is lost, and an index names it still. No read gives the earlier text
            // for it.
            self.writes(Some(id), (change, first), write)?;
        }
        if !self.held[at(self.taken)] && !self.is_let_go(self.taken)? {
            without.insert(self.taken);
        }
        Ok(i64::try_from(without.len()).unwrap_or(i64::MAX))
    }

    /// Whether a note with the id of its place says that no event is at a change any more, as a person let a lost one go or a commit may
    /// have been cut. No event leaves the last change another way.
    fn is_let_go(&self, change: i64) -> Result<bool, Stop> {
        let place = Uuid::from_u64_pair(0, change.unsigned_abs());
        says_left(self.old, place.as_bytes(), change)
    }

    /// Leaves out each change that no event is known to have taken, as a commit may have been cut, and gives how many there are. The table of
    /// the changes that events left has them, as it has that of a lost event which a person let go (`indexes::lost`), with the id of its
    /// place. So no start looks for an event there, and the next one gets a number behind them.
    fn leaves_out_what_may_be_cut(&self) -> Result<u64, Stop> {
        let note = "INSERT OR IGNORE INTO moved (id, change) VALUES (?1, ?2)";
        let mut note = self.new.prepare(note).map_err(Stop::New)?;
        let mut cut = 0;
        for change in self.taken + 1..=self.last {
            if !self.held[at(change)] && !self.has_left(change) {
                let place = Uuid::from_u64_pair(0, change.unsigned_abs());
                let noted = note.execute(params![place.as_bytes(), change]);
                cut += noted.map_err(Stop::New)? as u64;
            }
        }
        Ok(cut)
    }

    /// The other change at which the event of an id stands, where no note says that it left the earlier one of the two.
    fn stands_elsewhere(&self, id: &Uuid, change: i64) -> Result<Option<i64>, Stop> {
        let sql = "SELECT change FROM events WHERE id = ?1";
        let there = (self.new).query_row(sql, [id.as_bytes()], |row| row.get::<_, i64>(0));
        Ok(match there.optional().map_err(Stop::New)? {
            Some(there) if !says_left(self.old, id.as_bytes(), there.min(change))? => Some(there),
            _ => None,
        })
    }

    /// Ends the making where a note says that an event left a change and nothing says at which one it stands: its earlier text may be the
    /// one that stands, and its change may lie behind the last one. `lacks` says whether events are missing of which no change is known.
    /// A note with the id of its place, which begins with zeros, is of no event that came again ([`Log::is_let_go`]).
    fn knows_what_came_again(&self, lacks: bool) -> Result<(), Stop> {
        let sql = "SELECT m.change FROM moved m LEFT JOIN events e ON e.id = m.id WHERE e.change = m.change OR ?1 AND e.id IS NULL AND substr(m.id, 1, 8) <> zeroblob(8) AND m.id NOT IN (SELECT id FROM removed) LIMIT 1";
        let left = (self.new).query_row(sql, [lacks], |row| row.get::<_, i64>(0));
        match left.optional().map_err(Stop::New)? {
            Some(change) => Err(Stop::Why(format!(
                "a note says that an event left the change {change}, and nothing says at which one it stands"
            ))),
            None => Ok(()),
        }
    }

    /// Gives each change behind the last check that is left one: that of the text of its event, or where the event is lost
    /// one that no text has, so that the change is not taken for one that was never made.
    fn checks_the_last(&mut self) -> Result<(), Stop> {
        let of_the_last = self.checks.iter().rposition(Option::is_some).unwrap_or(0);
        let mut text = self.new.prepare(TEXT_AT).map_err(Stop::New)?;
        for change in (1..=self.last).skip(of_the_last) {
            let own = text.query_row([change], |row| damaged::text_of(row, 0));
            let own = own.optional().map_err(Stop::New)?.and_then(Result::ok);
            let own = own.filter(|text| !text.is_empty());
            let own = own.as_deref().unwrap_or(LOST_TEXT);
            let none = || check_of(self.store.id.as_bytes(), own);
            let check = self.check_with(change, own).unwrap_or_else(none);
            self.checks[at(change)] = Some(check);
        }
        Ok(())
    }

    /// Writes the changes that have a check.
    fn writes_the_changes(&mut self) -> Result<(), Stop> {
        let sql = r#"INSERT INTO changes (change, "check") VALUES (?1, ?2)"#;
        let mut into = self.new.prepare(sql).map_err(Stop::New)?;
        for change in 1..=self.last {
            if let Some(check) = self.check(change) {
                (into.execute([change, i64::from(check)])).map_err(Stop::New)?;
            }
        }
        Ok(())
    }
}

/// The indexes of the events that still name what the table lost: the column that each is of, and its entries, with
/// that column as `id`.
const INDEXES: [(&str, &str); 4] = [
    (
        "id",
        "SELECT id AS id, change FROM events INDEXED BY sqlite_autoindex_events_1 WHERE id IS NOT NULL",
    ),
    (
        "kind",
        "SELECT kind AS id, change FROM events INDEXED BY events_of_kind WHERE kind IS NOT NULL",
    ),
    (
        "run",
        "SELECT run AS id, change FROM events INDEXED BY events_of_run WHERE run IS NOT NULL",
    ),
    (
        "session",
        "SELECT session AS id, change FROM events INDEXED BY events_of_session WHERE session IS NOT NULL",
    ),
];

/// Whether a statement names an index that the schema does not have.
fn is_absent(error: &rusqlite::Error) -> bool {
    error.sqlite_error_code() == Some(ErrorCode::Unknown)
}

/// Claims the names of the runs again by the starts that the log holds, in their order. Those that were copied stand.
fn claims_the_names(new: &Connection) -> Result<(), Stop> {
    let mut starts = new
        .prepare(
            "SELECT text FROM events WHERE kind = 'run.started' AND unread = 0 ORDER BY change",
        )
        .map_err(Stop::New)?;
    let mut claim = new.prepare(CLAIM).map_err(Stop::New)?;
    let mut rows = starts.query([]).map_err(Stop::New)?;
    while let Some(row) = rows.next().map_err(Stop::New)? {
        let Ok(text) = damaged::text_of(row, 0).map_err(Stop::New)? else {
            continue;
        };
        let Ok(text) = RawValue::from_string(text) else {
            continue;
        };
        if let Ok((event, _)) = ReadEvent::from_text_stated(text)
            && let Some((project, name, run)) = start_of(&event)
        {
            let named = params![project.as_bytes(), name.as_str(), run.as_bytes()];
            claim.execute(named).map_err(Stop::New)?;
        }
    }
    Ok(())
}

/// Gives each body whose file is there a row, since the opening removes the file of a body that has none. The sync of such a
/// body is owed, so that the opening holds it to its hash, and that of every body where the table of the owed ones is lost.
fn takes_the_bodies(of: &Of<'_>, new: &Connection, owes_all: bool) -> Result<(), Stop> {
    let there = bodies_under(&of.home.join(FOLDER))
        .map_err(|error| Stop::Now(format!("its bodies cannot be listed: {error}")))?;
    let mut into = new
        .prepare("INSERT OR IGNORE INTO bodies (reference, size) VALUES (?1, ?2)")
        .map_err(Stop::New)?;
    let owe = "INSERT OR IGNORE INTO bodies_owed (reference) SELECT reference FROM bodies WHERE removed = 0 AND (?1 OR reference = ?2)";
    let mut owe = match has(new, "bodies_owed")? {
        true => Some(new.prepare(owe).map_err(Stop::New)?),
        false => None,
    };
    for (body, size) in there {
        let size = i64::try_from(size).unwrap_or(i64::MAX);
        let is_new = (into.execute(params![body.as_str(), size])).map_err(Stop::New)? == 1;
        if let Some(owe) = owe.as_mut().filter(|_| is_new) {
            (owe.execute(params![false, body.as_str()])).map_err(Stop::New)?;
        }
    }
    if let Some(owe) = owe.as_mut().filter(|_| owes_all) {
        owe.execute(params![true, ""]).map_err(Stop::New)?;
    }
    // The opening does so after a stop that was not clean. It removes no file of a body before it was opened once more.
    (new.execute("UPDATE store SET clean = 0", [])).map_err(Stop::New)?;
    Ok(())
}

#[cfg(test)]
mod tests;
