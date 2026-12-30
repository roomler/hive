//! A project file that writes a wider limit than a project above it allows.
//!
//! Such a limit does no harm: every limit of the line holds, so what the project above says stands
//! ([`super::seal`], [`super::settings`]). But whoever wrote it believes that it counts. So it is an
//! error of `hive check`, at the value, and it names the nearest file above that allows less:
//!
//! - a budget above the least one of the same key of the projects above it, also across a seal, since
//!   a budget crosses every seal;
//! - a landscape that a list above it does not hold, and a handle, or a pattern of handles, that no
//!   entry of a list above it covers whole, up to and with the nearest project that the file
//!   of the home seals. The lists above that are left aside, so such a project may list what it needs.
//!
//! **A list of accounts is not judged.** An account has several tags, and it has to be on each list, so
//! `tag:cheap` below `tag:work` allows the accounts that have both, and whether a tag widens anything
//! cannot be told from the files. Of two lists that name accounts by their names alone it could be told:
//! a name below a list of other names lets nothing through, and that is not said.
//!
//! **A list below one that lets nothing through is not judged either.** Below a sealed project without a
//! list, and below a project that the home does not keep, no handle and no landscape is given, whatever
//! list a project there has.
//!
//! The checkouts of one project are not held against each other: a branch may bring a new limit, and
//! the least holds until all have it. So is a file of the home and one of a repository that say the same
//! project. A project whose line is not known ([`super::line`](mod@super::line)), as one about which files
//! disagree, has other problems, and is not judged.
//!
//! A session writes such files, and every snapshot is judged while a session may wait for it. So an entry is
//! looked up in the lists above it ([`Lists`]) and not held against each entry of them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use hive_core::cost::Money;
use hive_core::name::LandscapeName;

use super::line::Lines;
use super::seal::Patterns;
use crate::kind::Loaded;
use crate::kinds::project::{HandlePattern, LimitsDefinition, ProjectDefinition};
use crate::place::Places;
use crate::registry::Snapshot;

/// A value that is wider than a project above allows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wider<'a> {
    /// The file that writes it.
    pub file: &'a Loaded<ProjectDefinition>,
    /// The key under `[limits]`.
    pub key: &'static str,
    /// The entry of the list, where the key is one.
    pub item: Option<usize>,
    /// The file of the nearest project above that allows less.
    pub above: &'a Loaded<ProjectDefinition>,
}

impl Wider<'_> {
    /// The place of the value in its file, as [`Snapshot::place`] takes it.
    pub fn at(&self) -> String {
        let key = Places::key("limits", self.key);
        match self.item {
            Some(item) => Places::item(&key, item),
            None => key,
        }
    }
}

/// The lists of one file in a form in which an entry is found by a few look-ups.
struct Lists<'a> {
    landscapes: BTreeSet<&'a LandscapeName>,
    handles: Option<Patterns<'a>>,
}

impl<'a> Lists<'a> {
    fn of(limits: &'a LimitsDefinition) -> Self {
        let handles = &limits.handles;
        Self {
            landscapes: limits.landscapes.iter().collect(),
            handles: (!handles.is_empty()).then(|| Patterns::of(handles)),
        }
    }

    /// Whether the file has a list of landscapes, and this one is not on it.
    fn lacks_landscape(&self, landscape: &LandscapeName) -> bool {
        !self.landscapes.is_empty() && !self.landscapes.contains(landscape)
    }

    /// Whether the file has a list of handles, and no entry of it covers `handle` whole.
    fn lacks_handle(&self, handle: &HandlePattern) -> bool {
        (self.handles.as_ref()).is_some_and(|list| !list.cover(handle))
    }
}

/// The lists of the files that stand above another one, made once for all files that write the same: most
/// checkouts of a project do.
#[derive(Default)]
struct Made<'a> {
    by_file: BTreeMap<*const LimitsDefinition, Rc<Lists<'a>>>,
    by_text: BTreeMap<(&'a [LandscapeName], &'a [HandlePattern]), Rc<Lists<'a>>>,
}

