//! A model of a repository and a disk, in which a git is ended between any two of its steps, or goes on without the
//! daemon that started it, a step fails halfway, something cannot be read, and an agent and the person go on
//! working, also in a folder that goes. No work is lost, nothing that Hive did not make is touched, and every
//! worktree comes to an end.
//!
//! The steps are those that git takes. What it was seen to do where it is ended in one, or where it does not see
//! what it deletes, stands beside it.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::strategy::config;
use proptest::collection::vec;
use proptest::prelude::*;

use super::*;

/// The commit from which the worktree is made, and one of somebody else.
const BASE: u8 = 1;
const ELSEWHERE: u8 = 200;

/// How many files the base has.
const FILES: usize = 3;

/// The most acts from any state to the end: a few for each word of the log, and as many for each wait.
const ACTS_MOST: usize = 200;

/// A process that never lets go of the folder.
const FOR_GOOD: u32 = u32::MAX;

/// What stands under a name on the disk.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Stands {
    Nothing,
    /// A folder that git made for Hive.
    Folder(Files),
    /// A folder of somebody else.
    Foreign,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Files {
    /// Whether the link of git is in it.
    link: bool,
    /// Which files of the last commit are.
    base: [bool; FILES],
    /// Whether there is a file that the repository ignores.
    ignored: bool,
    /// The work that stands in a repository of its own.
    nested: BTreeMap<u8, Nested>,
    /// The work in the folder of a submodule that is not filled. Git says nothing of it.
    unseen: BTreeSet<u8>,
    /// Whether a junction stands in the place of a folder of the commit, and leads to that of the person. Git takes
    /// it for the folder.
    junction: bool,
    /// The work that is in no commit and that git sees.
    work: BTreeSet<u8>,
}

/// Where a repository stands within the worktree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nested {
    /// Within what is ignored, with its `.git` in it. Git leaves it.
    Usual,
    /// Within what is ignored, a bare one. Git deletes it with the rest.
    Bare,
    /// Within what is ignored, with its git folder apart from its files. Git deletes both.
    Apart,
    /// In a folder of the commit. Git says nothing of it.
    InTheCommit,
}

impl Files {
    /// The work in it that no commit holds.
    fn pieces(&self) -> BTreeSet<u8> {
        let all = self.work.iter().chain(&self.unseen);
        all.chain(self.nested.keys()).copied().collect()
    }

    /// Whether anything stands in it that git deletes without a word.
    fn is_unseen(&self) -> bool {
        self.junction || !self.unseen.is_empty() || !self.nested.is_empty()
    }
}

impl Stands {
    fn files(&self) -> Option<&Files> {
        match self {
            Self::Folder(files) => Some(files),
            Self::Nothing | Self::Foreign => None,
        }
    }

    fn files_mut(&mut self) -> Option<&mut Files> {
        match self {
            Self::Folder(files) => Some(files),
            Self::Nothing | Self::Foreign => None,
        }
    }

    /// Whether it is a folder with the link of git in it.
    fn is_linked(&self) -> bool {
        self.files().is_some_and(|files| files.link)
    }

    fn holds(&self, piece: u8) -> bool {
        self.files()
            .is_some_and(|files| files.pieces().contains(&piece))
    }
}

/// Who locked the entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lock {
    Hive,
    Person,
}

/// The entry of the repository for the worktree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Held {
    /// Whether git wrote all of it. It lists no other one.
    whole: bool,
    /// The name of the folder to which it leads, or `None` for one that somebody gave it.
    leads: Option<Name>,
    lock: Option<Lock>,
    /// The commit of its `HEAD`, where that is on no branch.
    head: Option<u8>,
    /// Whether it has an index. Git writes it after the files.
    index: bool,
    /// Whether a commit was made in it, which leaves a file of its message there.
    committed: bool,
    /// Whether a rebase in it is not over.
    rebases: bool,
}

impl Held {
    /// Whether somebody moved it to a name of their own and left the branch of Hive.
    fn is_theirs(&self) -> bool {
        self.whole && self.leads.is_none() && self.head.is_some()
    }

    /// The names in it.
    fn names(&self) -> Vec<String> {
        let mut all = vec!["HEAD", "commondir", "gitdir", "index", "logs", "refs"];
        all.extend(self.lock.map(|_| "locked"));
        all.extend(self.committed.then_some("COMMIT_EDITMSG"));
        all.extend(self.rebases.then_some("rebase-merge"));
        names(&all)
    }
}

/// The least thing that an act does, between two of which it may be ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    MakeBranch,
    BeginEntry,
    MakeFolder,
    MakeWhole,
    WriteFile(usize),
    WriteIndex,
    Lock,
    Unlock,
    MoveFolder,
    MoveEntry,
    DeleteIgnored,
    /// Git asks for itself whether the worktree is clean.
    Check,
    DeleteFile(usize),
    Unlink,
    DropFolder,
    DropEntry,
    DropBranch,
    Say,
}

/// What happens next.
#[derive(Clone, Copy, Debug)]
enum Happens {
    /// The daemon does the next act.
    Goes,
    /// It is ended with its git after so many steps of it.
    Ended(u8),
    /// It is ended, and its git goes on without it.
    EndedAlone(u8),
    /// That git does its next step.
    GitGoes,
    /// That git ends with an error.
    GitFails,
    /// The act ends with an error after so many steps.
    Fails(u8),
    /// Somebody writes a file into the worktree.
    Writes,
    /// Somebody writes a file into it that the repository ignores.
    Builds,
    /// Somebody works in a repository of its own within the worktree.
    Nests(Nested),
    /// Somebody writes into the folder of a submodule that is not filled.
    Vendors,
    /// Somebody puts a junction in the place of a folder of the commit.
    Junctions,
    /// Somebody begins a rebase, or ends it.
    Rebases(bool),
    /// A process works in the folder, for so many ticks or for good.
    Holds(u32),
    /// Somebody deletes a file of it.
    Deletes(usize),
    /// The worker leaves its branch and goes on without one.
    Detaches,
    /// Everything in it is committed.
    Commits,
    /// The person merges the branch into one of their own.
    Merges,
    /// The branch of the person that held the commits is deleted.
    HolderGoes,
    /// The same between the reading of the disk and the act that follows it.
    HolderGoesBeforeTheAct,
    /// The agent ends.
    AgentEnds,
    /// It is wanted again.
    AgentGoesOn,
    /// The person asks for a worktree that is kept.
    PersonAsks,
    /// The person deletes the folder, with all that is in it.
    FolderGoes,
    /// The person puts a folder of their own where there is none.
    FolderComes(Name),
    /// The person moves the folder back from its other name, with git or without it.
    MovedBack(bool),
    /// The person moves the folder to a name of their own, with git or without it, and works on in it.
    TakenAway(bool),
    /// The person moves the branch somewhere else.
    BranchMoves,
    /// Another home makes a branch of this name at the same commit.
    BranchComes,
    /// The person stands on the branch in a checkout of their own.
    CheckedOut,
    /// The person locks the worktree, or takes any lock of it away.
    Locks(bool),
    /// Some of what is asked of the disk cannot be read, or can be read again.
    Unreadable(u8),
}

