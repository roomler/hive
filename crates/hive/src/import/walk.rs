//! The transcripts under a folder: every file whose name is that of a transcript of the harness,
//! at any depth, with what it is of.
//!
//! The walk of the import goes through handles ([`super::handle`]). The listed folder is opened by
//! its path and judged on its handle, and its way by its path ([`folders::own_listed`]); and the
//! folder that the path leads to after the judgement of the way must be the one that the handle
//! holds, by its identity ([`listed`]). Under it the walk reads the names of a folder through the
//! handle of the folder and opens each entry relative to that handle, by its name alone and as
//! itself: a link, a junction or another reparse point is passed over as itself and never followed,
//! so a folder that links to itself or to a folder outside ends no walk and adds nothing twice, a
//! folder made a junction after the listing is passed over, and a transcript is found where it lies
//! and through no other name. Whatever is neither a folder nor a plain file is passed over too, and
//! a FIFO holds no open.
//!
//! Each folder under the listed folder is judged on the handle through which the walk lists it, by
//! the rule of a folder to import ([`folders::own_open`]): the user's own or the system's, and no
//! other account may write into it; and on Windows no other account holds a right of a folder that
//! changes where its path leads. A folder that fails, as one that takes an ACL from a folder above,
//! one that another user may write and a mount, is passed over with everything under it, and the
//! walk gives it with its refusal ([`Walked::refused`]). Each transcript comes with its identity,
//! its length and the identities of the folders above it. The walk of the importer leaves the
//! judgement of a transcript to its read, on the handle that reads it ([`super::importer`]), which
//! the importer opens again as itself and reads only where it holds the file of that identity; the
//! walk of `hive import transcripts` judges each transcript on the handle that it opens, by the
//! same rule, and gives one that fails with its refusal ([`Walked::refused_transcripts`]);
//! [`Judged`] says which of the two a walk does.
//!
//! The walk takes the files of a folder before its folders, each in the order of their names, so
//! two walks of one tree give one order, and the transcript of a session comes before those of its
//! workers. It holds the handle of each folder on its way down while it opens what lies in it, and
//! no other: the handle of a folder is closed as soon as the last of its folders is opened, so a
//! rename of a folder that the walk holds can fail on Windows for that time alone.
//!
//! What the walk finds and cannot open, list or judge fails closed. A folder that does not open,
//! for any cause but that it is not there, is refused, as the judgement refuses a folder that
//! another account may write: one that the system does not let the user open to list it, by its
//! mode or by an entry of its DACL, and on Windows one that another program holds open sharing
//! nothing or under an oplock. The walk looks at it for its identity and its owner alone
//! ([`Handle::glimpse`]), which no share mode and no oplock stops, and gives it with no identity
//! where even that look fails. So is a folder whose identity, judgement or names do not read. A
//! transcript that does not open, or whose identity or length does not read, is refused the same
//! way ([`Walked::refused_transcripts`]), and a file of another name under a marked folder that does
//! not open is given as unread with the folders above it ([`Walked::unread`]), so that a marked
//! folder keeps its mark while anything under it was not read.
//!
//! A transcript that another program holds, so that it does not open to be read
//! ([`super::handle::held`]), is no such case in the walk of the importer. That says nothing of who
//! may write it, and its rights read beside the program that holds it ([`Handle::beside`]). So the
//! walk gives it as any other, and the importer judges it and leaves it for a later tick
//! ([`super::importer`], The read). One whose rights do not read, as under an oplock, is refused.
//!
//! A folder that another program holds is refused as well, as nothing under it can be looked at
//! meanwhile, a right of another account among that. But the walk says of it whether nobody but a
//! program of the user or of the system can be the one that holds it ([`Walked::held`]): its
//! judgement passes beside that program ([`Handle::beside`]), that of its way as well for a listed
//! folder, and no other account has a right by which it could hold it
//! ([`Handle::others_may_hold`]). The importer waits for such a folder ([`super::importer`], A folder
//! that another program holds).
//!
//! Where an open, a listing or a judgement fails because the system has no more open files or
//! memory for the process ([`super::handle::wanting`]), nothing is refused and nothing is unread:
//! the walk ends there with that error ([`Walked::wanting`], [`Looked::Wanting`]), and what it did
//! not reach is not known.
//!
//! Under the folders that the importer has marked, which it gives the walk by their identities, the
//! walk reads the owner of each transcript, and gives each plain file of another name with its
//! identity and its owner ([`Walked::others`]): a mark goes from a folder to each file of the user
//! under it, whatever its name. A folder whose names do not read is not entered
//! ([`Walked::entered`]).
//!
//! The walk for one path ([`down`]) goes to one file whose path under a listed folder is known, as
//! the walk for the tree goes to each: the listed folder and its way judged, and each folder of the
//! path opened relative to the one above it, as itself, and judged before it is entered. It lists
//! no folder and holds the handle of one alone while it opens what lies in it. A name of the path
//! that the walk for the tree would pass over, as a link, ends it.
//!
//! The walk for a few sessions ([`alone`]) goes to their files under a folder that is not listed: it
//! reads the names in each folder right under it, as the harness lays its transcripts out, enters and
//! judges those alone in which a file bears the name of one of the sessions, and opens that file, and the
//! files of its workers in the folder of the session beside it, and no other. The names of the rest go no
//! further, and nothing is said of a folder that holds none of them. One whose names do not read may hold
//! one of them, so it is refused and said as under a listed folder.
//!
//! The judgements keep the answers of their looks over the accounts in the [`folders::Looks`] of
//! the walk, so a walk makes one look for a group and not one for each folder or file. The census
//! of `hive import check`, which imports nothing, walks every folder by its path and takes every
//! transcript ([`every`]), one that another account may write as well: it prints shapes and counts
//! of lines, and nothing that it reads goes into the log.
//!
//! A link is any entry that the system marks as one: a link of the system on every system, and a
//! junction on Windows. A name that is not UTF-8 is no name of a transcript.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::transcript::file::{self, Of};
use hive_core::id::ExternalId;

use super::folders::{self, Looks};
use super::handle::{Handle, Hint, Identity, Kind, Opened, copied, held, wanting};

/// What the judgement of a handle is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    /// The listed folder.
    Listed,
    /// A folder under the listed folder, which the walk enters where it passes.
    Folder,
    /// A transcript that a walk found, where the walk judges each.
    Transcript,
    /// A transcript that the importer reads, judged on the handle that reads it before its first
    /// read.
    Read,
    /// A transcript that the importer read, judged on the handle that read it after each read.
    After,
}

/// The judgement of what a walk and a read open: the system's, by the rules of [`folders`] with the
/// looks over the accounts that a [`Looks`] keeps, or a test's own, which plays the rights of
/// another account over a tree of its own.
pub trait Judge {
    /// The way to the listed folder `folder`, judged by its path: the folder itself, every folder
    /// above it and each entry of the way to it ([`folders::own_listed`]).
    fn way(&self, folder: &Path) -> io::Result<()>;

    /// The judgement of the handle `handle` of what lies at `path`, by the rule of `what`: the
    /// error `PermissionDenied` where it refuses, and any other error where the judgement does not
    /// read.
    fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()>;

    /// Whether the user or the system owns what the handle `handle` holds at `path`, which the
    /// importer marks and another account's it does not ([`Handle::owned`]). An owner that does not
    /// read counts as the user's, the side on which a mark is set.
    fn owned(&self, handle: &Handle, path: &Path) -> bool {
        let _ = path;
        handle.owned().unwrap_or(true)
    }

    /// Whether the user or the system owns the folder or the file of `kind` at `path` that does
    /// not open, where a look at it read its owner as `own` ([`Handle::glimpse`]). An owner that
    /// does not read counts as another account's for a folder, which is refused and not marked,
    /// and as the user's for a file, the side on which a mark is set, as [`Judge::owned`] counts it.
    fn glimpsed(&self, path: &Path, kind: Kind, own: Option<bool>) -> bool {
        let _ = path;
        own.unwrap_or(kind == Kind::File)
    }

