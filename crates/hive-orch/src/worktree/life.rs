//! The next step of the life of one worktree.

use core::time::Duration;

use super::look::{Commit, Head, Ignored, Look, Name, Why, keeps};

/// How often what holds a worktree back for a moment is asked for again, before it is kept for it.
///
/// A scanner or an editor lets go of a folder within seconds, and most compiler servers end themselves within a
/// quarter of an hour without work. Eight waits that begin with five seconds and double end after 21 minutes, which
/// is behind both. The server of a build tool that stays for hours keeps the worktree, and the person is told.
pub const TRIES: u32 = 8;

/// The first of these waits. Each is twice the one before, and the last one stands for as long as the run goes on.
const WAIT_FIRST: Duration = Duration::from_secs(5);

/// What the log holds of a worktree.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Recorded {
    /// Hive will make it, from this commit.
    Planned {
        /// The commit that it starts from.
        base: Commit,
    },
    /// It stands.
    Made,
    /// A look found nothing to lose, and Hive takes it away.
    Removing {
        /// The last commit of its branch.
        tip: Commit,
        /// Whether the branch goes with it.
        branch_goes: bool,
    },
    /// Nothing of it is left.
    Removed,
    /// Hive looked and left it.
    Kept {
        /// Whether `worktree.made` stands before it and no `worktree.removing`. One that never was whole, and one of
        /// which Hive had begun to take something away, is no place for an agent.
        made: bool,
        /// Where the last `worktree.kept` says that it lies.
        at: Place,
    },
}

/// What is wanted of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wanted {
    /// It stands: its agent will work or works in it.
    Stands,
    /// It goes, if nothing is lost by it: its agent ended, or got another one.
    Goes {
        /// Whether the run is over. Until then what holds it back for a moment is asked for again and again. Once
        /// it is, the worktree is kept after [`TRIES`], so that the person is told where it lies and why.
        over: bool,
        /// Whether one that the log says is kept is looked at again. It is where its agent worked in it since the last
        /// `worktree.kept` and ended, and where the person asked for it since then. The look decides as for any
        /// other, and the next word of the log about it ends this.
        again: bool,
    },
}

/// What stands under one of the two names of its folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folder {
    /// Nothing, for sure.
    Missing,
    /// Something, whatever it is.
    There,
    /// It could not be told.
    Unknown,
}

/// What `git worktree list` says of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// No worktree under either name, and none on the branch of Hive. One that somebody moved to a name of their
    /// own and took to another branch is listed as no more than that: it is theirs, and nobody can tell it from
    /// any other of theirs.
    Missing,
    /// A worktree under this name. The folder itself is there and not a link to one, and the link of git in it leads
    /// back to the entry.
    At(Name),
    /// One that is not whole, or that leads somewhere else: its folder is gone or has no link, or somebody moved it
    /// to a name of their own.
    Other,
    /// It could not be told, as where the repository itself is not there.
    Unknown,
}

/// A branch, tag or remote branch as it stood when it was read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ref {
    /// Its full name, as `refs/heads/main`.
    pub name: String,
    /// What it held itself, which git verifies: a commit, or for an annotated tag the id of the tag, which is
    /// not that of the commit to which the tag leads.
    pub at: Commit,
}

/// Which other ref holds the last commit of a branch. A branch of Hive's holds none for another, and neither does a
/// ref that only leads to the branch itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Holder {
    /// This one.
    By(Ref),
    /// None, for sure.
    Nobody,
    /// It could not be told.
    Unknown,
}

/// What the name of its branch leads to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Branch {
    /// Nothing, for sure.
    Missing,
    /// A commit.
    At {
        /// The commit.
        tip: Commit,
        /// Whether Hive made the branch for this worktree. Its reflog begins with words of Hive that name the
        /// worktree, and nothing else says so: the name and the commit may be those of a branch of the person
        /// or of another home. `false` as well where that could not be told.
        made: bool,
        /// Which other ref holds the commit.
        holder: Holder,
        /// Whether a checkout beside this worktree stands on the branch. One that rebases the branch does, and one
        /// that began a bisect on it, though the `HEAD` is on no branch for that time. `git branch` refuses to
        /// delete it for both, but the transaction of `git update-ref` asks for no checkout at all.
        checked_out: Option<bool>,
    },
    /// It could not be told.
    Unknown,
}

