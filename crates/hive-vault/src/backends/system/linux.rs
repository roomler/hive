//! The secret service of Linux (`org.freedesktop.secrets`) on the session bus: one item for each
//! entry in the collection of the alias `default`, with exactly two attributes, `hive-vault` (the
//! id of the vault) and `handle` (the account of the entry), and the label `hive <account>`.
//!
//! A server with no desktop has no session bus, or no service that owns the name: the opening says
//! so, and the vault takes the encrypted file. The bus is the one that `DBUS_SESSION_BUS_ADDRESS`
//! names, or for [`SystemPlace::Bus`] the address given, which is how a test talks to a private bus
//! and a keyring of its own in its temporary folder, and never to the person's.
//!
//! A collection or an item that is locked asks the person to unlock it, through a prompt of the
//! service. A vault opened without a person calls no prompt and answers [`BackendError::Asks`]; a
//! vault opened for a person follows the prompt and waits for the person's answer, and a prompt
//! that the person dismisses is a refusal. A collection that is missing is no place to make one:
//! the store says so and writes nothing.
//!
//! The calls go through the blocking calls of `zbus`, which run on a runtime of their own, so they
//! are made on a thread that is no worker of another runtime. They are `OpenSession` with the
//! algorithm `plain` and `Close`, `ReadAlias("default")`, `SearchItems` of the collection with the
//! two attributes and no fewer, `CreateItem` with `replace`, `GetSecret`, `Delete`, `Unlock`, and
//! `Prompt` where a person is there. Nothing lists the items of a collection.
//!
//! The session bus is the user's own, so the value goes over it as it is (`plain`). The messages
//! of the bus that carry it, to the service on a `put` and back on a `get`, are freed by `zbus`
//! without being wiped: each call leaves a copy of the value in freed memory, as age does.

use std::collections::HashMap;

use zbus::blocking::proxy::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::SystemPlace;
use crate::backends::{Backend, BackendError, BackendKind, Interaction, Secret};
use crate::handles::EntryName;

/// The name of the service on the bus.
const SERVICE: &str = "org.freedesktop.secrets";

/// The path of the service.
const SERVICE_PATH: &str = "/org/freedesktop/secrets";

/// The interface of the service.
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";

/// The path that names nothing: no collection, no prompt.
const NOTHING: &str = "/";

/// The attribute that holds the id of the vault.
const VAULT: &str = "hive-vault";

/// The attribute that holds the account of the entry.
const HANDLE: &str = "handle";

/// The content type of a value: bytes.
const BYTES: &str = "application/octet-stream";

/// The secret service on one bus.
pub struct SecretService {
    bus: Connection,
    interaction: Interaction,
}

impl core::fmt::Debug for SecretService {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SecretService")
            .field("interaction", &self.interaction)
            .finish_non_exhaustive()
    }
}

/// The two attributes of an entry, and no others.
pub(crate) fn attributes(entry: &EntryName) -> HashMap<&'static str, String> {
    HashMap::from([
        (VAULT, entry.vault().as_str().to_owned()),
        (HANDLE, entry.account().to_owned()),
    ])
}

/// A call of the bus that failed, in words that hold no byte of a value: the messages that carry
/// one are never shown.
fn failed(error: &zbus::Error) -> BackendError {
    BackendError::Failed(format!("the secret service answered: {error}"))
}

/// Whether the error of the bus `name` says that no program owns the name of the service and the
/// bus could start none: `ServiceUnknown`, `NameHasNoOwner`, or an error of the bus in starting
/// it (`Spawn.*`). These, and a bus that is not there ([`no_bus`]), alone make a node with no store
/// of the system.
fn says_no_service(name: &str) -> bool {
    name == "org.freedesktop.DBus.Error.ServiceUnknown"
        || name == "org.freedesktop.DBus.Error.NameHasNoOwner"
        || name.starts_with("org.freedesktop.DBus.Error.Spawn.")
}

/// Whether the error of a connection says that no bus is there: its socket is missing, or nothing
/// listens on it. Every other error, of a bus that refuses the user or fails, is a refusal.
fn no_bus(error: &zbus::Error) -> bool {
    matches!(
        error,
        zbus::Error::Connection(io, _)
            if matches!(io.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused)
    )
}

/// Whether `error` says that no secret service is on the bus. Every other error, of a service that
/// refuses or of a bus that fails, is a refusal, which the vault never trades for the encrypted
/// file.
fn no_service(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::MethodError(name, _, _) => says_no_service(name.as_str()),
        zbus::Error::FDO(error) => says_no_service(zbus::DBusError::name(error.as_ref()).as_str()),
        _ => false,
    }
}

/// A session of the service, closed at the drop.
struct Session<'s> {
    proxy: Proxy<'s>,
}

