//! The commit of a proposal that a person accepted: exactly the diff that was shown, on the branch
//! for which it was shown, and nothing else that stands in the working copy.
//!
//! [`offer`] completes a draft with what git holds of the file, which makes the [`Offered`] diff that is
//! shown and kept. [`accept`] makes the commit of such a diff. Only a person's yes calls it: nothing in
//! Hive does so by itself (`docs/architecture.md`, decision D18). Both hold the diff against the guard
//! rails ([`super::rails`]), over the file as it stands then.
//!
//! # What is committed
//!
//! The commit is made of the objects of git and never of the working copy: the tree of the last
//! commit with the one file replaced. So a file that the person is changing, one that is staged and
//! one that git does not know take no part in it, and stay as they are.
//!
//! # The steps, and a stop between two of them
//!
//! The file changes in three places: its bytes in the working copy, its object in the commit, and its
//! entry in the index. The new index is made first, beside the old one, and takes the name
//! `index.lock` whole, as git takes it. From then on no other command of git changes the index or
//! commits, so nobody commits the change as their own and nobody commits its reverse. Then the file is
//! written, the branch moves, and last the lock becomes the index.
//!
//! Where a step fails, those before it are taken back, so a refusal leaves everything as it was. Where
//! the process is killed, the lock stays, and git tells whoever comes that it is there. The same diff,
//! accepted again, goes on from that point: it knows its own lock by its bytes, and its own commit by
//! what it changed and by its message. Whoever takes a no asks first what such a process left ([`left`]):
//! else the no would stand beside a change that was made.
//!
//! # What is refused
//!
//! Hive does not commit where a rail says no, where the commit would not be the shown diff, or would go round what the
//! repository asks of a commit. Each [`Refusal`] says which it was. The file has changed since, in
//! a commit, in the index or in the working copy. Another branch is checked out, or none. A merge or
//! another command of git is not finished. A hook judges or changes the commits of the repository,
//! or it signs them. Git knows no name for its author. The file is changed by a filter on its way into git, or is no plain file. All but
//! the first are asked for when the change is offered as well, so that nobody says yes to what is then
//! refused.
//!
//! A hook that only follows a commit, as `post-commit`, is no reason to refuse, and is not run.
//!
//! # The ends of the lines
//!
//! The diff is of the file as git holds it. The working copy may hold it with a CR before each LF
//! where git holds none, and is written that way again. A file with some ends of one sort and some of
//! the other, where git holds it otherwise, counts as changed. The two are compared here: git, asked
//! for the file as it would write it, runs the filters that the settings name.

use std::fmt;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hive_core::id::ExternalId;
use hive_store::contract::Sanitizer;

use super::diff::{self, Diff};
use super::kept::{Now, Unsaid};
use super::rails::{Refused, passed_through};
use crate::optimizer::git::{Git, GitError};
use crate::optimizer::objects::{Change, Entry, Objects};

/// The hooks that judge a commit, or can change it or what the branch gets.
const JUDGING: &[&str] = &[
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "reference-transaction",
];

/// What git leaves in its folder while a command is not finished.
const UNFINISHED: &[&str] = &["rebase-merge", "rebase-apply", "sequencer"];

/// The names that git gives the commit with which it is not finished. Where a repository keeps its
/// names in a table, these are in it and no files.
const UNFINISHED_NAMES: &[&str] = &["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"];

/// The attributes by which a file is another in git than in the working copy, beyond its line ends.
const FILTERS: &[&str] = &["filter", "ident", "working-tree-encoding"];

/// One acceptance at a time, from the first look at the repository to the last step. So of two for two
/// files the second is made over the commit of the first, and the files that one makes on its way have
/// names that do not change, by which the next one clears up what a killed one left.
static ONE: Mutex<()> = Mutex::new(());

