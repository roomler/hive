//! The tests of the folders of the confirmed projects: the list that names them, the place where a
//! rule answers, and what stops the rules in a project.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_core::event::workspace::Folder;
use hive_registry::kinds::inbox::{Claim, LiesIn, NotRead};

use super::super::list::{
    COMPARED, Checkout, Found, Git, Links, Listing, Repository, resolved, spelled,
};
use super::super::place::{self, Given, Said, Where};
use super::*;
use crate::inbox::rules::SpelledAt;

/// The folders that stand on the node, by the path under which a file or a session names each.
#[derive(Default)]
struct Disk(BTreeMap<String, Found>);

impl Disk {
    /// The folders at `paths`, none of them in a git repository.
    fn of(paths: &[&str]) -> Self {
        paths
            .iter()
            .fold(Self::default(), |disk, path| disk.with(path, path, None))
    }

    /// With the folder that the system finds at `path` as `real`, in a checkout of `repository`.
    fn with(mut self, path: &str, real: &str, repository: Option<Repository>) -> Self {
        let found = Found {
            real: real.to_owned(),
            gits: (repository.iter().map(stands).map(Git::Both)).collect(),
        };
        self.0.insert(path.to_owned(), found);
        self
    }

    /// With the folder at `path` in the checkout `checkout` of the repository of `/work/shop`.
    fn in_shop(self, path: &str, checkout: &str) -> Self {
        self.with(path, path, Some(of_shop(checkout)))
    }

    /// What stands at `path`: one of the folders, or one above them, since what stands below a folder
    /// stands in it.
    fn found(&self, path: &Path) -> Option<Found> {
        let real = with_slashes(path);
        if let Some(found) = self.0.get(&real) {
            return Some(found.clone());
        }
        let mut below = self.0.keys().map(Path::new);
        let gits = Vec::new();
        (below.any(|one| one.starts_with(path))).then_some(Found { real, gits })
    }
}

/// The disk of a node asks one folder at a time, and a session can write a path of thousands of names.
/// The folder above it that stands is found by halving, and is the nearest one, as where each is asked.
#[test]
fn a_long_path_of_which_a_part_stands_takes_few_asks() {
    let path = |names: usize| PathBuf::from(format!("/work{}", "/n".repeat(names - 1)));
    let most = (Folder::MOST - "/work".len()) / "/n".len() + 1;
    let asks = |names: usize, stand: usize| {
        let asked = Cell::new(0);
        let found = |path: &Path| {
            asked.set(asked.get() + 1);
            let depth = path.components().count() - 1;
            let real = format!("/real{}", "/r".repeat(depth));
            (depth <= stand).then(|| Found {
                real,
                gits: Vec::new(),
            })
        };
        let resolved = resolved(&path(names), &found);
        let mut nearest = PathBuf::from("/real");
        nearest.extend(vec!["r"; stand]);
        nearest.extend(path(names).iter().skip(1 + stand));
        assert_eq!(resolved, nearest, "{stand} of {names} stand");
        asked.get()
    };
    for names in [1, 2, 3, 4, 7, 8, 9] {
        for stand in 0..=names {
            asks(names, stand);
        }
    }
    for stand in [0, 1, 2, 77, most / 2, most - 1] {
        let asked = asks(most, stand);
        assert!(asked <= 16, "{asked} asks where {stand} of {most} stand");
    }
    assert_eq!(asks(most, most), 1, "most folders stand");
}

/// A path is halved as its system reads it. Windows takes away the name before a `..` by the text, also
/// where nothing stands there. On the others it is read after the link before it, and only the disk tells.
#[test]
fn a_path_that_goes_up_is_read_as_its_system_reads_it() {
    let disk = Disk::of(&["C:/work/shop", "/work/shop", "/work/link/.."]);
    let real = |path: &str| with_slashes(&resolved(Path::new(path), &|path| disk.found(path)));
    if cfg!(windows) {
        assert_eq!(
            real(r"C:\work\gone\deep\..\..\shop\new\one"),
            "C:/work/shop/new/one"
        );
        assert_eq!(real("c:/work/shop/new"), "C:/work/shop/new");
    } else {
        assert_eq!(real("/work/link/../new/one"), "/work/link/../new/one");
        assert_eq!(real("/work/gone/../shop/new"), "/work/gone/../shop/new");
    }
}

/// One file may name thousands of folders. A look asks for each once, whatever the number of the projects
/// and of the files that it holds them against, and so does an answer.
#[test]
fn a_look_asks_for_each_folder_of_a_file_once() {
    const PROJECTS: u8 = 40;
    let projects: Vec<_> = (1..=PROJECTS).map(|n| at(n, &format!("p{n}"))).collect();
    let folder = |n: u8| format!("/work/p{n}");
    let mut files: Vec<_> = (projects.iter().zip(1..=PROJECTS))
        .map(|(at, n)| declares(at, &folder(n)))
        .collect();
    let long = format!("/work{}", "/n".repeat(16_000));
    let named = [
        long.clone(),
        format!("{long}/m"),
        "/work/p1/gone".to_owned(),
    ];
    let named = named.map(|path| Folder::new(path).expect("a folder"));
    files[0].folders.extend(named.map(|path| (None, path)));
    let paths: Vec<String> = (1..=PROJECTS).map(folder).collect();
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let disk = Disk::of(&paths);
    let asked = Cell::new(0_usize);
    let found = |path: &Path| {
        asked.set(asked.get() + 1);
        disk.found(path)
    };
    // One ask for each folder that stands, and at most 17 for each of the others.
    let most = usize::from(PROJECTS) + 3 * 17;
    let took = |what: &str| {
        let took = asked.take();
        assert!(
            (usize::from(PROJECTS)..=most).contains(&took),
            "{what}: {took} asks"
        );
    };
    let rule = from(None, rule("tests", yes("cargo test*")));
    let confirmed = Listing::new(&[rule], &projects, &files, &found).list;
    assert_eq!(confirmed.projects.len(), usize::from(PROJECTS));
    took("the list");
    let said = Said {
        claims: &files,
        not_read: &[],
    };
    assert_eq!(
        place::stops(&confirmed, said, &|_| true, &found),
        BTreeMap::new()
    );
    took("what stops the rules");
    assert_eq!(place::moved(&confirmed, &files, &found), BTreeSet::new());
    took("what moved");
    Given::new(&confirmed, &files, &found);
    took("what the questions go by");
}

/// Two project files that name `many` folders each, and what stands there: nothing, folders in no repository,
/// or folders in two worktrees of the repository of `/work/shop`, each at one place in both.
fn naming_many(many: usize, in_a_worktree: Option<bool>) -> (Vec<Claim>, BTreeMap<PathBuf, Found>) {
    let folder = |path: &str, repository: Option<Repository>| {
        let gits = repository.iter().map(stands).map(Git::Both).collect();
        let real = path.to_owned();
        (PathBuf::from(path), Found { real, gits })
    };
    let shop = folder("/work/shop", Some(of_shop("/work/shop")));
    let mut disk = BTreeMap::from([folder("/work", None), folder("/work/tool", None), shop]);
    let files = [(2, "shop", "d"), (3, "tool", "e")].map(|(id, project, name)| {
        let mut file = declares(&at(id, project), &format!("/work/{project}"));
        for n in 0..many {
            let worktree = ["/work/one", "/work/two"][n % 2];
            let path = format!("{worktree}/{name}{}", n / 2);
            if let Some(is_one) = in_a_worktree {
                disk.extend([folder(&path, is_one.then(|| of_shop(worktree)))]);
            }
            let path = Folder::new(path).expect("a folder");
            file.folders.push((None, path));
        }
        file
    });
    (files.into(), disk)
}

/// A session can write thousands of folders into one file, and as many into another one. A look goes by the
/// order of their names, so it holds each against few others.
#[test]
fn a_look_holds_each_of_thousands_of_folders_against_few_others() {
    const MANY: usize = 4_000;
    let projects = [at(2, "shop"), at(3, "tool")];
    let rule = Spelled {
        holds_in: within(&projects[..1]),
        ..rule("tests", yes("cargo*"))
    };
    let took = |what: &str| {
        let took = COMPARED.take();
        let most = 300 * MANY;
        assert!(took <= most, "{what}: {took} comparisons of {MANY} folders");
    };
    for (in_a_worktree, listed) in [
        (None, MANY + 1),
        (Some(false), MANY + 1),
        // The one of the second worktree stands with the one of the first.
        (Some(true), MANY / 2 + 1),
    ] {
        let (files, disk) = naming_many(MANY, in_a_worktree);
        let found = |path: &Path| disk.get(path).cloned();
        COMPARED.take();
        let rules = [from(None, rule.clone())];
        let list = Listing::new(&rules, &projects, &files, &found).list;
        took("the list");
        let folders = list.projects.iter().map(|one| one.folders.len());
        assert_eq!(folders.collect::<Vec<_>>(), [listed], "{in_a_worktree:?}");
        let said = Said {
            claims: &files,
            not_read: &[],
        };
        assert_eq!(
            place::stops(&list, said, &|_| true, &found),
            BTreeMap::new()
        );
        took("what stops the rules");
        assert_eq!(place::moved(&list, &files, &found), BTreeSet::new());
        took("what moved");
        Given::new(&list, &files, &found);
        took("what the questions go by");
    }
}

/// The same for thousands of rules, beside as many folders: in the file of a checkout, and once more in the
/// one of a worktree that stands with it. Each is held against those of its name alone, and the folder with
/// which the worktree stands is found once.
#[test]
fn a_look_holds_each_of_thousands_of_rules_against_few_others() {
    const MANY: usize = 4_000;
    let shop = at(2, "shop");
    let (mut files, mut disk) = naming_many(MANY, Some(true));
    files.truncate(1);
    files.push(declares(&shop, "/work/one"));
    let own = |at: &str| Found {
        real: at.to_owned(),
        gits: vec![Git::Both(stands(&of_shop(at)))],
    };
    disk.insert("/work/one".into(), own("/work/one"));
    let found = |path: &Path| disk.get(path).cloned();
    let projects = [shop.clone()];
    let rules = |changed: bool| -> Vec<SpelledAt> {
        let of_a_file = |checkout: &'static str| {
            let changed = changed && checkout == "/work/one";
            (0..MANY).map(move |n| {
                let pattern = if changed && n == 7 {
                    "other*"
                } else {
                    "cargo*"
                };
                let rule = Spelled {
                    holds_in: within(std::slice::from_ref(&at(2, "shop"))),
                    ..of_project(project(2), &format!("rule-{n}"), ask(pattern))
                };
                from(Some(checkout), rule)
            })
        };
        of_a_file("/work/shop")
            .chain(of_a_file("/work/one"))
            .collect()
    };
    for (changed, listed) in [(false, MANY), (true, MANY + 1)] {
        COMPARED.take();
        let list = Listing::new(&rules(changed), &projects, &files, &found).list;
        let took = COMPARED.take();
        assert!(took <= 300 * MANY, "{took} comparisons");
        assert_eq!(list.rules.len(), listed);
        assert_eq!(list.projects[0].folders.len(), MANY / 2 + 1);
    }
}

