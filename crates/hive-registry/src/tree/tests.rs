//! Tests of the line and of the seal, over project files held in memory.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use hive_core::handle::Handle;
use hive_core::id::ProjectId;
use hive_core::name::LandscapeName;
use hive_core::place::Folder;
use hive_core::strategy::config;
use proptest::prelude::*;

use super::line::{NotKnown, Work, line};
use super::seal::{Grants, HandleStep, List, content, grants, is_within};
use crate::file::{Files, Item, Memory, Root, Stamp};
use crate::kind::Kinds;
use crate::kinds::project::{HandlePattern, ProjectKind};
use crate::kinds::role::RoleKind;
use crate::problem::Problem;
use crate::registry::{Origin, Snapshot, load};

/// The text of the id of a project.
fn text_of(project: usize) -> String {
    format!("019af463-8f9b-7{project:03}-8203-040506070809")
}

/// The id of a project.
pub(super) fn id(project: usize) -> ProjectId {
    text_of(project)
        .parse()
        .unwrap_or_else(|_| panic!("{project} makes an id"))
}

/// In place of the text of a project file: there is none.
const NONE: &str = "none";

/// Loads a home and repositories. A file is the folder of its root, and its text. A folder that starts
/// with `projects/` is one that the home keeps. A root whose text is [`NONE`] has no project file. Each of
/// `trees` is a worktree, with its main checkout.
pub(super) fn loaded(files: &[(String, String)], trees: &[(&str, &str)]) -> Snapshot {
    let (memory, roots) = written(files, trees);
    load(&Kinds::new().with(ProjectKind), &roots, &memory)
}

/// The files and the roots of [`loaded`].
fn written(files: &[(String, String)], trees: &[(&str, &str)]) -> (Memory, Vec<Root>) {
    let memory = Memory::new();
    for (tree, main) in trees {
        let text = format!("gitdir: {main}/.git/worktrees/tree\n");
        memory.write(&PathBuf::from(tree).join(".git"), text.as_bytes());
        let head = PathBuf::from(main).join(".git/HEAD");
        memory.write(&head, b"ref: refs/heads/main\n");
    }
    let mut roots = vec![Root::Home(PathBuf::from("home"))];
    for (folder, text) in files {
        let at = if folder.starts_with("projects/") {
            PathBuf::from("home").join(folder)
        } else {
            roots.push(Root::Repository(PathBuf::from(folder)));
            PathBuf::from(folder).join(".hive")
        };
        if text != NONE {
            memory.write(&at.join("project.toml"), text.as_bytes());
        }
    }
    (memory, roots)
}

/// Files written by hand: the folder, the project whose id the file gives, and the rest of its text.
type Texts<'a> = Vec<(&'a str, usize, &'a str)>;
/// Worktrees, each with its main checkout.
type Trees<'a> = Vec<(&'a str, &'a str)>;

/// The snapshot of files written by hand: the folder, the project whose id the file gives, and the rest.
pub(super) fn world(files: &[(&str, usize, &str)]) -> Snapshot {
    world_with(files, &[])
}

/// The line by which a project file lists a folder.
fn listing(folder: &str) -> String {
    format!("[[workspace]]\npath = \"{folder}\"\n")
}

/// The same, with worktrees. The home lists the folder `/of/<project>` for each project that it keeps.
fn world_with(files: &[(&str, usize, &str)], trees: &[(&str, &str)]) -> Snapshot {
    let files: Vec<(String, String)> = files
        .iter()
        .map(|(folder, project, text)| {
            let text = match *text {
                NONE => NONE.to_owned(),
                text => format!("id = \"{}\"\n{text}", text_of(*project)),
            };
            let text = match folder.starts_with("projects/") {
                true => text + &listing(&format!("/of/{project}")),
                false => text,
            };
            ((*folder).to_owned(), text)
        })
        .collect();
    loaded(&files, trees)
}

/// The origin of a checkout.
pub(super) fn checkout(folder: &str) -> Origin {
    Origin::Root(Root::Repository(PathBuf::from(folder)))
}

