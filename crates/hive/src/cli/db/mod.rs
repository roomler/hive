//! `hive db`: the check and the backup of the database of the home, which run beside a daemon
//! that writes it, and the word of the person on what its log lost.
//!
//! - `hive db check` reads the whole file (`PRAGMA integrity_check` and the rules of the schema),
//!   and prints the version of its schema, its counts and what is wrong. It ends with 1 where
//!   something is. The file does not say which of its lost events wait for the word of the person, and which they accepted.
//!   So the command asks the daemon of the home where one runs, and says that last with what the person does next. Nothing of
//!   that changes how it ends. Where SQLite finds the file damaged, it says what the next start does with it ([`next_start`]).
//! - `hive db backup <file>` copies the database into `<file>`, a file that is not there yet. It
//!   holds the log and not the bodies under `blobs/`, and it says so. The copy is written beside
//!   it as `<file>.part` from one transaction of reading, and moved onto its name by the store's
//!   one move onto a name (`hive_store::sqlite::moving`). Windows refuses the move while another
//!   program holds the new file open, as a scanner of endpoint protection does, so the move is
//!   tried again, [`MOVE_PAUSE`] apart ([`pause`]), `MOVE_TRIES` times at the most, waiting on the
//!   timer of the daemon's sources. Where the move still fails, the copy stays whole in
//!   `<file>.part`, and the message says so. Where rows of the log do not read, it says how many of the
//!   copy do not, and that the older backup is to be kept. Where the copy does not give an event that the
//!   database gives, it says that the copy is not whole. No command removes a backup.
//! - `hive db accept` asks the person about the events that the log lost, and gives the daemon their word that
//!   they know of them ([`accept`]). It is the one of the three that needs the daemon.
//!
//! `--help` or `-h` anywhere among the words shows the usage and does nothing else, and a name of a file
//! that begins with `-` is refused: `./-name` is one.
//!
//! A restore is a copy put back while the daemon is stopped. A client's cursor of the store before
//! the restore is then stale, as the contract of the store says.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive_api::contract::unknown_events::UnknownEvents;
use hive_store::contract::StoreError;
use hive_store::sqlite::backup::{self, Backup, Depth, Integrity};
use hive_store::sqlite::damaged::NotRead;
use hive_store::sqlite::moving::{self, Onto, Pause};
use hive_store::sqlite::{self, FILE, Left};

use super::client::{Client, WAIT};
use super::words::Streams;
use super::words::engine::HELP;
use crate::daemon::placing::lost::is_of_the_work;
use crate::daemon::sources::Deadline;

pub mod accept;

/// What `hive db` prints where it does not know its words.
pub const USAGE: &str = "usage: hive db check | hive db backup <file> | hive db accept\n";

/// The pause between two tries of a move onto a name that another program holds.
pub const MOVE_PAUSE: Duration = Duration::from_millis(100);

/// The pause of `hive db` between two tries of a move onto a name that another program holds:
/// [`MOVE_PAUSE`] on the timer of the daemon's sources, in a runtime of its own on the thread that
/// moves, so that the store itself never waits ([`waited`]).
pub fn pause() -> Pause {
    Pause::new(|_| waited(MOVE_PAUSE))
}

/// Waits `wait` on the timer of the daemon's sources, in a runtime of its own. The timer is made
/// inside the runtime, which it needs: the command line runs in none, and a timer made outside one
/// panics. A runtime that cannot be made waits for nothing, and the tries stay bounded.
fn waited(wait: Duration) {
    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
    {
        runtime.block_on(async { Deadline::after(wait).await });
    }
}