/// Of several files that stop a project the first one is named, whatever makes each count, so that the person
/// is told the same at each look.
#[test]
fn the_first_of_several_files_that_stop_a_project_is_named() {
    let shop = at(2, "shop");
    let list = over(&[], std::slice::from_ref(&shop));
    let disk = Disk::of(&["/work/shop", "/work/a", "/work/b"]);
    let stop = |claims: &[Claim], not_read: &[NotRead]| {
        let said = Said { claims, not_read };
        let stops = place::stops(&list, said, &|_| true, &|path| disk.found(path));
        stops.get(&shop.project).cloned().expect("it is stopped")
    };
    let own = declares(&shop, "/work/shop");
    // One claims the id, and the other one names the folder.
    let by_id = declares(&at(2, "other"), "/work/a");
    let by_folder = claim(Some("/work/b"), project(5), "till", &["/work/shop"]);
    for claims in [[&own, &by_id, &by_folder], [&own, &by_folder, &by_id]] {
        let claims = claims.map(Clone::clone);
        assert_eq!(
            stop(&claims, &[]).claimed_by.as_ref(),
            Some(&claims[1].file)
        );
    }
    let not_read = |file: &str, lies_in| NotRead {
        file: file.to_owned(),
        lies_in,
    };
    let in_its_folder = not_read("one", LiesIn::Checkout("/work/shop".into()));
    let of_its_path = not_read("two", LiesIn::Kept("shop".to_owned()));
    for unread in [
        [&in_its_folder, &of_its_path],
        [&of_its_path, &in_its_folder],
    ] {
        let unread = unread.map(Clone::clone);
        assert_eq!(
            stop(&[], &unread).not_loaded.as_ref(),
            Some(&unread[0].file)
        );
    }
    // And of two that count for one reason: the home keeps both for its path, both lie in its folder, or each
    // in a clone that nobody confirmed.
    let clones = ["/work/a", "/work/b"].map(|folder| declares(&shop, folder));
    let kept = || LiesIn::Kept("shop".to_owned());
    let lies_in = |folder: &str| LiesIn::Checkout(folder.into());
    for (one, two) in [
        (kept(), kept()),
        (lies_in("/work/shop"), lies_in("/work/shop")),
        (lies_in("/work/a"), lies_in("/work/b")),
        (lies_in("/work/b"), lies_in("/work/a")),
    ] {
        let unread = [not_read("one", one), not_read("two", two)];
        assert_eq!(
            stop(&clones, &unread).not_loaded.as_deref(),
            Some("one"),
            "{unread:?}"
        );
    }
}

/// A project stays where it was confirmed while a file that says so gives its folder, whoever claims it. A file
/// that says something else vouches for nothing.
#[test]
fn a_file_of_another_project_vouches_for_no_folder() {
    let shop = at(2, "shop");
    let list = over(&[], std::slice::from_ref(&shop));
    let disk = Disk::of(&["/work/shop", "/work/copy", "/work/tool", "/work/far"]);
    let moved = |copy_names_it: bool| {
        let named: &[&str] = if copy_names_it { &["/work/shop"] } else { &[] };
        let files = [
            claim(Some("/work/copy"), shop.project, "shop", named),
            claim(Some("/work/tool"), project(3), "tool", &["/work/shop"]),
            declares(&at(2, "elsewhere"), "/work/far"),
        ];
        place::moved(&list, &files, &|path| disk.found(path))
    };
    assert_eq!(moved(true), BTreeSet::new());
    assert_eq!(moved(false), BTreeSet::from([shop.project]));
}

/// The file in the folder of a project is the project's own, also where it names that folder itself and where the
/// file of another project names it. It is anyone's where another file of the project names the folder.
#[test]
fn the_file_in_a_folder_is_its_own_unless_another_one_of_the_project_names_it() {
    let shop = at(2, "shop");
    let list = over(&[], std::slice::from_ref(&shop));
    let disk = Disk::of(&["/work/shop", "/work/copy", "/work/tool"]);
    let claimed = |copy: &[&str], tool: &[&str]| {
        let files = [
            claim(Some("/work/shop"), shop.project, "renamed", &["/work/shop"]),
            claim(Some("/work/copy"), shop.project, "shop", copy),
            claim(Some("/work/tool"), project(3), "tool", tool),
        ];
        let said = Said {
            claims: &files,
            not_read: &[],
        };
        let mut stops = place::stops(&list, said, &|_| true, &|path| disk.found(path));
        stops.remove(&shop.project).and_then(|stop| stop.claimed_by)
    };
    assert_eq!(claimed(&[], &[]), None);
    let its_own = Some("/work/shop/project.toml".to_owned());
    assert_eq!(claimed(&["/work/shop"], &[]), its_own);
    // Then the other one claims the folder, and not the project's own file.
    let of_tool = Some("/work/tool/project.toml".to_owned());
    assert_eq!(claimed(&[], &["/work/shop"]), of_tool);
    // A link to the folder gives the same file once more, and names nothing.
    let disk = disk.with("/link/shop", "/work/shop", None);
    let [once, by_the_link] =
        ["/work/shop", "/link/shop"].map(|at| declares(&self::at(2, "renamed"), at));
    let files = [once, by_the_link, claim(None, shop.project, "shop", &[])];
    let said = Said {
        claims: &files,
        not_read: &[],
    };
    let stops = place::stops(&list, said, &|_| true, &|path| disk.found(path));
    assert_eq!(stops, BTreeMap::new());
}

/// The list may hold a worktree alone, where the checkout that holds the repository declared no project. That
/// checkout is none of the project then, so a file that comes there and says another place claims the project.
/// It lies at the place of the worktree in the same repository, so the project left its place as well.
#[test]
fn the_checkout_behind_a_confirmed_worktree_is_none_of_the_project() {
    let shop = at(2, "shop");
    let disk = Disk::default()
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let rule = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let own = declares(&shop, "/work/wt");
    let projects = std::slice::from_ref(&shop);
    let said = listing(
        &[from(None, rule)],
        projects,
        std::slice::from_ref(&own),
        &disk,
    );
    let list = said.list;
    let stands_in = Some("/work/wt");
    assert_eq!(
        folders(&list, shop.project),
        [("/work/wt", true, stands_in)]
    );
    let files = [own, declares(&at(2, "renamed"), "/work/shop")];
    let said = Said {
        claims: &files,
        not_read: &[],
    };
    let mut stops = place::stops(&list, said, &|_| true, &|path| disk.found(path));
    let claimed = stops.remove(&shop.project).and_then(|stop| stop.claimed_by);
    assert_eq!(claimed.as_deref(), Some("/work/shop/project.toml"));
    let moved = place::moved(&list, &files, &|path| disk.found(path));
    assert_eq!(moved, BTreeSet::from([shop.project]));
}

/// A folder that the list names beside a project is none of the project. Its file, which then names a folder of
/// the project, claims that one, also where the folder of the project left the repository of both since.
#[test]
fn a_file_beside_a_project_is_none_of_its_own() {
    let (shop, till) = (at(2, "shop"), at(5, "till"));
    let disk = Disk::default()
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let mut files = [declares(&shop, "/work/shop"), declares(&till, "/work/wt")];
    let rule = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let projects = [shop.clone(), till];
    let list = listing(&[from(None, rule)], &projects, &files, &disk).list;
    assert_eq!(
        list.project(shop.project).map(|one| one.others.len()),
        Some(1)
    );
    let named = Folder::new("/work/shop").expect("a folder");
    files[1].folders.push((None, named));
    let left = Disk::of(&["/work/shop"]).in_shop("/work/wt", "/work/wt");
    let said = Said {
        claims: &files,
        not_read: &[],
    };
    let stops = place::stops(&list, said, &|_| true, &|path| left.found(path));
    let claimed = stops
        .get(&shop.project)
        .and_then(|stop| stop.claimed_by.as_deref());
    assert_eq!(claimed, Some("/work/wt/project.toml"));
}

/// The file of a worktree may name the folder in which it stands. The worktree stands with no other one for
/// that, so its rules are none that were said before.
#[test]
fn a_worktree_that_its_own_file_names_keeps_its_rules() {
    let shop = at(2, "shop");
    let disk = Disk::default().in_shop("/work/one", "/work/one");
    let rule = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..of_project(shop.project, "own", ask("rm*"))
    };
    let mut file = declares(&shop, "/work/one");
    for named in [0, 1] {
        let rules = [from(Some("/work/one"), rule.clone())];
        let said = listing(
            &rules,
            std::slice::from_ref(&shop),
            std::slice::from_ref(&file),
            &disk,
        );
        assert_eq!(said.list.rules.len(), 1, "it names itself {named} times");
        assert_eq!(said.list.projects[0].folders.len(), 1);
        let itself = Folder::new("/work/one").expect("a folder");
        file.folders.push((None, itself));
    }
}

/// And for thousands of project files, also ones that do not read, against as many projects of the list:
/// where each says what was confirmed, where each says another path, and where all of them claim one project.
#[test]
fn a_look_holds_each_of_thousands_of_files_against_few_others() {
    const MANY: usize = 1_000;
    let id = |n: usize| -> ProjectId {
        let id = format!("019af463-8f9b-7001-8203-{n:012}");
        id.parse().expect("an id")
    };
    let project = |n: usize| ProjectAt {
        path: format!("p{n:04}"),
        project: id(n),
        parent: None,
    };
    let projects: Vec<ProjectAt> = (0..MANY).map(project).collect();
    let folder = |n: usize| format!("/work/p{n:04}");
    let confirmed = over(&[], &projects);
    let found = |path: &Path| {
        Some(Found {
            real: with_slashes(path),
            gits: Vec::new(),
        })
    };
    // Every file names a folder of every tenth project beside its own.
    let shared: Vec<String> = (0..MANY).step_by(100).map(folder).collect();
    let shared: Vec<&str> = shared.iter().map(String::as_str).collect();
    let file = |n: usize, at: &ProjectAt, named: &[&str]| {
        claim(Some(&folder(n)), at.project, &at.path, named)
    };
    let as_confirmed: Vec<Claim> = (0..MANY).map(|n| file(n, &projects[n], &[])).collect();
    let moved: Vec<Claim> = (0..MANY)
        .map(|n| {
            let path = format!("q{n:04}");
            file(n, &ProjectAt { path, ..project(n) }, &[])
        })
        .collect();
    let of_one: Vec<Claim> = (0..MANY)
        .map(|n| {
            let path = if n + 1 == MANY {
                "p0000".to_owned()
            } else {
                format!("q{n:04}")
            };
            file(n, &ProjectAt { path, ..project(0) }, &shared)
        })
        .collect();
    let unread: Vec<NotRead> = (0..MANY)
        .map(|n| NotRead {
            file: format!("{}/.hive/inbox.toml", folder(n)),
            lies_in: LiesIn::Checkout(folder(n).into()),
        })
        .collect();
    for (what, claims, not_read, stop, left) in [
        ("as confirmed", &as_confirmed, &[][..], 0, 0),
        ("none reads", &as_confirmed, &unread[..], MANY, 0),
        ("moved", &moved, &[][..], 0, MANY),
        ("of one", &of_one, &[][..], shared.len(), MANY),
    ] {
        let took = |look: &str| {
            let took = COMPARED.take();
            assert!(took <= 300 * MANY, "{what}, {look}: {took} comparisons");
        };
        COMPARED.take();
        let said = Said { claims, not_read };
        let stops = place::stops(&confirmed, said, &|_| true, &found);
        took("what stops");
        let moved = place::moved(&confirmed, claims, &found);
        took("what moved");
        assert_eq!((stops.len(), moved.len()), (stop, left), "{what}");
        Given::new(&confirmed, claims, &found);
        took("what the questions go by");
    }
}

/// The folders of a project may lie in one another. What lies in the outer one lies in the project, also where
/// an inner one comes between the two in the order of the names.
#[test]
fn a_project_beside_a_folder_that_is_named_in_the_same_one_is_listed() {
    let (shop, tool) = (at(2, "shop"), at(3, "tool"));
    let rule = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let mut own = declares(&shop, "/work/shop");
    for inner in ["/work/shop/a", "/work/shop/a/b"] {
        let inner = Folder::new(inner).expect("a folder");
        own.folders.push((None, inner));
    }
    let disk = Disk::of(&["/work/shop/a/b", "/work/shop/c", "/work/shops"]);
    let lists = |folder: &str, own: &Claim| {
        let files = [own.clone(), declares(&tool, folder)];
        let projects = [shop.clone(), tool.clone()];
        let said = listing(&[from(None, rule.clone())], &projects, &files, &disk);
        said.list.project(tool.project).is_some()
    };
    assert!(lists("/work/shop/c", &own));
    assert!(lists("/work/shop/a/b", &own));
    assert!(!lists("/work/shops", &own));
    // One of another node is held against those of that node alone, by its text with either sign.
    own.folders = names(shop.project, Some("laptop"), "/far/shop/").folders;
    let lists = |node: &str, folder: &str| {
        let files = [own.clone(), names(tool.project, Some(node), folder)];
        let projects = [shop.clone(), tool.clone()];
        let said = listing(&[from(None, rule.clone())], &projects, &files, &disk);
        said.list.project(tool.project).is_some()
    };
    for inside in ["/far/shop", "/far/shop/", "/far/shop/c", "/far/shop\\c"] {
        assert!(lists("laptop", inside), "{inside}");
        assert!(!lists("tower", inside), "{inside}");
    }
    assert!(!lists("laptop", "/far/shops") && !lists("laptop", "/far"));
}

