//! The fixture repository with ten seeded faults, and its clean copy.
//!
//! The studio is a project with three below it: the shop, whose repository this is, the notes and
//! the depot. The ten faults are the ones that the plan names: a path, a command, a flag and a
//! function that are gone, a path that was renamed, a rule in two layers, a date, a counter, a skill
//! and a server that are never used, and a fact that three projects keep. The clean copy says the same rightly, and holds
//! beside it what looks like each fault and is none.

use std::collections::BTreeMap;

use hive_analyse::detectors::facts::Gift;
use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::stale::{Gone, Reference, Renamed, Repository, Runner, Stands};
use hive_analyse::optimizer::tracked::Tracked;
use hive_analyse::optimizer::unused::Carried;
use hive_analyse::optimizer::{Evidence, Fault, Kind, Opening, Owner, breaker, find};

use super::world::{Repo, id, instructions, project};

const STUDIO: usize = 1;
const SHOP: usize = 2;
const NOTES: usize = 3;
const DEPOT: usize = 4;

/// What the studio says, which every project below it is told as well.
const OF_STUDIO: &str = "# Studio

- Ask before you delete a file that you did not write.
";

/// The instruction file of the shop with its faults.
const SEEDED: &str = "# Shop

Last updated: 2030-01-07
Open tickets: 214

- The totals are made in `src/old_cart.rs`.
- Run `just fmt` before each commit.
- The items are sorted in `src/list.rs`.
- `load_all()` reads the carts at the start.
- Ask before you delete a file that you did not write.
- The registry of the packages is closed on Sundays.
";

/// The same file as it should be.
const CLEAN: &str = "# Shop

Since 2030-01-07 the totals are made in `src/cart.rs`, and `src/old_cart.rs` was removed.

- Run `just lint` before each commit.
- Pack with `node tools/pack.mjs --quick`.
- Never read `src/list.rs` again.
- `load_some()` reads the carts at the start.
- Ask before you delete a table that you did not make.
- A template of a page lies at `src/<name>.rs`, as `src/example.rs`.
";

/// The fact that the shop, the notes and the depot keep.
const SHARED: &str = "- The registry of the packages is closed on Sundays.\n";

/// The repository of the shop: what it holds now, and what its history held. Gives the commit that
/// took the old things away.
fn shop(word: &str) -> (Repo, String) {
    let repo = Repo::new(word);
    repo.write("src/old_cart.rs", "pub fn total() {}\n");
    repo.write(
        "src/cart.rs",
        "pub fn load_all() {}\npub fn load_some() {}\n",
    );
    repo.write(
        "justfile",
        "test:\n    cargo test\n\nlint:\n    cargo clippy\n\nfmt:\n    cargo fmt\n",
    );
    repo.write("src/list.rs", "pub fn sort() {}\n");
    repo.write("tools/pack.mjs", "import './flags.mjs';\n");
    repo.write("AGENTS.md", SEEDED);
    repo.commit("The shop as it was");
    std::fs::remove_file(repo.root().join("src/old_cart.rs")).expect("the file goes");
    repo.write("src/cart.rs", "pub fn load_some() {}\n// The totals.\n");
    repo.write(
        "justfile",
        "test:\n    cargo test\n\nlint:\n    cargo clippy\n",
    );
    repo.git(&["mv", "src/list.rs", "src/items.rs"]);
    let commit = repo.commit("The shop as it is");
    (repo, commit)
}

/// What the optimizer finds with this instruction file of the shop.
fn found(repo: &Repo, of_shop: &str, others: &str, carried: &[Carried]) -> Vec<Fault> {
    let projects = [
        project(STUDIO, "studio", None),
        project(SHOP, "shop", Some(STUDIO)),
        project(NOTES, "notes", Some(STUDIO)),
        project(DEPOT, "depot", Some(STUDIO)),
    ];
    let layers = [
        instructions(STUDIO, OF_STUDIO),
        instructions(SHOP, of_shop),
        instructions(NOTES, others),
        instructions(DEPOT, others),
    ];
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    let tracked: &dyn Repository = &tracked;
    find(&Opening {
        layers: &layers,
        projects: &projects,
        repositories: BTreeMap::from([((id(SHOP), None), tracked)]),
        carried,
        ..Opening::default()
    })
}

