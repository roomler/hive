//! Where a rule that answers does so, before a yes and after it: in which projects, and in which of
//! their folders.
//!
//! Before a yes a rule answers in a folder where the confirmation in force holds the rule, the project
//! and the folder, where that project and each above it stand at the place at which they were
//! confirmed, and where nothing stops them. After it the rule answers in each folder that stands and
//! that is confirmed with it, but in no project that a file from elsewhere claims, nor in one under
//! that. A folder of another node counts for nothing, since this node answers for its own alone.
//!
//! A folder that the confirmation in force names with a project, or beside one, is held against
//! that until a yes, whatever its file says by now. After one that names it nowhere any more, a rule of the
//! project to which it then belongs may answer there ([`Places::falls`]).
//!
//! Where an answer leaves something open, what a rule answers now is the less, and what it answers
//! after a yes is the more. So nothing that a yes brings is ever left unsaid.

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::inbox::{
    DeclaredProject, DeclaredRule, DeclaredRules, RuleFolder, RuleProject, RuleReach, SpelledRule,
};
use hive_core::id::ProjectId;

/// The folders in which a rule answers, by their projects. A project without one is not in it.
pub(super) type Answers<'a> = BTreeMap<ProjectId, Vec<&'a RuleFolder>>;

/// How the projects stood in the confirmation in force, and how they stand now.
pub(super) struct Places<'a> {
    then: BTreeMap<ProjectId, &'a RuleProject>,
    now: BTreeMap<ProjectId, &'a DeclaredProject>,
    /// The projects of the list, in its order.
    order: Vec<ProjectId>,
}

impl<'a> Places<'a> {
    pub(super) fn of(declared: &'a DeclaredRules) -> Self {
        let stand = (declared.projects.iter())
            .filter(|one| !one.new)
            .map(|one| one.was.as_ref().unwrap_or(&one.says));
        let went = declared.gone_projects.iter().map(|one| &one.was);
        Self {
            then: stand.chain(went).map(|one| (one.project, one)).collect(),
            now: (declared.projects.iter())
                .map(|one| (one.says.project, one))
                .collect(),
            order: (declared.projects.iter())
                .map(|one| one.says.project)
                .collect(),
        }
    }

