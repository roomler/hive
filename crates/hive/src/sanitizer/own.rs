//! The values of Hive itself, which stand in the clear in files of its home: the token and the proof key of the
//! daemon (`api.json`), the key of the hooks and the one before it (`hook-key.json`), and what reaches the keeper of
//! each session (`sessions/<session>/keeper.json`).
//!
//! A text that holds one is masked as one that holds a value of the vault. So it does not matter how a call came to it:
//! by a search through the home, by a copy that is read later or by a script. Each is named by a handle that no vault
//! has to hold, `vault:hive/api-token`.
//!
//! **It never closes the sanitizer.** A file that is not there, or that does not read, leaves the values that were
//! known, and the log of the daemon says once that it does not read. Nothing is refused and nothing is held for it.
//!
//! **A value stays known until the process ends**, also where its file is gone or holds another one, since a transcript
//! or a log may still hold it.
//!
//! **No value is kept.** The matcher holds keyed fingerprints, as that of the vault does, under a key that each process
//! draws for itself and that nothing writes down. What is read of a file is wiped.
//!
//! **The keeper of a session is not handed them.** What it writes of the harness is masked by the values of the vault.
//!
//! **What a look costs** does not grow with the sessions. [`Own::looks`] is asked where the vault is, before a text is
//! taken in, by a thread that holds no lock of the daemon. It asks the system about the two files, about the folder of
//! the sessions, about at most [`YOUNG_MOST`] folders whose keeper may still come, and about [`IN_TURN`] of the others.
//! So a keeper that starts in the folder of an older session is known once its turn came. The folder of the sessions is
//! read where it changed, and until [`SETTLED_MS`] behind the change. The first look asks about every session.
//!
//! **What a text costs.** The matcher takes some 30 ns for each byte, which a result of 100 KB would feel. Each form of a
//! drawn value holds a row of [`SHORTEST`] or more letters, digits, `-` and `_`, and few texts have one. So the matcher
//! is asked about these rows alone ([`OfHive`]).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::time::UNIX_EPOCH;

use hive_api::contract::door::API_FILE;
use hive_core::handle::{Handle, SecretRef};
use hive_core::time::Timestamp;
use hive_rules::sanitizer::{Finder, Hit};
use hive_vault::matcher::{Known, MatchKey, Matcher, Print};
use serde::Deserialize;
use zeroize::Zeroizing;

use super::{Seen, lock, seen};
use crate::daemon::home::read_own;
use crate::daemon::hook_key;
use crate::daemon::launched::{keeper, part};

/// The most bytes of one of the files.
const FILE_MOST: usize = 64 * 1024;

/// The fewest characters of a value that is looked for: Hive draws each with so many. Each form in which the matcher
/// finds one has no fewer, and holds letters, digits, `-` and `_` alone. No sign of a drawn value gives a `+` or a `/`
/// in base64, wherever it stands in its group.
const SHORTEST: usize = 43;

/// How many bytes beside such a row the matcher is given: it takes up to 3 with a value in base64.
const BESIDE: usize = 8;

/// The fewest different characters in one, so that no word and no row of one sign is taken for a value.
const DIFFERENT: usize = 10;

/// How many folders of sessions without a keeper one look asks about, of those that came since the first. Half of them
/// are the newest, and the rest have their turns.
const YOUNG_MOST: usize = 8;

/// How long, in milliseconds, such a folder counts among them. After that its turn comes with the others.
const YOUNG_MS: i64 = 10 * 60 * 1_000;

/// How many of the other folders one look asks about, each in its turn.
const IN_TURN: usize = 2;

/// How old, in milliseconds, the last change of the folder of the sessions has to be for its listing to be kept. The
/// clock of a file system goes in steps, of up to some 16 ms, so a folder that is made right behind the listing may
/// leave the time as it was.
const SETTLED_MS: u128 = 100;

/// The values of Hive itself in one home.
pub struct Own {
    /// The home, or `None` for a sanitizer of no home, which knows no such value.
    home: Option<PathBuf>,
    /// Whether the first look ended. Until then each waits for it.
    first: AtomicBool,
    held: Mutex<Held>,
    /// What finds the values that are known. It is held only to be read or replaced, and taken after `held`.
    matcher: Mutex<Arc<Matcher>>,
    /// What the log of the daemon is still to say.
    lines: Mutex<VecDeque<String>>,
}

