//! What the optimizer looks at on this machine (`docs/concepts/optimizer.md`): the instruction files of
//! the repositories of the person and their own file, each for its project, and what git says of those
//! repositories. `hive proposals look` tells what is found in them, and the [`pass`] makes the proposals of
//! it that a person is asked about.
//!
//! - Of a repository, each file that git tracks and that is named as an instruction file, as the working
//!   copy holds it, since that is what a session loads. A file that lies behind a link out of the
//!   repository is not read.
//! - Of a repository with more than one checkout, the first one given alone: each holds the same files,
//!   and every rule would stand twice. Another repository of the same project is looked through as well,
//!   by itself, and what is found names it.
//! - The person's own file, `CLAUDE.md` in the folder of the harness, which every session carries.
//! - The projects of the home and of those repositories, for whose each file is.
//!
//! Each file passes the sanitizer before anything of it is looked at, so no value of the vault is in what
//! this gives. Where the sanitizer is closed, no file is read. Nothing is written, and no program is
//! started but git, which runs nothing that a repository names (`hive_analyse::optimizer::git`).

mod after;
pub mod desk;
mod instructed;
pub mod pass;
pub mod serve;
mod sets;
#[cfg(test)]
pub(crate) mod testing;
pub mod weekly;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::stale::Repository;
use hive_analyse::optimizer::tracked::Tracked;
use hive_analyse::optimizer::{LONGEST, Layer, LayerSort, NotRead, Opening, Owner};
use hive_analyse::proposals::kept::Checkout;
use hive_analyse::proposals::{accept, own};
use hive_core::event::workspace::Folder;
use hive_core::id::{ExternalId, ProjectId};
use hive_core::place::{Spelling, System};
use hive_core::spine::{Project, ProjectFields};
use hive_registry::file::{Disk, Files, Root};
use hive_registry::kinds::inbox::projects;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::problem::printable;
use hive_registry::registry::{Origin, Snapshot, load};
use hive_store::contract::Sanitizer;

use crate::daemon::defined::{OfFiles, ProjectFolder};

/// The name of the person's own file in the folder of the harness.
const OWN: &str = "CLAUDE.md";

/// What the look is given of the machine, each of which a test gives of its own.
pub struct Around<'a> {
    /// The home of Hive.
    pub home: &'a Path,
    /// The folder of the harness, which holds the person's own file.
    pub harness: Option<&'a Path>,
    /// What each file passes.
    pub sanitizer: &'a dyn Sanitizer,
    /// Git for a repository.
    pub git: &'a dyn Fn(&Path) -> Git,
}

/// A checkout to look through, by its root, and its project where the caller knows it, or else that of the file in it.
pub type Given = (PathBuf, Option<ProjectId>);

/// The repositories whose roots the project files of the home list, each with its project. One that may not carry
/// files of Hive is known by these alone. A folder within a repository is none of them, and what the file of a
/// repository lists is not either: a session can write that file.
pub(crate) fn listed_by_the_home(files: &OfFiles) -> Vec<ProjectFolder> {
    let home = [Root::Home(files.home().to_owned())];
    let of_the_home = load(&hive_registry::kinds::every(), &home, &Disk);
    let mut folders = files.folders(&of_the_home);
    folders.retain(|one| Path::new(one.folder.as_str()).join(".git").exists());
    folders
}

/// The key by which two spellings of a folder of this machine are one, `None` for a path that is no text.
pub(crate) fn key_of(folder: &Path) -> Option<String> {
    let folder = Folder::new(folder.to_str()?).ok()?;
    Some(Spelling::of(System::here(), &folder).key().to_owned())
}

/// A checkout of a project that was given.
struct At {
    project: ProjectId,
    folder: PathBuf,
    /// The name by which its repository was looked through here, or `None` where it was not.
    name: Option<String>,
    /// Its repository, by its first commit, and `None` where nobody can say.
    repository: Option<ExternalId>,
}

/// What was looked through, and what could not be.
#[derive(Default)]
pub struct Looked {
    projects: Vec<Project>,
    layers: Vec<Layer>,
    /// The repositories, each by its project and its name.
    repositories: BTreeMap<(ProjectId, Option<String>), Tracked>,
    /// Every checkout, also one that was not looked through.
    checkouts: Vec<At>,
    /// The layers with ends of lines of both sorts, by their places.
    both_ends: BTreeSet<usize>,
    /// What could not be read, each with why.
    pub not: Vec<String>,
}