/// Runs `hive db` with the words after `db`.
pub fn run(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    if words == ["accept"] {
        return accept::run(home, streams);
    }
    let (output, errors) = (&mut *streams.output, &mut *streams.errors);
    // A backup into a file of the name `--help` is what nobody asks for.
    if words.iter().any(|word| HELP.contains(word)) {
        let _ = output.write_all(USAGE.as_bytes());
        return ExitCode::SUCCESS;
    }
    let file = home.join(FILE);
    match words {
        ["check"] => {
            let start = next_start(home, runs(home));
            let found = backup::check(&file, Depth::Full);
            let said = of_a_check(start, found, || accept::of_home(home));
            let _ = output.write_all(said.text.as_bytes());
            for why in &said.why {
                let _ = writeln!(errors, "hive db check: {why}");
            }
            if said.is_whole {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        ["backup", into] if into.starts_with('-') => {
            let _ = writeln!(
                errors,
                "hive db backup: {into} begins as a word of a command does, and none of this one is called so. For a file of that name, write ./{into}"
            );
            ExitCode::from(2)
        }
        ["backup", into] => match backed_up(&file, Path::new(into), &pause()) {
            Ok(copy) => {
                let _ = writeln!(
                    output,
                    "{}: schema {}, {} bytes, the log without the bodies under blobs/",
                    into, copy.schema, copy.bytes
                );
                let _ = writeln!(output, "{}", takes_back());
                let _ = errors.write_all(lost(copy.unread, copy.lacks).as_bytes());
                ExitCode::SUCCESS
            }
            Err(error) => {
                let _ = writeln!(errors, "hive db backup: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

/// What a person does to put a backup back into the home, a step each, in their order. Everything that names a backup as the way back
/// gives these, and no other ones: SQLite takes the journal that a daemon which was killed leaves beside the damaged database for
/// that of whatever file has its name, so a backup beside it would be damaged as well.
pub const STEPS_BACK: [&str; 4] = [
    "stop the daemon with hive daemon stop",
    "move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them",
    "copy the backup into the home under the name hive.db",
    "run hive daemon start",
];

/// The same as the end of a sentence, without its full stop.
pub fn steps_back() -> String {
    let [stop, moves, copies, starts] = STEPS_BACK;
    format!("{stop}, {moves}, {copies}, and {starts}")
}

/// The same as a whole sentence.
pub fn takes_back() -> String {
    format!("To take a backup back, {}", steps_back())
}

/// What `hive db backup` says beside its output of a copy in which so many rows of the log do not read, and which
/// lacks so many events that the database gives: the older backup is the one to keep then. Nothing where each reads.
/// A search by a change may find a row where the read of the whole log passes it, so the start over a damaged copy may
/// count more of both.
fn lost(rows: usize, lacks: usize) -> String {
    if lacks > 0 {
        let events = if lacks == 1 { "event" } else { "events" };
        let unread = match rows {
            0 => String::new(),
            1 => ", and at least 1 of its rows does not read".to_owned(),
            rows => format!(", and at least {rows} of its rows do not read"),
        };
        return format!(
            "hive db backup: this copy is not whole. It lacks at least {lacks} {events} that the database gives{unread}. Keep the database, and the backup that you made before\n"
        );
    }
    let (rows, what) = match rows {
        0 => return String::new(),
        1 => ("1 row of the log does".to_owned(), "it"),
        rows => (format!("{rows} rows of the log do"), "them"),
    };
    format!(
        "hive db backup: at least {rows} not read, in the copy as in the database (`hive db check` names {what}). Keep the backup that you made before: it may hold {what} whole\n"
    )
}

/// What `hive db check` prints of what it found: the version of the schema and the counts on one
/// line, how many rows of the log do not read where any does not, and then each problem on a line of
/// its own.
fn said(found: &Integrity) -> String {
    let counts = found.counts;
    let mut text = format!(
        "schema {}: {} events held, {} of a later build, {} replaced, {} kept out, {} differing, {} refused, {} contested\n",
        found.schema,
        counts.held,
        counts.unread,
        counts.replaced,
        counts.kept_out,
        counts.differing,
        counts.refused,
        counts.contested
    );
    if found.problems.is_empty() {
        text.push_str("nothing is wrong\n");
    }
    let unchecked = found.damaged.iter();
    let unchecked = unchecked.filter(|row| row.why == NotRead::NoCheck).count();
    let changed = (found.damaged.iter())
        .filter(|row| row.why.reads() && row.why != NotRead::NoCheck)
        .count();
    match found.damaged.len() - unchecked - changed {
        0 => {}
        1 => text.push_str(
            "1 row of the log does not read: it stays as it is, and Hive gives what is still known of it\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log do not read: they stay as they are, and Hive gives what is still known of each\n"
        )),
    }
    match unchecked {
        0 => {}
        1 => text.push_str(
            "1 row of the log lost its check: Hive gives it as the event that it holds\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log lost their checks: Hive gives each as the event that it holds\n"
        )),
    }
    match changed {
        0 => {}
        1 => text.push_str(
            "1 row of the log changed after it came: Hive gives it as the event that its text is\n",
        ),
        rows => text.push_str(&format!(
            "{rows} rows of the log changed after they came: Hive gives each as the event that its text is\n"
        )),
    }
    for problem in &found.problems {
        text.push_str("wrong: ");
        text.push_str(problem);
        text.push('\n');
    }
    text
}

/// What the next start of the daemon does with the database of a home. `hive db check`, `hive db accept` and `hive doctor` ask
/// this one place ([`next_start`]), and it asks the look of the start itself, so none of them says another thing than the start does.
#[derive(Debug)]
pub enum NextStart {
    /// It takes this one as it is. What the quick check finds of it all the same is an index that has another number of entries
    /// than the log has events, and nothing else: the start holds each index against the log.
    Takes(Integrity),
    /// SQLite finds this one damaged.
    Damaged(Damaged),
}

/// A database that SQLite finds damaged.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Damaged {
    /// What is wrong with it.
    pub problems: Vec<String>,
    /// What the next start does with it.
    pub does: Does,
}

/// What a start does with a damaged database.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Does {
    /// It tries to make a new one of what still reads, and keeps this one. Only the making finds whether the new one is as good.
    MakesAnew,
    /// It goes on with this one where the daemon before it stopped cleanly, and makes no new one, for this reason. So what waits for
    /// the word of the person waits now. The daemon reads its whole log at a start, and ends at a page of it that does not read.
    GoesOn(Why),
    /// It refuses this one and makes no new one, for this reason.
    Refuses(Why),
}

/// Why no new database is made of a damaged one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Why {
    /// The reason, in the words of the start.
    pub reason: String,
    /// Whether it is one of the moment, as a full disk or another program that holds the file, and not one of the file itself. The
    /// next start tries again then, so mending the reason comes before a backup, which lacks every event since it was made.
    pub for_now: bool,
}

/// What the next start of the daemon does with the database of `home`, or why nobody can say it, as where the file is no store or
/// a newer Hive wrote it. Where a daemon `runs` over it, the next start is the one after that daemon stopped cleanly.
pub fn next_start(home: &Path, runs: bool) -> Result<NextStart, StoreError> {
    let file = home.join(FILE);
    let (problems, does) = match sqlite::next_start(&file, runs) {
        sqlite::NextStart::Takes => {
            return backup::check(&file, Depth::Quick).map(NextStart::Takes);
        }
        sqlite::NextStart::MakesAnew(problems) => (problems, Does::MakesAnew),
        sqlite::NextStart::GoesOn(Left {
            problems,
            why: reason,
            for_now,
        }) => (problems, Does::GoesOn(Why { reason, for_now })),
        // No damage is the reason then.
        sqlite::NextStart::Refuses { problems, why, .. } if problems.is_empty() => {
            return Err(StoreError::new(why));
        }
        sqlite::NextStart::Refuses {
            problems,
            why: reason,
            for_now,
        } => (problems, Does::Refuses(Why { reason, for_now })),
    };
    Ok(NextStart::Damaged(Damaged { problems, does }))
}

/// Whether a daemon runs over the database of `home`: one that answers, whatever it says.
pub fn runs(home: &Path) -> bool {
    Client::find(home).is_ok_and(|client| {
        let client = client.waits_no_more();
        client.ask("GET", accept::LIST, b"", WAIT).is_ok()
    })
}

impl Damaged {
    /// What the next start does with it, and why it makes no new one.
    pub fn says(&self) -> String {
        let damaged = "SQLite finds this database damaged";
        let none = |why: &Why| format!("{damaged}, and no new one is made of it: {}", why.reason);
        const AGAIN: &str =
            "The next start of the daemon tries again. Where the reason still stands then,";
        match &self.does {
            Does::MakesAnew => format!(
                "{damaged}, so the next start of the daemon tries to make a new one of what still reads, and keeps this one beside it"
            ),
            Does::GoesOn(why) if why.for_now => format!(
                "{}. {AGAIN} a start after a clean stop goes on with this database as it is, and ends where it needs a page that does not read",
                none(why)
            ),
            Does::GoesOn(why) => format!(
                "{}. A start after a clean stop goes on with it as it is, and ends where it needs a page that does not read",
                none(why)
            ),
            Does::Refuses(why) if why.for_now => format!(
                "{}. {AGAIN} that start refuses this database and leaves it as it is",
                none(why)
            ),
            Does::Refuses(why) => format!(
                "{}. The next start of the daemon refuses it and leaves it as it is",
                none(why)
            ),
        }
    }

    /// Whether no new one is made of it for a reason of the moment ([`Why::for_now`]).
    pub fn is_for_now(&self) -> bool {
        matches!(&self.does, Does::GoesOn(why) | Does::Refuses(why) if why.for_now)
    }

    /// What the person does.
    pub fn advice(&self) -> String {
        self.parts().join(". ")
    }

    /// The same, a paragraph for each part: where a start tries to make a new one, that start stands first, and what comes where it
    /// makes none stands apart. The last one says how a backup is taken back ([`takes_back`]).
    pub fn parts(&self) -> Vec<String> {
        let parts: &[&str] = match self.does {
            Does::GoesOn(Why { for_now: true, .. }) | Does::Refuses(Why { for_now: true, .. }) => {
                &[
                    "do what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it",
                ]
            }
            Does::MakesAnew => &[
                "run hive daemon restart, since a daemon that runs goes on writing into the damaged database until then. After it hive db accept shows each lost event that waits for your word",
                "That start may make none, and says why. Where the reason is one of the moment, as a full disk or a program that holds the file, do what it names and run hive daemon restart once more. Else a backup from before the damage is the way back",
            ],
            Does::GoesOn(_) => &[
                "take a backup from before the damage back, which is the way to a whole database. While the daemon runs without one, hive db accept shows what waits for your word",
            ],
            Does::Refuses(_) => &[
                "do what the reason names before hive daemon start. Where it names nothing to do, a backup from before the damage is the way back",
            ],
        };
        let parts = parts.iter().map(|part| (*part).to_owned());
        parts.chain([takes_back()]).collect()
    }
}

/// The words with a capital at their beginning.
pub fn capital(words: &str) -> String {
    let mut words = words.to_owned();
    if let Some(letter) = words.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    words
}

/// What `hive db check` says.
struct Checked {
    /// What it prints.
    text: String,
    /// Why a part of it came to no answer.
    why: Vec<String>,
    /// Whether all of it came to an answer and nothing is wrong.
    is_whole: bool,
}

/// What `hive db check` prints of what the next `start` does and of what its check `found`, by the list that the daemon gives, and
/// what it says of either that did not come to an answer. What SQLite says of a damaged file stands among the problems, also
/// where the check of the whole passes over it, as the last change of a table that the row of the store does not name.
fn of_a_check(
    start: Result<NextStart, StoreError>,
    found: Result<Integrity, StoreError>,
    list: impl FnOnce() -> Option<UnknownEvents>,
) -> Checked {
    let mut why = Vec::new();
    let start = start.map_err(|error| why.push(backup::cause(&error))).ok();
    let found = found.map_err(|error| why.push(backup::cause(&error))).ok();
    why.dedup();
    let problems = match &start {
        Some(NextStart::Damaged(damaged)) => &damaged.problems[..],
        _ => &[],
    };
    let mut all = found.clone();
    if let Some(all) = &mut all {
        let more = problems.iter().filter(|one| !all.problems.contains(one));
        let more: Vec<String> = more.cloned().collect();
        all.problems.extend(more);
    }
    let mut text = String::new();
    let mut is_whole = why.is_empty();
    match &all {
        Some(all) => {
            is_whole &= all.problems.is_empty();
            text.push_str(&said(all));
        }
        None => text.extend((problems.iter()).map(|problem| format!("wrong: {problem}\n"))),
    }
    if let Some(NextStart::Damaged(damaged)) = &start {
        let advice = capital(&damaged.parts().join(".\n"));
        text.push_str(&format!("{}. {advice}\n", damaged.says()));
    }
    match (&start, &all) {
        (Some(NextStart::Takes(quick)), Some(all)) => {
            let indexes = !quick.problems.is_empty();
            text.push_str(&next(all, Some(indexes), list().as_ref()));
        }
        // What waits for the word of the person waits now.
        (Some(NextStart::Damaged(damaged)), Some(all))
            if matches!(damaged.does, Does::GoesOn(_)) =>
        {
            text.push_str(&next(all, None, list().as_ref()));
        }
        _ => {}
    }
    Checked {
        text,
        why,
        is_whole,
    }
}

/// What the person does about the lost events of the log, and which want nothing of them, by the `list` of the daemon that runs in
/// the home: each on a line of its own, or nothing where no event is lost. Where no daemon gave that list, it says how the
/// person comes to it, if something was `found` to be wrong. `indexes` says whether the next start finds an index that has another
/// number of entries than the log has events, and is nothing where the words before these said already that no start changes the
/// damage. Of a damaged database of which the next start tries to make a new one nothing of this is said: what waits is known after it.
fn next(found: &Integrity, indexes: Option<bool>, list: Option<&UnknownEvents>) -> String {
    let lost = |events: u64| match events {
        1 => "1 lost event".to_owned(),
        events => format!("{events} lost events"),
    };
    let number = |of: usize| u64::try_from(of).unwrap_or(u64::MAX);
    let Some(list) = list else {
        return match found.problems.is_empty() {
            true => String::new(),
            false => "no daemon of this home says what of this waits for your word: once it runs, hive db accept shows that\n".to_owned(),
        };
    };
    let hidden = list.hidden.get();
    let nameless = list.unlisted.get().saturating_sub(hidden);
    let accepted = list.accepted.get();
    // Those of the rows that do not read for which nothing waits, and those that the daemon did not count yet.
    let named: BTreeSet<u64> = list.rows.iter().map(|row| row.change.get()).collect();
    let others =
        (found.damaged.iter()).filter(|row| !row.why.reads() && !named.contains(&row.change.get()));
    let (work, others): (Vec<_>, Vec<_>) =
        others.partition(|row| row.stated.kind.as_ref().is_some_and(is_of_the_work));
    let unmet = number(others.len()).saturating_sub(accepted.saturating_add(nameless));

    let mut text = String::new();
    let differ = match list.indexes.len() {
        0 => None,
        1 => Some("1 index of the store".to_owned()),
        many => Some(format!("{many} indexes of the store")),
    };
    let events = (!list.rows.is_empty()).then(|| lost(number(list.rows.len())));
    let waits: Vec<String> = events.into_iter().chain(differ).collect();
    if !waits.is_empty() {
        let (wait, each) = match list.rows.len() + list.indexes.len() {
            1 => ("waits", "it"),
            _ => ("wait", "them"),
        };
        text.push_str(&format!(
            "{} {wait} for your word: run hive db accept, which shows {each} and asks\n",
            waits.join(" and ")
        ));
    }
    if nameless > 0 {
        text.push_str(&format!(
            "hive db accept cannot name {}, so nobody can accept {}: Hive goes on asking until a backup from before the damage is back, and hive db accept says how that is done\n",
            lost(nameless),
            if nameless == 1 { "it" } else { "them" }
        ));
    }
    if hidden > 0 {
        text.push_str(&format!(
            "a damaged index hides {}, and nothing of that is lost: hive db accept says what mends the index\n",
            if hidden == 1 { "1 event".to_owned() } else { format!("{hidden} events") }
        ));
    }
    if accepted > 0 {
        text.push_str(&format!(
            "you accepted {}, so nothing waits for {} any more\n",
            lost(accepted),
            if accepted == 1 { "it" } else { "them" }
        ));
    }
    match work.len() {
        0 => {}
        1 => {
            text.push_str("1 of these rows told only what an agent did, so nothing waits for it\n")
        }
        rows => text.push_str(&format!(
            "{rows} of these rows told only what an agent did, so nothing waits for them\n"
        )),
    }
    if unmet > 0 {
        text.push_str(&format!(
            "the daemon has not met {unmet} of these rows since it started: hive daemon restart has it look at each row once more\n"
        ));
    }
    // The list does not say of an index whether the person accepted it or whether the daemon did not meet its damage yet.
    if let Some(indexes) = indexes
        && list.held.get() == 0
        && found.problems.len() > found.damaged.len()
    {
        let more = if text.is_empty() { "" } else { " else" };
        text.push_str(&match indexes {
            true => format!(
                "nothing{more} of this waits for your word. Run hive daemon restart: the start holds each index against the log, and makes it anew where nothing is lost with that, or asks for your word\n"
            ),
            false => format!(
                "nothing{more} of this waits for your word, and no start changes it: the daemon goes on with the database as it is. A backup from before the damage is the way back to a whole one, and what came after the backup is not in it. {}\n",
                takes_back()
            ),
        });
    }
    text
}

/// Copies the database of `file` into `<into>.part` and moves the copy onto `into`, a name that is
/// not there, with `pause` between the tries of the move ([`moving::moved`]). On Linux and macOS
/// the folder is synced after the move, so the name lasts through a lost power supply.
fn backed_up(file: &Path, into: &Path, pause: &Pause) -> Result<Backup, String> {
    if taken(into) {
        return Err(format!(
            "{} is there already, and a backup replaces no file",
            into.display()
        ));
    }
    let part = part_of(into);
    let copy = backup::backup(file, &part).map_err(|error| error.to_string())?;
    moved(&part, into, pause).map_err(|error| {
        format!(
            "the copy is whole in {}, and it was not moved onto {}: {error}",
            part.display(),
            into.display()
        )
    })?;
    Ok(copy)
}

/// The name beside a file under which its copy is written before it is moved onto the file's.
fn part_of(into: &Path) -> PathBuf {
    let mut part = into.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

/// Whether a name is taken by any entry, a link that leads nowhere among them.
fn taken(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Moves the copy onto its name, a name that is not there, and syncs the folder of the name.
fn moved(part: &Path, into: &Path, pause: &Pause) -> io::Result<()> {
    moving::moved(part, into, Onto::Free, pause).and_then(|_| synced(into))
}

/// Puts the name of a file on the disk: on Linux and macOS a sync of its folder. Windows gives the
/// standard library no handle of a folder to sync, and its file system logs the rename.
fn synced(file: &Path) -> io::Result<()> {
    if cfg!(unix) {
        let folder = match file.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod damaged;

#[cfg(test)]
mod tests {
    use core::num::{NonZeroU64, NonZeroUsize};
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::Stated;
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Counts, Position, Reader, Scope, Store, StoreError, StoreId, Writer,
    };
    use hive_store::log::writer::Log;
    use hive_store::sqlite::backup::Integrity;
    use hive_store::sqlite::damaged::{DamagedRow, NotRead};
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::{FILE, LOCK, SqliteStore, schema};
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;

    use hive_store::sqlite::moving::Pause;

    use hive_api::contract::unknown_events::UnknownEvents;
    use serde_json::value::RawValue;

    use super::{
        Damaged, Does, NextStart, Streams, Why, lost, moved, next, of_a_check, part_of, run, said,
        waited,
    };

    /// How long a test waits for what the writer thread sends, by the timeout of a channel: far
    /// past what it takes.
    const WAIT: Duration = Duration::from_secs(60);

    /// What `hive db` gave: its exit code, its output and its errors.
    struct Said {
        code: ExitCode,
        output: String,
        errors: String,
    }

    /// Runs `hive db` in a home with the words after `db`.
    fn db(home: &Path, words: &[&str]) -> Said {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(
            home,
            words,
            &mut Streams {
                input: &mut std::io::empty(),
                output: &mut output,
                errors: &mut errors,
            },
        );
        Said {
            code,
            output: String::from_utf8(output).expect("the output is UTF-8"),
            errors: String::from_utf8(errors).expect("the errors are UTF-8"),
        }
    }

    /// Opens the store of a home, makes it where it is missing, and gives it.
    fn store_of(home: &Path) -> SqliteStore {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9))
            .expect("a seeded source never fails");
        SqliteStore::open(
            home,
            made,
            &Roots::default(),
            hive_store::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.display()))
        .store
    }

    /// The texts of the sample run `ep-7`, twelve hours of content production.
    fn ep7() -> Vec<String> {
        Sample::Ep7.read().expect("the kit holds ep-7").texts
    }

    /// The id of a store, every event that it holds by position with its text, and its counts.
    fn everything(store: &SqliteStore) -> (StoreId, Vec<(Position, String)>, Counts) {
        let reader = store.reader();
        let mut events = Vec::new();
        let mut after = None;
        loop {
            let page = reader
                .read(
                    &Scope::All,
                    after.as_ref(),
                    NonZeroUsize::new(512).expect("not 0"),
                )
                .expect("the store reads");
            events.extend(
                page.entries
                    .iter()
                    .filter_map(|entry| entry.event())
                    .map(|stored| (stored.position, stored.text.get().to_owned())),
            );
            after = page.until;
            if !page.more {
                break;
            }
        }
        let counts = reader.counts().expect("the store counts");
        (Writer::store(store), events, counts)
    }

    /// The bytes of a file.
    fn bytes(file: &Path) -> Vec<u8> {
        std::fs::read(file).unwrap_or_else(|error| panic!("{} reads: {error}", file.display()))
    }

    /// Every name under a folder, a folder's with a `/` at its end, each with the bytes of its file,
    /// or none for a folder and for a file that `unread` names.
    fn folder_of(home: &Path, unread: &[&str]) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![home.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let entries = std::fs::read_dir(&folder)
                .unwrap_or_else(|error| panic!("{} reads: {error}", folder.display()));
            for entry in entries {
                let path = entry.expect("an entry of the folder reads").path();
                let name = path
                    .strip_prefix(home)
                    .expect("an entry is under the home")
                    .to_string_lossy()
                    .replace('\\', "/");
                if path.is_dir() {
                    found.insert(format!("{name}/"), Vec::new());
                    folders.push(path);
                } else if unread.contains(&name.as_str()) {
                    found.insert(name, Vec::new());
                } else {
                    found.insert(name, bytes(&path));
                }
            }
        }
        found
    }

    /// The names that are in one of two folders and not in the other, or whose bytes differ.
    fn differing<'a>(
        before: &'a BTreeMap<String, Vec<u8>>,
        after: &'a BTreeMap<String, Vec<u8>>,
    ) -> Vec<&'a str> {
        let mut names: Vec<&str> = before
            .keys()
            .chain(after.keys())
            .filter(|name| before.get(*name) != after.get(*name))
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Runs `hive db check` in a home, holds that it says nothing is wrong, and gives the folder
    /// of the home before the check and after it, without the bytes of the files that `unread`
    /// names.
    fn checked(
        home: &Path,
        unread: &[&str],
    ) -> (BTreeMap<String, Vec<u8>>, BTreeMap<String, Vec<u8>>) {
        let before = folder_of(home, unread);
        let said = db(home, &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(
            said.output.ends_with("nothing is wrong\n"),
            "{}",
            said.output
        );
        (before, folder_of(home, unread))
    }

    /// Copies the store of a home that a writer holds open into another folder: the index, the
    /// journal and the file, in that order, so that each copy is of a moment no earlier than the
    /// one before it. Once the writer closes, the copy is what a writer leaves that stops without
    /// a close: the file, and beside it a journal that holds what the file does not.
    fn left_by_a_writer(home: &Path, into: &Path) {
        for name in [
            format!("{FILE}-shm"),
            format!("{FILE}-wal"),
            FILE.to_owned(),
        ] {
            let file = into.join(&name);
            std::fs::write(&file, bytes(&home.join(&name)))
                .unwrap_or_else(|error| panic!("{} is written: {error}", file.display()));
        }
    }

    /// `hive db check` leaves the folder of the store as it found it, whether a writer holds the
    /// store open or not, and where one stopped without a close: the same names, and each file
    /// with the same bytes. Of a store that no writer holds open, it removes the journal and the
    /// index of it that SQLite made for the check. Of a store that a writer holds open, it leaves
    /// the writer's journal and index, and every file keeps its bytes. Of a store that a writer
    /// left with its journal, it leaves that journal, which a connection that may write would copy
    /// into the file and remove as it closed, and the file keeps its bytes. The bytes of two files
    /// are not read there: the index, which is memory that SQLite shares between the connections
    /// of the store and in which every reader marks its read, and the file of the writer's lock,
    /// which Windows does not let another handle read while the writer holds it.
    #[test]
    fn db_check_leaves_the_folder_of_the_store_as_it_found_it() {
        let home = Home::new("db-check-leaves").expect("a home of the kit");
        let left = Home::new("db-check-left").expect("a home of the kit");
        let texts = ep7();
        let mut store = store_of(home.folder());
        store
            .append(texts[..512].to_vec())
            .expect("a batch of ep-7 is appended");
        store.close().expect("the store closes");
        let (journal, index) = (format!("{FILE}-wal"), format!("{FILE}-shm"));

        let (before, after) = checked(home.folder(), &[]);
        assert!(
            !before.contains_key(&journal) && !before.contains_key(&index),
            "a store that is closed has no journal and no index: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check of a store that is closed changes these names"
        );

        let mut store = store_of(home.folder());
        store
            .append(texts[512..1024].to_vec())
            .expect("a batch of ep-7 is appended");
        let (before, after) = checked(home.folder(), &[&index, LOCK]);
        assert!(
            before.contains_key(&journal) && before.contains_key(&index),
            "a store that a writer holds open has its journal and its index: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check beside a writer changes these names"
        );
        left_by_a_writer(home.folder(), left.folder());
        store.close().expect("the store closes");

        let (before, after) = checked(left.folder(), &[&index]);
        assert!(
            before.get(&journal).is_some_and(|bytes| !bytes.is_empty()),
            "a writer that stopped without a close left its journal: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check of a store that a writer left with its journal changes these names"
        );
    }

    /// On Linux and macOS, where the file of the store is a symbolic link, SQLite keeps the
    /// journal beside the file that the link leads to, and `hive db check` leaves that journal and
    /// that file as it found them: a connection that may write would copy the journal into the
    /// file and remove it as it closed. The folder of the link keeps its one name.
    #[cfg(unix)]
    #[test]
    fn db_check_through_a_link_leaves_the_journal_beside_its_file() {
        let home = Home::new("db-check-link").expect("a home of the kit");
        let kept = Home::new("db-check-link-kept").expect("a home of the kit");
        let written = Home::new("db-check-link-written").expect("a home of the kit");
        let mut store = store_of(written.folder());
        store
            .append(ep7()[..512].to_vec())
            .expect("a batch of ep-7 is appended");
        left_by_a_writer(written.folder(), kept.folder());
        store.close().expect("the store closes");
        std::os::unix::fs::symlink(kept.folder().join(FILE), home.folder().join(FILE))
            .expect("the link is made");
        let (journal, index) = (format!("{FILE}-wal"), format!("{FILE}-shm"));

        let before = folder_of(kept.folder(), &[&index]);
        let (linked, after_linked) = checked(home.folder(), &[]);
        let after = folder_of(kept.folder(), &[&index]);
        assert!(
            before.get(&journal).is_some_and(|bytes| !bytes.is_empty()),
            "the file that the link leads to has a journal beside it: {:?}",
            before.keys()
        );
        assert_eq!(
            differing(&before, &after),
            Vec::<&str>::new(),
            "a check through a link changes these names beside the file it leads to"
        );
        assert_eq!(
            differing(&linked, &after_linked),
            Vec::<&str>::new(),
            "a check through a link changes these names beside the link"
        );
    }

    /// A backup refuses a name that a file holds, and leaves that file as it was, and it refuses
    /// the name beside it that a backup which died left, and leaves that as it was too. The move
    /// refuses a file that came after the copy, and keeps the copy.
    #[test]
    fn a_backup_replaces_no_file() {
        let home = Home::new("db-replaces").expect("a home of the kit");
        store_of(home.folder()).close().expect("the store closes");
        let into = home.folder().join("a backup");
        std::fs::write(&into, b"a file of the person").expect("a file is written");
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::FAILURE, "{}", said.errors);
        assert!(
            said.errors.contains(&*into.to_string_lossy())
                && said.errors.contains("replaces no file"),
            "the refusal names the file and why: {}",
            said.errors
        );
        assert_eq!(bytes(&into), b"a file of the person");
        assert!(!part_of(&into).exists(), "a refused backup writes no copy");

        let other = home.folder().join("another backup");
        let left = part_of(&other);
        std::fs::write(&left, b"half of a copy").expect("a file is written");
        let said = db(home.folder(), &["backup", &other.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::FAILURE, "{}", said.errors);
        assert!(
            said.errors.contains(&*left.to_string_lossy()),
            "the refusal names what a backup that died left: {}",
            said.errors
        );
        assert_eq!(bytes(&left), b"half of a copy");
        assert!(!other.exists(), "a refused backup makes no file");

        let came = home
            .folder()
            .join("a name that a file takes during the copy");
        let part = part_of(&came);
        std::fs::write(&part, b"a copy").expect("a file is written");
        std::fs::write(&came, b"a file that came meanwhile").expect("a file is written");
        let moved = moved(&part, &came, &Pause::none());
        assert!(
            moved
                .as_ref()
                .is_err_and(|error| error.kind() == std::io::ErrorKind::AlreadyExists),
            "the move onto a name that a file took gives {moved:?}"
        );
        assert_eq!(bytes(&came), b"a file that came meanwhile");
        assert_eq!(bytes(&part), b"a copy");
    }

    /// The pause of `hive db backup` between two tries of a move makes its timer in its own
    /// runtime: the command line runs in none, and a timer made outside one panics.
    #[test]
    fn the_pause_between_two_tries_waits_outside_any_runtime() {
        waited(Duration::ZERO);
    }

    /// A copy that another program holds open is moved at the second try, after a pause on the
    /// timer of `hive db` outside any runtime, in which the other program lets it go. On Windows the
    /// first try is refused and the pause runs once. Linux and macOS move an open file at the first
    /// try, and the pause does not run.
    #[test]
    fn a_copy_held_open_is_moved_at_the_second_try() {
        let home = Home::new("db-move-held").expect("a home of the kit");
        let into = home.folder().join("a backup");
        let part = part_of(&into);
        std::fs::write(&part, b"a copy").expect("a file is written");
        let holder = Mutex::new(Some(held(&part)));
        let pauses = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&pauses);
        let pause = Pause::new(move |_| {
            waited(Duration::ZERO);
            drop(holder.lock().unwrap_or_else(PoisonError::into_inner).take());
            counted.fetch_add(1, Ordering::SeqCst);
        });
        moved(&part, &into, &pause).expect("the copy is moved once it is let go");
        assert_eq!(bytes(&into), b"a copy");
        assert!(!part.exists(), "the copy left its name beside the backup");
        assert_eq!(
            pauses.load(Ordering::SeqCst),
            u32::from(cfg!(windows)),
            "a pause between the first try and the second on Windows, and none elsewhere"
        );
    }

    /// A file opened for reading, which on Windows another program may read and neither write,
    /// move nor remove, as a scanner holds a new file.
    fn held(file: &Path) -> std::fs::File {
        let mut open = std::fs::OpenOptions::new();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            /// `FILE_SHARE_READ`: others may read the file, and neither write, move nor remove it.
            const SHARE_READ: u32 = 1;
            open.share_mode(SHARE_READ);
        }
        open.open(file)
            .unwrap_or_else(|error| panic!("{} opens: {error}", file.display()))
    }

    /// `hive db check` of a new store says its schema and its counts, and that nothing is wrong. Of
    /// a home without a store, and of a file of another program, it says what it found instead,
    /// and ends with 1.
    #[test]
    fn db_check_of_a_store_says_its_schema_and_its_counts() {
        let home = Home::new("db-check-new").expect("a home of the kit");
        let said = db(home.folder(), &["check"]);
        assert_eq!(said.code, ExitCode::FAILURE);
        assert!(
            said.errors.contains("there is no database"),
            "{}",
            said.errors
        );
        store_of(home.folder()).close().expect("the store closes");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        assert_eq!(
            said.output,
            format!(
                "schema {}: 0 events held, 0 of a later build, 0 replaced, 0 kept out, 0 differing, 0 refused, 0 contested\nnothing is wrong\n",
                schema::known()
            )
        );

        let other = Home::new("db-check-other").expect("a home of the kit");
        std::fs::write(other.folder().join(FILE), b"a file of another program")
            .expect("a file is written");
        let said = db(other.folder(), &["check"]);
        assert_eq!(said.code, ExitCode::FAILURE);
        assert!(said.errors.contains("holds no database"), "{}", said.errors);
    }

    /// The words that `hive db` does not know give its usage, and the code 2.
    #[test]
    fn db_without_its_words_says_its_usage() {
        let home = Home::new("db-usage").expect("a home of the kit");
        for words in [
            &[][..],
            &["backup"],
            &["check", "more"],
            &["restore", "a file"],
        ] {
            let said = db(home.folder(), words);
            assert_eq!(said.code, ExitCode::from(2), "{words:?}");
            assert_eq!(said.errors, super::USAGE, "{words:?}");
        }
    }

    /// A word that asks for the help shows the usage, wherever it stands, and no command runs: no backup is
    /// made into a file of its name.
    #[test]
    fn a_backup_says_how_much_of_it_does_not_read_and_what_it_lacks() {
        assert_eq!(lost(0, 0), "");
        assert_eq!(
            lost(1, 0),
            "hive db backup: at least 1 row of the log does not read, in the copy as in the database (`hive db check` names it). Keep the backup that you made before: it may hold it whole\n"
        );
        assert!(lost(2, 0).contains("at least 2 rows of the log do not read"));
        assert_eq!(
            lost(3, 2),
            "hive db backup: this copy is not whole. It lacks at least 2 events that the database gives, and at least 3 of its rows do not read. Keep the database, and the backup that you made before\n"
        );
        assert_eq!(
            lost(0, 1),
            "hive db backup: this copy is not whole. It lacks at least 1 event that the database gives. Keep the database, and the backup that you made before\n"
        );
        assert!(lost(1, 1).contains(", and at least 1 of its rows does not read. "));
    }

    #[test]
    fn a_word_of_help_shows_the_usage_and_makes_no_backup() {
        let home = Home::new("db-help").expect("a home of the kit");
        for help in ["--help", "-h"] {
            for words in [
                &[help][..],
                &["check", help],
                &["backup", help],
                &["backup", "a file", help],
            ] {
                // No store is there: a command that ran would say so.
                let said = db(home.folder(), words);
                assert_eq!(said.code, ExitCode::SUCCESS, "{words:?}");
                assert_eq!(said.output, super::USAGE, "{words:?}");
                assert_eq!(said.errors, "", "{words:?}");
            }
        }
    }

    /// A name of a file that begins as a word of a command is no file, and the refusal says how to name
    /// one so.
    #[test]
    fn a_backup_into_a_name_that_begins_with_a_dash_is_refused() {
        let home = Home::new("db-dash").expect("a home of the kit");
        store_of(home.folder()).close().expect("the store closes");
        for name in ["-copy", "--into", "-"] {
            let said = db(home.folder(), &["backup", name]);
            assert_eq!(said.code, ExitCode::from(2), "{name}");
            assert_eq!(said.output, "", "{name}");
            assert!(
                said.errors.contains(&format!("write ./{name}\n")),
                "{}",
                said.errors
            );
            assert!(!Path::new(name).exists(), "{name}");
        }
    }

    /// A backup of a store that holds `ep-7` opens as that store: the same id, every event at its
    /// position with its text byte for byte, and the same counts. The output names the copy, the
    /// version of its schema and its size.
    #[test]
    fn a_backup_opens_with_the_events_and_the_counts_of_its_store() {
        let home = Home::new("db-backup").expect("a home of the kit");
        let mut store = store_of(home.folder());
        for batch in ep7().chunks(512) {
            store
                .append(batch.to_vec())
                .expect("a batch of ep-7 is appended");
        }
        let before = everything(&store);
        assert!(
            before.1.len() > 10_000,
            "ep-7 holds {} events",
            before.1.len()
        );
        let other = Home::new("db-backup-copy").expect("a home of the kit");
        let into = other.folder().join(FILE);
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        assert_eq!(said.code, ExitCode::SUCCESS, "{}", said.errors);
        let size = std::fs::metadata(&into).expect("the copy is there").len();
        assert_eq!(
            said.output,
            format!(
                "{}: schema {}, {size} bytes, the log without the bodies under blobs/\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n",
                into.to_string_lossy(),
                schema::known()
            )
        );
        assert!(!part_of(&into).exists(), "the copy is moved, not copied");
        store.close().expect("the store closes");
        let copy = store_of(other.folder());
        assert!(everything(&copy) == before, "the copy is not the store");
        copy.close().expect("the copy closes");
    }

    /// A backup taken while the writer thread holds a group open, with a batch written in it,
    /// holds the store as it stood before that group, and the group commits after it all the
    /// same: the backup takes no lock of the writer, and waits on none.
    #[test]
    fn a_backup_beside_a_writer_is_one_state_of_the_store() {
        let home = Home::new("db-beside").expect("a home of the kit");
        let mut store = store_of(home.folder());
        let texts = ep7();
        let (first, rest) = texts.split_at(texts.len() / 2);
        store
            .append(first.to_vec())
            .expect("the first half of ep-7 is appended");
        let before = everything(&store);
        let (log, running) = Log::start(store, NonZeroUsize::new(4).expect("not 0"))
            .expect("the writer thread starts");
        let (written, inside) = channel();
        let (release, released) = channel::<()>();
        let (answer, answered) = channel();
        let rest = rest.to_vec();
        log.run(
            move |store: &mut SqliteStore| {
                let appended = store.append(rest)?;
                let _ = written.send(());
                // The group stays open until the backup is done, or the wait ends.
                let _ = released.recv_timeout(WAIT);
                Ok(appended.len())
            },
            move |appended| {
                let _ = answer.send(appended.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        inside
            .recv_timeout(WAIT)
            .expect("the job wrote its batch in its group within the wait");
        let copy = Home::new("db-beside-copy").expect("a home of the kit");
        let into = copy.folder().join(FILE);
        let said = db(home.folder(), &["backup", &into.to_string_lossy()]);
        let _ = release.send(());
        assert_eq!(said.code, ExitCode::SUCCESS, "{}", said.errors);
        let appended = answered
            .recv_timeout(WAIT)
            .expect("the job was answered within the wait")
            .expect("the second half of ep-7 is appended");
        assert_eq!(appended, rest_len(&texts));
        let store = running
            .stop()
            .expect("the writer thread gives the store back");
        let after = everything(&store);
        store.close().expect("the store closes");
        assert!(
            after.1.len() > before.1.len(),
            "the group after the backup committed"
        );
        let copied = store_of(copy.folder());
        assert!(
            everything(&copied) == before,
            "the copy is not the store before the group that was open"
        );
        copied.close().expect("the copy closes");
    }

    /// The number of texts in the second half of a list, which the test beside a writer appends.
    fn rest_len(texts: &[String]) -> usize {
        texts.len() - texts.len() / 2
    }

    /// A damaged row of the change `change` that said so much of its kind.
    fn row(change: u64, kind: &str) -> DamagedRow {
        let text =
            serde_json::json!({ "id": "01b8dcb4-2238-7a58-92da-b52002710287", "kind": kind });
        let text = RawValue::from_string(text.to_string()).expect("a text");
        DamagedRow {
            change: NonZeroU64::new(change).expect("a change"),
            why: NotRead::NoJson,
            stated: Stated::of(&text).expect("an envelope"),
        }
    }

    /// A list of the daemon.
    fn list(
        held: u64,
        accepted: u64,
        unlisted: u64,
        hidden: u64,
        rows: &[u64],
        indexes: u64,
    ) -> UnknownEvents {
        let rows: Vec<_> = (rows.iter())
            .map(|change| serde_json::json!({ "change": change, "why": "its text is no JSON" }))
            .collect();
        let indexes: Vec<_> = (0..indexes)
            .map(|_| serde_json::json!({ "index": "kinds", "why": "it does not agree" }))
            .collect();
        let list = serde_json::json!({
            "held": held, "accepted": accepted, "unlisted": unlisted, "hidden": hidden,
            "rows": rows, "indexes": indexes,
        });
        serde_json::from_value(list).expect("a list")
    }

    /// What a check found in which these rows do not read and nothing else is wrong.
    fn found(rows: Vec<DamagedRow>) -> Integrity {
        Integrity {
            schema: 8,
            counts: Counts::default(),
            problems: rows.iter().map(|row| row.change.to_string()).collect(),
            damaged: rows,
        }
    }

    /// The same, where one more thing is wrong.
    fn and_more(rows: Vec<DamagedRow>) -> Integrity {
        let mut found = found(rows);
        found.problems.push("one more".to_owned());
        found
    }

    /// The whole of what stands behind the check by the list of the daemon: what waits and the command for it, what no
    /// command names and the backup for that, what wants nothing, and what is wrong beside the rows once nothing waits. Where
    /// nothing is lost, or no daemon runs over a file in which nothing is wrong, nothing stands there.
    #[test]
    fn db_check_says_what_the_person_does_next() {
        let one = || found(vec![row(7, "budget.set")]);
        const START: &str = "of this waits for your word. Run hive daemon restart: the start holds each index against the log, and makes it anew where nothing is lost with that, or asks for your word\n";
        const NONE: &str = "of this waits for your word, and no start changes it: the daemon goes on with the database as it is. A backup from before the damage is the way back to a whole one, and what came after the backup is not in it. To take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        const ACCEPTED: &str = "you accepted 1 lost event, so nothing waits for it any more\n";
        for (found, indexes, list, says) in [
            (found(vec![]), false, None, String::new()),
            (
                found(vec![]),
                false,
                Some(list(0, 0, 0, 0, &[], 0)),
                String::new(),
            ),
            (
                one(),
                false,
                None,
                "no daemon of this home says what of this waits for your word: once it runs, hive db accept shows that\n".to_owned(),
            ),
            (
                one(),
                false,
                Some(list(1, 0, 0, 0, &[7], 0)),
                "1 lost event waits for your word: run hive db accept, which shows it and asks\n".to_owned(),
            ),
            (one(), false, Some(list(0, 1, 0, 0, &[], 0)), ACCEPTED.to_owned()),
            (
                one(),
                false,
                Some(list(0, 0, 0, 0, &[], 0)),
                "the daemon has not met 1 of these rows since it started: hive daemon restart has it look at each row once more\n".to_owned(),
            ),
            (
                found(vec![]),
                false,
                Some(list(1, 0, 1, 0, &[], 0)),
                "hive db accept cannot name 1 lost event, so nobody can accept it: Hive goes on asking until a backup from before the damage is back, and hive db accept says how that is done\n".to_owned(),
            ),
            (
                and_more(vec![]),
                true,
                Some(list(1, 0, 0, 0, &[], 1)),
                "1 index of the store waits for your word: run hive db accept, which shows it and asks\n".to_owned(),
            ),
            (
                and_more(vec![]),
                true,
                Some(list(1, 0, 1, 1, &[], 0)),
                "a damaged index hides 1 event, and nothing of that is lost: hive db accept says what mends the index\n".to_owned(),
            ),
            (
                and_more(vec![]),
                true,
                Some(list(0, 0, 0, 0, &[], 0)),
                format!("nothing {START}"),
            ),
            // What no start looks at, as a changed letter in a text that reads.
            (
                and_more(vec![]),
                false,
                Some(list(0, 0, 0, 0, &[], 0)),
                format!("nothing {NONE}"),
            ),
            (
                and_more(vec![row(7, "budget.set")]),
                true,
                Some(list(0, 1, 0, 0, &[], 0)),
                format!("{ACCEPTED}nothing else {START}"),
            ),
            // Every part at once: of the five rows two wait, one was accepted, and two told what an agent did.
            (
                found(vec![
                    row(3, "tool.called"),
                    row(5, "tool.finished"),
                    row(7, "budget.set"),
                    row(8, "needs_you.answered"),
                    row(9, "session.ended"),
                ]),
                true,
                Some(list(10, 1, 5, 3, &[7, 8], 2)),
                format!("2 lost events and 2 indexes of the store wait for your word: run hive db accept, which shows them and asks\nhive db accept cannot name 2 lost events, so nobody can accept them: Hive goes on asking until a backup from before the damage is back, and hive db accept says how that is done\na damaged index hides 3 events, and nothing of that is lost: hive db accept says what mends the index\n{ACCEPTED}2 of these rows told only what an agent did, so nothing waits for them\n"),
            ),
        ] {
            assert_eq!(next(&found, Some(indexes), list.as_ref()), says);
        }
    }

    /// Of a database that SQLite finds damaged the check says which of the three the next start does and what the person does, and
    /// where no new one is made for a reason of the moment, that the next start tries again. It says what the daemon lists only where
    /// the start goes on with that database: before a try, and where the start refuses it, the daemon is not asked. What SQLite finds
    /// stands among what is wrong, also where the check of the whole passes over it or did not run, and what came to no answer is an
    /// error.
    #[test]
    fn db_check_says_what_the_next_start_does_with_a_damaged_database() {
        let lines = || vec!["a page is lost".to_owned()];
        let damaged =
            |problems: Vec<String>, does: Does| NextStart::Damaged(Damaged { problems, does });
        let anew = || damaged(lines(), Does::MakesAnew);
        let why = |for_now| Why {
            reason: "it lacks a row".to_owned(),
            for_now,
        };
        let none = || -> Option<UnknownEvents> { panic!("the daemon is asked") };
        const ANEW: &str = "SQLite finds this database damaged, so the next start of the daemon tries to make a new one of what still reads, and keeps this one beside it. Run hive daemon restart, since a daemon that runs goes on writing into the damaged database until then. After it hive db accept shows each lost event that waits for your word.\nThat start may make none, and says why. Where the reason is one of the moment, as a full disk or a program that holds the file, do what it names and run hive daemon restart once more. Else a backup from before the damage is the way back.\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        const GOES_ON: &str = "SQLite finds this database damaged, and no new one is made of it: it lacks a row. A start after a clean stop goes on with it as it is, and ends where it needs a page that does not read. Take a backup from before the damage back, which is the way to a whole database. While the daemon runs without one, hive db accept shows what waits for your word.\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        const REFUSES: &str = "SQLite finds this database damaged, and no new one is made of it: it lacks a row. The next start of the daemon refuses it and leaves it as it is. Do what the reason names before hive daemon start. Where it names nothing to do, a backup from before the damage is the way back.\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        // A reason of the moment: the next start tries again, and that comes before a backup.
        const GOES_ON_FOR_NOW: &str = "SQLite finds this database damaged, and no new one is made of it: it lacks a row. The next start of the daemon tries again. Where the reason still stands then, a start after a clean stop goes on with this database as it is, and ends where it needs a page that does not read. Do what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it.\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        const REFUSES_FOR_NOW: &str = "SQLite finds this database damaged, and no new one is made of it: it lacks a row. The next start of the daemon tries again. Where the reason still stands then, that start refuses this database and leaves it as it is. Do what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it.\nTo take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start\n";
        for (start, whole, text) in [
            (anew(), and_more(vec![]), ANEW),
            (anew(), found(vec![]), ANEW),
            (anew(), found(vec![row(7, "budget.set")]), ANEW),
            (
                damaged(lines(), Does::Refuses(why(false))),
                found(vec![]),
                REFUSES,
            ),
            (
                damaged(lines(), Does::Refuses(why(true))),
                found(vec![]),
                REFUSES_FOR_NOW,
            ),
        ] {
            let mut all = whole.clone();
            all.problems.extend(lines());
            let first = said(&all);
            let checked = of_a_check(Ok(start), Ok(whole), none);
            assert_eq!(checked.text, format!("{first}{text}"));
            assert!(first.ends_with("\nwrong: a page is lost\n"), "{first}");
            assert!(checked.why.is_empty() && !checked.is_whole);
        }
        // What both name stands there once.
        let mut whole = found(vec![]);
        whole.problems = lines();
        let both = of_a_check(Ok(anew()), Ok(whole), none);
        assert_eq!(both.text.matches("a page is lost").count(), 1);

        // What waits for the word stands behind a start that goes on, and where nothing waits, no start is named that helps.
        const WAITS: &str =
            "1 lost event waits for your word: run hive db accept, which shows it and asks\n";
        for (rows, held, waits, for_now, text) in [
            (&[7][..], 1, WAITS, false, GOES_ON),
            (&[], 0, "", false, GOES_ON),
            (&[7], 1, WAITS, true, GOES_ON_FOR_NOW),
            (&[], 0, "", true, GOES_ON_FOR_NOW),
        ] {
            let start = damaged(lines(), Does::GoesOn(why(for_now)));
            let list = || Some(list(held, 0, 0, 0, rows, 0));
            let goes_on = of_a_check(Ok(start), Ok(found(vec![])), list);
            let mut all = found(vec![]);
            all.problems = lines();
            assert_eq!(goes_on.text, format!("{}{text}{waits}", said(&all)));
            assert!(goes_on.why.is_empty() && !goes_on.is_whole);
        }

        // One of the two came to no answer.
        let error = || StoreError::new("no answer");
        let half = of_a_check(Ok(anew()), Err(error()), none);
        assert_eq!(half.text, format!("wrong: a page is lost\n{ANEW}"));
        assert!(half.why.len() == 1 && !half.is_whole, "{:?}", half.why);
        let half = of_a_check(Err(error()), Ok(found(vec![])), none);
        assert_eq!(half.text, said(&found(vec![])));
        assert!(half.why.len() == 1 && !half.is_whole, "{:?}", half.why);
        let neither = of_a_check(Err(error()), Err(error()), none);
        assert_eq!((neither.text.as_str(), neither.why.len()), ("", 1));
        assert!(!neither.is_whole);

        // The start takes the database as it is. Only what the quick check finds then is an index, for which a start helps.
        for (quick, helps) in [(and_more(vec![]), true), (found(vec![]), false)] {
            let nothing = || Some(list(0, 0, 0, 0, &[], 0));
            let start = NextStart::Takes(quick);
            let taken = of_a_check(Ok(start), Ok(and_more(vec![])), nothing);
            let next = next(&and_more(vec![]), Some(helps), nothing().as_ref());
            assert_eq!(taken.text, format!("{}{next}", said(&and_more(vec![]))));
            assert_eq!(taken.text.contains("hive daemon restart"), helps);
            assert!(taken.why.is_empty() && !taken.is_whole);
        }

        // Nothing is wrong.
        let start = NextStart::Takes(found(vec![]));
        let whole = of_a_check(Ok(start), Ok(found(vec![])), || None);
        assert!(whole.is_whole && whole.why.is_empty(), "{}", whole.text);
        assert_eq!(whole.text, said(&found(vec![])));
    }

    /// `hive db check` names what is wrong and ends with 1: the check of a change whose event's
    /// text changed in the file, as a disk or another program would change it; and what SQLite
    /// finds in a page of the file that is gone, where the rules that read that page are said to
    /// be unread and the check still ends with what it found.
    #[test]
    fn db_check_names_what_is_wrong() {
        let home = Home::new("db-wrong").expect("a home of the kit");
        let mut store = store_of(home.folder());
        let texts: Vec<String> = ep7().into_iter().take(64).collect();
        store.append(texts.clone()).expect("the texts are appended");
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::SUCCESS,
            "{}{}",
            said.output,
            said.errors
        );
        let first: serde_json::Value = serde_json::from_str(&texts[0]).expect("a text is JSON");
        let id = first["id"].as_str().expect("an event has an id");

        // A digit of the id of the first event, in every place of the file that holds the start of
        // its text, is changed into another: the text keeps its length and stays JSON.
        let mut changed = bytes(&file);
        let start = &texts[0].as_bytes()[..48];
        let digit = start
            .iter()
            .position(|byte| (b'0'..=b'8').contains(byte))
            .expect("the start of a text holds a digit");
        let places: Vec<usize> = changed
            .windows(start.len())
            .enumerate()
            .filter(|(_, window)| *window == start)
            .map(|(at, _)| at)
            .collect();
        assert!(
            !places.is_empty(),
            "the text of the first event is in the file"
        );
        for at in &places {
            changed[at + digit] += 1;
        }
        std::fs::write(&file, &changed).expect("the file is written");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::FAILURE,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(
            said.output.ends_with(&format!(
                "1 row of the log does not read: it stays as it is, and Hive gives what is still known of it\nwrong: the row of the change 1, {id}, does not read: its text is an event of another id\nno daemon of this home says what of this waits for your word: once it runs, hive db accept shows that\n"
            )) && said.output.matches("wrong: ").count() == 1,
            "{}",
            said.output
        );

        // The page that holds that text is gone: every byte of it is 0.
        let size = match u16::from_be_bytes([changed[16], changed[17]]) {
            1 => 65_536,
            size => usize::from(size),
        };
        let page = places[0] / size * size;
        changed[page..page + size].fill(0);
        std::fs::write(&file, &changed).expect("the file is written");
        let said = db(home.folder(), &["check"]);
        assert_eq!(
            said.code,
            ExitCode::FAILURE,
            "{}{}",
            said.output,
            said.errors
        );
        assert!(said.errors.is_empty(), "{}", said.errors);
        let wrong: Vec<&str> = said
            .output
            .lines()
            .filter_map(|line| line.strip_prefix("wrong: "))
            .collect();
        assert!(
            wrong.len() >= 2
                && !wrong[0].starts_with("the rules")
                && wrong.iter().any(|line| line
                    .contains(" of the store cannot be held to the rules of the schema: ")),
            "{}",
            said.output
        );
    }
}
