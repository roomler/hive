//! The records of the live processes of Claude Code: which session each process of the harness
//! runs, on which node (block B13).
//!
//! Claude Code keeps one record for each process that runs a session, at
//! `<config dir>/sessions/<pid>.json`, where the config dir is the profile of the harness
//! (`CLAUDE_CONFIG_DIR`, or `.claude` in the user's home). A record is an object that names the
//! process (`pid`), the harness's id of its session (`sessionId`), the time at which the system
//! made the process (`procStart`), the system and the machine whose process it is (`pidDomain`),
//! and where they are set the folder that the session works in (`cwd`), the version of the harness
//! (`version`) and when the harness last wrote it (`updatedAt`, in milliseconds of Unix time). It
//! holds other fields, which the reader passes over unread, the kind of the session and what its
//! process does among them, until a change needs them. The records are no documented surface: the
//! reader keeps to the shape below and guesses at nothing else.
//!
//! The reader writes no event. It gives the daemon what its watch of the harnesses needs: the
//! process of each session that runs on this node, so that a session whose process is gone ends
//! `lost` without a hook that names the process.
//!
//! # What it opens
//!
//! It lists the folder `sessions` of a config dir and opens only the files whose name is a process
//! id in decimal digits and `.json` ([`record_name`]): the files of other names beside them, the
//! files `.key` of the harness among them, are never opened, as no code of Hive opens a credential,
//! a key or a token file of a harness.
//!
//! It opens each such file as itself, in one call that follows no link: `O_NOFOLLOW` on Unix,
//! with `O_NONBLOCK` so that it waits for no writer of a FIFO, and `FILE_FLAG_OPEN_REPARSE_POINT`
//! on Windows. It then asks the system of the handle that it opened, and reads it only where it is
//! a file of its own no larger than [`RECORD_MOST`]. So a link, a folder, a FIFO or a device in the
//! place of a record is never read and never waited on, even where it took the place of a record
//! between the listing and the open: it is counted in [`Read::unread`].
//!
//! The folder `sessions` itself is followed where it is a link, as the config dir is: a profile
//! may keep its folders elsewhere. What the folder holds is opened by the rules above, so a link of
//! the folder opens no file of another name either. A folder that is not there holds no record.
//!
//! # The node
//!
//! A folder of records may be shared between nodes, as a profile on a network share or one that a
//! sync copies, and it then holds the records of the processes of each. `pidDomain` names the
//! system and the machine whose process a record names, `<system>:<machine>`, the system as
//! Node.js names it (`win32`, `linux`, `darwin`). A Windows machine and its WSL are two nodes of
//! one name.
//!
//! The reader takes the names of this machine and gives only the records of this node: those whose
//! domain names this system ([`SYSTEM`]) and one of those names, without case ([`Record::here`]).
//! A record of another node is counted in [`Read::elsewhere`] and judged no further: its id says
//! nothing of the processes of this node, and its fields are in the forms of its own system. With
//! no names it gives no record.
//!
//! Which sessions the records of other nodes name is said apart ([`elsewhere`]), for whoever must not start a second
//! process on one. Such a session is open there, or its process was killed there and left its record behind: nobody
//! here can tell the two apart. A record that names no session may be of any, so the answer names it by its file, which
//! the person can look at and take away.
//!
//! Two systems can have one name, as two distributions of Linux under one Windows or two containers. A record of the
//! other one is then taken for one of this node. And on Linux and macOS no record of this node is judged (The
//! process, below). So the answer names these too, each with the id of its process ([`Elsewhere::unjudged`]): whoever
//! asks whether a session is free has to look at that process, and may not take the session for free by `sessions`
//! alone.
//!
//! # The shape
//!
//! A record reads where it is an object in which `pidDomain` is text of a system and a machine that
//! names this node, `pid` a whole number that names a process, not 0, and the one that the name of
//! its file names, `sessionId` text that is an id, `procStart` text of decimal digits in the form
//! known for its system (The process, below), and each of `cwd` and `version` text and `updatedAt`
//! a whole number where it is set (a field that is missing or `null` is not set). A record of this
//! node of another shape is a shape that no tested release wrote: it is skipped and counted under
//! the version that it names, or under none ([`Read::skipped`]), never guessed at, as the importer
//! of transcripts counts a line of an unknown shape.
//!
//! # The process
//!
//! A process id is used again once its process ends, and a record outlives a process that the
//! system killed. So a record names its process by its id and the time at which the system made
//! it together ([`Record::same_process`]). The form of `procStart` is the one of the system that
//! the record names, which is this system, since the records of another are passed over first. On
//! Windows it is that time as the system keeps it, the 100 ns ticks since 1601 that
//! `GetProcessTimes` gives, written in decimal: the process of the id that runs now wrote the
//! record where the system made it at that very tick, and a process that the system made at
//! another tick took the id of the process that wrote it, which is gone. On Linux and macOS no
//! recording of the records says the form of `procStart`, so it proves nothing there: every record
//! of this node is skipped and counted as a shape not known for its system ([`PROC_START_KNOWN`]),
//! and the daemon leaves its session to the other ends that it has.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read as _};
use std::path::Path;

