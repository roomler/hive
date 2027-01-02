//! One project file that disagrees with the others (`hive_registry::kinds::project`, Files that
//! disagree): which file stands, where a run is filed, and what is still agreed.
//!
//! The drawn worlds hold projects that the home keeps, main checkouts, one of them inside of another at
//! times, worktrees beside and inside of their main checkout, and folders that the home lists for one
//! project or another and folders that it does not, each with files that agree or do not. What the
//! registry makes of a world is held against a model of the rule ([`Model`]), which reads the world as
//! it was drawn and none of the code. Everything lies in memory: the forms in which git writes the path
//! of a worktree on each system are held in `crates/hive-registry/src/file/git.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use hive_core::id::ProjectId;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Item, Memory, Root, Stamp, Standing};
use hive_registry::kind::Kinds;
use hive_registry::kinds::project::{ProjectKind, declarations, tree};
use hive_registry::problem::{Code, Severity};
use hive_registry::registry::{Registry, Snapshot, load};
use hive_registry::version::VERIFY_EVERY;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

/// Where the rule is stated.
const RULE: &str = "Files that disagree, in crates/hive-registry/src/kinds/project/mod.rs";

/// The home of every test.
const HOME: &str = "/home/hive";

/// The projects that the home keeps in every drawn world, by their numbers, which no other file gives.
const ALWAYS: [(u8, &str); 2] = [(8, "play"), (9, "all")];

/// The paths of the other projects of a drawn world. The third lies below the first.
const PATHS: [&str; 4] = ["all/one", "all/two", "all/one/in", "three"];

/// For which project the home lists the folder of a drawn file, where it keeps that project.
const LISTED: [Option<&str>; 8] = [
    None,
    None,
    None,
    None,
    Some("all"),
    Some("all"),
    Some("play"),
    Some("all/one"),
];

/// The id of a project, by its number.
fn id(number: u8) -> ProjectId {
    let text = format!("019af463-8f9b-7001-8203-04050607080{number}");
    text.parse().unwrap_or_else(|_| panic!("{text} is an id"))
}

/// The text of the file of a repository that gives the project `number` the path `path`.
fn says(number: u8, path: &str) -> String {
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let parent = match parent {
        "" => String::new(),
        parent => format!("parent = \"{parent}\"\n"),
    };
    format!("id = \"{}\"\nname = \"{name}\"\n{parent}", id(number))
}

fn write(files: &Memory, path: &str, text: &str) {
    files.write(Path::new(path), text.as_bytes());
}

/// Writes the project file of the checkout `folder`.
fn declare(files: &Memory, folder: &str, text: &str) {
    write(files, &format!("{folder}/.hive/project.toml"), text);
}

/// Writes the project file that the home keeps at `path`.
fn keep(files: &Memory, path: &str, text: &str) {
    write(files, &format!("{HOME}/projects/{path}/project.toml"), text);
}

/// Makes `folder` a worktree of `main`, as git writes it.
fn worktree(files: &Memory, folder: &str, main: &str) {
    let text = format!("gitdir: {main}/.git/worktrees/tree\n");
    write(files, &format!("{folder}/.git"), &text);
}

fn at(seconds: u64) -> Timestamp {
    let millis = 1_893_456_000_000 + i64::try_from(seconds).unwrap_or(0) * 1_000;
    Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("a time: {error:?}"))
}

/// A registry over the home and some checkouts, added in their order.
fn registry(files: &dyn Files, checkouts: &[&str]) -> Registry {
    let mut registry = Registry::new(Kinds::new().with(ProjectKind), Path::new(HOME));
    registry.load(files, at(0));
    for checkout in checkouts {
        registry.add_repository(Path::new(checkout), files);
    }
    registry
}

/// What a snapshot makes of its project files.
#[derive(Clone, PartialEq, Debug, Default)]
struct Made {
    /// Each project of the tree: its name, its parent and whether it is sealed.
    tree: BTreeMap<ProjectId, (String, Option<ProjectId>, bool)>,
    /// The projects about which no file says otherwise.
    agreed: BTreeSet<ProjectId>,
    /// Each folder that declares a project, on the node of the home.
    filed: BTreeSet<(String, ProjectId)>,
    /// The project under which a run in each folder is filed: that of the first that declares it.
    first: BTreeMap<String, ProjectId>,
    /// Each problem of the tree: the folder of its file, its code and its words.
    problems: BTreeSet<(String, String, String)>,
    /// The words of the warning at the file of each folder that has one.
    warned: BTreeMap<String, String>,
}

/// The folder of a project file that a problem or a message shows, with `/`: the checkout, or the
/// folder that the home keeps.
fn folder_of(file: &str) -> String {
    let file = file.replace('\\', "/");
    let file = file.strip_suffix("/project.toml").unwrap_or(&file);
    file.strip_suffix("/.hive").unwrap_or(file).to_owned()
}

fn made(snapshot: &Snapshot) -> Made {
    let of = tree(snapshot);
    let names = |project: &hive_core::spine::Project| {
        let of_it = (project.name.to_string(), project.parent, project.sealed);
        (project.id, of_it)
    };
    let problems = of.problems.iter().map(|problem| {
        let code = format!("{:?}", problem.code);
        let message = problem.message.replace('\\', "/");
        (folder_of(&problem.file), code, message)
    });
    let declared = declarations(snapshot);
    let here = declared.into_iter().filter(|one| one.node.is_none());
    let here: Vec<(String, ProjectId)> = here
        .map(|one| (one.folder.as_str().to_owned(), one.project))
        .collect();
    let warnings = snapshot.problems().iter();
    let warnings = warnings.filter(|one| one.severity == Severity::Warning);
    Made {
        tree: of.projects.iter().map(names).collect(),
        agreed: of.agreed().map(|project| project.id).collect(),
        // The last of equal keys is kept, so the first declaration has to come last.
        first: here.iter().rev().cloned().collect(),
        filed: here.into_iter().collect(),
        problems: problems.collect(),
        warned: warnings
            .map(|one| (folder_of(&one.file), one.message.replace('\\', "/")))
            .collect(),
    }
}

impl Made {
    /// The projects under which a folder is filed.
    fn of(&self, folder: &str) -> Vec<ProjectId> {
        let of_it = self.filed.iter().filter(|(one, _)| one == folder);
        of_it.map(|(_, project)| *project).collect()
    }

    /// The problems at the file of a folder: the code and the words.
    fn said(&self, folder: &str) -> Vec<(&str, &str)> {
        let of_it = self.problems.iter().filter(|(one, ..)| one == folder);
        of_it
            .map(|(_, code, words)| (code.as_str(), words.as_str()))
            .collect()
    }
}

/// A project file of a drawn world.
#[derive(Clone, PartialEq, Debug)]
struct File {
    /// Its folder: the checkout, or the folder that the home keeps.
    folder: String,
    /// The main checkout of the worktree in which it lies, or in which it lies itself. `None` for a file
    /// of the home.
    main: Option<usize>,
    /// Whether it lies in a worktree.
    in_worktree: bool,
    /// The path of the project for which the home lists the folder, where it keeps that project.
    listed: Option<&'static str>,
    /// Whether the file names its own folder as a checkout.
    names_itself: bool,
    project: u8,
    path: &'static str,
    sealed: bool,
}