/// The folders of the projects come in the order of the files. What lies in one of them is listed in whatever
/// order that is, or a rule would hold in a project that the person was not shown.
#[test]
fn a_project_in_a_folder_of_another_one_is_listed_whatever_the_order_of_the_files() {
    let (shop, tool, web) = (at(2, "shop"), at(3, "tool"), at(4, "web"));
    let rule = Spelled {
        holds_in: within(&[shop.clone(), web.clone()]),
        ..rule("tests", yes("cargo*"))
    };
    let disk = Disk::of(&["/work/a/c", "/work/b/c"]);
    let projects = [shop.clone(), tool.clone(), web.clone()];
    for (of_shop, of_web) in [("/work/a", "/work/b"), ("/work/b", "/work/a")] {
        for inside in ["/work/a/c", "/work/b/c"] {
            let mut files = [
                declares(&shop, of_shop),
                declares(&tool, inside),
                declares(&web, of_web),
            ];
            for _ in 0..2 {
                let said = listing(&[from(None, rule.clone())], &projects, &files, &disk);
                assert!(
                    said.list.project(tool.project).is_some(),
                    "{inside} is not listed, where the files came in this order: {files:?}"
                );
                files.reverse();
            }
        }
    }
}

/// The disk is asked for a folder as the system spells it, since the check for another machine reads that
/// spelling, and never for the text of the file.
#[test]
fn a_look_asks_for_a_folder_as_the_system_spells_it() {
    let shop = at(2, "shop");
    let mut own = declares(&shop, "/work/shop");
    let named = [
        "/work//apart/./one/",
        "/work/gone/../two",
        "/work/link/../../three/",
    ];
    let named = named.map(|path| (None, Folder::new(path).expect("a folder")));
    own.folders.extend(named);
    let disk = Disk::of(&["/work/apart/one", "/work/two", "/work/shop"]);
    let asked = RefCell::new(Vec::new());
    let found = |path: &Path| {
        asked.borrow_mut().push(path.to_owned());
        disk.found(path)
    };
    let rules = [from(None, rule("tests", yes("cargo*")))];
    let files = [own];
    let list = Listing::new(&rules, std::slice::from_ref(&shop), &files, &found).list;
    let said = Said {
        claims: &files,
        not_read: &[],
    };
    place::stops(&list, said, &|_| true, &found);
    place::moved(&list, &files, &found);
    Given::new(&list, &files, &found);
    // The folder of the file itself is the daemon's, and no text of a file.
    let mut asked = asked.take();
    asked.retain(|path| path != Path::new("/work/shop"));
    assert!(asked.len() > 3, "the premise: {asked:?}");
    for path in asked {
        let as_spelled = spelled(&path).expect("a path that a file may hold");
        assert_eq!(as_spelled.as_os_str(), path.as_os_str());
    }
}

/// A hook waits for the answer to a question, so that waits for no folder that a file names: the look asked for
/// them. Whether the confirmed checkout of a worktree still lies in the repository is asked each time.
#[test]
fn a_question_of_a_session_asks_for_no_folder_that_a_file_names() {
    let shop = at(2, "shop");
    let mut own = declares(&shop, "/work/shop");
    let long = (0..40).map(|n| format!("/work/shop{}", "/n".repeat(16_000 + n)));
    let long = long.map(|path| (None, Folder::new(path).expect("a folder")));
    own.folders.extend(long);
    let files = [own, declares(&at(3, "tool"), "/work/tool")];
    let disk = Disk::of(&["/work/tool"]).in_shop("/work/shop", "/work/shop");
    let rules = [from(None, rule("tests", yes("cargo test*")))];
    let projects = [shop.clone(), at(3, "tool")];
    let list = listing(&rules, &projects, &files, &disk).list;
    assert_eq!(list.projects[0].folders.len(), 41, "the premise");
    let given = Given::new(&list, &files, &|path| disk.found(path));
    let asked = RefCell::new(Vec::new());
    let found = |path: &Path| {
        asked.borrow_mut().push(with_slashes(path));
        disk.found(path)
    };
    for (checkout, asks) in [("/work/shop", &[][..]), ("/work/wt", &["/work/shop"][..])] {
        let at = Where {
            folder: Path::new(checkout).join("src"),
            declares: Some((checkout.into(), shop.project)),
            gits: vec![Git::Both(stands(&of_shop(checkout)))],
        };
        let of = (shop.project, &at);
        let answers = place::of(&list, &BTreeMap::new(), (&projects, &given), of, &found);
        assert_eq!(answers, Some(shop.project), "{checkout}");
        assert_eq!(asked.take(), asks, "{checkout}");
    }
}

/// The checkout `checkout` of the repository in `common`.
fn git(common: &str, checkout: &str) -> Repository {
    Repository {
        common: common.to_owned(),
        checkout: checkout.to_owned(),
    }
}

/// The same as it stands on the disk: a checkout that holds its repository, or a worktree where both
/// sides name each other.
fn stands(of: &Repository) -> Checkout {
    let (folder, common) = (Path::new(&of.checkout), Path::new(&of.common));
    let whole = Checkout::whole(folder, common);
    let links = Links {
        names: &common.join("worktrees").join("one"),
        common,
        names_back: &folder.join(".git"),
    };
    let stands = whole.or_else(|| Checkout::worktree(folder, links));
    stands.expect("a checkout")
}

/// A session can write a file `.git` in a folder of its own, and what it names there says nothing of
/// that folder.
#[test]
fn a_checkout_is_made_only_of_what_both_sides_say() {
    let (shop, one) = (Path::new("/work/shop"), Path::new("/work/one"));
    let git = |folder: &Path| folder.join(".git");
    let whole = Checkout::whole(shop, &git(shop)).expect("a checkout");
    assert_eq!(whole.of().checkout, "/work/shop");
    assert_eq!(Path::new(&whole.of().common), git(shop));
    assert_eq!(
        Checkout::whole(one, &git(shop)),
        None,
        "a link to the repository of another folder makes a checkout of it"
    );

    let (common, back) = (git(shop), git(one));
    let kept = common.join("worktrees").join("one");
    let links = Links {
        names: &kept,
        common: &common,
        names_back: &back,
    };
    let worktree = Checkout::worktree(one, links).expect("a worktree");
    assert_eq!(worktree.of().checkout, "/work/one");
    assert_eq!(worktree.of().common, whole.of().common);
    let elsewhere = git(Path::new("/work/two"));
    let own = one.join("kept").join("one");
    let of_a_module = common.join("modules").join("one");
    for (why, links) in [
        (
            "the repository keeps the worktree of another folder there, as where this one was copied or moved",
            Links {
                names_back: &elsewhere,
                ..links
            },
        ),
        (
            "the file names a folder that the session made",
            Links {
                names: &own,
                ..links
            },
        ),
        (
            "the repository keeps no worktree there",
            Links {
                names: &of_a_module,
                ..links
            },
        ),
        (
            "the repository itself is named, whose folder is no worktree",
            Links {
                names: &common,
                ..links
            },
        ),
    ] {
        assert_eq!(Checkout::worktree(one, links), None, "{why}");
    }
}

/// The checkout `checkout` of the repository that `/work/shop` holds: that folder, or a worktree.
fn of_shop(checkout: &str) -> Repository {
    git("/work/shop/.git", checkout)
}

/// What a project file that stands in `folder` gives.
fn declares(at: &ProjectAt, folder: &str) -> Claim {
    claim(Some(folder), at.project, &at.path, &[])
}

/// What a project file of the home gives that names `folder`, on the node `node` where it names one.
fn names(project: ProjectId, node: Option<&str>, folder: &str) -> Claim {
    let mut named = claim(None, project, "", &[folder]);
    named.folders[0].0 = node.map(|node| node.parse().expect("a name"));
    named
}

/// A rule of the file of the checkout `checkout`, or of the installation's own.
fn from(checkout: Option<&str>, rule: Spelled) -> SpelledAt {
    let file = checkout.map(|checkout| format!("{checkout}/.hive/inbox.toml"));
    SpelledAt {
        rule: Spelled {
            file: file.unwrap_or_else(|| rule.file.clone()),
            ..rule
        },
        line: 7,
        checkout: checkout.map(PathBuf::from),
    }
}

/// The list of `rules` over `projects`, whose files say `declared`.
fn listing(
    rules: &[SpelledAt],
    projects: &[ProjectAt],
    declared: &[Claim],
    disk: &Disk,
) -> Listing {
    Listing::new(rules, projects, declared, &|path| disk.found(path))
}

/// The path of what does not stand at `name` in `/work`, as the system writes it.
fn to_come(name: &str) -> String {
    let path = Path::new("/work").join(name);
    path.to_str().expect("a text").to_owned()
}

/// The folders of a project of the list, each with whether it stands and the checkout in which it lies
/// where it does not hold its repository itself.
fn folders(list: &List, project: ProjectId) -> Vec<(&str, bool, Option<&str>)> {
    let project = list.project(project).expect("a project of the list");
    (project.folders.iter())
        .map(|one| {
            let of = one.repository.as_ref();
            let checkout = of.map(|of| of.checkout.as_str());
            (one.folder.as_str(), one.stands, checkout)
        })
        .collect()
}

#[test]
fn the_list_names_the_projects_of_its_rules_and_those_above_them_with_their_folders() {
    let (top, shop, tools) = (at(1, "clients"), at(2, "clients/shop"), at(3, "tools"));
    let projects = [top.clone(), shop.clone(), tools.clone()];
    let declared = [
        names(shop.project, Some("laptop"), "/work/shop"),
        declares(&shop, "/link/shop"),
        declares(&shop, "/work/another"),
        declares(&shop, "/work/to-come"),
        declares(&tools, "/work/tools"),
    ];
    let disk = Disk::of(&["/work/another", "/work/tools"]).with("/link/shop", "/work/shop", None);
    let named = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let one = listing(&[from(None, named)], &projects, &declared, &disk);
    let ids: Vec<ProjectId> = one.list.projects.iter().map(|one| one.at.project).collect();
    assert_eq!(ids, [top.project, shop.project], "with the one above it");
    assert_eq!(folders(&one.list, top.project), []);
    assert_eq!(
        folders(&one.list, shop.project),
        [
            ("/work/another", true, None),
            ("/work/shop", true, None),
            (&to_come("to-come"), false, None),
            ("/work/shop", false, None),
        ],
        "each folder stands with its resolved path, one that is not there and one of another node as its file names it"
    );
    let nodes = &one.list.projects[1].folders;
    assert!(nodes[..3].iter().all(|one| one.node.is_none()) && nodes[3].node.is_some());
    assert_eq!(one.lines, [7]);

    let everywhere = from(None, rule("later", after(30)));
    let all = listing(&[everywhere], &projects, &declared, &disk);
    assert_eq!(all.list.projects.len(), 3, "each project of the tree");
}

/// Agents make a worktree for each piece of work and remove it again. The list is the same with it
/// and without it, or the person confirms all day.
#[test]
fn a_worktree_changes_the_list_neither_when_it_comes_nor_when_it_goes() {
    let shop = at(2, "shop");
    let own = |pattern| Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..of_project(shop.project, "own", ask(pattern))
    };
    let projects = std::slice::from_ref(&shop);
    let main = [declares(&shop, "/work/shop")];
    let both = [main[0].clone(), declares(&shop, "/work/wt")];
    let disk = Disk::default()
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let in_main = from(Some("/work/shop"), own("rm*"));
    let before = listing(std::slice::from_ref(&in_main), projects, &main, &disk);
    let same = [in_main.clone(), from(Some("/work/wt"), own("rm*"))];
    let with = listing(&same, projects, &both, &disk);
    assert_eq!(
        with, before,
        "a worktree of a confirmed checkout changes the list, so each new one asks for a confirmation and each that is removed stops the rules"
    );

    // Its own words are a rule of its own.
    let other = [in_main.clone(), from(Some("/work/wt"), own("mv*"))];
    let said = listing(&other, projects, &both, &disk);
    assert_eq!(said.list.rules.len(), 2);
    assert_eq!(said.list.projects, before.list.projects);
    // A clone is a folder of its own, with the rules of its file.
    let clone = Disk::of(&["/work/shop", "/work/wt"]);
    let said = listing(&same, projects, &both, &clone);
    assert_eq!(said.list.rules.len(), 2);
    assert_eq!(folders(&said.list, shop.project).len(), 2);
}