use hive_core::id::ExternalId;
use serde_json::{Map, Value};

/// The folder of the records in a config dir.
pub const FOLDER: &str = "sessions";

/// The longest record that the reader reads, in bytes.
pub const RECORD_MOST: u64 = 64 * 1024;

/// The version under which a record that names none is counted.
pub const NO_VERSION: &str = "none";

/// Whether the form of `procStart` is known for the records of this system (the module doc, The
/// process): on Windows alone.
pub const PROC_START_KNOWN: bool = cfg!(windows);

/// This system as `pidDomain` names it, after Node.js.
pub const SYSTEM: &str = if cfg!(windows) {
    "win32"
} else if cfg!(target_os = "macos") {
    "darwin"
} else {
    "linux"
};

/// One record of a live process of the harness on this node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    /// `pid`: the id of the process on this node.
    pub pid: u32,
    /// `sessionId`: the harness's id of the session that the process runs.
    pub session: ExternalId,
    /// `procStart`: the time at which the system made the process, in the system's own unit.
    pub proc_start: u64,
    /// `pidDomain`: the system and the machine whose process it is, `<system>:<machine>`.
    pub domain: String,
    /// `cwd`: the folder that the session works in, where it is set.
    pub folder: Option<String>,
    /// `version`: the version of the harness, where it is set.
    pub version: Option<String>,
    /// `updatedAt`, where it is set: when the harness last wrote it, in milliseconds of Unix time.
    pub updated_ms: Option<i64>,
}

impl Record {
    /// Whether two records name one process: the same id, made at the same time.
    pub fn same_process(&self, other: &Self) -> bool {
        self.pid == other.pid && self.proc_start == other.proc_start
    }

    /// Whether the process that the system made at `made`, in its own unit, under the id of the
    /// record, is the one that the record names (the module doc, The process).
    pub fn made_at(&self, made: u64) -> bool {
        self.proc_start == made
    }

    /// Whether its process is one of this system and of the machine that one of `names` names, the
    /// names compared without their case (the module doc, The node). The reader gives no record
    /// of which this does not hold.
    pub fn here(&self, names: &[String]) -> bool {
        of_this_node(&self.domain, names)
    }
}

/// What the reader found in the records of a config dir.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Read {
    /// The records of this node that read, in the order of their process ids.
    pub records: Vec<Record>,
    /// The records of this node of a shape that no tested release wrote, or whose `procStart` is
    /// of no form known for their system, counted by the version that each names, or
    /// [`NO_VERSION`].
    pub skipped: BTreeMap<String, u64>,
    /// The records of another node, passed over unjudged (the module doc, The node).
    pub elsewhere: u64,
    /// The records that could not be read: not opened, no file of their own, as a link, a folder
    /// or a FIFO, or too long.
    pub unread: u64,
}