/// What the looks before found.
#[derive(Default)]
struct Held {
    /// The key of the fingerprints, once it is drawn.
    key: Option<Zeroizing<[u8; 32]>>,
    prints: BTreeMap<Handle, Vec<Print>>,
    /// Each file as it was read last, by its path in the home.
    files: BTreeMap<PathBuf, Seen>,
    /// The folder of the sessions as it was listed last, or `None` where it never was.
    folder: Option<Seen>,
    /// The folders of the sessions that came since the first look and have no keeper yet, with the time of the look that
    /// found each. The one that is asked about next is first.
    young: VecDeque<(OsString, Timestamp)>,
    /// The others, the one whose turn it is first.
    others: VecDeque<OsString>,
    /// The files of which the log said that they do not read, and the folder of the sessions if it does not list.
    said: BTreeSet<PathBuf>,
}

/// The fields of the three files that hold a value. The rest of a file is not read.
#[derive(Deserialize)]
struct Fields<'f> {
    #[serde(borrow, default)]
    token: Option<Cow<'f, str>>,
    #[serde(borrow, default)]
    proof: Option<Cow<'f, str>>,
    #[serde(borrow, default)]
    key: Option<Cow<'f, str>>,
    #[serde(borrow, default)]
    previous: Option<Cow<'f, str>>,
}

impl Own {
    /// The values of `home`, or none without one. Nothing is read before the first look.
    pub fn of(home: Option<&Path>) -> Self {
        Self {
            home: home.map(Path::to_owned),
            first: AtomicBool::new(false),
            held: Mutex::default(),
            matcher: Mutex::new(Arc::new(Matcher::empty())),
            lines: Mutex::default(),
        }
    }

    /// What finds the values that are known now.
    pub fn matcher(&self) -> Arc<Matcher> {
        Arc::clone(&lock(&self.matcher))
    }

    /// The next line that the log of the daemon is to say, once.
    pub(super) fn line(&self) -> Option<String> {
        lock(&self.lines).pop_front()
    }

    /// Looks whether the home holds a value that is not known yet. Where another looks already, its look is enough, but
    /// for the first one, for which everybody waits.
    pub fn looks(&self, now: Timestamp) {
        let Some(home) = &self.home else {
            return;
        };
        let mut held = if self.first.load(Ordering::Acquire) {
            match self.held.try_lock() {
                Ok(held) => held,
                Err(TryLockError::Poisoned(held)) => held.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            }
        } else {
            self.held.lock().unwrap_or_else(PoisonError::into_inner)
        };
        let mut found = Vec::new();
        for file in [API_FILE, hook_key::FILE] {
            self.reads(home, Path::new(file), &mut held, &mut found);
        }
        self.lists(home, &mut held, now);
        self.reads_keepers(home, &mut held, now, &mut found);
        if held.takes(found) {
            *lock(&self.matcher) = Arc::new(held.matcher());
        }
        self.first.store(true, Ordering::Release);
    }

