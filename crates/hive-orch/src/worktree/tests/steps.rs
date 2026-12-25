//! The next step from one state of the log and the disk.

use core::time::Duration;

use super::*;

const NAMES: [Name; 2] = [Name::Plain, Name::Going];

/// Its agent ended, and the run goes on.
const GOES: Wanted = Wanted::Goes {
    over: false,
    again: false,
};

/// The run is over.
const OVER: Wanted = Wanted::Goes {
    over: true,
    again: false,
};

/// It is to be looked at again.
const AGAIN: Wanted = Wanted::Goes {
    over: false,
    again: true,
};

/// Something holds it back, for the first time.
fn later(trouble: Trouble) -> Act {
    let wait = Duration::from_secs(5);
    Act::Later { trouble, wait }
}

fn planned() -> Recorded {
    Recorded::Planned { base: commit(1) }
}

fn removing(branch_goes: bool) -> Recorded {
    Recorded::Removing {
        tip: commit(1),
        branch_goes,
    }
}

/// The first act of a life.
fn first(recorded: &Recorded, wanted: Wanted, seen: &Seen) -> Act {
    Life::default().next(recorded, wanted, seen)
}

/// The act after a look, in a life that goes on.
fn looks(life: &mut Life, recorded: &Recorded, seen: &Seen, look: &Look) -> Act {
    assert_eq!(life.next(recorded, GOES, seen), Act::Look);
    life.looked(look.clone());
    life.next(recorded, GOES, seen)
}

/// The act after the first look of a life.
fn looked(recorded: &Recorded, seen: &Seen, look: &Look) -> Act {
    looks(&mut Life::default(), recorded, seen, look)
}

/// The act that deletes the branch at the commit of the number `at`.
fn drops(at: u8) -> Act {
    let Holder::By(holder) = main_at(commit(at)) else {
        unreachable!("a ref");
    };
    Act::DropBranch {
        tip: commit(at),
        holder,
    }
}

fn removed(branch: Option<Stays>, beside: bool) -> Act {
    Act::SayRemoved { branch, beside }
}

/// A worktree that is kept, and how many of its files are gone, where a look told it.
fn kept(at: Place, gone: Option<u64>, why: Why) -> Act {
    Act::SayKept {
        at,
        tip: Some(commit(1)),
        head: None,
        gone,
        why: vec![why],
    }
}

/// The same disk without the branch.
fn unbranched(seen: Seen) -> Seen {
    let branch = Branch::Missing;
    Seen { branch, ..seen }
}

#[test]
fn a_worktree_is_made_once_by_the_daemon_that_planned_it() {
    let (nothing, whole) = (unbranched(seen(None)), seen(Some(Name::Plain)));
    let mut life = Life::default();
    let next = |life: &mut Life, seen: &Seen| life.next(&planned(), Wanted::Stands, seen);
    assert_eq!(next(&mut life, &nothing), Act::Add);
    let before = life.clone();
    life.added();
    // Somebody moved it to the other name since, and no agent works there.
    let moved = seen(Some(Name::Going));
    assert_eq!(next(&mut life.clone(), &moved), Act::Another);
    // No look is asked for: git may call it changed the moment it made it.
    assert_eq!(next(&mut life, &whole), Act::SayMade);
    // Git ended with an error. What stands there is no place for an agent, whatever it is.
    for there in [&whole, &seen(None), &nothing] {
        assert_eq!(next(&mut before.clone(), there), Act::Another);
    }
    // What ends well after another act is no making.
    let mut other = before.clone();
    assert_eq!(next(&mut other, &whole), Act::Another);
    other.added();
    assert_eq!(next(&mut other, &whole), Act::Another);
}

