//! The checks of the home and its store: `home`, `database` and `bodies`.
//!
//! - `home`: the home is a folder; no other user may write it, as block B14's
//!   `crate::daemon::home::others_may_write` judges it, said with its `rights_line` (`fail`); it
//!   lies on a local disk and in no synced folder, as the store's
//!   `hive_store::sqlite::local::judge` judges it with the machine's roots (`fail`, with the
//!   store's message).
//! - `database`: the header of `<home>/hive.db` (`hive_store::sqlite::FILE`) is that of a
//!   database of SQLite whose application id is the store's, and whose schema
//!   (`PRAGMA user_version`) is not above `hive_store::sqlite::schema::known`: a `fail` with the
//!   message of `NotTaken::Newer` where it is. While the log written ahead (`-wal`) holds changes,
//!   the first page of a new database may wait there: the file's header then says the application
//!   id 0 of SQLite, which is no finding, and the quick check, which reads the page from the log,
//!   holds the id. The check then asks what the next start of the daemon does with the database
//!   (`crate::cli::db::next_start`), also where no daemon holds it open, and says it in the words of
//!   `hive db check`. A damaged one is a `fail`, whether that start tries to make a new one of what still reads, goes on with it or
//!   refuses it, with the command for it or the way back to a backup. Where no new one is made for a reason of the moment, as a full
//!   disk, the command comes before the backup, since the next start tries again. An index that the start holds
//!   against the log is a `fail` as well, and so is a database that the check cannot read, which says to run `hive db check`. The check makes and
//!   removes the files of a read and changes nothing on the whole: where the log is beside the
//!   file it reads on a connection that only reads, and the log and its index stay, as the
//!   daemon's; where none is, its connection writes nothing of its own and makes the log and its
//!   index, which SQLite removes at its close (decision T79a; a read that makes no file at all,
//!   SQLite's `immutable=1`, is a later change of block B08, which alone names SQLite). No file
//!   is a `warn` where the daemon has never run, and a `fail` where the record says that setup
//!   started it. The quick check reads no text of the log. So of a database that passes, the daemon of the home says
//!   whether events of the log are lost (`GET /v1/unknown-events`), as it knows them from its start: a `warn` where some wait
//!   for the word of the person, in the words of `hive status`, with the command that takes the word or the backup where
//!   nobody can give one. Those that the person accepted are said in the `pass`. Where no daemon answers, nothing is said of
//!   them, and the check `daemon` says that. As long as a database lies in the home that a start replaced with a new one
//!   (`hive_store::sqlite::anew::kept`), it is a `warn` that says when that was, how many events are known to be lost, where the old one
//!   lies and that the person may delete it. One that is still the database itself, as after a start that stopped before the new one
//!   had its place, is a `warn` that says to restart the daemon and to delete nothing before it.
//! - `bodies`: the folder of the bodies (`hive_store::blobs::FOLDER`) lists, and each entry in it,
//!   to the depth that the store writes, gives its metadata and each file opens to be read. A
//!   folder that does not list is a `fail`: the store's sweep of the bodies is owed for ever then,
//!   and the store stays marked as not stopped cleanly (block B08's note on ticket #22). An entry
//!   that does not read is a `fail` that names it. The count of the files and their size are said
//!   in a `pass`. No folder is a `pass`: phase 1 stores no body.
//!
//! `database` and `bodies` skip where `home` failed.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use hive_api::contract::unknown_events::UnknownEvents;
use hive_store::blobs;
use hive_store::contract::StoreError;
use hive_store::sqlite::anew::{self, Kept};
use hive_store::sqlite::backup::{self, Depth, Integrity};
use hive_store::sqlite::local;
use hive_store::sqlite::schema::{self, NotTaken};

use super::{Given, daemon, earlier, needs};
use crate::cli::db::{Damaged, Does, NextStart, next_start, runs, steps_back};
use crate::daemon::home::{others_may_write, rights_line};
use crate::daemon::placing::lost::Waits;
use crate::doctor::report::{Check, Findings, Id, State};
use crate::enforce::launch;
use crate::setup::past::size;
use crate::setup::shell::{Shell, quoted_for};

/// The depth below the folder of the bodies that the store writes: `sha256/<two digits>/<file>`.
pub const BODIES_DEPTH: usize = 3;

/// The most problems of the database that the finding names; `hive db check` names them all.
pub const PROBLEMS_SAID: usize = 3;

/// The size of the database from which on the checks that go through the store are announced: a read of so much takes
/// some seconds, and one of several gigabytes half a minute or longer.
pub const SLOW_FROM: u64 = 256 * 1024 * 1024;

/// Why the check `id` takes longer than some seconds, where the database of the home holds `least` bytes or more: the
/// quick check reads the whole of it, and the folder of the bodies grows with it. `None` for every other check, and
/// where the home failed, which these two skip then.
pub fn slow(given: &Given<'_>, done: &[Check], id: Id, least: u64) -> Option<String> {
    if !matches!(id, Id::Database | Id::Bodies)
        || earlier(done, Id::Home).is_some_and(|home| home.state == State::Fail)
    {
        return None;
    }
    let file = given.home.join(hive_store::sqlite::FILE);
    let bytes = fs::metadata(file).ok()?.len();
    (bytes >= least).then(|| match id {
        Id::Database => format!(
            "the quick check reads the whole database of {}, which can take a minute or longer",
            size(bytes)
        ),
        _ => "each body that the home keeps is looked at, which can take a minute or longer"
            .to_owned(),
    })
}

/// The first bytes of a database of SQLite.
pub const MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// The length of the header of a database of SQLite.
pub const HEADER: usize = 100;

/// What the header of a database says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Header {
    /// `PRAGMA user_version`, which the store keeps its schema in: bytes 60 to 63.
    pub schema: u32,
    /// `PRAGMA application_id`: bytes 68 to 71.
    pub application: i32,
    /// Whether the database is in the mode of a write-ahead log: bytes 18 and 19 are 2.
    pub wal: bool,
}

/// The header of a database, from its first [`HEADER`] bytes, or why they are none.
pub fn header(bytes: &[u8]) -> Result<Header, &'static str> {
    if bytes.len() < HEADER || !bytes.starts_with(MAGIC) {
        return Err("it holds no database of SQLite");
    }
    let number = |at: usize| [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    Ok(Header {
        schema: u32::from_be_bytes(number(60)),
        application: i32::from_be_bytes(number(68)),
        wal: bytes[18] == 2 || bytes[19] == 2,
    })
}

