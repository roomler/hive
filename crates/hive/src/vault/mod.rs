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
//! **Whether a home has a vault is asked in one place** ([`place`]). It has none only where the home stands and holds
//! nothing in the place of the folder. A folder that is a link which leads to nothing, as to a drive that was taken
//! out, is a vault that is away, and in a home that is away itself nobody can tell ([`Gone`]). So nobody opens a vault
//! there, and nobody makes another in its place.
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
use hive_vault::handles::EntryName;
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
    /// Nobody can tell whether the home has a vault, since this is not there ([`Place::Away`]).
    Away(Gone),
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
            Self::Away(gone) => f.write_str(match gone {
                Gone::Vault => AWAY,
                Gone::Home => HOME_AWAY,
                Gone::NoHome => NO_HOME,
            }),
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

/// What is said of a vault that is away, and what helps. No system but Windows opens a vault behind a link, also where
/// the link leads to one (`Vault::standing`). No words here name a path, since one can hold a value.
#[cfg(windows)]
const AWAY: &str = "the folder vault in the home of Hive is a link, and what it leads to cannot be reached, so nobody \
                    knows what the vault holds: connect the drive or the share that it leads to, or remove the link \
                    where the home is to have no vault";
#[cfg(not(windows))]
const AWAY: &str = "the folder vault in the home of Hive is a link, and what it leads to cannot be reached, so nobody \
                    knows what the vault holds: put the folder of the vault itself in the place of the link, as no \
                    vault is opened behind one, or remove the link where the home is to have no vault";

/// What is said of a home that is away with the vault that it may hold.
const HOME_AWAY: &str = "the home of Hive cannot be reached, as the way to it goes over a link or a drive that leads \
                         to nothing, so nobody knows whether it holds a vault: connect the drive or the share on \
                         which the home stands";

/// What is said where no home stands. One on a drive that is mounted in a folder looks the same while it is not.
const NO_HOME: &str = "no home of Hive stands there, so nobody knows whether it holds a vault: start its daemon once \
                       with hive daemon start, or, where the home stands on a drive, connect that drive";

/// What is not there, so that nobody can tell whether the home has a vault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gone {
    /// The folder of the vault is a link, and what it leads to cannot be reached: a drive that was taken out, a share
    /// that is gone.
    Vault,
    /// The home cannot be reached, as it or a folder above it is such a link, or lies on a drive that is not there.
    Home,
    /// No home was made there, as far as the system shows.
    NoHome,
}

/// What stands in the place of the vault of a home.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Nothing, in a home that stands: the home has no vault.
    Nothing,
    /// A folder, or a link that leads to one. Whether a vault stands in it, its id says.
    Folder,
    /// Nobody can tell, since this is not there.
    Away(Gone),
}

/// What stands in the place of the vault of `home`, or why the system does not say it. Whoever asks whether a home has
/// a vault asks here. It costs two questions to the disk, and a few more where the home is not there.
pub fn place(home: &Path) -> io::Result<Place> {
    let folder = folder(home);
    match std::fs::symlink_metadata(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
        Ok(_) => {
            return match std::fs::metadata(&folder) {
                Ok(found) => is_folder(&found, Place::Folder),
                Err(_) => Ok(Place::Away(Gone::Vault)),
            };
        }
    }
    match std::fs::metadata(home) {
        Ok(found) => is_folder(&found, Place::Nothing),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Place::Away(way_to(home))),
        Err(error) => Err(error),
    }
}

/// `place` where what was found is a folder. Nothing stands in a file.
fn is_folder(found: &std::fs::Metadata, place: Place) -> io::Result<Place> {
    if found.is_dir() {
        return Ok(place);
    }
    let why = "a file stands in the place of the home of Hive or of the folder vault in it";
    Err(io::Error::new(io::ErrorKind::NotADirectory, why))
}