fn happens() -> impl Strategy<Value = Happens> {
    let name = prop_oneof![Just(Name::Plain), Just(Name::Going)];
    let nested = prop_oneof![
        Just(Nested::Usual),
        Just(Nested::Bare),
        Just(Nested::Apart),
        Just(Nested::InTheCommit)
    ];
    prop_oneof![
        30 => Just(Happens::Goes),
        6 => (0..10_u8).prop_map(Happens::Ended),
        4 => (1..10_u8).prop_map(Happens::EndedAlone),
        6 => Just(Happens::GitGoes),
        1 => Just(Happens::GitFails),
        3 => (0..10_u8).prop_map(Happens::Fails),
        4 => Just(Happens::Writes),
        4 => Just(Happens::Builds),
        1 => nested.prop_map(Happens::Nests),
        1 => Just(Happens::Vendors),
        1 => Just(Happens::Junctions),
        2 => any::<bool>().prop_map(Happens::Rebases),
        2 => prop_oneof![4 => 1..5_u32, 1 => Just(FOR_GOOD)].prop_map(Happens::Holds),
        2 => (0..FILES).prop_map(Happens::Deletes),
        2 => Just(Happens::Detaches),
        5 => Just(Happens::Commits),
        5 => Just(Happens::Merges),
        2 => Just(Happens::HolderGoes),
        2 => Just(Happens::HolderGoesBeforeTheAct),
        7 => Just(Happens::AgentEnds),
        3 => Just(Happens::AgentGoesOn),
        2 => Just(Happens::PersonAsks),
        1 => Just(Happens::FolderGoes),
        1 => name.prop_map(Happens::FolderComes),
        2 => any::<bool>().prop_map(Happens::MovedBack),
        2 => any::<bool>().prop_map(Happens::TakenAway),
        1 => Just(Happens::BranchMoves),
        1 => Just(Happens::BranchComes),
        1 => Just(Happens::CheckedOut),
        2 => any::<bool>().prop_map(Happens::Locks),
        2 => prop_oneof![Just(0), 0..128_u8].prop_map(Happens::Unreadable),
    ]
}

/// What an act does, by its commands: a git that outlives its daemon ends its own command and begins no other. Git
/// deletes the files of a folder in the order of the disk, so its link goes first or last.
fn commands(act: &Act, link_last: bool) -> Vec<Vec<Step>> {
    match act {
        Act::Rest | Act::Later { .. } | Act::Another | Act::Look => Vec::new(),
        Act::Add => {
            let begins = [Step::BeginEntry, Step::MakeFolder, Step::MakeWhole];
            let files = (0..FILES).map(Step::WriteFile);
            let makes = begins.into_iter().chain(files).chain([Step::WriteIndex]);
            vec![vec![Step::MakeBranch], makes.collect(), vec![Step::Lock]]
        }
        Act::Move => vec![vec![Step::Unlock], vec![Step::MoveFolder, Step::MoveEntry]],
        Act::Slim => vec![vec![Step::DeleteIgnored]],
        Act::Remove => {
            let mut deletes: Vec<_> = (0..FILES).map(Step::DeleteFile).collect();
            deletes.insert(if link_last { FILES } else { 0 }, Step::Unlink);
            let begins = [Step::Check].into_iter().chain(deletes);
            vec![begins.chain([Step::DropFolder, Step::DropEntry]).collect()]
        }
        Act::DropBranch { .. } => vec![vec![Step::DropBranch]],
        Act::SayMade | Act::SayRemoving { .. } | Act::SayRemoved { .. } | Act::SayKept { .. } => {
            vec![vec![Step::Say]]
        }
    }
}

/// How many steps an act has.
fn steps_of(act: &Act) -> usize {
    commands(act, false).concat().len()
}

/// The repository, the disk, the log, and what the daemon knows in this life.
struct World {
    folder: Stands,
    going: Stands,
    /// Under the name that somebody gave it.
    taken: Stands,
    entry: Option<Held>,
    branch: Option<u8>,
    /// Whether the branch has the words of Hive in its reflog.
    made: bool,
    checked_out: bool,
    /// The commits that were made in the worktree, each on top of the one before.
    commits: Vec<u8>,
    /// The last of them that a branch of the person holds. The commit of the plan is held at any time.
    held: Option<u8>,
    /// The work that may not be lost, in a commit or not.
    kept: BTreeSet<u8>,
    recorded: Recorded,
    log: Vec<&'static str>,
    /// Whether the agent of the worktree is wanted.
    wanted: bool,
    /// Whether it got another one.
    moved_on: bool,
    /// Whether a worktree that is kept is to be looked at again.
    again: bool,
    /// Whether the run is over.
    over: bool,
    /// Whether a folder in which a process works cannot be moved or deleted. Elsewhere it can, and the look names it.
    windows: bool,
    /// For how many ticks a process still works in it.
    busy: Option<u32>,
    life: Life,
    /// Whether a look was taken, and the act for which it was is still to come.
    looked: bool,
    /// Whether the log names what is ignored in it.
    named: bool,
    /// The act of a git that outlived its daemon, and what it has still to do.
    alone: Option<(Act, Vec<Step>)>,
    /// Whether a git was ended in the middle of a command.
    cut: bool,
    /// Whether git found the worktree clean by itself, and deletes it.
    checked: bool,
    /// Whether it deletes the link after the files.
    link_last: bool,
    /// The number of the next piece of work.
    next: u8,
    /// What cannot be read: a bit for each of the two folders, the entry, the branch, the holders, the look and
    /// whether a git still runs.
    unreadable: u8,
}

