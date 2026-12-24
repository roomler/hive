//! A node of a test: the folders, the checkouts of git and the files that stand on it, and the daemon that
//! looks at them.
//!
//! The files are read by the registry. The daemon is played by [`Daemon`]: it holds what was confirmed,
//! looks at the files, and keeps what lapsed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_core::needs::NeedsYouKind;
use hive_registry::file::{Memory, Root};
use hive_registry::kind::Kinds;
use hive_registry::kinds::inbox::{self, Claim, InboxKind, NotRead};
use hive_registry::kinds::project::{self, ProjectKind};
use hive_registry::registry::{Origin, Snapshot, load};

use super::super::list::{Checkout, Found, Git, Links, Listing};
use super::super::place::{self, Said};
use super::*;

/// The folder of the home.
const HOME: &str = "home";

/// What stands on the node. A path is the one by which the system knows a folder, but for the names in
/// `links`.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct World {
    /// The folders that stand, with every one above them.
    folders: BTreeSet<PathBuf>,
    /// Each other name of a folder, as a link has one, and as a folder has one in another case where the
    /// system knows none.
    links: BTreeMap<PathBuf, PathBuf>,
    gits: BTreeMap<PathBuf, DotGit>,
    /// Each folder that a repository keeps of a worktree, with the `.git` that it names back.
    kept: BTreeMap<PathBuf, PathBuf>,
    /// The files, by their paths.
    texts: BTreeMap<PathBuf, String>,
}

/// The `.git` of a folder.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum DotGit {
    /// The repository itself.
    Whole,
    /// A file that names this folder.
    Names(PathBuf),
}

/// The folder that the repository of the folder `repository` keeps of the worktree `at`.
pub(super) fn kept(repository: &str, at: &str) -> PathBuf {
    let worktrees = Path::new(repository).join(".git").join("worktrees");
    worktrees.join(at.replace('/', "-"))
}

/// The project file in the folder `at`.
fn project_file(at: &Path) -> PathBuf {
    at.join(".hive").join("project.toml")
}

/// What a project file says that gives the id `id` the path `path`.
pub(super) fn says(id: u8, path: &str) -> String {
    let id = project(id);
    match path.rsplit_once('/') {
        Some((parent, name)) => {
            format!("id = \"{id}\"\nname = \"{name}\"\nparent = \"{parent}\"\n")
        }
        None => format!("id = \"{id}\"\nname = \"{path}\"\n"),
    }
}

impl World {
    /// One in which the home holds the rules `own`.
    pub(super) fn of(own: &str) -> Self {
        let mut world = Self::default();
        world.own(own);
        world
    }

    /// The home holds the rules `own` now.
    pub(super) fn own(&mut self, own: &str) {
        let file = Path::new(HOME).join("inbox.toml");
        self.texts.insert(file, own.to_owned());
    }

    /// The home keeps the project `id` at `path`, with the rules `rules`.
    pub(super) fn keeps(&mut self, id: u8, path: &str, rules: &str) {
        let kept = Path::new(HOME).join("projects").join(path);
        let id = format!("id = \"{}\"\n", project(id));
        self.texts.insert(kept.join("project.toml"), id);
        self.texts.insert(kept.join("inbox.toml"), rules.to_owned());
    }

    /// The home keeps no project at `path` any more.
    pub(super) fn keeps_no(&mut self, path: &str) {
        let kept = Path::new(HOME).join("projects").join(path);
        self.texts.retain(|at, _| !at.starts_with(&kept));
    }

    pub(super) fn mkdir(&mut self, at: &str) {
        self.folders.insert(at.into());
    }

    /// The folder `at` stands and holds a project file with this text.
    pub(super) fn holds(&mut self, at: &str, text: &str) {
        self.mkdir(at);
        self.texts.insert(project_file(Path::new(at)), text.into());
    }

    /// The folder `at` holds no project file any more.
    pub(super) fn holds_none(&mut self, at: &str) {
        self.texts.remove(&project_file(Path::new(at)));
    }

