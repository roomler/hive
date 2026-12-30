//! What the project files of a snapshot hold a piece of work to: the accounts allowed and the caps
//! of money, of its project and of each project above it (`docs/concepts/project.md`, `[limits]`).
//!
//! A child only tightens what stands above it, so every cap of the line holds the work, and the
//! least of them binds ([`crate::budget`]). A seal stops the list of the accounts, as
//! [`super::accounts`] says. It stops no cap: totals still add up across a seal, so the work of a
//! sealed project spends of what the projects above it may spend.
//!
//! - `budget_per_run_usd` is the cap of each run of the project, and of each run below it in the
//!   tree ([`of_run`]). A run spends what the runs started inside it spend.
//! - `budget_per_day_usd` is the cap of the project on each day ([`of_days`]).
//!
//! A budget that the person sets by a command stands beside these and replaces none: the caller
//! weighs both.
//!
//! **The checkouts of one project** each hold a file of it, and each of those files holds the work,
//! the one of the checkout that the work runs in and every other. The file of a checkout tightens
//! what the others say and never loosens it, as a child does: an account has to be on each list,
//! the least cap binds, and the lists above are left aside only where each file seals the project,
//! while one that seals alone and has no list lets no account through. So a session that edits the
//! file of its own worktree gains nothing while another checkout is loaded, and a limit that the
//! person raises counts once each loaded checkout has it. [`of_list`] and [`of_cap`] name the file
//! that refuses. The routes of a request are another matter: those of its own checkout alone are its
//! project's ([`crate::rules::files::levels`]).
//!
//! **Files that disagree.** The checkouts of one project agree on its name and its parent, and a path
//! names one project. Where the files that are loaded do not, the limits are not known, and what is
//! known is the strictest of what they say: what stands above each file of a project holds, and where
//! two projects are declared at one path, both do. So no edit of the file of one checkout frees a
//! worker of what another loaded file says.
//!
//! **What the caller sees to.** The files of a checkout are read once it is added to the registry.
//! So the caller adds the checkout that the work runs in before it asks, and beside a worktree the
//! main checkout of its repository. Where the worktree is the only one that is loaded, its file
//! stands alone, and a session can write it. The projects of the line are those that the work counts
//! against ([`crate::budget::Work::projects`]), so that the cap of each of them holds it.
//!
//! **A file that does not read.** The registry keeps the last definition of a file that read once,
//! and that one holds. A file that never read gives no definition: its list, its seal and its caps
//! are lost, and with them its id, so nobody can say which project it is of. That is never taken
//! for a project with no limits. The limits are not known ([`Unread`] gives the problems), where
//!
//! - the registry was never loaded, or the checkout that the work runs in is none of its roots;
//! - the file of that checkout does not read;
//! - no file that reads declares the project, and some project file does not read, which may be its;
//! - the tree does not hold the project, since a project above it is declared by no file that
//!   reads, or since the files disagree about one of them;
//! - the tree holds it by the file that goes before the others, and one of these disagrees with it or
//!   with a project above it.
//!
//! A project that the person keeps in the home is known by its folder alone, and the folders are
//! found by a walk. So a folder at or below `projects` of the home that could not be listed, or that
//! lies too deep, is a project file that does not read, and the problem names the folder. A file
//! there that is no project file says nothing of any project.
//!
//! A file whose folder can no longer be listed holds by its last definition as well, in the home and
//! in a checkout, and a project that no file declares is refused then with the name of the folder. A
//! project file under a wrong name, as `Project.toml`, is one that does not read.
//!
//! A checkout whose file never read, of a project that another checkout declares, is not known to
//! be of it. The files that read hold the work then. A project whose file is gone is one that no
//! file declares: where every project file reads it has no limits.
//!
//! What is known holds all the same ([`Unread::line`]): the lists and the caps of the projects below
//! the file that does not read, and the caps of those above it, since a cap crosses every seal. The
//! lists above it do not, since that file may seal its project.

use std::collections::VecDeque;
use std::path::Path;

use hive_core::account::Account;
use hive_core::cost::Money;
use hive_core::id::{ProjectId, RunId};
use hive_core::name::ProjectName;
use hive_registry::file::{FilePath, PROJECTS, Root};
use hive_registry::kind::Loaded;
use hive_registry::kinds::project::{
    AccountSelector, ProjectDefinition, ProjectKind, ProjectPath, tree,
};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Origin, Snapshot};

use super::accounts::{Step, names};
use crate::budget::{Budget, Place};

/// What the files of one project say.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Limited {
    /// The project.
    pub project: ProjectId,
    /// What each of its files says, in the order of the snapshot.
    pub files: Vec<OfFile>,
    /// Whether its lists hold the work. They do not above a seal, and above a file that does not read
    /// nobody knows whether they do. Its caps hold in both.
    pub lists: bool,
}

/// What one project file says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct OfFile {
    /// The file, as a problem names it.
    pub file: String,
    /// Whether it seals the project.
    pub sealed: bool,
    /// The accounts that it allows, or `None` where it has no list.
    pub accounts: Option<Vec<AccountSelector>>,
    /// The cap of a run.
    pub per_run: Option<Money>,
    /// The cap of a day.
    pub per_day: Option<Money>,
}

impl OfFile {
    fn new(snapshot: &Snapshot, loaded: &Loaded<ProjectDefinition>) -> Self {
        let limits = &loaded.definition.limits;
        let shown = snapshot.shown(&loaded.origin, &loaded.path);
        Self {
            file: shown.unwrap_or_default().to_owned(),
            sealed: loaded.definition.sealed,
            accounts: (!limits.accounts.is_empty()).then(|| limits.accounts.clone()),
            per_run: limits.budget_per_run,
            per_day: limits.budget_per_day,
        }
    }

    /// Whether it lets an account through, or one that is not known.
    fn lets(&self, account: Option<&Account>) -> bool {
        match &self.accounts {
            Some(allowed) => names(allowed, account),
            None => !self.sealed,
        }
    }
}

impl Limited {
    /// Whether the lists of the projects above are left aside: where each file seals the project.
    fn seals(&self) -> bool {
        self.files.iter().all(|one| one.sealed)
    }

    /// The project as [`super::accounts::Line`] takes it: a step for each file that restricts the
    /// accounts, or one that restricts none, and no step where its lists do not hold. A seal is said
    /// by the projects above it, whose lists do not hold, and a step is sealed only where its file
    /// has no list and so lets no account through.
    pub fn steps(&self) -> Vec<Step> {
        if !self.lists {
            return Vec::new();
        }
        let step = |sealed: bool, accounts: Option<Vec<AccountSelector>>| Step {
            project: self.project,
            sealed,
            accounts,
        };
        let mut steps: Vec<Step> = self
            .files
            .iter()
            .filter(|one| one.accounts.is_some() || one.sealed)
            .map(|one| step(one.accounts.is_none(), one.accounts.clone()))
            .collect();
        if steps.is_empty() {
            steps.push(step(false, None));
        }
        steps
    }
}