impl Session<'_> {
    fn path(&self) -> ObjectPath<'_> {
        self.proxy.path().as_ref()
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _ = self.proxy.call_method("Close", &());
    }
}

impl SecretService {
    /// Connects to the bus of `place`, and says why no service answers there. The opening asks the
    /// service for a session and closes it: it reads no entry. It is no store
    /// ([`BackendError::Unavailable`]) only where the socket of the bus is missing or nothing
    /// listens on it, and where the bus says that no program owns the name of the service and none
    /// could be started. Every other error, of a bus that refuses the user, of a service that
    /// refuses the session or of a call that fails, is [`BackendError::Failed`]. So is a keychain
    /// file, which is a place of macOS: the vault names a store that this system has not, and never
    /// takes the encrypted file in its place.
    pub fn open(place: &SystemPlace, interaction: Interaction) -> Result<Self, BackendError> {
        let bus = match place {
            SystemPlace::Own => Connection::session(),
            SystemPlace::Bus(address) => {
                zbus::blocking::connection::Builder::address(address.as_str())
                    .and_then(zbus::blocking::connection::Builder::build)
            }
            SystemPlace::Keychain(path) => {
                return Err(BackendError::Failed(format!(
                    "the vault names a keychain file, a place of macOS, and this node runs Linux: {}",
                    path.display()
                )));
            }
        }
        .map_err(|error| {
            if no_bus(&error) {
                BackendError::Unavailable(format!("no session bus answers: {error}"))
            } else {
                BackendError::Failed(format!("the session bus refused: {error}"))
            }
        })?;
        let store = Self { bus, interaction };
        match store.open_session() {
            Ok(_) => Ok(store),
            Err(error) if no_service(&error) => Err(BackendError::Unavailable(format!(
                "no secret service answers on the bus: {error}"
            ))),
            Err(error) => Err(failed(&error)),
        }
    }

    fn bus_proxy<'p>(&self, path: &'p str, interface: &'static str) -> zbus::Result<Proxy<'p>> {
        Builder::new(&self.bus)
            .destination(SERVICE)?
            .path(path)?
            .interface(interface)?
            .cache_properties(CacheProperties::No)
            .build()
    }

    fn proxy<'p>(&self, path: &'p str, interface: &'static str) -> Result<Proxy<'p>, BackendError> {
        self.bus_proxy(path, interface)
            .map_err(|error| failed(&error))
    }

    fn service(&self) -> Result<Proxy<'static>, BackendError> {
        self.proxy(SERVICE_PATH, SERVICE_INTERFACE)
    }

    fn session(&self) -> Result<Session<'static>, BackendError> {
        self.open_session().map_err(|error| failed(&error))
    }

    /// A session of the service, with the error of the bus as it came.
    fn open_session(&self) -> zbus::Result<Session<'static>> {
        let (_, path): (OwnedValue, OwnedObjectPath) = self
            .bus_proxy(SERVICE_PATH, SERVICE_INTERFACE)?
            .call("OpenSession", &("plain", Value::from("")))?;
        let proxy = Builder::new(&self.bus)
            .destination(SERVICE)?
            .path(path)?
            .interface("org.freedesktop.Secret.Session")?
            .cache_properties(CacheProperties::No)
            .build()?;
        Ok(Session { proxy })
    }

    /// The collection of the alias `default`, unlocked: a locked one is unlocked where a person is
    /// there and is [`BackendError::Asks`] where none is.
    fn collection(&self) -> Result<OwnedObjectPath, BackendError> {
        let collection: OwnedObjectPath = self
            .service()?
            .call("ReadAlias", &("default",))
            .map_err(|error| failed(&error))?;
        if collection.as_str() == NOTHING {
            return Err(BackendError::Failed(
                "the secret service has no default collection: make one with the tool of the keyring".to_owned(),
            ));
        }
        self.unlocked(&collection, "org.freedesktop.Secret.Collection")?;
        Ok(collection)
    }

    /// Unlocks the object at `path` where it is locked, or says that it asks.
    fn unlocked(
        &self,
        path: &OwnedObjectPath,
        interface: &'static str,
    ) -> Result<(), BackendError> {
        let locked: bool = self
            .proxy(path.as_str(), interface)?
            .get_property("Locked")
            .map_err(|error| failed(&error))?;
        if !locked {
            return Ok(());
        }
        if self.interaction == Interaction::Refused {
            return Err(BackendError::Asks);
        }
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = self
            .service()?
            .call("Unlock", &(vec![path.clone()],))
            .map_err(|error| failed(&error))?;
        self.answered(&prompt)
    }

    /// Follows the prompt at `prompt`, where there is one: where a person is there, the call waits
    /// for the answer, and a dismissal is a refusal; where none is, the prompt is dismissed and
    /// the store says that it asks.
    fn answered(&self, prompt: &OwnedObjectPath) -> Result<(), BackendError> {
        if prompt.as_str() == NOTHING {
            return Ok(());
        }
        let proxy = self.proxy(prompt.as_str(), "org.freedesktop.Secret.Prompt")?;
        if self.interaction == Interaction::Refused {
            let _ = proxy.call_method("Dismiss", &());
            return Err(BackendError::Asks);
        }
        let mut completed = proxy
            .receive_signal("Completed")
            .map_err(|error| failed(&error))?;
        proxy
            .call_method("Prompt", &("",))
            .map_err(|error| failed(&error))?;
        let message = completed.next().ok_or_else(|| {
            BackendError::Failed("the secret service closed before the person answered".to_owned())
        })?;
        let (dismissed, _): (bool, OwnedValue) = message
            .body()
            .deserialize()
            .map_err(|error| failed(&error))?;
        if dismissed {
            Err(BackendError::Failed(
                "the person dismissed the prompt of the secret service".to_owned(),
            ))
        } else {
            Ok(())
        }
    }

    /// The item of `entry` in `collection`, unlocked, or none. Two items of one entry are refused.
    fn item(
        &self,
        collection: &OwnedObjectPath,
        entry: &EntryName,
    ) -> Result<Option<OwnedObjectPath>, BackendError> {
        let mut found: Vec<OwnedObjectPath> = self
            .proxy(collection.as_str(), "org.freedesktop.Secret.Collection")?
            .call("SearchItems", &(attributes(entry),))
            .map_err(|error| failed(&error))?;
        let Some(item) = found.pop() else {
            return Ok(None);
        };
        if !found.is_empty() {
            return Err(BackendError::Failed(format!(
                "the secret service holds {} items of one entry",
                found.len() + 1
            )));
        }
        self.unlocked(&item, "org.freedesktop.Secret.Item")?;
        Ok(Some(item))
    }
}

