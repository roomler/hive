//! The tests of the vault of the home: `vault.toml`, the files of the home, and the routes of
//! `secrets` through the hub of a test, whose `Serve` is the one that the daemon names
//! ([`serve::SecretsServe`]) over a vault in a home of its own, held for the node of the hub as the
//! part of the daemon holds it ([`serve::Held`]). The store of the system is the test's own, in memory: no
//! test touches the store of the person.
//!
//! [`Joined`] is the kit that the tests of `hive secrets` use as well.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::command::COMMAND;
use hive_api::contract::door::BODY_MOST;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::secrets::{SecretOne, SecretPage};
use hive_api::server::Answer;
use hive_core::event::secret::{Delivery, Guard};
use hive_core::handle::{Backend as BackendKind, Handle, Reach, Scope};
use hive_core::id::NodeId;
use hive_testkit::canary::Canary;
use hive_testkit::runner::home::Home as TestHome;
use hive_vault::backends::{Backend, BackendError, MOST, Secret};
use hive_vault::folder::Files;
use hive_vault::handles::EntryName;
use hive_vault::vault::{Add, Vault, VaultError};

use super::files::HomeFiles;
use super::serve::{Held, Opened};
use super::{NotOpened, System, open_over, settings};
use crate::daemon::hub::Hub;
use crate::daemon::hub::testing::{Hubbed, hub_with};

pub(crate) mod away;
mod gate;

/// The seed of the canary values of these tests.
pub(crate) const SEED: u64 = 2929;

/// The refusal of the file at `path` by the files of the home. A file that is read all the same
/// fails the test as `case`, and none of what it holds is printed.
fn refusal_of(path: &Path, case: &str) -> std::io::Error {
    match HomeFiles.read(path) {
        Err(refusal) => refusal,
        Ok(_) => panic!("{case}: the file is read: {}", path.display()),
    }
}

/// The entries of the store of the system of a test, in memory.
#[derive(Default)]
pub(crate) struct Memory(pub(crate) Mutex<BTreeMap<String, Vec<u8>>>);

impl Memory {
    /// The entries, by name.
    pub(crate) fn entries(&self) -> BTreeMap<String, Vec<u8>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The store of the system of a test, over its entries in memory.
pub(crate) struct Store(pub(crate) Arc<Memory>);

impl Backend for Store {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let bytes = value.expose(<[u8]>::to_vec);
        let mut entries = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.insert(entry.text(), bytes);
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let entries = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        let bytes = entries.get(&entry.text()).ok_or(BackendError::Missing)?;
        Ok(Secret::new(bytes.clone()))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        let mut entries = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.remove(&entry.text());
        Ok(())
    }
}

/// A hub of a test that serves `secrets` over the vault of a home of the test, on the node of the
/// hub, with a store of the system in memory.
pub(crate) struct Joined {
    /// The hub.
    pub(crate) hubbed: Mutex<Hubbed>,
    /// The home.
    pub(crate) home: TestHome,
    /// The node of the hub and of the vault.
    pub(crate) node: NodeId,
    /// The store of the system.
    pub(crate) memory: Arc<Memory>,
    /// The canary values of the test.
    pub(crate) canary: Canary,
    /// The answers that the hub gave, for the search of a value.
    pub(crate) answers: Mutex<Vec<u8>>,
    /// The number of the next command, for its id.
    next: Mutex<u32>,
    /// The vault of the daemon, held for the node of the hub until the kit drops.
    _held: Held,
}

