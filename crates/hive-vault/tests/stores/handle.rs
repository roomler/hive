//! A handle added, used and removed through the vault, over the store of each system and over the
//! encrypted file of a node that has none, as a person and a session use one: the add puts the
//! value into the store, a session that the scope of the handle allows gets the value in its
//! environment, the matcher finds the value under the key that the store keeps, and the removal
//! takes the value out of the store once the daemon took it. The vault, made for the test and
//! holding no record then, is unmade, and the store holds no entry that the vault put there.
//!
//! The module of each system runs [`added_used_and_removed`] over its store: the credential store
//! of the user on a runner that GitHub hosts (`windows.rs`), a keychain file of the test
//! (`macos.rs`) and a private secret service (`linux.rs`), each opened a second time apart, through
//! which the test reads what the vault left. `linux.rs` runs it as well where no bus answers, and
//! the test below on every system where the vault is told that no store answers: the vault then
//! keeps the value in its encrypted file.
//!
//! Each vault has an id of its own ([`Fresh`]), so its entries are its own in a store that others
//! use. The store that the vault is given notes each entry put into it ([`Puts`]), so the test
//! knows every entry that the vault made, and [`Cleared`] removes them where a test fails.
//!
//! No assertion prints the value: a store's answer is compared, never shown.

use std::hash::{BuildHasher as _, RandomState};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::clock::{NoEntropy, SeededEntropy, SimulatedClock};
use hive_core::event::Data;
use hive_core::event::secret::{Delivery, DenyReason};
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::{AgentId, NodeId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_vault::backends::{Backend, BackendError, BackendKind, Secret};
use hive_vault::deliver::{Ask, VariableName};
use hive_vault::folder::{Folder, Keys};
use hive_vault::handles::{EntryName, KeyId};
use hive_vault::matcher::Known;
use hive_vault::scope::{Line, Tree, UseOf};
use hive_vault::vault::{Add, Opening, Vault};

use super::{Scratch, TestFiles};

/// The invented value of the handle: long enough for the matcher to guard it, and UTF-8 with no
/// NUL, as an environment takes it.
const VALUE: &[u8] = b"invented-value-of-a-store-test-0123456789";

/// The variable of the session that gets the value.
const VARIABLE: &str = "STORES_TEST_KEY";

/// The handle that the test adds.
const HANDLE: &str = "vault:stores/added";

/// Random bytes of the process for the id, the marks and the keys of the vault, drawn as
/// [`super::fresh_vault`] draws them, so that each run makes a vault of its own.
struct Fresh;

impl Keys for Fresh {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoEntropy> {
        for (at, chunk) in bytes.chunks_mut(8).enumerate() {
            let random = RandomState::new().hash_one(at).to_le_bytes();
            chunk.copy_from_slice(&random[..chunk.len()]);
        }
        Ok(())
    }
}

/// The names of the entries put into a store, in the order of the puts.
#[derive(Clone, Default)]
struct Puts(Arc<Mutex<Vec<EntryName>>>);

impl Puts {
    fn note(&self, entry: &EntryName) {
        let mut names = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !names.contains(entry) {
            names.push(entry.clone());
        }
    }

    /// The names noted so far.
    fn names(&self) -> Vec<EntryName> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A store that notes the name of each entry put into it, before the put.
struct Noted {
    store: Box<dyn Backend>,
    puts: Puts,
}

impl Backend for Noted {
    fn kind(&self) -> BackendKind {
        self.store.kind()
    }

    fn most(&self) -> usize {
        self.store.most()
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        self.puts.note(entry);
        self.store.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.store.get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.store.remove(entry)
    }
}

/// Removes from `store`, at the drop, every entry noted in `puts`, also where the test fails.
struct Cleared<'s> {
    store: &'s dyn Backend,
    puts: Puts,
}

impl Drop for Cleared<'_> {
    fn drop(&mut self) {
        for name in self.puts.names() {
            let _ = self.store.remove(&name);
        }
    }
}

/// Every project, role and node.
fn everywhere() -> Scope {
    Scope {
        projects: Reach::Every {},
        roles: Reach::Every {},
        nodes: Reach::Every {},
    }
}

/// Whether `command` holds the variable of the test with the value, and no other variable.
fn holds_the_value(command: &Command) -> bool {
    let set: Vec<_> = command.get_envs().collect();
    matches!(
        set.as_slice(),
        [(name, Some(value))] if *name == VARIABLE && value.as_encoded_bytes() == VALUE
    )
}

