//! Drawn project files and rules, and what is written into them after the person confirmed the list:
//! no edit makes a rule answer where it did not, or sooner.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use hive_core::strategy::config;
use hive_registry::kinds::inbox::{self, Claim};
use proptest::prelude::*;
use proptest::sample::select;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;

use super::super::place;
use super::falls::fallen;
use super::world::{Answers, Daemon, DotGit, Files, World, answers, says};
use super::*;
use crate::inbox::rules::decide;

/// How many worlds the test draws, each with one edit or two.
const WORLDS: usize = 1_500;

/// The folders of a world, each with the checkout in which it lies. The first and the ones below it
/// lie in one git repository, with two worktrees of it.
const FOLDERS: [(&str, &str); 7] = [
    ("w/a", "w/a"),
    ("w/b", "w/b"),
    ("w/c", "w/c"),
    ("w/a/in", "w/a"),
    ("w/t", "w/t"),
    ("w/t/in", "w/t"),
    ("w/u", "w/u"),
];

/// The folder in each of them in which a session works.
const SESSION: &str = "src";

/// The checkouts of the repository of the first folder.
const TOGETHER: [&str; 3] = ["w/a", "w/t", "w/u"];

/// What stands at a folder.
#[derive(Clone, PartialEq, Debug)]
enum Stands {
    /// No folder.
    Gone,
    /// A folder without a project file.
    Bare,
    /// One whose project file does not load.
    Broken,
    /// One whose project file says this.
    Declares {
        id: u8,
        name: u8,
        parent: Option<&'static str>,
        workspace: Option<usize>,
    },
}

/// The rules that ask, of a project's file.
type AsksOf = Vec<&'static str>;

/// The files of a world.
#[derive(Clone, PartialEq, Debug)]
struct Drawn {
    /// The rules of the installation's own file, each with the projects that it names.
    own: Vec<(&'static str, &'static str)>,
    /// The rules of a project that the home keeps, which has no folder.
    top: AsksOf,
    folders: Vec<(Stands, AsksOf)>,
}

/// What somebody writes, or takes away.
#[derive(Clone, Debug)]
enum Edit {
    Folder(usize, Stands),
    /// The project file of one folder in another.
    Copied(usize, usize),
    Asks(usize, AsksOf),
    Top(AsksOf),
    Own(Vec<(&'static str, &'static str)>),
    /// One rule of the installation's own file goes.
    Lost(usize),
}

const ASKS: &[&str] = &[
    "ask = {}",
    "ask = { patterns = [\"git push*\"] }",
    "ask = { consequences = [\"publishes\"] }",
    "ask = { classes = [\"read\"] }",
];

const ANSWERS: &[&str] = &[
    "yes = { classes = [\"execute\"], patterns = [\"cargo test*\"] }",
    "yes = { classes = [\"execute\"], patterns = [\"cargo test*\", \"git push*\"], also = [\"publishes\"] }",
    "yes = { classes = [\"read\"] }",
    "recommended = { kinds = [\"question\"], after = \"30m\" }",
    "recommended = { kinds = [\"question\", \"limit\"], after = \"1h\" }",
];

const NAMED: &[&str] = &[
    "",
    "",
    "projects = [\"top\"]\n",
    "projects = [\"n1\"]\n",
    "projects = [\"top/n1\", \"n2\"]\n",
    "projects = [\"nowhere\", \"top\"]\n",
];

fn declares(id: u8) -> impl Strategy<Value = Stands> {
    let another = || 1_u8..5;
    (
        prop_oneof![8 => Just(id), 1 => another()],
        prop_oneof![8 => Just(None), 1 => another().prop_map(Some)],
        select(vec![
            None,
            None,
            Some("top"),
            Some("n1"),
            Some("top/n1"),
            Some("n2"),
        ]),
        prop_oneof![8 => Just(None), 1 => (0..FOLDERS.len()).prop_map(Some)],
    )
        .prop_map(|(id, name, parent, workspace)| Stands::Declares {
            id,
            name: name.unwrap_or(id),
            parent,
            workspace,
        })
}

/// The project that the folder `n` declares in most worlds: a worktree the one of its checkout.
fn usual(n: usize) -> u8 {
    [1, 2, 3, 4, 1, 4, 1][n]
}

fn stands(n: usize) -> impl Strategy<Value = Stands> {
    prop_oneof![8 => declares(usual(n)), 1 => Just(Stands::Bare)]
}

fn asks_of() -> impl Strategy<Value = AsksOf> {
    prop_oneof![
        2 => Just(Vec::new()),
        1 => proptest::collection::vec(select(ASKS), 1..3),
    ]
}