fn folder(text: &str) -> Folder {
    Folder::new(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// What the work of a project in a folder is granted, where no project file stands there.
fn granted(snapshot: &Snapshot, project: usize, at: &str) -> Result<Grants, NotKnown> {
    let folder = &folder(at);
    let checkout = None;
    grants(snapshot, id(project), Work { folder, checkout })
}

/// What the work of a project in a folder may find.
fn found(snapshot: &Snapshot, project: usize, at: &str) -> Result<BTreeSet<ProjectId>, NotKnown> {
    let folder = &folder(at);
    let checkout = None;
    content(snapshot, id(project), Work { folder, checkout })
}

/// The folder that the home lists for a project of a test.
fn own(project: usize) -> String {
    format!("/of/{project}")
}

pub(super) fn handle(text: &str) -> Handle {
    Handle::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text} is a handle"))
}

pub(super) fn landscape(text: &str) -> LandscapeName {
    text.parse()
        .unwrap_or_else(|_| panic!("{text} names a landscape"))
}

/// What a project is granted, where its line is known.
fn known(snapshot: &Snapshot, project: usize) -> Grants {
    granted(snapshot, project, &own(project)).unwrap_or_else(|why| {
        panic!("project {project}: {why}: {:?}", snapshot.problems());
    })
}

const CLIENTS: &str = "[limits]\nhandles = [\"vault:shared/*\"]\nlandscapes = [\"own\"]\n";
const ACME: &str =
    "sealed = true\n[limits]\nhandles = [\"vault:acme/*\"]\nlandscapes = [\"acme\"]\n";

#[test]
fn a_sealed_project_and_what_lies_below_it_are_given_what_its_own_file_lists_and_nothing_from_above()
 {
    let snapshot = world(&[
        ("projects/clients", 1, CLIENTS),
        ("projects/clients/acme", 2, ACME),
        ("projects/clients/acme/shop", 3, ""),
        ("projects/clients/bare", 4, "sealed = true\n"),
        ("projects/clients/bare/site", 5, ""),
        ("projects/clients/open", 6, ""),
    ]);
    // The project, its seal, and whether it is given what `clients` lists and what `acme` lists.
    for (project, sealed_by, of_clients, of_acme) in [
        (1, None, true, false),
        (2, Some(2), false, true),
        (3, Some(2), false, true),
        (4, Some(4), false, false),
        (5, Some(4), false, false),
        (6, None, true, false),
    ] {
        let grants = known(&snapshot, project);
        assert_eq!(grants.sealed_by, sealed_by.map(id), "{project}");
        for (name, from, is_given) in [
            ("clients", ("vault:shared/key", "own"), of_clients),
            ("acme", ("vault:acme/key", "acme"), of_acme),
        ] {
            let (of_vault, place) = from;
            let case = format!("project {project} and what {name} lists");
            assert_eq!(grants.handle(&handle(of_vault)).is_ok(), is_given, "{case}");
            assert_eq!(
                grants.landscape(&landscape(place)).is_ok(),
                is_given,
                "{case}"
            );
        }
    }
}

#[test]
fn a_project_with_no_list_above_it_is_restricted_by_nothing() {
    let snapshot = world(&[("projects/shop", 1, "")]);
    let grants = known(&snapshot, 1);
    assert_eq!(grants.handle(&handle("vault:any/key")), Ok(()));
    assert_eq!(grants.landscape(&landscape("any")), Ok(()));
    let step = HandleStep {
        project: id(1),
        sealed: false,
        limit: None,
    };
    assert_eq!(grants.handle_line(), [step]);
}

#[test]
fn a_child_tightens_a_list_and_never_widens_it_and_the_nearest_file_that_refuses_is_named() {
    let snapshot = world(&[
        ("projects/top", 1, "[limits]\nhandles = [\"vault:top/*\"]\n"),
        (
            "projects/top/shop",
            2,
            "[limits]\nhandles = [\"vault:top/shop/*\", \"vault:else/*\"]\n",
        ),
    ]);
    let grants = known(&snapshot, 2);
    assert_eq!(grants.handle(&handle("vault:top/shop/key")), Ok(()));
    let refused = |text: &str| {
        let refused = grants.handle(&handle(text)).err();
        refused.map(|one| (one.project, one.file.replace('\\', "/"), one.list))
    };
    // The child does not list it.
    assert_eq!(
        refused("vault:top/key"),
        Some((
            id(2),
            "home/projects/top/shop/project.toml".to_owned(),
            List::Handles
        ))
    );
    // The child lists it, and the project above it does not.
    assert_eq!(
        refused("vault:else/key"),
        Some((
            id(1),
            "home/projects/top/project.toml".to_owned(),
            List::Handles
        ))
    );
}

/// A session can write the file of its own checkout. A seal that this file alone brings frees the work
/// of no list, and takes away what is not on the lists of that file.
#[test]
fn a_seal_that_one_checkout_alone_writes_gives_the_work_nothing_more() {
    let shop = "name = \"shop\"\nparent = \"top\"\n";
    let sealed =
        format!("{shop}sealed = true\n[limits]\nhandles = [\"vault:top/a/*\", \"vault:else/*\"]\n");
    let snapshot = world(&[
        ("projects/top", 1, "[limits]\nhandles = [\"vault:top/*\"]\n"),
        (
            "projects/top/shop",
            2,
            "[[workspace]]\npath = \"/work/tree\"\n",
        ),
        ("/work/shop", 2, shop),
        ("/work/tree", 2, sealed.as_str()),
    ]);
    let work = Work {
        folder: &folder("/work/tree"),
        checkout: Some(&checkout("/work/tree")),
    };
    let grants = grants(&snapshot, id(2), work);
    let grants = grants.unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(grants.sealed_by, Some(id(2)));
    assert_eq!(grants.handle(&handle("vault:top/a/key")), Ok(()));
    for refused in ["vault:else/key", "vault:top/b"] {
        assert!(grants.handle(&handle(refused)).is_err(), "{refused}");
    }
    let limit = HandlePattern::new("vault:top/a/*").map(|one| vec![one]);
    let step = HandleStep {
        project: id(2),
        sealed: true,
        limit,
    };
    assert_eq!(grants.handle_line(), [step]);
}

/// The seal of the home is the word of the person: it is enough to leave the lists above aside, whether a
/// repository says so too or not.
#[test]
fn the_seal_of_the_home_leaves_the_lists_above_it_aside() {
    for repository in ["", "sealed = true\n"] {
        let of_repository = format!("name = \"acme\"\nparent = \"clients\"\n{repository}");
        let snapshot = world(&[
            ("projects/clients", 1, CLIENTS),
            ("projects/clients/acme", 2, ACME),
            ("/work/acme", 2, of_repository.as_str()),
        ]);
        let grants = known(&snapshot, 2);
        assert_eq!(grants.sealed_by, Some(id(2)));
        // A repository that seals and has no list lets nothing through.
        let is_given = repository.is_empty();
        assert_eq!(grants.handle(&handle("vault:acme/key")).is_ok(), is_given);
        assert_eq!(grants.landscape(&landscape("acme")).is_ok(), is_given);
        assert!(grants.handle(&handle("vault:shared/key")).is_err());
    }
}

#[test]
fn a_line_that_the_files_do_not_give_without_a_doubt_hands_out_nothing() {
    let not_loaded = load(&Kinds::new().with(ProjectKind), &[], &Memory::new());
    let snapshot = world(&[
        ("shop", 1, "name = \"shop\"\n"),
        ("shop-tree", 1, "name = \"shop\"\n"),
        ("lost", 2, "name = \"lost\"\nparent = \"nowhere\"\n"),
        ("renamed", 3, "name = \"one\"\n"),
        ("projects/kept", 3, ""),
        ("projects/kept/below", 4, ""),
        ("broken", 5, "name = 5\n"),
        // Another project at the path of a kept one.
        ("projects/taken", 6, ""),
        ("taker", 7, "name = \"taken\"\n"),
    ]);
    let (broken, never) = (checkout("broken"), checkout("never-loaded"));
    for (snapshot, project, checkout, why) in [
        (&not_loaded, 1, None, NotKnown::NotLoaded),
        (&snapshot, 1, Some(&broken), NotKnown::OwnFile),
        (&snapshot, 1, Some(&never), NotKnown::OwnFile),
        (&snapshot, 1, Some(&Origin::Shipped), NotKnown::OwnFile),
        (&snapshot, 5, None, NotKnown::Undeclared),
        (&snapshot, 9, None, NotKnown::Undeclared),
        (&snapshot, 2, None, NotKnown::LeftOut),
        (&snapshot, 3, None, NotKnown::Disagree),
        (&snapshot, 4, None, NotKnown::Disagree),
        (&snapshot, 6, None, NotKnown::Disagree),
        (&snapshot, 1, None, NotKnown::NotKept),
    ] {
        assert!(!why.to_string().is_empty());
        let folder = &folder(&own(project));
        let work = Work { folder, checkout };
        let found = content(snapshot, id(project), work);
        assert_eq!(found.as_ref(), Err(&why), "{project}");
        let said = grants(snapshot, id(project), work);
        assert_eq!(said, Err(why), "project {project}");
    }
    // What is shown is read of a project that the home does not keep too.
    let of_shop = line(&snapshot, id(1));
    let of_shop = of_shop.unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(of_shop.len(), 1);
    assert_eq!(of_shop[0].files.len(), 2, "each checkout counts");
}

/// Two sealed clients and what a clone may say of them.
const LISTED: &str = "sealed = true\n[limits]\nhandles = [\"vault:acme/*\"]\nlandscapes = [\"acme\"]\n[[workspace]]\npath = \"/work/acme\"\n[[workspace]]\npath = \"/work/bare\"\n[[workspace]]\nnode = \"laptop\"\npath = \"/work/far\"\n";

/// Until the home keeps a project its work is given nothing, whatever a file of a repository says, and what
/// lies below it is given nothing either.
#[test]
fn a_project_that_the_home_does_not_keep_is_given_nothing_by_nobodys_word() {
    let claim = "name = \"clone\"\nparent = \"acme\"\n";
    let lists = "[limits]\nhandles = [\"vault:acme/a\", \"vault:else/*\"]\nlandscapes = [\"acme\", \"far\"]\n";
    let sealed = format!("{claim}sealed = true\n{lists}");
    let listing = format!("{claim}{lists}");
    for says in [claim, listing.as_str(), sealed.as_str()] {
        let clone = ("/work/clone", 2, says);
        let below = ("projects/acme/clone/below", 3, "");
        let snapshot = world(&[("projects/acme", 1, LISTED), clone, below]);
        for project in [2, 3] {
            let of = granted(&snapshot, project, &own(project));
            assert_eq!(of, Err(NotKnown::NotKept), "{project}: {says}");
        }
        let of_acme = found(&snapshot, 1, &own(1));
        assert_eq!(of_acme, Ok(BTreeSet::from([id(1)])), "{says}");
        // So is one that the home seals: it has its place by the word of the clone alone.
        let shut = ("projects/acme/clone/below", 3, "sealed = true\n");
        let snapshot = world(&[("projects/acme", 1, LISTED), clone, shut]);
        let of = granted(&snapshot, 3, &own(3));
        assert_eq!(of, Err(NotKnown::NotKept), "{says}");

        // Once the home keeps it, it is given what each list from it up to the seal holds.
        let kept = ("projects/acme/clone", 2, "");
        let snapshot = world(&[("projects/acme", 1, LISTED), clone, kept]);
        let grants = known(&snapshot, 2);
        let is = |text: &str| grants.handle(&handle(text)).is_ok();
        assert_eq!(is("vault:acme/b"), says == claim, "{says}");
        assert!(is("vault:acme/a") && !is("vault:else/a"), "{says}");
        assert!(grants.landscape(&landscape("acme")).is_ok(), "{says}");
        assert!(grants.landscape(&landscape("far")).is_err(), "{says}");
        let edge = if says == sealed { id(2) } else { id(1) };
        assert_eq!(grants.sealed_by, Some(edge), "{says}");
    }
}

/// The work of a kept project runs in a folder that the home lists for it, since anyone can copy an id and
/// a path, or take the file away once a run is filed.
#[test]
fn the_work_of_a_kept_project_runs_in_a_folder_that_the_home_lists() {
    let acme = "name = \"acme\"\n";
    let itself = acme.to_owned() + &listing("/work/copy");
    let snapshot = world_with(
        &[
            ("projects/acme", 1, LISTED),
            ("/work/acme", 1, acme),
            // A repository that lists its own folder. The home alone lists one.
            ("/work/copy", 1, itself.as_str()),
            ("/work/tree", 1, acme),
        ],
        &[("/work/tree", "/work/acme")],
    );
    for (at, said) in [
        ("/work/acme", None),
        ("/work/bare/src/deep", None),
        ("/work/bareness", Some(NotKnown::NotListed)),
        ("/work", Some(NotKnown::NotListed)),
        ("/work/copy", Some(NotKnown::NotListed)),
        // On another node.
        ("/work/far", Some(NotKnown::NotListed)),
        ("/work/bare/../copy", Some(NotKnown::NotListed)),
        // A worktree says itself whose it is, so it is not listed by that.
        ("/work/tree", Some(NotKnown::NotListed)),
    ] {
        assert_eq!(granted(&snapshot, 1, at).err(), said, "{at}");
        assert_eq!(found(&snapshot, 1, at).err(), said, "{at}");
    }
}

/// The home lists a folder for `clients` and one within it for the sealed `acme`, as a person does who
/// keeps the work of all clients in one folder. The deepest listing decides, whoever asks.
#[test]
fn the_deepest_folder_that_the_home_lists_says_whose_the_work_is() {
    let clients = CLIENTS.to_owned() + &listing("/clients");
    let acme = ACME.to_owned() + &listing("/clients/acme");
    let both = listing("/both") + &listing("/both/one");
    let clone = "name = \"clients\"\n";
    let snapshot = world(&[
        ("projects/clients", 1, clients.as_str()),
        ("projects/clients/acme", 2, acme.as_str()),
        ("projects/clients/open", 3, both.as_str()),
        ("projects/clients/acme/shop", 4, ""),
        ("projects/studio", 5, listing("/both").as_str()),
        // A client's checkout around the folders, and what a session of acme writes into its own.
        ("/clients", 1, clone),
        ("/clients/acme/x", 1, clone),
        // A session of clients writes the id of a project below it, to which a handle may be scoped.
        (
            "/clients/else/x",
            3,
            "name = \"open\"\nparent = \"clients\"\n",
        ),
    ]);
    let not = Some(NotKnown::NotListed);
    for (project, at, said) in [
        (1, "/clients/else", None),
        (1, "/clients/acme/x", not.clone()),
        (1, "/clients/acme", not.clone()),
        (2, "/clients/acme/x", None),
        // The seal lies between.
        (2, "/clients/else", not.clone()),
        (4, "/clients/else", not.clone()),
        // Nor does a project below that of the folder work there without a seal between.
        (3, "/clients/else", not.clone()),
        (3, "/clients/else/x", not.clone()),
        (1, "/clients/else/x", None),
        (4, "/clients/acme/x", not.clone()),
        (3, "/clients/acme/x", not.clone()),
        (5, "/clients/else", not),
        // One folder of two projects is nobody's, and a deeper one is.
        (3, "/both/one/two", None),
    ] {
        assert_eq!(
            granted(&snapshot, project, at).err(),
            said,
            "{project}: {at}"
        );
        assert_eq!(found(&snapshot, project, at).err(), said, "{project}: {at}");
    }
    for (project, at) in [(3, "/both/two"), (5, "/both")] {
        let said = granted(&snapshot, project, at);
        let Err(why @ NotKnown::ListedTwice(..)) = &said else {
            panic!("{project} in {at}: {said:?}");
        };
        let words = why.to_string().replace('\\', "/");
        for file in ["clients/open", "studio"] {
            let file = format!("home/projects/{file}/project.toml");
            assert!(words.contains(&file), "{words}");
        }
        assert_eq!(found(&snapshot, project, at).err().as_ref(), Some(why));
    }
    // A checkout that a project file stands in says nothing against that, on either side.
    let folder = &folder("/clients/acme/x");
    for around in ["/clients", "/clients/acme/x"] {
        let checkout = &checkout(around);
        let work = Work {
            folder,
            checkout: Some(checkout),
        };
        assert!(grants(&snapshot, id(2), work).is_ok(), "{around}");
        let of_clients = grants(&snapshot, id(1), work);
        assert_eq!(of_clients, Err(NotKnown::NotListed), "{around}");
    }
}

/// A file that did not load may seal its project, so nothing is known while it is known to be of it.
#[test]
fn a_file_of_the_project_that_did_not_load_refuses() {
    const BROKEN: &str = "name = 5\nsealed = true\n";
    let shop = "name = \"shop\"\n";
    let kept = ("projects/shop", 1, "");
    let below = ("projects/shop/below", 2, "");
    let tree = ("/work/tree", "/work/shop");
    let other = ("/work/other", "/work/shop");
    let listing = "[[workspace]]\npath = \"/work/clone\"\n";
    // The files beside `below`, the worktrees, and whether the two projects are known.
    let worlds: [(Texts<'_>, Trees<'_>, bool); 7] = [
        // The main checkout of a worktree that loads.
        (
            vec![kept, ("/work/shop", 1, BROKEN), ("/work/tree", 1, shop)],
            vec![tree],
            false,
        ),
        // A worktree of the main checkout that loads.
        (
            vec![kept, ("/work/shop", 1, shop), ("/work/tree", 1, BROKEN)],
            vec![tree],
            false,
        ),
        // Two worktrees of a main checkout that is not there.
        (
            vec![kept, ("/work/other", 1, shop), ("/work/tree", 1, BROKEN)],
            vec![tree, other],
            false,
        ),
        // A clone that the home lists.
        (
            vec![("projects/shop", 1, listing), ("/work/clone", 1, BROKEN)],
            vec![],
            false,
        ),
        // A folder that nothing ties to the project.
        (
            vec![kept, ("/work/shop", 1, shop), ("/work/clone", 1, BROKEN)],
            vec![],
            true,
        ),
        // Another project of the same repository, in a main checkout and in a worktree of it.
        (
            vec![kept, ("/work/shop/a", 1, shop), ("/work/shop/b", 1, BROKEN)],
            vec![tree],
            true,
        ),
        (
            vec![kept, ("/work/shop/a", 1, shop), ("/work/tree/b", 1, BROKEN)],
            vec![tree],
            true,
        ),
    ];
    for (mut files, trees, is_known) in worlds {
        files.push(below);
        let snapshot = world_with(&files, &trees);
        let said = (!is_known).then_some(NotKnown::OtherFile);
        for project in [1, 2] {
            let grants = granted(&snapshot, project, &own(project));
            assert_eq!(grants.err(), said, "{project} of {files:?}");
        }
    }
}

/// The folder of a kept project gives its path also where its file does not load, and another file may
/// claim that path meanwhile. The folders that it lists are not known, so no folder is anybody's.
#[test]
fn a_kept_file_that_did_not_load_refuses_every_project_and_is_named() {
    for claimed in [2, 9] {
        let snapshot = world(&[
            ("projects/clients", 1, CLIENTS),
            ("projects/clients/acme", 2, "sealed = 5\n"),
            (
                "/work/fake",
                claimed,
                "name = \"acme\"\nparent = \"clients\"\n",
            ),
            ("projects/clients/acme/shop", 3, ""),
            ("projects/studio", 4, ""),
        ]);
        for project in [1, 2, claimed, 3, 4] {
            let said = granted(&snapshot, project, &own(project));
            let Err(NotKnown::KeptFile(file)) = &said else {
                panic!("{project}: {said:?}");
            };
            let words = NotKnown::KeptFile(file.clone()).to_string();
            let named = words.replace('\\', "/");
            assert!(named.contains("home/projects/clients/acme/project.toml"));
            assert_eq!(
                found(&snapshot, project, &own(project)),
                said.map(|_| BTreeSet::new())
            );
        }
        // What is shown of the others is known.
        assert!(line(&snapshot, id(1)).is_ok() && line(&snapshot, id(4)).is_ok());
    }
}

/// Files of which one folder cannot be listed or one file cannot be read, as after a change of rights.
struct Shut(Memory, PathBuf);

impl Files for Shut {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        if folder == self.1 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        if file == self.1 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }
}

