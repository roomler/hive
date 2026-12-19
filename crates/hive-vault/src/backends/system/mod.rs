//! The store of the system: one module for each system, behind one opening.
//!
//! - Windows (`windows`): the credential store of the user, through the calls of the system.
//! - macOS (`macos`): the keychain, through `security-framework`.
//! - Linux (`linux`): the secret service on the session bus, through `zbus`, with the algorithm
//!   `plain` of its sessions, since the session bus is the user's own.
//!
//! Each fails closed. A store that refuses is [`BackendError::Failed`], a store that is locked or
//! would ask the person is [`BackendError::Asks`] where the vault was opened without a person, and
//! no store falls back to another: the vault takes the encrypted file only where the opening says
//! that no store of the system answers ([`BackendError::Unavailable`]). A store that answers the
//! opening with a refusal is [`BackendError::Failed`], and it stays the store of the node
//! ([`Backends::default_kind`](super::Backends::default_kind)). So is a place of another system
//! that the vault names, a keychain file on Windows or Linux and a bus on Windows or macOS: the
//! person named a store, and the vault never trades it for the encrypted file. No answer of a
//! store holds a byte of a value.

use std::path::PathBuf;

use super::{Backend, BackendError, Interaction};

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

/// Which store of the system a vault uses.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SystemPlace {
    /// The person's own: the credential store of the user on Windows, the login keychain on macOS,
    /// the secret service on the session bus that the environment names on Linux.
    Own,
    /// A keychain file (macOS): the one that `vault.toml` names, or one that a test made.
    Keychain(PathBuf),
    /// A bus by its address (Linux): a private bus that a test started.
    Bus(String),
}

/// Opens the store of the system at `place`, or says why none answers. Opening reads no entry of a
/// vault.
pub fn open(
    place: &SystemPlace,
    interaction: Interaction,
) -> Result<Box<dyn Backend>, BackendError> {
    #[cfg(windows)]
    {
        windows::CredentialStore::open(place, interaction)
            .map(|store| Box::new(store) as Box<dyn Backend>)
    }
    #[cfg(target_os = "macos")]
    {
        macos::Keychain::open(place, interaction).map(|store| Box::new(store) as Box<dyn Backend>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::SecretService::open(place, interaction)
            .map(|store| Box::new(store) as Box<dyn Backend>)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = (place, interaction);
        Err(BackendError::Unavailable(
            "this system has no store that Hive knows".to_owned(),
        ))
    }
}
