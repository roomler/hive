//! The folders of this node as they came, where the log holds the handle of a secret in the place of its value
//! ([`Came`]).
//!
//! An event never holds a value that the vault guards, and neither does the name of a folder in it
//! (`crate::daemon::through`). So the log says of a folder whose name holds one how it is shown, and not where it
//! is: on the disk no such folder stands. Whoever asks the disk, or looks for the checkout of a place, on the word
//! of the log asks here first. Asked by the log alone, a place whose files say a cap would look like one that has
//! no files, and nothing would hold the work there.
//!
//! **What is known** is what came to this daemon since it started: the folder that a hook named, and what the disk
//! said of it as its place was recorded. It is kept in memory and is never written, and what prints it names no
//! folder. Of each such text the part up to its last value is kept, as the log holds it and as it came, since what
//! comes behind is the same in both. So one hook tells each folder below that one.
//!
//! **Both are spelled as the tree spells the folder of a place** (`hive_core::place::Spelling`), and so is each folder
//! that is asked for. On Windows that turns the `/` of a handle too, so the place of a session has another text there
//! than the event that names it. The tree has one text for a folder below a value and for a value whose handle goes on
//! with the names of that folder, and so has this.
//!
//! **Where a folder leads.** The log holds the folder to which the one of a session leads, so a hook that names it by a
//! link, or by a short name of Windows, names another text. The folders that hooks named with a value are kept for
//! that ([`Came::names`]), and where a place is not known the disk is asked where they lead, each once
//! ([`Came::to_ask`]). A folder that a file named is not among them: it may be asked for beside that file alone.
//!
//! **What nobody knows** is a folder whose value came to no door of this daemon, as after a restart, and one whose
//! part stands for two, as where a value was changed in the vault. A place there is not known to have no files:
//! whoever asks says so. The same goes for what a pattern found, whose words say of no two texts which is which.
//! A folder whose own name reads like a handle is taken for one, since a session can make such a folder, and could
//! have its place looked for there.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::handle::SecretRef;
use hive_core::place::{Folder, Spelling, System};
use hive_rules::sanitizer::event::WORD;
use hive_rules::sanitizer::{self, Finder, Masked};
use hive_store::projections::tree::places::Place;

/// What every handle begins with.
const HANDLE: &str = "vault:";

/// What the words begin with that stand for a value and are no handle.
const WORDS: &str = "[masked";

/// How many folders are kept that came for one text of the log. Two are enough to know that it stands for none.
const MOST: usize = 2;

/// How many texts of the log are kept. One more is known for no folder.
const MOST_TEXTS: usize = 8_192;

/// How many folders are kept that hooks named, with those of which the disk was asked. One more is not asked for.
const MOST_NAMED: usize = 8_192;

/// The folders as they came (the module doc).
pub struct Came {
    /// The system by whose rules a folder is spelled: that of this node.
    system: System,
    known: Mutex<BTreeMap<String, BTreeSet<String>>>,
    named: Mutex<Named>,
}

/// The folders with a value that hooks named, as they came.
#[derive(Default)]
struct Named {
    /// Those of which the disk was not asked yet where they lead.
    waits: BTreeSet<Folder>,
    /// Those of which it was.
    asked: BTreeSet<Folder>,
}

impl Default for Came {
    fn default() -> Self {
        Self::on(System::here())
    }
}

impl fmt::Debug for Came {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} folders that hold a value", self.known().len())
    }
}

/// Whether `text`, a folder as the log holds it, holds what stands for a value.
fn is_masked(text: &str) -> bool {
    text.contains(HANDLE) || text.contains(WORDS) || text == WORD
}

/// Whether what comes right behind a handle that stands by itself would belong to it.
fn goes_on(behind: &str) -> bool {
    let is_sign =
        |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_' | '/' | ':');
    behind.starts_with(is_sign)
}

impl Came {
    /// What a node of `system` knows before its first hook.
    fn on(system: System) -> Self {
        Self {
            system,
            known: Mutex::default(),
            named: Mutex::default(),
        }
    }