impl File {
    fn kept(&self) -> bool {
        self.main.is_none()
    }

    /// Whether the two cannot both be right.
    fn clashes(&self, other: &Self) -> bool {
        (self.project == other.project) != (self.path == other.path)
    }
}

/// A drawn world: its files, each folder once, and the files `.git` of its worktrees.
#[derive(Clone, Debug, Default)]
struct World {
    files: Vec<File>,
    /// The text of each file `.git`, by the folder of the worktree.
    git: BTreeMap<String, String>,
    /// The folders of the main checkouts.
    mains: Vec<String>,
}

impl World {
    /// The files as the registry reads them.
    fn memory(&self) -> Memory {
        let memory = Memory::new();
        for main in &self.mains {
            write(
                &memory,
                &format!("{main}/.git/HEAD"),
                "ref: refs/heads/main\n",
            );
        }
        for (folder, text) in &self.git {
            write(&memory, &format!("{folder}/.git"), text);
        }
        for file in &self.files {
            let sealed = if file.sealed { "sealed = true\n" } else { "" };
            let named = |file: &File, node: &str| {
                format!("[[workspace]]\n{node}path = \"{}\"\n", file.folder)
            };
            if file.kept() {
                let mut text = format!("id = \"{}\"\n{sealed}", id(file.project));
                for other in self.files.iter().filter(|other| !other.kept()) {
                    if other.listed == Some(file.path) {
                        text += &named(other, "");
                    } else if file.path == "all" {
                        // A folder that is listed for another node is not listed here.
                        text += &named(other, "node = \"laptop\"\n");
                    }
                }
                write(&memory, &format!("{}/project.toml", file.folder), &text);
                continue;
            }
            let own = if file.names_itself {
                named(file, "")
            } else {
                String::new()
            };
            let text = format!("{}{sealed}{own}", says(file.project, file.path));
            declare(&memory, &file.folder, &text);
        }
        memory
    }

    /// The checkouts that hold a file.
    fn checkouts(&self) -> Vec<&str> {
        let of_repositories = self.files.iter().filter(|file| !file.kept());
        of_repositories.map(|file| file.folder.as_str()).collect()
    }

    /// What the registry makes of it, its checkouts loaded at once in the order given.
    fn made_of(&self, checkouts: &[&str]) -> Made {
        let mut roots = vec![Root::Home(PathBuf::from(HOME))];
        let checkouts = checkouts.iter().map(PathBuf::from);
        roots.extend(checkouts.map(Root::Repository));
        made(&load(
            &Kinds::new().with(ProjectKind),
            &roots,
            &self.memory(),
        ))
    }

    fn made(&self) -> Made {
        self.made_of(&self.checkouts())
    }
}

/// The rule, read of a world as it was drawn.
struct Model<'a> {
    world: &'a World,
    /// The path of each project that stands, before its parents are looked for.
    stands: BTreeMap<u8, &'static str>,
}

/// The one value of a set of one.
fn only<T: Copy + Ord>(values: impl IntoIterator<Item = T>) -> Option<T> {
    let values: BTreeSet<T> = values.into_iter().collect();
    let first = values.first().copied();
    first.filter(|_| values.len() == 1)
}

impl<'a> Model<'a> {
    fn new(world: &'a World) -> Self {
        let mut model = Self {
            world,
            stands: BTreeMap::new(),
        };
        // First each project by itself, and then the projects of each path.
        let by_itself: BTreeMap<u8, &'static str> = (0..10)
            .filter_map(|project| Some((project, model.path_of(project)?)))
            .collect();
        for (project, path) in &by_itself {
            let rivals = || by_itself.iter().filter(|(_, other)| *other == path);
            let has = |by: &dyn Fn(&File) -> bool| {
                let files = |project: u8| model.open(project).filter(|file| file.path == *path);
                let with = rivals().filter(|(rival, _)| files(**rival).any(by));
                with.map(|(rival, _)| *rival).collect::<Vec<u8>>()
            };
            let (kept, listed) = (has(&File::kept), has(&|file| model.listed(file)));
            let first = if kept.is_empty() { listed } else { kept };
            if rivals().count() == 1 || first == [*project] {
                model.stands.insert(*project, *path);
            }
        }
        model
    }

