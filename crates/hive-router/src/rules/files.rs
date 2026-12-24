//! The join with the registry (B11): the policy of a request made from the router's files of a
//! snapshot, and the spellings of the models that the price table names.
//!
//! A run keeps the snapshot that it started with, so its policy is made from the files of that
//! snapshot alone, in the order of [`super::order`]:
//!
//! - the request's project and every project above it by the project files, nearest first,
//!   sealed or not (D2 of B19), one [`Level`] each, and none for a project that no file declares,
//!   as the one that the home keeps for the work of a folder that no project declares (D16 of
//!   B19);
//! - the home's file as the installation's own, and the file that Hive ships.
//!
//! A project may have several checkouts, each with a router file of its own. Where the request
//! names its own checkout, that checkout's file alone is its project's: for a session, the
//! checkout of its workspace, which the daemon names (D15 of B19). For a project above, and
//! for the request's project where no checkout is named, the files of every checkout make one
//! level, in the order of the snapshot, so that of two rules of one name, of two defaults and of
//! two dials of one harness and one tier, the first checkout's stands. A checkout that is none of the
//! project, as one whose file a session gave another id, is taken as none named, where another file
//! declares the project.
//!
//! A checkout that leaves the project of its session unknown withholds the policy, and a launch waits for
//! it: one of which no project file loaded, whether it broke, is gone or cannot be read, and one with
//! whatever file where none declares the project any more. A session can write such a file, and the
//! installation's file alone would then place its work, without the pins of the projects above.
//!
//! A project that has not the place that it had withholds the policy as well, where the caller kept that
//! place ([`ways_from`], [`super::stood`]).
//!
//! A router file in reach that never loaded withholds the policy too (D14 of B19), and a launch waits for
//! it ([`super::ways::Why`]): the file of the request's project, of a project above it or of the
//! installation, which the snapshot holds with its problems alone. A policy made without it, and without
//! its pins, would be recorded for good.
//! A file that loaded once and no longer loads keeps its last definition in the snapshot, and the
//! policy is made with that.
//!
//! **Files that disagree.** The project files that are loaded may disagree about a project
//! (`hive_registry::kinds::project`, Files that disagree). Then the project has more than one place, or
//! a place more than one project, and each choice makes a way up of its own ([`ways`]). A way is what the
//! files would give if those that say so were the only ones: of each project on it the router's files
//! count that stand beside a project file which gives the project that place. So a file that disagrees
//! brings its own router file into its own way alone, where it replaces no rule, pin or dial of
//! another. The home keeps a project or a repository does, never both, so the two are two places also
//! where their paths are one. A way on which a parent is declared by no file is left out where another is
//! left. By which way a request is placed is
//! [`super::ways`]'s: never by one that gives it more than the right one does.
//!
//! A rule of a file becomes a rule of the policy whole: its `PathGlob` a `PathPattern` and its
//! kind a `TaskKind`, which take the same texts as the registry's (the properties of this module
//! hold that), and its name, its pin, its role, its tier, its harness and its ladder as written.
//! A dial costs what [`crate::tiers::cost_of`] gives its model by the price table of the snapshot
//! at the time of the decision.
//!
//! Two spellings are one model where one `[[model]]` of the price table lists both
//! ([`spellings`]). The registry keeps the rows of each spelling and not the lists, so the lists
//! are read from the table that Hive ships, by the reader of the registry. A spelling that only
//! the home's table writes is in no list: drift is then not judged, and is counted apart, never
//! as no drift.

use std::collections::BTreeSet;

use hive_core::id::ProjectId;
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_registry::file::{FilePath, Root};
use hive_registry::format::{Format, read};
use hive_registry::kind::{Kind, Loaded};
use hive_registry::kinds::prices::{self, PricesFile, PricesKind};
use hive_registry::kinds::project::{ProjectKind, ProjectPath, project_of};
use hive_registry::kinds::router::{RouterDefinition, RouterKind, Rule, TierDial};
use hive_registry::problem::{Problem, Severity};
use hive_registry::registry::{Origin, Snapshot};

use super::order::{DialDef, Level, Levels, RuleDef};
use super::stood::{Now, Stood};
use super::ways::{self, Ways, Why};
use crate::contract::{PathPattern, Policy, TaskKind, When};
use crate::shadow::drift::Spellings;
use crate::tiers::{UNPRICED, cost_of};

/// The files that a request of a project is placed by, in a snapshot, where every way up gives the same
/// ([`ways`]): `None` where there is no policy, and while files disagree and their ways differ. No launch may
/// ask this, since the two are not the same for one: it asks [`ways`] and [`Ways::of`].
pub fn levels(snapshot: &Snapshot, project: ProjectId, own: Option<&Origin>) -> Option<Levels> {
    ways(snapshot, project, own).agreed()
}

/// The levels of each way up that the loaded files give a project (the module doc, Files that
/// disagree), and why a launch waits, where it does whatever they say: where a router file in reach never
/// loaded (D14 of B19), where the checkout `own` leaves the project unknown, where no file declares the
/// parent on the one way that there is, and where no way is left. A project that no file declares is
/// placed by the installation's file and the shipped one alone (D16 of B19), so a home without a router
/// file is placed by the shipped one.
///
/// It knows no place that the project had, so whoever starts work asks [`ways_from`].
pub fn ways(snapshot: &Snapshot, project: ProjectId, own: Option<&Origin>) -> Ways {
    ways_from(snapshot, project, own, None)
}

