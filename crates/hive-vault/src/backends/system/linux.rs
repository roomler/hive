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
//! Each call blocks its thread until the answer came ([`calls`]) and runs on a runtime of `zbus`, so
//! they are made on a thread that is no worker of another runtime. They are `OpenSession` with the
//! algorithm `plain` and `Close`, `ReadAlias("default")`, which is also the first call of a
//! connection, `SearchItems` of the collection with the two attributes and no fewer, `CreateItem`
//! with `replace`, `GetSecret`, `Delete`, `Unlock`, and `Prompt` where a person is there. Nothing
//! lists the items of a collection.
//!
//! A call that is not answered within [`ANSWERS_WITHIN`] is a refusal, and so is a bus that does not
//! answer the connection. `Prompt` alone has no bound, since a service can answer it only once the
//! person has: the wait ends with the signal `Completed`, with an error that answers the call, which
//! is how a service can say that the person dismissed it, or where the service leaves the bus.
//!
//! A write that is not answered within the bound may still be done later. The store keeps waiting for
//! its answer, and a removal of the entry, which is what the vault does after a write that failed,
//! waits for it once more: it then removes what was written, or says that the service may still do
//! the write, or may have done it where it does not show the item, so that the vault names the entry
//! to the person.
//!
//! The session bus is the user's own, so the value goes over it as it is (`plain`). The messages
//! of the bus that carry it, to the service on a `put` and back on a `get`, are freed by `zbus`
//! without being wiped: each call leaves a copy of the value in freed memory, as age does.
//!
//! An error is said in Hive's own words ([`words_of`]). The text that the service or the bus puts
//! into its answer is never shown, since nothing says what it holds.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use super::SystemPlace;
use crate::backends::{Backend, BackendError, BackendKind, Interaction, Secret};
use crate::handles::EntryName;

mod calls;

use calls::{Answer, Connection, Object, ObjectPath, OwnedObjectPath, OwnedValue, Value};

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
    /// How long the service has for one answer.
    bound: Duration,
    /// The writes that were not answered within the bound, by the text of their entry.
    unanswered: Mutex<HashMap<String, Write>>,
}

/// A write that the store said has failed, and that the service may do all the same.
enum Write {
    /// Its answer is still waited for.
    Waiting(Answer),
    /// No answer comes any more, or a late one said that it was done.
    MayBeDone,
}

/// Whether the write that is answered so may be done: the service says that it is, with no prompt
/// that is still to be shown, or it left the bus and said nothing. An error of its own is a no.
fn may_be_done(answer: &zbus::Result<zbus::message::Message>) -> bool {
    let no_reply = |name: &str| name == "org.freedesktop.DBus.Error.NoReply";
    match answer {
        Ok(created) => created
            .body()
            .deserialize::<(OwnedObjectPath, OwnedObjectPath)>()
            .map_or(true, |(_, prompt)| prompt.as_str() == NOTHING),
        Err(zbus::Error::MethodError(name, _, _)) => no_reply(name.as_str()),
        Err(zbus::Error::FDO(error)) => no_reply(zbus::DBusError::name(error.as_ref()).as_str()),
        Err(_) => true,
    }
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

/// The errors that the bus and the secret service are known by, each by its name.
const ERRORS: [&str; 28] = [
    "org.freedesktop.DBus.Error.AccessDenied",
    "org.freedesktop.DBus.Error.AuthFailed",
    "org.freedesktop.DBus.Error.Disconnected",
    "org.freedesktop.DBus.Error.Failed",
    "org.freedesktop.DBus.Error.InvalidArgs",
    "org.freedesktop.DBus.Error.IOError",
    "org.freedesktop.DBus.Error.LimitsExceeded",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.NoMemory",
    "org.freedesktop.DBus.Error.NoReply",
    "org.freedesktop.DBus.Error.NotSupported",
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.Spawn.ChildExited",
    "org.freedesktop.DBus.Error.Spawn.ChildSignaled",
    "org.freedesktop.DBus.Error.Spawn.ExecFailed",
    "org.freedesktop.DBus.Error.Spawn.Failed",
    "org.freedesktop.DBus.Error.Spawn.ForkFailed",
    "org.freedesktop.DBus.Error.Spawn.ServiceNotFound",
    "org.freedesktop.DBus.Error.TimedOut",
    "org.freedesktop.DBus.Error.Timeout",
    "org.freedesktop.DBus.Error.UnknownInterface",
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.freedesktop.DBus.Error.UnknownProperty",
    "org.freedesktop.Secret.Error.AlreadyExists",
    "org.freedesktop.Secret.Error.IsLocked",
    "org.freedesktop.Secret.Error.NoSession",
    "org.freedesktop.Secret.Error.NoSuchObject",
];

/// How long the bus and the service have for the answer to one call. The libraries of D-Bus wait as
/// long. `Prompt` alone has no bound: a service can answer it only once the person has. A service that
/// asks the person within another call, as pass_secret_service does where `gpg` asks for the passphrase
/// in `GetSecret`, gives them this long, and the next try finds the key open.
const ANSWERS_WITHIN: Duration = Duration::from_secs(25);

/// What `error` is, in words of Hive's own: an error of [`ERRORS`] by its name, the failure of a
/// connection by its kind, and any other by what it is not. The text of an answer, and a name that
/// is none of these, are the service's to choose, so neither is shown.
fn words_of(error: &zbus::Error) -> String {
    let named = |name: &str| match ERRORS.iter().find(|known| **known == name) {
        Some(known) => format!("the error {known}"),
        None => "an error that Hive does not know".to_owned(),
    };
    match error {
        zbus::Error::MethodError(name, _, _) => named(name.as_str()),
        zbus::Error::FDO(error) => named(zbus::DBusError::name(error.as_ref()).as_str()),
        zbus::Error::Connection(error, _) | zbus::Error::InputOutput(error) => {
            format!("a failed connection ({})", error.kind())
        }
        zbus::Error::Handshake(_) => "a refused connection".to_owned(),
        zbus::Error::Address(_) => "an address that does not read".to_owned(),
        _ => "what Hive does not read".to_owned(),
    }
}

/// What the store says of a call whose answer did not come within the bound.
const LATE: &str = "the secret service did not answer in time";

/// Whether `error` says that the answer did not come within the bound.
fn too_late(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::InputOutput(io) if io.kind() == std::io::ErrorKind::TimedOut)
}