    /// The rules of the project file in the folder `at`.
    pub(super) fn rules(&mut self, at: &str, rules: &str) {
        let file = Path::new(at).join(".hive").join("inbox.toml");
        self.texts.insert(file, rules.to_owned());
    }

    /// The system finds the folder `at` by the name `name` too.
    pub(super) fn link(&mut self, name: &str, at: &str) {
        self.links.insert(name.into(), at.into());
    }

    /// The `.git` of the folder `at` is `git` now, or there is none.
    pub(super) fn git(&mut self, at: &str, git: Option<DotGit>) {
        match git {
            Some(git) => self.gits.insert(at.into(), git),
            None => self.gits.remove(Path::new(at)),
        };
    }

    /// The folder that a repository keeps of a worktree names the `.git` of the folder `at` back.
    pub(super) fn names_back(&mut self, kept: &Path, at: &str) {
        let file = Path::new(at).join(".git");
        self.kept.insert(kept.to_owned(), file);
    }

    /// A new worktree at `at` of the repository in the folder `of`, with the files that stand there.
    pub(super) fn worktree(&mut self, of: &str, at: &str) {
        let place = |one: &Path| {
            let is_in_one = |git: &&PathBuf| git.as_path() != Path::new(of) && one.starts_with(git);
            let place = one.strip_prefix(of).ok()?;
            let of_it = !self.gits.keys().any(|git| is_in_one(&git));
            of_it.then(|| below(Path::new(at), place))
        };
        let folders: Vec<PathBuf> = self.folders.iter().filter_map(|one| place(one)).collect();
        let texts = self.texts.iter();
        let texts: Vec<_> = texts
            .filter_map(|(file, text)| Some((place(file)?, text.clone())))
            .collect();
        self.folders.extend(folders);
        self.texts.extend(texts);
        let kept = kept(of, at);
        self.names_back(&kept, at);
        self.git(at, Some(DotGit::Names(kept)));
    }

    /// The folder `at` is gone, with all in it.
    pub(super) fn rm(&mut self, at: &str) {
        self.folders.retain(|one| !one.starts_with(at));
        self.gits.retain(|one, _| !one.starts_with(at));
        self.kept.retain(|one, _| !one.starts_with(at));
        self.texts.retain(|one, _| !one.starts_with(at));
    }

    /// The folder `from` stands at `to` now, with all in it. What names it by its path does so still.
    pub(super) fn mv(&mut self, from: &str, to: &str) {
        fn moved<T>(all: &mut BTreeMap<PathBuf, T>, from: &str, to: &str) {
            let held = std::mem::take(all).into_iter();
            all.extend(held.map(|(at, one)| (carried(at, from, to), one)));
        }
        fn carried(at: PathBuf, from: &str, to: &str) -> PathBuf {
            match at.strip_prefix(from) {
                Ok(place) => below(Path::new(to), place),
                Err(_) => at,
            }
        }
        let folders = std::mem::take(&mut self.folders).into_iter();
        self.folders = folders.map(|at| carried(at, from, to)).collect();
        moved(&mut self.gits, from, to);
        moved(&mut self.kept, from, to);
        moved(&mut self.texts, from, to);
    }

    /// The folder that the system finds at `path`, by the one path that it knows it by.
    pub(super) fn real(&self, path: &Path) -> Option<PathBuf> {
        let real = self.leads(path);
        let mut folders = self.folders.iter();
        let stands = folders.any(|one| one.starts_with(&real));
        stands.then(|| PathBuf::from(with_slashes(&real)))
    }

    /// Where the links on the way of `path` lead, whether a folder stands there or not.
    fn leads(&self, path: &Path) -> PathBuf {
        let mut real = path.to_owned();
        let link = |path: &Path| {
            let mut links = self.links.iter();
            links.find_map(|(name, at)| Some(below(at, path.strip_prefix(name).ok()?)))
        };
        while let Some(next) = link(&real) {
            real = next;
        }
        real
    }