impl World {
    fn new() -> Self {
        Self {
            folder: Stands::Nothing,
            going: Stands::Nothing,
            taken: Stands::Nothing,
            entry: None,
            branch: None,
            made: false,
            checked_out: false,
            commits: Vec::new(),
            held: None,
            kept: BTreeSet::new(),
            recorded: Recorded::Planned { base: commit(BASE) },
            log: vec!["planned"],
            wanted: true,
            moved_on: false,
            again: false,
            over: false,
            windows: false,
            busy: None,
            life: Life::default(),
            looked: false,
            named: false,
            alone: None,
            cut: false,
            checked: false,
            link_last: false,
            next: 2,
            unreadable: 0,
        }
    }

    fn restart(&mut self) {
        self.life = Life::default();
        self.looked = false;
    }

    /// Whether a process holds the folder so that nothing moves or deletes it.
    fn is_stuck(&self) -> bool {
        self.windows && self.busy.is_some()
    }

    fn reads(&self, bit: u8) -> bool {
        self.unreadable & (1 << bit) == 0
    }

    fn under(&self, name: Name) -> &Stands {
        match name {
            Name::Plain => &self.folder,
            Name::Going => &self.going,
        }
    }

    fn under_mut(&mut self, name: Name) -> &mut Stands {
        match name {
            Name::Plain => &mut self.folder,
            Name::Going => &mut self.going,
        }
    }

    /// Whether another ref holds a commit.
    fn is_held(&self, at: u8) -> bool {
        at == BASE || at == ELSEWHERE || self.held.is_some_and(|held| at <= held)
    }

    /// The name under which the worktree stands whole.
    fn whole(&self) -> Option<Name> {
        let entry = self.entry.filter(|entry| entry.whole)?;
        entry.leads.filter(|name| self.under(*name).is_linked())
    }

    /// The commit of the `HEAD` where it is on no branch.
    fn head(&self) -> Option<u8> {
        self.entry?.head
    }

    /// The last commit of the branch, where it is one of the worktree.
    fn tip(&self) -> Option<u8> {
        let ours = |tip: &u8| *tip == BASE || self.commits.contains(tip);
        self.branch.filter(ours)
    }

    fn seen(&self) -> Seen {
        let of = |bit, stands: &Stands| match stands {
            _ if !self.reads(bit) => Folder::Unknown,
            Stands::Nothing => Folder::Missing,
            Stands::Folder(_) | Stands::Foreign => Folder::There,
        };
        Seen {
            folder: of(0, &self.folder),
            going: of(1, &self.going),
            entry: match (self.entry, self.whole()) {
                _ if !self.reads(2) => Entry::Unknown,
                (_, Some(name)) => Entry::At(name),
                // Git lists it under the name of somebody and on no branch of Hive's: any of theirs is listed so.
                (Some(entry), None) if entry.is_theirs() => Entry::Missing,
                (Some(entry), None) if entry.whole => Entry::Other,
                _ => Entry::Missing,
            },
            branch: match self.branch {
                _ if !self.reads(3) => Branch::Unknown,
                None => Branch::Missing,
                Some(tip) => Branch::At {
                    tip: commit(tip),
                    made: self.made,
                    holder: match self.is_held(tip) {
                        _ if !self.reads(4) => Holder::Unknown,
                        true => main_at(commit(self.held.unwrap_or(BASE))),
                        false => Holder::Nobody,
                    },
                    checked_out: self.reads(4).then_some(self.checked_out),
                },
            },
            git_runs: self.reads(6).then_some(self.alone.is_some()),
        }
    }

    fn look(&self) -> Look {
        let name = self.whole().expect("a look into no worktree");
        let (files, entry) = (self.under(name).files(), self.entry);
        let (files, entry) = (files.expect("files"), entry.expect("an entry"));
        let count = |count: usize| u64::try_from(count).expect("a few");
        // Without an index every file of the commit is staged as deleted.
        let unstaged = if entry.index { 0 } else { FILES };
        let tip = self.tip().unwrap_or(0);
        let alone = entry.head.map_or(0, |head| {
            let of = self.commits.iter().filter(|one| **one <= head);
            of.filter(|one| **one > tip && !self.is_held(**one)).count()
        });
        let ignored = files.ignored || !files.nested.is_empty();
        Look {
            head: match (entry.head, self.branch) {
                (Some(head), _) => Some((Head::Nowhere, commit(head))),
                (None, Some(tip)) => Some((Head::Ours, commit(tip))),
                // The branch is gone, and git calls the `HEAD` unborn.
                (None, None) => None,
            },
            changed: self.reads(5).then_some(count(files.work.len() + unstaged)),
            gone: Some(count(files.base.iter().filter(|file| !**file).count())),
            not_held: Some(count(alone)),
            unseen: Some(count(files.unseen.len() + usize::from(files.junction))),
            entry: Some(entry.names()),
            repository_within: Some(!files.nested.is_empty()),
            in_use: Some(!self.windows && self.busy.is_some()),
            ignored: Some(super::ignored(u64::from(ignored))),
            ..clean(name)
        }
    }