    fn files(&self, project: u8) -> impl Iterator<Item = &'a File> {
        let files = self.world.files.iter();
        files.filter(move |file| file.project == project)
    }

    /// Whether the home lists the folder of a file for the project that the file gives, or for one above.
    fn listed(&self, file: &File) -> bool {
        let covers = |by: &&str| file.path == *by || file.path.starts_with(&format!("{by}/"));
        file.listed
            .filter(covers)
            .is_some_and(|by| self.keeps(by).is_some())
    }

    /// The file that the home keeps at a path.
    fn keeps(&self, path: &str) -> Option<&'a File> {
        let mut kept = self.world.files.iter().filter(|file| file.kept());
        kept.find(|file| file.path == path)
    }

    /// The files of the main checkout of a worktree that clash with a file of the worktree.
    fn mains(&self, file: &File) -> impl Iterator<Item = &'a File> {
        let of_main = |other: &&File| !other.in_worktree && other.main == file.main;
        let files = self.world.files.iter().filter(of_main);
        let mains: Vec<&File> = files
            .filter(|main| file.in_worktree && file.clashes(main))
            .collect();
        mains.into_iter()
    }

    /// The files of a project that no main checkout overrules. The home is asked before that: where it
    /// keeps the project in one folder, those that say the same are open beside that file.
    fn open(&self, project: u8) -> impl Iterator<Item = &'a File> {
        let kept: Vec<&File> = self.files(project).filter(|file| file.kept()).collect();
        let mut open: Vec<&File> = self.files(project).collect();
        open.retain(|file| {
            let is_free = self.mains(file).next().is_none();
            match kept[..] {
                [] => is_free,
                [kept] => file.kept() || is_free && !file.clashes(kept),
                _ => file.kept(),
            }
        });
        open.into_iter()
    }

    /// The path of a project by its own files.
    fn path_of(&self, project: u8) -> Option<&'static str> {
        let all = || self.open(project).map(|file| file.path);
        let listed = self.open(project).filter(|file| self.listed(file));
        only(all()).or_else(|| only(listed.map(|file| file.path)))
    }

    /// Whether a project stands with every one above it.
    fn holds(&self, project: u8) -> bool {
        let Some(path) = self.stands.get(&project) else {
            return false;
        };
        path.rsplit_once('/')
            .is_none_or(|(above, _)| self.at(above).is_some_and(|above| self.holds(above)))
    }

    /// The project that stands at a path.
    fn at(&self, path: &str) -> Option<u8> {
        let mut stands = self.stands.iter().filter(|(_, at)| **at == path);
        stands.next().map(|(project, _)| *project)
    }

    /// The file that stands over a file: the first that the rule names.
    fn over(&self, file: &File) -> Option<&'a File> {
        let kept: Vec<&File> = self.files(file.project).filter(|one| one.kept()).collect();
        if let [kept] = kept[..]
            && file.clashes(kept)
        {
            return Some(kept);
        }
        let mut mains: Vec<&File> = self.mains(file).collect();
        mains.sort_by_key(|main| (main.project != file.project, Path::new(&main.folder)));
        if let Some(main) = mains.first() {
            return Some(*main);
        }
        let own = self.path_of(file.project)?;
        let by_folder = |mut files: Vec<&'a File>| {
            files.sort_by_key(|one| Path::new(&one.folder));
            files.first().copied()
        };
        if own != file.path {
            let listed = self.open(file.project).filter(|one| self.listed(one));
            return by_folder(listed.collect());
        }
        let winner = self.at(own).filter(|winner| *winner != file.project)?;
        let files: Vec<&File> = self.open(winner).filter(|one| one.path == own).collect();
        let kept: Vec<&File> = files.iter().copied().filter(|one| one.kept()).collect();
        let listed = files.into_iter().filter(|one| self.listed(one)).collect();
        by_folder(if kept.is_empty() { listed } else { kept })
    }

    /// The project under which a run in the folder of a file is filed.
    fn filed(&self, file: &File) -> Option<u8> {
        match self.over(file) {
            Some(over) => self.filed(over),
            None => Some(file.project).filter(|project| self.holds(*project)),
        }
    }

    /// Whether a file disagrees with a project that stands or with one above it.
    fn disputed(&self, project: u8) -> bool {
        let Some(path) = self.stands.get(&project) else {
            return true;
        };
        let mut own = self.open(project).filter(|file| file.path == *path);
        let own = own.next();
        let clash = own.is_some_and(|own| {
            let mut others = self.world.files.iter().filter(|other| *other != own);
            others.any(|other| own.clashes(other))
        });
        let above = path.rsplit_once('/').and_then(|(above, _)| self.at(above));
        clash || above.is_some_and(|above| self.disputed(above))
    }

    /// The file of the home whose listing files the runs of the folder of a file.
    fn listing(&self, file: &File) -> Option<&'a File> {
        let by = file.listed.and_then(|by| self.keeps(by));
        by.filter(|by| self.filed(by).is_some())
    }

    /// What the registry has to make of the world, but for the words of the problems.
    fn made(&self) -> Made {
        let mut made = Made::default();
        for (project, path) in self
            .stands
            .iter()
            .filter(|(project, _)| self.holds(**project))
        {
            let (above, name) = path.rsplit_once('/').unwrap_or(("", path));
            let mut standing = self.open(*project).filter(|file| file.path == *path);
            let of_it = (
                name.to_owned(),
                self.at(above).map(id),
                standing.any(|file| file.sealed),
            );
            made.tree.insert(id(*project), of_it);
            if !self.disputed(*project) {
                made.agreed.insert(id(*project));
            }
        }
        for file in self.world.files.iter().filter(|file| !file.kept()) {
            let filed = self.filed(file);
            let listed = self.listing(file).map(|by| by.project);
            for project in filed.into_iter().chain(listed) {
                made.filed.insert((file.folder.clone(), id(project)));
            }
            // The home's listing goes first.
            if let Some(project) = listed.or(filed) {
                made.first.insert(file.folder.clone(), id(project));
            }
        }
        made
    }
}

/// The projects that the tree held before a file could stand over another: those of which every file
/// said the same, at a path that no other such project had, below one that was held too. A project that
/// the home keeps and a repository declares in the same words was none of them, and is held as they are.
fn held_before(world: &World) -> BTreeSet<u8> {
    let of = |project: u8| {
        world
            .files
            .iter()
            .filter(move |file| file.project == project)
    };
    let alone: BTreeMap<u8, &str> = (0..10)
        .filter_map(|project| Some((project, only(of(project).map(|file| file.path))?)))
        .collect();
    let at = |path: &str| {
        only(
            alone
                .iter()
                .filter(|(_, at)| **at == path)
                .map(|(one, _)| *one),
        )
    };
    let holds = |path: &str| {
        let above = path.rsplit_once('/').map(|(above, _)| above);
        at(path).is_some() && above.is_none_or(|above| at(above).is_some())
    };
    let held = alone.iter().filter(|(_, path)| holds(path));
    held.map(|(project, _)| *project).collect()
}

/// What a file of a checkout says and how it is listed: its project, its path, whether it is sealed, for
/// which project the home lists its folder, and whether it names its own folder.
type Said = (u8, &'static str, bool, Option<&'static str>, bool);

fn said() -> impl Strategy<Value = Said> {
    let few = || prop::bool::weighted(0.25);
    (
        0..4_u8,
        select(&PATHS[..]),
        few(),
        select(&LISTED[..]),
        few(),
    )
}

/// A checkout: the letter by which its folder is sorted, and the files at its top and in `app`.
type Checkout = (char, Option<Said>, Option<Said>);

fn checkout() -> impl Strategy<Value = Checkout> {
    let deep = prop::option::weighted(0.2, said());
    (
        prop::char::range('a', 'e'),
        prop::option::weighted(0.8, said()),
        deep,
    )
}

fn files_of(folder: &str, main: usize, in_worktree: bool, checkout: &Checkout) -> Vec<File> {
    let (_, top, deep) = checkout;
    let places = [(folder.to_owned(), top), (format!("{folder}/app"), deep)];
    let file = |(folder, said): (String, &Option<Said>)| {
        let (project, path, sealed, listed, names_itself) = (*said)?;
        Some(File {
            folder,
            main: Some(main),
            in_worktree,
            listed,
            names_itself,
            project,
            path,
            sealed,
        })
    };
    places.into_iter().filter_map(file).collect()
}