/// The file beside the database whose name ends in `ending`, as `-wal`.
fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(file.as_os_str());
    name.push(ending);
    PathBuf::from(name)
}

/// The commands that leave the folder `home`, which the words call `what`, to the user of this
/// process alone on macOS and Linux, whose mode lets others write (`open`) or not. One that does not
/// and that others may write all the same belongs to another user. `None` is a home whose mode does
/// not read.
#[cfg_attr(
    not(unix),
    allow(dead_code, reason = "read by the tests on every system")
)]
fn alone_by_mode(home: &Path, what: &str, open: Option<bool>) -> String {
    let Some(home) = quoted_for(Shell::Posix, home).map(|home| home.word) else {
        return by_hand(what);
    };
    let own = format!("sudo chown \"$(id -un)\" {home}");
    match open {
        Some(true) => format!(
            "run chmod go-w {home}, which leaves {what} to you alone; where that is refused, {what} belongs to another user, and {own} comes first"
        ),
        Some(false) => {
            format!("run {own}, which gives {what} to you: it belongs to another user")
        }
        None => format!("run {own} && chmod 700 {home}, which leaves {what} to you alone"),
    }
}

/// The commands that leave the folder `home`, which the words call `what`, to the user `user`, a
/// SID, alone on Windows. The first takes out what somebody added to the rights of the folder, and
/// the second what its own folder hands down. PowerShell reads them, and the command prompt where
/// the path is plain.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "read by the tests on every system")
)]
fn alone_by_rights(home: &Path, what: &str, user: &str) -> String {
    let Some(home) = quoted_for(Shell::Windows, home) else {
        return by_hand(what);
    };
    let (shell, home) = (home.shell_named(), home.word);
    format!(
        "run icacls {home} /reset and then icacls {home} /inheritance:r /grant:r \"*{user}:(OI)(CI)F\" \"*S-1-5-18:(OI)(CI)F\"{shell}, which leave {what} to you and the system alone; where {what} belongs to another user, an administrator first runs takeown /f {home} in your session"
    )
}

/// What a person does about a folder where no command can be named: its path holds a sign that no
/// line holds safely ([`quoted_for`]), or the user is not known.
fn by_hand(what: &str) -> String {
    format!("make {what} writable by its user alone, by hand")
}

/// What a person does about a home, or another folder that is to be the user's alone, that others may
/// write, or whose rights do not read. The words call it `what`.
#[cfg(unix)]
pub(super) fn alone(home: &Path, what: &str) -> String {
    use std::os::unix::fs::MetadataExt as _;
    let open = fs::metadata(home)
        .ok()
        .map(|metadata| metadata.mode() & 0o022 != 0);
    alone_by_mode(home, what, open)
}

/// What a person does about a home, or another folder that is to be the user's alone, that others may
/// write, or whose rights do not read. The words call it `what`.
#[cfg(windows)]
pub(super) fn alone(home: &Path, what: &str) -> String {
    crate::daemon::home::user_sid()
        .map_or_else(|_| by_hand(what), |user| alone_by_rights(home, what, &user))
}

/// What a person does to have a new database in the place of `file`. The daemon ends first, since it
/// would go on with the file that it holds, and the log and its index go too: SQLite would write a
/// log of another database into the new one.
fn anew(file: &Path) -> String {
    format!(
        "stop the daemon with hive daemon stop, move {} away with the files -wal and -shm beside it, and start the daemon with hive daemon start, which makes a new one",
        file.display()
    )
}

/// The check `home`.
pub fn home(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let home = &given.home;
    match fs::metadata(home) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Check::fail(
                Id::Home,
                format!("the home {} is no folder", home.display()),
                "set HIVE_HOME to the folder of the home, or run hive setup",
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Check::fail(
                Id::Home,
                format!("the home {} is not there", home.display()),
                "run hive setup, or set HIVE_HOME to the home that setup made",
            );
        }
        Err(error) => {
            return Check::fail(
                Id::Home,
                format!("the home {} cannot be read: {error}", home.display()),
                alone(home, "the home"),
            );
        }
    }
    let mut findings = Findings::of(Id::Home);
    findings.pass(format!("the home is {}", home.display()));
    if let Some(why) = &given.record_unread {
        findings.warn(
            format!("{why}. Neither hive setup nor its undo runs until it reads"),
            format!(
                "run hive setup of the newer Hive where one wrote it, or else take {} out and run hive setup, which writes it anew",
                crate::setup::record::file(home).display()
            ),
        );
    }
    rights(home, &mut findings);
    match local::judge(home, &given.machine.roots()) {
        Ok(()) => findings.pass("it lies on a local disk and in no synced folder"),
        Err(not_local) => findings.fail(
            not_local.to_string(),
            "stop the daemon with hive daemon uninstall, move the home to a local folder that no sync client copies, set HIVE_HOME to it for every program of the user, and run hive setup",
        ),
    }
    findings.check()
}

/// Says whether another user may write into `home`, with what mends it, as `hive setup` says it at its end too.
pub fn rights(home: &Path, findings: &mut Findings) {
    match others_may_write(home) {
        Ok(false) => findings.pass("no other user may write it"),
        Ok(true) => findings.fail(
            rights_line(home)
                .map(|line| line.trim_start_matches("hive daemon: ").to_owned())
                .unwrap_or_else(|| format!("others may write into the home {}", home.display())),
            alone(home, "the home"),
        ),
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            findings.pass(format!("its rights are not judged: {error}"));
        }
        Err(error) => findings.warn(
            format!("its rights cannot be read: {error}"),
            alone(home, "the home"),
        ),
    }
}

