//! A store in memory, for the tests of this crate: it keeps the contract of a backend, and holds
//! its values for as long as it lives.

use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{Backend, BackendError, BackendKind, Secret};
use crate::handles::EntryName;

/// A store in memory.
pub struct MemoryStore {
    entries: Mutex<BTreeMap<String, Secret>>,
    most: usize,
}

impl MemoryStore {
    /// An empty store that keeps values of at most `most` bytes.
    pub fn new(most: usize) -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
            most,
        }
    }

    /// The names of the entries that it holds, in order.
    pub fn names(&self) -> Vec<String> {
        self.entries
            .lock()
            .map(|entries| entries.keys().cloned().collect())
            .unwrap_or_default()
    }
}

impl Backend for MemoryStore {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        self.most
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        if value.len() > self.most {
            return Err(BackendError::TooLarge { most: self.most });
        }
        let kept = Secret::new(value.expose(<[u8]>::to_vec));
        self.entries
            .lock()
            .map_err(|_| BackendError::Failed("poisoned".to_owned()))?
            .insert(entry.text(), kept);
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.entries
            .lock()
            .map_err(|_| BackendError::Failed("poisoned".to_owned()))?
            .get(&entry.text())
            .map(|kept| Secret::new(kept.expose(<[u8]>::to_vec)))
            .ok_or(BackendError::Missing)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.entries
            .lock()
            .map_err(|_| BackendError::Failed("poisoned".to_owned()))?
            .remove(&entry.text());
        Ok(())
    }
}