    /// Reads `file` of the home where it is another than the one read last, and puts its values to `found`. It says
    /// whether the file is there.
    fn reads(&self, home: &Path, file: &Path, held: &mut Held, found: &mut Vec<Value>) -> bool {
        let path = home.join(file);
        // Before it is read: a change in between is seen by the next look.
        let now = seen(&path);
        if held.files.get(file).unwrap_or(&None) == &now {
            return now.is_some();
        }
        match values_of(&path, file) {
            Ok(values) => {
                found.extend(values);
                held.files.insert(file.to_owned(), now);
            }
            // A stray file among the folders of the sessions holds no keeper.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                held.files.remove(file);
                return false;
            }
            // It is read again at the next look, since it may be held by another for a moment.
            Err(error) => {
                if held.said.insert(file.to_owned()) {
                    lock(&self.lines).push_back(format!(
                        "{} does not read, so a key of Hive itself that stands in it is not looked for in texts: {error}. \
                         Nothing is held or refused for that",
                        path.display()
                    ));
                }
            }
        }
        true
    }

    /// Lists the folders of the sessions where their folder changed, or did so a moment ago.
    fn lists(&self, home: &Path, held: &mut Held, now: Timestamp) {
        let folder = home.join(part::SESSIONS);
        let stands = Some(seen(&folder));
        if held.folder == stands {
            return;
        }
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound
                    && held.said.insert(part::SESSIONS.into())
                {
                    lock(&self.lines).push_back(format!(
                        "{} does not list, so the keys of the keepers of its sessions are not looked for in texts: \
                         {error}. Nothing is held or refused for that",
                        folder.display()
                    ));
                }
                return;
            }
        };
        let is_first = !self.first.load(Ordering::Acquire);
        let names: BTreeSet<OsString> =
            (entries.filter_map(|entry| Some(entry.ok()?.file_name()))).collect();
        held.young.retain(|(name, _)| names.contains(name));
        held.others.retain(|name| names.contains(name));
        held.files.retain(|file, _| {
            let session = file.parent().and_then(Path::file_name);
            session.is_none_or(|name| names.contains(name))
        });
        let known: BTreeSet<OsString> = (held.young.iter().map(|(name, _)| name))
            .chain(&held.others)
            .cloned()
            .collect();
        for name in names.difference(&known) {
            if is_first {
                held.others.push_back(name.clone());
            } else {
                held.young.push_front((name.clone(), now));
            }
        }
        held.folder = stands.filter(|folder| is_settled(folder, now));
    }

    /// Reads what reaches the keepers of the sessions whose turn it is.
    fn reads_keepers(&self, home: &Path, held: &mut Held, now: Timestamp, found: &mut Vec<Value>) {
        let file = |name: &OsString| {
            let folder = Path::new(part::SESSIONS).join(name);
            folder.join(keeper::REACH)
        };
        let mut newest = Vec::new();
        for turn in 0..held.young.len().min(YOUNG_MOST) {
            let Some((name, since)) = held.young.pop_front() else {
                break;
            };
            let waited = now.unix_millis().saturating_sub(since.unix_millis());
            if self.reads(home, &file(&name), held, found) || waited > YOUNG_MS {
                held.others.push_back(name);
            } else if turn < YOUNG_MOST / 2 {
                newest.push((name, since));
            } else {
                held.young.push_back((name, since));
            }
        }
        for one in newest.into_iter().rev() {
            held.young.push_front(one);
        }
        let is_first = !self.first.load(Ordering::Acquire);
        let turns = if is_first { usize::MAX } else { IN_TURN };
        for _ in 0..held.others.len().min(turns) {
            let Some(name) = held.others.pop_front() else {
                break;
            };
            self.reads(home, &file(&name), held, found);
            held.others.push_back(name);
        }
    }
}

/// Whether the last change of `folder` is so long ago at `now` that one more gives it another time.
fn is_settled(folder: &Seen, now: Timestamp) -> bool {
    let changed = (folder.as_ref())
        .and_then(|(_, changed, _)| changed.as_ref()?.duration_since(UNIX_EPOCH).ok());
    let now = u128::try_from(now.unix_millis()).unwrap_or(0);
    changed.is_some_and(|changed| changed.as_millis() + SETTLED_MS <= now)
}

/// What finds the values of Hive itself in a text.
#[derive(Clone, Debug)]
pub struct OfHive(pub Arc<Matcher>);

impl Finder for OfHive {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        if self.0.longest() == 0 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let mut rows = rows(text).peekable();
        while let Some(mut row) = rows.next() {
            // Values that stand so near to each other are one place for the matcher.
            while let Some(next) = rows.next_if(|next| next.start <= row.end + 2 * BESIDE) {
                row.end = next.end;
            }
            let from = row.start.saturating_sub(BESIDE);
            let to = text.len().min(row.end + BESIDE);
            hits.extend(self.0.find(&text[from..to]).into_iter().map(|span| Hit {
                start: from + span.start,
                end: from + span.end,
                secret: SecretRef::Handle {
                    handle: span.handle,
                },
            }));
        }
        hits
    }

    fn longest(&self) -> usize {
        self.0.longest()
    }
}