/// The levels as [`ways`] gives them, of a project that had the place `kept` ([`super::stood`]). A way up
/// that gives it another place counts for nothing. Where no loaded file gives it that place, a launch
/// waits, also where no file declares the project any more. A checkout `own` of which no project file
/// loaded is named first where a file stands there, since the person then mends that file.
pub fn ways_from(
    snapshot: &Snapshot,
    project: ProjectId,
    own: Option<&Origin>,
    kept: Option<&Stood>,
) -> Ways {
    let places = places(snapshot);
    let mut ends = Vec::new();
    for place in places.iter().filter(|one| one.id == project) {
        up(&places, vec![place], &mut ends);
    }
    if let Some(kept) = kept {
        let stands = |way: &Way<'_>| Stood::of(way).is_some_and(|at| at.above == kept.above);
        if !ends.iter().any(stands) {
            return Ways {
                levels: Vec::new(),
                waits: Some(moved(snapshot, own, kept, &ends)),
            };
        }
        ends.retain(stands);
    }
    if let Some(own) = own
        && (ends.is_empty() || project_of(snapshot, own).is_none())
    {
        return Ways {
            levels: Vec::new(),
            waits: Some(Why::Unknown {
                file: project_file(own),
            }),
        };
    }
    if ends.is_empty() {
        ends.push(Way {
            chain: Vec::new(),
            end: End::Top,
        });
    }
    if ends.len() > ways::MOST {
        ends.clear();
    }
    // Asked of each way, also of one that is passed over.
    let mut chains = ends.iter().map(|way| &way.chain);
    let never = chains.find_map(|chain| never_loaded(snapshot, chain, own));
    let mut levels = Vec::new();
    for way in ends.iter().filter(|way| matches!(way.end, End::Top)) {
        let of = levels_of(snapshot, &way.chain, own);
        levels.extend(of.filter(|of| !levels.contains(of)));
    }
    let shared = |own: &Place| (places.iter()).any(|one| one.id != project && one.path == own.path);
    let shared = (places.iter()).any(|one| one.id == project && shared(one));
    let waits = match (never, ends.pop().map(|way| way.end)) {
        (Some(file), _) => Some(Why::NeverLoaded { file }),
        (None, Some(End::Undeclared(parent))) if ends.is_empty() && !shared => {
            Some(Why::Undeclared { parent })
        }
        (None, _) => levels.is_empty().then_some(Why::Disagree),
    };
    Ways { levels, waits }
}

/// The pins of the router files of a project, each name once and in the order in which they are asked: those
/// that hold for all work below it, each whole, since a pin that matches less or names no harness any more is
/// another pin. A file that never loaded gives none.
pub fn pins(snapshot: &Snapshot, project: ProjectId) -> Vec<Rule> {
    let places = places(snapshot);
    let of_it = |origin: &Origin| {
        (places.iter()).any(|place| place.id == project && place.origins.contains(origin))
    };
    let mut names = BTreeSet::new();
    files_of(&snapshot.all::<RouterKind>(), of_it)
        .into_iter()
        .flat_map(|file| &file.rules)
        .filter(|rule| names.insert(rule.name.clone()) && rule.pin)
        .cloned()
        .collect()
}

/// Why a launch waits for a project of which no file gives the place `kept`, where the files give it `ends`.
fn moved(snapshot: &Snapshot, own: Option<&Origin>, kept: &Stood, ends: &[Way<'_>]) -> Why {
    // The file of the own checkout that stands and does not load is the one to mend.
    let broken = own.filter(|own| {
        let stands = || FilePath::new(PROJECT_FILE).and_then(|path| snapshot.shown(own, &path));
        project_of(snapshot, own).is_none() && stands().is_some()
    });
    if let Some(own) = broken {
        return Why::Unknown {
            file: project_file(own),
        };
    }
    if let [
        Way {
            end: End::Undeclared(parent),
            ..
        },
    ] = ends
    {
        return Why::Undeclared {
            parent: parent.clone(),
        };
    }
    let mut stood = ends.iter().map(Stood::of);
    let now = match stood.next() {
        None => Now::Gone,
        Some(Some(first)) if stood.all(|other| other.is_some_and(|at| at.above == first.above)) => {
            Now::At(first.path)
        }
        Some(_) => Now::Open,
    };
    Why::Moved {
        project: kept.path.clone(),
        now,
    }
}

/// The project file of a root, by its path there.
const PROJECT_FILE: &str = "project.toml";

/// The project file of a checkout, wherever the snapshot has it from and also where none stands there.
fn project_file(checkout: &Origin) -> String {
    match checkout {
        Origin::Root(root) => root.folder().join(PROJECT_FILE).display().to_string(),
        Origin::Shipped => PROJECT_FILE.to_owned(),
    }
}

/// A place that the loaded files give a project, with the folders of the files that do.
pub(super) struct Place {
    pub(super) id: ProjectId,
    pub(super) path: ProjectPath,
    /// Whether the home keeps the project there.
    kept: bool,
    origins: Vec<Origin>,
}

/// Each place that a loaded project file gives a project, in the order of the snapshot.
pub(super) fn places(snapshot: &Snapshot) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for file in snapshot.all::<ProjectKind>() {
        let (id, path) = (file.definition.id, &file.definition.path);
        let kept = matches!(file.origin, Origin::Root(Root::Kept { .. }));
        let same = |one: &&mut Place| (one.id, one.kept) == (id, kept) && one.path == *path;
        match places.iter_mut().find(same) {
            Some(place) => place.origins.push(file.origin.clone()),
            None => places.push(Place {
                id,
                path: path.clone(),
                kept,
                origins: vec![file.origin.clone()],
            }),
        }
    }
    places
}

/// A way up from a project: its places, nearest first, and where it ends.
pub(super) struct Way<'a> {
    pub(super) chain: Vec<&'a Place>,
    pub(super) end: End,
}

/// Where a way up ends.
pub(super) enum End {
    /// At the top.
    Top,
    /// Below this parent, which no file declares.
    Undeclared(ProjectPath),
    /// Below a place of a project that stands on the way already: no files that agree give one project
    /// two places.
    Twice,
}

