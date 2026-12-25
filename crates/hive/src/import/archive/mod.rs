//! The archives of the tools that Hive replaces, read as history: the archive of handoffs
//! ([`handoffs`]), the state of a coordinator ([`coordinator`]) and the registry of sessions to
//! restore ([`registry`]).
//!
//! This module reads, and writes nothing; `hive import archive` shows what it reads ([`preview`]).
//! It gives what an archive holds in one form ([`Archive`]): the documents, each at its place in the
//! archive, the lineage of the sessions, and what was kept out, with why. What an archive does not say stays unknown: a time without a zone is one without
//! a zone ([`Written`]), and a document names a session only where the archive ties the two.
//! Nothing here starts or ends a session, opens an item or sends a message.
//!
//! **Every text passes the sanitizer.** A [`Clean`] is made by [`clean`] alone, and a document
//! holds nothing else: the text is masked first, and its title and its headings are read from what
//! came out. A text that is held is kept out. Of the registry only the members that this page
//! names are read; what started a session may hold a secret, and goes nowhere.
//!
//! **The name of an entry decides before it is opened.** The forms of an archive name the files that it
//! may have. Any other is left alone and not opened, not even to see what it is, since it may be the
//! login of a harness, which no code of Hive opens (`Reading::opens`). A folder is entered where the
//! listing says that it is one and its name does not begin with a dot. A home folder, and the folder of
//! a harness, is refused as an archive before anything in it is opened ([`HOME`]).
//!
//! **The files are read as the importer of transcripts reads its own** ([`super::handle`]): each
//! folder and each file is opened as itself, judged and read through one handle, and a link is
//! passed over. A folder or a file that another account may write is kept out. One entry of a folder is
//! open at a time, however many it holds, and one that the system did not open for want of files or
//! memory is said to be so ([`Why::Wanting`]), since that says nothing of the entry.
//!
//! **A second import changes nothing.** A document is known by its place and the hash of its masked
//! text ([`Document::mark`]). [`fresh`] gives what the log does not hold yet: nothing where the
//! archive stands as it was, and a document again, at the same place, where its file was appended
//! to since.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use hive_core::id::ExternalId;
use hive_rules::sanitizer::{Finder, Masked, mask};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use super::folders::Looks;
use super::handle::{Handle, Hint, Kind, Opened, wanting};
use crate::setup::harness::profiles;

pub mod coordinator;
pub mod handoffs;
pub mod preview;
pub mod registry;

#[cfg(test)]
mod tests;

/// The most bytes of one file of an archive. The longest handoffs are appended to for weeks and
/// hold some hundred kilobytes.
pub const FILE_MOST: u64 = 8 * 1024 * 1024;

/// The most bytes of the texts of one archive, which stand in memory together.
pub const TEXTS_MOST: usize = 256 * 1024 * 1024;

/// How many of the files that are left alone are named.
pub const NAMED: usize = 10;

/// Why a folder is no archive, whatever it holds.
pub const HOME: &str = "it is a home folder or the folder of a harness, which is no archive: name the folder of the archive itself";

/// The names that tell a home folder, or the folder of a harness, each with those that have to stand
/// beside it. They are looked for in the listing alone.
const TELLING: [&[&str]; 6] = [
    &[".bashrc"],
    &[".profile"],
    &[".zshrc"],
    &["NTUSER.DAT"],
    &["settings.json", "projects"],
    &["config.toml", "sessions"],
];

/// The folders of this node that are no archive: the home of Hive, `hive`, that of the person, and the
/// folder of the harness, both the one in it and the one that the environment names.
pub fn homes(hive: &Path) -> Vec<PathBuf> {
    let mut homes = vec![hive.to_owned()];
    if let Some(user) = std::env::home_dir() {
        homes.extend(profiles(&[], &|name| std::env::var_os(name), &user));
        homes.extend([user.join(".claude"), user]);
    }
    homes
}

/// Whether the folder is one of `homes`, by its identity, or tells by the names in it that it is a home
/// folder or that of a harness. Nothing in it is opened.
fn is_a_home(folder: &Handle, homes: &[PathBuf]) -> io::Result<bool> {
    let own = folder.identity()?;
    for home in homes {
        let home = std::fs::canonicalize(home).and_then(|home| Handle::glimpse_listed(&home));
        match home {
            Ok(home) if home.identity == own => return Ok(true),
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) => {}
            Err(error) => return Err(error),
        }
    }
    let names = folder.names()?;
    let has = |wanted: &str| {
        names
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(wanted))
    };
    Ok(TELLING.iter().any(|all| all.iter().all(|name| has(name))))
}

/// A text that passed the sanitizer. [`clean`] alone makes one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Clean(String);

