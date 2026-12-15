//! The spool of the hooks: what the shim keeps where it found no daemon, or one that was busy, and
//! what the daemon takes from it at its start and after.
//!
//! The shim (block B12) writes one file for each hook that it could not hand over, into
//! `<home>/spool/<harness>/`, readable by its owner only: the body of the hook as the harness gave
//! it, under the name `<the text of its stamp>.hook`, written whole under another name first and
//! then renamed, so that a file of that ending is always whole. The stamp in the name makes the
//! events of a hook taken from the spool those that it would have given when it ran (`stamp.rs`).
//!
//! The daemon drains the spool on a thread of its own once it serves, and again on a tick for as
//! long as it serves ([`drain`] is one pass), in the order of the stamps, so that new hooks are
//! not held behind old ones: the ingest takes events whatever the order in which they come. A hook
//! is taken through the keeper as a posted hook is, and its file is removed once its batch is
//! kept. A daemon that ends between the two takes the file again at its next start, which gives
//! the same events under the same ids. A file that does not read is moved to
//! `<home>/spool/<harness>/unread/` and said once, never taken again and never lost.
//!
//! A take that refuses the hook for what it holds (an error of the kind `InvalidData`) moves its
//! file aside as one that does not read. Any other error of a take ends the pass with the file in
//! place, as a keeper that is busy or stopping gives one: the next pass takes it.
//!
//! # The bound
//!
//! The spool of one harness holds at most the files and the bytes of a [`Bound`]; the shim passes
//! [`BOUND`]. Once it holds either, [`keep`] writes nothing and answers [`Kept::Full`] with the
//! bound that was met, which the caller tells from an error of the file system; so does an input
//! larger than the bytes that are left. The shim then drops the input and counts it.
//!
//! A hook has 50 ms in all, so `keep` lists no folder: it reads a small count beside the spool,
//! `<home>/spool/<harness>.count`, and writes it again with its own file. Where the count is
//! missing or does not read it is made again from the files of the harness, and every drain makes
//! it again from what it leaves. The count may be off by the few inputs that several shims keep at
//! one moment: the bound is a guard and no account.

use core::fmt;
use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::home::{make_own_folder, read_own, write_own};
use super::stamp::Stamp;

/// The folder of the spool in the home.
pub const SPOOL: &str = "spool";

/// The ending of a whole file of the spool.
pub const ENDING: &str = "hook";

/// The folder of a harness's spool where the files that do not read are moved.
pub const UNREAD: &str = "unread";

/// The most bytes of a file of the spool that a drain reads: the bound of the input of a hook.
const SPOOLED_MOST: usize = super::hub::HOOK_MOST;

/// The ending of the count of a harness's spool, beside its folder.
pub const COUNT: &str = "count";

/// The most bytes of a count that a keep reads.
const COUNT_MOST: usize = 64;

/// The most that the spool of one harness holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bound {
    /// The most files.
    pub files: u64,
    /// The most bytes, of the bodies of its hooks.
    pub bytes: u64,
}

/// The bound that the shim passes: 10,000 files and 256 MiB of one harness.
pub const BOUND: Bound = Bound {
    files: 10_000,
    bytes: 256 * 1024 * 1024,
};

/// The bound that a full spool met.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Full {
    /// It holds the most files.
    Files,
    /// It holds the most bytes, or the input is larger than the bytes that are left.
    Bytes,
}

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Files => "the spool holds its most files",
            Self::Bytes => "the spool holds its most bytes, or more than the input leaves room for",
        })
    }
}

/// What a keep did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kept {
    /// The input is kept in this file.
    File(PathBuf),
    /// The spool of the harness is full, and nothing is written.
    Full(Full),
}

/// What the spool of one harness holds, as its count says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Count {
    files: u64,
    bytes: u64,
}

impl Count {
    /// The count of its text, `<files> <bytes>`.
    fn parse(text: &[u8]) -> Option<Self> {
        let text = core::str::from_utf8(text).ok()?;
        let (files, bytes) = text.trim_end().split_once(' ')?;
        Some(Self {
            files: files.parse().ok()?,
            bytes: bytes.parse().ok()?,
        })
    }

