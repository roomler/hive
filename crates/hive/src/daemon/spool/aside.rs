//! The folder of the unread, `<home>/spool/<harness>/unread/`: where the drain sets a hook aside
//! that the daemon refused for what it holds, and a file of the spool that is none, so that a person
//! can look at it. A hook holds what a session said and did, a value that its shell printed among
//! it, so this folder is one of the doors of `docs/concepts/sanitizer.md`.
//!
//! **Nothing is set aside before it was searched.** What is written is the text with each value
//! masked ([`Asides::masks`]), under its name behind [`MASKED`]. While nothing can search it, as
//! where the matcher of the vault cannot be made, what is refused stays where it is in the spool,
//! and the next pass takes it up again.
//!
//! **What cannot be searched whole is not kept.** A frame that a crash cut has no whole text, and a
//! value may be cut in it, which no search finds. So torn bytes are counted with their length, and
//! go. So does a file that is larger than any segment, or that is not the user's own.
//!
//! **The folder has an end.** A pass removes each file that lies there for more than [`KEPT_DAYS`],
//! and the oldest while the folder of a harness holds more than [`MOST`], where a file counts as
//! [`LEAST`] at least. One that bears a time later than now, as after a clock that stood ahead, lies
//! there from now on. So a pass by a clock that stands behind, as one before the clock of the system is
//! set, gives every file that time, and once the clock is right they may all be older than
//! [`KEPT_DAYS`] and go.
//!
//! **It is a folder of the home and no link.** Where `unread` is a link, or the folder of the spool is
//! one, what it leads to is not this drain's to rename or to remove, so nothing is set aside, searched
//! or removed there: what is refused stays in the spool, as while nothing can search it, and
//! [`links`] names the link. The spool itself is read through a link, as the hooks that a shim keeps
//! through it are to be taken. So where the folder of the spool is a link, a person's own file in a
//! folder there goes where it reads as a segment without a hook by its name, as `film.seg` or
//! `open.log`, and `<folder>.count` is written over.
//!
//! **What an earlier build set aside** lies there as the harness gave it, under a name without
//! [`MASKED`]. The first pass that can search does with each of these files what it does with one
//! now. A build before this one that runs over the home again adds such files, and the next pass
//! of this one finds them.
//!
//! **One kind of file goes back.** An earlier build sets a frame aside whose flags hold a bit that it does
//! not know (`spool.rs`, The drain). Before its first pass the daemon moves each such frame that it reads
//! itself back into the spool, where it is a segment of one hook ([`put_back`]): one that an earlier build
//! set aside as it came, and one that a build which searches set aside under [`MASKED`], where the search
//! found nothing. In a frame in which it masked a value the check at its end fails, so what was
//! masked never comes back for what the harness gave, and lies there until it goes. What goes back is a hook
//! as any other: its text is searched on its way in, and once more where it is refused. As the file is moved and
//! not copied, no hook is in both places. None goes back behind a link, none for which the spool has no
//! room, and none that the system does not let the drain move now: the next passes ask again a few times, and
//! then the next start. A frame may lie there for longer than a week and go back all the same, where no pass
//! came before that start.
//!
//! What went, and what was never kept, is counted for each harness in `<home>/spool/<harness>.count`
//! ([`Gone`]), beside the line that the drain says of its pass.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hive_core::time::Timestamp;

use super::super::home::{held_by_none, make_own_folder, read_own, write_own};
use super::{
    Bound, COUNT, Drained, ENDING, FRAME_MOST, SEGMENT_MOST, SEGMENTS, SPOOL, TORN, UNREAD,
    bytes_of, is_read_since, listed, new_segment, plain, unused,
};

/// What the name of a file begins with that was searched before it was set aside.
pub const MASKED: &str = "masked-";

/// How many days a file lies in the folder of the unread.
pub const KEPT_DAYS: i64 = 7;

/// The most bytes that the folder of the unread of one harness holds after a pass.
pub const MOST: u64 = 16 * 1024 * 1024;

/// The least bytes that a file counts as where the folder is held to [`MOST`], about what a small one
/// takes on a disk. So many small files have an end as well, each of which a pass lists.
pub const LEAST: u64 = 4 * 1024;

