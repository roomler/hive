//! The contract that every store keeps, as one check: for the tests of each store, and for a
//! selftest of a node that runs it on a vault of its own.
//!
//! The check writes only the entries of two handles under `vault:contract/` of the vault it is
//! given, under the mark of zeros, and removes them as it ends, also where a step fails. The values
//! are invented bytes. A step that fails is said by its name, never with a byte of a value.

use core::fmt;

use hive_core::handle::Handle;

use super::{Backend, BackendError, Secret};
use crate::handles::{EntryName, Mark, VaultId};

/// The step of the contract that a store broke.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Broken {
    /// What the store was to do.
    pub step: &'static str,
    /// What it answered, without a byte of a value.
    pub answer: String,
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the store broke its contract: {}: {}",
            self.step, self.answer
        )
    }
}

impl std::error::Error for Broken {}

/// The two entries that the check writes in the vault `vault`.
pub fn entries(vault: &VaultId) -> [EntryName; 2] {
    ["vault:contract/one", "vault:contract/two"].map(|text| {
        let handle = Handle::try_from(text.to_owned()).expect("a handle of the check");
        EntryName::new(vault, &handle, &Mark::of_bytes([0; Mark::BYTES]))
    })
}

/// An invented value of `len` bytes, different for each `seed`.
fn invented(len: usize, seed: u8) -> Secret {
    Secret::new(
        (0..len)
            .map(|at| (at % 251) as u8 ^ seed.wrapping_mul(37))
            .collect(),
    )
}

/// Checks that `store` keeps the contract of [`Backend`] in the vault `vault`.
pub fn check(store: &dyn Backend, vault: &VaultId) -> Result<(), Broken> {
    let [one, two] = entries(vault);
    let checked = steps(store, &one, &two);
    let removed = [&one, &two]
        .into_iter()
        .try_for_each(|entry| store.remove(entry))
        .map_err(|error| Broken {
            step: "remove the entries of the check",
            answer: error.to_string(),
        });
    checked.and(removed)
}

fn steps(store: &dyn Backend, one: &EntryName, two: &EntryName) -> Result<(), Broken> {
    let most = store.most();
    let first = invented(40, 1);
    let second = invented(41, 2);
    let third = invented(42, 3);
    let largest = invented(most, 4);
    let too_large = invented(most + 1, 5);

    answers(
        store.remove(one),
        "remove an entry that is missing, which is no error",
    )?;
    missing(store, one, "read an entry that is missing")?;
    answers(store.put(one, &first), "put a value")?;
    holds(store, one, &first, "read the value that was put")?;
    answers(store.put(two, &second), "put a value under a second name")?;
    holds(store, two, &second, "read the value under the second name")?;
    holds(store, one, &first, "keep the first value beside the second")?;
    answers(store.put(one, &third), "put a value in place of another")?;
    holds(store, one, &third, "read the value put in place of another")?;
    answers(
        store.put(one, &largest),
        "put a value of the largest size it keeps",
    )?;
    holds(store, one, &largest, "read the value of the largest size")?;
    match store.put(one, &too_large) {
        Err(BackendError::TooLarge { most: said }) if said == most => {}
        other => {
            return Err(Broken {
                step: "refuse a value one byte larger than it keeps, with its limit",
                answer: shown(&other),
            });
        }
    }
    holds(
        store,
        one,
        &largest,
        "keep the value that a refused put did not replace",
    )?;
    answers(store.remove(one), "remove an entry")?;
    missing(store, one, "read an entry that was removed")?;
    holds(
        store,
        two,
        &second,
        "keep the second entry when the first is removed",
    )
}

fn answers(answer: Result<(), BackendError>, step: &'static str) -> Result<(), Broken> {
    answer.map_err(|error| Broken {
        step,
        answer: error.to_string(),
    })
}

fn missing(store: &dyn Backend, entry: &EntryName, step: &'static str) -> Result<(), Broken> {
    match store.get(entry) {
        Err(BackendError::Missing) => Ok(()),
        other => Err(Broken {
            step,
            answer: shown(&other),
        }),
    }
}

fn holds(
    store: &dyn Backend,
    entry: &EntryName,
    value: &Secret,
    step: &'static str,
) -> Result<(), Broken> {
    let read = store.get(entry).map_err(|error| Broken {
        step,
        answer: error.to_string(),
    })?;
    let same = read.expose(|read| value.expose(|value| read == value));
    if same {
        Ok(())
    } else {
        Err(Broken {
            step,
            answer: format!("another value, of {} bytes", read.len()),
        })
    }
}

/// An answer in words, without a byte of a value.
fn shown<T>(answer: &Result<T, BackendError>) -> String {
    match answer {
        Ok(_) => "it did it".to_owned(),
        Err(error) => error.to_string(),
    }
}