#[test]
fn a_making_that_another_daemon_began_is_not_gone_on_with() {
    // The branch was made, and nothing else.
    let mut parts = seen(Some(Name::Plain));
    parts.entry = Entry::Other;
    for there in [seen(None), parts.clone(), seen(Some(Name::Plain))] {
        let act = first(&planned(), Wanted::Stands, &there);
        assert_eq!(act, Act::Another, "{there:?}");
    }
    // Its agent has another one, and this one goes.
    let act = |seen: &Seen| first(&planned(), GOES, seen);
    assert_eq!(act(&seen(None)), drops(1));
    // Git was ended in the middle. Nobody can tell the files that it wrote from those of a person.
    assert_eq!(act(&parts), kept(Place::Plain, None, Why::Moved));
    parts.folder = Folder::Missing;
    assert_eq!(act(&parts), kept(Place::Nowhere, None, Why::Moved));
    // It stands whole, and goes the way of any other.
    let whole = seen(Some(Name::Plain));
    let act = looked(&planned(), &whole, &clean(Name::Plain));
    assert_eq!(act, Act::Move);
    let mut look = clean(Name::Plain);
    look.gone = Some(2);
    let act = looked(&planned(), &whole, &look);
    assert_eq!(act, kept(Place::Plain, Some(2), Why::Changed));
}

#[test]
fn what_another_took_before_anything_was_made_stays_there() {
    let act = |seen: &Seen| {
        assert_eq!(first(&planned(), Wanted::Stands, seen), Act::Another);
        first(&planned(), GOES, seen)
    };
    let mut taken = unbranched(seen(None));
    taken.folder = Folder::There;
    assert_eq!(act(&taken), removed(None, true));
    let mut other_name = unbranched(seen(None));
    other_name.going = Folder::There;
    assert_eq!(act(&other_name), removed(None, false));
    // A branch without the words of Hive in its reflog, at the very commit of the plan: that of another home.
    let mut branch = seen(None);
    branch.branch = Branch::At {
        tip: commit(1),
        made: false,
        holder: main_at(commit(1)),
        checked_out: Some(false),
    };
    assert_eq!(act(&branch), removed(Some(Stays::NotOurs), false));
}

#[test]
fn one_that_is_not_wanted_any_more_is_not_made() {
    let nothing = unbranched(seen(None));
    let act = first(&planned(), GOES, &nothing);
    assert_eq!(act, removed(None, false));
    // Its agent ended after it was made and before the log said so.
    let mut life = Life::default();
    assert_eq!(life.next(&planned(), Wanted::Stands, &nothing), Act::Add);
    life.added();
    let whole = seen(Some(Name::Plain));
    let act = looks(&mut life, &planned(), &whole, &clean(Name::Plain));
    assert_eq!(act, Act::Move);
}

#[test]
fn each_step_of_the_end_comes_right_after_a_look() {
    let mut life = Life::default();
    let [plain, going] = NAMES.map(|name| seen(Some(name)));
    let act = looks(&mut life, &Recorded::Made, &plain, &clean(Name::Plain));
    assert_eq!(act, Act::Move);
    let mut look = clean(Name::Going);
    look.ignored = Some(ignored(2));
    let says = Act::SayRemoving {
        tip: commit(1),
        branch_goes: true,
        ignored: ignored(2),
    };
    let act = looks(&mut life, &Recorded::Made, &going, &look);
    assert_eq!(act, says);
    // What the repository ignores goes first, and the look after it finds none of that.
    let gone = removing(true);
    assert_eq!(looks(&mut life, &gone, &going, &look), Act::Slim);
    let act = looks(&mut life, &gone, &going, &clean(Name::Going));
    assert_eq!(act, Act::Remove);
    let next = |life: &mut Life, seen: &Seen| life.next(&gone, GOES, seen);
    assert_eq!(next(&mut life, &seen(None)), drops(1));
    let nothing = unbranched(seen(None));
    assert_eq!(next(&mut life, &nothing), removed(None, false));
}

#[test]
fn a_look_serves_one_act_and_one_name() {
    let [plain, going] = NAMES.map(|name| seen(Some(name)));
    // It was taken under the name that the folder had before.
    let mut life = Life::default();
    let goes = |life: &mut Life, seen: &Seen| life.next(&Recorded::Made, GOES, seen);
    assert_eq!(goes(&mut life, &plain), Act::Look);
    life.looked(clean(Name::Plain));
    assert_eq!(goes(&mut life, &going), Act::Look);
    // It was taken for another act.
    life.looked(clean(Name::Going));
    assert!(matches!(goes(&mut life, &going), Act::SayRemoving { .. }));
    let act = life.next(&removing(true), GOES, &going);
    assert_eq!(act, Act::Look);
    // Nothing helped, and the next question begins anew.
    life.looked(clean(Name::Going));
    let mut unread = going.clone();
    unread.folder = Folder::Unknown;
    let act = life.next(&removing(true), GOES, &unread);
    assert_eq!(act, later(Trouble::Unread));
    let act = life.next(&removing(true), GOES, &going);
    assert_eq!(act, Act::Look);
}

