//! The vault of the home: where the binary opens the vault of `hive-vault` for the command line,
//! for the helper and for the daemon, over the files of the home ([`files::HomeFiles`]), the
//! clock and the randomness of the system (B29).
//!
//! The vault keeps what is its own in `<home>/vault` (`hive_vault::folder`). The store of the
//! system that it uses is the person's own, unless `vault.toml` in the home says that the node has
//! none ([`SETTINGS`]): then each value goes into the encrypted file of the vault.
//!
//! | Who opens it | The store of the system |
//! |---|---|
//! | `hive secrets`, for a person at a terminal | the person's own, which may ask the person |
//! | `hive secrets helper`, in a process that a harness started | the person's own, which never asks |
//! | the daemon, for the matcher of the sanitizer | the person's own, which never asks |
//! | the commands of the daemon ([`serve`]), and `hive secrets list` | none: they read the book and the grants, and no value |
//!
//! No function here prints or logs a value, and no error holds one: [`said`] puts an error of the
//! vault into words, from what the error holds, which is never a byte of a value.

pub mod files;
pub mod serve;

#[cfg(test)]
pub(crate) mod tests;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_core::clock::NoEntropy;
use hive_core::event::secret::Delivery;
use hive_core::handle::Handle;
use hive_core::id::NodeId;
use hive_vault::backends::system::{self, SystemPlace};
use hive_vault::backends::{Backend, BackendError, Interaction};
use hive_vault::folder::Keys;
use hive_vault::vault::{Opening, Vault, VaultError};

use crate::daemon::home::read_own;
use crate::daemon::ids::read_ids;
use crate::daemon::sources::{SystemClock, SystemEntropy};

/// The folder of the vault in the home.
pub const FOLDER: &str = "vault";

/// The file of the home that says which store of the system the vault uses, as one line:
/// `system = "own"`, the person's own store, which is what a home without the file uses, or
/// `system = "none"`, no store of the system, so that each value goes into the encrypted file of
/// the vault, as on a server without a desktop. The file is UTF-8, with or without the mark of its
/// order of bytes that some editors write first. Blank lines and comments after `#` are read as
/// TOML reads them; any other line refuses the file, as does a text in another encoding, such as
/// the UTF-16 that Windows PowerShell 5.1 writes, and a vault whose file does not read is not
/// opened by the person, the helper or the sanitizer. The commands of the daemon and the list do not
/// read it.
pub const SETTINGS: &str = "vault.toml";

/// The most bytes of [`SETTINGS`] that are read.
const SETTINGS_MOST: usize = 4096;

/// The words of the store of the system where [`SETTINGS`] names none.
const NAMES_NONE: &str = "vault.toml of the home names no store of the system";

/// The words of the store of the system of a vault that reads no value.
const READS_NONE: &str = "a vault that reads no value opens no store of the system";

/// Who opens the vault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// `hive secrets`, for a person at a terminal: the store may ask the person.
    Person,
    /// `hive secrets helper`, in a process that a harness started: the store never asks.
    Helper,
    /// The daemon, for the matcher of the sanitizer ([`Vault::matcher`]), which reads the key of the
    /// matcher and no value: the store never asks.
    Matcher,
    /// The commands of the daemon and `hive secrets list`, which read the book and the grants and no
    /// value.
    Book,
}

/// Which store of the system the vault of a home uses ([`SETTINGS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    /// The person's own.
    Own,
    /// None: the encrypted file keeps every value.
    None,
}

/// Why the vault of a home was not opened. It holds no value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotOpened {
    /// The home has no ids yet: its daemon never started.
    NoIds,
    /// A file of the home did not read, by the words of the system.
    Home(String),
    /// [`SETTINGS`] does not read: the line, from 1, that is not one it takes.
    Settings(usize),
    /// The vault did not open.
    Vault(VaultError),
}

impl core::fmt::Display for NotOpened {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoIds => {
                f.write_str("the home has no ids yet: start its daemon once with hive daemon start")
            }
            Self::Home(why) => write!(f, "a file of the home did not read: {why}"),
            Self::Settings(line) => write!(
                f,
                "line {line} of {SETTINGS} is not system = \"own\" or system = \"none\" in UTF-8 \
                 text"
            ),
            Self::Vault(error) => f.write_str(&said(error)),
        }
    }
}

/// The randomness of the system, for the id of the vault, its marks and its tokens.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemKeys;

impl Keys for SystemKeys {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoEntropy> {
        getrandom::fill(bytes).map_err(|_| NoEntropy)
    }
}

/// The folder of the vault of `home`.
pub fn folder(home: &Path) -> PathBuf {
    home.join(FOLDER)
}