impl Read {
    /// The record of the session of this id of the harness, the one written last where two name
    /// it.
    pub fn of(&self, session: &ExternalId) -> Option<&Record> {
        self.records
            .iter()
            .filter(|record| &record.session == session)
            .max_by_key(|record| record.updated_ms)
    }

    /// Counts a record that the reader passed over.
    fn pass(&mut self, passed: Passed) {
        let count = match passed {
            Passed::Elsewhere => &mut self.elsewhere,
            Passed::Shape(version) => self
                .skipped
                .entry(version.unwrap_or_else(|| NO_VERSION.to_owned()))
                .or_default(),
        };
        *count = count.saturating_add(1);
    }
}

/// Why the reader passed over a record that it read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Passed {
    /// It names a process of another node (the module doc, The node).
    Elsewhere,
    /// It is a record of this node of a shape that no tested release wrote, or whose `procStart`
    /// is of no form known for its system: the version that it names, or none.
    Shape(Option<String>),
}

/// The profile whose folder of transcripts is `projects`: its parent, where its name is
/// `projects`. Setup puts the folder of the projects of each profile that it sets up on the list of
/// the folders that the daemon imports, so the profiles whose records the daemon reads are those
/// of that list. A folder of another name, as one that `hive import transcripts` named, names no
/// profile.
pub fn profile_of(projects: &Path) -> Option<&Path> {
    if projects.file_name()? != "projects" {
        return None;
    }
    projects
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
}

/// The process id that the name of a file of records names: decimal digits with no leading zero,
/// of an id other than 0, and `.json`, nothing else. Every other name, the files `.key` among
/// them, is no record and is never opened.
pub fn record_name(name: &str) -> Option<u32> {
    let digits = name.strip_suffix(".json")?;
    if digits.starts_with('0') || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Reads the records of this node in the config dir `config`: the files of [`record_name`] in its
/// folder [`FOLDER`], of the machine that one of `names` names (the module doc). A folder that is
/// not there, or that does not list, holds none.
pub fn read(config: &Path, names: &[String]) -> Read {
    let mut read = Read::default();
    for (pid, path) in listed(config).unwrap_or_default().0 {
        match file(&path) {
            Some(bytes) => match record(&bytes, pid, names) {
                Ok(record) => read.records.push(record),
                Err(passed) => read.pass(passed),
            },
            None => read.unread = read.unread.saturating_add(1),
        }
    }
    read
}

/// What the records of a config dir say of the sessions that may be open beside what the reader judges ([`elsewhere`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Elsewhere {
    /// The sessions of the records that are not known to be of this node: of those that name another one, and of those
    /// that name none.
    pub sessions: BTreeSet<ExternalId>,
    /// The process ids by which the records are named that name no session, or do not read, of whichever node they are.
    /// Each may be of any session.
    pub unnamed: BTreeSet<u32>,
    /// Whether the system did not list the folder of the records, or an entry of it: a record may stand there that
    /// nobody sees, of any session.
    pub is_unlisted: bool,
    /// The sessions of the records that name this node and that the reader does not judge, each with the process ids
    /// by which these records are named, and with the one that such a record holds where it is another.
    pub unjudged: BTreeMap<ExternalId, BTreeSet<u32>>,
}

/// What the records of the config dir `config` say of sessions that are open on another node than the one that `names`
/// name, and of those on this one that the reader does not judge. A record of this node that reads says nothing here. A
/// profile that holds no folder of records holds none.
///
/// It says what the records say, and not what runs. Two nodes of one profile name their records by the process ids alone,
/// so the record of one takes the place of that of the other where the two ids are one, as they easily are in
/// containers. And a release of the harness that writes no records leaves none.
pub fn elsewhere(config: &Path, names: &[String]) -> Elsewhere {
    let folder = config.join(FOLDER);
    let before = lies_at(&folder);
    listed(config).map_or_else(
        |_| {
            // A link whose place is away is there, and so is what a share holds that is not.
            let holds_none = is_gone(&fs::symlink_metadata(&folder));
            Elsewhere {
                is_unlisted: !(holds_none && config.is_dir()),
                ..Elsewhere::default()
            }
        },
        |listed| {
            told_by(listed, names, || {
                before.is_some() && lies_at(&folder) == before
            })
        },
    )
}