impl<'a> Made<'a> {
    fn of(&mut self, limits: &'a LimitsDefinition) -> Rc<Lists<'a>> {
        let by_text = &mut self.by_text;
        let made = || {
            let text = (&*limits.landscapes, &*limits.handles);
            let lists = by_text.entry(text);
            Rc::clone(lists.or_insert_with(|| Rc::new(Lists::of(limits))))
        };
        let of_file = self.by_file.entry(std::ptr::from_ref(limits));
        Rc::clone(of_file.or_insert_with(made))
    }
}

/// The files of the projects above one, the nearest first.
#[derive(Default)]
struct Above<'a> {
    /// All of them. A budget of each holds.
    files: Vec<&'a Loaded<ProjectDefinition>>,
    /// Those whose lists reach the project. Of files with the same lists it has the nearest alone, since that
    /// is the one that is named.
    lists: Vec<(&'a Loaded<ProjectDefinition>, Rc<Lists<'a>>)>,
}

/// Every value of the project files of `snapshot` that is wider than a project above allows, each once.
/// A snapshot without a home has none, since no line is known in it.
pub fn wider(snapshot: &Snapshot) -> Vec<Wider<'_>> {
    let Ok(lines) = Lines::of(snapshot) else {
        return Vec::new();
    };
    let mut wider = Vec::new();
    let mut made = Made::default();
    for project in &lines.tree.projects {
        let line = lines.line(project.id).unwrap_or_default();
        let Some((own, levels)) = line.split_first() else {
            continue;
        };
        let mut above = Above::default();
        let mut reaches = !own.is_sealed_by_the_home();
        for level in levels {
            for file in &level.files {
                above.files.push(file);
                if !reaches {
                    continue;
                }
                let lists = made.of(&file.definition.limits);
                if !above.lists.iter().any(|(_, one)| Rc::ptr_eq(one, &lists)) {
                    above.lists.push((file, lists));
                }
            }
            reaches = reaches && !level.is_sealed_by_the_home();
        }
        for file in &own.files {
            of_file(file, &above, &mut wider);
        }
    }
    wider
}

/// Reads one budget of the limits of a file.
type Cap = fn(&LimitsDefinition) -> Option<Money>;

/// What one file writes that is wider than the files above it allow.
fn of_file<'a>(file: &'a Loaded<ProjectDefinition>, above: &Above<'a>, wider: &mut Vec<Wider<'a>>) {
    let limits = &file.definition.limits;
    let caps: [(&str, Cap); 2] = [
        ("budget_per_run_usd", |limits| limits.budget_per_run),
        ("budget_per_day_usd", |limits| limits.budget_per_day),
    ];
    for (key, of) in caps {
        let Some(cap) = of(limits) else { continue };
        let allows_less = |one: &&&Loaded<ProjectDefinition>| {
            of(&one.definition.limits).is_some_and(|least| cap > least)
        };
        if let Some(above) = above.files.iter().find(allows_less) {
            wider.push(Wider {
                file,
                key,
                item: None,
                above,
            });
        }
    }
    for (item, landscape) in limits.landscapes.iter().enumerate() {
        let mut lists = above.lists.iter();
        if let Some((above, _)) = lists.find(|(_, lists)| lists.lacks_landscape(landscape)) {
            wider.push(Wider {
                file,
                key: "landscapes",
                item: Some(item),
                above,
            });
        }
    }
    for (item, handle) in limits.handles.iter().enumerate() {
        let mut lists = above.lists.iter();
        if let Some((above, _)) = lists.find(|(_, lists)| lists.lacks_handle(handle)) {
            wider.push(Wider {
                file,
                key: "handles",
                item: Some(item),
                above,
            });
        }
    }
}

#[cfg(test)]
mod tests;