/// What stands on the disk. It is read anew right before each question to [`Life::next`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    /// What stands under its own name.
    pub folder: Folder,
    /// What stands under the other name.
    pub going: Folder,
    /// Its entry in the repository.
    pub entry: Entry,
    /// Its branch.
    pub branch: Branch,
    /// Whether a git still runs for this worktree that nobody waits for any more, or anything that such a git
    /// started: a git outlives a daemon that is killed. `None` where that could not be told.
    pub git_runs: Option<bool>,
}

/// Where the worktree lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Under its name.
    Plain,
    /// Under the other name.
    Going,
    /// Something stands under both, and nobody can say which of the two it is.
    Both,
    /// Under neither.
    Nowhere,
    /// It could not be told.
    Unknown,
}

/// Why its branch stays, though the worktree goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stays {
    /// Nothing says that Hive made it.
    NotOurs,
    /// It leads to another commit than it did.
    Moved,
    /// Another checkout stands on it.
    CheckedOut,
    /// No other branch, tag or remote branch holds its last commit.
    NotHeld,
    /// `worktree.removing` says that it stays, though nothing speaks for that now.
    Recorded,
    /// It could not be deleted.
    NotDeleted,
    /// It could not be told whether it is still there, what it leads to or what holds that.
    Unread,
}

/// What holds the next step back for now, so that the run says it to the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// It could not be told what stands there or what is in it.
    Unread,
    /// Something of it could not be deleted. What was not is whole.
    NotDeleted,
    /// A process works in it, or its folder could not be moved.
    InUse,
    /// A git still works on it for which nobody waits any more.
    GitRuns,
}

/// The one thing to do now. Each git is waited for, and one that ends with anything but 0 did not do it, whatever it
/// did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Act {
    /// Nothing: it is as it is wanted.
    Rest,
    /// Make the branch with `git update-ref`, only where there is none, with a reflog that begins with the words of
    /// Hive for this worktree. Then make the worktree on it with `git worktree add`, and lock it. Git refuses a
    /// folder that holds anything, and where it fails or is ended it takes the folder away again with all that is in
    /// it. No hook runs in it: a repository may name a folder in its own tree for them, into which a session
    /// writes. [`Life::added`] is told where all of it ended well.
    Add,
    /// Look into the folder, under the name that it has now, and tell [`Life::looked`].
    Look,
    /// Write `worktree.made`.
    SayMade,
    /// Take the lock of Hive off it and move it to its other name with `git worktree move`, and lock it again where
    /// that failed. The entry goes with the folder. Git makes no folder above the new name, so that is made first.
    /// `git worktree unlock` ends with an error where no lock is, as after a daemon that was ended between the
    /// two, and that is no failure. Git refuses to move where the person locked it, and on Windows it fails as a
    /// whole while a process works in the folder.
    Move,
    /// Write `worktree.removing`.
    SayRemoving {
        /// The last commit of its branch.
        tip: Commit,
        /// Whether the branch goes with it.
        branch_goes: bool,
        /// What goes that the repository ignores.
        ignored: Ignored,
    },
    /// Delete what the repository ignores in it, under the other name, with `git clean -dX -f`. It is the long part of
    /// the deletion, and what fails in it leaves the worktree whole. A link that is ignored goes as a link, a junction
    /// too. The look before it asks for what would not: a junction in the place of a folder of the commit, and a
    /// repository.
    Slim,
    /// Take the folder and the entry away with `git worktree remove`, without force. Git asks once more by itself and
    /// refuses where a file is changed or untracked, or a submodule was ever there.
    Remove,
    /// Delete the branch in one transaction of `git update-ref`: it verifies that `holder` still leads to the
    /// commit that was read, and deletes the branch only from `tip`. If either is not so, nothing is done.
    DropBranch {
        /// The last commit of the branch.
        tip: Commit,
        /// The ref that holds it.
        holder: Ref,
    },
    /// Write `worktree.removed`. The two folders of the run above the names go after that, by a call that fails while
    /// anything is in them.
    SayRemoved {
        /// Why its branch is still there, where it is.
        branch: Option<Stays>,
        /// Whether something else stands under its name, which Hive leaves there.
        beside: bool,
    },
    /// Write `worktree.kept`.
    SayKept {
        /// Under which name it lies.
        at: Place,
        /// The last commit of its branch, where it was read.
        tip: Option<Commit>,
        /// The commit on which it stands, where that is on no branch.
        head: Option<Commit>,
        /// How many files of that commit are not there, where a look told it.
        gone: Option<u64>,
        /// Why it stays, one reason at least.
        why: Vec<Why>,
    },
    /// It is wanted, and no agent can work in it: it does not stand under its name, or never was whole. The agent gets
    /// another one, and this one is wanted to go from then on.
    Another,
    /// Something holds it back for now. The run says to the person what it is and under which names the worktree may
    /// lie, and no worker is started in it. The caller asks again with the same [`Life`] after the wait.
    Later {
        /// What it is.
        trouble: Trouble,
        /// How long to wait at the least.
        wait: Duration,
    },
}

