//! The rules built into Hive, in the order in which the list asks them, after the sanitizer's and
//! before the installation's.
//!
//! One line for each rule, with a comment naming its block above it, so that the blocks that add
//! a rule later add their own lines and change no other. Each rule is on only where the person
//! switched on what it is for: a build adds no behaviour that the person did not switch on. Most
//! are switched on by their settings in the installation's file of rules. A rule that is on
//! whatever that file says, or fails to say, stands before them ([`whatever_the_file_says`]). One rule
//! stands after the installation's, at the end of the list ([`at_the_end`]).

use std::sync::Arc;

use hive_core::event::placement::Level;
use hive_rules::contract::{Point, Rule};
use hive_rules::guard::answers::AnswersAreThePersons;
use hive_rules::guard::launches::LaunchesAreThePersons;
use hive_rules::guard::launches::records::Records;
use hive_rules::guard::unread::UnreadPart;
use hive_rules::guard::{CacheClocks, CacheGuard, GuardSettings};

use crate::enforce::{NoteRule, SpawnRule, Spawns};

/// The settings of the rules built into Hive, from the installation's file of rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Settings {
    /// The cache guard's, where the file has the table `[cache_guard]`.
    pub cache_guard: Option<GuardSettings>,
    /// What the router does at a placement, where the file has the table `[router]`. Without it the
    /// router only records what it would have chosen.
    pub router: Option<Level>,
}

/// What the rules built into Hive, and the making of a list, read through the daemon.
#[derive(Clone)]
pub struct Handles {
    /// The caches of the sessions, from the projection of the cache.
    pub caches: Arc<dyn CacheClocks>,
    /// The profiles of Hive's setups, which a list may not close a point of where they still
    /// hold a hook of the type `http` (`making.rs`).
    pub profiles: Arc<dyn super::making::Profiles>,
    /// Whether the daemon takes the person's answers to the items of the inbox, which is where
    /// the person switched on the installation's setting steer.
    pub takes_answers: bool,
    /// What becomes of a worker that a session is about to spawn, from the router's enforcement.
    pub spawns: Arc<dyn Spawns>,
    /// Where the records of the launched sessions stand, which no session writes, or `None` where the list is
    /// made to be shown and asked nothing.
    pub records: Option<Records>,
}

/// The rules built into Hive, in order: those that are on whatever the file says, then those that
/// its settings switch on.
pub fn built_in(settings: &Settings, handles: &Handles) -> Vec<Arc<dyn Rule>> {
    let mut rules = whatever_the_file_says(handles);
    rules.extend(by_the_file(settings, handles));
    rules
}

/// The rules built into Hive that are on whatever the installation's file of rules says, in order.
/// They stand where that file is refused as well (`super::start`).
pub fn whatever_the_file_says(handles: &Handles) -> Vec<Arc<dyn Rule>> {
    let mut rules: Vec<Arc<dyn Rule>> = Vec::new();
    // B28
    if handles.takes_answers {
        rules.push(Arc::new(AnswersAreThePersons::new()));
        // Steer is what launches as well.
        rules.push(Arc::new(LaunchesAreThePersons::new(
            handles.records.clone(),
        )));
    }
    rules
}

/// The rules built into Hive that the settings of the installation's file of rules switch on, in
/// order.
pub fn by_the_file(settings: &Settings, handles: &Handles) -> Vec<Arc<dyn Rule>> {
    let mut rules: Vec<Arc<dyn Rule>> = Vec::new();
    // B28
    if let Some(guard) = settings.cache_guard {
        rules.push(Arc::new(CacheGuard::new(
            guard,
            Arc::clone(&handles.caches),
        )));
    }
    // B36
    if let Some(level @ (Level::Advise | Level::Enforce)) = settings.router {
        let spawns = Arc::clone(&handles.spawns);
        rules.push(Arc::new(SpawnRule::new(level, Arc::clone(&spawns))));
        // It says what the router could not ask about the call that the one before it rewrote.
        rules.push(Arc::new(NoteRule::new(level, spawns)));
    }
    rules
}

/// The rule at the end of a list that holds `rules`: the one that holds for the person a call that
/// they could not read whole. It stands at each point where one of them judges a call, which a rule
/// that only reports does not. Where the daemon takes the person's answers it stands at every point
/// of a call, since a standing rule of the inbox may answer one there.
pub fn at_the_end(rules: &[&[Arc<dyn Rule>]], handles: &Handles) -> Option<Arc<dyn Rule>> {
    let stands = |point: Point| {
        let mut all = rules.iter().copied().flatten();
        all.any(|rule| !rule.reports_only() && rule.points().contains(&point))
    };
    // B28
    let rule = UnreadPart::at(|point| handles.takes_answers || stands(point))?;
    Some(Arc::new(rule))
}