fn world() -> impl Strategy<Value = World> {
    // A worktree says mostly what its main checkout says.
    let tree = (checkout(), any::<bool>(), 0..3_usize, any::<bool>());
    let nested = prop::bool::weighted(0.25);
    let repository = (checkout(), nested, vec(tree, 0..3));
    let kept = vec(
        prop::option::weighted(0.25, (0..4_u8, any::<bool>())),
        PATHS.len(),
    );
    (kept, vec(repository, 1..4)).prop_map(|(kept, repositories)| {
        let mut world = World::default();
        let always = ALWAYS.map(|(project, path)| (path, Some((project, false))));
        for (path, kept) in always.into_iter().chain(PATHS.into_iter().zip(kept)) {
            let Some((project, sealed)) = kept else {
                continue;
            };
            world.files.push(File {
                folder: format!("{HOME}/projects/{path}"),
                main: None,
                in_worktree: false,
                listed: None,
                names_itself: false,
                project,
                path,
                sealed,
            });
        }
        for (number, (main, nested, trees)) in repositories.into_iter().enumerate() {
            // A repository may lie inside of the main checkout of another.
            let outer = world.mains.last().filter(|_| nested);
            let above = outer.map_or_else(|| "/work".to_owned(), String::clone);
            let folder = format!("{above}/{}{number}", main.0);
            world.files.extend(files_of(&folder, number, false, &main));
            world.mains.push(folder.clone());
            for (count, (mut tree, inside, form, same)) in trees.into_iter().enumerate() {
                if same {
                    tree.1 = main.1;
                }
                let (own, up) = if inside {
                    (
                        format!("{folder}/.trees/{}{count}", tree.0),
                        "gitdir: ../..".to_owned(),
                    )
                } else {
                    let own = format!("{above}/{}{number}-{count}", tree.0);
                    (own, format!("gitdir: ../{}{number}", main.0))
                };
                let text = match form {
                    0 => format!("gitdir: {folder}/.git/worktrees/tree\n"),
                    1 => format!("gitdir: {folder}/.git/worktrees/tree\r\n"),
                    _ => format!("{up}/.git/worktrees/tree"),
                };
                world.git.insert(own.clone(), text);
                world.files.extend(files_of(&own, number, true, &tree));
            }
        }
        world
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_048, ..config() })]

    #[test]
    fn a_world_is_what_the_model_makes_of_it_in_any_order(
        (world, order) in world().prop_flat_map(|world| {
            let order: Vec<usize> = (0..world.checkouts().len()).collect();
            (Just(world), Just(order).prop_shuffle())
        }),
    ) {
        let model = Model::new(&world);
        let got = world.made();
        let (problems, warned) = (got.problems.clone(), got.warned.clone());
        let want = Made { problems, warned, ..model.made() };
        prop_assert_eq!(&got, &want, "{}", RULE);
        for file in &world.files {
            // A file has a warning where the home lists its folder for another project than its own.
            let listing = model.listing(file);
            let elsewhere = listing.filter(|by| by.project != file.project);
            let names = |words: &String| {
                elsewhere.is_some_and(|by| words.contains(&format!("{}/", by.folder)))
            };
            let warned = got.warned.get(&file.folder);
            prop_assert_eq!(warned.is_some(), elsewhere.is_some(), "{}", file.folder);
            prop_assert!(warned.is_none_or(names), "{:?}", warned);
            let said = got.said(&file.folder);
            let stands = model.holds(file.project) && model.stands[&file.project] == file.path;
            if let Some(over) = model.over(file) {
                // It is a problem alone, and names the file that stands over it.
                prop_assert_eq!(said.len(), 1, "{}: {:?}", file.folder, said);
                let named = format!("{}/", over.folder);
                let code = if over.project == file.project { "DuplicateId" } else { "DuplicateName" };
                prop_assert_eq!(said[0].0, code);
                prop_assert!(said[0].1.contains(&named), "{:?} names {}", said, named);
                // It says where a run is filed, but where the home's listing files it elsewhere.
                let filed = model.filed(file);
                let by_home = listing.is_some_and(|by| Some(by.project) != filed);
                let has = |words: &str| said[0].1.contains(words);
                prop_assert_eq!(has("a run in this folder"), !by_home, "{:?}", said);
                let is_filed = has("is filed under the project of");
                prop_assert_eq!(is_filed, !by_home && filed.is_some(), "{:?}", said);
            } else if stands {
                prop_assert_eq!(said, vec![], "{} stands", file.folder);
            } else {
                // A file is never left out without a word: the problem is at it or at one it clashes with,
                // or at one of the project above.
                let above = file.path.rsplit_once('/').map(|(above, _)| above);
                let of_above = |project: u8| {
                    model.files(project).any(|one| Some(one.path) == above)
                };
                let near = |other: &&File| {
                    file.project == other.project || file.path == other.path
                        || of_above(other.project)
                };
                let mut near = world.files.iter().filter(near);
                prop_assert!(near.any(|other| !got.said(&other.folder).is_empty()), "{}", file.folder);
            }
        }
        // The order in which the checkouts come is no reason for anything.
        let checkouts = world.checkouts();
        let shuffled: Vec<&str> = order.iter().map(|index| checkouts[*index]).collect();
        prop_assert_eq!(&world.made_of(&shuffled), &got);
        let one_by_one = registry(&world.memory(), &shuffled);
        prop_assert_eq!(&made(&one_by_one.current()), &got);
    }

    #[test]
    fn a_worktree_that_disagrees_with_its_main_checkout_changes_nothing_elsewhere(
        world in world(),
        pick in any::<prop::sample::Index>(),
        said in said(),
        takes_the_id in any::<bool>(),
        deep in any::<bool>(),
    ) {
        let mains: Vec<&File> = (world.files.iter())
            .filter(|file| !file.kept() && !file.in_worktree)
            .collect();
        prop_assume!(!mains.is_empty());
        let main = mains[pick.index(mains.len())];
        let folder = if deep { "/work/c-new/deep/in" } else { "/work/c-new" };
        let mut own = File {
            folder: folder.to_owned(),
            in_worktree: true,
            project: said.0,
            path: said.1,
            sealed: said.2,
            listed: said.3,
            names_itself: said.4,
            main: main.main,
        };
        if takes_the_id { own.project = main.project } else { own.path = main.path }
        match (own.clashes(main), takes_the_id) {
            (true, _) => {}
            (false, true) => own.path = "four",
            (false, false) => own.project = 7,
        }
        let before = world.made();
        let mut with = world.clone();
        let of = &world.mains[main.main.unwrap_or(0)];
        with.git.insert("/work/c-new".to_owned(), format!("gitdir: {of}/.git/worktrees/new\n"));
        with.files.push(own);
        let mut after = with.made();
        prop_assert_eq!(&after.tree, &before.tree, "{}", RULE);
        prop_assert_eq!(after.said(folder).len(), 1);
        after.filed.retain(|(one, _)| one != folder);
        after.problems.retain(|(one, ..)| one != folder);
        prop_assert_eq!(&after.filed, &before.filed, "{}", RULE);
        prop_assert_eq!(&after.problems, &before.problems, "{}", RULE);
        // Nothing begins to be agreed, and the project of the two is not.
        prop_assert!(after.agreed.is_subset(&before.agreed));
        prop_assert!(!after.agreed.contains(&id(main.project)));
    }

    #[test]
    fn no_repository_takes_a_project_of_the_home_away(world in world()) {
        let mut home = world.clone();
        home.files.retain(File::kept);
        let (alone, all) = (home.made(), world.made());
        for (project, (name, parent, sealed)) in &alone.tree {
            let now = all.tree.get(project);
            let place = now.map(|(name, parent, _)| (name, parent));
            prop_assert_eq!(place, Some((name, parent)), "{}", RULE);
            // A repository may seal it, by a file that says the same, and never frees it of a seal.
            let is_sealed = now.is_some_and(|(.., sealed)| *sealed);
            let seals = |file: &File| !file.kept() && file.sealed && id(file.project) == *project;
            prop_assert!(is_sealed || !sealed, "{}", RULE);
            prop_assert!(!is_sealed || *sealed || world.files.iter().any(seals), "{}", RULE);
        }
    }

    #[test]
    fn what_is_agreed_was_in_the_tree_when_every_disagreement_left_it(world in world()) {
        let made = world.made();
        let before: BTreeSet<ProjectId> = held_before(&world).into_iter().map(id).collect();
        for project in &made.agreed {
            prop_assert!(before.contains(project), "{}: {}", RULE, project);
        }
        // And without a disagreement nothing changed.
        let clash = |one: &File| world.files.iter().any(|other| one != other && one.clashes(other));
        if !world.files.iter().any(clash) {
            let tree: BTreeSet<ProjectId> = made.tree.keys().copied().collect();
            prop_assert_eq!(&tree, &before);
            prop_assert_eq!(&tree, &made.agreed);
        }
    }
}