/// A step that changes something on the disk. Each is tried once until [`Act::Later`] is said.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Add,
    Move,
    Slim,
    Remove,
    DropBranch,
}

impl Act {
    fn step(&self) -> Option<Step> {
        match self {
            Self::Add => Some(Step::Add),
            Self::Move => Some(Step::Move),
            Self::Slim => Some(Step::Slim),
            Self::Remove => Some(Step::Remove),
            Self::DropBranch { .. } => Some(Step::DropBranch),
            Self::Rest
            | Self::Look
            | Self::SayMade
            | Self::SayRemoving { .. }
            | Self::SayRemoved { .. }
            | Self::SayKept { .. }
            | Self::Another
            | Self::Later { .. } => None,
        }
    }
}

/// What stands on the disk, as a whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stands {
    /// The worktree, whole, under this name.
    Whole(Name),
    /// Neither an entry nor anything under the other name.
    Nothing,
    /// Anything else: a part of it, or something of somebody else.
    Parts,
    /// It could not be told.
    Unread,
}

impl Seen {
    fn stands(&self) -> Stands {
        match (self.folder, self.going, self.entry) {
            (Folder::Unknown, _, _) | (_, Folder::Unknown, _) | (_, _, Entry::Unknown) => {
                Stands::Unread
            }
            (Folder::There, _, Entry::At(Name::Plain)) => Stands::Whole(Name::Plain),
            (_, Folder::There, Entry::At(Name::Going)) => Stands::Whole(Name::Going),
            (_, Folder::Missing, Entry::Missing) => Stands::Nothing,
            _ => Stands::Parts,
        }
    }
}

/// What the daemon knows of a worktree beside the log and the disk, from its start on until the worktree rests. It
/// is never written down, so nothing in it outlives a daemon.
///
/// A look serves the one act that comes right after it, and a step that was tried once is not tried again until
/// [`Act::Later`] was said. Of that only the number is known afterwards, until the log has another word. Where the
/// agent is wanted again, or is no longer, all of it is forgotten.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Life {
    /// Whether the agent was wanted at the last question.
    stands: Option<bool>,
    /// Whether the run was over at the last question.
    over: bool,
    look: Option<Look>,
    tried: Vec<Step>,
    /// Whether the worktree was made by this daemon, and all of it ended well.
    added: bool,
    /// How often [`Act::Later`] was said since the last word of the log.
    laters: u32,
    last: Option<Act>,
}

impl Life {
    /// The one thing to do now for a worktree that the log holds so, that is wanted so and of which this was
    /// seen just now. The caller does it, and asks again whether it came about or not.
    pub fn next(&mut self, recorded: &Recorded, wanted: Wanted, seen: &Seen) -> Act {
        let stands = wanted == Wanted::Stands;
        if self.stands != Some(stands) {
            *self = Self::default();
        } else if matches!(self.last, Some(Act::Later { .. })) {
            *self = Self {
                laters: self.laters,
                ..Self::default()
            };
        }
        self.stands = Some(stands);
        self.over = matches!(wanted, Wanted::Goes { over: true, .. });
        let act = match wanted {
            Wanted::Stands => self.stands(recorded, seen),
            Wanted::Goes { again, .. } => self.goes(recorded, again, seen),
        };
        self.look = None;
        self.tried.extend(act.step());
        match act {
            Act::Later { .. } => self.laters = self.laters.saturating_add(1),
            Act::SayMade
            | Act::SayRemoving { .. }
            | Act::SayRemoved { .. }
            | Act::SayKept { .. } => self.laters = 0,
            _ => {}
        }
        self.last = Some(act.clone());
        act
    }

    /// The look that [`Act::Look`] asked for.
    pub fn looked(&mut self, look: Look) {
        self.look = Some(look);
    }

    /// The [`Act::Add`] that was asked for ended well, each part of it.
    pub fn added(&mut self) {
        self.added = self.last == Some(Act::Add);
    }

