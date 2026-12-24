//! The rules in force, as the daemon asks them.
//!
//! A rule that answers does so only where the person confirmed it, and the project of a run alone does
//! not say where that is ([`super::place`]). So nothing here gives the rules by themselves: the daemon
//! gives what a session asks together with where it asks, and is told what a rule answers there, or that
//! the person is asked. All of it is of one comparison: the rules, the list that was confirmed, what
//! stops the rules, and the tree.

use std::collections::BTreeMap;
use std::path::Path;

use hive_core::id::{ProjectId, RunId};
use hive_core::name::RuleName;
use hive_core::time::{Duration, Timestamp};

use super::super::due::{Take, take_by};
use super::super::item::Entry;
use super::super::record::Inbox;
use super::super::rules::{
    self, Case, Decision, Form, Guard, ProjectAt, Spelled, StandingRule, holds,
};
use super::Declared;
use super::list::{Found, List};
use super::place::{self, Given, Stop, Where};

/// The rules in force ([`super::compare`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InForce {
    /// The rules. Nothing outside of the comparison gets them without the place.
    pub(super) rules: Vec<StandingRule>,
    confirmed: List,
    stopped: BTreeMap<ProjectId, Stop>,
    projects: Vec<ProjectAt>,
    given: Given,
}

/// Who asks, as [`InForce::decide`] judges it. What stands on the disk is asked only where a rule would
/// answer, and only for the folder of the session and for one that the person confirmed. For a folder that
/// a project file gives, the last look asked ([`Given`]).
#[derive(Clone, Copy)]
pub struct Asker<'a> {
    /// The project to which the run of the session is filed.
    pub run: ProjectId,
    /// Where the session asks at this moment, or `None` where the daemon cannot tell.
    pub at: &'a dyn Fn() -> Option<Where>,
    /// What stands now at a folder of this node that the person confirmed.
    pub found: &'a dyn Fn(&Path) -> Option<Found>,
}

/// The sessions of the items, as the daemon knows them and finds them on the disk.
pub trait Sessions {
    /// The project to which `run` is filed, or `None` where the daemon does not hold it.
    fn project_of(&self, run: RunId) -> Option<ProjectId>;

    /// Where the session of `entry` asked, as the disk says it at this moment, or `None` where the
    /// daemon cannot tell.
    fn asks_at(&self, entry: &Entry) -> Option<Where>;

    /// What stands now at a folder of this node that the person confirmed.
    fn found(&self, folder: &Path) -> Option<Found>;

    /// The first time at which the daemon lets a rule take `take`, whatever the item says of when it
    /// was raised, or `None` where it lets none.
    fn earliest(&self, take: &Take) -> Option<Timestamp>;
}

impl InForce {
    /// The rules `rules` by the list `confirmed` and what is declared now.
    pub(super) fn new(rules: Vec<StandingRule>, confirmed: &List, declared: Declared<'_>) -> Self {
        Self {
            rules,
            confirmed: confirmed.clone(),
            stopped: declared.stopped.clone(),
            projects: declared.projects.to_vec(),
            given: declared.given.clone(),
        }
    }

    /// What a rule answers to `case`, which `asker` asks, or that the person is asked: also where a rule
    /// would answer in the project of the run, and the session asks in another place than the person
    /// confirmed ([`Guard::Place`]). The projects of the case are found here.
    pub fn decide(&self, case: &Case<'_>, asker: &Asker<'_>, now: Timestamp) -> Decision {
        let projects = self.upwards(asker.run);
        let case = Case {
            projects: &projects,
            ..*case
        };
        match rules::decide(&case, &self.rules, now) {
            Decision::Person(guard) => Decision::Person(guard),
            _ if !self.may_answer(asker) => Decision::Person(Guard::Place),
            answer => answer,
        }
    }

    /// When a rule takes the recommendation of an item that waits open, and what it takes, as
    /// [`super::super::due::take_of`] says it, once the daemon lets it ([`Sessions::earliest`]) and where a
    /// rule may answer the session of the item. `None` where the item expires before that. An item of no
    /// session or of no run is the person's.
    pub fn take_of(
        &self,
        inbox: &Inbox,
        entry: &Entry,
        sessions: &dyn Sessions,
        now: Timestamp,
    ) -> Option<(Timestamp, Take)> {
        self.take(inbox, entry, sessions, now, None)
    }