/// A call of the bus that failed.
fn failed(error: &zbus::Error) -> BackendError {
    if too_late(error) {
        return BackendError::Failed(LATE.to_owned());
    }
    BackendError::Failed(format!(
        "the secret service answered with {}",
        words_of(error)
    ))
}

/// The session bus that gave no connection, by `error`: none is there, or it refuses.
fn unconnected(error: &zbus::Error) -> BackendError {
    if too_late(error) {
        return BackendError::Failed("the session bus did not answer in time".to_owned());
    }
    let words = words_of(error);
    if no_bus(error) {
        BackendError::Unavailable(format!("no session bus answers: {words}"))
    } else {
        BackendError::Failed(format!("the session bus gives no connection: {words}"))
    }
}

/// The secret service that opened no session, by `error`: none is on the bus, or it refuses.
fn unopened(error: &zbus::Error) -> BackendError {
    if no_service(error) {
        BackendError::Unavailable(format!(
            "no secret service answers on the bus: {}",
            words_of(error)
        ))
    } else {
        failed(error)
    }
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
    proxy: Object<'s>,
}

impl Session<'_> {
    fn path(&self) -> ObjectPath<'_> {
        self.proxy.path()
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
        Self::open_within(place, interaction, ANSWERS_WITHIN)
    }

    /// The same, with a bound of the caller's in the place of [`ANSWERS_WITHIN`], so that a test
    /// need not wait for that.
    pub fn open_within(
        place: &SystemPlace,
        interaction: Interaction,
        bound: Duration,
    ) -> Result<Self, BackendError> {
        let bus = match place {
            SystemPlace::Own => Connection::session(bound),
            SystemPlace::Bus(address) => Connection::at(address, bound),
            SystemPlace::Keychain(path) => {
                return Err(BackendError::Failed(format!(
                    "the vault names a keychain file, a place of macOS, and this node runs Linux: {}",
                    path.display()
                )));
            }
        }
        .map_err(|error| unconnected(&error))?;
        let store = Self {
            bus,
            interaction,
            bound,
            unanswered: Mutex::default(),
        };
        match store.first_call().and_then(|()| store.open_session()) {
            Ok(_) => Ok(store),
            Err(error) => Err(unopened(&error)),
        }
    }

    /// The writes that were not answered within the bound, by the text of their entry.
    fn unanswered(&self) -> std::sync::MutexGuard<'_, HashMap<String, Write>> {
        self.unanswered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the answer to a write of `entry` that did not come within the bound, for one bound
    /// more. Until it came the service may still do the write, whatever it holds now, so that a
    /// removal would find nothing and leave the value behind it. The answer is whether such a write
    /// may have been done.
    fn settled(&self, entry: &EntryName) -> Result<bool, BackendError> {
        let write = self.unanswered().remove(&entry.text());
        let answer = match write {
            None => return Ok(false),
            Some(Write::MayBeDone) => {
                self.unanswered().insert(entry.text(), Write::MayBeDone);
                return Ok(true);
            }
            Some(Write::Waiting(answer)) => answer,
        };
        if let Some(answered) = answer.within(self.bound) {
            let done = may_be_done(&answered);
            if done {
                self.unanswered().insert(entry.text(), Write::MayBeDone);
            }
            return Ok(done);
        }
        self.unanswered()
            .insert(entry.text(), Write::Waiting(answer));
        Err(BackendError::Failed(
            "the secret service has not answered a write of the entry, and may still do it"
                .to_owned(),
        ))
    }

    fn bus_proxy<'p>(&self, path: &'p str, interface: &'static str) -> zbus::Result<Object<'p>> {
        self.bus.object(SERVICE, path, interface)
    }

    fn proxy<'p>(
        &self,
        path: &'p str,
        interface: &'static str,
    ) -> Result<Object<'p>, BackendError> {
        self.bus_proxy(path, interface)
            .map_err(|error| failed(&error))
    }

    fn service(&self) -> Result<Object<'static>, BackendError> {
        self.proxy(SERVICE_PATH, SERVICE_INTERFACE)
    }

    fn session(&self) -> Result<Session<'static>, BackendError> {
        self.open_session().map_err(|error| failed(&error))
    }

    /// The first call of the connection to the service, which asks for the default collection and
    /// leaves the answer. gnome-keyring enters a new connection in its list of clients beside the
    /// first call, and under load it runs that call before. `OpenSession` then ends the daemon of
    /// the person, and with it what it held unlocked. This call only reads, and is answered with
    /// no collection at worst.
    fn first_call(&self) -> zbus::Result<()> {
        self.bus_proxy(SERVICE_PATH, SERVICE_INTERFACE)?
            .call_method("ReadAlias", &("default",))
            .map(drop)
    }

    /// A session of the service, with the error of the bus as it came.
    fn open_session(&self) -> zbus::Result<Session<'static>> {
        let (_, path): (OwnedValue, OwnedObjectPath) = self
            .bus_proxy(SERVICE_PATH, SERVICE_INTERFACE)?
            .call("OpenSession", &("plain", Value::from("")))?;
        let proxy = self
            .bus
            .object(SERVICE, path, "org.freedesktop.Secret.Session")?;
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
            .is("Locked")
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
        let message = proxy
            .ask("Prompt", &("",), "Completed")
            .map_err(|error| failed(&error))?
            .ok_or_else(|| {
                BackendError::Failed(
                    "the secret service closed before the person answered".to_owned(),
                )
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
        self.settled(entry)?;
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
        let creation = value
            .expose(|bytes| {
                let secret = (session.path(), &[] as &[u8], bytes, BYTES);
                self.bus.begin(
                    SERVICE,
                    &collection,
                    "org.freedesktop.Secret.Collection",
                    "CreateItem",
                    &(properties, secret, true),
                )
            })
            .map_err(|error| failed(&error))?;
        let Some(created) = creation.within(self.bound) else {
            self.unanswered()
                .insert(entry.text(), Write::Waiting(creation));
            return Err(BackendError::Failed(LATE.to_owned()));
        };
        if created.is_err() && may_be_done(&created) {
            self.unanswered().insert(entry.text(), Write::MayBeDone);
        }
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = created
            .and_then(|created| created.body().deserialize())
            .map_err(|error| failed(&error))?;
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
        let may_be_done = self.settled(entry)?;
        let collection = self.collection()?;
        let Some(item) = self.item(&collection, entry)? else {
            // Another service can own the name by now, and the one before holds the item.
            return if may_be_done {
                Err(BackendError::Failed(
                    "a write of the entry may have been done, and the secret service does not show it"
                        .to_owned(),
                ))
            } else {
                Ok(())
            };
        };
        let prompt: OwnedObjectPath = self
            .proxy(item.as_str(), "org.freedesktop.Secret.Item")?
            .call("Delete", &())
            .map_err(|error| {
                if too_late(&error) {
                    BackendError::Failed(format!("{LATE}, so the entry may be gone"))
                } else {
                    failed(&error)
                }
            })?;
        self.answered(&prompt)?;
        self.unanswered().remove(&entry.text());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use hive_core::handle::Handle;
    use hive_testkit::canary::Canary;

    use super::calls::Step as _;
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

    /// What answers a write that the store no longer waited for, and whether it may be done.
    #[test]
    fn a_late_answer_says_whether_the_write_may_be_done() {
        let call = zbus::message::Message::method_call("/", "CreateItem")
            .step()
            .and_then(|call| call.build(&()))
            .unwrap();
        let created = |prompt: &str| {
            let paths = ["/item", prompt].map(|path| OwnedObjectPath::try_from(path).unwrap());
            zbus::message::Message::method_return(&call.header())
                .step()
                .and_then(|answer| answer.build(&(&paths[0], &paths[1])))
        };
        let error = |name: &str| {
            let message = zbus::message::Message::error(&call.header(), name)
                .step()
                .and_then(|error| error.build(&("invented",)))
                .unwrap();
            Err(zbus::Error::from(message))
        };
        for (what, answer, may_be) in [
            ("done", created(NOTHING), true),
            ("a prompt that nobody shows", created("/prompt"), false),
            (
                "refused",
                error("org.freedesktop.Secret.Error.IsLocked"),
                false,
            ),
            ("gone", error("org.freedesktop.DBus.Error.NoReply"), true),
            (
                "a connection that closed",
                Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe).into()),
                true,
            ),
        ] {
            assert_eq!(may_be_done(&answer), may_be, "{what}");
        }
    }

    /// Whatever the service or the bus writes into its answer, its error shows none of it, nor a
    /// name that is not known.
    #[test]
    fn an_error_shows_nothing_that_the_service_wrote() {
        let canary = Canary::new(29, 1);
        let planted = String::from_utf8(canary.values()[0].clone()).unwrap();
        let call = zbus::message::Message::method_call("/", "CreateItem")
            .step()
            .and_then(|call| call.build(&()))
            .unwrap();
        let answer = |name: &str| {
            let message =
                zbus::message::Message::error(&call.header(), "org.freedesktop.DBus.Error.Failed")
                    .step()
                    .and_then(|error| error.build(&(planted.as_str(),)))
                    .unwrap();
            let name = zbus::names::OwnedErrorName::try_from(name).unwrap();
            zbus::Error::MethodError(name, Some(planted.clone()), message)
        };
        let locked = "org.freedesktop.Secret.Error.IsLocked";
        for (error, said) in [
            (
                answer(locked),
                "the error org.freedesktop.Secret.Error.IsLocked",
            ),
            (
                answer(&format!("org.example.{planted}")),
                "an error that Hive does not know",
            ),
            (
                zbus::Error::FDO(Box::new(zbus::fdo::Error::AccessDenied(planted.clone()))),
                "the error org.freedesktop.DBus.Error.AccessDenied",
            ),
            (
                zbus::Error::InputOutput(std::sync::Arc::new(std::io::Error::other(
                    planted.clone(),
                ))),
                "a failed connection (other error)",
            ),
            (
                zbus::Error::Handshake(planted.clone()),
                "a refused connection",
            ),
            (
                zbus::Error::Address(planted.clone()),
                "an address that does not read",
            ),
            (
                zbus::Error::Failure(planted.clone()),
                "what Hive does not read",
            ),
        ] {
            for (shown, before) in [
                (failed(&error), "the secret service answered with "),
                (unopened(&error), "the secret service answered with "),
                (unconnected(&error), "the session bus gives no connection: "),
            ] {
                let shown = shown.to_string();
                assert!(
                    canary.search("the error", shown.as_bytes()).is_empty(),
                    "the error shows what the service wrote"
                );
                assert!(shown.contains(&format!("{before}{said}")), "{shown}");
            }
        }
        let none = unopened(&answer("org.freedesktop.DBus.Error.ServiceUnknown"));
        let BackendError::Unavailable(shown) = none else {
            panic!("a service that nobody owns is no store: {none:?}");
        };
        assert_eq!(
            shown,
            "no secret service answers on the bus: \
             the error org.freedesktop.DBus.Error.ServiceUnknown"
        );
    }

    /// An address of the bus that does not read is a mistake in a setting, and no node without a
    /// store. What it holds is not shown.
    #[test]
    fn an_address_that_does_not_read_is_said_and_not_shown() {
        let canary = Canary::new(29, 2);
        for planted in canary.values() {
            let address = String::from_utf8(planted.clone()).unwrap();
            let answer = SecretService::open(&SystemPlace::Bus(address), Interaction::Refused);
            let Err(BackendError::Failed(shown)) = answer else {
                panic!("an address that does not read opened, or is no failure");
            };
            assert_eq!(
                shown,
                "the session bus gives no connection: an address that does not read"
            );
        }
    }

    #[test]
    fn a_bus_that_does_not_answer_is_no_store() {
        let place = SystemPlace::Bus("unix:path=/nonexistent/hive-vault-test/bus".to_owned());
        let Err(BackendError::Unavailable(shown)) =
            SecretService::open(&place, Interaction::Refused)
        else {
            panic!("a bus that is not there opened, or is a failure");
        };
        assert_eq!(
            shown,
            "no session bus answers: a failed connection (entity not found)"
        );
    }
}
