//! The credential store of Windows: one generic credential for each entry, kept on this computer
//! for the user alone (`CRED_PERSIST_LOCAL_MACHINE`, which does not roam), its target the whole
//! [`EntryName`] and its user name `hive`.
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
//!
//! The answer of `CredDeleteW` is not the end of an entry. Measured on hosted runners, an entry
//! that was deleted, and that a read right after did not find, was there again some 50 to 200 ms
//! later, in rare cases later still, where another thread or another process wrote to the store
//! meanwhile, also under another name: that write takes the deleted entry back along. Nothing in
//! the vault names an entry once it is removed, so it would stay with the person for good. So:
//!
//! - the calls of this process go one after another ([`CALLS`]), reads as well, as entries came
//!   back where the writes and the deletes alone did;
//! - a removal looks for the entry at once and after a pause, deletes it again where it is there,
//!   and is an error where it stays ([`TRIES`]).
//!
//! That leaves a gap which no call closes: a write of another program at the moment of the delete
//! can bring the entry back after the second look. In 110 deletes with no other call beside them
//! none came back.
//!
//! The answer of `CredWriteW` is taken no more at its word. On hosted runners, where another thread
//! or another process wrote another name within 5 ms of each write, a read right after 8 of 8,000
//! writes found no entry or the value before, and each read after 40 ms found the value written. So
//! a write waits, reads the entry once, and writes again where it is missing or holds other bytes
//! ([`TRIES`]); one that is still not there is an error, and the vault takes its change back. It
//! does not look at once, since that look can be wrong where nothing is.
//!
//! A write can wait for as long as another program writes to the store without a pause, and no
//! limit of time stands here: beside a thread that wrote every 5 ms, one had not come back after
//! 690 seconds.

use core::time::Duration;
use std::sync::{Mutex, PoisonError};

use crate::backends::{Backend, BackendError, BackendKind, Interaction, Secret};
use crate::handles::EntryName;

use super::SystemPlace;

/// The largest value that one credential keeps, `CRED_MAX_CREDENTIAL_BLOB_SIZE`.
pub const MOST: usize = 2560;

/// Held for each call of this process to the store, whichever opening makes it.
static CALLS: Mutex<()> = Mutex::new(());

/// How often a removal deletes an entry that can still be read, and a write writes one that is not
/// read as it was written, before each is an error.
const TRIES: usize = 5;

/// How long a removal waits between its two looks at an entry that it deleted, and a write before
/// its look.
const PAUSE: Duration = Duration::from_millis(40);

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
    /// Waits for `pause`. A stand-in waits for nothing.
    fn wait(&self, pause: Duration);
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
        let store = Self { calls };
        match store.alone(|calls| calls.read(EntryName::PREFIX)) {
            Ok(_) | Err(NOT_FOUND) => Ok(store),
            Err(code) => Err(answered(code)),
        }
    }

    /// One call to the store, with no other call of this process beside it.
    fn alone<T>(&self, call: impl FnOnce(&dyn Calls) -> T) -> T {
        let _alone = CALLS.lock().unwrap_or_else(PoisonError::into_inner);
        call(self.calls.as_ref())
    }

    /// Whether a read finds the credential `target` with the bytes of `value`. What it finds is wiped,
    /// and nothing of either is said.
    fn keeps(&self, target: &str, value: &Secret) -> Result<bool, BackendError> {
        match self.alone(|calls| calls.read(target)) {
            Ok(found) => Ok(found.expose(|found| value.expose(|bytes| found == bytes))),
            Err(NOT_FOUND) => Ok(false),
            Err(code) => Err(answered(code)),
        }
    }

    /// Whether a read finds no credential `target`. The value of one that it finds is wiped.
    fn gone(&self, target: &str) -> Result<bool, BackendError> {
        match self.alone(|calls| calls.read(target)) {
            Ok(_) => Ok(false),
            Err(NOT_FOUND) => Ok(true),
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
        let target = entry.text();
        for _ in 0..TRIES {
            value
                .expose(|bytes| self.alone(|calls| calls.write(&target, bytes)))
                .map_err(answered)?;
            self.calls.wait(PAUSE);
            if self.keeps(&target, value)? {
                return Ok(());
            }
        }
        Err(BackendError::Failed(
            "the credential store did not keep an entry that it was to write".to_owned(),
        ))
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.alone(|calls| calls.read(&entry.text()))
            .map_err(answered)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        let target = entry.text();
        for _ in 0..TRIES {
            match self.alone(|calls| calls.delete(&target)) {
                Ok(()) | Err(NOT_FOUND) => {}
                Err(code) => return Err(answered(code)),
            }
            let gone = self.gone(&target)?;
            self.calls.wait(PAUSE);
            if gone && self.gone(&target)? {
                return Ok(());
            }
        }
        Err(BackendError::Failed(
            "the credential store kept an entry that it was to delete".to_owned(),
        ))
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
    use core::time::Duration;
    use std::sync::mpsc;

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

        fn wait(&self, pause: Duration) {
            // Nothing signals that the store is done, so this is the timeout of a channel on which
            // nothing comes: real time, which no test over a stand-in waits for.
            let (_quiet, nothing) = mpsc::channel::<()>();
            let _ = nothing.recv_timeout(pause);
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