    /// Does a step, and says whether it came about.
    fn step(&mut self, step: Step, act: &Act) -> bool {
        match step {
            Step::MakeBranch => {
                if self.branch.is_some() {
                    return false;
                }
                (self.branch, self.made) = (Some(BASE), true);
            }
            Step::BeginEntry => {
                // An entry that git had only begun has no name that a second one could not have beside it.
                let free = self.entry.is_none_or(|entry| !entry.whole);
                if self.folder != Stands::Nothing || !free {
                    return false;
                }
                self.entry = Some(Held {
                    whole: false,
                    leads: Some(Name::Plain),
                    lock: None,
                    head: None,
                    index: false,
                    committed: false,
                    rebases: false,
                });
            }
            Step::MakeFolder => {
                if self.folder != Stands::Nothing {
                    return false;
                }
                self.folder = Stands::Folder(Files::default());
            }
            Step::MakeWhole => {
                let Some(files) = self.folder.files_mut() else {
                    return false;
                };
                files.link = true;
                self.entry_there().whole = true;
            }
            Step::WriteFile(at) => {
                assert!(matches!(self.recorded, Recorded::Planned { .. }));
                if self.whole() != Some(Name::Plain) {
                    return false;
                }
                self.folder.files_mut().expect("files").base[at] = true;
            }
            Step::WriteIndex => self.entry_there().index = true,
            Step::Lock => self.entry_there().lock = Some(Lock::Hive),
            Step::Unlock => {
                let lock = &mut self.entry_there().lock;
                *lock = lock.filter(|lock| *lock == Lock::Person);
            }
            Step::MoveFolder => {
                let locked = self.entry.is_some_and(|entry| entry.lock.is_some());
                let free = self.whole() == Some(Name::Plain) && self.going == Stands::Nothing;
                if !free || locked || self.is_stuck() {
                    return false;
                }
                std::mem::swap(&mut self.folder, &mut self.going);
            }
            Step::MoveEntry => self.entry_there().leads = Some(Name::Going),
            Step::DeleteIgnored => {
                if self.whole() != Some(Name::Going) || self.is_stuck() {
                    return false;
                }
                let named = self.named;
                let files = self.going.files_mut().expect("files");
                assert!(
                    named || !files.ignored,
                    "an ignored file goes without a word"
                );
                assert!(
                    !files.junction,
                    "a file of the person goes behind a junction"
                );
                files.ignored = false;
                let left = [Nested::Usual, Nested::InTheCommit];
                files.nested.retain(|_, kind| left.contains(kind));
            }
            Step::Check => {
                let Some(Name::Going) = self.whole() else {
                    return false;
                };
                let entry = *self.entry_there();
                let files = self.going.files_mut().expect("files");
                let clean = files.work.is_empty() && files.base == [true; FILES] && entry.index;
                if !clean || entry.lock.is_some() {
                    return false;
                }
                // Git asks for none of these.
                assert_eq!(entry.head, None, "a HEAD on no branch goes");
                assert!(!files.ignored, "a file that is ignored goes unseen");
                assert!(!files.is_unseen(), "what git does not see goes");
                assert!(!entry.rebases, "what is not over goes");
                self.checked = true;
            }
            Step::Unlink | Step::DeleteFile(_) | Step::DropFolder if self.is_stuck() => {
                return false;
            }
            Step::Unlink => {
                if let Some(files) = self.going.files_mut() {
                    files.link = false;
                }
            }
            Step::DeleteFile(at) => {
                if let Some(files) = self.going.files_mut() {
                    files.base[at] = false;
                }
            }
            Step::DropFolder => match self.going.files() {
                Some(files) if *files != Files::default() => return false,
                Some(_) => self.going = Stands::Nothing,
                None => {}
            },
            Step::DropEntry => self.entry = None,
            Step::DropBranch => {
                let Act::DropBranch { tip, holder } = act else {
                    unreachable!("no branch goes by another act");
                };
                assert!(self.made, "a branch that Hive did not make is deleted");
                assert!(!self.checked_out, "a branch is deleted under a checkout");
                let now = main_at(commit(self.held.unwrap_or(BASE)));
                let same = self.branch.map(commit).as_ref() == Some(tip);
                if !same || now != Holder::By(holder.clone()) {
                    return false;
                }
                self.branch = None;
            }
            Step::Say => self.say(act),
        }
        true
    }

    fn entry_there(&mut self) -> &mut Held {
        self.entry.as_mut().expect("an entry")
    }

    fn say(&mut self, act: &Act) {
        let (recorded, word) = match act {
            Act::SayMade => {
                let ended = self.entry.is_some_and(|entry| entry.index);
                let whole = self.whole() == Some(Name::Plain);
                assert!(whole && ended, "a part of a worktree is called made");
                (Recorded::Made, "made")
            }
            Act::SayRemoving {
                tip,
                branch_goes,
                ignored,
            } => {
                self.named = ignored.count > 0;
                let tip = tip.clone();
                let branch_goes = *branch_goes;
                (Recorded::Removing { tip, branch_goes }, "removing")
            }
            Act::SayRemoved { branch, beside } => {
                // What the log says of what is left is so.
                let untold = *branch == Some(Stays::Unread) && self.unreadable != 0;
                assert!(untold || branch.is_some() == self.branch.is_some());
                assert_eq!(*beside, self.folder != Stands::Nothing);
                let left = self.entry.filter(|entry| entry.whole);
                assert!(left.is_none_or(|entry| entry.is_theirs()));
                (Recorded::Removed, "removed")
            }
            Act::SayKept { at, why, .. } => {
                assert!(!why.is_empty(), "a worktree is kept for no reason");
                let lies = match self.whole() {
                    _ if *at == Place::Unknown && self.unreadable != 0 => Place::Unknown,
                    Some(Name::Plain) => Place::Plain,
                    Some(Name::Going) => Place::Going,
                    None => *at,
                };
                assert_eq!(*at, lies, "the log says another place");
                let stood = |of: &Recorded| matches!(of, Recorded::Kept { made: true, .. });
                let made = self.recorded == Recorded::Made || stood(&self.recorded);
                self.again = false;
                (Recorded::Kept { made, at: *at }, "kept")
            }
            _ => unreachable!("an act that says nothing"),
        };
        self.recorded = recorded;
        self.log.push(word);
    }

    /// What to do now.
    fn next(&mut self) -> Act {
        let wanted = if self.wanted {
            Wanted::Stands
        } else {
            Wanted::Goes {
                over: self.over,
                again: self.again,
            }
        };
        self.life.next(&self.recorded, wanted, &self.seen())
    }

    /// Does so many steps of an act, or all, and says whether each came about.
    fn does(&mut self, act: &Act, most: Option<u8>) -> bool {
        let steps = commands(act, self.link_last).concat();
        self.checked &= *act != Act::Remove;
        let runs = matches!(steps.first(), None | Some(Step::Say));
        assert!(runs || self.alone.is_none(), "a git runs beside another");
        // Git would move the folder into the one that stands there.
        let free = *act != Act::Move || self.going == Stands::Nothing;
        assert!(free, "a folder is moved into another");
        let ended = most == Some(0);
        let most = most.map_or(steps.len(), usize::from);
        self.looked = false;
        for step in steps.iter().take(most) {
            let done = self.step(*step, act);
            if !done {
                self.git_fails(act);
            }
            self.nothing_is_lost();
            if !done {
                return false;
            }
        }
        if *act == Act::Look && !ended {
            self.looked = true;
            self.life.looked(self.look());
        }
        if *act == Act::Add && most >= steps.len() {
            self.life.added();
        }
        match act {
            // The agent gets another worktree, and this one goes.
            Act::Another => (self.wanted, self.moved_on) = (false, true),
            // A tick.
            Act::Later { .. } => {
                let left = |ticks| if ticks == FOR_GOOD { ticks } else { ticks - 1 };
                self.busy = self.busy.map(left).filter(|ticks| *ticks > 0);
            }
            _ => {}
        }
        true
    }

