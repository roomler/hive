//! The worktree of an isolated worker: its names, what keeps it, and the next step of its life.
//!
//! Hive makes a worktree for each worker that writes beside others, and lets it go once nothing in it would be
//! lost. Nothing here runs git or touches a disk. [`Life::next`] is given what the log holds of one worktree and
//! what stands on the disk, and says the one thing to do now. The daemon does it, reads the disk again and asks
//! again, so that a daemon that was ended between any two steps goes on from what it finds.
//!
//! # What holds
//!
//! Hive lets go of a worktree by `git worktree remove` without force and by nothing else, on a folder in which a
//! look right before found nothing but unchanged files of a commit on its own branch. The branch goes only where
//! another ref holds its last commit.
//!
//! Git judges, moves and deletes. Hive deletes no file and no entry of the repository by its own hands, writes no
//! file into a worktree, mends nothing, takes no lock file away, and never gives `--force` to `git worktree`. But
//! git does not see all that it deletes. So a look asks git and walks the folder beside it, and the two together are
//! the proof that nothing else is there ([`Look`]).
//!
//! | Step | By | Asked right before |
//! |---|---|---|
//! | [`Act::Add`] | `git worktree add` | nothing stands under its names, and there is no such branch |
//! | [`Act::SayMade`] | the log | its own making ended well, in this life of the daemon |
//! | [`Act::Move`] | `git worktree move` | a look under its own name |
//! | [`Act::SayRemoving`] | the log | a look under the other name |
//! | [`Act::Slim`] | `git clean -dX -f` | a look, after the log named what goes |
//! | [`Act::Remove`] | `git worktree remove` | a look, with nothing left that the repository ignores |
//! | [`Act::DropBranch`] | `git update-ref` | folder and entry are gone, and another ref holds the commit |
//!
//! There is no way back. What a look finds under the other name stays there, and an agent that is wanted again
//! gets another worktree ([`Act::Another`]). While an agent is wanted nothing is taken away.
//!
//! # What holds one back
//!
//! What a look found keeps a worktree at once. What may be over in a moment does not: a process that works in it, a
//! folder that cannot be moved, a file that cannot be deleted, an answer that did not come. It is asked for again
//! after a wait that grows ([`Act::Later`]). Once the run is over and [`TRIES`] are used up, the worktree is kept
//! with that reason, so that the person is told where it lies and no tick goes on without an end.
//!
//! One that is kept rests, until its agent worked in it again or the person asks for it ([`Wanted::Goes`]).
//!
//! # What stays though nobody worked in it
//!
//! Two kinds of worktree stay with nothing of a worker in them, and are named to the person: one that was cut short
//! while git made it, and one that was cut short while git moved or removed it. Nothing tells the files that git
//! left there from those of a person, so nobody goes on with either. The agent of the first gets the next name.
//!
//! # What goes
//!
//! What the repository ignores goes with the folder. `worktree.removing` counts it before that and names what of it
//! stands at the top of the worktree. A commit that only a reflog holds goes with the entry and the branch. What a
//! clean filter of the repository takes out of a file, as the output of a notebook, is no change to git and goes.
//! Whoever takes the folder away while git removes it has what was left of it, which is no worktree any more. A
//! making that fails takes what somebody wrote there meanwhile with it, and nobody was told of the folder by then.

mod life;
mod look;
mod names;
#[cfg(test)]
mod tests;

pub use life::{
    Act, Branch, Entry, Folder, Holder, Life, Place, Recorded, Ref, Seen, Stays, TRIES, Trouble,
    Wanted,
};
pub use look::{Commit, Head, Ignored, Look, Name, TOP_MOST, USUAL, Why, keeps};
pub use names::{Names, NoBranch, branch, folders};