    fn known(&self) -> MutexGuard<'_, BTreeMap<String, BTreeSet<String>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn named(&self) -> MutexGuard<'_, Named> {
        self.named.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `stem`, the part of a folder up to its last value, as it stands in the spelling of the folder. A sign is put
    /// behind it for the time of the reading, since the rules drop a separator at the end of a folder alone.
    fn spelled(&self, stem: &str) -> Option<String> {
        let folder = Folder::new(format!("{stem}x")).ok()?;
        let spelling = Spelling::of(self.system, &folder);
        spelling.text().strip_suffix('x').map(str::to_owned)
    }

    /// Keeps `came`, a folder as it came, of which the log holds what `values` leaves. One that holds no value is
    /// known by its own text.
    pub fn keeps(&self, came: &Folder, values: &dyn Finder) {
        for (logged, came) in stems(came, values).into_iter().flatten() {
            let Some((logged, came)) = self.spelled(&logged).zip(self.spelled(&came)) else {
                continue;
            };
            let mut known = self.known();
            if known.len() >= MOST_TEXTS && !known.contains_key(&logged) {
                continue;
            }
            let all = known.entry(logged).or_default();
            if all.len() < MOST {
                all.insert(came);
            }
        }
    }

    /// How many folders are kept. It only grows: where it stands as it stood, a folder that nobody knew then is not
    /// known now.
    pub fn count(&self) -> usize {
        self.known().values().map(BTreeSet::len).sum()
    }

    /// Keeps `came`, a folder that a hook named and that holds a value, as [`Self::keeps`] does, and as one that may
    /// lead to the folder that the log holds.
    pub fn names(&self, came: &Folder, values: &dyn Finder) {
        self.keeps(came, values);
        let mut named = self.named();
        let count = named.waits.len() + named.asked.len();
        if count < MOST_NAMED && !named.asked.contains(came) {
            named.waits.insert(came.clone());
        }
    }

    /// The next folder that a hook named of which the disk was not asked yet where it leads. It counts as asked from
    /// then on, so one on a share that is away holds whoever asks for it, and nobody after that.
    pub fn to_ask(&self) -> Option<Folder> {
        let mut named = self.named();
        let next = named.waits.pop_first()?;
        named.asked.insert(next.clone());
        Some(next)
    }

    /// The folders that hooks named and of which the disk was not asked yet, for one that asks ahead of any call. They
    /// wait on until the disk answered ([`Self::was_asked`]), so that a call that comes meanwhile asks for itself.
    pub fn waits(&self) -> Vec<Folder> {
        self.named().waits.iter().cloned().collect()
    }

    /// The disk said where `named` leads.
    pub fn was_asked(&self, named: &Folder) {
        let mut state = self.named();
        if state.waits.remove(named) {
            state.asked.insert(named.clone());
        }
    }

    /// The folder that the log holds as `logged`, as it came, or `None` where nobody knows it.
    pub fn folder(&self, logged: &Folder) -> Option<Folder> {
        if !is_masked(logged.as_str()) {
            return Some(logged.clone());
        }
        let spelling = Spelling::of(self.system, logged);
        let text = spelling.text();
        let known = self.known();
        let mut found = BTreeSet::new();
        for (stem, came) in known.iter() {
            let Some(behind) = text.strip_prefix(stem.as_str()) else {
                continue;
            };
            if !is_masked(behind) && (stem.ends_with(']') || !goes_on(behind)) {
                found.extend(came.iter().map(|came| format!("{came}{behind}")));
            }
        }
        let one = found.pop_first().filter(|_| found.is_empty())?;
        Folder::new(one).ok()
    }

    /// The place that the log holds as `logged`, by its folders as they came, or `None` where nobody knows one of
    /// them.
    pub fn place(&self, logged: &Place) -> Option<Place> {
        let came = |of: &Option<Folder>| match of {
            Some(folder) => self.folder(folder).map(Some),
            None => Some(None),
        };
        Some(Place {
            folder: self.folder(&logged.folder)?,
            checkout: came(&logged.checkout)?,
            repository: came(&logged.repository)?,
            ..logged.clone()
        })
    }
}

/// The part of a folder up to its last value, as the log holds it, where that value stands at the end of the folder
/// and where more comes behind it (`hive_rules::sanitizer::handle_between`), with the same part as it came. `None`
/// where the folder holds no value, or where other words than a handle stand for one.
fn stems(came: &Folder, values: &dyn Finder) -> Option<[(String, String); 2]> {
    let text = serde_json::to_string(came.as_str()).ok()?;
    let Masked::Rewritten(masked) = sanitizer::mask(text.as_bytes(), values) else {
        return None;
    };
    let mut last = None;
    for place in masked.places() {
        let [SecretRef::Handle { handle }] = place.secrets.as_slice() else {
            return None;
        };
        let stands = masked.text().get(place.at.clone())?;
        let bare = handle.as_str();
        if stands != bare.as_bytes() && stands != format!("[{bare}]").as_bytes() {
            return None;
        }
        last = Some((place, bare));
    }
    let (place, handle) = last?;
    // Each is cut where no escape stands, so it reads as a string of JSON.
    let read = |text: &[u8]| -> Option<String> {
        let whole = [text, b"\"".as_slice()].concat();
        serde_json::from_slice(&whole).ok()
    };
    let before = read(masked.text().get(..place.at.start)?)?;
    let came = read(text.as_bytes().get(..place.was.end)?)?;
    Some([
        (format!("{before}{handle}"), came.clone()),
        (format!("{before}[{handle}]"), came),
    ])
}

#[cfg(test)]
mod tests {
    use std::slice;