/// The first word of the count of this build. Earlier builds kept another under its name.
const FIRST: &str = "unread";

/// The most bytes of a count that is read.
const COUNT_MOST: usize = 256;

/// What the folder of the unread of one harness holds, and what went from it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Aside {
    /// The harness, by the name of its folder.
    pub harness: String,
    /// The folder of the unread.
    pub folder: PathBuf,
    /// The files that lie there.
    pub files: u64,
    /// Their bytes.
    pub bytes: u64,
    /// What went, and what never came into it.
    pub gone: Gone,
}

/// What lies aside in the spool of `home`, and what went from it, by harness in the order of their
/// names: none where nothing was ever kept there. It reads, and changes nothing.
///
/// # Errors
///
/// Why a folder of the spool does not list.
pub fn asides(home: &Path) -> io::Result<Vec<Aside>> {
    let folders = match listed(&home.join(SPOOL)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        folders => folders?,
    };
    let mut asides = Vec::new();
    for folder in folders {
        let folder = folder?;
        let harness = folder.file_name();
        let Some(harness) = harness.to_str().filter(|name| plain(name)) else {
            continue;
        };
        if !folder.file_type()?.is_dir() {
            continue;
        }
        let files = lying(&folder.path())?;
        asides.push(Aside {
            harness: harness.to_owned(),
            folder: folder.path().join(UNREAD),
            files: u64::try_from(files.len()).unwrap_or(u64::MAX),
            bytes: files.iter().map(|file| file.bytes).sum(),
            gone: Gone::read(&folder.path()),
        });
    }
    asides.sort_by(|one, other| one.harness.cmp(&other.harness));
    Ok(asides)
}

/// The links at the place of the folder of the spool of `home`, of the folder of a harness or of one of
/// the unread, where nothing is set aside or removed (the module doc). It reads, and changes nothing.
///
/// # Errors
///
/// Why the folder of the spool does not list.
pub fn links(home: &Path) -> io::Result<Vec<PathBuf>> {
    let spool = home.join(SPOOL);
    if is_link(&spool) {
        return Ok(vec![spool]);
    }
    let folders = match listed(&spool) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        folders => folders?,
    };
    let mut links = Vec::new();
    for folder in folders {
        let folder = folder?;
        let (kind, folder) = (folder.file_type()?, folder.path());
        let unread = folder.join(UNREAD);
        if kind.is_symlink() && folder.is_dir() {
            links.push(folder);
        } else if kind.is_dir() && is_link(&unread) {
            links.push(unread);
        }
    }
    links.sort();
    Ok(links)
}

/// Whether there is something at `path` that is no folder itself, as a link to one or a junction.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| !metadata.is_dir())
}

/// Whether what lies in the folder of the unread of `folder`, the folder of a harness, is the drain's
/// to rename and to remove (the module doc). It is asked at each removal again.
fn is_own(folder: &Path) -> bool {
    let spool = folder.parent().unwrap_or(folder);
    !is_link(spool) && !is_link(folder) && !is_link(&folder.join(UNREAD))
}

/// How a pass sets something aside.
#[derive(Clone, Copy)]
pub struct Asides<'a> {
    /// The text with each value masked, or `None` while nothing can search it.
    pub masks: &'a dyn Fn(&[u8]) -> Option<Vec<u8>>,
    /// The time by which a file goes, or `None` where none goes for its age.
    pub now: Option<Timestamp>,
}

impl Asides<'_> {
    /// Sets aside as it came, for a home without a sanitizer.
    pub const UNSEARCHED: Asides<'static> = Asides {
        masks: &|bytes| Some(bytes.to_vec()),
        now: None,
    };

    /// Whether a text can be searched now.
    pub(super) fn open(&self) -> bool {
        (self.masks)(b"").is_some()
    }
}

/// What went from the folder of the unread of a harness, and what never came into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Gone {
    /// The files that went for their age or for the size of the folder.
    pub files: u64,
    /// Their bytes.
    pub bytes: u64,
    /// The torn frames and the files that could not be searched whole.
    pub torn: u64,
    /// Their bytes.
    pub torn_bytes: u64,
}