    /// Git ends with an error in an act.
    fn git_fails(&mut self, act: &Act) {
        match act {
            // Until all is written it takes back what it made: the entry, and the folder with all that is in it. A
            // file that somebody wrote there meanwhile is lost with it, and nobody was told of the folder yet.
            Act::Add if self.entry.is_some_and(|entry| !entry.index) => {
                self.entry = None;
                if let Some(files) = self.folder.files() {
                    let theirs = files.pieces();
                    self.kept = &self.kept - &theirs;
                    self.folder = Stands::Nothing;
                }
            }
            // What it could not delete stays there, and the entry goes all the same. So it does where nothing
            // stands there any more.
            Act::Remove if self.checked || self.going == Stands::Nothing => self.entry = None,
            // The lock is put on again.
            Act::Move if self.whole() == Some(Name::Plain) => {
                let lock = &mut self.entry_there().lock;
                *lock = lock.or(Some(Lock::Hive));
            }
            _ => {}
        }
    }

    /// Does the next act.
    fn act(&mut self) -> Act {
        let act = self.next();
        self.does(&act, None);
        act
    }

    /// The daemon is ended after so many steps of the next act, and its git with it, or not.
    fn ended(&mut self, after: u8, alone: bool) {
        let act = self.next();
        if self.does(&act, Some(after)) {
            let mut done = usize::from(after);
            for command in commands(&act, self.link_last) {
                if done == 0 {
                    break;
                }
                let left = command.get(done..).unwrap_or_default();
                done = done.saturating_sub(command.len());
                if left.is_empty() {
                    continue;
                }
                if alone {
                    self.alone = Some((act.clone(), left.to_vec()));
                } else {
                    self.cut = true;
                }
                break;
            }
        }
        self.restart();
    }

    /// A git that outlived its daemon does its next step.
    fn git_goes(&mut self) {
        let Some((act, mut left)) = self.alone.take() else {
            return;
        };
        let step = left.remove(0);
        if !self.step(step, &act) {
            self.git_fails(&act);
        } else if !left.is_empty() {
            self.alone = Some((act, left));
        }
    }

    /// Work that git does not commit comes into the worktree, in a few places at the most.
    fn hides(&mut self, hides: impl FnOnce(&mut Files, u8)) {
        let (piece, open) = (self.next, self.is_open());
        if let Some(files) = self.written()
            && open
            && files.nested.len() + files.unseen.len() < 2
        {
            hides(files, piece);
            self.is_work();
        }
    }

    fn happens(&mut self, happens: Happens) {
        match happens {
            Happens::Goes => {
                self.act();
            }
            Happens::Ended(after) => self.ended(after, false),
            Happens::EndedAlone(after) => self.ended(after, true),
            Happens::GitGoes => self.git_goes(),
            Happens::GitFails => {
                if let Some((act, _)) = self.alone.take() {
                    self.git_fails(&act);
                }
            }
            Happens::Fails(after) => {
                let act = self.next();
                // The log always takes an event, or the daemon stops.
                let steps = commands(&act, self.link_last).concat();
                if matches!(steps.first(), None | Some(Step::Say)) {
                    self.does(&act, None);
                    return;
                }
                let less = u8::try_from(steps.len() - 1).expect("a few steps");
                if self.does(&act, Some(after.min(less))) {
                    self.git_fails(&act);
                }
            }
            Happens::Writes => {
                let piece = self.next;
                if let Some(files) = self.written() {
                    files.work.insert(piece);
                    self.is_work();
                }
            }
            Happens::Builds => {
                // What comes after the look from which the log has the names is not named by it.
                let told = matches!(self.recorded, Recorded::Removing { .. });
                let open = self.is_open() && !told;
                if open && let Some(files) = self.written() {
                    files.ignored = true;
                }
            }
            Happens::Nests(kind) => self.hides(|files, piece| {
                files.nested.insert(piece, kind);
            }),
            Happens::Vendors => self.hides(|files, piece| {
                files.unseen.insert(piece);
            }),
            Happens::Junctions => {
                if self.is_open()
                    && let Some(files) = self.written()
                {
                    files.junction = true;
                }
            }
            Happens::Rebases(begins) => {
                if self.is_open()
                    && self.written().is_some()
                    && let Some(entry) = &mut self.entry
                {
                    entry.rebases = begins;
                }
            }
            Happens::Holds(ticks) => self.busy = Some(ticks),
            Happens::Detaches => {
                if let Some(tip) = self.tip()
                    && self.is_open()
                    && self.entry.is_some_and(|entry| entry.whole)
                    && self.written().is_some()
                {
                    let head = &mut self.entry_there().head;
                    *head = head.or(Some(tip));
                }
            }
            Happens::Deletes(at) => {
                if let Some(files) = self.written() {
                    files.base[at] = false;
                }
            }
            Happens::Commits => self.commits(),
            Happens::Merges => {
                if self.head().or(self.branch) != Some(ELSEWHERE) {
                    self.held = self.commits.last().copied().max(self.held);
                }
            }
            Happens::HolderGoes => self.holder_goes(),
            Happens::HolderGoesBeforeTheAct => {
                let act = self.next();
                self.holder_goes();
                self.does(&act, None);
            }
            Happens::AgentEnds => {
                // It worked again in one that was kept.
                let kept = matches!(self.recorded, Recorded::Kept { made: true, .. });
                self.again |= self.wanted && kept;
                self.wanted = false;
            }
            Happens::AgentGoesOn => self.wanted = !self.moved_on,
            Happens::PersonAsks => {
                self.again |= matches!(self.recorded, Recorded::Kept { .. });
            }
            Happens::FolderGoes => {
                if let Some(files) = self.folder.files() {
                    let theirs = files.pieces();
                    self.kept = &self.kept - &theirs;
                    self.folder = Stands::Nothing;
                }
            }
            Happens::FolderComes(name) => {
                if *self.under(name) == Stands::Nothing {
                    *self.under_mut(name) = Stands::Foreign;
                }
            }
            Happens::MovedBack(by_git) => {
                let whole = self.whole() == Some(Name::Going);
                if self.folder == Stands::Nothing && self.going.is_linked() && (whole || !by_git) {
                    std::mem::swap(&mut self.folder, &mut self.going);
                    if by_git {
                        self.entry_there().leads = Some(Name::Plain);
                    }
                }
            }
            Happens::TakenAway(by_git) => {
                let whole = self.whole();
                let name = if self.folder.is_linked() {
                    Name::Plain
                } else {
                    Name::Going
                };
                if self.under(name).is_linked()
                    && self.taken == Stands::Nothing
                    && (whole == Some(name) || !by_git)
                {
                    self.taken = std::mem::replace(self.under_mut(name), Stands::Nothing);
                    if by_git {
                        self.entry_there().leads = None;
                    }
                }
            }
            Happens::BranchMoves => self.branch_moves(),
            Happens::BranchComes => {
                if self.branch.is_none() {
                    (self.branch, self.made) = (Some(BASE), false);
                }
            }
            Happens::CheckedOut => {
                // Git lets nobody stand on a branch on which another checkout stands.
                self.checked_out |= self.branch.is_some() && self.entry.is_none();
            }
            Happens::Locks(locks) => {
                if let Some(entry) = &mut self.entry
                    && entry.whole
                {
                    let lock = entry.lock.or(Some(Lock::Person));
                    entry.lock = lock.filter(|_| locks);
                }
            }
            Happens::Unreadable(bits) => self.unreadable = bits,
        }
        self.nothing_is_lost();
    }