fn carried(gift: Gift, used: u64) -> Carried {
    Carried {
        project: id(SHOP),
        gift,
        given: 40,
        used,
    }
}

#[test]
fn each_of_the_ten_seeded_faults_is_found_with_its_evidence() {
    let (repo, commit) = shop("seeded");
    let given = [
        carried(Gift::Skill("release".into()), 0),
        carried(Gift::Server("tracker".into()), 0),
    ];
    let faults = found(&repo, SEEDED, SHARED, &given);

    // Of the shop: the line in the file, from 1, and what shows the fault.
    let of_shop: Vec<(Option<usize>, Kind, &Evidence)> = faults
        .iter()
        .filter(|fault| fault.owner == Owner::Project(id(SHOP)))
        .map(|fault| {
            let line = fault.place.as_ref().map(|place| place.first + 1);
            (line, fault.kind, &fault.evidence)
        })
        .collect();
    let gone = |reference, renamed| {
        Evidence::Gone(Gone {
            reference,
            commit: commit.clone(),
            renamed,
        })
    };
    let varies = |sort, label: &str, value: &str| {
        Evidence::Varies(breaker::Varying {
            sort,
            label: label.into(),
            value: value.into(),
        })
    };
    let place = |layer, line| hive_analyse::optimizer::Place::new(layer, line - 1..line);
    let unused = |gift| Evidence::Unused { gift, sessions: 40 };
    let items = Renamed {
        from: "src/list.rs".into(),
        to: "src/items.rs".into(),
    };
    let expected = [
        (
            Some(6),
            Kind::Stale,
            gone(Reference::Path("src/old_cart.rs".into()), None),
        ),
        (
            Some(7),
            Kind::Stale,
            gone(Reference::Command(Runner::Just, "fmt".into()), None),
        ),
        (
            Some(8),
            Kind::Stale,
            gone(Reference::Path("src/list.rs".into()), Some(items)),
        ),
        (
            Some(9),
            Kind::Stale,
            gone(Reference::Function("load_all".into()), None),
        ),
        (
            Some(10),
            Kind::Repeated,
            Evidence::Same { other: place(0, 3) },
        ),
        (
            Some(3),
            Kind::Breaker,
            varies(breaker::Varies::Date, "last updated", "2030-01-07"),
        ),
        (
            Some(4),
            Kind::Breaker,
            varies(breaker::Varies::Counter, "open tickets", "214"),
        ),
        (None, Kind::Unused, unused(Gift::Server("tracker".into()))),
        (None, Kind::Unused, unused(Gift::Skill("release".into()))),
        (
            Some(11),
            Kind::WrongOwner,
            Evidence::Shared {
                others: vec![place(2, 1), place(3, 1)],
                to: Some(id(STUDIO)),
            },
        ),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|(line, kind, evidence)| (*line, *kind, evidence))
        .collect();
    assert_eq!(of_shop, expected);

    // The tenth is one fault of three files, and nothing else is found of the other two.
    let of_others: Vec<(Owner, Kind)> = faults
        .iter()
        .filter(|fault| fault.owner != Owner::Project(id(SHOP)))
        .map(|fault| (fault.owner, fault.kind))
        .collect();
    let shared = |n| (Owner::Project(id(n)), Kind::WrongOwner);
    assert_eq!(of_others, [shared(NOTES), shared(DEPOT)]);
}

#[test]
fn nothing_is_found_in_the_clean_copy() {
    let (repo, _) = shop("clean");
    let given = [
        carried(Gift::Skill("release".into()), 1),
        carried(Gift::Server("tracker".into()), 40),
    ];
    assert_eq!(found(&repo, CLEAN, "", &given), []);
}