    /// What the daemon finds at `path`.
    pub(super) fn found(&self, path: &Path) -> Option<Found> {
        let real = self.real(path)?;
        let above = real.ancestors();
        let gits = above.filter_map(|at| self.gits.get(at).map(|git| self.reads_git(at, git)));
        Some(Found {
            gits: gits.collect(),
            real: real.to_str()?.to_owned(),
        })
    }

    fn reads_git(&self, at: &Path, git: &DotGit) -> Git {
        let names = match git {
            DotGit::Whole => {
                let whole = Checkout::whole(at, &at.join(".git"));
                return Git::Both(whole.expect("a repository"));
            }
            DotGit::Names(names) => names,
        };
        let common = names.parent().and_then(Path::parent);
        let whole = common.filter(|common| {
            let of = common.parent().and_then(|of| self.gits.get(of));
            of == Some(&DotGit::Whole) || self.folders.contains(*common)
        });
        let links = whole
            .zip(self.kept.get(names))
            .map(|(common, names_back)| Links {
                names,
                common,
                names_back,
            });
        let both = links.and_then(|links| Checkout::worktree(at, links));
        both.map_or_else(|| Git::own(at, names), Git::Both)
    }

    /// Whether a project file is there, however it reads.
    fn holds_a_file(&self, at: &Path) -> bool {
        self.texts.contains_key(&project_file(at))
    }

    /// What the project file in the folder `at` says.
    pub(super) fn says(&self, at: &str) -> Option<&str> {
        let file = project_file(Path::new(at));
        self.texts.get(&file).map(String::as_str)
    }

    /// The folder that the `.git` of the folder `at` names.
    pub(super) fn names(&self, at: &str) -> Option<&PathBuf> {
        match self.gits.get(Path::new(at))? {
            DotGit::Whole => None,
            DotGit::Names(names) => Some(names),
        }
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        let memory = Memory::new();
        let mut roots = vec![Root::Home(HOME.into())];
        for (file, text) in &self.texts {
            memory.write(file, text.as_bytes());
            let hive = file.parent().filter(|hive| hive.ends_with(".hive"));
            let own = hive
                .and_then(Path::parent)
                .map(|at| Root::Repository(at.into()));
            roots.extend(own.filter(|own| roots.last() != Some(own)));
        }
        let kinds = Kinds::new().with(ProjectKind).with(InboxKind);
        load(&kinds, &roots, &memory)
    }
}

/// The path of `place` in the folder `at`.
fn below(at: &Path, place: &Path) -> PathBuf {
    match place.as_os_str().is_empty() {
        true => at.to_owned(),
        false => at.join(place),
    }
}

/// What the daemon finds of a world.
pub(super) struct Files {
    pub(super) world: World,
    pub(super) snapshot: Snapshot,
    pub(super) list: List,
    /// The project to which the files put each folder that they declare.
    filed: BTreeMap<PathBuf, ProjectId>,
    /// The folders whose own project file loads.
    loads: BTreeSet<PathBuf>,
    pub(super) projects: Vec<ProjectAt>,
    pub(super) claims: Vec<Claim>,
}

impl Files {
    pub(super) fn of(world: World) -> Self {
        let snapshot = world.snapshot();
        let projects = inbox::projects(&snapshot);
        let declared = project::declarations(&snapshot);
        let claims = inbox::claims(&snapshot);
        let rules = inbox::spelled(&snapshot, &projects);
        let found = |path: &Path| world.found(path);
        let list = Listing::new(&rules, &projects, &claims, &found).list;
        let mut filed = BTreeMap::new();
        for one in &declared {
            let folder = PathBuf::from(one.folder.as_str());
            let folder = world.real(&folder).unwrap_or(folder);
            filed.entry(folder).or_insert(one.project);
        }
        let own = |origin: &Origin| match origin {
            Origin::Root(Root::Repository(checkout)) => Some(checkout.clone()),
            _ => None,
        };
        let loaded = snapshot.all::<ProjectKind>();
        Self {
            loads: loaded.iter().filter_map(|one| own(&one.origin)).collect(),
            projects,
            claims,
            world,
            snapshot,
            list,
            filed,
        }
    }