    /// Its agent is wanted: it is made, or stands, or the agent gets another one. Nothing is taken away.
    fn stands(&self, recorded: &Recorded, seen: &Seen) -> Act {
        let planned = match recorded {
            Recorded::Planned { .. } => true,
            Recorded::Made | Recorded::Kept { made: true, .. } => false,
            Recorded::Removing { .. } | Recorded::Removed | Recorded::Kept { made: false, .. } => {
                return Act::Another;
            }
        };
        if let Some(trouble) = held(seen) {
            return self.later(trouble, seen);
        }
        match seen.stands() {
            // No look: git may call a worktree changed the moment it made it, where the attributes ask for other line
            // ends than the commit has.
            Stands::Whole(Name::Plain) if planned && self.added => Act::SayMade,
            Stands::Whole(Name::Plain) if !planned => Act::Rest,
            Stands::Nothing if planned && self.is_free(seen) => Act::Add,
            _ => Act::Another,
        }
    }

    /// Whether nothing stands in the way of the making, which is tried once.
    fn is_free(&self, seen: &Seen) -> bool {
        let is_free = seen.folder == Folder::Missing && seen.branch == Branch::Missing;
        is_free && !self.tried.contains(&Step::Add)
    }

    /// It goes, if nothing is lost by it.
    fn goes(&self, recorded: &Recorded, again: bool, seen: &Seen) -> Act {
        match recorded {
            Recorded::Removed => return Act::Rest,
            // A daemon was ended after it moved one that was looked at again, and before the log had a word of it.
            Recorded::Kept { at, .. } if *at == Place::Plain && seen.stands() == GOING => {}
            Recorded::Kept { .. } if !again => return Act::Rest,
            _ => {}
        }
        if let Some(trouble) = held(seen) {
            return self.later(trouble, seen);
        }
        match (recorded, seen.stands()) {
            (Recorded::Planned { base }, Stands::Nothing) => self.branch(base, true, seen),
            // Another took one of its names before anything was made.
            (Recorded::Planned { base }, _) if seen.entry == Entry::Missing => {
                self.branch(base, true, seen)
            }
            (Recorded::Removing { .. }, GOING) => self.removing(seen),
            (Recorded::Removing { tip, branch_goes }, Stands::Nothing) => {
                self.branch(tip, *branch_goes, seen)
            }
            // Somebody moved it back.
            (Recorded::Removing { .. }, _) => self.kept(seen, vec![Why::Moved]),
            (_, Stands::Whole(at)) => self.whole(at, seen),
            // A part of it, or somebody moved it or took it away.
            _ => self.kept(seen, vec![Why::Moved]),
        }
    }

    /// One that stands whole under one of its names, and that the log does not say goes yet.
    fn whole(&self, at: Name, seen: &Seen) -> Act {
        let (tip, ignored) = match self.looked_at(at, seen) {
            Ok(found) => found,
            Err(act) => return act,
        };
        match at {
            // Git would move the folder into the one that stands there.
            Name::Plain if seen.going != Folder::Missing => self.kept(seen, vec![Why::Blocked]),
            Name::Plain => self.once(Step::Move, Act::Move, Trouble::InUse, seen),
            Name::Going => match fate(seen, &tip) {
                Fate::Stays(Stays::Unread) => self.later(Trouble::Unread, seen),
                fate => Act::SayRemoving {
                    tip,
                    branch_goes: matches!(fate, Fate::Goes(_)),
                    ignored,
                },
            },
        }
    }

    /// One that the log says will go, whole under the other name.
    fn removing(&self, seen: &Seen) -> Act {
        let (step, act) = match self.looked_at(Name::Going, seen) {
            Ok((_, ignored)) if ignored.count > 0 => (Step::Slim, Act::Slim),
            Ok(_) => (Step::Remove, Act::Remove),
            Err(act) => return act,
        };
        self.once(step, act, Trouble::NotDeleted, seen)
    }

    /// The commit on which it stands and what is ignored in it, where a look right before found nothing to lose, and
    /// else what to do.
    fn looked_at(&self, at: Name, seen: &Seen) -> Result<(Commit, Ignored), Act> {
        let look = self.look.as_ref().filter(|look| look.at == at);
        let look = look.ok_or(Act::Look)?;
        let why = keeps(look);
        match (&look.head, &look.ignored) {
            (Some((_, tip)), Some(ignored)) if why.is_empty() => Ok((tip.clone(), ignored.clone())),
            _ if why.iter().all(|why| why.may_pass()) && !self.is_given_up() => {
                let in_use = why.contains(&Why::InUse);
                let trouble = if in_use {
                    Trouble::InUse
                } else {
                    Trouble::Unread
                };
                Err(self.later(trouble, seen))
            }
            _ => Err(self.kept(seen, why)),
        }
    }