/// The seed of the hub of the test `word`: each test has a node of its own, so that the vaults
/// that tests running side by side hold for their nodes are never the same (FNV-1a of the word).
fn seed_of(word: &str) -> u64 {
    word.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Joined {
    /// The kit of the test `word`.
    pub(crate) fn new(word: &str) -> Self {
        Self::made(word, false)
    }

    /// The kit of the test `word` whose daemon started in a home with the ids of its node and no
    /// vault, as a home is before the person's first `hive secrets add`.
    pub(crate) fn fresh(word: &str) -> Self {
        Self::made(word, true)
    }

    /// The kit of the test `word`, its daemon's vault opened by the kit, or as the part of a
    /// daemon opens it in a home that holds none where `fresh`.
    fn made(word: &str, fresh: bool) -> Self {
        let mut hubbed = hub_with(seed_of(word), |parts, _| Hub::new(parts));
        let token = hubbed.token.clone();
        let installation = hubbed.ask("GET", "/v1/installation", &token, &[], b"");
        let installation: serde_json::Value =
            serde_json::from_slice(&installation.body).expect("the installation reads");
        let node: NodeId = serde_json::from_value(installation["node"].clone())
            .expect("the installation names its node");
        let home = TestHome::new(word).expect("a home of the test");
        let opened = if fresh {
            let at = hive_core::time::Timestamp::from_unix_millis(7).unwrap();
            crate::daemon::ids::write_ids(
                home.folder(),
                &hive_store::ingest::Home {
                    node,
                    person: hive_core::id::PersonId::new(at, [3; 10]),
                    unfiled: hive_core::id::ProjectId::new(at, [4; 10]),
                },
            )
            .expect("the ids of the home");
            Opened::of(home.folder())
        } else {
            let daemon = open_over(
                home.folder(),
                node,
                Err(BackendError::Unavailable("the daemon of a test".to_owned())),
            )
            .expect("the vault of the daemon opens");
            Opened::over(Ok(daemon))
        };
        let held = Held::hold(node, Arc::new(opened));
        Self {
            hubbed: Mutex::new(hubbed),
            home,
            node,
            memory: Arc::default(),
            canary: Canary::new(SEED, 4),
            answers: Mutex::default(),
            next: Mutex::new(0),
            _held: held,
        }
    }

    /// The vault of the person, over the store in memory.
    pub(crate) fn vault(&self) -> Vault {
        open_over(
            self.home.folder(),
            self.node,
            Ok(Box::new(Store(Arc::clone(&self.memory)))),
        )
        .expect("the vault of the person opens")
    }

    /// The vault as the daemon and the list open it, with no store of the system.
    pub(crate) fn book(&self) -> Vault {
        open_over(
            self.home.folder(),
            self.node,
            Err(BackendError::Unavailable(
                "a vault that reads no value".to_owned(),
            )),
        )
        .expect("the vault opens")
    }

    /// The answer to `method target` with the token of `api.json`, as a command where `command`.
    pub(crate) fn ask(&self, method: &str, target: &str, body: &[u8], command: bool) -> Answer {
        let id = {
            let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
            *next += 1;
            format!("019af463-8f9b-7001-8203-0405{:08x}", *next)
        };
        let mut hubbed = self.hubbed.lock().unwrap_or_else(PoisonError::into_inner);
        let token = hubbed.token.clone();
        let more: Vec<(&str, &str)> = if command {
            vec![(COMMAND, id.as_str())]
        } else {
            Vec::new()
        };
        let answer = hubbed.ask(method, target, &token, &more, body);
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.extend_from_slice(&answer.body);
        answer
    }

    /// The texts of the log, in its order.
    pub(crate) fn texts(&self) -> Vec<String> {
        self.hubbed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .texts()
    }

    /// The events of the log of the kind `kind`, as JSON.
    pub(crate) fn events(&self, kind: &str) -> Vec<serde_json::Value> {
        self.texts()
            .iter()
            .map(|text| serde_json::from_str::<serde_json::Value>(text).expect("an event reads"))
            .filter(|event| event["kind"] == kind)
            .collect()
    }

    /// Searches every place that the test can read for a canary value: the log, every answer, the
    /// files of the home, and `more`. It fails on the first value found and names the place.
    pub(crate) fn no_value_anywhere(&self, more: &[(&str, &[u8])]) {
        let log = self.texts().join("\n");
        let answers = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut found = self.canary.search("the log", log.as_bytes());
        found.extend(self.canary.search("the answers", &answers));
        for (place, bytes) in more {
            found.extend(self.canary.search(place, bytes));
        }
        found.extend(
            self.canary
                .search_tree(self.home.folder(), &[])
                .expect("the home reads"),
        );
        assert!(found.is_empty(), "a value was found: {found:?}");
    }
}

/// A handle of a test.
pub(crate) fn handle(path: &str) -> Handle {
    Handle::try_from(format!("vault:{path}")).expect("a handle")
}

/// The scope of every project, role and node.
pub(crate) fn everywhere() -> Scope {
    Scope {
        projects: Reach::Every {},
        roles: Reach::Every {},
        nodes: Reach::Every {},
    }
}

#[test]
fn vault_toml_names_the_store_of_the_system_or_none() {
    assert_eq!(settings(b""), Ok(System::Own));
    assert_eq!(settings(b"system = \"own\"\n"), Ok(System::Own));
    assert_eq!(
        settings(b"# a server without a desktop\n\nsystem = 'none' # the encrypted file\n"),
        Ok(System::None)
    );
    assert_eq!(
        settings(b"\xef\xbb\xbfsystem = \"none\"\n"),
        Ok(System::None),
        "the mark of the order of bytes of UTF-8 is passed over"
    );
    for (text, line) in [
        (b"system = \"keychain\"\n".as_slice(), 1),
        (b"\nstore = \"none\"\n".as_slice(), 2),
        (b"system = \"none\"\nsystem = \"none\"\n".as_slice(), 2),
        (b"system = none\n".as_slice(), 1),
        (b"\xff\n".as_slice(), 1),
        (b"\xff\xfes\x00y\x00s\x00\n\x00".as_slice(), 1),
        (b"s\x00y\x00s\x00\n\x00".as_slice(), 1),
    ] {
        assert_eq!(
            settings(text),
            Err(NotOpened::Settings(line)),
            "{}",
            String::from_utf8_lossy(text)
        );
    }
    assert!(
        NotOpened::Settings(1).to_string().contains("in UTF-8 text"),
        "the words of a refusal name the encoding that the file is read in"
    );
}

/// A folder of a test, in the temporary folder, removed at its drop.
struct Folder(PathBuf);

impl Folder {
    fn new(word: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("hive-vault-home-{word}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_files_of_the_vault_are_written_whole_for_their_owner_alone() {
    let folder = Folder::new("files");
    let files = HomeFiles;
    let inner = folder.0.join("vault").join("grants");
    files.folder(&inner).unwrap();
    let path = inner.join("one.json");
    files.write(&path, b"{\"first\":1}").unwrap();
    crate::daemon::home::testing::is_owners_alone(&path);
    files.write(&path, b"{\"second\":2}").unwrap();
    assert_eq!(files.read(&path).unwrap(), b"{\"second\":2}");
    let created = inner.join("two.json");
    files.create(&created, b"first").unwrap();
    let again = files.create(&created, b"second").unwrap_err();
    assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(files.read(&created).unwrap(), b"first");
    let mut listed = files.list(&inner).unwrap();
    listed.sort();
    assert_eq!(
        listed,
        [path.clone(), created.clone()],
        "no file beside is left"
    );
    files.remove(&created).unwrap();
    files.remove(&created).unwrap();
    assert_eq!(
        refusal_of(&created, "a file that is gone").kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(files.list(&folder.0.join("none")).unwrap().is_empty());
}

#[test]
fn a_file_of_the_vault_that_another_may_change_is_refused_unread() {
    let folder = Folder::new("refused");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    let path = folder.0.join("handles.json");
    files.write(&path, b"{}").unwrap();
    crate::daemon::home::testing::let_others_write(&path);
    let refused = refusal_of(&path, "a file that others may read or change");
    assert_eq!(
        refused.kind(),
        std::io::ErrorKind::PermissionDenied,
        "a file that another may change is refused"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let read = folder.0.join("known.json");
        files.write(&read, b"{}").unwrap();
        std::fs::set_permissions(&read, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            refusal_of(&read, "a file that others may read").kind(),
            std::io::ErrorKind::PermissionDenied,
            "a file of the vault that another may read is refused"
        );
        // A link to a file of mode 0600, which the vault would read: the open refuses the link
        // itself, so that no check of the mode refuses it in its stead.
        let own = folder.0.join("own.json");
        files.write(&own, b"{}").unwrap();
        assert_eq!(files.read(&own).unwrap(), b"{}");
        let link = folder.0.join("vault.json");
        std::os::unix::fs::symlink(&own, &link).unwrap();
        let refused = refusal_of(&link, "a link");
        assert_eq!(
            refused.kind(),
            std::io::ErrorKind::PermissionDenied,
            "a link is not followed"
        );
        assert!(
            refused.to_string().contains("is a link"),
            "the words say that the file is a link"
        );
    }
}

/// Lets every user read the file at `path`: the mode `0644`, or on Windows an ACE that lets
/// Everyone read it, beside those of its owner and SYSTEM.
fn let_others_read(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    #[cfg(windows)]
    {
        use crate::daemon::home::testing::acl;
        acl::set_dacl(
            path,
            &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)(A;;FR;;;WD)", acl::user_text()),
        );
    }
}

/// Makes the file at `path` its owner's alone again, as the vault writes it.
fn make_own(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[cfg(windows)]
    {
        use crate::daemon::home::testing::acl;
        acl::set_dacl(
            path,
            &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text()),
        );
    }
}

/// The words that say how to make `path` its owner's alone, on this system.
fn how_to_fix(path: &std::path::Path) -> String {
    if cfg!(windows) {
        format!("icacls \"{}\" /inheritance:r", path.display())
    } else {
        format!("chmod 600 \"{}\"", path.display())
    }
}

/// A key file that another may read is refused unread on every system (decision T179), with words
/// that name it and say how to make it its owner's alone, and nothing of what it holds.
#[test]
fn a_file_of_the_vault_that_another_may_read_is_refused_unread() {
    let folder = Folder::new("readable");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    let path = folder.0.join("key.txt");
    files
        .write(
            &path,
            b"# an invented key of a test\nnot-a-key-of-any-vault\n",
        )
        .unwrap();
    let_others_read(&path);
    let refused = refusal_of(&path, "a file that others may read or change");
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    let words = refused.to_string();
    assert!(
        words.contains(&how_to_fix(&path)),
        "the words say how to fix it"
    );
    if cfg!(windows) {
        assert!(
            words.contains("S-1-1-0") && words.contains("/remove:g *S-1-1-0"),
            "the words name Everyone and take it out"
        );
    }
    assert!(
        !words.contains("invented") && !words.contains("not-a-key"),
        "the words hold a part of the file"
    );
}

/// A vault whose values are in its encrypted file reads none where another may read its key file,
/// or the file of a value, and says which file and how to make it its owner's alone, with no part
/// of the key or of a value (decision T179).
#[test]
fn a_vault_whose_key_material_another_may_read_reads_no_value() {
    let joined = Joined::new("key-material");
    let file = || {
        open_over(
            joined.home.folder(),
            joined.node,
            Err(BackendError::Unavailable(
                "the node of the test has none".to_owned(),
            )),
        )
        .unwrap()
    };
    let vault = file();
    for (path, n) in [("acme/filed", 0), ("acme/other", 1)] {
        vault
            .add(
                Add {
                    handle: handle(path),
                    backend: None,
                    delivery: Some(Delivery::Environment),
                    scope: everywhere(),
                },
                Secret::new(joined.canary.values()[n].clone()),
            )
            .unwrap();
    }
    let key = joined.home.folder().join("vault").join("key.txt");
    assert!(
        key.is_file(),
        "the encrypted file keeps the values under key.txt"
    );
    let_others_read(&key);
    let added = file().add(
        Add {
            handle: handle("acme/refused"),
            backend: None,
            delivery: Some(Delivery::Environment),
            scope: everywhere(),
        },
        Secret::new(joined.canary.values()[2].clone()),
    );
    let mut said =
        super::said(&added.expect_err("no value is written under a key that others read"));
    assert!(
        said.contains(&how_to_fix(&key)),
        "the add names the key file"
    );
    let checked = super::said(&file().check().expect_err("the check reads no key"));
    assert!(
        checked.contains(&how_to_fix(&key)),
        "the check names the key file"
    );
    said.push_str(&checked);
    // The key file its owner's alone again, and the file of a value that another may read.
    make_own(&key);
    let record = vault.record(&handle("acme/filed")).unwrap().unwrap();
    let value = EntryName::new(vault.id(), &record.handle, &record.mark)
        .file(&joined.home.folder().join("vault").join("files"));
    assert!(value.is_file(), "the value is in its encrypted file");
    let_others_read(&value);
    let checked = file().check().unwrap();
    let reads: Vec<(&str, bool)> = checked
        .iter()
        .map(|one| (one.handle.as_str(), one.read.is_ok()))
        .collect();
    assert_eq!(
        reads,
        [("vault:acme/filed", false), ("vault:acme/other", true)]
    );
    let words = super::said(checked[0].read.as_ref().unwrap_err());
    assert!(
        words.contains(&how_to_fix(&value)),
        "the check names the file of the value"
    );
    said.push_str(&words);
    let said = said.into_bytes();
    assert!(
        !String::from_utf8_lossy(&said).contains("AGE-SECRET-KEY"),
        "the words hold a part of the key"
    );
    joined.no_value_anywhere(&[("the words", &said)]);
}

/// A book that did not write and does not read may hold the change or not: the words say "may", name
/// each entry that the book may name, and tell the person to remove none.
#[test]
fn a_change_that_may_stand_is_said_so_and_no_entry_is_called_unused() {
    let words = |entries: &[&str]| {
        super::said(&VaultError::Unread {
            why: "the folder was not synced".to_owned(),
            entries: entries.iter().map(|&entry| entry.to_owned()).collect(),
        })
    };
    let said = words(&["hive/v/vault:acme/one.1", "hive/v/vault:acme/one.2"]);
    for part in [
        "the folder was not synced",
        "it may hold this change or not",
        "the entry hive/v/vault:acme/one.1 or the entry hive/v/vault:acme/one.2",
        "remove none before it reads again",
        "ends in the mark that handles.json has for the handle",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("no handle names it"), "{said}");
    assert!(!words(&[]).contains("the entry"));
}

/// A key of the matcher that `known.json` may record is not called unused.
#[test]
fn a_key_that_may_be_in_use_is_said_so() {
    let said = super::said(&VaultError::KeyUnread {
        error: Box::new(VaultError::Busy),
        entry: "hive/v/matcher.1".to_owned(),
    });
    assert!(
        said.contains("the entry hive/v/matcher.1, a key of the matcher")
            && said.contains("may be the one in use and was not removed")
            && !said.contains("nothing uses"),
        "{said}"
    );
}

/// An entry that a store did not remove is said by what it holds: a value stays readable there, and
/// a key of the matcher gives none.
#[test]
fn an_entry_that_stays_is_said_by_what_it_holds() {
    let removal = BackendError::Failed("in use".to_owned());
    let words = |entry: &str| {
        let (entry, removal) = (entry.to_owned(), removal.clone());
        [
            VaultError::Left {
                error: Box::new(VaultError::Busy),
                entry: entry.clone(),
                removal: removal.clone(),
            },
            VaultError::KeyStays {
                checked: Vec::new(),
                entry: entry.clone(),
                removal: removal.clone(),
            },
            VaultError::Stays { entry, removal },
        ]
        .map(|error| super::said(&error))
    };
    for key in ["hive/v/matcher.0123", "hive/v/matcher"] {
        for said in words(key) {
            assert!(
                said.contains(&format!("the entry {key} (the store refused: in use)"))
                    && said.contains("holds no value")
                    && !said.contains("may hold the value"),
                "{said}"
            );
        }
    }
    for value in [
        "hive/v/vault:matcher.0123",
        "hive/v/vault:acme/matcher.0123",
    ] {
        for said in words(value) {
            assert!(
                said.contains("may hold the value") && !said.contains("holds no value"),
                "{said}"
            );
        }
    }
}

/// A change that could not be taken back is said to stand, and the words name what stays in the
/// store: the entry of the key of the matcher, which holds no value, and the entry of the value
/// before a rotation. They do not tell the person to run the command again.
#[test]
fn a_change_that_stands_is_said_with_the_entries_that_stay() {
    let stands = |before: Option<&str>| {
        super::said(&VaultError::Stands {
            error: Box::new(VaultError::Busy),
            before: before.map(str::to_owned),
            entry: "hive/v/matcher.1".to_owned(),
            removal: BackendError::Failed("in use".to_owned()),
        })
    };
    let added = stands(None);
    let rotated = stands(Some("hive/v/acme/one.2"));
    for words in [&added, &rotated] {
        for part in [
            "the entry hive/v/matcher.1 (the store refused: in use)",
            "it is a key of the matcher that nothing uses any more, and it holds no value; remove it",
            "it stands in the vault, and the log holds no event of it",
        ] {
            assert!(words.contains(part), "{part}: {words}");
        }
        assert!(!words.contains("run this one again"), "{words}");
    }
    assert!(!added.contains("the value before"), "{added}");
    assert!(
        rotated.contains("the entry hive/v/acme/one.2 of the value before this change stays"),
        "{rotated}"
    );
}

/// A store asks at a terminal alone: what the daemon opens for its sanitizer, and what a harness
/// starts, never puts a question on the person's desktop.
#[test]
fn a_store_may_ask_the_person_at_a_terminal_alone() {
    use hive_vault::backends::Interaction;
    let asking = super::asking;
    assert_eq!(asking(super::By::Person), Some(Interaction::Allowed));
    assert_eq!(asking(super::By::Helper), Some(Interaction::Refused));
    assert_eq!(asking(super::By::Matcher), Some(Interaction::Refused));
    assert_eq!(asking(super::By::Book), None);
}

/// A store that has to ask before it opens, as a keychain that is locked: it opens for the person at a
/// terminal, and is refused where nobody may be asked.
#[test]
fn a_store_that_would_ask_is_refused_where_nobody_may_be_asked() {
    use hive_vault::backends::Interaction;
    let folder = Folder::new("store-that-asks");
    std::fs::create_dir_all(&folder.0).unwrap();
    let opened = std::cell::Cell::new(0);
    let answer = |by| {
        let store = super::store_of(&folder.0, by, |_, interaction| {
            opened.set(opened.get() + 1);
            match interaction {
                Interaction::Allowed => Ok(Box::new(Store(Arc::default()))),
                Interaction::Refused => Err(BackendError::Asks),
            }
        });
        store.unwrap().err()
    };
    assert_eq!(answer(super::By::Person), None);
    for by in [super::By::Helper, super::By::Matcher] {
        assert_eq!(answer(by), Some(BackendError::Asks), "{by:?}");
    }
    assert_eq!(opened.get(), 3);
    // The book is read without a store.
    assert!(answer(super::By::Book).is_some());
    assert_eq!(opened.get(), 3);
}

/// The word of the person that the node has no store is an answer of its own: only after it does a
/// check take a key that the store kept for lost. A vault that reads no value says no such thing.
#[test]
fn a_home_that_names_no_store_says_that_the_node_has_none() {
    let folder = Folder::new("names-no-store");
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.0.join(super::SETTINGS), "system = \"none\"\n").unwrap();
    let answer = |by| {
        super::store_of(&folder.0, by, super::system::open)
            .unwrap()
            .err()
    };
    for by in [super::By::Person, super::By::Helper, super::By::Matcher] {
        assert_eq!(
            answer(by),
            Some(BackendError::NoStore(super::NAMES_NONE.to_owned())),
            "{by:?}"
        );
    }
    assert_eq!(
        answer(super::By::Book),
        Some(BackendError::Unavailable(super::READS_NONE.to_owned()))
    );
}

/// A store that is away keeps as many values as the person gave it: the words name eight of their
/// handles and count the rest.
#[test]
fn the_words_of_a_store_that_is_away_name_eight_handles_and_count_the_rest() {
    let said_of = |handles: usize| {
        super::said(&VaultError::Away {
            why: BackendError::Unavailable("no session bus answers".to_owned()),
            kept: (1..=handles)
                .map(|n| handle(&format!("acme/kept-{n:02}")))
                .collect(),
        })
    };
    let eight = (1..=8)
        .map(|n| format!("vault:acme/kept-{n:02}"))
        .collect::<Vec<String>>()
        .join(", ");
    for (handles, names) in [
        (1, "which keeps vault:acme/kept-01: ".to_owned()),
        (8, format!("which keeps {eight}: ")),
        (9, format!("which keeps {eight}, 1 more: ")),
        (20, format!("which keeps {eight}, 12 more: ")),
    ] {
        let said = said_of(handles);
        assert!(said.contains(&names), "{handles} handles: {said}");
    }
    let said = said_of(0);
    assert!(
        said.contains("may be in the store of the system: run this") && !said.contains("remove"),
        "{said}"
    );
}

#[test]
fn a_home_without_ids_opens_no_vault() {
    let folder = Folder::new("no-ids");
    std::fs::create_dir_all(&folder.0).unwrap();
    assert_eq!(
        super::open(&folder.0, super::By::Book).err(),
        Some(NotOpened::NoIds)
    );
    let opened = Opened::of(&folder.0);
    assert!(opened.vault().is_ok_and(|vault| vault.is_none()));
}

/// An add of `path` in the vault of `joined`, with the value `n` of its canary.
fn added(joined: &Joined, path: &str, delivery: Delivery, n: usize) -> Handle {
    let handle = handle(path);
    joined
        .vault()
        .add(
            Add {
                handle: handle.clone(),
                backend: None,
                delivery: Some(delivery),
                scope: everywhere(),
            },
            Secret::new(joined.canary.values()[n].clone()),
        )
        .unwrap();
    handle
}

/// The body of `secrets.store` for the record of `handle` in the book.
fn store_body(joined: &Joined, handle: &Handle) -> Vec<u8> {
    let record = joined.book().record(handle).unwrap().unwrap();
    serde_json::to_vec(&serde_json::json!({
        "handle": record.handle,
        "backend": record.backend,
        "delivery": record.delivery,
        "scope": record.scope,
        "guard": record.guard,
    }))
    .unwrap()
}

/// The problem of an answer.
fn problem_of(answer: &Answer) -> Problem {
    serde_json::from_slice(&answer.body).expect("a problem reads")
}

#[test]
fn the_routes_give_the_records_of_the_book_and_never_a_value() {
    let joined = Joined::new("routes-read");
    let first = added(&joined, "acme/first", Delivery::Environment, 0);
    added(&joined, "acme/second", Delivery::Helper, 1);
    let listed = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200, "the list is answered");
    let page: SecretPage = serde_json::from_slice(&listed.body).unwrap();
    let handles: Vec<&str> = page.items.iter().map(|item| item.handle.as_str()).collect();
    assert_eq!(handles, ["vault:acme/first", "vault:acme/second"]);
    assert!(
        page.items
            .iter()
            .all(|item| item.seen && item.guard == Guard::Guarded)
    );
    let one = joined.ask("GET", "/v1/secrets/vault%3Aacme%2Ffirst", b"", false);
    assert_eq!(one.status, 200);
    let one: SecretOne = serde_json::from_slice(&one.body).unwrap();
    assert_eq!(one.item.handle, first);
    assert_eq!(one.item.last_use, None);
    let missing = joined.ask("GET", "/v1/secrets/vault%3Aacme%2Fnone", b"", false);
    assert_eq!(missing.status, 404);
    let planted = String::from_utf8(joined.canary.values()[2].clone()).unwrap();
    let bad = joined.ask("GET", &format!("/v1/secrets/{planted}"), b"", false);
    assert_eq!(bad.status, 400, "a segment that is no handle");
    joined.no_value_anywhere(&[]);
}