/// Why a proposal is not offered or not committed. Nothing has changed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// Git gave no answer.
    Git(GitError),
    /// The change passes the guard rails no more.
    Rail(Refused),
    /// No branch is checked out.
    NoBranch,
    /// The branch has no commit yet.
    NoCommit,
    /// Another branch is checked out than the one for which the diff was shown.
    OtherBranch {
        /// That one.
        shown: String,
        /// The one that is checked out.
        now: String,
    },
    /// A command of git is not finished, by the name of what it left.
    Unfinished(&'static str),
    /// The last commit holds no such file.
    NotTracked,
    /// The file is a link, a repository of its own or lies behind a link.
    NoPlainFile,
    /// A filter changes the file on its way into git, by the name of the attribute.
    Filtered(&'static str),
    /// The file has changed since the diff was shown: in a commit, or where no git holds it.
    ChangedSince,
    /// The index holds another version of the file than the last commit.
    Staged,
    /// The entry of the file has a flag by which git does not look at the working copy.
    Flagged,
    /// The working copy holds another version of the file than the last commit.
    Edited,
    /// Another command of git holds the index, or changed it or the branch at the same time.
    Busy,
    /// The file is no text.
    NoText,
    /// A hook judges or changes the commits, by its name.
    Hook(String),
    /// The repository signs its commits.
    Signs,
    /// Git knows no name for the author of the commit.
    NoAuthor,
    /// The diff is of a file in a repository, or of one in none, and was given to the other.
    NoRepository,
    /// The file lies in another repository than this one, by the first commits of the two.
    OtherRepository,
    /// The file could not be read.
    NotRead(ErrorKind),
    /// The file could not be written.
    NotWritten(ErrorKind),
    /// The commit would hold something else than the diff.
    NotTheDiff,
}

impl From<GitError> for Refusal {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let short = |branch: &str| {
            let name = branch.strip_prefix("refs/heads/").unwrap_or(branch);
            name.to_owned()
        };
        match self {
            Self::Git(error) => error.fmt(f),
            Self::Rail(why) => why.fmt(f),
            Self::NoBranch => f.write_str("no branch is checked out"),
            Self::NoCommit => f.write_str("the branch has no commit yet"),
            Self::OtherBranch { shown, now } => write!(
                f,
                "the change was shown for the branch {}, and {} is checked out",
                short(shown),
                short(now)
            ),
            Self::Unfinished(name) => write!(f, "a command of git is not finished: {name}"),
            Self::NotTracked => f.write_str("the last commit does not hold the file"),
            Self::NoPlainFile => f.write_str("the file is a link or lies behind one"),
            Self::Filtered(name) => {
                write!(
                    f,
                    "the attribute {name} changes the file on its way into git"
                )
            }
            Self::ChangedSince => f.write_str("the file has changed since the change was shown"),
            Self::Staged => f.write_str("the file has a staged change"),
            Self::Flagged => f.write_str(
                "git is told not to look at the file (skip-worktree or assume-unchanged)",
            ),
            Self::Edited => f.write_str("the file has a change that is not committed"),
            Self::Busy => f.write_str(
                "another command of git holds the index, or changed the branch just now",
            ),
            Self::NoText => f.write_str("the file is no text"),
            Self::Hook(name) => write!(
                f,
                "the hook {name} judges the commits of this repository, and Hive runs no hook"
            ),
            Self::NoAuthor => f.write_str(
                "git knows no name for the author: user.name and user.email are not set",
            ),
            Self::Signs => f.write_str("this repository signs its commits, and Hive does not sign"),
            Self::NoRepository => f.write_str("the diff is not of a file of this repository"),
            Self::OtherRepository => {
                f.write_str("the change was shown for a file of another repository")
            }
            Self::NotRead(kind) => write!(f, "the file could not be read: {kind}"),
            Self::NotWritten(kind) => write!(f, "the file could not be written: {kind}"),
            Self::NotTheDiff => f.write_str("the commit would not be the change that was shown"),
        }
    }
}

impl std::error::Error for Refusal {}

/// A diff that was offered: the branch and the versions of the file stand in it, or the hashes of a file
/// that lies in no repository. [`offer`] and that of [`super::own`] give one, and
/// [`Offered::read`] gives it back from the text that was kept.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Offered(Diff);

impl Offered {
    /// The diff.
    pub fn diff(&self) -> &Diff {
        &self.0
    }

    /// One that was held against the file.
    pub(super) fn of(diff: Diff) -> Self {
        Self(diff)
    }

    fn objects(&self) -> Result<&diff::Objects, Refusal> {
        self.0.objects.as_ref().ok_or(Refusal::NoRepository)
    }

    /// Reads one as the log holds it, `None` where the text is no such diff. Whether it passes the
    /// rails is asked when it is accepted, over the file as it stands then.
    pub fn read(text: &str) -> Option<Self> {
        Diff::parse(text)
            .filter(|diff| diff.objects.is_some() != diff.hashes.is_some())
            .map(Self)
    }
}

impl fmt::Display for Offered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A commit that was made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Accepted {
    /// Its id.
    pub commit: String,
    /// The branch that it is on.
    pub branch: String,
    /// Whether the index and the working copy hold it too. Where one could not be written after the
    /// commit was made, git shows the change as taken back there, and the person is told.
    pub whole: bool,
}

/// The one file as the last commit holds it.
struct Held {
    branch: String,
    /// The last commit.
    head: String,
    mode: String,
    object: String,
    text: String,
}

/// Completes the diff of a draft with the branch and the versions of the file, where git and the
/// working copy hold the file that it changes. Writes nothing.
pub fn offer(git: &Git, diff: &Diff, sanitizer: &dyn Sanitizer) -> Result<Offered, Refusal> {
    asks_nothing(git)?;
    let held = held(git, &diff.path)?;
    is_as_held(git, &diff.path, &held)?;
    copy(git, &diff.path, &held.text, None)?;
    let after = passed_through(&held.text, diff, sanitizer).map_err(refused)?;
    let is = git.bytes(&["hash-object", "--stdin"], after.as_bytes())?;
    Ok(Offered(Diff {
        objects: Some(diff::Objects {
            branch: held.branch,
            was: held.object,
            is: text_of(&is),
            mode: held.mode,
        }),
        ..diff.clone()
    }))
}