    /// When the accounts that a judgement asks about the group of a file last changed, in
    /// nanoseconds since 1970 ([`folders::Users::accounts_changed`]), and `None` where that is not
    /// known.
    fn accounts_changed(&self) -> Option<u128> {
        None
    }

    /// The walk of every listed folder of a tick is done, and no transcript is read yet: nothing,
    /// where the system judges. A test acts there on the tree, as another account may between the
    /// walk and the reads.
    fn walked(&self) {}
}

impl Judge for Looks {
    fn way(&self, folder: &Path) -> io::Result<()> {
        folders::own_listed(folder, self)
    }

    fn judge(&self, handle: &Handle, _path: &Path, what: What) -> io::Result<()> {
        match what {
            What::Listed => handle.judge_listed(self),
            What::Folder | What::Transcript | What::Read | What::After => handle.judge(self),
        }
    }

    #[cfg(unix)]
    fn accounts_changed(&self) -> Option<u128> {
        folders::Users::accounts_changed(self)
    }
}

/// One transcript that a walk found, whose handle passed its judgement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// Where the file lies. It stays in the daemon and is never written to the log.
    pub path: PathBuf,
    /// What the file is of, from its name.
    pub of: Of,
    /// The identity of the file.
    pub identity: Identity,
    /// Its length when the walk found it.
    pub length: u64,
    /// The identities of the folders above it, from the listed folder to the one that holds it.
    pub above: Vec<Identity>,
    /// Whether the user or the system owns it, where the walk found it under a folder of the
    /// marked ones that it was given ([`listed`]), and `None` elsewhere.
    pub own: Option<bool>,
}

/// A plain file of any other name than a transcript's, which the walk found under a folder of the
/// marked ones that it was given ([`listed`]): it may get the mark of that folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Other {
    /// The identity of the file.
    pub identity: Identity,
    /// The identities of the folders above it, from the listed folder to the one that holds it.
    pub above: Vec<Identity>,
    /// Whether the user or the system owns it.
    pub own: bool,
}

/// A folder or a transcript under a listed folder that the judgement of its handle refused, or
/// that does not open or read (the module doc).
#[derive(Debug)]
pub struct Refused {
    /// Where it lies.
    pub path: PathBuf,
    /// Its identity, where its handle or a look at it read it.
    pub identity: Option<Identity>,
    /// The identities of the folders above it, from the listed folder to the one that holds it.
    pub above: Vec<Identity>,
    /// Whether the user or the system owns it.
    pub own: bool,
    /// Why it is refused.
    pub error: io::Error,
}

/// Whether a walk judges each transcript that it finds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Judged {
    /// Each on the handle that the walk opens, as `hive import transcripts` counts them.
    Each,
    /// None: the importer judges a transcript on the handle that reads it, at its read.
    AtTheRead,
}

/// What a walk found under a listed folder.
#[derive(Debug, Default)]
pub struct Walked {
    /// The transcripts that the walk found, in its order, whose handles passed their judgement
    /// where the walk judges them.
    pub found: Vec<Found>,
    /// The files of other names under the marked folders that did not open or whose identity did
    /// not read, and a file where the listing gave a folder that did not open, each with the
    /// folders above it and why.
    pub unread: Vec<Unread>,
    /// The folders under it that the judgement of their handles refused, or that did not open or
    /// read: the walk passed each over with everything under it.
    pub refused: Vec<Refused>,
    /// The identities of the folders among the refused ones that did not open as a program holds
    /// them, which nobody but one of the user or of the system can be (the module doc).
    pub held: BTreeSet<Identity>,
    /// The transcripts under it that did not open or read, and those that the judgement of their
    /// handles refused, where the walk judges them.
    pub refused_transcripts: Vec<Refused>,
    /// The folders that the walk entered and whose names it read, by their identities, in its
    /// order: the listed folder first.
    pub entered: Vec<Identity>,
    /// The folders under which the walk for a few sessions passed something over ([`alone`]), by their
    /// identities.
    pub passed_over: BTreeSet<Identity>,
    /// The plain files of other names under the marked folders that the walk was given.
    pub others: Vec<Other>,
    /// Why the walk ended early, where the system had no more open files or memory for the process:
    /// what else lies under the listed folder is not known.
    pub wanting: Option<io::Error>,
}

/// A file under a listed folder that the walk found and did not read.
#[derive(Debug)]
pub struct Unread {
    /// Where it lies.
    pub path: PathBuf,
    /// The identities of the folders above it, from the listed folder to the one that holds it.
    pub above: Vec<Identity>,
    /// Why.
    pub error: io::Error,
}

/// What a look at a listed folder found.
#[derive(Debug)]
pub enum Looked {
    /// It is not there, a folder above it went while its way was judged, or its path led to another
    /// folder after the judgement of its way.
    Unread(io::Error),
    /// It is refused whole: by the judgement of its handle or of its way, or as it does not open,
    /// or its identity, its judgement or its names do not read.
    Refused {
        /// The identity of the folder that its handle holds, where it opened as a folder.
        identity: Option<Identity>,
        /// Whether the user or the system owns it, where it opened as a folder.
        own: bool,
        /// Whether nobody but a program of the user or of the system can be the one that holds it (the
        /// module doc).
        held: bool,
        /// Why.
        error: io::Error,
    },
    /// The system had no more open files or memory for the process before the walk began: nothing
    /// is known of it.
    Wanting(io::Error),
    /// It was walked.
    Walked {
        /// Its identity.
        identity: Identity,
        /// What the walk under it found.
        walked: Walked,
    },
}

/// The look of the importer at the listed folder `folder`: its handle, opened as
/// [`Handle::listed`] opens it, and judged; its way, judged by its path; and where both pass and
/// the folder that the path leads to after the judgement of the way is the folder that the handle
/// holds, the walk under it through handles, with `judge` judging each folder, and each transcript
/// where `judged` asks it. Under a folder of `marked`, by its identity, the walk reads the owner
/// of each transcript, and gives each plain file of another name as well ([`Walked::others`]). A
/// folder that does not open, for any cause but that it is not there, is refused with what a look
/// at it finds ([`Handle::glimpse_listed`]): a junction at the listed path on Windows with no
/// identity. So is one whose identity, judgement, way or names do not read.
pub fn listed(
    folder: &Path,
    judge: &dyn Judge,
    judged: Judged,
    marked: &BTreeSet<Identity>,
) -> Looked {
    looked(folder, (judge, judged), marked, None)
}

/// The look of the importer at the transcripts of `sessions` alone under the folder `folder`, which is
/// not listed and is held to the rule of a listed one (the module doc), and at those of their workers.
pub fn alone(
    folder: &Path,
    sessions: &BTreeSet<ExternalId>,
    judge: &dyn Judge,
    marked: &BTreeSet<Identity>,
) -> Looked {
    looked(folder, (judge, Judged::AtTheRead), marked, Some(sessions))
}

/// The look of [`listed`], or that of [`alone`] where `only` names the sessions.
fn looked(
    folder: &Path,
    (judge, judged): (&dyn Judge, Judged),
    marked: &BTreeSet<Identity>,
    only: Option<&BTreeSet<ExternalId>>,
) -> Looked {
    let (handle, identity) = match top(folder, judge) {
        Ok(top) => top,
        Err(Shut::Unread(error)) => return Looked::Unread(error),
        Err(Shut::Wanting(error)) => return Looked::Wanting(error),
        Err(Shut::Refused {
            identity,
            own,
            held,
            error,
        }) => {
            return Looked::Refused {
                identity,
                own,
                held,
                error,
            };
        }
    };
    let mut walked = under(handle, folder, identity, (judge, judged), (marked, only));
    // A listed folder whose names do not read is refused whole.
    if let Some(at) = walked
        .refused
        .iter()
        .position(|refused| refused.above.is_empty())
    {
        let top = walked.refused.remove(at);
        return Looked::Refused {
            identity: top.identity,
            own: top.own,
            held: false,
            error: top.error,
        };
    }
    Looked::Walked { identity, walked }
}

