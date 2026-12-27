//! What the daemon keeps of the rules: the asker of the list in force, the definitions that made
//! that list, and the handles through which the list is made again.
//!
//! - At its start the daemon makes the list of the installation's file of rules as the registry
//!   read it ([`Rules::start`], `super::start`). A file that makes a list puts that list in force,
//!   and a refused file holds what its rules would decide until a good list is in force.
//! - After each scan that changed the definition files, it takes the file again ([`Rules::take`]).
//!   Definitions equal to those of the list in force change nothing, so a scan that changed
//!   another file neither swaps the list nor writes its table again. Other definitions make a
//!   list that is put in force, and its table is published (`super::making::put_in_force`). A
//!   refused list leaves the list before it in force. Its refusal is tried again at the next scan
//!   that changed anything, since the guard of the profiles reads files that the registry does not
//!   watch.
//! - A file that gives no definitions at a scan leaves the list in force as it is. The registry
//!   keeps the last definition of a file that loaded once, so this is a file that never loaded, or
//!   one that names a point that the rules of this build do not know.
//!
//! The job of a hook asks the list through [`Rules::decide`], with the cache of the session of
//! the ask as the daemon's projections give it at the time of the ask. The rules ask on a thread
//! of their own, which may not take the lock of the hub that the job holds, so the job puts that
//! cache where the cache guard reads it ([`Caches`]) before it asks. The guard reads it only for
//! the session and the time of that ask, so an answer that comes late, after the next ask, reads
//! no cache of another ask.
//!
//! A table that was not written is tried again at the next scan, whether that scan changed a file
//! ([`Rules::take`]) or not ([`Rules::publish_again`]), until it is written: until then the shim
//! does not close the points that the list in force closes. So a disk that was full for a while
//! costs no more than that while.
//!
//! What it says is lines for the diagnostics of the daemon. A refusal is said once, when it
//! differs from the last one said, so a file that stays refused across scans is not said at each. A
//! scan whose file makes the list in force ends the refusal, so the same one after it is said
//! again. A table that stays unwritten is said again only where the reason changed, and once more
//! when it is written.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::id::SessionId;
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_rules::contract::{Ask, SanitizerRules};
use hive_rules::guard::launches::records::Records;
use hive_rules::guard::{CacheClocks, CacheNow};
use hive_rules::list::asker::{Asked, Asker};
use hive_rules::sanitizer::rules::Guards;

use super::file::Unread;
use super::hook::{self, Decided};
use super::making::{Definitions, Profiles, put_in_force};
use super::order::Handles;
use super::start::{self, Started};
use super::table::{self, Table};
use crate::enforce::{NoSpawns, Spawns};
use crate::sanitizer::guards::found_by;

/// The rules that the daemon keeps (the module doc). The hub takes the file again through it, and
/// the job of each hook asks through it on the writer's thread, so it is shared, and what changes
/// of it is behind a lock of its own.
pub struct Rules {
    home: PathBuf,
    handles: Handles,
    /// What the rules of the sanitizer ask, or `None` for a list that has none of them.
    guards: Option<Arc<dyn Guards>>,
    caches: Arc<Caches>,
    asker: Asker,
    made: Mutex<Made>,
}

/// What made the list in force.
#[derive(Default)]
struct Made {
    /// The definitions of the list in force, or `None` where it holds what a refused file at the
    /// start would decide.
    definitions: Option<Definitions>,
    /// The last refusal said, so that the same one is not said again.
    refused: Option<String>,
    /// The table of the list in force where it was not published, for the next scan to try again.
    unwritten: Option<Unwritten>,
}

/// A table that was not published.
struct Unwritten {
    table: Table,
    /// The line that said so, so that the same one is not said again.
    said: String,
}

impl Rules {
    /// Makes the list in force at the start of the daemon of `home` from the file as the registry
    /// read it, `read`, with the profiles of Hive's setups that a list may not close a point of,
    /// `profiles`, and says what came of it. `takes_answers` says whether the daemon takes the
    /// person's answers to the items of the inbox (`Handles::takes_answers`). The router leaves
    /// every spawn of a worker as it is ([`Rules::start_with`]).
    ///
    /// # Errors
    ///
    /// Where the thread of the asker does not start.
    pub fn start(
        home: &Path,
        read: Result<Definitions, Unread>,
        profiles: Arc<dyn Profiles>,
        takes_answers: bool,
    ) -> io::Result<(Self, Vec<String>)> {
        Self::start_with(home, read, profiles, takes_answers, Arc::new(NoSpawns))
    }