#[test]
fn what_a_look_finds_stays_where_it_lies() {
    for (name, at) in [(Name::Plain, Place::Plain), (Name::Going, Place::Going)] {
        let mut look = clean(name);
        look.changed = Some(1);
        let act = looked(&Recorded::Made, &seen(Some(name)), &look);
        assert_eq!(act, kept(at, Some(0), Why::Changed));
    }
    let going = seen(Some(Name::Going));
    // The same after the log said that it goes.
    let mut look = clean(Name::Going);
    look.stash = None;
    look.ignored = Some(ignored(1));
    let act = looked(&removing(true), &going, &look);
    // It is asked again before that keeps it.
    assert_eq!(act, later(Trouble::Unread));
    look.unseen = Some(1);
    let act = looked(&removing(true), &going, &look);
    let says = Act::SayKept {
        at: Place::Going,
        tip: Some(commit(1)),
        head: None,
        gone: Some(0),
        why: vec![Why::Changed, Why::Unread],
    };
    assert_eq!(act, says);
}

#[test]
fn the_repository_of_a_submodule_keeps_a_folder_in_which_nothing_of_it_is_left() {
    // The commit of the worker is in that repository alone, and git calls the folder clean.
    for (recorded, name) in [
        (Recorded::Made, Name::Plain),
        (Recorded::Made, Name::Going),
        (removing(true), Name::Going),
    ] {
        let mut look = clean(name);
        look.entry = Some(names(&["HEAD", "index", "modules"]));
        let act = looked(&recorded, &seen(Some(name)), &look);
        assert!(
            matches!(&act, Act::SayKept { why, .. } if *why == [Why::RepositoryWithin]),
            "{act:?}"
        );
    }
}

#[test]
fn a_commit_on_no_branch_keeps_the_worktree_and_is_named() {
    let mut look = clean(Name::Plain);
    look.head = Some((Head::Nowhere, commit(7)));
    look.not_held = Some(1);
    let act = looked(&Recorded::Made, &seen(Some(Name::Plain)), &look);
    let says = Act::SayKept {
        at: Place::Plain,
        tip: Some(commit(1)),
        head: Some(commit(7)),
        gone: Some(0),
        why: vec![Why::NotHeld, Why::Moved],
    };
    assert_eq!(act, says);
    // The branch of somebody else holds its commits by itself.
    look.head = Some((Head::Another, commit(7)));
    look.not_held = Some(0);
    let act = looked(&Recorded::Made, &seen(Some(Name::Plain)), &look);
    assert_eq!(act, kept(Place::Plain, Some(0), Why::Moved));
}

#[test]
fn a_folder_that_cannot_be_moved_stays_under_its_name() {
    let plain = seen(Some(Name::Plain));
    // Git would move it into the folder that stands under the other name.
    let mut blocked = plain.clone();
    blocked.going = Folder::There;
    let act = looked(&Recorded::Made, &blocked, &clean(Name::Plain));
    assert_eq!(act, kept(Place::Plain, Some(0), Why::Blocked));
    // Git refused, which on Windows says that a process works in it. That may be over in a moment.
    let mut life = Life::default();
    let mut next = || looks(&mut life, &Recorded::Made, &plain, &clean(Name::Plain));
    assert_eq!(next(), Act::Move);
    assert_eq!(next(), later(Trouble::InUse));
    assert_eq!(next(), Act::Move);
}

/// Asks for one that goes until it rests or something holds it back, with the same found each time.
fn until_later(
    life: &mut Life,
    recorded: &Recorded,
    wanted: Wanted,
    seen: &Seen,
    look: &Look,
) -> Act {
    for _ in 0..5 {
        match life.next(recorded, wanted, seen) {
            Act::Look => life.looked(look.clone()),
            Act::Move | Act::Slim | Act::Remove | Act::DropBranch { .. } => {}
            act => return act,
        }
    }
    panic!("the same step again and again");
}