/// Why no walk goes under a listed folder, as [`Looked`] says it.
enum Shut {
    /// [`Looked::Unread`].
    Unread(io::Error),
    /// [`Looked::Wanting`].
    Wanting(io::Error),
    /// [`Looked::Refused`].
    Refused {
        identity: Option<Identity>,
        own: bool,
        held: bool,
        error: io::Error,
    },
}

/// The identity of the folder at `path` that did not open with `error`, where nobody but a program
/// of the user or of the system can be the one that holds it (the module doc): a program holds it,
/// no other account could hold what `beside` opens beside that program, and `judge` passes it, so the
/// user or the system owns it. `above` holds the folder above it; where that is `None` it is a listed
/// folder, whose way is judged as well. `None` where any of these does not pass or does not read. That
/// the system has no more open files or memory for the look says nothing of the folder, and is the
/// error. The walk asks it of a folder, and the read of a transcript of the folder that holds it
/// ([`super::importer`], The read).
pub(super) fn held_by_the_user(
    (path, error): (&Path, &io::Error),
    beside: impl FnOnce() -> io::Result<Handle>,
    above: Option<&Handle>,
    judge: &dyn Judge,
) -> io::Result<Option<Identity>> {
    if !held(error) {
        return Ok(None);
    }
    let look = || {
        let folder = beside()?;
        if folder.others_may_hold(above)? {
            return Ok(None);
        }
        if above.is_some() {
            judge.judge(&folder, path, What::Folder)?;
        } else {
            judge.judge(&folder, path, What::Listed)?;
            judge.way(path)?;
        }
        folder.identity().map(Some)
    };
    match look() {
        Err(again) if wanting(&again) => Err(again),
        looked => Ok(looked.unwrap_or(None)),
    }
}