/// The check `database`.
pub fn database(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) = needs(done, Id::Database, Id::Home) {
        return skip;
    }
    let file = given.home.join(hive_store::sqlite::FILE);
    match fs::symlink_metadata(&file) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let started = given
                .record
                .as_ref()
                .is_some_and(|record| record.logon.is_some());
            return if started {
                Check::fail(
                    Id::Database,
                    format!(
                        "there is no database at {}, though setup started the daemon of the home",
                        file.display()
                    ),
                    "start the daemon again with hive daemon restart, which makes it",
                )
            } else {
                Check::warn(
                    Id::Database,
                    format!(
                        "there is no database yet at {}: the daemon makes it at its first start",
                        file.display()
                    ),
                    "start the daemon with hive daemon start",
                )
            };
        }
        Err(error) => {
            return Check::fail(
                Id::Database,
                format!("the database {} cannot be read: {error}", file.display()),
                "give the file back to its user",
            );
        }
    }
    let mut bytes = Vec::with_capacity(HEADER);
    let read =
        fs::File::open(&file).and_then(|opened| opened.take(HEADER as u64).read_to_end(&mut bytes));
    if let Err(error) = read {
        return Check::fail(
            Id::Database,
            format!("the database {} cannot be read: {error}", file.display()),
            "give the file back to its user",
        );
    }
    let journal_holds = fs::metadata(beside(&file, "-wal")).is_ok_and(|journal| journal.len() > 0);
    let head = match header(&bytes) {
        Ok(head) if head.application == schema::APPLICATION_ID => head,
        // The first page of a new database waits in the log, which the quick check reads.
        Ok(head) if head.application == 0 && journal_holds => head,
        Ok(head) => {
            return Check::fail(
                Id::Database,
                format!(
                    "{} is no store of Hive: its application id is {:#x}",
                    file.display(),
                    head.application
                ),
                anew(&file),
            );
        }
        Err(why) => {
            return Check::fail(
                Id::Database,
                format!("{} is no store of Hive: {why}", file.display()),
                format!(
                    "take back a backup that hive db backup made: {}. What came after the backup is not in it. Or {}",
                    steps_back(),
                    anew(&file)
                ),
            );
        }
    };
    let known = schema::known();
    if head.schema > known {
        return newer(head.schema, known);
    }
    let checked = match next_start(&given.home, runs(&given.home)) {
        Ok(NextStart::Damaged(one)) => damaged(&one, daemon::unknown_events(given).as_ref()),
        Ok(NextStart::Takes(quick)) => taken(&quick, daemon::unknown_events(given).as_ref()),
        Err(error) => unchecked(&error, &file),
    };
    // A home that does not list is the finding of another check.
    with_the_kept(checked, &file, &anew::kept(&given.home).unwrap_or_default())
}

/// The finding of a `damaged` database. Where the next start goes on with it, what waits for the word of
/// the person by the `list` of the daemon waits now, and else it is known after that start.
fn damaged(damaged: &Damaged, list: Option<&UnknownEvents>) -> Check {
    let mut says = format!("{}. {}", damaged.says(), finds(&damaged.problems));
    if let Does::GoesOn(_) = damaged.does
        && let Some(waits) = list.and_then(Waits::of)
    {
        says.push_str(&format!(". {}", waiting(&waits)));
    }
    Check::fail(Id::Database, says, damaged.advice())
}

/// The finding of a database of which nobody can say what the next start does with it, by the `error`. The first page of a new
/// database may wait in the log, so the file itself did not say a newer schema then, and the quick check does.
fn unchecked(error: &StoreError, file: &Path) -> Check {
    let known = schema::known();
    if let Ok(quick) = backup::check(file, Depth::Quick)
        && quick.schema > known
    {
        return newer(quick.schema, known);
    }
    Check::fail(
        Id::Database,
        format!("the database cannot be checked: {}", backup::cause(error)),
        "run hive db check once no other program holds the file. Where it names a damage, it says what to do",
    )
}

/// The finding of a database of a later schema than this build knows.
fn newer(found: u32, known: u32) -> Check {
    Check::fail(
        Id::Database,
        NotTaken::Newer { found, known }.to_string(),
        "run the newer Hive that wrote it, with hive setup from its download",
    )
}

/// What the quick check finds, with the first of its problems.
fn finds(problems: &[String]) -> String {
    let first: Vec<&str> = (problems.iter().take(PROBLEMS_SAID))
        .map(String::as_str)
        .collect();
    let many = match problems.len() {
        1 => "1 problem".to_owned(),
        many => format!("{many} problems"),
    };
    format!(
        "The quick check finds {many} in the database: {}",
        first.join("; ")
    )
}

/// The finding of a database that the next start takes as it is, by what the `quick` check finds of it and by the `list` of the
/// daemon, where that gives one.
///
/// What is wrong with it is an index that does not agree with the log. The daemon makes it anew from the log: at a start where
/// nothing is lost with that, and else after the word of the person.
fn taken(quick: &Integrity, list: Option<&UnknownEvents>) -> Check {
    if quick.problems.is_empty() {
        let says = format!(
            "the database passes the quick check: schema {}, {} events",
            quick.schema, quick.counts.held
        );
        return with_the_lost(says, list);
    }
    let waits = list.and_then(Waits::of);
    // What an index alone hides wants no word.
    let asks = list.is_some_and(|list| list.held.get() > list.hidden.get());
    let says = match &waits {
        Some(waits) => format!("{}. {}", finds(&quick.problems), waiting(waits)),
        None => finds(&quick.problems),
    };
    let advice = match &waits {
        Some(waits) if asks && waits.told().nameless() > 0 => {
            "run hive db accept in a terminal of your own, which shows what is lost, and says which start may still help and how a backup is taken back"
        }
        Some(_) if asks => {
            "run hive db accept in a terminal of your own, which shows what waits and asks for your word. After it Hive makes the index anew from the log, and every event that the log holds stays"
        }
        _ => {
            "run hive daemon restart: the start holds each index against the log, and makes it anew where nothing is lost with that. Where it asks for your word first, run hive db accept"
        }
    };
    Check::fail(Id::Database, says, advice)
}