fn own() -> impl Strategy<Value = Vec<(&'static str, &'static str)>> {
    let form = prop_oneof![1 => select(ASKS), 3 => select(ANSWERS)];
    proptest::collection::vec((select(NAMED), form), 1..5)
}

fn world() -> impl Strategy<Value = Drawn> {
    let folders: Vec<_> = (0..FOLDERS.len()).map(|n| (stands(n), asks_of())).collect();
    // The worktrees hold what their checkout does, in most worlds.
    let copied = proptest::collection::vec(prop_oneof![3 => Just(true), 1 => Just(false)], 3);
    (own(), asks_of(), folders, copied).prop_map(|(own, top, mut folders, copied)| {
        for ((from, to), copied) in [(0, 4), (3, 5), (0, 6)].into_iter().zip(copied) {
            if copied {
                folders[to] = folders[from].clone();
            }
        }
        Drawn { own, top, folders }
    })
}

fn edit() -> impl Strategy<Value = Edit> {
    let at = || 0..FOLDERS.len();
    prop_oneof![
        4 => at().prop_flat_map(|n| (Just(n), prop_oneof![
            4 => declares(usual(n)),
            1 => Just(Stands::Gone),
            1 => Just(Stands::Bare),
            1 => Just(Stands::Broken),
        ])).prop_map(|(n, stands)| Edit::Folder(n, stands)),
        2 => (at(), at()).prop_map(|(from, to)| Edit::Copied(from, to)),
        1 => (at(), asks_of()).prop_map(|(n, asks)| Edit::Asks(n, asks)),
        1 => asks_of().prop_map(Edit::Top),
        1 => own().prop_map(Edit::Own),
        2 => (0_usize..4).prop_map(Edit::Lost),
    ]
}

impl Drawn {
    fn after(&self, edit: &Edit) -> Self {
        let mut new = self.clone();
        match edit.clone() {
            Edit::Folder(n, stands) => new.folders[n].0 = stands,
            Edit::Copied(from, to) => new.folders[to].0 = self.folders[from].0.clone(),
            Edit::Asks(n, asks) => new.folders[n].1 = asks,
            Edit::Top(asks) => new.top = asks,
            Edit::Own(own) => new.own = own,
            Edit::Lost(n) if n < new.own.len() => {
                new.own.remove(n);
            }
            Edit::Lost(_) => {}
        }
        new
    }

    /// The projects whose files stand in the folder `path` or name it.
    fn projects_of(&self, path: &Path) -> BTreeSet<u8> {
        let of = |(n, (stands, _)): (usize, &(Stands, AsksOf))| match stands {
            Stands::Declares { id, workspace, .. } => {
                let mut given = [Some(n), *workspace].into_iter().flatten();
                let gives = given.any(|n| Path::new(FOLDERS[n].0) == path);
                gives.then_some(*id)
            }
            Stands::Gone | Stands::Bare | Stands::Broken => None,
        };
        self.folders.iter().enumerate().filter_map(of).collect()
    }

    /// What stands on the node.
    fn on_disk(&self) -> World {
        let asks = |rules: &AsksOf| {
            let each = rules.iter().enumerate();
            each.fold(String::new(), |mut text, (n, form)| {
                let _ = write!(text, "[[rule]]\nname = \"a{n}\"\n{form}\n");
                text
            })
        };
        let mut own = String::new();
        for (n, (named, form)) in self.own.iter().enumerate() {
            let _ = write!(own, "[[rule]]\nname = \"h{n}\"\n{named}{form}\n");
        }
        let mut world = World::of(&own);
        world.keeps(9, "top", &asks(&self.top));
        world.mkdir(TOGETHER[0]);
        world.git(TOGETHER[0], Some(DotGit::Whole));
        for worktree in &TOGETHER[1..] {
            world.worktree(TOGETHER[0], worktree);
        }
        for ((folder, _), (stands, rules)) in FOLDERS.iter().zip(&self.folders) {
            match stands {
                Stands::Gone => {
                    world.rm(folder);
                    continue;
                }
                Stands::Bare => world.mkdir(folder),
                Stands::Broken => world.holds(folder, "id = "),
                Stands::Declares {
                    id,
                    name,
                    parent,
                    workspace,
                } => {
                    let path = match parent {
                        Some(parent) => format!("{parent}/n{name}"),
                        None => format!("n{name}"),
                    };
                    let mut text = says(*id, &path);
                    if let Some(other) = workspace {
                        let _ = writeln!(text, "[[workspace]]\npath = \"{}\"", FOLDERS[*other].0);
                    }
                    world.holds(folder, &text);
                }
            }
            world.rules(folder, &asks(rules));
            world.mkdir(&format!("{folder}/{SESSION}"));
        }
        world
    }
}

