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
//! What was read of a vault counts as the vault only where this is the same behind the reading as before it. One that
//! goes away meanwhile reads as one that guards nothing. So the sanitizer is closed after such a reading, whatever the
//! vault looks like by then, and the next look has it read again. The values that were read mask all the same, beside
//! those that were found last, until the vault is read at rest. They are the values that the vault held meanwhile, each
//! once however often it was read, under eight keys at the most ([`keeping`]). A home that goes and is back within one
//! reading is not seen, unless somebody looks while it is away.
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
//! **The file `sanitizer.toml` of the home adds** patterns, paths and commands, which whoever holds the registry
//! gives ([`HomeSanitizer::adds`]), and the texts that it allows ([`allowed`]), by which a door goes once the
//! person said yes to them ([`consent`]). Where the file does not read, nobody knows what it was meant to add, so the
//! sanitizer is closed until it does, and goes by what the file added as it read last.
//!
//! **Closed is not empty.** Where a vault stands and its matcher cannot be made, as where the
//! system would have to ask the person before it gives the key, or where the folder of the vault
//! holds its files and lost the one with its id, or where it or the home is behind a link that leads
//! to nothing ([`vault::Place::Away`]), the sanitizer is closed, and
//! [`HomeSanitizer::closed`] says why. A body is then unchecked, and no store takes it. An event
//! passes, since a run without its events is told wrong, checked against the values that were found
//! last where there are any, and by the patterns, which need no vault. It tries again once a file of the
//! vault changes, and [`AGAIN_MS`] after
//! an answer, since a store that was locked says nothing when it opens. A store that gives no answer is
//! not asked again before the vault changes: the reading that waits for it takes the answer whenever
//! it comes.
//!
//! **The values of Hive itself** are looked for beside those of the vault: the token of the daemon, the key of its hooks
//! and what reaches the keeper of a session ([`own`]). They never close it.
//!
//! It holds no value: the matcher keeps keyed fingerprints (`hive_vault::matcher`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::Metadata;
use std::io;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use hive_core::clock::Clock;
use hive_core::event::secret;
use hive_core::event::secret::Guard;
use hive_core::handle::{PatternName, SecretRef};
use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Files, Root};
use hive_registry::kind::Kinds;
use hive_registry::kinds::sanitizer::{
    AllowedFile, AllowedText, FILE, InForce, SanitizerKind, in_force,
};
use hive_registry::registry::load;
use hive_rules::contract::Subject;
use hive_rules::sanitizer::denied::{AllowedPath, Judged, Lifted};
use hive_rules::sanitizer::patterns::Allows;
use hive_rules::sanitizer::rules::seen_in;
use hive_rules::sanitizer::{
    Denied, Finder, Hit, Input, Masked, Patterns, Together, input, mask, patterns,
};
use hive_store::contract::{Checked, Sanitizer};
use hive_vault::matcher::Matcher;
use hive_vault::vault::Vault;

use crate::vault::{self, By, Gone, NotOpened, Place};

pub mod allowed;
pub mod consent;
pub mod guards;
pub mod keeping;
pub mod noticed;
pub mod own;
pub(crate) mod place;
mod searched;
pub mod stands;
#[cfg(test)]
pub(crate) mod tests;

use allowed::{AllowKey, Allowed};
use consent::{Asking, End, Entry, Spent, To, Yes};
use keeping::Vaults;
use own::{OfHive, Own};
pub use searched::{Reading, Searched};
use stands::{Runs, Stands};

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

/// What the mark holds in the place of the id where nobody can tell whether the home has a vault, since this is not there.
/// No file gives it, and a home without a vault has another, so the vault is read again as it goes and as it comes back.
fn missed(gone: Gone) -> Seen {
    let nth = match gone {
        Gone::Vault => 1,
        Gone::Home => 2,
        Gone::NoHome => 3,
    };
    Some((0, None, nth))
}

/// What the mark holds of what is there and cannot be looked at.
const UNSEEN: Seen = Some((u64::MAX, None, 0));

/// What a text is searched by, as the functions that mask ask for it: the values of one matcher, and the
/// patterns.
#[derive(Clone, Debug)]
pub struct Values {
    known: WithOwn,
    patterns: Arc<Patterns>,
}

impl Values {
    /// Whether the vault guards a value among them.
    fn guards(&self) -> bool {
        self.known.vault.longest().max(self.known.since.longest()) > 0
    }

    /// What the patterns find in `text` at the byte `at`, and the person did not allow: the name of each pattern and
    /// what it takes for a secret. A value of the vault is none.
    pub fn looked_at(&self, text: &[u8], at: usize) -> Vec<(PatternName, Range<usize>)> {
        self.patterns.found_at(text, at)
    }

