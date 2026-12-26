use hive_core::id::{RANDOM_BYTES, RunId};
use hive_core::name::{AgentName, RunName};
use hive_core::time::Timestamp;

use super::*;

mod drawn;
mod steps;

/// The commit of the number `n`.
fn commit(n: u8) -> Commit {
    Commit::new(&format!("{n:040x}")).expect("the id of a commit")
}

/// A look that found nothing to lose, under one of the two names.
fn clean(at: Name) -> Look {
    Look {
        at,
        head: Some((Head::Ours, commit(1))),
        changed: Some(0),
        gone: Some(0),
        unseen: Some(0),
        not_held: Some(0),
        stash: Some(false),
        entry: Some(names(&USUAL)),
        repository_within: Some(false),
        mount_within: Some(false),
        in_use: Some(false),
        ignored: Some(Ignored::default()),
    }
}

/// The names in an entry.
fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// One thing that a look finds, on a clean one.
type Finds = fn(&mut Look);

#[test]
fn nothing_goes_that_a_look_found_work_in_or_could_not_read() {
    assert_eq!(keeps(&clean(Name::Going)), []);
    let finds: [(Finds, Why); 10] = [
        (|look| look.changed = Some(1), Why::Changed),
        (|look| look.gone = Some(1), Why::Changed),
        // A file in the folder of a submodule, of which git says nothing.
        (|look| look.unseen = Some(1), Why::Changed),
        (|look| look.not_held = Some(1), Why::NotHeld),
        (|look| look.stash = Some(true), Why::Stash),
        (
            |look| look.repository_within = Some(true),
            Why::RepositoryWithin,
        ),
        (|look| look.mount_within = Some(true), Why::MountWithin),
        (|look| look.in_use = Some(true), Why::InUse),
        (
            |look| look.head = Some((Head::Another, commit(1))),
            Why::Moved,
        ),
        (
            |look| look.head = Some((Head::Nowhere, commit(1))),
            Why::Moved,
        ),
    ];
    for (find, why) in finds {
        let mut look = clean(Name::Going);
        find(&mut look);
        assert_eq!(keeps(&look), [why]);
    }
    let unread: [Finds; 11] = [
        |look| look.head = None,
        |look| look.changed = None,
        |look| look.gone = None,
        |look| look.unseen = None,
        |look| look.not_held = None,
        |look| look.stash = None,
        |look| look.entry = None,
        |look| look.repository_within = None,
        |look| look.mount_within = None,
        |look| look.in_use = None,
        |look| look.ignored = None,
    ];
    for find in unread {
        let mut look = clean(Name::Going);
        find(&mut look);
        assert_eq!(keeps(&look), [Why::Unread], "{look:?}");
    }
    // What the repository ignores keeps nothing.
    let mut look = clean(Name::Going);
    look.ignored = Some(ignored(3));
    assert_eq!(keeps(&look), []);
}

#[test]
fn the_reasons_come_once_in_their_order() {
    let look = Look {
        head: Some((Head::Nowhere, commit(1))),
        changed: Some(2),
        gone: Some(3),
        unseen: Some(1),
        not_held: Some(4),
        stash: Some(true),
        entry: Some(names(&["MERGE_HEAD", "index.lock", "modules"])),
        repository_within: Some(true),
        mount_within: Some(true),
        in_use: Some(true),
        ignored: None,
        ..clean(Name::Plain)
    };
    let all = [
        Why::Changed,
        Why::NotHeld,
        Why::Stash,
        Why::Unfinished,
        Why::RepositoryWithin,
        Why::MountWithin,
        Why::InUse,
        Why::Moved,
        Why::Unread,
    ];
    assert_eq!(keeps(&look), all);
}

#[test]
fn an_entry_after_usual_work_keeps_nothing_and_any_other_name_does() {
    let why = |name: &str| {
        let mut look = clean(Name::Plain);
        look.entry = Some(names(&["HEAD", "index", name]));
        keeps(&look)
    };
    // What a commit, a tag, a fetch and a merge that is over leave there, and an index in two parts.
    for name in USUAL {
        assert_eq!(why(name), [], "{name}");
    }
    let shared = "sharedindex.13c397b1764f0db1532fd734df7b1befc7205f57";
    assert_eq!(why(shared), []);
    for name in [
        "BISECT_LOG",
        "CHERRY_PICK_HEAD",
        "MERGE_HEAD",
        "MERGE_MSG",
        "REVERT_HEAD",
        "SQUASH_MSG",
        "head",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
        "notes.txt",
    ] {
        assert_eq!(why(name), [Why::Unfinished], "{name}");
    }
    // Git moves and removes no worktree with this one, also where nothing of a submodule is in the folder.
    assert_eq!(why("modules"), [Why::RepositoryWithin]);
    // A git at work, or one that was ended.
    for name in ["index.lock", "HEAD.lock"] {
        assert_eq!(why(name), [Why::InUse], "{name}");
    }
}

/// So many entries that the repository ignores.
fn ignored(count: u64) -> Ignored {
    let top = vec!["target".to_owned()];
    Ignored { count, top }
}