/// Whether [`accept`] would make the commit as things stand, by all that can be told without a write: it gives
/// what would refuse it. Between the two somebody can still change the file, the branch or the index, so
/// [`accept`] asks all of it again.
pub fn look(
    git: &Git,
    offered: &Offered,
    repository: Option<&ExternalId>,
    message: &str,
    sanitizer: &dyn Sanitizer,
) -> Result<(), Refusal> {
    let (diff, objects) = (offered.diff(), offered.objects()?);
    let held = fits(git, offered, repository)?;
    if held.object == objects.is && objects.is != objects.was {
        return made_of(git, offered, message, &held.head).map(drop);
    }
    let after = passed_through(&held.text, diff, sanitizer).map_err(refused)?;
    let is = git.bytes(&["hash-object", "--stdin"], after.as_bytes())?;
    if text_of(&is) != objects.is {
        return Err(Refusal::NotTheDiff);
    }
    is_as_held(git, &diff.path, &held)?;
    // An acceptance that was stopped behind the write left the file as it is to be.
    copy(git, &diff.path, &held.text, Some(&after)).map(drop)
}

/// Makes the commit of a diff that was offered, which a person accepted, with a message. Accepted a
/// second time, it gives the commit that was made.
///
/// `repository` is the one that the proposal names, by its first commit. Two repositories can hold the
/// same bytes at the same path, so in another one nothing is committed. Where the proposal names none, or
/// this checkout cannot say which it is, the branch, the mode and the object of the file decide alone.
pub fn accept(
    git: &Git,
    offered: &Offered,
    repository: Option<&ExternalId>,
    message: &str,
    sanitizer: &dyn Sanitizer,
) -> Result<Accepted, Refusal> {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let (diff, objects) = (offered.diff(), offered.objects()?);
    let path = &*diff.path;
    let held = fits(git, offered, repository)?;
    if held.object == objects.is && objects.is != objects.was {
        return finish(git, offered, message, held);
    }
    let after = passed_through(&held.text, diff, sanitizer).map_err(refused)?;
    let made = git.bytes(&["hash-object", "-w", "--stdin"], after.as_bytes())?;
    if text_of(&made) != objects.is {
        return Err(Refusal::NotTheDiff);
    }
    let entry = format!("{} blob {}", objects.mode, objects.is);
    let tree = tree_with(git, &held.head, path, &entry)?;
    let commit = git.bytes(
        &["commit-tree", &tree, "-p", &held.head],
        message.as_bytes(),
    )?;
    let commit = text_of(&commit);
    if !is_the_diff(git, &held.head, &commit, offered)? {
        return Err(Refusal::NotTheDiff);
    }

    // The new index, whole before it is the lock. What is asked from here on is asked of the index as
    // the lock keeps it.
    let index = Index::with(git, offered)?;
    let copy = copy(git, path, &held.text, Some(&after))?;
    let still = answer(git, &["symbolic-ref", "-q", "HEAD"])?;
    if still.as_deref() != Some(&*held.branch) {
        return Err(Refusal::Busy);
    }
    replace(&copy.file, &copy.was, &copy.is)?;
    let subject = message.lines().next().unwrap_or_default();
    let reason = format!("commit: {subject}");
    let moved = [
        "update-ref",
        "-m",
        &reason,
        &held.branch,
        &commit,
        &held.head,
    ];
    if let Err(error) = git.bytes(&moved, b"") {
        let now = answer(git, &["rev-parse", "-q", "--verify", &held.branch]);
        let now = now.ok().flatten();
        if now.as_deref() != Some(&*commit) {
            // The file is given back where nobody has written it since.
            let _ = replace(&copy.file, &copy.is, &copy.was);
            return Err(match now {
                Some(now) if now != held.head => Refusal::Busy,
                _ => error.into(),
            });
        }
    }
    Ok(Accepted {
        commit,
        branch: held.branch,
        whole: index.done(),
    })
}

/// What an acceptance left that was stopped before anybody recorded it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Left {
    /// Its commit: the last one on the branch of the diff that changed the file.
    Commit {
        /// Its whole id.
        commit: String,
        /// Its lock of the index, where that is there still. Until the diff is accepted again, git changes
        /// nothing in this checkout, and so it takes no commit back.
        lock: Option<PathBuf>,
    },
    /// Its lock of the index, by its file. The branch has not moved, and the file may be written.
    Lock(PathBuf),
    /// Nobody can say it, and nobody accepts anything here either: git fails at the first question, as where the
    /// `.git` of a worktree names a folder that is gone, or where its settings do not read.
    Unread(GitError),
}