/// The listed folder `folder`, held open with its identity where a walk may go under it, as
/// [`listed`] says of the folder and its way.
fn top(folder: &Path, judge: &dyn Judge) -> Result<(Handle, Identity), Shut> {
    let handle = match Handle::listed(folder) {
        Ok(handle) => handle,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Shut::Unread(error)),
        Err(error) if wanting(&error) => return Err(Shut::Wanting(error)),
        Err(error) => {
            let beside = || Handle::listed_beside(folder);
            match held_by_the_user((folder, &error), beside, None, judge) {
                Ok(None) => {}
                Ok(identity) => {
                    return Err(Shut::Refused {
                        identity,
                        own: true,
                        held: true,
                        error,
                    });
                }
                Err(again) => return Err(Shut::Wanting(again)),
            }
            // Looked at for its identity and its owner alone, and refused.
            let glimpse = match Handle::glimpse_listed(folder) {
                Err(again) if again.kind() == io::ErrorKind::NotFound => {
                    return Err(Shut::Unread(error));
                }
                Err(again) if wanting(&again) => return Err(Shut::Wanting(again)),
                glimpse => glimpse.ok(),
            };
            return Err(Shut::Refused {
                held: false,
                identity: glimpse.map(|glimpse| glimpse.identity),
                own: judge.glimpsed(
                    folder,
                    Kind::Folder,
                    glimpse.and_then(|glimpse| glimpse.own),
                ),
                error,
            });
        }
    };
    let identity = match handle.identity() {
        Ok(identity) => identity,
        Err(error) if wanting(&error) => return Err(Shut::Wanting(error)),
        Err(error) => {
            return Err(Shut::Refused {
                identity: None,
                own: judge.glimpsed(folder, Kind::Folder, None),
                held: false,
                error,
            });
        }
    };
    let refused = |error| {
        if wanting(&error) {
            return Shut::Wanting(error);
        }
        Shut::Refused {
            identity: Some(identity),
            own: judge.owned(&handle, folder),
            held: false,
            error,
        }
    };
    if let Err(error) = judge.judge(&handle, folder, What::Listed) {
        return Err(refused(error));
    }
    match judge.way(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Shut::Unread(error)),
        Err(error) => return Err(refused(error)),
    }
    // The way that was judged leads to the folder that the handle holds.
    match Handle::listed(folder).and_then(|again| again.identity()) {
        Ok(again) if again == identity => Ok((handle, identity)),
        Ok(_) => Err(Shut::Unread(io::Error::other(
            "another folder came to its path while its way was judged",
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(Shut::Unread(error)),
        Err(error) => Err(refused(error)),
    }
}

/// What the walk for one path came to ([`down`]).
#[derive(Debug)]
pub(super) enum Down {
    /// The plain file at the path, held open as itself and not judged: whoever reads it judges it.
    File(Handle),
    /// No file there: a name of the path is not there, or is one that the walk for the tree passes
    /// over or takes for another thing, as a link in the place of a folder or of the file.
    Absent,
    /// The listed folder, a folder of the path or the file does not open, or a judgement of a
    /// folder refused it or does not read. An error that says that the system had no more open
    /// files or memory ([`super::handle::wanting`]), or that another program holds one of them
    /// ([`super::handle::held`]), refuses nothing: whoever asked asks again.
    Unopened(io::Error),
}

/// The walk for the one path `path` under the listed folder `folder` (the module doc), with
/// `judge` judging the listed folder, its way and each folder of the path.
pub(super) fn down(folder: &Path, path: &Path, judge: &dyn Judge) -> Down {
    let mut handle = match top(folder, judge) {
        Ok((handle, _)) => handle,
        Err(Shut::Refused { error, .. } | Shut::Wanting(error)) => return Down::Unopened(error),
        Err(Shut::Unread(_)) => return Down::Absent,
    };
    let mut at = folder.to_owned();
    let mut names = path.iter().peekable();
    while let Some(name) = names.next() {
        at.push(name);
        let opened = match handle.open(name) {
            Ok(opened) => opened,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Down::Absent,
            Err(error) => return Down::Unopened(error),
        };
        match (opened, names.peek()) {
            (Opened::Folder(folder), Some(_)) => {
                if let Err((_, error)) = passes(&folder, &at, judge) {
                    return Down::Unopened(error);
                }
                handle = folder;
            }
            (Opened::File(file), None) => return Down::File(file),
            _ => return Down::Absent,
        }
    }
    Down::Absent
}

/// The identity of the folder under a listed folder that `handle` holds at `path`, where a walk may
/// enter it: its identity reads and its judgement passes. Otherwise why it is refused, with its
/// identity where that reads.
fn passes(
    handle: &Handle,
    path: &Path,
    judge: &dyn Judge,
) -> Result<Identity, (Option<Identity>, io::Error)> {
    let identity = handle.identity().map_err(|error| (None, error))?;
    match judge.judge(handle, path, What::Folder) {
        Ok(()) => Ok(identity),
        Err(error) => Err((Some(identity), error)),
    }
}

/// The transcripts under `folder`, as `hive import transcripts` counts them: the folder opened as
/// [`listed`] opens it, and the walk under it through handles, which judges each folder that it
/// would enter and each transcript that it finds, with the looks over the accounts that `looks`
/// keeps. A folder that cannot itself be opened is the error; the judgement of `folder` itself is
/// the caller's. A walk that ended early for want of open files or memory is the error of it.
pub fn transcripts(folder: &Path, looks: &Looks) -> io::Result<Walked> {
    let handle = Handle::listed(folder)?;
    let identity = handle.identity()?;
    let mut walked = under(
        handle,
        folder,
        identity,
        (looks, Judged::Each),
        (&BTreeSet::new(), None),
    );
    match walked.wanting.take() {
        Some(error) => Err(error),
        None => Ok(walked),
    }
}

/// A folder on the way down of a walk: its handle, its path, the identities of the folders from
/// the listed folder to it, and the names of its folders that the walk has yet to enter.
struct Level {
    /// The handle of the folder.
    handle: Handle,
    /// Its path.
    path: PathBuf,
    /// The identities of the folders from the listed folder to it.
    above: Vec<Identity>,
    /// The names of the folders in it that wait, in the order of their names.
    folders: std::vec::IntoIter<OsString>,
}

impl Looked {
    /// Every identity that the look read, each folder above another among them.
    pub(super) fn identities(&self) -> BTreeSet<Identity> {
        let mut read = BTreeSet::new();
        match self {
            Self::Walked { identity, walked } => {
                read.insert(*identity);
                read.extend(walked.entered.iter().copied());
                for found in &walked.found {
                    read.insert(found.identity);
                    read.extend(found.above.iter().copied());
                }
                for other in &walked.others {
                    read.insert(other.identity);
                    read.extend(other.above.iter().copied());
                }
                for refused in walked.refused.iter().chain(&walked.refused_transcripts) {
                    read.extend(refused.identity);
                    read.extend(refused.above.iter().copied());
                }
                for unread in &walked.unread {
                    read.extend(unread.above.iter().copied());
                }
            }
            Self::Refused { identity, .. } => read.extend(*identity),
            Self::Unread(_) | Self::Wanting(_) => {}
        }
        read
    }
}

/// The walk under the listed folder `folder`, whose handle is `handle` and identity `identity`,
/// with the owners and the files of other names under the folders of `marked`. Where `only` names
/// sessions, it goes to their files alone ([`alone`]).
fn under(
    handle: Handle,
    folder: &Path,
    identity: Identity,
    (judge, judged): (&dyn Judge, Judged),
    (marked, only): (&BTreeSet<Identity>, Option<&BTreeSet<ExternalId>>),
) -> Walked {
    let mut walked = Walked::default();
    let mut levels: Vec<Level> = Vec::new();
    if let Some(top) = level(
        handle,
        folder.to_owned(),
        vec![identity],
        (judge, judged, marked, only),
        &mut walked,
    ) {
        walked.entered.push(identity);
        levels.push(top);
    }
    while walked.wanting.is_none()
        && let Some(top) = levels.last_mut()
    {
        let Some(name) = top.folders.next() else {
            levels.pop();
            continue;
        };
        let path = top.path.join(&name);
        let above = top.above.clone();
        let opened = top.handle.open(&name);
        // Where nobody but a program of the user or of the system can hold it, it is given so.
        let held = match &opened {
            Err(error) => held_by_the_user(
                (&path, error),
                || top.handle.beside(&name, Kind::Folder),
                Some(&top.handle),
                judge,
            ),
            Ok(_) => Ok(None),
        };
        // Any other folder that does not open, for any cause but that it is not there, is looked at
        // for its identity and its owner alone, and refused.
        let glimpsed = match (&opened, &held) {
            (Err(error), Ok(None))
                if error.kind() != io::ErrorKind::NotFound && !wanting(error) =>
            {
                Some(top.handle.glimpse(&name, &path))
            }
            _ => None,
        };
        // The handle of a folder is closed as soon as the last of its folders is opened.
        if top.folders.as_slice().is_empty() {
            levels.pop();
        }
        let handle = match opened {
            Ok(Opened::Folder(handle)) => handle,
            Ok(Opened::File(file)) => {
                // A name that the listing gave as no file's, a file by the time it was opened.
                if above.iter().any(|folder| folder.among(marked)) {
                    other(&file, &path, above, judge, &mut walked);
                }
                continue;
            }
            Ok(Opened::Link | Opened::Other) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) if wanting(&error) => {
                walked.wanting = Some(error);
                continue;
            }
            Err(error) => {
                match held {
                    Ok(None) => {}
                    Ok(identity) => {
                        walked.held.extend(identity);
                        walked.refused.push(Refused {
                            path,
                            identity,
                            above,
                            own: true,
                            error,
                        });
                        continue;
                    }
                    Err(again) => {
                        walked.wanting = Some(again);
                        continue;
                    }
                }
                match glimpsed {
                    // A file where the listing gave a folder.
                    Some(Ok(glimpse)) if glimpse.kind == Kind::File => {
                        walked.unread.push(Unread { path, above, error });
                    }
                    Some(Ok(glimpse)) => walked.refused.push(Refused {
                        own: judge.glimpsed(&path, Kind::Folder, glimpse.own),
                        path,
                        identity: Some(glimpse.identity),
                        above,
                        error,
                    }),
                    Some(Err(again)) if again.kind() == io::ErrorKind::NotFound => {}
                    Some(Err(again)) if wanting(&again) => walked.wanting = Some(again),
                    Some(Err(_)) | None => walked.refused.push(Refused {
                        own: judge.glimpsed(&path, Kind::Folder, None),
                        path,
                        identity: None,
                        above,
                        error,
                    }),
                }
                continue;
            }
        };
        if above.len() == 1 && only.is_some_and(|only| holds_none(&handle, only)) {
            walked.passed_over.extend(above);
            continue;
        }
        // An identity that does not read, and a judgement that refuses or does not read, refuse the
        // folder.
        let identity = match passes(&handle, &path, judge) {
            Ok(identity) => identity,
            Err((_, error)) if wanting(&error) => {
                walked.wanting = Some(error);
                continue;
            }
            Err((identity, error)) => {
                let own = match identity {
                    Some(_) => judge.owned(&handle, &path),
                    None => judge.glimpsed(&path, Kind::Folder, None),
                };
                walked.refused.push(Refused {
                    path,
                    identity,
                    above,
                    own,
                    error,
                });
                continue;
            }
        };
        let mut inner = above;
        inner.push(identity);
        if let Some(next) = level(
            handle,
            path,
            inner,
            (judge, judged, marked, only),
            &mut walked,
        ) {
            walked.entered.push(identity);
            levels.push(next);
        }
    }
    walked
}

/// Whether the names of the folder that `handle` holds read, and none is that of the file of one of
/// `sessions`.
fn holds_none(handle: &Handle, sessions: &BTreeSet<ExternalId>) -> bool {
    let names = handle.names();
    names.is_ok_and(|names| !names.iter().any(|(name, _)| is_of(name, sessions)))
}

/// Whether `name` is that of the file of one of `sessions`.
fn is_of(name: &OsStr, sessions: &BTreeSet<ExternalId>) -> bool {
    let of = name.to_str().and_then(|name| file::of(name, None, None));
    matches!(of, Some(Of::Session { session }) if sessions.contains(&session))
}

/// Whether the walk for `sessions` goes on to the entry `name` of the folder at `path`, which lies `deep`
/// folders down, the top counted, and whose names are `there`: from the top to a folder, from there to the
/// file of a session and to the folder of that session beside it, and by that of its workers to their files.
fn leads_to(
    sessions: &BTreeSet<ExternalId>,
    (name, hint): (&OsStr, Hint),
    (path, deep): (&Path, usize),
    there: &BTreeSet<OsString>,
) -> bool {
    let may_be_folder = hint != Hint::Other;
    match deep {
        1 => may_be_folder && transcript_of(name, path).is_none(),
        2 => {
            let mut file = name.to_owned();
            file.push(file::ENDING);
            is_of(name, sessions)
                || may_be_folder && is_of(&file, sessions) && there.contains(&file)
        }
        3 => may_be_folder && name == file::WORKERS,
        _ => matches!(transcript_of(name, path), Some(Of::Worker { .. })),
    }
}

/// The level of the folder that `handle` holds at `path`, whose folders from the listed one to it
/// have the identities `above`: its names read through the handle, each transcript among them
/// opened, judged where the walk judges transcripts, and given in the order of the names, and its
/// folders left to the walk in the same order; under a folder of `marked`, each with its owner, and
/// each plain file of another name as well. `None` where its names do not read, and the folder is
/// refused, and where the walk ends early for want of open files or memory. Where `only` names sessions,
/// it gives of each folder what [`leads_to`] says.
fn level(
    handle: Handle,
    path: PathBuf,
    above: Vec<Identity>,
    (judge, judged, marked, only): (
        &dyn Judge,
        Judged,
        &BTreeSet<Identity>,
        Option<&BTreeSet<ExternalId>>,
    ),
    walked: &mut Walked,
) -> Option<Level> {
    let under_marked = above.iter().any(|folder| folder.among(marked));
    let mut names = match handle.names() {
        Ok(names) => names,
        Err(error) if wanting(&error) => {
            walked.wanting = Some(error);
            return None;
        }
        Err(error) => {
            let own = judge.owned(&handle, &path);
            let (itself, over) = above
                .split_last()
                .map_or((None, &[][..]), |(itself, over)| (Some(*itself), over));
            walked.refused.push(Refused {
                path,
                identity: itself,
                above: over.to_vec(),
                own,
                error,
            });
            return None;
        }
    };
    names.sort_by(|(one, _), (other, _)| one.cmp(other));
    if let Some(only) = only {
        let all = names.len();
        let there: BTreeSet<OsString> = names.iter().map(|(name, _)| name.clone()).collect();
        names.retain(|(name, hint)| leads_to(only, (name, *hint), (&path, above.len()), &there));
        if names.len() < all {
            walked.passed_over.extend(above.iter().copied());
        }
    }
    let mut folders = Vec::new();
    for (name, hint) in names {
        if walked.wanting.is_some() {
            return None;
        }
        match (transcript_of(&name, &path), hint) {
            (_, Hint::Folder) | (None, Hint::Unknown) => folders.push(name),
            (None, Hint::Other) if under_marked => match handle.open(&name) {
                Ok(Opened::File(file)) => {
                    other(&file, &path.join(&name), above.clone(), judge, walked)
                }
                Ok(Opened::Folder(_)) => folders.push(name),
                Ok(Opened::Link | Opened::Other) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) if wanting(&error) => walked.wanting = Some(error),
                Err(error) => walked.unread.push(Unread {
                    path: path.join(&name),
                    above: above.clone(),
                    error,
                }),
            },
            (None, Hint::Other) => {}
            (Some(of), Hint::Other | Hint::Unknown) => match handle.open(&name) {
                Ok(Opened::File(file)) => {
                    let own = under_marked.then(|| judge.owned(&file, &path.join(&name)));
                    transcript(
                        &file,
                        path.join(&name),
                        (of, own),
                        &above,
                        (judge, judged),
                        walked,
                    );
                }
                Ok(Opened::Folder(_)) => folders.push(name),
                Ok(Opened::Link | Opened::Other) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) if wanting(&error) => walked.wanting = Some(error),
                Err(error) if judged == Judged::AtTheRead && held(&error) => {
                    match handle.beside(&name, Kind::File) {
                        // Another program holds it: found as any other, and judged at its read.
                        Ok(file) => {
                            let own = under_marked.then(|| judge.owned(&file, &path.join(&name)));
                            transcript(
                                &file,
                                path.join(&name),
                                (of, own),
                                &above,
                                (judge, judged),
                                walked,
                            );
                        }
                        Err(again) if wanting(&again) => walked.wanting = Some(again),
                        Err(_) => {
                            let at = path.join(&name);
                            if unopened(&handle, (&name, at), &above, error, judge, walked) {
                                folders.push(name);
                            }
                        }
                    }
                }
                Err(error) => {
                    let at = path.join(&name);
                    if unopened(&handle, (&name, at), &above, error, judge, walked) {
                        folders.push(name);
                    }
                }
            },
        }
    }
    if walked.wanting.is_some() {
        return None;
    }
    if only.is_some() {
        // A folder that bears the name of a transcript is none, and holds none: what lies in it is passed over.
        let all = folders.len();
        folders.retain(|name| transcript_of(name, &path).is_none());
        if folders.len() < all {
            walked.passed_over.extend(above.iter().copied());
        }
    }
    Some(Level {
        handle,
        path,
        above,
        folders: folders.into_iter(),
    })
}