/// Adds the end of each way that leads on up from the last place of `chain`. It stops past the most ways
/// that are asked.
pub(super) fn up<'a>(places: &'a [Place], chain: Vec<&'a Place>, ends: &mut Vec<Way<'a>>) {
    if ends.len() > ways::MOST {
        return;
    }
    let Some(parent) = chain.last().and_then(|last| last.path.parent()) else {
        ends.push(Way {
            chain,
            end: End::Top,
        });
        return;
    };
    let mut above = places.iter().filter(|one| one.path == parent).peekable();
    if above.peek().is_none() {
        ends.push(Way {
            chain,
            end: End::Undeclared(parent),
        });
        return;
    }
    for place in above {
        let mut chain = chain.clone();
        if chain.iter().any(|one| one.id == place.id) {
            ends.push(Way {
                chain,
                end: End::Twice,
            });
        } else {
            chain.push(place);
            up(places, chain, ends);
        }
    }
}

/// Whether the router file of a root counts for the project at a step of a way: one beside a project file
/// that gives the project that place, and of the request's own project the one of the checkout `own`
/// alone, where that is one of the checkouts of the way.
fn counts(chain: &[&Place], at: usize, own: Option<&Origin>, origin: &Origin) -> bool {
    let own = own.filter(|own| at == 0 && chain[at].origins.contains(own));
    own.map_or_else(|| chain[at].origins.contains(origin), |own| own == origin)
}

fn home(origin: &Origin) -> bool {
    matches!(origin, Origin::Root(Root::Home(_)))
}

/// The levels of one way, by the router files that loaded.
fn levels_of(snapshot: &Snapshot, chain: &[&Place], own: Option<&Origin>) -> Option<Levels> {
    let routers = snapshot.all::<RouterKind>();
    let mut levels = Levels::default();
    for (at, place) in chain.iter().enumerate() {
        let files = files_of(&routers, |origin| counts(chain, at, own, origin));
        levels.projects.push(level(Some(place.id), &files)?);
    }
    levels.installation = level(None, &files_of(&routers, home))?;
    let shipped = files_of(&routers, |origin| *origin == Origin::Shipped);
    levels.shipped = level(None, &shipped)?;
    Some(levels)
}

/// The first router file in reach on a way, of the home or of the files that Hive ships that never
/// loaded, as a problem names it. Such a file stands in the snapshot with its problems alone, and no
/// definition. One that nobody read, as a link out of its checkout or round a loop, is known by the error
/// that the registry says of it alone.
fn never_loaded(snapshot: &Snapshot, chain: &[&Place], own: Option<&Origin>) -> Option<String> {
    let in_reach =
        |origin: &Origin| home(origin) || (0..chain.len()).any(|at| counts(chain, at, own, origin));
    let paths = |origin: &Origin| -> Vec<FilePath> {
        match origin {
            Origin::Root(root) => RouterKind
                .layout()
                .patterns
                .iter()
                .filter(|pattern| pattern.scope == root.scope())
                .filter_map(|pattern| FilePath::new(pattern.glob))
                .collect(),
            Origin::Shipped => RouterKind
                .shipped()
                .iter()
                .filter_map(|file| FilePath::new(file.path))
                .collect(),
        }
    };
    snapshot
        .roots()
        .iter()
        .map(|root| Origin::Root(root.clone()))
        .filter(in_reach)
        .chain(core::iter::once(Origin::Shipped))
        .find_map(|origin| {
            paths(&origin).iter().find_map(|path| {
                if snapshot.find::<RouterKind>(&origin, path).is_some() {
                    return None;
                }
                let refused = |root: &Root| {
                    let file = path.under(&root.folder()).display().to_string();
                    let of = |one: &Problem| one.severity == Severity::Error && one.file == file;
                    snapshot.problems().iter().any(of).then_some(file)
                };
                let shown = snapshot.shown(&origin, path).map(str::to_owned);
                shown.or_else(|| match &origin {
                    Origin::Root(root) => refused(root),
                    Origin::Shipped => None,
                })
            })
        })
}

/// The router files of the roots that `wanted` takes, in the order of the snapshot.
fn files_of<'a>(
    routers: &[&'a Loaded<RouterDefinition>],
    wanted: impl Fn(&Origin) -> bool,
) -> Vec<&'a RouterDefinition> {
    (routers.iter())
        .filter(|router| wanted(&router.origin))
        .map(|router| &router.definition)
        .collect()
}

/// The policy of a request of a project at a time, by [`levels`] and [`Levels::policy`], each dial
/// costed by the price table of the snapshot at that time, or [`UNPRICED`] where the snapshot has
/// none. `None` where there is no policy and while files disagree, as [`levels`] says, so no launch may
/// ask this.
pub fn policy(
    snapshot: &Snapshot,
    project: ProjectId,
    own: Option<&Origin>,
    at: Timestamp,
) -> Option<Policy> {
    let levels = levels(snapshot, project, own)?;
    let list = prices::of(snapshot);
    let cost = |model: &DialSetting| {
        list.as_ref()
            .map_or(UNPRICED, |list| cost_of(&list.table, model, at))
    };
    Some(levels.policy(&cost))
}

/// One level of the files of one project, or of the installation's own or the shipped one where
/// `project` is `None`: their rules, the first default and harness that one of them names, and
/// their dials, file by file in the order given. A rule whose name an earlier file of the level
/// holds is left out, pin or not, so that the level holds each name once, the first checkout's,
/// before [`Levels::routes`] puts its pins first. `None` where a rule is not one of the router's.
fn level(project: Option<ProjectId>, files: &[&RouterDefinition]) -> Option<Level> {
    let mut level = Level {
        project,
        ..Level::default()
    };
    for file in files {
        for rule in &file.rules {
            if level.rules.iter().any(|kept| kept.name == rule.name) {
                continue;
            }
            level.rules.push(rule_def(rule)?);
        }
        level.default = level.default.or(file.default);
        level.harness = level.harness.take().or_else(|| file.harness.clone());
        level.dials.extend(file.tiers.iter().map(dial_def));
    }
    Some(level)
}