impl Clean {
    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Masks the bytes of a text: what stands in its place, or why it is kept out. A byte order mark
/// goes.
pub fn clean(bytes: &[u8], finder: &dyn Finder) -> Result<Clean, Why> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = match mask(bytes, finder) {
        Masked::Clean => bytes.to_vec(),
        Masked::Rewritten(rewritten) => rewritten.into_text(),
        Masked::Held(_) => return Err(Why::Held),
    };
    String::from_utf8(text).map(Clean).map_err(|_| Why::NoText)
}

/// Why something of an archive is kept out. It holds nothing of what the file holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Why {
    /// The sanitizer holds the text.
    Held,
    /// The text is no UTF-8.
    NoText,
    /// The file is larger than [`FILE_MOST`].
    TooLarge,
    /// The texts of the archive hold more than [`TEXTS_MOST`] bytes with it.
    Full,
    /// The name of the file holds a value of a secret.
    Name,
    /// The name of the file, with its folders, is too long for an id.
    LongName,
    /// The file has not the form of its archive.
    Form,
    /// The file or the folder did not open or read, or another account may write it.
    Unread(io::ErrorKind),
    /// The system had no more open files or memory for this process, which says nothing of the file.
    Wanting,
}

impl Why {
    /// Why something did not open or read.
    fn of(error: &io::Error) -> Self {
        if wanting(error) {
            Self::Wanting
        } else {
            Self::Unread(error.kind())
        }
    }

    /// Whether it did not open or read, or was not taken for want of room, so that the archive is not whole.
    pub const fn is_unread(self) -> bool {
        matches!(self, Self::Unread(_) | Self::Wanting | Self::Full)
    }
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Held => f.write_str("the sanitizer holds its text"),
            Self::NoText => f.write_str("it is no UTF-8"),
            Self::TooLarge => write!(f, "it holds more than {FILE_MOST} bytes"),
            Self::Full => write!(
                f,
                "it is not taken, since the texts of the archive hold more than {TEXTS_MOST} bytes"
            ),
            Self::Name => f.write_str("the name of a file in it holds the value of a secret"),
            Self::LongName => f.write_str("the name of a file in it is too long"),
            Self::Form => f.write_str("it has not the form of its archive"),
            Self::Unread(io::ErrorKind::PermissionDenied) => {
                f.write_str("it may not be read, or another account may write it")
            }
            Self::Unread(io::ErrorKind::Unsupported) => f.write_str(
                "the file system does not say whether it is a folder, so it is not opened",
            ),
            Self::Unread(kind) => write!(f, "it did not read: {kind}"),
            Self::Wanting => {
                f.write_str("it did not open, since the system had no more open files or memory")
            }
        }
    }
}

/// What a document of an archive is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum What {
    /// A handoff that an agent wrote.
    Handoff,
    /// A handoff that a program made from a transcript.
    Pack,
    /// What a coordinator gave a worker to do.
    Brief,
    /// What a worker said of its progress.
    Progress,
    /// The notes of a worker.
    Notes,
    /// A message in the mailbox of a worker.
    Message,
    /// The log of a coordinator.
    Log,
}

impl What {
    /// The name under which the log keeps it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Handoff => "handoff",
            Self::Pack => "pack",
            Self::Brief => "brief",
            Self::Progress => "progress",
            Self::Notes => "notes",
            Self::Message => "message",
            Self::Log => "log",
        }
    }
}

/// When a document was written, as far as the archive says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Written {
    /// The date and the time of the name of its file, `2026-03-01 10:15`. The archive does not say
    /// whether that is the time of the node or UTC.
    NoZone(String),
    /// The archive names no time.
    Unknown,
}

/// The id that the harness gave a session, as the archive names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SessionName(Uuid);

impl SessionName {
    /// The session of an id in the form of the harness, or `None` for any other text.
    pub fn of(text: &str) -> Option<Self> {
        (text.len() == 36)
            .then(|| Uuid::try_parse(text).ok())
            .flatten()
            .map(Self)
    }
}

impl fmt::Display for SessionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The sessions that an archive ties a document to.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Ties {
    /// The session that it is of.
    pub own: Option<SessionName>,
    /// The earlier session that it says it goes on from, which it is not of.
    pub earlier: Option<SessionName>,
}

impl Ties {
    /// Those of a document of this session, which names no earlier one.
    pub fn to(own: Option<SessionName>) -> Self {
        Self { own, earlier: None }
    }
}

/// One document of an archive.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Document {
    /// Its place in the archive: the folders below the root and the name of its file, with `/`.
    pub place: ExternalId,
    /// What it is.
    pub what: What,
    /// The sessions that it is tied to, where the archive says so.
    pub ties: Ties,
    /// When it was written.
    pub written: Written,
    /// Its text, masked.
    pub text: Clean,
}