    /// The start of [`Rules::start`], where `spawns` says what becomes of a worker that a session is
    /// about to spawn, as far as the file has the router change one (`Handles::spawns`).
    ///
    /// # Errors
    ///
    /// Where the thread of the asker does not start.
    pub fn start_with(
        home: &Path,
        read: Result<Definitions, Unread>,
        profiles: Arc<dyn Profiles>,
        takes_answers: bool,
        spawns: Arc<dyn Spawns>,
    ) -> io::Result<(Self, Vec<String>)> {
        Self::start_guarded(home, read, profiles, takes_answers, spawns, None)
    }

    /// The start of [`Rules::start_with`], with the rules of the sanitizer at the head of each list, which
    /// ask `guards`. Without them a list holds no rule of the sanitizer.
    ///
    /// # Errors
    ///
    /// Where the thread of the asker does not start.
    pub fn start_guarded(
        home: &Path,
        read: Result<Definitions, Unread>,
        profiles: Arc<dyn Profiles>,
        takes_answers: bool,
        spawns: Arc<dyn Spawns>,
        guards: Option<Arc<dyn Guards>>,
    ) -> io::Result<(Self, Vec<String>)> {
        let caches = Arc::new(Caches::default());
        let handles = Handles {
            caches: Arc::clone(&caches) as Arc<dyn CacheClocks>,
            profiles,
            takes_answers,
            spawns,
            records: records_of(home, std::env::home_dir().as_deref()),
        };
        let definitions = read.as_ref().ok().cloned();
        let (asker, started) = start::start(home, of(guards.as_ref()), read, &handles)?;
        let mut said = Vec::new();
        said.extend(started.said().map(|line| format!("hive daemon: {line}")));
        let (definitions, refused, table, published) = match started {
            Started::Made(in_force) => (definitions, None, in_force.table, in_force.published),
            Started::Held {
                why,
                table,
                published,
                ..
            } => (None, Some(why), table, published),
        };
        let mut made = Made {
            definitions,
            refused,
            unwritten: None,
        };
        said.extend(made.published(home, table, &published));
        let rules = Self {
            home: home.to_owned(),
            handles,
            guards,
            caches,
            asker,
            made: Mutex::new(made),
        };
        Ok((rules, said))
    }

    /// Takes the file again after a scan that changed the definition files, as the registry now
    /// reads it, `read`, and says what came of it (the module doc).
    pub fn take(&self, read: Result<Definitions, Unread>) -> Vec<String> {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        let definitions = match read {
            Ok(definitions) => definitions,
            Err(unread) => {
                let mut said = made.said_once(
                    unread.to_string(),
                    "the file of rules gives no list, so the list in force stays",
                );
                said.extend(made.publish_again(&self.home));
                return said;
            }
        };
        if made.definitions.as_ref() == Some(&definitions) {
            made.refused = None;
            return made.publish_again(&self.home).into_iter().collect();
        }
        match put_in_force(
            &self.asker,
            &self.home,
            of(self.guards.as_ref()),
            &definitions,
            &self.handles,
        ) {
            Ok(in_force) => {
                made.definitions = Some(definitions);
                made.refused = None;
                made.published(&self.home, in_force.table, &in_force.published)
                    .into_iter()
                    .collect()
            }
            Err(refused) => {
                let mut said = made.said_once(
                    refused.to_string(),
                    "the file of rules makes no list, so the list in force stays",
                );
                said.extend(made.publish_again(&self.home));
                said
            }
        }
    }

    /// Publishes the table of the list in force again where it was not written, after a scan that
    /// changed no definition file, and says what came of it (the module doc). A table that was
    /// written is not written again.
    pub fn publish_again(&self) -> Option<String> {
        self.made
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .publish_again(&self.home)
    }