    /// The last piece of work may not be lost from now on.
    fn is_work(&mut self) {
        self.kept.insert(self.next);
        self.next += 1;
    }

    /// Everything in the worktree is committed, on its branch or on none.
    fn commits(&mut self) {
        let on_top = self.commits.last().copied().unwrap_or(BASE);
        let head = self.head();
        let whole = self.entry.is_some_and(|entry| entry.whole && entry.index);
        if !whole || head.or(self.branch) != Some(on_top) {
            return;
        }
        // The commit bears a number behind that of the last piece of work, and holds all before it.
        let made = self.next;
        let hidden = match self.written() {
            Some(files) if !files.work.is_empty() => {
                files.work.clear();
                files.base = [true; FILES];
                files.pieces()
            }
            _ => return,
        };
        self.is_work();
        self.commits.push(made);
        self.entry_there().committed = true;
        // What git does not see is in no commit of this one.
        self.hidden_after(&hidden);
        if head.is_some() {
            self.entry_there().head = Some(made);
        } else {
            self.branch = Some(made);
        }
    }

    /// Gives the work that git does not see numbers behind the last commit, so that no commit seems to hold it.
    fn hidden_after(&mut self, hidden: &BTreeSet<u8>) {
        for old in hidden {
            let new = self.next;
            self.is_work();
            self.kept.remove(old);
            let files = self.written().expect("the folder that was committed");
            if let Some(kind) = files.nested.remove(old) {
                files.nested.insert(new, kind);
            }
            if files.unseen.remove(old) {
                files.unseen.insert(new);
            }
        }
    }

    /// The person moves the branch somewhere else. What they took off it with their own hands is theirs to lose.
    fn branch_moves(&mut self) {
        if self.branch.is_none() {
            return;
        }
        self.branch = Some(ELSEWHERE);
        self.forget_what_nothing_holds();
    }

    /// The branch of the person that held the commits is deleted. What nothing of Hive's holds by now is theirs to
    /// lose.
    fn holder_goes(&mut self) {
        self.held = None;
        self.forget_what_nothing_holds();
    }

    fn forget_what_nothing_holds(&mut self) {
        let still = |one: &&u8| self.is_there(**one);
        self.kept = self.kept.iter().filter(still).copied().collect();
    }

    /// Whether somebody may do now what git does not ask for. Right after a look the worktree goes, and nobody is
    /// told the name that it has then. What comes while git makes it or deletes it may go with it.
    fn is_open(&self) -> bool {
        let looked = self.looked && self.whole() == Some(Name::Going);
        !looked && !matches!(self.alone, Some((Act::Add | Act::Remove, _)))
    }

    /// The folder into which somebody writes now: wherever the link of git is.
    fn written(&mut self) -> Option<&mut Files> {
        let all = [&mut self.taken, &mut self.folder, &mut self.going];
        let mut files = all.into_iter().filter_map(Stands::files_mut);
        files.find(|files| files.link)
    }

    /// Whether a piece of work is in a folder, or in a commit that a ref or the `HEAD` of the entry holds.
    fn is_there(&self, piece: u8) -> bool {
        let reached = self.tip().max(self.head()).max(self.held).unwrap_or(0);
        let mut all = [&self.folder, &self.going, &self.taken].into_iter();
        all.any(|stands| stands.holds(piece))
            || self
                .commits
                .iter()
                .any(|one| *one >= piece && *one <= reached)
    }

    fn nothing_is_lost(&self) {
        for piece in &self.kept {
            let there = self.is_there(*piece);
            assert!(there, "the work {piece} is lost: {:?}", self.log);
        }
    }

    /// Goes on until nothing is left to do, however long something holds it back. The run is over then, but for an
    /// agent that is wanted.
    fn finish(&mut self) {
        if self.wanted {
            self.unreadable = 0;
        }
        while self.alone.is_some() {
            self.git_goes();
        }
        self.restart();
        self.over = true;
        for _ in 0..ACTS_MOST {
            if self.act() == Act::Rest {
                return;
            }
        }
        panic!("no end after {ACTS_MOST} acts: {:?}", self.log);
    }

    /// Whether anything keeps the worktree now.
    fn is_kept_for_a_reason(&self) -> bool {
        let (Some(name), Some(entry)) = (self.whole(), self.entry) else {
            return true;
        };
        let files = self.under(name).files().expect("files");
        let work = !files.work.is_empty() || files.base != [true; FILES] || files.is_unseen();
        let blocked = name == Name::Plain && self.going != Stands::Nothing;
        work || blocked
            || !entry.index
            || entry.rebases
            || entry.head.is_some()
            || entry.lock == Some(Lock::Person)
            || self.branch.is_none()
            || self.busy.is_some()
            || self.unreadable != 0
    }