/// What an acceptance of a diff left in a repository, with the message of its commit, and `None` where nothing
/// stands of it: none was begun, or its commit was taken back. It asks for the branch of the diff, whichever is
/// checked out now, and goes by nothing else that would refuse the change today. The repository stays as it is,
/// and so does the lock of another command of git. To tell whose lock stands there, it writes an index of its own
/// beside, `index.hive`, which goes again, also where git is ended over it.
///
/// A commit is not looked for behind a later one that changed the file: nobody can record it by accepting the
/// diff again, nor say by the file alone whether the change stands. And where the person took the lock away
/// before the branch moved, nothing is left to know the acceptance by: the change may stand in the file, not
/// committed, and git shows it.
///
/// # Errors
///
/// Where nobody can say it now, as where git did not end in time.
pub fn left(git: &Git, offered: &Offered, message: &str) -> Result<Option<Left>, Refusal> {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let objects = offered.objects()?;
    let tip = format!("{}^{{commit}}", objects.branch);
    let tip = match answer(git, &["rev-parse", "-q", "--verify", &tip]) {
        // No repository is there any more.
        Err(GitError::NoRoot) => return Ok(None),
        Err(error @ GitError::Failed { .. }) => return Ok(Some(Left::Unread(error))),
        tip => tip?,
    };
    let Some(tip) = tip else { return Ok(None) };
    let is_there = entry_at(git, &tip, &offered.diff().path)?
        .is_some_and(|(mode, object)| mode == objects.mode && object == objects.is);
    if is_there && objects.is != objects.was {
        return match made_of(git, offered, message, &tip) {
            Ok(commit) => Ok(Some(Left::Commit {
                commit,
                lock: lock_of(git, offered)?,
            })),
            // Somebody made the same change.
            Err(Refusal::ChangedSince) => Ok(None),
            Err(why) => Err(why),
        };
    }
    Ok(lock_of(git, offered)?.map(Left::Lock))
}

/// What the last commit holds of the file, where a diff that was offered fits it or made it, on its branch, in
/// its repository, and where the repository asks nothing of a commit that Hive does not do.
fn fits(git: &Git, offered: &Offered, repository: Option<&ExternalId>) -> Result<Held, Refusal> {
    let objects = offered.objects()?;
    asks_nothing(git)?;
    let held = held(git, &offered.diff().path)?;
    // Asked of the commit that the new one stands on. Another repository does not hold it, so nothing is
    // committed there where the folder is exchanged for it later.
    if let Some(named) = repository
        && (git.first_commit_of(&held.head)?).is_some_and(|this| this != *named)
    {
        return Err(Refusal::OtherRepository);
    }
    if held.branch != objects.branch {
        return Err(Refusal::OtherBranch {
            shown: objects.branch.clone(),
            now: held.branch,
        });
    }
    if held.mode != objects.mode || (held.object != objects.was && held.object != objects.is) {
        return Err(Refusal::ChangedSince);
    }
    Ok(held)
}

/// Why a change is refused that does not pass the rails. One that does not fit the file is of another
/// version of it.
fn refused(why: Refused) -> Refusal {
    match why {
        Refused::Lines => Refusal::ChangedSince,
        why => Refusal::Rail(why),
    }
}

/// The commit that an acceptance of this diff made before it was stopped: the last one that changed the file,
/// by what it changed and by its message. `head` is the commit up to which it is looked for.
fn made_of(git: &Git, offered: &Offered, message: &str, head: &str) -> Result<String, Refusal> {
    let path = &*offered.diff().path;
    let literal = format!(":(top,literal){path}");
    let commit = git.line(&["rev-list", "-1", head, "--", &literal])?;
    let parents = git.line(&["rev-list", "-1", "--parents", &commit, "--"])?;
    let parent = parents.split(' ').nth(1).ok_or(Refusal::ChangedSince)?;
    let said = text_of(&git.bytes(&["cat-file", "commit", &commit], b"")?);
    let said = said.split_once("\n\n").map_or("", |(_, said)| said);
    if said.trim_end() != message.trim_end() || !is_the_diff(git, parent, &commit, offered)? {
        return Err(Refusal::ChangedSince);
    }
    Ok(commit)
}

/// Goes on where an acceptance was stopped after the branch had moved ([`made_of`]).
fn finish(git: &Git, offered: &Offered, message: &str, held: Held) -> Result<Accepted, Refusal> {
    let (path, objects) = (&*offered.diff().path, offered.objects()?);
    let commit = made_of(git, offered, message, &held.head)?;
    // Its own lock is made again, byte for byte, and becomes the index. Where there is none, the index
    // was written already, or the person took the lock away.
    let index = match entry_of(git, path)? {
        (_, entry) if entry == version(objects, false) => {
            Index::with(git, offered).is_ok_and(Index::done)
        }
        _ => true,
    };
    let before = offered.diff().reversed().apply(&held.text);
    let before = before.map_err(|_| Refusal::ChangedSince)?;
    let copied = match copy(git, path, &before, Some(&held.text)) {
        Ok(copy) if copy.was == copy.is => cleared(&copy.file).is_ok(),
        Ok(copy) => replace(&copy.file, &copy.was, &copy.is).is_ok(),
        // The person has written it since.
        Err(_) => true,
    };
    Ok(Accepted {
        commit,
        branch: held.branch,
        whole: index && copied,
    })
}