/// A rule of a router file as a rule of the policy: `None` where a pattern of its paths is no
/// `PathPattern` or its kind no `TaskKind`, which the properties of this module hold never happens
/// to a rule that the registry read.
pub fn rule_def(rule: &Rule) -> Option<RuleDef> {
    let mut when = When::default();
    when.role.clone_from(&rule.role);
    when.kind = match &rule.kind {
        Some(kind) => Some(TaskKind::new(kind.as_str())?),
        None => None,
    };
    when.paths = rule
        .paths
        .iter()
        .map(|glob| PathPattern::new(glob.as_str()))
        .collect::<Option<Vec<_>>>()?;
    Some(RuleDef {
        name: rule.name.clone(),
        pin: rule.pin,
        when,
        tier: rule.tier,
        harness: rule.harness.clone(),
        ladder: rule.ladder.clone(),
    })
}

/// A dial of a router file as a dial of a level.
fn dial_def(dial: &TierDial) -> DialDef {
    DialDef {
        harness: dial.harness.clone(),
        tier: dial.tier,
        model: dial.model.clone(),
        effort: dial.effort.clone(),
    }
}

/// The spellings of each model of the price table that Hive ships, in the order of the table: one
/// list for each `[[model]]`, of every spelling of it that is a setting of a dial.
pub fn shipped_models() -> Vec<Vec<DialSetting>> {
    PricesKind
        .shipped()
        .iter()
        .filter_map(|file| read::<PricesFile>(Format::Toml, file.text).ok())
        .flat_map(|file| file.fields.models)
        .map(|model| {
            model
                .names
                .into_iter()
                .filter_map(|name| DialSetting::try_from(name).ok())
                .collect()
        })
        .collect()
}