    /// Whether the worktree stands whole under its name.
    fn is_ready(&self) -> bool {
        self.whole() == Some(Name::Plain)
            && self
                .folder
                .files()
                .is_some_and(|files| files.base == [true; FILES])
            && self.entry.is_some_and(|entry| entry.index)
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 6_000, ..config() })]

    #[test]
    fn no_work_is_lost_wherever_git_or_the_daemon_is_ended(
        story in vec(happens(), 0..60),
        link_last: bool,
        windows: bool,
    ) {
        let mut world = World { link_last, windows, ..World::new() };
        let mut foreign = [false; 2];
        let mut stays = |world: &World| {
            // What somebody else put there stands as long as they leave it.
            for (was, now) in foreign.iter_mut().zip([&world.folder, &world.going]) {
                assert!(!*was || *now == Stands::Foreign, "a folder of another is gone");
                *was = *now == Stands::Foreign;
            }
        };
        for happens in story {
            world.happens(happens);
            stays(&world);
        }
        world.finish();
        stays(&world);
        if world.wanted {
            // It is there for its worker.
            let whole = matches!(world.recorded, Recorded::Made | Recorded::Kept { made: true, .. });
            prop_assert!(whole && world.whole() == Some(Name::Plain), "{:?}", world.log);
            world.happens(Happens::AgentEnds);
            world.finish();
        }
        // Whatever stays has a reason that is still so when the person asks for it once more.
        world.happens(Happens::PersonAsks);
        world.finish();
        stays(&world);
        match world.recorded {
            Recorded::Removed => {
                prop_assert!(world.going.files().is_none(), "a folder is left under the other name");
            }
            Recorded::Kept { .. } => {
                prop_assert!(world.is_kept_for_a_reason(), "{:?}: {:?}", world.log, world.seen());
            }
            _ => prop_assert!(false, "no end: {:?}", world.log),
        }
        let mut log = world.log.iter().zip(&world.log[1..]);
        let follows = |(one, other): (&&str, &&str)| match *one {
            "planned" => *other != "planned",
            "made" | "kept" => matches!(*other, "removing" | "kept"),
            "removing" => matches!(*other, "removed" | "kept"),
            _ => false,
        };
        prop_assert!(log.all(follows), "{:?}", world.log);
    }
}

/// How far a worktree is when the daemon is ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// It is being made.
    Made,
    /// Its worker was not wanted any more after so many acts.
    GivenUp(u8),
    /// It goes, with nothing in it but what the repository ignores.
    Goes,
    /// It goes, with a file of the worker's in it.
    GoesWithWork,
}

/// Ends the daemon after so many steps of the act that is next, and names the act where it was cut short.
fn cut_short(world: &mut World, after: u8, alone: bool, cut: &mut BTreeSet<(String, u8)>) {
    // The act is asked for once more when it is done, by the same daemon as if this were the first time.
    let before = world.life.clone();
    let act = world.next();
    world.life = before;
    if usize::from(after) < steps_of(&act) {
        let act = format!("{act:?}");
        let name = act.split([' ', '(']).next().expect("a name");
        cut.insert((name.to_owned(), after));
    }
    world.ended(after, alone);
    world.nothing_is_lost();
}

/// Each act on each way is ended after each of its steps, with its git or without it, and so is the first one of the
/// daemon that starts then. Nothing stays but what git was ended in.
#[test]
fn a_daemon_that_is_ended_after_any_step_of_any_act_leaves_only_what_git_was_ended_in() {
    let mut cut = BTreeSet::new();
    let given_up = (0..3).map(Way::GivenUp);
    let ways = [Way::Made, Way::Goes, Way::GoesWithWork];
    for way in ways.into_iter().chain(given_up) {
        for story in 0..2 * 11 * 10 * 10 * 4_u16 {
            let (link_last, story) = (story >= 4_400, story % 4_400);
            let (whole, after, again) = (story / 400, story / 40 % 10, story / 4 % 10);
            let alone = [story & 1 == 1, story & 2 == 2];
            let steps = |steps: u16| u8::try_from(steps).expect("a few");
            let mut world = World {
                link_last,
                ..World::new()
            };
            match way {
                Way::Made => {}
                Way::GivenUp(acts) => {
                    (0..acts).for_each(|_| world.happens(Happens::Goes));
                    world.happens(Happens::AgentEnds);
                }
                Way::Goes | Way::GoesWithWork => {
                    world.finish();
                    world.happens(Happens::Builds);
                    if way == Way::GoesWithWork {
                        world.happens(Happens::Writes);
                    }
                    world.happens(Happens::AgentEnds);
                }
            }
            (0..whole).for_each(|_| world.happens(Happens::Goes));
            for (after, alone) in [after, again].into_iter().zip(alone) {
                cut_short(&mut world, steps(after), alone, &mut cut);
                while world.alone.is_some() {
                    let runs = Trouble::GitRuns;
                    let act = world.act();
                    assert!(matches!(act, Act::Later { trouble, .. } if trouble == runs));
                    world.git_goes();
                }
            }
            world.finish();
            let what = format!(
                "{way:?}, {whole} {after} {again} {alone:?}: {:?}",
                world.log
            );
            if way == Way::GoesWithWork {
                let at = Place::Plain;
                let kept = Recorded::Kept { made: true, at };
                assert_eq!(world.recorded, kept, "{what}");
                assert!(world.folder.holds(2), "{what}");
                assert_eq!(world.whole(), Some(Name::Plain), "{what}");
                continue;
            }
            match world.recorded {
                Recorded::Made => assert!(way == Way::Made && world.is_ready(), "{what}"),
                Recorded::Kept { .. } => assert!(world.cut, "{what}"),
                Recorded::Removed => {
                    let entry = world.entry.filter(|entry| entry.whole);
                    assert_eq!((entry, world.branch), (None, None), "{what}");
                    assert_eq!(world.going, Stands::Nothing, "{what}");
                    // Git had made the folder, and was ended before it wrote anything into it.
                    let empty = Stands::Folder(Files::default());
                    let left = world.cut && world.folder == empty;
                    assert!(left || world.folder == Stands::Nothing, "{what}");
                }
                _ => panic!("no end: {what}"),
            }
        }
    }
    // Each act that has steps was cut, and before each of them.
    let steps = |act: &str| cut.iter().filter(|(one, _)| one == act).count();
    for (act, most) in [
        ("Add", 9),
        ("SayMade", 1),
        ("Move", 3),
        ("SayRemoving", 1),
        ("Slim", 1),
        ("Remove", 7),
        ("DropBranch", 1),
        ("SayRemoved", 1),
        ("SayKept", 1),
    ] {
        assert_eq!(steps(act), most, "{act}: {cut:?}");
    }
}

