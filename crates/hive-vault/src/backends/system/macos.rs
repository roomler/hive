//! The keychain of macOS: one generic password for each entry, its service
//! [`EntryName::service`] and its account [`EntryName::account`], in the default keychain of the
//! user, which is the login keychain, or in a keychain file of its own.
//!
//! An entry trusts the program that made it. A build that is not signed with an identity is known
//! to the keychain by the hash of its code alone, so after every update of such a build the
//! keychain asks the person once for each entry before the new build reads it. Phase 1 to 3 ship
//! unsigned. A vault opened without a person turns the asking off for each call
//! (`SecKeychainSetUserInteractionAllowed`), and a call that would ask fails at once with
//! `errSecInteractionNotAllowed`, which is [`BackendError::Asks`]. The keychain may answer a read
//! of an entry that another build made with `errSecAuthFailed` in its place, since it would ask the
//! person for the password of the keychain before it lets the new build at the entry: with the
//! asking off, that is [`BackendError::Asks`] too, and with the asking on, the person was asked
//! and the keychain refused. The switch holds for the whole
//! process, so the calls of every keychain of the vault are made one at a time, each with the
//! switch that its own vault needs. `hive secrets check` reads each entry once with the asking on,
//! and the person's "Always Allow" lets the daemon, the same program, read it from then on.
//!
//! The lock that makes the calls one at a time, `CALLS`, is this module's own and not the lock of
//! the folder of a vault. A call with the asking on holds it while the keychain waits for the
//! person, which stalls only the keychain calls of other vaults of the same process. The daemon
//! opens every vault without a person ([`Interaction::Refused`]), so no call of the daemon waits
//! for a person, and no admit or revoke waits behind one.
//!
//! A test makes a keychain file of its own in its temporary folder, with a password of its own,
//! and names it as [`SystemPlace::Keychain`]: it never opens the login keychain.
//!
//! The calls come with `security-framework`: `SecKeychainCopyDefault` or `SecKeychainOpen`,
//! `SecKeychainFindGenericPassword` in the one keychain, by one service and one account,
//! `SecKeychainAddGenericPassword`, `SecKeychainItemModifyAttributesAndData` and
//! `SecKeychainItemDelete`. Nothing lists or searches beyond one service and one account. A
//! removal is read again, since the library drops the answer of the delete, and an entry that is
//! still there is an error.
//!
//! The value is copied out of the buffer that the keychain hands over, and the buffer is given
//! back with `SecKeychainItemFreeContent`, which this crate cannot wipe first: the library hands
//! it over to be read only.

use std::sync::Mutex;

use security_framework::base::Error;
use security_framework::os::macos::keychain::SecKeychain;

use super::SystemPlace;
use crate::backends::{Backend, BackendError, BackendKind, Interaction, Secret};
use crate::handles::EntryName;

/// No item of that service and account, `errSecItemNotFound`.
const NOT_FOUND: i32 = -25_300;

/// The call would ask the person, and the asking is off, `errSecInteractionNotAllowed`.
const NOT_ALLOWED: i32 = -25_308;

/// The call needs the person, `errSecInteractionRequired`.
const REQUIRED: i32 = -25_315;

/// The keychain wants its password before it lets this build at the entry, `errSecAuthFailed`.
const AUTH_FAILED: i32 = -25_293;

/// The person cancelled, `userCanceledErr`.
const CANCELLED: i32 = -128;

/// The keychain is missing, `errSecNoSuchKeychain`.
const NO_SUCH_KEYCHAIN: i32 = -25_294;

/// No keychain answers, `errSecNotAvailable`.
const NOT_AVAILABLE: i32 = -25_291;

/// The user has no default keychain, `errSecNoDefaultKeychain`.
const NO_DEFAULT_KEYCHAIN: i32 = -25_307;

/// One call of a keychain at a time in the process, since the switch of the asking is the
/// process's own.
static CALLS: Mutex<()> = Mutex::new(());

/// The keychain that a vault uses.
pub struct Keychain {
    keychain: SecKeychain,
    interaction: Interaction,
}

impl core::fmt::Debug for Keychain {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Keychain")
            .field("interaction", &self.interaction)
            .finish_non_exhaustive()
    }
}

/// The answer of the keychain to a call made with `interaction`, in the words of the vault, with
/// its code and never a byte of a value.
fn answered(error: Error, interaction: Interaction) -> BackendError {
    match error.code() {
        NOT_FOUND => BackendError::Missing,
        NOT_ALLOWED | REQUIRED => BackendError::Asks,
        AUTH_FAILED if interaction == Interaction::Refused => BackendError::Asks,
        CANCELLED => {
            BackendError::Failed("the person cancelled the question of the keychain".to_owned())
        }
        NO_SUCH_KEYCHAIN | NOT_AVAILABLE => {
            BackendError::Unavailable(format!("no keychain answers: {error}"))
        }
        code => BackendError::Failed(format!("the keychain answered the error {code}: {error}")),
    }
}