/// A file that was renamed names its new path, one that a build makes again stands, and what the
/// history never held is unknown.
#[test]
fn the_history_tells_what_was_renamed_and_what_never_was() {
    let (repo, _) = shop("renamed");
    repo.git(&["mv", "src/cart.rs", "src/basket.rs"]);
    let commit = repo.commit("The cart is the basket");
    repo.write("src/old_cart.rs", "// made again, and not tracked\n");
    let text = "Read `src/cart.rs`, `cart.rs`, `src/old_cart.rs` and `src/never.rs`.\n";
    let read = found(&repo, text, "", &[]);
    let evidence: Vec<Evidence> = read.into_iter().map(|fault| fault.evidence).collect();
    let renamed = |path: &str| {
        Evidence::Gone(Gone {
            reference: Reference::Path(path.into()),
            commit: commit.clone(),
            renamed: Some(Renamed {
                from: "src/cart.rs".into(),
                to: "src/basket.rs".into(),
            }),
        })
    };
    assert_eq!(evidence, [renamed("cart.rs"), renamed("src/cart.rs")]);
}

/// A file that was renamed and changed in one commit is known by the lines that it kept.
#[test]
fn a_file_that_changed_as_it_was_renamed_names_its_new_path() {
    let repo = Repo::new("changed");
    repo.write("src/cart.rs", "one\ntwo\nthree\n");
    repo.commit("One");
    std::fs::remove_file(repo.root().join("src/cart.rs")).expect("the file goes");
    repo.write("src/basket.rs", "one\ntwo\nfour\n");
    repo.write("src/other.rs", "five\n");
    let commit = repo.commit("Two");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    let renamed = Some(Renamed {
        from: "src/cart.rs".into(),
        to: "src/basket.rs".into(),
    });
    assert_eq!(
        tracked.path("", "cart.rs"),
        Stands::Gone { commit, renamed }
    );
}

/// What one commit makes of the files of a folder: for each that it took away, the path that it has now.
fn renames(word: &str, was: &[(&str, &str)], is: &[(&str, &str)]) -> Vec<Option<String>> {
    let all: Vec<&str> = was.iter().map(|(path, _)| *path).collect();
    renames_of(&all, word, was, is)
}

/// The same for some of them alone.
fn renames_of(
    asked: &[&str],
    word: &str,
    was: &[(&str, &str)],
    is: &[(&str, &str)],
) -> Vec<Option<String>> {
    let repo = Repo::new(word);
    let text = |lines: &str| -> String { lines.chars().flat_map(|sign| [sign, '\n']).collect() };
    for (path, lines) in was {
        repo.write(path, &text(lines));
    }
    repo.commit("One");
    for (path, _) in was {
        std::fs::remove_file(repo.root().join(path)).expect("the file goes");
    }
    for (path, lines) in is {
        repo.write(path, &text(lines));
    }
    repo.commit("Two");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    let of = |path: &&str| match tracked.path("", path) {
        Stands::Gone { renamed, .. } => renamed.map(|one| one.to),
        other => panic!("{path}: {other:?}"),
    };
    asked.iter().map(of).collect()
}

fn borrowed(all: &[(String, String)]) -> Vec<(&str, &str)> {
    all.iter().map(|(path, text)| (&**path, &**text)).collect()
}

/// Git gives a file that came to the one that it is most like, and to no other. Each sign of a text here
/// is a line of the file.
#[test]
fn a_file_was_renamed_only_where_each_of_the_two_is_the_most_like_the_other() {
    let to = |path: &str| Some(path.to_owned());
    // The first is half like the file that is the second under its new name.
    let went = [("docs/a.md", "abcdefxy"), ("docs/b.md", "abcdefgh")];
    let found = renames("rival", &went, &[("docs/n.md", "abcdefgz")]);
    assert_eq!(found, [None, to("docs/n.md")]);
    // Of two that came the second is the more like it, and of two that are as much so neither is told.
    let one = [("a.md", "abcdefgh")];
    let found = renames("two", &one, &[("m.md", "abcdexyz"), ("n.md", "abcdefgz")]);
    assert_eq!(found, [to("n.md")]);
    let found = renames("tied", &one, &[("m.md", "abcdefgy"), ("n.md", "abcdefgz")]);
    assert_eq!(found, [None]);
    // Git may take the one of the same name first.
    let one = [("src/a.md", "abcdefgh")];
    let found = renames(
        "name",
        &one,
        &[("lib/a.md", "abcdexyz"), ("lib/n.md", "abcdefgz")],
    );
    assert_eq!(found, [None]);
    let found = renames("half", &one, &[("lib/a.md", "abcwxyzv")]);
    assert_eq!(found, [None], "less than half of it");
}

