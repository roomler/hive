//! The spool of the hooks: what the shim keeps where it found no daemon, or one that was busy, and
//! what the daemon takes from it at its start and after.
//!
//! The shim (block B12) writes one file for each hook that it could not hand over, into
//! `<home>/spool/<harness>/`, readable by its owner only: the body of the hook as the harness gave
//! it, under the name `<the text of its stamp>.hook`, written whole under another name first and
//! then renamed, so that a file of that ending is always whole. The stamp in the name draws the ids
//! of a hook taken from the spool as it would have drawn them when it ran (`stamp.rs`), and names
//! its input, which the daemon takes once (`taken.rs`).
//!
//! The daemon drains the spool on a thread of its own once it serves, and again on a tick for as
//! long as it serves ([`drain`] is one pass), in the order of the stamps, so that new hooks are
//! not held behind old ones: the ingest takes events whatever the order in which they come. A hook
//! is taken through the keeper as a posted hook is, and its file is removed once its batch is
//! kept and the store is synced through it (`listen.rs`, The serving). A daemon that ends between
//! the two finds the file again at its next start, and the record of the hooks taken keeps the hook
//! from being taken twice (`taken.rs`). A file that does not read is moved to
//! `<home>/spool/<harness>/unread/` and said once, never taken again and never lost.
//!
//! A file does not read where its name holds no stamp, or where what it holds does not read as the
//! user's own file (an error of the kind `InvalidData`, the module doc of `home.rs`). A read that
//! the system refuses for now, as it does while a program that scans files holds a new file for an
//! instant, is no such file: the pass leaves it in place for the next pass, says it in what it
//! did ([`Drained::left`]), and goes on.
//!
//! A take that refuses the hook for what it holds (an error of the kind `InvalidData`) moves its
//! file aside as one that does not read. A take that says that the hook is handed now by another
//! ([`flying`]) leaves its file to that one, and the pass goes on. Any other error of a take ends
//! the pass with the file in place, as a keeper that is busy or stopping gives one: the next pass
//! takes it. A pass that ends so gives what it did up to its end with its error ([`Cut`]), the
//! files that it left among it. What a take holds beside what became of its hook, as the daemon
//! holds its file in flight, is let go once the file is removed, moved aside or left
//! ([`drain_holding`]).
//!
//! # Before a hook that ends a turn or a session
//!
//! The closings that the adapter of Claude Code makes at the end of a turn read what Hive took of
//! the turn before (`hive_adapter::Known::standing`), and the end of a call that waited in the
//! spool would come after them. So before the hub takes the hook of a point that ends a turn or a
//! session, the daemon hands the hooks of the spool of its session whose stamps are not later than
//! its stamp to the keeper ahead of it, in the order of their stamps ([`hand_until`], from the
//! handler of `listen.rs`, The serving). A hook of the spool with a later stamp was fired after
//! that point, and a hook of another session need not come before it: both wait for the next pass.
//! The one that hands ([`Handing`]) is asked before each read whether to read a file at all, so
//! that a file that it knows to be of another session is never read, and again after a read that
//! the system refused now, whether to read it again. The files that do not read by their names are
//! left to the passes of the drain.
//!
//! The answer to that hook waits for what must come before it, and not for the files of the spool:
//! the jobs of the hooks handed and its own are kept in the order in which they were handed, and
//! may share one commit, and the files are removed and the counts made again once the hook is
//! answered ([`Handed::settle`]). A daemon that ends between the answer and the removal finds the
//! files again at its next start, and the record of the hooks taken keeps each from being taken
//! twice (`taken.rs`).
//!
//! # Before a read
//!
//! A hook that its shim kept here was fired before any read of the API that comes after the keep,
//! and the views that answer the read hold it. So before the hub serves a read, the daemon hands
//! every hook of the spool, of every harness and session, to the keeper ahead of it through
//! [`hand_until`], as before a hook that ends a turn, and the read waits for their jobs (the
//! handler of `listen.rs`, The serving).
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
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Drained {
    /// The hooks taken, whose files were removed.
    pub taken: u64,
    /// The files that did not read, moved aside.
    pub unread: u64,
    /// The files that the system did not let the drain read now, left in place for the next pass,
    /// each with the kind of the error of its read.
    pub left: Vec<(PathBuf, io::ErrorKind)>,
}