impl Gone {
    /// What the count beside `folder`, the folder of a harness, says, or nothing where there is
    /// none of this build.
    pub fn read(folder: &Path) -> Self {
        let text = read_own(&count_of(folder), COUNT_MOST).unwrap_or_default();
        Self::of(&String::from_utf8_lossy(&text)).unwrap_or_default()
    }

    fn of(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        if words.next() != Some(FIRST) {
            return None;
        }
        let mut next = || words.next()?.parse().ok();
        Some(Self {
            files: next()?,
            bytes: next()?,
            torn: next()?,
            torn_bytes: next()?,
        })
    }

    fn add(&mut self, other: Self) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.torn += other.torn;
        self.torn_bytes += other.torn_bytes;
    }
}

/// Whether the count at `path` is one of this build.
pub(super) fn is_count(path: &Path) -> bool {
    read_own(path, COUNT_MOST).is_ok_and(|text| Gone::of(&String::from_utf8_lossy(&text)).is_some())
}

/// The count beside the folder of a harness.
fn count_of(folder: &Path) -> PathBuf {
    let harness = folder.file_name().unwrap_or_default().to_string_lossy();
    folder.with_file_name(format!("{harness}.{COUNT}"))
}

/// Counts `gone` for the harness of `folder` and in `drained`. A count that the system does not let
/// the drain write now is less by it, and no error: the line of the pass holds it all the same.
fn counted(folder: &Path, gone: Gone, drained: &mut Drained) {
    drained.gone.add(gone);
    let mut count = Gone::read(folder);
    count.add(gone);
    let Gone {
        files,
        bytes,
        torn,
        torn_bytes,
    } = count;
    let text = format!("{FIRST} {files} {bytes} {torn} {torn_bytes}\n");
    let _ = write_own(&count_of(folder), text.as_bytes());
}

/// Counts `bytes` torn bytes of the harness of `folder`, which nothing keeps. The caller holds the
/// lock of [`SEGMENTS`], as it does for all that writes here.
pub(super) fn torn(folder: &Path, bytes: u64, drained: &mut Drained) {
    let gone = Gone {
        torn: 1,
        torn_bytes: bytes,
        ..Gone::default()
    };
    counted(folder, gone, drained);
}

/// Sets `bytes`, a hook of the harness of `folder` that is refused, aside under `name` once they are
/// searched, and gives the file that it wrote: they stay where they are while nothing can search them,
/// and where the folder of the unread is a link.
pub(super) fn set(
    folder: &Path,
    name: &str,
    bytes: &[u8],
    asides: &Asides<'_>,
) -> io::Result<Option<PathBuf>> {
    if !is_own(folder) {
        return Ok(None);
    }
    let Some(masked) = (asides.masks)(bytes) else {
        return Ok(None);
    };
    // The search takes its time, in which a link may come into that place.
    if !is_own(folder) {
        return Ok(None);
    }
    let unread = folder.join(UNREAD);
    make_own_folder(&unread)?;
    let aside = unused(&unread, &format!("{MASKED}{name}"))?;
    write_own(&aside, &masked)?;
    // It lies there since the time of the pass, by whose clock it goes. Where the system does not
    // take that, its own time stands.
    if let Some(now) = asides.now {
        lies_since(&aside, time_of(now));
    }
    Ok(Some(aside))
}

/// The time `now` as a file bears it.
fn time_of(now: Timestamp) -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(u64::try_from(now.unix_millis()).unwrap_or(0))
}

/// Has the file at `path` bear the time `since`, where the system takes that. A link keeps its own, since
/// what it leads to would bear it.
fn lies_since(path: &Path, since: SystemTime) {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return;
    }
    let file = File::options().write(true).open(path);
    let _ = file.and_then(|file| file.set_modified(since));
}

/// Sets the file of the spool at `file` aside, or counts it as one that cannot be searched whole. It
/// stays where it is while nothing can search it, where the folder of the unread is a link, and where
/// the system does not let the drain read it, write the searched one or remove the file now, which `drained`
/// then says.
pub(super) fn file(file: &Path, asides: &Asides<'_>, drained: &mut Drained) {
    let Some(folder) = file.parent() else {
        return;
    };
    let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
    let refused = |drained: &Drained| drained.left.len() + drained.kept.len();
    let before = refused(drained);
    if is_own(folder) && searched(file, folder, asides, drained) {
        drained.unread += 1;
    } else if refused(drained) == before && fs::symlink_metadata(file).is_ok() {
        drained.stay += 1;
    }
    #[cfg(test)]
    if !file.exists() {
        super::testing::left(file);
    }
}