/// The node of `home`, from its ids, or why there is none.
pub fn node(home: &Path) -> Result<NodeId, NotOpened> {
    match read_ids(home) {
        Ok(Some(ids)) => Ok(ids.node),
        Ok(None) => Err(NotOpened::NoIds),
        Err(error) => Err(NotOpened::Home(error.to_string())),
    }
}

/// What [`SETTINGS`] of `home` says, or [`System::Own`] where the home has no such file.
pub fn system_of(home: &Path) -> Result<System, NotOpened> {
    let bytes = match read_own(&home.join(SETTINGS), SETTINGS_MOST) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(System::Own),
        Err(error) => return Err(NotOpened::Home(error.to_string())),
        Ok(bytes) => bytes,
    };
    settings(&bytes)
}

/// Reads the text of [`SETTINGS`]: one line `system = "own"` or `system = "none"`, with blank
/// lines and comments around it, in UTF-8 after the mark of its order of bytes where it has one.
pub fn settings(bytes: &[u8]) -> Result<System, NotOpened> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = core::str::from_utf8(bytes).map_err(|_| NotOpened::Settings(1))?;
    let mut system = None;
    for (at, line) in text.lines().enumerate() {
        let line = line.split_once('#').map_or(line, |(kept, _)| kept).trim();
        if line.is_empty() {
            continue;
        }
        let said = line
            .split_once('=')
            .filter(|(key, _)| key.trim() == "system")
            .map(|(_, value)| value.trim());
        let named = match said {
            Some("\"own\"" | "'own'") => System::Own,
            Some("\"none\"" | "'none'") => System::None,
            _ => return Err(NotOpened::Settings(at + 1)),
        };
        if system.replace(named).is_some() {
            return Err(NotOpened::Settings(at + 1));
        }
    }
    Ok(system.unwrap_or(System::Own))
}

/// Whether the store of the system may ask the person where the vault is opened `by`, or `None`
/// where no store is opened.
fn asking(by: By) -> Option<Interaction> {
    match by {
        By::Person => Some(Interaction::Allowed),
        By::Helper | By::Matcher => Some(Interaction::Refused),
        By::Book => None,
    }
}

/// The store of the system of a vault opened `by`, as [`SETTINGS`] of `home` says, or why none
/// answers. `open` opens it, as [`system::open`] does.
fn store_of(
    home: &Path,
    by: By,
    open: impl FnOnce(&SystemPlace, Interaction) -> Result<Box<dyn Backend>, BackendError>,
) -> Result<Result<Box<dyn Backend>, BackendError>, NotOpened> {
    let Some(interaction) = asking(by) else {
        return Ok(Err(BackendError::Unavailable(READS_NONE.to_owned())));
    };
    Ok(match system_of(home)? {
        System::Own => open(&SystemPlace::Own, interaction),
        System::None => Err(BackendError::NoStore(NAMES_NONE.to_owned())),
    })
}

/// The most handles that the words of [`away`] name.
const NAMED: usize = 8;

/// The words of a store that does not answer, `why`, to a command that needs it: what may be out of
/// reach there, the key of the matcher and the values of `kept`, and the two ways on, the store
/// reached again or given up. A handle is no secret, and no value is in them.
fn away(why: &BackendError, kept: &[Handle]) -> String {
    let none = matches!(why, BackendError::NoStore(_));
    let keeps = if kept.is_empty() {
        String::new()
    } else {
        let mut names: Vec<&str> = kept.iter().take(NAMED).map(Handle::as_str).collect();
        let more = format!("{} more", kept.len().saturating_sub(NAMED));
        if kept.len() > NAMED {
            names.push(&more);
        }
        format!(", which keeps {}", names.join(", "))
    };
    let back = if none {
        format!("take that line out of {SETTINGS} and run this where the store answers")
    } else {
        "run this where the store answers".to_owned()
    };
    let mut steps = Vec::new();
    if !none {
        steps.push(format!("write system = \"none\" to {SETTINGS} of the home"));
    }
    if !kept.is_empty() {
        steps.push("remove each of these handles with hive secrets remove".to_owned());
    }
    steps.push("run hive secrets check".to_owned());
    if !kept.is_empty() {
        steps.push("add them again".to_owned());
    }
    format!(
        "{why}; the key of the matcher may be in the store of the system{keeps}: {back}, or, where \
         that store is gone for good, {}",
        steps.join(", then ")
    )
}