/// What is known of a line whose limits are not, since a file of it does not read, or since the
/// tree leaves one of its projects out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unread {
    /// The projects of the line that files which read declare, nearest first. Those above the file
    /// that does not read hold the work by their caps and not by their lists ([`Limited::lists`]).
    pub line: Vec<Limited>,
    /// The problems, which name each file or folder. There is one at least.
    pub problems: Vec<Problem>,
}

/// The name of the project file below its root.
const PROJECT_FILE: &str = "project.toml";

/// The limits of `project` and of each project above it, nearest first. A project that no file
/// declares has no limits, where each project file reads. `own` is the checkout that the work runs
/// in, where it names one, as the snapshot spells the root ([`Snapshot::roots`]). It loosens
/// nothing: it is named so that work whose own file does not read, or was never asked for, is not
/// placed by the files of the other checkouts alone.
///
/// # Errors
///
/// The problems of the files that do not read, or that the tree leaves out, where the limits are
/// not known for them (the module doc), with what is known of the line all the same. The two are what
/// [`super::accounts::Line::Unread`] takes.
pub fn limited(
    snapshot: &Snapshot,
    project: ProjectId,
    own: Option<&Origin>,
) -> Result<Vec<Limited>, Unread> {
    let files = Projects {
        snapshot,
        loaded: snapshot.all::<ProjectKind>(),
    };
    let line = files.line(project);
    let of_own = files.not_loaded(own);
    if of_own.is_empty() {
        // Where files disagree the one of the work goes first too, for words that name a few.
        let of_own = files.loaded.iter().find(|one| Some(&one.origin) == own);
        let of_own = of_own.and_then(|one| snapshot.shown(&one.origin, &one.path));
        return line.map_err(|mut unread| {
            let is_another = |one: &Problem| Some(one.file.as_str()) != of_own;
            unread.problems.sort_by_key(is_another);
            unread
        });
    }
    let mut problems = of_own;
    let line = line.unwrap_or_else(|unread| {
        let more = unread.problems.into_iter();
        let more: Vec<Problem> = more.filter(|one| !problems.contains(one)).collect();
        problems.extend(more);
        unread.line
    });
    Err(Unread { line, problems })
}

/// The problems for which nobody knows what the project files of `checkouts` say, each once. It is what [`limited`]
/// says of a checkout that it is given, without the line of a project, so that many are asked for at the cost of one.
pub fn not_loaded(snapshot: &Snapshot, checkouts: &[Origin]) -> Vec<Problem> {
    let files = Projects {
        snapshot,
        loaded: snapshot.all::<ProjectKind>(),
    };
    let mut problems: Vec<Problem> = Vec::new();
    for one in checkouts.iter().flat_map(|one| files.not_loaded(Some(one))) {
        if !problems.contains(&one) {
            problems.push(one);
        }
    }
    problems
}

/// The project files of a snapshot.
struct Projects<'a> {
    snapshot: &'a Snapshot,
    /// The files that read, or read once.
    loaded: Vec<&'a Loaded<ProjectDefinition>>,
}