/// Adds a handle to a vault of the test in `scratch`, over the store of the system `system`, or
/// over the encrypted file where `system` says that no store answers; uses it in the environment
/// of a session, finds its value with the matcher, removes it, and unmakes the vault. `apart` is
/// the same store of the system opened apart, through which the test reads what the vault left,
/// and removes every entry that the vault put into the store where the test fails.
pub fn added_used_and_removed(
    scratch: &Scratch,
    system: Result<Box<dyn Backend>, BackendError>,
    apart: Option<&dyn Backend>,
) {
    let puts = &Puts::default();
    let _cleared = apart.map(|store| Cleared {
        store,
        puts: puts.clone(),
    });
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    let node = NodeId::new(at, [1; 10]);
    let folder = scratch.path().join("vault");
    let takes = if system.is_ok() {
        BackendKind::System
    } else {
        BackendKind::File
    };
    assert_eq!(
        apart.is_some(),
        takes == BackendKind::System,
        "a store of the system is read apart, and only one"
    );
    let system = system.map(|store| {
        Box::new(Noted {
            store,
            puts: puts.clone(),
        }) as Box<dyn Backend>
    });
    let vault = Vault::open(Opening {
        folder: folder.clone(),
        node,
        system,
        files: Arc::new(TestFiles),
        clock: Arc::new(SimulatedClock::new(at)),
        entropy: Arc::new(SeededEntropy::new(29)),
        keys: Arc::new(Fresh),
    })
    .unwrap();
    let handle = Handle::try_from(HANDLE.to_owned()).unwrap();

    // The add: the value goes into the store, under the entry of the record.
    let record = vault
        .add(
            Add {
                handle: handle.clone(),
                backend: None,
                delivery: Some(Delivery::Environment),
                scope: everywhere(),
            },
            Secret::new(VALUE.to_vec()),
        )
        .unwrap()
        .record;
    assert_eq!(record.backend, takes, "the store that the vault takes");
    let kept = EntryName::new(vault.id(), &handle, &record.mark);
    let file = kept.file(&Folder::at(folder.clone()).files());
    if let Some(store) = apart {
        assert!(
            puts.names().contains(&kept),
            "the value went into the store of the system"
        );
        assert!(
            store
                .get(&kept)
                .is_ok_and(|value| value.expose(|bytes| bytes == VALUE)),
            "the store of the system keeps the value under the entry of the record"
        );
        assert!(!file.exists(), "no encrypted file keeps the value");
    } else {
        assert!(file.exists(), "the encrypted file keeps the value");
    }

    // The use: a session that the scope allows gets the value in its environment, after its
    // event.
    let session = UseOf {
        node,
        tree: Tree {
            run: Some(RunId::new(at, [2; 10])),
            agent: Some(AgentId::new(at, [3; 10])),
            session: Some(SessionId::new(at, [4; 10])),
        },
        line: Line::default(),
        role: None,
        actor: None,
    };
    let ask = Ask {
        handle: handle.clone(),
        variable: VariableName::try_from(VARIABLE.to_owned()).unwrap(),
    };
    let delivered = vault
        .environment(&session, core::slice::from_ref(&ask))
        .unwrap();
    assert!(
        matches!(
            delivered.events(),
            [event] if matches!(
                &event.data,
                Data::SecretUsed(used)
                    if used.handle == handle && used.delivery == Delivery::Environment
            )
        ),
        "the one event of the use is `secret.used` of the handle by the environment"
    );
    let mut command = Command::new("a-program-of-the-test");
    delivered
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a use that the scope allows")
        .apply(&mut command);
    assert!(
        holds_the_value(&command),
        "the session gets the value from the store under its variable alone"
    );
    drop(command);

    // The matcher finds the value under the key that the store keeps.
    let mut text = b"before ".to_vec();
    text.extend_from_slice(VALUE);
    text.extend_from_slice(b" after");
    let spans = vault.matcher().unwrap().find(&text);
    assert_eq!(spans.len(), 1, "one span for the one occurrence");
    assert_eq!(spans[0].handle, handle);
    assert_eq!(
        (spans[0].start, spans[0].end),
        (7, 7 + VALUE.len()),
        "the span of the value"
    );

    // The removal: once the daemon took it, the value leaves the store, and a use gets nothing.
    let change = vault.remove(&handle).unwrap();
    vault.done(change).unwrap();
    if let Some(store) = apart {
        assert_eq!(store.get(&kept).err(), Some(BackendError::Missing));
    }
    assert!(!file.exists(), "no encrypted file keeps the value");
    let refused = vault
        .environment(&session, core::slice::from_ref(&ask))
        .unwrap();
    assert!(
        matches!(
            refused.events(),
            [event] if matches!(
                &event.data,
                Data::SecretDenied(denied)
                    if denied.handle == handle && denied.reason == DenyReason::Unknown {}
            )
        ),
        "the one event of the use after the removal is `secret.denied` of a handle unknown"
    );
    let mut command = Command::new("a-program-of-the-test");
    if let Some(environment) = refused.after(|_| Ok::<(), ()>(())).unwrap() {
        environment.apply(&mut command);
    }
    assert_eq!(
        command.get_envs().count(),
        0,
        "a removed handle gives nothing"
    );

    // The vault, which holds no record now, is unmade, with the key of its matcher, and leaves
    // no entry in the store of the system.
    let recorded = std::fs::read(Folder::at(folder.clone()).known())
        .ok()
        .and_then(|bytes| Known::from_text(&bytes))
        .and_then(|known| known.key())
        .map(|id| EntryName::matcher(vault.id(), KeyId::of_bytes(id)));
    assert!(recorded.is_some(), "`known.json` records a key");
    assert_eq!(vault.unmake(), Ok(true));
    assert!(!folder.exists(), "the folder of the vault is gone");
    if let Some(store) = apart {
        let names = puts.names();
        assert!(
            names.len() >= 2,
            "the value and the key of the matcher went into the store of the system"
        );
        for name in names {
            assert_eq!(
                store.get(&name).err(),
                Some(BackendError::Missing),
                "the vault said that it is unmade, and left {} in the store",
                if name == kept {
                    "the value of the handle"
                } else if Some(&name) == recorded.as_ref() {
                    "the entry of the matcher that `known.json` recorded"
                } else {
                    "an entry of the matcher that `known.json` did not record"
                }
            );
        }
    }
}

#[test]
fn a_handle_is_added_used_and_removed_in_the_encrypted_file_where_no_store_answers() {
    let scratch = Scratch::new("handle-file");
    added_used_and_removed(
        &scratch,
        Err(BackendError::Unavailable(
            "the test says that no store of the system answers".to_owned(),
        )),
        None,
    );
}