    use hive_core::clock::{Clock as _, SimulatedClock};
    use hive_core::id::{NodeId, WorkspaceId};
    use hive_core::time::Timestamp;

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/came.rs";

    /// Finds each of these values, and what looks like a key.
    struct Vault(Vec<(&'static str, &'static str)>);

    impl Finder for Vault {
        fn find(&self, text: &[u8]) -> Vec<sanitizer::Hit> {
            let mut hits = Vec::new();
            for (name, value) in &self.0 {
                let secret = match name.strip_prefix("looks like ") {
                    Some(pattern) => SecretRef::Pattern {
                        pattern: pattern.parse().expect("the name of a pattern"),
                        project: None,
                    },
                    None => SecretRef::Handle {
                        handle: (*name).to_owned().try_into().expect("a handle"),
                    },
                };
                let at = |start: &usize| text[*start..].starts_with(value.as_bytes());
                hits.extend((0..text.len()).filter(at).map(|start| sanitizer::Hit {
                    start,
                    end: start + value.len(),
                    secret: secret.clone(),
                }));
            }
            hits
        }

        fn longest(&self) -> usize {
            self.0
                .iter()
                .map(|(_, value)| value.len())
                .max()
                .unwrap_or(0)
        }
    }

    fn folder(text: &str) -> Folder {
        Folder::new(text).expect("a folder")
    }

    /// One that asks ahead of any call takes nothing away from a call that comes meanwhile.
    #[test]
    fn a_folder_that_a_hook_named_waits_until_the_disk_was_asked() {
        let vault = Vault(vec![("vault:acme/till", "planted-value-02")]);
        let came = Came::default();
        let named = folder("/work/planted-value-02/shop");
        came.names(&named, &vault);
        assert_eq!(came.waits(), slice::from_ref(&named), "{RULES}");
        assert_eq!(
            came.waits(),
            slice::from_ref(&named),
            "it waits on: {RULES}"
        );
        came.was_asked(&named);
        came.names(&named, &vault);
        assert_eq!(came.waits(), [], "it is asked for once: {RULES}");
        assert_eq!(came.to_ask(), None, "{RULES}");
    }

    /// The systems by whose rules the tree spells a folder.
    const SYSTEMS: [System; 3] = [System::Windows, System::MacOs, System::Linux];

    /// `folder` as the tree has it in the place of a session on `system`.
    fn spelled(system: System, folder: &Folder) -> Folder {
        let spelled = Spelling::of(system, folder).folder();
        spelled.expect("it spells as a folder")
    }

    /// `came` as the log holds it.
    fn logged(came: &str, values: &Vault) -> Folder {
        let text = serde_json::to_string(came).expect("a string is JSON");
        match sanitizer::mask(text.as_bytes(), values) {
            Masked::Clean => folder(came),
            Masked::Rewritten(masked) => {
                let text: String = serde_json::from_slice(masked.text()).expect("a string");
                folder(&text)
            }
            Masked::Held(_) => panic!("{came} is held"),
        }
    }

    #[test]
    fn a_folder_that_holds_a_value_is_known_with_each_one_below_it_as_it_came() {
        let values = Vault(vec![
            ("vault:acme/till", "planted-01"),
            ("vault:acme/two", "planted-02"),
        ]);
        for (hook, others) in [
            (
                "/srv/planted-01/shop",
                &[
                    "/srv/planted-01",
                    "/srv/planted-01/till/src",
                    "/srv/planted-01-old/x",
                ][..],
            ),
            (
                r"C:\srv\planted-01",
                &[
                    r"C:\srv\planted-01\shop",
                    r"C:\srv\planted-01 old",
                    r"C:\srv\planted-01.d\x",
                ],
            ),
            (
                r"C:\srv\planted-01\shop",
                &[r"C:\srv\planted-01", r"C:\srv\planted-01-old"],
            ),
            (
                "/srv/planted-01/a \"b\"/planted-02/c",
                &["/srv/planted-01/a \"b\"/planted-02"],
            ),
        ] {
            for system in SYSTEMS {
                let came = Came::on(system);
                let each = || others.iter().chain([&hook]);
                for one in each() {
                    let shown = logged(one, &values);
                    assert_ne!(shown.as_str(), *one, "it holds a value");
                    let known = came.folder(&spelled(system, &shown));
                    assert_eq!(known, None, "{one}, before a hook: {RULES}");
                }
                came.keeps(&folder(hook), &values);
                for one in each() {
                    let event = logged(one, &values);
                    // An event has the text that came, and the tree spells it.
                    for shown in [spelled(system, &event), event] {
                        let real = spelled(system, &folder(one));
                        let known = came.folder(&shown);
                        assert_eq!(known, Some(real), "{system:?}, after {hook}: {RULES}");
                    }
                }
                let printed = format!("{came:?}");
                assert!(!printed.contains("planted"), "{printed}: {RULES}");
            }
        }
    }

