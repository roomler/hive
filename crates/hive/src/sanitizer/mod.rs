//! The sanitizer of a home: the one function that masks a text (`hive_rules::sanitizer`) over the
//! values that the vault of the home guards and over the patterns, the forms in which secrets come (B30,
//! `docs/concepts/sanitizer.md`).
//!
//! It stands at two doors of what Hive stores. The store asks it for each body
//! ([`hive_store::contract::Sanitizer`]). A job of the writer of the store takes the values once
//! ([`HomeSanitizer::known`]) and masks the text of each of its events by them
//! ([`hive_rules::sanitizer::event()`]).
//!
//! **It follows the vault.** The values that it finds are those that the vault guards at the time
//! of the text. It looks at the files of the vault before each body and once for each job, by
//! their length, their time and their id, and where one of them changed the matcher is made again.
//! A home whose person made no vault has a matcher that finds nothing, and no store of the system
//! is opened for it.
//!
//! **No job waits for the vault.** The matcher needs its key, which a store of the system holds,
//! and such a store can take long or not answer at all. So the matcher is made on a thread apart.
//! Whoever takes a text in calls [`HomeSanitizer::ready`] first, on a thread of its own and with no
//! lock of the daemon held, and waits for it, but no longer than [`WITHIN`]. A vault that took longer
//! is waited for no more until it changes, so a store that hangs holds up the texts of one moment and
//! not each that comes. A job of the writer of the store never waits. One that finds the vault changed
//! has it read as well, and goes on as where the sanitizer is closed. A vault that changes while an
//! earlier reading of it still waits for the store is read beside that one, so that what a person does
//! about a store that never answers takes hold, up to [`MAKES`] at once. So such a store keeps a few
//! threads of the daemon and no more.
//!
//! **Closed is not empty.** Where a vault stands and its matcher cannot be made, as where the
//! system would have to ask the person before it gives the key, or where the folder of the vault
//! holds its files and lost the one with its id, the sanitizer is closed, and
//! [`HomeSanitizer::closed`] says why. A body is then unchecked, and no store takes it. An event
//! passes, since a run without its events is told wrong, checked against the values that were found
//! last where there are any, and by the patterns, which need no vault. It tries again once a file of the
//! vault changes, and [`AGAIN_MS`] after
//! an answer, since a store that was locked says nothing when it opens. A store that gives no answer is
//! not asked again before the vault changes: the reading that waits for it takes the answer whenever
//! it comes.
//!
//! It holds no value: the matcher keeps keyed fingerprints (`hive_vault::matcher`).

use std::fs::Metadata;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use hive_core::clock::Clock;
use hive_core::event::secret;
use hive_core::handle::SecretRef;
use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use hive_rules::sanitizer::rules::seen_in;
use hive_rules::sanitizer::{Denied, Finder, Hit, Input, Masked, Patterns, Together, input, mask};
use hive_store::contract::{Checked, Sanitizer};
use hive_vault::matcher::Matcher;
use hive_vault::vault::Vault;

use crate::vault::{self, By, NotOpened};

pub mod guards;
mod searched;
#[cfg(test)]
pub(crate) mod tests;

pub use searched::{Reading, Searched};

/// How long a sanitizer that is closed waits before it tries again without a change of the vault,
/// in milliseconds.
pub const AGAIN_MS: i64 = 10_000;

/// How long whoever takes a text in waits for the matcher to be made. A store that is there answers
/// in far less, and this leaves time for one that the system starts first. The shim of a hook waits
/// less, and keeps the hook in the spool.
pub const WITHIN: Duration = Duration::from_secs(5);

/// How many make the matcher at once, each after a change of the vault that the one before it did
/// not see.
pub const MAKES: usize = 8;

/// How many readings that began after somebody came may end before a change of the vault, for one that
/// waits on: a vault that changes under each reading would keep it waiting without end.
const OVERTAKEN: u64 = 3;

/// What a sanitizer says while the matcher of a vault that changed is made.
const READING: &str = "the vault changed, and is being read";

/// What it says once that takes longer than [`WITHIN`].
const SILENT: &str = "the store that keeps the key of the vault does not answer";