    /// Asks the list in force at the hook of `ask`, waiting `within` at most, timed on `clock`
    /// (`super::hook::decide`), where the session of the ask has the cache `cache` at the time
    /// of the ask, or where Hive knows nothing of it, `None` (the module doc).
    pub fn decide(
        &self,
        ask: Ask,
        cache: Option<CacheNow>,
        within: Duration,
        clock: &dyn Clock,
    ) -> Decided {
        self.caches
            .put(ask.session.zip(cache).map(|(session, cache)| Cache {
                session,
                at: ask.at,
                cache,
            }));
        let mut decided = hook::decide(&self.asker, ask, within, clock);
        self.caches.put(None);
        // A rule that gave no answer acted on nothing that was found.
        let is_answered = matches!(decided.asked, Asked::Answered(_));
        if let Some(guards) = self.guards.as_ref().filter(|_| is_answered) {
            for decision in &mut decided.decisions {
                decision.found = found_by(decision.rule.as_str(), &decided.ask, guards.as_ref());
            }
        }
        decided
    }

    /// The asker of the list in force.
    pub fn asker(&self) -> &Asker {
        &self.asker
    }
}

/// The rules of the sanitizer that ask `guards`, or none.
fn of(guards: Option<&Arc<dyn Guards>>) -> SanitizerRules {
    guards.map_or_else(SanitizerRules::of_this_build, SanitizerRules::asking)
}

impl Made {
    /// The line that says `why` after `what`, where it is not the last refusal said.
    fn said_once(&mut self, why: String, what: &str) -> Vec<String> {
        if self.refused.as_deref() == Some(why.as_str()) {
            return Vec::new();
        }
        let line = format!("hive daemon: {what}: {why}");
        self.refused = Some(why);
        vec![line]
    }

    /// Keeps whether `table`, that of the list now in force, was published in `home`, and gives
    /// the line that says that it was not.
    fn published(
        &mut self,
        home: &Path,
        table: Table,
        published: &io::Result<()>,
    ) -> Option<String> {
        let said = unpublished(home, published);
        self.unwritten = said.clone().map(|said| Unwritten { table, said });
        said
    }

    /// Publishes the table that was not written again, where there is one, and gives the line that
    /// says that it is written, or why not where that is not the last such line.
    fn publish_again(&mut self, home: &Path) -> Option<String> {
        let Unwritten { table, said } = self.unwritten.take()?;
        let published = table::publish(home, &table);
        match self.published(home, table, &published) {
            None => Some("hive daemon: the table of the rules in force is written now".to_owned()),
            again => again.filter(|line| *line != said),
        }
    }
}

/// The cache of the session of the ask that the job of a hook asks now, which the cache guard
/// reads (the module doc).
#[derive(Default)]
pub struct Caches(Mutex<Option<Cache>>);

/// The cache of one session at the time of one ask.
#[derive(Clone, Copy)]
struct Cache {
    session: SessionId,
    at: Timestamp,
    cache: CacheNow,
}

impl Caches {
    fn put(&self, cache: Option<Cache>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = cache;
    }
}

impl CacheClocks for Caches {
    fn at(&self, session: SessionId, at: Timestamp) -> Option<CacheNow> {
        let cache = (*self.0.lock().unwrap_or_else(PoisonError::into_inner))?;
        (cache.session == session && cache.at == at).then_some(cache.cache)
    }
}

/// Where the records of the sessions that the daemon of `home` launched stand, for the person whose folder is
/// `user`: by the name of the home that the daemon was given, and by the one to which its links lead. The disk is
/// asked here, at the start of the daemon, and by no call.
fn records_of(home: &Path, user: Option<&Path>) -> Option<Records> {
    let named = std::path::absolute(home).ok();
    let led = std::fs::canonicalize(home).ok();
    let homes: Vec<&str> = [&named, &led]
        .into_iter()
        .filter_map(|home| home.as_deref()?.to_str())
        .collect();
    Records::of(System::here(), &homes, user.and_then(Path::to_str))
}

/// The line that says that the table of the list in force was not published in `home`, where it
/// was not, and what the hooks do meanwhile. The table before it is removed then
/// ([`table::publish`]), and where it could not be, the shim still reads it.
fn unpublished(home: &Path, published: &io::Result<()>) -> Option<String> {
    published.as_ref().err().map(|error| {
        let meanwhile = if table::read(home).is_some() {
            "go by the table of the list before it, which could not be removed"
        } else {
            "go on at every point"
        };
        format!(
            "hive daemon: the table of the rules in force was not written, so while the daemon does not answer, the hooks {meanwhile}: {error}"
        )
    })
}

#[cfg(test)]
mod tests;