#[test]
fn a_commit_is_a_full_id_as_git_writes_it() {
    for text in ["a".repeat(40), "0".repeat(64)] {
        assert_eq!(Commit::new(&text).expect("a commit").as_str(), text);
    }
    for text in ["", "abc", &"a".repeat(41), &"A".repeat(40), &"g".repeat(40)] {
        assert_eq!(Commit::new(text), None, "{text}");
    }
}

/// The run `export-214`, whose id ends with these six bytes.
fn run(last: [u8; 6]) -> (RunName, RunId) {
    let mut random = [0; RANDOM_BYTES];
    random[RANDOM_BYTES - 6..].copy_from_slice(&last);
    let at = Timestamp::from_unix_millis(1_766_000_000_000).expect("an instant of Hive");
    ("export-214".parse().expect("a run"), RunId::new(at, random))
}

fn agent(name: &str) -> AgentName {
    name.parse().expect("the name of an agent")
}

#[test]
fn a_folder_is_short_and_names_the_run_and_the_agent() {
    let (name, id) = run([0, 1, 2, 3, 0x1a, 0x2b]);
    let names = folders(&name, id, &agent("developer-1"));
    assert_eq!(
        names.each_ref().map(|names| names.plain.as_str()),
        [
            "worktrees/export-214-1a2b/developer-1",
            "worktrees/export-214-02031a2b/developer-1",
            "worktrees/export-214-000102031a2b/developer-1",
        ]
    );
    assert_eq!(names[0].going, "worktrees/export-214.1a2b/developer-1");
    let long: RunName = "r".repeat(64).parse().expect("a run");
    let one = folders(&long, id, &agent(&"a".repeat(64)));
    let other = folders(&long, id, &agent(&format!("{}b", "a".repeat(63))));
    for (one, other) in one.iter().zip(&other) {
        assert_ne!(one, other, "two agents that are alike up to the cut");
        assert!(one.plain.len() <= 68, "{one:?}");
        // A path that git can read under the one name can be read under the other.
        assert_eq!(one.plain.len(), one.going.len());
        assert_ne!(one.plain, one.going);
    }
    assert_eq!(one[0].plain.len(), 60);
    // A name of 24 characters is not cut. It may be what another one is cut to, so there are three to choose.
    let whole = folders(&name, id, &agent(&"a".repeat(24)));
    assert!(whole[0].plain.ends_with(&format!("/{}", "a".repeat(24))));
    let cut = one[0]
        .plain
        .rsplit('/')
        .next()
        .expect("the name of the agent");
    let twin = folders(&long, id, &agent(cut));
    assert_eq!(twin[0], one[0]);
    assert_ne!(twin[1], one[1]);
}

#[test]
fn a_branch_is_one_that_git_can_hold_beside_the_others() {
    let (name, id) = run([0, 1, 2, 3, 0x1a, 0x2b]);
    let of = |there: &[&str]| branch(&name, id, &agent("developer-1"), there.iter().copied());
    let named = |text: &str| Ok(text.to_owned());
    let (plain, second) = (
        "hive/export-214/developer-1",
        "hive/export-214-1a2b/developer-1",
    );
    for there in [
        &[][..],
        &["main", "hive-old", "hive/export-2/developer-1"],
        &[
            "hive/export-214/developer-2",
            "hive/export-214/developer-10",
        ],
    ] {
        assert_eq!(of(there), named(plain), "{there:?}");
    }
    for taken in [
        plain,
        "hive/export-214/Developer-1",
        "hive/export-214",
        "hive/export-214/developer-1/more",
        // The folder of the run is there in another case, and git would put ours into it.
        "hive/Export-214/developer-7",
        "hive/EXPORT-214",
    ] {
        assert_eq!(of(&[taken]), named(second), "{taken}");
    }
    assert_eq!(of(&["hive"]), Err(NoBranch::Hive));
    assert_eq!(of(&["HIVE", plain]), Err(NoBranch::Hive));
    assert_eq!(of(&["Hive/notes"]), Err(NoBranch::Hive));
    assert_eq!(of(&["main", "Hive/export-214/x"]), Err(NoBranch::Hive));
    let all = [
        plain,
        second,
        "hive/export-214-02031a2b/developer-1",
        "hive/export-214-000102031a2b/developer-1",
    ];
    assert_eq!(of(&all[..3]), named(all[3]));
    assert_eq!(of(&all), Err(NoBranch::Taken));
}

/// The ref of the person that holds a commit.
fn main_at(commit: Commit) -> Holder {
    Holder::By(Ref {
        name: "refs/heads/main".to_owned(),
        at: commit,
    })
}

/// The branch that Hive made, at the commit of the number `n`, which the branch of the person holds as well.
fn at(n: u8) -> Branch {
    Branch::At {
        tip: commit(n),
        made: true,
        holder: main_at(commit(n)),
        checked_out: Some(false),
    }
}

/// What stands on the disk where the worktree is whole under this name, or nothing of it is there.
fn seen(at: Option<Name>) -> Seen {
    let there = |name| match at {
        Some(at) if at == name => Folder::There,
        _ => Folder::Missing,
    };
    Seen {
        folder: there(Name::Plain),
        going: there(Name::Going),
        entry: at.map_or(Entry::Missing, Entry::At),
        branch: self::at(1),
        git_runs: Some(false),
    }
}