/// A worktree that stands, whose agent ended after these things, and so many acts of the end.
fn ends_after(happenings: &[Happens], acts: usize) -> World {
    let mut world = World::new();
    world.finish();
    for happens in happenings {
        world.happens(*happens);
    }
    world.happens(Happens::AgentEnds);
    (0..acts).for_each(|_| world.happens(Happens::Goes));
    world
}

#[test]
fn what_is_committed_keeps_the_branch_and_not_the_worktree() {
    let mut world = ends_after(&[Happens::Writes, Happens::Commits], 0);
    world.finish();
    assert_eq!(world.log, ["planned", "made", "removing", "removed"]);
    assert_eq!(world.entry, None);
    assert!(world.branch.is_some(), "the branch holds the work alone");
}

#[test]
fn a_branch_whose_holder_goes_after_it_was_read_stays() {
    let work = [Happens::Writes, Happens::Commits, Happens::Merges];
    // Three looks, and the move, the word and the removal between them.
    let mut world = ends_after(&work, 6);
    let act = World::next(&mut world);
    assert!(matches!(act, Act::DropBranch { .. }), "{act:?}");
    world.restart();
    world.happens(Happens::HolderGoesBeforeTheAct);
    assert!(world.branch.is_some());
    world.finish();
    assert_eq!(world.recorded, Recorded::Removed);
    assert!(world.branch.is_some(), "the branch holds the work alone");
}

#[test]
fn work_that_comes_between_a_look_and_the_removal_stays() {
    // The look right before the removal is taken, and then somebody writes under the other name.
    let mut world = ends_after(&[], 5);
    assert!(world.looked && matches!(world.recorded, Recorded::Removing { .. }));
    world.happens(Happens::Writes);
    // Git refuses, and the look after that finds the file.
    world.finish();
    let at = Place::Going;
    assert_eq!(world.recorded, Recorded::Kept { made: false, at });
    assert!(world.going.holds(2));
    assert_eq!(world.whole(), Some(Name::Going));
}

#[test]
fn what_git_does_not_see_keeps_the_worktree_before_anything_goes() {
    let kinds = [
        Nested::Usual,
        Nested::Bare,
        Nested::Apart,
        Nested::InTheCommit,
    ];
    let nests = kinds.map(Happens::Nests).into_iter();
    for hidden in nests.chain([Happens::Vendors, Happens::Junctions]) {
        let mut world = ends_after(&[Happens::Builds, hidden], 0);
        world.finish();
        assert_eq!(world.log, ["planned", "made", "kept"], "{hidden:?}");
        // What is ignored beside it stands as well.
        let files = world.folder.files().expect("files");
        assert!(files.ignored && files.is_unseen(), "{hidden:?}");
    }
}

#[test]
fn a_folder_that_is_let_go_after_some_ticks_goes_and_one_that_is_not_is_kept() {
    for windows in [false, true] {
        for (ticks, end) in [(3, "removed"), (TRIES, "removed"), (FOR_GOOD, "kept")] {
            let mut world = World {
                windows,
                ..ends_after(&[Happens::Builds, Happens::Holds(ticks)], 0)
            };
            world.finish();
            assert_eq!(world.log.last(), Some(&end), "{windows} {ticks}");
        }
        // It takes hold after the move, and nothing of it can be deleted there.
        let mut world = World {
            windows,
            ..ends_after(&[Happens::Builds], 4)
        };
        world.happens(Happens::Holds(FOR_GOOD));
        world.finish();
        assert_eq!(world.log, ["planned", "made", "removing", "kept"]);
        assert_eq!(world.whole(), Some(Name::Going), "{windows}");
        // The person ends it and asks once more.
        world.busy = None;
        world.happens(Happens::PersonAsks);
        world.finish();
        assert_eq!(world.recorded, Recorded::Removed, "{windows}");
    }
}

#[test]
fn a_worktree_that_was_kept_goes_once_its_agent_worked_on_and_all_is_merged() {
    let mut world = ends_after(&[Happens::Writes], 0);
    world.finish();
    assert_eq!(world.log, ["planned", "made", "kept"]);
    world.happens(Happens::AgentGoesOn);
    assert_eq!(world.act(), Act::Rest);
    for happens in [Happens::Commits, Happens::Merges, Happens::AgentEnds] {
        world.happens(happens);
    }
    world.finish();
    let log = ["planned", "made", "kept", "removing", "removed"];
    assert_eq!(world.log, log);
    assert_eq!((world.entry, world.branch), (None, None));
}

#[test]
fn a_making_that_ends_with_an_error_leaves_nothing_but_the_branch() {
    // A daemon was ended in the making, and its git goes on for a while and then fails.
    for after in 2..=7 {
        let mut world = World::new();
        world.happens(Happens::EndedAlone(after));
        world.happens(Happens::Writes);
        world.happens(Happens::GitFails);
        assert_eq!((&world.folder, world.entry), (&Stands::Nothing, None));
        world.finish();
        assert_eq!(world.log, ["planned", "removed"], "{after}");
        assert_eq!(world.branch, None);
    }
}

#[test]
fn a_folder_that_somebody_took_is_a_worktree_still_until_git_takes_it_away() {
    // Two looks, the move, the word, a look and the removal.
    for acts in 0..=6 {
        let mut world = ends_after(&[], acts);
        for happens in [Happens::TakenAway(false), Happens::Writes, Happens::Commits] {
            world.happens(happens);
        }
        world.finish();
        let kept = matches!(world.recorded, Recorded::Kept { .. });
        assert_eq!(kept, acts < 6, "{acts}: {:?}", world.log);
        assert_eq!(world.entry.is_some(), kept);
    }
}

#[test]
fn a_file_that_the_worker_deleted_keeps_the_worktree_for_it() {
    let mut world = ends_after(&[Happens::Deletes(0)], 0);
    world.finish();
    let at = Place::Plain;
    assert_eq!(world.recorded, Recorded::Kept { made: true, at });
    world.happens(Happens::AgentGoesOn);
    world.finish();
    assert_eq!(world.log, ["planned", "made", "kept"]);
}