/// A commit that moves a folder: what moved as it was is paired by its bytes, and only the rest is
/// looked through. Where that is too much, nothing is told.
#[test]
fn a_folder_that_moves_gives_each_of_its_files_the_right_path() {
    let letters = "abcdefgh";
    let file = |folder: &str, n: usize| format!("{folder}/f{n:02}.rs");
    let text = |n: usize, is: bool| {
        let n = char::from_u32(0x4e00 + n as u32).expect("a sign");
        format!("{letters}{n}{}", if is { "z" } else { "y" })
    };
    let move_all = |word: &str, count: usize, changed: usize| {
        let side = |folder: &str, is: bool| -> Vec<(String, String)> {
            let all = 0..count;
            all.map(|n| (file(folder, n), text(n, is && n >= count - changed)))
                .collect()
        };
        let (was, is) = (side("src", false), side("lib", true));
        // Three of them, since each question takes git some time.
        let asked = [&*was[0].0, &*was[1].0, &*was[count - 1].0];
        renames_of(&asked, word, &borrowed(&was), &borrowed(&is))
    };
    let found = move_all("moved-folder", 71, 1);
    assert_eq!(found, [0, 1, 70].map(|n| Some(file("lib", n))));
    let found = move_all("moved-and-changed", 65, 65);
    assert_eq!(found, [None, None, None]);
}

/// The commit that took a word away is the one after which no file held it. One that moved it to
/// another file, and a merge, took nothing.
#[test]
fn a_word_is_gone_since_it_left_the_last_file_that_held_it() {
    let repo = Repo::new("moved");
    repo.write("src/cart.rs", "fn load_all() {}\nfn other() {}\n");
    repo.commit("One");
    repo.write("src/cart.rs", "fn other() {}\n");
    repo.write("src/list.rs", "fn load_all() {}\n");
    repo.commit("Two");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("src/list.rs", "fn load() {}\n");
    let commit = repo.commit("Three");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("notes.txt", "a note\n");
    repo.write("AGENTS.md", "- Call `load_all()`.\n");
    repo.commit("Four");
    repo.git(&["merge", "-q", "--no-edit", "side"]);
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    assert_eq!(
        tracked.word("load_all"),
        Stands::Gone {
            commit,
            renamed: None
        }
    );
    assert_eq!(tracked.word("other"), Stands::Here);
    assert_eq!(tracked.word("never_was"), Stands::Unknown);
}

/// A chain of renames is followed to its end, and only where it is told for sure.
#[test]
fn a_file_is_followed_over_all_of_its_renames() {
    let repo = Repo::new("chain");
    repo.write("a.rs", "one\ntwo\n");
    repo.write("twin/one.rs", "three\n");
    repo.write("twin/two.rs", "three\n");
    repo.commit("One");
    repo.git(&["mv", "a.rs", "b.rs"]);
    repo.git(&["mv", "twin/one.rs", "twin/three.rs"]);
    repo.git(&["mv", "twin/two.rs", "twin/four.rs"]);
    let first = repo.commit("Two");
    repo.write("notes.txt", "a note\n");
    repo.commit("Three");
    repo.git(&["mv", "b.rs", "c.rs"]);
    repo.commit("Four");
    let of = |tracked: &Tracked, path: &str| match tracked.path("", path) {
        Stands::Gone { commit, renamed } => (commit, renamed.map(|one| one.to)),
        other => panic!("{path}: {other:?}"),
    };
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    assert_eq!(of(&tracked, "a.rs"), (first.clone(), Some("c.rs".into())));
    assert_eq!(
        of(&tracked, "twin/one.rs"),
        (first.clone(), None),
        "of two alike"
    );
    std::fs::remove_file(repo.root().join("c.rs")).expect("the file goes");
    repo.commit("Five");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    assert_eq!(
        of(&tracked, "a.rs"),
        (first, None),
        "the chain ends in nothing"
    );
}