/// Which spellings are one model, by the lists of [`shipped_models`].
pub fn spellings() -> Spellings {
    Spellings::of_models(&shipped_models())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use hive_core::name::{HarnessName, RuleName};
    use hive_core::placement::{Tier, TierSource};
    use hive_core::strategy::config;
    use hive_registry::file::Memory;
    use hive_registry::kind::Kinds;
    use hive_registry::kinds::every;
    use hive_registry::kinds::project::tree;
    use hive_registry::kinds::router::PathGlob;
    use hive_registry::registry::load;
    use hive_registry::value::PlainName;
    use proptest::prelude::*;

    use super::*;
    use crate::contract::{For, Request, Router};
    use crate::rules::matcher::matched;

    /// The ids of the projects of these tests, by their last digit.
    fn id(digit: u8) -> ProjectId {
        format!("019b0000-0000-7000-8000-00000000001{digit}")
            .parse()
            .unwrap_or_else(|error| panic!("an id: {error:?}"))
    }

    fn name(text: &str) -> RuleName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a rule name: {error:?}"))
    }

    fn harness(text: &str) -> HarnessName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a harness: {error:?}"))
    }

    /// The folder of a repository of these tests.
    fn repo(folder: &str) -> PathBuf {
        Path::new("work").join(folder)
    }

    /// The root of a repository of these tests.
    fn checkout(folder: &str) -> Origin {
        Origin::Root(Root::Repository(repo(folder)))
    }

    /// Files in memory: a home, and repositories that each declare a project and may hold a
    /// router file.
    struct Files {
        memory: Memory,
        roots: Vec<Root>,
    }

    impl Files {
        fn new() -> Self {
            Self {
                memory: Memory::new(),
                roots: vec![Root::Home(PathBuf::from("home"))],
            }
        }

        /// The home's router file.
        fn home(self, router: &str) -> Self {
            self.memory
                .write(&Path::new("home").join("router.toml"), router.as_bytes());
            self
        }

        /// A repository in `folder` that declares the project `digit` of this name and parent,
        /// sealed or not, with this router file where it is not empty.
        fn project(
            mut self,
            folder: &str,
            digit: u8,
            path: (&str, Option<&str>),
            sealed: bool,
            router: &str,
        ) -> Self {
            let (name, parent) = path;
            let hive = repo(folder).join(".hive");
            let parent = parent.map_or(String::new(), |parent| format!("parent = \"{parent}\"\n"));
            let declared = format!(
                "id = \"{}\"\nname = \"{name}\"\n{parent}sealed = {sealed}\n",
                id(digit)
            );
            self.memory
                .write(&hive.join("project.toml"), declared.as_bytes());
            if !router.is_empty() {
                self.memory
                    .write(&hive.join("router.toml"), router.as_bytes());
            }
            self.roots.push(Root::Repository(repo(folder)));
            self
        }

        fn snapshot(&self) -> Snapshot {
            self.loaded(&every())
        }

        fn loaded(&self, kinds: &Kinds) -> Snapshot {
            load(kinds, &self.roots, &self.memory)
        }
    }

    /// A router file of one rule that matches every request, a pin or not, at a tier.
    fn one_rule(rule: &str, pin: bool, tier: &str) -> String {
        format!("[[rule]]\nname = \"{rule}\"\npin = {pin}\ntier = \"{tier}\"\n")
    }

    /// The names of the routes of the levels, each with the last digit of its project.
    fn named(levels: &Levels) -> Vec<(String, Option<ProjectId>)> {
        levels
            .routes()
            .iter()
            .map(|route| (route.name.to_string(), route.project))
            .collect()
    }

    /// The tree root, root/mid and root/mid/leaf, each in its own repository with a file of one
    /// plain rule and one pin, and a home with one of each too, or with no router file.
    fn three_deep(sealed_mid: bool, home: bool) -> Files {
        let file = |plain: &str, pin: &str| {
            format!(
                "{}\n{}",
                one_rule(plain, false, "fast"),
                one_rule(pin, true, "max")
            )
        };
        let files = Files::new();
        let files = if home {
            files.home(&file("home-rule", "home-pin"))
        } else {
            files
        };
        files
            .project(
                "root",
                1,
                ("root", None),
                false,
                &file("root-rule", "root-pin"),
            )
            .project(
                "mid",
                2,
                ("mid", Some("root")),
                sealed_mid,
                &file("mid-rule", "mid-pin"),
            )
            .project(
                "leaf",
                3,
                ("leaf", Some("root/mid")),
                false,
                &file("leaf-rule", "leaf-pin"),
            )
    }

    fn expected(pairs: &[(&str, Option<ProjectId>)]) -> Vec<(String, Option<ProjectId>)> {
        pairs
            .iter()
            .map(|(text, project)| ((*text).to_owned(), *project))
            .collect()
    }

    #[test]
    fn the_levels_follow_the_tree_from_the_project_up_then_the_home_then_the_shipped_file() {
        let files = three_deep(false, true);
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let levels = levels(&snapshot, id(3), None).unwrap_or_else(|| panic!("the levels"));
        let projects: Vec<Option<ProjectId>> =
            levels.projects.iter().map(|level| level.project).collect();
        assert_eq!(projects, [Some(id(3)), Some(id(2)), Some(id(1))]);
        assert_eq!(levels.installation.project, None);
        assert_eq!(levels.installation.rules.len(), 2);
        assert!(
            levels.shipped.rules.is_empty(),
            "the shipped file holds no rule"
        );
        assert_eq!(levels.shipped.default, Some(Tier::Standard));
        assert!(!levels.shipped.dials.is_empty());
        assert_eq!(
            named(&levels),
            expected(&[
                ("home-pin", None),
                ("root-pin", Some(id(1))),
                ("mid-pin", Some(id(2))),
                ("leaf-pin", Some(id(3))),
                ("leaf-rule", Some(id(3))),
                ("mid-rule", Some(id(2))),
                ("root-rule", Some(id(1))),
                ("home-rule", None),
            ])
        );
        // The middle project reaches up and not down.
        let middle = levels_in(&snapshot, id(2));
        assert_eq!(
            named(&middle),
            expected(&[
                ("home-pin", None),
                ("root-pin", Some(id(1))),
                ("mid-pin", Some(id(2))),
                ("mid-rule", Some(id(2))),
                ("root-rule", Some(id(1))),
                ("home-rule", None),
            ])
        );
    }

    fn levels_in(snapshot: &Snapshot, project: ProjectId) -> Levels {
        levels(snapshot, project, None).unwrap_or_else(|| panic!("the levels of {project}"))
    }

    /// D2 of B19 through the files: a pin of a project above a sealed project holds in it and
    /// below it, before their own rules.
    #[test]
    fn a_pin_above_a_sealed_project_holds_below_it_through_the_files() {
        let files = three_deep(true, false);
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let sealed = tree(&snapshot)
            .projects
            .iter()
            .any(|project| project.id == id(2) && project.sealed);
        assert!(sealed, "the middle project is sealed");
        for below in [id(2), id(3)] {
            let reach = levels_in(&snapshot, below);
            assert_eq!(
                reach.projects.last().map(|level| level.project),
                Some(Some(id(1)))
            );
            let policy = reach.policy(&|_| 0);
            let tiered = matched(&policy, &Request::new(For::Launch, below));
            assert_eq!(
                (tiered.tier, tiered.source),
                (
                    Tier::Max,
                    TierSource::Rule {
                        rule: name("root-pin"),
                        project: Some(id(1))
                    }
                )
            );
        }
    }

    #[test]
    fn a_project_that_the_tree_does_not_hold_has_no_levels() {
        let files = Files::new()
            .project(
                "lost",
                4,
                ("lost", Some("nowhere")),
                false,
                &one_rule("r", false, "fast"),
            )
            .project("kept", 5, ("kept", None), false, "");
        let snapshot = files.snapshot();
        assert!(
            levels(&snapshot, id(4), None).is_none(),
            "an unknown parent"
        );
        assert!(levels(&snapshot, id(5), None).is_some());
    }

    /// A project that no file declares, as the one that the home keeps for the runs of a folder
    /// that no project declares, is placed by the installation's file and the shipped one alone
    /// (D16 of B19). No checkout is its own.
    #[test]
    fn a_project_that_no_file_declares_is_placed_by_the_installations_and_the_shipped_files() {
        let files = Files::new()
            .home(&one_rule("home-pin", true, "fast"))
            .project(
                "kept",
                5,
                ("kept", None),
                false,
                &one_rule("kept-rule", false, "bulk"),
            );
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let undeclared = levels(&snapshot, id(6), None)
            .unwrap_or_else(|| panic!("the levels of a project that no file declares"));
        assert!(undeclared.projects.is_empty(), "no level of a project");
        assert_eq!(named(&undeclared), expected(&[("home-pin", None)]));
        assert_eq!(
            undeclared.default_tier(),
            Tier::Standard,
            "the shipped default"
        );
        assert!(
            levels(&snapshot, id(6), Some(&checkout("kept"))).is_none(),
            "its own checkout is of another project"
        );
        let at = prices::of(&snapshot)
            .unwrap_or_else(|| panic!("the shipped prices"))
            .as_of();
        let placed = policy(&snapshot, id(6), None, at).unwrap_or_else(|| panic!("a policy"));
        assert!(
            placed
                .dial(&harness("claude-code"), Tier::Standard)
                .is_some(),
            "the shipped dials"
        );
        // A snapshot of no root at all holds the shipped files, and they place such a project.
        let bare = Files {
            memory: Memory::new(),
            roots: Vec::new(),
        }
        .snapshot();
        assert!(policy(&bare, id(6), None, at).is_some());
    }

    /// A router file in reach that never loaded withholds the policy (D14 of B19): the file of a
    /// project above, of the request's own project or of the installation. A policy made without
    /// it, and without its pins, would be recorded for good. A file out of reach changes nothing.
    #[test]
    fn a_router_file_in_reach_that_never_loaded_withholds_the_policy() {
        let broken = "[[rule]]\nname = \"media\"\npin = true\ntier = \"max\"\n\n\
                      [[rule]]\nname = \"typo\"\ntier = \"maxx\"\n";
        let above = Files::new()
            .project("root", 1, ("root", None), false, broken)
            .project("leaf", 2, ("leaf", Some("root")), false, "");
        let snapshot = above.snapshot();
        assert!(!snapshot.problems().is_empty(), "the file has a mistake");
        assert_eq!(levels(&snapshot, id(2), None), None, "a parent's file");
        assert_eq!(
            levels(&snapshot, id(1), None),
            None,
            "the project's own file"
        );

        let home = Files::new()
            .home(broken)
            .project("root", 1, ("root", None), false, "");
        assert_eq!(
            levels(&home.snapshot(), id(1), None),
            None,
            "the installation's file"
        );

        let checkouts = Files::new()
            .project("leaf", 2, ("leaf", None), false, "")
            .project("leaf-2", 2, ("leaf", None), false, broken);
        let snapshot = checkouts.snapshot();
        assert!(
            levels(&snapshot, id(2), Some(&checkout("leaf"))).is_some(),
            "another checkout of the request's own project is out of reach"
        );
        assert!(
            levels(&snapshot, id(2), None).is_none(),
            "where the request names no checkout, every checkout of its project is in reach"
        );

        let beside = Files::new()
            .project("root", 1, ("root", None), false, "")
            .project("leaf", 2, ("leaf", Some("root")), false, "")
            .project("other", 3, ("other", Some("root")), false, broken);
        assert!(
            levels(&beside.snapshot(), id(2), None).is_some(),
            "the file of a project beside is out of reach"
        );
    }

    /// The person's own file pins reviewers to `fast` and says what `fast` is on the harness;
    /// the file of the project's repository says that `fast` is the top model at the top effort.
    /// The installation's dial stands (D13 of B19), so no project changes what a pin of the
    /// person's own file places. A tier that the installation's file does not define is the
    /// project's to define.
    #[test]
    fn a_project_below_does_not_change_what_the_persons_pin_places() {
        let home = "[[rule]]\nname = \"cheap-reviews\"\npin = true\nmatch = { role = \"reviewer\" }\ntier = \"fast\"\n\n\
                    [tiers.claude-code]\nfast = { model = \"claude-haiku-5-5\", effort = \"low\" }\n";
        let repository = "[tiers.claude-code]\n\
                          fast = { model = \"claude-opus-5-5\", effort = \"max\" }\n\
                          bulk = { model = \"model-of-the-repository\" }\n";
        let files = Files::new()
            .home(home)
            .project("shop", 1, ("shop", None), false, repository);
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let at = prices::of(&snapshot)
            .unwrap_or_else(|| panic!("the shipped prices"))
            .as_of();
        let placed = policy(&snapshot, id(1), Some(&checkout("shop")), at)
            .unwrap_or_else(|| panic!("a policy"));
        let facts = crate::shadow::decide::Facts {
            session: crate::shadow::world::session_id(1),
            agent: crate::shadow::world::agent_id(1),
            run: crate::shadow::world::run_id(1),
            project: id(1),
            started_at: at,
            role: Some(hive_core::spine::AgentRole::Role {
                role: "reviewer"
                    .parse()
                    .unwrap_or_else(|error| panic!("{error:?}")),
            }),
            found: hive_core::placement::Placement::new(
                hive_core::placement::PlacementFields::Observed {
                    harness: harness("claude-code"),
                    node: crate::shadow::world::node_id(1),
                    workspace: crate::shadow::world::workspace_id(1),
                    model: None,
                    effort: None,
                    account: None,
                },
            )
            .unwrap_or_else(|error| panic!("{error}")),
        };
        let decided =
            crate::shadow::decide::decide(&crate::rules::Rules::new(placed.clone()), &facts)
                .unwrap_or_else(|refused| panic!("{refused}"))
                .decided
                .placement;
        assert_eq!(
            decided.reason.tier,
            TierSource::Rule {
                rule: name("cheap-reviews"),
                project: None
            }
        );
        assert_eq!(
            (
                decided.tier,
                decided.model.as_str(),
                decided.effort.as_ref().map(DialSetting::as_str)
            ),
            (Tier::Fast, "claude-haiku-5-5", Some("low")),
            "the repository's dial placed the person's pin on another model and effort"
        );
        let bulk = placed
            .dial(&harness("claude-code"), Tier::Bulk)
            .unwrap_or_else(|| panic!("a bulk dial"));
        assert_eq!(bulk.model.as_str(), "model-of-the-repository");
    }

    #[test]
    fn the_own_checkout_alone_gives_the_projects_file() {
        let files = Files::new()
            .project(
                "one",
                1,
                ("shop", None),
                false,
                &one_rule("first", false, "fast"),
            )
            .project(
                "two",
                1,
                ("shop", None),
                false,
                &one_rule("second", false, "bulk"),
            );
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let own = levels(&snapshot, id(1), Some(&checkout("two")))
            .unwrap_or_else(|| panic!("the levels"));
        assert_eq!(named(&own), expected(&[("second", Some(id(1)))]));
        let every_checkout = levels_in(&snapshot, id(1));
        assert_eq!(
            named(&every_checkout),
            expected(&[("first", Some(id(1))), ("second", Some(id(1)))])
        );
        // A checkout of another project counts as none named. One that the snapshot does not hold gives
        // nothing.
        let other = Files::new()
            .project("one", 1, ("shop", None), false, "")
            .project("two", 2, ("tools", None), false, "");
        let snapshot = other.snapshot();
        let none = levels(&snapshot, id(1), None);
        assert!(none.is_some());
        for folder in ["one", "two"] {
            let own = checkout(folder);
            assert_eq!(levels(&snapshot, id(1), Some(&own)), none, "{folder}");
        }
        assert!(levels(&snapshot, id(1), Some(&checkout("three"))).is_none());
    }

    /// Two checkouts of a project above: the files of both count, in the order of the snapshot,
    /// so the first checkout's rule of a name, default and dial stand, and a rule that only the
    /// second holds counts too. A rule of the second of a name that the first holds stands not
    /// over the first's, a pin over a pin nor a pin over a plain rule.
    #[test]
    fn every_checkout_of_a_project_above_counts_and_the_first_stands() {
        let first = "[[rule]]\nname = \"shared\"\npin = true\nmatch = { role = \"reviewer\" }\ntier = \"max\"\n\n\
                     [default]\ntier = \"deep\"\nharness = \"first\"\n\n\
                     [tiers.first]\ndeep = { model = \"m-first\" }\nmax = { model = \"m-top\" }\n";
        let second = "[[rule]]\nname = \"shared\"\npin = true\nmatch = { role = \"reviewer\" }\ntier = \"bulk\"\n\n\
                      [[rule]]\nname = \"only-second\"\nmatch = { kind = \"mechanical\" }\ntier = \"fast\"\n\n\
                      [default]\ntier = \"fast\"\nharness = \"second\"\n\n\
                      [tiers.first]\ndeep = { model = \"m-second\" }\n\n\
                      [tiers.second]\nbulk = { model = \"m-bulk\" }\nfast = { model = \"m-fast\" }\n";
        let files = Files::new()
            .project("a", 1, ("root", None), false, first)
            .project("b", 1, ("root", None), false, second)
            .project("c", 2, ("leaf", Some("root")), false, "");
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let leaf = levels_in(&snapshot, id(2));
        assert_eq!(leaf.projects.len(), 2, "one level for each project");
        let policy = leaf.policy(&|_| 0);
        let routes: Vec<(String, Tier)> = policy
            .routes
            .iter()
            .map(|route| (route.name.to_string(), route.tier))
            .collect();
        assert_eq!(
            routes,
            [
                ("shared".to_owned(), Tier::Max),
                ("only-second".to_owned(), Tier::Fast)
            ]
        );
        assert_eq!(policy.default, Tier::Deep);
        assert_eq!(policy.harness, Some(harness("first")));
        let dial = policy.dial(&harness("first"), Tier::Deep);
        assert_eq!(dial.map(|dial| dial.model.as_str()), Some("m-first"));
        // The request's own checkout names its project's file, and the projects above keep all
        // of theirs.
        let own = levels(&snapshot, id(2), Some(&checkout("c")));
        assert_eq!(own.as_ref(), Some(&leaf));

        // A plain rule in the first checkout and a pin of its name in the second: the first's
        // stands, plain, since the second's is left out before the pins are put first.
        let plain =
            "[[rule]]\nname = \"shared\"\nmatch = { role = \"reviewer\" }\ntier = \"fast\"\n";
        let pin = "[[rule]]\nname = \"shared\"\npin = true\nmatch = { role = \"reviewer\" }\ntier = \"max\"\n";
        let files = Files::new()
            .project("a", 1, ("root", None), false, plain)
            .project("b", 1, ("root", None), false, pin)
            .project("c", 2, ("leaf", Some("root")), false, "");
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let shared: Vec<(String, Tier)> = levels_in(&snapshot, id(2))
            .routes()
            .iter()
            .map(|route| (route.name.to_string(), route.tier))
            .collect();
        assert_eq!(
            shared,
            [("shared".to_owned(), Tier::Fast)],
            "the second checkout's pin stood over the first checkout's rule of the same name"
        );
    }

    #[test]
    fn a_rule_of_a_file_keeps_every_part_as_a_rule_of_the_policy() {
        let files = Files::new().home(
            "[[rule]]\nname = \"media\"\npin = true\n\
             match = { role = \"reviewer\", kind = \"bulk-read\", paths = [\"crates/media/**\", \"docs/*.md\"] }\n\
             tier = \"deep\"\nharness = \"other-family\"\nladder = [\"max\"]\nwhy = \"a reason\"\n\n\
             [[rule]]\nname = \"every\"\ntier = \"fast\"\n",
        );
        let snapshot = files.snapshot();
        let routers = snapshot.all::<RouterKind>();
        let home = routers
            .iter()
            .find(|router| router.origin != Origin::Shipped)
            .unwrap_or_else(|| panic!("the home's file: {:?}", snapshot.problems()));
        let media = rule_def(&home.definition.rules[0]).unwrap_or_else(|| panic!("a rule"));
        assert_eq!(media.name, name("media"));
        assert!(media.pin);
        assert_eq!(
            media.when.role.as_ref().map(ToString::to_string),
            Some("reviewer".to_owned())
        );
        assert_eq!(
            media.when.kind.as_ref().map(TaskKind::as_str),
            Some("bulk-read")
        );
        let paths: Vec<&str> = media.when.paths.iter().map(PathPattern::as_str).collect();
        assert_eq!(paths, ["crates/media/**", "docs/*.md"]);
        assert_eq!(media.tier, Tier::Deep);
        assert_eq!(media.harness, Some(harness("other-family")));
        assert_eq!(media.ladder, [Tier::Max]);
        let every = rule_def(&home.definition.rules[1]).unwrap_or_else(|| panic!("a rule"));
        assert!(!every.pin);
        assert_eq!(every.when, When::default());
        assert_eq!((every.harness, every.ladder), (None, Vec::new()));
    }

    #[test]
    fn the_dials_of_the_policy_are_costed_by_the_snapshots_prices_at_the_time() {
        let files = Files::new()
            .home("[tiers.claude-code]\nfast = { model = \"no-such-model\" }\n")
            .project("one", 1, ("shop", None), false, "");
        let snapshot = files.snapshot();
        assert_eq!(snapshot.problems(), &[]);
        let list = prices::of(&snapshot).unwrap_or_else(|| panic!("the shipped prices"));
        let at = list.as_of();
        let policy = policy(&snapshot, id(1), None, at).unwrap_or_else(|| panic!("a policy"));
        let claude = harness("claude-code");
        let deep = policy
            .dial(&claude, Tier::Deep)
            .unwrap_or_else(|| panic!("the shipped deep dial"));
        assert_eq!(deep.cost, cost_of(&list.table, &deep.model, at));
        assert!(deep.cost < UNPRICED, "the shipped deep model has a price");
        let fast = policy
            .dial(&claude, Tier::Fast)
            .unwrap_or_else(|| panic!("the home's fast dial"));
        assert_eq!(
            (fast.model.as_str(), fast.cost),
            ("no-such-model", UNPRICED)
        );
        // A snapshot without a price table costs every dial as unpriced.
        let without = files.loaded(
            &Kinds::new()
                .with(RouterKind)
                .with(hive_registry::kinds::project::ProjectKind),
        );
        let policy = super::policy(&without, id(1), None, at).unwrap_or_else(|| panic!("a policy"));
        assert!(!policy.dials.is_empty());
        assert!(policy.dials.iter().all(|dial| dial.cost == UNPRICED));
    }

    #[test]
    fn the_spellings_are_the_lists_of_the_shipped_price_table() {
        let models = shipped_models();
        let snapshot = Files::new().snapshot();
        let list = prices::of(&snapshot).unwrap_or_else(|| panic!("the shipped prices"));
        // Every spelling that the shipped table prices stands in one list alone, and the
        // spellings of one list share one window, as one model does.
        for spelling in list.windows.keys() {
            let lists = models
                .iter()
                .filter(|names| names.iter().any(|name| name.as_str() == spelling))
                .count();
            assert_eq!(lists, 1, "{spelling}");
        }
        for names in &models {
            assert!(!names.is_empty());
            let windows: Vec<_> = names.iter().map(|name| list.window(name)).collect();
            assert!(
                windows
                    .iter()
                    .all(|window| window.is_some() && *window == windows[0])
            );
        }
        assert!(
            models.iter().any(|names| names.len() > 1),
            "the shipped table lists a model by two spellings"
        );
        assert_eq!(spellings(), Spellings::of_models(&models));
        assert_eq!(shipped_models(), models, "the same twice");
    }

    #[test]
    fn a_pattern_as_long_as_a_workspace_path_is_one_of_both_and_one_more_of_neither() {
        let longest = PathGlob::MAX_LEN;
        for (text, taken) in [
            ("a".repeat(longest), true),
            ("a".repeat(longest + 1), false),
            ("\u{e9}".repeat(longest), true),
            ("\u{e9}".repeat(longest + 1), false),
        ] {
            assert_eq!(PathGlob::new(&text).is_some(), taken);
            assert_eq!(PathPattern::new(&text).is_some(), taken);
        }
    }

    /// Texts that are patterns of paths, nearly, and some that are not.
    fn pattern_text() -> impl Strategy<Value = String> {
        "([a-z.\u{e9}*:\\\\\u{7} -]{0,4}/?){0,4}|\\*\\*(/[a-z*]{0,3}){0,3}"
    }

    /// Texts that are names, nearly, and some that are not.
    fn kind_text() -> impl Strategy<Value = String> {
        "[a-zA-Z0-9 _.\u{e9}-]{0,6}|con|nul|com1|lpt9|aux|prn|[a-z-]{60,70}"
    }

    proptest! {
        #![proptest_config(config())]

        /// The registry and the router take the same texts as patterns of paths, so a rule that
        /// the registry read never loses a pattern on its way to the router.
        #[test]
        fn the_registry_and_the_router_take_the_same_patterns(text in pattern_text()) {
            let glob = PathGlob::new(&text);
            let pattern = PathPattern::new(&text);
            prop_assert_eq!(glob.is_some(), pattern.is_some(), "{:?}", text);
            prop_assert_eq!(
                glob.map(|glob| glob.as_str().to_owned()),
                pattern.map(|pattern| pattern.as_str().to_owned())
            );
        }

        /// The registry and the router take the same texts as kinds of a task.
        #[test]
        fn the_registry_and_the_router_take_the_same_kinds(text in kind_text()) {
            let plain = PlainName::try_from(text.clone()).ok();
            let kind = TaskKind::new(&text);
            prop_assert_eq!(plain.is_some(), kind.is_some(), "{:?}", text);
        }

        /// Every rule that the registry can hold is a rule of the router, and the same twice.
        #[test]
        fn every_rule_that_the_registry_holds_is_one_of_the_router(
            patterns in proptest::collection::vec(pattern_text(), 0..3),
            kind in proptest::option::of(kind_text()),
            pin in any::<bool>(),
        ) {
            let paths: Vec<PathGlob> = patterns.iter().filter_map(|text| PathGlob::new(text)).collect();
            let kind = kind.and_then(|text| PlainName::try_from(text).ok());
            let rule = Rule {
                name: name("drawn"),
                pin,
                role: None,
                kind: kind.clone(),
                paths: paths.clone(),
                tier: Tier::Bulk,
                harness: Some(harness("cli")),
                ladder: vec![Tier::Max],
                why: None,
            };
            let def = rule_def(&rule);
            prop_assert_eq!(&def, &rule_def(&rule));
            let def = def.unwrap_or_else(|| panic!("{rule:?} is no rule of the router"));
            prop_assert_eq!(def.pin, pin);
            prop_assert_eq!(def.when.kind.as_ref().map(TaskKind::as_str), kind.as_ref().map(PlainName::as_str));
            let texts: Vec<&str> = def.when.paths.iter().map(PathPattern::as_str).collect();
            let globs: Vec<&str> = paths.iter().map(PathGlob::as_str).collect();
            prop_assert_eq!(texts, globs);
        }
    }

    #[test]
    fn the_levels_and_the_policy_of_one_snapshot_are_the_same_twice() {
        let snapshot = three_deep(true, true).snapshot();
        let at = prices::of(&snapshot)
            .unwrap_or_else(|| panic!("the shipped prices"))
            .as_of();
        assert_eq!(
            levels(&snapshot, id(3), None),
            levels(&snapshot, id(3), None)
        );
        assert_eq!(
            policy(&snapshot, id(3), None, at),
            policy(&snapshot, id(3), None, at)
        );
        let again = three_deep(true, true).snapshot();
        assert_eq!(levels(&snapshot, id(3), None), levels(&again, id(3), None));
    }
}