/// Whether a commit changes against another the one file, and that as the diff says.
fn is_the_diff(git: &Git, was: &str, is: &str, offered: &Offered) -> Result<bool, Refusal> {
    let objects = offered.objects()?;
    let version = |object: &str| Entry {
        mode: objects.mode.clone(),
        object: object.to_owned(),
    };
    let expected = [Change {
        path: offered.diff().path.clone(),
        was: Some(version(&objects.was)),
        is: Some(version(&objects.is)),
    }];
    let changes = Objects::open(git)?.changes(Some(was), is);
    let changes = changes.map_err(|error| GitError::Failed {
        command: "cat-file".to_owned(),
        said: error.to_string(),
    })?;
    Ok(changes == expected)
}

/// The entry of the index for a version of the file.
fn version(objects: &diff::Objects, after: bool) -> String {
    let object = if after { &objects.is } else { &objects.was };
    format!("{} {object} 0", objects.mode)
}

/// The entry of a file in the index as `<mode> <object> <side>`, behind the tag that git gives it. More
/// than one, and none, is no version of the file.
fn entry_of(git: &Git, path: &str) -> Result<(String, String), Refusal> {
    let literal = format!(":(top,literal){path}");
    let listed = git.parts(&["ls-files", "-v", "-s", "-z", "--", &literal])?;
    let [one] = listed.as_slice() else {
        return Err(Refusal::Staged);
    };
    let entry = one
        .strip_suffix(path)
        .and_then(|one| one.strip_suffix('\t'));
    let entry = entry.and_then(|entry| entry.split_once(' '));
    let (tag, entry) = entry.ok_or(Refusal::Staged)?;
    Ok((tag.to_owned(), entry.to_owned()))
}

/// Holds that the index has the file as the last commit has it, and looks at the working copy.
fn is_as_held(git: &Git, path: &str, held: &Held) -> Result<(), Refusal> {
    let (tag, entry) = entry_of(git, path)?;
    if entry != format!("{} {} 0", held.mode, held.object) {
        return Err(Refusal::Staged);
    }
    if tag != "H" {
        return Err(Refusal::Flagged);
    }
    Ok(())
}

/// The index as it is after a diff, whole, in a file of its own beside the one of the repository, which goes at
/// the drop.
struct Beside {
    /// The index of the repository.
    index: PathBuf,
    /// Its bytes, of which this one was made.
    was: Vec<u8>,
    /// The name of its lock.
    lock: PathBuf,
    /// This one.
    made: PathBuf,
    /// The lock of this one, which a git leaves that is ended as it writes it.
    begun: PathBuf,
    /// The entry of the file in it, as `update-index` takes it.
    entry: String,
}

/// The index of a repository, and the name of a file beside it with an ending more.
fn index_of(git: &Git) -> Result<(PathBuf, impl Fn(&str) -> PathBuf + use<>), Refusal> {
    let named = git.line(&["rev-parse", "--git-path", "index"])?;
    let index = std::path::absolute(git.folder().join(named)).map_err(not_written)?;
    let of = index.clone();
    Ok((index, move |ending: &str| {
        let mut name = of.file_name().unwrap_or_default().to_owned();
        name.push(ending);
        of.with_file_name(name)
    }))
}

fn not_written(error: std::io::Error) -> Refusal {
    Refusal::NotWritten(error.kind())
}

impl Beside {
    fn of(git: &Git, offered: &Offered) -> Result<Self, Refusal> {
        let (path, objects) = (&*offered.diff().path, offered.objects()?);
        let (index, beside) = index_of(git)?;
        let (lock, made, begun) = (beside(".lock"), beside(".hive"), beside(".hive.lock"));
        for left in [&made, &begun] {
            match std::fs::remove_file(left) {
                Err(error) if error.kind() != ErrorKind::NotFound => {
                    return Err(not_written(error));
                }
                _ => {}
            }
        }
        let was = std::fs::read(&index).map_err(not_written)?;
        // With the time of the old one: git holds the times of the files against it, to tell those that
        // were written as it was, and would else take one of them for unchanged.
        let time = std::fs::metadata(&index).and_then(|is| is.modified());
        let one = Self {
            index,
            was,
            lock,
            made,
            begun,
            entry: format!("{},{},{path}", objects.mode, objects.is),
        };
        let copied = std::fs::File::create(&one.made).and_then(|mut file| {
            file.write_all(&one.was)?;
            file.set_modified(time?)
        });
        copied.map_err(not_written)?;
        let other = git.clone().with("GIT_INDEX_FILE", &one.made);
        let (tag, entry) = entry_of(&other, path)?;
        if entry != version(objects, false) {
            return Err(Refusal::Staged);
        }
        if tag != "H" {
            return Err(Refusal::Flagged);
        }
        other.bytes(&["update-index", "--cacheinfo", &one.entry], b"")?;
        Ok(one)
    }