    /// Whether these are the same as `other`: those of one matcher, with the same patterns. A vault that
    /// changed in between has another matcher. A value of Hive itself that came in between makes no other ones of them,
    /// or each session that starts would hold the texts of the others.
    fn are_those_of(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.known.vault.0, &other.known.vault.0)
            && Arc::ptr_eq(&self.patterns, &other.patterns)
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

/// The values that have a handle: those that a vault guards, and those of Hive itself.
#[derive(Clone, Debug)]
struct WithOwn {
    vault: OfVault,
    /// What [`Held::since`] holds, and none where the sanitizer is open.
    since: Vaults,
    own: OfHive,
}

impl Finder for WithOwn {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let mut hits = self.vault.find(text);
        hits.extend(self.since.find(text));
        hits.extend(self.own.find(text));
        hits
    }

    fn longest(&self) -> usize {
        let vault = self.vault.longest().max(self.since.longest());
        vault.max(self.own.longest())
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

/// What a text is searched by beside the vault, and what no call may read or run: what ships with Hive, with what
/// the file `sanitizer.toml` adds.
#[derive(Clone)]
struct Adds {
    /// What was made of the file.
    of: InForce,
    /// How many times the file was given and was another than before: 0 where nobody gave it, also none.
    changes: u64,
    /// By what the texts pass that it allows.
    lifts: Lifts,
    patterns: Arc<Patterns>,
    denied: Arc<Denied>,
    /// The files that a session of their project may read.
    files: Arc<[AllowedFile]>,
}

/// By which entries of the file a text passes, and a file.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Entries {
    /// By each: `hive sanitize` asks, for the person ([`HomeSanitizer::adds_and_allows`]).
    Each,
    /// By those to which the person said yes: a door of Hive asks ([`HomeSanitizer::adds`]).
    Those(Vec<Entry>),
}

/// What the person said yes to, and what of it is spent.
#[derive(Default)]
struct Yeses {
    /// The yeses that hold, each with the entry about which the person was asked.
    said: BTreeSet<To>,
    /// Those of the log of which nobody found the words yet that the person read. None of them opens anything.
    logged: BTreeSet<Yes>,
    /// Those that hold by their id alone, until the daemon takes them in with their entries ([`HomeSanitizer::said_to`]).
    by_id: BTreeSet<Yes>,
    /// Those that hold no more, since the file had their entry no more.
    spent: Spent,
    /// Those of them that the log may not have yet.
    unwritten: BTreeSet<Yes>,
    /// The yeses that the entries of the file need, as the last file that read had them. `None` before the first one,
    /// when nobody knows which entries it has.
    stand: Option<BTreeSet<To>>,
    /// When an entry came into the file, by the yes that it needs, for each that the first file did not have.
    since: BTreeMap<To, Timestamp>,
}

impl Yeses {
    /// Whether the person said yes to `entry` and the yes holds.
    fn holds(&self, entry: &Entry) -> bool {
        let needs = To::now(entry, &self.spent);
        self.said.contains(&needs) || self.by_id.contains(&needs.yes)
    }

    /// The yeses that the entries of `file` need.
    fn needed(&self, file: &InForce) -> BTreeSet<To> {
        let entries = Entry::all(&file.adds);
        entries.map(|one| To::now(&one, &self.spent)).collect()
    }

    /// Spends each yes whose entry `file` has no more. A file that does not read spends none, since nobody knows what
    /// it has.
    fn spends(&mut self, file: &InForce, now: Timestamp) {
        if file.unread.is_some() {
            return;
        }
        let stand = self.needed(file);
        let ids: BTreeSet<Yes> = stand.iter().map(|to| to.yes).collect();
        let said = self.said.extract_if(.., |to| !stand.contains(to));
        let logged = self.logged.extract_if(.., |yes| !ids.contains(yes));
        let by_id = self.by_id.extract_if(.., |yes| !ids.contains(yes));
        let gone = said.map(|to| to.yes).chain(logged).chain(by_id);
        for yes in gone.collect::<Vec<Yes>>() {
            self.ends(yes);
        }
        let stand = self.needed(file);
        self.since.retain(|to, _| stand.contains(to));
        if let Some(before) = &self.stand {
            for to in stand.difference(before) {
                self.since.entry(*to).or_insert(now);
            }
        }
        self.stand = Some(stand);
    }

    /// From now on `yes` holds no more, which the log is to say.
    fn ends(&mut self, yes: Yes) {
        self.spent.takes(yes);
        self.unwritten.insert(yes);
    }

    /// Spends the yes `to`, which was given at `at`, where the entry came into the file only then or later: the file did
    /// not have it all the time since. It says whether it did.
    fn was_away(&mut self, to: To, at: Timestamp) -> bool {
        let is_away = self.since.get(&to).is_some_and(|since| at <= *since);
        if is_away {
            self.ends(to.yes);
        }
        is_away
    }
}

/// By what a text passes that the file allows.
#[derive(Clone, PartialEq, Eq)]
struct Lifts {
    entries: Entries,
    /// The key of the home, or why it cannot be read. `None` where no entry lets a text pass, so that nobody asks
    /// for it.
    key: Option<Result<AllowKey, String>>,
}

impl Lifts {
    /// Whether a text passes by `entry`, where the key reads.
    fn goes_by(&self, entry: &AllowedText) -> bool {
        match &self.entries {
            Entries::Each => true,
            Entries::Those(those) => those.contains(&entry.into()),
        }
    }