/// A repository may hold several projects, each in a folder of its own. A worktree of it holds each of
/// them once more, at the same place.
#[test]
fn a_project_in_a_folder_of_a_worktree_stands_with_the_same_place_in_the_checkout() {
    let part = at(3, "part");
    let projects = std::slice::from_ref(&part);
    let own = |checkout| {
        let rule = Spelled {
            holds_in: within(projects),
            ..of_project(part.project, "own", ask("rm*"))
        };
        from(Some(checkout), rule)
    };
    let main = [declares(&part, "/work/shop/part")];
    let both = [main[0].clone(), declares(&part, "/work/wt/part")];
    let shop = || Disk::default().in_shop("/work/shop/part", "/work/shop");
    let disk = shop().in_shop("/work/wt/part", "/work/wt");
    let before = listing(&[own("/work/shop/part")], projects, &main, &disk);
    let rules = [own("/work/shop/part"), own("/work/wt/part")];
    assert_eq!(listing(&rules, projects, &both, &disk), before);
    // Another place of the worktree is no folder that stands with this one, and a repository of its own
    // in that folder of the checkout is none that the worktree holds once more.
    let mut moved = shop().in_shop("/work/wt/part", "/work/wt");
    let there = Found {
        real: "/work/wt/other/part".to_owned(),
        gits: vec![Git::Both(stands(&of_shop("/work/wt")))],
    };
    moved.0.insert("/work/wt/part".to_owned(), there);
    let nested = Some(git("/work/shop/part/.git", "/work/shop/part"));
    let nested = Disk::default()
        .with("/work/shop/part", "/work/shop/part", nested)
        .in_shop("/work/wt/part", "/work/wt");
    for (disk, own_checkout, there) in [
        (moved, Some("/work/shop"), "/work/wt/other/part"),
        (nested, None, "/work/wt/part"),
    ] {
        let said = listing(&rules, projects, &both, &disk);
        assert_eq!(
            folders(&said.list, part.project),
            [
                ("/work/shop/part", true, own_checkout),
                (there, true, Some("/work/wt"))
            ]
        );
    }
}

/// Two branches of one repository may each hold a project file of their own. The person is shown both beside
/// each other, or the worktree on the one looks like a move of the other once they confirmed.
#[test]
fn a_folder_at_the_place_of_a_project_whose_file_says_another_one_is_named_beside_it() {
    let (shop, till) = (at(2, "shop"), at(5, "till"));
    let both = [shop.clone(), till.clone()];
    let named = |held: &[ProjectAt]| {
        let rule = Spelled {
            holds_in: within(held),
            ..rule("tests", yes("cargo*"))
        };
        [from(None, rule)]
    };
    let declared = [
        declares(&shop, "/work/shop"),
        declares(&till, "/work/wt"),
        // Another place of the repository, a folder of another one, and a worktree more of each branch,
        // which says nothing that the person is not shown already.
        declares(&at(6, "six"), "/work/wt/part"),
        declares(&at(7, "seven"), "/work/seven"),
        declares(&shop, "/work/one"),
        declares(&till, "/work/xt"),
    ];
    let own = |at: &str| {
        let common = PathBuf::from(of_shop(at).common);
        Git::own(Path::new(at), &common.join("worktrees").join("one"))
    };
    let disk = |back: bool| {
        let git = match back {
            true => Git::Both(stands(&of_shop("/work/wt"))),
            false => own("/work/wt"),
        };
        let mut disk = Disk::of(&["/work/seven"])
            .in_shop("/work/shop", "/work/shop")
            .in_shop("/work/one", "/work/one")
            .in_shop("/work/xt", "/work/xt");
        for at in ["/work/wt", "/work/wt/part"] {
            let found = Found {
                real: at.to_owned(),
                gits: vec![git.clone()],
            };
            disk.0.insert(at.to_owned(), found);
        }
        disk
    };
    let others = |list: &List, project| -> Vec<(String, String, u8)> {
        let project = list.project(project).expect("a project of the list");
        let of = |id: ProjectId| (1..9).find(|n| self::project(*n) == id);
        (project.others.iter())
            .map(|one| {
                assert!(one.folder.stands);
                let id = of(one.project).expect("a project");
                (one.folder.folder.clone(), one.path.clone(), id)
            })
            .collect()
    };
    let is = |folder: &str, path: &str, id| vec![(folder.to_owned(), path.to_owned(), id)];
    for (held, projects, back) in [
        // The rule holds in the one alone, and the tree leaves the other out.
        (&both[..1], &both[..], true),
        (&both[..1], &both[..1], true),
        (&both[..1], &both[..], false),
        (&both[..], &both[..], true),
    ] {
        let said = listing(&named(held), projects, &declared, &disk(back));
        assert_eq!(said.list.projects.len(), held.len());
        let mut beside = is("/work/wt", "till", 5);
        if !back {
            beside.extend(is("/work/xt", "till", 5));
        }
        assert_eq!(
            others(&said.list, shop.project),
            beside,
            "the person is not shown that a worktree is another project, so what they confirm lapses at once"
        );
        // Its repository stands there where that one names it back, and else it says nothing of another one.
        let project = said.list.project(shop.project).expect("a project");
        let repository = project.others[0].folder.repository.clone();
        assert_eq!(repository, back.then(|| of_shop("/work/wt")));
        if held.len() > 1 {
            assert_eq!(
                others(&said.list, till.project),
                is("/work/shop", "shop", 2)
            );
        }
    }
    // The list goes by the folders, in whatever order the files come, and names one of two files once.
    let mut through_a_link = disk(false);
    let wt = through_a_link.0["/work/wt"].clone();
    through_a_link.0.insert("/link/wt".to_owned(), wt);
    let mut turned = declared.to_vec();
    turned.push(declares(&till, "/link/wt"));
    turned.reverse();
    let said = listing(&named(&both[..1]), &both, &turned, &through_a_link);
    let two = [is("/work/wt", "till", 5), is("/work/xt", "till", 5)].concat();
    assert_eq!(others(&said.list, shop.project), two);
    // A worktree more that its repository does not name back is shown with what it says.
    let mut lone = disk(true);
    let found = Found {
        real: "/work/xt".to_owned(),
        gits: vec![own("/work/xt")],
    };
    lone.0.insert("/work/xt".to_owned(), found);
    let said = listing(&named(&both[..1]), &both, &declared, &lone);
    assert_eq!(others(&said.list, shop.project), two);
}

/// A checkout of another repository may lie in a worktree, at the place of a project of the list. The person is
/// shown what its file says there, also where the same file lies at a place of that other repository at which no
/// project of the list stands: what is shown beside no project covers nothing.
#[test]
fn a_folder_that_is_shown_beside_no_project_hides_no_other_one() {
    let (part, till) = (at(3, "part"), at(5, "till"));
    let of_far = |checkout: &str| git("/far/.git", checkout);
    let mut disk = Disk::default()
        .in_shop("/work/shop/part", "/work/shop")
        .with("/far", "/far", Some(of_far("/far")));
    let gits = [of_far("/work/wt/part"), of_shop("/work/wt")];
    let inside = Found {
        real: "/work/wt/part".to_owned(),
        gits: gits.iter().map(stands).map(Git::Both).collect(),
    };
    disk.0.insert(inside.real.clone(), inside);
    let rule = Spelled {
        holds_in: within(std::slice::from_ref(&part)),
        ..rule("tests", yes("cargo*"))
    };
    let files = [
        declares(&part, "/work/shop/part"),
        declares(&till, "/far"),
        declares(&till, "/work/wt/part"),
    ];
    let projects = std::slice::from_ref(&part);
    let said = listing(&[from(None, rule)], projects, &files, &disk);
    let project = said.list.project(part.project).expect("a project");
    let beside: Vec<(&str, ProjectId)> = (project.others.iter())
        .map(|one| (one.folder.folder.as_str(), one.project))
        .collect();
    assert_eq!(beside, [("/work/wt/part", till.project)]);
}

/// The checkout that holds the repository may declare no project, and a bare repository has none.
#[test]
fn the_first_worktree_of_a_repository_without_a_listed_checkout_stands_for_the_others() {
    let shop = at(2, "shop");
    let projects = std::slice::from_ref(&shop);
    let declared = ["/work/b", "/work/a"].map(|folder| declares(&shop, folder));
    for common in ["/work/shop.git", "/work/shop/.git"] {
        let of = |checkout| Some(git(common, checkout));
        let disk = Disk::default()
            .with("/work/a", "/work/a", of("/work/a"))
            .with("/work/b", "/work/b", of("/work/b"));
        let rules = ["/work/b", "/work/a"].map(|checkout| {
            let own = of_project(shop.project, "own", ask("rm*"));
            from(Some(checkout), own)
        });
        let said = listing(&rules, projects, &declared, &disk);
        assert_eq!(
            folders(&said.list, shop.project),
            [("/work/a", true, Some("/work/a"))],
            "{common}"
        );
        let files = said.list.rules.iter().map(|one| one.file.as_str());
        assert_eq!(files.collect::<Vec<_>>(), ["/work/a/.hive/inbox.toml"]);
    }
}