#[test]
fn each_command_is_held_to_the_book_and_records_its_event_with_its_actor() {
    let joined = Joined::new("routes-commands");
    let handle = added(&joined, "acme/held", Delivery::Environment, 0);
    let body = store_body(&joined, &handle);
    let stored = joined.ask("POST", "/v1/secrets", &body, true);
    assert_eq!(
        stored.status, 202,
        "the store of the record as the book holds it"
    );
    let events = joined.events("secret.stored");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["data"]["handle"], "vault:acme/held");
    assert_eq!(events[0]["actor"]["kind"], "person", "{}", events[0]);
    // A body that names another scope, or a handle that the book does not hold, is refused and
    // writes nothing.
    let mut other: serde_json::Value = serde_json::from_slice(&body).unwrap();
    other["delivery"] = serde_json::json!("helper");
    let refused = joined.ask(
        "POST",
        "/v1/secrets",
        &serde_json::to_vec(&other).unwrap(),
        true,
    );
    assert_eq!(refused.status, 422);
    other["handle"] = serde_json::json!("vault:acme/never");
    other["delivery"] = serde_json::json!("environment");
    let refused = joined.ask(
        "POST",
        "/v1/secrets",
        &serde_json::to_vec(&other).unwrap(),
        true,
    );
    assert_eq!(refused.status, 422);
    assert!(problem_of(&refused).message.contains("vault:acme/never"));
    // A body that does not read is refused without its text, which may hold a value.
    let planted = joined.canary.values()[3].clone();
    let bad = joined.ask("POST", "/v1/secrets", &planted, true);
    assert_eq!(bad.status, 400);
    let target = "/v1/secrets/vault%3Aacme%2Fheld";
    let scope = serde_json::to_vec(&serde_json::json!({"scope": everywhere()})).unwrap();
    assert_eq!(
        joined
            .ask("POST", &format!("{target}/scope"), &scope, true)
            .status,
        202
    );
    let rotated = serde_json::to_vec(&serde_json::json!({"guard": "guarded"})).unwrap();
    assert_eq!(
        joined
            .ask("POST", &format!("{target}/rotated"), &rotated, true)
            .status,
        422,
        "a record that was never rotated is refused as rotated"
    );
    let removed = joined.ask("POST", &format!("{target}/remove"), b"", true);
    assert_eq!(removed.status, 422, "the book still holds the handle");
    let change = joined.vault().remove(&handle).unwrap();
    let removed = joined.ask("POST", &format!("{target}/remove"), b"", true);
    assert_eq!(removed.status, 202);
    joined.vault().done(change).unwrap();
    let kinds: Vec<String> = joined
        .texts()
        .iter()
        .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap()["kind"].to_string())
        .collect();
    assert_eq!(
        kinds,
        [
            "\"secret.stored\"",
            "\"secret.scoped\"",
            "\"secret.removed\""
        ],
        "each refusal wrote nothing"
    );
    joined.no_value_anywhere(&[]);
}