impl Document {
    /// What the log keeps of it: its place and the hash of its text, as a reference to a body has
    /// it.
    pub fn mark(&self) -> Mark {
        let digest = Sha256::digest(self.text.as_str().as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Mark {
            place: self.place.clone(),
            body: format!("sha256:{hex}"),
        }
    }

    /// Its title: its first heading of the first level.
    pub fn title(&self) -> Option<&str> {
        headings(self.text.as_str())
            .find(|(level, _)| *level == 1)
            .map(|(_, title)| title)
    }

    /// Its headings of the second level, in their order.
    pub fn sections(&self) -> Vec<&str> {
        headings(self.text.as_str())
            .filter(|(level, _)| *level == 2)
            .map(|(_, title)| title)
            .collect()
    }
}

/// The headings of a Markdown text, each with its level, without those in a block of code.
fn headings(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut fence: Option<&str> = None;
    text.lines().filter_map(move |line| {
        let mark = ["```", "~~~"]
            .into_iter()
            .find(|mark| line.trim_start().starts_with(mark));
        match (fence, mark) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            _ => {}
        }
        if fence.is_some() || mark.is_some() {
            return None;
        }
        let level = line.bytes().take_while(|byte| *byte == b'#').count();
        let title = line[level..].strip_prefix(' ')?.trim();
        ((1..=6).contains(&level) && !title.is_empty()).then_some((level, title))
    })
}

/// What tells a document that was imported from one that was not.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Mark {
    /// Its place in the archive.
    pub place: ExternalId,
    /// The reference to its body.
    pub body: String,
}

/// That a session went on from an earlier one.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Lineage {
    /// The later session.
    pub session: SessionName,
    /// The session that it went on from.
    pub from: SessionName,
    /// How, where the archive says it.
    pub how: How,
}

/// How a session went on from an earlier one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum How {
    /// The harness resumed the conversation of the earlier one.
    Resumed,
    /// It is the next generation of the same worker.
    Generation,
    /// The archive does not say.
    Unknown,
}

/// Something of an archive that is kept out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptOut {
    /// Its place. Where its name is why, that of the folder that holds it, and `None` where that is
    /// the root or has no place either.
    pub place: Option<ExternalId>,
    /// Why.
    pub why: Why,
}

/// What an archive holds.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Archive {
    /// The documents, in the order of their places.
    pub documents: Vec<Document>,
    /// The lineage of the sessions, in order and each once.
    pub lineage: BTreeSet<Lineage>,
    /// How many entries of a registry and states of a coordinator were read, whatever they say.
    pub entries: u64,
    /// What was kept out.
    pub kept_out: Vec<KeptOut>,
    /// How many files and links have no form that this build knows. They are left alone.
    pub others: u64,
    /// The places of the first [`NAMED`] of them that have one.
    pub other_places: Vec<ExternalId>,
}

impl Archive {
    /// Whether nothing in the folder has the form of the archive: it may be another folder, or an
    /// archive of another kind.
    pub fn is_of_no_form(&self) -> bool {
        self.documents.is_empty()
            && self.entries == 0
            && self.kept_out.is_empty()
            && self.others > 0
    }
}

/// The documents that are not among `held`, the marks that the log holds.
pub fn fresh<'a>(archive: &'a Archive, held: &BTreeSet<Mark>) -> Vec<&'a Document> {
    archive
        .documents
        .iter()
        .filter(|document| !held.contains(&document.mark()))
        .collect()
}

/// The look at one archive: what judges its files, what finds the values of secrets, and what it
/// gave so far.
struct Reading<'a> {
    looks: Looks,
    homes: &'a [PathBuf],
    finder: &'a dyn Finder,
    /// The bytes that the texts may still take.
    room: usize,
    archive: Archive,
}

impl<'a> Reading<'a> {
    fn new(homes: &'a [PathBuf], finder: &'a dyn Finder) -> Self {
        Self {
            looks: Looks::default(),
            homes,
            finder,
            room: TEXTS_MOST,
            archive: Archive::default(),
        }
    }

