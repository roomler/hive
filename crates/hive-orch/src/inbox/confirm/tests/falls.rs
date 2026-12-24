//! The folders that the next confirmation takes from a project, and the project to which each falls.

use std::cell::Cell;
use std::path::Path;

use super::super::falls::{Falls, falls};
use super::world::{Daemon, DotGit, Files, World, says};
use super::*;

/// One that answers every call that reads, everywhere or in one project.
const EVERYWHERE: &str = "[[rule]]\nname = \"reads\"\nyes = { classes = [\"read\"] }\n";
const IN_SHOP: &str =
    "[[rule]]\nname = \"reads\"\nprojects = [\"shop\"]\nyes = { classes = [\"read\"] }\n";

/// The folders that the next confirmation takes from the projects of `confirmed`, where the files are
/// `files` now.
pub(super) fn fallen(confirmed: &List, files: &Files) -> Vec<Falls> {
    let once = || Daemon::confirmed(files).look(files);
    let found = |path: &Path| files.world.found(path);
    falls(
        confirmed,
        &files.list,
        &once,
        &|path| files.at_once_made(path),
        &found,
    )
}

/// Each folder that falls, with the path of the project that it leaves and of the one to which it falls.
fn told(files: &Files, before: &World) -> Vec<(String, String, Option<String>)> {
    let confirmed = Files::of(before.clone()).list;
    let told = fallen(&confirmed, files).into_iter();
    told.map(|one| (one.folder, one.from.path, one.to.map(|to| to.path)))
        .collect()
}

/// The project `clients` in `w`, and `shop` in a folder of it, with a git repository of its own and a
/// worktree beside it.
fn nested(rules: &str) -> World {
    let mut world = World::of(rules);
    world.holds("w", &says(1, "clients"));
    world.holds("w/shop", &says(2, "shop"));
    world.git("w/shop", Some(DotGit::Whole));
    world.worktree("w/shop", "w/shop-next");
    world.holds("w/shop-next", &says(2, "shop"));
    world
}

/// What somebody does to the files, and the folders that fall by it.
type Case<'a> = (
    &'a str,
    &'a dyn Fn(&mut World),
    &'a [(&'a str, &'a str, Option<&'a str>)],
);

#[test]
fn a_folder_falls_to_the_project_whose_rules_answer_there_after_the_next_confirmation() {
    let cases: [Case<'_>; 15] = [
        ("nothing", &|_| {}, &[]),
        (
            "another rule",
            &|world| {
                world.own(&format!(
                    "{EVERYWHERE}[[rule]]\nname = \"never\"\nask = {{}}\n"
                ))
            },
            &[],
        ),
        (
            "another name",
            &|world| {
                world.holds("w/shop", &says(2, "store"));
                world.holds("w/shop-next", &says(2, "store"));
            },
            &[],
        ),
        (
            // The list does not name a worktree that says what its checkout says, so none falls by itself.
            "the file of the worktree goes",
            &|world| world.holds_none("w/shop-next"),
            &[],
        ),
        (
            // The worktree still says the project, and the checkout says the one around it, so none answers there.
            "the file of the checkout goes",
            &|world| world.holds_none("w/shop"),
            &[("w/shop", "shop", None)],
        ),
        (
            "the worktree says the project around it",
            &|world| world.holds("w/shop-next", &says(1, "clients")),
            &[],
        ),
        (
            "both files go",
            &|world| {
                world.holds_none("w/shop");
                world.holds_none("w/shop-next");
            },
            &[("w/shop", "shop", Some("clients"))],
        ),
        (
            "both say another project",
            &|world| {
                world.holds("w/shop", &says(3, "lab"));
                world.holds("w/shop-next", &says(3, "lab"));
            },
            &[("w/shop", "shop", Some("lab"))],
        ),
        (
            "both folders go",
            &|world| {
                world.rm("w/shop");
                world.rm("w/shop-next");
            },
            &[("w/shop", "shop", Some("clients"))],
        ),
        (
            "the folder around them goes as well",
            &|world| {
                world.rm("w");
                world.rm("w/shop-next");
            },
            &[("w", "clients", None), ("w/shop", "shop", None)],
        ),
        (
            "every file goes",
            &|world| {
                world.holds_none("w");
                world.holds_none("w/shop");
                world.holds_none("w/shop-next");
            },
            &[("w", "clients", None), ("w/shop", "shop", None)],
        ),
        (
            "no rule answers any more",
            &|world| world.own("[[rule]]\nname = \"never\"\nask = {}\n"),
            &[],
        ),
        (
            // Then no rule holds in any project, so the list names none.
            "the rule holds in the project alone that goes",
            &|world| {
                world.own(IN_SHOP);
                world.holds_none("w/shop");
                world.holds_none("w/shop-next");
            },
            &[("w", "clients", None), ("w/shop", "shop", None)],
        ),
        (
            "it goes, and only one that asks holds around it",
            &|world| {
                world.own(&format!(
                    "[[rule]]\nname = \"never\"\nask = {{}}\n{IN_SHOP}"
                ));
                world.holds_none("w/shop");
                world.holds_none("w/shop-next");
            },
            &[("w/shop", "shop", None)],
        ),
        (
            "the rule holds in one project alone, which is not that one",
            &|world| {
                world.own(IN_SHOP);
                world.holds_none("w");
            },
            &[("w", "clients", None)],
        ),
    ];
    for (name, does, falls) in cases {
        let before = nested(EVERYWHERE);
        let mut world = before.clone();
        does(&mut world);
        let falls: Vec<_> = (falls.iter())
            .map(|(folder, from, to)| {
                let to = to.map(str::to_owned);
                ((*folder).to_owned(), (*from).to_owned(), to)
            })
            .collect();
        assert_eq!(told(&Files::of(world), &before), falls, "{name}");
    }
}