impl Keychain {
    /// Opens the default keychain of the user, or the keychain file of `place`. Opening reads no
    /// entry. A bus, which is a place of Linux, is a refusal: the vault names a store that this
    /// system has not, and never takes the encrypted file in its place.
    pub fn open(place: &SystemPlace, interaction: Interaction) -> Result<Self, BackendError> {
        let keychain = match place {
            SystemPlace::Own => SecKeychain::default(),
            SystemPlace::Keychain(path) if path.is_file() => SecKeychain::open(path),
            // The keychain file that `vault.toml` names is the store of the node: where it is
            // missing, the store refuses, and the vault never takes the encrypted file in its place.
            SystemPlace::Keychain(path) => {
                return Err(BackendError::Failed(format!(
                    "the keychain file that the vault names is missing: {}",
                    path.display()
                )));
            }
            SystemPlace::Bus(address) => {
                return Err(BackendError::Failed(format!(
                    "the vault names a bus, a place of Linux, and this node runs macOS: {address}"
                )));
            }
        }
        .map_err(|error| match error.code() {
            NO_SUCH_KEYCHAIN | NOT_AVAILABLE | NO_DEFAULT_KEYCHAIN
                if *place == SystemPlace::Own =>
            {
                BackendError::Unavailable(format!("no keychain answers: {error}"))
            }
            code => BackendError::Failed(format!(
                "the keychain refused the opening with the error {code}: {error}"
            )),
        })?;
        Ok(Self {
            keychain,
            interaction,
        })
    }

    /// Makes `call` alone in the process, with the asking off where nobody may be asked.
    fn alone<R>(
        &self,
        call: impl FnOnce(&SecKeychain) -> Result<R, BackendError>,
    ) -> Result<R, BackendError> {
        let _alone = CALLS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _off = match self.interaction {
            Interaction::Refused => {
                Some(SecKeychain::disable_user_interaction().map_err(|error| {
                    BackendError::Failed(format!(
                        "the keychain did not turn the asking off: {error}"
                    ))
                })?)
            }
            Interaction::Allowed => None,
        };
        call(&self.keychain)
    }
}

impl Backend for Keychain {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        crate::backends::MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        if value.len() > self.most() {
            return Err(BackendError::TooLarge { most: self.most() });
        }
        let service = entry.service();
        let interaction = self.interaction;
        self.alone(|keychain| {
            value.expose(
                |bytes| match keychain.find_generic_password(&service, entry.account()) {
                    Ok((_, mut item)) => item
                        .set_password(bytes)
                        .map_err(|error| answered(error, interaction)),
                    Err(error) if error.code() == NOT_FOUND => keychain
                        .add_generic_password(&service, entry.account(), bytes)
                        .map_err(|error| answered(error, interaction)),
                    Err(error) => Err(answered(error, interaction)),
                },
            )
        })
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let service = entry.service();
        let interaction = self.interaction;
        self.alone(|keychain| {
            let (password, _) = keychain
                .find_generic_password(&service, entry.account())
                .map_err(|error| answered(error, interaction))?;
            Ok(Secret::new(password.to_vec()))
        })
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        let service = entry.service();
        let interaction = self.interaction;
        self.alone(|keychain| {
            match keychain.find_generic_password(&service, entry.account()) {
                Ok((_, item)) => item.delete(),
                Err(error) if error.code() == NOT_FOUND => return Ok(()),
                Err(error) => return Err(answered(error, interaction)),
            }
            match keychain.find_generic_password(&service, entry.account()) {
                Err(error) if error.code() == NOT_FOUND => Ok(()),
                Ok(_) => Err(BackendError::Failed(
                    "the keychain kept an entry that it was to delete".to_owned(),
                )),
                Err(error) => Err(answered(error, interaction)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_that_the_keychain_wants_with_the_asking_off_is_its_question() {
        let wants = || Error::from_code(AUTH_FAILED);
        assert_eq!(answered(wants(), Interaction::Refused), BackendError::Asks);
        assert!(matches!(
            answered(wants(), Interaction::Allowed),
            BackendError::Failed(ref why) if why.contains("-25293")
        ));
        for code in [NOT_ALLOWED, REQUIRED] {
            for interaction in [Interaction::Refused, Interaction::Allowed] {
                assert_eq!(
                    answered(Error::from_code(code), interaction),
                    BackendError::Asks
                );
            }
        }
    }
}