/// What a sanitizer says of a folder of a vault that lost the file with its id, or that the system
/// does not let the daemon look at.
const LOST: &str = "the folder of the vault is there, and no vault stands in it: its file vault.json \
                    is missing, or the folder cannot be looked at";

/// What a sanitizer says where the making of the matcher stopped on a fault.
const FAULT: &str = "the making of the matcher stopped on a fault of this build";

/// The files of a vault whose change can change what its matcher finds, or whether it is made.
const FILES: [&str; 5] = [
    "vault.json",
    "handles.json",
    "known.json",
    "key.json",
    "key.txt",
];

/// The folders of a vault: that of its encrypted files and that of its grants. What comes and goes in
/// them comes with a change of a file, so only whether they are there counts.
const FOLDERS: [&str; 2] = ["files", "grants"];

/// What a text is searched by, as the functions that mask ask for it: the values of one matcher, and the
/// patterns.
#[derive(Clone, Debug)]
pub struct Values {
    known: OfVault,
    patterns: Arc<Patterns>,
}

impl Values {
    /// Whether the vault guards a value among them.
    fn guards(&self) -> bool {
        self.known.longest() > 0
    }

    /// Whether these are the same as `other`: those of one matcher, with the same patterns. A vault that
    /// changed in between has another matcher.
    fn are_those_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.known.0, &other.known.0) && Arc::ptr_eq(&self.patterns, &other.patterns)
    }

    fn both(&self) -> Together<'_> {
        Together {
            known: &self.known,
            patterns: &self.patterns,
        }
    }
}

impl Finder for Values {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        self.both().find(text)
    }

    fn longest(&self) -> usize {
        self.both().longest()
    }

    fn known(&self) -> Option<&dyn Finder> {
        Some(&self.known)
    }
}

/// The values that a vault guards.
#[derive(Clone, Debug)]
struct OfVault(Arc<Matcher>);

impl Finder for OfVault {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        self.0
            .find(text)
            .into_iter()
            .map(|span| Hit {
                start: span.start,
                end: span.end,
                secret: SecretRef::Handle {
                    handle: span.handle,
                },
            })
            .collect()
    }

    fn longest(&self) -> usize {
        self.0.longest()
    }
}

/// The values against which the texts of one job are checked ([`HomeSanitizer::known`]). Whoever takes
/// older ones is given the reason with them, since a value that came into the vault since then passes,
/// and that is to be said.
#[must_use]
#[derive(Clone, Debug)]
pub enum Known {
    /// Those that the vault guards now.
    Now(Arc<Values>),
    /// The vault could not be asked.
    Before {
        /// Those that were found last. Where there are none, as where the vault is the first of its home,
        /// an event is checked by the patterns alone, which need no vault. `None` is for a sanitizer that
        /// has no patterns either, and an event then passes unchecked.
        values: Option<Arc<Values>>,
        /// Why it could not be asked.
        why: Closed,
    },
}

/// What stands in a text that Hive is about to send into a session. Only a clean one is sent, and the
/// words are for whoever sent it: they hold no value.
#[must_use]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SentIn {
    /// Nothing that is looked for.
    Clean,
    /// These secrets, each by its handle or by what it looks like, with the line and the character at which
    /// it begins.
    Found(String),
    /// Nobody can say it, for this reason.
    CannotLook(String),
}

/// What a text of a project is searched by, and what a call of it may not read or run: what ships with
/// Hive.
struct OfProject {
    patterns: Arc<Patterns>,
    denied: Arc<Denied>,
}

/// Why no matcher could be made of a vault that stands, in words that hold no value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Closed(pub String);

/// What a file was when it was looked at, or `None` where it was not there.
type Seen = Option<(u64, Option<SystemTime>, u64)>;

/// What the files of a vault were when they were looked at, the settings first: another mark says that
/// one changed.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mark(Vec<Seen>);

/// Where the matcher comes from.
pub trait Guarded: Send + Sync {
    /// The files that the matcher is made of, as they are now.
    fn mark(&self) -> Mark;

    /// The matcher as the vault stands now: an empty one where the person made no vault.
    fn matcher(&self) -> Result<Matcher, Closed>;
}

/// The vault of a home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VaultOf(pub PathBuf);