/// Each route takes the handle of its path, its query and its body in the order of every route
/// (the module doc of `routes.rs`), before the route itself, and a path whose handle names nothing
/// is `404 not_found` before any rule of the route: no grant is asked and nothing is written.
#[test]
fn a_route_refuses_in_the_order_of_every_route_and_a_handle_that_names_nothing_is_not_found() {
    let joined = Joined::new("routes-order");
    let handle = added(&joined, "acme/held", Delivery::Helper, 0);
    let stored = joined.ask("POST", "/v1/secrets", &store_body(&joined, &handle), true);
    assert_eq!(stored.status, 202);
    let held = "/v1/secrets/vault%3Aacme%2Fheld";
    let too_large = vec![b' '; BODY_MOST + 1];
    for (case, method, target, body, command, (status, error, parameter)) in [
        (
            "a parameter that the list does not take",
            "GET",
            "/v1/secrets?nothing=1".to_owned(),
            &b""[..],
            false,
            (400, ErrorCode::BadParameter, Some("nothing")),
        ),
        (
            "a parameter that a look at one does not take",
            "GET",
            format!("{held}?nothing=1"),
            b"",
            false,
            (400, ErrorCode::BadParameter, Some("nothing")),
        ),
        (
            "a segment that is no handle, before the query",
            "GET",
            "/v1/secrets/no-handle?nothing=1".to_owned(),
            b"",
            false,
            (400, ErrorCode::BadParameter, Some("handle")),
        ),
        (
            "a body on a look",
            "GET",
            "/v1/secrets".to_owned(),
            b"{}",
            false,
            (400, ErrorCode::BadBody, None),
        ),
        (
            "a body past the most on a command that takes one",
            "POST",
            "/v1/secrets".to_owned(),
            &too_large,
            true,
            (413, ErrorCode::BodyTooLarge, None),
        ),
        (
            "a body past the most on a command that takes none",
            "POST",
            format!("{held}/remove"),
            &too_large,
            true,
            (413, ErrorCode::BodyTooLarge, None),
        ),
        (
            "a parameter of a command, before the rule of the book",
            "POST",
            format!("{held}/remove?nothing=1"),
            b"",
            true,
            (400, ErrorCode::BadParameter, Some("nothing")),
        ),
    ] {
        let answer = joined.ask(method, &target, body, command);
        let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
        assert_eq!(
            (
                answer.status,
                problem.as_ref().map(|problem| problem.error),
                problem.and_then(|problem| problem.parameter)
            ),
            (status, Some(error), parameter.map(str::to_owned)),
            "{case}"
        );
    }
    let nothing = "/v1/secrets/vault%3Aacme%2Fnothing";
    let rotated = serde_json::to_vec(&serde_json::json!({"guard": "guarded"})).unwrap();
    let scope = serde_json::to_vec(&serde_json::json!({"scope": everywhere()})).unwrap();
    let grant = serde_json::to_vec(&serde_json::json!({"grant": "an-invented-token"})).unwrap();
    for (route, body) in [
        ("rotated", &rotated[..]),
        ("scope", &scope),
        ("use", &grant),
        ("remove", b""),
    ] {
        let answer = joined.ask("POST", &format!("{nothing}/{route}"), body, true);
        let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
        assert_eq!(
            (answer.status, problem.map(|problem| problem.error)),
            (404, Some(ErrorCode::NotFound)),
            "{route} of a handle that names nothing"
        );
    }
    // A handle that the log holds as removed names nothing to a remove again.
    let change = joined.vault().remove(&handle).unwrap();
    let removed = joined.ask("POST", &format!("{held}/remove"), b"", true);
    assert_eq!(removed.status, 202);
    joined.vault().done(change).unwrap();
    let again = joined.ask("POST", &format!("{held}/remove"), b"", true);
    assert_eq!(again.status, 404, "a handle that the log holds as removed");
    let kinds: Vec<String> = joined
        .texts()
        .iter()
        .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap()["kind"].to_string())
        .collect();
    assert_eq!(
        kinds,
        ["\"secret.stored\"", "\"secret.removed\""],
        "each refusal wrote nothing"
    );
    joined.no_value_anywhere(&[]);
}