/// A project may lie in a folder of another one, and no rule may hold in it. A session that takes its
/// file away puts its folder to the project around it, and that one's yes would answer there.
#[test]
fn a_project_in_a_folder_of_another_one_is_listed_and_answered_by_no_rule_of_it() {
    let (shop, inner, tools) = (at(2, "shop"), at(4, "own/inner"), at(5, "tools"));
    let projects = [at(1, "own"), inner.clone(), shop.clone(), tools.clone()];
    let named = Spelled {
        names: vec!["shop".to_owned()],
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let declared = [
        declares(&shop, "/work/shop"),
        declares(&inner, "/work/shop/inner"),
        declares(&tools, "/work/shop-tools"),
    ];
    let disk = Disk::of(&["/work/shop-tools"])
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/shop/inner", "/work/shop");
    let list = listing(&[from(None, named.clone())], &projects, &declared, &disk).list;
    let paths: Vec<&str> = list
        .projects
        .iter()
        .map(|one| one.at.path.as_str())
        .collect();
    assert_eq!(
        paths,
        ["own", "own/inner", "shop"],
        "the person does not see the project in the folder of another one, and that one's rules answer there once its file goes"
    );
    assert_eq!(
        folders(&list, inner.project),
        [("/work/shop/inner", true, Some("/work/shop"))]
    );

    // The file of the inner project is gone: in the checkout, and in a worktree alone.
    let none = BTreeMap::new();
    let there = |folder, declares, checkout: &str| Session {
        projects: vec![shop.clone(), tools.clone()],
        ..Session::new(2, folder, declares).in_checkout(checkout)
    };
    let (main, tree) = ("/work/shop", "/work/trees/one");
    for (folder, declares, checkout, answers) in [
        ("/work/shop/src", main, main, true),
        ("/work/shop/inner/src", main, main, false),
        ("/work/trees/one/src", tree, tree, true),
        ("/work/trees/one/inner/src", tree, tree, false),
    ] {
        let session = there(folder, declares, checkout);
        assert_eq!(
            session.answers(&list, &none),
            answers.then_some(shop.project),
            "{folder}"
        );
    }

    // One that names the very folder of the project counts as one inside, whichever file comes first, and
    // so does one that names it for another node, where the project has it. A name that begins the same
    // does not.
    let ids = |declared: &[Claim]| -> Vec<ProjectId> {
        let rules = [from(None, named.clone())];
        let list = listing(&rules, &projects, declared, &disk).list;
        list.projects.iter().map(|one| one.at.project).collect()
    };
    let own = declares(&shop, "/work/shop");
    let with_it = [projects[0].project, inner.project, shop.project];
    let same = names(inner.project, None, "/work/shop");
    assert_eq!(ids(&[own.clone(), same.clone()]), with_it);
    assert_eq!(ids(&[same, own.clone()]), with_it);
    let away = |project, folder| names(project, Some("laptop"), folder);
    let on_another = [own.clone(), away(shop.project, r"C:\work\shop")];
    for (folder, inside) in [
        (r"C:\work\shop\inner", true),
        (r"C:\work\shop", true),
        (r"C:\work\shop-inner", false),
        ("/work/shop/inner", false),
    ] {
        let mut declared = on_another.to_vec();
        declared.push(away(inner.project, folder));
        let said = ids(&declared);
        assert_eq!(said.contains(&inner.project), inside, "{folder}: {said:?}");
    }

    // One that stands in a worktree alone lies below a folder of the project as well.
    let mut in_a_tree = declared.to_vec();
    in_a_tree[1] = declares(&inner, "/work/trees/one/inner");
    in_a_tree.push(declares(&shop, tree));
    let disk = disk
        .in_shop(tree, tree)
        .in_shop("/work/trees/one/inner", tree);
    let list = listing(&[from(None, named)], &projects, &in_a_tree, &disk).list;
    assert_eq!(
        folders(&list, inner.project),
        [("/work/trees/one/inner", true, Some(tree))]
    );
    assert_eq!(
        there("/work/trees/one/inner", tree, tree).answers(&list, &none),
        None
    );
}

/// A form with one folder in two projects is none, so a list that named one so could not be confirmed.
#[test]
fn a_folder_that_the_files_of_two_projects_name_stands_with_the_first_of_them() {
    let (shop, tools) = (at(2, "shop"), at(3, "tools"));
    let projects = [shop.clone(), tools.clone()];
    let names_all = |project| {
        [
            names(project, None, "/work/shop"),
            names(project, None, "/work/to-come"),
            names(project, Some("laptop"), "/work/shop"),
        ]
    };
    let disk = Disk::of(&["/work/shop"]).with("/link/shop", "/work/shop", None);
    let rules = [from(None, rule("tests", yes("cargo*")))];
    for (first, other) in [(&shop, &tools), (&tools, &shop)] {
        let mut declared = names_all(first.project).to_vec();
        declared.push(names(other.project, None, "/link/shop"));
        declared.extend(names_all(other.project));
        let list = listing(&rules, &projects, &declared, &disk).list;
        assert_eq!(
            folders(&list, first.project),
            [
                ("/work/shop", true, None),
                (&to_come("to-come"), false, None),
                ("/work/shop", false, None),
            ]
        );
        assert_eq!(
            folders(&list, other.project),
            [],
            "one folder stands with two projects"
        );
        assert!(form::reads(&list), "nobody could confirm {list:?}");
    }
}

/// The file of one project names the folder in which the file of another one stands. The person is
/// shown the folder with the one whose file is there. A session that takes that file away puts the folder
/// to the other project, whose rule it has not confirmed there.
#[test]
fn a_folder_stands_with_the_project_whose_file_stands_in_it_and_its_rules_alone_answer_there() {
    let (shop, tool) = (at(2, "shop"), at(3, "tool"));
    let named = Spelled {
        names: vec!["shop".to_owned()],
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let rules = [from(None, named)];
    let none = BTreeMap::new();
    // The file names the folder by its path, or by a link that leads to it.
    for name in ["/work/tool", "/link/tool"] {
        let disk = Disk::of(&["/work/shop", "/work/tool"]).with("/link/tool", "/work/tool", None);
        let outer = claim(Some("/work/shop"), shop.project, "shop", &[name]);
        let inner = declares(&tool, "/work/tool");
        let both = [shop.clone(), tool.clone()];
        for (projects, order) in [
            (&both[..], [outer.clone(), inner.clone()]),
            (&both[..], [inner.clone(), outer.clone()]),
            // The tree leaves the one out whose file stands there.
            (&both[..1], [outer.clone(), inner.clone()]),
        ] {
            let list = listing(&rules, projects, &order, &disk).list;
            assert_eq!(folders(&list, shop.project), [("/work/shop", true, None)]);
            if projects.len() == 2 {
                assert_eq!(folders(&list, tool.project), [("/work/tool", true, None)]);
            }
            let asks = |filed: u8, claims: &[Claim], projects: &[ProjectAt]| {
                let session = Session {
                    projects: projects.to_vec(),
                    claims: claims.to_vec(),
                    ..Session::new(filed, "/work/tool/src", "/work/tool")
                };
                assert_eq!(
                    session.answers_over(&list, &none, &disk),
                    None,
                    "a folder of two projects is answered, or by the one whose file only names it: {claims:?}"
                );
            };
            asks(2, &order, projects);
            asks(3, &order, projects);
            asks(2, std::slice::from_ref(&outer), &both[..1]);
            let own = Session {
                projects: projects.to_vec(),
                claims: order.to_vec(),
                ..Session::new(2, "/work/shop/src", "/work/shop")
            };
            assert_eq!(own.answers_over(&list, &none, &disk), Some(shop.project));
        }
    }
}

/// A folder in a worktree that stands with the checkout of its project is not listed. Where the file of
/// another project names it, the list does not give it to that one either: the person would confirm its
/// rules for a folder whose own file says another project, and they would answer there with nothing edited.
#[test]
fn a_folder_of_a_worktree_that_another_project_names_is_listed_with_neither() {
    let (shop, tool) = (at(2, "shop"), at(3, "tool"));
    let projects = [shop.clone(), tool.clone()];
    let named = Spelled {
        names: vec!["tool".to_owned()],
        holds_in: within(std::slice::from_ref(&tool)),
        ..rule("tests", yes("cargo*"))
    };
    let none = BTreeMap::new();
    let tree = "/work/trees/one";
    let disk = Disk::of(&["/work/tool"])
        .in_shop("/work/shop", "/work/shop")
        .in_shop(tree, tree)
        .with("/link/one", tree, Some(of_shop(tree)));
    let own = [declares(&shop, "/work/shop"), declares(&shop, tree)];
    let session = |filed: u8, claims: &[Claim]| Session {
        projects: projects.to_vec(),
        claims: claims.to_vec(),
        ..Session::new(filed, "/work/trees/one/src", tree).in_checkout(tree)
    };
    for (rule, name) in [
        (named.clone(), tree),
        (named, "/link/one"),
        (rule("all", yes("make*")), tree),
    ] {
        let everywhere = rule.holds_in == Reach::Everywhere;
        let other = claim(Some("/work/tool"), tool.project, "tool", &[name]);
        let first = [std::slice::from_ref(&other), &own[..]].concat();
        let last = [&own[..], std::slice::from_ref(&other)].concat();
        for claims in [first, last] {
            let list = listing(&[from(None, rule.clone())], &projects, &claims, &disk).list;
            assert_eq!(
                folders(&list, tool.project),
                [("/work/tool", true, None)],
                "the folder of a worktree whose file says another project is listed with the one that names it"
            );
            assert_eq!(folders(&list, shop.project), [("/work/shop", true, None)]);
            let answers =
                |filed, claims: &[Claim]| session(filed, claims).answers_over(&list, &none, &disk);
            assert_eq!(answers(2, &own), Some(shop.project), "the premise");
            for filed in [2, 3] {
                assert_eq!(answers(filed, &claims), None, "as it is, {everywhere}");
            }
            // A session takes the file in the worktree away, and the files put the folder to the other one.
            let gone = [own[0].clone(), other.clone()];
            assert_eq!(answers(3, &gone), None, "its file is gone, {everywhere}");
        }
    }
}

/// The rules of a file go with its project: nobody could confirm a rule of a project that the list does
/// not name.
#[test]
fn a_rule_of_the_file_of_a_project_that_the_tree_leaves_out_is_none_of_the_list() {
    let shop = at(2, "shop");
    let disk = Disk::of(&["/work/shop", "/work/left"]);
    let own =
        |project: ProjectId, checkout| from(Some(checkout), of_project(project, "own", ask("rm*")));
    let rules = [
        own(project(9), "/work/left"),
        own(shop.project, "/work/shop"),
        from(None, rule("tests", yes("cargo*"))),
    ];
    let claims = [
        declares(&at(9, "nine"), "/work/left"),
        declares(&shop, "/work/shop"),
    ];
    let said = listing(&rules, std::slice::from_ref(&shop), &claims, &disk);
    let of: Vec<Option<ProjectId>> = said.list.rules.iter().map(|rule| rule.project).collect();
    assert_eq!(of, [Some(shop.project), None]);
    assert_eq!(said.lines.len(), 2);
}

/// The project `clients` in `/work`, `shop` below it in `/work/shop` and `part` below that in
/// `/work/shop/part`, as the person confirmed them. The last two lie in one git repository.
fn confirmed() -> List {
    let part = ProjectAt {
        parent: Some(project(2)),
        ..at(3, "clients/shop/part")
    };
    let mut list = over(&three(), &[at(1, "clients"), at(2, "clients/shop"), part]);
    let folders = ["/work", "/work/shop", "/work/shop/part"];
    for (project, folder) in list.projects.iter_mut().zip(folders) {
        project.folders[0].folder = folder.to_owned();
        project.folders[0].repository =
            (folder == "/work/shop/part").then(|| of_shop("/work/shop"));
    }
    list
}

/// The projects of the tree, as they were confirmed.
fn tree() -> Vec<ProjectAt> {
    let projects = confirmed().projects;
    projects.into_iter().map(|one| one.at).collect()
}

/// A session of a run of the project `run` in `folder`, whose nearest folder that declares a project
/// is `declares`.
struct Session {
    run: Option<u8>,
    folder: &'static str,
    declares: Option<(&'static str, u8)>,
    /// The checkouts in which the folder lies, the nearest first.
    checkouts: Vec<Repository>,
    /// Each `.git` that is nearer than those and that its repository does not know.
    unknown: Vec<Git>,
    projects: Vec<ProjectAt>,
    claims: Vec<Claim>,
}

impl Session {
    fn new(run: u8, folder: &'static str, declares: &'static str) -> Self {
        Self {
            run: Some(run),
            folder,
            declares: Some((declares, run)),
            checkouts: Vec::new(),
            unknown: Vec::new(),
            projects: tree(),
            claims: Vec::new(),
        }
    }

    /// In the checkout `checkout` of the repository of `/work/shop`.
    fn in_checkout(self, checkout: &str) -> Self {
        Self {
            checkouts: vec![of_shop(checkout)],
            ..self
        }
    }

    /// The project in which the rules of `confirmed` answer it, where each of its folders stands as it
    /// was confirmed.
    fn answers(&self, confirmed: &List, stopped: &BTreeMap<ProjectId, Stop>) -> Option<ProjectId> {
        self.answers_over(confirmed, stopped, &as_confirmed(confirmed))
    }

    /// The same over the folders of `disk`.
    fn answers_over(
        &self,
        confirmed: &List,
        stopped: &BTreeMap<ProjectId, Stop>,
        disk: &Disk,
    ) -> Option<ProjectId> {
        let at = Where {
            folder: self.folder.into(),
            declares: (self.declares).map(|(folder, of)| (folder.into(), project(of))),
            gits: (self.unknown.iter().cloned())
                .chain(self.checkouts.iter().map(|of| Git::Both(stands(of))))
                .collect(),
        };
        let asked = (project(self.run?), &at);
        let found = |path: &Path| disk.found(path);
        let given = Given::new(confirmed, &self.claims, &found);
        place::of(confirmed, stopped, (&self.projects, &given), asked, &found)
    }
}

/// The folders of `list` that stand on this node, each in the repository that the list gives for it.
fn as_confirmed(list: &List) -> Disk {
    let folders = list.projects.iter().flat_map(|one| &one.folders);
    let here = folders.filter(|one| one.node.is_none() && one.stands);
    here.fold(Disk::default(), |disk, one| {
        let path = one.folder.as_str();
        let own = || git(&format!("{path}/.git"), path);
        disk.with(path, path, Some(one.repository.clone().unwrap_or_else(own)))
    })
}

/// The project in which a rule answers a session, where nothing is stopped.
fn answered(session: &Session) -> Option<ProjectId> {
    session.answers(&confirmed(), &BTreeMap::new())
}

#[test]
fn a_rule_answers_where_the_run_the_files_and_the_person_name_one_project() {
    for (folder, declares, of) in [
        ("/work/shop", "/work/shop", 2),
        ("/work/shop/crates/one", "/work/shop", 2),
        ("/work/shop/part/src", "/work/shop/part", 3),
        ("/work/tools", "/work", 1),
    ] {
        let session = Session::new(of, folder, declares);
        assert_eq!(answered(&session), Some(project(of)), "{folder}");
        let session = session.in_checkout("/work/shop");
        assert_eq!(answered(&session), Some(project(of)), "{folder}");
    }
}

/// Each of these is a way in which a file that a session can write changes what the folder is.
#[test]
fn a_rule_answers_nothing_where_one_of_the_three_names_another_project() {
    let shop = || Session::new(2, "/work/shop", "/work/shop");
    let asks = |why: &str, session: Session| {
        assert_eq!(
            answered(&session),
            None,
            "{why}: a rule answers a session, though the run, the files and the confirmation do not name one project with the same ones above it"
        );
    };
    asks(
        "a folder elsewhere that writes the id of the project into its file",
        Session::new(2, "/elsewhere", "/elsewhere"),
    );
    asks(
        "a run of another project, as one that was filed under another state of the files",
        Session {
            run: Some(1),
            ..shop()
        },
    );
    asks(
        "a run of no project",
        Session {
            run: None,
            ..shop()
        },
    );
    asks(
        "the files put the folder under another project now",
        Session {
            declares: Some(("/work/shop", 1)),
            ..shop()
        },
    );
    asks(
        "run and files agree on a project that is not the confirmed one",
        Session::new(1, "/work/shop", "/work/shop"),
    );
    asks(
        "its project file does not load, or the tree leaves the project out",
        Session {
            declares: None,
            ..shop()
        },
    );
    let under = |above: u8, of: ProjectAt| ProjectAt {
        parent: Some(project(above)),
        ..of
    };
    let [clients, own, part] = <[ProjectAt; 3]>::try_from(tree()).expect("three projects");
    let another_name = under(1, at(2, "clients/shop-2"));
    for (why, projects) in [
        (
            "the project dropped the one above it",
            vec![clients.clone(), at(2, "shop")],
        ),
        (
            "a new project took the path of the one above it",
            vec![at(9, "clients"), under(9, own.clone())],
        ),
        (
            "the project took another name",
            vec![clients.clone(), another_name],
        ),
        (
            "the project took the name of another one, which took its own",
            vec![
                clients.clone(),
                under(1, at(2, "clients/web")),
                under(1, at(4, "clients/shop")),
            ],
        ),
        (
            "the one above it took another name",
            vec![at(1, "customers"), under(1, at(2, "customers/shop"))],
        ),
        ("the tree does not hold the one above it", vec![own.clone()]),
        ("the tree does not hold the project", vec![clients.clone()]),
    ] {
        asks(why, Session { projects, ..shop() });
    }
    let nested = |projects| Session {
        projects,
        ..Session::new(3, "/work/shop/part", "/work/shop/part")
    };
    asks(
        "the top of the confirmed projects came under another one",
        nested(vec![under(9, clients.clone()), own.clone(), part.clone()]),
    );
    asks(
        "the top of the confirmed projects took another name",
        nested(vec![at(1, "customers"), own, part]),
    );
    asks(
        "the file of a nested project is gone, so the one around it would count",
        Session::new(2, "/work/shop/part", "/work/shop"),
    );
    asks(
        "a new project in a folder of a confirmed one",
        Session::new(2, "/work/shop/new", "/work/shop/new"),
    );
    asks(
        "a folder whose name only begins as the confirmed one",
        Session::new(2, "/work/shop-two", "/work/shop-two"),
    );
}

#[test]
fn a_folder_that_did_not_stand_or_that_two_projects_name_is_answered_by_no_rule() {
    let session = Session::new(2, "/work/shop", "/work/shop");
    let mut absent = confirmed();
    absent.projects[1].folders[0].stands = false;
    let mut away = confirmed();
    away.projects[1].folders[0].node = Some("laptop".parse().expect("a name"));
    let mut two = confirmed();
    two.projects[0].folders[0].folder = "/work/shop".to_owned();
    let mut after = confirmed();
    let mut another = after.projects[1].clone();
    another.at.project = project(9);
    after.projects.push(another);
    for (why, list) in [
        ("no folder stood there at the confirmation", absent),
        ("it is a folder of another node", away),
        ("the list names another project for it first", two),
        ("the list names another project for it as well", after),
    ] {
        assert_eq!(session.answers(&list, &BTreeMap::new()), None, "{why}");
    }
    // A folder of the list that did not stand is one of its project all the same, where it comes.
    let mut absent = confirmed();
    absent.projects[2].folders[0].stands = false;
    let part = Session::new(2, "/work/shop/part/src", "/work/shop");
    assert_eq!(
        part.answers(&absent, &BTreeMap::new()),
        None,
        "the folder of a project that came since is answered by a rule of the project around it"
    );
}

/// The files of two projects give one folder. Whoever takes one of them away decides whose it is, so no
/// rule answers there.
#[test]
fn a_folder_that_the_files_of_two_projects_give_now_is_answered_by_no_rule() {
    let own = claim(None, project(2), "clients/shop", &["/work/shop"]);
    let link = |disk: Disk| disk.with("/link", "/work/shop", None);
    let answers = |others: &[Claim]| {
        let mut claims = vec![own.clone()];
        claims.extend(others.iter().cloned());
        let session = Session {
            claims,
            ..Session::new(2, "/work/shop/src", "/work/shop")
        };
        let list = confirmed();
        let said = session.answers_over(&list, &BTreeMap::new(), &link(as_confirmed(&list)));
        said.is_some()
    };
    assert!(answers(&[]), "the premise");
    assert!(
        answers(&[declares(&at(2, "clients/shop"), "/work/shop")]),
        "one project"
    );
    for (why, other) in [
        ("it stands in it", declares(&at(9, "nine"), "/work/shop")),
        ("it names it", names(project(9), None, "/work/shop")),
        ("it names it by a link", names(project(9), None, "/link")),
        ("it stands behind a link", declares(&at(9, "nine"), "/link")),
    ] {
        assert!(!answers(std::slice::from_ref(&other)), "{why}");
    }
    let away = names(project(9), Some("laptop"), "/work/shop");
    assert!(answers(&[away, declares(&at(9, "nine"), "/work/shop/new")]));
}

/// A worktree is answered by the confirmation of the folder whose place it takes, so what is open about
/// that one is open about it.
#[test]
fn a_folder_of_a_worktree_asks_where_the_one_with_which_it_stands_is_of_two_projects() {
    let there = "/work/trees/one/part";
    let session = |others: &[Claim]| {
        let mut claims = vec![
            declares(&at(3, "clients/shop/part"), there),
            declares(&at(3, "clients/shop/part"), "/work/shop/part"),
        ];
        claims.extend(others.iter().cloned());
        let session = Session {
            claims,
            ..Session::new(3, there, there).in_checkout("/work/trees/one")
        };
        answered(&session)
    };
    assert_eq!(session(&[]), Some(project(3)), "the premise");
    for folder in [there, "/work/shop/part"] {
        let other = names(project(2), None, folder);
        assert_eq!(session(&[other]), None, "{folder}");
    }
    let beside = names(project(2), None, "/work/trees/two/part");
    assert_eq!(session(&[beside]), Some(project(3)));
}

/// The person names a folder of another node by that node, and one of the same path may stand on this one.
#[test]
fn a_folder_of_another_node_is_not_looked_for_on_this_one() {
    let shop = at(2, "shop");
    let away = names(shop.project, Some("laptop"), "/linked");
    let disk = Disk::default().with("/linked", "/work/shop", None);
    let rules = [from(None, rule("tests", yes("cargo*")))];
    let list = listing(&rules, std::slice::from_ref(&shop), &[away], &disk).list;
    let folder = &list.projects[0].folders[0];
    assert_eq!(
        (folder.folder.as_str(), folder.stands),
        ("/linked", false),
        "the person is shown a folder of this node for one of another"
    );
    assert!(folder.node.is_some());
}

/// No build makes such a list, and one that is read is judged to its end all the same.
#[test]
fn a_list_whose_projects_stand_in_a_circle_or_without_the_one_above_answers_nothing() {
    let mut circle = confirmed();
    circle.projects[0].at.parent = Some(project(2));
    let mut without = confirmed();
    without.projects.remove(0);
    for (list, why) in [(circle, "in a circle"), (without, "without the one above")] {
        assert_eq!(list.upwards(project(2)), None, "{why}");
        let projects: Vec<ProjectAt> = list.projects.iter().map(|one| one.at.clone()).collect();
        let session = Session {
            projects,
            ..Session::new(2, "/work/shop", "/work/shop")
        };
        assert_eq!(session.answers(&list, &BTreeMap::new()), None, "{why}");
        let said = held(&list, &now(list.clone()));
        let Scope::Only(held) = scope(&said, "tests") else {
            panic!("a rule that answers holds in named projects alone");
        };
        assert!(!held.contains(&project(2)), "{why}: {held:?}");
    }
}

#[test]
fn nothing_answers_in_a_stopped_project_and_under_one() {
    let part = Session::new(3, "/work/shop/part", "/work/shop/part");
    let top = Session::new(1, "/work", "/work");
    for of in [1, 2, 3] {
        let stopped = BTreeMap::from([(project(of), Stop::default())]);
        assert_eq!(part.answers(&confirmed(), &stopped), None, "{of}");
        let there = top.answers(&confirmed(), &stopped);
        assert_eq!(there.is_some(), of != 1, "{of}");
    }
}

#[test]
fn a_worktree_is_judged_by_the_same_place_in_the_folder_with_which_it_stands() {
    let worktree =
        |folder, declares| Session::new(2, folder, declares).in_checkout("/work/trees/one");
    let whole = worktree("/work/trees/one/crates", "/work/trees/one");
    assert_eq!(answered(&whole), Some(project(2)));
    // A worktree that lies in the checkout itself is no place of the checkout.
    let within = Session::new(2, "/work/shop/.trees/one", "/work/shop/.trees/one")
        .in_checkout("/work/shop/.trees/one");
    assert_eq!(answered(&within), Some(project(2)));
    let nested = Session {
        run: Some(3),
        declares: Some(("/work/trees/one/part", 3)),
        ..worktree("/work/trees/one/part", "")
    };
    assert_eq!(answered(&nested), Some(project(3)));

    let asks = |why: &str, session: Session| assert_eq!(answered(&session), None, "{why}");
    asks(
        "its links do not agree",
        Session {
            checkouts: Vec::new(),
            ..worktree("/work/trees/one", "/work/trees/one")
        },
    );
    asks(
        "the file of the nested project is gone in the worktree alone",
        worktree("/work/trees/one/part", "/work/trees/one"),
    );
    asks(
        "the worktree has no project file, so a folder around it would count",
        Session {
            declares: Some(("/work", 1)),
            run: Some(1),
            ..worktree("/work/trees/one", "")
        },
    );
    asks(
        "the same in a worktree that lies in the checkout, which would count",
        Session::new(2, "/work/shop/.trees/one/part", "/work/shop")
            .in_checkout("/work/shop/.trees/one"),
    );
    asks(
        "a worktree of another repository",
        Session {
            checkouts: vec![git("/elsewhere/.git", "/work/trees/one")],
            ..worktree("/work/trees/one", "/work/trees/one")
        },
    );
    asks(
        "the checkout that holds the repository, of which no folder was confirmed",
        Session {
            checkouts: vec![git("/work/trees/one/.git", "/work/trees/one")],
            ..worktree("/work/trees/one", "/work/trees/one")
        },
    );
}

/// A session can make a repository in any folder. One that it makes inside a worktree hides neither the
/// worktree nor a project that is missed there, and it leaves the folder around it where it stands.
#[test]
fn a_repository_made_inside_a_worktree_hides_nothing_of_it() {
    let own = |folder: &str| git(&format!("{folder}/.git"), folder);
    let inside = "/work/shop/.trees/one";
    let hidden = |made: &str, folder| Session {
        checkouts: vec![own(made), of_shop(inside), of_shop("/work/shop")],
        ..Session::new(2, folder, "/work/shop")
    };
    for made in ["part/src", "part"] {
        let session = hidden(
            &format!("{inside}/{made}"),
            "/work/shop/.trees/one/part/src",
        );
        assert_eq!(
            answered(&session),
            None,
            "a session takes the file of a nested project out of its worktree, makes a repository in {made}, and is answered by the rules of the project around it"
        );
    }
    // A worktree in the worktree of another repository is one that hides nothing either.
    let twice = Session {
        checkouts: vec![
            git("/elsewhere/.git", "/work/shop/.trees/one/part/src"),
            of_shop(inside),
        ],
        ..Session::new(2, "/work/shop/.trees/one/part/src", "/work/shop")
    };
    assert_eq!(answered(&twice), None);

    let within = |run, made: &str, folder, declares| Session {
        checkouts: vec![own(made), of_shop("/work/trees/one")],
        ..Session::new(run, folder, declares)
    };
    let below = "/work/trees/one/crates/x";
    let around = within(2, below, "/work/trees/one/crates/x", "/work/trees/one");
    assert_eq!(answered(&around), Some(project(2)), "as in the checkout");
    let part = "/work/trees/one/part";
    let copy = within(3, part, "/work/trees/one/part", "/work/trees/one/part");
    assert_eq!(answered(&copy), None, "it is no copy of the confirmed one");
    let unread = Session {
        unknown: vec![Git::None(part.into())],
        ..Session::new(3, part, part).in_checkout("/work/trees/one")
    };
    assert_eq!(answered(&unread), None, "nobody can tell what stands there");
}

/// To ask, the worktree's own side is enough. Whatever becomes of its repository or of the confirmed folder,
/// a worktree of which the project file is gone is none of the project around it.
#[test]
fn a_worktree_that_its_repository_does_not_know_is_none_of_the_project_around_it() {
    let inside = "/work/shop/.trees/one";
    let named = |names: &str| Git::own(Path::new(inside), Path::new(names));
    let kept = "/work/shop/.git/worktrees/one";
    assert_eq!(named(kept), Git::Own(of_shop(inside)));
    let session = |unknown: Vec<Git>, folder| Session {
        unknown,
        ..Session::new(2, folder, "/work/shop").in_checkout("/work/shop")
    };
    let part = "/work/shop/.trees/one/part/src";
    for (why, gits) in [
        ("the repository keeps none of it", vec![named(kept)]),
        (
            "it names the repository itself",
            vec![named("/work/shop/.git")],
        ),
        (
            "a session wrote another one below it",
            vec![
                Git::None("/work/shop/.trees/one/part/src".into()),
                Git::own(
                    Path::new("/work/shop/.trees/one/part"),
                    Path::new("/elsewhere/.git/worktrees/one"),
                ),
                named(kept),
            ],
        ),
    ] {
        let session = session(gits, part);
        assert_eq!(answered(&session), None, "{why}");
    }
    // The whole of it is one more copy of the folder around it, so it is asked about as well.
    let whole = session(vec![named(kept)], "/work/shop/.trees/one/crates");
    assert_eq!(answered(&whole), None, "its project file is gone");

    // What names no listed folder takes nothing away: a module of the repository, and a worktree of
    // another one.
    for names in [
        "/work/shop/.git/modules/one",
        "/elsewhere/.git/worktrees/one",
    ] {
        let session = session(vec![named(names)], part);
        assert_eq!(answered(&session), Some(project(2)), "{names}");
    }
    let unread = session(vec![Git::None(inside.into())], part);
    assert_eq!(answered(&unread), Some(project(2)), "it names none");

    // With its project file it is known by nobody, and no confirmed folder stands for it.
    let there = Session {
        unknown: vec![named(kept)],
        ..Session::new(2, inside, inside)
    };
    assert_eq!(answered(&there), None, "one side alone answers");
}

/// A worktree of a confirmed project in the folder of another one, whose own file is gone.
#[test]
fn a_worktree_in_the_folder_of_another_project_is_none_of_that_one() {
    let inside = "/work/tools/one";
    let gits = [
        ("both sides", vec![Git::Both(stands(&of_shop(inside)))]),
        ("its own side", vec![Git::Own(of_shop(inside))]),
    ];
    for (why, unknown) in gits {
        for folder in ["/work/tools/one", "/work/tools/one/crates"] {
            let session = Session {
                unknown: unknown.clone(),
                ..Session::new(1, folder, "/work")
            };
            assert_eq!(answered(&session), None, "{why}: {folder}");
        }
    }
    let beside = Session::new(1, "/work/tools/two", "/work");
    assert_eq!(answered(&beside), Some(project(1)), "the premise");
}

/// A file may name a folder that does not stand yet, through a link or in another case. Where it comes,
/// it is the folder of its project all the same, and none of the project around it.
#[test]
fn a_folder_that_was_to_come_is_known_by_where_it_stands_now() {
    let mut list = confirmed();
    let part = &mut list.projects[2].folders[0];
    (part.folder, part.stands, part.repository) = ("/link/Part".to_owned(), false, None);
    let session = Session::new(2, "/work/shop/part/src", "/work/shop");
    let none = BTreeMap::new();
    let before = as_confirmed(&list);
    assert_eq!(
        session.answers_over(&list, &none, &before),
        Some(project(2)),
        "the premise: nothing says that the two are one folder"
    );
    let real = "/work/shop/part";
    let itself = as_confirmed(&list).with("/link/Part", real, None);
    let above = as_confirmed(&list).with("/link", "/work/shop", None);
    assert_eq!(session.answers_over(&list, &none, &itself), None);
    let other = Session::new(2, "/work/shop/Part", "/work/shop");
    assert_eq!(
        other.answers_over(&list, &none, &above),
        None,
        "the link above it came, and the folder went again"
    );
    // Its own project is asked about it, since nobody confirmed what stands there.
    let own = Session::new(3, "/work/shop/part", "/work/shop/part");
    assert_eq!(own.answers_over(&list, &none, &itself), None);
}

/// The list holds each project with a folder inside one of a rule's, also where the folder does not
/// stand yet and its file names it through a link above it or in another case.
#[test]
fn a_folder_to_come_is_listed_by_the_part_of_it_that_stands() {
    let (shop, part) = (at(2, "shop"), at(3, "part"));
    let projects = [part.clone(), shop.clone()];
    let named = Spelled {
        holds_in: within(std::slice::from_ref(&shop)),
        ..rule("tests", yes("cargo*"))
    };
    let of_part = |shop_at: &str, part_at: &str, disk: &Disk| {
        let own = [shop.project, part.project];
        let [around, inside] = [shop_at, part_at].map(|folder| [folder]);
        let files = [
            claim(None, own[0], "", &around),
            claim(None, own[1], "", &inside),
        ];
        let said = listing(&[from(None, named.clone())], &projects, &files, disk);
        let folder = |one: &list::Project| PathBuf::from(&one.folders[0].folder);
        said.list.project(part.project).map(folder)
    };
    let disk = Disk::of(&["/work/shop"]).with("/link", "/work", None);
    let there = Some(PathBuf::from("/work/shop/new/part"));
    assert_eq!(of_part("/work/shop", "/link/shop/new/part", &disk), there);
    assert_eq!(of_part("/link/shop", "/work/shop/new/part", &disk), there);
    assert_eq!(of_part("/work/shop", "/link/shop-two/part", &disk), None);
    // Of two that both do not stand, the system is not there to say whether they are one name.
    let has_case = !cfg!(any(windows, target_os = "macos"));
    let other_case = of_part("/work/New", "/work/new/part", &disk);
    assert_eq!(other_case.is_none(), has_case);
}

/// A folder of the checkout may hold a repository of its own, which git leaves out of a worktree. What
/// a session writes at the same place there is no copy of it.
#[test]
fn a_worktree_does_not_hold_a_repository_inside_the_checkout_once_more() {
    let mut list = confirmed();
    list.projects[2].folders[0].repository = None;
    let session = Session::new(3, "/work/trees/one/part", "/work/trees/one/part")
        .in_checkout("/work/trees/one");
    assert_eq!(answered(&session), Some(project(3)), "the premise");
    assert_eq!(
        session.answers(&list, &BTreeMap::new()),
        None,
        "a session wrote the project of another repository into its worktree and is answered by its rules"
    );
}

/// The person confirmed a folder with its repository. What became of either since says nothing of a
/// worktree that a session adds to the one or the other.
#[test]
fn a_worktree_does_not_stand_with_a_folder_that_left_the_repository_of_the_list() {
    let (list, none) = (confirmed(), BTreeMap::new());
    let whole =
        Session::new(2, "/work/trees/one", "/work/trees/one").in_checkout("/work/trees/one");
    let nested = Session::new(3, "/work/trees/one/part", "/work/trees/one/part")
        .in_checkout("/work/trees/one");
    let part = "/work/shop/part";
    for (why, disk) in [
        (
            "it lies in none",
            Disk::default().with("/work/shop", "/work/shop", None),
        ),
        (
            "it lies in one that was made around it",
            Disk::default().with("/work/shop", "/work/shop", Some(git("/work/.git", "/work"))),
        ),
        (
            "it lies in another checkout of the repository",
            Disk::default().in_shop("/work/shop", "/work"),
        ),
        ("it is gone", Disk::default()),
        (
            "a link stands in its place",
            Disk::default().with("/work/shop", "/elsewhere", Some(of_shop("/work/shop"))),
        ),
    ] {
        let disk = disk.in_shop(part, "/work/shop");
        assert_eq!(
            whole.answers_over(&list, &none, &disk),
            None,
            "a worktree is answered by the confirmation of a folder that does not lie in its repository: {why}"
        );
        assert_eq!(
            nested.answers_over(&list, &none, &disk),
            Some(project(3)),
            "the folder of the nested project lies where it did"
        );
    }
    // A folder that lay in the repository of the one around it holds one of its own now.
    let own = Disk::default().in_shop("/work/shop", "/work/shop").with(
        part,
        part,
        Some(git("/work/shop/part/.git", part)),
    );
    assert_eq!(nested.answers_over(&list, &none, &own), None);
    assert_eq!(whole.answers_over(&list, &none, &own), Some(project(2)));
    // Or it is a worktree of the same one now, at another place of it than the person confirmed.
    let worktree = Disk::default()
        .in_shop("/work/shop", "/work/shop")
        .in_shop(part, part);
    assert_eq!(
        nested.answers_over(&list, &none, &worktree),
        None,
        "a worktree is answered by the confirmation of a folder that lies in another checkout by now"
    );
    // The confirmed folder is known by its path, whatever repository it lies in.
    let shop = Session::new(2, "/work/shop", "/work/shop");
    assert_eq!(shop.answers_over(&list, &none, &own), Some(project(2)));
}

/// The branch of a worktree may declare another project than the checkout, so that the person confirmed
/// the worktree itself. A project in one of its folders may still stand with the checkout alone.
#[test]
fn a_nested_project_that_goes_in_a_confirmed_worktree_does_not_fall_to_the_one_around_it() {
    let mut list = confirmed();
    let mut own = list.projects[0].folders[0].clone();
    own.folder = "/work/trees/one".to_owned();
    own.repository = Some(of_shop("/work/trees/one"));
    list.projects[0].folders.push(own);
    let none = BTreeMap::new();
    let there =
        |of, folder, declares| Session::new(of, folder, declares).in_checkout("/work/trees/one");
    let whole = there(1, "/work/trees/one/src", "/work/trees/one");
    assert_eq!(whole.answers(&list, &none), Some(project(1)));
    let nested = there(3, "/work/trees/one/part/src", "/work/trees/one/part");
    assert_eq!(nested.answers(&list, &none), Some(project(3)));
    let gone = there(1, "/work/trees/one/part/src", "/work/trees/one");
    assert_eq!(gone.answers(&list, &none), None);
}

/// The person confirmed one worktree of a bare repository, and every other one stands with it.
#[test]
fn a_worktree_of_a_repository_without_a_checkout_stands_with_the_one_that_was_confirmed() {
    let mut list = confirmed();
    let folder = &mut list.projects[1].folders[0];
    folder.folder = "/trees/a".to_owned();
    folder.repository = Some(git("/work/shop.git", "/trees/a"));
    let part = &mut list.projects[2].folders[0];
    part.folder = "/trees/a/part".to_owned();
    part.repository = Some(git("/work/shop.git", "/trees/a"));
    let of = |common: &str, run, folder, declares| Session {
        checkouts: vec![git(common, "/trees/b")],
        ..Session::new(run, folder, declares)
    };
    let none = BTreeMap::new();
    let whole = of("/work/shop.git", 2, "/trees/b/src", "/trees/b");
    assert_eq!(whole.answers(&list, &none), Some(project(2)));
    let nested = of("/work/shop.git", 3, "/trees/b/part/src", "/trees/b/part");
    assert_eq!(nested.answers(&list, &none), Some(project(3)));
    let missed = of("/work/shop.git", 2, "/trees/b/part", "/trees/b");
    assert_eq!(missed.answers(&list, &none), None, "the nested one is gone");
    let other = of("/work/other.git", 2, "/trees/b", "/trees/b");
    assert_eq!(other.answers(&list, &none), None);
    // The person confirmed the nested project alone, and a worktree writes its id at the top.
    list.projects[1].folders.clear();
    let nested = of("/work/shop.git", 3, "/trees/b/part/src", "/trees/b/part");
    assert_eq!(nested.answers(&list, &none), Some(project(3)));
    let whole = of("/work/shop.git", 3, "/trees/b/src", "/trees/b");
    assert_eq!(
        whole.answers(&list, &none),
        None,
        "a worktree that takes the id of a project in a folder of another one is answered as a whole"
    );
}

fn claim(checkout: Option<&str>, project: ProjectId, path: &str, folders: &[&str]) -> Claim {
    let folder = checkout.unwrap_or("/home/projects/kept");
    Claim {
        file: format!("{folder}/project.toml"),
        checkout: checkout.map(PathBuf::from),
        project,
        path: path.to_owned(),
        folders: (folders.iter())
            .map(|folder| (None, Folder::new(*folder).expect("a folder")))
            .collect(),
    }
}

/// What stops the projects of the confirmed list, each with the folder and the file.
fn stopped(claims: &[Claim], disk: &Disk) -> Vec<(ProjectId, Option<String>, Option<String>)> {
    stopped_with(claims, &[], disk)
}

/// The same with files that do not read.
fn stopped_with(
    claims: &[Claim],
    not_read: &[NotRead],
    disk: &Disk,
) -> Vec<(ProjectId, Option<String>, Option<String>)> {
    (stops(claims, not_read, disk).into_iter())
        .map(|(project, stop)| (project, stop.not_loaded, stop.claimed_by))
        .collect()
}

fn stops(claims: &[Claim], not_read: &[NotRead], disk: &Disk) -> BTreeMap<ProjectId, Stop> {
    let said = Said { claims, not_read };
    // One that does not load may stand all the same, as where what lies in it cannot be listed.
    let loads = |path: &Path| {
        let found = disk.0.get(&with_slashes(path));
        found.is_some_and(|found| Path::new(&found.real) == path)
    };
    place::stops(&confirmed(), said, &loads, &|path| disk.found(path))
}

/// The three folders of the confirmed projects.
const ALL: [&str; 3] = ["/work", "/work/shop", "/work/shop/part"];

#[test]
fn a_folder_that_does_not_load_stops_its_project_for_whatever_reason() {
    assert_eq!(stopped(&[], &Disk::of(&ALL)), []);
    let gone = |disk: &Disk| {
        let shop = Some("/work/shop".to_owned());
        assert_eq!(
            stopped(&[], disk),
            [(project(2), shop, None)],
            "a confirmed folder does not load and the rules go on. A rule that asks may stand in it"
        );
    };
    gone(&Disk::of(&[ALL[0], ALL[2]]));
    // A link stands in the place of the folder.
    gone(&Disk::of(&[ALL[0], ALL[2]]).with("/work/shop", "/elsewhere", None));
}

/// A rule that asks may stand in a file that nobody can read, and after a start of the daemon nobody
/// knows what it said before.
#[test]
fn a_file_that_does_not_read_stops_the_project_in_whose_folder_it_lies() {
    let disk = Disk::of(&["/work", "/work/shop/part", "/elsewhere"])
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let not_read = |lies_in: LiesIn| NotRead {
        file: "the file".to_owned(),
        lies_in,
    };
    let kept = |path: &str| not_read(LiesIn::Kept(path.to_owned()));
    let checkout = |path: &str| not_read(LiesIn::Checkout(path.into()));
    let ids_with = |claims: &[Claim], files: &[NotRead]| -> Vec<u8> {
        let stopped = stopped_with(claims, files, &disk);
        let named = |(_, file, by): &(ProjectId, Option<String>, Option<String>)| {
            (file.as_deref(), by.as_deref()) == (Some("the file"), None)
        };
        assert!(stopped.iter().all(named), "{stopped:?}");
        let of = |id: ProjectId| (1..4).find(|n| project(*n) == id).expect("a project");
        stopped.into_iter().map(|(id, _, _)| of(id)).collect()
    };
    let ids = |files: &[NotRead]| ids_with(&[], files);
    assert!(ids(&[]).is_empty());
    // The home keeps the file of the project at the top, whose folder there is no folder of the list.
    assert_eq!(ids(&[kept("clients")]), [1, 2, 3], "and all under it");
    assert_eq!(ids(&[kept("clients/shop/part")]), [3]);
    assert_eq!(ids(&[kept("")]), [1, 2, 3], "the folder of all of them");
    assert_eq!(ids(&[checkout("/work/shop")]), [2]);
    // Its folder does not load either then, and the file is what the person has to mend.
    let gone = Disk::of(&[ALL[0], ALL[2]]);
    let named = stopped_with(&[], &[checkout("/work/shop")], &gone);
    assert_eq!(named, [(project(2), Some("the file".to_owned()), None)]);
    assert_eq!(ids(&[checkout("/work/wt")]), [2], "a worktree of it");
    // A clone that nobody confirmed: its project file reads, and that of its rules does not.
    let clone = claim(Some("/elsewhere"), project(2), "clients/shop", &[]);
    assert_eq!(
        ids_with(&[clone], &[checkout("/elsewhere")]),
        [2],
        "a file of the project that nobody can read may hold a rule that asks"
    );
    for other in [
        kept("client"),
        kept("clients/shop-2"),
        checkout("/elsewhere"),
        checkout("/gone"),
        not_read(LiesIn::Home),
    ] {
        assert!(ids(std::slice::from_ref(&other)).is_empty(), "{other:?}");
    }
}

/// Each file here lies in a folder of its own and stands in no confirmed one. It makes the tree leave
/// a project out, or puts its folder under another one.
#[test]
fn a_file_from_elsewhere_that_claims_a_project_stops_it_and_is_named() {
    let own = [
        claim(Some("/work/shop"), project(2), "clients/shop", &[]),
        claim(None, project(1), "clients", &["/work"]),
    ];
    let disk = Disk::of(&[&ALL[..], &["/elsewhere"]].concat()).with("/link", "/work/shop", None);
    let with = |other: Claim| {
        let mut claims = own.to_vec();
        claims.insert(0, other);
        stopped(&claims, &disk)
    };
    assert_eq!(stopped(&own, &disk), [], "each project's own file");
    let by = Some("/elsewhere/project.toml".to_owned());
    let elsewhere = |project, path, folders| claim(Some("/elsewhere"), project, path, folders);
    for (why, other) in [
        ("its id", elsewhere(project(2), "clients/another", &[])),
        ("its path", elsewhere(project(9), "clients/shop", &[])),
        ("its folder", elsewhere(project(9), "nine", &["/work/shop"])),
        (
            "its folder by a link",
            elsewhere(project(9), "nine", &["/link"]),
        ),
    ] {
        assert_eq!(
            with(other),
            [(project(2), None, by.clone())],
            "a file from elsewhere claims {why}, and nothing says so"
        );
    }
    // Another clone of the project says the same, and is a folder that waits.
    let clone = elsewhere(project(2), "clients/shop", &[]);
    assert_eq!(with(clone), []);
    let beside = elsewhere(project(9), "nine", &["/work/other"]);
    assert_eq!(with(beside), []);
    // A file that a session puts into a folder which the project's file only names is none of its own.
    let within = claim(Some("/work"), project(9), "nine", &[]);
    let by = Some("/work/project.toml".to_owned());
    assert_eq!(
        with(within),
        [(project(1), None, by)],
        "a file in a folder that another file names for a project counts as the project's own"
    );
}

/// Two checkouts that give a project two places are an error of the later file. The person may have
/// written one of the two, whatever stops the project beside that.
#[test]
fn a_file_of_a_project_that_says_another_place_has_moved_it() {
    let disk = Disk::of(&[ALL[0], ALL[2], "/elsewhere"])
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let shop = |folder, project, path| claim(Some(folder), project, path, &[]);
    let as_it_was = |folder| shop(folder, project(2), "clients/shop");
    let moved = |claims: &[Claim]| -> Vec<ProjectId> {
        let moved = place::moved(&confirmed(), claims, &|path| disk.found(path));
        moved.into_iter().collect()
    };
    let changed = |folder| {
        [
            shop(folder, project(2), "clients/new-name"),
            shop(folder, project(9), "clients/shop"),
            shop(folder, project(9), "nine"),
        ]
    };
    for (one, other) in [("/work/shop", "/work/wt"), ("/work/wt", "/work/shop")] {
        for changed in changed(one) {
            for beside in [vec![], vec![as_it_was(other)]] {
                let claims = [std::slice::from_ref(&changed), &beside[..]].concat();
                assert_eq!(
                    moved(&claims),
                    [project(2)],
                    "a checkout of the project moved it, and nothing says so: {claims:?}"
                );
            }
        }
    }
    // A session writes what it wants in a folder of its own, and that is a move while no file says what was
    // confirmed.
    let [name, id, another] = changed("/elsewhere");
    for claim in [name, id] {
        let claims = [as_it_was("/work/shop"), claim.clone()];
        assert_eq!(
            moved(&claims),
            [],
            "a session lets the rules lapse: {claims:?}"
        );
        for claims in [vec![claim.clone()], vec![as_it_was("/work/wt"), claim]] {
            assert_eq!(moved(&claims), [project(2)], "{claims:?}");
        }
    }
    assert_eq!(moved(&[another]), [], "the project only went");
    // The folder is a confirmed one, whoever else names it.
    let named = claim(None, project(1), "clients", &["/work"]);
    let customers = shop("/work", project(1), "customers");
    assert_eq!(moved(&[named.clone(), customers]), [project(1)]);
    assert_eq!(moved(&[named]), []);
    let kept = claim(None, project(9), "clients", &[]);
    assert_eq!(moved(&[kept]), [project(1)]);
}

/// The person may rename a project, or a session does: what was confirmed is then another project,
/// and no other file is to blame.
#[test]
fn a_project_that_changed_its_own_file_is_claimed_by_nobody() {
    let disk = Disk::of(&[ALL[0], ALL[2]])
        .in_shop("/work/shop", "/work/shop")
        .in_shop("/work/wt", "/work/wt");
    let renamed = claim(Some("/work/shop"), project(2), "clients/new-name", &[]);
    assert_eq!(stopped(std::slice::from_ref(&renamed), &disk), []);
    // A kept project has no folder of its own in the list, and one file says what it is.
    let kept = claim(None, project(1), "customers", &[]);
    assert_eq!(stopped(&[kept], &disk), []);
    // One that names its folder and takes another id is the project's own file as well.
    let kept = claim(None, project(9), "clients", &["/work"]);
    assert_eq!(stopped(std::slice::from_ref(&kept), &disk), []);
    let by = Some(kept.file.clone());
    let mut away = claim(None, project(9), "nine", &["/work"]);
    away.folders[0].0 = Some("laptop".parse().expect("a name"));
    assert_eq!(
        stopped(&[away], &disk),
        [],
        "a folder of another node claims the one of the same path here"
    );
    let elsewhere = claim(None, project(9), "nine", &["/work"]);
    assert_eq!(
        stopped(&[elsewhere], &disk),
        [(project(1), None, by.clone())]
    );
    // Where a checkout of the project holds its file, one of the home claims it from elsewhere.
    let of_home = claim(None, project(9), "clients/shop", &[]);
    let own = claim(Some("/work/shop"), project(2), "clients/shop", &[]);
    assert_eq!(stopped(&[own, of_home], &disk), [(project(2), None, by)]);
    // Its own checkouts that disagree lie in confirmed folders, or stand with one.
    let own = claim(Some("/work/shop"), project(2), "clients/shop", &[]);
    let other = claim(Some("/work/wt"), project(2), "clients/new-name", &[]);
    let claims = [own, other];
    assert_eq!(stopped(&claims, &disk), []);
    // One that stands with a folder which left the repository lies elsewhere.
    let left = Disk::of(&ALL).in_shop("/work/wt", "/work/wt");
    let by = Some("/work/wt/project.toml".to_owned());
    assert_eq!(stopped(&claims, &left), [(project(2), None, by)]);
    let ids: BTreeSet<ProjectId> = (confirmed().projects.iter())
        .map(|one| one.at.project)
        .collect();
    assert_eq!(ids.len(), 3);
}