/// A drain that ended before the last hook of the spool, as on a keeper that is busy (the module
/// doc): why, and what it did up to its end, the files that the system did not let it read among
/// it.
#[derive(Debug)]
pub struct Cut {
    /// Why the drain ended.
    pub error: io::Error,
    /// What the drain did before it ended.
    pub drained: Drained,
}

impl From<io::Error> for Cut {
    /// A drain that ended before it did anything.
    fn from(error: io::Error) -> Self {
        Self {
            error,
            drained: Drained::default(),
        }
    }
}

impl From<Cut> for io::Error {
    fn from(cut: Cut) -> Self {
        cut.error
    }
}

impl std::fmt::Display for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.error, f)
    }
}

impl std::error::Error for Cut {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// The error of a take that says that another hands the hook now, as the handing ahead of a hook
/// that ends a turn does: the pass leaves its file to that one, and goes on (the module doc).
#[must_use]
pub fn flying() -> io::Error {
    io::Error::new(io::ErrorKind::ResourceBusy, "another hands the hook now")
}

/// Reads the body of a hook of the spool: at most the bound of the input of a hook, where the file
/// is the user's own (the module doc of `home.rs`, The readers). A test counts the reads of its
/// thread ([`testing::reads`]), and refuses the next of them through [`testing::refuse_reads`].
fn read_body(file: &Path) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    if let Some(refused) = testing::read() {
        return Err(refused);
    }
    read_own(file, SPOOLED_MOST)
}

/// Reads the body of the hook `hook` of the spool, as a pass reads it: one whose content does not
/// read is an error of the kind `InvalidData`, and one that the system does not let the daemon read
/// now an error of another kind.
pub fn read(hook: &Spooled) -> io::Result<Vec<u8>> {
    read_body(&hook.file)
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
///
/// # Errors
///
/// The error that ended the drain before the last hook, with what it did up to there.
pub fn drain(
    home: &Path,
    mut take: impl FnMut(&Spooled, &[u8]) -> io::Result<()>,
) -> Result<Drained, Cut> {
    drain_holding(home, |hook, body| (take(hook, body), ()))
}

/// Takes every hook of the spool as [`drain`] does, with `take` giving beside what became of each
/// hook what it holds of it, which is let go once the file of the hook is removed, moved aside or
/// left: the daemon holds the file in flight so until it is settled (the module doc).
///
/// # Errors
///
/// The error that ended the drain before the last hook, with what it did up to there.
pub fn drain_holding<G>(
    home: &Path,
    mut take: impl FnMut(&Spooled, &[u8]) -> (io::Result<()>, G),
) -> Result<Drained, Cut> {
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

/// What [`hand_until`] asks of the one that hands the hooks of the spool ahead of a hook that ends
/// a turn or a session, or ahead of a read (the module doc, Before a hook that ends a turn or a
/// session, and Before a read).
pub trait Handing<W> {
    /// Whether to read the file of `hook` and hand its hook, asked before each read of it: a hook
    /// that it leaves as it is, as one that it knows to be of another session, is not read. After
    /// a read that the system refused now, `refused` is its error, and the answer says whether to
    /// read the file again. An error ends the handing, and the rest waits for a pass.
    ///
    /// # Errors
    ///
    /// What ended the handing, as a budget that ran out.
    fn look(&mut self, hook: &Spooled, refused: Option<&io::Error>) -> io::Result<bool>;

    /// Gives the hook `hook`, whose file holds `body`, to the keeper and returns without waiting
    /// for its batch, or gives `None` for a hook that it leaves as it is, as one of another session
    /// or one that another hands now. An error ends the handing, and the rest waits for a pass.
    ///
    /// # Errors
    ///
    /// What ended the handing, as a keeper that stays busy past a budget.
    fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<W>>;
}

/// Hands with `handing` the hooks of the spool whose stamps are not later than `last` by their
/// time, in the order of their stamps, and leaves the later ones and the files that do not read by
/// their names to the next drain (the module doc, Before a hook that ends a turn or a session). Two
/// points that the system made within one tick of its timer bear one time, so a hook of the time
/// of `last` is handed. Each file is read only where `handing` looks at it and asks for it
/// ([`Handing::look`]), and read again after a read that the system refused now only where it asks
/// again. What `handing` gave each hook comes back in the order of the hooks, with their files,
/// which stay until the batches are kept ([`Handed::settle`]). A file whose content does not read
/// is moved aside at the settling, and one that a pass took and removed meanwhile is passed over.
pub fn hand_until<W>(
    home: &Path,
    last: &Stamp,
    handing: &mut impl Handing<W>,
) -> io::Result<(Handed, Vec<W>)> {
    let (hooks, _) = scanned(home)?;
    let mut handed = Handed {
        home: home.to_path_buf(),
        ..Handed::default()
    };
    let mut given = Vec::new();
    'hooks: for hook in hooks.into_iter().filter(|hook| hook.stamp.at <= last.at) {
        let mut refused = None;
        let body = loop {
            match handing.look(&hook, refused.as_ref()) {
                Ok(true) => {}
                Ok(false) => continue 'hooks,
                Err(error) => {
                    handed.ended = Some(error);
                    break 'hooks;
                }
            }
            match read_body(&hook.file) {
                Ok(body) => break body,
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    handed.counted(&hook.harness);
                    handed.unread.push(hook.file);
                    continue 'hooks;
                }
                // A file that a pass took and removed is no error.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue 'hooks,
                // One that the system does not let the daemon read now: `handing` says whether to
                // read it again.
                Err(error) => refused = Some(error),
            }
        };
        match handing.hand(&hook, &body) {
            Ok(Some(gave)) => {
                handed.counted(&hook.harness);
                handed.files.push(hook.file);
                given.push(gave);
            }
            Ok(None) => {}
            Err(error) => {
                handed.ended = Some(error);
                break;
            }
        }
    }
    Ok((handed, given))
}