impl Projects<'_> {
    /// The limits of a project and of each project above it, by every file that is loaded.
    fn line(&self, project: ProjectId) -> Result<Vec<Limited>, Unread> {
        if self.of(project).next().is_none() {
            let problems = self.unread();
            return if problems.is_empty() {
                Ok(Vec::new())
            } else {
                Err(Unread {
                    line: Vec::new(),
                    problems,
                })
            };
        }
        let line = self.above(project);
        let tree = tree(self.snapshot);
        if tree.agreed().any(|one| one.id == project) {
            return Ok(line);
        }
        // The files that may leave the project out of the tree, or disagree with it, are those of the
        // projects of the line, and those of each other project of which one stands at a path of theirs:
        // where two files of that one disagree, the problem may be at the one that stands elsewhere. The
        // files that never read are told as well, one of which may be the parent that no file declares.
        let paths: Vec<&ProjectPath> = line
            .iter()
            .flat_map(|of| self.of(of.project))
            .map(|one| &one.definition.path)
            .collect();
        let of_line: Vec<&str> = self
            .loaded
            .iter()
            .filter(|one| {
                let mut of = self.of(one.definition.id);
                of.any(|file| paths.contains(&&file.definition.path))
            })
            .filter_map(|one| self.snapshot.shown(&one.origin, &one.path))
            .collect();
        let of_tree = tree.problems.into_iter();
        let mut problems: Vec<Problem> = of_tree
            .filter(|one| of_line.contains(&one.file.as_str()))
            .collect();
        problems.extend(self.unread());
        Err(Unread { line, problems })
    }

    /// The files of one project.
    fn of(&self, project: ProjectId) -> impl Iterator<Item = &Loaded<ProjectDefinition>> {
        let files = self.loaded.iter().copied();
        files.filter(move |one| one.definition.id == project)
    }

    /// What the files of one project say.
    fn limited(&self, project: ProjectId, lists: bool) -> Limited {
        let files = self.of(project);
        Limited {
            project,
            files: files.map(|one| OfFile::new(self.snapshot, one)).collect(),
            lists,
        }
    }

    /// The projects that hold the work of a project, itself and those above it, nearest first. Above it
    /// stands what each of its files gives as the path above it, and so on up from there: where the
    /// files of a project disagree about its path what stands above each of them holds, and where two
    /// projects are declared at one path both do. The caps hold on every way up. The lists of a
    /// project hold where one way up leads to it past no seal, and past no path that no file declares,
    /// whose file may be the one that does not read and may seal its project.
    fn above(&self, project: ProjectId) -> Vec<Limited> {
        let mut line: Vec<Limited> = Vec::new();
        let mut next = VecDeque::from([(project, true)]);
        while let Some((id, lists)) = next.pop_front() {
            let one = self.limited(id, lists);
            let above = lists && !one.seals();
            match line.iter_mut().find(|of| of.project == id) {
                Some(of) if of.lists || !lists => continue,
                // It was reached with its lists left aside, and this way they hold.
                Some(of) => of.lists = true,
                None => line.push(one),
            }
            for of in self.of(id) {
                let (mut path, mut lists) = (parent(of.definition.path.names()), above);
                while !path.is_empty() && self.at(path).next().is_none() {
                    lists = false;
                    path = parent(path);
                }
                next.extend(self.at(path).map(|id| (id, lists)));
            }
        }
        line
    }

    /// The projects that are declared at a path.
    fn at(&self, path: &[ProjectName]) -> impl Iterator<Item = ProjectId> {
        let files = self.loaded.iter();
        files
            .filter(move |one| one.definition.path.names() == path)
            .map(|one| one.definition.id)
    }

    /// The problems for which nobody knows what the checkout of the work says: the registry was
    /// never loaded, the checkout is none of its roots, or its file does not read.
    fn not_loaded(&self, own: Option<&Origin>) -> Vec<Problem> {
        let roots = self.snapshot.roots();
        let of_root = |root: &Root| root.folder().join(PROJECT_FILE).display().to_string();
        let own = match own {
            Some(Origin::Root(root)) => Some(root),
            Some(Origin::Shipped) | None => None,
        };
        let not = |file: &str, why: &str| vec![Problem::error(file, 1, 1, Code::Unreadable, why)];
        if !roots.iter().any(|root| matches!(root, Root::Home(_))) {
            return not(
                "<registry>",
                "the registry was not loaded yet, so nobody knows what any project file says",
            );
        }
        let Some(own) = own else {
            return Vec::new();
        };
        let problems = self.unread_of(own);
        if problems.is_empty() && !roots.contains(own) {
            return not(
                &of_root(own),
                "the checkout that the work runs in is not loaded, so nobody knows what its project file says",
            );
        }
        problems
    }

    /// The problems of every project file that does not read.
    fn unread(&self) -> Vec<Problem> {
        let roots = self.snapshot.roots().iter();
        roots
            .flat_map(|root| match root {
                Root::Home(home) => self.unread_of_home(home),
                // The walk of the home says these.
                Root::Kept { .. } => Vec::new(),
                Root::Repository(_) => self.unread_of(root),
            })
            .collect()
    }

    /// The problems of the project file of a root that gives no definition: those of the file
    /// itself, under its name in any case, and those of a folder that holds it and could not be
    /// read. None where the file reads, where it read once, and where there is none.
    fn unread_of(&self, root: &Root) -> Vec<Problem> {
        if self.reads(root) {
            return Vec::new();
        }
        let folder = root.folder();
        let is_file = |at: &Path| {
            let name = at.file_name().and_then(|name| name.to_str());
            at.parent() == Some(&folder)
                && name.is_some_and(|name| name.eq_ignore_ascii_case(PROJECT_FILE))
        };
        // The file under its own name comes first, where a system tells the cases apart.
        let mut problems = self.problems(|at, _| folder.starts_with(at) || is_file(at));
        problems.sort_by_key(|one| !one.file.as_str().ends_with(PROJECT_FILE));
        problems
    }

    /// The problems of the project files that the person keeps in a home, and of the folders that
    /// may hold one: each that stands at or below its `projects`, or above that, but for those of a
    /// file that is no project file.
    fn unread_of_home(&self, home: &Path) -> Vec<Problem> {
        let projects = home.join(PROJECTS);
        self.problems(|at, code| {
            projects.starts_with(at) || at.starts_with(&projects) && !self.says_nothing(at, code)
        })
    }

    /// Whether a problem below the kept projects says nothing of what a project file says: it is of
    /// a project file that reads, or read once, or of another file in the folder of a kept project.
    fn says_nothing(&self, at: &Path, code: Code) -> bool {
        self.snapshot.roots().iter().any(|root| {
            let below = match root {
                Root::Kept { .. } => at.strip_prefix(root.folder()).ok(),
                Root::Home(_) | Root::Repository(_) => None,
            };
            let Some(below) = below else {
                return false;
            };
            let names = below.components().map(|name| name.as_os_str().to_str());
            let names: Vec<&str> = names.map(Option::unwrap_or_default).collect();
            if names == [PROJECT_FILE] {
                return self.reads(root);
            }
            let is_read = FilePath::new(&names.join("/")).is_some_and(|path| {
                let origin = Origin::Root(root.clone());
                self.snapshot.shown(&origin, &path).is_some()
            });
            // A name that no path can hold may be a folder's, in which a project may be kept.
            let lost = |name: &&str| name.contains([char::REPLACEMENT_CHARACTER, '\\']);
            let of_no_kind = matches!(code, Code::UnknownFile | Code::NotBuilt);
            is_read || of_no_kind && !names.iter().any(lost)
        })
    }

    /// Whether the project file of a root reads, or read once.
    fn reads(&self, root: &Root) -> bool {
        let is = |origin: &Origin| matches!(origin, Origin::Root(of) if of == root);
        self.loaded.iter().any(|one| is(&one.origin))
    }

    /// The problems of the snapshot whose place and code fit.
    fn problems(&self, fits: impl Fn(&Path, Code) -> bool) -> Vec<Problem> {
        let problems = self.snapshot.problems().iter();
        problems
            .filter(|one| fits(Path::new(&one.file), one.code))
            .cloned()
            .collect()
    }
}

/// The path above a path, which is empty at the top.
fn parent(path: &[ProjectName]) -> &[ProjectName] {
    path.split_last().map_or(path, |(_, above)| above)
}

/// The steps of a line, as the two of [`super::accounts::Line`] take them.
pub fn steps(line: &[Limited]) -> Vec<Step> {
    line.iter().flat_map(Limited::steps).collect()
}

/// The budgets of a run whose project has the limits `line`, each once.
pub fn of_run(line: &[Limited], run: RunId) -> Vec<Budget> {
    let files = line.iter().flat_map(|one| &one.files);
    each_once(files.filter_map(|one| {
        Some(Budget {
            place: Place::Run(run),
            cap: one.per_run?,
        })
    }))
}

/// The budgets of a day of the projects of `line`, each once.
pub fn of_days(line: &[Limited]) -> Vec<Budget> {
    each_once(line.iter().flat_map(|one| {
        one.files.iter().filter_map(|file| {
            Some(Budget {
                place: Place::Project(one.project),
                cap: file.per_day?,
            })
        })
    }))
}

fn each_once(budgets: impl Iterator<Item = Budget>) -> Vec<Budget> {
    let mut once = Vec::new();
    for budget in budgets {
        if !once.contains(&budget) {
            once.push(budget);
        }
    }
    once
}

/// The files of a line that give a budget, which is one of [`of_run`] or [`of_days`]: what the caller
/// names to the person beside the budget of a refusal. None for a budget that no file of the line
/// gives, as one that the person set by a command.
pub fn of_cap<'a>(line: &'a [Limited], budget: &Budget) -> Vec<&'a str> {
    let gives = |one: &Limited, file: &OfFile| match budget.place {
        Place::Run(_) => file.per_run == Some(budget.cap),
        Place::Project(project) => one.project == project && file.per_day == Some(budget.cap),
        Place::Account(_) => false,
    };
    line.iter()
        .flat_map(|one| one.files.iter().filter(move |file| gives(one, file)))
        .map(|file| file.file.as_str())
        .collect()
}