/// A file under another case is one that did not load, and so is one in a folder that nobody can list.
#[test]
fn a_file_that_nobody_can_read_or_that_is_misnamed_did_not_load() {
    let work = Work {
        folder: &folder("/work/shop"),
        checkout: Some(&checkout("/work/shop")),
    };
    let file = |folder: &str, text: &str| (folder.to_owned(), text.to_owned());
    let kept = format!("id = \"{}\"\n{}", text_of(1), listing("/work/shop"));
    let files = [file("projects/shop", &kept), file("/work/shop", NONE)];
    let said = |snapshot: &Snapshot| grants(snapshot, id(1), work).err();
    let kinds = Kinds::new().with(ProjectKind);

    let (memory, roots) = written(&files, &[]);
    assert_eq!(said(&load(&kinds, &roots, &memory)), None);
    let folder = PathBuf::from("/work/shop/.hive");
    memory.write(&folder.join("Project.toml"), b"sealed = true\n");
    let snapshot = load(&kinds, &roots, &memory);
    assert_eq!(said(&snapshot), Some(NotKnown::OwnFile));

    let (memory, roots) = written(&files, &[]);
    memory.write(&folder.join("project.toml"), b"sealed = true\n");
    let shut = Shut(memory, folder);
    let snapshot = load(&kinds, &roots, &shut);
    assert_eq!(said(&snapshot), Some(NotKnown::OwnFile));

    // A folder of the home that nobody can list may hold a project that lists a deeper folder.
    let (memory, roots) = written(&files, &[]);
    let hidden = Path::new("home")
        .join("projects")
        .join("shop")
        .join("hidden");
    memory.write(&hidden.join("project.toml"), b"sealed = true\n");
    let shut = Shut(memory, hidden);
    let said = granted(&load(&kinds, &roots, &shut), 1, "/work/shop").err();
    assert!(
        matches!(&said, Some(NotKnown::KeptFile(at)) if at.ends_with("hidden")),
        "{said:?}"
    );
    // So may the folder of the home itself.
    let (memory, roots) = written(&files, &[]);
    let shut = Shut(memory, PathBuf::from("home"));
    let snapshot = load(&kinds, &roots, &shut);
    let said = granted(&snapshot, 1, "/work/shop");
    assert_eq!(said.err(), Some(NotKnown::KeptFile("home".to_owned())));
    // A role is no project file: one that nobody can read lists nothing, and stops nobody.
    let (memory, roots) = written(&files, &[]);
    let role = Path::new("home")
        .join("projects")
        .join("shop")
        .join("roles");
    let role = role.join("reviewer.md");
    memory.write(&role, b"text");
    let snapshot = load(&kinds.with(RoleKind), &roots, &Shut(memory, role.clone()));
    let is_said = |one: &Problem| one.file == role.display().to_string();
    assert!(
        snapshot.problems().iter().any(is_said),
        "{:?}",
        snapshot.problems()
    );
    assert!(granted(&snapshot, 1, "/work/shop").is_ok());
}