impl VaultOf {
    /// The matcher of the vault as `standing` opens it: for the matcher, so that no store of the system
    /// asks the person.
    fn matcher_of(
        &self,
        standing: impl FnOnce(&Path, By) -> Result<Option<Vault>, NotOpened>,
    ) -> Result<Matcher, Closed> {
        match standing(&self.0, By::Matcher) {
            // The first add of the person writes the file with the id before any other of them. The lock
            // of the vault is taken before that, and says nothing.
            Ok(None) if self.mark().0[1..].iter().any(Option::is_some) => {
                Err(Closed(LOST.to_owned()))
            }
            Ok(None) => Ok(Matcher::empty()),
            Ok(Some(vault)) => vault.matcher().map_err(|error| Closed(vault::said(&error))),
            Err(error) => Err(Closed(error.to_string())),
        }
    }
}

impl Guarded for VaultOf {
    fn mark(&self) -> Mark {
        let folder = vault::folder(&self.0);
        let files = FILES.map(|name| seen(&folder.join(name)));
        let folders = FOLDERS.map(|name| stands(&folder.join(name)));
        let settings = seen(&self.0.join(vault::SETTINGS));
        Mark([settings].into_iter().chain(files).chain(folders).collect())
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        self.matcher_of(vault::standing)
    }
}