    /// Whether the lock is one that an acceptance of this diff took: it has the same bytes.
    fn is_the_lock(&self) -> Result<bool, Refusal> {
        let lock = std::fs::read(&self.lock).map_err(not_written)?;
        Ok(lock == std::fs::read(&self.made).map_err(not_written)?)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.made);
        let _ = std::fs::remove_file(&self.begun);
    }
}

/// The lock of the index that an acceptance of this diff left when it was stopped.
fn lock_of(git: &Git, offered: &Offered) -> Result<Option<PathBuf>, Refusal> {
    let (_, beside) = index_of(git)?;
    let lock = beside(".lock");
    if lock.symlink_metadata().is_err() {
        return Ok(None);
    }
    let is_its = match Beside::of(git, offered) {
        Ok(one) => match one.is_the_lock() {
            // The other command of git has ended in between.
            Err(Refusal::NotWritten(ErrorKind::NotFound)) => false,
            is => is?,
        },
        // The index holds another version of the file than an acceptance of this diff starts from.
        Err(Refusal::Staged | Refusal::Flagged) => false,
        Err(why) => return Err(why),
    };
    Ok(is_its.then_some(lock))
}

/// The lock of the index, which holds the index as it will be. It is taken away where it does not
/// become the index.
struct Index {
    git: Git,
    index: PathBuf,
    lock: PathBuf,
    /// The entry of the file as it will be.
    entry: String,
    is_done: bool,
}

impl Index {
    /// Makes the index with the file as it is after the diff, and takes the lock with it.
    fn with(git: &Git, offered: &Offered) -> Result<Self, Refusal> {
        let beside = Beside::of(git, offered)?;
        // The lock is there with all of its bytes or not at all.
        match std::fs::hard_link(&beside.made, &beside.lock) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                // One that a killed acceptance of this diff left has the same bytes.
                if !beside.is_the_lock()? {
                    return Err(Refusal::Busy);
                }
            }
            other => other.map_err(not_written)?,
        }
        let taken = Self {
            git: git.clone(),
            index: beside.index.clone(),
            lock: beside.lock.clone(),
            entry: beside.entry.clone(),
            is_done: false,
        };
        // Now nobody writes it. Whoever did in between is not undone.
        if std::fs::read(&beside.index).map_err(not_written)? != beside.was {
            return Err(Refusal::Busy);
        }
        Ok(taken)
    }

    /// Makes the lock the index, and says whether that was done.
    fn done(mut self) -> bool {
        self.is_done = std::fs::rename(&self.lock, &self.index).is_ok();
        if self.is_done {
            return true;
        }
        // Somebody holds the old one open, as a program that looks for viruses does. Git tries it for
        // a while itself.
        let _ = std::fs::remove_file(&self.lock);
        self.is_done = true;
        let args = ["update-index", "--cacheinfo", &self.entry];
        self.git.bytes(&args, b"").is_ok()
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        if !self.is_done {
            let _ = std::fs::remove_file(&self.lock);
        }
    }
}

/// How a file stands in the last commit of a checkout, by which it is told whether a proposal that waits
/// fits it still. `None` where that commit holds no such file, and where no branch is checked out. What only
/// stands in the way for a while, as a merge that is not finished, is asked for when it is accepted.
///
/// # Errors
///
/// Where git gave no answer.
pub fn now(git: &Git, path: &str) -> Result<Option<Now>, Unsaid> {
    let read = || -> Result<Option<Now>, GitError> {
        let Some(branch) = answer(git, &["symbolic-ref", "-q", "HEAD"])? else {
            return Ok(None);
        };
        let Some(head) = answer(git, &["rev-parse", "-q", "--verify", "HEAD^{commit}"])? else {
            return Ok(None);
        };
        let entry = entry_at(git, &head, path)?;
        Ok(entry.map(|(mode, object)| Now {
            version: object,
            branch: Some(branch),
            mode: Some(mode),
        }))
    };
    read().map_err(|_| Unsaid)
}

/// The mode and the object of a file in a commit, `None` where that holds nothing at its path.
fn entry_at(git: &Git, commit: &str, path: &str) -> Result<Option<(String, String)>, GitError> {
    let listed = git.parts(&["ls-tree", "-z", "--full-tree", commit, "--", path])?;
    Ok(listed.iter().find_map(|one| {
        let (entry, name) = one.split_once('\t')?;
        let mut parts = entry.split(' ');
        let (mode, _, object) = (parts.next()?, parts.next()?, parts.next()?);
        (name == path).then(|| (mode.to_owned(), object.to_owned()))
    }))
}