#[test]
fn what_holds_it_back_is_asked_for_after_longer_waits_and_kept_once_the_run_is_over() {
    let [plain, going] = NAMES.map(|name| seen(Some(name)));
    let mut left = clean(Name::Going);
    left.ignored = Some(ignored(1));
    let mut in_use = clean(Name::Plain);
    in_use.in_use = Some(true);
    let mut unread = clean(Name::Plain);
    unread.mount_within = None;
    let mut git_runs = plain.clone();
    git_runs.git_runs = Some(true);
    let mut lost = plain.clone();
    lost.entry = Entry::Unknown;
    let made = Recorded::Made;
    // What is found each time, what the run says of it, and the reason at the end.
    for (recorded, there, look, trouble, at, gone, why) in [
        (
            &made,
            &plain,
            &clean(Name::Plain),
            Trouble::InUse,
            Place::Plain,
            Some(0),
            Why::InUse,
        ),
        (
            &made,
            &plain,
            &in_use,
            Trouble::InUse,
            Place::Plain,
            Some(0),
            Why::InUse,
        ),
        (
            &made,
            &plain,
            &unread,
            Trouble::Unread,
            Place::Plain,
            Some(0),
            Why::Unread,
        ),
        (
            &removing(true),
            &going,
            &left,
            Trouble::NotDeleted,
            Place::Going,
            Some(0),
            Why::NotDeleted,
        ),
        (
            &removing(true),
            &going,
            &clean(Name::Going),
            Trouble::NotDeleted,
            Place::Going,
            Some(0),
            Why::NotDeleted,
        ),
        (
            &made,
            &git_runs,
            &unread,
            Trouble::GitRuns,
            Place::Plain,
            None,
            Why::InUse,
        ),
        (
            &made,
            &lost,
            &unread,
            Trouble::Unread,
            Place::Unknown,
            None,
            Why::Unread,
        ),
    ] {
        let mut life = Life::default();
        let mut waits = Vec::new();
        for _ in 0..10 {
            match until_later(&mut life, recorded, GOES, there, look) {
                Act::Later {
                    trouble: says,
                    wait,
                } if says == trouble => waits.push(wait.as_secs()),
                act => panic!("{act:?}"),
            }
        }
        // While the run goes on it is asked for without an end, and not more often than that.
        assert_eq!(waits, [5, 10, 20, 40, 80, 160, 320, 640, 640, 640]);
        let act = until_later(&mut life, recorded, OVER, there, look);
        assert_eq!(act, kept(at, gone, why), "{trouble:?}");
        // The run was over before: there are as many tries as before.
        let mut life = Life::default();
        for _ in 0..TRIES {
            let act = until_later(&mut life, recorded, OVER, there, look);
            assert!(matches!(act, Act::Later { .. }), "{act:?}");
        }
        let act = until_later(&mut life, recorded, OVER, there, look);
        assert_eq!(act, kept(at, gone, why), "{trouble:?}");
    }
}

#[test]
fn each_thing_that_held_it_back_is_named_at_the_end() {
    let plain = seen(Some(Name::Plain));
    let mut look = clean(Name::Plain);
    look.in_use = Some(true);
    look.mount_within = None;
    let mut life = Life::default();
    let mut next = || until_later(&mut life, &Recorded::Made, OVER, &plain, &look);
    for _ in 0..TRIES {
        assert!(matches!(next(), Act::Later { .. }));
    }
    let says = next();
    let both = [Why::InUse, Why::Unread];
    assert!(
        matches!(&says, Act::SayKept { why, .. } if *why == both),
        "{says:?}"
    );
}

#[test]
fn a_branch_that_cannot_be_deleted_is_named_at_the_end() {
    let mut unread = seen(None);
    unread.branch = Branch::Unknown;
    for (there, trouble, stays) in [
        (seen(None), Trouble::NotDeleted, Stays::NotDeleted),
        (unread, Trouble::Unread, Stays::Unread),
    ] {
        let mut life = Life::default();
        let mut next = || {
            until_later(
                &mut life,
                &removing(true),
                OVER,
                &there,
                &clean(Name::Going),
            )
        };
        for _ in 0..TRIES {
            assert!(matches!(next(), Act::Later { trouble: says, .. } if says == trouble));
        }
        assert_eq!(next(), removed(Some(stays), false));
    }
}