/// The folder that lies at `path` now, by the numbers with which the system tells it from another one, or `None` where
/// none does. Where a share was taken away, another folder can lie at its place. On Windows the numbers say nothing: a
/// folder that went has a number of its own there ([`is_gone`]).
fn lies_at(path: &Path) -> Option<(u64, u64)> {
    let folder = fs::metadata(path).ok()?;
    folder.is_dir().then(|| numbers(&folder))
}

#[cfg(unix)]
fn numbers(folder: &fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt as _;
    (folder.dev(), folder.ino())
}

#[cfg(not(unix))]
const fn numbers(_: &fs::Metadata) -> (u64, u64) {
    (0, 0)
}

/// The same of the records that the system listed, which are all of them where it came to the end of the folder.
/// `stands` says whether the folder that was listed still lies at its place.
fn told_by(
    (found, is_whole): (Listed, bool),
    names: &[String],
    stands: impl FnOnce() -> bool,
) -> Elsewhere {
    let mut is_one_gone = false;
    let mut elsewhere = Elsewhere {
        is_unlisted: !is_whole,
        ..Elsewhere::default()
    };
    for (pid, path) in found {
        let read = file(&path);
        if read.is_none() && is_gone(&fs::symlink_metadata(&path)) {
            // The process ended since the folder was listed, and took its record with it.
            is_one_gone = true;
            continue;
        }
        let bytes = read.unwrap_or_default();
        let fields: Map<String, Value> = serde_json::from_slice(&bytes).unwrap_or_default();
        let text = |name: &str| fields.get(name).and_then(Value::as_str);
        let session = text("sessionId").and_then(|id| ExternalId::from_reported(id).ok());
        if text("pidDomain").is_some_and(|domain| of_this_node(domain, names)) {
            if record(&bytes, pid, names).is_err() {
                match session {
                    Some(session) => {
                        let held = fields.get("pid").and_then(Value::as_u64);
                        let held = held.and_then(|held| u32::try_from(held).ok());
                        let pids = elsewhere.unjudged.entry(session).or_default();
                        pids.extend([Some(pid), held].into_iter().flatten());
                    }
                    None => {
                        elsewhere.unnamed.insert(pid);
                    }
                }
            }
            continue;
        }
        match session {
            Some(session) => elsewhere.sessions.insert(session),
            None => elsewhere.unnamed.insert(pid),
        };
    }
    // Where the folder went with it, the record of a process that runs is gone as well.
    elsewhere.is_unlisted |= is_one_gone && !stands();
    elsewhere
}

/// Whether the system says that no such file is there, by its answer `looked`. Linux and macOS say so too where a folder
/// above the file is not there, so whoever asks looks at the folder as well. Every other error, as of a folder that
/// may be listed and not entered or of a share that broke off, says nothing of it.
///
/// The number of the system is asked and not the kind of the standard library, which gives one kind to a file that is
/// not there and, on Windows, to a share whose server or whose name is not found.
fn is_gone(looked: &io::Result<fs::Metadata>) -> bool {
    /// `ERROR_FILE_NOT_FOUND` of Windows, and `ENOENT` of the others.
    const NO_SUCH_FILE: i32 = 2;
    (looked.as_ref()).is_err_and(|error| error.raw_os_error() == Some(NO_SUCH_FILE))
}

/// The files of the records in a config dir, each with the process id that it names.
type Listed = Vec<(u32, std::path::PathBuf)>;

/// The files of the records in the config dir `config`, in the order of the process ids that they name, and whether the
/// system listed the folder to its end.
fn listed(config: &Path) -> io::Result<(Listed, bool)> {
    Ok(listed_of(fs::read_dir(config.join(FOLDER))?.map(|entry| {
        entry.map(|entry| (entry.file_name(), entry.path()))
    })))
}