    /// What the rules take at `now`: the recommendation of each item that waits open and whose wait has
    /// passed, in the order of the numbers of the items, where a rule may answer its session.
    pub fn takes(&self, inbox: &Inbox, sessions: &dyn Sessions, now: Timestamp) -> Vec<Take> {
        let recommends = |rule: &StandingRule| matches!(rule.form, Form::Recommended { .. });
        if !self.rules.iter().any(recommends) {
            return Vec::new();
        }
        (inbox.waiting().iter())
            .filter_map(|entry| self.take(inbox, entry, sessions, now, Some(now)))
            .map(|(_, take)| take)
            .collect()
    }

    /// The take of one item, where it falls at or before `until`. The disk is asked last.
    fn take(
        &self,
        inbox: &Inbox,
        entry: &Entry,
        sessions: &dyn Sessions,
        now: Timestamp,
        until: Option<Timestamp>,
    ) -> Option<(Timestamp, Take)> {
        entry.session?;
        let run = sessions.project_of(entry.run?)?;
        let (at, take) = take_by(inbox, entry, &self.upwards(run), &self.rules, now)?;
        let at = at.max(sessions.earliest(&take)?);
        let expires = entry.raised.deadline.is_some_and(|deadline| deadline <= at);
        if expires || until.is_some_and(|until| at > until) {
            return None;
        }
        let asker = Asker {
            run,
            at: &|| sessions.asks_at(entry),
            found: &|folder| sessions.found(folder),
        };
        self.may_answer(&asker).then_some((at, take))
    }

    /// Whether a rule may answer `asker` at all.
    fn may_answer(&self, asker: &Asker<'_>) -> bool {
        self.place_of(asker).is_some()
    }

    /// The project in which the rules answer `asker`, where any of them that answers holds in it.
    pub(super) fn answers_in(&self, asker: &Asker<'_>) -> Option<ProjectId> {
        let project = self.place_of(asker)?;
        let upwards = self.upwards(project);
        let mut answering = self.rules.iter().filter(|rule| rule.form.answers());
        (answering.any(|rule| holds(rule, &upwards))).then_some(project)
    }

    /// The project that was confirmed for the place where `asker` asks ([`place::of`]).
    fn place_of(&self, asker: &Asker<'_>) -> Option<ProjectId> {
        place::of(
            &self.confirmed,
            &self.stopped,
            (&self.projects, &self.given),
            (asker.run, &(asker.at)()?),
            asker.found,
        )
    }

    /// The project `project` and those above it in the tree, nearest first.
    fn upwards(&self, project: ProjectId) -> Vec<ProjectId> {
        let mut upwards = vec![project];
        let mut next = Some(project);
        while let Some(at) = next.and_then(|id| self.projects.iter().find(|at| at.project == id)) {
            // A tree has no circle, and one that had would end here.
            next = at.parent.filter(|above| !upwards.contains(above));
            upwards.extend(next);
        }
        upwards
    }

    /// The names of the rules, in the order in which they are asked.
    pub fn names(&self) -> Vec<&RuleName> {
        self.rules.iter().map(|rule| &rule.name).collect()
    }

    /// Whether `rule`, which a file declares, holds in `project` as it is in force, for a list of the
    /// rules that is narrowed to a project. It says nothing of whether it answers a session there.
    pub fn holds(&self, rule: &Spelled, project: ProjectId) -> bool {
        let upwards = self.upwards(project);
        let is_it = |one: &&StandingRule| {
            one.name == rule.name && one.project == rule.project && one.form == rule.form
        };
        (self.rules.iter().filter(is_it)).any(|one| holds(one, &upwards))
    }

    /// The wait of the rule that takes `take`: the longest, where several have its name.
    pub fn wait(&self, take: &Take) -> Option<Duration> {
        (self.rules.iter())
            .filter(|rule| rule.name == take.rule && rule.project == take.project)
            .filter_map(|rule| match rule.form {
                Form::Recommended { after, .. } => Some(after),
                Form::Yes { .. } | Form::Ask { .. } => None,
            })
            .max()
    }

    /// Whether `other` holds the same rules over a tree in which each project stands under the same ones,
    /// so that the time since which these are in force goes on.
    pub fn says_the_same(&self, other: &Self) -> bool {
        let above = |of: &Self| -> BTreeMap<ProjectId, ProjectId> {
            let under = |at: &ProjectAt| Some((at.project, at.parent?));
            of.projects.iter().filter_map(under).collect()
        };
        self.rules == other.rules && above(self) == above(other)
    }
}