#[test]
fn a_word_of_the_log_begins_the_tries_anew() {
    let [plain, going] = NAMES.map(|name| seen(Some(name)));
    let mut life = Life::default();
    let mut in_use = clean(Name::Plain);
    in_use.in_use = Some(true);
    for _ in 0..TRIES {
        until_later(&mut life, &Recorded::Made, OVER, &plain, &in_use);
    }
    let says = until_later(
        &mut life,
        &Recorded::Made,
        OVER,
        &going,
        &clean(Name::Going),
    );
    assert!(matches!(says, Act::SayRemoving { .. }));
    let act = until_later(
        &mut life,
        &removing(true),
        OVER,
        &going,
        &clean(Name::Going),
    );
    assert_eq!(act, later(Trouble::NotDeleted));
}

#[test]
fn a_deletion_that_does_not_come_about_is_not_asked_for_twice() {
    let going = seen(Some(Name::Going));
    let mut left = clean(Name::Going);
    left.ignored = Some(ignored(1));
    let not_deleted = later(Trouble::NotDeleted);
    for (look, act) in [(&left, Act::Slim), (&clean(Name::Going), Act::Remove)] {
        let mut life = Life::default();
        assert_eq!(looks(&mut life, &removing(true), &going, look), act);
        let again = looks(&mut life, &removing(true), &going, look);
        assert_eq!(again, not_deleted);
        // It is tried again after the wait.
        assert_eq!(looks(&mut life, &removing(true), &going, look), act);
    }
    // The other ref that held the commit moved in between, and git verified it.
    let mut life = Life::default();
    let mut next = |seen: &Seen| life.next(&removing(true), GOES, seen);
    assert_eq!(next(&seen(None)), drops(1));
    assert_eq!(next(&seen(None)), not_deleted);
}

#[test]
fn a_deletion_that_was_cut_short_is_not_gone_on_with() {
    // Git was ended in it: a part of the folder is left, and its link or its entry is not.
    let mut parts = seen(Some(Name::Going));
    for entry in [Entry::Other, Entry::Missing] {
        parts.entry = entry;
        let act = first(&removing(true), GOES, &parts);
        assert_eq!(act, kept(Place::Going, None, Why::Moved), "{entry:?}");
    }
    // Somebody took the folder. It is no worktree without its entry, so that stays.
    let mut taken = seen(None);
    taken.entry = Entry::Other;
    for recorded in [Recorded::Made, removing(true)] {
        let act = first(&recorded, GOES, &taken);
        assert_eq!(act, kept(Place::Nowhere, None, Why::Moved));
    }
    // Somebody moved it back to its name.
    let act = first(&removing(true), GOES, &seen(Some(Name::Plain)));
    assert_eq!(act, kept(Place::Plain, None, Why::Moved));
    // Something stands under both names.
    let mut both = parts;
    both.folder = Folder::There;
    let act = first(&removing(true), GOES, &both);
    assert_eq!(act, kept(Place::Both, None, Why::Moved));
}

#[test]
fn one_that_somebody_took_away_whole_is_said_to_be_gone() {
    // The branch may hold work, and nobody but the person can say where the folder went.
    let act = first(&Recorded::Made, GOES, &seen(None));
    assert_eq!(act, kept(Place::Nowhere, None, Why::Moved));
    let mut nothing = unbranched(seen(None));
    nothing.folder = Folder::There;
    let act = first(&Recorded::Made, GOES, &nothing);
    let says = Act::SayKept {
        at: Place::Plain,
        tip: None,
        head: None,
        gone: None,
        why: vec![Why::Moved],
    };
    assert_eq!(act, says);
}