impl Looked {
    /// Looks through the person's own file and the repositories `checkouts`.
    pub fn of(around: &Around<'_>, checkouts: &[Given]) -> Self {
        let roots: Vec<Root> = std::iter::once(Root::Home(around.home.to_owned()))
            .chain(checkouts.iter().map(|one| Root::Repository(one.0.clone())))
            .collect();
        let snapshot = load(&hive_registry::kinds::every(), &roots, &Disk);
        let mut read = Self {
            projects: placed(&snapshot),
            ..Self::default()
        };
        if let Some(harness) = around.harness {
            persons(around, harness, &mut read);
        }
        for (checkout, project) in checkouts {
            let shown = printable(&checkout.display().to_string());
            let project = project.or_else(|| project_of(&snapshot, checkout));
            match project.filter(|id| read.projects.iter().any(|one| one.id == *id)) {
                Some(project) => repository(around, checkout, project, &mut read),
                None => read.not.push(format!(
                    "{shown}: its project file does not read, or disagrees with another one. hive check says why."
                )),
            }
        }
        read
    }

    /// What the finders look through.
    pub fn opening(&self) -> Opening<'_> {
        let repositories = self.repositories.iter();
        Opening {
            layers: &self.layers,
            projects: &self.projects,
            repositories: repositories
                .map(|(of, tracked)| (of.clone(), tracked as &dyn Repository))
                .collect(),
            ..Opening::default()
        }
    }

    /// Whether some lines of a layer end in CR LF and others in LF, so that no change of it is offered.
    pub fn has_both_ends(&self, layer: usize) -> bool {
        self.both_ends.contains(&layer)
    }

    /// How a file of a project stands at a path, in each checkout of the project that was given, or the
    /// person's own in its folder. A proposal that waits is held against it.
    pub fn stands(
        &self,
        around: &Around<'_>,
        project: Option<ProjectId>,
        path: &str,
    ) -> Vec<Checkout> {
        let Some(project) = project else {
            let own = around.harness.map(|folder| Checkout {
                repository: None,
                file: own::now(folder, path),
            });
            return own.into_iter().collect();
        };
        let all = self.checkouts.iter().filter(|at| at.project == project);
        all.map(|at| Checkout {
            repository: at.repository.clone(),
            file: accept::now(&(around.git)(&at.folder), path),
        })
        .collect()
    }

    /// The checkout in which a layer was read, `None` for the person's own file.
    fn at(&self, layer: &Layer) -> Option<&At> {
        let Owner::Project(project) = layer.owner else {
            return None;
        };
        let mut all = self.checkouts.iter();
        all.find(|at| at.project == project && at.name.is_some() && at.name == layer.repository)
    }

    /// Whether git was asked too much or was too slow, so that more may be stale than is found.
    pub fn was_cut_short(&self) -> bool {
        self.repositories.values().any(Tracked::was_cut_short)
    }
}

/// The projects about which every file says the same, as the tree holds them. One whose parent is not
/// among them stands at the top.
fn placed(snapshot: &Snapshot) -> Vec<Project> {
    let files = snapshot.all::<ProjectKind>();
    let at = projects(snapshot);
    at.iter()
        .filter_map(|one| {
            // A seal that one file of the project names holds.
            let sealed = files
                .iter()
                .filter(|file| file.definition.id == one.project)
                .any(|file| file.definition.sealed);
            Project::new(ProjectFields {
                id: one.project,
                name: one.path.rsplit('/').next()?.parse().ok()?,
                parent: one.parent,
                sealed,
            })
            .ok()
        })
        .collect()
}

/// The project whose file stands in a checkout.
fn project_of(snapshot: &Snapshot, checkout: &Path) -> Option<ProjectId> {
    let root = Origin::Root(Root::Repository(checkout.to_owned()));
    let files = snapshot.all::<ProjectKind>();
    let file = files.iter().find(|file| file.origin == root)?;
    Some(file.definition.id)
}