/// The file of the project around a folder may name that one as well. Once it does not, the folder is one of
/// the project all the same, and no place of its own any more, so it is told with the project that it leaves.
/// A folder of another node is that node's to tell.
#[test]
fn a_folder_that_stays_one_of_its_project_is_told_with_it_and_one_of_another_node_is_not() {
    let mut before = World::of(EVERYWHERE);
    before.mkdir("w/shop");
    let named = "[[workspace]]\npath = \"w/shop\"\n";
    let elsewhere = "[[workspace]]\nnode = \"books\"\npath = \"/srv/shop\"\n";
    before.holds("w", &format!("{}{named}{elsewhere}", says(1, "clients")));
    let list = Files::of(before.clone()).list;
    assert_eq!(list.projects[0].folders.len(), 3, "the premise");
    let mut world = before.clone();
    world.holds("w", &says(1, "clients"));
    let falls = |folder: &str, from: &str, to: &str| {
        (folder.to_owned(), from.to_owned(), Some(to.to_owned()))
    };
    let stays = falls("w/shop", "clients", "clients");
    assert_eq!(told(&Files::of(world), &before), [stays]);

    // A worktree that said another project than its checkout was named by itself. Once both say the same it is not.
    let world = nested(EVERYWHERE);
    let mut before = world.clone();
    before.holds("w/shop", &says(1, "clients"));
    let falls = [
        falls("w/shop", "clients", "shop"),
        falls("w/shop-next", "shop", "shop"),
    ];
    assert_eq!(told(&Files::of(world), &before), falls);
}

/// The rules after the next confirmation are made only where a folder falls.
#[test]
fn the_rules_of_the_next_confirmation_are_made_where_a_folder_falls_and_once() {
    let before = Files::of(nested(EVERYWHERE));
    for (goes, makes) in [(false, 0), (true, 1)] {
        let mut world = nested(EVERYWHERE);
        if goes {
            world.holds_none("w/shop");
            world.holds_none("w/shop-next");
        }
        let files = Files::of(world);
        let made = Cell::new(0);
        let once = || {
            made.set(made.get() + 1);
            Daemon::confirmed(&files).look(&files)
        };
        let found = |path: &Path| files.world.found(path);
        let falls = falls(
            &before.list,
            &files.list,
            &once,
            &|path| files.at_once_made(path),
            &found,
        );
        assert_eq!((falls.len(), made.get()), (makes, makes));
    }
}