/// The files of a line whose list or seal rules an account out, those of the nearest project that
/// does so: what the caller names to the person beside an account that the project may not use.
/// `account` is what [`super::accounts::through`] takes, and none is named where that lets it
/// through.
pub fn of_list<'a>(line: &'a [Limited], account: Option<&Account>) -> Vec<&'a str> {
    for one in line.iter().filter(|one| one.lists) {
        let files = one.files.iter().filter(|file| !file.lets(account));
        let files: Vec<&str> = files.map(|file| file.file.as_str()).collect();
        if !files.is_empty() {
            return files;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use hive_core::account::{AccountFields, AccountKind};
    use hive_core::id::{AccountId, RANDOM_BYTES};
    use hive_core::strategy::config;
    use hive_core::time::Timestamp;
    use hive_registry::file::{Memory, Root};
    use hive_registry::kinds::every;
    use hive_registry::kinds::project::AccountSelector;
    use hive_registry::registry::load;
    use proptest::prelude::*;

    use super::super::accounts::through;
    use super::*;

    /// The ids of the projects of these tests, by their last digit.
    fn id(digit: u8) -> ProjectId {
        format!("019b0000-0000-7000-8000-00000000001{digit}")
            .parse()
            .unwrap_or_else(|error| panic!("an id: {error:?}"))
    }

    fn repository(folder: &str) -> Root {
        Root::Repository(Path::new("work").join(folder))
    }

    fn dollars(text: &str) -> Money {
        Money::from_dollars(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn tagged(tag: &str) -> Vec<AccountSelector> {
        vec![AccountSelector::Tag(
            tag.parse()
                .unwrap_or_else(|error| panic!("{tag}: {error:?}")),
        )]
    }

    /// A snapshot of repositories, each by its folder, the last digit of its project's id, and the
    /// rest of its project file. A digit of 0 is a checkout with no project file.
    fn snapshot(files: &[(&str, u8, &str)]) -> Snapshot {
        let memory = Memory::new();
        let mut roots = vec![Root::Home(PathBuf::from("home"))];
        for (folder, digit, text) in files {
            let text = format!("id = \"{}\"\n{text}", id(*digit));
            let path = Path::new("work").join(folder).join(".hive/project.toml");
            if *digit > 0 {
                memory.write(&path, text.as_bytes());
            }
            roots.push(repository(folder));
        }
        load(&every(), &roots, &memory)
    }

    const TOP: &str = "name = \"top\"\n[limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = 80\naccounts = [\"tag:work\"]\n";
    const BELOW: &str =
        "name = \"below\"\nparent = \"top\"\nsealed = true\n[limits]\nbudget_per_run_usd = 10\n";

    fn line(snapshot: &Snapshot, project: u8, own: Option<&str>) -> Vec<Limited> {
        let own = own.map(|folder| Origin::Root(repository(folder)));
        limited(snapshot, id(project), own.as_ref())
            .unwrap_or_else(|problems| panic!("the limits of {project} are known: {problems:?}"))
    }

    #[test]
    fn every_cap_of_the_line_holds_a_run_and_each_project_has_its_own_day() {
        let snapshot = snapshot(&[("top", 1, TOP), ("below", 2, BELOW)]);
        let line = line(&snapshot, 2, None);
        let run = Timestamp::from_unix_millis(1_797_895_800_000)
            .map(|at| RunId::new(at, [5; RANDOM_BYTES]))
            .unwrap_or_else(|error| panic!("a time: {error}"));
        let budget = |place, cap| Budget {
            place,
            cap: dollars(cap),
        };
        assert_eq!(
            of_run(&line, run),
            [budget(Place::Run(run), "10"), budget(Place::Run(run), "40")]
        );
        assert_eq!(of_days(&line), [budget(Place::Project(id(1)), "80")]);
        // The checkout that the work names changes nothing where its file reads.
        assert_eq!(self::line(&snapshot, 2, Some("below")), line);
    }

    #[test]
    fn the_steps_carry_the_lists_that_hold_nearest_first() {
        let step = |project: u8, sealed: bool, accounts: Option<&str>| Step {
            project: id(project),
            sealed,
            accounts: accounts.map(tagged),
        };
        let open = "name = \"open\"\nparent = \"top\"\n";
        let snapshot = snapshot(&[("top", 1, TOP), ("below", 2, BELOW), ("open", 3, open)]);
        assert_eq!(
            steps(&line(&snapshot, 3, None)),
            [step(3, false, None), step(1, false, Some("work"))]
        );
        // The list above a seal is left aside, and a sealed project with no list lets nothing
        // through.
        let line = line(&snapshot, 2, None);
        assert_eq!(steps(&line), [step(2, true, None)]);
        assert_eq!(
            line.iter().map(|one| one.lists).collect::<Vec<_>>(),
            [true, false]
        );
    }

    /// The project file of the repository in a folder, as a problem names it.
    fn file(folder: &str) -> String {
        let file = repository(folder).folder().join(PROJECT_FILE);
        file.display().to_string()
    }

    /// The steps of the first project of a line: whether each is sealed, and its tag.
    fn first(line: &[Limited]) -> Vec<(bool, Option<Vec<AccountSelector>>)> {
        let steps = line[0].steps().into_iter();
        steps.map(|step| (step.sealed, step.accounts)).collect()
    }

    /// A project file with a list of one tag, a cap of a run and one of a day.
    fn checkout(tag: &str, cap: &str, sealed: bool) -> String {
        format!(
            "name = \"one\"\nparent = \"top\"\nsealed = {sealed}\n[limits]\nbudget_per_run_usd = {cap}\nbudget_per_day_usd = {cap}\naccounts = [\"tag:{tag}\"]\n"
        )
    }

    #[test]
    fn each_file_of_a_project_holds_the_work_whatever_checkout_it_runs_in() {
        let (main, tree) = (checkout("work", "40", false), checkout("own", "10", false));
        let top = "name = \"top\"\n[limits]\nbudget_per_run_usd = 40\n";
        let files = [("top", 2, top), ("main", 1, &*main), ("tree", 1, &*tree)];
        let snapshot = snapshot(&files);
        let run = Place::Run(RunId::new(Timestamp::MIN, [5; RANDOM_BYTES]));
        let Place::Run(id_of_run) = run else {
            panic!("a run");
        };
        let budget = |place, cap| Budget {
            place,
            cap: dollars(cap),
        };
        let every = line(&snapshot, 1, None);
        for own in ["main", "tree"] {
            assert_eq!(line(&snapshot, 1, Some(own)), every, "{own}");
        }
        assert_eq!(
            first(&every),
            [(false, Some(tagged("work"))), (false, Some(tagged("own")))]
        );
        // A cap that two files give is one budget, and both are named for it.
        assert_eq!(
            of_run(&every, id_of_run),
            [budget(run, "40"), budget(run, "10")]
        );
        assert_eq!(of_cap(&every, &budget(run, "10")), [file("tree")]);
        assert_eq!(
            of_cap(&every, &budget(run, "40")),
            [file("main"), file("top")]
        );
        let day = |digit| Place::Project(id(digit));
        assert_eq!(
            of_days(&every),
            [budget(day(1), "40"), budget(day(1), "10")]
        );
        assert_eq!(of_cap(&every, &budget(day(1), "40")), [file("main")]);
        // One of another project, of another cap, and of an account: no file gives it.
        let account = AccountId::new(Timestamp::MIN, [1; RANDOM_BYTES]);
        for other in [
            budget(day(2), "40"),
            budget(day(1), "20"),
            budget(Place::Account(account), "40"),
        ] {
            assert_eq!(of_cap(&every, &other), Vec::<&str>::new(), "{other:?}");
        }
    }

    /// An account with a tag.
    fn account(tag: &str) -> Account {
        let account = Account::new(AccountFields {
            id: AccountId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
            name: "one".parse().unwrap_or_else(|_| panic!("a name")),
            provider: "anthropic".parse().unwrap_or_else(|_| panic!("a provider")),
            kind: AccountKind::Api,
            fingerprint: None,
            tags: vec![tag.parse().unwrap_or_else(|_| panic!("{tag}"))],
        });
        account.unwrap_or_else(|error| panic!("{tag}: {error:?}"))
    }

    #[test]
    fn a_seal_leaves_the_lists_above_aside_only_where_each_file_seals() {
        let top = "name = \"top\"\n[limits]\naccounts = [\"tag:work\"]\n";
        let bare = |sealed: bool| format!("name = \"one\"\nparent = \"top\"\nsealed = {sealed}\n");
        let lists = |tag: &str, sealed: bool| checkout(tag, "1", sealed);
        // What the files of the main checkout and of a worktree say, and, for an account with the
        // tag `work`, for one with the tag `own` and for one that is not known, the files that rule
        // it out.
        let (none, main, tree) = (Vec::new(), || file("main"), || file("tree"));
        let above = || vec![file("top")];
        for (case, of_main, of_tree, work, own, unknown) in [
            (
                "no list",
                bare(false),
                bare(false),
                none.clone(),
                above(),
                above(),
            ),
            (
                "one seals and lists",
                bare(false),
                lists("own", true),
                vec![tree()],
                above(),
                vec![tree()],
            ),
            (
                "one seals alone",
                bare(false),
                bare(true),
                vec![tree()],
                vec![tree()],
                vec![tree()],
            ),
            (
                "one lists, one seals alone",
                lists("work", false),
                bare(true),
                vec![tree()],
                vec![main(), tree()],
                vec![main(), tree()],
            ),
            (
                "both seal, one lists",
                lists("own", true),
                bare(true),
                vec![main(), tree()],
                vec![tree()],
                vec![main(), tree()],
            ),
            (
                "both seal and list",
                lists("own", true),
                lists("own", true),
                vec![main(), tree()],
                none.clone(),
                vec![main(), tree()],
            ),
            (
                "both list",
                lists("work", false),
                lists("work", false),
                none.clone(),
                vec![main(), tree()],
                vec![main(), tree()],
            ),
        ] {
            let snapshot = snapshot(&[
                ("main", 1, &*of_main),
                ("top", 2, top),
                ("tree", 1, &*of_tree),
            ]);
            let line = line(&snapshot, 1, Some("tree"));
            for (account, by) in [
                (Some(account("work")), work),
                (Some(account("own")), own),
                (None, unknown),
            ] {
                let tags = account.as_ref().map(|one| &one.tags);
                assert_eq!(of_list(&line, account.as_ref()), by, "{case}: {tags:?}");
                // The steps, which the enforcement asks, say the same.
                let lets = through(account.as_ref(), &steps(&line));
                assert_eq!(lets, by.is_empty(), "{case}: {tags:?}");
            }
        }
    }

    #[test]
    fn a_session_that_edits_the_file_of_its_worktree_gains_nothing() {
        let top = "name = \"top\"\n[limits]\naccounts = [\"tag:own\"]\n";
        let main = checkout("own", "10", false);
        let raised = checkout("own", "999", false);
        let client = checkout("client", "999", true);
        for (case, tree) in [
            ("no limits", "name = \"one\"\nparent = \"top\"\n"),
            ("another project", "name = \"other\"\n"),
            ("a higher cap", &raised),
            ("another list and a seal", &client),
        ] {
            let digit = if case == "another project" { 3 } else { 1 };
            let snapshot = snapshot(&[("main", 1, &*main), ("top", 2, top), ("tree", digit, tree)]);
            let line = line(&snapshot, 1, Some("tree"));
            let caps = of_days(&line);
            let least = caps.iter().map(|budget| budget.cap).min();
            assert_eq!(least, Some(dollars("10")), "{case}");
            let client = account("client");
            assert!(!through(Some(&client), &steps(&line)), "{case}");
            assert!(
                of_list(&line, Some(&client)).contains(&&*file("main")),
                "{case}"
            );
        }
    }

    /// The files that the limits of a project are not known for, each once and by its folder.
    fn unknown(snapshot: &Snapshot, project: u8, own: Option<&str>) -> Vec<String> {
        let own = own.map(|folder| Origin::Root(repository(folder)));
        let Err(Unread { problems, .. }) = limited(snapshot, id(project), own.as_ref()) else {
            panic!("the limits of {project} are not known");
        };
        assert!(!problems.is_empty(), "a refusal names a file");
        let mut folders: Vec<String> = Vec::new();
        for problem in problems {
            let folder = Path::new(&problem.file)
                .strip_prefix("work")
                .ok()
                .and_then(|below| below.components().next())
                .map(|name| name.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_else(|| panic!("a file of a repository: {problem:?}"));
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        folders
    }

    /// What is known all the same of the limits that are not: each project of the line by the last
    /// digit of its id, with an exclamation mark where it is sealed, and the lists of its files, or
    /// that its caps alone hold.
    fn known(snapshot: &Snapshot, project: u8, own: Option<&str>) -> Vec<String> {
        let own = own.map(|folder| Origin::Root(repository(folder)));
        let Err(Unread { line, problems }) = limited(snapshot, id(project), own.as_ref()) else {
            panic!("the limits of {project} are not known");
        };
        assert!(!problems.is_empty(), "a refusal names a file");
        let of = |one: &Limited| {
            let digit = one.project.to_string().pop().unwrap_or('?');
            if !one.lists {
                assert_eq!(one.steps(), [], "no list of it is known to hold");
                return format!("{digit} by its caps");
            }
            let mut text = format!("{digit}{}", if one.seals() { "!" } else { "" });
            for list in one.steps().iter().filter_map(|step| step.accounts.as_ref()) {
                for one in list {
                    let AccountSelector::Tag(tag) = one else {
                        panic!("a tag: {one:?}");
                    };
                    text.push_str(&format!(" {tag}"));
                }
            }
            text
        };
        line.iter().map(of).collect()
    }

    /// The rest of a project file that does not read: its list names an account in a repository.
    const BROKEN: &str = "name = \"one\"\nsealed = true\n[limits]\naccounts = [\"own\"]\n";

    #[test]
    fn a_project_that_no_file_declares_has_no_limits_where_every_file_reads() {
        let snapshot = snapshot(&[("top", 1, TOP), ("bare", 0, "")]);
        assert_eq!(limited(&snapshot, id(3), None), Ok(Vec::new()));
        let bare = Origin::Root(repository("bare"));
        assert_eq!(limited(&snapshot, id(3), Some(&bare)), Ok(Vec::new()));
    }

    #[test]
    fn a_checkout_that_is_not_loaded_is_never_one_with_no_limits() {
        let one = "name = \"one\"\n[limits]\naccounts = [\"tag:own\"]\n";
        let snapshot = snapshot(&[("main", 1, one)]);
        // Of the project of another checkout, and of one that no file declares.
        for (project, line) in [(1, vec!["1 own"]), (3, Vec::new())] {
            assert_eq!(unknown(&snapshot, project, Some("tree")), ["tree"]);
            assert_eq!(known(&snapshot, project, Some("tree")), line);
        }
        let tree = Origin::Root(repository("tree"));
        let unread = limited(&snapshot, id(1), Some(&tree)).expect_err("no root");
        assert_eq!(unread.problems.len(), 1);
        assert_eq!(unread.problems[0].file, file("tree"));
        assert!(unread.problems[0].message.contains("is not loaded"));
        // Nothing was read yet: every project is one of which nobody knows.
        for own in [None, Some(&tree)] {
            let unread = limited(&Snapshot::default(), id(1), own).expect_err("no home");
            assert_eq!(unread.line, []);
            assert!(unread.problems[0].message.contains("was not loaded yet"));
        }
    }

    #[test]
    fn a_file_that_never_read_is_never_a_project_with_no_limits() {
        let broken = snapshot(&[("one", 1, BROKEN), ("top", 2, TOP), ("bare", 0, "")]);
        for own in [None, Some("one"), Some("bare")] {
            assert_eq!(unknown(&broken, 1, own), ["one"], "{own:?}");
        }
        // A project that a file declares is held by it, whatever another project's file says.
        assert_eq!(line(&broken, 2, None).len(), 1);
        // The checkout that the work runs in is asked first, also where another one reads.
        let two = snapshot(&[("main", 1, "name = \"one\"\n"), ("tree", 1, BROKEN)]);
        assert_eq!(unknown(&two, 1, Some("tree")), ["tree"]);
        assert_eq!(line(&two, 1, Some("main")).len(), 1);
        assert_eq!(line(&two, 1, None).len(), 1);
    }

    #[test]
    fn a_file_above_that_never_read_leaves_the_limits_unknown_across_a_seal_too() {
        // The caps of the project above hold the sealed one as well.
        let above = "name = \"top\"\n[limits]\naccounts = [\"own\"]\n";
        let snapshot = snapshot(&[("below", 2, BELOW), ("top", 1, above)]);
        for own in [None, Some("below")] {
            assert_eq!(unknown(&snapshot, 2, own), ["below", "top"], "{own:?}");
            // Its own seal and its own cap hold all the same.
            assert_eq!(known(&snapshot, 2, own), ["2!"], "{own:?}");
        }
    }

    #[test]
    fn below_a_file_that_does_not_read_all_is_known_and_above_it_the_caps_are() {
        let of = |name: &str, parent: &str, rest: &str| {
            format!("name = \"{name}\"\n{parent}\n{rest}[limits]\naccounts = [\"tag:{name}\"]\n")
        };
        let top = of("top", "", "");
        let middle = of("middle", "parent = \"top\"", "");
        let below = of("below", "parent = \"top/middle\"", "");
        let leaf = of("leaf", "parent = \"top/middle/below\"", "sealed = true\n");
        let files = |middle: &str, below: &str| {
            snapshot(&[
                ("top", 1, &top),
                ("middle", 2, middle),
                ("below", 3, below),
                ("leaf", 4, &leaf),
            ])
        };
        assert_eq!(line(&files(&middle, &below), 4, None).len(), 4);
        // The list of the top reads, and the file between may seal its project. The leaf does.
        let broken = files(BROKEN, &below);
        assert_eq!(
            known(&broken, 4, None),
            ["4! leaf", "3 by its caps", "1 by its caps"]
        );
        assert_eq!(
            known(&broken, 3, Some("below")),
            ["3 below", "1 by its caps"]
        );
        assert_eq!(
            known(&files(&middle, BROKEN), 4, None),
            ["4! leaf", "2 by its caps", "1 by its caps"]
        );
        // No file above it is named for its list, which is not known to hold.
        let unread = limited(&broken, id(3), None).expect_err("a file that does not read");
        assert_eq!(
            of_list(&unread.line, Some(&account("below"))),
            Vec::<&str>::new()
        );
        assert_eq!(
            of_list(&unread.line, Some(&account("top"))),
            [file("below")]
        );
        // Of the project of the broken file itself nothing is known.
        assert_eq!(known(&broken, 2, None), Vec::<String>::new());
    }

    #[test]
    fn where_files_disagree_what_stands_above_each_of_them_holds() {
        let of = |name: &str, parent: &str| {
            format!("name = \"{name}\"\n{parent}\n[limits]\naccounts = [\"tag:{name}\"]\n")
        };
        let top = of("top", "");
        let middle = of("middle", "parent = \"top\"");
        let below = of("below", "parent = \"top/middle\"");
        // Two projects of one path above: either may be the parent, so both hold.
        let twice = snapshot(&[
            ("a", 1, &top),
            ("b", 5, &top),
            ("middle", 2, &middle),
            ("below", 3, &below),
        ]);
        assert_eq!(
            known(&twice, 3, None),
            ["3 below", "2 middle", "1 top", "5 top"]
        );
        // Two checkouts that disagree about the parent.
        let moved = of("below", "parent = \"top\"");
        let apart = snapshot(&[
            ("top", 1, &top),
            ("middle", 2, &middle),
            ("main", 3, &below),
            ("tree", 3, &moved),
        ]);
        for own in [None, Some("main"), Some("tree")] {
            assert_eq!(
                known(&apart, 3, own),
                ["3 below below", "2 middle", "1 top"]
            );
            assert_eq!(unknown(&apart, 3, own), ["tree"]);
        }
        // One takes the parent out, and one gives it another name.
        for edited in [of("below", ""), of("other", "parent = \"top/middle\"")] {
            let files = [
                ("top", 1, &*top),
                ("middle", 2, &middle),
                ("main", 3, &below),
            ];
            let edited = snapshot(&[&files[..], &[("tree", 3, &edited)]].concat());
            let known = known(&edited, 3, Some("tree"));
            assert_eq!(known[1..], ["2 middle", "1 top"], "{known:?}");
        }
        // Another project takes the path of the one above, and seals.
        let sealed = of("top", "").replace("[limits]", "sealed = true\n[limits]");
        let taken = snapshot(&[
            ("top", 1, &top),
            ("middle", 2, &middle),
            ("below", 3, &below),
            ("tree", 5, &sealed),
        ]);
        assert_eq!(
            known(&taken, 3, None),
            ["3 below", "2 middle", "1 top", "5! top"]
        );
        // One of them says that the project stands above where the other one has it.
        let up = "name = \"middle\"\nparent = \"top\"\n";
        let above = snapshot(&[
            ("top", 1, &top),
            ("middle", 2, &middle),
            ("main", 3, &below),
            ("tree", 3, up),
        ]);
        assert_eq!(known(&above, 3, None), ["3 below", "2 middle", "1 top"]);
        // The files of one above disagree: what stands above each of its paths holds, and the file
        // at the other path is the one that is named.
        let elsewhere = snapshot(&[
            ("top", 1, &top),
            ("middle", 2, &middle),
            ("tree", 2, "name = \"middle\"\n"),
            ("below", 3, &below),
        ]);
        assert_eq!(known(&elsewhere, 3, None), ["3 below", "2 middle", "1 top"]);
        assert_eq!(unknown(&elsewhere, 3, None), ["tree"]);
        // One way up passes a seal, or a path that no file declares, and the other does not.
        let seals = middle.replace("[limits]", "sealed = true\n[limits]");
        for (between, second) in [
            (("middle", 2, &*seals), "2! middle"),
            (("other", 5, "name = \"other\"\n"), "1 top"),
        ] {
            for files in [
                [("main", 3, &*below), ("tree", 3, &*moved)],
                [("a", 3, &*moved), ("b", 3, &*below)],
            ] {
                let two = snapshot(&[&files[..], &[("top", 1, &*top), between]].concat());
                let known = known(&two, 3, None);
                assert!(known.contains(&second.to_owned()), "{known:?}");
                assert!(known.contains(&"1 top".to_owned()), "{known:?}");
            }
        }
        // The short way up passes a seal, or a path that no file declares, and so it leads to the
        // middle first, with its list left aside. On the long way that list holds, and so does the
        // one of what stands above the middle, which was reached before as well.
        let under = |name: &str, parent: &str, rest: &str| {
            format!("name = \"{name}\"\nparent = \"{parent}\"\n{rest}")
        };
        let short = under("below", "top/middle/near", "");
        let long = under("below", "top/middle/far/farther", "");
        let near = under("near", "top/middle", "sealed = true\n");
        let far = under("far", "top/middle", "");
        let farther = under("farther", "top/middle/far", "");
        let files = [
            ("top", 1, &*top),
            ("middle", 2, &*middle),
            ("far", 6, &*far),
            ("farther", 7, &*farther),
            ("main", 3, &*short),
            ("tree", 3, &*long),
        ];
        for between in [&[("near", 5, &*near)][..], &[]] {
            let late = known(&snapshot(&[&files[..], between].concat()), 3, None);
            assert!(late.contains(&"2 middle".to_owned()), "{late:?}");
            assert!(late.contains(&"1 top".to_owned()), "{late:?}");
        }
    }

    /// A project file: the last digit of its project's id and the rest of it. A project may stand at
    /// several paths, and a path may name several projects. Some do not read.
    fn drawn() -> impl Strategy<Value = (u8, String)> {
        let path = proptest::sample::select(vec![
            "name = \"top\"\n",
            "name = \"middle\"\nparent = \"top\"\n",
            "name = \"below\"\nparent = \"top/middle\"\n",
            "name = \"below\"\nparent = \"top\"\n",
            "name = \"middle\"\n",
        ]);
        let list = proptest::option::of(proptest::sample::select(vec!["work", "own"]));
        let cap = || proptest::option::of(1_u8..=3);
        let reads = proptest::bool::weighted(0.9);
        let sealed = proptest::bool::weighted(0.3);
        (1_u8..=3, path, sealed, list, cap(), cap(), reads).prop_map(
            |(digit, path, sealed, list, run, day, reads)| {
                let mut text = format!("{path}sealed = {sealed}\n[limits]\n");
                if let Some(tag) = list {
                    text.push_str(&format!("accounts = [\"tag:{tag}\"]\n"));
                }
                for (name, cap) in [("run", run), ("day", day)] {
                    if let Some(cap) = cap {
                        text.push_str(&format!("budget_per_{name}_usd = {cap}\n"));
                    }
                }
                (digit, if reads { text } else { BROKEN.to_owned() })
            },
        )
    }

    proptest! {
        #![proptest_config(config())]

        /// Whatever one more file says, and wherever it stands among the others, each limit that the
        /// others give holds still. So no edit of one file frees a worker of what another says. And
        /// what refuses the work names a file.
        #[test]
        fn one_more_file_frees_the_work_of_nothing_that_the_others_say(
            others in proptest::collection::vec(drawn(), 1..=4),
            more in drawn(),
            at in 0_usize..=4,
        ) {
            const FOLDERS: [&str; 5] = ["a", "b", "c", "d", "e"];
            let named = |files: &[(u8, String)]| {
                let files: Vec<(&str, u8, &str)> = FOLDERS
                    .into_iter()
                    .zip(files)
                    .map(|(folder, (digit, text))| (folder, *digit, text.as_str()))
                    .collect();
                snapshot(&files)
            };
            let mut all = others.clone();
            all.insert(at.min(others.len()), more);
            let run = RunId::new(Timestamp::MIN, [5; RANDOM_BYTES]);
            let tags = [Some(account("work")), Some(account("own")), Some(account("third")), None];
            let both = [named(&others), named(&all)];
            for project in 1..=3 {
                let [before, after] = both.each_ref().map(|snapshot| {
                    limited(snapshot, id(project), None).map_err(|unread| {
                        let named = unread.problems.iter().all(|one| !one.file.is_empty());
                        assert!(named && !unread.problems.is_empty(), "a refusal names a file");
                        unread.line
                    }).unwrap_or_else(|line| line)
                });
                let caps = |line: &[Limited]| [of_run(line, run), of_days(line)].concat();
                for cap in caps(&before) {
                    prop_assert!(caps(&after).contains(&cap), "{project}: {cap:?}");
                }
                for line in [&before, &after] {
                    for cap in caps(line) {
                        prop_assert!(!of_cap(line, &cap).is_empty(), "{cap:?} is of no file");
                    }
                    for account in &tags {
                        let lets = through(account.as_ref(), &steps(line));
                        prop_assert_eq!(lets, of_list(line, account.as_ref()).is_empty());
                    }
                }
                for account in &tags {
                    let lets = |line: &[Limited]| through(account.as_ref(), &steps(line));
                    prop_assert!(lets(&before) || !lets(&after), "{project}: {before:?} {after:?}");
                }
            }
        }
    }

    #[test]
    fn beside_a_checkout_that_does_not_read_the_others_say_what_they_say() {
        let main = "name = \"one\"\nparent = \"top\"\n[limits]\naccounts = [\"tag:own\"]\n";
        let snapshot = snapshot(&[("top", 2, TOP), ("main", 1, main), ("tree", 1, BROKEN)]);
        // A seal in the file that does not read would loosen nothing, so the list above holds too.
        assert_eq!(known(&snapshot, 1, Some("tree")), ["1 own", "2 work"]);
        assert_eq!(unknown(&snapshot, 1, Some("tree")), ["tree"]);
        // Where the file above does not read either, both are told, that of the checkout first.
        let both = self::snapshot(&[("top", 2, BROKEN), ("main", 1, main), ("tree", 1, BROKEN)]);
        assert_eq!(unknown(&both, 1, Some("tree")), ["tree", "main", "top"]);
        // What the checkout that reads says holds then as well.
        assert_eq!(known(&both, 1, Some("tree")), ["1 own"]);
        assert_eq!(line(&snapshot, 1, Some("main")).len(), 2);
    }

    #[test]
    fn a_project_outside_the_tree_is_told_with_the_files_that_disagree() {
        // No file declares the parent.
        let orphan = snapshot(&[("below", 2, BELOW), ("other", 3, "name = \"other\"\n")]);
        assert_eq!(unknown(&orphan, 2, None), ["below"]);
        // Two files give the parent two ids, so the fault stands in neither file of the work.
        let twice = snapshot(&[("a", 1, TOP), ("b", 3, TOP), ("below", 2, BELOW)]);
        assert_eq!(unknown(&twice, 2, None), ["b"]);
        // The parent has another name now, and an old worktree of it is loaded still, before or
        // after it. The one that stands later is told, the one of the old path among them.
        let old = TOP.replace("\"top\"", "\"old\"");
        for (first, second) in [(TOP, &*old), (&*old, TOP)] {
            let renamed = snapshot(&[("a", 1, first), ("below", 2, BELOW), ("z", 1, second)]);
            assert_eq!(unknown(&renamed, 2, None), ["z"]);
            assert_eq!(known(&renamed, 2, None), ["2!", "1 by its caps"]);
        }
        // Another project outside the tree is none of the work's.
        let lost = "name = \"lost\"\nparent = \"nobody\"\n";
        let two = snapshot(&[("below", 2, BELOW), ("lost", 4, lost)]);
        assert_eq!(unknown(&two, 2, None), ["below"]);
    }

    /// The tree holds each of these projects, by the file that goes before the one that disagrees.
    #[test]
    fn a_project_of_the_tree_with_which_a_file_disagrees_is_told_with_that_file() {
        let memory = Memory::new();
        for (folder, digit, name) in [("top", 1, "top"), ("top/one", 2, "one")] {
            let path = Path::new("home/projects").join(folder).join("project.toml");
            let text = format!(
                "id = \"{}\"\n[limits]\naccounts = [\"tag:{name}\"]\n",
                id(digit)
            );
            memory.write(&path, text.as_bytes());
        }
        let clone = format!("id = \"{}\"\nname = \"one\"\n", id(2));
        memory.write(Path::new("work/clone/.hive/project.toml"), clone.as_bytes());
        let roots = [Root::Home(PathBuf::from("home")), repository("clone")];
        for (roots, is_known) in [(&roots[..1], true), (&roots, false)] {
            let snapshot = load(&every(), roots, &memory);
            let projects = tree(&snapshot).projects;
            assert!(projects.iter().any(|one| one.id == id(2)), "{projects:?}");
            assert_eq!(limited(&snapshot, id(2), None).is_ok(), is_known);
            assert!(limited(&snapshot, id(1), None).is_ok());
            if !is_known {
                assert_eq!(known(&snapshot, 2, None), ["2 one", "1 top"]);
                assert_eq!(unknown(&snapshot, 2, None), ["clone"]);
            }
        }
        // Two clones of another project disagree about its name, and one of them takes the name of the
        // project above the work. The problem is at the other one, which gives no path of the line.
        let taken = snapshot(&[
            ("a", 5, "name = \"top\"\n"),
            ("b", 5, "name = \"other\"\n"),
            ("below", 2, BELOW),
            ("top", 1, TOP),
        ]);
        let projects = tree(&taken).projects;
        assert!(projects.iter().any(|one| one.id == id(2)), "{projects:?}");
        for project in [1, 2] {
            assert_eq!(unknown(&taken, project, None), ["b"], "{project}");
        }
    }

    #[test]
    fn a_kept_project_that_never_read_is_told_and_no_other_file_of_the_home_is() {
        let memory = Memory::new();
        let load = || load(&every(), &[Root::Home(PathBuf::from("home"))], &memory);
        // The router's file of the home does not read, which says nothing of any project.
        memory.write(Path::new("home/router.toml"), b"tier = \n");
        let of_router = load();
        assert!(
            !of_router.problems().is_empty(),
            "the router's file is told"
        );
        assert_eq!(limited(&of_router, id(1), None), Ok(Vec::new()));
        let kept = Path::new("home/projects/app/project.toml");
        memory.write(kept, b"id = \n");
        let snapshot = load();
        let unread = limited(&snapshot, id(1), None).expect_err("the kept project never read");
        let problems = unread.problems.iter();
        let files: Vec<&Path> = problems.map(|one| Path::new(&one.file)).collect();
        assert_eq!(files, [kept]);
    }

    #[test]
    fn a_file_beside_a_kept_projects_own_says_nothing_of_any_project() {
        let memory = Memory::new();
        let write = |path: &str, text: &str| {
            memory.write(&Path::new("home/projects").join(path), text.as_bytes());
        };
        let kept = |digit: u8| format!("id = \"{}\"\n", id(digit));
        write("clients/project.toml", &kept(1));
        write("clients/acme/project.toml", &kept(2));
        // A file of the router and a role that do not read, and a file that no kind reads.
        write("clients/acme/router.toml", "tier = \n");
        write("clients/acme/roles/reviewer.md", "no front matter");
        write("clients/acme/README.md", "What Acme wants.");
        // Two project files of one id read, and the tree tells of them.
        write("one/project.toml", &kept(4));
        write("two/project.toml", &kept(4));
        let load = || load(&every(), &[Root::Home(PathBuf::from("home"))], &memory);
        let snapshot = load();
        let told = |name: &str| {
            snapshot
                .problems()
                .iter()
                .any(|one| one.file.ends_with(name))
        };
        let twice = Path::new("two").join("project.toml").display().to_string();
        for name in ["router.toml", "reviewer.md", "README.md", &*twice] {
            assert!(told(name), "{name} is told");
        }
        assert_eq!(limited(&snapshot, id(3), None), Ok(Vec::new()));
        assert_eq!(line(&snapshot, 2, None).len(), 2);
        // The project file of one of them does not read.
        write("clients/acme/project.toml", "id = \n");
        let snapshot = load();
        for (project, line) in [(3, 0), (2, 0)] {
            let unread = limited(&snapshot, id(project), None).expect_err("a file never read");
            assert_eq!(unread.line.len(), line);
            let acme = Path::new("home/projects/clients/acme/project.toml");
            assert!(
                unread
                    .problems
                    .iter()
                    .all(|one| Path::new(&one.file) == acme)
            );
        }
        assert_eq!(line(&snapshot, 1, None).len(), 1);
    }

    #[test]
    fn a_checkout_with_no_file_is_held_by_the_files_of_the_other_checkouts() {
        let other = ("other", 3, "name = \"other\"\n");
        let snapshot = snapshot(&[("top", 1, TOP), other, ("bare", 0, "")]);
        for own in ["bare", "other"] {
            let line = line(&snapshot, 1, Some(own));
            assert_eq!(first(&line), [(false, Some(tagged("work")))], "{own}");
            assert_eq!(line[0].files[0].per_run, Some(dollars("40")), "{own}");
        }
    }
}