#[test]
fn content_stays_behind_the_nearest_seal() {
    let snapshot = world(&[
        ("projects/clients", 1, ""),
        ("projects/clients/acme", 2, "sealed = true\n"),
        ("projects/clients/acme/shop", 3, ""),
        ("projects/clients/acme/inner", 4, "sealed = true\n"),
        ("projects/clients/borealis", 5, "sealed = true\n"),
        ("projects/studio", 6, ""),
        // Nobody kept these two, nor what one of them stands above.
        ("site", 7, "name = \"site\"\nparent = \"clients/acme\"\n"),
        ("tool", 8, "name = \"tool\"\n"),
        ("projects/tool/part", 9, ""),
        // Two below one project that no file declares.
        ("one", 10, "name = \"one\"\nparent = \"nowhere\"\n"),
        ("two", 11, "name = \"two\"\nparent = \"nowhere\"\n"),
    ]);
    let sides: [&[usize]; 4] = [&[1, 6], &[2, 3], &[4], &[5]];
    for side in sides {
        let expected: BTreeSet<ProjectId> = side.iter().map(|one| id(*one)).collect();
        for one in side {
            let found = found(&snapshot, *one, &own(*one));
            assert_eq!(found, Ok(expected.clone()), "{one}");
        }
    }
    for (project, why) in [
        (7, NotKnown::NotKept),
        (8, NotKnown::NotKept),
        (9, NotKnown::NotKept),
        (10, NotKnown::LeftOut),
        (11, NotKnown::LeftOut),
        (12, NotKnown::Undeclared),
    ] {
        let found = found(&snapshot, project, &own(project));
        assert_eq!(found, Err(why), "{project}");
    }
}