    /// The files that have to read before a person can confirm the rules.
    pub(super) fn unread(&self) -> Vec<NotRead> {
        inbox::unread(&self.snapshot)
    }

    /// The nearest folder that declares a project, as the answer asks it.
    pub(super) fn declares<'a>(&self, folder: &'a Path) -> Option<(&'a Path, ProjectId)> {
        for above in folder.ancestors() {
            let own = self.world.holds_a_file(above);
            if own && !self.loads.contains(above) {
                return None;
            }
            match self.filed.get(above) {
                Some(project) => return Some((above, *project)),
                None if own => return None,
                None => {}
            }
        }
        None
    }

    /// Puts each folder to the project with which the person was shown it. Where the files of two projects
    /// give one folder, that is the one whose file stands in it, whichever of the two the files put it to.
    pub(super) fn as_shown(&mut self) {
        for one in &self.list.projects {
            for folder in &one.folders {
                self.filed.insert((&folder.folder).into(), one.at.project);
            }
        }
    }

    /// The project to which a run is filed that starts now.
    pub(super) fn run(&self, folder: &Path) -> Option<ProjectId> {
        let mut above = folder.ancestors();
        above.find_map(|above| self.filed.get(above)).copied()
    }

    fn stops(&self, confirmed: &List) -> BTreeMap<ProjectId, Stop> {
        // A folder whose own file reads loads, also where the tree leaves its project out.
        let loads = |path: &Path| {
            self.world.real(path).as_deref() == Some(path)
                && match self.world.holds_a_file(path) {
                    true => self.loads.contains(path),
                    false => self.filed.contains_key(path),
                }
        };
        let said = Said {
            claims: &self.claims,
            not_read: &self.unread(),
        };
        place::stops(confirmed, said, &loads, &|path| self.world.found(path))
    }

    /// Where a session in `folder` asks.
    pub(super) fn at(&self, folder: &Path) -> Option<Where> {
        self.at_in(&self.world, folder)
    }

    /// Where a session in `folder` asks, or would where that one is gone and somebody made it again.
    pub(super) fn at_once_made(&self, folder: &Path) -> Option<Where> {
        let mut world = self.world.clone();
        world.folders.insert(world.leads(folder));
        self.at_in(&world, folder)
    }

    /// Where a session in `folder` asks in `world`, by the project files of this one.
    fn at_in(&self, world: &World, folder: &Path) -> Option<Where> {
        let found = world.found(folder)?;
        let folder = PathBuf::from(found.real);
        let declares = self.declares(&folder);
        Some(Where {
            declares: declares.map(|(folder, project)| (folder.to_owned(), project)),
            gits: found.gits,
            folder,
        })
    }

    /// What the rules answer a session in `folder` whose run is filed to `run`.
    pub(super) fn answers(&self, rules: &InForce, folder: &Path, run: ProjectId) -> Answers {
        self.answers_at(rules, &|| self.at(folder), run)
    }

    /// What the rules answer a session that asks at `at` and whose run is filed to `run`.
    pub(super) fn answers_at(
        &self,
        rules: &InForce,
        at: &dyn Fn() -> Option<Where>,
        run: ProjectId,
    ) -> Answers {
        let asker = Asker {
            run,
            at,
            found: &|path| self.world.found(path),
        };
        answers(&|case| rules.decide(case, &asker, case.raised_at))
    }
}

/// What the daemon holds from the confirmation on.
pub(super) struct Daemon {
    pub(super) confirmed: List,
    pub(super) lapsed: BTreeMap<RuleName, LapseCause>,
    asked: Vec<Asks>,
}