/// Opens the vault of `home` for `by`, and makes it where it does not stand: for the person's
/// add alone.
pub fn open(home: &Path, by: By) -> Result<Vault, NotOpened> {
    let node = node(home)?;
    let system = store_of(home, by, system::open)?;
    open_over(home, node, system).map_err(NotOpened::Vault)
}

/// Opens the vault of `home` for `by` where it stands, and `None` where it does not, as before
/// the person's first add makes it: nothing is made or written, and where the home holds no folder
/// of a vault, neither the ids of the home nor a store is read.
pub fn standing(home: &Path, by: By) -> Result<Option<Vault>, NotOpened> {
    if !folder(home).exists() {
        return Ok(None);
    }
    let node = node(home)?;
    let system = store_of(home, by, system::open)?;
    standing_over(home, node, system).map_err(NotOpened::Vault)
}

/// Opens the vault of `home` on `node` over the store `system`, with the files of the home, the
/// clock and the randomness of the system, and makes it where it does not stand.
pub fn open_over(
    home: &Path,
    node: NodeId,
    system: Result<Box<dyn Backend>, BackendError>,
) -> Result<Vault, VaultError> {
    Vault::open(opening(home, node, system))
}

/// [`open_over`] where the vault stands, and `None` where it does not: nothing is made or
/// written.
pub fn standing_over(
    home: &Path,
    node: NodeId,
    system: Result<Box<dyn Backend>, BackendError>,
) -> Result<Option<Vault>, VaultError> {
    Vault::standing(opening(home, node, system))
}

/// The opening of the vault of `home` on `node` over the store `system`, with the files of the
/// home, the clock and the randomness of the system.
fn opening(home: &Path, node: NodeId, system: Result<Box<dyn Backend>, BackendError>) -> Opening {
    Opening {
        folder: folder(home),
        node,
        system,
        files: Arc::new(files::HomeFiles),
        clock: Arc::new(SystemClock),
        entropy: Arc::new(SystemEntropy),
        keys: Arc::new(SystemKeys),
    }
}

/// An error of the vault in words. Each is made of what the error holds, which is never a byte of
/// a value: a handle, the name of an entry, the words of a store or of the system.
pub fn said(error: &VaultError) -> String {
    match error {
        VaultError::Backend(error) => error.to_string(),
        VaultError::Away { why, kept } => away(why, kept),
        VaultError::Book(error) => format!("the book of the vault does not read: {error}"),
        VaultError::Busy => "another command changes the vault now; run this one again".to_owned(),
        VaultError::Unknown(handle) => {
            format!("the vault of this node holds no handle {}", handle.as_str())
        }
        VaultError::Held(handle) => {
            format!("the vault holds {} already", handle.as_str())
        }
        VaultError::Raced(handle) => format!(
            "another command added or changed {} meanwhile; this one took its own entry out again",
            handle.as_str()
        ),
        VaultError::Overtaken(handle) => format!(
            "another command changed {} after this change and before it was taken back, and the \
             vault keeps what that command left",
            handle.as_str()
        ),
        VaultError::Left {
            error,
            entry,
            removal,
        } => format!(
            "{}; the store did not remove the entry {entry} ({removal}): no handle names it, and \
             it may hold the value until it is removed with the store's own tool",
            said(error)
        ),
        VaultError::Stays { entry, removal } => format!(
            "the store did not remove the entry {entry} ({removal}): no handle names it, and it \
             may hold the value until it is removed with the store's own tool"
        ),
        VaultError::Value(why) => (*why).to_owned(),
        VaultError::TooShort => "the value is too short to be guarded, so it is delivered \
                                 brokered alone: add it with --delivery brokered"
            .to_owned(),
        VaultError::Delivery(delivery) => format!(
            "the handle is delivered by {}, not so",
            delivered_by(*delivery)
        ),
        VaultError::Twice(variable) => {
            format!("the variable {} is asked for twice", variable.as_str())
        }
        VaultError::Grant => "the token names no grant of this vault".to_owned(),
        VaultError::Scope => "the scope names more than a list holds, or one twice".to_owned(),
        VaultError::Event(error) => format!("the event of the use breaks a rule: {error:?}"),
        VaultError::Io(why) => format!("a file of the vault did not read or write: {why}"),
        VaultError::NoEntropy => "the system gave no randomness".to_owned(),
        VaultError::Folder(why) => (*why).to_owned(),
        VaultError::Matcher(why) => format!("{why}: run hive secrets check"),
    }
}

/// The word of a delivery, as `hive secrets` takes it.
pub fn delivered_by(delivery: Delivery) -> &'static str {
    match delivery {
        Delivery::Environment => "environment",
        Delivery::Helper => "helper",
        Delivery::Brokered => "brokered",
    }
}