/// Looks at the entry `name` of the folder that `handle` holds, at `path` and under the folders
/// `above`, for its identity and its owner alone, where it bears the name of a transcript and did not
/// open with `error`, and gives it to what the walk refused. Whether it is a folder instead, for the
/// walk to enter.
fn unopened(
    handle: &Handle,
    (name, path): (&OsStr, PathBuf),
    above: &[Identity],
    error: io::Error,
    judge: &dyn Judge,
    walked: &mut Walked,
) -> bool {
    let (identity, own) = match handle.glimpse(name, &path) {
        Ok(glimpse) if glimpse.kind == Kind::Folder => return true,
        Ok(glimpse) => (Some(glimpse.identity), glimpse.own),
        Err(again) if again.kind() == io::ErrorKind::NotFound => return false,
        Err(again) if wanting(&again) => {
            walked.wanting = Some(again);
            return false;
        }
        Err(_) => (None, None),
    };
    walked.refused_transcripts.push(Refused {
        own: judge.glimpsed(&path, Kind::File, own),
        path,
        identity,
        above: above.to_vec(),
        error,
    });
    false
}

/// Gives the plain file of another name that `file` holds at `path`, under the folders `above`, to
/// what the walk found under a marked folder.
fn other(file: &Handle, path: &Path, above: Vec<Identity>, judge: &dyn Judge, walked: &mut Walked) {
    match file.identity() {
        Ok(identity) => walked.others.push(Other {
            identity,
            above,
            own: judge.owned(file, path),
        }),
        Err(error) if wanting(&error) => walked.wanting = Some(error),
        Err(error) => walked.unread.push(Unread {
            path: path.to_owned(),
            above,
            error,
        }),
    }
}

/// Gives the transcript of `of` that `file` holds at `path`, under the folders `above`, with its
/// owner `own` where the walk read it, to what the walk found, or, where its identity or its length
/// does not read, or the walk judges transcripts and the judgement refuses it or does not read, to
/// what it refused.
fn transcript(
    file: &Handle,
    path: PathBuf,
    (of, own): (Of, Option<bool>),
    above: &[Identity],
    (judge, judged): (&dyn Judge, Judged),
    walked: &mut Walked,
) {
    let identity = file.identity();
    let read = match &identity {
        Ok(identity) => file.length().map(|length| (*identity, length)),
        Err(error) => Err(copied(error)),
    };
    let (identity, length) = match read {
        Ok(read) => read,
        Err(error) if wanting(&error) => {
            walked.wanting = Some(error);
            return;
        }
        Err(error) => {
            let own = judge.owned(file, &path);
            walked.refused_transcripts.push(Refused {
                path,
                identity: identity.ok(),
                above: above.to_vec(),
                own,
                error,
            });
            return;
        }
    };
    let judgement = match judged {
        Judged::Each => judge.judge(file, &path, What::Transcript),
        Judged::AtTheRead => Ok(()),
    };
    match judgement {
        Ok(()) => walked.found.push(Found {
            path,
            of,
            identity,
            length,
            above: above.to_vec(),
            own,
        }),
        Err(error) if wanting(&error) => walked.wanting = Some(error),
        Err(error) => {
            let own = judge.owned(file, &path);
            walked.refused_transcripts.push(Refused {
                path,
                identity: Some(identity),
                above: above.to_vec(),
                own,
                error,
            });
        }
    }
}

/// What the entry `name` of the folder at `folder` is of, where its name is that of a transcript,
/// from its name and the names of the two folders above it.
pub(super) fn transcript_of(name: &OsStr, folder: &Path) -> Option<Of> {
    let name = name.to_str()?;
    if !name.ends_with(file::ENDING) {
        return None;
    }
    file::of(name, name_of(Some(folder)), name_of(folder.parent()))
}

/// What the census walk found under a folder.
#[derive(Debug, Default)]
pub struct Every {
    /// The transcripts, each with what it is of, in the order of the walk.
    pub found: Vec<(PathBuf, Of)>,
    /// The folders under it that could not be read.
    pub unread: Vec<PathBuf>,
}

/// The transcripts under `folder`, by its path, with no judgement of the folders under it or of the
/// transcripts: for the census of `hive import check`, which reads a corpus and imports nothing. It
/// follows no link, takes the files of a folder before its folders, each in the order of their
/// names, and passes over a folder that cannot be read. A folder that cannot itself be read is the
/// error.
pub fn every(folder: &Path) -> io::Result<Every> {
    let mut every = Every::default();
    let mut entries = sorted(folder)?;
    // The folders that wait, deepest last, each with the entries that are left of it.
    let mut waiting: Vec<std::vec::IntoIter<fs::DirEntry>> = Vec::new();
    loop {
        let Some(entry) = entries.next() else {
            match waiting.pop() {
                Some(left) => {
                    entries = left;
                    continue;
                }
                None => break,
            }
        };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            match sorted(&path) {
                Ok(inside) => waiting.push(std::mem::replace(&mut entries, inside)),
                Err(_) => every.unread.push(path),
            }
        } else if kind.is_file()
            && let Some(of) = path
                .parent()
                .and_then(|parent| transcript_of(&entry.file_name(), parent))
        {
            every.found.push((path, of));
        }
    }
    Ok(every)
}