    /// Its text, which [`Count::parse`] reads back.
    fn text(self) -> String {
        format!("{} {}\n", self.files, self.bytes)
    }
}

/// The file of the count of a harness's spool.
fn count_file(home: &Path, harness: &str) -> PathBuf {
    home.join(SPOOL).join(format!("{harness}.{COUNT}"))
}

/// Lists a folder of the spool. Every listing of this module passes here, so that a test counts
/// them (`keeping_at_the_bound_lists_no_folder`).
fn listed(folder: &Path) -> io::Result<fs::ReadDir> {
    #[cfg(test)]
    tests::LISTINGS.with(|listings| listings.set(listings.get() + 1));
    fs::read_dir(folder)
}

/// The count of a harness's spool made from its files: the whole hooks in its folder. A folder
/// that is not there holds nothing.
fn counted(folder: &Path) -> io::Result<Count> {
    let mut count = Count::default();
    let files = match listed(folder) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(count),
        Err(error) => return Err(error),
    };
    for file in files {
        let file = file?;
        let name = file.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.ends_with(&format!(".{ENDING}")) {
            continue;
        }
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if metadata.is_file() {
            count.files += 1;
            count.bytes = count.bytes.saturating_add(metadata.len());
        }
    }
    Ok(count)
}

/// Makes the count of a harness's spool again from its files, and writes it.
fn recount(home: &Path, harness: &str) -> io::Result<Count> {
    let count = counted(&home.join(SPOOL).join(harness))?;
    // The count is a guard: one that is not written is made again at the next keep.
    let _ = write_own(&count_file(home, harness), count.text().as_bytes());
    Ok(count)
}

/// The count of a harness's spool, as its file says it, or made again where it is missing or does
/// not read.
fn count_of(home: &Path, harness: &str) -> io::Result<Count> {
    match read_own(&count_file(home, harness), COUNT_MOST) {
        Ok(text) => match Count::parse(&text) {
            Some(count) => Ok(count),
            None => recount(home, harness),
        },
        Err(_) => recount(home, harness),
    }
}

/// One hook of the spool.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spooled {
    /// The harness that the folder names.
    pub harness: String,
    /// The stamp that the name of the file holds.
    pub stamp: Stamp,
    /// The file.
    pub file: PathBuf,
}

/// What a drain did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Drained {
    /// The hooks taken, whose files were removed.
    pub taken: u64,
    /// The files that did not read, moved aside.
    pub unread: u64,
}