#[test]
fn the_branch_goes_only_where_another_ref_holds_its_last_commit() {
    let of = |tip: u8, made, holder, checked_out| Branch::At {
        tip: commit(tip),
        made,
        holder,
        checked_out,
    };
    let main = || main_at(commit(1));
    let unread = later(Trouble::Unread);
    let stays = |why| removed(Some(why), false);
    for (branch, act) in [
        (at(1), drops(1)),
        (of(1, false, main(), Some(false)), stays(Stays::NotOurs)),
        (of(2, true, main(), Some(false)), stays(Stays::Moved)),
        (of(1, true, main(), Some(true)), stays(Stays::CheckedOut)),
        (
            of(1, true, Holder::Nobody, Some(false)),
            stays(Stays::NotHeld),
        ),
        (of(1, true, Holder::Unknown, Some(false)), unread.clone()),
        (of(1, true, main(), None), unread.clone()),
        (Branch::Unknown, unread.clone()),
        (Branch::Missing, removed(None, false)),
    ] {
        let there = Seen {
            branch: branch.clone(),
            ..seen(None)
        };
        let next = |branch_goes| first(&removing(branch_goes), GOES, &there);
        assert_eq!(next(true), act, "{branch:?}");
        // The log said that it stays.
        let recorded = if act == drops(1) {
            stays(Stays::Recorded)
        } else {
            act.clone()
        };
        assert_eq!(next(false), recorded, "{branch:?}");
        // The log says what will become of it before the folder goes.
        let mut whole = seen(Some(Name::Going));
        whole.branch = branch;
        let says = match act {
            Act::Later { .. } => unread.clone(),
            act => Act::SayRemoving {
                tip: commit(1),
                branch_goes: matches!(act, Act::DropBranch { .. }),
                ignored: Ignored::default(),
            },
        };
        let act = looked(&Recorded::Made, &whole, &clean(Name::Going));
        assert_eq!(act, says);
    }
    // What somebody put under its name meanwhile is told, and left there.
    let mut beside = unbranched(seen(None));
    beside.folder = Folder::There;
    let act = first(&removing(true), GOES, &beside);
    assert_eq!(act, removed(None, true));
}

#[test]
fn an_annotated_tag_holds_a_commit_by_its_own_id() {
    let tag = Ref {
        name: "refs/tags/v1".to_owned(),
        at: commit(9),
    };
    let mut there = seen(None);
    there.branch = Branch::At {
        tip: commit(1),
        made: true,
        holder: Holder::By(tag.clone()),
        checked_out: Some(false),
    };
    let act = first(&removing(true), GOES, &there);
    let tip = commit(1);
    assert_eq!(act, Act::DropBranch { tip, holder: tag });
}

#[test]
fn what_could_not_be_told_changes_nothing() {
    let unread = later(Trouble::Unread);
    let states = [planned(), Recorded::Made, removing(true), removing(false)];
    let asks: [fn(&mut Seen); 4] = [
        |seen| seen.folder = Folder::Unknown,
        |seen| seen.going = Folder::Unknown,
        |seen| seen.entry = Entry::Unknown,
        |seen| seen.git_runs = None,
    ];
    for recorded in &states {
        for at in [None, Some(Name::Plain), Some(Name::Going)] {
            for ask in asks {
                let mut there = seen(at);
                ask(&mut there);
                let act = first(recorded, GOES, &there);
                assert_eq!(act, unread, "{recorded:?} {there:?}");
            }
        }
    }
}

#[test]
fn a_git_that_still_runs_is_waited_for() {
    // It outlived the daemon that started it, and whatever stands there may change under it.
    for recorded in [planned(), Recorded::Made, removing(true)] {
        for at in [None, Some(Name::Plain), Some(Name::Going)] {
            let mut there = seen(at);
            there.git_runs = Some(true);
            for wanted in [Wanted::Stands, GOES] {
                // An agent has another one already where this one goes.
                let goes = wanted == Wanted::Stands && recorded == removing(true);
                let act = if goes {
                    Act::Another
                } else {
                    later(Trouble::GitRuns)
                };
                assert_eq!(first(&recorded, wanted, &there), act, "{recorded:?} {at:?}");
            }
        }
    }
}

#[test]
fn a_folder_that_went_between_two_readings_is_not_whole() {
    // Git listed it, and it was gone when the disk was asked.
    for name in NAMES {
        let mut there = seen(None);
        there.entry = Entry::At(name);
        let act = first(&Recorded::Made, Wanted::Stands, &there);
        assert_eq!(act, Act::Another);
        let act = first(&removing(true), GOES, &there);
        assert_eq!(act, kept(Place::Nowhere, None, Why::Moved));
    }
}