/// Moves the file at `file` into the folder of the unread of `folder` as a searched one, and says
/// whether it did. Where the system does not let the drain remove the file now, as one that another
/// program holds open, it stays where it is and the searched one goes again, so that the passes make no
/// copy after the other. It stays as well where the system does not let the drain write the searched one,
/// as in a folder of the unread that it does not let it enter.
fn searched(file: &Path, folder: &Path, asides: &Asides<'_>, drained: &mut Drained) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let aside = match read(file) {
        Ok(bytes) => match set(folder, &name, &bytes, asides) {
            Ok(Some(aside)) => Some(aside),
            Ok(None) => return false,
            Err(error) => {
                drained.kept.push((file.to_owned(), error.kind()));
                return false;
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => return false,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => None,
        Err(error) => {
            drained.left.push((file.to_owned(), error.kind()));
            return false;
        }
    };
    let bytes = fs::symlink_metadata(file).map_or(0, |metadata| metadata.len());
    if let Err(error) = let_go(file, folder) {
        // The copy that the drain made just now goes. Where it does not, it goes with its time.
        if let Some(aside) = &aside {
            let _ = removed(aside);
        }
        drained.kept.push((file.to_owned(), error.kind()));
        return false;
    }
    if aside.is_none() {
        torn(folder, bytes, drained);
    }
    aside.is_some()
}

/// Does in the folder of the unread of each harness of `home` what a pass does there: searches what
/// an earlier build set aside, and removes what lies there too long or is too much. One that the system
/// does not let the pass read now is left to a later pass, which `drained` then says, and the pass goes
/// on to the others.
pub(super) fn tidied(home: &Path, asides: &Asides<'_>, drained: &mut Drained) -> io::Result<()> {
    let folders = match listed(&home.join(SPOOL)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        folders => folders?,
    };
    for folder in folders {
        let folder = folder?;
        if !folder.file_name().to_str().is_some_and(plain) || !folder.file_type()?.is_dir() {
            continue;
        }
        let folder = folder.path();
        // The pass left the folder whole, and named it.
        if drained.left.iter().any(|(file, _)| *file == folder) {
            continue;
        }
        let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
        let tidied =
            earlier(&folder, asides, drained).and_then(|()| ended(&folder, asides.now, drained));
        if let Err(error) = tidied {
            drained.left.push((folder.join(UNREAD), error.kind()));
        }
    }
    Ok(())
}

/// Searches each file that an earlier build set aside in the folder of the unread of `folder`, once
/// something can.
fn earlier(folder: &Path, asides: &Asides<'_>, drained: &mut Drained) -> io::Result<()> {
    if !asides.open() {
        return Ok(());
    }
    for Lies { path, bytes, .. } in lying(folder)? {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with(MASKED) {
            continue;
        }
        if name.ends_with(&format!(".{TORN}")) {
            match let_go(&path, folder) {
                Ok(()) => torn(folder, bytes, drained),
                Err(error) => drained.left.push((path, error.kind())),
            }
        } else {
            searched(&path, folder, asides, drained);
        }
    }
    Ok(())
}

/// Removes from the folder of the unread of `folder` each file that lies there for more than
/// [`KEPT_DAYS`] at `now`, and the oldest of the others while they hold more than [`MOST`].
fn ended(folder: &Path, now: Option<Timestamp>, drained: &mut Drained) -> io::Result<()> {
    let mut files = lying(folder)?;
    if let Some(now) = now.map(time_of) {
        for ahead in files.iter().filter(|file| file.since > now) {
            lies_since(&ahead.path, now);
        }
    }
    files.sort_by(|one, other| (one.since, &one.path).cmp(&(other.since, &other.path)));
    let takes = |bytes: u64| bytes.max(LEAST);
    let mut held: u64 = files.iter().map(|file| takes(file.bytes)).sum();
    let mut gone = Gone::default();
    for Lies { path, bytes, since } in files {
        let old = now.is_some_and(|now| lies_too_long(since, now));
        if !old && held <= MOST {
            break;
        }
        held -= takes(bytes);
        // One that the system does not let the pass remove now goes with a later one.
        if let_go(&path, folder).is_ok() {
            gone.files += 1;
            gone.bytes += bytes;
        }
    }
    if gone.files > 0 {
        counted(folder, gone, drained);
    }
    Ok(())
}

/// What went back from the folders of the unread into the spool ([`put_back`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Back {
    /// The hooks that went back.
    pub hooks: u64,
    /// Those that could not now: the spool has no room for them, or the system did not let them be moved.
    pub left: u64,
}

