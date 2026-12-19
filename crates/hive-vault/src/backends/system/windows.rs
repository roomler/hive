//! The credential store of Windows: one generic credential for each handle, kept on this computer
//! for the user alone (`CRED_PERSIST_LOCAL_MACHINE`, which does not roam), its target the whole
//! [`EntryName`](crate::handles::EntryName) and its user name `hive`.
//!
//! The store keeps at most `CRED_MAX_CREDENTIAL_BLOB_SIZE`, 2,560 bytes, in one credential, and a
//! larger value is refused with that limit before any call. The bytes are kept as they are, not
//! turned into UTF-16. A user whose profile is not loaded, as a service may run, has no store: the
//! system answers `ERROR_NO_SUCH_LOGON_SESSION`, the opening says that no store answers, and the
//! vault takes the encrypted file.
//!
//! The calls are `CredWriteW`, `CredReadW`, `CredDeleteW` and `CredFree`, and nothing that lists
//! credentials. The opening reads one target that no entry has, `hive/`, to learn whether the user
//! has a store. The bytes that `CredReadW` hands over are copied into the value and wiped in the
//! buffer of the system before `CredFree`. The store never asks the person.

use crate::backends::{Backend, BackendError, BackendKind, Interaction, Secret};
use crate::handles::EntryName;

use super::SystemPlace;

/// The largest value that one credential keeps, `CRED_MAX_CREDENTIAL_BLOB_SIZE`.
pub const MOST: usize = 2560;

/// No credential of that target, `ERROR_NOT_FOUND`.
const NOT_FOUND: u32 = 1168;

/// The user has no logon session that holds a store, `ERROR_NO_SUCH_LOGON_SESSION`.
const NO_SUCH_LOGON_SESSION: u32 = 1312;

/// The calls of the store, by the target of a credential: those of the system, or a stand-in of a
/// test.
pub(crate) trait Calls: Send + Sync {
    /// Writes the generic credential `target` with `bytes`, at most [`MOST`] of them.
    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), u32>;
    /// Reads the generic credential `target`.
    fn read(&self, target: &str) -> Result<Secret, u32>;
    /// Deletes the generic credential `target`.
    fn delete(&self, target: &str) -> Result<(), u32>;
}

/// The credential store of the user.
pub struct CredentialStore {
    calls: Box<dyn Calls>,
}

impl core::fmt::Debug for CredentialStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CredentialStore")
    }
}

impl CredentialStore {
    /// Opens the store of the user, and says that none answers where the user has none. Only
    /// [`SystemPlace::Own`] is a place on Windows, and the store never asks, so `interaction`
    /// changes nothing. A keychain file or a bus, the places of macOS and Linux, is a refusal: the
    /// vault names a store that this system has not, and never takes the encrypted file in its
    /// place.
    pub fn open(place: &SystemPlace, interaction: Interaction) -> Result<Self, BackendError> {
        let _ = interaction;
        match place {
            SystemPlace::Own => Self::with_calls(Box::new(calls::System)),
            SystemPlace::Keychain(path) => Err(BackendError::Failed(format!(
                "the vault names a keychain file, a place of macOS, and this node runs Windows: {}",
                path.display()
            ))),
            SystemPlace::Bus(address) => Err(BackendError::Failed(format!(
                "the vault names a bus, a place of Linux, and this node runs Windows: {address}"
            ))),
        }
    }

    /// The store over `calls`, opened by reading the target `hive/`, which no entry has.
    pub(crate) fn with_calls(calls: Box<dyn Calls>) -> Result<Self, BackendError> {
        match calls.read(EntryName::PREFIX) {
            Ok(_) | Err(NOT_FOUND) => Ok(Self { calls }),
            Err(code) => Err(answered(code)),
        }
    }
}

impl Backend for CredentialStore {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        if value.len() > MOST {
            return Err(BackendError::TooLarge { most: MOST });
        }
        value
            .expose(|bytes| self.calls.write(&entry.text(), bytes))
            .map_err(answered)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.calls.read(&entry.text()).map_err(answered)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        match self.calls.delete(&entry.text()) {
            Err(NOT_FOUND) => Ok(()),
            answer => answer.map_err(answered),
        }
    }
}

