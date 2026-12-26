//! What a look into a worktree found, and why the worktree stays.

/// The most entries of the top of a worktree that the end of it names.
pub const TOP_MOST: usize = 10;

/// The full id of a commit, in either form that git has: 40 digits, or 64.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Commit(String);

impl Commit {
    /// The commit of this id, or `None` where the text is no full id as git writes it.
    pub fn new(text: &str) -> Option<Self> {
        let digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        let full = matches!(text.len(), 40 | 64) && text.bytes().all(digit);
        full.then(|| Self(text.to_owned()))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the repository ignores in the worktree, which goes with it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ignored {
    /// How many entries.
    pub count: u64,
    /// The ones at the top of the worktree, by their names there, [`TOP_MOST`] at the most.
    pub top: Vec<String>,
}

/// One of the two names of the folder of a worktree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Name {
    /// Its own, under which its agent works.
    Plain,
    /// The other, by which it goes.
    Going,
}

/// What the `HEAD` of a worktree leads to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Head {
    /// The branch that Hive made for it.
    Ours,
    /// Another branch.
    Another,
    /// No branch.
    Nowhere,
}

/// The names that the entry of a worktree may hold after usual work: those of a fresh one, those of a sparse
/// checkout, and what a commit, a tag, a fetch, a merge that is over or a setting of the person leaves there.
///
/// Every other name says that something in it is not over, as `MERGE_HEAD` or `rebase-merge`, or is not known.
pub const USUAL: [&str; 17] = [
    "AUTO_MERGE",
    "COMMIT_EDITMSG",
    "EDIT_DESCRIPTION",
    "FETCH_HEAD",
    "HEAD",
    "MERGE_RR",
    "ORIG_HEAD",
    "TAG_EDITMSG",
    "commondir",
    "config.worktree",
    "fsmonitor--daemon",
    "gitdir",
    "index",
    "info",
    "locked",
    "logs",
    "refs",
];

/// The start of the names of an index that git keeps in two parts.
const SHARED_INDEX: &str = "sharedindex.";

/// The name of the folder in an entry that holds the repository of each submodule that was ever filled.
const MODULES: &str = "modules";

/// The end of the name of a file by which a git holds another one. One that was ended leaves it there.
const LOCK: &str = ".lock";

/// What a look into a worktree found.
///
/// It is a proof that the folder holds nothing but unchanged files of the last commit of its branch, and no list of
/// what might be in it: whatever is not known counts as found. Git alone is no proof, since it does not see all that
/// it deletes. So a walk of the folder asks beside it ([`Look::unseen`], [`Look::repository_within`]), and it is the
/// two together that say it.
///
/// `None` stands wherever something could not be told. That is so for every question to git that ended with an
/// error, or that wrote anything on its error channel, whatever it ended with. No setting of the person may hide
/// anything from it: each question is asked with those overridden that leave files out of an answer.
///
/// The last commit of the branch may be held by nothing else. That keeps the branch and not the worktree.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    /// The name under which it was taken. It says nothing of the folder under the other one.
    pub at: Name,
    /// What its `HEAD` leads to, and the commit.
    pub head: Option<(Head, Commit)>,
    /// How many lines `git status` has, with every untracked file and every submodule, but for those of what is
    /// ignored and of a file that is only gone. A file that is staged and gone counts here, since the index alone
    /// holds it, and so does every file in the folder that git was told to look past, by assume-unchanged or
    /// skip-worktree.
    pub changed: Option<u64>,
    /// How many files of its commit are not there, those that a sparse checkout leaves out apart.
    pub gone: Option<u64>,
    /// How many files and links a walk of the folder found that are neither one of `git ls-files` nor under a line
    /// that git calls ignored. The walk asks no git what is there, follows no link, and leaves out the link of git at
    /// the top. An empty folder holds nothing and does not count.
    ///
    /// Git says nothing of a file in the folder of a submodule that is not filled, and deletes it with the
    /// worktree. On Windows it takes a junction for the folder to which it leads, and deletes what is ignored behind
    /// it, outside of the worktree. So a link to a folder counts, a junction too, wherever git does not call it
    /// ignored, also in the place of a folder of the commit.
    pub unseen: Option<u64>,
    /// How many commits it holds that no branch, tag or remote branch does: those of a `HEAD` on no branch, and
    /// of the refs that stand in its entry alone, below `refs/worktree/`.
    pub not_held: Option<u64>,
    /// Whether a stash names its branch. It stands in the repository and would stay, but nobody would find its way
    /// back to the work that it belongs to.
    pub stash: Option<bool>,
    /// The names in its entry. One that is not [`USUAL`] keeps it: something in it is not over. `modules` is the
    /// repository of a submodule, whether anything of it is in the folder or not, and git moves and removes no
    /// worktree that has it. One that ends with `.lock` is a git at work, or one that was ended.
    pub entry: Option<Vec<String>>,
    /// Whether a repository stands in it. The same walk asks for it, within what is ignored too and before any of
    /// that is deleted: a `.git` below the top, a file or a folder, or a folder with `HEAD`, `objects` and `refs`.
    /// Git says nothing of one that was made in a folder of the commit, and deletes one without a `.git` in it
    /// together with what is ignored.
    pub repository_within: Option<bool>,
    /// Whether another disk or folder is mounted somewhere in it.
    pub mount_within: Option<bool>,
    /// Whether a process works in it. On Linux and macOS it is told of the processes of this user, and that counts
    /// as told: a folder is moved under a process that works in it, and the process goes on there, so nothing else
    /// tells of it. On Windows no call names the folder of a process. It is `false` there, and the move says it,
    /// which fails.
    pub in_use: Option<bool>,
    /// What the repository ignores in it.
    pub ignored: Option<Ignored>,
}