/// Moves back into the spool of `home` each frame that a daemon of an earlier build set aside for a bit of its
/// flags that it did not know, and that this build reads (the module doc). The files of the harness then hold no
/// more than `bound`, as after a writer.
///
/// # Errors
///
/// Why a folder of the spool does not list.
pub fn put_back(home: &Path, bound: &Bound) -> io::Result<Back> {
    let mut back = Back::default();
    let folders = match listed(&home.join(SPOOL)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(back),
        folders => folders?,
    };
    for folder in folders {
        let folder = folder?;
        if !folder.file_name().to_str().is_some_and(plain) || !folder.file_type()?.is_dir() {
            continue;
        }
        let folder = folder.path();
        let _lock = SEGMENTS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut held = bytes_of(&folder)?;
        for Lies { path, bytes, .. } in lying(&folder)? {
            let is_a_hook = path.extension().is_some_and(|ending| ending == ENDING);
            if !is_a_hook || !read_own(&path, FRAME_MOST).is_ok_and(|frame| is_read_since(&frame)) {
                continue;
            }
            let holds = held.saturating_add(bytes);
            if holds <= bound.bytes && moved_back(&path, &folder).is_ok() {
                held = holds;
                back.hooks += 1;
            } else {
                back.left += 1;
            }
        }
    }
    Ok(back)
}

/// Moves `file`, a whole frame in the folder of the unread of `folder`, to the name of a new segment there. It
/// fails as [`let_go`] does. The caller holds the lock of [`SEGMENTS`].
fn moved_back(file: &Path, folder: &Path) -> io::Result<()> {
    if !is_own(folder) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    held_by_none(file)?;
    #[cfg(test)]
    tests::held(file)?;
    fs::rename(file, new_segment(folder)?)
}

/// Whether what lies there `since` lies there for more than [`KEPT_DAYS`] at `now`. A clock that was
/// set back makes nothing old.
fn lies_too_long(since: SystemTime, now: Timestamp) -> bool {
    let since = since.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    });
    now.unix_millis().saturating_sub(since) > KEPT_DAYS * 24 * 60 * 60 * 1000
}

/// A file of the folder of the unread.
struct Lies {
    path: PathBuf,
    bytes: u64,
    /// When it was written there.
    since: SystemTime,
}

/// The files of the folder of the unread of `folder`, none where there is no such folder and where it is
/// a link.
fn lying(folder: &Path) -> io::Result<Vec<Lies>> {
    if !is_own(folder) {
        return Ok(Vec::new());
    }
    let files = match listed(&folder.join(UNREAD)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };
    let mut lying = Vec::new();
    for file in files {
        let file = file?;
        // One that went meanwhile lies there no more.
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if metadata.is_dir() {
            continue;
        }
        lying.push(Lies {
            path: file.path(),
            bytes: metadata.len(),
            since: metadata.modified()?,
        });
    }
    Ok(lying)
}

/// Reads the file of the spool or of the folder of the unread at `file`, the user's own, whole.
fn read(file: &Path) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    tests::unreadable()?;
    read_own(file, SEGMENT_MOST)
}

/// Removes `file`, which lies in the spool or in the folder of the unread of `folder`, where it is
/// there. It fails where that folder is a link, and where another program has the file open or holds it
/// under an oplock, for which the removal would wait under the lock of [`SEGMENTS`].
fn let_go(file: &Path, folder: &Path) -> io::Result<()> {
    if !is_own(folder) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    held_by_none(file)?;
    removed(file)
}

/// Removes a file, where it is there.
pub(super) fn removed(file: &Path) -> io::Result<()> {
    #[cfg(test)]
    tests::held(file)?;
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