/// Whether each answer of `now` was given `before`, and no later.
fn within_what_was(now: &Answers, before: &Answers) -> bool {
    let mut pairs = now.iter().zip(before);
    pairs.all(|(now, before)| now.is_none_or(|now| before.is_some_and(|before| before <= now)))
}

/// What falls with the next confirmation is what the rules answer after it: each folder of `confirmed` in
/// which another project answers then than the one that was confirmed for it, with that one, and no
/// folder that this one still gives. One that is gone counts as if it stood there again. It gives how many
/// fall to a project, and to none.
fn falls_as_it_is_answered(confirmed: &List, files: &Files, world: &Drawn) -> (usize, usize) {
    let falls = fallen(confirmed, files);
    let rules = Daemon::confirmed(files).look(files);
    let mut to_none = 0;
    for project in &confirmed.projects {
        for folder in &project.folders {
            let path = Path::new(&folder.folder);
            let run = files.run(path);
            let answers = |run: ProjectId| {
                let said = files.answers_at(&rules, &|| files.at_once_made(path), run);
                said.iter().any(Option::is_some)
            };
            let next = run.filter(|run| answers(*run));
            let falls = (falls.iter())
                .find(|one| one.folder == folder.folder && one.from == project.at)
                .map(|one| one.to.as_ref().map(|to| to.project));
            let gives = files.list.project(project.at.project).is_some_and(|one| {
                let mut folders = one.folders.iter();
                folders.any(|one| one.folder == folder.folder)
            });
            // One that asks may stand before each rule that answers there, so that the few asks get none.
            let holds = match (falls, next) {
                (None, None) => true,
                (None, Some(next)) => next == project.at.project,
                (Some(to), Some(next)) => to == Some(next) && next != project.at.project,
                (Some(to), None) => to.is_none_or(|to| Some(to) == run),
            };
            assert!(
                holds && !(gives && falls.is_some()),
                "{:?} of {:?} falls to {falls:?}, and {next:?} answers there\n{world:#?}",
                folder.folder,
                project.at
            );
            assert!(
                gives
                    || falls.is_some()
                    || next == Some(project.at.project)
                    || run == Some(project.at.project),
                "{:?} of {:?} is told",
                folder.folder,
                project.at
            );
            to_none += usize::from(falls == Some(None));
        }
    }
    (falls.len() - to_none, to_none)
}

/// The folders of the sessions, one in each folder of a world, with its place in the checkout.
fn sessions() -> impl Iterator<Item = (usize, PathBuf, PathBuf)> {
    FOLDERS.iter().enumerate().map(|(n, (folder, checkout))| {
        let folder = Path::new(folder).join(SESSION);
        let place = folder.strip_prefix(checkout).expect("a place").to_owned();
        (n, folder, place)
    })
}

/// Those of the sessions of whose answers the ones of the session `n` may be, where the nearest folder
/// that declares its project is `declares`: its own at the confirmation where the person confirmed
/// that folder, and else those at the same place in another checkout.
fn may_answer_as(list: &List, n: usize, declares: &Path) -> Vec<usize> {
    let mut folders = list.projects.iter().flat_map(|one| &one.folders);
    if folders.any(|one| Path::new(&one.folder) == declares) {
        return vec![n];
    }
    let own = sessions().nth(n).expect("a session");
    let together = |n: usize| TOGETHER.contains(&FOLDERS[n].1);
    sessions()
        .filter(|(other, _, place)| {
            *other != n && together(n) && together(*other) && *place == own.2
        })
        .map(|(other, _, _)| other)
        .collect()
}