    /// The branch of one of which nothing else is left.
    fn branch(&self, tip: &Commit, goes: bool, seen: &Seen) -> Act {
        let (stays, trouble) = match fate(seen, tip) {
            Fate::Gone => (None, None),
            Fate::Stays(Stays::Unread) => (Some(Stays::Unread), Some(Trouble::Unread)),
            Fate::Stays(stays) => (Some(stays), None),
            Fate::Goes(_) if !goes => (Some(Stays::Recorded), None),
            Fate::Goes(_) if self.tried.contains(&Step::DropBranch) => {
                (Some(Stays::NotDeleted), Some(Trouble::NotDeleted))
            }
            Fate::Goes(holder) => {
                let tip = tip.clone();
                return Act::DropBranch { tip, holder };
            }
        };
        match trouble {
            Some(trouble) if !self.is_given_up() => self.later(trouble, seen),
            _ => Act::SayRemoved {
                branch: stays,
                beside: seen.folder != Folder::Missing,
            },
        }
    }

    /// A step that was not tried since the last wait, and else the trouble that it failed.
    fn once(&self, step: Step, act: Act, trouble: Trouble, seen: &Seen) -> Act {
        if self.tried.contains(&step) {
            return self.later(trouble, seen);
        }
        act
    }

    /// Whether what holds it back is not waited for any more.
    fn is_given_up(&self) -> bool {
        self.over && self.laters >= TRIES
    }

    /// It is asked for again after a wait, and kept for this trouble once that is given up.
    fn later(&self, trouble: Trouble, seen: &Seen) -> Act {
        if self.is_given_up() {
            let why = match trouble {
                Trouble::Unread => Why::Unread,
                Trouble::NotDeleted => Why::NotDeleted,
                Trouble::InUse | Trouble::GitRuns => Why::InUse,
            };
            return self.kept(seen, vec![why]);
        }
        let wait = WAIT_FIRST * 2_u32.pow(self.laters.min(TRIES - 1));
        Act::Later { trouble, wait }
    }

    /// It stays where it lies, and the log says where that is, how much of it is there, and why.
    fn kept(&self, seen: &Seen, why: Vec<Why>) -> Act {
        let look = self.look.as_ref();
        Act::SayKept {
            at: match (seen.stands(), seen.folder, seen.going) {
                (Stands::Unread, ..) => Place::Unknown,
                (Stands::Whole(Name::Plain), ..) => Place::Plain,
                (Stands::Whole(Name::Going), ..) => Place::Going,
                (_, Folder::There, Folder::There) => Place::Both,
                (_, Folder::There, _) => Place::Plain,
                (_, _, Folder::There) => Place::Going,
                _ => Place::Nowhere,
            },
            tip: match &seen.branch {
                Branch::At { tip, .. } => Some(tip.clone()),
                Branch::Missing | Branch::Unknown => None,
            },
            head: look.and_then(|look| match &look.head {
                Some((Head::Nowhere, commit)) => Some(commit.clone()),
                _ => None,
            }),
            gone: look.and_then(|look| look.gone),
            why,
        }
    }
}

/// It stands whole under the other name.
const GOING: Stands = Stands::Whole(Name::Going);

/// What holds back whatever is next: what stands there could not be told, or may change under a git that still runs.
fn held(seen: &Seen) -> Option<Trouble> {
    match seen.git_runs {
        Some(true) => Some(Trouble::GitRuns),
        Some(false) if seen.stands() != Stands::Unread => None,
        _ => Some(Trouble::Unread),
    }
}

/// What becomes of the branch once the folder and the entry are gone.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Fate {
    /// There is none.
    Gone,
    /// It is deleted, since this ref holds its last commit.
    Goes(Ref),
    /// It stays.
    Stays(Stays),
}

/// What becomes of a branch that led to `tip`, by what was read of it just now.
fn fate(seen: &Seen, tip: &Commit) -> Fate {
    let Branch::At {
        tip: at,
        made,
        holder,
        checked_out,
    } = &seen.branch
    else {
        let gone = seen.branch == Branch::Missing;
        return if gone {
            Fate::Gone
        } else {
            Fate::Stays(Stays::Unread)
        };
    };
    match (holder, checked_out) {
        _ if !made => Fate::Stays(Stays::NotOurs),
        _ if at != tip => Fate::Stays(Stays::Moved),
        (_, Some(true)) => Fate::Stays(Stays::CheckedOut),
        (Holder::Nobody, _) => Fate::Stays(Stays::NotHeld),
        (Holder::By(holder), Some(false)) => Fate::Goes(holder.clone()),
        (Holder::By(_) | Holder::Unknown, _) => Fate::Stays(Stays::Unread),
    }
}