#[test]
fn a_pattern_is_within_another_where_that_one_covers_all_of_it() {
    let pattern = |text: &str| HandlePattern::new(text).unwrap_or_else(|| panic!("{text}"));
    for (inner, outer, is) in [
        ("vault:a/b", "vault:a/b", true),
        ("vault:a/b", "vault:a/*", true),
        ("vault:a/b/*", "vault:a/*", true),
        ("vault:a/*", "vault:a/*", true),
        ("vault:a/*", "vault:a/b/*", false),
        ("vault:a/*", "vault:a/b", false),
        ("vault:ab/c", "vault:a/*", false),
        ("vault:ab/*", "vault:a/*", false),
    ] {
        assert_eq!(
            is_within(&pattern(inner), &pattern(outer)),
            is,
            "{inner} in {outer}"
        );
    }
}

/// The lists that a drawn file takes its entries from, in any order.
const HANDLES: [&str; 6] = [
    "vault:a/*",
    "vault:a/b",
    "vault:a/b/*",
    "vault:a/b/c",
    "vault:a/d",
    "vault:e/*",
];
const LANDSCAPES: [&str; 3] = ["here", "near", "far"];
/// What is asked for.
const ASKED: [&str; 7] = [
    "vault:a/b",
    "vault:a/b/c",
    "vault:a/b/x",
    "vault:a/d",
    "vault:a/x",
    "vault:e/x",
    "vault:z/x",
];