    /// The files of `file` that a session of their project may read: those to which the person said yes. There are none
    /// where the key does not read, as no text passes then, and none where the file does not read, since nobody knows
    /// then what of it the person took out.
    fn files(&self, file: &InForce) -> Arc<[AllowedFile]> {
        let (Entries::Those(those), Some(Ok(_)), None) = (&self.entries, &self.key, file.unread)
        else {
            return Arc::default();
        };
        let files = those.iter().filter_map(|entry| match entry {
            Entry::File(file) => Some(file.clone()),
            Entry::Text(_) => None,
        });
        files.collect()
    }

    /// The texts of `file` that pass, or `None` where none does.
    fn of(&self, file: &InForce) -> Option<Allowed> {
        let Some(Ok(key)) = &self.key else {
            return None;
        };
        let texts = (file.adds.allowed.iter()).filter(|one| self.goes_by(one));
        let texts = texts.map(|one| (one.pattern.clone(), one.print));
        Some(Allowed::new(key.clone(), texts))
    }
}

impl Adds {
    /// What `of` adds, where what it allows passes by `lifts`, in the home of Hive that is known by `homes`.
    fn of(of: InForce, lifts: Lifts, homes: &[String]) -> Self {
        let allowed = lifts.of(&of).map(|all| Arc::new(all) as Arc<dyn Allows>);
        let patterns = of.adds.patterns.iter().map(|(name, form)| patterns::Added {
            name: name.clone(),
            project: None,
            form: form.clone(),
        });
        let (paths, commands) = (of.adds.read.clone(), of.adds.execute.clone());
        let homes: Vec<&str> = homes.iter().map(String::as_str).collect();
        Self {
            changes: 0,
            patterns: Arc::new(Patterns::new(patterns).allowing(allowed)),
            denied: Arc::new(Denied::new(paths, commands).in_homes(&homes)),
            files: lifts.files(&of),
            lifts,
            of,
        }
    }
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

    /// Whether the vault keeps a value that is too short for the matcher, which then finds it nowhere.
    fn keeps_a_short_one(&self) -> Result<bool, Closed>;

    /// The key by which the texts are known that the person allowed, where there is one.
    fn allow_key(&self) -> io::Result<Option<AllowKey>>;
}

/// The vault of a home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VaultOf(pub PathBuf);

impl VaultOf {
    /// The mark of the vault, whose files and folders `seen` looks at, and of whose folder `place` says what it is.
    /// Each hook has it made three times, and most homes have no vault. So where the file with the id is not there, and
    /// no folder of a vault is either, nothing in the folder is asked for.
    fn marked(
        &self,
        seen: &dyn Fn(&Path) -> Seen,
        place: &dyn Fn(&Path) -> io::Result<Place>,
    ) -> Mark {
        let folder = vault::folder(&self.0);
        let settings = seen(&self.0.join(vault::SETTINGS));
        let [id, others @ ..] = FILES.map(|name| folder.join(name));
        let id = seen(&id);
        if id.is_none() {
            let id = match place(&self.0) {
                Ok(Place::Nothing) => Some(None),
                Ok(Place::Away(gone)) => Some(missed(gone)),
                Ok(Place::Folder) => None,
                Err(_) => Some(UNSEEN),
            };
            if let Some(id) = id {
                let others = [None; FILES.len() - 1 + FOLDERS.len()];
                return Mark([settings, id].into_iter().chain(others).collect());
            }
        }
        let files = others.map(|file| seen(&file));
        // The time of a folder is that of the last change in it.
        let folders = FOLDERS.map(|name| seen(&folder.join(name)).map(|(_, _, id)| (0, None, id)));
        Mark(
            [settings, id]
                .into_iter()
                .chain(files)
                .chain(folders)
                .collect(),
        )
    }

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
        self.marked(&seen, &vault::place)
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        self.matcher_of(vault::standing)
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        let vault = vault::standing(&self.0, By::Matcher);
        let Some(vault) = vault.map_err(|error| Closed(error.to_string()))? else {
            return Ok(false);
        };
        let records = vault
            .records()
            .map_err(|error| Closed(vault::said(&error)))?;
        Ok(records.iter().any(|one| one.guard == Guard::TooShort))
    }

    fn allow_key(&self) -> io::Result<Option<AllowKey>> {
        AllowKey::of(&self.0)
    }
}