/// A finding with the databases that lie in the home since a start replaced them, a line for each.
///
/// One that is still the database `file` was not replaced: a start stopped before the new one had its place. Its journal may lie
/// beside the other name and hold the last events alone, and the next start puts it back.
fn with_the_kept(checked: Check, file: &Path, kept: &[Kept]) -> Check {
    let mut all = Findings::of(Id::Database);
    match checked.state {
        State::Fail => all.fail(checked.says, checked.advice.unwrap_or_default()),
        State::Warn => all.warn(checked.says, checked.advice.unwrap_or_default()),
        State::Pass | State::Skip => all.pass(checked.says),
    }
    for one in kept {
        let at = one.at.to_string();
        let (at, lost) = (at.split('.').next().unwrap_or(&at), one.lost);
        // Of a page that did not read nothing may say which events stood on it, nor of the last ones before a stop that was not
        // clean.
        let lost = match lost {
            0 => "no event is known to be lost".to_owned(),
            1 => "1 event is known to be lost".to_owned(),
            many => format!("{many} events are known to be lost"),
        };
        // The events of the last writes may stand in the journal alone, so the two go together.
        let (journal, it) = match one.journal() {
            Some(journal) => (
                format!(", with its journal at {}", journal.display()),
                "both",
            ),
            None => (String::new(), "it"),
        };
        if anew::is_the_same(&one.file, file) {
            all.warn(
                format!(
                    "a start of the daemon stopped before a new database had its place, and the damaged one lies at {} as well{journal}",
                    one.file.display()
                ),
                "run hive daemon restart, which puts these files in order first. Delete none of them before it, since the last events may stand in one of them alone",
            );
            continue;
        }
        all.warn(
            format!(
                "a start of the daemon found the database damaged at {at}Z and made a new one: {lost}, and the old one lies at {}{journal}",
                one.file.display()
            ),
            format!("look at the disk, which may lose more. Hive needs the old database no more, so you may delete {it} once you miss nothing"),
        );
    }
    all.check()
}

/// What waits for the word of the person, in the words of `hive status`.
fn waiting(waits: &Waits) -> String {
    let apart = waits.apart();
    let apart = apart.map(|apart| format!(" {apart}")).unwrap_or_default();
    format!("{}{apart}", launch::lost(waits.told().into()))
}

/// The finding of a database that passes the quick check, as `says` tells it, with what its log lost by the `list` of the
/// daemon, where that gives one.
fn with_the_lost(says: String, list: Option<&UnknownEvents>) -> Check {
    let Some(list) = list else {
        return Check::pass(Id::Database, says);
    };
    let accepted = match list.accepted.get() {
        0 => String::new(),
        1 => ", and 1 lost event, which you accepted".to_owned(),
        many => format!(", and {many} lost events, which you accepted"),
    };
    let says = format!("{says}{accepted}");
    let Some(waits) = Waits::of(list) else {
        return Check::pass(Id::Database, says);
    };
    let told = waits.told();
    let nobody_can = told.indexes() == 0 && told.nameless() == told.events();
    Check::warn(
        Id::Database,
        format!("{says}. {}", waiting(&waits)),
        if nobody_can {
            "take back a backup from before the damage, as hive db accept says"
        } else {
            "run hive db accept in a terminal of your own, which shows what waits and asks for your word"
        },
    )
}

/// What the walk of the folder of the bodies found.
#[derive(Default)]
struct Walked {
    files: u64,
    bytes: u64,
}

/// The check `bodies`.
pub fn bodies(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) = needs(done, Id::Bodies, Id::Home) {
        return skip;
    }
    let folder = given.home.join(blobs::FOLDER);
    match fs::symlink_metadata(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Check::pass(Id::Bodies, "no body is stored");
        }
        Ok(_) | Err(_) => {}
    }
    let mut walked = Walked::default();
    match walk(&folder, BODIES_DEPTH, &mut walked) {
        Ok(()) => Check::pass(
            Id::Bodies,
            format!(
                "the folder of the bodies lists: {} files, {} bytes",
                walked.files, walked.bytes
            ),
        ),
        Err(Unread::Folder(at, error)) if at == folder => Check::fail(
            Id::Bodies,
            format!(
                "the folder of the bodies {} does not list: {error}. The store's sweep of the bodies is owed until it lists, and the store stays marked as not stopped cleanly",
                folder.display()
            ),
            "give the folder back to the user of the home as a folder that the user may read, and start the daemon again",
        ),
        Err(Unread::Folder(at, error) | Unread::Entry(at, error)) => Check::fail(
            Id::Bodies,
            format!(
                "an entry of the bodies does not read: {}: {error}",
                at.display()
            ),
            "give the entry back to the user of the home, and start the daemon again",
        ),
    }
}

/// What of the folder of the bodies does not read.
enum Unread {
    /// A folder that does not list.
    Folder(std::path::PathBuf, io::Error),
    /// An entry whose metadata does not read, or a file that does not open.
    Entry(std::path::PathBuf, io::Error),
}