/// Reads the person's own file, where there is one.
fn persons(around: &Around<'_>, harness: &Path, read: &mut Looked) {
    let file = harness.join(OWN);
    // Whatever stands there is the person's, so a link of theirs is followed.
    match std::fs::metadata(&file) {
        Ok(of) if of.is_file() => layer(around, Owner::Person, OWN, &file, of.len(), None, read),
        Ok(_) => read.not.push(format!("your own {OWN}: it is no file.")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => read.not.push(format!("your own {OWN}: {error}.")),
    }
}

/// Reads the instruction files of a repository.
fn repository(around: &Around<'_>, checkout: &Path, project: ProjectId, read: &mut Looked) {
    let shown = printable(&checkout.display().to_string());
    let tracked = match Tracked::new(&(around.git)(checkout)) {
        Ok(tracked) => tracked,
        Err(error) => {
            read.not.push(format!("{shown}: {error}."));
            // How a file stands there nobody can say, and a proposal for it is not taken for gone.
            read.checkouts.push(At {
                project,
                folder: checkout.to_owned(),
                name: None,
                repository: None,
            });
            return;
        }
    };
    let at = |name: Option<&String>| At {
        project,
        folder: checkout.to_owned(),
        name: name.cloned(),
        repository: tracked.first_commit(),
    };
    let mut others = read.repositories.iter().filter(|(of, _)| of.0 == project);
    if others.any(|(_, other)| other.is_same(&tracked)) {
        read.not.push(format!(
            "{shown}: another checkout of its repository was looked through."
        ));
        read.checkouts.push(at(None));
        return;
    }
    // Two that have the name of one folder are told apart by their whole paths.
    let name = checkout.file_name();
    let name = name.map(|name| printable(&name.to_string_lossy()));
    let name = name.filter(|name| {
        let of = (project, Some(name.clone()));
        !read.repositories.contains_key(&of)
    });
    let name = name.unwrap_or(shown);
    read.checkouts.push(at(Some(&name)));
    let root = Disk.canonical(checkout).ok();
    for path in tracked.instructions() {
        let file = checkout.join(path);
        // What git tracks may be gone from the working copy, and then no session loads it.
        let Ok(at) = Disk.canonical(&file) else {
            continue;
        };
        if !root.as_ref().is_some_and(|root| at.starts_with(root)) {
            read.not.push(format!(
                "{}: it lies behind a link out of the repository.",
                printable(path)
            ));
            continue;
        }
        if let Ok(of) = std::fs::metadata(&at)
            && of.is_file()
        {
            let before = read.layers.len();
            let of_project = Owner::Project(project);
            let git = Some(&tracked);
            layer(around, of_project, path, &at, of.len(), git, read);
            for layer in &mut read.layers[before..] {
                layer.repository = Some(name.clone());
            }
        }
    }
    read.repositories.insert((project, Some(name)), tracked);
}

/// Reads one file as a layer, through the sanitizer, with the ends of its lines as git holds them.
fn layer(
    around: &Around<'_>,
    owner: Owner,
    path: &str,
    file: &Path,
    long: u64,
    git: Option<&Tracked>,
    read: &mut Looked,
) {
    let too_long = !usize::try_from(long).is_ok_and(|long| long <= LONGEST);
    let came = if too_long {
        Err(NotRead::TooLong)
    } else {
        match std::fs::read(file) {
            Ok(bytes) => {
                if git.is_some_and(|git| git.has_both_ends(path, &bytes)) {
                    // Its place, where it is read.
                    read.both_ends.insert(read.layers.len());
                }
                let bytes = match git {
                    Some(git) => git.as_held(path, bytes),
                    None => bytes,
                };
                Layer::read(
                    owner,
                    LayerSort::Instructions,
                    path,
                    bytes,
                    around.sanitizer,
                )
            }
            Err(error) => {
                read.not.push(format!("{}: {error}.", printable(path)));
                return;
            }
        }
    };
    match came {
        Ok(layer) => read.layers.push(layer),
        Err(why) => {
            read.both_ends.remove(&read.layers.len());
            let why = match why {
                NotRead::TooLong => format!("it is longer than {LONGEST} bytes"),
                NotRead::NoText => "it is no text in UTF-8".to_owned(),
                NotRead::Sanitizer(why) => why.to_string(),
            };
            read.not.push(format!("{}: {why}.", printable(path)));
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_store::blobs::clean::Says;
    use hive_store::contract::Checked;
    use hive_testkit::runner::home::Home;

    use super::testing::Desk;
    use super::*;

    /// What a vault of the tests guards. It is no secret.
    const GUARDED: &str = "invented-value-7";

    /// Masks [`GUARDED`].
    fn masks(body: &[u8]) -> Checked {
        let text = String::from_utf8_lossy(body);
        if text.contains(GUARDED) {
            Checked::Rewritten(text.replace(GUARDED, "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    }

    /// The home names the project of a repository, and what stands in the repository does not change that: a
    /// session can write there.
    #[test]
    fn the_word_of_the_home_goes_before_that_of_a_file_in_the_repository() {
        let desk = Desk::new();
        desk.write("shop/AGENTS.md", "# Shop\n");
        desk.lists_the_shop();
        let shop = "id = \"019a3c00-0000-7000-8000-000000000006\"\nname = \"shop\"\n";
        desk.write("shop/.hive/project.toml", shop);
        desk.commit();
        let (home, person) = (desk.at("home"), desk.at("person"));
        let files = OfFiles::read(&home, desk.ids(), &Disk, Some(person));
        let listed = listed_by_the_home(&files);
        let [one] = listed.as_slice() else {
            panic!("the one repository: {}", listed.len());
        };
        let around = Around {
            home: &home,
            harness: None,
            sanitizer: &hive_store::blobs::clean::Clean,
            git: &|folder| desk.as_hive(folder),
        };
        let owner = |project| {
            let read = Looked::of(&around, &[(desk.at("shop"), project)]);
            let layers = read.opening().layers;
            layers.iter().map(|layer| layer.owner).collect::<Vec<_>>()
        };
        assert_eq!(owner(Some(one.project)), [Owner::Project(one.project)]);
        assert_ne!(owner(None), owner(Some(one.project)), "the file says other");
    }

    /// A folder that a project file of the home lists is a repository only where git has its root there.
    #[test]
    fn a_folder_that_the_home_lists_and_that_is_no_repository_is_left_out() {
        let desk = Desk::new();
        desk.write("shop/AGENTS.md", "# Shop\n");
        desk.lists_the_shop();
        for (id, folder) in [(4, "shop/src"), (5, "plain")] {
            let at = desk.at(folder);
            std::fs::create_dir_all(&at).expect("a folder");
            let at = at.to_str().expect("a text");
            let text = format!(
                "id = \"019a3c00-0000-7000-8000-00000000000{id}\"\n\n[[workspace]]\npath = {at:?}\n"
            );
            desk.write(&format!("home/projects/other-{id}/project.toml"), &text);
        }
        let files = OfFiles::read(&desk.at("home"), desk.ids(), &Disk, None);
        let listed = listed_by_the_home(&files);
        let ids: Vec<String> = listed.iter().map(|one| one.project.to_string()).collect();
        assert_eq!(ids, ["019a3c00-0000-7000-8000-000000000008"]);
    }

    #[test]
    fn a_guarded_value_is_in_no_layer_and_a_closed_sanitizer_reads_nothing() {
        let harness = Home::new("looked").expect("a folder");
        let text = format!("# Mine\n\n- Sign with {GUARDED}.\n");
        std::fs::write(harness.folder().join(OWN), text).expect("a file");
        let looked = |sanitizer: &Says| {
            let around = Around {
                home: harness.folder(),
                harness: Some(harness.folder()),
                sanitizer,
                git: &|folder| Git::new(folder),
            };
            Looked::of(&around, &[])
        };
        let read = looked(&Says(masks));
        assert_eq!(read.not, Vec::<String>::new());
        let opening = read.opening();
        assert_eq!(opening.layers.len(), 1);
        let text = opening.layers[0].text.slice(0..3);
        assert!(
            text.contains("[masked]") && !text.contains(GUARDED),
            "{text}"
        );
        let read = looked(&Says(|_| Checked::Unchecked));
        assert!(read.opening().layers.is_empty());
        assert!(read.not[0].starts_with("CLAUDE.md: "), "{:?}", read.not);
    }
}