impl Backend for SecretService {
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
        let collection = self.collection()?;
        let session = self.session()?;
        let label = format!("hive {}", entry.account());
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(attributes(entry)),
            ),
        ]);
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = value.expose(|bytes| {
            let secret = (session.path(), &[] as &[u8], bytes, BYTES);
            self.proxy(collection.as_str(), "org.freedesktop.Secret.Collection")?
                .call("CreateItem", &(properties, secret, true))
                .map_err(|error| failed(&error))
        })?;
        self.answered(&prompt)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let collection = self.collection()?;
        let item = self
            .item(&collection, entry)?
            .ok_or(BackendError::Missing)?;
        let session = self.session()?;
        let (_, _, value, _): (OwnedObjectPath, Vec<u8>, Vec<u8>, String) = self
            .proxy(item.as_str(), "org.freedesktop.Secret.Item")?
            .call("GetSecret", &(session.path(),))
            .map_err(|error| failed(&error))?;
        Ok(Secret::new(value))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        let collection = self.collection()?;
        let Some(item) = self.item(&collection, entry)? else {
            return Ok(());
        };
        let prompt: OwnedObjectPath = self
            .proxy(item.as_str(), "org.freedesktop.Secret.Item")?
            .call("Delete", &())
            .map_err(|error| failed(&error))?;
        self.answered(&prompt)
    }
}

#[cfg(test)]
mod tests {
    use hive_core::handle::Handle;

    use super::*;
    use crate::handles::{Mark, VaultId};

    #[test]
    fn an_entry_is_found_by_its_two_attributes_and_no_fewer() {
        let vault = VaultId::of_bytes([29; VaultId::BYTES]);
        let handle = Handle::try_from("vault:client/reports-db".to_owned()).unwrap();
        let mark = Mark::of_bytes([7; Mark::BYTES]);
        let found = attributes(&EntryName::new(&vault, &handle, &mark));
        assert_eq!(found.len(), 2);
        assert_eq!(found[VAULT], vault.as_str());
        assert_eq!(found[HANDLE], "vault:client/reports-db.0707070707070707");
        let other = Mark::of_bytes([8; Mark::BYTES]);
        assert_ne!(
            attributes(&EntryName::new(&vault, &handle, &other))[HANDLE],
            found[HANDLE],
            "two values of one handle are two items"
        );
        assert_eq!(
            attributes(&EntryName::matcher_without_id(&vault))[HANDLE],
            "matcher"
        );
    }

    #[test]
    fn a_bus_that_does_not_answer_is_no_store() {
        let place = SystemPlace::Bus("unix:path=/nonexistent/hive-vault-test/bus".to_owned());
        let answer = SecretService::open(&place, Interaction::Refused);
        assert!(
            matches!(answer, Err(BackendError::Unavailable(_))),
            "{answer:?}"
        );
    }
}