/// The hooks of the spool that [`hand_until`] handed over, whose files stay until
/// [`Handed::settle`] is told what became of each.
#[derive(Debug, Default)]
pub struct Handed {
    /// The home of the spool.
    home: PathBuf,
    /// The file of each hook handed, in the order in which it was handed.
    files: Vec<PathBuf>,
    /// The files that did not read, moved aside at the settling.
    unread: Vec<PathBuf>,
    /// What ended the handing before the last hook: the rest waits for a pass.
    ended: Option<io::Error>,
    /// The harnesses whose spools are counted again at the settling.
    harnesses: Vec<String>,
}

impl Handed {
    /// Whether the spool held nothing from before the hook: no hook was handed, and nothing is
    /// left to settle.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.unread.is_empty() && self.ended.is_none()
    }

    /// Whether an error of the hand ended the handing before the last hook from before the stamp,
    /// so that the rest waits for a pass.
    #[must_use]
    pub fn cut(&self) -> bool {
        self.ended.is_some()
    }

    /// Counts the spool of `harness` again at the settling.
    fn counted(&mut self, harness: &str) {
        if !self.harnesses.iter().any(|counted| counted == harness) {
            self.harnesses.push(harness.to_owned());
        }
    }

    /// Settles the hooks handed once their batches are kept, as [`drain`] settles a hook that it
    /// took, and makes the counts of their spools again: `taken` says what became of each hook, in
    /// the order in which it was handed. The file of a hook taken is removed, that of a hook
    /// refused for what it holds is moved aside with the files that did not read, and any other
    /// stays for a pass, as does one of which `taken` says nothing. The first error that left a
    /// file, or that ended the handing, is the answer.
    pub fn settle(self, taken: impl IntoIterator<Item = io::Result<()>>) -> io::Result<Drained> {
        let settled = settled(self.files, self.unread, self.ended, taken);
        for harness in &self.harnesses {
            let _ = recount(&self.home, harness);
        }
        settled
    }
}

/// Removes or moves aside the files of the hooks handed by what became of each (`Handed::settle`).
fn settled(
    files: Vec<PathBuf>,
    unread: Vec<PathBuf>,
    ended: Option<io::Error>,
    taken: impl IntoIterator<Item = io::Result<()>>,
) -> io::Result<Drained> {
    let mut drained = Drained::default();
    let mut left = ended;
    let mut taken = taken.into_iter();
    for file in files {
        match taken
            .next()
            .unwrap_or_else(|| Err(io::Error::other("its take said nothing")))
        {
            Ok(()) => {
                remove(&file)?;
                drained.taken += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                aside(&file)?;
                drained.unread += 1;
            }
            Err(error) => {
                left.get_or_insert(error);
            }
        }
    }
    for file in unread {
        aside(&file)?;
        drained.unread += 1;
    }
    left.map_or(Ok(drained), Err)
}