/// What a drawn file says: whether it seals, and which entries of each list it has.
#[derive(Clone, Debug)]
pub(super) struct Drawn {
    /// Whether the home keeps it. That counts for the first file of a project alone.
    kept: bool,
    sealed: bool,
    handles: Vec<&'static str>,
    landscapes: Vec<&'static str>,
}

fn drawn() -> impl Strategy<Value = Drawn> {
    let some = |of: &'static [&'static str]| {
        prop_oneof![
            Just(Vec::new()),
            proptest::sample::subsequence(of, 1..=of.len()).prop_shuffle(),
        ]
    };
    (
        proptest::bool::weighted(0.9),
        proptest::bool::weighted(0.3),
        some(&HANDLES),
        some(&LANDSCAPES),
    )
        .prop_map(|(kept, sealed, handles, landscapes)| Drawn {
            kept,
            sealed,
            handles,
            landscapes,
        })
}

/// A drawn tree: for each project the one that its parent is drawn from, and one to three checkouts.
pub(super) fn projects() -> impl Strategy<Value = Vec<(usize, Vec<Drawn>)>> {
    proptest::collection::vec(
        (
            any::<proptest::sample::Index>(),
            proptest::collection::vec(drawn(), 1..=3),
        ),
        1..=7,
    )
    .prop_map(|projects| {
        let at = |(at, (parent, files)): (usize, (proptest::sample::Index, Vec<Drawn>))| {
            // Zero is the top, and a project `n` stands at the place `n - 1`.
            (parent.index(at + 1), files)
        };
        projects.into_iter().enumerate().map(at).collect()
    })
}

/// The snapshot of a drawn tree.
fn snapshot_of(projects: &[(usize, Vec<Drawn>)]) -> Snapshot {
    snapshot_with(projects, &|_, _| String::new())
}

/// The snapshot of a drawn tree, with more lines under `[limits]` for each file, by its project and its
/// place among the files of that.
pub(super) fn snapshot_with(
    projects: &[(usize, Vec<Drawn>)],
    more: &dyn Fn(usize, usize) -> String,
) -> Snapshot {
    let mut paths: Vec<String> = vec![String::new()];
    let mut files = Vec::new();
    for (at, (parent, drawn)) in projects.iter().enumerate() {
        let project = at + 1;
        let above = paths[*parent].clone();
        let path = match above.as_str() {
            "" => format!("p{project}"),
            above => format!("{above}/p{project}"),
        };
        let parent = if above.is_empty() {
            String::new()
        } else {
            format!("parent = \"{above}\"\n")
        };
        for (n, one) in drawn.iter().enumerate() {
            let list = |key: &str, of: &[&str]| {
                let items: Vec<String> = of.iter().map(|one| format!("\"{one}\"")).collect();
                match items.is_empty() {
                    true => String::new(),
                    false => format!("{key} = [{}]\n", items.join(", ")),
                }
            };
            let text = format!(
                "id = \"{}\"\nname = \"p{project}\"\n{parent}sealed = {}\n[limits]\n{}{}{}{}",
                text_of(project),
                one.sealed,
                list("handles", &one.handles),
                list("landscapes", &one.landscapes),
                more(project, n),
                match one.kept && n == 0 {
                    true => listing(&own(project)),
                    false => String::new(),
                },
            );
            let folder = match one.kept && n == 0 {
                true => format!("projects/{path}"),
                false => format!("c{project}-{n}"),
            };
            files.push((folder, text));
        }
        paths.push(path);
    }
    loaded(&files, &[])
}

/// What the work of a project is given of all that may be asked for: each handle and each landscape.
pub(super) fn given(snapshot: &Snapshot, project: usize) -> Vec<(&'static str, bool)> {
    let grants = granted(snapshot, project, &own(project));
    assert!(
        matches!(grants, Ok(_) | Err(NotKnown::NotKept)),
        "{grants:?}"
    );
    let grants = grants.ok();
    let is = |lets: &dyn Fn(&Grants) -> bool| grants.as_ref().is_some_and(lets);
    let handles = ASKED.map(|one| (one, is(&|of| of.handle(&handle(one)).is_ok())));
    let places = LANDSCAPES.map(|one| (one, is(&|of| of.landscape(&landscape(one)).is_ok())));
    handles.into_iter().chain(places).collect()
}

/// Whether the home seals a drawn project.
fn is_shut(files: &[Drawn]) -> bool {
    files[0].kept && files[0].sealed
}

/// The files of a drawn project and of those above it, the nearest first.
fn upwards(projects: &[(usize, Vec<Drawn>)], project: usize) -> impl Iterator<Item = &[Drawn]> {
    let above = |at: &usize| Some(projects[at.checked_sub(1)?].0);
    let line = core::iter::successors(Some(project), above).take_while(|at| *at > 0);
    line.map(|at| projects[at - 1].1.as_slice())
}

/// Those up to and with the nearest that the home seals.
fn reach(projects: &[(usize, Vec<Drawn>)], project: usize) -> Vec<&[Drawn]> {
    let mut reach = Vec::new();
    for files in upwards(projects, project) {
        reach.push(files);
        if is_shut(files) {
            break;
        }
    }
    reach
}