/// Why a worktree stays, in the order in which the log names the reasons.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Why {
    /// A file in it is changed, staged, untracked or gone, or one stands there of which git says nothing.
    Changed,
    /// It holds a commit that no branch, tag or remote branch does.
    NotHeld,
    /// A stash was made in it.
    Stash,
    /// A rebase, merge, bisect or cherry-pick is not over.
    Unfinished,
    /// A repository stands in it, or its entry holds the one of a submodule.
    RepositoryWithin,
    /// Another disk or folder is mounted in it.
    MountWithin,
    /// A process works in it, a git holds its entry or was ended there, or its folder could not be moved.
    InUse,
    /// It is not the worktree that was recorded, or does not stand where Hive left it, or not whole.
    Moved,
    /// Something else stands under the other name, by which it would go.
    Blocked,
    /// Something of it could not be deleted.
    NotDeleted,
    /// It could not be told what is in it, or where it is.
    Unread,
}

impl Why {
    /// Whether it may be over in a moment, so that the worktree is asked for again before it is kept.
    pub fn may_pass(self) -> bool {
        matches!(self, Self::InUse | Self::NotDeleted | Self::Unread)
    }
}

/// Why a worktree stays: each reason once, in their order, and none where nothing in it would be lost.
pub fn keeps(look: &Look) -> Vec<Why> {
    let some = |count: Option<u64>| count.map(|count| count > 0);
    let named = |is: fn(&str) -> bool| {
        let names = look.entry.as_ref()?;
        Some(names.iter().any(|name| is(name)))
    };
    let head = look.head.as_ref();
    let found = [
        (Why::Changed, some(look.changed)),
        (Why::Changed, some(look.gone)),
        (Why::Changed, some(look.unseen)),
        (Why::NotHeld, some(look.not_held)),
        (Why::Stash, look.stash),
        (Why::Unfinished, named(is_unfinished)),
        (Why::RepositoryWithin, look.repository_within),
        (Why::RepositoryWithin, named(|name| name == MODULES)),
        (Why::MountWithin, look.mount_within),
        (Why::InUse, look.in_use),
        (Why::InUse, named(|name| name.ends_with(LOCK))),
        (Why::Moved, head.map(|(head, _)| *head != Head::Ours)),
        // What is ignored keeps nothing, but has to be told.
        (Why::Unread, look.ignored.as_ref().map(|_| false)),
    ];
    let why = found.iter().filter(|(_, found)| *found == Some(true));
    let mut why: Vec<Why> = why.map(|(why, _)| *why).collect();
    why.dedup();
    if found.iter().any(|(_, found)| found.is_none()) {
        why.push(Why::Unread);
    }
    why
}

/// Whether a name in an entry is one of something that is not over, or of nothing that is known.
fn is_unfinished(name: &str) -> bool {
    let known = USUAL.contains(&name) || name.starts_with(SHARED_INDEX) || name == MODULES;
    !known && !name.ends_with(LOCK)
}