/// Takes the hooks of a drain, and moves the files that do not read aside. What `take` holds of a
/// hook is let go once its file is removed, moved aside or left. A drain that ends before the last
/// hook gives what it did up to there with its error.
fn taken<G>(
    hooks: Vec<Spooled>,
    unread: Vec<PathBuf>,
    take: &mut impl FnMut(&Spooled, &[u8]) -> (io::Result<()>, G),
) -> Result<Drained, Cut> {
    let mut drained = Drained::default();
    match take_each(hooks, unread, take, &mut drained) {
        Ok(()) => Ok(drained),
        Err(error) => Err(Cut { error, drained }),
    }
}

/// Takes the hooks of a drain into `drained` as [`taken`] does, and gives the error that ended it.
fn take_each<G>(
    hooks: Vec<Spooled>,
    unread: Vec<PathBuf>,
    take: &mut impl FnMut(&Spooled, &[u8]) -> (io::Result<()>, G),
    drained: &mut Drained,
) -> io::Result<()> {
    for file in unread {
        aside(&file)?;
        drained.unread += 1;
    }
    for hook in hooks {
        let body = match read_body(&hook.file) {
            Ok(body) => body,
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                aside(&hook.file)?;
                drained.unread += 1;
                continue;
            }
            // A file that a drain before this one took and removed is no error.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            // One that the system does not let the drain read now waits for the next pass.
            Err(error) => {
                drained.left.push((hook.file, error.kind()));
                continue;
            }
        };
        let (took, held) = take(&hook, &body);
        match took {
            Ok(()) => {
                remove(&hook.file)?;
                drained.taken += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                aside(&hook.file)?;
                drained.unread += 1;
            }
            // Another hands the hook now, and settles its file.
            Err(error) if error.kind() == io::ErrorKind::ResourceBusy => {}
            Err(error) => return Err(error),
        }
        // Let go once the file is settled, and not before.
        drop(held);
    }
    Ok(())
}

/// The seams of the spool, for the tests of the daemon: a test counts the reads of its thread and
/// refuses the next of them, as the system refuses the read of a file that another program holds,
/// and is told of each file of the spool of its home that leaves the spool, at that moment.
#[cfg(test)]
pub(crate) mod testing {
    use std::cell::Cell;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    thread_local! {
        /// How many reads of the spool this thread refuses next, and with which kind of error.
        static REFUSED: Cell<(u32, Option<io::ErrorKind>)> = const { Cell::new((0, None)) };
        /// The reads of the spool that this thread made, refused or not.
        static READS: Cell<u64> = const { Cell::new(0) };
    }

    /// What a test is told of each file of the spool of a home that leaves the spool, on the thread
    /// that removed it or moved it aside, right after.
    type Told = Box<dyn Fn(&Path) + Send>;

    /// The homes whose files a test is told of, with what it is told.
    static LEAVING: Mutex<Vec<(PathBuf, Told)>> = Mutex::new(Vec::new());

    /// Refuses the next `reads` reads of the spool on this thread with an error of `kind`.
    pub(crate) fn refuse_reads(reads: u32, kind: io::ErrorKind) {
        REFUSED.with(|refused| refused.set((reads, Some(kind))));
    }

    /// The reads of the spool that this thread made.
    pub(crate) fn reads() -> u64 {
        READS.with(Cell::get)
    }

    /// Counts a read of the spool on this thread, and gives its error where it is refused.
    pub(super) fn read() -> Option<io::Error> {
        READS.with(|reads| reads.set(reads.get() + 1));
        REFUSED.with(|refused| match refused.get() {
            (left @ 1.., Some(kind)) => {
                refused.set((left - 1, Some(kind)));
                Some(io::Error::new(kind, "the test refuses the read"))
            }
            _ => None,
        })
    }

    /// Tells `told` of each file of the spool of `home` that leaves the spool, removed or moved
    /// aside, right after it left, on the thread that moved it, until the watch is dropped.
    pub(crate) fn watch_leaving(home: &Path, told: impl Fn(&Path) + Send + 'static) -> Watch {
        LEAVING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((home.to_path_buf(), Box::new(told)));
        Watch(home.to_path_buf())
    }

    /// The watch of a home of [`watch_leaving`], which ends once dropped.
    pub(crate) struct Watch(PathBuf);