/// A name of a harness that names one folder of the spool and nothing above it.
fn plain(harness: &str) -> bool {
    !harness.is_empty()
        && harness != "."
        && harness != ".."
        && harness
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The order of the spool: by the time of the stamps, then by their seeds, then by harness.
fn order(one: &Spooled, other: &Spooled) -> Ordering {
    (one.stamp.at, one.stamp.seed, &one.harness).cmp(&(
        other.stamp.at,
        other.stamp.seed,
        &other.harness,
    ))
}

/// What one file of a harness's folder is: a hook of the spool, a file that does not read, or
/// neither (a file under its name of writing, or the folder of the unread).
enum Found {
    Hook(Spooled),
    Unread(PathBuf),
    Other,
}

/// What the file at `path`, in the folder of `harness`, is.
fn found(harness: &str, path: PathBuf) -> Found {
    if path.is_dir() {
        return Found::Other;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return Found::Unread(path);
    };
    let Some(stem) = name.strip_suffix(&format!(".{ENDING}")) else {
        // A file under its name of writing, `<name>.new`, is not whole yet.
        return if name.ends_with(".new") {
            Found::Other
        } else {
            Found::Unread(path)
        };
    };
    match Stamp::parse(stem) {
        Ok(stamp) => Found::Hook(Spooled {
            harness: harness.to_owned(),
            stamp,
            file: path,
        }),
        Err(_) => Found::Unread(path),
    }
}

/// The files of the spool of a home: its hooks in the order of their stamps, and the files that do
/// not read. A home without a spool has neither.
fn scanned(home: &Path) -> io::Result<(Vec<Spooled>, Vec<PathBuf>)> {
    let mut hooks = Vec::new();
    let mut unread = Vec::new();
    let folders = match listed(&home.join(SPOOL)) {
        Ok(folders) => folders,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((hooks, unread)),
        Err(error) => return Err(error),
    };
    for folder in folders {
        let folder = folder?;
        let Some(harness) = folder.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !folder.file_type()?.is_dir() || !plain(&harness) {
            continue;
        }
        for file in listed(&folder.path())? {
            match found(&harness, file?.path()) {
                Found::Hook(hook) => hooks.push(hook),
                Found::Unread(path) => unread.push(path),
                Found::Other => {}
            }
        }
    }
    hooks.sort_by(order);
    Ok((hooks, unread))
}

/// The hooks of the spool of a home, in the order of their stamps.
pub fn waiting(home: &Path) -> io::Result<Vec<Spooled>> {
    scanned(home).map(|(hooks, _)| hooks)
}

/// Keeps the body of one hook of `harness` in the spool of `home` under its stamp, as the module
/// doc says: the one writer of the spool, which the shim (block B12) calls where it could not hand
/// the hook over, so that the form of a file is said in this module alone. A spool that holds the
/// files or the bytes of `bound` keeps nothing (the module doc, The bound).
pub fn keep(
    home: &Path,
    harness: &str,
    stamp: &Stamp,
    body: &[u8],
    bound: &Bound,
) -> io::Result<Kept> {
    if !plain(harness) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{harness:?} names no harness of the spool"),
        ));
    }
    make_own_folder(home)?;
    make_own_folder(&home.join(SPOOL))?;
    let count = count_of(home, harness)?;
    if count.files >= bound.files {
        return Ok(Kept::Full(Full::Files));
    }
    let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
    if count.bytes.saturating_add(size) > bound.bytes {
        return Ok(Kept::Full(Full::Bytes));
    }
    let folder = home.join(SPOOL).join(harness);
    make_own_folder(&folder)?;
    let file = folder.join(format!("{}.{ENDING}", stamp.text()));
    write_own(&file, body)?;
    let now = Count {
        files: count.files + 1,
        bytes: count.bytes.saturating_add(size),
    };
    // The count is a guard: one that is not written is made again at the next keep.
    let _ = write_own(&count_file(home, harness), now.text().as_bytes());
    Ok(Kept::File(file))
}

/// Takes every hook of the spool with `take`, which returns once the batch of the hook is kept, and
/// removes its file then. A file that does not read, or whose hook `take` refuses for what it
/// holds, is moved aside (the module doc).
pub fn drain(
    home: &Path,
    mut take: impl FnMut(&Spooled, &[u8]) -> io::Result<()>,
) -> io::Result<Drained> {
    let (hooks, unread) = scanned(home)?;
    let harnesses: Vec<String> = {
        let mut names: Vec<String> = hooks.iter().map(|hook| hook.harness.clone()).collect();
        names.extend(unread.iter().filter_map(|file| {
            let harness = file.parent()?.file_name()?.to_str()?;
            plain(harness).then(|| harness.to_owned())
        }));
        names.sort();
        names.dedup();
        names
    };
    let drained = taken(hooks, unread, &mut take);
    // Every drain makes the counts of the spools it took from again, whatever it left.
    for harness in harnesses {
        let _ = recount(home, &harness);
    }
    drained
}

