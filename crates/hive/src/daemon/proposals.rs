//! What the optimizer looks at on this machine (`docs/concepts/optimizer.md`): the instruction files of
//! the repositories of the person and their own file, each for its project, and what git says of those
//! repositories. `hive proposals look` tells what is found in them.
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

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::stale::Repository;
use hive_analyse::optimizer::tracked::Tracked;
use hive_analyse::optimizer::{LONGEST, Layer, LayerSort, NotRead, Opening, Owner};
use hive_core::id::ProjectId;
use hive_core::spine::{Project, ProjectFields};
use hive_registry::file::{Disk, Files, Root};
use hive_registry::kinds::inbox::projects;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::problem::printable;
use hive_registry::registry::{Origin, Snapshot, load};
use hive_store::contract::Sanitizer;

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

/// What was looked through, and what could not be.
#[derive(Default)]
pub struct Looked {
    projects: Vec<Project>,
    layers: Vec<Layer>,
    /// The repositories, each by its project and its name.
    repositories: BTreeMap<(ProjectId, Option<String>), Tracked>,
    /// The layers with ends of lines of both sorts, by their places.
    both_ends: BTreeSet<usize>,
    /// What could not be read, each with why.
    pub not: Vec<String>,
}

impl Looked {
    /// Looks through the person's own file and the repositories `checkouts`, each by its root.
    pub fn of(around: &Around<'_>, checkouts: &[PathBuf]) -> Self {
        let roots: Vec<Root> = std::iter::once(Root::Home(around.home.to_owned()))
            .chain(checkouts.iter().cloned().map(Root::Repository))
            .collect();
        let snapshot = load(&hive_registry::kinds::every(), &roots, &Disk);
        let mut read = Self {
            projects: placed(&snapshot),
            ..Self::default()
        };
        if let Some(harness) = around.harness {
            own(around, harness, &mut read);
        }
        for checkout in checkouts {
            let shown = printable(&checkout.display().to_string());
            match project_of(&snapshot, checkout, &read.projects) {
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
fn project_of(snapshot: &Snapshot, checkout: &Path, projects: &[Project]) -> Option<ProjectId> {
    let root = Origin::Root(Root::Repository(checkout.to_owned()));
    let files = snapshot.all::<ProjectKind>();
    let file = files.iter().find(|file| file.origin == root)?;
    let id: ProjectId = file.definition.id;
    projects.iter().any(|one| one.id == id).then_some(id)
}

/// Reads the person's own file, where there is one.
fn own(around: &Around<'_>, harness: &Path, read: &mut Looked) {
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
            return;
        }
    };
    let mut others = read.repositories.iter().filter(|(of, _)| of.0 == project);
    if others.any(|(_, other)| other.is_same(&tracked)) {
        read.not.push(format!(
            "{shown}: another checkout of its repository was looked through."
        ));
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