#[test]
fn no_edit_of_a_file_makes_a_rule_answer_where_it_did_not_or_sooner() {
    let drawn = (world(), proptest::collection::vec(edit(), 1..3));
    let mut runner = TestRunner::new(config());
    // The worlds that a person could confirm, the sessions that a rule answers after an edit, in a
    // confirmed folder and in a worktree that stands with one, and those that it does no more.
    let (mut worlds, mut own, mut beside, mut lost) = (0, 0, 0, 0);
    // The lists made where the files of two projects give one folder, and where the tree leaves a
    // project out.
    let (mut shared, mut left_out) = (0, 0);
    // The folders that fall to another project, and to none.
    let (mut falls, mut to_none) = (0, 0);
    let mut tell = |confirmed: &List, files: &Files, world: &Drawn| {
        if files.unread().is_empty() {
            let (to_one, none) = falls_as_it_is_answered(confirmed, files, world);
            falls += to_one;
            to_none += none;
        }
    };
    let mut look = |world: &Drawn| {
        let files = Files::of(world.on_disk());
        assert!(
            form::reads(&files.list),
            "the list spells no form that the API reads, so nobody could confirm it\n{:#?}\n{world:#?}",
            files.list
        );
        let of_two = |(folder, _): &(&str, &str)| world.projects_of(Path::new(folder)).len() > 1;
        let in_the_tree = |claim: &Claim| {
            let mut tree = files.projects.iter();
            tree.any(|at| at.project == claim.project)
        };
        shared += usize::from(FOLDERS.iter().any(of_two));
        left_out += usize::from(!files.claims.iter().all(in_the_tree));
        files
    };
    for _ in 0..WORLDS {
        let (world, edits) = drawn.new_tree(&mut runner).expect("a world").current();
        let mut files = look(&world);
        if !files.unread().is_empty() {
            continue;
        }
        worlds += 1;
        let mut daemon = Daemon::confirmed(&files);
        let started = sessions().map(|(_, folder, _)| files.run(&folder));
        let mut runs: Vec<Vec<ProjectId>> = started.map(|run| run.into_iter().collect()).collect();
        // What the person confirmed is what the rules answer in what they were shown while nothing stops
        // them.
        files.as_shown();
        let whole = Declared {
            list: &files.list,
            projects: &files.projects,
            // The person was shown each folder with the project of the list, whoever else names it.
            given: &Given::default(),
            reads: true,
            stopped: &BTreeMap::new(),
            moved: &BTreeSet::new(),
            asked: &[],
        };
        let rules = compare(&daemon.confirmed, &BTreeMap::new(), whole).in_force;
        let mut before: Vec<Answers> = Vec::new();
        for (_, folder, _) in sessions() {
            let run = files.run(&folder);
            let place = run.zip(files.at(&folder)).and_then(|(run, at)| {
                let found = |path: &Path| files.world.found(path);
                let none = BTreeMap::new();
                place::of(
                    &files.list,
                    &none,
                    (&files.projects, &Given::default()),
                    (run, &at),
                    &found,
                )
            });
            let said = place.map(|project| {
                let said = files.answers(&rules, &folder, project);
                let declared = inbox::in_force(&files.snapshot);
                let projects = daemon.upwards(project);
                let by_the_files = answers(&|case| {
                    let case = Case {
                        projects: &projects,
                        ..*case
                    };
                    decide(&case, &declared, case.raised_at)
                });
                assert_eq!(said, by_the_files, "{folder:?} in {world:?}");
                said
            });
            before.push(said.unwrap_or_else(|| vec![None; 4]));
        }
        // The file of a folder inside another project goes, first in the checkout and then in its worktree as
        // well, so that the project around it may take the folder.
        let mut without = world.clone();
        for inside in ["w/a/in", "w/t/in"] {
            let n = FOLDERS.iter().position(|(folder, _)| *folder == inside);
            without = without.after(&Edit::Folder(n.expect("the folder"), Stands::Bare));
            tell(&daemon.confirmed, &look(&without), &without);
        }
        let mut now = world.clone();
        for edit in &edits {
            now = now.after(edit);
            let files = look(&now);
            let rules = daemon.look(&files);
            tell(&daemon.confirmed, &files, &now);
            for (n, folder, _) in sessions() {
                runs[n].extend(files.run(&folder));
                let mut any = false;
                for run in &runs[n] {
                    let said = files.answers(&rules, &folder, *run);
                    if said.iter().all(Option::is_none) {
                        continue;
                    }
                    any = true;
                    let (declares, _) = files.declares(&folder).expect("a folder with a project");
                    assert!(
                        now.projects_of(declares).len() < 2,
                        "a rule answers in {declares:?}, which the files of two projects give\n{now:#?}"
                    );
                    let as_one = may_answer_as(&daemon.confirmed, n, declares);
                    assert!(
                        as_one
                            .iter()
                            .any(|one| within_what_was(&said, &before[*one])),
                        "a rule answers in {folder:?} what it did not, or sooner: {said:?}, and at the confirmation {:?}. Nobody confirmed that\n{world:#?}\n{edits:#?}",
                        as_one.iter().map(|one| &before[*one]).collect::<Vec<_>>()
                    );
                    *(if as_one == [n] { &mut own } else { &mut beside }) += 1;
                }
                lost += usize::from(!any && before[n].iter().any(Option::is_some));
            }
        }
    }
    println!(
        "DRAWN {worlds} worlds, {own} own, {beside} beside, {lost} lost, {shared} shared, {left_out} left out, {falls} fall, {to_none} to none"
    );
    let met = [worlds, own, beside, lost, shared, left_out, to_none];
    assert!(
        met.iter().all(|many| *many >= WORLDS / 10) && falls >= WORLDS / 50,
        "the worlds are too poor to show anything: {met:?}, {falls}"
    );
}