/// Takes the hooks of a drain, and moves the files that do not read aside.
fn taken(
    hooks: Vec<Spooled>,
    unread: Vec<PathBuf>,
    take: &mut impl FnMut(&Spooled, &[u8]) -> io::Result<()>,
) -> io::Result<Drained> {
    let mut drained = Drained::default();
    for file in unread {
        aside(&file)?;
        drained.unread += 1;
    }
    for hook in hooks {
        let body = match read_own(&hook.file, SPOOLED_MOST) {
            Ok(body) => body,
            // A file that a drain before this one took and removed is no error.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                aside(&hook.file)?;
                drained.unread += 1;
                continue;
            }
        };
        match take(&hook, &body) {
            Ok(()) => {
                remove(&hook.file)?;
                drained.taken += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                aside(&hook.file)?;
                drained.unread += 1;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(drained)
}

/// Moves a file of a harness's folder into the folder of the unread beside it.
fn aside(file: &Path) -> io::Result<()> {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return Ok(());
    };
    let unread = folder.join(UNREAD);
    make_own_folder(&unread)?;
    match fs::rename(file, unread.join(name)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Removes a file of the spool, where it is there.
fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use hive_api::contract::door::{Door, Token};
    use hive_api::server::InstallationFacts;
    use hive_claude::adapter::ClaudeCode;
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{NodeId, PersonId, ProjectId};
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Entry, MemoryReader, MemoryStore, Reader as _, Scope, Store as _, StoreId,
    };
    use hive_store::ingest::{Home as IngestHome, Ingest};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::hub::{Hub, Parts, Request};
    use crate::daemon::stamp::{SEED_BYTES, STAMP};

    const PORT: u16 = 4317;

    thread_local! {
        /// The listings of folders of the spool that this thread made.
        pub(super) static LISTINGS: Cell<u64> = const { Cell::new(0) };
    }

    /// The listings that `act` makes.
    fn listings_of<R>(act: impl FnOnce() -> R) -> (R, u64) {
        let before = LISTINGS.with(Cell::get);
        let done = act();
        (done, LISTINGS.with(Cell::get) - before)
    }

    /// Keeps a hook within the bound of the shim, and gives its file.
    fn kept(home: &Path, harness: &str, stamp: &Stamp, body: &[u8]) -> PathBuf {
        match keep(home, harness, stamp, body, &BOUND).expect("a hook is kept") {
            Kept::File(file) => file,
            Kept::Full(full) => panic!("the spool is full: {full}"),
        }
    }

    /// A hub of a test over a store in memory, and a reader of that store. Two hubs of one seed
    /// have one node, one person and one project for unfiled work, as two starts of one home do.
    fn hub() -> (Hub<MemoryStore>, MemoryReader) {
        hub_of(0)
    }

    /// A hub of the home of the tests whose own clock and source of randomness differ by `run`, as
    /// those of two starts of one daemon do: only the stamp of a hook gives its events their time
    /// and their ids.
    fn hub_of(run: u64) -> (Hub<MemoryStore>, MemoryReader) {
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let home_clock = SimulatedClock::new(at);
        let home_entropy = SeededEntropy::new(11);
        let made = || draw(&home_clock, &home_entropy).expect("seeded entropy draws");
        let later = i64::try_from(run).expect("a small run") * 3_600_000;
        let clock = Arc::new(SimulatedClock::new(
            Timestamp::from_unix_millis(1_893_484_800_000 + later).expect("a time"),
        ));
        let entropy = Arc::new(SeededEntropy::new(100 + run));
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let store = MemoryStore::new(StoreId::new(made()));
        let reader = store.reader();
        let hub = Hub::new(Parts {
            store,
            ingest: Ingest::new(IngestHome {
                node,
                person,
                unfiled,
            }),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(PORT, token(), Actor::Person { person }, Vec::new()),
            installation: InstallationFacts {
                node,
                person,
                zone: "UTC".to_owned(),
            },
            clock,
            entropy,
            diagnostics: Diagnostics::new().0,
        });
        (hub, reader)
    }

    fn token() -> Token {
        Token::from_bytes([7; 32])
    }

    /// Posts one stamped hook to the hub, as the socket hands one on, and gives its status.
    fn posted(hub: &mut Hub<MemoryStore>, harness: &str, stamp: &Stamp, body: &[u8]) -> u16 {
        let host = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", token().as_str());
        let stamped = stamp.text();
        let path = format!("/hooks/{harness}");
        hub.handle(&Request {
            method: "POST",
            path: &path,
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &bearer),
                (STAMP, &stamped),
            ],
            body,
        })
        .status
    }

    /// Every event of a store, by its text.
    fn events(reader: &MemoryReader) -> Vec<String> {
        let page = reader
            .read(
                &Scope::All,
                None,
                NonZeroUsize::new(10_000).expect("a limit"),
            )
            .expect("the store reads");
        page.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => Some(stored.text.get().to_owned()),
                _ => None,
            })
            .collect()
    }

    /// The stamp of the n-th hook of a test.
    fn stamp(n: u8) -> Stamp {
        Stamp {
            at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n) * 1000)
                .expect("a time"),
            seed: [n; SEED_BYTES],
        }
    }

    /// The hooks of one session of a test, each with its stamp.
    fn hooks() -> Vec<(Stamp, String)> {
        [
            r#"{"hook_event_name":"SessionStart","session_id":"spooled","cwd":"/work/shop","source":"startup"}"#,
            r#"{"hook_event_name":"SubagentStart","session_id":"spooled","agent_id":"a1","agent_type":"Explore"}"#,
            r#"{"hook_event_name":"SubagentStop","session_id":"spooled","agent_id":"a1"}"#,
        ]
        .into_iter()
        .zip(1..)
        .map(|(body, n)| (stamp(n), body.to_owned()))
        .collect()
    }

    /// The take of a drain into a hub: the hook posted with its stamp, kept where it is answered
    /// 200, and refused for what it holds where it is answered 4xx.
    fn into(hub: &mut Hub<MemoryStore>) -> impl FnMut(&Spooled, &[u8]) -> io::Result<()> + '_ {
        move |hook, body| match posted(hub, &hook.harness, &hook.stamp, body) {
            200 => Ok(()),
            status if (400..500).contains(&status) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the hook was refused with {status}"),
            )),
            status => Err(io::Error::other(format!("the hook was answered {status}"))),
        }
    }

    #[test]
    fn a_hook_taken_from_the_spool_gives_the_events_that_it_gave_when_it_ran() {
        let (mut live, live_events) = hub_of(1);
        for (stamp, body) in hooks() {
            assert_eq!(
                posted(&mut live, "claude-code", &stamp, body.as_bytes()),
                200
            );
        }
        let home = Home::new("spool-same").expect("a home of the test");
        for (stamp, body) in hooks().into_iter().rev() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let spooled = waiting(home.folder()).expect("the spool reads");
        assert_eq!(
            spooled.iter().map(|hook| hook.stamp).collect::<Vec<_>>(),
            hooks().iter().map(|(stamp, _)| *stamp).collect::<Vec<_>>(),
            "the spool gives its hooks in the order of their stamps"
        );
        let (mut drained_into, drained_events) = hub_of(2);
        let drained = drain(home.folder(), into(&mut drained_into)).expect("the spool drains");
        assert_eq!(
            drained,
            Drained {
                taken: 3,
                unread: 0
            }
        );
        assert!(
            !events(&live_events).is_empty(),
            "the hooks gave events when they ran"
        );
        assert_eq!(
            events(&drained_events),
            events(&live_events),
            "a hook taken from the spool gives the events that it gave when it ran, under the same ids"
        );
        assert!(
            waiting(home.folder()).expect("the spool reads").is_empty(),
            "a drained hook leaves no file"
        );
    }

    #[test]
    fn a_daemon_that_ends_in_a_drain_takes_the_rest_at_its_next_start_and_writes_nothing_twice() {
        let home = Home::new("spool-ends").expect("a home of the test");
        for (stamp, body) in hooks() {
            kept(home.folder(), "claude-code", &stamp, body.as_bytes());
        }
        let (mut daemon, reader) = hub_of(2);
        // The first drain keeps the first hook and ends before it removes its file, as a daemon
        // that ends then does.
        let mut takes = 0;
        let mut take = into(&mut daemon);
        let ended = drain(home.folder(), |hook, body| {
            takes += 1;
            take(hook, body)?;
            Err(io::Error::other("the daemon ends"))
        });
        assert!(ended.is_err(), "the drain ends with the daemon");
        assert_eq!(
            takes, 1,
            "the drain stops at the hook that it could not finish"
        );
        assert_eq!(waiting(home.folder()).expect("the spool reads").len(), 3);
        let once = events(&reader);
        let drained = drain(home.folder(), take).expect("the next start drains the rest");
        assert_eq!(
            drained,
            Drained {
                taken: 3,
                unread: 0
            }
        );
        let all = events(&reader);
        assert!(all.starts_with(&once), "the events of the first take stay");
        let (mut fresh, fresh_reader) = hub_of(3);
        for (stamp, body) in hooks() {
            assert_eq!(
                posted(&mut fresh, "claude-code", &stamp, body.as_bytes()),
                200
            );
        }
        assert_eq!(
            all,
            events(&fresh_reader),
            "the hook taken twice is written once: the log holds what one take of each hook writes"
        );
    }

    #[test]
    fn a_file_that_does_not_read_is_moved_aside_and_said_once() {
        let home = Home::new("spool-unread").expect("a home of the test");
        let (kept_stamp, body) = hooks().remove(0);
        kept(home.folder(), "claude-code", &kept_stamp, body.as_bytes());
        let folder = home.folder().join(SPOOL).join("claude-code");
        fs::write(folder.join("no-stamp.hook"), b"{}").expect("a file of no stamp");
        let refused = stamp(2);
        kept(home.folder(), "claude-code", &refused, b"not json");
        fs::write(folder.join("half.hook.new"), b"{").expect("a file under its name of writing");
        let (mut daemon, _) = hub();
        let mut take = into(&mut daemon);
        let mut refusing = |hook: &Spooled, body: &[u8]| {
            if hook.stamp == refused {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "it does not read",
                ));
            }
            take(hook, body)
        };
        let first = drain(home.folder(), &mut refusing).expect("the spool drains");
        assert_eq!(
            first,
            Drained {
                taken: 1,
                unread: 2
            },
            "a file of no stamp and a hook refused for what it holds are moved aside"
        );
        let unread: Vec<String> = fs::read_dir(folder.join(UNREAD))
            .expect("the folder of the unread")
            .map(|file| {
                file.expect("a file")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(unread.len(), 2, "both lie in unread/: {unread:?}");
        let second = drain(home.folder(), &mut refusing).expect("the spool drains again");
        assert_eq!(
            second,
            Drained::default(),
            "a file moved aside is said once and never taken again"
        );
        assert!(
            folder.join("half.hook.new").exists(),
            "a file under its name of writing is left to its writer"
        );
        assert!(
            keep(home.folder(), "../out", &kept_stamp, b"{}", &BOUND).is_err(),
            "a harness names one folder of the spool"
        );
    }

    /// A bound of the tests: three files, and bytes for three hooks of ten bytes.
    const SMALL: Bound = Bound {
        files: 3,
        bytes: 30,
    };

    #[test]
    fn a_spool_at_its_most_files_refuses_the_next_input_and_says_so() {
        let home = Home::new("spool-files").expect("a home of the test");
        for n in 1..=3 {
            let done = keep(home.folder(), "claude-code", &stamp(n), b"{}", &SMALL);
            assert!(matches!(done, Ok(Kept::File(_))), "{n}: {done:?}");
        }
        let refused = keep(home.folder(), "claude-code", &stamp(4), b"{}", &SMALL);
        assert_eq!(refused.ok(), Some(Kept::Full(Full::Files)));
        assert_eq!(waiting(home.folder()).expect("the spool reads").len(), 3);
        let other = keep(home.folder(), "other-harness", &stamp(4), b"{}", &SMALL);
        assert!(
            matches!(other, Ok(Kept::File(_))),
            "the bound holds the spool of one harness: {other:?}"
        );
    }

    #[test]
    fn a_spool_at_its_most_bytes_refuses_the_next_input_and_one_larger_than_the_room_left() {
        let home = Home::new("spool-bytes").expect("a home of the test");
        let ten = [b'x'; 10];
        let twenty = [b'x'; 20];
        let first = keep(home.folder(), "claude-code", &stamp(1), &twenty, &SMALL);
        assert!(matches!(first, Ok(Kept::File(_))), "{first:?}");
        let larger = keep(home.folder(), "claude-code", &stamp(2), &twenty, &SMALL);
        assert_eq!(
            larger.ok(),
            Some(Kept::Full(Full::Bytes)),
            "an input larger than the bytes left is refused"
        );
        let fits = keep(home.folder(), "claude-code", &stamp(3), &ten, &SMALL);
        assert!(matches!(fits, Ok(Kept::File(_))), "{fits:?}");
        let at_most = keep(home.folder(), "claude-code", &stamp(4), b"{", &SMALL);
        assert_eq!(at_most.ok(), Some(Kept::Full(Full::Bytes)));
    }

    #[test]
    fn a_drain_makes_room_again() {
        let home = Home::new("spool-room").expect("a home of the test");
        for (stamp, body) in hooks() {
            let done = keep(
                home.folder(),
                "claude-code",
                &stamp,
                body.as_bytes(),
                &Bound {
                    files: 3,
                    bytes: BOUND.bytes,
                },
            );
            assert!(matches!(done, Ok(Kept::File(_))), "{done:?}");
        }
        let small = Bound {
            files: 3,
            bytes: BOUND.bytes,
        };
        let full = keep(home.folder(), "claude-code", &stamp(9), b"{}", &small);
        assert_eq!(full.ok(), Some(Kept::Full(Full::Files)));
        let (mut daemon, _) = hub();
        let drained = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(drained.taken, 3);
        let room = keep(home.folder(), "claude-code", &stamp(9), b"{}", &small);
        assert!(
            matches!(room, Ok(Kept::File(_))),
            "the drain made the count again: {room:?}"
        );
    }

    #[test]
    fn a_count_that_is_missing_or_does_not_read_is_made_again_from_the_files() {
        let home = Home::new("spool-count").expect("a home of the test");
        for n in 1..=2 {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
        }
        let count = count_file(home.folder(), "claude-code");
        for broken in [None, Some(&b"not a count"[..]), Some(&b"0 0\n"[..])] {
            match broken {
                None => fs::remove_file(&count).expect("the count goes"),
                Some(text) => fs::write(&count, text).expect("the count is written over"),
            }
            if broken == Some(&b"0 0\n"[..]) {
                // A count that reads is believed until the next drain: the bound is a guard.
                let drained = drain(home.folder(), |_, _| {
                    Err(io::Error::other("the daemon ends"))
                });
                assert!(drained.is_err());
            }
            let refused = keep(
                home.folder(),
                "claude-code",
                &stamp(3),
                b"{}",
                &Bound {
                    files: 2,
                    bytes: BOUND.bytes,
                },
            );
            assert_eq!(
                refused.ok(),
                Some(Kept::Full(Full::Files)),
                "the count of {broken:?} is made again from the two files"
            );
        }
        assert_eq!(
            fs::read(&count).expect("the count is written again"),
            b"2 4\n",
            "two files of two bytes"
        );
    }

    /// Held by the means of the tests: every listing of a folder of the spool passes `listed`,
    /// which counts them, and a keep reads the count beside the spool instead.
    #[test]
    fn keeping_at_the_bound_lists_no_folder() {
        let home = Home::new("spool-listings").expect("a home of the test");
        let ((), first) = listings_of(|| {
            kept(home.folder(), "claude-code", &stamp(1), b"{}");
        });
        assert_eq!(
            first, 1,
            "the first keep makes the count from the files once"
        );
        let (kept_all, later) = listings_of(|| {
            (2..=40)
                .map(|n| keep(home.folder(), "claude-code", &stamp(n), b"{}", &SMALL))
                .collect::<Vec<_>>()
        });
        assert_eq!(later, 0, "no keep after the first lists a folder");
        assert!(
            kept_all
                .iter()
                .skip(2)
                .all(|done| matches!(done, Ok(Kept::Full(Full::Files)))),
            "the keeps past the bound are refused"
        );
    }
}