/// What `file` is now. One that is there and cannot be looked at is none of those that were seen
/// before, so that the matcher is made again and says why.
fn seen(file: &Path) -> Seen {
    match std::fs::metadata(file) {
        Ok(found) => Some((found.len(), found.modified().ok(), id(&found))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some((u64::MAX, None, 0)),
    }
}

/// Whether `folder` is there, and that it is the same one. Its time is that of the last change in it.
fn stands(folder: &Path) -> Seen {
    seen(folder).map(|(_, _, id)| (0, None, id))
}

/// The id of a file on its disk, which another file that takes its name does not have, where the
/// system gives one without opening the file.
#[cfg(unix)]
fn id(found: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(found)
}

/// The time at which the file was made stands in for its id on Windows.
#[cfg(windows)]
fn id(found: &Metadata) -> u64 {
    std::os::windows::fs::MetadataExt::creation_time(found)
}

/// What the last making gave.
struct Held {
    mark: Mark,
    at: Timestamp,
    values: Result<OfVault, Closed>,
    /// The values of the last matcher that was made, which is that of `values` where it is open.
    last: Option<OfVault>,
}

/// The sanitizer of a home. A clone of it is the same one.
#[derive(Clone)]
pub struct HomeSanitizer(Arc<Of>);

/// What the clones of a sanitizer share.
struct Of {
    guarded: Box<dyn Guarded>,
    /// What ships with Hive, which holds in each project.
    shipped: OfProject,
    /// The values of a vault that was never read: none. It is one, so that a look that finds it again gives
    /// the same values as the look before.
    empty: OfVault,
    clock: Arc<dyn Clock>,
    /// How long one waits: [`WITHIN`].
    within: Duration,
    /// Who makes the matcher, so that it is made once for each change. Held only to read or to write
    /// what it holds, and to look at the files of the vault.
    making: Mutex<Making>,
    /// Told where a making ended.
    made: Condvar,
    /// Held only to read or to write what it holds, and taken after `making` where one holds both.
    held: Mutex<Option<Held>>,
    /// The values that the looks gave since the vault and the files changed ([`Of::joined`]). Taken after
    /// `held`.
    joined: Mutex<Vec<Arc<Values>>>,
    /// Why it was closed when the person was told last ([`HomeSanitizer::news`]), or `None` where it was
    /// open.
    told: Mutex<Option<Closed>>,
}

/// Who makes the matcher, and who waits for it.
#[derive(Default)]
struct Making {
    /// How many were begun, which is the number of the last one.
    begun: u64,
    /// The number of the last one whose matcher was taken: one that was begun before it and ends
    /// after it read an older vault.
    taken: u64,
    /// The vault as the last one saw it, while it runs.
    reads: Option<Mark>,
    /// When the last one began.
    began: Option<Timestamp>,
    /// How many run.
    runs: usize,
    /// The vault for which somebody waited in vain, and for which nobody waits again.
    late: Option<Mark>,
}

impl Making {
    /// Whether nobody reads the vault as `mark` says that it is, and there is room for one more.
    fn is_free(&self, mark: &Mark) -> bool {
        self.reads.as_ref() != Some(mark) && self.runs < MAKES
    }

    /// Whether the last one, which runs, takes longer than `within` at `now`. From a clock that was set
    /// back on, its time is counted anew.
    fn hangs(&mut self, now: Timestamp, within: Duration) -> bool {
        let began = self.began.map_or(now, |began| began.min(now));
        self.began = Some(began);
        let took = now.unix_millis() - began.unix_millis();
        u128::try_from(took).is_ok_and(|took| took > within.as_millis())
    }
}

impl HomeSanitizer {
    /// The sanitizer over the vault of `home`. Nothing is read until the first text.
    pub fn of(home: &Path, clock: Arc<dyn Clock>) -> Self {
        Self::over(Box::new(VaultOf(home.to_owned())), clock)
    }

    /// The sanitizer over what `guarded` gives.
    pub fn over(guarded: Box<dyn Guarded>, clock: Arc<dyn Clock>) -> Self {
        Self::waiting(guarded, clock, WITHIN)
    }

    /// The same, for which one waits as long as `within`.
    fn waiting(guarded: Box<dyn Guarded>, clock: Arc<dyn Clock>, within: Duration) -> Self {
        Self(Arc::new(Of {
            guarded,
            shipped: OfProject {
                patterns: Arc::new(Patterns::new([])),
                denied: Arc::new(Denied::new([], [])),
            },
            empty: OfVault(Arc::new(Matcher::empty())),
            clock,
            within,
            making: Mutex::default(),
            made: Condvar::new(),
            held: Mutex::new(None),
            joined: Mutex::default(),
            told: Mutex::default(),
        }))
    }

    /// Has the vault read where it changed since the last reading, or where a closed sanitizer waited
    /// long enough, and waits for that. It waits [`WITHIN`] at the most for each reading, not at all for
    /// a vault that took longer before, and for no more than [`OVERTAKEN`] readings.
    pub fn ready(&self) {
        if self.0.stale().is_none() {
            return;
        }
        let mut making = lock(&self.0.making);
        let most = making.begun + OVERTAKEN;
        // Another may have read it while this one waited, and it may have changed once more.
        while let Some(mark) = self.0.stale() {
            if making.taken >= most {
                return;
            }
            self.reads(&mut making, &mark);
            if making.runs == 0 || making.late.as_ref() == Some(&mark) {
                return;
            }
            let (after, ended) = (self.0.made.wait_timeout(making, self.0.within))
                .unwrap_or_else(PoisonError::into_inner);
            making = after;
            if ended.timed_out() {
                making.late = Some(mark);
                return;
            }
        }
    }

    /// Has the vault read on a thread apart, unless one reads it now as `mark` says that it is, or
    /// [`MAKES`] read it already. The mark was taken before: a change that comes between the two is seen
    /// by the next look.
    fn reads(&self, making: &mut Making, mark: &Mark) {
        if !making.is_free(mark) {
            return;
        }
        making.begun += 1;
        making.began = Some(self.0.clock.now());
        making.runs += 1;
        making.reads = Some(mark.clone());
        let (of, mark, number) = (self.clone(), mark.clone(), making.begun);
        let apart = thread::Builder::new().name("matcher".to_owned());
        if apart.spawn(move || of.takes(mark, number)).is_err() {
            // A thread that the system refuses leaves the sanitizer as it is, for the next look.
            making.runs -= 1;
            making.reads = None;
        }
    }

    /// Makes the matcher of the vault as `mark` says that it is, the `number`th that was begun, and
    /// takes it, unless one that was begun later was taken before.
    fn takes(&self, mark: Mark, number: u64) {
        // A fault is held as any reason is, or each look would run into it again at once.
        let values = panic::catch_unwind(AssertUnwindSafe(|| self.0.guarded.matcher()))
            .unwrap_or_else(|_| Err(Closed(FAULT.to_owned())))
            .map(|made| OfVault(Arc::new(made)));
        // The time of the answer: a store can take longer to say no than a closed one waits.
        let at = self.0.clock.now();
        let mut making = lock(&self.0.making);
        making.runs -= 1;
        if making.begun == number {
            making.reads = None;
        }
        if making.taken < number {
            making.taken = number;
            let mut held = lock(&self.0.held);
            let before = held.take().and_then(|held| held.last);
            *held = Some(Held {
                mark,
                at,
                last: values.as_ref().ok().cloned().or(before),
                values,
            });
        }
        drop(making);
        self.0.made.notify_all();
    }

    /// The values that the vault guards now, or why they cannot be asked for. It never waits for
    /// the vault: one that changed is read on a thread apart, and closed until it was read.
    pub fn values(&self) -> Result<Arc<Values>, Closed> {
        match self.known() {
            Known::Now(values) => Ok(values),
            Known::Before { why, .. } => Err(why),
        }
    }

    /// The values against which the texts of one job are checked. It never waits for the vault, as
    /// [`HomeSanitizer::values`].
    ///
    /// A job takes them once, since a look at the vault costs more than the check of an event, and
    /// a job of an import holds thousands.
    pub fn known(&self) -> Known {
        self.known_in(None)
    }

    /// The same for a text of `project`, whose files can add patterns of their own. `None` is for a text
    /// of no project, and for one of which nobody can say it: only what the installation adds is looked
    /// for in it, so that the file of one project changes nothing in the texts of another.
    pub fn known_in(&self, project: Option<ProjectId>) -> Known {
        let patterns = self.guards_of(project).patterns.clone();
        let of = |known: OfVault| self.0.joined(known, patterns);
        let behind = self.behind();
        let held = lock(&self.0.held);
        let why = match held.as_ref().map(|held| &held.values) {
            Some(Err(why)) => why.clone(),
            Some(Ok(values)) => match behind {
                None => return Known::Now(of(values.clone())),
                Some(why) => why,
            },
            None => behind.unwrap_or_else(|| Closed(READING.to_owned())),
        };
        // Where no matcher was made yet, the patterns are left.
        let last = held.as_ref().and_then(|held| held.last.clone());
        let last = last.unwrap_or_else(|| self.0.empty.clone());
        Known::Before {
            values: Some(of(last)),
            why,
        }
    }

    /// The patterns that a text of a project is searched by, and what a call of it may not read or run. No
    /// file adds to what ships with Hive yet, so it is the same in each.
    fn guards_of(&self, _: Option<ProjectId>) -> &OfProject {
        &self.0.shipped
    }

    /// What no call of `project` may read and run: what ships with Hive, and what the files of the
    /// installation and of the project add.
    pub fn denied_in(&self, project: Option<ProjectId>) -> Arc<Denied> {
        Arc::clone(&self.guards_of(project).denied)
    }

    /// What stands in a text that Hive is about to send into a session of `project`: a prompt, a steer, a
    /// brief. It never waits for the vault.
    pub fn sent_in(&self, project: Option<ProjectId>, text: &str) -> SentIn {
        let (values, closed) = match self.known_in(project) {
            Known::Now(values) => (Some(values), None),
            Known::Before { values, why } => (values, Some(why)),
        };
        let seen = values.map(|values| seen_in(text, &*values));
        let stands = seen.as_ref().and_then(|seen| seen.stands());
        if let Some(why) = seen.as_ref().and_then(|seen| seen.unsearched()) {
            let stands = stands.map(|stands| format!(", and in it stands {stands}"));
            let why = why.words();
            return SentIn::CannotLook(format!("it {why}{}", stands.unwrap_or_default()));
        }
        match (stands, closed) {
            (Some(stands), _) => SentIn::Found(stands.to_owned()),
            (None, Some(Closed(why))) => SentIn::CannotLook(why),
            (None, None) => SentIn::Clean,
        }
    }

    /// What the person is to be told by a job with the values `known`: that the sanitizer closed, that it
    /// is closed for another reason, or that it opened again, each once however many jobs ask. A vault
    /// that is being read is no news, unless that takes longer than one waits.
    pub fn news(&self, known: &Known) -> Option<String> {
        let (closed, checked) = match known {
            Known::Now(_) => (None, true),
            Known::Before { values, why } => {
                (Some(why), values.as_ref().is_some_and(|last| last.guards()))
            }
        };
        let mut told = lock(&self.0.told);
        if told.as_ref() == closed || closed.is_some_and(|why| why.0 == READING) {
            return None;
        }
        *told = closed.cloned();
        let names = if checked {
            "checked against the values that were known last"
        } else {
            "checked by the patterns alone, and not against the values of the vault"
        };
        Some(match closed {
            Some(Closed(why)) => format!(
                "the sanitizer is closed: {why}. Until it opens no body is stored, and the names in \
                 events are {names}"
            ),
            None => "the sanitizer is open again".to_owned(),
        })
    }

    /// Why the sanitizer is closed, or `None` where it checks.
    pub fn closed(&self) -> Option<Closed> {
        self.values().err()
    }

    /// Masks a text that is no event.
    pub fn mask(&self, text: &[u8]) -> Result<Masked, Closed> {
        Ok(mask(text, &*self.values()?))
    }

    /// A line or a file that a harness gave, with each value masked and with words in the place of what
    /// cannot be searched to its end ([`hive_rules::sanitizer::input()`]), or `None` while the
    /// sanitizer is closed. It is for a text that is kept or shown: whoever takes an id or a folder from
    /// it asks the function itself, which says where the words stand.
    pub fn input(&self, given: &[u8]) -> Option<Vec<u8>> {
        let values = self.values().ok()?;
        Some(input(given, &*values).map_or_else(|| given.to_vec(), Input::into_text))
    }

    /// Why what is held is not what the vault holds now, or `None` where it is. The vault is then read on
    /// a thread apart. A reading that takes long is told also where nobody waited for it, as where jobs
    /// alone ask.
    fn behind(&self) -> Option<Closed> {
        let mark = self.0.stale()?;
        let mut making = lock(&self.0.making);
        self.reads(&mut making, &mark);
        let hangs = making.hangs(self.0.clock.now(), self.0.within);
        let late = hangs || making.late.as_ref() == Some(&mark);
        let why = if late { SILENT } else { READING };
        Some(Closed(why.to_owned()))
    }
}

impl Of {
    /// The files of the vault as they are now, where the matcher has to be made: nothing was made
    /// yet, one of them changed, or a closed one waited long enough.
    fn stale(&self) -> Option<Mark> {
        let mark = self.guarded.mark();
        let now = self.clock.now();
        let fresh = lock(&self.held).as_ref().is_some_and(|held| {
            held.mark == mark && (held.values.is_ok() || !waited(held.at, now))
        });
        (!fresh).then_some(mark)
    }

    /// The values `known` with the patterns. They are the same ones for as long as the vault and the files
    /// are, so that whoever looks twice sees that nothing changed and searches nothing again.
    fn joined(&self, known: OfVault, patterns: Arc<Patterns>) -> Arc<Values> {
        let mut joined = lock(&self.joined);
        joined.retain(|last| Arc::ptr_eq(&last.known.0, &known.0));
        let last = joined
            .iter()
            .find(|last| Arc::ptr_eq(&last.patterns, &patterns));
        if let Some(last) = last {
            return Arc::clone(last);
        }
        let values = Arc::new(Values { known, patterns });
        joined.push(Arc::clone(&values));
        values
    }
}

/// What a lock holds, also after a thread that held it panicked: what it holds is written whole.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether [`AGAIN_MS`] passed from `at` to `now`. A clock that was set back counts as passed.
fn waited(at: Timestamp, now: Timestamp) -> bool {
    !(0..AGAIN_MS).contains(&(now.unix_millis() - at.unix_millis()))
}

impl Sanitizer for HomeSanitizer {
    fn check(&self, _door: secret::Door, body: &[u8]) -> Checked {
        match self.mask(body) {
            Ok(Masked::Clean) => Checked::Clean,
            Ok(Masked::Rewritten(rewritten)) => Checked::Rewritten(rewritten.into_text()),
            Ok(Masked::Held(_)) => Checked::Held,
            Err(Closed(_)) => Checked::Unchecked,
        }
    }
}