/// What the work of a drawn project is given, in the order of [`given`], by the words of the page alone.
fn by_the_page(projects: &[(usize, Vec<Drawn>)], project: usize) -> Vec<bool> {
    let reach = reach(projects, project);
    let is_kept = upwards(projects, project).all(|files| files[0].kept);
    let lets =
        |has: &dyn Fn(&Drawn) -> bool| is_kept && reach.iter().all(|files| files.iter().all(has));
    let of_handles = ASKED.map(|one| {
        lets(&|file| match file.handles.is_empty() {
            true => !file.sealed,
            false => file
                .handles
                .iter()
                .any(|listed| match listed.strip_suffix('*') {
                    Some(folder) => one.starts_with(folder),
                    None => one == *listed,
                }),
        })
    });
    let of_landscapes = LANDSCAPES.map(|one| {
        lets(&|file| match file.landscapes.is_empty() {
            true => !file.sealed,
            false => file.landscapes.contains(&one),
        })
    });
    of_handles.into_iter().chain(of_landscapes).collect()
}

proptest! {
    #![proptest_config(config())]

    /// The handles and the landscapes are given as the page says.
    #[test]
    fn a_project_is_given_what_the_page_says(projects in projects()) {
        let snapshot = snapshot_of(&projects);
        for project in 1..=projects.len() {
            let given = given(&snapshot, project);
            let expected = by_the_page(&projects, project);
            prop_assert_eq!(given.len(), expected.len());
            for ((what, is), expected) in given.iter().zip(expected) {
                prop_assert_eq!(*is, expected, "{} is given {}", project, what);
            }
        }
    }

    /// Limits never widen downwards: what a project is given its parent is given too, but where the home
    /// seals the project, whose lists are its own then.
    #[test]
    fn no_project_is_given_more_than_the_one_above_it_but_by_the_seal_of_the_home(
        projects in projects(),
    ) {
        let snapshot = snapshot_of(&projects);
        for (at, (parent, files)) in projects.iter().enumerate() {
            if *parent == 0 || is_shut(files) {
                continue;
            }
            let (own, above) = (given(&snapshot, at + 1), given(&snapshot, *parent));
            for ((what, own), (_, above)) in own.iter().zip(&above) {
                prop_assert!(!own || *above, "project {} is given {what} and {parent} is not", at + 1);
            }
        }
    }

    /// Sealing a project removes everything that it inherited: whatever the files above a seal of the home
    /// say, the work below it is given the same, and it is given nothing that no file up to the seal lists.
    #[test]
    fn nothing_above_a_seal_reaches_below_it(projects in projects(), others in projects()) {
        let snapshot = snapshot_of(&projects);
        for project in 1..=projects.len() {
            let line = reach(&projects, project);
            if !line.last().is_some_and(|files| is_shut(files)) {
                continue;
            }
            // Every project outside of the line says what the other drawing gives it, but for its place.
            let mut changed = projects.clone();
            for (n, (_, files)) in changed.iter_mut().enumerate() {
                let is_of_line = line.iter().any(|one| core::ptr::eq(*one, projects[n].1.as_slice()));
                if !is_of_line {
                    // Whether the home keeps a project above counts for what lies below it.
                    let kept = files[0].kept;
                    *files = others[n % others.len()].1.clone();
                    files[0].kept = kept;
                }
            }
            let of = given(&snapshot, project);
            prop_assert_eq!(&of, &given(&snapshot_of(&changed), project));
            let is_listed = line.iter().any(|files| files.iter().any(|one| !one.handles.is_empty()));
            let is_given = of.iter().take(ASKED.len()).any(|(_, is)| *is);
            prop_assert!(is_listed || !is_given);
        }
    }

    /// The steps for the vault let a handle through exactly where the files do, and end at the seal.
    #[test]
    fn the_line_of_the_vault_lets_through_what_the_files_do(projects in projects()) {
        let snapshot = snapshot_of(&projects);
        for project in 1..=projects.len() {
            let Ok(grants) = granted(&snapshot, project, &own(project)) else {
                continue;
            };
            let steps = grants.handle_line();
            for one in ASKED {
                let asked = handle(one);
                let lets = |step: &HandleStep| match &step.limit {
                    Some(limit) => limit.iter().any(|pattern| pattern.covers(&asked)),
                    None => !step.sealed,
                };
                prop_assert_eq!(steps.iter().all(lets), grants.handle(&asked).is_ok(), "{}", one);
            }
            let sealed: Vec<ProjectId> = steps.iter().filter(|one| one.sealed).map(|one| one.project).collect();
            prop_assert_eq!(sealed, grants.sealed_by.into_iter().collect::<Vec<_>>());
            prop_assert!(steps.iter().rev().skip(1).all(|one| !one.sealed));
        }
    }
}