/// What stands now at a path in between is another file.
#[test]
fn a_chain_goes_on_where_another_file_took_a_name_of_it() {
    let repo = Repo::new("chain-again");
    repo.write("a.rs", "one\ntwo\n");
    repo.write("d.rs", "five\nsix\n");
    repo.commit("One");
    repo.git(&["mv", "a.rs", "b.rs"]);
    repo.git(&["mv", "d.rs", "e.rs"]);
    let first = repo.commit("Two");
    repo.git(&["mv", "b.rs", "c.rs"]);
    repo.git(&["rm", "-q", "e.rs"]);
    repo.commit("Three");
    repo.write("b.rs", "three\nfour\n");
    repo.write("e.rs", "seven\neight\n");
    repo.commit("Four");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    for (path, to) in [("a.rs", Some("c.rs")), ("d.rs", None)] {
        let renamed = to.map(|to| Renamed {
            from: path.into(),
            to: to.into(),
        });
        let gone = Stands::Gone {
            commit: first.clone(),
            renamed,
        };
        assert_eq!(tracked.path("", path), gone);
    }
}

/// What an ignore rule names or another repository holds may stand on the disk of whoever reads of it,
/// and a command that the history never listed belongs to something else.
#[test]
fn what_may_lie_elsewhere_is_unknown() {
    let repo = Repo::new("elsewhere");
    repo.write("config/shop.env", "KEY=1\n");
    repo.write("vendor/lib/x.rs", "fn x() {}\n");
    repo.write("src/old.rs", "fn old() {}\n");
    repo.write("justfile", "test:\n    cargo test\n\nfmt:\n    cargo fmt\n");
    repo.commit("One");
    for path in ["config/shop.env", "vendor/lib/x.rs", "src/old.rs"] {
        std::fs::remove_file(repo.root().join(path)).expect("the file goes");
    }
    repo.write(".gitignore", "*.env\n");
    repo.write("justfile", "test:\n    cargo test\n");
    // Git takes a folder for another repository where it tracks no file below it.
    repo.git(&["rm", "-q", "--cached", "vendor/lib/x.rs"]);
    repo.git(&["init", "-q", "-b", "main", "vendor/lib"]);
    repo.write("vendor/lib/y.rs", "fn y() {}\n");
    repo.git(&["-C", "vendor/lib", "add", "-A"]);
    repo.git(&["-C", "vendor/lib", "commit", "-q", "-m", "Y"]);
    let commit = repo.commit("Two");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    for path in ["config/shop.env", "shop.env", "vendor/lib/x.rs"] {
        assert_eq!(tracked.path("", path), Stands::Unknown, "{path}");
    }
    let gone = Stands::Gone {
        commit,
        renamed: None,
    };
    assert_eq!(tracked.path("", "src/old.rs"), gone);
    assert_eq!(tracked.command(Runner::Just, "fmt"), gone);
    assert_eq!(tracked.command(Runner::Just, "test"), Stands::Here);
    assert_eq!(tracked.command(Runner::Just, "seed"), Stands::Unknown);
    assert_eq!(tracked.command(Runner::Npm, "fmt"), Stands::Unknown);
    // Of two files of a runner nobody can tell which one a sentence means.
    repo.write("web/justfile", "test:\n    cargo test\n");
    repo.commit("Three");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    for name in ["fmt", "test"] {
        assert_eq!(tracked.command(Runner::Just, name), Stands::Unknown);
    }
}

/// Git would take the repository above for that of the folder, and the folder for its working copy.
#[test]
fn a_folder_whose_git_is_none_is_no_repository_of_the_one_above() {
    let (repo, _) = shop("half");
    std::fs::create_dir_all(repo.root().join("sub/.git")).expect("a folder");
    let git = Git::new(repo.root().join("sub"));
    assert!(Tracked::new(&git).is_err());
}