/// The same of the entries that the system gave, each by its name and its path.
fn listed_of(
    entries: impl Iterator<Item = io::Result<(std::ffi::OsString, std::path::PathBuf)>>,
) -> (Listed, bool) {
    let (mut found, mut is_whole) = (Listed::new(), true);
    for entry in entries {
        match entry {
            Ok((name, path)) => {
                let pid = name.to_str().and_then(record_name);
                found.extend(pid.map(|pid| (pid, path)));
            }
            Err(_) => is_whole = false,
        }
    }
    found.sort();
    (found, is_whole)
}

/// The bytes of the file of a record, where the handle that [`opened`] gives is a file of its own
/// no longer than [`RECORD_MOST`], and reads (the module doc, What it opens).
fn file(path: &Path) -> Option<Vec<u8>> {
    let opened = opened(path).ok()?;
    // What the handle is, as the system says of it: an open that follows no link opens a link as
    // itself or not at all, and a folder, a FIFO and a device are no file of their own.
    let metadata = opened.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > RECORD_MOST {
        return None;
    }
    let mut bytes = Vec::new();
    opened.take(RECORD_MOST + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > RECORD_MOST {
        return None;
    }
    Some(bytes)
}

/// Opens the file at `path` to read it, as itself: without following a link, and on Unix without
/// waiting for the writer of a FIFO (the module doc, What it opens). On Windows it opens with
/// every share, so it never blocks a write of the harness.
fn opened(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path)
}

/// Reads one record, of the file of the process id `pid`, on the machine that one of `names`
/// names. It never panics. A record of another node is [`Passed::Elsewhere`], and one of this node
/// of a shape that no tested release wrote, or whose `procStart` is of no form known for its
/// system, [`Passed::Shape`].
pub fn record(bytes: &[u8], pid: u32, names: &[String]) -> Result<Record, Passed> {
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(bytes) else {
        return Err(Passed::Shape(None));
    };
    let version = match fields.get("version") {
        Some(Value::String(text)) => Some(text.clone()),
        _ => None,
    };
    match fields.get("pidDomain") {
        Some(Value::String(domain)) if is_domain(domain) => {
            if !of_this_node(domain, names) {
                return Err(Passed::Elsewhere);
            }
        }
        _ => return Err(Passed::Shape(version)),
    }
    fields_of(&fields, pid).ok_or(Passed::Shape(version))
}

/// Whether `domain` is the text of a system and a machine, `<system>:<machine>`, neither empty.
fn is_domain(domain: &str) -> bool {
    domain
        .split_once(':')
        .is_some_and(|(system, machine)| !system.is_empty() && !machine.is_empty())
}

/// Whether `domain` names this system and the machine that one of `names` names, without case.
fn of_this_node(domain: &str, names: &[String]) -> bool {
    domain.split_once(':').is_some_and(|(system, machine)| {
        system == SYSTEM && names.iter().any(|name| name.eq_ignore_ascii_case(machine))
    })
}

/// The record of the fields of a record of this node, or `None` where one that the reader takes
/// holds what it should not.
fn fields_of(fields: &Map<String, Value>, pid: u32) -> Option<Record> {
    let text = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) => Some(Some(text.clone())),
        Some(_) => None,
    };
    let whole = |name: &str| match fields.get(name) {
        None | Some(Value::Null) => Some(None),
        Some(Value::Number(number)) => number.as_i64().map(Some),
        Some(_) => None,
    };
    let named = u32::try_from(whole("pid")??).ok()?;
    if named == 0 || named != pid {
        return None;
    }
    let session = ExternalId::from_reported(&text("sessionId")??).ok()?;
    let proc_start = proc_start(&text("procStart")??)?;
    Some(Record {
        pid,
        session,
        proc_start,
        domain: text("pidDomain")??,
        folder: text("cwd")?,
        version: text("version")?,
        updated_ms: whole("updatedAt")?,
    })
}

/// The time of `procStart` of a record of this node, where it is of the form known for its system,
/// which is this system: on Windows the ticks of the system in decimal digits (the module doc, The
/// process).
fn proc_start(text: &str) -> Option<u64> {
    if !PROC_START_KNOWN || text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests;