/// The rows of at least [`SHORTEST`] bytes in `text` that a drawn value in any form can hold, each to its ends. Of a
/// text without one it reads a byte in every [`SHORTEST`].
fn rows(text: &[u8]) -> impl Iterator<Item = Range<usize>> + '_ {
    let is_of_one = |byte: &u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    // Nothing before this place belongs to a row that is still to come.
    let mut begin = 0;
    std::iter::from_fn(move || {
        loop {
            let last = begin + SHORTEST;
            let first = text.get(begin..last)?;
            // The row can begin behind the last byte that belongs to none.
            if let Some(at) = first.iter().rposition(|byte| !is_of_one(byte)) {
                begin += at + 1;
                continue;
            }
            let more = text[last..].iter().position(|byte| !is_of_one(byte));
            let row = begin..more.map_or(text.len(), |more| last + more);
            begin = row.end;
            return Some(row);
        }
    })
}

/// A value with the name after `vault:hive/` by which it is said.
type Value = (&'static str, Zeroizing<String>);

/// The values in the file `file` of the home, which stands at `path`.
fn values_of(path: &Path, file: &Path) -> io::Result<Vec<Value>> {
    let bytes = Zeroizing::new(read_own(path, FILE_MOST)?);
    // The error of the reader may show a part of what it read.
    let fields: Fields<'_> = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::other("it holds no fields of JSON"))?;
    let (token, proof) = if file == Path::new(API_FILE) {
        ("api-token", "api-proof")
    } else {
        ("keeper-token", "keeper-proof")
    };
    let all = [
        (token, fields.token),
        (proof, fields.proof),
        ("hook-key", fields.key),
        ("hook-key", fields.previous),
    ];
    let all = all.into_iter().filter_map(|(name, value)| {
        let value = Zeroizing::new(value?.into_owned());
        is_drawn(&value).then_some((name, value))
    });
    Ok(all.collect())
}

/// Whether `value` reads as one that was drawn, and as no word and no number: such a one stands in many a text.
fn is_drawn(value: &str) -> bool {
    let different: BTreeSet<char> = value.chars().collect();
    let is_sign = |c: char| c == '-' || c == '_';
    let is_small = |c: char| c.is_ascii_lowercase() || is_sign(c);
    let is_number = |c: char| c.is_ascii_digit() || is_sign(c);
    value.len() >= SHORTEST
        && different.len() >= DIFFERENT
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || is_sign(c))
        && !value.chars().all(is_small)
        && !value.chars().all(is_number)
}

impl Held {
    /// Takes the values that are not known yet, and says whether there was one.
    fn takes(&mut self, found: Vec<Value>) -> bool {
        if found.is_empty() {
            return false;
        }
        let Some(key) = self.key() else {
            // Without randomness of the system no fingerprint is taken. The files are read again.
            self.files.clear();
            return false;
        };
        let mut is_new = false;
        for (name, value) in found {
            let handle = Handle::try_from(format!("vault:hive/{name}"));
            let Ok(handle) = handle else {
                continue;
            };
            let Ok(prints) = Known::prints_of(&key, &handle, value.as_bytes()) else {
                continue;
            };
            let known = self.prints.entry(handle).or_default();
            if prints.first().is_some_and(|print| !known.contains(print)) {
                known.extend(prints);
                is_new = true;
            }
        }
        is_new
    }

    /// The key of the fingerprints, drawn where none is held.
    fn key(&mut self) -> Option<MatchKey> {
        if self.key.is_none() {
            let mut drawn = Zeroizing::new([0; 32]);
            getrandom::fill(&mut *drawn).ok()?;
            self.key = Some(drawn);
        }
        self.key.as_ref().map(|key| MatchKey::from_bytes(**key))
    }

    fn matcher(&mut self) -> Matcher {
        let Some(key) = self.key() else {
            return Matcher::empty();
        };
        let mut known = Known::under(key.id());
        for (handle, prints) in &self.prints {
            known.put(handle, prints.clone());
        }
        Matcher::of(key, known)
    }
}

#[cfg(test)]
mod tests;