/// The entries of a folder: its files, then its folders, each in the order of their names, so that
/// the transcript of a session comes before the folder of its workers.
fn sorted(folder: &Path) -> io::Result<std::vec::IntoIter<fs::DirEntry>> {
    let mut entries = fs::read_dir(folder)?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| {
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        (folder, entry.file_name())
    });
    Ok(entries.into_iter())
}

/// The name of a folder, where it has one in UTF-8.
fn name_of(folder: Option<&Path>) -> Option<&str> {
    folder
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
}

#[cfg(test)]
mod tests {
    use hive_core::id::ExternalId;
    use hive_testkit::runner::home::Home;

    use super::*;

    fn id(text: &str) -> ExternalId {
        ExternalId::from_reported(text).unwrap()
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{}\n").unwrap();
    }

    /// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which
    /// every node makes without a right of its own.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written again from
            // its parts, with the separator of the system alone.
            let plain = |path: &Path| -> PathBuf {
                let text = path.to_string_lossy().into_owned();
                PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
                    .components()
                    .collect()
            };
            let made = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(plain(link))
                .arg(plain(target))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    #[test]
    fn a_walk_follows_no_link() {
        let home = Home::new("import-walk").unwrap();
        let projects = home.folder().join("projects");
        let outside = home.folder().join("outside");
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
        );
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001")
                .join("subagents")
                .join("agent-a0000000000000001.jsonl"),
        );
        write(
            &projects
                .join("p-two")
                .join("20000000-0000-4000-8000-000000000002.jsonl"),
        );
        write(&projects.join("p-two").join("notes.txt"));
        write(&outside.join("90000000-0000-4000-8000-000000000009.jsonl"));
        link_folder(&projects, &projects.join("p-loop"));
        link_folder(&outside, &projects.join("p-out"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
            projects
                .join("p-two")
                .join("30000000-0000-4000-8000-000000000003.jsonl"),
        )
        .unwrap();
        let Walked {
            found,
            unread,
            refused,
            refused_transcripts,
            ..
        } = transcripts(&projects, &Looks::default()).unwrap();
        assert!(refused.is_empty(), "{refused:?}");
        assert!(refused_transcripts.is_empty(), "{refused_transcripts:?}");
        assert!(unread.is_empty(), "{unread:?}");
        let keys: Vec<String> = found.iter().map(|found| found.of.key()).collect();
        assert_eq!(
            keys,
            [
                "10000000-0000-4000-8000-000000000001",
                "10000000-0000-4000-8000-000000000001.a0000000000000001",
                "20000000-0000-4000-8000-000000000002"
            ]
        );
        assert_eq!(
            found[1].of,
            Of::Worker {
                session: id("10000000-0000-4000-8000-000000000001"),
                worker: id("a0000000000000001")
            }
        );
        assert_eq!(
            found[0].path,
            projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl")
        );
        assert_eq!(
            transcripts(&projects, &Looks::default()).unwrap().found,
            found,
            "two walks of one tree give one order"
        );
    }

    /// The walk for a few sessions gives their files and those of their workers and no other: not one of
    /// another session or its worker, right under the folder, of another name or further down, or behind a
    /// link, and it enters no folder that leads to none.
    #[test]
    fn the_walk_for_a_few_sessions_gives_their_files_alone() {
        const ONE: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";
        const TWO: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a61";
        let home = Home::new("import-walk-alone").unwrap();
        let projects = home.folder().join("projects");
        let outside = home.folder().join("outside");
        let file =
            |folder: &str, session: &str| projects.join(folder).join(format!("{session}.jsonl"));
        write(&file("a-one", ONE));
        write(&file("a-one", TWO));
        let of = |folder: &str, session: &str| projects.join(folder).join(session);
        const WORKER: &str = "agent-a3e81c0d29f4b6a71.jsonl";
        let workers = of("a-one", ONE).join("subagents");
        write(&workers.join(WORKER));
        write(&workers.join(format!("{ONE}.jsonl")));
        write(&workers.join("notes.jsonl"));
        write(&workers.join("subagents").join(WORKER));
        write(&workers.join(ONE).join("subagents").join(WORKER));
        write(&of("a-one", ONE).join("notes").join(WORKER));
        write(&of("a-one", ONE).join(WORKER));
        write(&of("a-one", TWO).join("subagents").join(WORKER));
        // The workers of a session whose own file lies elsewhere.
        write(&of("b-two", ONE).join("subagents").join(WORKER));
        write(&projects.join(format!("{ONE}.jsonl")));
        write(&file("b-two", TWO));
        fs::create_dir_all(file("c-folder", ONE).join(ONE)).unwrap();
        write(&file("c-folder", ONE).join(format!("{ONE}.jsonl")));
        write(&outside.join(format!("{ONE}.jsonl")));
        link_folder(&outside, &projects.join("d-link"));

        let looks = Looks::default();
        let look = |sessions: &[&str]| {
            let sessions = sessions.iter().map(|session| id(session)).collect();
            match alone(&projects, &sessions, &looks, &BTreeSet::new()) {
                Looked::Walked { walked, .. } => walked,
                other => panic!("it is walked: {other:?}"),
            }
        };
        let walked = look(&[ONE]);
        let found: Vec<&Path> = walked
            .found
            .iter()
            .map(|found| found.path.as_path())
            .collect();
        assert_eq!(found, [file("a-one", ONE), workers.join(WORKER)]);
        // The folder itself, those down to the workers, and the one whose entry of that name is a folder.
        assert_eq!(walked.entered.len(), 5);
        assert!(walked.refused.is_empty() && walked.others.is_empty());
        assert_eq!(look(&[ONE, TWO]).found.len(), 5);
        // Something else lies in each of them.
        assert_eq!(walked.passed_over.len(), 5);
        // An id that is a way out of the folder names no file.
        assert!(look(&["../outside/x"]).found.is_empty());
        assert!(look(&[]).found.is_empty());
    }

    /// The walk for a few sessions names each folder under which it passed something over: none where nothing
    /// else lies there, the top over the folder of another project, and also the folder in which a folder bears
    /// the name of a file of these sessions.
    #[test]
    fn the_walk_for_a_few_sessions_names_the_folders_under_which_it_passed_something_over() {
        const ONE: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";
        const TWO: &str = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a61";
        let home = Home::new("import-walk-passed").unwrap();
        let (one, two) = (format!("{ONE}.jsonl"), format!("{TWO}.jsonl"));
        let looks = Looks::default();
        let passed = |name: &str, beside: Option<PathBuf>| {
            let projects = home.folder().join(name);
            write(&projects.join("a-one").join(&one));
            if let Some(beside) = beside {
                write(&projects.join(beside));
            }
            match alone(&projects, &[id(ONE)].into(), &looks, &BTreeSet::new()) {
                Looked::Walked { walked, .. } => {
                    assert_eq!(walked.found.len(), 1);
                    walked.passed_over.len()
                }
                other => panic!("it is walked: {other:?}"),
            }
        };
        assert_eq!(passed("alone", None), 0);
        assert_eq!(passed("another", Some(Path::new("b-two").join(&two))), 1);
        let named = Path::new("c-three").join(&one).join(&two);
        assert_eq!(passed("named", Some(named)), 2);
    }

    /// The files that the harness keeps beside the transcripts of a session are no transcripts:
    /// the record of its calls of a model, under a folder of workers, and the note of a worker.
    #[test]
    fn a_walk_takes_the_files_of_transcripts_alone() {
        let home = Home::new("import-walk-files").unwrap();
        let projects = home.folder().join("projects");
        let workers = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001")
            .join("subagents");
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
        );
        write(&workers.join("agent-a0000000000000001.jsonl"));
        write(&workers.join("agent-a0000000000000001.meta.json"));
        write(&workers.join("model-calls").join("calls.jsonl.record"));
        let Every { found, unread } = every(&projects).unwrap();
        assert_eq!(unread, Vec::<PathBuf>::new());
        let keys: Vec<String> = found.iter().map(|(_, of)| of.key()).collect();
        let walked: Vec<String> = transcripts(&projects, &Looks::default())
            .unwrap()
            .found
            .iter()
            .map(|found| found.of.key())
            .collect();
        for keys in [keys, walked] {
            assert_eq!(
                keys,
                [
                    "10000000-0000-4000-8000-000000000001",
                    "10000000-0000-4000-8000-000000000001.a0000000000000001"
                ]
            );
        }
    }

    /// D40, finding F3 of the third narrow check of B13. The walk of the import holds each folder
    /// that it enters to what the listed folder is held to: a folder under it that others may
    /// write into, on the systems with file modes by its mode and on Windows by its DACL, is passed
    /// over with everything under it and given with its refusal, and the same folder made the
    /// user's alone again is walked. The census walks every folder.
    #[test]
    fn a_walk_passes_over_a_folder_that_others_may_write_into() {
        let home = Home::new("import-walk-own").unwrap();
        let projects = home.folder().join("projects");
        let session = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001.jsonl");
        let worker = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001")
            .join("subagents")
            .join("agent-a0000000000000001.jsonl");
        write(&session);
        write(&worker);
        write(
            &projects
                .join("p-two")
                .join("20000000-0000-4000-8000-000000000002.jsonl"),
        );
        let let_others_write = |others: bool| {
            let folder = projects.join("p-one");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = if others { 0o777 } else { 0o700 };
                fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
            }
            #[cfg(windows)]
            {
                use crate::daemon::home::testing::acl;
                let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
                let dacl = if others {
                    format!("{mine}(A;OICI;FW;;;BU)")
                } else {
                    mine
                };
                acl::set_dacl(&folder, &dacl);
            }
            #[cfg(not(any(unix, windows)))]
            let _ = (others, folder);
        };
        let keys = |walked: &Walked| -> Vec<String> {
            walked.found.iter().map(|found| found.of.key()).collect()
        };
        let_others_write(true);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert_eq!(keys(&walked), ["20000000-0000-4000-8000-000000000002"]);
        assert!(walked.unread.is_empty(), "{:?}", walked.unread);
        let refused: Vec<&PathBuf> = walked.refused.iter().map(|refused| &refused.path).collect();
        assert_eq!(refused, [&projects.join("p-one")]);
        assert_eq!(
            walked.refused[0].error.kind(),
            io::ErrorKind::PermissionDenied,
            "{:?}",
            walked.refused
        );
        assert_eq!(
            every(&projects).unwrap().found.len(),
            3,
            "the census walks it"
        );
        let_others_write(false);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert!(walked.refused.is_empty(), "{:?}", walked.refused);
        assert_eq!(
            keys(&walked),
            [
                "10000000-0000-4000-8000-000000000001",
                "10000000-0000-4000-8000-000000000001.a0000000000000001",
                "20000000-0000-4000-8000-000000000002"
            ]
        );
    }

    /// Lets others write the file or the folder at `path`, or makes it the user's alone again: on
    /// the systems with file modes by its mode, on Windows by its DACL.
    fn let_others_write(path: &Path, others: bool) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = match (path.is_dir(), others) {
                (true, true) => 0o777,
                (true, false) => 0o700,
                (false, true) => 0o666,
                (false, false) => 0o600,
            };
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            // A folder hands its rights down; a file has none to hand down.
            let flags = if path.is_dir() { "OICI" } else { "" };
            let mine = format!(
                "D:P(A;{flags};FA;;;{})(A;{flags};FA;;;SY)",
                acl::user_text()
            );
            let dacl = if others {
                format!("{mine}(A;{flags};FW;;;BU)")
            } else {
                mine
            };
            acl::set_dacl(path, &dacl);
        }
        #[cfg(not(any(unix, windows)))]
        let _ = (path, others);
    }

    /// L5 of the narrow check of the fifth round of B13. A folder two levels under the listed
    /// folder that others may write into, the folder of the workers of a session, is passed over
    /// with what it holds, and the transcript of the session above it is taken: the walk checks
    /// every folder that it enters, at every depth, and not those right under the listed folder
    /// alone.
    #[test]
    fn a_walk_passes_over_a_folder_two_levels_under_the_listed_one() {
        let home = Home::new("import-walk-deep").unwrap();
        let projects = home.folder().join("projects");
        let session = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001.jsonl");
        let workers = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001")
            .join("subagents");
        write(&session);
        write(&workers.join("agent-a0000000000000001.jsonl"));
        let_others_write(&workers, true);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        let keys: Vec<String> = walked.found.iter().map(|found| found.of.key()).collect();
        assert_eq!(keys, ["10000000-0000-4000-8000-000000000001"]);
        let refused: Vec<&PathBuf> = walked.refused.iter().map(|refused| &refused.path).collect();
        assert_eq!(refused, [&workers]);
        let_others_write(&workers, false);
        assert_eq!(
            transcripts(&projects, &Looks::default())
                .unwrap()
                .found
                .len(),
            2
        );
    }

    /// D45, finding F5 of the narrow check of the fifth round of B13. A transcript that others may
    /// write, in a folder that passes, is passed over and given with its refusal, on the systems
    /// with file modes by its mode and on Windows by its DACL, while the transcripts beside it are
    /// taken; the same file made the user's alone again is taken. The census takes it.
    #[test]
    fn a_walk_passes_over_a_transcript_that_others_may_write() {
        let home = Home::new("import-walk-file").unwrap();
        let projects = home.folder().join("projects");
        let session = projects
            .join("p-one")
            .join("10000000-0000-4000-8000-000000000001.jsonl");
        let beside = projects
            .join("p-one")
            .join("20000000-0000-4000-8000-000000000002.jsonl");
        write(&session);
        write(&beside);
        let_others_write(&session, true);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        let keys: Vec<String> = walked.found.iter().map(|found| found.of.key()).collect();
        assert_eq!(keys, ["20000000-0000-4000-8000-000000000002"]);
        assert!(walked.refused.is_empty(), "{:?}", walked.refused);
        let refused: Vec<&PathBuf> = walked
            .refused_transcripts
            .iter()
            .map(|refused| &refused.path)
            .collect();
        assert_eq!(refused, [&session]);
        assert_eq!(
            walked.refused_transcripts[0].error.kind(),
            io::ErrorKind::PermissionDenied,
            "{:?}",
            walked.refused_transcripts
        );
        assert_eq!(every(&projects).unwrap().found.len(), 2, "the census");
        let_others_write(&session, false);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert!(walked.refused_transcripts.is_empty());
        assert_eq!(walked.found.len(), 2);
    }

    /// The probe of finding N2 of the narrow check of the eighth round of B13, on Windows. An empty
    /// folder under the listed folder on which another account may write the attributes alone,
    /// which the judge of the daemon's home takes and by which that account could make it a
    /// junction to a folder of its own after the walk listed it, is passed over and given with its
    /// refusal, while the transcripts beside it are taken; the same folder made the user's alone
    /// again is walked. A junction that the walk lists is passed over as a link.
    #[cfg(windows)]
    #[test]
    fn a_walk_passes_over_a_folder_that_another_account_may_make_a_junction() {
        use crate::daemon::home::testing::acl;

        let home = Home::new("import-walk-itself").unwrap();
        let projects = home.folder().join("projects");
        let empty = projects.join("p-empty");
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
        );
        fs::create_dir_all(&empty).unwrap();
        let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
        acl::set_dacl(&empty, &format!("{mine}(A;;0x100;;;BU)"));
        folders::own_with(&empty, &Looks::default()).unwrap();
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert_eq!(walked.found.len(), 1);
        let refused: Vec<(&PathBuf, String)> = walked
            .refused
            .iter()
            .map(|refused| (&refused.path, refused.error.to_string()))
            .collect();
        assert_eq!(refused, [(&empty, folders::RETARGETED.to_owned())]);
        acl::set_dacl(&empty, &mine);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert!(walked.refused.is_empty(), "{:?}", walked.refused);
        let link = projects.join("p-link");
        link_folder(&projects.join("p-one"), &link);
        let walked = transcripts(&projects, &Looks::default()).unwrap();
        assert!(walked.refused.is_empty(), "{:?}", walked.refused);
        assert!(walked.unread.is_empty(), "{:?}", walked.unread);
        assert_eq!(walked.found.len(), 1);
    }

    #[test]
    fn a_folder_that_is_not_there_is_the_error_of_the_walk() {
        let home = Home::new("import-walk-none").unwrap();
        let error = transcripts(&home.folder().join("none"), &Looks::default()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    /// The judgement of the system, which does `then` once, at the first judgement of `what`
    /// before it judges, and for [`What::Listed`] at the judgement of the way: the seam through
    /// which a test changes the tree between a listing or a judgement and an open.
    struct Then<'a> {
        /// The judgement of the system.
        looks: Looks,
        /// At what it does `then`.
        what: What,
        /// What it does, until it is done.
        then: std::cell::RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }

    impl<'a> Then<'a> {
        fn new(what: What, then: impl FnOnce() + 'a) -> Self {
            Self {
                looks: Looks::default(),
                what,
                then: std::cell::RefCell::new(Some(Box::new(then))),
            }
        }

        fn fire(&self) {
            if let Some(then) = self.then.borrow_mut().take() {
                then();
            }
        }
    }

    impl Judge for Then<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            if self.what == What::Listed {
                self.fire();
            }
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == self.what && what != What::Listed {
                self.fire();
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// The probe of finding F4 at the listed folder. Another folder put at the path of the listed
    /// folder while its way is judged is not walked: the folder that the judged way leads to is not
    /// the one that the handle holds, and the look does not read. The listed folder as it stands is
    /// walked.
    #[test]
    fn a_folder_put_at_the_listed_path_while_its_way_is_judged_is_not_walked() {
        let home = Home::new("import-walk-swapped").unwrap();
        let projects = home.folder().join("projects");
        let other = home.folder().join("other");
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
        );
        write(
            &other
                .join("p-one")
                .join("90000000-0000-4000-8000-000000000009.jsonl"),
        );
        let judge = Then::new(What::Listed, || {
            fs::rename(&projects, home.folder().join("aside")).unwrap();
            fs::rename(&other, &projects).unwrap();
        });
        match listed(&projects, &judge, Judged::Each, &BTreeSet::new()) {
            Looked::Unread(error) => {
                assert!(error.to_string().contains("another folder"), "{error}");
            }
            looked => panic!("the look does not read: {looked:?}"),
        }
        match listed(
            &projects,
            &Looks::default(),
            Judged::AtTheRead,
            &BTreeSet::new(),
        ) {
            Looked::Walked { walked, .. } => {
                let keys: Vec<String> = walked.found.iter().map(|found| found.of.key()).collect();
                assert_eq!(keys, ["90000000-0000-4000-8000-000000000009"]);
            }
            looked => panic!("the folder is walked: {looked:?}"),
        }
    }

    /// The probe of finding N2. An empty folder that is made a link, on Windows a junction, to a
    /// folder outside after the walk listed its folder is passed over as a link where the walk
    /// opens it: nothing outside is found.
    #[test]
    fn a_folder_made_a_link_after_the_listing_is_passed_over() {
        let home = Home::new("import-walk-made-link").unwrap();
        let projects = home.folder().join("projects");
        let outside = home.folder().join("outside");
        let empty = projects.join("p-one").join("z-empty");
        write(
            &projects
                .join("p-one")
                .join("10000000-0000-4000-8000-000000000001.jsonl"),
        );
        write(&outside.join("90000000-0000-4000-8000-000000000009.jsonl"));
        fs::create_dir_all(&empty).unwrap();
        let judge = Then::new(What::Transcript, || {
            fs::remove_dir(&empty).unwrap();
            link_folder(&outside, &empty);
        });
        let Looked::Walked { walked, .. } =
            listed(&projects, &judge, Judged::Each, &BTreeSet::new())
        else {
            panic!("the folder is walked");
        };
        assert!(judge.then.borrow().is_none(), "the folder was made a link");
        let keys: Vec<String> = walked.found.iter().map(|found| found.of.key()).collect();
        assert_eq!(keys, ["10000000-0000-4000-8000-000000000001"]);
        assert!(walked.unread.is_empty(), "{:?}", walked.unread);
        assert!(walked.refused.is_empty(), "{:?}", walked.refused);
    }

    /// Whether a handle of this process holds the folder at `path`: on Windows where an open of it
    /// that shares nothing fails, and elsewhere where an open descriptor of the process is of it.
    ///
    /// The names of `/dev/fd` are the numbers of the descriptors that the process holds, on Linux
    /// and on macOS, and each is read by `fstat` on the descriptor itself. A `stat` of the entry is
    /// no answer: on macOS it gives the device of the file system of `/dev/fd` (`fdesc`) and not
    /// that of the file that the descriptor holds, so that no folder would ever be held.
    #[cfg_attr(
        unix,
        allow(
            unsafe_code,
            reason = "the call of the system that reads the device and the number of the file that a descriptor holds, which the standard library gives for no descriptor it does not own"
        )
    )]
    fn held_open(path: &Path) -> bool {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;

            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;

            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
                .is_err()
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;

            let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
            // SAFETY: a `stat` is plain data, for which zeroes are a value.
            let mut folder: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: the name is a text ended by a zero, and the call writes the `stat` alone.
            assert_eq!(unsafe { libc::stat(name.as_ptr(), &raw mut folder) }, 0);
            fs::read_dir("/dev/fd").unwrap().any(|entry| {
                let Ok(descriptor) = entry.unwrap().file_name().to_string_lossy().parse() else {
                    return false;
                };
                // SAFETY: as above.
                let mut open: libc::stat = unsafe { std::mem::zeroed() };
                // SAFETY: the call reads the descriptor and writes the `stat` alone; one that is
                // closed since the listing fails, and one opened again in its place is not of the
                // folder unless it holds it.
                (unsafe { libc::fstat(descriptor, &raw mut open) }) == 0
                    && (open.st_dev, open.st_ino) == (folder.st_dev, folder.st_ino)
            })
        }
    }

    /// The walk holds the handle of a folder only while it opens what lies in it: while it judges
    /// the transcript of a folder after another, no handle holds the folder that it left, nor the
    /// listed folder, whose last folder it opened, while it holds the folder that it walks.
    #[test]
    fn the_walk_holds_no_folder_that_it_left() {
        let home = Home::new("import-walk-left").unwrap();
        let projects = home.folder().join("projects");
        let one = projects.join("p-one");
        let two = projects.join("p-two");
        write(&one.join("10000000-0000-4000-8000-000000000001.jsonl"));
        write(&two.join("20000000-0000-4000-8000-000000000002.jsonl"));
        // What the process holds at the judgement of the second transcript, that of p-two.
        struct AtSecond<'a> {
            looks: Looks,
            seen: std::cell::Cell<u32>,
            then: &'a dyn Fn(),
        }
        impl Judge for AtSecond<'_> {
            fn way(&self, folder: &Path) -> io::Result<()> {
                self.looks.way(folder)
            }
            fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
                if what == What::Transcript {
                    self.seen.set(self.seen.get() + 1);
                    if self.seen.get() == 2 {
                        (self.then)();
                    }
                }
                self.looks.judge(handle, path, what)
            }
        }
        assert!(!held_open(&one));
        let held = std::cell::RefCell::new(None);
        let look = || {
            *held.borrow_mut() = Some([held_open(&one), held_open(&projects), held_open(&two)]);
        };
        let judge = AtSecond {
            looks: Looks::default(),
            seen: std::cell::Cell::new(0),
            then: &look,
        };
        let Looked::Walked { walked, .. } =
            listed(&projects, &judge, Judged::Each, &BTreeSet::new())
        else {
            panic!("the folder is walked");
        };
        assert_eq!(walked.found.len(), 2);
        assert_eq!(
            held.into_inner(),
            Some([false, false, true]),
            "p-one, the listed folder and p-two"
        );
    }
}