    impl Drop for Watch {
        fn drop(&mut self) {
            LEAVING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(home, _)| *home != self.0);
        }
    }

    /// Tells the watch of its home that `file` left the spool.
    pub(super) fn left(file: &Path) {
        for (home, told) in LEAVING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            if file.starts_with(home) {
                told(file);
            }
        }
    }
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
        _ => {
            #[cfg(test)]
            testing::left(file);
            Ok(())
        }
    }
}

/// Removes a file of the spool, where it is there.
fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => {
            #[cfg(test)]
            testing::left(file);
            Ok(())
        }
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

    /// A handing of a test that reads every file before the stamp and hands it through its closure,
    /// and leaves a file that the system does not let it read now to a pass.
    struct Every<F>(F);

    impl<W, F> Handing<W> for Every<F>
    where
        F: FnMut(&Spooled, &[u8]) -> io::Result<Option<W>>,
    {
        fn look(&mut self, _: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
            Ok(refused.is_none())
        }

        fn hand(&mut self, hook: &Spooled, body: &[u8]) -> io::Result<Option<W>> {
            (self.0)(hook, body)
        }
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
                unread: 0,
                left: Vec::new()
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
                unread: 0,
                left: Vec::new()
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
                unread: 2,
                left: Vec::new()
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

    /// A drain that a take ends, as on a keeper that is busy, gives with its error what it did up
    /// to there: the file before it that the system did not let it read is among what it left,
    /// and the file after it was not reached (the review of #365, N3).
    #[test]
    fn a_drain_that_a_take_ends_gives_what_it_left_with_its_error() {
        let home = Home::new("spool-cut").expect("a home of the test");
        let files: Vec<PathBuf> = (1..=3)
            .map(|n| kept(home.folder(), "claude-code", &stamp(n), b"{}"))
            .collect();
        let mut takes = Vec::new();
        // The first read of the drain, that of the first file, is refused now.
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let cut = drain(home.folder(), |hook, _| {
            takes.push(hook.file.clone());
            Err(io::Error::other("the hub answered 503"))
        })
        .expect_err("the take of the second file ends the drain");
        assert_eq!(takes, files[1..2], "the drain ends at the second file");
        assert_eq!(cut.error.to_string(), "the hub answered 503");
        assert_eq!(
            cut.drained,
            Drained {
                taken: 0,
                unread: 0,
                left: vec![(files[0].clone(), io::ErrorKind::WouldBlock)],
            },
            "the file that did not read is among what the drain left"
        );
        assert_eq!(
            waiting(home.folder()).expect("the spool reads").len(),
            3,
            "every file stays for a pass"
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

    /// Before a hook that ends a turn or a session, the daemon hands the hooks of the spool whose
    /// stamps are not later than its stamp by their time, in the order of their stamps, a hook of
    /// the same time among them whatever its seed, and leaves the later ones and the files that do
    /// not read by their names. The files of the hooks handed stay until they are settled, which
    /// removes those taken, moves aside one refused for what it holds, leaves one whose take failed
    /// otherwise, and makes the count of the spool again.
    #[test]
    fn the_hooks_handed_until_a_stamp_are_those_from_before_it_and_their_files_go_once_settled() {
        let home = Home::new("spool-until").expect("a home of the test");
        for n in [3, 1, 4, 2] {
            kept(home.folder(), "claude-code", &stamp(n), b"{}");
        }
        let same_time = Stamp {
            seed: [9; SEED_BYTES],
            ..stamp(2)
        };
        kept(home.folder(), "claude-code", &same_time, b"{}");
        let folder = home.folder().join(SPOOL).join("claude-code");
        fs::write(folder.join("left.txt"), b"{}").expect("a file is written");
        let listed = || -> Vec<Stamp> {
            waiting(home.folder())
                .expect("the spool lists")
                .into_iter()
                .map(|hook| hook.stamp)
                .collect()
        };
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(2),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        )
        .expect("the spool hands");
        assert_eq!(
            given,
            [stamp(1), stamp(2), same_time],
            "the hooks up to the time of the stamp, in the order of the stamps"
        );
        assert_eq!(
            listed(),
            [stamp(1), stamp(2), same_time, stamp(3), stamp(4)],
            "the files of the hooks handed stay until they are settled"
        );
        let settled = handed.settle([
            Ok(()),
            Err(io::Error::other("the hub answered 503")),
            Err(io::Error::new(io::ErrorKind::InvalidData, "refused")),
        ]);
        assert!(
            settled
                .as_ref()
                .is_err_and(|error| error.to_string().contains("503")),
            "a take that failed but for what its hook holds is said: {settled:?}"
        );
        assert_eq!(
            listed(),
            [stamp(2), stamp(3), stamp(4)],
            "the hook taken goes, the one whose take failed stays for a pass, and the later hooks wait"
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
        assert_eq!(
            unread,
            [format!("{}.{ENDING}", same_time.text())],
            "the hook refused for what it holds moves aside"
        );
        assert!(
            folder.join("left.txt").exists(),
            "a file that does not read is left to the passes of the drain"
        );
        assert_eq!(
            count_of(home.folder(), "claude-code")
                .map(|count| count.files)
                .ok(),
            Some(3),
            "the count is made again"
        );
        let (none, given) = hand_until(
            home.folder(),
            &stamp(0),
            &mut Every(|_: &Spooled, _: &[u8]| Ok(Some(()))),
        )
        .expect("the spool hands");
        assert!(none.is_empty() && given.is_empty(), "nothing before");
        let (busy, given) = hand_until(
            home.folder(),
            &stamp(4),
            &mut Every(|hook: &Spooled, _: &[u8]| {
                if hook.stamp == stamp(3) {
                    Err(io::Error::other("the hub answered 503"))
                } else {
                    Ok(Some(hook.stamp))
                }
            }),
        )
        .expect("the spool hands");
        assert_eq!(given, [stamp(2)], "a hand that fails ends the handing");
        assert!(busy.cut(), "the handing was cut");
        let settled = busy.settle([Ok(())]);
        assert!(
            settled
                .as_ref()
                .is_err_and(|error| error.to_string().contains("503")),
            "the error that ended the handing is said: {settled:?}"
        );
        assert_eq!(listed(), [stamp(3), stamp(4)], "the rest waits for a pass");
    }

    /// A file that the system does not let the drain read now, as while a program that scans files
    /// holds it, stays in place and is said in what the pass did: the next pass takes it once it
    /// reads. A handing ahead of a hook that ends a turn that does not ask to read it again leaves
    /// it as it is. Only a file whose content does not read is moved aside.
    #[test]
    fn a_read_that_the_system_refuses_now_leaves_the_file_for_the_next_pass() {
        let home = Home::new("spool-refused").expect("a home of the test");
        let (mut daemon, _) = hub();
        let mut files = Vec::new();
        for (stamp, body) in hooks() {
            files.push(kept(home.folder(), "claude-code", &stamp, body.as_bytes()));
        }
        let unread = home.folder().join(SPOOL).join("claude-code").join(UNREAD);
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let (handed, given) = hand_until(
            home.folder(),
            &stamp(1),
            &mut Every(|hook: &Spooled, _: &[u8]| Ok(Some(hook.stamp))),
        )
        .expect("the spool hands");
        assert!(
            handed.is_empty() && given.is_empty(),
            "a handing that does not ask to read it again leaves a file that it may not read now"
        );
        drop(handed.settle(Vec::new()));
        assert!(!unread.exists(), "nothing is moved aside");
        testing::refuse_reads(1, io::ErrorKind::WouldBlock);
        let first = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(
            (first.taken, first.unread, first.left.clone()),
            (2, 0, vec![(files[0].clone(), io::ErrorKind::WouldBlock)]),
            "the pass leaves the file that it may not read now, and takes the rest"
        );
        assert!(files[0].exists() && !unread.exists(), "the file stays");
        let second = drain(home.folder(), into(&mut daemon)).expect("the spool drains again");
        assert_eq!(
            (second.taken, second.unread, second.left.len()),
            (1, 0, 0),
            "the next pass takes it"
        );
        assert!(
            waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "every hook was taken"
        );
        let other = kept(home.folder(), "claude-code", &stamp(9), b"{}");
        testing::refuse_reads(1, io::ErrorKind::InvalidData);
        let third = drain(home.folder(), into(&mut daemon)).expect("the spool drains");
        assert_eq!(
            (third.taken, third.unread),
            (0, 1),
            "a file whose content does not read is moved aside"
        );
        assert!(!other.exists() && unread.exists());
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