    #[test]
    fn what_stands_for_two_folders_or_for_what_a_pattern_found_is_known_for_none() {
        let two = Vault(vec![
            ("vault:acme/till", "planted-01"),
            ("vault:acme/till", "planted-02"),
        ]);
        let came = Came::on(System::Linux);
        came.keeps(&folder("/srv/planted-01/shop"), &two);
        let shown = logged("/srv/planted-02/shop", &two);
        assert_eq!(came.folder(&shown), Some(folder("/srv/planted-01/shop")));
        came.keeps(&folder("/srv/planted-02/shop"), &two);
        assert_eq!(came.folder(&shown), None, "a value was changed: {RULES}");

        let found = Vault(vec![("looks like access-key", "KEY-01")]);
        let came = Came::default();
        came.keeps(&folder("/srv/KEY-01/shop"), &found);
        let shown = logged("/srv/KEY-01/shop", &found);
        assert!(is_masked(shown.as_str()), "{shown:?}: {RULES}");
        assert_eq!(came.folder(&shown), None, "{RULES}");
    }

    /// A session can make a folder whose name is what the log says of another one.
    #[test]
    fn a_folder_that_is_named_like_a_handle_tells_nothing() {
        let values = Vault(vec![("vault:acme/till", "planted-01")]);
        for system in SYSTEMS {
            let came = Came::on(system);
            let made = folder("/srv/[vault:acme/till]/shop");
            came.keeps(&made, &values);
            assert_eq!(came.folder(&made), None, "{RULES}");
            came.keeps(&folder("/srv/planted-01"), &values);
            let real = spelled(system, &folder("/srv/planted-01/shop"));
            assert_eq!(came.folder(&made), Some(real), "{RULES}");
            // One of another secret begins with the same words.
            for other in [
                "/srv/[vault:acme/till-old]/shop",
                "/srv/vault:acme/till-old",
                "/srv/[vault:acme/till]/[masked]",
            ] {
                let other = spelled(system, &folder(other));
                assert_eq!(came.folder(&other), None, "{other:?}: {RULES}");
            }
            assert_eq!(came.folder(&folder("masked")), None, "{RULES}");
            let plain = folder("/srv/unmasked/shop");
            assert_eq!(came.folder(&plain), Some(plain.clone()), "{RULES}");
        }
    }

    #[test]
    fn a_place_is_known_where_each_of_its_folders_is() {
        let values = Vault(vec![
            ("vault:acme/till", "planted-01"),
            ("vault:acme/two", "planted-02"),
        ]);
        let at =
            SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"))
                .now();
        let place = |of: &dyn Fn(&str) -> Folder| Place {
            node: NodeId::new(at, [1; 10]),
            key: "a key".to_owned(),
            folder: of("/srv/planted-01/shop/src"),
            resolved: true,
            workspace: WorkspaceId::new(at, [2; 10]),
            checkout: Some(of("/srv/planted-01/shop")),
            repository: Some(of("/home/planted-02/shop/.git")),
        };
        let shown = place(&|text| logged(text, &values));
        for system in SYSTEMS {
            // The tree spells the folder of a place, and has the two others as the event names them.
            let shown = Place {
                folder: spelled(system, &shown.folder),
                ..shown.clone()
            };
            let came = Came::on(system);
            came.keeps(&folder("/srv/planted-01"), &values);
            let known = came.place(&shown);
            assert_eq!(known, None, "nobody knows its repository: {RULES}");
            came.keeps(&folder("/home/planted-02"), &values);
            let real = place(&|text| spelled(system, &folder(text)));
            assert_eq!(came.place(&shown), Some(real), "{system:?}: {RULES}");
        }
        let plain = Place {
            folder: folder("/work/shop"),
            checkout: None,
            repository: None,
            ..shown
        };
        assert_eq!(
            Came::default().place(&plain),
            Some(plain.clone()),
            "{RULES}"
        );
    }
}