    /// The folders of `project` in which a rule that was confirmed for it answers now.
    pub(super) fn before(&self, project: ProjectId) -> Vec<&'a RuleFolder> {
        let mut met = BTreeSet::new();
        let mut next = Some(project);
        while let Some(at) = next {
            let (Some(was), Some(now)) = (self.then.get(&at), self.now.get(&at)) else {
                return Vec::new();
            };
            let stays = was.path == now.says.path && was.parent == now.says.parent;
            let stopped = now.claimed_by.is_some() || now.not_loaded.is_some();
            // A tree has no circle, and nothing is known of one that had.
            if !stays || stopped || !met.insert(at) {
                return Vec::new();
            }
            next = was.parent;
        }
        let (was, now) = (self.then[&project], self.now[&project]);
        let still = |folder: &&RuleFolder| {
            let mut stand = now.says.folders.iter().filter(|one| is_here(one));
            stand.any(|one| one.folder == folder.folder)
        };
        let folders = was.folders.iter().filter(|one| is_here(one));
        folders.filter(still).collect()
    }

    /// The folders of `project` in which a rule that holds in it answers after a yes.
    pub(super) fn after(&self, project: ProjectId) -> Vec<&'a RuleFolder> {
        if self.is_claimed(project) {
            return Vec::new();
        }
        let now = self.now.get(&project).into_iter();
        now.flat_map(|now| now.says.folders.iter().filter(|one| is_here(one)))
            .collect()
    }

    /// Whether a file from elsewhere claims `project` or one above it.
    pub(super) fn is_claimed(&self, project: ProjectId) -> bool {
        let mut met = BTreeSet::new();
        let mut next = Some(project);
        while let Some(now) = next.and_then(|id| self.now.get(&id)) {
            if now.claimed_by.is_some() {
                return true;
            }
            if !met.insert(now.says.project) {
                break;
            }
            next = now.says.parent;
        }
        false
    }

    /// Where `rule` answers now.
    pub(super) fn rule_before(&self, rule: &DeclaredRule) -> Answers<'a> {
        let confirmed = rule.was.as_ref().unwrap_or(&rule.says);
        let holds = rule.in_force && !rule.new && rule.lapsed.is_none();
        if !(holds && rule.says.does.answers() && confirmed.does.answers()) {
            return Answers::new();
        }
        let all = self.then.keys().copied();
        gathered(reach(confirmed, all), |id| self.before(id))
    }

    /// Where `rule` answers after a yes.
    pub(super) fn rule_after(&self, rule: &DeclaredRule) -> Answers<'a> {
        if !rule.says.does.answers() {
            return Answers::new();
        }
        gathered(self.reach_now(&rule.says), |id| self.after(id))
    }

    /// The projects of the list in which `rule` holds.
    pub(super) fn reach_now(&self, rule: &SpelledRule) -> Vec<ProjectId> {
        reach(rule, self.order.iter().copied())
    }

    /// The projects `ids` in the order of the list, and those after it that it does not hold.
    pub(super) fn in_order(&self, ids: &[ProjectId]) -> Vec<ProjectId> {
        let listed = self.order.iter().filter(|id| ids.contains(*id));
        let others = ids.iter().filter(|id| !self.order.contains(*id));
        listed.chain(others).copied().collect()
    }

    /// The projects in which `rule` holds and does not answer, where it answers in those of `answers`. One
    /// that has no folder of this node and that nothing stops counts for none.
    pub(super) fn left_out(&self, rule: &SpelledRule, answers: &Answers<'_>) -> Vec<ProjectId> {
        let mut left = self.reach_now(rule);
        left.retain(|id| {
            let has_none = |now: &&DeclaredProject| {
                let mut folders = now.says.folders.iter();
                folders.all(|folder| folder.node.is_some()) && !self.is_claimed(*id)
            };
            !answers.contains_key(id) && !self.now.get(id).is_some_and(has_none)
        });
        left
    }

    /// Whether `rule` answers in each project in which it holds and that has a folder of this node, where
    /// it answers in those of `answers`.
    pub(super) fn is_everywhere(&self, rule: &SpelledRule, answers: &Answers<'_>) -> bool {
        self.left_out(rule, answers).is_empty()
    }

    /// The projects in which a rule that answers there before a yes and after it may answer more by it, though
    /// no place of it changes: those in which an asking rule that was confirmed goes or says something else,
    /// and those in which a rule holds that gets another place in the order.
    pub(super) fn opened(&self, declared: &DeclaredRules) -> Vec<ProjectId> {
        let then = |rule: &SpelledRule| reach(rule, self.then.keys().copied());
        let asked = |rule: &&SpelledRule| !rule.does.answers();
        let was = declared.rules.iter().filter_map(|rule| rule.was.as_ref());
        let ends = declared.gone.iter().chain(was).filter(asked).flat_map(then);
        let moved = declared.rules.iter().filter(|rule| rule.moved);
        let touched: BTreeSet<ProjectId> = ends
            .chain(moved.flat_map(|rule| self.reach_now(&rule.says)))
            .collect();
        let answered: BTreeSet<ProjectId> = (declared.rules.iter())
            .flat_map(|rule| {
                let after = self.rule_after(rule);
                let before = self.rule_before(rule).into_keys();
                before.filter(move |id| after.contains_key(id))
            })
            .collect();
        let both = |id: &ProjectId| answered.contains(id) && touched.contains(id);
        self.order.iter().copied().filter(both).collect()
    }

    /// The folders of this node that the confirmation in force names, of a project or beside one, and that the
    /// list names nowhere now, where a rule answers after a yes. Until the yes no rule of another project
    /// answers in one. From then on a rule of the project to which it then belongs may answer: the one around it,
    /// the one of its place in the repository, or the one that its own file says. Which one that is a client
    /// cannot tell from the paths. So each one is given, and none of these projects is named.
    pub(super) fn falls(&self, declared: &'a DeclaredRules) -> Vec<&'a str> {
        let answers = |rule: &DeclaredRule| !self.rule_after(rule).is_empty();
        if !declared.rules.iter().any(answers) {
            return Vec::new();
        }
        let now: BTreeSet<&str> = (declared.projects.iter())
            .flat_map(|one| named(&one.says))
            .collect();
        let went = declared.gone_projects.iter().map(|one| one.was.project);
        let mut met = BTreeSet::new();
        (self.order.iter().copied().chain(went))
            .filter_map(|id| self.then.get(&id))
            .flat_map(|one| named(one))
            .filter(|folder| !now.contains(folder) && met.insert(*folder))
            .collect()
    }

    /// Those of [`Places::falls`] of which the daemon does not say to which project they fall
    /// ([`DeclaredRules::falls`]).
    pub(super) fn falls_unsaid(&self, declared: &'a DeclaredRules) -> Vec<&'a str> {
        let said = |folder: &str| declared.falls.iter().any(|one| one.folder == folder);
        let mut falls = self.falls(declared);
        falls.retain(|folder| !said(folder));
        falls
    }

    /// Those of [`Places::falls`] in which a rule may answer after a yes: not one of which the daemon says that
    /// none does.
    pub(super) fn opened_by_falls(&self, declared: &'a DeclaredRules) -> Vec<&'a str> {
        let closed = |folder: &str| {
            let mut said = (declared.falls.iter())
                .filter(|one| one.folder == folder)
                .peekable();
            said.peek().is_some() && said.all(|one| one.to.is_none())
        };
        let mut falls = self.falls(declared);
        falls.retain(|folder| !closed(folder));
        falls
    }

    /// How many folders a yes takes out of what was confirmed, those that the daemon names and the others, or
    /// none where no rule answers in any of them then.
    pub(super) fn count_of_falls(&self, declared: &'a DeclaredRules) -> usize {
        let opens = declared.falls.iter().any(|one| one.to.is_some())
            || !self.falls_unsaid(declared).is_empty();
        let said = declared.falls.iter().map(|one| one.folder.as_str());
        let all: BTreeSet<&str> = said.chain(self.falls(declared)).collect();
        if opens { all.len() } else { 0 }
    }

    /// Whether one of the folders `falls` was confirmed with `project`.
    pub(super) fn is_of(&self, project: ProjectId, falls: &[&str]) -> bool {
        let then = self.then.get(&project).into_iter();
        then.flat_map(|one| named(one))
            .any(|one| falls.contains(&one))
    }

    /// Whether `project` is one in which nothing can be asked here, and stands as it was confirmed:
    /// it has no folder of this node that stands, and nothing of it differs or is stopped.
    pub(super) fn is_empty(&self, project: ProjectId) -> bool {
        self.now.get(&project).is_some_and(|now| {
            let same = !now.new && now.was.is_none();
            let free = now.not_loaded.is_none() && !self.is_claimed(project);
            same && free && !now.says.folders.iter().any(is_here)
        })
    }
}

/// The folders of this node that the form names with `project`: its own, and those beside it.
fn named(project: &RuleProject) -> impl Iterator<Item = &str> {
    let own = project.folders.iter().filter(|one| one.node.is_none());
    (own.map(|one| one.folder.as_str())).chain(project.others.iter().map(|one| one.folder.as_str()))
}

/// Whether a rule can answer in `folder`: one of this node that stands.
fn is_here(folder: &RuleFolder) -> bool {
    folder.node.is_none() && folder.stands
}

/// The projects in which `rule` holds, of the projects `all`.
fn reach(rule: &SpelledRule, all: impl Iterator<Item = ProjectId>) -> Vec<ProjectId> {
    match &rule.holds_in {
        RuleReach::Everywhere {} | RuleReach::Other => all.collect(),
        RuleReach::Projects { projects } => projects.clone(),
    }
}

/// The folders that `of` gives for each of `projects`, without those that have none.
fn gathered<'a>(
    projects: Vec<ProjectId>,
    of: impl Fn(ProjectId) -> Vec<&'a RuleFolder>,
) -> Answers<'a> {
    (projects.into_iter())
        .map(|id| (id, of(id)))
        .filter(|(_, folders)| !folders.is_empty())
        .collect()
}

/// The projects of `after` in which `rule` answers in a folder in which it does not by `before`. A
/// folder of which another place in the worktrees of its repository counts is another one.
pub(super) fn gained(before: &Answers<'_>, after: &Answers<'_>) -> Vec<ProjectId> {
    let has = |id: &ProjectId, folder: &RuleFolder| {
        (before.get(id)).is_some_and(|folders| folders.contains(&folder))
    };
    (after.iter())
        .filter(|(id, folders)| folders.iter().any(|folder| !has(id, folder)))
        .map(|(id, _)| *id)
        .collect()
}

/// The projects of `before` in which a rule answers in a folder in which it does not by `after`.
pub(super) fn lost(before: &Answers<'_>, after: &Answers<'_>) -> Vec<ProjectId> {
    let has = |id: &ProjectId, folder: &RuleFolder| {
        let mut folders = after.get(id).into_iter().flatten();
        folders.any(|one| one.folder == folder.folder)
    };
    (before.iter())
        .filter(|(id, folders)| folders.iter().any(|folder| !has(id, folder)))
        .map(|(id, _)| *id)
        .collect()
}