/// The error of a call, in the words of the vault, with its code and never a byte of a value.
fn answered(code: u32) -> BackendError {
    match code {
        NOT_FOUND => BackendError::Missing,
        NO_SUCH_LOGON_SESSION => BackendError::Unavailable(
            "the user has no credential store, since the profile is not loaded".to_owned(),
        ),
        code => BackendError::Failed(format!("the credential store answered the error {code}")),
    }
}

/// The calls of the system. The unsafe code of this crate stands in a few small modules, each
/// allowed by name with its reason, and this is the one that calls the credential store.
#[allow(
    unsafe_code,
    reason = "the calls of the credential store of Windows, which the standard library does not give"
)]
mod calls {
    use core::ptr;

    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };
    use zeroize::Zeroize as _;

    use super::Calls;
    use crate::backends::Secret;

    /// The user name of every credential of the vault.
    const USER: &str = "hive";

    /// The calls of the credential store of the user.
    pub(super) struct System;

    /// A text as Windows takes it: UTF-16 with a zero at its end.
    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(core::iter::once(0)).collect()
    }

    /// The code of the last error of this thread.
    fn last_error() -> u32 {
        // SAFETY: GetLastError reads a value of the thread and takes nothing.
        unsafe { GetLastError() }
    }

    impl Calls for System {
        fn write(&self, target: &str, bytes: &[u8]) -> Result<(), u32> {
            let size = u32::try_from(bytes.len()).map_err(|_| u32::MAX)?;
            let mut target = wide(target);
            let mut user = wide(USER);
            let credential = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                CredentialBlobSize: size,
                CredentialBlob: bytes.as_ptr().cast_mut(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: user.as_mut_ptr(),
                ..Default::default()
            };
            // SAFETY: every pointer of `credential` points into a buffer that lives to the end of
            // the call, and the system reads the blob and changes none of them.
            let written = unsafe { CredWriteW(&credential, 0) };
            if written != 0 {
                Ok(())
            } else {
                Err(last_error())
            }
        }

        fn read(&self, target: &str) -> Result<Secret, u32> {
            let target = wide(target);
            let mut found: *mut CREDENTIALW = ptr::null_mut();
            // SAFETY: `target` ends with a zero and lives to the end of the call, and `found` is a
            // place for the one pointer that the call writes.
            let read = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) };
            if read == 0 {
                return Err(last_error());
            }
            // SAFETY: the call succeeded, so `found` is null or points to a credential of the
            // system, which is ours until CredFree, and which nothing else writes meanwhile.
            // `as_ref` gives none for a null pointer, so no null pointer is read.
            let Some(credential) = (unsafe { found.as_ref() }) else {
                return Err(last_error());
            };
            // SAFETY: the blob of the credential holds `CredentialBlobSize` bytes, or none where its
            // pointer is null, and is ours until CredFree.
            let value = unsafe {
                let size = credential.CredentialBlobSize as usize;
                if credential.CredentialBlob.is_null() || size == 0 {
                    Secret::new(Vec::new())
                } else {
                    let blob = core::slice::from_raw_parts_mut(credential.CredentialBlob, size);
                    let value = Secret::new(blob.to_vec());
                    blob.zeroize();
                    value
                }
            };
            // SAFETY: `found` is the buffer that CredReadW gave, given back once.
            unsafe { CredFree(found.cast_const().cast()) };
            Ok(value)
        }

        fn delete(&self, target: &str) -> Result<(), u32> {
            let target = wide(target);
            // SAFETY: `target` ends with a zero and lives to the end of the call.
            let deleted = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if deleted != 0 {
                Ok(())
            } else {
                Err(last_error())
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::Foundation::{ERROR_NO_SUCH_LOGON_SESSION, ERROR_NOT_FOUND};
        use windows_sys::Win32::Security::Credentials::CRED_MAX_CREDENTIAL_BLOB_SIZE;

        #[test]
        fn the_codes_and_the_limit_are_those_of_the_system() {
            assert_eq!(super::super::NOT_FOUND, ERROR_NOT_FOUND);
            assert_eq!(
                super::super::NO_SUCH_LOGON_SESSION,
                ERROR_NO_SUCH_LOGON_SESSION
            );
            assert_eq!(super::super::MOST, CRED_MAX_CREDENTIAL_BLOB_SIZE as usize);
        }
    }
}

#[cfg(test)]
mod tests;