/// Why `home` is not there. The nearest name on the way to it that is there leads on, and then no home was made, or it
/// is a link that leads to nothing. Where no name is there, not even the root, the drive is not.
fn way_to(home: &Path) -> Gone {
    let whole = std::path::absolute(home);
    let whole = whole.as_deref().unwrap_or(home);
    let nearest = (whole.ancestors()).find(|name| std::fs::symlink_metadata(name).is_ok());
    if nearest.is_some_and(|name| std::fs::metadata(name).is_ok()) {
        Gone::NoHome
    } else {
        Gone::Home
    }
}

/// Whether the home has a folder of a vault, or why nobody can tell.
fn has_folder(home: &Path) -> Result<bool, NotOpened> {
    match place(home) {
        Ok(Place::Nothing) => Ok(false),
        Ok(Place::Folder) => Ok(true),
        Ok(Place::Away(gone)) => Err(NotOpened::Away(gone)),
        Err(error) => Err(NotOpened::Home(error.to_string())),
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
/// add alone. It makes none where one is away.
pub fn open(home: &Path, by: By) -> Result<Vault, NotOpened> {
    has_folder(home)?;
    let node = node(home)?;
    let system = store_of(home, by, system::open)?;
    open_over(home, node, system).map_err(NotOpened::Vault)
}

/// Opens the vault of `home` for `by` where it stands, and `None` where it does not, as before
/// the person's first add makes it: nothing is made or written, and where the home holds no folder
/// of a vault, neither the ids of the home nor a store is read. A vault that is away is an error and not `None`.
pub fn standing(home: &Path, by: By) -> Result<Option<Vault>, NotOpened> {
    if !has_folder(home)? {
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
pub(crate) fn opening(
    home: &Path,
    node: NodeId,
    system: Result<Box<dyn Backend>, BackendError>,
) -> Opening {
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
            "{}; the store did not remove the entry {entry} ({removal}): {}",
            said(error),
            kept_in(entry)
        ),
        VaultError::Stays { entry, removal } | VaultError::KeyStays { entry, removal, .. } => {
            format!(
                "the store did not remove the entry {entry} ({removal}): {}",
                kept_in(entry)
            )
        }
        VaultError::Unread { why, entries } => {
            let mut words = format!(
                "the book of the vault did not write ({why}), and it does not read now, or is \
                 neither the new one nor the one before, so it may hold this change or not, and \
                 nothing was removed from a store"
            );
            if !entries.is_empty() {
                words.push_str(&format!(
                    "; the book may name the entry {}, so remove none before it reads again: the one \
                     in use then ends in the mark that handles.json has for the handle",
                    entries.join(" or the entry ")
                ));
            }
            words
        }
        VaultError::KeyUnread { error, entry } => format!(
            "{}; the fingerprints do not read now, so the entry {entry}, a key of the matcher that \
             this command made, may be the one in use and was not removed: it holds no value, and it \
             can go once known.json reads and does not record its id",
            said(error)
        ),
        VaultError::Stands {
            error,
            before,
            entry,
            removal,
        } => {
            let why = match error.as_ref() {
                VaultError::Busy => "another command held the vault".to_owned(),
                error => said(error),
            };
            let mut words = format!(
                "the store did not remove the entry {entry} ({removal}): {}; the change was not \
                 taken back ({why}): it stands in the vault, and the log holds no event of it",
                kept_in(entry)
            );
            if let Some(before) = before {
                words.push_str(&format!(
                    "; the entry {before} of the value before this change stays in its store: no \
                     handle names it, and it holds the value until it is removed with the store's \
                     own tool"
                ));
            }
            words
        }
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

/// What the entry `entry` that a store did not remove may hold, by its name: a value, or a key of the
/// matcher, whose name after the id of the vault no handle has ([`EntryName::MATCHER`]).
fn kept_in(entry: &str) -> &'static str {
    let account = entry.split('/').nth(2).unwrap_or_default();
    let of = account.split_once('.').map_or(account, |(of, _)| of);
    if of == EntryName::MATCHER {
        "it is a key of the matcher that nothing uses any more, and it holds no value; remove it \
         with the store's own tool"
    } else {
        "no handle names it, and it may hold the value until it is removed with the store's own \
         tool"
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