/// What the last commit holds of the file, where nothing stands in the way of another one.
fn held(git: &Git, path: &str) -> Result<Held, Refusal> {
    let branch = answer(git, &["symbolic-ref", "-q", "HEAD"])?.ok_or(Refusal::NoBranch)?;
    let head = answer(git, &["rev-parse", "-q", "--verify", "HEAD^{commit}"])?;
    let head = head.ok_or(Refusal::NoCommit)?;
    // One line for each name, which ends so where there is none.
    let names = UNFINISHED_NAMES.join("\n") + "\n";
    let there = git.bytes(&["cat-file", "--batch-check"], names.as_bytes())?;
    for (name, line) in UNFINISHED_NAMES.iter().zip(text_of(&there).lines()) {
        if !line.ends_with(" missing") {
            return Err(Refusal::Unfinished(name));
        }
    }
    let mut files = vec!["rev-parse"];
    files.extend(UNFINISHED.iter().flat_map(|name| ["--git-path", *name]));
    for (name, left) in UNFINISHED.iter().zip(git.line(&files)?.lines()) {
        if git.folder().join(left).symlink_metadata().is_ok() {
            return Err(Refusal::Unfinished(name));
        }
    }
    let mut attributes = vec!["check-attr", "-z"];
    attributes.extend(FILTERS);
    attributes.extend(["--", path]);
    let attributes = git.parts(&attributes)?;
    // Three parts each: the path, the attribute and its value.
    for (name, one) in FILTERS.iter().zip(attributes.as_chunks::<3>().0) {
        if !matches!(one[2].as_str(), "unspecified" | "unset") {
            return Err(Refusal::Filtered(name));
        }
    }

    let entry = entry_at(git, &head, path)?;
    let (mode, object) = entry.ok_or(Refusal::NotTracked)?;
    if !matches!(&*mode, "100644" | "100755") {
        return Err(Refusal::NoPlainFile);
    }
    let text = git.bytes(&["cat-file", "blob", &object], b"")?;
    Ok(Held {
        branch,
        head,
        mode,
        object,
        text: String::from_utf8(text).map_err(|_| Refusal::NoText)?,
    })
}

/// The file of the working copy.
struct Copy {
    file: PathBuf,
    /// Its bytes as they stand.
    was: Vec<u8>,
    /// Its bytes as they have to stand afterwards.
    is: Vec<u8>,
}

/// The file of the working copy, where it holds `before`, with a CR before each LF where git holds none
/// or without one, or `after` already, and no link stands in its path.
fn copy(git: &Git, path: &str, before: &str, after: Option<&str>) -> Result<Copy, Refusal> {
    let mut file = git.folder().to_owned();
    let mut names = path.split('/').peekable();
    while let Some(name) = names.next() {
        file.push(name);
        let is = file.symlink_metadata().map_err(|_| Refusal::Edited)?;
        let last = names.peek().is_none();
        if !(if last { is.is_file() } else { is.is_dir() }) {
            return Err(Refusal::NoPlainFile);
        }
    }
    let was = std::fs::read(&file).map_err(|_| Refusal::Edited)?;
    // Windows moves no other file to the place of one that is read-only.
    if cfg!(windows) && file.metadata().is_ok_and(|is| is.permissions().readonly()) {
        return Err(Refusal::NotWritten(ErrorKind::PermissionDenied));
    }
    let after = after.unwrap_or(before);
    for with_cr in [false, true] {
        // A file with some ends of one sort and some of the other is not one that git would write.
        if with_cr && (before.contains('\r') || after.contains('\r')) {
            break;
        }
        let written = |text: &str| {
            let text = if with_cr {
                text.replace('\n', "\r\n")
            } else {
                text.to_owned()
            };
            text.into_bytes()
        };
        let is = written(after);
        if was == written(before) || was == is {
            return Ok(Copy { file, was, is });
        }
    }
    Err(Refusal::Edited)
}

/// What a command printed, as text without the end of its last line.
fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end().to_owned()
}

/// What a command prints, `None` where it ends with 1, by which git says that there is none.
fn answer(git: &Git, args: &[&str]) -> Result<Option<String>, GitError> {
    let output = git.run(args, b"")?;
    match output.status.code() {
        Some(0) => {
            let text = String::from_utf8_lossy(&output.stdout);
            Ok(Some(text.trim_end_matches(['\r', '\n', '\0']).to_owned()))
        }
        Some(1) => Ok(None),
        _ => Err(GitError::Failed {
            command: args.first().copied().unwrap_or_default().to_owned(),
            said: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        }),
    }
}