impl Daemon {
    /// One to which the person confirmed the list of `files`, with its first look at them.
    pub(super) fn confirmed(files: &Files) -> Self {
        assert_eq!(files.unread(), [], "a person can confirm it");
        let mut daemon = Self {
            confirmed: files.list.clone(),
            lapsed: BTreeMap::new(),
            asked: Vec::new(),
        };
        daemon.look(files);
        assert_eq!(
            daemon.lapsed,
            BTreeMap::new(),
            "what the person just confirmed lapsed, and does so each time\n{:#?}",
            files.world
        );
        daemon
    }

    /// Stops, and starts anew.
    pub(super) fn starts(&mut self) {
        self.asked.clear();
    }

    /// Looks at the files, and gives the rules in force.
    pub(super) fn look(&mut self, files: &Files) -> InForce {
        let stopped = files.stops(&self.confirmed);
        let found = |path: &Path| files.world.found(path);
        let said = compare(
            &self.confirmed,
            &self.lapsed,
            Declared {
                list: &files.list,
                projects: &files.projects,
                given: &Given::new(&self.confirmed, &files.claims, &found),
                reads: inbox::reads(&files.snapshot),
                stopped: &stopped,
                moved: &place::moved(&self.confirmed, &files.claims, &found),
                asked: &self.asked,
            },
        );
        for (cause, rules) in said.lapse {
            let rules = rules.into_iter().map(|rule| (rule, cause.clone()));
            self.lapsed.extend(rules);
        }
        let own = files.list.rules.iter();
        for rule in own.filter(|rule| rule.project.is_none() && !rule.form.answers()) {
            let projects = match &rule.holds_in {
                Reach::Everywhere => Vec::new(),
                Reach::Projects(held) => (files.projects.iter())
                    .filter(|at| held.contains(&at.project))
                    .cloned()
                    .collect(),
            };
            let rule = rule.clone();
            let asks = Asks { rule, projects };
            if !self.asked.contains(&asks) {
                self.asked.push(asks);
            }
        }
        said.in_force
    }

    /// `project` and those above it, nearest first.
    pub(super) fn upwards(&self, project: ProjectId) -> Vec<ProjectId> {
        let upwards = self
            .confirmed
            .upwards(project)
            .expect("a project of the list");
        upwards.into_iter().map(|one| one.at.project).collect()
    }
}

/// How long each of a few asks waits for a rule that answers it, or `None` where the person does.
pub(super) type Answers = Vec<Option<i64>>;

pub(super) fn answers(decide: &dyn Fn(&Case<'_>) -> Decision) -> Answers {
    let raised_at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let kind = |json: &str| serde_json::from_str::<NeedsYouKind>(json).expect("a kind");
    let permission =
        kind(r#"{"kind":"permission","request":"019af463-8f9b-7007-8203-040506070809"}"#);
    let question = kind(r#"{"kind":"question"}"#);
    let call = |tool, class, asked| Call {
        tool,
        class: Some(class),
        asked: Some(asked),
    };
    let asks = [
        (
            &permission,
            Some(call("Bash", &ToolClass::Execute, "cargo test")),
        ),
        (
            &permission,
            Some(call("Bash", &ToolClass::Execute, "git push origin main")),
        ),
        (
            &permission,
            Some(call("Read", &ToolClass::Read, "src/a.rs")),
        ),
        (&question, None),
    ];
    let wait = |(kind, call): (&NeedsYouKind, Option<Call<'_>>)| {
        let case = Case {
            kind,
            raised_at,
            recommended: call.is_none().then_some(0),
            call,
            projects: &[],
            reached: true,
            aside: false,
        };
        match decide(&case) {
            Decision::Now { .. } => Some(0),
            Decision::At { at, .. } => Some(at.unix_millis() - raised_at.unix_millis()),
            Decision::Person(_) => None,
        }
    };
    asks.into_iter().map(wait).collect()
}