    /// The root of an archive, opened and judged as a listed folder is. A home folder or that of a harness
    /// is the error [`HOME`].
    fn root(&self, folder: &Path) -> io::Result<Handle> {
        super::folders::own_listed(folder, &self.looks)?;
        let handle = Handle::listed(folder)?;
        handle.judge_listed(&self.looks)?;
        if is_a_home(&handle, self.homes)? {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, HOME));
        }
        Ok(handle)
    }

    /// What was read, with the documents in the order of their places.
    fn done(mut self) -> Archive {
        self.archive
            .documents
            .sort_by(|one, other| one.place.cmp(&other.place));
        self.archive
    }

    fn keep_out(&mut self, place: &[&str], why: Why) {
        let place = self.place(place).or_else(|_| {
            let above = place.split_last().map_or(&[][..], |(_, above)| above);
            self.place(above)
        });
        let place = place.ok();
        self.archive.kept_out.push(KeptOut { place, why });
    }

    /// Leaves something alone that has no form which this build knows.
    fn leaves(&mut self, place: &[&str]) {
        self.archive.others += 1;
        if self.archive.other_places.len() < NAMED {
            self.archive.other_places.extend(self.place(place).ok());
        }
    }

    /// The place of a file by its folders and its name. A name that holds the value of a secret is
    /// none.
    fn place(&self, parts: &[&str]) -> Result<ExternalId, Why> {
        let text = parts.join("/");
        if mask(text.as_bytes(), self.finder) != Masked::Clean {
            return Err(Why::Name);
        }
        ExternalId::from_reported(&text).map_err(|_| Why::LongName)
    }

    /// The names of the entries of a folder, in order, each with what the listing says it is. A name that
    /// is no Unicode is left alone.
    fn names(&mut self, folder: &Handle, at: &[&str]) -> Vec<(String, Hint)> {
        let names = match folder.names() {
            Ok(names) => names,
            Err(error) => {
                self.keep_out(at, Why::of(&error));
                return Vec::new();
            }
        };
        let mut known = Vec::new();
        for (name, hint) in names {
            match name.into_string() {
                Ok(name) => known.push((name, hint)),
                Err(_) => self.archive.others += 1,
            }
        }
        known.sort_by(|(one, _), (other, _)| one.cmp(other));
        known
    }

    /// Opens the entry at `place`, whose last part is its name in `folder`, as itself and judges it.
    /// `None` where it is left alone or kept out. Whoever asks lets it go before the next: a folder can
    /// hold more entries than the process may have open.
    ///
    /// **Only an entry that the archive may have is asked for.** For a file its name is one of a form of the
    /// archive. A folder can have a name of the person's, so it is opened only where the listing says that
    /// it is a folder, and no hidden one.
    fn opens(
        &mut self,
        folder: &Handle,
        place: &[&str],
        hint: Hint,
        wanted: Kind,
    ) -> Option<Handle> {
        let name = place.last()?;
        let may_be = match wanted {
            Kind::File => hint != Hint::Folder,
            Kind::Folder => hint != Hint::Other && !name.starts_with('.'),
        };
        if !may_be {
            self.leaves(place);
            return None;
        }
        if wanted == Kind::Folder && hint == Hint::Unknown {
            self.keep_out(place, Why::Unread(io::ErrorKind::Unsupported));
            return None;
        }
        match self.entry(folder, OsStr::new(name)) {
            Ok(Some(handle)) if handle.kind() == wanted => Some(handle),
            Ok(_) => {
                self.leaves(place);
                None
            }
            Err(error) => {
                self.keep_out(place, Why::of(&error));
                None
            }
        }
    }

    fn entry(&self, folder: &Handle, name: &OsStr) -> io::Result<Option<Handle>> {
        let handle = match folder.open(name)? {
            Opened::Folder(handle) | Opened::File(handle) => handle,
            Opened::Link | Opened::Other => return Ok(None),
        };
        handle.judge(&self.looks)?;
        Ok(Some(handle))
    }

    /// The bytes of a file, no more than [`FILE_MOST`].
    fn bytes(&self, file: &Handle) -> Result<Vec<u8>, Why> {
        let most = usize::try_from(FILE_MOST).unwrap_or(usize::MAX);
        let bytes = file
            .read_at(0, most.saturating_add(1))
            .map_err(|error| Why::of(&error))?;
        if bytes.len() > most {
            return Err(Why::TooLarge);
        }
        Ok(bytes)
    }

    /// The masked text of a file.
    fn text(&self, file: &Handle) -> Result<Clean, Why> {
        clean(&self.bytes(file)?, self.finder)
    }

    /// Takes the document at `place`, whose sessions `ties` reads from its text where the place does
    /// not tell them.
    fn document(
        &mut self,
        file: &Handle,
        place: &[&str],
        what: What,
        written: Written,
        ties: impl FnOnce(&str) -> Ties,
    ) {
        let read = self
            .place(place)
            .and_then(|place| Ok((place, self.text(file)?)));
        match read {
            Ok((_, text)) if text.as_str().len() > self.room => {
                // Nothing after it is taken either, so what an archive gives does not hang on the sizes.
                self.room = 0;
                self.keep_out(place, Why::Full);
            }
            Ok((place, text)) => {
                self.room -= text.as_str().len();
                self.archive.documents.push(Document {
                    place,
                    what,
                    ties: ties(text.as_str()),
                    written,
                    text,
                });
            }
            Err(why) => self.keep_out(place, why),
        }
    }
}