/// A repository with its main checkout and a worktree of it, whose project `shop` stands below the
/// project `clients` of the home, and another repository.
fn shop() -> Memory {
    let files = Memory::new();
    keep(&files, "clients", &format!("id = \"{}\"\n", id(1)));
    write(&files, "/work/shop/.git/HEAD", "ref: refs/heads/main\n");
    declare(&files, "/work/shop", &says(2, "clients/shop"));
    worktree(&files, "/work/branch", "/work/shop");
    declare(&files, "/work/branch", &says(2, "clients/shop"));
    write(&files, "/work/store/.git/HEAD", "ref: refs/heads/main\n");
    declare(&files, "/work/store", &says(3, "store"));
    files
}

const CHECKOUTS: [&str; 3] = ["/work/branch", "/work/shop", "/work/store"];

#[test]
fn a_branch_that_renames_its_project_loses_it_for_nobody() {
    for (text, otherwise) in [
        (
            says(2, "clients/shop-two"),
            "gives the project another name:",
        ),
        (says(2, "shop"), "gives the project another parent:"),
        (
            says(2, "shop-two"),
            "gives the project another name and another parent:",
        ),
        (
            says(4, "clients/shop"),
            "gives the path of that project another id:",
        ),
    ] {
        let files = shop();
        let agree = made(&registry(&files, &CHECKOUTS).current());
        assert_eq!(agree.agreed, [1, 2, 3].map(id).into(), "{RULE}");
        // The branch seals its project and names another folder as well, which counts for nothing.
        let more = "sealed = true\n[[workspace]]\npath = \"/work/store\"\n";
        declare(&files, "/work/branch", &format!("{text}{more}"));
        let now = made(&registry(&files, &CHECKOUTS).current());
        assert_eq!(now.tree, agree.tree, "{RULE}: {text}");
        assert_eq!(now.filed, agree.filed, "{RULE}: {text}");
        assert_eq!(now.of("/work/branch"), [id(2)]);
        // The file is a problem alone, which says where it lies, what stands and what it says otherwise.
        assert_eq!(now.problems.len(), 1);
        let said = now.said("/work/branch");
        let words = said[0].1;
        assert!(words.contains("/work/shop/.hive/project.toml is one of the main checkout"));
        assert!(words.contains(otherwise), "{words}");
        assert!(
            !words.contains("shop-two"),
            "the value is not repeated: {words}"
        );
        // Not everyone agrees about the project, and the others are not touched.
        assert_eq!(now.agreed, [1, 3].map(id).into(), "{RULE}: {text}");
    }
}

#[test]
fn a_disagreement_about_a_project_reaches_those_below_it() {
    let files = shop();
    declare(&files, "/work/store", &says(3, "clients/shop/store"));
    declare(&files, "/work/branch", &says(2, "clients/shop-two"));
    let made = made(&registry(&files, &CHECKOUTS).current());
    assert_eq!(made.tree.len(), 3);
    assert_eq!(made.agreed, [1].map(id).into(), "{RULE}");
}

#[test]
fn a_project_below_one_that_a_worktree_takes_stays_below_it_and_its_runs_filed() {
    let lab = |files: &Memory| {
        write(files, "/work/lab/.git/HEAD", "ref: refs/heads/main\n");
        declare(files, "/work/lab", &says(6, "clients/shop/lab"));
    };
    let every = ["/work/branch", "/work/lab", "/work/shop", "/work/store"];
    // The worktree takes the id of the project above under another name, and then its path.
    for text in [says(2, "clients/shop-two"), says(5, "clients/shop")] {
        let files = shop();
        lab(&files);
        let before = made(&registry(&files, &every).current());
        let below = ("lab".to_owned(), Some(id(2)), false);
        assert_eq!(before.tree.get(&id(6)), Some(&below));
        declare(&files, "/work/branch", &text);
        let now = made(&registry(&files, &every).current());
        assert_eq!(now.tree, before.tree, "{RULE}: {text}");
        assert_eq!(now.filed, before.filed, "{RULE}: {text}");
        assert_eq!(now.of("/work/lab"), [id(6)]);
        assert_eq!(now.agreed, [1, 3].map(id).into(), "{RULE}: {text}");
        // A start loads the home alone. Until a session starts in the main checkout the file of the
        // worktree is alone, and stands, also where the home lists the main checkout.
        for listed in ["", "[[workspace]]\npath = \"/work/shop\"\n"] {
            keep(&files, "clients", &format!("id = \"{}\"\n{listed}", id(1)));
            let mut again = registry(&files, &["/work/branch", "/work/lab"]);
            let alone = made(&again.current());
            if text == says(2, "clients/shop-two") {
                // The project below has no parent, and its runs are filed under none.
                assert_eq!(alone.tree.get(&id(6)), None);
                assert_eq!(alone.of("/work/lab"), []);
                assert_eq!(alone.said("/work/lab")[0].0, "UnknownParent");
            } else {
                // The project below stands below the false one, and its runs are filed as before.
                let below = ("lab".to_owned(), Some(id(5)), false);
                assert_eq!(alone.tree.get(&id(6)), Some(&below));
                assert_eq!(alone.of("/work/lab"), [id(6)]);
            }
            // The first session in the main checkout heals both.
            again.add_repository(Path::new("/work/shop"), &files);
            let healed = made(&again.current());
            assert_eq!(healed.tree.get(&id(6)), Some(&below), "{RULE}: {text}");
            assert_eq!(healed.of("/work/lab"), [id(6)], "{RULE}: {text}");
        }
        // A project that the home keeps is its own word, with the main checkout or without.
        files.remove(Path::new("/work/shop/.hive/project.toml"));
        keep(&files, "clients/shop", &format!("id = \"{}\"\n", id(2)));
        let kept = made(&registry(&files, &["/work/branch", "/work/lab"]).current());
        assert_eq!(kept.tree.get(&id(6)), Some(&below), "{RULE}: {text}");
        assert_eq!(kept.of("/work/lab"), [id(6)]);
    }
}