#[test]
fn an_agent_works_only_where_its_worktree_stands_whole_under_its_name() {
    let at = Place::Plain;
    let mut parts = seen(Some(Name::Plain));
    parts.entry = Entry::Other;
    let mut unread = seen(None);
    unread.entry = Entry::Unknown;
    for recorded in [Recorded::Made, Recorded::Kept { made: true, at }] {
        for (there, act) in [
            (seen(Some(Name::Plain)), Act::Rest),
            // There is no way back from the other name.
            (seen(Some(Name::Going)), Act::Another),
            (seen(None), Act::Another),
            // Its branch is gone as well, and it is not made a second time.
            (unbranched(seen(None)), Act::Another),
            (parts.clone(), Act::Another),
            (unread.clone(), later(Trouble::Unread)),
        ] {
            assert_eq!(first(&recorded, Wanted::Stands, &there), act, "{there:?}");
        }
    }
    // One that never was whole, or of which something was taken away, is none, whatever stands there. Nothing is
    // taken away for an agent that is wanted.
    let never = Recorded::Kept { made: false, at };
    for recorded in [never, Recorded::Removed, removing(true)] {
        for at in [None, Some(Name::Plain), Some(Name::Going)] {
            assert_eq!(first(&recorded, Wanted::Stands, &seen(at)), Act::Another);
        }
    }
}

#[test]
fn what_stays_or_is_gone_rests() {
    let at = Place::Going;
    for recorded in [
        Recorded::Removed,
        Recorded::Kept { made: true, at },
        Recorded::Kept { made: false, at },
    ] {
        let mut there = seen(Some(Name::Going));
        there.git_runs = Some(true);
        for wanted in [GOES, OVER] {
            assert_eq!(first(&recorded, wanted, &there), Act::Rest);
        }
    }
    // What is gone is not asked for again.
    let act = first(&Recorded::Removed, AGAIN, &seen(None));
    assert_eq!(act, Act::Rest);
}

#[test]
fn one_that_is_kept_is_looked_at_again_on_a_word_and_goes_as_any_other() {
    let [plain, going] = NAMES.map(|name| seen(Some(name)));
    for made in [true, false] {
        let kept_at = |at| Recorded::Kept { made, at };
        let next = |life: &mut Life, seen: &Seen, look: Name| {
            assert_eq!(life.next(&kept_at(Place::Plain), AGAIN, seen), Act::Look);
            life.looked(clean(look));
            life.next(&kept_at(Place::Plain), AGAIN, seen)
        };
        let mut life = Life::default();
        assert_eq!(next(&mut life, &plain, Name::Plain), Act::Move);
        let says = next(&mut life, &going, Name::Going);
        assert!(matches!(says, Act::SayRemoving { .. }), "{says:?}");
        // Nothing or a part of it is there: it is kept once more, and named where it lies now.
        let act = first(&kept_at(Place::Going), AGAIN, &seen(None));
        assert_eq!(act, kept(Place::Nowhere, None, Why::Moved));
        // A daemon was ended between the two, and the log would name the wrong place for good.
        let act = first(&kept_at(Place::Plain), GOES, &going);
        assert_eq!(act, Act::Look);
        let act = first(&kept_at(Place::Going), GOES, &going);
        assert_eq!(act, Act::Rest);
    }
}

#[test]
fn an_agent_that_is_wanted_again_begins_the_question_anew() {
    let plain = seen(Some(Name::Plain));
    let mut life = Life::default();
    let next = |life: &mut Life, wanted| life.next(&Recorded::Made, wanted, &plain);
    assert_eq!(next(&mut life, GOES), Act::Look);
    life.looked(clean(Name::Plain));
    // It worked on in between, and the look is from before that.
    assert_eq!(next(&mut life, Wanted::Stands), Act::Rest);
    assert_eq!(next(&mut life, GOES), Act::Look);
    // A move that failed before that is tried again without a wait.
    for _ in 0..2 {
        let act = looks(&mut life, &Recorded::Made, &plain, &clean(Name::Plain));
        assert_eq!(act, Act::Move);
        assert_eq!(next(&mut life, Wanted::Stands), Act::Rest);
    }
    // One that was to go before the log called it made is not called so any more.
    let mut life = Life::default();
    let next = |life: &mut Life, wanted, seen| life.next(&planned(), wanted, seen);
    let nothing = unbranched(seen(None));
    assert_eq!(next(&mut life, Wanted::Stands, &nothing), Act::Add);
    life.added();
    assert_eq!(next(&mut life, GOES, &plain), Act::Look);
    assert_eq!(next(&mut life, Wanted::Stands, &plain), Act::Another);
}