/// Lists `folder`, and each folder in it to `depth`, and opens each file to read, counting them.
fn walk(folder: &Path, depth: usize, walked: &mut Walked) -> Result<(), Unread> {
    let entries = fs::read_dir(folder).map_err(|error| Unread::Folder(folder.to_owned(), error))?;
    for entry in entries {
        let entry = entry.map_err(|error| Unread::Folder(folder.to_owned(), error))?;
        let path = entry.path();
        let metadata = fs::metadata(&path).map_err(|error| Unread::Entry(path.clone(), error))?;
        if metadata.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, walked)?;
            }
        } else {
            fs::File::open(&path).map_err(|error| Unread::Entry(path.clone(), error))?;
            walked.files += 1;
            walked.bytes += metadata.len();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// A check that goes through the store is announced from a size of the database on, and no other one is.
    #[test]
    fn a_large_database_announces_the_checks_that_read_it() {
        let home = hive_testkit::runner::home::Home::new("doctor-slow").expect("a home");
        let machine = crate::doctor::testing::Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let says = |done: &[Check], id| slow(&given, done, id, 2_000);
        assert_eq!(says(&[], Id::Database), None, "no database is there");
        let file = home.folder().join(hive_store::sqlite::FILE);
        fs::write(&file, vec![0; 1_999]).expect("a small file");
        assert_eq!(says(&[], Id::Database), None, "a small one");
        fs::write(&file, vec![0; 2_000]).expect("a large file");
        let database = says(&[], Id::Database).expect("it is announced");
        assert!(database.contains("2.0 KB"), "{database}");
        assert!(says(&[], Id::Bodies).is_some());
        assert_eq!(says(&[], Id::Spool), None);
        let failed = [Check::fail(Id::Home, "others may write it", "mend it")];
        assert_eq!(says(&failed, Id::Database), None, "it skips");
    }

    use std::path::PathBuf;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::sqlite::SqliteStore;
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::moving::Pause;

    use super::*;
    use crate::cli::db::Why;
    use crate::doctor::report::State;
    use crate::doctor::testing::{Fake, record};

    /// A folder of one test, removed at its end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(word: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("hive-doctor-store-{word}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("the folder of the test");
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_home_that_is_not_there_fails_and_the_store_skips() {
        let folder = Folder::new("gone");
        let machine = Fake::in_folder(&folder.0);
        let given = machine.given(&folder.0.join("gone"));
        let home = home(&given, &[]);
        assert_eq!(home.state, State::Fail, "{home:?}");
        let done = [home];
        assert_eq!(database(&given, &done).state, State::Skip);
        assert_eq!(bodies(&given, &done).state, State::Skip);
    }

    #[test]
    fn a_home_that_others_may_write_is_mended_by_a_command_with_its_own_path() {
        let home = Path::new("/work/user/a home");
        let open = alone_by_mode(home, "the home", Some(true));
        assert!(
            open.starts_with("run chmod go-w \"/work/user/a home\", which"),
            "{open}"
        );
        let own = "sudo chown \"$(id -un)\" \"/work/user/a home\"";
        assert!(open.contains(own), "{open}");
        let other = alone_by_mode(home, "the home", Some(false));
        assert!(
            other.starts_with(&format!("run {own}, which")) && !other.contains("chmod"),
            "a mode that lets nobody else write is not what is wrong: {other}"
        );
        let unread = alone_by_mode(home, "the home", None);
        assert!(
            unread.starts_with(&format!("run {own} && chmod 700 ")),
            "{unread}"
        );
        let rights = alone_by_rights(home, "the home", "S-1-5-21-1-2-3-1001");
        for part in [
            "run icacls \"/work/user/a home\" /reset and then icacls \"/work/user/a home\" /inheritance:r",
            "\"*S-1-5-21-1-2-3-1001:(OI)(CI)F\"",
            "takeown /f \"/work/user/a home\"",
        ] {
            assert!(rights.contains(part), "{part}: {rights}");
        }
        assert!(!rights.contains(" && "), "PowerShell 5 reads no such word");
    }

    #[test]
    fn a_home_in_a_synced_folder_fails_with_the_stores_message() {
        let folder = Folder::new("synced");
        let mut machine = Fake::in_folder(&folder.0);
        let home_folder = folder.0.join("home");
        fs::create_dir_all(&home_folder).expect("the home");
        assert_eq!(home(&machine.given(&home_folder), &[]).state, State::Pass);
        machine.roots = Roots {
            synced: vec![(folder.0.clone(), "a sync client of the test")],
        };
        let synced = home(&machine.given(&home_folder), &[]);
        assert_eq!(synced.state, State::Fail, "{synced:?}");
        assert!(
            synced.says.contains("a sync client of the test"),
            "{synced:?}"
        );
    }

    /// The whole finding of a database that passes, by the list of the daemon: a warning with the number and the command
    /// while an event waits, the backup where nobody can accept it, and half a sentence in the pass once the person did.
    /// Without a list, and where nothing is lost, it says what it always said.
    #[test]
    fn what_the_log_lost_is_said_until_the_person_accepted_it_and_half_a_sentence_after() {
        const PASSES: &str = "the database passes the quick check: schema 8, 402 events";
        let of = |held: u64, accepted: u64, unlisted: u64, hidden: u64| {
            let rows: Vec<_> = (0..held - unlisted)
                .map(|row| serde_json::json!({ "change": row + 1, "why": "its text is no JSON" }))
                .collect();
            let list = serde_json::json!({
                "held": held, "accepted": accepted, "unlisted": unlisted, "hidden": hidden, "rows": rows,
            });
            let list: UnknownEvents = serde_json::from_value(list).expect("a list");
            with_the_lost(PASSES.to_owned(), Some(&list))
        };
        let pass = |says: String| Check::pass(Id::Database, says);
        assert_eq!(
            with_the_lost(PASSES.to_owned(), None),
            pass(PASSES.to_owned())
        );
        assert_eq!(of(0, 0, 0, 0), pass(PASSES.to_owned()));
        let one = pass(format!("{PASSES}, and 1 lost event, which you accepted"));
        assert_eq!(of(0, 1, 0, 0), one);
        let two = pass(format!("{PASSES}, and 2 lost events, which you accepted"));
        assert_eq!(of(0, 2, 0, 0), two);

        const ASKS: &str = "run hive db accept in a terminal of your own, which shows what waits and asks for your word";
        const BACK: &str = "take back a backup from before the damage, as hive db accept says";
        let told = |events: u64, nameless: u64| {
            let events = std::num::NonZeroU64::new(events).expect("a number");
            let told = crate::daemon::placing::lost::Told::new(events, 0);
            launch::lost(told.lacking(nameless).into())
        };
        for (check, says, advice) in [
            (of(3, 0, 0, 0), format!("{PASSES}. {}", told(3, 0)), ASKS),
            (
                of(1, 2, 0, 0),
                format!(
                    "{PASSES}, and 2 lost events, which you accepted. {}",
                    told(1, 0)
                ),
                ASKS,
            ),
            (of(1, 0, 1, 0), format!("{PASSES}. {}", told(1, 1)), BACK),
            (of(3, 0, 1, 0), format!("{PASSES}. {}", told(3, 1)), ASKS),
            (
                of(2, 0, 1, 1),
                format!(
                    "{PASSES}. {} 1 of these is only hidden by a damaged index: nothing of it is lost, and Hive makes that index anew where it can, once the rest is accepted.",
                    told(2, 0)
                ),
                ASKS,
            ),
        ] {
            assert_eq!(check, Check::warn(Id::Database, says, advice));
        }
        // Beside one that nobody can accept an index waits, which the person can.
        let list = serde_json::json!({
            "held": 2, "accepted": 0, "unlisted": 1, "hidden": 0, "rows": [],
            "indexes": [{ "index": "kinds", "why": "it does not agree" }],
        });
        let list: UnknownEvents = serde_json::from_value(list).expect("a list");
        let events = std::num::NonZeroU64::new(2).expect("a number");
        let told = crate::daemon::placing::lost::Told::new(events, 1).lacking(1);
        let says = format!("{PASSES}. {}", launch::lost(told.into()));
        assert_eq!(
            with_the_lost(PASSES.to_owned(), Some(&list)),
            Check::warn(Id::Database, says, ASKS)
        );
    }

    /// The way back from an index that does not agree with the log: the start that makes it anew, or the word where an event waits
    /// beside it, and what else may help where nobody can name one. A backup is named for none of them, and an index that is hidden
    /// alone wants no word.
    #[test]
    fn of_an_index_the_start_is_named_or_the_word_where_something_waits_for_it() {
        let list = |held: u64, unlisted: u64, hidden: u64, indexes: &[&str]| -> UnknownEvents {
            let rows = held - unlisted - u64::try_from(indexes.len()).expect("a number");
            let rows: Vec<_> = (0..rows)
                .map(|row| serde_json::json!({ "change": row + 1, "why": "its text is no JSON" }))
                .collect();
            let indexes: Vec<_> = (indexes.iter())
                .map(|index| serde_json::json!({ "index": index, "why": "it does not agree" }))
                .collect();
            let list = serde_json::json!({
                "held": held, "accepted": 0, "unlisted": unlisted, "hidden": hidden, "rows": rows, "indexes": indexes,
            });
            serde_json::from_value(list).expect("a list")
        };
        let quick = Integrity {
            schema: 8,
            counts: hive_store::contract::Counts::default(),
            problems: vec!["an index lacks one".to_owned()],
            damaged: Vec::new(),
        };
        const FINDS: &str = "The quick check finds 1 problem in the database: an index lacks one";
        const START: &str = "run hive daemon restart: the start holds each index against the log, and makes it anew where nothing is lost with that. Where it asks for your word first, run hive db accept";
        const WORD: &str = "run hive db accept in a terminal of your own, which shows what waits and asks for your word. After it Hive makes the index anew from the log, and every event that the log holds stays";
        const NAMELESS: &str = "run hive db accept in a terminal of your own, which shows what is lost, and says which start may still help and how a backup is taken back";
        for (list, advice) in [
            (None, START),
            (Some(list(0, 0, 0, &[])), START),
            (Some(list(1, 1, 1, &[])), START),
            (Some(list(1, 0, 0, &["kinds"])), WORD),
            (Some(list(2, 0, 0, &["kinds"])), WORD),
            (Some(list(2, 1, 1, &[])), WORD),
            (Some(list(2, 1, 0, &["kinds"])), NAMELESS),
            (Some(list(2, 2, 1, &[])), NAMELESS),
        ] {
            let waits = list.as_ref().and_then(Waits::of);
            let waits = waits.map_or(String::new(), |waits| format!(". {}", waiting(&waits)));
            let check = taken(&quick, list.as_ref());
            let says = format!("{FINDS}{waits}");
            assert_eq!(check, Check::fail(Id::Database, says, advice), "{list:?}");
        }
    }

    /// Each database that a start replaced has a line of its own, for as long as it lies there. It makes a warning of a pass, and
    /// takes nothing from a finding that stands there already.
    #[test]
    fn a_replaced_database_is_named_until_it_is_gone() {
        let kept = |at: &str, lost| Kept {
            at: at.parse().expect("a time"),
            lost,
            file: PathBuf::from(format!("damaged-{lost}")),
        };
        let pass = || Check::pass(Id::Database, "it passes");
        let file = Path::new("no-such-hive.db");
        assert_eq!(with_the_kept(pass(), file, &[]), pass());
        const DELETE: &str = "look at the disk, which may lose more. Hive needs the old database no more, so you may delete it once you miss nothing";
        let line = |at: &str, lost: &str, file: &str| {
            format!(
                "a start of the daemon found the database damaged at {at}Z and made a new one: {lost}, and the old one lies at {file}"
            )
        };
        let first = kept("2026-05-04T03:02:01.000Z", 2);
        let check = with_the_kept(pass(), file, std::slice::from_ref(&first));
        assert_eq!(check.state, State::Warn);
        let two = line(
            "2026-05-04T03:02:01",
            "2 events are known to be lost",
            "damaged-2",
        );
        assert!(check.says.contains(&two), "{check:?}");
        assert_eq!(check.advice.as_deref(), Some(DELETE));

        let failed = Check::fail(Id::Database, "it is hurt", "mend it");
        let more = [
            first,
            kept("2026-05-05T03:02:01.000Z", 1),
            kept("2026-05-06T03:02:01.000Z", 0),
        ];
        let check = with_the_kept(failed, file, &more);
        assert_eq!(check.state, State::Fail);
        for says in [
            "it is hurt",
            &two,
            &line(
                "2026-05-05T03:02:01",
                "1 event is known to be lost",
                "damaged-1",
            ),
            &line(
                "2026-05-06T03:02:01",
                "no event is known to be lost",
                "damaged-0",
            ),
        ] {
            assert!(check.says.contains(says), "{says}: {check:?}");
        }
        let advice = check.advice.expect("an advice");
        assert!(advice.contains("mend it"), "{advice}");

        // An old one that had a journal is one store with it.
        let folder = Folder::new("journal");
        let one = Kept {
            file: folder.0.join("damaged-9"),
            ..kept("2026-05-07T03:02:01.000Z", 9)
        };
        fs::write(&one.file, "").expect("a file");
        let journal = folder.0.join("damaged-9-wal");
        fs::write(&journal, "1").expect("a file");
        let check = with_the_kept(pass(), file, std::slice::from_ref(&one));
        let at = one.file.display();
        let says = format!(
            "the old one lies at {at}, with its journal at {}",
            journal.display()
        );
        assert!(check.says.ends_with(&says), "{check:?}");
        let both = DELETE.replace("delete it", "delete both");
        assert_eq!(check.advice, Some(both));

        // One that is still the database was not replaced, so nobody is told to delete it.
        let file = folder.0.join(hive_store::sqlite::FILE);
        fs::write(&file, "").expect("a file");
        let check = with_the_kept(pass(), &file, std::slice::from_ref(&one));
        assert_eq!(check.state, State::Warn);
        let says = format!(
            "a start of the daemon stopped before a new database had its place, and the damaged one lies at {at} as well, with its journal at {}",
            journal.display()
        );
        assert!(check.says.ends_with(&says), "{check:?}");
        let advice = check.advice.expect("an advice");
        assert!(advice.starts_with("run hive daemon restart, "), "{advice}");
        assert!(!advice.contains("you may delete"), "{advice}");
    }

    /// A file that is no store wants a backup or a new store, and the two are told apart as two sentences.
    #[test]
    fn a_file_that_is_no_store_wants_a_backup_or_a_new_one() {
        let folder = Folder::new("no-store-long");
        let machine = Fake::in_folder(&folder.0);
        let file = folder.0.join(hive_store::sqlite::FILE);
        fs::write(&file, vec![0x5a; 4_096]).expect("a file of another program");
        let check = database(&machine.given(&folder.0), &[]);
        assert_eq!(check.state, State::Fail, "{check:?}");
        let back = format!(
            "take back a backup that hive db backup made: {}. What came after the backup is not in it",
            steps_back()
        );
        assert_eq!(check.advice, Some(format!("{back}. Or {}", anew(&file))));
    }

    /// The first page of a new database may wait in the log, and with it the schema, which the header of the file does not say then.
    /// The look of the start names it, so the person runs the newer Hive. Any other reason why nobody can say what the start does
    /// sends them to `hive db check`, which names the way: another program may hold the file for now, and a backup loses events.
    #[test]
    fn a_newer_schema_that_only_the_start_sees_names_the_newer_hive() {
        let (found, known) = (schema::known() + 1, schema::known());
        let folder = Folder::new("newer");
        let file = stopped(&folder.0);
        let held = StoreError::new("it is held");
        let check = unchecked(&held, &file);
        let mut bytes = fs::read(&file).expect("the database reads");
        bytes[60..64].copy_from_slice(&found.to_be_bytes());
        fs::write(&file, bytes).expect("a newer one");
        assert_eq!(unchecked(&held, &file), newer(found, known));
        assert_eq!(check.state, State::Fail);
        assert_eq!(check.says, "the database cannot be checked: it is held");
        let advice = check.advice.expect("an advice");
        assert_eq!(
            advice,
            "run hive db check once no other program holds the file. Where it names a damage, it says what to do"
        );
    }

    /// What waits for the word of the person is said of a damaged database with which the next start goes on. Before a try to make a
    /// new one and where the start refuses it, it is not. A way back to a backup stands behind each of them, and where the reason is one
    /// of the moment, the start that tries again comes first.
    #[test]
    fn of_a_damaged_database_what_waits_is_said_where_the_start_goes_on_with_it() {
        let list = serde_json::json!({
            "held": 1, "accepted": 0, "unlisted": 0, "hidden": 0, "indexes": [],
            "rows": [{ "change": 7, "why": "its text is no JSON" }],
        });
        let list: UnknownEvents = serde_json::from_value(list).expect("a list");
        let waits = format!(". {}", waiting(&Waits::of(&list).expect("one waits")));
        let why = |for_now| Why {
            reason: "it lacks a row".to_owned(),
            for_now,
        };
        const RESTART: &str = "do what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it. To take a backup back, stop the daemon with hive daemon stop, move hive.db and the files hive.db-wal and hive.db-shm that may lie beside it out of the home and keep them, copy the backup into the home under the name hive.db, and run hive daemon start";
        for (does, waits, tries_again) in [
            (Does::MakesAnew, "", false),
            (Does::GoesOn(why(false)), &waits[..], false),
            (Does::GoesOn(why(true)), &waits[..], true),
            (Does::Refuses(why(false)), "", false),
            (Does::Refuses(why(true)), "", true),
        ] {
            let one = Damaged {
                problems: vec!["a page is lost".to_owned()],
                does,
            };
            let says = format!("{}. {}{waits}", one.says(), finds(&one.problems));
            let back = one.advice();
            assert_eq!(back == RESTART, tries_again, "{back}");
            let again = says.contains(". The next start of the daemon tries again. ");
            assert_eq!(again, tries_again, "{says}");
            let check = damaged(&one, Some(&list));
            assert_eq!(check, Check::fail(Id::Database, says, back));
        }
    }

    #[test]
    fn no_database_warns_and_fails_where_setup_started_the_daemon() {
        let folder = Folder::new("no-database");
        let machine = Fake::in_folder(&folder.0);
        let given = machine.given(&folder.0);
        assert_eq!(database(&given, &[]).state, State::Warn);
        let mut given = machine.given(&folder.0);
        given.record = Some(record(&folder.0.join("hive")));
        assert_eq!(database(&given, &[]).state, State::Fail);
    }

    #[test]
    fn a_file_that_holds_no_database_fails() {
        let folder = Folder::new("no-store");
        let machine = Fake::in_folder(&folder.0);
        fs::write(folder.0.join(hive_store::sqlite::FILE), b"no database").expect("a file");
        let check = database(&machine.given(&folder.0), &[]);
        assert_eq!(check.state, State::Fail, "{check:?}");
    }

    #[test]
    fn the_header_says_the_schema_and_whether_a_log_is_written_ahead() {
        let mut bytes = vec![0_u8; HEADER];
        bytes[..16].copy_from_slice(MAGIC);
        bytes[18] = 2;
        bytes[19] = 2;
        bytes[60..64].copy_from_slice(&7_u32.to_be_bytes());
        bytes[68..72].copy_from_slice(&schema::APPLICATION_ID.to_be_bytes());
        assert_eq!(
            header(&bytes),
            Ok(Header {
                schema: 7,
                application: schema::APPLICATION_ID,
                wal: true,
            })
        );
        assert!(header(&bytes[..HEADER - 1]).is_err(), "a short file");
        bytes[0] = b's';
        assert!(header(&bytes).is_err(), "another file");
    }

    /// The files of the folder, by name.
    fn names(folder: &Path) -> Vec<OsString> {
        let mut names: Vec<OsString> = fs::read_dir(folder)
            .expect("the folder lists")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        names.sort();
        names
    }

    /// A store that a daemon made and closed.
    fn stopped(folder: &Path) -> PathBuf {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(7))
            .expect("a seeded source never fails");
        SqliteStore::open(folder, made, &Roots::default(), Pause::none())
            .expect("a store opens")
            .store
            .close()
            .expect("the store closes");
        folder.join(hive_store::sqlite::FILE)
    }

    #[test]
    fn the_database_of_a_stopped_daemon_is_checked_and_left_as_it_was() {
        let folder = Folder::new("stopped");
        let machine = Fake::in_folder(&folder.0);
        let file = stopped(&folder.0);
        let before = names(&folder.0);
        let bytes_before = fs::read(&file).expect("the database reads");
        let check = database(&machine.given(&folder.0), &[]);
        assert_eq!(check.state, State::Pass, "{check:?}");
        assert!(check.says.contains("passes the quick check"), "{check:?}");
        assert_eq!(names(&folder.0), before, "the check leaves no file");
        assert_eq!(
            fs::read(&file).expect("the database reads"),
            bytes_before,
            "the check changes no byte of the database"
        );
        // Every page after the first, which holds the schema, is overwritten. The row of the store is on one of them, so the start
        // makes no new database and goes on with none, and the doctor says why, in the words of the start.
        let mut bytes = fs::read(&file).expect("the database reads");
        let size = match u16::from_be_bytes([bytes[16], bytes[17]]) {
            1 => 65_536,
            size => usize::from(size),
        };
        assert!(bytes.len() > size, "the store has pages after the first");
        for byte in &mut bytes[size..] {
            *byte = 0x5a;
        }
        fs::write(&file, &bytes).expect("a damaged page");
        let damaged = database(&machine.given(&folder.0), &[]);
        assert_eq!(damaged.state, State::Fail, "{damaged:?}");
        const NONE: &str = "SQLite finds this database damaged, and no new one is made of it: ";
        assert!(damaged.says.starts_with(NONE), "{damaged:?}");
        const REFUSES: &str = ". The next start of the daemon refuses it and leaves it as it is. ";
        assert!(damaged.says.contains(REFUSES), "{damaged:?}");
        let advice = damaged.advice.as_deref().unwrap_or_default();
        assert!(
            advice.starts_with("do what the reason names before hive daemon start. "),
            "{damaged:?}"
        );
        assert!(advice.ends_with(&steps_back()), "{damaged:?}");
        assert_eq!(names(&folder.0), before, "the check leaves no file");
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(8))
            .expect("a seeded source never fails");
        let opened = SqliteStore::open(&folder.0, made, &Roots::default(), Pause::none());
        assert!(opened.is_err(), "the start refuses it");
        assert_eq!(anew::kept(&folder.0).expect("the folder lists"), []);
    }

    #[test]
    fn a_log_without_its_index_does_not_make_another_file_a_store() {
        let folder = Folder::new("log-alone");
        let machine = Fake::in_folder(&folder.0);
        let file = folder.0.join(hive_store::sqlite::FILE);
        let mut bytes = vec![0_u8; 4096];
        bytes[..16].copy_from_slice(MAGIC);
        bytes[16..18].copy_from_slice(&4096_u16.to_be_bytes());
        bytes[18] = 2;
        bytes[19] = 2;
        fs::write(&file, &bytes).expect("a database of no application");
        fs::write(beside(&file, "-wal"), b"no log of SQLite").expect("a log");
        let check = database(&machine.given(&folder.0), &[]);
        assert_eq!(check.state, State::Fail, "{check:?}");
        assert!(!check.says.contains("passes"), "{check:?}");
    }

    #[test]
    fn a_header_of_another_schema_or_application_fails() {
        let folder = Folder::new("header");
        let machine = Fake::in_folder(&folder.0);
        let file = folder.0.join(hive_store::sqlite::FILE);
        let mut bytes = vec![0_u8; 4096];
        bytes[..16].copy_from_slice(MAGIC);
        bytes[18] = 2;
        bytes[19] = 2;
        bytes[68..72].copy_from_slice(&schema::APPLICATION_ID.to_be_bytes());
        bytes[60..64].copy_from_slice(&(schema::known() + 1).to_be_bytes());
        fs::write(&file, &bytes).expect("a newer header");
        let newer = database(&machine.given(&folder.0), &[]);
        assert_eq!(newer.state, State::Fail, "{newer:?}");
        assert!(newer.says.contains("newer Hive"), "{newer:?}");
        bytes[68..72].copy_from_slice(&0_i32.to_be_bytes());
        fs::write(&file, &bytes).expect("another application");
        let other = database(&machine.given(&folder.0), &[]);
        assert!(other.says.contains("application id"), "{other:?}");
    }

    #[test]
    fn a_new_database_whose_first_page_waits_in_the_log_passes() {
        let folder = Folder::new("new");
        let machine = Fake::in_folder(&folder.0);
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(5))
            .expect("a seeded source never fails");
        // Held open, as the daemon holds it: nothing has moved the log into the file yet.
        let held = SqliteStore::open(&folder.0, made, &Roots::default(), Pause::none())
            .expect("a store opens")
            .store;
        let file = folder.0.join(hive_store::sqlite::FILE);
        let bytes = fs::read(&file).expect("the database reads");
        assert_eq!(
            header(&bytes).map(|head| head.application),
            Ok(0),
            "the file's header waits for its first page"
        );
        let check = database(&machine.given(&folder.0), &[]);
        assert_eq!(check.state, State::Pass, "{check:?}");
        assert!(check.says.contains("quick check"), "{check:?}");
        held.close().expect("the store closes");
    }

    #[test]
    fn the_bodies_list_or_say_why_not() {
        let folder = Folder::new("bodies");
        let machine = Fake::in_folder(&folder.0);
        let given = machine.given(&folder.0);
        assert_eq!(bodies(&given, &[]).state, State::Pass, "no folder");
        let leaf = folder.0.join(blobs::FOLDER).join("sha256").join("ab");
        fs::create_dir_all(&leaf).expect("the folders of a body");
        fs::write(leaf.join("cd"), b"a body").expect("a body");
        let listed = bodies(&given, &[]);
        assert_eq!(listed.state, State::Pass, "{listed:?}");
        assert!(listed.says.contains("1 files, 6 bytes"), "{listed:?}");
        fs::remove_dir_all(folder.0.join(blobs::FOLDER)).expect("removed");
        fs::write(folder.0.join(blobs::FOLDER), b"no folder").expect("a file in its place");
        let unlisted = bodies(&given, &[]);
        assert_eq!(unlisted.state, State::Fail, "{unlisted:?}");
        assert!(unlisted.says.contains("owed"), "{unlisted:?}");
    }
}