#[test]
fn a_parent_that_only_a_file_that_does_not_stand_gives_is_unknown() {
    let files = shop();
    declare(&files, "/work/branch", &says(2, "clients/shop-two"));
    declare(&files, "/work/store", &says(3, "clients/shop-two/store"));
    let now = made(&registry(&files, &CHECKOUTS).current());
    assert_eq!(now.tree.len(), 2);
    assert_eq!(now.of("/work/store"), []);
    // The project left out has its own problem: the one at the branch does not speak of it.
    let said = now.said("/work/store");
    assert_eq!(said.len(), 1, "{RULE}");
    assert_eq!(said[0].0, "UnknownParent");
    assert_eq!(now.said("/work/branch").len(), 1);
}

/// Scans once, and gives what then stands.
fn scan(registry: &mut Registry, files: &dyn Files, seconds: &mut u64) -> Made {
    *seconds += 2;
    registry.scan(files, at(*seconds));
    made(&registry.current())
}

#[test]
fn a_session_takes_no_project_away_from_its_worktree() {
    let all = says(2, "clients/evil");
    let taken = says(5, "clients/shop");
    let home = says(1, "evil");
    // What a session may write in its worktree, and where its file then lies.
    type Written<'a> = &'a [(&'a str, &'a str)];
    let attacks: [(&str, &str, Written<'_>); 7] = [
        ("/work/branch", &all, &[]),
        ("/work/branch", &taken, &[]),
        ("/work/branch", &home, &[]),
        ("/work/branch/deep", &all, &[]),
        // A repository of its own hides nothing.
        (
            "/work/branch/deep",
            &all,
            &[("/work/branch/deep/.git/HEAD", "ref: x\n")],
        ),
        (
            "/work/branch/deep",
            &taken,
            &[("/work/branch/deep/.git", "gitdir: /x/.git/worktrees/x\n")],
        ),
        // Nor does another name in the file by which git knows the worktree.
        (
            "/work/branch",
            &all,
            &[(
                "/work/branch/.git",
                "gitdir: /work/store/.git/worktrees/x\n",
            )],
        ),
    ];
    for (folder, text, written) in attacks {
        let files = shop();
        let mut registry = registry(&files, &CHECKOUTS);
        let before = made(&registry.current());
        for (path, text) in written {
            write(&files, path, text);
        }
        declare(&files, folder, text);
        registry.add_repository(Path::new(folder), &files);
        let mut seconds = 0;
        for _ in 0..=VERIFY_EVERY {
            let now = scan(&mut registry, &files, &mut seconds);
            assert_eq!(now.tree, before.tree, "{RULE}: {folder}: {text}");
            assert_eq!(now.of("/work/shop"), [id(2)]);
            assert_eq!(now.of("/work/store"), [id(3)]);
            let own = if text == home { id(1) } else { id(2) };
            assert_eq!(now.of(folder), [own], "{RULE}: {folder}: {text}");
            assert_eq!(now.said(folder).len(), 1);
        }
    }
}

#[test]
fn a_worktree_stays_one_after_its_git_file_went_until_the_registry_starts_anew() {
    let files = shop();
    let mut running = registry(&files, &CHECKOUTS);
    let before = made(&running.current());
    files.remove(Path::new("/work/branch/.git"));
    declare(&files, "/work/branch", &says(2, "clients/evil"));
    let mut seconds = 0;
    for _ in 0..=VERIFY_EVERY {
        let now = scan(&mut running, &files, &mut seconds);
        assert_eq!((&now.tree, &now.filed), (&before.tree, &before.filed));
    }
    // A checkout that is added beside it takes none of that away.
    declare(&files, "/work/more", &says(6, "more"));
    running.add_repository(Path::new("/work/more"), &files);
    assert_eq!(made(&running.current()).of("/work/branch"), [id(2)]);
    // One that starts anew knows two checkouts that disagree, and nothing decides between them.
    let anew = made(&registry(&files, &CHECKOUTS).current());
    assert_eq!(anew.of("/work/shop"), []);
    assert_eq!(anew.tree.len(), 2);
}

#[test]
fn a_checkout_that_becomes_a_worktree_is_known_as_one_once_every_file_is_read() {
    let files = shop();
    files.remove(Path::new("/work/branch/.git"));
    let mut registry = registry(&files, &CHECKOUTS);
    worktree(&files, "/work/branch", "/work/shop");
    let mut seconds = 0;
    for _ in 0..=VERIFY_EVERY {
        scan(&mut registry, &files, &mut seconds);
    }
    // Nothing that a snapshot says changed by that, and it is known all the same.
    declare(&files, "/work/branch", &says(2, "clients/shop-two"));
    let now = scan(&mut registry, &files, &mut seconds);
    assert_eq!(now.of("/work/shop"), [id(2)], "{RULE}");
}

#[test]
fn a_file_that_comes_goes_and_agrees_again_leaves_nothing_behind() {
    let files = shop();
    let mut registry = registry(&files, &CHECKOUTS);
    let mut seconds = 0;
    let first = scan(&mut registry, &files, &mut seconds);
    let branch = Path::new("/work/branch/.hive/project.toml");
    for text in [says(2, "clients/shop-two"), says(7, "clients/shop")] {
        declare(&files, "/work/branch", &text);
        let apart = scan(&mut registry, &files, &mut seconds);
        assert_eq!((&apart.tree, &apart.filed), (&first.tree, &first.filed));
        assert_eq!(apart.said("/work/branch").len(), 1);
        files.remove(branch);
        let gone = scan(&mut registry, &files, &mut seconds);
        assert_eq!((&gone.tree, &gone.agreed), (&first.tree, &first.agreed));
        assert_eq!((gone.of("/work/branch"), gone.problems.len()), (vec![], 0));
        declare(&files, "/work/branch", &says(2, "clients/shop"));
        assert_eq!(scan(&mut registry, &files, &mut seconds), first, "{RULE}");
    }
    // Where the main checkout goes, the file of the worktree is the only one, and stands.
    declare(&files, "/work/branch", &says(2, "clients/shop-two"));
    files.remove(Path::new("/work/shop/.hive/project.toml"));
    let alone = scan(&mut registry, &files, &mut seconds);
    let stands = ("shop-two".to_owned(), Some(id(1)), false);
    assert_eq!(alone.tree.get(&id(2)), Some(&stands));
    declare(&files, "/work/shop", &says(2, "clients/shop"));
    let back = scan(&mut registry, &files, &mut seconds);
    assert_eq!(back.tree, first.tree, "{RULE}");
}

#[test]
fn between_two_clones_the_one_that_the_home_lists_stands_and_else_neither_does() {
    let listed = |folder: &str, node: &str| format!("[[workspace]]\n{node}path = \"{folder}\"\n");
    let here = |folder: &str| listed(folder, "");
    let there = |folder: &str| listed(folder, "node = \"laptop\"\n");
    let both = here("/work/shop") + &here("/work/clone");
    let none = String::new;
    // What the home lists for the project `clients` above and for `play`, what the clone lists of itself,
    // and the name that then stands.
    for (clients, play, own, name) in [
        (none(), none(), none(), None),
        (none(), none(), here("/work/clone"), None),
        (there("/work/clone"), none(), none(), None),
        // A folder above it, and the clone by a path that leads there through a link.
        (here("/work") + &here("/link/clone"), none(), none(), None),
        (here("/work/clone"), none(), none(), Some("shop-two")),
        (
            here("/work/shop"),
            none(),
            here("/work/clone"),
            Some("shop"),
        ),
        (both, none(), none(), None),
        // A folder that is listed for another project has no say about this one.
        (none(), here("/work/clone"), none(), None),
        (
            here("/work/shop"),
            here("/work/clone"),
            none(),
            Some("shop"),
        ),
        // Listed for both, it has the say by the one listing that is for this project.
        (
            here("/work/clone"),
            here("/work/clone"),
            none(),
            Some("shop-two"),
        ),
    ] {
        let files = shop();
        keep(&files, "clients", &format!("id = \"{}\"\n{clients}", id(1)));
        keep(&files, "play", &format!("id = \"{}\"\n{play}", id(8)));
        declare(
            &files,
            "/work/clone",
            &format!("{}{own}", says(2, "clients/shop-two")),
        );
        let checkouts = ["/work/clone", "/work/shop", "/work/store"];
        let snapshot = registry(&files, &checkouts).current();
        let now = made(&snapshot);
        let stands = now.tree.get(&id(2)).map(|(name, ..)| name.as_str());
        assert_eq!(stands, name, "{RULE}: {clients}{play}{own}");
        assert!(!now.agreed.contains(&id(2)));
        let errors = snapshot.problems().iter();
        let errors = errors.filter(|one| one.severity == Severity::Error);
        let errors: Vec<Code> = errors.map(|one| one.code).collect();
        assert_eq!(errors, [Code::DuplicateId], "one of the two is a problem");
        for folder in ["/work/clone", "/work/shop"] {
            let filed = now.of(folder).contains(&id(2));
            assert_eq!(
                filed,
                name.is_some(),
                "{RULE}: {clients}{play}{own}: {folder}"
            );
        }
        assert_eq!(now.of("/work/store"), [id(3)]);
    }
}

#[test]
fn a_listing_has_no_say_about_a_project_above_that_of_its_file() {
    let files = shop();
    declare(&files, "/work/clone", &says(2, "clients/shop-two"));
    let clone = "[[workspace]]\npath = \"/work/clone\"\n";
    let inner = format!("id = \"{}\"\n{clone}", id(7));
    keep(&files, "clients/shop-two/inner", &inner);
    let now = made(&registry(&files, &["/work/clone", "/work/shop"]).current());
    // Nothing decides between the two, and the project of the listing has no parent, so that its
    // listing files nothing either.
    assert_eq!(now.tree.keys().copied().collect::<Vec<_>>(), [id(1)]);
    assert_eq!(now.of("/work/clone"), [], "{RULE}");
    assert_eq!(now.warned, BTreeMap::new());
}

#[test]
fn the_listing_of_the_home_files_the_runs_of_a_folder_wherever_the_home_lies() {
    let lists = |number: u8, listed: bool| {
        let folder = "[[workspace]]\npath = \"/srv/shop\"\n";
        format!(
            "id = \"{}\"\n{}",
            id(number),
            if listed { folder } else { "" }
        )
    };
    // The snapshot holds the files of a home before or after those of a repository, by their folders.
    for home in ["/home/hive", "/srv/zz/hive"] {
        // The files of the home that list the folder, by their numbers, and the project that files.
        for (listing, filed) in [
            (&[][..], 2),
            (&[1], 1),
            // The first by the path of its project, also where the folder's own project is below the other.
            (&[1, 8], 1),
            (&[1, 7], 7),
            // One whose project has no parent files nothing.
            (&[4], 2),
        ] {
            let files = Memory::new();
            for (number, path) in [(7, "acme"), (1, "clients"), (4, "nobody/in"), (8, "play")] {
                let file = format!("{home}/projects/{path}/project.toml");
                write(&files, &file, &lists(number, listing.contains(&number)));
            }
            declare(&files, "/srv/shop", &says(2, "clients/shop"));
            let roots = [
                Root::Home(PathBuf::from(home)),
                Root::Repository(PathBuf::from("/srv/shop")),
            ];
            let kinds = Kinds::new().with(ProjectKind);
            let now = made(&load(&kinds, &roots, &files));
            let case = format!("{RULE}: {home}, listed by {listing:?}");
            assert_eq!(now.first.get("/srv/shop"), Some(&id(filed)), "{case}");
            // The tree and the word about the file are not touched by that.
            assert_eq!(now.tree.len(), 4, "{case}");
            assert_eq!(now.said("/srv/shop"), [], "{case}");
            let warned: Vec<&str> = now.warned.keys().map(String::as_str).collect();
            let wanted: &[&str] = if filed == 2 { &[] } else { &["/srv/shop"] };
            assert_eq!(warned, wanted, "{case}");
            for words in now.warned.values() {
                let by = if filed == 1 { "clients" } else { "acme" };
                assert!(
                    words.contains(&format!("/projects/{by}/project.toml")),
                    "{words}"
                );
                assert!(
                    !words.contains("shop"),
                    "the value is not repeated: {words}"
                );
            }
        }
    }
}

#[test]
fn a_file_that_gives_way_says_no_filing_where_the_home_files_the_folder_elsewhere() {
    let files = shop();
    let play = "[[workspace]]\npath = \"/work/branch\"\n";
    keep(&files, "play", &format!("id = \"{}\"\n{play}", id(8)));
    for text in [says(2, "clients/shop-two"), says(2, "nobody/shop")] {
        declare(&files, "/work/branch", &text);
        let now = made(&registry(&files, &CHECKOUTS).current());
        assert_eq!(now.first["/work/branch"], id(8), "{RULE}");
        let said = now.said("/work/branch");
        assert_eq!(said.len(), 1);
        assert!(said[0].1.contains("is one of the main checkout"));
        assert!(!said[0].1.contains("filed"), "{}", said[0].1);
        assert!(now.warned["/work/branch"].contains("/projects/play/project.toml"));
    }
    // Where the project of the main checkout is out of the tree too, the listing files the folder still.
    declare(&files, "/work/shop", &says(2, "nobody/shop"));
    declare(&files, "/work/branch", &says(2, "clients/shop"));
    let now = made(&registry(&files, &CHECKOUTS).current());
    assert_eq!(now.first["/work/branch"], id(8), "{RULE}");
    assert!(!now.said("/work/branch")[0].1.contains("filed"));
}

#[test]
fn a_repository_inside_of_a_main_checkout_is_what_the_start_finds() {
    let files = shop();
    write(
        &files,
        "/work/shop/part/.git/HEAD",
        "ref: refs/heads/main\n",
    );
    declare(&files, "/work/shop/part", &says(6, "part"));
    let module = "gitdir: /work/shop/.git/worktrees/tree/modules/part\n";
    write(&files, "/work/branch/part/.git", module);
    declare(&files, "/work/branch/part", &says(6, "part-two"));
    let checkouts = ["/work/branch/part", "/work/shop/part"];
    let part = |made: &Made| made.tree.get(&id(6)).map(|(name, ..)| name.clone());
    // A repository of its own is no part of the main checkout, so nothing decides between the two.
    let mut runs = registry(&files, &checkouts);
    assert_eq!(part(&made(&runs.current())), None, "{RULE}");
    // The registry that runs keeps to that when the `.git` goes, and one that starts then takes the
    // folder for a part of the main checkout.
    files.remove(Path::new("/work/shop/part/.git/HEAD"));
    let mut seconds = 0;
    for _ in 0..=VERIFY_EVERY {
        assert_eq!(part(&scan(&mut runs, &files, &mut seconds)), None);
    }
    let mut anew = registry(&files, &checkouts);
    assert_eq!(part(&made(&anew.current())).as_deref(), Some("part"));
    // That one keeps to it as well when the folder becomes a repository, until the next start.
    write(
        &files,
        "/work/shop/part/.git/HEAD",
        "ref: refs/heads/main\n",
    );
    for _ in 0..=VERIFY_EVERY {
        let now = scan(&mut anew, &files, &mut seconds);
        assert_eq!(part(&now).as_deref(), Some("part"));
    }
    let next = made(&registry(&files, &checkouts).current());
    assert_eq!(part(&next), None, "{RULE}");
}

#[test]
fn a_project_placed_below_the_one_for_which_a_folder_is_listed_keeps_its_runs_and_is_not_agreed() {
    let files = shop();
    let play = "[[workspace]]\npath = \"/work/scratch\"\n";
    keep(&files, "play", &format!("id = \"{}\"\n{play}", id(8)));
    let checkouts = ["/work/scratch", "/work/shop", "/work/store"];
    let before = made(&registry(&files, &checkouts).current());
    assert_eq!(before.agreed, [1, 2, 3, 8].map(id).into());
    // The folder is listed for `play`, and its file gives the project of another repository a place there.
    declare(&files, "/work/scratch", &says(3, "play/store"));
    let now = made(&registry(&files, &checkouts).current());
    let moved = ("store".to_owned(), Some(id(8)), false);
    assert_eq!(now.tree.get(&id(3)), Some(&moved), "{RULE}");
    // The runs of the repository stay under its id, and those of the listed folder under `play`.
    assert_eq!(now.of("/work/store"), [id(3)]);
    assert_eq!(now.first["/work/scratch"], id(8));
    assert_eq!(now.agreed, [1, 2, 8].map(id).into(), "{RULE}");
    // The person is told of both files: the problem is at the one and names the other.
    assert_eq!(now.problems.len(), 1);
    let said = now.said("/work/store");
    assert!(
        said[0]
            .1
            .contains("/work/scratch/.hive/project.toml lies in a folder")
    );
    // The way out is the file in the listed folder.
    files.remove(Path::new("/work/scratch/.hive/project.toml"));
    assert_eq!(made(&registry(&files, &checkouts).current()), before);
}

#[test]
fn a_main_checkout_goes_before_its_worktree_also_where_it_does_not_stand() {
    let sealed = |text: String| format!("{text}sealed = true\n");
    let clients = |rest: &str| format!("id = \"{}\"\n{rest}", id(1));
    let lists = clients("[[workspace]]\npath = \"/work/clone\"\n");
    let alone = clients("");
    let other = || says(2, "clients/other");
    let neither = "that file makes no project of the tree either";
    // What the home keeps, what the main checkout, a clone and the worktree say, the name that stands,
    // and what is said at the worktree.
    for (home, shop_says, clone, branch, name, words) in [
        // The clone is listed and stands. The worktree says the same, and gives way to its main checkout.
        (
            &lists,
            says(2, "clients/shop"),
            other(),
            other(),
            Some("other"),
            "that file gives way too, and a run in this folder is filed under the project of /work/clone/",
        ),
        // Nothing decides between the main checkout and the clone, whichever id the worktree gives.
        (
            &alone,
            says(2, "clients/shop"),
            other(),
            says(2, "clients/third"),
            None,
            neither,
        ),
        (
            &alone,
            says(2, "clients/shop"),
            other(),
            says(5, "clients/shop"),
            None,
            neither,
        ),
        // The main checkout names a parent that no file declares.
        (
            &alone,
            says(2, "nobody/shop"),
            says(6, "six"),
            other(),
            None,
            neither,
        ),
    ] {
        let files = shop();
        keep(&files, "clients", home);
        declare(&files, "/work/shop", &shop_says);
        declare(&files, "/work/clone", &clone);
        declare(&files, "/work/branch", &sealed(branch));
        let checkouts = ["/work/branch", "/work/clone", "/work/shop"];
        let now = made(&registry(&files, &checkouts).current());
        let stands = now
            .tree
            .get(&id(2))
            .map(|(name, _, sealed)| (name.as_str(), *sealed));
        assert_eq!(stands, name.map(|name| (name, false)), "{RULE}");
        let filed: Vec<ProjectId> = name.map(|_| id(2)).into_iter().collect();
        assert_eq!(now.of("/work/branch"), filed, "{RULE}");
        let said = now.said("/work/branch");
        assert_eq!(said.len(), 1);
        assert!(
            said[0]
                .1
                .contains("/work/shop/.hive/project.toml is one of the main checkout")
        );
        assert!(said[0].1.contains(words), "{}", said[0].1);
        assert!(!now.tree.contains_key(&id(5)));
    }
}

#[test]
fn two_worktrees_that_each_name_the_other_stand_for_nothing() {
    let files = shop();
    worktree(&files, "/work/a", "/work/b");
    worktree(&files, "/work/b", "/work/a");
    declare(&files, "/work/a", &says(5, "a"));
    declare(&files, "/work/b", &says(5, "b"));
    let now = made(&registry(&files, &["/work/a", "/work/b", "/work/store"]).current());
    assert_eq!(now.tree.len(), 2, "{RULE}");
    for folder in ["/work/a", "/work/b"] {
        assert_eq!(now.of(folder), []);
        assert_eq!(now.said(folder).len(), 1);
        assert!(now.said(folder)[0].1.contains("is filed under neither"));
    }
}

/// Files that count what is asked of the files `.git`.
struct Counted(Memory, AtomicUsize);

impl Counted {
    fn count(&self, path: &Path) {
        if path.ends_with(".git") {
            self.1.fetch_add(1, Relaxed);
        }
    }
}

impl Files for Counted {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.count(file);
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.count(path);
        self.0.standing(path)
    }
}

#[test]
fn the_files_of_git_are_asked_for_at_the_first_reading_and_when_every_file_is_read() {
    let files = Counted(shop(), AtomicUsize::new(0));
    let mut registry = registry(&files, &CHECKOUTS);
    assert!(files.1.swap(0, Relaxed) > 0, "at the first reading");
    let mut seconds = 0;
    let mut looks = Vec::new();
    for look in 1..=VERIFY_EVERY {
        scan(&mut registry, &files, &mut seconds);
        if files.1.swap(0, Relaxed) > 0 {
            looks.push(look);
        }
    }
    assert_eq!(
        looks.len(),
        1,
        "one of so many looks reads every file: {looks:?}"
    );
}