/// Whether the repository asks something of its commits that Hive does not do: a hook that judges
/// them, or a signature.
fn asks_nothing(git: &Git) -> Result<(), Refusal> {
    let signs = ["config", "--type=bool", "--get", "commit.gpgSign"];
    if answer(git, &signs)?.as_deref() == Some("true") {
        return Err(Refusal::Signs);
    }
    for name in ["GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"] {
        if !git.run(&["var", name], b"")?.status.success() {
            return Err(Refusal::NoAuthor);
        }
    }
    // A hook that the settings name runs beside those of the folder of hooks.
    let named = [
        "config",
        "--name-only",
        "--get-regexp",
        r"^hook\..*\.command$",
    ];
    if let Some(named) = answer(git, &named)? {
        let first = named.lines().next().unwrap_or_default();
        return Err(Refusal::Hook(first.to_owned()));
    }
    // The folder of hooks as the repository says it: the last setting that is not Hive's own, which
    // comes last of all.
    let setting = "core.hooksPath";
    let set = [
        "config",
        "--type=path",
        "--show-scope",
        "--get-all",
        setting,
    ];
    let set = answer(git, &set)?.unwrap_or_default();
    let mut set = set.lines().filter_map(|line| line.split_once('\t'));
    let folder = set.rfind(|(scope, _)| *scope != "command");
    let folder: PathBuf = match folder {
        // A folder on another machine is not asked for.
        Some((_, path)) if path.starts_with("//") || path.starts_with(r"\\") => {
            return Err(Refusal::Hook(setting.to_owned()));
        }
        Some((_, path)) => git.folder().join(path),
        None => {
            let common = git.line(&["rev-parse", "--git-common-dir"])?;
            git.folder().join(common).join("hooks")
        }
    };
    for name in JUDGING {
        if runs(&folder.join(name)) || (cfg!(windows) && runs(&folder.join(format!("{name}.exe"))))
        {
            return Err(Refusal::Hook((*name).to_owned()));
        }
    }
    Ok(())
}

/// Whether git would run a file as a hook.
fn runs(file: &Path) -> bool {
    let Ok(is) = file.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        is.is_file() && is.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    is.is_file()
}

/// Writes the tree of a commit with the entry of one file replaced, and gives its id. Each folder
/// above the file is a tree of its own, so they are made from the file up.
fn tree_with(git: &Git, commit: &str, path: &str, entry: &str) -> Result<String, Refusal> {
    let mut entry = entry.to_owned();
    let mut below = path;
    loop {
        let (folder, name) = below.rsplit_once('/').unwrap_or(("", below));
        let tree = format!("{commit}:{folder}");
        let listed = git.bytes(&["ls-tree", "-z", "--full-tree", &tree], b"")?;
        let mut made: Vec<u8> = Vec::with_capacity(listed.len());
        let mut replaced = 0;
        for one in listed.split_inclusive(|byte| *byte == 0) {
            let tab = one.iter().position(|byte| *byte == b'\t');
            let is_it =
                tab.is_some_and(|tab| one[tab + 1..].strip_suffix(b"\0") == Some(name.as_bytes()));
            if is_it {
                made.extend(format!("{entry}\t{name}\0").as_bytes());
                replaced += 1;
            } else {
                made.extend(one);
            }
        }
        if replaced != 1 {
            return Err(Refusal::NotTheDiff);
        }
        // An object that a partial clone lacks stays as it is named.
        let tree = git.bytes(&["mktree", "-z", "--missing"], &made)?;
        let tree = String::from_utf8_lossy(&tree).trim().to_owned();
        if folder.is_empty() {
            return Ok(tree);
        }
        entry = format!("040000 tree {tree}");
        below = folder;
    }
}

/// The name beside a file under which it is written, with nothing left there by a killed acceptance. It
/// is one that nobody gives a file of their own.
fn cleared(file: &Path) -> Result<PathBuf, Refusal> {
    let mut name = std::ffi::OsString::from(".");
    name.push(file.file_name().unwrap_or_default());
    name.push(".hive-writes.tmp");
    let beside = file.with_file_name(name);
    match std::fs::remove_file(&beside) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Refusal::NotWritten(error.kind())),
        _ => Ok(beside),
    }
}

/// Puts `with` in the place of a file that holds `was`: written beside it and moved onto its name,
/// so that a reader never sees half of it.
pub(super) fn replace(file: &Path, was: &[u8], with: &[u8]) -> Result<(), Refusal> {
    let failed = |error: std::io::Error| Refusal::NotWritten(error.kind());
    let beside = cleared(file)?;
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            // Nobody else reads it before it has the rights of the file.
            options.mode(0o600);
        }
        let mut out = options.open(&beside).map_err(failed)?;
        out.write_all(with).map_err(failed)?;
        out.sync_all().map_err(failed)?;
        drop(out);
        let rights = std::fs::metadata(file).map_err(failed)?.permissions();
        std::fs::set_permissions(&beside, rights).map_err(failed)?;
        // The last look before the move: what somebody wrote in the meantime is not lost.
        if std::fs::read(file).map_err(failed)? != was {
            return Err(Refusal::Edited);
        }
        std::fs::rename(&beside, file).map_err(failed)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    written
}
