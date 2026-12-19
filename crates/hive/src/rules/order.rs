//! The rules built into Hive, in the order in which the list asks them, after the sanitizer's and
//! before the installation's.
//!
//! One line for each rule, with a comment naming its block above it, so that the blocks that add
//! a rule later add their own lines and change no other. Each rule is on only where its settings
//! say so: a build adds no behaviour that the person did not switch on.

use std::sync::Arc;

use hive_rules::contract::Rule;
use hive_rules::guard::{CacheClocks, CacheGuard, GuardSettings};

/// The settings of the rules built into Hive, from the installation's file of rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Settings {
    /// The cache guard's, where the file has the table `[cache_guard]`.
    pub cache_guard: Option<GuardSettings>,
}

/// What the rules built into Hive, and the making of a list, read through the daemon.
#[derive(Clone)]
pub struct Handles {
    /// The caches of the sessions, from the projection of the cache.
    pub caches: Arc<dyn CacheClocks>,
    /// The profiles of Hive's setups, which a list may not close a point of where they still
    /// hold a hook of the type `http` (`making.rs`).
    pub profiles: Arc<dyn super::making::Profiles>,
}

/// The rules built into Hive that the settings switch on, in order.
pub fn built_in(settings: &Settings, handles: &Handles) -> Vec<Arc<dyn Rule>> {
    let mut rules: Vec<Arc<dyn Rule>> = Vec::new();
    // B28
    if let Some(guard) = settings.cache_guard {
        rules.push(Arc::new(CacheGuard::new(
            guard,
            Arc::clone(&handles.caches),
        )));
    }
    rules
}