/// What `file` is now. One that is there and cannot be looked at is none of those that were seen
/// before, so that the matcher is made again and says why.
fn seen(file: &Path) -> Seen {
    match std::fs::metadata(file) {
        Ok(found) => Some((found.len(), found.modified().ok(), id(&found))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => UNSEEN,
    }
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
    /// Whether a look had the vault read by another mark since this reading began: one that is as before then changed
    /// twice, and is read again.
    passed: bool,
    at: Timestamp,
    /// `None` where the vault did not rest while it was read: it is then read again, whatever its mark is.
    values: Option<Result<OfVault, Closed>>,
    /// The values of the last matcher that was made of a vault at rest, which is that of `values` where it is open.
    last: Option<OfVault>,
    /// The values that were read since then of a vault that did not rest, each once.
    since: Vaults,
}

/// The sanitizer of a home. A clone of it is the same one.
#[derive(Clone)]
pub struct HomeSanitizer(Arc<Of>);

/// What the clones of a sanitizer share.
struct Of {
    guarded: Box<dyn Guarded>,
    /// What ships with Hive, with what the file `sanitizer.toml` adds.
    added: Mutex<Adds>,
    /// The entries of the file to which the person said yes, and of files before it. Held by whoever makes what the
    /// file adds, so that a yes and another file do not cross. Taken before `added`.
    yeses: Mutex<Yeses>,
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
    /// The whole paths by which the home is known, none where the vault is no home's.
    homes: Vec<String>,
    /// The values of Hive itself in the home.
    own: Own,
    /// Who says whether a file that the person allowed stands.
    stands: Stands,
    /// Held only to read or to write what it holds, and taken after `making` where one holds both.
    held: Mutex<Option<Held>>,
    /// The values that the last look gave ([`Of::joined`]). Taken after `held`.
    joined: Mutex<Option<Arc<Values>>>,
    /// Why it was closed when the person was told last ([`HomeSanitizer::news`]), or `None` where it was
    /// open.
    told: Mutex<Option<Closed>>,
}

/// Who makes the matcher, and who waits for it.
#[derive(Default)]
struct Making {
    /// How many were begun, which is the number of the last one.
    begun: u64,
    /// The number of the last one that ended: one that was begun before it and ends after it read an older vault.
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
    /// The sanitizer over the vault of `home`, whose keys no call reads. Nothing is read until the first text, but
    /// where the links of the home lead.
    pub fn of(home: &Path, clock: Arc<dyn Clock>) -> Self {
        let named = std::path::absolute(home).ok();
        let led = std::fs::canonicalize(home).ok();
        let homes = [named, led].into_iter().flatten();
        // A home whose name is no text is known behind its variable all the same.
        let homes = homes.map(|home| home.to_string_lossy().into_owned());
        let guarded = Box::new(VaultOf(home.to_owned()));
        Self::waiting(guarded, homes.collect(), Own::of(Some(home)), clock, WITHIN)
    }

    /// The sanitizer of `home` for a command, which runs once: with what the file `sanitizer.toml` adds as it
    /// stands now, and as a door of Hive goes by it. The daemon gives what its registry holds instead
    /// ([`Self::adds`]).
    pub fn as_it_stands(home: &Path, clock: Arc<dyn Clock>) -> Self {
        let sanitizer = Self::of(home, clock);
        sanitizer.adds(file_of(home, &Disk));
        sanitizer
    }

    /// The sanitizer over what `guarded` gives.
    pub fn over(guarded: Box<dyn Guarded>, clock: Arc<dyn Clock>) -> Self {
        Self::waiting(guarded, Vec::new(), Own::of(None), clock, WITHIN)
    }

    /// The same, for which one waits as long as `within`, in the home that is known by `homes`.
    fn waiting(
        guarded: Box<dyn Guarded>,
        homes: Vec<String>,
        own: Own,
        clock: Arc<dyn Clock>,
        within: Duration,
    ) -> Self {
        Self(Arc::new(Of {
            guarded,
            added: Mutex::new(Adds::of(
                InForce::default(),
                Lifts {
                    entries: Entries::Those(Vec::new()),
                    key: None,
                },
                &homes,
            )),
            homes,
            own,
            stands: Stands::default(),
            yeses: Mutex::default(),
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
    ///
    /// It looks for the values of Hive itself first ([`own`]).
    pub fn ready(&self) {
        self.0.own.looks(self.0.clock.now());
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
        if let Some(held) = lock(&self.0.held).as_mut() {
            held.passed |= held.mark != *mark;
        }
        let (of, mark, number) = (self.clone(), mark.clone(), making.begun);
        let apart = thread::Builder::new().name("matcher".to_owned());
        if apart.spawn(move || of.takes(mark, number)).is_err() {
            // A thread that the system refuses leaves the sanitizer as it is, for the next look.
            making.runs -= 1;
            making.reads = None;
        }
    }

    /// Makes the matcher of the vault as `mark` says that it is, the `number`th that was begun, and
    /// takes it, unless one that was begun later was taken before. Where the vault is another once it was read, what was
    /// made only masks beside what was found last, and the next look has the vault read again.
    fn takes(&self, mark: Mark, number: u64) {
        // A fault is held as any reason is, or each look would run into it again at once.
        let values = panic::catch_unwind(AssertUnwindSafe(|| self.0.guarded.matcher()))
            .unwrap_or_else(|_| Err(Closed(FAULT.to_owned())))
            .map(|made| OfVault(Arc::new(made)));
        // The time of the answer: a store can take longer to say no than a closed one waits.
        let at = self.0.clock.now();
        let rested = self.0.guarded.mark() == mark;
        let found = match &values {
            Ok(made) if !rested => Vaults::of(made.clone()),
            _ => Vaults::default(),
        };
        // Each hook waits for the locks, so what was found is joined with what was found before without them, and once
        // more under them only where one that was begun earlier was taken meanwhile.
        let known = lock(&self.0.held).as_ref().map(|held| held.since.clone());
        let known = known.unwrap_or_default();
        let joined = known.and(&found).0;
        let mut making = lock(&self.0.making);
        making.runs -= 1;
        if making.begun == number {
            making.reads = None;
        }
        if making.taken < number {
            making.taken = number;
            let mut held = lock(&self.0.held);
            let before = held.take().map(|held| (held.last, held.since));
            let (last, since) = before.unwrap_or_default();
            let (last, since) = match &values {
                Ok(made) if rested => (Some(made.clone()), Vaults::default()),
                _ if since.are(&known) => (last, joined),
                _ => (last, since.and(&found).0),
            };
            *held = Some(Held {
                mark,
                // One is begun beside this one only where a look saw the vault by another mark.
                passed: making.begun != number,
                at,
                values: rested.then_some(values),
                last,
                since,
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

    /// The same for a text of a project, or of none. What the file of the home adds holds in each of them.
    pub fn known_in(&self, _: Option<ProjectId>) -> Known {
        let (unread, patterns) = {
            let added = lock(&self.0.added);
            (added.of.unread, Arc::clone(&added.patterns))
        };
        let unread = unread.map(does_not_read);
        let of = |known: OfVault, since: Vaults| self.0.joined(known, since, patterns);
        let behind = self.behind();
        let held = lock(&self.0.held);
        let why = match held.as_ref().and_then(|held| held.values.as_ref()) {
            Some(Err(why)) => why.clone(),
            Some(Ok(values)) => match behind.or(unread) {
                None => return Known::Now(of(values.clone(), Vaults::default())),
                Some(why) => why,
            },
            None => behind.unwrap_or_else(|| Closed(READING.to_owned())),
        };
        // Where no matcher was made yet, the patterns are left.
        let last = held.as_ref().and_then(|held| held.last.clone());
        let last = last.unwrap_or_else(|| self.0.empty.clone());
        let since = held.as_ref().map(|held| held.since.clone());
        Known::Before {
            values: Some(of(last, since.unwrap_or_default())),
            why,
        }
    }

    /// Takes what the file `sanitizer.toml` adds, as [`in_force`](hive_registry::kinds::sanitizer::in_force) reads
    /// it from the snapshot of the registry. Whoever holds the snapshot gives it at the start and after each change.
    ///
    /// **What the file allows is looked for until the person said yes to it.** A process of a session runs as the same
    /// user as the person and can write an entry. So a door of Hive lets a text pass by the entries alone to which the
    /// person said yes in the inbox ([`Self::said_to`], [`consent`]), and `hive sanitize` by each
    /// ([`Self::adds_and_allows`]). It says whether anything is another than before.
    ///
    /// **A yes ends with its entry.** Where a file that reads has an entry no more, its yes is spent, and the same entry
    /// needs another one where it comes back ([`Self::unwritten`]).
    pub fn adds(&self, file: InForce) -> bool {
        let mut yeses = lock(&self.0.yeses);
        yeses.spends(&file, self.0.clock.now());
        self.holds_by(file, &yeses)
    }

    /// Takes in what the log has: the yeses that the person gave, and the ends of those that are spent. An entry that left
    /// the file while no daemon ran is found here, or as soon as the file is given.
    ///
    /// An event of the log names a yes by its id. So none of these opens anything until its item was found and the person
    /// said yes to its words ([`Self::said_to`]).
    pub fn log_names(
        &self,
        said: impl IntoIterator<Item = Yes>,
        spent: impl IntoIterator<Item = End>,
    ) {
        self.log_gives(said, spent, |held, those| held.logged.extend(those));
    }

    /// The same, where each of `said` holds by its id.
    pub fn log_has(
        &self,
        said: impl IntoIterator<Item = Yes>,
        spent: impl IntoIterator<Item = End>,
    ) {
        self.log_gives(said, spent, |held, those| held.by_id.extend(those));
    }

    /// Hands to `takes` those of `said` that are not spent.
    fn log_gives(
        &self,
        said: impl IntoIterator<Item = Yes>,
        spent: impl IntoIterator<Item = End>,
        takes: impl FnOnce(&mut Yeses, Vec<Yes>),
    ) {
        let mut held = lock(&self.0.yeses);
        held.spent.extend(spent);
        let said: Vec<Yes> = (said.into_iter().filter(|yes| !held.spent.has(*yes))).collect();
        takes(&mut held, said);
        let file = lock(&self.0.added).of.clone();
        // A file that came before the log was looked at without knowing what is spent. So no entry of it is one that came
        // into the file since, but each stands there from the start.
        if held.stand.take().is_some() {
            held.spends(&file, self.0.clock.now());
        }
        self.holds_by(file, &held);
    }

    /// Reads the key of the home again, by which the texts pass that the person said yes to. Without it none passes any
    /// more, and with it they do. It says whether anything is another than before.
    pub fn reads_the_key(&self) -> bool {
        let yeses = lock(&self.0.yeses);
        let file = lock(&self.0.added).of.clone();
        self.holds_by(file, &yeses)
    }

    /// The yeses that were spent and of which the log may not say so yet. Whoever wrote one says it with
    /// [`Self::is_written`].
    pub fn unwritten(&self) -> Vec<Yes> {
        lock(&self.0.yeses).unwritten.iter().copied().collect()
    }

    /// The log says that `yes` is spent.
    pub fn is_written(&self, yes: Yes) {
        lock(&self.0.yeses).unwritten.remove(&yes);
    }

    /// Takes in what the person said yes to, as the inbox has it: each entry about which an item asked in its words. A text
    /// passes at the doors by the entry from then on, and a session reads its file, where `sanitizer.toml` has the entry
    /// as it was then. It says whether anything is another than before.
    ///
    /// Each comes with the time at which it was given. One that is older than the entry in the file is spent at once.
    pub fn said_to<'a>(&self, given: impl IntoIterator<Item = (&'a Asking, Timestamp)>) -> bool {
        let mut held = lock(&self.0.yeses);
        for (asking, at) in given {
            let to = asking.to();
            if !held.spent.has(to.yes) && !held.was_away(to, at) {
                held.logged.remove(&to.yes);
                held.said.insert(to);
            }
        }
        self.goes_by(held)
    }

    /// The same, where each yes holds by its id.
    pub fn person_said(&self, yeses: impl IntoIterator<Item = (Yes, Timestamp)>) -> bool {
        let mut held = lock(&self.0.yeses);
        for (yes, at) in yeses {
            let to = held.stand.iter().flatten().find(|to| to.yes == yes);
            let was_away = to.copied().is_some_and(|to| held.was_away(to, at));
            if !held.spent.has(yes) && !was_away {
                held.by_id.insert(yes);
            }
        }
        self.goes_by(held)
    }

    /// Has the doors go by `held` from now on.
    fn goes_by(&self, mut held: MutexGuard<'_, Yeses>) -> bool {
        let file = lock(&self.0.added).of.clone();
        if held.stand.is_some() {
            held.spends(&file, self.0.clock.now());
        }
        self.holds_by(file, &held)
    }

    /// The entries of the file that let nothing pass at the doors yet, since the person did not say yes to them.
    pub fn waits(&self) -> Vec<Entry> {
        let yeses = lock(&self.0.yeses);
        let added = lock(&self.0.added);
        let entries = Entry::all(&added.of.adds);
        entries.filter(|one| !yeses.holds(one)).collect()
    }

    /// Takes `file` in for the doors, which go by those of its entries that are among `yeses`.
    fn holds_by(&self, file: InForce, yeses: &Yeses) -> bool {
        let entries = Entry::all(&file.adds);
        let those: Vec<Entry> = entries.filter(|one| yeses.holds(one)).collect();
        let key = (!those.is_empty()).then(|| self.key());
        let entries = Entries::Those(those);
        self.holds(file, Lifts { entries, key })
    }

    /// The key of the home as it is now, or why there is none.
    fn key(&self) -> Result<AllowKey, String> {
        match self.0.guarded.allow_key() {
            Ok(Some(key)) => Ok(key),
            Ok(None) => Err("it is not there".to_owned()),
            Err(why) => Err(why.to_string()),
        }
    }

    /// What the person is asked about each entry that waits ([`Self::waits`]), by the key of the home as it is now.
    /// Without the key no entry has a code, so nobody is asked about any, and the error says why.
    pub fn asks(&self) -> Result<Vec<Asking>, String> {
        let entries = self.waits();
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let key = self.key().map_err(|why| {
            format!(
                "nobody is asked about it now and no yes opens it, since `{}` in the home of Hive cannot be read: {why}",
                allowed::KEY
            )
        })?;
        let yeses = lock(&self.0.yeses);
        let asks = entries.into_iter();
        Ok(asks
            .map(|entry| Asking::of(entry, &key, &yeses.spent))
            .collect())
    }

    /// The same for `hive sanitize` and `hive doctor`, in which what the person allowed passes by the key of the home. The key
    /// is read each time, so that nothing passes any more by one that is gone. A session is given an allowed file by it too.
    pub fn adds_and_allows(&self, file: InForce) {
        let allows = !file.adds.allowed.is_empty() || !file.adds.files.is_empty();
        let key = allows.then(|| self.key());
        let entries = Entries::Each;
        self.holds(file, Lifts { entries, key });
    }

    fn holds(&self, file: InForce, lifts: Lifts) -> bool {
        let is_held = {
            let mut added = lock(&self.0.added);
            let is_held = added.of == file && added.lifts == lifts;
            if is_held {
                // It counts as given from now on, also where the first file that is given adds nothing.
                added.changes = added.changes.max(1);
            }
            is_held
        };
        if !is_held {
            // It is made before the lock is taken, since whoever searches a text takes it.
            let now = Adds::of(file, lifts, &self.0.homes);
            let mut added = lock(&self.0.added);
            let changes = added.changes + 1;
            *added = Adds { changes, ..now };
        }
        !is_held
    }

    /// The places of `text` that pass by an entry of the file, each with the entries by which it does: whoever wrote
    /// one, the person reads that it was used. What is found there all the same, since something else reaches over it,
    /// is a place too.
    pub fn passed(&self, text: &[u8]) -> Vec<(Range<usize>, Vec<AllowedText>)> {
        /// Before the number of an entry in the name under which it is found.
        const ENTRY: &str = "entry-";
        let (patterns, force, allowed) = {
            let added = lock(&self.0.added);
            let Some(allowed) = added.lifts.of(&added.of) else {
                return Vec::new();
            };
            (Arc::clone(&added.patterns), added.of.clone(), allowed)
        };
        let names = move |pattern: &PatternName, text: &[u8]| {
            let entry = allowed.entry(pattern, text)?;
            let pattern = format!("{ENTRY}{entry}").parse().ok()?;
            let project = None;
            Some(SecretRef::Pattern { pattern, project })
        };
        let Masked::Rewritten(found) = mask(text, &patterns.those_of(&names)) else {
            return Vec::new();
        };
        let entry = |secret: &SecretRef| {
            let SecretRef::Pattern { pattern, .. } = secret else {
                return None;
            };
            let nth: usize = pattern.as_str().strip_prefix(ENTRY)?.parse().ok()?;
            force.adds.allowed.get(nth).cloned()
        };
        let places = found.places().iter();
        let places = places.map(|place| {
            let entries = place.secrets.iter().filter_map(entry).collect();
            (place.was.clone(), entries)
        });
        places.collect()
    }

    /// What the log of the daemon says of the file: that it does not read, at which lines an entry does not hold, and
    /// that nothing passes for want of the key. What waits for a yes it says once the inbox was asked, which knows what
    /// the person said before.
    pub fn log_lines(&self) -> Vec<String> {
        let unread = self.unread().map(|line| does_not_read(line).0);
        let out = left_out(&lock(&self.0.added).of);
        let of = unread.into_iter().chain(out);
        of.chain(self.lifts_nothing()).collect()
    }

    /// Why nothing passes of what the person allowed, where the file allows anything and its key does not read.
    pub fn lifts_nothing(&self) -> Option<String> {
        let added = lock(&self.0.added);
        let Some(Err(why)) = &added.lifts.key else {
            return None;
        };
        Some(format!(
            "what is allowed in `{FILE}` is looked for all the same, and no session is given a file for it, since `{}` \
             in the home of Hive, the key by which Hive knows what the person allowed, cannot be read: {why}",
            allowed::KEY
        ))
    }

    /// Whether the vault keeps a value that is too short for the matcher, so that nobody finds it in a text.
    pub fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        self.0.guarded.keeps_a_short_one()
    }

    /// The line at which the file `sanitizer.toml` does not read, or `None` where it does and where none stands.
    pub fn unread(&self) -> Option<u32> {
        lock(&self.0.added).of.unread
    }

    /// What no call of a project may read and run: what ships with Hive, and what the file of the home adds.
    pub fn denied_in(&self, _: Option<ProjectId>) -> Arc<Denied> {
        Arc::clone(&lock(&self.0.added).denied)
    }

    /// What a call of a session shows, as the rule on files goes by it: that of a session of `project` that was started in
    /// the place `runs`, each `None` where nobody can say it.
    ///
    /// The tools of the harness that read are given a file that the person allowed in that project, where it stands
    /// ([`stands`]). The disk is asked last, once a call names such a file, so that as little time as can be lies between
    /// the look and the read. A call that is refused by the rule of such a file asks it as well, since the refusal names
    /// the way to the file only where that works.
    pub fn judges(
        &self,
        (project, runs): (Option<ProjectId>, Option<&Runs>),
        subject: &Subject,
    ) -> Judged {
        let files: Vec<AllowedPath> = {
            let added = lock(&self.0.added);
            let of_it = added
                .files
                .iter()
                .filter(|file| Some(file.project) == project);
            of_it.map(|file| file.path.clone()).collect()
        };
        let stands = |file: &AllowedPath| runs.is_some_and(|runs| self.0.stands.says(file, runs));
        let lifted = Lifted {
            files: &files,
            stands: &stands,
        };
        self.denied_in(project).judges_beside(subject, lifted)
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
    /// is closed for another reason, or that it opened again, and that a file with a value of Hive itself does not
    /// read, each once however many jobs ask. A vault that is being read is no news, unless that takes longer than one
    /// waits.
    pub fn news(&self, known: &Known) -> Option<String> {
        if let Some(line) = self.0.own.line() {
            return Some(line);
        }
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

    /// The same for the words of Hive itself.
    pub fn own_words(&self) -> OwnWords {
        OwnWords(self.clone())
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
    /// yet of a vault at rest, one of them changed, or a closed one waited long enough.
    fn stale(&self) -> Option<Mark> {
        let mark = self.guarded.mark();
        let now = self.clock.now();
        let fresh = lock(&self.held).as_ref().is_some_and(|held| {
            let made = held.values.as_ref();
            let made = made.filter(|_| held.mark == mark && !held.passed);
            made.is_some_and(|made| made.is_ok() || !waited(held.at, now))
        });
        (!fresh).then_some(mark)
    }

    /// The values `known` and `since` with the patterns. They are the same ones for as long as the vault and the files
    /// are, so that whoever looks twice sees that nothing changed and searches nothing again.
    fn joined(&self, known: OfVault, since: Vaults, patterns: Arc<Patterns>) -> Arc<Values> {
        let mut joined = lock(&self.joined);
        let own = OfHive(self.own.matcher());
        let known = WithOwn {
            vault: known,
            since,
            own,
        };
        let is_same = |last: &&Arc<Values>| {
            Arc::ptr_eq(&last.known.vault.0, &known.vault.0)
                && last.known.since.are(&known.since)
                && Arc::ptr_eq(&last.known.own.0, &known.own.0)
                && Arc::ptr_eq(&last.patterns, &patterns)
        };
        if let Some(last) = joined.as_ref().filter(is_same) {
            return Arc::clone(last);
        }
        let values = Arc::new(Values { known, patterns });
        *joined = Some(Arc::clone(&values));
        values
    }
}

/// What the file `sanitizer.toml` of `home` adds, as `files` hold it now.
pub fn file_of(home: &Path, files: &dyn Files) -> InForce {
    let kinds = Kinds::new().with(SanitizerKind);
    in_force(&load(&kinds, &[Root::Home(home.to_owned())], files))
}

/// At which lines of the file an entry stands that does not hold, so that nobody looks for it, or `None` where each
/// holds. The words hold nothing of an entry, since one can hold a secret.
pub fn left_out(file: &InForce) -> Option<String> {
    let problems = &file.adds.problems;
    (!problems.is_empty()).then(|| {
        let lines = at_lines(problems.iter().map(|problem| problem.line));
        format!("what does not hold in `{FILE}` is not looked for, {lines}: `hive check` says why")
    })
}

/// That Hive holds what these entries allow, with their lines, or `None` where there is none: the person did not say
/// yes to them ([`consent`]). The log of the daemon says it, `hive sanitize` and the doctor.
pub fn without_a_yes<T: Into<Entry>>(entries: impl Iterator<Item = T>) -> Option<String> {
    let (files, texts): (Vec<Entry>, Vec<Entry>) =
        entries.map(Into::into).partition(Entry::is_of_a_file);
    let lines = |of: &[Entry]| {
        let lines = of.iter().map(Entry::line);
        (!of.is_empty()).then(|| at_lines(lines))
    };
    let texts = lines(&texts).map(|lines| {
        format!(
            "what `{FILE}` allows {lines} has no yes of the person in the inbox, so Hive holds it like any other secret, \
             in its sessions and in what it stores"
        )
    });
    let files = lines(&files).map(|lines| {
        format!(
            "the file that `{FILE}` allows {lines} has no yes of the person in the inbox, so no session is given it"
        )
    });
    let said: Vec<String> = texts.into_iter().chain(files).collect();
    (!said.is_empty()).then(|| said.join("; "))
}

/// The words for these lines of the file, eight at the most.
pub fn at_lines(lines: impl Iterator<Item = u32>) -> String {
    const NAMED: usize = 8;
    let mut lines: Vec<String> = lines.map(|line| line.to_string()).collect();
    lines.dedup();
    let many = if lines.len() == 1 { "" } else { "s" };
    let more = if lines.len() > NAMED {
        " and others"
    } else {
        ""
    };
    lines.truncate(NAMED);
    format!("at line{many} {}{more}", lines.join(", "))
}

/// Why the sanitizer is closed where the file of the home does not read at this line.
fn does_not_read(line: u32) -> Closed {
    Closed(format!(
        "the file `{FILE}` in the home of Hive does not read, at line {line}, so nobody knows what it adds: `hive check` says what is wrong there"
    ))
}

/// What a lock holds, also after a thread that held it panicked: what it holds is written whole.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether [`AGAIN_MS`] passed from `at` to `now`. A clock that was set back counts as passed.
fn waited(at: Timestamp, now: Timestamp) -> bool {
    !(0..AGAIN_MS).contains(&(now.unix_millis() - at.unix_millis()))
}

/// The sanitizer for the words of Hive itself: the values of the vault and the patterns that ship with Hive, and nothing
/// that `sanitizer.toml` adds. Whoever writes the file could else have a pattern of it change what Hive asks the person.
/// What came from outside is searched by the whole sanitizer before it stands among these words.
#[derive(Clone)]
pub struct OwnWords(HomeSanitizer);

impl Sanitizer for OwnWords {
    fn check(&self, _door: secret::Door, body: &[u8]) -> Checked {
        let values = self.0.values().map(|values| Values {
            known: values.known.clone(),
            patterns: Arc::new(Patterns::new([])),
        });
        match values.map(|values| mask(body, &values)) {
            Ok(Masked::Clean) => Checked::Clean,
            Ok(Masked::Rewritten(rewritten)) => Checked::Rewritten(rewritten.into_text()),
            Ok(Masked::Held(_)) => Checked::Held,
            Err(Closed(_)) => Checked::Unchecked,
        }
    }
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