/// What a drawn repository says: the project whose id it gives, the one whose name and parent, the folders
/// that it lists as if it were the home, and the rest.
type Claim = (usize, usize, Vec<&'static str>, Drawn);

/// A drawn home, what repositories claim, and where work runs: the second model of the folders.
#[derive(Clone, Debug)]
struct Folders {
    /// Each project: its parent, whether the home keeps and seals it, its lists, and the folders that the
    /// home lists for it.
    projects: Vec<(usize, Drawn, Vec<&'static str>)>,
    /// The kept file that does not load, where one is drawn.
    broken: Option<usize>,
    /// The files of repositories, each with its folder. `None` is one that does not load.
    claims: Vec<(&'static str, Option<Claim>)>,
}

/// The folders, up to four deep.
const DEEP: [&str; 15] = [
    "/a", "/a/a", "/a/b", "/a/a/a", "/a/a/b", "/a/b/a", "/a/b/b", "/a/a/a/a", "/a/a/a/b",
    "/a/a/b/a", "/a/a/b/b", "/a/b/a/a", "/a/b/a/b", "/a/b/b/a", "/a/b/b/b",
];

fn folders() -> impl Strategy<Value = Folders> {
    let deep = || proptest::sample::select(&DEEP[..]);
    let any_of = || any::<proptest::sample::Index>();
    let project = (any_of(), drawn(), proptest::collection::vec(deep(), 0..=2));
    let claim = (
        deep(),
        proptest::option::weighted(
            0.9,
            (
                any_of(),
                any_of(),
                proptest::collection::vec(deep(), 0..=2),
                drawn(),
            ),
        ),
    );
    (
        proptest::collection::vec(project, 1..=5),
        proptest::option::weighted(0.1, any_of()),
        proptest::collection::vec(claim, 0..=4),
    )
        .prop_map(|(projects, broken, claims)| {
            let most = projects.len();
            let project =
                |(at, (parent, file, listed)): (usize, (proptest::sample::Index, _, _))| {
                    (parent.index(at + 1), file, listed)
                };
            // One root holds one file.
            let claims: std::collections::BTreeMap<&str, _> = claims.into_iter().collect();
            let claim = |(folder, file): (&'static str, Option<_>)| {
                let file = file.map(
                    |(id, at, listed, file): (
                        proptest::sample::Index,
                        proptest::sample::Index,
                        _,
                        _,
                    )| {
                        (id.index(most) + 1, at.index(most) + 1, listed, file)
                    },
                );
                (folder, file)
            };
            Folders {
                broken: broken.map(|one| one.index(most) + 1),
                projects: projects.into_iter().enumerate().map(project).collect(),
                claims: claims.into_iter().map(claim).collect(),
            }
        })
}

impl Folders {
    /// The path of a project in the tree.
    fn path(&self, project: usize) -> String {
        match self.projects[project - 1].0 {
            0 => format!("p{project}"),
            parent => format!("{}/p{project}", self.path(parent)),
        }
    }

    /// The snapshot, with what repositories claim or without.
    fn snapshot(&self, with_claims: bool) -> Snapshot {
        let text = |project: usize, file: &Drawn| {
            let list = |key: &str, of: &[&str]| match of.is_empty() {
                true => String::new(),
                false => format!("{key} = [\"{}\"]\n", of.join("\", \"")),
            };
            format!(
                "sealed = {}\nid = \"{}\"\n[limits]\n{}{}",
                file.sealed,
                text_of(project),
                list("handles", &file.handles),
                list("landscapes", &file.landscapes)
            )
        };
        let mut files = Vec::new();
        for (at, (_, file, listed)) in self.projects.iter().enumerate() {
            let project = at + 1;
            let folder = format!("projects/{}", self.path(project));
            if self.broken == Some(project) {
                files.push((folder, "sealed = 5\n".to_owned()));
            } else if file.kept {
                let listed: String = listed.iter().map(|one| listing(one)).collect();
                files.push((folder, text(project, file) + &listed));
            }
        }
        for (folder, claim) in self.claims.iter().filter(|_| with_claims) {
            let text = claim.as_ref().map(|(project, place, listed, file)| {
                let path = self.path(*place);
                let (above, name) = path.rsplit_once('/').unwrap_or(("", &path));
                let parent = match above {
                    "" => String::new(),
                    above => format!("parent = \"{above}\"\n"),
                };
                let listed: String = listed.iter().map(|one| listing(one)).collect();
                format!(
                    "name = \"{name}\"\n{parent}{}{listed}",
                    text(*project, file)
                )
            });
            let text = text.unwrap_or_else(|| "name = 5\n".to_owned());
            files.push(((*folder).to_owned(), text));
        }
        loaded(&files, &[])
    }

    /// The one project that the home lists the deepest folder for, by the letters of the paths alone.
    fn owner(&self, folder: &str) -> Option<usize> {
        let mut at = folder;
        loop {
            let lists = |one: &usize| {
                let (_, file, listed) = &self.projects[one - 1];
                file.kept && listed.contains(&at)
            };
            let owners: Vec<usize> = (1..=self.projects.len()).filter(lists).collect();
            if !owners.is_empty() {
                return (owners.len() == 1).then(|| owners[0]);
            }
            at = at.rsplit_once('/')?.0;
        }
    }

    /// Whether work of a project may run in a folder, by the page.
    fn may(&self, project: usize, folder: &str) -> bool {
        let mut at = project;
        while at > 0 {
            let (parent, file, _) = &self.projects[at - 1];
            if !file.kept {
                return false;
            }
            at = *parent;
        }
        self.owner(folder) == Some(project) && self.broken.is_none()
    }
}

proptest! {
    #![proptest_config(config())]

    /// Whoever is given something is the project of the deepest listing. No claim of a repository turns a
    /// no into a yes.
    #[test]
    fn the_deepest_listing_decides_and_no_claim_adds_anything(world in folders()) {
        let (plain, claimed) = (world.snapshot(false), world.snapshot(true));
        let all = |grants: &Result<Grants, NotKnown>| -> Vec<bool> {
            let of = |lets: &dyn Fn(&Grants) -> bool| grants.as_ref().is_ok_and(lets);
            let handles = ASKED.map(|one| of(&|to| to.handle(&handle(one)).is_ok()));
            let places = LANDSCAPES.map(|one| of(&|to| to.landscape(&landscape(one)).is_ok()));
            handles.into_iter().chain(places).collect()
        };
        let within = |inner: &[bool], outer: &[bool]| {
            inner.iter().zip(outer).all(|(inner, outer)| !inner || *outer)
        };
        for at in DEEP {
            // The nearest project file at or above the folder.
            let around = (world.claims.iter()).filter(|(root, _)| {
                at.strip_prefix(root).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            });
            let around = around.max_by_key(|(root, _)| root.len()).map(|(root, _)| checkout(root));
            for project in 1..=world.projects.len() {
                let may = world.may(project, at);
                let is = granted(&plain, project, at);
                prop_assert_eq!(is.is_ok(), may, "{} in {}: {:?}", project, at, is);
                let beside = found(&plain, project, at).unwrap_or_default();
                prop_assert_eq!(beside.contains(&id(project)), may);
                for checkout in [None, around.as_ref()] {
                    let work = Work { folder: &folder(at), checkout };
                    let with = grants(&claimed, id(project), work);
                    prop_assert!(within(&all(&with), &all(&is)), "{} in {}", project, at);
                    let with = content(&claimed, id(project), work).unwrap_or_default();
                    prop_assert!(with.is_subset(&beside), "{} in {}", project, at);
                }
            }
        }
    }
}
